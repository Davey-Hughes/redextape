//! Tuples end to end: each demo's value as the reference prints it by type, its source as the
//! formatter writes it, and the typed decoders of λ, the register machine and the tape reading it at
//! the same type. A tuple is the list of its parts at run time, so the type is what makes it print and
//! decode as a tuple; the decoders read exactly as many cells as the type has parts.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::desugar::desugar;
use redextape_core::lambda::{LambdaRun, MAX_REDUCTION_STEPS, decode_lambda_ty, decode_lambda_ty_opaque, run_lambda};
use redextape_core::parser::parse;
use redextape_core::tm::{
    Binary, DEFAULT_CAPS as RXM_CAPS, RxmRun, TM_DEFAULT_CAPS, TmRun, decode_rxm_ty_opaque, decode_rxm_ty_reason,
    decode_tape_ty, lower_program, run_rxm, run_tm_fitted,
};
use redextape_core::ty::{Ty, ground, parse_ty, show};
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::{format, run};

/// Each demo in the form the formatter writes it, its type, and its value as the reference prints it.
const DEMOS: &[(&str, &str, &str)] = &[
    ("(1, true)\n", "(Nat, Bool)", "(1, true)"),
    ("let t = ((1, 2), [3]);\nt.0.1 + head(t.1)\n", "Nat", "5"),
    (
        "fn swap(p) {\n    let (a, b) = p;\n    (b, a)\n}\n(swap((1, true)), swap((false, 2)))\n",
        "((Bool, Nat), (Nat, Bool))",
        "((true, 1), (2, false))",
    ),
    ("[(1, 2), (3, 4)]\n", "List<(Nat, Nat)>", "[(1, 2), (3, 4)]"),
    (
        "fn sum(ps) {\n    if is_empty(ps) {\n        0\n    } else {\n        let (a, b) = head(ps);\n        a * b + sum(tail(ps))\n    }\n}\nsum([(1, 2), (3, 4)])\n",
        "Nat",
        "14",
    ),
    (
        "let mut p = (0, 1);\nlet mut n = 5;\nwhile n > 0 {\n    let (a, b) = p;\n    p = (b, a + b);\n    n = n - 1;\n}\np\n",
        "(Nat, Nat)",
        "(5, 8)",
    ),
    ("(|x| x + 1, 2)\n", "((Nat) -> Nat, Nat)", "(<fn>, 2)"),
    // The desugar reaches a tuple's parts through `$head`, so a user `fn head` does not capture it.
    ("fn head(x) {\n    x + 1\n}\n(1, 2).1\n", "Nat", "2"),
    ("(1, (2, 3))\n", "(Nat, (Nat, Nat))", "(1, (2, 3))"),
    ("(1, [2])\n", "(Nat, List<Nat>)", "(1, [2])"),
    ("([(true, 1)], (nil, 2))\n", "(List<(Bool, Nat)>, (List<Nat>, Nat))", "([(true, 1)], ([], 2))"),
    // A character and a string print as their literals, as at the top level.
    ("('1', \"2 3\")\n", "(Char, String)", "('1', \"2 3\")"),
];

fn ty_of(src: &str) -> Ty {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors in {src:?}: {ds:?}");
    result_type(&prog.unwrap()).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"))
}

#[test]
fn each_demo_prints_by_its_type_and_formats_to_itself() {
    for &(src, ty, printed) in DEMOS {
        assert_eq!(format(src).as_deref(), Ok(src), "{src} formats to itself");
        let one_line = src.replace('\n', " ");
        assert_eq!(format(&one_line).as_deref(), Ok(src), "{one_line} formats to the demo");
        let got_ty = ty_of(src);
        // Grounded, as a file's header writes it: `nil`'s element type is free.
        assert_eq!(show(&ground(got_ty.clone())), ty, "{src}");
        let v = run(src).unwrap_or_else(|e| panic!("{src} did not run: {e:?}"));
        assert_eq!(format_value_capped(&v, &got_ty, MAX_PRINT_NODES).as_deref(), Some(printed), "{src}");
    }
}

/// `src`'s value read back by type from λ, the register machine and the binary tape, each as the
/// reference prints it. The tape is read at the default width, which reads a fitted tape too.
fn typed_reads(src: &str, ty: &Ty) -> [Option<String>; 3] {
    let (prog, _) = parse(src);
    let core = desugar(&prog.unwrap());
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("{src} did not reduce") };
    let program = lower_program(&core).unwrap_or_else(|e| panic!("{src} did not lower: {e:?}"));
    let RxmRun::Ran(outcome) = run_rxm(&program, RXM_CAPS) else { panic!("{src} did not halt on rxm") };
    let (TmRun::Ran { tapes }, Some(_)) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS) else {
        panic!("{src} did not run on the tape")
    };
    let print = |v: Option<redextape_core::value::Value>| v.and_then(|v| format_value_capped(&v, ty, MAX_PRINT_NODES));
    [
        print(decode_lambda_ty_opaque(&nf, ty)),
        print(decode_rxm_ty_opaque(&outcome, ty)),
        print(decode_tape_ty(&tapes, ty, &Binary::default())),
    ]
}

#[test]
fn every_typed_decoder_reads_each_demo_as_the_reference_prints_it() {
    for &(src, _, printed) in DEMOS {
        if printed.contains("<fn>") {
            continue; // the tape decoder refuses a function; λ and rxm read it opaquely in the oracles
        }
        let ty = ty_of(src);
        for (leg, got) in ["λ", "rxm", "tape"].into_iter().zip(typed_reads(src, &ty)) {
            assert_eq!(got.as_deref(), Some(printed), "{leg} read of {src}");
        }
    }
}

/// A type with two parts reads exactly two cells and then nil: a third cell, or a missing second one,
/// is refused by every decoder rather than read as a prefix or padded.
#[test]
fn a_tuple_type_refuses_a_run_of_another_length() {
    let pair = parse_ty("(Nat, Nat)").unwrap();
    let triple = parse_ty("(Nat, Nat, Nat)").unwrap();
    for (src, ty) in [("(1, 2, 3)", &pair), ("[1, 2, 3]", &pair), ("(1, 2)", &triple), ("[1]", &pair)] {
        assert_eq!(typed_reads(src, ty), [None, None, None], "{src} read as {}", show(ty));
    }
    // And the same runs at the right length read, so the refusals above are about the length.
    assert_eq!(typed_reads("(1, 2, 3)", &triple)[0].as_deref(), Some("(1, 2, 3)"));
    assert_eq!(typed_reads("[1, 2]", &pair).map(|r| r.unwrap()), ["(1, 2)", "(1, 2)", "(1, 2)"]);
}

/// The `_ty` decoders refuse a function anywhere in the value, a tuple's part included, as they refuse
/// one in a list.
#[test]
fn the_refusing_decoders_refuse_a_function_in_a_tuple() {
    let src = "(|x| x + 1, 2)";
    let ty = ty_of(src);
    let core = desugar(&parse(src).0.unwrap());
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!() };
    assert_eq!(decode_lambda_ty(&nf, &ty), None);
    let RxmRun::Ran(outcome) = run_rxm(&lower_program(&core).unwrap(), RXM_CAPS) else { panic!() };
    assert_eq!(decode_rxm_ty_reason(&outcome, &ty).ok(), None);
}
