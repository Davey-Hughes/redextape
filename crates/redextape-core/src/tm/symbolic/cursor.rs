//! Steps a symbolic machine one configuration at a time. This is the only code that steps the machine, and
//! `simulate` loops over it, so the order of the tests in `SymbolicCursor::step` decides how every run ends.

use std::borrow::Borrow;

use crate::tm::symbolic::machine::{Cell, Machine, Rule, State};
use crate::tm::symbolic::sim::{Tape, apply, fires, initial_tapes};
use crate::tm::{StateId, TmCaps, TmStatus};

/// A run of a symbolic machine, stopped between two steps. `trace::TmCursor` is the char machines'.
pub struct SymbolicCursor<M> {
    machine: M,
    tapes: Vec<Tape>,
    state: StateId,
    steps: u64,
    caps: TmCaps,
    status: Option<TmStatus>,
    /// The cells under the heads, in a buffer every step reuses.
    read: Vec<Cell>,
    /// The writes of the rule being tried, in a buffer every step reuses.
    pending: Vec<(usize, Cell)>,
}

impl<M: Borrow<Machine>> SymbolicCursor<M> {
    /// A run of `m` from `initial_tapes`, before its first step.
    pub fn new(m: M, caps: TmCaps) -> SymbolicCursor<M> {
        let machine: &Machine = m.borrow();
        let (tapes, state) = (initial_tapes(machine), machine.start);
        SymbolicCursor { machine: m, tapes, state, steps: 0, caps, status: None, read: Vec::new(), pending: Vec::new() }
    }

    pub fn tapes(&self) -> &[Tape] {
        &self.tapes
    }

    pub fn into_tapes(self) -> Vec<Tape> {
        self.tapes
    }

    /// The state the next step starts from, or the one the run ended in.
    pub fn state(&self) -> StateId {
        self.state
    }

    pub fn machine(&self) -> &Machine {
        self.machine.borrow()
    }

    pub fn steps_taken(&self) -> u64 {
        self.steps
    }

    /// Why the run ended, or `None` until a call to `step` has found that it did. The step that enters an
    /// accept state leaves this `None`, as `TmCursor`'s does.
    pub fn status(&self) -> Option<TmStatus> {
        self.status
    }

    /// The index, among the current state's rules, of the one the next step fires, or `None` where the machine
    /// halts. A run stopped at a cap still names one, the rule it goes on with once the cap is raised.
    pub fn rule(&self) -> Option<usize> {
        let machine = self.machine();
        let state = running_state(machine, self.state)?;
        let read: Vec<Cell> = under_heads(&self.tapes).collect();
        firing_rule(machine, state, &read, &mut Vec::new()).map(|(i, _)| i)
    }

    /// Takes one step, or ends the run and returns `false`, as every later call does until `raise_cap`. The
    /// tests come in `TmCursor::next`'s order. An accept state comes before the caps, so a run that halts on
    /// its last allowed step has halted, and the caps come before the rules.
    pub fn step(&mut self) -> bool {
        if self.status.is_some() {
            return false;
        }
        let machine: &Machine = self.machine.borrow();
        let Some(state) = running_state(machine, self.state) else {
            return self.end(TmStatus::Halted);
        };
        let cells: usize = self.tapes.iter().map(Tape::cells).sum();
        if self.steps >= self.caps.steps || cells as u64 > self.caps.cells {
            return self.end(TmStatus::HitCap);
        }
        self.read.clear();
        self.read.extend(under_heads(&self.tapes));
        let Some((_, rule)) = firing_rule(machine, state, &self.read, &mut self.pending) else {
            return self.end(TmStatus::Halted);
        };
        apply(rule, &mut self.pending, &mut self.tapes);
        self.state = rule.next;
        self.steps += 1;
        true
    }

    fn end(&mut self, status: TmStatus) -> bool {
        self.status = Some(status);
        false
    }

    /// Adds to the caps and lets a run that met one go on from where it stopped. A halted run stays halted.
    pub fn raise_cap(&mut self, extra_steps: u64, extra_cells: u64) {
        self.caps.steps = self.caps.steps.saturating_add(extra_steps);
        self.caps.cells = self.caps.cells.saturating_add(extra_cells);
        if self.status == Some(TmStatus::HitCap) {
            self.status = None;
        }
    }
}

fn under_heads(tapes: &[Tape]) -> impl Iterator<Item = Cell> {
    tapes.iter().map(|t| t.cell(t.head()))
}

/// State `id`, unless a run halts on reaching it: an accept state, or no state of `m`.
fn running_state(m: &Machine, id: StateId) -> Option<&State> {
    m.states.get(id as usize).filter(|s| !s.accept)
}

/// The first of `state`'s rules that fires on `read`, with its index, leaving its writes in `pending`. A rule
/// to no state counts as none, so the run halts before it writes, on the tapes and the step count it reached.
fn firing_rule<'m>(
    m: &'m Machine,
    state: &'m State,
    read: &[Cell],
    pending: &mut Vec<(usize, Cell)>,
) -> Option<(usize, &'m Rule)> {
    let found = state.rules.iter().enumerate().find(|(_, r)| fires(r, read, pending))?;
    m.states.get(found.1.next as usize).is_some().then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tm::symbolic::parse_symbolic_nav;
    use crate::tm::test_fixtures::symbolic_text;
    use crate::tm::{Reg, RxmForm};

    const CAPS: TmCaps = TmCaps { steps: 1_000, cells: 1_000 };

    /// A cursor at the start of the machine `src` lowers to as built.
    fn cursor(src: &str, caps: TmCaps) -> SymbolicCursor<Machine> {
        let machine = parse_symbolic_nav(&symbolic_text(src, RxmForm::AsBuilt)).0.machine.expect("a machine");
        SymbolicCursor::new(machine, caps)
    }

    fn run_out(c: &mut SymbolicCursor<Machine>) {
        while c.step() {}
    }

    fn state_name(c: &SymbolicCursor<Machine>) -> &str {
        &c.machine().states[c.state() as usize].name
    }

    /// The cell that holds `rr`.
    fn rr(c: &SymbolicCursor<Machine>) -> Cell {
        let (tape, cell) = c.machine().reg_cell(Reg::Rr).expect("a cell for rr");
        c.tapes()[tape].cell(cell)
    }

    #[test]
    fn a_halt_at_exactly_the_step_budget_is_a_halt() {
        let ended = [4, 3].map(|steps| {
            let mut c = cursor("1 + 2", TmCaps { steps, ..CAPS });
            run_out(&mut c);
            (c.status(), c.steps_taken())
        });
        assert_eq!(ended, [(Some(TmStatus::Halted), 4), (Some(TmStatus::HitCap), 3)]);
    }

    #[test]
    fn a_raised_cap_carries_on_from_where_the_run_stopped() {
        let mut c = cursor("1 + 2", TmCaps { steps: 3, ..CAPS });
        run_out(&mut c);
        assert_eq!(c.status(), Some(TmStatus::HitCap));
        // The run is paused rather than over, so the rule it goes on with is still named.
        assert_eq!(c.rule(), Some(0));
        c.raise_cap(1, 0);
        assert_eq!((c.status(), state_name(&c), c.steps_taken()), (None, "pc3", 3));
        run_out(&mut c);
        assert_eq!((c.status(), c.steps_taken(), rr(&c)), (Some(TmStatus::Halted), 4, Cell::Int(3)));
    }

    /// The nine tapes of `1 + 2` hold a cell each from the start, and no head moves.
    #[test]
    fn a_raised_cell_cap_carries_on_too() {
        let mut c = cursor("1 + 2", TmCaps { cells: 8, ..CAPS });
        run_out(&mut c);
        assert_eq!((c.status(), c.steps_taken()), (Some(TmStatus::HitCap), 0));
        c.raise_cap(0, 1);
        run_out(&mut c);
        assert_eq!((c.status(), c.steps_taken()), (Some(TmStatus::Halted), 4));
    }

    #[test]
    fn rule_names_the_rule_the_next_step_fires() {
        let mut c = cursor("1 + 2", CAPS);
        let mut rules = vec![c.rule()];
        while c.step() {
            rules.push(c.rule());
        }
        assert_eq!(rules, [Some(0), Some(0), Some(0), Some(0), None]);
    }

    /// The sum is past `i64::MAX`, so `rr := r0 +i r1` has nothing to write and the rule under it fires.
    #[test]
    fn a_rule_whose_write_has_no_value_is_not_the_one_named() {
        let mut c = cursor("9223372036854775807 + 1", CAPS);
        while state_name(&c) != "pc2" {
            assert!(c.step(), "the run ended before pc2");
        }
        assert_eq!(c.rule(), Some(1));
        assert!(c.step());
        assert_eq!((state_name(&c), c.rule()), ("overflow", None));
    }

    #[test]
    fn a_rule_to_no_state_is_not_named() {
        let mut c = cursor("1 + 2", CAPS);
        assert_eq!(c.rule(), Some(0));
        let start = c.state() as usize;
        c.machine.states[start].rules[0].next = StateId::MAX;
        assert_eq!(c.rule(), None);
        assert!(!c.step());
        assert_eq!((c.status(), c.steps_taken()), (Some(TmStatus::Halted), 0));
    }

    #[test]
    fn a_halted_cursor_stays_halted() {
        let mut c = cursor("1 + 2", CAPS);
        run_out(&mut c);
        let tapes = c.tapes().to_vec();
        assert_eq!([c.step(), c.step()], [false, false]);
        c.raise_cap(1_000, 1_000);
        // Read before the next `step`, which would find the halt again.
        assert_eq!(c.status(), Some(TmStatus::Halted));
        assert!(!c.step());
        assert_eq!(c.steps_taken(), 4);
        assert_eq!(c.into_tapes(), tapes);
    }
}
