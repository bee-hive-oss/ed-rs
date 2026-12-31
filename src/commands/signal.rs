//! Signal handling for SIGHUP, SIGINT and SIGQUIT (signal.c).
//!
//! Ports the SIGHUP, SIGINT and SIGQUIT parts of GNU ed 1.22.6 signal.c.
//!
//! Rust's standard library has no signal API and this crate has no
//! dependencies, so the few libc calls used here are declared in an
//! extern "C" block. The handlers only set an atomic flag and write one
//! byte to a self-pipe, which is async-signal-safe. std retries reads
//! that fail with EINTR, so a blocked stdin read would not notice a
//! signal by itself. Instead SignalStdin wraps the editor's stdin and
//! waits with poll on both stdin and the self-pipe, returning an error
//! when a signal byte arrives so the command loop can act on the flag.
//!
//! The hang-up file is written by the command loop (main_loop.rs), not
//! inside the handler, because the buffer lives in safe Rust state.

#![allow(dead_code)]

use std::io::{self, BufRead, Read};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

const SIGHUP: i32 = 1;
const SIGINT: i32 = 2;
const SIGQUIT: i32 = 3;
const SIG_IGN: usize = 1;
const POLLIN: i16 = 1;
const POLLERR: i16 = 8;
const POLLHUP: i16 = 16;
const POLLNVAL: i16 = 32;

static HUP_PENDING: AtomicBool = AtomicBool::new(false);
static INT_PENDING: AtomicBool = AtomicBool::new(false);
static PIPE_R: AtomicI32 = AtomicI32::new(-1);
static PIPE_W: AtomicI32 = AtomicI32::new(-1);

#[repr(C)]
struct SigAction {
    handler: usize,
    mask: [u8; 128],
    flags: i32,
    restorer: usize,
}

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn sigaction(signum: i32, act: *const SigAction, old: *mut SigAction) -> i32;
    fn pipe(fds: *mut i32) -> i32;
    fn write(fd: i32, buf: *const std::ffi::c_void, count: usize) -> isize;
    fn read(fd: i32, buf: *mut std::ffi::c_void, count: usize) -> isize;
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
}

extern "C" fn on_signal(signum: i32) {
    if signum == SIGHUP {
        HUP_PENDING.store(true, Ordering::SeqCst);
    } else if signum == SIGINT {
        INT_PENDING.store(true, Ordering::SeqCst);
    }
    let fd = PIPE_W.load(Ordering::SeqCst);
    if fd >= 0 {
        let byte = b'x';
        // A full pipe already holds a wake-up byte; nothing else to do.
        unsafe {
            write(fd, (&byte as *const u8).cast(), 1);
        }
    }
}

fn install(signum: i32, handler: usize) -> bool {
    let act = SigAction {
        handler,
        mask: [0; 128],
        flags: 0,
        restorer: 0,
    };
    unsafe { sigaction(signum, &act, std::ptr::null_mut()) == 0 }
}

/// Create the self-pipe, install the SIGHUP and SIGINT handlers, and ignore
/// SIGQUIT, which would end the editor without saving the buffer.
/// Returns false when signals could not be installed; the editor then
/// runs without signal handling, as it did before.
pub fn install_handlers() -> bool {
    if PIPE_R.load(Ordering::SeqCst) < 0 {
        let mut fds = [-1i32; 2];
        if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
            return false;
        }
        PIPE_R.store(fds[0], Ordering::SeqCst);
        PIPE_W.store(fds[1], Ordering::SeqCst);
    }
    let handler = on_signal as *const () as usize;
    install(SIGQUIT, SIG_IGN) && install(SIGHUP, handler) && install(SIGINT, handler)
}

/// True when a hang-up arrived and has not been handled yet.
pub fn take_hangup() -> bool {
    HUP_PENDING.swap(false, Ordering::SeqCst)
}

/// True when an interrupt arrived and has not been handled yet.
pub fn take_interrupt() -> bool {
    INT_PENDING.swap(false, Ordering::SeqCst)
}

/// True when either signal is pending.
pub fn any_pending() -> bool {
    HUP_PENDING.load(Ordering::SeqCst) || INT_PENDING.load(Ordering::SeqCst)
}

fn drain_pipe() {
    let fd = PIPE_R.load(Ordering::SeqCst);
    if fd < 0 {
        return;
    }
    let mut buf = [0u8; 64];
    loop {
        let mut pfd = PollFd { fd, events: POLLIN, revents: 0 };
        let n = unsafe { poll(&mut pfd, 1, 0) };
        if n <= 0 || pfd.revents & POLLIN == 0 {
            return;
        }
        let got = unsafe { read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if got <= 0 {
            return;
        }
    }
}

/// Wait until stdin can be read or a signal is pending.
/// Returns true when the caller should report a signal instead of reading.
fn wait_for_input_or_signal() -> io::Result<bool> {
    let pipe_r = PIPE_R.load(Ordering::SeqCst);
    if pipe_r < 0 {
        return Ok(false);
    }
    loop {
        if any_pending() {
            drain_pipe();
            return Ok(true);
        }
        let mut fds = [
            PollFd { fd: 0, events: POLLIN, revents: 0 },
            PollFd { fd: pipe_r, events: POLLIN, revents: 0 },
        ];
        let n = unsafe { poll(fds.as_mut_ptr(), 2, -1) };
        if n < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        if fds[1].revents & POLLIN != 0 || any_pending() {
            drain_pipe();
            return Ok(true);
        }
        if fds[0].revents & (POLLIN | POLLERR | POLLHUP | POLLNVAL) != 0 {
            return Ok(false);
        }
    }
}

fn signal_error() -> io::Error {
    io::Error::other("signal pending")
}

/// Stdin wrapper that stops a blocked read when SIGHUP or SIGINT arrives.
pub struct SignalStdin {
    inner: Box<dyn BufRead>,
}

impl SignalStdin {
    pub fn new(inner: Box<dyn BufRead>) -> Self {
        Self { inner }
    }
}

impl Read for SignalStdin {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if wait_for_input_or_signal()? {
            return Err(signal_error());
        }
        self.inner.read(buf)
    }
}

impl BufRead for SignalStdin {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if wait_for_input_or_signal()? {
            return Err(signal_error());
        }
        self.inner.fill_buf()
    }

    fn consume(&mut self, amt: usize) {
        self.inner.consume(amt);
    }
}

/// Where the hang-up save ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HupSave {
    /// Nothing written: the buffer is empty or not modified. Exit 0.
    Nothing,
    /// Written to ed.hup or $HOME/ed.hup. Exit 0.
    Saved,
    /// Both writes failed, or there is no home folder. Exit 1.
    Failed,
}

/// Write the hang-up file the way GNU ed's sighup_handler does.
///
/// When the buffer has at least one line and is modified, write the whole
/// buffer to ed.hup in dir. If that fails, write $HOME/ed.hup.
/// write does the actual write and returns true on success.
pub fn save_hup<W>(
    lines: usize,
    modified: bool,
    dir: &std::path::Path,
    home: Option<&std::path::Path>,
    mut write: W,
) -> HupSave
where
    W: FnMut(&std::path::Path) -> bool,
{
    if lines == 0 || !modified {
        return HupSave::Nothing;
    }
    if write(&dir.join("ed.hup")) {
        return HupSave::Saved;
    }
    match home {
        Some(home) if !home.as_os_str().is_empty() => {
            if write(&home.join("ed.hup")) {
                HupSave::Saved
            } else {
                HupSave::Failed
            }
        }
        _ => HupSave::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::{install_handlers, save_hup, HupSave, SIGQUIT};
    use std::path::{Path, PathBuf};

    extern "C" {
        fn raise(signum: i32) -> i32;
    }

    #[test]
    fn sigquit_does_not_end_the_process() {
        assert!(install_handlers());
        assert_eq!(unsafe { raise(SIGQUIT) }, 0);
    }

    #[test]
    fn unmodified_or_empty_buffer_writes_nothing() {
        let mut calls = 0;
        let mut w = |_: &Path| {
            calls += 1;
            true
        };
        assert_eq!(save_hup(3, false, Path::new("."), None, &mut w), HupSave::Nothing);
        assert_eq!(save_hup(0, true, Path::new("."), None, &mut w), HupSave::Nothing);
        assert_eq!(calls, 0);
    }

    #[test]
    fn modified_buffer_writes_ed_hup_in_the_current_folder() {
        let mut seen: Vec<PathBuf> = Vec::new();
        let result = save_hup(2, true, Path::new("/work"), Some(Path::new("/home/bee")), |p| {
            seen.push(p.to_path_buf());
            true
        });
        assert_eq!(result, HupSave::Saved);
        assert_eq!(seen, vec![PathBuf::from("/work/ed.hup")]);
    }

    #[test]
    fn falls_back_to_home_when_the_current_folder_fails() {
        let mut seen: Vec<PathBuf> = Vec::new();
        let result = save_hup(2, true, Path::new("/ro"), Some(Path::new("/home/bee")), |p| {
            seen.push(p.to_path_buf());
            p.starts_with("/home/bee")
        });
        assert_eq!(result, HupSave::Saved);
        assert_eq!(
            seen,
            vec![PathBuf::from("/ro/ed.hup"), PathBuf::from("/home/bee/ed.hup")]
        );
    }

    #[test]
    fn fails_when_both_writes_fail_or_home_is_missing() {
        assert_eq!(
            save_hup(1, true, Path::new("/ro"), Some(Path::new("/home/bee")), |_| false),
            HupSave::Failed
        );
        assert_eq!(
            save_hup(1, true, Path::new("/ro"), None, |_| false),
            HupSave::Failed
        );
        assert_eq!(
            save_hup(1, true, Path::new("/ro"), Some(Path::new("")), |_| false),
            HupSave::Failed
        );
    }
}
