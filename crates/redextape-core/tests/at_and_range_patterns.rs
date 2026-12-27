//! `name @ pattern` and range patterns, through the public entry points: what each demo runs to, every
//! refusal at the text it points at, and what a match over ranges covers. `three_way_oracle.rs`'s
//! `AT_AND_RANGE_PATTERN_DEMOS` run the same programs on every leg.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use std::time::{Duration, Instant};

use redextape_core::language::{Currying, Language, Options};
use redextape_core::parser::{MAX_PARSE_DEPTH, parse};
use redextape_core::ty::show;
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{RunError, Severity, analyze, analyze_in, analyze_with, format, run};

const NEEDS_BOTH_ENDS: &str = "a range pattern needs both ends";
const NOT_ENDS: &str = "a range pattern's ends are two numbers or two characters";
const NOT_A_PARAMETER: &str = "a parameter is a name, `_`, a tuple pattern or a struct pattern";
const REST_ELSEWHERE: &str = "`..` stands for the rest of a list, in a list pattern only";
const NO_UNIT: &str = "a `let` cannot take `()` apart: write the call alone, as `f();`";
const NO_TYPE: &str = "a `let` takes a type only after a single name";
const NO_MUT: &str = "a name a pattern binds cannot be `mut`";
const NOT_A_PATTERN: &str = "`()` is not a pattern";

/// `src`'s value as the reference prints it.
fn value(src: &str) -> String {
    let v = run(src).unwrap_or_else(|e| panic!("{src} did not run: {e:?}"));
    let ty = result_type(&parse(src).0.unwrap()).unwrap();
    format_value_capped(&v, &ty, MAX_PRINT_NODES).unwrap()
}

/// Every diagnostic `src` produces, with the text it points at.
fn diagnostics(src: &str) -> Vec<(Severity, String, String)> {
    analyze(src)
        .diagnostics
        .into_iter()
        .map(|d| (d.severity, d.message, src[d.span.start..d.span.end].to_string()))
        .collect()
}

/// The one diagnostic `src` produces, an error, with the text it points at.
fn error(src: &str) -> (String, String) {
    let ds = diagnostics(src);
    assert_eq!(ds.len(), 1, "{src} should have exactly one diagnostic: {ds:?}");
    let (severity, message, at) = ds.into_iter().next().unwrap();
    assert_eq!(severity, Severity::Error, "{src}: {message}");
    (message, at)
}

/// The text of each arm of `src` reported unreachable, once nothing else is reported.
fn unreachable(src: &str) -> Vec<String> {
    diagnostics(src)
        .into_iter()
        .map(|(severity, message, at)| {
            assert_eq!((severity, message.as_str()), (Severity::Warning, "unreachable pattern"), "{src}");
            at
        })
        .collect()
}

fn refused(message: &str, at: &str) -> (String, String) {
    (message.to_string(), at.to_string())
}

fn uncovered(witness: &str, scrutinee: &str) -> (String, String) {
    refused(&format!("non-exhaustive match: `{witness}` is not covered"), scrutinee)
}

// ---- The demos ----------------------------------------------------------------------------------------

#[test]
fn a_name_binds_the_literal_it_matched() {
    assert_eq!(value("match 5 { n @ 5 => n, _ => 2 }"), "5");
}

#[test]
fn signed_ranges_pick_their_arms_at_both_ends() {
    let src = "fn d(x) { match x { 0..=9 => 1, 10..20 => 2, -5..=-1 => 3, _ => 4 } } \
               [d(0), d(9), d(10), d(19), d(20), d(-5), d(-6)]";
    assert_eq!(value(src), "[1, 1, 2, 2, 4, 3, 4]");
}

#[test]
fn a_name_binds_a_ranges_and_a_groups_number() {
    let src = "fn size(n: Nat) { match n { 0 => 0, small @ 1..=9 => small, big @ (10 | 20) => big + 1, _ => 60 } } \
               (size(0), size(7), size(20), size(50))";
    assert_eq!(value(src), "(0, 7, 21, 60)");
}

#[test]
fn ranges_cover_every_nat() {
    let src = "fn f(n: Nat) { match n { 10..=18446744073709551615 => 2, 0..=9 => 1 } } (f(3), f(12))";
    assert_eq!(value(src), "(1, 2)");
}

#[test]
fn ranges_cover_every_int() {
    let src = "fn sign(n) { match n { -9223372036854775808..=-1 => -1, 0 => 0, 1..=9223372036854775807 => 1 } } \
               (sign(-7), sign(0), sign(9))";
    assert_eq!(value(src), "(-1, 0, 1)");
}

#[test]
fn names_nest_in_a_list_beside_its_rest() {
    let src =
        "match [7, 3, 4] { whole @ [first @ 5..=9, rest @ ..] => (whole.len(), first, rest.sum()), _ => (0, 0, 0) }";
    assert_eq!(value(src), "(3, 7, 7)");
}

/// The closure's `|` closes its parameters: a `@` that ended only at the frame around it would read it as
/// an alternative's.
#[test]
fn a_let_a_parameter_and_a_for_name_a_tuple_they_take_apart() {
    let src = "let p @ (a, b) = (1, 2); let f = |q @ (c, d)| q.0 + c * d; let mut s = 0; \
               for e @ (i, j) in [(1, 2), (3, 4)] { s += i * j + e.0; } (p.1, a, b, f((3, 4)), s)";
    assert_eq!(value(src), "(2, 1, 2, 15, 18)");
}

#[test]
fn a_while_let_stops_at_a_number_past_its_range() {
    let src = "let mut xs = [1, 2, 30, 4]; let mut s = 0; while let [x @ 0..=9, r @ ..] = xs { s += x; xs = r; } s";
    assert_eq!(value(src), "3");
}

#[test]
fn character_ranges_compare_code_points() {
    let src = "fn kind(c) { match c { 'a'..='z' => 1, 'A'..='Z' | '_' => 2, '0'..='9' => 3, _ => 0 } } \
               (kind('q'), kind('_'), kind('7'), kind(' '))";
    assert_eq!(value(src), "(1, 2, 3, 0)");
}

#[test]
fn a_faulting_scrutinee_faults_before_its_range_is_tried() {
    let got = run("match 1 / 0 { 0..=9 => 1, _ => 2 }");
    assert!(matches!(&got, Err(RunError::Runtime(e)) if e.message == "division by zero"), "{got:?}");
}

/// Each value at and beside an end, on `Nat`, `Int` and `Char`, inclusive and not.
#[test]
fn every_end_is_inside_or_outside_as_written() {
    let src = "fn n(x: Nat) { match x { 3..6 => 1, 6..=6 => 2, _ => 0 } } \
               fn i(x: Int) { match x { -3..0 => 1, 0..=2 => 2, _ => 0 } } \
               fn c(x) { match x { 'b'..'d' => 1, 'd'..='e' => 2, _ => 0 } } \
               ([n(2), n(3), n(5), n(6), n(7)], [i(-4), i(-3), i(-1), i(0), i(2), i(3)], \
               [c('a'), c('b'), c('c'), c('d'), c('e'), c('f')])";
    assert_eq!(value(src), "([0, 1, 1, 2, 0], [0, 1, 1, 2, 2, 0], [0, 1, 1, 2, 2, 0])");
}

// ---- `name @ pattern` ---------------------------------------------------------------------------------

#[test]
fn a_name_stands_before_every_kind_of_pattern() {
    let src = "struct P { x: Int, y: Int } fn f(p) { match p { s @ P { x: x @ 5, .. } => x * 10 + s.y, _ => 0 } } \
               fn g(o) { if let whole @ Option::Some(n @ m) = o { n + m + whole.unwrap_or(9) } else { 0 } } \
               (f(P { x: 5, y: 6 }), g(Option::Some(3)), match \"ab\" { t @ \"ab\" => t, _ => \"\" }, \
               match true { b @ true => b, c @ _ => !c })";
    assert_eq!(value(src), "(56, 9, \"ab\", true)");
}

#[test]
fn an_at_binds_tighter_than_a_bar() {
    let message = "the name `n` is not bound in every alternative of this pattern";
    assert_eq!(error("match 1 { n @ 1 | 2 => 3, _ => 4 }"), refused(message, "2"));
}

#[test]
fn a_rest_named_outside_a_list_keeps_the_rests_message() {
    for src in [
        "match 1 { a @ .. => 1 }",
        "match (1, 2) { (a @ .., _) => 1 }",
        "match 1 { (..) => 1 }",
        "match 1 { 1 | .. => 1 }",
        // A list around the bracket that holds the `..` is not a list the `..` could end.
        "match [(1, 2)] { [(1, ..)] => 1 }",
        "match [(1, 2)] { [(.., 1)] => 1 }",
        "match [(1, 2)] { [((..), 1)] => 1 }",
        "match [(1, 2)] { [(1 | .., 2)] => 1 }",
        "match [(1, 2)] { [(.. | 1, 2)] => 1 }",
        "match [(1, 2)] { [((..) | 1, 2)] => 1 }",
        "match [(1, 2)] { [((.. | 1), 2)] => 1 }",
        "match [(1, 2)] { [(.. | (3, 4), 2)] => 1 }",
        "match [Option::Some(1)] { [Option::Some(..)] => 1 }",
        "let (a, ..) = if true { (1, 2) } else { (3, 4) }; a",
    ] {
        assert_eq!(error(src), refused(REST_ELSEWHERE, ".."), "{src}");
    }
}

/// A `..` in a list, but not as its whole last item, says what is wrong with it there.
#[test]
fn a_rest_misplaced_in_a_list_says_what_is_wrong() {
    const ONE_NAME: &str = "the rest of a list takes one name, as `rest @ ..`";
    const NO_GROUP: &str = "the rest of a list takes no parentheses";
    const NO_CHOICE: &str = "the rest of a list cannot be one of several alternatives";
    for (list, message) in [
        ("[a @ b @ ..]", ONE_NAME),
        ("[1, a @ _ @ b @ ..]", ONE_NAME),
        ("[[a @ b @ ..]]", ONE_NAME),
        ("[(..)]", NO_GROUP),
        ("[(..), 1]", NO_GROUP),
        ("[a @ (..)]", NO_GROUP),
        ("[1, ((a @ ..))]", NO_GROUP),
        ("[1 | ..]", NO_CHOICE),
        ("[1 | a @ ..]", NO_CHOICE),
        ("[(1 | ..)]", NO_CHOICE),
        ("[.. | 1]", NO_CHOICE),
        ("[1, a @ .. | 2]", NO_CHOICE),
        ("[(.. | 1)]", NO_CHOICE),
        ("[((..) | 1)]", NO_CHOICE),
        ("[(.. | (1, 2))]", NO_CHOICE),
        ("[1 | (..)]", NO_CHOICE),
        ("[1 | ((..))]", NO_CHOICE),
        ("[(..) | 1]", NO_CHOICE),
        ("[a @ (..) | 1]", NO_CHOICE),
    ] {
        let src = format!("match x {{ {list} => 1, _ => 0 }}");
        assert_eq!(error(&src), refused(message, ".."), "{src}");
    }
    // A group the pattern ends without closing is no tuple yet, whatever `,` comes after the pattern.
    for src in [
        "let ([(.. | 1], b) = 1; b",
        "let [(.. | 1; |a, b| a",
        "match x { [(.. | 1 => 1, _ => 0 }",
        "(match x { [(.. | 1 }, 2)",
    ] {
        assert_eq!(error(src), refused(NO_CHOICE, ".."), "{src}");
    }
}

#[test]
fn a_name_repeated_under_its_at_is_refused_at_the_second() {
    let src = "match (1, 1) { n @ (n, 1) => 1, _ => 0 }";
    let d = &analyze(src).diagnostics;
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].message, "the name `n` is bound more than once in this pattern");
    assert_eq!(d[0].span.start, src.find("(n, 1)").unwrap() + 1);
}

#[test]
fn a_refutable_pattern_under_an_at_is_refused_in_a_let() {
    let message = "refutable pattern in `let`: `(1, _)` is not covered";
    assert_eq!(error("let n @ (0, b) = (0, 1); n.0 + b"), refused(message, "0, b"));
}

/// A `let` takes after a `name @` what it takes without one: a pattern every value fits, and no type.
#[test]
fn a_let_takes_no_more_under_an_at_than_without_one() {
    for (pattern, value, miss) in [
        ("W::V(_x)", "W::V(1)", None),
        ("[..]", "[1]", None),
        ("-9223372036854775808..=9223372036854775807", "5", None),
        ("0..=9", "3", Some("10")),
        ("(1 | 2)", "1", Some("0")),
        ("true", "true", Some("false")),
    ] {
        for name in ["", "_n @ ", "_m @ _n @ "] {
            let src = |ty: &str| format!("enum W {{ V(Int) }} let {name}{pattern}{ty} = {value}; 3");
            assert_eq!(error(&src(": Int")), refused(NO_TYPE, "Int"), "{}", src(": Int"));
            let Some(miss) = miss else {
                assert_eq!(diagnostics(&src("")), [], "{}", src(""));
                continue;
            };
            let at =
                if name.is_empty() { pattern.trim_matches(['(', ')']).to_string() } else { format!("{name}{pattern}") };
            let message = format!("refutable pattern in `let`: `{miss}` is not covered");
            assert_eq!(error(&src("")), refused(&message, &at), "{}", src(""));
        }
    }
    let src = "struct P { x: Int } let a @ b = 1; let c @ _ = 2; let d @ (e, _) = (3, 4); let g @ P { x } = P { x: 5 }; \
               a + b + c + d.1 + e + g.x + x";
    assert_eq!(value(src), "21");
}

#[test]
fn a_refutable_pattern_under_an_at_is_refused_in_a_for() {
    let src = "let mut s = 0; for n @ 5 in [5] { s += n; } s";
    assert_eq!(error(src), refused("refutable pattern in `for`: `0` is not covered", "n @ 5"));
}

#[test]
fn a_parameter_under_an_at_is_a_name_a_blank_a_tuple_or_a_struct() {
    let src = "struct P { x: Int } fn f(a @ b, c @ _, d @ (e, _), g @ P { x }) { a + b + c + d.1 + e + g.x + x } \
               f(1, 2, (3, 4), P { x: 5 })";
    assert_eq!(value(src), "21");
    for pattern in ["n @ 5", "n @ 0..=9", "n @ [a]", "m @ n @ true"] {
        let src = format!("fn f({pattern}) {{ 1 }} 0");
        assert_eq!(error(&src), refused(NOT_A_PARAMETER, pattern), "{src}");
    }
}

/// As `let (a, b) = 5;` reports.
#[test]
fn a_named_tuples_wrong_value_is_reported_at_the_value() {
    let bare = error("let (a, b) = 5; a + b");
    assert_eq!(bare.1, "5");
    assert_eq!(error("let n @ (a, b) = 5; n.0 + a + b"), bare);
    assert_eq!(error("let m @ n @ (a, b) = 5; m.0 + n.0 + a + b"), bare);
}

#[test]
fn a_blank_before_an_at_is_refused() {
    let message = "`_` binds nothing: write the pattern without `_ @`";
    for src in [
        "let _ @ a: Int = 1; a",
        "match 5 { _ @ 5 => 1, _ => 2 }",
        "let _ @ (a, b) = (1, 2); a + b",
        "fn f(_ @ (a, b)) { a + b } 0",
    ] {
        assert_eq!(error(src), refused(message, "_ @"), "{src}");
    }
}

/// Before a list's rest a `_ @` is refused as before any pattern, once however many there are.
#[test]
fn a_blank_before_a_rest_is_refused() {
    for (list, write, at) in [
        ("[a, _ @ ..]", "..", "_ @"),
        ("[_ @ _ @ ..]", "..", "_ @"),
        ("[n @ _ @ ..]", "n @ ..", "_ @"),
        ("[_ @ n @ ..]", "n @ ..", "_ @"),
    ] {
        let src = format!("match x {{ {list} => 1, _ => 0 }}");
        assert_eq!(error(&src), refused(&format!("`_` binds nothing: write `{write}`"), at), "{src}");
    }
}

#[test]
fn let_mut_cannot_name_a_pattern() {
    assert_eq!(error("let mut n @ (a, b) = (1, 2); a"), refused("`let mut` cannot bind with `@`", "n"));
}

#[test]
fn a_field_shorthand_takes_no_at() {
    let src = "struct P { x: Int } match (P { x: 5 }) { P { x @ 5 } => 1, _ => 2 }";
    assert_eq!(error(src), refused("expected `,` or `}`", "@"));
}

#[test]
fn a_range_loop_still_binds_one_name() {
    let src = "let mut s = 0; for n @ m in 0..3 { s += n + m; } s";
    assert_eq!(error(src), refused("a range loop binds one name", "n @ m"));
    // A written `_` is no refused number, and the loop ends at its own brace.
    let src = "for n @ _ in 0..3 { n; } let a = if true { 1 } else { 2 }; a";
    assert_eq!(error(src), refused("a range loop binds one name", "n @ _"));
}

/// A `fn` and a closure refuse a name two of their parameters bind, at each one after the first, whatever
/// pattern it stands in.
#[test]
fn a_name_bound_twice_in_a_parameter_list_is_refused() {
    for (params, repeated) in [
        ("a, a", &[("a", 3)][..]),
        ("a, b, a, a", &[("a", 6), ("a", 9)]),
        ("n @ (a, b), n", &[("n", 12)]),
        ("(a, b), a", &[("a", 8)]),
        ("n @ (a, b), m @ (a, b)", &[("a", 17), ("b", 20)]),
        ("x, P { x }", &[("x", 7)]),
        ("x, (y, z @ (w, x))", &[("x", 15)]),
    ] {
        for (before, after) in [("struct P { x: Int } fn f(", ") { 1 } 0"), ("struct P { x: Int } |", "| 1")] {
            let src = format!("{before}{params}{after}");
            let ds = analyze(&src).diagnostics;
            let found: Vec<_> = ds
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .map(|d| (d.message.clone(), d.span.start - before.len(), d.span.end - d.span.start))
                .collect();
            let want: Vec<_> = repeated
                .iter()
                .map(|&(name, at)| (format!("the name `{name}` is bound more than once in this parameter list"), at, 1))
                .collect();
            assert_eq!(found, want, "{src}");
        }
    }
    // A name one pattern binds twice is that pattern's error, beside the list's.
    let messages: Vec<_> = diagnostics("fn f(a, (a, a)) { 1 } 0").into_iter().map(|d| d.1).collect();
    let twice = |place: &str| format!("the name `a` is bound more than once in this {place}");
    assert_eq!(messages, [twice("parameter list"), twice("pattern")]);
}

/// `_` binds nothing, a function inside another has a list of its own, and in rxML a later parameter hides an
/// earlier one, whichever way a function takes its arguments.
#[test]
fn a_parameter_name_may_stand_again_where_it_binds_nothing_twice() {
    assert_eq!(value("fn f(_, _, (_, a)) { a } f(1, 2, (3, 4))"), "4");
    assert_eq!(value("fn f(a) { |a| a } f(1)(2)"), "2");
    for currying in Currying::ALL {
        let ds = analyze_with(Language::Ml, Options { currying }, "let f a a = a let main = f 1 2").diagnostics;
        assert_eq!(ds, vec![], "{currying:?}");
    }
}

/// A number past every `Nat` is one error, over the number as written, wherever one can stand; what holds it
/// adds nothing, and the formatter has no other number to write.
#[test]
fn a_number_past_every_nat_is_one_error_wherever_it_stands() {
    const N: &str = "18446744073709551616";
    let message = format!("`{N}` is larger than the largest `Nat`, 18446744073709551615");
    for template in [
        "#",
        "-#",
        "let n: Nat = #; n",
        "[1].get(#)",
        "for i in 0..# { }",
        "match 5 { # => 1, _ => 2 }",
        "match 5 { -# => 1, _ => 2 }",
        "match 5 { 0..=# => 1, _ => 2 }",
        "match 5 { 9..# => 1, _ => 2 }",
        "match 5 { #..=0 => 1, _ => 2 }",
        "match 5 { -#..=0 => 1, _ => 2 }",
        "match 5 { n @ # => n, _ => 2 }",
        "match [5] { [#, ..] => 1, _ => 2 }",
        "let # = 1; 2",
        "let #: Int = 1; 2",
        "let -#: Int = 1; 2",
        "let n @ # = 1; n",
        "let n @ #: Int = 1; n",
        "fn f(#) { 1 } 0",
        "fn f(n @ #: Int) { 1 } 0",
        "for # in 0..3 { }",
        "for n @ # in 0..3 { }",
        "(1, 2).#",
        "(1, 2).#.0 + 1",
        "let mut t = (1, 2); t.# = 3; t",
    ] {
        let src = template.replace('#', N);
        assert_eq!(error(&src), refused(&message, N), "{src}");
        assert!(format(&src).is_err(), "{src} should not format");
    }
    // Two of them are two errors, and an empty range is not a third.
    let ds = diagnostics("match 1 { 18446744073709551616..18446744073709551616 => 1, _ => 2 }");
    assert_eq!(ds, vec![(Severity::Error, message.clone(), N.to_string()); 2]);
}

/// What rustc takes and redextape does not says so, over what is not taken.
#[test]
fn what_a_let_does_not_take_is_named() {
    for (src, message, at) in [
        ("let [a @ ..]: List<Int> = [1]; a", NO_TYPE, "List<Int>"),
        ("enum W { V(Int) } let W::V(x): W = W::V(1); x", NO_TYPE, "W"),
        ("let (true | false): Bool = true; 1", NO_TYPE, "Bool"),
        ("let (a, b): (Int, Int) = (1, 2); a + b", NO_TYPE, "(Int, Int)"),
        ("let n @ (a, b): (Int, Int) = (1, 2); n.0 + a + b", NO_TYPE, "(Int, Int)"),
        ("struct P { x: Int } let P { x }: P = P { x: 1 }; x", NO_TYPE, "P"),
        ("let n @ _: Int = 1; n", NO_TYPE, "Int"),
        ("let Option::Some(x): Option<Int> = Option::Some(1) else { panic(\"no\") }; x", NO_TYPE, "Option<Int>"),
        ("match 5 { mut n @ 5 => n, _ => 1 }", NO_MUT, "mut"),
        ("let (mut a, b) = (1, 2); a + b", NO_MUT, "mut"),
    ] {
        assert_eq!(error(src), refused(message, at), "{src}");
    }
}

/// A `let` reads on past what it refuses, so the braces of its value end no statement and add no error.
#[test]
fn a_refused_let_is_one_error_whatever_its_value() {
    for (pattern, message, at) in [
        ("[mut a]", NO_MUT, "mut"),
        ("[a]: Option<Int>", NO_TYPE, "Option<Int>"),
        ("mut [a]", "a pattern takes no `mut`: `let mut` binds a name alone", "["),
        ("n @ W::V(mut x)", NO_MUT, "mut"),
        ("()", NO_UNIT, "()"),
        ("n @ ()", NO_UNIT, "()"),
        ("((), a)", NOT_A_PATTERN, "()"),
        ("(mut a, b)", NO_MUT, "mut"),
        ("n @ P { mut x }", NO_MUT, "mut"),
        ("P { x: mut a }", NO_MUT, "mut"),
        ("mut (a, b)", "`let mut` cannot destructure a tuple", "("),
        ("n @ 0..", NEEDS_BOTH_ENDS, "0.."),
        ("n @ ..=9", NEEDS_BOTH_ENDS, "..="),
        ("n @ 0..='a'", NOT_ENDS, "0..='a'"),
        ("1 | 2", "a `let` takes alternatives only in parentheses, as `let (A | B) = …`", "|"),
        ("(mut, a)", NO_MUT, "mut"),
        ("(..)", REST_ELSEWHERE, ".."),
        ("mut (a)", "a pattern takes no `mut`: `let mut` binds a name alone", "("),
        ("..", REST_ELSEWHERE, ".."),
        ("..5", NEEDS_BOTH_ENDS, ".."),
        ("..=5", NEEDS_BOTH_ENDS, "..="),
    ] {
        for value in ["if true { 1 } else { 2 }", "match 1 { _ => 2 }", "{ 1 }", "P { x: 1 }"] {
            let src = format!("enum W {{ V(Int) }} struct P {{ x: Int }} let {pattern} = {value}; 3");
            assert_eq!(error(&src), refused(message, at), "{src}");
        }
    }
}

/// What it reads past is its own statement, so a later one's errors are told too.
#[test]
fn a_refused_let_reads_no_further_than_its_statement() {
    let messages = |src| diagnostics(src).into_iter().map(|d| d.1).collect::<Vec<_>>();
    let src = "let (mut a = 1; let 0.. = 2; (b)) = 3; 0";
    assert_eq!(messages(src), [NO_MUT, NEEDS_BOTH_ENDS, "expected end of input"]);
    let src = "let (mut a, b) fn f() { 1 } let 0.. = 2; 0";
    assert_eq!(messages(src), [NO_MUT, NEEDS_BOTH_ENDS]);
    // A struct pattern's `}` once read past is not looked for again where a later pattern is missing.
    let src = "let P { mut x } = 1; if let = 5 { 1 } else { 2 } let 0.. = 2; 0";
    assert_eq!(messages(src), [NO_MUT, "expected a pattern", NEEDS_BOTH_ENDS]);
}

/// The `else` of a refused `let` is read as any other: it adds no error, and one inside it is told.
#[test]
fn a_refused_let_reads_its_else() {
    for (pattern, message, at) in [
        ("(mut a, b)", NO_MUT, "mut"),
        ("Option::Some(mut a)", NO_MUT, "mut"),
        ("()", NO_UNIT, "()"),
        ("n @ 0..", NEEDS_BOTH_ENDS, "0.."),
        ("n @ [..]: Int", NO_TYPE, "Int"),
        ("9..=0", "the range `9..=0` is empty", "9..=0"),
    ] {
        let src = format!("let {pattern} = 1 else {{ panic(\"no\") }}; 3");
        assert_eq!(error(&src), refused(message, at), "{src}");
    }
    let src = "let (mut a, b) = 1 else { let 0.. = 2; panic(\"no\") }; 3";
    let messages: Vec<_> = diagnostics(src).into_iter().map(|d| d.1).collect();
    assert_eq!(messages, [NO_MUT, NEEDS_BOTH_ENDS]);
}

/// A parameter, a loop and the head of an `if let` or `while let` read on past a refused pattern too, whatever
/// braces it holds.
#[test]
fn a_refused_pattern_is_one_error_before_a_brace() {
    for src in [
        "let f = |(mut a, P { x })| { a + x }; 3",
        "fn f((mut a, P { x }), b: Int) { a + x + b } 3",
        "for (mut a, P { x }) in [(1, P { x: 1 })] { a + x; } 3",
        "let v = if let (mut a, P { x }) = (1, P { x: 1 }) { a + x } else { 2 }; v",
        "while let (mut a, P { x }) = (1, P { x: 1 }) { break; } 3",
    ] {
        assert_eq!(error(&format!("struct P {{ x: Int }} {src}")), refused(NO_MUT, "mut"), "{src}");
    }
    // A list of parameters is read on to its next one.
    let messages: Vec<_> = diagnostics("fn f(mut (a, b), 5) { a + b } 0").into_iter().map(|d| d.1).collect();
    assert_eq!(messages, [NO_MUT, NOT_A_PARAMETER]);
    // Where nothing that may follow a pattern does, it goes on past the `}` of the struct pattern it stopped in.
    assert_eq!(error("let P { mut x; y } = 1; 0"), refused(NO_MUT, "mut"));
    // With no pattern to stand in for, it stops there.
    assert_eq!(error("if let = = 5 { 1 } else { 2 }"), refused("expected a pattern", "="));
}

/// The search for the end of a refused pattern reads no part of the file again for the next one, whichever kind of
/// bracket closes the one it left open. An editor parses the file on every change, so it would stall. The bound is
/// twenty times what as many patterns that are not refused take, so that a slow or busy machine is slow at both.
#[test]
fn refused_patterns_with_the_wrong_bracket_cost_what_others_do() {
    const PATTERNS: usize = 6_000;
    let timed = |src: &str| {
        let (mut fastest, mut errors) = (Duration::MAX, 0);
        for _ in 0..3 {
            let start = Instant::now();
            let (_, ds) = parse(src);
            fastest = fastest.min(start.elapsed());
            errors = ds.len();
        }
        (fastest, errors)
    };
    let closed_by_another: &[&str] = &["P { )", "P { ]", "( ]", "( }", "[ )", "[ }"];
    // Two brackets and one end, so that at every pattern one more is left open to the end of the file.
    let left_open: &[&str] = &["(( }", "[[ }", "P { [ }", "[(..{}"];
    // Last in each row is the text that sets the bound, and it has to parse whole. `|P { x } ` repeated would not: the
    // parser stops at its third `|`, and reads none of the patterns after.
    for (before, each, after, patterns, accepted) in [
        ("fn f(", "PATTERN, ", "a) { 1 } 0", closed_by_another, "P { x }, "),
        ("let g = |", "PATTERN, ", "a| 1; 0", closed_by_another, "P { x }, "),
        ("", "let PATTERN = 1; ", "0", closed_by_another, "let P { x } = 1; "),
        ("", "for PATTERN in [1] { 2; } ", "0", closed_by_another, "for P { x } in [1] { 2; } "),
        ("", "if let PATTERN = 1 { 2 }; ", "0", closed_by_another, "if let P { x } = 1 { 2 }; "),
        ("", "while let PATTERN = 1 { 2; } ", "0", closed_by_another, "while let P { x } = 1 { 2; } "),
        ("", "|PATTERN ", "0", left_open, "|P { x }| 1; "),
    ] {
        let src = |each: &str| format!("{before}{}{after}", each.repeat(PATTERNS));
        let (taken, errors) = timed(&src(accepted));
        assert_eq!(errors, 0, "`{accepted}` should parse, so that every pattern in it is read");
        for pattern in patterns {
            let (refused, errors) = timed(&src(&each.replace("PATTERN", pattern)));
            assert!(errors > 100, "`{each}` with `{pattern}`: only {errors} errors, so not every pattern was refused");
            assert!(refused < taken * 20, "`{each}` with `{pattern}`: {refused:?}, and {taken:?} for `{accepted}`");
        }
    }
}

/// A `mut` where a name is bound says that none can stand there, and not that the name is missing.
#[test]
fn a_mut_before_a_bound_name_is_named() {
    const ON_A_PARAMETER: &str = "a parameter takes no `mut`: a name there can be changed without it";
    for (src, message) in [
        ("fn f(mut a: Int) { a } f(1)", ON_A_PARAMETER),
        ("fn f(mut a, b) { a } f(1, 2)", ON_A_PARAMETER),
        ("[1].map(|mut a| a)", ON_A_PARAMETER),
        ("let g = |mut a| a + 1; g(1)", ON_A_PARAMETER),
        ("let g = |mut a: Option<Int>| a; 0", ON_A_PARAMETER),
        ("let g = |mut a||b| a + b; g(1)(2)", ON_A_PARAMETER),
        ("fn f(mut a = 1) { a } f(1)", ON_A_PARAMETER),
        ("fn f(mut a b) { a } f(1)", ON_A_PARAMETER),
        ("fn f(mut a", ON_A_PARAMETER),
        ("fn f(b, mut (a, c)) { a } 0", NO_MUT),
        ("fn f(mut n @ a) { a } 0", NO_MUT),
        ("struct P { x: Int } fn f(mut P { x }) { x } 0", NO_MUT),
        ("let g = |mut (a, c)| a; 0", NO_MUT),
        ("enum W { V(Int) } fn f(mut W::V(a)) { a } 0", NO_MUT),
        ("fn f(mut V(a)) { a } 0", NO_MUT),
        ("fn f(mut) { 1 } 0", NO_MUT),
        ("for mut i in [1] { }", NO_MUT),
        ("for mut i in 0..3 { }", NO_MUT),
        ("for mut (a, b) in [(1, 2)] { }", NO_MUT),
        ("struct P { x: Int } for mut P { x } in [P { x: 1 }] { }", NO_MUT),
        ("match [1] { [1, mut rest @ ..] => rest, _ => [] }", NO_MUT),
        ("match [1] { [mut a, ..] => a, _ => 0 }", NO_MUT),
        ("match 1 { mut => 1 }", NO_MUT),
        ("struct P { x: Int } match (P { x: 1 }) { P { mut x } => x }", NO_MUT),
        ("struct P { x: Int, y: Int } fn f(p) { let P { x, mut y } = p; x + y } 0", NO_MUT),
        ("struct P { x: Int } fn f(P { mut x }) { x } 0", NO_MUT),
    ] {
        assert_eq!(error(src), refused(message, "mut"), "{src}");
    }
    // As the message says.
    assert_eq!(value("fn f(a) { a += 1; a } let g = |b| { b += 2; b }; (f(1), g(1))"), "(2, 3)");
}

/// `()` has no pattern of its own. Where the value matched is `()`, a `_` is refused too, so only a parameter and
/// a loop, where a `_` takes any value, say to write one.
#[test]
fn a_unit_pattern_says_what_to_write_where_that_is_taken() {
    for src in [
        "let ((), a) = (1, 2); a",
        "for ((), a) in [(1, 2)] { }",
        "fn f() { } match f() { () => 1 }",
        "fn f() { } match f() { n @ (()) => 1 }",
        "fn f() { } if let () = f() { 1 } else { 2 }",
        "fn f() { } while let () = f() { }",
        "match [1] { [1, ()] => 1, _ => 2 }",
        "match Option::Some(1) { Option::Some(()) => 1, _ => 2 }",
        "fn f(((), a)) { a } 0",
    ] {
        assert_eq!(error(src), refused(NOT_A_PATTERN, "()"), "{src}");
    }
    assert!(analyze("fn f() { } match f() { _ => 1 }").diagnostics.iter().any(|d| d.severity == Severity::Error));
    for (params, written) in
        [("()", "_"), ("a, ()", "a, _"), ("n @ ()", "n @ _"), ("(())", "(_)"), ("n @ (m @ ())", "n @ (m @ _)")]
    {
        for (before, after) in [("fn f(", ") { 1 } 0"), ("let f = |", "| 1; 0")] {
            let src = format!("{before}{params}{after}");
            assert_eq!(error(&src), refused("`()` is not a pattern: write `_` to match it", "()"), "{src}");
            assert_eq!(value(&format!("{before}{written}{after}")), "0");
        }
    }
    for list in ["[f()]", "0..3"] {
        let src = format!("fn f() {{ }} for () in {list} {{ }} 1");
        assert_eq!(error(&src), refused("`()` is not a pattern: write `_` to match it", "()"), "{src}");
        assert_eq!(value(&src.replace("for ()", "for _")), "1");
    }
    assert_eq!(value("fn f() { } [f()].map(|_| 1)"), "[1]");
}

/// A `let` takes no `()` as its value, so `let _ = f();` is not what to write there.
#[test]
fn a_let_of_a_unit_says_to_write_the_call_alone() {
    for pattern in ["()", "n @ ()", "(())", "m @ (n @ ())", "mut ()", "(): Int"] {
        assert_eq!(error(&format!("fn f() {{ }} let {pattern} = f(); 1")), refused(NO_UNIT, "()"), "{pattern}");
    }
    assert_eq!(error("fn f() { } let _ = f(); 1").1, "f()");
    assert_eq!(value("fn f() { } f(); 1"), "1");
}

/// A `name @` waits for its pattern: the `]` after one closes no list.
#[test]
fn a_name_before_a_lists_end_needs_its_pattern() {
    for list in ["[a @ ]", "[1, a @ ]", "[1, a @ b @ ]"] {
        let src = format!("match [1] {{ {list} => 1, _ => 0 }}");
        assert_eq!(error(&src), refused("expected a pattern", "]"), "{src}");
    }
}

/// A type alias stands for its type here too, its own name `type` can be the one before the `@`, and an alias
/// that was refused adds nothing to its error.
#[test]
fn names_and_ranges_read_types_through_an_alias() {
    let src =
        "type Digit = Nat; fn f(n: Digit) { match n { d @ 0..=9 => d, 10..=18446744073709551615 => 0 } } (f(7), f(70))";
    assert_eq!(value(src), "(7, 0)");
    let src = "type Pair = (Int, Int); fn f(p @ (a, b): Pair) -> Pair { (p.1, a + b) } f((1, 2))";
    assert_eq!(value(src), "(2, 3)");
    assert_eq!(value("let type @ (a, b) = (1, 2); match type { type @ (1..=3, _) => type.1 + a + b, _ => 0 }"), "5");
    let src = "type A = Foo; let n @ A { x } = 1; let f = |m @ (a, b): A| a; x";
    assert_eq!(error(src), refused("unknown type `Foo`", "Foo"));
}

/// An rxML `as` names a record pattern whole; the miss is spelled as rxML writes it.
#[test]
fn an_ml_record_pattern_under_an_as_names_what_it_misses() {
    let src = "type p = { x : int; y : int } let main = let ({ x = 0; y } as q) = { x = 0; y = 2 } in q.y + y";
    let ds = analyze_in(Language::Ml, src).diagnostics;
    let found: Vec<_> = ds.iter().map(|d| (d.message.as_str(), &src[d.span.start..d.span.end])).collect();
    assert_eq!(found, [("refutable pattern in `let`: `{ x = 1; y = _ }` is not covered", "({ x = 0; y } as q)")]);
}

// ---- Ranges -------------------------------------------------------------------------------------------

#[test]
fn a_range_with_one_end_needs_both() {
    for (src, at) in [
        ("match 1 { 0.. => 1, _ => 2 }", "0.."),
        ("match 1 { -3..= => 1, _ => 2 }", "-3..="),
        ("match 1 { ..9 => 1, _ => 2 }", ".."),
        ("match 1 { ..=9 => 1, _ => 2 }", "..="),
        ("match 1 { n @ ..=9 => 1, _ => 2 }", "..="),
        ("match 'a' { ..'z' => 1, _ => 2 }", ".."),
        ("match [1] { [..9] => 1, _ => 2 }", ".."),
        ("match [1] { [a, ..-1] => 1, _ => 2 }", ".."),
        ("match [1] { [n @ ..9] => 1, _ => 2 }", ".."),
        ("match [1] { [0..] => 1, _ => 2 }", "0.."),
        ("if let 0.. = 1 { 1 } else { 2 }", "0.."),
    ] {
        assert_eq!(error(src), refused(NEEDS_BOTH_ENDS, at), "{src}");
    }
}

#[test]
fn a_bare_rest_outside_a_list_keeps_its_message() {
    assert_eq!(error("match 1 { .. => 1 }"), refused(REST_ELSEWHERE, ".."));
}

#[test]
fn an_empty_range_is_refused_at_the_range() {
    for range in ["9..=0", "5..5", "0..-1", "-1..=-2", "'b'..='a'", "'a'..'a'"] {
        let src = format!("match x {{ {range} => 1, _ => 2 }}");
        assert_eq!(error(&src), refused(&format!("the range `{range}` is empty"), range), "{src}");
    }
}

/// Typeck reads no pattern of an arm nothing can reach, so the parser reports it.
#[test]
fn an_empty_range_is_refused_in_a_dead_arm() {
    assert_eq!(error("match 1 { _ => 1, 9..=0 => 2 }"), refused("the range `9..=0` is empty", "9..=0"));
}

#[test]
fn a_range_of_one_value_is_fine() {
    assert_eq!(value("[4, 5, 6].map(|n| match n { 5..=5 => 1, _ => 0 })"), "[0, 1, 0]");
}

#[test]
fn any_other_end_is_refused() {
    for (range, at) in [
        ("0..='a'", "0..='a'"),
        ("'a'..9", "'a'..9"),
        ("0..x", "0..x"),
        ("x..=9", "x..="),
        ("x..9", "x.."),
        ("true..=false", "true..="),
        ("\"a\"..\"b\"", "\"a\".."),
        ("0..=(1)", "0..=("),
        ("(0)..=1", "0)..="),
        ("Option::None..=1", "Option::None..="),
        ("0..1..2", "0..1.."),
    ] {
        let src = format!("match 1 {{ {range} => 1, _ => 2 }}");
        let (message, got) = error(&src);
        assert_eq!(message, NOT_ENDS, "{src}");
        // A group's span leaves its parentheses out, so `(0)` starts at the `0`.
        assert_eq!(got, at, "{src}");
    }
}

#[test]
fn an_unsuffixed_range_takes_the_scrutinees_type() {
    assert_eq!(value("fn f(n: Nat) { match n { 0..=9 => 1, _ => 2 } } (f(9), f(10))"), "(1, 2)");
    assert_eq!(value("fn f(n: Int) { match n { 0..=9 => 1, _ => 2 } } (f(9), f(-1))"), "(1, 2)");
}

/// With nothing else to fix it, an integer literal is an `Int`, a range's end as any other.
#[test]
fn an_unfixed_range_is_an_int() {
    let ty = result_type(&parse("|n| match n { 0..=9 => n, _ => n }").0.unwrap()).unwrap();
    assert_eq!(show(&ty), "(Int) -> Int");
}

#[test]
fn a_negative_end_makes_the_range_an_int() {
    let src = "fn f(n: Nat) { match n { -1..=9 => 1, _ => 2 } } 0";
    let (message, at) = error(src);
    assert!(message.contains("Int") && message.contains("Nat"), "{message}");
    assert_eq!(at, "-1");
}

#[test]
fn an_end_no_int_holds_is_refused_at_the_end() {
    let end = "9223372036854775808";
    let (message, at) = error(&format!("fn f(n: Int) {{ match n {{ 0..={end} => 1, _ => 2 }} }} 0"));
    assert_eq!(message, format!("integer literal `{end}` is out of range for `Int`"));
    assert_eq!(at, end);
}

#[test]
fn a_character_range_wants_a_character() {
    let ds = diagnostics("match 1 { 'a'..='z' => 1, _ => 2 }");
    assert_eq!(ds.iter().map(|d| d.2.as_str()).collect::<Vec<_>>(), ["'a'", "'z'"], "{ds:?}");
}

// ---- Coverage -----------------------------------------------------------------------------------------

#[test]
fn a_literal_inside_an_earlier_range_is_unreachable() {
    assert_eq!(unreachable("fn f(n) { match n { 0..=9 => 1, 5 => 2, _ => 3 } } f(1)"), ["5"]);
}

#[test]
fn a_range_two_earlier_arms_cover_between_them_is_unreachable() {
    let src = "fn f(n) { match n { 0..=4 => 1, 5..=9 => 2, 0..=9 => 3, _ => 4 } } f(1)";
    assert_eq!(unreachable(src), ["0..=9"]);
}

/// An unreachable arm is not lowered, so the match runs without it.
#[test]
fn a_match_with_a_dead_range_still_runs() {
    let src = "fn f(n) { match n { 0..=4 => 1, 5..=9 => 2, 0..=9 => 3, _ => 4 } } [f(4), f(5), f(10)]";
    let v = run(src).unwrap();
    assert_eq!(v, run("[1, 2, 4]").unwrap());
}

#[test]
fn a_miss_is_the_smallest_number_from_zero_up() {
    assert_eq!(error("match 3 { 0..=9 => 1 }"), uncovered("10", "3"));
    assert_eq!(error("match 3 { 0..5 => 1, 6..=9 => 2 }"), uncovered("5", "3"));
    assert_eq!(error("match 3 { 1..=9 => 1 }"), uncovered("0", "3"));
}

#[test]
fn once_zero_up_is_covered_the_miss_is_below_it() {
    let src = "match 3 { 0..=9223372036854775807 => 1, -5..0 => 2 }";
    assert_eq!(error(src), uncovered("-6", "3"));
}

#[test]
fn zero_up_to_the_largest_int_alone_misses_a_blank() {
    let src = "match 3 { 0..=9223372036854775807 => 1 }";
    assert_eq!(error(src), uncovered("_", "3"));
}

#[test]
fn a_nat_past_every_int_is_named() {
    let src =
        "fn f(n: Nat) { match n { 0..=9223372036854775807 => 1, 9223372036854775809..=18446744073709551615 => 2 } } 0";
    assert_eq!(error(src), uncovered("9223372036854775808", "n"));
}

/// `char(n)` makes a character of any number, so a match over every code point could fall off its end.
#[test]
fn ranges_never_cover_char() {
    assert_eq!(value("code(char(1114112))"), "1114112");
    let src = "match 'a' { '\\0'..='\\u{10FFFF}' => 1 }";
    assert_eq!(error(src), uncovered("_", "'a'"));
}

#[test]
fn a_guarded_range_covers_nothing() {
    let src = "fn f(n: Nat, b) { match n { 0..=18446744073709551615 if b => 1, 0..=9 => 2 } } 0";
    assert_eq!(error(src), uncovered("10", "n"));
}

// ---- Depth --------------------------------------------------------------------------------------------

/// `f`'s one arm of interest under `n` names.
fn at_chain(n: usize) -> String {
    let names: String = (0..n).map(|i| format!("_a{i} @ ")).collect();
    format!("fn f(x) {{ match x {{ {names}0..=9 => 1, _ => 2 }} }} f(3)")
}

/// `analyze`'s diagnostics for each of `srcs`, on a stack of `kib`.
fn diagnostics_on<const N: usize>(kib: usize, srcs: [String; N]) -> [Vec<(Severity, String, String)>; N] {
    std::thread::Builder::new()
        .stack_size(kib * 1024)
        .spawn(move || srcs.map(|src| diagnostics(&src)))
        .expect("spawn")
        .join()
        .expect("no stack overflow")
}

/// The node cap counts no `@`, and every reader of a pattern recurses into one, so the parser counts each
/// as a level: a chain past the depth limit is refused before any of them sees it.
#[test]
fn a_long_at_chain_is_refused_not_a_crash() {
    for past in diagnostics_on(512, [at_chain(MAX_PARSE_DEPTH as usize), at_chain(20_000)]) {
        assert_eq!(past.len(), 1, "{past:?}");
        assert_eq!(past[0].1, "pattern nested too deeply");
    }
}

/// One just inside the limit goes through the whole front end, lowering included.
#[test]
fn an_at_chain_inside_the_depth_limit_compiles() {
    let src = at_chain(MAX_PARSE_DEPTH as usize - 10);
    let [ds] = diagnostics_on(1024, [src.clone()]);
    assert_eq!(ds, Vec::new());
    assert_eq!(value(&src), "1");
}

// ---- rxML's `as` --------------------------------------------------------------------------------------

/// Both languages bind the whole value beside the parts, each in its own source order, so a repeated name
/// is reported at the later of the two.
#[test]
fn a_repeated_name_is_reported_in_each_languages_source_order() {
    let ml = "let main = match (1, 2) with (n, _) as n -> n";
    let ds = analyze_in(Language::Ml, ml).diagnostics;
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(ds[0].span.start, ml.find("as n").unwrap() + 3, "{ds:?}");
}

/// A `let` looks under an `@` for its tuple, so a wrong value is reported at the value. rxML's `as` keeps
/// reporting at the pattern.
#[test]
fn an_ml_let_under_an_as_reports_at_its_pattern() {
    let ml = "let main = let (a, b as p) = 5 in 1";
    let ds = analyze_in(Language::Ml, ml).diagnostics;
    let d = ds.iter().find(|d| d.severity == Severity::Error).expect("a mismatch");
    assert!(d.message.starts_with("type mismatch"), "{ds:?}");
    assert_eq!(ml[d.span.start..d.span.end].trim_start_matches('('), "a, b", "{ds:?}");
}
