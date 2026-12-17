//! rxC structs, enumerators and `switch`: the tree each lowers to, the Core an enumerator lowers to, and
//! each refused program's message and place. The demos' values on every leg are `three_way_oracle.rs`'s
//! `C_STRUCT_DEMOS`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::ast::{Block, Expr, MatchArm, Pattern, PatternKind, Program, Stmt};
use redextape_core::core::Core;
use redextape_core::desugar::desugar_mapped;
use redextape_core::language::{Language, ParseFor};
use redextape_core::value::Value;
use redextape_core::{analyze_in, run_in};

fn parse(src: &str) -> Program {
    let (prog, diags) = Language::C.parse(src, ParseFor::Run);
    assert_eq!(diags, Vec::new(), "{src}");
    prog.unwrap()
}

/// The arms of the first `switch` in the function `name`, found through the statements a `switch` can
/// stand in: a function body, a loop body and a block.
fn switch_arms<'a>(program: &'a Program, name: &str) -> &'a [MatchArm] {
    fn in_block(block: &Block) -> Option<&[MatchArm]> {
        block.stmts.iter().find_map(|s| match s {
            Stmt::Expr(Expr::Match { arms, .. }) => Some(arms.as_slice()),
            Stmt::Expr(Expr::Block { block, .. }) => in_block(block),
            Stmt::StepLoop { body, .. } => in_block(body),
            _ => None,
        })
    }
    program
        .block
        .stmts
        .iter()
        .find_map(|s| match s {
            Stmt::Fn { name: n, body, .. } if n == name => in_block(body),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no `switch` in `{name}`"))
}

/// A pattern as the redextape printer would write it, enough to tell the arms apart.
fn shown(p: &Pattern) -> String {
    match &p.kind {
        PatternKind::Wildcard => "_".to_string(),
        PatternKind::NatConst { name, value } => format!("{name}={value}"),
        PatternKind::Nat(n) => n.to_string(),
        PatternKind::Or(parts) => parts.iter().map(shown).collect::<Vec<_>>().join(" | "),
        other => panic!("not a `case` label's pattern: {other:?}"),
    }
}

/// Types and functions in any order, read in one run: `main` calls a function declared below it and
/// reads enumerators declared below it, and the anonymous group counts on from each written value.
#[test]
fn declarations_in_any_order_run_in_one_program() {
    let src = "nat main() { return later() + B + D; } enum { A = 3, B, C = 1, D }; struct point { nat x; }; \
               nat later() { return A + C; }";
    assert_eq!(run_in(Language::C, src).ok(), Some(Value::Nat(10)));
    let program = parse(src);
    let values: Vec<_> = program
        .block
        .stmts
        .iter()
        .find_map(|s| match s {
            Stmt::NatConsts { name: None, items, .. } => {
                Some(items.iter().map(|i| (i.name.as_str(), i.value)).collect::<Vec<_>>())
            }
            _ => None,
        })
        .expect("the anonymous `enum`");
    assert_eq!(values, [("A", 3), ("B", 4), ("C", 1), ("D", 2)]);
}

/// Stacked labels share one arm as an `Or`, and `default`, written first, becomes the last arm, a
/// wildcard, so it is tried after every label wherever it was written.
#[test]
fn a_switch_lowers_to_a_match_with_stacked_labels_as_one_arm_and_default_last() {
    let program = parse(
        "enum light { RED, AMBER, GREEN, OFF }; nat main() { nat n = 0; for (nat c = RED; c <= OFF; c++) { \
         switch (c) { case OFF: continue; default: n += 1; break; case AMBER: case GREEN: n += 4; break; } \
         n += 10; } return n; }",
    );
    let arms: Vec<_> = switch_arms(&program, "main").iter().map(|a| shown(&a.pattern)).collect();
    assert_eq!(arms, ["OFF=3", "AMBER=1 | GREEN=2", "_"]);
}

/// A `switch` without `default` gets an empty wildcard arm of its own, zero-width at the start of its
/// closing `}`, so a value no label names runs on past it.
#[test]
fn a_switch_without_default_ends_in_an_empty_wildcard_before_its_closing_brace() {
    let src =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples/shapes.rxc")).unwrap();
    let program = parse(&src);
    let arms = switch_arms(&program, "area");
    assert_eq!(arms.iter().map(|a| shown(&a.pattern)).collect::<Vec<_>>(), ["SQUARE=0", "RECT=1", "_"]);
    let close = src.find("    }\n    return 0;").unwrap() + 4;
    let last = arms.last().unwrap();
    assert_eq!((last.pattern.span.start, last.pattern.span.end), (close, close));
    assert_eq!((last.span.start, last.span.end), (close, close));
    let Expr::Block { block, .. } = &last.body else { panic!("the wildcard's body is a block: {:?}", last.body) };
    assert!(block.stmts.is_empty() && block.tail.is_none(), "the wildcard does nothing");
}

/// An enumerator lowers to its value at its own place, and its declaration to nothing: no `let` binds it,
/// so no function closes over it.
#[test]
fn an_enumerator_lowers_to_its_value_at_its_use_without_a_binding() {
    let src = "enum { A = 7 }; nat main() { return A; }";
    let (core, spans) = desugar_mapped(&parse(src));
    let at = src.rfind('A').unwrap();
    let (mut sevens, mut work) = (Vec::new(), vec![&core]);
    while let Some(node) = work.pop() {
        match node {
            Core::Nat(id, 7) => sevens.push(*id),
            Core::Let { name, .. } | Core::LetRec { name, .. } => assert_ne!(name, "A", "a binding of `A`"),
            Core::LetRecGroup(_, bindings, _) => assert!(bindings.iter().all(|(n, _)| n != "A"), "a binding of `A`"),
            _ => {}
        }
        node.for_each_child(&mut |c| work.push(c));
    }
    assert_eq!(sevens.len(), 1, "one use, one value: {core:?}");
    let span = spans.iter().find(|(id, _)| *id == sevens[0]).map(|(_, s)| (s.start, s.end));
    assert_eq!(span, Some((at, at + 1)), "the value sits at the `A` that reads it");
}

/// The largest `nat` is a value an enumerator may have, written or reached by counting.
#[test]
fn the_largest_nat_is_an_enumerator_value() {
    assert_eq!(
        run_in(Language::C, "enum { A = 18446744073709551615 }; nat main() { return A; }").ok(),
        Some(Value::Nat(u64::MAX))
    );
    assert_eq!(
        run_in(Language::C, "enum { A = 18446744073709551614, B }; nat main() { return B; }").ok(),
        Some(Value::Nat(u64::MAX))
    );
}

#[test]
fn the_largest_nat_is_a_case_value() {
    let src = "nat main() { switch (18446744073709551615) { \
               case 18446744073709551615: return 1; default: return 0; } }";
    assert_eq!(run_in(Language::C, src).ok(), Some(Value::Nat(1)));
}

fn assert_depth_diagnostic(src: String, message: &'static str, construct: &'static str) {
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || {
            let (_, diagnostics) = Language::C.parse(&src, ParseFor::Run);
            let diagnostic =
                diagnostics.iter().find(|d| d.message == message).unwrap_or_else(|| panic!("{diagnostics:?}"));
            assert_eq!(&src[diagnostic.span.start..diagnostic.span.end], construct);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn nested_switches_stop_on_a_small_stack() {
    let n = 140;
    let src = format!("nat main() {{ {}return 2; {} }}", "switch (0) { default: ".repeat(n), "}".repeat(n));
    assert_depth_diagnostic(src, "`switch` nested too deeply", "switch");
}

#[test]
fn nested_compound_literals_stop_on_a_small_stack() {
    let n = 75;
    let src = format!(
        "struct p {{ list<struct p> x; }}; struct p main() {{ return {}(struct p){{.x = {{}}}}{}; }}",
        "(struct p){.x = {".repeat(n),
        "}}".repeat(n)
    );
    assert_depth_diagnostic(src, "initializer nested too deeply", "struct");
}

#[test]
fn c_member_stores_stop_on_a_small_stack() {
    let target = format!("p{}.x", ".child".repeat(1800));
    for statement in [
        format!("{target} = 1;"),
        format!("{target} += 1;"),
        format!("++{target};"),
        format!("{target}--;"),
        format!("for ({target} = 1; false;) {{}}"),
        format!("for (; false; {target}++) {{}}"),
    ] {
        let src = format!(
            "struct p {{ struct p child; nat x; }}; nat store(struct p p) {{ {statement} return 0; }} \
             nat main() {{ return 0; }}"
        );
        assert_depth_diagnostic(src, "field path nested too deeply", "child");
    }
}

#[test]
fn c_member_stores_count_the_enclosing_switch_depth() {
    let target = format!("p{}.x", ".child".repeat(21));
    let src = format!(
        "struct p {{ struct p child; nat x; }}; nat store(struct p p) {{ switch (0) {{ default: {target} = 1; }} \
         return 0; }} nat main() {{ return 0; }}"
    );
    assert_depth_diagnostic(src, "field path nested too deeply", "x");
}

#[test]
fn c_member_stores_at_the_read_limit_lower_on_a_small_stack() {
    let children = (redextape_core::parser::MAX_PARSE_DEPTH - 3) as usize;
    let src = format!(
        "struct p {{ struct p child; nat x; }}; nat store(struct p p) {{ p{}.x += 1; return 0; }} \
         nat main() {{ return 0; }}",
        ".child".repeat(children)
    );
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || {
            let analysis = analyze_in(Language::C, &src);
            assert!(analysis.core.is_some(), "{:?}", analysis.diagnostics);
            assert_eq!(run_in(Language::C, &src).ok(), Some(Value::Nat(0)));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn ordinary_c_nesting_keeps_its_depth_budget() {
    let n = 40;
    let src = format!("nat main() {{ switch (0) {{ default: break; }} return {}19{}; }}", "(".repeat(n), ")".repeat(n));
    assert_eq!(run_in(Language::C, &src).ok(), Some(Value::Nat(19)));
}

/// Each refused program's one message and the text it marks: `marked`, found inside `context`, which
/// occurs once in the program.
#[test]
fn each_refusal_is_worded_and_placed() {
    let cases: &[(&str, &str, &str, &str)] = &[
        (
            "nat main() { nat n = 0; switch (n) { case 0: n = 1; case 1: break; } return n; }",
            "this `case` falls through to the next; end it with `break;`",
            "case 0",
            "case",
        ),
        (
            "nat main() { nat n = 0; switch (n) { case 0: if (n == 0) break; n = 2; break; } return n; }",
            "`break` in a `switch` must be the last statement of its `case`",
            ") break;",
            "break;",
        ),
        (
            "enum { A }; nat main() { switch (0) { case A: return 1; case 0: return 2; } return 0; }",
            "duplicate `case` value `0`",
            "case 0",
            "0",
        ),
        (
            "enum kind { SQUARE }; nat main() { nat SQUARE = 1; return SQUARE; }",
            "`SQUARE` is an enumerator of `enum kind`; choose another name",
            "nat SQUARE =",
            "SQUARE",
        ),
        (
            "enum kind { SQUARE }; nat f(nat SQUARE) { return 0; } nat main() { return f(1); }",
            "`SQUARE` is an enumerator of `enum kind`; choose another name",
            "(nat SQUARE)",
            "SQUARE",
        ),
        (
            "enum kind { SQUARE }; nat SQUARE() { return 0; } nat main() { return 0; }",
            "`SQUARE` is an enumerator of `enum kind`; choose another name",
            "SQUARE()",
            "SQUARE",
        ),
        (
            "enum a { X }; enum b { X }; nat main() { return X; }",
            "the enumerator `X` is already declared in `enum a`",
            "b { X",
            "X",
        ),
        (
            "struct point { nat x; nat y; }; nat main() { struct point p = {1, 2}; return p.x; }",
            "name each member: `{.x = …, .y = …}`",
            "{1, 2}",
            "{1, 2}",
        ),
        (
            "struct point { nat x; }; struct point main() { return {.x = 1}; }",
            "this initializer needs its type: write `(struct name){…}`",
            "{.x = 1}",
            "{.x = 1}",
        ),
        (
            "nat main() { nat n = 0; switch (n) { case n: break; } return 0; }",
            "a `case` label is a number, a character or an enumerator",
            "case n",
            "n",
        ),
        (
            "nat main() { switch (0) { case (0): break; } return 0; }",
            "a `case` label is a number, a character or an enumerator",
            "case (0)",
            "(0)",
        ),
        (
            "nat main() { switch (0) { case 0: ; case 1: break; } return 0; }",
            "this `case` falls through to the next; end it with `break;`",
            "case 0",
            "case",
        ),
        (
            "nat main() { switch (0) { case 0: break; ; } return 0; }",
            "`break` in a `switch` must be the last statement of its `case`",
            "case 0: break; ;",
            "break;",
        ),
        (
            "nat main() { switch (0) { default: break; default: break; } return 0; }",
            "a `switch` has one `default`",
            "; default",
            "default",
        ),
        ("nat main() { switch (true) { default: break; } return 0; }", "expected `nat`, found `bool`", "true", "true"),
        (
            "struct p { nat x; }; bool main() { struct p a = {.x = 1}; return a == a; }",
            "cannot compare values of type `struct p` with `==`: C has no `==` on a struct, so compare the members",
            "a == a",
            "a == a",
        ),
        (
            "struct p { nat x; }; bool main() { struct p a = {.x = 1}; return a != a; }",
            "cannot compare values of type `struct p` with `!=`: C has no `!=` on a struct, so compare the members",
            "a != a",
            "a != a",
        ),
        (
            "struct p { nat x; }; bool main() { list<struct p> a = {}; return a == a; }",
            "cannot compare values of type `list<struct p>` with `==`: C has no `==` on a struct, so compare the members",
            "a == a",
            "a == a",
        ),
        (
            "struct point { nat x; }; nat main() { struct point p = {.x = 1}; return p; }",
            "type mismatch: expected `nat`, found `struct point`",
            "return p",
            "p",
        ),
        (
            "struct point { nat x; }; nat main() { struct point p = {.x = 1}; return p.z; }",
            "`struct point` has no field `z`",
            "p.z",
            "z",
        ),
        (
            "enum { A = 18446744073709551616 }; nat main() { return 0; }",
            "`18446744073709551616` is larger than the largest `nat`, 18446744073709551615",
            "18446744073709551616",
            "18446744073709551616",
        ),
        (
            "nat main() { switch (18446744073709551615) { \
             case 18446744073709551616: return 1; default: return 0; } }",
            "`18446744073709551616` is larger than the largest `nat`, 18446744073709551615",
            "18446744073709551616",
            "18446744073709551616",
        ),
        (
            "enum { A = 18446744073709551615, B }; nat main() { return 0; }",
            "`B` would be one past the largest `nat`, 18446744073709551615",
            "B }",
            "B",
        ),
    ];
    let (mut got, mut want) = (Vec::new(), Vec::new());
    for &(src, message, context, marked) in cases {
        assert_eq!(src.matches(context).count(), 1, "{context:?} in {src}");
        let start = src.find(context).unwrap() + context.find(marked).unwrap();
        let diags = analyze_in(Language::C, src).diagnostics;
        got.push((src, diags.iter().map(|d| (d.message.clone(), d.span.start, d.span.end)).collect::<Vec<_>>()));
        want.push((src, vec![(message.to_string(), start, start + marked.len())]));
    }
    assert_eq!(got, want);
}
