//! Loop sugar, early exits and annotations through the source entry points.

use redextape_core::value::Value;
use redextape_core::{Severity, analyze, run};

#[test]
fn continue_steps_and_break_leaves_a_list_loop() {
    let src = "let mut s = 0; for x in [1, 2, 3, 4] { if x == 2 { continue; } if x == 4 { break; } s += x; } s";
    assert_eq!(run(src).ok(), Some(Value::Nat(4)));
}

#[test]
fn continue_steps_an_inclusive_range() {
    let src = "let mut s = 0; for i in 1..=5 { if i == 3 { continue; } s += i; } s";
    assert_eq!(run(src).ok(), Some(Value::Nat(12)));
}

#[test]
fn return_leaves_both_loops_in_an_annotated_function() {
    let src =
        "fn pick(xs: List<Nat>) -> Nat { for x in xs { for i in 1..=x { if i == 2 { return x; } } } 0 } pick([1, 3])";
    assert_eq!(run(src).ok(), Some(Value::Nat(3)));
}

/// A list loop's head runs before the loop, so a `continue` there has no loop of its own to step.
#[test]
fn a_continue_in_a_list_head_has_no_loop_to_step() {
    let src = "for _ in { continue; [1] } { } 0";
    let errors: Vec<_> = analyze(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].message, "`continue` outside a loop");
    assert_eq!(&src[errors[0].span.start..errors[0].span.end], "continue");
    let src = "let mut n = 0; for i in 0..3 { for _ in { if i == 1 { continue; } [i] } { n += 1; } } n";
    assert_eq!(run(src).ok(), Some(Value::Nat(2)));
}

#[test]
fn a_return_in_a_compound_value_leaves_the_function() {
    let src = "fn f() -> Nat { let mut x: Nat = 0; x += { return 1; 2 }; x } f()";
    assert_eq!(run(src).ok(), Some(Value::Nat(1)));
    let errors: Vec<_> = analyze(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn discarded_loop_returns_do_not_make_generic_siblings_recursive() {
    let g = "fn g<U>(x: U) -> U { f(1); f(x) }";
    for loop_stmt in ["for i in [x] { break; return g(i); }", "for _ in 0..=0 { continue; return g(x); }"] {
        let f = format!("fn f<T>(x: T) -> T {{ {loop_stmt} x }}");
        for src in [format!("{f} {g} g(true)"), format!("{g} {f} g(true)")] {
            let diagnostics = analyze(&src).diagnostics;
            assert!(matches!(run(&src), Ok(Value::Bool(true))), "{src}: {diagnostics:?}");
            assert_eq!(diagnostics.len(), 1, "{src}: {diagnostics:?}");
            assert_eq!(diagnostics[0].severity, Severity::Warning);
            assert_eq!(diagnostics[0].message, "unreachable code");
        }
    }
}

#[test]
fn discarded_loop_code_cannot_constrain_live_types() {
    for src in [
        "fn f(x) { for i in [x] { break; return i + 1; } x } f(true)",
        "fn f(x) { for _ in 0..=0 { continue; return x + 1; } x } f(true)",
        "fn f(x) { return x; for _ in [1] { return x + 1; } } f(true)",
    ] {
        assert!(matches!(run(src), Ok(Value::Bool(true))), "{src}: {:?}", analyze(src).diagnostics);
    }
}

#[test]
fn discarded_loops_keep_captures_for_local_diagnostics() {
    for (src, at) in [
        ("fn f(x: Bool) { for i in [x] { break; return i + 1; } x } f(true)", "i"),
        ("fn f(x: Bool) { for _ in 0..=0 { continue; return x + 1; } x } f(true)", "x"),
        ("fn f(x: Bool) { return x; for i in [1] { return i + x; } } f(true)", "x"),
    ] {
        let errors: Vec<_> = analyze(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect();
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        assert_eq!(errors[0].message, "expected `Nat`, found `Bool`", "{src}");
        assert_eq!(&src[errors[0].span.start..errors[0].span.end], at, "{src}");
    }
}
