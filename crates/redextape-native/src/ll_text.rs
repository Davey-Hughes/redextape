//! Our own LLVM IR text writer: the lowering walk's third sink, which prints the module `llvm.rs` builds
//! through inkwell as LLVM itself prints it, for a page that has no LLVM to ask. It builds for wasm32 under
//! the `ll` feature, with neither inkwell nor Cranelift.
//!
//! Each instruction line is printed from an instruction value (`ll_inst`), which the module keeps beside its
//! lines, so that a stepper runs what the text says.
//!
//! Nothing compiles this text: the compiler builds its IR with inkwell's builder, and this writer exists only
//! so the browser can show that IR and step it. Two checks keep the two from parting. A native test holds the text to
//! the `.ll` snapshots, LLVM's own print of inkwell's module as built; and with both `llvm` and `ll` a test
//! requires the text to be LLVM's print of inkwell's module, comments included, for programs no snapshot
//! holds too, and has LLVM parse and verify it into a module that prints the same up to `; preds =` order.
//!
//! The text is the module as built, before any pass, at `O0`-`O3`, which build the same module; `Os` and
//! `Oz` differ only by their function attributes. It is for x86-64 Linux with the generic CPU, the machine
//! the snapshots are printed for, since the module names its target.
//!
//! What the writer copies from LLVM, each of which a snapshot comparison catches if it moves:
//!
//! * **Names.** A name already taken in its symbol table (one per function for blocks and values, one per
//!   module for functions) gets the table's next number, as LLVM's `ValueSymbolTable::makeUniqueName` does:
//!   `%cons`, `%cons1`, `%guard2`, `cont4`, with a `.` before the number for a function. So names are taken
//!   in the order inkwell creates them.
//! * **Order.** Blocks print in creation order: `prologue`, one `i<pc>` per body instruction, `exit`, then
//!   each guard's `cont` block in the order the walk made them.
//! * **Predecessors.** A block's `; preds =` comment lists the branches to it newest first, LLVM's use-list
//!   order.
//! * **The intrinsics' attributes**, which LLVM attaches to an intrinsic's declaration by itself, as the
//!   pinned release spells them.
//!
//! A function's name is the one `llvm.rs` gives it, not a rule copied from LLVM: `shared::llvm_function_name`,
//! the rxm label with a `$` in front of one that takes LLVM's intrinsic prefix `llvm.`, so a `fn llvm`
//! labelled `llvm.0` prints as `@"$llvm.0"`. A view that shows this text beside the rxm listing finds a line's
//! instruction by the line's pc, never by a name, and `LlFunction::label` keeps the rxm label beside the
//! printed name.

use std::collections::HashSet;
use std::fmt::Write;

use redextape_core::core::{BinOp, NodeId};
use redextape_core::tm::{LowerError, Program, Reg, reg_str};
use redextape_core::trace::ArithFault;

use crate::analysis::{Subroutine, partition};
use crate::ll_inst::{Intrinsic, LlBlock, LlBlockKind, LlBody, LlInst, LlOperand, LlPart, LlPred, ValueId};
use crate::lower::{
    Banks, BodyPos, LowerFault, LowerProgram, LowerSink, div_mod_fault, lower_subroutine, signed_checked_bin_fault,
};
use crate::rt_imports::RtFn;
use crate::shared::{MAX_REGISTERS, llvm_function_name, param_count, reg_over_cap};

/// The data layout LLVM gives x86-64 Linux, which `llvm.rs` sets from its target machine before it builds
/// anything; it decides the `align 8` on every slot.
const DATA_LAYOUT: &str = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128";
const TRIPLE: &str = "x86_64-unknown-linux-gnu";
/// The attributes LLVM attaches to the arithmetic intrinsics, all the same set, in the pinned
/// release's spelling (`snapshots/llvm-version.txt`).
const INTRINSIC_ATTRS: &str =
    "nocallback nocreateundeforpoison nofree nosync nounwind speculatable willreturn memory(none)";
/// The column LLVM pads a block's label to before its `; preds` comment.
const PREDS_COLUMN: usize = 50;

/// One line of the module's text, with the rxm instruction it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlLine {
    pub text: String,
    /// The code index (pc) of the instruction whose lowering wrote the line: its `i<pc>` label, what the
    /// walk emitted for it and the `cont` blocks its guards made. `None` for every other line: the header lines,
    /// the declarations and each intrinsic's `; Function Attrs` comment, a function's `define` line, its
    /// `prologue` and `exit` blocks and closing `}`, the `attributes` line, and the blank lines.
    pub pc: Option<usize>,
}

/// One defined function of the module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlFunction {
    /// Its name as the text prints it, after `@`: `"$main"`, `fact.0`, and `"$llvm.0"` for the label `llvm.0`,
    /// which takes LLVM's intrinsic prefix.
    pub name: String,
    /// The rxm subroutine it was built from, as `partition` names it: `$main`, `fact.0`, `llvm.0`.
    pub label: String,
    /// The index of its `define` line in `LlModule::lines`.
    pub first_line: usize,
    pub body: LlBody,
}

/// `prog`'s LLVM module as built, as lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlModule {
    pub lines: Vec<LlLine>,
    pub functions: Vec<LlFunction>,
}

impl LlModule {
    /// The whole text, each line ended by a newline, as LLVM prints a module.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        for line in &self.lines {
            out.push_str(&line.text);
            out.push('\n');
        }
        out
    }
}

/// `prog`'s LLVM module as `llvm::build_module` builds it for x86-64 Linux at `O0`-`O3`, as LLVM prints it.
///
/// # Errors
/// `LowerError::Unsupported` when `partition` rejects `prog`, when a register index reaches
/// `MAX_REGISTERS`, or when the walk cannot lower a subroutine, which the native backends refuse too; and
/// when a subroutine's name is empty up to a NUL, which the LLVM backend names apart and the Cranelift
/// backends do not, or when two are `llvm` up to a NUL, which LLVM numbers into its intrinsic prefix.
pub fn llvm_text(prog: &Program) -> Result<LlModule, LowerError> {
    if reg_over_cap(prog) {
        return Err(unsupported(format!("register index exceeds MAX_REGISTERS ({MAX_REGISTERS})")));
    }
    let subs = partition(prog)?;
    let mut globals = SymbolTable::default();
    // `declare_rt`, then `declare_sat`, then `declare_subroutines`: the order `build_module` adds them in,
    // which decides who keeps a contested name.
    for f in RtFn::ALL {
        globals.take(f.symbol(), true);
    }
    for intrinsic in Intrinsic::ALL {
        globals.take(intrinsic.name(), true);
    }
    // inkwell hands LLVM the name `llvm.rs` gives it up to its first NUL, so that is the name LLVM uniques and
    // prints. An empty one, which `parse_rxm` reads from a label that starts with a NUL, leaves the function
    // unnamed and numbered, which this writer does not follow.
    let mut names = Vec::with_capacity(subs.len());
    for sub in &subs {
        let given = llvm_function_name(&sub.name);
        let name = given.split('\0').next().unwrap_or_default();
        if name.is_empty() {
            return Err(unsupported(format!("a subroutine named {:?} has no name before its NUL", sub.name)));
        }
        names.push(globals.take(name, true));
    }
    // Only a label that takes the prefix is renamed, so two that are `llvm` up to a NUL both reach LLVM as
    // `llvm`, and LLVM numbers the second `llvm.1`, which takes it. LLVM refuses a body under that name, so
    // `llvm.rs`'s module fails to verify and the backend refuses the program; this text would be a module LLVM
    // rejects.
    if let Some((sub, name)) = subs.iter().zip(&names).find(|(_, name)| name.starts_with("llvm.")) {
        return Err(unsupported(format!(
            "LLVM would name the subroutine {:?} `{name}`, which takes its intrinsic prefix `llvm.`",
            sub.name
        )));
    }

    let mut out = Out::default();
    out.plain("; ModuleID = 'redextape'");
    out.plain("source_filename = \"redextape\"");
    out.plain(&format!("target datalayout = \"{DATA_LAYOUT}\""));
    out.plain(&format!("target triple = \"{TRIPLE}\""));
    for f in RtFn::ALL {
        let ret = if f.returns_word() { "i64" } else { "void" };
        let params = std::iter::once("ptr").chain(std::iter::repeat_n("i64", f.word_params())).collect::<Vec<_>>();
        out.plain("");
        out.plain(&format!("declare {ret} @{}({})", quoted(f.symbol()), params.join(", ")));
    }
    for intrinsic in Intrinsic::ALL {
        out.plain("");
        out.plain(&format!("; Function Attrs: {INTRINSIC_ATTRS}"));
        out.plain(&format!("declare {} @{}(i64, i64) #0", intrinsic.ret(), intrinsic.name()));
    }

    let arity = |entry: usize| subs.iter().find(|s| s.entry == entry).map(param_count);
    let callee = |entry: usize| subs.iter().position(|s| s.entry == entry).map(index);
    let names: Vec<String> = names.iter().map(|name| quoted(name)).collect();
    let mut functions = Vec::with_capacity(subs.len());
    let lowering = LowerProgram::new(prog);
    for (sub, name) in subs.iter().zip(&names) {
        out.plain("");
        let first_line = out.lines.len();
        let body = write_function(&mut out, &lowering, sub, name, &names, &arity, &callee)?;
        functions.push(LlFunction { name: name.clone(), label: sub.name.clone(), first_line, body });
    }
    out.plain("");
    out.plain(&format!("attributes #0 = {{ {INTRINSIC_ATTRS} }}"));
    Ok(LlModule { lines: out.lines, functions })
}

/// The lines written so far.
#[derive(Default)]
struct Out {
    lines: Vec<LlLine>,
}

impl Out {
    fn plain(&mut self, text: &str) {
        self.lines.push(LlLine { text: text.to_string(), pc: None });
    }
}

/// One LLVM symbol table: the names taken in it and its counter for the next unique number, which every
/// clash in the table advances, whichever name clashed.
#[derive(Default)]
struct SymbolTable {
    taken: HashSet<String>,
    last_unique: u32,
}

impl SymbolTable {
    /// The name `base` gets, as LLVM gives it: `base` when it is free, else `base` and the counter's next
    /// value that makes it free, joined by a `.` for a `global`.
    fn take(&mut self, base: &str, global: bool) -> String {
        if self.taken.insert(base.to_string()) {
            return base.to_string();
        }
        loop {
            self.last_unique += 1;
            let candidate =
                if global { format!("{base}.{}", self.last_unique) } else { format!("{base}{}", self.last_unique) };
            if self.taken.insert(candidate.clone()) {
                return candidate;
            }
        }
    }
}

/// `name` as LLVM writes an identifier: bare when every character is a letter, a digit, `-`, `.` or `_`
/// and the first is not a digit, else in quotes, as `printEscapedString` writes them: `\` doubled, and `"`
/// and every byte outside printable ASCII as `\` and two hex digits.
fn quoted(name: &str) -> String {
    let bare = !name.is_empty()
        && !name.as_bytes()[0].is_ascii_digit()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'));
    if bare {
        return name.to_string();
    }
    let mut out = String::from("\"");
    for b in name.bytes() {
        if b == b'\\' {
            out.push_str("\\\\");
        } else if b == b'"' || !(0x20..0x7f).contains(&b) {
            let _ = write!(out, "\\{b:02X}");
        } else {
            out.push(char::from(b));
        }
    }
    out.push('"');
    out
}

fn unsupported(what: String) -> LowerError {
    LowerError::Unsupported { node: NodeId::default(), what }
}

/// An index as an instruction value holds it. A program reaches memory's end long before `u32`'s.
fn index(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// One block and the blocks that branch to it, oldest branch first. `block.first_line` is 0 until
/// `write_function` prints the block.
struct Block {
    block: LlBlock,
    preds: Vec<u32>,
}

/// The function being written: the `LowerSink` that spells the walk's operations as LLVM's instructions.
struct FnWriter<'c> {
    /// Where `finish` leaves the function, for `write_function` to print.
    done: &'c mut Option<Written>,
    names: SymbolTable,
    values: Vec<String>,
    blocks: Vec<Block>,
    /// The block the walk is writing into.
    at: u32,
    /// One block per `body` entry, in `body`'s order, so a `BodyPos` indexes it.
    body_blocks: Vec<u32>,
    exit: u32,
    /// How many of `slots` are `Arg`s'.
    args: usize,
    /// The slots: `a<i>` per `Arg`, `r<i>` per `Loc`, then `rr`.
    slots: Vec<ValueId>,
    callee: &'c dyn Fn(usize) -> Option<u32>,
}

/// What a finished `FnWriter` leaves: the values' names, the slots and the blocks.
struct Written {
    values: Vec<String>,
    slots: Vec<ValueId>,
    blocks: Vec<Block>,
}

impl FnWriter<'_> {
    fn value(&mut self, base: &str) -> ValueId {
        let name = self.names.take(base, false);
        self.values.push(quoted(&name));
        index(self.values.len() - 1)
    }

    fn block(&mut self, base: &str, kind: LlBlockKind, pc: Option<usize>) -> u32 {
        let name = quoted(&self.names.take(base, false));
        self.blocks.push(Block { block: LlBlock { name, kind, pc, insts: Vec::new(), first_line: 0 }, preds: vec![] });
        index(self.blocks.len() - 1)
    }

    fn emit(&mut self, inst: LlInst) {
        self.blocks[self.at as usize].block.insts.push(inst);
    }

    /// The pc of the block the walk is writing into.
    fn pc(&self) -> Option<usize> {
        self.blocks[self.at as usize].block.pc
    }

    fn slot(&self, r: Reg) -> Option<ValueId> {
        let (args, rest) = self.slots.split_at(self.args);
        let (rr, locals) = rest.split_last()?;
        match r {
            Reg::Loc(n) => locals.get(n as usize).copied(),
            Reg::Arg(n) => args.get(n as usize).copied(),
            Reg::Rr => Some(*rr),
        }
    }

    /// Make the slot `r`, holding `init`.
    fn make_slot(&mut self, r: Reg, init: LlOperand) {
        let slot = self.value(&reg_str(r));
        self.emit(LlInst::Alloca { slot });
        self.emit(LlInst::Store { value: init, slot });
        self.slots.push(slot);
    }

    fn br(&mut self, to: u32) {
        self.emit(LlInst::Br { to });
        self.blocks[to as usize].preds.push(self.at);
    }

    /// `br i1 cond, then, otherwise`. The order of the two `preds` pushes cannot show in the text: it matters only
    /// when both targets are one block, whose list then names this block twice either way.
    fn cond_br(&mut self, cond: ValueId, then: u32, otherwise: u32) {
        self.emit(LlInst::CondBr { cond, then, otherwise });
        self.blocks[otherwise as usize].preds.push(self.at);
        self.blocks[then as usize].preds.push(self.at);
    }

    fn icmp(&mut self, base: &str, pred: LlPred, x: LlOperand, y: LlOperand) -> ValueId {
        let dst = self.value(base);
        self.emit(LlInst::Icmp { dst, pred, x, y });
        dst
    }

    fn cmp(&mut self, pred: LlPred, x: LlOperand, y: LlOperand) -> LlOperand {
        let bit = self.icmp("cmp", pred, x, y);
        let dst = self.value("cmpw");
        self.emit(LlInst::Zext { dst, bit });
        LlOperand::Value(dst)
    }

    fn call_intrinsic(&mut self, base: &str, f: Intrinsic, x: LlOperand, y: LlOperand) -> ValueId {
        let dst = self.value(base);
        self.emit(LlInst::CallIntrinsic { dst, f, x, y });
        dst
    }

    fn call_overflow_pair(
        &mut self,
        intrinsic: Intrinsic,
        call_base: &str,
        res_base: &str,
        x: LlOperand,
        y: LlOperand,
    ) -> (ValueId, ValueId) {
        let pair = self.call_intrinsic(call_base, intrinsic, x, y);
        let mut extract = |part, base: &str| {
            let dst = self.value(base);
            self.emit(LlInst::Extract { dst, pair, part });
            dst
        };
        (extract(LlPart::Word, res_base), extract(LlPart::Flag, "ovf"))
    }

    fn emit_trap_branch(&mut self, cond: ValueId, fault: ArithFault) -> Result<(), LowerError> {
        let pc = self.pc();
        let trap_blk = self.block("trap", LlBlockKind::Trap, pc);
        let cont_blk = self.block("cont", LlBlockKind::Cont, pc);
        self.cond_br(cond, trap_blk, cont_blk);
        self.at = trap_blk;
        let _ = self.call_rt(RtFn::Trap, &[LlOperand::Const(fault.trap_code())])?;
        let exit = self.exit;
        self.br(exit);
        self.at = cont_blk;
        Ok(())
    }

    fn checked_nonneg(&mut self, x: LlOperand, fault: ArithFault) -> Result<LlOperand, LowerError> {
        let is_neg = self.icmp("neg", LlPred::Slt, x, LlOperand::Const(0));
        self.emit_trap_branch(is_neg, fault)?;
        Ok(x)
    }
}

impl LowerSink for FnWriter<'_> {
    type Value = LlOperand;
    type Callee = u32;
    type Error = LowerError;

    fn missing_entry(entry: usize) -> LowerFault {
        LowerFault(format!("no block for index {entry}"))
    }

    fn begin(&mut self, at: BodyPos) -> Result<(), LowerError> {
        self.at = self.body_blocks[at.get()];
        Ok(())
    }

    fn read(&mut self, r: Reg) -> Result<LlOperand, LowerError> {
        let Some(slot) = self.slot(r) else { return Ok(LlOperand::Const(0)) };
        let dst = self.value(&format!("{}.v", reg_str(r)));
        self.emit(LlInst::Load { dst, slot });
        Ok(LlOperand::Value(dst))
    }

    fn write(&mut self, r: Reg, value: LlOperand) -> Result<(), LowerError> {
        if let Some(slot) = self.slot(r) {
            self.emit(LlInst::Store { value, slot });
        }
        Ok(())
    }

    fn constant(&mut self, n: u64) -> Result<LlOperand, LowerError> {
        Ok(LlOperand::Const(n))
    }

    fn int_constant(&mut self, v: i64) -> Result<LlOperand, LowerError> {
        Ok(LlOperand::Int(v))
    }

    fn bin(&mut self, op: BinOp, x: LlOperand, y: LlOperand) -> Result<LlOperand, LowerError> {
        Ok(match op {
            BinOp::Add => LlOperand::Value(self.call_intrinsic("sadd", Intrinsic::UaddSat, x, y)),
            BinOp::Sub => LlOperand::Value(self.call_intrinsic("ssub", Intrinsic::UsubSat, x, y)),
            BinOp::Mul => {
                let (product, overflowed) = self.call_overflow_pair(Intrinsic::UmulOverflow, "mulo", "prod", x, y);
                let dst = self.value("smul");
                let (then, otherwise) = (LlOperand::Const(u64::MAX), LlOperand::Value(product));
                self.emit(LlInst::Select { dst, cond: overflowed, then, otherwise });
                LlOperand::Value(dst)
            }
            BinOp::Eq | BinOp::IEq => self.cmp(LlPred::Eq, x, y),
            BinOp::Ne | BinOp::INe => self.cmp(LlPred::Ne, x, y),
            BinOp::Lt => self.cmp(LlPred::Ult, x, y),
            BinOp::Le => self.cmp(LlPred::Ule, x, y),
            BinOp::Gt => self.cmp(LlPred::Ugt, x, y),
            BinOp::Ge => self.cmp(LlPred::Uge, x, y),
            BinOp::ILt => self.cmp(LlPred::Slt, x, y),
            BinOp::ILe => self.cmp(LlPred::Sle, x, y),
            BinOp::IGt => self.cmp(LlPred::Sgt, x, y),
            BinOp::IGe => self.cmp(LlPred::Sge, x, y),
            BinOp::Div | BinOp::Mod => return Err(div_mod_fault(op).into()),
            BinOp::IAdd | BinOp::ISub | BinOp::IMul | BinOp::IDiv | BinOp::IMod => {
                return Err(signed_checked_bin_fault(op).into());
            }
        })
    }

    fn signed_checked_bin(&mut self, op: BinOp, x: LlOperand, y: LlOperand) -> Result<LlOperand, LowerError> {
        match op {
            BinOp::IAdd | BinOp::ISub | BinOp::IMul => {
                let (intrinsic, call_base) = match op {
                    BinOp::IAdd => (Intrinsic::SaddOverflow, "addo"),
                    BinOp::ISub => (Intrinsic::SsubOverflow, "subo"),
                    _ => (Intrinsic::SmulOverflow, "mulo"),
                };
                let (res, ovf) = self.call_overflow_pair(intrinsic, call_base, "res", x, y);
                self.emit_trap_branch(ovf, ArithFault::Overflow)?;
                Ok(LlOperand::Value(res))
            }
            BinOp::IDiv | BinOp::IMod => {
                let is_zero = self.icmp("z", LlPred::Eq, y, LlOperand::Const(0));
                let zero_fault = if op == BinOp::IDiv { ArithFault::DivByZero } else { ArithFault::ModByZero };
                self.emit_trap_branch(is_zero, zero_fault)?;
                let is_min = self.icmp("min", LlPred::Eq, x, LlOperand::Const(i64::MIN.cast_unsigned()));
                let is_neg1 = self.icmp("neg1", LlPred::Eq, y, LlOperand::Const(u64::MAX));
                let is_ovf = self.value("ovf");
                self.emit(LlInst::And { dst: is_ovf, x: is_min, y: is_neg1 });
                self.emit_trap_branch(is_ovf, ArithFault::Overflow)?;
                let dst = self.value(if op == BinOp::IDiv { "div" } else { "rem" });
                self.emit(if op == BinOp::IDiv { LlInst::Sdiv { dst, x, y } } else { LlInst::Srem { dst, x, y } });
                Ok(LlOperand::Value(dst))
            }
            _ => Err(signed_checked_bin_fault(op).into()),
        }
    }

    fn nat_to_int(&mut self, x: LlOperand) -> Result<LlOperand, LowerError> {
        self.checked_nonneg(x, ArithFault::Overflow)
    }

    fn int_to_nat(&mut self, x: LlOperand) -> Result<LlOperand, LowerError> {
        self.checked_nonneg(x, ArithFault::NegativeNat)
    }

    fn call_rt(&mut self, f: RtFn, words: &[LlOperand]) -> Result<LlOperand, LowerError> {
        let dst = self.value(f.value_name());
        self.emit(LlInst::CallRt { dst: Some(dst), f, args: words.to_vec() });
        Ok(LlOperand::Value(dst))
    }

    fn call_rt_void(&mut self, f: RtFn, words: &[LlOperand]) -> Result<(), LowerError> {
        self.emit(LlInst::CallRt { dst: None, f, args: words.to_vec() });
        Ok(())
    }

    fn guard(&mut self, f: RtFn) -> Result<(), LowerError> {
        let signal = self.call_rt(f, &[])?;
        let trip = self.icmp("trip", LlPred::Ne, signal, LlOperand::Const(0));
        let cont = self.block("cont", LlBlockKind::Cont, self.pc());
        let exit = self.exit;
        self.cond_br(trip, exit, cont);
        self.at = cont;
        Ok(())
    }

    fn callee(&self, entry: usize) -> Option<u32> {
        (self.callee)(entry)
    }

    fn call_sub(&mut self, callee: u32, args: &[LlOperand]) -> Result<LlOperand, LowerError> {
        let dst = self.value("call");
        self.emit(LlInst::CallSub { dst, callee, args: args.to_vec() });
        Ok(LlOperand::Value(dst))
    }

    fn jump(&mut self, to: BodyPos) -> Result<(), LowerError> {
        let to = self.body_blocks[to.get()];
        self.br(to);
        Ok(())
    }

    fn jump_if_zero(&mut self, cond: LlOperand, target: BodyPos, next: BodyPos) -> Result<(), LowerError> {
        let is_zero = self.icmp("jz", LlPred::Eq, cond, LlOperand::Const(0));
        let (target, next) = (self.body_blocks[target.get()], self.body_blocks[next.get()]);
        self.cond_br(is_zero, target, next);
        Ok(())
    }

    fn ret(&mut self, value: LlOperand) -> Result<(), LowerError> {
        self.emit(LlInst::Ret { value });
        Ok(())
    }

    fn finish(self) -> Result<(), LowerError> {
        *self.done = Some(Written { values: self.values, slots: self.slots, blocks: self.blocks });
        Ok(())
    }
}

impl From<LowerFault> for LowerError {
    fn from(f: LowerFault) -> Self {
        unsupported(f.0)
    }
}

/// Write `sub` as the function `name`, as `llvm.rs`'s `LlvmSink` builds it, then print its blocks. `functions` are
/// the names a call prints, in `LlModule::functions`' order.
fn write_function(
    out: &mut Out,
    lowering: &LowerProgram<'_>,
    sub: &Subroutine,
    name: &str,
    functions: &[String],
    arity: &dyn Fn(usize) -> Option<u32>,
    callee: &dyn Fn(usize) -> Option<u32>,
) -> Result<LlBody, LowerError> {
    let mut done = None;
    lower_subroutine(lowering, sub, arity, |banks, body, entry| Ok(prologue(banks, body, entry, callee, &mut done)))?;
    let written = done.ok_or_else(|| unsupported(format!("subroutine `{}` was not written", sub.name)))?;
    let params = param_count(sub);
    let (blocks, preds): (Vec<LlBlock>, Vec<Vec<u32>>) = written.blocks.into_iter().map(|b| (b.block, b.preds)).unzip();
    let mut body = LlBody { params, values: written.values, slots: written.slots, blocks };

    let params = std::iter::once("ptr %0".to_string())
        .chain((1..=params).map(|n| format!("i64 %{n}")))
        .collect::<Vec<_>>()
        .join(", ");
    let linkage = if sub.entry == 0 { "" } else { "private " };
    out.plain(&format!("define {linkage}i64 @{name}({params}) {{"));
    for (k, preds) in preds.iter().enumerate() {
        if k > 0 {
            out.plain("");
        }
        body.blocks[k].first_line = out.lines.len();
        let block = &body.blocks[k];
        let mut label = format!("{}:", block.name);
        if k > 0 {
            let width = label.chars().count();
            label.push_str(&" ".repeat(PREDS_COLUMN.saturating_sub(width).max(1)));
            if preds.is_empty() {
                label.push_str("; No predecessors!");
            } else {
                let preds: Vec<String> =
                    preds.iter().rev().map(|&p| format!("%{}", body.blocks[p as usize].name)).collect();
                let _ = write!(label, "; preds = {}", preds.join(", "));
            }
        }
        out.lines.push(LlLine { text: label, pc: block.pc });
        for inst in &block.insts {
            out.lines.push(LlLine { text: format!("  {}", inst.print(&body, functions)), pc: block.pc });
        }
    }
    out.plain("}");
    Ok(body)
}

/// The `prologue` block: one `alloca` per register, each initialised (the first `params` `Arg`s from the
/// parameters, every other register `0`), then the `exit` block's `ret` and the branch to the entry block.
fn prologue<'c>(
    banks: Banks,
    body: &[usize],
    entry: BodyPos,
    callee: &'c dyn Fn(usize) -> Option<u32>,
    done: &'c mut Option<Written>,
) -> FnWriter<'c> {
    let mut w = FnWriter {
        done,
        names: SymbolTable::default(),
        values: Vec::new(),
        blocks: Vec::new(),
        at: 0,
        body_blocks: Vec::new(),
        exit: 0,
        args: banks.args as usize,
        slots: Vec::new(),
        callee,
    };
    // Every parameter is unnamed, so the numbers `%0`, `%1`, ... are theirs and take no name.
    let prologue = w.block("prologue", LlBlockKind::Prologue, None);
    w.body_blocks = body.iter().map(|&idx| w.block(&format!("i{idx}"), LlBlockKind::Body, Some(idx))).collect();
    w.exit = w.block("exit", LlBlockKind::Exit, None);
    w.at = prologue;
    for i in 0..banks.args {
        w.make_slot(Reg::Arg(i), if i < banks.params { LlOperand::Param(i + 1) } else { LlOperand::Const(0) });
    }
    for i in 0..banks.locals {
        w.make_slot(Reg::Loc(i), LlOperand::Const(0));
    }
    w.make_slot(Reg::Rr, LlOperand::Const(0));
    // The shared exit block returns a sentinel `0`: it is reached only once a guard has seen the runtime
    // latch a fault or a cap, and the driver reads the outcome from the runtime, not from this word.
    w.at = w.exit;
    w.emit(LlInst::Ret { value: LlOperand::Const(0) });
    w.at = prologue;
    let entry_block = w.body_blocks[entry.get()];
    w.br(entry_block);
    w
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::Path;

    use redextape_core::desugar::desugar;
    use redextape_core::parser::parse;
    use redextape_core::tm::{Instr, Program, Reg, lower_program, parse_rxm, print_rxm_mapped};

    use super::*;

    const SNAPSHOTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/snapshots");
    const BUILT: &str = ";; ==== built: O0 O1 O2 O3 ====\n";

    /// The source a snapshot was made from, read back from its header, which `codegen_snapshots` writes as
    /// `;;   ` before each line and `;;` for a blank one; and its key.
    pub(super) fn source(snapshot: &str) -> String {
        let mut lines = snapshot.lines().skip_while(|l| *l != ";; source:").skip(1);
        let mut out = String::new();
        for line in lines.by_ref().take_while(|l| !l.starts_with(";; ====")) {
            out.push_str(line.strip_prefix(";;   ").unwrap_or(line.strip_prefix(";;").unwrap()));
            out.push('\n');
        }
        out
    }

    pub(super) fn program(key: &str, src: &str) -> Program {
        if key.starts_with("rxm-") {
            let (prog, diagnostics) = parse_rxm(src);
            assert!(diagnostics.is_empty(), "{key}: parse diagnostics {diagnostics:?}");
            return prog.unwrap();
        }
        let (ast, diagnostics) = parse(src);
        assert!(diagnostics.is_empty(), "{key}: parse diagnostics {diagnostics:?}");
        lower_program(&desugar(&ast.unwrap())).unwrap_or_else(|e| panic!("{key}: does not lower: {e:?}"))
    }

    /// The `built: O0 O1 O2 O3` section of a snapshot: LLVM's print of inkwell's module as built.
    fn built(snapshot: &str) -> &str {
        let start = snapshot.find(BUILT).unwrap() + BUILT.len();
        let len = snapshot[start..].find(";; ====").unwrap();
        &snapshot[start..start + len]
    }

    /// Every `<key>.ll` snapshot, as (key, file text).
    pub(super) fn snapshots() -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = std::fs::read_dir(SNAPSHOTS)
            .unwrap()
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().into_string().unwrap();
                let key = name.strip_suffix(".ll").filter(|k| !k.ends_with(".opt"))?.to_string();
                let text = std::fs::read_to_string(Path::new(SNAPSHOTS).join(&name)).unwrap();
                Some((key, text))
            })
            .collect();
        out.sort();
        out
    }

    #[test]
    fn every_snapshot_is_the_writers_text() {
        let all = snapshots();
        assert!(all.len() >= 72, "only {} snapshots: is the snapshots directory where it was?", all.len());
        for (key, snapshot) in all {
            let text = llvm_text(&program(&key, &source(&snapshot))).unwrap().text();
            if let Some(parting) = parting(&text, built(&snapshot)) {
                panic!("{key}: the writer's text parts from the snapshot at {parting}");
            }
        }
    }

    /// Where `text` first differs from `want`, the line's number and both versions of it, so a failure
    /// names the print rule that broke rather than printing two whole modules; `None` when they are equal.
    pub(super) fn parting(text: &str, want: &str) -> Option<String> {
        if text == want {
            return None;
        }
        let line = text
            .lines()
            .zip(want.lines())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| text.lines().count().min(want.lines().count()));
        Some(format!("line {}:\n  got:  {:?}\n  want: {:?}", line + 1, text.lines().nth(line), want.lines().nth(line)))
    }

    /// `$main` calls the subroutine `name`, which doubles its argument.
    pub(super) fn call(name: &str) -> Program {
        Program {
            code: vec![
                Instr::Li(Reg::Arg(0), 6),
                Instr::Call(name.to_string()),
                Instr::Halt,
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Arg(0), Reg::Arg(0)),
                Instr::Ret,
            ],
            labels: vec![(name.to_string(), 3)],
        }
    }

    /// `$main` calls `first` and then `second`, each of which doubles its argument.
    fn call_both(first: &str, second: &str) -> Program {
        Program {
            code: vec![
                Instr::Li(Reg::Arg(0), 6),
                Instr::Call(first.to_string()),
                Instr::Call(second.to_string()),
                Instr::Halt,
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Arg(0), Reg::Arg(0)),
                Instr::Ret,
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Arg(0), Reg::Arg(0)),
                Instr::Ret,
            ],
            labels: vec![(first.to_string(), 4), (second.to_string(), 6)],
        }
    }

    /// Programs for what the snapshots need not hold, so the exact check reaches every arm of the writer
    /// whatever the examples are: names LLVM must rename or quote and one with a `-`, which it leaves bare;
    /// labels with LLVM's intrinsic prefix, which the backend names with a `$` in front, `fn llvm`'s and an
    /// intrinsic's, and a hand-written `$llvm.0` declared after the `llvm.0` so named, which LLVM numbers
    /// apart; words past `i64::MAX`, every operator, a `jz` whose target is its next instruction, so one branch
    /// names a block twice, every runtime call and guard, and an argument its caller never set, which has no
    /// slot there and passes as `0`.
    pub(super) fn edge_programs() -> Vec<(String, Program)> {
        let mut out: Vec<(String, Program)> = [
            "rt_cons",
            "rt_faulted",
            "$main",
            "main",
            "cont",
            "i0",
            "1st",
            "with space",
            "a-b",
            "quote\"back\\slash",
            "naïve",
            "nul\0cut",
            "llvm.uadd.sat.i64",
        ]
        .iter()
        .map(|name| (format!("call {name:?}"), call(name)))
        .collect();
        out.push(("fn llvm".to_string(), program("fn llvm", "fn llvm(n) { n + 1 }\nllvm(41)\n")));
        out.push(("llvm.0 then $llvm.0".to_string(), call_both("llvm.0", "$llvm.0")));
        let ops = [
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
        let mut code = vec![Instr::Li(Reg::Loc(0), u64::MAX), Instr::Li(Reg::Loc(1), 1 << 63)];
        code.extend(ops.iter().map(|&op| Instr::Bin(op, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1))));
        code.extend([Instr::Jz(Reg::Loc(2), "next".to_string()), Instr::Mov(Reg::Rr, Reg::Loc(2)), Instr::Halt]);
        let next = code.len() - 2;
        out.push(("every operator".to_string(), Program { code, labels: vec![("next".to_string(), next)] }));
        out.push((
            "heap and a loop".to_string(),
            Program {
                code: vec![
                    Instr::Li(Reg::Loc(0), 3),
                    Instr::Nil(Reg::Loc(1)),
                    Instr::Cons(Reg::Loc(1), Reg::Loc(0), Reg::Loc(1)),
                    Instr::Box(Reg::Loc(2), Reg::Loc(1)),
                    Instr::BoxSet(Reg::Loc(2), Reg::Loc(0)),
                    Instr::BoxGet(Reg::Loc(3), Reg::Loc(2)),
                    Instr::Head(Reg::Loc(3), Reg::Loc(1)),
                    Instr::Tail(Reg::Loc(1), Reg::Loc(1)),
                    Instr::IsEmpty(Reg::Loc(4), Reg::Loc(1)),
                    Instr::Li(Reg::Loc(5), 1),
                    Instr::Bin(BinOp::Sub, Reg::Loc(0), Reg::Loc(0), Reg::Loc(5)),
                    Instr::Jz(Reg::Loc(0), "done".to_string()),
                    Instr::Jmp("top".to_string()),
                    Instr::Mov(Reg::Rr, Reg::Loc(4)),
                    Instr::Halt,
                ],
                labels: vec![("top".to_string(), 1), ("done".to_string(), 13)],
            },
        ));
        out.push((
            "an argument never set".to_string(),
            Program {
                code: vec![
                    Instr::Call("double".to_string()),
                    Instr::Halt,
                    Instr::Bin(BinOp::Add, Reg::Rr, Reg::Arg(0), Reg::Arg(0)),
                    Instr::Ret,
                ],
                labels: vec![("double".to_string(), 2)],
            },
        ));
        let signed_ops = [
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
        let mut signed_code = vec![
            Instr::LiInt(Reg::Loc(0), i64::MIN),
            Instr::LiInt(Reg::Loc(1), -1),
            Instr::LiInt(Reg::Loc(2), 0),
            Instr::LiInt(Reg::Loc(3), i64::MAX),
            Instr::Li(Reg::Loc(4), 7),
            Instr::NatToInt(Reg::Loc(5), Reg::Loc(4)),
            Instr::IntToNat(Reg::Loc(6), Reg::Loc(5)),
        ];
        signed_code.extend(signed_ops.iter().map(|&op| Instr::Bin(op, Reg::Loc(7), Reg::Loc(0), Reg::Loc(3))));
        signed_code.extend([Instr::Mov(Reg::Rr, Reg::Loc(7)), Instr::Halt]);
        out.push(("every signed operator".to_string(), Program { code: signed_code, labels: vec![] }));
        out.push((
            "signed callee".to_string(),
            Program {
                code: vec![
                    Instr::LiInt(Reg::Arg(0), -6),
                    Instr::Call("signed_op".to_string()),
                    Instr::Halt,
                    Instr::LiInt(Reg::Loc(0), 2),
                    Instr::Bin(BinOp::IDiv, Reg::Loc(1), Reg::Arg(0), Reg::Loc(0)),
                    Instr::Bin(BinOp::IAdd, Reg::Rr, Reg::Loc(1), Reg::Loc(0)),
                    Instr::Ret,
                ],
                labels: vec![("signed_op".to_string(), 3)],
            },
        ));
        let fails = Program { code: vec![Instr::Fail("stop".to_string())], labels: vec![] };
        out.push(("a fail".to_string(), fails));
        out
    }

    /// Every program the tests below read: each snapshot's and each of `edge_programs`, with its module.
    fn written() -> Vec<(String, Program, LlModule)> {
        let snapshot_programs = snapshots().into_iter().map(|(key, text)| (key.clone(), program(&key, &source(&text))));
        snapshot_programs
            .chain(edge_programs())
            .map(|(key, prog)| {
                let module = llvm_text(&prog).unwrap_or_else(|e| panic!("{key}: {e:?}"));
                (key, prog, module)
            })
            .collect()
    }

    /// Every instruction of `module` with its function, its block and its line's index.
    fn instructions(module: &LlModule) -> impl Iterator<Item = (&LlFunction, &LlBlock, usize, &LlInst)> {
        module.functions.iter().flat_map(|function| {
            function.body.blocks.iter().flat_map(move |block| {
                let line = move |i| block.first_line + 1 + i;
                block.insts.iter().enumerate().map(move |(i, inst)| (function, block, line(i), inst))
            })
        })
    }

    /// The value `inst` sets and those it reads, a slot it loads or stores left out.
    fn sets_and_reads(inst: &LlInst) -> (Option<ValueId>, Vec<ValueId>) {
        let named = |operands: &[LlOperand]| {
            operands
                .iter()
                .filter_map(|&operand| match operand {
                    LlOperand::Value(value) => Some(value),
                    LlOperand::Param(_) | LlOperand::Const(_) | LlOperand::Int(_) => None,
                })
                .collect::<Vec<_>>()
        };
        match inst {
            LlInst::Alloca { .. } | LlInst::Br { .. } => (None, vec![]),
            LlInst::Load { dst, slot: _ } => (Some(*dst), vec![]),
            LlInst::Store { value, slot: _ } | LlInst::Ret { value } => (None, named(&[*value])),
            LlInst::CondBr { cond, .. } => (None, vec![*cond]),
            LlInst::CallRt { dst, args, .. } => (*dst, named(args)),
            LlInst::CallSub { dst, args, .. } => (Some(*dst), named(args)),
            LlInst::CallIntrinsic { dst, x, y, .. }
            | LlInst::Icmp { dst, x, y, .. }
            | LlInst::Sdiv { dst, x, y }
            | LlInst::Srem { dst, x, y } => (Some(*dst), named(&[*x, *y])),
            LlInst::Extract { dst, pair, .. } => (Some(*dst), vec![*pair]),
            LlInst::Zext { dst, bit } => (Some(*dst), vec![*bit]),
            LlInst::Select { dst, cond, then, otherwise } => {
                (Some(*dst), [vec![*cond], named(&[*then, *otherwise])].concat())
            }
            LlInst::And { dst, x, y } => (Some(*dst), vec![*x, *y]),
        }
    }

    /// The kind of a block named `name` whose instructions belong to `pc`, as `LlBlockKind` says what each is for.
    /// A `cont` or `trap` can end in the number that sets it apart from the ones before it.
    fn kind_named(name: &str, pc: Option<usize>) -> Option<LlBlockKind> {
        match (name.trim_end_matches(|c: char| c.is_ascii_digit()), pc) {
            ("prologue", None) => Some(LlBlockKind::Prologue),
            ("exit", None) => Some(LlBlockKind::Exit),
            ("i", Some(pc)) if name == format!("i{pc}") => Some(LlBlockKind::Body),
            ("cont", Some(_)) => Some(LlBlockKind::Cont),
            ("trap", Some(_)) => Some(LlBlockKind::Trap),
            _ => None,
        }
    }

    #[test]
    fn each_instruction_prints_its_line() {
        for (key, _, module) in written() {
            let names: Vec<String> = module.functions.iter().map(|f| f.name.clone()).collect();
            // How many labels and instructions claim each line.
            let mut claims = vec![0; module.lines.len()];
            for function in &module.functions {
                for block in &function.body.blocks {
                    let label = &module.lines[block.first_line];
                    assert!(label.text.starts_with(&format!("{}:", block.name)), "{key}: {label:?} is {}", block.name);
                    assert_eq!(label.pc, block.pc, "{key}: {label:?}");
                    assert_eq!(kind_named(&block.name, block.pc), Some(block.kind), "{key}: {label:?}");
                    claims[block.first_line] += 1;
                }
            }
            for (function, block, line, inst) in instructions(&module) {
                let text = format!("  {}", inst.print(&function.body, &names));
                assert_eq!(module.lines[line], LlLine { text, pc: block.pc }, "{key}: line {line}, {inst:?}");
                claims[line] += 1;
            }
            for function in &module.functions {
                let inside = module.lines[function.first_line + 1..].iter().take_while(|line| line.text != "}");
                for (line, claimed) in inside.zip(&claims[function.first_line + 1..]) {
                    assert_eq!(*claimed, usize::from(!line.text.is_empty()), "{key}: {line:?}");
                }
            }
        }
    }

    /// The callee is the one the rxm `call` names, which the line alone cannot show, since it prints the name the
    /// index gives.
    #[test]
    fn a_call_names_its_callee_by_index() {
        let (mut quoted_names, mut numbered) = (0, 0);
        for (key, prog, module) in written() {
            for (_, block, line, inst) in instructions(&module) {
                let LlInst::CallSub { callee, .. } = inst else { continue };
                let called = &module.functions[*callee as usize];
                let source = &prog.code[block.pc.unwrap()];
                assert_eq!(source, &Instr::Call(called.label.clone()), "{key}: line {line}");
                let text = &module.lines[line].text;
                assert!(text.contains(&format!("@{}(", called.name)), "{key}: {text} calls {}", called.name);
                quoted_names += usize::from(called.name.starts_with('"'));
                let number = called.name.strip_prefix(&called.label).and_then(|rest| rest.strip_prefix('.'));
                numbered += usize::from(number.is_some_and(|number| number.parse::<u32>().is_ok()));
            }
        }
        assert!(quoted_names > 0, "no program calls a function whose name LLVM quotes");
        assert!(numbered > 0, "no program calls a function whose name LLVM numbers");
    }

    /// A stepper keeps the temporaries of one rxm instruction at a time, which this lets it do.
    #[test]
    fn a_temporary_is_used_only_by_its_own_rxm_instruction() {
        for (key, _, module) in written() {
            for function in &module.functions {
                let body = &function.body;
                let is_slot = |value: ValueId| body.slots.contains(&value);
                let mut set_at: Vec<Vec<Option<usize>>> = vec![Vec::new(); body.values.len()];
                let mut read_at = set_at.clone();
                for block in &body.blocks {
                    for inst in &block.insts {
                        let (set, reads) = sets_and_reads(inst);
                        set.into_iter().for_each(|value| set_at[value as usize].push(block.pc));
                        reads.into_iter().for_each(|value| read_at[value as usize].push(block.pc));
                    }
                }
                for (value, name) in (0..).zip(&body.values) {
                    let (set, read) = (&set_at[value as usize], &read_at[value as usize]);
                    let what = format!("{key}: %{name} of {}, set at {set:?}, read at {read:?}", function.name);
                    if is_slot(value) {
                        assert!(set.is_empty() && read.is_empty(), "{what}");
                        continue;
                    }
                    assert!(matches!(set[..], [Some(_)]), "{what}");
                    assert!(read.iter().all(|pc| *pc == set[0]), "{what}");
                }
            }
        }
    }

    /// A stepper finds an rxm instruction's temporaries by a binary search of their ids, which works while a run
    /// sets them in ascending order. It does: the instruction's blocks set ascending ids in the order the text
    /// lists the blocks, and a branch between two of them only goes on down the text.
    #[test]
    fn an_rxm_instruction_sets_its_temporaries_in_ascending_order() {
        for (key, _, module) in written() {
            for function in &module.functions {
                let body = &function.body;
                let mut last_set: HashMap<usize, ValueId> = HashMap::new();
                for (at, block) in body.blocks.iter().enumerate() {
                    let what = format!("{key}: {} of {}", block.name, function.name);
                    for inst in &block.insts {
                        if let (Some(value), _) = sets_and_reads(inst) {
                            let pc = block.pc.unwrap_or_else(|| panic!("{what} sets a temporary outside the body"));
                            let last = last_set.insert(pc, value);
                            assert!(last < Some(value), "{what} sets value {value} after {last:?}");
                        }
                        let targets = match inst {
                            LlInst::Br { to } => vec![*to],
                            LlInst::CondBr { then, otherwise, .. } => vec![*then, *otherwise],
                            _ => vec![],
                        };
                        for to in targets.into_iter().map(|to| to as usize) {
                            let target = &body.blocks[to];
                            if matches!(target.kind, LlBlockKind::Cont | LlBlockKind::Trap) {
                                assert!(to > at && target.pc == block.pc, "{what} branches to {}", target.name);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_form_is_written() {
        let form = |inst: &LlInst| match inst {
            LlInst::Alloca { .. } => "alloca",
            LlInst::Load { .. } => "load",
            LlInst::Store { .. } => "store",
            LlInst::Br { .. } => "br",
            LlInst::CondBr { .. } => "br i1",
            LlInst::CallRt { .. } => "call rt",
            LlInst::CallSub { .. } => "call sub",
            LlInst::CallIntrinsic { .. } => "call intrinsic",
            LlInst::Extract { .. } => "extractvalue",
            LlInst::Icmp { .. } => "icmp",
            LlInst::Zext { .. } => "zext",
            LlInst::Select { .. } => "select",
            LlInst::And { .. } => "and",
            LlInst::Sdiv { .. } => "sdiv",
            LlInst::Srem { .. } => "srem",
            LlInst::Ret { .. } => "ret",
        };
        let forms = [
            "alloca",
            "load",
            "store",
            "br",
            "br i1",
            "call rt",
            "call sub",
            "call intrinsic",
            "extractvalue",
            "icmp",
            "zext",
            "select",
            "and",
            "sdiv",
            "srem",
            "ret",
        ];
        let preds = [
            LlPred::Eq,
            LlPred::Ne,
            LlPred::Ult,
            LlPred::Ule,
            LlPred::Ugt,
            LlPred::Uge,
            LlPred::Slt,
            LlPred::Sle,
            LlPred::Sgt,
            LlPred::Sge,
        ];
        let modules = written();
        let insts: Vec<&LlInst> =
            modules.iter().flat_map(|(.., module)| instructions(module).map(|(.., inst)| inst)).collect();
        let holds = |what: String, is: &dyn Fn(&LlInst) -> bool| {
            assert!(insts.iter().any(|inst| is(inst)), "no program writes {what}");
        };
        for name in forms {
            holds(name.to_string(), &|inst| form(inst) == name);
        }
        for pred in preds {
            holds(format!("{pred:?}"), &|inst| matches!(inst, LlInst::Icmp { pred: p, .. } if *p == pred));
        }
        for intrinsic in Intrinsic::ALL {
            holds(format!("{intrinsic:?}"), &|inst| matches!(inst, LlInst::CallIntrinsic { f, .. } if *f == intrinsic));
        }
        for import in RtFn::ALL {
            holds(format!("{import:?}"), &|inst| matches!(inst, LlInst::CallRt { f, .. } if *f == import));
        }
    }

    #[test]
    fn edge_programs_quote_and_rename_as_llvm_does() {
        let text = |name: &str| {
            let (_, prog) = edge_programs().into_iter().find(|(k, _)| *k == format!("call {name:?}")).unwrap();
            llvm_text(&prog).unwrap().text()
        };
        assert!(text("rt_cons").contains("define private i64 @rt_cons.1(ptr %0, i64 %1) {"));
        assert!(text("$main").contains("define private i64 @\"$main.1\"(ptr %0, i64 %1) {"));
        assert!(text("1st").contains("@\"1st\"("));
        assert!(text("a-b").contains("define private i64 @a-b(ptr %0, i64 %1) {"), "a `-` leaves a name bare");
        assert!(text("quote\"back\\slash").contains(r#"@"quote\22back\\slash"("#));
        assert!(text("naïve").contains(r#"@"na\C3\AFve"("#));
        assert!(text("nul\0cut").contains("define private i64 @nul(ptr %0, i64 %1) {"));
        let intrinsic = text("llvm.uadd.sat.i64");
        assert!(intrinsic.contains("define private i64 @\"$llvm.uadd.sat.i64\"(ptr %0, i64 %1) {"));
        assert!(
            intrinsic.contains("declare i64 @llvm.uadd.sat.i64(i64, i64) #0"),
            "precondition: the module declares the intrinsic whose name the label copies"
        );
        let edge = |key: &str| edge_programs().into_iter().find(|(k, _)| k == key).unwrap().1;
        let both = llvm_text(&edge("llvm.0 then $llvm.0")).unwrap().text();
        assert!(
            both.contains("define private i64 @\"$llvm.0\"(ptr %0, i64 %1) {"),
            "the renamed label keeps `$llvm.0`"
        );
        assert!(
            both.contains("define private i64 @\"$llvm.0.1\"(ptr %0, i64 %1) {"),
            "the hand-written one is numbered"
        );
        let (read, diagnostics) = parse_rxm(&print_rxm_mapped(&call("\0cut")).0);
        assert!(diagnostics.is_empty(), "rxm text reads a label that starts with a NUL: {diagnostics:?}");
        assert!(llvm_text(&read.unwrap()).is_err(), "a name read from rxm text, empty up to its NUL, is refused");
        assert!(llvm_text(&call("\0cut")).is_err(), "a name empty up to its NUL is refused");
        let ops =
            llvm_text(&edge_programs().into_iter().find(|(k, _)| k == "every operator").unwrap().1).unwrap().text();
        assert!(ops.contains("store i64 -1, ptr %r0, align 8"), "u64::MAX prints as LLVM's signed -1");
        assert!(ops.contains("store i64 -9223372036854775808, ptr %r1, align 8"));
        let unset = llvm_text(&edge_programs().into_iter().find(|(k, _)| k == "an argument never set").unwrap().1)
            .unwrap()
            .text();
        assert!(unset.contains("%call = call i64 @double(ptr %0, i64 0)"), "an argument with no slot passes as 0");
    }

    #[test]
    fn lines_carry_the_pc_that_wrote_them() {
        let (_, prog) = edge_programs().into_iter().find(|(k, _)| k == "heap and a loop").unwrap();
        let module = llvm_text(&prog).unwrap();
        let pc_of = |text: &str| module.lines.iter().find(|l| l.text.starts_with(text)).unwrap().pc;
        assert_eq!(pc_of("define i64"), None);
        assert_eq!(pc_of("prologue:"), None);
        assert_eq!(pc_of("exit:"), None);
        assert_eq!(pc_of("i2:"), Some(2));
        assert_eq!(pc_of("  %cons = call i64 @rt_cons"), Some(2));
        // The first guard's `cont` block, at the end of the function, still belongs to the `cons` that made it.
        assert_eq!(pc_of("cont:"), Some(2));
        assert_eq!(module.functions.len(), 1);
        assert_eq!(module.functions[0].name, "\"$main\"");
        assert_eq!(module.lines[module.functions[0].first_line].text, "define i64 @\"$main\"(ptr %0) {");
    }

    #[test]
    fn a_program_partition_refuses_is_refused() {
        let prog = Program { code: vec![Instr::Jmp("nowhere".to_string())], labels: vec![] };
        assert!(llvm_text(&prog).is_err());
        let prog = Program { code: vec![Instr::Li(Reg::Loc(MAX_REGISTERS), 1), Instr::Halt], labels: vec![] };
        assert!(llvm_text(&prog).is_err());
    }

    #[test]
    fn fn_llvm_is_written_as_the_backend_names_it_with_a_dollar() {
        let module = llvm_text(&program("fn llvm", "fn llvm(n) { n + 1 }\nllvm(41)\n")).unwrap();
        let text = module.text();
        assert!(text.contains("define private i64 @\"$llvm.0\"(ptr %0, i64 %1) {"), "{text}");
        assert!(text.contains(" = call i64 @\"$llvm.0\"(ptr %0, i64 "), "$main calls it by that name: {text}");
        assert!(!text.lines().any(|l| l.starts_with("define") && l.contains("@llvm.")), "{text}");
        let sub = module.functions.iter().find(|f| f.label == "llvm.0").expect("a function for `llvm.0`");
        assert_eq!(sub.name, "\"$llvm.0\"", "the name it prints, beside the rxm label it keeps");
        assert_eq!(module.lines[sub.first_line].text, "define private i64 @\"$llvm.0\"(ptr %0, i64 %1) {");
    }

    /// Only a label that takes the prefix itself is renamed, so two that are `llvm` up to a NUL keep that name
    /// and LLVM numbers the second `llvm.1`, which takes it. The refusal names that label beside `llvm.1`, a
    /// name the program does not hold.
    #[test]
    fn two_subroutines_named_llvm_up_to_a_nul_are_refused_as_the_backend_refuses_them() {
        for (first, second) in [("llvm\0a", "llvm\0b"), ("llvm", "llvm\0x")] {
            let refused = llvm_text(&call_both(first, second));
            assert!(
                matches!(&refused, Err(LowerError::Unsupported { what, .. })
                    if what.contains(&format!("the subroutine {second:?} `llvm.1`"))),
                "{first:?} then {second:?}: {refused:?}"
            );
        }
    }

    /// The CI check of the IR views design's §9, piece 4
    /// (`docs/superpowers/specs/2026-10-27-ir-views-groundwork-design.md`): the writer's text must be LLVM's
    /// print of the module inkwell builds, comments included, since the `; preds` order, the quoting and the
    /// signed constants are print rules a module that only means the same would not hold. It runs on programs
    /// no snapshot holds, which the snapshot test cannot reach. LLVM must also parse and verify the text into
    /// a module that prints the same up to `; preds =` order (text parsing populates use-lists in block order).
    #[cfg(feature = "llvm")]
    mod parsed_by_llvm {
        use inkwell::context::Context;
        use inkwell::memory_buffer::MemoryBuffer;
        use inkwell::targets::{InitializationConfig, Target, TargetTriple};
        use proptest::prelude::*;
        use redextape_test_support::{arb_expr_below, nat_program};

        use super::*;
        use crate::{OptLevel, llvm};

        /// Sort the `%label` list on `; preds =` comment lines so round-trip checks verify the
        /// exact predecessor multiset without failing on LLVM's use-list insertion order.
        fn normalize_preds(ir: &str) -> String {
            let mut out = String::with_capacity(ir.len());
            for line in ir.split_inclusive('\n') {
                let (content, ending) = line.strip_suffix('\n').map_or((line, ""), |c| (c, "\n"));
                if !content.starts_with(' ')
                    && !content.starts_with(';')
                    && let Some((prefix, preds)) = content.split_once("; preds = ")
                {
                    let mut labels: Vec<&str> = preds.split(", ").collect();
                    labels.sort_unstable();
                    out.push_str(prefix);
                    out.push_str("; preds = ");
                    out.push_str(&labels.join(", "));
                } else {
                    out.push_str(content);
                }
                out.push_str(ending);
            }
            out
        }

        /// Parse `prog`'s text with LLVM and compare it with inkwell's module, built as the snapshots
        /// build it: x86-64 Linux, the generic CPU, `O0`.
        fn check(what: &str, prog: &Program) {
            static INIT: std::sync::Once = std::sync::Once::new();
            INIT.call_once(|| Target::initialize_x86(&InitializationConfig::default()));
            let machine = llvm::target_machine(&TargetTriple::create(TRIPLE), "x86-64", "", OptLevel::O0).unwrap();
            let ctx = Context::create();
            let subs = partition(prog).unwrap();
            let (built, _) = llvm::build_module(&ctx, &machine, prog, &subs, OptLevel::O0).unwrap();
            let text = llvm_text(prog).unwrap().text();
            let buffer = MemoryBuffer::create_from_memory_range_copy(text.as_bytes(), "redextape");
            let parsed = ctx
                .create_module_from_ir(buffer)
                .unwrap_or_else(|e| panic!("{what}: LLVM does not parse the writer's text: {e}\n{text}"));
            parsed.verify().unwrap_or_else(|e| panic!("{what}: the parsed module does not verify: {e}"));
            let theirs = built.print_to_string().to_string();
            assert_eq!(
                parting(&text, &theirs),
                None,
                "{what}: the writer's text parts from LLVM's print of inkwell's module"
            );
            if let Some(parting) =
                parting(&normalize_preds(&parsed.print_to_string().to_string()), &normalize_preds(&theirs))
            {
                panic!("{what}: LLVM parses the text into a module that prints otherwise, at {parting}");
            }
        }

        #[test]
        fn llvm_parses_every_snapshot_programs_text_into_inkwells_module() {
            for (key, snapshot) in snapshots() {
                check(&key, &program(&key, &source(&snapshot)));
            }
        }

        #[test]
        fn llvm_parses_every_edge_programs_text_into_inkwells_module() {
            for (what, prog) in edge_programs() {
                check(&what, &prog);
            }
        }

        #[test]
        fn writer_matches_inkwell_when_trap_precedes_guard_in_one_function() {
            let prog = Program {
                code: vec![
                    Instr::LiInt(Reg::Loc(0), 2),
                    Instr::LiInt(Reg::Arg(0), -6),
                    Instr::Bin(BinOp::IDiv, Reg::Loc(1), Reg::Arg(0), Reg::Loc(0)),
                    Instr::Jz(Reg::Loc(1), "done".to_string()),
                    Instr::Bin(BinOp::IAdd, Reg::Arg(0), Reg::Loc(1), Reg::Loc(0)),
                    Instr::Jmp("top".to_string()),
                    Instr::Mov(Reg::Rr, Reg::Loc(1)),
                    Instr::Halt,
                ],
                labels: vec![("top".to_string(), 2), ("done".to_string(), 6)],
            };
            check("trap before guard in one function", &prog);
        }

        /// The writer refuses these because inkwell's module does not verify: LLVM refuses a body under `llvm.1`,
        /// the name it numbers the second `llvm` into. This fails if LLVM accepts them, when the writer should
        /// write them, or refuses them for another reason, when the writer's refusal gives the wrong one.
        #[test]
        fn inkwell_refuses_two_subroutines_named_llvm_up_to_a_nul_too() {
            static INIT: std::sync::Once = std::sync::Once::new();
            INIT.call_once(|| Target::initialize_x86(&InitializationConfig::default()));
            let machine = llvm::target_machine(&TargetTriple::create(TRIPLE), "x86-64", "", OptLevel::O0).unwrap();
            for (first, second) in [("llvm\0a", "llvm\0b"), ("llvm", "llvm\0x")] {
                let prog = call_both(first, second);
                let ctx = Context::create();
                let subs = partition(&prog).unwrap();
                let refused = llvm::build_module(&ctx, &machine, &prog, &subs, OptLevel::O0).err();
                assert!(
                    matches!(&refused, Some(e) if e.contains("llvm intrinsics cannot be defined!")
                        && e.contains("@llvm.1")),
                    "{first:?} then {second:?}: {refused:?}"
                );
            }
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

            #[test]
            fn llvm_parses_a_random_programs_text_into_inkwells_module(src in arb_expr_below(1000)) {
                for src in [nat_program(&src), src] {
                    let (ast, diagnostics) = parse(&src);
                    prop_assume!(diagnostics.is_empty());
                    let Ok(prog) = lower_program(&desugar(&ast.unwrap())) else { return Ok(()) };
                    check(&src, &prog);
                }
            }
        }
    }
}
