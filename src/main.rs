mod address;
mod buffer;
mod cli;
mod commands;
mod io;
mod regex;

fn main() {
    let code = apply(cli::parse_args(program_args()));
    // `process::exit` skips flushing Rust's stdio buffers.
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let _ = std::io::Write::flush(&mut std::io::stderr());
    std::process::exit(code);
}

/// Command-line arguments as one char per byte.
///
/// `std::env::args` panics when an argument is not UTF-8. GNU ed accepts
/// any bytes, so each `args_os` value is decoded with [`crate::io::bytes::decode`].
fn program_args() -> Vec<String> {
    std::env::args_os().map(|arg| arg_from_os(&arg)).collect()
}

fn arg_from_os(arg: &std::ffi::OsStr) -> String {
    use std::os::unix::ffi::OsStrExt;
    crate::io::bytes::decode(arg.as_bytes())
}

/// Print help, version, or a parse error, and return the process status.
/// [`cli::Action::Run`] enters the editor.
fn store_quiet(quiet: bool) {
    crate::io::read::QUIET.store(quiet, std::sync::atomic::Ordering::Relaxed);
}

fn apply(action: cli::Action) -> i32 {
    match action {
        cli::Action::Run(opts) => {
            store_quiet(opts.quiet);
            commands::run(opts)
        }
        cli::Action::Help(text) => {
            io::out::print(&text);
            0
        }
        cli::Action::Version(text) => {
            io::out::print(&text);
            0
        }
        cli::Action::Error(text) => {
            io::out::eprint(&text);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_and_version_exit_zero() {
        let help = cli::parse_args(["ed-rs".to_string(), "-h".to_string()]);
        assert!(matches!(help, cli::Action::Help(_)));
        assert_eq!(apply(help), 0);

        let version = cli::parse_args(["ed-rs".to_string(), "--version".to_string()]);
        assert!(matches!(version, cli::Action::Version(_)));
        assert_eq!(apply(version), 0);
    }

    #[test]
    fn option_errors_exit_one() {
        let bad = cli::parse_args(["ed-rs".to_string(), "--nope".to_string()]);
        assert!(matches!(bad, cli::Action::Error(_)));
        assert_eq!(apply(bad), 1);

        let missing = cli::parse_args(["ed-rs".to_string(), "-p".to_string()]);
        assert_eq!(apply(missing), 1);
    }

    #[test]
    fn argument_bytes_decode_one_char_per_byte() {
        use std::os::unix::ffi::OsStrExt;
        let os = std::ffi::OsStr::from_bytes(b"caf\xe9");
        assert_eq!(arg_from_os(os), "caf\u{e9}");
        assert_eq!(crate::io::bytes::encode(&arg_from_os(os)), b"caf\xe9");
    }

    #[test]
    fn quiet_option_sets_the_file_error_flag() {
        use std::sync::atomic::Ordering;
        let prev = crate::io::read::QUIET.load(Ordering::Relaxed);

        let with_q = cli::parse_args(["ed-rs".to_string(), "-q".to_string()]);
        let cli::Action::Run(opts) = with_q else {
            panic!("expected run");
        };
        store_quiet(opts.quiet);
        assert!(crate::io::read::QUIET.load(Ordering::Relaxed));

        let plain = cli::parse_args(["ed-rs".to_string()]);
        let cli::Action::Run(opts) = plain else {
            panic!("expected run");
        };
        store_quiet(opts.quiet);
        assert!(!crate::io::read::QUIET.load(Ordering::Relaxed));

        crate::io::read::QUIET.store(prev, Ordering::Relaxed);
    }
}
