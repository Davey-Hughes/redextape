//! `if` without `else`, `break`, `continue` and `return`, through the public entry points: what each
//! program runs to, prints as and is typed as, and what the typechecker and the lints say about it.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::{Severity, analyze, format, run};
use redextape_core::{parser::parse, ty, typeck::result_type, value::Value};

/// `src` run by the reference interpreter, as a number.
fn nat(src: &str) -> i64 {
    match run(src) {
        Ok(Value::Int(n)) => n,
        other => panic!("{src} should run to a number: {other:?}"),
    }
}

/// The error messages `src` produces, each with the text it points at, which must be at least one.
fn errors(src: &str) -> Vec<(String, String)> {
    let errs: Vec<_> = analyze(src)
        .diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.message, src[d.span.start..d.span.end].to_string()))
        .collect();
    assert!(!errs.is_empty(), "{src} should not typecheck");
    errs
}

/// `src` formatted, which must succeed.
fn fmt(src: &str) -> String {
    format(src).unwrap_or_else(|ds| panic!("{src} should format: {ds:?}"))
}

#[test]
fn an_if_without_else_runs_its_block_only_when_its_condition_holds() {
    assert_eq!(nat("let mut x = 0; if true { x = 1; } x"), 1);
    assert_eq!(nat("let mut x = 0; if false { x = 1; } x"), 0);
}

/// The chain ends without `else`, then an `if` with one ends its statement with no `;`.
#[test]
fn an_open_else_if_chain_runs_the_first_link_that_holds() {
    let src = "let mut x = 0; let k = 2; if k == 1 { x = 10; } else if k == 2 { x = 20; } \
               if false { x = 1; } else { x = x + 1; } x";
    assert_eq!(nat(src), 21);
    assert_eq!(nat(&src.replace("let k = 2", "let k = 3")), 1);
}

#[test]
fn an_if_without_else_with_a_value_is_an_error_at_the_value() {
    assert_eq!(
        errors("let c = true; if c { 5 } 0"),
        [("an `if` without `else` has no value".to_string(), "5".to_string())]
    );
    assert_eq!(
        errors("let c = true; if c { 1; } else if c { 5 } 0"),
        [("an `if` without `else` has no value".to_string(), "5".to_string())]
    );
}

#[test]
fn an_if_whose_branches_have_no_value_is_a_statement_and_not_a_value() {
    assert_eq!(nat("let mut x = 0; if x == 0 { x = 4; } else { x = 5; } x"), 4);
    let errs = errors("let mut x = 0; let v = if x == 0 { x = 4; } else { x = 5; }; 0");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].0.starts_with("expected a value, found a statement"), "{errs:?}");
}

#[test]
fn an_open_if_prints_without_a_semicolon_and_an_if_with_else_keeps_one() {
    assert_eq!(fmt("let mut x = 0; if x == 0 { x = 1; }; x"), "let mut x = 0;\nif x == 0 {\n    x = 1;\n}\nx\n");
    assert_eq!(
        fmt("let mut x = 0; if x == 0 { x = 1; } else { x = 2; } x"),
        "let mut x = 0;\nif x == 0 {\n    x = 1;\n} else {\n    x = 2;\n};\nx\n"
    );
    // In an operand an open `if` keeps the parens it was written with: without them the `+` would
    // start a statement of its own.
    assert_eq!(fmt("(if c { 1; }) + 1"), "(if c {\n    1;\n}) + 1\n");
}

#[test]
fn an_exit_span_includes_grouping_but_a_result_type_error_points_at_the_value() {
    assert_eq!(errors("return ((1))"), [("`return` outside a function".into(), "return ((1))".into())]);
    assert_eq!(
        errors("fn f() -> Bool { return (1); } f()"),
        [("type mismatch: expected `Bool`, found `{integer}`".into(), "1".into())]
    );
}

#[test]
fn a_grouped_if_can_end_a_statement_before_the_next_expression() {
    let src = "(if true { 1 } else { 2 }) 3";
    assert_eq!(nat(src), 3);
    assert_eq!(fmt(src), "if true {\n    1\n} else {\n    2\n};\n3\n");
}

/// The lane's demos with their values, as the oracles hold them. Kept in step with
/// `three_way_oracle.rs`'s `EXIT_DEMOS` by hand: these run them through `crate::run` alone.
const DEMOS: &[(&str, &str)] = &[
    ("fn f(n) { if n == 0 { return 7; } n + 1 } f(0) + f(4) * 2", "17"),
    ("let mut s = 0; for i in 0..6 { if i == 2 { continue; } s = s + i; } s", "13"),
    ("let mut c = 0; for i in 0..3 { for j in 0..9 { if j == i { break; } c = c + 1; } } c", "3"),
    (
        "fn pair(n) { for i in 0..n { for j in 0..n { if i * j == 2 { return i * 10 + j; } } } 0 } pair(3) + pair(1)",
        "12",
    ),
    (
        "let mut s = 0; let mut i = 0; while i < 5 { i = i + 1; if i > 1 { if i == 3 { continue; } s = s + 2; } else { s = s + 1; } s = s + 5; } s",
        "27",
    ),
    (
        "fn g(n) { let mut r = 0; if n > 2 { if n == 5 { return 20; } r = 1; } else { r = 2; } r + 10 } g(5) + g(3) + g(1)",
        "43",
    ),
    ("fn m(n) { if n > 1 { if n > 2 { return 3 } else { 1 } } else { 2 }; 9 } m(3) * 10 + m(2) + m(0)", "48"),
    (
        "fn h(n) { let f = |xs| { while true { if head(xs) > 1 { return head(xs); } xs = tail(xs); } 0 }; f(n) + 1 } h([1, 3]) * 10 + h([2])",
        "43",
    ),
    (
        "fn firsts(xs) { while true { if is_empty(xs) { return [0]; } if head(xs) > 2 { return [head(xs), 1]; } xs = tail(xs); } [9] } firsts([1, 5])",
        "[5, 1]",
    ),
    (
        "let mut xs = [3, 1]; let mut n = 0; while head(xs) > 0 { n = n + 1; xs = tail(xs); if is_empty(xs) { break; } } n",
        "2",
    ),
    (
        "let mut x = 0; let k = 2; if k == 1 { x = 10; } else if k == 2 { x = 20; } if false { x = 1; } else { x = x + 1; } x",
        "21",
    ),
];

#[test]
fn each_demo_runs_to_its_value() {
    for (src, want) in DEMOS {
        let got = run(src).unwrap_or_else(|e| panic!("{src} should run: {e:?}"));
        assert_eq!(format!("{got:?}"), format!("{:?}", run(want).unwrap()), "{src}");
    }
}

#[test]
fn each_demo_formats_to_a_fixed_point_that_runs_to_the_same_value() {
    for (src, want) in DEMOS {
        let once = fmt(src);
        assert_eq!(fmt(&once), once, "{src} formats to\n{once}");
        let got = run(&once).unwrap_or_else(|e| panic!("{once} should run: {e:?}"));
        assert_eq!(format!("{got:?}"), format!("{:?}", run(want).unwrap()), "{once}");
    }
}

#[test]
fn each_exit_message_points_at_its_exit() {
    let cases = [
        ("let mut i = 0; while i < 3 { i = i + 1; break; } break; i", "`break` outside a loop", "break"),
        ("fn f() { continue; } f()", "`continue` outside a loop", "continue"),
        ("while true { let f = || { continue; }; }", "`continue` cannot leave a closure or `fn`", "continue"),
        ("for i in 0..1 { fn g() { break; } }", "`break` cannot leave a closure or `fn`", "break"),
        ("let x = 1; return x", "`return` outside a function", "return x"),
        (
            "let mut i = 0; while i < 3 { i += 1; break i; } i",
            "`break` with a value is only allowed in a `loop`",
            "break i",
        ),
    ];
    for (src, message, at) in cases {
        assert!(errors(src).contains(&(message.to_string(), at.to_string())), "{src}: {:?}", errors(src));
    }
}

/// An exit where a value is wanted leaves at once, so what is left of that value is never computed.
#[test]
fn an_exit_where_a_value_is_wanted_leaves_from_there() {
    assert_eq!(nat("fn f() { (return 1) + 2 } f()"), 1);
    assert_eq!(nat("fn f(c) { let v = if c { 1 } else { return 0 }; v + 5 } f(true) * 10 + f(false)"), 60);
    assert_eq!(nat("fn f() { let v = { while true { return 1; } 2 }; v } f()"), 1);
}

#[test]
fn a_return_of_the_wrong_type_is_an_error() {
    assert_eq!(
        errors("fn f(x: Nat) { if x > 0 { return true; } 1 } f(1)"),
        [("type mismatch: expected `{integer}`, found `Bool`".into(), "true".into())]
    );
    assert_eq!(
        errors("let f = |x: Nat| { if x > 0 { return true; } 1 }; f(1)"),
        [("type mismatch: expected `{integer}`, found `Bool`".into(), "true".into())]
    );
}

#[test]
fn written_result_type_errors_point_at_the_returned_value_or_reachable_tail() {
    for (src, at) in [
        ("fn f() -> Nat { return false; } f()", "false"),
        ("fn f() -> Nat { return; } f()", "return"),
        ("fn f(b: Bool) -> Nat { if b { return 1; } false } f(false)", "false"),
        ("fn f<T>(x: T) -> T { return 1; } f(true)", "1"),
        (
            "fn f<T>(x: T, done: Bool) -> T { if done { return 0; } return g(x); } \
             fn g<U>(x: U) -> U { return f(x, true); } g(false)",
            "0",
        ),
    ] {
        let ds = errors(src);
        assert_eq!(ds.len(), 1, "{src}: {ds:?}");
        assert!(ds[0].0.starts_with("type mismatch: "), "{src}: {ds:?}");
        assert_eq!(ds[0].1, at, "{src}: {ds:?}");
    }
}

#[test]
fn written_types_and_early_exits_survive_formatting_and_lowering() {
    let src = "fn both() -> (Nat, Bool) { return (id(1), id(true)); } \
        fn id<T>(x: T) { let local: fn(T) -> T = |y: T| return y; return local(x); } both()";
    let formatted = fmt(src);
    assert_eq!(fmt(&formatted), formatted);
    assert_eq!(run(&formatted).unwrap().observable(), run("({ let n: Nat = 1; n }, true)").unwrap().observable());
    assert_eq!(run("fn f() -> Nat { return 3; false } f()").ok(), Some(Value::Nat(3)));
    assert_eq!(run("fn f(x: Nat) -> Nat { if x > 0 { return x; } let v: Nat = 3; v } f(0)").ok(), Some(Value::Nat(3)));
}

#[test]
fn an_open_if_cannot_produce_a_value_of_a_declared_type_parameter() {
    assert_eq!(
        errors("fn f<T>(x: T) { if true { x } } f(1)"),
        [("an `if` without `else` has no value".into(), "x".into())]
    );
}

#[test]
fn an_open_if_reports_the_tail_after_its_type_is_inferred() {
    for src in [
        "fn f(x) { if true { x } x + 1 } f(2)",
        "fn f(x) { if true { x } } f(2)",
        "fn f(x) { if false {} else if true { x } x + 1 } f(2)",
    ] {
        assert_eq!(errors(src), [("an `if` without `else` has no value".into(), "x".into())], "{src}");
    }
    assert_eq!(nat("fn unit() {} fn f(x) { if true { x } 3 } f(unit())"), 3);
    assert_eq!(nat("fn f(b) { if b { return 3 } 2 } f(true)"), 3);
}

#[test]
fn open_if_tail_constraints_follow_aliases_without_becoming_polymorphic() {
    let f = "fn f(x, y) { if false { x } if false { y } if true { x } else { y } } let alias = f;";
    let src = format!("{f} alias(1, 2)");
    assert_eq!(
        errors(&src),
        [
            ("an `if` without `else` has no value".into(), "x".into()),
            ("an `if` without `else` has no value".into(), "y".into()),
        ]
    );
    assert_eq!(nat(&format!("{f} fn unit() {{}} alias(unit(), unit()); 7")), 7);
    assert_eq!(nat(&format!("{f} 7")), 7);
}

#[test]
fn an_open_if_checks_the_result_of_a_deferred_projection() {
    let src = "fn root<T>() -> Nat { return helper((1, true)); } \
               fn helper(x) { if true { x.0 } return 1; } root()";
    assert_eq!(errors(src), [("an `if` without `else` has no value".into(), "x.0".into())]);
}

#[test]
fn dead_returns_do_not_determine_the_result_of_the_active_function() {
    for src in [
        "fn f() { while true { break; return false; } 1 } f()",
        "fn f() -> Nat { return 1; return false } f()",
        "let f = || { for _i in 0..1 { continue; return false; } 1 }; f()",
    ] {
        let ds = analyze(src).diagnostics;
        assert_eq!(ds.len(), 1, "{src}: {ds:?}");
        assert_eq!((ds[0].severity, ds[0].message.as_str()), (Severity::Warning, "unreachable code"));
        let want = if src.contains("-> Nat") { Value::Nat(1) } else { Value::Int(1) };
        assert_eq!(run(src).ok(), Some(want), "{src}");
    }
}

#[test]
fn mutually_recursive_generic_siblings_infer_results_from_reachable_returns() {
    let f = "fn f<T>(x: T, n: Nat) { if n == 0 { return x; return false; } return g(x, n - 1); }";
    let g = "fn g<U>(x: U, n: Nat) { return f(x, n); return 0; }";
    let expected = run("(true, 7)").unwrap().observable();
    for (first, second) in [(f, g), (g, f)] {
        let src = format!("{first} {second} (f(true, 2), g(7, 2))");
        let (program, parse_errors) = parse(&src);
        assert!(parse_errors.is_empty(), "{parse_errors:?}");
        assert_eq!(ty::show(&result_type(&program.unwrap()).unwrap()), "(Bool, Int)", "{src}");
        assert_eq!(run(&src).unwrap().observable(), expected, "{src}");
        let ds = analyze(&src).diagnostics;
        assert_eq!(ds.len(), 2, "{src}: {ds:?}");
        assert!(ds.iter().all(|d| d.severity == Severity::Warning && d.message == "unreachable code"), "{ds:?}");
    }
}

#[test]
fn a_dead_reference_does_not_make_generic_siblings_recursive() {
    let g = "fn g<U>(x: U) -> U { f(1); f(x) }";
    for dead in ["return g(x);", "g(x)", "return x.g();", "fn unused() -> T { g(x) }"] {
        let f = format!("fn f<T>(x: T) -> T {{ return x; {dead} }}");
        for src in [format!("{f} {g} g(true)"), format!("{g} {f} g(true)")] {
            assert!(matches!(run(&src), Ok(Value::Bool(true))), "{src}: {:?}", analyze(&src).diagnostics);
        }
    }
    let ds = errors("fn f<T>(x: T) -> T { return g(x); } fn g<U>(x: U) -> U { f(1); f(x) } g(true)");
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(ds[0].1, "f(1)");
}

#[test]
fn dead_code_does_not_constrain_live_parameters_or_captures() {
    assert!(matches!(run("fn f(x) { return x; x + 1; } f(true)"), Ok(Value::Bool(true))));
    for src in [
        "fn id(x) { return x; return !x; } id(7)",
        "fn f(x) { if false { return x; return !x; } x } f(7)",
        "let id = |x| { return x; let _n = !x; }; id(7)",
        "let mut items = []; fn f() { return 7; items = [false]; } fn g() { return 7; items = [1]; } f() + g() - 7",
    ] {
        assert_eq!(run(src).ok(), Some(Value::Int(7)));
    }
}

#[test]
fn dead_calls_still_check_their_operands_against_live_types() {
    for (src, at) in [
        ("fn f() { return 1; return sibling(true); } fn sibling(x: Nat) { x } f()", "sibling(true)"),
        ("fn f(x) { return x + 1; return !x; } f(0)", "x"),
        ("fn f(x: Bool) { return x; x + 1; } f(true)", "x"),
        ("fn f() { return 1; let x = true; return x + 1; } f()", "x"),
        (
            "let mut items = []; fn f() { return 7; items = [false]; } let value = f(); items = [7]; value",
            "items = [false];",
        ),
    ] {
        let ds = errors(src);
        assert_eq!(ds.len(), 1, "{src}: {ds:?}");
        assert_eq!(ds[0].1, at, "{src}: {ds:?}");
    }
}

#[test]
fn a_dead_error_does_not_prevent_live_projection_replay() {
    let src = "fn root<T>() -> Nat { let _: (Nat, Bool) = make(); return proj(); return missing; } \
               fn proj() { return make().0; } fn make() { return [].head(); } root()";
    assert_eq!(errors(src), [("unbound variable `missing`".into(), "missing".into())]);
}

#[test]
fn functions_in_dead_code_can_replay_their_own_projections() {
    let src = "fn early() -> Nat { return 7; \
                  fn root<T>() -> Nat { let _: (Nat, Bool) = make(); return proj(); } \
                  fn proj() { return make().0; } fn make() { return [].head(); } root(); \
               } early()";
    assert_eq!(run(src).ok(), Some(Value::Nat(7)));
}

#[test]
fn dead_return_values_and_nested_function_bodies_still_typecheck() {
    for (src, message, at) in [
        ("fn f() { return 1; return missing; } f()", "unbound variable `missing`", "missing"),
        (
            "fn f() { return 1; fn g() -> Nat { return false; } } f()",
            "type mismatch: expected `Nat`, found `Bool`",
            "false",
        ),
        (
            "fn f() { return 1; let g = || { if true { return false; } 2 }; } f()",
            "type mismatch: expected `{integer}`, found `Bool`",
            "false",
        ),
    ] {
        assert_eq!(errors(src), [(message.into(), at.into())], "{src}");
    }
}

#[test]
fn code_after_an_item_that_always_exits_warns_once_at_its_first_item() {
    let warnings: Vec<_> = analyze("fn f() { return 1; 2 } f()")
        .diagnostics
        .into_iter()
        .map(|d| (d.severity, d.message, d.span))
        .collect();
    let src = "fn f() { return 1; 2 } f()";
    let at = src.find('2').unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!((warnings[0].0, warnings[0].1.as_str()), (Severity::Warning, "unreachable code"));
    assert_eq!((warnings[0].2.start, warnings[0].2.end), (at, at + 1));
    assert_eq!(nat(src), 1);
    let src = "fn f(x) { if x { return 1; } else { return 2; } let y = 3; y } f(false)";
    let ds = analyze(src).diagnostics;
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(&src[ds[0].span.start..ds[0].span.end], "let y = 3;");
    assert_eq!(nat(src), 2);
    // Code inside code already reported is not reported again.
    let src = "fn f() { return 1; if true { return 2; 3 } else { 4 } } f()";
    let ds = analyze(src).diagnostics;
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(&src[ds[0].span.start..ds[0].span.end], "if true { return 2; 3 } else { 4 }");
}

#[test]
fn an_unreachable_tail_does_not_determine_the_blocks_type() {
    for src in [
        "fn f() { return 1; false } f()",
        "let f = || { return 1; false }; f()",
        "fn f() { if true { return 1; false } 2 } f()",
    ] {
        let ds = analyze(src).diagnostics;
        assert_eq!(ds.len(), 1, "{src}: {ds:?}");
        assert_eq!((ds[0].severity, ds[0].message.as_str()), (Severity::Warning, "unreachable code"));
        let want = if src.contains("-> Nat") { Value::Nat(1) } else { Value::Int(1) };
        assert_eq!(run(src).ok(), Some(want), "{src}");
    }
}

#[test]
fn a_fn_called_only_in_a_return_is_lowered_before_its_caller() {
    assert_eq!(nat("fn a(n) { return b(n); } fn b(n) { n } a(3)"), 3);
}

#[test]
fn a_bare_return_gives_unit_and_a_closure_returns_on_its_own() {
    assert_eq!(nat("let mut n = 0; fn f() { if n > 0 { return; } n = 5; } f(); f(); n"), 5);
    assert_eq!(nat("fn f(xs) { let g = |x| { if x > 1 { return 10; } x }; g(head(xs)) + g(3) } f([1])"), 11);
    assert_eq!(nat("let mut s = 0; for i in 0..3 { for j in 0..3 { if j > i { continue; } s = s + 1; } } s"), 6);
}
