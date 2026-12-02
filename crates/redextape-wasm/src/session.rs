//! The Session, and every decision in this crate.
//!
//! NOTHING HERE IS `#[wasm_bindgen]`, AND THAT IS THE POINT. `lib.rs` is the shell that JavaScript
//! sees; this module is ordinary Rust that `cargo test` compiles natively. `wasm-bindgen-test` runs in
//! a browser while `cargo llvm-cov` instruments the native build, so any logic living in the shell is
//! uncovered by construction and drags the workspace's coverage down with it.

use std::collections::BTreeMap;
use std::rc::Rc;

use redextape_core::core::NodeId;
use redextape_core::lambda::{self, LambdaTerm, LowerError};
use redextape_core::sourcemap::{Prepared, SourceMap};
use redextape_core::tm::machine::Machine;
use redextape_core::tm::rxm::{Program, RxmOutcome};
use redextape_core::tm::{self, EncodingKind, Symbol, Tape, TmRun};
use redextape_core::trace::{self, LambdaCheckpoints, LambdaCursor, RxmCursor, TmCursor};
use redextape_core::viewmodel::{
    LambdaState, LambdaTree, LinkIndex, RxmProgram, RxmState, RxmWindow, TapeRun, TmProgram, TmState, TreeAnswer,
};
use redextape_core::{Diagnostic, Severity, Span, lints, parser, typeck};
use redextape_wire::{
    Decoded, LambdaStatus, ReductionStatus, RunStatus, RxmStatus, TmScratchStatus, TmStatus, ValueRun, decoded_of,
    decoded_or_undecodable, decoded_value, grouped, rxm_fault,
};

/// The deepest term any print through the session may walk — the two big-budget prints
/// (`lambda_state`, `link_index`) and the per-frame `lambdaState(FRAME_BYTES)` path alike.
///
/// **1,000, BELOW A MEASURED STEADY-STATE CEILING THAT LIES SOMEWHERE IN [1400, 1497).** That
/// ceiling is the term depth at which a Web Worker's V8 call stack dies mid-print ONCE THE WORKER
/// HAS ALREADY PRINTED A DEEP TERM BEFORE. A worker's ceiling is not fixed: it drops after the first
/// deep print. 1,497 and 1,400 are the endpoints actually sampled — nothing between them was tested,
/// so no single number inside [1400, 1497) is itself a measured ceiling, only the bracket is. That
/// bracket is what governs an app a user keeps typing into.
///
/// **THE DEGRADATION DOES NOT ERODE BELOW 1,400 WITHIN 60 PRINTS, AND THAT IS WHAT MAKES A CAP A REAL
/// FIX RATHER THAN A SMALLER GUESS.** The data tops out at 60 repeated prints in one worker — not
/// enough to tell "falls once then holds" apart from "asymptotes somewhere above 1,400", and not a
/// worker's lifetime — a user typing for an hour issues far more than 60 prints. A cap set below 1,400
/// is a margin good for at least the 60 prints measured, not one stated to be good for the life of
/// the worker.
///
/// **IT IS NOT `MAX_TERM_DEPTH`.** That constant is 3,000 and bounds the REDUCER against a native
/// 8 MiB stack, and 3,000 sits above every browser ceiling measured — a printer guard at 3,000 would
/// fire at 3,000 frames, which is already past the cliff.
///
/// **IT DOES NOT LIVE BESIDE `LAMBDA_BYTE_BUDGET` in `web/src/protocol.ts`, deliberately.** A byte
/// budget is renderer taste — how much text a pane will hold — and getting it wrong makes a pane
/// ugly. This is a fact about an engine call stack no module can size, and getting it wrong poisons
/// the wasm module. A number a UI author can adjust without a browser measurement is a number that
/// drifts back over the cliff.
///
/// **NO `cfg`.** This crate builds `rlib` as well as `cdylib` so `session.rs` compiles natively for
/// tests, so this is the wasm boundary's policy on whichever target the test runs — and the native
/// tests then exercise the same number the browser does.
pub const MAX_PRINT_DEPTH: u32 = 1_000;

/// Why the TM leg is absent. `TmRun` already distinguishes these and the UI must not flatten them:
/// `TooLarge` means lowering REFUSED and the program never ran a step; `Overflow` means a number the machine
/// stores does not fit the encoding at any width up to the ceiling; `Lower` means it could not be lowered at all.
/// `HitCap` is deliberately NOT here — a run that started and ran out of budget produces a working
/// cursor, which is what `raise_cap` exists for.
///
/// `Overflow` IS AUTO-FIT'S ONLY. A pinned width that a number outgrows keeps its leg, a machine that halts in its
/// overflow guard, because watching a value run out of bits at a width the user chose is what pinning is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TmDecline {
    TooLarge,
    Overflow,
    Lower(String),
}

/// A method reached a leg that is not there, or a tape that is not there.
///
/// A TYPE RATHER THAN A `String`, because the shell has to tell these apart from each other and from
/// any other failure, and matching on message text is how that stops working. `Display` is the only
/// place a message is produced, so there is exactly one wording per case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionError {
    /// A λ-leg method on a session whose λ backend declined. `lambda_status()` says why.
    LambdaAbsent,
    /// A TM-leg method on a session whose TM backend declined. `tm_status()` says why.
    TmAbsent,
    /// An rxm-leg method on a session whose program did not lower to rxm. `rxm_status()` says why.
    RxmAbsent,
    /// `tape_slice` named a tape the machine does not have.
    NoSuchTape { tape: usize, tapes: usize },
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SessionError::LambdaAbsent => write!(f, "this program has no λ leg — see lambdaStatus()"),
            SessionError::TmAbsent => write!(f, "this program has no TM leg — see tmStatus()"),
            SessionError::RxmAbsent => write!(f, "this program has no rxm leg — see rxmStatus()"),
            SessionError::NoSuchTape { tape, tapes } => {
                write!(f, "no tape {tape}: this machine has {tapes}")
            }
        }
    }
}

/// The result of `Session::compile_at`. `diagnostics` is non-empty for a program the front end objected
/// to; `session` is `None` only when nothing could be built at all.
///
/// A SESSION WITH EVERY LEG DECLINED IS STILL A SESSION. Declining is a backend's answer about a
/// program, not a failure to process it, and the UI's job is to say which backend declined and why.
pub struct Compiled {
    pub diagnostics: Vec<Diagnostic>,
    pub session: Option<Session>,
}

/// Static diagnostics — parse and typecheck — with no backend and no session.
///
/// **SEPARATE FROM `compile` BECAUSE OF WHAT `compile` COSTS.** `compile` lowers every backend, runs
/// the TM to a halt (`run_tm_described_program`), which is 344,999 δ-steps on the `map` demo, and runs the
/// rxm program to its end, which for a program that never halts is the whole five-million-step cap. An editor
/// linting on every keystroke cannot go through that path, and this is the one it goes through
/// instead. `Analysis.core` is dropped: a `Core` has no boundary representation and no consumer here.
pub fn analyze(src: &str) -> Vec<Diagnostic> {
    redextape_core::analyze(src).diagnostics
}

pub struct Session {
    /// KEPT RATHER THAN DROPPED, so `evaluate` needs no second front end. A free `evaluate(src)`
    /// would re-run parse, typecheck and desugar — work `compile` has already done — purely to reach
    /// a `Core` this struct could have held.
    pub(crate) core: redextape_core::core::Core,
    /// The program's top-level type, which BOTH decoders need — `decode_lambda_ty(nf, &ty)` and
    /// `decode_tape_ty(&tapes, &ty, enc)`. `compile` computes it for `run_tm_described_program`;
    /// decoding is type-directed, so a session that discarded it could not decode anything.
    pub(crate) ty: redextape_core::ty::Ty,
    pub(crate) lambda: Result<LambdaLeg, LowerError>,
    /// The INITIAL lowered term, kept so `link_index` can print step 0 after the cursor has moved.
    ///
    /// ONE `Rc` BUMP, NOT A COPY. `LambdaTerm` is `Rc`-backed and persistent, so retaining the root
    /// costs a refcount. The alternative is re-lowering inside `link_index`, which would do the whole
    /// lowering again on a path the worker calls immediately after compile — and would risk answering
    /// from a lowering that is not the one the cursor is walking.
    ///
    /// `None` exactly when `lambda` is `Err`: a backend that declined produced no term.
    pub(crate) initial_lambda: Option<LambdaTerm>,
    /// The TM leg: the projected program AND the cursor that walks it, TRAVELLING TOGETHER IN ONE
    /// `Result` RATHER THAN IN TWO FIELDS.
    ///
    /// **THE PAIRING IS WHAT MAKES A CURSOR WITHOUT ITS PROGRAM UNREPRESENTABLE.** `build_tm_leg`
    /// derives both from one machine and hands them back as a pair, so that combination is not a
    /// state this code can REACH — only one a `Result` beside an `Option` could SPELL. Spelling it
    /// is not free: a match on both fields needs an arm for the combination that cannot occur,
    /// which cannot be an `unreachable!()` — a panic under wasm aborts the module — so it would
    /// have to fabricate a user-facing status instead: an error message describing a situation no
    /// program can produce, untriggerable and therefore permanently uncovered.
    ///
    /// A second field would also put TWO SOURCES UNDER ONE FACT: availability read off the `Option`
    /// in one place and off the `Result` in another, two encodings of one boolean that only the
    /// constructor keeps in step. One `Result` collapses both costs: the type states what `compile`
    /// always guarantees.
    ///
    /// The projection is built ONCE and cached — see `build_tm_leg`.
    ///
    /// **THE HEADER JOINS THE PAIR RATHER THAN SITTING BESIDE IT AS A FOURTH `Option` FIELD, FOR THE REASON THE
    /// PARAGRAPHS ABOVE GIVE FOR THE PAIR ITSELF.** A header exists exactly when this `Result` is `Ok` — `compile`
    /// reads it off `run_tm_described_program`, which always produces one on a non-declining arm — so an
    /// `Option<TmHeader>` next to this field could spell "an available leg with no header", a state no program can
    /// reach and every reader would have to handle. It is retained because `tm_text` needs it: `print_tm` without a
    /// header reparses to a machine running from blank tapes at `MIN_FIELD_WIDTH` instead of from this program's input.
    /// Cost is O(tapes x width), not O(states). The `TmStart` joins too, for the same reason: it is what the cursor was
    /// opened from, for `rewind_tm` to open again.
    pub(crate) tm: Result<TmLegParts, TmDecline>,
    pub(crate) map: SourceMap,
    /// How the run `compile` performed ended: see `RunEnd`.
    ///
    /// **WRITTEN ONCE, BY `compile`, AND NEVER UPDATED.** A cap raised afterwards can carry the CURSOR
    /// to a halt, and that halt is not recorded here; `tm_value` reads the cursor as a fallback for
    /// exactly that case. Nothing else may treat this field as "has the run finished" — `tm_status().run`
    /// is the only honest answer to that question.
    pub(crate) run_end: RunEnd,
    /// `Pinned` when `compile_at` was handed its width, `Fit` when it fitted one; never `Header`. Only the words of
    /// `tm_value`'s overflow fault depend on it: a caller who pinned a width gets a wider width or auto to choose
    /// from, while an auto-fit run is not fitted again.
    pub(crate) width_from: FieldFrom,
    /// The encoding the tapes were produced under. NO WIDTH IS KEPT ALONGSIDE IT: `TmRun::Ran`'s own
    /// doc records that both encodings decode structurally, delimiter to delimiter, so any instance
    /// decodes tapes produced at any width. There is therefore no second object that can disagree
    /// with the first.
    pub(crate) kind: EncodingKind,
    /// δ-steps the run `compile` performed took, from `DescribedRun.steps`. `None` when the lowering or
    /// `run_tm_described_program` answered `Err`, which is exactly the program that never ran a step.
    ///
    /// **`Some` HERE DOES NOT MEAN THE LEG IS AVAILABLE.** `Overflow` and `TooLarge` arrive inside an
    /// `Ok`, carrying the real count of the attempt that produced them, and decline the leg (`Overflow`
    /// only under auto-fit: a pinned width keeps it).
    /// `tm_status` is where that is withheld: a declined leg reports `None` however this field reads,
    /// because a length beside `available: false` describes a run the caller has no cursor to reach.
    pub(crate) total_steps: Option<u64>,
    /// The rxm leg, or the lowering's refusal. Absent ONLY when the lowering fails: a program the TM declines
    /// as too large to build or as overflowing every width still lowered, so it still runs here (spec §5.2).
    /// See `RxmLeg` for what travels together inside it.
    pub(crate) rxm: Result<RxmLeg, tm::LowerError>,
}

/// How the run `compile` performed ended, which is all `tm_value` needs of it.
///
/// **ONE FIELD, NOT THE FINAL TAPES BESIDE AN OVERFLOW FLAG.** Two fields for one fact can disagree, and "final
/// tapes from a run that overflowed" is a state no run reaches but two fields could spell.
#[derive(Debug)]
pub(crate) enum RunEnd {
    /// `TmRun::Ran`: the run halted, and these are its final tapes.
    Halted(Vec<Tape>),
    /// A pinned width's run halted in its overflow guard. Its tapes are not kept: they hold fields cut to the width,
    /// which decode without complaint to a wrong value.
    Overflowed,
    /// No final configuration: the run hit a cap, or there is no leg. `tm_value` answers `Unfinished` for the first
    /// rather than `Undecodable`.
    NoHalt,
}

/// The widths `compile_at` builds a machine at, narrowest first: core's own pinnable range, so the width box cannot
/// offer a width the encodings refuse.
pub const FIELD_WIDTHS: std::ops::RangeInclusive<usize> = tm::PINNED_FIELD_WIDTHS;

/// The TM leg of every run `compile` keeps: `Ran`, `HitCap` and a pinned width's `Overflow` build the same
/// cursor and the same projected program, and differ only in how the run ended.
///
/// **HOW THE RUN ENDED IS PAIRED ON AT THE CALL SITE RATHER THAN PASSED THROUGH HERE.** Taking it as a
/// parameter and returning it untouched, purely to shape the return tuple, would add a parameter that
/// cannot affect the result and reads as though it might.
///
/// `caps` IS THE BUDGET THE DESCRIBED RUN ALREADY SPENT, handed on so the cursor starts life with the
/// same one. A cursor budgeted differently from the run whose outcome the session reports would stop
/// somewhere that outcome never mentions.
///
/// `header` BY REFERENCE: both uses (`init`, `.width`) only ever read it, and the call site still owns
/// its `TmHeader` afterward — there is nothing here for taking it by value to buy.
///
/// **`&TmHeader` AND NOT `Option<&TmHeader>`, WHICH IS THE OPPOSITE CALL FROM `TmState::window`'S, AND
/// DELIBERATELY SO.** `TmScratch` also has to build a leg and may have no header (§3.4), so widening this
/// would let both callers share one function. It is not widened, because `source_node: None` was ALREADY
/// reachable on the `Session` path and "blank tapes at `MIN_FIELD_WIDTH`" is not: `compile` reads its
/// header off `run_tm_described_program`, which always produces one, so a `None` here would be a state no
/// `Session` can reach and every `Session` could spell. Widening would put decision 6's invented width and
/// invented tapes one accidental `None` away from a compiled program. The shared part is factored into
/// `tm_leg_at` instead, which knows nothing about headers.
///
/// `map` IS THE SESSION'S OWN, BUILT AT `header.width` — `compile_at`'s doc says why it has to be — and gives
/// the projection each state's instruction and the listing. A scratch has none.
fn build_tm_leg(
    header: &tm::TmHeader,
    machine: Rc<Machine>,
    caps: tm::TmCaps,
    map: Option<&SourceMap>,
) -> (TmProgram, TmCursor<Rc<Machine>>, TmStart) {
    let init = header.init(machine.tapes);
    tm_leg_at(machine, header.width, &init, caps, map)
}

/// Project a machine and open a cursor on it at an explicit `width` and initial configuration, kept beside it as the
/// `TmStart` a rewind opens it from again — the part of building a TM leg that has nothing to do with where those two
/// came from.
///
/// EXTRACTED SO THERE IS ONE PROJECTION SITE, not two. `build_tm_leg` (above) derives `width`/`init`
/// from a `TmHeader`; `tm_scratch` derives them from a header or, absent one, from §3.4's defaults.
/// Both then do the same two things, which would rot if they were written twice.
///
/// **THE CALLER MAKES THE `Rc`**, so that `tm_scratch` can hand the same machine to the `TmValueRun` beside
/// this cursor rather than holding it twice.
fn tm_leg_at(
    machine: Rc<Machine>,
    width: usize,
    init: &[Vec<Symbol>],
    caps: tm::TmCaps,
    map: Option<&SourceMap>,
) -> (TmProgram, TmCursor<Rc<Machine>>, TmStart) {
    // `TmProgram` is projected ONCE, here, and cached — never per step. The `map` demo is 3,203 states
    // over 344,999 steps; re-projecting per `tmState` is the cost the `TmProgram`/`TmState` split
    // exists to avoid.
    let program = TmProgram::of(&machine, width, map);
    let start = TmStart { machine, init: init.to_vec(), caps };
    (program, start.cursor(), start)
}

/// The TM leg's parts: the projection, the cursor, the header and what the cursor was opened from.
pub(crate) type TmLegParts = (TmProgram, TmCursor<Rc<Machine>>, tm::TmHeader, TmStart);

/// What a TM leg's cursor was opened from, kept so that a rewind opens the same cursor again.
pub(crate) struct TmStart {
    machine: Rc<Machine>,
    init: Vec<Vec<Symbol>>,
    caps: tm::TmCaps,
}

impl TmStart {
    /// A fresh cursor at step 0, under the caps the first one was opened with.
    fn cursor(&self) -> TmCursor<Rc<Machine>> {
        TmCursor::new(Rc::clone(&self.machine), &self.init, self.caps)
    }
}

/// The rxm leg: the listing, the cursor a view records, and how `compile`'s own run of the program ended,
/// TRAVELLING TOGETHER in one `Result`, for the reason the `tm` field's doc gives for its pair — a cursor with
/// no listing, or a total with no run behind it, is then a state the type cannot spell.
pub(crate) struct RxmLeg {
    /// Projected once, by `run`, and cloned per `rxm_program` — never printed again.
    program: RxmProgram,
    /// A FRESH cursor, at step 0, over the program `compile`'s run stepped and under the caps it ran with —
    /// `build_tm_leg`'s rule: a cursor budgeted differently from the run whose outcome the session reports
    /// would stop somewhere that outcome never mentions.
    cursor: RxmCursor<Rc<Program>>,
    /// Instructions `compile`'s run completed. `RxmStatus::total_steps` says what it means for a capped run.
    total_steps: u64,
    /// How `compile`'s run ended.
    end: RxmEnd,
    /// The program `cursor` runs and the caps `run` opened it with, kept so that a rewind opens a fresh one under
    /// those caps rather than a raised one's.
    source: Rc<Program>,
    caps: tm::rxm::Caps,
}

/// How the run `compile` performed ended: what `rxm_value` answers from, until a raised cap lets the recording
/// cursor get further than that run did.
///
/// **THE HALT KEEPS THE OUTCOME AND NOTHING ELSE.** `RxmCursor::into_outcome` consumes the cursor, keeping the
/// result word and the heap, which is exactly what `tm::decode_rxm_ty` reads; the rest of the machine is
/// dropped with it rather than held for the session's life.
enum RxmEnd {
    Halted(RxmOutcome),
    /// The instruction that faulted — or the index a fetch past the end tried — and the fault's text.
    Faulted {
        pc: usize,
        why: String,
    },
    /// A cap stopped it, and this is which: `Session::rxm_compile_capped` asks for the step cap, the one a raise
    /// resumes. `RxmLeg::status` reads its cap off the recording cursor instead, which names none until it
    /// reaches the same wall under the same caps.
    Capped(trace::RxmCap),
}

/// The rxm leg's run, its rewind and four of its answers, **ONE IMPLEMENTATION FOR THE PROGRAM'S LEG AND A COPY'S.**
/// `Session` and `RxmScratch` each hold an `RxmLeg` that `run` built, and their `rxm_status`, `step_rxm`,
/// `rxm_state`, `rxm_value` and `rewind_rxm` forward to `status`, `step`, `state`, `value` and `rewind`; the two
/// differ only in what they hand in — the session its `SourceMap` and the program's type, a copy no map and its
/// header's type, if it has one. Their `rxm_program` and `raise_rxm_cap` need no method here: each reads the
/// `program` field or raises the `cursor`'s cap directly, as `Session::rxm_text` prints the cursor's program.
impl RxmLeg {
    /// Run `program` to its end under `caps`, then open the cursor a view records, for a program from a lowering
    /// or from text alike.
    ///
    /// **THE WHOLE RUN HAPPENS HERE, ONCE** (Plan 7 part 5 spec amendment 13): the step total and the value both come
    /// from it, and a program that never halts spends the whole step cap before `compile` or `rxm_scratch` returns.
    fn run(program: Rc<Program>, caps: tm::rxm::Caps) -> RxmLeg {
        let mut run = RxmCursor::new(Rc::clone(&program), caps);
        for _ in run.by_ref() {}
        let total_steps = run.steps_taken();
        let end = match run.status().cloned() {
            Some(trace::RxmStatus::Halted) => RxmEnd::Halted(run.into_outcome()),
            Some(trace::RxmStatus::Faulted(why)) => RxmEnd::Faulted { pc: run.pc(), why },
            Some(trace::RxmStatus::Capped(cap)) => RxmEnd::Capped(cap),
            // `None` cannot be reached: a cursor stops only by latching a status. Not a panic, which aborts a wasm
            // module: the step cap claims no end, and leaves the recording cursor to find one.
            None => RxmEnd::Capped(trace::RxmCap::Steps),
        };
        RxmLeg {
            program: RxmProgram::of(&program),
            cursor: RxmCursor::new(Rc::clone(&program), caps),
            total_steps,
            end,
            source: program,
            caps,
        }
    }

    /// `Session::rxm_status` for a leg that is there.
    fn status(&self) -> RxmStatus {
        let (run, cap) = match self.cursor.status() {
            None => (RunStatus::Running, None),
            Some(trace::RxmStatus::Halted | trace::RxmStatus::Faulted(_)) => (RunStatus::Ended, None),
            Some(trace::RxmStatus::Capped(cap)) => (RunStatus::Capped, Some(*cap)),
        };
        // `Session::tm_status`'s rule: past where `compile`'s capped run stopped, to the halt or fault `value` reads
        // or to a later cap, the run has gone as far as the cursor.
        let total_steps = match &self.end {
            RxmEnd::Capped(_) => self.total_steps.max(self.cursor.steps_taken()),
            RxmEnd::Halted(_) | RxmEnd::Faulted { .. } => self.total_steps,
        };
        RxmStatus { available: true, reason: String::new(), run: Some(run), cap, total_steps: Some(total_steps) }
    }

    /// Back to step 0 under the caps `run` opened the cursor with.
    fn rewind(&mut self) {
        self.cursor = RxmCursor::new(Rc::clone(&self.source), self.caps);
    }

    /// Advance one instruction; `false` once the run has halted, faulted or been capped.
    fn step(&mut self) -> bool {
        self.cursor.next().is_some()
    }

    /// The cursor's machine cut to `window`; `map` resolves `source_node`, and a copy has none. The result's cells
    /// only where `ty` decodes the result to a value `value` prints, the one result a view marks: `ResultCells` says
    /// why.
    fn state(&self, map: Option<&SourceMap>, window: RxmWindow, ty: Option<&redextape_core::ty::Ty>) -> RxmState {
        let state = RxmState::window(&self.cursor, map, window);
        // Only the halt's frame names result cells, so only it pays for `value`'s decode and capped print.
        if state.result.is_none() || (ty.is_some() && matches!(self.value(ty), Decoded::Value { .. })) {
            return state;
        }
        let mut state = RxmState::window(&self.cursor, map, RxmWindow { result: 0, ..window });
        state.result = None;
        state
    }

    /// The run's answer: `rr` decoded by `ty` from the leg's own run, or from the cursor once a raised cap has
    /// carried it further — `Session::rxm_value` says why in that order. With no `ty`, the raw word, marked:
    /// a copy with no `result` header has nothing to decode against.
    fn value(&self, ty: Option<&redextape_core::ty::Ty>) -> Decoded {
        let decode = |outcome: &RxmOutcome| match ty {
            Some(ty) => decoded_or_undecodable(tm::decode_rxm_ty(outcome, ty)),
            None => Decoded::Value { text: format!("{} (no result type)", outcome.result) },
        };
        match &self.end {
            RxmEnd::Halted(outcome) => decode(outcome),
            RxmEnd::Faulted { pc, why } => rxm_fault(*pc, why),
            RxmEnd::Capped(_) => match self.cursor.status() {
                Some(trace::RxmStatus::Halted) => {
                    decode(&RxmOutcome { result: self.cursor.rr(), heap: self.cursor.heap().to_vec() })
                }
                Some(trace::RxmStatus::Faulted(why)) => rxm_fault(self.cursor.pc(), why),
                None | Some(trace::RxmStatus::Capped(_)) => Decoded::Unfinished,
            },
        }
    }
}

/// What `rxm_status().reason` says for each way `tm::lower_program` refuses a program. One arm per variant,
/// so a third refusal is a compile error here rather than a blank reason. `TooDeep`'s is the error's own
/// sentence, which names the rxm lowering and its limit, so the page and the command line give the same one.
fn rxm_decline_reason(e: &tm::LowerError) -> String {
    match e {
        tm::LowerError::Unsupported { what, .. } => format!("the rxm backend does not support {what}"),
        tm::LowerError::TooDeep { .. } => e.to_string(),
    }
}

/// What the CLIF package builds its leg from: the program the rxm cursor runs, the program's type, which its end
/// value is decoded by, and the caps `compile` ran the program under. Borrowed, because it exists only to be
/// serialised on its way to the other wasm module, and `redextape-clif` reads these three fields back by name.
#[derive(serde::Serialize)]
pub struct ClifInputRef<'a> {
    pub program: &'a Program,
    pub ty: &'a redextape_core::ty::Ty,
    pub caps: tm::rxm::Caps,
}

/// How many β-steps apart the λ leg's checkpoints sit: a tree for any past step is rebuilt by replaying
/// at most this many minus one. Spec §4.2: a whole `fact(4)` run re-reduces in about 13 ms natively,
/// so 255 steps of it cost well under a millisecond.
pub const LAMBDA_CHECKPOINT_EVERY: u64 = 256;

/// A λ cursor and the checkpoints that let a past step be rebuilt, TRAVELLING TOGETHER, for the reason
/// the `tm` field's doc gives for pairing a cursor with its program: a cursor that moved without its
/// checkpoints seeing it would rebuild past steps from a history it never had. `step` is the one method
/// that advances the cursor, and it shows every step to the checkpoints; `run_lambda_cursor` advances
/// through it.
///
/// **THE TYPE DOES NOT ENFORCE THAT ALONE.** `cursor` is `pub(crate)` so the session can read it and
/// raise its cap, which moves nothing, and a `next()` called on it directly would advance it unseen.
/// Nothing in the crate makes that call; the pairing holds because every advance goes through `step`.
pub(crate) struct LambdaLeg {
    pub(crate) cursor: LambdaCursor,
    marks: LambdaCheckpoints,
}

/// A tree for the step a caller asked for, and the step it actually is.
///
/// **`step` IS AN ANSWER, NOT AN ECHO.** A request past the live cursor is clamped to where the run
/// has reached, and one after step 0 and before the checkpoints' `floor()` up to it, and the reply says
/// so, so a view never draws one step's tree under another's number.
#[derive(Debug)]
pub struct TreeAt {
    pub step: u64,
    pub answer: TreeAnswer,
}

impl LambdaLeg {
    pub(crate) fn new(term: &LambdaTerm, cap: u64) -> LambdaLeg {
        let cursor = LambdaCursor::new(term, cap);
        let marks = LambdaCheckpoints::new(&cursor, LAMBDA_CHECKPOINT_EVERY);
        LambdaLeg { cursor, marks }
    }

    /// Back to the first step this leg holds, under the cap it began with, with the later checkpoints dropped.
    pub(crate) fn rewind(&mut self) {
        // `None` is unreachable, since `new` saves a first checkpoint, and would leave the cursor where it is.
        if let Some(c) = self.marks.rewind() {
            self.cursor = c;
        }
    }

    /// Forget the checkpoints no tree from `step` on needs.
    pub(crate) fn forget_before(&mut self, step: u64) {
        self.marks.forget_before(step);
    }

    /// Advance one β-step; `false` once the run has ended.
    pub(crate) fn step(&mut self) -> bool {
        let stepped = self.cursor.next().is_some();
        if stepped {
            self.marks.observe(&self.cursor);
        }
        stepped
    }

    /// The tree at `step`, clamped to the live cursor, and a step after 0 clamped up to the checkpoints'
    /// floor, so no answer replays from step 0 past what `forget_before` dropped, which on a long run
    /// would hold the worker. `links` is consulted only at step 0, where `node_to_lambda`'s paths are
    /// coordinates into the term being built (spec §4.3).
    pub(crate) fn tree(&self, step: u64, node_budget: usize, links: &BTreeMap<NodeId, lambda::Path>) -> TreeAt {
        let live = self.cursor.steps_taken();
        let wanted = if step == 0 { 0 } else { step.max(self.marks.floor()).min(live) };
        // `at` rebuilds any step up to `live`, so its `None` is unreachable here; the live cursor is
        // the honest fallback, because `TreeAt` reports the step it answers rather than the one asked.
        let cursor = if wanted == live { None } else { self.marks.at(wanted) };
        let c = cursor.as_ref().unwrap_or(&self.cursor);
        let empty = BTreeMap::new();
        let links = if c.steps_taken() == 0 { links } else { &empty };
        TreeAt { step: c.steps_taken(), answer: LambdaTree::build(c.term(), c.last_redex(), links, node_budget) }
    }
}

/// Where a λ cursor's run stands, as the four-state `RunStatus` a renderer switches on.
///
/// **THE ONE PLACE THIS MAPPING LIVES**, because §3.3 puts the whole λ leg on `LambdaScratch`
/// unchanged and a transplant that copies the mapping is a second chance to get it wrong. The wrong
/// way is specific and known: folding `DepthRefused` back into `Capped`, which puts a "continue"
/// affordance on the one run that provably cannot continue — see `RunStatus`'s own doc and
/// `LambdaCursor::raise_cap`'s refusal to clear the depth latch.
///
/// `depth_capped` is what separates the two: the cursor latches `HitCap` for both producers, and only
/// the step cap can be raised out of.
fn lambda_run_status(c: &LambdaCursor) -> RunStatus {
    match c.status() {
        None => RunStatus::Running,
        Some(lambda::Status::Normalized) => RunStatus::Ended,
        Some(lambda::Status::HitCap) if c.depth_capped() => RunStatus::DepthRefused,
        Some(lambda::Status::HitCap) => RunStatus::Capped,
    }
}

/// No `DepthRefused` arm: a machine has no term to recurse over. Under a product cap every `HitCap` is the step or
/// live-cell budget running out, and `raise_tm_cap` raises both; `TmCursor::new`'s tape-count refusal, which no raise
/// clears, needs a cap of fewer cells than the machine has tapes, and no product cap is that small.
fn tm_run_status(status: Option<tm::TmStatus>) -> RunStatus {
    match status {
        None => RunStatus::Running,
        Some(tm::TmStatus::Halted) => RunStatus::Ended,
        Some(tm::TmStatus::HitCap) => RunStatus::Capped,
    }
}

/// Where the width of a machine that halted in its overflow guard came from, which `overflowed_at` names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldFrom {
    /// The session's leg under auto-fit: chosen from `compile`'s run, which a raised cap carried further.
    Fit,
    /// The session's leg at a width its caller pinned.
    Pinned,
    /// A copy or a `.tm` buffer: its header records it.
    Header,
}

/// The answer for a machine that halted in its overflow guard at `width`: a fault, never the value its cut fields
/// decode to. Nothing is fitted or run again, so below the widest width the words point at a wider one, and at it
/// they name the encoding's limit. A pinned width's pointer is the width select's other choices, to try rather than
/// promised: some programs fit no width. The session's leg and every copy word an overflow here, so they agree.
fn overflowed_at(width: usize, from: FieldFrom) -> Decoded {
    let what = tm::OVERFLOWING_NUMBER;
    let field = match from {
        FieldFrom::Fit => format!("the {width}-cell tape field this run was fitted to"),
        FieldFrom::Pinned => format!("the {width}-cell tape field chosen for this run"),
        FieldFrom::Header => format!("the {width}-cell tape field its header records"),
    };
    let message = if width >= tm::MAX_FIELD_WIDTH {
        format!("{what} outgrew {field}, the widest there is; this is the encoding's limit")
    } else if from == FieldFrom::Pinned {
        format!("{what} outgrew {field}; try a wider width, or auto")
    } else {
        format!("{what} outgrew {field}; it needs a field wider than {width} cells")
    };
    Decoded::Fault { message }
}

/// Advance `leg` up to `budget` β-steps, then report where the run stands. The shared body of
/// `Session::run_lambda` and `LambdaScratch::run_lambda`; the two differ only in how they reach a
/// leg, and `Session::run_lambda`'s doc carries the argument for why this is chunked at all.
///
/// **A SPENT `budget` LEAVES THE RUN `Running`, AND THAT FALLS OUT OF THE LOOP RATHER THAN BEING
/// ASSERTED.** Nothing here writes a status: the answer comes from `lambda_run_status` reading the
/// cursor afterwards, and a cursor whose own cap is untouched reports `Running` however many chunks
/// have been spent against it. Folding the two together is the defect `RunStatus` was introduced to
/// prevent one layer in.
fn run_lambda_cursor(leg: &mut LambdaLeg, budget: u64) -> RunStatus {
    for _ in 0..budget {
        if !leg.step() {
            break;
        }
    }
    lambda_run_status(&leg.cursor)
}

impl Session {
    /// Parse, typecheck, and build whichever legs the backends accept, the TM at a fitted or a pinned `width`.
    ///
    /// **THE MACHINE RUNS FIRST, AND THE MAP IS BUILT AT THE WIDTH IT RAN AT.** The map keys the TM half on
    /// state NAMES, and names depend on the field width: the sample, `let x = 40; x + 2`, fits at 64 under
    /// unary, and 47 of its 123 states have names no width-4 machine has. Built at `MIN_FIELD_WIDTH` before the
    /// run, the map would leave `tm_owner` resolving only 74 of the 121 states the run bills to an instruction.
    /// `every_billed_state_resolves_at_the_width_the_run_fitted` below holds all of them. One `Prepared` holds
    /// the desugar and the lowering, so the run reads the lowering before the width is known and the map is
    /// built from the same `Prepared` after it.
    ///
    /// **THE RXM PROGRAM RUNS TO ITS END TOO**, and it is the map's own lowering, the program the TM ran, so the
    /// map's `rxm_owner` indexes the instructions the rxm cursor steps. See `RxmLeg::run` for what the run costs a
    /// program that never halts.
    pub fn compile_at(src: &str, kind: EncodingKind, width: Option<usize>) -> Compiled {
        Session::compile_with_caps(src, kind, width, tm::TM_DEFAULT_CAPS, tm::rxm::DEFAULT_CAPS)
    }

    /// `compile_at` under auto-fit, the case almost every test here is about.
    #[cfg(test)]
    pub fn compile(src: &str, kind: EncodingKind) -> Compiled {
        Session::compile_at(src, kind, None)
    }

    /// The TM run's and the rxm run's caps with each step cap at `steps` and every other cap at its default.
    pub fn step_caps(steps: u64) -> (tm::TmCaps, tm::rxm::Caps) {
        (tm::TmCaps { steps, ..tm::TM_DEFAULT_CAPS }, tm::rxm::Caps { steps, ..tm::rxm::DEFAULT_CAPS })
    }

    /// `compile_at` with the TM run's and the rxm run's budgets as parameters rather than constants.
    ///
    /// EVERY PRODUCT CALLER PASSES `TM_DEFAULT_CAPS` AND `tm::rxm::DEFAULT_CAPS`; the one export that passes others,
    /// `compileWithCaps`, is for tests. They are parameters because `TM_DEFAULT_CAPS` is 5,000,000
    /// δ-steps, so the `HitCap` arm below is otherwise only reachable by simulating five million steps and
    /// then five million more through the cursor to reach the same wall. A test that cannot afford that is
    /// a test that never runs, and the arm it cannot reach is the one where `run_end` is `NoHalt` and
    /// every question about a continued run is decided. With a budget of ten the same arm is reached in
    /// milliseconds, by the same code, from the same source program.
    ///
    /// **THE RXM BUDGET IS THE SAME HOOK FOR THE SAME REASON, FOUR TIMES OVER.** Each of the rxm cursor's
    /// caps — steps, stack, heap and saved-frame memory — ends the run its own way, and at `DEFAULT_CAPS`
    /// reaching the stack cap takes 100,000 frames and the heap and memory caps millions of cells and words.
    /// A small budget reaches each in a few instructions of an ordinary program.
    pub fn compile_with_caps(
        src: &str,
        kind: EncodingKind,
        width: Option<usize>,
        caps: tm::TmCaps,
        rxm_caps: tm::rxm::Caps,
    ) -> Compiled {
        let (program, mut diagnostics) = parser::parse(src);
        let Some(program) = program else {
            return Compiled { diagnostics, session: None };
        };
        diagnostics.extend(typeck::typecheck(&program));
        if diagnostics.iter().any(|d| d.severity == Severity::Error) {
            return Compiled { diagnostics, session: None };
        }
        // MIRRORS `analyze`'s OWN GATE, so the two paths cannot disagree about which programs get
        // linted: a program with no error-severity diagnostic — parse succeeded and `typecheck` above
        // added none — runs lints exactly once, here, before any of the fallible steps below get a
        // chance to add more diagnostics of their own. A warning is not a blocker: `session` is still
        // built past this point, unlike the early return above.
        diagnostics.extend(lints::check(&program));
        // A program that typechecked cannot fail this, but the error is mapped into diagnostics rather
        // than unwrapped: `typecheck` and `result_type` run inference twice over the same AST, and a
        // divergence between them must surface as a diagnostic, not as an abort inside a wasm module.
        let ty = match typeck::result_type(&program) {
            Ok(ty) => ty,
            Err(ds) => {
                diagnostics.extend(ds);
                return Compiled { diagnostics, session: None };
            }
        };

        // A lowering that failed answers as `run_tm_described` does for the same `Core`, so the decline below
        // reads one `Err` whichever step refused.
        let prepared = Prepared::new(&program);
        let described = match (prepared.lowered(), width) {
            (Ok(l), None) => tm::run_tm_described_program(&l.program, kind, ty.clone(), caps),
            (Ok(l), Some(w)) => tm::run_tm_described_program_at(&l.program, kind, ty.clone(), caps, w),
            (Err(e), _) => Err(TmRun::LowerError(e.clone())),
        };

        // `described` ERRS ONLY FOR A PROGRAM THAT NEVER RAN. The lowering's `Err` is `LowerError`, and
        // `run_tm_described_program` has TWO fallible calls: `sized` (the three pre-checked layout refusals,
        // `Err(TooLarge)`) and `attempt`'s `Option` (the fourth — the state ceiling, only knowable once that
        // width's gadgets are built — folded into `Err(TooLarge)` the same way); the pinned twin adds a width out
        // of range, also `TooLarge`. `Overflow` is NOT an `Err` — overflowing at the last width tried returns `Ok`
        // with a machine attached — so the decline for it is read off `d.run`: two matches, not one.
        // Read off the `Ok` BEFORE the match consumes it, so every run that STARTED reports its own
        // count — including `Overflow` and `TooLarge` arriving inside an `Ok`, which may decline the leg
        // and still ran. See the field's doc for where a declined leg's length is withheld.
        let total_steps = described.as_ref().ok().map(|d| d.steps);
        let kept = match described {
            Err(TmRun::TooLarge) => Err(TmDecline::TooLarge),
            Err(TmRun::LowerError(e)) => Err(TmDecline::Lower(format!("{e:?}"))),
            // `described`'s `Err` is only ever `LowerError` or `TooLarge` — both matched above — so this
            // arm is unreachable today. That rests on two facts: `sized` produces no `Err` but `TooLarge`,
            // AND `attempt`'s `None` (the state-ceiling refusal) is folded into `TooLarge` rather than
            // surfacing as a distinct variant. It is a mapping rather than an `unreachable!()` because that
            // macro is a panic, and a panic under wasm aborts the module; a future `Err` variant becomes a
            // legible decline instead.
            Err(other) => Err(TmDecline::Lower(format!("{other:?}"))),
            Ok(d) => match d.run {
                // A pinned width's overflow is the run that was asked for, so it is kept, to be stepped to its
                // halt in the guard. Under auto-fit it means no width up to the ceiling fits, which is a decline.
                TmRun::Overflow if width.is_some() => Ok((d.header, d.machine, RunEnd::Overflowed)),
                TmRun::Overflow => Err(TmDecline::Overflow),
                TmRun::TooLarge => Err(TmDecline::TooLarge),
                TmRun::LowerError(e) => Err(TmDecline::Lower(format!("{e:?}"))),
                // `Ran` and `HitCap` BOTH yield a working cursor, and that is the point of the split:
                // a run that spent its budget is resumable through `raise_tm_cap`, so flattening it
                // into a decline would throw away a session the user can still drive.
                TmRun::Ran { tapes } => Ok((d.header, d.machine, RunEnd::Halted(tapes))),
                TmRun::HitCap => Ok((d.header, d.machine, RunEnd::NoHalt)),
            },
        };

        // A kept run ran at a width, and that is the width the map must be built at. A declined one leaves no
        // machine for the map to describe, so the search's narrowest width, the cheapest it lowers, is as good
        // as any: an `Overflow` decline fitted 64 for a machine nothing will show.
        let map_width = kept.as_ref().map_or(tm::MIN_FIELD_WIDTH, |(header, _, _)| header.width);
        let map = SourceMap::build_prepared(&prepared, &*kind.at(map_width));
        let (core, lowered) = prepared.into_parts();
        let rxm = lowered.map(|l| RxmLeg::run(Rc::new(l.program), rxm_caps));

        let (lambda, initial_lambda) = match lambda::lower(&core) {
            Ok(t) => (Ok(LambdaLeg::new(&t, lambda::MAX_REDUCTION_STEPS)), Some(t)),
            Err(e) => (Err(e), None),
        };

        // The LEG stays paired; only how the run ended is split off, because it is genuinely a separate
        // fact — every kept run builds the same leg.
        let (tm, run_end) = match kept {
            Ok((header, machine, end)) => {
                let (p, c, start) = build_tm_leg(&header, Rc::new(machine), caps, Some(&map));
                (Ok((p, c, header, start)), end)
            }
            Err(d) => (Err(d), RunEnd::NoHalt),
        };

        Compiled {
            diagnostics,
            session: Some(Session {
                core,
                ty,
                lambda,
                initial_lambda,
                tm,
                map,
                run_end,
                width_from: if width.is_some() { FieldFrom::Pinned } else { FieldFrom::Fit },
                kind,
                total_steps,
                rxm,
            }),
        }
    }

    // --- the λ leg ----------------------------------------------------------------------------

    pub fn lambda_status(&self) -> LambdaStatus {
        match &self.lambda {
            Ok(leg) => LambdaStatus {
                available: true,
                reason: String::new(),
                node: None,
                run: Some(lambda_run_status(&leg.cursor)),
            },
            Err(e) => {
                let (LowerError::StatefulClosure { node }
                | LowerError::Unsupported { node, .. }
                | LowerError::TooDeep { node }) = e;
                LambdaStatus { available: false, reason: e.to_string(), node: Some(*node), run: None }
            }
        }
    }

    /// Advance one β-step. `false` once the run has ended — normalized, capped, or depth-refused — and
    /// it keeps answering `false` rather than restarting.
    ///
    /// **`false` DOES NOT SAY WHICH; `lambda_status().run` DOES.** Deciding whether to offer a
    /// "continue" affordance means telling `Capped` from the other two, and this return value cannot.
    pub fn step_lambda(&mut self) -> Result<bool, SessionError> {
        let leg = self.lambda.as_mut().map_err(|_| SessionError::LambdaAbsent)?;
        Ok(leg.step())
    }

    /// Advance up to `budget` β-steps, then report how the run stands.
    ///
    /// **CHUNKED RATHER THAN RUN-TO-CAP, AND THAT IS A UI REQUIREMENT.** `MAX_REDUCTION_STEPS` is
    /// 5,000,000; a single call that spends all of it blocks the browser's main thread with no
    /// progress and no way to cancel. A caller loops on `Running` and yields between chunks, which
    /// costs ~100 crossings at a 50,000-step chunk instead of five million.
    ///
    /// **A SPENT `budget` IS NOT A SPENT CAP.** Exhausting `budget` leaves the run `Running`; only
    /// the cursor's own cap yields `Capped`. This is the same distinction `RunStatus` was introduced
    /// for one layer in — folding them together would offer "continue" on a run that has merely
    /// paused, and hide it from the one run that can actually take it.
    ///
    /// Returns `RunStatus` rather than `bool` for the reason `step_lambda`'s doc records: `false`
    /// answers every end condition identically, and a renderer cannot act on that. **IT DOES NOT
    /// RE-READ `lambda_status()` FOR ITS ANSWER.** `run_lambda_cursor` answers a bare `RunStatus` off
    /// the cursor it was handed, so there is no `Option` to unwrap and no unreachable arm to justify.
    pub fn run_lambda(&mut self, budget: u64) -> Result<RunStatus, SessionError> {
        let leg = self.lambda.as_mut().map_err(|_| SessionError::LambdaAbsent)?;
        Ok(run_lambda_cursor(leg, budget))
    }

    /// `LambdaState::render(cursor, byte_budget, depth_cap)` and nothing else: the
    /// `redex`/`redex_span`/`owner` fields of the returned `LambdaState` are all read off the cursor inside
    /// `render`, so nothing has to come back in here.
    pub fn lambda_state(&self, byte_budget: usize) -> Result<LambdaState, SessionError> {
        let leg = self.lambda.as_ref().map_err(|_| SessionError::LambdaAbsent)?;
        Ok(LambdaState::render(&leg.cursor, byte_budget, MAX_PRINT_DEPTH))
    }

    /// The term at `step` as a `LambdaTree`, or the term's size when it exceeds `node_budget` (spec
    /// §4). At step 0 it carries `node_to_lambda`'s links, so every construct the map places is
    /// reachable; at a later step, the owner tags.
    pub fn lambda_tree(&self, step: u64, node_budget: usize) -> Result<TreeAt, SessionError> {
        let leg = self.lambda.as_ref().map_err(|_| SessionError::LambdaAbsent)?;
        Ok(leg.tree(step, node_budget, &self.map.node_to_lambda))
    }

    /// Extend a capped run's budget. Additive and saturating; clears `HitCap` only when the STEP CAP
    /// produced it, never the depth guard — extending a budget cannot make a term shallower.
    pub fn raise_lambda_cap(&mut self, extra: u64) -> Result<(), SessionError> {
        let leg = self.lambda.as_mut().map_err(|_| SessionError::LambdaAbsent)?;
        leg.cursor.raise_cap(extra);
        Ok(())
    }

    /// Back to step 0 under compile's cap.
    pub fn rewind_lambda(&mut self) -> Result<(), SessionError> {
        self.lambda.as_mut().map_err(|_| SessionError::LambdaAbsent)?.rewind();
        Ok(())
    }

    /// Drop the λ checkpoints no tree from `step` on needs, as `LambdaCheckpoints::forget_before` does; a
    /// tree asked for before them is answered at the oldest kept after step 0.
    pub fn forget_lambda_before(&mut self, step: u64) -> Result<(), SessionError> {
        self.lambda.as_mut().map_err(|_| SessionError::LambdaAbsent)?.forget_before(step);
        Ok(())
    }

    /// The λ leg's answer, decoded against the program's type.
    ///
    /// `Unfinished` UNTIL THE RUN ENDS, and that is a check on `RunStatus` rather than on the shape
    /// of the term. A term mid-reduction can happen to *look* like a Church numeral — a partially
    /// reduced `40 + 2` passes through terms that decode — so decoding whatever the cursor currently
    /// holds would report an answer that is not the program's.
    ///
    /// `Undecodable` IS A REAL OUTCOME, not a failure: a normal form of a type the decoder has no
    /// encoding for is a fact about this pair of program and backend, and the UI should say so
    /// rather than show an empty field.
    ///
    /// `TooLargeToPrint` IS A THIRD OUTCOME, DISTINCT FROM BOTH: `decode_lambda_ty` answered
    /// `Some(v)` — the decode succeeded — and only `decoded_value`'s capped print refused, because
    /// `v`'s logical size exceeds `MAX_PRINT_NODES`. See `Decoded`'s own doc.
    pub fn lambda_value(&self) -> Result<Decoded, SessionError> {
        let leg = self.lambda.as_ref().map_err(|_| SessionError::LambdaAbsent)?;
        if self.lambda_status().run != Some(RunStatus::Ended) {
            return Ok(Decoded::Unfinished);
        }
        Ok(decoded_or_undecodable(lambda::decode_lambda_ty(leg.cursor.term(), &self.ty)))
    }

    /// Rebuild the λ cursor with a small cap, so a test has something to raise from. TEST-ONLY: there
    /// is no product reason to lower a budget, and `LambdaCursor` has no API for it — this restarts
    /// the run from the term the cursor currently holds, which is fine for a fresh session and would
    /// silently discard progress on any other.
    #[cfg(test)]
    fn cap_lambda_at(&mut self, cap: u64) {
        if let Ok(leg) = &mut self.lambda {
            let fresh = LambdaLeg::new(leg.cursor.term(), cap);
            *leg = fresh;
        }
    }

    // --- the TM leg ---------------------------------------------------------------------------

    pub fn tm_status(&self) -> TmStatus {
        match &self.tm {
            Ok((p, c, _, _)) => TmStatus {
                available: true,
                reason: String::new(),
                width: Some(p.width),
                run: Some(tm_run_status(c.status())),
                // When `compile`'s run stopped at a cap, a raised one can carry the cursor past it, to the halt
                // `tm_value` reads or to a later cap, and the run has then gone as far as the cursor: its count is the
                // length beside that answer, or the "stopped after" count beside `Unfinished`.
                total_steps: match &self.run_end {
                    RunEnd::NoHalt => self.total_steps.map(|compiled| compiled.max(c.steps_taken())),
                    RunEnd::Halted(_) | RunEnd::Overflowed => self.total_steps,
                },
            },
            Err(d) => {
                let reason = match d {
                    TmDecline::TooLarge => "the machine this program needs is too large to build".to_string(),
                    TmDecline::Overflow => {
                        format!("{} does not fit the encoding at any width up to the ceiling", tm::OVERFLOWING_NUMBER)
                    }
                    TmDecline::Lower(what) => format!("the program could not be lowered: {what}"),
                };
                // `total_steps` is `None` here even when the field is `Some` — an `Overflow` decline
                // arrives with a real δ-count for the attempt that overflowed, and there is no cursor
                // for a caller to relate it to.
                TmStatus { available: false, reason, width: None, run: None, total_steps: None }
            }
        }
    }

    /// Whether `compile`'s run of the TM leg stopped at a step or cells cap, `total_steps` where it stopped, rather
    /// than at a final configuration. The step line writes that total `of T+`, since it is not the run's length;
    /// `tm_status().run` cannot say so, as it reads the cursor, which starts at step 0.
    ///
    /// **THE LEG IS READ BEFORE `run_end`**, which is `NoHalt` for a declined leg too.
    pub fn tm_compile_capped(&self) -> Result<bool, SessionError> {
        self.tm.as_ref().map_err(|_| SessionError::TmAbsent)?;
        Ok(matches!(self.run_end, RunEnd::NoHalt))
    }

    /// The cached projection, cloned — never a re-walk. The `map` demo is 3,203 states over 344,999
    /// steps, and re-projecting per step is the cost the `TmProgram`/`TmState` split exists to avoid.
    ///
    /// AVAILABILITY IS READ OFF `tm`, the same place `tm_status` reads it, so the two cannot disagree
    /// about whether this leg is there.
    pub fn tm_program(&self) -> Result<TmProgram, SessionError> {
        let (p, _, _, _) = self.tm.as_ref().map_err(|_| SessionError::TmAbsent)?;
        Ok(p.clone())
    }

    /// This session's machine as `.tm` text, or `None` for a declined leg or a result type a header
    /// cannot name.
    ///
    /// **UNCONDITIONAL ON SIZE.** Asked, it prints, however many rules the machine has — `list60` is
    /// 94,182 of them (127,881 is the δ-table's ROW count, states plus rules) and about 7.8 MB of text.
    /// A size decision belongs to the caller, which needs the rule count to WORD a refusal as well as to
    /// make it, so a threshold here would be a second home for one number.
    ///
    /// **`None` FOR A FUNCTION-VALUED PROGRAM TOO, NOT ONLY FOR A DECLINED LEG.** `header.result` is
    /// `ty::ground(self.ty)` (`describe_at`'s own doc), and grounding a `Fun` leaves it a `Fun` — a type
    /// `ty::is_decodable` refuses, and a `result` line naming it is one `parse_tm_full` refuses to read
    /// back. Checked here rather than at `compile`, which still builds this leg for a function-valued
    /// program exactly as it does for any other: the TM VIEW is not affected, only the text a fork or
    /// `emit --lang tm` would write, which `redextape emit`'s own up-front refusal makes for the
    /// identical reason.
    ///
    /// `print_tm_with` AND NOT `print_tm`: without the header the text reparses to a machine running
    /// from blank tapes at `MIN_FIELD_WIDTH`, which is decision 6's state and is not this machine.
    pub fn tm_text(&self) -> Option<String> {
        let (_, cursor, header, _) = self.tm.as_ref().ok()?;
        // `header.result` IS ALREADY GROUND (this method's own doc: `ty::ground(self.ty)`), so
        // `is_decodable_ground` asks the round-trip question directly rather than `is_decodable`
        // grounding it a second time — `RxmHeader::for_type`'s own idiom for the identical reason.
        if !redextape_core::ty::is_decodable_ground(&header.result) {
            return None;
        }
        Some(tm::print_tm_with(cursor.machine(), header))
    }

    /// Whether this session's result type has a decoding a `.tm` header's `result` line can name —
    /// `false` only for a function-valued program.
    ///
    /// **ASKED OF `self.ty`, NOT THE TM LEG'S OWN HEADER**, so it reads the same whether or not that leg
    /// even built — a session with no TM leg still has a type, and the answer does not depend on which
    /// legs happened to lower. `tmText` folds this same question in for its own reason (it is one of the
    /// facts behind its `None`, beside a declined leg); this exists separately because a caller that
    /// withholds the call for the machine's size — a fact this crate cannot see — needs this to tell the
    /// two refusals apart and word its disabled reason correctly (the umbrella's §4 rule: disabled with
    /// the reason that is actually true).
    #[must_use]
    pub fn tm_result_decodable(&self) -> bool {
        redextape_core::ty::is_decodable(&self.ty)
    }

    /// Advance one δ-step. `false` once the run has halted or hit a cap — `tm_status().run` says
    /// which, and is the only thing that can.
    pub fn step_tm(&mut self) -> Result<bool, SessionError> {
        let (_, c, _, _) = self.tm.as_mut().map_err(|_| SessionError::TmAbsent)?;
        Ok(c.next().is_some())
    }

    /// The cursor's machine with `radius` cells of tape round each head, and once it stands in an accept state,
    /// the HEAP cells the result reaches (`TmState::result`), where the cursor's tapes decode by `self.ty` to a value
    /// that prints, as `tm_value` decodes and prints the answer once the cursor reports the halt: the one result a
    /// view marks, as `ResultCells` says.
    pub fn tm_state(&self, radius: usize) -> Result<TmState, SessionError> {
        let (_, c, _, _) = self.tm.as_ref().map_err(|_| SessionError::TmAbsent)?;
        let mut state = TmState::window(c, Some(&self.map), radius);
        // The accept state rather than `TmStatus::Halted`: the cursor reports the halt only from the step call after
        // the one that reached that state, a call that takes no step, so a recorder taking one frame per step taken
        // records the accept state's frame last and none with the status set. The overflow guard is not an accept
        // state, so a run halted there, whose fields are cut to its width, names no cells.
        if c.machine().states.get(c.state() as usize).is_some_and(|s| s.accept) {
            let enc = self.kind.at(tm::MIN_FIELD_WIDTH);
            let runs = tm::result_heap_runs(c.tapes(), &self.ty, &*enc);
            // `tm_value`'s decode of the cursor's own tapes, not `tm_value`, which answers `Unfinished` on this frame
            // for a run `compile`'s cap stopped: it reads the cursor only once the cursor reports the halt.
            let marked = || {
                matches!(decoded_or_undecodable(tm::decode_tape_ty(c.tapes(), &self.ty, &*enc)), Decoded::Value { .. })
            };
            if !runs.is_empty() && marked() {
                state.result = Some(runs.into_iter().map(|(from, to)| TapeRun { from, to }).collect());
            }
        }
        Ok(state)
    }

    /// Cells `from..to` of tape `tape`, in the same materialized coordinates `tm_state` reports its
    /// `heads` and `window_start` in — so a scrolling renderer can relate the two.
    ///
    /// `get`, NEVER `[]`: an absent tape answers `Err` rather than indexing out of bounds. `from`/`to`
    /// need no such guard because `Tape::slice` clamps both.
    pub fn tape_slice(&self, tape: usize, from: usize, to: usize) -> Result<Vec<Symbol>, SessionError> {
        let (_, c, _, _) = self.tm.as_ref().map_err(|_| SessionError::TmAbsent)?;
        let tapes = c.tapes();
        let t = tapes.get(tape).ok_or(SessionError::NoSuchTape { tape, tapes: tapes.len() })?;
        Ok(t.slice(from, to))
    }

    /// Extend a capped run's budget. Additive and saturating, like the λ leg's.
    pub fn raise_tm_cap(&mut self, extra_steps: u64, extra_cells: u64) -> Result<(), SessionError> {
        let (_, c, _, _) = self.tm.as_mut().map_err(|_| SessionError::TmAbsent)?;
        c.raise_cap(extra_steps, extra_cells);
        Ok(())
    }

    /// Back to step 0 under compile's caps.
    pub fn rewind_tm(&mut self) -> Result<(), SessionError> {
        let (_, c, _, start) = self.tm.as_mut().map_err(|_| SessionError::TmAbsent)?;
        *c = start.cursor();
        Ok(())
    }

    /// The TM leg's answer, decoded from the run `compile` already performed.
    ///
    /// **NO SECOND RUN.** `compile_at` simulates the machine to a halt, and driving the cursor for the same answer
    /// would simulate the run twice. The cursor exists for WATCHING a run.
    ///
    /// **THE CURSOR IS THE FALLBACK, AND ONLY THE FALLBACK.** A `HitCap` compile records `RunEnd::NoHalt`, and
    /// `raise_tm_cap` then lets a caller drive the cursor to a halt; read alone, `run_end` would answer `Unfinished`
    /// forever beside a `tm_status().run` of `Ended`. The fallback decodes tapes the cursor already holds, so there
    /// is still no second run, and `Unfinished` means no final configuration at all.
    ///
    /// **A CURSOR HALTED IN THE OVERFLOW GUARD ANSWERS A `Fault`, NEVER A VALUE**: a capped attempt can stop before
    /// the number that outgrows its width is written, and the guard's tapes hold fields cut to that width. The fault
    /// names the width (`overflowed_at`); `tm_status().run` reads `Ended` beside it, since the machine did halt.
    ///
    /// `TooLargeToPrint` is a real outcome too: the decode succeeded and only `decoded_value`'s capped print refused.
    pub fn tm_value(&self) -> Result<Decoded, SessionError> {
        let (_, cursor, header, _) = self.tm.as_ref().map_err(|_| SessionError::TmAbsent)?;
        let tapes: &[Tape] = match &self.run_end {
            // Answered from the moment `compile` returns, as a halted run's value is: `Unfinished` would read as a
            // run stopped at a cap.
            RunEnd::Overflowed => return Ok(overflowed_at(header.width, self.width_from)),
            RunEnd::Halted(t) => t,
            // Only the cursor can be here: `Halted` holds a `TmRun::Ran`, which never ended in the guard.
            RunEnd::NoHalt
                if cursor.status() == Some(tm::TmStatus::Halted)
                    && tm::is_overflow_guard(cursor.machine(), cursor.state()) =>
            {
                return Ok(overflowed_at(header.width, self.width_from));
            }
            RunEnd::NoHalt if cursor.status() == Some(tm::TmStatus::Halted) => cursor.tapes(),
            RunEnd::NoHalt => return Ok(Decoded::Unfinished),
        };
        let enc = self.kind.at(tm::MIN_FIELD_WIDTH);
        Ok(decoded_or_undecodable(tm::decode_tape_ty(tapes, &self.ty, &*enc)))
    }

    // --- the rxm leg --------------------------------------------------------------------------

    /// Whether the rxm leg is there, how its cursor stands and which cap stopped it — see `RxmStatus`. `run`
    /// and `cap` are read off the CURSOR, and `total_steps` off `compile`'s run until a raised cap carries the cursor
    /// past it, the split `tm_status` makes.
    pub fn rxm_status(&self) -> RxmStatus {
        match &self.rxm {
            Ok(leg) => leg.status(),
            Err(e) => {
                RxmStatus { available: false, reason: rxm_decline_reason(e), run: None, cap: None, total_steps: None }
            }
        }
    }

    /// Whether `compile`'s run of the rxm leg stopped at its step cap, so that `total_steps` is the cap rather than
    /// the run's length, and the step line writes it `of T+`: a raised cap carries the run further. A stack, heap
    /// or memory cap answers `false`, since no raise resumes that run and its `total_steps` is where it ends.
    pub fn rxm_compile_capped(&self) -> Result<bool, SessionError> {
        let leg = self.rxm.as_ref().map_err(|_| SessionError::RxmAbsent)?;
        Ok(matches!(leg.end, RxmEnd::Capped(trace::RxmCap::Steps)))
    }

    /// The cached listing, cloned — never printed again. Built once per compile, as `tm_program`'s
    /// projection is, and read off `rxm`, the same place `rxm_status` reads availability.
    pub fn rxm_program(&self) -> Result<RxmProgram, SessionError> {
        let leg = self.rxm.as_ref().map_err(|_| SessionError::RxmAbsent)?;
        Ok(leg.program.clone())
    }

    /// Advance one instruction. `false` once the run has halted, faulted or been capped — `rxm_status().run`
    /// and `.cap` say which, and are the only thing that can.
    pub fn step_rxm(&mut self) -> Result<bool, SessionError> {
        let leg = self.rxm.as_mut().map_err(|_| SessionError::RxmAbsent)?;
        Ok(leg.step())
    }

    /// The cursor's machine cut to `window` — `RxmState::window` with the session's map, so `source_node` resolves
    /// (`compile_at`'s doc says why this map indexes this cursor's program), and the result's cells only where the
    /// program's type decodes the result to a value `rxm_value` prints.
    pub fn rxm_state(&self, window: RxmWindow) -> Result<RxmState, SessionError> {
        let leg = self.rxm.as_ref().map_err(|_| SessionError::RxmAbsent)?;
        Ok(leg.state(Some(&self.map), window, Some(&self.ty)))
    }

    /// Extend the step budget, additively and saturating. It resumes a run the STEP cap stopped and nothing
    /// else — `RxmCursor::raise_cap`'s rule — so raising it on a run a stack, heap or memory cap stopped, or
    /// on one that ended, is harmless and changes nothing a caller can see.
    pub fn raise_rxm_cap(&mut self, extra_steps: u64) -> Result<(), SessionError> {
        let leg = self.rxm.as_mut().map_err(|_| SessionError::RxmAbsent)?;
        leg.cursor.raise_cap(extra_steps);
        Ok(())
    }

    /// Back to step 0 under compile's caps.
    pub fn rewind_rxm(&mut self) -> Result<(), SessionError> {
        self.rxm.as_mut().map_err(|_| SessionError::RxmAbsent)?.rewind();
        Ok(())
    }

    /// The rxm leg's answer: `rr` decoded by the program's type (`tm::decode_rxm_ty`), from the run `compile`
    /// performed.
    ///
    /// **AVAILABLE AT STEP 0, NOT ONLY AT THE END, BECAUSE THE ANSWER IS NOT THE CURSOR'S.** `compile` ran the
    /// program to its end, so a halted or faulted run has its answer before the cursor takes a step — as
    /// `tm_value` has, and unlike `lambda_value`, whose compile never reduces. Waiting for the cursor would
    /// withhold a known answer and invite a caller to step five million instructions to get it.
    ///
    /// **THE CURSOR IS THE FALLBACK, AND ONLY THE FALLBACK**, for `tm_value`'s reason: a compile the step cap
    /// stopped has no answer, and `raise_rxm_cap` can then carry the cursor to a halt or a fault that
    /// `compile`'s run never reached. The fallback decodes what the cursor already holds — no second run —
    /// but it COPIES THE HEAP: `decode_rxm_ty` reads an `RxmOutcome`, which owns its heap, and the cursor
    /// cannot give its heap away without being consumed (`RxmCursor::into_outcome`). The copy is paid per
    /// call, only on this path, and only for a run that outlasted its compile.
    ///
    /// `Unfinished` therefore means there is no end ANYWHERE: `compile`'s run was capped and the cursor has not
    /// since ended. For a run a stack, heap or memory cap stopped that is permanent, since no raise resumes it,
    /// and `rxm_status().cap` is how a renderer tells that apart from a step cap it can raise.
    ///
    /// `Fault` is a run that ended in a fault, in `rxm_fault`'s wording; `Undecodable` a halt whose `rr` has no
    /// value of the program's type, which is every function-typed program; `TooLargeToPrint` a decode that
    /// succeeded and a value too large for `decoded_value`'s capped print. See `Decoded`'s table.
    pub fn rxm_value(&self) -> Result<Decoded, SessionError> {
        let leg = self.rxm.as_ref().map_err(|_| SessionError::RxmAbsent)?;
        Ok(leg.value(Some(&self.ty)))
    }

    /// The rxm leg's program, the program's type and the caps `compile` ran it under, for the CLIF package; `None`
    /// when the rxm leg is absent, since a program that did not lower has no `Program` to send.
    ///
    /// **COMPILE'S CAPS, NOT THE CURSOR'S**, which a raised cap may have moved: the CLIF leg starts at step 0, where
    /// `rewind_rxm` puts the rxm cursor back under compile's caps.
    pub fn clif_input(&self) -> Option<ClifInputRef<'_>> {
        let leg = self.rxm.as_ref().ok()?;
        Some(ClifInputRef { program: &leg.source, ty: &self.ty, caps: leg.caps })
    }

    /// This session's rxm program as `.rxm` text, headed by the program's result type — what *edit a copy*
    /// seeds an `RxmScratch` from. `None` for a declined leg, and for text longer than `MAX_SCRATCH_RXM_BYTES`,
    /// which a copy would refuse (`rxm_text_within`).
    ///
    /// **THE PROGRAM THE CURSOR RUNS, `defunc` INCLUDED**, printed by `print_rxm_with`, and read back by
    /// `rxm_scratch` to the same program: `rxm_roundtrip.rs`'s
    /// `every_program_the_web_app_runs_prints_to_text_a_copy_runs` holds both halves, and that
    /// `rxm_label_diagnostics` finds nothing to refuse in it.
    ///
    /// **THE HEADER IS `RxmHeader::for_type`'s, THE ONE `redextape emit --lang rxm` WRITES** — `Nat`, `Bool`,
    /// `Unit` or a list of them, with a free type variable written as `Nat`, so a copy of `[]` reads `[]`. A
    /// program whose type holds a function prints with no header, and its copy's value is the raw word, marked,
    /// where the program's is `Undecodable`: there was never a value of its type to decode.
    pub fn rxm_text(&self) -> Option<String> {
        self.rxm_text_within(MAX_SCRATCH_RXM_BYTES)
    }

    /// `rxm_text`, `None` too when the text is longer than `limit` bytes: a copy could not build it, so *edit a copy*
    /// is offered disabled with its reason rather than posted text a build refuses. A parameter so a test can reach
    /// the refusal without a program that prints megabytes.
    fn rxm_text_within(&self, limit: usize) -> Option<String> {
        let leg = self.rxm.as_ref().ok()?;
        let program = leg.cursor.program();
        let text = match tm::RxmHeader::for_type(&self.ty) {
            Some(header) => tm::print_rxm_with(program, &header),
            None => tm::print_rxm(program),
        };
        (text.len() <= limit).then_some(text)
    }

    // --- the reference leg --------------------------------------------------------------------

    /// The reference interpreter's answer — the ground truth `three_way_oracle.rs` checks both
    /// backends against, surfaced so a disagreement is visible in the product rather than only in CI.
    ///
    /// A METHOD RATHER THAN A FREE `evaluate(src)`, so the front end runs once. See the `core` field.
    ///
    /// `RunError::Static` IS STRUCTURALLY UNREACHABLE HERE: `compile` answers `session: None` for any
    /// program with an error-severity diagnostic, so a `Session` existing at all means the static
    /// half already passed. Only `RuntimeError` can arrive.
    ///
    /// **THIS BLOCKS ITS CALLER FOR ITS WHOLE WORST CASE, AND CANNOT BE CHUNKED.** `interp::eval` runs
    /// at `DEFAULT_BUDGET` — 5,000,000 steps — inside one uninterruptible call. That is precisely the
    /// cost `run_lambda`'s chunking exists to avoid, and its justification applies here word for word:
    /// a five-million-step run in one call blocks the main thread with no progress and no cancellation.
    /// It is not hypothetical: the TM-decline fixture, `let mut n = 1; while n > 0 { n = n + 1; } n`,
    /// spends the entire budget inside one boundary call before answering `Fault`.
    ///
    /// **`eval` IS NOT RESUMABLE, so there is no chunked version to write.** It is a recursive
    /// tree-walker with no cursor, no saved continuation and no way to be stopped halfway and
    /// re-entered — unlike `LambdaCursor`, which is why `run_lambda` could be chunked and this cannot.
    /// A future reader should not go looking for the trick; the affordance is `evaluate_with_budget`,
    /// which lets a caller choose how long a freeze it is willing to take.
    ///
    /// **NEITHER METHOD IS CACHED, and that is a known cost rather than an oversight.** Every call
    /// re-runs the interpreter from the top, so a renderer that calls this twice pays twice. It is left
    /// that way deliberately: a cache would have to be keyed by budget, since a `Fault` produced by
    /// exhausting a small budget is not an answer about the program and must not be served to a caller
    /// who asked for a larger one.
    ///
    /// **CAN ANSWER `Decoded::TooLargeToPrint`, THE SAME AS THE TWO DECODED LEGS.** `Builtin::Tail` is
    /// `Ok((**t).clone())` — an `Rc` clone, O(1), no allocation — structurally the same sharing
    /// mechanism `Instr::Tail` uses on the rxm heap, so an ordinary non-recursive `tails`-style program
    /// builds an `m`-suffix shared `Value` in O(m) interpreter steps, and `decoded_value` refuses to
    /// print it past `MAX_PRINT_NODES` rather than handing it to the uncapped `format_value`.
    pub fn evaluate(&self) -> Decoded {
        decoded_of(redextape_core::interp::eval(&self.core))
    }

    /// The reference interpreter's answer under a budget the CALLER chooses, instead of
    /// `interp::DEFAULT_BUDGET`.
    ///
    /// **IT BOUNDS THE FREEZE, NOT THE ANSWER.** `evaluate` cannot be chunked — see its doc — so the
    /// only thing a caller can control is how many steps it is willing to stop for. Everything else is
    /// identical: same interpreter, same `Decoded`, and on any program that finishes inside the budget,
    /// the same value `evaluate` gives.
    ///
    /// A BUDGET TOO SMALL IS NOT AN ERROR CONDITION. It arrives as `Fault { message }`, the same shape a
    /// genuine runtime fault takes, with the message naming the budget it exceeded — so a caller
    /// wanting to tell "it needs longer" from "it is wrong" reads the message. Flattening them would
    /// have needed a `Decoded` state of its own for something the interpreter itself does not
    /// distinguish.
    ///
    /// NOT CACHED, exactly like `evaluate`, and for the reason recorded there.
    pub fn evaluate_with_budget(&self, budget: u64) -> Decoded {
        decoded_of(redextape_core::interp::eval_with_budget(&self.core, budget))
    }

    /// The source text a Core node came from. NOT a leg method — the map exists whenever a session
    /// does, so this needs no `Result`. `None` where the lowering recorded nothing, with deliberately
    /// no fallback to a nearby node.
    pub fn source_span(&self, node: NodeId) -> Option<Span> {
        self.map.source_span(node)
    }

    /// The step-0 link index for THIS compile — `LinkIndex`'s doc says which half the web app reads.
    ///
    /// BUILT ON DEMAND RATHER THAN CACHED, and called once per compile by the worker. Caching it
    /// would pay the print for every program including the ones nobody clicks into, and the caller
    /// already knows how often it wants one.
    ///
    /// INFALLIBLE. Both halves are optional and `LinkIndex::build` is total over either absence, so a
    /// declined leg yields an empty leg rather than an error — the same shape `SourceMap::build`
    /// already has. There is nothing here for a caller to handle.
    pub fn link_index(&self, byte_budget: usize) -> LinkIndex {
        let program = self.tm.as_ref().ok().map(|(p, _, _, _)| p);
        LinkIndex::build(self.initial_lambda.as_ref(), program, &self.map, byte_budget, MAX_PRINT_DEPTH)
    }
}

// --- the scratchpads --------------------------------------------------------------------------

/// What a scratchpad constructor answers: the thing, or the diagnostics saying why not.
///
/// **THE SAME SHAPE AS `Compiled`, AND GENERIC RATHER THAN WRITTEN TWICE.** `lambda_scratch` and `rxm_scratch`
/// answer it: their parsers (`lambda::parse_lambda`, `tm::parse_rxm_nav`) return a value alongside diagnostics,
/// so both constructors answer the same pair. `tm_scratch` answers `TmScratched` instead, which carries a value
/// run beside the pair. `Compiled` stays its own struct only because its payload field is named `session` and
/// nothing is gained by renaming it. See the design's §4.1.
///
/// **A `None` HERE IS "THE TEXT DID NOT PARSE", NOT "A BACKEND DECLINED"** — the distinction `Compiled`
/// draws in the other direction. A `Session` with every leg declined is still a session, because
/// declining is a backend's answer about a program; a scratchpad IS its parsed artifact, so text that
/// does not parse leaves nothing to hold.
pub struct Scratched<T> {
    pub diagnostics: Vec<Diagnostic>,
    pub scratch: Option<T>,
}

/// A λ term typed straight into a pane: **a `LambdaCursor`, and nothing else** (design §4.1).
///
/// **NO `ty`, SO NO `lambda_value`.** Decoding is type-directed — `decode_lambda_ty(nf, &ty)` — and λ
/// text carries no result type (`lambda/syntax.rs`'s module doc: `\a.\b. b` is `false` and `church(0)`
/// at once). So the method is not merely unavailable here, there is nothing to decode *against*, which
/// is decision 2 stated precisely: a method that needs a `ty` DOES NOT EXIST on a scratch rather than
/// being available-and-declining. `tests/browser.rs` pins that absence at compile time.
///
/// **NO `initial_lambda`.** That field's doc on `Session` says it is kept "so `link_index` can print
/// step 0 after the cursor has moved", and `link_index` is its only consumer in this file. §3.3 puts
/// `linkIndex` off every scratch type — it needs a `SourceMap` as well, and a scratch has none — so
/// the field would be retained for nobody. `lambda_state` prints from the cursor, not from it. Keeping
/// it "for the same `Rc`-bump reason as `Session`" would be a reason to keep a field cheap, not a
/// reason to have one.
///
/// **NO `SourceMap` EITHER, WHICH IS WHAT DETACHED MEANS.** `sourceSpan` and `linkIndex` are the two
/// linking affordances, and neither exists here — see §4.5 for why that has to be said out loud in the UI
/// rather than merely being true.
pub struct LambdaScratch {
    lambda: LambdaLeg,
}

/// Build a λ scratchpad from λ TEXT — not from source, and not from a `Session`.
///
/// A FREE FUNCTION BESIDE `compile`, because there is no compilation step to hang it off: §4.1's
/// scratchpads are built from text a user typed, so the front end (parse, typecheck, desugar, lower)
/// never runs and there is no `Core`, no `Ty` and no `SourceMap` to produce.
///
/// **THE CAP IS `MAX_REDUCTION_STEPS`, THE SAME ONE `compile_with_caps` HANDS `LambdaCursor::new`.** A
/// scratch reduces the same reducer under the same guard; a different number here would make the same
/// term reach `Capped` at two different step counts depending only on which pane it was typed into.
///
/// `parse_lambda` answers `(Option<LambdaTerm>, Vec<Diagnostic>)` and its `None` is always accompanied
/// by a diagnostic, so this cannot produce a silent empty answer.
pub fn lambda_scratch(src: &str) -> Scratched<LambdaScratch> {
    let (term, diagnostics) = lambda::parse_lambda(src);
    let scratch = term.map(|t| LambdaScratch { lambda: LambdaLeg::new(&t, lambda::MAX_REDUCTION_STEPS) });
    Scratched { diagnostics, scratch }
}

/// An rxm program typed or pasted into a copy: **an `RxmLeg` and the type its header names, and nothing else.**
///
/// **THE PROGRAM'S LEG, NOT A COPY'S VARIANT OF IT.** `rxm_scratch` runs the parsed program to its end and
/// opens a fresh cursor exactly as `compile` does for a lowered one, so `rxm_status`, `rxm_program`,
/// `step_rxm`, `rxm_state`, `raise_rxm_cap`, `rxm_value` and `rewind_rxm` are `RxmLeg`'s, and every field of
/// `RxmStatus` is true of a copy — which is why this answers `RxmStatus` where `TmScratch` needs a status of its own.
///
/// **NO `SourceMap`, SO NO `sourceSpan` OR `linkIndex`** — `LambdaScratch`'s reason, and `rxm_state`'s
/// `source_node` is `null` on every frame. A copy links to nothing.
///
/// **A HEADER'S TYPE, WHEN IT HAS ONE.** `.rxm` text may carry `result <type>`, and a copy decodes its value
/// by it; without one there is nothing to decode against, and `rxm_value` is the raw `rr` word, marked as
/// having no result type.
pub struct RxmScratch {
    leg: RxmLeg,
    ty: Option<redextape_core::ty::Ty>,
}

/// Build an rxm copy from `.rxm` TEXT, or say why not.
///
/// **TEXT OVER `MAX_SCRATCH_RXM_BYTES` IS REFUSED FIRST, UNPARSED**, with a diagnostic naming both sizes — a
/// bound on the build's cost that `redextape run` does not have.
///
/// **OTHERWISE IT REFUSES WHAT `redextape run` REFUSES**: text that does not parse, and — through
/// `rxm_label_diagnostics` — a jump to a label nothing defines, a label defined twice, or a label name the
/// printer cannot write back. The parser accepts those three and `Program::validate` refuses them; a copy's
/// editor marks them, from the same function, so a refusal always has its reason on screen. `validate`'s one
/// other check a text can fail, a register at or over `MAX_REGISTERS`, is not refused: it has no name to
/// mark, and the cursor faults on it at step 0, which the view shows as the run's end.
///
/// **THE WHOLE RUN HAPPENS HERE, ONCE**, as in `compile` (Plan 7 part 5 spec amendment 26), under `COPY_CAPS`
/// rather than `compile`'s caps: the step total and the value come with the build.
pub fn rxm_scratch(src: &str) -> Scratched<RxmScratch> {
    rxm_scratch_with_caps(src, COPY_CAPS)
}

/// The longest `.rxm` text an rxm copy builds, in bytes, and the longest `Session::rxm_text` hands out for one
/// (Plan 7 part 5 spec amendment 24; the figure below is amendment 45's).
///
/// **MEASURED, NOT CHOSEN, AGAINST THE 250 MS AN INITIATED GESTURE MAY TAKE** — `MAX_SCRATCH_TM_BYTES`' budget. A
/// copy's build pays four costs before its first frame: the text's structured clone to the worker; `rxm_scratch`,
/// which parses it, checks its labels, projects the listing and runs the program to its end; reading the reply's
/// status, listing and value off the handle; and the reply's clone back. `web/tests/browser/rxm-copy-cost.test.ts`
/// prices the four together (`cd web && pnpm run test:probe:rxm-copy`), over generated files that halt on their first
/// instruction, and prices every run the memory probe knows apart from that, since none of them grows with the text:
/// a loop to the step cap, and the memory probe's worst cases, among them `both`, the heap filled and then locals
/// saved, at `COPY_CAPS`' heap cap — the heaviest of those runs is what the figures below add, not the loop alone.
///
/// FOUR RUNS, RELEASE BUILD, THIS CHECK OFF (`probe-rxm-copy`). In three of them 5,200,038 bytes stayed under the 250
/// ms budget with `both` added while 5,400,000 was over it in two; in the fourth, 5,200,038 bytes stayed under and
/// 5,300,019 bytes, the next size up, was over it at 250.2 ms. The ceiling is the largest size known under budget in
/// every run, with the heaviest run known added, so it is 5,200,000.
///
/// ONE CONSTANT FOR BOTH DIRECTIONS (Plan 7 part 5 spec amendment 24): the text a copy parses, and the text
/// *edit a copy* would post, since a text over it is one the copy would refuse.
pub const MAX_SCRATCH_RXM_BYTES: usize = 5_200_000;

/// The caps an rxm copy runs under: `DEFAULT_CAPS` with fewer heap cells and fewer saved words
/// (Plan 7 part 5 spec amendment 25).
///
/// **SET SO A COPY'S WORKER STAYS UNDER 256 MIB, THE BUDGET THE USER SET, AND MEASURED THERE.** Each warm copy has a
/// worker of its own, up to `MAX_WARM_BUFFERS` of them, and a wasm memory only grows, so a copy that once filled its
/// caps holds that memory until its worker ends. Under `DEFAULT_CAPS` a hand-written copy can fill far more:
/// `web/tests/browser/rxm-copy-memory.test.ts` (`cd web && pnpm run test:probe:rxm-copy`) builds each worst case in a
/// worker of its own, records it as the session worker does, and reads the worker's wasm memory. Under these caps a
/// copy that fills the heap to its cap and then saves locals to theirs — the two together, since a run stops at the
/// first cap it meets — reads 168.4 MiB.
///
/// A copy of the program therefore stops, heap-full or with its saved frames full, where the program's own session
/// runs on: the session keeps `DEFAULT_CAPS`, and the step line names the cap that ended a copy.
pub const COPY_CAPS: tm::rxm::Caps = tm::rxm::Caps { heap: 2_000_000, mem: 12_000_000, ..tm::rxm::DEFAULT_CAPS };

/// A copy's size ceiling: the longest text it builds, in bytes, and the copy's name in the refusal.
struct Ceiling {
    bytes: usize,
    /// The probe feature that switches the check off, as `cfg!` rather than `#[cfg]` on the check, so `bytes` is read
    /// in every build and no build has to excuse it as dead code. The features' docs in this crate's manifest say why
    /// a probe needs longer text parsed.
    off: bool,
    copy: &'static str,
}

const TM_CEILING: Ceiling =
    Ceiling { bytes: MAX_SCRATCH_TM_BYTES, off: cfg!(feature = "probe-no-tm-scratch-ceiling"), copy: "a TM copy" };

const RXM_CEILING: Ceiling =
    Ceiling { bytes: MAX_SCRATCH_RXM_BYTES, off: cfg!(feature = "probe-rxm-copy"), copy: "an rxm copy" };

/// Refuse `src` unparsed when it is longer than `ceiling.bytes`, and otherwise `parse` it.
///
/// **BEFORE THE PARSE, BECAUSE THE PARSE IS ONE OF THE COSTS THE CEILING BOUNDS.** The refusal's span is zero-width
/// at the origin, as `lambda_scratch_at`'s is: the diagnostic is about the whole file, not a place in it.
fn parse_copy<P>(
    src: &str,
    ceiling: &Ceiling,
    parse: impl FnOnce(&str) -> (Option<P>, Vec<Diagnostic>),
) -> (Option<P>, Vec<Diagnostic>) {
    if !ceiling.off && src.len() > ceiling.bytes {
        let message = format!(
            "this file is {} bytes; {} builds files up to {} bytes — `redextape run` has no such limit",
            grouped(src.len() as u64),
            ceiling.copy,
            grouped(ceiling.bytes as u64)
        );
        return (None, vec![Diagnostic::error(Span { start: 0, end: 0 }, message)]);
    }
    parse(src)
}

/// `rxm_scratch` under `caps`, so a test can reach a cap without millions of steps, and the memory probe can price
/// `DEFAULT_CAPS` beside `COPY_CAPS` (`probe-rxm-copy`).
pub(crate) fn rxm_scratch_with_caps(src: &str, caps: tm::rxm::Caps) -> Scratched<RxmScratch> {
    let (parsed, diagnostics) = parse_copy(src, &RXM_CEILING, |src| {
        let (doc, nav) = tm::parse_rxm_nav(src);
        let mut diagnostics = doc.diagnostics;
        diagnostics.extend(tm::rxm_label_diagnostics(&nav));
        (doc.program.map(|program| (program, doc.header)), diagnostics)
    });
    let scratch = match parsed {
        Some((program, header)) if diagnostics.is_empty() => {
            Some(RxmScratch { leg: RxmLeg::run(Rc::new(program), caps), ty: header.map(|h| h.result) })
        }
        _ => None,
    };
    Scratched { diagnostics, scratch }
}

impl RxmScratch {
    /// See `Session::rxm_status`; always `available`.
    pub fn rxm_status(&self) -> RxmStatus {
        self.leg.status()
    }

    /// The listing and labels, projected once when the copy was built.
    pub fn rxm_program(&self) -> RxmProgram {
        self.leg.program.clone()
    }

    /// See `Session::step_rxm`.
    pub fn step_rxm(&mut self) -> bool {
        self.leg.step()
    }

    /// The cursor's machine cut to `window`, with no map: `source_node` is `None` on every frame. The result's
    /// cells only where the header's type decodes the result to a value `rxm_value` prints.
    pub fn rxm_state(&self, window: RxmWindow) -> RxmState {
        self.leg.state(None, window, self.ty.as_ref())
    }

    /// See `Session::raise_rxm_cap`.
    pub fn raise_rxm_cap(&mut self, extra_steps: u64) {
        self.leg.cursor.raise_cap(extra_steps);
    }

    /// Back to step 0 under the build's caps.
    pub fn rewind_rxm(&mut self) {
        self.leg.rewind();
    }

    /// See `Session::rxm_value`, decoded by the header's type; with no header, the raw word, marked.
    pub fn rxm_value(&self) -> Decoded {
        self.leg.value(self.ty.as_ref())
    }
}

/// A λ scratchpad forked from step `step` of `src`, **and the text that built it**.
///
/// A THIRD FIELD RATHER THAN `Scratched<LambdaScratch>`, because the caller needs the string. Design
/// §4.1: the editor is seeded from the same text that created the scratch rather than from a second
/// print that could disagree with it, and a `Scratched` has no room to say what that was.
///
/// **`text` IS `None` FOR EXACTLY THE CASES `scratch` IS**, which is one fact rather than two: no
/// scratch was built, so there is no string that built one. A non-null text beside a null scratch
/// would be a fourth state for a renderer to switch on — the redundancy `protocol.ts`'s
/// `scratch-compiled` doc already refused for a `no-scratch` variant.
pub struct ForkedAt {
    pub diagnostics: Vec<Diagnostic>,
    pub scratch: Option<LambdaScratch>,
    pub text: Option<String>,
}

/// Fork a λ scratchpad from **step `step`** of `src`, printing the forked term at `byte_budget`.
///
/// **PAST STEP 0, TWO REDUCTIONS IN ONE CALL, AND THE SECOND PARSE IS THE POINT RATHER THAN THE PRICE**
/// (design §4.1). `lambda_scratch` builds from λ TEXT, so for the fork's step 0 to BE the term that was on
/// screen, that term's text has to exist. It does not: history frames print at 512 bytes and the
/// full-fidelity print exists only at step 0, in the `compiled` reply. Re-deriving it here and then
/// building the scratch from the derived string is what makes the editor's contents, the scratch's
/// step 0, and the term the user was looking at one object instead of three that agree until they do
/// not — and it puts the whole path through `lambda/syntax.rs`'s round-trip guarantee.
///
/// **AT STEP 0 THE TEXT IS `src` ITSELF, AND THE SCRATCH IS THE ONE `src` BUILT.** Nothing is replayed, so
/// the text that built the scratch exists already and is the caller's: an edit as it was typed, a paused
/// copy's text of record, or the program's step-0 print for a copy made at step 0. The app puts this
/// answer in the copy's editor and in its text of record, so answering with the print would replace
/// whatever the printer spells differently under the caret each time a build is answered — a space typed
/// at the end would be gone before the next letter, and a caret inside the text would go to its start.
/// Tidying a copy's text is *format*'s. The cut's refusal below comes first at step 0 too. **TEXT LONGER
/// THAN `byte_budget` IS ANSWERED WITH THE PRINT ALL THE SAME**: a copy's text of record is never longer
/// than a print that was not cut, and text padded past the budget would be.
///
/// **`step` IS CLAMPED BY THE REDUCTION, NOT VALIDATED.** `step_lambda` answers `false` at the normal
/// form, so a step past the end lands on the normal form. A history's step count and a fresh
/// reduction's cannot disagree today, but a caller is a pane and a pane is not a proof.
///
/// **A CUT REFUSES THE FORK, AND THAT IS §4.1's MOVED REFUSAL RATHER THAN A NEW ONE.** `detachButton`
/// already declines a truncated 512-byte frame because a `Bytes` cut is a prefix that will not parse
/// and a `Depth` cut is not even a prefix. At `byte_budget` the same hazard is 128x further out, not
/// gone, so the same refusal applies with a message a pane can show.
#[must_use]
pub fn lambda_scratch_at(src: &str, step: u32, byte_budget: usize) -> ForkedAt {
    let Scratched { diagnostics, scratch } = lambda_scratch(src);
    let Some(mut tmp) = scratch else {
        return ForkedAt { diagnostics, scratch: None, text: None };
    };
    for _ in 0..step {
        if !tmp.step_lambda() {
            break;
        }
    }
    let state = tmp.lambda_state(byte_budget);
    if state.cut.is_some() {
        // A ZERO-WIDTH SPAN AT THE ORIGIN, because this diagnostic is about the TERM and not about a
        // location in the text the user typed — there is no offset in `src` that names "the result of
        // reducing this 40,000 times is too big to print".
        return ForkedAt {
            diagnostics: vec![Diagnostic::error(
                Span { start: 0, end: 0 },
                "the term at this step is too large to copy — scrub to an earlier step",
            )],
            scratch: None,
            text: None,
        };
    }
    // `tmp` WAS BUILT FROM `src` AND HAS NOT STEPPED, so it is the scratch and `src` is its text.
    if step == 0 && src.len() <= byte_budget {
        return ForkedAt { diagnostics, scratch: Some(tmp), text: Some(src.to_owned()) };
    }
    let Scratched { diagnostics: reparse_diagnostics, scratch } = lambda_scratch(&state.text);
    // `text` FOLLOWS `scratch`, never independently. The second parse can still fail — a printed term
    // that does not re-parse would be a round-trip bug in `lambda/syntax.rs` rather than a user error,
    // and reporting a text that built nothing would hide it behind a seeded editor.
    let text = scratch.is_some().then_some(state.text);
    ForkedAt { diagnostics: reparse_diagnostics, scratch, text }
}

impl LambdaScratch {
    /// **`available` IS ALWAYS `true` AND `reason` IS ALWAYS EMPTY, AND THAT IS NOT A FABRICATION.**
    /// A `LambdaScratch` exists only for text that parsed, so the leg genuinely is there and there
    /// genuinely is nothing to explain — degenerate values that are TRUE, unlike the `total_steps` a
    /// `TmScratch` would have to invent (see `TmScratch::tm_status`, and the `tm` field's doc on what
    /// fabricating a status for an unreachable state costs).
    ///
    /// The struct is shared with `Session` rather than narrowed so one renderer can read either kind of
    /// session's λ leg through one shape; `run` is the field it actually switches on.
    pub fn lambda_status(&self) -> LambdaStatus {
        LambdaStatus {
            available: true,
            reason: String::new(),
            node: None,
            run: Some(lambda_run_status(&self.lambda.cursor)),
        }
    }

    /// Advance one β-step. `false` once the run has ended — `lambda_status().run` says which.
    ///
    /// **NO `Result`, AND THE DIFFERENCE FROM `Session::step_lambda` IS THE POINT.** There is the
    /// `SessionError::LambdaAbsent` a `Session` can answer, and there is no state of this type that
    /// could produce it: the cursor is not a `Result` here, so a "leg absent" error would be a variant
    /// no input can reach — exactly the shape the `tm` field's doc records as costly. The JS-facing
    /// type is unchanged either way (`Result<bool, JsValue>` and `bool` both cross as `boolean`), so
    /// nothing on the TypeScript side pays for this.
    pub fn step_lambda(&mut self) -> bool {
        self.lambda.step()
    }

    /// Advance up to `budget` β-steps, then report how the run stands. Chunked for the reason
    /// `Session::run_lambda`'s doc gives — a five-million-step call blocks the thread with no progress
    /// and no cancellation — and through the same shared loop, so the two cannot drift.
    pub fn run_lambda(&mut self, budget: u64) -> RunStatus {
        run_lambda_cursor(&mut self.lambda, budget)
    }

    /// The current term, printed at `byte_budget` under the boundary's `MAX_PRINT_DEPTH`.
    ///
    /// THE DEPTH CAP IS NOT NEGOTIABLE PER SESSION KIND. It is a fact about a Web Worker's call stack
    /// (see `MAX_PRINT_DEPTH`), and a scratch prints through the same worker; a scratch that printed
    /// deeper would poison the module the same way.
    pub fn lambda_state(&self, byte_budget: usize) -> LambdaState {
        LambdaState::render(&self.lambda.cursor, byte_budget, MAX_PRINT_DEPTH)
    }

    /// The term at `step` as a `LambdaTree`. A scratch has no `SourceMap`, so its trees carry owner
    /// tags only — and a scratch's term was parsed from text, so it has none of those either.
    pub fn lambda_tree(&self, step: u64, node_budget: usize) -> TreeAt {
        self.lambda.tree(step, node_budget, &BTreeMap::new())
    }

    /// Extend a capped run's budget. Additive and saturating; clears `HitCap` only when the STEP CAP
    /// produced it, never the depth guard.
    pub fn raise_lambda_cap(&mut self, extra: u64) {
        self.lambda.cursor.raise_cap(extra);
    }

    /// Back to the first step this copy holds, under the cap it began with.
    pub fn rewind_lambda(&mut self) {
        self.lambda.rewind();
    }

    /// Rebuild the cursor with a small cap, so a test has something to raise from. TEST-ONLY, for the
    /// reason `Session::cap_lambda_at` records: there is no product reason to lower a budget, and
    /// `MAX_REDUCTION_STEPS` is 5,000,000, so `Capped` is otherwise only reachable by actually spending
    /// five million β-steps on a divergent term.
    #[cfg(test)]
    fn cap_lambda_at(&mut self, cap: u64) {
        self.lambda = LambdaLeg::new(self.lambda.cursor.term(), cap);
    }
}

/// A Turing machine typed straight into a pane: the projected program, the cursor walking it, and the
/// header the text carried — **if it carried one** (design §4.1).
///
/// **NO `ty`, SO NO `tm_value`.** `Session::tm_value` reads `self.ty`, `self.run_end` and
/// `self.kind`; decoding is type-directed and TM text carries a `result` type only inside a header,
/// which may be absent, and there is no compile-time run to have recorded final tapes from. Decision
/// 2: the method does not exist rather than existing and declining. `tests/browser.rs` pins that at
/// compile time. A headered file's value is read instead by `TmValueRun`, which `tm_scratch` builds beside
/// the scratch, and only for a file with a header.
///
/// **NO `SourceMap`.** `tm_state` is the method a TM pane renders from every frame, and `TmState::window`,
/// which it calls, takes `Option<&SourceMap>`: this passes `None`, so `source_node` is `None` on exactly
/// the leg where a Core node would be meaningless — see §3.1 and that function's own doc.
///
/// **`Option<TmHeader>` AND THAT `None` IS NOT AN ERROR.** `parse_tm_full` already answers
/// `Option<TmHeader>` and explicitly does not treat absence as a failure (`HeaderParts::finish`).
/// Decision 6 is what `None` MEANS at the pane, and `tm_status().header` is how the pane learns it.
pub struct TmScratch {
    program: TmProgram,
    cursor: TmCursor<Rc<Machine>>,
    /// Kept whole rather than reduced to the `width` the cursor already runs at, because the pane has
    /// more than one question for it — `result`, `encoding` and the literal `tape` lines are all in
    /// here — and because `tm_status().header` is a fact about the FILE, not about the width.
    header: Option<tm::TmHeader>,
    /// What `cursor` was opened from, for `rewind_tm`.
    start: TmStart,
}

/// Build a TM scratchpad from TM TEXT — the `.tm` form, not rxm and not source.
///
/// **A HEADERLESS FILE RUNS FROM BLANK TAPES AT `MIN_FIELD_WIDTH`, WHERE `examples/tm_emit.rs`'s `run`
/// DECLINES THE SAME FILE**, on the grounds that it "genuinely cannot be run without the caller
/// supplying `init` by hand". That is true there, and the difference is who is present: `tm_emit` is a
/// batch tool with nobody to supply anything, and **a scratchpad IS the caller supplying `init` by
/// hand** — the user typed the machine into a pane and is looking at it. Design §3.4 takes that
/// decision deliberately rather than by drift, and `tm_emit`'s own comment names this path so the tree
/// does not assert two opposite things about one condition. Because the values are invented,
/// `tm_status().header` reports `false` and the pane is obliged to say so (decision 6).
///
/// `TM_DEFAULT_CAPS`, THE SAME BUDGET `compile` USES. `compile_with_caps` hands `build_tm_leg` the caps
/// the described run already spent, so its cursor and its reported outcome agree; a scratch has no
/// described run to agree with, so it takes the product default the boundary exposes no way to change.
pub fn tm_scratch(src: &str) -> TmScratched {
    tm_scratch_with_caps(src, tm::TM_DEFAULT_CAPS)
}

/// The largest `.tm` text, in bytes, a TM scratch builds. Longer text is refused before it is parsed.
///
/// **MEASURED, NOT CHOSEN, AGAINST THE 250 MS AN INITIATED GESTURE MAY TAKE.** A TM buffer's build pays four costs
/// before its first frame: the text's structured clone to the worker, this parse, the `tm_program` projection, and
/// that projection's clone back. `web/tests/browser/tm-buffer-cost.test.ts` prices the four together, and one
/// command runs it:
///
/// ```text
/// cd web && pnpm run test:probe:tm-buffer
/// ```
///
/// **THE READINGS ARE ONE RUN OF THAT COMMAND**, a release build with this check switched off
/// (`probe-no-tm-scratch-ceiling`), so files over the ceiling were parsed too, in the browser test tier's headless
/// Chromium. Each file's cost is the median over seven passes of each of the four costs, summed. The largest
/// file under budget was 6,053,591 bytes at 223.1 ms, and the smallest over it 6,617,969 bytes at 274.8 ms. This
/// is the first round hundred thousand at or above the first. The 6,053,591-byte file's seven passes took 215.6
/// to 231.9 ms in total, so the ceiling is a band, not a line.
///
/// **BYTES,** because bytes are the one size known before parsing, and the parse is one of the costs being bounded.
/// They do not predict the cost alone. In the same run `head([1, 2])` reduced through `fold, two-symbol` is 5,351,636
/// bytes and projected in 111.6 ms, while through `single-tape, two-symbol` it is 6,053,591 bytes and projected in
/// 92.6 ms.
///
/// **THE EDITOR IS NOT BOUNDED BY THIS.** The text is already in the pane's editor on the main thread before a
/// build is posted, so a refusal here cannot spare that cost, and the probe does not price it either. Its `mount`
/// column waits for two animation frames, and in the same run it read 29.5 to 31.3 ms for every file under 300,000
/// bytes and 12.9 to 23.6 ms for every file over 7,000,000, falling as the text grew.
pub const MAX_SCRATCH_TM_BYTES: usize = 6_100_000;

/// `tm_scratch` with the cursor's budget as a parameter rather than a constant.
///
/// PRIVATE, AND EVERY PRODUCT CALLER TAKES THE DEFAULT — the boundary exposes no way to choose — for the reason
/// `Session::compile_with_caps` gives: `TM_DEFAULT_CAPS` is 5,000,000 δ-steps, so the `Capped` state, and therefore
/// everything `raise_tm_cap` exists for, is otherwise only reachable by actually simulating five million steps. A
/// test that cannot afford that is a test that never runs. With a budget of three the same states are reached in
/// microseconds, by the same code, from the same text.
fn tm_scratch_with_caps(src: &str, caps: tm::TmCaps) -> TmScratched {
    let (parsed, diagnostics) = parse_copy(src, &TM_CEILING, |src| {
        let doc = tm::parse_tm_full(src);
        (doc.machine.map(|m| (m, doc.header)), doc.diagnostics)
    });
    let Some((m, header)) = parsed else {
        return TmScratched { diagnostics, scratch: None, value: None };
    };
    let m = Rc::new(m);
    // THE VALUE RUN SHARES THIS `Rc`, SO A MACHINE IS HELD ONCE HOWEVER MANY CURSORS WALK IT. A reduced file can
    // run to a million rules, and cloning one for a second cursor would double the largest thing a scratch holds.
    let value = header.clone().map(|h| TmValueRun::new(Rc::clone(&m), h));
    let scratch = {
        let (program, cursor, start) = match &header {
            // The IDENTICAL function `compile` builds its leg with, not a copy of it — which is what
            // makes "a headered scratch matches the `Session` path" a property of one code path rather
            // than an agreement between two.
            Some(h) => build_tm_leg(h, m, caps, None),
            // BLANK TAPES, SPELLED AS AN EMPTY `init` RATHER THAN AS `vec![Vec::new(); m.tapes]`.
            // `TmCursor::new` reads `init.get(i)` and falls back to an empty slice per tape, so the two
            // are the same configuration — and it is also exactly what `TmHeader::init`
            // (`tm/header.rs`) yields for a header carrying no `tape` directives, which is the sense in
            // which decision 6's default is not a new kind of configuration, only a new way to reach
            // one.
            None => tm_leg_at(m, tm::MIN_FIELD_WIDTH, &[], caps, None),
        };
        TmScratch { program, cursor, header, start }
    };
    TmScratched { diagnostics, scratch: Some(scratch), value }
}

impl TmScratch {
    /// See `TmScratchStatus` for why this is a different type from `TmStatus` rather than the same one
    /// with a hole in it.
    pub fn tm_status(&self) -> TmScratchStatus {
        TmScratchStatus {
            available: true,
            reason: String::new(),
            width: self.program.width,
            run: tm_run_status(self.cursor.status()),
            header: self.header.is_some(),
            reduction: self.header.as_ref().and_then(|h| h.reduction.as_ref()).map(|r| ReductionStatus {
                stages: r.stages.iter().map(|s| s.kind().name().to_owned()).collect(),
                steps: r.steps,
            }),
        }
    }

    /// What the pane labels each tape: the lowered bank names, or one label for the tape a single-tape stage
    /// interleaved them onto.
    ///
    /// **ONLY THE SINGLE-TAPE STAGE CHANGES WHAT A TAPE IS.** The fold lays each tape out zig-zag and the
    /// two-symbol stage spells each cell in bits, but tape `i` is still lowered tape `i` after either, so the bank
    /// names stay true. A headerless file names no stages and keeps them too.
    pub fn tape_names(&self) -> Vec<String> {
        let interleaved = self.header.as_ref().and_then(|h| h.reduction.as_ref()).and_then(|r| {
            r.stages.iter().find_map(|s| match s {
                tm::Stage::SingleTape { k } => Some(*k),
                tm::Stage::Fold | tm::Stage::TwoSymbol { .. } => None,
            })
        });
        match interleaved {
            Some(k) => vec![format!("{k} tapes, interleaved")],
            None => tm::TAPE_NAMES.iter().map(|&n| n.to_owned()).collect(),
        }
    }

    /// The cached projection, cloned — never a re-walk, for the reason `Session::tm_program` records.
    ///
    /// NO `Result`: there is no absent leg here for `SessionError::TmAbsent` to describe, so declaring
    /// one would put an unreachable throw on the boundary. Same call as `LambdaScratch::step_lambda`.
    pub fn tm_program(&self) -> TmProgram {
        self.program.clone()
    }

    /// Advance one δ-step. `false` once the run has halted or hit a cap — `tm_status().run` says which.
    pub fn step_tm(&mut self) -> bool {
        self.cursor.next().is_some()
    }

    /// `source_node` is `None` for every state this renders, because a scratch has no lowering that could
    /// have recorded an owner — which is what "detached" means at §4.5 and why the pane has to announce
    /// it rather than merely show nothing highlighted.
    pub fn tm_state(&self, radius: usize) -> TmState {
        TmState::window(&self.cursor, None, radius)
    }

    /// Cells `from..to` of tape `tape`, in the same materialized coordinates `tm_state` reports.
    ///
    /// **THE ONE SCRATCH METHOD THAT KEEPS ITS `Result`**, and the reason is that its error is
    /// reachable: `SessionError::NoSuchTape` is a caller naming a tape the machine does not have, which
    /// has nothing to do with whether a leg is present. `TmAbsent` is what a scratch cannot produce.
    ///
    /// # Errors
    ///
    /// Returns `Err(SessionError::NoSuchTape)` when `tape` is past the machine's tape count. `from`/`to`
    /// need no guard because `Tape::slice` clamps both.
    pub fn tape_slice(&self, tape: usize, from: usize, to: usize) -> Result<Vec<Symbol>, SessionError> {
        let tapes = self.cursor.tapes();
        let t = tapes.get(tape).ok_or(SessionError::NoSuchTape { tape, tapes: tapes.len() })?;
        Ok(t.slice(from, to))
    }

    /// Extend a capped run's budget. Additive and saturating, like every other cap raise here.
    pub fn raise_tm_cap(&mut self, extra_steps: u64, extra_cells: u64) {
        self.cursor.raise_cap(extra_steps, extra_cells);
    }

    /// Back to step 0 under the build's caps.
    pub fn rewind_tm(&mut self) {
        self.cursor = self.start.cursor();
    }
}

/// `tm_scratch`'s answer: the diagnostics, the scratch, and the run that reads the scratch's value.
///
/// **NOT `Scratched<TmScratch>`, WHICH `lambda_scratch` SHARES.** A λ scratch has no value run to carry, so
/// widening the shared type would put a field on it that is `None` by construction.
pub struct TmScratched {
    pub diagnostics: Vec<Diagnostic>,
    pub scratch: Option<TmScratch>,
    /// `Some` exactly when `scratch` is and the text carried a header. See `TmValueRun`.
    pub value: Option<TmValueRun>,
}

/// The run that reads a headered scratch's value: a second cursor over the scratch's machine, which renders no
/// frame and which nothing but `run` advances.
///
/// **A TYPE OF ITS OWN, AND DECISION 2 IS WHY.** A method that needs a result type does not exist on a scratch
/// rather than existing and declining, and a headerless file has no result type. So the value lives on a handle
/// `tm_scratch` builds only for a file that has one, and `TmScratch` still has no `tm_value`.
///
/// **NO RAISE.** A reduced file's recorded step count is its contract, and `raise_tm_cap` belongs to the scratch,
/// whose cursor this is not.
pub struct TmValueRun {
    cursor: TmCursor<Rc<Machine>>,
    header: tm::TmHeader,
}

impl TmValueRun {
    fn new(machine: Rc<Machine>, header: tm::TmHeader) -> TmValueRun {
        let init = header.init(machine.tapes);
        let cursor = TmCursor::new(machine, &init, tm::run_caps(&header));
        TmValueRun { cursor, header }
    }

    /// Advance up to `budget` steps, then say where the run stands.
    pub fn run(&mut self, budget: u64) -> ValueRun {
        for _ in 0..budget {
            if self.cursor.next().is_none() {
                break;
            }
        }
        ValueRun {
            run: tm_run_status(self.cursor.status()),
            steps: self.cursor.steps_taken(),
            cap: tm::run_caps(&self.header).steps,
        }
    }

    /// The value, once the run has finished: `value_of_run`'s answer, worded for a pane.
    ///
    /// **`DecodeFailure::BudgetExhausted` IS A `Fault`, NOT `Undecodable`,** because it is this tool's limit on a
    /// file that may be perfectly good, the distinction `redextape run` draws with exit 2 against exit 1.
    pub fn value(&self) -> Decoded {
        let Some(status) = self.cursor.status() else { return Decoded::Unfinished };
        match tm::value_of_run(self.cursor.machine(), &self.header, self.cursor.tapes(), self.cursor.state(), status) {
            Ok(v) => decoded_value(&v),
            Err(failure) => self.failure_value(failure),
        }
    }

    /// How `value` words a finished run that has no value.
    ///
    /// **ITS OWN METHOD SO EVERY `RunFailure` CAN BE PINNED, INCLUDING ONE NO TEST HERE RUNS INTO.** Reaching
    /// `MAX_DECODE_NODES` takes a decode far larger than any test machine, for the reason `redextape run`'s test of
    /// the same failure gives before calling its `report_tm_decode` with the error directly; this is that seam's twin.
    fn failure_value(&self, failure: tm::RunFailure) -> Decoded {
        match failure {
            tm::RunFailure::HitCap => {
                let cap = tm::run_caps(&self.header);
                let message = match &self.header.reduction {
                    // THE CELLS TOO, AS `redextape run` SAYS: `run_caps` keeps `TM_DEFAULT_CAPS`' cell cap under a
                    // reduced header, so a run can stop on cells before its recorded steps are spent.
                    Some(r) => format!(
                        "did not halt within the {} steps its header records, or {} tape cells",
                        grouped(r.steps),
                        grouped(cap.cells)
                    ),
                    None => {
                        format!("did not halt within {} steps or {} tape cells", grouped(cap.steps), grouped(cap.cells))
                    }
                };
                Decoded::Fault { message }
            }
            tm::RunFailure::NotAccept(s) => {
                let name = self.cursor.machine().states.get(s as usize).map_or("?", |st| st.name.as_str());
                Decoded::Fault { message: format!("halted in `{name}`, which is not an accept state") }
            }
            tm::RunFailure::Overflow => overflowed_at(self.header.width, FieldFrom::Header),
            tm::RunFailure::Decode(tm::DecodeFailure::Mismatch) => Decoded::Undecodable,
            tm::RunFailure::Decode(tm::DecodeFailure::BudgetExhausted) => Decoded::Fault {
                message: "ran out of decode budget; the value may be fine, and this is the tool's limit".to_owned(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use redextape_core::trace::RxmCap;

    use super::*;

    /// `p` with every field a `SourceMap` supplies emptied — what a scratch of the same machine projects,
    /// since a scratch has no map.
    fn without_map(mut p: TmProgram) -> TmProgram {
        for s in &mut p.states {
            s.instr = None;
        }
        p.listing.clear();
        p.labels.clear();
        p
    }
    use redextape_core::tm::EncodingKind;

    /// From `three_way_oracle.rs`'s `LAMBDA_LIMITATION_DEMOS` — the corpus of programs the λ backend
    /// refuses and the TM backend runs. Copied rather than imported: integration tests are separate
    /// crates and this is a different crate again.
    const LAMBDA_DECLINES: &str = "let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)";

    /// The same fixture `redextape-cli/src/run.rs`'s tests use: 64 levels of self-sharing, 65
    /// allocations, 2^64 logical nodes — small enough to build here, but far too large for
    /// `format_value_capped` to walk within `MAX_PRINT_NODES`. Never fed to the UNCAPPED
    /// `format_value`; every test below drives it through `decoded_value`/`decoded_of`/
    /// `decoded_or_undecodable`, the capped seams.
    fn tiny_but_logically_enormous_dag() -> redextape_core::value::Value {
        use redextape_core::value::Value;
        let mut v = Value::Cons(Rc::new(Value::Nat(1)), Rc::new(Value::Nil));
        for _ in 0..64 {
            let shared = Rc::new(v);
            v = Value::Cons(Rc::clone(&shared), Rc::new(Value::Cons(shared, Rc::new(Value::Nil))));
        }
        v
    }

    #[test]
    fn a_clean_program_compiles_to_a_session_with_no_diagnostics() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
        assert!(c.session.is_some());
    }

    #[test]
    fn a_malformed_program_yields_diagnostics_and_no_session() {
        let c = Session::compile("let x = ;", EncodingKind::Unary);
        assert!(!c.diagnostics.is_empty(), "a parse error must be reported");
        assert!(c.session.is_none(), "no session for a program that does not analyze");
    }

    /// Both legs declining is a NORMAL outcome, not an error. A closure that captures a `let mut` is
    /// refused by the λ backend and runs fine on the TM, and a TM-only session is the correct result
    /// rather than a failure.
    #[test]
    fn a_lambda_limitation_program_still_produces_a_tm_only_session() {
        let c = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary);
        assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
        let s = c.session.expect("the TM leg handles this program");
        assert!(s.lambda.is_err(), "the λ backend declines a closure over a `let mut`");
        assert!(s.tm.is_ok(), "the TM backend does not");
    }

    // --- the λ leg ----------------------------------------------------------------------------

    #[test]
    fn stepping_the_lambda_leg_advances_its_state_and_stops_at_the_end() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let before = s.lambda_state(usize::MAX).expect("λ available").step;
        assert!(s.step_lambda().expect("λ available"), "this program takes at least one step");
        assert!(s.lambda_state(usize::MAX).expect("λ available").step > before);

        while s.step_lambda().unwrap_or(false) {}
        assert!(!s.step_lambda().expect("λ available"), "a finished run keeps reporting false");
    }

    #[test]
    fn a_declined_lambda_leg_reports_why_and_refuses_its_methods() {
        let s = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary).session.expect("TM handles it");
        assert!(!s.lambda_status().available);
        assert!(!s.lambda_status().reason.is_empty(), "the reason is the payload the UI needs");
        assert!(s.lambda_status().node.is_some(), "the refusal names a Core node for the source pane");
        assert_eq!(s.lambda_state(usize::MAX), Err(SessionError::LambdaAbsent), "no state without a leg");
        assert_eq!(s.lambda_tree(0, usize::MAX).err(), Some(SessionError::LambdaAbsent));
    }

    /// `step_lambda() == false` is the SAME answer for three different endings, and only one of them
    /// can be continued. This is the test that `run` tells them apart — without it `raise_lambda_cap`
    /// is API nothing can correctly decide to call.
    #[test]
    fn the_lambda_run_status_separates_finished_from_capped_from_depth_refused() {
        // Running, then Ended.
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.lambda_status().run, Some(RunStatus::Running), "a fresh cursor has not ended");
        while s.step_lambda().expect("λ available") {}
        assert_eq!(s.lambda_status().run, Some(RunStatus::Ended), "a normalized run has ended, not capped");

        // Capped — and raising the cap really does return it to Running.
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        s.cap_lambda_at(1);
        while s.step_lambda().expect("λ available") {}
        assert_eq!(s.lambda_status().run, Some(RunStatus::Capped), "a spent budget is Capped, not Ended");
        s.raise_lambda_cap(1_000_000).expect("λ available");
        assert_eq!(s.lambda_status().run, Some(RunStatus::Running), "continuing is honest here");

        // DepthRefused — a Church numeral is a spine as deep as its value, so two literals that each lower
        // well inside `reduce::MAX_TERM_DEPTH` (3,000) sum to a term the reducer refuses to recurse over. It is
        // NOT `Capped`: raising the cap cannot make a term shallower, and the status must not invite
        // the caller to try.
        let mut s = Session::compile("let x = 1500; x + 1501", EncodingKind::Unary).session.expect("compiles");
        while s.step_lambda().expect("λ available") {}
        assert_eq!(
            s.lambda_status().run,
            Some(RunStatus::DepthRefused),
            "a term past MAX_TERM_DEPTH must not be reported as continuable"
        );
        s.raise_lambda_cap(1_000_000).expect("λ available");
        assert_eq!(
            s.lambda_status().run,
            Some(RunStatus::DepthRefused),
            "and raising the cap must not appear to have helped"
        );
    }

    /// A literal past the print cap must yield a BOUNDED print rather than an unbounded walk. Natively
    /// there is stack enough for either, so this pins the cap's arithmetic, not its safety — the
    /// browser tests are what pin the safety.
    #[test]
    fn a_literal_past_the_print_cap_prints_bounded() {
        let src = format!("let x = {}; x + 1", MAX_PRINT_DEPTH + 200);
        let c = Session::compile(&src, EncodingKind::Unary);
        let s = c.session.expect("a large literal still compiles");
        let st = s.lambda_state(65_536).expect("λ leg present");
        // Depth, not bytes: this term prints small (well under the 65,536-byte budget) and is cut only
        // because it is deeper than `MAX_PRINT_DEPTH` — the exact case `Cut` exists to name.
        assert_eq!(st.cut, Some(lambda::Cut::Depth), "a term deeper than MAX_PRINT_DEPTH must report a depth cut");

        let shallow = Session::compile("let x = 40; x + 1", EncodingKind::Unary).session.expect("compiles");
        let ok = shallow.lambda_state(65_536).expect("λ leg present");
        assert!(ok.cut.is_none(), "a shallow term must still print whole");
    }

    #[test]
    fn the_tm_run_status_separates_running_from_halted() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.tm_status().run, Some(RunStatus::Running));
        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Ended), "a halted machine has ended, not capped");
    }

    /// A declined leg has no run to report on, so `run` is `None` rather than a made-up `Ended`.
    #[test]
    fn a_declined_leg_reports_no_run_status_at_all() {
        let s = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary).session.expect("TM handles it");
        assert_eq!(s.lambda_status().run, None, "there is no λ run to have a status");
        assert_eq!(s.tm_status().run, Some(RunStatus::Running), "the TM leg is unaffected");
    }

    /// `Display` is the ONLY wording JavaScript ever sees — every `throw` from the shell goes through
    /// it — and nothing else in this suite exercises it.
    #[test]
    fn every_session_error_says_what_went_wrong() {
        assert!(SessionError::LambdaAbsent.to_string().contains("lambdaStatus"), "point the caller at the reason");
        assert!(SessionError::TmAbsent.to_string().contains("tmStatus"));
        assert!(SessionError::RxmAbsent.to_string().contains("rxmStatus"));
        let msg = SessionError::NoSuchTape { tape: 9, tapes: 5 }.to_string();
        assert!(msg.contains('9') && msg.contains('5'), "name both the index asked for and the count: {msg}");
    }

    /// `TmDecline::Overflow` is the arm reached when NO width up to the ceiling fits a value — a
    /// counter that runs away is the cheap way there, and it is distinct from `Lower`/`TooLarge`.
    #[test]
    fn a_value_that_fits_no_width_declines_the_tm_leg_as_overflow() {
        let c = Session::compile("let mut n = 1; while n > 0 { n = n + 1; } n", EncodingKind::Unary);
        assert!(c.diagnostics.is_empty(), "the program is well-formed; only the encoding refuses it");
        let s = c.session.expect("a declined TM leg is still a session");
        assert_eq!(s.tm.as_ref().err(), Some(&TmDecline::Overflow), "the encoding, not the lowering, refused");
        let st = s.tm_status();
        assert!(!st.available);
        assert!(st.reason.contains("width"), "the reason must name what overflowed: {}", st.reason);
    }

    /// An available leg reports available with nothing to explain — the other half of the status
    /// contract, which the declining test alone cannot pin.
    #[test]
    fn an_available_lambda_leg_has_no_reason_to_give() {
        let s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let st = s.lambda_status();
        assert!(st.available);
        assert!(st.reason.is_empty());
        assert_eq!(st.node, None);
    }

    #[test]
    fn raising_the_lambda_cap_lets_a_capped_run_continue() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        s.cap_lambda_at(1); // test-only helper
        while s.step_lambda().unwrap_or(false) {}
        let stalled = s.lambda_state(usize::MAX).expect("λ available").step;
        s.raise_lambda_cap(1_000_000).expect("λ available");
        assert!(s.step_lambda().expect("λ available"), "raising the cap must let it proceed");
        assert!(s.lambda_state(usize::MAX).expect("λ available").step > stalled);
    }

    /// THE LOAD-BEARING DISTINCTION OF THIS METHOD. A spent CHUNK budget leaves the run `Running`; only
    /// the cursor's own cap yields `Capped`. Getting it backwards puts a "continue" affordance on a run
    /// that has merely paused, and withholds it from the one run that can actually continue.
    #[test]
    fn a_spent_chunk_budget_is_running_not_capped() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");

        // 3 of the 7 β-steps this program takes.
        assert_eq!(s.run_lambda(3).expect("λ leg is present"), RunStatus::Running);
        assert_eq!(s.lambda_state(1_000_000).expect("present").step, 3, "the chunk ran exactly its budget");

        assert_eq!(s.run_lambda(3).expect("present"), RunStatus::Running);
        assert_eq!(s.run_lambda(3).expect("present"), RunStatus::Ended, "the 7th step ends it mid-chunk");
        assert_eq!(s.lambda_state(1_000_000).expect("present").step, 7);
    }

    /// A budget larger than the run reaches the end in one call, which is the shape a caller uses when it
    /// does not care about progress.
    #[test]
    fn a_budget_larger_than_the_run_ends_it_in_one_call() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Ended);
        assert_eq!(s.lambda_state(1_000_000).expect("present").step, 7);
    }

    /// The cursor's OWN cap is what produces `Capped`, and it must not be confused with a chunk budget
    /// that happens to be the same size.
    #[test]
    fn the_cursors_cap_yields_capped_not_running() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        s.cap_lambda_at(3);
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Capped, "the CURSOR ran out, not the chunk");
    }

    /// A run that has already ended stays ended and takes no further steps, however large the budget.
    #[test]
    fn running_an_ended_cursor_is_a_no_op() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Ended);
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Ended);
        assert_eq!(s.lambda_state(1_000_000).expect("present").step, 7, "no step was taken after the end");
    }

    /// A zero budget is a legitimate call — a caller polling status without advancing — and must not be
    /// mistaken for an ended run.
    #[test]
    fn a_zero_budget_advances_nothing_and_reports_running() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        assert_eq!(s.run_lambda(0).expect("present"), RunStatus::Running);
        assert_eq!(s.lambda_state(1_000_000).expect("present").step, 0);
    }

    /// **A DEPTH REFUSAL MUST SURVIVE `run_lambda` AS ITSELF, NEVER AS `Capped`.** `step_lambda`'s test
    /// cannot see this: `run_lambda` reaches its answer by a different route — one `lambda_run_status`
    /// read of the cursor after the chunk rather than one per step — so folding the two together here
    /// would leave that test green. `Capped` is the only status for which "continue" is an honest offer,
    /// and this is the one run that provably cannot take it.
    #[test]
    fn run_lambda_reports_a_depth_refusal_as_itself_not_as_capped() {
        // A Church numeral is a spine as deep as its value, so two literals that each lower well inside
        // `reduce::MAX_TERM_DEPTH` (3,000) sum to a term the reducer refuses to recurse over.
        let mut s = Session::compile("let x = 1500; x + 1501", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(
            s.run_lambda(1_000_000).expect("λ leg present"),
            RunStatus::DepthRefused,
            "a term past MAX_TERM_DEPTH must not be reported as continuable"
        );

        // And raising the cap must not appear to have helped — extending a budget cannot make a term
        // shallower. `LambdaCursor::raise_cap` refuses to clear the depth latch, and this is that
        // guarantee re-checked at the boundary, through the method a renderer's run loop calls.
        s.raise_lambda_cap(1_000_000).expect("λ available");
        assert_eq!(s.run_lambda(1_000_000).expect("λ leg present"), RunStatus::DepthRefused);
    }

    /// **`Decoded::Undecodable` HAS A FIXTURE**, which the λ and TM `Undecodable` ✅ marks in `Decoded`'s own
    /// reachability table rest on, rather than on argument alone.
    ///
    /// The mechanism is a top-level type neither decoder has an encoding for. `decode_lambda_ty` answers
    /// `None` for `Ty::Fun` and `Ty::Var` — "well-formed but not first-class values, exactly as
    /// `ty::parse_ty` refuses them" — and `tm::decode_tape_ty` bottoms out the same way.
    ///
    /// `|x| x + 1` TYPES AS `Fun([Nat], Nat)` AND BOTH BACKENDS ACCEPT IT, which is what makes it a
    /// fixture rather than a decline: the leg is available, the run reaches its end, and there is simply
    /// nothing in the answer a decoder can read. The availability assertions are load-bearing — against
    /// a program either backend refused, this test would pass while exercising nothing.
    ///
    /// **`Undecodable`, NOT `Unfinished`, AND THAT IS WHY THERE ARE FIVE STATES.** "the run has not
    /// finished" and "it finished and the result is not a recognizable encoding" are different facts
    /// about the program, and a UI that renders one blank field for both is wrong about one of them.
    #[test]
    fn a_function_valued_program_decodes_as_undecodable_on_both_legs() {
        let mut s = Session::compile("|x| x + 1", EncodingKind::Unary).session.expect("compiles");
        assert!(matches!(s.ty, redextape_core::ty::Ty::Fun(..)), "the fixture's top-level type is {:?}", s.ty);

        assert!(s.lambda_status().available, "the λ backend lowers this — against a decline this proves nothing");
        assert_eq!(
            s.run_lambda(1_000_000).expect("λ leg present"),
            RunStatus::Ended,
            "and reduces it to a normal form"
        );
        assert_eq!(s.lambda_value(), Ok(Decoded::Undecodable), "a normal form of a function type decodes to nothing");

        assert!(s.tm_status().available, "the TM backend lowers and runs it too");
        assert_eq!(s.tm_value(), Ok(Decoded::Undecodable), "and its halted tapes decode to nothing either");
    }

    /// An absent λ leg throws rather than aborting, the same as every other λ method.
    #[test]
    fn run_lambda_on_an_absent_leg_is_an_error() {
        let c = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary);
        let mut s = c.session.expect("the TM leg handles this program");
        assert_eq!(s.run_lambda(10), Err(SessionError::LambdaAbsent));
    }

    const FACT3: &str = "fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } } fact(3)";

    fn tree(at: &TreeAt) -> &LambdaTree {
        match &at.answer {
            TreeAnswer::Tree(t) => t,
            TreeAnswer::Refused { nodes } => panic!("refused a {nodes}-node term"),
        }
    }

    /// A past step is rebuilt, not approximated: stepping 600 then asking for 300 answers exactly the
    /// tree a session stepped straight to 300 answers — across a checkpoint boundary, so by replay.
    #[test]
    fn a_tree_for_a_past_step_is_the_tree_that_step_had() {
        let mut far = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        for _ in 0..600 {
            assert!(far.step_lambda().expect("λ available"));
        }
        let mut near = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        for _ in 0..300 {
            assert!(near.step_lambda().expect("λ available"));
        }
        let past = far.lambda_tree(300, usize::MAX).expect("λ available");
        let live = near.lambda_tree(300, usize::MAX).expect("λ available");
        assert_eq!((past.step, &past.answer), (300, &live.answer));
    }

    /// `run_lambda` advances through the same checkpointed step as `step_lambda`, so a run driven in
    /// chunks rebuilds its past steps too.
    #[test]
    fn a_chunked_run_rebuilds_its_past_steps_too() {
        let mut chunked = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        assert_eq!(chunked.run_lambda(700).expect("λ available"), RunStatus::Running);
        let mut stepped = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        for _ in 0..513 {
            assert!(stepped.step_lambda().expect("λ available"));
        }
        assert_eq!(
            chunked.lambda_tree(513, usize::MAX).expect("λ available").answer,
            stepped.lambda_tree(513, usize::MAX).expect("λ available").answer
        );
    }

    /// Both ways a λ leg advances take checkpoints — `step_lambda` one step at a time and `run_lambda`
    /// in chunks — which no answer-comparing test can see, because a missed checkpoint only costs replay.
    #[test]
    fn both_advance_paths_take_checkpoints() {
        let mut s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.run_lambda(300).expect("λ available"), RunStatus::Running);
        for _ in 0..300 {
            assert!(s.step_lambda().expect("λ available"));
        }
        let leg = s.lambda.as_ref().expect("λ available");
        assert_eq!(leg.marks.saved_steps(), vec![0, 256, 512]);
    }

    /// A step the run has not reached is clamped to where it has, and the answer says which step it is.
    #[test]
    fn a_tree_past_the_live_step_answers_the_live_step() {
        let mut s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        for _ in 0..10 {
            assert!(s.step_lambda().expect("λ available"));
        }
        assert_eq!(
            s.lambda_tree(20, usize::MAX).expect("λ available").step,
            10,
            "a step inside the run, not yet reached"
        );
        assert_eq!(s.lambda_tree(1_000_000, usize::MAX).expect("λ available").step, 10, "a step past the run's end");
    }

    /// Step 0 carries `node_to_lambda`'s links; every later step carries exactly its owner tags — the tree
    /// built with no links at all. Checked at every step of the run, because a step-0 path stops resolving
    /// once the root redex is contracted, and a sabotage that leaked the links past step 0 shows only
    /// at a step where some path still lands.
    #[test]
    fn only_step_zero_carries_the_path_links() {
        let mut s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        let zero = s.lambda_tree(0, usize::MAX).expect("λ available");
        let placed: std::collections::BTreeSet<_> = s.map.node_to_lambda.keys().copied().collect();
        let linked: std::collections::BTreeSet<_> = tree(&zero).link.iter().copied().collect();
        assert!(placed.iter().all(|id| linked.contains(id)), "every construct the map places links at step 0");
        let mut k = 0;
        while s.step_lambda().expect("λ available") {
            k += 1;
            let leg = s.lambda.as_ref().expect("λ available");
            let tags_only = LambdaTree::build(leg.cursor.term(), leg.cursor.last_redex(), &BTreeMap::new(), usize::MAX);
            assert_eq!(s.lambda_tree(k, usize::MAX).expect("λ available").answer, tags_only, "step {k}");
        }
    }

    /// A cap raised after a checkpoint was taken does not strand it: the replay lifts the clone's cap.
    #[test]
    fn a_raised_cap_does_not_strand_a_checkpoint() {
        let mut s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        s.cap_lambda_at(3);
        while s.step_lambda().expect("λ available") {}
        s.raise_lambda_cap(1_000_000).expect("λ available");
        for _ in 0..20 {
            assert!(s.step_lambda().expect("λ available"));
        }
        assert_eq!(s.lambda_tree(15, usize::MAX).expect("λ available").step, 15);
    }

    /// FACT3 capped at 600 and stepped to its cap, which holds checkpoints at 0, 256 and 512.
    fn fact3_at_its_600_cap() -> Session {
        let mut s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        s.cap_lambda_at(600);
        while s.step_lambda().expect("λ available") {}
        s
    }

    fn saved_and_floor(s: &Session) -> (Vec<u64>, u64) {
        let marks = &s.lambda.as_ref().expect("λ available").marks;
        (marks.saved_steps(), marks.floor())
    }

    /// FACT3 stepped 50 past its 600 cap raised by 100, handed to `between`, rewound, and recorded again beside a
    /// fresh build capped at 600: the two record alike, and a tree below anything `between` forgot matches.
    fn rewound_and_recorded_again(between: impl FnOnce(&mut Session)) -> Session {
        let mut s = fact3_at_its_600_cap();
        s.raise_lambda_cap(100).expect("λ available");
        for _ in 0..50 {
            assert!(s.step_lambda().expect("λ available"));
        }
        between(&mut s);
        s.rewind_lambda().expect("λ available");
        assert_eq!(saved_and_floor(&s), (vec![0], 0));
        let mut fresh = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        fresh.cap_lambda_at(600);
        let frame = |s: &Session| s.lambda_state(512).expect("λ available");
        let step = |s: &mut Session| s.step_lambda().expect("λ available");
        let (a, b) = (frames_to_end(&mut s, frame, step), frames_to_end(&mut fresh, frame, step));
        assert_eq!(a.len(), 601);
        assert_eq!(a, b);
        assert_eq!(saved_and_floor(&s), saved_and_floor(&fresh));
        assert_eq!(s.lambda_status(), fresh.lambda_status());
        let (x, y) = (s.lambda_tree(300, usize::MAX), fresh.lambda_tree(300, usize::MAX));
        let (x, y) = (x.expect("λ available"), y.expect("λ available"));
        assert_eq!((x.step, &x.answer), (300, &y.answer));
        s
    }

    #[test]
    fn forget_lambda_before_keeps_step_zero_and_from_the_last_at_or_before() {
        let mut s = fact3_at_its_600_cap();
        s.forget_lambda_before(520).expect("λ available");
        assert_eq!(saved_and_floor(&s), (vec![0, 512], 512));
    }

    /// No checkpoint a step from the floor on needs is gone: each tree there is the one a session that forgot
    /// nothing builds.
    #[test]
    fn a_tree_from_the_floor_on_is_the_one_built_without_forgetting() {
        let mut s = fact3_at_its_600_cap();
        s.forget_lambda_before(520).expect("λ available");
        let whole = fact3_at_its_600_cap();
        for step in [512, 520, 599, 600] {
            let (a, b) = (s.lambda_tree(step, usize::MAX), whole.lambda_tree(step, usize::MAX));
            let (a, b) = (a.expect("λ available"), b.expect("λ available"));
            assert_eq!((a.step, &a.answer), (step, &b.answer), "step {step}");
        }
    }

    /// A step after 0 and before the floor is answered at the floor, under the floor's number, rather than by a
    /// replay from step 0; step 0 keeps its checkpoint and answers itself.
    #[test]
    fn a_tree_before_the_floor_is_answered_at_the_floor() {
        let mut s = fact3_at_its_600_cap();
        s.forget_lambda_before(520).expect("λ available");
        let at = |step| s.lambda_tree(step, usize::MAX).expect("λ available");
        let (before, floor) = (at(300), at(512));
        assert_eq!((before.step, &before.answer), (512, &floor.answer));
        assert_eq!(at(0).step, 0);
    }

    /// A rewind after forgetting drops the raised cap and puts the floor back to 0, and the run it records again
    /// matches a fresh build's, below the old floor too.
    #[test]
    fn a_rewind_after_forgetting_records_what_a_fresh_build_does() {
        rewound_and_recorded_again(|s| {
            s.forget_lambda_before(520).expect("λ available");
            assert_eq!(saved_and_floor(s), (vec![0, 512], 512));
        });
    }

    #[test]
    fn a_tree_over_budget_is_refused_with_its_size() {
        let s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        let at = s.lambda_tree(0, 1).expect("λ available");
        assert!(matches!(at.answer, TreeAnswer::Refused { nodes } if nodes > 1), "{:?}", at.answer);
        assert_eq!(
            Session::compile(LAMBDA_DECLINES, EncodingKind::Unary).session.expect("TM").lambda_tree(0, 1).err(),
            Some(SessionError::LambdaAbsent)
        );
    }

    #[test]
    fn a_scratch_tree_clamps_and_carries_no_links() {
        let mut sc = lambda_scratch("(\\x. x x) ((\\y. y) (\\z. z))").scratch.expect("parses");
        assert!(sc.step_lambda());
        let at = sc.lambda_tree(99, usize::MAX);
        assert_eq!(at.step, 1);
        assert!(tree(&at).link.iter().all(|&l| l == redextape_core::viewmodel::tree::NO_LINK));
    }

    // --- the rewind ---------------------------------------------------------------------------

    /// Every frame `step` takes `s` through from where it stands to its end, its first frame included: what a
    /// view records of a leg.
    fn frames_to_end<S, F>(s: &mut S, frame: impl Fn(&S) -> F, step: impl Fn(&mut S) -> bool) -> Vec<F> {
        let mut out = vec![frame(s)];
        while step(s) {
            out.push(frame(s));
        }
        out
    }

    /// The rewind drops a raised cap, the step cap or the cells cap: the leg records what a fresh build does, to the
    /// cap compile ran under. `[1, 2, 3]` reaches 40 cells long before the step cap, so there the cells cap stops it.
    #[test]
    fn a_rewound_tm_leg_records_what_a_fresh_one_does() {
        let by_steps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let by_cells = tm::TmCaps { steps: tm::TM_DEFAULT_CAPS.steps, cells: 40 };
        for (caps, (extra_steps, extra_cells), frames) in [(by_steps, (5, 0), 11), (by_cells, (0, 1), 224)] {
            let compile = || {
                Session::compile_with_caps("[1, 2, 3]", EncodingKind::Unary, None, caps, tm::rxm::DEFAULT_CAPS)
                    .session
                    .expect("compiles")
            };
            let mut s = compile();
            while s.step_tm().expect("TM available") {}
            s.raise_tm_cap(extra_steps, extra_cells).expect("TM available");
            for _ in 0..3 {
                assert!(s.step_tm().expect("TM available"), "{caps:?}");
            }
            s.rewind_tm().expect("TM available");
            let mut fresh = compile();
            let frame = |s: &Session| s.tm_state(40).expect("TM available");
            let step = |s: &mut Session| s.step_tm().expect("TM available");
            let (a, b) = (frames_to_end(&mut s, frame, step), frames_to_end(&mut fresh, frame, step));
            assert_eq!(a.len(), frames, "{caps:?}");
            assert_eq!(a, b, "{caps:?}");
            assert_eq!(s.tm_status(), fresh.tm_status(), "{caps:?}");
        }
    }

    /// A TM copy's rewind goes back to the caps it was built with, as the session's goes back to compile's, a raised
    /// step cap and a raised cells cap alike. The machine takes a new cell at every step, so either cap of 3 stops it.
    #[test]
    fn a_rewound_tm_copy_records_what_a_fresh_one_does() {
        let spin = "tapes 1\nstart go\n\nstate go:\n  [*] -> write [*], move [R], goto go\n";
        let by_steps = tm::TmCaps { steps: 3, cells: tm::TM_DEFAULT_CAPS.cells };
        let by_cells = tm::TmCaps { steps: tm::TM_DEFAULT_CAPS.steps, cells: 3 };
        for (caps, (extra_steps, extra_cells)) in [(by_steps, (4, 0)), (by_cells, (0, 4))] {
            let build = || tm_scratch_with_caps(spin, caps).scratch.expect("parses");
            let mut sc = build();
            while sc.step_tm() {}
            sc.raise_tm_cap(extra_steps, extra_cells);
            assert!(sc.step_tm(), "{caps:?}");
            sc.rewind_tm();
            let mut fresh = build();
            let frame = |s: &TmScratch| s.tm_state(40);
            let (a, b) = (
                frames_to_end(&mut sc, frame, TmScratch::step_tm),
                frames_to_end(&mut fresh, frame, TmScratch::step_tm),
            );
            assert_eq!(a.len(), 4, "{caps:?}");
            assert_eq!(a, b, "{caps:?}");
            assert_eq!(sc.tm_status(), fresh.tm_status(), "{caps:?}");
        }
    }

    /// The rxm leg's rewind drops a raised cap too, and records what a fresh build does.
    #[test]
    fn a_rewound_rxm_leg_records_what_a_fresh_one_does() {
        let caps = tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS };
        let compile = || {
            Session::compile_with_caps("[1, 2, 3]", EncodingKind::Unary, None, tm::TM_DEFAULT_CAPS, caps)
                .session
                .expect("compiles")
        };
        let mut s = compile();
        while s.step_rxm().expect("rxm available") {}
        s.raise_rxm_cap(5).expect("rxm available");
        assert!(s.step_rxm().expect("rxm available"));
        s.rewind_rxm().expect("rxm available");
        let mut fresh = compile();
        let frame = |s: &Session| s.rxm_state(RXM_WHOLE).expect("rxm available");
        let step = |s: &mut Session| s.step_rxm().expect("rxm available");
        let (a, b) = (frames_to_end(&mut s, frame, step), frames_to_end(&mut fresh, frame, step));
        assert_eq!(a.len(), 4);
        assert_eq!(a, b);
        assert_eq!(s.rxm_status(), fresh.rxm_status());
        assert_eq!(s.rxm_value(), fresh.rxm_value());
    }

    /// The rxm rewind leaves `end` as compile's run left it (spec §5.4): a run that halted keeps its value while the
    /// cursor records from step 0 again, as a fresh build's does.
    #[test]
    fn a_rewound_rxm_leg_keeps_the_value_compile_s_run_ended_with() {
        let compile = || Session::compile("[1, 2, 3]", EncodingKind::Unary).session.expect("compiles");
        let mut s = compile();
        assert!(s.step_rxm().expect("rxm available"));
        s.rewind_rxm().expect("rxm available");
        assert_eq!(s.rxm_state(RXM_WHOLE).expect("rxm available").step, 0);
        let value = Ok(Decoded::Value { text: "[1, 2, 3]".to_string() });
        assert_eq!(s.rxm_value(), value);
        assert_eq!(compile().rxm_value(), value);
    }

    /// The rxm leg's twin of the TM leg's raised-cap length: once a raised cap carries the cursor to its end, a
    /// halt or a fault, `total_steps` is that run's length, the count an uncapped compile reports, beside the value
    /// read off it.
    #[test]
    fn an_rxm_run_carried_to_a_halt_by_a_raised_cap_reports_its_own_length() {
        for src in ["[1, 2, 3]", "head(tail(tail(tail([1, 2, 3]))))"] {
            let whole = Session::compile(src, EncodingKind::Unary).session.expect("compiles");
            let caps = tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS };
            let mut s = Session::compile_with_caps(src, EncodingKind::Unary, None, tm::TM_DEFAULT_CAPS, caps)
                .session
                .expect("compiles");
            assert_eq!(s.rxm_status().total_steps, Some(3), "the premise: compile's run stopped at the cap: {src}");

            while s.step_rxm().expect("rxm available") {}
            s.raise_rxm_cap(1_000).expect("rxm available");
            while s.step_rxm().expect("rxm available") {}
            assert_eq!(s.rxm_status().run, Some(RunStatus::Ended), "{src}");
            assert_eq!(s.rxm_value(), whole.rxm_value(), "the premise: the cursor ended as compile's run did: {src}");
            assert!(whole.rxm_status().total_steps > Some(3), "the premise: the whole run outlasts the cap: {src}");
            assert_eq!(s.rxm_status().total_steps, whole.rxm_status().total_steps, "{src}");
        }
        let faulted = Session::compile("head(tail(tail(tail([1, 2, 3]))))", EncodingKind::Unary).session;
        let value = faulted.expect("compiles").rxm_value();
        assert!(matches!(value, Ok(Decoded::Fault { .. })), "the premise: the second program faults: {value:?}");
    }

    /// The rxm leg's twin of the TM leg's raised cap that stops short again: `total_steps` is how far the run has
    /// gone, at the new cap or mid-recording, and `compile`'s count again once rewound.
    #[test]
    fn an_rxm_run_a_raised_cap_stops_short_again_reports_how_far_it_has_gone() {
        for src in ["[1, 2, 3]", "head(tail(tail(tail([1, 2, 3]))))"] {
            let whole = Session::compile(src, EncodingKind::Unary).session.expect("compiles").rxm_status();
            let caps = tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS };
            let mut s = Session::compile_with_caps(src, EncodingKind::Unary, None, tm::TM_DEFAULT_CAPS, caps)
                .session
                .expect("compiles");
            assert!(whole.total_steps > Some(6), "the premise: no raise below reaches the run's end: {src}");

            while s.step_rxm().expect("rxm available") {}
            s.raise_rxm_cap(2).expect("rxm available");
            while s.step_rxm().expect("rxm available") {}
            let st = s.rxm_status();
            assert_eq!((st.run, st.cap), (Some(RunStatus::Capped), Some(RxmCap::Steps)), "{src}");
            assert_eq!(st.total_steps, Some(5), "stopped at the raised cap: {src}");

            s.raise_rxm_cap(2).expect("rxm available");
            assert!(s.step_rxm().expect("rxm available"), "the premise: one step short of the new cap: {src}");
            assert_eq!(s.rxm_status().total_steps, Some(6), "mid-recording: {src}");

            s.rewind_rxm().expect("rxm available");
            assert_eq!(s.rxm_status().total_steps, Some(3), "rewound: {src}");
        }
    }

    /// An rxm copy's rewind goes back to the caps it was built with.
    #[test]
    fn a_rewound_rxm_copy_records_what_a_fresh_one_does() {
        let text =
            Session::compile("[1, 2, 3]", EncodingKind::Unary).session.expect("compiles").rxm_text().expect("rxm");
        let caps = tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS };
        let build = || rxm_scratch_with_caps(&text, caps).scratch.expect("builds");
        let mut sc = build();
        while sc.step_rxm() {}
        sc.raise_rxm_cap(5);
        assert!(sc.step_rxm());
        sc.rewind_rxm();
        let mut fresh = build();
        let frame = |s: &RxmScratch| s.rxm_state(RXM_WHOLE);
        let (a, b) = (
            frames_to_end(&mut sc, frame, RxmScratch::step_rxm),
            frames_to_end(&mut fresh, frame, RxmScratch::step_rxm),
        );
        assert_eq!(a.len(), 4);
        assert_eq!(a, b);
        assert_eq!(sc.rxm_status(), fresh.rxm_status());
        assert_eq!(sc.rxm_value(), fresh.rxm_value());
    }

    /// The λ rewind drops the raised cap and every checkpoint past step 0, and the run it records again takes
    /// the same checkpoints a fresh one does: its past steps rebuild alike.
    #[test]
    fn a_rewound_lambda_leg_records_what_a_fresh_one_does() {
        let s = rewound_and_recorded_again(|s| assert_eq!(saved_and_floor(s), (vec![0, 256, 512], 0)));
        assert_eq!(saved_and_floor(&s).0, vec![0, 256, 512], "the run recorded again takes its checkpoints again");
    }

    /// FACT3's step-0 λ text, which a copy made at step 0 is built from.
    fn fact3_lambda_text() -> String {
        Session::compile(FACT3, EncodingKind::Unary)
            .session
            .expect("compiles")
            .lambda_state(usize::MAX)
            .expect("λ")
            .text
    }

    /// A λ copy's rewind drops its raised cap and its later checkpoints, as the session's does, and the run it
    /// records again takes the same checkpoints a fresh one does.
    #[test]
    fn a_rewound_lambda_copy_records_what_a_fresh_one_does() {
        let text = fact3_lambda_text();
        let build = || {
            let mut sc = lambda_scratch(&text).scratch.expect("parses");
            sc.cap_lambda_at(600);
            sc
        };
        let mut sc = build();
        while sc.step_lambda() {}
        sc.raise_lambda_cap(100);
        assert!(sc.step_lambda());
        sc.rewind_lambda();
        let saved = |s: &LambdaScratch| s.lambda.marks.saved_steps();
        assert_eq!(saved(&sc), vec![0]);
        let mut fresh = build();
        let frame = |s: &LambdaScratch| s.lambda_state(512);
        let (a, b) = (
            frames_to_end(&mut sc, frame, LambdaScratch::step_lambda),
            frames_to_end(&mut fresh, frame, LambdaScratch::step_lambda),
        );
        assert_eq!(a.len(), 601);
        assert_eq!(a, b);
        assert_eq!(saved(&sc), vec![0, 256, 512], "the run recorded again takes its checkpoints again");
        assert_eq!(saved(&sc), saved(&fresh));
        assert_eq!(sc.lambda_status(), fresh.lambda_status());
    }

    /// A copy forked at a step is built from that step's term, so its first step is that term and its rewind goes
    /// back there, not to the program's step 0 (spec §5.4).
    #[test]
    fn a_rewound_lambda_copy_forked_at_a_step_starts_at_that_step() {
        let text = fact3_lambda_text();
        let fork = || lambda_scratch_at(&text, 300, usize::MAX);
        let forked = fork();
        let at = forked.text.expect("the step-300 term prints whole");
        let mut sc = forked.scratch.expect("the step-300 term reparses");
        for _ in 0..40 {
            assert!(sc.step_lambda());
        }
        sc.rewind_lambda();
        let first = sc.lambda_state(usize::MAX);
        assert_eq!((first.step, first.text), (0, at));
        let mut fresh = fork().scratch.expect("the step-300 term reparses");
        let frame = |s: &LambdaScratch| s.lambda_state(512);
        let (a, b) = (
            frames_to_end(&mut sc, frame, LambdaScratch::step_lambda),
            frames_to_end(&mut fresh, frame, LambdaScratch::step_lambda),
        );
        assert_eq!(a, b);
        assert_eq!(sc.lambda_status(), fresh.lambda_status());
    }

    /// An absent leg has no cursor to rewind: each rewind answers its leg's `Absent`, as `step_*` does, and so
    /// does each question about how compile's run of the leg ended.
    #[test]
    fn a_rewind_or_compile_capped_on_an_absent_leg_is_an_error() {
        let mut s = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary).session.expect("the TM leg handles it");
        assert_eq!(s.rewind_lambda(), Err(SessionError::LambdaAbsent));
        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let mut s = Session::compile(&src, EncodingKind::Unary).session.expect("a declined leg is still a session");
        assert_eq!(s.rewind_tm(), Err(SessionError::TmAbsent));
        assert_eq!(s.rewind_rxm(), Err(SessionError::RxmAbsent));
        assert_eq!(s.tm_compile_capped(), Err(SessionError::TmAbsent));
        assert_eq!(s.rxm_compile_capped(), Err(SessionError::RxmAbsent));
    }

    /// A TM run `compile` stopped at a cap, the step cap or the cells cap, reached no final configuration, so its
    /// `total_steps` is where it stopped rather than the run's length; the same program under the default caps halts.
    #[test]
    fn a_capped_tm_compile_says_so() {
        let by_steps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let by_cells = tm::TmCaps { steps: tm::TM_DEFAULT_CAPS.steps, cells: 40 };
        for caps in [by_steps, by_cells] {
            let s = Session::compile_with_caps("[1, 2, 3]", EncodingKind::Unary, None, caps, tm::rxm::DEFAULT_CAPS)
                .session
                .expect("compiles");
            assert_eq!(s.tm_compile_capped(), Ok(true), "{caps:?}");
        }
        let s = Session::compile("[1, 2, 3]", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.tm_compile_capped(), Ok(false));
    }

    /// Of the rxm run's ends, only the step cap is one a raise resumes, so only it makes `total_steps` a cap rather
    /// than the run's length. A halt is not capped, and neither is the stack, heap or memory cap each of
    /// `hard_cap_cases` stops at.
    #[test]
    fn a_step_capped_rxm_compile_says_so_and_no_other_cap_does() {
        let d = tm::rxm::DEFAULT_CAPS;
        assert_eq!(compile_rxm_capped("[1, 2, 3]", tm::rxm::Caps { steps: 3, ..d }).rxm_compile_capped(), Ok(true));
        assert_eq!(compile_rxm_capped("[1, 2, 3]", d).rxm_compile_capped(), Ok(false));
        for (src, caps, cap) in hard_cap_cases() {
            let s = compile_rxm_capped(src, caps);
            let end = s.rxm.as_ref().map(|leg| &leg.end);
            assert!(
                matches!(end, Ok(RxmEnd::Capped(c)) if *c == cap),
                "{cap:?}: the premise, compile's run stopped there"
            );
            assert_eq!(s.rxm_compile_capped(), Ok(false), "{cap:?}");
        }
    }

    // --- the λ scratchpad ------------------------------------------------------------------------

    #[test]
    fn a_lambda_scratch_parses_text_and_reduces_it() {
        let made = lambda_scratch("(\\x. x) (\\y. y)");
        assert!(made.diagnostics.is_empty(), "{:?}", made.diagnostics);
        let mut sc = made.scratch.expect("a well-formed term yields a scratch");

        let st = sc.lambda_status();
        assert!(st.available, "a scratch that exists has its leg");
        assert!(st.reason.is_empty(), "and nothing to explain");
        assert_eq!(st.node, None, "no lowering refused anything, so no node is named");
        assert_eq!(st.run, Some(RunStatus::Running), "a fresh cursor has not ended");

        assert_eq!(sc.lambda_state(usize::MAX).step, 0);
        assert!(sc.step_lambda(), "this term takes a step");
        assert!(!sc.step_lambda(), "and exactly one");
        assert_eq!(sc.lambda_status().run, Some(RunStatus::Ended));
        assert_eq!(sc.lambda_state(usize::MAX).text, "λy. y", "the identity applied to the identity");
    }

    /// **THE FIXTURE FOR DETACH, ASSERTED HERE WHERE IT IS CHEAP.** Detaching a source-derived λ pane
    /// seeds a `LambdaScratch` with that pane's current TEXT (design §4.3), so the scratch's whole
    /// value depends on the round trip: `print_lambda` -> `parse_lambda` -> the same reduction.
    ///
    /// **IT IS ALSO WHAT PINS THE CAP.** `lambda_scratch` hands `LambdaCursor::new` the same
    /// `MAX_REDUCTION_STEPS` `compile_with_caps` does; a different constant here would show up as the
    /// same term reaching `Capped` in one pane and `Ended` in another. Seven β-steps to Church 42 is
    /// the figure `the_reference_program_produces_the_figures_the_browser_test_pins` owns for the
    /// session path, and this asserts the scratch path reaches it identically.
    ///
    /// The binder is REPRINTED AS `x0`, not `x`: `print_lambda` renames so no binder shadows an
    /// enclosing one, and `λf. λx.` re-prints from the reparsed term with the hint already taken. That
    /// is the text form's documented behaviour, not a defect, so the assertion is on the applications
    /// rather than on the binder spelling.
    #[test]
    fn a_scratch_seeded_from_a_sessions_own_lambda_text_reduces_identically() {
        let s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let text = s.lambda_state(usize::MAX).expect("λ available").text;

        let made = lambda_scratch(&text);
        assert!(made.diagnostics.is_empty(), "a printed term must reparse: {:?}", made.diagnostics);
        let mut sc = made.scratch.expect("a printed term must reparse");

        let mut beta = 0u64;
        while sc.step_lambda() {
            beta += 1;
        }
        assert_eq!(beta, 7, "β step count must match the session leg the text came from");
        assert_eq!(sc.lambda_status().run, Some(RunStatus::Ended));

        let nf = sc.lambda_state(usize::MAX).text;
        assert!(nf.starts_with("λf. λx0. f "), "the normal form is Church 42, got {nf:?}");
        assert_eq!(nf.matches("f (").count() + 1, 42, "Church 42 applies `f` 42 times, got {nf:?}");
    }

    /// Text that does not parse is diagnostics and no scratch — the "the parser refused" case, which is
    /// NOT `compile`'s "a backend declined" case. There is no backend here to decline.
    #[test]
    fn unparseable_lambda_text_yields_diagnostics_and_no_scratch() {
        let made = lambda_scratch("(\\x.");
        assert!(!made.diagnostics.is_empty(), "an unterminated abstraction must be reported");
        assert!(made.scratch.is_none(), "and must not yield a scratch to step");

        // Trailing input is the OTHER `None` producer in `parse_lambda`, and it is the one a user
        // typing into a pane actually hits — a second term pasted after the first.
        let trailing = lambda_scratch("(\\x. x) )");
        assert!(!trailing.diagnostics.is_empty());
        assert!(trailing.scratch.is_none());
    }

    /// `runLambda`'s chunk/cap distinction has to hold on a scratch too, and it is the same shared loop
    /// — so this is a check that the scratch goes through it, not a re-test of the loop.
    ///
    /// THE DIVERGENT TERM IS ω = `(λx. x x) (λx. x x)`, which β-reduces to itself forever. A spent
    /// CHUNK leaves it `Running`; only the cursor's own cap yields `Capped`, which `cap_lambda_at`
    /// reaches without spending `MAX_REDUCTION_STEPS`' five million steps.
    #[test]
    fn a_scratch_separates_a_spent_chunk_from_a_spent_cap() {
        let mut sc = lambda_scratch("(\\x. x x) (\\x. x x)").scratch.expect("omega parses");
        assert_eq!(sc.run_lambda(3), RunStatus::Running, "a spent chunk budget has not capped anything");
        assert_eq!(sc.lambda_state(usize::MAX).step, 3, "the chunk ran exactly its budget");

        sc.cap_lambda_at(2);
        assert_eq!(sc.run_lambda(1_000_000), RunStatus::Capped, "the CURSOR ran out, not the chunk");
        sc.raise_lambda_cap(5);
        assert_eq!(sc.lambda_status().run, Some(RunStatus::Running), "continuing is honest here");
        assert!(sc.step_lambda(), "and the raise really does let it proceed");
    }

    #[test]
    fn the_lambda_tree_on_a_scratch_refuses_a_budget_it_cannot_meet() {
        let sc = lambda_scratch("(\\x. x) (\\y. y)").scratch.expect("parses");
        assert!(matches!(sc.lambda_tree(0, 1).answer, TreeAnswer::Refused { .. }), "a 1-node budget must refuse");
        assert!(matches!(sc.lambda_tree(0, usize::MAX).answer, TreeAnswer::Tree(_)));
    }

    // --- the fork -------------------------------------------------------------------------------

    #[test]
    fn lambda_scratch_at_step_zero_keeps_the_text_it_was_given() {
        // Nothing is replayed at step 0, so the text that built the scratch is the caller's own: spelled
        // with `\`, with parentheses the printer does not write, a line break and a trailing space, and
        // answered as given. The printer's spelling of it is what someone typing into a copy would find
        // their text replaced with each time a build is answered.
        let src = "(\\x. (x))\n  (\\y. y) ";
        let out = lambda_scratch_at(src, 0, 65_536);
        assert!(out.diagnostics.is_empty());
        assert_eq!(out.text.as_deref(), Some(src));
        // And the scratch holds that text's term at its step 0, which the printer spells its own way.
        let state = out.scratch.expect("a scratch for a term that parsed").lambda_state(65_536);
        assert_eq!(state.step, 0);
        assert_eq!(state.text, "(λx. x) (λy. y)");
    }

    #[test]
    fn lambda_scratch_at_step_zero_keeps_a_text_up_to_the_budget_and_prints_a_longer_one() {
        // Text padded with spaces, whose term prints well inside the budget either way. At the budget's
        // own length it is answered as given; one byte longer, with the print, as every later step is.
        let at = format!("\\x. x{}", " ".repeat(59));
        assert_eq!(at.len(), 64);
        assert_eq!(lambda_scratch_at(&at, 0, 64).text.as_deref(), Some(at.as_str()));
        let over = format!("{at} ");
        let out = lambda_scratch_at(&over, 0, 64);
        assert!(out.scratch.is_some());
        assert_eq!(out.text.as_deref(), Some("λx. x"));
    }

    #[test]
    fn lambda_scratch_at_step_zero_refuses_a_text_whose_print_is_cut() {
        // The cut's refusal comes before a text is answered as given: these 4 bytes fit a 5-byte budget,
        // and the print of their term, `λx. x`, does not.
        let out = lambda_scratch_at("\\x.x", 0, 5);
        assert!(out.scratch.is_none());
        assert!(out.text.is_none());
        assert!(out.diagnostics[0].message.contains("too large to copy"));
    }

    #[test]
    fn lambda_scratch_at_replays_to_the_requested_step() {
        // One β-step of `(\x. x) (\y. y)` is `\y. y`, and the scratch that comes back must be at ITS
        // step 0 holding that term — not at step 1 of the original.
        let out = lambda_scratch_at("(\\x. x) (\\y. y)", 1, 65_536);
        assert_eq!(out.text.as_deref(), Some("λy. y"));
        let scratch = out.scratch.expect("a scratch for a term that parsed");
        assert_eq!(scratch.lambda_state(65_536).step, 0, "the fork's step 0 is the term forked");
    }

    #[test]
    fn lambda_scratch_at_clamps_a_step_past_the_end() {
        // `step` is what a pane was showing, and a history can outlive nothing — asking for step 500
        // of a 1-step reduction must still answer the term the reduction actually ended on.
        //
        // THIS DOES NOT PIN THE REPLAY LOOP'S `break`. `LambdaCursor::next` latches permanently once
        // ended (`trace.rs`: `self.status.is_some()` short-circuits every call after the first `None`),
        // so `step_lambda` answers `false` forever past the end — looping the full 500 iterations and
        // breaking out early reach bit-identical state, which is why deleting the `break` kills nothing
        // here. What this genuinely pins is that `lambda_scratch_at` survives a step far past the
        // reduction's length and reports the right term, rather than panicking or spinning.
        let out = lambda_scratch_at("(\\x. x) (\\y. y)", 500, 65_536);
        assert_eq!(out.text.as_deref(), Some("λy. y"));
    }

    #[test]
    fn lambda_scratch_at_refuses_unparseable_text() {
        let out = lambda_scratch_at("(\\x.", 0, 65_536);
        assert!(out.scratch.is_none());
        assert!(out.text.is_none(), "no string built a scratch, so there is no string to report");
        assert!(!out.diagnostics.is_empty());
    }

    #[test]
    fn lambda_scratch_at_refuses_a_term_over_budget() {
        // Design §4.1's moved refusal: a term that does not fit the print budget yields a CUT, and a
        // cut is a prefix that will not parse (or worse, parses to a different term). A tiny budget
        // reproduces at 8 bytes what 64 KiB does for a genuinely enormous term.
        let out = lambda_scratch_at("(\\xxxxxxxx. xxxxxxxx) (\\yyyyyyyy. yyyyyyyy)", 0, 8);
        assert!(out.scratch.is_none(), "a cut term must not seed a scratch");
        assert!(out.text.is_none());
        assert_eq!(out.diagnostics.len(), 1);
        assert!(out.diagnostics[0].message.contains("too large to copy"));
    }

    // --- the TM leg ---------------------------------------------------------------------------

    #[test]
    fn the_machine_crosses_once_and_the_state_is_windowed() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let p = s.tm_program().expect("TM available");
        assert!(!p.states.is_empty());
        assert!(p.states.get(p.start as usize).is_some(), "the entry state must name a state that exists");
        assert_eq!(s.tm_status().width, Some(p.width), "tmStatus and tmProgram must agree on the width");

        for _ in 0..50 {
            if !s.step_tm().expect("TM available") {
                break;
            }
        }
        let st = s.tm_state(3).expect("TM available");
        assert_eq!(st.window.len(), p.tapes);
        for w in &st.window {
            assert!(w.len() <= 7, "radius 3 yields at most 7 cells, got {}", w.len());
        }
    }

    /// The slice must speak the same coordinates the window reports, or a scrolling renderer cannot
    /// relate the two.
    #[test]
    fn tape_slice_agrees_with_the_window_it_overlaps() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        for _ in 0..50 {
            if !s.step_tm().expect("TM available") {
                break;
            }
        }
        let st = s.tm_state(3).expect("TM available");
        let from = st.window_start[0];
        let got = s.tape_slice(0, from, from + st.window[0].len()).expect("TM available");
        assert_eq!(got, st.window[0]);
    }

    #[test]
    fn a_source_span_resolves_for_a_node_the_map_knows() {
        let s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let st = s.tm_state(1).expect("TM available");
        if let Some(node) = st.source_node {
            assert!(s.source_span(node).is_some(), "a node the TM leg named must resolve in the source leg");
        }
    }

    #[test]
    fn an_out_of_range_tape_index_is_an_error_not_a_panic() {
        let s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let tapes = s.tm_program().expect("TM available").tapes;
        assert_eq!(
            s.tape_slice(9_999, 0, 10),
            Err(SessionError::NoSuchTape { tape: 9_999, tapes }),
            "an absent tape must not index out of bounds"
        );
    }

    /// Raising the TM cap is reachable and harmless on a run that already halted — it clears `HitCap`
    /// and nothing else, so a halted run stays halted rather than restarting.
    #[test]
    fn raising_the_tm_cap_leaves_a_halted_run_halted() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        while s.step_tm().unwrap_or(false) {}
        let ended = s.tm_state(0).expect("TM available").step;
        s.raise_tm_cap(1_000_000, 1_000_000).expect("TM available");
        assert!(!s.step_tm().expect("TM available"), "a halted machine does not resume");
        assert_eq!(s.tm_state(0).expect("TM available").step, ended);
    }

    /// The last two frames a recording of the TM run holds: one per `step_tm` that returned true, as the page's
    /// recorder takes them, so none after the call that finds the halt and returns false.
    fn last_tm_frames(s: &mut Session) -> (TmState, TmState) {
        let frame = |s: &Session| s.tm_state(0).expect("TM available");
        let (mut before, mut last) = (frame(s), frame(s));
        while s.step_tm().expect("TM available") {
            before = std::mem::replace(&mut last, frame(s));
        }
        (before, last)
    }

    /// The last frame a recording holds names the HEAP cells the result reaches, a list of lists' cells too, in
    /// either encoding: five of the heap's seven cells, `[9]`'s and `cons`'s being garbage. A frame read after the
    /// halt is found names the same. The frame before it, and the last of a `nil` or a number, name none.
    #[test]
    fn a_halted_tm_frame_names_the_heap_cells_its_result_reaches() {
        for kind in [EncodingKind::Unary, EncodingKind::Binary] {
            let mut s = Session::compile("tail(cons([9], [[1], [2, 3]]))", kind).session.expect("compiles");
            let (before, last) = last_tm_frames(&mut s);
            assert_eq!(before.result, None, "{kind:?}: not halted");
            let runs = last.result.expect("a list");
            assert_eq!(s.tm_state(0).expect("TM available").result.as_ref(), Some(&runs), "{kind:?}: after the halt");
            let ats =
                |from, to| s.tape_slice(tm::HEAP, from, to).expect("HEAP").iter().filter(|&&c| c == tm::AT).count();
            assert_eq!(runs.iter().map(|r| ats(r.from, r.to)).sum::<usize>(), 5, "{kind:?}: {runs:?}");
            assert_eq!(ats(0, usize::MAX), 7, "{kind:?}");
            for src in ["tail(cons(1, nil))", "head(cons(7, nil))"] {
                let mut s = Session::compile(src, kind).session.expect("compiles");
                assert_eq!(last_tm_frames(&mut s).1.result, None, "{src} {kind:?}");
            }
        }
    }

    /// **A CELL THE RESULT DOES NOT REACH SPLITS ITS RUNS**: `g`'s cell sits between the result's two on HEAP, so
    /// they are two runs of one cell each, apart.
    #[test]
    fn a_cell_the_result_does_not_reach_splits_its_heap_runs() {
        for kind in [EncodingKind::Unary, EncodingKind::Binary] {
            let mut s =
                Session::compile("let xs = [1]; let g = [5]; cons(head(g), xs)", kind).session.expect("compiles");
            let runs = last_tm_frames(&mut s).1.result.expect("a list");
            let ats =
                |from, to| s.tape_slice(tm::HEAP, from, to).expect("HEAP").iter().filter(|&&c| c == tm::AT).count();
            assert_eq!(ats(0, usize::MAX), 3, "{kind:?}: the premise, three cells");
            assert_eq!(runs.iter().map(|r| ats(r.from, r.to)).collect::<Vec<_>>(), [1, 1], "{kind:?}: {runs:?}");
            assert!(runs[0].to < runs[1].from, "{kind:?}: apart, {runs:?}");
        }
    }

    /// A pinned width's run that halts in its overflow guard has no result, so its HEAP names no cells, though
    /// `rr` holds `one`'s list when the sum outgrows the width, a list the walk would light.
    #[test]
    fn a_halt_in_the_overflow_guard_names_no_heap_cells() {
        let mut s = Session::compile_at(
            "fn one(n) { [n] } let xs = one(1); let a = 9; let b = 9; cons(a + b, xs)",
            EncodingKind::Binary,
            Some(4),
        )
        .session
        .expect("compiles");
        let (_, last) = last_tm_frames(&mut s);
        let (_, cursor, _, _) = s.tm.as_ref().expect("TM available");
        assert!(tm::is_overflow_guard(cursor.machine(), cursor.state()), "the premise: it halted in the guard");
        let runs = tm::result_heap_runs(cursor.tapes(), &s.ty, &*s.kind.at(tm::MIN_FIELD_WIDTH));
        assert!(!runs.is_empty(), "the premise: rr names a list");
        assert_eq!((last.result, s.tm_state(0).expect("TM available").result), (None, None));
    }

    /// **A RESULT NO VIEW CAN MARK CARRIES NO CELLS**: a list of functions does not decode, so neither the rxm frame
    /// nor the TM's last names a cell of it, and the rxm heap carries only `rr`'s cell, though the walk reaches the
    /// closure's cell and those of the list it captures, and the TM's walk the list's own cell.
    #[test]
    fn a_list_of_functions_result_carries_no_result_cells() {
        let mut s = Session::compile("let xs = [1, 2]; [|x| xs]", EncodingKind::Binary).session.expect("compiles");
        assert!(!s.tm_result_decodable(), "the premise: the type does not decode");
        while s.step_rxm().expect("rxm available") {}
        let rr_only = RxmWindow { locals: 0, args: 0, frames: 0, cells: 0, boxes: 0, result: 64 };
        let walked = RxmState::window(&s.rxm.as_ref().expect("rxm available").cursor, None, rr_only);
        assert!(walked.result.is_some_and(|r| r.len == 5), "the premise: the walk reaches five cells");
        let st = s.rxm_state(rr_only).expect("rxm available");
        assert_eq!((st.result, st.cells.len()), (None, 1), "rr's cell alone");

        let last = last_tm_frames(&mut s).1;
        let (_, cursor, _, _) = s.tm.as_ref().expect("TM available");
        let runs = tm::result_heap_runs(cursor.tapes(), &s.ty, &*s.kind.at(tm::MIN_FIELD_WIDTH));
        assert!(!runs.is_empty(), "the premise: the TM's walk finds the list's cell");
        assert_eq!(last.result, None);
    }

    /// `[0, 0]` paired with itself 22 times, each pair holding the one before twice: 46 cells, and past
    /// `MAX_PRINT_NODES` printed.
    fn shared_pairs() -> String {
        let pairs: String = (1..=22).map(|k| format!("let a{k} = [a{}, a{}]; ", k - 1, k - 1)).collect();
        format!("let a0 = [0, 0]; {pairs}a22")
    }

    /// **A RESULT NO VIEW CAN MARK CARRIES NO CELLS, THOUGH ITS TYPE DECODES**: the rxm and TM legs decode
    /// `shared_pairs`'s list and refuse to print it, so neither the rxm frame nor the TM's last names a cell of it,
    /// and the rxm heap carries only `rr`'s cell, though both walks reach the list's cells.
    #[test]
    fn a_result_too_large_to_print_carries_no_result_cells() {
        let mut s = Session::compile(&shared_pairs(), EncodingKind::Binary).session.expect("compiles");
        assert_eq!(s.rxm_value(), Ok(Decoded::TooLargeToPrint), "the premise: rxm decodes it and refuses the print");
        while s.step_rxm().expect("rxm available") {}
        let rr_only = RxmWindow { locals: 0, args: 0, frames: 0, cells: 0, boxes: 0, result: 64 };
        let walked = RxmState::window(&s.rxm.as_ref().expect("rxm available").cursor, None, rr_only);
        assert!(walked.result.is_some_and(|r| r.len == 46), "the premise: the walk reaches 46 cells");
        let st = s.rxm_state(rr_only).expect("rxm available");
        assert_eq!((st.result, st.cells.len()), (None, 1), "rr's cell alone");

        let last = last_tm_frames(&mut s).1;
        assert_eq!(s.tm_value(), Ok(Decoded::TooLargeToPrint), "the premise: the TM decodes it and refuses the print");
        let (_, cursor, _, _) = s.tm.as_ref().expect("TM available");
        let runs = tm::result_heap_runs(cursor.tapes(), &s.ty, &*s.kind.at(tm::MIN_FIELD_WIDTH));
        assert!(!runs.is_empty(), "the premise: the TM's walk finds the list's cells");
        assert_eq!(last.result, None);
    }

    /// The mirror of the λ case: every TM method answers `Err` when the leg is absent rather than
    /// panicking. `TooDeep` reaches the TM lowering too, so a deep-enough list literal declines both.
    #[test]
    fn a_declined_tm_leg_reports_why_and_refuses_its_methods() {
        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let c = Session::compile(&src, EncodingKind::Unary);
        assert!(c.diagnostics.is_empty(), "this program is well-formed; only the backends refuse it");
        let mut s = c.session.expect("a session with two declined legs is still a session");

        let st = s.tm_status();
        assert!(!st.available, "a Core this deep is refused by the TM lowering");
        assert!(!st.reason.is_empty(), "the reason is the payload the UI needs");
        assert_eq!(st.width, None);
        assert_eq!(s.tm_program(), Err(SessionError::TmAbsent));
        assert_eq!(s.tm_state(1), Err(SessionError::TmAbsent));
        assert_eq!(s.tape_slice(0, 0, 4), Err(SessionError::TmAbsent));
        assert_eq!(s.step_tm(), Err(SessionError::TmAbsent));
        assert_eq!(s.raise_tm_cap(1, 1), Err(SessionError::TmAbsent));
        assert_eq!(s.rewind_tm(), Err(SessionError::TmAbsent));

        // 2048 is above BOTH lowering guards, so this is also the case where every method on the
        // session refuses — the shape §7 says the UI must render honestly rather than as an error.
        assert!(!s.lambda_status().available, "2048 is above the λ lowering guard too");
        assert_eq!(s.step_lambda(), Err(SessionError::LambdaAbsent));
        assert_eq!(s.raise_lambda_cap(1), Err(SessionError::LambdaAbsent));
        assert_eq!(s.forget_lambda_before(1), Err(SessionError::LambdaAbsent));
    }

    /// `analyze` is the CHEAP diagnostics path, and its separation from `compile` is the whole point:
    /// linting through `compile` would lower the program three ways, run its rxm to the end and simulate
    /// a Turing machine to a halt on every keystroke.
    #[test]
    fn analyze_reports_diagnostics_without_building_a_session() {
        let clean = analyze("let x = 40; x + 2");
        assert!(clean.is_empty(), "a clean program has no diagnostics, got {clean:?}");

        let broken = analyze("let x = ;");
        assert!(!broken.is_empty(), "a parse error must be reported");
        assert!(broken.iter().any(|d| d.severity == Severity::Error));

        assert_eq!(
            broken,
            Session::compile("let x = ;", EncodingKind::Unary).diagnostics,
            "analyze and compile must not disagree about what is wrong with a program"
        );

        // A parse error is the one place lints structurally cannot run on EITHER path, so the assertion
        // above cannot tell "compile also runs lints" apart from "compile has no error diagnostics to
        // compare against". A warning-only program closes that gap: `x` is declared `mut` and never
        // assigned, which is exactly `lints::check`'s does-not-need-`mut` rule and nothing else.
        let warned = analyze("let mut x = 1; x + 1");
        assert!(!warned.is_empty(), "an unnecessary `mut` must be reported");
        assert!(warned.iter().all(|d| d.severity == Severity::Warning), "this program has no error, only a lint");

        let compiled = Session::compile("let mut x = 1; x + 1", EncodingKind::Unary);
        assert_eq!(warned, compiled.diagnostics, "analyze and compile must not disagree about a warning either");
        assert!(compiled.session.is_some(), "a warning must not block a session from being built");
    }

    /// Church 42 decodes to 42, but only after the run reaches its end.
    #[test]
    fn lambda_value_decodes_the_normal_form() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        assert_eq!(s.lambda_value(), Ok(Decoded::Unfinished), "nothing to decode before the run ends");
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Ended);
        assert_eq!(s.lambda_value(), Ok(Decoded::Value { text: "42".to_string() }));
    }

    /// The λ answer must equal the reference answer. This is the three-way oracle's λ half, asserted at
    /// the layer the product reads rather than at core's.
    #[test]
    fn the_lambda_leg_agrees_with_the_reference() {
        for src in ["let x = 40; x + 2", "[1, 2, 3]", "true", "1 + 2 * 3"] {
            let c = Session::compile(src, EncodingKind::Unary);
            let mut s = c.session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.run_lambda(1_000_000).expect("λ leg present"), RunStatus::Ended, "{src}");
            assert_eq!(s.lambda_value(), Ok(s.evaluate()), "{src}: the λ leg and the reference disagree");
        }
    }

    /// A capped run is `Unfinished`, not `Undecodable` — it has a term, it is simply not a normal form.
    #[test]
    fn a_capped_lambda_run_is_unfinished() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        s.cap_lambda_at(3);
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Capped);
        assert_eq!(s.lambda_value(), Ok(Decoded::Unfinished));
    }

    /// An absent λ leg is an error, not a `Decoded` variant — "this program has no λ backend" is a fact
    /// about the program, and flattening it into "no value" loses the reason.
    #[test]
    fn lambda_value_on_an_absent_leg_is_an_error() {
        let c = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary);
        let s = c.session.expect("the TM leg handles this program");
        assert_eq!(s.lambda_value(), Err(SessionError::LambdaAbsent));
    }

    /// The TM's answer comes from the run `compile` ALREADY performed. Driving the cursor for the same
    /// answer would simulate the machine a second time.
    #[test]
    fn tm_value_decodes_the_run_compile_already_performed() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let s = c.session.expect("compiles");
        // No stepping: the cursor is still at 0 and the value is already known.
        assert_eq!(s.tm_state(1).expect("present").step, 0);
        assert_eq!(s.tm_value(), Ok(Decoded::Value { text: "42".to_string() }));
    }

    /// All three legs must agree. This is the three-way oracle asserted at the layer the product reads.
    #[test]
    fn all_three_legs_agree() {
        for src in ["let x = 40; x + 2", "[1, 2, 3]", "true", "1 + 2 * 3"] {
            let c = Session::compile(src, EncodingKind::Unary);
            let mut s = c.session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.run_lambda(1_000_000).expect("λ leg present"), RunStatus::Ended, "{src}");
            let reference = s.evaluate();
            assert_eq!(s.lambda_value(), Ok(reference.clone()), "{src}: λ disagrees with the reference");
            assert_eq!(s.tm_value(), Ok(reference), "{src}: TM disagrees with the reference");
        }
    }

    /// `total_steps` describes the WHOLE run; `run` describes where the CURSOR is. A renderer showing
    /// "step 40 of 2,870" reads both, and they are different numbers about different things.
    #[test]
    fn tm_status_reports_the_whole_runs_length_alongside_the_cursors_position() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        assert_eq!(s.tm_status().total_steps, Some(2870), "the length of the whole run");
        assert_eq!(s.tm_status().run, Some(RunStatus::Running), "the cursor has not moved");

        let mut driven = 0;
        while s.step_tm().expect("present") {
            driven += 1;
        }
        assert_eq!(driven, 2870, "the cursor reaches the length the fitting run reported");
        assert_eq!(s.tm_status().total_steps, Some(2870), "unchanged: it was never about the cursor");
    }

    /// A declined TM leg has no run, so no length.
    ///
    /// BOTH SHAPES OF DECLINE, because they reach the field by different routes and only one of them is
    /// obvious. A `Lower` decline is the lowering's `Err`, before any run, so `total_steps` is genuinely
    /// `None`; an `Overflow` decline arrives inside an `Ok` carrying the real δ-count of the attempt
    /// that overflowed, and `tm_status` withholds it anyway. A status offering a length beside
    /// `available: false` would be describing a run the caller has no cursor to reach.
    #[test]
    fn a_declined_tm_leg_reports_no_total_steps() {
        let s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        assert!(s.tm_status().total_steps.is_some(), "an available leg has a length");

        // `TooDeep` out of the TM lowering: the program never ran a step, so there is no count at all.
        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let s = Session::compile(&src, EncodingKind::Unary).session.expect("a declined leg is still a session");
        assert!(!s.tm_status().available, "2048 elements must still be above the TM lowering guard");
        assert_eq!(s.total_steps, None, "a program that never ran has no δ-count");
        assert_eq!(s.tm_status().total_steps, None);

        // `Overflow`: the attempts DID run, and the field holds the last one's count.
        let s = Session::compile("let mut n = 1; while n > 0 { n = n + 1; } n", EncodingKind::Unary)
            .session
            .expect("a declined leg is still a session");
        assert!(!s.tm_status().available, "no width up to the ceiling fits an unbounded counter");
        assert!(s.total_steps.is_some(), "the overflowing attempt ran, and its count is real");
        assert_eq!(s.tm_status().total_steps, None, "but a declined leg still reports no length");
    }

    /// **`tmValue()` AND `tmStatus().run` MUST NOT CONTRADICT EACH OTHER**, and a raised cap is the
    /// one place they could. `RunStatus::Capped` exists specifically so a renderer can offer
    /// "continue"; taking that offer would produce a UI showing a halted machine with no answer,
    /// permanently, if `run_end` alone were read: it is written once in `compile` and a capped
    /// compile writes `NoHalt`.
    ///
    /// THE SEQUENCE IS DRIVEN, NOT CONSTRUCTED. Every step here is one a renderer takes: step until the
    /// cursor stops, read `run` to learn the run may continue, raise, step again, read the answer.
    ///
    /// `[1, 2, 3]` auto-fits to `MIN_FIELD_WIDTH`, so the machine this budget stops early is the same
    /// machine an unbudgeted run would have built — the tapes it halts on decode at the width
    /// `tm_value` decodes at, rather than at some wider one the fitting loop never got to try.
    #[test]
    fn a_raised_tm_cap_driven_to_a_halt_answers_what_the_status_claims() {
        let caps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let mut s = Session::compile_with_caps("[1, 2, 3]", EncodingKind::Unary, None, caps, tm::rxm::DEFAULT_CAPS)
            .session
            .expect("a capped run yields a working session, which is the point of the HitCap arm");
        assert!(matches!(s.run_end, RunEnd::NoHalt), "a capped compile reached no final configuration to record");

        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Capped), "a spent budget is Capped, not Ended");
        assert_eq!(s.tm_value(), Ok(Decoded::Unfinished), "and there is genuinely nothing to decode yet");

        // Taking the "continue" offer that `Capped` exists to make honest.
        s.raise_tm_cap(1_000_000, 0).expect("TM available");
        let last = last_tm_frames(&mut s).1;

        assert_eq!(s.tm_status().run, Some(RunStatus::Ended), "the raised cap carried the cursor to a halt");
        assert_eq!(
            s.tm_value(),
            Ok(Decoded::Value { text: "[1, 2, 3]".to_string() }),
            "the status says this machine halted, so the value must be the halted machine's"
        );
        // THE ACCEPT STATE'S FRAME, the last a recording takes, where `tm_value` still answers `Unfinished` for a run
        // the cap stopped: it names the list's HEAP cells all the same, as an uncapped run's last frame does.
        let mut uncapped = Session::compile("[1, 2, 3]", EncodingKind::Unary).session.expect("compiles");
        let runs =
            last_tm_frames(&mut uncapped).1.result.expect("the uncapped run's last frame names the list's cells");
        assert_eq!(last.result, Some(runs), "the continued run's last recorded frame names the same HEAP cells");
    }

    /// `src` compiled under a ten-step TM cap, stepped to that cap, then continued to its halt, which must be in
    /// the overflow guard at width 4: the capped attempt at 4 stopped before anything outgrew its field, so
    /// auto-fit kept 4, and the continued cursor's tapes hold fields cut to four bits.
    fn continued_into_overflow(src: &str) -> Session {
        let caps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let mut s = Session::compile_with_caps(src, EncodingKind::Binary, None, caps, tm::rxm::DEFAULT_CAPS)
            .session
            .expect("a capped run yields a working session");
        assert_eq!(s.tm_status().width, Some(4), "the capped attempt at 4 overflowed nothing, so auto-fit kept 4");

        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Capped), "the premise: the budget ran out first");
        s.raise_tm_cap(1_000_000, 0).expect("TM available");
        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Ended));
        let (_, cursor, _, _) = s.tm.as_ref().expect("TM available");
        let halted = &cursor.machine().states[cursor.state() as usize];
        assert!(
            halted.name == tm::build::OVERFLOW_STATE && !halted.accept,
            "the premise: the continued run halted in the overflow guard, not in `{}`",
            halted.name
        );
        s
    }

    /// The words a TM leg fitted to four cells answers once its continued run halts in the guard.
    const FITTED_4_OVERFLOW: &str = "a number the machine stores (a value, an address or a call's return tag) outgrew \
                                     the 4-cell tape field this run was fitted to; it needs a field wider than 4 cells";

    /// `9 + 9` needs five bits, and ten steps at four reach no overflow. The continued machine's cut fields
    /// decode without complaint to a wrong number, so the answer is a fault that names the width and asks for a
    /// wider one, never a value.
    #[test]
    fn a_raised_tm_cap_driven_into_overflow_reports_no_value() {
        let s = continued_into_overflow("let a = 9; let b = 9; a + b");
        assert_eq!(s.tm_value(), Ok(Decoded::Fault { message: FITTED_4_OVERFLOW.to_string() }));
    }

    /// A call's return tag reaches the same guard with every value fitting: of seventeen call sites, the one the
    /// `else` branch takes is ordinal 16, which needs five bits, while the values it computes are 1, 0 and 3. So
    /// the words cannot say only that a value outgrew the field.
    #[test]
    fn a_return_tag_continued_into_overflow_is_named_in_the_fault() {
        let s = continued_into_overflow(&many_call_sites());
        assert_eq!(s.tm_value(), Ok(Decoded::Fault { message: FITTED_4_OVERFLOW.to_string() }));
    }

    /// At the widest width there is no wider one to point at, so the words name the encoding's limit, whether the
    /// width was fitted or pinned.
    #[test]
    fn an_overflow_at_the_widest_width_points_at_no_wider_one() {
        for (from, field) in [(FieldFrom::Fit, "this run was fitted to"), (FieldFrom::Pinned, "chosen for this run")] {
            assert_eq!(
                overflowed_at(tm::MAX_FIELD_WIDTH, from),
                Decoded::Fault {
                    message: format!(
                        "a number the machine stores (a value, an address or a call's return tag) outgrew the \
                         64-cell tape field {field}, the widest there is; this is the encoding's limit"
                    )
                },
                "{from:?}"
            );
        }
    }

    /// The fault a pinned width's overflow answers: it names the width the caller chose and the width select's
    /// other choices, as something to try, since no width may fit (unary `fact(12)` overflows at every one).
    fn pinned_overflow_at_4() -> Result<Decoded, SessionError> {
        Ok(Decoded::Fault {
            message: "a number the machine stores (a value, an address or a call's return tag) outgrew the 4-cell \
                      tape field chosen for this run; try a wider width, or auto"
                .to_string(),
        })
    }

    /// `1 + 2` fits the narrowest width under binary, so a pinned 16 can only come from the pin.
    #[test]
    fn a_pinned_width_builds_the_machine_at_that_width() {
        let auto = Session::compile("1 + 2", EncodingKind::Binary).session.expect("compiles");
        assert_eq!(auto.tm_status().width, Some(tm::MIN_FIELD_WIDTH), "the premise: auto fits the narrowest");

        let s = Session::compile_at("1 + 2", EncodingKind::Binary, Some(16)).session.expect("compiles");
        assert_eq!(s.tm_status().width, Some(16));
        assert_eq!(s.tm_program().expect("TM available").width, 16);
        assert_eq!(s.tm_value(), Ok(Decoded::Value { text: "3".to_string() }));
    }

    /// Pinned at the width auto fitted, a session is auto's: the same status, machine and value. Each fixture
    /// fits wider than the narrowest width, so a pin that fell back to the first rung of the search would show.
    #[test]
    fn pinning_the_width_auto_fitted_changes_nothing() {
        for (src, kind) in [
            ("let x = 40; x + 2", EncodingKind::Binary),
            ("let x = 40; x + 2", EncodingKind::Unary),
            ("[5, 6, 7]", EncodingKind::Unary),
        ] {
            let auto = Session::compile(src, kind).session.expect("compiles");
            let width = auto.tm_status().width.expect("the TM leg runs this");
            assert!(width > tm::MIN_FIELD_WIDTH, "{src} {kind:?}: fits at the narrowest width");

            let pinned = Session::compile_at(src, kind, Some(width)).session.expect("compiles");
            assert_eq!(pinned.tm_status(), auto.tm_status(), "{src} {kind:?}");
            assert_eq!(pinned.tm_program(), auto.tm_program(), "{src} {kind:?}");
            assert_eq!(pinned.tm_value(), auto.tm_value(), "{src} {kind:?}");
        }
    }

    /// **A PINNED WIDTH THAT A VALUE OUTGROWS KEEPS ITS TM**, where auto would widen: `9 + 9` needs five bits. The
    /// leg can be stepped to its halt in the guard, and its length is the run `compile` performed.
    ///
    /// **THE VALUE IS THE FAULT FROM THE MOMENT `compile` RETURNS**, as a finished run's value is, not `Unfinished`
    /// until the cursor gets there: a renderer reads `Unfinished` as a run stopped at a cap. A rewound cursor has
    /// not halted, and the answer is still the run's.
    #[test]
    fn a_pinned_width_that_overflows_keeps_its_tm_and_answers_a_fault() {
        let mut s = Session::compile_at("let a = 9; let b = 9; a + b", EncodingKind::Binary, Some(4))
            .session
            .expect("compiles");
        let st = s.tm_status();
        assert!(st.available, "a pinned overflow keeps its leg, but: {}", st.reason);
        assert_eq!(st.width, Some(4));
        let n = st.total_steps.expect("the run compile performed has a length");
        assert!(n > 0);
        assert_eq!(s.tm_value(), pinned_overflow_at_4(), "before a single step");

        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Ended));
        let (_, cursor, _, _) = s.tm.as_ref().expect("TM available");
        assert!(tm::is_overflow_guard(cursor.machine(), cursor.state()), "the premise: it halted in the guard");
        assert_eq!(s.tm_state(0).expect("TM available").step, n, "the cursor's halt is the run compile performed");
        assert_eq!(s.tm_value(), pinned_overflow_at_4(), "at the halt");

        s.rewind_tm().expect("TM available");
        assert_eq!(s.tm_value(), pinned_overflow_at_4(), "rewound");
    }

    /// What outgrows a pinned width can be a call's return tag while every value fits, and the fault names it: of
    /// seventeen call sites, the `else` branch takes ordinal 16, which needs five bits, while the values it
    /// computes are 1, 0 and 3. One bit wider, the same program answers its value.
    #[test]
    fn a_return_tag_that_outgrows_a_pinned_width_is_named_in_its_fault() {
        let src = many_call_sites();
        let at = |w| Session::compile_at(&src, EncodingKind::Binary, Some(w)).session.expect("compiles");
        let wider = at(5).tm_value();
        assert_eq!(wider, Ok(Decoded::Value { text: "3".to_string() }), "the premise: five bits hold every number");
        assert_eq!(at(4).tm_value(), pinned_overflow_at_4());
    }

    /// Seventeen call sites whose values all fit four bits: sixteen in the `then` branch, then the one the `else`
    /// branch takes, whose return tag is ordinal 16 and needs five bits.
    fn many_call_sites() -> String {
        let calls = vec!["f(0)"; 16].join(" + ");
        format!("fn f(x) {{ x }} let c = 1; if c == 0 {{ {calls} + 7 }} else {{ f(3) }}")
    }

    /// **PINNED AT 4, THE RETURN TAG'S OVERFLOW KEEPS THE TM**, and the leg steps to its halt in the guard rather
    /// than resuming after the wrong call site; **AUTO WIDENS PAST 4** and answers the `else` branch's `3`. Without
    /// the return-tag guard the tag written at four bits wraps, auto keeps 4, and the machine halts normally with
    /// a wrong value.
    #[test]
    fn a_program_whose_call_tags_outgrow_a_pinned_width_keeps_its_tm_and_halts_in_overflow() {
        let src = many_call_sites();
        let auto = Session::compile(&src, EncodingKind::Binary).session.expect("compiles");
        assert_eq!(auto.tm_value(), Ok(Decoded::Value { text: "3".to_string() }), "auto");
        assert_eq!(auto.tm_status().width, Some(8), "auto-fit overflows at 4 and settles on the next rung");

        let mut s = Session::compile_at(&src, EncodingKind::Binary, Some(4)).session.expect("compiles");
        let st = s.tm_status();
        assert!(st.available, "a pinned overflow keeps its leg, but: {}", st.reason);
        assert_eq!(st.width, Some(4));
        let n = st.total_steps.expect("the run compile performed has a length");
        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Ended));
        let (_, cursor, _, _) = s.tm.as_ref().expect("TM available");
        assert!(tm::is_overflow_guard(cursor.machine(), cursor.state()), "it halted in the guard");
        assert_eq!(s.tm_state(0).expect("TM available").step, n, "the cursor's halt is the run compile performed");
        assert_eq!(s.tm_value(), pinned_overflow_at_4(), "at the halt");
    }

    /// Auto declines this counter at the widest width (`a_value_that_fits_no_width_declines_the_tm_leg_as_overflow`);
    /// pinned there, the same overflow is kept, and its fault names the encoding's limit since no wider width exists.
    #[test]
    fn a_pinned_widest_width_that_overflows_is_kept() {
        let s = Session::compile_at(
            "let mut n = 1; while n > 0 { n = n + 1; } n",
            EncodingKind::Unary,
            Some(tm::MAX_FIELD_WIDTH),
        )
        .session
        .expect("compiles");
        assert!(s.tm_status().available, "kept, but: {}", s.tm_status().reason);
        assert_eq!(s.tm_value(), Ok(overflowed_at(tm::MAX_FIELD_WIDTH, FieldFrom::Pinned)));
    }

    /// The cursor fallback words its fault as the width was asked for. A pinned run capped before its overflow,
    /// then continued into the guard, never had `compile` see the overflow, so only the fallback can answer, and
    /// a fallback that always used auto-fit's words would ask for a wider field rather than a wider width.
    #[test]
    fn a_pinned_run_raised_past_its_cap_into_overflow_answers_the_pinned_fault() {
        let caps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let mut s = Session::compile_with_caps(
            "let a = 9; let b = 9; a + b",
            EncodingKind::Binary,
            Some(4),
            caps,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("a capped run yields a working session");
        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Capped), "the premise: the budget ran out first");
        assert_eq!(s.tm_value(), Ok(Decoded::Unfinished));

        s.raise_tm_cap(1_000_000, 0).expect("TM available");
        while s.step_tm().expect("TM available") {}
        let (_, cursor, _, _) = s.tm.as_ref().expect("TM available");
        assert!(tm::is_overflow_guard(cursor.machine(), cursor.state()), "the premise: it halted in the guard");
        assert_eq!(s.tm_value(), pinned_overflow_at_4());
    }

    /// Once a raised cap carries the cursor to a halt, `total_steps` is that run's length, not the count `compile`'s
    /// capped run stopped at: the results row reads it as the length beside the value the cursor's tapes hold, so
    /// it must be the count an uncapped compile reports. Rewound, the cursor no longer holds the end, and both
    /// answers go back to `compile`'s run.
    #[test]
    fn a_tm_run_carried_to_a_halt_by_a_raised_cap_reports_its_own_length() {
        let src = "let a = 2; let b = 3; a + b";
        let compile = |steps| {
            let caps = tm::TmCaps { steps, cells: tm::TM_DEFAULT_CAPS.cells };
            Session::compile_with_caps(src, EncodingKind::Binary, None, caps, tm::rxm::DEFAULT_CAPS)
                .session
                .expect("compiles")
        };
        let whole = compile(tm::TM_DEFAULT_CAPS.steps).tm_status();
        let mut s = compile(10);
        assert_eq!(s.tm_status().total_steps, Some(10), "the premise: compile's run stopped at the cap");
        assert_eq!(s.tm_status().width, whole.width, "the premise: both runs are of the same machine");

        while s.step_tm().expect("TM available") {}
        s.raise_tm_cap(1_000_000, 0).expect("TM available");
        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Ended));
        assert_eq!(s.tm_value(), Ok(Decoded::Value { text: "5".to_string() }));
        assert!(whole.total_steps > Some(10), "the premise: the whole run is longer than the cap");
        assert_eq!(s.tm_status().total_steps, whole.total_steps);

        s.rewind_tm().expect("TM available");
        assert_eq!((s.tm_status().total_steps, s.tm_value()), (Some(10), Ok(Decoded::Unfinished)));
    }

    /// A raised cap that stops the cursor short again: `total_steps` is how far the run has gone, the cursor's count
    /// once it is past `compile`'s, at the new cap or mid-recording. Beside `Unfinished` the row reads "stopped after
    /// N at a cap", and `compile`'s count would name a stop the cursor has gone past. Rewound, it is `compile`'s again.
    #[test]
    fn a_tm_run_a_raised_cap_stops_short_again_reports_how_far_it_has_gone() {
        let src = "let a = 2; let b = 3; a + b";
        let whole = Session::compile(src, EncodingKind::Binary).session.expect("compiles").tm_status();
        let caps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let mut s = Session::compile_with_caps(src, EncodingKind::Binary, None, caps, tm::rxm::DEFAULT_CAPS)
            .session
            .expect("compiles");
        assert!(whole.total_steps > Some(160), "the premise: no raise below reaches the run's end");

        while s.step_tm().expect("TM available") {}
        s.raise_tm_cap(100, 0).expect("TM available");
        while s.step_tm().expect("TM available") {}
        assert_eq!((s.tm_status().run, s.tm_value()), (Some(RunStatus::Capped), Ok(Decoded::Unfinished)));
        assert_eq!(s.tm_status().total_steps, Some(110), "stopped at the raised cap");

        s.raise_tm_cap(100, 0).expect("TM available");
        for _ in 0..50 {
            s.step_tm().expect("TM available");
        }
        assert_eq!(s.tm_status().run, Some(RunStatus::Running), "the premise: stepped short of the new cap");
        assert_eq!(s.tm_status().total_steps, Some(160), "mid-recording");

        s.rewind_tm().expect("TM available");
        assert_eq!(s.tm_status().total_steps, Some(10), "rewound");
    }

    /// An absent TM leg is an error, matching every other TM method.
    ///
    /// THE FIXTURE IS A PROGRAM THIS BACKEND ACTUALLY DECLINES, and the assertion above the one under
    /// test is what keeps that true rather than an early return: a fixture that starts lowering must
    /// FAIL this test, not pass it while proving nothing.
    #[test]
    fn tm_value_on_an_absent_leg_is_an_error() {
        let s = Session::compile("let mut n = 1; while n > 0 { n = n + 1; } n", EncodingKind::Unary)
            .session
            .expect("a declined TM leg is still a session");
        assert!(!s.tm_status().available, "the fixture must decline, or this test asserts nothing");
        assert_eq!(s.tm_value(), Err(SessionError::TmAbsent));
    }

    // --- the rxm leg --------------------------------------------------------------------------

    /// The window every rxm test reads through: larger than any program below, so a frame is the whole
    /// machine unless a test says otherwise.
    const RXM_WHOLE: RxmWindow = RxmWindow { locals: 64, args: 16, frames: 8, cells: 16, boxes: 16, result: 64 };

    /// A runaway counter: it never halts, the TM declines it as overflowing every width, and the rxm leg
    /// spends its whole step cap on it at compile time.
    const RUNAWAY: &str = "let mut n = 1; while n > 0 { n = n + 1; } n";

    /// `compile` with `rxm_caps` for the rxm run and the TM's default for the TM run.
    fn compile_rxm_capped(src: &str, rxm_caps: tm::rxm::Caps) -> Session {
        Session::compile_with_caps(src, EncodingKind::Unary, None, tm::TM_DEFAULT_CAPS, rxm_caps)
            .session
            .expect("compiles")
    }

    /// A program, the caps under which compile's rxm run stops at a stack, heap or memory cap, and that cap:
    /// `fact(3)` under a two-frame stack, `[1, 2, 3]` under a one-cell heap, and `fact(3)` with no memory for
    /// a saved frame.
    fn hard_cap_cases() -> [(&'static str, tm::rxm::Caps, RxmCap); 3] {
        let d = tm::rxm::DEFAULT_CAPS;
        [
            (FACT3, tm::rxm::Caps { stack: 2, ..d }, RxmCap::Stack),
            ("[1, 2, 3]", tm::rxm::Caps { heap: 1, ..d }, RxmCap::Heap),
            (FACT3, tm::rxm::Caps { mem: 0, ..d }, RxmCap::Mem),
        ]
    }

    /// Step the rxm cursor until it stops, and say how many steps it took.
    fn run_rxm_out(s: &mut Session) -> u64 {
        let mut steps = 0;
        while s.step_rxm().expect("rxm available") {
            steps += 1;
        }
        steps
    }

    /// `total_steps` is the whole run's length and `run` is where the cursor stands, as on the TM leg: the
    /// sample's 5 instructions are known before the cursor moves, the cursor reaches exactly that many,
    /// and the total does not move with it. No cap is named beside a running or ended cursor.
    #[test]
    fn the_rxm_status_reports_the_whole_runs_length_alongside_the_cursors_position() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let before = RxmStatus {
            available: true,
            reason: String::new(),
            run: Some(RunStatus::Running),
            cap: None,
            total_steps: Some(5),
        };
        assert_eq!(s.rxm_status(), before, "the whole run's length, and a cursor that has not moved");
        assert_eq!(run_rxm_out(&mut s), 5, "the cursor reaches the length compile's run reported");
        assert_eq!(s.rxm_status(), RxmStatus { run: Some(RunStatus::Ended), ..before }, "a halt is an end");
    }

    /// The rxm leg's answer is known at step 0, from the run `compile` performed, and stays the same once
    /// the cursor has run out — `tm_value`'s arrangement, not `lambda_value`'s.
    #[test]
    fn rxm_value_answers_from_the_run_compile_already_performed() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.rxm_state(RXM_WHOLE).expect("rxm available").step, 0, "the cursor has not moved");
        assert_eq!(s.rxm_value(), Ok(Decoded::Value { text: "42".to_string() }));
        run_rxm_out(&mut s);
        assert_eq!(s.rxm_value(), Ok(Decoded::Value { text: "42".to_string() }));
    }

    /// The rxm leg agrees with the reference over the programs `all_three_legs_agree` runs, a list among
    /// them, so the decode reads the heap as well as `rr`.
    #[test]
    fn the_rxm_leg_agrees_with_the_reference() {
        for src in ["let x = 40; x + 2", "[1, 2, 3]", "true", "1 + 2 * 3"] {
            let s = Session::compile(src, EncodingKind::Unary).session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.rxm_value(), Ok(s.evaluate()), "{src}: rxm disagrees with the reference");
        }
    }

    /// A program the TM declines as overflowing every width still lowers, so it has an rxm leg, and a
    /// program that never halts spends the whole step cap in `compile`: the total is the cap, 5,000,000,
    /// and there is no value. The cursor runs to the same wall, where the status names the step cap, and a
    /// raise lets it go on.
    #[test]
    fn a_runaway_loop_caps_the_rxm_leg_on_steps_where_the_tm_declines() {
        let mut s = Session::compile(RUNAWAY, EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.tm.as_ref().err(), Some(&TmDecline::Overflow), "the TM declines this program");
        let st = s.rxm_status();
        assert_eq!((st.available, st.run, st.cap), (true, Some(RunStatus::Running), None));
        assert_eq!(st.total_steps, Some(tm::rxm::DEFAULT_CAPS.steps), "compile's run spent the whole step cap");
        assert_eq!(s.rxm_value(), Ok(Decoded::Unfinished), "a capped compile has no value");

        assert_eq!(run_rxm_out(&mut s), tm::rxm::DEFAULT_CAPS.steps, "the cursor stops at the same wall");
        assert_eq!((s.rxm_status().run, s.rxm_status().cap), (Some(RunStatus::Capped), Some(RxmCap::Steps)));
        s.raise_rxm_cap(1).expect("rxm available");
        assert_eq!(s.step_rxm(), Ok(true), "a step cap is the one a raise resumes");
    }

    /// A program the TM refuses to build — 33 multiplications, one past `MAX_MUL_INSTRS`, the fixture
    /// `sourcemap.rs`'s `the_rxm_half_survives_a_machine_the_tm_refuses` uses — still lowers, and runs.
    #[test]
    fn a_program_the_tm_refuses_to_build_keeps_its_rxm_leg() {
        let src = vec!["1"; 34].join(" * ");
        let s = Session::compile(&src, EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.tm.as_ref().err(), Some(&TmDecline::TooLarge), "the TM refuses this machine");
        let st = s.rxm_status();
        assert_eq!((st.available, st.total_steps), (true, Some(68)));
        assert_eq!(s.rxm_value(), Ok(Decoded::Value { text: "1".to_string() }));
    }

    /// A program `tm::lower_program` refuses has no rxm leg: the status says why and nothing else, and
    /// every rxm method answers `RxmAbsent`. A 2,048-element list literal nests past the lowering's depth
    /// guard — the fixture `a_declined_tm_leg_reports_why_and_refuses_its_methods` uses — and the link
    /// index has no rxm column for it.
    #[test]
    fn a_program_that_does_not_lower_declines_the_rxm_leg_and_refuses_its_methods() {
        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let mut s = Session::compile(&src, EncodingKind::Unary).session.expect("a declined leg is still a session");
        let reason = "the program nests deeper than the rxm lowering's 580 levels".to_string();
        assert_eq!(s.rxm_status(), RxmStatus { available: false, reason, run: None, cap: None, total_steps: None });
        assert_eq!(s.rxm_program(), Err(SessionError::RxmAbsent));
        assert_eq!(s.rxm_state(RXM_WHOLE), Err(SessionError::RxmAbsent));
        assert_eq!(s.step_rxm(), Err(SessionError::RxmAbsent));
        assert_eq!(s.raise_rxm_cap(1), Err(SessionError::RxmAbsent));
        assert_eq!(s.rxm_value(), Err(SessionError::RxmAbsent));
        assert_eq!(s.rewind_rxm(), Err(SessionError::RxmAbsent));
        assert!(s.link_index(65_536).rxm_owner.is_empty(), "no program, no owners");
    }

    /// The CLIF package is handed the program the rxm cursor runs, the program's type and the caps `compile` ran
    /// it under, read off the leg rather than defaulted, and a program that did not lower hands it nothing.
    #[test]
    fn the_clif_input_is_the_program_the_rxm_leg_runs() {
        use redextape_core::ty::Ty;
        let fact_src = include_str!("../../../web/src/examples/fact.rxt");
        let defaults = tm::rxm::DEFAULT_CAPS;
        let fields = |c: tm::rxm::Caps| (c.steps, c.stack, c.heap, c.mem);

        let fact = Session::compile(fact_src, EncodingKind::Unary).session.expect("compiles");
        let leg = fact.rxm.as_ref().expect("fact lowers");
        let input = fact.clif_input().expect("fact has an rxm leg");
        assert_eq!(*input.program, *leg.source, "the program the rxm cursor runs");
        assert_eq!(*input.ty, Ty::Nat);
        assert_eq!(fields(input.caps), fields(defaults));

        let list = Session::compile("[1, 2, 3]", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(list.clif_input().map(|i| i.ty.clone()), Some(Ty::List(Box::new(Ty::Nat))));

        let mut capped = compile_rxm_capped(fact_src, tm::rxm::Caps { steps: 77, ..defaults });
        capped.raise_rxm_cap(1_000).expect("rxm available");
        assert_eq!(capped.clif_input().map(|i| i.caps.steps), Some(77), "compile's caps, not the raised cursor's");

        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let declined = Session::compile(&src, EncodingKind::Unary).session.expect("a declined leg is still a session");
        assert!(declined.clif_input().is_none(), "no rxm leg, no program to send");
    }

    /// `defunc`'s refusal declines the rxm leg too, in its own words: `t` is both called by name and passed as
    /// a value, and its body applies its parameter at its own arity, closing a cycle through `t`'s dispatcher
    /// — the shape `defunc.rs`'s module doc names first. The reference and λ legs run it; rxm and TM cannot.
    #[test]
    fn a_program_defunc_refuses_declines_the_rxm_leg_with_its_reason() {
        let src = "fn inc(x) { x + 1 } fn t(g) { g(3) } fn ap(h, y) { h(y) } t(inc) + ap(t, inc)";
        let s = Session::compile(src, EncodingKind::Unary).session.expect("compiles");
        let st = s.rxm_status();
        assert_eq!(
            (st.available, st.reason.as_str()),
            (false, "the rxm backend does not support cyclic higher-order call graph through `t`")
        );
        assert!(s.lambda_status().available, "the λ leg runs it, so the refusal is the rxm lowering's own");
    }

    /// A stack, heap or memory cap ends the run as a cap that NAMES ITSELF, and no raise resumes it, in each of
    /// `hard_cap_cases`. The cursor stops where `compile`'s run did, and the value stays `Unfinished` because
    /// there is no end anywhere.
    #[test]
    fn a_hard_cap_names_itself_and_does_not_resume() {
        for (src, caps, cap) in hard_cap_cases() {
            let mut s = compile_rxm_capped(src, caps);
            let total = s.rxm_status().total_steps;
            assert_eq!(Some(run_rxm_out(&mut s)), total, "{cap:?}: the cursor stops where compile's run did");
            let capped = (Some(RunStatus::Capped), Some(cap));
            assert_eq!((s.rxm_status().run, s.rxm_status().cap), capped, "{cap:?}");
            s.raise_rxm_cap(1_000_000).expect("rxm available");
            assert_eq!(s.step_rxm(), Ok(false), "{cap:?}: more steps cannot resume it");
            assert_eq!((s.rxm_status().run, s.rxm_status().cap), capped, "{cap:?}");
            assert_eq!(s.rxm_value(), Ok(Decoded::Unfinished), "{cap:?}");
        }
    }

    /// A compile the step cap stopped has no value; the cursor reaches the same cap, a raise carries it to
    /// the halt, and the value is then decoded from the CURSOR — including the heap, which `[1, 2, 3]`
    /// needs and `compile`'s capped run never kept.
    #[test]
    fn a_raised_step_cap_carries_the_rxm_cursor_to_a_value() {
        let mut s = compile_rxm_capped("[1, 2, 3]", tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS });
        assert_eq!(s.rxm_status().total_steps, Some(3), "a capped run's total is where the cap fired");
        assert_eq!(s.rxm_value(), Ok(Decoded::Unfinished));
        assert_eq!(run_rxm_out(&mut s), 3);
        assert_eq!((s.rxm_status().run, s.rxm_status().cap), (Some(RunStatus::Capped), Some(RxmCap::Steps)));

        s.raise_rxm_cap(1_000_000).expect("rxm available");
        run_rxm_out(&mut s);
        assert_eq!((s.rxm_status().run, s.rxm_status().cap), (Some(RunStatus::Ended), None));
        assert_eq!(s.rxm_value(), Ok(Decoded::Value { text: "[1, 2, 3]".to_string() }));
    }

    /// A fault is an end and the leg's value, in spec §8's words: `head([])` types, and its `head` meets
    /// `nil` at instruction 1. From `compile`'s run the value is there at step 0; the cursor ends
    /// on the same fault; and a compile the step cap stopped short of it reaches it through a raise, with
    /// the fault then read off the cursor.
    #[test]
    fn a_fault_ends_the_rxm_run_and_is_its_value() {
        let fault = Decoded::Fault { message: "head of empty list at pc1".to_string() };
        let mut s = Session::compile("head([])", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.rxm_value(), Ok(fault.clone()), "compile's run faulted");
        run_rxm_out(&mut s);
        assert_eq!((s.rxm_status().run, s.rxm_status().cap), (Some(RunStatus::Ended), None), "a fault is an end");
        assert_eq!(s.rxm_value(), Ok(fault.clone()));

        let mut s = compile_rxm_capped("head([])", tm::rxm::Caps { steps: 1, ..tm::rxm::DEFAULT_CAPS });
        assert_eq!(s.rxm_value(), Ok(Decoded::Unfinished), "the cap stopped compile's run before the fault");
        run_rxm_out(&mut s);
        s.raise_rxm_cap(1_000_000).expect("rxm available");
        run_rxm_out(&mut s);
        assert_eq!(s.rxm_value(), Ok(fault), "the cursor's own fault, in the same words");
    }

    /// `|x| x + 1` types as a function, which `decode_rxm_ty` has no value for, and the rxm leg lowers and
    /// runs it to a halt — so its value is `Undecodable`, the fixture `a_function_valued_program_decodes_as
    /// _undecodable_on_both_legs` uses for the other two.
    #[test]
    fn a_function_valued_program_decodes_as_undecodable_on_the_rxm_leg() {
        let s = Session::compile("|x| x + 1", EncodingKind::Unary).session.expect("compiles");
        assert!(s.rxm_status().available, "the rxm lowering accepts this — against a decline this proves nothing");
        assert_eq!(s.rxm_value(), Ok(Decoded::Undecodable));
    }

    /// A value `decode_rxm_ty` builds but `decoded_value` refuses to print: every suffix of a 5,000-element
    /// list shares its cells, so the decode is small in memory and about 25 million nodes printed, past
    /// `MAX_PRINT_NODES`. The TM run is capped at ten steps, since the TM would otherwise simulate this for
    /// its whole budget; the rxm run is not.
    #[test]
    fn rxm_value_reports_too_large_to_print_for_a_logically_enormous_decode() {
        let src = "fn upto(n) { if n == 0 { nil } else { cons(n, upto(n - 1)) } } \
                   fn tails(xs) { if is_empty(xs) { nil } else { cons(xs, tails(tail(xs))) } } tails(upto(5000))";
        let tm_caps = tm::TmCaps { steps: 10, ..tm::TM_DEFAULT_CAPS };
        let s = Session::compile_with_caps(src, EncodingKind::Unary, None, tm_caps, tm::rxm::DEFAULT_CAPS)
            .session
            .expect("compiles");
        assert_eq!(s.rxm_status().run, Some(RunStatus::Running), "the leg is there");
        assert_eq!(s.rxm_value(), Ok(Decoded::TooLargeToPrint));
    }

    /// The frame at step 0 and at the end, through the session: nothing written, instruction 0 about to run
    /// and owned by the literal `40`; then `rr` holding 42 and nothing left to run.
    #[test]
    fn the_rxm_state_windows_the_cursor_and_names_its_owner() {
        let src = "let x = 40; x + 2";
        let mut s = Session::compile(src, EncodingKind::Unary).session.expect("compiles");
        let st = s.rxm_state(RXM_WHOLE).expect("rxm available");
        assert_eq!((st.step, st.pc, st.next, st.wrote), (0, 0, Some(0), None));
        let owner = st.source_node.and_then(|n| s.source_span(n)).map(|sp| &src[sp.start..sp.end]);
        assert_eq!(owner, Some("40"), "instruction 0's owner, through the session's own map");

        run_rxm_out(&mut s);
        let end = s.rxm_state(RXM_WHOLE).expect("rxm available");
        assert_eq!((end.step, end.rr.word.as_str(), end.next), (5, "42", None));
    }

    /// The link index carries one rxm owner per instruction the listing prints, and every instruction of a
    /// first-order program has one.
    #[test]
    fn the_link_index_carries_one_owner_per_listed_instruction() {
        let s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        let listing = s.rxm_program().expect("rxm available").listing;
        let owners = s.link_index(65_536).rxm_owner;
        assert_eq!(owners.len(), listing.len());
        assert!(owners.iter().all(|o| *o >= 0), "a first-order program owns every instruction: {owners:?}");
    }

    /// The rxm leg and the map index one lowering, on a program that lowers through `defunc`: the cursor's
    /// listing is the map's, line for line, and the link index's rxm column leaves unowned exactly the
    /// instructions `defunc` minted, at the same positions as the map.
    #[test]
    fn the_rxm_leg_and_the_map_index_one_lowering_through_defunc() {
        let s = Session::compile(MAP, EncodingKind::Unary).session.expect("compiles");
        let listing = s.rxm_program().expect("rxm available").listing;
        assert_eq!((listing.len(), &listing), (54, &s.map.tm_listing));
        let unowned: Vec<bool> = s.link_index(65_536).rxm_owner.iter().map(|o| *o < 0).collect();
        let minted: Vec<bool> = s.map.rxm_owner.iter().map(Option::is_none).collect();
        assert_eq!((unowned.iter().filter(|u| **u).count(), &unowned), (17, &minted));
    }

    // --- the rxm copy -------------------------------------------------------------------------------

    /// A higher-order program: `lower_rxm` refuses it and `defunc` rewrites it, so its rxm has labels
    /// `defunc` minted.
    const MAP: &str = "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } \
                       map([3, 1, 2], |x| x + 1)";

    /// Step a copy's cursor until it stops, and say how many steps it took.
    fn run_copy_out(sc: &mut RxmScratch) -> u64 {
        let mut steps = 0;
        while sc.step_rxm() {
            steps += 1;
        }
        steps
    }

    /// A copy of the program's text runs as the program does: the same status before a step, the same listing,
    /// the same value, and the same frame at every step but for its owner, which a copy has none of. Over a
    /// first-order program, a recursive one, one that faults, one with a heap, one `defunc` rewrote, and two
    /// whose type has a free variable, `List<t>` and `List<List<t>>`, whose headers name it as `Nat`.
    #[test]
    fn a_copy_of_the_programs_text_runs_as_the_program_does() {
        for src in ["let x = 40; x + 2", FACT3, "head([])", "[1, 2, 3]", MAP, "[]", "[[]]"] {
            let mut s = Session::compile(src, EncodingKind::Unary).session.expect("compiles");
            let text = s.rxm_text().expect("the rxm leg is there");
            let made = rxm_scratch(&text);
            assert_eq!(made.diagnostics, Vec::new(), "{src}");
            let mut sc = made.scratch.expect("the program's text builds a copy");
            assert_eq!(sc.rxm_status(), s.rxm_status(), "{src}");
            assert_eq!(Ok(sc.rxm_program()), s.rxm_program(), "{src}");
            assert_eq!(Ok(sc.rxm_value()), s.rxm_value(), "{src}");
            loop {
                let (mine, theirs) = (sc.rxm_state(RXM_WHOLE), s.rxm_state(RXM_WHOLE).expect("rxm available"));
                assert_eq!(mine.source_node, None, "{src}: a copy has no owners");
                assert_eq!(mine, RxmState { source_node: None, ..theirs }, "{src}");
                let (a, b) = (sc.step_rxm(), s.step_rxm().expect("rxm available"));
                assert_eq!(a, b, "{src}: the two stop together");
                if !a {
                    break;
                }
            }
            assert_eq!(sc.rxm_status(), s.rxm_status(), "{src}: and end together");
        }
    }

    /// The text carries the program's type as its header when a header can name it, a free variable as `Nat`, and
    /// none when it cannot: a function-typed program's copy has no type to decode by, so its value is the raw
    /// word, marked, where the program's own is `Undecodable`.
    #[test]
    fn a_copy_decodes_by_its_header_and_marks_a_raw_word_without_one() {
        let s = Session::compile("[1, 2, 3]", EncodingKind::Unary).session.expect("compiles");
        let text = s.rxm_text().expect("the rxm leg is there");
        assert!(text.starts_with("result List<Nat>\n"), "{text}");
        assert_eq!(
            rxm_scratch(&text).scratch.expect("builds").rxm_value(),
            Decoded::Value { text: "[1, 2, 3]".into() }
        );

        let s = Session::compile("[]", EncodingKind::Unary).session.expect("compiles");
        assert!(matches!(&s.ty, redextape_core::ty::Ty::List(t) if matches!(**t, redextape_core::ty::Ty::Var(_))));
        let text = s.rxm_text().expect("the rxm leg is there");
        assert!(text.starts_with("result List<Nat>\n"), "a free variable is written as `Nat`: {text}");

        let s = Session::compile("|x| x + 1", EncodingKind::Unary).session.expect("compiles");
        let text = s.rxm_text().expect("the rxm leg is there");
        assert!(!text.contains("result"), "a function type has no header: {text}");
        let sc = rxm_scratch(&text).scratch.expect("builds");
        assert_eq!(s.rxm_value(), Ok(Decoded::Undecodable), "the program's own value");
        assert!(matches!(sc.rxm_value(), Decoded::Value { text } if text.ends_with(" (no result type)")));

        let sc = rxm_scratch("\tli\trr, #42\n\thalt\n").scratch.expect("builds");
        assert_eq!(sc.rxm_value(), Decoded::Value { text: "42 (no result type)".into() });
    }

    /// No rxm leg, no text.
    #[test]
    fn a_declined_rxm_leg_has_no_text() {
        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let s = Session::compile(&src, EncodingKind::Unary).session.expect("a declined leg is still a session");
        assert!(!s.rxm_status().available, "the premise");
        assert_eq!(s.rxm_text(), None);
    }

    /// A copy refuses what `redextape run` refuses, and says why in the diagnostics its editor shows: a line
    /// that does not parse, a jump to nothing, a label defined twice.
    #[test]
    fn a_copy_refuses_a_parse_error_and_a_label_mistake() {
        for (text, message) in [
            ("\tbogus\n", "unknown mnemonic `bogus`"),
            ("\tjmp\tnowhere\n", "undefined label `nowhere`"),
            ("f:\nf:\n\thalt\n", "label `f` is already defined, and every jump to it reaches the first"),
        ] {
            let made = rxm_scratch(text);
            assert!(made.scratch.is_none(), "{text:?} builds nothing");
            let said: Vec<_> = made.diagnostics.iter().map(|d| d.message.as_str()).collect();
            assert_eq!(said, [message], "{text:?}");
        }
    }

    /// What a copy cannot refuse by name ends its run at step 0 instead, and the value says where: a register
    /// over the cap, and an empty program, whose first fetch runs past its end.
    #[test]
    fn a_register_over_the_cap_and_an_empty_program_fault_at_step_0() {
        for (text, fault) in [
            ("\tli\tr1000000, #0\n\thalt\n", "register index exceeds MAX_REGISTERS at pc0"),
            ("", "ran past end of program at pc0"),
        ] {
            let mut sc = rxm_scratch(text).scratch.expect("it parses and has no label to mark");
            assert_eq!(sc.rxm_status().total_steps, Some(0), "{text:?}");
            assert_eq!(sc.rxm_value(), Decoded::Fault { message: fault.into() }, "{text:?}");
            assert_eq!(run_copy_out(&mut sc), 0, "{text:?}");
            assert_eq!(sc.rxm_status().run, Some(RunStatus::Ended), "{text:?}");
        }
    }

    /// A copy the step cap stopped resumes under a raised cap to its value, read off the cursor.
    #[test]
    fn a_capped_copy_resumes_to_its_value() {
        let s = Session::compile("[1, 2, 3]", EncodingKind::Unary).session.expect("compiles");
        let text = s.rxm_text().expect("the rxm leg is there");
        let caps = tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS };
        let mut sc = rxm_scratch_with_caps(&text, caps).scratch.expect("builds");
        assert_eq!((sc.rxm_status().total_steps, sc.rxm_value()), (Some(3), Decoded::Unfinished));
        assert_eq!(run_copy_out(&mut sc), 3);
        assert_eq!(sc.rxm_status().cap, Some(RxmCap::Steps));
        sc.raise_rxm_cap(1_000_000);
        run_copy_out(&mut sc);
        assert_eq!(sc.rxm_value(), Decoded::Value { text: "[1, 2, 3]".into() });
    }

    /// `.rxm` text of exactly `bytes` bytes: one `halt`, and a comment to make up the rest.
    fn rxm_padded_to(bytes: usize) -> String {
        let text = format!("    halt\n;{}\n", "x".repeat(bytes - "    halt\n;\n".len()));
        assert_eq!(text.len(), bytes);
        text
    }

    /// The ceiling admits a file of exactly its size and refuses one byte more, before parsing it, in words that name
    /// both sizes.
    #[cfg(not(feature = "probe-rxm-copy"))]
    #[test]
    fn an_rxm_copy_at_the_ceiling_builds_and_one_byte_more_is_refused_unparsed() {
        let at = rxm_scratch(&rxm_padded_to(MAX_SCRATCH_RXM_BYTES));
        assert!(at.diagnostics.is_empty() && at.scratch.is_some(), "{:?}", at.diagnostics);
        let over = rxm_scratch(&rxm_padded_to(MAX_SCRATCH_RXM_BYTES + 1));
        assert!(over.scratch.is_none());
        let said: Vec<&str> = over.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            said,
            [format!(
                "this file is {} bytes; an rxm copy builds files up to {} bytes — `redextape run` has no such limit",
                grouped(MAX_SCRATCH_RXM_BYTES as u64 + 1),
                grouped(MAX_SCRATCH_RXM_BYTES as u64)
            )]
        );
        // UNPARSED: a file too long and with a label mistake hears only about its size.
        let both = rxm_scratch(&format!("\tjmp\tnowhere\n{}", rxm_padded_to(MAX_SCRATCH_RXM_BYTES)));
        assert_eq!(both.diagnostics.len(), 1, "{:?}", both.diagnostics);
        assert!(both.diagnostics[0].message.starts_with("this file is "), "{:?}", both.diagnostics);
    }

    /// The probe build parses what the product build refuses, so its probe can price both sides of the ceiling.
    #[cfg(feature = "probe-rxm-copy")]
    #[test]
    fn the_probe_build_parses_rxm_text_over_the_ceiling() {
        let over = rxm_scratch(&rxm_padded_to(MAX_SCRATCH_RXM_BYTES + 1));
        assert!(over.diagnostics.is_empty() && over.scratch.is_some(), "{:?}", over.diagnostics);
    }

    /// A session hands out no text a copy would refuse.
    #[test]
    fn a_session_hands_out_no_rxm_text_longer_than_the_limit() {
        let s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let text = s.rxm_text().expect("the rxm leg is there");
        assert_eq!(s.rxm_text_within(text.len()), Some(text.clone()), "exactly the limit is handed out");
        assert_eq!(s.rxm_text_within(text.len() - 1), None, "one byte over is not");
    }

    /// A copy runs under `COPY_CAPS`, not `DEFAULT_CAPS`: a `cons` a step stops heap-full at `COPY_CAPS.heap` cells, where
    /// `DEFAULT_CAPS` would run on to its step cap; and a thousand-word locals bank saved by every `call` stops with its
    /// saved frames full after `COPY_CAPS.mem` / 1,000 calls. Each allocates about what its cap allows.
    #[test]
    fn a_copy_runs_under_copy_caps() {
        let cons = format!("    nil\tr0\nloop:\n{}    jmp\tloop\n", "    cons\tr0, r1, r0\n".repeat(100));
        let mut sc = rxm_scratch(&cons).scratch.expect("builds");
        run_copy_out(&mut sc);
        let end = sc.rxm_state(RxmWindow { locals: 0, args: 0, frames: 0, cells: 0, boxes: 0, result: 0 });
        assert_eq!((sc.rxm_status().cap, end.heap_len), (Some(RxmCap::Heap), 2_000_000));

        let saved = "f:\n    li\tr999, #1\n    call\tf\n";
        let mut sc = rxm_scratch(saved).scratch.expect("builds");
        assert_eq!(
            sc.rxm_status().total_steps,
            Some(2 * 12_000 + 1),
            "12,000 calls, and the `li` before the refused one"
        );
        run_copy_out(&mut sc);
        assert_eq!(sc.rxm_status().cap, Some(RxmCap::Mem));
    }

    // --- the TM scratchpad -----------------------------------------------------------------------

    /// A hand-written unary incrementer with NO header — δ and a start state and nothing else, which is
    /// exactly the file `examples/tm_emit.rs`'s `run` declines. Copied from `tm/syntax.rs`'s own
    /// round-trip fixture rather than invented, so the text form it exercises is one that file already
    /// pins as representable.
    ///
    /// ON BLANK TAPES IT TAKES EXACTLY ONE STEP: the head reads `_`, which the second rule's `*`
    /// wildcard matches, writes `1`, stays put and goes to the accept state. That is short enough to
    /// assert the whole configuration and long enough that the cursor is genuinely stepped rather than
    /// merely constructed.
    const HEADERLESS_TM: &str = "\
; a hand-written incrementer, header-free
tapes 1
start scan

state scan:
  [1] -> write [*], move [R], goto scan
  [*] -> write [1], move [S], goto halt
state halt: accept
";

    /// **DECISION 6, WHERE `examples/tm_emit.rs` DECLINES THE SAME MACHINE** (its comment names
    /// this path). A headerless machine runs, from blank tapes, at `MIN_FIELD_WIDTH` — and
    /// `tm_status().header` is `false`, which is the ONLY thing that lets a pane tell an invented
    /// configuration from one the file asked for.
    ///
    /// THE WIDTH IS ASSERTED AGAINST THE CONSTANT AND AGAINST ITS VALUE. `MIN_FIELD_WIDTH` alone would
    /// stay green if the constant itself moved; `4` alone would break for a reason that has nothing to
    /// do with this code. Both together fail loudly for the right one — and a default taken from some
    /// other width (`MAX_FIELD_WIDTH`, say) fails with a concrete number rather than a shape error.
    #[test]
    fn a_headerless_machine_runs_from_blank_tapes_at_the_minimum_width() {
        let made = tm_scratch(HEADERLESS_TM);
        assert!(made.diagnostics.is_empty(), "a missing header is not a diagnostic: {:?}", made.diagnostics);
        let mut sc = made.scratch.expect("a headerless file is still a machine");

        let st = sc.tm_status();
        assert!(st.available, "the machine parsed, so the leg is there");
        assert!(st.reason.is_empty());
        assert!(!st.header, "this file carried no header, and the pane has to be able to say so");
        assert_eq!(st.width, tm::MIN_FIELD_WIDTH, "a headerless machine takes the narrowest width");
        assert_eq!(st.width, 4, "and `MIN_FIELD_WIDTH` is 4 — pinned so a moved constant is visible here");
        assert_eq!(st.run, RunStatus::Running, "a fresh cursor has not ended");

        // BLANK, not merely short: the one materialized cell is the blank symbol, so nothing was
        // seeded. This is the assertion a fabricated `init` would fail.
        let before = sc.tm_state(3);
        assert_eq!(before.step, 0);
        assert_eq!(before.window, vec![vec!['_']], "a headerless machine starts on blank tape");
        assert_eq!(before.source_node, None, "a scratch has no lowering, so no state can own a Core node");

        assert!(sc.step_tm(), "the wildcard rule fires on the blank");
        assert!(!sc.step_tm(), "and lands in the accept state, which has no rules");
        assert_eq!(sc.tm_status().run, RunStatus::Ended, "a halted machine has ended, not capped");

        let after = sc.tm_state(3);
        assert_eq!(after.step, 1);
        assert_eq!(after.window, vec![vec!['1']], "the rule wrote its mark");
        assert_eq!(sc.tm_program().width, tm::MIN_FIELD_WIDTH, "tmProgram and tmStatus must agree on the width");
        assert_eq!(sc.tm_program().tapes, 1);
    }

    /// **THE TEST THAT CATCHES A HEADERLESS DEFAULT LEAKING INTO THE MAPPED PATH.** A `.tm` file WITH a
    /// header, pasted into a scratch pane, must produce exactly what the `Session` path produces for
    /// the program it came from — same projection, same frame — because both go through the same
    /// `build_tm_leg`. If the scratch ever reached for `MIN_FIELD_WIDTH` or blank tapes when a header
    /// was present, this fails on the width and on the tapes at once.
    ///
    /// THE TEXT IS PRODUCED THE WAY `tm_emit emit` PRODUCES IT — `run_tm_described` then
    /// `print_tm_with` — rather than hand-written, so this also exercises the round trip a user
    /// actually performs: emit a file, paste it into a pane.
    ///
    /// **WHAT A MAP SUPPLIES IS ALL THAT MAY DIFFER, AND THE TWO ASSERTIONS THAT STRIP IT ARE WHAT SAY SO:**
    /// `source_node` on each state, and each state's `instr` with the `listing` and `labels` on the
    /// projection. That is the map's whole contract seen from the consumer side: the scratch passes `None` to
    /// `TmState::window` and to `TmProgram::of`, so it loses the sync anchor and the listing and nothing
    /// else. `core`'s
    /// `an_absent_map_zeroes_the_source_node_and_leaves_every_other_field_alone` pins the same property
    /// at the builder; this pins that the boundary actually wired it that way.
    #[test]
    fn a_headered_scratch_matches_the_session_path_except_for_the_source_node() {
        let src = "let x = 40; x + 2";
        let kind = EncodingKind::Unary;

        let (program, ds) = parser::parse(src);
        assert!(ds.is_empty(), "{ds:?}");
        let program = program.expect("the fixture parses");
        let ty = typeck::result_type(&program).expect("the fixture types");
        let enc = kind.at(tm::MIN_FIELD_WIDTH);
        let (core, _map) = SourceMap::build_from_program(&program, &*enc);
        let described =
            tm::run_tm_described(&core, kind, ty, tm::TM_DEFAULT_CAPS).expect("the fixture lowers and runs");
        let text = tm::print_tm_with(&described.machine, &described.header);

        let made = tm_scratch(&text);
        assert!(made.diagnostics.is_empty(), "an emitted file must reparse: {:?}", made.diagnostics);
        let mut sc = made.scratch.expect("an emitted file must reparse");

        let st = sc.tm_status();
        assert!(st.header, "this file HAS a header, and nothing invented its width");
        assert_eq!(st.width, 64, "the width the auto-fit chose, not `MIN_FIELD_WIDTH`");

        let mut s = Session::compile(src, kind).session.expect("compiles");
        assert_eq!(
            sc.tm_program(),
            without_map(s.tm_program().expect("TM available")),
            "same machine, same projection"
        );

        // Driven in lockstep rather than compared only at step 0: a wrong `init` can still agree on an
        // empty tape at step 0 and diverge the moment the machine reads one.
        //
        // `owned` IS LOAD-BEARING. If the mapped side resolved no owner anywhere in this window, both
        // sides would carry `source_node: None` and the struct-update assertion would hold for a reason
        // that has nothing to do with the scratch — a green test proving nothing, which is the trap
        // core's `tm_state_resolves_its_source_node_through_the_map` steps past the same way.
        let mut owned = 0usize;
        for step in 0..50u32 {
            let mapped = s.tm_state(3).expect("TM available");
            owned += usize::from(mapped.source_node.is_some());
            assert_eq!(
                sc.tm_state(3),
                TmState { source_node: None, ..mapped.clone() },
                "step {step}: the scratch loses `source_node` and must lose nothing else"
            );
            assert_eq!(sc.step_tm(), s.step_tm().expect("TM available"), "step {step}: the two must stop together");
        }
        assert!(owned > 0, "the mapped side resolved no owner in 50 steps, so the comparison proves nothing");
    }

    /// **`tm_text` MUST PRODUCE TEXT THAT REBUILDS THE SAME MACHINE, NOT MERELY TEXT THAT PARSES.**
    /// `a_headered_scratch_matches_the_session_path_except_for_the_source_node` already proves that
    /// property for text produced by a hand-assembled `print_tm_with` call. This proves it for the
    /// SHIPPED path — the method the app will actually call — which is the one that can regress.
    ///
    /// **THE WIDTH ASSERTION IS WHAT CATCHES A DROPPED HEADER.** Without one, `tm_scratch` falls back
    /// to `MIN_FIELD_WIDTH` (4) and blank tapes; this fixture's auto-fit chooses 64, so a header lost
    /// anywhere between `compile` and `print_tm_with` fails here rather than showing up as a machine
    /// that quietly computes nothing.
    #[test]
    fn tm_text_round_trips_through_tm_scratch_to_the_same_machine() {
        let src = "let x = 40; x + 2";
        let mut s = Session::compile(src, EncodingKind::Unary).session.expect("compiles");

        let text = s.tm_text().expect("an available TM leg has text");
        let made = tm_scratch(&text);
        assert!(made.diagnostics.is_empty(), "a printed machine must reparse: {:?}", made.diagnostics);
        let mut sc = made.scratch.expect("a printed machine must reparse");

        let st = sc.tm_status();
        assert!(st.header, "the header survived `compile` and reached the printer");
        assert_eq!(st.width, 64, "the auto-fit width, not `MIN_FIELD_WIDTH`");
        assert_eq!(
            sc.tm_program(),
            without_map(s.tm_program().expect("TM available")),
            "same machine, same projection"
        );

        // Lockstep rather than a step-0 comparison: a wrong `init` can agree on an empty tape at step 0
        // and diverge the moment the machine reads one.
        let mut owned = 0usize;
        for step in 0..50u32 {
            let mapped = s.tm_state(3).expect("TM available");
            owned += usize::from(mapped.source_node.is_some());
            assert_eq!(
                sc.tm_state(3),
                TmState { source_node: None, ..mapped.clone() },
                "step {step}: the scratch loses `source_node` and must lose nothing else"
            );
            assert_eq!(sc.step_tm(), s.step_tm().expect("TM available"), "step {step}: the two must stop together");
        }
        assert!(owned > 0, "the mapped side resolved no owner in 50 steps, so the comparison proves nothing");
    }

    /// **A DECLINED TM LEG HAS NO TEXT, AND `None` IS THE ONLY HONEST ANSWER.** There is no machine to
    /// print. This is the same condition `tm_program` answers `SessionError::TmAbsent` on, read off the
    /// same `Result`, so the two cannot disagree about whether a leg exists.
    #[test]
    fn a_declined_tm_leg_has_no_text() {
        let s = Session::compile("let mut n = 1; while n > 0 { n = n + 1; } n", EncodingKind::Unary)
            .session
            .expect("compiles");
        assert!(s.tm_program().is_err(), "this fixture's TM leg must decline for the test to mean anything");
        assert_eq!(s.tm_text(), None);
    }

    /// **A FUNCTION-VALUED PROGRAM'S TM LEG BUILDS — THE VIEW STILL SHOWS IT — BUT ITS TEXT IS
    /// WITHHELD.** `|x| x + 1` types as `(Nat) -> Nat`; `tm_program` proves the leg is genuinely there
    /// (unlike the declined-leg case above), and `tm_text` is `None` anyway because the header's
    /// `result` would have to name that type, which `ty::is_decodable` refuses and `parse_tm_full`
    /// would refuse to read back. `[]` (a free type variable, grounded to `Nat`) and an ordinary
    /// program are the positive controls: both still get text.
    #[test]
    fn tm_text_is_none_for_a_function_valued_program_and_some_for_others() {
        let fun = Session::compile("|x| x + 1", EncodingKind::Unary).session.expect("compiles");
        assert!(fun.tm_program().is_ok(), "this fixture's TM leg must build for the test to mean anything");
        assert_eq!(fun.tm_text(), None);
        assert!(!fun.tm_result_decodable());

        let var = Session::compile("[]", EncodingKind::Unary).session.expect("compiles");
        assert!(var.tm_text().is_some(), "a free type variable is grounded to `Nat`, and still gets text");
        assert!(var.tm_result_decodable());

        let ord = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        assert!(ord.tm_text().is_some());
        assert!(ord.tm_result_decodable());
    }

    /// **`TmScratchStatus` HAS EXACTLY THESE SIX FIELDS, AND A SEVENTH FAILS TO COMPILE HERE.** The
    /// field this type exists in order NOT to have is `total_steps` — `Session::tm_status` reports one
    /// from the run `compile` performed, and a scratch is stepped rather than described-run, so any
    /// value it put there would be invented. See `TmScratchStatus`'s own doc.
    ///
    /// **A DESTRUCTURING PATTERN RATHER THAN SIX FIELD READS, BECAUSE ONLY THE PATTERN IS EXHAUSTIVE.**
    /// Rust requires a struct pattern to name every field (or say `..`), so adding one to the type
    /// breaks this line with `missing field in pattern` — while six `assert_eq!(st.field, ..)` lines
    /// would happily keep passing beside a newly fabricated seventh.
    ///
    /// **ONLY THE PATTERN CATCHES A FABRICATED FIELD WHATEVER ITS TYPE.** `redextape-wire`'s
    /// `no_generated_type_carries_bigint` gate sees one only when it is an un-overridden `u64`, and
    /// `tests/browser.rs`'s wire assertion checks just that `total_steps` is undefined. So, outside this
    /// test, a `total_steps` overridden to `number | null` (as `Option<u64>` is) or not a `u64` at all
    /// would be caught only by that browser assertion, and such a field under any other name by neither.
    /// The browser tier needs Chrome and is skippable; the biggest trap on this type should not depend on
    /// a tier that can be skipped.
    #[test]
    fn the_tm_scratch_status_has_no_field_for_a_total_it_cannot_know() {
        let sc = tm_scratch(HEADERLESS_TM).scratch.expect("parses");
        let TmScratchStatus { available, reason, width, run, header, reduction } = sc.tm_status();
        assert!(available);
        assert!(reason.is_empty());
        assert_eq!(width, tm::MIN_FIELD_WIDTH);
        assert_eq!(run, RunStatus::Running);
        assert!(!header);
        assert_eq!(reduction, None);
    }

    /// Text that does not parse to a machine is diagnostics and a `None` scratch — and a MISSING HEADER
    /// is not one of those cases, which is the half worth pinning: `parse_tm_full` deliberately does not
    /// treat header absence as failure, and `a_headerless_machine_runs_from_blank_tapes_at_the_minimum
    /// _width` above depends on that staying true.
    #[test]
    fn unparseable_tm_text_yields_diagnostics_and_no_scratch() {
        let made = tm_scratch("tapes 1\nstart s\nstate s:\n  [*] -> write [*], move [S], goto nowhere\n");
        assert!(made.diagnostics.iter().any(|d| d.message.contains("nowhere")), "{:?}", made.diagnostics);
        assert!(made.scratch.is_none(), "an unresolvable goto leaves no machine to step");

        let garbage = tm_scratch("this is not a machine");
        assert!(!garbage.diagnostics.is_empty());
        assert!(garbage.scratch.is_none());
    }

    // --- the size ceiling -------------------------------------------------------------------------
    //
    // Two tests hold the ceiling and compile only without `probe-no-tm-scratch-ceiling`, which switches it off.
    // With it, one test holds what it does instead; `scripts/check-all.sh`'s leg for that feature runs it.

    /// `HEADERLESS_TM` padded with one comment line to exactly `bytes` bytes.
    fn padded_to(bytes: usize) -> String {
        let text = format!("{HEADERLESS_TM};{}\n", "x".repeat(bytes - HEADERLESS_TM.len() - 2));
        assert_eq!(text.len(), bytes);
        text
    }

    #[cfg(not(feature = "probe-no-tm-scratch-ceiling"))]
    #[test]
    fn a_file_at_the_ceiling_builds_and_one_byte_more_is_refused() {
        let at = tm_scratch(&padded_to(MAX_SCRATCH_TM_BYTES));
        assert!(at.diagnostics.is_empty(), "{:?}", at.diagnostics);
        assert!(at.scratch.is_some());

        let over = tm_scratch(&padded_to(MAX_SCRATCH_TM_BYTES + 1));
        assert!(over.scratch.is_none() && over.value.is_none());
        let messages: Vec<&str> = over.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            messages,
            vec![format!(
                "this file is {} bytes; a TM copy builds files up to {} bytes — `redextape run` has no such limit",
                grouped(MAX_SCRATCH_TM_BYTES as u64 + 1),
                grouped(MAX_SCRATCH_TM_BYTES as u64)
            )]
        );
    }

    /// Both copies' size refusals mark the whole file, not a place in it: one zero-width span at the origin.
    #[cfg(not(any(feature = "probe-no-tm-scratch-ceiling", feature = "probe-rxm-copy")))]
    #[test]
    fn a_copy_refused_for_its_size_marks_no_place_in_the_file() {
        let tm = tm_scratch(&padded_to(MAX_SCRATCH_TM_BYTES + 1)).diagnostics;
        let rxm = rxm_scratch(&rxm_padded_to(MAX_SCRATCH_RXM_BYTES + 1)).diagnostics;
        for (copy, said) in [("a TM copy", tm), ("an rxm copy", rxm)] {
            let spans: Vec<Span> = said.iter().map(|d| d.span).collect();
            assert_eq!(spans, [Span { start: 0, end: 0 }], "{copy}: {said:?}");
        }
    }

    /// Text that is both too long and not a machine hears only about its size: the parse never ran.
    #[cfg(not(feature = "probe-no-tm-scratch-ceiling"))]
    #[test]
    fn an_oversized_file_is_refused_before_it_is_parsed() {
        let text = format!("this is not a machine\n;{}\n", "x".repeat(MAX_SCRATCH_TM_BYTES));
        let made = tm_scratch(&text);
        assert_eq!(made.diagnostics.len(), 1, "{:?}", made.diagnostics);
        assert!(made.diagnostics[0].message.starts_with("this file is "), "{:?}", made.diagnostics);
    }

    /// With the check switched off, text over the ceiling is parsed like any other: a machine one byte over
    /// builds, and text that is not a machine hears about its parse, not its size. One comparison, so a failure
    /// shows both halves.
    #[cfg(feature = "probe-no-tm-scratch-ceiling")]
    #[test]
    fn the_probe_build_parses_text_over_the_ceiling() {
        let over = tm_scratch(&padded_to(MAX_SCRATCH_TM_BYTES + 1));
        let garbage = tm_scratch(&format!("this is not a machine\n;{}\n", "x".repeat(MAX_SCRATCH_TM_BYTES)));
        let sizes = |ds: &[Diagnostic]| ds.iter().filter(|d| d.message.starts_with("this file is ")).count();
        assert_eq!(
            (
                (over.scratch.is_some(), over.diagnostics.len()),
                (garbage.scratch.is_some(), garbage.diagnostics.is_empty(), sizes(&garbage.diagnostics))
            ),
            ((true, 0), (false, false, 0)),
            "{:?} {:?}",
            over.diagnostics,
            garbage.diagnostics
        );
    }

    // --- the value run ----------------------------------------------------------------------------

    /// `src` lowered, run, reduced through `stages` and printed: the text `redextape emit --reduce` writes,
    /// built here through the same core calls so no checked-in file can go stale under this test.
    fn reduced_text(src: &str, stages: &[tm::StageKind]) -> String {
        let (program, ds) = parser::parse(src);
        assert!(ds.is_empty(), "{ds:?}");
        let program = program.expect("the fixture parses");
        let ty = typeck::result_type(&program).expect("the fixture types");
        let kind = EncodingKind::Unary;
        let enc = kind.at(tm::MIN_FIELD_WIDTH);
        let (core, _map) = SourceMap::build_from_program(&program, &*enc);
        let described =
            tm::run_tm_described(&core, kind, ty, tm::TM_DEFAULT_CAPS).expect("the fixture lowers and runs");
        let (machine, header) = tm::reduce(&described, stages).expect("the fixture reduces");
        tm::print_tm_with(&machine, &header)
    }

    /// The steps a reduced text's header records.
    fn recorded_steps(text: &str) -> u64 {
        tm::parse_tm_full(text).header.and_then(|h| h.reduction).expect("a reduced text").steps
    }

    /// Run `value` out in one call and answer its end.
    fn run_out(value: &mut TmValueRun) -> (ValueRun, Decoded) {
        (value.run(u64::MAX), value.value())
    }

    /// `5 - 3` is 2 and not 0, so a decode that read the reduced tapes as lowered ones cannot pass
    /// by coincidence.
    #[test]
    fn every_stage_reads_the_programs_value() {
        for stage in tm::StageKind::ALL {
            let text = reduced_text("5 - 3", &[stage]);
            let mut value = tm_scratch(&text).value.expect("a reduced file has a header");
            let (end, got) = run_out(&mut value);
            assert_eq!(end.run, RunStatus::Ended, "{stage:?}");
            assert_eq!(end.steps, recorded_steps(&text), "{stage:?}: it ran exactly the steps its header records");
            assert_eq!(got, Decoded::Value { text: "2".into() }, "{stage:?}");
        }
    }

    /// Decision 2 at construction: no header, no result type, no value run — and still a scratch.
    #[test]
    fn a_headerless_file_builds_a_scratch_and_no_value_run() {
        let made = tm_scratch(HEADERLESS_TM);
        assert!(made.scratch.is_some());
        assert!(made.value.is_none());
    }

    /// A lowered file's value run agrees with the value `Session` decodes from its compile-time run.
    #[test]
    fn a_lowered_files_value_run_agrees_with_the_session() {
        let src = "let x = 40; x + 2";
        let s = Session::compile(src, EncodingKind::Unary).session.expect("compiles");
        let text = s.tm_text().expect("an available TM leg has text");
        let mut value = tm_scratch(&text).value.expect("an emitted file has a header");
        let (end, got) = run_out(&mut value);
        assert_eq!(end.run, RunStatus::Ended);
        assert_eq!(end.cap, tm::TM_DEFAULT_CAPS.steps, "a lowered file runs under the defaults");
        assert_eq!(got, s.tm_value().expect("TM available"));
        assert_eq!(got, Decoded::Value { text: "42".into() });
    }

    /// A TM copy of a program whose type has a free variable builds, and reads the program's value: the header
    /// writes the variable as `Nat`, since the copy's own parser refuses `result List<t1>`.
    #[test]
    fn a_tm_copy_of_a_polymorphic_program_builds_and_reads_its_value() {
        for (src, header) in [("[]", "result List<Nat>\n"), ("[[]]", "result List<List<Nat>>\n")] {
            let s = Session::compile(src, EncodingKind::Unary).session.expect("compiles");
            assert_ne!(redextape_core::ty::ground(s.ty.clone()), s.ty, "{src}: the premise, a free variable");
            let text = s.tm_text().expect("an available TM leg has text");
            let made = tm_scratch(&text);
            assert_eq!(made.diagnostics, Vec::new(), "{src}");
            assert!(made.scratch.is_some(), "{src}: the copy builds");
            assert!(text.contains(header), "{src}: the variable is written as `Nat`:\n{text}");
            let (end, got) = run_out(&mut made.value.expect("an emitted file has a header"));
            assert_eq!(end.run, RunStatus::Ended, "{src}");
            assert_eq!(got, s.tm_value().expect("TM available"), "{src}");
            assert_eq!(got, Decoded::Value { text: src.into() }, "{src}");
        }
    }

    /// The recorded count is exact: at it the run accepts, and one fewer is the file's fault.
    #[test]
    fn a_reduced_run_is_held_to_exactly_its_recorded_steps() {
        let text = reduced_text("5 - 3", &[tm::StageKind::Fold]);
        let n = recorded_steps(&text);
        let short = text.replace(&format!("steps {n}\n"), &format!("steps {}\n", n - 1));
        assert_ne!(short, text, "the fixture must carry a `steps` line to shorten");

        let (end, got) = run_out(&mut tm_scratch(&text).value.expect("header"));
        assert_eq!((end.run, got), (RunStatus::Ended, Decoded::Value { text: "2".into() }));

        let (end, got) = run_out(&mut tm_scratch(&short).value.expect("header"));
        assert_eq!(end.run, RunStatus::Capped);
        assert_eq!(end.cap, n - 1);
        assert_eq!(
            got,
            Decoded::Fault {
                message: format!(
                    "did not halt within the {} steps its header records, or 5,000,000 tape cells",
                    grouped(n - 1)
                )
            }
        );
    }

    /// The same hand-written stuck machine `redextape run`'s own test refuses.
    #[test]
    fn a_reduced_run_that_stops_outside_an_accept_state_is_a_fault() {
        let text = "tapes 1\nstart stuck\nversion 2\nencoding unary\nwidth 4\nslots 0\nresult Nat\n\
                    reduced single-tape 5\nsteps 1\n\nstate stuck:\n";
        let (_end, got) = run_out(&mut tm_scratch(text).value.expect("header"));
        assert_eq!(got, Decoded::Fault { message: "halted in `stuck`, which is not an accept state".into() });
    }

    /// A lowered file built at a width too narrow for its value halts in `overflow`, and its truncated
    /// tapes are a `Fault` rather than the value they would decode to.
    #[test]
    fn a_lowered_run_that_overflows_its_field_is_a_fault() {
        let program = parser::parse("40 + 2").0.expect("the fixture parses");
        let core = redextape_core::desugar::desugar(&program);
        let nat = redextape_core::ty::Ty::Nat;
        let d = tm::run_tm_described_at(&core, EncodingKind::Unary, nat, tm::TM_DEFAULT_CAPS, tm::MIN_FIELD_WIDTH)
            .expect("the fixture lays out");
        assert!(matches!(d.run, tm::TmRun::Overflow), "the premise: {:?}", d.run);
        let (_end, got) = run_out(&mut tm_scratch(&tm::print_tm_with(&d.machine, &d.header)).value.expect("header"));
        let message = "a number the machine stores (a value, an address or a call's return tag) outgrew the 4-cell \
                       tape field its header records; it needs a field wider than 4 cells";
        assert_eq!(got, Decoded::Fault { message: message.into() });
    }

    /// A decode that runs out of budget is a `Fault`, the tool's limit, where tapes that do not decode are
    /// `Undecodable`. Through `failure_value`, whose doc says why no run here reaches the budget.
    #[test]
    fn a_decode_out_of_budget_is_a_fault_and_a_mismatch_is_undecodable() {
        let value = tm_scratch(&reduced_text("5 - 3", &[tm::StageKind::Fold])).value.expect("header");
        assert_eq!(
            (
                value.failure_value(tm::RunFailure::Decode(tm::DecodeFailure::BudgetExhausted)),
                value.failure_value(tm::RunFailure::Decode(tm::DecodeFailure::Mismatch)),
            ),
            (
                Decoded::Fault {
                    message: "ran out of decode budget; the value may be fine, and this is the tool's limit".into()
                },
                Decoded::Undecodable,
            )
        );
    }

    /// Tapes that do not hold the header's result type are `Undecodable`, the same answer `Session` gives.
    #[test]
    fn tapes_that_do_not_hold_the_result_type_are_undecodable() {
        let text = reduced_text("5 - 3", &[tm::StageKind::Fold]).replace("result Nat\n", "result List<Nat>\n");
        let (end, got) = run_out(&mut tm_scratch(&text).value.expect("header"));
        assert_eq!(end.run, RunStatus::Ended);
        assert_eq!(got, Decoded::Undecodable);
    }

    #[test]
    fn a_value_run_is_unfinished_until_it_ends() {
        let text = reduced_text("5 - 3", &[tm::StageKind::Fold]);
        let mut value = tm_scratch(&text).value.expect("header");
        assert_eq!(value.value(), Decoded::Unfinished);
        assert_eq!(value.run(1).run, RunStatus::Running);
        assert_eq!(value.value(), Decoded::Unfinished);
    }

    /// How the worker slices the run does not change where it ends or what it reads.
    #[test]
    fn the_value_run_answers_the_same_in_any_chunking() {
        let text = reduced_text("5 - 3", &[tm::StageKind::SingleTape]);
        let mut answers = Vec::new();
        for budget in [1, 7, 1_000, u64::MAX] {
            let mut value = tm_scratch(&text).value.expect("header");
            let mut end = value.run(budget);
            while end.run == RunStatus::Running {
                end = value.run(budget);
            }
            answers.push((budget, end.steps, value.value()));
        }
        let want = (recorded_steps(&text), Decoded::Value { text: "2".into() });
        for (budget, steps, got) in answers {
            assert_eq!((steps, got), want.clone(), "in chunks of {budget}");
        }
    }

    /// The value run is a second cursor: running it out moves nothing the pane is watching.
    #[test]
    fn running_the_value_run_out_leaves_the_scratch_at_step_zero() {
        let text = reduced_text("5 - 3", &[tm::StageKind::Fold]);
        let made = tm_scratch(&text);
        let (sc, mut value) = (made.scratch.expect("parses"), made.value.expect("header"));
        let before = sc.tm_state(3);
        let (end, _) = run_out(&mut value);
        assert_eq!(end.run, RunStatus::Ended);
        assert_eq!(sc.tm_state(3), before);
        assert_eq!(sc.tm_state(3).step, 0);
    }

    #[test]
    fn a_reduced_scratch_reports_its_stages_and_recorded_steps() {
        let stages = [tm::StageKind::Fold, tm::StageKind::TwoSymbol];
        let text = reduced_text("5 - 3", &stages);
        let sc = tm_scratch(&text).scratch.expect("parses");
        assert_eq!(
            sc.tm_status().reduction,
            Some(ReductionStatus { stages: vec!["fold".into(), "two-symbol".into()], steps: recorded_steps(&text) })
        );
        let lowered =
            Session::compile("5 - 3", EncodingKind::Unary).session.expect("compiles").tm_text().expect("text");
        assert_eq!(tm_scratch(&lowered).scratch.expect("parses").tm_status().reduction, None);
    }

    /// Only a single-tape stage changes what a tape is; the bank names stay true through the fold and the bits.
    #[test]
    fn only_a_single_tape_stage_relabels_the_tapes() {
        let banks: Vec<String> = tm::TAPE_NAMES.iter().map(|&n| n.to_owned()).collect();
        let names =
            |stages: &[tm::StageKind]| tm_scratch(&reduced_text("5 - 3", stages)).scratch.expect("parses").tape_names();
        assert_eq!(names(&[tm::StageKind::Fold, tm::StageKind::TwoSymbol]), banks);
        assert_eq!(names(&[tm::StageKind::SingleTape]), vec!["5 tapes, interleaved".to_owned()]);
        assert_eq!(names(&[tm::StageKind::Fold, tm::StageKind::SingleTape]), vec!["5 tapes, interleaved".to_owned()]);
        // A STAGE AFTER THE SINGLE-TAPE ONE, so a label read off the last stage alone cannot pass: `5 - 3` through both
        // is 1,516,707 bytes, under `MAX_SCRATCH_TM_BYTES`.
        assert_eq!(
            names(&[tm::StageKind::SingleTape, tm::StageKind::TwoSymbol]),
            vec!["5 tapes, interleaved".to_owned()]
        );
        assert_eq!(
            tm_scratch(HEADERLESS_TM).scratch.expect("parses").tape_names(),
            banks,
            "a headerless file names no stages"
        );
    }

    /// `tapeSlice` speaks the same coordinates `tmState` reports, and names an absent tape rather than
    /// indexing out of bounds — the one error a scratch CAN produce, which is why it is the one method
    /// here that keeps a `Result`.
    #[test]
    fn a_scratch_tape_slice_agrees_with_its_window_and_refuses_an_absent_tape() {
        let mut sc = tm_scratch(HEADERLESS_TM).scratch.expect("parses");
        assert!(sc.step_tm());

        let st = sc.tm_state(3);
        let from = st.window_start[0];
        let got = sc.tape_slice(0, from, from + st.window[0].len()).expect("tape 0 exists");
        assert_eq!(got, st.window[0], "slice and window must agree in the same space");

        assert_eq!(
            sc.tape_slice(9, 0, 4),
            Err(SessionError::NoSuchTape { tape: 9, tapes: 1 }),
            "an absent tape must not index out of bounds"
        );
    }

    /// `Capped` and `raise_tm_cap` on a scratch, reached through `tm_scratch_with_caps` rather than by
    /// spending `TM_DEFAULT_CAPS`' five million δ-steps — the same affordance `compile_with_caps`
    /// exists to give the `Session` tests.
    ///
    /// THE FIXTURE NEVER HALTS: `scan` on a tape of marks moves right forever once it is seeded, and
    /// the seeding rule fires on the first blank. Two steps in, the three-step budget is spent.
    #[test]
    fn a_capped_scratch_machine_can_be_raised_and_continued() {
        let spin = "tapes 1\nstart go\n\nstate go:\n  [*] -> write [*], move [R], goto go\n";
        let caps = tm::TmCaps { steps: 3, cells: tm::TM_DEFAULT_CAPS.cells };
        let mut sc = tm_scratch_with_caps(spin, caps).scratch.expect("parses");

        let mut driven = 0;
        while sc.step_tm() {
            driven += 1;
        }
        assert_eq!(driven, 3, "the cursor spends exactly its budget");
        assert_eq!(sc.tm_status().run, RunStatus::Capped, "a spent budget is Capped, not Ended");

        sc.raise_tm_cap(2, 0);
        assert_eq!(sc.tm_status().run, RunStatus::Running, "continuing is honest here");
        assert!(sc.step_tm(), "and the raise really does let it proceed");
    }

    /// THE NUMBERS `tests/browser.rs` PINS, PINNED HERE TOO. That file asserts the values coming back
    /// across the wasm boundary are "the ones a native run produces", which is only a claim if a native
    /// run names the same ones. Both sides therefore hardcode this program's figures, and a change to
    /// either backend fails HERE first — natively, with a legible diff — rather than in a browser.
    #[test]
    fn the_reference_program_produces_the_figures_the_browser_test_pins() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");

        let p = s.tm_program().expect("TM available");
        assert_eq!(p.tapes, 5);
        assert_eq!(p.width, 64);
        assert_eq!(p.states.len(), 123);
        assert_eq!(p.start, 2);

        let mut delta = 0u64;
        while s.step_tm().expect("TM available") {
            delta += 1;
        }
        assert_eq!(delta, 2_870, "δ step count");
        assert_eq!(s.tm_state(3).expect("TM available").step, 2_870);

        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let mut beta = 0u64;
        while s.step_lambda().expect("λ available") {
            beta += 1;
        }
        assert_eq!(beta, 7, "β step count");

        // Church 42: `λf. λx.` then `f` applied 42 times. `40 + 2` is the whole point of the fixture.
        let text = s.lambda_state(usize::MAX).expect("λ available").text;
        assert!(text.starts_with("λf. λx. f "), "the normal form is Church 42, got {text:?}");
        assert_eq!(text.matches("f (").count() + 1, 42, "Church 42 applies `f` 42 times, got {text:?}");
    }

    /// The reference interpreter is the ground truth the three-way oracle checks both backends against.
    /// Surfacing it means a disagreement is visible in the product, not only in CI.
    #[test]
    fn evaluate_answers_the_reference_value() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let s = c.session.expect("compiles");
        assert_eq!(s.evaluate(), Decoded::Value { text: "42".to_string() });
    }

    /// A list renders through `format_value`, which is what the product shows. `Value` itself cannot
    /// cross: `Value::Closure` holds an `Env` and an `Rc<Core>`.
    #[test]
    fn evaluate_renders_a_list_through_format_value() {
        let c = Session::compile("[1, 2, 3]", EncodingKind::Unary);
        let s = c.session.expect("compiles");
        assert_eq!(s.evaluate(), Decoded::Value { text: "[1, 2, 3]".to_string() });
    }

    /// **THE HAZARD THIS TEST PINS.** `evaluate`/`evaluateWithBudget` are `#[wasm_bindgen]`-reachable
    /// from an ordinary user-typed program, and `format_value` is uncapped — a `tails`-shaped program
    /// builds a small-in-memory, logically enormous `Value` in O(m) interpreter steps (`Builtin::Tail`
    /// is an O(1) `Rc` clone) and the uncapped printer would then walk it forever. `decoded_of` routes
    /// every `Ok(v)` through `decoded_value`, which refuses past `MAX_PRINT_NODES` instead. Drives
    /// `decoded_of` directly with the fixture rather than running a program that builds one.
    #[test]
    fn evaluate_reports_too_large_to_print_for_a_logically_enormous_value() {
        assert_eq!(decoded_of(Ok(tiny_but_logically_enormous_dag())), Decoded::TooLargeToPrint);
    }

    /// `lambda_value` sibling of the test above. `lambda_value` calls `decoded_or_undecodable` directly
    /// with `decode_lambda_ty`'s answer, so driving THAT function with `Some(fixture)` exercises the
    /// exact code path `lambdaValue()` runs, without a reduction that could build the shared term
    /// itself.
    #[test]
    fn lambda_value_reports_too_large_to_print_for_a_logically_enormous_decode() {
        assert_eq!(decoded_or_undecodable(Some(tiny_but_logically_enormous_dag())), Decoded::TooLargeToPrint);
    }

    /// `tm_value` sibling of the test above. `tm_value` calls the SAME `decoded_or_undecodable` with
    /// `decode_tape_ty`'s answer — `decode_tape_ty` is the sharing-aware decode, so this is the sharpest
    /// of the three: a `tails`-shaped `.tm` program reaches this refusal at ~4,471 elements, far below
    /// any run cap.
    #[test]
    fn tm_value_reports_too_large_to_print_for_a_logically_enormous_decode() {
        assert_eq!(decoded_or_undecodable(Some(tiny_but_logically_enormous_dag())), Decoded::TooLargeToPrint);
    }

    /// `RunError::Runtime` must arrive as a message rather than as an abort.
    ///
    /// THE MESSAGE IS MATCHED ON A SUBSTRING, not merely checked non-empty. Every runtime fault carries
    /// a non-empty message — including "exceeded step budget" — so `!is_empty()` alone would stay green
    /// if `head([])` ever started faulting for some other reason entirely, proving only that SOMETHING
    /// went wrong. `head` is the word the intended fault names, and coupling to the full wording instead
    /// would make this a change-detector. Same convention as `every_session_error_says_what_went_wrong`.
    #[test]
    fn a_runtime_fault_is_reported_as_a_fault_not_an_abort() {
        let c = Session::compile("head([])", EncodingKind::Unary);
        let s = c.session.expect("the program is well-typed; it faults at runtime");
        match s.evaluate() {
            Decoded::Fault { message } => {
                assert!(message.contains("head"), "the fault must name what failed, got {message:?}");
            }
            other => panic!("expected a runtime fault, got {other:?}"),
        }
    }

    /// A BUDGET SMALLER THAN THE PROGRAM NEEDS FAULTS RATHER THAN RUNNING ON. The fixture is a runaway
    /// counter, which never terminates at all — so the only thing bounding `evaluate` on it is
    /// `DEFAULT_BUDGET`'s five million steps, spent inside one uninterruptible call.
    /// That is the freeze this method exists to let a caller bound.
    #[test]
    fn a_small_budget_faults_instead_of_running_long() {
        let s = Session::compile("let mut n = 1; while n > 0 { n = n + 1; } n", EncodingKind::Unary)
            .session
            .expect("a declined TM leg is still a session");
        match s.evaluate_with_budget(1_000) {
            Decoded::Fault { message } => {
                assert!(message.contains("budget"), "the fault must name what ran out, got {message:?}");
            }
            other => panic!("a nonterminating program under a 1,000-step budget must fault, got {other:?}"),
        }
    }

    /// A budget the program finishes inside changes NOTHING — same value, and same fault for a program
    /// that faults. That is what makes this a bound on the freeze rather than on the answer, and
    /// `head([])` is in the list so the agreement covers `Fault` and not only `Value`.
    #[test]
    fn a_generous_budget_answers_exactly_what_evaluate_answers() {
        for src in ["let x = 40; x + 2", "[1, 2, 3]", "true", "head([])"] {
            let s = Session::compile(src, EncodingKind::Unary).session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.evaluate_with_budget(1_000_000), s.evaluate(), "{src}: the budget changed the answer");
        }
    }

    /// `evaluate` reaches NEITHER middle state, and that asymmetry is the point of the reachability
    /// table in the design's §3: `interp::eval` answers a `Value` or a `RuntimeError`, with no decoding
    /// step to fail and no partial run to report.
    #[test]
    fn evaluate_never_answers_unfinished_or_undecodable() {
        for src in ["let x = 40; x + 2", "[1, 2, 3]", "true", "head([])"] {
            let c = Session::compile(src, EncodingKind::Unary);
            let s = c.session.unwrap_or_else(|| panic!("{src} compiles"));
            assert!(
                !matches!(s.evaluate(), Decoded::Unfinished | Decoded::Undecodable),
                "{src}: evaluate reached a state it has no producer for"
            );
        }
    }

    /// `RunError::Static` is unreachable from a Session method, and this is what makes that structural
    /// rather than incidental: a session exists only for a program with no error-severity diagnostics.
    #[test]
    fn a_session_never_exists_for_a_program_with_static_errors() {
        assert!(Session::compile("let x = ;", EncodingKind::Unary).session.is_none());
        assert!(Session::compile("1 + true", EncodingKind::Unary).session.is_none());
    }

    /// **EVERY STATE THE RUN BILLS TO AN INSTRUCTION RESOLVES — ITS INSTRUCTION, AND FOR A FIRST-ORDER PROGRAM ITS
    /// OWNER.** State names depend on the field width, so this holds only because `compile_at` builds its map at the
    /// width the run fitted or was pinned to (its doc has the numbers for a map built at `MIN_FIELD_WIDTH`).
    ///
    /// **THIS COUNTS RATHER THAN STEPPING UNTIL ONE STATE RESOLVES AN OWNER**, which a map built at
    /// `MIN_FIELD_WIDTH` passes with 47 of the sample's 121 billed states unresolved: the authority is
    /// `lower_tm_mapped` at the run's width, over a program lowered by `lower_rxm` and `defunc` rather than their
    /// `_mapped` twins the map uses, and every state must agree with it. Each fixture but the capped one runs wider
    /// than `MIN_FIELD_WIDTH`, or it could not tell the two widths apart.
    ///
    /// **EVERY ARM THAT YIELDS A LEG, AND THE DEFUNC ROAD.** A budget of 10 steps stops the sample in `HitCap` at the
    /// narrowest width (the fitting loop retries only an overflow); a pinned overflow is kept at 8. A program
    /// `lower_rxm` refuses reaches the TM half only through `defunc`, whose minted constructs own nothing: there
    /// every owned state is billed, and some billed states are not owned.
    #[test]
    fn every_billed_state_resolves_at_the_width_the_run_fitted() {
        let list20 = format!("[{}]", (1..=20).map(|n| n.to_string()).collect::<Vec<_>>().join(", "));
        let capped = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let higher = "fn apply2(f, x) { f(x) } fn add1(x) { x + 1 } apply2(add1, 5)";
        let overflows = "let x = 200; x + 100";
        for (src, kind, pin, caps, widens) in [
            ("let x = 40; x + 2", EncodingKind::Unary, None, tm::TM_DEFAULT_CAPS, true),
            ("let x = 40; x + 2", EncodingKind::Binary, None, tm::TM_DEFAULT_CAPS, true),
            (list20.as_str(), EncodingKind::Unary, None, tm::TM_DEFAULT_CAPS, true),
            ("let x = 40; x + 2", EncodingKind::Unary, None, capped, false),
            (higher, EncodingKind::Unary, None, tm::TM_DEFAULT_CAPS, true),
            // Pinned wider than auto's 8, on and off the widths auto tries, and a pinned run kept although it
            // overflows (300 needs nine bits).
            ("let x = 40; x + 2", EncodingKind::Binary, Some(16), tm::TM_DEFAULT_CAPS, true),
            ("let x = 40; x + 2", EncodingKind::Binary, Some(13), tm::TM_DEFAULT_CAPS, true),
            (overflows, EncodingKind::Binary, Some(8), tm::TM_DEFAULT_CAPS, true),
        ] {
            let s = Session::compile_with_caps(src, kind, pin, caps, tm::rxm::DEFAULT_CAPS).session.expect("compiles");
            let program = s.tm_program().expect("the TM leg runs this");
            if widens {
                assert!(program.width > tm::MIN_FIELD_WIDTH, "{src} {kind:?}: fits at the narrowest width");
            }
            if let Some(w) = pin {
                assert_eq!(program.width, w, "{src} {kind:?}: the pin is the width");
            }
            if src == overflows {
                assert!(matches!(s.run_end, RunEnd::Overflowed), "the premise: kept although it overflowed");
            }

            let (rxm, first_order) = match tm::lower_rxm(&s.core) {
                Ok(p) => (p, true),
                Err(tm::LowerError::Unsupported { .. }) => {
                    (tm::lower_rxm(&tm::defunc(&s.core).expect("defunc")).expect("lowers after defunc"), false)
                }
                Err(e) => panic!("{src}: the fixture lowers: {e:?}"),
            };
            let (machine, origins) = tm::lower_tm_mapped(&rxm, &*kind.at(program.width)).expect("the fixture lays out");
            assert_eq!(machine.states.len(), program.states.len(), "{src} {kind:?}: the run's machine");
            let (mut billed, mut owned) = (0, 0);
            for (s_id, (state, origin)) in program.states.iter().zip(&origins).enumerate() {
                assert_eq!(state.instr, *origin, "{src} {kind:?}: state {s_id} ({})", state.name);
                let has_owner = s.map.tm_owner(&state.name).is_some();
                assert!(
                    !has_owner || origin.is_some(),
                    "{src} {kind:?}: state {s_id} ({}) owned, unbilled",
                    state.name
                );
                if first_order {
                    assert_eq!(
                        has_owner,
                        origin.is_some(),
                        "{src} {kind:?}: state {s_id} ({}) billed, unowned",
                        state.name
                    );
                }
                billed += usize::from(origin.is_some());
                owned += usize::from(has_owner);
            }
            assert!(billed > 100, "{src} {kind:?}: {billed} billed states is too few to pin anything");
            if !first_order {
                assert!(owned > 0 && owned < billed, "{src} {kind:?}: {owned} of {billed} owned through defunc");
            }
            assert_eq!(program.listing, s.map.tm_listing, "{src} {kind:?}");
            assert_eq!(program.listing.len(), rxm.code.len(), "{src} {kind:?}: one line per instruction");
            assert_eq!(program.labels, rxm.labels, "{src} {kind:?}");
        }
    }
}
