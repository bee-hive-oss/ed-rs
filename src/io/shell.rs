//! Running shell commands for `!`, `r !cmd` and `w !cmd` (the popen,
//! pclose and system calls in io.c and main_loop.c).
//!
//! Pass the command to `sh -c` as bytes from `io::bytes::encode` (through
//! `std::os::unix::ffi::OsStrExt`), so non-ASCII bytes reach the shell
//! unchanged.

#![allow(dead_code)]

use crate::commands::signal;
use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::process::{Command, Stdio};

/// `sh -c` with the command encoded the way file names and buffer text are.
fn sh(cmd: &str) -> Command {
    let encode: fn(&str) -> Vec<u8> = crate::io::bytes::encode;
    let arg = OsString::from(OsStr::from_bytes(&encode(cmd)));
    let mut command = Command::new("sh");
    command.arg("-c").arg(arg);
    command
}

/// Run `cmd` with `sh -c` and return its standard output (popen "r").
/// Standard input and error are inherited. Wait for it to finish.
/// An error when Ctrl-C stopped it, so that nothing is read.
pub fn shell_read(cmd: &str) -> io::Result<Vec<u8>> {
    let output = sh(cmd)
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .stdout(Stdio::piped())
        .output()?;
    stopped_by_signal()?;
    Ok(output.stdout)
}

/// Run `cmd` with `sh -c`, feed `data` to its standard input, and wait
/// (popen "w"). Standard output and error are inherited.
pub fn shell_write(cmd: &str, data: &[u8]) -> io::Result<()> {
    let mut child = sh(cmd)
        .stdin(Stdio::piped())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    let written = write_all_stdin(&mut child, data);
    let waited = child.wait();
    stopped_by_signal()?;
    written?;
    waited?;
    Ok(())
}

/// Run `cmd` with `sh -c`, feed `data` to its standard input, and return
/// its standard output and standard error together, in the order they were
/// produced (the `cmd > tmpfile 2>&1` filter in command_shell).
///
/// A syntax error goes to standard error and is an error here. GNU ed fails
/// then too, because the shell never got to create the file.
pub fn shell_filter(cmd: &str, data: &[u8]) -> io::Result<Vec<u8>> {
    // The shell reads the whole group before it runs any of it. So the empty
    // line comes first, unless the command cannot be read.
    let output = run_filter(&format!("{{ echo; {cmd}\n}}"), data)?;
    match output.strip_prefix(b"\n") {
        Some(rest) => Ok(rest.to_vec()),
        None => {
            io::stderr().write_all(&output)?;
            Err(io::Error::other("syntax error"))
        }
    }
}

fn run_filter(cmd: &str, data: &[u8]) -> io::Result<Vec<u8>> {
    let path = std::env::temp_dir().join(format!(
        "ed-rs-filter-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let file = std::fs::File::create(&path)?;
    let stdout = Stdio::from(file.try_clone()?);
    let stderr = Stdio::from(file.try_clone()?);
    drop(file);
    let mut child = sh(cmd)
        .stdin(Stdio::piped())
        .stdout(stdout)
        .stderr(stderr)
        .spawn()?;
    let written = write_all_stdin(&mut child, data);
    let waited = child.wait();
    let bytes = std::fs::read(&path);
    let _ = std::fs::remove_file(&path);
    stopped_by_signal()?;
    written?;
    waited?;
    bytes
}

/// Run `cmd` with `sh -c` with all three streams inherited and wait
/// (system). Err only when the shell cannot be started. As with C system,
/// Ctrl-C stops the command and is no signal to ed.
pub fn shell_system(cmd: &str) -> io::Result<()> {
    sh(cmd).status()?;
    signal::take_interrupt();
    Ok(())
}

fn stopped_by_signal() -> io::Result<()> {
    signal::check().map_err(|_| io::Error::other("signal pending"))
}

fn write_all_stdin(child: &mut std::process::Child, data: &[u8]) -> io::Result<()> {
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(data)?;
    }
    Ok(())
}
