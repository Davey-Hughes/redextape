//! One LLVM instruction per step: the module's own instruction values, run with native-rt's `Runtime`
//! answering the runtime calls, so that a run ends where the compiled code's does, unless `caps.mem` stops it at a
//! call or the compiled code meets its own depth bound, the calls its native stack has room for.

use std::rc::Rc;

use redextape_core::heap::VecTags;
use redextape_core::tm::{Caps, RxmOutcome};
use redextape_core::trace::{RxmCap, WordTag};
use redextape_native::{
    Intrinsic, LlBlock, LlBlockKind, LlBody, LlFunction, LlInst, LlModule, LlOperand, LlPart, LlPred, RtFn, ValueId,
    answer, refusal,
};
use redextape_native_rt::{Runtime, Tripped};

/// The bytes a frame counts for each slot and each temporary it has room for. A call's frame is one of these per
/// slot of its function and per temporary of `temporaries_room`, which `caps.mem` bounds. The frame's own fixed
/// size is not counted: `caps.stack` bounds how many there are.
pub const FRAME_BYTES_PER_VALUE: usize = 24;
// The wasm32 check of this crate evaluates this too, where no test runs.
const _: () = assert!(
    size_of::<Slot>() <= FRAME_BYTES_PER_VALUE && size_of::<Temporary>() <= FRAME_BYTES_PER_VALUE,
    "a frame holds more per value than it counts"
);

/// Why a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LlvmEnd {
    /// Main returned and nothing faulted: its result, and the heap that decodes it.
    Ran(RxmOutcome),
    /// A runtime call faulted: `pc` is that call's rxm instruction, `None` when it has none, and `why` the fault's
    /// text. The run went on to main's return, as compiled code runs on past a faulting call.
    Fault { pc: Option<u32>, why: String },
    /// A call was refused at a cap: a runtime call at the steps, stack or heap cap, or a call of a
    /// subroutine whose frame would take the frames past `caps.mem`. It did not complete, and the run
    /// stands at it, paused until `Stepper::raise_caps`.
    Capped(RxmCap),
    /// The module could not be stepped, for this reason. No module the writer makes reaches it: the writer guards
    /// what LLVM leaves undefined, and reads a value only where it has set it.
    Broken(String),
}

/// A run of a program's module.
pub struct Stepper {
    module: Rc<LlModule>,
    /// What a call of each function needs to know of it, in `module.functions`' order.
    shapes: Vec<Shape>,
    /// Innermost last.
    frames: Vec<Frame>,
    rt: Runtime<VecTags<WordTag>>,
    /// The bytes of the frames calls have pushed, which `caps.mem` bounds. Main's frame, which no call
    /// pushed, is not counted, as rxm's `caps.mem` counts the frames its calls save and not the running one.
    frame_bytes: u64,
    steps: u64,
    /// The pc of the runtime call after which `rt.fault` was first set.
    fault_pc: Option<u32>,
    end: Option<LlvmEnd>,
}

/// How much room a function's frame needs.
struct Shape {
    temporaries: usize,
    /// The bytes its frame counts.
    bytes: u64,
}

/// One call in progress.
pub(crate) struct Frame {
    /// Its function, by its index in `LlModule::functions`.
    function: usize,
    block: usize,
    /// The instruction it runs next, by its index in the block; in a caller, the call it waits on.
    pub(crate) inst: usize,
    /// The words it was called with, `%1` first. Only the setup reads them, so they go when it ends.
    pub(crate) params: Vec<(u64, WordTag)>,
    /// The slots made so far, in `LlBody::slots`' order.
    pub(crate) slots: Vec<Slot>,
    /// The temporaries set since the frame entered the current rxm instruction, in the order they were set.
    pub(crate) temporaries: Vec<Temporary>,
    /// Whether each of `temporaries` has a greater id than the one before it, as a binary search of them needs. The
    /// writer numbers values as it creates them, so only a module it did not make can turn this off.
    ascending: bool,
    /// The slot or temporary the last step wrote.
    pub(crate) wrote: Option<ValueId>,
}

impl Frame {
    /// What temporary `value` holds, `None` when nothing has set it.
    pub(crate) fn held(&self, value: ValueId) -> Option<Held> {
        let set = &self.temporaries;
        let at = if self.ascending {
            set.binary_search_by_key(&value, |temporary| temporary.value).ok()
        } else {
            set.iter().position(|temporary| temporary.value == value)
        };
        at.map(|at| set[at].held)
    }
}

/// One slot.
pub(crate) struct Slot {
    /// `None` before its first `store`.
    pub(crate) word: Option<(u64, WordTag)>,
    /// Whether it holds an argument, or anything stored it since the setup.
    pub(crate) written: bool,
}

/// One temporary.
pub(crate) struct Temporary {
    pub(crate) value: ValueId,
    pub(crate) held: Held,
}

/// Where the run stands: the running frame, its function's body and the block it is in.
pub(crate) struct Standing<'s> {
    pub(crate) body: &'s LlBody,
    pub(crate) block: &'s LlBlock,
    pub(crate) frame: &'s Frame,
}

impl Standing<'_> {
    /// `value`'s name, with its `%`.
    pub(crate) fn name(&self, value: ValueId) -> String {
        name_in(self.body, value)
    }
}

/// What a temporary holds. LLVM has no instruction that makes a `Nat` an `Int` or an `Int` a `Nat`, so a converted
/// word keeps the tag it had. It reads the same under either: the conversion refuses one past `i64::MAX`.
#[derive(Clone, Copy)]
pub(crate) enum Held {
    Word(u64, WordTag),
    Bit(bool),
    /// An overflow intrinsic's word, with its tag, and its overflow bit.
    Pair(u64, WordTag, bool),
}

impl Stepper {
    /// A run of `module`'s first function, main, which calls the others. Its runtime is `Runtime::new(caps)`: the
    /// frames are on the heap, so no host stack bounds its depth below `caps.stack`. `messages` is the program's
    /// `Program::fail_messages`, so a `rt_fail` faults with the text its ordinal names.
    #[must_use]
    pub fn new(module: Rc<LlModule>, caps: Caps, messages: Vec<String>) -> Stepper {
        let shapes = module.functions.iter().map(|function| Shape::of(&function.body)).collect();
        let mut rt = Runtime::new(caps);
        rt.messages = messages;
        let mut stepper =
            Stepper { module, shapes, frames: Vec::new(), rt, frame_bytes: 0, steps: 0, fault_pc: None, end: None };
        stepper.end = stepper.enter(0, Vec::new()).err();
        stepper
    }

    /// Runs the next instruction, and is true when it completed. Once the run has ended it changes
    /// nothing and is false, until `raise_caps` continues a pause.
    pub fn step(&mut self) -> bool {
        if self.end.is_some() {
            return false;
        }
        let wrote = self.frames.last_mut().and_then(|frame| frame.wrote.take());
        match self.advance() {
            Ok(end) => {
                self.steps += 1;
                self.end = end;
                true
            }
            Err(end) => {
                // The last step that completed is still the last step.
                if let Some(frame) = self.frames.last_mut() {
                    frame.wrote = wrote;
                }
                self.end = Some(end);
                false
            }
        }
    }

    /// Steps until `budget` steps have completed or the run ends: the number that completed.
    pub fn run(&mut self, budget: u64) -> u64 {
        let mut done = 0;
        while done < budget && self.step() {
            done += 1;
        }
        done
    }

    /// Why the run ended, or `None` while it can step.
    #[must_use]
    pub fn status(&self) -> Option<&LlvmEnd> {
        self.end.as_ref()
    }

    /// The instructions completed, runtime calls and main's `ret` included.
    #[must_use]
    pub fn steps_taken(&self) -> u64 {
        self.steps
    }

    /// The line, by its index in `LlModule::lines`, of the instruction about to run, or of the one the run ended
    /// at: main's `ret`, the call a cap refused, or the instruction that could not be stepped. A run that could
    /// not start stands at line 0.
    #[must_use]
    pub fn at(&self) -> u32 {
        self.lines().next().unwrap_or(0)
    }

    /// How many calls are in progress, main's included.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    /// `at` for each frame, top first; in a caller, the call it waits on.
    pub(crate) fn lines(&self) -> impl Iterator<Item = u32> {
        self.frames.iter().rev().map(|frame| self.line(frame))
    }

    /// `None` in a run that could not start, or that has left its function's blocks.
    pub(crate) fn standing(&self) -> Option<Standing<'_>> {
        let frame = self.frames.last()?;
        let body = &self.module.functions.get(frame.function)?.body;
        Some(Standing { body, block: body.blocks.get(frame.block)?, frame })
    }

    /// Installs `caps`. A run paused at a cap goes on: the refused call runs again on the next `step`. At a
    /// steps, stack or heap pause the runtime first undoes the count that call made, so the repeat does not
    /// count it twice; a call refused at the frame-memory cap reached no runtime method. At any other end
    /// only the caps change.
    pub fn raise_caps(&mut self, caps: Caps) {
        let paused = matches!(self.end, Some(LlvmEnd::Capped(_)));
        // `raise_cap` undoes a count only while the runtime holds a stop, which only a steps, stack or heap
        // pause leaves; anywhere else it installs the caps alone, and `Alloc` names the refusal that
        // counted nothing.
        let refused = if paused { self.refused_runtime_call() } else { None };
        self.rt.raise_cap(caps, refused.unwrap_or(Tripped::Alloc));
        if paused {
            self.end = None;
        }
    }

    /// The runtime call the run stands at, as `Runtime::raise_cap` names a call a cap refused; `None` when it
    /// stands at a call no cap refuses or at no runtime call.
    fn refused_runtime_call(&self) -> Option<Tripped> {
        let frame = self.frames.last()?;
        match block_of(&self.module, frame)?.insts.get(frame.inst)? {
            LlInst::CallRt { f, .. } => refusal(*f).map(|(tripped, _)| tripped),
            _ => None,
        }
    }

    /// The runtime that answered the run's calls: its heap, its counters and its stops.
    #[must_use]
    pub fn runtime(&self) -> &Runtime<VecTags<WordTag>> {
        &self.rt
    }

    /// The line of the instruction `frame` runs next.
    fn line(&self, frame: &Frame) -> u32 {
        let line = block_of(&self.module, frame).map_or(0, |block| block.first_line + 1 + frame.inst);
        u32::try_from(line).unwrap_or(u32::MAX)
    }

    /// Runs the next instruction: `Ok` when it completed, holding the end when it ended the run, and
    /// `Err` with the end when it did not complete.
    fn advance(&mut self) -> Result<Option<LlvmEnd>, LlvmEnd> {
        let module = Rc::clone(&self.module);
        let frame = self.frames.last_mut().ok_or_else(|| broken("no frame is running"))?;
        let function = function_of(&module, frame)?;
        let block = block_of(&module, frame)
            .ok_or_else(|| broken(format!("{} has no block {}", function.name, frame.block)))?;
        let inst = block
            .insts
            .get(frame.inst)
            .ok_or_else(|| broken(format!("{} ends with no branch or return", block.name)))?;
        let mut at = At { body: &function.body, frame };
        match inst {
            LlInst::Alloca { slot } => at.make_slot(*slot)?,
            LlInst::Load { dst, slot } => {
                let (word, tag) = at.slot(*slot)?.word.ok_or_else(|| at.unset(*slot))?;
                at.set(*dst, Held::Word(word, tag))?;
            }
            LlInst::Store { value, slot } => {
                let word = at.word(*value)?;
                // The setup stores a zero in every slot that holds no argument, which writes nothing yet.
                let written = block.kind != LlBlockKind::Prologue || matches!(value, LlOperand::Param(_));
                *at.slot(*slot)? = Slot { word: Some(word), written };
                at.frame.wrote = Some(*slot);
            }
            LlInst::Br { to } => return at.branch(*to).map(|()| None),
            LlInst::CondBr { cond, then, otherwise } => {
                let to = if at.bit(*cond)? { *then } else { *otherwise };
                return at.branch(to).map(|()| None);
            }
            LlInst::CallRt { dst, f, args } => {
                let args = at.words(args)?;
                return self.call_runtime(block, *f, *dst, &args).map(|()| None);
            }
            LlInst::CallSub { dst: _, callee, args } => {
                let args = at.words(args)?;
                return self.enter(*callee as usize, args).map(|()| None);
            }
            LlInst::Ret { value } => {
                let word = at.word(*value)?;
                return self.leave(word);
            }
            LlInst::CallIntrinsic { dst, f, x, y } => {
                let ((x, _), (y, _)) = (at.word(*x)?, at.word(*y)?);
                at.set(*dst, intrinsic(*f, x, y))?;
            }
            LlInst::Extract { dst, pair, part } => {
                let Held::Pair(word, tag, flag) = at.held(*pair)? else {
                    return Err(at.wrong_kind(*pair, "a pair"));
                };
                let half = match part {
                    LlPart::Word => Held::Word(word, tag),
                    LlPart::Flag => Held::Bit(flag),
                };
                at.set(*dst, half)?;
            }
            LlInst::Icmp { dst, pred, x, y } => {
                let ((x, _), (y, _)) = (at.word(*x)?, at.word(*y)?);
                at.set(*dst, Held::Bit(compare(*pred, x, y)))?;
            }
            LlInst::Zext { dst, bit } => {
                let bit = at.bit(*bit)?;
                at.set(*dst, Held::Word(u64::from(bit), WordTag::Value))?;
            }
            LlInst::Select { dst, cond, then, otherwise } => {
                let (word, tag) = at.word(if at.bit(*cond)? { *then } else { *otherwise })?;
                at.set(*dst, Held::Word(word, tag))?;
            }
            LlInst::And { dst, x, y } => {
                let both = at.bit(*x)? && at.bit(*y)?;
                at.set(*dst, Held::Bit(both))?;
            }
            LlInst::Sdiv { dst, x, y } => at.divide(*dst, "sdiv", *x, *y, i64::checked_div)?,
            LlInst::Srem { dst, x, y } => at.divide(*dst, "srem", *x, *y, i64::checked_rem)?,
        }
        at.frame.inst += 1;
        Ok(None)
    }

    /// Pushes a frame of the function at `function`, called with `args`, its first instruction next. A call whose
    /// frame would take the frames past `caps.mem` is refused before anything is pushed, so it leaves nothing to
    /// undo. The first frame is main's, which is neither counted nor refused.
    fn enter(&mut self, function: usize, args: Vec<(u64, WordTag)>) -> Result<(), LlvmEnd> {
        let (Some(callee), Some(shape)) = (self.module.functions.get(function), self.shapes.get(function)) else {
            return Err(broken(format!("the module has no function {function}")));
        };
        if u32::try_from(args.len()) != Ok(callee.body.params) {
            let params = callee.body.params;
            return Err(broken(format!("{} takes {params} words, not {}", callee.name, args.len())));
        }
        if !self.frames.is_empty() {
            let pushed = self.frame_bytes.saturating_add(shape.bytes);
            if pushed > self.rt.caps.mem {
                return Err(LlvmEnd::Capped(RxmCap::Mem));
            }
            self.frame_bytes = pushed;
        }
        self.frames.push(Frame {
            function,
            block: 0,
            inst: 0,
            params: args,
            slots: Vec::with_capacity(callee.body.slots.len()),
            temporaries: Vec::with_capacity(shape.temporaries),
            ascending: true,
            wrote: None,
        });
        Ok(())
    }

    /// The running frame's `ret`, with `word`. Main's ends the run, its frame kept as it returned. Any other's pops
    /// its frame and completes its caller's call with `word`.
    fn leave(&mut self, word: (u64, WordTag)) -> Result<Option<LlvmEnd>, LlvmEnd> {
        if self.frames.len() == 1 {
            return Ok(Some(self.main_returned(word.0)));
        }
        let left = self.frames.pop().and_then(|frame| self.shapes.get(frame.function));
        self.frame_bytes = self.frame_bytes.saturating_sub(left.map_or(0, |shape| shape.bytes));
        let module = Rc::clone(&self.module);
        let caller = self.frames.last_mut().ok_or_else(|| broken("a return left no frame"))?;
        let function = function_of(&module, caller)?;
        let call = block_of(&module, caller).and_then(|block| block.insts.get(caller.inst));
        let Some(LlInst::CallSub { dst, .. }) = call else {
            return Err(broken(format!("{} waits on no call", function.name)));
        };
        At { body: &function.body, frame: caller }.set(*dst, Held::Word(word.0, word.1))?;
        caller.inst += 1;
        Ok(None)
    }

    /// The end of a run whose main returned `result`: the latched fault if a runtime call faulted, as the
    /// JIT's driver reports it, and otherwise the result word with the heap.
    fn main_returned(&self, result: u64) -> LlvmEnd {
        match &self.rt.fault {
            Some(why) => LlvmEnd::Fault { pc: self.fault_pc, why: why.clone() },
            None => LlvmEnd::Ran(RxmOutcome { result, heap: self.rt.heap().cells().to_vec() }),
        }
    }

    /// A call of runtime import `import` in `block`, answered by the `Runtime` method its `rt_*` function calls. A
    /// call refused at a cap does not complete: its result is not set and the run stands at it.
    fn call_runtime(
        &mut self,
        block: &LlBlock,
        import: RtFn,
        dst: Option<ValueId>,
        args: &[(u64, WordTag)],
    ) -> Result<(), LlvmEnd> {
        if args.len() != import.word_params() || dst.is_some() != import.returns_word() {
            return Err(broken(format!("{} does not call {} with its signature", block.name, import.symbol())));
        }
        let mut words = [(0, WordTag::Value); 2];
        for (word, arg) in words.iter_mut().zip(args) {
            *word = *arg;
        }
        let faulted = self.rt.fault.is_some();
        let result = answer(&mut self.rt, import, words);
        if self.rt.hit_cap {
            let (_, cap) =
                refusal(import).ok_or_else(|| broken(format!("{} stopped the run at a cap", import.symbol())))?;
            return Err(LlvmEnd::Capped(cap));
        }
        let module = Rc::clone(&self.module);
        let frame = self.frames.last_mut().ok_or_else(|| broken("no frame is running"))?;
        if let (Some((word, tag)), Some(dst)) = (result, dst) {
            At { body: &function_of(&module, frame)?.body, frame }.set(dst, Held::Word(word, tag))?;
        }
        if !faulted && self.rt.fault.is_some() {
            self.fault_pc = pc_of(block);
        }
        frame.inst += 1;
        Ok(())
    }
}

/// The running frame with its function's body, which names what the frame holds.
struct At<'m, 'f> {
    body: &'m LlBody,
    frame: &'f mut Frame,
}

impl At<'_, '_> {
    /// The running block's `alloca` of `slot`, which must be the next of the body's slots.
    fn make_slot(&mut self, slot: ValueId) -> Result<(), LlvmEnd> {
        if self.body.slots.get(self.frame.slots.len()) != Some(&slot) {
            return Err(broken(format!("{} is not the next slot to make", self.name(slot))));
        }
        self.frame.slots.push(Slot { word: None, written: false });
        Ok(())
    }

    /// The slot `value` names, once its `alloca` has made it.
    fn slot(&mut self, value: ValueId) -> Result<&mut Slot, LlvmEnd> {
        let slots = &self.body.slots;
        // The writer numbers a function's slots first, so a slot's id is its place there. The search is for a module
        // that does not.
        let place = value as usize;
        let named = slots.get(place) == Some(&value);
        let slot = if named { Some(place) } else { slots.iter().position(|&slot| slot == value) };
        match slot.filter(|&slot| slot < self.frame.slots.len()) {
            Some(slot) => Ok(&mut self.frame.slots[slot]),
            None => Err(broken(format!("{} is no slot of this frame", self.name(value)))),
        }
    }

    /// What temporary `value` holds.
    fn held(&self, value: ValueId) -> Result<Held, LlvmEnd> {
        self.frame.held(value).ok_or_else(|| self.unset(value))
    }

    fn bit(&self, value: ValueId) -> Result<bool, LlvmEnd> {
        match self.held(value)? {
            Held::Bit(bit) => Ok(bit),
            Held::Word(..) | Held::Pair(..) => Err(self.wrong_kind(value, "an i1")),
        }
    }

    fn word(&self, operand: LlOperand) -> Result<(u64, WordTag), LlvmEnd> {
        match operand {
            LlOperand::Const(n) => Ok((n, WordTag::Value)),
            LlOperand::Int(v) => Ok((v.cast_unsigned(), WordTag::Signed)),
            LlOperand::Param(n) => {
                let param = (n as usize).checked_sub(1).and_then(|n| self.frame.params.get(n));
                param.copied().ok_or_else(|| broken(format!("%{n} is no parameter of the setup")))
            }
            LlOperand::Value(value) => match self.held(value)? {
                Held::Word(word, tag) => Ok((word, tag)),
                Held::Bit(_) | Held::Pair(..) => Err(self.wrong_kind(value, "a word")),
            },
        }
    }

    fn words(&self, operands: &[LlOperand]) -> Result<Vec<(u64, WordTag)>, LlvmEnd> {
        operands.iter().map(|&operand| self.word(operand)).collect()
    }

    /// Sets temporary `value`, which nothing has set since the frame entered the current rxm instruction.
    fn set(&mut self, value: ValueId, held: Held) -> Result<(), LlvmEnd> {
        // An id past the last of an ascending list is not in it, so only another order needs the search.
        let ascending = self.frame.ascending && self.frame.temporaries.last().is_none_or(|last| last.value < value);
        if !ascending && self.frame.held(value).is_some() {
            return Err(broken(format!("{} is set twice", self.name(value))));
        }
        self.frame.ascending = ascending;
        self.frame.temporaries.push(Temporary { value, held });
        self.frame.wrote = Some(value);
        Ok(())
    }

    /// Goes to the block at `to`. An rxm instruction starts at its `i<pc>` block, and `exit` belongs to none, so
    /// entering either drops the last one's temporaries; a `cont` or `trap` block goes on with its own.
    fn branch(&mut self, to: u32) -> Result<(), LlvmEnd> {
        let to = to as usize;
        let block = self.body.blocks.get(to).ok_or_else(|| broken(format!("there is no block {to}")))?;
        match block.kind {
            LlBlockKind::Body | LlBlockKind::Exit => {
                self.frame.temporaries.clear();
                self.frame.ascending = true;
            }
            LlBlockKind::Cont | LlBlockKind::Trap => {}
            LlBlockKind::Prologue => return Err(broken(format!("a branch goes back to {}", block.name))),
        }
        self.frame.params = Vec::new();
        (self.frame.block, self.frame.inst) = (to, 0);
        Ok(())
    }

    /// `sdiv` or `srem`, which `divide` computes. LLVM leaves both undefined for a zero divisor and for the one
    /// quotient past `i64::MAX`, which the writer guards against.
    fn divide(
        &mut self,
        dst: ValueId,
        op: &str,
        x: LlOperand,
        y: LlOperand,
        divide: impl Fn(i64, i64) -> Option<i64>,
    ) -> Result<(), LlvmEnd> {
        let (x, y) = (self.word(x)?.0.cast_signed(), self.word(y)?.0.cast_signed());
        let word = divide(x, y).ok_or_else(|| broken(format!("{op} of {x} by {y} is undefined")))?;
        self.set(dst, Held::Word(word.cast_unsigned(), WordTag::Signed))
    }

    fn name(&self, value: ValueId) -> String {
        name_in(self.body, value)
    }

    fn unset(&self, value: ValueId) -> LlvmEnd {
        broken(format!("{} is read before it is set", self.name(value)))
    }

    fn wrong_kind(&self, value: ValueId, want: &str) -> LlvmEnd {
        broken(format!("{} is not {want}", self.name(value)))
    }
}

impl Shape {
    fn of(body: &LlBody) -> Shape {
        let temporaries = temporaries_room(body);
        let bytes = body.slots.len().saturating_add(temporaries).saturating_mul(FRAME_BYTES_PER_VALUE);
        Shape { temporaries, bytes: u64::try_from(bytes).unwrap_or(u64::MAX) }
    }
}

/// At least the temporaries `body` shows at once: the most any one rxm instruction can set, or its parameters if
/// more. A run enters only one side of a guard, and both sides count.
#[must_use]
pub fn temporaries_room(body: &LlBody) -> usize {
    // An rxm instruction's `cont` and `trap` blocks stand apart from its `i<pc>`, so its count is gathered by pc.
    let mut set: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for block in &body.blocks {
        if let Some(pc) = block.pc {
            *set.entry(pc).or_default() += block.insts.iter().filter(|inst| sets_a_temporary(inst)).count();
        }
    }
    set.into_values().max().unwrap_or(0).max(body.params as usize)
}

fn sets_a_temporary(inst: &LlInst) -> bool {
    match inst {
        LlInst::Load { .. }
        | LlInst::CallSub { .. }
        | LlInst::CallIntrinsic { .. }
        | LlInst::Extract { .. }
        | LlInst::Icmp { .. }
        | LlInst::Zext { .. }
        | LlInst::Select { .. }
        | LlInst::And { .. }
        | LlInst::Sdiv { .. }
        | LlInst::Srem { .. } => true,
        LlInst::CallRt { dst, .. } => dst.is_some(),
        LlInst::Alloca { .. }
        | LlInst::Store { .. }
        | LlInst::Br { .. }
        | LlInst::CondBr { .. }
        | LlInst::Ret { .. } => false,
    }
}

fn function_of<'m>(module: &'m LlModule, frame: &Frame) -> Result<&'m LlFunction, LlvmEnd> {
    module.functions.get(frame.function).ok_or_else(|| broken(format!("the module has no function {}", frame.function)))
}

/// The block `frame` stands in.
fn block_of<'m>(module: &'m LlModule, frame: &Frame) -> Option<&'m LlBlock> {
    module.functions.get(frame.function)?.body.blocks.get(frame.block)
}

/// `value`'s name in `body`, with its `%`.
fn name_in(body: &LlBody, value: ValueId) -> String {
    body.values.get(value as usize).map_or_else(|| format!("value {value}"), |name| format!("%{name}"))
}

/// The rxm pc of `block`'s instructions.
pub(crate) fn pc_of(block: &LlBlock) -> Option<u32> {
    block.pc.and_then(|pc| u32::try_from(pc).ok())
}

/// `f` of `x` and `y`, as LLVM defines it on 64-bit words.
fn intrinsic(f: Intrinsic, x: u64, y: u64) -> Held {
    let signed = |(word, flag): (i64, bool)| Held::Pair(word.cast_unsigned(), WordTag::Signed, flag);
    match f {
        Intrinsic::UaddSat => Held::Word(x.saturating_add(y), WordTag::Value),
        Intrinsic::UsubSat => Held::Word(x.saturating_sub(y), WordTag::Value),
        Intrinsic::UmulOverflow => {
            let (word, flag) = x.overflowing_mul(y);
            Held::Pair(word, WordTag::Value, flag)
        }
        Intrinsic::SaddOverflow => signed(x.cast_signed().overflowing_add(y.cast_signed())),
        Intrinsic::SsubOverflow => signed(x.cast_signed().overflowing_sub(y.cast_signed())),
        Intrinsic::SmulOverflow => signed(x.cast_signed().overflowing_mul(y.cast_signed())),
    }
}

fn compare(pred: LlPred, x: u64, y: u64) -> bool {
    let (signed_x, signed_y) = (x.cast_signed(), y.cast_signed());
    match pred {
        LlPred::Eq => x == y,
        LlPred::Ne => x != y,
        LlPred::Ult => x < y,
        LlPred::Ule => x <= y,
        LlPred::Ugt => x > y,
        LlPred::Uge => x >= y,
        LlPred::Slt => signed_x < signed_y,
        LlPred::Sle => signed_x <= signed_y,
        LlPred::Sgt => signed_x > signed_y,
        LlPred::Sge => signed_x >= signed_y,
    }
}

fn broken(why: impl Into<String>) -> LlvmEnd {
    LlvmEnd::Broken(why.into())
}

#[cfg(test)]
mod tests {
    use redextape_core::core::BinOp;
    use redextape_core::tm::{DEFAULT_CAPS, Instr, Program, Reg};
    use redextape_native::llvm_text;

    use super::*;

    /// A frame's bytes do not count its parameters, so it holds none once its setup, their only reader, has ended.
    #[test]
    fn a_frame_drops_its_parameters_with_its_setup() {
        let (a0, rr) = (Reg::Arg(0), Reg::Rr);
        let code = vec![Instr::Jmp("main".into()), Instr::Mov(rr, a0), Instr::Ret, Instr::Li(a0, 7)];
        let code = code.into_iter().chain([Instr::Call("f".into()), Instr::Halt]).collect();
        let prog = Program { code, labels: vec![("f".into(), 1), ("main".into(), 3)] };
        let mut stepper = Stepper::new(Rc::new(llvm_text(&prog).unwrap()), DEFAULT_CAPS, Vec::new());
        let mut held = Vec::new();
        while stepper.step() {
            let Some(standing) = stepper.standing().filter(|standing| standing.frame.function == 1) else { continue };
            let in_setup = standing.block.kind == LlBlockKind::Prologue;
            held.push((in_setup, standing.frame.params.capacity() > 0));
        }
        held.dedup();
        assert_eq!(held, [(true, true), (false, false)], "in the setup, and whether it holds its parameter");
    }

    /// `select` passes on one of two words, so the tag goes with it. The writer selects only between `Nat`s, so this
    /// takes a module it did not write.
    #[test]
    fn a_select_keeps_the_tag_of_the_word_it_takes() {
        let code = vec![Instr::Li(Reg::Rr, 7), Instr::Halt];
        for (x, want) in [(0, ((-3i64).cast_unsigned(), WordTag::Signed)), (1, (u64::MAX, WordTag::Value))] {
            let mut module = llvm_text(&Program { code: code.clone(), labels: vec![] }).unwrap();
            let body = &mut module.functions[0].body;
            let cond = u32::try_from(body.values.len()).unwrap();
            let dst = cond + 1;
            body.values.extend(["cond", "dst"].map(String::from));
            body.blocks[1].insts = vec![
                LlInst::Icmp { dst: cond, pred: LlPred::Eq, x: LlOperand::Const(x), y: LlOperand::Const(0) },
                LlInst::Select { dst, cond, then: LlOperand::Int(-3), otherwise: LlOperand::Const(u64::MAX) },
            ];
            let mut stepper = Stepper::new(Rc::new(module), DEFAULT_CAPS, Vec::new());
            stepper.run(u64::MAX);
            let held = stepper.standing().and_then(|standing| standing.frame.held(dst));
            assert!(matches!(held, Some(Held::Word(word, tag)) if (word, tag) == want), "not {want:?}");
        }
    }

    /// A lookup is a binary search only while the ids ascend, so a run of what the writer makes must keep them
    /// ascending: across the guards of a signed division, and in a call that loads eight arguments.
    #[test]
    fn a_run_of_the_writers_module_keeps_its_temporaries_ascending() {
        let (a0, rr) = (Reg::Arg(0), Reg::Rr);
        let mut code = vec![Instr::Jmp("main".into()), Instr::Mov(rr, Reg::Arg(7)), Instr::Ret];
        code.extend((0..8).map(|n| Instr::LiInt(Reg::Arg(n), 7)));
        let ops = [BinOp::Mul, BinOp::Lt, BinOp::IMul, BinOp::IDiv, BinOp::IMod];
        code.extend(ops.map(|op| Instr::Bin(op, Reg::Loc(0), a0, a0)));
        code.extend([Instr::Call("f".into()), Instr::Cons(rr, a0, a0), Instr::Halt]);
        let prog = Program { code, labels: vec![("f".into(), 1), ("main".into(), 3)] };
        let mut stepper = Stepper::new(Rc::new(llvm_text(&prog).unwrap()), DEFAULT_CAPS, Vec::new());
        let mut most = 0;
        while stepper.step() {
            for frame in &stepper.frames {
                let ids: Vec<ValueId> = frame.temporaries.iter().map(|temporary| temporary.value).collect();
                assert!(ids.is_sorted_by(|a, b| a < b), "line {}: out of order: {ids:?}", stepper.at());
                assert!(frame.ascending, "line {}: in order but not marked so: {ids:?}", stepper.at());
                most = most.max(ids.len());
            }
        }
        assert!(matches!(stepper.status(), Some(LlvmEnd::Ran(_))), "{:?}", stepper.status());
        assert!(most >= 8, "precondition: the call holds an argument in each of eight temporaries, not {most}");
    }
}
