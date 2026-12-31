//! Ctrl-C (SIGINT) while a command runs. ed-rs has to go on with the buffer
//! as it was, like GNU ed.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Append a line, start `command`, which must create the file `here` and then
/// take a second, interrupt ed-rs, and save. Returns stdout and the file.
fn interrupted(name: &str, command: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("ed-rs-ctrl-c-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("f"), "a\nb\n").unwrap();
    let mut ed = Command::new(env!("CARGO_BIN_EXE_ed-rs"))
        .args(["-s", "f"])
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = ed.stdin.take().unwrap();
    write!(stdin, "$a\nnew\n.\n{command}\n").unwrap();
    while !Path::new(&dir.join("here")).exists() {
        std::thread::sleep(Duration::from_millis(5));
    }
    // The kill of the shell: the check image has no kill program.
    assert!(Command::new("sh")
        .args(["-c", &format!("kill -INT {}", ed.id())])
        .status()
        .unwrap()
        .success());
    // The pipe is broken when ed-rs has ended.
    let _ = stdin.write_all(b"w\nq\n");
    drop(stdin);
    let mut out = String::new();
    ed.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    assert!(
        ed.wait().unwrap().success(),
        "ed-rs ended without saving, after {out:?}"
    );
    let saved = std::fs::read_to_string(dir.join("f")).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    (out, saved)
}

#[test]
fn a_shell_escape_is_no_reason_to_stop() {
    let (out, saved) = interrupted("escape", "!touch here; sleep 1");
    assert_eq!((out.as_str(), saved.as_str()), ("", "a\nb\nnew\n"));
}

#[test]
fn a_filter_leaves_the_lines_alone() {
    let (out, saved) = interrupted("filter", "1,2!touch here; sleep 1; echo x");
    assert_eq!((out.as_str(), saved.as_str()), ("\n?\n", "a\nb\nnew\n"));
}

#[test]
fn reading_from_a_command_adds_nothing() {
    let (out, saved) = interrupted("read", "r !touch here; sleep 1; echo x");
    assert_eq!((out.as_str(), saved.as_str()), ("\n?\n", "a\nb\nnew\n"));
}

#[test]
fn writing_to_a_command_ends_with_one_question_mark() {
    let (out, saved) = interrupted("write", "w !cat; touch here; sleep 1");
    assert_eq!(
        (out.as_str(), saved.as_str()),
        ("a\nb\nnew\n\n?\n", "a\nb\nnew\n")
    );
}

#[test]
fn a_long_global_command_is_cut_short() {
    let start = std::time::Instant::now();
    let (out, _) = interrupted(
        "long",
        "1,$!yes a | head -3000\ng/^/1!touch here; sleep .01; cat",
    );
    assert_eq!(out, "\n?\n");
    assert!(start.elapsed() < Duration::from_secs(20));
}
