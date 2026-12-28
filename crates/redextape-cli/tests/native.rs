//! `redextape run --backend native` against `--backend reference`, through the real binary: the two print the
//! same line, fault with the same words and exit with the same code wherever both can answer.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use redextape_test_support::ScratchDir;

const LEVELS: [&str; 3] = ["-O0", "-O1", "-O2"];

/// Each program with the stream it writes to, and what. The answers are written out because two backends that
/// refused a program alike would agree on it too.
const VALUES_FAULTS_AND_FUNCTIONS: &[(&str, &str, Ends)] = &[
    ("p.rxt", "[]", Ends::Prints("[]")),
    ("p.rxt", "|x| x", Ends::Prints("<fn>")),
    ("p.rxt", "[|x| x]", Ends::Prints("[<fn>]")),
    ("p.rxt", "(1, \"a\", 'b')", Ends::Prints("(1, \"a\", 'b')")),
    ("p.rxt", "3 - 5", Ends::Prints("-2")),
    ("p.rxt", "head([])", Ends::Faults("head of empty list")),
    ("p.rxt", "1 / 0", Ends::Faults("division by zero")),
    ("p.rxt", "1 % 0", Ends::Faults("remainder by zero")),
    ("p.rxt", "9223372036854775807 + 1", Ends::Faults("integer overflow")),
    ("p.rxt", "panic(\"p\")", Ends::Faults("p")),
    ("p.rxml", "let add a b = a + b\n\nlet main = add\n", Ends::Prints("<fun>")),
];

#[derive(Clone, Copy)]
enum Ends {
    Prints(&'static str),
    Faults(&'static str),
}

/// One run's standard output, standard error and exit code.
type Answer = (String, String, Option<i32>);

impl Ends {
    fn answer(self) -> Answer {
        match self {
            Ends::Prints(value) => (format!("{value}\n"), String::new(), Some(0)),
            Ends::Faults(message) => (String::new(), format!("error: {message}\n"), Some(1)),
        }
    }
}

fn run(path: &Path, args: &[&str]) -> Answer {
    let out = assert_cmd::Command::cargo_bin("redextape").unwrap().arg("run").arg(path).args(args).output().unwrap();
    (String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap(), out.status.code())
}

/// `run` on `src`, saved as `filename`.
fn run_source(case: &str, filename: &str, src: &str, args: &[&str]) -> Answer {
    let dir = ScratchDir::new(case).unwrap();
    let path = dir.join(filename);
    std::fs::write(&path, src).unwrap();
    run(&path, args)
}

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/examples").join(name)
}

/// `flags` pick the code generator.
fn agrees_with_reference_on_the_examples_at_every_level(flags: &[&str]) {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(example("")).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    assert!(!paths.is_empty(), "no examples to run");
    for path in paths {
        let reference = run(&path, &["--backend", "reference"]);
        assert_eq!(reference.2, Some(0), "{}: {}", path.display(), reference.1);
        for level in LEVELS {
            let native = run(&path, &[&["--backend", "native", level][..], flags].concat());
            assert_eq!(native, reference, "{} {level} {flags:?}", path.display());
        }
    }
}

/// `flags` pick the code generator.
fn agrees_with_reference_on_values_faults_and_functions(flags: &[&str]) {
    for &(filename, src, ends) in VALUES_FAULTS_AND_FUNCTIONS {
        let expected = ends.answer();
        assert_eq!(run_source("native-values", filename, src, &["--backend", "reference"]), expected, "{src}");
        for level in LEVELS {
            let args = [&["--backend", "native", level][..], flags].concat();
            assert_eq!(run_source("native-values", filename, src, &args), expected, "{src} {level} {flags:?}");
        }
    }
}

#[test]
fn native_agrees_with_reference_on_the_examples() {
    agrees_with_reference_on_the_examples_at_every_level(&[]);
}

#[test]
fn native_agrees_with_reference_on_values_faults_and_functions() {
    agrees_with_reference_on_values_faults_and_functions(&[]);
}

#[cfg(feature = "llvm")]
#[test]
fn llvm_agrees_with_reference() {
    agrees_with_reference_on_the_examples_at_every_level(&["--codegen", "llvm"]);
    agrees_with_reference_on_values_faults_and_functions(&["--codegen", "llvm"]);
}

/// `flags` pick the code generator.
fn an_endless_program_stops_at_the_cap(flags: &[&str]) {
    let src = "let mut i = 0; while i < 1 { i = 0; } i";
    let args = [&["--backend", "native"][..], flags].concat();
    let (out, err, code) = run_source("native-endless", "p.rxt", src, &args);
    assert_eq!((out.as_str(), code), ("", Some(1)), "{flags:?}: {err}");
    assert!(err.contains("did not halt within the default step, stack or heap budget"), "{flags:?}: {err}");
}

#[test]
fn native_stops_an_endless_program_at_the_cap() {
    an_endless_program_stops_at_the_cap(&[]);
}

#[cfg(feature = "llvm")]
#[test]
fn llvm_stops_an_endless_program_at_the_cap() {
    an_endless_program_stops_at_the_cap(&["--codegen", "llvm"]);
}

#[test]
fn native_answers_a_recursion_deeper_than_the_references_limit() {
    let src = "fn d(n: Nat) -> Nat { if n == 0 { 0 } else { 1 + d(n - 1) } } d(5000)";
    let native = run_source("native-deep", "p.rxt", src, &["--backend", "native"]);
    assert_eq!(native, ("5000\n".to_owned(), String::new(), Some(0)));
    let (out, err, code) = run_source("native-deep", "p.rxt", src, &["--backend", "reference"]);
    assert_eq!((out.as_str(), code), ("", Some(1)), "{err}");
}

/// The loop is a tail call three million deep, so only the `tco` that `-O2` turns on keeps it under the cap.
#[test]
fn the_optimizer_flags_reach_the_native_code() {
    let src = "fn c(n: Nat, a: Nat) -> Nat { if n == 0 { a } else { c(n - 1, a + 1) } } c(3000000, 0)";
    let native =
        |flags: &[&str]| run_source("native-tco", "p.rxt", src, &[&["--backend", "native"][..], flags].concat());
    for flags in [&["-O0"][..], &["-O2", "--no-opt", "tco"]] {
        let (out, err, code) = native(flags);
        assert_eq!((out.as_str(), code), ("", Some(1)), "{flags:?}: {err}");
        assert!(err.contains("did not halt within the default step, stack or heap budget"), "{flags:?}: {err}");
    }
    assert_eq!(native(&["-O2"]), ("3000000\n".to_owned(), String::new(), Some(0)));
}

#[test]
fn cranelift_opt_changes_no_answer() {
    let path = example("map-fold.rxml");
    let reference = run(&path, &[]);
    assert_eq!(reference.2, Some(0), "{}", reference.1);
    for flags in [["-O2", "--cranelift-opt", "none"], ["-O0", "--cranelift-opt", "speed"]] {
        let native = run(&path, &[&["--backend", "native"][..], &flags].concat());
        assert_eq!(native, reference, "{flags:?}");
    }
}

/// Only `curried` lets a function in parentheses take fewer arguments than it has.
#[test]
fn ml_currying_reaches_the_native_run() {
    let src = "let add a b = a + b\n\nlet main = (add) 1\n";
    let native =
        |mode: &str| run_source("native-currying", "p.rxml", src, &["--backend", "native", "--ml-currying", mode]);
    assert_eq!(native("curried"), ("<fun>\n".to_owned(), String::new(), Some(0)));
    let (out, err, code) = native("all-at-once");
    assert_eq!((out.as_str(), code), ("", Some(1)), "{err}");
    assert!(err.contains("this function takes 2 argument(s) but 1 were supplied"), "{err}");
}

/// The program does not typecheck, so an answer about the flag shows that it is refused before the compile.
#[cfg(not(feature = "llvm"))]
#[test]
fn codegen_llvm_without_the_feature_names_it() {
    let answer = run_source("native-no-llvm", "p.rxt", "1 + true", &["--backend", "native", "--codegen", "llvm"]);
    let refusal = "error: this `redextape` was built without LLVM, which `--codegen llvm` needs\n  \
                   build it with `cargo build --release -p redextape-cli --features llvm`, or leave `--codegen` out\n";
    assert_eq!(answer, (String::new(), refusal.to_owned(), Some(2)));
}
