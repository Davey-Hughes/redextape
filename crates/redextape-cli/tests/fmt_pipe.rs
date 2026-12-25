//! `fmt` on a path that is not a regular file, through the real binary: a named pipe stands for them all.
//!
//! `#![allow(clippy::unwrap_used)]` at file level, as in `config_cli.rs`: `clippy.toml`'s in-tests
//! exemptions do not reach a free helper in a `tests/` target.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::os::unix::fs::FileTypeExt;
use std::path::PathBuf;

use assert_cmd::Command;
use redextape_test_support::ScratchDir;

const UNFORMATTED: &str = "let   x=1;\nx+1";

/// A directory holding a named pipe, `q.rxt`, and the pipe's path.
fn pipe(name: &str) -> (ScratchDir, PathBuf) {
    let dir = ScratchDir::new(&format!("fmt-pipe-{name}")).unwrap();
    let path = dir.join("q.rxt");
    assert!(std::process::Command::new("mkfifo").arg(&path).status().unwrap().success(), "mkfifo");
    (dir, path)
}

/// `redextape --no-config fmt`, then `rest`, in `dir`. A run that waits on the pipe is killed, and so fails.
fn fmt(dir: &ScratchDir, rest: &[&str]) -> std::process::Output {
    Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(dir.path())
        .args(["--no-config", "fmt"])
        .args(rest)
        .timeout(std::time::Duration::from_secs(20))
        .output()
        .unwrap()
}

// The pipe is held open here, with a program in it, so what `fmt` reads from it is seen to be gone.
#[test]
fn a_named_pipe_is_refused_and_keeps_what_is_in_it() {
    let (dir, path) = pipe("refused");
    std::fs::write(dir.join("next.rxt"), UNFORMATTED).unwrap();
    let mut held = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
    held.write_all(UNFORMATTED.as_bytes()).unwrap();

    let out = fmt(&dir, &["q.rxt", "next.rxt"]);

    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let want = "error: `q.rxt` is not a regular file, so `fmt` cannot format it in place\n  \
                `fmt --check` reads it and prints what would change, and `fmt -` formats standard input\n";
    assert_eq!(String::from_utf8(out.stderr).unwrap(), want);
    assert!(std::fs::symlink_metadata(&path).unwrap().file_type().is_fifo(), "still a pipe");
    let mut left = vec![0; UNFORMATTED.len()];
    held.read_exact(&mut left).unwrap();
    assert_eq!(left, UNFORMATTED.as_bytes());
    let next = std::fs::read_to_string(dir.join("next.rxt")).unwrap();
    assert_eq!(next, redextape_core::format(UNFORMATTED).unwrap(), "the file after it is formatted");
}

// As `fmt --check <(…)` does, which gives a path to a pipe.
#[test]
fn check_reads_a_named_pipe_and_prints_the_diff() {
    let (dir, path) = pipe("check");
    let writer = std::thread::spawn(move || std::fs::write(path, UNFORMATTED));

    let out = fmt(&dir, &["--check", "q.rxt"]);

    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("q.rxt (before)") && text.contains("+let x = 1;"), "{text}");
    writer.join().unwrap().unwrap();
}
