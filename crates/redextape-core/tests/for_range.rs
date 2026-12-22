//! `for i in a..b { body }`, through the public entry points: what each program runs to, what the
//! typechecker and the lints say about it, which binding each name resolves to, and what parse
//! recovery keeps of a broken one.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::nav::DefKind;
use redextape_core::value::Value;
use redextape_core::{Severity, analyze, binder::nav_rxt, run};

/// `src` run by the reference interpreter, as a number.
fn nat(src: &str) -> i64 {
    match run(src) {
        Ok(Value::Int(n)) => n,
        other => panic!("{src} should run to a number: {other:?}"),
    }
}

/// The error messages `src` produces, which must be at least one.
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

/// The warnings `src` produces, each with the text it points at. Errors are refused.
fn warnings(src: &str) -> Vec<(String, String)> {
    let ds = analyze(src).diagnostics;
    assert!(ds.iter().all(|d| d.severity == Severity::Warning), "{src} should have no error: {ds:?}");
    ds.into_iter().map(|d| (d.message, src[d.span.start..d.span.end].to_string())).collect()
}

#[test]
fn a_loop_sums_its_range() {
    assert_eq!(nat("let mut s = 0; for i in 0..5 { s = s + i; } s"), 10);
}

#[test]
fn a_range_that_starts_at_or_past_its_end_runs_no_iterations() {
    assert_eq!(nat("let mut c = 0; for _ in 5..2 { c = c + 1; } c"), 0);
    assert_eq!(nat("let mut c = 0; for _ in 2..2 { c = c + 1; } c"), 0);
}

/// The end is read once, before the first test. A loop that re-read `n` on every test would chase
/// it upward and never stop: the reference would hit its step budget.
#[test]
fn the_body_cannot_move_the_end_of_the_range() {
    assert_eq!(nat("let mut n = 3; let mut c = 0; for _ in 0..n { n = n + 1; c = c + 1; } c * 10 + n"), 36);
}

/// The range sees the outer `i`; the body sees the loop's; after the loop the outer one is back,
/// unchanged. A loop variable bound once, outside the loop, would answer 30.
#[test]
fn the_loop_variable_shadows_an_outer_binding_in_the_body_only() {
    assert_eq!(nat("let i = 3; let mut s = 0; for i in 0..i { s = s + i; } s + i * 10"), 33);
}

#[test]
fn nested_loops_keep_counters_of_their_own() {
    assert_eq!(nat("let mut s = 0; for i in 0..3 { for j in 0..2 { s = s + i + j; } } s"), 9);
}

#[test]
fn a_closure_in_the_body_captures_that_iterations_variable() {
    assert_eq!(nat("let mut s = 0; for i in 0..3 { let f = |x| x + i; s = s + f(1); } s"), 6);
}

/// The test comes before the step, so a range ending at `u64::MAX` stops there rather than
/// stepping past it; the last iteration sees `u64::MAX - 1`.
#[test]
fn a_range_ending_at_the_largest_number_stops_there() {
    let max = u64::MAX;
    let src = format!(
        "let lo: Nat = {}; let hi: Nat = {max}; let mut last: Nat = 0; for i in lo..hi {{ last = i; }} last",
        max - 2
    );
    assert_eq!(run(&src).ok(), Some(Value::Nat(max - 1)));
}

#[test]
fn a_for_is_a_statement_with_no_value() {
    let errs = errors("let x = for i in 0..3 { }; 0");
    assert!(errs.iter().any(|(m, _)| m.contains("expected an expression")), "{errs:?}");
}

#[test]
fn the_loop_variable_is_immutable() {
    let errs = errors("for i in 0..3 { i = 1; } 0");
    assert!(errs.iter().any(|(m, _)| m == "cannot assign to immutable variable `i`"), "{errs:?}");
}

/// A bound that is not a number is reported at that bound, naming `Int` as the type expected.
#[test]
fn a_start_that_is_not_a_number_fails_at_the_start() {
    let errs = errors("for i in true..3 { } 0");
    assert_eq!(errs, vec![("expected `Int`, found `Bool`".to_string(), "true".to_string())]);
}

#[test]
fn an_end_that_is_not_a_number_fails_at_the_end() {
    let errs = errors("for i in 0..false { } 0");
    assert_eq!(errs, vec![("expected `Int`, found `Bool`".to_string(), "false".to_string())]);
}

/// Both bounds are read before the loop variable exists, so a bound naming the variable reads the
/// outer binding: here a `Bool`, which the end rejects. Checking the bounds with the variable
/// already in scope would read the loop's `Int` and accept a program the desugar runs on a `Bool`.
#[test]
fn a_bound_reads_the_outer_binding_the_loop_variable_shadows() {
    let errs = errors("let n = true; for n in 0..n { } 0");
    assert_eq!(errs, vec![("expected `Int`, found `Bool`".to_string(), "n".to_string())]);
}

/// The loop variable is a number from the start, not whatever its first use makes it: a body that
/// branches on it is a type error, not a program that branches on a number at run time.
#[test]
fn the_loop_variable_is_a_number_in_the_body() {
    let errs = errors("for i in 0..3 { if i { 0 } else { 1 }; } 0");
    assert_eq!(errs, vec![("type mismatch: expected `Bool`, found `{integer}`".to_string(), "i".to_string())]);
}

/// The loop variable is the body's alone: the outer Bool `i` is still a Bool after the loop.
#[test]
fn the_loop_variable_does_not_leak_past_the_loop() {
    let src = "let i = true; let mut s = 0; for i in 0..3 { s = s + i; } if i { s } else { 0 }";
    assert_eq!(nat(src), 3);
}

#[test]
fn an_unused_loop_variable_warns() {
    assert_eq!(warnings("for i in 0..3 { } 0"), vec![("unused variable: `i`".to_string(), "i".to_string())]);
}

#[test]
fn a_loop_variable_named_with_a_leading_underscore_does_not_warn() {
    assert_eq!(warnings("for _i in 0..3 { } 0"), vec![]);
}

/// A binding read only by a bound is used: the lints walk both bounds.
#[test]
fn a_name_read_only_by_the_start_is_used() {
    assert_eq!(warnings("let n = 0; for i in n..3 { i; } 0"), vec![]);
}

#[test]
fn a_name_read_only_by_the_end_is_used() {
    assert_eq!(warnings("let n = 3; for i in 0..n { i; } 0"), vec![]);
}

#[test]
fn a_mut_in_a_loop_body_that_is_never_assigned_warns() {
    let ws = warnings("let mut s = 0; for i in 0..3 { let mut k = 1; s = s + k + i; } s");
    assert_eq!(ws.len(), 1, "{ws:?}");
    assert!(ws[0].0.contains("`k` does not need to be mutable"), "{ws:?}");
}

/// `let i = 1; for i in 0..i { i; }`: the range's `i` is the `let`, the body's is the loop
/// variable, and the loop variable is a parameter-like definition the outline leaves out.
#[test]
fn the_range_resolves_outside_the_loop_and_the_body_inside_it() {
    let src = "let i = 1; for i in 0..i { i; } 0";
    let n = nav_rxt(src).expect("within the token cap");
    let at = |needle: &str| src.find(needle).unwrap();
    let let_i = n.at(at("i = 1")).unwrap().0;
    let var_i = n.at(at("i in")).unwrap().0;
    let range_i = n.at(at("i {")).unwrap().0;
    let body_i = n.at(at("i; }")).unwrap().0;
    assert_eq!(n.definition_of(range_i), Some(let_i), "the range's `i`");
    assert_eq!(n.definition_of(body_i), Some(var_i), "the body's `i`");
    assert_eq!(n.get(var_i).and_then(|o| o.def_kind()), Some(DefKind::Param));
}

/// The start, like the end, resolves outside the loop: its `i` is the `let`.
#[test]
fn the_start_resolves_outside_the_loop() {
    let src = "let i = 1; for i in i..3 { i; } 0";
    let n = nav_rxt(src).expect("within the token cap");
    let let_i = n.at(src.find("i = 1").unwrap()).unwrap().0;
    let start_i = n.at(src.find("i..").unwrap()).unwrap().0;
    assert_eq!(n.definition_of(start_i), Some(let_i));
}

/// A name after the loop resolves past the loop variable to the binding the loop shadowed.
#[test]
fn a_name_after_the_loop_resolves_to_the_binding_it_shadowed() {
    let src = "let i = 1; for i in 0..3 { i; } i";
    let n = nav_rxt(src).expect("within the token cap");
    let let_i = n.at(src.find("i = 1").unwrap()).unwrap().0;
    let after = n.at(src.rfind('i').unwrap()).unwrap().0;
    assert_eq!(n.definition_of(after), Some(let_i));
}

/// An unclosed body keeps what it holds, as a `while`'s does.
#[test]
fn an_unclosed_loop_body_still_binds_its_contents() {
    let src = "for i in 0..3 { let y = i;";
    let n = nav_rxt(src).expect("within the token cap");
    assert!(n.definitions().any(|o| o.name == "y"), "{n:?}");
}

/// A broken header costs one diagnostic and the statements after it still parse.
#[test]
fn a_broken_header_costs_one_diagnostic_and_the_rest_still_parses() {
    let src = "for i 0..3 { }\nlet z = 2;\nz";
    let (_, diags) = redextape_core::parser::parse(src);
    assert_eq!(diags.len(), 1, "{diags:?}");
    let n = nav_rxt(src).expect("within the token cap");
    assert!(n.definitions().any(|o| o.name == "z"), "{n:?}");
}

/// Outside a `for` header a range is the list it names, which the counting loop never builds.
#[test]
fn a_range_outside_a_for_header_is_a_list() {
    let (program, diags) = redextape_core::parser::parse("let r = 0..3; r");
    assert!(diags.is_empty(), "{diags:?}");
    let program = program.expect("parses");
    assert_eq!(
        redextape_core::typeck::result_type(&program).map(|t| redextape_core::ty::show(&t)),
        Ok("List<Int>".to_string())
    );
}
