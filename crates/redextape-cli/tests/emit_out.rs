//! Where `emit -o` writes, through the real binary: the path is the user's own, and what is already
//! at it decides how it is written. `tests/cmd/emit_out_missing_dir` holds the message for a path
//! that cannot be written.
//!
//! `#![allow(clippy::unwrap_used)]` at file level, as in `config_cli.rs`: `clippy.toml`'s in-tests
//! exemptions do not reach a free helper in a `tests/` target.
#![allow(clippy::unwrap_used)]

use assert_cmd::Command;
use redextape_test_support::ScratchDir;

/// A directory holding `p.rxt`, and what `emit p.rxt --lang rxm` prints for it.
fn case(name: &str) -> (ScratchDir, String) {
    let dir = ScratchDir::new(&format!("emit-out-{name}")).unwrap();
    std::fs::write(dir.join("p.rxt"), "1 + 2\n").unwrap();
    let printed = emit(&dir, &[]);
    assert!(printed.status.success(), "stderr: {}", String::from_utf8_lossy(&printed.stderr));
    let listing = String::from_utf8(printed.stdout).unwrap();
    assert!(listing.contains("halt"), "the listing of `1 + 2`: {listing}");
    (dir, listing)
}

/// `redextape --no-config emit p.rxt --lang rxm`, then `rest`, run in `dir`.
fn emit(dir: &ScratchDir, rest: &[&str]) -> std::process::Output {
    Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(dir.path())
        .args(["--no-config", "emit", "p.rxt", "--lang", "rxm"])
        .args(rest)
        .output()
        .unwrap()
}

/// Runs `emit -o dest` in `dir`, which must exit 0 and print nothing.
fn emit_to(dir: &ScratchDir, dest: &str) {
    let out = emit(dir, &["-o", dest]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!((out.stdout, out.stderr), (Vec::new(), Vec::new()));
}

#[test]
fn a_new_file_and_an_old_one_both_end_up_holding_the_listing() {
    let (dir, listing) = case("plain");
    std::fs::write(dir.join("old.rxm"), "something else").unwrap();
    for dest in ["new.rxm", "old.rxm"] {
        emit_to(&dir, dest);
        assert_eq!(std::fs::read_to_string(dir.join(dest)).unwrap(), listing, "{dest}");
    }
    let mut left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    left.sort();
    assert_eq!(left, ["new.rxm", "old.rxm", "p.rxt"], "and no temporary is left");
}

// Only the system's directories of descriptors are special, not one a user gave the same name.
#[test]
fn a_file_in_a_users_directory_called_fd_is_replaced_like_any_other() {
    let (dir, listing) = case("own-fd");
    std::fs::create_dir(dir.join("fd")).unwrap();
    std::fs::write(dir.join("fd/3"), "something else").unwrap();
    emit_to(&dir, "fd/3");
    assert_eq!(std::fs::read_to_string(dir.join("fd/3")).unwrap(), listing);
}

// A rename onto the link's own name would leave a regular file there and the file it named unwritten.
#[cfg(unix)]
#[test]
fn a_symlink_stays_a_link_and_the_file_it_names_is_written() {
    let (dir, listing) = case("symlink");
    std::fs::create_dir(dir.join("real")).unwrap();
    std::fs::write(dir.join("real/target.txt"), "old").unwrap();
    std::os::unix::fs::symlink("real/target.txt", dir.join("link.rxm")).unwrap();

    emit_to(&dir, "link.rxm");

    assert!(std::fs::symlink_metadata(dir.join("link.rxm")).unwrap().file_type().is_symlink(), "the link survives");
    assert_eq!(std::fs::read_to_string(dir.join("real/target.txt")).unwrap(), listing);
}

// Each link is relative to its own directory, not to the one the command runs in.
#[cfg(unix)]
#[test]
fn a_symlink_to_no_file_stays_a_link_and_the_file_it_names_is_created() {
    let (dir, listing) = case("dangling");
    std::fs::create_dir_all(dir.join("sub/deep")).unwrap();
    std::os::unix::fs::symlink("sub/next.rxm", dir.join("link.rxm")).unwrap();
    std::os::unix::fs::symlink("deep/absent.txt", dir.join("sub/next.rxm")).unwrap();

    emit_to(&dir, "link.rxm");

    for link in ["link.rxm", "sub/next.rxm"] {
        assert!(std::fs::symlink_metadata(dir.join(link)).unwrap().file_type().is_symlink(), "{link} survives");
    }
    assert_eq!(std::fs::read_to_string(dir.join("sub/deep/absent.txt")).unwrap(), listing);
}

// The pipe is held open for reading and writing here, so the binary's open of it does not wait for a
// reader and what it wrote can be read back after it has exited.
#[cfg(unix)]
#[test]
fn a_fifo_is_written_to_and_stays_a_fifo() {
    use std::io::Read;
    use std::os::unix::fs::FileTypeExt;

    let (dir, listing) = case("fifo");
    let fifo = dir.join("pipe");
    let made = std::process::Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(made.success(), "mkfifo");
    let mut held = std::fs::OpenOptions::new().read(true).write(true).open(&fifo).unwrap();

    emit_to(&dir, "pipe");

    assert!(std::fs::symlink_metadata(&fifo).unwrap().file_type().is_fifo(), "the pipe is not replaced by a file");
    let mut got = vec![0; listing.len()];
    held.read_exact(&mut got).unwrap();
    assert_eq!(String::from_utf8(got).unwrap(), listing);
}

/// Runs `script` with `sh` in `dir`, where `emit` is `redextape --no-config emit p.rxt`.
#[cfg(unix)]
fn sh(dir: &ScratchDir, script: &str) -> std::process::Output {
    let script = format!("emit() {{ \"$BIN\" --no-config emit p.rxt \"$@\"; }}; {script}");
    let bin = env!("CARGO_BIN_EXE_redextape");
    std::process::Command::new("sh").args(["-c", &script]).current_dir(dir.path()).env("BIN", bin).output().unwrap()
}

// The file size limit fails the write partway: `ulimit -f 1` allows 512 or 1,024 bytes, and the machine is
// larger. The signal is ignored so that the write returns an error, as one to a full disk does. A coverage run
// writes a profile at exit, which the limit would cut short, and one short profile fails the whole report.
#[cfg(unix)]
#[test]
fn a_failed_write_through_a_symlink_to_no_file_leaves_no_part_of_one() {
    let (dir, _) = case("dangling-fails");
    std::os::unix::fs::symlink("absent.tm", dir.join("link.tm")).unwrap();

    let out = sh(&dir, "trap '' XFSZ; ulimit -f 1; export LLVM_PROFILE_FILE=/dev/null; emit --lang tm -o link.tm");

    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.starts_with("cannot write `link.tm`: "), "{stderr}");
    let mut left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    left.sort();
    assert_eq!(left, ["link.tm", "p.rxt"], "neither the file nor a temporary");
}

#[cfg(unix)]
#[test]
fn a_loop_of_symlinks_is_refused_by_name() {
    let (dir, _) = case("loop");
    std::os::unix::fs::symlink("b.rxm", dir.join("a.rxm")).unwrap();
    std::os::unix::fs::symlink("a.rxm", dir.join("b.rxm")).unwrap();

    let out = emit(&dir, &["-o", "a.rxm"]);

    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.starts_with("cannot write `a.rxm`: ") && stderr.contains("symbolic links"), "{stderr}");
    for link in ["a.rxm", "b.rxm"] {
        assert!(std::fs::symlink_metadata(dir.join(link)).unwrap().file_type().is_symlink(), "{link} survives");
    }
}

/// Runs a group of commands whose standard output is `out.txt`, opened with `redirect`: a header, `emit -o dest`,
/// a footer. Everything must be in `out.txt` in that order, after what `>>` keeps.
#[cfg(unix)]
fn writes_between_its_neighbours(dir: &ScratchDir, listing: &str, redirect: &str, dest: &str) {
    let what = format!("`-o {dest}` with `{redirect}`");
    std::fs::write(dir.join("out.txt"), "KEEP-ME\n").unwrap();
    let out = sh(dir, &format!("{{ echo HEADER; emit --lang rxm -o {dest}; echo FOOTER; }} {redirect} out.txt"));
    assert!(out.status.success(), "{what}: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!((out.stdout, out.stderr), (Vec::new(), Vec::new()), "{what}");
    let kept = if redirect == ">>" { "KEEP-ME\n" } else { "" };
    let want = format!("{kept}HEADER\n{listing}FOOTER\n");
    assert_eq!(std::fs::read_to_string(dir.join("out.txt")).unwrap(), want, "{what}");
}

// The shell goes on writing to the file it opened. A file renamed over that one would take its name, and what
// the shell had written, and writes afterwards, would be in a file with no name.
#[cfg(unix)]
#[test]
fn standard_output_by_a_descriptors_name_is_written_as_standard_output() {
    let (dir, listing) = case("stdout");
    std::os::unix::fs::symlink("/dev/stdout", dir.join("link")).unwrap();
    let proc = cfg!(target_os = "linux").then_some("/proc/self/fd/1");
    for redirect in [">>", ">"] {
        for dest in ["/dev/stdout", "/dev/fd/1", "/dev/fd/3 3>&1", "link"].into_iter().chain(proc) {
            writes_between_its_neighbours(&dir, &listing, redirect, dest);
        }
    }
    let mut left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    left.sort();
    assert_eq!(left, ["link", "out.txt", "p.rxt"], "and no temporary is left");
}

// The shell has the file open for writing, and its mode then forbids anyone else to open it so.
#[cfg(unix)]
#[test]
fn standard_output_is_written_when_its_file_may_not_be_opened_for_writing() {
    let (dir, listing) = case("stdout-read-only");
    let out = sh(&dir, "umask 0222; { umask 0022; emit --lang rxm -o /dev/stdout; } > out.txt");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("out.txt")).unwrap(), listing);
}

// The file's own path names the file and not the descriptor, whoever has it open.
#[cfg(unix)]
#[test]
fn the_file_standard_output_goes_to_is_replaced_by_its_own_path() {
    let (dir, listing) = case("stdout-plain");
    std::fs::write(dir.join("out.txt"), "REPLACED\n").unwrap();
    let out = sh(&dir, "{ echo HEADER; emit --lang rxm -o out.txt; } >> out.txt");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("out.txt")).unwrap(), listing);
}

#[cfg(target_os = "linux")]
#[test]
fn a_failed_write_to_standard_output_by_name_names_the_path() {
    let (dir, _) = case("stdout-full");
    let out = sh(&dir, "emit --lang rxm -o /dev/stdout > /dev/full");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.starts_with("cannot write `/dev/stdout`: "), "{stderr}");
}

// `echo` prints the path as the shell expands it, which is the one the message must name. The status goes to the
// file afterwards, through the descriptor: it is there only if the file still has its name.
#[cfg(unix)]
#[test]
fn a_file_named_by_another_descriptor_is_refused_and_keeps_its_contents() {
    let (dir, _) = case("descriptor");
    std::os::unix::fs::symlink("/dev/fd/3", dir.join("link")).unwrap();
    let linux: &[&str] = &["/proc/self/fd/3", "/proc/thread-self/fd/3", "/proc/$$/fd/3"];
    let dests = ["/dev/fd/3", "link"].iter().chain(if cfg!(target_os = "linux") { linux } else { &[] });
    for dest in dests {
        std::fs::write(dir.join("out.txt"), "KEEP-ME\n").unwrap();
        let emit = format!("emit --lang rxm -o {dest}");
        let out = sh(&dir, &format!("{{ echo {dest}; {emit}; echo \"status $?\" >&3; }} 3>> out.txt"));
        let path = String::from_utf8(out.stdout).unwrap();
        let want = format!(
            "cannot write `{}`: it is a file that is already open; redirect standard output to it\n",
            path.trim_end()
        );
        assert_eq!(String::from_utf8(out.stderr).unwrap(), want);
        assert_eq!(std::fs::read_to_string(dir.join("out.txt")).unwrap(), "KEEP-ME\nstatus 2\n", "{dest}");
    }
    let mut left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    left.sort();
    assert_eq!(left, ["link", "out.txt", "p.rxt"], "and no temporary is left");
}

// As `-o >(cat)` does, which gives a path to a pipe. Standard output goes elsewhere, so the pipe is not it.
#[cfg(unix)]
#[test]
fn a_pipe_named_by_its_descriptor_is_written_to() {
    let (dir, listing) = case("descriptor-pipe");
    let out = sh(&dir, "{ emit --lang rxm -o /dev/fd/3 3>&1 >/dev/null; } | cat");
    assert_eq!(String::from_utf8(out.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), listing);
}
