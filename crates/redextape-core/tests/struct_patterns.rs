//! Struct patterns, and patterns in `let`, `for` and parameters, through the public entry points: what
//! each demo runs to, the refusals at the text they point at, the missing case a struct match reports,
//! the closure parameter list that a `|` must not read as an or-pattern, and the plain parameter that
//! rebinds a name an earlier pattern bound. `three_way_oracle.rs`'s `STRUCT_PATTERN_DEMOS` run the same
//! programs on every leg.
//!
//! One property to a `#[test]`: a sabotage stops at its first failed assertion, so a property that
//! shared a test with an earlier one could break unseen behind it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::parser::parse;
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{Severity, analyze, run};

const POINT: &str = "struct Point { x: Nat, y: Nat } ";
const FLAGS: &str = "struct Flags { a: Bool, b: Bool } ";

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

fn refused(message: &str, at: &str) -> (String, String) {
    (message.to_string(), at.to_string())
}

// ---- The demos ----------------------------------------------------------------------------------------

#[test]
fn a_match_reads_a_literal_field_then_binds_both() {
    let src = format!(
        "{POINT}let p = Point {{ x: 3, y: 4 }}; match p {{ Point {{ x: 0, y }} => y, Point {{ x, y }} => x * 10 + y }}"
    );
    assert_eq!(value(&src), "34");
}

#[test]
fn a_let_binds_one_field_and_skips_the_rest() {
    assert_eq!(value(&format!("{POINT}let Point {{ y, .. }} = Point {{ x: 1, y: 9 }}; y")), "9");
}

/// A struct literal is not allowed bare as a scrutinee, as in Rust, so the empty one is parenthesized.
#[test]
fn an_empty_struct_matches_its_empty_pattern() {
    assert_eq!(value("struct Empty {} match (Empty {}) { Empty {} => 42 }"), "42");
}

#[test]
fn if_let_reads_a_variant_inside_a_generic_struct() {
    let src = "struct Box<T> { value: T } let b = Box { value: Option::Some(5) }; \
               if let Box { value: Option::Some(n) } = b { n + 1 } else { 0 }";
    assert_eq!(value(src), "6");
}

#[test]
fn while_let_renames_both_fields_of_a_generic_pair() {
    let src = "struct Pair<A, B> { left: A, right: B } let mut p = Pair { left: 3, right: 0 }; \
               while let Pair { left: n, right: acc } = p { if n == 0 { break; } p = Pair { left: n - 1, right: acc + n }; } p.right";
    assert_eq!(value(src), "6");
}

#[test]
fn a_for_loop_destructures_each_struct() {
    let src = format!(
        "{POINT}let mut s = 0; for Point {{ x, y }} in [Point {{ x: 1, y: 2 }}, Point {{ x: 3, y: 4 }}] {{ s += x * y; }} s"
    );
    assert_eq!(value(&src), "14");
}

#[test]
fn a_for_loop_destructures_each_tuple_of_a_zip() {
    assert_eq!(value("let mut s = 0; for (a, b) in [1, 2, 3].zip([10, 20, 30]) { s += a * b; } s"), "140");
}

#[test]
fn a_fn_parameter_is_a_struct_pattern() {
    let src =
        format!("{POINT}fn norm2(Point {{ x, y }}: Point) -> Nat {{ x * x + y * y }} norm2(Point {{ x: 3, y: 4 }})");
    assert_eq!(value(&src), "25");
}

/// The plain `a` after the tuple rebinds the name, so the body reads 5, not the tuple's 1.
#[test]
fn a_later_plain_parameter_rebinds_a_name_an_earlier_pattern_bound() {
    assert_eq!(value("fn pick((a, b), a) { a + b } pick((1, 2), 5)"), "7");
}

#[test]
fn a_closure_parameter_is_a_struct_pattern() {
    let src = format!("{POINT}[Point {{ x: 1, y: 2 }}, Point {{ x: 3, y: 4 }}].map(|Point {{ x, y }}| x + y)");
    assert_eq!(value(&src), "[3, 7]");
}

#[test]
fn a_closure_parameter_is_a_tuple_pattern() {
    assert_eq!(value("[1, 2, 3].zip([4, 5, 6]).map(|(a, b)| a + b)"), "[5, 7, 9]");
}

#[test]
fn an_alternative_binds_one_name_at_either_field() {
    let src = format!(
        "{POINT}let p = Point {{ x: 0, y: 5 }}; match p {{ Point {{ x: 0, y: v }} | Point {{ x: v, y: 0 }} => v, _ => 99 }}"
    );
    assert_eq!(value(&src), "5");
}

// ---- More shapes --------------------------------------------------------------------------------------

#[test]
fn struct_patterns_nest_in_structs_tuples_and_lists() {
    let src = "struct In { v: Nat } struct Out { i: In, w: Nat } \
               let xs = [(Out { i: In { v: 2 }, w: 3 }, 4)]; \
               match xs { [(Out { i: In { v }, w }, z)] => v * w + z, _ => 0 }";
    assert_eq!(value(src), "10");
}

#[test]
fn a_nested_struct_let_reads_the_inner_field() {
    let src = "struct In { v: Nat } struct Out { i: In, w: Nat } let Out { i: In { v }, .. } = Out { i: In { v: 6 }, w: 1 }; v";
    assert_eq!(value(src), "6");
}

#[test]
fn a_rest_alone_matches_any_struct_of_the_type() {
    assert_eq!(value(&format!("{POINT}match (Point {{ x: 1, y: 2 }}) {{ Point {{ .. }} => 1 }}")), "1");
}

#[test]
fn fields_in_any_order_read_their_own_slots() {
    assert_eq!(value(&format!("{POINT}let Point {{ y: b, x: a }} = Point {{ x: 1, y: 2 }}; a * 10 + b")), "12");
}

#[test]
fn a_trailing_comma_after_the_last_field_is_accepted() {
    assert_eq!(value(&format!("{POINT}let Point {{ x, y, }} = Point {{ x: 1, y: 2 }}; x + y")), "3");
}

#[test]
fn a_plain_parameter_stays_mutable() {
    assert_eq!(value("fn f((a, b), c) { c = c + a; c + b } f((1, 2), 10)"), "13");
}

#[test]
fn a_closure_parameter_list_mixes_a_pattern_and_a_typed_name() {
    assert_eq!(value("let f = |(a, b): (Nat, Nat), c: Nat| a + b + c; f((1, 2), 3)"), "6");
}

// ---- Refusals -----------------------------------------------------------------------------------------

#[test]
fn an_unknown_struct_is_refused_at_its_name() {
    assert_eq!(error("match 1 { Foo { x } => x, _ => 0 }"), refused("unknown type `Foo`", "Foo"));
}

#[test]
fn an_enum_is_not_a_struct_pattern() {
    let src = "enum Shape { Dot, Line(Nat) } fn f(s: Shape) -> Nat { match s { Shape { x } => x, _ => 0 } } 0";
    assert_eq!(error(src), refused("`Shape` is not a record type", "Shape"));
}

#[test]
fn an_unknown_field_is_refused_at_its_name() {
    let src = format!("{POINT}match (Point {{ x: 1, y: 2 }}) {{ Point {{ z, .. }} => z }}");
    assert_eq!(error(&src), refused("`Point` has no field `z`", "z"));
}

#[test]
fn a_field_given_twice_is_refused_at_its_second_name() {
    let src = format!("{POINT}match (Point {{ x: 1, y: 2 }}) {{ Point {{ x, x: a, y }} => a }}");
    let (message, at) = error(&src);
    assert_eq!((message.as_str(), at.as_str()), ("field `x` is given twice", "x"));
    let second = src.find("x: a").unwrap();
    assert_eq!(analyze(&src).diagnostics[0].span.start, second);
    // A name the second one shares with another field, before it or after, is the same mistake and no
    // second error.
    for fields in ["x, x, y", "x: a, y: b, x: b", "x: a, x: b, y: b"] {
        let src = format!("{POINT}match (Point {{ x: 1, y: 2 }}) {{ Point {{ {fields} }} => 0 }}");
        assert_eq!(error(&src), refused("field `x` is given twice", "x"), "{fields}");
    }
}

#[test]
fn a_missing_field_without_a_rest_is_refused_at_the_struct_name() {
    let src = format!("{POINT}match (Point {{ x: 1, y: 2 }}) {{ Point {{ x }} => x }}");
    assert_eq!(error(&src), refused("missing field `y` in `Point`", "Point"));
}

#[test]
fn a_rest_before_a_field_is_refused() {
    let src = format!("{POINT}match (Point {{ x: 1, y: 2 }}) {{ Point {{ .., x }} => x }}");
    assert_eq!(error(&src), refused("`..` must be the last item in a struct pattern", ","));
}

#[test]
fn a_comma_after_a_rest_is_refused() {
    let src = format!("{POINT}match (Point {{ x: 1, y: 2 }}) {{ Point {{ x, .., }} => x }}");
    assert_eq!(error(&src), refused("`..` must be the last item in a struct pattern", ","));
}

#[test]
fn a_name_bound_at_two_fields_is_refused() {
    let src = format!("{POINT}match (Point {{ x: 1, y: 2 }}) {{ Point {{ x: a, y: a }} => a }}");
    assert_eq!(error(&src), refused("the name `a` is bound more than once in this pattern", "a"));
}

#[test]
fn a_field_that_is_not_a_name_is_refused() {
    let src = format!("{POINT}match (Point {{ x: 1, y: 2 }}) {{ Point {{ 1 }} => 0, _ => 1 }}");
    assert_eq!(error(&src), refused("expected a field name", "1"));
}

#[test]
fn let_mut_cannot_destructure_a_struct() {
    let src = format!("{POINT}let mut Point {{ x, y }} = Point {{ x: 1, y: 2 }}; x + y");
    assert_eq!(error(&src), refused("`let mut` cannot destructure a struct", "Point"));
}

#[test]
fn a_refutable_let_pattern_is_refused_with_its_witness() {
    let src = format!("{POINT}let Point {{ x: 0, y }} = Point {{ x: 1, y: 2 }}; y");
    assert_eq!(
        error(&src),
        refused("refutable pattern in `let`: `Point { x: 1, y: _ }` is not covered", "Point { x: 0, y }")
    );
}

#[test]
fn a_refutable_for_pattern_is_refused_with_its_witness() {
    let src = format!("{POINT}let mut s = 0; for Point {{ x: 0, y }} in [Point {{ x: 0, y: 2 }}] {{ s += y; }} s");
    assert_eq!(
        error(&src),
        refused("refutable pattern in `for`: `Point { x: 1, y: _ }` is not covered", "Point { x: 0, y }")
    );
}

#[test]
fn a_refutable_parameter_pattern_is_refused_with_its_witness() {
    let src = format!("{POINT}fn f(Point {{ x: 0, y }}: Point) -> Nat {{ y }} f(Point {{ x: 0, y: 2 }})");
    assert_eq!(
        error(&src),
        refused("refutable pattern in parameter: `Point { x: 1, y: _ }` is not covered", "Point { x: 0, y }")
    );
}

#[test]
fn a_refutable_closure_parameter_pattern_is_refused_with_its_witness() {
    let src = format!("{POINT}[Point {{ x: 1, y: 2 }}].map(|Point {{ x: 1, y }}| y)");
    assert_eq!(
        error(&src),
        refused("refutable pattern in parameter: `Point { x: 0, y: _ }` is not covered", "Point { x: 1, y }")
    );
}

#[test]
fn a_pattern_bound_parameter_cannot_be_assigned() {
    assert_eq!(
        error("fn f((a, b)) { a = 3; a + b } f((1, 2))"),
        refused("cannot assign to immutable variable `a`", "a = 3;")
    );
}

#[test]
fn a_range_loop_binds_one_name() {
    assert_eq!(
        error("let mut s = 0; for (a, b) in 0..3 { s += a; } s"),
        refused("a range loop binds one name", "(a, b)")
    );
}

#[test]
fn a_literal_is_not_a_parameter() {
    assert_eq!(
        error("fn f(1) { 0 } f(1)"),
        refused("a parameter is a name, `_`, a tuple pattern or a struct pattern", "1")
    );
}

// ---- Exhaustiveness -----------------------------------------------------------------------------------

#[test]
fn a_struct_match_missing_a_case_names_it() {
    let src = format!("{FLAGS}fn f(f: Flags) -> Nat {{ match f {{ Flags {{ a: true, .. }} => 1 }} }} 0");
    assert_eq!(
        diagnostics(&src),
        vec![(Severity::Error, "non-exhaustive match: `Flags { a: false, b: _ }` is not covered".into(), "f".into())]
    );
}

/// Sabotage: `Ctor::Record`'s `signature()` returning `None` leaves the struct an open constructor, so
/// this match is falsely reported missing `_`.
#[test]
fn three_arms_cover_every_struct() {
    let src = format!(
        "{FLAGS}fn f(f: Flags) -> Nat {{ match f {{ Flags {{ a: true, .. }} => 1, Flags {{ a: false, b: true }} => 2, \
         Flags {{ a: false, b: false }} => 3 }} }} f(Flags {{ a: false, b: false }})"
    );
    assert_eq!(diagnostics(&src), Vec::new());
    assert_eq!(value(&src), "3");
}

#[test]
fn a_fourth_arm_after_full_cover_is_unreachable() {
    let src = format!(
        "{FLAGS}fn f(f: Flags) -> Nat {{ match f {{ Flags {{ a: true, .. }} => 1, Flags {{ a: false, b: true }} => 2, \
         Flags {{ a: false, b: false }} => 3, _ => 4 }} }} 0"
    );
    assert_eq!(diagnostics(&src), vec![(Severity::Warning, "unreachable pattern".into(), "_".into())]);
}

// ---- Parsing ------------------------------------------------------------------------------------------

/// Sabotage: reading a closure parameter with the full pattern parser takes the closing `|` as the start
/// of an or-pattern, and neither closure parses.
#[test]
fn a_closure_parameter_pattern_stops_at_the_closing_bar() {
    for src in [
        "let f = |(a, b)| a + b; f((1, 2))",
        &format!("{POINT}let f = |Point {{ x, y }}| x + y; f(Point {{ x: 1, y: 2 }})"),
    ] {
        assert_eq!(diagnostics(src), Vec::new(), "{src}");
        assert_eq!(value(src), "3", "{src}");
    }
}

/// A struct pattern chain costs nodes as a variant chain does, so one past the cap is refused, not
/// overflowed, on a small stack.
#[test]
fn a_struct_chain_past_the_node_cap_is_refused_on_a_small_stack() {
    let deep = |n: usize| {
        let pattern = format!("{}x{}", "W { v: ".repeat(n), " }".repeat(n));
        format!("struct W<T> {{ v: T }} fn f(t) {{ match t {{ {pattern} => x }} }} 0")
    };
    let worker = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || [deep(64), deep(400)].map(|src| diagnostics(&src)))
        .expect("spawn");
    let [shallow, far_over] = worker.join().expect("no stack overflow");
    assert_eq!(shallow, Vec::new());
    assert!(far_over.iter().any(|d| d.0 == Severity::Error), "{far_over:?}");
}

// ---- The node cap -------------------------------------------------------------------------------------

/// `struct S { f0: T, …, f{n-1}: T }`, then a value of it with every field `v`.
fn wide_struct(n: usize, ty: &str, v: &str) -> (String, String) {
    let decl: Vec<String> = (0..n).map(|k| format!("f{k}: {ty}")).collect();
    let value: Vec<String> = (0..n).map(|k| format!("f{k}: {v}")).collect();
    (format!("struct S {{ {} }} ", decl.join(", ")), format!("S {{ {} }}", value.join(", ")))
}

/// `S { f0: first, f1: rest(1), …, f{n-1}: rest(n-1) }`, with a final `..` when `rest_out`.
fn wide_pattern(n: usize, first: &str, rest: impl Fn(usize) -> String, rest_out: bool) -> String {
    let mut fields = vec![format!("f0: {first}")];
    fields.extend((1..n).map(|k| format!("f{k}: {}", rest(k))));
    if rest_out {
        fields.push("..".to_string());
    }
    format!("S {{ {} }}", fields.join(", "))
}

/// The same refutable pattern as a `let`, a parameter, a `for` head and a `match` arm, each over `value`.
fn in_every_position(decl: &str, value: &str, pattern: &str) -> [String; 4] {
    [
        format!("{decl}let s = {value}; let {pattern} = s; b0"),
        format!("{decl}fn f({pattern}: S) -> Nat {{ b0 }} f({value})"),
        format!("{decl}let mut t = 0; for {pattern} in [{value}] {{ t += b0; }} t"),
        format!("{decl}match ({value}) {{ {pattern} => b0 }}"),
    ]
}

/// The error messages `src` produces.
fn errors(src: &str) -> Vec<String> {
    diagnostics(src).into_iter().filter(|d| d.0 == Severity::Error).map(|d| d.1).collect()
}

/// 64 fields of `(Nat, Nat)`, each a pair of names but `f0`'s `(0, b0)`: a node for the struct, then for
/// each field its cell, its tuple and two parts, 257 in all. One past the cap, the pattern is refused as too
/// large wherever it stands, where a check that skipped it would let `f0: (5, 1)` run to 1.
#[test]
fn a_struct_pattern_one_past_the_node_cap_is_refused_in_every_position() {
    let (decl, value) = wide_struct(64, "(Nat, Nat)", "(5, 1)");
    let pattern = wide_pattern(64, "(0, b0)", |k| format!("(_a{k}, _b{k})"), false);
    for src in in_every_position(&decl, &value, &pattern) {
        assert_eq!(errors(&src), ["pattern too large to check"], "{src}");
    }
}

/// The same pattern over 63 fields is 253 nodes, under the cap, and its miss is named.
#[test]
fn a_struct_pattern_under_the_node_cap_is_checked_in_every_position() {
    let (decl, value) = wide_struct(63, "(Nat, Nat)", "(5, 1)");
    let pattern = wide_pattern(63, "(0, b0)", |k| format!("(_a{k}, _b{k})"), false);
    for (src, what) in in_every_position(&decl, &value, &pattern).iter().zip(["`let`", "parameter", "`for`", "match"]) {
        let errors = errors(src);
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        let want = if what == "match" {
            "non-exhaustive match: ".to_string()
        } else {
            format!("refutable pattern in {what}: ")
        };
        assert!(errors[0].starts_with(&want), "{src}: {errors:?}");
    }
}

/// A field a `..` leaves out is a `_` in its cell, two nodes. Over 64 fields of `((Nat, Nat), Nat)`, 31
/// written fields of six nodes and 33 left out make 253 and are checked; 32 written and 32 left out make 257
/// and are refused, though the written fields alone are 193.
#[test]
fn the_fields_a_rest_leaves_out_count_toward_the_node_cap() {
    let (decl, value) = wide_struct(64, "((Nat, Nat), Nat)", "((5, 1), 2)");
    let pattern = |n| wide_pattern(n, "((0, b0), _c0)", |k| format!("((_a{k}, _b{k}), _c{k})"), true);
    let [under, ..] = in_every_position(&decl, &value, &pattern(31));
    let errors_under = errors(&under);
    assert!(
        errors_under.len() == 1 && errors_under[0].starts_with("refutable pattern in `let`: "),
        "{under}: {errors_under:?}"
    );
    for src in in_every_position(&decl, &value, &pattern(32)) {
        assert_eq!(errors(&src), ["pattern too large to check"], "{src}");
    }
}

// ---- A lone `_` parameter -----------------------------------------------------------------------------

/// A lone `_` parameter names its value `_`, as a `for` head's `_` does, in a `fn` and in a closure.
#[test]
fn a_lone_underscore_parameter_names_its_value() {
    assert_eq!(value("fn f(_) { _ } f(3)"), "3");
    assert_eq!(value("[1, 2].map(|_| _)"), "[1, 2]");
}

/// Inside a parameter's pattern, `_` is a wildcard and binds nothing.
#[test]
fn an_underscore_inside_a_parameter_pattern_binds_nothing() {
    assert_eq!(error("fn f((_, b)) { _ + b } f((1, 2))"), refused("unbound variable `_`", "_"));
}

// ---- A later field decides ----------------------------------------------------------------------------

/// `P { y: 0, .. }` matches on its second field alone: `x` is 5 and `y` is 0. Sabotage: testing every
/// refutable field at slot 0 reads `x` for `y`, and the `_` arm answers 2. Every leg shares desugar, so
/// the oracle's legs agree on that 2 and only this value catches it.
#[test]
fn a_second_field_decides_a_match() {
    assert_eq!(value("struct P { x: Nat, y: Nat } match (P { x: 5, y: 0 }) { P { y: 0, .. } => 1, _ => 2 }"), "1");
}

/// The fourth field refuses the first arm and the third takes the second, which reads the first. Under
/// the same sabotage the first arm's test reads `a` and the second's too, and the `_` arm answers 0.
#[test]
fn a_fourth_and_a_third_field_decide_a_match() {
    let src = "struct S { a: Nat, b: Nat, c: Nat, d: Nat } let s = S { a: 1, b: 2, c: 3, d: 4 }; \
               match s { S { d: 9, .. } => 50, S { c: 3, a, .. } => a + 10, _ => 0 }";
    assert_eq!(value(src), "11");
}
