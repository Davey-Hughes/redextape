//! The TM backend: Core AST -> rxm -> multi-tape Turing machine -> `Value`, plus a
//! round-tripping TM text form. See `docs/superpowers/specs/2026-07-22-tm-backend-design.md`.

pub mod attribute;
pub mod build;
pub mod cleanup;
pub mod comments;
pub mod decode;
pub mod defunc;
pub mod encoding;
pub mod file;
pub mod header;
pub mod inline;
pub mod known_closures;
pub mod lower_rxm;
pub mod lower_tm;
pub mod machine;
pub mod one_way;
mod opt;
pub mod reduced_file;
pub mod reduction;
pub mod rxm;
pub mod rxm_syntax;
pub mod sim;
pub mod single_tape;
pub mod symbolic;
pub mod syntax;
#[cfg(test)]
pub(crate) mod test_fixtures;
pub mod two_symbol;
pub mod universal;

pub use attribute::{Attribution, StepBucket, attribute, attribute_at, attribute_steps};
pub use build::{
    AT, BOX, Builder, HEAP, MARK, MAX_FIELD_WIDTH, MAX_MACHINE_STATES, MAX_TAPES, MIN_FIELD_WIDTH, OVERFLOWING_NUMBER,
    PINNED_FIELD_WIDTHS, REG, RuleSpec, SEP, STACK, Slot, TAPE_NAMES, TAPES, WORK, ZERO,
};
pub use decode::{
    decode_tape_reason, decode_tape_ty, decode_tape_ty_file_reason, decode_tape_ty_opaque, decode_tape_ty_reason,
    result_heap_runs,
};
pub use defunc::{defunc, defunc_mapped};
pub use encoding::{Binary, Encoding, Unary};
pub use file::{TmFile, parse_tm_file, parse_tm_file_nav};
pub use header::{
    EncodingKind, HEADER_VERSION, MAX_REDUCED_STEPS, MachineKind, REDUCED_HEADER_VERSION, Reduction, Stage, StageKind,
    TmHeader, is_stage_list,
};
pub use lower_rxm::{LowerError, lower_rxm, lower_rxm_mapped};
pub use lower_tm::{
    FrameMode, lower_tm, lower_tm_guarded, lower_tm_guarded_with, lower_tm_mapped, lower_tm_mapped_with, lower_tm_with,
    n_slots_of,
};
pub use machine::{BLANK, Machine, Move, Rule, State, StateId, Symbol};
pub use opt::{OptConfig, OptLevel, OptPass};
pub use reduced_file::{ReduceError, RunFailure, decode_reduced, is_overflow_guard, reduce, run_caps, value_of_run};
pub use rxm::{
    Caps, DEFAULT_CAPS, DecodeFailure, Instr, Program, Reg, RxmHeader, RxmOutcome, RxmRun, decode_rxm_reason,
    decode_rxm_ty_file_reason, decode_rxm_ty_opaque, decode_rxm_ty_reason, label_reg, print_instr, print_rxm_doc,
    print_rxm_mapped, print_rxm_with, print_rxm_with_mapped, reg_label, reg_str, run_rxm,
};
pub use rxm_syntax::{
    MnemonicDoc, RxmDocument, instr_at, parse_rxm, parse_rxm_full, parse_rxm_nav, rxm_label_diagnostics,
};
pub use sim::{
    Caps as TmCaps, DEFAULT_CAPS as TM_DEFAULT_CAPS, Status as TmStatus, Step, Tape, Trace, Watcher, simulate_counts,
    simulate_final, simulate_trace, simulate_watched,
};
pub use syntax::{
    RuleFacts, TmDocument, parse_tm_full, parse_tm_nav, print_tm_doc, print_tm_mapped, print_tm_with,
    print_tm_with_mapped, rule_at, state_rule_count,
};

use std::collections::{BTreeMap, BTreeSet};

use crate::core::{Core, NodeId};
use crate::ty::Ty;
// `Encoding`, `lower_rxm`, `LowerError`, `lower_tm`, `simulate_final`, `Tape`, `TmCaps`, `TmStatus`, `REG`,
// and `TAPES` are in scope via this module's `pub use` re-exports.

/// The outcome of lowering + simulating a program through the TM backend. Decoding to a `Value` is a
/// separate, type-directed step (`decode_tape_reason`), because bare tapes are ambiguous. Mirrors `LambdaRun`.
#[derive(Clone, Debug)]
pub enum TmRun {
    /// Simulated to a halt. Decode the final tapes against an expected value's shape (`decode_tape_reason`).
    ///
    /// Any instance of the encoding decodes these tapes — the width the machine was lowered at does not
    /// have to reach the decoder. Both encodings read STRUCTURALLY, from one delimiter to the next, so a
    /// tape auto-fitted to 4 cells decodes correctly under a 64-cell instance.
    Ran { tapes: Vec<Tape> },
    /// The simulation hit a step / tape-cells cap.
    HitCap,
    /// A value did not fit the encoding's field width at a width that was TRIED. Distinct from
    /// `HitCap`: nothing diverged. The program may be fine and the tape too narrow, or a signed result may be
    /// past 64 bits, which no width holds and which is the program's own fault; this variant does not say which.
    ///
    /// Which widths were tried depends on the producer: `run_tm_fitted` and `run_tm_described` search,
    /// but `run_tm_described_at` and `run_tm_described_program_at` attempt exactly the width their
    /// caller pinned, so their `Overflow` says nothing about any other width. A consumer that reports
    /// this variant to a user must therefore name the width it actually ran at rather than
    /// `MAX_FIELD_WIDTH`, and must not suggest a remedy that only holds for the searching case, such
    /// as recommending a different encoding for a program a wider field would have accepted.
    Overflow,
    /// `lower_tm` REFUSED to build a machine for this program at all. FIVE conditions produce it: an absurd
    /// register file (`lower_tm::MAX_SLOTS`), an absurd `Loc` bank in a call-containing program
    /// (`lower_tm::MAX_FRAME_LOC`), too many `Mul`s (`MAX_MUL_INSTRS`, each O(width²) states under `Binary`)
    /// or `Div`s and `Mod`s (`MAX_DIV_INSTRS`), or a machine that exceeds `build::MAX_MACHINE_STATES`.
    ///
    /// THE FIFTH IS NOT LIKE THE OTHER FOUR. Those bound a quantity readable off the `Program`, so
    /// `sized` pre-checks them before lowering. The state count is only known once the
    /// gadgets have been laid out, so it is reported BY the lowering — see `lower_tm_guarded`.
    ///
    /// `MAX_SLOTS` in particular would also make `init_reg` allocate an oversized bank were lowering to
    /// proceed; `MAX_FRAME_LOC`, `MAX_MUL_INSTRS` and `MAX_DIV_INSTRS` would make `lower_tm` build an
    /// oversized machine (the `O(n_loc²)` frame gadgets, the `O(width²)` `Mul`, `Div` and `Mod` gadgets),
    /// which `MAX_MACHINE_STATES` catches after the fact rather than before. Lowering never proceeds for
    /// any of the five: the program never ran a step.
    ///
    /// Distinct from `HitCap`, which reports a run that started and then hit a resource cap mid-flight
    /// — a program refused here never started. Distinct from `Overflow` too: the shared `search_width`
    /// both entry points drive widens the bank and tries again on `Overflow`, and never on this. A
    /// refusal returns straight out of the search, reporting no width — nothing was fitted.
    ///
    /// Not necessarily at the first width. The four pre-checked conditions are properties of the
    /// `Program` alone, so they refuse before the width search begins and would re-refuse identically
    /// at every width. `MAX_MACHINE_STATES` is not such a property: a gadget's state count scales with
    /// the field width (`lower_tm::MAX_MUL_INSTRS`'s doc records `Mul` as O(width²) under `Binary`), so
    /// a program can lay out fine at `MIN_FIELD_WIDTH`, overflow its fields, and exceed the ceiling
    /// only at a wider one. Retrying wider still would be pointless in either case — a refused machine
    /// only grows with width — so `search_width` returns on the first refusal, at whatever width
    /// reached it.
    TooLarge,
    /// The program could not be lowered to rxm (e.g. a higher-order use).
    LowerError(LowerError),
}

/// `lower_program`'s one lowering, with each instruction's origin.
#[derive(Clone, Debug)]
pub struct Lowered {
    pub program: Program,
    /// `origins[i]` is the Core node whose lowering emitted `program.code[i]`.
    pub origins: Vec<NodeId>,
    /// The nodes `defunc` minted, which name no source construct; empty for a first-order program.
    pub synthetic: BTreeSet<NodeId>,
}

/// Lower `core` to rxm, trying direct (first-order) lowering before defunctionalizing, keeping origins.
///
/// `lower_rxm` is tried FIRST, not just as a fast path: `defunc`'s top-level peeling only recognizes a
/// `fn`-chain (`LetRec`-with-`Lambda`), not a directly-applied, call-only `let f = |params| body; ...`
/// binding — a shape `lower_rxm` already lowers directly (a named call-only lambda binding, pinned by
/// `lower_rxm`'s test `directly_applied_lambda_is_a_named_subroutine`). Defunctionalizing such a program
/// first would wrongly reject it (`defunc` treats any bare `Lambda` in `Let`'s value position as a
/// higher-order value-use, since only its `LetRec` peel special-cases a call-only function binding),
/// regressing a first-order demo (`"let add1 = |x| x + 1; add1(41)"`) from `Ran` to `LowerError`. So:
/// try the program as first-order Core unchanged, and only defunctionalize -- rewriting higher-order
/// Core (a function value, e.g. `map`/`fold`'s callback argument) into the first-order subset -- when
/// the direct attempt rejects the program as higher-order.
///
/// Only `LowerError::Unsupported` triggers the `defunc` retry. `LowerError::TooDeep` (the deep-Core
/// stack-safety guard) is returned immediately instead: retrying a `TooDeep` rejection through `defunc`
/// would replay the same (or a structurally similar) deep Core through `defunc`'s own recursive passes.
/// `defunc` is total on any depth (see `defunc::MAX_DEFUNC_DEPTH`), so this is not required for safety,
/// but it stays narrow anyway: `TooDeep` is never a signal that defunctionalizing would help, so
/// retrying it is redundant work at best.
///
/// PUBLIC SO A CALLER CAN STEP THE PROGRAM THE MACHINE WAS BUILT FROM. Every `run_tm_*` entry point in
/// this module that takes a `Core` lowers through it, so a `trace::RxmCursor` over its program runs the
/// very instructions whose `pc{i}` entry states their machines pass through — which is what lets the
/// three-way oracle hold the two step for step. `sourcemap.rs` and `attribute.rs` lower through it too,
/// so the program a map or an attribution describes is the program the machine was built from.
///
/// # Errors
///
/// `LowerError::Unsupported` when neither direct lowering nor `defunc` can express the program.
/// `LowerError::TooDeep` when a depth guard refuses it: `lower_rxm`'s `MAX_LOWER_DEPTH`, on `core` or on
/// the Core `defunc` rewrote it to, or `defunc`'s own `MAX_DEFUNC_DEPTH`, which a program the first
/// attempt refused as `Unsupported` can still reach.
pub fn lower_program_mapped(core: &Core) -> Result<Lowered, LowerError> {
    let core = &*core.without_demands();
    // Exhaustive rather than wildcarded, so a new `LowerError` variant must decide whether it retries.
    match lower_rxm_mapped(core) {
        Ok((program, origins)) => return Ok(Lowered { program, origins, synthetic: BTreeSet::new() }),
        Err(LowerError::Unsupported { .. }) => {}
        Err(e @ LowerError::TooDeep { .. }) => return Err(e),
    }
    let (defunced, synthetic) = defunc_mapped(core)?;
    let (program, origins) = lower_rxm_mapped(&defunced)?;
    Ok(Lowered { program, origins, synthetic })
}

/// `lower_program_mapped`'s program, for a caller that needs no origins.
///
/// # Errors
///
/// As `lower_program_mapped`.
pub fn lower_program(core: &Core) -> Result<Program, LowerError> {
    lower_program_mapped(core).map(|l| l.program)
}

/// Which rxm program a lowering answers with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RxmForm {
    /// `lower_program`'s program.
    #[default]
    AsBuilt,
    /// A program with the same value and faults, usually in fewer steps.
    Optimized,
}

impl RxmForm {
    /// The level whose passes this form runs: none as built, every one optimized.
    #[must_use]
    pub const fn level(self) -> OptLevel {
        match self {
            RxmForm::AsBuilt => OptLevel::O0,
            RxmForm::Optimized => OptLevel::O2,
        }
    }
}

/// `lower_program_mapped`, in the form asked for: `AsBuilt` is `OptLevel::O0` and `Optimized` is
/// `OptLevel::O2`.
///
/// # Errors
///
/// As `lower_program_mapped`.
pub fn lower_program_mapped_as(core: &Core, form: RxmForm) -> Result<Lowered, LowerError> {
    lower_program_mapped_with(core, OptConfig::for_level(form.level()))
}

#[cfg(test)]
thread_local! {
    /// How many times this thread has run `lower_program_mapped_with`: a second lowering of one `Core` and config
    /// equals the first, so only this tells a cached one from one made again.
    pub(crate) static LOWERINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `lower_program_mapped`, running the passes `config` turns on: the Core ones in
/// `lower_optimized_core`, then `cleanup::cleanup_with`. A config that rewrites nothing returns
/// `lower_program_mapped`'s answer itself, so `live-frames` alone leaves the program as built.
///
/// # Errors
///
/// As `lower_program_mapped`.
pub fn lower_program_mapped_with(core: &Core, config: OptConfig) -> Result<Lowered, LowerError> {
    #[cfg(test)]
    LOWERINGS.with(|n| n.set(n.get() + 1));
    if !config.rewrites_rxm() {
        return lower_program_mapped(core);
    }
    lower_optimized_core(core, config).map(|lowered| cleanup::cleanup_with(lowered, config))
}

/// `lower_program_mapped_with`'s program, for a caller that needs no origins.
///
/// # Errors
///
/// As `lower_program_mapped`.
pub fn lower_program_with(core: &Core, config: OptConfig) -> Result<Program, LowerError> {
    lower_program_mapped_with(core, config).map(|l| l.program)
}

/// The lowering before `cleanup`: the Core passes `config` turns on, then `lower_rxm` or `defunc`.
///
/// Under `inline`, a first-order program has its small calls inlined (`inline::rewrite`) when the result
/// still lowers first order. Under `known-closures`, a higher-order one has its known closures called
/// directly (`known_closures::rewrite`), then, under `inline`, its small calls inlined; each rewrite that
/// does not lower is dropped in turn, down to the program as built. Every instruction's origin is mapped
/// back through each rewrite to the source node it copies.
///
/// # Errors
///
/// As `lower_program_mapped` on `core`: a rewrite that does not lower is dropped, so a program refused in
/// every form is refused as built.
pub(crate) fn lower_optimized_core(core: &Core, config: OptConfig) -> Result<Lowered, LowerError> {
    let core = &*core.without_demands();
    let inline = |core: &Core| if config.is_enabled(OptPass::Inline) { inline::rewrite(core) } else { None };
    match lower_rxm_mapped(core) {
        Ok((program, origins)) => {
            let inlined = inline(core).and_then(|inl| {
                let (program, origins) = lower_rxm_mapped(&inl.core).ok()?;
                Some(through(Lowered { program, origins, synthetic: BTreeSet::new() }, &[&inl.origin]))
            });
            return Ok(inlined.unwrap_or(Lowered { program, origins, synthetic: BTreeSet::new() }));
        }
        Err(LowerError::Unsupported { .. }) => {}
        Err(e @ LowerError::TooDeep { .. }) => return Err(e),
    }
    let inlined = |core: &Core, before: &[&BTreeMap<NodeId, NodeId>]| {
        let inl = inline(core)?;
        let lowered = lower_program_mapped(&inl.core).ok()?;
        let mut maps = vec![&inl.origin];
        maps.extend_from_slice(before);
        Some(through(lowered, &maps))
    };
    let known = if config.is_enabled(OptPass::KnownClosures) { known_closures::rewrite(core) } else { None };
    let Some(kc) = known else {
        return inlined(core, &[]).map_or_else(|| lower_program_mapped(core), Ok);
    };
    if let Some(lowered) = inlined(&kc.core, &[&kc.origin]) {
        return Ok(lowered);
    }
    match lower_program_mapped(&kc.core) {
        Ok(lowered) => Ok(through(lowered, &[&kc.origin])),
        Err(_) => lower_program_mapped(core),
    }
}

/// `lowered` with each origin mapped through `maps` in turn, from the last rewrite back to the source.
/// An id no map holds (a node `defunc` minted) stays as it is, in `synthetic`.
fn through(mut lowered: Lowered, maps: &[&BTreeMap<NodeId, NodeId>]) -> Lowered {
    for o in &mut lowered.origins {
        for map in maps {
            if let Some(src) = map.get(o) {
                *o = *src;
            }
        }
    }
    lowered
}

/// `lower_program_mapped_as`'s program, for a caller that needs no origins.
///
/// # Errors
///
/// As `lower_program_mapped`.
pub fn lower_program_as(core: &Core, form: RxmForm) -> Result<Program, LowerError> {
    lower_program_mapped_as(core, form).map(|l| l.program)
}

/// One attempt at `enc`'s own width: lower, lay out the bank, simulate, and classify the halt.
///
/// `None` IF THE LAYOUT WAS REFUSED. Four of the five refusals are pre-checked by `sized` and so
/// never reach here; `MAX_MACHINE_STATES` cannot be pre-checked — it is only known once the
/// gadgets have been built — so this is where it surfaces.
///
/// Returns the machine and the initial tapes it built alongside the outcome. `run_tm_fitted` drops
/// both; `run_tm_described` keeps them, and keeping them is the point — a header whose literal tapes
/// were re-derived from its own `encoding`/`width`/`slots` fields could not disagree with them, so
/// the consistency check over it would prove nothing. This is the ONE place that builds `init` on the
/// `run_tm_*` path, which is what makes the check a check. `tm/attribute.rs` builds a second `init` for
/// its own purposes; it seeds BOTH REG and WORK the same way this one does, and a test pins that under
/// both encodings, so the two `init`s cannot drift apart unnoticed.
fn attempt(
    prog: &Program,
    enc: &dyn Encoding,
    mode: FrameMode,
    n_slots: u32,
    caps: TmCaps,
) -> Option<(TmRun, Machine, Vec<Vec<Symbol>>, u64)> {
    let (machine, overflow) = lower_tm_guarded_with(prog, enc, mode)?;
    let mut init = vec![Vec::new(); TAPES];
    init[REG] = enc.init_reg(n_slots);
    init[WORK] = enc.init_work();
    let (run, steps) = match simulate_final(&machine, &init, caps) {
        (_, s, TmStatus::Halted, n) if s == overflow => (TmRun::Overflow, n),
        (tapes, _, TmStatus::Halted, n) => (TmRun::Ran { tapes }, n),
        (_, _, TmStatus::HitCap, n) => (TmRun::HitCap, n),
    };
    Some((run, machine, init, steps))
}

/// Pre-check the FOUR of `lower_tm`'s FIVE layout refusals that can be settled before lowering —
/// `MAX_SLOTS` (an absurd register file), `frame_bank_unrepresentable` (an absurd `Loc` bank in a
/// call-containing program), `mul_count_unrepresentable` (too many `Mul`s, each O(width²) states under
/// `Binary`) and `div_count_unrepresentable` (too many `Div`s and `Mod`s) — and give back the `SlotMap`
/// whose slot count the run lays its bank out from. The fifth is `MAX_MACHINE_STATES` — see below.
///
/// The single place every `run_tm_*` entry point PRE-CHECKS representability, so they cannot drift from
/// each other or from the guards they mirror — the same reason `frame_bank_unrepresentable` is a shared
/// predicate rather than re-derived at each call site.
///
/// FOUR OF THE FIVE REFUSALS, NOT ALL FIVE. `MAX_MACHINE_STATES` cannot be pre-checked: it bounds
/// the machine, and the machine does not exist until the gadgets are built. `attempt` reports it via
/// `lower_tm_guarded`'s `None`. The four here are an early exit: `lower_tm_all` refuses them itself,
/// before `attempt` (above) calls `init_reg`, so without them the first attempt answers the same
/// `TooLarge`, after `lower_tm_all`'s setup and, for the frame bank, its `pc{i}` states.
///
/// A refused program is reported as `TmRun::TooLarge`: it never took a step, so it must not come back
/// as `Ran` over tapes that decode to nothing or as `HitCap` (which claims a run started and then hit a
/// resource cap mid-flight).
fn sized(prog: &Program) -> Result<lower_tm::SlotMap, TmRun> {
    let sm = lower_tm::SlotMap::of(prog);
    if sm.n_slots() > crate::tm::lower_tm::MAX_SLOTS
        || lower_tm::frame_bank_unrepresentable(prog, &sm)
        || lower_tm::mul_count_unrepresentable(prog)
        || lower_tm::div_count_unrepresentable(prog)
    {
        return Err(TmRun::TooLarge);
    }
    Ok(sm)
}

/// `lower_program`, then `sized`'s pre-checks, with a lowering error as `TmRun::LowerError`.
fn lower_and_size(core: &Core) -> Result<(Program, lower_tm::SlotMap), TmRun> {
    let prog = lower_program(core).map_err(TmRun::LowerError)?;
    let sm = sized(&prog)?;
    Ok((prog, sm))
}

/// The field-width ladder and the retry rule, in one definition on the library path.
///
/// Attempts `MIN_FIELD_WIDTH`, doubling, up to `MAX_FIELD_WIDTH`. `at` runs one attempt at one width
/// and answers `None` for the state-ceiling refusal (`MAX_MACHINE_STATES`, knowable only once THIS
/// width's gadgets are built). `overflowed` answers whether an outcome is the overflow guard. Answers
/// the outcome together with the width that produced it, or `None` when an attempt refused — callers
/// map that onto whatever `TooLarge` shape their own signature calls for.
///
/// **THAT REFUSAL IS NOT A CLAIM ABOUT EVERY WIDTH — only about this one and every wider one.** A
/// program can lay out and run at a narrow width, overflow its fields there, and exceed the ceiling
/// only once the search has widened to retry it (`TmRun::TooLarge`'s doc has the mechanism;
/// `guard_counterexamples.rs`'s `a_program_is_admitted_at_narrow_widths_and_refused_only_once_widened`
/// is the witness, admitted at widths 4 and 8 and refused at 16). Widening PAST a refusal is what
/// would be pointless — a refused machine only grows with width — so the search stops at the first
/// one.
///
/// Only the GUARD triggers a retry, never `HitCap` (nor `TooLarge`) — a nil/dangling dereference spins
/// to a cap at every width, so retrying on caps would burn the full step budget five times over and
/// still report the same thing; a program `sized` refuses is refused independently of width,
/// so retrying it would just re-refuse it at every width up to the ceiling for no benefit. That
/// distinction is the reason the guard is a state id rather than a spin (see `Builder::overflow`).
///
/// The retries are cheap BECAUSE of the guard: a too-narrow attempt runs the correct prefix of the
/// program and then halts at its first overflowing store, so it costs less than the successful attempt
/// that follows it. Without the guard an under-sized run corrupts the bank and frequently runs away to
/// the full step cap instead.
///
/// **THE TWO `widths()` COPIES IN `tests/` AND `examples/` ARE NOT ROUTED THROUGH THIS AND MUST NOT
/// BE.** They are independent models of this ladder, and the one in `tests/` carries assertions ABOUT
/// it; making them walk whatever this function says would stop those assertions being able to fail. See
/// the doc on each copy.
fn search_width<T>(mut at: impl FnMut(usize) -> Option<T>, overflowed: impl Fn(&T) -> bool) -> Option<(T, usize)> {
    let mut width = MIN_FIELD_WIDTH;
    loop {
        let got = at(width)?;
        if overflowed(&got) && width < MAX_FIELD_WIDTH {
            width = (width * 2).min(MAX_FIELD_WIDTH);
        } else {
            return Some((got, width));
        }
    }
}

/// Lower (`lower_rxm`, defunctionalizing first if needed -> `lower_tm`), then run at the narrowest field
/// width that fits, reporting that width alongside the outcome. The convenience entry point; `enc` selects
/// the numeric encoding. Panic-free and bounded by `caps`. A caller that only decodes takes `.0`: the width
/// does not matter for decoding — see `TmRun::Ran` — since both encodings decode structurally.
///
/// The search is `search_width`; see its doc for why only the guard retries. Reaching the ceiling and
/// still overflowing yields `TmRun::Overflow`. An encoding reporting `field_width() == None` is
/// unbounded, so there is exactly one attempt and the reported width is `None`.
pub fn run_tm_fitted(core: &Core, enc: &dyn Encoding, caps: TmCaps) -> (TmRun, Option<usize>) {
    let (prog, sm) = match lower_and_size(core) {
        Ok(p) => p,
        Err(e) => return (e, None),
    };
    let n_slots = sm.n_slots();
    if enc.field_width().is_none() {
        return (attempt(&prog, enc, FrameMode::FullBank, n_slots, caps).map_or(TmRun::TooLarge, |a| a.0), None);
    }
    // Matched rather than flattened through `map_or` so the state-ceiling refusal (`None` —
    // `MAX_MACHINE_STATES`, only knowable once a width's gadgets are built) can be told apart from
    // every other outcome and report `None` for "the width that was fitted" too, the same as
    // `lower_and_size`'s pre-checked refusal above returns for the other four conditions. `Some(width)`
    // there would claim a width was fitted when nothing was: `TmRun::TooLarge` means the program never
    // ran a single step, at ANY width, so no width is more "the" answer than another — reporting the
    // search's current width would just be exposing where it happened to be standing when the refusal
    // surfaced.
    match search_width(
        |w| attempt(&prog, &*enc.at_width(w), FrameMode::FullBank, n_slots, caps),
        |a| matches!(a.0, TmRun::Overflow),
    ) {
        None => (TmRun::TooLarge, None),
        Some((a, width)) => (a.0, Some(width)),
    }
}

/// A run together with everything needed to write it down: the machine, and the header describing the
/// very configuration it was run from.
#[derive(Clone, Debug)]
pub struct DescribedRun {
    /// What happened.
    pub run: TmRun,
    /// The machine that ran. `print_tm_with(&machine, &header)` is a complete, self-describing file.
    pub machine: Machine,
    /// The recipe AND the literal initial tapes, captured from the configuration `simulate_final` was
    /// handed — not re-derived from the recipe, which is what makes the consistency check a check.
    pub header: TmHeader,
    /// δ-steps taken by the run `run` describes.
    ///
    /// ON `DescribedRun` RATHER THAN ON `TmRun::Ran`, and the reason is not only that `Ran` is
    /// destructured at many sites. `run_tm_described` answers `Err` for a program that never ran, so a
    /// `DescribedRun` always describes a run that STARTED — including `HitCap` and `Overflow`, both
    /// of which have step counts and would have nowhere to put them if the field hung off `Ran`.
    ///
    /// FOR `Overflow` THIS IS THE LAST ATTEMPT'S COUNT. `search_width` above doubles and retries,
    /// so a program that fits only at 64 simulates five times; the count reported belongs to the run
    /// whose outcome is reported.
    pub steps: u64,
}

/// One lowering, one machine at `width`, one run, one header. No search.
///
/// The single place either public entry point builds a `DescribedRun`, so the pinned path cannot
/// drift from the fitted one — and so the one place a program's type becomes a header's `result`:
/// through `ty::ground`, which writes a free type variable as `Nat`, the rule `RxmHeader::for_type`
/// follows for rxm. `[]` types as `List<t0>`, and a header naming `t0` is one `parse_tm_full` refuses,
/// so without grounding, `redextape emit --lang tm` would write a file `run` cannot read.
fn describe_at(
    prog: &Program,
    mode: FrameMode,
    n_slots: u32,
    kind: EncodingKind,
    result: Ty,
    caps: TmCaps,
    width: usize,
) -> Option<DescribedRun> {
    let fitted = kind.at(width);
    let (run, machine, init, steps) = attempt(prog, &*fitted, mode, n_slots, caps)?;
    let tapes = init.into_iter().enumerate().collect();
    let header = TmHeader::new(kind, width, n_slots, crate::ty::ground(result), tapes);
    Some(DescribedRun { run, machine, header, steps })
}

/// Lower, auto-fit the width, run — and return the machine and header that together form a complete
/// `.tm` file for that run.
///
/// `result` is the program's top-level type (`typeck::result_type`), which the caller supplies
/// because this function takes `Core` and typing happens on the AST. The header names it with each
/// free type variable written as `Nat` (see `describe_at`).
///
/// `Err` for a program that never ran (`LowerError` / `TooLarge`): there is no configuration to
/// describe, so there is no honest header to return.
///
/// Shares `search_width` with `run_tm_fitted`, and has no unbounded-encoding branch: `EncodingKind`
/// names only bounded encodings, since an unbounded one has no name to write in a file.
///
/// # Errors
///
/// The error type is `TmRun` itself, not a dedicated error enum, because both failure shapes ARE
/// `TmRun` outcomes that just never reached a configuration to describe: `Err(TmRun::LowerError(_))`
/// if `core` could not be lowered to rxm (see `lower_program_mapped`'s doc — an unsupported higher-order
/// construct or a too-deep program), and `Err(TmRun::TooLarge)` if `lower_tm` refused to build a
/// machine at all (`MAX_SLOTS`/`MAX_FRAME_LOC`/`MAX_MUL_INSTRS`/`MAX_DIV_INSTRS`/`MAX_MACHINE_STATES`;
/// see `TmRun::TooLarge`'s doc). Neither is recoverable by retrying: the only recourse is rewriting
/// `core`. `TmRun::Overflow` and `TmRun::HitCap`, by contrast, are NOT errors here — they are
/// `Ok(DescribedRun)` results, because a run that started (even one that overflowed or hit a cap)
/// still has a configuration to describe.
pub fn run_tm_described(core: &Core, kind: EncodingKind, result: Ty, caps: TmCaps) -> Result<DescribedRun, TmRun> {
    run_tm_described_program(&lower_program(core).map_err(TmRun::LowerError)?, kind, result, caps)
}

/// `run_tm_described`'s search and run over a program the caller has already lowered, so a caller that
/// also steps or maps that program lowers once. Hand it `lower_program`'s program: that is what keeps a
/// `trace::RxmCursor` over the same program in step with the machine.
///
/// # Errors
///
/// As `run_tm_described`, less `TmRun::LowerError`, which the caller met when it lowered:
/// `Err(TmRun::TooLarge)` when `lower_tm` refuses to build a machine at all.
pub fn run_tm_described_program(
    prog: &Program,
    kind: EncodingKind,
    result: Ty,
    caps: TmCaps,
) -> Result<DescribedRun, TmRun> {
    run_tm_described_program_as(prog, RxmForm::AsBuilt, kind, result, caps)
}

/// `run_tm_described_program` over a program in `form`, laid out with that form's `Call` frames:
/// `RxmForm::Optimized` saves only the `Loc`s each call site reads after it returns.
///
/// # Errors
///
/// As `run_tm_described_program`.
pub fn run_tm_described_program_as(
    prog: &Program,
    form: RxmForm,
    kind: EncodingKind,
    result: Ty,
    caps: TmCaps,
) -> Result<DescribedRun, TmRun> {
    run_tm_described_program_with(prog, OptConfig::for_level(form.level()), kind, result, caps)
}

/// `run_tm_described_program` over a program `lower_program_with` lowered under `config`, laid out with
/// the `Call` frames `OptConfig::frame_mode` picks.
///
/// # Errors
///
/// As `run_tm_described_program`.
//
// `result: Ty` is taken by value even though the loop below only ever `.clone()`s it. Narrowing it
// to `&Ty` spreads the lint to `run_tm_described` rather than silencing it. Probing the width with
// a bare `attempt` and building the `DescribedRun` once afterwards compiles clean, but runs the TM
// simulation twice at the winning width, where this shape runs it once per width plus a `Ty::clone`.
// The clone is the cheaper of the two, so the allow is a cost trade: re-measure before reopening it.
#[allow(clippy::needless_pass_by_value)]
pub fn run_tm_described_program_with(
    prog: &Program,
    config: OptConfig,
    kind: EncodingKind,
    result: Ty,
    caps: TmCaps,
) -> Result<DescribedRun, TmRun> {
    let n_slots = sized(prog)?.n_slots();
    let mode = config.frame_mode();
    search_width(
        |w| describe_at(prog, mode, n_slots, kind, result.clone(), caps, w),
        |d| matches!(d.run, TmRun::Overflow),
    )
    .map(|(d, _)| d)
    .ok_or(TmRun::TooLarge)
}

/// `run_tm_described` at a width the caller chose, with the fitting search skipped.
///
/// **THIS CAN REFUSE A PROGRAM THE SEARCH WOULD HAVE ACCEPTED, AND THAT IS THE POINT OF ASKING FOR
/// IT.** `run_tm_described` starts at `MIN_FIELD_WIDTH` and doubles until the values fit; pinning a
/// width means the values fit there or they do not.
///
/// **`TmRun::Overflow` COMES BACK AS `Ok`, exactly as it does from `run_tm_described`** — a run that
/// started still has a configuration to describe, and the caller decides what an overflow means. It
/// is `emit`'s "… does not fit this encoding's widest tape field" refusal that reads it.
///
/// **THE WIDTH IS CHECKED BEFORE ANY WORK, AND THAT CHECK IS WHAT `run_tm_described` GETS FOR FREE
/// FROM ITS SEARCH.** The search only ever reaches `MIN_FIELD_WIDTH..=MAX_FIELD_WIDTH`; taking the
/// width from the caller removes that bound, so without the check a width the encodings cannot build
/// a machine at would reach `Unary::init_reg` and panic on a capacity overflow — a library path that
/// panics, which the workspace manifest forbids outright.
///
/// # Errors
///
/// `Err(TmRun::TooLarge)` when `width` is outside `PINNED_FIELD_WIDTHS`, checked first
/// and before `core` is even lowered: no machine is built at such a width, which is exactly what
/// that variant means. Then the same two as `run_tm_described`: `Err(TmRun::LowerError(_))` when
/// `core` has no rxm lowering, and `Err(TmRun::TooLarge)` when `lower_tm` refuses to build a machine
/// at all.
pub fn run_tm_described_at(
    core: &Core,
    kind: EncodingKind,
    result: Ty,
    caps: TmCaps,
    width: usize,
) -> Result<DescribedRun, TmRun> {
    in_field_range(width)?;
    run_tm_described_program_at(&lower_program(core).map_err(TmRun::LowerError)?, kind, result, caps, width)
}

/// `run_tm_described_at` over a program the caller has already lowered: the pinned twin of
/// `run_tm_described_program`, for a caller that also steps or maps that program and so lowers once.
/// Hand it `lower_program`'s program, for the reason `run_tm_described_program` gives.
///
/// **THE WIDTH CHECK IS ITS OWN, NOT LEFT TO `run_tm_described_at`.** This is public, and a caller
/// holding a `Program` never passes through that function; without the check here a width past
/// `MAX_FIELD_WIDTH` such as `usize::MAX` reaches `Unary::init_reg` and panics on a capacity overflow.
///
/// # Errors
///
/// `Err(TmRun::TooLarge)` when `width` is outside `PINNED_FIELD_WIDTHS`, checked first,
/// and when `lower_tm` refuses to build a machine at all. `TmRun::Overflow` is `Ok`, as from
/// `run_tm_described_at`.
pub fn run_tm_described_program_at(
    prog: &Program,
    kind: EncodingKind,
    result: Ty,
    caps: TmCaps,
    width: usize,
) -> Result<DescribedRun, TmRun> {
    run_tm_described_program_at_as(prog, RxmForm::AsBuilt, kind, result, caps, width)
}

/// `run_tm_described_program_at` over a program in `form`, laid out with that form's `Call` frames,
/// as `run_tm_described_program_as` lays them out.
///
/// # Errors
///
/// As `run_tm_described_program_at`.
pub fn run_tm_described_program_at_as(
    prog: &Program,
    form: RxmForm,
    kind: EncodingKind,
    result: Ty,
    caps: TmCaps,
    width: usize,
) -> Result<DescribedRun, TmRun> {
    run_tm_described_program_at_with(prog, OptConfig::for_level(form.level()), kind, result, caps, width)
}

/// `run_tm_described_program_at` over a program lowered under `config`, laid out with the `Call` frames
/// `run_tm_described_program_with` lays it out with.
///
/// # Errors
///
/// As `run_tm_described_program_at`.
pub fn run_tm_described_program_at_with(
    prog: &Program,
    config: OptConfig,
    kind: EncodingKind,
    result: Ty,
    caps: TmCaps,
    width: usize,
) -> Result<DescribedRun, TmRun> {
    in_field_range(width)?;
    let n_slots = sized(prog)?.n_slots();
    describe_at(prog, config.frame_mode(), n_slots, kind, result, caps, width).ok_or(TmRun::TooLarge)
}

/// `Err(TmRun::TooLarge)` for a width outside `PINNED_FIELD_WIDTHS`: the search keeps to its own ladder by
/// construction, and a caller-chosen width does not.
fn in_field_range(width: usize) -> Result<(), TmRun> {
    if PINNED_FIELD_WIDTHS.contains(&width) { Ok(()) } else { Err(TmRun::TooLarge) }
}

/// Lower then simulate ONCE, at `enc`'s own width, with no search. What the step-count goldens and the
/// attribution survey use, so their numbers stay comparable even as auto-fit changes what a program
/// costs end to end.
pub fn run_tm_at(core: &Core, enc: &dyn Encoding, caps: TmCaps) -> TmRun {
    let (prog, sm) = match lower_and_size(core) {
        Ok(p) => p,
        Err(e) => return e,
    };
    attempt(&prog, enc, FrameMode::FullBank, sm.n_slots(), caps).map_or(TmRun::TooLarge, |a| a.0)
}

/// Whether `prog` is refused before any machine is built: by one of the four bounds `sized` checks (the
/// register file, the `Loc` bank of a program with calls, the `Mul` count, the `Div` and `Mod` count).
/// `false` for a program those bounds admit, which the state ceiling can still refuse once its gadgets are
/// built.
///
/// `TmRun::TooLarge` does not carry which bound refused, and a caller explaining the refusal needs it: the
/// state ceiling's figure is false for a program a count refused before any state was built. It takes the
/// refused `Program`, not its `Core`, because the as-built and optimized forms of one `Core` can meet
/// different bounds.
#[must_use]
pub fn refused_before_building(prog: &Program) -> bool {
    matches!(sized(prog), Err(TmRun::TooLarge))
}

#[cfg(test)]
mod run_tm_tests {
    use super::*;
    use crate::desugar::desugar;
    use crate::parser::parse;
    use crate::tm::test_fixtures::core_of;
    use crate::value::Value;

    /// Auto-fit settles on the narrowest power-of-two width at which nothing overflows, and the answer
    /// is the one the default 64-wide bank gives. The WIDTHS are the interesting assertion: a program
    /// storing 7 must not be run on a 64-cell bank.
    #[test]
    fn run_tm_auto_fits_the_width_per_program() {
        fn fitted(src: &str) -> (Value, Option<usize>) {
            let core = core_of(src);
            let expected = crate::run(src).expect("reference run failed");
            let (run, width) = run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS);
            match run {
                TmRun::Ran { tapes } => {
                    (decode_tape_reason(&tapes, &expected, &Unary::default()).expect("decode"), width)
                }
                other => panic!("tm did not run: {other:?}"),
            }
        }
        assert_eq!(fitted("let a: Nat = 1; a + 2 * 3"), (Value::Nat(7), Some(8)));
        assert_eq!(fitted("let a: Nat = 3; a - 5"), (Value::Nat(0), Some(8)));
        assert_eq!(fitted("let x: Nat = 40; x + 2"), (Value::Nat(42), Some(64)));
        assert_eq!(fitted("let xs: List<Nat> = [1, 2, 3]; xs"), (Value::list_of_nats(&[1, 2, 3]), Some(4)));
    }

    /// A tape decodes to the same value under an encoding instance of ANY width, for both encodings.
    ///
    /// Both decoders are structural — they read one delimiter to the next — so the width the machine
    /// was lowered at does not have to reach the decoder at all.
    ///
    /// Three things keep this from passing vacuously:
    ///
    ///   * The programs fit BELOW 64, asserted rather than assumed. At 64 a strict decoder and a
    ///     structural one agree, so a corpus that all fitted at the ceiling would prove nothing.
    ///   * Reader widths run in BOTH directions from the fitted one, including widths NARROWER than the
    ///     tape was laid out at. That is not decoration: a ONE-SIDED width dependence added to
    ///     `Binary::decode_nat` (`if n > self.width { return None }`) would pass the default reader (64)
    ///     AND the fitted reader (8), and only `read at 4` would catch it.
    ///   * The corpus reaches the HEAP (`[20, 25, 30]`, `head(tail(..))`) and the STACK (`sum`), so
    ///     `parse_heap_cells` and its pointer chain are covered too, not just `decode_nat` on slot 0.
    ///
    /// The values are load-bearing. A corpus of `1 + 2 * 3`, `[1, 2, 3]` and `sum(4)` fits BINARY at 4
    /// for every program — `MIN_FIELD_WIDTH`, the narrowest width the search tries — so `MIN_FIELD_WIDTH` in
    /// the reader list would never be narrower than the tape, and the narrower direction would go
    /// unexercised for the very encoding this test exists for. Values in [16, 31] are what put unary at
    /// 32 and binary at 8 simultaneously, and the `MIN_FIELD_WIDTH < width` assertion below is what
    /// stops a future edit from losing that.
    #[test]
    fn a_tape_decodes_the_same_at_every_reader_width() {
        for src in [
            "let a: Nat = 20; a + 5",
            "let xs: List<Nat> = [20, 25, 30]; xs",
            "let xs: List<Nat> = [20, 25, 30]; head(tail(xs))",
            "fn sum(n: Nat) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(6)",
        ] {
            let core = core_of(src);
            let expected = crate::run(src).expect("reference run failed");
            // A reader's field width is a char machine's; the symbolic machine has none.
            for enc in [&Unary::default() as &dyn Encoding, &Binary::default()] {
                let (run, width) = run_tm_fitted(&core, enc, TM_DEFAULT_CAPS);
                let TmRun::Ran { tapes } = run else { panic!("`{src}` did not run: {run:?}") };
                let width = width.expect("a bounded encoding reports a fitted width");
                // Both bounds are non-vacuity guards, in opposite directions: at the ceiling a strict
                // decoder and a structural one agree, and at the floor no reader below is available.
                assert!(width < MAX_FIELD_WIDTH, "`{src}` fitted to {width}: at the ceiling this proves nothing");
                assert!(MIN_FIELD_WIDTH < width, "`{src}` fitted to {width}: no reader is narrower than the tape");
                // The DEFAULT instance (64 cells), NOT `enc.at_width(width)`.
                assert_eq!(
                    decode_tape_reason(&tapes, &expected, enc).ok(),
                    Some(expected.clone()),
                    "`{src}`: default reader, tape written at {width}"
                );
                // Then widths above AND below the one the tape was actually laid out at.
                for reader in [MIN_FIELD_WIDTH, width, width * 2, MAX_FIELD_WIDTH] {
                    let at = enc.at_width(reader);
                    assert_eq!(
                        decode_tape_reason(&tapes, &expected, at.as_ref()).ok(),
                        Some(expected.clone()),
                        "`{src}`: written at {width}, read at {reader}"
                    );
                }
            }
        }
    }

    /// A value the tape cannot represent at ANY width up to the ceiling is REPORTED. Without the guard
    /// it would silently miscompile: the bank would be corrupted and a wrong answer would come back.
    #[test]
    fn a_value_beyond_the_ceiling_reports_overflow() {
        assert!(matches!(run_tm_fitted(&core_of("100 * 100"), &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::Overflow));
    }

    /// `2 * 2 * … * 2`, with more `Mul`s than `lower_tm::MAX_MUL_INSTRS`.
    fn too_many_muls() -> String {
        vec!["2"; crate::tm::lower_tm::MAX_MUL_INSTRS as usize + 2].join(" * ")
    }

    /// More than `lower_tm::MAX_FRAME_LOC` (1,000) locals in a function that contains a call.
    fn a_frame_bank_too_wide() -> String {
        const N: usize = 1_100;
        let params: String = (0..N).map(|i| format!("p{i}, ")).collect();
        format!("fn g(y) {{ y }} fn f({params}n) {{ g(n) }} f({}3)", "1, ".repeat(N))
    }

    /// A program with more `Mul`s than `lower_tm::MAX_MUL_INSTRS` must be reported as `TooLarge`
    /// through `run_tm_at`/`run_tm_fitted` alike — never `Ran` (the machine `lower_tm` refuses
    /// to build cannot have simulated to a value) and never retried as `Overflow` (which would just
    /// re-refuse the same program at every width up to the ceiling).
    #[test]
    fn too_many_muls_is_reported_as_too_large_not_ran_or_overflow() {
        let core = core_of(&too_many_muls());
        assert!(matches!(run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::TooLarge));
        assert!(matches!(run_tm_at(&core, &Unary::default(), TM_DEFAULT_CAPS), TmRun::TooLarge));
        let (fitted, width) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
        assert!(matches!(fitted, TmRun::TooLarge), "got {fitted:?}");
        assert_eq!(width, None, "a refused program was never fitted to any width");
    }

    /// `2 / 2 % 2 / …`, one more division than `lower_tm::MAX_DIV_INSTRS`, alternating `Div` and `Mod`
    /// so the bound is seen to count both. Built as `Core` directly, as the reference's own division
    /// tests are, so nothing here leans on the front end.
    fn too_many_divs() -> Core {
        use crate::core::BinOp;
        let n = crate::tm::lower_tm::MAX_DIV_INSTRS + 1;
        (0..n).fold(Core::Nat(0, 2), |acc, i| {
            let op = if i % 2 == 0 { BinOp::Div } else { BinOp::Mod };
            Core::BinOp(2 * i + 1, op, Box::new(acc), Box::new(Core::Nat(2 * i + 2, 2)))
        })
    }

    /// More divisions than `lower_tm::MAX_DIV_INSTRS` are `TooLarge` through every entry point, as too
    /// many `Mul`s are: never `Ran`, and never retried as `Overflow`.
    #[test]
    fn too_many_divs_is_reported_as_too_large_not_ran_or_overflow() {
        let core = too_many_divs();
        assert!(matches!(run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::TooLarge));
        assert!(matches!(run_tm_at(&core, &Unary::default(), TM_DEFAULT_CAPS), TmRun::TooLarge));
        let (fitted, width) = run_tm_fitted(&core, &Binary::default(), TM_DEFAULT_CAPS);
        assert!(matches!(fitted, TmRun::TooLarge), "got {fitted:?}");
        assert_eq!(width, None, "a refused program was never fitted to any width");
    }

    /// `refused_before_building` answers for the four pre-checked bounds, and not for a program they admit.
    #[test]
    fn refused_before_building_is_the_pre_checked_refusals() {
        let refused = |core: &Core| refused_before_building(&lower_program(core).expect("lowers to rxm"));
        assert!(refused(&too_many_divs()));
        assert!(refused(&core_of(&too_many_muls())));
        assert!(refused(&core_of(&a_frame_bank_too_wide())));
        assert!(!refused(&core_of("1 + 2")));
    }

    /// `sized` mirrors `div_count_unrepresentable` too, so the refusal above comes before `lower_tm_all`
    /// builds anything, not from `lower_tm_all`'s own guard.
    #[test]
    fn sized_refuses_too_many_divs_before_a_machine_is_built() {
        let prog = lower_program(&too_many_divs()).expect("lowers to rxm");
        assert!(matches!(sized(&prog), Err(TmRun::TooLarge)), "`sized` lets the Div and Mod count through");
    }

    /// A call-containing program whose `Loc` bank is too wide to lay out (`MAX_FRAME_LOC`) is reported as
    /// `TooLarge` through `run_tm_at`/`run_tm_fitted`, not `Ran` over tapes that decode to nothing.
    /// The outcome cannot say which guard refused: frame gadgets for a bank this wide would also pass
    /// `MAX_MACHINE_STATES`. `sized_refuses_both_fixtures_before_a_machine_is_built` holds the early exit.
    #[test]
    fn a_frame_bank_too_wide_to_lay_out_is_too_large_not_ran() {
        let core = core_of(&a_frame_bank_too_wide());
        assert!(matches!(run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0, TmRun::TooLarge));
        assert!(matches!(run_tm_at(&core, &Unary::default(), TM_DEFAULT_CAPS), TmRun::TooLarge));
    }

    /// `sized` mirrors `frame_bank_unrepresentable` and `mul_count_unrepresentable`, so every `run_tm_*` entry
    /// point refuses both fixtures before `lower_tm_all` builds anything. Without the frame-bank check the state
    /// ceiling answers that fixture with the same `TooLarge`, after building its gadgets, which no outcome
    /// above can tell apart.
    #[test]
    fn sized_refuses_both_fixtures_before_a_machine_is_built() {
        for (name, src) in [("the Mul count", too_many_muls()), ("the frame bank", a_frame_bank_too_wide())] {
            let prog = lower_program(&core_of(&src)).expect("both lower to rxm");
            assert!(matches!(sized(&prog), Err(TmRun::TooLarge)), "`sized` lets {name} through");
        }
    }

    /// Both refusals above reach the session's path, `run_tm_described_program` over `lower_program`'s
    /// program, as the same `TooLarge` under either encoding, and as an `Err`, since no run started.
    #[test]
    fn the_described_run_of_a_lowered_program_refuses_both_as_too_large() {
        let outcomes: Vec<String> = [too_many_muls(), a_frame_bank_too_wide()]
            .iter()
            .flat_map(|src| {
                let prog = lower_program(&core_of(src)).expect("both lower to rxm");
                // `sized`'s limits are the char lowering's; the symbolic machine's are `symbolic::lower`'s.
                [EncodingKind::Unary, EncodingKind::Binary].map(|kind| {
                    format!("{:?}", run_tm_described_program(&prog, kind, Ty::Nat, TM_DEFAULT_CAPS).map(|d| d.run))
                })
            })
            .collect();
        assert_eq!(outcomes, ["Err(TooLarge)"; 4]);
    }

    /// `run_tm_at` does NOT search: it runs once at the encoding's own width, which is what the step
    /// goldens and the attribution survey need in order to stay comparable.
    #[test]
    fn run_tm_at_pins_the_width() {
        let core = core_of("let a: Nat = 1; a + 2 * 3");
        assert!(matches!(run_tm_at(&core, &Unary::at(4), TM_DEFAULT_CAPS), TmRun::Overflow));
        assert!(matches!(run_tm_at(&core, &Unary::at(8), TM_DEFAULT_CAPS), TmRun::Ran { .. }));
    }

    /// Divergence must NOT be mistaken for a too-narrow field and retried: `head(nil)` spins to a cap at
    /// every width, so auto-fit must report that from the FIRST attempt rather than climbing to 64 and
    /// burning a full step budget at each width on the way.
    #[test]
    fn divergence_is_not_retried_as_an_overflow() {
        let core = core_of("head(nil)");
        let (run, width) = run_tm_fitted(&core, &Unary::default(), TmCaps { steps: 50_000, cells: 50_000 });
        assert!(matches!(run, TmRun::HitCap), "a deref fault spins to a cap, it does not overflow");
        assert_eq!(width, Some(MIN_FIELD_WIDTH), "and it must not have been retried at a wider bank");
    }

    fn tm_value(src: &str) -> Value {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let core = desugar(&prog.unwrap());
        let expected = crate::run(src).expect("reference run failed");
        match run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0 {
            TmRun::Ran { tapes } => decode_tape_reason(&tapes, &expected, &Unary::default()).expect("decode failed"),
            other => panic!("tm did not run: {other:?}"),
        }
    }

    #[test]
    fn run_tm_on_control_flow_programs() {
        assert_eq!(tm_value("1 + 2 * 3"), Value::Int(7));
        assert_eq!(tm_value("let a: Nat = 3; a - 5"), Value::Nat(0));
        assert_eq!(tm_value("if 2 > 1 { 10 } else { 20 }"), Value::Int(10));
        assert_eq!(tm_value("let x: Nat = 40; x + 2"), Value::Nat(42));
        assert_eq!(
            tm_value("let mut n = 3; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc"),
            Value::Int(3)
        );
    }

    /// `run_tm_fitted` defunctionalizes a higher-order program (a function received as a value) before lowering.
    #[test]
    fn run_tm_defunctionalizes_higher_order_programs() {
        assert_eq!(tm_value("fn apply2(f, x) { f(x) } fn add1(x) { x + 1 } apply2(add1, 5)"), Value::Int(6));
        assert_eq!(
            tm_value(
                "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
                 fn add1(x) { x + 1 }\n\
                 [3, 1, 2].map(add1)"
            ),
            Value::list_of_ints(&[4, 2, 3])
        );
    }

    /// A directly-applied, call-only `let`-bound lambda must run on the TM: `lower_program` tries
    /// direct `lower_rxm` first precisely so this (a shape `defunc`'s `LetRec`-only peel does not
    /// recognize) does not fall to `LowerError`.
    #[test]
    fn run_tm_runs_a_directly_applied_let_bound_lambda() {
        assert_eq!(tm_value("let add1 = |x: Nat| x + 1; add1(41)"), Value::Nat(42));
    }

    /// Totality: a deep FIRST-order program (a huge list literal desugars to a ~40,000-deep
    /// `cons`/`Apply` spine) must make `run_tm_fitted` return cleanly, never crash the process. Mirrors
    /// `rxm_oracle.rs::deep_list_literal_lowers_without_overflowing` but end-to-end through
    /// `run_tm_fitted`. Run on an explicit 8 MiB thread -- the production stack size
    /// `lower_rxm::MAX_LOWER_DEPTH` / `defunc::MAX_DEFUNC_DEPTH` are tuned against (see that doc
    /// comment for why a smaller test thread would overflow before either guard fires; do NOT
    /// shrink this).
    #[test]
    fn run_tm_deep_list_literal_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let src = format!("[{}]", vec!["1"; 40_000].join(", "));
                let (prog, ds) = parse(&src);
                assert!(ds.is_empty(), "parse errors: {ds:?}");
                let core = desugar(&prog.unwrap());
                match run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0 {
                    TmRun::LowerError(_) | TmRun::HitCap | TmRun::Overflow | TmRun::TooLarge => {}
                    TmRun::Ran { .. } => panic!("expected anything but Ran for a 40k-deep list literal"),
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// **`TOODEEP`'S SENTENCE NAMES THE LIMIT THE GUARD HOLDS**: each element of a list literal or statement of a block
    /// is a level, as are the list's or block's end and each level nested inside them, so a list of `0`s or a block of
    /// `let`s is refused first at 580 of them, and a list of `[0]`s or a block of `1 + 1;`s, each nesting one level
    /// more, at 579. On an 8 MiB thread, for the reason `run_tm_deep_list_literal_does_not_overflow` gives.
    #[test]
    fn too_deep_names_the_limit_the_guard_holds() {
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                for (what, refused) in [("[0, …]", 580), ("let …; 0", 580), ("[[0], …]", 579), ("1 + 1; … 0", 579)]
                {
                    let core = |n: usize| core_of(&crate::tm::test_fixtures::too_deep_shape(what, n));
                    assert!(lower_program(&core(refused - 1)).is_ok(), "{what} of {}", refused - 1);
                    let Err(e) = lower_program(&core(refused)) else { panic!("{what} of {refused} lowered") };
                    assert_eq!(e.to_string(), "the program nests deeper than the rxm lowering's 580 levels", "{what}");
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// `attempt` initializes WORK from the encoding, and for unary that must be the EMPTY tape the
    /// unary gadgets start from: a non-empty unary WORK would shift every step count in the goldens.
    #[test]
    fn unary_starts_with_an_empty_work_tape() {
        assert_eq!(Unary::default().init_work(), Vec::<Symbol>::new());
        assert_eq!(Unary::at(4).init_work(), Vec::<Symbol>::new());
    }

    /// `DescribedRun.steps` is the δ-count of the run whose outcome `run` reports — the number a UI
    /// shows as "2,870 steps" and uses as the denominator of a progress bar.
    ///
    /// PINNED AGAINST THE CURSOR, not against a literal alone. The same machine driven through a
    /// `TmCursor` must reach the same total, because the product reads one number from the fitting run
    /// and drives the other from the cursor, and two sources for one number is a drift hazard.
    #[test]
    fn described_run_reports_the_step_count_the_cursor_reaches() {
        use crate::trace::TmCursor;

        let (program, _) = crate::parser::parse("let x: Nat = 40; x + 2");
        let program = program.expect("parses");
        let ty = crate::typeck::result_type(&program).expect("typechecks");
        let core = crate::desugar::desugar(&program);

        let d = run_tm_described(&core, EncodingKind::Unary, ty, TM_DEFAULT_CAPS).expect("runs");
        assert!(matches!(d.run, TmRun::Ran { .. }), "this program halts, got {:?}", d.run);
        assert_eq!(d.steps, 2870, "the pinned δ-count for `let x: Nat = 40; x + 2` under Unary");

        let init = d.header.init(d.machine.tapes);
        let mut cursor = TmCursor::new(&d.machine, &init, TM_DEFAULT_CAPS);
        while cursor.next().is_some() {}
        assert_eq!(cursor.steps_taken(), d.steps, "the fitting run and the cursor must not drift");
    }

    /// A program past the state ceiling must be reported as `TooLarge` and NEVER as `Ran`/`HitCap` —
    /// asserted through `attempt`, not just `lower_tm_guarded`.
    ///
    /// This is the whole reason the refusal is plumbed. `lower_tm_all` answers a refusal with a
    /// degenerate machine that halts immediately; if that reached `attempt` unlabelled it would
    /// simulate, halt at a state that is not the overflow guard, and come back as `Ran` over tapes
    /// that decode to nothing. Asserting only `lower_tm_guarded(..).is_none()` does not exercise that:
    /// it would stay green even if `attempt` stopped checking the `Option` and simulated the
    /// degenerate machine anyway.
    ///
    /// `run_tm_at`/`run_tm_fitted`/`run_tm_described` all take `&Core`, not `&Program`, and
    /// there is no fast route to a `Core` this large: `parser::MAX_TOKENS` caps `code.len()` far below
    /// `MAX_MACHINE_STATES`, even for the depth-unbounded balanced-tree shape that spends its whole
    /// token budget on instructions — the front door cannot reach this input at all, by design (see
    /// `state_cost_probe.rs`'s section A/C/F). `attempt` is the actual entry point every one of those
    /// four functions maps its `None` through — the one-line mapping below is copied verbatim from
    /// `run_tm_at` — so calling it directly here is the cheapest REAL exercise of the same
    /// classification those four callers depend on, not a substitute for it.
    ///
    /// Built as rxm rather than compiled from source: the front door refuses such a source (see above),
    /// and `code.len()` alone is a lower bound on the state count, so this trips `lower_tm_all`'s cheap
    /// pre-check, allocating only the two scaffolding states (`halt`, `overflow`) before refusing.
    #[test]
    fn a_program_past_the_state_ceiling_is_too_large_not_ran() {
        use crate::tm::build::MAX_MACHINE_STATES;
        use crate::tm::rxm::{Instr, Program};

        let prog = Program { code: vec![Instr::Halt; MAX_MACHINE_STATES + 1], labels: Vec::new() };
        assert!(
            lower_tm_guarded(&prog, &Unary::default()).is_none(),
            "a code stream longer than the ceiling cannot fit and must be refused, not laid out"
        );

        // NOT the end-to-end assertion: `attempt` is private, so this exercises the classification
        // `run_tm_at`/`run_tm_fitted`/`run_tm_described` all wrap, not the public entry points
        // themselves (see the doc comment above for why that is still a real exercise, not a
        // substitute). The genuinely end-to-end assertion — that `TooLarge` reaches a caller through
        // the public API — is `guard_counterexamples.rs`'s slow-tier
        // `a_program_past_the_ceiling_reaches_the_caller_as_too_large`. `.map_or(TmRun::TooLarge, |a|
        // a.0)` below is `run_tm_at`'s own mapping, reused rather than reimplemented so this cannot
        // silently test a mapping production does not use.
        let n_slots = n_slots_of(&prog);
        let run = attempt(&prog, &Unary::default(), FrameMode::FullBank, n_slots, TM_DEFAULT_CAPS)
            .map_or(TmRun::TooLarge, |a| a.0);
        assert!(matches!(run, TmRun::TooLarge), "a program past the ceiling must report TooLarge, got {run:?}");
    }

    /// A program the ceiling does NOT refuse still runs, and still gives the reference answer. The
    /// other half of every guard in this tree: refusing correctly is worthless if it also refuses
    /// what it should admit.
    #[test]
    fn an_ordinary_program_still_runs_under_the_ceiling() {
        let core = core_of("let x: Nat = 40; x + 2");
        let described = run_tm_described(&core, EncodingKind::Unary, Ty::Nat, TM_DEFAULT_CAPS)
            .expect("an ordinary program must not be refused");
        assert!(matches!(described.run, TmRun::Ran { .. }), "got {:?}", described.run);
    }

    /// The fitted and pinned paths agree when the pinned width is the one fitting would have chosen.
    ///
    /// This is the test that catches `describe_at` being wired into only one of the two entry
    /// points, or the two disagreeing about how a header is built.
    #[test]
    fn the_pinned_path_agrees_with_the_fitted_one_at_the_width_fitting_chose() {
        let core = desugar(&crate::parser::parse("1 + 2").0.unwrap());
        let ty = crate::ty::Ty::Nat;
        let fitted = run_tm_described(&core, EncodingKind::Unary, ty.clone(), TM_DEFAULT_CAPS).unwrap();
        let width = fitted.header.width;
        let pinned = run_tm_described_at(&core, EncodingKind::Unary, ty, TM_DEFAULT_CAPS, width).unwrap();
        assert_eq!(pinned.header.width, fitted.header.width);
        assert_eq!(pinned.steps, fitted.steps, "the same machine must take the same number of steps");
    }

    /// A width too narrow for the program's values comes back as `Ok` carrying `Overflow`, NOT as an
    /// `Err`. `emit`'s refusal reads that variant, so turning it into an error here would change a
    /// user-visible message in a different crate.
    #[test]
    fn a_pinned_width_that_is_too_narrow_returns_ok_with_overflow() {
        // A value needing more than MIN_FIELD_WIDTH cells under unary, pinned at MIN_FIELD_WIDTH.
        let core = desugar(&crate::parser::parse("let x: Nat = 40; x + 2").0.unwrap());
        let got = run_tm_described_at(&core, EncodingKind::Unary, crate::ty::Ty::Nat, TM_DEFAULT_CAPS, MIN_FIELD_WIDTH)
            .unwrap();
        assert!(matches!(got.run, TmRun::Overflow), "got {:?}", got.run);
        assert_eq!(got.header.width, MIN_FIELD_WIDTH, "the header records the width it was pinned to");
    }

    /// **A WIDTH OUTSIDE THE ENCODINGS' RANGE IS A `TooLarge`, NEVER A PANIC.** Unchecked, `usize::MAX`
    /// would reach `Unary::init_reg` and abort the process on a `capacity overflow`, breaking the
    /// workspace manifest's "no library path may panic" rule. Both directions are pinned: below
    /// `PINNED_FIELD_WIDTHS`, above it, and `usize::MAX`.
    #[test]
    fn a_width_outside_the_encodings_range_is_refused_rather_than_panicking() {
        let core = desugar(&crate::parser::parse("1 + 2").0.unwrap());
        for width in [PINNED_FIELD_WIDTHS.start() - 1, MAX_FIELD_WIDTH + 1, usize::MAX] {
            let got = run_tm_described_at(&core, EncodingKind::Unary, crate::ty::Ty::Nat, TM_DEFAULT_CAPS, width);
            assert!(matches!(got, Err(TmRun::TooLarge)), "width {width} must be refused, got {got:?}");
        }
    }

    /// And both bounds themselves are still admitted, with the search's first rung between them, so the
    /// guard above is not an off-by-one that refuses its own floor or a width the search uses.
    #[test]
    fn the_pinned_width_bounds_themselves_are_accepted() {
        assert_eq!(
            PINNED_FIELD_WIDTHS,
            1..=64,
            "the pinnable widths, by value, so a moved floor or ceiling shows here"
        );
        let core = desugar(&crate::parser::parse("1 + 2").0.unwrap());
        for width in [*PINNED_FIELD_WIDTHS.start(), MIN_FIELD_WIDTH, MAX_FIELD_WIDTH] {
            let got = run_tm_described_at(&core, EncodingKind::Unary, crate::ty::Ty::Nat, TM_DEFAULT_CAPS, width)
                .unwrap_or_else(|e| panic!("width {width} must be accepted, got {e:?}"));
            assert_eq!(got.header.width, width);
        }
    }

    /// The program-taking pinned path builds the same machine, header and run as the program-taking
    /// search at the width the search settled on. `40 + 2` under binary must widen past
    /// `MIN_FIELD_WIDTH`, so the search ran more than one attempt and the pin ran one: agreement here
    /// means the pin skips the ladder and nothing else.
    #[test]
    fn the_pinned_program_path_agrees_with_the_fitted_one_at_the_width_fitting_chose() {
        let prog = lower_program(&core_of("40 + 2")).unwrap();
        let fitted = run_tm_described_program(&prog, EncodingKind::Binary, Ty::Nat, TM_DEFAULT_CAPS).unwrap();
        let width = fitted.header.width;
        assert!(width > MIN_FIELD_WIDTH, "fitted to {width}: the search must have widened for this to test anything");
        let pinned = run_tm_described_program_at(&prog, EncodingKind::Binary, Ty::Nat, TM_DEFAULT_CAPS, width).unwrap();
        assert!(matches!(pinned.run, TmRun::Ran { .. }), "got {:?}", pinned.run);
        assert_eq!(pinned.header, fitted.header);
        assert_eq!(pinned.steps, fitted.steps, "the same machine must take the same number of steps");
        assert_eq!(pinned.machine.states.len(), fitted.machine.states.len());
        assert!(pinned.machine == fitted.machine, "the pinned and fitted machines differ");
    }

    /// A width too narrow for the program's values is `Ok` carrying `Overflow`, as from
    /// `run_tm_described_at`: the web keeps that run as a TM halting in `overflow`, so it must come
    /// back with a machine and a header, not as an `Err`.
    #[test]
    fn a_pinned_program_width_that_is_too_narrow_returns_ok_with_overflow() {
        let prog = lower_program(&core_of("40 + 2")).unwrap();
        // A pinned field width is a char machine's; the symbolic machine has none.
        for kind in [EncodingKind::Unary, EncodingKind::Binary] {
            let got = run_tm_described_program_at(&prog, kind, Ty::Nat, TM_DEFAULT_CAPS, MIN_FIELD_WIDTH).unwrap();
            assert!(matches!(got.run, TmRun::Overflow), "{kind:?}: got {:?}", got.run);
            assert_eq!(got.header.width, MIN_FIELD_WIDTH, "{kind:?}: the header records the pinned width");
        }
    }

    /// A width outside the encodings' range is a `TooLarge`, never a panic, on the program-taking path
    /// too: it is public, and an unchecked `usize::MAX` reaches `Unary::init_reg`.
    #[test]
    fn a_pinned_program_width_outside_the_encodings_range_is_refused_rather_than_panicking() {
        let prog = lower_program(&core_of("1 + 2")).unwrap();
        // A pinned field width is a char machine's; the symbolic machine has none.
        for kind in [EncodingKind::Unary, EncodingKind::Binary] {
            for width in [PINNED_FIELD_WIDTHS.start() - 1, MAX_FIELD_WIDTH + 1, usize::MAX] {
                let got = run_tm_described_program_at(&prog, kind, Ty::Nat, TM_DEFAULT_CAPS, width);
                assert!(matches!(got, Err(TmRun::TooLarge)), "{kind:?} width {width} must be refused, got {got:?}");
            }
        }
    }

    /// Both bounds and the search's first rung are admitted on the program-taking path, so its range
    /// check is not an off-by-one that refuses its own floor or a width the search uses. `0` fits a
    /// one-cell field in both encodings, so the run at each completes.
    #[test]
    fn the_pinned_program_width_bounds_themselves_are_accepted() {
        let prog = lower_program(&core_of("0")).unwrap();
        // A pinned field width is a char machine's; the symbolic machine has none.
        for kind in [EncodingKind::Unary, EncodingKind::Binary] {
            for width in [*PINNED_FIELD_WIDTHS.start(), MIN_FIELD_WIDTH, MAX_FIELD_WIDTH] {
                let got = run_tm_described_program_at(&prog, kind, Ty::Nat, TM_DEFAULT_CAPS, width)
                    .unwrap_or_else(|e| panic!("{kind:?} width {width} must be accepted, got {e:?}"));
                assert_eq!(got.header.width, width);
                assert!(matches!(got.run, TmRun::Ran { .. }), "{kind:?} width {width}: got {:?}", got.run);
            }
        }
    }

    /// The same program the pinned narrow width overflows on is accepted by the search, which is the
    /// difference pinning a width exists to express.
    #[test]
    fn the_search_accepts_what_a_narrow_pin_refuses() {
        let core = desugar(&crate::parser::parse("let x: Nat = 40; x + 2").0.unwrap());
        let fitted = run_tm_described(&core, EncodingKind::Unary, crate::ty::Ty::Nat, TM_DEFAULT_CAPS).unwrap();
        assert!(!matches!(fitted.run, TmRun::Overflow), "the search must widen past the overflow");
        assert!(fitted.header.width > MIN_FIELD_WIDTH, "and must have actually widened");
    }

    /// PINNED END TO END THROUGH BOTH PUBLIC ENTRY POINTS RATHER THAN THROUGH THE HELPER THEY SHARE:
    /// `run_tm_fitted` and `run_tm_described` must fit the same width. Written through the public
    /// functions on purpose: a divergence in how each one CALLS the helper is invisible to a test of
    /// the helper itself.
    ///
    /// The corpus is chosen so the search does real work. `1 + 2` fits at `MIN_FIELD_WIDTH` and never
    /// retries; `40 + 2` and `1 + 2 * 3` must widen; `head(nil)` reaches a cap rather than the overflow
    /// guard, so it exercises the early return that must NOT retry.
    #[test]
    fn the_two_entry_points_fit_the_same_width() {
        for src in ["1 + 2", "40 + 2", "1 + 2 * 3", "sum(4)", "head(nil)"] {
            let core = core_of(src);
            // A fitted field width is a char machine's; the symbolic machine has none.
            for (name, kind, enc) in [
                ("unary", EncodingKind::Unary, Box::new(Unary::default()) as Box<dyn Encoding>),
                ("binary", EncodingKind::Binary, Box::new(Binary::default()) as Box<dyn Encoding>),
            ] {
                let caps = TmCaps { steps: 50_000, cells: 50_000 };
                let (_, fitted) = run_tm_fitted(&core, &*enc, caps);
                let described = run_tm_described(&core, kind, crate::ty::Ty::Nat, caps);
                match (fitted, described) {
                    (Some(w), Ok(d)) => assert_eq!(w, d.header.width, "`{src}` under {name}"),
                    (None, Err(_)) => {}
                    (f, d) => panic!(
                        "`{src}` under {name}: fitted said {f:?}, described said {:?}",
                        d.map(|d| d.header.width)
                    ),
                }
            }
        }
    }
}

#[cfg(test)]
mod rxm_form_tests {
    use super::*;
    use crate::tm::test_fixtures::core_of;

    #[test]
    fn as_built_is_the_program_lower_program_returns() {
        for src in ["fn f(n) { n * 2 } f(3)", "fn ap(g, x) { g(x) } ap(|x| x + 1, 2)"] {
            let core = core_of(src);
            let want = lower_program_mapped(&core).unwrap();
            let got = lower_program_mapped_as(&core, RxmForm::AsBuilt).unwrap();
            assert_eq!((got.origins, got.synthetic), (want.origins, want.synthetic), "{src}");
            assert_eq!(lower_program_as(&core, RxmForm::AsBuilt).unwrap(), want.program, "{src}");
        }
    }
}

#[cfg(test)]
mod opt_config_tests {
    use super::*;
    use crate::tm::rxm::{DEFAULT_CAPS, RxmRun, run_rxm};
    use crate::tm::symbolic::{RegTapes, SymbolicRun, run_symbolic_program_with};
    use crate::tm::test_fixtures::core_of;

    const GO: &str = "fn go(n, a, b) { if n == 0 { a * 10 + b } else { go(n - 1, b, a) } } go(3, 1, 2)";
    const AP: &str = "fn ap(g, x) { g(x) } ap(|x| x + 1, 2)";
    const AP_DEEP: &str = "fn ap(g, x, n) { if n > 0 { ap(g, x, n - 1) } else { g(x) } } ap(|x| x + 1, 2, 1)";
    const EVEN_ODD: &str = "fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } } \
                            fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } } is_even(4) && is_odd(5)";
    const FIB: &str = "fn fib(n) { if n <= 1 { n } else { fib(n - 1) + fib(n - 2) } } fib(7)";

    fn with(level: OptLevel, edit: impl FnOnce(&mut OptConfig)) -> OptConfig {
        let mut config = OptConfig::for_level(level);
        edit(&mut config);
        config
    }

    fn lowered(src: &str, config: OptConfig) -> Lowered {
        lower_program_mapped_with(&core_of(src), config).unwrap()
    }

    /// The number `prog` halts with. The heap is left out: a closure `known-closures` never builds
    /// leaves a cell less behind, and every program here answers a number.
    fn value(prog: &Program) -> u64 {
        match run_rxm(prog, DEFAULT_CAPS) {
            RxmRun::Ran(outcome) => outcome.result,
            other => panic!("{other:?}"),
        }
    }

    fn rxm_steps(src: &str, level: OptLevel) -> u64 {
        let prog = lowered(src, OptConfig::for_level(level)).program;
        let mut cursor = crate::trace::RxmCursor::new(&prog, DEFAULT_CAPS);
        for _ in cursor.by_ref() {}
        cursor.steps_taken()
    }

    /// The steps `kind`'s machine for `src` under `config` takes to a value, laid out with `config`'s frames.
    fn tm_steps(src: &str, config: OptConfig, kind: MachineKind) -> u64 {
        let prog = lowered(src, config).program;
        match kind {
            MachineKind::Unary | MachineKind::Binary => {
                let encoding = kind.encoding().unwrap();
                let d = run_tm_described_program_with(&prog, config, encoding, Ty::Nat, TM_DEFAULT_CAPS).unwrap();
                assert!(matches!(d.run, TmRun::Ran { .. }), "{src} under {config:?} on {kind:?}: {:?}", d.run);
                d.steps
            }
            MachineKind::Symbolic => {
                let run = run_symbolic_program_with(&prog, config, RegTapes::Auto, TM_DEFAULT_CAPS).unwrap();
                let SymbolicRun::Ran { outcome, steps } = run else { panic!("{src} under {config:?}: {run:?}") };
                assert_eq!(outcome.result, value(&prog), "{src} under {config:?} on {kind:?}");
                steps
            }
        }
    }

    /// The calls `go`'s own body makes to `go`: those before the root's code, which the program's
    /// first instruction jumps to.
    fn self_calls_of_go(prog: &Program) -> usize {
        let at = |name: &str| prog.labels.iter().find(|(l, _)| l == name).map(|(_, i)| *i);
        let go = prog.labels.iter().find(|(l, _)| l.starts_with("go")).map(|(l, _)| l.clone()).unwrap();
        let Some(Instr::Jmp(skip)) = prog.code.first() else { panic!("no jump over the functions") };
        let root = at(skip).unwrap();
        prog.code[..root].iter().filter(|i| matches!(i, Instr::Call(l) if *l == go)).count()
    }

    /// `O0`, every pass turned off, and `live-frames` alone each lower to the program as built.
    #[test]
    fn configs_that_rewrite_nothing_match_as_built_byte_for_byte() {
        let first_order = "fn go(n, a) { if n == 0 { a } else { go(n - 1, a + 2) } } go(4, 1)";
        let none = with(OptLevel::O2, |c| OptPass::ALL.into_iter().for_each(|p| c.disable(p)));
        assert_eq!(none, OptConfig::default());
        let frames_only = with(OptLevel::O0, |c| c.enable(OptPass::LiveFrames));
        let frames_left = with(OptLevel::O2, |c| {
            OptPass::ALL.into_iter().filter(|p| *p != OptPass::LiveFrames).for_each(|p| c.disable(p))
        });
        assert_eq!(frames_left, frames_only);
        for src in [first_order, AP, FIB] {
            let want = lower_program_mapped(&core_of(src)).unwrap();
            for config in [OptConfig::for_level(OptLevel::O0), none, frames_only] {
                let got = lowered(src, config);
                assert_eq!(
                    (&got.program, &got.origins, &got.synthetic),
                    (&want.program, &want.origins, &want.synthetic),
                    "{src} under {config:?}"
                );
            }
        }
    }

    #[test]
    fn o2_is_rxm_form_optimized() {
        for src in [GO, AP, FIB, "1 + 2 * 3", "let x = 1; let y = x; y + 2", "head(nil)"] {
            let core = core_of(src);
            let got = lower_program_mapped_with(&core, OptConfig::for_level(OptLevel::O2)).unwrap();
            let want = lower_program_mapped_as(&core, RxmForm::Optimized).unwrap();
            assert_eq!(
                (got.program, got.origins, got.synthetic),
                (want.program, want.origins, want.synthetic),
                "{src}"
            );
        }
        assert_eq!(OptConfig::for_level(RxmForm::Optimized.level()).frame_mode(), FrameMode::LiveLocs);
        assert_eq!(OptConfig::for_level(RxmForm::AsBuilt.level()).frame_mode(), FrameMode::FullBank);
    }

    /// Each pass, turned on over `O0` and off under `O2`, changes the program and keeps the value;
    /// `cse` changes it over `copy-prop` and `cycle-copies` over `tco`, and `live-frames` changes the
    /// machine's steps and leaves the program alone. Every case is checked before any fails, so one run names every pass that does
    /// nothing.
    #[test]
    fn every_pass_toggle_changes_output_on_over_o0_and_off_under_o2() {
        // `(pass, over O0, under O2)`. Under `O2`, `inline` and `const-fold` fold a call with known
        // arguments away, so the programs there recurse once first to keep their parameters unknown.
        let cases: [(OptPass, &[&str], &[&str]); 10] = [
            (
                OptPass::CopyProp,
                &["let x = 1; let y = x; y + 2"],
                &["fn f(a, n) { if n > 0 { f(a, n - 1) } else { let y = a; a + y } } f(3, 1)"],
            ),
            (OptPass::ConstFold, &["1 + 2 * 3"], &["1 + 2 * 3"]),
            (
                OptPass::Cse,
                &["fn f(a: Nat, b: Nat) { (a + b) * (b + a) } f(3, 4)"],
                &["fn f(a: Nat, b: Nat) { if a > 2 { f(a - 1, b) } else { (a + b) * (b + a) } } f(3, 1)"],
            ),
            (
                OptPass::JumpThread,
                &["if true { if false { 1 } else { 7 } } else { 9 }"],
                &[
                    "fn f(n, k) { if k > 0 { f(n, k - 1) } else { if n > 1 { if n > 2 { 1 } else { 2 } } else { 3 } } } f(5, 1)",
                ],
            ),
            (OptPass::Dce, &["let dead = 42; 7"], &["let dead = 42; 7"]),
            (
                OptPass::RegShare,
                &["fn f(x) { let a = x + 1; let b = a + 2; b } f(3)"],
                &[
                    "fn f(x, n) { if n > 0 { f(x, n - 1) } else { let a = x + 1; let b = a * a; let c = b + 2; c * c } } f(3, 1)",
                ],
            ),
            (OptPass::KnownClosures, &[AP], &[AP_DEEP]),
            // Each second program is higher order, so it lowers through `defunc`.
            (
                OptPass::Inline,
                &["fn sq(x) { x * x } sq(3)", "fn sq(x) { x * x } fn ap(g, v) { g(v) } ap(|x| x + 1, sq(3))"],
                &[
                    "fn sq(x) { x * x } sq(3)",
                    "fn sq(x) { x * x } fn ap(g, v, n) { if n > 0 { ap(g, v, n - 1) } else { g(v) } } ap(|x| x + 1, sq(3), 1)",
                ],
            ),
            (OptPass::Tco, &[GO], &[GO]),
            (OptPass::CycleCopies, &[EVEN_ODD], &[EVEN_ODD]),
        ];
        let mut failed = Vec::new();
        for (pass, over_o0, under_o2) in cases {
            // As built, each operand is lowered into a register of its own, so `cse` meets a repeat on the
            // same registers only once `copy-prop` has forwarded them; `cycle-copies` copies only for `tco`.
            let needs = match pass {
                OptPass::Cse => Some(OptPass::CopyProp),
                OptPass::CycleCopies => Some(OptPass::Tco),
                _ => None,
            };
            let below = with(OptLevel::O0, |c| needs.into_iter().for_each(|p| c.enable(p)));
            for &src in over_o0 {
                if needs.is_some() {
                    let alone = lowered(src, with(OptLevel::O0, |c| c.enable(pass))).program;
                    assert_eq!(alone, lowered(src, OptConfig::default()).program, "{} alone in `{src}`", pass.name());
                }
                let o0 = lowered(src, below).program;
                let mut over = below;
                over.enable(pass);
                let on = lowered(src, over).program;
                if on == o0 {
                    failed.push(format!("{} over {below:?} changes nothing in `{src}`", pass.name()));
                }
                assert_eq!(value(&on), value(&o0), "{} over {below:?} in `{src}`", pass.name());
            }
            for &src in under_o2 {
                let o2 = lowered(src, OptConfig::for_level(OptLevel::O2)).program;
                let off = lowered(src, with(OptLevel::O2, |c| c.disable(pass))).program;
                if off == o2 {
                    failed.push(format!("{} off under O2 changes nothing in `{src}`", pass.name()));
                }
                let want = value(&lowered(src, OptConfig::default()).program);
                assert_eq!(value(&o2), want, "`{src}` under O2");
                assert_eq!(value(&off), want, "{} off under O2 in `{src}`", pass.name());
            }
        }
        assert_eq!(cases.len() + 1, OptPass::ALL.len(), "a case per pass, and `live-frames` below");

        let frames = |config: OptConfig| {
            let steps: Vec<u64> = MachineKind::ALL.iter().map(|&kind| tm_steps(FIB, config, kind)).collect();
            (lowered(FIB, config).program, steps)
        };
        let pairs = [
            ("over O0", OptConfig::default(), with(OptLevel::O0, |c| c.enable(OptPass::LiveFrames))),
            ("under O2", with(OptLevel::O2, |c| c.disable(OptPass::LiveFrames)), OptConfig::for_level(OptLevel::O2)),
        ];
        for (what, full, live) in pairs {
            let ((full_prog, full_steps), (live_prog, live_steps)) = (frames(full), frames(live));
            assert_eq!(live_prog, full_prog, "live-frames {what} leaves the program alone");
            for ((kind, full), live) in MachineKind::ALL.iter().zip(full_steps).zip(live_steps) {
                if live >= full {
                    failed.push(format!("live-frames {what} on {kind:?}: {live} steps against {full}"));
                }
            }
        }
        assert!(failed.is_empty(), "{failed:#?}");
    }

    /// What each probe's pass leaves behind: the `Loc`s `reg-share` saves, the `$apply` `known-closures`
    /// removes, and the self calls `tco` turns into jumps, which strand the return path unreachable.
    #[test]
    fn the_toggled_passes_do_what_they_name() {
        let reg_share = "fn f(x) { let a = x + 1; let b = a + 2; b } f(3)";
        let slots = |config: OptConfig| n_slots_of(&lowered(reg_share, config).program);
        assert!(slots(with(OptLevel::O0, |c| c.enable(OptPass::RegShare))) < slots(OptConfig::default()));

        // Under `O2`, `inline` copies `AP`'s `ap` into the root, which then calls the closure itself.
        let applies = |src: &str, config: OptConfig| {
            lowered(src, config).program.labels.iter().any(|(l, _)| l.contains("$apply"))
        };
        assert!(applies(AP, OptConfig::default()));
        assert!(!applies(AP, with(OptLevel::O0, |c| c.enable(OptPass::KnownClosures))));
        assert!(applies(AP_DEEP, with(OptLevel::O2, |c| c.disable(OptPass::KnownClosures))));
        assert!(!applies(AP_DEEP, OptConfig::for_level(OptLevel::O2)));

        let self_calls = |config: OptConfig| self_calls_of_go(&lowered(GO, config).program);
        assert_eq!(self_calls(with(OptLevel::O0, |c| c.enable(OptPass::Tco))), 0);
        assert!(self_calls(OptConfig::default()) > 0);
        assert!(self_calls(with(OptLevel::O2, |c| c.disable(OptPass::Tco))) > 0);
        assert_eq!(self_calls(OptConfig::for_level(OptLevel::O2)), 0);

        // A jump with `dce` off strands the call's return path, unreachable; the machines still run it.
        for config in [with(OptLevel::O0, |c| c.enable(OptPass::Tco)), with(OptLevel::O2, |c| c.disable(OptPass::Dce))]
        {
            for &kind in MachineKind::ALL {
                tm_steps(GO, config, kind);
            }
        }

        // `tco` alone removes nothing: `dce` is off, so the dead `ili` stays.
        let with_dead =
            "fn go(n, a, b) { let dead = 99; if n == 0 { a * 10 + b } else { go(n - 1, b, a) } } go(3, 1, 2)";
        let has_99 = |config: OptConfig| {
            lowered(with_dead, config).program.code.iter().any(|i| matches!(i, Instr::LiInt(_, 99)))
        };
        assert!(has_99(with(OptLevel::O0, |c| c.enable(OptPass::Tco))));
        assert!(!has_99(with(OptLevel::O0, |c| {
            c.enable(OptPass::Tco);
            c.enable(OptPass::Dce);
        })));
    }

    /// Sharing registers can leave a jump to the next instruction, which the last threading drops; what is
    /// dead after it is removed only under `dce`, so without it the dead `li` stays.
    #[test]
    fn the_last_threading_removes_nothing_without_dce() {
        let src = "let dead = 42; let a = 3; let b = if a == 3 { let t = a; t } else { a }; b";
        let has_42 =
            |config: OptConfig| lowered(src, config).program.code.iter().any(|i| matches!(i, Instr::LiInt(_, 42)));
        let shared =
            with(OptLevel::O0, |c| [OptPass::JumpThread, OptPass::RegShare].into_iter().for_each(|p| c.enable(p)));
        assert!(has_42(shared));
        assert!(!has_42(with(OptLevel::O0, |c| {
            *c = shared;
            c.enable(OptPass::Dce);
        })));
    }

    /// `tco` alone leaves a program with no tail call as built, and takes it no more registers.
    #[test]
    fn tco_alone_renames_nothing() {
        let tco = with(OptLevel::O0, |c| c.enable(OptPass::Tco));
        let no_tail_call = "fn a(x) { x + 1 } fn b(y) { a(y) * 2 } b(3)";
        assert_eq!(lowered(no_tail_call, tco).program, lowered(no_tail_call, OptConfig::default()).program);
        for src in [GO, EVEN_ODD] {
            assert!(
                n_slots_of(&lowered(src, tco).program) <= n_slots_of(&lowered(src, OptConfig::default()).program),
                "{src}"
            );
        }
    }

    #[test]
    fn o1_and_o2_have_distinct_step_counts() {
        for src in [GO, AP] {
            let [o0, o1, o2] = [OptLevel::O0, OptLevel::O1, OptLevel::O2].map(|level| rxm_steps(src, level));
            assert!(o2 < o1 && o1 < o0, "`{src}`: O0 {o0}, O1 {o1}, O2 {o2}");
        }
        let go_calls = |level| self_calls_of_go(&lowered(GO, OptConfig::for_level(level)).program);
        assert!(go_calls(OptLevel::O1) > 0);
        assert_eq!(go_calls(OptLevel::O2), 0);
    }
}
