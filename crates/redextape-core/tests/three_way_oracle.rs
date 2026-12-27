//! The backend oracle — FIVE-WAY: for every first-order demo, the reference tree-walker's
//! value, the decoded λ normal form, and the decoded answer of each of the three Turing machines all
//! agree: reference == λ == unary-TM == binary-TM == symbolic-TM. The TM legs are DIFFERENT MACHINES
//! compiled from the same Core (each lowers to a genuinely different tape layout and set of rules), not
//! the same machine read three ways -- which is what makes each a real leg rather than a restatement of
//! another. Runtime faults are the shared "no value" outcome (reference Runtime, λ HitCap, every TM leg
//! HitCap). Higher-order programs (map/fold, a function-valued argument) are five-way too:
//! `lower_program` defunctionalizes -- rewrites higher-order Core into the first-order subset
//! `lower_rxm` already handles -- so they run on every TM like everything else. The dual case is the
//! λ-refuses side (`LAMBDA_LIMITATION_DEMOS`/`assert_tm_only`): latent traps that λ v1 REJECTS
//! (`LowerError`) while the reference and every TM leg run them to a value. The per-category oracles
//! (tm_oracle.rs's reference==TM / rxm-interp==TM, lambda_oracle.rs's reference==λ) stay for
//! localization; this file is the unified capstone.
//!
//! The unary and binary machines are the two char machines, each with an `Encoding`. The symbolic machine
//! (`tm::symbolic`) has none, and runs with the register tapes `RegTapes::Auto` gives: its run ends as an
//! `RxmOutcome`, which rxm's decoders read. Each machine `symbolic_leg`, `tm_end` and
//! `live_frames_keep_the_outcome` run is first checked by `Machine::validate`; the other symbolic runs here are
//! not.
//!
//! This file keeps the name `three_way_oracle.rs` even though the oracle it drives is no longer three-way:
//! renaming it would break `first_order_demos_stay_synced_across_every_copy`'s path-based
//! extraction of `FIRST_ORDER_DEMOS` (by `CARGO_MANIFEST_DIR`-relative path, not by module name) for no
//! gain, so the filename/doc mismatch is a deliberate decision, not an oversight.
//!
//! DECODE IS STRUCTURAL AT EVERY WIDTH, UNDER BOTH ENCODINGS. A `Binary` instantiated at any width reads
//! a tape laid out at any other (`binary.rs`, "Reading a tape back"); `tm.rs`'s
//! `a_tape_decodes_the_same_at_every_reader_width` pins exactly that. So `run_tm_fitted` paired with a default
//! instance would work here too, and NOTHING below depends on the fitted width for correctness.
//!
//! The binary legs nonetheless run via `run_tm_fitted` and decode with `Binary::at(width)` as a
//! convenience: it keeps `at_width` on this file's executed path. CONVENTION, NOT REQUIREMENT — do not
//! cite this file as evidence that a fitted decode is necessary.

// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use proptest::prelude::*;
use redextape_core::analysis::{TokenClass, classify};
use redextape_core::core::{BinOp, Core, NodeGen};
use redextape_core::desugar::desugar;
use redextape_core::interp;
use redextape_core::lambda::{LambdaRun, MAX_REDUCTION_STEPS, decode, decode_lambda_ty_opaque, run_lambda};
use redextape_core::language::{Currying, Language, Options, ParseFor};
use redextape_core::lexer::lex;
use redextape_core::library;
use redextape_core::parser::parse;
use redextape_core::prelude::BUILTIN_NAMES;
use redextape_core::tm::symbolic::{
    Machine as SymbolicMachine, RegTapes, SymbolicRun, TapeRole, lower_for as lower_symbolic_for,
    lower_with as lower_symbolic_with, print_symbolic, resolve_reg_tapes, run_symbolic, run_symbolic_program,
    run_symbolic_program_with, simulate as simulate_symbolic, value_of_run as symbolic_value_of_run,
};
use redextape_core::tm::{
    Binary, DEFAULT_CAPS as RXM_CAPS, DescribedRun, Encoding, EncodingKind, MAX_FIELD_WIDTH, MachineKind, RunFailure,
    RxmHeader, RxmRun, TM_DEFAULT_CAPS, TmCaps, TmFile, TmRun, TmStatus, Unary, decode_rxm_reason,
    decode_rxm_ty_file_reason, decode_rxm_ty_opaque, decode_tape_reason, decode_tape_ty_opaque, lower_program,
    parse_rxm_full, parse_tm_file, parse_tm_full, print_rxm_with, print_tm_with, run_caps, run_rxm, run_tm_described,
    run_tm_fitted, simulate_final, value_of_run,
};
use redextape_core::token::TokenKind;
use redextape_core::trace::{ArithFault, RxmCursor, RxmStatus, StepEvent, TmCursor, WordTag};
use redextape_core::ty::{Ty, ground};
use redextape_core::typeck::result_type;
use redextape_core::value::Value;
use redextape_core::{RunError, run, run_in, run_with};
use redextape_test_support::{arb_expr_below, nat_program, panic_message};

use redextape_core::tm::cleanup::{cleanup, cleanup_with};
use redextape_core::tm::{
    Instr, Lowered, OptConfig, OptLevel, OptPass, Program, Reg, RxmForm, lower_program_as, lower_program_mapped,
    lower_program_mapped_with, lower_program_with, reg_label, run_tm_described_program, run_tm_described_program_as,
    run_tm_described_program_at_as, run_tm_described_program_with,
};
use std::collections::BTreeSet;

/// reference == λ == unary-TM == binary-TM == symbolic-TM, guided by the reference value's type. All five
/// must run to a value that decodes equal. A function in the result is compared as the opaque
/// `Value::Function`, the one thing every leg can report of it (see `FUNCTION_RESULT_DEMOS`). Each leg is
/// read twice, by the witness decoder and by its `_opaque` type decoder, and both must agree. `run --backend tm`
/// prints from the type decoder of the TM leg it runs; `run --backend lambda` prints a function as its normal
/// form instead.
///
/// The TM legs are DIFFERENT MACHINES compiled from the same Core, not the same machine read several
/// ways — which is what makes each a real leg rather than a restatement of another.
fn assert_three_way(src: &str) {
    assert_three_way_in(Language::Redextape, src);
}

/// `assert_three_way` over `src` written in `language`.
fn assert_three_way_in(language: Language, src: &str) {
    assert_three_way_with(language, Options::default(), src);
}

/// Run `core` through λ and the unary, binary and symbolic TMs and verify every leg's witness and
/// `_opaque` type decodes agree with `rv`.
fn assert_core_backends_agree(label: &str, core: &Core, ty: &Ty, rv: &Value) {
    let lambda = run_lambda(core, MAX_REDUCTION_STEPS);
    let tm = run_tm_fitted(core, &Unary::default(), TM_DEFAULT_CAPS).0;
    // Decoded at the width `run_tm_fitted` settled on, a convention
    // rather than a requirement (see this file's module doc).
    let (btm, bwidth) = run_tm_fitted(core, &Binary::default(), TM_DEFAULT_CAPS);
    let stm = symbolic_leg(label, core, TM_DEFAULT_CAPS);
    match (lambda, tm, btm, stm) {
        (
            LambdaRun::Reduced(nf),
            TmRun::Ran { tapes },
            TmRun::Ran { tapes: btapes },
            SymbolicRun::Ran { outcome, .. },
        ) => {
            let want = rv.observable();
            assert_eq!(decode(&nf, rv), Some(want.clone()), "reference vs λ disagree for: {label}");
            assert_eq!(decode_lambda_ty_opaque(&nf, ty), Some(want.clone()), "λ's type decode for: {label}");
            let uenc = Unary::default();
            assert_eq!(
                decode_tape_reason(&tapes, rv, &uenc).ok(),
                Some(want.clone()),
                "reference vs unary-TM disagree for: {label}"
            );
            assert_eq!(decode_tape_ty_opaque(&tapes, ty, &uenc), Some(want.clone()), "unary-TM's type decode: {label}");
            let benc = Binary::at(bwidth.expect("Binary::field_width() is always Some"));
            assert_eq!(
                decode_tape_reason(&btapes, rv, &benc).ok(),
                Some(want.clone()),
                "reference vs binary-TM disagree: {label}"
            );
            assert_eq!(
                decode_tape_ty_opaque(&btapes, ty, &benc),
                Some(want.clone()),
                "binary-TM's type decode: {label}"
            );
            assert_eq!(
                decode_rxm_reason(&outcome, rv).ok(),
                Some(want.clone()),
                "reference vs symbolic-TM disagree: {label}"
            );
            assert_eq!(decode_rxm_ty_opaque(&outcome, ty), Some(want), "symbolic-TM's type decode: {label}");
        }
        (l, t, b, s) => panic!(
            "backend oracle mismatch for {label}:\n  reference=Ok({rv:?})\n  lambda={l:?}\n  unary-tm={t:?}\n  \
             binary-tm={b:?}\n  symbolic-tm={s:?}"
        ),
    }
}

/// `assert_three_way_in` with `src` parsed under `options`, on every leg including the reference.
fn assert_three_way_with(language: Language, options: Options, src: &str) {
    let reference = run_with(language, options, src);
    let prog = parsed_with(language, options, src, &reference);
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
    let core = desugar(&prog);
    assert_mints_no_bindable_name(language, src, &core);
    let Ok(rv) = &reference else {
        let lambda = run_lambda(&core, MAX_REDUCTION_STEPS);
        let tm = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0;
        let btm = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS).0;
        let stm = symbolic_leg(src, &core, TM_DEFAULT_CAPS);
        panic!(
            "backend oracle mismatch for {src}:\n  reference={reference:?}\n  lambda={lambda:?}\n  unary-tm={tm:?}\n  binary-tm={btm:?}\n  \
             symbolic-tm={stm:?}"
        );
    };
    assert_core_backends_agree(src, &core, &ty, rv);
}

/// Like `assert_three_way_with`, except Unary TM must stop with the exact expected limit (`HitCap`
/// when `expect_unary_hit_cap` is set, otherwise `Overflow` because ZigZag cuts Unary's positive
/// range from `0..=63` to `-32..=31`). Reference, λ, and the binary and symbolic TMs must still agree on
/// both witness and `_opaque` type decoders, and Unary halting or stopping with the other status fails.
fn assert_three_way_with_unary_stop(language: Language, options: Options, src: &str, expect_unary_hit_cap: bool) {
    let reference = run_with(language, options, src);
    let prog = parsed_with(language, options, src, &reference);
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
    let core = desugar(&prog);
    assert_mints_no_bindable_name(language, src, &core);
    let Ok(rv) = &reference else {
        panic!("reference faulted for {language:?} {src}: {reference:?}");
    };
    let want = rv.observable();
    let lambda = run_lambda(&core, MAX_REDUCTION_STEPS);
    let tm = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0;
    let (btm, bwidth) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    let stm = symbolic_leg(src, &core, TM_DEFAULT_CAPS);
    let LambdaRun::Reduced(nf) = lambda else {
        panic!("λ did not reduce {src}: {lambda:?}");
    };
    assert_eq!(decode(&nf, rv), Some(want.clone()), "reference vs λ disagree for: {src}");
    assert_eq!(decode_lambda_ty_opaque(&nf, &ty), Some(want.clone()), "λ's type decode for: {src}");
    let expected_unary = if expect_unary_hit_cap { "HitCap" } else { "Overflow" };
    let ok_unary = if expect_unary_hit_cap { matches!(tm, TmRun::HitCap) } else { matches!(tm, TmRun::Overflow) };
    assert!(ok_unary, "expected unary-TM {expected_unary} for {src} ({language:?}, {options:?}), got {tm:?}");
    let TmRun::Ran { tapes: btapes } = btm else {
        panic!("binary-TM did not run {src}: {btm:?}");
    };
    let benc = Binary::at(bwidth.expect("Binary::field_width() is always Some"));
    assert_eq!(
        decode_tape_reason(&btapes, rv, &benc).ok(),
        Some(want.clone()),
        "reference vs binary-TM disagree for: {src}"
    );
    assert_eq!(decode_tape_ty_opaque(&btapes, &ty, &benc), Some(want.clone()), "binary-TM's type decode: {src}");
    let SymbolicRun::Ran { outcome, .. } = stm else {
        panic!("symbolic-TM did not run {src}: {stm:?}");
    };
    assert_eq!(
        decode_rxm_reason(&outcome, rv).ok(),
        Some(want.clone()),
        "reference vs symbolic-TM disagree for: {src}"
    );
    assert_eq!(decode_rxm_ty_opaque(&outcome, &ty), Some(want), "symbolic-TM's type decode: {src}");
}

fn assert_three_way_unary_overflow(src: &str) {
    assert_three_way_with_unary_stop(Language::Redextape, Options::default(), src, false);
}

fn assert_three_way_unary_overflow_in(language: Language, src: &str) {
    assert_three_way_with_unary_stop(language, Options::default(), src, false);
}

/// Like `assert_tm_legs_match`, except Unary TM must report `Overflow` under ZigZag's `-32..=31` range.
fn assert_tm_legs_unary_overflow(src: &str, reference: Result<Value, RunError>, core: &Core) {
    let tm = run_tm_fitted(core, &Unary::default(), TM_DEFAULT_CAPS).0;
    let (btm, bwidth) = run_tm_fitted(core, &Binary::default(), TM_DEFAULT_CAPS);
    let stm = symbolic_leg(src, core, TM_DEFAULT_CAPS);
    let Ok(rv) = reference else {
        panic!("reference faulted for {src}: {reference:?}");
    };
    assert!(matches!(tm, TmRun::Overflow), "expected unary-TM Overflow for {src}, got {tm:?}");
    let TmRun::Ran { tapes: btapes } = btm else {
        panic!("binary-TM did not run {src}: {btm:?}");
    };
    let benc = Binary::at(bwidth.expect("Binary::field_width() is always Some"));
    assert_eq!(
        decode_tape_reason(&btapes, &rv, &benc).ok(),
        Some(rv.clone()),
        "reference vs binary-TM disagree for: {src}"
    );
    let SymbolicRun::Ran { outcome, .. } = stm else {
        panic!("symbolic-TM did not run {src}: {stm:?}");
    };
    assert_eq!(decode_rxm_reason(&outcome, &rv).ok(), Some(rv), "reference vs symbolic-TM disagree for: {src}");
}

/// Why `RegTapes::Auto` never errs: it picks a count `resolve_reg_tapes` accepts.
const AUTO_RESOLVES: &str = "`RegTapes::Auto` resolves for every program";

/// Panics unless the symbolic machine `prog` lowers to with `tapes`' register tapes and the `Call` frames
/// `config` picks passes `Machine::validate`.
fn assert_symbolic_machine_is_valid(src: &str, prog: &Program, config: OptConfig, tapes: RegTapes) {
    if let Some(lowering) = lower_symbolic_for(prog, config, tapes).expect("every count here is in range") {
        assert_eq!(lowering.machine.validate(), Vec::<String>::new(), "the symbolic machine of {src} at {tapes:?}");
    }
}

/// The symbolic TM leg: `core` as built, run by `run_symbolic` under `caps` with the register tapes
/// `RegTapes::Auto` gives, once its machine is valid.
fn symbolic_leg(src: &str, core: &Core, caps: TmCaps) -> SymbolicRun {
    if let Ok(prog) = lower_program_as(core, RxmForm::AsBuilt) {
        assert_symbolic_machine_is_valid(src, &prog, OptConfig::default(), RegTapes::Auto);
    }
    run_symbolic(core, RxmForm::AsBuilt, RegTapes::Auto, caps).expect(AUTO_RESOLVES)
}

/// Panics if `core` names anything a program could bind: every `Var`, `Assign` target and binder
/// name must start with `$` or be an identifier `src` spells in `language`, or one the text of
/// `language`'s library spells that is neither a builtin nor a library function. Desugar mints only `$`
/// names, so a bare library call or a `$list_map` bound as `list_map` is caught here before any leg
/// runs. A name written after a `.` is a module's function (`List.map`), not an identifier a program
/// binds, so it is left out: a `map` bound bare would otherwise pass as `src`'s own. A library
/// function's name that `src` spells but does not bind is not allowed either, as rxC calls one bare:
/// `length({1})` must reach Core as `$c_length`.
fn assert_mints_no_bindable_name(language: Language, src: &str, core: &Core) {
    // Each language's names come from its own classifier, as the redextape lexer reads another
    // language's words differently.
    let idents = |text: &str| -> Vec<String> {
        match language {
            Language::Redextape => {
                let (tokens, _, _) = lex(text);
                tokens
                    .iter()
                    .filter(|t| t.kind == TokenKind::Ident)
                    .map(|t| text[t.span.start..t.span.end].to_string())
                    .collect()
            }
            _ => classify(language, text)
                .into_iter()
                .filter(|(span, class)| *class == TokenClass::Ident && !text[..span.start].trim_end().ends_with('.'))
                .map(|(span, _)| text[span.start..span.end].to_string())
                .collect(),
        }
    };
    // A library's function names are the same in both currying modes.
    let lib = library::of(language, true);
    let bound: Vec<String> = redextape_core::binder::nav(language, src)
        .map(|index| index.definitions().map(|d| d.name.clone()).collect())
        .unwrap_or_default();
    let mut allowed: Vec<String> =
        idents(src).into_iter().filter(|name| lib.named(name).is_none() || bound.contains(name)).collect();
    for text in library::sources_of(language) {
        allowed.extend(
            idents(text).into_iter().filter(|name| {
                !BUILTIN_NAMES.contains(&name.as_str()) && lib.functions().iter().all(|f| f.name != *name)
            }),
        );
    }
    let mut work = vec![core];
    while let Some(node) = work.pop() {
        let names: Vec<&String> = match node {
            Core::Var(_, name) | Core::Assign(_, name, _) | Core::Let { name, .. } | Core::LetRec { name, .. } => {
                vec![name]
            }
            Core::Lambda(_, params, _) => params.iter().collect(),
            Core::LetRecGroup(_, bindings, _) => bindings.iter().map(|(name, _)| name).collect(),
            Core::Nat(..)
            | Core::Int(..)
            | Core::Bool(..)
            | Core::Unit(..)
            | Core::BinOp(..)
            | Core::If(..)
            | Core::Apply(..)
            | Core::Seq(..)
            | Core::While(..)
            | Core::Fail(..)
            | Core::Demand(..) => Vec::new(),
        };
        for name in names {
            assert!(
                name.starts_with('$') || allowed.contains(name),
                "desugar minted `{name}`, which a program could bind, for: {src}"
            );
        }
        node.for_each_child(&mut |child| work.push(child));
    }
}

/// A runtime-faulting program: the reference faults (Runtime), λ's head/tail of nil is Ω (no normal
/// form), and every TM leg's fault state spins — all the same "no value" outcome. Small caps keep
/// the divergences fast.
fn assert_three_way_diverges(src: &str) {
    assert_three_way_diverges_in(Language::Redextape, src);
}

/// Assert λ and the unary, binary and symbolic TMs all hit cap on a faulting `Core` program.
fn assert_core_backends_diverge(label: &str, core: &Core) {
    assert_core_backends_diverge_within(label, core, 20_000, TmCaps { steps: 20_000, cells: 20_000 });
}

/// `assert_core_backends_diverge` with λ stopped after `reductions` steps and every TM at `caps`.
fn assert_core_backends_diverge_within(label: &str, core: &Core, reductions: u64, caps: TmCaps) {
    let lambda = run_lambda(core, reductions);
    let tm = run_tm_fitted(core, &Unary::default(), caps).0;
    let btm = run_tm_fitted(core, &Binary::default(), caps).0;
    let stm = symbolic_leg(label, core, caps);
    match (lambda, tm, btm, stm) {
        (LambdaRun::HitCap, TmRun::HitCap, TmRun::HitCap, SymbolicRun::HitCap) => {}
        (l, t, b, s) => panic!(
            "expected λ and every TM leg to diverge on {label}:\n  lambda={l:?}\n  unary-tm={t:?}\n  binary-tm={b:?}\n  \
             symbolic-tm={s:?}"
        ),
    }
}

/// `assert_three_way_diverges` over `src` written in `language`.
fn assert_three_way_diverges_in(language: Language, src: &str) {
    assert_three_way_diverges_with(language, Options::default(), src);
}

/// `assert_three_way_diverges_in` with `src` parsed under `options`.
fn assert_three_way_diverges_with(language: Language, options: Options, src: &str) {
    assert_three_way_diverges_within(language, options, src, 20_000, TmCaps { steps: 20_000, cells: 20_000 });
}

/// `assert_three_way_diverges_with` with λ stopped after `reductions` steps and every TM at `caps`.
fn assert_three_way_diverges_within(language: Language, options: Options, src: &str, reductions: u64, caps: TmCaps) {
    let reference = run_with(language, options, src);
    let core = desugar(&parsed_with(language, options, src, &reference));
    assert_mints_no_bindable_name(language, src, &core);
    if !matches!(reference, Err(RunError::Runtime(_))) {
        let lambda = run_lambda(&core, reductions);
        let tm = run_tm_fitted(&core, &Unary::default(), caps).0;
        let btm = run_tm_fitted(&core, &Binary::default(), caps).0;
        let stm = symbolic_leg(src, &core, caps);
        panic!(
            "expected reference/λ/every TM leg to diverge on {src}:\n  reference={reference:?}\n  lambda={lambda:?}\n  unary-tm={tm:?}\n  binary-tm={btm:?}\n  \
             symbolic-tm={stm:?}"
        );
    }
    assert_core_backends_diverge_within(src, &core, reductions, caps);
}

/// A program the λ backend refuses to lower in v1 (`LowerError`),
/// while the reference and every TM leg agree on the value.
fn assert_tm_only(src: &str) {
    assert_tm_only_in(Language::Redextape, src);
}

/// `assert_tm_only` over `src` written in `language`.
fn assert_tm_only_in(language: Language, src: &str) {
    let reference = run_in(language, src);
    let core = desugar(&parsed(language, src, &reference));
    assert_mints_no_bindable_name(language, src, &core);
    assert!(
        matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::LowerError(_)),
        "λ should refuse the v1 latent trap: {src}"
    );
    assert_tm_legs_match(src, reference, &core);
}

/// The reference and every TM leg agree on the value, and λ gives no other: a λ refusal, a cap or a normal form
/// that does not decode passes, a different value fails.
fn assert_tm_legs_agree(src: &str) {
    assert_tm_legs_agree_in(Language::Redextape, src);
}

/// `assert_tm_legs_agree` over `src` written in `language`.
fn assert_tm_legs_agree_in(language: Language, src: &str) {
    let reference = run_in(language, src);
    let core = desugar(&parsed(language, src, &reference));
    if let (Ok(rv), LambdaRun::Reduced(nf)) = (&reference, run_lambda(&core, MAX_REDUCTION_STEPS))
        && let Some(value) = decode(&nf, rv)
    {
        assert_eq!(value, rv.observable(), "λ answered another value for {src}");
    }
    assert_tm_legs_match(src, reference, &core);
}

/// Every TM leg runs `core` to the reference's value.
fn assert_tm_legs_match(src: &str, reference: Result<Value, RunError>, core: &Core) {
    let tm = run_tm_fitted(core, &Unary::default(), TM_DEFAULT_CAPS).0;
    let (btm, bwidth) = run_tm_fitted(core, &Binary::default(), TM_DEFAULT_CAPS);
    let stm = symbolic_leg(src, core, TM_DEFAULT_CAPS);
    match (reference, tm, btm, stm) {
        (Ok(rv), TmRun::Ran { tapes }, TmRun::Ran { tapes: btapes }, SymbolicRun::Ran { outcome, .. }) => {
            assert_eq!(
                decode_tape_reason(&tapes, &rv, &Unary::default()).ok(),
                Some(rv.clone()),
                "reference vs unary-TM disagree for: {src}"
            );
            let benc = Binary::at(bwidth.expect("Binary::field_width() is always Some"));
            assert_eq!(
                decode_tape_reason(&btapes, &rv, &benc).ok(),
                Some(rv.clone()),
                "reference vs binary-TM disagree for: {src}"
            );
            assert_eq!(
                decode_rxm_reason(&outcome, &rv).ok(),
                Some(rv.clone()),
                "reference vs symbolic-TM disagree for: {src}"
            );
        }
        (r, t, b, s) => panic!(
            "reference vs TM mismatch for {src}:\n  reference={r:?}\n  unary-tm={t:?}\n  binary-tm={b:?}\n  symbolic-tm={s:?}"
        ),
    }
}

/// `src` parsed in `language`, for a twin in this file whose reference leg ran it with `run_in`.
///
/// The reference must refuse `src` when this parse does: one that ran it read `src` in another
/// language, and the legs would be compared against a value from a program the oracle never built.
/// Asserted before the parse's own assertion because a twin's test drives it in a language whose
/// front-end refuses the program, and the first assertion to fail hides every later one: this is the
/// one place the reference's read of the language and the parse's meet.
fn parsed(language: Language, src: &str, reference: &Result<Value, RunError>) -> redextape_core::ast::Program {
    parsed_with(language, Options::default(), src, reference)
}

/// `parsed` under `options`, for a reference that ran `src` with `run_with` and the same options.
fn parsed_with(
    language: Language,
    options: Options,
    src: &str,
    reference: &Result<Value, RunError>,
) -> redextape_core::ast::Program {
    let (prog, ds) = language.parse_with(src, ParseFor::Run, options);
    assert!(
        ds.is_empty() || matches!(reference, Err(RunError::Static(_))),
        "the reference ran {src:?}, which does not parse as {}: {reference:?}",
        language.label()
    );
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    prog.unwrap()
}

/// Panics unless `twin` stops at `parsed`'s parse assertion with `language`'s refusal. A twin whose
/// reference ran its program as redextape stops at `parsed`'s agreement check instead, and one whose
/// parse read redextape stops at a later assertion, a leg's mismatch or the reference's own check, so
/// either read going wrong fails this.
fn assert_refused_by_its_parse(language: Language, twin: impl FnOnce()) {
    let refusal = match language {
        Language::C => "expected a function, found",
        Language::Ml => "a top-level item is a `let`",
        Language::Redextape => unreachable!("the program is written in redextape"),
    };
    let msg = panic_message(twin).expect("the oracle passed a program its language cannot parse");
    assert!(msg.starts_with("parse errors: "), "stopped somewhere other than the parse: {msg}");
    assert!(msg.contains(refusal), "{msg}");
}

/// Each twin runs and parses its program in the language it is given. Each program is one its twin
/// passes as redextape, so a twin that read it as redextape anywhere would not stop at the refusal.
#[test]
fn the_oracle_reads_its_program_in_the_language_it_is_given() {
    for language in [Language::C, Language::Ml] {
        assert_refused_by_its_parse(language, || assert_three_way_in(language, "fn f(x) { x } f(1)"));
    }
}

#[test]
fn the_diverging_oracle_reads_its_program_in_the_language_it_is_given() {
    for language in [Language::C, Language::Ml] {
        assert_refused_by_its_parse(language, || assert_three_way_diverges_in(language, FAULT_DEMOS[0]));
    }
}

#[test]
fn the_tm_only_oracle_reads_its_program_in_the_language_it_is_given() {
    for language in [Language::C, Language::Ml] {
        assert_refused_by_its_parse(language, || assert_tm_only_in(language, LAMBDA_LIMITATION_DEMOS[0]));
    }
}

#[test]
fn the_tm_legs_oracle_reads_its_program_in_the_language_it_is_given() {
    for language in [Language::C, Language::Ml] {
        assert_refused_by_its_parse(language, || assert_tm_legs_agree_in(language, CAPTURE_BOX_DEMOS[0]));
    }
}

#[test]
fn the_tm_refusal_oracle_reads_its_program_in_the_language_it_is_given() {
    for language in [Language::C, Language::Ml] {
        assert_refused_by_its_parse(language, || assert_tm_legs_refuse_in(language, CAPTURE_REFUSED_DEMOS[0]));
    }
}

#[test]
fn the_lambda_refusal_oracle_reads_its_program_in_the_language_it_is_given() {
    for language in [Language::C, Language::Ml] {
        assert_refused_by_its_parse(language, || assert_lambda_refuses_in(language, MUTABLE_LAMBDA_REFUSALS[0]));
    }
}

/// The capability the binary encoding exists for, stated as an executable claim: `100 * 100` is
/// `TmRun::Overflow` under unary at EVERY width up to the 64-cell ceiling, and a value under binary.
///
/// The unary half is not incidental — it is the control. Without it this test would pass just as well
/// if binary were secretly falling back to unary, or if the ceiling had been raised for both.
///
/// Uses `run_tm_fitted` and decodes with `Binary::at(width)` at the width the fit
/// settled on. Decode is structural at every width, so this is a convention, not a requirement (see
/// the module doc).
#[test]
fn binary_computes_what_unary_cannot_represent() {
    let (prog, ds) = parse("100 * 100");
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let core = desugar(&prog.unwrap());
    // The encodings' field ranges only: the symbolic machine has no field.
    assert!(
        matches!(run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::Overflow),
        "unary must still report Overflow — otherwise this test proves nothing about binary"
    );
    let (btm, bwidth) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    match btm {
        TmRun::Ran { tapes } => {
            let benc = Binary::at(bwidth.expect("Binary::field_width() is always Some"));
            assert_eq!(decode_tape_reason(&tapes, &Value::Int(0), &benc).ok(), Some(Value::Int(10_000)));
        }
        other => panic!("binary should compute 100 * 100: {other:?}"),
    }
}

/// A tape produced by one encoding must NOT decode through the other: this pins that the encoding is
/// load-bearing all the way through the decode, heap half included.
#[test]
fn a_binary_tape_does_not_decode_as_unary() {
    let (prog, ds) = parse("let xs: List<Nat> = [1, 2, 3]; xs");
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let core = desugar(&prog.unwrap());
    let expected = Value::list_of_nats(&[1, 2, 3]);
    // One char encoding's tape read as the other's; the symbolic machine's cells are read by no encoding.
    let (btm, bwidth) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    let TmRun::Ran { tapes } = btm else { panic!("binary should run a list literal") };
    let benc = Binary::at(bwidth.expect("Binary::field_width() is always Some"));
    assert_eq!(decode_tape_reason(&tapes, &expected, &benc).ok(), Some(expected.clone()));
    assert_ne!(
        decode_tape_reason(&tapes, &expected, &Unary::default()).ok(),
        Some(expected),
        "a binary tape read as unary must not produce the right answer"
    );
}

/// The full first-order demo suite — arithmetic, comparison, if, let/let-mut/assign/while/seq,
/// calls & recursion, list construction & access, higher-order programs that `run_tm_fitted` defunctionalizes
/// before lowering (a function passed as a value, `map`/`fold`), and MUTUALLY RECURSIVE /
/// FORWARD-REFERENCING `fn`s (`Core::LetRecGroup`). Every value stays « MAX_FIELD_WIDTH (64) and every
/// program runs to a value on ALL THREE backends. (The latent traps that λ v1 REJECTS live in
/// LAMBDA_LIMITATION_DEMOS below — they are not three-way.)
const FIRST_ORDER_DEMOS: &[&str] = &[
    "1 + 2 * 3",
    "3 - 5",
    "if 2 > 1 { 10 } else { 20 }",
    "if 1 == 2 { 10 } else { 20 }",
    "let x: Nat = 40; x + 2",
    "let x = 1; let y = x + x; y * 3",
    "let mut x = 1; x = x + 10; x = x * 2; x",
    "let mut n = 4; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc",
    "let add1 = |x: Nat| x + 1; add1(41)",
    "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)",
    "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(4)",
    "fn add1(x) { x + 1 } fn pair_sum(a, b) { a + b } pair_sum(1, add1(2))",
    "is_empty(nil)",
    "is_empty(cons(1, nil))",
    "[1, 2, 3]",
    "cons(1, cons(2, nil))",
    "head(cons(7, nil))",
    "tail(cons(7, nil))",
    "head(cons(1, cons(2, nil)))",
    "tail(cons(1, cons(2, nil)))",
    "head(tail(cons(1, cons(2, nil))))",
    "head([1, 2, 3])",
    "tail([1, 2, 3])",
    // Higher-order: a function received as a value, defunctionalized before lowering.
    "fn apply2(f, x) { f(x) } fn add1(x) { x + 1 } apply2(add1, 5)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn add1(x) { x + 1 } [3, 1, 2].map(add1)",
    // Higher-order with immutable capture: `|x| x + n` captures `n` by value.
    "let n = 5; fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } [1, 2, 3].map(|x| x + n)",
    "\
        fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
        fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }\n\
        fn add(a, b) { a + b }\n\
        fn add1(x) { x + 1 }\n\
        fold([3, 1, 2].map(add1), 0, add)",
    // Higher-order currying: a value-lambda whose body is ANOTHER value-lambda (`|y| |z| y + z`). Both
    // nested closures get guaranteed-unique anon names; this defuncs three-way to 9.
    "fn ap(f, x) { f(x) } let add = |y| |z| y + z; ap(ap(add, 4), 5)",
    // MUTUAL RECURSION (Core::LetRecGroup): each member is observably DIFFERENT at every level (not
    // merely in its base case), so a backend that permuted the group's members would compute a
    // plausible WRONG value rather than agree.
    "fn is_even(n){ if n == 0 { true } else { is_odd(n - 1) } } \
     fn is_odd(n){ if n == 0 { false } else { is_even(n - 1) } } is_even(4)",
    // The ODD argument is not a duplicate: its answer comes out of the OTHER member's base case. A
    // backend that COLLAPSED the pair (both names resolving to `is_even`) still answers `true` at
    // every even argument, so the even case alone would agree with the reference under that mutant —
    // see `lambda/lower.rs`'s own group test.
    "fn is_even(n){ if n == 0 { true } else { is_odd(n - 1) } } \
     fn is_odd(n){ if n == 0 { false } else { is_even(n - 1) } } is_even(5)",
    // A FORWARD REFERENCE with no cycle: `a` is a one-member component that must still be emitted
    // INSIDE `b`, so this pins dependency order rather than grouping.
    "fn a(n){ b(n) + 1 } fn b(n){ n * 2 } a(3)",
    // THREE members, not two — an n-ary bug can happen to work at n = 2. Each member contributes its
    // own constant at its own level (1/2/4), so the answer 1+2+4+1 = 8 identifies the exact rotation
    // of the cycle; any rotation of the three bodies gives a different number.
    "fn s0(n){ if n == 0 { 0 } else { 1 + s1(n - 1) } } \
     fn s1(n){ if n == 0 { 0 } else { 2 + s2(n - 1) } } \
     fn s2(n){ if n == 0 { 0 } else { 4 + s0(n - 1) } } s0(4)",
    // A group that reaches the backends THROUGH `defunc`. Every group case above lowers via `lower_rxm`
    // directly, so none exercises `defunc`'s group handling — peeling a `LetRecGroup` and re-emitting it
    // as one ordered unit. `id` is used as a VALUE, which is what routes the program through `defunc`;
    // `ev`/`od` stay a genuine cycle inside it. The answer comes out of whichever member's base case the
    // parity reaches, so a collapsed or rotated group is caught.
    "fn ev(n,k){ if n == 0 { k(1) } else { od(n - 1, k) } } \
     fn od(n,k){ if n == 0 { k(0) } else { ev(n - 1, k) } } fn id(x){ x } ev(4, id)",
    "fn ev(n,k){ if n == 0 { k(1) } else { od(n - 1, k) } } \
     fn od(n,k){ if n == 0 { k(0) } else { ev(n - 1, k) } } fn id(x){ x } ev(3, id)",
    // A FORWARD reference through `defunc` (no cycle): `f` names `g` before `g` is defined, and `g`
    // is value-used, so the dependency ordering and the dispatcher interact.
    "fn ap(h,x){ h(x) } fn f(n){ ap(g, n) } fn g(n){ n + 1 } f(3)",
    // A fn both CALLED BY NAME and USED AS A VALUE. Non-commutative at arity 2, so a forwarder with
    // swapped arguments cannot pass: 5 + 7 = 12.
    "fn sub(a, b) { a - b } fn ap2(g, a, b) { g(a, b) } sub(9, 4) + ap2(sub, 10, 3)",
    // RECURSIVE and value-used — the reason the class is large: `analyze` counts a self-call as
    // `name_called`, so every recursive fn used as a value is BOTH. 10 + 3 = 13.
    "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } fn ap(g, x) { g(x) } ap(sum, 4) + sum(2)",
    // `map` itself passed as a value while ALSO being called by name. Its body dispatches at arity 1
    // and it is value-used at arity 2, so the two dispatchers are distinct. `map` calls itself by
    // name, so the plain call graph has a cycle through `map` -- the interesting claim is about the
    // DISPATCHER graph instead: `$apply2 -> map -> $apply1 -> add1` has no cycle through dispatchers.
    // 2 + 6 = 8.
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
     fn add1(x) { x + 1 }\n\
     fn ap2(g, a, b) { g(a, b) }\n\
     head(map([1, 2], add1)) + head(ap2(map, [5, 6], add1))",
    // A forwarding arm (BOTH: `b`, called by name AND used as a value) SHARING one dispatcher with a
    // normal arm (value-only: `v`), at BOTH possible tag positions. Every BOTH demo above has its
    // forwarder as the SOLE arm of its `$applyN`, so a per-arm parameter-binding defect -- the
    // forwarder must bind NO params so `$a_i` reaches the call directly, while a normal arm must bind
    // its own -- would compile and pass unnoticed. Tags are assigned in declaration order per arity:
    // in the first program below `v` is tag 0 (normal arm) and `b` is tag 1 (forwarder); in the
    // second, the two `fn`s are declared in the opposite order, so `b` is tag 0 (forwarder) and `v`
    // is tag 1 (normal arm). `v` (x*10) and `b` (x+1) are value-distinguishable, so a tag mix-up or a
    // mis-bound param changes the answer rather than staying silent: 10 + 2 + 6 = 18.
    "fn v(x) { x * 10 } fn b(x) { x + 1 } fn ap(g, x) { g(x) } ap(v, 1) + ap(b, 1) + b(5)",
    "fn b(x) { x + 1 } fn v(x) { x * 10 } fn ap(g, x) { g(x) } ap(v, 1) + ap(b, 1) + b(5)",
    // A user `fn` shadowing a list builtin. `defunc` synthesizes `$head($clos)` for its dispatcher
    // tag test, and `lower_rxm` resolves a bound function BEFORE the builtin table — so with the
    // bare name this would silently miscompile. The `$` form is unforgeable in user source, so
    // scaffolding is uncapturable. 2 + 3 = 5.
    "fn head(x) { x + 1 } fn ap(g, x) { g(x) } fn add1(y) { y + 1 } head(1) + ap(add1, 2)",
    // The same shadowing where the shadowing function is ALSO the value being dispatched. 2 + 3 = 5.
    "fn head(x) { x + 1 } fn ap(g, x) { g(x) } head(1) + ap(head, 2)",
    // A user `fn tail` shadowing the builtin — but unlike the `head` pair above, a `tail`-shaped twin
    // of THAT demo (`fn tail(x){x+1} fn ap(g,x){g(x)} tail(1)+ap(tail,2)`) is VACUOUS: `$head` is
    // called unconditionally by every dispatcher (the tag test), but `$tail` is only called by
    // `tail1()` to unpack a dispatcher arm's CAPTURED env, and that program's closures capture
    // nothing, so `tail1()` is never invoked and the demo could not detect a reverted `$tail`->`tail`
    // regression. Here `tail` is BOTH called by name (`tail(3)`) and used as a value (`ap(tail, 2)`),
    // so it is KEPT — a real top-level `tail` binder exists for scaffolding to collide with — and the
    // sibling value-lambda `|y| y + n` at the SAME arity captures `n`, forcing its dispatcher arm to
    // call `tail1()` to unpack `$env`. 4 + 3 + 12 = 19.
    "let n = 7; fn tail(x) { x + 1 } fn ap(g, y) { g(y) } tail(3) + ap(tail, 2) + ap(|y| y + n, 5)",
    // `nil` is the FOURTH synthesized scaffolding name (the closed-function-value closure's env, the
    // dispatcher's fault sentinel, the env-list terminator), and `rewrite_value_name`'s bare-`"nil"`
    // check must come AFTER its `tags` check — otherwise a user `fn nil`, itself USED AS A VALUE,
    // compiles to the empty list instead of `cons(tag, $nil)`, and the dispatcher's `$head($clos)`
    // tag test faults on it. `nil` is not a keyword in this language (see `prelude.rs`'s module
    // doc), so a user `fn nil` SHADOWS the empty list exactly as the reference interpreter's frame
    // lookup does — the reference evaluates this to 5. `defunc.rs`'s `rewrite_value_name` says why the
    // check order matters.
    "fn nil(x) { x + 5 } fn ap(g, x) { g(x) } ap(nil, 0)",
    // A user `fn nil` called by name ONLY (never itself used as a value) sharing a program with an
    // unrelated CLOSED function-value (`add1`, passed to `ap`). Without the `$nil` alias, `add1`'s
    // closed closure would be built as `cons(tag, nil)` — a bare `nil` that `lower_rxm`'s
    // `reject_fn_value` would flag as a value-use of the user's KEPT `fn nil`, rejecting the whole
    // program on every lowering backend even though `nil` itself is never value-used anywhere.
    // 2 + 3 = 5.
    "fn nil(x) { x + 1 } fn ap(g, x) { g(x) } fn add1(y) { y + 1 } nil(1) + ap(add1, 2)",
    // A user `fn cons` shadowing the list builtin — the `cons`-shaped twin of the `head`/`tail` pair
    // above. `defunc` builds every closure as `$cons(tag, env)`, so a bare `cons` here would let this
    // user function capture the closure representation itself — `add1`'s closed closure would become
    // `(tag + env)` (the user's `cons` computes `a + b`, not a pair), and the dispatcher's
    // `$head($clos)` tag test would then read that number as a list. 3 + 7 = 10.
    "fn cons(a, b) { a + b } fn ap2(g, a, b) { g(a, b) } cons(1, 2) + ap2(cons, 3, 4)",
];

/// Programs whose result is a function, bare or in a list. No backend but the reference keeps anything
/// of a function that another could also report (λ reduces it to a term with no link to its source, the
/// machines to a tag the compiler numbers on its own), so the oracle compares each as the opaque
/// `Value::Function`: what it shows is that every leg halted with a function where the type says one
/// is. A bare builtin (`head` alone) is left out, because only the reference runs one as a value.
/// `redextape-native/tests/native_oracle.rs` and `redextape-clif/tests/leg.rs` copy this list; see
/// `function_result_demos_stay_synced_with_every_copy`.
const FUNCTION_RESULT_DEMOS: &[&str] = &[
    "|x| x + 1",
    "fn f(x) { x + 1 } f",
    "let g = |x| x; g",
    "[|x| x]",
    "let xs = [1, 2]; |y| head(xs) + y",
    "[|x| x, |y| y + 1]",
    // A curried call returns the inner closure, its environment holding the 4.
    "let add = |y| |z| y + z; add(4)",
    "fn f(x) { x + 1 } fn g(x) { x * 2 } if true { g } else { f }",
    // Nested, with an empty inner list: the type decode memoizes per type, and λ nests Scott lists.
    "[[|x| x], [], [|y| y + 1, |z| z]]",
];

/// Tuples: built, projected, destructured, nested, in lists, through recursion and a loop, holding a
/// function, and next to a user `fn head`, which the desugar's `$head` must not call. A tuple is a list
/// of its parts, so no backend gains a node, instruction or builtin, and each decoder reads them by the
/// parts' types.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list; see
/// `tuple_demos_stay_synced_with_every_copy`.
const TUPLE_DEMOS: &[&str] = &[
    "(1, true)",
    "let t = ((1, 2), [3]); t.0.1 + head(t.1)",
    "fn swap(p) { let (a, b) = p; (b, a) } (swap((1, true)), swap((false, 2)))",
    "[(1, 2), (3, 4)]",
    "fn sum(ps) { if is_empty(ps) { 0 } else { let (a, b) = head(ps); a * b + sum(tail(ps)) } } sum([(1, 2), (3, 4)])",
    "let mut p = (0, 1); let mut n = 5; while n > 0 { let (a, b) = p; p = (b, a + b); n = n - 1; } p",
    "(|x| x + 1, 2)",
    "fn head(x) { x + 1 } (1, 2).1",
    "('1', \"2 3\")",
];

/// Runtime-faulting programs: the reference faults, λ and every TM leg diverge — all "no value".
const FAULT_DEMOS: &[&str] = &["head(nil)", "tail(nil)"];

/// `/` and `%`, truncating: a quotient, a remainder, a gcd by repeated `%`, and a call whose caller reads a
/// local after it, on `Int` and then on `Nat`, whose instructions are their own, run three-way
/// as `FIRST_ORDER_DEMOS` is. `redextape-native/tests/native_oracle.rs` and
/// `redextape-native/tests/llvm_oracle.rs` copy this list; see `div_mod_demos_stay_synced_with_every_copy`.
const DIV_MOD_DEMOS: &[&str] = &[
    "17 / 5",
    "17 % 5",
    // Euclid by `%`, through three calls: gcd(9, 6), gcd(6, 3), gcd(3, 0).
    "fn gcd(a, b) { if b == 0 { a } else { gcd(b, a % b) } } gcd(9, 6)",
    // The caller reads `a` after the call, so a gadget that leaves the STACK other than it found it
    // shifts the caller's frame and the sum comes out wrong.
    "fn f(n) { n % 3 + n / 2 } let a = 7; f(a) + a",
    "let a: Nat = 17; a / 5",
    "let a: Nat = 17; a % 5",
    "fn gcd(a: Nat, b) { if b == 0 { a } else { gcd(b, a % b) } } gcd(9, 6)",
    "fn f(n: Nat) { n % 3 + n / 2 } let a = 7; f(a) + a",
];

/// A zero divisor faults as `head(nil)` does: the reference's `RuntimeError`, λ's Ω and the TM's
/// `.fault` spin, so it runs as `FAULT_DEMOS` is. Copied with `DIV_MOD_DEMOS`.
const DIV_MOD_FAULT_DEMOS: &[&str] = &["7 / 0", "7 % 0", "let a: Nat = 7; a / 0", "let a: Nat = 7; a % 0"];

/// `match`: list, number, string, character, tuple, boolean and nested patterns, alternatives that
/// bind, guards that fall through, an arm whose faulting body is never taken, a nested `let` pattern,
/// and user `fn head`, `tail` and `is_empty`, which the lowering's `$` names must not call. A `match`
/// lowers to `let` and `if`, so no backend gains a node, instruction or builtin.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list and
/// `MATCH_FAULT_DEMOS`; see `match_demos_stay_synced_with_every_copy`.
const MATCH_DEMOS: &[&str] = &[
    "fn sum(xs) { match xs { [] => 0, [h, t @ ..] => h + sum(t) } } sum([1, 2, 3])",
    "fn c(n) { match n { 0 | 1 => 10, x if x > 10 => 20, _ => 30 } } [c(1), c(11), c(5)]",
    "fn g(s) { match s { \"12\" => 1, \"\" => 0, _ => 2 } } [g(\"12\"), g(\"\"), g(\"1\"), g(\"13\"), g(\"123\")]",
    "match '2' { '1' => 1, '2' => 2, _ => 3 }",
    "fn zip(xs, ys) { match (xs, ys) { ([x, xt @ ..], [y, yt @ ..]) => cons((x, y), zip(xt, yt)), _ => [] } } zip([1, 2, 3], [true, false])",
    "match (0, 5) { (x, 0) | (0, x) => x, _ => 9 }",
    "match [3, 4] { [a, ..] if a > 5 => 1, [a, b] => a * b, _ => 0 }",
    "fn both(p) { match p { (true, true) => 1, (true, false) | (false, true) => 2, (false, false) => 3 } } [both((true, true)), both((false, true)), both((false, false))]",
    "fn f(xs) { match xs { [x, ..] => match x { 0 => 1, _ => 2 }, [] => 0 } } [f([0]), f([5]), f([])]",
    "match 1 { 0 => head([]), _ => 7 }",
    "let (a, (b, c)) = (1, (2, 3)); a + b + c",
    "fn head(x) { x + 1 } fn tail(x) { x } fn is_empty(_x) { false } match [7, 8] { [] => 0, [a, b] => a + b, _ => 1 }",
    "fn pick(n: Nat) -> Nat { match n { 0 => return 7, _ => n } } [pick(0), pick(3)]",
];

/// A one-item list misses the first arm, so the fallback's own `head(tail(xs))` faults: the reference's
/// `RuntimeError`, λ's Ω and the TM's `.fault` spin, as `FAULT_DEMOS` are. Copied with `MATCH_DEMOS`.
const MATCH_FAULT_DEMOS: &[&str] = &[
    "fn second(xs) { match xs { [_, b, ..] => b, _ => head(tail(xs)) } } second([1])",
    // Using the binding demands the scrutinee even on λ.
    "match head([]) { n => n }",
    // No arm reads the scrutinee, so normal order alone would skip it: λ walks it first, as the strict
    // legs work it out first, and a `let` condition is a match too.
    "match head([]) { _ => 7 }",
    "if let _ = panic(\"head\") { 1 } else { 2 }",
    "while let _ = panic(\"head\") { break; } 7",
];

/// Strings and characters, every code point below 64 so the unary leg holds it (a Char is its code
/// point, a String the cons list of them). A String, `""`, a Char, `List<Char>` and `List<String>`
/// results; each conversion called directly and by UFCS; the escapes; a reversed string; a character
/// counted through `code`; a user `fn code` capturing the builtin; and `chars` in a program with a
/// function value, which only `defunc` lowers and only it reads `BUILTIN_FNS`.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list; see
/// `string_demos_stay_synced_with_every_copy`.
const STRING_DEMOS: &[&str] = &[
    "\"12 3\"",
    "\"\"",
    "'!'",
    "chars(\"1+2\")",
    "\"1+2\".chars()",
    "[\"0\", \"\", \"#!\"]",
    "string(['4', '2'])",
    "['4', '2'].string()",
    "code('0')",
    "'0'.code()",
    "char(33)",
    "let n = 33; n.char()",
    "\"\\t\\n\\\"\\'\\0\\u{21}\"",
    "fn rev(xs, acc) { if is_empty(xs) { acc } else { rev(tail(xs), cons(head(xs), acc)) } } \
     string(rev(chars(\"123\"), nil))",
    "fn count(xs, n) { if is_empty(xs) { 0 } else { let here = if code(head(xs)) == n { 1 } else { 0 }; \
     here + count(tail(xs), n) } } count(chars(\"1121\"), code('1'))",
    "fn code(c) { 7 } code('0')",
    "fn ap(g, x) { g(x) } ap(|s| chars(s), \"12\")",
];

/// Latent-trap programs the λ backend REJECTS in v1 (an immutable `let` shadowing a mutable
/// variable; a `fn` inside a mutation region — λ returns `LowerError` rather than silently
/// miscompile; and the two closures over a mutable commented below), while the reference and every
/// TM leg run them to a value. Asserted reference == each TM leg, and λ is `LowerError`.
const LAMBDA_LIMITATION_DEMOS: &[&str] = &[
    "let mut x = 1; x = x + 1; let x = x + 10; x",
    "let mut acc = 0; fn bump(n) { n + 1 } acc = bump(acc); acc = bump(acc); acc",
    // A value-used closure captures a MUTABLE, observed by-reference. λ rejects a closure using a
    // mutable variable of its body, as it lowers with no store; the reference (by-reference) and the
    // boxed TM (defunc boxes the capture) agree at 10.
    "let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)",
    // An EFFECTFUL closure body (`c = c + 1`) that mutates its boxed capture on each call,
    // called twice via a higher-order `twice`. λ rejects with `StatefulClosure`; the reference and the
    // boxed TM both land on 2 (0 -> 1 -> 2).
    "let mut c = 0; fn twice(g) { g(0); g(0); } let bump = |x| { c = c + 1; c }; twice(bump); c",
];

#[test]
fn three_way_oracle_on_the_first_order_suite() {
    for src in FIRST_ORDER_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn three_way_oracle_on_div_mod() {
    for src in DIV_MOD_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn three_way_oracle_on_match() {
    for src in MATCH_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn three_way_oracle_on_tuples() {
    for src in TUPLE_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn three_way_oracle_on_function_results() {
    for src in FUNCTION_RESULT_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn three_way_oracle_on_strings_and_chars() {
    for src in STRING_DEMOS {
        assert_three_way(src);
    }
}

/// Letters, whose code points are 64 and up: reference == λ == binary-TM == symbolic-TM, each machine
/// read by both decoders, while unary reports `Overflow` as the control, as
/// `binary_computes_what_unary_cannot_represent` does for `100 * 100`. Without that half, this would pass
/// as well if a String were somehow stored below the unary ceiling.
#[test]
fn letters_run_on_every_leg_but_unary() {
    for src in ["\"hi\"", "'z'", "chars(\"Ab\")", "code('a')", "[\"ok\", \"\"]", "char(code('a') + 1)"] {
        assert_letters_run_on_every_leg_but_unary(src);
    }
}

/// Reference == λ == binary-TM == symbolic-TM on `src`, each machine read by both decoders, and unary's
/// `Overflow` as the control `letters_run_on_every_leg_but_unary` describes.
fn assert_letters_run_on_every_leg_but_unary(src: &str) {
    assert_letters_run_on_every_leg_but_unary_in(Language::Redextape, src);
}

/// `assert_letters_run_on_every_leg_but_unary` over `src` written in `language`.
fn assert_letters_run_on_every_leg_but_unary_in(language: Language, src: &str) {
    {
        let reference = run_in(language, src);
        let prog = parsed(language, src, &reference);
        let reference = reference.unwrap_or_else(|e| panic!("reference run failed for {src}: {e:?}"));
        let want = reference.observable();
        let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
        let core = desugar(&prog);
        let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("λ did not reduce {src}") };
        assert_eq!(decode(&nf, &reference), Some(want.clone()), "reference vs λ disagree for: {src}");
        assert_eq!(decode_lambda_ty_opaque(&nf, &ty), Some(want.clone()), "λ's type decode for: {src}");
        assert!(
            matches!(run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::Overflow),
            "unary must report Overflow for {src}, or this test proves nothing about the letters"
        );
        let (btm, bwidth) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
        let TmRun::Ran { tapes } = btm else { panic!("binary did not run {src}: {btm:?}") };
        let benc = Binary::at(bwidth.expect("Binary::field_width() is always Some"));
        assert_eq!(
            decode_tape_reason(&tapes, &reference, &benc).ok(),
            Some(want.clone()),
            "reference vs binary-TM for: {src}"
        );
        assert_eq!(decode_tape_ty_opaque(&tapes, &ty, &benc), Some(want.clone()), "binary-TM's type decode for: {src}");
        // The symbolic machine has no field, so it runs them too.
        let symbolic = symbolic_leg(src, &core, TM_DEFAULT_CAPS);
        let SymbolicRun::Ran { outcome, .. } = symbolic else {
            panic!("the symbolic TM did not run {src}: {symbolic:?}")
        };
        assert_eq!(
            decode_rxm_reason(&outcome, &reference).ok(),
            Some(want.clone()),
            "reference vs symbolic-TM for: {src}"
        );
        assert_eq!(decode_rxm_ty_opaque(&outcome, &ty), Some(want), "symbolic-TM's type decode for: {src}");
    }
}

/// Each function-result demo written as `emit` writes a `.rxm` file and a `.tm` file of each machine, parsed
/// back, run, and decoded as `redextape run` decodes a file's result: every closure a compiled program
/// builds passes the closure check, so each reads as the reference prints it.
#[test]
fn function_result_demos_read_back_from_their_files() {
    read_back_from_files(FUNCTION_RESULT_DEMOS);
}

/// The tuple demos the same way: each file's header names the tuple type, read back by `parse_ty`, and
/// the decoders read each part at its own type.
#[test]
fn tuple_demos_read_back_from_their_files() {
    read_back_from_files(TUPLE_DEMOS);
}

fn read_back_from_files(demos: &[&str]) {
    for src in demos {
        let want = run(src).unwrap_or_else(|e| panic!("{src}: {e:?}")).observable();
        let prog = parse(src).0.unwrap();
        let (core, ty) = (desugar(&prog), result_type(&prog).unwrap());
        let header = RxmHeader::for_type(&ty).unwrap_or_else(|| panic!("{src} gets an rxm header"));
        let doc = parse_rxm_full(&print_rxm_with(&lower_program(&core).unwrap(), &header));
        let (Some(listing), Some(header)) = (doc.program, doc.header) else { panic!("{src}: {:?}", doc.diagnostics) };
        let mut cursor = RxmCursor::new(&listing, RXM_CAPS);
        for _ in cursor.by_ref() {}
        assert_eq!(cursor.status(), Some(&RxmStatus::Halted), "{src}");
        let got =
            decode_rxm_ty_file_reason(cursor.rr(), cursor.rr_tag(), cursor.heap(), cursor.heap_tags(), &header.result);
        assert_eq!(got, Ok(want.clone()), ".rxm of {src}");
        for &kind in MachineKind::ALL {
            let got = match kind {
                MachineKind::Unary | MachineKind::Binary => {
                    let d = run_tm_described(&core, char_encoding(kind), ty.clone(), TM_DEFAULT_CAPS)
                        .unwrap_or_else(|e| panic!("{src}: {e:?}"));
                    let doc = parse_tm_full(&print_tm_with(&d.machine, &d.header));
                    let (Some(m), Some(h)) = (doc.machine, doc.header) else { panic!("{src}: {:?}", doc.diagnostics) };
                    let (tapes, state, status, _) = simulate_final(&m, &h.init(m.tapes), run_caps(&h));
                    value_of_run(&m, &h, &tapes, state, status)
                }
                MachineKind::Symbolic => symbolic_value_from_its_file(src, &core, &ty),
            };
            assert_eq!(got, Ok(want.clone()), ".tm ({kind:?}) of {src}");
        }
    }
}

/// The symbolic machine `prog` lowers to, with the register tapes `RegTapes::Auto` gives, and its result's type
/// `ty`, as its `.tm` file reads back. The type is grounded first, as a char machine's header grounds it: a file
/// cannot name a type variable.
fn symbolic_from_its_file(src: &str, prog: &Program, ty: &Ty) -> (SymbolicMachine, Ty) {
    let lowering = lower_symbolic_for(prog, OptConfig::default(), RegTapes::Auto)
        .expect(AUTO_RESOLVES)
        .unwrap_or_else(|| panic!("{src} is too large for the symbolic machine"));
    let TmFile::Symbolic(doc) = parse_tm_file(&print_symbolic(&lowering.machine, &ground(ty.clone()))) else {
        panic!("{src}: its symbolic file reads as a char machine's")
    };
    let (Some(m), Some(result)) = (doc.machine, doc.result) else { panic!("{src}: {:?}", doc.diagnostics) };
    (m, result)
}

/// What `core`'s symbolic `.tm` file answers when it is read back and run, as `redextape run` reads it.
fn symbolic_value_from_its_file(src: &str, core: &Core, ty: &Ty) -> Result<Value, RunFailure> {
    let (m, result) = symbolic_from_its_file(src, &lower_program(core).unwrap(), ty);
    symbolic_value_of_run(&m, &result, &simulate_symbolic(&m, TM_DEFAULT_CAPS, &mut |_| {}))
}

/// Extracts the string literals of a `const {name}: &[&str] = &[ ... ];` array from Rust SOURCE
/// TEXT (not a parsed/compiled value), skipping full-line `//` comments first — several of this
/// file's own demo comments contain literal `"` characters in prose (e.g. the bare `"tail"` this
/// file's own comments quote), which would otherwise be mistaken for string delimiters. Not a
/// general Rust lexer; just enough for this one array shape, used only by the sync checks below. A `\`
/// line continuation reads as Rust reads it, dropping the newline and the next line's leading
/// whitespace, so a copy indented deeper than another holds the same string.
fn extract_str_array(source: &str, const_name: &str) -> Vec<String> {
    let stripped: String =
        source.lines().map(|l| if l.trim_start().starts_with("//") { "" } else { l }).collect::<Vec<_>>().join("\n");
    let needle = format!("const {const_name}: &[&str] =");
    let start = stripped.find(&needle).unwrap_or_else(|| panic!("`{const_name}` not found")) + needle.len();
    let array = stripped[start..].trim_start().strip_prefix("&[").expect("demo initializer is an array");
    let chars: Vec<char> = array.chars().collect();
    let mut depth = 1i32;
    let mut end = 0usize;
    for (i, &c) in chars.iter().enumerate() {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    end = i;
                    break;
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < end {
        if chars[i] == '"' {
            let mut lit = String::new();
            i += 1;
            while i < end && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < end && chars[i + 1] == '\n' {
                    i += 2;
                    while i < end && chars[i].is_whitespace() {
                        i += 1;
                    }
                } else if chars[i] == '\\' && i + 1 < end {
                    lit.push(chars[i]);
                    lit.push(chars[i + 1]);
                    i += 2;
                } else {
                    lit.push(chars[i]);
                    i += 1;
                }
            }
            out.push(lit);
            i += 1;
        } else {
            i += 1;
        }
    }
    out
}

/// `examples/step_survey.rs`, `redextape-native/tests/common/corpus.rs` and `examples/common/demos.rs`
/// each hand-copy this file's `FIRST_ORDER_DEMOS` — an example is a separate binary crate and cannot
/// `use` an integration test's module, and no shared fixtures crate holds the array — so all three are
/// duplicated by hand rather than referencing this array. This test reads all four files as TEXT (via
/// `CARGO_MANIFEST_DIR`, so it works under `cargo test` from any directory) and asserts their
/// extracted string literals are byte-for-byte equal, catching the next drift at compile-time cost
/// instead of the next survey run silently describing a stale corpus.
///
/// Find every copy with `git grep -l 'const FIRST_ORDER_DEMOS' -- crates`, not a list anyone maintains
/// by memory, and give a new copy the module-level name `const FIRST_ORDER_DEMOS: &[&str]` every other
/// copy uses: a copy bound under another name (a local named `demos`, say) is invisible to that grep.
/// Each copy is one row in the `copies` table, so adding one is a one-line edit. The count is asserted
/// (`copies.len() + 1 == 4`) because a table makes a *deletion* silent: dropping a row would leave this
/// test green while that file drifted. The assert is deliberately a literal, so bumping it is a
/// conscious act that re-runs the `grep`.
///
/// An example target is not a test target, but that was never what made a copy checkable — the check is
/// textual and path-based, so an untracked-by-CI probe costs one more `read_to_string` and closes the
/// drift window instead of documenting it.
#[test]
fn first_order_demos_stay_synced_across_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    // Every copy in the tree, as (path relative to this crate, label for the failure message). Adding a
    // row is the whole cost of adding a copy — which is the point, and is why this is a table rather than
    // hand-written `read_to_string`/`assert_eq!` pairs, where each new copy would mean editing three places.
    let copies: &[(&str, &str)] = &[
        ("examples/step_survey.rs", "examples/step_survey.rs"),
        ("../redextape-native/tests/common/corpus.rs", "redextape-native/tests/common/corpus.rs"),
        ("examples/common/demos.rs", "examples/common/demos.rs"),
    ];

    let canonical_src =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    let canonical = extract_str_array(&canonical_src, "FIRST_ORDER_DEMOS");
    assert_eq!(canonical.len(), FIRST_ORDER_DEMOS.len(), "this file's own extraction lost or gained entries");

    for (path, label) in copies {
        let src = std::fs::read_to_string(format!("{manifest}/{path}")).unwrap_or_else(|e| panic!("read {label}: {e}"));
        let found = extract_str_array(&src, "FIRST_ORDER_DEMOS");
        assert_eq!(found, canonical, "{label}'s FIRST_ORDER_DEMOS has drifted from this file's");
    }

    // The count is asserted, not just the contents: a copy silently DROPPED from `copies` would leave
    // this test green while its file drifted. `git grep -l 'const FIRST_ORDER_DEMOS' -- crates` is the
    // enumeration method this doc names, and 4 is what it returns — this file plus `copies`.
    assert_eq!(copies.len() + 1, 4, "a copy was added to or removed from the tree without updating this count");
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-clif/tests/leg.rs` copy `FUNCTION_RESULT_DEMOS`, for
/// the reason `first_order_demos_stay_synced_across_every_copy` gives: one test crate cannot `use` another's
/// module. Read as text, the same way. `git grep -l 'const FUNCTION_RESULT_DEMOS' -- crates` finds every copy, and
/// the count is asserted for the reason that test gives.
#[test]
fn function_result_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = ["redextape-native/tests/native_oracle.rs", "redextape-clif/tests/leg.rs"];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    let canonical = extract_str_array(&own, "FUNCTION_RESULT_DEMOS");
    assert_eq!(canonical.len(), FUNCTION_RESULT_DEMOS.len(), "this file's own extraction lost or gained entries");
    for path in copies {
        let copy =
            std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
        assert_eq!(
            extract_str_array(&copy, "FUNCTION_RESULT_DEMOS"),
            canonical,
            "{path}'s FUNCTION_RESULT_DEMOS has drifted from this file's"
        );
    }
    assert_eq!(copies.len() + 1, 3, "a copy was added to or removed from the tree without updating this count");
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-native/tests/llvm_oracle.rs` copy
/// `DIV_MOD_DEMOS` and `DIV_MOD_FAULT_DEMOS`, for the reason `first_order_demos_stay_synced_across_every_copy`
/// gives. `git grep -l 'const DIV_MOD_DEMOS' -- crates` finds every copy, and the count is asserted for the
/// reason that test gives.
#[test]
fn div_mod_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = ["redextape-native/tests/native_oracle.rs", "redextape-native/tests/llvm_oracle.rs"];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    for (name, len) in [("DIV_MOD_DEMOS", DIV_MOD_DEMOS.len()), ("DIV_MOD_FAULT_DEMOS", DIV_MOD_FAULT_DEMOS.len())] {
        let canonical = extract_str_array(&own, name);
        assert_eq!(canonical.len(), len, "this file's own extraction of {name} lost or gained entries");
        for path in copies {
            let copy =
                std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
            assert_eq!(extract_str_array(&copy, name), canonical, "{path}'s {name} has drifted from this file's");
        }
    }
    assert_eq!(copies.len() + 1, 3, "a copy was added to or removed from the tree without updating this count");
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-native/tests/llvm_oracle.rs` copy the match lists,
/// for the reason `first_order_demos_stay_synced_across_every_copy` gives, read as
/// `div_mod_demos_stay_synced_with_every_copy` reads its lists.
#[test]
fn match_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = ["redextape-native/tests/native_oracle.rs", "redextape-native/tests/llvm_oracle.rs"];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    for (name, len) in [("MATCH_DEMOS", MATCH_DEMOS.len()), ("MATCH_FAULT_DEMOS", MATCH_FAULT_DEMOS.len())] {
        let canonical = extract_str_array(&own, name);
        assert_eq!(canonical.len(), len, "this file's own extraction of {name} lost or gained entries");
        for path in copies {
            let copy =
                std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
            assert_eq!(extract_str_array(&copy, name), canonical, "{path}'s {name} has drifted from this file's");
        }
    }
    assert_eq!(copies.len() + 1, 3, "a copy was added to or removed from the tree without updating this count");
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-native/tests/llvm_oracle.rs` copy `STRING_DEMOS`,
/// for the reason `first_order_demos_stay_synced_across_every_copy` gives. Read as text, the same way;
/// `git grep -l 'const STRING_DEMOS' -- crates` finds every copy, and the count is asserted for the reason
/// that test gives.
#[test]
fn string_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = ["redextape-native/tests/native_oracle.rs", "redextape-native/tests/llvm_oracle.rs"];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    let canonical = extract_str_array(&own, "STRING_DEMOS");
    assert_eq!(canonical.len(), STRING_DEMOS.len(), "this file's own extraction lost or gained entries");
    for path in copies {
        let copy =
            std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
        assert_eq!(
            extract_str_array(&copy, "STRING_DEMOS"),
            canonical,
            "{path}'s STRING_DEMOS has drifted from this file's"
        );
    }
    assert_eq!(copies.len() + 1, 3, "a copy was added to or removed from the tree without updating this count");
}

/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy `TUPLE_DEMOS`, for the reason
/// `first_order_demos_stay_synced_across_every_copy` gives. `git grep -l 'const TUPLE_DEMOS' -- crates` finds
/// every copy, and the count is asserted for the reason that test gives.
#[test]
fn tuple_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = ["redextape-native/tests/native_oracle.rs", "redextape-native/tests/llvm_oracle.rs"];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    let canonical = extract_str_array(&own, "TUPLE_DEMOS");
    assert_eq!(canonical.len(), TUPLE_DEMOS.len(), "this file's own extraction lost or gained entries");
    for path in copies {
        let copy =
            std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
        assert_eq!(
            extract_str_array(&copy, "TUPLE_DEMOS"),
            canonical,
            "{path}'s TUPLE_DEMOS has drifted from this file's"
        );
    }
    assert_eq!(copies.len() + 1, 3, "a copy was added to or removed from the tree without updating this count");
}

/// The instructions the TM runs, in order, read off the states it enters. `lower_tm` builds one entry
/// state `pc{i}` per instruction, meaning "about to execute instruction `i`", and names nothing else that
/// way. An instruction is entered when the machine is in its `pc{i}` state on a step and was in a
/// DIFFERENT state the step before: unary's gadgets loop on their own entry states, so counting every
/// step spent in one would count those loops. That rule would merge an instruction that jumps straight
/// to itself, which only a program that never halts contains.
fn tm_instructions(src: &str, core: &redextape_core::core::Core, ty: &Ty, kind: EncodingKind) -> Vec<usize> {
    let d = run_tm_described(core, kind, ty.clone(), TM_DEFAULT_CAPS)
        .unwrap_or_else(|r| panic!("{src} did not run under {kind:?}: {r:?}"));
    assert!(matches!(d.run, TmRun::Ran { .. }), "{src} must complete under {kind:?}");
    let entry = |state: u32| {
        let digits = d.machine.states[state as usize].name.strip_prefix("pc")?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<usize>().ok()
    };
    let init = d.header.init(d.machine.tapes);
    let mut entered = Vec::new();
    let mut before: Option<u32> = None;
    for event in TmCursor::new(&d.machine, &init, TM_DEFAULT_CAPS) {
        let StepEvent::Delta { state, .. } = event else { panic!("a TM cursor emitted {event:?}") };
        if before != Some(state) {
            entered.extend(entry(state));
        }
        before = Some(state);
    }
    entered
}

/// `src`'s Core, its result type, and an unstarted rxm cursor over the program `lower_program` lowers
/// that Core to.
fn rxm_run(src: &str) -> (redextape_core::core::Core, Ty, RxmCursor<redextape_core::tm::Program>) {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors in {src:?}: {ds:?}");
    let prog = prog.expect("a program with no diagnostics parses");
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
    let core = desugar(&prog);
    let program = lower_program(&core).unwrap_or_else(|e| panic!("{src} did not lower: {e:?}"));
    (core, ty, RxmCursor::new(program, RXM_CAPS))
}

/// The instructions the symbolic machine runs on `prog`, a program as built, in order, read off the `pc{i}`
/// states it enters: `Lowering::entries` names them, and the machine enters `pc{i}` once each time
/// instruction `i` runs.
fn symbolic_instructions(src: &str, prog: &Program) -> Vec<usize> {
    let lowering = lower_symbolic_for(prog, OptConfig::default(), RegTapes::Auto).expect(AUTO_RESOLVES);
    let lowering = lowering.unwrap_or_else(|| panic!("{src} is too large for the symbolic machine"));
    let mut pc_of = vec![None; lowering.machine.states.len()];
    for (i, &state) in lowering.entries.iter().enumerate() {
        pc_of[state as usize] = Some(i);
    }
    let mut entered = Vec::new();
    let end = simulate_symbolic(&lowering.machine, TM_DEFAULT_CAPS, &mut |state| entered.extend(pc_of[state as usize]));
    assert_eq!(end.status, TmStatus::Halted, "{src} must complete on the symbolic machine");
    entered
}

/// The `EncodingKind` of a char machine's kind.
fn char_encoding(kind: MachineKind) -> EncodingKind {
    kind.encoding().unwrap_or_else(|| panic!("{kind:?} is not a char machine"))
}

/// THE RXM CURSOR RUNS THE INSTRUCTIONS THE TM RUNS, STEP FOR STEP, on every machine kind. `run_rxm` is a
/// loop over `RxmCursor`, so checking one against the other could not fail; the TM is a second
/// implementation of every instruction, sharing no stepping code with the cursor (both do resolve labels
/// through `Program::label_index`), and it enters `pc{i}` exactly when it begins instruction `i`. Every
/// corpus program the TM runs to a value is checked, which is `FIRST_ORDER_DEMOS`, the function results
/// and the latent traps.
#[test]
fn rxm_steps_are_the_instructions_the_tm_enters() {
    for src in FIRST_ORDER_DEMOS.iter().chain(FUNCTION_RESULT_DEMOS).chain(LAMBDA_LIMITATION_DEMOS) {
        let (core, ty, mut cursor) = rxm_run(src);
        let rxm: Vec<usize> = cursor.by_ref().map(|s| s.pc).collect();
        assert_eq!(cursor.status(), Some(&RxmStatus::Halted), "{src} must halt on the rxm cursor");
        for &kind in MachineKind::ALL {
            let entered = match kind {
                MachineKind::Unary | MachineKind::Binary => tm_instructions(src, &core, &ty, char_encoding(kind)),
                MachineKind::Symbolic => symbolic_instructions(src, &lower_program(&core).unwrap()),
            };
            assert_eq!(entered, rxm, "rxm and TM step apart for {src} under {kind:?}");
        }
    }
}

/// At `halt`, `rr` is tagged by the program's result type: a heap pointer for `List<T>`, for a tuple,
/// which is the list of its parts, and for a function, which lowers to a `cons(tag, env)` cell, and a value for everything else a program can
/// return — `Nat` and `Bool`, which the corpus returns, and `Unit`, which no corpus program does, so
/// `UNIT` is added here. Nothing in the cursor reads the type, so this is the tags agreeing with the
/// typechecker from outside.
#[test]
fn the_result_register_is_tagged_by_the_result_type() {
    const UNIT: &str = "let x = 1;";
    assert_eq!(rxm_run(UNIT).1, Ty::Unit, "{UNIT} must return `Unit`");
    let mut seen = std::collections::BTreeSet::new();
    let corpus =
        FIRST_ORDER_DEMOS.iter().chain(FUNCTION_RESULT_DEMOS).chain(LAMBDA_LIMITATION_DEMOS).chain(TUPLE_DEMOS);
    for src in corpus.chain([&UNIT]) {
        let (_, ty, mut cursor) = rxm_run(src);
        cursor.by_ref().for_each(drop);
        assert_eq!(cursor.status(), Some(&RxmStatus::Halted), "{src} must halt on the rxm cursor");
        let want = match ty {
            Ty::List(_) | Ty::Tuple(_) | Ty::Fun(..) | Ty::String | Ty::Named(..) | Ty::WithDefs(..) => WordTag::List,
            Ty::Int => WordTag::Signed,
            Ty::Nat | Ty::Bool | Ty::Unit | Ty::Char | Ty::Var(_) => WordTag::Value,
        };
        assert_eq!(cursor.rr_tag(), want, "{src} returns {ty:?}");
        seen.insert(match ty {
            Ty::Nat => "Nat",
            Ty::Int => "Int",
            Ty::Bool => "Bool",
            Ty::Unit => "Unit",
            Ty::List(_) => "List",
            Ty::Fun(..) => "Fun",
            Ty::Tuple(_) => "Tuple",
            Ty::Var(_) => "other",
            Ty::Char => "Char",
            Ty::String => "String",
            Ty::Named(..) | Ty::WithDefs(..) => "Named",
        });
    }
    // `STRING_DEMOS`: a String is a cons list, so its `rr` points at the heap; a Char is a number.
    for src in STRING_DEMOS {
        let (_, ty, mut cursor) = rxm_run(src);
        cursor.by_ref().for_each(drop);
        assert_eq!(cursor.status(), Some(&RxmStatus::Halted), "{src} must halt on the rxm cursor");
        let want = if matches!(ty, Ty::List(_) | Ty::Fun(..) | Ty::String) {
            WordTag::List
        } else if ty == Ty::Int {
            WordTag::Signed
        } else {
            WordTag::Value
        };
        assert_eq!(cursor.rr_tag(), want, "{src} returns {ty:?}");
        seen.insert(match ty {
            Ty::Char => "Char",
            Ty::String => "String",
            _ => continue,
        });
    }
    assert_eq!(
        seen.into_iter().collect::<Vec<_>>(),
        ["Bool", "Char", "Fun", "Int", "List", "Nat", "String", "Tuple", "Unit"],
        "the types the doc names"
    );
}

#[test]
fn three_way_faults_diverge_on_all_backends() {
    for src in FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

#[test]
fn three_way_match_faults_diverge_on_all_backends() {
    for src in MATCH_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

#[test]
fn three_way_zero_divisors_diverge_on_all_backends() {
    for src in DIV_MOD_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

#[test]
fn latent_traps_agree_reference_and_tm_while_lambda_refuses() {
    for src in LAMBDA_LIMITATION_DEMOS {
        assert_tm_only(src);
    }
}

// `arb_expr_below(8)`:
// A first-order expression generator whose value — AND every intermediate — stays inside the TM's
// fixed-width unary fields: below MAX_FIELD_WIDTH (64) for a `Nat`, -32 to 31 for an `Int`. Its arms keep
// a value within the sum of its leaves, deliberately OMITTING `*` and value-reusing `let`, which the
// curated demos cover, and `arb_expr_over`'s `depth=3` lets one value sum at most eight leaves, 56 in
// all. That proves the `Nat` bound and makes the `Int` one very likely, since few programs sum enough large
// leaves to pass 31. A wider leaf range or a deeper cap needs both redone. Every generated program
// terminates to a value.
proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    /// Random TM-safe first-order programs, on `Int` and on `Nat`, must agree three ways: a value that
    /// decodes equal on both λ and TM. (The generator produces no loops/functions/faults, so a shared
    /// cap/fault never arises here — a `HitCap`/`LowerError` would itself be a bug and trips the catch-all.)
    #[test]
    fn three_way_agrees_on_random_first_order_programs(src in arb_expr_below(8)) {
        for src in [nat_program(&src), src] {
            let reference = run(&src);
            let (prog, ds) = parse(&src);
            prop_assume!(ds.is_empty()); // skip anything that does not parse
            let core = desugar(&prog.unwrap());
            let lambda = run_lambda(&core, MAX_REDUCTION_STEPS);
            let tm = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0;
            match (reference, lambda, tm) {
                (Ok(rv), LambdaRun::Reduced(nf), TmRun::Ran { tapes }) => {
                    prop_assert_eq!(decode(&nf, &rv), Some(rv.clone()));
                    prop_assert_eq!(decode_tape_reason(&tapes, &rv, &Unary::default()).ok(), Some(rv));
                }
                (r, l, t) => {
                    prop_assert!(false, "three-way mismatch for {}:\n ref={:?}\n λ={:?}\n tm={:?}", src, r, l, t)
                }
            }
        }
    }
}

/// The random tests that run `nat_program` reach `Nat` instructions on their backends only if it makes the
/// whole program `Nat`, and reach `Int` ones only if the program as written is all `Int`. Between them, the
/// programs of each kind hold every operator the generator has.
#[test]
fn random_programs_are_all_int_as_written_and_all_nat_through_nat_program() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

    let mut runner = TestRunner::new_with_rng(Config::default(), TestRng::deterministic_rng(RngAlgorithm::ChaCha));
    let (mut on_int, mut on_nat) = (BTreeSet::new(), BTreeSet::new());
    for _ in 0..200 {
        let src = arb_expr_below(8).new_tree(&mut runner).unwrap().current();
        for (src, signed, ops) in [(nat_program(&src), false, &mut on_nat), (src, true, &mut on_int)] {
            for instr in &lower_program(&core_of(&src)).unwrap().code {
                match instr {
                    Instr::Bin(op, ..) => {
                        assert_eq!(op.is_signed(), signed, "{op:?} in {src}");
                        ops.insert(format!("{op:?}"));
                    }
                    Instr::Li(..) => assert!(!signed, "a Nat literal in {src}"),
                    Instr::LiInt(..) => assert!(signed, "an Int literal in {src}"),
                    _ => {}
                }
            }
        }
    }
    assert_eq!(on_nat.into_iter().collect::<Vec<_>>(), ["Add", "Eq", "Gt", "Sub"]);
    assert_eq!(on_int.into_iter().collect::<Vec<_>>(), ["IAdd", "IEq", "IGt", "ISub"]);
}

// ============================================================================================
// Broadened property-based oracle
//
// `arb_expr_below(8)` above randomizes ONLY arithmetic/comparison/if. These generators extend the
// oracle to the features otherwise covered only by curated demos — the hardest, most bug-prone code:
// mutable capture (boxing), higher-order (defunc), lists + access, bounded recursion, and bounded
// imperative loops. Every operand is `< 8` and every generated value AND intermediate provably fits an
// `Int` in a unary field (-32 to 31) — the only arithmetic is a small number of bounded `+`s (worst case
// ~17), `- 1` and comparison, so the TM's fixed-width unary fields never overflow.
// Each generator carries a non-vacuity meta-test proving it actually reaches its target oracle bucket.
// ============================================================================================

/// Value three-way: reference == λ == TM, all reduced to a value that decodes equal. Shared by the
/// first-order and higher-order (defunctionalized) value generators. Returns a proptest result.
fn three_way_value(src: &str) -> Result<(), TestCaseError> {
    let reference = run(src);
    let (prog, ds) = parse(src);
    prop_assume!(ds.is_empty()); // skip anything that doesn't parse
    let core = desugar(&prog.unwrap());
    let lambda = run_lambda(&core, MAX_REDUCTION_STEPS);
    let tm = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0;
    // Decodes at the width `run_tm_fitted` settled on. Not required (both decoders are structural); see
    // this file's module doc.
    let (btm, bwidth) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    let stm = symbolic_leg(src, &core, TM_DEFAULT_CAPS);
    match (reference, lambda, tm, btm, stm) {
        (
            Ok(rv),
            LambdaRun::Reduced(nf),
            TmRun::Ran { tapes },
            TmRun::Ran { tapes: btapes },
            SymbolicRun::Ran { outcome, .. },
        ) => {
            prop_assert_eq!(decode(&nf, &rv), Some(rv.clone()), "reference vs λ disagree: {}", src);
            prop_assert_eq!(
                decode_rxm_reason(&outcome, &rv).ok(),
                Some(rv.clone()),
                "reference vs symbolic-TM disagree: {}",
                src
            );
            prop_assert_eq!(
                decode_tape_reason(&tapes, &rv, &Unary::default()).ok(),
                Some(rv.clone()),
                "reference vs unary-TM disagree: {}",
                src
            );
            let benc = Binary::at(bwidth.unwrap_or(64));
            prop_assert_eq!(
                decode_tape_reason(&btapes, &rv, &benc).ok(),
                Some(rv),
                "reference vs binary-TM disagree: {}",
                src
            );
            Ok(())
        }
        (r, l, t, b, s) => {
            prop_assert!(
                false,
                "five-way mismatch for {}:\n ref={:?}\n λ={:?}\n unary-tm={:?}\n binary-tm={:?}\n symbolic-tm={:?}",
                src,
                r,
                l,
                t,
                b,
                s
            );
            Ok(())
        }
    }
}

/// Two-way: the reference and the boxed TM agree on a value; λ REFUSES (mut-in-closure LowerError).
/// Shared by the mutable-capture generator. A defunc `Unsupported` (e.g. an accidental param/fn-name
/// collision) or a TM `HitCap` would trip the catch-all — so this also guards the boxing guard.
fn two_way_tm_only(src: &str) -> Result<(), TestCaseError> {
    let reference = run(src);
    let (prog, ds) = parse(src);
    prop_assume!(ds.is_empty());
    let core = desugar(&prog.unwrap());
    prop_assert!(
        matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::LowerError(_)),
        "λ must refuse mut-in-closure: {}",
        src
    );
    let tm = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0;
    let (btm, bwidth) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    let stm = symbolic_leg(src, &core, TM_DEFAULT_CAPS);
    match (reference, tm, btm, stm) {
        (Ok(rv), TmRun::Ran { tapes }, TmRun::Ran { tapes: btapes }, SymbolicRun::Ran { outcome, .. }) => {
            prop_assert_eq!(
                decode_tape_reason(&tapes, &rv, &Unary::default()).ok(),
                Some(rv.clone()),
                "reference vs unary-TM disagree: {}",
                src
            );
            prop_assert_eq!(
                decode_rxm_reason(&outcome, &rv).ok(),
                Some(rv.clone()),
                "reference vs symbolic-TM disagree: {}",
                src
            );
            let benc = Binary::at(bwidth.unwrap_or(64));
            prop_assert_eq!(
                decode_tape_reason(&btapes, &rv, &benc).ok(),
                Some(rv),
                "reference vs binary-TM disagree: {}",
                src
            );
            Ok(())
        }
        (r, t, b, s) => {
            prop_assert!(
                false,
                "two-way (tm-only) mismatch for {}:\n ref={:?}\n unary-tm={:?}\n binary-tm={:?}\n symbolic-tm={:?}",
                src,
                r,
                t,
                b,
                s
            );
            Ok(())
        }
    }
}

/// Mutable capture. A value-USED closure captures a MUTABLE `n`, which is reassigned AFTER the closure
/// is built and observed by-reference. λ rejects; reference == boxed TM. Operands `< 8` ⇒
/// `x + n < 16 < 32`. Three structural variants stress box alloc/get/set over the value space (incl.
/// the box_set grow/shrink quadrants).
fn arb_mutable_capture() -> impl Strategy<Value = String> {
    prop_oneof![
        // capture + reassign-after + read at call time: result = arg + later (by-reference, not init)
        (0u64..8, 0u64..8, 0u64..8).prop_map(|(init, later, arg)| format!(
            "let mut n = {init}; fn ap(g) {{ g({arg}) }} let f = |x| x + n; n = {later}; ap(f)"
        )),
        // closure ignores its arg and returns the captured mutable: result = later
        (0u64..8, 0u64..8, 0u64..8).prop_map(|(init, later, arg)| format!(
            "let mut n = {init}; fn ap(g) {{ g({arg}) }} let f = |x| n; n = {later}; ap(f)"
        )),
        // read-modify-write of the captured mutable through the box before the call
        (0u64..8, 0u64..4, 0u64..8).prop_map(|(init, bump, arg)| format!(
            "let mut n = {init}; fn ap(g) {{ g({arg}) }} let f = |x| x + n; n = n + {bump}; ap(f)"
        )),
    ]
}

proptest! {
    // Modest per-run counts: unary TM simulation of calls/loops/recursion is step-heavy (10^4–10^6
    // steps/case), so keep the suite fast; randomization accumulates across CI/repeated runs, and
    // proptest persists any failure to a regression seed. Override locally with PROPTEST_CASES.
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    /// Random mutable-capture programs: λ refuses, reference == boxed TM. Stresses the BOX tape +
    /// defunc boxing across the value space.
    #[test]
    fn mutable_capture_agrees_reference_and_tm(src in arb_mutable_capture()) {
        two_way_tm_only(&src)?;
    }
}

#[test]
fn arb_mutable_capture_is_non_vacuous() {
    // Boundary instantiations of every variant: each must parse clean, λ-reject, and reference==TM.
    // (Proves the generator reaches the two-way bucket, not silently skipped or mis-bucketed.)
    for src in [
        "let mut n = 0; fn ap(g) { g(0) } let f = |x| x + n; n = 7; ap(f)",
        "let mut n = 7; fn ap(g) { g(7) } let f = |x| x + n; n = 0; ap(f)",
        "let mut n = 3; fn ap(g) { g(5) } let f = |x| n; n = 6; ap(f)",
        "let mut n = 2; fn ap(g) { g(4) } let f = |x| x + n; n = n + 3; ap(f)",
    ] {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "non-vacuity: must parse clean: {src}");
        let core = desugar(&prog.unwrap());
        assert!(
            matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::LowerError(_)),
            "must be λ-rejected: {src}"
        );
        assert!(
            matches!(run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::Ran { .. }),
            "must run on TM (boxed): {src}"
        );
        assert!(run(src).is_ok(), "reference must run: {src}");
    }
}

fn list_lit(elems: &[u64]) -> String {
    format!("[{}]", elems.iter().map(|e| e.to_string()).collect::<Vec<_>>().join(", "))
}

/// Higher-order via `map`/`fold` (defunctionalized, three-way). The step-HEAVIEST generator
/// (list recursion on the unary TM), so tight bounds (≤ 2 elems) + few cases. Elems `< 7` so `add1`
/// stays `< 8`; folds of `≤ 2` elems `< 8` stay `< 16`.
fn arb_map_fold() -> impl Strategy<Value = String> {
    prop_oneof![
        prop::collection::vec(0u64..7, 1..3).prop_map(|elems| format!(
            "fn map(xs, f) {{ if is_empty(xs) {{ nil }} else {{ cons(f(head(xs)), map(tail(xs), f)) }} }} \
             fn add1(x) {{ x + 1 }} {}.map(add1)",
            list_lit(&elems)
        )),
        prop::collection::vec(0u64..8, 1..3).prop_map(|elems| format!(
            "fn fold(xs, acc, f) {{ if is_empty(xs) {{ acc }} else {{ fold(tail(xs), f(acc, head(xs)), f) }} }} \
             fn add(a, b) {{ a + b }} fold({}, 0, add)",
            list_lit(&elems)
        )),
    ]
}

/// Immutable capture: an anonymous closure `|x| x + n` capturing an immutable `n`, passed as
/// a value (three-way via defunc). Cheap — no list recursion. `x + n < 16`.
fn arb_capturing_closure() -> impl Strategy<Value = String> {
    (0u64..8, 0u64..8).prop_map(|(n, arg)| format!("let n = {n}; fn ap(g) {{ g({arg}) }} ap(|x| x + n)"))
}

/// Bounded lists + safe access (three-way). A non-empty literal, `drops` tails kept in-bounds, then a
/// terminal `head`/`is_empty`/`tail` — no nil-access fault. Every value is an element `< 8`, a bool, or
/// a sublist.
fn arb_list() -> impl Strategy<Value = String> {
    (prop::collection::vec(0u64..8, 1..4), 0usize..3, 0u8..3).prop_map(|(elems, drops, op)| {
        let drops = drops.min(elems.len() - 1); // in-bounds: still non-empty after `drops` tails
        let mut xs = list_lit(&elems);
        for _ in 0..drops {
            xs = format!("tail({xs})");
        }
        match op {
            0 => format!("head({xs})"),
            1 => format!("is_empty({xs})"),
            _ => format!("tail({xs})"),
        }
    })
}

/// Bounded recursion (three-way). Only bounded-RESULT recursions: `cd` returns its arg (a counted
/// loop), `f` returns a constant regardless of depth, `g` sums 1 exactly `n` times. All `< 8`.
fn arb_recursion() -> impl Strategy<Value = String> {
    prop_oneof![
        (0u64..6).prop_map(|k| format!(
            "fn cd(n) {{ let mut acc = 0; while n > 0 {{ acc = acc + 1; n = n - 1; }} acc }} cd({k})"
        )),
        (0u64..6, 0u64..8).prop_map(|(k, c)| format!("fn f(n) {{ if n == 0 {{ {c} }} else {{ f(n - 1) }} }} f({k})")),
        (0u64..6).prop_map(|k| format!("fn g(n) {{ if n == 0 {{ 0 }} else {{ g(n - 1) + 1 }} }} g({k})")),
    ]
}

/// Bounded imperative programs (three-way): single-use `let`, a `let mut` reassignment chain, and a
/// counted `while` loop. Provably bounded: max value `< 15` across all three templates.
fn arb_imperative() -> impl Strategy<Value = String> {
    prop_oneof![
        (0u64..8, 0u64..8, 0u64..8)
            .prop_map(|(a, b, c)| format!("let x = {a} + {b}; if x > {c} {{ x }} else {{ {c} }}")),
        (0u64..8, 0u64..8, 0u64..8)
            .prop_map(|(a, b, c)| format!("let mut m = {a}; m = m + {b}; m = if m > {c} {{ m }} else {{ {c} }}; m")),
        (1u64..6, 0u64..2).prop_map(|(k, incr)| format!(
            "let mut acc = 0; let mut n = {k}; while n > 0 {{ acc = acc + {incr}; n = n - 1; }} acc"
        )),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

    /// map/fold (defunctionalized, three-way) — the HEAVIEST generator (list recursion on the unary
    /// TM is ~10^5–10^6 steps/case), so the fewest cases. Crank via PROPTEST_CASES for deep runs.
    #[test]
    fn map_fold_agrees_three_ways(src in arb_map_fold()) {
        three_way_value(&src)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    /// Immutable-capturing closure (defunc, three-way) — cheap (no list recursion).
    #[test]
    fn capturing_closure_agrees_three_ways(src in arb_capturing_closure()) {
        three_way_value(&src)?;
    }

    /// Lists + safe access — cheap (a few thousand TM steps).
    #[test]
    fn lists_agree_three_ways(src in arb_list()) {
        three_way_value(&src)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// Bounded recursion — step-heavy (nested STACK frames / counted loops on the unary TM).
    #[test]
    fn bounded_recursion_agrees_three_ways(src in arb_recursion()) {
        three_way_value(&src)?;
    }

    /// Bounded imperative (let / let-mut / counted while) — moderate step cost.
    #[test]
    fn bounded_imperative_agrees_three_ways(src in arb_imperative()) {
        three_way_value(&src)?;
    }
}

#[test]
fn broadened_generators_are_non_vacuous() {
    // Boundary instantiations of every value generator must be genuinely three-way (parse-clean, all
    // three reduce to an equal value). `assert_three_way` panics otherwise — proving these reach the
    // value bucket rather than being skipped or landing in Unsupported/HitCap.
    // NOTE: keep these SMALL. This meta-test runs each program end-to-end on ALL THREE backends at
    // full caps, and large recursive/higher-order/loop programs are expensive to simulate (the unary
    // TM especially). Small instances prove each generator SHAPE is genuinely three-way at low cost;
    // the proptests above (with their tight generator bounds) provide the randomized coverage.
    for src in [
        // higher-order
        "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn add1(x) { x + 1 } [2, 0].map(add1)",
        "fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } } fn add(a, b) { a + b } fold([3, 2], 0, add)",
        "let n = 3; fn ap(g) { g(4) } ap(|x| x + n)",
        // lists
        "head([5, 1, 2])",
        "is_empty(tail([9]))",
        "tail(tail([9, 8]))",
        // recursion
        "fn cd(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } cd(3)",
        "fn g(n) { if n == 0 { 0 } else { g(n - 1) + 1 } } g(3)",
        // imperative
        "let x = 3 + 4; if x > 3 { x } else { 3 }",
        "let mut acc = 0; let mut n = 3; while n > 0 { acc = acc + 1; n = n - 1; } acc",
    ] {
        assert_three_way(src); // panics if not reference == λ == TM on a value
    }
}

// ============================================================================================
// Metamorphic / algebraic laws
//
// The differential oracle catches BACKEND DISAGREEMENT. It cannot catch a bug in the SHARED front-end
// (`desugar`) or in the reference itself: all three backends would faithfully compute the same WRONG
// value and "agree." These tests assert MATHEMATICAL LAWS any correct implementation must satisfy — two
// structurally-different programs that must compute the same value — checked on the reference AND the
// TM. A law violation is a real bug REGARDLESS of backend agreement, so this is complementary to (not
// subsumed by) the differential oracle above. All operands bounded so every value fits a unary field.
// ============================================================================================

/// Run `src` on the TM under ONE encoding and decode against its reference value; `None` if the
/// reference faults, the program doesn't lower/halt, or decode fails.
///
/// Decoded at `run_tm_fitted`'s width: the fitted width is a convention, not a requirement (see this
/// file's module doc), and both char legs still go through the same path rather than branching on encoding,
/// which is why it reads the same for `Unary` too.
fn tm_val_with(src: &str, enc: &dyn Encoding) -> Option<Value> {
    let expected = run(src).ok()?;
    let (prog, ds) = parse(src);
    if !ds.is_empty() {
        return None;
    }
    let core = desugar(&prog.unwrap());
    let (run_out, width) = run_tm_fitted(&core, enc, TM_DEFAULT_CAPS);
    match run_out {
        TmRun::Ran { tapes } => decode_tape_reason(&tapes, &expected, &*enc.at_width(width?)).ok(),
        _ => None,
    }
}

/// `src`'s value on the symbolic machine, read against the reference's, or `None` where either gives none.
fn symbolic_val(src: &str) -> Option<Value> {
    let expected = run(src).ok()?;
    let (prog, ds) = parse(src);
    if !ds.is_empty() {
        return None;
    }
    match symbolic_leg(src, &desugar(&prog?), TM_DEFAULT_CAPS) {
        SymbolicRun::Ran { outcome, .. } => decode_rxm_reason(&outcome, &expected).ok(),
        _ => None,
    }
}

/// A metamorphic law: `lhs` and `rhs` must compute the SAME value — checked on the reference
/// (`reference(lhs) == reference(rhs)`: the front-end + reference respect the law) AND on the TM (which
/// must agree with the reference on each side, so the law holds through the whole TM pipeline too).
fn assert_equiv(lhs: &str, rhs: &str) -> Result<(), TestCaseError> {
    let (rl, rr) = (run(lhs), run(rhs));
    // Defensive: skip an ill-typed side (the law generators emit only well-typed programs, so this
    // never fires here — it just keeps a future law from silently comparing two Static errors).
    prop_assume!(!matches!(rl, Err(RunError::Static(_))) && !matches!(rr, Err(RunError::Static(_))));
    match (&rl, &rr) {
        (Ok(vl), Ok(vr)) => {
            prop_assert_eq!(vl, vr, "law violated on the reference:\n  {} = {:?}\n  {} = {:?}", lhs, vl, rhs, vr);
            // EVERY encoding. A law is a property of the pipeline, not of one representation, so a
            // law that held under unary and broke under binary would be exactly the kind of defect
            // this file exists to catch.
            // `at(MAX_FIELD_WIDTH)`, not a default: identical to `{Unary,Binary}::default()` today, and
            // stated explicitly so a future encoding whose default differs cannot silently re-width this
            // test.
            // `at` instantiates an `Encoding`, which the symbolic machine has none of, so it runs after them.
            let encs: Vec<(&'static str, Box<dyn Encoding>)> =
                EncodingKind::ALL.iter().map(|&k| (k.name(), k.at(MAX_FIELD_WIDTH))).collect();
            for (name, enc) in encs.iter().map(|(n, e)| (*n, e.as_ref())) {
                let (tl, tr) = (tm_val_with(lhs, enc), tm_val_with(rhs, enc));
                prop_assert_eq!(tl.as_ref(), Some(vl), "{}-TM violates the law (lhs): {}", name, lhs);
                prop_assert_eq!(tr.as_ref(), Some(vr), "{}-TM violates the law (rhs): {}", name, rhs);
            }
            let (sl, sr) = (symbolic_val(lhs), symbolic_val(rhs));
            prop_assert_eq!(sl.as_ref(), Some(vl), "symbolic-TM violates the law (lhs): {}", lhs);
            prop_assert_eq!(sr.as_ref(), Some(vr), "symbolic-TM violates the law (rhs): {}", rhs);
        }
        // A metamorphic law here is between two VALUE-producing programs; any fault (or a one-sided
        // fault) is a law violation or a generator bug, so fail rather than silently accept it.
        (l, r) => prop_assert!(
            false,
            "law program(s) unexpectedly faulted or disagreed:\n  {} = {:?}\n  {} = {:?}",
            lhs,
            l,
            rhs,
            r
        ),
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Arithmetic laws — commutativity/associativity/identities/subtraction. Operands `< 6` so
    /// `a * b <= 25` fits Unary TM ZigZag (`0..63`).
    #[test]
    fn arithmetic_laws(a in 0u64..6, b in 0u64..6, c in 0u64..5) {
        assert_equiv(&format!("{a} + {b}"), &format!("{b} + {a}"))?;
        assert_equiv(&format!("{a} * {b}"), &format!("{b} * {a}"))?;
        assert_equiv(&format!("({a} + {b}) + {c}"), &format!("{a} + ({b} + {c})"))?;
        assert_equiv(&format!("{a} + 0"), &format!("{a}"))?;
        assert_equiv(&format!("{a} * 1"), &format!("{a}"))?;
        assert_equiv(&format!("{a} * 0"), "0")?;
        assert_equiv(&format!("{a} - {a}"), "0")?;
        assert_equiv(&format!("{a} - 0"), &format!("{a}"))?;
    }

    /// Distributivity — tighter bound so `a * (b + c) < 32` fits Unary TM ZigZag (`0..63`).
    #[test]
    fn distributivity(a in 0u64..4, b in 0u64..4, c in 0u64..4) {
        assert_equiv(&format!("{a} * ({b} + {c})"), &format!("{a} * {b} + {a} * {c}"))?;
    }

    /// Monus saturation on `Nat`: `a <= b ⟹ a - b == 0`.
    #[test]
    fn monus_saturates(a in 0u64..8, d in 0u64..8) {
        let b = a + d; // b >= a, both < 16
        assert_equiv(&format!("let a: Nat = {a}; a - {b}"), "let z: Nat = 0; z")?;
    }

    /// Conditional laws: `a == a` is always true; equal branches collapse.
    #[test]
    fn if_laws(a in 0u64..8, b in 0u64..8, c in 0u64..8) {
        assert_equiv(&format!("if {a} == {a} {{ {b} }} else {{ {c} }}"), &format!("{b}"))?;
        assert_equiv(&format!("if {a} > {b} {{ {c} }} else {{ {c} }}"), &format!("{c}"))?;
    }

    /// List laws: cons/head/tail/is_empty round-trips.
    #[test]
    fn list_laws(a in 0u64..8, b in 0u64..8) {
        assert_equiv(&format!("head(cons({a}, nil))"), &format!("{a}"))?;
        assert_equiv(&format!("head(cons({a}, cons({b}, nil)))"), &format!("{a}"))?;
        assert_equiv(&format!("tail(cons({a}, cons({b}, nil)))"), &format!("cons({b}, nil)"))?;
        assert_equiv(&format!("is_empty(cons({a}, nil))"), "false")?;
        assert_equiv("is_empty(nil)", "true")?;
        assert_equiv(&format!("head([{a}, {b}])"), &format!("{a}"))?;
        assert_equiv(&format!("head(tail([{a}, {b}]))"), &format!("{b}"))?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// Higher-order law (step-heavy, so few cases): `head(map(add1, [a, b])) == a + 1`. Elem `< 7`.
    #[test]
    fn map_head_law(a in 0u64..7, b in 0u64..7) {
        let mapdef = "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn add1(x) { x + 1 }";
        assert_equiv(&format!("{mapdef} head([{a}, {b}].map(add1))"), &format!("{a} + 1"))?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Mutation / store laws (imperative): read-after-bind, last-write-wins, accumulation. All `< 16`.
    #[test]
    fn mutation_laws(a in 0u64..8, b in 0u64..8, c in 0u64..8) {
        assert_equiv(&format!("let mut x = {a}; x"), &format!("{a}"))?;
        assert_equiv(&format!("let mut x = {a}; x = {b}; x"), &format!("{b}"))?;
        assert_equiv(&format!("let mut x = {a}; x = {b}; x = {c}; x"), &format!("{c}"))?;
        assert_equiv(&format!("let mut x = {a}; x = x + {b}; x"), &format!("{a} + {b}"))?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    /// Closure / β laws (value-used lambdas, defunctionalized on the TM): identity, const, β-reduction,
    /// and immutable capture. `x + n < 16`.
    #[test]
    fn closure_laws(a in 0u64..8, b in 0u64..8) {
        assert_equiv(&format!("fn ap(g) {{ g({a}) }} ap(|x| x)"), &format!("{a}"))?;
        assert_equiv(&format!("fn ap(g) {{ g({a}) }} ap(|x| {b})"), &format!("{b}"))?;
        assert_equiv(&format!("fn ap(g) {{ g({a}) }} ap(|x| x + {b})"), &format!("{a} + {b}"))?;
        assert_equiv(&format!("let n = {b}; fn ap(g) {{ g({a}) }} ap(|x| x + n)"), &format!("{a} + {b}"))?;
    }
}

#[test]
fn metamorphic_laws_are_non_vacuous() {
    // Each law family, instantiated once, must genuinely hold (reference AND TM). A silent regression
    // in any law would panic here even if the proptest happened not to sample the breaking input.
    for (lhs, rhs) in [
        ("3 + 5", "5 + 3"),
        ("2 * 3", "3 * 2"),
        ("7 - 7", "0"),
        ("let a: Nat = 4; a - 6", "let z: Nat = 0; z"),
        ("if 3 == 3 { 5 } else { 9 }", "5"),
        ("head(cons(6, nil))", "6"),
        ("tail(cons(6, cons(2, nil)))", "cons(2, nil)"),
        ("is_empty(cons(1, nil))", "false"),
        ("head([4, 2])", "4"),
        ("let mut x = 3; x = 5; x", "5"),
        ("let mut x = 3; x = x + 4; x", "7"),
        ("fn ap(g) { g(6) } ap(|x| x + 2)", "8"),
        ("let n = 4; fn ap(g) { g(6) } ap(|x| x + n)", "10"),
    ] {
        assert_equiv(lhs, rhs).unwrap_or_else(|e| panic!("law must hold: {lhs} == {rhs}: {e:?}"));
    }
}

/// Programs that fault at runtime via nil-access. All three backends reach the shared "no value"
/// outcome: reference `Runtime`, λ head/tail-of-nil is Ω (`HitCap`), TM deref-spins (`HitCap`).
fn arb_faulting() -> impl Strategy<Value = String> {
    (0u64..8, 0u8..5).prop_map(|(a, which)| match which {
        0 => "head(nil)".to_string(),
        1 => "tail(nil)".to_string(),
        2 => format!("head(tail([{a}]))"), // tail of a singleton is nil; head → fault
        3 => format!("tail(tail([{a}]))"), // tail of a singleton is nil; tail → fault
        _ => format!("head(tail(tail([{a}, {a}])))"), // two tails of a 2-list is nil; head → fault
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 40, ..ProptestConfig::default() })]

    /// Random nil-access faults must diverge on ALL THREE backends (small caps keep it fast).
    #[test]
    fn random_faults_diverge_three_ways(src in arb_faulting()) {
        let reference = run(&src);
        let (prog, ds) = parse(&src);
        prop_assume!(ds.is_empty());
        let core = desugar(&prog.unwrap());
        let lambda = run_lambda(&core, 20_000);
        let tm = run_tm_fitted(&core, &Unary::default(), TmCaps { steps: 20_000, cells: 20_000 }).0;
        match (reference, lambda, tm) {
            (Err(RunError::Runtime(_)), LambdaRun::HitCap, TmRun::HitCap) => {}
            (r, l, t) => prop_assert!(false, "expected all three to diverge on {}:\n ref={:?}\n λ={:?}\n tm={:?}", src, r, l, t),
        }
    }
}

/// `else if`, `&&`, `||` and `!`. All of it desugars to `Core::If` and `Core::Bool`, which every backend
/// already runs, so these agree on every leg by construction; they are here to keep it so. The two
/// `head(nil)` programs fault unless the right side is skipped, and `ev`/`od` never returns without
/// short-circuit. `redextape-native/tests/native_oracle.rs`, `llvm_oracle.rs` and `redextape-clif/tests/leg.rs`
/// copy this list; see `bool_op_demos_stay_synced_with_every_copy`.
const BOOL_OP_DEMOS: &[&str] = &[
    "fn sign(n) { if n > 5 { 2 } else if n > 0 { 1 } else { 0 } } sign(0) + sign(3) * 3 + sign(9) * 9",
    "let a = 3; a > 1 && a < 5 || a == 9",
    "!(1 > 2) && !false",
    "false && head(nil) > 0",
    "true || head(nil) > 0",
    "fn ev(n) { n == 0 || od(n - 1) } fn od(n) { n != 0 && ev(n - 1) } ev(4)",
    "fn a(n) { if n == 0 { true } else { !b(n - 1) } } fn b(n) { if n == 0 { true } else { !a(n - 1) } } a(3)",
];

#[test]
fn three_way_oracle_on_the_bool_op_demos() {
    for src in BOOL_OP_DEMOS {
        assert_three_way(src);
    }
}

/// `redextape-native/tests/native_oracle.rs`, `llvm_oracle.rs` and `redextape-clif/tests/leg.rs` copy
/// `BOOL_OP_DEMOS`, for the reason `first_order_demos_stay_synced_across_every_copy` gives.
/// `git grep -l 'const BOOL_OP_DEMOS' -- crates` finds every copy, and the count is asserted for the reason that
/// test gives.
#[test]
fn bool_op_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = [
        "redextape-native/tests/native_oracle.rs",
        "redextape-native/tests/llvm_oracle.rs",
        "redextape-clif/tests/leg.rs",
    ];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    let canonical = extract_str_array(&own, "BOOL_OP_DEMOS");
    assert_eq!(canonical.len(), BOOL_OP_DEMOS.len(), "this file's own extraction lost or gained entries");
    for path in copies {
        let copy =
            std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
        assert_eq!(
            extract_str_array(&copy, "BOOL_OP_DEMOS"),
            canonical,
            "{path}'s BOOL_OP_DEMOS has drifted from this file's"
        );
    }
    assert_eq!(copies.len() + 1, 4, "a copy was added to or removed from the tree without updating this count");
}

/// `for` loops over exclusive ranges, which desugar to a `while` with two hidden `let`s. A loop that
/// runs; an empty range; a body that moves the end, which must not move the trip count; a loop
/// variable shadowing the outer one its own range reads; nested loops, whose two hidden counters
/// must not share λ's one store slot per name; and a closure capturing each iteration's variable.
/// `redextape-native/tests/native_oracle.rs`, `llvm_oracle.rs` and `redextape-clif/tests/leg.rs` copy
/// this list; see `for_range_demos_stay_synced_with_every_copy`.
const FOR_RANGE_DEMOS: &[&str] = &[
    "let mut s = 0; for i in 0..5 { s = s + i; } s",
    "let mut c = 0; for _ in 5..2 { c = c + 1; } c",
    "let mut n = 3; let mut c = 0; for _ in 0..n { n = n + 1; c = c + 1; } c * 10 + n",
    "let i = 3; let mut s = 0; for i in 0..i { s = s + i; } s + i * 10",
    "let mut s = 0; for i in 0..3 { for j in 0..2 { s = s + i + j; } } s",
    "let mut s = 0; for i in 0..3 { let f = |x| x + i; s = s + f(1); } s",
];

#[test]
fn three_way_oracle_on_for_loops() {
    for (i, src) in FOR_RANGE_DEMOS.iter().enumerate() {
        if matches!(i, 2 | 3) {
            assert_three_way_unary_overflow(src);
        } else {
            assert_three_way(src);
        }
    }
}

/// `redextape-native/tests/native_oracle.rs`, `redextape-native/tests/llvm_oracle.rs` and
/// `redextape-clif/tests/leg.rs` copy `FOR_RANGE_DEMOS`, for the reason `first_order_demos_stay_synced_across_every_copy` gives. Read as
/// text, the same way; `git grep -l 'const FOR_RANGE_DEMOS' -- crates` finds every copy, and the count
/// is asserted for the reason that test gives.
#[test]
fn for_range_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = [
        "redextape-native/tests/native_oracle.rs",
        "redextape-native/tests/llvm_oracle.rs",
        "redextape-clif/tests/leg.rs",
    ];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    let canonical = extract_str_array(&own, "FOR_RANGE_DEMOS");
    assert_eq!(canonical.len(), FOR_RANGE_DEMOS.len(), "this file's own extraction lost or gained entries");
    for path in copies {
        let copy =
            std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
        assert_eq!(
            extract_str_array(&copy, "FOR_RANGE_DEMOS"),
            canonical,
            "{path}'s FOR_RANGE_DEMOS has drifted from this file's"
        );
    }
    assert_eq!(copies.len() + 1, 4, "a copy was added to or removed from the tree without updating this count");
}

/// `==` and `!=` on `Bool`s, lists, `Char`s, strings and tuples, which desugar lowers through `if`s and root
/// `$eq{n}` helpers.
/// `redextape-native/tests/native_oracle.rs`, `redextape-clif/tests/leg.rs` and `desugar.rs`'s tests copy this
/// list; see `equality_demos_stay_synced_with_every_copy`.
const EQUALITY_DEMOS: &[&str] = &[
    "true == true",
    "(1 > 2) != (2 > 1)",
    "[1, 2, 3] == [1, 2, 3]",
    "[1, 2] == [1, 2, 3]",
    "[1, 2, 3] == [1, 2]",
    "[1, 2, 3] != [1, 5, 3]",
    "[true, false] == [true, false]",
    "[] == []",
    "[[1], [], [2, 3]] == [[1], [], [2, 3]]",
    "[[1, 2]] == [[1, 3]]",
    "fn f(xs, ys) { tail(xs) == tail(ys) } f([1, 2], [3, 2])",
    "let mut n = 0; let mut xs = [1, 2]; while xs != [] { xs = tail(xs); n = n + 1; } n",
    // Shadows `head`, `tail` and `is_empty` and passes them as values, so the TM legs take the defunc
    // path, where a kept user `fn` wins over the builtin of its name.
    "fn head(x) { x + 1 } fn tail(x) { x } fn is_empty(x) { false } fn ap(g, x) { g(x) } \
     if [1, 2] == [1, 2] { if is_empty(0) { 0 } else { ap(head, ap(tail, 4)) } } else { 9 }",
    // A comparison inside a closure that defunc lifts, so its helper is emitted ahead of the lifted
    // lambda and its dispatcher.
    "fn ap(g, x) { g(x) } ap(|xs| xs == [1, 2], [1, 2])",
    // A comparison in each member of a mutually recursive pair, which desugar lowers as one
    // `LetRecGroup`, and one in the group's body.
    "fn ev(xs) { if xs == [] { true } else { od(tail(xs)) } } \
     fn od(xs) { if xs == [] { false } else { ev(tail(xs)) } } ev([1, 2]) != od([1, 2])",
    // A comparison as the value of an assignment, and one in the statement after it.
    "let mut b = false; b = [1] == [1]; b == true",
    // List comparisons as both operands of a `Bool` one.
    "([1] == [1]) != ([2] == [3])",
    // A comparison in a `then` branch and one in an `else` branch, each the branch that runs, each
    // bound by a `let`.
    "let a = if 1 < 2 { [1] == [1] } else { false }; let b = if 1 > 2 { true } else { [2] != [2] }; a != b",
    // A comparison in a loop body.
    "let mut n = 0; let mut xs = [[1], [2], [1]]; \
     while xs != [] { n = if head(xs) == [1] { n + 1 } else { n }; xs = tail(xs); } n",
    // A comparison in the callee of a call.
    "(if [1] == [1] { |x| x + 1 } else { |x| x })(1)",
    // `Char`s, strings and tuples: a tuple nested, holding a list or a string, in a list; parts that differ
    // first, in the middle and last; two tuple types in one program; a string beside a list of `Nat`s,
    // whose helper it shares; and a tuple compared inside a closure that defunc lifts.
    "\"12\" == \"12\"",
    "'1' != '2'",
    "(1, [true]) == (1, [true])",
    "[(1, 2)] == [(1, 3)]",
    "((1, \"2\"), ['3']) == ((1, \"2\"), ['3'])",
    "(1, (2, 3)) != (1, (2, 4))",
    "[\"0\", \"\", \"#!\"] == [\"0\", \"\", \"#!\"]",
    "(1, 2, 3) == (1, 5, 3)",
    "(\"1\", '2') == (\"1\", '3')",
    "(2, \"1\") == (1, \"1\")",
    "(1, [2]) == (1, [2]) && (true, 1) != (true, 2)",
    "if \"1\" == \"1\" { let xs: List<Nat> = [1]; xs == [2] } else { true }",
    "fn swap(p) { let (a, b) = p; (b, a) } swap((1, '!')) == ('!', 1)",
    "fn ap(g, x) { g(x) } ap(|p| p == (1, \"2\"), (1, \"2\"))",
];

#[test]
fn three_way_oracle_on_equality() {
    for src in EQUALITY_DEMOS {
        assert_three_way(src);
    }
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-clif/tests/leg.rs` copy `EQUALITY_DEMOS`, for the reason
/// `first_order_demos_stay_synced_across_every_copy` gives, and `desugar.rs`'s tests copy it to give each demo
/// its answer. `git grep -l 'const EQUALITY_DEMOS' -- crates` finds every copy, and the count is asserted for the
/// reason that test gives.
#[test]
fn equality_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies =
        ["redextape-native/tests/native_oracle.rs", "redextape-clif/tests/leg.rs", "redextape-core/src/desugar.rs"];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    let canonical = extract_str_array(&own, "EQUALITY_DEMOS");
    assert_eq!(canonical.len(), EQUALITY_DEMOS.len(), "this file's own extraction lost or gained entries");
    for path in copies {
        let copy =
            std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
        assert_eq!(
            extract_str_array(&copy, "EQUALITY_DEMOS"),
            canonical,
            "{path}'s EQUALITY_DEMOS has drifted from this file's"
        );
    }
    assert_eq!(copies.len() + 1, 4, "a copy was added to or removed from the tree without updating this count");
}

/// A root `fn` or `let` sharing a name with an earlier root binder or a builtin the program calls, which
/// `defunc` must resolve as the reference's scope does (`rename_root_shadows`). The first five rebind
/// a builtin `map` calls, the sixth a builtin an earlier `fn` calls, the seventh, eighth and eleventh
/// an earlier `fn` (the eleventh's first `ev` a member of a mutually recursive group), the ninth a
/// builtin with a `let`, and the tenth a `let` with a `fn`. Later ones, in groups under a comment, bind `nil`
/// where a closure reads it, among others. `redextape-native/tests/native_oracle.rs`, `llvm_oracle.rs` and
/// `redextape-clif/tests/leg.rs` copy all six capture lists; see `capture_demos_stay_synced_with_every_copy`.
const CAPTURE_DEMOS: &[&str] = &[
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let k = 0; fn head(x) { x + 10 } [1, 2].map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let k = 0; fn tail(x) { nil } [1, 2].map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let k = 0; fn is_empty(x) { true } [1, 2].map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let xs = [1, 2]; fn cons(a, b) { b } xs.map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let xs = [1, 2]; fn nil(x) { x + 1 } xs.map(nil)",
    "fn first(xs) { head(xs) } fn ap(g, x) { g(x) } let k = 0; fn head(x) { x + 10 } ap(first, [1, 2])",
    "fn f(x) { x + 1 } fn g(h, x) { h(f(x)) } let k = 0; fn f(x) { x * 10 } g(|y| y + f(1), 2)",
    "fn ap(f, x) { f(x) } fn twice(f, x) { ap(f, ap(f, x)) } let k = 0; fn ap(f, x) { f(x) * 10 } fn inc(x) { x + 1 } twice(inc, 1) + ap(inc, 1)",
    "fn f(xs) { head(xs) } let head = 5; fn ap(g, x) { g(x) } ap(f, [head])",
    "let f = 5; fn f(y) { y + 1 } fn ap(g, x) { g(x) } ap(f, 1)",
    "fn ev(n) { if n == 0 { 1 } else { od(n - 1) } } fn od(n) { if n == 0 { 0 } else { ev(n - 1) } } fn ap(g, x) { g(x) } let k = 0; fn ev(n) { n + 5 } ap(od, 3) + ev(1)",
    // One scope rule of the resolver each: an assignment names the binder a read would; a closure's
    // parameter shadows a root name; a `let`'s value sees the binder before it, not itself; a `fn` sees
    // itself; a group's members see one another; a `let` below the root shadows a root binder of its name.
    "fn f(xs) { head(xs) } fn ap(g, x) { g(x) } let mut head = 5; head = head + 1; ap(f, [head])",
    "fn f(xs) { head(xs) } let head = 5; fn ap(g, x) { g(x) } ap(|head| head + 1, 2) + ap(f, [head])",
    "let a = 1; let a = a + 1; fn ap(g, x) { g(x) } ap(|y| y + a, 1)",
    "fn f(x) { x + 1 } fn h(x) { f(x) } fn ap(g, x) { g(x) } let k = 0; fn f(n) { if n == 0 { 0 } else { f(n - 1) + 2 } } ap(f, 3) + ap(h, 1)",
    "fn od(n) { n * 30 } fn ap(g, x) { g(x) } let k = od(1); fn ev(n) { if n == 0 { 1 } else { od(n - 1) } } fn od(n) { if n == 0 { 0 } else { ev(n - 1) } } ap(ev, 4) + k",
    "fn ap(g, x) { g(x) } fn m(xs) { head(xs) } let k = 0; fn head(x) { x + 10 } fn h(y) { let head = |z| z * 2; head(y) } h(5) + m([1]) + head(0) + ap(|w| w + 1, 0)",
    // A binding named `nil` that a closure reads across a function boundary: a root `let`, a `let` in a `fn`, a
    // parameter, a closure's parameter, one two closures out, and one a closure in a `for` body reads. Each is
    // that binding, not the empty list.
    "let nil = 3; let g = |x| x + nil; g(1)",
    "fn f(x) { let nil = 5; let g = |y| y + nil; g(x) } f(1)",
    "fn k(nil) { let g = |y| y + nil; g(1) } k(3)",
    "let g = |nil| { let h = |y| y + nil; h(1) }; g(3)",
    "let nil = 3; let g = |x| { let h = |y| y + nil; h(x) }; g(1)",
    "let nil = 2; let mut s = 0; for i in 0..3 { let f = |x| x + nil; s = s + f(i); } s",
    // Root tuple patterns, whose `$match{n}` and `$part{n}` binders keep their spelling, and a root `fn` named like a string builtin
    // an earlier `fn` calls.
    "fn ap(g, x) { g(x) } let (a, b) = (1, 2); let (c, d) = (a + 10, b); ap(|y| y + c, d)",
    "fn enc(c) { code(c) } fn ap(g, x) { g(x) } let k = 0; fn code(x) { x + 1 } int(ap(enc, char(3))) + code(1)",
];

/// As `CAPTURE_DEMOS`, but the first `fn`'s `head` must stay the builtin, which faults on the empty list.
const CAPTURE_FAULT_DEMOS: &[&str] = &[
    // The builtin `head` of `tail([1])`, the empty list.
    "fn first(xs) { head(xs) } fn ap(g, x) { g(x) } let k = 0; fn head(x) { x + 1 } ap(first, tail([1]))",
];

/// As `CAPTURE_DEMOS`, but λ refuses the closure over a mutable, so only the reference and TM legs run.
const CAPTURE_TM_ONLY_DEMOS: &[&str] = &[
    // `ap(n)` calls `fn n`, while `g` reads the mutable `n`.
    "let mut n = 0; let g = |x| x + n; fn n(z) { z + 1 } fn ap(h) { h(0) } ap(n) + g(5)",
];

/// As `CAPTURE_DEMOS`, but each closure reads or calls a captured `let mut`, which the TM, rxm and native routes
/// hold in a box. λ is held only to giving no other value: a refusal, a cap or a normal form that does not decode
/// passes.
const CAPTURE_BOX_DEMOS: &[&str] = &[
    // A closure made inside another reads the box the outer one captured.
    "fn ap(f, x) { f(x) } let mut n = 1; let mk = |x| |y| x + y + n; n = 5; ap(mk(1), 2)",
    // A closure calls a captured mutable named like a builtin function, at the root or in a `fn`, and from a
    // closure made inside another: the call is the mutable's function, not the builtin. The last, under a name
    // no builtin has.
    "fn ap(f, x) { f(x) } let mut head = |x| x + 1; let g = |y| head(y); ap(g, 1)",
    "fn ap(f, x) { f(x) } let mut tail = |x| x + 1; let g = |y| tail(y); ap(g, 1)",
    "fn ap(f, x) { f(x) } let mut cons = |a, b| a + b; let g = |y| cons(y, 1); ap(g, 1)",
    "fn ap(f, x) { f(x) } let mut is_empty = |x| x + 1; let g = |y| is_empty(y); ap(g, 1)",
    "fn ap(f, x) { f(x) } fn k(z) { let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) } k(1)",
    "fn ap(f, x) { f(x) } let mut head = |z| z + 1; let mk = |x| |y| head(y) + x; ap(mk(1), 2)",
    "fn ap(f, x) { f(x) } let mut h = |x| x + 1; let g = |y| h(y); ap(g, 1)",
    // A closure reads a captured mutable named like a builtin, `nil` included, at the root or in a `fn`.
    "let mut head = 5; let g = |x| x + head; head = 6; g(1)",
    "let mut nil = 5; let g = |x| x + nil; nil = 6; g(1)",
    "fn k(z) { let mut nil = z; let g = |x| x + nil; nil = nil + 1; g(1) } k(5)",
    // Outside the mutable's scope, in another `fn` or before its `let`, the name is still the builtin.
    "fn ap(f, x) { f(x) } fn m(xs) { head(xs) } fn k(z) { let mut head = 5; let g = |x| x + head; head = 6; ap(g, z) } m([1]) + k(1)",
    "fn ap(f, x) { f(x) } fn m(xs) { head(xs) } fn k(z) { let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) } m([1]) + k(1)",
    "fn ap(f, x) { f(x) } fn k(z) { let r = head([z]); let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) + r } k(1)",
];

/// As `CAPTURE_DEMOS`' `nil` programs, but the binding is one only `defunc` could carry to where it is read, and
/// `defunc` refuses these as it refuses them under any other name. Every TM leg refuses each rather than read the
/// empty list for `nil`; λ is held only to giving no other value.
const CAPTURE_REFUSED_DEMOS: &[&str] = &[
    // A nested `fn` reads a parameter named `nil` that a later `let` rebinds where the `fn` is called.
    "fn p(nil) { fn g(x) { x + nil } let nil = 100; g(1) } p(3)",
    // A nested `fn` writes a parameter named `nil`, whose box handle would have to stand in for the parameter.
    "fn p(nil) { fn bump() { nil = nil + 1; nil } bump() } p(3)",
];

/// A list or string literal where the program binds `cons` or `nil`: desugar builds every literal from `$cons` and
/// `$nil`, so each is the builtin list and each program is `true`. Pinned to `true`, not only to the reference: every
/// leg runs the one desugared program, so the legs would agree with a reference that read the binding.
const CAPTURE_LITERAL_DEMOS: &[&str] = &[
    "let nil = 3; is_empty(tail([7]))",
    "let nil = 3; fn f(x) { head([x]) } f(4) + nil == 7",
    "fn cons(a, b) { a + b } cons(1, 2) == 3 && head(tail([1, 2])) == 2",
    "fn ap(f, x) { f(x) } fn cons(a, b) { a + b + 1 } ap(|x| head([x, 5]), 1) == 1",
    "let nil = 5; is_empty(tail(tail(chars(\"\\n\\n\"))))",
    "fn cons(a, b) { b } code(head(chars(\"\\n\"))) == 10",
    "fn nil(x) { x } fn ap(g, x) { g(x) } is_empty(tail([1])) && ap(nil, 2) == 2",
    "let nil = 3; let g = |x| [x]; is_empty(tail(g(nil)))",
    "let mut nil = 0; let mut xs = [nil]; for i in 0..2 { nil = nil + 1; xs = cons(nil, xs); } head(xs) == 2 && is_empty(tail(tail(tail(xs))))",
    "fn cons(a, b) { b } [1, 2] == [1, 2] && [1] != [2]",
    "fn ap(f, x) { f(x) } fn k(z) { let mut nil = z; nil = nil + 1; nil } ap(|y| head([y]), 1) + k(1) == 3",
];

/// The reference runs `src`, λ gives no other value, and every TM leg refuses it.
fn assert_tm_legs_refuse(src: &str) {
    assert_tm_legs_refuse_in(Language::Redextape, src);
}

/// `assert_tm_legs_refuse` over `src` written in `language`.
fn assert_tm_legs_refuse_in(language: Language, src: &str) {
    assert_tm_legs_refuse_with(language, Options::default(), src);
}

/// `assert_tm_legs_refuse_in` with `src` parsed under `options`, on every leg including the reference.
fn assert_tm_legs_refuse_with(language: Language, options: Options, src: &str) {
    let reference = run_with(language, options, src);
    let core = desugar(&parsed_with(language, options, src, &reference));
    let reference = reference.unwrap_or_else(|e| panic!("reference run failed for {src}: {e:?}"));
    if let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS)
        && let Some(value) = decode(&nf, &reference)
    {
        assert_eq!(value, reference.observable(), "λ answered another value for {src}");
    }
    let unary = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0;
    let binary = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS).0;
    for (leg, tm) in [("unary", unary), ("binary", binary)] {
        assert!(matches!(tm, TmRun::LowerError(_)), "{leg}-TM did not refuse {src}: {tm:?}");
    }
    let symbolic = symbolic_leg(src, &core, TM_DEFAULT_CAPS);
    assert!(matches!(symbolic, SymbolicRun::LowerError(_)), "symbolic-TM did not refuse {src}: {symbolic:?}");
}

#[test]
fn three_way_oracle_on_the_capture_demos() {
    for src in CAPTURE_DEMOS {
        assert_three_way(src);
    }
    for src in CAPTURE_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
    for src in CAPTURE_TM_ONLY_DEMOS {
        assert_tm_only(src);
    }
    for src in CAPTURE_BOX_DEMOS {
        assert_tm_legs_agree(src);
    }
    for src in CAPTURE_REFUSED_DEMOS {
        assert_tm_legs_refuse(src);
    }
    for src in CAPTURE_LITERAL_DEMOS {
        assert!(matches!(run(src), Ok(Value::Bool(true))), "the reference must read {src} as `true`");
        assert_three_way(src);
    }
}

/// `redextape-native/tests/native_oracle.rs`, `llvm_oracle.rs` and `redextape-clif/tests/leg.rs` copy all
/// six capture lists, for the reason `first_order_demos_stay_synced_across_every_copy` gives. `git grep -l 'const CAPTURE_DEMOS' --
/// crates` finds every copy, and the count is asserted for the reason that test gives.
#[test]
fn capture_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = [
        "redextape-native/tests/native_oracle.rs",
        "redextape-native/tests/llvm_oracle.rs",
        "redextape-clif/tests/leg.rs",
    ];
    let lists = [
        ("CAPTURE_DEMOS", CAPTURE_DEMOS),
        ("CAPTURE_FAULT_DEMOS", CAPTURE_FAULT_DEMOS),
        ("CAPTURE_TM_ONLY_DEMOS", CAPTURE_TM_ONLY_DEMOS),
        ("CAPTURE_BOX_DEMOS", CAPTURE_BOX_DEMOS),
        ("CAPTURE_REFUSED_DEMOS", CAPTURE_REFUSED_DEMOS),
        ("CAPTURE_LITERAL_DEMOS", CAPTURE_LITERAL_DEMOS),
    ];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    for (name, list) in lists {
        let canonical = extract_str_array(&own, name);
        assert_eq!(canonical.len(), list.len(), "this file's own extraction of {name} lost or gained entries");
        for path in copies {
            let copy =
                std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
            assert_eq!(extract_str_array(&copy, name), canonical, "{path}'s {name} has drifted from this file's");
        }
    }
    assert_eq!(copies.len() + 1, 4, "a copy was added to or removed from the tree without updating this count");
}

/// Root `let`s a function reads, and cyclic higher-order call graphs, both of which `defunc` lifts: a function
/// reading a root `let` directly, through another function, shadowed by a parameter (the next list shadows it
/// by a later `let` and by a block local), from a mutually recursive pair, while both called and used as a
/// value, and through a root closure; three with builtin names (`nil`, `head`) as binders; then cycles: a
/// nested `map`, a function used as a value dispatching at its own arity, one through two dispatchers of
/// different arities, and a nested function calling its parent. Every leg agrees, λ included.
/// `redextape-native/tests/native_oracle.rs`, `llvm_oracle.rs` and `redextape-clif/tests/leg.rs` copy this list and
/// the next two; see `root_let_and_ho_cycle_demos_stay_synced_with_every_copy`.
const ROOT_LET_AND_HO_CYCLE_DEMOS: &[&str] = &[
    "let base = 10; fn f(x) { x + base } f(5)",
    "let a = 1; fn f(x) { x + a } let b = 2; fn g(x) { f(x) + b } g(3)",
    "let n = 1; fn f(x) { x + n } fn g(n) { f(n) } g(5)",
    "let base = 10; fn a(n) { if n == 0 { base } else { b(n - 1) } } fn b(n) { if n == 0 { 0 } else { a(n - 1) } } b(1)",
    "let n = 5; fn f(x) { x + n } fn ap(g, x) { g(x) } f(1) + ap(f, 1)",
    "let k = 2; let add = |x| x + k; fn apply_add(y) { add(y) } apply_add(5)",
    "let nil = 3; fn f(x) { nil + x } f(1)",
    "let nil = 3; fn f(x) { let g = |y| y + nil; g(x) } f(1)",
    "fn ap(head, x) { head(x) } fn mk(x) { [x, x] } fn nil(xs) { if is_empty(xs) { 5 } else { ap(nil, tail(xs)) } } nil(mk(1))",
    "[1, 2].map(|x| [3, 4].map(|y| x * y).sum()).sum()",
    "fn inc(x) { x + 1 } fn t(g) { g(3) } fn ap(h, y) { h(y) } t(inc) + ap(t, inc)",
    "fn add(a, b) { a + b } fn inc(x) { x + 1 } fn f(g) { g(1, 2) } fn h(p, q) { p(q) } fn ap1(k, x) { k(x) } fn ap2(k, a, b) { k(a, b) } f(add) + h(inc, 5) + ap1(f, add) + ap2(h, inc, 5)",
    "fn p(n, d) { fn go(k) { if k == 0 { d } else { p(k - 1, d) + 1 } } go(n) } p(3, 5)",
];

/// A root `let` shadowed by a later `let` and by a block local, each binding `100`: the unary TM stops with
/// `Overflow` on the `100` while every other leg answers, λ included. Copied with the lists around it.
const ROOT_LET_WIDE_DEMOS: &[&str] =
    &["let n = 1; fn f(x) { x + n } let n = 100; f(5)", "let n = 1; fn f(x) { x + n } { let n = 100; f(5) }"];

/// Root `let mut`s a function reads or writes, which `defunc` boxes and passes as the box's handle: directly,
/// shadowed by a parameter, after a loop that mutates it, and through a function used as a value. The
/// reference and every TM leg agree; λ refuses a `let mut` a function reaches.
const ROOT_LET_MUT_DEMOS: &[&str] = &[
    "let mut nil = 3; fn f(x) { nil + x } f(1)",
    "let mut c = 0; fn inc(x) { c = c + x; c } inc(2) + inc(3) + c",
    "let mut c = 0; fn inc(x) { c = c + x; c } fn g(c) { c * 2 } inc(5) + g(3)",
    "let mut x = 0; while x < 3 { x = x + 1; } fn f(y) { y + x } f(1)",
    "let mut x = 0; fn set(v) { x = v; v } fn ap(g, v) { g(v) } ap(set, 5); x",
];

#[test]
fn three_way_oracle_on_root_lets_and_ho_cycles() {
    for src in ROOT_LET_AND_HO_CYCLE_DEMOS {
        assert_three_way(src);
    }
    for src in ROOT_LET_WIDE_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
    }
    for src in ROOT_LET_MUT_DEMOS {
        assert_tm_legs_agree(src);
    }
}

/// The values the root-let and cycle demos must give, which a function reading the wrong binding of a
/// shadowed name, or a write that misses the cell main reads, changes.
#[test]
fn root_let_and_ho_cycle_demos_give_their_values() {
    let lists = [
        (ROOT_LET_AND_HO_CYCLE_DEMOS, &[15, 6, 6, 10, 12, 7, 4, 4, 5, 21, 8, 18, 8][..]),
        (ROOT_LET_WIDE_DEMOS, &[6, 6][..]),
        (ROOT_LET_MUT_DEMOS, &[4, 12, 11, 4, 5][..]),
    ];
    for (list, wants) in lists {
        assert_eq!(list.len(), wants.len());
        for (src, want) in list.iter().zip(wants) {
            assert_eq!(run(src).unwrap_or_else(|e| panic!("{src}: {e:?}")), Value::Int(*want), "{src}");
        }
    }
}

/// The native oracles and `redextape-clif/tests/leg.rs` copy all three root-let lists.
/// `git grep -l 'const ROOT_LET_MUT_DEMOS' -- crates` finds every copy, and the count is asserted for the reason
/// `bool_op_demos_stay_synced_with_every_copy` gives.
#[test]
fn root_let_and_ho_cycle_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = [
        "redextape-native/tests/native_oracle.rs",
        "redextape-native/tests/llvm_oracle.rs",
        "redextape-clif/tests/leg.rs",
    ];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    for (name, len) in [
        ("ROOT_LET_AND_HO_CYCLE_DEMOS", ROOT_LET_AND_HO_CYCLE_DEMOS.len()),
        ("ROOT_LET_WIDE_DEMOS", ROOT_LET_WIDE_DEMOS.len()),
        ("ROOT_LET_MUT_DEMOS", ROOT_LET_MUT_DEMOS.len()),
    ] {
        let canonical = extract_str_array(&own, name);
        assert_eq!(canonical.len(), len, "this file's own extraction of {name} lost or gained entries");
        for path in copies {
            let copy =
                std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
            assert_eq!(extract_str_array(&copy, name), canonical, "{path}'s {name} has drifted from this file's");
        }
    }
    assert_eq!(copies.len() + 1, 4, "a copy was added to or removed from the tree without updating this count");
}

/// Programs that use a mutable variable where λ cannot reach its store: in a closure or local
/// function, in a nested block, after a local function in the same block, or under a function named
/// like it. λ refuses each; the reference and every TM leg agree on the value.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list; see
/// `mutable_demos_stay_synced_with_every_copy`.
const MUTABLE_TM_ONLY_DEMOS: &[&str] = &[
    "fn ap(g, v) { g(v) } let mut n = 0; ap(|y| { n = n + y; n }, 5); n",
    "fn ap(g, v) { g(v) } let mut n = 0; let mut i = 0; while i < 3 { ap(|y| { n = n + y; n }, 2); i = i + 1; } n",
    "fn ap(g, v) { g(v) } fn f(x) { let mut m = x; ap(|y| { m = m + y; m }, 5); m } f(1)",
    "let mut n = 0; 1 + { n = n + 1; 0 }; n",
    "fn id(x) { x } let mut n = 0; id({ n = n + 1; 0 }); n",
    "let mut x = 0; while x < 1 { fn f(y) { y + 1 } x = f(x); } x",
    "let n = 3; let mut n = 0; n = 5; let g = |x| x + n; g(0)",
    "fn f(x) { x = x + 1; 1 + { let mut m = 0; m = x; m } } f(1)",
    "fn f(x) { let mut m = 1; let r = { x = x + 1; x }; r + m + x } f(1)",
    "fn f(x) { let r = { x = x + 1; x }; r + x } f(1)",
    "fn f(x) { let r = if x > 0 { x = x + 1; 0 } else { 0 }; r + x } f(1)",
    "fn ap(g, v) { g(v) } ap(|y| { let r = { y = y + 1; y }; r + y }, 1)",
    "let mut n = 5; fn n(z) { z + 1 } n(1)",
    "fn ap(g, v) { g(v) } let mut n = 5; ap(|y| y + n, 1); n",
    "fn f(n) { n = 1; let r = 1 + { fn h(y) { y } n = 5; 0 }; r + n } f(1)",
    // From here on, λ refuses each program through one descent of the walks behind the refusals
    // (`first_free_mention`, and the spine and off-spine walks of `param_assigned_off_spine`): with
    // that descent skipped, λ no longer refuses it and this list's test fails.
    "fn f(x) { { x = x + 1; x } + x } f(1)",
    "fn g(a, b) { a + b } fn f(x) { g({ x = x + 1; x }, x) } f(1)",
    "fn f(x) { if { x = x + 1; x > 1 } { x } else { 0 } } f(1)",
    "fn f(x) { fn g(y) { y } let r = { x = x + 1; x }; r + x } f(1)",
    "fn f(x) { fn a(y) { if y < 1 { 0 } else { b(y) } } fn b(y) { a(0) } let r = { x = x + 1; x }; r + x } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; if t < 1 { t = n; 0 } else { 0 }; t } } f(1)",
    "fn id(v) { v } fn f(n) { n = 2; 1 + { let mut t = 0; t = id(n); t } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; while t < 1 { t = t + n; } t } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut u = 0; let t = n; u = t; u } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; if t > 1 { 0 } else { t = n; 0 }; t } } f(1)",
    "fn f(x) { if x < 5 { { x = x + 1; x } + x } else { 0 } } f(1)",
    "fn f(x) { if x > 5 { 0 } else { { x = x + 1; x } + x } } f(1)",
    "fn f(x) { x + ({ x = x + 1; x } + x) } f(1)",
    "fn g(a) { a } fn f(x) { { x = x + 1; g }(x) } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; t = n + 0; t } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; while t < n { t = t + 1; } t } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; t = 1; t + n } } f(1)",
    "fn f(n) { n = 2; 1 + { let mut t = 0; if n > 1 { t = 5; 0 } else { 0 }; t } } f(1)",
    "fn f(x) { let k = 0; { x = x + 1; x } + x + k } f(1)",
    "fn f(x) { 1 + { let r = { x = x + 1; x }; r } + x } f(1)",
    "fn f(x) { 1 + { let r = 0; x = x + 1; r } + x } f(1)",
    "fn f(x) { 1 + { fn a(y) { if y < 1 { 0 } else { b(y) } } fn b(y) { a(0) } x = x + 1; a(0) } + x } f(1)",
    "fn f(x) { 1 + (if { x = x + 1; x > 1 } { 0 } else { 0 }) + x } f(1)",
    "fn f(x) { 1 + (if x > 5 { 0 } else { x = x + 1; 0 }) + x } f(1)",
    "fn g(a) { a } fn f(x) { { x = x + 1; g }(x) + x } f(1)",
    "fn g(a) { a } fn f(x) { g({ x = x + 1; x }) + x } f(1)",
    "fn f(x) { 1 + { fn h(y) { y } x = x + 1; h(0) } + x } f(1)",
    "fn f(x) { 1 + { x + 0; x = x + 1; 0 } + x } f(1)",
    "fn f(x) { 1 + { while x < 3 { x = x + 1; } 0 } + x } f(1)",
];

/// The same shapes that the TM refuses too, so only the reference runs them: λ must refuse rather
/// than answer.
const MUTABLE_LAMBDA_REFUSALS: &[&str] = &[
    "fn ap(g, v) { g(v) } let mut n = 0; ap(|y| ap(|z| { n = n + z; n }, y), 5); n",
    "fn f(x) { x = x + 1; let g = |y| y + x; g(0) } f(1)",
    "fn f(x) { let g = |y| y + x; x = x + 1; g(0) } f(1)",
    "fn ap(g, v) { g(v) } fn f(n) { let mut n = n; n = 10; ap(|y| y + n, 1) } f(3)",
    "fn ap(g, v) { g(v) } let mut n = 5; n = 6; fn n(z) { z + 1 } ap(n, 1)",
    "fn f(x) { let g = |y| y + x; let r = g(0); x = 5; r } f(1)",
    // From here on, each program pins one descent of those walks, as in `MUTABLE_TM_ONLY_DEMOS`.
    "fn ap(g, v) { g(v) } fn f(n) { n = 2; ap(|y| if y > 0 { n } else { 0 }, 1) } f(1)",
    "fn ap(g, v) { g(v) } fn id(v) { v } fn f(n) { n = 2; ap(|y| id(n), 1) } f(1)",
    "fn f(n) { n = 2; fn a(y) { if y < 1 { n } else { b(y) } } fn b(y) { a(0) } a(1) } f(1)",
    "fn ap(g, v) { g(v) } fn f(n) { n = 2; ap(|y| { fn h(z) { z + n } h(y) }, 1) } f(1)",
    "fn ap(g, v) { g(v) } fn f(n) { n = 2; ap(|y| { fn a(z) { if z < 1 { n } else { b(z) } } fn b(z) { a(0) } a(y) }, 1) } f(1)",
    "fn ap(g, v) { g(v) } fn f(n) { n = 2; ap(|y| ap(|z| z + n, y), 1) } f(1)",
    "fn ap(g, v) { g(v) } fn f(n) { n = 2; ap(|y| if y > 5 { 0 } else { n }, 1) } f(1)",
    "fn ap(g, v) { g(v) } fn f(n) { n = 2; ap(|y| { fn h(z) { z } h(y) + n }, 1) } f(1)",
    "fn ap(g, v) { g(v) } fn f(n) { n = 2; ap(|y| { fn a(z) { if z < 1 { 0 } else { b(z) } } fn b(z) { a(0) } a(y) + n }, 1) } f(1)",
    "fn ap(g, v) { g(v) } fn id(v) { v } fn inc(v) { v + 1 } fn f(n) { n = 2; ap(|y| { if n > 1 { inc } else { id } }(y), 1) } f(1)",
];

/// Mutable variables λ keeps lowering: a `let mut` shadowing a binding gets its own slot, and the
/// near misses of the refusals above (a region in a branch, a closure with its own `let mut`, a
/// closure reading a binding named like another block's `let mut`) still run. Copied like
/// `MUTABLE_TM_ONLY_DEMOS`.
const MUTABLE_DEMOS: &[&str] = &[
    "fn f(n) { let mut n = n; n } f(3)",
    "let n = 3; let mut n = n + 1; n",
    "let mut x = 1; if true { let mut x = 5; x = 6; 0 } else { 0 }; x",
    "let mut y = 1; { let mut y = 2; y = 3; y }; y",
    "fn f(x) { x = x + 1; let mut x = x * 2; x } f(1)",
    "fn f(n) { let mut n = n; n = n + 1; fn g(y) { y } n + g(0) } f(3)",
    "fn ap(g, v) { g(v) } let mut n = 1; n = 2; let r = ap(|n| n + 1, 5); r + n",
    "let mut n = 1; let r = { let mut n = 5; n = n + 1; n }; r + n",
    "fn ap(g, v) { g(v) } let mut n = 0; ap(|y| { let mut m = y; m = m + 1; m }, 5); n = n + 1; n",
    "fn f(n) { if n > 10 { n = n - 10; n * 2 } else { n } } f(15)",
    "fn f(x) { fn g(y) { y } x = x + 1; g(x) } f(1)",
    "let out = 5; fn g(x) { let mut out = 0; out = out + x; out } g(2) + out",
    "let r = { let mut q = 0; q = 1; q }; let q = 5; let g = |x| x + q; g(0) + r",
    "let mut a = 0; a = 1; let k = head([5]); let mut head = 2; head = head + a; k + head",
    "fn f(x) { let r = { let mut t = 0; t = x + 1; t }; r + x } f(1)",
];

/// The reference runs `src` to a value and λ refuses it; no TM leg, which refuses these too.
fn assert_lambda_refuses(src: &str) {
    assert_lambda_refuses_in(Language::Redextape, src);
}

/// `assert_lambda_refuses` over `src` written in `language`.
fn assert_lambda_refuses_in(language: Language, src: &str) {
    let reference = run_in(language, src);
    let core = desugar(&parsed(language, src, &reference));
    assert!(reference.is_ok(), "the reference should run {src}: {reference:?}");
    let lambda = run_lambda(&core, MAX_REDUCTION_STEPS);
    assert!(matches!(lambda, LambdaRun::LowerError(_)), "λ should refuse {src}, got {lambda:?}");
}

#[test]
fn mutable_variables_lambda_cannot_thread_are_refused_while_the_tm_agrees() {
    for src in MUTABLE_TM_ONLY_DEMOS {
        assert_tm_only(src);
    }
}

#[test]
fn mutable_variables_neither_lambda_nor_the_tm_runs_are_refused_by_lambda() {
    for src in MUTABLE_LAMBDA_REFUSALS {
        assert_lambda_refuses(src);
    }
}

#[test]
fn three_way_oracle_on_mutable_variables() {
    for src in MUTABLE_DEMOS {
        assert_three_way(src);
    }
}

/// `break`, `continue`, `return` and `if` without `else`, which desugar into flags, guards and loop
/// tests. Every leg runs each, except that three reach an `Int` past 31, where the unary leg overflows.
/// Copied like `MUTABLE_DEMOS`.
const EXIT_DEMOS: &[&str] = &[
    "fn pick<T>(yes: Bool, x: T, y: T) -> T { while yes { return x; } y } let f: fn(Nat) -> Nat = |n: Nat| { if n > 0 { return n + 1; } 0 }; (pick(true, f(3), 1), pick(false, true, false))",
    "fn f(n) { if n == 0 { return 7; } n + 1 } f(0) + f(4) * 2",
    "let mut s = 0; for i in 0..6 { if i == 2 { continue; } s = s + i; } s",
    "let mut c = 0; for i in 0..3 { for j in 0..9 { if j == i { break; } c = c + 1; } } c",
    "fn pair(n) { for i in 0..n { for j in 0..n { if i * j == 2 { return i * 10 + j; } } } 0 } pair(3) + pair(1)",
    "let mut s = 0; let mut i = 0; while i < 5 { i = i + 1; if i > 1 { if i == 3 { continue; } s = s + 2; } else { s = s + 1; } s = s + 5; } s",
    "fn g(n) { let mut r = 0; if n > 2 { if n == 5 { return 20; } r = 1; } else { r = 2; } r + 10 } g(5) + g(3) + g(1)",
    "fn m(n) { if n > 1 { if n > 2 { return 3 } else { 1 } } else { 2 }; 9 } m(3) * 10 + m(2) + m(0)",
    "fn h(n) { let f = |xs| { while true { if head(xs) > 1 { return head(xs); } xs = tail(xs); } 0 }; f(n) + 1 } h([1, 3]) * 10 + h([2])",
    "fn firsts(xs) { while true { if is_empty(xs) { return [0]; } if head(xs) > 2 { return [head(xs), 1]; } xs = tail(xs); } [9] } firsts([1, 5])",
    "let mut xs = [3, 1]; let mut n = 0; while head(xs) > 0 { n = n + 1; xs = tail(xs); if is_empty(xs) { break; } } n",
    "let mut x = 0; let k = 2; if k == 1 { x = 10; } else if k == 2 { x = 20; } if false { x = 1; } else { x = x + 1; } x",
];

/// An early `return` whose value faults: every leg has no value, as `FAULT_DEMOS`' programs have none.
const EXIT_FAULT_DEMOS: &[&str] = &["fn f(xs) { for i in 0..3 { if i == 1 { return head(xs); } } 0 } f(nil)"];

/// `loop` with `break` values, and `return`, `break` and `continue` where a value is wanted, which desugar
/// takes onto the statement spine so λ threads every flag they set; a struct pattern's `let` value and `for`
/// list are hoisted the same way. Copied like `EXIT_DEMOS`.
const LOOP_VALUE_EXIT_DEMOS: &[&str] = &[
    "let mut i = 0; let mut s = 0; let r = loop { if i == 5 { break s; } s += i; i += 1; }; r",
    "let mut n = 0; loop { n += 1; if n == 3 { break; } } n",
    "1 + loop { break 41 }",
    "fn unwrap_or_zero(o: Option<Nat>) -> Nat { let v = match o { Option::Some(x) => x, Option::None => return 0 }; v + 1 } (unwrap_or_zero(Option::Some(9)), unwrap_or_zero(Option::None))",
    "fn f(x) { 10 + if x == 0 { return 7 } else { x } } (f(0), f(5))",
    "let mut sum = 0; for i in 0..4 { let v = if i % 2 == 0 { continue } else { i }; sum += v; } sum",
    "let mut x = 0; let r = loop { x += 1; let v = if x == 4 { break x * 10 } else { x }; if v == 2 { continue } }; r",
    "fn f(xs: List<Nat>) { let mut i = 0; loop { if i == xs.len() { return 0; } let v = match xs.get(i) { Option::Some(n) => n, Option::None => return 0 }; if v > 5 { break v } i += 1; } } (f([1, 8]), f([1]))",
    "fn f(c) { let b = c && if true { return 1 } else { false }; if b { 2 } else { 3 } } (f(false), f(true))",
    "fn f(x) { let mut i = 0; while (if i == x { return 50 + i } else { i < 3 }) { i += 1; } i } (f(2), f(9))",
    "fn f() -> Nat { let v = { while true { return 7; } 2 }; v } f()",
    "fn f(x) { let mut a = 0; let r = { a = 1; if x == 0 { return a } else { 2 } } + 3; r } (f(0), f(1))",
    "fn f() { let _ = (return 7) + head([]); 0 } f()",
    "fn f() { let _ = false && (return 7); 1 } f()",
    "fn f() { let _ = true || (return 7); 1 } f()",
    "let x = loop { break 1 } + loop { break 2 }; x",
    "let v = loop { break loop { break 3 } }; v",
    "fn f() { loop { break return 5 } } f()",
    "fn f() { return loop { break 4 } } f()",
    "let mut n = 0; for i in 0..2 { while if i == 0 { continue } else { false } { } n += 1; } n",
    "fn f() { assert({ return true; }); false } f()",
    "fn f() -> Nat { for i in 0..loop { break 3 } { if i == 1 { return 10; } } 99 } f()",
    "fn f(xs: List<Nat>) -> Nat { for x in (if xs.len() == 0 { return 0 } else { xs }) { if x > 2 { return x; } } 1 } (f([5]), f([]))",
    "fn f(c: Bool) -> Nat { let v = if c { return 0 } else { fn g() -> Nat { 1 } g() }; v } (f(false), f(true))",
    "struct Point { x: Nat, y: Nat } let mut s = 0; for Point { x, y } in [Point { x: 0, y: 9 }, Point { x: 2, y: 5 }] { let v = if x == 0 { continue } else { y }; s += v; } s",
    "struct Point { x: Nat, y: Nat } fn f(c: Bool, p: Point) -> Nat { let Point { x, y } = if c { return 0 } else { p }; x * 10 + y } (f(true, Point { x: 1, y: 2 }), f(false, Point { x: 3, y: 4 }))",
    "struct Point { x: Nat, y: Nat } fn f(c: Bool, ps: List<Point>) -> Nat { let mut s = 0; for Point { x, y } in (if c { return 9 } else { ps }) { s += x * y; } s } (f(true, [Point { x: 1, y: 2 }]), f(false, [Point { x: 1, y: 2 }, Point { x: 3, y: 1 }]))",
];

/// A value-position `return` of 99, which the fitted unary field cannot hold: the unary leg refuses with
/// `Overflow` while every other leg runs it, as for `MATCH_ENUM_WIDE_DEMOS`. Copied with
/// `LOOP_VALUE_EXIT_DEMOS`.
const LOOP_VALUE_EXIT_WIDE_DEMOS: &[&str] =
    &["fn f(x) { let y = if x == 0 { return 99 } else { x * 2 }; y + 1 } (f(0), f(4))"];

/// A `loop` that walks a list by index, leaving it by `break` with a value or by a value-position
/// `return`: the reference, λ, the binary leg and the symbolic leg agree, and the unary leg needs between 5
/// and 20 million steps, past `TM_DEFAULT_CAPS`, as for `MATCH_ENUM_UNARY_CAPPED_DEMOS`.
/// `LOOP_VALUE_EXIT_DEMOS` runs the same function over shorter lists on every leg. Copied with `LOOP_VALUE_EXIT_DEMOS`.
const LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS: &[&str] = &[
    "fn f(xs: List<Nat>) { let mut i = 0; loop { if i == xs.len() { return 0; } let v = match xs.get(i) { Option::Some(n) => n, Option::None => return 0 }; if v > 5 { break v } i += 1; } } (f([1, 8, 2]), f([1, 2]))",
];

/// Loops whose value-position exits λ cannot finish under `MAX_REDUCTION_STEPS`, while the reference and
/// every TM leg run them. Each turn's store holds that turn's unforced test, and normal order forces it
/// again on every later read, so λ's cost multiplies with each turn. The same loops written with
/// statement exits (`if i % 2 == 0 { continue }`, or `if i == x { return 50 + i }` in a `while true`)
/// already stop at the cap, so this is λ's limit and not the lowering's. `LOOP_VALUE_EXIT_DEMOS` runs
/// each program over fewer turns on every leg. Copied with `LOOP_VALUE_EXIT_DEMOS`.
const LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS: &[&str] = &[
    "let mut sum = 0; for i in 0..6 { let v = if i % 2 == 0 { continue } else { i }; sum += v; } sum",
    "fn f(x) { let mut i = 0; while (if i == x { return 50 + i } else { i < 10 }) { i += 1; } i } (f(3), f(20))",
];

/// A part evaluated before a value-position `return` faults first: `head([])` runs before `return 7`, so
/// every strict leg faults. λ walks the part it keeps in a `$tmp{n}` before the `return`, and faults too.
/// Copied with `LOOP_VALUE_EXIT_DEMOS`.
const LOOP_VALUE_EXIT_FAULT_DEMOS: &[&str] = &["fn f() { let _ = head([]) + (return 7); 0 } f()"];

/// A statement whose value always faults ends its block, so the `5` after `k(panic("x"))` is unreachable
/// and the program's type is left free. The strict legs fault on the panic. λ, which never reads `k`'s
/// argument, reduces to `k`'s `true`, and no decoder reads a value at a free type, so `redextape run
/// --backend lambda` refuses it. Copied with `LOOP_VALUE_EXIT_DEMOS`.
const LOOP_VALUE_EXIT_FREE_FAULT_DEMOS: &[&str] = &["fn k(a: Nat) -> Bool { true } k(panic(\"x\")); 5"];

#[test]
fn three_way_oracle_on_loops_and_value_exits() {
    for (i, src) in LOOP_VALUE_EXIT_DEMOS.iter().enumerate() {
        if matches!(i, 2 | 6 | 9) {
            assert_three_way_unary_overflow(src);
        } else {
            assert_three_way(src);
        }
    }
}

#[test]
fn loop_value_exit_wide_demos_overflow_only_the_unary_leg() {
    for src in LOOP_VALUE_EXIT_WIDE_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
    }
}

#[test]
fn loop_value_exit_capped_demos_cap_only_the_unary_leg() {
    for src in LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::HitCap), "HitCap");
    }
}

#[test]
fn the_tm_legs_run_the_value_exit_demos_lambda_cannot_finish() {
    // Both entries finish on λ under signed `Int`, matching the reference and TMs (entry 1 overflows Unary ZigZag).
    assert_three_way(LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS[0]);
    assert_three_way_unary_overflow(LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS[1]);
    assert_eq!(run(LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS[0]).ok(), Some(Value::Int(9)));
    let pair = run(LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS[1]).expect("runs");
    assert_eq!(format!("{pair:?}"), "Cons(Int(53), Cons(Int(10), Nil))");
}

#[test]
fn a_part_before_a_value_exit_faults_on_every_leg() {
    for src in LOOP_VALUE_EXIT_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

#[test]
fn a_statement_that_always_faults_leaves_the_program_type_free() {
    for src in LOOP_VALUE_EXIT_FREE_FAULT_DEMOS {
        let reference = run(src);
        assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message == "x"), "{src}: {reference:?}");
        let prog = parsed(Language::Redextape, src, &reference);
        let ty = result_type(&prog).expect("typechecks");
        assert!(matches!(ty, Ty::Var(_)), "{src}: {ty:?}");
        let core = desugar(&prog);
        let rxm = run_rxm(&lower_program(&core).expect("lowers to RXM"), RXM_CAPS);
        assert!(matches!(&rxm, RxmRun::Fault(why) if why == "x"), "{src}: {rxm:?}");
        let LambdaRun::Reduced(nf) = run_lambda(&core, 20_000) else { panic!("{src}: λ did not reduce") };
        assert_eq!(decode(&nf, &Value::Bool(true)), Some(Value::Bool(true)), "{src}: λ's normal form");
        assert_eq!(decode_lambda_ty_opaque(&nf, &ty), None, "{src}: λ decoded a free type");
        for enc in [&Unary::default() as &dyn Encoding, &Binary::default()] {
            let result = run_tm_fitted(&core, enc, TmCaps { steps: 20_000, cells: 20_000 }).0;
            assert!(matches!(result, TmRun::HitCap), "{src}: expected TM fault loop, got {result:?}");
        }
        let result = symbolic_leg(src, &core, TmCaps { steps: 20_000, cells: 20_000 });
        assert!(matches!(result, SymbolicRun::HitCap), "{src}: expected symbolic TM fault loop, got {result:?}");
    }
}

/// A binding or assignment whose value always faults or exits ends its block, and nothing after it is
/// lowered. λ still faults with the other legs where the block's value or the assigned variable is read,
/// rather than answer a default in place of the fault.
#[test]
fn a_fault_in_a_binding_that_ends_its_block_faults_on_every_leg() {
    for src in [
        r#"fn f() -> Nat { let x = 1 + panic("boom"); x } f()"#,
        r#"fn f(c: Bool) -> Nat { let v = if c { return 3 } else { let x = 1 + panic("boom"); x }; v } f(false)"#,
        r#"fn f() -> Nat { let mut x = 0; x = 1 + panic("boom"); x } f()"#,
        r#"fn f(c: Bool) -> Nat { let mut x = 0; while x < 3 { x = if c { return 1 } else { 7 + panic("boom") }; } x } f(false)"#,
        r#"struct P { a: Nat } fn f() -> Nat { let mut p = P { a: 1 }; p.a = 1 + panic("boom"); p.a } f()"#,
    ] {
        assert_three_way_diverges(src);
    }
}

/// A callee reassigned by a later argument is called as it was read before that argument ran. λ declines
/// `g`, a mutable variable used in a nested block, so the reference and every TM leg answer.
#[test]
fn a_callee_reassigned_in_a_later_argument_is_the_one_read_first() {
    assert_tm_only(
        "fn t(c: Bool) -> Nat { let mut g = |a: Nat, b: Nat| a + b; g({ g = |a: Nat, b: Nat| a * b; 3 }, if c { return 0 } else { 4 }) } (t(false), t(true))",
    );
}

#[test]
fn three_way_oracle_on_early_exits() {
    for (i, src) in EXIT_DEMOS.iter().enumerate() {
        if matches!(i, 6..=8) {
            assert_three_way_unary_overflow(src);
        } else {
            assert_three_way(src);
        }
    }
}

#[test]
fn three_way_oracle_on_an_early_exit_that_faults() {
    for src in EXIT_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

/// Labelled loops, whose exits leave or step a loop further out: a `break`, a `break` with a value and a
/// `continue` from inside a `while`, a `for` and a `loop`, each loop between ending; the same beside a `return`,
/// in a guard clause and in a block that stands as a value; and from a `while`'s condition and a `while let`'s
/// value. No leg sees a label: each becomes the flags and guards that `EXIT_DEMOS`' exits do. Copied like
/// `EXIT_DEMOS`.
const LABEL_DEMOS: &[&str] = &[
    "let mut n = 0; 'outer: loop { let mut i = 0; while i < 5 { n += 1; if n == 7 { break 'outer; } i += 1; } } n",
    "let r = 'find: loop { for row in [[1, 2], [3, 8], [9]] { for x in row { if x > 5 { break 'find x; } } } break 0; }; r",
    "let mut c = 0; 'next: for n in 2..12 { for d in 2..n { if n % d == 0 { continue 'next; } } c += 1; } c",
    "let mut n = 0; for a in 0..3 { 'mid: for b in 0..3 { for c in 0..3 { n += 1; if c == 1 { break 'mid; } } n += 3; } n += 5; } n",
    "fn f(x) { 'a: loop { let v = loop { if x == 0 { break 'a 4; } break x; }; break v + 10; } } (f(0), f(2))",
    "fn f(k) { let mut n = 0; 'a: loop { loop { n += 1; if n == k { return n; } if n == 5 { break 'a; } if n % 2 == 0 { continue 'a; } } } n + 10 } (f(3), f(9))",
    "fn f(c) { let mut n = 0; 'a: loop { if c { return 7; } else { while true { break 'a; } } n = 9; break; } n } (f(true), f(false))",
    "let mut n = 0; 'a: loop { let v = { while true { break 'a; } 2 }; n = v; break; } n",
    "let mut xs = [1, 2, 3, 4]; let mut s = 0; 'w: while let [h, t @ ..] = xs { xs = t; for k in 0..3 { if k == h { continue 'w; } } s += h; } s",
    "let mut s = 0; 'o: for i in 1..=3 { for j in 1..=3 { if j == i { continue 'o; } s += j; } } s",
    "let mut n = 0; 'a: loop { loop { while (if n == 3 { break 'a } else { n < 10 }) { n += 1; } } } n",
    "fn f(xs) { 'a: loop { for i in 0..2 { break 'a; } head(xs); } 1 } f([])",
    "let mut n = 0; 'a: loop { while let [h, t @ ..] = (if n == 2 { break 'a } else { [1] }) { n += 1; } n += 10; } n",
    "let mut s = 0; 'a: for xs in [[1, 2], [3, 0, 4], [7], [5]] { for x in xs { let n @ 1..=9 = x else { continue 'a; }; s += n; if n == 7 { break 'a } } s += 10; } s",
    "let xs = [3, 4]; let mut i = 0; let mut s = 0; 'a: loop { loop { let Option::Some(x) = xs.get(i) else { break 'a; }; s += x; i += 1; } } s",
    "fn f(xs) { let mut s = 0; 'a: for x in xs { loop { s += x?; continue 'a; } } Option::Some(s) } (f([Option::Some(1), Option::Some(2)]), f([Option::Some(1), Option::None]))",
    "fn f(o) { 'a: loop { if true { while true { let Option::Some(x) = o else { break 'a; }; return x; } } } 0 } (f(Option::Some(4)), f(Option::None))",
    "let mut n = 0; 'a: loop { n += 1; let v = { let 1..=2 = n else { break 'a; }; 5 }; n += v; } n",
];

/// What each of `LABEL_DEMOS` runs to, on every leg.
#[test]
fn three_way_oracle_on_labelled_loops() {
    let want = [
        "7",
        "8",
        "5",
        "21",
        "(4, 12)",
        "(3, 15)",
        "(7, 0)",
        "0",
        "7",
        "4",
        "3",
        "1",
        "2",
        "23",
        "7",
        "(Some(3), None)",
        "(4, 0)",
        "7",
    ];
    assert_eq!(LABEL_DEMOS.len(), want.len());
    for (src, want) in LABEL_DEMOS.iter().zip(want) {
        let reference = run(src);
        let ty = result_type(&parsed(Language::Redextape, src, &reference)).expect("typechecks");
        let shown = Language::Redextape.value_text(&reference.expect("runs"), &ty, 100);
        assert_eq!(shown.as_deref(), Some(want), "{src}");
        assert_three_way(src);
    }
}

/// `LOOP_VALUE_EXIT_DEMOS`' programs with a `break` or `continue`, each loop labelled and each exit naming the
/// nearest: a label there changes nothing, so they lower to the list's own Core, ids included.
#[test]
fn a_label_on_the_nearest_loop_changes_no_core() {
    let labelled = [
        "let mut i = 0; let mut s = 0; let r = 'l0: loop { if i == 5 { break 'l0 s; } s += i; i += 1; }; r",
        "let mut n = 0; 'l0: loop { n += 1; if n == 3 { break 'l0; } } n",
        "1 + 'l0: loop { break 'l0 41 }",
        "let mut sum = 0; 'l0: for i in 0..4 { let v = if i % 2 == 0 { continue 'l0 } else { i }; sum += v; } sum",
        "let mut x = 0; let r = 'l0: loop { x += 1; let v = if x == 4 { break 'l0 x * 10 } else { x }; if v == 2 { continue 'l0 } }; r",
        "fn f(xs: List<Nat>) { let mut i = 0; 'l0: loop { if i == xs.len() { return 0; } let v = match xs.get(i) { Option::Some(n) => n, Option::None => return 0 }; if v > 5 { break 'l0 v } i += 1; } } (f([1, 8]), f([1]))",
        "let x = 'l0: loop { break 'l0 1 } + 'l1: loop { break 'l1 2 }; x",
        "let v = 'l0: loop { break 'l0 'l1: loop { break 'l1 3 } }; v",
        "fn f() { 'l0: loop { break 'l0 return 5 } } f()",
        "fn f() { return 'l0: loop { break 'l0 4 } } f()",
        "let mut n = 0; 'l0: for i in 0..2 { 'l1: while if i == 0 { continue 'l0 } else { false } { } n += 1; } n",
        "fn f() -> Nat { 'l0: for i in 0..'l1: loop { break 'l1 3 } { if i == 1 { return 10; } } 99 } f()",
        "struct Point { x: Nat, y: Nat } let mut s = 0; 'l0: for Point { x, y } in [Point { x: 0, y: 9 }, Point { x: 2, y: 5 }] { let v = if x == 0 { continue 'l0 } else { y }; s += v; } s",
    ];
    // A program's tokens as written, and without its labels: each one's `Label`, and the `:` after a loop's own.
    let texts = |src: &str| {
        let (tokens, _, _) = lex(src);
        let mut out: Vec<String> = Vec::new();
        let mut after_label = false;
        for t in &tokens {
            let colon = after_label && t.kind == TokenKind::Colon;
            after_label = t.kind == TokenKind::Label;
            if !after_label && !colon {
                out.push(src[t.span.start..t.span.end].to_string());
            }
        }
        out
    };
    let bare = |src: &str| src.contains("break") || src.contains("continue");
    let demos: Vec<&str> = LOOP_VALUE_EXIT_DEMOS.iter().copied().filter(|src| bare(src)).collect();
    assert_eq!(labelled.len(), demos.len());
    for (src, demo) in labelled.iter().zip(demos) {
        assert_eq!(texts(src), texts(demo), "the labelled program is the list's");
        let core = |src: &str| format!("{:?}", desugar(&parsed(Language::Redextape, src, &run(src))));
        assert_eq!(core(src), core(demo), "{src}");
    }
}

/// The native oracles copy `LABEL_DEMOS` as they copy `MUTABLE_DEMOS`.
#[test]
fn label_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[("LABEL_DEMOS", LABEL_DEMOS.len())]);
}

/// The native oracles copy `MUTABLE_TM_ONLY_DEMOS` and `MUTABLE_DEMOS`, read as text for the reason
/// `function_result_demos_stay_synced_with_every_copy` gives; `git grep -l 'const MUTABLE_DEMOS' --
/// crates` finds every copy.
#[test]
fn mutable_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = ["redextape-native/tests/native_oracle.rs", "redextape-native/tests/llvm_oracle.rs"];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    for (name, list) in [("MUTABLE_TM_ONLY_DEMOS", MUTABLE_TM_ONLY_DEMOS), ("MUTABLE_DEMOS", MUTABLE_DEMOS)] {
        let canonical = extract_str_array(&own, name);
        assert_eq!(canonical.len(), list.len(), "this file's own extraction of {name} lost or gained entries");
        for path in copies {
            let copy =
                std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
            assert_eq!(extract_str_array(&copy, name), canonical, "{path}'s {name} has drifted from this file's");
        }
    }
    assert_eq!(copies.len() + 1, 3, "a copy was added to or removed from the tree without updating this count");
}

/// Optional type annotations and declared type parameters: a generic identity used at two types, a
/// generic `compose` over function types, a generic recursion over lists of two element types, a
/// generic tuple swap, an annotated closure that projects its tuple parameter, `_` in a list and a
/// function type, and a closure annotated with an enclosing `fn`'s parameter. Annotations are checked
/// in typeck and erased by desugar, so every backend runs the same Core it would without them. No demo
/// nests a `fn`: defunc refuses one, so a nested `<T>` is typeck's and the binder's to test.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list and
/// `TYPE_ANNOTATION_FAULT_DEMOS`; see `type_annotation_demos_stay_synced_with_every_copy`.
const TYPE_ANNOTATION_DEMOS: &[&str] = &[
    "fn id<T>(x: T) -> T { x } let a: Nat = id(3); let b: Bool = id(true); if b { a } else { 0 }",
    "fn compose<A, B, C>(f: fn(B) -> C, g: fn(A) -> B) -> fn(A) -> C { |x: A| f(g(x)) } compose(|n: Nat| n * 2, |n: Nat| n + 1)(4)",
    "fn count<T>(xs: List<T>) -> Nat { if xs.is_empty() { 0 } else { 1 + count(xs.tail()) } } count([true, false]) + count([[1], [], [2, 3]])",
    "fn swap<A, B>(p: (A, B)) -> (B, A) { (p.1, p.0) } let q: (Bool, Nat) = swap((7, true)); q.1",
    "let f = |p: (Nat, Nat)| p.0 * p.1; let ps: List<(Nat, Nat)> = [(1, 2), (3, 4)]; f(ps.head()) + f(ps.tail().head())",
    "let xs: List<_> = [1, 2]; let f: fn(_) -> _ = |x| x; f(xs.tail().head())",
    "fn outer<U>(y: U) -> U { let keep = |x: U| x; let z: U = keep(y); z } outer(5)",
];

/// An annotated generic `fn` that faults: the reference's `RuntimeError`, λ's Ω and the TM's spin, as
/// `FAULT_DEMOS` runs. Copied with `TYPE_ANNOTATION_DEMOS`. The `\` continuation keeps `&[` on the
/// `const` line, where `extract_str_array` looks for it; rustfmt would otherwise move it below.
const TYPE_ANNOTATION_FAULT_DEMOS: &[&str] = &["fn first<T>(xs: List<T>) -> T { xs.head() } \
    let e: List<Nat> = []; first(e)"];

#[test]
fn three_way_oracle_on_type_annotations() {
    for src in TYPE_ANNOTATION_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn three_way_type_annotation_faults_diverge_on_all_backends() {
    for src in TYPE_ANNOTATION_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

/// Each file's header names the result type that typeck found through the annotations.
#[test]
fn type_annotation_demos_read_back_from_their_files() {
    read_back_from_files(TYPE_ANNOTATION_DEMOS);
}

/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy `TYPE_ANNOTATION_DEMOS` and
/// `TYPE_ANNOTATION_FAULT_DEMOS`, for the reason `first_order_demos_stay_synced_across_every_copy` gives.
/// `git grep -l 'const TYPE_ANNOTATION_DEMOS' -- crates` finds every copy, and the count is asserted for
/// the reason that test gives.
#[test]
fn type_annotation_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("TYPE_ANNOTATION_DEMOS", TYPE_ANNOTATION_DEMOS.len()),
        ("TYPE_ANNOTATION_FAULT_DEMOS", TYPE_ANNOTATION_FAULT_DEMOS.len()),
    ]);
}

/// Type aliases in annotations, parameters, results, struct fields, enum variants, type arguments and other
/// aliases, above and below their use, one an `enum` reaches itself through, one that hides `Option` and one a
/// type parameter hides; then `type` as an ordinary name. An alias lowers to nothing, so every backend runs the
/// Core the types written out give (`tests/type_aliases.rs`, which pins the values). `native_oracle.rs` and
/// `llvm_oracle.rs` copy this list and the one below (`type_alias_demos_stay_synced_with_every_copy`).
const TYPE_ALIAS_DEMOS: &[&str] = &[
    "type Pair = (Int, Int); fn swap(p: Pair) -> Pair { (p.1, p.0) } let p: Pair = (3, 4); swap(p)",
    "type Pair = (Int, Int); type Pairs = List<Pair>; fn total(xs: Pairs) -> Int { let mut s = 0; for (a, b) in xs { s += a * b; } s } total([(1, 2), (3, 4)])",
    "let q: A = (1, true); type A = (B, Bool); type B = Int; q",
    "struct Road { len: Metres, lanes: Nat } type Metres = Int; type R = Road; fn longer(r: R) -> R { Road { len: r.len + 5, ..r } } longer(Road { len: 2, lanes: 3 })",
    "enum Tree { Node(Int, Kids) } type Kids = List<Tree>; fn sum(t: Tree) -> Int { match t { Tree::Node(v, ks) => { let mut s = v; for k in ks { s += sum(k); } s } } } sum(Tree::Node(1, [Tree::Node(2, []), Tree::Node(4, [])]))",
    "type Op = fn(Int) -> Int; fn twice(f: Op, x: Int) -> Int { f(f(x)) } twice(|y| y * 3, 2)",
    "type Found = Option<Int>; fn or_nine(x: Found) -> Int { x.unwrap_or(9) } (or_nine(Option::Some(2)), or_nine(Option::None))",
    "type Option = Int; let x: Option = 3; x + 1",
    "type T = Bool; fn id<T>(x: T) -> T { x } let b: T = true; (id(4), b)",
    "let mut type = 1; type = type + 2; struct Row { type: Int } let r = Row { type: type }; r.type + type",
];

/// An alias of `String`: its codes are too wide for the fitted unary field, so the unary leg refuses with
/// `Overflow` while every other leg runs it. Copied with `TYPE_ALIAS_DEMOS`.
const TYPE_ALIAS_WIDE_DEMOS: &[&str] = &["type Name = String; fn hi(n: Name) -> Name { \"a\" + n } hi(\"b\")"];

#[test]
fn three_way_oracle_on_type_aliases() {
    for src in TYPE_ALIAS_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn type_alias_wide_demos_overflow_only_the_unary_leg() {
    for src in TYPE_ALIAS_WIDE_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
    }
}

/// Each file's header names what an alias stands for, so no reader needs the alias.
#[test]
fn type_alias_demos_read_back_from_their_files() {
    read_back_from_files(TYPE_ALIAS_DEMOS);
}

/// The native oracles copy both type-alias lists, for the reason `first_order_demos_stay_synced_across_every_copy`
/// gives. `git grep -l 'const TYPE_ALIAS_DEMOS' -- crates` finds every copy.
#[test]
fn type_alias_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("TYPE_ALIAS_DEMOS", TYPE_ALIAS_DEMOS.len()),
        ("TYPE_ALIAS_WIDE_DEMOS", TYPE_ALIAS_WIDE_DEMOS.len()),
    ]);
}

/// The native oracles copy the `LOOP_VALUE_EXIT_*` lists as they copy `MUTABLE_DEMOS`;
/// `git grep -l 'const LOOP_VALUE_EXIT_DEMOS' -- crates` finds every copy.
#[test]
fn loop_value_exit_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("LOOP_VALUE_EXIT_DEMOS", LOOP_VALUE_EXIT_DEMOS.len()),
        ("LOOP_VALUE_EXIT_WIDE_DEMOS", LOOP_VALUE_EXIT_WIDE_DEMOS.len()),
        ("LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS", LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS.len()),
        ("LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS", LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS.len()),
        ("LOOP_VALUE_EXIT_FAULT_DEMOS", LOOP_VALUE_EXIT_FAULT_DEMOS.len()),
        ("LOOP_VALUE_EXIT_FREE_FAULT_DEMOS", LOOP_VALUE_EXIT_FREE_FAULT_DEMOS.len()),
    ]);
}

/// The native oracles copy `EXIT_DEMOS` and `EXIT_FAULT_DEMOS` as they copy `MUTABLE_DEMOS`.
#[test]
fn exit_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[("EXIT_DEMOS", EXIT_DEMOS.len()), ("EXIT_FAULT_DEMOS", EXIT_FAULT_DEMOS.len())]);
}

fn assert_demos_stay_synced(arrays: &[(&str, usize)]) {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = ["redextape-native/tests/native_oracle.rs", "redextape-native/tests/llvm_oracle.rs"];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    for &(name, len) in arrays {
        let canonical = extract_str_array(&own, name);
        assert_eq!(canonical.len(), len, "this file's own extraction of {name} lost or gained entries");
        for path in copies {
            let copy =
                std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
            assert_eq!(extract_str_array(&copy, name), canonical, "{path}'s {name} has drifted from this file's");
        }
    }
    assert_eq!(copies.len() + 1, 3, "a copy was added to or removed from the tree without updating this count");
}

/// `for x in list`, `for i in a..=b` and `x op= e`, which desugar to `while`s and `let`s over hidden
/// `$rest{n}`, `$for{n}`, `$end{n}`, `$more{n}` and `$rhs{n}` names. A list loop that runs; one over `[]`;
/// a body that grows the variable its list came from, which must not lengthen the loop; nested list
/// loops, whose two hidden rests must not share λ's one store slot per name; lists of functions, of
/// tuples and of a string's characters; inclusive ranges that run through their end, run none, run once
/// and cannot have their end moved by the body; and each compound operator in turn.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list; see
/// `loop_sugar_demos_stay_synced_with_every_copy`.
const LOOP_SUGAR_DEMOS: &[&str] = &[
    "let mut s = 0; for x in [1, 2, 3] { s += x; } s",
    "let mut c = 0; for _ in [] { c += 1; } c",
    "let mut xs = [1, 2]; for x in xs { xs = cons(x, xs); } xs",
    "let mut s = 0; for xs in [[1, 2], [3]] { for x in xs { s += x; } } s",
    "let mut s = 0; for f in [|x| x + 1, |x| x * 2] { s = f(s + 1); } s",
    "let mut s = 0; for p in [(1, 2), (3, 4)] { s += p.0 * p.1; } s",
    "let mut s = []; for c in \"12\".chars() { s = cons(c, s); } s.string()",
    "let mut s = 0; for i in 1..=4 { s += i; } s",
    "let mut s = 0; for i in 3..=2 { s += i; } s",
    "let mut s = 0; for i in 4..=4 { s += i; } s",
    "let mut n = 2; let mut c = 0; for _ in 0..=n { n += 1; c += 1; } c * 10 + n",
    "let mut s = 0; for x in [1, 2] { for i in 1..=x { s += i; } } s",
    "let mut x = 10; x += 5; x -= 3; x *= 4; x /= 6; x %= 5; x",
    "let mut s = 0; for x in [1, 2, 3, 4] { if x == 2 { continue; } if x == 4 { break; } s += x; } s",
    "let mut s = 0; for i in 1..=5 { if i == 3 { continue; } s += i; } s",
    "fn pick(xs: List<Nat>) -> Nat { for x in xs { for i in 1..=x { if i == 2 { return x; } } } 0 } pick([1, 3])",
];

/// Loop sugar that assigns a mutable inside a value, a list loop's head or a compound's right-hand side,
/// which λ refuses as it does `MUTABLE_TM_ONLY_DEMOS`; the reference and every TM leg agree on the value.
/// Copied as `LOOP_SUGAR_DEMOS` is.
const LOOP_SUGAR_TM_ONLY_DEMOS: &[&str] = &[
    "let mut n = 0; let mut s = 0; for x in { n += 1; [1, 2, 3] } { s += x; } s * 10 + n",
    "let mut x = 1; x += { x = 10; 2 }; x",
];

/// Zero divisors reached through `/=`, `%=`, and list loops.
const LOOP_SUGAR_FAULT_DEMOS: &[&str] = &[
    "let mut x = 7; x /= 0; x",
    "let mut x = 7; x %= 0; x",
    // The zero comes on the second step, after `s /= 3` has run.
    "let mut s = 6; for d in [3, 0] { s /= d; } s",
    "let mut s = 0; for _ in [1 / 0] { s += _; } s",
    // Nothing reads the quotient or the item, so normal order alone would skip them: λ walks the new
    // value of `x` and the whole list first, as the strict legs work them out first.
    "let mut x = 7; x /= 0; 42",
    "let mut s = 0; for _ in [1 / 0] { s += 1; } s",
];

#[test]
fn three_way_oracle_on_loop_sugar() {
    for (i, src) in LOOP_SUGAR_DEMOS.iter().enumerate() {
        if matches!(i, 10 | 12) {
            assert_three_way_unary_overflow(src);
        } else {
            assert_three_way(src);
        }
    }
}

/// A loop over the one-item range at `last` that counts its items, which is 1 when the range stops at
/// `last` rather than run past it.
fn count_range_at(last: u64) -> String {
    format!("let last: Nat = {last}; let mut c: Nat = 0; for _ in last..=last {{ c += 1; }} c")
}

#[test]
fn an_inclusive_range_stops_at_the_unary_tm_ceiling() {
    assert_inclusive_range_at_tm_ceiling(63, &Unary::default());
}

#[test]
fn an_inclusive_range_stops_at_the_binary_tm_ceiling() {
    assert_inclusive_range_at_tm_ceiling(u64::MAX, &Binary::default());
}

/// The symbolic machine's cells hold a whole `u64`, so its ceiling is binary's at the widest field. The
/// count is 1 on a cell narrower than that too, so the range's item is read back as well.
#[test]
fn an_inclusive_range_stops_at_the_symbolic_tm_ceiling() {
    let last = u64::MAX;
    let src = count_range_at(last);
    assert_eq!(symbolic_val(&src), Some(Value::Nat(1)), "{src}");
    let item = format!("let last: Nat = {last}; let mut v: Nat = 0; for x in last..=last {{ v = x; }} v");
    assert_eq!(symbolic_val(&item), Some(Value::Nat(last)), "{item}");
}

fn assert_inclusive_range_at_tm_ceiling(last: u64, enc: &dyn Encoding) {
    let src = count_range_at(last);
    let (prog, ds) = parse(&src);
    assert!(ds.is_empty(), "parse errors: {ds:?}");
    let (outcome, width) = run_tm_fitted(&desugar(&prog.expect("parses")), enc, TM_DEFAULT_CAPS);
    let TmRun::Ran { tapes } = outcome else { panic!("{src} must run: {outcome:?}") };
    let fitted = enc.at_width(width.expect("both TM encodings have a field width"));
    assert_eq!(decode_tape_reason(&tapes, &Value::Nat(0), &*fitted).ok(), Some(Value::Nat(1)));
}

#[test]
fn loop_sugar_that_assigns_inside_a_value_agrees_reference_and_tm_while_lambda_refuses() {
    for (i, src) in LOOP_SUGAR_TM_ONLY_DEMOS.iter().enumerate() {
        let reference = run_in(Language::Redextape, src);
        let core = desugar(&parsed(Language::Redextape, src, &reference));
        assert_mints_no_bindable_name(Language::Redextape, src, &core);
        assert!(
            matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::LowerError(_)),
            "λ should refuse the v1 latent trap: {src}"
        );
        // Entry 0 evaluates to `61`, which overflows Unary TM's signed ZigZag range (`-32..=31`).
        if i == 0 {
            assert_tm_legs_unary_overflow(src, reference, &core);
        } else {
            assert_tm_legs_match(src, reference, &core);
        }
    }
}

#[test]
fn three_way_loop_sugar_zero_divisors_diverge_on_all_backends() {
    for src in LOOP_SUGAR_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

/// The native oracles copy the loop-sugar lists, read as text for the reason
/// `function_result_demos_stay_synced_with_every_copy` gives; `git grep -l 'const LOOP_SUGAR_DEMOS' --
/// crates` finds every copy, and the count is asserted for the reason that test gives.
#[test]
fn loop_sugar_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = ["redextape-native/tests/native_oracle.rs", "redextape-native/tests/llvm_oracle.rs"];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    for (name, list) in [
        ("LOOP_SUGAR_DEMOS", LOOP_SUGAR_DEMOS),
        ("LOOP_SUGAR_TM_ONLY_DEMOS", LOOP_SUGAR_TM_ONLY_DEMOS),
        ("LOOP_SUGAR_FAULT_DEMOS", LOOP_SUGAR_FAULT_DEMOS),
    ] {
        let canonical = extract_str_array(&own, name);
        assert_eq!(canonical.len(), list.len(), "this file's own extraction of {name} lost or gained entries");
        for path in copies {
            let copy =
                std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
            assert_eq!(extract_str_array(&copy, name), canonical, "{path}'s {name} has drifted from this file's");
        }
    }
    assert_eq!(copies.len() + 1, 3, "a copy was added to or removed from the tree without updating this count");
}

/// Faults in values nothing reads, one program for each place a value can stand that λ walks. The strict
/// legs work every value out and fault; normal order alone would skip each one, so λ walks each such value
/// by its type before the rest of the program runs, and faults there too.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list; see
/// `lambda_unread_fault_demos_stay_synced_with_every_copy`.
const LAMBDA_UNREAD_FAULT_DEMOS: &[&str] = &[
    "let x = 1 / 0; 3",
    "let unused = head([]); 7",
    "let n = head([]); n",
    "fn f() -> Nat { let t: Nat = head([]); return 7; } f()",
    "fn check(x) { assert(x > 0); } check(0); 5",
    "{ let a = 1; head([]) }; 4",
    "let mut x = 1; x = head([]); x = 2; x",
    "let (a, b) = (1, head([])); a",
    "let xs = [1, head([])]; 5",
    "let p = (1, (2, 1 / 0)); 3",
    "struct P { a: Nat, b: Bool } let p = P { a: 1 / 0, b: true }; 2",
    "enum T { Leaf, Node(T, Nat, T) } let t = T::Node(T::Leaf, head([]), T::Leaf); 1",
    "let mut n = 0; while n < 3 { n = n + 1; assert(n != 2); } 9",
    "let s = [1, 0].map(|x| 4 / x); 0",
    "fn f() -> Nat { let xs = [head([]), return 7]; 0 } f()",
    "struct P { a: Nat, b: Nat } fn f() -> Nat { let p = P { a: head([]), b: return 9 }; 0 } f()",
    "struct P { x: Nat, y: Nat } let p = P { x: 1, y: 2, ..head([]) }; p.x",
    "struct P { x: Nat, y: Nat } let p = P { x: 1, ..P { x: head([]), y: 2 } }; p.y",
    "fn f(c) -> Nat { let x = if c { head([]) } else { return 1 }; 5 } f(true)",
    "fn f(c) -> Nat { let x = [if c { head([]) } else { return 1 }, return 7]; 5 } f(true)",
    "fn f(n: Nat) -> Nat { let x = match n { 0 => return 1, _ => head([]) }; 5 } f(3)",
    "fn f(c) -> Nat { let x = c && (if head([]) { true } else { return 2 }); 5 } f(true)",
    "let x = loop { break head([]) }; 5",
    "for i in head([])..0 { } 5",
    "struct P { x: Nat, y: Nat } let P { x, y } = P { x: 1, y: head([]) }; x",
    "let mut s = 0; for (a, b) in [(1, head([]))] { s += a; } s",
    "let x = cons(head([]), nil); 5",
    "fn cons(a, b) { head([]) } let x = cons(1, 2); 5",
    "fn f(c) -> Nat { match head([]) { _ if (if c { return 1 } else { true }) => 7, _ => 8 } } f(false)",
    "struct P { x: Nat, y: Nat } let mut p = P { x: 1, y: 2 }; p.x = head([]); p.y",
    "let mut x = 1; x += head([]); 42",
    "fn f(c) -> Nat { let x = if c { head(if c { [] } else { return 1 }) } else { return 2 }; 5 } f(true)",
    "let x = (head([]), 1).0; 3",
    "struct P { a: Nat, b: Nat } let x = P { a: head([]), b: 1 }.a; 3",
    "let x = !head([]); 3",
    "let x = if head([]) { 1 } else { 2 }; 3",
    "let x = 1 + head([]); 3",
    "enum T { Leaf, Node(T, Nat, T) } let t = T::Node(T::Node(T::Leaf, head([]), T::Leaf), 1, T::Leaf); 1",
    "let mut n = 3; n += 1; if n > 0 { let mut i = n; i -= 1; assert(i > 9); } n",
    "let mut n = 3; n += 1; if head([]) { let mut i = n; i -= 1; } n",
    "let mut n = 3; n += 1; if n > 0 { for i in [n, 0] { let y = 4 / i; } } n",
    "let mut n = 3; n += 1; match n { 4 => { let mut i = n; i += 1; assert(i > 9); } _ => {} } n",
    "fn f(n) { n += 1; if n > 0 { let mut i = n; i -= 1; assert(i > 9); } n } f(3)",
    "while head([]) { } 3",
    "let mut n = 3; while 6 / n > 1 { n -= 1; } 5",
    "fn c(n) { assert(n > 2); n > 0 } let mut n = 3; while c(n) { n -= 1; } 5",
    "fn f() -> Nat { let mut n = 3; while (if n > 9 { return 1 } else { 6 / n > 1 }) { n -= 1; } 5 } f()",
];

/// `LAMBDA_UNREAD_FAULT_DEMOS` with a harmless value where each fault was, in the same order. λ stops at a
/// cap for a fault and for a program that is only slow, so these tell the two apart.
const LAMBDA_UNREAD_HARMLESS_TWINS: &[&str] = &[
    "let x = 1 / 1; 3",
    "let unused = head([1]); 7",
    "let n = head([1]); n",
    "fn f() -> Nat { let t: Nat = head([1]); return 7; } f()",
    "fn check(x) { assert(x > 0); } check(1); 5",
    "{ let a = 1; head([1]) }; 4",
    "let mut x = 1; x = head([1]); x = 2; x",
    "let (a, b) = (1, head([1])); a",
    "let xs = [1, head([1])]; 5",
    "let p = (1, (2, 1 / 1)); 3",
    "struct P { a: Nat, b: Bool } let p = P { a: 1 / 1, b: true }; 2",
    "enum T { Leaf, Node(T, Nat, T) } let t = T::Node(T::Leaf, head([1]), T::Leaf); 1",
    "let mut n = 0; while n < 3 { n = n + 1; assert(n != 4); } 9",
    "let s = [1, 2].map(|x| 4 / x); 0",
    "fn f() -> Nat { let xs = [1, return 7]; 0 } f()",
    "struct P { a: Nat, b: Nat } fn f() -> Nat { let p = P { a: 1, b: return 9 }; 0 } f()",
    "struct P { x: Nat, y: Nat } let p = P { x: 1, y: 2, ..head([P { x: 3, y: 4 }]) }; p.x",
    "struct P { x: Nat, y: Nat } let p = P { x: 1, ..P { x: head([8]), y: 2 } }; p.y",
    "fn f(c) -> Nat { let x = if c { head([4]) } else { return 1 }; 5 } f(true)",
    "fn f(c) -> Nat { let x = [if c { head([4]) } else { return 1 }, return 7]; 5 } f(true)",
    "fn f(n: Nat) -> Nat { let x = match n { 0 => return 1, _ => head([4]) }; 5 } f(3)",
    "fn f(c) -> Nat { let x = c && (if head([true]) { true } else { return 2 }); 5 } f(true)",
    "let x = loop { break head([4]) }; 5",
    "for i in head([3])..0 { } 5",
    "struct P { x: Nat, y: Nat } let P { x, y } = P { x: 1, y: head([2]) }; x",
    "let mut s = 0; for (a, b) in [(1, head([2]))] { s += a; } s",
    "let x = cons(head([1]), nil); 5",
    "fn cons(a, b) { head([a]) } let x = cons(1, 2); 5",
    "fn f(c) -> Nat { match head([3]) { _ if (if c { return 1 } else { true }) => 7, _ => 8 } } f(false)",
    "struct P { x: Nat, y: Nat } let mut p = P { x: 1, y: 2 }; p.x = head([4]); p.y",
    "let mut x = 1; x += head([4]); 42",
    "fn f(c) -> Nat { let x = if c { head(if c { [4] } else { return 1 }) } else { return 2 }; 5 } f(true)",
    "let x = (head([2]), 1).0; 3",
    "struct P { a: Nat, b: Nat } let x = P { a: head([2]), b: 1 }.a; 3",
    "let x = !head([true]); 3",
    "let x = if head([true]) { 1 } else { 2 }; 3",
    "let x = 1 + head([2]); 3",
    "enum T { Leaf, Node(T, Nat, T) } let t = T::Node(T::Node(T::Leaf, head([2]), T::Leaf), 1, T::Leaf); 1",
    "let mut n = 3; n += 1; if n > 0 { let mut i = n; i -= 1; assert(i > 2); } n",
    "let mut n = 3; n += 1; if head([true]) { let mut i = n; i -= 1; } n",
    "let mut n = 3; n += 1; if n > 0 { for i in [n, 1] { let y = 4 / i; } } n",
    "let mut n = 3; n += 1; match n { 4 => { let mut i = n; i += 1; assert(i > 4); } _ => {} } n",
    "fn f(n) { n += 1; if n > 0 { let mut i = n; i -= 1; assert(i > 2); } n } f(3)",
    "while head([false]) { } 3",
    "let mut n = 3; while n > 0 && 6 / n > 1 { n -= 1; } 5",
    "fn c(n) { assert(n < 9); n > 0 } let mut n = 3; while c(n) { n -= 1; } 5",
    "fn f() -> Nat { let mut n = 3; while (if n > 9 { return 1 } else { n > 0 && 6 / n > 1 }) { n -= 1; } 5 } f()",
];

/// The same faults in rxML: a record whose fields a `with` replaces, a `let`, an `as` pattern in a `let` and
/// in a `match`, a pipe's value and an option's. Copied as `LAMBDA_UNREAD_FAULT_DEMOS` is.
const ML_UNREAD_FAULT_DEMOS: &[&str] = &[
    "type p = { x : nat; y : nat } let main = let r = { (List.hd []) with x = 1; y = 2 } in r.x",
    "let main = let u = 1 / 0 in 3",
    "let main = let (a as b) = List.hd [] in 7",
    "let main = match List.hd [] with _ as b -> 7",
    "let main = let x = [] |> List.hd in 7",
    "let main = let x = Some (List.hd []) in 7",
];

/// `ML_UNREAD_FAULT_DEMOS`, as `LAMBDA_UNREAD_HARMLESS_TWINS` is to its list.
const ML_UNREAD_HARMLESS_TWINS: &[&str] = &[
    "type p = { x : nat; y : nat } let main = let r = { { x = 5; y = 6 } with x = 1; y = 2 } in r.x",
    "let main = let u = 1 / 1 in 3",
    "let main = let (a as b) = List.hd [3] in 7",
    "let main = match List.hd [3] with _ as b -> 7",
    "let main = let x = [3] |> List.hd in 7",
    "let main = let x = Some (List.hd [3]) in 7",
];

/// The same faults in rxC: the second of two declarators, a member nobody reads of a typedef'd struct,
/// declared and assigned, and an `if`'s condition and a `switch`'s scrutinee over a block with a variable of
/// its own that reads one from outside, and a loop's test of each form. Copied as `LAMBDA_UNREAD_FAULT_DEMOS` is.
const C_UNREAD_FAULT_DEMOS: &[&str] = &[
    "nat main() { nat a = 1, b = 1 / 0; return a; }",
    "typedef struct { nat x; nat y; } s_t; nat main() { s_t p = {.x = 1, .y = 1 / 0}; return p.x; }",
    "typedef struct { nat x; nat y; } s_t; nat main() { s_t p = {.x = 1, .y = 2}; p = (s_t){.x = 3, .y = 1 / 0}; return p.x; }",
    "nat main() { nat n = 3; n += 1; if (n / 0 > 0) { nat m = n; m += 1; } return n; }",
    "nat main() { nat n = 3; n += 1; switch (n / 0) { case 1: nat m = n; m += 1; break; default: break; } return n; }",
    "nat main() { nat n = 3; while (6 / n > 1) { n--; } return 5; }",
    "nat main() { nat n = 3; do { n--; } while (6 / n > 1); return 5; }",
    "nat main() { nat s = 0; for (nat i = 3; 6 / i > 1; i -= 1) s += 1; return 5; }",
];

/// `C_UNREAD_FAULT_DEMOS`, as `LAMBDA_UNREAD_HARMLESS_TWINS` is to its list.
const C_UNREAD_HARMLESS_TWINS: &[&str] = &[
    "nat main() { nat a = 1, b = 1 / 1; return a; }",
    "typedef struct { nat x; nat y; } s_t; nat main() { s_t p = {.x = 1, .y = 1 / 1}; return p.x; }",
    "typedef struct { nat x; nat y; } s_t; nat main() { s_t p = {.x = 1, .y = 2}; p = (s_t){.x = 3, .y = 1 / 1}; return p.x; }",
    "nat main() { nat n = 3; n += 1; if (n / 1 > 0) { nat m = n; m += 1; } return n; }",
    "nat main() { nat n = 3; n += 1; switch (n / 1) { case 1: nat m = n; m += 1; break; default: break; } return n; }",
    "nat main() { nat n = 3; while (n > 0 && 6 / n > 1) { n--; } return 5; }",
    "nat main() { nat n = 3; do { n--; } while (n > 0 && 6 / n > 1); return 5; }",
    "nat main() { nat s = 0; for (nat i = 3; i > 0 && 6 / i > 1; i -= 1) s += 1; return 5; }",
];

/// An exit that comes before a fault in source order: every leg answers, so λ's walk of a value nothing
/// reads waits its turn. Copied as `LAMBDA_UNREAD_FAULT_DEMOS` is.
const EXIT_BEFORE_UNREAD_FAULT_DEMOS: &[&str] = &[
    "fn f() -> Nat { let xs = [return 7, head([])]; 0 } f()",
    "fn f() -> Nat { return 7; let x: Nat = head([]); x } f()",
    "fn f(n) -> Nat { if n > 1 { return 7; } let x: Nat = head([]); 0 } f(2)",
    "let mut s = 0; loop { s += 1; if s == 2 { break; } if s == 3 { let x = 1 / 0; } } s",
    "let mut s = 0; for i in 0..5 { if i == 2 { break; } s += i; let y = 4 / (2 - i); } s",
];

/// `src` with a harmless value in its fault's place gives a value on every leg, and on λ within the steps
/// `assert_three_way_diverges` allows a fault.
fn assert_harmless_twin(language: Language, options: Options, src: &str) {
    assert_three_way_with(language, options, src);
    let core = desugar(&parsed_with(language, options, src, &run_with(language, options, src)));
    assert!(matches!(run_lambda(&core, 20_000), LambdaRun::Reduced(_)), "λ is slow, not faulting, on {src}");
}

#[test]
fn three_way_unread_faults_diverge_on_all_backends() {
    assert_eq!(LAMBDA_UNREAD_FAULT_DEMOS.len(), LAMBDA_UNREAD_HARMLESS_TWINS.len());
    for (src, twin) in LAMBDA_UNREAD_FAULT_DEMOS.iter().zip(LAMBDA_UNREAD_HARMLESS_TWINS) {
        assert_three_way_diverges(src);
        // `42` overflows Unary TM's signed ZigZag range (`-32..=31`).
        if *twin == "let mut x = 1; x += head([4]); 42" {
            assert_three_way_unary_overflow(twin);
            let core = desugar(&parsed(Language::Redextape, twin, &run(twin)));
            assert!(matches!(run_lambda(&core, 20_000), LambdaRun::Reduced(_)), "λ is slow, not faulting, on {twin}");
        } else {
            assert_harmless_twin(Language::Redextape, Options::default(), twin);
        }
    }
}

#[test]
fn three_way_unread_ml_faults_diverge_on_all_backends_in_both_modes() {
    assert_eq!(ML_UNREAD_FAULT_DEMOS.len(), ML_UNREAD_HARMLESS_TWINS.len());
    for (src, twin) in ML_UNREAD_FAULT_DEMOS.iter().zip(ML_UNREAD_HARMLESS_TWINS) {
        for options in both_modes() {
            assert_three_way_diverges_with(Language::Ml, options, src);
            assert_harmless_twin(Language::Ml, options, twin);
        }
    }
}

#[test]
fn three_way_unread_c_faults_diverge_on_all_backends() {
    assert_eq!(C_UNREAD_FAULT_DEMOS.len(), C_UNREAD_HARMLESS_TWINS.len());
    for (src, twin) in C_UNREAD_FAULT_DEMOS.iter().zip(C_UNREAD_HARMLESS_TWINS) {
        assert_three_way_diverges_in(Language::C, src);
        assert_harmless_twin(Language::C, Options::default(), twin);
    }
}

#[test]
fn an_exit_before_an_unread_fault_is_kept_on_every_leg() {
    for src in EXIT_BEFORE_UNREAD_FAULT_DEMOS {
        assert_three_way(src);
    }
}

/// Values whose type a closure leaves open, walked in its body: λ must hand each on unwalked. Read as a
/// number, `true` or a list would come out as another value.
#[test]
fn a_value_of_a_type_a_closure_leaves_open_is_handed_on() {
    for src in [
        "fn i(z) { z } let f = |x| { let y = [i(x), if is_empty([x]) { return x } else { i(x) }]; head(y) }; (f(true), f([3]))",
        "fn i(z) { z } let f = |x| { let y = i(x); let z = (i(x), i(y)); z.1 }; (f(true), f([3]))",
    ] {
        assert_three_way(src);
    }
}

/// A `cons` of values in hand cannot fault, so a loop that builds a list walks nothing: a walk on each turn
/// would cost it the whole list again. The web examples' `countdown` is this loop.
#[test]
fn a_cons_of_values_in_hand_is_not_walked() {
    let demanded = |src: &str| matches!(desugar(&parse(src).0.unwrap()).without_demands(), std::borrow::Cow::Owned(_));
    assert!(!demanded("let mut xs = nil; for i in 1..=4 { xs = cons(i, xs); } xs"));
    assert!(demanded("let mut xs = nil; for i in 1..=4 { xs = cons(head([i]), xs); } xs"));
}

/// The native oracles copy the unread-fault lists as they copy `MUTABLE_DEMOS`.
#[test]
fn lambda_unread_fault_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("LAMBDA_UNREAD_FAULT_DEMOS", LAMBDA_UNREAD_FAULT_DEMOS.len()),
        ("ML_UNREAD_FAULT_DEMOS", ML_UNREAD_FAULT_DEMOS.len()),
        ("C_UNREAD_FAULT_DEMOS", C_UNREAD_FAULT_DEMOS.len()),
        ("EXIT_BEFORE_UNREAD_FAULT_DEMOS", EXIT_BEFORE_UNREAD_FAULT_DEMOS.len()),
    ]);
}

/// The wide loop demos live in the two native oracles because the usual three-way comparison needs
/// values that fit unary TM. `native_oracle.rs`'s copy is the one `llvm_oracle.rs` is held to.
#[test]
fn loop_sugar_wide_demos_stay_synced_between_the_native_oracles() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let read = |path: &str| {
        std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"))
    };
    let canonical = extract_str_array(&read("redextape-native/tests/native_oracle.rs"), "LOOP_SUGAR_WIDE_DEMOS");
    assert_eq!(canonical.len(), 2, "native_oracle.rs's LOOP_SUGAR_WIDE_DEMOS lost or gained entries");
    let copies = ["redextape-native/tests/llvm_oracle.rs"];
    for path in copies {
        assert_eq!(
            extract_str_array(&read(path), "LOOP_SUGAR_WIDE_DEMOS"),
            canonical,
            "{path}'s LOOP_SUGAR_WIDE_DEMOS has drifted from native_oracle.rs's"
        );
    }
    assert_eq!(copies.len() + 1, 2, "a copy was added to or removed from the tree without updating this count");
}

/// Programs over the standard library: methods on lists, ranges as values, and user functions or
/// bindings named like a library function or a builtin, which must not reach the library's own
/// calls. Each is `true`, pinned as `CAPTURE_LITERAL_DEMOS` is.
const STDLIB_DEMOS: &[&str] = &[
    "[3, 1, 2].map(|x| x + 1) == [4, 2, 3]",
    "(1..6).filter(|x| x > 2).map(|x| x * x).sum() == 50",
    "(1..=4).fold(0, |acc, x| acc + x) == 10",
    "[1, 2, 3].reverse() == [3, 2, 1]",
    "[1, 2].append([3]) == [1, 2, 3]",
    "(4..2, 3..=2, 2..=2) == ([], [], [2])",
    "fn total(xss) { xss.map(|xs| xs.sum()).sum() } total([[1, 2], [3]]) == 6",
    "[1, 2, 3].zip([true, false]) == [(1, true), (2, false)]",
    "let mut s = 0; for i in (0..3) { s = s + i; } s == 3",
    "fn len(xs) { 42 } [1, 2].len() == 42",
    "let n = [1].map(|x| x).len(); fn len(xs) -> Nat { 40 } n + [5].len() == 41",
    "let k = 0; fn head(x) { x + 10 } [1, 2].map(|x| x * 10) == [10, 20]",
    "fn rev<T>(xs: List<T>) -> List<T> { xs.reverse() } let ys: List<Nat> = rev(1..=3); let mut s = 0; for i in (0..=3) { if i == 1 { continue; } s += i; } match ys { [h, t @ ..] => h + t.sum() + s == 11, [] => false }",
];

/// A library function that only passes a fault on: `head` of an empty range, reached from inside `map`.
const STDLIB_FAULT_DEMOS: &[&str] = &["[0, 1].map(|x| head(0..x))"];

#[test]
fn three_way_oracle_on_the_stdlib_demos() {
    for (i, src) in STDLIB_DEMOS.iter().enumerate() {
        assert!(matches!(run(src), Ok(Value::Bool(true))), "the reference must read {src} as `true`");
        if matches!(i, 1 | 9) {
            assert_three_way_unary_overflow(src);
        } else {
            assert_three_way(src);
        }
    }
    for src in STDLIB_FAULT_DEMOS {
        let reference = run(src);
        assert!(
            matches!(&reference, Err(RunError::Runtime(e)) if e.message.contains("head of empty list")),
            "the reference must fault on {src}: {reference:?}"
        );
        assert_three_way_diverges(src);
    }
}

#[test]
fn inclusive_list_ranges_stop_at_every_tm_ceiling() {
    for &kind in MachineKind::ALL {
        // Each machine's largest value: a unary field's at its widest, and a whole `u64` on the others.
        let last = match kind {
            MachineKind::Unary => 63,
            MachineKind::Binary | MachineKind::Symbolic => u64::MAX,
        };
        let tm_val = |src: &str| match kind {
            MachineKind::Unary => tm_val_with(src, &Unary::default()),
            MachineKind::Binary => tm_val_with(src, &Binary::default()),
            MachineKind::Symbolic => symbolic_val(src),
        };
        let prev = last - 1;
        for (src, literal) in [
            (format!("let last: Nat = {last}; last..=last"), format!("let last: Nat = {last}; [last]")),
            (
                format!("let prev: Nat = {prev}; let last: Nat = {last}; prev..=last"),
                format!("let prev: Nat = {prev}; let last: Nat = {last}; [prev, last]"),
            ),
        ] {
            let expected = run(&literal).expect("the list literal runs");
            assert_eq!(run(&src).expect("the reference runs the range"), expected, "{src}");
            assert_eq!(tm_val(&src), Some(expected), "{src} on the {kind:?} TM");
        }
    }
}

/// `stdlib.rs` formats the value demos, and the native oracles and the Cranelift leg run both lists,
/// read as text for the reason `first_order_demos_stay_synced_across_every_copy` gives. `git grep -l
/// 'const STDLIB_DEMOS' -- crates` finds every copy.
#[test]
fn stdlib_demos_stay_synced_with_every_copy() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let copies = [
        ("redextape-core/tests/stdlib.rs", &["STDLIB_DEMOS"][..]),
        ("redextape-native/tests/native_oracle.rs", &["STDLIB_DEMOS", "STDLIB_FAULT_DEMOS"][..]),
        ("redextape-native/tests/llvm_oracle.rs", &["STDLIB_DEMOS", "STDLIB_FAULT_DEMOS"][..]),
        ("redextape-clif/tests/leg.rs", &["STDLIB_DEMOS", "STDLIB_FAULT_DEMOS"][..]),
    ];
    let own =
        std::fs::read_to_string(format!("{manifest}/tests/three_way_oracle.rs")).expect("read this file's own source");
    for (name, list) in [("STDLIB_DEMOS", STDLIB_DEMOS), ("STDLIB_FAULT_DEMOS", STDLIB_FAULT_DEMOS)] {
        let canonical = extract_str_array(&own, name);
        assert_eq!(canonical.len(), list.len(), "this file's own extraction of {name} lost or gained entries");
        for (path, names) in copies {
            if !names.contains(&name) {
                continue;
            }
            let copy =
                std::fs::read_to_string(format!("{manifest}/../{path}")).unwrap_or_else(|e| panic!("read {path}: {e}"));
            assert_eq!(extract_str_array(&copy, name), canonical, "{path}'s {name} has drifted from this file's");
        }
    }
    assert_eq!(copies.len() + 1, 5, "a copy was added to or removed from the tree without updating this count");
}

/// The library's `map` is the twin's hand-written `map` (`FIRST_ORDER_DEMOS`), so a program calling it emits the twin's
/// λ, rxm and TM text, `$list_map` read as `map`: the library's functions are spliced in ahead of the program, outside
/// it, as the twin defines its own `map` first. 3,203 unary TM states at the base.
#[test]
fn a_library_call_emits_the_text_of_its_hand_written_twin() {
    let library = "fn add1(x) { x + 1 } [3, 1, 2].map(add1)";
    let twin = "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn add1(x) { x + 1 } [3, 1, 2].map(add1)";
    let emitted = |src: &str| {
        let prog = parse(src).0.unwrap();
        let (core, ty) = (desugar(&prog), result_type(&prog).unwrap());
        let lambda = redextape_core::lambda::print_lambda(&redextape_core::lambda::lower(&core).unwrap());
        let header = RxmHeader::for_type(&ty).unwrap();
        let rxm = print_rxm_with(&lower_program(&core).unwrap(), &header);
        let d = run_tm_described(&core, EncodingKind::Unary, ty, TM_DEFAULT_CAPS).unwrap();
        (lambda, rxm, print_tm_with(&d.machine, &d.header), d.machine.states.len())
    };
    let (lambda, rxm, tm, states) = emitted(library);
    let (twin_lambda, twin_rxm, twin_tm, twin_states) = emitted(twin);
    assert!(lambda.contains("$list_map"), "the library's `map` keeps its alias: {lambda}");
    assert_eq!(lambda.replace("$list_map", "map"), twin_lambda, "λ");
    assert_eq!(rxm.replace("$list_map", "map"), twin_rxm, "rxm");
    assert_eq!(tm.replace("$list_map", "map"), twin_tm, "TM");
    assert_eq!((states, twin_states), (4_050, 4_050), "unary TM states");
}

/// `panic` and `assert` on paths that never fault: a `panic` in the arm a recursion never reaches, an
/// `assert` in a loop that holds on every pass, and a `panic` in the arm a `let` never takes. Run
/// three-way and read back from their files, as `DIV_MOD_DEMOS` is. `redextape-native/tests/native_oracle.rs`
/// and `llvm_oracle.rs` copy this list and `PANIC_FAULT_DEMOS`; see `panic_demos_stay_synced_with_every_copy`.
const PANIC_DEMOS: &[&str] = &[
    "fn get(xs, i) { if is_empty(xs) { panic(\"index out of range\") } else if i == 0 { head(xs) } else { get(tail(xs), i - 1) } } get([4, 5, 6], 2)",
    "let mut n = 3; let mut acc = 0; while n > 0 { assert(n <= 3, \"n grew\"); acc = acc + n; n = n - 1; } acc",
    "let xs = if false { panic(\"no list\") } else { [1, 2] }; head(tail(xs))",
    "fn total(xs: List<Nat>) -> Nat { assert(xs.len() > 0); for i in 1..=2 { if i == 1 { continue; } return match xs { [] => panic(\"empty\"), [h, t @ ..] => h + t.sum() }; } 0 } total([1, 2, 3])",
];

/// Programs that fault through a `panic` or a failed `assert`: the reference's `RuntimeError` with the
/// fault's own text, λ's Ω and every TM leg's fault spin, so each runs as `FAULT_DEMOS` is. Each reaches
/// its fault a different way: at the top, through recursion, a bare `assert`, inside a loop, the second
/// of two sites, and with a value after it. The texts are pinned in `tests/panic_assert.rs`.
const PANIC_FAULT_DEMOS: &[&str] = &[
    "panic(\"boom\")",
    "fn get(xs, i) { if is_empty(xs) { panic(\"index out of range\") } else if i == 0 { head(xs) } else { get(tail(xs), i - 1) } } get([4, 5, 6], 3)",
    "let x = 2; assert(x > 3); x",
    "let mut n = 3; while n > 0 { n = n - 1; assert(n != 1, \"n reached 1\"); } n",
    "fn pick(n) { if n == 0 { panic(\"zero\") } else if n == 1 { panic(\"one\") } else { n } } pick(1)",
    "panic(\"first\"); 5",
    "fn total(xs: List<Nat>) -> Nat { assert(xs.len() > 0, \"empty input\"); match xs { [] => panic(\"wrong site\"), [h, t @ ..] => h + t.sum() } } total([])",
];

#[test]
fn three_way_oracle_on_panics_that_never_fire() {
    for src in PANIC_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn panic_demos_read_back_from_their_files() {
    read_back_from_files(PANIC_DEMOS);
}

#[test]
fn panic_fault_demos_fault_from_their_files() {
    for src in PANIC_FAULT_DEMOS {
        assert_faults_from_its_files(src);
    }
}

/// `src`'s `.rxm` file faults with the reference's own text, and each machine's `.tm` file spins in a fault
/// state, which in the symbolic one is the `fail` instruction's `pc{i}.fault`.
fn assert_faults_from_its_files(src: &str) {
    {
        let Err(RunError::Runtime(fault)) = run(src) else { panic!("{src} must fault in the reference") };
        let prog = parse(src).0.unwrap();
        let (core, ty) = (desugar(&prog), result_type(&prog).unwrap());
        let header = RxmHeader::for_type(&ty).unwrap_or_else(|| panic!("{src} gets an rxm header"));
        let doc = parse_rxm_full(&print_rxm_with(&lower_program(&core).unwrap(), &header));
        let (Some(listing), Some(_)) = (doc.program, doc.header) else { panic!("{src}: {:?}", doc.diagnostics) };
        let mut cursor = RxmCursor::new(&listing, RXM_CAPS);
        for _ in cursor.by_ref() {}
        assert_eq!(cursor.status(), Some(&RxmStatus::Faulted(fault.message)), ".rxm of {src}");

        let caps = TmCaps { steps: 20_000, cells: 20_000 };
        for &kind in MachineKind::ALL {
            match kind {
                MachineKind::Unary | MachineKind::Binary => {
                    let d = run_tm_described(&core, char_encoding(kind), ty.clone(), caps)
                        .unwrap_or_else(|e| panic!("{src}: {e:?}"));
                    let doc = parse_tm_full(&print_tm_with(&d.machine, &d.header));
                    let (Some(m), Some(h)) = (doc.machine, doc.header) else { panic!("{src}: {:?}", doc.diagnostics) };
                    let (_, state, status, _) = simulate_final(&m, &h.init(m.tapes), run_caps(&h));
                    assert_eq!(status, TmStatus::HitCap, ".tm ({kind:?}) of {src}");
                    let name = &m.states[state as usize].name;
                    assert!(
                        name.starts_with("fl") && name.ends_with(".fault"),
                        ".tm ({kind:?}) of {src} stopped at {name}"
                    );
                }
                MachineKind::Symbolic => {
                    let prog = lower_program(&core).unwrap();
                    let (m, _) = symbolic_from_its_file(src, &prog, &ty);
                    let end = simulate_symbolic(&m, caps, &mut |_| {});
                    assert_eq!(end.status, TmStatus::HitCap, ".tm ({kind:?}) of {src}");
                    let name = &m.states[end.state as usize].name;
                    let at =
                        name.strip_prefix("pc").and_then(|n| n.strip_suffix(".fault")).and_then(|i| i.parse().ok());
                    assert!(
                        matches!(at.and_then(|i: usize| prog.code.get(i)), Some(Instr::Fail(_))),
                        ".tm ({kind:?}) of {src} stopped at {name}"
                    );
                }
            }
        }
    }
}

#[test]
fn three_way_panics_and_failed_asserts_diverge_on_all_backends() {
    for src in PANIC_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

/// Structs: a literal printed, one read in written order, shorthand and update from a variable and from
/// a call, a loop over field assignments, a projection under a user `head` and `tail`, compound field
/// assignment, a generic declaration, a nested path assignment after a copy, a recursive declaration
/// and a closure reading a field. Run three-way and read back from their files, as `PANIC_DEMOS` is.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list and
/// `RECORD_FAULT_DEMOS`; see `record_demos_stay_synced_with_every_copy`.
const RECORD_DEMOS: &[&str] = &[
    "struct Link<T> { next: Chain<T> } enum Chain<T> { End(T), Next(Link<T>) } \
     Chain::Next(Link { next: Chain::End(true) })",
    "struct P { x: Nat, y: Nat } P { x: 1, y: 2 }",
    "struct P { x: Nat, y: Nat } let p = P { y: 2, x: 1 }; p.x * 10 + p.y",
    "struct P { x: Nat, y: Nat } let x = 3; let p = P { x, y: 4 }; P { y: 9, ..p }",
    "struct P { x: Nat, y: Nat } fn mk(n: Nat) -> P { P { x: n, y: n } } P { y: 7, ..mk(1) }",
    "struct P { x: Nat, y: Nat } let mut c = P { x: 0, y: 0 }; while c.x < 5 { c.x = c.x + 1; c.y = c.y + c.x; } c",
    "struct P { x: Nat, y: Nat } fn head(x) { x + 1 } fn tail(x) { x } P { x: 1, y: 2 }.y",
    "struct P { x: Nat, y: Nat } let mut c = P { x: 1, y: 0 }; c.x += 4; c.x *= 3; c.x",
    "struct Pair<A, B> { a: A, b: B } fn swap<A, B>(p: Pair<A, B>) -> Pair<B, A> { Pair { a: p.b, b: p.a } } swap(Pair { a: 1, b: [true] })",
    "struct In { v: Nat } struct Out { i: In, w: Bool } let mut o = Out { i: In { v: 1 }, w: true }; let before = o; o.i.v = 7; (before.i.v, o)",
    "struct T { v: Nat, kids: List<T> } let t = T { v: 1, kids: [T { v: 2, kids: [] }] }; (t.v + head(t.kids).v, t)",
    "struct P { x: Nat, y: Nat } [P { x: 1, y: 2 }, P { x: 3, y: 4 }].map(|p| p.x)",
];

/// A field read feeding a fault: the reference's `head of empty list`, λ's Ω and every TM leg's fault
/// spin, as `FAULT_DEMOS` runs.
const RECORD_FAULT_DEMOS: &[&str] = &["struct Q { xs: List<Nat> } head(Q { xs: [] }.xs)"];

#[test]
fn three_way_oracle_on_records() {
    for src in RECORD_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn record_demos_read_back_from_their_files() {
    read_back_from_files(RECORD_DEMOS);
}

#[test]
fn three_way_record_faults_diverge_on_all_backends() {
    for src in RECORD_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-native/tests/llvm_oracle.rs` copy
/// `RECORD_DEMOS` and `RECORD_FAULT_DEMOS`, as `panic_demos_stay_synced_with_every_copy` says.
#[test]
fn record_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[("RECORD_DEMOS", RECORD_DEMOS.len()), ("RECORD_FAULT_DEMOS", RECORD_FAULT_DEMOS.len())]);
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-native/tests/llvm_oracle.rs` copy `PANIC_DEMOS`
/// and `PANIC_FAULT_DEMOS`, for the reason `first_order_demos_stay_synced_across_every_copy` gives.
/// `git grep -l 'const PANIC_DEMOS' -- crates` finds every copy, and the count is asserted for the reason
/// that test gives.
#[test]
fn panic_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[("PANIC_DEMOS", PANIC_DEMOS.len()), ("PANIC_FAULT_DEMOS", PANIC_FAULT_DEMOS.len())]);
}

/// Top-level functions after a statement or an `assert`: `defunc` hoists every `fn` on the root spine,
/// through `Seq`s and past fault tests, as it hoists the leading ones. A function passed after a call, a
/// loop, a value-used `if`, a group, a respelled builtin and a redefined name, and one past each kind of fault
/// test. `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this
/// list and the two below; see `root_fn_demos_stay_synced_with_every_copy`.
const ROOT_FN_DEMOS: &[&str] = &[
    "fn a(x) { x } a(1); fn b(f) { f(1) } b(a)",
    "let mut i = 0; let mut s = 0; while i < 4 { i = i + 1; s = s + i; } fn twice(f, x) { f(f(x)) } fn inc(x) { x + 1 } twice(inc, s)",
    "fn ap(g, v) { g(v) } let a = ap(|x| x + 1, 1); ap(|x| x, a); let b = a * 3; fn dbl(x) { x * 2 } ap(dbl, b)",
    "fn ap(g, v) { g(v) } if ap(|x| x, true) { 1 } else { 2 }; fn inc(x) { x + 1 } ap(inc, 2)",
    "let mut k = 3; k = k + 1; fn even(n) { if n == 0 { true } else { odd(n - 1) } } fn odd(n) { if n == 0 { false } else { even(n - 1) } } fn pick(p, x) { if p(x) { 1 } else { 0 } } pick(even, k) * 10 + pick(odd, k)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } [0].map(|x| x); fn head(x) { x + 10 } [1, 2].map(|x| x * 10)",
    "fn a(x) { x + 1 } fn ap(g, v) { g(v) } let mut r = 1; r = ap(a, r); fn a(x) { x * 10 } ap(a, r)",
    "let mut r = 0; r = head([3, 4]); fn head(x) { x + 10 } fn ap(g, v) { g(v) } ap(head, r)",
    "let mut s = 0; for i in 0..4 { s = s + i; } fn ap(g, v) { g(v) } ap(|y| y + 1, s)",
    "fn ap(g, v) { g(v) } assert(ap(|x| x, true)); fn inc(x) { x + 1 } ap(inc, 2)",
    "fn ap(g, v) { g(v) } let k = ap(|x| x + 1, 1); assert(k == 2, \"k\"); let m = k * 2; fn dbl(x) { x * 2 } ap(dbl, m)",
    "fn ap(g, v) { g(v) } let n = 3; if n == 0 { panic(\"zero\") } fn inc(x) { x + 1 } ap(inc, n)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } assert(true); fn head(x) { x + 10 } [1, 2].map(|x| x * 10)",
];

/// A root function after a statement whose program faults, at a `head` inside it and at an `assert`
/// before it: the reference's text, λ's cap and every TM leg's fault spin.
const ROOT_FN_FAULT_DEMOS: &[&str] = &[
    "fn first(xs) { head(xs) } let e = tail([1]); is_empty(e); fn ap(g, x) { g(x) } ap(first, e)",
    "fn ap(g, v) { g(v) } assert(ap(|x| x, false), \"no\"); fn inc(x) { x + 1 } ap(inc, 2)",
];

/// Root functions after a loop that leaves a mutable for a closure to read, and after a closure that
/// assigns one: λ refuses each as it does `MUTABLE_TM_ONLY_DEMOS`, and the TM legs agree with the reference.
const ROOT_FN_TM_ONLY_DEMOS: &[&str] = &[
    "let mut i = 0; while i < 2 { i = i + 1; } fn ap(g, v) { g(v) } ap(|y| y + i, 1)",
    "let mut n = 0; fn ap(g, v) { g(v) } ap(|y| { n = n + y; n }, 5); fn id(x) { x } ap(id, n)",
];

#[test]
fn three_way_oracle_on_root_fns_after_statements() {
    for src in ROOT_FN_DEMOS {
        assert_three_way(src);
    }
}

/// A root function past a statement that nothing calls, ending the program: `defunc` drops it and the
/// program returns `()`. No oracle above decodes `Unit` by the reference's witness, which has no
/// encoding to read (`decode`'s doc), so each leg is read by its type decoder instead.
const ROOT_FN_UNIT_DEMOS: &[&str] = &["fn ap(g, v) { g(v) } ap(|x| x, 1); fn inc(x) { x + 1 }"];

#[test]
fn a_dead_root_fn_at_the_end_returns_unit_on_every_backend() {
    let [src] = ROOT_FN_UNIT_DEMOS else { panic!("one Unit demo") };
    assert_eq!(run(src).ok(), Some(Value::Unit), "the reference's value");
    let (core, ty, mut cursor) = rxm_run(src);
    assert_eq!(ty, Ty::Unit);
    cursor.by_ref().for_each(drop);
    assert_eq!(cursor.status(), Some(&RxmStatus::Halted), "the rxm cursor halts");
    assert_eq!(decode_rxm_ty_opaque(&cursor.into_outcome(), &ty), Some(Value::Unit));
    match run_lambda(&core, MAX_REDUCTION_STEPS) {
        LambdaRun::Reduced(nf) => assert_eq!(decode_lambda_ty_opaque(&nf, &ty), Some(Value::Unit)),
        other => panic!("λ must reduce {src}: {other:?}"),
    }
    let uenc = Unary::default();
    let (btm, bwidth) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    let benc = Binary::at(bwidth.expect("Binary::field_width() is always Some"));
    for (run, enc) in [(run_tm_fitted(&core, &uenc, TM_DEFAULT_CAPS).0, &uenc as &dyn Encoding), (btm, &benc)] {
        match run {
            TmRun::Ran { tapes } => assert_eq!(decode_tape_ty_opaque(&tapes, &ty, enc), Some(Value::Unit)),
            other => panic!("the TM must run {src}: {other:?}"),
        }
    }
    match symbolic_leg(src, &core, TM_DEFAULT_CAPS) {
        SymbolicRun::Ran { outcome, .. } => assert_eq!(decode_rxm_ty_opaque(&outcome, &ty), Some(Value::Unit)),
        other => panic!("the symbolic TM must run {src}: {other:?}"),
    }
}

#[test]
fn three_way_root_fn_faults_diverge_on_all_backends() {
    let [at_head, at_assert] = ROOT_FN_FAULT_DEMOS else { panic!("pin each fault's text") };
    for (src, text) in [(*at_head, "head of empty list"), (*at_assert, "no")] {
        let reference = run(src);
        assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message == text), "{src}: {reference:?}");
        assert_three_way_diverges(src);
    }
}

#[test]
fn root_fns_after_statements_lambda_refuses_agree_reference_and_tm() {
    for src in ROOT_FN_TM_ONLY_DEMOS {
        assert_tm_only(src);
    }
}

/// The native oracles copy the root-function lists, read as text for the reason
/// `first_order_demos_stay_synced_across_every_copy` gives. `git grep -l 'const ROOT_FN_DEMOS' -- crates`
/// finds every copy.
#[test]
fn root_fn_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("ROOT_FN_DEMOS", ROOT_FN_DEMOS.len()),
        ("ROOT_FN_FAULT_DEMOS", ROOT_FN_FAULT_DEMOS.len()),
        ("ROOT_FN_TM_ONLY_DEMOS", ROOT_FN_TM_ONLY_DEMOS.len()),
        ("ROOT_FN_UNIT_DEMOS", ROOT_FN_UNIT_DEMOS.len()),
    ]);
}

/// Enums: a generic one built with and without fields, a recursive one built by recursion, a variant
/// passed as a function, a tuple of variants, two type parameters, two enums that name each other, a
/// recursive value grown in a loop, a path above its declaration in a program whose own `fn cons`
/// must not reach the lowering, a function field, and a `match` that binds the whole value. A variant
/// is its zero-based tag consed onto its fields, so no backend gains a node, instruction or builtin.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list and `ENUM_FAULT_DEMOS`;
/// see `enum_demos_stay_synced_with_every_copy`. The reference's text for each is pinned in `tests/enums.rs`.
const ENUM_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } [Option::None, Option::Some(1)]",
    "enum Tree { Leaf, Node(Tree, Nat, Tree) } fn build(n: Nat) -> Tree { if n == 0 { Tree::Leaf } else { Tree::Node(build(n - 1), n, Tree::Leaf) } } build(3)",
    "enum Option<T> { None, Some(T) } [1, 2].map(Option::Some)",
    "enum Shape { Dot, Square(Nat) } (Shape::Square(2), Shape::Dot)",
    "enum Either<A, B> { Left(A), Right(B) } [Either::Left(1), Either::Right(true)]",
    "enum Forest { Empty, Grove(Rose, Forest) } enum Rose { Rose(Nat, Forest) } Rose::Rose(1, Forest::Empty)",
    "enum Peano { Z, S(Peano) } let mut n = Peano::Z; for _i in 0..4 { n = Peano::S(n); } n",
    "fn cons(a, b) { a } let x = Option::Some(1); enum Option<T> { None, Some(T) } x",
    "enum Op { Inc(fn(Nat) -> Nat), Const(Nat) } Op::Inc(|x| x + 1)",
    "enum Option<T> { None, Some(T) } match Option::Some(1) { v => [v], }",
];

/// A field's own fault: the constructor's argument is evaluated before the cell is built, so each
/// strict leg faults with its text and λ, which demands the field when it reads the result, has no
/// normal form. Copied with `ENUM_DEMOS`.
const ENUM_FAULT_DEMOS: &[&str] = &["enum Option<T> { None, Some(T) } Option::Some(panic(\"no\"))"];

#[test]
fn three_way_oracle_on_enums() {
    for src in ENUM_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn enum_demos_read_back_from_their_files() {
    read_back_from_files(ENUM_DEMOS);
}

#[test]
fn three_way_enum_faults_diverge_on_all_backends() {
    for src in ENUM_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-native/tests/llvm_oracle.rs` copy `ENUM_DEMOS`
/// and `ENUM_FAULT_DEMOS`, for the reason `first_order_demos_stay_synced_across_every_copy` gives.
/// `git grep -l 'const ENUM_DEMOS' -- crates` finds every copy, and the count is asserted for the reason
/// that test gives.
#[test]
fn enum_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[("ENUM_DEMOS", ENUM_DEMOS.len()), ("ENUM_FAULT_DEMOS", ENUM_FAULT_DEMOS.len())]);
}

/// Matching on enum variants, `if let` and `while let`: a payload with a fallback, alternatives across a
/// tuple, a tree, mixed `else if` and `else if let`, a `while let` that `continue`s, an evaluator, a
/// β-step, a guard that falls through, look-alike variants of two enums and a one-variant enum, and an
/// alternative binding fields at different places. A match lowers to `$head`/`$tail` reads and `if`s,
/// so no backend gains a node. `native_oracle.rs` and `llvm_oracle.rs` copy this list and the three
/// below (`match_enum_demos_stay_synced_with_every_copy`); `tests/match_enums.rs` pins the values.
const MATCH_ENUM_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } fn head(x) { x } fn tail(x) { x } fn or_else(o, d) { match o { Option::Some(x) => x, Option::None => d } } or_else(Option::Some(3), 0) + or_else(Option::None, 4)",
    "enum Option<T> { None, Some(T) } fn add(a, b) { match (a, b) { (Option::Some(x), Option::Some(y)) => x + y, (Option::Some(x), _) | (_, Option::Some(x)) => x, _ => 0, } } [add(Option::Some(1), Option::Some(2)), add(Option::None, Option::Some(5))]",
    "enum Tree { Leaf, Node(Tree, Nat, Tree) } fn sum(t) { match t { Tree::Leaf => 0, Tree::Node(l, v, r) => sum(l) + v + sum(r) } } fn depth(t) { match t { Tree::Leaf => 0, Tree::Node(l, _, r) => { let a = depth(l); let b = depth(r); if a > b { a + 1 } else { b + 1 } } } } let e = Tree::Leaf; let t = Tree::Node(Tree::Node(e, 1, e), 2, Tree::Node(Tree::Node(e, 3, e), 4, e)); (sum(t), depth(t))",
    "enum Option<T> { None, Some(T) } fn f(a, b) { let mut n = 0; if let Option::Some(x) = a { n = x; } if let Option::Some(y) = b { n = n + y * 10; } else if let Option::None = a { n = 9; } n } [f(Option::Some(1), Option::None), f(Option::None, Option::Some(2)), f(Option::None, Option::None)]",
    "enum Option<T> { None, Some(T) } let mut q = [Option::Some(1), Option::Some(2), Option::Some(4), Option::None, Option::Some(9)]; let mut s = 0; while let [Option::Some(x), r @ ..] = q { q = r; if x == 2 { continue; } s = s + x; } s",
    "enum E { Lit(Nat), Add(E, E), Mul(E, E) } fn ev(e) { match e { E::Lit(n) => n, E::Add(a, b) => ev(a) + ev(b), E::Mul(a, b) => ev(a) * ev(b), } } ev(E::Add(E::Lit(2), E::Mul(E::Lit(3), E::Lit(4))))",
    "enum Option<T> { None, Some(T) } enum Tm { Var(Nat), Lam(Tm), App(Tm, Tm) } fn up(t, c) { match t { Tm::Var(k) => if k < c { t } else { Tm::Var(k + 1) }, Tm::Lam(b) => Tm::Lam(up(b, c + 1)), Tm::App(f, a) => Tm::App(up(f, c), up(a, c)), } } fn sub(t, j, s) { match t { Tm::Var(k) => if k == j { s } else if k > j { Tm::Var(k - 1) } else { t }, Tm::Lam(b) => Tm::Lam(sub(b, j + 1, up(s, 0))), Tm::App(f, a) => Tm::App(sub(f, j, s), sub(a, j, s)), } } fn step(t) { match t { Tm::App(Tm::Lam(b), a) => Option::Some(sub(b, 0, a)), Tm::App(f, a) => if let Option::Some(g) = step(f) { Option::Some(Tm::App(g, a)) } else { Option::None }, _ => Option::None, } } fn norm(t, n) { if n == 0 { t } else if let Option::Some(u) = step(t) { norm(u, n - 1) } else { t } } norm(Tm::App(Tm::Lam(Tm::Var(0)), Tm::Var(5)), 2)",
    "enum Option<T> { None, Some(T) } fn g(o) { match o { Option::Some(x) if x > 0 => x, Option::Some(_) => 9, Option::None => 0 } } [g(Option::Some(3)), g(Option::Some(0)), g(Option::None)]",
    "enum A { X, Y } enum B { Y, X } enum One { Value(Nat) } fn a(v) { match v { A::X => 2, A::Y => 0 } } fn b(v) { match v { B::X => 3, B::Y => 0 } } fn one(v) -> Nat { match v { One::Value(n) => n } } a(A::X) + b(B::X) + int(one(One::Value(4)))",
    "enum E { A(Nat), B(Nat, Nat) } fn f(e) { match e { E::A(x) | E::B(_, x) => x } } [f(E::A(3)), f(E::B(1, 5))]",
];

/// The mixed `if let` chain of `MATCH_ENUM_DEMOS` with 99 in place of 9: the fitted unary field cannot
/// hold 99, so the unary leg refuses with `Overflow` while every other leg runs it. Copied with
/// `MATCH_ENUM_DEMOS`.
const MATCH_ENUM_WIDE_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } fn f(a, b) { let mut n = 0; if let Option::Some(x) = a { n = x; } if let Option::Some(y) = b { n = n + y * 10; } else if let Option::None = a { n = 99; } n } [f(Option::Some(1), Option::None), f(Option::None, Option::Some(2)), f(Option::None, Option::None)]",
];

/// The whole de Bruijn reducer, two β-steps to `Tm::Var(5)`: the unary leg stops at `TM_DEFAULT_CAPS`
/// while every other leg runs it. A cap, not a width refusal, so it is asserted apart from
/// `MATCH_ENUM_WIDE_DEMOS`. Copied with `MATCH_ENUM_DEMOS`.
const MATCH_ENUM_UNARY_CAPPED_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } enum Tm { Var(Nat), Lam(Tm), App(Tm, Tm) } fn up(t, c) { match t { Tm::Var(k) => if k < c { t } else { Tm::Var(k + 1) }, Tm::Lam(b) => Tm::Lam(up(b, c + 1)), Tm::App(f, a) => Tm::App(up(f, c), up(a, c)), } } fn sub(t, j, s) { match t { Tm::Var(k) => if k == j { s } else if k > j { Tm::Var(k - 1) } else { t }, Tm::Lam(b) => Tm::Lam(sub(b, j + 1, up(s, 0))), Tm::App(f, a) => Tm::App(sub(f, j, s), sub(a, j, s)), } } fn step(t) { match t { Tm::App(Tm::Lam(b), a) => Option::Some(sub(b, 0, a)), Tm::App(f, a) => if let Option::Some(g) = step(f) { Option::Some(Tm::App(g, a)) } else { Option::None }, _ => Option::None, } } fn norm(t, n) { if n == 0 { t } else if let Option::Some(u) = step(t) { norm(u, n - 1) } else { t } } norm(Tm::App(Tm::App(Tm::Lam(Tm::Lam(Tm::Var(1))), Tm::Var(5)), Tm::Var(3)), 5)",
];

/// An arm whose body panics, taken: each strict leg faults with `empty`, and λ and every TM leg run to
/// their caps, as `FAULT_DEMOS` do. Copied with `MATCH_ENUM_DEMOS`.
const MATCH_ENUM_FAULT_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } fn un(o) { match o { Option::Some(x) => x, Option::None => panic(\"empty\") } } un(Option::None)",
];

#[test]
fn three_way_oracle_on_match_enums() {
    for src in MATCH_ENUM_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn match_enum_demos_read_back_from_their_files() {
    read_back_from_files(MATCH_ENUM_DEMOS);
}

/// The reference, λ, the binary leg and the symbolic leg agree on each program, while the unary leg
/// stops as `unary` says: `Overflow` for a value too wide for its fitted field, `HitCap` for one it
/// cannot reach within `TM_DEFAULT_CAPS`. Without the unary half, a demo that slipped under the ceiling
/// would pass here while proving nothing about it.
fn assert_unary_stops(src: &str, unary: fn(&TmRun) -> bool, why: &str) {
    assert_unary_stops_with(Language::Redextape, Options::default(), src, unary, why);
}

/// `assert_unary_stops` over `src` written in `language` and parsed under `options`.
fn assert_unary_stops_with(language: Language, options: Options, src: &str, unary: fn(&TmRun) -> bool, why: &str) {
    let reference = run_with(language, options, src);
    let prog = parsed_with(language, options, src, &reference);
    let reference = reference.unwrap_or_else(|e| panic!("reference run failed for {src}: {e:?}"));
    let want = reference.observable();
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
    let core = desugar(&prog);
    assert_mints_no_bindable_name(language, src, &core);
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("λ did not reduce {src}") };
    assert_eq!(decode(&nf, &reference), Some(want.clone()), "reference vs λ disagree for: {src}");
    assert_eq!(decode_lambda_ty_opaque(&nf, &ty), Some(want.clone()), "λ's type decode for: {src}");
    let utm = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0;
    assert!(unary(&utm), "the unary leg must stop with {why} on {src}, not {utm:?}");
    let (btm, bwidth) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    let TmRun::Ran { tapes } = btm else { panic!("binary did not run {src}: {btm:?}") };
    let benc = Binary::at(bwidth.expect("Binary::field_width() is always Some"));
    assert_eq!(decode_tape_reason(&tapes, &reference, &benc).ok(), Some(want.clone()), "binary-TM for: {src}");
    assert_eq!(decode_tape_ty_opaque(&tapes, &ty, &benc), Some(want.clone()), "binary-TM's type decode for: {src}");
    let symbolic = symbolic_leg(src, &core, TM_DEFAULT_CAPS);
    let SymbolicRun::Ran { outcome, .. } = symbolic else { panic!("the symbolic TM did not run {src}: {symbolic:?}") };
    assert_eq!(decode_rxm_reason(&outcome, &reference).ok(), Some(want.clone()), "symbolic-TM for: {src}");
    assert_eq!(decode_rxm_ty_opaque(&outcome, &ty), Some(want), "symbolic-TM's type decode for: {src}");
}

#[test]
fn match_enum_wide_demos_overflow_only_the_unary_leg() {
    for src in MATCH_ENUM_WIDE_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
    }
}

#[test]
fn match_enum_capped_demos_cap_only_the_unary_leg() {
    for src in MATCH_ENUM_UNARY_CAPPED_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::HitCap), "HitCap");
    }
}

#[test]
fn three_way_match_enum_faults_diverge_on_all_backends() {
    for src in MATCH_ENUM_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-native/tests/llvm_oracle.rs` copy the four
/// match-on-enum lists, for the reason `first_order_demos_stay_synced_across_every_copy` gives.
/// `git grep -l 'const MATCH_ENUM_DEMOS' -- crates` finds every copy.
#[test]
fn match_enum_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("MATCH_ENUM_DEMOS", MATCH_ENUM_DEMOS.len()),
        ("MATCH_ENUM_WIDE_DEMOS", MATCH_ENUM_WIDE_DEMOS.len()),
        ("MATCH_ENUM_UNARY_CAPPED_DEMOS", MATCH_ENUM_UNARY_CAPPED_DEMOS.len()),
        ("MATCH_ENUM_FAULT_DEMOS", MATCH_ENUM_FAULT_DEMOS.len()),
    ]);
}

/// Struct patterns in a `match` (literal field, shorthand, `..`, an empty struct, an or-pattern binding
/// one name at two fields), in `if let` and `while let` on generic structs, in `let`, as a `for` element
/// and as `fn` and closure parameters, with a tuple parameter whose name a later plain parameter rebinds,
/// and two matches a field past the first decides, so a test that reads the wrong slot picks another arm.
/// A record is an untagged cell list, so every pattern lowers to `$head`/`$tail` reads and `if`s and no
/// backend gains a node. `native_oracle.rs` and `llvm_oracle.rs` copy this list and the one below
/// (`struct_pattern_demos_stay_synced_with_every_copy`); `tests/struct_patterns.rs` pins the values.
const STRUCT_PATTERN_DEMOS: &[&str] = &[
    "struct Point { x: Nat, y: Nat } let p = Point { x: 3, y: 4 }; match p { Point { x: 0, y } => y, Point { x, y } => x * 10 + y }",
    "struct Point { x: Nat, y: Nat } let Point { y, .. } = Point { x: 1, y: 9 }; y",
    "struct Empty {} match (Empty {}) { Empty {} => 42 }",
    "struct Box<T> { value: T } let b = Box { value: Option::Some(5) }; if let Box { value: Option::Some(n) } = b { n + 1 } else { 0 }",
    "struct Pair<A, B> { left: A, right: B } let mut p = Pair { left: 3, right: 0 }; while let Pair { left: n, right: acc } = p { if n == 0 { break; } p = Pair { left: n - 1, right: acc + n }; } p.right",
    "struct Point { x: Nat, y: Nat } let mut s = 0; for Point { x, y } in [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }] { s += x * y; } s",
    "struct Point { x: Nat, y: Nat } fn norm2(Point { x, y }: Point) -> Nat { x * x + y * y } norm2(Point { x: 3, y: 4 })",
    "fn pick((a, b), c) { a + b + c } pick((1, 2), 5)",
    "struct Point { x: Nat, y: Nat } [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }].map(|Point { x, y }| x + y)",
    "[1, 2, 3].zip([4, 5, 6]).map(|(a, b)| a + b)",
    "struct Point { x: Nat, y: Nat } let p = Point { x: 0, y: 5 }; match p { Point { x: 0, y: v } | Point { x: v, y: 0 } => v, _ => 99 }",
    "struct P { x: Nat, y: Nat } match (P { x: 5, y: 0 }) { P { y: 0, .. } => 1, _ => 2 }",
    "struct S { a: Nat, b: Nat, c: Nat, d: Nat } let s = S { a: 1, b: 2, c: 3, d: 4 }; match s { S { d: 9, .. } => 50, S { c: 3, a, .. } => a + 10, _ => 0 }",
];

/// A tuple pattern as a `for` element over a `zip`: its 140 is too wide for the fitted unary field, so
/// the unary leg refuses with `Overflow` while every other leg runs it. Copied with
/// `STRUCT_PATTERN_DEMOS`.
const STRUCT_PATTERN_WIDE_DEMOS: &[&str] =
    &["let mut s = 0; for (a, b) in [1, 2, 3].zip([10, 20, 30]) { s += a * b; } s"];

#[test]
fn three_way_oracle_on_struct_patterns() {
    for (i, src) in STRUCT_PATTERN_DEMOS.iter().enumerate() {
        if i == 2 {
            assert_three_way_unary_overflow(src);
        } else {
            assert_three_way(src);
        }
    }
}

#[test]
fn struct_pattern_demos_read_back_from_their_files() {
    let fits_unary: Vec<&str> =
        STRUCT_PATTERN_DEMOS.iter().enumerate().filter(|(i, _)| *i != 2).map(|(_, src)| *src).collect();
    read_back_from_files(&fits_unary);

    // Entry 2 produces `42`, which overflows Unary TM's signed ZigZag range (`-32..=31`).
    let src = STRUCT_PATTERN_DEMOS[2];
    let want = run(src).unwrap_or_else(|e| panic!("{src}: {e:?}")).observable();
    let prog = parse(src).0.unwrap();
    let (core, ty) = (desugar(&prog), result_type(&prog).unwrap());
    let header = RxmHeader::for_type(&ty).unwrap_or_else(|| panic!("{src} gets an rxm header"));
    let doc = parse_rxm_full(&print_rxm_with(&lower_program(&core).unwrap(), &header));
    let (Some(listing), Some(header)) = (doc.program, doc.header) else { panic!("{src}: {:?}", doc.diagnostics) };
    let mut cursor = RxmCursor::new(&listing, RXM_CAPS);
    for _ in cursor.by_ref() {}
    assert_eq!(cursor.status(), Some(&RxmStatus::Halted), "{src}");
    assert_eq!(
        decode_rxm_ty_file_reason(cursor.rr(), cursor.rr_tag(), cursor.heap(), cursor.heap_tags(), &header.result),
        Ok(want.clone()),
        ".rxm of {src}"
    );
    let unary = run_tm_described(&core, EncodingKind::Unary, ty.clone(), TM_DEFAULT_CAPS);
    assert!(
        matches!(&unary, Ok(d) if matches!(d.run, TmRun::Overflow)) || matches!(unary, Err(TmRun::Overflow)),
        "expected unary-TM Overflow for {src}"
    );
    let d = run_tm_described(&core, EncodingKind::Binary, ty.clone(), TM_DEFAULT_CAPS)
        .unwrap_or_else(|e| panic!("{src}: {e:?}"));
    let doc = parse_tm_full(&print_tm_with(&d.machine, &d.header));
    let (Some(m), Some(h)) = (doc.machine, doc.header) else { panic!("{src}: {:?}", doc.diagnostics) };
    let (tapes, state, status, _) = simulate_final(&m, &h.init(m.tapes), run_caps(&h));
    assert_eq!(value_of_run(&m, &h, &tapes, state, status), Ok(want.clone()), ".tm (Binary) of {src}");
    assert_eq!(symbolic_value_from_its_file(src, &core, &ty), Ok(want), ".tm (Symbolic) of {src}");
}

/// Each faults on the reference with "division by zero" inside a value the new form takes apart and never
/// reads: a parameter pattern, a struct `let`'s `..`, a `for` element and a closure parameter.
/// `STRUCT_PATTERN_FAULT_REWRITES` writes each without it, as `main` already ran it, and
/// `struct_pattern_faults_end_as_their_rewrites_do` keeps every leg's outcome the same for the two, whatever
/// each leg makes of an unread fault. Copied with `STRUCT_PATTERN_DEMOS`.
const STRUCT_PATTERN_FAULT_DEMOS: &[&str] = &[
    "fn f((a, b), c) { a } f((1, 1 / 0), head([]))",
    "struct P { x: Nat, y: Nat } let P { x, .. } = P { x: 1, y: 1 / 0 }; x",
    "struct P { x: Nat, y: Nat } let mut s = 0; for P { x, .. } in [P { x: 1, y: 1 / 0 }] { s += x; } s",
    "[(1, 1 / 0)].map(|(a, b)| a)",
];

/// `STRUCT_PATTERN_FAULT_DEMOS`, in order, each with a name and a tuple part or field read where its pattern
/// stood, so no rewrite goes through the pattern lowering a defect there would move.
const STRUCT_PATTERN_FAULT_REWRITES: &[&str] = &[
    "fn f(p: (Int, Int), c) { p.0 } f((1, 1 / 0), head([]))",
    "struct P { x: Nat, y: Nat } let p = P { x: 1, y: 1 / 0 }; p.x",
    "struct P { x: Nat, y: Nat } let mut s = 0; for p in [P { x: 1, y: 1 / 0 }] { s += p.x; } s",
    "[(1, 1 / 0)].map(|p| p.0)",
];

/// What `src` comes to on the reference, λ, rxm and every TM, each as text two programs of one type can
/// compare: a value decoded by type, a fault's message, or which way a leg stopped short.
fn leg_outcomes(src: &str) -> [String; 6] {
    let reference = run(src);
    let prog = parsed(Language::Redextape, src, &reference);
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
    let core = desugar(&prog);
    let stopped = |how: &dyn std::fmt::Debug| format!("stopped {how:?}");
    let reference = match reference {
        Ok(v) => format!("value {:?}", v.observable()),
        Err(RunError::Runtime(e)) => format!("fault {}", e.message),
        Err(e) => panic!("{src} is refused: {e:?}"),
    };
    let lambda = match run_lambda(&core, 20_000) {
        LambdaRun::Reduced(nf) => format!("value {:?}", decode_lambda_ty_opaque(&nf, &ty)),
        other => stopped(&std::mem::discriminant(&other)),
    };
    let rxm = match lower_program(&core).map(|program| run_rxm(&program, RXM_CAPS)) {
        Ok(RxmRun::Ran(outcome)) => format!("value {:?}", decode_rxm_ty_opaque(&outcome, &ty)),
        Ok(RxmRun::Fault(why)) => format!("fault {why}"),
        Ok(other) => stopped(&other),
        Err(_) => "refused".to_string(),
    };
    let caps = TmCaps { steps: 20_000, cells: 20_000 };
    let unary = match run_tm_fitted(&core, &Unary::default(), caps).0 {
        TmRun::Ran { tapes } => format!("value {:?}", decode_tape_ty_opaque(&tapes, &ty, &Unary::default())),
        other => stopped(&std::mem::discriminant(&other)),
    };
    let binary = match run_tm_fitted(&core, &Binary::default(), caps) {
        (TmRun::Ran { tapes }, width) => {
            let encoding = Binary::at(width.expect("Binary::field_width() is always Some"));
            format!("value {:?}", decode_tape_ty_opaque(&tapes, &ty, &encoding))
        }
        (other, _) => stopped(&std::mem::discriminant(&other)),
    };
    let symbolic = match symbolic_leg(src, &core, caps) {
        SymbolicRun::Ran { outcome, .. } => format!("value {:?}", decode_rxm_ty_opaque(&outcome, &ty)),
        other => stopped(&std::mem::discriminant(&other)),
    };
    [reference, lambda, rxm, unary, binary, symbolic]
}

/// The new forms add no fault behaviour of their own: on every leg each `STRUCT_PATTERN_FAULT_DEMOS` program
/// ends as its rewrite does.
#[test]
fn struct_pattern_faults_end_as_their_rewrites_do() {
    assert_eq!(STRUCT_PATTERN_FAULT_DEMOS.len(), STRUCT_PATTERN_FAULT_REWRITES.len());
    for (pattern, rewrite) in STRUCT_PATTERN_FAULT_DEMOS.iter().zip(STRUCT_PATTERN_FAULT_REWRITES) {
        let legs = leg_outcomes(pattern);
        assert_eq!(legs[0], "fault division by zero", "{pattern}");
        assert_eq!(legs, leg_outcomes(rewrite), "{pattern} against {rewrite}");
    }
}

#[test]
fn struct_pattern_wide_demos_overflow_only_the_unary_leg() {
    for src in STRUCT_PATTERN_WIDE_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
    }
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-native/tests/llvm_oracle.rs` copy the four
/// struct-pattern lists, for the reason `first_order_demos_stay_synced_across_every_copy` gives.
/// `git grep -l 'const STRUCT_PATTERN_DEMOS' -- crates` finds every copy.
#[test]
fn struct_pattern_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("STRUCT_PATTERN_DEMOS", STRUCT_PATTERN_DEMOS.len()),
        ("STRUCT_PATTERN_WIDE_DEMOS", STRUCT_PATTERN_WIDE_DEMOS.len()),
        ("STRUCT_PATTERN_FAULT_DEMOS", STRUCT_PATTERN_FAULT_DEMOS.len()),
        ("STRUCT_PATTERN_FAULT_REWRITES", STRUCT_PATTERN_FAULT_REWRITES.len()),
    ]);
}

/// `name @ pattern` in an arm, a list, a `let`, a parameter and a `for`, and range patterns: signed,
/// stopping short of their end, beside a literal, grouped under a name, and covering `Nat` and `Int` with no `_`. The covering
/// ones, whose outer ends no λ term or unary field can hold, run on every leg only because desugar leaves
/// those comparisons out. `native_oracle.rs` and `llvm_oracle.rs` copy this list and the two below
/// (`at_and_range_pattern_demos_stay_synced_with_every_copy`); `tests/at_and_range_patterns.rs` pins the
/// values.
const AT_AND_RANGE_PATTERN_DEMOS: &[&str] = &[
    "match 5 { n @ 5 => n, _ => 2 }",
    "fn d(x) { match x { 0..=9 => 1, 10..20 => 2, -5..=-1 => 3, _ => 4 } } [d(0), d(9), d(10), d(19), d(20), d(-5), d(-6)]",
    "fn size(n: Nat) { match n { 0 => 0, small @ 1..=9 => small, big @ (10 | 20) => big + 1, _ => 60 } } (size(0), size(7), size(20), size(50))",
    "fn f(n: Nat) { match n { 10..=18446744073709551615 => 2, 0..=9 => 1 } } (f(3), f(12))",
    "fn sign(n) { match n { -9223372036854775808..=-1 => -1, 0 => 0, 1..=9223372036854775807 => 1 } } (sign(-7), sign(0), sign(9))",
    "match [7, 3, 4] { whole @ [first @ 5..=9, rest @ ..] => (whole.len(), first, rest.sum()), _ => (0, 0, 0) }",
    "let p @ (a, b) = (1, 2); let f = |q @ (c, d)| q.0 + c * d; let mut s = 0; for e @ (i, j) in [(1, 2), (3, 4)] { s += i * j + e.0; } (p.1, a, b, f((3, 4)), s)",
    "let mut xs = [1, 2, 30, 4]; let mut s = 0; while let [x @ 0..=9, r @ ..] = xs { s += x; xs = r; } s",
    "fn f(n: Nat) { match [n] { [a @ (0..5 | 8)] => a, [b] => b + 10, _ => 0 } } (f(4), f(5), f(8))",
    "fn f(p: (Nat, Bool)) { let (n @ 0..=18446744073709551615, b) = p; if b { n } else { 0 } } f((3, true))",
];

/// Ranges of letters, whose code points pass the widest unary field, so the unary leg refuses with
/// `Overflow` while every other leg runs it.
const AT_AND_RANGE_PATTERN_WIDE_DEMOS: &[&str] = &[
    "fn kind(c) { match c { 'a'..='z' => 1, 'A'..='Z' | '_' => 2, '0'..='9' => 3, _ => 0 } } (kind('q'), kind('_'), kind('7'), kind(' '))",
];

/// A scrutinee that faults before any end is compared: the reference reports it, and λ and every TM run
/// to their step caps.
const AT_AND_RANGE_PATTERN_FAULT_DEMOS: &[&str] = &["match 1 / 0 { 0..=9 => 1, _ => 2 }"];

#[test]
fn three_way_oracle_on_at_and_range_patterns() {
    for src in AT_AND_RANGE_PATTERN_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn at_and_range_pattern_demos_read_back_from_their_files() {
    read_back_from_files(AT_AND_RANGE_PATTERN_DEMOS);
}

#[test]
fn at_and_range_pattern_wide_demos_overflow_only_the_unary_leg() {
    for src in AT_AND_RANGE_PATTERN_WIDE_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
    }
}

#[test]
fn at_and_range_pattern_faults_diverge() {
    for src in AT_AND_RANGE_PATTERN_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-native/tests/llvm_oracle.rs` copy the three
/// lists, for the reason `first_order_demos_stay_synced_across_every_copy` gives.
/// `git grep -l 'const AT_AND_RANGE_PATTERN_DEMOS' -- crates` finds every copy.
#[test]
fn at_and_range_pattern_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("AT_AND_RANGE_PATTERN_DEMOS", AT_AND_RANGE_PATTERN_DEMOS.len()),
        ("AT_AND_RANGE_PATTERN_WIDE_DEMOS", AT_AND_RANGE_PATTERN_WIDE_DEMOS.len()),
        ("AT_AND_RANGE_PATTERN_FAULT_DEMOS", AT_AND_RANGE_PATTERN_FAULT_DEMOS.len()),
    ]);
}

/// `let … else` in a function, a loop of each kind and at the top level, one nested in a block whose
/// function goes on after it, and `?` on operands, in a closure, a loop's body, a method chain and doubled.
/// Both lower to a `match`'s tests and an exit's flags, so no backend gains a node. `native_oracle.rs` and
/// `llvm_oracle.rs` copy this list and the two below (`let_else_demos_stay_synced_with_every_copy`);
/// `tests/let_else_and_question.rs` pins the values.
const LET_ELSE_DEMOS: &[&str] = &[
    "fn first(xs) { let Option::Some(x) = xs.get(0) else { return 0; }; x + 1 } (first([4]), first([]))",
    "fn f(o) { let x = 9; let Option::Some(x) = o else { return x; }; x.sum() } (f(Option::Some([3, 4])), f(Option::None))",
    "let mut s = 0; let mut i = 0; let xs = [3, 4]; loop { let Option::Some(x) = xs.get(i) else { break; }; s += x; i += 1; } s",
    "let mut s = 0; for t in [(1, 2), (0, 5), (1, 7)] { let (1, n) = t else { s += 10; continue; }; s += n; } s",
    "fn f(o) { let Option::Some(x) = o else { return 0; }; { let Option::Some(y) = x else { return 1; }; if y > 2 { return y; } }; 2 } [f(Option::Some(Option::Some(5))), f(Option::Some(Option::Some(1))), f(Option::Some(Option::None)), f(Option::None)]",
    "let mut n = 1; let [a, r @ ..] = [5, 6, 7] else { panic(\"empty\") }; n += a; n + r.len()",
    "fn add(a, b) { Option::Some(a? + b?) } (add(Option::Some(2), Option::Some(3)), add(Option::Some(2), Option::None))",
    "let f = |o: Option<Int>| { let x = o?; Option::Some(x + 1) }; (f(Option::Some(1)), f(Option::None))",
    "fn sum(xs) { let mut s = 0; for o in xs { s += o?; } Option::Some(s) } (sum([Option::Some(1), Option::Some(2)]), sum([Option::Some(1), Option::None]))",
    "fn f(xs) { xs.get(1)?.first() } (f([[1], [2, 3]]), f([[1]]))",
    "fn f(o) { Option::Some(o??) } (f(Option::Some(Option::Some(4))), f(Option::Some(Option::None)))",
    "type Found = Option<Int>; fn f(o: Found) -> Found { let n @ (1 | 5..=9) = o? else { return Option::Some(0); }; Option::Some(n + 1) } (f(Option::Some(7)), f(Option::Some(3)), f(Option::None))",
];

/// A string literal's pattern: its letters are too wide for the fitted unary field, so the unary leg refuses
/// with `Overflow` while every other leg runs it. Copied with `LET_ELSE_DEMOS`.
const LET_ELSE_LETTER_DEMOS: &[&str] = &["fn f(s) { let \"go\" = s else { return 0; }; 1 } (f(\"go\"), f(\"no\"))"];

/// An `else` at the top level that panics, taken: each strict leg faults with `nothing`, and λ and every TM
/// leg run to their caps, as `FAULT_DEMOS` do. Copied with `LET_ELSE_DEMOS`.
const LET_ELSE_FAULT_DEMOS: &[&str] = &["let Option::Some(x) = [].first() else { panic(\"nothing\") }; x + 1"];

#[test]
fn three_way_oracle_on_let_else_and_question() {
    for src in LET_ELSE_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn let_else_demos_read_back_from_their_files() {
    read_back_from_files(LET_ELSE_DEMOS);
}

#[test]
fn let_else_letter_demos_overflow_only_the_unary_leg() {
    for src in LET_ELSE_LETTER_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
    }
}

#[test]
fn three_way_let_else_faults_diverge_on_all_backends() {
    for src in LET_ELSE_FAULT_DEMOS {
        assert_three_way_diverges(src);
        assert!(matches!(run(src), Err(RunError::Runtime(e)) if e.message == "nothing"), "{src}");
    }
}

/// λ works out the whole value before the test, so a fault in a part the pattern ignores happens there too.
#[test]
fn a_fault_in_a_part_a_let_else_ignores_diverges_on_all_backends() {
    assert_three_way_diverges("let (1, _) = (1, 1 / 0) else { panic(\"no\") }; 5");
    let twin = "let (1, _) = (1, 1 / 1) else { panic(\"no\") }; 5";
    assert_harmless_twin(Language::Redextape, Options::default(), twin);
}

/// As in a `let … else`, for a part of a `?`'s operand that nothing reads.
#[test]
fn a_fault_in_an_unread_part_of_a_question_marks_operand_diverges_on_all_backends() {
    assert_three_way_diverges("fn f() { Option::Some(Option::Some((1, 1 / 0))?.0) } f()");
    let twin = "fn f() { Option::Some(Option::Some((1, 1 / 1))?.0) } f()";
    assert_harmless_twin(Language::Redextape, Options::default(), twin);
}

/// `redextape-native/tests/native_oracle.rs` and `redextape-native/tests/llvm_oracle.rs` copy the three
/// `let … else` lists, for the reason `first_order_demos_stay_synced_across_every_copy` gives.
/// `git grep -l 'const LET_ELSE_DEMOS' -- crates` finds every copy.
#[test]
fn let_else_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("LET_ELSE_DEMOS", LET_ELSE_DEMOS.len()),
        ("LET_ELSE_LETTER_DEMOS", LET_ELSE_LETTER_DEMOS.len()),
        ("LET_ELSE_FAULT_DEMOS", LET_ELSE_FAULT_DEMOS.len()),
    ]);
}

/// Language twins may pick `Int` vs `Nat` for backend step, width, or `for`-clause budgets, so
/// numeric values compare equal when they represent the same non-negative number.
fn same_num_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Nat(n), Value::Int(i)) | (Value::Int(i), Value::Nat(n)) => *i >= 0 && *n == i.cast_unsigned(),
        (Value::Cons(ha, ta), Value::Cons(hb, tb)) => same_num_value(ha, hb) && same_num_value(ta, tb),
        _ => a == b,
    }
}

/// **THE SAME TASK GIVES THE SAME VALUE IN EVERY LANGUAGE.** Each example under `web/src/examples` written
/// in the rxC or rxML front-end runs to the value its redextape twin, the `.rxt` of the same stem,
/// runs to. The pairs are read from the directory, so a new example is covered without being listed, and
/// at least one is required, so a moved directory or a renamed extension cannot pass on nothing.
#[test]
fn every_task_gives_the_same_value_in_each_language() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/examples");
    let read = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let mut pairs = 0;
    for path in std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()) {
        let language = path.extension().and_then(|x| Language::from_extension(&x.to_string_lossy()));
        let Some(language @ (Language::C | Language::Ml)) = language else { continue };
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let twin = dir.join(format!("{stem}.rxt"));
        let got = run_in(language, &read(&path)).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
        let want = run_in(Language::Redextape, &read(&twin)).unwrap_or_else(|e| panic!("{}: {e:?}", twin.display()));
        assert!(
            same_num_value(&got, &want),
            "{} ({got:?}) and {} ({want:?}) give different values",
            path.display(),
            twin.display()
        );
        pairs += 1;
    }
    assert!(pairs > 0, "no rxC or rxML example stands beside a redextape twin");
}

/// Both native oracles copy these stems so the sync check catches a backend dropping a case.
/// Each oracle reads the web file so an edit to an example reaches every backend.
const EXAMPLE_DEMOS: &[&str] = &["map-fold", "countdown", "shapes", "parse-digits", "box-span", "signed", "rect-move"];

#[test]
fn three_way_oracle_on_the_examples() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/examples");
    for stem in EXAMPLE_DEMOS {
        let path = dir.join(format!("{stem}.rxt"));
        let src = std::fs::read_to_string(&path).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
        assert_three_way(&src);
    }
}

#[test]
fn example_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[("EXAMPLE_DEMOS", EXAMPLE_DEMOS.len())]);
}

/// Programs written in the rxC front-end: a `for` that `continue`s, `k--` then `k++` across zero,
/// a `for (;;)` left by `break`, mutual recursion, and `&&`, `||`, `!`, `/` and `%` at their C
/// precedences. Copied into `redextape-native`'s oracles and kept equal by
/// `c_demos_stay_synced_with_every_copy`.
const C_DEMOS: &[&str] = &[
    "nat main() { nat s = 0; for (nat i = 0; i < 6; i++) { if (i == 2) continue; s += i; } return s; }",
    "nat main() { nat k = 0; k--; k++; return k; }",
    "nat main() { nat n = 0; for (;;) { n++; if (n == 3) break; } return n; }",
    "bool odd(nat n) { if (n == 0) return false; return even(n - 1); } \
     bool even(nat n) { if (n == 0) return true; return odd(n - 1); } bool main() { return even(7); }",
    "nat main() { nat a = 17; bool b = a % 5 == 2 && !(a / 5 < 3) || false; \
     if (b) return a / 5 * 10 + a % 5; return 0; }",
];

/// An rxC program λ cannot finish under `MAX_REDUCTION_STEPS`: an inner loop that reads the outer
/// loop's mutable counter and returns from inside both. The redextape `while` loops it lowers to cost λ
/// the same, so it is the λ backend's limit and not the front-end's; the reference and every TM leg
/// run it.
const C_LAMBDA_CAPPED_DEMOS: &[&str] = &["nat pair(nat n) { for (nat i = 0; i < n; i++) { \
     for (nat j = 0; j < n; j++) { if (i * j == 2) return i * 10 + j; } } return 0; } \
     nat main() { return pair(3); }"];

/// An rxC program that takes the head of an empty list: the reference faults, and λ and every TM leg
/// run to their caps.
const C_FAULT_DEMOS: &[&str] = &["nat main() { list<nat> xs = {}; return head(xs); }"];

const C_DISCARDED_STEP_FAULT_DEMOS: &[&str] = &[
    "nat main() { nat n = 0; for (; n < 1; head({})) n++; return n; }",
    "nat main() { nat n = 0; for (; n < 1; head({})) { n++; continue; } return n; }",
    "nat main() { nat n = 0; for (; n < 1; 1 / 0) n++; return n; }",
];

const C_FOR_INITIALIZER_FAULT_DEMOS: &[&str] = &[
    "nat main() { for (head({});;) return 1; }",
    "nat main() { for (nat x = head({}); false;) {} return 1; }",
    "nat main() { nat x = 0; for (x = head({}); false;) {} return 1; }",
    "nat main() { nat x = 1; for (x %= 0; false;) {} return 1; }",
];

const C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS: &[&str] = &[
    "nat main() { nat x = 1; for (nat i = 0; i < 1; x /= 0) i++; return 1; }",
    "nat main() { nat x = 1; for (nat i = 0; i < 1; x = head({})) { i++; continue; } return 1; }",
];

/// rxC structs, enumerators and `switch`: a struct copied on assignment and passed by value, a
/// compound literal returned and printed with C's designators, a `switch` over enumerators whose
/// `default` comes first and whose stacked labels share a section, and stacked numeric labels.
/// Copied into `redextape-native`'s oracles and kept equal by `c_struct_demos_stay_synced_with_every_copy`.
const C_STRUCT_DEMOS: &[&str] = &[
    "struct point { nat x; nat y; }; nat bump(struct point p) { p.x += 8; return p.x + p.y; } \
     nat main() { struct point a = {.x = 1, .y = 2}; struct point b = a; b.x = 7; return a.x * 10 + b.x + bump(a); }",
    "struct point { nat x; nat y; }; struct point mk(nat n) { return (struct point){.y = n + 1, .x = n}; } \
     struct point main() { struct point p = mk(3); p.y *= 2; return p; }",
    "enum light { RED, AMBER, GREEN, OFF }; int main() { int n = 0; for (int c = RED; c <= OFF; c++) { \
     switch (c) { case OFF: continue; default: n += 1; break; case AMBER: case GREEN: n += 4; break; } n += 10; } \
     return n; }",
    "nat main() { switch (2) { case 1: case 2: return 4; default: return 0; } return 0; }",
];

/// An rxC struct member that holds an empty list, whose head is taken: the reference faults, and λ
/// and every TM leg run to their caps. Copied as `C_STRUCT_DEMOS` is.
const C_STRUCT_FAULT_DEMOS: &[&str] = &["struct bag { list<nat> xs; }; \
     nat main() { struct bag b = {.xs = {}}; return head(b.xs); }"];

#[test]
fn the_c_demos_run_to_their_values() {
    let want = [Value::Nat(13), Value::Nat(1), Value::Nat(3), Value::Bool(false), Value::Nat(32)];
    assert_eq!(C_DEMOS.len(), want.len());
    for (src, want) in C_DEMOS.iter().zip(want) {
        assert_eq!(run_in(Language::C, src).ok(), Some(want), "{src}");
    }
    assert_eq!(run_in(Language::C, C_LAMBDA_CAPPED_DEMOS[0]).ok(), Some(Value::Nat(12)));
}

#[test]
fn three_way_oracle_on_the_c_demos() {
    for src in C_DEMOS {
        assert_three_way_in(Language::C, src);
    }
}

#[test]
fn c_discarded_for_steps_cannot_hide_a_fault() {
    let messages = ["head of empty list", "head of empty list", "division by zero"];
    assert_eq!(C_DISCARDED_STEP_FAULT_DEMOS.len(), messages.len());
    assert_c_for_clause_faults(C_DISCARDED_STEP_FAULT_DEMOS.iter().copied().zip(messages));
}

fn assert_c_for_clause_faults(cases: impl IntoIterator<Item = (&'static str, &'static str)>) {
    for (src, message) in cases {
        let reference = run_in(Language::C, src);
        assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message == message), "{src}");
        let core = desugar(&parsed(Language::C, src, &reference));
        let rxm = lower_program(&core).unwrap();
        assert!(matches!(run_rxm(&rxm, RXM_CAPS), RxmRun::Fault(_)), "{src}");
        let caps = TmCaps { steps: 20_000, cells: 20_000 };
        assert!(matches!(run_tm_fitted(&core, &Unary::default(), caps).0, TmRun::HitCap), "{src}");
        assert!(matches!(run_tm_fitted(&core, &Binary::default(), caps).0, TmRun::HitCap), "{src}");
        assert!(matches!(symbolic_leg(src, &core, caps), SymbolicRun::HitCap), "{src}");
        match run_lambda(&core, MAX_REDUCTION_STEPS) {
            LambdaRun::LowerError(e) => assert!(e.to_string().contains("rxC `for`"), "{e}"),
            LambdaRun::Reduced(term) => panic!("λ produced {:?} for {src}", decode(&term, &Value::Nat(1))),
            other => panic!("expected a λ refusal for {src}: {other:?}"),
        }
    }
}

#[test]
fn c_for_initializers_cannot_hide_a_fault() {
    let messages = ["head of empty list", "head of empty list", "head of empty list", "remainder by zero"];
    assert_eq!(C_FOR_INITIALIZER_FAULT_DEMOS.len(), messages.len());
    assert_c_for_clause_faults(C_FOR_INITIALIZER_FAULT_DEMOS.iter().copied().zip(messages));
}

#[test]
fn c_for_assignment_steps_cannot_hide_a_fault() {
    let messages = ["division by zero", "head of empty list"];
    assert_eq!(C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS.len(), messages.len());
    assert_c_for_clause_faults(C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS.iter().copied().zip(messages));
}

#[test]
fn c_for_steps_are_skipped_after_break_or_return() {
    for (src, want) in [
        ("nat main() { for (;; head({})) break; return 2; }", 2),
        ("nat main() { for (; true; head({})) return 3; return 4; }", 3),
        ("nat main() { for (; false; head({})) {} return 4; }", 4),
        ("nat main() { nat n = 1; for (;; n++) { if (n == 1) break; } return n; }", 1),
    ] {
        assert_eq!(run_in(Language::C, src).ok(), Some(Value::Nat(want)), "{src}");
        assert_three_way_in(Language::C, src);
    }
    let src = "nat main() { nat n = 1; for (;; head({})) { if (n == 1) return n; } return 2; }";
    let reference = run_in(Language::C, src);
    assert_eq!(reference.as_ref().ok(), Some(&Value::Nat(1)));
    let core = desugar(&parsed(Language::C, src, &reference));
    assert_tm_legs_match(src, reference, &core);
    let RxmRun::Ran(outcome) = run_rxm(&lower_program(&core).unwrap(), RXM_CAPS) else {
        panic!("rxm must skip the faulting step after return");
    };
    assert_eq!(decode_rxm_ty_opaque(&outcome, &Ty::Nat), Some(Value::Nat(1)));
}

#[test]
fn c_total_discarded_for_steps_still_run_on_lambda() {
    let src = "nat main() { nat n = 0; for (; n < 2; {n + 1, n / 1}) { n++; continue; } return n; }";
    assert_eq!(run_in(Language::C, src).ok(), Some(Value::Nat(2)));
    assert_three_way_in(Language::C, src);
}

#[test]
fn c_for_with_no_condition_can_return_on_its_first_turn() {
    for src in [
        "nat main() { for (;;) { return 1; } }",
        "nat main() { for (nat n = 1; true; head({})) { if (n == 1) return n; else return 2; } }",
        "nat main() { for (;;) { for (;;) break; return 1; } }",
        "nat main() { for (;;) { return 1; break; } }",
        "nat main() { for (;;) { for (;;) return 1; break; } }",
    ] {
        assert_eq!(run_in(Language::C, src).ok(), Some(Value::Nat(1)), "{src}");
        assert_three_way_in(Language::C, src);
    }
    for exit in ["break", "continue"] {
        let skips_return = format!("nat main() {{ for (;;) {{ if (true) {exit}; return 1; }} }}");
        assert!(matches!(run_in(Language::C, &skips_return), Err(RunError::Static(ds))
            if ds.iter().any(|d| d.message == "type mismatch: expected `nat`, found `void`")));
    }
}

#[test]
fn c_for_first_turn_uses_the_reachable_branch_of_a_literal_if() {
    for src in [
        "nat main() { for (;;) { if (true) return 1; } }",
        "nat main() { for (;;) { if (true) { if (true) return 1; } } }",
        "nat main() { for (;;) { if (false) break; else return 1; } }",
        "nat main() { nat n = 0; for (;;) { if (true) { if (true) return 1; } n++; } }",
        "nat main() { for (;;) { if (true) return 1; else { for (head({});;) return 2; } } }",
        "nat f(bool c) { for (;;) { if (c) { if (true) return 1; } return 2; } } \
         nat main() { return f(false) - f(true); }",
        "nat main() { nat x = 1; for (;; x /= 0) { if (true) break; } return x; }",
        "nat main() { nat x = 1; for (; false; x /= 0) {} return x; }",
        "nat main() { nat x = 2; for (x /= 2; false; x %= 0) {} return x; }",
    ] {
        assert_eq!(run_in(Language::C, src).ok(), Some(Value::Nat(1)), "{src}");
        assert_three_way_in(Language::C, src);
    }
    for src in [
        "nat main() { for (;;) { if (false) return 1; } }",
        "nat f(bool ready) { for (;;) { if (ready) return 1; } } nat main() { return f(true); }",
    ] {
        assert!(
            matches!(run_in(Language::C, src), Err(RunError::Static(ds))
            if ds.iter().any(|d| d.message == "type mismatch: expected `nat`, found `void`")),
            "{src}"
        );
    }
}

#[test]
fn the_tm_legs_run_the_c_demo_lambda_cannot_finish() {
    for src in C_LAMBDA_CAPPED_DEMOS {
        let reference = run_in(Language::C, src);
        let core = desugar(&parsed(Language::C, src, &reference));
        assert!(matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::HitCap), "λ finished {src}");
        assert_tm_legs_agree_in(Language::C, src);
    }
}

#[test]
fn three_way_c_faults_diverge_on_all_backends() {
    for src in C_FAULT_DEMOS {
        assert_three_way_diverges_in(Language::C, src);
    }
}

/// Each rxC example under `web/src/examples` runs to its value on every leg, and each is pinned to it.
#[test]
fn three_way_oracle_on_the_c_examples() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/examples");
    let want = [
        ("box-span", "7"),
        ("countdown", "{4, 3, 2, 1}"),
        ("fact", "24"),
        ("is-even", "true"),
        ("map-fold", "9"),
        ("parse-digits", "true"),
        ("shapes", "19"),
        ("signed", "-5"),
        ("sum-to", "15"),
    ];
    let mut seen = Vec::new();
    for path in std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()) {
        let ext = path.extension().map(|x| x.to_string_lossy().into_owned());
        if ext.as_deref().and_then(Language::from_extension) != Some(Language::C) {
            continue;
        }
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let src = std::fs::read_to_string(&path).unwrap();
        // `parse-digits.rxc` uses `int` ASCII digit codes (`'0'..'9'`, ZigZag 96..114), exceeding Unary TM's 0..63 cap.
        if stem == "parse-digits" {
            assert_letters_run_on_every_leg_but_unary_in(Language::C, &src);
        } else {
            assert_three_way_in(Language::C, &src);
        }
        let value = run_in(Language::C, &src).unwrap();
        let (prog, _) = Language::C.parse(&src, ParseFor::Run);
        let ty = result_type(&prog.unwrap()).unwrap();
        seen.push((stem, Language::C.value_text(&value, &ty, 100).unwrap()));
    }
    seen.sort();
    let want: Vec<(String, String)> = want.iter().map(|(s, v)| (s.to_string(), v.to_string())).collect();
    assert_eq!(seen, want);
}

#[test]
fn c_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("C_DEMOS", C_DEMOS.len()),
        ("C_LAMBDA_CAPPED_DEMOS", C_LAMBDA_CAPPED_DEMOS.len()),
        ("C_FAULT_DEMOS", C_FAULT_DEMOS.len()),
        ("C_DISCARDED_STEP_FAULT_DEMOS", C_DISCARDED_STEP_FAULT_DEMOS.len()),
        ("C_FOR_INITIALIZER_FAULT_DEMOS", C_FOR_INITIALIZER_FAULT_DEMOS.len()),
        ("C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS", C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS.len()),
    ]);
}

#[test]
fn the_c_struct_demos_run_to_their_values() {
    let want = ["28", "{.x = 3, .y = 8}", "39", "4"];
    assert_eq!(C_STRUCT_DEMOS.len(), want.len());
    for (src, want) in C_STRUCT_DEMOS.iter().zip(want) {
        let value = run_in(Language::C, src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        let (prog, _) = Language::C.parse(src, ParseFor::Run);
        let ty = result_type(&prog.unwrap()).unwrap();
        assert_eq!(Language::C.value_text(&value, &ty, 100).as_deref(), Some(want), "{src}");
    }
}

#[test]
fn three_way_oracle_on_the_c_struct_demos() {
    for (idx, src) in C_STRUCT_DEMOS.iter().enumerate() {
        // `enum light` uses signed `for (int c = RED; c <= OFF; c++)`, which triggers `STRICT_FOR_CLAUSE` on λ.
        if idx == 2 {
            let reference = run_in(Language::C, src);
            let core = desugar(&parsed(Language::C, src, &reference));
            assert!(matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::LowerError(_)), "{src}");
            assert_tm_legs_unary_overflow(src, reference, &core);
        } else {
            assert_three_way_in(Language::C, src);
        }
    }
}

#[test]
fn c_switch_exit_analysis_follows_literal_branches() {
    for branch in ["if (true) return 2;", "if (false) {} else return 2;"] {
        let src = format!("nat main() {{ switch (0) {{ case 0: {branch} case 1: return 1; default: return 0; }} }}");
        assert_eq!(run_in(Language::C, &src).ok(), Some(Value::Nat(2)), "{src}");
        assert_three_way_in(Language::C, &src);
    }
}

#[test]
fn c_switch_faults_on_its_scrutinee_on_every_leg_even_when_no_case_tests_it() {
    for section in ["", "default: return 19;", "case 1: return 1; default: return 19;"] {
        let src = format!("nat main() {{ switch (head({{}})) {{ {section} }} return 19; }}");
        let reference = run_in(Language::C, &src);
        assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message == "head of empty list"), "{src}");
        let core = desugar(&parsed(Language::C, &src, &reference));
        let rxm = lower_program(&core).unwrap();
        assert!(matches!(run_rxm(&rxm, RXM_CAPS), RxmRun::Fault(message) if message == "head of empty list"), "{src}");
        let caps = TmCaps { steps: 20_000, cells: 20_000 };
        assert!(matches!(run_tm_fitted(&core, &Unary::default(), caps).0, TmRun::HitCap), "{src}");
        assert!(matches!(run_tm_fitted(&core, &Binary::default(), caps).0, TmRun::HitCap), "{src}");
        assert!(matches!(symbolic_leg(&src, &core, caps), SymbolicRun::HitCap), "{src}");
        assert!(matches!(run_lambda(&core, 20_000), LambdaRun::HitCap), "λ skipped the scrutinee of {src}");
    }
}

#[test]
fn three_way_c_struct_faults_diverge_on_all_backends() {
    for src in C_STRUCT_FAULT_DEMOS {
        assert_three_way_diverges_in(Language::C, src);
    }
}

#[test]
fn c_struct_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("C_STRUCT_DEMOS", C_STRUCT_DEMOS.len()),
        ("C_STRUCT_FAULT_DEMOS", C_STRUCT_FAULT_DEMOS.len()),
    ]);
}

/// rxC's everyday pieces: a `do … while` that runs its body before the first test, whose
/// `continue` goes to the test, whose `break` skips a test that would fault, whose test calls, nested,
/// and left by `return`; `?:` chained, guarding a division and in a `for` initializer; characters and
/// strings, compared rather than returned (λ prints a number slowly); a `switch` over characters; and the
/// list library, which a program's own `length` and a local `sum` shadow. A `char` is an `int`, so a
/// printable character's code is past the 31 the unary machine holds;
/// `three_way_oracle_on_the_c_everyday_demos` names the rows it overflows on. Copied into
/// `redextape-native`'s oracles and kept equal by `c_everyday_demos_stay_synced_with_every_copy`.
const C_EVERYDAY_DEMOS: &[&str] = &[
    "nat main() { nat n = 5; do { n++; } while (n < 3); return n; }",
    "nat main() { nat n = 0; do { n++; if (n < 9) continue; n = 50; } while (false); return n; }",
    "nat main() { nat n = 1; do { if (n == 1) break; } while (head({}) == 0); return n; }",
    "bool small(nat n) { return n < 3; } nat main() { nat n = 0; do n++; while (small(n)); return n; }",
    "nat main() { nat s = 0; nat i = 0; do { nat j = 0; do { s++; j++; } while (j < 3); i++; } while (i < 3); \
     return s; }",
    "nat find(list<nat> xs, nat x) { nat i = 0; do { if (head(xs) == x) return i; xs = tail(xs); i++; } \
     while (!is_empty(xs)); return 9; } nat main() { return find({4, 5, 6}, 6); }",
    "nat main() { nat n = 5; return n < 3 ? 1 : n < 6 ? 2 : 3; }",
    "nat main() { nat d = 0; return d == 0 ? 9 : 1 / d; }",
    "nat main() { nat s = 0; for (nat i = 3 > 2 ? 3 : 2; i > 0; i--) s += i; return s; }",
    "bool main() { char c = '7'; return c - '0' == 7; }",
    "bool main() { return \"12\" \"3\" == {'1', 50, '3'}; }",
    "int kind(char c) { switch (c) { case '+': case '-': return 1; case '0': return 2; default: return 3; } } \
     int main() { return kind('-') * 10 + kind('9'); }",
    "int main() { return length({{1}, {}}); }",
    "list<int> main() { return append(reverse({1, 2}), {length({4, 5, 6}), sum({3, 4}), strlen(\"12\")}); }",
    "int length(list<int> xs) { return 7; } int main() { return strlen(\"12\") * 10 + length({1}); }",
    "nat main() { nat sum = 0; for (nat i = 0; i < 4; i++) sum += i; return sum; }",
];

/// rxC strings whose codes pass 63: unary reports `Overflow`, and every other leg runs them. Copied as
/// `C_EVERYDAY_DEMOS` is.
const C_LETTER_DEMOS: &[&str] = &["list<char> main() { return \"hi\"; }", "int main() { return strlen(\"abc\"); }"];

/// A library call in a `for` initializer, for its first name and for a later one, which λ refuses as it
/// refuses any call there; the reference and every TM leg run it. Copied as `C_EVERYDAY_DEMOS` is.
const C_LAMBDA_REFUSED_DEMOS: &[&str] = &[
    "int main() { int s = 0; for (int i = length({1, 2}); i > 0; i--) s += i; return s; }",
    "int main() { int s = 0; for (int i = 0, k = length({1, 2}); i < k; i++) s += k; return s; }",
];

/// A `do` test that divides by zero, and the `parse` of the `parse-digits` example given an empty
/// string: the reference faults, and λ and every TM leg run to their caps. Copied as
/// `C_EVERYDAY_DEMOS` is.
const C_EVERYDAY_FAULT_DEMOS: &[&str] = &[
    "nat main() { nat n = 0; do { n = 0; } while (1 / n > 0); return n; }",
    "int parse(list<char> s) { int n = 0; do { n = n * 10 + (head(s) - '0'); s = tail(s); } while (!is_empty(s)); \
     return n; } bool main() { return parse(\"\") == 42; }",
];

#[test]
fn the_c_everyday_demos_run_to_their_values() {
    let want = ["6", "1", "1", "3", "9", "2", "2", "9", "6", "true", "true", "13", "2", "{2, 1, 3, 7, 2}", "27", "6"];
    assert_eq!(C_EVERYDAY_DEMOS.len(), want.len());
    let lists =
        [(C_EVERYDAY_DEMOS, &want[..]), (C_LETTER_DEMOS, &["{104, 105}", "3"]), (C_LAMBDA_REFUSED_DEMOS, &["3", "4"])];
    for (demos, want) in lists {
        for (src, want) in demos.iter().zip(want) {
            let value = run_in(Language::C, src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
            let (prog, _) = Language::C.parse(src, ParseFor::Run);
            let ty = result_type(&prog.unwrap()).unwrap();
            assert_eq!(Language::C.value_text(&value, &ty, 100).as_deref(), Some(*want), "{src}");
        }
    }
}

#[test]
fn three_way_oracle_on_the_c_everyday_demos() {
    for (i, src) in C_EVERYDAY_DEMOS.iter().enumerate() {
        if matches!(i, 9 | 10 | 11 | 13 | 14) {
            assert_three_way_unary_overflow_in(Language::C, src);
        } else {
            assert_three_way_in(Language::C, src);
        }
    }
}

#[test]
fn c_letters_run_on_every_leg_but_unary() {
    for src in C_LETTER_DEMOS {
        assert_letters_run_on_every_leg_but_unary_in(Language::C, src);
    }
}

#[test]
fn lambda_refuses_a_c_library_call_in_a_for_initializer_while_the_tm_agrees() {
    for src in C_LAMBDA_REFUSED_DEMOS {
        assert_tm_only_in(Language::C, src);
    }
}

#[test]
fn three_way_c_everyday_faults_diverge_on_all_backends() {
    let messages = ["division by zero", "head of empty list"];
    assert_eq!(C_EVERYDAY_FAULT_DEMOS.len(), messages.len());
    for (src, message) in C_EVERYDAY_FAULT_DEMOS.iter().zip(messages) {
        let reference = run_in(Language::C, src);
        assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message == message), "{src}: {reference:?}");
        assert_three_way_diverges_in(Language::C, src);
    }
}

#[test]
fn c_everyday_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("C_EVERYDAY_DEMOS", C_EVERYDAY_DEMOS.len()),
        ("C_LETTER_DEMOS", C_LETTER_DEMOS.len()),
        ("C_LAMBDA_REFUSED_DEMOS", C_LAMBDA_REFUSED_DEMOS.len()),
        ("C_EVERYDAY_FAULT_DEMOS", C_EVERYDAY_FAULT_DEMOS.len()),
    ]);
}

/// rxC's typedefs, declarations of several names and the list library's newer functions: a chain of
/// typedefs over `nat` and a list, `typedef list<char> string`, an untagged struct's typedef given by a
/// designated initializer, a compound literal and a list, a tagged struct's typedef beside its tag, one
/// named as its tag, untagged and tagged `enum` typedefs, declarators that read the ones before them,
/// two `for` variables, the second read from the first, in a loop that turns and in one that leaves on its
/// first turn, and `min`, `max`, `take`, `skip`, `nth` and `strcat`, which a local `min` shadows. The test
/// names the rows that pass the 31 unary holds for an `int`, as a printable character's code does. The native
/// oracles copy this list, kept equal by `c_typedef_stdlib_demos_stay_synced_with_every_copy`.
const C_TYPEDEF_STDLIB_DEMOS: &[&str] = &[
    "typedef int u64; typedef list<u64> nums; u64 main() { nums xs = {1, 2, 3}; return sum(xs); }",
    "typedef list<char> string; int main() { string s = \"12\"; return strlen(s); }",
    "typedef struct { nat x, y; } pt; nat main() { pt a = {.x = 2, .y = 3}, b = (pt){.x = 4, .y = 5}; \
     list<pt> ps = {a, b}; return nth(ps, 1).x + a.y; }",
    "typedef struct s { nat v; } s_t; nat main() { struct s a = {.v = 3}; s_t b = a; return b.v; }",
    "typedef struct pt { nat x; nat y; } pt; nat main() { pt p = {.x = 1, .y = 2}; struct pt q = p; \
     return q.x + q.y; }",
    "typedef enum { A = 1, B = 4 } kind_t; int main() { kind_t k = B; \
     switch (k) { case A: return 10; case B: return 20; default: return 0; } }",
    "typedef enum kind { A, B = 5 } kind; int main() { kind k = B; enum kind j = A; return k + j; }",
    "nat main() { nat a = 1, b = a + 2, c = b * 3; a += 10; return a + b + c; }",
    "nat main() { nat out = 0; for (nat i = 1, s = i + 1; i < 4; i++) { s += i; out = s; } return out; }",
    "nat main() { for (nat a = 3, b = a + 1; ; ) { return a * 10 + b; } }",
    "int main() { return min(7, 3) * 10 + max(7, 3); }",
    "list<nat> main() { return take({4, 5, 6}, 2); }",
    "list<nat> main() { return take({4, 5}, 9); }",
    "list<nat> main() { return take({4, 5}, 0); }",
    "list<nat> main() { return skip({4, 5, 6}, 2); }",
    "list<nat> main() { return skip({4, 5}, 9); }",
    "nat main() { return nth({5, 6, 7}, 1); }",
    "bool main() { return strcat(\"12\", \"3\") == \"123\"; }",
    "int main() { int min = 9; return min + max(1, 2); }",
];

/// `strcat` of strings whose codes pass 63: unary reports `Overflow`, and every other leg runs it.
/// Copied as `C_TYPEDEF_STDLIB_DEMOS` is.
const C_TYPEDEF_STDLIB_LETTER_DEMOS: &[&str] = &["list<char> main() { return strcat(\"hi\", \"!\"); }"];

/// `nth` past a list's end: the reference faults, and λ and every TM leg run to their caps. Copied as
/// `C_TYPEDEF_STDLIB_DEMOS` is.
const C_TYPEDEF_STDLIB_FAULT_DEMOS: &[&str] = &["nat main() { return nth({1, 2}, 5); }"];

#[test]
fn the_c_typedef_stdlib_demos_run_to_their_values() {
    let want = [
        "6", "2", "7", "3", "3", "20", "5", "23", "8", "34", "37", "{4, 5}", "{4, 5}", "{}", "{6}", "{}", "6", "true",
        "11",
    ];
    assert_eq!(C_TYPEDEF_STDLIB_DEMOS.len(), want.len());
    let lists = [(C_TYPEDEF_STDLIB_DEMOS, &want[..]), (C_TYPEDEF_STDLIB_LETTER_DEMOS, &["{104, 105, 33}"])];
    for (demos, want) in lists {
        for (src, want) in demos.iter().zip(want) {
            let value = run_in(Language::C, src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
            let (prog, _) = Language::C.parse(src, ParseFor::Run);
            let ty = result_type(&prog.unwrap()).unwrap();
            assert_eq!(Language::C.value_text(&value, &ty, 100).as_deref(), Some(*want), "{src}");
        }
    }
}

#[test]
fn three_way_oracle_on_the_c_typedef_stdlib_demos() {
    for (i, src) in C_TYPEDEF_STDLIB_DEMOS.iter().enumerate() {
        if matches!(i, 1 | 10 | 17) {
            assert_three_way_unary_overflow_in(Language::C, src);
        } else {
            assert_three_way_in(Language::C, src);
        }
    }
}

#[test]
fn c_typedef_stdlib_letters_run_on_every_leg_but_unary() {
    for src in C_TYPEDEF_STDLIB_LETTER_DEMOS {
        assert_letters_run_on_every_leg_but_unary_in(Language::C, src);
    }
}

#[test]
fn three_way_c_typedef_stdlib_faults_diverge_on_all_backends() {
    for src in C_TYPEDEF_STDLIB_FAULT_DEMOS {
        let reference = run_in(Language::C, src);
        assert!(
            matches!(&reference, Err(RunError::Runtime(e)) if e.message == "head of empty list"),
            "{src}: {reference:?}"
        );
        assert_three_way_diverges_in(Language::C, src);
    }
}

#[test]
fn c_typedef_stdlib_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("C_TYPEDEF_STDLIB_DEMOS", C_TYPEDEF_STDLIB_DEMOS.len()),
        ("C_TYPEDEF_STDLIB_LETTER_DEMOS", C_TYPEDEF_STDLIB_LETTER_DEMOS.len()),
        ("C_TYPEDEF_STDLIB_FAULT_DEMOS", C_TYPEDEF_STDLIB_FAULT_DEMOS.len()),
    ]);
}

/// rxML programs that reach one value on every leg: a `let rec` head whose body is a call to
/// another, a `when` guard over cons patterns, `&&`, `||`, `not` and `<>`, annotated parameters and a
/// written `fun`, an `and` group inside a `let ... in`, and a program that binds `cons` itself, which
/// `::` must not reach. `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list
/// and `ML_EXAMPLES`; see `ml_demos_stay_synced_with_every_copy`.
const ML_DEMOS: &[&str] = &[
    "let rec id x = x let rec pick b = if id b then id 1 else id 2 let main = pick true",
    "let rec dd xs = match xs with x :: y :: r when x = y -> dd (y :: r) | x :: r -> x :: dd r | [] -> [] \
     let main = dd [1; 1; 2; 3; 3]",
    "let rec small xs = match xs with [] -> true | x :: r -> x < 10 && small r \
     let main = small [1; 2] && not (small [1; 20]) || 1 <> 1",
    "let twice (f : nat -> nat) (x : nat) : nat = f (f x) let main = twice (fun n -> n * 2) 3",
    "let main = let rec ev n = if n = 0 then true else od (n - 1) and od n = if n = 0 then false else ev (n - 1) \
     in od 7",
    "let cons a b = b let main = [[1; 2]; 3 :: []] (* nested *)",
];

/// The `.rxml` examples in `web/src/examples` that run to a value on every leg, by stem.
const ML_EXAMPLES: &[&str] = &[
    "fact",
    "sum-to",
    "countdown",
    "is-even",
    "shapes",
    "run-lengths",
    "count-passing",
    "rect-move",
    "first-big",
    "signed",
];

/// The `.rxml` examples whose fitted TMs stop at `TM_DEFAULT_CAPS` while every other leg answers.
const ML_TM_CAPPED: &[&str] = &["map-fold"];

/// These programs exercise both construction and matching, including guarded patterns in lists
/// and recursive trees. The native and LLVM oracles run the same programs in both currying modes;
/// see `ml_variant_demos_stay_synced_with_every_copy`.
const ML_VARIANT_DEMOS: &[&str] = &[
    "type shape = Square of nat | Rect of nat * nat let main = [Square 3; Rect (2, 5)]",
    "type 'a option = None | Some of 'a let get d o = match o with None -> d | Some x -> x \
     let main = get 0 (Some 3) + get 4 None",
    "type 'a option = None | Some of 'a let rec somes xs = match xs with [] -> [] \
     | Some x :: r when x > 1 -> x :: somes r | _ :: r -> somes r let main = somes [Some 1; None; Some 3]",
    "type tree = Leaf | Node of tree * nat * tree let rec sum t = match t with Leaf -> 0 \
     | Node (l, v, r) -> sum l + v + sum r let main = sum (Node (Node (Leaf, 1, Leaf), 2, Node (Leaf, 3, Leaf)))",
    "type 'a option = None | Some of 'a let f o = match o with Some (Some x) -> x | Some None -> 1 | None -> 0 \
     let main = f (Some (Some 5)) + f (Some None) + f None",
    "type tree = Leaf | Node of tree * nat * tree type 'a option = None | Some of 'a \
     let main = [Some (Node (Leaf, 1, Leaf)); Some Leaf; None]",
];

/// The text of `web/src/examples/{stem}.rxml`.
fn ml_example(stem: &str) -> String {
    let path = format!("{}/../../web/src/examples/{stem}.rxml", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

/// The reference, λ and the decoded rxm listing agree on `src`'s value, and both char TMs stop at
/// `TM_DEFAULT_CAPS`. A program that later fits the caps fails here, so its stem moves to the
/// uncapped list rather than staying exempt. The symbolic machine finishes within them with the value.
fn assert_tm_capped_in(language: Language, src: &str) {
    assert_tm_capped_with(language, Options::default(), src);
}

/// `assert_tm_capped_in` with `src` parsed under `options`.
fn assert_tm_capped_with(language: Language, options: Options, src: &str) {
    let reference = run_with(language, options, src);
    let prog = parsed_with(language, options, src, &reference);
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
    let core = desugar(&prog);
    assert_mints_no_bindable_name(language, src, &core);
    let want = reference.unwrap_or_else(|e| panic!("the reference refused {src}: {e:?}")).observable();
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("λ gave no value: {src}") };
    assert_eq!(decode_lambda_ty_opaque(&nf, &ty), Some(want.clone()), "reference vs λ disagree for: {src}");
    assert_rxm_listing_gives(&core, &ty, want.clone(), src);
    for enc in [&Unary::default() as &dyn Encoding, &Binary::default()] {
        let run = run_tm_fitted(&core, enc, TM_DEFAULT_CAPS).0;
        assert!(matches!(run, TmRun::HitCap), "{src}: expected the fitted TM to stop at its caps, got {run:?}");
    }
    let symbolic = symbolic_leg(src, &core, TM_DEFAULT_CAPS);
    let SymbolicRun::Ran { outcome, .. } = symbolic else {
        panic!("the symbolic TM did not finish {src}: {symbolic:?}")
    };
    assert_eq!(decode_rxm_ty_opaque(&outcome, &ty), Some(want), "symbolic-TM's type decode for: {src}");
}

/// The rxm listing `core` lowers to, printed with its header, read back and run, halts with `want`.
fn assert_rxm_listing_gives(core: &Core, ty: &redextape_core::ty::Ty, want: Value, src: &str) {
    let header = RxmHeader::for_type(ty).unwrap_or_else(|| panic!("{src} gets an rxm header"));
    let doc = parse_rxm_full(&print_rxm_with(&lower_program(core).unwrap(), &header));
    let (Some(listing), Some(header)) = (doc.program, doc.header) else { panic!("{src}: {:?}", doc.diagnostics) };
    let mut cursor = RxmCursor::new(&listing, RXM_CAPS);
    for _ in cursor.by_ref() {}
    assert_eq!(cursor.status(), Some(&RxmStatus::Halted), "{src}");
    let got =
        decode_rxm_ty_file_reason(cursor.rr(), cursor.rr_tag(), cursor.heap(), cursor.heap_tags(), &header.result);
    assert_eq!(got, Ok(want), "reference vs rxm disagree for: {src}");
}

#[test]
fn ml_demos_agree_on_every_leg() {
    for src in ML_DEMOS {
        assert_three_way_in(Language::Ml, src);
    }
}

#[test]
fn ml_examples_agree_on_every_leg() {
    for stem in ML_EXAMPLES {
        let src = ml_example(stem);
        assert_three_way_with(Language::Ml, Options::default(), &src);
    }
}

#[test]
fn ml_examples_past_the_tm_caps_agree_on_every_other_leg() {
    for stem in ML_TM_CAPPED {
        assert_tm_capped_in(Language::Ml, &ml_example(stem));
    }
}

/// Each `.rxml` example is in exactly one list, so a new one cannot go unchecked.
#[test]
fn every_ml_example_is_in_one_list() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/examples");
    let mut stems: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "rxml"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    stems.sort();
    let mut listed: Vec<String> = ML_EXAMPLES.iter().chain(ML_TM_CAPPED).map(|s| (*s).to_string()).collect();
    listed.sort();
    assert_eq!(stems, listed);
}

/// The native oracles copy `ML_DEMOS`, `ML_EXAMPLES` and `ML_TM_CAPPED` as they copy `MUTABLE_DEMOS`.
#[test]
fn ml_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("ML_DEMOS", ML_DEMOS.len()),
        ("ML_EXAMPLES", ML_EXAMPLES.len()),
        ("ML_TM_CAPPED", ML_TM_CAPPED.len()),
    ]);
}

/// rxML programs whose shape depends on the currying mode: a partial application of a `let rec`
/// head whose argument is bound first, a function returning one of two functions and called with both
/// arguments at once, a parameter that shadows a top-level name and is called with fewer arguments than
/// that name owes, a written `fun` of two parameters, a partial application of a partial application,
/// a received function given all its arguments, and an eager partial argument using an equality
/// helper. See `ml_currying_demos_stay_synced_with_every_copy` for the matching native lists.
const ML_CURRYING_DEMOS: &[&str] = &[
    "let rec add3 a b c = a + b + c let main = let f = add3 (1 + 1) in f 3 4",
    "let pick b = if b then (fun x -> x + 1) else (fun x -> x * 2) let main = pick false 5",
    "let add a b = a + b let ap add x = add x let main = ap (fun y -> y * 3) 4 + add 1 2",
    "let mul = fun a b -> a * b let main = mul 6 7",
    "let add3 a b c = a + b + c let main = let g = add3 1 in let h = g 2 in h 3",
    "let ap2 (f : nat -> nat -> nat) x y = f x y let add a b = a + b let main = ap2 add 1 2",
    "let f eq b c = if b then eq + c else c\nlet main = let g = f (1 + 1) ([1] = [1]) in g 3",
];

/// Both modes, as `Options`.
fn both_modes() -> [Options; 2] {
    Currying::ALL.map(|currying| Options { currying })
}

/// The options a program in `language` is checked under: both modes for rxML, the only language they change.
fn modes_of(language: Language) -> Vec<Options> {
    if language == Language::Ml { both_modes().to_vec() } else { vec![Options::default()] }
}

/// `src`'s observable reference value under `options`.
fn reference_value(options: Options, src: &str) -> Value {
    run_with(Language::Ml, options, src)
        .unwrap_or_else(|e| panic!("the reference refused {src} ({options:?}): {e:?}"))
        .observable()
}

/// Every leg agrees in each mode, and the two modes give the same value.
fn assert_both_modes_agree(src: &str) {
    for options in both_modes() {
        assert_three_way_with(Language::Ml, options, src);
    }
    let [curried, all] = both_modes().map(|options| reference_value(options, src));
    assert_eq!(curried, all, "the two modes disagree on {src}");
}

#[test]
fn ml_currying_demos_agree_on_every_leg_in_both_modes() {
    for (i, src) in ML_CURRYING_DEMOS.iter().enumerate() {
        for options in both_modes() {
            if i == 3 {
                assert_three_way_with_unary_stop(Language::Ml, options, src, false);
            } else {
                assert_three_way_with(Language::Ml, options, src);
            }
        }
    }
}

#[test]
fn partial_application_keeps_the_list_equality_helper_in_scope() {
    let src = "let f eq b c = if b then eq + c else c\nlet main = let g = f (1 + 1) ([1] = [1]) in g 3";
    for options in both_modes() {
        assert_eq!(reference_value(options, src), Value::Int(5));
    }
}

#[test]
fn ml_demos_and_examples_agree_on_every_leg_in_both_modes() {
    for src in ML_DEMOS {
        for options in both_modes() {
            assert_three_way_with(Language::Ml, options, src);
        }
    }
    for stem in ML_EXAMPLES {
        let src = ml_example(stem);
        for options in both_modes() {
            assert_three_way_with(Language::Ml, options, &src);
        }
    }
}

/// Curried, map-fold stays in `ML_TM_CAPPED`; all at once, every TM leg and the decoded rxm listing
/// give the reference's `9` too.
#[test]
fn map_fold_all_at_once_agrees_on_every_leg_with_the_curried_value() {
    let src = ml_example("map-fold");
    let all = Options { currying: Currying::AllAtOnce };
    assert_three_way_with(Language::Ml, all, &src);
    let prog = parsed_with(Language::Ml, all, &src, &run_with(Language::Ml, all, &src));
    let ty = result_type(&prog).unwrap();
    assert_rxm_listing_gives(&desugar(&prog), &ty, reference_value(all, &src), &src);
    assert_eq!(reference_value(all, &src), Value::Int(9));
    assert_eq!(reference_value(Options::default(), &src), Value::Int(9));
}

/// The native oracles copy `ML_CURRYING_DEMOS`.
#[test]
fn ml_currying_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[("ML_CURRYING_DEMOS", ML_CURRYING_DEMOS.len())]);
}

#[test]
fn ml_variant_demos_agree_on_every_leg_in_both_modes() {
    for src in ML_VARIANT_DEMOS {
        assert_both_modes_agree(src);
    }
}

/// In all-at-once mode the constructor takes its fields together, but the function inside
/// its payload still needs the missing argument supplied by a closure.
#[test]
fn a_constructor_field_can_hold_a_partial_application() {
    let src = "type box = Box of (nat -> nat)\nlet add x y = x + y\n\
               let main = match Box (add 1) with Box f -> f 2";
    for options in both_modes() {
        assert_eq!(reference_value(options, src), Value::Nat(3));
        assert_three_way_with(Language::Ml, options, src);
    }
}

/// Each variant demo's value and type, as the rxML front-end spells them, in both modes.
#[test]
fn ml_variant_demos_print_their_values_in_ml_spelling() {
    let want = [
        ("[Square 3; Rect (2, 5)]", "shape list"),
        ("7", "int"),
        ("[3]", "int list"),
        ("6", "nat"),
        ("6", "int"),
        ("[Some (Node (Leaf, 1, Leaf)); Some Leaf; None]", "tree option list"),
    ];
    assert_eq!(want.len(), ML_VARIANT_DEMOS.len());
    for (src, (value, ty)) in ML_VARIANT_DEMOS.iter().zip(want) {
        for options in both_modes() {
            let got = reference_value(options, src);
            let prog = parsed_with(Language::Ml, options, src, &run_with(Language::Ml, options, src));
            let t = result_type(&prog).unwrap();
            assert_eq!(Language::Ml.value_text(&got, &t, 100).as_deref(), Some(value), "{src} ({options:?})");
            assert_eq!(Language::Ml.type_text(&t), ty, "{src} ({options:?})");
        }
    }
}

/// `shapes.rxml` gives 19 in both modes, and every TM leg finishes within the default caps.
#[test]
fn shapes_gives_nineteen_in_both_modes() {
    let src = ml_example("shapes");
    for options in both_modes() {
        assert_three_way_with(Language::Ml, options, &src);
        assert_eq!(reference_value(options, &src), Value::Int(19), "{options:?}");
    }
}

/// The native oracles copy `ML_VARIANT_DEMOS`.
#[test]
fn ml_variant_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[("ML_VARIANT_DEMOS", ML_VARIANT_DEMOS.len())]);
}

/// rxML's tuples, strings, characters, `^`, `/`, `mod` and `function`: a `fun` of a pair whose later
/// parameter hides a name the pair binds, a tuple `let` of partial applications, a tuple `let` that
/// hides a top-level function, `fst` and `snd` called and passed as values, a user `fst` after the
/// built-in one, one tuple field beside two fields, a recursive `function` and a `function` of tuples,
/// division and remainder beside `*` and `-`, orderings and equality on strings, characters and
/// tuples, and string patterns. `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy
/// this list and the two below; see `ml_everyday_demos_stay_synced_with_every_copy`.
const ML_EVERYDAY_DEMOS: &[&str] = &[
    "let main = (fun (a, b) a -> a + b) (1, 2) 5",
    "let rec add a b = a + b let main = let (f, g) = (add 1, add 2) in f 10 + g 20",
    "let rec f a b = a + b let main = let (f, _) = ((fun x -> x), 1) in f 3",
    "let inc x = x + 1 let main = (fst (1, true), snd (1, true), fst (inc, 0) 3)",
    "let rec map f = function [] -> [] | x :: r -> f x :: map f r \
     let main = (map fst [(1, true)], map snd [(1, true)])",
    "let a = fst (1, 2) let rec fst x = x + 10 let main = fst a",
    "type t = P of (nat * nat) | Q of nat * nat let f t = match t with P (a, b) -> a + b | Q (a, b) -> a * b \
     let main = (P (1, 2), f (P (1, 2)), f (Q (3, 4)))",
    "let rec len = function [] -> 0 | _ :: r -> 1 + len r \
     let main = len [4; 5; 6] + (function (0, _) | (_, 0) -> 0 | (a, b) -> a * b) (3, 4)",
    "let main = (17 / 5, 17 mod 5, 2 * 7 / 4 mod 3, 10 - 7 mod 4)",
    "let main = [\"12\" < \"2\"; '1' < '2'; \"1\" ^ \"2\" = \"12\"; (1, '2') = (1, '2')]",
    "let f s = match s with \"0\" -> 0 | \"12\" -> 1 | _ -> 2 let main = (f \"12\", f \"1\", '3')",
    "type 'a option = None | Some of 'a let main = (1, Some 2) = (1, None)",
];

/// A join whose code points the unary leg's fitted field cannot hold: it overflows there, and every
/// other leg gives `"abc"`. Copied with `ML_EVERYDAY_DEMOS`.
const ML_EVERYDAY_UNARY_STOPS: &[&str] = &["let main = \"ab\" ^ \"c\""];

/// A zero divisor and a zero modulus: the reference faults, λ reaches no normal form and every TM leg
/// spins, as `FAULT_DEMOS` do. Copied with `ML_EVERYDAY_DEMOS`.
const ML_EVERYDAY_FAULT_DEMOS: &[&str] = &["let main = 1 / 0", "let main = let (a, b) = (1, 0) in a mod b"];

#[test]
fn ml_everyday_demos_agree_on_every_leg_in_both_modes() {
    for (i, src) in ML_EVERYDAY_DEMOS.iter().enumerate() {
        for options in both_modes() {
            if i == 1 {
                assert_three_way_with_unary_stop(Language::Ml, options, src, false);
            } else {
                assert_three_way_with(Language::Ml, options, src);
            }
        }
    }
}

#[test]
fn ml_everyday_joins_overflow_only_the_unary_leg_in_both_modes() {
    for src in ML_EVERYDAY_UNARY_STOPS {
        for options in both_modes() {
            assert_unary_stops_with(Language::Ml, options, src, |t| matches!(t, TmRun::Overflow), "Overflow");
        }
    }
}

#[test]
fn ml_everyday_faults_diverge_on_every_leg_in_both_modes() {
    for src in ML_EVERYDAY_FAULT_DEMOS {
        for options in both_modes() {
            assert_three_way_diverges_with(Language::Ml, options, src);
        }
    }
}

/// Each everyday demo's value and type as rxML spells them, in both modes, and each fault's message.
#[test]
fn ml_everyday_demos_print_their_values_in_ml_spelling() {
    let want = [
        ("7", "int"),
        ("33", "int"),
        ("3", "int"),
        ("(1, true, 4)", "int * bool * int"),
        ("([1], [true])", "int list * bool list"),
        ("11", "int"),
        ("(P (1, 2), 3, 12)", "t * nat * nat"),
        ("15", "int"),
        ("(3, 2, 0, 7)", "int * int * int * int"),
        ("[true; true; true; true]", "bool list"),
        ("(1, 2, '3')", "int * int * char"),
        ("false", "bool"),
    ];
    assert_eq!(want.len(), ML_EVERYDAY_DEMOS.len());
    let stops = ML_EVERYDAY_DEMOS.iter().zip(want).chain(ML_EVERYDAY_UNARY_STOPS.iter().zip([("\"abc\"", "string")]));
    for (src, (value, ty)) in stops {
        for options in both_modes() {
            let got = reference_value(options, src);
            let prog = parsed_with(Language::Ml, options, src, &run_with(Language::Ml, options, src));
            let t = result_type(&prog).unwrap();
            assert_eq!(Language::Ml.value_text(&got, &t, 100).as_deref(), Some(value), "{src} ({options:?})");
            assert_eq!(Language::Ml.type_text(&t), ty, "{src} ({options:?})");
        }
    }
    for (src, message) in ML_EVERYDAY_FAULT_DEMOS.iter().zip(["division by zero", "remainder by zero"]) {
        for options in both_modes() {
            let Err(RunError::Runtime(fault)) = run_with(Language::Ml, options, src) else { panic!("{src} ran") };
            assert!(format!("{fault:?}").contains(message), "{src} ({options:?}): {fault:?}");
        }
    }
}

/// The native oracles copy the three everyday lists.
#[test]
fn ml_everyday_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("ML_EVERYDAY_DEMOS", ML_EVERYDAY_DEMOS.len()),
        ("ML_EVERYDAY_UNARY_STOPS", ML_EVERYDAY_UNARY_STOPS.len()),
        ("ML_EVERYDAY_FAULT_DEMOS", ML_EVERYDAY_FAULT_DEMOS.len()),
    ]);
}

/// rxML records: a literal written out of order and its reads, shorthand fields, a `with` update inside a
/// function, a polymorphic record read without an annotation, a nested record holding a partial
/// application (all-at-once arity), a field read inside `List.map`'s lambda, a record in a recursive
/// `and` group, structural equality, a record whose fields hold a tuple and a list, and a field read from
/// a literal holding a partial application.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list and the one below; see
/// `ml_record_demos_stay_synced_with_every_copy`.
const ML_RECORD_DEMOS: &[&str] = &[
    "type point = { x : nat; y : nat } let main = let p = { y = 2; x = 1 } in (p.x, p.y, p)",
    "type point = { x : nat; y : nat } let main = let x = 3 in let y = 4 in { x; y }",
    "type point = { x : nat; y : nat } let move p dx = { p with x = p.x + dx } let main = move { x = 1; y = 2 } 5",
    "type 'a box = { value : 'a } let unbox b = b.value let main = (unbox { value = 7 }, unbox { value = [1; 2] })",
    "type inner = { a : int } type outer = { inner : inner; f : int -> int } let rec add x y = x + y \
     let main = let o = { inner = { a = 4 }; f = add 3 } in o.f o.inner.a",
    "type point = { x : nat; y : nat } let main = List.map (fun p -> p.x) [{ x = 1; y = 2 }; { x = 3; y = 4 }]",
    "type node = { v : nat; next : link } and link = End | Next of node \
     let rec sum = function End -> 0 | Next n -> n.v + sum n.next \
     let main = sum (Next { v = 3; next = Next { v = 4; next = End } })",
    "type point = { x : nat; y : nat } let p = { x = 1; y = 2 } \
     let main = [p = { y = 2; x = 1 }; p <> { x = 1; y = 3 }; { p with y = 2 } = p]",
    "type pair_box = { pair : nat * bool; items : nat list } let main = { pair = (1, true); items = [2; 3] }",
    "type ops = { f : nat -> nat } let add x y = x + y let main = ({ f = add 1 }).f 2",
];

/// An update whose base faults on `head` and whose written field divides by zero: rxML runs the base
/// first, so the reference's fault is `head`'s. λ and every TM leg diverge, as `FAULT_DEMOS` do. Copied
/// with `ML_RECORD_DEMOS`.
const ML_RECORD_FAULT_DEMOS: &[&str] = &["type point = { x : nat; y : nat } let main = { head [] with x = 1 / 0 }"];

#[test]
fn ml_record_demos_agree_on_every_leg_in_both_modes() {
    for src in ML_RECORD_DEMOS {
        assert_both_modes_agree(src);
    }
}

#[test]
fn ml_record_faults_diverge_on_every_leg_in_both_modes() {
    for src in ML_RECORD_FAULT_DEMOS {
        for options in both_modes() {
            assert_three_way_diverges_with(Language::Ml, options, src);
        }
    }
}

/// Each record demo's value and type as rxML spells them, in both modes, and the fault's message,
/// which names `head` because the base runs before the written fields.
#[test]
fn ml_record_demos_print_their_values_in_ml_spelling() {
    let want = [
        ("(1, 2, { x = 1; y = 2 })", "nat * nat * point"),
        ("{ x = 3; y = 4 }", "point"),
        ("{ x = 6; y = 2 }", "point"),
        ("(7, [1; 2])", "int * int list"),
        ("7", "int"),
        ("[1; 3]", "nat list"),
        ("7", "nat"),
        ("[true; true; true]", "bool list"),
        ("{ pair = (1, true); items = [2; 3] }", "pair_box"),
        ("3", "nat"),
    ];
    assert_eq!(want.len(), ML_RECORD_DEMOS.len());
    for (src, (value, ty)) in ML_RECORD_DEMOS.iter().zip(want) {
        for options in both_modes() {
            let got = reference_value(options, src);
            let prog = parsed_with(Language::Ml, options, src, &run_with(Language::Ml, options, src));
            let t = result_type(&prog).unwrap();
            assert_eq!(Language::Ml.value_text(&got, &t, 100).as_deref(), Some(value), "{src} ({options:?})");
            assert_eq!(Language::Ml.type_text(&t), ty, "{src} ({options:?})");
        }
    }
    for src in ML_RECORD_FAULT_DEMOS {
        for options in both_modes() {
            let Err(RunError::Runtime(fault)) = run_with(Language::Ml, options, src) else { panic!("{src} ran") };
            let text = format!("{fault:?}");
            assert!(text.contains("head") && !text.contains("division"), "{src} ({options:?}): {fault:?}");
        }
    }
}

/// The native oracles copy both record lists.
#[test]
fn ml_record_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("ML_RECORD_DEMOS", ML_RECORD_DEMOS.len()),
        ("ML_RECORD_FAULT_DEMOS", ML_RECORD_FAULT_DEMOS.len()),
    ]);
}

/// `String` joins and orderings and the `len`, `to_string` and `parse_nat` methods, every code point below
/// 64 so the unary leg holds it: joins, the empty join, orderings (a proper prefix is smaller, and a `Char`
/// ordering stays numeric), a join in `fold`, `len` mapped and on both receivers, a user `len` that wins,
/// one-digit conversions both ways, leading zeroes, a round trip, compound joins on a variable and a field,
/// and a join and ordering under a user `cons` and `head`. `redextape-native/tests/native_oracle.rs`
/// and `llvm_oracle.rs` copy this list and the four below; see
/// `string_op_demos_stay_synced_with_every_copy`.
const STRING_OP_DEMOS: &[&str] = &[
    "\"12\" + \"3\"",
    "\"\" + \"\"",
    "\"12\" < \"2\"",
    "\"1\" < \"12\"",
    "\"2\" <= \"2\"",
    "\"3\" > \"21\"",
    "'9' >= '0'",
    "\"21\" >= \"3\"",
    "[\"1\", \"2\", \"3\"].fold(\"\", |acc, s| acc + s)",
    "[\"12\", \"3\"].map(|s| s.len())",
    "([1].len(), \"123\".len())",
    "fn len(s) { 7 } \"12\".len()",
    "0.to_string()",
    "7.to_string()",
    "\"7\".parse_nat()",
    "\"007\".parse_nat()",
    "(3.to_string() + \"0\").parse_nat() + 1",
    "let mut s = \"\"; for c in [\"1\", \"2\", \"3\"] { s += c; } s",
    "struct Box { text: String } let mut b = Box { text: \"1\" }; b.text += \"2\"; b.text",
    "fn cons(a, b) { b } fn head(x) { x } \"1\" + \"2\" < \"13\"",
];

/// Longer conversions, kept out of the routine λ tests for runtime; see the string-ops roadmap entry
/// for the separate λ measurements.
const STRING_OP_STRICT_DEMOS: &[&str] = &["42.to_string()", "(3.to_string() + \"0\").parse_nat().to_string()"];

/// The operand-order demo, `13` because each block runs once, left first (`14` if swapped), and its `Nat`
/// twin. λ refuses both for mutating `n` inside a nested block.
const STRING_OP_LAMBDA_REFUSED_DEMOS: &[&str] = &[
    "let mut n = 1; let b = { n = n * 2; \"1\" } > { n = n + 1; \"2\" }; if b { n } else { n + 10 }",
    "let mut n = 1; let b = { n = n * 2; 1 } > { n = n + 1; 2 }; if b { n } else { n + 10 }",
];

/// `parse_nat` faults: a character just past `'9'`, a sign, and the empty string. The reference's text,
/// λ's divergence and every TM leg's fault spin.
const STRING_OP_FAULT_DEMOS: &[&str] = &["\"4:\".parse_nat()", "\"-1\".parse_nat()", "\"\".parse_nat()"];

/// `u64::MAX` and one past it, which saturates on the reference and rxm. At default caps the unary TM
/// overflows and the binary TM hits the step cap.
const STRING_OP_WIDE_DEMOS: &[&str] = &["\"18446744073709551615\".parse_nat()", "\"18446744073709551616\".parse_nat()"];

/// `parse_int` faults: a sign it does not read, a bare `-`, the empty string and a character just past `'9'`.
const PARSE_INT_FAULT_DEMOS: &[&str] =
    &["\"+5\".parse_int()", "\"-\".parse_int()", "\"\".parse_int()", "\"1:\".parse_int()"];

#[test]
fn three_way_oracle_on_string_operators_and_methods() {
    for src in STRING_OP_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn string_op_demos_read_back_from_their_files() {
    read_back_from_files(STRING_OP_DEMOS);
}

#[test]
fn strict_legs_agree_on_longer_decimal_conversions() {
    for (i, (src, digits)) in STRING_OP_STRICT_DEMOS.iter().zip([*b"42", *b"30"]).enumerate() {
        let prog = parse(src).0.unwrap();
        let reference = run(src);
        assert_eq!(reference.as_ref().unwrap(), &Value::list_of_nats(&digits.map(u64::from)), "{src}");
        if i == 0 {
            assert_tm_legs_unary_overflow(src, reference, &desugar(&prog));
        } else {
            assert_tm_legs_match(src, reference, &desugar(&prog));
        }
    }
}

#[test]
fn lambda_refuses_the_operand_order_demos_the_strict_legs_run() {
    for (src, want) in STRING_OP_LAMBDA_REFUSED_DEMOS.iter().zip([13, 13]) {
        assert_eq!(run(src).ok(), Some(Value::Int(want)), "{src}");
        assert_tm_only(src);
    }
}

#[test]
fn string_op_letters_run_on_every_leg_but_unary() {
    for src in ["\"hello\" + \" \" + \"world\"", "\"ab\" < \"b\"", "'a' < 'b'", "\"héllo\".len()"] {
        assert_letters_run_on_every_leg_but_unary(src);
    }
}

#[test]
fn string_len_counts_a_constructed_surrogate_alongside_unicode_text() {
    let src = "let s = string([char(55296)]); let mixed = s + \"é🍎\"; (s.len(), mixed.len(), chars(mixed).len())";
    let want = Value::list_of_nats(&[1, 3, 3]);
    assert_eq!(run(src).unwrap(), want);
    let prog = parse(src).0.unwrap();
    let ty = result_type(&prog).unwrap();
    let core = desugar(&prog);
    let RxmRun::Ran(outcome) = run_rxm(&lower_program(&core).unwrap(), RXM_CAPS) else {
        panic!("rxm must halt on {src}");
    };
    assert_eq!(decode_rxm_ty_opaque(&outcome, &ty), Some(want.clone()), "rxm: {src}");
    let (run, width) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
    let TmRun::Ran { tapes } = run else { panic!("binary TM must halt on {src}: {run:?}") };
    assert_eq!(decode_tape_ty_opaque(&tapes, &ty, &Binary::at(width.unwrap())), Some(want), "binary TM: {src}");
}

#[test]
fn parse_nat_faults_diverge_on_all_backends() {
    for src in STRING_OP_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

#[test]
fn parse_nat_faults_fault_from_their_files() {
    for (src, want) in STRING_OP_FAULT_DEMOS.iter().zip([
        "parse_nat: not a digit",
        "parse_nat: not a digit",
        "parse_nat: empty string",
    ]) {
        assert!(matches!(run(src), Err(RunError::Runtime(e)) if e.message == want), "{src}");
        assert_faults_from_its_files(src);
    }
}

/// A parse that is only slow stops at the caps just as a fault does, so valid inputs as long as these have to
/// finish within the same caps.
#[test]
fn parse_int_faults_diverge_on_all_backends() {
    for src in ["\"-5\".parse_int()", "\"5\".parse_int()", "\"19\".parse_int()"] {
        assert_three_way(src);
    }
    for src in PARSE_INT_FAULT_DEMOS {
        let (language, options) = (Language::Redextape, Options::default());
        assert_three_way_diverges_within(language, options, src, MAX_REDUCTION_STEPS, TM_DEFAULT_CAPS);
    }
}

#[test]
fn parse_int_faults_fault_from_their_files() {
    for (src, want) in PARSE_INT_FAULT_DEMOS.iter().zip([
        "parse_int: not a digit",
        "parse_int: missing digits",
        "parse_int: empty string",
        "parse_int: not a digit",
    ]) {
        assert!(matches!(run(src), Err(RunError::Runtime(e)) if e.message == want), "{src}");
        assert_faults_from_its_files(src);
    }
}

#[test]
fn a_saturated_parse_reads_back_from_its_rxm_file() {
    for src in STRING_OP_WIDE_DEMOS {
        let want = run(src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        assert_eq!(want, Value::Nat(u64::MAX), "{src}");
        let prog = parse(src).0.unwrap();
        let (core, ty) = (desugar(&prog), result_type(&prog).unwrap());
        let header = RxmHeader::for_type(&ty).unwrap_or_else(|| panic!("{src} gets an rxm header"));
        let doc = parse_rxm_full(&print_rxm_with(&lower_program(&core).unwrap(), &header));
        let (Some(listing), Some(header)) = (doc.program, doc.header) else { panic!("{src}: {:?}", doc.diagnostics) };
        let mut cursor = RxmCursor::new(&listing, RXM_CAPS);
        for _ in cursor.by_ref() {}
        assert_eq!(cursor.status(), Some(&RxmStatus::Halted), "{src}");
        let got =
            decode_rxm_ty_file_reason(cursor.rr(), cursor.rr_tag(), cursor.heap(), cursor.heap_tags(), &header.result);
        assert_eq!(got, Ok(want.observable()), ".rxm of {src}");
    }
}

#[test]
fn wide_parses_overflow_unary_and_exhaust_binary_steps() {
    for src in STRING_OP_WIDE_DEMOS {
        let prog = parse(src).0.unwrap();
        let core = desugar(&prog);
        assert!(matches!(run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::Overflow), "{src}");
        let binary = run_tm_described(&core, EncodingKind::Binary, result_type(&prog).unwrap(), TM_DEFAULT_CAPS)
            .unwrap_or_else(|outcome| panic!("binary TM did not start on {src}: {outcome:?}"));
        assert!(matches!(binary.run, TmRun::HitCap), "binary TM on {src}: {:?}", binary.run);
        assert_eq!(binary.steps, TM_DEFAULT_CAPS.steps, "binary TM on {src}");
        // A cell holds a whole `u64` and the arithmetic is rxm's, so the symbolic TM saturates as the reference does.
        let reference = run(src).unwrap_or_else(|e| panic!("the reference refused {src}: {e:?}"));
        let symbolic = symbolic_leg(src, &core, TM_DEFAULT_CAPS);
        let SymbolicRun::Ran { outcome, .. } = symbolic else {
            panic!("the symbolic TM did not run {src}: {symbolic:?}")
        };
        assert_eq!(decode_rxm_reason(&outcome, &reference).ok(), Some(reference), "symbolic TM on {src}");
    }
}

#[test]
fn string_op_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("STRING_OP_DEMOS", STRING_OP_DEMOS.len()),
        ("STRING_OP_STRICT_DEMOS", STRING_OP_STRICT_DEMOS.len()),
        ("STRING_OP_LAMBDA_REFUSED_DEMOS", STRING_OP_LAMBDA_REFUSED_DEMOS.len()),
        ("STRING_OP_FAULT_DEMOS", STRING_OP_FAULT_DEMOS.len()),
        ("STRING_OP_WIDE_DEMOS", STRING_OP_WIDE_DEMOS.len()),
    ]);
}

/// Nested functions, which `defunc` lifts to the top level with the values they read from their own
/// scope as extra parameters: one capturing a parameter twice, a recursive one, a mutually recursive
/// pair one of which reaches a capture through the other, one calling a sibling, a nest two deep,
/// one passed to `map` with and without a capture, one called by name and used as a value, one inside
/// a lambda, two of one name in two functions, one named like a root function, one named like a
/// parameter, and one called from a lambda that must carry its capture.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list and the three below;
/// see `lift_demos_stay_synced_with_every_copy`.
const LIFT_DEMOS: &[&str] = &[
    "fn outer(n) { fn add(x) { x + n } add(1) + add(2) } outer(5)",
    "fn sum_to(n) { fn go(acc, k) { if k > n { acc } else { go(acc + k, k + 1) } } go(0, 1) } sum_to(4)",
    "fn parity(n, one) { fn ev(k) { if k == 0 { one } else { od(k - 1) } } fn od(k) { if k == 0 { 0 } else { ev(k - 1) } } ev(n) } parity(4, 7)",
    "fn p(n) { fn a(x) { x + n } fn b(y) { a(y) * 2 } b(1) } p(3)",
    "fn p(n) { fn q(m) { fn r(k) { k + n - m } r(1) } q(2) } p(4)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn scale(xs, k) { fn times(x) { x * k } map(xs, times) } scale([1, 2, 3], 2)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn dbl(xs) { fn twice(x) { x * 2 } map(xs, twice) } dbl([1, 2, 3])",
    "fn ap(g, v) { g(v) } fn p(k) { fn add(x) { x + k } add(1) + ap(add, 2) } p(10)",
    "fn ap(g, v) { g(v) } ap(|x| { fn d(y) { y * 2 } d(x) + 1 }, 3)",
    "fn a(n) { fn go(k) { k + n } go(1) } fn b(n) { fn go(k) { k * n } go(2) } a(3) + b(4)",
    "fn go(k) { k + 50 } fn p(n) { fn go(k) { k + n } go(1) } p(2) + go(0)",
    "fn p(g, n) { let r = g + n; fn g(x) { x * n } g(r) } p(3, 4)",
    "fn ap(g, v) { g(v) } fn p(n) { fn g(x) { x + n } ap(|x| g(x), 2) } p(5)",
];

/// ML local functions that read the enclosing parameter, including a partial application whose
/// resulting closure must carry that parameter when it calls the lifted function.
const LIFT_ML_DEMOS: &[&str] = &[
    "let rec sum_to n = let rec go acc k = if k > n then acc else go (acc + k) (k + 1) in go 0 1\nlet main = sum_to 4",
    "let outer n = let rec add a b = n + a + b in let with_one = add 1 in with_one 2\nlet main = outer 4",
];

/// Lifted functions that read a mutable, so `defunc` boxes it and passes the handle: one that writes it,
/// one that reads it after a write, one used as a value after a write, and functions in a loop body
/// reading a root `let` and a mutable. λ refuses each, as it does `MUTABLE_TM_ONLY_DEMOS`.
const LIFT_TM_ONLY_DEMOS: &[&str] = &[
    "fn count(n) { let mut c = 0; fn bump(k) { c = c + k; c } bump(n); bump(1) } count(3)",
    "fn f(a) { let mut c = a; fn get() { c } c = c + 5; get() } f(1)",
    "fn p(a) { let mut c = a; fn get() { c } let f = get; c = 5; f() } p(1)",
    "let k = 2; let mut x = 0; while x < 4 { fn f(y) { y + k } x = f(x); } x",
    "let mut x = 0; let mut s = 0; while x < 3 { fn add(y) { y + x } x = x + 1; s = add(s); } s",
    "fn ap(g, v) { g(v) } let mut x = 0; while x < 1 { fn f(y) { y + 1 } x = ap(f, x); } x",
];

/// A lifted function whose capture is the empty list it takes the head of.
const LIFT_FAULT_DEMOS: &[&str] = &["fn p(xs) { fn first(k) { head(xs) + k } first(1) } p(tail([1]))"];

#[test]
fn three_way_oracle_on_lifted_functions() {
    for (i, src) in LIFT_DEMOS.iter().enumerate() {
        if i == 10 {
            assert_three_way_unary_overflow(src);
        } else {
            assert_three_way(src);
        }
    }
    for currying in Currying::ALL {
        for src in LIFT_ML_DEMOS {
            assert_three_way_with(Language::Ml, Options { currying }, src);
        }
    }
}

#[test]
fn a_detached_unused_definition_does_not_make_its_lifted_parent_capture() {
    let src = "let k = 5; if true { fn g(x) { fn dead(y) { y + k } x } g(1) } else { 0 }";
    assert_eq!(run(src).unwrap(), Value::Int(1));
    assert_three_way(src);
}

#[test]
fn lifted_functions_lambda_refuses_agree_reference_and_tm() {
    for src in LIFT_TM_ONLY_DEMOS {
        assert_tm_only(src);
    }
}

#[test]
fn three_way_lifted_function_faults_diverge_on_all_backends() {
    for src in LIFT_FAULT_DEMOS {
        let reference = run(src);
        assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message == "head of empty list"), "{reference:?}");
        assert_three_way_diverges(src);
    }
}

/// The native oracles copy the lifted-function lists; see `root_fn_demos_stay_synced_with_every_copy`.
#[test]
fn lift_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("LIFT_DEMOS", LIFT_DEMOS.len()),
        ("LIFT_ML_DEMOS", LIFT_ML_DEMOS.len()),
        ("LIFT_TM_ONLY_DEMOS", LIFT_TM_ONLY_DEMOS.len()),
        ("LIFT_FAULT_DEMOS", LIFT_FAULT_DEMOS.len()),
    ]);
}

#[test]
fn a_rebound_capture_in_an_unused_root_function_does_not_prevent_lowering() {
    let src = "fn ap(f, v) { f(v) } fn dead(n) { fn g(x) { x + n } let n = 1; g(1) } ap(|x| x + 1, 4)";
    assert_eq!(redextape_core::run(src).unwrap(), Value::Int(5));
    assert_three_way(src);
}

#[test]
fn a_rebound_capture_in_a_helper_reached_only_from_an_unused_root_does_not_prevent_lowering() {
    let src = "fn ap(f, v) { f(v) } fn dead(n) { fn g(x) { x + n } \
               fn h(y) { let n = 1; g(y) } h(1) } ap(|x| x + 1, 4)";
    assert_eq!(redextape_core::run(src).unwrap(), Value::Int(5));
    assert_three_way(src);
}

// ============================================================================================
// The optimized form
//
// `RxmForm::Optimized` runs `tm::known_closures` and `tm::inline` before `defunc`, then `tm::cleanup`. It promises the
// same value and the same first fault, so every list in this file is swept through it on rxm and every TM.
// ============================================================================================

/// Programs the cleanup pass rewrites: a call to a later function, a self tail call that swaps its
/// arguments, a swap through a temporary, a dead `head` that cannot fault, a chain of copies, two
/// calls whose results stay live, nested calls, and a list nothing reads, which allocates 3 heap cells
/// as built and none optimized. `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy
/// this list and the one below; see `optimize_demos_stay_synced_with_every_copy`.
const OPTIMIZE_DEMOS: &[&str] = &[
    "fn a(n) { b(n) + 1 } fn b(n) { n * 2 } a(3)",
    "fn go(n, a, b) { if n == 0 { a * 10 + b } else { go(n - 1, b, a) } } go(3, 1, 2)",
    "let mut a = 1; let mut b = 2; let mut n = 3; while n > 0 { let t = a; a = b; b = t; n = n - 1; } a * 10 + b",
    "let ys = [4]; let x = head([9]); head(ys)",
    "let a = 3; let b = 2; let c = a * b; c + b",
    "fn f(x) { x + 1 } let a = f(1); let b = f(5); a * 10 + b",
    "fn g(n) { n + 1 } fn f(n) { g(n * 2) } f(3) + g(1)",
    "let xs = [1, 2, 3]; 7",
];

/// Faults whose value nothing reads, so only an instruction kept for its fault stops the run. rxm and
/// native give the reference's text, and the TMs and λ, which walks each bound value, spin.
const OPTIMIZE_FAULT_DEMOS: &[&str] = &["let x = head(nil); 5", "let a = 1 / 0; let b = head(nil); 3"];

/// Programs whose arithmetic, identities and branches the optimized form folds: a difference below zero, a
/// `/` and a `%` by a known nonzero divisor, `is_empty` of a `nil` and of a `cons` past a dead `head(nil)`,
/// and nested constant `if`s whose jumps thread. Inlining makes `f(9)`'s parameter a constant, and
/// `cmp(5)`'s only until its first `if` joins; their recursive twins are never inlined and keep it
/// unknown, so `f` reaches every 0-or-1 identity `folded_bin` folds and `x - x`, and `cmp` the six
/// comparisons of a register with itself. All but the nested `if`s run again on `Nat`, whose arm of
/// `folded_bin` also folds `0 - x` and `x` compared with 0. The native oracles copy this list and the next.
const CONST_FOLD_DEMOS: &[&str] = &[
    "1 + 2 * 3 + (10 - 15)",
    "17 / 5 + 17 % 5",
    "fn f(x) { (x + 0) * 1 + (x * 0) + (x - x) + (x / 1) + (x % 1) } f(9)",
    "fn cmp(x) { (if x == x { 10 } else { 0 }) + (if x != x { 100 } else { 1 }) + (if x < x { 100 } else { 2 }) + \
     (if x <= x { 4 } else { 0 }) } cmp(5)",
    "if is_empty(nil) { if is_empty([1, 2]) { 99 } else { 42 } } else { head(nil) }",
    "if true { if false { 1 / 0 } else { 7 } } else { head(nil) }",
    "fn f(x) { if x > 9 { f(x - 1) } else { (x + 0) * 1 + (0 + x) + (1 * x) + (x * 0) + (0 * x) + \
     (x - x) + (0 - x) + (x - 0) + (x / 1) + (x % 1) + (if x < 0 { 100 } else { 1 }) + \
     (if x >= 0 { 2 } else { 100 }) + (if 0 > x { 100 } else { 4 }) + \
     (if 0 <= x { 8 } else { 100 }) } } f(10)",
    "fn cmp(x) { if x > 9 { cmp(x - 1) } else { (if x == x { 10 } else { 0 }) + (if x != x { 100 } else { 1 }) + \
     (if x < x { 100 } else { 2 }) + (if x <= x { 4 } else { 0 }) + (if x >= x { 8 } else { 0 }) + \
     (if x > x { 100 } else { 16 }) } } cmp(10)",
    "let a: Nat = 1; a + 2 * 3 + (10 - 15)",
    "let a: Nat = 17; a / 5 + a % 5",
    "fn f(x: Nat) { (x + 0) * 1 + (x * 0) + (x - x) + (x / 1) + (x % 1) } f(9)",
    "fn cmp(x: Nat) -> Nat { (if x == x { 10 } else { 0 }) + (if x != x { 100 } else { 1 }) + \
     (if x < x { 100 } else { 2 }) + (if x <= x { 4 } else { 0 }) } cmp(5)",
    "let r: Nat = if is_empty(nil) { if is_empty([1, 2]) { 99 } else { 42 } } else { head(nil) }; r",
    "fn f(x: Nat) { if x > 9 { f(x - 1) } else { (x + 0) * 1 + (0 + x) + (1 * x) + (x * 0) + (0 * x) + \
     (x - x) + (0 - x) + (x - 0) + (x / 1) + (x % 1) + (if x < 0 { 100 } else { 1 }) + \
     (if x >= 0 { 2 } else { 100 }) + (if 0 > x { 100 } else { 4 }) + \
     (if 0 <= x { 8 } else { 100 }) } } f(10)",
    "fn cmp(x: Nat) -> Nat { if x > 9 { cmp(x - 1) } else { (if x == x { 10 } else { 0 }) + \
     (if x != x { 100 } else { 1 }) + (if x < x { 100 } else { 2 }) + (if x <= x { 4 } else { 0 }) + \
     (if x >= x { 8 } else { 0 }) + (if x > x { 100 } else { 16 }) } } cmp(10)",
];

/// A `/` or `%` the optimized form must not fold, since it faults: by a constant 0; `0 / x` and `x / x`
/// on a parameter that inlining makes a known 0; a division by 0 ahead of a `head(nil)`, whose fault
/// stays first; and, in recursive functions, which are never inlined, so `x` stays unknown, `0 / x`,
/// `x / x`, `0 % x`, `x % x`, `x / 0` and `x % 0`; then each again on `Nat`. rxm and native fault where the
/// reference does, and the TMs spin.
const CONST_FOLD_FAULT_DEMOS: &[&str] = &[
    "let x = 1 / 0; 5",
    "let x = 1 % 0; 5",
    "fn z(x) { 0 / x } z(0)",
    "fn s(x) { x / x } s(0)",
    "let a = 7 / 0; let b = head(nil); 1",
    "fn z(x) { if x > 0 { z(x - 1) } else { 0 / x } } z(2)",
    "fn s(x) { if x > 0 { s(x - 1) } else { x / x } } s(2)",
    "fn m(x) { if x > 0 { m(x - 1) } else { 0 % x } } m(2)",
    "fn n(x) { if x > 0 { n(x - 1) } else { x % x } } n(2)",
    "fn d(x) { if x > 0 { d(x - 1) } else { x / 0 } } d(2)",
    "fn r(x) { if x > 0 { r(x - 1) } else { x % 0 } } r(2)",
    "let x: Nat = 1 / 0; 5",
    "let x: Nat = 1 % 0; 5",
    "fn z(x: Nat) { 0 / x } z(0)",
    "fn s(x: Nat) { x / x } s(0)",
    "let a: Nat = 7 / 0; let b = head(nil); 1",
    "fn z(x: Nat) { if x > 0 { z(x - 1) } else { 0 / x } } z(2)",
    "fn s(x: Nat) { if x > 0 { s(x - 1) } else { x / x } } s(2)",
    "fn m(x: Nat) { if x > 0 { m(x - 1) } else { 0 % x } } m(2)",
    "fn n(x: Nat) { if x > 0 { n(x - 1) } else { x % x } } n(2)",
    "fn d(x: Nat) { if x > 0 { d(x - 1) } else { x / 0 } } d(2)",
    "fn r(x: Nat) { if x > 0 { r(x - 1) } else { x % 0 } } r(2)",
];

/// How a swept list's entries are read.
#[derive(Clone, Copy)]
enum Read {
    Rxt,
    C,
    /// rxML, in both currying modes.
    Ml,
    /// The stem of a `.rxt` file in `web/src/examples`.
    RxtStem,
    /// The stem of a `.rxml` file there, in both currying modes.
    MlStem,
}

/// Every list in this file, `OPTIMIZE_DEMOS` first so a slip in the pass fails on its own demos.
/// `every_demo_list_is_swept` keeps it whole.
const SWEPT: &[(&str, &[&str], Read)] = &[
    ("OPTIMIZE_DEMOS", OPTIMIZE_DEMOS, Read::Rxt),
    ("OPTIMIZE_FAULT_DEMOS", OPTIMIZE_FAULT_DEMOS, Read::Rxt),
    ("CONST_FOLD_DEMOS", CONST_FOLD_DEMOS, Read::Rxt),
    ("CONST_FOLD_FAULT_DEMOS", CONST_FOLD_FAULT_DEMOS, Read::Rxt),
    ("TAIL_CALL_CSE_DEMOS", TAIL_CALL_CSE_DEMOS, Read::Rxt),
    ("TAIL_CALL_CSE_FAULT_DEMOS", TAIL_CALL_CSE_FAULT_DEMOS, Read::Rxt),
    ("LIVE_LOC_FRAME_DEMOS", LIVE_LOC_FRAME_DEMOS, Read::Rxt),
    ("FIRST_ORDER_DEMOS", FIRST_ORDER_DEMOS, Read::Rxt),
    ("FUNCTION_RESULT_DEMOS", FUNCTION_RESULT_DEMOS, Read::Rxt),
    ("TUPLE_DEMOS", TUPLE_DEMOS, Read::Rxt),
    ("FAULT_DEMOS", FAULT_DEMOS, Read::Rxt),
    ("DIV_MOD_DEMOS", DIV_MOD_DEMOS, Read::Rxt),
    ("DIV_MOD_FAULT_DEMOS", DIV_MOD_FAULT_DEMOS, Read::Rxt),
    ("MATCH_DEMOS", MATCH_DEMOS, Read::Rxt),
    ("MATCH_FAULT_DEMOS", MATCH_FAULT_DEMOS, Read::Rxt),
    ("STRING_DEMOS", STRING_DEMOS, Read::Rxt),
    ("LAMBDA_LIMITATION_DEMOS", LAMBDA_LIMITATION_DEMOS, Read::Rxt),
    ("BOOL_OP_DEMOS", BOOL_OP_DEMOS, Read::Rxt),
    ("FOR_RANGE_DEMOS", FOR_RANGE_DEMOS, Read::Rxt),
    ("EQUALITY_DEMOS", EQUALITY_DEMOS, Read::Rxt),
    ("CAPTURE_DEMOS", CAPTURE_DEMOS, Read::Rxt),
    ("CAPTURE_FAULT_DEMOS", CAPTURE_FAULT_DEMOS, Read::Rxt),
    ("CAPTURE_TM_ONLY_DEMOS", CAPTURE_TM_ONLY_DEMOS, Read::Rxt),
    ("CAPTURE_BOX_DEMOS", CAPTURE_BOX_DEMOS, Read::Rxt),
    ("CAPTURE_REFUSED_DEMOS", CAPTURE_REFUSED_DEMOS, Read::Rxt),
    ("CAPTURE_LITERAL_DEMOS", CAPTURE_LITERAL_DEMOS, Read::Rxt),
    ("ROOT_LET_AND_HO_CYCLE_DEMOS", ROOT_LET_AND_HO_CYCLE_DEMOS, Read::Rxt),
    ("ROOT_LET_WIDE_DEMOS", ROOT_LET_WIDE_DEMOS, Read::Rxt),
    ("ROOT_LET_MUT_DEMOS", ROOT_LET_MUT_DEMOS, Read::Rxt),
    ("MUTABLE_TM_ONLY_DEMOS", MUTABLE_TM_ONLY_DEMOS, Read::Rxt),
    ("MUTABLE_LAMBDA_REFUSALS", MUTABLE_LAMBDA_REFUSALS, Read::Rxt),
    ("MUTABLE_DEMOS", MUTABLE_DEMOS, Read::Rxt),
    ("EXIT_DEMOS", EXIT_DEMOS, Read::Rxt),
    ("EXIT_FAULT_DEMOS", EXIT_FAULT_DEMOS, Read::Rxt),
    ("LABEL_DEMOS", LABEL_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_DEMOS", LOOP_VALUE_EXIT_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_WIDE_DEMOS", LOOP_VALUE_EXIT_WIDE_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_FAULT_DEMOS", LOOP_VALUE_EXIT_FAULT_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_FREE_FAULT_DEMOS", LOOP_VALUE_EXIT_FREE_FAULT_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS", LOOP_VALUE_EXIT_UNARY_CAPPED_DEMOS, Read::Rxt),
    ("LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS", LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS, Read::Rxt),
    ("TYPE_ANNOTATION_DEMOS", TYPE_ANNOTATION_DEMOS, Read::Rxt),
    ("TYPE_ANNOTATION_FAULT_DEMOS", TYPE_ANNOTATION_FAULT_DEMOS, Read::Rxt),
    ("TYPE_ALIAS_DEMOS", TYPE_ALIAS_DEMOS, Read::Rxt),
    ("TYPE_ALIAS_WIDE_DEMOS", TYPE_ALIAS_WIDE_DEMOS, Read::Rxt),
    ("LOOP_SUGAR_DEMOS", LOOP_SUGAR_DEMOS, Read::Rxt),
    ("LOOP_SUGAR_TM_ONLY_DEMOS", LOOP_SUGAR_TM_ONLY_DEMOS, Read::Rxt),
    ("LOOP_SUGAR_FAULT_DEMOS", LOOP_SUGAR_FAULT_DEMOS, Read::Rxt),
    ("LAMBDA_UNREAD_FAULT_DEMOS", LAMBDA_UNREAD_FAULT_DEMOS, Read::Rxt),
    ("LAMBDA_UNREAD_HARMLESS_TWINS", LAMBDA_UNREAD_HARMLESS_TWINS, Read::Rxt),
    ("ML_UNREAD_FAULT_DEMOS", ML_UNREAD_FAULT_DEMOS, Read::Ml),
    ("ML_UNREAD_HARMLESS_TWINS", ML_UNREAD_HARMLESS_TWINS, Read::Ml),
    ("C_UNREAD_FAULT_DEMOS", C_UNREAD_FAULT_DEMOS, Read::C),
    ("C_UNREAD_HARMLESS_TWINS", C_UNREAD_HARMLESS_TWINS, Read::C),
    ("EXIT_BEFORE_UNREAD_FAULT_DEMOS", EXIT_BEFORE_UNREAD_FAULT_DEMOS, Read::Rxt),
    ("STDLIB_DEMOS", STDLIB_DEMOS, Read::Rxt),
    ("STDLIB_FAULT_DEMOS", STDLIB_FAULT_DEMOS, Read::Rxt),
    ("PANIC_DEMOS", PANIC_DEMOS, Read::Rxt),
    ("PANIC_FAULT_DEMOS", PANIC_FAULT_DEMOS, Read::Rxt),
    ("RECORD_DEMOS", RECORD_DEMOS, Read::Rxt),
    ("RECORD_FAULT_DEMOS", RECORD_FAULT_DEMOS, Read::Rxt),
    ("ROOT_FN_DEMOS", ROOT_FN_DEMOS, Read::Rxt),
    ("ROOT_FN_FAULT_DEMOS", ROOT_FN_FAULT_DEMOS, Read::Rxt),
    ("ROOT_FN_TM_ONLY_DEMOS", ROOT_FN_TM_ONLY_DEMOS, Read::Rxt),
    ("ROOT_FN_UNIT_DEMOS", ROOT_FN_UNIT_DEMOS, Read::Rxt),
    ("ENUM_DEMOS", ENUM_DEMOS, Read::Rxt),
    ("ENUM_FAULT_DEMOS", ENUM_FAULT_DEMOS, Read::Rxt),
    ("MATCH_ENUM_DEMOS", MATCH_ENUM_DEMOS, Read::Rxt),
    ("MATCH_ENUM_WIDE_DEMOS", MATCH_ENUM_WIDE_DEMOS, Read::Rxt),
    ("MATCH_ENUM_UNARY_CAPPED_DEMOS", MATCH_ENUM_UNARY_CAPPED_DEMOS, Read::Rxt),
    ("MATCH_ENUM_FAULT_DEMOS", MATCH_ENUM_FAULT_DEMOS, Read::Rxt),
    ("STRUCT_PATTERN_DEMOS", STRUCT_PATTERN_DEMOS, Read::Rxt),
    ("STRUCT_PATTERN_WIDE_DEMOS", STRUCT_PATTERN_WIDE_DEMOS, Read::Rxt),
    ("STRUCT_PATTERN_FAULT_DEMOS", STRUCT_PATTERN_FAULT_DEMOS, Read::Rxt),
    ("STRUCT_PATTERN_FAULT_REWRITES", STRUCT_PATTERN_FAULT_REWRITES, Read::Rxt),
    ("AT_AND_RANGE_PATTERN_DEMOS", AT_AND_RANGE_PATTERN_DEMOS, Read::Rxt),
    ("AT_AND_RANGE_PATTERN_WIDE_DEMOS", AT_AND_RANGE_PATTERN_WIDE_DEMOS, Read::Rxt),
    ("AT_AND_RANGE_PATTERN_FAULT_DEMOS", AT_AND_RANGE_PATTERN_FAULT_DEMOS, Read::Rxt),
    ("LET_ELSE_DEMOS", LET_ELSE_DEMOS, Read::Rxt),
    ("LET_ELSE_LETTER_DEMOS", LET_ELSE_LETTER_DEMOS, Read::Rxt),
    ("LET_ELSE_FAULT_DEMOS", LET_ELSE_FAULT_DEMOS, Read::Rxt),
    ("EXAMPLE_DEMOS", EXAMPLE_DEMOS, Read::RxtStem),
    ("C_DEMOS", C_DEMOS, Read::C),
    ("C_LAMBDA_CAPPED_DEMOS", C_LAMBDA_CAPPED_DEMOS, Read::C),
    ("C_FAULT_DEMOS", C_FAULT_DEMOS, Read::C),
    ("C_DISCARDED_STEP_FAULT_DEMOS", C_DISCARDED_STEP_FAULT_DEMOS, Read::C),
    ("C_FOR_INITIALIZER_FAULT_DEMOS", C_FOR_INITIALIZER_FAULT_DEMOS, Read::C),
    ("C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS", C_FOR_ASSIGNMENT_STEP_FAULT_DEMOS, Read::C),
    ("C_STRUCT_DEMOS", C_STRUCT_DEMOS, Read::C),
    ("C_STRUCT_FAULT_DEMOS", C_STRUCT_FAULT_DEMOS, Read::C),
    ("ML_DEMOS", ML_DEMOS, Read::Ml),
    ("ML_EXAMPLES", ML_EXAMPLES, Read::MlStem),
    ("ML_TM_CAPPED", ML_TM_CAPPED, Read::MlStem),
    ("ML_VARIANT_DEMOS", ML_VARIANT_DEMOS, Read::Ml),
    ("ML_CURRYING_DEMOS", ML_CURRYING_DEMOS, Read::Ml),
    ("STRING_OP_DEMOS", STRING_OP_DEMOS, Read::Rxt),
    ("STRING_OP_STRICT_DEMOS", STRING_OP_STRICT_DEMOS, Read::Rxt),
    ("STRING_OP_LAMBDA_REFUSED_DEMOS", STRING_OP_LAMBDA_REFUSED_DEMOS, Read::Rxt),
    ("STRING_OP_FAULT_DEMOS", STRING_OP_FAULT_DEMOS, Read::Rxt),
    ("STRING_OP_WIDE_DEMOS", STRING_OP_WIDE_DEMOS, Read::Rxt),
    ("PARSE_INT_FAULT_DEMOS", PARSE_INT_FAULT_DEMOS, Read::Rxt),
    ("LIFT_DEMOS", LIFT_DEMOS, Read::Rxt),
    ("LIFT_ML_DEMOS", LIFT_ML_DEMOS, Read::Ml),
    ("LIFT_TM_ONLY_DEMOS", LIFT_TM_ONLY_DEMOS, Read::Rxt),
    ("LIFT_FAULT_DEMOS", LIFT_FAULT_DEMOS, Read::Rxt),
    ("KNOWN_CLOSURE_DEMOS", KNOWN_CLOSURE_DEMOS, Read::Rxt),
    ("KNOWN_CLOSURE_ML_DEMOS", KNOWN_CLOSURE_ML_DEMOS, Read::Ml),
    ("KNOWN_CLOSURE_ML_UNARY_CAPPED_DEMOS", KNOWN_CLOSURE_ML_UNARY_CAPPED_DEMOS, Read::Ml),
    ("KNOWN_CLOSURE_TM_ONLY_DEMOS", KNOWN_CLOSURE_TM_ONLY_DEMOS, Read::Rxt),
    ("KNOWN_CLOSURE_FAULT_DEMOS", KNOWN_CLOSURE_FAULT_DEMOS, Read::Rxt),
    ("INLINE_DEMOS", INLINE_DEMOS, Read::Rxt),
    ("INLINE_TM_ONLY_DEMOS", INLINE_TM_ONLY_DEMOS, Read::Rxt),
    ("INLINE_FAULT_DEMOS", INLINE_FAULT_DEMOS, Read::Rxt),
    ("NAMED_EQUALITY_DEMOS", NAMED_EQUALITY_DEMOS, Read::Rxt),
    ("ML_NAMED_EQUALITY_DEMOS", ML_NAMED_EQUALITY_DEMOS, Read::Ml),
    ("NAMED_EQUALITY_TM_ONLY_DEMOS", NAMED_EQUALITY_TM_ONLY_DEMOS, Read::Rxt),
    ("NAMED_EQUALITY_FAULT_DEMOS", NAMED_EQUALITY_FAULT_DEMOS, Read::Rxt),
    ("NAMED_EQUALITY_SKIPPED_FAULTS", NAMED_EQUALITY_SKIPPED_FAULTS, Read::Rxt),
    ("OPTION_DEMOS", OPTION_DEMOS, Read::Rxt),
    ("OPTION_LAMBDA_CAPPED_DEMOS", OPTION_LAMBDA_CAPPED_DEMOS, Read::Rxt),
    ("OPTION_NESTED_CLOSURE_DEMOS", OPTION_NESTED_CLOSURE_DEMOS, Read::Rxt),
    ("OPTION_FAULT_DEMOS", OPTION_FAULT_DEMOS, Read::Rxt),
    ("LIST_METHOD_DEMOS", LIST_METHOD_DEMOS, Read::Rxt),
    ("LIST_METHOD_CAPPED_DEMOS", LIST_METHOD_CAPPED_DEMOS, Read::Rxt),
    ("LIST_METHOD_LETTER_DEMOS", LIST_METHOD_LETTER_DEMOS, Read::Rxt),
    ("STRING_METHOD_DEMOS", STRING_METHOD_DEMOS, Read::Rxt),
    ("STRING_METHOD_LETTER_DEMOS", STRING_METHOD_LETTER_DEMOS, Read::Rxt),
    ("STRING_METHOD_LAMBDA_CAPPED_DEMOS", STRING_METHOD_LAMBDA_CAPPED_DEMOS, Read::Rxt),
    ("STRING_METHOD_UNARY_CAPPED_DEMOS", STRING_METHOD_UNARY_CAPPED_DEMOS, Read::Rxt),
    ("ML_EVERYDAY_DEMOS", ML_EVERYDAY_DEMOS, Read::Ml),
    ("ML_EVERYDAY_UNARY_STOPS", ML_EVERYDAY_UNARY_STOPS, Read::Ml),
    ("ML_EVERYDAY_FAULT_DEMOS", ML_EVERYDAY_FAULT_DEMOS, Read::Ml),
    ("ML_RECORD_DEMOS", ML_RECORD_DEMOS, Read::Ml),
    ("ML_RECORD_FAULT_DEMOS", ML_RECORD_FAULT_DEMOS, Read::Ml),
    ("ML_LIBRARY_DEMOS", ML_LIBRARY_DEMOS, Read::Ml),
    ("ML_LIBRARY_UNARY_CAPPED_DEMOS", ML_LIBRARY_UNARY_CAPPED_DEMOS, Read::Ml),
    ("ML_LIBRARY_TM_CAPPED_DEMOS", ML_LIBRARY_TM_CAPPED_DEMOS, Read::Ml),
    ("ML_LIBRARY_PARTIAL_CLOSURE_DEMOS", ML_LIBRARY_PARTIAL_CLOSURE_DEMOS, Read::Ml),
    ("ML_LIBRARY_FOLD_RECURSION_DEMOS", ML_LIBRARY_FOLD_RECURSION_DEMOS, Read::Ml),
    ("ML_LIBRARY_FAULT_DEMOS", ML_LIBRARY_FAULT_DEMOS, Read::Ml),
    ("ML_OPTION_PIPE_AS_DEMOS", ML_OPTION_PIPE_AS_DEMOS, Read::Ml),
    ("ML_OPTION_PIPE_AS_UNARY_CAPPED_DEMOS", ML_OPTION_PIPE_AS_UNARY_CAPPED_DEMOS, Read::Ml),
    ("ML_OPTION_PIPE_AS_LETTER_DEMOS", ML_OPTION_PIPE_AS_LETTER_DEMOS, Read::Ml),
    ("ML_OPTION_PIPE_AS_FAULT_DEMOS", ML_OPTION_PIPE_AS_FAULT_DEMOS, Read::Ml),
    ("ML_RECORD_PATTERN_DEMOS", ML_RECORD_PATTERN_DEMOS, Read::Ml),
    ("ML_ABBREVIATION_DEMOS", ML_ABBREVIATION_DEMOS, Read::Ml),
    ("ML_ANNOTATED_DEMOS", ML_ANNOTATED_DEMOS, Read::Ml),
    ("ML_RECORD_PATTERN_FAULT_DEMOS", ML_RECORD_PATTERN_FAULT_DEMOS, Read::Ml),
    ("C_EVERYDAY_DEMOS", C_EVERYDAY_DEMOS, Read::C),
    ("C_LETTER_DEMOS", C_LETTER_DEMOS, Read::C),
    ("C_LAMBDA_REFUSED_DEMOS", C_LAMBDA_REFUSED_DEMOS, Read::C),
    ("C_EVERYDAY_FAULT_DEMOS", C_EVERYDAY_FAULT_DEMOS, Read::C),
    ("C_TYPEDEF_STDLIB_DEMOS", C_TYPEDEF_STDLIB_DEMOS, Read::C),
    ("C_TYPEDEF_STDLIB_LETTER_DEMOS", C_TYPEDEF_STDLIB_LETTER_DEMOS, Read::C),
    ("C_TYPEDEF_STDLIB_FAULT_DEMOS", C_TYPEDEF_STDLIB_FAULT_DEMOS, Read::C),
];

/// Swept rows that pass 31, the most a unary field holds as an `Int`, each with a twin that fits: the list, the
/// row, the language of both and the twin. Unary overflows on the row itself, so without a twin its answer for
/// that program is never checked. A twin puts what passes 31 on `Nat`, which unary holds up to 63, except where
/// an rxC row is about characters: `char` is an `int` whatever type the rest of the row has, and a printable
/// character's code passes 31, so those twins use `'\t'`, `'\n'` and `'\r'`, whose codes do not. A twin's value
/// differs from its row's where `Nat` subtraction stops at 0, and the test below gives the value it must have.
/// The `CONST_FOLD_DEMOS` rows that pass 31 and row 10 of `TAIL_CALL_CSE_DEMOS` are absent, since their lists
/// repeat them on `Nat`. Rows that pass 63 are absent as well, because unary cannot hold them on `Nat` either.
const UNARY_TWINS: &[(&str, usize, Language, &str)] = &[
    ("TAIL_CALL_CSE_DEMOS", 0, Language::Redextape, "fn f(a: Nat, b: Nat) { (a + b) * (b + a) } f(3, 4)"),
    (
        "TAIL_CALL_CSE_DEMOS",
        1,
        Language::Redextape,
        "fn f(a: Nat, b: Nat) { let x = a - b; let y = b - a; x * 10 + y } f(7, 2)",
    ),
    (
        "TAIL_CALL_CSE_DEMOS",
        7,
        Language::Redextape,
        "fn f(a: Nat) -> Nat { g(a, a + 1) } fn g(x: Nat, y: Nat) -> Nat { x * 10 + y } f(3)",
    ),
    (
        "TAIL_CALL_CSE_DEMOS",
        8,
        Language::Redextape,
        "fn box_pair(x: Nat) { let mut a = x; let mut b = x; a = a + 1; a * 10 + b } box_pair(4)",
    ),
    (
        "TAIL_CALL_CSE_DEMOS",
        13,
        Language::Redextape,
        "fn f(a: Nat) -> Nat { if a > 3 { f(a - 1) } else { g(a, a + 1) } } \
         fn g(x: Nat, y: Nat) -> Nat { if x > 9 { g(x - 1, y) } else { x * 10 + y } } f(4)",
    ),
    (
        "TAIL_CALL_CSE_DEMOS",
        16,
        Language::Redextape,
        "fn a(n: Nat, x: Nat) -> Nat { if n == 0 { x / 2 + x / 3 + x % 4 + x / 5 + x % 6 + x / 7 } \
         else { b(n - 1, x) } } fn b(n: Nat, x: Nat) -> Nat { if n == 0 { x % 2 + x / 4 + x % 5 + x / 6 + x % 7 } \
         else { a(n - 1, x) } } a(1, 30) + b(1, 30)",
    ),
    (
        "TAIL_CALL_CSE_DEMOS",
        17,
        Language::Redextape,
        "fn a(n: Nat, x: Nat) -> Nat { if n == 0 { \
         x * 2 + x * 3 + x * 4 + x * 5 + x * 6 + x * 7 + x * 8 + x * 9 + x * 10 } else { b(n - 1, x) } } \
         fn b(n: Nat, x: Nat) -> Nat { if n == 0 { \
         x * 2 + x * 3 + x * 4 + x * 5 + x * 6 + x * 7 + x * 8 + x * 9 } else { a(n - 1, x) } } a(1, 1) + b(1, 0)",
    ),
    (
        "FOR_RANGE_DEMOS",
        2,
        Language::Redextape,
        "let mut n: Nat = 3; let mut c: Nat = 0; for _ in 0..n { n = n + 1; c = c + 1; } c * 10 + n",
    ),
    (
        "FOR_RANGE_DEMOS",
        3,
        Language::Redextape,
        "let i: Nat = 3; let mut s: Nat = 0; for i in 0..i { s = s + i; } s + i * 10",
    ),
    (
        "EXIT_DEMOS",
        6,
        Language::Redextape,
        "fn g(n: Nat) -> Nat { let mut r: Nat = 0; if n > 2 { if n == 5 { return 20; } r = 1; } \
         else { r = 2; } r + 10 } g(5) + g(3) + g(1)",
    ),
    (
        "EXIT_DEMOS",
        7,
        Language::Redextape,
        "fn m(n: Nat) -> Nat { if n > 1 { if n > 2 { return 3 } else { 1 } } else { 2 }; 9 } m(3) * 10 + m(2) + m(0)",
    ),
    (
        "EXIT_DEMOS",
        8,
        Language::Redextape,
        "fn h(n: List<Nat>) -> Nat { let f = |xs: List<Nat>| { while true { \
         if head(xs) > 1 { return head(xs); } xs = tail(xs); } 0 }; f(n) + 1 } h([1, 3]) * 10 + h([2])",
    ),
    ("LOOP_VALUE_EXIT_DEMOS", 2, Language::Redextape, "let r: Nat = 1 + loop { break 41 }; r"),
    (
        "LOOP_VALUE_EXIT_DEMOS",
        6,
        Language::Redextape,
        "let mut x: Nat = 0; let r = loop { x += 1; let v = if x == 4 { break x * 10 } else { x }; \
         if v == 2 { continue } }; r",
    ),
    (
        "LOOP_VALUE_EXIT_DEMOS",
        9,
        Language::Redextape,
        "fn f(x: Nat) -> Nat { let mut i: Nat = 0; while (if i == x { return 50 + i } else { i < 3 }) { i += 1; } i } \
         (f(2), f(9))",
    ),
    (
        "LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS",
        1,
        Language::Redextape,
        "fn f(x: Nat) -> Nat { let mut i: Nat = 0; while (if i == x { return 50 + i } else { i < 10 }) { i += 1; } i } \
         (f(3), f(20))",
    ),
    (
        "LOOP_SUGAR_DEMOS",
        10,
        Language::Redextape,
        "let mut n: Nat = 2; let mut c: Nat = 0; for _ in 0..=n { n += 1; c += 1; } c * 10 + n",
    ),
    ("LOOP_SUGAR_DEMOS", 12, Language::Redextape, "let mut x: Nat = 10; x += 5; x -= 3; x *= 4; x /= 6; x %= 5; x"),
    (
        "LOOP_SUGAR_TM_ONLY_DEMOS",
        0,
        Language::Redextape,
        "let mut n: Nat = 0; let mut s: Nat = 0; for x in { n += 1; [1, 2, 3] } { s += x; } s * 10 + n",
    ),
    ("LAMBDA_UNREAD_HARMLESS_TWINS", 30, Language::Redextape, "let mut x = 1; x += head([4]); let r: Nat = 42; r"),
    ("STDLIB_DEMOS", 1, Language::Redextape, "(1..6).filter(|x: Nat| x > 2).map(|x| x * x).sum() == 50"),
    ("STDLIB_DEMOS", 9, Language::Redextape, "fn len(xs) -> Nat { 42 } [1, 2].len() == 42"),
    (
        "STRUCT_PATTERN_DEMOS",
        2,
        Language::Redextape,
        "struct Empty {} let r: Nat = match (Empty {}) { Empty {} => 42 }; r",
    ),
    (
        "C_STRUCT_DEMOS",
        2,
        Language::C,
        "enum light { RED, AMBER, GREEN, OFF }; nat main() { nat n = 0; for (int c = RED; c <= OFF; c++) { \
         switch (c) { case OFF: continue; default: n += 1; break; case AMBER: case GREEN: n += 4; break; } n += 10; } \
         return n; }",
    ),
    ("ML_CURRYING_DEMOS", 3, Language::Ml, "let mul = fun (a : nat) b -> a * b let main = mul 6 7"),
    ("STRING_OP_STRICT_DEMOS", 0, Language::Redextape, "let n: Nat = 42; n.to_string()"),
    (
        "LIFT_DEMOS",
        10,
        Language::Redextape,
        "fn go(k: Nat) -> Nat { k + 50 } fn p(n: Nat) -> Nat { fn go(k) { k + n } go(1) } p(2) + go(0)",
    ),
    (
        "KNOWN_CLOSURE_TM_ONLY_DEMOS",
        0,
        Language::Redextape,
        "fn adder(k: Nat) { |x: Nat| x + k } fn go(a: Nat, f: fn(Nat) -> Nat, b: Nat) -> Nat { f(a) * 2 + b } \
         let mut n: Nat = 1; go({ n = n + 1; n }, adder({ n = n * 5; n }), { n = n + 3; n })",
    ),
    (
        "INLINE_TM_ONLY_DEMOS",
        0,
        Language::Redextape,
        "fn sq(x: Nat) { x * x } let mut n: Nat = 1; sq({ n = n + 1; n }) * 10 + n",
    ),
    (
        "ML_EVERYDAY_DEMOS",
        1,
        Language::Ml,
        "let rec add (a : nat) b = a + b let main = let (f, g) = (add 1, add 2) in f 10 + g 20",
    ),
    ("C_EVERYDAY_DEMOS", 9, Language::C, "bool main() { char c = '\\n'; return c - '\\t' == 1; }"),
    ("C_EVERYDAY_DEMOS", 10, Language::C, "bool main() { return \"\\t\\n\" \"\\r\" == {'\\t', 10, '\\r'}; }"),
    (
        "C_EVERYDAY_DEMOS",
        11,
        Language::C,
        "int kind(char c) { switch (c) { case '\\t': case '\\n': return 1; case '\\r': return 2; \
         default: return 3; } } int main() { return kind('\\n') * 10 + kind(1); }",
    ),
    (
        "C_EVERYDAY_DEMOS",
        13,
        Language::C,
        "list<int> main() { return append(reverse({1, 2}), {length({4, 5, 6}), sum({3, 4}), strlen(\"\\t\\n\")}); }",
    ),
    (
        "C_EVERYDAY_DEMOS",
        14,
        Language::C,
        "int length(list<int> xs) { return 7; } int main() { return strlen(\"\\t\\n\") * 10 + length({1}); }",
    ),
    (
        "C_TYPEDEF_STDLIB_DEMOS",
        1,
        Language::C,
        "typedef list<char> string; int main() { string s = \"\\t\\n\"; return strlen(s); }",
    ),
    ("C_TYPEDEF_STDLIB_DEMOS", 10, Language::C, "nat main() { return (nat)min(7, 3) * 10 + (nat)max(7, 3); }"),
    ("C_TYPEDEF_STDLIB_DEMOS", 17, Language::C, "bool main() { return strcat(\"\\t\\n\", \"\\r\") == \"\\t\\n\\r\"; }"),
];

/// Each row `UNARY_TWINS` names overflows unary, and its twin gives the row's answer, or the one written below
/// if `Nat` subtraction stops at 0 in it. Every TM leg runs the twin to the reference's value, an rxML row and its
/// twin in both currying modes. λ is left out, since it has no field for a row to overflow.
///
/// Several rows answer `true`, so their answer does not show that a twin belongs to its row. Only reading the
/// two together does.
#[test]
fn rows_too_wide_for_unary_as_int_have_a_twin_it_runs() {
    for &(list, row, language, twin) in UNARY_TWINS {
        let (_, entries, _) =
            SWEPT.iter().find(|(name, ..)| *name == list).unwrap_or_else(|| panic!("`SWEPT` has no {list}"));
        let src = entries.get(row).unwrap_or_else(|| panic!("{list} has no row {row}"));
        for options in modes_of(language) {
            let entry = format!("{list} row {row}, {options:?}");
            // The answer is compared as text, in which an `Int` and a `Nat` of one value are the same.
            let answer = |src: &str| {
                let reference = run_with(language, options, src);
                assert!(reference.is_ok(), "{entry}: the reference gave {reference:?} on {src}");
                let prog = parsed_with(language, options, src, &reference);
                let (value, ty) = (reference.unwrap(), result_type(&prog).unwrap());
                let text = language.value_text(&value, &ty, 100).expect("a demo's value is short enough to print");
                (desugar(&prog), value, text)
            };
            let (core, _, want) = answer(src);
            let unary = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0;
            assert!(matches!(unary, TmRun::Overflow), "{entry}: unary gave {unary:?} on {src}");
            let (core, value, got) = answer(twin);
            // This row takes `b - a` below 0, where `Nat` subtraction stops, so its twin's answer is given here.
            let expected = if (list, row) == ("TAIL_CALL_CSE_DEMOS", 1) { "50" } else { want.as_str() };
            assert_eq!(got, expected, "{entry}: the row gives {want}, and its twin is {twin}");
            assert_tm_legs_match(&format!("{entry}: {twin}"), Ok(value), &core);
        }
    }
}

/// One program a swept list holds: its language, its options and its text.
struct Swept {
    list: &'static str,
    language: Language,
    options: Options,
    src: String,
}

/// Every program `SWEPT` holds, rxML twice over, in `SWEPT`'s order.
fn swept_programs() -> Vec<Swept> {
    let example = |stem: &str| {
        let path = format!("{}/../../web/src/examples/{stem}.rxt", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
    };
    let mut out = Vec::new();
    for &(list, entries, read) in SWEPT {
        for entry in entries {
            let (language, src) = match read {
                Read::Rxt => (Language::Redextape, (*entry).to_owned()),
                Read::C => (Language::C, (*entry).to_owned()),
                Read::Ml => (Language::Ml, (*entry).to_owned()),
                Read::RxtStem => (Language::Redextape, example(entry)),
                Read::MlStem => (Language::Ml, ml_example(entry)),
            };
            for options in modes_of(language) {
                out.push(Swept { list, language, options, src: src.clone() });
            }
        }
    }
    out
}

/// λ alone reads a `Demand`: every other leg runs what `tm`'s lowerings make, so a program must lower the
/// same with its `Demand`s and without them at every level, down to the node each instruction is billed to
/// and the ids `defunc` mints.
#[test]
fn a_demand_changes_no_strict_lowering() {
    let mut demanded = 0;
    for Swept { list, language, options, src } in swept_programs() {
        let core = desugar(&parsed_with(language, options, &src, &run_with(language, options, &src)));
        let plain = core.without_demands();
        demanded += usize::from(matches!(plain, std::borrow::Cow::Owned(_)));
        for level in [OptLevel::O0, OptLevel::O1, OptLevel::O2] {
            let config = OptConfig::for_level(level);
            let lowered = |core: &Core| format!("{:?}", lower_program_mapped_with(core, config));
            assert_eq!(lowered(&core), lowered(&plain), "{list} at {level:?}: {src}");
        }
    }
    assert!(demanded > 100, "only {demanded} swept programs hold a `Demand`");
}

/// What one leg of an optimized run came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Came {
    Value,
    Fault,
    /// A fault for `ArithFault::Overflow`, the one fault the symbolic machine halts on instead of spinning.
    OverflowFault,
    Capped,
    Overflow,
    TooLarge,
    /// Neither form lowers to rxm.
    Refused,
    /// The reference refuses the program before it runs.
    Static,
}

/// The legs `optimized_legs` runs, in its answer's order: rxm, then each machine kind in `MachineKind::ALL`'s
/// order, which `optimized_agrees_on_every_demo_list` checks.
const LEGS: [&str; 1 + MachineKind::ALL.len()] = ["rxm", "unary", "binary", "symbolic"];

/// Runs `src`'s optimized program on rxm and every TM and panics unless each leg gives the reference's
/// value or, on rxm, its fault text. A leg may stop short of the reference only where the program as
/// built stops short too, and never with another value. A faulting program's TMs get 20,000 steps.
fn optimized_legs(language: Language, options: Options, src: &str) -> [Came; LEGS.len()] {
    let reference = run_with(language, options, src);
    let want = match reference {
        Ok(ref v) => Ok(v.observable()),
        Err(RunError::Runtime(ref e)) => Err(e.message.clone()),
        Err(RunError::Static(_)) => return [Came::Static; LEGS.len()],
    };
    let prog = parsed_with(language, options, src, &reference);
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
    optimized_core_legs(src, &desugar(&prog), &ty, &want)
}

/// How a TM run ends: the value, read by the program's type, and the steps, or what stopped it short.
type TmEnd = Result<(Option<Value>, u64), Came>;

/// How `prog`, of type `ty`, ends on `kind`'s machine under `caps`, laid out with the `Call` frames `config`
/// picks. The symbolic machine has `RegTapes::Auto`'s register tapes and must be valid.
fn tm_end(src: &str, prog: &Program, config: OptConfig, kind: MachineKind, ty: &Ty, caps: TmCaps) -> TmEnd {
    match kind {
        MachineKind::Unary | MachineKind::Binary => {
            match run_tm_described_program_with(prog, config, char_encoding(kind), ty.clone(), caps) {
                Ok(d) => match &d.run {
                    TmRun::Ran { tapes } => Ok((decode_tape_ty_opaque(tapes, ty, &*d.header.encoding()), d.steps)),
                    TmRun::HitCap => Err(Came::Capped),
                    TmRun::Overflow => Err(Came::Overflow),
                    other => panic!("{src}: the {kind:?} TM ran to {other:?} under {config:?}"),
                },
                Err(TmRun::TooLarge) => Err(Came::TooLarge),
                Err(other) => panic!("{src}: the {kind:?} TM refused with {other:?} under {config:?}"),
            }
        }
        MachineKind::Symbolic => {
            assert_symbolic_machine_is_valid(src, prog, config, RegTapes::Auto);
            match run_symbolic_program_with(prog, config, RegTapes::Auto, caps).expect(AUTO_RESOLVES) {
                SymbolicRun::Ran { outcome, steps } => Ok((decode_rxm_ty_opaque(&outcome, ty), steps)),
                SymbolicRun::HitCap => Err(Came::Capped),
                SymbolicRun::Overflow => Err(Came::Overflow),
                SymbolicRun::TooLarge => Err(Came::TooLarge),
                SymbolicRun::LowerError(e) => panic!("{src}: the {kind:?} TM refused a program with {e:?}"),
            }
        }
    }
}

/// `optimized_legs` on `core`, of type `ty`, where `want` is the reference's value as `observable` gives it or
/// its fault's text, and `src` names the program in a failure.
fn optimized_core_legs(src: &str, core: &Core, ty: &Ty, want: &Result<Value, String>) -> [Came; LEGS.len()] {
    // A program refused as built may run optimized (known closures can lift the refusal), and then counts
    // as stopping short as built.
    let (built, optimized) =
        match (lower_program_as(core, RxmForm::AsBuilt), lower_program_as(core, RxmForm::Optimized)) {
            (Ok(built), Ok(optimized)) => (Some(built), optimized),
            (Err(_), Ok(optimized)) => (None, optimized),
            (Err(b), Err(o)) => {
                assert_eq!(o, b, "refused optimized with another error than as built: {src}");
                return [Came::Refused; LEGS.len()];
            }
            (b, o) => panic!("{src}: lowers as built and not optimized:\n  as built={b:?}\n  optimized={o:?}"),
        };
    let rxm = match run_rxm(&optimized, RXM_CAPS) {
        RxmRun::Ran(outcome) => {
            assert!(want.is_ok(), "optimized rxm ran where the reference faults: {src}");
            let got = decode_rxm_ty_opaque(&outcome, ty);
            assert_eq!(got.as_ref(), want.as_ref().ok(), "optimized rxm vs reference for: {src}");
            Came::Value
        }
        RxmRun::Fault(why) => {
            assert_eq!(Err(&why), want.as_ref(), "optimized rxm's fault vs reference for: {src}");
            if why == ArithFault::Overflow.to_string() { Came::OverflowFault } else { Came::Fault }
        }
        RxmRun::HitCap => {
            let built =
                built.as_ref().unwrap_or_else(|| panic!("optimized rxm caps on program refused as built: {src}"));
            let as_built = run_rxm(built, RXM_CAPS);
            assert_eq!(as_built, RxmRun::HitCap, "optimized rxm caps where the program as built does not: {src}");
            Came::Capped
        }
    };
    let caps = if want.is_ok() { TM_DEFAULT_CAPS } else { TmCaps { steps: 20_000, cells: 20_000 } };
    // What `kind`'s machine comes to on `prog` in `form`, any value it gives checked against the reference's.
    let came = |prog: &Program, form: RxmForm, kind: MachineKind| {
        let config = OptConfig::for_level(form.level());
        match tm_end(src, prog, config, kind, ty, caps) {
            Ok((got, _)) => {
                assert!(want.is_ok(), "the {form:?} {kind:?} TM halted where the reference faults: {src}");
                assert_eq!(got.as_ref(), want.as_ref().ok(), "{form:?} {kind:?} TM vs reference for: {src}");
                Came::Value
            }
            Err(short) => short,
        }
    };
    let mut legs = [rxm; LEGS.len()];
    for (leg, &kind) in legs.iter_mut().skip(1).zip(MachineKind::ALL) {
        *leg = came(&optimized, RxmForm::Optimized, kind);
        if *leg != Came::Value && want.is_ok() {
            let built = built.as_ref().unwrap_or_else(|| {
                panic!("the optimized {kind:?} TM came to {leg:?} on program refused as built: {src}")
            });
            assert_ne!(
                came(built, RxmForm::AsBuilt, kind),
                Came::Value,
                "the optimized {kind:?} TM came to {leg:?} where the program as built ran: {src}"
            );
        }
    }
    legs
}

/// Every list, optimized, agrees with the reference on rxm and every TM, and the outcomes the pass is
/// meant to move do move: a program that caps or overflows as built finishes optimized. The summary it
/// prints is what each list does optimized on each leg.
#[test]
fn optimized_agrees_on_every_demo_list() {
    assert_eq!(&LEGS[1..], MachineKind::NAMES, "`LEGS` must name rxm and then every machine kind in order");
    let mut seen: std::collections::BTreeMap<(&str, &str), std::collections::BTreeMap<Came, usize>> =
        std::collections::BTreeMap::new();
    let mut order: Vec<&str> = Vec::new();
    for program in swept_programs() {
        if order.last() != Some(&program.list) {
            order.push(program.list);
        }
        let legs = optimized_legs(program.language, program.options, &program.src);
        for (leg, came) in LEGS.iter().zip(legs) {
            *seen.entry((program.list, leg)).or_default().entry(came).or_default() += 1;
        }
    }
    for list in &order {
        let legs: Vec<String> = LEGS.iter().map(|leg| format!("{leg} {:?}", seen[&(*list, *leg)])).collect();
        eprintln!("{list}: {}", legs.join("; "));
    }
    let only = |list: &'static str, leg: &'static str, want: &[(Came, usize)]| {
        let got: Vec<(Came, usize)> = seen[&(list, leg)].iter().map(|(c, n)| (*c, *n)).collect();
        assert_eq!(got, want, "{list} on {leg}");
    };
    only("MATCH_ENUM_UNARY_CAPPED_DEMOS", "unary", &[(Came::Value, MATCH_ENUM_UNARY_CAPPED_DEMOS.len())]);
    only("STRING_METHOD_UNARY_CAPPED_DEMOS", "unary", &[(Came::Value, STRING_METHOD_UNARY_CAPPED_DEMOS.len())]);
    only("ML_TM_CAPPED", "unary", &[(Came::Value, 2 * ML_TM_CAPPED.len())]);
    only("ML_TM_CAPPED", "binary", &[(Came::Value, 2 * ML_TM_CAPPED.len())]);
    only("STRING_OP_WIDE_DEMOS", "binary", &[(Came::Value, 1), (Came::Overflow, 1)]);
    // The symbolic machine has no field to overflow and finishes every swept program rxm finishes, so it
    // comes to rxm's outcome on every list. An integer overflow halts it in `overflow`, and any other fault
    // spins to its cap as a fault does on every TM.
    for list in &order {
        let mut want: std::collections::BTreeMap<Came, usize> = std::collections::BTreeMap::new();
        for (&came, &n) in &seen[&(*list, "rxm")] {
            let symbolic = match came {
                Came::Fault => Came::Capped,
                Came::OverflowFault => Came::Overflow,
                Came::Value | Came::Capped | Came::Overflow | Came::TooLarge | Came::Refused | Came::Static => came,
            };
            *want.entry(symbolic).or_default() += n;
        }
        assert_eq!(seen[&(*list, "symbolic")], want, "{list} on symbolic");
    }
    // Refused as built, a nested function used as a value where its extra is rebound: optimized, `known_closures`
    // calls the known closure directly, with the value it read.
    let src = "fn ap(f, v) { f(v) } fn p(n) { fn g(x) { x + n } let n = 100; ap(g, 1) } p(5)";
    let core = core_of(src);
    assert!(lower_program(&core).is_err(), "{src}");
    let RxmRun::Ran(outcome) = run_rxm(&lower_program_as(&core, RxmForm::Optimized).unwrap(), RXM_CAPS) else {
        panic!("{src}")
    };
    assert_eq!(decode_rxm_ty_opaque(&outcome, &Ty::Int), Some(Value::Int(6)), "{src}");
    // Refused as built, `f` used as a value: optimized, `inline` copies `f` into the closure that calls it, and no
    // known closure is involved.
    let src = "let mut c = 1; fn f(x) { x + c } [1, 2].map(|x| { c = c + 1; f(x) }).sum()";
    assert_eq!(run(src).unwrap(), Value::Int(8), "{src}");
    let core = core_of(src);
    assert!(lower_program(&core).is_err(), "{src}");
    assert!(redextape_core::tm::known_closures::rewrite(&core).is_none(), "{src}");
    let RxmRun::Ran(outcome) = run_rxm(&lower_program_as(&core, RxmForm::Optimized).unwrap(), RXM_CAPS) else {
        panic!("{src}")
    };
    assert_eq!(decode_rxm_ty_opaque(&outcome, &Ty::Int), Some(Value::Int(8)), "{src}");
}

/// `O1`, each pass alone over `O0` and each pass left out of `O2` agree with the reference on rxm over
/// every swept program, as `optimized_agrees_on_every_demo_list` holds `O2` to, and `live-frames` alone
/// does on the binary and symbolic TMs. A run may stop short only where the program as built does. Neither
/// `O1` nor any of its passes alone adds an instruction, nor they or `tco` alone a register; `cse` alone
/// finds nothing as built, where each operand is lowered into a register of its own, and `cycle-copies`
/// finds nothing without `tco`. `O2` with and without `live-frames` lower to the same rxm program: the copy check reads
/// the frames, but no swept program's copies fit one layout's machine and not the other's.
#[test]
fn every_pass_alone_and_left_out_agrees_with_the_reference() {
    // `(name, config, whether it may add an instruction, whether it may use more registers)`
    let mut configs = vec![(String::from("O1"), OptConfig::for_level(OptLevel::O1), false, false)];
    for pass in OptPass::ALL {
        let mut alone = OptConfig::default();
        alone.enable(pass);
        let mut left_out = OptConfig::for_level(OptLevel::O2);
        left_out.disable(pass);
        let o2 = pass.level() == OptLevel::O2;
        // `live-frames` alone rewrites no rxm, so it lowers as built; it runs on two TMs below.
        if pass != OptPass::LiveFrames {
            configs.push((format!("{} alone", pass.name()), alone, o2, o2 && pass != OptPass::Tco));
        }
        configs.push((format!("O2 without {}", pass.name()), left_out, true, true));
    }
    let mut full_bank = OptConfig::for_level(OptLevel::O2);
    full_bank.disable(OptPass::LiveFrames);
    // Each finds nothing alone: `cse` needs `copy-prop`'s forwarded operands, `cycle-copies` copies for `tco`.
    let noops = [OptPass::Cse, OptPass::CycleCopies].map(|pass| {
        let mut alone = OptConfig::default();
        alone.enable(pass);
        (pass, alone)
    });
    let mut live_frames = OptConfig::default();
    live_frames.enable(OptPass::LiveFrames);
    let tm_kinds = [MachineKind::Binary, MachineKind::Symbolic];
    let (mut rxm_runs, mut tm_runs) = (0, [0; 2]);
    for program in swept_programs() {
        let src = &program.src;
        let reference = run_with(program.language, program.options, src);
        let want = match reference {
            Ok(ref v) => Ok(v.observable()),
            Err(RunError::Runtime(ref e)) => Err(e.message.clone()),
            Err(RunError::Static(_)) => continue,
        };
        let prog = parsed_with(program.language, program.options, src, &reference);
        let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
        let core = desugar(&prog);
        let built = lower_program(&core);
        if let Ok(built) = &built {
            for (pass, alone) in noops {
                assert_eq!(&lower_program_with(&core, alone).unwrap(), built, "{} alone: {src}", pass.name());
            }
        }
        assert_eq!(
            lower_program_with(&core, OptConfig::for_level(OptLevel::O2)).ok(),
            lower_program_with(&core, full_bank).ok(),
            "O2 with and without live-frames lower differently: {src}"
        );
        let built_caps = || built.as_ref().is_ok_and(|b| run_rxm(b, RXM_CAPS) == RxmRun::HitCap);
        for (name, config, may_grow, may_widen) in &configs {
            let lowered = match (&built, lower_program_with(&core, *config)) {
                (_, Ok(lowered)) => lowered,
                (Err(b), Err(o)) => {
                    assert_eq!(&o, b, "{name}: refused with another error than as built: {src}");
                    continue;
                }
                (Ok(_), Err(o)) => panic!("{name}: lowers as built and not under the config, {o:?}: {src}"),
            };
            if let Ok(built) = &built {
                assert!(*may_grow || lowered.code.len() <= built.code.len(), "{name} adds instructions: {src}");
                let slots = |p: &Program| redextape_core::tm::n_slots_of(p);
                assert!(*may_widen || slots(&lowered) <= slots(built), "{name} uses more registers: {src}");
            }
            match run_rxm(&lowered, RXM_CAPS) {
                RxmRun::Ran(outcome) => {
                    assert!(want.is_ok(), "{name} ran on rxm where the reference faults: {src}");
                    let got = decode_rxm_ty_opaque(&outcome, &ty);
                    assert_eq!(got.as_ref(), want.as_ref().ok(), "{name} on rxm vs reference for: {src}");
                }
                RxmRun::Fault(why) => assert_eq!(Err(&why), want.as_ref(), "{name}'s fault vs reference for: {src}"),
                RxmRun::HitCap => {
                    assert!(built_caps(), "{name} caps on rxm where the program as built does not: {src}")
                }
            }
            rxm_runs += 1;
        }
        let Ok(built) = &built else { continue };
        if !built.code.iter().any(|i| matches!(i, Instr::Call(_))) {
            continue;
        }
        let caps = if want.is_ok() { TM_DEFAULT_CAPS } else { TmCaps { steps: 20_000, cells: 20_000 } };
        for (runs, kind) in tm_runs.iter_mut().zip(tm_kinds) {
            match tm_end(src, built, live_frames, kind, &ty, caps) {
                Ok((got, _)) => {
                    assert!(
                        want.is_ok(),
                        "live-frames alone, the {kind:?} TM halted where the reference faults: {src}"
                    );
                    assert_eq!(got.as_ref(), want.as_ref().ok(), "live-frames alone, {kind:?} vs reference for: {src}");
                }
                Err(_) => assert!(
                    tm_end(src, built, OptConfig::default(), kind, &ty, caps).is_err(),
                    "live-frames alone stops short on the {kind:?} TM where full-bank frames run: {src}"
                ),
            }
            *runs += 1;
        }
    }
    let tm_runs: Vec<_> = tm_kinds.iter().map(|k| k.name()).zip(tm_runs).collect();
    eprintln!("{rxm_runs} rxm runs over {} configs, {tm_runs:?} TM runs with live-frames alone", configs.len());
    assert!(rxm_runs > 10_000 && tm_runs.iter().all(|&(_, n)| n > 100), "{rxm_runs} rxm runs, {tm_runs:?} TM runs");
}

/// `O1`, `O2`, each pass alone over `O0` and each pass left out of `O2` agree with the reference on every TM
/// over every swept program, each machine laid out with its config's frames, as
/// `every_pass_alone_and_left_out_agrees_with_the_reference` holds them to on rxm. A run may stop short only
/// where the program as built stops short too. `O1`, each `O1` pass alone, `O2` with its live-`Loc` frames
/// and `O2` without `live-frames` take no more steps than as built: the program as built is held to one step
/// fewer than the config's run took, each at its own fitted width, and must not end. `copy-prop` alone is
/// held only to 5% more on the symbolic machine where registers share a tape: a forwarded copy's reads move
/// to another register, which can cost a walk along that tape, and change which registers share it.
#[test]
#[ignore = "slow tier: every pass config on every TM over every swept program"]
fn every_pass_alone_and_left_out_agrees_on_the_tms() {
    // `(name, config, whether it may take more steps than as built)`
    let mut configs = vec![
        (String::from("O1"), OptConfig::for_level(OptLevel::O1), false),
        (String::from("O2"), OptConfig::for_level(OptLevel::O2), false),
    ];
    for pass in OptPass::ALL {
        let mut alone = OptConfig::default();
        alone.enable(pass);
        let mut left_out = OptConfig::for_level(OptLevel::O2);
        left_out.disable(pass);
        configs.push((format!("{} alone", pass.name()), alone, pass.level() == OptLevel::O2));
        configs.push((format!("O2 without {}", pass.name()), left_out, pass != OptPass::LiveFrames));
    }
    let mut copy_prop = OptConfig::default();
    copy_prop.enable(OptPass::CopyProp);
    let shares_a_tape = |built: &Program| {
        let lowering = lower_symbolic_for(built, OptConfig::default(), RegTapes::Auto).expect(AUTO_RESOLVES);
        let machine = lowering.expect("under the state ceiling").machine;
        machine.tapes.iter().any(|role| matches!(role, TapeRole::Shared(_)))
    };
    // The machines run and those held to the steps as built, for each kind.
    let (mut runs, mut held) = ([0; MachineKind::ALL.len()], [0; MachineKind::ALL.len()]);
    let mut slower = 0;
    for program in swept_programs() {
        let src = &program.src;
        let reference = run_with(program.language, program.options, src);
        let want = match reference {
            Ok(ref v) => Ok(v.observable()),
            Err(RunError::Runtime(ref e)) => Err(e.message.clone()),
            Err(RunError::Static(_)) => continue,
        };
        let prog = parsed_with(program.language, program.options, src, &reference);
        let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
        let core = desugar(&prog);
        let built = lower_program(&core).ok();
        // A faulting program's machine spins on the fault, so it gets 20,000 steps.
        let caps = if want.is_ok() { TM_DEFAULT_CAPS } else { TmCaps { steps: 20_000, cells: 20_000 } };
        // Each machine once: configs that lower to the same program in the same frames share a run.
        let mut seen: Vec<(Program, bool, MachineKind, TmEnd)> = Vec::new();
        for (name, config, may_slow) in &configs {
            let Ok(lowered) = lower_program_with(&core, *config) else { continue };
            let live = config.is_enabled(OptPass::LiveFrames);
            for ((runs, held), &kind) in runs.iter_mut().zip(&mut held).zip(MachineKind::ALL) {
                let known = seen.iter().position(|(p, l, k, _)| *p == lowered && *l == live && *k == kind);
                let at = known.unwrap_or_else(|| {
                    let end = tm_end(src, &lowered, *config, kind, &ty, caps);
                    seen.push((lowered.clone(), live, kind, end));
                    seen.len() - 1
                });
                let end = &seen[at].3;
                *runs += usize::from(known.is_none());
                if let Ok((got, _)) = end {
                    assert!(want.is_ok(), "{name}: the {kind:?} TM halted where the reference faults: {src}");
                    assert_eq!(got.as_ref(), want.as_ref().ok(), "{name} on the {kind:?} TM vs reference for: {src}");
                }
                let Some(built) = &built else { continue };
                let as_built = |caps| tm_end(src, built, OptConfig::default(), kind, &ty, caps);
                match end {
                    Ok((_, steps)) if want.is_ok() && !may_slow && lowered != *built => {
                        let before = as_built(TmCaps { steps: steps - 1, ..TM_DEFAULT_CAPS });
                        if kind == MachineKind::Symbolic && *config == copy_prop && shares_a_tape(built) {
                            if let Ok((_, before)) = before {
                                slower += 1;
                                assert!(
                                    steps * 100 <= before * 105,
                                    "{name}: {steps} steps on the {kind:?} TM, over 5% more than the {before} as built: {src}"
                                );
                            }
                            continue;
                        }
                        assert!(
                            before.is_err(),
                            "{name}: the {kind:?} TM as built ends in fewer than {steps} steps: {src}"
                        );
                        *held += 1;
                    }
                    Ok(_) => {}
                    Err(_) => {
                        let before = as_built(caps);
                        assert!(before.is_err(), "{name} stops short on the {kind:?} TM where as built it ends: {src}");
                    }
                }
            }
        }
    }
    let tally: Vec<_> = MachineKind::NAMES.iter().zip(runs.into_iter().zip(held)).collect();
    eprintln!("(runs, held to the steps as built) over {} configs: {tally:?}; {slower} slower", configs.len());
    assert!(tally.iter().all(|&(_, (runs, held))| runs > 10_000 && held > 1_000), "{tally:?}");
    assert!(
        slower > 0,
        "`copy-prop` alone costs no step where registers share a tape, so hold it as every other config is"
    );
}

/// `SWEPT` names every `&[&str]` constant in this file, each once, so a list added later is swept too,
/// save `MUTUAL_TAIL_CALL_DEMOS`, which runs past the stack cap and so only where its own test runs it.
#[test]
fn every_demo_list_is_swept() {
    let own = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/three_way_oracle.rs")).unwrap();
    let mut declared: Vec<&str> = own
        .lines()
        .filter_map(|line| line.strip_prefix("const "))
        .filter_map(|rest| rest.split_once(": &[&str]"))
        .map(|(name, _)| name)
        .filter(|&name| name != "MUTUAL_TAIL_CALL_DEMOS")
        .collect();
    declared.sort_unstable();
    let mut swept: Vec<&str> = SWEPT.iter().map(|row| row.0).collect();
    swept.sort_unstable();
    assert!(declared.len() > 50, "found only {declared:?}");
    assert_eq!(swept, declared);
}

/// The pass shortens every optimized demo and keeps the values and faults they are there for, and the
/// dead list no longer takes heap.
#[test]
fn optimize_demos_keep_their_values_and_faults() {
    let want = [7, 21, 21, 4, 8, 26, 9, 7];
    assert_eq!(OPTIMIZE_DEMOS.len(), want.len());
    for (src, want) in OPTIMIZE_DEMOS.iter().zip(want) {
        assert_eq!(run(src).ok(), Some(Value::Int(want)), "{src}");
        let core = desugar(&parsed(Language::Redextape, src, &run(src)));
        let [built, optimized] =
            [RxmForm::AsBuilt, RxmForm::Optimized].map(|form| lower_program_as(&core, form).unwrap());
        assert!(optimized.code.len() < built.code.len(), "the pass removed nothing from {src}");
        let ty = Ty::Int;
        for form in [RxmForm::AsBuilt, RxmForm::Optimized] {
            let RxmRun::Ran(outcome) = run_rxm(&lower_program_as(&core, form).unwrap(), RXM_CAPS) else {
                panic!("{src} ({form:?}) gave no value")
            };
            assert_eq!(decode_rxm_ty_opaque(&outcome, &ty), Some(Value::Int(want)), "{src} ({form:?})");
            if *src == "let xs = [1, 2, 3]; 7" {
                let cells = if form == RxmForm::AsBuilt { 3 } else { 0 };
                assert_eq!(outcome.heap.len(), cells, "{src} ({form:?})");
            }
        }
    }
    let caps = TmCaps { steps: 20_000, cells: 20_000 };
    for (src, message) in OPTIMIZE_FAULT_DEMOS.iter().zip(["head of empty list", "division by zero"]) {
        let reference = run(src);
        assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message == message), "{src}: {reference:?}");
        let core = desugar(&parsed(Language::Redextape, src, &reference));
        let optimized = lower_program_as(&core, RxmForm::Optimized).unwrap();
        assert_eq!(run_rxm(&optimized, RXM_CAPS), RxmRun::Fault(message.to_owned()), "{src}");
        for &kind in MachineKind::ALL {
            let (spins, run) = match kind {
                MachineKind::Unary | MachineKind::Binary => {
                    let run =
                        run_tm_described_program_as(&optimized, RxmForm::Optimized, char_encoding(kind), Ty::Nat, caps)
                            .unwrap()
                            .run;
                    (matches!(run, TmRun::HitCap), format!("{run:?}"))
                }
                MachineKind::Symbolic => {
                    let config = OptConfig::for_level(OptLevel::O2);
                    let run = run_symbolic_program_with(&optimized, config, RegTapes::Auto, caps).expect(AUTO_RESOLVES);
                    (matches!(run, SymbolicRun::HitCap), format!("{run:?}"))
                }
            };
            assert!(spins, "{src} on the {kind:?} TM: {run}");
        }
        assert!(matches!(run_lambda(&core, 20_000), LambdaRun::HitCap), "λ gave a value: {src}");
    }
}

/// A self tail call no longer grows the stack, so a loop past `RXM_CAPS`' stack runs optimized; one
/// that never ends caps in both forms. `redextape-native`'s oracles run the same two natively.
#[test]
fn optimized_self_tail_calls_run_past_the_stack_cap_on_rxm() {
    let go = "fn go(n, acc) { if n == 0 { acc } else { go(n - 1, acc + 1) } } go(150000, 0)";
    let core = desugar(&parsed(Language::Redextape, go, &Ok(Value::Int(150_000))));
    assert_eq!(run_rxm(&lower_program_as(&core, RxmForm::AsBuilt).unwrap(), RXM_CAPS), RxmRun::HitCap);
    let RxmRun::Ran(outcome) = run_rxm(&lower_program_as(&core, RxmForm::Optimized).unwrap(), RXM_CAPS) else {
        panic!("the optimized loop gave no value")
    };
    assert_eq!(decode_rxm_ty_opaque(&outcome, &Ty::Int), Some(Value::Int(150_000)));
    let spin = "fn spin(n) { spin(n) } spin(0)";
    let core = desugar(&parsed(Language::Redextape, spin, &Ok(Value::Int(0))));
    for form in [RxmForm::AsBuilt, RxmForm::Optimized] {
        assert_eq!(run_rxm(&lower_program_as(&core, form).unwrap(), RXM_CAPS), RxmRun::HitCap, "{form:?}");
    }
}

/// The native oracles copy both optimized lists.
#[test]
fn optimize_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("OPTIMIZE_DEMOS", OPTIMIZE_DEMOS.len()),
        ("OPTIMIZE_FAULT_DEMOS", OPTIMIZE_FAULT_DEMOS.len()),
    ]);
}

/// The constant-folding demos agree on every leg as built, and optimized keep their values on rxm, the
/// two constant expressions folding to an `li` and a `halt`. The fault demos fault on rxm in both forms
/// with the reference's text, and every optimized TM spins.
#[test]
fn const_fold_demos_keep_their_values_and_faults() {
    let ints = [2, 5, 18, 17, 42, 7, 51, 41].map(Value::Int);
    let nats = [7, 5, 18, 17, 42, 60, 41].map(Value::Nat);
    let want: Vec<Value> = ints.into_iter().chain(nats).collect();
    assert_eq!(CONST_FOLD_DEMOS.len(), want.len());
    for (src, want) in CONST_FOLD_DEMOS.iter().zip(want) {
        assert_eq!(run(src).ok().as_ref(), Some(&want), "{src}");
        // A unary field holds an `Int` up to 31 and a `Nat` up to 63.
        if matches!(want, Value::Int(v) if v > 31) {
            assert_three_way_unary_overflow(src);
        } else {
            assert_three_way(src);
        }
        let core = desugar(&parsed(Language::Redextape, src, &run(src)));
        let optimized = lower_program_as(&core, RxmForm::Optimized).unwrap();
        let RxmRun::Ran(outcome) = run_rxm(&optimized, RXM_CAPS) else { panic!("{src} gave no value optimized") };
        let ty = if matches!(want, Value::Int(_)) { Ty::Int } else { Ty::Nat };
        assert_eq!(decode_rxm_ty_opaque(&outcome, &ty), Some(want), "{src}");
        let built = lower_program(&core).unwrap();
        assert!(optimized.code.len() < built.code.len(), "the pass removed nothing from {src}");
    }
    let (rr, nats) = (Reg::Rr, &CONST_FOLD_DEMOS[8..]);
    for (src, want) in CONST_FOLD_DEMOS
        .iter()
        .zip([Instr::LiInt(rr, 2), Instr::LiInt(rr, 5)])
        .chain(nats.iter().zip([Instr::Li(rr, 7), Instr::Li(rr, 5)]))
    {
        let core = desugar(&parsed(Language::Redextape, src, &run(src)));
        let optimized = lower_program_as(&core, RxmForm::Optimized).unwrap();
        assert_eq!(optimized.code, vec![want, Instr::Halt], "{src}");
    }
    let caps = TmCaps { steps: 20_000, cells: 20_000 };
    let messages = [
        "division by zero",
        "remainder by zero",
        "division by zero",
        "division by zero",
        "division by zero",
        "division by zero",
        "division by zero",
        "remainder by zero",
        "remainder by zero",
        "division by zero",
        "remainder by zero",
    ];
    // The `Int` rows, then the same on `Nat`.
    assert_eq!(CONST_FOLD_FAULT_DEMOS.len(), 2 * messages.len());
    for (src, message) in CONST_FOLD_FAULT_DEMOS.iter().zip(messages.iter().cycle().copied()) {
        let reference = run(src);
        assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message == message), "{src}: {reference:?}");
        let core = desugar(&parsed(Language::Redextape, src, &reference));
        for form in [RxmForm::AsBuilt, RxmForm::Optimized] {
            let prog = lower_program_as(&core, form).unwrap();
            assert_eq!(run_rxm(&prog, RXM_CAPS), RxmRun::Fault(message.to_owned()), "{src} ({form:?})");
        }
        let optimized = lower_program_as(&core, RxmForm::Optimized).unwrap();
        for &kind in MachineKind::ALL {
            let end = tm_end(src, &optimized, OptConfig::default(), kind, &Ty::Nat, caps);
            assert_eq!(end, Err(Came::Capped), "{src} on the {kind:?} TM");
        }
    }
}

/// The native oracles copy both constant-folding lists.
#[test]
fn const_fold_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("CONST_FOLD_DEMOS", CONST_FOLD_DEMOS.len()),
        ("CONST_FOLD_FAULT_DEMOS", CONST_FOLD_FAULT_DEMOS.len()),
    ]);
}

/// Programs for the tail-call and common-subexpression rewrites: a sum written both ways round, `a - b`
/// beside `b - a`, `x + b` after `x = x + b`, a repeated `is_empty`, a helper only one function
/// tail-calls, cycles of two and three functions each also called from outside, a tail call passing more
/// arguments than its caller took, and mutable locals beside an addition. Inlined and folded, most become
/// one `li`, so five repeat in recursive functions, `is_empty` twice in one block; then `>`, `<`, `>=` and
/// `<=` of one pair in one block, a five-function cycle entered four times at its last member, two cycles
/// whose copies would hold more `/` and `%` or `*` than the TMs take, and two whose bodies call `h`, which
/// no copy may repeat. The native oracles copy this list.
const TAIL_CALL_CSE_DEMOS: &[&str] = &[
    "fn f(a, b) { (a + b) * (b + a) } f(3, 4)",
    "fn f(a, b) { let x = a - b; let y = b - a; x * 10 + y } f(7, 2)",
    "fn f(a, b) { let mut x = a; x = x + b; let y = x + b; y } f(3, 4)",
    "fn f(xs) { if is_empty(xs) { 1 } else if is_empty(xs) { 2 } else { head(xs) } } f([5])",
    "fn bump(x) { let a = x + 1; let b = x + 1; a + b } fn step(n) { bump(n * 2) } step(3)",
    "fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } } \
     fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } } is_even(4) && is_odd(5)",
    "fn r0(n) { if n == 0 { 0 } else { r1(n - 1) } } fn r1(n) { if n == 0 { 1 } else { r2(n - 1) } } \
     fn r2(n) { if n == 0 { 2 } else { r0(n - 1) } } r0(7) * 100 + r1(7) * 10 + r2(7)",
    "fn f(a) { g(a, a + 1) } fn g(x, y) { x * 10 + y } f(3)",
    "fn box_pair(x) { let mut a = x; let mut b = x; a = a + 1; a * 10 + b } box_pair(4)",
    "fn f(a, b) { if a > 2 { f(a - 1, b) } else { (a + b) * (b + a) } } f(3, 1)",
    "fn f(a, b) { if a > 6 { f(a - 1, b) } else { let x = a - b; let y = b - a; x * 10 + y } } f(7, 2)",
    "fn f(xs, n) { if n > 0 { f(xs, n - 1) } else { let a = is_empty(xs); let b = is_empty(xs); \
     if a { 1 } else if b { 2 } else { 3 } } } f([5], 1)",
    "fn bump(x) { if x > 9 { bump(x - 1) } else { let a = x + 1; let b = x + 1; a + b } } \
     fn step(n) { if n > 3 { step(n - 1) } else { bump(n * 2) } } step(4)",
    "fn f(a) { if a > 3 { f(a - 1) } else { g(a, a + 1) } } fn g(x, y) { if x > 9 { g(x - 1, y) } else { x * 10 + y } } f(4)",
    "fn f(x, y) { if x > 5 { f(x - 1, y) } else { let a = x > y; let b = x < y; let c = x >= y; let d = x <= y; \
     (if a { 1 } else { 0 }) + (if b { 2 } else { 0 }) + (if c { 4 } else { 0 }) + (if d { 8 } else { 0 }) } } f(6, 9)",
    "fn r0(n) { if n == 0 { 0 } else { r1(n - 1) } } fn r1(n) { if n == 0 { 1 } else { r2(n - 1) } } \
     fn r2(n) { if n == 0 { 2 } else { r3(n - 1) } } fn r3(n) { if n == 0 { 3 } else { r4(n - 1) } } \
     fn r4(n) { if n == 0 { 4 } else { r0(n - 1) } } r0(0) + r4(0) + r4(0) + r4(0) + r4(0)",
    "fn a(n, x) { if n == 0 { x / 2 + x / 3 + x % 4 + x / 5 + x % 6 + x / 7 } else { b(n - 1, x) } } \
     fn b(n, x) { if n == 0 { x % 2 + x / 4 + x % 5 + x / 6 + x % 7 } else { a(n - 1, x) } } a(1, 30) + b(1, 30)",
    "fn a(n, x) { if n == 0 { x * 2 + x * 3 + x * 4 + x * 5 + x * 6 + x * 7 + x * 8 + x * 9 + x * 10 } \
     else { b(n - 1, x) } } fn b(n, x) { if n == 0 { x * 2 + x * 3 + x * 4 + x * 5 + x * 6 + x * 7 + x * 8 + x * 9 } \
     else { a(n - 1, x) } } a(1, 1) + b(1, 0)",
    "fn h(x) { if x > 9 { h(x - 1) } else { x } } fn a(n) { if n == 0 { 0 } else { b(n - 1) } } \
     fn b(n) { if n == 0 { h(1) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) } else { a(n - 1) } } a(0) + b(0)",
    "fn h(x) { if x > 9 { h(x - 1) } else { x } } fn a(n) { if n == 0 { 0 } else { b(n - 1) } } \
     fn b(n) { if n == 0 { h(1) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + h(0) + \
     h(0) + h(0) + h(0) } else { a(n - 1) } } a(0) + b(0) + b(0) + b(0)",
    // On `Nat`, whose repeated `+` or `-` is merged; an `Int`'s can fault, so it is not.
    "fn f(a: Nat, b) { let mut x = a; x = x + b; let y = x + b; y } f(3, 4)",
    "fn f(a: Nat, b) { if a > 2 { f(a - 1, b) } else { (a + b) * (b + a) } } f(3, 1)",
    "fn f(a: Nat, b) { if a > 6 { f(a - 1, b) } else { let x = a - b; let y = b - a; x * 10 + y } } f(7, 2)",
    "fn bump(x: Nat) { if x > 9 { bump(x - 1) } else { let a = x + 1; let b = x + 1; a + b } } \
     fn step(n) { if n > 3 { step(n - 1) } else { bump(n * 2) } } step(4)",
    "fn f(x: Nat, y) { if x > 5 { f(x - 1, y) } else { let a = x > y; let b = x < y; let c = x >= y; let d = x <= y; \
     (if a { 1 } else { 0 }) + (if b { 2 } else { 0 }) + (if c { 4 } else { 0 }) + (if d { 8 } else { 0 }) } } f(6, 9)",
];

/// A division repeated on the same registers, on `Int` and on `Nat`, which faults at the first, as the
/// reference does, and a `head(nil)` inside the copy of a cycle that `b(1, nil)` enters, ahead of a
/// `7 / 0`. The native oracles copy this list too.
const TAIL_CALL_CSE_FAULT_DEMOS: &[&str] = &[
    "fn f(a, b) { let x = a / b; let y = a / b; x + y } f(1, 0)",
    "fn f(a: Nat, b) { let x = a / b; let y = a / b; x + y } f(1, 0)",
    "fn a(n, xs) { if n == 0 { head(xs) } else { b(n - 1, xs) } } \
     fn b(n, xs) { if n == 0 { 1 / n } else { a(n - 1, xs) } } a(2, [5]) + b(1, nil) + 7 / 0",
];

#[test]
fn tail_call_cse_demos_run_to_their_values() {
    let (int, nat) = (Value::Int, Value::Nat);
    let want = [
        int(49),
        int(45),
        int(11),
        int(5),
        int(14),
        Value::Bool(true),
        int(120),
        int(34),
        int(54),
        int(9),
        int(36),
        int(3),
        int(14),
        int(34),
        int(10),
        int(16),
        int(51),
        int(44),
        int(1),
        int(3),
        nat(11),
        nat(9),
        nat(40),
        nat(14),
        int(10),
    ];
    assert_eq!(TAIL_CALL_CSE_DEMOS.len(), want.len());
    for (k, (src, want)) in TAIL_CALL_CSE_DEMOS.iter().zip(want).enumerate() {
        assert_eq!(run(src).ok(), Some(want.clone()), "{src}");
        // 120 is wider than the unary leg's fitted field, and the sixteen calls of `h` run the unary leg
        // past the three-way caps.
        if want == int(120) {
            assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
        } else if k == 19 {
            assert_unary_stops(src, |t| matches!(t, TmRun::HitCap), "HitCap");
        } else if matches!(k, 0 | 1 | 7 | 8 | 10 | 13 | 16 | 17) {
            assert_three_way_unary_overflow(src);
        } else {
            assert_three_way(src);
        }
    }
    let faults = ["division by zero", "division by zero", "empty list"];
    assert_eq!(TAIL_CALL_CSE_FAULT_DEMOS.len(), faults.len());
    for (src, fault) in TAIL_CALL_CSE_FAULT_DEMOS.iter().zip(faults) {
        let reference = run(src);
        let Err(RunError::Runtime(e)) = &reference else { panic!("{src} gave {reference:?}") };
        assert!(e.message.contains(fault), "{src}: {}", e.message);
        let core = desugar(&parsed(Language::Redextape, src, &reference));
        for form in [RxmForm::AsBuilt, RxmForm::Optimized] {
            let got = run_rxm(&lower_program_as(&core, form).unwrap(), RXM_CAPS);
            assert_eq!(got, RxmRun::Fault(e.message.clone()), "{src} ({form:?})");
        }
    }
    // The `head(nil)` faults in the copy, which starts at the first label named after another.
    let optimized = lower_program_as(&core_of(TAIL_CALL_CSE_FAULT_DEMOS[2]), RxmForm::Optimized).unwrap();
    let names: BTreeSet<&str> = optimized.labels.iter().map(|(l, _)| l.as_str()).collect();
    let named_after =
        |l: &str| l.rsplit_once('.').is_some_and(|(stem, k)| names.contains(stem) && k.parse::<u32>().is_ok());
    let copy = optimized.labels.iter().filter(|(l, _)| named_after(l)).map(|(_, at)| *at).min().expect("a copy");
    let mut cursor = RxmCursor::new(&optimized, RXM_CAPS);
    for _ in cursor.by_ref() {}
    assert!(matches!(cursor.status(), Some(RxmStatus::Faulted(_))), "{:?}", cursor.status());
    assert!(cursor.pc() >= copy, "faulted at {} ahead of the copy at {copy}", cursor.pc());
}

/// Functions that tail-call each other no longer grow the stack, so a run past `RXM_CAPS`' stack ends
/// optimized, whether the cycle has one way in or is called at two of its functions; a cycle that never
/// ends caps in both forms. `redextape-native`'s oracles run the same three natively.
#[test]
fn optimized_mutual_tail_calls_run_past_the_stack_cap_on_rxm() {
    for (src, form, want) in mutual_tail_call_cases() {
        let core = core_of(src);
        let got = run_rxm(&lower_program_as(&core, form).unwrap(), RXM_CAPS);
        match want {
            Some(want) => {
                let RxmRun::Ran(outcome) = got else { panic!("{src} ({form:?}) gave {got:?}") };
                assert_eq!(decode_rxm_ty_opaque(&outcome, &Ty::Bool), Some(Value::Bool(want)), "{src} ({form:?})");
            }
            None => assert_eq!(got, RxmRun::HitCap, "{src} ({form:?})"),
        }
    }
}

/// Two functions that tail-call each other past the stack cap, entered at one of them and at both, and two
/// that tail-call each other forever. `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy
/// this list; see `tail_call_cse_demos_stay_synced_with_every_copy`.
const MUTUAL_TAIL_CALL_DEMOS: &[&str] = &[
    "fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } } \
     fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } } is_even(150000)",
    "fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } } \
     fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } } is_even(150000) && is_odd(150001)",
    "fn a(n) { b(n) } fn b(n) { a(n) } a(0)",
];

/// `optimized_mutual_tail_calls_run_past_the_stack_cap_on_rxm`'s programs, each in each form with the
/// `bool` it gives, `None` where it caps.
fn mutual_tail_call_cases() -> Vec<(&'static str, RxmForm, Option<bool>)> {
    let mut out = Vec::new();
    for (k, &src) in MUTUAL_TAIL_CALL_DEMOS.iter().enumerate() {
        // The last never ends.
        let ends = k + 1 < MUTUAL_TAIL_CALL_DEMOS.len();
        out.push((src, RxmForm::AsBuilt, None));
        out.push((src, RxmForm::Optimized, ends.then_some(true)));
    }
    out
}

/// The native oracles copy the tail-call, CSE and mutual tail-call lists.
#[test]
fn tail_call_cse_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("TAIL_CALL_CSE_DEMOS", TAIL_CALL_CSE_DEMOS.len()),
        ("TAIL_CALL_CSE_FAULT_DEMOS", TAIL_CALL_CSE_FAULT_DEMOS.len()),
        ("MUTUAL_TAIL_CALL_DEMOS", MUTUAL_TAIL_CALL_DEMOS.len()),
    ]);
}

/// A swept program's lowering as built, or `None` where it has none or does not parse.
fn swept_lowering(program: &Swept) -> Option<Lowered> {
    let (prog, ds) = program.language.parse_with(&program.src, ParseFor::Run, program.options);
    if !ds.is_empty() {
        return None;
    }
    lower_program_mapped(&desugar(&prog?)).ok()
}

/// Steps to the end of a run of `prog` on rxm, or `None` if it caps.
fn rxm_steps(prog: &Program) -> Option<u64> {
    let mut cursor = RxmCursor::new(prog, RXM_CAPS);
    for _ in cursor.by_ref() {}
    matches!(cursor.status(), Some(RxmStatus::Halted | RxmStatus::Faulted(_))).then(|| cursor.steps_taken())
}

/// The cleanup costs no steps on any leg wherever the program as built gets to its end. Measured over
/// every swept program, not proved: the TM's cost of an instruction depends on its registers. A TM run
/// as built is held to one step fewer than the cleaned run took, each at its own fitted width, so a
/// cleanup that widens the field is seen, and must not end. Both run with full-bank frames, so the
/// cleanup is `O2`'s without `live-frames`, whose copies are held to those frames.
#[test]
fn optimized_never_takes_more_steps() {
    let mut full_bank = OptConfig::for_level(OptLevel::O2);
    full_bank.disable(OptPass::LiveFrames);
    for program in swept_programs() {
        let Some(built) = swept_lowering(&program) else { continue };
        let cleaned = cleanup_with(built.clone(), full_bank).program;
        let src = &program.src;
        if let Some(before) = rxm_steps(&built.program) {
            let after = rxm_steps(&cleaned).unwrap_or_else(|| panic!("the cleaned program caps on rxm: {src}"));
            assert!(after <= before, "rxm: {after} steps cleaned, {before} as built: {src}");
        }
        // A TM spins on a fault, so a faulting program's TM runs never end.
        let reference = run_with(program.language, program.options, src);
        let Ok(_) = reference else { continue };
        let ty = result_type(&parsed_with(program.language, program.options, src, &reference)).unwrap();
        for &kind in MachineKind::ALL {
            let (ends, why) = match kind {
                MachineKind::Unary | MachineKind::Binary => {
                    let encoding = char_encoding(kind);
                    let ends = |run: &Result<redextape_core::tm::DescribedRun, TmRun>| matches!(run, Ok(d) if matches!(d.run, TmRun::Ran { .. }));
                    let after = run_tm_described_program(&cleaned, encoding, ty.clone(), TM_DEFAULT_CAPS);
                    let (before, why) = match &after {
                        Ok(d) if ends(&after) => {
                            let caps = TmCaps { steps: d.steps - 1, ..TM_DEFAULT_CAPS };
                            let before = run_tm_described_program(&built.program, encoding, ty.clone(), caps);
                            (before, format!("ends in fewer than the {} steps cleaned", d.steps))
                        }
                        _ => (
                            run_tm_described_program(&built.program, encoding, ty.clone(), TM_DEFAULT_CAPS),
                            "ends where the cleaned program does not".to_owned(),
                        ),
                    };
                    (ends(&before), why)
                }
                MachineKind::Symbolic => {
                    let run =
                        |prog: &Program, caps| run_symbolic_program(prog, RegTapes::Auto, caps).expect(AUTO_RESOLVES);
                    let (before, why) = match run(&cleaned, TM_DEFAULT_CAPS) {
                        SymbolicRun::Ran { steps, .. } => (
                            run(&built.program, TmCaps { steps: steps - 1, ..TM_DEFAULT_CAPS }),
                            format!("ends in fewer than the {steps} steps cleaned"),
                        ),
                        _ => {
                            (run(&built.program, TM_DEFAULT_CAPS), "ends where the cleaned program does not".to_owned())
                        }
                    };
                    (matches!(before, SymbolicRun::Ran { .. }), why)
                }
            };
            assert!(!ends, "{kind:?}: the program as built {why}: {src}");
        }
    }
}

/// Copying a cycle costs no step on any leg: over every swept program a copy changes, the cleanup with
/// `cycle-copies` takes no more rxm steps than without, and no more on any TM, at `O2` with live-`Loc`
/// frames and without `live-frames` with full-bank ones, each program at its own fitted width. A copy holds
/// no call, since a copied call is a new call site, which the TMs pay for.
#[test]
fn copies_cost_no_step_on_any_leg() {
    let mut full_bank = OptConfig::for_level(OptLevel::O2);
    full_bank.disable(OptPass::LiveFrames);
    let mut copied = 0;
    for program in swept_programs() {
        let Some(built) = swept_lowering(&program) else { continue };
        let src = &program.src;
        let reference = run_with(program.language, program.options, src);
        let mut changed = false;
        for config in [OptConfig::for_level(OptLevel::O2), full_bank] {
            let mut no_copies = config;
            no_copies.disable(OptPass::CycleCopies);
            let with = cleanup_with(built.clone(), config).program;
            let without = cleanup_with(built.clone(), no_copies).program;
            if with == without {
                continue;
            }
            changed = true;
            if let Some(before) = rxm_steps(&without) {
                let after = rxm_steps(&with).unwrap_or_else(|| panic!("the copies cap on rxm: {src}"));
                assert!(after <= before, "rxm: {after} steps with copies, {before} without: {src}");
            }
            let Ok(_) = reference else { continue };
            let ty = result_type(&parsed_with(program.language, program.options, src, &reference)).unwrap();
            for &kind in MachineKind::ALL {
                let steps = |prog: &Program| tm_end(src, prog, config, kind, &ty, TM_DEFAULT_CAPS).map(|(_, n)| n);
                if let Ok(before) = steps(&without) {
                    let after = steps(&with)
                        .unwrap_or_else(|came| panic!("{kind:?} {config:?}: the copies come to {came:?}: {src}"));
                    assert!(after <= before, "{kind:?} {config:?}: {after} steps with copies, {before} without: {src}");
                }
            }
        }
        copied += usize::from(changed);
    }
    assert!(copied > 0, "no swept program copies a cycle");
}

/// A TM's states never fall as the field widens, which lets `cleanup` check its copies at one width: over
/// the tail-call and constant-folding demos optimized, each encoding in each frame layout at each width the
/// fitted search tries builds at least the states it built at the width before, and once a width is refused
/// so is every wider. Nor does the symbolic machine, on a shared tape or on tapes of their own, build more
/// states than an encoding at its narrowest, which lets `cleanup` check its copies on the encodings alone.
#[test]
fn tm_states_never_fall_as_the_width_grows() {
    use redextape_core::tm::build::{MAX_FIELD_WIDTH, MIN_FIELD_WIDTH};
    use redextape_core::tm::lower_tm::{FrameMode, lower_tm_guarded_with};
    let widths: Vec<usize> =
        std::iter::successors(Some(MIN_FIELD_WIDTH), |w| (w * 2 <= MAX_FIELD_WIDTH).then_some(w * 2)).collect();
    for src in TAIL_CALL_CSE_DEMOS.iter().chain(CONST_FOLD_DEMOS) {
        let prog = lower_program_as(&core_of(src), RxmForm::Optimized).unwrap();
        // A field width is a char machine's; the symbolic machine has none.
        for (&kind, mode) in
            EncodingKind::ALL.iter().flat_map(|k| [FrameMode::FullBank, FrameMode::LiveLocs].map(|m| (k, m)))
        {
            let states: Vec<usize> = widths
                .iter()
                .map(|&w| lower_tm_guarded_with(&prog, &*kind.at(w), mode).map_or(usize::MAX, |(m, _)| m.states.len()))
                .collect();
            assert!(states.windows(2).all(|p| p[0] <= p[1]), "{kind:?} {mode:?} {states:?}: {src}");
            let config = OptConfig::for_level(OptLevel::O2);
            for reg_tapes in [resolve_reg_tapes(&prog, config, RegTapes::Auto).expect(AUTO_RESOLVES), 1] {
                let symbolic = lower_symbolic_with(&prog, reg_tapes, mode).expect("under the ceiling").machine.states;
                assert!(
                    symbolic.len() <= states[0],
                    "{} at {reg_tapes}, {kind:?} {mode:?} {states:?}: {src}",
                    symbolic.len()
                );
            }
        }
    }
}

/// Each instruction's successors within its function, a `call` falling through to the next.
fn successors(prog: &Program, i: usize) -> Vec<usize> {
    let at = |l: &str| prog.label_index(l).unwrap();
    match &prog.code[i] {
        Instr::Jz(_, l) => vec![i + 1, at(l)],
        Instr::Jmp(l) => vec![at(l)],
        Instr::Ret | Instr::Halt | Instr::Fail(_) => Vec::new(),
        _ => vec![i + 1],
    }
}

/// The registers `instr` reads, `ret` and `halt` reading `rr`.
fn read_by(instr: &Instr) -> Vec<Reg> {
    match instr {
        Instr::Mov(_, a)
        | Instr::NatToInt(_, a)
        | Instr::IntToNat(_, a)
        | Instr::Jz(a, _)
        | Instr::Head(_, a)
        | Instr::Tail(_, a)
        | Instr::IsEmpty(_, a)
        | Instr::Box(_, a)
        | Instr::BoxGet(_, a) => vec![*a],
        Instr::Bin(_, _, a, b) | Instr::Cons(_, a, b) | Instr::BoxSet(a, b) => vec![*a, *b],
        Instr::Ret | Instr::Halt => vec![Reg::Rr],
        Instr::Li(..) | Instr::LiInt(..) | Instr::Nil(_) | Instr::Jmp(_) | Instr::Call(_) | Instr::Fail(_) => {
            Vec::new()
        }
    }
}

/// The register `instr` writes, a `call` writing `rr`.
fn written_by(instr: &Instr) -> Option<Reg> {
    match instr {
        Instr::Li(d, _)
        | Instr::LiInt(d, _)
        | Instr::NatToInt(d, _)
        | Instr::IntToNat(d, _)
        | Instr::Mov(d, _)
        | Instr::Bin(_, d, ..)
        | Instr::Nil(d)
        | Instr::Cons(d, ..)
        | Instr::Head(d, _)
        | Instr::Tail(d, _)
        | Instr::IsEmpty(d, _)
        | Instr::Box(d, _)
        | Instr::BoxGet(d, _) => Some(*d),
        Instr::Call(_) => Some(Reg::Rr),
        _ => None,
    }
}

/// The first read, in some function, of a `Loc` or `rr` that function has not written on every path
/// to it. A caller's `Loc`s reach its callee on rxm and do not natively, so neither may be relied on.
fn unwritten_read(prog: &Program) -> Option<(usize, Reg)> {
    let mut entries = vec![0];
    entries.extend(prog.code.iter().filter_map(|i| if let Instr::Call(l) = i { prog.label_index(l) } else { None }));
    for entry in entries {
        let mut written: Vec<Option<BTreeSet<u32>>> = vec![None; prog.code.len()];
        written[entry] = Some(BTreeSet::new());
        let mut work = vec![entry];
        while let Some(i) = work.pop() {
            let mut out = written[i].clone().unwrap();
            out.extend(written_by(&prog.code[i]).and_then(reg_label));
            for s in successors(prog, i) {
                let met = match &written[s] {
                    None => out.clone(),
                    Some(had) => had.intersection(&out).copied().collect(),
                };
                if written[s].as_ref() != Some(&met) {
                    written[s] = Some(met);
                    work.push(s);
                }
            }
        }
        for (i, had) in written.iter().enumerate() {
            let Some(had) = had else { continue };
            let unwritten = |r: &Reg| !matches!(r, Reg::Arg(_)) && !reg_label(*r).is_some_and(|k| had.contains(&k));
            if let Some(r) = read_by(&prog.code[i]).into_iter().find(unwritten) {
                return Some((i, r));
            }
        }
    }
    None
}

/// No optimized program reads a register its function has not written, so the pass cannot have
/// removed a write something reads. Checked by a forward walk here, not the pass's own liveness.
#[test]
fn optimized_reads_no_unwritten_register() {
    for program in swept_programs() {
        let Some(built) = swept_lowering(&program) else { continue };
        assert_eq!(unwritten_read(&built.program), None, "as built: {}", program.src);
        let optimized = cleanup(built).program;
        assert_eq!(unwritten_read(&optimized), None, "optimized: {}", program.src);
    }
}

/// The instructions that can fault, reachable from the entry through jumps and calls, each with its
/// origin and in program order, with registers left out since the pass renames them.
fn faulting_in_order(lowered: &Lowered) -> Vec<(String, redextape_core::core::NodeId)> {
    faulting_from(lowered, 0, true)
}

/// `faulting_in_order` from `entry`, through the functions it calls only where `calls` says so.
fn faulting_from(lowered: &Lowered, entry: usize, calls: bool) -> Vec<(String, redextape_core::core::NodeId)> {
    let prog = &lowered.program;
    let mut reached = vec![false; prog.code.len()];
    let mut work = vec![entry];
    while let Some(i) = work.pop() {
        if std::mem::replace(&mut reached[i], true) {
            continue;
        }
        work.extend(successors(prog, i));
        if calls && let Instr::Call(l) = &prog.code[i] {
            work.push(prog.label_index(l).unwrap());
        }
    }
    let kind = |instr: &Instr| match instr {
        Instr::Head(..) => Some("head".to_owned()),
        Instr::Tail(..) => Some("tail".to_owned()),
        Instr::BoxGet(..) => Some("box_get".to_owned()),
        Instr::BoxSet(..) => Some("box_set".to_owned()),
        Instr::Bin(op @ (redextape_core::core::BinOp::Div | redextape_core::core::BinOp::Mod), ..) => {
            Some(format!("{op:?}"))
        }
        Instr::Fail(why) => Some(format!("fail {why}")),
        _ => None,
    };
    (0..prog.code.len())
        .filter(|&i| reached[i])
        .filter_map(|i| kind(&prog.code[i]).map(|k| (k, lowered.origins[i])))
        .collect()
}

/// Whether `sub` is `of` with some entries left out, the rest in their order.
fn is_subsequence<T: PartialEq>(sub: &[T], of: &[T]) -> bool {
    let mut of = of.iter();
    sub.iter().all(|x| of.any(|y| y == x))
}

/// The fault a run of `lowered` on rxm stops with, and the origin of the instruction that raised it.
fn rxm_fault(lowered: &Lowered) -> Option<(String, redextape_core::core::NodeId)> {
    let mut cursor = RxmCursor::new(&lowered.program, RXM_CAPS);
    for _ in cursor.by_ref() {}
    match cursor.status() {
        Some(RxmStatus::Faulted(why)) => Some((why.clone(), *lowered.origins.get(cursor.pc())?)),
        _ => None,
    }
}

/// `cleanup` keeps the reachable instructions that can fault in their order with their origins, and
/// drops one only where no run reaches it or, a `div` or `mod` by a known divisor other than 0, it
/// cannot fault. A cycle of tail calls copied for each way in holds its faulting instructions once a
/// copy, so where the pass made copies each function's own are compared, which a copy keeps in the
/// cycle's order; elsewhere the whole program's, through its calls. A run that faults as built faults
/// cleaned with the same text, raised by an instruction of the same construct.
#[test]
fn optimized_keeps_faulting_instructions_in_order() {
    let (mut compared, mut faulted, mut copied_and_faulting) = (0, 0, 0);
    for program in swept_programs() {
        let Some(built) = swept_lowering(&program) else { continue };
        let cleaned = cleanup(built.clone());
        let before = faulting_in_order(&built);
        // Only a copy brings a label the program as built lacks.
        let copied = cleaned.program.labels.iter().any(|(l, _)| built.program.label_index(l).is_none());
        let mut entries = vec![0];
        if copied {
            let code = &cleaned.program.code;
            entries.extend(
                code.iter().filter_map(|i| if let Instr::Call(l) = i { cleaned.program.label_index(l) } else { None }),
            );
            copied_and_faulting += usize::from(!before.is_empty());
        }
        for entry in entries {
            let after = faulting_from(&cleaned, entry, !copied);
            assert!(is_subsequence(&after, &before), "{}:\n  cleaned {after:?}\n  as built {before:?}", program.src);
        }
        compared += usize::from(!before.is_empty());
        if let Some(fault) = rxm_fault(&built) {
            assert_eq!(rxm_fault(&cleaned), Some(fault), "{}", program.src);
            faulted += 1;
        }
    }
    assert!(compared > 50, "only {compared} swept programs can fault");
    assert!(faulted > 30, "only {faulted} swept programs fault on rxm");
    assert!(copied_and_faulting > 0, "no swept program with a copied cycle can fault");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 72, ..ProptestConfig::default() })]

    /// This file's generators, optimized, agree with the reference on rxm and every TM.
    #[test]
    fn optimized_agrees_on_generated_programs(src in prop_oneof![
        arb_expr_below(8),
        arb_expr_below(8).prop_map(|src| nat_program(&src)),
        arb_mutable_capture(),
        arb_map_fold(),
        arb_capturing_closure(),
        arb_list(),
        arb_recursion(),
        arb_imperative(),
        arb_faulting(),
    ]) {
        let (_, ds) = parse(&src);
        prop_assume!(ds.is_empty());
        optimized_legs(Language::Redextape, Options::default(), &src);
    }
}

/// Programs whose closures are known where they are called, run as built by the oracle above and
/// optimized by `optimized_agrees_on_every_demo_list`: a closure read after its capture's name is
/// rebound, one passed to a `fn`, a nested `fn` passed to `map`, nested `compose`s, a closure built
/// from a parameter and passed on, one with five captures passed down a recursion, a list of functions
/// beside a direct call, a closure that grows each call beside a known `map`, one `let` closure passed
/// four times, and four closures permuted through a recursion (24 copies if unbounded).
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy all four known-closure lists;
/// see `known_closure_demos_stay_synced_with_every_copy`.
const KNOWN_CLOSURE_DEMOS: &[&str] = &[
    "let n = 2; let f = |x| x + n; let n = 10; f(1) + n",
    "fn run(f) { f(1) } run(|x| x + 1)",
    "fn f(n) { fn add(x) { x + n } [1, 2].map(add).sum() } f(3)",
    "fn compose(f, g) { |x| f(g(x)) } compose(compose(|x| x + 1, |x| x * 2), |x| x + 3)(4)",
    "fn ap(f, x) { f(x) } fn go(f, n) { ap(|y| f(y) + n, 1) } let a = 1; let b = 2; go(|x| x * a + b, 5)",
    "fn go(n, f) { if n == 0 { f(0) } else { go(n - 1, f) } } let a = 1; let b = 2; let c = 3; let d = 4; let e = 5; \
     go(12, |x| x + a + b + c + d + e)",
    "fn ap(f, x) { f(x) } fn inc(x) { x + 1 } let fs = [inc, |x| x * 2]; \
     if fs.map(|f| f(3)).sum() == 10 { head(fs)(1) } else { ap(inc, 5) }",
    "fn f(g, n) { if n == 0 { g(0) } else { f(|x| g(x) + 1, n - 1) } } f(|x| x, 6) + [1, 2].map(|x| x + 1).sum()",
    "fn ap(f, x) { f(x) } let a = 1; let b = 2; let f = |x| x + a + b; ap(f, ap(f, ap(f, ap(f, 0))))",
    "fn go(n, a, b, c, d) { if n == 0 { a(b(c(d(0)))) } else { go(n - 1, b, c, d, a) + go(n - 1, b, a, c, d) } } \
     go(1, |x| x + 1, |x| x * 2, |x| x + 3, |x| x)",
];

/// An rxML partial application of a three-argument function passed to `map`, run in both currying modes.
const KNOWN_CLOSURE_ML_DEMOS: &[&str] = &["let add3 a b c = a + b + c let rec map f xs = match xs with \
     | [] -> [] | x :: rest -> f x :: map f rest let main = map (add3 (1 + 1) 2) [1; 2]"];

/// Known `go` closures that meet at `ap`'s parameter, so the rewrite keeps a cycle, which `defunc` emits as one
/// binding group. Curried, the unary TM stops at `TM_DEFAULT_CAPS` while every other leg answers; all at once,
/// every leg answers.
const KNOWN_CLOSURE_ML_UNARY_CAPPED_DEMOS: &[&str] = &["let inc x = x + 1 let ap f x = f x let rec go n f x = \
     if n = 0 then f x else go (n - 1) f (f x) let main = ap (if 1 = 1 then go 2 inc else inc) (go 0 inc 0)"];

/// Arguments that assign a mutable around a partial application: each runs once, left to right. λ refuses.
const KNOWN_CLOSURE_TM_ONLY_DEMOS: &[&str] = &["fn adder(k) { |x| x + k } fn go(a, f, b) { f(a) * 2 + b } \
     let mut n = 1; go({ n = n + 1; n }, adder({ n = n * 5; n }), { n = n + 3; n })"];

/// A partial application whose argument faults, though the closure it makes never reads it. λ, which
/// does not evaluate the argument, gives 3.
const KNOWN_CLOSURE_FAULT_DEMOS: &[&str] = &["fn k(a) { |x| x } fn ap(f, x) { f(x) } ap(k(1 / 0), 3)"];

/// `src`, a redextape program, desugared.
fn core_of(src: &str) -> Core {
    let (prog, ds) = parse(src);
    assert!(ds.is_empty(), "parse errors in {src}: {ds:?}");
    desugar(&prog.unwrap())
}

#[test]
fn three_way_oracle_on_known_closures() {
    for src in KNOWN_CLOSURE_DEMOS {
        assert_three_way(src);
    }
    for src in KNOWN_CLOSURE_ML_DEMOS {
        for options in both_modes() {
            assert_three_way_with(Language::Ml, options, src);
        }
    }
    for src in KNOWN_CLOSURE_ML_UNARY_CAPPED_DEMOS {
        assert_unary_stops_with(Language::Ml, CURRIED, src, |t| matches!(t, TmRun::HitCap), "HitCap");
        assert_three_way_with(Language::Ml, ALL_AT_ONCE, src);
    }
    for src in KNOWN_CLOSURE_TM_ONLY_DEMOS {
        let reference = run_in(Language::Redextape, src);
        let core = desugar(&parsed(Language::Redextape, src, &reference));
        assert_mints_no_bindable_name(Language::Redextape, src, &core);
        assert!(
            matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::LowerError(_)),
            "λ should refuse the v1 latent trap: {src}"
        );
        assert_tm_legs_unary_overflow(src, reference, &core);
    }
    for src in KNOWN_CLOSURE_FAULT_DEMOS {
        let core = core_of(src);
        let Err(RunError::Runtime(e)) = run(src) else { panic!("the reference ran {src}") };
        assert_eq!(e.message, "division by zero");
        let RxmRun::Fault(message) = run_rxm(&lower_program(&core).unwrap(), RXM_CAPS) else { panic!("{src}") };
        assert_eq!(message, e.message, "{src}");
        let caps = TmCaps { steps: 20_000, cells: 20_000 };
        assert!(matches!(run_tm_fitted(&core, &Unary::default(), caps).0, TmRun::HitCap), "{src}");
        assert!(matches!(run_tm_fitted(&core, &Binary::default(), caps).0, TmRun::HitCap), "{src}");
        assert!(matches!(symbolic_leg(src, &core, caps), SymbolicRun::HitCap), "{src}");
        let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("λ: {src}") };
        assert_eq!(decode(&nf, &Value::Int(0)), Some(Value::Int(3)), "λ: {src}");
    }
}

#[test]
fn known_closure_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("KNOWN_CLOSURE_DEMOS", KNOWN_CLOSURE_DEMOS.len()),
        ("KNOWN_CLOSURE_ML_DEMOS", KNOWN_CLOSURE_ML_DEMOS.len()),
        ("KNOWN_CLOSURE_ML_UNARY_CAPPED_DEMOS", KNOWN_CLOSURE_ML_UNARY_CAPPED_DEMOS.len()),
        ("KNOWN_CLOSURE_TM_ONLY_DEMOS", KNOWN_CLOSURE_TM_ONLY_DEMOS.len()),
        ("KNOWN_CLOSURE_FAULT_DEMOS", KNOWN_CLOSURE_FAULT_DEMOS.len()),
    ]);
}

/// No TM takes more steps on the optimized program than on the as-built one, wherever the as-built one
/// runs to a value. rxm's own count is not held: a copy can run more rxm instructions than the
/// dispatch it replaces and still take fewer TM steps.
#[test]
fn known_closures_never_take_more_steps() {
    let mut compared = [0; MachineKind::ALL.len()];
    for program in swept_programs() {
        let src = &program.src;
        let reference = run_with(program.language, program.options, src);
        if reference.is_err() {
            continue;
        }
        let prog = parsed_with(program.language, program.options, src, &reference);
        let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
        let core = desugar(&prog);
        let (Ok(built), Ok(optimized)) = (lower_program(&core), lower_program_as(&core, RxmForm::Optimized)) else {
            continue;
        };
        if built == optimized {
            continue;
        }
        for (compared, &kind) in compared.iter_mut().zip(MachineKind::ALL) {
            let (before, after) = match kind {
                MachineKind::Unary | MachineKind::Binary => {
                    let encoding = char_encoding(kind);
                    let Ok(before @ DescribedRun { run: TmRun::Ran { .. }, .. }) =
                        run_tm_described_program(&built, encoding, ty.clone(), TM_DEFAULT_CAPS)
                    else {
                        continue;
                    };
                    let after = run_tm_described_program(&optimized, encoding, ty.clone(), TM_DEFAULT_CAPS)
                        .unwrap_or_else(|e| panic!("{kind:?}: {src}: {e:?}"));
                    assert!(matches!(after.run, TmRun::Ran { .. }), "{kind:?}: {src}: {:?}", after.run);
                    (before.steps, after.steps)
                }
                MachineKind::Symbolic => {
                    let run = |prog: &Program| {
                        run_symbolic_program(prog, RegTapes::Auto, TM_DEFAULT_CAPS).expect(AUTO_RESOLVES)
                    };
                    let SymbolicRun::Ran { steps: before, .. } = run(&built) else { continue };
                    let after = run(&optimized);
                    let SymbolicRun::Ran { steps: after, .. } = after else { panic!("{kind:?}: {src}: {after:?}") };
                    (before, after)
                }
            };
            assert!(
                after <= before,
                "{kind:?} ({:?}, {:?}): {after} steps optimized, {before} as built, for: {src}",
                program.language,
                program.options,
            );
            *compared += 1;
        }
    }
    eprintln!("runs compared on each of {:?}: {compared:?}", MachineKind::ALL);
    assert!(compared.iter().all(|&n| n > 50), "too few programs changed: {compared:?} of {:?}", MachineKind::ALL);
}

/// Programs whose call sites keep few of their function's locals live, so live-`Loc` frames save part
/// of the bank: a call nothing reads after; one keeping only `a`; `fib`, keeping `n` then the first
/// result; three calls keeping `{}`, `{a}` and `{a, b}`, whose 234 the widest unary field cannot hold;
/// and calls nested in an argument. `inline` leaves no call in the first, second and fourth, so the
/// last three repeat them in recursive functions, which keep their calls. Run as built below and
/// optimized by `optimized_agrees_on_every_demo_list`. `native_oracle.rs`, `llvm_oracle.rs` and
/// `tm_heap_stack_shape.rs` copy it; see `live_loc_frame_demos_stay_synced_with_every_copy`.
const LIVE_LOC_FRAME_DEMOS: &[&str] = &[
    "fn f(x) { x + 1 } fn g(a, b, c) { let t = a + b + c; f(t) } g(1, 2, 3)",
    "fn leaf(n) { n * 2 } fn work(n) { let a = n + 1; let b = a + 2; let c = b + 3; let r = leaf(c); r + a } work(4)",
    "fn fib(n) { if n <= 1 { n } else { fib(n - 1) + fib(n - 2) } } fib(7)",
    "fn f(x) { x + 1 } let a = f(1); let b = f(2); let c = f(3); a * 100 + b * 10 + c",
    "fn id(x) { x } fn deep(n) { if n == 0 { 0 } else { let k = n + 1; id(deep(n - 1) + k) } } deep(5)",
    "fn f(x) { if x > 9 { f(x - 1) } else { x + 1 } } \
     fn g(a, b, c) { if a > 1 { g(a - 1, b, c) } else { let t = a + b + c; f(t) + 1 } } g(1, 2, 3)",
    "fn leaf(n) { if n > 30 { leaf(n - 1) } else { n * 2 } } \
     fn work(n) { if n > 4 { work(n - 1) } else { \
     let a = n + 1; let b = a + 2; let c = b + 3; let r = leaf(c); r + a } } work(4)",
    "fn f(x) { if x > 9 { f(x - 1) } else { x + 1 } } let a = f(1); let b = f(2); let c = f(3); a * 100 + b * 10 + c",
];

/// Every leg agrees on each live-`Loc` demo, except that a value the widest unary field cannot hold
/// stops the unary leg with `Overflow`.
#[test]
fn three_way_oracle_on_live_loc_frames() {
    let want = [7, 25, 13, 234, 20, 8, 25, 234];
    assert_eq!(LIVE_LOC_FRAME_DEMOS.len(), want.len());
    for (src, want) in LIVE_LOC_FRAME_DEMOS.iter().zip(want) {
        assert_eq!(run(src).ok(), Some(Value::Int(want)), "{src}");
        if want < (MAX_FIELD_WIDTH / 2) as i64 {
            assert_three_way(src);
        } else {
            assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
        }
    }
}

#[test]
fn live_loc_frame_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[("LIVE_LOC_FRAME_DEMOS", LIVE_LOC_FRAME_DEMOS.len())]);
    let shape = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tm_heap_stack_shape.rs")).unwrap();
    assert_eq!(
        extract_str_array(&shape, "LIVE_LOC_FRAME_DEMOS"),
        LIVE_LOC_FRAME_DEMOS,
        "tm_heap_stack_shape.rs's LIVE_LOC_FRAME_DEMOS has drifted from this file's"
    );
}

/// Live-`Loc` frames take no more steps than full-bank frames on any TM, wherever a program runs to a
/// value with full-bank frames, on a char machine at the width full-bank frames fit: both the cleaned
/// program as built and the optimized one, whose `inline` leaves other calls. Measured over every swept
/// program: a frame that saves fewer fields does less work, but each field's cost depends on its slot.
#[test]
fn live_loc_frames_never_take_more_steps() {
    // For the cleaned then the optimized program, on each machine kind: the runs compared, those that took
    // fewer steps, and the total steps over the compared runs, `[full-bank, live]`.
    let mut tally = [[(0, 0, [0u64; 2]); MachineKind::ALL.len()]; 2];
    let live_frames = OptConfig::for_level(OptLevel::O2);
    for program in swept_programs() {
        let Some(built) = swept_lowering(&program) else { continue };
        let src = &program.src;
        let reference = run_with(program.language, program.options, src);
        let Ok(_) = reference else { continue };
        let ty = result_type(&parsed_with(program.language, program.options, src, &reference)).unwrap();
        let (ast, _) = program.language.parse_with(src, ParseFor::Run, program.options);
        let optimized = lower_program_as(&desugar(&ast.unwrap()), RxmForm::Optimized).unwrap();
        for (kinds, prog) in tally.iter_mut().zip([cleanup(built).program, optimized]) {
            for ((compared, fewer, total), &kind) in kinds.iter_mut().zip(MachineKind::ALL) {
                // The full-bank run's steps, and the live-`Loc` run's where it ends within them.
                let (full, live) = match kind {
                    MachineKind::Unary | MachineKind::Binary => {
                        let encoding = char_encoding(kind);
                        let Ok(full @ DescribedRun { run: TmRun::Ran { .. }, .. }) =
                            run_tm_described_program(&prog, encoding, ty.clone(), TM_DEFAULT_CAPS)
                        else {
                            continue;
                        };
                        let caps = TmCaps { steps: full.steps, ..TM_DEFAULT_CAPS };
                        let live = run_tm_described_program_at_as(
                            &prog,
                            RxmForm::Optimized,
                            encoding,
                            ty.clone(),
                            caps,
                            full.header.width,
                        )
                        .unwrap_or_else(|e| panic!("{kind:?}: {src}: {e:?}"));
                        (full.steps, matches!(live.run, TmRun::Ran { .. }).then_some(live.steps))
                    }
                    MachineKind::Symbolic => {
                        let run = |config, caps| tm_end(src, &prog, config, kind, &ty, caps).map(|(_, steps)| steps);
                        let Ok(full) = run(OptConfig::default(), TM_DEFAULT_CAPS) else { continue };
                        (full, run(live_frames, TmCaps { steps: full, ..TM_DEFAULT_CAPS }).ok())
                    }
                };
                let live = live.unwrap_or_else(|| {
                    panic!("{kind:?}: live-`Loc` frames take more than the {full} steps full-bank frames do: {src}")
                });
                *compared += 1;
                if live < full {
                    *fewer += 1;
                }
                *total = [total[0] + full, total[1] + live];
            }
        }
    }
    for (form, kinds) in ["cleaned", "optimized"].into_iter().zip(tally) {
        for (kind, (compared, fewer, total)) in MachineKind::ALL.iter().zip(kinds) {
            let of = format!("{form} on {kind:?}: {fewer} of {compared} runs took fewer steps");
            eprintln!("{of}; [full-bank, live] {total:?}");
            assert!(fewer > 100, "only {of}");
        }
    }
}

/// Live-`Loc` frames end every swept program as full-bank frames do on the symbolic machine, and take no
/// more steps where it runs to a value, as built and optimized: with a tape per register, as far as `Auto`
/// goes, with every register on one shared tape, and with half as many register tapes as `Auto` gives. Both
/// layouts' machines pass `Machine::validate`, and the full-bank run ends as rxm does: a fault spins to the
/// cap and an integer overflow halts in `overflow`. A machine too large at any count fails the test, since
/// that is the state growth at low counts the roadmap records, and it should show. Measured, not proved: on
/// a short shared tape a call can cost a step more, since the tag a full-bank frame pushes on the way to its
/// first `Loc` goes on last in a live-`Loc` frame.
#[test]
fn live_frames_keep_the_outcome() {
    let mut live_alone = OptConfig::default();
    live_alone.enable(OptPass::LiveFrames);
    let forms = [(RxmForm::AsBuilt, live_alone), (RxmForm::Optimized, OptConfig::for_level(OptLevel::O2))];
    // For the program as built, then optimized: the runs compared, those that took fewer steps, and the
    // total steps over them, full-bank then live.
    let mut tally = [(0, 0, [0u64; 2]); 2];
    for program in swept_programs() {
        let src = &program.src;
        let reference = run_with(program.language, program.options, src);
        if matches!(reference, Err(RunError::Static(_))) {
            continue;
        }
        let core = desugar(&parsed_with(program.language, program.options, src, &reference));
        // A faulting program's machine spins on the fault, so it gets 20,000 steps.
        let caps = if reference.is_ok() { TM_DEFAULT_CAPS } else { TmCaps { steps: 20_000, cells: 20_000 } };
        for ((compared, fewer, totals), (form, config)) in tally.iter_mut().zip(forms) {
            let Ok(prog) = lower_program_as(&core, form) else { continue };
            let rxm = run_rxm(&prog, RXM_CAPS);
            let half = resolve_reg_tapes(&prog, config, RegTapes::Auto).expect(AUTO_RESOLVES).div_ceil(2);
            let mut counts = vec![RegTapes::Auto, RegTapes::Count(1)];
            if half > 1 {
                counts.push(RegTapes::Count(half));
            }
            for tapes in counts {
                for frames in [OptConfig::default(), config] {
                    assert_symbolic_machine_is_valid(src, &prog, frames, tapes);
                }
                let run = |config, caps| run_symbolic_program_with(&prog, config, tapes, caps).unwrap();
                let full = run(OptConfig::default(), caps);
                match (&full, &rxm) {
                    (SymbolicRun::Ran { outcome, .. }, RxmRun::Ran(want)) => {
                        assert_eq!(outcome, want, "{form:?} at {tapes:?} against rxm: {src}");
                    }
                    (SymbolicRun::Overflow, RxmRun::Fault(why)) if why == "integer overflow" => {}
                    (SymbolicRun::HitCap, RxmRun::Fault(why)) if why != "integer overflow" => {}
                    (SymbolicRun::HitCap, RxmRun::HitCap) => {}
                    _ => panic!("{form:?} at {tapes:?}: {full:?} where rxm gives {rxm:?}: {src}"),
                }
                let SymbolicRun::Ran { outcome: want, steps: before } = &full else {
                    assert_eq!(run(config, caps), full, "{form:?} at {tapes:?}: {src}");
                    continue;
                };
                // A run that takes more steps ends as `HitCap`.
                let live = run(config, TmCaps { steps: *before, ..caps });
                let SymbolicRun::Ran { outcome, steps } = live else {
                    panic!("{form:?} at {tapes:?}: {live:?} in the {before} steps full-bank frames take: {src}")
                };
                assert_eq!(outcome, *want, "{form:?} at {tapes:?}: {src}");
                *compared += 1;
                *fewer += usize::from(steps < *before);
                *totals = [totals[0] + before, totals[1] + steps];
            }
        }
    }
    for (form, (compared, fewer, totals)) in ["as built", "optimized"].into_iter().zip(tally) {
        eprintln!("{form}: {fewer} of {compared} runs took fewer steps; [full-bank, live] {totals:?}");
        assert!(fewer > 100, "{form}: only {fewer} of {compared} runs took fewer steps");
    }
}

/// A typed program nesting `ap`, `map`, `compose` and `adder`, with `let`s that reuse a name. Values
/// stay small: each function adds at most a few, and a list holds at most two numbers under 3.
fn arb_known_closure_program() -> impl Strategy<Value = String> {
    const PRELUDE: &str = "fn ap(f, x) { f(x) } fn adder(k) { |x| x + k } fn compose(f, g) { |x| f(g(x)) } \
                           fn inc(x) { x + 1 } ";
    let leaf = prop_oneof![
        (0u64..3).prop_map(|k| format!("|x| x + {k}")),
        (0u64..3).prop_map(|k| format!("adder({k})")),
        Just("inc".to_owned()),
    ];
    let fun = leaf.prop_recursive(2, 6, 2, |inner| {
        prop_oneof![
            (inner.clone(), inner.clone()).prop_map(|(f, g)| format!("compose({f}, {g})")),
            (inner.clone(), 0u64..3).prop_map(|(f, k)| format!("{{ let f = {f}; let f = compose(f, adder({k})); f }}")),
            (inner, 0u64..3).prop_map(|(f, k)| format!("|y| ap({f}, y) + {k}")),
        ]
    });
    prop_oneof![
        (fun.clone(), 0u64..3).prop_map(|(f, n)| format!("{PRELUDE}ap({f}, {n})")),
        (fun.clone(), prop::collection::vec(0u64..3, 1..3))
            .prop_map(|(f, xs)| format!("{PRELUDE}{}.map({f}).sum()", list_lit(&xs))),
        (fun.clone(), fun.clone(), 0u64..3)
            .prop_map(|(f, g, n)| format!("{PRELUDE}let f = {f}; let g = {g}; let f = compose(g, f); f({n}) + g({n})")),
        (fun, 0u64..3).prop_map(|(f, n)| format!(
            "{PRELUDE}let n = {n}; let h = |x| ap({f}, x) + n; let n = 2; [n, 1].map(h).sum() + ap(h, n)"
        )),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    /// The generators above, and one nesting known closures, run optimized on rxm and every TM.
    #[test]
    fn known_closures_agree_on_generated_programs(
        src in prop_oneof![arb_mutable_capture(), arb_map_fold(), arb_capturing_closure(), arb_known_closure_program()]
    ) {
        optimized_legs(Language::Redextape, Options::default(), &src);
    }
}

#[test]
fn arb_known_closure_program_is_non_vacuous() {
    use proptest::strategy::ValueTree;
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let strategy = arb_known_closure_program();
    let mut rewritten = 0;
    for _ in 0..32 {
        let src = strategy.new_tree(&mut runner).unwrap().current();
        let value = run(&src).unwrap_or_else(|e| panic!("the reference refused {src}: {e:?}"));
        assert!(matches!(value, Value::Int(_)), "{src}");
        if redextape_core::tm::known_closures::rewrite(&core_of(&src)).is_some() {
            rewritten += 1;
        }
    }
    assert!(rewritten > 16, "only {rewritten} of 32 generated programs were rewritten");
}

/// Small direct calls `tm::inline` replaces with the callee's body in the optimized form: two calls of
/// one function inside another (no `call` left), a chain of three calls, a call inside the lambda
/// `known_closures` hands to a copy of `$list_map`, a function that ignores its second parameter, and a
/// callee whose own `let` is renamed apart at each of its two call sites. `redextape-native/tests/
/// native_oracle.rs` and `llvm_oracle.rs` copy this list and the two below; see
/// `inline_demos_stay_synced_with_every_copy`.
const INLINE_DEMOS: &[&str] = &[
    "fn sq(x) { x * x } fn sum_sq(a, b) { sq(a) + sq(b) } sum_sq(3, 4)",
    "fn inc(x) { x + 1 } fn dbl(x) { x * 2 } dbl(inc(dbl(3)))",
    "fn add(a, b) { a + b } [1, 2, 3].map(|x| add(x, 1)).sum()",
    "fn k(a, b) { a } k(1, 2) + k(3, 4)",
    "fn f(x) { let y = x + 1; y * y } f(2) + f(3)",
];

/// Arguments that assign a mutable: one read twice by the body still runs once, a mutable passed ahead
/// of an argument that assigns it keeps the value it had when passed, and an argument the body ignores
/// still runs.
/// λ refuses each.
const INLINE_TM_ONLY_DEMOS: &[&str] = &[
    "fn sq(x) { x * x } let mut n = 1; sq({ n = n + 1; n }) * 10 + n",
    "fn swap_sub(a, b) { b - a } let mut n = 1; swap_sub(n, { n = n + 5; n })",
    "fn k(a, b) { a } let mut n = 1; let r = k(10, { n = n + 4; n }); r + n",
];

/// An argument the body ignores still faults, and of two faulting arguments the first faults first. λ,
/// which evaluates an argument only when the body reads it, gives 1 for the first.
const INLINE_FAULT_DEMOS: &[&str] = &["fn k(a, b) { a } k(1, 1 / 0)", "fn second(a, b) { b } second(head(nil), 1 / 0)"];

#[test]
fn three_way_oracle_on_inlined_calls() {
    for src in INLINE_DEMOS {
        assert_three_way(src);
    }
    for (i, src) in INLINE_TM_ONLY_DEMOS.iter().enumerate() {
        let reference = run_in(Language::Redextape, src);
        let core = desugar(&parsed(Language::Redextape, src, &reference));
        assert_mints_no_bindable_name(Language::Redextape, src, &core);
        assert!(
            matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::LowerError(_)),
            "λ should refuse the v1 latent trap: {src}"
        );
        if i == 0 {
            assert_tm_legs_unary_overflow(src, reference, &core);
        } else {
            assert_tm_legs_match(src, reference, &core);
        }
    }
}

/// Each fault demo faults with the reference's text on rxm as built and optimized, and spins on every TM
/// in both forms.
#[test]
fn inlined_calls_keep_their_first_fault() {
    let caps = TmCaps { steps: 20_000, cells: 20_000 };
    for (src, message) in INLINE_FAULT_DEMOS.iter().zip(["division by zero", "head of empty list"]) {
        let reference = run(src);
        assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message == message), "{src}: {reference:?}");
        let core = core_of(src);
        for form in [RxmForm::AsBuilt, RxmForm::Optimized] {
            let program = lower_program_as(&core, form).unwrap();
            assert_eq!(run_rxm(&program, RXM_CAPS), RxmRun::Fault(message.to_owned()), "{src} ({form:?})");
            for &kind in MachineKind::ALL {
                let end = tm_end(src, &program, OptConfig::default(), kind, &Ty::Nat, caps);
                assert_eq!(end, Err(Came::Capped), "{src} ({form:?}) on the {kind:?} TM");
            }
        }
    }
    let core = core_of(INLINE_FAULT_DEMOS[0]);
    let LambdaRun::Reduced(nf) = run_lambda(&core, MAX_REDUCTION_STEPS) else { panic!("λ gave no value") };
    assert_eq!(decode_lambda_ty_opaque(&nf, &Ty::Int), Some(Value::Int(1)));
}

#[test]
fn inline_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("INLINE_DEMOS", INLINE_DEMOS.len()),
        ("INLINE_TM_ONLY_DEMOS", INLINE_TM_ONLY_DEMOS.len()),
        ("INLINE_FAULT_DEMOS", INLINE_FAULT_DEMOS.len()),
    ]);
}

/// `==` and `!=` on enums and structs, which desugar lowers through one root `$eq{n}` helper per
/// instantiated declared type: two fieldless variants, a struct written in another field order, a generic
/// enum at `Nat` and at `Bool` and nested in itself, a struct holding a list of itself (its helper and its
/// list's share a `LetRecGroup`), two enums that name each other, a list of an enum with variants of
/// zero, one and two fields, a one-variant enum and a fieldless struct, a generic enum compared at a
/// type parameter no field holds, and comparisons in a closure defunc lifts and in a `match` guard.
/// `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list and the four below; see
/// `named_equality_demos_stay_synced_with_every_copy`. `tests/named_equality.rs` pins the values.
const NAMED_EQUALITY_DEMOS: &[&str] = &[
    "enum E { A, B } [E::A == E::A, E::A == E::B, E::A != E::B]",
    "struct P { x: Nat, y: Bool } [P { x: 1, y: true } == P { y: true, x: 1 }, P { x: 1, y: true } == P { x: 1, y: false }]",
    "enum Option<T> { None, Some(T) } [Option::Some(1) == Option::Some(2), Option::Some(1) == Option::None, Option::None == Option::None]",
    "enum Option<T> { None, Some(T) } (Option::Some(true) == Option::Some(false), Option::Some(Option::Some(1)) == Option::Some(Option::Some(1)))",
    "struct T { v: Nat, kids: List<T> } let t = T { v: 1, kids: [T { v: 2, kids: [] }] }; let u = T { v: 1, kids: [T { v: 3, kids: [] }] }; [t == t, t == u, t != u]",
    "enum Even { Z, S(Odd) } enum Odd { S(Even) } let two = Even::S(Odd::S(Even::Z)); [two == two, two == Even::Z]",
    "enum Shape { Circle(Nat), Rect(Nat, Nat), Dot } let s = [Shape::Circle(1), Shape::Rect(1, 2), Shape::Dot]; s == [Shape::Circle(1), Shape::Rect(1, 3), Shape::Dot]",
    "enum V { One(Nat, Bool) } struct U {} [V::One(1, true) == V::One(1, false), U {} == U {}]",
    "enum Tagged<T> { A, B(Nat) } fn same<T>(a: Tagged<T>, b: Tagged<T>) { a == b } same(Tagged::B(1), Tagged::B(2))",
    "enum Option<T> { None, Some(T) } fn ap(g, x) { g(x) } ap(|o| o == Option::Some(1), Option::Some(1))",
    "enum Option<T> { None, Some(T) } match Option::Some(2) { o if o == Option::Some(2) => 1, _ => 0 }",
];

/// rxML's `=` and `<>` on a generic recursive variant type, in both currying modes. Copied with
/// `NAMED_EQUALITY_DEMOS`.
const ML_NAMED_EQUALITY_DEMOS: &[&str] = &[
    "type 'a tree = Leaf | Node of 'a tree * 'a * 'a tree let t = Node (Leaf, 1, Leaf) let main = [t = t; t <> t; t = Leaf]",
];

/// Each operand is evaluated once, left first, before any tag is compared: the left block doubles `n` to 2
/// and the right one makes it 3, so the left value is `Some(2)`. Right first would give `(4, false)`. λ
/// refuses the mutation in a nested block, as it does `MUTABLE_TM_ONLY_DEMOS`. Copied with
/// `NAMED_EQUALITY_DEMOS`.
const NAMED_EQUALITY_TM_ONLY_DEMOS: &[&str] = &[
    "enum Option<T> { None, Some(T) } let mut n = 1; let b = { n = n * 2; Option::Some(n) } == { n = n + 1; Option::Some(2) }; (n, b)",
];

/// A field that faults as its value is built: every strict leg faults before the comparison, and λ, which
/// demands the field to compare it with `1`, has no normal form. Copied with `NAMED_EQUALITY_DEMOS`.
const NAMED_EQUALITY_FAULT_DEMOS: &[&str] =
    &["enum Option<T> { None, Some(T) } Option::Some(head([])) == Option::Some(1)"];

/// The same field against `None`: the strict legs still fault building it, while λ, whose tags differ
/// first, never demands it and answers `false`, as it does for `[1, panic("x")] == [2, 3]`. Kept apart
/// as `MATCH_SKIPPED_FAULTS` is. Copied with `NAMED_EQUALITY_DEMOS`.
const NAMED_EQUALITY_SKIPPED_FAULTS: &[&str] =
    &["enum Option<T> { None, Some(T) } Option::Some(head([])) == Option::None"];

#[test]
fn three_way_oracle_on_named_equality() {
    for src in NAMED_EQUALITY_DEMOS {
        assert_three_way(src);
    }
    for src in ML_NAMED_EQUALITY_DEMOS {
        assert_both_modes_agree(src);
    }
}

#[test]
fn named_equality_demos_read_back_from_their_files() {
    read_back_from_files(NAMED_EQUALITY_DEMOS);
}

#[test]
fn named_equality_evaluates_each_operand_once_left_first_while_lambda_refuses() {
    for src in NAMED_EQUALITY_TM_ONLY_DEMOS {
        assert_eq!(run(src).unwrap(), run("(3, true)").unwrap(), "{src}");
        assert_tm_only(src);
    }
}

#[test]
fn three_way_named_equality_faults_diverge_on_all_backends() {
    for src in NAMED_EQUALITY_FAULT_DEMOS {
        assert_three_way_diverges(src);
    }
}

#[test]
fn lambda_can_skip_a_field_named_equality_never_demands() {
    for src in NAMED_EQUALITY_SKIPPED_FAULTS {
        let reference = run(src);
        assert!(matches!(&reference, Err(RunError::Runtime(e)) if e.message.contains("head")), "{src}: {reference:?}");
        let core = desugar(&parsed(Language::Redextape, src, &reference));
        let rxm = run_rxm(&lower_program(&core).expect("lowers to RXM"), RXM_CAPS);
        assert!(matches!(rxm, RxmRun::Fault(_)), "{src}: expected RXM fault, got {rxm:?}");
        let lambda = run_lambda(&core, 20_000);
        let LambdaRun::Reduced(nf) = lambda else { panic!("{src}: λ did not answer: {lambda:?}") };
        assert_eq!(decode(&nf, &Value::Bool(false)), Some(Value::Bool(false)), "{src}: λ result");
        for enc in [&Unary::default() as &dyn Encoding, &Binary::default()] {
            let result = run_tm_fitted(&core, enc, TmCaps { steps: 20_000, cells: 20_000 }).0;
            assert!(matches!(result, TmRun::HitCap), "{src}: expected TM fault loop, got {result:?}");
        }
        let symbolic = symbolic_leg(src, &core, TmCaps { steps: 20_000, cells: 20_000 });
        assert!(
            matches!(symbolic, SymbolicRun::HitCap),
            "{src}: expected the symbolic TM's fault loop, got {symbolic:?}"
        );
    }
}

/// The native oracles copy the named-equality lists, for the reason
/// `first_order_demos_stay_synced_across_every_copy` gives. `git grep -l 'const NAMED_EQUALITY_DEMOS' --
/// crates` finds every copy, and the count is asserted for the reason that test gives.
#[test]
fn named_equality_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("NAMED_EQUALITY_DEMOS", NAMED_EQUALITY_DEMOS.len()),
        ("ML_NAMED_EQUALITY_DEMOS", ML_NAMED_EQUALITY_DEMOS.len()),
        ("NAMED_EQUALITY_TM_ONLY_DEMOS", NAMED_EQUALITY_TM_ONLY_DEMOS.len()),
        ("NAMED_EQUALITY_FAULT_DEMOS", NAMED_EQUALITY_FAULT_DEMOS.len()),
        ("NAMED_EQUALITY_SKIPPED_FAULTS", NAMED_EQUALITY_SKIPPED_FAULTS.len()),
    ]);
}

/// The library's `Option` and the list methods that answer one or walk with loops: `take`, `skip`,
/// `concat` and `sort`; `get`, `first`, `last` and `find`; `any`, `all` and `find` stopping at the item
/// that decides, before a division by zero; the `Option` methods; an annotation, a variant as a function
/// and `any` standing in for `contains`; a program's own `Option`, of the library's shape, of another
/// shape (the methods that do not mention it still work) and as a `struct`; and programs whose own
/// `first`, `skip`, `reverse` and `insert` must not reach the library's. `tests/option_library.rs` pins
/// each value. `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list and the
/// three below; see `option_demos_stay_synced_with_every_copy`.
const OPTION_DEMOS: &[&str] = &[
    "([4, 5, 6].take(2), [4, 5].take(9), [4, 5].take(0))",
    "([4, 5, 6].skip(2), [4, 5].skip(9))",
    "[[1], [], [2, 3]].concat()",
    "([3, 1, 4, 1, 5].sort(), [].sort())",
    "let xs = [4, 5, 6]; [xs.get(0), xs.get(2), xs.get(3)]",
    "[[4, 5].first(), [4, 5].last(), [].first(), [].last()]",
    "[[1, 5, 7].find(|x| x > 4), [1, 5].find(|x| x > 9)]",
    "([1, 0].any(|x| 4 / x > 3), [1, 0].find(|x| 4 / x > 3), [9, 0].all(|x| 4 / x > 3))",
    "let o = [4, 5].first(); (o.unwrap_or(9), o.is_some(), o.is_none())",
    "let o = [].first(); (o.unwrap_or(9), o.is_some(), o.is_none())",
    "[[1, 5].first().and_then(|x| Option::Some(x + 1)), [0, 5].get(1).and_then(|x| [7, 8].get(x))]",
    "let x: Option<Nat> = Option::None; x",
    "[1, 2].map(Option::Some)",
    "[[1], []].map(|xs| xs.first())",
    "let x = 5; [1, 5, 2].any(|y| y == x)",
    "enum Option<A> { None, Some(A) } [1, 5].find(|x| x > 4).unwrap_or(0)",
    "enum Option<T> { Some(T), None } ([1, 5].any(|x| x > 4), Option::Some(1))",
    "struct Option { x: Nat } ([3, 1].sort(), Option { x: 3 }.x)",
    "fn first(x) { x + 10 } fn skip(a) { a } fn reverse(x) { x } [4, 5, 6].get(1)",
    "fn insert(a, b) { 0 } ([3, 1, 2].sort(), insert(1, 2))",
    "Option::Some(1) == Option::None",
];

/// λ stops at `MAX_REDUCTION_STEPS` on eight items of `sort` and sixteen of `concat`; the reference, every
/// TM leg and the rxm interpreter finish.
const OPTION_LAMBDA_CAPPED_DEMOS: &[&str] =
    &["[1, 2, 3, 4, 5, 6, 7, 8].sort()", "[[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12], [13, 14, 15, 16]].concat()"];

/// A closure that calls `any` with a closure of its own, passed to `map`: the call graph through `map`'s and
/// `any`'s dispatchers is a cycle, which `defunc` emits as one binding group, so every leg gives `[false, true]`.
const OPTION_NESTED_CLOSURE_DEMOS: &[&str] = &["[[1, 2], [3]].map(|xs| xs.any(|x| x > 2))"];

/// `any` asks of the zero only because no earlier item decided: a division by zero on every leg.
const OPTION_FAULT_DEMOS: &[&str] = &["[1, 0].any(|x| 4 / x > 5)"];

#[test]
fn three_way_oracle_on_option_and_the_new_list_methods() {
    for src in OPTION_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn option_demos_read_back_from_their_files() {
    read_back_from_files(OPTION_DEMOS);
}

#[test]
fn the_tm_legs_run_the_option_demos_lambda_cannot_finish() {
    for src in OPTION_LAMBDA_CAPPED_DEMOS {
        let reference = run(src);
        let core = desugar(&parsed(Language::Redextape, src, &reference));
        assert_mints_no_bindable_name(Language::Redextape, src, &core);
        assert!(matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::HitCap), "λ finished {src}");
        assert_tm_legs_match(src, reference, &core);
    }
}

#[test]
fn every_leg_runs_a_closure_calling_any_inside_map() {
    for src in OPTION_NESTED_CLOSURE_DEMOS {
        assert_eq!(run(src).unwrap_or_else(|e| panic!("{src}: {e:?}")), run("[false, true]").unwrap(), "{src}");
        assert_three_way(src);
    }
}

#[test]
fn three_way_option_faults_diverge_on_all_backends() {
    for src in OPTION_FAULT_DEMOS {
        assert!(
            matches!(run(src), Err(RunError::Runtime(e)) if e.message.contains("division by zero")),
            "the reference must fault on {src}"
        );
        assert_three_way_diverges(src);
    }
}

/// The native oracles copy `OPTION_DEMOS` and the three lists after it, as they copy `ENUM_DEMOS`.
#[test]
fn option_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("OPTION_DEMOS", OPTION_DEMOS.len()),
        ("OPTION_LAMBDA_CAPPED_DEMOS", OPTION_LAMBDA_CAPPED_DEMOS.len()),
        ("OPTION_NESTED_CLOSURE_DEMOS", OPTION_NESTED_CLOSURE_DEMOS.len()),
        ("OPTION_FAULT_DEMOS", OPTION_FAULT_DEMOS.len()),
    ]);
}

/// `flat_map`, `enumerate`, `sort_by` and `contains`, `min` and `max`, and `Option`'s `map`: sixteen items
/// from four lists, both numeric types, ties left in order, code points and strings a unary field holds, a
/// program whose own `max` or `contains` is the one its calls reach, a captured `i` or `count` and a
/// `let mut f`, which the library leaves alone, and the methods beside an alias, a `?`, labels and a
/// `let … else`.
/// `tests/list_methods.rs` pins each value. `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs`
/// copy this list and the two below; see `list_method_demos_stay_synced_with_every_copy`.
const LIST_METHOD_DEMOS: &[&str] = &[
    "[1, 2, 3].flat_map(|x| [x, x * 10])",
    "([[1, 2], [], [3]].flat_map(|xs| xs), [].flat_map(|x| [x]))",
    "[[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12], [13, 14, 15, 16]].flat_map(|xs| xs)",
    "[7, 8, 9].enumerate()",
    "(3.min(4), 3.max(4), (-3).min(2), (-3).max(2), 5.max(5))",
    "let n: Nat = 5; (3.max(n) - 9, 3.max(n), n.max(3), n.min(2), 3.min(n))",
    "fn clamp(n, lo, hi) { n.max(lo).min(hi) } [clamp(-5, 0, 9), clamp(12, 0, 9)]",
    "[(2, 1), (1, 2), (2, 3), (1, 4)].sort_by(|a, b| a.0 < b.0)",
    "([3, -1, 2].contains(-1), [3, -1, 2].contains(1), [].contains(0))",
    "let n: Nat = 2; ([1, 2].contains(n), [1, 3].contains(n), ['1', '2'].contains('3'))",
    "([\"1\", \"23\"].contains(\"23\"), [\"1\", \"23\"].contains(\"2\"), [\"1\"].contains(\"\"))",
    "([4, 5].first().map(|x| x + 1), [].first().map(|x| x + 1))",
    "[Option::Some(1), Option::None].map(|o| o.map(|x| x + 1))",
    "fn max(a, b) { 7 } fn g(a) { a.max(1) } (g(2), 3.max(4))",
    "fn g(xs) { xs.contains(3) } fn contains(xs, x) { 5 } (g([3]), [1].contains(2))",
    "let i = 3; ([1].map(|x| x + i), [1].enumerate(), [4].get(0))",
    "fn f(xs, count) { xs.enumerate().map(|p| p.0 + count) } f([5, 6], 2)",
    "let mut f = 1; f = f + 1; [f, 1].sort_by(|a, b| a < b)",
    "type Nums = List<Int>; fn best(xs: Nums) -> Option<Int> { let x = xs.first().map(|x| x + 1)?; Option::Some(x.max(3)) } (best([1]), best([5]), best([]))",
    "let mut s = 0; 'rows: for (i, row) in [[1, 2], [3, 4], [5]].enumerate() { for x in row { if x == 4 { continue 'rows; } if i > 1 { break 'rows; } s += x; } } s",
    "fn f(xs) { let n @ 2..=9 = xs.fold(0, |a, b| a.max(b)) else { return -1; }; n.min(5) } (f([1]), f([7, 3]), f([4]))",
];

/// λ stops at `MAX_REDUCTION_STEPS` on eight items of `sort_by`, and the unary machine as built at
/// `TM_DEFAULT_CAPS`; the reference and the binary and symbolic machines sort them.
const LIST_METHOD_CAPPED_DEMOS: &[&str] = &["[1, 2, 3, 4, 5, 6, 7, 8].sort_by(|a, b| a < b)"];

/// Letters, whose code points no unary field holds: every other leg runs them.
const LIST_METHOD_LETTER_DEMOS: &[&str] = &[
    "[\"pear\", \"fig\", \"apple\"].sort_by(|a, b| a.len() < b.len())",
    "(['a', 'z'].contains('z'), ['a', 'z'].contains('b'))",
];

#[test]
fn three_way_oracle_on_the_list_and_option_methods() {
    for src in LIST_METHOD_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn list_method_demos_read_back_from_their_files() {
    read_back_from_files(LIST_METHOD_DEMOS);
}

#[test]
fn list_method_capped_demos_cap_only_lambda_and_unary() {
    for src in LIST_METHOD_CAPPED_DEMOS {
        let reference = run(src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        let core = desugar(&parsed(Language::Redextape, src, &run(src)));
        assert_mints_no_bindable_name(Language::Redextape, src, &core);
        assert!(matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::HitCap), "λ finished {src}");
        let unary = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0;
        assert!(matches!(unary, TmRun::HitCap), "the unary leg must stop at its cap on {src}, not {unary:?}");
        assert_eq!(tm_val_with(src, &Binary::default()).as_ref(), Some(&reference), "binary-TM for: {src}");
        assert_eq!(symbolic_val(src).as_ref(), Some(&reference), "symbolic-TM for: {src}");
    }
}

#[test]
fn list_method_letters_overflow_only_the_unary_leg() {
    for src in LIST_METHOD_LETTER_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
    }
}

/// The native oracles copy the three lists, as they copy `ENUM_DEMOS`.
#[test]
fn list_method_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("LIST_METHOD_DEMOS", LIST_METHOD_DEMOS.len()),
        ("LIST_METHOD_CAPPED_DEMOS", LIST_METHOD_CAPPED_DEMOS.len()),
        ("LIST_METHOD_LETTER_DEMOS", LIST_METHOD_LETTER_DEMOS.len()),
    ]);
}

/// The string methods, in digits so unary's field holds every code point: `split` with empty pieces, on the
/// empty string and on a lone separator; `starts_with` a prefix, a longer string, the empty one and a later
/// match; `trim_ascii` keeping what lies between the ends, on tabs and line breaks, and leaving a vertical
/// tab; `join` with an empty part, of no parts and of one; `sort` with a string before a longer one it begins;
/// a closure that captures a `piece`, which `defunc` would take for a `let mut` of that name in `split`; and the
/// methods beside `contains`, which settles the list `sort` is on, an alias, a `?` and labels.
/// `tests/string_methods.rs` pins each value. `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs`
/// copy this list and the three below; see `string_method_demos_stay_synced_with_every_copy`.
const STRING_METHOD_DEMOS: &[&str] = &[
    "\"1,,2,\".split(',')",
    "\"\".split(',')",
    "\",\".split(',')",
    "(\"123\".starts_with(\"12\"), \"12\".starts_with(\"123\"), \"12\".starts_with(\"\"), \"12\".starts_with(\"2\"))",
    "\"  1 2 \".trim_ascii()",
    "\" 1\\t2 \".trim_ascii()",
    "(\"\\t\\n\".trim_ascii(), \"\".trim_ascii(), \"12\".trim_ascii())",
    "\"\\u{b}1\\u{b}\".trim_ascii()",
    "[\"1\", \"\", \"23\"].join(\", \")",
    "([].join(\",\"), [\"1\"].join(\",\"))",
    "\"1,2,3\".split(',').join(\"-\")",
    "[\"3\", \"12\", \"1\", \"\", \"2\"].sort()",
    "\"1,2\".split(',').map(|piece| [\"2\"].any(|w| w == piece))",
    "fn f(xs) { (xs.contains(\"2\"), xs.sort()) } f(\"2,1\".split(','))",
    "type Parts = List<String>; fn second(s: String) -> Option<String> { let parts: Parts = s.split(','); Option::Some(parts.get(1)?) } (second(\"1,2\"), second(\"1\"))",
    "let mut n = 0; 'parts: for p in \"1,,2\".split(',') { for c in chars(p) { if c == '2' { break 'parts; } n += 1; } if p.starts_with(\"1\") { continue 'parts; } n += 5; } n",
];

/// The string methods on letters, which overflow unary's field: every other leg runs them. λ finishes each
/// only as the library writes its loops, so a slip there stops here at λ's cap.
const STRING_METHOD_LETTER_DEMOS: &[&str] = &[
    "\"a,,b,\".split(',')",
    "\"one two three\".split(' ')",
    "(\"redextape\".starts_with(\"red\"), \"redextape\".starts_with(\"tape\"))",
    "\"  hello, world  \".trim_ascii()",
    "[\"one\", \"two\", \"three\"].join(\", \")",
    "[\"one\", \"two\", \"three\", \"four\", \"five\"].join(\", \")",
    "[\"pear\", \"fig\", \"apple\", \"figs\"].sort()",
    "([\"zz\", \"z\", \"a\", \"Z\"].sort(), \"Z\" < \"a\")",
];

/// λ stops at `MAX_REDUCTION_STEPS` on eight strings in descending order; the reference, every TM leg and the
/// rxm interpreter sort them.
const STRING_METHOD_LAMBDA_CAPPED_DEMOS: &[&str] = &["[\"7\", \"6\", \"5\", \"4\", \"3\", \"2\", \"1\", \"0\"].sort()"];

/// Unary as built stops at its step cap on this one, and finishes it at `-O 2`; every other leg runs it.
const STRING_METHOD_UNARY_CAPPED_DEMOS: &[&str] = &["\"1,20,3\".split(',').map(|p| p.parse_nat()).sum()"];

#[test]
fn three_way_oracle_on_string_methods() {
    for src in STRING_METHOD_DEMOS {
        assert_three_way(src);
    }
}

#[test]
fn string_method_demos_read_back_from_their_files() {
    read_back_from_files(STRING_METHOD_DEMOS);
}

#[test]
fn string_methods_on_letters_overflow_only_the_unary_leg() {
    for src in STRING_METHOD_LETTER_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::Overflow), "Overflow");
    }
}

#[test]
fn the_tm_legs_sort_the_strings_lambda_cannot_finish() {
    for src in STRING_METHOD_LAMBDA_CAPPED_DEMOS {
        let reference = run(src);
        let core = desugar(&parsed(Language::Redextape, src, &reference));
        assert_mints_no_bindable_name(Language::Redextape, src, &core);
        assert!(matches!(run_lambda(&core, MAX_REDUCTION_STEPS), LambdaRun::HitCap), "λ finished {src}");
        assert_tm_legs_match(src, reference, &core);
    }
}

#[test]
fn a_split_parsed_and_summed_caps_only_the_unary_leg() {
    for src in STRING_METHOD_UNARY_CAPPED_DEMOS {
        assert_unary_stops(src, |t| matches!(t, TmRun::HitCap), "HitCap");
    }
}

/// The native oracles copy `STRING_METHOD_DEMOS` and the three lists after it, as they copy `ENUM_DEMOS`.
#[test]
fn string_method_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("STRING_METHOD_DEMOS", STRING_METHOD_DEMOS.len()),
        ("STRING_METHOD_LETTER_DEMOS", STRING_METHOD_LETTER_DEMOS.len()),
        ("STRING_METHOD_LAMBDA_CAPPED_DEMOS", STRING_METHOD_LAMBDA_CAPPED_DEMOS.len()),
        ("STRING_METHOD_UNARY_CAPPED_DEMOS", STRING_METHOD_UNARY_CAPPED_DEMOS.len()),
    ]);
}

/// rxML's `List` module, every leg in both modes: each function but the folds, a library function bound
/// to a name and passed as a value, a constructor named `List` beside the module, and a user `map` whose
/// cons arm calls `List.map`, which gives `[3; 5; 7]` if either captured the other. The native and LLVM
/// oracles copy this list and the five below; see `ml_library_demos_stay_synced_with_every_copy`.
const ML_LIBRARY_DEMOS: &[&str] = &[
    "let main = List.length [1; 2; 3]",
    "let main = List.rev [1; 2; 3]",
    "let main = List.append [1; 2] [3]",
    "let add a b = a + b let main = List.map (add 1) [3; 1; 2]",
    "let main = List.filter (fun n -> n > 1) [3; 1; 2]",
    "let main = List.exists (fun n -> n > 2) [1; 3]",
    "let main = List.for_all (fun n -> n > 0) [1; 0]",
    "let main = List.concat [[1]; []; [2; 3]]",
    "let main = List.nth [5; 6; 7] 1",
    "let main = List.hd (List.tl [1; 2])",
    "let main = let g = List.length in g [1; 2] + g []",
    "let main = List.map List.length [[1]; []; [2; 3]]",
    "type box = List of int | Empty let get b = match b with List n -> n | Empty -> 0 \
     let main = get (List 4) + List.length [1; 2]",
    "let rec map f xs = match xs with [] -> [] | x :: rest -> f x + 1 :: List.map f rest \
     let main = map (fun n -> n * 2) [1; 2; 3]",
    "let main = List.map fst [(1, true); (2, false)]",
];

/// The folds: curried, the unary TM stops at `TM_DEFAULT_CAPS` while every other leg answers; all at
/// once, every leg answers. The `11` and `1` folds give `13` and `4` run from the wrong end.
const ML_LIBRARY_UNARY_CAPPED_DEMOS: &[&str] = &[
    "let add a b = a + b let main = List.fold_left add 0 [1; 2; 3]",
    "let main = List.fold_left (fun acc x -> acc * 2 + x) 0 [1; 0; 1; 1]",
    "let main = List.fold_right (fun x acc -> acc * 2 + x) [1; 0; 0] 0",
    "let add a b = a + b let main = let g = List.fold_left in let s = g add 0 in s [1; 2; 3]",
];

/// A fold over a map: curried, both char TMs stop at `TM_DEFAULT_CAPS` while every other leg answers; all
/// at once, every leg answers.
const ML_LIBRARY_TM_CAPPED_DEMOS: &[&str] =
    &["let add a b = a + b let main = List.fold_left add 0 (List.map (add 1) [3; 1; 2])"];

/// A library function partially applied to a closure and called later, and one mapped over a list:
/// every leg answers in both modes. All at once, the call graph through `List.map`'s dispatchers is a
/// cycle, which `defunc` emits as one binding group, as it does redextape's `ys.map(…)` inside a closure.
const ML_LIBRARY_PARTIAL_CLOSURE_DEMOS: &[&str] = &[
    "let main = let g = List.map (fun n -> n + 1) in g [1; 2]",
    "let main = List.map (List.map (fun n -> n + 1)) [[1]; [2]]",
];

/// A function that calls itself in a closure it passes to `List.fold_left`: in both modes the function
/// and the fold's dispatcher are a cycle, which `defunc` emits as one binding group. Curried, the unary TM
/// stops at `TM_DEFAULT_CAPS` while every other leg answers, as it does on the folds; all at once, every
/// leg answers.
const ML_LIBRARY_FOLD_RECURSION_DEMOS: &[&str] =
    &["let rec tri n = List.fold_left (fun acc k -> acc + tri k) n (if n = 0 then [] else [n - 1]) let main = tri 3"];

/// The library's faults, which are its builtins': `head of empty list` and `tail of empty list`.
const ML_LIBRARY_FAULT_DEMOS: &[&str] =
    &["let main = List.hd []", "let main = List.tl []", "let main = List.nth [1] 3"];

const CURRIED: Options = Options { currying: Currying::Curried };
const ALL_AT_ONCE: Options = Options { currying: Currying::AllAtOnce };

#[test]
fn ml_library_demos_agree_on_every_leg_in_both_modes() {
    for src in ML_LIBRARY_DEMOS {
        assert_both_modes_agree(src);
    }
}

#[test]
fn ml_library_folds_cap_only_the_unary_leg_curried_and_run_everywhere_all_at_once() {
    for src in ML_LIBRARY_UNARY_CAPPED_DEMOS {
        assert_unary_stops_with(Language::Ml, CURRIED, src, |t| matches!(t, TmRun::HitCap), "HitCap");
        assert_three_way_with(Language::Ml, ALL_AT_ONCE, src);
    }
}

#[test]
fn ml_library_fold_over_a_map_caps_both_char_tms_curried_and_runs_everywhere_all_at_once() {
    for src in ML_LIBRARY_TM_CAPPED_DEMOS {
        assert_tm_capped_with(Language::Ml, CURRIED, src);
        assert_three_way_with(Language::Ml, ALL_AT_ONCE, src);
    }
}

#[test]
fn ml_library_closures_over_a_partial_library_call_run_in_both_modes() {
    for src in ML_LIBRARY_PARTIAL_CLOSURE_DEMOS {
        assert_both_modes_agree(src);
    }
}

#[test]
fn ml_library_recursion_through_a_fold_closure_runs_in_both_modes() {
    for src in ML_LIBRARY_FOLD_RECURSION_DEMOS {
        assert_unary_stops_with(Language::Ml, CURRIED, src, |t| matches!(t, TmRun::HitCap), "HitCap");
        assert_three_way_with(Language::Ml, ALL_AT_ONCE, src);
        for options in both_modes() {
            assert_eq!(reference_value(options, src), Value::Int(6), "{src}");
        }
    }
}

#[test]
fn ml_library_faults_diverge_on_all_backends_in_both_modes() {
    for src in ML_LIBRARY_FAULT_DEMOS {
        for options in both_modes() {
            assert_three_way_diverges_with(Language::Ml, options, src);
        }
    }
}

/// The values the folds and the user `map` must give, which a fold run from the wrong end or a capture
/// between the two `map`s changes.
#[test]
fn ml_library_folds_and_a_users_map_give_their_values() {
    for (src, want) in [
        (ML_LIBRARY_UNARY_CAPPED_DEMOS[1], Value::Int(11)),
        (ML_LIBRARY_UNARY_CAPPED_DEMOS[2], Value::Int(1)),
        (
            ML_LIBRARY_DEMOS[13],
            Value::Cons(
                std::rc::Rc::new(Value::Int(3)),
                std::rc::Rc::new(Value::Cons(
                    std::rc::Rc::new(Value::Int(4)),
                    std::rc::Rc::new(Value::Cons(std::rc::Rc::new(Value::Int(6)), std::rc::Rc::new(Value::Nil))),
                )),
            ),
        ),
        (
            ML_LIBRARY_DEMOS[14],
            Value::Cons(
                std::rc::Rc::new(Value::Int(1)),
                std::rc::Rc::new(Value::Cons(std::rc::Rc::new(Value::Int(2)), std::rc::Rc::new(Value::Nil))),
            ),
        ),
    ] {
        for options in both_modes() {
            assert_eq!(reference_value(options, src), want, "{src} ({options:?})");
        }
    }
}

/// The native oracles copy the six rxML library lists.
#[test]
fn ml_library_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("ML_LIBRARY_DEMOS", ML_LIBRARY_DEMOS.len()),
        ("ML_LIBRARY_UNARY_CAPPED_DEMOS", ML_LIBRARY_UNARY_CAPPED_DEMOS.len()),
        ("ML_LIBRARY_TM_CAPPED_DEMOS", ML_LIBRARY_TM_CAPPED_DEMOS.len()),
        ("ML_LIBRARY_PARTIAL_CLOSURE_DEMOS", ML_LIBRARY_PARTIAL_CLOSURE_DEMOS.len()),
        ("ML_LIBRARY_FOLD_RECURSION_DEMOS", ML_LIBRARY_FOLD_RECURSION_DEMOS.len()),
        ("ML_LIBRARY_FAULT_DEMOS", ML_LIBRARY_FAULT_DEMOS.len()),
    ]);
}

/// rxML's `option`, `Option` and `String` modules, the new `List` functions, the pipes `|>` and `@@` and
/// `as` patterns, every leg in both modes: the built-in `option` beside a program's own and beside a
/// type whose constructor is named `None`, each `Option` function, each new `List` function, `String` on
/// digits only (the unary TM holds a code below 64), pipes into a library function, a lambda and a
/// partial application, `as` on a list, a tuple, a variant's field, alternatives and a `let`, and records
/// through `Option.map`, named by `as` and read on either side of a pipe. The native and LLVM oracles
/// copy this list and the three below; see
/// `ml_option_pipe_as_demos_stay_synced_with_every_copy`.
const ML_OPTION_PIPE_AS_DEMOS: &[&str] = &[
    "let main = Some 3",
    "let main = None",
    "let none (u : nat) : nat option = None let main = none 0",
    "let main = Some 1 = None",
    "let main = Some 2 = Some 2",
    "type 'a option = None | Some of 'a let main = Option.value 0 (Some 4)",
    "type 'a option = Some of 'a | None let main = (List.length [1; 2], Some 3)",
    "type choice = None | One of nat \
     let main = (Option.is_none (List.find_opt (fun x -> x > 9) [1; 2]), None)",
    "let main = Option.map (fun x -> x + 1) (Some 4)",
    "let main = Option.map (fun x -> x + 1) None",
    "let main = Option.bind (Some 3) (fun x -> if x > 2 then Some (x * 2) else None)",
    "let main = Option.value 9 None",
    "let main = (Some 4 |> Option.value 0, None |> Option.value 9)",
    "let main = (Option.is_some (Some 1), Option.is_none None, Option.to_list (Some 2), Option.join (Some (Some 3)))",
    "let main = List.find_opt (fun x -> x > 3) [1; 4; 6]",
    "let main = List.find_opt (fun x -> x > 9) [1; 4]",
    "let main = (List.nth_opt [5; 6] 1, List.nth_opt [5; 6] 5)",
    "let main = List.combine [1; 2] [3; 4]",
    "let main = List.split [(1, true); (2, false)]",
    "let main = List.partition (fun x -> x > 2) [1; 3; 2; 4]",
    "let main = String.length \"123\"",
    "let main = String.cat \"12\" \"3\"",
    "let main = String.concat \"-\" []",
    "let main = String.make 3 '1'",
    "let main = [1; 2; 3] |> List.map (fun x -> x + 1) |> List.length",
    "let main = 1 + 2 |> (fun x -> x * 3)",
    "let add a b = a + b let main = 1 |> add 2",
    "let inc x = x + 1 let dbl x = x * 2 let main = inc @@ dbl @@ 3 + 1",
    "let main = List.length @@ List.map (fun x -> x + 1) [1; 2]",
    "let main = 2 |> fun n -> n * 5",
    "let main = [1; 2] |> List.length = 2",
    "let apply (f : nat -> (nat -> nat)) x = x |> f 2 let main = apply (fun a -> fun b -> a * 10 + b) 3",
    "let main = match [1; 2; 3] with h :: _ as all -> (h, List.length all) | [] -> (0, 0)",
    "let main = match (2, 5) with (a, _) as p -> a + snd p",
    "let main = match Some [3; 4] with Some (h :: _ as xs) -> h + List.length xs | _ -> 0",
    "let main = (function 1 | 2 as n -> n * 10 | _ -> 0) 2",
    "let main = match [1; 9] with (1 :: _ as xs) | (2 :: _ as xs) -> List.length xs | _ -> 0",
    "let main = match (1, 7) with (1, (_ as a)) | (_ as a, 1) -> a | _ -> 0",
    "let main = match (1, 7) with (x, _ as a) -> fst a + x",
    "let main = match (Some 3, 4) with (Some _ as o, _) -> o | _ -> None",
    "let main = let (a, ((b, _) as q)) = (1, (2, 3)) in a + b + snd q",
    "let main = let (a, (b, _) as p) = (1, (2, 3)) in a + b + fst p",
    "let g (a, b as p) (x as y) c = a + b + fst p + x + y + c let main = g (1, 2) 3 4",
    "let main = (fun ((a, b) as p) -> snd p + a) (1, 2)",
    "type point = { x : nat; y : nat } \
     let main = Some { x = 3; y = 4 } |> Option.map (fun p -> p.x) |> Option.value 0",
    "type point = { x : nat; y : nat } let main = match { x = 2; y = 5 } with p as q -> p.x + q.y",
    "type point = { x : nat; y : nat } let inc n = n + 1 \
     let main = let p = { x = 4; y = 1 } in (p.x |> inc, inc @@ p.y)",
];

/// Curried, the unary TM stops at `TM_DEFAULT_CAPS` on `List.mapi` and a three-item `String.concat`
/// while every other leg answers; all at once, every leg answers.
const ML_OPTION_PIPE_AS_UNARY_CAPPED_DEMOS: &[&str] =
    &["let main = List.mapi (fun i x -> i * 10 + x) [4; 5; 6]", "let main = String.concat \"-\" [\"1\"; \"2\"; \"3\"]"];

/// Letters past the unary TM's 64 codes: in both modes the unary TM overflows and every other leg answers.
const ML_OPTION_PIPE_AS_LETTER_DEMOS: &[&str] = &["let main = String.cat \"hi\" \"!\""];

/// `List.combine` on lists of two lengths reaches `head []`, and a pipe evaluates its left side first,
/// so the division faults before `head []`, the function, is evaluated.
const ML_OPTION_PIPE_AS_FAULT_DEMOS: &[&str] = &["let main = List.combine [1] [2; 3]", "let main = (1 / 0) |> head []"];

#[test]
fn ml_option_pipe_as_demos_agree_on_every_leg_in_both_modes() {
    for src in ML_OPTION_PIPE_AS_DEMOS {
        assert_both_modes_agree(src);
    }
}

#[test]
fn ml_option_pipe_as_demos_cap_only_the_unary_leg_curried_and_run_everywhere_all_at_once() {
    for src in ML_OPTION_PIPE_AS_UNARY_CAPPED_DEMOS {
        assert_unary_stops_with(Language::Ml, CURRIED, src, |t| matches!(t, TmRun::HitCap), "HitCap");
        assert_three_way_with(Language::Ml, ALL_AT_ONCE, src);
    }
}

#[test]
fn ml_string_letters_overflow_only_the_unary_leg_in_both_modes() {
    for src in ML_OPTION_PIPE_AS_LETTER_DEMOS {
        for options in both_modes() {
            assert_unary_stops_with(Language::Ml, options, src, |t| matches!(t, TmRun::Overflow), "Overflow");
        }
    }
}

#[test]
fn ml_option_pipe_as_faults_diverge_on_all_backends_in_both_modes() {
    for (src, message) in ML_OPTION_PIPE_AS_FAULT_DEMOS.iter().zip(["head of empty list", "division by zero"]) {
        for options in both_modes() {
            assert!(
                matches!(run_with(Language::Ml, options, src), Err(RunError::Runtime(e)) if e.message == message),
                "{src} ({options:?}) must fault with {message}"
            );
            assert_three_way_diverges_with(Language::Ml, options, src);
        }
    }
}

/// The native oracles copy the four rxML option, pipe and `as` lists.
#[test]
fn ml_option_pipe_as_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("ML_OPTION_PIPE_AS_DEMOS", ML_OPTION_PIPE_AS_DEMOS.len()),
        ("ML_OPTION_PIPE_AS_UNARY_CAPPED_DEMOS", ML_OPTION_PIPE_AS_UNARY_CAPPED_DEMOS.len()),
        ("ML_OPTION_PIPE_AS_LETTER_DEMOS", ML_OPTION_PIPE_AS_LETTER_DEMOS.len()),
        ("ML_OPTION_PIPE_AS_FAULT_DEMOS", ML_OPTION_PIPE_AS_FAULT_DEMOS.len()),
    ]);
}

/// rxML record patterns: shorthand fields in a parameter, a nested pattern with a guard and fields left out,
/// a `let` with an `as` and a renamed field, `function` arms over an `option` and a `::`, one in
/// `List.map`'s lambda, a polymorphic record, two patterned parameters applied in parts, a `let rec`, an
/// or-pattern whose sides bind one name from different fields, and a later parameter that hides a field's
/// name. `redextape-native/tests/native_oracle.rs` and `llvm_oracle.rs` copy this list and the three
/// below; see `ml_record_pattern_demos_stay_synced_with_every_copy`.
const ML_RECORD_PATTERN_DEMOS: &[&str] = &[
    "type point = { x : int; y : int } let dist { x; y } = x * x + y * y let main = dist { x = 3; y = 4 }",
    "type point = { x : int; y : int } type seg = { a : point; b : point } let f s = match s with \
     | { b = { x = 0; _ }; _ } -> 1 | { a = { y }; b = { x; _ } } when x > y -> x - y | { a; _ } -> a.x \
     let main = f { a = { x = 5; y = 6 }; b = { x = 9; y = 7 } }",
    "type point = { x : int; y : int } let main = let ({ y = b; _ } as p) = { x = 3; y = 4 } in let { x } = p in \
     (x, b, p.y)",
    "type bag = { tag : int option; items : int list } let pick = function | { tag = Some n; _ } -> n \
     | { items = h :: _; tag = None } -> h | _ -> 0 \
     let main = (pick { tag = Some 7; items = [] }, pick { tag = None; items = [3; 4] }, pick { tag = None; items \
     = [] })",
    "type point = { x : int; y : int } let main = List.map (fun { x; _ } -> x) [{ x = 1; y = 2 }; { x = 3; y = 4 }]",
    "type 'a box = { value : 'a } let unbox { value } = value \
     let main = (unbox { value = 5 }, unbox { value = true })",
    "type point = { x : int; y : int } let add { x; _ } { y; _ } = x + y let g = add { x = 1; y = 2 } \
     let main = g { x = 3; y = 4 }",
    "type st = { n : int; acc : int } \
     let rec run { n; acc } = if n = 0 then acc else run { n = n - 1; acc = acc + n } \
     let main = run { n = 3; acc = 0 }",
    "type point = { x : int; y : int } let f p = match p with { x = 1; y } | { x = y; _ } -> y \
     let main = (f { x = 1; y = 8 }, f { x = 5; y = 8 })",
    "type point = { x : int; y : int } let f { x; y } x = x + y let main = f { x = 1; y = 2 } 10",
];

/// rxML abbreviations: a tuple's in a pattern and a result, a group read backwards, a variant that holds
/// itself through one, a function's as a parameter, one that makes a function's result a function, a
/// record's, an `option`'s, `nat`'s, whose `-` stops at 0, and one that takes the name `option` itself.
const ML_ABBREVIATION_DEMOS: &[&str] = &[
    "type pair = int * int let swap ((a, b) : pair) : pair = (b, a) let main = swap (3, 4)",
    "type row = cell list and cell = int * bool let rec total (r : row) = match r with | [] -> 0 \
     | (n, true) :: t -> n + total t | _ :: t -> total t let main = total [(4, true); (5, false); (6, true)]",
    "type tree = Node of int * kids and kids = tree list let rec sum t = match t with Node (v, ks) -> v + sums ks \
     and sums (ks : kids) = match ks with [] -> 0 | k :: r -> sum k + sums r \
     let main = sum (Node (1, [Node (2, []); Node (4, [])]))",
    "type op = int -> int -> int let apply (f : op) x y = f x y let main = apply (fun a b -> a * b) 3 4",
    "type unop = int -> int let add : int -> unop = fun a -> fun b -> a + b let main = (add 1) 2",
    "type point = { x : int; y : int } type p = point let right (q : p) : p = { q with x = q.x + 1 } \
     let main = right { x = 5; y = 1 }",
    "type found = int option let or_nine (f : found) = match f with Some n -> n | None -> 9 \
     let main = (or_nine (Some 2), or_nine None)",
    "type size = nat let less (n : size) : size = n - 5 let main = less 3",
    "type option = int let next (x : option) = x + 1 let main = next 3",
];

/// rxML's `(e : t)` around a nullary constructor, `nat` arithmetic, a function name, a parameter whose field
/// is read, a lambda, a constructor's tuple payload, `[]`, and both sides of a `|>`.
const ML_ANNOTATED_DEMOS: &[&str] = &[
    "let main = ((None : int option), (3 - 5 : nat), 3 - 5)",
    "let add x y = x + y let g = (add : int -> int -> int) let h = g 1 let main = h 2",
    "type point = { x : int; y : int } let up p = (p : point).y let main = up { x = 1; y = 7 }",
    "let main = List.map (fun x -> x + 1 : int -> int) [1; 2]",
    "let main = Some (1, 2 : int * int)",
    "let main = ([] : int list) = []",
    "let add x y = x + y let main = (3 : int) |> (add 1 : int -> int)",
];

/// A field a record pattern leaves out and an annotated value each divide by zero: the reference faults, and
/// λ and every TM diverge, as `FAULT_DEMOS` do.
const ML_RECORD_PATTERN_FAULT_DEMOS: &[&str] = &[
    "type point = { x : int; y : int } let main = let { x; _ } = { x = 1; y = 1 / 0 } in x",
    "let main = (1 / 0 : int)",
];

#[test]
fn ml_record_pattern_demos_agree_on_every_leg_in_both_modes() {
    for src in ML_RECORD_PATTERN_DEMOS {
        assert_both_modes_agree(src);
    }
}

#[test]
fn ml_abbreviation_demos_agree_on_every_leg_in_both_modes() {
    for src in ML_ABBREVIATION_DEMOS {
        assert_both_modes_agree(src);
    }
}

#[test]
fn ml_annotated_demos_agree_on_every_leg_in_both_modes() {
    for src in ML_ANNOTATED_DEMOS {
        assert_both_modes_agree(src);
    }
}

#[test]
fn ml_record_pattern_faults_diverge_on_every_leg_in_both_modes() {
    for src in ML_RECORD_PATTERN_FAULT_DEMOS {
        for options in both_modes() {
            assert!(
                matches!(run_with(Language::Ml, options, src), Err(RunError::Runtime(e)) if e.message == "division by zero"),
                "{src} ({options:?})"
            );
            assert_three_way_diverges_with(Language::Ml, options, src);
        }
    }
}

/// Each demo's value and type as rxML spells them, in both modes: a type shows what an abbreviation stands
/// for.
#[test]
fn ml_record_pattern_and_abbreviation_demos_print_their_values_in_ml_spelling() {
    /// A demo list and, for each program in it, its value and type.
    type Printed = (&'static [&'static str], &'static [(&'static str, &'static str)]);
    let want: [Printed; 3] = [
        (
            ML_RECORD_PATTERN_DEMOS,
            &[
                ("25", "int"),
                ("3", "int"),
                ("(3, 4, 4)", "int * int * int"),
                ("(7, 3, 0)", "int * int * int"),
                ("[1; 3]", "int list"),
                ("(5, true)", "int * bool"),
                ("5", "int"),
                ("6", "int"),
                ("(8, 5)", "int * int"),
                ("12", "int"),
            ],
        ),
        (
            ML_ABBREVIATION_DEMOS,
            &[
                ("(4, 3)", "int * int"),
                ("10", "int"),
                ("7", "int"),
                ("12", "int"),
                ("3", "int"),
                ("{ x = 6; y = 1 }", "point"),
                ("(2, 9)", "int * int"),
                ("0", "nat"),
                ("4", "int"),
            ],
        ),
        (
            ML_ANNOTATED_DEMOS,
            &[
                ("(None, 0, -2)", "int option * nat * int"),
                ("3", "int"),
                ("7", "int"),
                ("[2; 3]", "int list"),
                ("Some (1, 2)", "(int * int) option"),
                ("true", "bool"),
                ("4", "int"),
            ],
        ),
    ];
    for (demos, want) in want {
        assert_eq!(want.len(), demos.len());
        for (src, (value, ty)) in demos.iter().zip(want) {
            for options in both_modes() {
                let got = reference_value(options, src);
                let prog = parsed_with(Language::Ml, options, src, &run_with(Language::Ml, options, src));
                let t = result_type(&prog).unwrap();
                assert_eq!(Language::Ml.value_text(&got, &t, 100).as_deref(), Some(*value), "{src} ({options:?})");
                assert_eq!(Language::Ml.type_text(&t), *ty, "{src} ({options:?})");
            }
        }
    }
}

/// The native oracles copy the four lists.
#[test]
fn ml_record_pattern_demos_stay_synced_with_every_copy() {
    assert_demos_stay_synced(&[
        ("ML_RECORD_PATTERN_DEMOS", ML_RECORD_PATTERN_DEMOS.len()),
        ("ML_ABBREVIATION_DEMOS", ML_ABBREVIATION_DEMOS.len()),
        ("ML_ANNOTATED_DEMOS", ML_ANNOTATED_DEMOS.len()),
        ("ML_RECORD_PATTERN_FAULT_DEMOS", ML_RECORD_PATTERN_FAULT_DEMOS.len()),
    ]);
}

mod signed_core {
    use super::*;
    use redextape_core::core::NodeId;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct Builder(RefCell<NodeGen>);

    impl Builder {
        pub fn fresh(&self) -> NodeId {
            self.0.borrow_mut().fresh()
        }

        pub fn int(&self, v: i64) -> Core {
            Core::Int(self.fresh(), v)
        }

        pub fn nat(&self, v: u64) -> Core {
            Core::Nat(self.fresh(), v)
        }

        pub fn bool_(&self, b: bool) -> Core {
            Core::Bool(self.fresh(), b)
        }

        pub fn bin(&self, op: BinOp, a: Core, b: Core) -> Core {
            Core::BinOp(self.fresh(), op, Box::new(a), Box::new(b))
        }

        pub fn ap(&self, callee: &str, args: Vec<Core>) -> Core {
            Core::Apply(self.fresh(), Box::new(self.var(callee)), args)
        }

        pub fn var(&self, name: &str) -> Core {
            Core::Var(self.fresh(), name.into())
        }

        pub fn lam(&self, params: &[&str], body: Core) -> Core {
            Core::Lambda(self.fresh(), params.iter().map(|s| (*s).to_string()).collect(), std::sync::Arc::new(body))
        }

        pub fn list_of(&self, elems: Vec<Core>) -> Core {
            let mut acc = self.var("$nil");
            for elem in elems.into_iter().rev() {
                acc = self.ap("$cons", vec![elem, acc]);
            }
            acc
        }
    }

    pub fn check_value(label: &str, core: &Core, ty: &Ty) -> Value {
        let rv = interp::eval(core).unwrap_or_else(|e| panic!("{label}: reference failed: {e:?}"));
        assert_core_backends_agree(label, core, ty, &rv);
        assert_eq!(optimized_core_legs(label, core, ty, &Ok(rv.observable())), [Came::Value; LEGS.len()], "{label}");
        rv
    }

    pub fn check_fault(label: &str, core: &Core) {
        let reference = interp::eval(core);
        let Err(fault) = reference else { panic!("{label}: expected reference RuntimeError, got {reference:?}") };
        assert_core_backends_diverge(label, core);
        let legs = optimized_core_legs(label, core, &Ty::Int, &Err(fault.message));
        assert_eq!(legs, [Came::Fault, Came::Capped, Came::Capped, Came::Capped], "{label}");
    }

    /// `core` makes a number no `i64` holds: the reference and rxm fault, and every TM halts in its
    /// overflow state, as built and optimized. λ refuses to lower a literal this large.
    pub fn check_overflow(label: &str, core: &Core) {
        let reference = interp::eval(core);
        let Err(fault) = reference else { panic!("{label}: expected reference RuntimeError, got {reference:?}") };
        assert_eq!(fault.message, "integer overflow", "{label}");
        assert!(matches!(run_lambda(core, MAX_REDUCTION_STEPS), LambdaRun::LowerError(_)), "λ lowers {label}");
        for enc in [&Unary::default() as &dyn Encoding, &Binary::default()] {
            let run = run_tm_fitted(core, enc, TM_DEFAULT_CAPS).0;
            assert!(matches!(run, TmRun::Overflow), "{label} on a char TM: {run:?}");
        }
        assert_eq!(symbolic_leg(label, core, TM_DEFAULT_CAPS), SymbolicRun::Overflow, "{label}");
        let legs = optimized_core_legs(label, core, &Ty::Int, &Err(fault.message));
        assert_eq!(legs, [Came::OverflowFault, Came::Overflow, Came::Overflow, Came::Overflow], "{label}");
    }
}

#[test]
fn five_way_oracle_on_signed_core_programs() {
    use signed_core::{Builder, check_fault, check_overflow, check_value};

    let b = Builder::default();

    // Signed arithmetic, canonical zeros, and truncating `/` and `%` across all four sign quadrants.
    // Every value and intermediate fits Unary's -32..=31 range.
    for (label, op, lhs, rhs) in [
        ("-3 + 5", BinOp::IAdd, -3, 5),
        ("3 - 5", BinOp::ISub, 3, 5),
        ("-3 - -5", BinOp::ISub, -3, -5),
        ("-3 * 4", BinOp::IMul, -3, 4),
        ("-3 * -4", BinOp::IMul, -3, -4),
        ("-3 * 0", BinOp::IMul, -3, 0),
        ("-3 + 3", BinOp::IAdd, -3, 3),
        ("-5 - -5", BinOp::ISub, -5, -5),
        ("7 / 2", BinOp::IDiv, 7, 2),
        ("-7 / 2", BinOp::IDiv, -7, 2),
        ("7 / -2", BinOp::IDiv, 7, -2),
        ("-7 / -2", BinOp::IDiv, -7, -2),
        ("7 % 2", BinOp::IMod, 7, 2),
        ("-7 % 2", BinOp::IMod, -7, 2),
        ("7 % -2", BinOp::IMod, 7, -2),
        ("-7 % -2", BinOp::IMod, -7, -2),
        ("-1 / 2", BinOp::IDiv, -1, 2),
        ("-4 % 2", BinOp::IMod, -4, 2),
    ] {
        check_value(label, &b.bin(op, b.int(lhs), b.int(rhs)), &Ty::Int);
    }

    // All six signed comparisons across negative, zero, and positive pairs (including unequal negatives).
    for op in [BinOp::IEq, BinOp::INe, BinOp::ILt, BinOp::ILe, BinOp::IGt, BinOp::IGe] {
        for (lhs, rhs) in
            [(-5, -2), (-3, -3), (-2, -5), (-3, 0), (-3, 2), (0, -2), (0, 0), (0, 2), (2, -3), (2, 2), (2, 5)]
        {
            check_value(&format!("{op:?}({lhs}, {rhs})"), &b.bin(op, b.int(lhs), b.int(rhs)), &Ty::Bool);
        }
    }

    // `int`/`nat` conversions.
    for (label, core, ty) in [
        ("int(0)", b.ap("int", vec![b.nat(0)]), Ty::Int),
        ("int(6)", b.ap("$int", vec![b.nat(6)]), Ty::Int),
        ("nat(0)", b.ap("nat", vec![b.int(0)]), Ty::Nat),
        ("nat(6)", b.ap("$nat", vec![b.int(6)]), Ty::Nat),
    ] {
        check_value(label, &core, &ty);
    }

    // Compound `List<Int>` [-2, 0, 3] and `(Int, Bool)` tuple (-3, true).
    let list_core = b.list_of(vec![b.int(-2), b.int(0), b.int(3)]);
    check_value("list_int", &list_core, &Ty::List(Box::new(Ty::Int)));
    let tuple_core = b.list_of(vec![b.int(-3), b.bool_(true)]);
    check_value("tuple_int_bool", &tuple_core, &Ty::Tuple(vec![Ty::Int, Ty::Bool]));

    // Recursive `LetRec` signed sum: -3 + -2 + -1 + 0 = -6.
    let cond = b.bin(BinOp::IEq, b.var("n"), b.int(0));
    let rec_step = b.bin(BinOp::IAdd, b.var("n"), b.ap("sum", vec![b.bin(BinOp::IAdd, b.var("n"), b.int(1))]));
    let sum_fn = b.lam(&["n"], Core::If(b.fresh(), Box::new(cond), Box::new(b.int(0)), Box::new(rec_step)));
    let sum_core = Core::LetRec {
        id: b.fresh(),
        name: "sum".into(),
        value: Box::new(sum_fn),
        body: Box::new(b.ap("sum", vec![b.int(-3)])),
    };
    assert_eq!(check_value("letrec_sum", &sum_core, &Ty::Int), Value::Int(-6));

    // `let mut` / `while` signed accumulator: 1 + (-2 + -1 + 0 + 1) = -1.
    let loop_cond = b.bin(BinOp::ILe, b.var("i"), b.int(1));
    let add_acc = Core::Assign(b.fresh(), "acc".into(), Box::new(b.bin(BinOp::IAdd, b.var("acc"), b.var("i"))));
    let inc_i = Core::Assign(b.fresh(), "i".into(), Box::new(b.bin(BinOp::IAdd, b.var("i"), b.int(1))));
    let loop_body = Core::Seq(
        b.fresh(),
        Box::new(add_acc),
        Box::new(Core::Seq(b.fresh(), Box::new(inc_i), Box::new(Core::Unit(b.fresh())))),
    );
    let while_node = Core::While(b.fresh(), Box::new(loop_cond), Box::new(loop_body));
    let acc_body = Core::Seq(b.fresh(), Box::new(while_node), Box::new(b.var("acc")));
    let while_core = Core::Let {
        id: b.fresh(),
        name: "i".into(),
        mutable: true,
        value: Box::new(b.int(-2)),
        body: Box::new(Core::Let {
            id: b.fresh(),
            name: "acc".into(),
            mutable: true,
            value: Box::new(b.int(1)),
            body: Box::new(acc_body),
        }),
    };
    assert_eq!(check_value("while_acc", &while_core, &Ty::Int), Value::Int(-1));

    // Fault parity: 7 / 0, -7 % 0, nat(-1).
    for (label, core) in [
        ("7 / 0", b.bin(BinOp::IDiv, b.int(7), b.int(0))),
        ("-7 % 0", b.bin(BinOp::IMod, b.int(-7), b.int(0))),
        ("nat(-1)", b.ap("nat", vec![b.int(-1)])),
    ] {
        check_fault(label, &core);
    }

    // One past `i64::MAX`, by arithmetic and by conversion.
    for (label, core) in [
        ("i64::MAX + 1", b.bin(BinOp::IAdd, b.int(i64::MAX), b.int(1))),
        ("int(i64::MAX + 1)", b.ap("int", vec![b.nat(i64::MAX.cast_unsigned() + 1)])),
    ] {
        check_overflow(label, &core);
    }

    // Surface `.rxt` checks, as built and optimized.
    for src in ["int(5)", "nat(int(5))", "int(2) == int(2)", "int(2) != int(3)", "[int(1), int(2)]"] {
        assert_three_way(src);
        assert_eq!(optimized_legs(Language::Redextape, Options::default(), src), [Came::Value; LEGS.len()], "{src}");
    }
}

/// Runs `src` in `language` on every leg: reference, λ, `rxm`, and the unary, binary and symbolic TMs.
fn assert_five_way_in(language: Language, src: &str) {
    let reference = run_in(language, src);
    let prog = parsed_with(language, Options::default(), src, &reference);
    let ty = result_type(&prog).unwrap_or_else(|e| panic!("type errors in {src:?}: {e:?}"));
    let core = desugar(&prog);
    assert_mints_no_bindable_name(language, src, &core);
    let Ok(rv) = &reference else {
        panic!("reference faulted for {language:?} {src}: {reference:?}");
    };
    let rxm = lower_program(&core).unwrap_or_else(|e| panic!("rxm lower failed for {language:?} {src}: {e:?}"));
    let rxm_run = run_rxm(&rxm, RXM_CAPS);
    let RxmRun::Ran(rxm_outcome) = rxm_run else {
        panic!("rxm did not halt cleanly for {language:?} {src}: {rxm_run:?}");
    };
    assert_eq!(
        decode_rxm_ty_opaque(&rxm_outcome, &ty),
        Some(rv.observable()),
        "reference vs rxm disagree for {language:?}: {src}"
    );
    assert_core_backends_agree(src, &core, &ty, rv);
}

/// End-to-end signed parity across `.rxt`, `.rxc`, and `.rxml` on reference, λ, `rxm` and every TM.
#[test]
fn signed_frontends_five_way_parity() {
    let rxt = [
        // Negative arithmetic and all four truncating `/` and `%` quadrants.
        "(-3 + 5, 2 - 7, -2 * -3)",
        "(7 / 2, -7 / 2, 7 / -2, -7 / -2)",
        "(7 % 2, -7 % 2, 7 % -2, -7 % -2)",
        // Negative comparisons.
        "(-3 < -1, -2 <= -2, -1 > -3, -1 >= -1, -2 == -2, -2 != -1)",
        // Negative patterns.
        "match -2 { -1 => 1, -2 => 2, _ => 3 }",
        // `int(n)` / `nat(i)` round-trips.
        "(int(5), nat(int(5)), nat(5), int(nat(5)))",
        // `Int` methods within Unary TM ZigZag range (0..63).
        "((-5).abs(), (-5).unsigned_abs(), (-12).to_string(), 5.to_nat(), (-5).try_to_nat(), 5.try_to_nat())",
        // `parse_int`, up to both ends of what Unary TM holds.
        "\"-12\".parse_int()",
        "\"7\".parse_int()",
        "\"-32\".parse_int()",
        "\"31\".parse_int()",
        "\"-0\".parse_int()",
        "\"007\".parse_int()",
    ];
    for src in rxt {
        assert_five_way_in(Language::Redextape, src);
    }

    let rxc = [
        "int main() { return (-3 + 5) * 10 + (2 - 7); }",
        "int main() { return (-7 / 2) * 10 + (-7 % 2); }",
        "int main() { return (7 / -2) * 10 + (7 % -2); }",
        "int main() { return (-7 / -2) * 10 + (-7 % -2); }",
        "bool main() { return -3 < -1 && -2 <= -2 && -1 > -3 && -1 >= -1 && -2 == -2 && -2 != -1; }",
        "int main() { int x = -2; switch (x) { case -1: return 1; case -2: return 2; default: return 3; } }",
        "int main() { return (int)(int)5 + (int)(nat)(nat)3; }",
        "enum { NEG = -2, NEXT }; int main() { return NEG + NEXT; }",
    ];
    for src in rxc {
        assert_five_way_in(Language::C, src);
    }

    // `strcmp` reads ASCII character codes (`'1'` = 49 > 31), which overflow Unary TM's signed ZigZag range.
    {
        let src = "bool main() { return strcmp(\"12\", \"13\") < 0 && strcmp(\"1\", \"1\") == 0 && strcmp(\"2\", \"1\") > 0; }";
        let reference = run_in(Language::C, src);
        let prog = parsed_with(Language::C, Options::default(), src, &reference);
        let ty = result_type(&prog).unwrap();
        let core = desugar(&prog);
        let rv = reference.unwrap();
        let RxmRun::Ran(outcome) = run_rxm(&lower_program(&core).unwrap(), RXM_CAPS) else {
            panic!("rxm did not halt for {src}");
        };
        assert_eq!(decode_rxm_ty_opaque(&outcome, &ty), Some(rv.observable()), "rxm mismatch for {src}");
        assert_letters_run_on_every_leg_but_unary_in(Language::C, src);
    }

    let rxml = [
        "let main = (-3 + 5, 2 - 7, -2 * -3)",
        "let main = (7 / 2, -7 / 2, 7 / -2, -7 / -2)",
        "let main = (7 mod 2, -7 mod 2, 7 mod -2, -7 mod -2)",
        "let main = (-3 < -1, -2 <= -2, -1 > -3, -1 >= -1, -2 = -2, -2 <> -1)",
        "let main = match -2 with -1 -> 1 | -2 -> 2 | _ -> 3",
        "let main = (int 5, nat (int 5))",
        // Unary `-` precedence: `f - 3` is subtraction, `f (-3)` applies `-3`, `-f x` negates `f x`.
        "let f x = x + 1 let main = let g = 10 in (g - 3, f (-3), -f 2)",
        "let main = List.nth_opt [1; 2] (-1)",
    ];
    for src in rxml {
        assert_five_way_in(Language::Ml, src);
    }
}

/// Unread overflowing assignments, unary negation of `i64::MIN`, division by zero, and `nat(-1)`
/// must fault on `interp` and `rxm`; on λ, literals within λ's 2,996 magnitude cap hit the step cap
/// rather than being dropped as dead code, while `i64::{MIN,MAX}` report `LowerError`.
#[test]
fn signed_unread_faults_agree_on_lambda() {
    let lambda_capped = [
        (Language::Redextape, "let _ = nat(-1); 0"),
        (Language::Redextape, "let _ = 1 / 0; 0"),
        (Language::Redextape, "let _ = -(1 / 0); 0"),
        (Language::Redextape, "let mut x: Int = 1; x = x / 0; 0"),
        (Language::Redextape, "let mut x: Int = 1; x /= 0; 0"),
        (Language::Redextape, "let mut x: Int = 1; x %= 0; 0"),
        (Language::Redextape, "let mut x: Int = 1; x += 1 / 0; 0"),
        (Language::Redextape, "struct P { x: Int } let mut p = P { x: 1 }; p.x /= 0; 0"),
        (Language::Redextape, "struct P { x: Int } let mut p = P { x: 1 }; p.x %= 0; 0"),
        (Language::Redextape, "struct P { x: Int } let mut p = P { x: 1 }; p.x *= 1 / 0; 0"),
        (Language::C, "int main() { (nat)(-1); return 0; }"),
    ];
    for (lang, src) in lambda_capped {
        let reference = run_in(lang, src);
        assert!(
            matches!(reference, Err(RunError::Runtime(_))),
            "interp did not fault for {lang:?} {src}: {reference:?}"
        );
        let core = desugar(&parsed(lang, src, &reference));
        assert!(interp::eval(&core).is_err(), "core interp did not fault for {lang:?} {src}");
        let rxm = lower_program(&core).unwrap_or_else(|e| panic!("rxm lower failed for {lang:?} {src}: {e:?}"));
        assert!(matches!(run_rxm(&rxm, RXM_CAPS), RxmRun::Fault(_)), "rxm did not fault for {lang:?} {src}");
        let lambda = run_lambda(&core, 20_000);
        assert!(matches!(lambda, LambdaRun::HitCap), "λ did not hit cap for {lang:?} {src}: {lambda:?}");
    }
    let lambda_literal_capped = [
        format!("let mut x: Int = {}; x += 1; 0", i64::MAX),
        format!("struct P {{ x: Int }} let mut p = P {{ x: {} }}; p.x *= 2; 0", i64::MAX),
        "let _ = -(-9223372036854775808); 0".to_string(),
    ];
    for src in &lambda_literal_capped {
        let reference = run(src);
        assert!(matches!(reference, Err(RunError::Runtime(_))), "interp did not fault for {src}: {reference:?}");
        let core = desugar(&parsed(Language::Redextape, src, &reference));
        assert!(interp::eval(&core).is_err(), "core interp did not fault for {src}");
        let rxm = lower_program(&core).unwrap_or_else(|e| panic!("rxm lower failed for {src}: {e:?}"));
        assert!(matches!(run_rxm(&rxm, RXM_CAPS), RxmRun::Fault(_)), "rxm did not fault for {src}");
        let lambda = run_lambda(&core, 20_000);
        assert!(matches!(lambda, LambdaRun::LowerError(_)), "λ did not refuse >2,996 literal for {src}: {lambda:?}");
    }
}
