//! Read a file or command output into the buffer (io.c read_file and
//! read_stream).

#![allow(dead_code)]

use crate::buffer::Buffer;
use crate::commands::CommandError;
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::FileTypeExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// When set, [`show_strerror`] writes nothing (GNU ed `quiet`, the `-q` flag).
pub static QUIET: AtomicBool = AtomicBool::new(false);

/// Binary-file state of the buffer (io.c and buffer.c statics).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BinaryState {
    /// The buffer holds a NUL byte from a read (C isbinary_). Reset by e
    /// and E.
    pub isbinary: bool,
    /// The last line came from a binary read with no final newline and has
    /// not been changed since (C unterminated_last_line()). w then writes it
    /// without a newline.
    pub unterminated: bool,
}

/// What a read did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadOutcome {
    /// Lines added to the buffer.
    pub lines: usize,
    /// True when the file could be opened for reading but not for writing
    /// (C read_onlyp).
    pub read_only: bool,
}

/// Ports io.c `read_file`, `read_stream`, and `read_stream_line`.
///
/// `name` is a path (open it with `io::bytes::to_path`), or a shell
/// command when it starts with `!` (use `shell::shell_read` on the text
/// after the `!`). Read all bytes and split them into lines at each
/// newline. A NUL byte sets `bin.isbinary`. With `strip_cr`, remove a CR
/// only when it sits right before a newline. Decode each line with
/// `io::bytes::decode`. A last line with no newline is kept and counts as
/// "newline added".
///
/// Append the lines to `buffer` after `addr` with `Buffer::append`. Then put
/// the dirty flag back to what it was before the read (a read does not dirty
/// the buffer; the r command sets it). The current line is the last line
/// read, or `addr` when nothing was read.
///
/// When not `scripted`, follow read_stream exactly: print "Newline
/// inserted" when appending at the end after an unterminated last line,
/// else "Newline appended" when a newline was added and (not appending at
/// the end, or the buffer is not binary). Then print the byte count and a
/// newline (C `%lu\n`), counting one more byte in the case read_stream
/// does. Set `bin.unterminated` when appending at the end of a binary
/// buffer and a newline was added (or nothing was read), as read_stream
/// does; appending after an unterminated last line clears it.
///
/// Errors: `Message("Cannot open input file")` when the file or command
/// cannot be opened or run, `Message("Cannot read input file")` on a read
/// error. A missing file must not change the buffer.
pub fn read_file(
    buffer: &mut Buffer,
    bin: &mut BinaryState,
    name: &str,
    addr: usize,
    strip_cr: bool,
    scripted: bool,
    out: &mut dyn Write,
) -> Result<ReadOutcome, CommandError> {
    let (data, read_only) = load_bytes(name, buffer.is_modified())?;
    let split = split_lines(&data, strip_cr, bin.isbinary);
    let appended = addr == buffer.len();
    let was_unterminated = bin.unterminated;
    let was_binary = bin.isbinary;
    let dirty = buffer.is_modified();
    let decode: fn(&[u8]) -> String = crate::io::bytes::decode;
    let text: Vec<String> = split.lines.iter().map(|line| decode(line)).collect();
    let n = text.len();
    buffer.append(addr, text).map_err(|_| CommandError::InvalidAddress)?;
    buffer.set_modified(dirty);
    if split.saw_nul { bin.isbinary = true; }
    if appended && was_unterminated { bin.unterminated = false; }
    if appended && bin.isbinary && (split.newline_added || split.total == 0) {
        bin.unterminated = true;
    }
    let mut total = split.total;
    if !appended && bin.isbinary && !was_binary && split.newline_added {
        total += 1;
    }
    if !scripted {
        if addr != 0 && appended && split.total > 0 && was_unterminated {
            let _ = writeln!(out, "Newline inserted");
        } else if split.newline_added && (!appended || !bin.isbinary) {
            let _ = writeln!(out, "Newline appended");
        }
        let _ = writeln!(out, "{total}");
    }
    Ok(ReadOutcome { lines: n, read_only })
}

struct Split {
    lines: Vec<Vec<u8>>,
    total: usize,
    newline_added: bool,
    saw_nul: bool,
}

fn split_lines(data: &[u8], strip_cr: bool, already_binary: bool) -> Split {
    let mut lines = Vec::new();
    let mut cur = Vec::new();
    let (mut total, mut saw_nul) = (0usize, false);
    for &b in data {
        saw_nul |= b == 0;
        if b != b'\n' {
            cur.push(b);
            continue;
        }
        if strip_cr && cur.last() == Some(&b'\r') {
            cur.pop();
        }
        total += cur.len() + 1;
        lines.push(std::mem::take(&mut cur));
    }
    let newline_added = !cur.is_empty();
    if newline_added {
        total += cur.len() + usize::from(!(saw_nul || already_binary));
        lines.push(cur);
    }
    Split { lines, total, newline_added, saw_nul }
}

/// GNU ed `show_strerror`.
///
/// Writes nothing when [`QUIET`] is set. Otherwise, when `name` is not
/// empty, writes the name escaped like GNU `print_escaped` (bytes 32 to 126
/// as themselves, otherwise a backslash plus an escchar letter or three
/// octal digits) using [`crate::io::bytes::encode`], then `: `. Then the
/// system error text without Rust's ` (os error N)` suffix, and a newline.
pub fn show_strerror(name: &str, err: &std::io::Error, out: &mut dyn std::io::Write) {
    if QUIET.load(Ordering::Relaxed) {
        return;
    }
    if !name.is_empty() {
        write_escaped(name, out);
        let _ = out.write_all(b": ");
    }
    let message = system_message(err);
    let _ = out.write_all(message.as_bytes());
    let _ = out.write_all(b"\n");
}

fn write_escaped(name: &str, out: &mut dyn std::io::Write) {
    for ch in crate::io::bytes::encode(name) {
        if (32..=126).contains(&ch) {
            let _ = out.write_all(&[ch]);
            continue;
        }
        let _ = out.write_all(b"\\");
        let mapped = match ch {
            0x07 => b'a',
            0x08 => b'b',
            0x0c => b'f',
            b'\n' => b'n',
            b'\r' => b'r',
            b'\t' => b't',
            0x0b => b'v',
            _ => 0,
        };
        if mapped == 0 {
            let octal = [b'0' + (ch >> 6), b'0' + ((ch >> 3) & 7), b'0' + (ch & 7)];
            let _ = out.write_all(&octal);
        } else {
            let _ = out.write_all(&[mapped]);
        }
    }
}

/// `err`'s display text with the ` (os error N)` suffix removed.
fn system_message(err: &std::io::Error) -> String {
    let text = err.to_string();
    match text.rfind(" (os error ") {
        Some(start) if text.ends_with(')') => text[..start].to_string(),
        _ => text,
    }
}

fn load_bytes(name: &str, modified: bool) -> Result<(Vec<u8>, bool), CommandError> {
    let open_err = CommandError::Message("Cannot open input file");
    if let Some(cmd) = name.strip_prefix('!') {
        return Ok((
            crate::io::shell::shell_read(cmd).map_err(|_| open_err)?,
            false,
        ));
    }
    let to_path: fn(&str) -> PathBuf = crate::io::bytes::to_path;
    let path = to_path(name);
    // Opening for writing as well shows whether the file is read-only. Not
    // for a pipe: it never ends while this process could write to it.
    let pipe = std::fs::metadata(&path).is_ok_and(|meta| meta.file_type().is_fifo());
    let (mut file, read_only) = match std::fs::OpenOptions::new()
        .read(true)
        .write(!pipe)
        .open(&path)
    {
        Ok(file) => (file, false),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            show_strerror(name, &err, &mut std::io::stderr());
            return Err(open_err);
        }
        Err(_) => match File::open(&path) {
            Ok(file) => (file, !modified),
            Err(err) => {
                show_strerror(name, &err, &mut std::io::stderr());
                return Err(open_err);
            }
        },
    };
    let mut data = Vec::new();
    file.read_to_end(&mut data).map_err(|err| {
        show_strerror(name, &err, &mut std::io::stderr());
        CommandError::Message("Cannot read input file")
    })?;
    Ok((data, read_only))
}

#[cfg(test)]
mod tests {
    use super::{load_bytes, show_strerror, QUIET};
    use std::sync::atomic::Ordering;

    #[test]
    fn a_named_pipe_ends_when_the_writer_closes_it() {
        let path = std::env::temp_dir().join(format!("ed-rs-fifo-{}", std::process::id()));
        assert!(std::process::Command::new("mkfifo").arg(&path).status().unwrap().success());
        let name = crate::io::bytes::decode(path.as_os_str().as_encoded_bytes());
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || send.send(load_bytes(&name, false)));
        std::fs::write(&path, b"a\nb\n").unwrap();
        let read = receive.recv_timeout(std::time::Duration::from_secs(10));
        let _ = std::fs::remove_file(path);
        assert_eq!(read.expect("the read did not end"), Ok((b"a\nb\n".to_vec(), false)));
    }

    fn not_found() -> std::io::Error {
        std::io::Error::from_raw_os_error(2)
    }

    #[test]
    fn not_found_names_the_file_and_the_system_error() {
        let prev = QUIET.swap(false, Ordering::SeqCst);
        let mut out = Vec::new();
        show_strerror("nonexist", &not_found(), &mut out);
        QUIET.store(prev, Ordering::SeqCst);
        assert_eq!(out, b"nonexist: No such file or directory\n");
    }

    #[test]
    fn high_byte_in_the_name_is_its_own_octal() {
        let prev = QUIET.swap(false, Ordering::SeqCst);
        let mut out = Vec::new();
        let name = crate::io::bytes::decode(b"caf\xe9");
        show_strerror(&name, &not_found(), &mut out);
        QUIET.store(prev, Ordering::SeqCst);
        assert_eq!(out, b"caf\\351: No such file or directory\n");
    }

    #[test]
    fn empty_name_is_only_the_system_error() {
        let prev = QUIET.swap(false, Ordering::SeqCst);
        let mut out = Vec::new();
        show_strerror("", &not_found(), &mut out);
        QUIET.store(prev, Ordering::SeqCst);
        assert_eq!(out, b"No such file or directory\n");
    }

    #[test]
    fn quiet_writes_nothing() {
        let prev = QUIET.swap(true, Ordering::SeqCst);
        let mut out = Vec::new();
        show_strerror("nonexist", &not_found(), &mut out);
        QUIET.store(prev, Ordering::SeqCst);
        assert!(out.is_empty());
    }
}
