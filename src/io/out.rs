//! Standard output and standard error for the editor.
//!
//! GNU ed does not check these writes. A full disk or a closed pipe on the
//! reading side must not stop a script before its `w`, and Rust's `println!`
//! would even panic and lose the buffer. So the writers here drop every
//! error. Text goes out as one byte per char, like all other text (see
//! [`crate::io::bytes`]), where `println!` would write its UTF-8 form.

#![allow(dead_code)]

use std::io::{self, Write};

/// A writer that reports success even when the write failed.
pub struct Unchecked<W: Write>(pub W);

impl<W: Write> Write for Unchecked<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let _ = self.0.write_all(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = self.0.flush();
        Ok(())
    }
}

pub fn stdout() -> Unchecked<io::Stdout> {
    Unchecked(io::stdout())
}

pub fn stderr() -> Unchecked<io::Stderr> {
    Unchecked(io::stderr())
}

/// Write `text` to standard output.
pub fn print(text: &str) {
    let _ = crate::io::bytes::write_text(&mut stdout(), text);
}

/// Write `text` to standard error.
pub fn eprint(text: &str) {
    let _ = crate::io::bytes::write_text(&mut stderr(), text);
}

#[cfg(test)]
mod tests {
    use super::Unchecked;
    use std::io::{self, Write};

    struct Full;

    impl Write for Full {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::StorageFull))
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::from(io::ErrorKind::StorageFull))
        }
    }

    /// The count after a successful `w` is not part of the write.
    #[test]
    fn a_failed_message_does_not_fail_the_command() {
        let mut out = Unchecked(Full);
        assert!(writeln!(out, "?").is_ok());
        assert!(out.flush().is_ok());
        let path = std::env::temp_dir().join(format!("ed-rs-out-{}", std::process::id()));
        let name = crate::io::bytes::decode(path.as_os_str().as_encoded_bytes());
        let lines = ["a".to_string()];
        let written = crate::io::write::write_file(&lines, false, &name, false, (1, 1), false, &mut out);
        assert_eq!(written, Ok(1));
        assert_eq!(std::fs::read(&path).unwrap(), b"a\n");
        let _ = std::fs::remove_file(path);
    }
}
