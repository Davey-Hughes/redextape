//! A session's TM leg: the machine a flag set builds, the cursor that walks it, and every answer read off the two.
//! `session.rs` builds a leg, keeps it under its key and asks it; what a leg is made of stays here. A leg's fields open
//! to the crate, and `overflowed_at`, are open for `session.rs`'s tests alone.

use std::rc::Rc;

use redextape_core::language::Language;
use redextape_core::sourcemap::SourceMap;
use redextape_core::tm::machine::Machine;
use redextape_core::tm::rxm::RxmOutcome;
use redextape_core::tm::symbolic::{self, SymbolicCursor};
use redextape_core::tm::{self, EncodingKind, Symbol, Tape};
use redextape_core::trace::TmCursor;
use redextape_core::ty::Ty;
use redextape_core::viewmodel::{TapeRun, TmProgram, TmState, cells_light};
use redextape_wire::{Decoded, RunStatus, decoded_or_undecodable};

use crate::session::SessionError;

/// A TM leg, by the kind of machine it runs.
pub(crate) enum TmLeg {
    /// A unary or binary machine, whose cells hold a character each.
    Char(CharLeg),
    /// The symbolic machine, whose cells hold a number each.
    Symbolic(SymbolicLeg),
}

impl TmLeg {
    /// The machine as a renderer reads it, projected once, when the leg was built.
    pub(crate) fn program(&self) -> &TmProgram {
        match self {
            TmLeg::Char(leg) => &leg.program,
            TmLeg::Symbolic(leg) => &leg.program,
        }
    }

    /// Where the cursor's run stands.
    pub(crate) fn status(&self) -> RunStatus {
        match self {
            TmLeg::Char(leg) => tm_run_status(leg.cursor.status()),
            TmLeg::Symbolic(leg) => tm_run_status(leg.cursor.status()),
        }
    }

    /// Whether the run the leg was built from stopped at a cap, which the cursor, starting at step 0, cannot say.
    pub(crate) fn compile_capped(&self) -> bool {
        match self {
            TmLeg::Char(leg) => matches!(leg.run_end, RunEnd::NoHalt),
            TmLeg::Symbolic(leg) => matches!(leg.run_end, RunEnd::NoHalt),
        }
    }

    /// Steps the cursor has taken.
    pub(crate) fn steps_taken(&self) -> u64 {
        match self {
            TmLeg::Char(leg) => leg.cursor.steps_taken(),
            TmLeg::Symbolic(leg) => leg.cursor.steps_taken(),
        }
    }

    /// Advance the cursor one step; `false` once the run has halted or hit a cap.
    pub(crate) fn step(&mut self) -> bool {
        match self {
            TmLeg::Char(leg) => leg.cursor.next().is_some(),
            TmLeg::Symbolic(leg) => leg.cursor.step(),
        }
    }

    /// Extend the cursor's caps, additively and saturating.
    pub(crate) fn raise_cap(&mut self, extra_steps: u64, extra_cells: u64) {
        match self {
            TmLeg::Char(leg) => leg.cursor.raise_cap(extra_steps, extra_cells),
            TmLeg::Symbolic(leg) => leg.cursor.raise_cap(extra_steps, extra_cells),
        }
    }

    /// Back to step 0, under the caps the leg was built with rather than raised ones.
    pub(crate) fn rewind(&mut self) {
        match self {
            TmLeg::Char(leg) => leg.cursor = leg.start.cursor(),
            TmLeg::Symbolic(leg) => leg.cursor = SymbolicCursor::new(Rc::clone(&leg.machine), leg.caps),
        }
    }

    /// The cursor's machine with `radius` cells of tape round each head; `Session::tm_state` says when it names the
    /// result's cells. `map` is the leg's own, and resolves `source_node`.
    pub(crate) fn state(&self, map: &SourceMap, radius: usize, ty: &Ty, language: Language) -> TmState {
        match self {
            TmLeg::Char(leg) => leg.state(map, radius, ty, language),
            TmLeg::Symbolic(leg) => leg.state(map, radius, ty, language),
        }
    }

    /// The run's answer, read as a `ty` and written in `language`; `Session::tm_value` says what each outcome means.
    pub(crate) fn value(&self, ty: &Ty, language: Language) -> Decoded {
        match self {
            TmLeg::Char(leg) => leg.value(ty, language),
            TmLeg::Symbolic(leg) => leg.value(ty, language),
        }
    }

    /// Cells `from..to` of tape `tape`, each as its text, in the coordinates `state` reports `heads` in.
    ///
    /// # Errors
    ///
    /// `NoSuchTape` for a tape the machine does not have.
    pub(crate) fn tape_slice(&self, tape: usize, from: usize, to: usize) -> Result<Vec<String>, SessionError> {
        match self {
            TmLeg::Char(leg) => {
                Ok(tape_at(leg.cursor.tapes(), tape)?.slice(from, to).into_iter().map(String::from).collect())
            }
            TmLeg::Symbolic(leg) => {
                Ok(tape_at(leg.cursor.tapes(), tape)?.slice(from, to).iter().map(ToString::to_string).collect())
            }
        }
    }
}

fn tape_at<T>(tapes: &[T], tape: usize) -> Result<&T, SessionError> {
    tapes.get(tape).ok_or(SessionError::NoSuchTape { tape, tapes: tapes.len() })
}

/// A frame's `TmState::result`: `runs`, unless there are none or `answer`, the value they are of, does not print.
fn lit_cells(runs: Vec<(usize, usize)>, answer: impl FnOnce() -> Decoded) -> Option<Vec<TapeRun>> {
    let lit = !runs.is_empty() && matches!(answer(), Decoded::Value { .. });
    lit.then(|| runs.into_iter().map(|(from, to)| TapeRun { from, to }).collect())
}

/// The leg of every run of a unary or binary machine that a session keeps: one that halted, one a cap stopped, and a
/// pinned width's that overflowed build the same program and cursor, and differ only in `run_end`.
pub(crate) struct CharLeg {
    /// Projected ONCE, by `new`, and never per step. The `map` demo is 3,203 states over 344,999 steps; re-projecting
    /// per `tmState` is the cost the `TmProgram`/`TmState` split exists to avoid.
    program: TmProgram,
    pub(crate) cursor: TmCursor<Rc<Machine>>,
    /// The field width the machine was built at, which `value`'s overflow fault names.
    width: usize,
    start: TmStart,
    /// The encoding the tapes were produced under. NO WIDTH IS KEPT ALONGSIDE IT FOR THE DECODE: `TmRun::Ran`'s own
    /// doc records that both encodings decode structurally, delimiter to delimiter, so any instance
    /// decodes tapes produced at any width.
    pub(crate) kind: EncodingKind,
    /// `Pinned` when the leg was handed its width, `Fit` when it fitted one. Only the words of
    /// `value`'s overflow fault depend on it: a caller who pinned a width gets a wider width or auto to choose
    /// from, while an auto-fit run is not fitted again.
    width_from: FieldFrom,
    /// How the run the leg was built from ended: see `RunEnd`.
    ///
    /// **WRITTEN ONCE, BY `new`, AND NEVER UPDATED.** A cap raised afterwards can carry the CURSOR
    /// to a halt, and that halt is not recorded here; `value` reads the cursor as a fallback for
    /// exactly that case. Nothing else may treat this field as "has the run finished" — `TmLeg::status`
    /// is the only honest answer to that question.
    pub(crate) run_end: RunEnd<Vec<Tape>>,
}

impl CharLeg {
    /// The leg of a run of `machine` under `caps` that ended as `run_end` says, its cursor at step 0.
    ///
    /// `caps` IS THE BUDGET THE DESCRIBED RUN ALREADY SPENT, handed on so the cursor starts life with the
    /// same one. A cursor budgeted differently from the run whose outcome the session reports would stop
    /// somewhere that outcome never mentions.
    ///
    /// `tm_map` IS THIS LEG'S OWN, BUILT AT `header.width` — `Session::char_entry` says why it has to be — and
    /// gives the projection each state's instruction and the listing.
    pub(crate) fn new(
        kind: EncodingKind,
        width_from: FieldFrom,
        header: &tm::TmHeader,
        machine: Machine,
        caps: tm::TmCaps,
        run_end: RunEnd<Vec<Tape>>,
        tm_map: &SourceMap,
    ) -> CharLeg {
        let program = TmProgram::of(&machine, header.width, Some(tm_map));
        let init = header.init(machine.tapes);
        let start = TmStart { machine: Rc::new(machine), init, caps };
        CharLeg { program, cursor: start.cursor(), width: header.width, start, kind, width_from, run_end }
    }

    fn state(&self, map: &SourceMap, radius: usize, ty: &Ty, language: Language) -> TmState {
        let c = &self.cursor;
        let mut state = TmState::window(c, Some(map), radius);
        // The accept state rather than `TmStatus::Halted`: the cursor reports the halt only from the step call after
        // the one that reached that state, a call that takes no step, so a recorder taking one frame per step taken
        // records the accept state's frame last and none with the status set. The overflow guard is not an accept
        // state, so a run halted there, whose fields are cut to its width, names no cells.
        if cells_light(ty) && c.machine().states.get(c.state() as usize).is_some_and(|s| s.accept) {
            let enc = self.kind.at(tm::MIN_FIELD_WIDTH);
            // `value`'s decode of the cursor's own tapes, not `value`, which answers `Unfinished` on this frame
            // for a run its own cap stopped: it reads the cursor only once the cursor reports the halt.
            state.result = lit_cells(tm::result_heap_runs(c.tapes(), ty, &*enc), || {
                decoded_or_undecodable(tm::decode_tape_ty_opaque(c.tapes(), ty, &*enc), ty, language)
            });
        }
        state
    }

    fn value(&self, ty: &Ty, language: Language) -> Decoded {
        let cursor = &self.cursor;
        let tapes: &[Tape] = match &self.run_end {
            // Answered from the moment the leg is ensured, as a halted run's value is: `Unfinished` would read as a
            // run stopped at a cap.
            RunEnd::Overflowed => return overflowed_at(self.width, self.width_from),
            RunEnd::Halted(t) => t,
            // Only the cursor can be here: `Halted` holds a `TmRun::Ran`, which never ended in the guard.
            RunEnd::NoHalt
                if cursor.status() == Some(tm::TmStatus::Halted)
                    && tm::is_overflow_guard(cursor.machine(), cursor.state()) =>
            {
                return overflowed_at(self.width, self.width_from);
            }
            RunEnd::NoHalt if cursor.status() == Some(tm::TmStatus::Halted) => cursor.tapes(),
            RunEnd::NoHalt => return Decoded::Unfinished,
        };
        let enc = self.kind.at(tm::MIN_FIELD_WIDTH);
        decoded_or_undecodable(tm::decode_tape_ty_opaque(tapes, ty, &*enc), ty, language)
    }
}

/// What a char leg's cursor was opened from, kept so that a rewind opens the same cursor again.
struct TmStart {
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

/// The leg of every run of the symbolic machine that a session keeps. One that halted in `overflow` is always kept, as
/// a pinned width's is: there is no width to fit, so it is the program's fault, to be stepped to.
pub(crate) struct SymbolicLeg {
    program: TmProgram,
    pub(crate) cursor: SymbolicCursor<Rc<symbolic::Machine>>,
    /// What `cursor` was opened from, kept so that a rewind opens the same cursor again.
    machine: Rc<symbolic::Machine>,
    caps: tm::TmCaps,
    run_end: RunEnd<RxmOutcome>,
}

impl SymbolicLeg {
    /// Runs `machine` under `caps`: the leg of that run, its cursor at step 0, and the steps the run took. `tm_map`
    /// is this leg's own, of the lowering that gave `machine`.
    pub(crate) fn run(machine: symbolic::Machine, caps: tm::TmCaps, tm_map: &SourceMap) -> (SymbolicLeg, u64) {
        let end = symbolic::simulate(&machine, caps, &mut |_| {});
        let run_end = match end.status {
            tm::TmStatus::HitCap => RunEnd::NoHalt,
            tm::TmStatus::Halted if machine.is_overflow(end.state) => RunEnd::Overflowed,
            tm::TmStatus::Halted => RunEnd::Halted(symbolic::outcome(&machine, &end.tapes)),
        };
        let program = TmProgram::of_symbolic(&machine, Some(tm_map));
        let machine = Rc::new(machine);
        let cursor = SymbolicCursor::new(Rc::clone(&machine), caps);
        (SymbolicLeg { program, cursor, machine, caps, run_end }, end.steps)
    }

    /// `CharLeg::state` says why it asks for the accept state and decodes the cursor's own tapes.
    fn state(&self, map: &SourceMap, radius: usize, ty: &Ty, language: Language) -> TmState {
        let c = &self.cursor;
        let mut state = TmState::window_symbolic(c, Some(map), radius);
        if cells_light(ty) && c.machine().states.get(c.state() as usize).is_some_and(|s| s.accept) {
            state.result = lit_cells(symbolic::result_heap_runs(c.machine(), c.tapes(), ty), || {
                decoded_outcome(&symbolic::outcome(c.machine(), c.tapes()), ty, language)
            });
        }
        state
    }

    fn value(&self, ty: &Ty, language: Language) -> Decoded {
        let c = &self.cursor;
        match &self.run_end {
            RunEnd::Halted(outcome) => decoded_outcome(outcome, ty, language),
            RunEnd::Overflowed => signed_overflow(),
            RunEnd::NoHalt if c.status() != Some(tm::TmStatus::Halted) => Decoded::Unfinished,
            RunEnd::NoHalt if c.machine().is_overflow(c.state()) => signed_overflow(),
            RunEnd::NoHalt => decoded_outcome(&symbolic::outcome(c.machine(), c.tapes()), ty, language),
        }
    }
}

fn decoded_outcome(outcome: &RxmOutcome, ty: &Ty, language: Language) -> Decoded {
    decoded_or_undecodable(tm::decode_rxm_ty_opaque(outcome, ty), ty, language)
}

/// The answer for a symbolic machine that halted in `overflow`. It names no width, which that machine does not have.
fn signed_overflow() -> Decoded {
    Decoded::Fault { message: format!("integer overflow: {}", symbolic::SIGNED_OVERFLOW) }
}

/// How the run a leg was built from ended, which is all the leg's `value` needs of it. `T` is what a halt leaves to
/// decode: a char machine's final tapes, or the symbolic machine's `RxmOutcome`.
///
/// **ONE FIELD, NOT THE FINAL TAPES BESIDE AN OVERFLOW FLAG.** Two fields for one fact can disagree, and "final
/// tapes from a run that overflowed" is a state no run reaches but two fields could spell.
#[derive(Debug)]
pub(crate) enum RunEnd<T> {
    /// The run halted, and left this.
    Halted(T),
    /// The run halted in its overflow guard. Its tapes are not kept: a pinned width's hold fields cut to the width,
    /// and a symbolic machine's an `rr` the answer never reached, which decode without complaint to a wrong value.
    Overflowed,
    /// No final configuration: the run hit a cap. The leg's `value` answers `Unfinished`, rather than `Undecodable`,
    /// until a raised cap carries the cursor to a halt.
    NoHalt,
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
}

/// The answer for a machine that halted in its overflow guard at `width`: a fault, never the value its cut fields
/// decode to. Nothing is fitted or run again, so below the widest width the words point at a wider one. At it they
/// say only that the program may be fine: a number too wide for the encoding and a signed result past 64 bits, which
/// is the program's own fault, halt there alike. A pinned width's pointer is the width select's other choices, to try
/// rather than promised: some programs fit no width.
pub(crate) fn overflowed_at(width: usize, from: FieldFrom) -> Decoded {
    let what = tm::OVERFLOWING_NUMBER;
    let field = match from {
        FieldFrom::Fit => format!("the {width}-cell tape field this run was fitted to"),
        FieldFrom::Pinned => format!("the {width}-cell tape field chosen for this run"),
    };
    let message = if width >= tm::MAX_FIELD_WIDTH {
        format!("{what} outgrew {field}, the widest there is; the program may be fine")
    } else if from == FieldFrom::Pinned {
        format!("{what} outgrew {field}; try a wider width, or auto")
    } else {
        format!("{what} outgrew {field}; it needs a field wider than {width} cells")
    };
    Decoded::Fault { message }
}
