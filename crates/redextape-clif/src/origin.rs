//! What a run takes from the program its functions were built from: the texts its `fail`s fault with, and which
//! values hold an `Int`. CLIF's `i64` has no sign, so the rxm instruction a value was lowered from says it, or, where the
//! optimizer dropped that link, the opcodes around it.

use std::collections::HashSet;
use std::rc::Rc;

use cranelift_codegen::entity::EntitySet;
use cranelift_codegen::ir::{Function, Inst, InstructionData, Opcode, Value, types};
use redextape_core::core::BinOp;
use redextape_core::tm::{Instr, Program};
use redextape_core::trace::WordTag;
use redextape_native::analysis::partition;

use crate::stepper::pc_of;

/// What a run takes from its program. The default is no program's: no `fail` has a text and no value is an `Int`.
#[derive(Clone, Debug, Default)]
pub struct Origin {
    /// The program's `fail` texts in pc order (`Program::fail_messages`).
    pub(crate) messages: Vec<String>,
    /// Per function, the instruction results that hold an `Int`.
    ints: Rc<[EntitySet<Value>]>,
}

impl Origin {
    /// What a run of `funcs`, a listing `build_listing` built of `prog`, takes from `prog`.
    #[must_use]
    pub fn of(prog: &Program, funcs: &[Function]) -> Origin {
        // `build_listing` declines a program `partition` does, so one it listed has a body for every function.
        let subs = partition(prog).unwrap_or_default();
        let ints = funcs.iter().zip(&subs).map(|(func, sub)| ints(prog, &sub.body, func)).collect();
        Origin { messages: prog.fail_messages(), ints }
    }

    /// The tag of `value`, an instruction's result in the run's function `function`.
    pub(crate) fn tag(&self, function: u32, value: Value) -> WordTag {
        let ints = usize::try_from(function).ok().and_then(|function| self.ints.get(function));
        if ints.is_some_and(|ints| ints.contains(value)) { WordTag::Signed } else { WordTag::Value }
    }
}

/// The words of `func`, lowered from the instructions of `prog` at `body`, that hold an `Int`: those lowered from
/// an rxm instruction that makes one, and those the optimizer put in place of such words. A constant that can be a
/// `Nat` past `i64::MAX` as well is left out.
fn ints(prog: &Program, body: &[usize], func: &Function) -> EntitySet<Value> {
    let makes_int = |pc: u32| usize::try_from(pc).ok().and_then(|pc| prog.code.get(pc)).is_some_and(makes_int);
    let nats = Nats::of(prog, body, func);
    let mut ints = divided(func);
    ints.extend(folded(func, &nats));
    for inst in insts(func).filter(|&inst| pc_of(func, inst).is_some_and(makes_int)) {
        if !constant(func, inst).is_some_and(|bits| nats.merged(bits)) {
            ints.extend(words(func, inst));
        }
    }
    ints
}

/// The `Nat`s past `i64::MAX` that a function's constants can be, as the negative numbers with their bits. Each
/// starts from one the function writes: a sum or product stays an `_overflow` opcode, which the optimizer does not
/// work out, so the only others are differences. The default is a function's that writes none.
#[derive(Default)]
struct Nats {
    /// Those the function writes.
    written: HashSet<i64>,
    /// Those of `written` that an instruction gone from the listing wrote.
    lost: HashSet<i64>,
    /// Whether the function takes a `Nat` difference.
    subtracts: bool,
    /// Whether such a difference is gone from the listing, as one the optimizer worked out is.
    lost_difference: bool,
}

impl Nats {
    fn of(prog: &Program, body: &[usize], func: &Function) -> Nats {
        // By opcode, as the jump on to the next instruction keeps the srcloc.
        let kept: HashSet<(usize, Opcode)> = insts(func)
            .filter_map(|inst| Some((usize::try_from(pc_of(func, inst)?).ok()?, func.dfg.insts[inst].opcode())))
            .collect();
        let mut nats = Nats::default();
        for &pc in body {
            match prog.code.get(pc) {
                Some(&Instr::Li(_, n)) if n.cast_signed() < 0 => {
                    nats.written.insert(n.cast_signed());
                    if !kept.contains(&(pc, Opcode::Iconst)) {
                        nats.lost.insert(n.cast_signed());
                    }
                }
                Some(Instr::Bin(BinOp::Sub, ..)) => {
                    nats.subtracts = true;
                    nats.lost_difference |= !kept.contains(&(pc, Opcode::Isub));
                }
                _ => {}
            }
        }
        if nats.written.is_empty() { Nats::default() } else { nats }
    }

    /// Whether a constant of `bits` under an `Int`'s srcloc can be one of these too: the optimizer holds equal
    /// constants as one, under the srcloc of either, and the other's instruction is gone.
    fn merged(&self, bits: i64) -> bool {
        bits < 0 && (self.lost.contains(&bits) || self.lost_difference)
    }

    /// Whether a constant of `bits` whose srcloc says nothing can be one of these. A difference still in the listing
    /// counts, as comparing two brings an offset between them.
    fn made(&self, bits: i64) -> bool {
        bits < 0 && (self.written.contains(&bits) || self.subtracts)
    }
}

/// The words that work out a signed division or remainder by a constant, which the optimizer writes as other
/// arithmetic with no srcloc: an opcode no `Nat`'s arithmetic brings, and what goes on from it by opcodes of
/// such arithmetic. A `Nat` with no srcloc can be the dividend, or be worked out from the quotient, so being
/// read by such an opcode does not count, and going on by any other does not.
fn divided(func: &Function) -> EntitySet<Value> {
    let opcode = |inst: Inst| func.dfg.insts[inst].opcode();
    let mut ints = EntitySet::new();
    let mut rest = Vec::new();
    for inst in insts(func).filter(|&inst| pc_of(func, inst).is_none()) {
        match opcode(inst) {
            Opcode::Sshr | Opcode::Ushr | Opcode::Smulhi | Opcode::Band => {
                ints.extend(words(func, inst));
            }
            Opcode::Iadd | Opcode::Isub | Opcode::Imul | Opcode::Ineg => rest.push(inst),
            _ => {}
        }
    }
    let mut grew = true;
    while grew {
        grew = false;
        for &inst in &rest {
            if read(func, inst).any(|value| ints.contains(value)) {
                for value in words(func, inst) {
                    grew |= ints.insert(value);
                }
            }
        }
    }
    ints
}

/// The negative constants the optimizer worked out, merged or copied, whose srcloc need not say they are `Int`s.
/// They are, where they are none of `nats`: any other `Nat` has such bits only as the `u64::MAX` a sum or product
/// saturates at, which only its `select` reads. An offset the optimizer makes of two small
/// `Nat` constants, `3 - 5`, is no word of the program, and reads `-2`.
fn folded(func: &Function, nats: &Nats) -> Vec<Value> {
    let negative = |value: &Value| {
        let by = func.dfg.value_def(*value).inst();
        by.and_then(|by| constant(func, by)).is_some_and(|bits| bits < 0 && !nats.made(bits))
    };
    insts(func)
        .filter(|&inst| func.dfg.insts[inst].opcode() != Opcode::Select)
        .flat_map(|inst| read(func, inst).filter(negative).collect::<Vec<_>>())
        .collect()
}

/// The number `inst` sets, if it is a constant.
fn constant(func: &Function, inst: Inst) -> Option<i64> {
    match func.dfg.insts[inst] {
        InstructionData::UnaryImm { opcode: Opcode::Iconst, imm } => Some(imm.bits()),
        _ => None,
    }
}

/// The values `inst` reads, a branch's arguments included, with their aliases followed.
fn read(func: &Function, inst: Inst) -> impl Iterator<Item = Value> + '_ {
    func.dfg.inst_values(inst).map(|value| func.dfg.resolve_aliases(value))
}

/// `func`'s instructions in layout order.
fn insts(func: &Function) -> impl Iterator<Item = Inst> + '_ {
    func.layout.blocks().flat_map(|block| func.layout.block_insts(block))
}

/// The results of `inst` that are words, which a flag is not.
fn words(func: &Function, inst: Inst) -> impl Iterator<Item = Value> + '_ {
    func.dfg.inst_results(inst).iter().copied().filter(|&value| func.dfg.value_type(value) == types::I64)
}

/// Whether `instr` makes an `Int`. `n2i` makes no word: it passes on the `Nat` it read, as that is tagged.
fn makes_int(instr: &Instr) -> bool {
    match *instr {
        Instr::LiInt(..) => true,
        Instr::Bin(op, ..) => op.makes_int(),
        _ => false,
    }
}
