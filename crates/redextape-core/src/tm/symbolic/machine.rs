//! The symbolic machine as data, and `Machine::validate`, the check that it is a Turing machine.

use std::collections::{BTreeSet, HashSet};
use std::fmt;

use crate::core::BinOp;
use crate::tm::build::OVERFLOW_STATE;
use crate::tm::machine::name_representable;
use crate::tm::{MAX_MACHINE_STATES, MAX_TAPES, Move, Reg, StateId, reg_str};

/// How deep operations and conversions may nest in an expression. The bound is on text, whose reader recurses
/// into each level, and `Machine::validate` holds a machine to it so that every valid one can be read back.
pub const MAX_EXPR_DEPTH: usize = 64;

/// What a cell holds. Every cell no head has reached is `Blank`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Blank,
    /// BOX's cell 0, which a walk back along BOX stops on.
    Mark,
    Nat(u64),
    /// What signed arithmetic, `n2i` and a negative literal write. The cell itself says it is signed, since
    /// rxm's `WordTag` has no place on a tape. A signed literal from 0 up is written as a `Nat`, whose word
    /// is the same, because the text form has one spelling for a number.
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

/// As the text form writes what a cell holds.
impl fmt::Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cell::Blank => f.write_str("_"),
            Cell::Mark => f.write_str("#"),
            Cell::Nat(n) => write!(f, "{n}"),
            Cell::Int(i) => write!(f, "{i}"),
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

/// A value computed from the cells under the heads as the step began. Each value has one spelling, so that a
/// machine printed and parsed is the same machine: `Machine::validate` refuses the others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Lit(u64),
    /// A negative number. One from 0 up is a `Lit`.
    IntLit(i64),
    /// The number under tape `.0`'s head, signed or not as its cell is. A blank or the mark has none, so
    /// the expression has no value.
    At(usize),
    /// Evaluated on its operands' words by `trace::eval_bin`, the function rxm itself runs, so the two
    /// cannot disagree. Signed arithmetic gives an `Int` and every other operator a `Nat`. Never `IEq` or
    /// `INe`, which are `Eq` and `Ne` on words.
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

    /// The registers whose cells are on this tape, in cell order.
    fn registers(&self) -> &[Reg] {
        match self {
            TapeRole::Reg(r) => std::slice::from_ref(r),
            TapeRole::Shared(regs) => regs,
            TapeRole::Pairs | TapeRole::Boxes | TapeRole::Work | TapeRole::Stack | TapeRole::Heap | TapeRole::Box => {
                &[]
            }
        }
    }

    fn is_register_tape(&self) -> bool {
        match self {
            TapeRole::Reg(_) | TapeRole::Shared(_) => true,
            TapeRole::Pairs | TapeRole::Boxes | TapeRole::Work | TapeRole::Stack | TapeRole::Heap | TapeRole::Box => {
                false
            }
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

/// The part of a machine that a problem is in, which is the line of its text the problem stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    /// No one part of it.
    Whole,
    Start,
    Tapes,
    State(usize),
    /// Rule `.1` of state `.0`.
    Rule(usize, usize),
}

impl Machine {
    /// Each way this machine is not a Turing machine the text form can hold, within `MAX_TAPES` tapes and
    /// `MAX_MACHINE_STATES` states. Empty means valid, as for `tm::Machine::validate`, and is what the text's
    /// round trip rests on:
    ///
    /// - each tape has a name of its own, each register at most one cell, and `Shared` a register;
    /// - each state has a name of its own that the text can hold, and an accept state no rules;
    /// - a rule names states and tapes that are there, writes and moves a tape once at most, moves one only
    ///   left or right, and never a tape whose head stays on cell 0;
    /// - an expression has its one spelling and nests at most `MAX_EXPR_DEPTH` deep.
    #[must_use]
    pub fn validate(&self) -> Vec<String> {
        let name = |i: usize| self.states.get(i).map_or("", |s| s.name.as_str());
        self.problems()
            .into_iter()
            .map(|(part, what)| match part {
                Part::Rule(i, j) => format!("state {i} `{}` rule {j}: {what}", name(i)),
                Part::Whole | Part::Start | Part::Tapes | Part::State(_) => what,
            })
            .collect()
    }

    /// `validate`'s messages, each with the part of the machine it is about in place of that part's name.
    pub(super) fn problems(&self) -> Vec<(Part, String)> {
        let mut errs = self.tape_problems();
        let states = self.states.len();
        if states > MAX_MACHINE_STATES {
            errs.push((Part::Whole, format!("{states} states, more than MAX_MACHINE_STATES ({MAX_MACHINE_STATES})")));
        }
        if self.start as usize >= states {
            errs.push((Part::Start, format!("start state {} out of range (states: {states})", self.start)));
        }
        let mut names: HashSet<&str> = HashSet::with_capacity(states);
        for (i, s) in self.states.iter().enumerate() {
            let mut err = |what: String| errs.push((Part::State(i), what));
            if !name_representable(&s.name) {
                err(format!(
                    "state {i} name {:?} is not representable (whitespace or reserved char ; * : [ ])",
                    s.name
                ));
            }
            if !names.insert(&s.name) {
                err(format!("duplicate state name `{}`", s.name));
            }
            if s.accept && !s.rules.is_empty() {
                err(format!("accept state `{}` must have no rules", s.name));
            }
            for (j, r) in s.rules.iter().enumerate() {
                self.rule_problems(r, &mut |what| errs.push((Part::Rule(i, j), what)));
            }
        }
        errs
    }

    fn tape_problems(&self) -> Vec<(Part, String)> {
        let mut errs = Vec::new();
        if self.tapes.len() > MAX_TAPES {
            errs.push(format!("{} tapes, more than MAX_TAPES ({MAX_TAPES})", self.tapes.len()));
        }
        let (mut names, mut placed) = (HashSet::new(), HashSet::new());
        for role in &self.tapes {
            if !names.insert(role.name()) {
                // Its registers would only say the same thing again.
                errs.push(format!("two tapes are named `{}`", role.name()));
                continue;
            }
            if role.is_register_tape() && role.registers().is_empty() {
                errs.push("the `shared` tape holds no register".to_string());
            }
            for &r in role.registers() {
                if !placed.insert(reg_str(r)) {
                    errs.push(format!("register `{}` has two cells", reg_str(r)));
                }
            }
        }
        errs.into_iter().map(|what| (Part::Tapes, what)).collect()
    }

    fn rule_problems(&self, r: &Rule, err: &mut dyn FnMut(String)) {
        let (tapes, states) = (self.tapes.len(), self.states.len());
        let out = |t: usize| (t >= tapes).then(|| format!("tape {t}, out of range (tapes: {tapes})"));
        // A tape as a message names it: by its index, and by its name where it has one.
        let named = |t: usize| match self.tapes.get(t) {
            Some(role) => format!("tape {t} (`{}`)", role.name()),
            None => format!("tape {t}"),
        };
        if r.next as usize >= states {
            err(format!("next {} out of range (states: {states})", r.next));
        }
        for t in r.tests.iter().filter_map(|&(t, _)| out(t)) {
            err(format!("a test names {t}"));
        }
        if let Some(guard) = &r.guard {
            let found = Walk::of(guard);
            found.tapes.into_iter().filter_map(out).for_each(|t| err(format!("the guard reads {t}")));
            found.wrong.into_iter().for_each(&mut *err);
        }
        let mut written = BTreeSet::new();
        for (t, w) in &r.writes {
            if let Some(o) = out(*t) {
                err(format!("a write names {o}"));
            }
            if let Write::Value(e) = w {
                let found = Walk::of(e);
                found.tapes.into_iter().filter_map(out).for_each(|t| err(format!("a write reads {t}")));
                found.wrong.into_iter().for_each(&mut *err);
            }
            if !written.insert(*t) {
                err(format!("writes {} twice", named(*t)));
            }
        }
        let mut moved = BTreeSet::new();
        for &(t, m) in &r.moves {
            if let Some(o) = out(t) {
                err(format!("a move names {o}"));
            } else if m == Move::S {
                err(format!("moves {} S; a tape that stays is left out", named(t)));
            } else if let Some(role) = self.tapes.get(t).filter(|role| !role.moves()) {
                err(format!("moves {} {m:?}, but a `{}` tape's head stays on cell 0", named(t), role.name()));
            }
            if !moved.insert(t) {
                err(format!("moves {} twice", named(t)));
            }
        }
    }

    /// How many tapes hold registers, the shared one counted once.
    #[must_use]
    pub fn reg_tapes(&self) -> usize {
        self.tapes.iter().filter(|role| role.is_register_tape()).count()
    }

    /// Where register `r` lives: its tape, and its cell there counted from where that tape's head
    /// began, or `None` when no tape holds it.
    #[must_use]
    pub fn reg_cell(&self, r: Reg) -> Option<(usize, i64)> {
        self.tapes.iter().enumerate().find_map(|(t, role)| match role {
            TapeRole::Reg(own) => (*own == r).then_some((t, 0)),
            TapeRole::Shared(regs) => {
                regs.iter().position(|&x| x == r).and_then(|k| i64::try_from(k).ok()).map(|k| (t, k))
            }
            TapeRole::Pairs | TapeRole::Boxes | TapeRole::Work | TapeRole::Stack | TapeRole::Heap | TapeRole::Box => {
                None
            }
        })
    }

    /// Whether `state` is where a lowered machine halts on a signed overflow: a non-accept state named
    /// `OVERFLOW_STATE`, the test `is_overflow_guard` makes on a char machine.
    #[must_use]
    pub fn is_overflow(&self, state: StateId) -> bool {
        self.states.get(state as usize).is_some_and(|s| !s.accept && s.name == OVERFLOW_STATE)
    }
}

/// `op`, or the operator that computes the same where `op` is not the spelling a machine uses: two words are
/// equal signed or not.
pub(super) fn one_spelling(op: BinOp) -> BinOp {
    match op {
        BinOp::IEq => BinOp::Eq,
        BinOp::INe => BinOp::Ne,
        BinOp::Add
        | BinOp::Sub
        | BinOp::Mul
        | BinOp::Eq
        | BinOp::Ne
        | BinOp::Lt
        | BinOp::Le
        | BinOp::Gt
        | BinOp::Ge
        | BinOp::Div
        | BinOp::Mod
        | BinOp::IAdd
        | BinOp::ISub
        | BinOp::IMul
        | BinOp::IDiv
        | BinOp::IMod
        | BinOp::ILt
        | BinOp::ILe
        | BinOp::IGt
        | BinOp::IGe => op,
    }
}

/// What the parser and `validate` both say of an expression past `MAX_EXPR_DEPTH`.
pub(super) fn too_deep() -> String {
    format!("an expression nests deeper than {MAX_EXPR_DEPTH}")
}

/// What a walk of an expression comes across: the tapes it reads, and what `validate` says of the rest, each
/// once.
#[derive(Default)]
struct Walk {
    tapes: BTreeSet<usize>,
    wrong: BTreeSet<String>,
}

impl Walk {
    fn of(e: &Expr) -> Walk {
        let mut walk = Walk::default();
        walk.visit(e, 0);
        walk
    }

    /// Walks `e`, which stands inside `depth` operations, and stops at the limit, so an expression built to run
    /// the walk out of stack does not.
    fn visit(&mut self, e: &Expr, depth: usize) {
        match e {
            Expr::Lit(_) => {}
            Expr::IntLit(i) => {
                if *i >= 0 {
                    self.wrong.insert(format!("the literal {i} is signed but not negative"));
                }
            }
            Expr::At(t) => {
                self.tapes.insert(*t);
            }
            Expr::NatToInt(_) | Expr::IntToNat(_) | Expr::Bin(..) if depth >= MAX_EXPR_DEPTH => {
                self.wrong.insert(too_deep());
            }
            Expr::NatToInt(a) | Expr::IntToNat(a) => self.visit(a, depth + 1),
            Expr::Bin(op, a, b) => {
                let same = one_spelling(*op);
                if same != *op {
                    self.wrong.insert(format!("an expression uses {op:?}, which is spelled {same:?}"));
                }
                self.visit(a, depth + 1);
                self.visit(b, depth + 1);
            }
        }
    }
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
            moves: vec![(1, Move::R), (5, Move::R), (6, Move::L)],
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
        let registers = (0..).map(|k| TapeRole::Reg(Reg::Loc(k))).take(MAX_TAPES + 1).collect();
        let numbered = |i: usize| State { name: format!("s{i}"), accept: true, rules: Vec::new() };
        let states = (0..=MAX_MACHINE_STATES).map(numbered).collect();
        let holding = |tapes: Vec<TapeRole>| Machine { tapes, states: vec![accept()], start: 0 };
        let named = |name: &str| {
            let mut m = well_formed();
            m.states[0].name = name.to_string();
            m
        };
        let writing = |e: Expr| breaking(|r| r.writes.push((3, Write::Value(e))));
        let nested = |depth: usize| (0..depth).fold(Expr::At(2), |e, _| Expr::NatToInt(Box::new(e)));
        let one = || Box::new(Expr::Lit(1));
        let cases = [
            (Machine { tapes: registers, states: vec![accept()], start: 0 }, "MAX_TAPES"),
            (Machine { tapes: Vec::new(), states, start: 0 }, "MAX_MACHINE_STATES"),
            (holding(vec![TapeRole::Work, TapeRole::Work]), "two tapes are named `work`"),
            (holding(vec![TapeRole::Reg(Reg::Rr), TapeRole::Reg(Reg::Rr)]), "two tapes are named `rr`"),
            (
                holding(vec![TapeRole::Shared(vec![Reg::Rr]), TapeRole::Shared(vec![Reg::Rr])]),
                "two tapes are named `shared`",
            ),
            (
                holding(vec![TapeRole::Shared(vec![Reg::Rr, Reg::Loc(0)]), TapeRole::Reg(Reg::Rr)]),
                "register `rr` has two cells",
            ),
            (holding(vec![TapeRole::Shared(vec![Reg::Arg(1), Reg::Arg(1)])]), "register `a1` has two cells"),
            (holding(vec![TapeRole::Shared(Vec::new())]), "the `shared` tape holds no register"),
            (named(""), "state 0 name \"\" is not representable"),
            (named("a b"), "state 0 name \"a b\" is not representable"),
            (named("a;b"), "state 0 name \"a;b\" is not representable"),
            (named("a*b"), "state 0 name \"a*b\" is not representable"),
            (named("a:b"), "state 0 name \"a:b\" is not representable"),
            (named("[a"), "state 0 name \"[a\" is not representable"),
            (named("a]"), "state 0 name \"a]\" is not representable"),
            (named("done"), "duplicate state name `done`"),
            (
                {
                    let mut m = well_formed();
                    m.states[0].accept = true;
                    m
                },
                "accept state `go` must have no rules",
            ),
            (breaking(|r| r.moves.push((7, Move::S))), "moves tape 7 (`box`) S; a tape that stays is left out"),
            (writing(Expr::IntLit(0)), "the literal 0 is signed but not negative"),
            (breaking(|r| r.guard = Some(Expr::IntLit(7))), "the literal 7 is signed but not negative"),
            (writing(Expr::Bin(BinOp::IEq, one(), one())), "uses IEq, which is spelled Eq"),
            (writing(Expr::Bin(BinOp::INe, one(), one())), "uses INe, which is spelled Ne"),
            (writing(nested(MAX_EXPR_DEPTH + 1)), "an expression nests deeper than 64"),
            (breaking(|r| r.guard = Some(nested(1_000))), "an expression nests deeper than 64"),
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
            (breaking(|r| r.moves.push((8, Move::R))), "a move names tape 8"),
            (breaking(|r| r.writes.push((0, Write::Blank))), "writes tape 0 (`rr`) twice"),
            (breaking(|r| r.moves.push((5, Move::L))), "moves tape 5 (`stack`) twice"),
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

    /// `shared` is one register tape however many registers it holds.
    #[test]
    fn reg_tapes_counts_the_tapes_that_hold_registers() {
        assert_eq!(well_formed().reg_tapes(), 2);
        assert_eq!(Machine { tapes: vec![TapeRole::Work], states: vec![accept()], start: 0 }.reg_tapes(), 0);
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
