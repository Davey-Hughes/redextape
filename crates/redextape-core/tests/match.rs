//! `match` end to end: each demo's source as the formatter writes it, its type, its value as the
//! reference prints it, and the typed decoders of λ, the register machine and the tape reading it at
//! the same type. Then the static side: each refused program's message and witness, and each warning's
//! place. A `match` lowers to the Core the tree already had, so every leg runs it unchanged.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::desugar::desugar;
use redextape_core::lambda::{LambdaRun, MAX_REDUCTION_STEPS, decode_lambda_ty_opaque, run_lambda};
use redextape_core::parser::parse;
use redextape_core::tm::{
    Binary, DEFAULT_CAPS as RXM_CAPS, RxmRun, TM_DEFAULT_CAPS, TmRun, decode_rxm_ty_opaque, decode_tape_ty,
    lower_program, run_rxm, run_tm_fitted,
};
use redextape_core::ty::{Ty, ground, show};
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{RunError, Severity, analyze, format, run};

/// Each demo in the form the formatter writes it, its type, and its value as the reference prints it.
const DEMOS: &[(&str, &str, &str)] = &[
    (
        "fn sum(xs) {\n    match xs {\n        [] => 0,\n        [h, t @ ..] => h + sum(t),\n    }\n}\nsum([1, 2, 3])\n",
        "Int",
        "6",
    ),
    (
        "fn c(n) {\n    match n {\n        0 | 1 => 10,\n        x if x > 10 => 20,\n        _ => 30,\n    }\n}\n[c(1), c(11), c(5)]\n",
        "List<Int>",
        "[10, 20, 30]",
    ),
    (
        "fn g(s) {\n    match s {\n        \"12\" => 1,\n        \"\" => 0,\n        _ => 2,\n    }\n}\n[g(\"12\"), g(\"\"), g(\"1\"), g(\"13\"), g(\"123\")]\n",
        "List<Int>",
        "[1, 0, 2, 2, 2]",
    ),
    ("match '2' {\n    '1' => 1,\n    '2' => 2,\n    _ => 3,\n}\n", "Int", "2"),
    (
        "fn zip(xs, ys) {\n    match (xs, ys) {\n        ([x, xt @ ..], [y, yt @ ..]) => cons((x, y), zip(xt, yt)),\n        _ => [],\n    }\n}\nzip([1, 2, 3], [true, false])\n",
        "List<(Int, Bool)>",
        "[(1, true), (2, false)]",
    ),
    // Alternatives may bind, as long as each binds the same names at the same types.
    ("match (0, 5) {\n    (x, 0) | (0, x) => x,\n    _ => 9,\n}\n", "Int", "5"),
    // A guard that fails falls through to the next arm.
    ("match [3, 4] {\n    [a, ..] if a > 5 => 1,\n    [a, b] => a * b,\n    _ => 0,\n}\n", "Int", "12"),
    // Bool's signature is complete, so four tuple rows cover it with no `_`.
    (
        "fn both(p) {\n    match p {\n        (true, true) => 1,\n        (true, false) | (false, true) => 2,\n        (false, false) => 3,\n    }\n}\n[both((true, true)), both((false, true)), both((false, false))]\n",
        "List<Int>",
        "[1, 2, 3]",
    ),
    // An arm whose body is itself a `match` takes no comma, as a block body does not.
    (
        "fn f(xs) {\n    match xs {\n        [x, ..] => match x {\n            0 => 1,\n            _ => 2,\n        }\n        [] => 0,\n    }\n}\n[f([0]), f([5]), f([])]\n",
        "List<Int>",
        "[1, 2, 0]",
    ),
    // Only the arm taken runs: the faulting body is never reached.
    ("match 1 {\n    0 => head([]),\n    _ => 7,\n}\n", "Int", "7"),
    ("let (a, (b, c)) = (1, (2, 3));\na + b + c\n", "Int", "6"),
    // The lowering reaches a list's parts through `$head` and friends, so user functions of the same
    // names do not capture it.
    (
        "fn head(x) {\n    x + 1\n}\nfn tail(x) {\n    x\n}\nfn is_empty(_x) {\n    false\n}\nmatch [7, 8] {\n    [] => 0,\n    [a, b] => a + b,\n    _ => 1,\n}\n",
        "Int",
        "15",
    ),
];

fn ty_of(src: &str) -> Ty {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors in {src:?}: {ds:?}");
    result_type(&prog.unwrap()).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"))
}

#[test]
fn each_demo_prints_by_its_type_and_formats_to_itself() {
    for &(src, ty, printed) in DEMOS {
        assert_eq!(format(src).as_deref(), Ok(src), "{src} formats to itself");
        let one_line = src.replace('\n', " ");
        assert_eq!(format(&one_line).as_deref(), Ok(src), "{one_line} formats to the demo");
        let got_ty = ty_of(src);
        assert_eq!(show(&ground(got_ty.clone())), ty, "{src}");
        let v = run(src).unwrap_or_else(|e| panic!("{src} did not run: {e:?}"));
        assert_eq!(format_value_capped(&v, &got_ty, MAX_PRINT_NODES).as_deref(), Some(printed), "{src}");
    }
}

/// `src`'s value read back by type from λ, the register machine and the binary tape.
fn typed_reads(src: &str, ty: &Ty) -> [Option<String>; 3] {
    let (prog, _) = parse(src);
    let core = desugar(&prog.unwrap());
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("{src} did not reduce") };
    let program = lower_program(&core).unwrap_or_else(|e| panic!("{src} did not lower: {e:?}"));
    let RxmRun::Ran(outcome) = run_rxm(&program, RXM_CAPS) else { panic!("{src} did not halt on rxm") };
    let (TmRun::Ran { tapes }, Some(_)) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS) else {
        panic!("{src} did not run on the tape")
    };
    let print = |v: Option<redextape_core::value::Value>| v.and_then(|v| format_value_capped(&v, ty, MAX_PRINT_NODES));
    [
        print(decode_lambda_ty_opaque(&nf, ty)),
        print(decode_rxm_ty_opaque(&outcome, ty)),
        print(decode_tape_ty(&tapes, ty, &Binary::default())),
    ]
}

#[test]
fn every_typed_decoder_reads_each_demo_as_the_reference_prints_it() {
    for &(src, _, printed) in DEMOS {
        let ty = ty_of(src);
        for (leg, got) in ["λ", "rxm", "tape"].into_iter().zip(typed_reads(src, &ty)) {
            assert_eq!(got.as_deref(), Some(printed), "{leg} read of {src}");
        }
    }
}

#[test]
fn nested_alternatives_keep_binding_order_and_use_uncapturable_projections() {
    let src = "
        fn cons(x, y) { x + y }
        fn head(x) { x + 1 }
        fn tail(x) { x + 1 }
        fn is_empty(_x) { false }
        let nil = 42;
        match ((0, true, 2, false), [1, 5]) {
            ((0, b, n, _) | (n, _, 0, b), [x, y, 9, ..] | [y, x, ..]) => (b, n, x, y),
            _ => (false, 0, 0, 0),
        }
    ";
    let ty = ty_of(src);
    let value = run(src).unwrap();
    let expected = Some("(true, 2, 5, 1)");
    assert_eq!(format_value_capped(&value, &ty, MAX_PRINT_NODES).as_deref(), expected);
    assert_eq!(typed_reads(src, &ty).each_ref().map(Option::as_deref), [expected; 3]);
}

#[test]
fn a_guard_runs_once_with_the_first_matching_alternatives_bindings() {
    let src = "
        fn probe(xs) {
            let mut tries = 0;
            let got = match xs {
                [head, tail, 9, ..] | [tail, head, ..] if { tries = tries + 1; head > tail } => head,
                _ => 0,
            };
            (got, tries)
        }
        [probe([1, 5, 9]), probe([1, 5]), probe([1])]
    ";
    let ty = ty_of(src);
    let value = run(src).unwrap();
    let expected = Some("[(0, 1), (5, 1), (0, 0)]");
    assert_eq!(format_value_capped(&value, &ty, MAX_PRINT_NODES).as_deref(), expected);
    let (prog, _) = parse(src);
    let core = desugar(&prog.unwrap());
    let program = lower_program(&core).unwrap();
    let RxmRun::Ran(outcome) = run_rxm(&program, RXM_CAPS) else { panic!("rxm did not halt") };
    assert_eq!(decode_rxm_ty_opaque(&outcome, &ty), Some(value));
}

#[test]
fn match_returns_in_tail_and_non_tail_control_positions() {
    let src = "
        fn tail(n: Nat) -> Nat {
            match n { 0 => return 7, _ => n }
        }
        fn all(n: Nat) -> Nat {
            match n { 0 => return 1, _ => return 2 };
            true
        }
        fn mixed(n: Nat) -> Nat {
            if n == 0 { return 4; } else {
                match n { 1 => return 5, _ => {} };
            }
            6
        }
        [tail(0), tail(3), all(0), all(9), mixed(0), mixed(1), mixed(2)]
    ";
    let ty = ty_of(src);
    let value = run(src).unwrap();
    assert_eq!(format_value_capped(&value, &ty, MAX_PRINT_NODES).as_deref(), Some("[7, 3, 1, 2, 4, 5, 6]"));
    assert!(
        analyze(src)
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Warning && &src[d.span.start..d.span.end] == "true")
    );
}

#[test]
fn unreachable_match_arms_do_not_keep_a_function_tail_reachable() {
    let src = "fn f(n) -> Nat { match n { _ => return 7, 0 => {} }; true } f(0)";
    let result = run(src);
    assert!(matches!(result, Ok(redextape_core::value::Value::Nat(7))), "{result:?}");
    let diagnostics = analyze(src).diagnostics;
    assert!(diagnostics.iter().any(|d| d.message == "unreachable pattern"));
    assert!(
        diagnostics.iter().any(|d| { d.message == "unreachable code" && &src[d.span.start..d.span.end] == "true" })
    );
}

#[test]
fn recursive_match_results_ignore_unreachable_returns() {
    let f = "fn f<T>(x: T, n: Nat) {
        match n { 0 => return x, _ => return g(x, n - 1), 0 => return false }
    }";
    let g = "fn g<U>(x: U, n: Nat) {
        match n { _ => return f(x, n), 0 => return 0 };
        return false
    }";
    for (first, second) in [(f, g), (g, f)] {
        let src = format!("{first} {second} (f(true, 2), g(7, 2))");
        let ty = ty_of(&src);
        assert_eq!(show(&ty), "(Bool, Int)", "{src}");
        let value = run(&src).unwrap();
        assert_eq!(format_value_capped(&value, &ty, MAX_PRINT_NODES).as_deref(), Some("(true, 7)"));
        assert_eq!(
            typed_reads(&src, &ty),
            [Some("(true, 7)".into()), Some("(true, 7)".into()), Some("(true, 7)".into())]
        );
    }
}

#[test]
fn shadowed_match_calls_do_not_make_generic_siblings_recursive() {
    let g = "fn g<U>(_x: U) -> Nat { f(1) }";
    for arm in ["false => return g(x)", "false if g(x) == 1 => x"] {
        let f = format!("fn f<T>(x: T) -> T {{ match true {{ _ => x, {arm} }} }}");
        for (first, second) in [(f.as_str(), g), (g, f.as_str())] {
            let src = format!("{first} {second} f(true)");
            let ty = ty_of(&src);
            assert_eq!(ty, Ty::Bool);
            assert!(matches!(run(&src), Ok(redextape_core::value::Value::Bool(true))), "{src}");
            assert_eq!(typed_reads(&src, &ty), std::array::from_fn(|_| Some("true".into())), "{src}");
        }
    }
}

#[test]
fn shadowed_match_arms_cannot_constrain_live_types() {
    for (src, expected) in [
        ("fn f(x) { match true { _ => x, false => x && true } } f(1)", "1"),
        ("fn f(x) { match x { _ => x, y if y => y } } f(1)", "1"),
        ("fn f(xs) { match xs { _ => xs, [x, ..] => x && true } } f([1])", "[1]"),
        ("fn f(x) { match x { _ => x, false => 0 } } (f(1), f(true))", "(1, true)"),
    ] {
        let ty = ty_of(src);
        let value = run(src).unwrap();
        assert_eq!(format_value_capped(&value, &ty, MAX_PRINT_NODES).as_deref(), Some(expected), "{src}");
    }
}

#[test]
fn reachable_match_scrutinees_and_guards_keep_recursive_dependencies() {
    for f in [
        "fn f(n) { match (n == 0 || g(n - 1)) { _ => true } }",
        "fn f(n) { match n { 0 => true, _ if g(n - 1) => true, _ => false } }",
    ] {
        let src = format!("{f} fn g(n) {{ f(n) }} f(2)");
        let ty = ty_of(&src);
        assert!(matches!(run(&src), Ok(redextape_core::value::Value::Bool(true))), "{src}");
        assert_eq!(typed_reads(&src, &ty), std::array::from_fn(|_| Some("true".into())), "{src}");
    }
}

#[test]
fn unreachable_match_arms_keep_local_type_errors() {
    for (src, message, at) in [
        (
            "fn f() -> Nat { match 0 { _ => return 7, 0 => return missing } } f()",
            "unbound variable `missing`",
            "missing",
        ),
        (
            "fn f() -> Nat { match 0 { _ => return 7, 0 => { let g = || { if true { return false; } 2 }; } } } f()",
            "type mismatch: expected `{integer}`, found `Bool`",
            "false",
        ),
        ("fn f(x) { let y = match x { _ => x, y if y => y }; y + 1 } f(1)", "expected `Bool`, found `Int`", "y"),
        ("match 1 { _ => true, false => 0 }", "type mismatch: expected `Int`, found `Bool`", "false"),
    ] {
        let errors: Vec<_> = analyze(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect();
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        assert_eq!(errors[0].message, message, "{src}");
        let span = errors[0].span;
        assert_eq!(&src[span.start..span.end], at, "{src}");
    }
}

#[test]
fn shadowed_match_arms_can_replay_projections_in_local_functions() {
    let src = "fn f<T>(x: T) -> T { match 0 { _ => x, 0 => {
                  fn root() -> Nat { let _: T = x; let _: (Nat, Bool) = make(); return proj(); }
                  fn proj() { return make().0; }
                  fn make() { return [].head(); }
                  root()
               } } } f(7)";
    let result = run(src);
    assert!(matches!(result, Ok(redextape_core::value::Value::Int(7))), "{result:?}");
}

#[test]
fn open_if_defers_a_match_tail_type_until_callers_constrain_it() {
    let tail = "match 0 { _ => x, 0 => false }";
    let src = format!("fn f(x) {{ if true {{ {tail} }} }} f(2)");
    let errors: Vec<_> = analyze(&src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect();
    assert_eq!(errors.len(), 1, "{src}: {errors:?}");
    assert_eq!(errors[0].message, "an `if` without `else` has no value");
    let span = errors[0].span;
    assert_eq!(&src[span.start..span.end], tail);

    let src = format!("fn unit() {{}} fn f(x) {{ if true {{ {tail} }} 3 }} f(unit())");
    assert!(matches!(run(&src), Ok(redextape_core::value::Value::Int(3))), "{src}");
}

#[test]
fn match_statements_continue_and_break_both_kinds_of_for_loop() {
    let src = "
        let mut sum = 0;
        for i in 1..=5 {
            match i { 2 => continue, 4 => break, _ => {} }
            sum += i;
        }
        for x in [5, 2, 6, 4, 9] {
            match x { 2 => continue, 4 => break, _ => {} }
            sum += x;
        }
        match true { true => { sum += 1; }, false => {} }
        sum
    ";
    let formatted = format(src).unwrap();
    assert!(formatted.contains("};\n    sum +="), "{formatted}");
    assert_eq!(format(&formatted).unwrap(), formatted);
    for source in [src, &formatted] {
        assert!(matches!(run(source), Ok(redextape_core::value::Value::Int(16))));
    }
    let (prog, _) = parse(src);
    let core = desugar(&prog.unwrap());
    let program = lower_program(&core).unwrap();
    let RxmRun::Ran(outcome) = run_rxm(&program, RXM_CAPS) else { panic!("rxm did not halt") };
    assert_eq!(decode_rxm_ty_opaque(&outcome, &Ty::Int), Some(redextape_core::value::Value::Int(16)));
}

#[test]
fn match_scrutinee_guards_and_value_matches_can_return() {
    for src in [
        "fn f() { match { return 7; } { _ => 1 } } f()",
        "fn f() { match 0 { _ if { return 7; } => 1, _ => 2 } } f()",
        "fn f(n) { match n { _ if n > 0 && { return 7; } => 1, _ => 2 } } f(1) * 10 + f(0)",
        "fn f() { let v = match 0 { _ => return 7 }; v } f()",
    ] {
        let want = if src.contains("f(1)") { 72 } else { 7 };
        assert!(matches!(run(src), Ok(redextape_core::value::Value::Int(n)) if n == want), "{src}: {:?}", run(src));
        let errors: Vec<_> = analyze(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect();
        assert!(errors.is_empty(), "{src}: {errors:?}");
    }
    let src = "let v = match true { true => {}, false => {} }; 1";
    let diagnostics = analyze(src).diagnostics;
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let d = &diagnostics[0];
    assert_eq!(&src[d.span.start..d.span.end], "match true { true => {}, false => {} }");
    assert_eq!(d.message, "expected a value, found a statement (`Unit`)");
}

/// The arm that is taken decides the fault: the second element of a one-element list is missed by
/// the first arm, and the fallback's own `head(tail(xs))` faults.
#[test]
fn the_fault_demo_faults_in_the_fallback() {
    let src = "fn second(xs) { match xs { [_, b, ..] => b, _ => head(tail(xs)) } } second([1])";
    match run(src) {
        Err(RunError::Runtime(e)) => assert!(e.message.contains("head of empty list"), "{e:?}"),
        other => panic!("{src} should fault at run time: {other:?}"),
    }
}

/// Each refused program, the message it gets, and the source text the message points at.
const ERROR_DEMOS: &[(&str, &str, &str)] = &[
    ("match [1] { [] => 0, [x] => x }", "non-exhaustive match: `[_, _, ..]` is not covered", "[1]"),
    ("match 3 { 0 => 1, 1 => 2 }", "non-exhaustive match: `2` is not covered", "3"),
    (
        "match (true, [1]) { (true, _) => 1, (false, []) => 2 }",
        "non-exhaustive match: `(false, [_, ..])` is not covered",
        "(true, [1])",
    ),
    // A guarded arm never counts as covering, even when its guard is always true.
    ("match true { true if 1 > 0 => 1, false => 2 }", "non-exhaustive match: `true` is not covered", "true"),
    ("let (a, 0) = (1, 2); a", "refutable pattern in `let`: `(_, 1)` is not covered", "a, 0"),
    ("match (1, true) { (x, _) | (_, x) => 0 }", "type mismatch: expected `{integer}`, found `Bool`", "x"),
];

#[test]
fn each_refused_program_names_what_it_misses() {
    for &(src, message, at) in ERROR_DEMOS {
        let errors: Vec<_> = analyze(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect();
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        assert_eq!(errors[0].message, message, "{src}");
        let span = errors[0].span;
        assert_eq!(&src[span.start..span.end], at, "{src}: {span:?}");
    }
    // The alternatives' mismatch points at the SECOND `x`, the one that disagrees.
    let src = ERROR_DEMOS[5].0;
    let span = analyze(src).diagnostics[0].span;
    assert_eq!(span.start, src.rfind('x').unwrap(), "{src}");
}

/// Each program with an arm that can never be taken, and the pattern the warning sits on.
const WARNING_DEMOS: &[(&str, Option<&str>)] = &[
    ("match [1] { _ => 0, [] => 1 }", Some("[]")),
    ("match 1 { 0 => 1, 0 => 2, _ => 3 }", Some("0")),
    ("match true { true => 0, false => 1, _ => 2 }", Some("_")),
    // A guarded arm covers nothing, so the `_` after it is still needed.
    ("match 1 { x if x > 0 => 1, _ => 2 }", None),
];

#[test]
fn each_unreachable_arm_is_warned_on_its_pattern() {
    for &(src, at) in WARNING_DEMOS {
        let a = analyze(src);
        assert!(a.diagnostics.iter().all(|d| d.severity != Severity::Error), "{src}: {:?}", a.diagnostics);
        let warnings: Vec<_> = a.diagnostics.iter().filter(|d| d.message == "unreachable pattern").collect();
        match at {
            None => assert!(warnings.is_empty(), "{src}: {warnings:?}"),
            Some(at) => {
                assert_eq!(warnings.len(), 1, "{src}: {warnings:?}");
                let span = warnings[0].span;
                assert_eq!(&src[span.start..span.end], at, "{src}");
            }
        }
    }
    // The second `0`, not the first, is the one never taken.
    let src = WARNING_DEMOS[1].0;
    let w = analyze(src).diagnostics.into_iter().find(|d| d.message == "unreachable pattern").unwrap();
    assert_eq!(w.span.start, src.find("0 => 2").unwrap(), "{src}");
}
