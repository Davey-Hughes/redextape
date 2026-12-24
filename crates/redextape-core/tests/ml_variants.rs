//! ML `type` declarations, constructors and constructor patterns end to end: how their values and
//! types print, which type mismatch and missing pattern each wrong program reports, and every refusal
//! the front-end gives for a constructor or a declaration, with the text it points at. The oracles in
//! `three_way_oracle.rs` hold the values to every backend; this file holds the spelling.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::language::{Currying, Language, Options, ParseFor};
use redextape_core::typeck::result_type;
use redextape_core::value::MAX_PRINT_NODES;
use redextape_core::{Severity, analyze_in, analyze_with, binder, run_with};

const OPTION: &str = "type 'a option = None | Some of 'a\n";
const SHAPE: &str = "type shape = Square of nat | Rect of nat * nat\n";
const TREE: &str = "type tree = Leaf | Node of tree * nat * tree\n";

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
fn constructed_values_and_declared_types_read_as_ml_writes_them() {
    for (decl, main, ty, value) in [
        (SHAPE, "Square 3", "shape", "Square 3"),
        (SHAPE, "Rect (2, 5)", "shape", "Rect (2, 5)"),
        (SHAPE, "[Square 3; Rect (2, 5)]", "shape list", "[Square 3; Rect (2, 5)]"),
        (OPTION, "None", "'a option", "None"),
        (OPTION, "Some 3", "int option", "Some 3"),
        (OPTION, "Some (Some 3)", "int option option", "Some (Some 3)"),
        (OPTION, "Some None", "'a option option", "Some None"),
        (OPTION, "Some [1; 2]", "int list option", "Some [1; 2]"),
        (OPTION, "Some (fun x -> x + 1)", "(int -> int) option", "Some <fun>"),
        (OPTION, "Some 1 :: [None]", "int option list", "[Some 1; None]"),
        (TREE, "Node (Leaf, 1, Node (Leaf, 2, Leaf))", "tree", "Node (Leaf, 1, Node (Leaf, 2, Leaf))"),
    ] {
        let src = format!("{decl}let main = {main}");
        assert_eq!(spelled(&src), (ty.to_string(), value.to_string()), "{src}");
    }
}

/// A type of two parameters prints them in a parenthesized list, and an annotation may name it.
#[test]
fn a_type_of_two_parameters_prints_them_in_a_list() {
    let src = "type ('a, 'b) either = L of 'a | R of 'b\nlet x : (nat, bool) either = R true\nlet main = x";
    assert_eq!(spelled(src), ("(nat, bool) either".to_string(), "R true".to_string()));
}

/// Two types declared together may each name the other.
#[test]
fn an_and_group_may_refer_both_ways() {
    let src = "type even = Z | E of odd and odd = O of even\nlet main = E (O Z)";
    assert_eq!(spelled(src), ("even".to_string(), "E (O Z)".to_string()));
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

/// The first error `src` reports and the text it points at, as owned strings.
fn first_error(src: &str) -> (String, String) {
    let (message, at) = errors(src).into_iter().next().unwrap_or_else(|| panic!("no error for {src}"));
    (message, at.to_string())
}

#[test]
fn a_type_mismatch_names_the_declared_type_in_ml_spelling() {
    let src = format!("{SHAPE}let main = if true then Square 1 else 2");
    assert_eq!(first_error(&src), ("type mismatch: expected `shape`, found `{integer}`".into(), "2".into()));
    let src = format!("{OPTION}let main = if true then None else 2");
    assert_eq!(first_error(&src), ("type mismatch: expected `'a option`, found `{integer}`".into(), "2".into()));
}

/// `char` and `string` are built-in names a declaration cannot take, so a mismatch names each as
/// written, with no `built-in` to tell it from a declared one.
#[test]
fn a_type_mismatch_names_char_and_string_as_written() {
    for (branches, expected, found) in
        [("then 'a' else string []", "char", "string"), ("then \"a\" else S", "string", "t")]
    {
        let src = format!("type t = S\nlet main = if true {branches}");
        assert_eq!(first_error(&src).0, format!("type mismatch: expected `{expected}`, found `{found}`"));
    }
}

#[test]
fn a_missing_constructor_pattern_is_spelled_as_an_ml_pattern() {
    for (decl, func, missing, at) in [
        (SHAPE, "let area s = match s with Square n -> n * n", "Rect (_, _)", "s"),
        (OPTION, "let f o = match o with Some (Some x) -> x | None -> 0", "Some None", "o"),
        (TREE, "let f t = match t with Leaf -> 0 | Node (Leaf, v, _) -> v", "Node (Node (_, _, _), _, _)", "t"),
        (OPTION, "let f xs = match xs with [] -> 0 | None :: _ -> 1", "Some _ :: _", "xs"),
    ] {
        let src = format!("{decl}{func}\nlet main = 0");
        assert_eq!(errors(&src), [(format!("non-exhaustive match: `{missing}` is not covered"), at)], "{src}");
    }
}

/// Constructor and declaration diagnostics, each with the text it points at, in both modes.
#[test]
fn each_refused_constructor_or_declaration_names_what_is_wrong() {
    for (src, message, at) in [
        (format!("{SHAPE}let main = Rect 2"), "the constructor `Rect` takes 2 arguments, but is given 1", "Rect 2"),
        (
            format!("{SHAPE}let f s = match s with Rect w -> w | Square n -> n\nlet main = 0"),
            "the constructor `Rect` takes 2 arguments, but the pattern gives 1",
            "Rect w",
        ),
        (
            format!("{SHAPE}let ap f x = f x\nlet main = ap Square 1"),
            "the constructor `Square` takes 1 argument; as a function, write `fun x -> Square x`",
            "Square",
        ),
        (format!("{SHAPE}let main = Circle"), "unbound constructor `Circle`", "Circle"),
        (
            "type a = X\ntype b = X\nlet main = 0".to_string(),
            "the constructor `X` is already declared by type `a`",
            "X",
        ),
        ("type nat = Z\nlet main = 0".to_string(), "`nat` is a built-in type and cannot be declared", "nat"),
        ("type string = S\nlet main = 0".to_string(), "`string` is a built-in type and cannot be declared", "string"),
        (
            "type t = A of 'b\nlet main = 0".to_string(),
            "the type variable `'b` is unbound in this type declaration",
            "'b",
        ),
        ("type t = A of u\ntype u = B\nlet main = 0".to_string(), "unbound type constructor `u`", "u"),
        ("type 'nat t = A\nlet main = 0".to_string(), "`'nat` cannot name a type parameter", "'nat"),
    ] {
        for currying in Currying::ALL {
            let options = Options { currying };
            let analysis = analyze_with(Language::Ml, options, &src);
            assert!(analysis.core.is_none(), "{src} must not compile");
            let all: Vec<_> = analysis.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
            let first = all.first().unwrap_or_else(|| panic!("no error for {src}"));
            assert_eq!((first.message.as_str(), &src[first.span.start..first.span.end]), (message, at), "{src}");
        }
    }
}

/// `=` and `<>` compare two values of a declared type by variant and fields, in both modes. A type whose
/// fields can hold a function is refused at the operator, both types spelled in ML (OCaml raises only on
/// reaching one), and `==` and `!=` keep their own messages.
#[test]
fn equality_on_a_declared_type_compares_its_fields() {
    let tree = "type 'a tree = Leaf | Node of 'a tree * 'a * 'a tree\nlet t = Node (Leaf, 1, Leaf)\n";
    let src = format!("{tree}let main = [t = t; t <> t; t = Leaf]");
    assert_eq!(spelled(&src), ("bool list".to_string(), "[true; false; false]".to_string()));
    let op = "type op = Inc of (nat -> nat) | Const of nat\n";
    for (src, message, at) in [
        (
            format!("{op}let main = Const 1 = Const 1"),
            "cannot compare values of type `op` with `=`: it holds a value of type `nat -> nat`",
            "Const 1 = Const 1",
        ),
        (
            format!("{op}let main = Const 1 <> Const 1"),
            "cannot compare values of type `op` with `<>`: it holds a value of type `nat -> nat`",
            "Const 1 <> Const 1",
        ),
        (
            format!("{OPTION}let main = Some (fun x -> x) = None"),
            "cannot compare values of type `(int -> int) option` with `=`: it holds a value of type `int -> int`",
            "Some (fun x -> x) = None",
        ),
        (
            "let main = (fun x -> x) = (fun x -> x)".to_string(),
            "cannot compare values of type `int -> int` with `=`",
            // A parenthesised rxML operand's span starts and ends inside its parentheses.
            "fun x -> x) = (fun x -> x",
        ),
        (format!("{TREE}let main = Leaf == Leaf"), "`==` is physical equality in ML: write `=`", "=="),
        (format!("{TREE}let main = Leaf != Leaf"), "`!=` is physical inequality in ML: write `<>`", "!="),
    ] {
        for currying in Currying::ALL {
            let analysis = analyze_with(Language::Ml, Options { currying }, &src);
            let all: Vec<_> = analysis.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
            let first = all.first().unwrap_or_else(|| panic!("no error for {src}"));
            assert_eq!((first.message.as_str(), &src[first.span.start..first.span.end]), (message, at), "{src}");
        }
    }
}

/// `f Some x` hands `f` the bare constructor, which is refused for its missing payload, while
/// `f (Some x)` hands it one constructed value.
#[test]
fn a_constructor_is_no_argument_on_its_own() {
    let src = format!("{OPTION}let f o = o\nlet main = f Some 3");
    assert_eq!(
        first_error(&src),
        ("the constructor `Some` takes 1 argument; as a function, write `fun x -> Some x`".into(), "Some".into())
    );
    let src = format!("{OPTION}let f o = match o with Some x -> x | None -> 0\nlet main = f (Some 3)");
    assert_eq!(spelled(&src), ("int".to_string(), "3".to_string()));
}

#[test]
fn a_lone_wildcard_payload_covers_every_field() {
    for payload in ["_", "(_)", "((_))", "(_, _)"] {
        let src =
            format!("{SHAPE}let f s = match s with Square n -> n | Rect {payload} -> 0\nlet main = f (Rect (1, 2))");
        assert_eq!(spelled(&src), ("nat".to_string(), "0".to_string()), "{src}");
    }
}

#[test]
fn duplicate_type_declarations_do_not_publish_any_constructors_in_the_group() {
    for decl in ["type t = A\ntype t = B", "type t = A\ntype u = B and t = C", "type t = A and t = B"] {
        let src = format!("{decl}\nlet x = B\ntype other = B\nlet main = B");
        assert_eq!(
            errors(&src),
            [("the type `t` is declared twice".to_string(), "t"), ("unbound constructor `B`".to_string(), "B"),],
            "{src}"
        );
    }
}

#[test]
fn navigation_recovers_inline_items_after_a_broken_type() {
    for (following, name) in
        [("type shape = Square of nat\nlet main = Square 1", "Square"), ("let x = 1\nlet main = x", "x")]
    {
        let src = format!("type broken = of nat {following}");
        let (tree, diags) = Language::Ml.parse(&src, ParseFor::Nav);
        let [diagnostic] = diags.as_slice() else { panic!("{src}: {diags:?}") };
        assert_eq!(diagnostic.message, "expected a type or a constructor, found `of`", "{src}");
        assert!(tree.unwrap().block.tail.is_some(), "{src}");

        let index = binder::nav(Language::Ml, &src).unwrap();
        let (usage, _) = index.at(src.rfind(name).unwrap()).expect("reference in main");
        let (declaration, _) = index.at(src.find(name).unwrap()).expect("recovered declaration");
        assert_eq!(index.definition_of(usage), Some(declaration), "{src}");
    }
}

#[test]
fn a_malformed_field_separator_does_not_reserve_the_type_name() {
    let src = "type t = A of nat, bool\ntype t = B\nlet main = B";
    let (_, diags) = Language::Ml.parse(src, ParseFor::Nav);
    let [error] = diags.as_slice() else { panic!("{diags:?}") };
    assert_eq!(&src[error.span.start..error.span.end], ",");
    let index = binder::nav(Language::Ml, src).unwrap();
    let (usage, _) = index.at(src.rfind('B').unwrap()).expect("reference in main");
    let (declaration, _) = index.at(src.find('B').unwrap()).expect("valid declaration");
    assert_eq!(index.definition_of(usage), Some(declaration));
}

#[test]
fn a_constructor_with_the_wrong_arity_still_navigates_to_its_declaration() {
    for expr in ["Some", "f Some 3", "Some 1 (2, 3)", "Some 1 2"] {
        let src = format!("{OPTION}let f x = x\nlet main = {expr}");
        let use_at = src.rfind("Some").unwrap();
        let decl_at = src.find("Some").unwrap();
        for currying in Currying::ALL {
            let options = Options { currying };
            let (run, run_diags) = Language::Ml.parse_with(&src, ParseFor::Run, options);
            let (nav, nav_diags) = Language::Ml.parse_with(&src, ParseFor::Nav, options);
            assert!(run.is_none(), "{src}");
            assert!(nav.unwrap().block.tail.is_some(), "{src}");
            assert_eq!(nav_diags, run_diags, "{src}");
            assert_eq!(run_diags.len(), 1, "{src}: {run_diags:?}");
            let diagnostic = &run_diags[0];
            assert_eq!(diagnostic.span.start, use_at, "{src}");
            assert!(diagnostic.message.starts_with("the constructor `Some` takes 1 argument"), "{diagnostic:?}");
        }
        let index = binder::nav(Language::Ml, &src).unwrap();
        let (usage, _) = index.at(use_at).expect("constructor reference");
        let (declaration, _) = index.at(decl_at).expect("constructor declaration");
        assert_eq!(index.definition_of(usage), Some(declaration), "{src}");
    }
}
