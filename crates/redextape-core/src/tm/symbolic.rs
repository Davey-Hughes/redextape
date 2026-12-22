//! The symbolic Turing machine, a third machine beside unary and binary whose cells hold whole
//! numbers, so that `add rr, r0, r1` is the one rule `rr := r0 + r1`. See
//! `docs/superpowers/specs/2026-12-18-symbolic-tm-design.md`.
//!
//! It is still a Turing machine. It has a fixed list of tapes and finitely many states, a step reads
//! only the cells under the heads, and each head moves at most one cell a step; a tape that holds one
//! value never moves its head at all. A cell holds the blank, the mark, a `u64` or an `i64`, so the
//! alphabet is finite, if large, and a rule's guard and expressions write in one line the finite set of
//! plain transitions they stand for. `Machine::validate` checks the parts of this a machine can break.

mod lower;
mod machine;
mod sim;

pub use lower::{Lowering, MAX_REG_TAPES, RegTapes, RegTapesError, lower, lower_with, resolve_reg_tapes};
pub use machine::{Cell, Expr, Machine, Pat, Rule, State, TapeRole, Write};
pub use sim::{Final, Tape, initial_tapes, simulate};

use crate::core::Core;
use crate::tm::{LowerError, OptConfig, Program, Reg, RxmForm, RxmOutcome, TmCaps, TmStatus, lower_program_as};

/// How a run of the symbolic machine ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymbolicRun {
    /// Halted, in `halt` or in a state none of whose rules matched, after `steps` steps.
    Ran { outcome: RxmOutcome, steps: u64 },
    /// Met the step or cell cap. A fault spins until the step cap, so it ends here, as on the char
    /// machines.
    HitCap,
    /// Halted in `overflow`: a signed result, or a `Nat` turned into an `Int`, that no `i64` holds. The
    /// char machines end such a run in their overflow guard too.
    Overflow,
    /// `lower_with` refused the program: its machine would pass `MAX_MACHINE_STATES`, or the lowering found no
    /// tape for a register the program names.
    TooLarge,
    /// The program has no rxm lowering.
    LowerError(LowerError),
}

/// A run's final tapes as rxm's outcome, for rxm's decoders: `rr`'s cell, where `Machine::reg_cell`
/// puts it, and HEAP's pairs, cells `(2j, 2j + 1)` from cell 0 while both are numbers. A signed number
/// goes in as its word, which those decoders read as two's complement. A machine without a cell for
/// `rr` reads 0 there, as rxm reads a register never written.
#[must_use]
pub fn outcome(m: &Machine, tapes: &[Tape]) -> RxmOutcome {
    let tape = |role: &TapeRole| m.tapes.iter().position(|r| r == role).and_then(|t| tapes.get(t));
    // A cell counts from where the head began, so `rr`'s cell is found wherever the head ended.
    let rr = m.reg_cell(Reg::Rr).and_then(|(t, k)| tapes.get(t).map(|cells| cells.cell(k)));
    let result = rr.and_then(Cell::word).unwrap_or(0);
    let mut heap = Vec::new();
    if let Some(cells) = tape(&TapeRole::Heap) {
        let mut j = 0;
        while let (Some(head), Some(tail)) = (cells.cell(j).word(), cells.cell(j + 1).word()) {
            heap.push((head, tail));
            j += 2;
        }
    }
    RxmOutcome { result, heap }
}

/// Lowers `prog` with the register tapes `reg_tapes` resolves to and full-bank `Call` frames, and runs it
/// under `caps`.
///
/// # Errors
///
/// `resolve_reg_tapes`'s, for a count it refuses.
pub fn run_symbolic_program(prog: &Program, reg_tapes: RegTapes, caps: TmCaps) -> Result<SymbolicRun, RegTapesError> {
    run_symbolic_program_with(prog, OptConfig::default(), reg_tapes, caps)
}

/// `run_symbolic_program` over a program `lower_program_with` lowered under `config`, laid out with the
/// `Call` frames `OptConfig::frame_mode` picks.
///
/// # Errors
///
/// As `run_symbolic_program`.
pub fn run_symbolic_program_with(
    prog: &Program,
    config: OptConfig,
    reg_tapes: RegTapes,
    caps: TmCaps,
) -> Result<SymbolicRun, RegTapesError> {
    let Some(lowering) = lower_with(prog, resolve_reg_tapes(prog, reg_tapes)?, config.frame_mode()) else {
        return Ok(SymbolicRun::TooLarge);
    };
    let end = simulate(&lowering.machine, caps, &mut |_| {});
    Ok(match end.status {
        TmStatus::Halted if lowering.machine.is_overflow(end.state) => SymbolicRun::Overflow,
        TmStatus::Halted => SymbolicRun::Ran { outcome: outcome(&lowering.machine, &end.tapes), steps: end.steps },
        TmStatus::HitCap => SymbolicRun::HitCap,
    })
}

/// Lowers `core` to rxm in `form` and runs it with the `Call` frames that form's machines take, as
/// `run_symbolic_program_with` does.
///
/// # Errors
///
/// `resolve_reg_tapes`'s, for a count it refuses, whether or not `core` lowers to rxm.
pub fn run_symbolic(
    core: &Core,
    form: RxmForm,
    reg_tapes: RegTapes,
    caps: TmCaps,
) -> Result<SymbolicRun, RegTapesError> {
    lower::in_range(reg_tapes)?;
    match lower_program_as(core, form) {
        Ok(prog) => run_symbolic_program_with(&prog, OptConfig::for_level(form.level()), reg_tapes, caps),
        Err(e) => Ok(SymbolicRun::LowerError(e)),
    }
}
