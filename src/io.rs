//! File I/O, shell escapes, prompts, and errors.
//!
//! Small files under src/io/ hold the ports of GNU ed 1.22.6 io.c and the
//! file-name side of main_loop.c.

pub mod bytes;
pub mod extended;
pub mod getname;
pub mod out;
pub mod read;
pub mod shell;
pub mod shellcmd;
pub mod stdin_line;
pub mod write;
