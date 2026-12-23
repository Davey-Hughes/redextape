//! The symbolic machine lowered from rxm: a run ends as `run_rxm` ends, a fault spins in its
//! instruction's `pc{i}.fault` until the step cap, and `pc{i}` is entered once each time instruction
//! `i` runs, with a tape per register and with fewer register tapes than registers. See
//! `docs/superpowers/specs/2026-12-18-symbolic-tm-design.md`.

// Test target: a fixture that fails to build is the failure this file reports, so it panics on purpose.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use redextape_core::core::{BinOp, Core};
use redextape_core::language::Language;
use redextape_core::tm::symbolic::{
    Cell, Lowering, MAX_REG_TAPES, RegTapes, RegTapesError, SymbolicRun, TapeRole, lower, lower_for, lower_with,
    resolve_reg_tapes, run_symbolic, run_symbolic_program, run_symbolic_program_with, simulate,
};
use redextape_core::tm::{
    DEFAULT_CAPS as RXM_CAPS, FrameMode, Instr, MAX_TAPES, OptConfig, OptLevel, OptPass, Program, Reg, RxmForm, RxmRun,
    TmCaps, TmStatus, decode_rxm_reason, lower_program_as, run_rxm,
};
use redextape_core::trace::{RxmCursor, RxmStatus, WordTag};
use redextape_core::value::Value;

use Instr::{
    Bin, BoxGet, BoxSet, Call, Cons, Fail, Halt, Head, IntToNat, IsEmpty, Jmp, Jz, Li, LiInt, Mov, NatToInt, Nil, Ret,
    Tail,
};
use Reg::{Arg, Loc, Rr};

const CAPS: TmCaps = TmCaps { steps: 1_000_000, cells: 1_000_000 };
const FAULT_CAPS: TmCaps = TmCaps { steps: 10_000, cells: 10_000 };
const FORMS: [RxmForm; 2] = [RxmForm::AsBuilt, RxmForm::Optimized];
const FRAMES: [FrameMode; 2] = [FrameMode::FullBank, FrameMode::LiveLocs];

/// The plan's verified source fixtures, each measured there in both forms.
const SOURCES: [&str; 6] = [
    "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(10)",
    "fn fib(n) { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } } fib(10)",
    "let mut n = 50; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc",
    "fn add1(x) { x + 1 } [3, 1, 2, 5, 4].map(add1)",
    "fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } } fact(5)",
    "1000 + 2000",
];
const MAP_ADD1: &str = SOURCES[3];
const SUM_3: &str = "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(3)";

/// Every unsigned `BinOp`, which `instruction_programs` runs one of each.
const OPS: [BinOp; 11] = [
    BinOp::Add,
    BinOp::Sub,
    BinOp::Mul,
    BinOp::Eq,
    BinOp::Ne,
    BinOp::Lt,
    BinOp::Le,
    BinOp::Gt,
    BinOp::Ge,
    BinOp::Div,
    BinOp::Mod,
];

/// Every signed `BinOp`, which `instruction_programs` runs one of each.
const SIGNED_OPS: [BinOp; 11] = [
    BinOp::IAdd,
    BinOp::ISub,
    BinOp::IMul,
    BinOp::IDiv,
    BinOp::IMod,
    BinOp::IEq,
    BinOp::INe,
    BinOp::ILt,
    BinOp::ILe,
    BinOp::IGt,
    BinOp::IGe,
];

/// Each `Instr` variant's name. A new variant breaks this match, and `VARIANTS` beside it is where
/// it joins the programs below.
fn variant(i: &Instr) -> &'static str {
    match i {
        Li(..) => "li",
        LiInt(..) => "ili",
        NatToInt(..) => "n2i",
        IntToNat(..) => "i2n",
        Mov(..) => "mov",
        Bin(..) => "bin",
        Jz(..) => "jz",
        Jmp(_) => "jmp",
        Call(_) => "call",
        Ret => "ret",
        Halt => "halt",
        Nil(_) => "nil",
        Cons(..) => "cons",
        Head(..) => "head",
        Tail(..) => "tail",
        IsEmpty(..) => "is_empty",
        Instr::Box(..) => "box",
        BoxGet(..) => "box_get",
        BoxSet(..) => "box_set",
        Fail(_) => "fail",
    }
}

const VARIANTS: [&str; 20] = [
    "li", "ili", "n2i", "i2n", "mov", "bin", "jz", "jmp", "call", "ret", "halt", "nil", "cons", "head", "tail",
    "is_empty", "box", "box_get", "box_set", "fail",
];

/// A program and the name its failures are reported under.
type Named = (String, Program);
/// A program, its name, and the passes that wrote it.
type Lowered = (String, Program, OptConfig);
/// A program that faults, with the pc of the instruction that faults.
type Faulting = (String, Program, usize);

/// Each register `i` names, as an operand list, so a test can count registers without the lowering.
fn operands(i: &Instr) -> Vec<Reg> {
    match i {
        Li(rd, _) | LiInt(rd, _) | Nil(rd) | Jz(rd, _) => vec![*rd],
        Mov(a, b)
        | NatToInt(a, b)
        | IntToNat(a, b)
        | Head(a, b)
        | Tail(a, b)
        | IsEmpty(a, b)
        | Instr::Box(a, b)
        | BoxGet(a, b)
        | BoxSet(a, b) => vec![*a, *b],
        Bin(_, a, b, c) | Cons(a, b, c) => vec![*a, *b, *c],
        Jmp(_) | Call(_) | Ret | Halt | Fail(_) => vec![],
    }
}

/// The register tape count `Auto` gives `p`, lowered under `config`, which is a tape per register for every
/// program here but map-fold as built.
fn auto(p: &Program, config: OptConfig) -> usize {
    resolve_reg_tapes(p, config, RegTapes::Auto).unwrap()
}

fn lower_auto(p: &Program, config: OptConfig) -> Lowering {
    lower_for(p, config, RegTapes::Auto).unwrap().unwrap()
}

fn run_auto(p: &Program, caps: TmCaps) -> SymbolicRun {
    run_symbolic_program(p, RegTapes::Auto, caps).unwrap()
}

/// The config that changes only the `Call` frames, to `mode`'s.
fn framed(mode: FrameMode) -> OptConfig {
    let mut config = OptConfig::default();
    if mode == FrameMode::LiveLocs {
        config.enable(OptPass::LiveFrames);
    }
    config
}

/// `p` run with `ask`'s register tapes and `mode`'s `Call` frames.
fn run_in(p: &Program, ask: RegTapes, mode: FrameMode, caps: TmCaps) -> SymbolicRun {
    run_symbolic_program_with(p, framed(mode), ask, caps).unwrap()
}

fn core_of(src: &str) -> Core {
    redextape_core::analyze_in(Language::Redextape, src).core.unwrap_or_else(|| panic!("{src} does not analyze"))
}

fn rxm_of(src: &str, form: RxmForm) -> Program {
    lower_program_as(&core_of(src), form).unwrap_or_else(|e| panic!("{src} does not lower {form:?}: {e:?}"))
}

fn prog(code: Vec<Instr>, labels: &[(&str, usize)]) -> Program {
    Program { code, labels: labels.iter().map(|&(l, i)| (l.to_string(), i)).collect() }
}

fn named(name: &str, p: Program) -> (String, Program) {
    (name.to_string(), p)
}

fn source_programs() -> Vec<Lowered> {
    let lowered =
        |src, form: RxmForm| (format!("{src} ({form:?})"), rxm_of(src, form), OptConfig::for_level(form.level()));
    SOURCES.iter().flat_map(|src| FORMS.map(|form| lowered(src, form))).collect()
}

/// Programs no pass has touched.
fn as_built(programs: Vec<Named>) -> impl Iterator<Item = Lowered> {
    programs.into_iter().map(|(name, p)| (name, p, OptConfig::default()))
}

/// A `jz` on `v`: 0 takes the branch and anything else falls through.
fn jz_on(v: u64) -> Program {
    prog(vec![Li(Loc(0), v), Jz(Loc(0), "zero".into()), Li(Rr, 1), Halt, Li(Rr, 2), Halt], &[("zero", 4)])
}

/// Two pairs, `(1, nil)` and `(2, #1)`, then `op` on pointer `p` at pc 6.
fn pairs_then(p: u64, op: fn(Reg, Reg) -> Instr) -> Program {
    let code = vec![
        Li(Loc(0), 1),
        Nil(Loc(1)),
        Cons(Loc(2), Loc(0), Loc(1)),
        Li(Loc(0), 2),
        Cons(Loc(2), Loc(0), Loc(2)),
        Li(Loc(3), p),
        op(Rr, Loc(3)),
        Halt,
    ];
    prog(code, &[])
}

/// Two boxes, holding 5 and 6, then at pc 6 `box_get` of handle `p`, or `box_set` of it to 9 and a get.
fn boxes_then(p: u64, set: bool) -> Program {
    let mut code = vec![
        Li(Loc(0), 5),
        Instr::Box(Loc(1), Loc(0)),
        Li(Loc(0), 6),
        Instr::Box(Loc(1), Loc(0)),
        Li(Loc(3), p),
        Li(Loc(4), 9),
    ];
    if set {
        code.push(BoxSet(Loc(3), Loc(4)));
    }
    code.extend([BoxGet(Rr, Loc(3)), Halt]);
    prog(code, &[])
}

/// One program per `Instr` variant that runs to a value, with `jz` both ways, a callee called from two
/// sites, nested calls and a `ret` on an empty stack.
fn instruction_programs() -> Vec<Named> {
    let two_sites = vec![
        Li(Loc(0), 4),
        Li(Arg(0), 3),
        Call("f".into()),
        Mov(Loc(1), Rr),
        Li(Arg(0), 5),
        Call("f".into()),
        Bin(BinOp::Add, Rr, Rr, Loc(1)),
        Bin(BinOp::Add, Rr, Rr, Loc(0)),
        Halt,
        Li(Loc(0), 10),
        Bin(BinOp::Add, Rr, Loc(0), Arg(0)),
        Ret,
    ];
    let nested = vec![
        Call("f".into()),
        Halt,
        Li(Loc(0), 1),
        Call("g".into()),
        Bin(BinOp::Add, Rr, Rr, Loc(0)),
        Ret,
        Li(Loc(0), 20),
        Mov(Rr, Loc(0)),
        Ret,
    ];
    let pair_walk = vec![
        Li(Loc(0), 1),
        Nil(Loc(1)),
        Cons(Loc(2), Loc(0), Loc(1)),
        Li(Loc(0), 2),
        Cons(Loc(2), Loc(0), Loc(2)),
        Tail(Loc(3), Loc(2)),
        Head(Rr, Loc(3)),
        Halt,
    ];
    let signed_across_a_call = vec![
        LiInt(Loc(0), -4),
        Call("f".into()),
        Bin(BinOp::IAdd, Rr, Rr, Loc(0)),
        Halt,
        LiInt(Loc(0), -9),
        Mov(Rr, Loc(0)),
        Ret,
    ];
    let signed_pairs = vec![
        LiInt(Loc(0), -2),
        Nil(Loc(1)),
        Cons(Loc(1), Loc(0), Loc(1)),
        LiInt(Loc(0), -5),
        Cons(Loc(2), Loc(0), Loc(1)),
        Tail(Loc(3), Loc(2)),
        Head(Rr, Loc(3)),
        Halt,
    ];
    let signed_boxes = vec![
        LiInt(Loc(0), -2),
        Instr::Box(Loc(1), Loc(0)),
        Instr::Box(Loc(2), Loc(0)),
        LiInt(Loc(0), -6),
        BoxSet(Loc(2), Loc(0)),
        BoxGet(Rr, Loc(2)),
        Halt,
    ];
    let mut out = vec![
        named("li", prog(vec![Li(Rr, 7), Halt], &[])),
        named("ili", prog(vec![LiInt(Rr, -3), Halt], &[])),
        named("mov of a signed number", prog(vec![LiInt(Loc(0), -3), Mov(Rr, Loc(0)), Halt], &[])),
        named("n2i", prog(vec![Li(Loc(0), 7), NatToInt(Rr, Loc(0)), Halt], &[])),
        named("i2n", prog(vec![LiInt(Loc(0), 7), IntToNat(Rr, Loc(0)), Halt], &[])),
        named(
            "n2i and i2n into their own operand",
            prog(vec![Li(Loc(0), 7), NatToInt(Loc(0), Loc(0)), IntToNat(Loc(0), Loc(0)), Mov(Rr, Loc(0)), Halt], &[]),
        ),
        named("signed locals across a call", prog(signed_across_a_call, &[("f", 4)])),
        named("signed numbers in pairs", prog(signed_pairs, &[])),
        named("signed numbers in boxes", prog(signed_boxes, &[])),
        named("mov", prog(vec![Li(Loc(0), 7), Mov(Rr, Loc(0)), Halt], &[])),
        named(
            "add into its own operands",
            prog(vec![Li(Loc(0), 5), Bin(BinOp::Add, Loc(0), Loc(0), Loc(0)), Mov(Rr, Loc(0)), Halt], &[]),
        ),
        named("jz taken", jz_on(0)),
        named("jz not taken", jz_on(4)),
        named("jmp", prog(vec![Jmp("end".into()), Li(Rr, 1), Halt, Li(Rr, 2), Halt], &[("end", 3)])),
        named("call from two sites", prog(two_sites, &[("f", 9)])),
        named("nested calls", prog(nested, &[("f", 2), ("g", 6)])),
        named("ret on an empty stack", prog(vec![Li(Rr, 6), Ret], &[])),
        named("halt", prog(vec![Halt], &[])),
        named("a register far past the others", prog(vec![Li(Loc(900_000), 3), Mov(Rr, Loc(900_000)), Halt], &[])),
        named("nil", prog(vec![Li(Rr, 5), Nil(Rr), Halt], &[])),
        named("cons", prog(vec![Li(Loc(0), 1), Nil(Loc(1)), Cons(Rr, Loc(0), Loc(1)), Halt], &[])),
        named("head of the top pair", pairs_then(2, Head)),
        named("tail of the top pair", pairs_then(2, Tail)),
        named("head of the pair below", prog(pair_walk, &[])),
        named("is_empty of nil", prog(vec![Nil(Loc(0)), IsEmpty(Rr, Loc(0)), Halt], &[])),
        named(
            "is_empty of a cons",
            prog(vec![Nil(Loc(0)), Cons(Loc(0), Loc(0), Loc(0)), IsEmpty(Rr, Loc(0)), Halt], &[]),
        ),
        named("box", prog(vec![Li(Loc(0), 8), Instr::Box(Rr, Loc(0)), Halt], &[])),
        named("box_get", boxes_then(1, false)),
        named("box_set", boxes_then(1, true)),
    ];
    out.extend(OPS.map(|op| {
        (format!("{op:?}"), prog(vec![Li(Loc(0), 7), Li(Loc(1), 3), Bin(op, Rr, Loc(0), Loc(1)), Halt], &[]))
    }));
    out.extend(SIGNED_OPS.map(|op| (format!("{op:?}"), signed(op, -7, 3))));
    out
}

/// `op` on two signed numbers, into `rr` at pc 2.
fn signed(op: BinOp, a: i64, b: i64) -> Program {
    prog(vec![LiInt(Loc(0), a), LiInt(Loc(1), b), Bin(op, Rr, Loc(0), Loc(1)), Halt], &[])
}

/// `int(n)`, whose `n2i` is at pc 1.
fn int_of(n: u64) -> Program {
    prog(vec![Li(Loc(0), n), NatToInt(Rr, Loc(0)), Halt], &[])
}

/// `nat(i)`, whose `i2n` is at pc 1.
fn nat_of(i: i64) -> Program {
    prog(vec![LiInt(Loc(0), i), IntToNat(Rr, Loc(0)), Halt], &[])
}

/// The largest `Nat` an `Int` holds.
const INT_TOP: u64 = i64::MAX.cast_unsigned();

/// Signed arithmetic and conversions whose value is the last an `i64` or a `Nat` holds.
fn signed_edge_programs() -> Vec<Named> {
    vec![
        named("i64::MAX - 1 + 1", signed(BinOp::IAdd, i64::MAX - 1, 1)),
        named("i64::MIN + 1 - 1", signed(BinOp::ISub, i64::MIN + 1, 1)),
        named("i64::MIN * 1", signed(BinOp::IMul, i64::MIN, 1)),
        named("i64::MIN / 1", signed(BinOp::IDiv, i64::MIN, 1)),
        named("i64::MIN % 1", signed(BinOp::IMod, i64::MIN, 1)),
        named("int(i64::MAX)", int_of(INT_TOP)),
        named("nat(i64::MAX)", nat_of(i64::MAX)),
        named("nat(0)", nat_of(0)),
    ]
}

/// The same, one past: no `i64` holds the value.
fn overflow_programs() -> Vec<Named> {
    vec![
        named("i64::MAX + 1", signed(BinOp::IAdd, i64::MAX, 1)),
        named("i64::MIN - 1", signed(BinOp::ISub, i64::MIN, 1)),
        named("i64::MIN * -1", signed(BinOp::IMul, i64::MIN, -1)),
        named("i64::MIN / -1", signed(BinOp::IDiv, i64::MIN, -1)),
        named("i64::MIN % -1", signed(BinOp::IMod, i64::MIN, -1)),
        named("int(i64::MAX + 1)", int_of(INT_TOP + 1)),
    ]
}

/// The design prototype's box programs, which no source fixture reaches.
fn box_programs() -> Vec<Named> {
    let three = vec![
        Li(Loc(0), 5),
        Instr::Box(Loc(1), Loc(0)),
        Li(Loc(2), 7),
        Instr::Box(Loc(3), Loc(2)),
        Li(Loc(4), 11),
        Instr::Box(Loc(5), Loc(4)),
        Li(Loc(0), 9),
        BoxSet(Loc(3), Loc(0)),
        BoxGet(Loc(6), Loc(1)),
        BoxGet(Loc(7), Loc(3)),
        BoxGet(Loc(8), Loc(5)),
        Li(Loc(9), 100),
        Bin(BinOp::Mul, Loc(6), Loc(6), Loc(9)),
        Li(Loc(9), 10),
        Bin(BinOp::Mul, Loc(7), Loc(7), Loc(9)),
        Bin(BinOp::Add, Rr, Loc(6), Loc(7)),
        Bin(BinOp::Add, Rr, Rr, Loc(8)),
        Bin(BinOp::Mul, Rr, Rr, Loc(5)),
        Halt,
    ];
    let into_itself = vec![Li(Loc(0), 4), Instr::Box(Loc(0), Loc(0)), BoxGet(Loc(0), Loc(0)), Mov(Rr, Loc(0)), Halt];
    let same_reg = vec![
        Li(Loc(0), 1),
        Instr::Box(Loc(1), Loc(0)),
        Instr::Box(Loc(2), Loc(0)),
        BoxSet(Loc(2), Loc(2)),
        BoxGet(Rr, Loc(2)),
        Halt,
    ];
    vec![
        named("three boxes", prog(three, &[])),
        named("box into itself", prog(into_itself, &[])),
        named("set then get same reg", prog(same_reg, &[])),
    ]
}

fn saturation_programs() -> Vec<Named> {
    [(BinOp::Add, u64::MAX, 2), (BinOp::Mul, u64::MAX, 2), (BinOp::Sub, 2, 5)]
        .map(|(op, a, b)| {
            (
                format!("{op:?} {a} {b}"),
                prog(vec![Li(Loc(0), a), Li(Loc(1), b), Bin(op, Rr, Loc(0), Loc(1)), Halt], &[]),
            )
        })
        .to_vec()
}

fn fault_programs() -> Vec<Faulting> {
    let divide = |op| prog(vec![Li(Loc(0), 7), Li(Loc(1), 0), Bin(op, Rr, Loc(0), Loc(1)), Halt], &[]);
    let dangling_tail =
        vec![Li(Loc(0), 1), Nil(Loc(1)), Cons(Loc(2), Loc(0), Loc(1)), Li(Loc(3), 2), Tail(Rr, Loc(3)), Halt];
    let deep = vec![Li(Loc(0), 1), Call("f".into()), Halt, Call("g".into()), Ret, Nil(Loc(0)), Head(Rr, Loc(0)), Ret];
    vec![
        ("division by zero".to_string(), divide(BinOp::Div), 2),
        ("remainder by zero".to_string(), divide(BinOp::Mod), 2),
        ("signed division by zero".to_string(), signed(BinOp::IDiv, -7, 0), 2),
        ("signed remainder by zero".to_string(), signed(BinOp::IMod, -7, 0), 2),
        ("nat(-1)".to_string(), nat_of(-1), 1),
        ("head of nil".to_string(), prog(vec![Nil(Loc(0)), Head(Rr, Loc(0)), Halt], &[]), 1),
        ("tail of a dangling pointer".to_string(), prog(dangling_tail, &[]), 4),
        ("box_get of nil".to_string(), prog(vec![BoxGet(Rr, Loc(0)), Halt], &[]), 0),
        ("box_set of a dangling box".to_string(), prog(vec![Li(Loc(0), 3), BoxSet(Loc(0), Loc(0)), Halt], &[]), 1),
        ("fail".to_string(), prog(vec![Li(Rr, 1), Fail("no".into()), Halt], &[]), 1),
        ("head of nil two calls deep".to_string(), prog(deep, &[("f", 3), ("g", 5)]), 6),
    ]
}

/// An op on the edges, and the program that runs it on a pointer.
type Edge = (&'static str, fn(u64) -> Program);

/// The pointer edges: each op on the count, which reads, and on 0 and the count plus one, which fault
/// at pc 6.
fn edge_programs() -> (Vec<Named>, Vec<Faulting>) {
    let ops: [Edge; 4] = [
        ("head", |p| pairs_then(p, Head)),
        ("tail", |p| pairs_then(p, Tail)),
        ("box_get", |p| boxes_then(p, false)),
        ("box_set", |p| boxes_then(p, true)),
    ];
    let reads = ops.iter().map(|(name, at)| (format!("{name} of 2"), at(2))).collect();
    let faults = ops.iter().flat_map(|(name, at)| [0, 3].map(|p| (format!("{name} of {p}"), at(p), 6))).collect();
    (reads, faults)
}

/// Every hand-built and source program the tests below run.
fn every_program() -> Vec<Lowered> {
    let (reads, faults) = edge_programs();
    let faulting = fault_programs().into_iter().chain(faults).map(|(name, p, _)| (name, p));
    let hand_built = instruction_programs()
        .into_iter()
        .chain(box_programs())
        .chain(saturation_programs())
        .chain(signed_edge_programs())
        .chain(overflow_programs())
        .chain(reads)
        .chain(faulting)
        .collect();
    source_programs().into_iter().chain(as_built(hand_built)).collect()
}

/// Why `p` does not run to `run_rxm`'s outcome on the symbolic machine with `ask`'s register tapes, or
/// `None` when it does in both frame layouts.
fn apart_from_rxm(name: &str, p: &Program, ask: RegTapes) -> Option<String> {
    let want = match run_rxm(p, RXM_CAPS) {
        RxmRun::Ran(o) => o,
        other => return Some(format!("{name}: rxm gives {other:?}")),
    };
    FRAMES.into_iter().find_map(|mode| match run_in(p, ask, mode, CAPS) {
        SymbolicRun::Ran { outcome, .. } if outcome == want => None,
        got => Some(format!("{name} in {mode:?}: got {got:?}, want Ran with {want:?}")),
    })
}

/// Why `p` does not fault in rxm and spin in `pc{pc}.fault` to the step cap with `ask`'s register
/// tapes, or `None` when it does in both frame layouts.
fn not_spinning(name: &str, p: &Program, pc: usize, ask: RegTapes) -> Option<String> {
    if !matches!(run_rxm(p, RXM_CAPS), RxmRun::Fault(_)) {
        return Some(format!("{name}: rxm does not fault"));
    }
    let want = format!("pc{pc}.fault");
    FRAMES.into_iter().find_map(|mode| {
        let run = run_in(p, ask, mode, FAULT_CAPS);
        let lowered = lower_for(p, framed(mode), ask).unwrap().unwrap();
        let end = simulate(&lowered.machine, FAULT_CAPS, &mut |_| {});
        let state = &lowered.machine.states[end.state as usize].name;
        let spun = matches!(run, SymbolicRun::HitCap) && end.status == TmStatus::HitCap && *state == want;
        (!spun)
            .then(|| format!("{name} in {mode:?}: {run:?}, ended {:?} in {state}, want HitCap in {want}", end.status))
    })
}

/// Why `p` does not fault in rxm as an overflow and end as one on the symbolic machine with `ask`'s
/// register tapes, or `None` when it does in both frame layouts.
fn not_overflowing(name: &str, p: &Program, ask: RegTapes) -> Option<String> {
    let rxm = run_rxm(p, RXM_CAPS);
    let faults = matches!(&rxm, RxmRun::Fault(why) if why == "integer overflow");
    FRAMES.into_iter().find_map(|mode| {
        let run = run_in(p, ask, mode, CAPS);
        (!faults || run != SymbolicRun::Overflow)
            .then(|| format!("{name} in {mode:?}: rxm gives {rxm:?} and the machine {run:?}, want an overflow on both"))
    })
}

fn assert_none(wrong: Vec<String>) {
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The pcs rxm executes on `p`, which must halt.
fn rxm_pcs(p: &Program) -> Vec<usize> {
    let mut cursor = RxmCursor::new(p, RXM_CAPS);
    let pcs = cursor.by_ref().map(|s| s.pc).collect();
    assert_eq!(cursor.status(), Some(&RxmStatus::Halted));
    pcs
}

/// The instructions whose `pc{i}` `lowered`'s machine enters, in order, on a run that must halt in `halt`.
fn entered_pcs(lowered: &Lowering) -> Vec<usize> {
    let mut pc_of = vec![None; lowered.machine.states.len()];
    for (i, &s) in lowered.entries.iter().enumerate() {
        pc_of[s as usize] = Some(i);
    }
    let mut pcs = Vec::new();
    let end = simulate(&lowered.machine, CAPS, &mut |s| pcs.extend(pc_of[s as usize]));
    assert_eq!(end.status, TmStatus::Halted);
    // A state with no rule that matches halts too, so only the accept state says `halt` was reached.
    let last = &lowered.machine.states[end.state as usize];
    assert!(last.accept, "the machine stopped in {}, not `halt`", last.name);
    pcs
}

#[test]
fn each_instruction_matches_rxm() {
    let programs: Vec<Named> = instruction_programs().into_iter().chain(box_programs()).collect();
    let mut seen: BTreeSet<&str> = programs.iter().flat_map(|(_, p)| p.code.iter().map(variant)).collect();
    seen.extend(fault_programs().iter().flat_map(|(_, p, _)| p.code.iter().map(variant)));
    assert_eq!(seen, VARIANTS.into_iter().collect::<BTreeSet<_>>(), "every instruction is run");
    assert_none(programs.iter().filter_map(|(name, p)| apart_from_rxm(name, p, RegTapes::Auto)).collect());
}

#[test]
fn six_programs_match_rxm() {
    let mut wrong = Vec::new();
    for src in SOURCES {
        let reference = redextape_core::run(src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        let core = core_of(src);
        for form in FORMS {
            let RxmRun::Ran(want) = run_rxm(&rxm_of(src, form), RXM_CAPS) else { panic!("{src} faults in rxm") };
            match run_symbolic(&core, form, RegTapes::Auto, CAPS).unwrap() {
                SymbolicRun::Ran { outcome, .. } => {
                    if outcome != want {
                        wrong.push(format!("{src} {form:?}: outcome {outcome:?}, rxm's {want:?}"));
                    }
                    let decoded = decode_rxm_reason(&outcome, &reference).ok();
                    if decoded.as_ref() != Some(&reference) {
                        wrong.push(format!("{src} {form:?}: decodes to {decoded:?}, want {reference:?}"));
                    }
                }
                other => wrong.push(format!("{src} {form:?}: {other:?}")),
            }
        }
    }
    assert_none(wrong);
}

#[test]
fn saturation_matches_rxm() {
    assert_none(saturation_programs().iter().filter_map(|(name, p)| apart_from_rxm(name, p, RegTapes::Auto)).collect());
}

/// The last value an `i64` or a `Nat` holds runs, one past it halts in `overflow`, and a zero divisor and
/// a negative `Int` turned into a `Nat` spin.
#[test]
fn signed_edges_end_as_rxm_does() {
    let auto = RegTapes::Auto;
    let mut wrong: Vec<String> =
        signed_edge_programs().iter().filter_map(|(name, p)| apart_from_rxm(name, p, auto)).collect();
    wrong.extend(overflow_programs().iter().filter_map(|(name, p)| not_overflowing(name, p, auto)));
    let spins = [
        ("nat(-1)", nat_of(-1), 1),
        ("-7 / 0", signed(BinOp::IDiv, -7, 0), 2),
        ("i64::MIN % 0", signed(BinOp::IMod, i64::MIN, 0), 2),
    ];
    wrong.extend(spins.iter().filter_map(|(name, p, pc)| not_spinning(name, p, *pc, auto)));
    assert_none(wrong);
}

/// Every instruction that can overflow goes to one state, which has no rules and does not accept, and a
/// program with no such instruction has none.
#[test]
fn a_machine_has_one_overflow_state_when_it_can_overflow() {
    let two = vec![Li(Loc(0), 1), NatToInt(Loc(0), Loc(0)), Bin(BinOp::IAdd, Rr, Loc(0), Loc(0)), Halt];
    for (p, count) in [(prog(two, &[]), 1), (nat_of(3), 0), (jz_on(1), 0)] {
        let states = lower_auto(&p, OptConfig::default()).machine.states;
        let overflow: Vec<_> = states.iter().filter(|s| s.name == "overflow").collect();
        assert_eq!(overflow.len(), count, "{:?}", p.code);
        assert!(overflow.iter().all(|s| !s.accept && s.rules.is_empty()), "{:?}", p.code);
    }
}

/// `rr`'s cell holds rxm's word in every program that runs, and is an `Int` only where rxm tags `rr` signed,
/// and always there for a negative number. A signed number from 0 up can be a `Nat`, because a machine has one
/// spelling for a literal and only a negative one is an `IntLit`, so there the words are what is compared.
#[test]
fn a_negative_result_is_a_signed_cell() {
    let rr_cell = |p: &Program| {
        let lowered = lower_auto(p, OptConfig::default());
        let end = simulate(&lowered.machine, CAPS, &mut |_| {});
        let (tape, cell) = lowered.machine.reg_cell(Rr).unwrap();
        end.tapes[tape].cell(cell)
    };
    let minus_three = prog(vec![LiInt(Rr, -3), Halt], &[]);
    assert_eq!(rr_cell(&minus_three), Cell::Int(-3));
    match run_auto(&minus_three, CAPS) {
        SymbolicRun::Ran { outcome, .. } => {
            assert_eq!(decode_rxm_reason(&outcome, &Value::Int(0)).ok(), Some(Value::Int(-3)));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(rr_cell(&prog(vec![LiInt(Rr, 3), Halt], &[])), Cell::Nat(3));
    let mut wrong = Vec::new();
    for (name, p) in instruction_programs().into_iter().chain(signed_edge_programs()) {
        let mut cursor = RxmCursor::new(&p, RXM_CAPS);
        while cursor.next().is_some() {}
        let signed = cursor.rr_tag() == WordTag::Signed;
        let got = rr_cell(&p);
        let tagged = match got {
            Cell::Int(_) => signed,
            Cell::Nat(n) => !signed || n.cast_signed() >= 0,
            Cell::Blank | Cell::Mark => false,
        };
        if !tagged || got.word() != Some(cursor.rr()) {
            wrong.push(format!("{name}: {got:?}, want {} (signed: {signed})", cursor.rr()));
        }
    }
    assert_none(wrong);
}

#[test]
fn faults_spin_until_the_step_cap() {
    assert_none(
        fault_programs().iter().filter_map(|(name, p, pc)| not_spinning(name, p, *pc, RegTapes::Auto)).collect(),
    );
}

#[test]
fn pointers_at_the_count_read_and_one_past_fault() {
    let (reads, faults) = edge_programs();
    let mut wrong: Vec<String> = reads.iter().filter_map(|(name, p)| apart_from_rxm(name, p, RegTapes::Auto)).collect();
    wrong.extend(faults.iter().filter_map(|(name, p, pc)| not_spinning(name, p, *pc, RegTapes::Auto)));
    assert_none(wrong);
}

#[test]
fn every_cap_below_the_run_is_hit_cap() {
    for form in FORMS {
        let p = rxm_of(MAP_ADD1, form);
        let SymbolicRun::Ran { steps, .. } = run_auto(&p, CAPS) else { panic!("{form:?} does not run") };
        let ran: Vec<u64> = (1..steps)
            .filter(|&cap| !matches!(run_auto(&p, TmCaps { steps: cap, ..CAPS }), SymbolicRun::HitCap))
            .collect();
        assert_eq!(ran, Vec::<u64>::new(), "{form:?}: caps below its {steps} steps that did not hit the cap");
        assert!(matches!(run_auto(&p, TmCaps { steps, ..CAPS }), SymbolicRun::Ran { .. }), "{form:?}");
    }
}

/// The optimized form's live-`Loc` frames take 55 steps where full-bank frames take 73.
#[test]
fn sum_3_optimized_takes_55_steps() {
    let p = rxm_of(SUM_3, RxmForm::Optimized);
    let config = OptConfig::for_level(OptLevel::O2);
    let tapes: Vec<String> = lower_auto(&p, config).machine.tapes.iter().map(TapeRole::name).collect();
    assert_eq!(tapes, ["rr", "r0", "r1", "r2", "a0", "pairs", "boxes", "work", "stack", "heap", "box"]);
    let RxmRun::Ran(want) = run_rxm(&p, RXM_CAPS) else { panic!("sum(3) faults in rxm") };
    let live = run_symbolic(&core_of(SUM_3), RxmForm::Optimized, RegTapes::Auto, CAPS).unwrap();
    assert_eq!(live, SymbolicRun::Ran { outcome: want.clone(), steps: 55 });
    assert_eq!(run_auto(&p, CAPS), SymbolicRun::Ran { outcome: want, steps: 73 });
}

#[test]
fn pc_entries_follow_rxm() {
    let hand_built = instruction_programs().into_iter().chain(box_programs()).collect();
    let programs = source_programs().into_iter().chain(as_built(hand_built));
    let wrong = programs
        .filter_map(|(name, p, config)| {
            let (rxm, entered) = (rxm_pcs(&p), entered_pcs(&lower_auto(&p, config)));
            let apart = rxm.iter().zip(&entered).position(|(a, b)| a != b).unwrap_or(rxm.len().min(entered.len()));
            (rxm != entered).then(|| {
                format!(
                    "{name}: rxm ran {} instructions, the machine entered {}, apart from {apart}",
                    rxm.len(),
                    entered.len()
                )
            })
        })
        .collect();
    assert_none(wrong);
}

#[test]
fn every_lowered_machine_is_a_turing_machine() {
    let wrong = every_program()
        .iter()
        .filter_map(|(name, p, config)| {
            let errs = lower_auto(p, *config).machine.validate();
            (!errs.is_empty()).then(|| format!("{name}: {errs:?}"))
        })
        .collect();
    assert_none(wrong);
}

/// `li`, `ili`, `nil`, `mov`, the conversions, `is_empty`, every `Bin`, `jz` and `jmp` touch only
/// registers, so each goes in one step from `pc{i}` to an instruction's entry, `halt`, `overflow` or its
/// fault.
#[test]
fn register_instructions_take_one_step() {
    let mut wrong = Vec::new();
    for (name, p, config) in every_program() {
        let lowered = lower_auto(&p, config);
        let states = &lowered.machine.states;
        let ends: BTreeSet<u32> = (0..states.len() as u32)
            .filter(|&s| {
                let state = &states[s as usize];
                lowered.entries.contains(&s)
                    || state.accept
                    || state.name == "overflow"
                    || state.name.ends_with(".fault")
            })
            .collect();
        for (i, instr) in p.code.iter().enumerate() {
            let registers_only = matches!(
                instr,
                Li(..)
                    | LiInt(..)
                    | Nil(_)
                    | Mov(..)
                    | NatToInt(..)
                    | IntToNat(..)
                    | IsEmpty(..)
                    | Bin(..)
                    | Jz(..)
                    | Jmp(_)
            );
            if !registers_only {
                continue;
            }
            for rule in &states[lowered.entries[i] as usize].rules {
                if !ends.contains(&rule.next) {
                    wrong.push(format!("{name}: pc{i} goes to {}", states[rule.next as usize].name));
                }
            }
        }
    }
    assert_none(wrong);
}

/// Why the states of `lowered` are not billed as their names say, or nothing when they are:
/// `pc{i}` and every `pc{i}.…` state to instruction `i`, and `halt`, `overflow` and the `ret` routine to
/// none, as `lower_tm_mapped` bills them; `halt` is the one accept state.
fn billing_errors(name: &str, lowered: &Lowering) -> Vec<String> {
    let mut wrong = Vec::new();
    let states = &lowered.machine.states;
    if lowered.origins.len() != states.len() {
        wrong.push(format!("{name}: {} origins for {} states", lowered.origins.len(), states.len()));
    }
    for (state, origin) in states.iter().zip(&lowered.origins) {
        let billed = state.name.strip_prefix("pc").and_then(|rest| rest.split('.').next()?.parse().ok());
        let scaffolding = matches!(state.name.as_str(), "halt" | "overflow" | "ret") || state.name.starts_with("ret.");
        if *origin != billed || (billed.is_none() && !scaffolding) {
            wrong.push(format!("{name}: {} is billed to {origin:?}", state.name));
        }
        if state.accept != (state.name == "halt") {
            wrong.push(format!("{name}: {} has accept {}", state.name, state.accept));
        }
    }
    for (i, &entry) in lowered.entries.iter().enumerate() {
        if states[entry as usize].name != format!("pc{i}") {
            wrong.push(format!("{name}: entry {i} is {}", states[entry as usize].name));
        }
    }
    wrong
}

/// Each state is billed as its name says, as `billing_errors` checks.
#[test]
fn states_are_billed_to_the_instruction_that_built_them() {
    let programs = every_program();
    let billed = |(name, p, config): &Lowered| billing_errors(name, &lower_auto(p, *config));
    assert_none(programs.iter().flat_map(billed).collect());
}

/// A program naming `rr` and four more registers, so five in all.
fn five_registers() -> Program {
    prog(vec![Li(Loc(0), 1), Li(Loc(1), 2), Li(Loc(2), 3), Li(Arg(0), 4), Mov(Rr, Loc(0)), Halt], &[])
}

#[test]
fn resolve_reg_tapes_bounds() {
    let five = five_registers();
    let resolve = |p: &Program, ask| resolve_reg_tapes(p, OptConfig::default(), ask);
    let resolved = [RegTapes::Auto, RegTapes::Count(3), RegTapes::Count(58)].map(|ask| resolve(&five, ask));
    assert_eq!(resolved, [Ok(5), Ok(3), Ok(5)]);
    let mut wide: Vec<Instr> = (0..=97).map(|k| Li(Loc(k), u64::from(k))).collect();
    wide.extend([Mov(Rr, Loc(97)), Halt]);
    let wide = prog(wide, &[]);
    assert_eq!(resolve(&wide, RegTapes::Auto), Ok(58));
    assert_eq!(MAX_REG_TAPES, 58);
    for asked in [0, 59] {
        assert_eq!(resolve(&five, RegTapes::Count(asked)), Err(RegTapesError::OutOfRange { asked }));
        assert_eq!(run_symbolic_program(&five, RegTapes::Count(asked), CAPS), Err(RegTapesError::OutOfRange { asked }));
    }
    // An `Error`, so a flag parser can pass it on as one.
    let says: Box<dyn std::error::Error> = Box::new(RegTapesError::OutOfRange { asked: 59 });
    assert_eq!(says.to_string(), "the register tape count must be between 1 and 58, not 59");
    // More registers than the cap: `Auto` builds a machine of `MAX_TAPES` tapes, which runs as rxm does.
    let machine = lower_auto(&wide, OptConfig::default()).machine;
    assert_eq!((machine.tapes.len(), machine.validate()), (MAX_TAPES, Vec::<String>::new()));
    assert_none(apart_from_rxm("98 Locs", &wide, RegTapes::Auto).into_iter().collect());
}

/// `RegTapes::parse` takes `auto` and every count `resolve_reg_tapes` does, in digits alone, and nothing else: 0
/// is not a spelling of `auto`, as it is for `--field-width`. Zeros in front of a count are read as if they were
/// not there, as `--field-width` and a file's `reg-tapes` line read them.
#[test]
fn reg_tapes_parse_takes_auto_and_the_counts_in_range() {
    assert_eq!(RegTapes::parse("auto"), Some(RegTapes::Auto));
    for n in 0..=MAX_REG_TAPES + 1 {
        let resolves = resolve_reg_tapes(&five_registers(), OptConfig::default(), RegTapes::Count(n)).is_ok();
        assert_eq!(RegTapes::parse(&n.to_string()), resolves.then_some(RegTapes::Count(n)), "{n}");
    }
    for (zeros, n) in [("05", 5), ("0058", 58)] {
        assert_eq!(RegTapes::parse(zeros), Some(RegTapes::Count(n)), "{zeros:?}");
    }
    for bad in ["", "Auto", "-1", "x", "3.0", "18446744073709551616", "+5", "+0", "00", "059", " 5"] {
        assert_eq!(RegTapes::parse(bad), None, "{bad:?}");
    }
}

/// `lower_for` is `lower_with` at the count `resolve_reg_tapes` gives and in the frames the config picks, on
/// a program whose machine both of them change.
#[test]
fn lower_for_takes_its_count_and_its_frames_from_the_request() {
    let p = nested_calls(Ret);
    for mode in FRAMES {
        let registers = auto(&p, framed(mode));
        assert_ne!(lower_with(&p, 1, mode), lower_with(&p, registers, mode), "{mode:?}");
        for (ask, count) in
            [(RegTapes::Auto, registers), (RegTapes::Count(1), 1), (RegTapes::Count(MAX_REG_TAPES), registers)]
        {
            assert_eq!(lower_for(&p, framed(mode), ask), Ok(lower_with(&p, count, mode)), "{ask:?} in {mode:?}");
        }
        let none = RegTapes::Count(0);
        assert_eq!(lower_for(&p, framed(mode), none), Err(RegTapesError::OutOfRange { asked: 0 }), "{mode:?}");
    }
    let [full, live] = FRAMES.map(|mode| lower_for(&p, framed(mode), RegTapes::Auto));
    assert_ne!(full, live, "the two frame layouts must differ here");
}

/// A count out of range is refused before anything lowers, so a program with no rxm lowering is refused
/// it too.
#[test]
fn a_count_out_of_range_is_refused_before_the_program_lowers() {
    let core = core_of("fn p(nil) { fn g(x) { x + nil } let nil = 100; g(1) } p(3)");
    let auto = run_symbolic(&core, RxmForm::AsBuilt, RegTapes::Auto, CAPS);
    assert!(matches!(auto, Ok(SymbolicRun::LowerError(_))), "the program must have no rxm lowering: {auto:?}");
    for asked in [0, MAX_REG_TAPES + 1] {
        let run = run_symbolic(&core, RxmForm::AsBuilt, RegTapes::Count(asked), CAPS);
        assert_eq!(run, Err(RegTapesError::OutOfRange { asked }));
    }
}

#[test]
fn busiest_registers_get_their_own_tapes() {
    // r3 five times, rr twice, and r0 and r1 once each.
    let code = vec![
        Li(Rr, 1),
        Li(Loc(0), 2),
        Li(Loc(1), 3),
        Li(Loc(3), 4),
        Bin(BinOp::Mul, Loc(3), Loc(3), Loc(3)),
        Mov(Rr, Loc(3)),
        Halt,
    ];
    let tapes = lower(&prog(code, &[]), 3).unwrap().machine.tapes;
    assert_eq!(tapes[..3], [TapeRole::Reg(Rr), TapeRole::Reg(Loc(3)), TapeRole::Shared(vec![Loc(0), Loc(1)])]);
    // r0 and r1 twice each and rr once: the one tape of its own at 2 goes to r0, the earlier slot of the
    // tie, and rr shares. The program above has no tie at its boundary, so this one pins the rule.
    let tie = prog(vec![Li(Loc(0), 2), Li(Loc(1), 3), Bin(BinOp::Sub, Rr, Loc(0), Loc(1)), Halt], &[]);
    let tapes = lower(&tie, 2).unwrap().machine.tapes;
    assert_eq!(tapes[..2], [TapeRole::Reg(Loc(0)), TapeRole::Shared(vec![Rr, Loc(1)])]);
}

/// How rxm and the machine should end a program.
enum End {
    Runs,
    /// Faults at this pc.
    Spins(usize),
    Overflows,
}

/// At every count up to one past a tape per register, each program that runs gives rxm's outcome, each
/// that faults spins in its fault state and each that overflows halts in `overflow`, on a machine
/// `validate` accepts, in both frame layouts.
#[test]
fn every_tape_count_gives_the_same_outcome() {
    let (reads, edge_faults) = edge_programs();
    let hand_built =
        instruction_programs().into_iter().chain(box_programs()).chain(reads).chain(signed_edge_programs());
    let running = source_programs().into_iter().chain(as_built(hand_built.collect()));
    let running = running.map(|(name, p, config)| (name, p, config, End::Runs));
    let no_passes = OptConfig::default();
    let faulting = fault_programs().into_iter().chain(edge_faults);
    let faulting = faulting.map(|(name, p, pc)| (name, p, no_passes, End::Spins(pc)));
    let overflowing = overflow_programs().into_iter().map(|(name, p)| (name, p, no_passes, End::Overflows));
    let mut wrong = Vec::new();
    for (name, p, config, end) in running.chain(faulting).chain(overflowing) {
        let registers = auto(&p, config);
        assert!(registers < MAX_REG_TAPES, "{name}: {registers} registers, so Auto may have capped them");
        for n in 1..=registers + 1 {
            let at = format!("{name} at {n}");
            wrong.extend(match end {
                End::Runs => apart_from_rxm(&at, &p, RegTapes::Count(n)),
                End::Spins(pc) => not_spinning(&at, &p, pc, RegTapes::Count(n)),
                End::Overflows => not_overflowing(&at, &p, RegTapes::Count(n)),
            });
            for mode in FRAMES {
                let errs = lower_with(&p, n, mode).unwrap().machine.validate();
                if !errs.is_empty() {
                    wrong.push(format!("{at} in {mode:?}: {errs:?}"));
                }
            }
        }
    }
    assert_none(wrong);
}

/// Walk states sit between an instruction's states, so at every count and in both frame layouts `pc{i}` is
/// still entered once each time instruction `i` runs, and every state is billed as its name says.
#[test]
fn pc_entries_and_billing_hold_at_every_tape_count() {
    let hand_built = instruction_programs().into_iter().chain(box_programs()).collect();
    let programs = source_programs().into_iter().chain(as_built(hand_built));
    let mut wrong = Vec::new();
    for (name, p, config) in programs {
        let rxm = rxm_pcs(&p);
        for (n, mode) in (1..=auto(&p, config)).flat_map(|n| FRAMES.map(|mode| (n, mode))) {
            let (at, lowered) = (format!("{name} at {n} in {mode:?}"), lower_with(&p, n, mode).unwrap());
            if entered_pcs(&lowered) != rxm {
                wrong.push(format!("{at}: the machine's pcs are not rxm's"));
            }
            wrong.extend(billing_errors(&at, &lowered));
        }
    }
    assert_none(wrong);
}

/// Repeated registers, the class #312 fixed on the char machines: five forms whose every operand is
/// `r5`, and two `sub`s whose destination repeats one of two operands. Every operand of the five holds
/// one value, so only the `sub`s, whose order matters, need each operand read from its own cell. Each
/// ends `mov rr, r5`.
fn aliased_programs() -> Vec<Named> {
    let forms = [
        ("add r5, r5, r5", vec![Li(Loc(5), 3), Bin(BinOp::Add, Loc(5), Loc(5), Loc(5))]),
        ("mov r5, r5", vec![Li(Loc(5), 6), Mov(Loc(5), Loc(5))]),
        ("cons r5, r5, r5", vec![Li(Loc(5), 7), Cons(Loc(5), Loc(5), Loc(5))]),
        ("head r5, r5", vec![Li(Loc(0), 9), Nil(Loc(1)), Cons(Loc(5), Loc(0), Loc(1)), Head(Loc(5), Loc(5))]),
        (
            "box_set r5, r5",
            vec![Li(Loc(0), 2), Instr::Box(Loc(5), Loc(0)), BoxSet(Loc(5), Loc(5)), BoxGet(Loc(5), Loc(5))],
        ),
        ("sub r5, r6, r5", vec![Li(Loc(5), 3), Li(Loc(6), 10), Bin(BinOp::Sub, Loc(5), Loc(6), Loc(5))]),
        ("sub r5, r5, r6", vec![Li(Loc(5), 10), Li(Loc(6), 3), Bin(BinOp::Sub, Loc(5), Loc(5), Loc(6))]),
    ];
    forms
        .into_iter()
        .map(|(name, body)| {
            // No form names r5 more than six times, so rr, named seven times, takes the one tape of its own
            // at 2; r4 makes a third register, so r5 shares there, a cell from home.
            let mut code = vec![Li(Rr, 0); 6];
            code.push(Li(Loc(4), 0));
            code.extend(body);
            code.extend([Mov(Rr, Loc(5)), Halt]);
            (name.to_string(), prog(code, &[]))
        })
        .collect()
}

#[test]
fn aliased_operands_on_the_shared_tape() {
    let mut wrong = Vec::new();
    for (name, p) in aliased_programs() {
        for n in [1, 2] {
            let tapes = lower(&p, n).unwrap().machine.tapes;
            let shared = tapes.iter().any(|t| matches!(t, TapeRole::Shared(regs) if regs.contains(&Loc(5))));
            assert!(shared, "{name} at {n}: r5 is not on the shared tape: {tapes:?}");
            wrong.extend(apart_from_rxm(&format!("{name} at {n}"), &p, RegTapes::Count(n)));
        }
    }
    assert_none(wrong);
}

/// `outcome` reads rr's own cell on the shared tape, not the cell under the head.
#[test]
fn rr_on_the_shared_tape_is_the_result() {
    let code = vec![Li(Loc(0), 7), Li(Loc(1), 5), Bin(BinOp::Add, Rr, Loc(0), Loc(1)), Li(Loc(1), 0), Halt];
    let p = prog(code, &[]);
    let lowered = lower(&p, 1).unwrap();
    assert_eq!(lowered.machine.tapes[0], TapeRole::Shared(vec![Rr, Loc(0), Loc(1)]));
    let end = simulate(&lowered.machine, CAPS, &mut |_| {});
    assert_ne!(end.tapes[0].head(), 0, "the head ends on rr's cell, so this cannot tell the two apart");
    assert_none(apart_from_rxm("rr on the shared tape", &p, RegTapes::Count(1)).into_iter().collect());
}

#[test]
fn map_fold_as_built_shares_a_tape() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/examples/map-fold.rxml");
    let src = fs::read_to_string(&path).unwrap();
    let core = redextape_core::analyze_in(Language::Ml, &src).core.unwrap();
    let p = lower_program_as(&core, RxmForm::AsBuilt).unwrap();
    let mut named: BTreeSet<String> = p.code.iter().flat_map(operands).map(|r| format!("{r:?}")).collect();
    named.insert(format!("{Rr:?}"));
    assert!(named.len() > MAX_REG_TAPES, "map-fold as built names {} registers, within the cap", named.len());
    let machine = lower_auto(&p, OptConfig::default()).machine;
    assert!(lower(&p, MAX_TAPES).unwrap().machine == machine, "a count past the cap lowers as the cap does");
    let placed: usize = machine
        .tapes
        .iter()
        .map(|t| match t {
            TapeRole::Reg(_) => 1,
            TapeRole::Shared(regs) => regs.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(placed, named.len(), "every register has a place");
    assert_eq!(machine.validate(), Vec::<String>::new());
    let reference = redextape_core::run_in(Language::Ml, &src).unwrap();
    let RxmRun::Ran(want) = run_rxm(&p, RXM_CAPS) else { panic!("map-fold faults in rxm") };
    let full = match run_symbolic(&core, RxmForm::AsBuilt, RegTapes::Auto, CAPS).unwrap() {
        SymbolicRun::Ran { outcome, steps } => {
            assert_eq!(outcome, want);
            assert_eq!(decode_rxm_reason(&outcome, &reference).ok(), Some(reference));
            steps
        }
        other => panic!("{other:?}"),
    };
    match run_in(&p, RegTapes::Auto, FrameMode::LiveLocs, CAPS) {
        SymbolicRun::Ran { outcome, steps } => {
            assert_eq!(outcome, want);
            assert!(steps < full, "live-`Loc` frames take {steps} steps and full-bank ones {full}");
        }
        other => panic!("{other:?}"),
    }
}

/// `main` keeps `r0` and `r2` over its call of `g`, which keeps `r1` over its call of `f`, and `f` ends
/// with `end`.
fn nested_calls(end: Instr) -> Program {
    let code = vec![
        Li(Loc(0), 4),
        Li(Loc(1), 5),
        Li(Loc(2), 6),
        Mov(Arg(0), Loc(1)),
        Call("g".into()),
        Bin(BinOp::Add, Rr, Rr, Loc(0)),
        Bin(BinOp::Add, Rr, Rr, Loc(2)),
        Halt,
        Mov(Loc(1), Arg(0)),
        Li(Loc(0), 8),
        Mov(Arg(0), Loc(0)),
        Call("f".into()),
        Bin(BinOp::Add, Rr, Rr, Loc(1)),
        Ret,
        Mov(Rr, Arg(0)),
        end,
    ];
    prog(code, &[("g", 8), ("f", 14)])
}

/// A full-bank frame is the call's ordinal and then every `Loc`; a live-`Loc` frame is the `Loc`s read
/// after the call and then its ordinal. Both are read off STACK where `f` faults inside two calls. Where
/// `f` returns, each `Loc` a frame leaves out saves its push and its pop.
#[test]
fn a_live_loc_frame_holds_what_the_call_site_reads_after_it() {
    let stopped = nested_calls(Fail("stop".into()));
    let stack = |n: usize, mode: FrameMode| {
        let machine = lower_with(&stopped, n, mode).unwrap().machine;
        let tape = machine.tapes.iter().position(|t| *t == TapeRole::Stack).unwrap();
        let end = simulate(&machine, FAULT_CAPS, &mut |_| {});
        assert_eq!(end.status, TmStatus::HitCap);
        let cells = &end.tapes[tape];
        (0..cells.head()).map(|k| cells.cell(k).word().unwrap()).collect::<Vec<u64>>()
    };
    for n in 1..=auto(&stopped, OptConfig::default()) {
        assert_eq!(stack(n, FrameMode::FullBank), [0, 4, 5, 6, 1, 8, 5, 6], "at {n}");
        assert_eq!(stack(n, FrameMode::LiveLocs), [4, 6, 0, 5, 1], "at {n}");
    }
    let returns = nested_calls(Ret);
    let steps = FRAMES.map(|mode| match run_in(&returns, RegTapes::Auto, mode, CAPS) {
        SymbolicRun::Ran { outcome, steps } => {
            assert_eq!(outcome.result, 23, "{mode:?}");
            steps
        }
        other => panic!("{mode:?}: {other:?}"),
    });
    let left_out = (3 - 2) + (3 - 1);
    assert_eq!(steps[0] - steps[1], 2 * left_out, "{steps:?}");
}

/// Where every call keeps every `Loc`, per-site restores would only repeat the shared one, so the frames
/// are full-bank ones.
#[test]
fn live_frames_that_save_every_loc_are_full_bank_frames() {
    let code =
        vec![Li(Loc(0), 4), Call("f".into()), Call("f".into()), Bin(BinOp::Add, Rr, Rr, Loc(0)), Halt, Li(Rr, 1), Ret];
    let p = prog(code, &[("f", 5)]);
    for n in 1..=auto(&p, OptConfig::default()) {
        assert_eq!(lower_with(&p, n, FrameMode::LiveLocs), lower(&p, n), "at {n}");
    }
}

/// `calls` calls that each keep all but one of 57 `Loc`s, so with `rr` each register has a tape of its
/// own. Full-bank frames build one restore and live-`Loc` frames one a call, so 9,000 calls fit under
/// `MAX_MACHINE_STATES` only with full-bank frames, and the machine is that one rather than none.
#[test]
fn live_frames_fall_back_at_the_state_ceiling() {
    let locs = 57;
    let calls_keeping_all_but_one = |calls: usize| {
        let mut code: Vec<Instr> = (0..locs).map(|k| Li(Loc(k), 1)).collect();
        code.extend(std::iter::repeat_n(Call("f".into()), calls));
        code.extend((1..locs - 1).map(|k| Bin(BinOp::Add, Loc(0), Loc(0), Loc(k))));
        code.extend([Mov(Rr, Loc(0)), Halt, Li(Rr, 0), Ret]);
        let f = code.len() - 2;
        prog(code, &[("f", f)])
    };
    let fits = calls_keeping_all_but_one(9);
    assert_eq!(auto(&fits, OptConfig::default()), MAX_REG_TAPES);
    let live = lower_with(&fits, MAX_REG_TAPES, FrameMode::LiveLocs);
    assert!(live != lower(&fits, MAX_REG_TAPES), "at 9 calls the frames are live-`Loc`");
    let over = calls_keeping_all_but_one(9_000);
    let full = lower(&over, MAX_REG_TAPES);
    assert!(full.is_some(), "full-bank frames fit under the ceiling");
    assert!(lower_with(&over, MAX_REG_TAPES, FrameMode::LiveLocs) == full, "live-`Loc` frames must fall back");
}
