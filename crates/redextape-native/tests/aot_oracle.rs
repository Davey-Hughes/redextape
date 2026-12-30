// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
#![cfg(feature = "cranelift")]
//! The AOT oracle leg: compile a program all the way through `emit_object` -> `link_executable`
//! into a REAL standalone native binary, run that binary as a subprocess, and check its stdout + exit
//! code against the reference interpreter. This is the bounded end-to-end validation of the whole
//! AOT pipeline: emit -> link -> run -> decode/print/exit.
//!
//! Exit-code taxonomy the linked binary uses (`redextape-native-rt`'s `rt_run`), asserted here:
//!   0 = value (printed to stdout as `Language::value_text` spells it in the program's language),
//!   2 = fault, 3 = cap hit.
//!
//! Gated on `cc` being present on `$PATH` (the linker driver's own requirement); prints a SKIP notice
//! rather than silently passing when it is absent, since `emit_object` alone is already covered by
//! `aot.rs`'s unit tests (`emits_a_valid_object_with_main_and_rt_run` et al).

use redextape_core::core::BinOp;
use redextape_core::language::{Language, ParseFor};
use redextape_core::tm::{Caps, DEFAULT_CAPS, Instr, Program, Reg, lower_program};
use redextape_core::ty::{Ty, TyDef, TyDefKind, TyDefs};
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{desugar::desugar, parser::parse, run, run_in};
use redextape_native::{LinkOptions, OptLevel, emit_object, link_executable};
use redextape_native_rt::ENTRY_SYMBOL;

fn cc_available() -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("cc").is_file()))
}

/// Compile `src` to a native binary, run it, return (stdout, exit_code).
///
/// Lowers through `redextape_core::tm::lower_program`, `defunc` included, as the compiler does.
///
/// The binary lives under its own `redextape_test_support::ScratchDir` rather than directly in
/// `std::env::temp_dir()`, so it is removed once this function returns (it has already been run and
/// its output captured by then, so nothing outside this function needs it to survive) instead of
/// accumulating under `/tmp` on every call, forever.
fn run_binary(src: &str, name: &str) -> (String, i32) {
    let output = run_binary_output(src, name);
    (String::from_utf8_lossy(&output.stdout).trim().to_string(), output.status.code().unwrap_or(-1))
}

/// `run_binary`'s whole output, stderr with it, for a fault whose text the binary writes there.
fn run_binary_output(src: &str, name: &str) -> std::process::Output {
    run_binary_output_in(Language::Redextape, src, name)
}

/// `run_binary_output` over `src` parsed in `language`.
fn run_binary_output_in(language: Language, src: &str, name: &str) -> std::process::Output {
    let (ast, ds) = language.parse(src, ParseFor::Run);
    assert!(ds.is_empty(), "{language:?} parse errors for `{src}`: {ds:?}");
    let ast = ast.unwrap();
    // `result_type` can legitimately return an unresolved type variable for a program whose result
    // type is never pinned down by anything (`head(nil)`: the reference `typeck` module documents this
    // exact case as "nil-typed head is polymorphic but well-typed" in `result_type_infers_top_level`).
    // `emit_object` needs a *concrete* `Ty` to serialize into the CONFIG blob, and `ty::ground` writes
    // each variable as `Nat` -- sound for a value, for the reason its own doc gives, and never read at
    // all for a program that faults or hits the depth cap: `rt_run` returns (exit 2 / exit 3) before
    // reading `ty` on either path (see `redextape_native_rt::{rt_run, print_outcome}`).
    let ty = redextape_core::ty::ground(result_type(&ast).unwrap());
    let core = desugar(&ast);
    let prog = lower_program(&core).unwrap();
    run_rxm_binary_output(&prog, &ty, language, name)
}

/// Emit, link, and execute an rxm `Program` typed at `ty` that prints in `language`, returning the process output.
fn run_rxm_binary_output(prog: &Program, ty: &Ty, language: Language, name: &str) -> std::process::Output {
    let obj = emit_object(prog, DEFAULT_CAPS, ty, language, OptLevel::default()).unwrap();
    let dir = redextape_test_support::ScratchDir::new(&format!("aot-{name}")).unwrap();
    let out = dir.join(name);
    link_executable(&obj, &out, &LinkOptions::default()).expect("link");
    std::process::Command::new(&out).output().expect("run binary")
}

#[test]
fn aot_binary_matches_reference() {
    if !cc_available() {
        eprintln!("SKIP aot_binary_matches_reference: no `cc` on PATH (the .o still emits; see the smoke test)");
        return;
    }
    let value_cases = [
        ("nat", "2 + 3 * 4"),
        ("bool", "10 > 3"),
        ("list", "[1, 2, 3]"),
        ("recursion", "fn sum(n){ if n == 0 { 0 } else { n + sum(n - 1) } } sum(100)"),
        (
            "higher_order",
            "fn map(xs,f){ if is_empty(xs){nil}else{cons(f(head(xs)),map(tail(xs),f))} } fn add1(x){x+1} [5,6].map(add1)",
        ),
        // A function result, bare and in a list, prints as the reference prints it, `<fn>`.
        ("function", "|x| x + 1"),
        ("function_list", "[|x| x]"),
        // A String and a Char print as their literals, which the value alone cannot say: the expected text
        // is the typed print, read at the program's result type as the binary reads it.
        ("string", "[\"h\\ti\", \"\"]"),
        ("char", "'\\''"),
    ];
    for (name, src) in value_cases {
        let ty = result_type(&parse(src).0.unwrap()).unwrap();
        let expected = format_value_capped(&run(src).unwrap(), &ty, MAX_PRINT_NODES).unwrap();
        match name {
            "string" => assert_eq!(expected, "[\"h\\ti\", \"\"]", "the typed print of {src}"),
            "char" => assert_eq!(expected, "'\\''", "the typed print of {src}"),
            _ => assert_eq!(
                expected,
                format_value_capped(&run(src).unwrap(), &Ty::Var(0), usize::MAX).unwrap(),
                "an untyped value prints as before: {src}"
            ),
        }
        let (stdout, code) = run_binary(src, name);
        assert_eq!(stdout, expected, "stdout mismatch for {name} ({src})");
        assert_eq!(code, 0, "exit code for a value should be 0 ({name})");
    }
    // A tuple prints by its type, read from the config's type bytes: the untyped print the loop above
    // compares with would show `[1, [2]]`, so these rows name the print they expect.
    // An enum prints by its declaration, which the config's type bytes carry with the result type: the
    // untyped print would show the tag and the fields as nested lists.
    let typed_cases = [
        ("tuple", "(1, [2])", "(1, [2])"),
        ("tuple_nested", "[((1, true), |x| x)]", "[((1, true), <fn>)]"),
        (
            "enum_tree",
            "enum Tree { Leaf, Node(Tree, Nat, Tree) } fn build(n: Nat) -> Tree { if n == 0 { Tree::Leaf } else { Tree::Node(build(n - 1), n, Tree::Leaf) } } build(3)",
            "Node(Node(Node(Leaf, 1, Leaf), 2, Leaf), 3, Leaf)",
        ),
        (
            "enum_generic",
            "enum Option<T> { None, Some(T) } [Option::None, Option::Some(\"hi\")]",
            "[None, Some(\"hi\")]",
        ),
        ("enum_function", "enum Op { Inc(fn(Nat) -> Nat), Const(Nat) } Op::Inc(|x| x + 1)", "Inc(<fn>)"),
        // The library's `Option`, which the program does not declare, travels with the result type too.
        ("library_option", "[[4, 5].last(), [].first()]", "[Some(5), None]"),
        (
            "record_nested",
            "struct In { v: Nat } struct Out { i: In, w: Bool } let mut o = Out { i: In { v: 1 }, w: true }; o.i.v = 7; o",
            "Out { i: In { v: 7 }, w: true }",
        ),
        (
            "record_generic",
            "struct Pair<A, B> { a: A, b: B } struct U {} (Pair { a: [U {}], b: |x: Nat| x }, Pair { a: 'c', b: \"s\" })",
            "(Pair { a: [U {}], b: <fn> }, Pair { a: 'c', b: \"s\" })",
        ),
        (
            "enum_and_record",
            "struct Link<T> { next: Chain<T> } enum Chain<T> { End(T), Next(Link<T>) } \
             Chain::Next(Link { next: Chain::End(true) })",
            "Next(Link { next: End(true) })",
        ),
    ];
    for (name, src, expected) in typed_cases {
        let (stdout, code) = run_binary(src, name);
        assert_eq!(stdout, expected, "stdout mismatch for {name} ({src})");
        assert_eq!(code, 0, "exit code for a value should be 0 ({name})");
    }
    // Fault -> exit 2.
    let (_out, code) = run_binary("head(nil)", "fault");
    assert_eq!(code, 2, "head(nil) should fault with exit 2");
    // A zero divisor faults through `rt_div` and `rt_mod`, the same exit.
    for (src, name) in [("7 / 0", "div_by_zero"), ("7 % 0", "mod_by_zero")] {
        let (_out, code) = run_binary(src, name);
        assert_eq!(code, 2, "{src} should fault with exit 2");
    }
    // A `panic` faults through `rt_fail` with its own text, read from the config's messages: the second
    // of two sites says its own.
    for (src, name, text) in [
        (r#"panic("boom")"#, "panic", "fault: boom\n"),
        (
            r#"fn pick(n) { if n == 0 { panic("zero") } else if n == 1 { panic("one") } else { n } } pick(1)"#,
            "pick",
            "fault: one\n",
        ),
        (r#"enum Option<T> { None, Some(T) } Option::Some(panic("no"))"#, "enum_field_fault", "fault: no\n"),
    ] {
        let output = run_binary_output(src, name);
        assert_eq!(output.status.code(), Some(2), "{src} should fault with exit 2");
        assert_eq!(String::from_utf8_lossy(&output.stderr), text, "{src}: the fault's text");
        assert!(output.stdout.is_empty(), "{src}: a fault prints no value");
    }
    // Cap -> exit 3.
    let (_out, code) = run_binary("fn spin(n){ spin(n) } spin(0)", "cap");
    assert_eq!(code, 3, "infinite recursion should hit the cap with exit 3");
}

#[test]
fn aot_binary_decodes_signed_int_values_and_reports_traps() {
    if !cc_available() {
        eprintln!("SKIP aot_binary_decodes_signed_int_values_and_reports_traps: no `cc` on PATH");
        return;
    }

    let (r0, r1, r2) = (Reg::Loc(0), Reg::Loc(1), Reg::Loc(2));
    let box_defs: TyDefs = [(
        "SignedBox".into(),
        TyDef { params: Vec::new(), kind: TyDefKind::Record(vec![("val".into(), Ty::Int), ("ok".into(), Ty::Bool)]) },
    )]
    .into_iter()
    .collect();
    let tag_defs: TyDefs =
        [("SignedTag".into(), TyDef { params: Vec::new(), kind: TyDefKind::Sum(vec![("Neg".into(), vec![Ty::Int])]) })]
            .into_iter()
            .collect();

    let value_cases: Vec<(&str, Program, Ty, &str)> = vec![
        (
            "int_neg42",
            Program { code: vec![Instr::LiInt(Reg::Rr, -42), Instr::Halt], labels: Vec::new() },
            Ty::Int,
            "-42\n",
        ),
        (
            "int_min",
            Program { code: vec![Instr::LiInt(Reg::Rr, i64::MIN), Instr::Halt], labels: Vec::new() },
            Ty::Int,
            "-9223372036854775808\n",
        ),
        (
            "list_int",
            Program {
                code: vec![
                    Instr::Nil(r0),
                    Instr::LiInt(r1, 7),
                    Instr::Cons(r2, r1, r0),
                    Instr::LiInt(r1, 0),
                    Instr::Cons(r0, r1, r2),
                    Instr::LiInt(r1, -3),
                    Instr::Cons(Reg::Rr, r1, r0),
                    Instr::Halt,
                ],
                labels: Vec::new(),
            },
            Ty::List(Box::new(Ty::Int)),
            "[-3, 0, 7]\n",
        ),
        (
            "tuple_int_bool",
            Program {
                code: vec![
                    Instr::Nil(r0),
                    Instr::Li(r1, 1),
                    Instr::Cons(r2, r1, r0),
                    Instr::LiInt(r1, -1),
                    Instr::Cons(Reg::Rr, r1, r2),
                    Instr::Halt,
                ],
                labels: Vec::new(),
            },
            Ty::Tuple(vec![Ty::Int, Ty::Bool]),
            "(-1, true)\n",
        ),
        (
            "record_with_int",
            Program {
                code: vec![
                    Instr::Nil(r0),
                    Instr::Li(r1, 1),
                    Instr::Cons(r2, r1, r0),
                    Instr::LiInt(r1, -7),
                    Instr::Cons(Reg::Rr, r1, r2),
                    Instr::Halt,
                ],
                labels: Vec::new(),
            },
            Ty::WithDefs(Box::new(box_defs), Box::new(Ty::Named("SignedBox".into(), Vec::new()))),
            "SignedBox { val: -7, ok: true }\n",
        ),
        (
            "enum_with_int",
            Program {
                code: vec![
                    Instr::Nil(r0),
                    Instr::LiInt(r1, -99),
                    Instr::Cons(r2, r1, r0),
                    Instr::Li(r1, 0),
                    Instr::Cons(Reg::Rr, r1, r2),
                    Instr::Halt,
                ],
                labels: Vec::new(),
            },
            Ty::WithDefs(Box::new(tag_defs), Box::new(Ty::Named("SignedTag".into(), Vec::new()))),
            "Neg(-99)\n",
        ),
    ];

    for (name, prog, ty, expected_stdout) in value_cases {
        let output = run_rxm_binary_output(&prog, &ty, Language::Redextape, name);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{name}: expected exit 0, stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected_stdout, "{name}: stdout");
        assert!(output.stderr.is_empty(), "{name}: unexpected stderr");
    }

    let trap_cases: Vec<(&str, Program, Ty, &str)> = vec![
        (
            "trap_overflow",
            Program {
                code: vec![
                    Instr::LiInt(r0, i64::MAX),
                    Instr::LiInt(r1, 1),
                    Instr::Bin(BinOp::IAdd, Reg::Rr, r0, r1),
                    Instr::Halt,
                ],
                labels: Vec::new(),
            },
            Ty::Int,
            "integer overflow",
        ),
        (
            "trap_div_zero",
            Program {
                code: vec![
                    Instr::LiInt(r0, 7),
                    Instr::LiInt(r1, 0),
                    Instr::Bin(BinOp::IDiv, Reg::Rr, r0, r1),
                    Instr::Halt,
                ],
                labels: Vec::new(),
            },
            Ty::Int,
            "division by zero",
        ),
        (
            "trap_mod_zero",
            Program {
                code: vec![
                    Instr::LiInt(r0, 7),
                    Instr::LiInt(r1, 0),
                    Instr::Bin(BinOp::IMod, Reg::Rr, r0, r1),
                    Instr::Halt,
                ],
                labels: Vec::new(),
            },
            Ty::Int,
            "remainder by zero",
        ),
        (
            "trap_neg_nat",
            Program { code: vec![Instr::LiInt(r0, -1), Instr::IntToNat(Reg::Rr, r0), Instr::Halt], labels: Vec::new() },
            Ty::Nat,
            "cannot convert a negative integer to a natural number",
        ),
        (
            "trap_callee_then_caller_traps",
            Program {
                code: vec![
                    Instr::Jmp("main".into()),
                    Instr::Bin(BinOp::IDiv, Reg::Rr, Reg::Arg(0), Reg::Arg(1)),
                    Instr::Ret,
                    Instr::LiInt(Reg::Arg(0), 7),
                    Instr::LiInt(Reg::Arg(1), 0),
                    Instr::Call("f".into()),
                    Instr::LiInt(r0, i64::MAX),
                    Instr::LiInt(r1, 1),
                    Instr::Bin(BinOp::IAdd, Reg::Rr, r0, r1),
                    Instr::Li(Reg::Rr, 99),
                    Instr::Halt,
                ],
                labels: vec![("f".into(), 1), ("main".into(), 3)],
            },
            Ty::Int,
            "division by zero",
        ),
        (
            "trap_callee_then_caller_fail",
            Program {
                code: vec![
                    Instr::Jmp("main".into()),
                    Instr::Bin(BinOp::IDiv, Reg::Rr, Reg::Arg(0), Reg::Arg(1)),
                    Instr::Ret,
                    Instr::LiInt(Reg::Arg(0), 7),
                    Instr::LiInt(Reg::Arg(1), 0),
                    Instr::Call("f".into()),
                    Instr::Li(Reg::Rr, 99),
                    Instr::Fail("caller fail".into()),
                ],
                labels: vec![("f".into(), 1), ("main".into(), 3)],
            },
            Ty::Int,
            "division by zero",
        ),
        (
            "trap_callee_then_caller_halt",
            Program {
                code: vec![
                    Instr::Jmp("main".into()),
                    Instr::Bin(BinOp::IDiv, Reg::Rr, Reg::Arg(0), Reg::Arg(1)),
                    Instr::Ret,
                    Instr::LiInt(Reg::Arg(0), 7),
                    Instr::LiInt(Reg::Arg(1), 0),
                    Instr::Call("f".into()),
                    Instr::Li(Reg::Rr, 99),
                    Instr::Halt,
                ],
                labels: vec![("f".into(), 1), ("main".into(), 3)],
            },
            Ty::Int,
            "division by zero",
        ),
    ];

    for (name, prog, ty, expected_msg) in trap_cases {
        let output = run_rxm_binary_output(&prog, &ty, Language::Redextape, name);
        assert_eq!(output.status.code(), Some(2), "{name}: expected exit 2");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(stderr, format!("fault: {expected_msg}\n"), "{name}: stderr");
        assert!(output.stdout.is_empty(), "{name}: a fault prints no value");
    }
}

/// `run_rxm_binary_output` for a `Nat` result under `caps`, or `None` once the binary has run for a
/// minute, when it is killed: a guard that a subroutine has taken over trips no cap, and that must
/// fail one test, not hang the suite.
fn run_rxm_binary_within_a_minute(prog: &Program, caps: Caps, name: &str) -> Option<std::process::Output> {
    let obj = emit_object(prog, caps, &Ty::Nat, Language::Redextape, OptLevel::default()).unwrap();
    let dir = redextape_test_support::ScratchDir::new(&format!("aot-{name}")).unwrap();
    let out = dir.join(name);
    link_executable(&obj, &out, &LinkOptions::default()).expect("link");
    let mut child = std::process::Command::new(&out)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("run binary");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while child.try_wait().expect("wait for binary").is_none() {
        if std::time::Instant::now() >= deadline {
            child.kill().expect("kill binary");
            child.wait().expect("reap binary");
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Some(child.wait_with_output().expect("read binary's output"))
}

/// The AOT twin of the JIT's `a_subroutine_named_like_an_import_does_not_hijack_it`: a subroutine
/// labelled as a runtime import, or as one of the object's own symbols, is a function of its own in
/// the linked binary, and the import is still the runtime's.
#[test]
fn aot_subroutine_named_like_an_import_does_not_hijack_it() {
    if !cc_available() {
        eprintln!("SKIP aot_subroutine_named_like_an_import_does_not_hijack_it: no `cc` on PATH");
        return;
    }
    // A loop that never ends, beside a subroutine `rt_tick` that returns 0: the step cap stops it.
    let spin = Program {
        code: vec![
            Instr::Jmp("loop".into()),
            Instr::Call("rt_tick".into()),
            Instr::Halt,
            Instr::Li(Reg::Rr, 0),
            Instr::Ret,
        ],
        labels: vec![("loop".into(), 0), ("rt_tick".into(), 3)],
    };
    let output = run_rxm_binary_within_a_minute(&spin, Caps { steps: 1000, ..DEFAULT_CAPS }, "named_rt_tick")
        .expect("the step cap stops the loop");
    assert_eq!(output.status.code(), Some(3), "a cap hit exits 3");

    // `head([7])` beside a subroutine `rt_faulted` that returns 1, which as the guard would leave.
    let (r0, r1, r2) = (Reg::Loc(0), Reg::Loc(1), Reg::Loc(2));
    let head = Program {
        code: vec![
            Instr::Nil(r0),
            Instr::Li(r1, 7),
            Instr::Cons(r2, r1, r0),
            Instr::Head(Reg::Rr, r2),
            Instr::Halt,
            Instr::Call("rt_faulted".into()),
            Instr::Li(Reg::Rr, 1),
            Instr::Ret,
        ],
        labels: vec![("rt_faulted".into(), 6)],
    };
    let output = run_rxm_binary_within_a_minute(&head, DEFAULT_CAPS, "named_rt_faulted").expect("it ends");
    assert_eq!((String::from_utf8_lossy(&output.stdout).trim(), output.status.code()), ("7", Some(0)));

    // `arg0 = 6; call <name>; halt` / `<name>: rr = arg0 + arg0; ret`.
    for name in ["main", "rt_run", ENTRY_SYMBOL, "redextape_config", "rt_head", "$main"] {
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Arg(0), 6),
                Instr::Call(name.into()),
                Instr::Halt,
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Arg(0), Reg::Arg(0)),
                Instr::Ret,
            ],
            labels: vec![(name.into(), 3)],
        };
        let file = format!("named_{}", name.trim_start_matches('$'));
        let output = run_rxm_binary_within_a_minute(&prog, DEFAULT_CAPS, &file).expect("it ends");
        assert_eq!((String::from_utf8_lossy(&output.stdout).trim(), output.status.code()), ("12", Some(0)), "{name}");
    }
}

/// The binary prints its value in its program's language, as `Language::value_text` spells the reference's.
/// If every binary printed as redextape, `list_rxc`, `list_rxml` and `function_rxml` would fail, and the other
/// rows would still pass.
#[test]
fn aot_binary_prints_in_its_programs_language() {
    if !cc_available() {
        eprintln!("SKIP aot_binary_prints_in_its_programs_language: no `cc` on PATH");
        return;
    }
    let cases = [
        ("map_fold_rxt", Language::Redextape, include_str!("../../../web/src/examples/map-fold.rxt"), "9"),
        ("map_fold_rxc", Language::C, include_str!("../../../web/src/examples/map-fold.rxc"), "9"),
        ("map_fold_rxml", Language::Ml, include_str!("../../../web/src/examples/map-fold.rxml"), "9"),
        ("list_rxt", Language::Redextape, "[1, 2]", "[1, 2]"),
        ("list_rxc", Language::C, "list<int> main() { return {1, 2}; }", "{1, 2}"),
        ("list_rxml", Language::Ml, "let main = [1; 2]", "[1; 2]"),
        ("function_rxml", Language::Ml, "let main = fun x -> x + 1", "<fun>"),
    ];
    for (name, language, src, want) in cases {
        let ty = result_type(&language.parse(src, ParseFor::Run).0.unwrap()).unwrap();
        let reference = language.value_text(&run_in(language, src).unwrap(), &ty, MAX_PRINT_NODES);
        assert_eq!(reference.as_deref(), Some(want), "{name}: the reference's value");
        let output = run_binary_output_in(language, src, name);
        assert_eq!(String::from_utf8_lossy(&output.stdout), format!("{want}\n"), "{name}: stdout");
        assert_eq!(output.status.code(), Some(0), "{name}: exit code");
    }
}

#[test]
fn aot_signed_frontends_match_reference_and_fault() {
    if !cc_available() {
        eprintln!("SKIP aot_signed_frontends_match_reference_and_fault: no `cc` on PATH");
        return;
    }

    let value_cases = [
        ("rxt_neg", Language::Redextape, "3 - 5", "-2\n"),
        ("rxt_min", Language::Redextape, "-9223372036854775808", "-9223372036854775808\n"),
        ("rxt_parse_int_min", Language::Redextape, "\"-9223372036854775808\".parse_int()", "-9223372036854775808\n"),
        ("rxt_div_mod", Language::Redextape, "(-7 / 2, -7 % 2)", "(-3, -1)\n"),
        ("rxc_neg", Language::C, "int main() { return 3 - 5; }", "-2\n"),
        ("rxc_min", Language::C, "int main() { return -9223372036854775808; }", "-9223372036854775808\n"),
        ("rxc_div_mod", Language::C, "int main() { return (-7 / 2) * 10 + (-7 % 2); }", "-31\n"),
        ("rxml_neg", Language::Ml, "let main = 3 - 5", "-2\n"),
        ("rxml_min", Language::Ml, "let main = -9223372036854775808", "-9223372036854775808\n"),
        ("rxml_div_mod", Language::Ml, "let main = (-7 / 2, -7 mod 2)", "(-3, -1)\n"),
    ];
    for (name, language, src, expected_stdout) in value_cases {
        let output = run_binary_output_in(language, src, name);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{name} ({src}): expected exit 0, stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected_stdout, "{name}: stdout");
        assert!(output.stderr.is_empty(), "{name}: unexpected stderr");
    }

    let fault_cases = [
        ("rxt_overflow", Language::Redextape, "9223372036854775807 + 1", "integer overflow"),
        ("rxt_div_zero", Language::Redextape, "7 / 0", "division by zero"),
        ("rxt_mod_zero", Language::Redextape, "7 % 0", "remainder by zero"),
        ("rxt_neg_nat", Language::Redextape, "nat(-1)", "cannot convert a negative integer to a natural number"),
        ("rxt_parse_int_overflow", Language::Redextape, "\"9223372036854775808\".parse_int()", "integer overflow"),
        ("rxt_parse_int_below_min", Language::Redextape, "\"-9223372036854775809\".parse_int()", "integer overflow"),
        ("rxt_parse_int_20_digits", Language::Redextape, "\"99999999999999999999\".parse_int()", "integer overflow"),
        ("rxc_overflow", Language::C, "int main() { return 9223372036854775807 + 1; }", "integer overflow"),
        ("rxc_div_zero", Language::C, "int main() { return 7 / 0; }", "division by zero"),
        ("rxc_mod_zero", Language::C, "int main() { return 7 % 0; }", "remainder by zero"),
        (
            "rxc_neg_nat",
            Language::C,
            "nat main() { return (nat)(-1); }",
            "cannot convert a negative integer to a natural number",
        ),
        ("rxml_overflow", Language::Ml, "let main = 9223372036854775807 + 1", "integer overflow"),
        ("rxml_div_zero", Language::Ml, "let main = 7 / 0", "division by zero"),
        ("rxml_mod_zero", Language::Ml, "let main = 7 mod 0", "remainder by zero"),
        ("rxml_neg_nat", Language::Ml, "let main = nat (-1)", "cannot convert a negative integer to a natural number"),
    ];
    for (name, language, src, expected_msg) in fault_cases {
        let output = run_binary_output_in(language, src, name);
        assert_eq!(output.status.code(), Some(2), "{name} ({src}): expected exit 2");
        assert_eq!(String::from_utf8_lossy(&output.stderr), format!("fault: {expected_msg}\n"), "{name}: stderr");
        assert!(output.stdout.is_empty(), "{name}: a fault prints no value");
    }
}
