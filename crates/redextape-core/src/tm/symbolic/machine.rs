//! The symbolic machine as data, and `Machine::validate`, the check that it is a Turing machine.

use std::collections::BTreeSet;

use crate::core::BinOp;
use crate::tm::build::OVERFLOW_STATE;
use crate::tm::{MAX_MACHINE_STATES, MAX_TAPES, Move, Reg, StateId, reg_str};

/// What a cell holds. Every cell no head has reached is `Blank`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Blank,
    /// BOX's cell 0, which a walk back along BOX stops on.
    Mark,
    Nat(u64),
    /// What an instruction rxm tags `WordTag::Signed` writes. The cell itself says it is signed, since
    /// that tag has no place on a tape.
    Int(i64),
}

impl Cell {
    /// The rxm word a number stands for, an `Int`'s in two's complement. The blank and the mark have none.
    #[must_use]
    pub fn word(self) -> Option<u64> {
        match self {
            Cell::Nat(n) => Some(n),
            Cell::Int(i) => Some(i.cast_unsigned()),
            Cell::Blank | Cell::Mark => None,
        }
    }
}

/// A test of the cell under one head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pat {
    Blank,
    Mark,
    Number,
}

/// A value computed from the cells under the heads as the step began.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Lit(u64),
    IntLit(i64),
    /// The number under tape `.0`'s head, signed or not as its cell is. A blank or the mark has none, so
    /// the expression has no value.
    At(usize),
    /// Evaluated on its operands' words by `trace::eval_bin`, the function rxm itself runs, so the two
    /// cannot disagree. Signed arithmetic gives an `Int` and every other operator a `Nat`.
    Bin(BinOp, Box<Expr>, Box<Expr>),
    /// An `Int`, by `trace::checked_nat_to_int`. A word over `i64::MAX` has no value.
    NatToInt(Box<Expr>),
    /// A `Nat`, by `trace::checked_int_to_nat`. A negative number has no value.
    IntToNat(Box<Expr>),
}

/// What a rule writes under one head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Write {
    Blank,
    Value(Expr),
}

/// One transition. A tape no test names matches any cell, one no write names keeps its cell, and one
/// no move names stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub tests: Vec<(usize, Pat)>,
    /// Holds when it evaluates to a nonzero number.
    pub guard: Option<Expr>,
    pub writes: Vec<(usize, Write)>,
    pub moves: Vec<(usize, Move)>,
    pub next: StateId,
}

/// A control state. Its rules are tried in order and the first that matches fires.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub name: String,
    pub accept: bool,
    pub rules: Vec<Rule>,
}

/// What a tape holds, which gives it its name and says whether its head may leave cell 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TapeRole {
    /// One register, in cell 0.
    Reg(Reg),
    /// These registers, a cell each in this order.
    Shared(Vec<Reg>),
    /// HEAP's pair count.
    Pairs,
    /// BOX's box count.
    Boxes,
    Work,
    Stack,
    Heap,
    Box,
}

impl TapeRole {
    /// A register tape is named as `reg_str` spells its register, every other tape after its role.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            TapeRole::Reg(r) => reg_str(*r),
            TapeRole::Shared(_) => "shared".to_string(),
            TapeRole::Pairs => "pairs".to_string(),
            TapeRole::Boxes => "boxes".to_string(),
            TapeRole::Work => "work".to_string(),
            TapeRole::Stack => "stack".to_string(),
            TapeRole::Heap => "heap".to_string(),
            TapeRole::Box => "box".to_string(),
        }
    }

    /// Whether the head may move. A tape holding one value keeps its head on it, so every rule reads
    /// that value without a walk.
    #[must_use]
    pub fn moves(&self) -> bool {
        match self {
            TapeRole::Shared(_) | TapeRole::Stack | TapeRole::Heap | TapeRole::Box => true,
            TapeRole::Reg(_) | TapeRole::Pairs | TapeRole::Boxes | TapeRole::Work => false,
        }
    }
}

/// A symbolic Turing machine. `tapes` fixes how many tapes it has and what each holds; `states` is
/// indexed by `StateId`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    pub tapes: Vec<TapeRole>,
    pub states: Vec<State>,
    pub start: StateId,
}

impl Machine {
    /// Each way this machine is not a Turing machine within `MAX_TAPES` tapes and
    /// `MAX_MACHINE_STATES` states: a state or tape out of range, a rule writing or moving one tape
    /// twice, and a move on a tape whose head stays on cell 0. Empty means valid, as for
    /// `tm::Machine::validate`.
    #[must_use]
    pub fn validate(&self) -> Vec<String> {
        let mut errs = Vec::new();
        let (tapes, states) = (self.tapes.len(), self.states.len());
        if tapes > MAX_TAPES {
            errs.push(format!("{tapes} tapes, more than MAX_TAPES ({MAX_TAPES})"));
        }
        if states > MAX_MACHINE_STATES {
            errs.push(format!("{states} states, more than MAX_MACHINE_STATES ({MAX_MACHINE_STATES})"));
        }
        if self.start as usize >= states {
            errs.push(format!("start state {} out of range (states: {states})", self.start));
        }
        let out = |t: usize| (t >= tapes).then(|| format!("tape {t}, out of range (tapes: {tapes})"));
        for (i, s) in self.states.iter().enumerate() {
            for (j, r) in s.rules.iter().enumerate() {
                let mut err = |what: String| errs.push(format!("state {i} `{}` rule {j}: {what}", s.name));
                if r.next as usize >= states {
                    err(format!("next {} out of range (states: {states})", r.next));
                }
                for t in r.tests.iter().filter_map(|&(t, _)| out(t)) {
                    err(format!("a test names {t}"));
                }
                for t in r.guard.iter().flat_map(read_by).filter_map(out) {
                    err(format!("the guard reads {t}"));
                }
                let mut written = BTreeSet::new();
                for (t, w) in &r.writes {
                    if let Some(o) = out(*t) {
                        err(format!("a write names {o}"));
                    }
                    if let Write::Value(e) = w {
                        for o in read_by(e).into_iter().filter_map(out) {
                            err(format!("a write reads {o}"));
                        }
                    }
                    if !written.insert(*t) {
                        err(format!("writes tape {t} twice"));
                    }
                }
                let mut moved = BTreeSet::new();
                for &(t, m) in &r.moves {
                    if let Some(o) = out(t) {
                        err(format!("a move names {o}"));
                    } else if let Some(role) = self.tapes.get(t).filter(|role| m != Move::S && !role.moves()) {
                        let name = role.name();
                        err(format!("moves tape {t} (`{name}`) {m:?}, but a `{name}` tape's head stays on cell 0"));
                    }
                    if !moved.insert(t) {
                        err(format!("moves tape {t} twice"));
                    }
                }
            }
        }
        errs
    }

    /// Where register `r` lives: its tape, and its cell there counted from where that tape's head
    /// began, or `None` when no tape holds it.
    #[must_use]
    pub fn reg_cell(&self, r: Reg) -> Option<(usize, i64)> {
        self.tapes.iter().enumerate().find_map(|(t, role)| match role {
            TapeRole::Reg(own) if *own == r => Some((t, 0)),
            TapeRole::Shared(regs) => {
                regs.iter().position(|&x| x == r).and_then(|k| i64::try_from(k).ok()).map(|k| (t, k))
            }
            _ => None,
        })
    }

    /// Whether `state` is where a lowered machine halts on a signed overflow: a non-accept state named
    /// `OVERFLOW_STATE`, the test `is_overflow_guard` makes on a char machine.
    #[must_use]
    pub fn is_overflow(&self, state: StateId) -> bool {
        self.states.get(state as usize).is_some_and(|s| !s.accept && s.name == OVERFLOW_STATE)
    }
}

/// The tapes `e` reads, each once.
fn read_by(e: &Expr) -> BTreeSet<usize> {
    fn walk(e: &Expr, into: &mut BTreeSet<usize>) {
        match e {
            Expr::Lit(_) | Expr::IntLit(_) => {}
            Expr::At(t) => {
                into.insert(*t);
            }
            Expr::NatToInt(a) | Expr::IntToNat(a) => walk(a, into),
            Expr::Bin(_, a, b) => {
                walk(a, into);
                walk(b, into);
            }
        }
    }
    let mut into = BTreeSet::new();
    walk(e, &mut into);
    into
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accept() -> State {
        State { name: "done".to_string(), accept: true, rules: Vec::new() }
    }

    /// A machine with a tape of every role, whose one rule tests, guards, writes and moves.
    fn well_formed() -> Machine {
        let tapes = vec![
            TapeRole::Reg(Reg::Rr),
            TapeRole::Shared(vec![Reg::Loc(0), Reg::Arg(0)]),
            TapeRole::Pairs,
            TapeRole::Boxes,
            TapeRole::Work,
            TapeRole::Stack,
            TapeRole::Heap,
            TapeRole::Box,
        ];
        let step = Rule {
            tests: vec![(5, Pat::Blank), (7, Pat::Mark)],
            guard: Some(Expr::Bin(BinOp::Eq, Box::new(Expr::At(4)), Box::new(Expr::Lit(0)))),
            writes: vec![
                (0, Write::Value(Expr::Bin(BinOp::Add, Box::new(Expr::At(2)), Box::new(Expr::Lit(1))))),
                (5, Write::Blank),
            ],
            moves: vec![(0, Move::S), (1, Move::R), (5, Move::R), (6, Move::L), (7, Move::S)],
            next: 1,
        };
        let go = State { name: "go".to_string(), accept: false, rules: vec![step] };
        Machine { tapes, states: vec![go, accept()], start: 0 }
    }

    /// `well_formed` with one change to its one rule.
    fn breaking(change: impl FnOnce(&mut Rule)) -> Machine {
        let mut m = well_formed();
        change(&mut m.states[0].rules[0]);
        m
    }

    #[test]
    fn validate_names_each_violation() {
        assert_eq!(well_formed().validate(), Vec::<String>::new());
        // An empty name, so the million clones allocate nothing.
        let unnamed = State { name: String::new(), accept: true, rules: Vec::new() };
        let cases = [
            (Machine { tapes: vec![TapeRole::Work; MAX_TAPES + 1], states: vec![accept()], start: 0 }, "MAX_TAPES"),
            (
                Machine { tapes: Vec::new(), states: vec![unnamed; MAX_MACHINE_STATES + 1], start: 0 },
                "MAX_MACHINE_STATES",
            ),
            (Machine { start: 2, ..well_formed() }, "start state 2 out of range"),
            (breaking(|r| r.next = 2), "next 2 out of range"),
            (breaking(|r| r.tests.push((8, Pat::Number))), "a test names tape 8"),
            (breaking(|r| r.guard = Some(Expr::At(8))), "the guard reads tape 8"),
            (breaking(|r| r.writes.push((8, Write::Blank))), "a write names tape 8"),
            (breaking(|r| r.writes.push((3, Write::Value(Expr::At(8))))), "a write reads tape 8"),
            (
                breaking(|r| r.writes.push((3, Write::Value(Expr::NatToInt(Box::new(Expr::At(8))))))),
                "a write reads tape 8",
            ),
            (
                breaking(|r| r.writes.push((3, Write::Value(Expr::IntToNat(Box::new(Expr::At(8))))))),
                "a write reads tape 8",
            ),
            (breaking(|r| r.moves.push((8, Move::S))), "a move names tape 8"),
            (breaking(|r| r.writes.push((0, Write::Blank))), "writes tape 0 twice"),
            (breaking(|r| r.moves.push((5, Move::L))), "moves tape 5 twice"),
            (breaking(|r| r.moves.push((4, Move::R))), "moves tape 4 (`work`) R"),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .filter_map(|(m, says)| {
                let errs = m.validate();
                (errs.len() != 1 || !errs[0].contains(says)).then(|| format!("want one {says:?}, got {errs:?}"))
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn tape_roles_have_the_names_and_heads_the_spec_gives() {
        let roles = [
            (TapeRole::Reg(Reg::Rr), "rr", false),
            (TapeRole::Reg(Reg::Loc(3)), "r3", false),
            (TapeRole::Reg(Reg::Arg(1)), "a1", false),
            (TapeRole::Shared(vec![Reg::Loc(0)]), "shared", true),
            (TapeRole::Pairs, "pairs", false),
            (TapeRole::Boxes, "boxes", false),
            (TapeRole::Work, "work", false),
            (TapeRole::Stack, "stack", true),
            (TapeRole::Heap, "heap", true),
            (TapeRole::Box, "box", true),
        ];
        let got: Vec<(String, bool)> = roles.iter().map(|(r, _, _)| (r.name(), r.moves())).collect();
        let want: Vec<(String, bool)> = roles.iter().map(|(_, n, m)| ((*n).to_string(), *m)).collect();
        assert_eq!(got, want);
    }
}
