//! `loop`, `break` with a value, and `return`, `break` and `continue` where a value is wanted, through
//! the public entry points: what each program runs to, and what the exit check, the typechecker and
//! the lints say about it. `three_way_oracle.rs` runs the same programs on every backend.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::language::{Language, ParseFor};
use redextape_core::typeck::result_type;
use redextape_core::{RunError, Severity, analyze, run};

/// `src` run by the reference interpreter, printed as the program would write it.
fn shown(src: &str) -> String {
    let value = run(src).unwrap_or_else(|e| panic!("{src} should run: {e:?}"));
    let (prog, _) = Language::Redextape.parse(src, ParseFor::Run);
    let ty = result_type(&prog.unwrap()).unwrap();
    Language::Redextape.value_text(&value, &ty, 100).unwrap()
}

/// Each diagnostic of `src` at `severity`, as its message and the text it points at.
fn said(src: &str, severity: Severity) -> Vec<(String, String)> {
    analyze(src)
        .diagnostics
        .into_iter()
        .filter(|d| d.severity == severity)
        .map(|d| (d.message, src[d.span.start..d.span.end].to_string()))
        .collect()
}

/// `src` is refused with exactly one error, `message`, pointing at `at`.
fn refused(src: &str, message: &str, at: &str) {
    assert_eq!(said(src, Severity::Error), [(message.to_string(), at.to_string())], "{src}");
    assert!(matches!(run(src), Err(RunError::Static(_))), "{src} must not run");
}

#[test]
fn a_loop_runs_until_a_break_and_takes_its_value() {
    for (src, want) in [
        ("let mut i = 0; let mut s = 0; let r = loop { if i == 5 { break s; } s += i; i += 1; }; r", "10"),
        ("let mut n = 0; loop { n += 1; if n == 3 { break; } } n", "3"),
        ("1 + loop { break 41 }", "42"),
        ("let x = loop { break 1 } + loop { break 2 }; x", "3"),
        ("let v = loop { break loop { break 3 } }; v", "3"),
        (
            "let mut x = 0; let r = loop { x += 1; let v = if x == 4 { break x * 10 } else { x }; if v == 2 { continue } }; r",
            "40",
        ),
    ] {
        assert_eq!(shown(src), want, "{src}");
    }
}

#[test]
fn a_return_where_a_value_is_wanted_leaves_the_function() {
    for (src, want) in [
        (
            "fn unwrap_or_zero(o: Option<Nat>) -> Nat { let v = match o { Option::Some(x) => x, Option::None => return 0 }; v + 1 } \
             (unwrap_or_zero(Option::Some(9)), unwrap_or_zero(Option::None))",
            "(10, 0)",
        ),
        ("fn f(x) { let y = if x == 0 { return 99 } else { x * 2 }; y + 1 } (f(0), f(4))", "(99, 9)"),
        ("fn f(x) { 10 + if x == 0 { return 7 } else { x } } (f(0), f(5))", "(7, 15)"),
        ("fn f() -> Nat { let v = { while true { return 7; } 2 }; v } f()", "7"),
        (
            "fn f(x) { let mut a = 0; let r = { a = 1; if x == 0 { return a } else { 2 } } + 3; r } (f(0), f(1))",
            "(1, 5)",
        ),
        ("fn f() { loop { break return 5 } } f()", "5"),
        ("fn f() { return loop { break 4 } } f()", "4"),
    ] {
        assert_eq!(shown(src), want, "{src}");
    }
}

#[test]
fn a_loop_can_leave_by_break_or_by_a_value_position_return() {
    let f = "fn f(xs: List<Nat>) { let mut i = 0; loop { if i == xs.len() { return 0; } \
             let v = match xs.get(i) { Option::Some(n) => n, Option::None => return 0 }; if v > 5 { break v } i += 1; } }";
    assert_eq!(shown(&format!("{f} (f([1, 8, 2]), f([1, 2]))")), "(8, 0)");
}

#[test]
fn a_continue_where_a_value_is_wanted_steps_the_loop() {
    let src = "let mut sum = 0; for i in 0..6 { let v = if i % 2 == 0 { continue } else { i }; sum += v; } sum";
    assert_eq!(shown(src), "9");
}

/// A `while`'s condition runs again before every turn, so an exit in it can leave on a later turn.
#[test]
fn a_while_condition_with_an_exit_runs_on_every_turn() {
    let src =
        "fn f(x) { let mut i = 0; while (if i == x { return 50 + i } else { i < 10 }) { i += 1; } i } (f(3), f(20))";
    assert_eq!(shown(src), "(53, 10)");
    // The condition runs before the body, so its `continue` steps the loop around the `while`.
    let src = "let mut n = 0; for i in 0..2 { while if i == 0 { continue } else { false } { } n += 1; } n";
    assert_eq!(shown(src), "1");
}

/// Parts run left to right, and an exit skips whatever comes after it.
#[test]
fn an_exit_skips_the_rest_of_its_value_and_nothing_before_it() {
    assert_eq!(shown("fn f() { let _ = (return 7) + head([]); 0 } f()"), "7");
    let src = "fn f() { let _ = head([]) + (return 7); 0 } f()";
    assert!(matches!(run(src), Err(RunError::Runtime(e)) if e.message.contains("head")), "{src}: {:?}", run(src));
}

/// `&&` and `||` leave their right side alone when the left decides, an exit in it included.
#[test]
fn a_short_circuit_skips_an_exit_on_its_right() {
    assert_eq!(shown("fn f() { let _ = false && (return 7); 1 } f()"), "1");
    assert_eq!(shown("fn f() { let _ = true || (return 7); 1 } f()"), "1");
    let src = "fn f(c) { let b = c && if true { return 1 } else { false }; if b { 2 } else { 3 } } (f(false), f(true))";
    assert_eq!(shown(src), "(3, 1)");
}

#[test]
fn only_a_loop_expression_takes_a_break_value() {
    let message = "`break` with a value is only allowed in a `loop`";
    refused("while true { break 1; }", message, "break 1");
    refused("for i in 0..3 { break i; }", message, "break i");
    refused("loop { while true { break 1; } }", message, "break 1");
}

#[test]
fn continue_takes_no_value() {
    refused("while true { continue 1; }", "`continue` takes no value", "1");
}

#[test]
fn an_exit_with_nothing_to_leave_is_refused_at_the_exit() {
    refused("break", "`break` outside a loop", "break");
    refused("break 1", "`break` outside a loop", "break 1");
    refused("continue", "`continue` outside a loop", "continue");
    refused("loop { let f = || { break 1 }; f(); }", "`break` cannot leave a closure or `fn`", "break 1");
    refused("loop { fn g() { break; } }", "`break` cannot leave a closure or `fn`", "break");
    refused("loop { let f = || { continue; }; }", "`continue` cannot leave a closure or `fn`", "continue");
    refused("return 1", "`return` outside a function", "return 1");
    refused("loop { return 1 }", "`return` outside a function", "return 1");
}

#[test]
fn a_loop_left_by_a_bare_break_has_no_value() {
    refused("let x = loop { break; }; x", "expected a value, found a statement (`Unit`)", "loop { break; }");
}

#[test]
fn every_break_value_of_a_loop_has_one_type() {
    let c = "let c = true; ";
    refused(
        &format!("{c}loop {{ if c {{ break 1 }} else {{ break true }} }}"),
        "type mismatch: expected `{integer}`, found `Bool`",
        "true",
    );
    refused(
        &format!("{c}loop {{ if c {{ break 1 }} else {{ break }} }}"),
        "type mismatch: expected `{integer}`, found `Unit`",
        "break",
    );
}

/// A `loop` in code nothing reaches takes its type from its `break`s, as one that runs does: in an arm, after a
/// `return`, and where such code cuts the whole `loop` off again.
#[test]
fn a_loop_in_dead_code_has_the_type_its_break_gives() {
    for (src, want) in [
        ("match 1 { _ => 3, _ => (loop { break (true, 1); }).1 }", "3"),
        ("struct P { x: Int } match 1 { _ => 3, _ => (loop { break P { x: 1 }; }).x }", "3"),
        ("fn f() -> Nat { return 1; (loop { break (true, 1); }).1 } f()", "1"),
        ("match 1 { _ => 3, _ => ({ let mut n = 0; loop { n += 1; if n > 1 { break (true, 1); } } }).1 }", "3"),
        ("match 1 { _ => 3, _ => ('a: loop { loop { break 'a (true, 1); } }).1 }", "3"),
        ("fn f() -> Nat { return 1; return 2; (loop { break (true, 1); }).1 } f()", "1"),
        ("fn f() -> Nat { return 1; match 1 { _ => 3, _ => (loop { break (true, 1); }).1 } } f()", "1"),
    ] {
        assert_eq!(said(src, Severity::Error), [], "{src}");
        assert_eq!(shown(src), want, "{src}");
    }
}

/// So the `break`s of one there must agree, with each other and with the code around the `loop`.
#[test]
fn a_loop_in_dead_code_is_held_to_the_type_of_its_breaks() {
    refused(
        "let c = true; match 1 { _ => 3, _ => { loop { if c { break 1; } break true; }; 4 } }",
        "type mismatch: expected `{integer}`, found `Bool`",
        "true",
    );
    refused(
        "match 1 { _ => 3, _ => { let x: Bool = loop { break 1; }; 4 } }",
        "type mismatch: expected `Bool`, found `{integer}`",
        "loop { break 1; }",
    );
    refused(
        "match 1 { _ => 3, _ => { let x = loop { break; }; 4 } }",
        "expected a value, found a statement (`Unit`)",
        "loop { break; }",
    );
}

/// A `break` in dead code whose `loop` is outside it gives that `loop` no type, since it never runs. rustc has it give
/// one, and refuses these.
#[test]
fn a_dead_break_gives_no_type_to_a_live_loop() {
    for (src, want) in [
        ("loop { break 1; break true; }", "1"),
        ("'a: loop { break 1; loop { break 'a true; } }", "1"),
        ("loop { match 1 { _ => break 1, _ => break true } }", "1"),
    ] {
        assert_eq!(said(src, Severity::Error), [], "{src}");
        assert_eq!(shown(src), want, "{src}");
    }
}

/// A `loop` with no `break` never finishes, so it takes any type and what follows it is dead.
#[test]
fn a_loop_without_a_break_diverges() {
    assert_eq!(shown("fn f() -> Nat { loop { return 1; } } f()"), "1");
    assert!(said("fn f() -> Nat { loop { return 1; } } f()", Severity::Warning).is_empty());
    let src = "fn f() -> Nat { loop { return 1; } 2 } f()";
    assert_eq!(said(src, Severity::Warning), [("unreachable code".to_string(), "2".to_string())]);
    assert_eq!(shown(src), "1");
}

/// A `let` whose value always leaves binds nothing, so a use of it types as anything and is dead.
#[test]
fn a_binding_of_an_exit_is_dead() {
    for (src, rest) in
        [("fn f() { let x = return 0; x + 1 } f()", "x + 1"), ("fn f() { let x = return 0; x == x } f()", "x == x")]
    {
        assert!(said(src, Severity::Error).is_empty(), "{src}");
        assert_eq!(said(src, Severity::Warning), [("unreachable code".to_string(), rest.to_string())], "{src}");
        assert_eq!(shown(src), "0", "{src}");
    }
}

#[test]
fn a_for_head_with_an_exit_still_lets_the_body_return() {
    for (src, want) in [
        ("fn f() -> Nat { for i in 0..loop { break 3 } { if i == 1 { return 10; } } 99 } f()", "10"),
        (
            "fn f(xs: List<Nat>) -> Nat { for x in (if xs.len() == 0 { return 0 } else { xs }) { if x > 2 { return x; } } 1 } (f([5]), f([]))",
            "(5, 0)",
        ),
    ] {
        assert_eq!(shown(src), want, "{src}");
    }
}

#[test]
fn a_callee_is_called_as_it_was_before_a_later_argument_reassigned_it() {
    let src = "fn t(c: Bool) -> Nat { let mut g = |a: Nat, b: Nat| a + b; g({ g = |a: Nat, b: Nat| a * b; 3 }, if c { return 0 } else { 4 }) } (t(false), t(true))";
    assert_eq!(shown(src), "(7, 0)");
}

/// An argument that calls a closure or `fn` reassigning the callee does not change the function called:
/// it is the one read before the arguments ran, as `g(swap(), 4)` calls it with no exit in the arguments.
/// Every leg runs the same Core, so only these hand-worked answers can tell.
#[test]
fn a_callee_reassigned_by_a_closure_or_fn_an_argument_calls_is_the_one_read_first() {
    for src in [
        "fn t(c: Bool) -> Nat { let mut g = |a: Nat, b: Nat| a + b; let swap = || { g = |a: Nat, b: Nat| a * b; 3 }; g(swap(), if c { return 0 } else { 4 }) } (t(false), t(true))",
        "fn t(c: Bool) -> Nat { let mut g = |a: Nat, b: Nat| a + b; fn swap() -> Nat { g = |a: Nat, b: Nat| a * b; 3 } g(swap(), if c { return 0 } else { 4 }) } (t(false), t(true))",
    ] {
        assert_eq!(shown(src), "(7, 0)", "{src}");
    }
}

/// A variable read to the left of a block that assigns it and may exit keeps the value it was read with:
/// `x + { x = 10; … }` adds 1, not 10. A hand-worked answer, for the reason the test above gives.
#[test]
fn a_variable_read_left_of_an_exit_keeps_the_value_it_was_read_with() {
    let src = "fn f(c: Bool) -> Nat { let mut x = 1; let r = x + { x = 10; if c { return x } else { 2 } }; r } (f(true), f(false))";
    assert_eq!(shown(src), "(10, 3)");
}

#[test]
fn a_function_declared_in_a_branch_beside_an_exit_runs() {
    let src =
        "fn f(c: Bool) -> Nat { let v = if c { return 0 } else { fn g() -> Nat { 1 } g() }; v } (f(false), f(true))";
    assert_eq!(shown(src), "(1, 0)");
}

#[test]
fn a_struct_pattern_takes_its_value_or_list_from_where_an_exit_may_leave() {
    for (src, want) in [
        (
            "struct Point { x: Nat, y: Nat } let mut s = 0; for Point { x, y } in [Point { x: 0, y: 9 }, Point { x: 2, y: 5 }] { let v = if x == 0 { continue } else { y }; s += v; } s",
            "5",
        ),
        (
            "struct Point { x: Nat, y: Nat } fn f(c: Bool, p: Point) -> Nat { let Point { x, y } = if c { return 0 } else { p }; x * 10 + y } (f(true, Point { x: 1, y: 2 }), f(false, Point { x: 3, y: 4 }))",
            "(0, 34)",
        ),
        (
            "struct Point { x: Nat, y: Nat } fn f(c: Bool, ps: List<Point>) -> Nat { let mut s = 0; for Point { x, y } in (if c { return 9 } else { ps }) { s += x * y; } s } (f(true, [Point { x: 1, y: 2 }]), f(false, [Point { x: 1, y: 2 }, Point { x: 3, y: 1 }]))",
            "(9, 5)",
        ),
    ] {
        assert_eq!(shown(src), want, "{src}");
    }
}
