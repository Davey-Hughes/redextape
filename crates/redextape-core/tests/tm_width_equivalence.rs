//! Correctness properties of the VARIABLE field width itself, as distinct from the overflow guard.
//!
//! `tm_bank_invariant.rs` checks that the REG bank is never corrupted. This file checks the four things
//! that everything built on top of variable widths will depend on:
//!
//!   1. AUTO-FIT IS ANSWER-PRESERVING. `run_tm_fitted` (which searches) must agree with `run_tm_at(64)`
//!      (which does not) and with the reference, over randomly generated programs whose values span the
//!      whole representable range — so the retry path is actually taken at every width.
//!   2. THE BOX TAPE stays well-formed at every step, the same property `tm_bank_invariant.rs` asserts
//!      for REG.
//!   3. EVERY WIDTH IS TOTAL, not just the five powers of two auto-fit happens to try. `Unary::at`
//!      accepts any `usize`, and other callers may pass others.
//!   4. NARROWER IS NEVER MORE WORK. `run_tm_fitted` returns `HitCap` from the FIRST attempt without
//!      retrying wider, which is only sound if a run that caps at a narrow width would also cap at
//!      every wider one. That is an argument about monotonicity; this measures it.

// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use proptest::prelude::*;
use redextape_core::core::{BinOp, Core, NodeGen};
use redextape_core::desugar::desugar;
use redextape_core::language::Language;
use redextape_core::parser::parse;
use redextape_core::run;
use redextape_core::tm::{
    BLANK, BOX, Binary, Encoding, EncodingKind, MARK, MAX_FIELD_WIDTH, MIN_FIELD_WIDTH, PINNED_FIELD_WIDTHS, REG, SEP,
    TAPES, TM_DEFAULT_CAPS, Tape, TmCaps, TmRun, TmStatus, Unary, WORK, ZERO, decode_tape_reason, decode_tape_ty,
    defunc, lower_program, lower_rxm, lower_tm_guarded, n_slots_of, run_tm_at, run_tm_described_program_at,
    run_tm_fitted, simulate_counts, simulate_watched,
};
use redextape_core::value::Value;

mod common;
// `encodings`: EVERY encoding. This file's properties must hold for each, tested at its OWN default
// (`MAX_FIELD_WIDTH`) width — the width `run_tm_at` runs at.
//
// `encodings_at`: EVERY encoding at a given width — used where the property is checked at every rung of
// `widths()` rather than only at the default.
use common::{box_tape_is_well_formed, encodings, encodings_at, reg_bank_is_well_formed, widths};

/// Powers of two, non-powers of two, degenerates, and widths above `MAX_FIELD_WIDTH`.
const ODD_WIDTHS: &[usize] = &[0, 1, 2, 3, 5, 7, 9, 13, 31, 33, 64, 65, 100];

// ================================================================================================
// 1. Auto-fit is answer-preserving
// ================================================================================================

/// Arithmetic whose values SPAN the representable range rather than staying tiny, so that auto-fit
/// actually exercises its retry loop at every width — and sometimes runs off the ceiling entirely.
///
/// `arb_expr_below(8)` in `three_way_oracle.rs` is deliberately bounded so every value stays « 64; that
/// makes it a poor test of a search whose whole job is to find the right width, because none of its
/// programs can run the search off the ceiling. Leaves here reach 69, above `MAX_FIELD_WIDTH`, so
/// `Overflow` is a reachable outcome and must be reported identically by both entry points.
fn arb_wide_ranging_expr() -> impl Strategy<Value = String> {
    let leaf = (0u64..70).prop_map(|n| format!("{{ let v: Nat = {n}; v }}"));
    leaf.prop_recursive(3, 8, 3, |inner| {
        prop_oneof![
            (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("({a} + {b})")),
            (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("({a} - {b})")),
            (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("if {a} > {b} {{ {a} }} else {{ {b} }}")),
            (inner.clone(), inner).prop_map(|(a, b)| format!("if {a} == {b} {{ 1 }} else {{ 0 }}")),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// The property everything else will rest on: SEARCHING FOR A WIDTH DOES NOT CHANGE THE ANSWER.
    /// `run_tm_fitted` auto-fits, `run_tm_at(64)` does not, and for every program they must reach the same
    /// outcome — the same value, or `Overflow` from both, or `HitCap` from both. The reference is
    /// checked too, so this is not merely two TM paths agreeing with each other.
    #[test]
    fn auto_fit_agrees_with_a_pinned_wide_run(src in arb_wide_ranging_expr()) {
        let (prog, ds) = parse(&src);
        prop_assume!(ds.is_empty());
        let core = desugar(&prog.unwrap());
        let reference = run(&src);

        for (name, enc) in encodings() {
            let enc = enc.as_ref();
            let (auto, width) = run_tm_fitted(&core, enc, TM_DEFAULT_CAPS);
            let pinned = run_tm_at(&core, enc, TM_DEFAULT_CAPS);

            match (&auto, &pinned) {
                (TmRun::Ran { tapes: a }, TmRun::Ran { tapes: p }) => {
                    let rv = reference.as_ref().expect("a program that runs on the TM must run on the reference").clone();
                    // Decode the AUTO tapes at the width ACTUALLY FITTED (`enc.at_width`), not `enc`'s
                    // own default. Both decoders are structural, so decoding does not need it; it is
                    // kept because THIS suite is where `at_width` is the subject: dropping it would
                    // decode both runs through the same instance and stop exercising the
                    // re-instantiation the comparison is about.
                    let w = width.expect("a bounded encoding always reports a width");
                    let fitted = enc.at_width(w);
                    let from_auto = decode_tape_reason(a, &rv, fitted.as_ref()).ok();
                    // The PINNED run always executes at `enc`'s own (`MAX_FIELD_WIDTH`) width, so `enc`
                    // itself is the right decode encoding here.
                    let from_pinned = decode_tape_reason(p, &rv, enc).ok();
                    prop_assert_eq!(&from_auto, &Some(rv.clone()), "{}: auto-fit disagreed with the reference: {}", name, src);
                    prop_assert_eq!(&from_auto, &from_pinned, "{}: auto-fit and pinned-64 disagreed: {}", name, src);
                    // A value that fits must have been found at or below the ceiling.
                    prop_assert!(w <= MAX_FIELD_WIDTH, "{}: fitted width {} exceeds the ceiling for {}", name, w, src);
                }
                (TmRun::Overflow, TmRun::Overflow) => {
                    // Both refuse, which is the agreement this test is about. Deliberately NOT asserted
                    // here: that the reference's RESULT exceeds the ceiling. It often does not —
                    // `(0 + if 64 == 0 { 1 } else { 0 })` has result 0, but its literal `64` must be stored
                    // in a field to be compared, and 64 does not fit a 64-cell field (the bound is strict).
                    // The fitted width is set by the largest value ever STORED, never by the answer.
                    // See `overflow_is_driven_by_stored_values_not_the_result`.
                    let _ = &reference;
                }
                (TmRun::HitCap, TmRun::HitCap) => {}
                (a, p) => prop_assert!(false, "{}: auto-fit and pinned-64 reached different outcomes for {}:\n  auto={:?}\n  pinned={:?}", name, src, a, p),
            }
        }
    }

    /// The fitted width is MINIMAL among the widths tried: the program must overflow one step narrower.
    /// Without this, a search that always returned 64 would pass every correctness test above while
    /// delivering none of the point of auto-fit.
    #[test]
    fn the_fitted_width_is_the_narrowest_that_works(src in arb_wide_ranging_expr()) {
        let (prog, ds) = parse(&src);
        prop_assume!(ds.is_empty());
        let core = desugar(&prog.unwrap());
        for (name, enc) in encodings() {
            let (outcome, width) = run_tm_fitted(&core, enc.as_ref(), TM_DEFAULT_CAPS);
            if !matches!(outcome, TmRun::Ran { .. }) {
                continue;
            }
            let w = width.expect("a bounded encoding always reports a width");
            if w > MIN_FIELD_WIDTH {
                let narrower = run_tm_at(&core, enc.at_width(w / 2).as_ref(), TM_DEFAULT_CAPS);
                prop_assert!(
                    matches!(narrower, TmRun::Overflow),
                    "{}: fitted width {} for {} is not minimal — it also runs at {}", name, w, src, w / 2
                );
            }
        }
    }
}

/// Drive `strategy` `n` times through `enc`'s auto-fit and report the distinct fitted widths seen, how
/// many ran, and how many overflowed.
fn probe_search(enc: &dyn Encoding, n: u32) -> (std::collections::BTreeSet<usize>, usize, usize) {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, TestRunner};

    let mut runner = TestRunner::new(Config { cases: n, ..Config::default() });
    let strategy = arb_wide_ranging_expr();
    let mut widths_seen = std::collections::BTreeSet::new();
    let (mut overflows, mut ran) = (0usize, 0usize);
    for _ in 0..n {
        let src = strategy.new_tree(&mut runner).expect("generates").current();
        let (prog, ds) = parse(&src);
        if !ds.is_empty() {
            continue;
        }
        let core = desugar(&prog.unwrap());
        match run_tm_fitted(&core, enc, TM_DEFAULT_CAPS) {
            (TmRun::Ran { .. }, Some(w)) => {
                widths_seen.insert(w);
                ran += 1;
            }
            (TmRun::Overflow, _) => overflows += 1,
            _ => {}
        }
    }
    (widths_seen, ran, overflows)
}

/// NON-VACUITY for `arb_wide_ranging_expr` under UNARY: the properties above are only worth anything if
/// the generator actually drives auto-fit through its retry loop and off its ceiling. A generator whose
/// every program fitted at width 4 on the first attempt would pass both properties while testing
/// nothing about searching.
///
/// Asserts the generator reaches at least three distinct fitted widths AND produces some `Overflow`s,
/// over a fixed sample so the check is deterministic.
///
/// UNARY ONLY. Unary's bound is `v < width`, so a leaf of 64 or more already exceeds even the 64-cell
/// ceiling (capacity 64), which is exactly why `Overflow` and wide widths are reachable for unary with
/// this generator. Binary's bound is `v < 2^width`, so the 64-cell ceiling has capacity 2^64 — a value
/// in the hundreds (the largest this generator's shape can produce) cannot come remotely close.
/// Reusing the SAME generator to make the SAME claim for binary would need leaves in the quintillions,
/// which is not what this generator is for; see
/// `the_wide_ranging_generator_for_binary_reaches_more_than_one_width` below for the honest, weaker
/// claim this generator CAN support for binary.
#[test]
fn the_wide_ranging_generator_actually_exercises_the_search() {
    let (widths_seen, ran, overflows) = probe_search(&Unary::default(), 300);
    assert!(ran > 50, "generator produced too few running programs to be meaningful: {ran}");
    assert!(
        widths_seen.len() >= 3,
        "the generator must drive auto-fit to several different widths, saw only {widths_seen:?}"
    );
    assert!(widths_seen.iter().any(|&w| w > MIN_FIELD_WIDTH), "no program ever needed a retry: {widths_seen:?}");
    assert!(overflows > 0, "the generator never reached the ceiling, so the Overflow arm is untested");
}

/// The honest binary counterpart to the test above: `arb_wide_ranging_expr` cannot drive binary's
/// search off its ceiling (see that test's doc for the reason), but it DOES still drive it
/// through more than one width — the retry path from 4 is genuinely taken, just never very far — which
/// is the part of `auto_fit_agrees_with_a_pinned_wide_run`'s binary coverage this pins as non-vacuous.
#[test]
fn the_wide_ranging_generator_for_binary_reaches_more_than_one_width() {
    let (widths_seen, ran, overflows) = probe_search(&Binary::default(), 300);
    assert!(ran > 250, "generator produced too few running binary programs to be meaningful: {ran}");
    assert!(
        widths_seen.len() >= 2,
        "the generator must drive binary auto-fit past width 4 at least sometimes, saw only {widths_seen:?}"
    );
    // NOT asserted: `overflows > 0` or `widths_seen.len() >= 3` — false for this generator under
    // binary (see the doc above), and not a defect.
    let _ = overflows;
}

/// The fitted width is set by the largest value ever STORED IN A FIELD, not by the program's result.
/// Worth its own case because it is the most natural wrong mental model of what auto-fit does — and
/// because a reader debugging an unexpected `Overflow` will look at the answer first.
///
/// Each program below produces a SMALL result from a LARGE intermediate or literal, so a width chosen
/// from the answer would be far too narrow.
///
/// UNARY-ONLY, deliberately, and this file's discipline is to say why rather than leave the gap
/// unexplained. The programs are built around values that overflow a 64-CELL unary field (64 itself
/// does not fit, since the bound is strict). Under `Binary` a 64-cell field holds `2^64`, so the same
/// literals fit comfortably and the test would assert nothing — a binary version needs operands near
/// `2^64`, which is a different test with different programs, not this one parameterized.
#[test]
fn overflow_is_driven_by_stored_values_not_the_result() {
    // Result 0, but the literal 64 must be stored to compare it — and 64 does not fit 64 cells.
    let core = desugar(&parse("let a: Nat = 64; if a == 0 { 1 } else { 0 }").0.expect("parses"));
    assert!(matches!(run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::Overflow));

    // Result 0, intermediate 60: needs a 64-cell field despite answering 0.
    let core = desugar(&parse("let a: Nat = 60; a - 60").0.expect("parses"));
    let (outcome, width) = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS);
    assert!(matches!(outcome, TmRun::Ran { .. }));
    assert_eq!(width, Some(64), "the intermediate 60 sets the width, not the answer 0");

    // Result 1, intermediate 30: width comes from 30, not from 1.
    let core = desugar(&parse("let a: Nat = 30; if a > 29 { 1 } else { 0 }").0.expect("parses"));
    let (_, width) = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS);
    assert_eq!(width, Some(32), "the operands set the width, not the 0/1 answer");
}

// ================================================================================================
// 2. The BOX tape stays well-formed at every step
// ================================================================================================

/// Programs that exercise the BOX tape: mutable capture, which is the only thing that allocates one.
const BOX_CORPUS: &[&str] = &[
    "let mut c = 0; fn ap(f, x) { f(x) } ap(|x| { c = c + x; c }, 5) + c",
    "let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 3; apply0(f)",
    "let mut c = 0; fn twice(g) { g(0); g(0); } let bump = |x| { c = c + 1; c }; twice(bump); c",
    "let mut a = 1; let mut b = 2; fn ap(f, x) { f(x) } ap(|x| { a = a + x; b = b + a; b }, 2) + a + b",
];

// This file imports `tests/common/mod.rs::box_tape_is_well_formed`, which takes `enc: &dyn Encoding`
// and covers `Binary`, rather than carrying a private copy that hardcodes `MARK`/`BLANK`: two copies
// of the same skeleton check is exactly the situation `common/mod.rs` exists to avoid (see its own
// module doc).

#[test]
fn the_box_tape_stays_well_formed_at_every_step_and_every_width() {
    for src in BOX_CORPUS {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors in `{src}`: {ds:?}");
        let core = desugar(&prog.unwrap());
        let program = lower_rxm(&defunc(&core).expect("defuncs")).expect("lowers after defunc");
        for width in widths() {
            for (name, enc) in encodings_at(width) {
                let enc = enc.as_ref();
                let (m, _) = lower_tm_guarded(&program, enc).expect("corpus program must not be refused");
                let mut init = vec![Vec::new(); TAPES];
                init[REG] = enc.init_reg(n_slots_of(&program));
                init[WORK] = enc.init_work();
                let mut step = 0usize;
                let mut failure: Option<String> = None;
                {
                    let mut watch = |tapes: &[Tape]| {
                        step += 1;
                        let (cells, _) = tapes[BOX].snapshot();
                        match box_tape_is_well_formed(&cells, enc) {
                            Ok(()) => true,
                            Err(why) => {
                                failure = Some(format!("`{src}` at width {width} ({name}), step {step}: {why}"));
                                false
                            }
                        }
                    };
                    simulate_watched(&m, &init, TM_DEFAULT_CAPS, &mut watch);
                }
                assert!(failure.is_none(), "{}", failure.unwrap());
            }
        }
    }
}

/// The BOX checker is not vacuous: a tape with a mark where the top's blanks belong must be rejected.
#[test]
fn the_box_checker_rejects_a_spill_past_the_last_field() {
    let width = 4usize;
    let enc = Unary::at(width);
    // One well-formed field, then a stray mark in the top — exactly the shape a content-driven
    // overrun of the LAST field would produce, which is why the gadget is counted.
    let good: Vec<char> = vec![SEP, MARK, MARK, BLANK, BLANK];
    assert_eq!(box_tape_is_well_formed(&good, &enc), Ok(()));
    let spilled: Vec<char> = vec![SEP, MARK, MARK, BLANK, BLANK, MARK];
    assert!(box_tape_is_well_formed(&spilled, &enc).is_err(), "a spill into the top must be rejected");
    // And an empty box is well-formed.
    assert_eq!(box_tape_is_well_formed(&[], &enc), Ok(()));
    assert_eq!(box_tape_is_well_formed(&[BLANK, BLANK], &enc), Ok(()));
}

/// The shared checker's CONTENT clause is generic over the encoding (`common::box_tape_is_well_formed`
/// takes `enc: &dyn Encoding`). A `ZERO` digit is legal `Binary` content but not `Unary` content, so the
/// same BOX tape must be ACCEPTED under `Binary` and REJECTED under `Unary` — the claim the unary-only
/// test above cannot make on its own.
#[test]
fn the_box_checker_accepts_binary_digit_content_and_rejects_it_under_unary() {
    let enc = Binary::at(2);
    // One field holding "01" (LSB-first digits), then the blank top.
    let good: Vec<char> = vec![SEP, ZERO, MARK, BLANK, BLANK];
    assert_eq!(box_tape_is_well_formed(&good, &enc), Ok(()));
    assert!(
        box_tape_is_well_formed(&good, &Unary::at(4)).is_err(),
        "a `ZERO` digit is not unary field content, so the same tape must be rejected under `Unary`"
    );
}

// ================================================================================================
// 3. Every width is total
// ================================================================================================

/// `Unary::at` accepts any `usize`, and auto-fit only ever tries five powers of two. A caller
/// sizing to a value may pass others — including degenerate ones. Every width must reach a DEFINED
/// outcome: no panic, no hang, no wrong answer.
///
/// Width 0 and 1 are the interesting degenerates. At width 0 no value is representable at all (the
/// bound is strict, so even 0 needs one padding cell); at width 1 only the value 0 is. Both must
/// report `Overflow` rather than looping or corrupting.
#[test]
fn every_field_width_reaches_a_defined_outcome() {
    const PROGRAMS: &[&str] = &[
        "1 + 2 * 3",
        "let x = 5; x + 1",
        "[1, 2, 3]",
        "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(4)",
        "let mut c = 0; fn ap(f, x) { f(x) } ap(|x| { c = c + x; c }, 3) + c",
    ];
    for src in PROGRAMS {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors in `{src}`: {ds:?}");
        let core = desugar(&prog.unwrap());
        let reference = run(src).expect("reference runs");
        for &w in ODD_WIDTHS {
            // A modest cap so a hypothetical hang shows up as a failed test rather than a hung suite.
            let caps = TmCaps { steps: 3_000_000, cells: 3_000_000 };
            for (name, enc) in encodings_at(w) {
                match run_tm_at(&core, enc.as_ref(), caps) {
                    TmRun::Ran { tapes } => {
                        assert_eq!(
                            decode_tape_reason(&tapes, &reference, enc.as_ref()).ok(),
                            Some(reference.clone()),
                            "`{src}` ({name}) RAN at width {w} but decoded to the wrong value — a width \
                             that completes must be correct, not merely defined"
                        );
                    }
                    TmRun::Overflow | TmRun::HitCap => {}
                    TmRun::TooLarge => panic!(
                        "`{src}` ({name}) was refused as too large to lower at width {w} — every PROGRAMS \
                         entry here is small, so this refusal must be a bug, not a real layout limit"
                    ),
                    TmRun::LowerError(e) => panic!("`{src}` ({name}) failed to lower at width {w}: {e:?}"),
                }
            }
        }
    }
}

/// The degenerate widths specifically: no value fits at 0, and only `0` fits at 1. Stated as its own
/// test because "reaches a defined outcome" above would be satisfied by an implementation that ran
/// them and returned nonsense.
#[test]
fn degenerate_widths_refuse_rather_than_miscompute() {
    let core = desugar(&parse("let a: Nat = 1; a + 2").0.expect("parses"));
    for w in [0usize, 1, 2] {
        assert!(
            matches!(run_tm_at(&core, &Unary::at(w), TM_DEFAULT_CAPS), TmRun::Overflow),
            "`1 + 2` = 3 must not fit a {w}-cell field"
        );
    }
    // Width 4 is the narrowest that holds 3.
    assert!(matches!(run_tm_at(&core, &Unary::at(4), TM_DEFAULT_CAPS), TmRun::Ran { .. }));

    // At width 1 the only representable value is 0, and a program producing it must still work.
    let zero = desugar(&parse("let a: Nat = 3; a - 5").0.expect("parses"));
    assert!(
        matches!(run_tm_at(&zero, &Unary::at(1), TM_DEFAULT_CAPS), TmRun::Overflow),
        "the literals 3 and 5 do not fit a 1-cell field even though the RESULT is 0"
    );
}

/// The same shape of property, for BINARY — but the boundary VALUES differ, because capacity is
/// `2^width` rather than `width`. `1 + 2` = 3 needs `2^w > 3`, so it overflows through width 1
/// (capacity 2) and first succeeds at width 2 (capacity 4) — not width 4, `Unary`'s boundary above.
#[test]
fn degenerate_widths_refuse_rather_than_miscompute_binary() {
    let core = desugar(&parse("let a: Nat = 1; a + 2").0.expect("parses"));
    for w in [0usize, 1] {
        assert!(
            matches!(run_tm_at(&core, &Binary::at(w), TM_DEFAULT_CAPS), TmRun::Overflow),
            "`1 + 2` = 3 must not fit a {w}-cell binary field (capacity {})",
            1u64 << w
        );
    }
    // Width 2 is the narrowest binary field that holds 3 (capacity 4).
    assert!(matches!(run_tm_at(&core, &Binary::at(2), TM_DEFAULT_CAPS), TmRun::Ran { .. }));

    // At width 0 the only representable value is 0 (capacity 1); the literals 3 and 5 do not fit even
    // though the RESULT of `3 - 5` (monus) is 0.
    let zero = desugar(&parse("let a: Nat = 3; a - 5").0.expect("parses"));
    assert!(
        matches!(run_tm_at(&zero, &Binary::at(0), TM_DEFAULT_CAPS), TmRun::Overflow),
        "the literals 3 and 5 do not fit a 0-cell binary field even though the RESULT is 0"
    );
}

#[test]
fn signed_core_auto_fit_agrees_with_pinned_64_and_is_total_at_degenerate_widths() {
    let g = std::cell::RefCell::new(NodeGen::default());
    let fresh = || g.borrow_mut().fresh();
    let int = |v: i64| Core::Int(fresh(), v);
    let nat = |n: u64| Core::Nat(fresh(), n);
    let bin = |op: BinOp, a: Core, b: Core| Core::BinOp(fresh(), op, Box::new(a), Box::new(b));
    let to_int = |a: Core| Core::Apply(fresh(), Box::new(Core::Var(fresh(), "int".into())), vec![a]);
    let to_nat = |a: Core| Core::Apply(fresh(), Box::new(Core::Var(fresh(), "nat".into())), vec![a]);

    let mod_min4 = bin(BinOp::IMod, int(-8), int(-1));
    let mod_i64_min = bin(BinOp::IMod, int(i64::MIN), int(-1));
    let int7 = to_int(nat(7));
    let nat3 = to_nat(int(3));
    let nat_neg1 = to_nat(int(-1));
    let cond = bin(BinOp::ILt, int(-7), int(-2));
    let mul_add = bin(BinOp::IAdd, bin(BinOp::IMul, int(-3), int(4)), int(5));
    let compound = Core::If(fresh(), Box::new(cond), Box::new(mul_add), Box::new(int(0)));

    // Dedicated checks: `(-8) % (-1)` auto-fits Binary 4 -> 8; `i64::MIN % -1` overflows; `nat(-1)` caps.
    assert!(matches!(run_tm_at(&mod_min4, &Binary::at(4), TM_DEFAULT_CAPS), TmRun::Overflow));
    let (auto_min4, width_min4) = run_tm_fitted(&mod_min4, &Binary::default(), TM_DEFAULT_CAPS);
    assert_eq!(width_min4, Some(8), "(-8) % (-1) must auto-fit Binary from 4 to 8");
    let TmRun::Ran { tapes: min4_tapes } = auto_min4 else {
        panic!("expected Ran for (-8) % (-1) on Binary, got {auto_min4:?}");
    };
    assert_eq!(decode_tape_reason(&min4_tapes, &Value::Int(0), &Binary::at(8)).ok(), Some(Value::Int(0)));

    let spin_caps = TmCaps { steps: 5_000, cells: 30_000 };
    // A field width is a char machine's, here and in the loop below; the symbolic machine has none, and
    // `tests/symbolic_tm.rs` holds its signed runs to rxm's.
    for (name, enc) in encodings() {
        assert!(matches!(run_tm_fitted(&mod_i64_min, enc.as_ref(), TM_DEFAULT_CAPS).0, TmRun::Overflow), "{name}");
        assert!(matches!(run_tm_at(&mod_i64_min, enc.as_ref(), TM_DEFAULT_CAPS), TmRun::Overflow), "{name}");
        assert!(matches!(run_tm_fitted(&nat_neg1, enc.as_ref(), spin_caps).0, TmRun::HitCap), "{name}");
        assert!(matches!(run_tm_at(&nat_neg1, enc.as_ref(), spin_caps), TmRun::HitCap), "{name}");
    }

    let cases: Vec<(&str, Core)> = vec![
        ("iadd", bin(BinOp::IAdd, int(-3), int(5))),
        ("isub", bin(BinOp::ISub, int(2), int(5))),
        ("imul", bin(BinOp::IMul, int(-3), int(-4))),
        ("idiv_neg_pos", bin(BinOp::IDiv, int(-7), int(2))),
        ("idiv_pos_neg", bin(BinOp::IDiv, int(7), int(-2))),
        ("imod_neg_pos", bin(BinOp::IMod, int(-7), int(2))),
        ("imod_pos_neg", bin(BinOp::IMod, int(7), int(-2))),
        ("imod_neg_neg", bin(BinOp::IMod, int(-7), int(-2))),
        ("ieq", bin(BinOp::IEq, int(-3), int(-3))),
        ("ine", bin(BinOp::INe, int(-3), int(2))),
        ("ilt", bin(BinOp::ILt, int(-3), int(2))),
        ("ile", bin(BinOp::ILe, int(-3), int(-3))),
        ("igt", bin(BinOp::IGt, int(2), int(-3))),
        ("ige", bin(BinOp::IGe, int(-3), int(-2))),
        ("compound", compound),
        ("mod_min4", mod_min4),
        ("mod_i64_min", mod_i64_min),
        ("int_7", int7),
        ("nat_3", nat3),
        ("nat_neg1", nat_neg1),
        ("wide_unary_overflow", bin(BinOp::IAdd, int(-100), int(50))),
    ];

    for (label, core) in &cases {
        let reference = redextape_core::interp::eval(core);
        let expects_spin = matches!(*label, "nat_neg1");
        let caps = if expects_spin { spin_caps } else { TM_DEFAULT_CAPS };
        for (name, enc) in encodings() {
            let enc = enc.as_ref();
            let (auto, width) = run_tm_fitted(core, enc, caps);
            let pinned = run_tm_at(core, enc, caps);
            match (&auto, &pinned) {
                (TmRun::Ran { tapes: a }, TmRun::Ran { tapes: p }) => {
                    let rv = reference.as_ref().expect("halting TM program must evaluate in interp");
                    let fitted = enc.at_width(width.expect("bounded encoding reports width"));
                    assert_eq!(decode_tape_reason(a, rv, fitted.as_ref()).ok().as_ref(), Some(rv), "{label} ({name})");
                    assert_eq!(decode_tape_reason(p, rv, enc).ok().as_ref(), Some(rv), "{label} ({name})");
                }
                (TmRun::Overflow, TmRun::Overflow) => assert!(!expects_spin, "{label} ({name}): expected HitCap"),
                (TmRun::HitCap, TmRun::HitCap) => assert!(expects_spin, "{label} ({name}): unexpected HitCap"),
                (a, p) => panic!("{label} ({name}): auto={a:?}, pinned={p:?}"),
            }
        }

        let program = lower_program(core).expect("lowers to rxm");
        let slots = n_slots_of(&program) as usize;
        let odd_caps = if expects_spin { spin_caps } else { TmCaps { steps: 3_000_000, cells: 3_000_000 } };
        let watch_all_widths = matches!(
            *label,
            "iadd" | "isub" | "ieq" | "ilt" | "int_7" | "nat_3" | "nat_neg1" | "mod_min4" | "mod_i64_min"
        );
        for &w in ODD_WIDTHS {
            for (name, enc) in encodings_at(w) {
                let enc = enc.as_ref();
                let outcome = run_tm_at(core, enc, odd_caps);
                if w == 0 {
                    assert!(
                        matches!(outcome, TmRun::Overflow),
                        "{label} ({name}) must overflow at width 0, got {outcome:?}"
                    );
                }
                match outcome {
                    TmRun::Ran { tapes } => {
                        let expected = if *label == "mod_i64_min" {
                            Value::Int(0)
                        } else {
                            reference.as_ref().expect("halting TM program must evaluate in interp").clone()
                        };
                        assert_eq!(
                            decode_tape_reason(&tapes, &expected, enc).ok(),
                            Some(expected),
                            "{label} ({name}) w={w}"
                        );
                    }
                    TmRun::Overflow => {}
                    TmRun::HitCap => assert!(expects_spin, "{label} ({name}) w={w}: unexpected HitCap"),
                    other => panic!("{label} ({name}) w={w}: unexpected {other:?}"),
                }

                // Every case is step-watched through width 13; `O(w^2)` wide-width cases watch one representative
                // per op class across `31..=100` to keep the test fast without duplicating wide step allocations.
                if watch_all_widths || w <= 13 {
                    let (m, _) = lower_tm_guarded(&program, enc).expect("small program must not be refused");
                    let mut init = vec![Vec::new(); TAPES];
                    init[REG] = enc.init_reg(slots as u32);
                    init[WORK] = enc.init_work();
                    let mut step = 0usize;
                    let mut failure: Option<String> = None;
                    let status = {
                        let mut watch = |tapes: &[Tape]| {
                            step += 1;
                            let (reg_cells, _) = tapes[REG].snapshot();
                            if let Err(why) = reg_bank_is_well_formed(&reg_cells, enc, slots) {
                                failure = Some(format!("{label} ({name}) w={w} step {step} REG: {why}"));
                                return false;
                            }
                            let (box_cells, _) = tapes[BOX].snapshot();
                            if let Err(why) = box_tape_is_well_formed(&box_cells, enc) {
                                failure = Some(format!("{label} ({name}) w={w} step {step} BOX: {why}"));
                                return false;
                            }
                            true
                        };
                        simulate_watched(&m, &init, odd_caps, &mut watch).2
                    };
                    assert!(failure.is_none(), "{}", failure.unwrap());
                    assert!(
                        expects_spin || status == TmStatus::Halted,
                        "{label} ({name}) w={w}: simulate_watched stopped with {status:?}"
                    );
                }
            }
        }
    }
}

/// Every program the web app ships as an example, with its language, read from the directory the app
/// bundles them from, so a new example is covered without being listed here.
fn web_examples() -> Vec<(String, Language, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples");
    let mut found: Vec<(String, Language, String)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| {
            let stem = p.file_stem().unwrap().to_string_lossy().into_owned();
            (stem, example_language(&p), std::fs::read_to_string(&p).unwrap())
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The language an example's extension names. A file in no language fails, naming it, rather than
/// being skipped or read as redextape: either would leave an example the test never ran.
fn example_language(path: &std::path::Path) -> Language {
    path.extension()
        .and_then(|x| Language::from_extension(&x.to_string_lossy()))
        .unwrap_or_else(|| panic!("{} is in no source language", path.display()))
}

#[test]
#[should_panic(expected = "x.c is in no source language")]
fn an_example_in_no_source_language_fails_naming_it() {
    example_language(std::path::Path::new("x.c"));
}

/// `core_and_ty_in` parses in the language it is given. `1 + 2` is clean redextape, so a parse that
/// read it as redextape would answer a `Core` and `Nat` rather than the requested parser's refusal.
#[test]
fn core_and_ty_in_parses_in_the_language_it_is_given() {
    for (language, refusal) in
        [(Language::C, "expected a function, found"), (Language::Ml, "a top-level item is a `let`")]
    {
        let msg = redextape_test_support::panic_message(|| {
            common::core_and_ty_in(language, "1 + 2");
        })
        .expect("built a program its language rejects");
        assert!(msg.starts_with("parse errors for 1 + 2: "), "{msg}");
        assert!(msg.contains(refusal), "{msg}");
    }
}

/// Programs small enough that some of them fit every width below `MIN_FIELD_WIDTH` in each encoding,
/// reaching the heap, closures and return tags, so the narrow pins below give answers as well as
/// overflows: the examples' own values outgrow nearly every width that narrow.
const FITS_NARROW: &[&str] = &[
    "0",
    "1",
    "true",
    "nil",
    "[1, 0]",
    "[1, 2, 3]",
    "head([2, 1])",
    "let f = |x| x + 1; f(1)",
    "fn id(x) { x } id(1) + id(0)",
    "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(2)",
    "let mut c = 0; fn ap(f, x) { f(x) } ap(|x| { c = c + x; c }, 1) + c",
    "fn k(x) { |y| x } k(1)(0)",
    "fn a(x) { x } fn b(x) { a(x) } fn c(x) { b(x) } a(1) + b(1) + c(1) + a(0) + b(0) + c(0)",
];

/// **A RUN PINNED BELOW THE SEARCH'S LADDER GIVES THE REFERENCE ANSWER OR HALTS IN THE OVERFLOW GUARD**,
/// for every web example and every `FITS_NARROW` program, at every pinnable width under
/// `MIN_FIELD_WIDTH`, in both encodings, through the pinned entry point the web app runs. A field cut
/// to its width decodes to a plausible wrong number, so an answer is checked against the reference; a
/// refusal, a cap or a panic fails too. Each width and encoding must give at least one answer and one
/// overflow, or the property was checked on one outcome only.
#[test]
fn every_example_pinned_below_the_search_gives_its_answer_or_overflows() {
    let mut programs = web_examples();
    assert!(!programs.is_empty(), "no examples read: the test would pass on nothing");
    programs.extend(FITS_NARROW.iter().map(|s| (format!("`{s}`"), Language::Redextape, (*s).to_owned())));
    let narrow = *PINNED_FIELD_WIDTHS.start()..MIN_FIELD_WIDTH;
    assert!(!narrow.is_empty(), "no pinnable width is under the search's: nothing to check");
    let mut seen = std::collections::BTreeMap::<(usize, &str), (u32, u32)>::new();
    for (name, language, src) in &programs {
        let (core, ty) = common::core_and_ty_in(*language, src);
        // The reference evaluates the Core parsed above; an independent read would need to carry
        // the same source language to avoid comparing against a different program.
        let reference =
            redextape_core::interp::eval(&core).unwrap_or_else(|e| panic!("{name}: the reference run failed: {e:?}"));
        let prog = lower_program(&core).unwrap_or_else(|e| panic!("{name}: no rxm lowering: {e:?}"));
        for width in narrow.clone() {
            // A field width is a char machine's; the symbolic machine has none.
            for &kind in EncodingKind::ALL {
                let at = format!("{name} under {} pinned at {width}", kind.name());
                let d = run_tm_described_program_at(&prog, kind, ty.clone(), TM_DEFAULT_CAPS, width)
                    .unwrap_or_else(|e| panic!("{at}: refused, {e:?}"));
                let tally = seen.entry((width, kind.name())).or_default();
                match &d.run {
                    TmRun::Ran { tapes } => {
                        let got = decode_tape_ty(tapes, &ty, &*kind.at(width));
                        assert_eq!(got.as_ref(), Some(&reference), "{at}: halted with a wrong value");
                        tally.0 += 1;
                    }
                    TmRun::Overflow => tally.1 += 1,
                    other => panic!("{at}: neither an answer nor an overflow, {other:?}"),
                }
            }
        }
    }
    for ((width, kind), (answers, overflows)) in &seen {
        assert!(*answers > 0 && *overflows > 0, "{kind} at {width}: {answers} answers, {overflows} overflows");
    }
}

// ================================================================================================
// 4. Narrower is never more work
// ================================================================================================

/// `run_tm_fitted` returns `HitCap` from the first attempt WITHOUT retrying at a wider width. That is
/// only sound if a run that caps narrow would also cap wide — i.e. if step count is non-decreasing in
/// the width. The affine fit `a + b*W` with `b >= 0` says it should be; this measures it, because the
/// whole retry policy is built on it and a counterexample would mean auto-fit reports `HitCap` for a
/// program that a wider bank would have completed.
#[test]
fn step_count_is_non_decreasing_in_the_field_width() {
    const PROGRAMS: &[&str] = &[
        "1 + 2 * 3",
        "3 - 5",
        "if 2 > 1 { let a: Nat = 10; a } else { 20 }",
        "let mut n = 4; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc",
        "fn sum(n: Nat) -> Nat { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)",
        "[1, 2, 3]",
        "head(tail(cons(1, cons(2, nil))))",
        "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn add1(x) { x + 1 } [3, 1, 2].map(add1)",
        "let mut c: Nat = 0; fn ap(f, x) { f(x) } ap(|x| { c = c + x; c }, 5) + c",
    ];
    for src in PROGRAMS {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors in `{src}`: {ds:?}");
        let core = desugar(&prog.unwrap());
        let program = lower_program(&core).expect("lowers");
        // A field width is a char machine's; the symbolic machine has none.
        for &kind in EncodingKind::ALL {
            let name = kind.name();
            let mut previous: Option<(usize, u64)> = None;
            let mut compared = 0usize;
            for width in widths() {
                let enc = kind.at(width);
                // Only compare widths at which the program actually completes: a narrower run that halts
                // in the guard stopped early by design and says nothing about monotonicity.
                if !matches!(run_tm_at(&core, enc.as_ref(), TM_DEFAULT_CAPS), TmRun::Ran { .. }) {
                    continue;
                }
                let (m, _) = lower_tm_guarded(&program, enc.as_ref()).expect("just confirmed Ran, so not refused");
                let mut init = vec![Vec::new(); TAPES];
                init[REG] = enc.init_reg(n_slots_of(&program));
                init[WORK] = enc.init_work();
                let (counts, status) = simulate_counts(&m, &init, TM_DEFAULT_CAPS);
                assert_eq!(status, TmStatus::Halted, "`{src}` ({name}) must complete at width {width}");
                let steps: u64 = counts.iter().sum();
                if let Some((pw, ps)) = previous {
                    compared += 1;
                    assert!(
                        steps >= ps,
                        "`{src}` ({name}) costs FEWER steps at width {width} ({steps}) than at {pw} ({ps}) — \
                         auto-fit's early `HitCap` return assumes this cannot happen"
                    );
                }
                previous = Some((width, steps));
            }
            // Non-vacuity: a program that completes at only ONE width makes zero comparisons and would
            // pass this test without testing anything.
            assert!(
                compared >= 2,
                "`{src}` ({name}) compared only {compared} width pair(s) — too few to show monotonicity"
            );
        }
    }
}

/// The consequence of monotonicity that auto-fit actually relies on, stated end to end: a program that
/// caps does so at EVERY width, so returning `HitCap` from the first attempt loses nothing.
#[test]
fn a_capping_program_caps_at_every_width() {
    let core = desugar(&parse("head(nil)").0.expect("parses"));
    let caps = TmCaps { steps: 30_000, cells: 30_000 };
    for width in widths() {
        for (name, enc) in encodings_at(width) {
            assert!(
                matches!(run_tm_at(&core, enc.as_ref(), caps), TmRun::HitCap),
                "{name}: head(nil) must spin to a cap at width {width}, not overflow or return"
            );
        }
    }
    // And auto-fit reports it from the narrowest attempt without climbing, for both encodings.
    for (name, enc) in encodings() {
        let (outcome, width) = run_tm_fitted(&core, enc.as_ref(), caps);
        assert!(matches!(outcome, TmRun::HitCap), "{name}");
        assert_eq!(width, Some(MIN_FIELD_WIDTH), "{name}");
    }
}

/// A sanity check that `run_tm_fitted` and `run_tm_at` are not accidentally the same function: they must
/// differ on a program whose values do not fit the narrowest width.
#[test]
fn run_tm_fitted_and_run_tm_at_are_genuinely_different_entry_points() {
    let core = desugar(&parse("let x: Nat = 40; x + 2").0.expect("parses"));
    for (name, enc) in encodings_at(MIN_FIELD_WIDTH) {
        assert!(matches!(run_tm_at(&core, enc.as_ref(), TM_DEFAULT_CAPS), TmRun::Overflow), "{name}");
    }
    for (name, enc) in encodings() {
        assert!(matches!(run_tm_fitted(&core, enc.as_ref(), TM_DEFAULT_CAPS).0, TmRun::Ran { .. }), "{name}");
    }
}
