//! Type annotations end to end: each demo's source as the formatter writes it, its result type and
//! its value as the reference prints it. Annotations are checked by typeck and erased by desugar, so
//! what this pins beyond the oracles is the front end: the parse, the canonical print, and the type
//! the annotations lead typeck to.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::parser::parse;
use redextape_core::ty::{Ty, ground, show};
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{format, run};

/// Each demo of `three_way_oracle.rs`'s `TYPE_ANNOTATION_DEMOS` in the form the formatter writes it,
/// its result type, and its value as the reference prints it.
const DEMOS: &[(&str, &str, &str)] = &[
    (
        "fn id<T>(x: T) -> T {\n    x\n}\nlet a: Nat = id(3);\nlet b: Bool = id(true);\nif b {\n    a\n} else {\n    0\n}\n",
        "Nat",
        "3",
    ),
    (
        "fn compose<A, B, C>(f: fn(B) -> C, g: fn(A) -> B) -> fn(A) -> C {\n    |x: A| f(g(x))\n}\ncompose(|n: Nat| n * 2, |n: Nat| n + 1)(4)\n",
        "Nat",
        "10",
    ),
    (
        "fn count<T>(xs: List<T>) -> Nat {\n    if xs.is_empty() {\n        0\n    } else {\n        1 + count(xs.tail())\n    }\n}\ncount([true, false]) + count([[1], [], [2, 3]])\n",
        "Nat",
        "5",
    ),
    (
        "fn swap<A, B>(p: (A, B)) -> (B, A) {\n    (p.1, p.0)\n}\nlet q: (Bool, Nat) = swap((7, true));\nq.1\n",
        "Nat",
        "7",
    ),
    (
        "let f = |p: (Nat, Nat)| p.0 * p.1;\nlet ps: List<(Nat, Nat)> = [(1, 2), (3, 4)];\nf(ps.head()) + f(ps.tail().head())\n",
        "Nat",
        "14",
    ),
    ("let xs: List<_> = [1, 2];\nlet f: fn(_) -> _ = |x| x;\nf(xs.tail().head())\n", "Int", "2"),
    ("fn outer<U>(y: U) -> U {\n    let keep = |x: U| x;\n    let z: U = keep(y);\n    z\n}\nouter(5)\n", "Int", "5"),
    // Not oracle demos: results whose type comes from an annotation's structure.
    (
        "fn swap<A, B>(p: (A, B)) -> (B, A) {\n    (p.1, p.0)\n}\nswap((1, [true]))\n",
        "(List<Bool>, Int)",
        "([true], 1)",
    ),
    ("let e: List<(Bool, Char)> = [];\ne\n", "List<(Bool, Char)>", "[]"),
];

fn ty_of(src: &str) -> Ty {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors in {src:?}: {ds:?}");
    result_type(&prog.unwrap()).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"))
}

#[test]
fn each_demo_formats_to_itself_and_has_its_type_and_value() {
    for &(src, ty, printed) in DEMOS {
        assert_eq!(format(src).as_deref(), Ok(src), "{src} formats to itself");
        let one_line = src.replace('\n', " ");
        assert_eq!(format(&one_line).as_deref(), Ok(src), "{one_line} formats to the demo");
        let got_ty = ty_of(src);
        assert_eq!(show(&ground(got_ty.clone())), ty, "{src}");
        let v = run(src).unwrap_or_else(|e| panic!("{src} did not run: {e:?}"));
        assert_eq!(format_value_capped(&v, &got_ty, MAX_PRINT_NODES).as_deref(), Some(printed), "{src}");
    }
}

/// Spacing is the formatter's, and a grouping type prints as the type it groups.
#[test]
fn annotations_format_to_their_canonical_spelling() {
    for (src, canonical) in [
        ("let  x :List< Nat >=[];\nx", "let x: List<Nat> = [];\nx\n"),
        ("let y: (Nat) = 1;\ny", "let y: Nat = 1;\ny\n"),
        (
            "let mut z :fn( Nat,Bool )->( Nat ,_ ) = |a, b| (a, b);\nz",
            "let mut z: fn(Nat, Bool) -> (Nat, _) = |a, b| (a, b);\nz\n",
        ),
        ("fn f< T , U , >( x :T ,y:U )->T{x}\nf(1, 2)", "fn f<T, U>(x: T, y: U) -> T {\n    x\n}\nf(1, 2)\n"),
        ("(|a :Nat,b| a + b)(1, 2)", "(|a: Nat, b| a + b)(1, 2)\n"),
    ] {
        assert_eq!(format(src).as_deref(), Ok(canonical), "{src}");
        assert_eq!(format(canonical).as_deref(), Ok(canonical), "{canonical} is a fixed point");
    }
}

/// The fault demo fails at run time as an unannotated `head(nil)` does: the annotations change no
/// runtime behaviour.
#[test]
fn the_fault_demo_faults_as_its_unannotated_form_does() {
    let annotated = run("fn first<T>(xs: List<T>) -> T { xs.head() } let e: List<Nat> = []; first(e)").unwrap_err();
    let plain = run("fn first(xs) { xs.head() } let e = []; first(e) + 0").unwrap_err();
    assert_eq!(format!("{annotated:?}"), format!("{plain:?}"));
}
