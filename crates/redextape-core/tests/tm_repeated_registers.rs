//! The tape machines agree with `run_rxm` when an instruction's destination repeats one of its operands.
//!
//! `lower_rxm` gives every operand a fresh register, so no program lowered from source has this shape;
//! these programs are built by hand, as an optimizer would write them. Some gadgets write `rd` before
//! they have finished reading `ra` and `rb`, and `lower_tm` runs those into a spare REG field and copies
//! it to `rd` (`lower_tm::writes_through_spare`). Every instruction is tried over every choice of its
//! registers from `rr`, `r0`, `r1` and `a0`, on every machine kind, and ALL FOUR registers are
//! compared, not only `rr`, together with the heap and every box a later instruction reads back.
//!
//! What counts as agreement, per run: a value too big for the width a char machine ran at is
//! `Overflow`, and so is a signed overflow in `run_rxm` on the symbolic machine, which has no width;
//! otherwise a fault in `run_rxm` is `HitCap` on the tape (a fault spins); otherwise every compared
//! register and the heap are equal.

// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use proptest::prelude::*;
use redextape_core::core::BinOp;
use redextape_core::tm::symbolic::{
    Machine, RegTapes, SymbolicRun, Tape, TapeRole, lower_for, outcome, resolve_reg_tapes, run_symbolic_program,
    simulate,
};
use redextape_core::tm::{
    DEFAULT_CAPS, EncodingKind, HEAP, Instr, MAX_FIELD_WIDTH, MachineKind, OptConfig, Program, REG, Reg, RxmRun,
    TmCaps, TmRun, TmStatus, lower_tm_guarded, lower_tm_mapped, n_slots_of, parse_tm_full, print_instr, print_tm_with,
    run_rxm, run_tm_described_program, run_tm_described_program_at,
};
use redextape_core::trace::{RxmCursor, RxmStatus, WordTag};
use redextape_core::ty::Ty;

const RR: Reg = Reg::Rr;
const R0: Reg = Reg::Loc(0);
const R1: Reg = Reg::Loc(1);
const A0: Reg = Reg::Arg(0);

/// The registers every shape is drawn from: the result, two locals and an argument, so each of the
/// three banks on the tape (field 0, the `r`s, the `a`s) takes part.
const REGS: [Reg; 4] = [RR, R0, R1, A0];

/// Operand values, `ra`'s first: unequal both ways, equal, a zero first operand, a zero second one.
const PAIRS: [(u64, u64); 5] = [(3, 2), (2, 3), (3, 3), (0, 2), (7, 0)];

/// The pair also run at the narrowest and the widest pinned widths.
const EDGE_PAIR: (u64, u64) = (3, 2);

/// Enough at the fitted width and at 16, and it keeps the zero divisors, which spin to it, cheap.
const STEPS: u64 = 40_000;

/// At 64 cells: binary `div` there takes about 65,000 steps. Only `EDGE_PAIR` runs at 64, and it divides
/// by 2 and reads cells and boxes that exist, so nothing spins to this cap.
const WIDE_STEPS: u64 = 200_000;

const BIN_OPS: [BinOp; 11] = [
    BinOp::Add,
    BinOp::Sub,
    BinOp::Mul,
    BinOp::Div,
    BinOp::Mod,
    BinOp::Eq,
    BinOp::Ne,
    BinOp::Lt,
    BinOp::Le,
    BinOp::Gt,
    BinOp::Ge,
];

const ALL_BIN_OPS: [BinOp; 22] = [
    BinOp::Add,
    BinOp::Sub,
    BinOp::Mul,
    BinOp::Div,
    BinOp::Mod,
    BinOp::Eq,
    BinOp::Ne,
    BinOp::Lt,
    BinOp::Le,
    BinOp::Gt,
    BinOp::Ge,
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

const fn zigzag_encode(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)).cast_unsigned()
}

const fn zigzag_encode_i128(v: i128) -> u128 {
    ((v << 1) ^ (v >> 127)).cast_unsigned()
}

/// What one run reports, in a form both sides can be put in.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Seen {
    /// The compared registers, in the order asked for, and the heap's cells in address order.
    Ran {
        regs: Vec<u64>,
        heap: Vec<(u64, u64)>,
    },
    Overflow,
    HitCap,
}

/// What `run_rxm` says of `body` (with a `halt` appended), read so it can be held against a machine.
struct Rxm {
    /// The compared registers as a char machine's fields hold them, a signed one ZigZag encoded. `None` when
    /// the program faults.
    regs: Option<Vec<u64>>,
    /// The same registers as rxm holds them, a signed one in two's complement, as the symbolic machine's cells
    /// do. Empty when the program faults.
    words: Vec<u64>,
    heap: Vec<(u64, u64)>,
    /// The largest word any register held (or exact `add`/`mul`/signed result before `u64` saturation)
    /// at any step: what decides whether the program fits a width. Every value a machine stores — a
    /// literal, a result, a cell or box pointer, a word copied to the heap or a box — passes through a
    /// register, so the registers bound them all; keeping `u128` lets an overflowing op reach `>= 2^64`
    /// so `fits` predicts `Overflow` at width 64 too.
    max_word: u128,
    /// `(a, b)` operands of executed non-zero-divisor `IMod` instructions: `Binary` overflows on
    /// `(-2^(w-1)) % (-1)` at every width `w <= 64`.
    imod_ops: Vec<(i64, i64)>,
    /// Whether it faulted with "integer overflow", the one fault that ends the symbolic machine in
    /// `Overflow`.
    overflowed: bool,
}

fn with_halt(body: &[Instr]) -> Program {
    let mut code = body.to_vec();
    code.push(Instr::Halt);
    Program { code, labels: Vec::new() }
}

fn reg_in(cursor: &RxmCursor<Program>, r: Reg) -> u64 {
    match r {
        Reg::Rr => cursor.rr(),
        Reg::Loc(k) => cursor.locals().get(k as usize).copied().unwrap_or(0),
        Reg::Arg(k) => cursor.args().get(k as usize).copied().unwrap_or(0),
    }
}

fn tag_in(cursor: &RxmCursor<Program>, r: Reg) -> WordTag {
    match r {
        Reg::Rr => cursor.rr_tag(),
        Reg::Loc(k) => cursor.local_tags().get(k as usize).copied().unwrap_or_default(),
        Reg::Arg(k) => cursor.arg_tags().get(k as usize).copied().unwrap_or_default(),
    }
}

/// `run_rxm` returns only `rr`, so each register is read by a run of its own that ends with a `mov` of
/// it into `rr`. A `halt` or `ret` inside `body` (a `ret` with no caller ends the run as `halt` does)
/// jumps to that `mov` instead, so the register is read wherever the run ends.
fn rxm_of(body: &[Instr], observe: &[Reg]) -> Rxm {
    let mut cursor = RxmCursor::new(with_halt(body), DEFAULT_CAPS);
    let mut max_word: u128 = 0;
    let mut imod_ops = Vec::new();
    loop {
        let exact = match body.get(cursor.pc()) {
            Some(Instr::Bin(BinOp::Add, _, ra, rb)) => {
                Some(u128::from(reg_in(&cursor, *ra)) + u128::from(reg_in(&cursor, *rb)))
            }
            Some(Instr::Bin(BinOp::Mul, _, ra, rb)) => {
                Some(u128::from(reg_in(&cursor, *ra)) * u128::from(reg_in(&cursor, *rb)))
            }
            Some(Instr::Bin(BinOp::IAdd, _, ra, rb)) => {
                let a = i128::from(reg_in(&cursor, *ra).cast_signed());
                let b = i128::from(reg_in(&cursor, *rb).cast_signed());
                Some(zigzag_encode_i128(a + b))
            }
            Some(Instr::Bin(BinOp::ISub, _, ra, rb)) => {
                let a = i128::from(reg_in(&cursor, *ra).cast_signed());
                let b = i128::from(reg_in(&cursor, *rb).cast_signed());
                Some(zigzag_encode_i128(a - b))
            }
            Some(Instr::Bin(BinOp::IMul, _, ra, rb)) => {
                let a = i128::from(reg_in(&cursor, *ra).cast_signed());
                let b = i128::from(reg_in(&cursor, *rb).cast_signed());
                Some(zigzag_encode_i128(a * b))
            }
            Some(Instr::Bin(BinOp::IDiv, _, ra, rb)) => {
                let b = reg_in(&cursor, *rb).cast_signed();
                (b != 0).then(|| {
                    let a = i128::from(reg_in(&cursor, *ra).cast_signed());
                    zigzag_encode_i128(a / i128::from(b))
                })
            }
            Some(Instr::Bin(BinOp::IMod, _, ra, rb)) => {
                let (a, b) = (reg_in(&cursor, *ra).cast_signed(), reg_in(&cursor, *rb).cast_signed());
                if b != 0 {
                    imod_ops.push((a, b));
                    Some(zigzag_encode_i128(i128::from(a) % i128::from(b)))
                } else {
                    None
                }
            }
            Some(Instr::NatToInt(_, rs)) => Some(zigzag_encode_i128(i128::from(reg_in(&cursor, *rs)))),
            _ => None,
        };
        if let Some(w) = exact {
            max_word = max_word.max(w);
        }
        if cursor.next().is_none() {
            break;
        }
        if exact.is_none()
            && let Some(r) = cursor.wrote()
        {
            let raw = reg_in(&cursor, r);
            let word = if tag_in(&cursor, r) == WordTag::Signed {
                u128::from(zigzag_encode(raw.cast_signed()))
            } else {
                u128::from(raw)
            };
            max_word = max_word.max(word);
        }
    }
    let halted = cursor.status() == Some(&RxmStatus::Halted);
    let overflowed = matches!(cursor.status(), Some(RxmStatus::Faulted(why)) if why == "integer overflow");
    let mut regs = Vec::new();
    let mut words = Vec::new();
    let mut heap = Vec::new();
    let end = "$end".to_string();
    for &r in observe {
        let mut code: Vec<Instr> = body
            .iter()
            .map(|i| match i {
                Instr::Halt | Instr::Ret => Instr::Jmp(end.clone()),
                other => other.clone(),
            })
            .collect();
        code.push(Instr::Mov(RR, r));
        code.push(Instr::Halt);
        match run_rxm(&Program { code, labels: vec![(end.clone(), body.len())] }, DEFAULT_CAPS) {
            RxmRun::Ran(out) => {
                let val = if halted && tag_in(&cursor, r) == WordTag::Signed {
                    zigzag_encode(out.result.cast_signed())
                } else {
                    out.result
                };
                regs.push(val);
                words.push(out.result);
                heap = out.heap;
            }
            RxmRun::Fault(_) => {
                return Rxm { regs: None, words: Vec::new(), heap: Vec::new(), max_word, imod_ops, overflowed };
            }
            RxmRun::HitCap => panic!("run_rxm capped on a straight-line program"),
        }
    }
    Rxm { regs: Some(regs), words, heap, max_word, imod_ops, overflowed }
}

/// Whether `word` fits a field `width` cells wide: unary holds `0..width`, binary `0..2^width`. The
/// symbolic machine has no field, so it runs at no width and every word fits.
fn fits(kind: MachineKind, width: Option<usize>, word: u128) -> bool {
    match (kind, width) {
        (MachineKind::Unary, Some(width)) => word < width as u128,
        (MachineKind::Binary, Some(width)) => width >= 128 || word < 1u128 << width,
        (MachineKind::Symbolic, None) => true,
        (kind, width) => panic!("{kind:?} ran at width {width:?}"),
    }
}

/// The `EncodingKind` of a char machine's kind.
fn char_encoding(kind: MachineKind) -> EncodingKind {
    kind.encoding().unwrap_or_else(|| panic!("{kind:?} is not a char machine"))
}

/// Where a run happens: a char machine at a field width (`None`: the fitted one), or the symbolic
/// machine, which has no width, with its register tapes.
#[derive(Clone, Copy, Debug)]
enum At {
    Width(Option<usize>),
    Tapes(RegTapes),
}

/// The register tapes the symbolic machine runs every program here with. `Auto` gives each register a
/// tape of its own, whose head never moves; `Count(1)` puts every register on the shared tape, and
/// `Count(2)` gives the busiest its own tape and shares the rest, so aliased operands are also read and
/// written by a head that walks between their cells.
const SYMBOLIC_TAPES: [RegTapes; 3] = [RegTapes::Auto, RegTapes::Count(1), RegTapes::Count(2)];

/// Where a failure says the run happened: a char machine's width, fitted or pinned, or the symbolic
/// machine's register tapes.
fn at_label(at: At, width: Option<usize>) -> String {
    match (at, width) {
        (At::Width(None), Some(width)) => format!(" at width {width} (fitted)"),
        (At::Width(Some(_)), Some(width)) => format!(" at width {width} (pinned)"),
        (At::Tapes(tapes), None) => format!(" with register tapes {tapes:?}"),
        (at, width) => format!(" {at:?}, run at width {width:?}"),
    }
}

/// What the machine must report at `width`, or at none on the symbolic machine, given what `run_rxm`
/// said.
fn expected(rxm: &Rxm, kind: MachineKind, width: Option<usize>) -> Seen {
    let binary_imod_min = kind == MachineKind::Binary
        && width.is_some_and(|w| {
            (1..=64).contains(&w) && rxm.imod_ops.iter().any(|&(a, b)| b == -1 && i128::from(a) == -(1i128 << (w - 1)))
        });
    let signed_overflow = kind == MachineKind::Symbolic && rxm.overflowed;
    if !fits(kind, width, rxm.max_word) || binary_imod_min || signed_overflow {
        return Seen::Overflow;
    }
    match &rxm.regs {
        None => Seen::HitCap,
        Some(_) if kind == MachineKind::Symbolic => Seen::Ran { regs: rxm.words.clone(), heap: rxm.heap.clone() },
        Some(regs) => Seen::Ran { regs: regs.clone(), heap: rxm.heap.clone() },
    }
}

/// The REG field of `r` in `prog`, laid out as the tape says: `rr` is field 0, then the `r`s, then the
/// `a`s. Written here rather than asked of the compiler, so a layout that moved would fail to decode.
fn field_of(prog: &Program, r: Reg) -> u32 {
    let n_loc = prog
        .code
        .iter()
        .flat_map(regs_of)
        .filter_map(|r| if let Reg::Loc(k) = r { Some(k + 1) } else { None })
        .max()
        .unwrap_or(0);
    match r {
        Reg::Rr => 0,
        Reg::Loc(k) => 1 + k,
        Reg::Arg(k) => 1 + n_loc + k,
    }
}

fn regs_of(i: &Instr) -> Vec<Reg> {
    match i {
        Instr::Li(r, _) | Instr::LiInt(r, _) | Instr::Nil(r) | Instr::Jz(r, _) => vec![*r],
        Instr::Mov(a, b)
        | Instr::NatToInt(a, b)
        | Instr::IntToNat(a, b)
        | Instr::Head(a, b)
        | Instr::Tail(a, b)
        | Instr::IsEmpty(a, b)
        | Instr::Box(a, b)
        | Instr::BoxGet(a, b)
        | Instr::BoxSet(a, b) => vec![*a, *b],
        Instr::Bin(_, a, b, c) | Instr::Cons(a, b, c) => vec![*a, *b, *c],
        Instr::Jmp(_) | Instr::Call(_) | Instr::Ret | Instr::Halt | Instr::Fail(_) => vec![],
    }
}

/// The word in `r`'s cell at the end of a run of `m`, where `Machine::reg_cell` puts it. The word and not
/// the cell's sign, because a machine has one spelling for a literal: a signed one from 0 up is written as a
/// natural, where rxm tags its register signed. Read here because `outcome` reads only `rr`.
fn symbolic_reg(m: &Machine, tapes: &[Tape], r: Reg) -> Option<u64> {
    let (t, k) = m.reg_cell(r)?;
    tapes[t].cell(k).word()
}

/// Run `prog` on `kind`'s machine `at` a width or with register tapes, reading `observe` off the
/// registers and the heap off HEAP. Returns the width it ran at too, or `None` on the symbolic machine,
/// which has none.
fn tm_of(prog: &Program, kind: MachineKind, at: At, steps: u64, observe: &[Reg]) -> (Seen, Option<usize>) {
    let caps = TmCaps { steps, cells: 1_000_000 };
    let (kind, width) = match (kind, at) {
        (MachineKind::Unary | MachineKind::Binary, At::Width(width)) => (char_encoding(kind), width),
        (MachineKind::Symbolic, At::Tapes(ask)) => {
            let lowering = lower_for(prog, OptConfig::default(), ask)
                .unwrap_or_else(|e| panic!("{ask:?}: {e}"))
                .unwrap_or_else(|| panic!("refused: too large\n{}", listing(prog)));
            assert_eq!(lowering.machine.validate(), Vec::<String>::new(), "{}", listing(prog));
            // Every program here names at least the four `REGS`, so a count below that shares a tape.
            let own = lowering.machine.tapes.iter().filter(|t| matches!(t, TapeRole::Reg(_))).count();
            let shared = lowering.machine.tapes.iter().any(|t| matches!(t, TapeRole::Shared(_)));
            let want = match ask {
                RegTapes::Auto => (false, own),
                RegTapes::Count(n) => (true, n - 1),
            };
            assert_eq!((shared, own), want, "{ask:?}: (shared, own tapes)\n{}", listing(prog));
            let end = simulate(&lowering.machine, caps, &mut |_| {});
            let seen = match end.status {
                TmStatus::Halted if lowering.machine.is_overflow(end.state) => Seen::Overflow,
                TmStatus::Halted => {
                    let regs = observe
                        .iter()
                        .map(|&r| {
                            symbolic_reg(&lowering.machine, &end.tapes, r)
                                .unwrap_or_else(|| panic!("no number in the cell of {r:?}\n{}", listing(prog)))
                        })
                        .collect();
                    Seen::Ran { regs, heap: outcome(&lowering.machine, &end.tapes).heap }
                }
                TmStatus::HitCap => Seen::HitCap,
            };
            return (seen, None);
        }
        (kind, at) => panic!("{kind:?} does not run {at:?}"),
    };
    let described = match width {
        None => run_tm_described_program(prog, kind, Ty::Nat, caps),
        Some(w) => run_tm_described_program_at(prog, kind, Ty::Nat, caps, w),
    }
    .unwrap_or_else(|e| panic!("refused: {e:?}\n{}", listing(prog)));
    let ran_at = described.header.width;
    let enc = kind.at(ran_at);
    let seen = match described.run {
        TmRun::Ran { tapes } => {
            let (reg, _) = tapes[REG].snapshot();
            let regs = observe
                .iter()
                .map(|&r| {
                    enc.decode_nat(&reg, field_of(prog, r))
                        .unwrap_or_else(|| panic!("field of {r:?} does not decode\n{}", listing(prog)))
                })
                .collect();
            let (heap, _) = tapes[HEAP].snapshot();
            Seen::Ran { regs, heap: enc.parse_heap_cells(&heap) }
        }
        TmRun::Overflow => Seen::Overflow,
        TmRun::HitCap => Seen::HitCap,
        other => panic!("unexpected {other:?}\n{}", listing(prog)),
    };
    (seen, Some(ran_at))
}

fn listing(prog: &Program) -> String {
    prog.code.iter().map(|i| print_instr(i).replace('\t', " ")).collect::<Vec<_>>().join("; ")
}

/// Hold `kind`'s machine to `run_rxm` on `body` at one width or with one count of register tapes.
fn check_at(body: &[Instr], observe: &[Reg], rxm: &Rxm, kind: MachineKind, at: At, steps: u64) {
    let prog = with_halt(body);
    let (seen, ran_at) = tm_of(&prog, kind, at, steps, observe);
    let want = expected(rxm, kind, ran_at);
    assert_eq!(seen, want, "{kind:?}{}: registers {observe:?}\n  {}", at_label(at, ran_at), listing(&prog));
}

/// Where `kind`'s machine runs each program: the char machines at the fitted width and at 16, and at 4
/// and 64 too when `edge` is set, and the symbolic machine, which has no width, with each of
/// `SYMBOLIC_TAPES`. Each place comes with its step cap; the fitted width takes `fitted_steps`.
fn places(kind: MachineKind, edge: bool, fitted_steps: u64) -> Vec<(At, u64)> {
    match kind {
        MachineKind::Unary | MachineKind::Binary => {
            let mut at = vec![(At::Width(None), fitted_steps), (At::Width(Some(16)), STEPS)];
            if edge {
                at.extend([(At::Width(Some(4)), STEPS), (At::Width(Some(MAX_FIELD_WIDTH)), WIDE_STEPS)]);
            }
            at
        }
        MachineKind::Symbolic => SYMBOLIC_TAPES.iter().map(|&tapes| (At::Tapes(tapes), STEPS)).collect(),
    }
}

/// Hold every machine to `run_rxm` on `body`, everywhere `places` puts it.
fn check(body: &[Instr], observe: &[Reg], edge: bool) {
    let rxm = rxm_of(body, observe);
    let fitted_steps = if rxm.max_word >= (1u128 << 32) { WIDE_STEPS } else { STEPS };
    for &kind in MachineKind::ALL {
        for (at, steps) in places(kind, edge, fitted_steps) {
            check_at(body, observe, &rxm, kind, at, steps);
        }
    }
}

/// Every register holds 1, then `ra` takes `x` and `rb` takes `y` (so `y` when they are the same).
fn operands(ra: Reg, x: u64, rb: Reg, y: u64) -> Vec<Instr> {
    let mut body: Vec<Instr> = REGS.iter().map(|&r| Instr::Li(r, 1)).collect();
    body.push(Instr::Li(ra, x));
    body.push(Instr::Li(rb, y));
    body
}

fn every_triple() -> impl Iterator<Item = (Reg, Reg, Reg)> {
    REGS.iter().flat_map(|&d| REGS.iter().flat_map(move |&a| REGS.iter().map(move |&b| (d, a, b))))
}

fn every_pair() -> impl Iterator<Item = (Reg, Reg)> {
    REGS.iter().flat_map(|&d| REGS.iter().map(move |&s| (d, s)))
}

/// `op rd, ra, rb` over all 64 register choices and every value pair.
fn bin_op_matches_rxm(op: BinOp) {
    for (rd, ra, rb) in every_triple() {
        for (x, y) in PAIRS {
            let mut body = operands(ra, x, rb, y);
            body.push(Instr::Bin(op, rd, ra, rb));
            check(&body, &REGS, (x, y) == EDGE_PAIR);
        }
    }
}

#[test]
fn repeated_registers_match_rxm_add() {
    bin_op_matches_rxm(BinOp::Add);
}

#[test]
fn repeated_registers_match_rxm_sub() {
    bin_op_matches_rxm(BinOp::Sub);
}

#[test]
fn repeated_registers_match_rxm_mul() {
    bin_op_matches_rxm(BinOp::Mul);
}

#[test]
fn repeated_registers_match_rxm_div() {
    bin_op_matches_rxm(BinOp::Div);
}

#[test]
fn repeated_registers_match_rxm_mod() {
    bin_op_matches_rxm(BinOp::Mod);
}

#[test]
fn repeated_registers_match_rxm_eq() {
    bin_op_matches_rxm(BinOp::Eq);
}

#[test]
fn repeated_registers_match_rxm_ne() {
    bin_op_matches_rxm(BinOp::Ne);
}

#[test]
fn repeated_registers_match_rxm_lt() {
    bin_op_matches_rxm(BinOp::Lt);
}

#[test]
fn repeated_registers_match_rxm_le() {
    bin_op_matches_rxm(BinOp::Le);
}

#[test]
fn repeated_registers_match_rxm_gt() {
    bin_op_matches_rxm(BinOp::Gt);
}

#[test]
fn repeated_registers_match_rxm_ge() {
    bin_op_matches_rxm(BinOp::Ge);
}

const SIGNED_EDGE_PAIR: (i64, i64) = (-3, 2);
const SIGNED_PAIRS: [(i64, i64); 7] = [(-3, 2), (2, -3), (-3, -2), (0, -2), (-5, 0), (-8, -1), (i64::MIN, -1)];

fn signed_operands(ra: Reg, x: i64, rb: Reg, y: i64) -> Vec<Instr> {
    let mut body: Vec<Instr> = REGS.iter().map(|&r| Instr::LiInt(r, 1)).collect();
    body.push(Instr::LiInt(ra, x));
    body.push(Instr::LiInt(rb, y));
    body
}

fn signed_bin_op_matches_rxm(op: BinOp, pairs: &[(i64, i64)]) {
    for (rd, ra, rb) in every_triple() {
        for &(x, y) in pairs {
            let mut body = signed_operands(ra, x, rb, y);
            body.push(Instr::Bin(op, rd, ra, rb));
            let edge = (x, y) == SIGNED_EDGE_PAIR || x == i64::MIN || x == i64::MAX || (x, y) == (-8, -1);
            check(&body, &REGS, edge);
        }
    }
}

#[test]
fn signed_iadd_matches_rxm() {
    signed_bin_op_matches_rxm(BinOp::IAdd, &SIGNED_PAIRS);
}

#[test]
fn signed_isub_matches_rxm() {
    const SUB_PAIRS: [(i64, i64); 7] = [(-3, 2), (2, -3), (-3, -2), (0, -2), (-5, 0), (-8, -1), (i64::MIN, 1)];
    signed_bin_op_matches_rxm(BinOp::ISub, &SUB_PAIRS);
}

#[test]
fn signed_imul_matches_rxm() {
    signed_bin_op_matches_rxm(BinOp::IMul, &SIGNED_PAIRS);
}

#[test]
fn signed_idiv_matches_rxm() {
    signed_bin_op_matches_rxm(BinOp::IDiv, &SIGNED_PAIRS);
}

#[test]
fn signed_imod_matches_rxm() {
    signed_bin_op_matches_rxm(BinOp::IMod, &SIGNED_PAIRS);
}

#[test]
fn signed_comparisons_match_rxm() {
    const CMP_PAIRS: [(i64, i64); 7] = [(-3, 2), (2, -3), (-3, -3), (-3, -2), (0, -2), (8, -9), (i64::MIN, i64::MAX)];
    for op in [BinOp::IEq, BinOp::INe, BinOp::ILt, BinOp::ILe, BinOp::IGt, BinOp::IGe] {
        signed_bin_op_matches_rxm(op, &CMP_PAIRS);
    }
}

#[test]
fn signed_conversions_match_rxm() {
    let nat_inputs: [u64; 6] = [0, 1, 2, 7, 8, i64::MAX as u64 + 1];
    let int_inputs: [i64; 7] = [0, 1, 7, -1, -8, -9, i64::MIN];
    for (rd, rs) in every_pair() {
        for &n in &nat_inputs {
            let mut body: Vec<Instr> = REGS.iter().map(|&r| Instr::Li(r, 1)).collect();
            body.push(Instr::Li(rd, 2));
            body.push(Instr::Li(rs, n));
            body.push(Instr::NatToInt(rd, rs));
            check(&body, &REGS, n == 2 || n > i64::MAX as u64);
        }
        for &v in &int_inputs {
            let mut body: Vec<Instr> = REGS.iter().map(|&r| Instr::LiInt(r, -1)).collect();
            body.push(Instr::LiInt(rd, -2));
            body.push(Instr::LiInt(rs, v));
            body.push(Instr::IntToNat(rd, rs));
            check(&body, &REGS, v == 7 || v == i64::MIN);
        }
    }
}

/// `mov rd, rs` over all 16 choices: the identity when they are the same.
#[test]
fn repeated_registers_match_rxm_mov() {
    for (rd, rs) in every_pair() {
        for (x, y) in PAIRS {
            let mut body = operands(rs, x, rd, y);
            body.push(Instr::Mov(rd, rs));
            check(&body, &REGS, (x, y) == EDGE_PAIR);
        }
    }
}

/// `cons`, `head`, `tail` and `is_empty` over every register choice, on a heap of three cells built
/// first in other registers: pointer 3 is `[7, 8, 9]`, 2 is `[8, 9]`, 0 is `nil` and 7 dangles. One
/// more cell is consed after the instruction and its head read back, so a gadget that left the HEAP
/// tape out of place shows in a later operation, and the whole heap is compared.
#[test]
fn repeated_registers_match_rxm_lists() {
    let (r2, r3, r4, r5) = (Reg::Loc(2), Reg::Loc(3), Reg::Loc(4), Reg::Loc(5));
    let heap = [
        Instr::Nil(r2),
        Instr::Li(r3, 9),
        Instr::Cons(r4, r3, r2),
        Instr::Li(r3, 8),
        Instr::Cons(r2, r3, r4),
        Instr::Li(r3, 7),
        Instr::Cons(r4, r3, r2),
    ];
    let after = [Instr::Li(r3, 6), Instr::Cons(r2, r3, r4), Instr::Head(r5, r2)];
    let observe = [RR, R0, R1, A0, r5];
    let mut shapes: Vec<(Instr, Reg, Reg)> = Vec::new();
    for (rd, rh, rt) in every_triple() {
        shapes.push((Instr::Cons(rd, rh, rt), rh, rt));
    }
    for (rd, rl) in every_pair() {
        // `rl` takes the second value of the pair, so the first lands in `rd` when they differ.
        shapes.push((Instr::Head(rd, rl), rd, rl));
        shapes.push((Instr::Tail(rd, rl), rd, rl));
        shapes.push((Instr::IsEmpty(rd, rl), rd, rl));
    }
    for (instr, ra, rb) in shapes {
        for (x, y) in PAIRS {
            let mut body = heap.to_vec();
            body.extend(operands(ra, x, rb, y));
            body.push(instr.clone());
            body.extend(after.iter().cloned());
            check(&body, &observe, (x, y) == EDGE_PAIR);
        }
    }
}

/// `box`, `box_get` and `box_set` over every register choice. Three boxes holding 5, 6 and 7 are made
/// first, in other registers; then the instruction runs, one more box is made, and every box is read
/// back. `box_get` with `rd = rb` reads the right value but leaves the BOX head away from its origin,
/// so only a LATER box operation shows it — which is why every box is read back afterwards.
#[test]
fn repeated_registers_match_rxm_boxes() {
    let (r2, r3) = (Reg::Loc(2), Reg::Loc(3));
    let reads: Vec<Reg> = (4..9).map(Reg::Loc).collect();
    let made = [
        Instr::Li(r2, 5),
        Instr::Box(r3, r2),
        Instr::Li(r2, 6),
        Instr::Box(r3, r2),
        Instr::Li(r2, 7),
        Instr::Box(r3, r2),
    ];
    let mut shapes: Vec<(Instr, Reg, Reg, u64)> = Vec::new();
    for (rd, rs) in every_pair() {
        // (instruction, register given the first value, register given the second, boxes it adds)
        shapes.push((Instr::Box(rd, rs), rd, rs, 1));
        shapes.push((Instr::BoxGet(rd, rs), rd, rs, 0));
        shapes.push((Instr::BoxSet(rd, rs), rd, rs, 0));
    }
    for (instr, ra, rb, adds) in shapes {
        let n_boxes = 3 + adds + 1;
        let mut after = vec![Instr::Li(r2, 8), Instr::Box(r3, r2)];
        for k in 1..=n_boxes {
            after.push(Instr::Li(r2, k));
            after.push(Instr::BoxGet(reads[k as usize - 1], r2));
        }
        let mut observe = REGS.to_vec();
        observe.extend(&reads[..n_boxes as usize]);
        for (x, y) in PAIRS {
            let mut body = made.to_vec();
            body.extend(operands(ra, x, rb, y));
            body.push(instr.clone());
            body.extend(after.iter().cloned());
            check(&body, &observe, (x, y) == EDGE_PAIR);
        }
    }
}

/// `f(n)` counts how often `n` halves to 0, dividing in place with `div r0, r0, r3`. The caller sets
/// `r0 = 5`, calls `f(13)` and `f(6)`, and returns `4 * r0 + 3` with `mul r1, r1, r0`: 23 only if the
/// spare field the callee's `div` writes through is outside the saved `Loc` bank and `r0` comes back.
fn a_program_with_calls() -> Program {
    let l = |s: &str| s.to_string();
    let (r2, r3) = (Reg::Loc(2), Reg::Loc(3));
    Program {
        code: vec![
            Instr::Li(R0, 5),
            Instr::Li(A0, 13),
            Instr::Call(l("f")),
            Instr::Li(A0, 6),
            Instr::Call(l("f")),
            Instr::Li(R1, 4),
            Instr::Bin(BinOp::Mul, R1, R1, R0),
            Instr::Li(r2, 3),
            Instr::Bin(BinOp::Add, RR, R1, r2),
            Instr::Halt,
            // f:
            Instr::Mov(R0, A0),
            Instr::Li(r3, 2),
            Instr::Li(R1, 0),
            Instr::Li(r2, 1),
            // loop:
            Instr::Jz(R0, l("done")),
            Instr::Bin(BinOp::Div, R0, R0, r3),
            Instr::Bin(BinOp::Add, R1, R1, r2),
            Instr::Jmp(l("loop")),
            // done:
            Instr::Mov(RR, R1),
            Instr::Ret,
        ],
        labels: vec![(l("f"), 10), (l("loop"), 14), (l("done"), 18)],
    }
}

#[test]
fn a_repeated_register_inside_a_call() {
    let prog = a_program_with_calls();
    let RxmRun::Ran(out) = run_rxm(&prog, DEFAULT_CAPS) else { panic!("run_rxm did not run") };
    assert_eq!(out.result, 23, "run_rxm");
    let caps = TmCaps { steps: 5_000_000, cells: 5_000_000 };
    for &kind in MachineKind::ALL {
        let kind = match kind {
            MachineKind::Unary | MachineKind::Binary => char_encoding(kind),
            // No spare: each register is a cell of its own, read whole, wherever its cell lies.
            MachineKind::Symbolic => {
                // Six registers, so the two counts share a tape and `Auto` does not.
                let counts = SYMBOLIC_TAPES.map(|tapes| resolve_reg_tapes(&prog, OptConfig::default(), tapes).ok());
                assert_eq!(counts, [Some(6), Some(1), Some(2)], "{SYMBOLIC_TAPES:?}");
                for tapes in SYMBOLIC_TAPES {
                    let run = run_symbolic_program(&prog, tapes, caps).unwrap_or_else(|e| panic!("{tapes:?}: {e}"));
                    let SymbolicRun::Ran { outcome, .. } = run else { panic!("{kind:?} with {tapes:?}: {run:?}") };
                    assert_eq!(outcome.result, 23, "{kind:?} with {tapes:?}: rr");
                }
                continue;
            }
        };
        let d =
            run_tm_described_program(&prog, kind, Ty::Nat, caps).unwrap_or_else(|e| panic!("{kind:?}: refused: {e:?}"));
        let TmRun::Ran { tapes } = &d.run else { panic!("{kind:?}: {:?}", d.run) };
        let (reg, _) = tapes[REG].snapshot();
        assert_eq!(kind.at(d.header.width).decode_nat(&reg, 0), Some(23), "{kind:?}: rr");
        // `rr`, `r0`..`r3`, `a0`, and the spare.
        assert_eq!(d.header.slots, 7, "{kind:?}: the header's slots");
        let doc = parse_tm_full(&print_tm_with(&d.machine, &d.header));
        assert_eq!(doc.machine.as_ref(), Some(&d.machine), "{kind:?}: the printed .tm reads back to the same machine");
        assert_eq!(doc.header.as_ref().map(|h| h.slots), Some(7), "{kind:?}: the printed header's slots");
    }
}

/// How many spare fields each instruction shape requests (`0..=3`), from the gadget table rather than
/// asked of the compiler.
fn spares_needed(i: &Instr) -> u32 {
    match i {
        Instr::Bin(BinOp::IMul | BinOp::IDiv | BinOp::IMod, ..) => 3,
        Instr::Bin(BinOp::IAdd | BinOp::ISub, ..) => 2,
        Instr::Bin(BinOp::Div | BinOp::Eq | BinOp::Ne | BinOp::IEq | BinOp::INe, d, a, b) if d == a || d == b => 1,
        Instr::Bin(BinOp::Mod, d, _, b) if d == b => 1,
        Instr::Bin(BinOp::Mul, d, a, b) if d == a && d == b => 1,
        Instr::Box(d, s) | Instr::BoxGet(d, s) if d == s => 1,
        _ => 0,
    }
}

/// Every instruction over every register choice. A program in which nothing repeats its destination
/// in a listed shape keeps its field count, which is what keeps its machine and its `.tm` text the same
/// byte for byte; signed ops and aliased shapes add 1–3 spares.
#[test]
fn only_the_listed_shapes_add_a_field() {
    let l = || "L".to_string();
    let mut shapes = vec![Instr::Halt, Instr::Ret, Instr::Jmp(l()), Instr::Call(l()), Instr::Fail(l())];
    for (d, a, b) in every_triple() {
        for op in ALL_BIN_OPS {
            shapes.push(Instr::Bin(op, d, a, b));
        }
        shapes.push(Instr::Cons(d, a, b));
    }
    for (d, s) in every_pair() {
        shapes.extend([
            Instr::Mov(d, s),
            Instr::NatToInt(d, s),
            Instr::IntToNat(d, s),
            Instr::Head(d, s),
            Instr::Tail(d, s),
            Instr::IsEmpty(d, s),
            Instr::Box(d, s),
            Instr::BoxGet(d, s),
            Instr::BoxSet(d, s),
        ]);
    }
    for r in REGS {
        shapes.extend([Instr::Li(r, 1), Instr::LiInt(r, -1), Instr::Nil(r), Instr::Jz(r, l())]);
    }
    let total_shapes = shapes.len();
    let mut counts = [0usize; 4];
    for instr in shapes {
        let mut code: Vec<Instr> = REGS.iter().map(|&r| Instr::Li(r, 1)).collect();
        code.push(instr.clone());
        code.push(Instr::Halt);
        let need = spares_needed(&instr);
        let want = 4 + need;
        counts[need as usize] += 1;
        assert_eq!(n_slots_of(&Program { code, labels: Vec::new() }), want, "{}", print_instr(&instr));
    }
    assert_eq!(counts[1], 28 * 5 + 16 + 4 + 4 + 4, "shapes needing 1 spare");
    assert_eq!(counts[2], 64 * 2, "shapes needing 2 spares");
    assert_eq!(counts[3], 64 * 3, "shapes needing 3 spares");
    assert_eq!(counts.iter().sum::<usize>(), total_shapes, "all shapes accounted for");
}

/// The copy into `rd` (and all signed gadget states) is billed to the instruction that needs it:
/// one origin per state, and only the machine's `halt` and overflow-guard states belong to no instruction.
#[test]
fn the_copy_belongs_to_its_instruction() {
    let cases = [
        (vec![Instr::Li(R0, 7), Instr::Li(R1, 2), Instr::Bin(BinOp::Div, R0, R0, R1)], true),
        (vec![Instr::LiInt(R0, -3), Instr::LiInt(R1, 2), Instr::Bin(BinOp::IEq, R0, R0, R1)], true),
        (vec![Instr::LiInt(R0, -3), Instr::LiInt(R1, 2), Instr::Bin(BinOp::IAdd, R0, R0, R1)], false),
        (vec![Instr::LiInt(R0, -3), Instr::LiInt(R1, 2), Instr::Bin(BinOp::IMul, R0, R0, R1)], false),
    ];
    for (body, has_spare_copy) in cases {
        let prog = with_halt(&body);
        // The spare is a char machine's field at a pinned width; the symbolic machine has neither.
        for kind in [EncodingKind::Unary, EncodingKind::Binary] {
            let enc = kind.at(16);
            let (m, origins) = lower_tm_mapped(&prog, enc.as_ref()).expect("not refused");
            let (_, overflow) = lower_tm_guarded(&prog, enc.as_ref()).expect("not refused");
            assert_eq!(origins.len(), m.states.len(), "{kind:?}: one origin per state");
            let unbilled: Vec<usize> = (0..origins.len()).filter(|&s| origins[s].is_none()).collect();
            for &s in &unbilled {
                assert!(
                    m.states[s].accept || s == overflow as usize,
                    "{kind:?}: state {s} ({}) belongs to no instruction",
                    m.states[s].name
                );
            }
            assert_eq!(unbilled.len(), 2, "{kind:?}: only `halt` and the overflow guard are unbilled");
            if has_spare_copy {
                let copy = m.states.iter().position(|s| s.name == "pc2.spare").expect("the copy's entry state");
                assert_eq!(origins[copy], Some(2), "{kind:?}: the copy belongs to instruction 2");
            }
        }
    }
}

// ================================================================================================
// Random straight-line programs
// ================================================================================================

fn arb_reg() -> impl Strategy<Value = Reg> {
    prop::sample::select(REGS.to_vec())
}

/// Every kind of instruction but jumps and calls, over the four registers, with small literals so most
/// programs fit and some overflow.
fn arb_instr() -> impl Strategy<Value = Instr> {
    prop_oneof![
        3 => (arb_reg(), 0u64..5).prop_map(|(r, n)| Instr::Li(r, n)),
        1 => (arb_reg(), arb_reg()).prop_map(|(d, s)| Instr::Mov(d, s)),
        8 => (prop::sample::select(BIN_OPS.to_vec()), arb_reg(), arb_reg(), arb_reg())
            .prop_map(|(op, d, a, b)| Instr::Bin(op, d, a, b)),
        1 => arb_reg().prop_map(Instr::Nil),
        2 => (arb_reg(), arb_reg(), arb_reg()).prop_map(|(d, h, t)| Instr::Cons(d, h, t)),
        1 => (arb_reg(), arb_reg()).prop_map(|(d, s)| Instr::Head(d, s)),
        1 => (arb_reg(), arb_reg()).prop_map(|(d, s)| Instr::Tail(d, s)),
        1 => (arb_reg(), arb_reg()).prop_map(|(d, s)| Instr::IsEmpty(d, s)),
        2 => (arb_reg(), arb_reg()).prop_map(|(d, s)| Instr::Box(d, s)),
        2 => (arb_reg(), arb_reg()).prop_map(|(d, s)| Instr::BoxGet(d, s)),
        1 => (arb_reg(), arb_reg()).prop_map(|(d, s)| Instr::BoxSet(d, s)),
        1 => Just(Instr::Ret),
        1 => Just(Instr::Halt),
        1 => Just(Instr::Fail("boom".to_string())),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// A supplement to the exhaustive tests above, not a stand-in for them: it reaches shapes they
    /// do not (one repeated instruction feeding another), but a run of this size can miss a single
    /// shape such as an all-the-same `mul`. Every program starts with all four registers at 1 and ends
    /// in `halt`: running off the end faults in `run_rxm` but halts on the tape.
    #[test]
    fn random_programs_match_rxm(code in prop::collection::vec(arb_instr(), 1..=7)) {
        let mut body: Vec<Instr> = REGS.iter().map(|&r| Instr::Li(r, 1)).collect();
        body.extend(code);
        let rxm = rxm_of(&body, &REGS);
        let prog = with_halt(&body);
        let places_of = |kind| match kind {
            MachineKind::Unary | MachineKind::Binary => vec![At::Width(None)],
            MachineKind::Symbolic => SYMBOLIC_TAPES.map(At::Tapes).to_vec(),
        };
        for &kind in MachineKind::ALL {
            for at in places_of(kind) {
                let (mut seen, mut ran_at) = tm_of(&prog, kind, at, STEPS, &REGS);
                let want = expected(&rxm, kind, ran_at);
                // A program that runs on `run_rxm` may still need more steps than `STEPS` on a tape; only
                // a cap that holds at a far larger budget is a disagreement.
                if seen == Seen::HitCap && want != Seen::HitCap {
                    (seen, ran_at) = tm_of(&prog, kind, at, 5_000_000, &REGS);
                }
                prop_assert_eq!(&seen, &expected(&rxm, kind, ran_at), "{:?}{}: {}", kind, at_label(at, ran_at), listing(&prog));
            }
        }
    }
}
