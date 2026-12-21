//! rxML record types end to end: how their values and types print, which field each literal, update and
//! read resolves to, and every refusal the front-end and checker give for a record, with the text it
//! points at. The oracles in `three_way_oracle.rs` hold the values to every backend; this file holds the
//! spelling.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::language::{Currying, Language, Options, ParseFor};
use redextape_core::typeck::result_type;
use redextape_core::value::MAX_PRINT_NODES;
use redextape_core::{Severity, analyze_in, run_with};

const POINT: &str = "type point = { x : nat; y : nat }\n";
const BOX: &str = "type 'a box = { value : 'a }\n";

/// The program's type and value as the rxML front-end spells them, the same in both modes.
fn spelled(src: &str) -> (String, String) {
    let mut seen = Vec::new();
    for currying in Currying::ALL {
        let options = Options { currying };
        let (program, diags) = Language::Ml.parse_with(src, ParseFor::Run, options);
        assert_eq!(diags, Vec::new(), "{src}");
        let ty = result_type(&program.expect("a program")).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        let value = run_with(Language::Ml, options, src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        let text = Language::Ml.value_text(&value, &ty, MAX_PRINT_NODES).expect("within the budget");
        seen.push((Language::Ml.type_text(&ty), text));
    }
    assert_eq!(seen[0], seen[1], "the two modes disagree on {src}");
    seen.remove(0)
}

#[test]
fn records_and_their_types_read_as_ml_writes_them() {
    for (decl, main, ty, value) in [
        (POINT, "{ x = 1; y = 2 }", "point", "{ x = 1; y = 2 }"),
        (POINT, "{ y = 2; x = 1; }", "point", "{ x = 1; y = 2 }"),
        (POINT, "let x = 3 in { x; y = 4 }", "point", "{ x = 3; y = 4 }"),
        (POINT, "[{ x = 1; y = 2 }]", "point list", "[{ x = 1; y = 2 }]"),
        (POINT, "{ x = 1; y = 2 }.y", "nat", "2"),
        (BOX, "{ value = [1; 2] }", "int list box", "{ value = [1; 2] }"),
        (BOX, "{ value = { value = true } }", "bool box box", "{ value = { value = true } }"),
        (
            "type 'a box = { value : 'a }\ntype 'a opt = Nothing | Just of 'a\n",
            "Just { value = 3 }",
            "int box opt",
            "Just { value = 3 }",
        ),
        (BOX, "{ value = fun x -> x + 1 }", "(int -> int) box", "{ value = <fun> }"),
        (
            "type ('a, 'b) pair = { left : 'a; right : 'b }\n",
            "{ left = 1; right = 'c' }",
            "(int, char) pair",
            "{ left = 1; right = 'c' }",
        ),
        (
            "type 'a opt = Nothing | Just of 'a\ntype tagged = { items : nat list; tag : nat opt }\n",
            "{ items = [1; 2]; tag = Just 3 }",
            "tagged",
            "{ items = [1; 2]; tag = Just 3 }",
        ),
    ] {
        let src = format!("{decl}let main = {main}");
        assert_eq!(spelled(&src), (ty.to_string(), value.to_string()), "{src}");
    }
}

/// A field's type is a whole type: `*` in it builds a tuple rather than separating constructor fields.
#[test]
fn a_record_field_may_hold_a_tuple_type() {
    let src =
        "type pair_box = { pair : nat * bool; items : nat list }\nlet main = { pair = (1, true); items = [2; 3] }";
    assert_eq!(spelled(src), ("pair_box".to_string(), "{ pair = (1, true); items = [2; 3] }".to_string()));
    let src = "type f = { apply : 'a -> 'a }\nlet main = 0";
    assert!(errors(src).iter().any(|(m, _)| m.contains("'a")), "an unbound variable is refused");
}

/// A field name belongs to one record type, so an unannotated receiver takes that type.
#[test]
fn a_field_read_names_its_record_type_without_an_annotation() {
    for (src, ty, value) in [
        (
            format!("{BOX}let unbox b = b.value\nlet main = (unbox {{ value = 7 }}, unbox {{ value = [1; 2] }})"),
            "int * int list",
            "(7, [1; 2])",
        ),
        (
            format!("{POINT}let main = List.map (fun p -> p.x) [{{ x = 1; y = 2 }}; {{ x = 3; y = 4 }}]"),
            "nat list",
            "[1; 3]",
        ),
        (format!("{POINT}let norm2 p = p.x * p.x + p.y * p.y\nlet main = norm2 {{ x = 3; y = 4 }}"), "nat", "25"),
        (
            format!("{POINT}let move p dx = {{ p with x = p.x + dx }}\nlet main = move {{ x = 1; y = 2 }} 5"),
            "point",
            "{ x = 6; y = 2 }",
        ),
    ] {
        assert_eq!(spelled(&src), (ty.to_string(), value.to_string()), "{src}");
    }
}

/// The base of an update runs once, before the fields, which run in the order they are written.
#[test]
fn an_update_runs_its_base_first_and_then_its_fields_as_written() {
    let src = format!("{POINT}let main = {{ head [] with x = 1 / 0 }}");
    let err = run_with(Language::Ml, Options::default(), &src).expect_err("faults");
    assert!(format!("{err:?}").contains("head"), "{err:?}");
    let src = format!("{POINT}let main = {{ {{ x = 1; y = 2 }} with y = 1 / 0; x = head [] }}");
    let err = run_with(Language::Ml, Options::default(), &src).expect_err("faults");
    assert!(format!("{err:?}").contains("division by zero"), "{err:?}");
}

#[test]
fn records_compare_by_structure() {
    for (main, value) in [
        ("[p = { y = 2; x = 1 }; p <> { x = 1; y = 3 }; { p with y = 2 } = p]", "[true; true; true]"),
        ("{ value = { value = [1] } } = { value = { value = [2] } }", "false"),
    ] {
        let src = format!("{POINT}{BOX}let p = {{ x = 1; y = 2 }}\nlet main = {main}");
        assert_eq!(spelled(&src).1, value, "{src}");
    }
    let src = "type node = { v : nat; next : link } and link = End | Next of node\n\
               let main = Next { v = 1; next = End } = Next { v = 1; next = End }";
    assert_eq!(spelled(src), ("bool".to_string(), "true".to_string()));
}

/// The error diagnostics `src` reports, each with the text it points at.
fn errors(src: &str) -> Vec<(String, &str)> {
    let analysis = analyze_in(Language::Ml, src);
    assert!(analysis.core.is_none(), "{src} must not compile");
    analysis
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.message.clone(), &src[d.span.start..d.span.end]))
        .collect()
}

/// Each refusal a record can draw, from the parser or the checker, and the text it is reported at.
#[test]
fn each_refused_record_names_what_is_wrong() {
    for (src, message, at) in [
        ("type empty = {}\nlet main = 0".to_string(), "a record type needs at least one field", "{}"),
        ("type point = { x : nat; x : nat }\nlet main = 0".to_string(), "the field `x` is declared twice", "x"),
        (
            format!("{POINT}type other = {{ x : nat }}\nlet main = 0"),
            "the field `x` is already declared by type `point`",
            "x",
        ),
        (
            "type a = { x : nat } and b = { x : nat }\nlet main = 0".to_string(),
            "the field `x` is already declared by type `a`",
            "x",
        ),
        ("type point = { mutable x : nat }\nlet main = 0".to_string(), "`mutable` is not supported in rxML", "mutable"),
        ("let main = 1.5".to_string(), "unexpected `.`: floats are not supported", "."),
        (format!("{POINT}let f p = p.0\nlet main = 0"), "expected a field name after `.`, found `0`", "0"),
        (
            format!("{POINT}let f p = p.X\nlet main = 0"),
            "expected a field name after `.`, found the constructor `X`",
            "X",
        ),
        ("let main = {}".to_string(), "a record expression needs at least one field", "{}"),
        (format!("{POINT}let main = {{ z = 1 }}"), "unbound record field `z`", "z"),
        (format!("{POINT}let f p = p.z\nlet main = 0"), "unbound record field `z`", "z"),
        (format!("{POINT}let main = {{ x = 1 }}"), "missing field `y` in `point`", "{ x = 1 }"),
        (format!("{POINT}let main = {{ x = 1; x = 2; y = 3 }}"), "field `x` is given twice", "x"),
        (
            format!("{POINT}type q = {{ z : nat }}\nlet main = {{ x = 1; y = 2; z = 3 }}"),
            "`point` has no field `z`",
            "z",
        ),
        (
            format!("{POINT}type q = {{ z : nat }}\nlet main = let p = {{ x = 1; y = 2 }} in p.z"),
            "`point` has no field `z`",
            "z",
        ),
        (format!("{POINT}let main = (3).x"), "type mismatch: expected `{integer}`, found `point`", "3).x"),
        ("let xs = [1]\nlet main = xs.map".to_string(), "`{integer} list` has no field `map`", "map"),
        (
            format!("{POINT}let main = match {{ x = 1; y = 2 }} with {{ x; y }} -> x"),
            "record patterns are not supported",
            "{",
        ),
        (
            format!(
                "{POINT}type r = Yes of point | No\nlet main = match Yes {{ x = 1; y = 2 }} with Yes {{ x; y }} -> x | No -> 0"
            ),
            "record patterns are not supported",
            "{",
        ),
        (
            format!("{POINT}let main = match ({{ x = 1; y = 2 }}, 3) with ({{ x; y }}, z) -> z"),
            "record patterns are not supported",
            "{",
        ),
        (
            format!("{POINT}let main = match [{{ x = 1; y = 2 }}] with {{ x; y }} :: _ -> x | [] -> 0"),
            "record patterns are not supported",
            "{",
        ),
        (format!("{POINT}let f = function {{ x; y }} -> x\nlet main = 0"), "record patterns are not supported", "{"),
        (
            format!("{POINT}let main = (fun {{ x; y }} -> x) {{ x = 1; y = 2 }}"),
            "record patterns are not supported",
            "{",
        ),
        (format!("{POINT}let f {{ x; y }} = x\nlet main = 0"), "record patterns are not supported", "{"),
        (format!("{POINT}let rec f {{ x; y }} = x\nlet main = 0"), "record patterns are not supported", "{"),
        (
            format!("{POINT}let rec f p = g p\nand g {{ x; y }} = x\nlet main = 0"),
            "record patterns are not supported",
            "{",
        ),
        (format!("{POINT}let f (a, {{ x; y }}) = a\nlet main = 0"), "record patterns are not supported", "{"),
        (format!("{POINT}let f ({{ x; y }} : point) = x\nlet main = 0"), "record patterns are not supported", "{"),
        (format!("{POINT}let {{ x; y }} = {{ x = 1; y = 2 }}\nlet main = x"), "record patterns are not supported", "{"),
        (
            format!("{POINT}let rec {{ x; y }} = {{ x = 1; y = 2 }}\nlet main = 0"),
            "record patterns are not supported",
            "{",
        ),
        (
            format!("{POINT}let main = let p = {{ x = 1; y = 2 }} in let {{ x; y }} = p in x"),
            "record patterns are not supported",
            "{",
        ),
        (
            format!("{POINT}let main = let (a, {{ x; y }}) = (1, {{ x = 1; y = 2 }}) in a"),
            "record patterns are not supported",
            "{",
        ),
        (format!("let f p = p.x\n{POINT}let main = f {{ x = 1; y = 2 }}"), "unbound record field `x`", "x"),
        (
            format!("{POINT}let main = let p = {{ x = 1; y = 2 }} in {{ p with }}"),
            "expected a field after `with`, found `}`",
            "}",
        ),
        (
            "type cb = { f : nat -> nat }\nlet main = { f = fun x -> x } = { f = fun x -> x }".to_string(),
            "cannot compare values of type `cb` with `=`: it holds a value of type `nat -> nat`",
            "{ f = fun x -> x } = { f = fun x -> x }",
        ),
    ] {
        let found = errors(&src);
        assert!(found.iter().any(|(m, a)| m == message && *a == at), "{src}: no `{message}` at `{at}` in {found:?}");
    }
}

/// `nat * bool` in a record field is one tuple, which the variant reading would split at `*`.
#[test]
fn a_record_declaration_parses_its_field_types_whole() {
    let src = "type pair_box = { pair : nat * bool; items : nat list }\nlet main = 0";
    let (program, diags) = Language::Ml.parse(src, ParseFor::Run);
    assert_eq!(diags, Vec::new());
    let program = program.expect("parses");
    let redextape_core::ast::Stmt::RecordType { fields, .. } = &program.block.stmts[0] else { panic!("a record") };
    assert_eq!(fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["pair", "items"]);
    assert!(matches!(
        fields[0].ty.as_ref().map(|t| &t.kind),
        Some(redextape_core::ast::TypeExprKind::Tuple(parts)) if parts.len() == 2
    ));
}
