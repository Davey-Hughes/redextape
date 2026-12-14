//! `panic` and `assert` end to end: the parse errors and where they point, the formatter's spacing,
//! the types, the fault texts each backend ends on, and the one place λ differs.
//!
//! A fault's text is the message, verbatim, and a bare `assert` says `assertion failed` without quoting
//! its condition. The reference and the register machine say the text; λ and the Turing machines have
//! no text to say, and end with no value. λ is normal-order, so a fault nothing demands, a call whose
//! value a `;` drops, is skipped there and faults everywhere else: `the_lambda_gap_is_pinned` holds that
//! as the ruling says, so a change to it is a visible decision rather than a drift.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::core::Core;
use redextape_core::desugar::desugar;
use redextape_core::lambda::{LambdaRun, MAX_REDUCTION_STEPS, run_lambda};
use redextape_core::parser::parse;
use redextape_core::tm::{
    Binary, DEFAULT_CAPS as RXM_CAPS, RxmRun, TmCaps, TmRun, Unary, lower_program, run_rxm, run_tm_fitted,
};
use redextape_core::ty::show;
use redextape_core::typeck::{result_type, typecheck};
use redextape_core::value::Value;
use redextape_core::{RunError, format, run};

/// Each faulting program and the text every backend that has one ends on.
const FAULTS: &[(&str, &str)] = &[
    (r#"panic("boom")"#, "boom"),
    (
        r#"fn get(xs, i) { if is_empty(xs) { panic("index out of range") } else if i == 0 { head(xs) } else { get(tail(xs), i - 1) } } get([4, 5, 6], 3)"#,
        "index out of range",
    ),
    ("let x = 2; assert(x > 3); x", "assertion failed"),
    (r#"let mut n = 3; while n > 0 { n = n - 1; assert(n != 1, "n reached 1"); } n"#, "n reached 1"),
    (r#"fn pick(n) { if n == 0 { panic("zero") } else if n == 1 { panic("one") } else { n } } pick(1)"#, "one"),
    (r#"panic("first"); 5"#, "first"),
    (
        r#"fn total(xs: List<Nat>) -> Nat { assert(xs.len() > 0, "empty input"); match xs { [] => panic("wrong site"), [h, t @ ..] => h + t.sum() } } total([])"#,
        "empty input",
    ),
    // Quotes, a backslash and a non-ASCII letter come out as the text holds them, not as written.
    (r#"panic("say \"hi\" \\ é")"#, "say \"hi\" \\ é"),
];

/// Each program that never faults and the value it ends on.
const NEVER_FIRES: &[(&str, u64)] = &[
    (
        r#"fn get(xs, i) { if is_empty(xs) { panic("index out of range") } else if i == 0 { head(xs) } else { get(tail(xs), i - 1) } } get([4, 5, 6], 2)"#,
        6,
    ),
    (r#"let mut n = 3; let mut acc = 0; while n > 0 { assert(n <= 3, "n grew"); acc = acc + n; n = n - 1; } acc"#, 6),
    (r#"let xs = if false { panic("no list") } else { [1, 2] }; head(tail(xs))"#, 2),
];

#[test]
fn the_reference_and_the_register_machine_say_each_faults_text_verbatim() {
    for &(src, text) in FAULTS {
        match run(src) {
            Err(RunError::Runtime(e)) => assert_eq!(e.message, text, "the reference's text for {src}"),
            other => panic!("the reference must fault on {src}, got {other:?}"),
        }
        let prog = lower_program(&desugar(&parse(src).0.unwrap())).unwrap();
        match run_rxm(&prog, RXM_CAPS) {
            RxmRun::Fault(t) => assert_eq!(t, text, "the register machine's text for {src}"),
            other => panic!("the register machine must fault on {src}, got {other:?}"),
        }
    }
}

#[test]
fn a_program_whose_fault_never_fires_runs_to_its_value() {
    for &(src, want) in NEVER_FIRES {
        assert_eq!(run(src).map_err(|e| format!("{e:?}")), Ok(Value::Nat(want)), "{src}");
    }
}

/// λ skips a fault nothing demands: `check(0)`'s value is dropped by the `;`, so normal order never
/// reduces it. The reference and both TMs are strict and fault. Pinned, not fixed: the ruling allows it.
#[test]
fn the_lambda_gap_is_pinned() {
    let src = "fn check(x) { assert(x > 0); } check(0); 5";
    match run(src) {
        Err(RunError::Runtime(e)) => assert_eq!(e.message, "assertion failed"),
        other => panic!("the reference must fault, got {other:?}"),
    }
    let core = desugar(&parse(src).0.unwrap());
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("λ reduces to a value") };
    assert_eq!(
        redextape_core::lambda::decode(&nf, &Value::Nat(0)),
        Some(Value::Nat(5)),
        "λ skips the undemanded fault and answers 5"
    );
    let caps = TmCaps { steps: 20_000, cells: 20_000 };
    assert!(matches!(run_tm_fitted(&core, &Unary::default(), caps).0, TmRun::HitCap), "unary TM faults");
    assert!(matches!(run_tm_fitted(&core, &Binary::default(), caps).0, TmRun::HitCap), "binary TM faults");
    let prog = lower_program(&core).unwrap();
    assert!(matches!(run_rxm(&prog, RXM_CAPS), RxmRun::Fault(ref t) if t == "assertion failed"));
}

/// Each malformed fault, the error, and the text its span covers.
#[test]
fn each_malformed_fault_is_refused_where_it_is_wrong() {
    let cases: &[(&str, &str, &str)] = &[
        ("panic(); 1", "`panic` takes one string literal", "panic()"),
        (r#"panic("a", "b")"#, "`panic` takes one string literal", r#"panic("a", "b")"#),
        ("panic(1)", "a fault message is a string literal", "1"),
        ("let m = \"x\"; panic(m)", "a fault message is a string literal", "m"),
        (r#"panic!("boom")"#, "redextape has no macros: drop the `!` after `panic`", "!"),
        ("assert!(true);", "redextape has no macros: drop the `!` after `assert`", "!"),
        ("assert(); 1", "`assert` takes a condition and an optional message", "assert()"),
        (
            r#"assert(true, "a", "b"); 1"#,
            "`assert` takes a condition and an optional message",
            r#"assert(true, "a", "b")"#,
        ),
        ("assert(true, 7); 1", "a fault message is a string literal", "7"),
        ("let x = assert(true); x", "`assert` is a statement", "assert"),
        ("1 + assert(true)", "`assert` is a statement", "assert"),
        (r#"while true { break panic("unused"); }"#, "`break` takes no value", "panic"),
    ];
    for &(src, message, at) in cases {
        let (_, ds) = parse(src);
        let d = ds.iter().find(|d| d.message == message).unwrap_or_else(|| panic!("{src}: {message:?} not in {ds:?}"));
        assert_eq!(&src[d.span.start..d.span.end], at, "{src}: where {message:?} points");
    }
}

/// `panic` and `assert` are keywords, so neither can name a binding.
#[test]
fn panic_and_assert_name_nothing() {
    for src in ["let panic = 1; panic", "let assert = 1; assert", "fn panic(x) { x } 1"] {
        assert!(!parse(src).1.is_empty(), "{src} must not parse");
    }
}

/// The formatter spaces a fault as a call and is idempotent on it; an `assert` too long for a line
/// breaks its arguments one to a line, as a call's are.
#[test]
fn faults_format_as_calls_and_stay_put() {
    let cases: &[(&str, &str)] = &[
        (r#"panic(  "boom"  )"#, "panic(\"boom\")\n"),
        ("let x=2;assert(x>1);x", "let x = 2;\nassert(x > 1);\nx\n"),
        ("let x=2;assert(x>1,\"m\");x", "let x = 2;\nassert(x > 1, \"m\");\nx\n"),
        (
            "fn f(x){if x==0{panic(\"zero\")}else{x}}f(1)",
            "fn f(x) {\n    if x == 0 {\n        panic(\"zero\")\n    } else {\n        x\n    }\n}\nf(1)\n",
        ),
    ];
    for &(src, want) in cases {
        assert_eq!(format(src).as_deref(), Ok(want), "{src}");
        assert_eq!(format(want).as_deref(), Ok(want), "{want} formats to itself");
    }
    let long = format!("let x = 1;\nassert(x > 0, \"{}\");\nx\n", "m".repeat(120));
    let printed = format(&long).unwrap();
    assert!(printed.lines().all(|l| l.chars().count() <= 120 || l.trim_start().starts_with('"')), "{printed}");
    assert!(printed.contains("assert(\n"), "a long assert breaks after its `(`:\n{printed}");
    assert_eq!(format(&printed).as_deref(), Ok(printed.as_str()), "the broken form formats to itself");
}

/// A `panic` has any type its place asks for; an `assert`'s condition is a `Bool`, refused at the
/// condition otherwise.
#[test]
fn a_panic_takes_any_type_and_an_assert_wants_a_bool() {
    for (src, ty) in [
        (r#"if true { 1 } else { panic("n") }"#, "Nat"),
        (r#"if true { false } else { panic("b") }"#, "Bool"),
        (r#"if true { [1] } else { panic("l") }"#, "List<Nat>"),
        (r#"if true { |x| x + 1 } else { panic("f") }"#, "(Nat) -> Nat"),
    ] {
        let prog = parse(src).0.unwrap();
        assert_eq!(show(&result_type(&prog).unwrap()), ty, "{src}");
    }
    let src = "assert(1); 5";
    let ds = typecheck(&parse(src).0.unwrap());
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(&src[ds[0].span.start..ds[0].span.end], "1", "the error points at the condition: {ds:?}");
}

#[test]
fn a_panicking_statement_ends_its_block_even_with_a_semicolon() {
    let src = r#"fn stop() -> Bool { panic("first"); 5 } stop()"#;
    let diagnostics = redextape_core::analyze(src).diagnostics;
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.message, "unreachable code");
    assert_eq!(&src[diagnostic.span.start..diagnostic.span.end], "5");
    let prog = parse(src).0.unwrap();
    assert_eq!(show(&result_type(&prog).unwrap()), "Bool");
    let core = desugar(&prog);
    let rxm = lower_program(&core).unwrap();
    assert!(!rxm.code.iter().any(|i| matches!(i, redextape_core::tm::Instr::Li(_, 5))));
    assert!(matches!(run(src), Err(RunError::Runtime(e)) if e.message == "first"));
}

#[test]
fn assert_conditions_refuse_control_exits_but_can_panic() {
    for (src, keyword) in [
        ("fn f() { assert({ return true; }); 1 } f()", "return"),
        (r#"fn f() { assert({ panic("condition"); return true; }); } f()"#, "return"),
        ("while true { assert({ break; }); }", "break"),
        ("while true { assert({ continue; }); }", "continue"),
    ] {
        let diagnostics = redextape_core::analyze(src).diagnostics;
        let expected = format!("`{keyword}` can only be used as a statement or at the end of a block");
        let diagnostic =
            diagnostics.iter().find(|d| d.message == expected).unwrap_or_else(|| panic!("{diagnostics:?}"));
        assert_eq!(diagnostic.span.start, src.find(keyword).unwrap());
    }
    let src = r#"assert(panic("condition"), "assertion"); 5"#;
    assert!(matches!(run(src), Err(RunError::Runtime(e)) if e.message == "condition"));
    let diagnostics = redextape_core::analyze(src).diagnostics;
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].message, "unreachable code");
}

#[test]
fn references_after_a_panic_do_not_create_live_recursion() {
    let g = "fn g<U>(_x: U) -> Nat { f(1) }";
    for body in
        [r#"panic("stop"); g(x); panic("suffix")"#, r#"assert({ panic("stop"); g(x) == 1 }); g(x); panic("suffix")"#]
    {
        let f = format!("fn f<T>(x: T) -> T {{ {body} }}");
        for src in [format!("{f} {g} f(true)"), format!("{g} {f} f(true)")] {
            let prog = parse(&src).0.unwrap();
            assert_eq!(show(&result_type(&prog).unwrap()), "Bool", "{src}");
            assert!(matches!(run(&src), Err(RunError::Runtime(e)) if e.message == "stop"), "{src}");
            let rxm = lower_program(&desugar(&prog)).unwrap();
            assert!(!rxm.fail_messages().iter().any(|text| text == "suffix"), "{src}");
            assert!(matches!(run_rxm(&rxm, RXM_CAPS), RxmRun::Fault(text) if text == "stop"), "{src}");
        }
    }
}

#[test]
fn code_discarded_after_panic_still_reports_local_errors() {
    for src in [
        r#"fn stop(x: Bool) -> Nat { panic("stop"); x + 1; } stop(true)"#,
        r#"fn stop(x: Bool) -> Nat { assert({ panic("stop"); x + 1 }); } stop(true)"#,
        r#"fn stop(x: Bool) -> Nat { assert(panic("stop")); x + 1; } stop(true)"#,
    ] {
        let diagnostics = typecheck(&parse(src).0.unwrap());
        assert_eq!(diagnostics.len(), 1, "{src}: {diagnostics:?}");
        let d = &diagnostics[0];
        assert_eq!(d.message, "expected `Nat`, found `Bool`", "{src}");
        assert_eq!(d.span.start, src.find("x + 1").unwrap(), "{src}");
        assert_eq!(&src[d.span.start..d.span.end], "x");
    }
}

#[test]
fn only_reachable_match_arms_decide_if_a_panic_discards_the_rest() {
    let f = r#"fn f(n: Nat) -> Nat {
        match n { 0 => panic("live"), 0 => false, _ => return 7 }
        panic("suffix")
    }"#;
    for (arg, expected) in [(0, Err("live")), (1, Ok(Value::Nat(7)))] {
        let src = format!("{f} f({arg})");
        let rxm = lower_program(&desugar(&parse(&src).0.unwrap())).unwrap();
        assert_eq!(rxm.fail_messages(), ["live"]);
        assert_eq!(
            run(&src).map_err(|e| match e {
                RunError::Runtime(err) if err.message == "live" => "live",
                other => panic!("{src}: {other:?}"),
            }),
            expected
        );
    }
    for src in [
        r#"fn f() -> Nat { match 0 { _ => {}, 0 => panic("shadowed") } 7 } f()"#,
        r#"fn f() -> Nat { match 0 { n if n > 0 => panic("guarded"), _ => {} } 7 } f()"#,
    ] {
        assert_eq!(run(src).unwrap(), Value::Nat(7), "{src}");
    }
}

#[test]
fn lambda_does_not_drop_a_fail_at_the_head_of_a_core_sequence() {
    let core = Core::Seq(0, Box::new(Core::Fail(1, "first".to_string())), Box::new(Core::Nat(2, 5)));
    assert!(matches!(run_lambda(&core, 100), LambdaRun::HitCap));
}
