//! The read-and-run loop (main_loop.c main_loop).

#![allow(dead_code)]

use super::editor::Editor;
use super::Status;
use std::io::{self, Write};
use std::os::fd::AsFd;

/// Ports main_loop.c `main_loop` without the signal handling.
///
/// Loop: flush stdout and stderr; after a failed command with
/// `ed.verbose` print `ed.errmsg`; when `ed.prompt_on` print
/// `ed.prompt_str`; read a line with `io::stdin_line::get_stdin_line`
/// into `ed.cmd` (pos 0). A read error returns 2. At end of input act like
/// q (EMOD when modified and not already warned, which sets exit status 2
/// unless `loose`). Otherwise run `exec::exec_command(ed, false)`.
///
/// After Ok: if `ed.read_only` and modified, clear it and print
/// "<def_filename>: warning: read-only file" to stderr. After Quit return
/// the exit status. After any failure print "?" and a newline, set the
/// exit status to 1 unless `loose` (or already set), set `ed.warned` to
/// whether it was EMOD and if so set `ed.errmsg` to "Warning: buffer
/// modified". If stdin is a regular file (C interactive() false; a pipe
/// is not a regular file), print "script, line N: errmsg" when verbose and
/// return (1 for Fatal, else the exit status). On Fatal when stdin is not
/// a regular file, print errmsg when verbose and return 1.
///
/// `initial_error` starts the exit status at 1 (a bad file on the command
/// line).
pub fn main_loop(ed: &mut Editor, initial_error: bool, loose: bool) -> i32 {
    let mut err_status = i32::from(initial_error);
    let mut status = err_status;
    if super::signal::install_handlers() {
        let inner = std::mem::replace(&mut ed.stdin, Box::new(io::empty()));
        ed.stdin = Box::new(super::signal::SignalStdin::new(inner));
    }
    loop {
        if let Some(code) = handle_signals(ed) {
            return code;
        }
        let _ = io::stdout().flush();
        let _ = io::stderr().flush();
        if status < 0 && ed.verbose {
            println!("{}", ed.errmsg);
            let _ = io::stdout().flush();
        }
        if ed.prompt_on {
            print!("{}", ed.prompt_str);
            let _ = io::stdout().flush();
        }
        let line = match crate::io::stdin_line::get_stdin_line(&mut *ed.stdin, &mut ed.linenum) {
            Err(_) => {
                if super::signal::any_pending() {
                    continue;
                }
                return 2;
            }
            Ok(line) => line,
        };
        status = match line {
            Some(line) => {
                ed.cmd = line;
                ed.pos = 0;
                super::exec::exec_command(ed, false) as i32
            }
            None => end_of_input(ed, loose, &mut err_status),
        };
        if status == Status::Ok as i32 {
            note_readonly(ed);
            continue;
        }
        if status != Status::Quit as i32 && super::signal::any_pending() {
            continue; // The command was cut short. The top of the loop says so.
        }
        if status == Status::Quit as i32 {
            return err_status;
        }
        println!("?");
        if !loose && err_status == 0 {
            err_status = 1;
        }
        ed.warned = status == Status::Emod as i32;
        if ed.warned {
            ed.errmsg = "Warning: buffer modified".to_string();
        }
        if stdin_is_regular_file() {
            if ed.verbose {
                println!("script, line {}: {}", ed.linenum, ed.errmsg);
            }
            return if status == Status::Fatal as i32 { 1 } else { err_status };
        }
        if status == Status::Fatal as i32 {
            if ed.verbose {
                println!("{}", ed.errmsg);
            }
            return 1;
        }
    }
}

/// True when stdin is a regular file. False when it is a pipe or terminal,
/// or when the fd cannot be cloned or stated (C `interactive()` is then true).
fn stdin_is_regular_file() -> bool {
    io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .ok()
        .and_then(|fd| std::fs::File::from(fd).metadata().ok())
        .is_some_and(|meta| meta.is_file())
}

fn end_of_input(ed: &Editor, loose: bool, err_status: &mut i32) -> i32 {
    let status = super::quit::quit(false, ed.buffer.is_modified(), ed.warned);
    if status == Status::Emod && !loose {
        *err_status = 2;
    }
    status as i32
}

fn note_readonly(ed: &mut Editor) {
    if ed.read_only && ed.buffer.is_modified() {
        ed.read_only = false;
        eprintln!("{}: warning: read-only file", ed.def_filename);
    }
}

/// Act on a pending SIGHUP or SIGINT before reading the next command.
///
/// SIGHUP saves a modified, non-empty buffer to ed.hup (then $HOME/ed.hup)
/// and exits, like GNU ed's sighup_handler. SIGINT prints a newline, ?,
/// and a newline, sets the last error to Interrupt, and returns to the
/// command prompt without changing the buffer.
///
/// Returns the exit status when the hang-up ends the process.
fn handle_signals(ed: &mut Editor) -> Option<i32> {
    if super::signal::take_hangup() {
        return Some(save_on_hangup(ed));
    }
    if super::signal::take_interrupt() {
        println!();
        println!("?");
        let _ = io::stdout().flush();
        ed.errmsg = "Interrupt".to_string();
    }
    None
}

fn save_on_hangup(ed: &Editor) -> i32 {
    let dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let result = super::signal::save_hup(
        ed.buffer.len(),
        ed.buffer.is_modified(),
        &dir,
        home.as_deref(),
        |path| write_hup(ed, path),
    );
    match result {
        super::signal::HupSave::Failed => 1,
        super::signal::HupSave::Nothing | super::signal::HupSave::Saved => 0,
    }
}

fn write_hup(ed: &Editor, path: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let name = crate::io::bytes::decode(path.as_os_str().as_bytes());
    let unterminated_last = ed.bin.isbinary && ed.bin.unterminated;
    let last = ed.buffer.len();
    let range = if last == 0 { (0, 0) } else { (1, last) };
    crate::io::write::write_file(
        ed.buffer.lines(),
        unterminated_last,
        &name,
        false,
        range,
        ed.opts.silent,
        &mut io::stdout(),
    )
    .is_ok()
}
