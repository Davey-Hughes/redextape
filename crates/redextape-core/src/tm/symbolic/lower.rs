//! The lowering from rxm to the symbolic machine. While the count allows, each register has a tape of
//! its own whose head never leaves its one cell, so an instruction that only reads and writes registers
//! is one step. Below a tape per register the rest share one tape, whose head the lowering tracks and
//! walks. The "Tapes" section of `docs/superpowers/specs/2026-12-18-symbolic-tm-design.md` describes that
//! walk, the layout of HEAP and BOX, and the folded steps, which do two things at once.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::core::BinOp;
use crate::tm::build::OVERFLOW_STATE;
use crate::tm::cleanup;
use crate::tm::lower_tm::{instr_regs, is_signed_arith};
use crate::tm::symbolic::machine::{Expr, Machine, Pat, Rule, State, TapeRole, Write, one_spelling};
use crate::tm::{FrameMode, Instr, MAX_MACHINE_STATES, MAX_TAPES, Move, OptConfig, Program, Reg, StateId};

/// How many register tapes to build: `Auto` lets `resolve_reg_tapes` choose, and `Count(n)` asks for `n`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RegTapes {
    #[default]
    Auto,
    Count(usize),
}

impl RegTapes {
    /// Parse a `--reg-tapes` value: `auto`, or a count from 1 to `MAX_REG_TAPES`. A number is digits alone, with no
    /// sign; leading zeros are read as if they were not there.
    #[must_use]
    pub fn parse(s: &str) -> Option<RegTapes> {
        if s == "auto" {
            return Some(RegTapes::Auto);
        }
        // `usize`'s own `parse` takes a `+` too.
        if !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        in_range(RegTapes::Count(s.parse().ok()?)).ok()
    }
}

/// The most register tapes a machine has: the six fixed tapes leave this many under `MAX_TAPES`, the
/// most the `.tm` parser reads.
pub const MAX_REG_TAPES: usize = MAX_TAPES - 6;

/// Why a register tape count was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegTapesError {
    /// Not between 1 and `MAX_REG_TAPES`.
    OutOfRange { asked: usize },
}

impl fmt::Display for RegTapesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegTapesError::OutOfRange { asked } => {
                write!(f, "the register tape count must be between 1 and {MAX_REG_TAPES}, not {asked}")
            }
        }
    }
}

impl std::error::Error for RegTapesError {}

/// `ask`, or `OutOfRange` when it is `Count(n)` for none or for more than `MAX_REG_TAPES`. The range is
/// the same for every program, so a run can refuse a count before it lowers anything.
pub(super) fn in_range(ask: RegTapes) -> Result<RegTapes, RegTapesError> {
    match ask {
        RegTapes::Count(asked) if !(1..=MAX_REG_TAPES).contains(&asked) => Err(RegTapesError::OutOfRange { asked }),
        RegTapes::Auto | RegTapes::Count(_) => Ok(ask),
    }
}

/// The number of register tapes to build for `prog`, and the one place `Auto` is decided:
/// `Auto` gives a tape per register up to `MAX_REG_TAPES`, and `Count(n)` gives `n`, or a tape per
/// register when the program has fewer. `Auto` may come to weigh `_config`, the config `prog` was lowered
/// under, so a caller passes the real one.
///
/// # Errors
///
/// `OutOfRange` when `Count(n)` asks for none or for more than `MAX_REG_TAPES`.
pub fn resolve_reg_tapes(prog: &Program, _config: OptConfig, ask: RegTapes) -> Result<usize, RegTapesError> {
    let registers = registers(prog).len();
    Ok(match in_range(ask)? {
        RegTapes::Auto => registers.min(MAX_REG_TAPES),
        RegTapes::Count(n) => n.min(registers),
    })
}

/// A program lowered to the symbolic machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lowering {
    pub machine: Machine,
    /// `entries[i]` is `pc{i}`, which the machine enters once each time instruction `i` runs.
    pub entries: Vec<StateId>,
    /// Parallel to `machine.states`: the instruction whose lowering built each state, or `None` for
    /// `halt`, `overflow` and the shared `ret` routine, as `lower_tm_mapped`'s map bills them.
    pub origins: Vec<Option<usize>>,
}

/// Lowers `prog` with `reg_tapes` register tapes, the count `resolve_reg_tapes` gives, or `None` when
/// its machine would have more than `MAX_MACHINE_STATES` states or the lowering finds no tape for a
/// register it reads or writes. A count of at least the number of registers gives each its own tape;
/// below that, the `reg_tapes - 1` registers the code names most often keep theirs and the rest share
/// one, so 0 lowers as 1 does, and a count over `MAX_REG_TAPES` as `MAX_REG_TAPES` does.
///
/// An undefined label and running off the end go to `halt`, as on the char machines. A signed result or a
/// converted `Nat` that no `i64` holds halts in `overflow`; every other fault spins in its instruction's
/// `pc{i}.fault` until the step cap.
#[must_use]
pub fn lower(prog: &Program, reg_tapes: usize) -> Option<Lowering> {
    lower_with(prog, reg_tapes, FrameMode::FullBank)
}

/// `lower` with the `Call` frames `mode` asks for. `FrameMode::LiveLocs` gives the machine `lower` does, with
/// full-bank frames, when the liveness analysis declines the program, when no call saves fewer than every
/// named `Loc`, or when the live-`Loc` machine would pass `MAX_MACHINE_STATES`. `None` is as for `lower`.
#[must_use]
pub fn lower_with(prog: &Program, reg_tapes: usize, mode: FrameMode) -> Option<Lowering> {
    // Each instruction has a state of its own, so a longer program cannot fit.
    if prog.code.len() >= MAX_MACHINE_STATES {
        return None;
    }
    let tape = Layout::of(prog, reg_tapes);
    // Per-site restores can pass the ceiling where one shared restore fits, so live-`Loc` frames never
    // refuse a program full-bank frames admit.
    live_frames(prog, &tape, mode)
        .and_then(|live| lower_on(prog, tape.clone(), Some(live)))
        .or_else(|| lower_on(prog, tape, None))
}

/// `lower_with` for `prog`, lowered under `config`: with the register tapes `ask` resolves to and the `Call`
/// frames `config` picks.
///
/// # Errors
///
/// `resolve_reg_tapes`'s, for a count it refuses.
pub fn lower_for(prog: &Program, config: OptConfig, ask: RegTapes) -> Result<Option<Lowering>, RegTapesError> {
    Ok(lower_with(prog, resolve_reg_tapes(prog, config, ask)?, config.frame_mode()))
}

/// The `Loc`s each `call`'s frame saves, in call order, or `None` for full-bank frames: when `mode` asks for
/// them, when the liveness analysis declines the program, or when no site saves fewer than every named
/// `Loc`, where per-site restores would only repeat the shared one.
fn live_frames(prog: &Program, tape: &Layout, mode: FrameMode) -> Option<Vec<Vec<u32>>> {
    match mode {
        FrameMode::FullBank => None,
        FrameMode::LiveLocs => {
            cleanup::live_locs_at_calls(prog).filter(|sites| sites.iter().any(|locs| locs.len() < tape.locs.len()))
        }
    }
}

/// `lower` on the tapes `tape` lays out, with `live`'s frames, or full-bank ones without it. `None` as well
/// when `live` does not list one frame a call: a call it misses would save nothing.
fn lower_on(prog: &Program, tape: Layout, live: Option<Vec<Vec<u32>>>) -> Option<Lowering> {
    let n = prog.code.len();
    let calls: Vec<usize> =
        prog.code.iter().enumerate().filter(|(_, x)| matches!(x, Instr::Call(_))).map(|(i, _)| i).collect();
    if live.as_ref().is_some_and(|frames| frames.len() != calls.len()) {
        return None;
    }
    let entry_cells = tape.entry_cells(prog);
    let mut b = Build {
        targets: prog.jump_targets(),
        tape,
        entry_cells,
        calls,
        live,
        states: Vec::new(),
        origins: Vec::new(),
        origin: None,
        walks: 0,
        full: false,
        entries: Vec::new(),
        halt: 0,
        overflow: 0,
        ret: 0,
        ret_cell: None,
    };
    for i in 0..n {
        b.origin = Some(i);
        let entry = b.state(format!("pc{i}"));
        b.entries.push(entry);
    }
    b.origin = None;
    b.halt = b.state("halt".to_string());
    if let Some(halt) = b.states.get_mut(b.halt as usize) {
        halt.accept = true;
    }
    b.overflow = if prog.code.iter().any(overflows) { b.state(OVERFLOW_STATE.to_string()) } else { b.halt };
    b.ret = if prog.code.iter().any(|x| matches!(x, Instr::Ret)) { b.ret_routine() } else { b.halt };
    for (i, instr) in prog.code.iter().enumerate() {
        b.origin = Some(i);
        b.walks = 0;
        b.instr(i, instr);
        if b.full {
            return None;
        }
    }
    if b.tape.missed.get() {
        return None;
    }
    let start = b.entries.first().copied().unwrap_or(b.halt);
    let machine = Machine { tapes: b.tape.roles(), states: b.states, start };
    Some(Lowering { machine, entries: b.entries, origins: b.origins })
}

/// Every register `prog` names, and `rr`, which `outcome` reads whether or not it is named, in slot
/// order, each with how many operands name it.
fn registers(prog: &Program) -> Vec<(Reg, usize)> {
    let mut named = BTreeMap::from([(slot(Reg::Rr), (Reg::Rr, 0))]);
    for r in prog.code.iter().flat_map(instr_regs) {
        named.entry(slot(r)).or_insert((r, 0)).1 += 1;
    }
    named.into_values().collect()
}

/// `r`'s place in slot order: `rr`, then each `Loc` ascending, then each `Arg` ascending.
fn slot(r: Reg) -> (u8, u32) {
    match r {
        Reg::Rr => (0, 0),
        Reg::Loc(k) => (1, k),
        Reg::Arg(k) => (2, k),
    }
}

/// The registers instruction `x` reads or writes, in the order its lowering visits them, so the last
/// one on the shared tape is where it leaves that tape's head.
fn visits(x: &Instr) -> Vec<Reg> {
    match x {
        Instr::Li(rd, _) | Instr::LiInt(rd, _) | Instr::Nil(rd) | Instr::Jz(rd, _) => vec![*rd],
        Instr::Mov(rd, rs)
        | Instr::NatToInt(rd, rs)
        | Instr::IntToNat(rd, rs)
        | Instr::IsEmpty(rd, rs)
        | Instr::Head(rd, rs)
        | Instr::Tail(rd, rs)
        | Instr::Box(rd, rs)
        | Instr::BoxGet(rd, rs) => vec![*rs, *rd],
        Instr::BoxSet(rb, rv) => vec![*rb, *rv],
        Instr::Bin(_, rd, ra, rb) => vec![*ra, *rb, *rd],
        Instr::Cons(rd, rh, rt) => vec![*rh, *rt, *rd],
        Instr::Jmp(_) | Instr::Call(_) | Instr::Ret | Instr::Halt | Instr::Fail(_) => vec![],
    }
}

/// The shared head's cell at `pc0`, at every label target and at every return point.
const HOME: usize = 0;

/// Where a register lives.
#[derive(Clone, Copy)]
enum Place {
    /// Cell 0 of this tape, which holds only it.
    Own(usize),
    /// This cell of the shared tape.
    Cell(usize),
}

/// Which tape holds what: a tape for each register that has one, in slot order, then the shared tape
/// when some register has none, then the fixed tapes.
#[derive(Clone)]
struct Layout {
    own: Vec<Reg>,
    /// Cell `k` of the shared tape holds `shared[k]`; empty when every register has a tape of its own.
    shared: Vec<Reg>,
    places: BTreeMap<(u8, u32), Place>,
    /// Set when `reg` finds no place for a register, so that `lower` refuses the machine rather than
    /// build one that reads another register's cell.
    missed: std::cell::Cell<bool>,
    /// Every named `Loc`, ascending, which a full-bank frame saves.
    locs: Vec<u32>,
    shared_tape: usize,
    pairs: usize,
    boxes: usize,
    work: usize,
    stack: usize,
    heap: usize,
    box_tape: usize,
}

impl Layout {
    fn of(prog: &Program, reg_tapes: usize) -> Layout {
        let regs = registers(prog);
        // More would take the machine past `MAX_TAPES`, which `validate` refuses.
        let reg_tapes = reg_tapes.min(MAX_REG_TAPES);
        let own_count = if reg_tapes >= regs.len() { regs.len() } else { reg_tapes.saturating_sub(1) };
        // The busiest registers keep tapes of their own, and a tie goes to the earlier slot.
        let mut ranked: Vec<(Reverse<usize>, usize)> =
            regs.iter().enumerate().map(|(k, &(_, n))| (Reverse(n), k)).collect();
        ranked.sort_unstable();
        let keep: BTreeSet<usize> = ranked.into_iter().take(own_count).map(|(_, k)| k).collect();
        let (mut own, mut shared, mut places) = (Vec::new(), Vec::new(), BTreeMap::new());
        for (k, &(r, _)) in regs.iter().enumerate() {
            let place = if keep.contains(&k) {
                own.push(r);
                Place::Own(own.len() - 1)
            } else {
                shared.push(r);
                Place::Cell(shared.len() - 1)
            };
            places.insert(slot(r), place);
        }
        let shared_tape = own.len();
        let first = shared_tape + usize::from(!shared.is_empty());
        let locs = regs.iter().filter_map(|&(r, _)| if let Reg::Loc(k) = r { Some(k) } else { None }).collect();
        Layout {
            own,
            shared,
            places,
            missed: std::cell::Cell::new(false),
            locs,
            shared_tape,
            pairs: first,
            boxes: first + 1,
            work: first + 2,
            stack: first + 3,
            heap: first + 4,
            box_tape: first + 5,
        }
    }

    fn roles(&self) -> Vec<TapeRole> {
        let shared = (!self.shared.is_empty()).then(|| TapeRole::Shared(self.shared.clone()));
        let fixed = [TapeRole::Pairs, TapeRole::Boxes, TapeRole::Work, TapeRole::Stack, TapeRole::Heap, TapeRole::Box];
        self.own.iter().map(|&r| TapeRole::Reg(r)).chain(shared).chain(fixed).collect()
    }

    /// Where `r` lives. A register `of` did not place sets `missed`, and tape 0 stands in for it only
    /// until `lower` refuses the machine.
    fn reg(&self, r: Reg) -> Place {
        self.places.get(&slot(r)).copied().unwrap_or_else(|| {
            self.missed.set(true);
            Place::Own(0)
        })
    }

    /// `r`'s cell, when it is on the shared tape.
    fn cell(&self, r: Reg) -> Option<usize> {
        match self.reg(r) {
            Place::Cell(c) => Some(c),
            Place::Own(_) => None,
        }
    }

    /// The shared head's cell as each instruction begins: home at `pc0`, at a label target and after a
    /// `call`, which its `ret` comes back to, and elsewhere where the instruction before left it.
    fn entry_cells(&self, prog: &Program) -> Vec<usize> {
        let targets: BTreeSet<usize> = prog.labels.iter().map(|(_, k)| *k).collect();
        let mut cells = Vec::with_capacity(prog.code.len());
        let mut cell = HOME;
        for (i, x) in prog.code.iter().enumerate() {
            if targets.contains(&i) {
                cell = HOME;
            }
            cells.push(cell);
            // The `ret` routine comes back to the instruction after a `call` with the head home.
            cell = if matches!(x, Instr::Call(_)) {
                HOME
            } else {
                visits(x).iter().rev().find_map(|&r| self.cell(r)).unwrap_or(cell)
            };
        }
        cells
    }
}

/// A rule without its next state, built a part at a time.
#[derive(Default)]
struct Step {
    tests: Vec<(usize, Pat)>,
    guard: Option<Expr>,
    writes: Vec<(usize, Write)>,
    moves: Vec<(usize, Move)>,
}

impl Step {
    fn test(mut self, tape: usize, pat: Pat) -> Step {
        self.tests.push((tape, pat));
        self
    }

    fn when(mut self, guard: Expr) -> Step {
        self.guard = Some(guard);
        self
    }

    fn put(mut self, tape: usize, value: Expr) -> Step {
        self.writes.push((tape, Write::Value(value)));
        self
    }

    fn erase(mut self, tape: usize) -> Step {
        self.writes.push((tape, Write::Blank));
        self
    }

    fn go(mut self, tape: usize, m: Move) -> Step {
        self.moves.push((tape, m));
        self
    }
}

fn step() -> Step {
    Step::default()
}

fn at(tape: usize) -> Expr {
    Expr::At(tape)
}

fn lit(n: u64) -> Expr {
    Expr::Lit(n)
}

/// `i` in the one spelling a machine has for it, which is signed only below 0.
fn int_lit(i: i64) -> Expr {
    u64::try_from(i).map_or(Expr::IntLit(i), lit)
}

fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
    Expr::Bin(one_spelling(op), Box::new(a), Box::new(b))
}

fn zero(e: Expr) -> Expr {
    bin(BinOp::Eq, e, lit(0))
}

fn is_zero(tape: usize) -> Expr {
    zero(at(tape))
}

fn plus_one(tape: usize) -> Expr {
    bin(BinOp::Add, at(tape), lit(1))
}

fn minus_one(tape: usize) -> Expr {
    bin(BinOp::Sub, at(tape), lit(1))
}

/// Whether `op` faults on a zero right operand, which its instruction tests before it divides.
fn divides(op: BinOp) -> bool {
    match op {
        BinOp::Div | BinOp::Mod | BinOp::IDiv | BinOp::IMod => true,
        BinOp::Add
        | BinOp::Sub
        | BinOp::Mul
        | BinOp::Eq
        | BinOp::Ne
        | BinOp::Lt
        | BinOp::Le
        | BinOp::Gt
        | BinOp::Ge
        | BinOp::IAdd
        | BinOp::ISub
        | BinOp::IMul
        | BinOp::IEq
        | BinOp::INe
        | BinOp::ILt
        | BinOp::ILe
        | BinOp::IGt
        | BinOp::IGe => false,
    }
}

/// Whether `x` can halt in `overflow`: signed arithmetic, and a `Nat` turned into an `Int`.
fn overflows(x: &Instr) -> bool {
    match x {
        Instr::NatToInt(..) => true,
        Instr::Bin(op, ..) => is_signed_arith(*op),
        Instr::Li(..)
        | Instr::LiInt(..)
        | Instr::IntToNat(..)
        | Instr::Mov(..)
        | Instr::Jz(..)
        | Instr::Jmp(_)
        | Instr::Call(_)
        | Instr::Ret
        | Instr::Halt
        | Instr::Fail(_)
        | Instr::Nil(_)
        | Instr::Cons(..)
        | Instr::Head(..)
        | Instr::Tail(..)
        | Instr::IsEmpty(..)
        | Instr::Box(..)
        | Instr::BoxGet(..)
        | Instr::BoxSet(..) => false,
    }
}

/// Where an instruction begins and where it goes when it is done, with the shared head's cell at each:
/// `exit` is `None` past the end, where `halt` does not care.
#[derive(Clone, Copy)]
struct Site {
    i: usize,
    pc: StateId,
    cell: usize,
    next: StateId,
    exit: Option<usize>,
}

/// One step of a straight run of steps, with the shared cell it reads or writes, if any, and the rules
/// that leave the run: those tried before it, such as a fault, and where the machine goes when the step's
/// value does not evaluate.
struct Link {
    /// What the state it fires from is named after, when that is not the run's first state.
    name: String,
    at: Option<usize>,
    exits: Vec<(Step, StateId)>,
    step: Step,
    otherwise: Option<StateId>,
}

fn link(name: String, at: Option<usize>, step: Step) -> Link {
    Link { name, at, exits: Vec::new(), step, otherwise: None }
}

/// The shared head's move from `from` toward `to`, or `None` when it is there.
fn toward(from: usize, to: usize) -> Option<Move> {
    match from.cmp(&to) {
        std::cmp::Ordering::Less => Some(Move::R),
        std::cmp::Ordering::Greater => Some(Move::L),
        std::cmp::Ordering::Equal => None,
    }
}

/// The cell one move `m` takes the head to from `from`.
fn moved(from: usize, m: Option<Move>) -> usize {
    match m {
        Some(Move::R) => from + 1,
        Some(Move::L) => from.saturating_sub(1),
        Some(Move::S) | None => from,
    }
}

/// The machine as it is built.
struct Build {
    /// `Program::jump_targets`' answer for the program being lowered.
    targets: Vec<Option<usize>>,
    tape: Layout,
    /// The shared head's cell as each instruction begins.
    entry_cells: Vec<usize>,
    /// The pc of every `call`, ascending; a call's ordinal is its place here.
    calls: Vec<usize>,
    /// The `Loc`s each call's frame saves, by ordinal, each ascending, or `None` for full-bank frames.
    live: Option<Vec<Vec<u32>>>,
    states: Vec<State>,
    origins: Vec<Option<usize>>,
    /// What the states made now are billed to.
    origin: Option<usize>,
    /// How many walk states the instruction or routine being built has made, which numbers the next.
    walks: usize,
    /// A state past `MAX_MACHINE_STATES` was asked for, so the machine is refused.
    full: bool,
    entries: Vec<StateId>,
    halt: StateId,
    /// The state a signed overflow halts in, or `halt` when no instruction can overflow.
    overflow: StateId,
    ret: StateId,
    /// The shared head's cell as the `ret` routine begins, or `None` when it does not matter.
    ret_cell: Option<usize>,
}

impl Build {
    fn state(&mut self, name: String) -> StateId {
        match StateId::try_from(self.states.len()) {
            Ok(id) if self.states.len() < MAX_MACHINE_STATES => {
                self.states.push(State { name, accept: false, rules: Vec::new() });
                self.origins.push(self.origin);
                id
            }
            _ => {
                self.full = true;
                0
            }
        }
    }

    fn rule(&mut self, from: StateId, step: Step, next: StateId) {
        if self.full {
            return;
        }
        if let Some(state) = self.states.get_mut(from as usize) {
            let Step { tests, guard, writes, moves } = step;
            state.rules.push(Rule { tests, guard, writes, moves, next });
        }
    }

    /// The name of a state of instruction `origin`'s, or of the `ret` routine's.
    fn named(&self, what: &str) -> String {
        match self.origin {
            Some(i) => format!("pc{i}.{what}"),
            None => format!("ret.{what}"),
        }
    }

    /// A state whose one rule moves the shared head a cell, numbered within its instruction.
    fn walk_state(&mut self) -> StateId {
        let name = self.named(&format!("shared{}", self.walks));
        self.walks += 1;
        self.state(name)
    }

    /// `s` with the shared head's move `m`, when there is one.
    fn slide(&self, s: Step, m: Option<Move>) -> Step {
        match m {
            Some(m) => s.go(self.tape.shared_tape, m),
            None => s,
        }
    }

    /// The move to put on a rule that fires with the shared head on `from`, and the state it goes to, so
    /// that the head is on `to` as it enters `exit`. The rule makes the first move and a walk state each
    /// of the rest. `to` is `None` where the head's cell does not matter.
    fn leave(&mut self, from: usize, to: Option<usize>, exit: StateId) -> (Option<Move>, StateId) {
        let Some(m) = to.and_then(|to| toward(from, to)) else { return (None, exit) };
        let mut next = exit;
        for _ in 1..to.map_or(0, |to| from.abs_diff(to)) {
            if self.full {
                break;
            }
            let walk = self.walk_state();
            self.rule(walk, self.slide(step(), Some(m)), next);
            next = walk;
        }
        (Some(m), next)
    }

    /// The state, named `what`, in which the shared head has walked from `from` to `to` after `s`, or
    /// `s` itself when it is there.
    fn seek(&mut self, s: StateId, from: usize, to: usize, what: &str) -> StateId {
        if from == to {
            return s;
        }
        let name = self.named(what);
        let at = self.state(name);
        let (m, next) = self.leave(from, Some(to), at);
        self.rule(s, self.slide(step(), m), next);
        at
    }

    /// `seek` to `r`'s cell when `r` is on the shared tape: the state to fire from and the head's cell there.
    fn reach(&mut self, s: StateId, from: usize, r: Reg, what: &str) -> (StateId, usize) {
        match self.tape.cell(r) {
            Some(c) => (self.seek(s, from, c, what), c),
            None => (s, from),
        }
    }

    /// `r`'s value in a step that fires with the shared head on `r`'s cell, if it is on the shared tape.
    fn val(&self, r: Reg) -> Expr {
        match self.tape.reg(r) {
            Place::Own(t) => at(t),
            Place::Cell(_) => at(self.tape.shared_tape),
        }
    }

    /// The tape a write to `r` goes to, in a step as `val`'s.
    fn dst(&self, r: Reg) -> usize {
        match self.tape.reg(r) {
            Place::Own(t) => t,
            Place::Cell(_) => self.tape.shared_tape,
        }
    }

    /// Lays `links` out from `s`, where the shared head is on `from`, so each fires with the head on its
    /// cell, and the last goes to `exit` with the head on `to`. A link that needs no cell moves the head
    /// a cell toward the next one needed, so a walk overlaps the steps before it.
    fn links(&mut self, s: StateId, from: usize, links: Vec<Link>, exit: StateId, to: Option<usize>) {
        let needs: Vec<Option<usize>> = links.iter().map(|l| l.at).collect();
        let names: Vec<String> = links.iter().map(|l| l.name.clone()).collect();
        let (mut state, mut cell) = (s, from);
        for (j, l) in links.into_iter().enumerate() {
            if self.full {
                return;
            }
            if let Some(c) = l.at {
                // Only the first link can seek: each later one is entered on its cell.
                state = self.seek(state, cell, c, &l.name);
                cell = c;
            }
            for (side, out) in l.exits {
                self.rule(state, side, out);
            }
            let Some(&need) = needs.get(j + 1) else {
                let (m, next) = self.leave(cell, to, exit);
                self.rule(state, self.slide(l.step, m), next);
                self.rule_otherwise(state, l.otherwise);
                return;
            };
            let name = self.named(names.get(j + 1).map_or("", String::as_str));
            let fires = self.state(name);
            let (m, next) = if let Some(c) = need {
                self.leave(cell, Some(c), fires)
            } else {
                let goal = needs.iter().skip(j + 1).find_map(|&a| a).or(to);
                (goal.and_then(|g| toward(cell, g)), fires)
            };
            self.rule(state, self.slide(l.step, m), next);
            self.rule_otherwise(state, l.otherwise);
            cell = need.unwrap_or_else(|| moved(cell, m));
            state = fires;
        }
    }

    /// The rule to `out`, when there is one, that `s` tries after every other.
    fn rule_otherwise(&mut self, s: StateId, out: Option<StateId>) {
        if let Some(out) = out {
            self.rule(s, step(), out);
        }
    }

    /// Instruction `k`'s entry, or `halt` past the end.
    fn succ(&self, k: usize) -> StateId {
        self.entries.get(k).copied().unwrap_or(self.halt)
    }

    /// Where instruction `i`'s jump goes, and the shared head's cell there: home at a label target, and
    /// `None` at `halt`.
    fn target(&self, i: usize) -> (StateId, Option<usize>) {
        match self.targets.get(i).copied().flatten() {
            Some(k) if k < self.entries.len() => (self.succ(k), Some(HOME)),
            Some(_) | None => (self.halt, None),
        }
    }

    /// Instruction `i`'s fault state, whose one rule loops, so a fault runs on to the step cap as it
    /// does on the char machines.
    fn fault(&mut self, i: usize) -> StateId {
        let fault = self.state(format!("pc{i}.fault"));
        self.rule(fault, step(), fault);
        fault
    }

    /// The routine every `ret` enters, with STACK's head on the top cell. An empty STACK halts, as
    /// rxm's `ret` does; otherwise it pops the frame's `Loc`s, the last first, walking the shared head
    /// down to each one there, and dispatches on the call's ordinal, with the shared head home. A full-bank
    /// frame has the ordinal below its `Loc`s and a live-`Loc` frame above them, where it says which to
    /// pop. The first pop, or the dispatch, is a rule of the state that tests for empty, so the test costs
    /// no step of its own, and the routine begins with the shared head on the highest cell a pop writes.
    fn ret_routine(&mut self) -> StateId {
        let stack = self.tape.stack;
        self.walks = 0;
        let ret = self.state("ret".to_string());
        let empty = step().test(stack, Pat::Blank);
        // With no call, STACK is always empty when a `ret` runs.
        if self.calls.is_empty() {
            self.rule(ret, empty, self.halt);
            return ret;
        }
        if let Some(live) = self.live.clone() {
            self.rule(ret, empty, self.halt);
            self.live_restores(ret, &live);
            return ret;
        }
        let mut pops: Vec<Link> = Vec::new();
        for &k in self.tape.locs.iter().rev() {
            pops.push(link(format!("pop.r{k}"), self.tape.cell(Reg::Loc(k)), self.pop(k).go(stack, Move::L)));
        }
        let start = pops.iter().find_map(|l| l.at).unwrap_or(HOME);
        self.ret_cell = Some(start);
        let dispatch = if let Some(first) = pops.first_mut() {
            first.exits.push((empty, self.halt));
            let dispatch = self.state("ret.dispatch".to_string());
            self.links(ret, start, pops, dispatch, Some(HOME));
            dispatch
        } else {
            self.rule(ret, empty, self.halt);
            ret
        };
        for (ordinal, site) in self.calls.clone().into_iter().enumerate() {
            let back = self.succ(site + 1);
            self.rule(dispatch, step().when(bin(BinOp::Eq, at(stack), lit(ordinal as u64))).erase(stack), back);
        }
        ret
    }

    /// The step that takes `r{k}` off the top of STACK, with the shared head on its cell, if it has one.
    fn pop(&self, k: u32) -> Step {
        let stack = self.tape.stack;
        step().test(stack, Pat::Number).put(self.dst(Reg::Loc(k)), at(stack)).erase(stack)
    }

    /// The rules of `ret` that dispatch on a live-`Loc` frame's ordinal, each going on to the pops of what
    /// `live` says that call saved and then to the instruction after it. The last step leaves STACK's
    /// head on the cell it erased, the blank after the frame below.
    fn live_restores(&mut self, ret: StateId, live: &[Vec<u32>]) {
        let stack = self.tape.stack;
        let start = live.iter().flatten().filter_map(|&k| self.tape.cell(Reg::Loc(k))).max().unwrap_or(HOME);
        self.ret_cell = Some(start);
        for (ordinal, (site, saved)) in self.calls.clone().into_iter().zip(live).enumerate() {
            if self.full {
                return;
            }
            let tag = step().when(bin(BinOp::Eq, at(stack), lit(ordinal as u64))).erase(stack);
            let mut links = vec![link(String::new(), None, tag)];
            for &k in saved.iter().rev() {
                links.push(link(format!("pop{ordinal}.r{k}"), self.tape.cell(Reg::Loc(k)), self.pop(k)));
            }
            let below = links.len() - 1;
            for l in links.iter_mut().take(below) {
                l.step.moves.push((stack, Move::L));
            }
            self.links(ret, start, links, self.succ(site + 1), Some(HOME));
        }
    }

    fn instr(&mut self, i: usize, instr: &Instr) {
        let Some(&pc) = self.entries.get(i) else { return };
        let cell = self.entry_cells.get(i).copied().unwrap_or(HOME);
        let site = Site { i, pc, cell, next: self.succ(i + 1), exit: self.entry_cells.get(i + 1).copied() };
        match instr {
            Instr::Li(rd, v) => self.compute(site, *rd, [], |[]| lit(*v), None, None),
            Instr::LiInt(rd, v) => self.compute(site, *rd, [], |[]| int_lit(*v), None, None),
            Instr::Nil(rd) => self.compute(site, *rd, [], |[]| lit(0), None, None),
            Instr::Mov(rd, rs) => self.compute(site, *rd, [*rs], |[e]| e, None, None),
            Instr::NatToInt(rd, rs) => {
                let over = Some(self.overflow);
                self.compute(site, *rd, [*rs], |[e]| Expr::NatToInt(Box::new(e)), None, over);
            }
            Instr::IntToNat(rd, rs) => {
                let negative = Some(self.fault(i));
                self.compute(site, *rd, [*rs], |[e]| Expr::IntToNat(Box::new(e)), None, negative);
            }
            Instr::Bin(op, rd, ra, rb) => {
                let op = *op;
                let divisor: Option<fn(&[Expr; 2]) -> &Expr> = if divides(op) { Some(|[_, b]| b) } else { None };
                let over = is_signed_arith(op).then_some(self.overflow);
                self.compute(site, *rd, [*ra, *rb], |[a, b]| bin(op, a, b), divisor, over);
            }
            Instr::IsEmpty(rd, rl) => self.compute(site, *rd, [*rl], |[e]| zero(e), None, None),
            Instr::Jz(r, _) => {
                let (s, here) = self.reach(pc, cell, *r, "test");
                let (taken, home) = self.target(i);
                let (m, to) = self.leave(here, home, taken);
                self.rule(s, self.slide(step().when(zero(self.val(*r))), m), to);
                let (m, to) = self.leave(here, site.exit, site.next);
                self.rule(s, self.slide(step(), m), to);
            }
            Instr::Jmp(_) => {
                let (to, home) = self.target(i);
                let (m, to) = self.leave(cell, home, to);
                self.rule(pc, self.slide(step(), m), to);
            }
            Instr::Call(_) => self.call(site),
            Instr::Ret => {
                let (m, to) = self.leave(cell, self.ret_cell, self.ret);
                self.rule(pc, self.slide(step().go(self.tape.stack, Move::L), m), to);
            }
            Instr::Halt => self.rule(pc, step(), self.halt),
            Instr::Fail(_) => {
                let fault = self.fault(i);
                self.rule(pc, step(), fault);
            }
            Instr::Cons(rd, rh, rt) => self.cons(site, *rd, *rh, *rt),
            Instr::Head(rd, rl) => self.read_pair(site, *rd, *rl, false),
            Instr::Tail(rd, rl) => self.read_pair(site, *rd, *rl, true),
            Instr::Box(rd, rv) => self.new_box(site, *rd, *rv),
            Instr::BoxGet(rd, rb) => self.box_get(site, *rd, *rb),
            Instr::BoxSet(rb, rv) => self.box_set(site, *rb, *rv),
        }
    }

    /// `rd := value(sources)`: one step when the shared sources are on one cell and `rd` has a tape of
    /// its own or is on that cell. With shared sources on two cells the first goes through WORK, and a
    /// shared `rd` on another cell is written from WORK after a walk to it. When `divisor` picks a source,
    /// the step that computes faults on its 0 first; when the value does not evaluate, that step goes to
    /// `otherwise`. WORK holds the first of two shared cells while the head walks to the second and
    /// has no room for a third, so there are at most two sources.
    fn compute<const N: usize>(
        &mut self,
        site: Site,
        rd: Reg,
        sources: [Reg; N],
        value: impl FnOnce([Expr; N]) -> Expr,
        divisor: Option<fn(&[Expr; N]) -> &Expr>,
        otherwise: Option<StateId>,
    ) {
        const { assert!(N <= 2, "`compute` reads at most two sources") };
        let (work, shared) = (self.tape.work, self.tape.shared_tape);
        let mut cells: Vec<usize> = Vec::new();
        for c in sources.iter().filter_map(|&r| self.tape.cell(r)) {
            if !cells.contains(&c) {
                cells.push(c);
            }
        }
        let last = cells.last().copied();
        let mut links = Vec::new();
        if let &[first, _] = cells.as_slice() {
            links.push(link("lhs".to_string(), Some(first), step().put(work, at(shared))));
        }
        let exprs = sources.map(|r| match self.tape.reg(r) {
            Place::Own(t) => at(t),
            Place::Cell(c) if Some(c) == last => at(shared),
            Place::Cell(_) => at(work),
        });
        let faults_on = divisor.map(|pick| pick(&exprs).clone());
        let v = value(exprs);
        let (at_cell, op, then) = match self.tape.reg(rd) {
            Place::Own(t) => (last, step().put(t, v), None),
            Place::Cell(c) if last.is_none_or(|l| l == c) => (Some(c), step().put(shared, v), None),
            Place::Cell(c) => (last, step().put(work, v), Some(c)),
        };
        let mut op = link("op".to_string(), at_cell, op);
        if let Some(e) = faults_on {
            let fault = self.fault(site.i);
            op.exits.push((step().when(zero(e)), fault));
        }
        op.otherwise = otherwise;
        links.push(op);
        if let Some(c) = then {
            links.push(link("dst".to_string(), Some(c), step().put(shared, at(work))));
        }
        self.links(site.pc, site.cell, links, site.next, site.exit);
    }

    /// Pushes the frame, a cell a step, and jumps: the call's ordinal and then every `Loc`, or the `Loc`s
    /// live after the call and then its ordinal. The `Loc`s go in slot order, and the shared head walks up
    /// to each one there.
    fn call(&mut self, site: Site) {
        let stack = self.tape.stack;
        let (target, home) = self.target(site.i);
        let ordinal = self.calls.partition_point(|&c| c < site.i);
        let live = self.live.as_ref().map(|sites| sites.get(ordinal).cloned().unwrap_or_default());
        let tag_on_top = live.is_some();
        let mut pushes: Vec<Link> = Vec::new();
        for k in live.unwrap_or_else(|| self.tape.locs.clone()) {
            let r = Reg::Loc(k);
            let push = step().put(stack, self.val(r)).go(stack, Move::R);
            pushes.push(link(format!("push.r{k}"), self.tape.cell(r), push));
        }
        let tag = link("push".to_string(), None, step().put(stack, lit(ordinal as u64)).go(stack, Move::R));
        pushes.insert(if tag_on_top { pushes.len() } else { 0 }, tag);
        self.links(site.pc, site.cell, pushes, target, home);
    }

    /// Writes the pair on the blank after the top pair, head then tail, and gives `rd` and `pairs` the new
    /// count, which is the pair's pointer. A shared `rd` on another cell than a shared tail is written
    /// from `pairs` after a walk to it.
    fn cons(&mut self, site: Site, rd: Reg, rh: Reg, rt: Reg) {
        let (heap, pairs) = (self.tape.heap, self.tape.pairs);
        let first = step().put(heap, self.val(rh)).go(heap, Move::R);
        let mut links = vec![link("head".to_string(), self.tape.cell(rh), first)];
        let second = self.tape.cell(rt).or(self.tape.cell(rd));
        let mut last = step().put(heap, self.val(rt)).put(pairs, plus_one(pairs)).go(heap, Move::R);
        let apart = self.tape.cell(rd).filter(|&c| second != Some(c));
        if apart.is_none() {
            last = last.put(self.dst(rd), plus_one(pairs));
        }
        links.push(link("tail".to_string(), second, last));
        if let Some(c) = apart {
            links.push(link("dst".to_string(), Some(c), step().put(self.tape.shared_tape, at(pairs))));
        }
        self.links(site.pc, site.cell, links, site.next, site.exit);
    }

    /// The last rule of an instruction that writes `rd` in `s`: a shared `rd` has the head on its cell,
    /// which then walks to the instruction's exit.
    fn finish(&mut self, s: StateId, site: Site, rd: Option<Reg>, last: Step) {
        let (m, next) = match rd.and_then(|r| self.tape.cell(r)) {
            Some(c) => self.leave(c, site.exit, site.next),
            None => (None, site.next),
        };
        self.rule(s, self.slide(last, m), next);
    }

    /// `head` or `tail` of pointer `p`: walks left over `pairs - p + 1` pairs, counting them down in WORK,
    /// to pair `p`'s head cell, copies the half asked for into WORK, and walks right to the first blank,
    /// where it writes `rd`. Pointer 0 and one past the count fault. The shared head walks on to `rd`'s
    /// cell, or to the exit, before HEAP's walk.
    fn read_pair(&mut self, site: Site, rd: Reg, rl: Reg, tail: bool) {
        let (heap, pairs, work) = (self.tape.heap, self.tape.pairs, self.tape.work);
        let i = site.i;
        let fault = self.fault(i);
        let (s, here) = self.reach(site.pc, site.cell, rl, "ptr");
        let ptr = self.val(rl);
        self.rule(s, step().when(zero(ptr.clone())), fault);
        self.rule(s, step().when(bin(BinOp::Gt, ptr.clone(), at(pairs))), fault);
        let seek = self.state(format!("pc{i}.seek"));
        let cross = self.state(format!("pc{i}.cross"));
        let read = self.state(format!("pc{i}.read"));
        let back = self.state(format!("pc{i}.back"));
        let crossed = bin(BinOp::Add, bin(BinOp::Sub, at(pairs), ptr), lit(1));
        let (m, next) = self.leave(here, self.tape.cell(rd).or(site.exit), seek);
        self.rule(s, self.slide(step().put(work, crossed), m), next);
        let arrive = if tail {
            let to_tail = self.state(format!("pc{i}.tail"));
            self.rule(to_tail, step().go(heap, Move::R), read);
            to_tail
        } else {
            read
        };
        self.rule(seek, step().when(is_zero(work)), arrive);
        self.rule(seek, step().put(work, minus_one(work)).go(heap, Move::L), cross);
        self.rule(cross, step().go(heap, Move::L), seek);
        self.rule(read, step().put(work, at(heap)).go(heap, Move::R), back);
        self.rule(back, step().test(heap, Pat::Number).go(heap, Move::R), back);
        self.finish(back, site, Some(rd), step().test(heap, Pat::Blank).put(self.dst(rd), at(work)));
    }

    /// Walks right from the mark to the first blank, writes `rv` there, walks back to the mark, and gives
    /// `rd` and `boxes` the new count, which is the box's handle. The shared head is on `rv`'s cell
    /// before the walk, which can find the blank at once.
    fn new_box(&mut self, site: Site, rd: Reg, rv: Reg) {
        let (cells, boxes) = (self.tape.box_tape, self.tape.boxes);
        let i = site.i;
        // The walk has a state of its own, so `pc{i}` is entered once a run of the instruction.
        let walk = self.state(format!("pc{i}.walk"));
        let home = self.state(format!("pc{i}.home"));
        let then = self.tape.cell(rd).or(site.exit);
        let first = self.tape.cell(rv).or(then);
        let (m, next) = self.leave(site.cell, first, walk);
        self.rule(site.pc, self.slide(step().go(cells, Move::R), m), next);
        self.rule(walk, step().test(cells, Pat::Number).go(cells, Move::R), walk);
        let (m, next) = match self.tape.cell(rv) {
            Some(c) => self.leave(c, then, home),
            None => (None, home),
        };
        let put = step().test(cells, Pat::Blank).put(cells, self.val(rv)).go(cells, Move::L);
        self.rule(walk, self.slide(put, m), next);
        self.rule(home, step().test(cells, Pat::Number).go(cells, Move::L), home);
        let done = step().test(cells, Pat::Mark).put(boxes, plus_one(boxes)).put(self.dst(rd), plus_one(boxes));
        self.finish(home, site, Some(rd), done);
    }

    /// The faults `box_get` and `box_set` share, tested in `s`: handle 0, and one past the count.
    fn box_faults(&mut self, s: StateId, i: usize, handle: &Expr) {
        let fault = self.fault(i);
        self.rule(s, step().when(zero(handle.clone())), fault);
        self.rule(s, step().when(bin(BinOp::Gt, handle.clone(), at(self.tape.boxes))), fault);
    }

    /// Walks right `k` cells to box `k`, counting down in WORK, copies it into WORK, and walks back to the
    /// mark, where it writes `rd`. The step that sets the count also makes the first move.
    fn box_get(&mut self, site: Site, rd: Reg, rb: Reg) {
        let (cells, work) = (self.tape.box_tape, self.tape.work);
        let i = site.i;
        let (s, here) = self.reach(site.pc, site.cell, rb, "handle");
        let handle = self.val(rb);
        self.box_faults(s, i, &handle);
        let seek = self.state(format!("pc{i}.seek"));
        let read = self.state(format!("pc{i}.read"));
        let home = self.state(format!("pc{i}.home"));
        let (m, next) = self.leave(here, self.tape.cell(rd).or(site.exit), seek);
        let count = step().put(work, bin(BinOp::Sub, handle, lit(1))).go(cells, Move::R);
        self.rule(s, self.slide(count, m), next);
        self.rule(seek, step().when(is_zero(work)), read);
        self.rule(seek, step().put(work, minus_one(work)).go(cells, Move::R), seek);
        self.rule(read, step().put(work, at(cells)).go(cells, Move::L), home);
        self.rule(home, step().test(cells, Pat::Number).go(cells, Move::L), home);
        self.finish(home, site, Some(rd), step().test(cells, Pat::Mark).put(self.dst(rd), at(work)));
    }

    /// Walks right `k` cells to box `k`, counting down in WORK, writes `rv` there, and walks back to the
    /// mark.
    fn box_set(&mut self, site: Site, rb: Reg, rv: Reg) {
        let (cells, work) = (self.tape.box_tape, self.tape.work);
        let i = site.i;
        let (s, here) = self.reach(site.pc, site.cell, rb, "handle");
        let handle = self.val(rb);
        self.box_faults(s, i, &handle);
        let seek = self.state(format!("pc{i}.seek"));
        let write = self.state(format!("pc{i}.write"));
        let home = self.state(format!("pc{i}.home"));
        let (m, next) = self.leave(here, self.tape.cell(rv).or(site.exit), seek);
        self.rule(s, self.slide(step().put(work, handle), m), next);
        self.rule(seek, step().when(is_zero(work)), write);
        self.rule(seek, step().put(work, minus_one(work)).go(cells, Move::R), seek);
        let (m, next) = match self.tape.cell(rv) {
            Some(c) => self.leave(c, site.exit, home),
            None => (None, home),
        };
        self.rule(write, self.slide(step().put(cells, self.val(rv)).go(cells, Move::L), m), next);
        self.rule(home, step().test(cells, Pat::Number).go(cells, Move::L), home);
        self.finish(home, site, None, step().test(cells, Pat::Mark));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A register the layout placed nowhere refuses the machine, on a tape of its own and on the shared
    /// tape, where a stand-in place would read another register's cell.
    #[test]
    fn a_register_with_no_place_refuses_the_machine() {
        let code = vec![Instr::Li(Reg::Loc(0), 1), Instr::Mov(Reg::Rr, Reg::Loc(0)), Instr::Halt];
        let prog = Program { code, labels: Vec::new() };
        for reg_tapes in [1, 2] {
            assert!(lower_on(&prog, Layout::of(&prog, reg_tapes), None).is_some(), "at {reg_tapes}");
            let mut tape = Layout::of(&prog, reg_tapes);
            tape.places.remove(&slot(Reg::Loc(0)));
            assert_eq!(lower_on(&prog, tape, None), None, "at {reg_tapes}");
        }
    }

    /// Live frames that do not list one frame a call refuse the machine: a call without a frame would save
    /// nothing, and a frame without a call would belong to another call.
    #[test]
    fn live_frames_that_miss_a_call_refuse_the_machine() {
        let call = || Instr::Call("f".to_string());
        let code = vec![call(), call(), Instr::Halt, Instr::Ret];
        let prog = Program { code, labels: vec![("f".to_string(), 3)] };
        let lowered = |frames: usize| lower_on(&prog, Layout::of(&prog, 1), Some(vec![Vec::new(); frames]));
        assert!(lowered(2).is_some());
        for frames in [0, 1, 3] {
            assert_eq!(lowered(frames), None, "{frames} frames for two calls");
        }
    }
}
