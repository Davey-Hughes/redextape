//! The rxML front-end end to end: what a `.rxml` program's values, types and missing patterns read
//! as, and each refused program's message and place. The oracles in `three_way_oracle.rs` hold the
//! values to every backend; this file holds the spelling.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use std::rc::Rc;

use redextape_core::language::{Language, ParseFor};
use redextape_core::ty::Ty;
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, Value};
use redextape_core::{RunError, Severity, analyze_in, run_in};

/// The program's type and its value, both as the rxML front-end spells them.
fn spelled(src: &str) -> (String, String) {
    let (program, diags) = Language::Ml.parse(src, ParseFor::Run);
    assert_eq!(diags, Vec::new(), "{src}");
    let ty = result_type(&program.expect("a program")).unwrap_or_else(|e| panic!("{src}: {e:?}"));
    let value = run_in(Language::Ml, src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
    let text = Language::Ml.value_text(&value, &ty, MAX_PRINT_NODES).expect("within the budget");
    (Language::Ml.type_text(&ty), text)
}

#[test]
fn values_and_types_read_as_ml_writes_them() {
    for (src, ty, value) in [
        (
            "let rec countdown n = if n = 0 then [] else n :: countdown (n - 1)\nlet main = countdown 4",
            "int list",
            "[4; 3; 2; 1]",
        ),
        ("let main = [[1; 2]; 3 :: []]", "int list list", "[[1; 2]; [3]]"),
        ("let main = fun x -> x + 1", "int -> int", "<fun>"),
        ("let main = [fun x -> x + 1]", "(int -> int) list", "[<fun>]"),
        ("let add a b = a + b\nlet main = add", "int -> int -> int", "<fun>"),
        ("let main = 1 <> 2", "bool", "true"),
    ] {
        assert_eq!(spelled(src), (ty.to_string(), value.to_string()), "{src}");
    }
}

/// What no `.rxml` program can write yet still prints in ML's spelling: a unit, a tuple, a function of
/// several parameters (unary chains and n-ary functions read alike) and one of none.
#[test]
fn shapes_the_syntax_cannot_write_print_in_ml_spelling_too() {
    let ml = Language::Ml;
    let pair =
        Value::Cons(Rc::new(Value::Nat(1)), Rc::new(Value::Cons(Rc::new(Value::Bool(true)), Rc::new(Value::Nil))));
    let pair_ty = Ty::Tuple(vec![Ty::Nat, Ty::Bool]);
    assert_eq!(ml.value_text(&pair, &pair_ty, MAX_PRINT_NODES).as_deref(), Some("(1, true)"));
    assert_eq!(ml.value_text(&Value::Unit, &Ty::Unit, MAX_PRINT_NODES).as_deref(), Some("()"));
    assert_eq!(ml.type_text(&pair_ty), "nat * bool");
    assert_eq!(ml.type_text(&Ty::Fun(Vec::new(), Box::new(Ty::Nat))), "unit -> nat");
    let n_ary = Ty::Fun(vec![Ty::Nat, Ty::Nat], Box::new(Ty::Nat));
    let chain = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat))));
    assert_eq!((ml.type_text(&n_ary), ml.type_text(&chain)), ("nat -> nat -> nat".into(), "nat -> nat -> nat".into()));
    let takes_fn = Ty::Fun(vec![Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat))], Box::new(Ty::List(Box::new(Ty::Nat))));
    assert_eq!(ml.type_text(&takes_fn), "(nat -> nat) -> nat list");
    // The print budget is the one redextape's printer keeps.
    let long = Value::list_of_nats(&[1, 2, 3]);
    assert_eq!(ml.value_text(&long, &Ty::List(Box::new(Ty::Nat)), 3), None);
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

#[test]
fn a_missing_pattern_is_spelled_as_an_ml_pattern() {
    let src = "let f xs = match xs with [] -> 0 | [x] -> x\nlet main = f []";
    assert_eq!(errors(src), [("non-exhaustive match: `_ :: _ :: _` is not covered".to_string(), "xs")]);
    let src = "let f xs = match xs with [] -> 0 | _ :: _ :: _ -> 1\nlet main = f []";
    assert_eq!(errors(src), [("non-exhaustive match: `[_]` is not covered".to_string(), "xs")]);
    let src = "let f xss = match xss with [] -> 0 | [] :: _ -> 1\nlet main = f []";
    assert_eq!(errors(src), [("non-exhaustive match: `(_ :: _) :: _` is not covered".to_string(), "xss")]);
}

#[test]
fn type_variables_are_named_in_the_order_the_message_meets_them() {
    let src = "let main = if true then (fun x -> x) else []";
    assert_eq!(errors(src), [("type mismatch: expected `'a -> 'a`, found `'b list`".to_string(), "[]")]);
}

#[test]
fn a_wrong_element_in_a_cons_tail_is_reported_at_the_tail() {
    assert_eq!(
        errors("let main = 1 :: [true]"),
        [("type mismatch: expected `{integer}`, found `bool`".to_string(), "[true]")]
    );
}

#[test]
fn rejected_comparisons_name_the_written_ml_operator() {
    for op in ["=", "<>"] {
        let expr = format!("f {op} f");
        let src = format!("let f x = x + 1\nlet main = {expr}");
        assert_eq!(errors(&src), [(format!("cannot compare values of type `int -> int` with `{op}`"), expr.as_str())]);
    }
}

#[test]
fn a_bare_list_annotation_names_the_written_type() {
    let src = "let xs : list = []\nlet main = xs";
    assert_eq!(errors(src), [("`list` takes 1 type argument, found 0".to_string(), "list")]);
}

#[test]
fn a_refused_program_never_runs() {
    for src in ["let main = 1 == 1", "let x = 1", "let Main = 1\nlet main = 0", "let main = [1, 2]"] {
        let Err(RunError::Static(diags)) = run_in(Language::Ml, src) else { panic!("{src} ran") };
        assert!(!diags.is_empty(), "{src}");
    }
}
