//! Toggle verbose errors (the H command).
//!
//! Ports the 'H' arm of GNU ed 1.22.6 main_loop.c exec_command.

#![allow(dead_code)]

use super::editor::Editor;
use super::ArmResult;

/// 'H': `args::unexpected_address` and `args::get_command_suffix`; flip
/// `ed.verbose`; if it is now on and `ed.errmsg` is not empty print it and
/// a newline to stdout.
pub fn arm(ed: &mut Editor, _isglobal: bool) -> ArmResult {
    super::args::unexpected_address(ed.addr_cnt)?;
    super::args::get_command_suffix(ed)?;
    ed.verbose = !ed.verbose;
    if ed.verbose && !ed.errmsg.is_empty() {
        crate::io::out::print(&format!("{}\n", ed.errmsg));
    }
    Ok(super::Status::Ok)
}
