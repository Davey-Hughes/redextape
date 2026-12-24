//! Structs end to end: each demo's source as the formatter writes it, its type, its value as the
//! reference prints it, and the typed decoders of λ, the register machine and the tape reading it at
//! the same type. Then evaluation order, the Core a literal, a read and an assignment lower to, the
//! decoders' and the heap walk's reading of a record, each refused program's message and place, and the
//! compiled headers' reading of a record type.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::ast::{Expr, Stmt};
use redextape_core::core::Core;
use redextape_core::desugar::{desugar, desugar_mapped};
use redextape_core::lambda::{LambdaRun, MAX_REDUCTION_STEPS, decode_lambda_ty_opaque, run_lambda};
use redextape_core::parser::parse;
use redextape_core::tm::symbolic::{RegTapes, lower_for, parse_symbolic_nav, print_symbolic};
use redextape_core::tm::{
    Binary, DEFAULT_CAPS as RXM_CAPS, EncodingKind, OptConfig, RxmHeader, RxmRun, TM_DEFAULT_CAPS, TmRun,
    decode_rxm_ty_opaque, decode_tape_ty_opaque, lower_program, parse_rxm_full, parse_tm_full, print_rxm_with,
    print_tm_with, run_rxm, run_tm_described, run_tm_fitted,
};
use redextape_core::ty::{Ty, ground, show};
use redextape_core::typeck::result_type;
use redextape_core::value::{MAX_PRINT_NODES, format_value_capped};
use redextape_core::viewmodel::reached_by_ty;
use redextape_core::{RunError, Severity, analyze, format, run};

/// Each demo in the form the formatter writes it, its type, and its value as the reference prints it.
/// The same programs as `three_way_oracle.rs`'s `RECORD_DEMOS`, there on one line each.
const DEMOS: &[(&str, &str, &str)] = &[
    ("struct P {\n    x: Nat,\n    y: Nat,\n}\nP { x: 1, y: 2 }\n", "P", "P { x: 1, y: 2 }"),
    // Written `y` first, built `x` first: cells in written order would read 21.
    ("struct P {\n    x: Nat,\n    y: Nat,\n}\nlet p = P { y: 2, x: 1 };\np.x * 10 + p.y\n", "Nat", "12"),
    (
        "struct P {\n    x: Nat,\n    y: Nat,\n}\nlet x = 3;\nlet p = P { x, y: 4 };\nP { y: 9, ..p }\n",
        "P",
        "P { x: 3, y: 9 }",
    ),
    (
        "struct P {\n    x: Nat,\n    y: Nat,\n}\nfn mk(n: Nat) -> P {\n    P { x: n, y: n }\n}\nP { y: 7, ..mk(1) }\n",
        "P",
        "P { x: 1, y: 7 }",
    ),
    (
        "struct P {\n    x: Nat,\n    y: Nat,\n}\nlet mut c = P { x: 0, y: 0 };\nwhile c.x < 5 {\n    c.x = c.x + 1;\n    c.y = c.y + c.x;\n}\nc\n",
        "P",
        "P { x: 5, y: 15 }",
    ),
    // The projection reads through `$head` and `$tail`, which a user's `head` and `tail` cannot shadow.
    (
        "struct P {\n    x: Nat,\n    y: Nat,\n}\nfn head(x) {\n    x + 1\n}\nfn tail(x) {\n    x\n}\nP { x: 1, y: 2 }.y\n",
        "Nat",
        "2",
    ),
    (
        "struct P {\n    x: Nat,\n    y: Nat,\n}\nlet mut c = P { x: 1, y: 0 };\nc.x += 4;\nc.x *= 3;\nc.x\n",
        "Nat",
        "15",
    ),
    (
        "struct Pair<A, B> {\n    a: A,\n    b: B,\n}\nfn swap<A, B>(p: Pair<A, B>) -> Pair<B, A> {\n    Pair { a: p.b, b: p.a }\n}\nswap(Pair { a: 1, b: [true] })\n",
        "Pair<List<Bool>, Int>",
        "Pair { a: [true], b: 1 }",
    ),
    // A copy keeps the old fields after the original's path is assigned.
    (
        "struct In {\n    v: Nat,\n}\nstruct Out {\n    i: In,\n    w: Bool,\n}\nlet mut o = Out { i: In { v: 1 }, w: true };\nlet before = o;\no.i.v = 7;\n(before.i.v, o)\n",
        "(Nat, Out)",
        "(1, Out { i: In { v: 7 }, w: true })",
    ),
    (
        "struct T {\n    v: Nat,\n    kids: List<T>,\n}\nlet t = T { v: 1, kids: [T { v: 2, kids: [] }] };\n(t.v + head(t.kids).v, t)\n",
        "(Nat, T)",
        "(3, T { v: 1, kids: [T { v: 2, kids: [] }] })",
    ),
    // The closure's parameter learns `P` from the receiver before its body reads `p.x`.
    (
        "struct P {\n    x: Nat,\n    y: Nat,\n}\n[P { x: 1, y: 2 }, P { x: 3, y: 4 }].map(|p| p.x)\n",
        "List<Nat>",
        "[1, 3]",
    ),
];

fn ty_of(src: &str) -> Ty {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors in {src:?}: {ds:?}");
    result_type(&prog.unwrap()).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"))
}

fn printed(src: &str) -> String {
    let v = run(src).unwrap_or_else(|e| panic!("{src} did not run: {e:?}"));
    format_value_capped(&v, &ty_of(src), MAX_PRINT_NODES).unwrap()
}

#[test]
fn each_demo_prints_by_its_type_and_formats_to_itself() {
    for &(src, ty, want) in DEMOS {
        assert_eq!(format(src).as_deref(), Ok(src), "{src} formats to itself");
        let one_line = src.replace('\n', " ");
        assert_eq!(format(&one_line).as_deref(), Ok(src), "{one_line} formats to the demo");
        assert_eq!(show(&ground(ty_of(src))), ty, "{src}");
        assert_eq!(printed(src), want, "{src}");
    }
}

fn nf_of(src: &str) -> redextape_core::lambda::LambdaTerm {
    let core = desugar(&parse(src).0.unwrap());
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("{src} did not reduce") };
    nf
}

fn rxm_of(src: &str) -> redextape_core::tm::RxmOutcome {
    let program = lower_program(&desugar(&parse(src).0.unwrap())).unwrap_or_else(|e| panic!("{src}: {e:?}"));
    let RxmRun::Ran(outcome) = run_rxm(&program, RXM_CAPS) else { panic!("{src} did not halt on rxm") };
    outcome
}

/// `src`'s value read back at `ty` from λ, the register machine and the binary tape.
fn typed_reads(src: &str, ty: &Ty) -> [Option<String>; 3] {
    let [rxm, tape] = machine_reads(src, ty);
    let lambda = decode_lambda_ty_opaque(&nf_of(src), ty).and_then(|v| format_value_capped(&v, ty, MAX_PRINT_NODES));
    [lambda, rxm, tape]
}

/// `src`'s value read back at `ty` from the register machine and the binary tape.
fn machine_reads(src: &str, ty: &Ty) -> [Option<String>; 2] {
    let core = desugar(&parse(src).0.unwrap());
    let (TmRun::Ran { tapes }, Some(_)) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS) else {
        panic!("{src} did not run on the tape")
    };
    let print = |v: Option<redextape_core::value::Value>| v.and_then(|v| format_value_capped(&v, ty, MAX_PRINT_NODES));
    [print(decode_rxm_ty_opaque(&rxm_of(src), ty)), print(decode_tape_ty_opaque(&tapes, ty, &Binary::default()))]
}

#[test]
fn every_typed_decoder_reads_each_demo_as_the_reference_prints_it() {
    for &(src, _, want) in DEMOS {
        for (leg, got) in ["λ", "rxm", "tape"].into_iter().zip(typed_reads(src, &ty_of(src))) {
            assert_eq!(got.as_deref(), Some(want), "{leg} read of {src}");
        }
    }
}

#[test]
fn typed_decoders_follow_mutually_recursive_enum_and_struct_fields() {
    let src = "struct Link<T> { next: Chain<T> } enum Chain<T> { End(T), Next(Link<T>) } \
               Chain::Next(Link { next: Chain::End(true) })";
    let want = "Next(Link { next: End(true) })";
    assert_eq!(printed(src), want);
    for (leg, got) in ["λ", "rxm", "tape"].into_iter().zip(typed_reads(src, &ty_of(src))) {
        assert_eq!(got.as_deref(), Some(want), "{leg}");
    }
}

#[test]
fn recursive_generic_field_reads_stop_before_types_grow_too_large() {
    let source = |steps: usize| {
        format!("struct R<T> {{ next: R<(T, T)> }} fn f(r: R<Nat>) {{ r{}; 0 }} 0", ".next".repeat(steps))
    };
    assert!(result_type(&parse(&source(3)).0.unwrap()).is_ok());
    let src = source(15);
    let errors = result_type(&parse(&src).0.unwrap()).expect_err("the field expansion exceeds its type budget");
    assert!(
        errors.iter().any(|d| {
            d.message == "type of field `next` exceeds the field type expansion limit"
                && &src[d.span.start..d.span.end] == "next"
        }),
        "{errors:?}"
    );
}

#[test]
fn generic_calls_cannot_expand_a_type_past_the_inference_limit() {
    let source = |prefix: &str, receiver: &str, steps: usize| {
        format!("{prefix} fn f(r: {receiver}) {{ {}r{}; 0 }} 0", "next(".repeat(steps), ")".repeat(steps))
    };
    for (prefix, receiver) in [
        ("struct R<T> { xs: List<R<(T, T)>> } fn next<T>(r: R<T>) -> R<(T, T)> { head(r.xs) }", "R<Nat>"),
        ("fn next<T>(x: T) -> (T, T) { (x, x) }", "Nat"),
    ] {
        assert!(result_type(&parse(&source(prefix, receiver, 3)).0.unwrap()).is_ok());
        let src = source(prefix, receiver, 16);
        let errors = result_type(&parse(&src).0.unwrap()).expect_err("repeated calls exceed the expansion limit");
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].message, "inferred type exceeds the type expansion limit");
        assert!(src[errors[0].span.start..errors[0].span.end].starts_with("next("), "{errors:?}");
    }
}

#[test]
fn generic_struct_results_still_supply_closure_types() {
    let src = "struct P<T> { value: T } fn wrap<T>(x: T) -> P<T> { P { value: x } } \
               fn apply<T, U>(x: T, f: fn(T) -> U) -> U { f(x) } \
               apply(wrap(wrap(3)), |p| p.value.value + 1)";
    assert_eq!(printed(src), "4");
}

fn big_callback_argument_type() -> String {
    let row = vec!["List<List<Nat>>"; 53].join(", ");
    let row = format!("({row})");
    let big = vec![row.as_str(); 53].join(", ");
    format!("({big})")
}

#[test]
fn closure_context_accepts_two_large_in_budget_argument_types() {
    let big = big_callback_argument_type();
    for parameters in ["<T>(x: (BIG, T)", "<A, T>(x: (A, T)"] {
        let source = format!(
            "struct P {{ v: Nat }} fn apply{parameters}, f: fn(T) -> Nat) -> Nat {{ 0 }}
             fn use(y: BIG) -> Nat {{ apply((y, P {{ v: 1 }}), |p| p.v) }} 0"
        )
        .replace("BIG", &big);
        let program = parse(&source).0.unwrap();
        assert_eq!(result_type(&program).unwrap(), Ty::Int);
    }
}

#[test]
fn a_provisional_binding_cannot_expand_a_later_operand_past_the_limit() {
    let big = big_callback_argument_type();
    let source = format!(
        "struct P {{ v: Nat }}
         fn apply<A, T>(x: (A, (A, A), T), f: fn(T) -> Nat) -> Nat {{ 0 }}
         fn use(y: {big}) -> Nat {{ apply((y, head([]), P {{ v: 1 }}), |p| p.v) }} 0"
    );
    let program = parse(&source).0.unwrap();
    let errors = result_type(&program).expect_err("the provisional pair exceeds the type expansion limit");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].message, "inferred type exceeds the type expansion limit");
    assert!(source[errors[0].span.start..errors[0].span.end].starts_with("apply("));
}

#[test]
fn struct_field_stores_can_write_parameters_and_mutable_locals() {
    let structs = "struct P { x: Nat } ";
    for body in [
        "fn set(p: P) { p.x = 2; p } set(P { x: 1 })",
        "let set = |p: P| { p.x = 2; p }; set(P { x: 1 })",
        "let mut p = P { x: 1 }; p.x = 2; p",
    ] {
        let src = format!("{structs}{body}");
        assert_eq!(printed(&src), "P { x: 2 }", "{src}");
    }
    let src = format!("{structs}let p = P {{ x: 1 }}; p.x = 2; p");
    let errors = result_type(&parse(&src).0.unwrap()).expect_err("local must be mutable");
    assert_eq!(errors[0].message, "cannot assign to immutable variable `p`");
}

#[test]
fn closure_arguments_learn_field_types_from_earlier_arguments_only() {
    let decl = "struct P { x: Nat } ";
    let accepted = format!(
        "{decl}fn twice<T>(p: T, f: fn(T) -> T) -> T {{ f(f(p)) }} \
                           twice(P {{ x: 1 }}, |p| P {{ x: p.x + 1 }})"
    );
    assert_eq!(printed(&accepted), "P { x: 3 }");
    let rejected = format!(
        "{decl}fn twice<T>(f: fn(T) -> T, p: T) -> T {{ f(f(p)) }} \
                           twice(|p| P {{ x: p.x + 1 }}, P {{ x: 1 }})"
    );
    let errors = result_type(&parse(&rejected).0.unwrap()).expect_err("the following argument is not in scope yet");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].message, "the type of this value must be known here to read field `x`; add a type annotation");
}

#[test]
fn a_closure_body_can_use_a_bare_struct_literal_inside_a_match_head() {
    assert_eq!(printed("struct P { x: Nat } match || P { x: 1 } { _ => 0 }"), "0");
    assert_eq!(printed("struct P { x: Nat } match |p||q| p + P { x: 1 }.x { _ => 0 }"), "0");
}

/// Fields run in the order written, then the base, whatever the declaration's order; a field read
/// before a later one assigns its variable keeps the value it read. Each assigns a variable inside a
/// nested block, which λ does not lower, so the machines read them and λ does not.
const ORDER_DEMOS: &[(&str, &str)] = &[
    ("struct P { x: Nat, y: Nat } let mut n = 1; P { y: n, x: { n = 5; n } }", "P { x: 5, y: 1 }"),
    ("struct P { x: Nat, y: Nat } let mut n = 1; P { y: { n = 5; n }, x: n }", "P { x: 5, y: 5 }"),
    (
        "struct P { x: Nat, y: Nat } let mut b = P { x: 1, y: 2 }; P { y: { b = P { x: 7, y: 8 }; 0 }, ..b }",
        "P { x: 7, y: 0 }",
    ),
    // An assignment runs its right side first, then reads the root it rebuilds.
    (
        "struct P { x: Nat, y: Nat } let mut c = P { x: 1, y: 0 }; c.x += { c = P { x: 10, y: 20 }; 1 }; c",
        "P { x: 11, y: 20 }",
    ),
    (
        "struct P { x: Nat, y: Nat } let mut c = P { x: 1, y: 0 }; c.y = { c = P { x: 7, y: 7 }; 1 }; c",
        "P { x: 7, y: 1 }",
    ),
    (
        "struct In { v: Nat, u: Nat } struct Out { i: In, w: Bool } let mut o = Out { i: In { v: 1, u: 2 }, w: true }; \
         o.i.u = 7; o.i.v += 3; o.w = false; o",
        "Out { i: In { v: 4, u: 7 }, w: false }",
    ),
];

#[test]
fn fields_run_in_written_order_and_assignments_read_the_root_after_their_value() {
    for &(src, want) in ORDER_DEMOS {
        assert_eq!(printed(src), want, "{src}");
        let ty = ty_of(src);
        for (leg, got) in ["rxm", "tape"].into_iter().zip(machine_reads(src, &ty)) {
            assert_eq!(got.as_deref(), Some(want), "{leg} read of {src}");
        }
    }
}

/// Written order faults on the first field written, `y`'s `head`; declaration order would fault on
/// `x`'s division first.
#[test]
fn a_literal_faults_on_the_first_field_written() {
    let src = "struct P { x: Nat, y: Nat } P { y: head([]), x: 1 / 0 }";
    let Err(RunError::Runtime(e)) = run(src) else { panic!("{src} must fault") };
    assert_eq!(e.message, "head of empty list");
}

/// How many times `name` is read in `core`.
fn count_var(core: &Core, name: &str) -> usize {
    let mut n = 0;
    let mut stack = vec![core];
    while let Some(c) = stack.pop() {
        if matches!(c, Core::Var(_, v) if v == name) {
            n += 1;
        }
        c.for_each_child(&mut |k| stack.push(k));
    }
    n
}

/// A 64-field declaration, its literal of zeros bound as `b`, and `rest`.
fn wide(rest: &str) -> String {
    let fields: Vec<String> = (0..64).map(|i| format!("f{i}: Nat")).collect();
    let zeros: Vec<String> = (0..64).map(|i| format!("f{i}: 0")).collect();
    format!("struct B {{ {} }} let mut b = B {{ {} }}; {rest}", fields.join(", "), zeros.join(", "))
}

/// The fields an update or an assignment keeps are read down one shared spine: one `$tail` per step,
/// so 63 to keep fields 1 to 63, and 62 to keep fields 0 to 62, the overwritten field never read.
/// Independent chains would take 1 + 2 + … + 63.
#[test]
fn kept_fields_are_read_down_one_shared_spine() {
    for (rest, tails, want) in [("B { f0: 1, ..b }.f63", 63 + 63, "0"), ("b.f63 = 1; b.f63", 62 + 63, "1")] {
        let src = wide(rest);
        // The final read takes 63 steps of its own.
        assert_eq!(count_var(&desugar(&parse(&src).0.unwrap()), "$tail"), tails, "{rest}");
        assert_eq!(printed(&src), want, "{rest}");
    }
}

/// In demo 6 the projection lowers to `$tail` then `$head` at the projection's span, not to the
/// program's own `head` and `tail`.
#[test]
fn a_projection_reads_through_the_hidden_builtins_at_its_own_span() {
    let src = DEMOS[5].0;
    let (core, spans) = desugar_mapped(&parse(src).0.unwrap());
    let by_id: std::collections::BTreeMap<_, _> = spans.into_iter().collect();
    let at = "P { x: 1, y: 2 }.y";
    let mut seen = Vec::new();
    let mut stack = vec![&core];
    while let Some(c) = stack.pop() {
        if let Core::Apply(_, callee, _) = c
            && let Core::Var(_, name) = callee.as_ref()
        {
            let span = by_id[&c.id()];
            if &src[span.start..span.end] == at {
                seen.push(name.as_str());
            }
        }
        c.for_each_child(&mut |k| stack.push(k));
    }
    seen.sort_unstable();
    assert_eq!(seen, ["$head", "$tail"]);
}

/// A function field prints as `<fn>`, a struct with no fields as `U {}`, through the reference and
/// every typed decoder.
#[test]
fn a_function_field_and_an_empty_struct_print_as_the_reference_prints_them() {
    let src = "struct F { f: fn(Nat) -> Nat, n: Nat } struct U {} (F { f: |x| x + 1, n: 2 }, U {})";
    let want = "(F { f: <fn>, n: 2 }, U {})";
    assert_eq!(printed(src), want);
    for (leg, got) in ["λ", "rxm", "tape"].into_iter().zip(typed_reads(src, &ty_of(src))) {
        assert_eq!(got.as_deref(), Some(want), "{leg} read of {src}");
    }
}

/// λ and the register machine read a record only from a list of exactly its fields: the two cells of
/// `(1, [])` are a `T`, the three of `(1, [], 5)` are not.
#[test]
fn a_record_is_read_only_from_a_list_of_exactly_its_fields() {
    let t = ty_of("struct T { v: Int, kids: List<T> } T { v: 1, kids: [] }");
    let print = |v: Option<redextape_core::value::Value>| v.and_then(|v| format_value_capped(&v, &t, MAX_PRINT_NODES));
    for (src, want) in [("(1, [])", Some("T { v: 1, kids: [] }")), ("(1, [], 5)", None), ("(1,)", None)] {
        if src == "(1,)" {
            // One cell short: a list of one.
            let src = "[1]";
            assert_eq!(print(decode_lambda_ty_opaque(&nf_of(src), &t)), None, "λ read of {src}");
            assert_eq!(print(decode_rxm_ty_opaque(&rxm_of(src), &t)), None, "rxm read of {src}");
            continue;
        }
        assert_eq!(print(decode_lambda_ty_opaque(&nf_of(src), &t)).as_deref(), want, "λ read of {src}");
        assert_eq!(print(decode_rxm_ty_opaque(&rxm_of(src), &t)).as_deref(), want, "rxm read of {src}");
    }
}

/// The heap walk follows a field's value only where the field's own type is a pointer: `n` and `v`
/// below hold 6, the address of a cell nothing reaches.
#[test]
fn the_heap_walk_follows_each_field_at_its_own_type() {
    // In { v: 7 } at 1; Out { i: In, n: 6 } at 2 and 3; an unrelated cell at 4.
    let out = ty_of("struct In { v: Nat } struct Out { i: In, n: Nat } Out { i: In { v: 7 }, n: 6 }");
    let cells = [(7, 0), (1, 3), (4, 0), (99, 0)];
    assert_eq!(reached_by_ty(2, &out, &cells), [0, 1, 2].into_iter().collect());
    // T { v: 6, kids: [] } at 1 and 2; its list at 3; T { v: 6, kids: [that] } at 4 and 5; unrelated 6.
    let t = ty_of("struct T { v: Int, kids: List<T> } T { v: 1, kids: [] }");
    let cells = [(6, 2), (0, 0), (1, 0), (6, 5), (3, 0), (99, 0)];
    assert_eq!(reached_by_ty(4, &t, &cells), [0, 1, 2, 3, 4].into_iter().collect());
}

/// Each refused program, its one error and the text the error sits on.
const ERROR_DEMOS: &[(&str, &str, &str)] = &[
    ("struct P { x: Nat } struct P { y: Nat } 0", "the type `P` is declared twice", "P"),
    ("enum P { V } struct P { x: Nat } 0", "the type `P` is declared twice", "P"),
    ("struct P { x: Nat } enum P { V } 0", "the type `P` is declared twice", "P"),
    ("struct List { x: Nat } 0", "`List` is a built-in type and cannot be declared", "List"),
    // The header-name guard, at source type checking: a compiled header reads `Unit` as its own.
    ("struct Unit { x: Nat } 0", "`Unit` is reserved by compiled headers", "Unit"),
    ("fn f() { struct P { x: Nat } 0 } f()", "a type declaration must be at the top level of the program", "P"),
    ("Foo { x: 1 }", "unknown type `Foo`", "Foo"),
    ("Nat { x: 1 }", "`Nat` is not a record type", "Nat"),
    ("struct P { x: Nat } P::A", "`P` has no variant `A`", "A"),
    ("enum Option { None } Option {}", "`Option` is not a record type", "Option"),
    ("struct P { x: Nat } P { x: 1 }.z", "`P` has no field `z`", "z"),
    (
        "struct P { x: Nat } 1.x",
        "the type of this value must be known here to read field `x`; add a type annotation",
        "x",
    ),
    ("struct P { x: Nat, y: Nat } P { x: 1 }", "missing field `y` in `P`", "P"),
    ("struct P { x: Nat } P { x: 1, x: 2 }", "field `x` is given twice", "x"),
    ("struct P { x: Nat, x: Nat } 0", "field `x` is declared twice", "x"),
    ("struct P { x: _ } 0", "a field's type must be written out in full: `_` is not allowed here", "_"),
    ("struct P<T> { x: T } let p: P = P { x: 1 }; 0", "`P` takes 1 type argument, found 0", "P"),
    ("struct P { x: Nat } P { x: 1, ..2 }", "type mismatch: expected `P`, found `{integer}`", "2"),
    ("let mut t = (1, 2); t.0 = 3; t", "a tuple part cannot be assigned", "0"),
    ("struct P { x: Nat } let p = P { x: 1 }; p.x = 2; p", "cannot assign to immutable variable `p`", "p.x = 2;"),
    (
        "struct P { f: fn(Nat) -> Nat } let p = P { f: |x| x }; p.f(1)",
        "unbound variable `f`; to call the function in field `f`, write `(p.f)(…)`",
        "p.f(1)",
    ),
    (
        "struct P { f: fn(Nat) -> Nat } let p = P { f: |x| x }; p == p",
        "cannot compare values of type `P` with `==`: it holds a value of type `(Nat) -> Nat`",
        "p == p",
    ),
    // Fields resolve from what is known when they are read: a closure's parameter is not yet a `P`.
    (
        "struct P { x: Nat } let f = |p| p.x; 0",
        "the type of this value must be known here to read field `x`; add a type annotation",
        "x",
    ),
    // In each head a struct literal is refused once, and the body after it still parses.
    ("struct P { x: Nat } if P { x: 1 }.x == 1 { 1 } else { 0 }", HEAD, "P {"),
    ("struct P { x: Nat } if false { 0 } else if P { x: 1 }.x == 1 { 1 } else { 0 }", HEAD, "P {"),
    ("struct P { x: Nat } while P { x: 1 }.x == 0 { } 0", HEAD, "P {"),
    ("struct P { x: Nat } for i in P { ..P { x: 1 } }.x..2 { } 0", HEAD, "P {"),
    ("struct Q { xs: List<Nat> } for v in Q { xs: [1] }.xs { } 0", HEAD, "Q {"),
    ("struct P { x: Nat } let x = 1; match P { x, }.x { _ => 0 }", HEAD, "P {"),
];

const HEAD: &str = "a struct literal is not allowed here; wrap it in parentheses";

#[test]
fn each_refused_program_names_what_is_wrong_where() {
    for &(src, message, at) in ERROR_DEMOS {
        let errors: Vec<_> = analyze(src).diagnostics.into_iter().filter(|d| d.severity == Severity::Error).collect();
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        assert_eq!(errors[0].message, message, "{src}");
        let span = errors[0].span;
        assert_eq!(&src[span.start..span.end], at, "{src}: {span:?}");
    }
}

/// What the refusals above leave working: a parenthesized literal in a head, an annotated closure
/// parameter, and a path assignment, whose root is read and assigned, so nothing is warned.
#[test]
fn what_the_refusals_leave_working_runs_without_a_diagnostic() {
    for (src, want) in [
        ("struct P { x: Nat } if (P { x: 1 }).x == 1 { 1 } else { 0 }", "1"),
        ("struct P { x: Nat } let f = |p: P| p.x; f(P { x: 4 })", "4"),
        ("struct P { x: Nat } let mut p = P { x: 1 }; p.x = 2; 0", "0"),
        ("struct P { x: Nat } P { x: 1 } == P { x: 1 }", "true"),
    ] {
        assert_eq!(analyze(src).diagnostics, vec![], "{src}");
        assert_eq!(printed(src), want, "{src}");
        let formatted = format(src).unwrap();
        assert_eq!(format(&formatted).as_ref(), Ok(&formatted), "{src}");
        assert_eq!(formatted.contains("if (P { x: 1 }).x == 1"), src.contains("if ("), "{src}: {formatted}");
    }
}

/// Every form's spans, by the text each covers; `(p.f)(1)` calls the field and `p.f(1)` the method. A
/// call's span starts where its callee's does, inside the parentheses, as for any grouped callee.
#[test]
fn each_form_spans_what_it_was_written_as() {
    let src = "struct P<T> { x: Nat, f: fn(Nat) -> T }\nlet mut p = P { x: 1, f: |n| n };\nlet x = 2;\n\
               p.x += (p.f)(1);\nP { x, ..p }.f(x)";
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "{ds:?}");
    let block = prog.unwrap().block;
    let text = |s: redextape_core::span::Span| &src[s.start..s.end];
    let Stmt::RecordType { name, name_span, fields, span, .. } = &block.stmts[0] else {
        panic!("{:?}", block.stmts[0])
    };
    assert_eq!((name.as_str(), text(*name_span), text(*span)), ("P", "P", "struct P<T> { x: Nat, f: fn(Nat) -> T }"));
    assert_eq!(fields.iter().map(|f| text(f.span)).collect::<Vec<_>>(), ["x", "f"]);
    let Stmt::Let { value: Expr::RecordLit { name_span, fields, base: None, span, .. }, .. } = &block.stmts[1] else {
        panic!("{:?}", block.stmts[1])
    };
    assert_eq!((text(*name_span), text(*span)), ("P", "P { x: 1, f: |n| n }"));
    assert_eq!(
        fields.iter().map(|f| (text(f.name_span), f.shorthand)).collect::<Vec<_>>(),
        [("x", false), ("f", false)]
    );
    let Stmt::Assign { target, path, value, target_span, span, .. } = &block.stmts[3] else {
        panic!("{:?}", block.stmts[3])
    };
    assert_eq!((target.as_str(), text(*target_span), text(*span)), ("p", "p", "p.x += (p.f)(1);"));
    assert_eq!(path.iter().map(|f| text(f.span)).collect::<Vec<_>>(), ["x"]);
    let Expr::Call { callee, span, .. } = value else { panic!("{value:?}") };
    let Expr::Field { name, name_span, span: field_span, .. } = callee.as_ref() else { panic!("{callee:?}") };
    assert_eq!((name.as_str(), text(*name_span), text(*field_span), text(*span)), ("f", "f", "p.f", "p.f)(1)"));
    let Some(Expr::Method { recv, name, name_span, span, .. }) = block.tail.as_deref() else {
        panic!("{:?}", block.tail)
    };
    assert_eq!((name.as_str(), text(*name_span), text(*span)), ("f", "f", "P { x, ..p }.f(x)"));
    let Expr::RecordLit { fields, base: Some(base), span, .. } = recv.as_ref() else { panic!("{recv:?}") };
    assert_eq!((text(*span), text(base.span())), ("P { x, ..p }", "p"));
    assert_eq!(
        fields.iter().map(|f| (text(f.name_span), text(f.value.span()), f.shorthand)).collect::<Vec<_>>(),
        [("x", "x", true)]
    );
}

/// A compiled header names a record result and carries its declarations, so `.rxm` and `.tm` files read
/// back at the type the source checked to: a two-parameter instance and a type that holds itself.
#[test]
fn rxm_and_tm_headers_read_a_record_type_back() {
    for (src, want) in [
        ("struct Pair<A, B> { a: A, b: B } Pair { a: 1, b: true }", "Pair<Int, Bool>"),
        ("struct T { v: Nat, kids: List<T> } T { v: 1, kids: [T { v: 2, kids: [] }] }", "T"),
        ("struct Empty {} Empty {}", "Empty"),
    ] {
        let prog = parse(src).0.unwrap();
        let (core, ty) = (desugar(&prog), result_type(&prog).unwrap());
        assert_eq!(show(&ty), want);
        let header = RxmHeader::for_type(&ty).expect("headered");
        let doc = parse_rxm_full(&print_rxm_with(&lower_program(&core).unwrap(), &header));
        assert_eq!(doc.diagnostics, vec![], "{src}");
        assert_eq!(doc.header.map(|h| h.result), Some(ty.clone()), ".rxm of {src}");
        for kind in [EncodingKind::Unary, EncodingKind::Binary] {
            let d = run_tm_described(&core, kind, ty.clone(), TM_DEFAULT_CAPS).unwrap();
            let doc = parse_tm_full(&print_tm_with(&d.machine, &d.header));
            assert_eq!(doc.diagnostics, vec![], "{src}");
            assert_eq!(doc.header, Some(d.header), ".tm ({kind:?}) of {src}");
        }
        let program = lower_program(&core).unwrap();
        let symbolic = lower_for(&program, OptConfig::default(), RegTapes::Auto).unwrap().unwrap();
        let (doc, _) = parse_symbolic_nav(&print_symbolic(&symbolic.machine, &ty));
        assert_eq!(doc.diagnostics, vec![], "{src}");
        assert_eq!(doc.result, Some(ty), "symbolic .tm of {src}");
    }
}

#[test]
fn compiled_headers_require_a_field_before_a_record_trailing_comma() {
    let src = "struct Empty {} Empty {}";
    let program = parse(src).0.unwrap();
    let ty = result_type(&program).unwrap();
    let core = desugar(&program);
    let rxm = print_rxm_with(&lower_program(&core).unwrap(), &RxmHeader::for_type(&ty).unwrap());
    let tm = run_tm_described(&core, EncodingKind::Binary, ty, TM_DEFAULT_CAPS).unwrap();
    let tm = print_tm_with(&tm.machine, &tm.header);
    for (text, parse_diagnostics) in [
        (rxm, (|text| parse_rxm_full(text).diagnostics) as fn(&str) -> _),
        (tm, |text| parse_tm_full(text).diagnostics),
    ] {
        assert!(text.contains("struct Empty {}"));
        assert!(parse_diagnostics(&text).is_empty());
        let malformed = text.replace("struct Empty {}", "struct Empty {,}");
        assert!(!parse_diagnostics(&malformed).is_empty(), "{malformed}");
    }
}

/// A called field keeps the parentheses that make it a call of the field and not a method call, at any
/// depth of path; a method on a field needs none.
#[test]
fn a_called_field_keeps_its_parentheses_when_formatted() {
    let decls = "struct Q {\n    f: fn(Nat) -> Nat,\n}\nstruct P {\n    q: Q,\n    f: fn(Nat) -> Nat,\n}\n";
    let lets = "let p = P { q: Q { f: |x| x + 1 }, f: |x| x * 2 };\n";
    for (tail, value) in [("(p.f)(3) + (p.q.f)(3)\n", "10"), ("[(p.f)(1)].len()\n", "1")] {
        let src = format!("{decls}{lets}{tail}");
        assert_eq!(format(&src).as_deref(), Ok(src.as_str()), "{src}");
        assert_eq!(printed(&src), value, "{src}");
    }
}
