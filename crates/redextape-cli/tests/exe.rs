//! `redextape emit --lang exe`, through the real binary: each executable it writes is run, and each way it can fail
//! leaves the directory as it was.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::ffi::OsStr;
use std::fs::{self, Permissions};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

use redextape_test_support::ScratchDir;

/// Whether an executable can be linked here. Without a C compiler a test prints that it is skipped, as
/// `aot_oracle.rs` does.
fn can_link(test: &str) -> bool {
    let found = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("cc").is_file()));
    if !found {
        eprintln!("SKIP {test}: no `cc` on PATH");
    }
    found
}

/// `redextape --no-config`, to be run in `dir`.
fn redextape(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_redextape"));
    command.current_dir(dir).arg("--no-config");
    command
}

/// `emit PROGRAM --lang exe -o prog` with `flags`, to be run in `dir`.
fn emit_exe(dir: &Path, program: &Path, flags: &[&str]) -> Command {
    let mut command = redextape(dir);
    command.arg("emit").arg(program).args(["--lang", "exe", "-o", "prog"]).args(flags);
    command
}

/// Runs `command`, which must exit `0` and print nothing.
fn succeeds(command: &mut Command) {
    let out = command.output().unwrap();
    assert_eq!(answer(&out), (String::new(), String::new(), Some(0)), "{command:?}");
}

/// A run's standard output, standard error and exit code.
fn answer(out: &Output) -> (String, String, Option<i32>) {
    (String::from_utf8(out.stdout.clone()).unwrap(), String::from_utf8(out.stderr.clone()).unwrap(), out.status.code())
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// A shell script at `path` that anyone may run.
fn script(path: &Path, text: &str) {
    fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
    fs::set_permissions(path, Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn an_executable_prints_what_reference_prints() {
    if !can_link("an_executable_prints_what_reference_prints") {
        return;
    }
    let sources = ScratchDir::new("exe-sources").unwrap();
    let written = [
        ("empty.rxt", "[]", "[]\n"),
        ("function.rxt", "|x| x", "<fn>\n"),
        ("function.rxml", "let main = fun x -> x\n", "<fun>\n"),
        ("strings.rxt", "[\"h\\ti\", \"\"]", "[\"h\\ti\", \"\"]\n"),
        ("list.rxc", "list<int> main() { return {1, 2}; }", "{1, 2}\n"),
        ("list.rxml", "let main = [1; 2]\n", "[1; 2]\n"),
    ];
    let mut programs = Vec::new();
    for (name, src, printed) in written {
        fs::write(sources.join(name), src).unwrap();
        programs.push((sources.join(name), printed));
    }
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/examples");
    programs.extend(["map-fold.rxt", "map-fold.rxc", "map-fold.rxml"].map(|name| (examples.join(name), "9\n")));
    for (program, printed) in programs {
        let want = (printed.to_owned(), String::new(), Some(0));
        let reference = redextape(sources.path()).arg("run").arg(&program).output().unwrap();
        assert_eq!(answer(&reference), want, "{}", program.display());
        for level in ["-O0", "-O2"] {
            let dir = ScratchDir::new("exe-prints").unwrap();
            succeeds(&mut emit_exe(dir.path(), &program, &[level]));
            let ran = Command::new(dir.join("prog")).output().unwrap();
            assert_eq!(answer(&ran), want, "{} {level}", program.display());
        }
    }
}

#[test]
fn an_executable_reports_a_fault_and_a_cap_by_its_own_codes() {
    if !can_link("an_executable_reports_a_fault_and_a_cap_by_its_own_codes") {
        return;
    }
    let endless = "let mut i = 0; while i < 1 { i = 0; } i";
    for (src, said, code) in [("head([])", "fault: head of empty list\n", 2), (endless, "hit cap\n", 3)] {
        let dir = ScratchDir::new("exe-codes").unwrap();
        fs::write(dir.join("p.rxt"), src).unwrap();
        succeeds(&mut emit_exe(dir.path(), Path::new("p.rxt"), &[]));
        let ran = Command::new(dir.join("prog")).output().unwrap();
        assert_eq!(answer(&ran), (String::new(), said.to_owned(), Some(code)), "{src}");
    }
}

/// Each program is well inside a native run's limits, and past much smaller ones.
#[test]
fn an_executable_has_the_native_runs_limits() {
    if !can_link("an_executable_has_the_native_runs_limits") {
        return;
    }
    let deep = "fn count(n: Nat) -> Nat { if n == 0 { 0 } else { 1 + count(n - 1) } } count(5000)";
    let long = "let mut xs = []; let mut i = 0; while i < 3000 { xs = cons(i, xs); i = i + 1; } xs";
    let items: Vec<String> = (0..3000).rev().map(|i| i.to_string()).collect();
    for (src, printed) in [(deep, "5000\n".to_owned()), (long, format!("[{}]\n", items.join(", ")))] {
        let dir = ScratchDir::new("exe-limits").unwrap();
        fs::write(dir.join("p.rxt"), src).unwrap();
        succeeds(&mut emit_exe(dir.path(), Path::new("p.rxt"), &[]));
        let ran = Command::new(dir.join("prog")).output().unwrap();
        assert_eq!(answer(&ran), (printed, String::new(), Some(0)), "{src}");
    }
}

#[test]
fn it_builds_from_outside_the_checkout_to_a_relative_path() {
    if !can_link("it_builds_from_outside_the_checkout_to_a_relative_path") {
        return;
    }
    let dir = ScratchDir::new("exe-relative").unwrap();
    let out = assert_cmd::Command::from_std(emit_exe(dir.path(), Path::new("-"), &[])).write_stdin("1 + 2").output();
    assert_eq!(answer(&out.unwrap()), (String::new(), String::new(), Some(0)));
    assert_eq!(names_in(dir.path()), ["prog"]);
    let ran = Command::new(dir.join("prog")).output().unwrap();
    assert_eq!(answer(&ran), ("3\n".to_owned(), String::new(), Some(0)));
}

/// The first build leaves a good runtime on disk, so a build that fell back to it would replace `prog`.
#[test]
fn a_failed_build_leaves_the_old_file_and_nothing_beside_it() {
    if !can_link("a_failed_build_leaves_the_old_file_and_nothing_beside_it") {
        return;
    }
    let tools = ScratchDir::new("exe-failing-cargo").unwrap();
    let cargo = tools.join("cargo");
    script(&cargo, "echo 'no runtime today' >&2\nexit 1");
    let dir = ScratchDir::new("exe-failed").unwrap();
    fs::write(dir.join("p.rxt"), "1 + 2").unwrap();
    succeeds(&mut emit_exe(dir.path(), Path::new("p.rxt"), &[]));
    let before = fs::read(dir.join("prog")).unwrap();

    fs::write(dir.join("p.rxt"), "3 + 4").unwrap();
    let out = emit_exe(dir.path(), Path::new("p.rxt"), &[]).env("CARGO", &cargo).output().unwrap();

    let (stdout, stderr, code) = answer(&out);
    assert_eq!((stdout.as_str(), code), ("", Some(2)), "{stderr}");
    assert!(stderr.starts_with("error: the runtime an executable is linked with did not build in `"), "{stderr}");
    assert!(stderr.ends_with(":\nno runtime today\n"), "{stderr}");
    assert!(fs::read(dir.join("prog")).unwrap() == before, "`prog` keeps its bytes");
    assert_eq!(names_in(dir.path()), ["p.rxt", "prog"]);
}

#[test]
fn an_existing_file_becomes_executable() {
    if !can_link("an_existing_file_becomes_executable") {
        return;
    }
    for (old, new) in [(0o644, 0o755), (0o600, 0o700)] {
        let dir = ScratchDir::new("exe-mode").unwrap();
        let prog = dir.join("prog");
        fs::write(&prog, "not a program").unwrap();
        fs::set_permissions(&prog, Permissions::from_mode(old)).unwrap();
        fs::write(dir.join("p.rxt"), "1 + 2").unwrap();
        succeeds(&mut emit_exe(dir.path(), Path::new("p.rxt"), &[]));
        assert_eq!(mode(&prog), new, "over {old:o}");
        let ran = Command::new(&prog).output().unwrap();
        assert_eq!(answer(&ran), ("3\n".to_owned(), String::new(), Some(0)), "over {old:o}");
    }
}

/// Both are looked for before anything is run, so the `cc` here need not be a compiler.
#[test]
fn a_missing_compiler_or_cargo_is_named() {
    let tools = ScratchDir::new("exe-only-cc").unwrap();
    script(&tools.join("cc"), "exit 1");
    let dir = ScratchDir::new("exe-missing-tools").unwrap();
    fs::write(dir.join("p.rxt"), "1 + 2").unwrap();
    for (path, said) in [
        (Path::new(""), "error: no C compiler: `cc` is not on the `PATH`\n"),
        (tools.path(), "error: `cargo` is not on the `PATH`\n"),
    ] {
        let mut command = emit_exe(dir.path(), Path::new("p.rxt"), &[]);
        let out = command.env("PATH", path).env_remove("CC").env_remove("CARGO").output().unwrap();
        let (stdout, stderr, code) = answer(&out);
        assert_eq!((stdout.as_str(), code), ("", Some(2)), "{stderr}");
        assert!(stderr.starts_with(said), "{stderr}");
        assert_eq!(names_in(dir.path()), ["p.rxt"]);
    }
}

/// `CC` may carry arguments, as `ccache gcc` does, and a value that names a program whole is that program.
#[test]
fn cc_may_carry_arguments_or_have_a_space_in_its_path() {
    if !can_link("cc_may_carry_arguments_or_have_a_space_in_its_path") {
        return;
    }
    let tools = ScratchDir::new("exe-cc-arguments").unwrap();
    let wrapper = tools.join("wrapper");
    script(&wrapper, "[ \"$1 $2\" = 'one two' ] || exit 1\nshift 2\nexec cc \"$@\"");
    let spaced = tools.join("my cc");
    script(&spaced, "exec cc \"$@\"");
    let dir = ScratchDir::new("exe-cc").unwrap();
    fs::write(dir.join("p.rxt"), "1 + 2").unwrap();
    for cc in [format!("{} one  two", wrapper.display()), spaced.display().to_string()] {
        succeeds(emit_exe(dir.path(), Path::new("p.rxt"), &[]).env("CC", &cc));
        let ran = Command::new(dir.join("prog")).output().unwrap();
        assert_eq!(answer(&ran), ("3\n".to_owned(), String::new(), Some(0)), "{cc}");
    }
    let out = emit_exe(dir.path(), Path::new("p.rxt"), &[]).env("CC", "no-such-cc -m64").output().unwrap();
    let (_, stderr, code) = answer(&out);
    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.starts_with("error: no C compiler: `no-such-cc` is not on the `PATH`\n"), "{stderr}");
}

/// The `cc` here writes down what it was asked and fails, and the `mold` is what would be chosen on Linux if the argument
/// of `CC` did not count.
#[test]
fn a_linker_chosen_in_cc_is_the_only_one_asked_for() {
    if !can_link("a_linker_chosen_in_cc_is_the_only_one_asked_for") {
        return;
    }
    let dir = ScratchDir::new("exe-cc-linker").unwrap();
    fs::write(dir.join("p.rxt"), "1 + 2").unwrap();
    // The linkers asked for in each run of the compiler: a link that fails is tried again without the one added.
    let auto: &[&str] = if cfg!(target_os = "macos") { &[""] } else { &["-fuse-ld=mold", ""] };
    let cases: [(&str, Option<&str>, &[&str]); 5] = [
        ("-m64", None, auto),
        ("-fuse-ld=bfd", None, &["-fuse-ld=bfd"]),
        ("-O1 --ld-path=/no/such/ld", None, &["--ld-path=/no/such/ld"]),
        ("-fuse-ld=bfd", Some("default"), &["-fuse-ld=bfd"]),
        ("-fuse-ld=bfd", Some("lld"), &["-fuse-ld=bfd -fuse-ld=lld", "-fuse-ld=bfd"]),
    ];
    for (args, named, want) in cases {
        let tools = ScratchDir::new("exe-cc-linker-tools").unwrap();
        script(&tools.join("mold"), "exit 1");
        let cc = tools.join("recorder");
        script(&cc, "echo \"$*\" >> \"${0%/*}/asked\"\nexit 1");
        let path = std::env::var_os("PATH").unwrap();
        let path = std::env::join_paths([tools.path().into()].into_iter().chain(std::env::split_paths(&path))).unwrap();
        let mut command = emit_exe(dir.path(), Path::new("p.rxt"), &[]);
        command.env("CC", format!("{} {args}", cc.display())).env("PATH", path).env_remove("REDEXTAPE_LINKER");
        command.envs(named.map(|name| ("REDEXTAPE_LINKER", name)));
        let (_, stderr, code) = answer(&command.output().unwrap());
        assert_eq!(code, Some(2), "{stderr}");
        let asked = fs::read_to_string(tools.join("asked")).unwrap();
        let chooses = |a: &&str| a.starts_with("-fuse-ld") || a.starts_with("--ld-path");
        let linkers: Vec<String> =
            asked.lines().map(|line| line.split(' ').filter(chooses).collect::<Vec<_>>().join(" ")).collect();
        assert_eq!(linkers, want, "`{args}` with {named:?}");
    }
}

/// A name that is not UTF-8 is looked for like any other, and not passed over for the default.
#[test]
fn a_compiler_or_cargo_that_is_not_utf8_is_named() {
    let tools = ScratchDir::new("exe-not-utf8-cc").unwrap();
    script(&tools.join("cc"), "exit 1");
    let dir = ScratchDir::new("exe-not-utf8").unwrap();
    fs::write(dir.join("p.rxt"), "1 + 2").unwrap();
    for (variable, said) in [
        ("CC", "error: no C compiler: `/no/such\u{fffd}` is not a file\n"),
        ("CARGO", "error: `/no/such\u{fffd}` is not a file\n"),
    ] {
        let mut command = emit_exe(dir.path(), Path::new("p.rxt"), &[]);
        command.env("CC", tools.join("cc")).env(variable, OsStr::from_bytes(b"/no/such\xff"));
        let (stdout, stderr, code) = answer(&command.output().unwrap());
        assert_eq!((stdout.as_str(), code), ("", Some(2)), "{variable}: {stderr}");
        assert!(stderr.starts_with(said), "{variable}: {stderr}");
    }
}

/// Every write to `/dev/full` fails. An answer lost there is said to be, in `run`'s words, and a fault's message lost
/// there leaves the fault its code.
#[test]
fn an_executable_whose_output_cannot_be_written_still_ends_with_a_code() {
    if !can_link("an_executable_whose_output_cannot_be_written_still_ends_with_a_code") {
        return;
    }
    if !Path::new("/dev/full").exists() {
        eprintln!("SKIP an_executable_whose_output_cannot_be_written_still_ends_with_a_code: no `/dev/full`");
        return;
    }
    let full = || fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let dir = ScratchDir::new("exe-full").unwrap();
    fs::write(dir.join("p.rxt"), "1 + 2").unwrap();
    succeeds(&mut emit_exe(dir.path(), Path::new("p.rxt"), &[]));
    let run = redextape(dir.path()).args(["run", "p.rxt", "--backend", "native"]).stdout(full()).output().unwrap();
    let (_, said, code) = answer(&run);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("No space left on device"), "{said}");
    let ran = Command::new(dir.join("prog")).stdout(full()).output().unwrap();
    assert_eq!(answer(&ran), (String::new(), said, Some(4)));

    fs::write(dir.join("p.rxt"), "head([])").unwrap();
    succeeds(&mut emit_exe(dir.path(), Path::new("p.rxt"), &[]));
    let ran = Command::new(dir.join("prog")).stderr(full()).output().unwrap();
    assert_eq!(answer(&ran), (String::new(), String::new(), Some(2)));
}

/// Standard output that is closed, or open only to be read, takes no answer, and Rust's own `Stdout` would not say so.
#[test]
fn an_answer_sent_to_a_closed_output_is_an_error() {
    if !can_link("an_answer_sent_to_a_closed_output_is_an_error") {
        return;
    }
    let dir = ScratchDir::new("exe-closed").unwrap();
    fs::write(dir.join("p.rxt"), "1 + 2").unwrap();
    succeeds(&mut emit_exe(dir.path(), Path::new("p.rxt"), &[]));
    for run in ["exec ./prog >&-", "exec ./prog 1</dev/null"] {
        let ran = Command::new("sh").args(["-c", run]).current_dir(dir.path()).output().unwrap();
        assert_eq!(answer(&ran), (String::new(), "Bad file descriptor (os error 9)\n".to_owned(), Some(4)), "{run}");
    }
}

/// A compiler that fails without a word still gets one from here. The runtime is built first, and that links too.
#[test]
fn a_silent_failed_link_gives_its_status() {
    if !can_link("a_silent_failed_link_gives_its_status") {
        return;
    }
    let tools = ScratchDir::new("exe-failing-cc").unwrap();
    let cc = tools.join("cc");
    script(&cc, "exit 1");
    let dir = ScratchDir::new("exe-failed-link").unwrap();
    fs::write(dir.join("p.rxt"), "1 + 2").unwrap();
    let out = emit_exe(dir.path(), Path::new("p.rxt"), &[]).env("CC", &cc).output().unwrap();
    let said = format!("error: link error: `{}`: exit status: 1\n", cc.display());
    assert_eq!(answer(&out), (String::new(), said, Some(2)));
    assert_eq!(names_in(dir.path()), ["p.rxt"]);
}

/// Every setting gives the same answer, so only the bytes tell which one made an executable. The passes are compared at
/// one `--cranelift-opt`, which `-O` sets too.
#[test]
fn each_optimization_flag_reaches_the_executable() {
    if !can_link("each_optimization_flag_reaches_the_executable") {
        return;
    }
    let dir = ScratchDir::new("exe-optimization").unwrap();
    let tail_call = "fn sum(n: Nat, to: Nat) -> Nat { if n == 0 { to } else { sum(n - 1, to + n) } } sum(4, 0)";
    fs::write(dir.join("p.rxt"), tail_call).unwrap();
    let bytes = |flags: &[&str]| {
        succeeds(&mut emit_exe(dir.path(), Path::new("p.rxt"), flags));
        fs::read(dir.join("prog")).unwrap()
    };
    let o0 = bytes(&["-O0"]);
    assert!(bytes(&["-O0", "--cranelift-opt", "none"]) == o0, "`-O0` gives `none`");
    let o2 = bytes(&["-O2", "--cranelift-opt", "none"]);
    let ignored: Vec<&str> = [
        ("--cranelift-opt", bytes(&["-O0", "--cranelift-opt", "speed"]) == o0),
        ("-O", o2 == o0),
        ("--opt", bytes(&["-O0", "--opt", "tco"]) == o0),
        ("--no-opt", bytes(&["-O2", "--cranelift-opt", "none", "--no-opt", "tco"]) == o2),
    ]
    .into_iter()
    .filter_map(|(flag, same)| same.then_some(flag))
    .collect();
    assert!(ignored.is_empty(), "make no other code: {ignored:?}");
}
