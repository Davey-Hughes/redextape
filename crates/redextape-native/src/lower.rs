//! The lowering walk: one pass over a subroutine's rxm body that decides what each instruction
//! lowers to and in what order, and hands each operation to a `LowerSink`, the backend that spells
//! it. A backend that lowers through it takes every decision from it, so two such backends cannot
//! disagree on one.
//!
//! The walk owns what the backends must agree on: the register banks' sizes, which block a label
//! lands in, where each runtime guard goes, and the order of the reads, calls and writes inside an
//! instruction. A sink owns what each backend spells its own way: creating and ordering blocks,
//! register storage, constants, the out-of-bank read, value names, the conditional branch and
//! saturating arithmetic.
//!
//! The guards are what make a native run total: `rt_tick` before every backward `Jz`/`Jmp` (every
//! loop passes one), `rt_enter` before a `Call` reads its arguments (every recursion passes one), and
//! `rt_faulted` after every runtime call that can fault or allocate. Each leaves for the sink's exit
//! block when it returns nonzero. `rt_leave`, once the call's result is in `rr`, gives back the depth
//! `rt_enter` counted and is not a guard.

use std::collections::HashMap;

use redextape_core::core::BinOp;
use redextape_core::tm::{Instr, Program, Reg};

use crate::analysis::Subroutine;
use crate::rt_imports::RtFn;
use crate::shared::{n_arg_vars, param_count};

/// The sizes of a subroutine's register banks.
#[derive(Clone, Copy)]
pub(crate) struct Banks {
    /// How many `Arg`s arrive as function parameters; the rest of the `Arg` bank starts at `0`.
    pub(crate) params: u32,
    /// The `Arg` bank: every `Arg` the body reads or writes.
    pub(crate) args: u32,
    /// The `Loc` bank, every one starting at `0`.
    pub(crate) locals: u32,
}

/// An instruction's position in its subroutine's `body`. A sink creates one block per `body` entry,
/// in `body`'s order, so this is also the position of that instruction's block. Only the walk makes
/// one, from an index it found in `body`, so a sink may index its blocks with it.
#[derive(Clone, Copy)]
pub(crate) struct BodyPos(usize);

impl BodyPos {
    pub(crate) fn get(self) -> usize {
        self.0
    }
}

/// A program the walk cannot lower: a label, block, entry or callee that is not where `partition`
/// puts it. The message is the backend's error text.
pub(crate) struct LowerFault(pub(crate) String);

/// A backend the walk emits into. Each method appends to the block the sink is positioned in;
/// `begin` and `guard` move that position.
pub(crate) trait LowerSink {
    /// A word.
    type Value: Copy;
    /// A subroutine a `Call` can reach.
    type Callee: Copy;
    /// The walk's own faults convert into the backend's error.
    type Error: From<LowerFault>;

    /// The fault for a subroutine whose entry is not in its body, in the backend's own words.
    fn missing_entry(entry: usize) -> LowerFault;
    /// Position the sink at the start of the block at `at`. Everything the walk lowers before the next
    /// `begin`, or before `finish`, belongs to the instruction at code index `body[at]`, `body` being
    /// what the prologue got, so this is where a sink sets the per-instruction source location.
    fn begin(&mut self, at: BodyPos) -> Result<(), Self::Error>;
    /// The word in `r`; an index past its bank reads `0`, as the rxm interpreter's does.
    fn read(&mut self, r: Reg) -> Result<Self::Value, Self::Error>;
    /// Store `v` in `r`; an index past its bank stores nothing.
    fn write(&mut self, r: Reg, v: Self::Value) -> Result<(), Self::Error>;
    fn constant(&mut self, n: u64) -> Result<Self::Value, Self::Error>;
    /// The word of the `Int` literal `v`, for a sink that tells it from a `Nat` with the same bits.
    fn int_constant(&mut self, v: i64) -> Result<Self::Value, Self::Error> {
        self.constant(v.cast_unsigned())
    }
    /// `x op y` as the rxm interpreter's `eval_bin` computes it: `Add` and `Mul` saturate at
    /// `u64::MAX`, `Sub` is monus, and comparisons yield `0` or `1`. The walk sends `Div`/`Mod` to
    /// the runtime and `IAdd..=IMod` to `signed_checked_bin` instead.
    fn bin(&mut self, op: BinOp, x: Self::Value, y: Self::Value) -> Result<Self::Value, Self::Error>;
    /// `x op y` for trapping signed arithmetic (`IAdd..=IMod`), trapping to the exit block on
    /// overflow or zero divisor. Other ops yield `signed_checked_bin_fault`.
    fn signed_checked_bin(&mut self, op: BinOp, x: Self::Value, y: Self::Value) -> Result<Self::Value, Self::Error>;
    /// Convert unsigned word `x` (`Nat`) to signed (`Int`), trapping on `x > i64::MAX as u64`.
    fn nat_to_int(&mut self, x: Self::Value) -> Result<Self::Value, Self::Error>;
    /// Convert signed word `x` (`Int`) to unsigned (`Nat`), trapping on `(x as i64) < 0`.
    fn int_to_nat(&mut self, x: Self::Value) -> Result<Self::Value, Self::Error>;
    /// Call `f`, which returns a word, on the runtime pointer followed by `words`.
    fn call_rt(&mut self, f: RtFn, words: &[Self::Value]) -> Result<Self::Value, Self::Error>;
    /// Call `f`, which returns nothing, on the runtime pointer followed by `words`.
    fn call_rt_void(&mut self, f: RtFn, words: &[Self::Value]) -> Result<(), Self::Error>;
    /// Call the guard `f` on the runtime pointer; leave for the exit block when it returns nonzero,
    /// and otherwise continue in a new block, where the sink is left positioned.
    fn guard(&mut self, f: RtFn) -> Result<(), Self::Error>;
    /// The subroutine entered at code index `entry`, if there is one.
    fn callee(&self, entry: usize) -> Option<Self::Callee>;
    /// Call `callee` on the runtime pointer followed by `args`, returning its word.
    fn call_sub(&mut self, callee: Self::Callee, args: &[Self::Value]) -> Result<Self::Value, Self::Error>;
    fn jump(&mut self, to: BodyPos) -> Result<(), Self::Error>;
    /// Branch to `target` when `cond` is `0`, and to `next` otherwise.
    fn jump_if_zero(&mut self, cond: Self::Value, target: BodyPos, next: BodyPos) -> Result<(), Self::Error>;
    fn ret(&mut self, v: Self::Value) -> Result<(), Self::Error>;
    /// Emit whatever the backend puts after the body, which belongs to no instruction.
    fn finish(self) -> Result<(), Self::Error>;
}

/// The flat rxm program, its jumps' targets and its fault indices, shared by all its subroutine walks.
pub(crate) struct LowerProgram<'p> {
    prog: &'p Program,
    /// `prog`'s `jump_targets`.
    targets: Vec<Option<usize>>,
    fail_ordinals: HashMap<usize, u64>,
}

impl<'p> LowerProgram<'p> {
    pub(crate) fn new(prog: &'p Program) -> Self {
        // Include even unreachable sites: the indices must line up with `Program::fail_messages`.
        let fail_ordinals = prog
            .code
            .iter()
            .enumerate()
            .filter_map(|(pc, instr)| matches!(instr, Instr::Fail(_)).then_some(pc))
            .enumerate()
            .map(|(ordinal, pc)| (pc, ordinal as u64))
            .collect();
        Self { prog, targets: prog.jump_targets(), fail_ordinals }
    }
}

/// Lower `sub` through the sink `prologue` returns. `prologue` gets the bank sizes, `body` and the
/// entry instruction's position; it creates one block per `body` entry in `body`'s order, sets up
/// the banks (the first `params` `Arg`s from the parameters, every other register `0`) and
/// branches to the entry block. `arity` gives the number of `Arg`s a subroutine entered at a code
/// index takes.
pub(crate) fn lower_subroutine<S: LowerSink>(
    lowering: &LowerProgram<'_>,
    sub: &Subroutine,
    arity: impl Fn(usize) -> Option<u32>,
    prologue: impl FnOnce(Banks, &[usize], BodyPos) -> Result<S, S::Error>,
) -> Result<(), S::Error> {
    let prog = lowering.prog;
    let walk = Walk {
        targets: &lowering.targets,
        fail_ordinals: &lowering.fail_ordinals,
        at: sub.body.iter().enumerate().map(|(k, &idx)| (idx, k)).collect(),
        arity,
    };
    let entry = walk.at.get(&sub.entry).map(|&k| BodyPos(k)).ok_or_else(|| S::missing_entry(sub.entry))?;
    let banks = Banks { params: param_count(sub), args: n_arg_vars(prog, sub), locals: sub.n_locals };
    let mut sink = prologue(banks, &sub.body, entry)?;
    for (k, &idx) in sub.body.iter().enumerate() {
        sink.begin(BodyPos(k))?;
        let instr = prog.code.get(idx).ok_or_else(|| LowerFault(format!("index {idx} is past the end of code")))?;
        walk.instr(&mut sink, idx, instr)?;
    }
    sink.finish()
}

struct Walk<'p, A> {
    targets: &'p [Option<usize>],
    fail_ordinals: &'p HashMap<usize, u64>,
    /// Code index to its position in `body`.
    at: HashMap<usize, usize>,
    arity: A,
}

impl<A: Fn(usize) -> Option<u32>> Walk<'_, A> {
    fn block(&self, idx: usize) -> Result<BodyPos, LowerFault> {
        self.at.get(&idx).map(|&k| BodyPos(k)).ok_or_else(|| LowerFault(format!("no block for index {idx}")))
    }

    /// The index the jump or call at code index `idx` lands on, its label being `l`.
    fn target(&self, idx: usize, l: &str) -> Result<usize, LowerFault> {
        self.targets.get(idx).copied().flatten().ok_or_else(|| LowerFault(format!("undefined label `{l}`")))
    }

    /// Lower the instruction at code index `idx`, ending its block.
    fn instr<S: LowerSink>(&self, sink: &mut S, idx: usize, instr: &Instr) -> Result<(), S::Error> {
        let next = || self.block(idx + 1);
        match instr {
            Instr::Li(rd, n) => self.write_const(sink, idx, *rd, |sink| sink.constant(*n)),
            Instr::LiInt(rd, v) => self.write_const(sink, idx, *rd, |sink| sink.int_constant(*v)),
            Instr::Nil(rd) => self.write_const(sink, idx, *rd, |sink| sink.constant(0)),
            Instr::NatToInt(rd, rs) => self.conv(sink, idx, *rd, *rs, S::nat_to_int),
            Instr::IntToNat(rd, rs) => self.conv(sink, idx, *rd, *rs, S::int_to_nat),
            Instr::Mov(rd, rs) => {
                let v = sink.read(*rs)?;
                sink.write(*rd, v)?;
                sink.jump(next()?)
            }
            // A runtime call, never the sink's `bin`: no backend emits a divide instruction, and
            // the runtime latches the zero divisor's text as `rt_head` latches nil's.
            Instr::Bin(op @ (BinOp::Div | BinOp::Mod), rd, ra, rb) => {
                binary(sink, if *op == BinOp::Div { RtFn::Div } else { RtFn::Mod }, *rd, *ra, *rb)?;
                sink.guard(RtFn::Faulted)?;
                sink.jump(next()?)
            }
            Instr::Bin(op, rd, ra, rb) => self.bin(sink, idx, *op, *rd, *ra, *rb),
            Instr::Jz(r, l) => {
                let target = self.target(idx, l)?;
                if target <= idx {
                    sink.guard(RtFn::Tick)?;
                }
                let cond = sink.read(*r)?;
                sink.jump_if_zero(cond, self.block(target)?, next()?)
            }
            Instr::Jmp(l) => {
                let target = self.target(idx, l)?;
                if target <= idx {
                    sink.guard(RtFn::Tick)?;
                }
                sink.jump(self.block(target)?)
            }
            Instr::Call(l) => self.call(sink, idx, l),
            // `partition` rejects a `Halt` outside `$main`, so a `Halt` here ends `$main`, where
            // returning to the driver is stopping the program.
            Instr::Ret | Instr::Halt => {
                let v = sink.read(Reg::Rr)?;
                sink.ret(v)
            }
            Instr::Cons(rd, rh, rt) => {
                let h = sink.read(*rh)?;
                let t = sink.read(*rt)?;
                let v = sink.call_rt(RtFn::Cons, &[h, t])?;
                sink.write(*rd, v)?;
                sink.guard(RtFn::Faulted)?;
                sink.jump(next()?)
            }
            Instr::Head(rd, rs) => {
                unary(sink, RtFn::Head, *rd, *rs)?;
                sink.guard(RtFn::Faulted)?;
                sink.jump(next()?)
            }
            Instr::Tail(rd, rs) => {
                unary(sink, RtFn::Tail, *rd, *rs)?;
                sink.guard(RtFn::Faulted)?;
                sink.jump(next()?)
            }
            // `rt_is_empty` never faults, so it has no guard.
            Instr::IsEmpty(rd, rs) => {
                unary(sink, RtFn::IsEmpty, *rd, *rs)?;
                sink.jump(next()?)
            }
            Instr::Box(rd, rs) => {
                unary(sink, RtFn::Box, *rd, *rs)?;
                sink.guard(RtFn::Faulted)?;
                sink.jump(next()?)
            }
            Instr::BoxGet(rd, rs) => {
                unary(sink, RtFn::BoxGet, *rd, *rs)?;
                sink.guard(RtFn::Faulted)?;
                sink.jump(next()?)
            }
            Instr::BoxSet(rb, rv) => {
                let p = sink.read(*rb)?;
                let v = sink.read(*rv)?;
                sink.call_rt_void(RtFn::BoxSet, &[p, v])?;
                sink.guard(RtFn::Faulted)?;
                sink.jump(next()?)
            }
            Instr::Fail(_) => self.fail(sink, idx),
        }
    }

    fn write_const<S: LowerSink>(
        &self,
        sink: &mut S,
        idx: usize,
        rd: Reg,
        constant: impl FnOnce(&mut S) -> Result<S::Value, S::Error>,
    ) -> Result<(), S::Error> {
        let v = constant(sink)?;
        sink.write(rd, v)?;
        sink.jump(self.block(idx + 1)?)
    }

    fn conv<S: LowerSink>(
        &self,
        sink: &mut S,
        idx: usize,
        rd: Reg,
        rs: Reg,
        f: impl FnOnce(&mut S, S::Value) -> Result<S::Value, S::Error>,
    ) -> Result<(), S::Error> {
        let x = sink.read(rs)?;
        let v = f(sink, x)?;
        sink.write(rd, v)?;
        sink.jump(self.block(idx + 1)?)
    }

    fn bin<S: LowerSink>(
        &self,
        sink: &mut S,
        idx: usize,
        op: BinOp,
        rd: Reg,
        ra: Reg,
        rb: Reg,
    ) -> Result<(), S::Error> {
        let x = sink.read(ra)?;
        let y = sink.read(rb)?;
        let v = match op {
            BinOp::IAdd | BinOp::ISub | BinOp::IMul | BinOp::IDiv | BinOp::IMod => sink.signed_checked_bin(op, x, y)?,
            _ => sink.bin(op, x, y)?,
        };
        sink.write(rd, v)?;
        sink.jump(self.block(idx + 1)?)
    }

    fn call<S: LowerSink>(&self, sink: &mut S, idx: usize, l: &str) -> Result<(), S::Error> {
        let target = self.target(idx, l)?;
        sink.guard(RtFn::Enter)?;
        let callee = sink.callee(target).ok_or_else(|| LowerFault("call to non-subroutine".into()))?;
        let n = (self.arity)(target).ok_or_else(|| LowerFault("unknown callee arity".into()))?;
        let args = (0..n).map(|i| sink.read(Reg::Arg(i))).collect::<Result<Vec<_>, _>>()?;
        let v = sink.call_sub(callee, &args)?;
        sink.write(Reg::Rr, v)?;
        // After the call, never before: an opaque call after it keeps the call out of tail
        // position, so no backend can turn a self-call into a loop. Each nested `Call` then
        // holds one real native frame, which `rt_enter` has counted; that count is what trips
        // the frame-size-aware depth cap before the native stack runs out. Before the call,
        // a tail call would recurse without growing the count: a hang, not a `HitCap`.
        sink.call_rt_void(RtFn::Leave, &[])?;
        sink.jump(self.block(idx + 1)?)
    }

    /// Lower the `fail` at code index `idx`. It passes one word, its ordinal in pc order, which is
    /// its index in the runtime's `messages` (`Program::fail_messages`): the text itself never
    /// reaches compiled code. The guard always leaves; the block still ends as `Ret` does, since it
    /// has no successor.
    fn fail<S: LowerSink>(&self, sink: &mut S, idx: usize) -> Result<(), S::Error> {
        let ordinal = self.fail_ordinals[&idx];
        let k = sink.constant(ordinal)?;
        sink.call_rt(RtFn::Fail, &[k])?;
        sink.guard(RtFn::Faulted)?;
        let v = sink.read(Reg::Rr)?;
        sink.ret(v)
    }
}

/// What a sink's `bin` answers for `Div` and `Mod`, which the walk never hands it: a lowering
/// error rather than a panic, so a walk that stopped routing them fails a compile, not the process.
pub(crate) fn div_mod_fault(op: BinOp) -> LowerFault {
    LowerFault(format!("`{op:?}` is a runtime call, not a `bin`"))
}

/// What a sink's `bin` answers for `IAdd..=IMod`, or `signed_checked_bin` for other ops, so a
/// walk/sink routing mismatch fails lowering instead of panicking.
pub(crate) fn signed_checked_bin_fault(op: BinOp) -> LowerFault {
    LowerFault(format!("unexpected operator `{op:?}` for `bin`/`signed_checked_bin`"))
}

/// `rd = f(ra, rb)`.
fn binary<S: LowerSink>(sink: &mut S, f: RtFn, rd: Reg, ra: Reg, rb: Reg) -> Result<(), S::Error> {
    let x = sink.read(ra)?;
    let y = sink.read(rb)?;
    let w = sink.call_rt(f, &[x, y])?;
    sink.write(rd, w)
}

/// `rd = f(rs)`.
fn unary<S: LowerSink>(sink: &mut S, f: RtFn, rd: Reg, rs: Reg) -> Result<(), S::Error> {
    let v = sink.read(rs)?;
    let w = sink.call_rt(f, &[v])?;
    sink.write(rd, w)
}
