//! One step-event vocabulary over both backends (§9), stepped lazily so a renderer never holds the
//! whole run. Materializing is not viable: `sim::Step` copies every tape each step.
//!
//! The rxm cursor lives here too, lazy in the same way, and is deliberately OUTSIDE that vocabulary:
//! `RxmCursor` yields its own `RxmStep`, never a `StepEvent`, for the reason its module doc gives.
//!
//! THE TM DELTA IS A RULE REFERENCE, NOT A COPY OF ITS EFFECTS. The machine is immutable for the
//! duration of a run, so `(state, rule)` determines the writes and head moves — they are recoverable
//! as `m.states[state].rules[rule]`. That makes the variant 8 bytes with no allocation, and it carries
//! NO tape-count assumption: `TAPES` is the lowering's convention, but `Machine::tapes` is a runtime
//! field and `parse_tm_full` accepts a hand-written machine declaring any count, so a fixed-size
//! `[Option<Symbol>; TAPES]` array would silently mis-shape every such machine.
//!
//! The λ variant does allocate a small `Vec` (`Path`). Accepted rather than optimized: `Path` is what
//! the reducer already produces, and an inline-capacity alternative would need a dependency core is
//! not allowed.

use crate::lambda::reduce::{MAX_TERM_DEPTH, Owner, depth_exceeds, has_redex, reduce_step};
use crate::lambda::{LambdaTerm, Path, Status};
use crate::tm::machine::{Machine, StateId, Symbol};
use crate::tm::sim::{Caps as TmCaps, Status as TmStatus, Tape, apply, rule_matches};
use std::borrow::Borrow;

mod rxm_cursor;
mod zipper;

pub(crate) use rxm_cursor::eval_bin;
pub use rxm_cursor::{
    ArithFault, RxmCap, RxmCursor, RxmFrame, RxmStatus, RxmStep, WordTag, checked_div, checked_iadd, checked_idiv,
    checked_imod, checked_imul, checked_int_to_nat, checked_isub, checked_mod, checked_nat_to_int,
};
pub use zipper::ZipperCursor;

/// One step of either backend. `Delta`'s `state` is the state BEFORE the transition, matching the
/// convention `sim::Step` and `lambda::reduce::Step` already use.
///
/// **`Beta::owner` IS PART OF THE EVENT, NOT A QUESTION ASKABLE AFTERWARDS.** The redex `App` and its
/// `Abs` are consumed by the contraction, so nothing about the term a consumer holds after the step can
/// recover which construct the step belonged to. It has to ride the event. That also makes it the
/// quantity `tests/zipper_equivalence.rs` holds the two β-loops equal on, since that gate compares whole
/// `StepEvent`s — see `ZipperCursor::reduce_here` for why the zipper computes it by a different route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepEvent {
    Beta { redex: Path, owner: Owner },
    Delta { state: StateId, rule: u32 },
}

/// Lazy β-reduction. Holds one term, never a history — O(1) in the number of steps, where
/// `lambda::reduce_trace` is O(steps) by contract. `reduce_trace` is written over this cursor, so the
/// β-stepping loop exists once in the crate.
///
/// **`Clone` IS A CHECKPOINT.** Every field is an `Rc`-backed term or a few words, so a clone costs a
/// refcount bump and shares the whole term with the original; `LambdaCheckpoints` keeps one per
/// interval and replays from it.
#[derive(Clone)]
pub struct LambdaCursor {
    current: LambdaTerm,
    steps: u64,
    cap: u64,
    status: Option<Status>,
    /// Set only when the DEPTH GUARD, not the step cap, produced the current `HitCap` — the two
    /// producers `raise_cap`'s doc distinguishes. See `raise_cap` for why this matters.
    depth_capped: bool,
    /// The last step's redex path and owner.
    ///
    /// **CAPTURED AT THE STEP BECAUSE THE NODE IS GONE AFTERWARDS.** `beta` consumes the redex `App`
    /// and its `Abs`, so no question asked of `current` after the fact can recover either. This is a
    /// hard constraint on the delivery shape, not a caching convenience — see design §3.5.
    last_redex: Option<Path>,
    last_owner: Owner,
}

impl LambdaCursor {
    #[must_use]
    pub fn new(t: &LambdaTerm, cap: u64) -> LambdaCursor {
        LambdaCursor {
            current: t.clone(),
            steps: 0,
            cap,
            status: None,
            depth_capped: false,
            last_redex: None,
            last_owner: Owner::None,
        }
    }

    /// The path to the redex contracted by the most recent step, or `None` before any step.
    #[must_use]
    pub fn last_redex(&self) -> Option<&Path> {
        self.last_redex.as_ref()
    }

    /// The source construct the most recent step belonged to. `Owner::None` before any step, which is
    /// the same answer as "the step belonged to no construct" — indistinguishable, and correctly so:
    /// a frame at step 0 has no step to attribute.
    #[must_use]
    pub fn last_owner(&self) -> Owner {
        self.last_owner
    }

    /// The term as of the last emitted event (the initial term before the first `next`).
    #[must_use]
    pub fn term(&self) -> &LambdaTerm {
        &self.current
    }

    #[must_use]
    pub fn steps_taken(&self) -> u64 {
        self.steps
    }

    /// `None` while the run may still advance; `Some` once it has ended, saying why.
    #[must_use]
    pub fn status(&self) -> Option<Status> {
        self.status
    }

    /// Whether the CURRENT `HitCap` came from the depth guard rather than the step cap — i.e. whether
    /// `raise_cap` can do anything for this run.
    ///
    /// THIS EXISTS SO A CALLER CAN OFFER "CONTINUE" HONESTLY. `status()` reports `HitCap` for both
    /// producers, and `raise_cap` already refuses to clear the depth one (see its doc) — but a UI
    /// reading only `status()` cannot tell them apart, so it would render a "continue" button that
    /// provably cannot advance the run. That is the same defect `raise_cap`'s own guard rules out one
    /// layer in. `false` whenever `status()` is not `HitCap`, because there is then no `HitCap` for
    /// either producer to own.
    #[must_use]
    pub fn depth_capped(&self) -> bool {
        self.depth_capped
    }

    /// Extend a capped run's budget and let it proceed. §6.4's "still running — hit 50k steps ...
    /// continue" is what calls this.
    ///
    /// ADDITIVE AND SATURATING, not absolute. An absolute cap would let a caller set a budget BELOW the
    /// steps already taken, which has no meaning for a run already past it; saturating removes the only
    /// overflow path, so there is no argument value that misbehaves.
    ///
    /// IT CLEARS `HitCap` AND NOTHING ELSE. `Normalized` is a fact about the term, not about a budget,
    /// and a run that finished must not be resurrectable by handing it more of one. This is the same
    /// distinction `TmRun` already draws between `HitCap` and `TooLarge`/`Overflow` — the first says the
    /// budget ran out, the others say the answer is in.
    ///
    /// **`HitCap` HAS TWO PRODUCERS, AND ONLY ONE OF THEM IS A BUDGET OUTCOME.** `next` also latches
    /// `HitCap` when the depth guard fires — a fact about the TERM (it is deeper than the reducer can
    /// safely recurse over), not about `cap`. Extending `cap` cannot change a term's depth, so clearing
    /// `HitCap` on that path would take zero steps, re-run the same guard, and re-latch `HitCap`
    /// immediately: a "continue" that provably cannot advance. `depth_capped` is set exactly when the
    /// depth guard is the one that fired, and this checks it before clearing — so a depth-refused run
    /// stays latched instead of cycling through a false "resumed" state on every call.
    pub fn raise_cap(&mut self, extra_steps: u64) {
        self.cap = self.cap.saturating_add(extra_steps);
        if self.status == Some(Status::HitCap) && !self.depth_capped {
            self.status = None;
        }
    }
}

impl Iterator for LambdaCursor {
    type Item = StepEvent;

    fn next(&mut self) -> Option<StepEvent> {
        if self.status.is_some() {
            return None;
        }
        if self.steps >= self.cap {
            // A budget spent exactly is not a budget passed: the run capped only if a redex is left, as
            // `TmCursor` tests for its accepting state before its step cap. A term too deep to search
            // stays capped, and the depth guard below names why once the cap is raised.
            let done = !depth_exceeds(&self.current, MAX_TERM_DEPTH) && !has_redex(&self.current);
            self.status = Some(if done { Status::Normalized } else { Status::HitCap });
            self.depth_capped = false;
            return None;
        }
        // The depth guard is checked BEFORE the step, and the term is left unreduced when it fires.
        // That ordering is `reduce_trace`'s contract: a term deeper than the reducer can safely
        // recurse over yields `HitCap`, not a native stack overflow.
        //
        // `depth_capped = true` marks this producer of `HitCap` as the non-continuable one — see
        // `raise_cap`'s doc on why extending `cap` cannot help a term that is simply too deep.
        if depth_exceeds(&self.current, MAX_TERM_DEPTH) {
            self.status = Some(Status::HitCap);
            self.depth_capped = true;
            return None;
        }
        if let Some((next, redex, owner)) = reduce_step(&self.current) {
            self.current = next;
            self.steps += 1;
            // `clone_from` copies into the allocation the last step's path left behind.
            match &mut self.last_redex {
                Some(last) => last.clone_from(&redex),
                None => self.last_redex = Some(redex.clone()),
            }
            self.last_owner = owner;
            Some(StepEvent::Beta { redex, owner })
        } else {
            self.status = Some(Status::Normalized);
            None
        }
    }
}

/// Enough of a λ run's past to rebuild the cursor at any step it has reached. Step 0, and a step from `floor()` on,
/// replays at most `every - 1` steps from the nearest checkpoint; a step after 0 and before the floor replays from
/// step 0's.
///
/// **A CLONE PER INTERVAL, NOT A TERM PER STEP.** Recording every step's term is what the frame ring
/// cannot afford; a cursor clone shares its term with every other, so memory grows with steps ÷
/// `every` and with the nodes reduction actually allocates, not with the size of each term.
///
/// THE INTERVAL IS THE CALLER'S. This module picks no renderer policy, the same rule `viewmodel.rs`
/// states for budgets.
pub struct LambdaCheckpoints {
    every: u64,
    /// Ascending by `steps_taken()`, starting with the cursor `new` was handed.
    saved: Vec<LambdaCursor>,
    floor: u64,
}

impl LambdaCheckpoints {
    /// Start from `start`, which is saved as the first checkpoint. An `every` of 0 is taken as 1.
    #[must_use]
    pub fn new(start: &LambdaCursor, every: u64) -> Self {
        LambdaCheckpoints { every: every.max(1), saved: vec![start.clone()], floor: 0 }
    }

    /// Save `c` if it sits on an interval boundary past the last checkpoint. Call it after each step;
    /// a step it misses costs replay, never correctness.
    pub fn observe(&mut self, c: &LambdaCursor) {
        let step = c.steps_taken();
        let last = self.saved.last().map_or(0, LambdaCursor::steps_taken);
        if step.is_multiple_of(self.every) && step > last {
            self.saved.push(c.clone());
        }
    }

    /// The steps a checkpoint sits at, ascending. A missed checkpoint costs replay and never changes
    /// an answer, so no test that compares answers can see one; this is what a test reads instead.
    #[must_use]
    pub fn saved_steps(&self) -> Vec<u64> {
        self.saved.iter().map(LambdaCursor::steps_taken).collect()
    }

    /// The step of the oldest checkpoint after the first, once a `forget_before` step has reached it, even by a
    /// call that drops nothing (`forget_before(300)` on checkpoints at 0, 256 and 512 makes it 256); 0 before
    /// that, and again after `rewind`.
    #[must_use]
    pub fn floor(&self) -> u64 {
        self.floor
    }

    /// Drop the checkpoints no step from `step` on needs: keep the first, which `rewind` reads, and every
    /// one from the last at or before `step`, and raise `floor()` to that one's step. A lower `step` later
    /// drops nothing and lowers nothing.
    pub fn forget_before(&mut self, step: u64) {
        let last = self.saved.partition_point(|c| c.steps_taken() <= step).saturating_sub(1);
        self.floor = self.floor.max(self.saved.get(last).map_or(0, LambdaCursor::steps_taken));
        if last > 1 {
            self.saved.drain(1..last);
        }
    }

    /// A cursor at exactly `step`, or `None` when the run ends before it. The caller clamps `step` to
    /// its live cursor's position first; a step no run has reached is not a step to rebuild. A step after 0
    /// and before `floor()` replays from the first checkpoint, so a caller that must answer quickly clamps it
    /// up to the floor too.
    #[must_use]
    pub fn at(&self, step: u64) -> Option<LambdaCursor> {
        let i = self.saved.partition_point(|c| c.steps_taken() <= step).checked_sub(1)?;
        let mut c = self.saved.get(i)?.clone();
        // THE CLONE'S CAP IS LIFTED, because it is the cap the run had when the checkpoint was taken.
        // A cap raised since then would otherwise strand every checkpoint below it, and the caller has
        // already clamped `step` to a position its live cursor reached, so no cap has anything left to
        // say about this replay. `raise_cap` leaves a depth-refused cursor latched, as it should.
        c.raise_cap(u64::MAX);
        while c.steps_taken() < step {
            c.next()?;
        }
        Some(c)
    }

    /// Drop every checkpoint after the first and answer a cursor at the first, under the cap it was saved
    /// with: the run again from where it began. `at(0)` would not do, since it lifts the cap. `None` only
    /// for checkpoints with no first, which `new` never builds.
    #[must_use]
    pub fn rewind(&mut self) -> Option<LambdaCursor> {
        self.saved.truncate(1);
        self.floor = 0;
        self.saved.first().cloned()
    }
}

/// Lazy δ-stepping, and THE δ-stepping loop in this crate. `sim::run` — the single implementation
/// behind `simulate_final`, `simulate_watched`, `simulate_origins`, `simulate_trace` and
/// `simulate_counts` — is written over this cursor, so the guard sequence below exists once in the
/// crate. Borrowing the machine and owning only the tapes also makes the cursor O(tape size) rather
/// than O(steps), where `sim::simulate_trace` copies every tape on every step by contract.
///
/// THE GUARD ORDER IS THEREFORE THE SIMULATOR'S SEMANTICS, not a copy of them: a cursor that ended a run
/// one step earlier or later would move every entry point with it. The sequence is: absurd declared
/// tape count (checked in `new`, before allocating, so an enormous `Machine::tapes` caps instead of
/// attempting that many allocations) → missing state → accepting state → step cap → live-cell cap → no
/// matching rule ("stuck == halt") → malformed rule. Only after all of those does a step get emitted,
/// which is why a malformed rule produces no event — and so no `sim::Step` in a recorded trace, since
/// `run` records exactly the steps this cursor emits.
///
/// NOT EVERY ADJACENT PAIR IN THAT SEQUENCE IS ORDER-CRITICAL. The accepting-state check MUST precede
/// the step cap: at `caps.steps` set to exactly the number of steps the machine takes, the correct
/// answer is `Halted` (a budget spent exactly is not a budget exceeded), and swapping those two yields
/// `HitCap`. `tests/trace_equivalence.rs`'s
/// `at_the_exact_step_budget_the_cursor_halts_rather_than_capping` is the only test that distinguishes
/// them — every other capped case there trips strictly before the machine would have halted. By
/// contrast the step cap and the live-cell cap are genuinely interchangeable: both return `HitCap` with
/// no side effect on either path, so no test can tell them apart and none should pretend to.
///
/// `rule_matches` and `apply` stay in `sim` because they read `Tape`'s private zipper. This is `apply`'s
/// only caller; `rule_matches` has a second, `viewmodel.rs`'s `TmState::window`, which resolves the rule
/// about to fire for the UI rather than to advance the machine.
pub struct TmCursor<M> {
    machine: M,
    tapes: Vec<Tape>,
    cur: StateId,
    steps: u64,
    caps: TmCaps,
    status: Option<TmStatus>,
}

impl<M: Borrow<Machine>> TmCursor<M> {
    pub fn new(m: M, init: &[Vec<Symbol>], caps: TmCaps) -> TmCursor<M> {
        // Before allocating a `Tape` per declared tape: a machine declaring e.g. `tapes 10_000_000_000`
        // must hit the cap, not attempt that many allocations.
        if m.borrow().tapes as u64 > caps.cells {
            return TmCursor {
                cur: m.borrow().start,
                machine: m,
                tapes: Vec::new(),
                steps: 0,
                caps,
                status: Some(TmStatus::HitCap),
            };
        }
        let tapes = (0..m.borrow().tapes).map(|i| Tape::new(init.get(i).map_or(&[][..], Vec::as_slice))).collect();
        let cur = m.borrow().start;
        TmCursor { machine: m, tapes, cur, steps: 0, caps, status: None }
    }

    /// The tapes as of the last emitted event.
    pub fn tapes(&self) -> &[Tape] {
        &self.tapes
    }

    /// The tapes by value, for a caller that has driven the cursor to its end and wants to keep them.
    /// `sim::run` returns owned tapes, so this is what spares it a full copy of the final configuration.
    pub fn into_tapes(self) -> Vec<Tape> {
        self.tapes
    }

    /// The state the machine is in now — before the next transition, and the final state once ended.
    pub fn state(&self) -> StateId {
        self.cur
    }

    /// The machine being stepped. `state()` is only an INDEX; resolving it to anything a reader can use
    /// — a name, its rules, whether it accepts — needs the machine, and `viewmodel::TmState::window`
    /// needs exactly that to look the current state's name up in a `SourceMap`.
    pub fn machine(&self) -> &Machine {
        self.machine.borrow()
    }

    pub fn steps_taken(&self) -> u64 {
        self.steps
    }

    /// `None` while the run may still advance; `Some` once it has ended, saying why.
    pub fn status(&self) -> Option<TmStatus> {
        self.status
    }

    /// Record why the run ended and yield nothing further.
    fn end(&mut self, status: TmStatus) -> Option<StepEvent> {
        self.status = Some(status);
        None
    }

    /// Extend a capped run's budget and let it proceed, continuing from the tapes and state it reached.
    ///
    /// THIS IS WHY THE CURSOR CANNOT BE REBUILT INSTEAD. `TmCursor::new` sets `cur` from `machine.start`
    /// by construction, so a reconstructed cursor restarts the machine; only mutating the live one
    /// continues it. Additive, saturating, and clears `HitCap` only — see `LambdaCursor::raise_cap` for
    /// the reasoning on all three, which is identical.
    ///
    /// **EXCEPT the one `HitCap` that is not a budget outcome at all.** `TmCursor::new` refuses an
    /// absurd declared tape count *before allocating*: `tapes` stays empty and `HitCap` latches without
    /// ever running a step. There is no "tapes and state it reached" to continue from on that path —
    /// `init` was not retained, so the tapes cannot be rebuilt either — and clearing the status here
    /// would hand `next` zero tapes it thinks are real. `rule_matches` requires `read.len() ==
    /// tapes.len()`, and a real machine's rules read as many symbols as it actually declares, so with
    /// zero tapes nothing matches; the state has no matching rule for the wrong reason, and the cursor
    /// takes the "stuck == halt" path, reporting a terminal `Halted` for a machine that never took a
    /// single step. `self.tapes.is_empty() && self.machine.borrow().tapes > 0` is exactly that refusal
    /// (a machine genuinely declaring 0 tapes has `tapes > 0` false and is unaffected), so it stays
    /// latched instead.
    pub fn raise_cap(&mut self, extra_steps: u64, extra_cells: u64) {
        if self.tapes.is_empty() && self.machine.borrow().tapes > 0 {
            return;
        }
        self.caps.steps = self.caps.steps.saturating_add(extra_steps);
        self.caps.cells = self.caps.cells.saturating_add(extra_cells);
        if self.status == Some(TmStatus::HitCap) {
            self.status = None;
        }
    }
}

impl<M: Borrow<Machine>> Iterator for TmCursor<M> {
    type Item = StepEvent;

    fn next(&mut self) -> Option<StepEvent> {
        if self.status.is_some() {
            return None;
        }
        let Some(state) = self.machine.borrow().states.get(self.cur as usize) else {
            return self.end(TmStatus::Halted);
        };
        if state.accept {
            return self.end(TmStatus::Halted);
        }
        if self.steps >= self.caps.steps {
            return self.end(TmStatus::HitCap);
        }
        let total: usize = self.tapes.iter().map(Tape::cells).sum();
        if total as u64 > self.caps.cells {
            return self.end(TmStatus::HitCap);
        }
        let Some(rule_index) = state.rules.iter().position(|r| rule_matches(&r.read, &self.tapes)) else {
            return self.end(TmStatus::Halted); // stuck == halt
        };
        let rule = &state.rules[rule_index];
        if (rule.next as usize) >= self.machine.borrow().states.len()
            || rule.write.len() != self.machine.borrow().tapes
            || rule.moves.len() != self.machine.borrow().tapes
        {
            return self.end(TmStatus::Halted); // defensive: malformed rule
        }
        // Built before `apply`, so the event names the state the machine was in when the rule fired —
        // the same "before the transition" convention `sim::Step` and `LambdaCursor` use.
        //
        // `rule_index` is a position within `state.rules: Vec<Rule>` — a rule count, a DIFFERENT
        // quantity from `machine.states.len()` — so `sourcemap.rs`'s state-count argument does not
        // apply here. `TmCursor` is `pub` and generic over `Borrow<Machine>`, so `self.machine` need
        // not have come from `lower_tm` at all: `tm::syntax::parse_tm_full` builds `Machine`s too, a path
        // `lower_tm`'s guards never touch. Bounded by memory regardless of which path built it: every
        // `Rule` is at least three `Vec` headers (`read`, `write`, `moves`) plus a `StateId`, and both
        // constructors only ever push one (`Builder::add_rule` in `tm/build.rs`; the rule-parsing arm in
        // `tm/syntax.rs`). Reaching `u32::MAX` rules on a single state needs that many `Rule` structs
        // already resident for ONE state alone — far beyond anything this process could allocate, and
        // not reachable from real input either way.
        #[allow(clippy::cast_possible_truncation)]
        let event = StepEvent::Delta { state: self.cur, rule: rule_index as u32 };
        apply(rule, &mut self.tapes);
        self.cur = rule.next;
        self.steps += 1;
        Some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lambda::{MAX_REDUCTION_STEPS, lower, reduce_trace};

    fn term_of(src: &str) -> crate::lambda::LambdaTerm {
        let (p, ds) = crate::parser::parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        lower(&crate::desugar::desugar(&p.unwrap())).expect("lowers")
    }

    /// `depth_capped` distinguishes `HitCap`'s two producers, which `status()` alone cannot. A caller
    /// offering a "continue" affordance needs exactly this: raising the cap advances the step-capped
    /// run and provably cannot advance the depth-capped one.
    #[test]
    fn depth_capped_tells_the_two_producers_of_hit_cap_apart() {
        // A step cap of 1 on a program needing several: HitCap from the BUDGET, and raising it works.
        let t = term_of("let x = 1; let y = x + x; y * 3");
        let mut budget = LambdaCursor::new(&t, 1);
        budget.by_ref().count();
        assert_eq!(budget.status(), Some(Status::HitCap), "a 1-step budget must not finish this program");
        assert!(!budget.depth_capped(), "the step cap produced this HitCap, not the depth guard");
        budget.raise_cap(MAX_REDUCTION_STEPS);
        assert_eq!(budget.status(), None, "raising a budget HitCap clears it");

        // A term deeper than MAX_TERM_DEPTH: HitCap from the DEPTH GUARD, and raising it cannot help.
        // Built directly rather than lowered — `abs` nested 3,001 deep is past the guard by one.
        use crate::lambda::term::{abs, app, var};
        let mut deep = var(0);
        for _ in 0..=MAX_TERM_DEPTH {
            deep = abs("x", deep);
        }
        // Applied to something so the reducer has a step to attempt at all; the guard fires first.
        let mut depth = LambdaCursor::new(&app(deep, var(0)), MAX_REDUCTION_STEPS);
        depth.by_ref().count();
        assert_eq!(depth.status(), Some(Status::HitCap), "a term past MAX_TERM_DEPTH must be refused");
        assert!(depth.depth_capped(), "the depth guard produced this HitCap, not the step cap");
        depth.raise_cap(MAX_REDUCTION_STEPS);
        assert_eq!(depth.status(), Some(Status::HitCap), "a depth HitCap stays latched — a budget cannot fix it");
    }

    /// A run that finished has no `HitCap` for either producer to own.
    #[test]
    fn a_normalized_run_is_not_depth_capped() {
        let mut c = LambdaCursor::new(&term_of("1 + 2"), MAX_REDUCTION_STEPS);
        c.by_ref().count();
        assert_eq!(c.status(), Some(Status::Normalized));
        assert!(!c.depth_capped());
    }

    #[test]
    fn lambda_cursor_emits_the_same_redex_paths_as_reduce_trace() {
        for src in ["1 + 2 * 3", "3 - 5", "let x = 1; let y = x + x; y * 3"] {
            let t = term_of(src);
            let expected: Vec<_> =
                reduce_trace(&t, MAX_REDUCTION_STEPS).steps.iter().map(|s| s.redex.clone()).collect();
            let got: Vec<_> = LambdaCursor::new(&t, MAX_REDUCTION_STEPS)
                .map(|e| match e {
                    StepEvent::Beta { redex, .. } => redex,
                    other => panic!("lambda cursor emitted a non-Beta event: {other:?}"),
                })
                .collect();
            assert_eq!(got, expected, "redex paths differ for {src:?}");
        }
    }

    #[test]
    fn lambda_cursor_ends_on_the_same_normal_form() {
        let t = term_of("1 + 2 * 3");
        let expected = reduce_trace(&t, MAX_REDUCTION_STEPS).normal_form;
        let mut c = LambdaCursor::new(&t, MAX_REDUCTION_STEPS);
        while c.next().is_some() {}
        assert_eq!(*c.term(), expected);
    }

    /// `Step::term` is documented as the term *before* the step, and the cursor advances before it
    /// returns — so `reduce_trace` must snapshot ahead of each `next`. Walking the two in lockstep
    /// fails if that clone is taken after the step instead.
    #[test]
    fn reduce_trace_records_the_term_before_each_step() {
        let t = term_of("let x = 1; let y = x + x; y * 3");
        let tr = reduce_trace(&t, MAX_REDUCTION_STEPS);
        assert!(tr.steps.len() > 2, "need a multi-step term");
        let mut c = LambdaCursor::new(&t, MAX_REDUCTION_STEPS);
        for (i, step) in tr.steps.iter().enumerate() {
            assert_eq!(step.term, *c.term(), "step {i} did not record the term before the step");
            assert!(c.next().is_some(), "the cursor ran out at step {i}");
        }
        assert_eq!(c.next(), None);
        assert_eq!(*c.term(), tr.normal_form);
    }

    /// The depth guard runs BEFORE the step and leaves the term unreduced. A church numeral past the
    /// limit is already in normal form, so a cursor that skipped the guard would report `Normalized`.
    #[test]
    fn a_term_past_the_depth_limit_hits_the_cap_before_it_is_stepped() {
        let deep = crate::lambda::encode::church(u64::from(crate::lambda::reduce::MAX_TERM_DEPTH) + 5_000);
        let mut c = LambdaCursor::new(&deep, MAX_REDUCTION_STEPS);
        assert_eq!(c.next(), None);
        assert_eq!(c.status(), Some(Status::HitCap), "the depth guard must fire before reduce_step");
        assert_eq!(*c.term(), deep, "the term must come back unreduced");
        assert_eq!(c.steps_taken(), 0);
        let tr = reduce_trace(&deep, MAX_REDUCTION_STEPS);
        assert_eq!(tr.status, Status::HitCap);
        assert!(tr.steps.is_empty());
    }

    /// Stopping at the step cap is the cursor's decision, and `reduce_trace` inherits it: same step
    /// count, same partly-reduced term, same `HitCap`.
    #[test]
    fn the_cursor_and_reduce_trace_stop_at_the_step_cap_together() {
        let t = term_of("1 + 2 * 3");
        let full = reduce_trace(&t, MAX_REDUCTION_STEPS).steps.len() as u64;
        assert!(full > 2, "need a multi-step term");
        let cap = full - 1;
        let mut c = LambdaCursor::new(&t, cap);
        assert_eq!(c.by_ref().count() as u64, cap);
        assert_eq!(c.status(), Some(Status::HitCap));
        assert_eq!(c.steps_taken(), cap);
        let tr = reduce_trace(&t, cap);
        assert_eq!(tr.status, Status::HitCap);
        assert_eq!(tr.steps.len() as u64, cap);
        assert_eq!(tr.normal_form, *c.term());
    }

    /// A run checkpointed every 2 steps, stepped to its cap of 5 and 4 steps past it once raised, handed to
    /// `between`, then rewound and run again: the rewound cursor starts at step 0 and stops at that first cap.
    fn rewound_and_run_again(between: impl FnOnce(&mut LambdaCheckpoints)) -> LambdaCheckpoints {
        let t = term_of("let x = 1; let y = x + x; y * 3");
        assert!(
            reduce_trace(&t, MAX_REDUCTION_STEPS).steps.len() >= 9,
            "the run must outlast the first cap by the four steps taken after the raise"
        );
        let mut c = LambdaCursor::new(&t, 5);
        let mut marks = LambdaCheckpoints::new(&c, 2);
        while c.next().is_some() {
            marks.observe(&c);
        }
        assert_eq!(c.status(), Some(Status::HitCap));
        c.raise_cap(10);
        for _ in 0..4 {
            assert!(c.next().is_some());
            marks.observe(&c);
        }
        between(&mut marks);
        let mut rewound = marks.rewind().expect("`new` saves a first checkpoint");
        assert_eq!((marks.saved_steps(), marks.floor()), (vec![0], 0));
        assert_eq!(rewound.steps_taken(), 0);
        let mut steps = 0;
        while rewound.next().is_some() {
            marks.observe(&rewound);
            steps += 1;
        }
        assert_eq!((steps, rewound.status()), (5, Some(Status::HitCap)), "under the cap it was saved with");
        marks
    }

    /// A rewind answers the first checkpoint under the cap it was saved with, not `at`'s lifted one, and drops
    /// every later checkpoint, so the run recorded again takes its own.
    #[test]
    fn a_rewind_keeps_the_first_checkpoint_at_its_own_cap() {
        let marks = rewound_and_run_again(|m| assert_eq!(m.saved_steps(), vec![0, 2, 4, 6, 8]));
        assert_eq!(marks.saved_steps(), vec![0, 2, 4], "the run recorded again takes its checkpoints again");
    }

    /// Forgetting keeps the first checkpoint, which `rewind` reads, and every one from the last at or before the
    /// step, and raises the floor to that one; a lower step later drops nothing and lowers nothing.
    #[test]
    fn forget_before_keeps_step_zero_and_from_the_last_at_or_before() {
        let t = term_of("fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } } fact(3)");
        let mut c = LambdaCursor::new(&t, MAX_REDUCTION_STEPS);
        let mut marks = LambdaCheckpoints::new(&c, 2);
        for _ in 0..21 {
            assert!(c.next().is_some(), "the run must outlast step 20");
            marks.observe(&c);
        }
        assert_eq!(marks.floor(), 0, "nothing forgotten yet");
        marks.forget_before(7);
        let kept = vec![0, 6, 8, 10, 12, 14, 16, 18, 20];
        assert_eq!(marks.saved_steps(), kept);
        assert_eq!(marks.floor(), 6);
        marks.forget_before(3);
        assert_eq!((marks.saved_steps(), marks.floor()), (kept, 6), "a lower step changes neither");
    }

    /// A rewind after forgetting answers the first checkpoint under its own cap and puts the floor back to 0.
    #[test]
    fn a_rewind_after_forgetting_starts_at_step_zero_under_its_cap() {
        rewound_and_run_again(|m| {
            m.forget_before(7);
            assert_eq!((m.saved_steps(), m.floor()), (vec![0, 6, 8], 6));
        });
    }

    /// ADDING A `StepEvent` VARIANT MUST FAIL TO COMPILE HERE, and that is this test's whole purpose —
    /// it asserts nothing a reader could not predict, and exists for the build error it causes.
    ///
    /// Both consumers of a cursor end their loop on an event they do not recognise: `sim::run` uses a
    /// `let ... else break`, `lambda::reduce_trace` a `Some(_) => break`. Neither may assert the case
    /// away, because the no-panic rule forbids it on a library path. That is correct today, when each
    /// cursor provably emits exactly one variant — and silently wrong the moment a third exists, since
    /// a new variant would truncate every run rather than fail. The wildcard that keeps them total is
    /// the same wildcard that would hide the bug.
    ///
    /// This match has no wildcard, so a new variant breaks the build and forces someone to decide what
    /// each consumer should do with it. Same device as `analysis::class_of`, which is exhaustive over
    /// `TokenKind` so a new token cannot silently classify as punctuation, and `Core::for_each_child`,
    /// which lists every variant so a new one cannot go unvisited.
    #[test]
    fn every_step_event_variant_has_a_declared_producer() {
        fn producer(e: &StepEvent) -> &'static str {
            match e {
                StepEvent::Beta { .. } => "LambdaCursor",
                StepEvent::Delta { .. } => "TmCursor",
            }
        }
        assert_eq!(producer(&StepEvent::Beta { redex: Vec::new(), owner: Owner::None }), "LambdaCursor");
        assert_eq!(producer(&StepEvent::Delta { state: 0, rule: 0 }), "TmCursor");
    }
}
