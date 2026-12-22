//! Part of the backend oracle (spec §12.1): the reference tree-walker and the genuine multi-tape TM
//! agree on straight-line, branching, call and list programs. Also carries the intermediate
//! `rxm-interp == TM` oracle (a disagreement localizes to rxm->TM lowering) and cap-equivalence. The
//! full `reference == lambda == TM` is `three_way_oracle.rs`. Every demo below runs under BOTH `Unary`
//! and `Binary` (`assert_tm_agrees`/`assert_rxm_interp_matches_tm` take `enc: &dyn Encoding` and each
//! test calls the body twice), so this file's two legs (reference==TM, rxm-interp==TM) both cover the
//! binary TM too.
//!
//! Both helpers use `run_tm_fitted` and decode with `enc.at_width(width)` at the width
//! the fit actually settled on. Both decoders are structural (`binary.rs`, "Reading a tape back"), so
//! any instance would do.
//!
//! Threading the fitted width is a convention, not a requirement: it keeps `at_width` on the executed
//! path rather than leaving it to the width-equivalence suite alone.

// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::desugar::desugar;
use redextape_core::parser::parse;
use redextape_core::tm::{
    Binary, DEFAULT_CAPS as RXM_CAPS, Encoding, RxmRun, TM_DEFAULT_CAPS, TmRun, Unary, decode_rxm_reason,
    decode_tape_reason, lower_rxm, run_rxm, run_tm_at, run_tm_fitted,
};
use redextape_core::{RunError, run};

/// The reference result and the TM's decoded final tape must agree (guided by the reference value's
/// type). A reference runtime fault/cap corresponds to a TM cap. `enc` selects which encoding drives
/// this run (`Unary` or `Binary`), so this localizer covers both TM legs of the four-way oracle.
fn assert_tm_agrees(src: &str, enc: &dyn Encoding) {
    let reference = run(src);
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let core = desugar(&prog.unwrap());
    let (outcome, width) = run_tm_fitted(&core, enc, TM_DEFAULT_CAPS);
    match (reference, outcome) {
        (Ok(rv), TmRun::Ran { tapes }) => {
            let fitted = enc.at_width(width.unwrap_or(64));
            assert_eq!(
                decode_tape_reason(&tapes, &rv, &*fitted).ok(),
                Some(rv.clone()),
                "reference vs TM disagree for: {src}"
            );
        }
        (Err(RunError::Runtime(_)), TmRun::HitCap) => {}
        (r, t) => panic!("oracle mismatch for {src}:\n  reference={r:?}\n  tm={t:?}"),
    }
}

/// The intermediate oracle: the rxm interpreter and the TM sim decode to the same value. Localizes a
/// disagreement to rxm->TM lowering (the reference==rxm link is proven in `rxm_oracle.rs`). `enc`
/// selects which encoding drives the TM leg.
fn assert_rxm_interp_matches_tm(src: &str, enc: &dyn Encoding) {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let core = desugar(&prog.unwrap());
    let reference = run(src).expect("control-flow demos run to a value");
    let program = lower_rxm(&core).expect("lowering to rxm succeeds");
    let rxm = match run_rxm(&program, RXM_CAPS) {
        RxmRun::Ran(o) => decode_rxm_reason(&o, &reference).unwrap_or_else(|e| panic!("rxm decode: {e:?}")),
        other => panic!("rxm did not run for {src}: {other:?}"),
    };
    let (outcome, width) = run_tm_fitted(&core, enc, TM_DEFAULT_CAPS);
    let tm = match outcome {
        TmRun::Ran { tapes } => {
            let fitted = enc.at_width(width.unwrap_or(64));
            decode_tape_reason(&tapes, &reference, &*fitted).unwrap_or_else(|e| panic!("tm decode: {e:?}"))
        }
        other => panic!("tm did not run for {src}: {other:?}"),
    };
    assert_eq!(rxm, tm, "rxm-interp vs TM disagree for: {src}");
}

/// The control-flow demo subset: arithmetic, a difference below zero on `Int` and on `Nat`, comparisons, if,
/// let/let mut, assign, while, seq.
/// No `call`/`ret`, no list/heap ops. Values stay well under MAX_FIELD_WIDTH.
const CONTROL_FLOW_DEMOS: &[&str] = &[
    "1 + 2 * 3",
    "3 - 5",
    "let a: Nat = 3; a - 5",
    "if 2 > 1 { 10 } else { 20 }",
    "if 1 == 2 { 10 } else { 20 }",
    "let x: Nat = 40; x + 2",
    "let x = 1; let y = x + x; y * 3",
    "let mut x = 1; x = x + 10; x = x * 2; x",
    "let mut n = 4; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc",
    // Latent-trap program: an immutable `let` shadowing a mutable variable.
    "let mut x = 1; x = x + 1; let x = x + 10; x",
];

#[test]
fn tm_agrees_with_reference_on_control_flow_demos() {
    for src in CONTROL_FLOW_DEMOS {
        assert_tm_agrees(src, &Unary::default());
        assert_tm_agrees(src, &Binary::default());
    }
}

#[test]
fn rxm_interp_matches_tm_on_control_flow_demos() {
    for src in CONTROL_FLOW_DEMOS {
        assert_rxm_interp_matches_tm(src, &Unary::default());
        assert_rxm_interp_matches_tm(src, &Binary::default());
    }
}

/// The call/recursion demo subset: named-fn calls, recursion, a directly-applied lambda, and a `fn`
/// inside a mutation region (a latent trap). NO list/heap ops. Values « 64.
///
/// Unary recursion is step-heavy (`Call`/`Ret` save/restore a whole frame per level, and each frame op
/// is many TM steps), but these fit `TM_DEFAULT_CAPS` (5,000,000 steps/cells), so
/// `assert_tm_agrees`/`assert_rxm_interp_matches_tm` are used unmodified — no raised-cap variant needed.
const CALL_DEMOS: &[&str] = &[
    "let add1 = |x: Nat| x + 1; add1(41)",
    "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)",
    "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(4)",
    "fn add1(x) { x + 1 } fn pair_sum(a, b) { a + b } pair_sum(1, add1(2))",
    // Latent-trap program: a `fn` defined inside a mutation region.
    "let mut acc = 0; fn bump(n) { n + 1 } acc = bump(acc); acc = bump(acc); acc",
];

#[test]
fn tm_agrees_with_reference_on_call_demos() {
    for src in CALL_DEMOS {
        assert_tm_agrees(src, &Unary::default());
        assert_tm_agrees(src, &Binary::default());
    }
}

#[test]
fn rxm_interp_matches_tm_on_call_demos() {
    for src in CALL_DEMOS {
        assert_rxm_interp_matches_tm(src, &Unary::default());
        assert_rxm_interp_matches_tm(src, &Binary::default());
    }
}

/// The list-CONSTRUCTION demo subset: nil, cons, is_empty, and a list literal (desugars to a cons
/// spine). NO head/tail (those dereference a pointer). Values/lengths « MAX_FIELD_WIDTH.
const LIST_BUILD_DEMOS: &[&str] = &["is_empty(nil)", "is_empty(cons(1, nil))", "[1, 2, 3]", "cons(1, cons(2, nil))"];

#[test]
fn tm_agrees_with_reference_on_list_build_demos() {
    for src in LIST_BUILD_DEMOS {
        assert_tm_agrees(src, &Unary::default());
        assert_tm_agrees(src, &Binary::default());
    }
}

#[test]
fn rxm_interp_matches_tm_on_list_build_demos() {
    for src in LIST_BUILD_DEMOS {
        assert_rxm_interp_matches_tm(src, &Unary::default());
        assert_rxm_interp_matches_tm(src, &Binary::default());
    }
}

/// The list-ACCESS demo subset: head/tail deref on real (non-nil) lists — head -> an Int, tail -> nil or
/// a sub-list pointer, and a nested head(tail(...)). NO faulting access (head/tail of nil).
/// Values/lengths « MAX_FIELD_WIDTH.
const LIST_ACCESS_DEMOS: &[&str] = &[
    "head(cons(7, nil))",
    "tail(cons(7, nil))",
    "head(cons(1, cons(2, nil)))",
    "tail(cons(1, cons(2, nil)))",
    "head(tail(cons(1, cons(2, nil))))",
    "head([1, 2, 3])",
    "tail([1, 2, 3])",
];

#[test]
fn tm_agrees_with_reference_on_list_access_demos() {
    for src in LIST_ACCESS_DEMOS {
        assert_tm_agrees(src, &Unary::default());
        assert_tm_agrees(src, &Binary::default());
    }
}

#[test]
fn rxm_interp_matches_tm_on_list_access_demos() {
    for src in LIST_ACCESS_DEMOS {
        assert_rxm_interp_matches_tm(src, &Unary::default());
        assert_rxm_interp_matches_tm(src, &Binary::default());
    }
}

#[test]
fn tm_cap_matches_a_reference_nonterminating_program() {
    // An unbounded loop: the reference hits its step budget (Runtime error) and the TM hits its cap.
    // Both are the "same outcome" under cap-equivalence. The assertion holds because the 50_000-step
    // cap fires long before the loop counter `n` grows anywhere near MAX_FIELD_WIDTH (64): at roughly
    // 10-20x this cap, `n` would reach MAX_FIELD_WIDTH, the unary field would go exactly full,
    // `rewind_home` would miscount (the documented MAX_FIELD_WIDTH failure mode), and the machine would
    // get stuck -> Halted, making `run_tm_fitted` return `Ran`, not `HitCap`. Do not raise this cap: a much
    // larger one would terminate via that corruption instead of via `HitCap`.
    //
    // UNARY ONLY, deliberately: the failure mode this test pins is a strict-bound artifact of a
    // content-driven (mark/blank) field, which `Binary`'s module doc states plainly has no analogue --
    // every binary field is the same length and both digits are content, so there is no "padding blank
    // must remain" invariant to corrupt. A binary leg here would not be testing the same thing.
    use redextape_core::tm::TmCaps;
    let src = "let mut n: Nat = 1; while n > 0 { n = n + 1; } n";
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let core = desugar(&prog.unwrap());
    let caps = TmCaps { steps: 50_000, cells: 50_000 };
    assert!(matches!(run_tm_fitted(&core, &Unary::default(), caps).0, TmRun::HitCap), "expected the TM to hit a cap");
}

/// Seventeen call sites whose values all fit four bits: sixteen in the `then` branch, then the one
/// the `else` branch takes. Its call ordinal is 16, so a return tag written at the auto-fitted width
/// must hold 16, which needs five bits.
fn many_call_sites_src() -> String {
    let calls = vec!["f(0)"; 16].join(" + ");
    format!("fn f(x) {{ x }} let c = 1; if c == 0 {{ {calls} + 7 }} else {{ f(3) }}")
}

/// Asserts the probe's precondition (17 lowered call sites), then the reference oracle under `enc`.
fn assert_many_call_sites_agree(enc: &dyn Encoding) {
    let src = many_call_sites_src();
    let (prog, ds) = parse(&src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let core = desugar(&prog.unwrap());
    let program = lower_rxm(&core).unwrap();
    let calls = program.code.iter().filter(|i| matches!(i, redextape_core::tm::rxm::Instr::Call(_))).count();
    assert!(calls >= 17, "the probe needs at least 17 call sites, lowered {calls}");
    assert_tm_agrees(&src, enc);
}

#[test]
fn a_binary_return_tag_wider_than_the_fitted_width_still_returns_to_its_own_call_site() {
    assert_many_call_sites_agree(&Binary::default());
}

#[test]
fn a_unary_return_tag_past_the_fitted_width_still_returns_to_its_own_call_site() {
    assert_many_call_sites_agree(&Unary::default());
}

/// The same program at pinned widths. At four bits the `else` call's tag (16) does not fit, so the run
/// halts in the overflow guard instead of resuming after the wrong call site; at five bits it fits and
/// the answer is the reference's. Auto-fit tries 4, overflows there, and settles on 8.
#[test]
fn a_binary_return_tag_that_does_not_fit_a_pinned_width_overflows() {
    let src = many_call_sites_src();
    let reference = run(&src).expect("the reference runs");
    assert_eq!(reference, redextape_core::value::Value::Int(3), "the probe's `else` branch answers 3");
    let core = desugar(&parse(&src).0.unwrap());
    let at4 = run_tm_at(&core, &Binary::at(4), TM_DEFAULT_CAPS);
    assert!(matches!(at4, TmRun::Overflow), "width 4 cannot hold tag 16, so the run must overflow");
    let TmRun::Ran { tapes } = run_tm_at(&core, &Binary::at(5), TM_DEFAULT_CAPS) else {
        panic!("width 5 holds tag 16 and must run");
    };
    assert_eq!(decode_tape_reason(&tapes, &reference, &Binary::at(5)).ok(), Some(reference));
    let (_, width) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    assert_eq!(width, Some(8), "auto-fit widens past 4 to the next rung");
}
