//! `for x in list`, `for i in a..=b` and `x op= e`, through the public entry points: what each program
//! runs to and what the typechecker and the lints say about it.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::value::Value;
use redextape_core::{RunError, Severity, analyze, run};

/// `src` run by the reference interpreter, as a number.
fn nat(src: &str) -> i64 {
    match run(src) {
        Ok(Value::Int(n)) => n,
        other => panic!("{src} should run to a number: {other:?}"),
    }
}

/// `src` runs to the value `expected`, itself a program, runs to.
fn runs_like(src: &str, expected: &str) {
    let want = run(expected).unwrap_or_else(|e| panic!("{expected} should run: {e:?}"));
    match run(src) {
        Ok(got) => assert_eq!(got, want, "{src}"),
        other => panic!("{src} should run to the value of {expected}: {other:?}"),
    }
}

/// `src` typechecks and faults at run time with the message `message`, so a loop that runs out of steps
/// instead of faulting fails.
fn faults(src: &str, message: &str) {
    match run(src) {
        Err(RunError::Runtime(e)) => assert_eq!(e.message, message, "{src}"),
        other => panic!("{src} should fault with {message:?}: {other:?}"),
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

/// Every diagnostic `src` produces, each with the text it points at.
fn diagnostics(src: &str) -> Vec<(String, String)> {
    analyze(src).diagnostics.into_iter().map(|d| (d.message, src[d.span.start..d.span.end].to_string())).collect()
}

// --- List loops ---

#[test]
fn a_list_loop_sums_its_elements() {
    assert_eq!(nat("let mut s = 0; for x in [1, 2, 3] { s += x; } s"), 6);
}

#[test]
fn a_loop_over_the_empty_list_runs_no_iterations() {
    assert_eq!(nat("let mut c = 0; for _ in [] { c += 1; } c"), 0);
}

/// The list is read once: a body that grows the variable the list came from neither lengthens the loop
/// nor sees its own additions. A loop that re-read `xs` on every step would never stop.
#[test]
fn the_body_cannot_lengthen_the_list_it_walks() {
    runs_like("let mut xs = [1, 2]; for x in xs { xs = cons(x, xs); } xs", "[2, 1, 1, 2]");
}

/// The head runs once, before the first test: `n` counts its runs.
#[test]
fn the_list_head_is_evaluated_once() {
    assert_eq!(nat("let mut n = 0; let mut s = 0; for x in { n += 1; [1, 2, 3] } { s += x; } s * 10 + n"), 61);
}

#[test]
fn nested_list_loops_keep_rests_of_their_own() {
    assert_eq!(nat("let mut s = 0; for xs in [[1, 2], [3]] { for x in xs { s += x; } } s"), 6);
}

#[test]
fn a_list_loop_walks_a_list_of_functions() {
    assert_eq!(nat("let mut s = 0; for f in [|x| x + 1, |x| x * 2] { s = f(s + 1); } s"), 6);
}

#[test]
fn a_list_loop_walks_a_list_of_tuples() {
    assert_eq!(nat("let mut s = 0; for p in [(1, 2), (3, 4)] { s += p.0 * p.1; } s"), 14);
}

#[test]
fn a_list_loop_walks_a_strings_characters() {
    runs_like("let mut s = []; for c in \"12\".chars() { s = cons(c, s); } s.string()", "\"21\"");
}

// --- Inclusive ranges ---

#[test]
fn an_inclusive_range_runs_through_its_end() {
    assert_eq!(nat("let mut s = 0; for i in 1..=4 { s += i; } s"), 10);
}

#[test]
fn an_inclusive_range_past_its_end_runs_no_iterations() {
    assert_eq!(nat("let mut s = 0; for i in 3..=2 { s += i; } s"), 0);
}

#[test]
fn an_inclusive_range_ending_at_its_start_runs_once() {
    assert_eq!(nat("let mut s = 0; for i in 4..=4 { s += i; } s"), 4);
}

/// The end is read once, before the first test, so the body cannot move it.
#[test]
fn the_body_cannot_move_the_end_of_an_inclusive_range() {
    assert_eq!(nat("let mut n = 2; let mut c = 0; for _ in 0..=n { n += 1; c += 1; } c * 10 + n"), 35);
}

#[test]
fn an_inclusive_range_nests_in_a_list_loop() {
    assert_eq!(nat("let mut s = 0; for x in [1, 2] { for i in 1..=x { s += i; } } s"), 4);
}

/// At an end of `u64::MAX`, `i <= end` always holds and `i + 1` saturates: the loop still stops,
/// after the iteration that sees `u64::MAX`.
#[test]
fn an_inclusive_range_ending_at_the_largest_number_stops_there() {
    let src = "let lo: Nat = 18446744073709551613; let hi: Nat = 18446744073709551615; \
               let mut s: Nat = 0; for i in lo..=hi { s += i - 18446744073709551612; } s";
    assert_eq!(run(src).ok(), Some(Value::Nat(6)));
}

#[test]
fn an_inclusive_range_of_the_largest_number_alone_runs_once() {
    let src = "let hi: Nat = 18446744073709551615; let mut c: Nat = 0; for _ in hi..=hi { c += 1; } c";
    assert_eq!(run(src).ok(), Some(Value::Nat(1)));
}

// --- Compound assignment ---

#[test]
fn each_compound_assignment_stores_its_operation() {
    assert_eq!(nat("let mut x = 10; x += 5; x -= 3; x *= 4; x /= 6; x %= 5; x"), 3);
}

/// The value runs first, then `x` is read: Rust's order. Reading `x` first would answer 3.
#[test]
fn a_compound_assignment_reads_its_target_after_its_value() {
    assert_eq!(nat("let mut x = 1; x += { x = 10; 2 }; x"), 12);
}

/// On a `Nat`, `-=` is monus, as `-` is.
#[test]
fn minus_assign_stops_at_zero() {
    assert_eq!(run("let mut x: Nat = 2; x -= 5; x").ok(), Some(Value::Nat(0)));
}

#[test]
fn divide_assign_by_zero_faults() {
    faults("let mut x = 7; x /= 0; x", "division by zero");
}

#[test]
fn remainder_assign_by_zero_faults() {
    faults("let mut x = 7; x %= 0; x", "remainder by zero");
}

#[test]
fn a_zero_met_inside_a_list_loop_faults() {
    faults("let mut s = 6; for d in [3, 0] { s /= d; } s", "division by zero");
}

// --- Typecheck ---

#[test]
fn a_string_is_not_a_list_to_loop_over() {
    let errs = errors("for c in \"hi\" { } 0");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].0.starts_with("type mismatch: expected `List<t"), "{errs:?}");
    assert!(errs[0].0.ends_with(">`, found `String`"), "{errs:?}");
    assert_eq!(errs[0].1, "\"hi\"");
}

#[test]
fn a_list_loop_variable_is_immutable() {
    let errs = errors("for x in [1] { x = 2; } 0");
    assert!(errs.iter().any(|(m, _)| m == "cannot assign to immutable variable `x`"), "{errs:?}");
}

#[test]
fn a_compound_assignment_needs_a_mutable_target() {
    let errs = errors("let x = 1; x += 1; x");
    assert_eq!(errs, vec![("cannot assign to immutable variable `x`".to_string(), "x += 1;".to_string())]);
}

#[test]
fn a_compound_assignment_needs_a_bound_target() {
    let errs = errors("y += 1; 0");
    assert_eq!(errs, vec![("unbound variable `y`".to_string(), "y += 1;".to_string())]);
}

/// The operand rule is `+`'s: a `Bool` target is refused once, at the target.
#[test]
fn a_compound_assignment_takes_numbers() {
    let errs = errors("let mut b = true; b += 1; 0");
    assert_eq!(errs, vec![("expected `Int`, found `Bool`".to_string(), "b".to_string())]);
}

/// The list is unified with `List<t>` before the body is checked, so `p.0` meets a known tuple.
#[test]
fn a_tuple_element_projects_in_the_body() {
    assert!(errors_or_none("let mut s = 0; for p in [(1, 2)] { s += p.0; } s").is_empty());
}

/// The list reads the outer binding the loop variable shadows; the variable is the body's alone.
#[test]
fn the_list_resolves_outside_the_loop_and_the_variable_does_not_leak() {
    assert_eq!(nat("let x = 5; let mut s = 0; for x in [x, x] { s += x; } s + x"), 15);
}

fn errors_or_none(src: &str) -> Vec<(String, String)> {
    analyze(src)
        .diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.message, src[d.span.start..d.span.end].to_string()))
        .collect()
}

// --- Lints ---

/// A variable only ever `+=`-ed is never read, as rustc says of the same program.
#[test]
fn a_variable_only_compound_assigned_is_unused() {
    let ds = diagnostics("let mut c = 0; for _ in [1] { c += 1; }");
    assert_eq!(ds, vec![("unused variable: `c`".to_string(), "let mut c = 0;".to_string())]);
}

#[test]
fn a_compound_assigned_variable_read_later_has_no_diagnostic() {
    assert_eq!(diagnostics("let mut c = 0; c += 1; c"), vec![]);
}

#[test]
fn an_unused_list_loop_variable_warns() {
    assert_eq!(diagnostics("for x in [1] { } 0"), vec![("unused variable: `x`".to_string(), "x".to_string())]);
}

#[test]
fn plus_assign_and_times_assign_saturate() {
    runs_like("let mut x: Nat = 18446744073709551615; x += 1; x", "let max: Nat = 18446744073709551615; max");
    runs_like("let mut x: Nat = 9223372036854775808; x *= 2; x", "let max: Nat = 18446744073709551615; max");
}

#[test]
fn a_list_loop_variable_named_like_its_list_leaves_the_outer_binding_read() {
    assert_eq!(diagnostics("let xs = [1]; for xs in xs { xs; } 0"), vec![]);
}
