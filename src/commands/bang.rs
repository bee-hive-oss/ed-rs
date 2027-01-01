//! Shell escape and filter (the ! command).
//!
//! Ports the '!' arm of GNU ed 1.22.6 main_loop.c exec_command and main_loop.c command_shell.

#![allow(dead_code)]

use super::editor::Editor;
use super::ArmResult;
use std::io::Write;

/// '!': `io::shellcmd::get_shell_command`. With no address run it with
/// `io::shell::shell_system` (`Message("Can't create shell process")` on
/// failure) and print "!" and a newline unless `ed.opts.silent`. With an
/// address, filter the range: `range::set_addr_range2`; a `<` or `>` in
/// the command is `Message("Redirection not allowed")`; send the range (the
/// bytes `w` would write) through `io::shell::shell_filter` and print their
/// number unless silent; unless `isglobal` take an undo snapshot with
/// `ed.snapshot()`; delete the range (with the cut buffer as delete does) and
/// add the output in its place with `io::read::add_bytes`, which prints what
/// `r` would print. Then if the current line is 0 and the buffer is not
/// empty make it 1.
///
/// Clear `ed.bin.unterminated` when this changes the last line or adds
/// lines after it (in C that line node is then no longer the unterminated
/// last line).
pub fn arm(ed: &mut Editor, isglobal: bool) -> ArmResult {
    let cmd = crate::io::shellcmd::get_shell_command(ed)?;
    let text = cmd.strip_prefix('!').unwrap_or(&cmd);
    if ed.addr_cnt == 0 {
        crate::io::shell::shell_system(text)
            .map_err(|_| super::CommandError::Message("Can't create shell process"))?;
        if !ed.opts.silent {
            println!("!");
        }
        return Ok(super::Status::Ok);
    }
    super::range::set_addr_range2(ed)?;
    if text.contains('<') || text.contains('>') {
        return Err(super::CommandError::Message("Redirection not allowed"));
    }
    let (from, to) = (ed.first, ed.second);
    let unterminated_last = ed.bin.isbinary && ed.bin.unterminated;
    let input = crate::io::write::encode_lines(ed.buffer.lines(), unterminated_last, (from, to));
    let output = crate::io::shell::shell_filter(text, &input).map_err(crate::io::write::shell_err)?;
    if !ed.opts.silent {
        let _ = writeln!(std::io::stdout(), "{}", input.len());
    }
    if !isglobal {
        ed.snapshot();
    }
    let old_len = ed.buffer.len();
    super::yank::yank_lines(ed, from, to);
    if isglobal {
        ed.active.on_delete(from, to);
    }
    ed.buffer.delete(from, to).map_err(super::buf_err)?;
    let cur = ed.buffer.current();
    let at = cur - usize::from(cur >= from);
    if to == old_len {
        ed.bin.unterminated = false;
    }
    let (strip, silent) = (ed.opts.strip_trailing_cr, ed.opts.silent);
    let added = {
        let Editor { buffer, bin, .. } = &mut *ed;
        crate::io::read::add_bytes(buffer, bin, &output, at, strip, silent, &mut std::io::stdout())?
    };
    if ed.buffer.current() == 0 && !ed.buffer.is_empty() {
        ed.buffer.set_current(1).map_err(super::buf_err)?;
    }
    if isglobal {
        ed.active.on_insert(at, added);
    }
    Ok(super::Status::Ok)
}

#[cfg(test)]
mod tests {
    use super::arm;
    use crate::cli::Options;
    use crate::commands::editor::Editor;
    use crate::commands::{CommandError, Status};

    #[test]
    fn filters_a_range_and_rejects_redirection() {
        let mut e = Editor::new(Options::default(), Box::new(std::io::Cursor::new("")));
        e.buffer.load(["a", "b", "c"]);
        e.addr_cnt = 2;
        e.first = 1;
        e.second = 2;
        e.cmd = "cat\n".into();
        e.opts.silent = true;
        assert_eq!(arm(&mut e, false).unwrap(), Status::Ok);
        assert_eq!(e.buffer.lines(), ["a".to_string(), "b".into(), "c".into()]);
        assert!(!e.bin.isbinary);
        e.pos = 0;
        e.cmd = "tail -c 0; printf 'x\\0y'\n".into();
        assert_eq!(arm(&mut e, false).unwrap(), Status::Ok);
        assert_eq!(e.buffer.lines(), ["x\0y".to_string(), "c".into()]);
        assert!(e.bin.isbinary);
        e.pos = 0;
        e.cmd = "cat >x\n".into();
        e.addr_cnt = 1;
        e.first = 1;
        e.second = 1;
        assert_eq!(arm(&mut e, false), Err(CommandError::Message("Redirection not allowed")));
    }
}
