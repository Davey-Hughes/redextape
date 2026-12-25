//! The symbolic machine's simulator. A step reads every cell under the heads, then tries the state's
//! rules in order; the first whose tests, guard and writes all hold writes, moves its heads and goes to
//! its next state. `SymbolicCursor` takes the steps and says when a run ends.

use crate::tm::lower_tm::is_signed_arith;
use crate::tm::symbolic::cursor::SymbolicCursor;
use crate::tm::symbolic::machine::{Cell, Expr, Machine, Pat, Rule, TapeRole, Write};
use crate::tm::{Move, StateId, TmCaps, TmStatus};
use crate::trace::{checked_int_to_nat, checked_nat_to_int, eval_bin};

/// One two-way tape, blank beyond the cells written or visited. `right` holds cells 0, 1, 2, ... and
/// `left` cells -1, -2, ..., so either grows by a push as the head walks off its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tape {
    right: Vec<Cell>,
    left: Vec<Cell>,
    head: i64,
}

impl Tape {
    /// `cells` from cell 0, with the head on cell 0, which counts as visited even when `cells` is empty.
    fn new(mut cells: Vec<Cell>) -> Tape {
        if cells.is_empty() {
            cells.push(Cell::Blank);
        }
        Tape { right: cells, left: Vec::new(), head: 0 }
    }

    /// Cell `i`, counted from the cell the head started on.
    #[must_use]
    pub fn cell(&self, i: i64) -> Cell {
        let (right, k) = place(i);
        let half = if right { &self.right } else { &self.left };
        half.get(k).copied().unwrap_or(Cell::Blank)
    }

    /// Cells 0, 1, 2, ... up to the last one written or visited. Every cell past them is blank.
    pub(super) fn cells_from_zero(&self) -> &[Cell] {
        &self.right
    }

    /// The cell the head is on, counted as `cell` counts.
    #[must_use]
    pub fn head(&self) -> i64 {
        self.head
    }

    /// The cells written or visited, the measure `TmCaps::cells` bounds, as `sim::Tape::cells` is for a
    /// char tape.
    #[must_use]
    pub fn cells(&self) -> usize {
        self.right.len() + self.left.len()
    }

    /// The cell the head is on, counted from the leftmost cell written or visited, as `sim::Tape::head_index`
    /// counts a char tape's.
    #[must_use]
    pub fn head_index(&self) -> usize {
        match place(self.head) {
            (true, k) => self.left.len() + k,
            (false, k) => self.left.len().saturating_sub(k + 1),
        }
    }

    /// The cells at most `radius` from the head, of those written or visited, and the first one's place counted as
    /// `head_index` counts.
    #[must_use]
    pub fn window(&self, radius: usize) -> (Vec<Cell>, usize) {
        let head = self.head_index();
        let from = head.saturating_sub(radius);
        (self.slice(from, head.saturating_add(radius).saturating_add(1)), from)
    }

    /// Cells `from..to` counted as `head_index` counts, of those written or visited, as `sim::Tape::slice` gives a
    /// char tape's.
    #[must_use]
    pub fn slice(&self, from: usize, to: usize) -> Vec<Cell> {
        self.left.iter().rev().chain(&self.right).skip(from).take(to.saturating_sub(from)).copied().collect()
    }

    /// The cell under the head, which `new` or the move that reached it has pushed.
    fn under(&mut self) -> Option<&mut Cell> {
        let (right, k) = place(self.head);
        let half = if right { &mut self.right } else { &mut self.left };
        half.get_mut(k)
    }

    fn step(&mut self, m: Move) {
        self.head = match m {
            Move::L => self.head.saturating_sub(1),
            Move::R => self.head.saturating_add(1),
            Move::S => return,
        };
        let (right, k) = place(self.head);
        let half = if right { &mut self.right } else { &mut self.left };
        if k >= half.len() {
            half.push(Cell::Blank);
        }
    }
}

/// Where cell `i` is kept: `(true, k)` is `right[k]` and `(false, k)` is `left[k]`.
fn place(i: i64) -> (bool, usize) {
    match usize::try_from(i) {
        Ok(k) => (true, k),
        Err(_) => (false, usize::try_from(-1 - i).unwrap_or(usize::MAX)),
    }
}

/// The tapes a run of `m` starts from: a value tape holds 0, `Shared` a 0 per register, BOX its mark,
/// and STACK and HEAP nothing. Every head is on cell 0.
#[must_use]
pub fn initial_tapes(m: &Machine) -> Vec<Tape> {
    let start = |role: &TapeRole| match role {
        TapeRole::Reg(_) | TapeRole::Pairs | TapeRole::Boxes | TapeRole::Work => vec![Cell::Nat(0)],
        TapeRole::Shared(regs) => vec![Cell::Nat(0); regs.len()],
        TapeRole::Stack | TapeRole::Heap => Vec::new(),
        TapeRole::Box => vec![Cell::Mark],
    };
    m.tapes.iter().map(|role| Tape::new(start(role))).collect()
}

/// Where a run stopped: its tapes, the state it ended in, why, and after how many steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Final {
    pub tapes: Vec<Tape>,
    pub state: StateId,
    pub status: TmStatus,
    pub steps: u64,
}

/// Runs `m` from `initial_tapes` until it halts or meets a cap. `watch` sees the start state and then
/// each state a step enters, so a caller can line a step up with the instruction that entered it.
pub fn simulate(m: &Machine, caps: TmCaps, watch: &mut dyn FnMut(StateId)) -> Final {
    let mut cursor = SymbolicCursor::new(m, caps);
    watch(cursor.state());
    while cursor.step() {
        watch(cursor.state());
    }
    // `None` only if `step` stopped without saying why, which it never does; the run is over either way.
    let status = cursor.status().unwrap_or(TmStatus::Halted);
    let (state, steps) = (cursor.state(), cursor.steps_taken());
    Final { tapes: cursor.into_tapes(), state, status, steps }
}

/// Whether `rule` fires on `read`, the cells under the heads, leaving what it writes in `pending` when it
/// does. Every write is computed from `read` before any lands, so `t0 := t1, t1 := t0` swaps.
pub(super) fn fires(rule: &Rule, read: &[Cell], pending: &mut Vec<(usize, Cell)>) -> bool {
    pending.clear();
    rule.tests.iter().all(|&(t, p)| read.get(t).is_some_and(|&c| holds(p, c)))
        && rule.guard.as_ref().is_none_or(|g| eval(g, read).and_then(Cell::word).is_some_and(|v| v != 0))
        && rule.writes.iter().all(|(t, w)| {
            let cell = match w {
                Write::Blank => Some(Cell::Blank),
                Write::Value(e) => eval(e, read),
            };
            if let Some(c) = cell {
                pending.push((*t, c));
            }
            cell.is_some()
        })
}

/// Lands the writes `fires` left in `pending` for `rule`, emptying it, then makes the rule's moves.
pub(super) fn apply(rule: &Rule, pending: &mut Vec<(usize, Cell)>, tapes: &mut [Tape]) {
    for (t, c) in pending.drain(..) {
        if let Some(cell) = tapes.get_mut(t).and_then(Tape::under) {
            *cell = c;
        }
    }
    for &(t, mv) in &rule.moves {
        if let Some(tape) = tapes.get_mut(t) {
            tape.step(mv);
        }
    }
}

fn holds(p: Pat, c: Cell) -> bool {
    match p {
        Pat::Blank => c == Cell::Blank,
        Pat::Mark => c == Cell::Mark,
        Pat::Number => c.word().is_some(),
    }
}

/// The number `e` comes to over `read`, the cells under the heads, or `None` when it reads a cell that is not a
/// number or rxm faults on it. Either way the rule does not fire, so the rule after it can route the fault.
fn eval(e: &Expr, read: &[Cell]) -> Option<Cell> {
    let word = |e: &Expr| eval(e, read).and_then(Cell::word);
    match e {
        Expr::Lit(n) => Some(Cell::Nat(*n)),
        Expr::IntLit(i) => Some(Cell::Int(*i)),
        Expr::At(t) => read.get(*t).copied().filter(|c| c.word().is_some()),
        Expr::Bin(op, a, b) => {
            let v = eval_bin(*op, word(a)?, word(b)?).ok()?;
            Some(if is_signed_arith(*op) { Cell::Int(v.cast_signed()) } else { Cell::Nat(v) })
        }
        Expr::NatToInt(e) => checked_nat_to_int(word(e)?).ok().map(Cell::Int),
        Expr::IntToNat(e) => checked_int_to_nat(word(e)?.cast_signed()).ok().map(Cell::Nat),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::BinOp;
    use crate::tm::symbolic::State;
    use crate::tm::test_fixtures::every_op;
    use crate::tm::{DEFAULT_CAPS, Instr, Program, Reg};
    use crate::trace::{RxmCursor, RxmStatus, WordTag};

    const CAPS: TmCaps = TmCaps { steps: 1_000, cells: 1_000 };

    fn rule(next: StateId) -> Rule {
        Rule { tests: Vec::new(), guard: None, writes: Vec::new(), moves: Vec::new(), next }
    }

    fn state(name: &str, rules: Vec<Rule>) -> State {
        State { name: name.to_string(), accept: false, rules }
    }

    fn accept(name: &str) -> State {
        State { name: name.to_string(), accept: true, rules: Vec::new() }
    }

    fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
        Expr::Bin(op, Box::new(a), Box::new(b))
    }

    fn put(tape: usize, e: Expr) -> (usize, Write) {
        (tape, Write::Value(e))
    }

    /// `n` register tapes and a state 0 that loads `values` into them, since every register tape
    /// starts at 0, then goes to `states[0]`, which is state 1.
    fn loaded(n: u32, values: &[u64], states: Vec<State>) -> Machine {
        loaded_with(n, values.iter().map(|&v| Expr::Lit(v)), states)
    }

    /// `loaded` with the numbers `values` come to.
    fn loaded_with(n: u32, values: impl IntoIterator<Item = Expr>, states: Vec<State>) -> Machine {
        let load = Rule { writes: values.into_iter().enumerate().map(|(t, e)| put(t, e)).collect(), ..rule(1) };
        let mut all = vec![state("load", vec![load])];
        all.extend(states);
        Machine { tapes: (0..n).map(|k| TapeRole::Reg(Reg::Loc(k))).collect(), states: all, start: 0 }
    }

    fn run(m: &Machine) -> Final {
        simulate(m, CAPS, &mut |_| {})
    }

    /// Numbers at the edges of a `u64` and of an `i64`, as unsigned and as signed cells.
    fn numbers() -> Vec<Cell> {
        let top = i64::MAX.cast_unsigned();
        let nats = [0, 1, 2, 7, top, top + 1, u64::MAX - 1, u64::MAX].map(Cell::Nat);
        let ints = [i64::MIN, -1, 0, 1, i64::MAX].map(Cell::Int);
        nats.into_iter().chain(ints).collect()
    }

    /// The expression that writes the number `c`, and the instruction that loads it into `r` in rxm.
    fn literal(c: Cell, r: Reg) -> (Expr, Instr) {
        match c {
            Cell::Nat(n) => (Expr::Lit(n), Instr::Li(r, n)),
            Cell::Int(i) => (Expr::IntLit(i), Instr::LiInt(r, i)),
            Cell::Blank | Cell::Mark => panic!("{c:?} is not a number"),
        }
    }

    /// `e` over `values`, one a tape: state 2 and the cell it writes, or, when it does not evaluate,
    /// state 3 and the 0 that cell starts with.
    fn computed(e: Expr, values: &[Cell]) -> (StateId, Cell) {
        let compute = Rule { writes: vec![put(2, e)], ..rule(2) };
        let states = vec![state("op", vec![compute, rule(3)]), accept("value"), accept("fault")];
        let end = run(&loaded_with(3, values.iter().map(|&v| literal(v, Reg::Rr).0), states));
        (end.state, end.tapes[2].cell(0))
    }

    /// What `computed` should give for `x`, which writes `rr` from `values` in `r0` and `r1`: rxm's
    /// word, in the cell its tag asks for, or a fault.
    fn rxm_computed(x: Instr, values: &[Cell]) -> (StateId, Cell) {
        let mut code: Vec<Instr> = (0..).zip(values).map(|(k, &v)| literal(v, Reg::Loc(k)).1).collect();
        code.extend([x, Instr::Halt]);
        let mut cursor = RxmCursor::new(Program { code, labels: Vec::new() }, DEFAULT_CAPS);
        while cursor.next().is_some() {}
        let (rr, signed) = (cursor.rr(), cursor.rr_tag() == WordTag::Signed);
        match cursor.status() {
            Some(RxmStatus::Halted) => (2, if signed { Cell::Int(rr.cast_signed()) } else { Cell::Nat(rr) }),
            Some(RxmStatus::Faulted(_)) => (3, Cell::Nat(0)),
            other => panic!("rxm ended {other:?}"),
        }
    }

    #[test]
    fn a_window_counts_its_cells_from_the_leftmost_one() {
        let mut tape = Tape::new([0, 1, 2].map(Cell::Nat).to_vec());
        assert_eq!((tape.head_index(), tape.window(0)), (0, (vec![Cell::Nat(0)], 0)));
        tape.step(Move::L);
        tape.step(Move::L);
        *tape.under().expect("a cell under the head") = Cell::Int(-3);
        let all = [Cell::Int(-3), Cell::Blank, Cell::Nat(0), Cell::Nat(1), Cell::Nat(2)];
        for from in 0..=all.len() + 1 {
            for to in [0, 1, 2, 4, 5, 9, usize::MAX] {
                let want = all.get(from..to.min(all.len())).unwrap_or(&[]);
                assert_eq!(tape.slice(from, to), want, "{from}..{to}");
            }
        }
        for head in 0..all.len() {
            assert_eq!(tape.head_index(), head);
            for radius in [0, 1, 2, 4, usize::MAX] {
                let from = head.saturating_sub(radius);
                let to = head.saturating_add(radius).min(all.len() - 1);
                assert_eq!(tape.window(radius), (all[from..=to].to_vec(), from), "head {head}, radius {radius}");
            }
            tape.step(Move::R);
        }
    }

    #[test]
    fn a_rule_reads_every_cell_before_it_writes() {
        let swap = Rule { writes: vec![put(0, Expr::At(1)), put(1, Expr::At(0))], ..rule(2) };
        let end = run(&loaded(2, &[3, 5], vec![state("swap", vec![swap]), accept("done")]));
        assert_eq!((end.status, end.state), (TmStatus::Halted, 2));
        assert_eq!([end.tapes[0].cell(0), end.tapes[1].cell(0)], [Cell::Nat(5), Cell::Nat(3)]);
    }

    #[test]
    fn the_first_matching_rule_wins() {
        let rules = vec![
            Rule { tests: vec![(0, Pat::Blank)], ..rule(2) },
            Rule { guard: Some(Expr::Lit(0)), ..rule(3) },
            Rule { tests: vec![(0, Pat::Number)], guard: Some(Expr::At(0)), ..rule(4) },
            rule(5),
        ];
        let states = vec![state("pick", rules), accept("blank"), accept("zero"), accept("first"), accept("second")];
        let end = run(&loaded(1, &[7], states));
        assert_eq!((end.status, end.state), (TmStatus::Halted, 4));
    }

    #[test]
    fn a_write_that_cannot_evaluate_skips_its_rule() {
        let machine = |e: Expr| Machine {
            tapes: vec![TapeRole::Reg(Reg::Rr), TapeRole::Stack, TapeRole::Box],
            states: vec![
                state("try", vec![Rule { writes: vec![put(0, e)], ..rule(1) }, rule(2)]),
                accept("wrote"),
                accept("skipped"),
            ],
            start: 0,
        };
        // The first write evaluates, so the rule itself can fire; the others divide by zero, read a
        // blank and read the mark.
        let cases = [
            (bin(BinOp::Add, Expr::At(0), Expr::Lit(1)), (1, Cell::Nat(1))),
            (bin(BinOp::Div, Expr::At(0), Expr::Lit(0)), (2, Cell::Nat(0))),
            (Expr::At(1), (2, Cell::Nat(0))),
            (Expr::At(2), (2, Cell::Nat(0))),
        ];
        let got: Vec<(StateId, Cell)> = cases
            .iter()
            .map(|(e, _)| {
                let end = run(&machine(e.clone()));
                (end.state, end.tapes[0].cell(0))
            })
            .collect();
        let want: Vec<(StateId, Cell)> = cases.iter().map(|(_, w)| *w).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn each_pattern_tests_the_cell_under_its_head() {
        let tapes = vec![TapeRole::Reg(Reg::Rr), TapeRole::Stack, TapeRole::Box, TapeRole::Reg(Reg::Loc(0))];
        let held = |t: usize, p: Pat| {
            let states = vec![
                state("load", vec![Rule { writes: vec![put(3, Expr::IntLit(-3))], ..rule(1) }]),
                state("test", vec![Rule { tests: vec![(t, p)], ..rule(2) }, rule(3)]),
                accept("held"),
                accept("failed"),
            ];
            run(&Machine { tapes: tapes.clone(), states, start: 0 }).state == 2
        };
        // Tape 0 holds a number, tape 1 a blank, tape 2 the mark and tape 3 a signed number.
        let got: Vec<[bool; 4]> =
            [Pat::Blank, Pat::Mark, Pat::Number].map(|p| [0, 1, 2, 3].map(|t| held(t, p))).to_vec();
        let want = vec![[false, true, false, false], [false, false, true, false], [true, false, false, true]];
        assert_eq!(got, want);
    }

    #[test]
    fn a_blank_write_erases_its_cell() {
        let erase = Rule { writes: vec![(0, Write::Blank)], ..rule(2) };
        let end = run(&loaded(1, &[6], vec![state("erase", vec![erase]), accept("done")]));
        assert_eq!((end.state, end.tapes[0].cell(0)), (2, Cell::Blank));
    }

    #[test]
    fn a_state_with_no_matching_rule_halts() {
        let stuck = state("stuck", vec![Rule { tests: vec![(0, Pat::Blank)], ..rule(2) }]);
        let end = run(&loaded(1, &[4], vec![stuck, accept("unreached")]));
        assert_eq!((end.status, end.state, end.steps), (TmStatus::Halted, 1, 1));
    }

    /// The cap is checked before the rules, as `TmCursor::next` checks it, so a state with no rule that
    /// matches, entered as the cap is reached, ends the run at the cap.
    #[test]
    fn the_step_cap_comes_before_a_state_with_no_matching_rule() {
        let stuck = state("stuck", vec![Rule { tests: vec![(0, Pat::Blank)], ..rule(2) }]);
        let m = loaded(1, &[4], vec![stuck, accept("unreached")]);
        let end = simulate(&m, TmCaps { steps: 1, cells: 1_000 }, &mut |_| {});
        assert_eq!((end.status, end.state, end.steps), (TmStatus::HitCap, 1, 1));
    }

    #[test]
    fn a_rule_to_no_state_halts_before_it_writes() {
        let jump = Rule { writes: vec![put(0, Expr::Lit(9))], ..rule(5) };
        let m = loaded(1, &[4], vec![state("jump", vec![jump])]);
        let mut seen = Vec::new();
        let end = simulate(&m, CAPS, &mut |s| seen.push(s));
        assert_eq!((end.status, end.state, end.steps, end.tapes[0].cell(0)), (TmStatus::Halted, 1, 1, Cell::Nat(4)));
        assert_eq!(seen, [0, 1]);
    }

    #[test]
    fn arithmetic_is_rxms() {
        let (rr, r0, r1) = (Reg::Rr, Reg::Loc(0), Reg::Loc(1));
        let mut wrong = Vec::new();
        for op in every_op() {
            for a in numbers() {
                for b in numbers() {
                    let got = computed(bin(op, Expr::At(0), Expr::At(1)), &[a, b]);
                    let want = rxm_computed(Instr::Bin(op, rr, r0, r1), &[a, b]);
                    if got != want {
                        wrong.push(format!("{op:?} {a:?} {b:?}: got {got:?}, want {want:?}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn conversions_are_rxms() {
        let (rr, r0) = (Reg::Rr, Reg::Loc(0));
        let mut wrong = Vec::new();
        for c in numbers() {
            let at = || Box::new(Expr::At(0));
            for (e, x) in [
                (Expr::NatToInt(at()), Instr::NatToInt(rr, r0)),
                (Expr::IntToNat(at()), Instr::IntToNat(rr, r0)),
                (Expr::At(0), Instr::Mov(rr, r0)),
            ] {
                let (got, want) = (computed(e, &[c]), rxm_computed(x.clone(), &[c]));
                if got != want {
                    wrong.push(format!("{x:?} of {c:?}: got {got:?}, want {want:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn the_step_cap_stops_a_spin() {
        let m = Machine { tapes: Vec::new(), states: vec![state("spin", vec![rule(0)])], start: 0 };
        let end = simulate(&m, TmCaps { steps: 100, cells: 1_000 }, &mut |_| {});
        assert_eq!((end.status, end.state, end.steps), (TmStatus::HitCap, 0, 100));
    }

    #[test]
    fn the_cell_cap_stops_a_growing_tape() {
        let grow = Rule { writes: vec![put(0, Expr::Lit(1))], moves: vec![(0, Move::R)], ..rule(0) };
        let m = Machine { tapes: vec![TapeRole::Stack], states: vec![state("grow", vec![grow])], start: 0 };
        let end = simulate(&m, TmCaps { steps: 1_000, cells: 50 }, &mut |_| {});
        // Each step visits one more cell, so step 50 visits the 51st.
        assert_eq!((end.status, end.steps, end.tapes[0].cells()), (TmStatus::HitCap, 50, 51));
    }

    #[test]
    fn watch_sees_each_state_and_an_accept_on_the_step_cap_halts() {
        let m = Machine {
            tapes: Vec::new(),
            states: vec![state("a", vec![rule(1)]), state("b", vec![rule(2)]), accept("c")],
            start: 0,
        };
        let mut seen = Vec::new();
        let end = simulate(&m, TmCaps { steps: 2, cells: 0 }, &mut |s| seen.push(s));
        assert_eq!((seen, end.status, end.steps), (vec![0, 1, 2], TmStatus::Halted, 2));
    }

    #[test]
    fn a_head_walks_left_of_where_it_started() {
        let back = Rule { writes: vec![put(0, Expr::Lit(9))], moves: vec![(0, Move::L)], ..rule(0) };
        let m = Machine { tapes: vec![TapeRole::Stack], states: vec![state("back", vec![back])], start: 0 };
        let end = simulate(&m, TmCaps { steps: 3, cells: 1_000 }, &mut |_| {});
        let tape = &end.tapes[0];
        assert_eq!((tape.head(), tape.cells()), (-3, 4));
        let cells: Vec<Cell> = (-4..=1).map(|i| tape.cell(i)).collect();
        assert_eq!(cells, [Cell::Blank, Cell::Blank, Cell::Nat(9), Cell::Nat(9), Cell::Nat(9), Cell::Blank]);
    }

    #[test]
    fn initial_tapes_hold_what_each_role_starts_with() {
        let tapes = vec![
            TapeRole::Reg(Reg::Rr),
            TapeRole::Shared(vec![Reg::Loc(0), Reg::Loc(1), Reg::Arg(0)]),
            TapeRole::Pairs,
            TapeRole::Boxes,
            TapeRole::Work,
            TapeRole::Stack,
            TapeRole::Heap,
            TapeRole::Box,
        ];
        let m = Machine { tapes, states: Vec::new(), start: 0 };
        let got: Vec<(i64, usize, [Cell; 4])> =
            initial_tapes(&m).iter().map(|t| (t.head(), t.cells(), [0, 1, 2, 3].map(|i| t.cell(i)))).collect();
        let (n, b, z) = (Cell::Nat(0), Cell::Blank, 1);
        let want = vec![
            (0, z, [n, b, b, b]),
            (0, 3, [n, n, n, b]),
            (0, z, [n, b, b, b]),
            (0, z, [n, b, b, b]),
            (0, z, [n, b, b, b]),
            (0, z, [b, b, b, b]),
            (0, z, [b, b, b, b]),
            (0, z, [Cell::Mark, b, b, b]),
        ];
        assert_eq!(got, want);
    }
}
