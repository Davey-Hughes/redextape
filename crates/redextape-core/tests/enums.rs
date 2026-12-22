//! Enums end to end: each demo's source as the formatter writes it, its type, its value as the reference
//! prints it, and the typed decoders of λ, the register machine and the tape reading it at the same type.
//! Then a field's own fault, which every leg with a text ends on in the reference's words, and the cells a
//! tree's tape lights. A variant lowers to its zero-based tag consed onto its fields, Core the tree already
//! had, so every leg runs it unchanged; the declarations the result reaches travel with its type.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::desugar::desugar;
use redextape_core::lambda::encode::{church, nil};
use redextape_core::lambda::term::{abs, app, var};
use redextape_core::lambda::{LambdaRun, LambdaTerm, MAX_REDUCTION_STEPS, decode_lambda_ty_opaque, run_lambda};
use redextape_core::parser::parse;
use redextape_core::tm::{
    Binary, DEFAULT_CAPS as RXM_CAPS, DecodeFailure, Encoding, RxmOutcome, RxmRun, TM_DEFAULT_CAPS, TmRun, Unary,
    decode_rxm_ty_opaque, decode_rxm_ty_reason, decode_tape_ty_opaque, lower_program, result_heap_runs, run_rxm,
    run_tm_fitted,
};
use redextape_core::ty::{Ty, ground, show};
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, Value, format_value_capped};
use redextape_core::viewmodel::reached_by_ty;
use redextape_core::{RunError, format, run};
use std::rc::Rc;

/// Each demo in the form the formatter writes it, its type, and its value as the reference prints it. The
/// same programs, one line each, are `three_way_oracle.rs`'s `ENUM_DEMOS`.
const DEMOS: &[(&str, &str, &str)] = &[
    ("enum Option<T> { None, Some(T) }\n[Option::None, Option::Some(1)]\n", "List<Option<Int>>", "[None, Some(1)]"),
    (
        "enum Tree { Leaf, Node(Tree, Nat, Tree) }\nfn build(n: Nat) -> Tree {\n    if n == 0 {\n        Tree::Leaf\n    } else {\n        Tree::Node(build(n - 1), n, Tree::Leaf)\n    }\n}\nbuild(3)\n",
        "Tree",
        "Node(Node(Node(Leaf, 1, Leaf), 2, Leaf), 3, Leaf)",
    ),
    // A variant with fields is a function where no call follows it.
    ("enum Option<T> { None, Some(T) }\n[1, 2].map(Option::Some)\n", "List<Option<Int>>", "[Some(1), Some(2)]"),
    ("enum Shape { Dot, Square(Nat) }\n(Shape::Square(2), Shape::Dot)\n", "(Shape, Shape)", "(Square(2), Dot)"),
    (
        "enum Either<A, B> { Left(A), Right(B) }\n[Either::Left(1), Either::Right(true)]\n",
        "List<Either<Int, Bool>>",
        "[Left(1), Right(true)]",
    ),
    // Two enums that name each other, and a variant that shares its type's name.
    (
        "enum Forest { Empty, Grove(Rose, Forest) }\nenum Rose { Rose(Nat, Forest) }\nRose::Rose(1, Forest::Empty)\n",
        "Rose",
        "Rose(1, Empty)",
    ),
    (
        "enum Peano { Z, S(Peano) }\nlet mut n = Peano::Z;\nfor _i in 0..4 {\n    n = Peano::S(n);\n}\nn\n",
        "Peano",
        "S(S(S(S(Z))))",
    ),
    // A path above its declaration, in a program whose own `cons` the lowering must not call.
    (
        "fn cons(a, b) {\n    a\n}\nlet x = Option::Some(1);\nenum Option<T> { None, Some(T) }\nx\n",
        "Option<Int>",
        "Some(1)",
    ),
    ("enum Op { Inc(fn(Nat) -> Nat), Const(Nat) }\nOp::Inc(|x| x + 1)\n", "Op", "Inc(<fn>)"),
    ("enum Option<T> { None, Some(T) }\nmatch Option::Some(1) {\n    v => [v],\n}\n", "List<Option<Int>>", "[Some(1)]"),
];

fn ty_of(src: &str) -> Ty {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors in {src:?}: {ds:?}");
    result_type(&prog.unwrap()).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"))
}

struct Chain {
    rxm: RxmOutcome,
    value: Value,
    lambda: LambdaTerm,
}

fn enum_chain(layers: usize, lists: usize, tuple: bool) -> Chain {
    let value_cons = |head, tail| Value::Cons(Rc::new(head), Rc::new(tail));
    let lambda_cons = |head, tail| abs("n", abs("c", app(app(var(0), head), tail)));
    let mut heap = vec![(0, 0)];
    let mut alloc = |head, tail| {
        heap.push((head, tail));
        heap.len() as u64
    };
    let mut result = 1;
    let mut value = value_cons(Value::Nat(0), Value::Nil);
    let mut lambda = lambda_cons(church(0), nil());
    for _ in 0..layers {
        if tuple {
            let tail = alloc(result, 0);
            result = alloc(42, tail);
            value = value_cons(Value::Nat(42), value_cons(value, Value::Nil));
            lambda = lambda_cons(church(42), lambda_cons(lambda, nil()));
        }
        for _ in 0..lists {
            result = alloc(result, 0);
            value = value_cons(value, Value::Nil);
            lambda = lambda_cons(lambda, nil());
        }
        let fields = alloc(result, 0);
        result = alloc(1, fields);
        value = value_cons(Value::Nat(1), value_cons(value, Value::Nil));
        lambda = lambda_cons(church(1), lambda_cons(lambda, nil()));
    }
    Chain { rxm: RxmOutcome { heap, result }, value, lambda }
}

#[test]
fn mixed_enum_paths_count_lists_and_tuples_toward_the_depth_limit() {
    let field = format!("{}(Nat, N){}", "List<".repeat(30), ">".repeat(30));
    let ty = ty_of(&format!("enum N {{ Z, S({field}) }} N::Z"));
    let shallow = enum_chain(15, 30, true);
    assert!(decode_rxm_ty_reason(&shallow.rxm, &ty).is_ok());
    assert!(decode_lambda_ty_opaque(&shallow.lambda, &ty).is_some());
    assert!(format_value_capped(&shallow.value, &ty, MAX_PRINT_NODES).is_some());
    assert_eq!(reached_by_ty(shallow.rxm.result, &ty, &shallow.rxm.heap).len(), shallow.rxm.heap.len());

    let deep = enum_chain(16, 30, true);
    assert!(matches!(decode_rxm_ty_reason(&deep.rxm, &ty), Err(DecodeFailure::BudgetExhausted)));
    assert!(decode_lambda_ty_opaque(&deep.lambda, &ty).is_none());
    assert!(format_value_capped(&deep.value, &ty, MAX_PRINT_NODES).is_none());
    assert!(!reached_by_ty(deep.rxm.result, &ty, &deep.rxm.heap).contains(&0));
}

#[test]
fn recursive_generic_instantiation_has_its_own_work_limit() {
    let ty = ty_of("enum N<T> { Z, S(N<(T, T)>) } let z: N<Nat> = N::Z; z");
    // Z fits the remaining work at the end; instantiating S there would exhaust it.
    let small = enum_chain(11, 0, false);
    assert!(decode_rxm_ty_reason(&small.rxm, &ty).is_ok());
    assert!(decode_lambda_ty_opaque(&small.lambda, &ty).is_some());
    let text = format!("{}Z{}", "S(".repeat(11), ")".repeat(11));
    assert_eq!(format_value_capped(&small.value, &ty, MAX_PRINT_NODES).as_deref(), Some(text.as_str()));
    assert_eq!(reached_by_ty(small.rxm.result, &ty, &small.rxm.heap).len(), small.rxm.heap.len());

    // Enough to exceed the type-work limit, small enough to run against the old eager implementation.
    let large = enum_chain(14, 0, false);
    assert!(matches!(decode_rxm_ty_reason(&large.rxm, &ty), Err(DecodeFailure::BudgetExhausted)));
    assert!(decode_lambda_ty_opaque(&large.lambda, &ty).is_none());
    assert!(format_value_capped(&large.value, &ty, MAX_PRINT_NODES).is_none());
    assert!(!reached_by_ty(large.rxm.result, &ty, &large.rxm.heap).contains(&0));
}

#[test]
fn recursive_generic_instantiation_also_bounds_type_depth() {
    let ty = ty_of("enum N<T> { Z, S(N<List<T>>) } let z: N<Nat> = N::Z; z");
    assert!(decode_rxm_ty_reason(&enum_chain(63, 0, false).rxm, &ty).is_ok());
    assert!(matches!(decode_rxm_ty_reason(&enum_chain(64, 0, false).rxm, &ty), Err(DecodeFailure::BudgetExhausted)));
}

/// The root of a type that carries its declarations, as a reader names it.
fn root(ty: &Ty) -> &Ty {
    match ty {
        Ty::WithDefs(_, root) => root,
        other => other,
    }
}

#[test]
fn each_demo_prints_by_its_type_and_formats_to_itself() {
    for &(src, ty, printed) in DEMOS {
        assert_eq!(format(src).as_deref(), Ok(src), "{src} formats to itself");
        let one_line = src.replace('\n', " ");
        assert_eq!(format(&one_line).as_deref(), Ok(src), "{one_line} formats to the demo");
        let got_ty = ty_of(src);
        assert_eq!(show(root(&ground(got_ty.clone()))), ty, "{src}");
        assert!(matches!(got_ty, Ty::WithDefs(..)), "{src}: the result carries the declarations it reaches");
        let v = run(src).unwrap_or_else(|e| panic!("{src} did not run: {e:?}"));
        assert_eq!(format_value_capped(&v, &got_ty, MAX_PRINT_NODES).as_deref(), Some(printed), "{src}");
    }
}

/// `src`'s value read back by type from λ, the register machine and the binary tape, a function held anywhere
/// read as the opaque `<fn>` each leg can report of it.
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
        print(decode_tape_ty_opaque(&tapes, ty, &Binary::default())),
    ]
}

#[test]
fn every_typed_decoder_reads_each_demo_as_the_reference_prints_it() {
    for &(src, _, printed) in DEMOS {
        let ty = ty_of(src);
        for (leg, got) in ["λ", "rxm", "tape"].into_iter().zip(typed_reads(src, &ty)) {
            assert_eq!(got.as_deref(), Some(printed), "{leg} read of {src}");
        }
    }
}

/// A field's argument runs before its cell is built, so its fault is the program's: the reference and the
/// register machine end on its text, and λ, which demands the field when it reads the result, finds no normal
/// form within the cap.
#[test]
fn a_field_s_fault_is_the_program_s_with_its_own_text() {
    let src = "enum Option<T> { None, Some(T) } Option::Some(panic(\"no\"))";
    match run(src) {
        Err(RunError::Runtime(e)) => assert_eq!(e.message, "no", "the reference's text"),
        other => panic!("the reference must fault, got {other:?}"),
    }
    let core = desugar(&parse(src).0.unwrap());
    let RxmRun::Fault(text) = run_rxm(&lower_program(&core).unwrap(), RXM_CAPS) else { panic!("rxm must fault") };
    assert_eq!(text, "no", "the register machine's text");
    assert!(matches!(run_lambda(&core, 20_000), LambdaRun::HitCap), "λ has no value to give");
}

/// `Node(Leaf, 3, Leaf)` built beside a garbage list: the tape lights the node's four cells and each leaf's one,
/// and not the garbage, in either encoding, which is what the TM view shows of a named result.
#[test]
fn a_tree_s_tape_lights_its_own_cells_and_no_others() {
    let src = "enum Tree { Leaf, Node(Tree, Nat, Tree) } let g = [9]; let t = Tree::Node(Tree::Leaf, 3, Tree::Leaf); t";
    let ty = ty_of(src);
    let core = desugar(&parse(src).0.unwrap());
    let (TmRun::Ran { tapes: unary }, _) = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS) else { panic!() };
    let (TmRun::Ran { tapes: binary }, Some(width)) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS) else {
        panic!("{src} did not run on the binary tape")
    };
    // `parse_heap_cells` reads a char machine's HEAP; the symbolic machine's holds two cells a pair.
    // Each tape is read at the width `run_tm_fitted` settled on, as `three_way_oracle.rs` reads it.
    for (tapes, enc) in
        [(unary, Box::new(Unary::default()) as Box<dyn Encoding>), (binary, Box::new(Binary::at(width)))]
    {
        let heap = tapes[redextape_core::tm::HEAP].snapshot().0;
        let all = enc.parse_heap_cells(&heap);
        assert_eq!(all.len(), 7, "the premise: one garbage cell, two leaves and the node's four");
        let lit: usize = result_heap_runs(&tapes, &ty, &*enc)
            .iter()
            .map(|&(from, to)| enc.parse_heap_cells(&heap[from..to]).len())
            .sum();
        assert_eq!(lit, 6, "every cell of the tree, and not the garbage");
        assert!(result_heap_runs(&tapes, &Ty::Nat, &*enc).is_empty(), "read as a number, it lights nothing");
    }
}
