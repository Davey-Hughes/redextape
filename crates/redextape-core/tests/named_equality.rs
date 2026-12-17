//! `==` and `!=` on enums and structs end to end: each demo's value as the reference gives it, the order its
//! operands run in, and how deep a recursive comparison goes on each leg. A comparison of a declared type
//! calls one root `$eq{n}` helper per instantiated type, which compares the tags, then the fields of the
//! variant both share in declaration order, stopping at the first difference. `three_way_oracle.rs`'s
//! `NAMED_EQUALITY_DEMOS` hold the same programs to every leg; this file holds their values.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::desugar::desugar;
use redextape_core::lambda::{LambdaRun, MAX_REDUCTION_STEPS, decode, run_lambda};
use redextape_core::language::{Currying, Language, Options};
use redextape_core::parser::parse;
use redextape_core::tm::{
    Binary, DEFAULT_CAPS as RXM_CAPS, RxmRun, TM_DEFAULT_CAPS, TmRun, Unary, decode_rxm_reason, decode_tape_reason,
    lower_program, run_rxm, run_tm_fitted,
};
use redextape_core::value::Value;
use redextape_core::{RunError, run, run_with};

const OPTION: &str = "enum Option<T> { None, Some(T) } ";

/// Each program and the value it gives, written as a literal the reference runs to the same value.
#[test]
fn each_comparison_answers_by_variant_and_fields() {
    let option = |rest: &str| format!("{OPTION}{rest}");
    let cases = [
        ("enum E { A, B } [E::A == E::A, E::A == E::B, E::A != E::B]".to_string(), "[true, false, true]"),
        (
            "struct P { x: Nat, y: Bool } \
             [P { x: 1, y: true } == P { y: true, x: 1 }, P { x: 1, y: true } == P { x: 1, y: false }]"
                .to_string(),
            "[true, false]",
        ),
        (
            option("[Option::Some(1) == Option::Some(2), Option::Some(1) == Option::None, Option::None == Option::None]"),
            "[false, false, true]",
        ),
        (
            option(
                "(Option::Some(true) == Option::Some(false), \
                 Option::Some(Option::Some(1)) == Option::Some(Option::Some(1)))",
            ),
            "(false, true)",
        ),
        (
            "struct T { v: Nat, kids: List<T> } let t = T { v: 1, kids: [T { v: 2, kids: [] }] }; \
             let u = T { v: 1, kids: [T { v: 3, kids: [] }] }; [t == t, t == u, t != u]"
                .to_string(),
            "[true, false, true]",
        ),
        (
            "enum Even { Z, S(Odd) } enum Odd { S(Even) } let two = Even::S(Odd::S(Even::Z)); \
             [two == two, two == Even::Z]"
                .to_string(),
            "[true, false]",
        ),
        (
            "enum Shape { Circle(Nat), Rect(Nat, Nat), Dot } let s = [Shape::Circle(1), Shape::Rect(1, 2), Shape::Dot]; \
             s == [Shape::Circle(1), Shape::Rect(1, 3), Shape::Dot]"
                .to_string(),
            "false",
        ),
        // The last field alone differs, and a struct of no fields equals itself.
        ("enum V { One(Nat, Bool) } struct U {} [V::One(1, true) == V::One(1, false), U {} == U {}]".to_string(), "[false, true]"),
        (
            "enum Tagged<T> { A, B(Nat) } fn same<T>(a: Tagged<T>, b: Tagged<T>) { a == b } \
             same(Tagged::B(1), Tagged::B(2))"
                .to_string(),
            "false",
        ),
        (option("fn ap(g, x) { g(x) } ap(|o| o == Option::Some(1), Option::Some(1))"), "true"),
        (option("match Option::Some(2) { o if o == Option::Some(2) => 1, _ => 0 }"), "1"),
        // An assertion and a loop condition, now that both can compare.
        (option("let mut o = Option::Some(2); let mut n = 0; while o != Option::None { o = Option::None; n = n + 1; } assert(o == Option::None); n"), "1"),
        // Inside a tuple and beside a string, both directions of a two-variant tag test.
        ("enum E { A(Nat), B(Nat) } [(E::A(1), \"x\") == (E::A(1), \"x\"), (E::B(1), \"x\") == (E::A(1), \"x\"), E::B(2) == E::B(2)]".to_string(), "[true, false, true]"),
    ];
    // Every case is run before any is judged, so a wrong lowering is named at each program it breaks.
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(src, want)| {
            let got = run(src).map_err(|e| format!("{e:?}"));
            (got != Ok(run(want).unwrap())).then(|| format!("{src}\n    got {got:?}, want {want}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// rxML's `=` and `<>` on a generic recursive variant type, the same in both currying modes.
#[test]
fn rxml_compares_variants_with_equals_in_both_modes() {
    let src = "type 'a tree = Leaf | Node of 'a tree * 'a * 'a tree\nlet t = Node (Leaf, 1, Leaf)\n\
               let main = [t = t; t <> t; t = Leaf]";
    for currying in Currying::ALL {
        let options = Options { currying };
        let want = run_with(Language::Ml, options, "let main = [true; false; false]").unwrap();
        assert_eq!(run_with(Language::Ml, options, src).unwrap(), want, "{currying:?}");
    }
}

/// Each operand runs once, left first, before any tag is compared: the left block doubles `n` to 2 and
/// gives `Some(2)`, and the right one makes it 3. Right first would give `(4, false)`, and an operand run
/// again would move `n` further.
#[test]
fn each_operand_runs_once_and_left_first() {
    let src = format!(
        "{OPTION}let mut n = 1; let b = {{ n = n * 2; Option::Some(n) }} == {{ n = n + 1; Option::Some(2) }}; (n, b)"
    );
    assert_eq!(run(&src).unwrap(), run("(3, true)").unwrap());
}

/// `Peano::S` applied `n` times to `Z`, compared with itself.
fn peano(n: usize) -> String {
    format!("enum Peano {{ Z, S(Peano) }} let mut a = Peano::Z; for _i in 0..{n} {{ a = Peano::S(a); }} a == a")
}

/// A helper calls itself once per level of a recursive value, as the list helper does once per item, so
/// depth bounds it as it bounds a list's comparison. At 30 levels every leg but the unary TM, which stops
/// at its step cap, answers `true`. At 1000 the reference stops at its depth limit, λ at its term depth,
/// the unary TM on a number wider than its field and the binary TM at its caps, while the register machine,
/// whose calls need no host stack, still answers. Cranelift's leg is `native_oracle.rs`'s.
#[test]
fn a_recursive_comparison_is_bounded_by_depth_as_a_list_is() {
    let want = Value::Bool(true);
    let src = peano(30);
    assert_eq!(run(&src).unwrap(), want);
    let core = desugar(&parse(&src).0.unwrap());
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("λ gave no value at 30") };
    assert_eq!(decode(&nf, &want), Some(want.clone()), "λ at 30");
    assert!(matches!(run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::HitCap), "unary at 30");
    let (binary, width) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    let TmRun::Ran { tapes } = binary else { panic!("binary at 30: {binary:?}") };
    assert_eq!(decode_tape_reason(&tapes, &want, &Binary::at(width.unwrap())).ok(), Some(want.clone()), "binary at 30");
    let RxmRun::Ran(outcome) = run_rxm(&lower_program(&core).unwrap(), RXM_CAPS) else { panic!("rxm at 30") };
    assert_eq!(decode_rxm_reason(&outcome, &want).ok(), Some(want.clone()), "rxm at 30");

    let src = peano(1000);
    let reference = run(&src);
    assert!(
        matches!(&reference, Err(RunError::Runtime(e)) if e.message.starts_with("evaluation exceeded maximum depth of 700")),
        "reference at 1000: {reference:?}"
    );
    let core = desugar(&parse(&src).0.unwrap());
    assert!(matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::HitCap), "λ at 1000");
    assert!(matches!(run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::Overflow), "unary at 1000");
    assert!(matches!(run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS).0, TmRun::HitCap), "binary at 1000");
    let RxmRun::Ran(outcome) = run_rxm(&lower_program(&core).unwrap(), RXM_CAPS) else { panic!("rxm at 1000") };
    assert_eq!(decode_rxm_reason(&outcome, &want).ok(), Some(want), "rxm at 1000");
}
