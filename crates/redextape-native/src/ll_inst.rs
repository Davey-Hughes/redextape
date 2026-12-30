//! The instruction values the LLVM IR text writer (`ll_text`) builds, one for each instruction line, and the
//! printing of a line from one. A stepper runs the same values, so the line a view shows and the instruction
//! it runs cannot differ.
//!
//! The forms are the ones the writer needs and no more. Neither the print here nor a stepper's `match` has a
//! wildcard arm, so a new form does not compile until both handle it.

use crate::rt_imports::RtFn;

/// An index into `LlBody::values`: a slot or a temporary.
pub type ValueId = u32;

/// A word an instruction reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LlOperand {
    Value(ValueId),
    /// A word parameter by its number in the text, `%1` up.
    Param(u32),
    Const(u64),
    /// An `Int` literal. It prints as `Const` prints its bits, which cannot say that the word is signed.
    Int(i64),
}

/// An `icmp` predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LlPred {
    Eq,
    Ne,
    Ult,
    Ule,
    Ugt,
    Uge,
    Slt,
    Sle,
    Sgt,
    Sge,
}

impl LlPred {
    fn name(self) -> &'static str {
        match self {
            LlPred::Eq => "eq",
            LlPred::Ne => "ne",
            LlPred::Ult => "ult",
            LlPred::Ule => "ule",
            LlPred::Ugt => "ugt",
            LlPred::Uge => "uge",
            LlPred::Slt => "slt",
            LlPred::Sle => "sle",
            LlPred::Sgt => "sgt",
            LlPred::Sge => "sge",
        }
    }
}

/// Which half of the pair an overflow intrinsic returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LlPart {
    Word,
    Flag,
}

/// The arithmetic intrinsics `llvm.rs` declares at `i64`, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intrinsic {
    UaddSat,
    UsubSat,
    UmulOverflow,
    SaddOverflow,
    SsubOverflow,
    SmulOverflow,
}

impl Intrinsic {
    pub const ALL: [Intrinsic; 6] = [
        Intrinsic::UaddSat,
        Intrinsic::UsubSat,
        Intrinsic::UmulOverflow,
        Intrinsic::SaddOverflow,
        Intrinsic::SsubOverflow,
        Intrinsic::SmulOverflow,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Intrinsic::UaddSat => "llvm.uadd.sat.i64",
            Intrinsic::UsubSat => "llvm.usub.sat.i64",
            Intrinsic::UmulOverflow => "llvm.umul.with.overflow.i64",
            Intrinsic::SaddOverflow => "llvm.sadd.with.overflow.i64",
            Intrinsic::SsubOverflow => "llvm.ssub.with.overflow.i64",
            Intrinsic::SmulOverflow => "llvm.smul.with.overflow.i64",
        }
    }

    pub(crate) fn ret(self) -> &'static str {
        match self {
            Intrinsic::UaddSat | Intrinsic::UsubSat => "i64",
            Intrinsic::UmulOverflow | Intrinsic::SaddOverflow | Intrinsic::SsubOverflow | Intrinsic::SmulOverflow => {
                OVERFLOW_PAIR
            }
        }
    }
}

/// The type of the pair an overflow intrinsic returns, the only aggregate the writer makes.
const OVERFLOW_PAIR: &str = "{ i64, i1 }";

/// One instruction of a function's body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LlInst {
    Alloca {
        slot: ValueId,
    },
    Load {
        dst: ValueId,
        slot: ValueId,
    },
    Store {
        value: LlOperand,
        slot: ValueId,
    },
    /// Block targets index `LlBody::blocks`.
    Br {
        to: u32,
    },
    CondBr {
        cond: ValueId,
        then: u32,
        otherwise: u32,
    },
    /// `args` leaves out the runtime pointer, which every such call passes first.
    CallRt {
        dst: Option<ValueId>,
        f: RtFn,
        args: Vec<LlOperand>,
    },
    /// `callee` indexes `LlModule::functions`. `args` leaves out the runtime pointer, as `CallRt`'s does.
    CallSub {
        dst: ValueId,
        callee: u32,
        args: Vec<LlOperand>,
    },
    CallIntrinsic {
        dst: ValueId,
        f: Intrinsic,
        x: LlOperand,
        y: LlOperand,
    },
    Extract {
        dst: ValueId,
        pair: ValueId,
        part: LlPart,
    },
    Icmp {
        dst: ValueId,
        pred: LlPred,
        x: LlOperand,
        y: LlOperand,
    },
    Zext {
        dst: ValueId,
        bit: ValueId,
    },
    Select {
        dst: ValueId,
        cond: ValueId,
        then: LlOperand,
        otherwise: LlOperand,
    },
    /// Of two `i1`s.
    And {
        dst: ValueId,
        x: ValueId,
        y: ValueId,
    },
    Sdiv {
        dst: ValueId,
        x: LlOperand,
        y: LlOperand,
    },
    Srem {
        dst: ValueId,
        x: LlOperand,
        y: LlOperand,
    },
    Ret {
        value: LlOperand,
    },
}

/// What a block is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LlBlockKind {
    /// A function's entry: it makes the slots, stores what each starts with and branches to the body.
    Prologue,
    /// An rxm instruction's `i<pc>`.
    Body,
    /// The one exit a guard leaves for.
    Exit,
    /// Where an rxm instruction goes on after a guard let it.
    Cont,
    /// Where a checked signed operation reports its fault.
    Trap,
}

/// One block of a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlBlock {
    /// Its name as its label prints it.
    pub name: String,
    pub kind: LlBlockKind,
    /// As `LlLine::pc` of the block's lines.
    pub pc: Option<usize>,
    pub insts: Vec<LlInst>,
    /// The index of its label's line in `LlModule::lines`; instruction `i` is line `first_line + 1 + i`.
    pub first_line: usize,
}

/// A function's instructions, and the names they print.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlBody {
    /// The word parameters, `%1` up; `%0` is the runtime pointer.
    pub params: u32,
    /// Each value's name without its `%`, as it prints.
    pub values: Vec<String>,
    /// The slots, in the order the prologue makes them.
    pub slots: Vec<ValueId>,
    /// In the order the text lists them, the prologue first.
    pub blocks: Vec<LlBlock>,
}

impl LlInst {
    /// The instruction as LLVM prints it, without its indent: `body` is the body it stands in, which names its
    /// values and blocks, and `functions` the names of the module's functions as they print.
    pub(crate) fn print(&self, body: &LlBody, functions: &[String]) -> String {
        let value = |id: ValueId| format!("%{}", body.values[id as usize]);
        let label = |block: u32| format!("label %{}", body.blocks[block as usize].name);
        let word = |operand: LlOperand| match operand {
            LlOperand::Value(id) => value(id),
            LlOperand::Param(n) => format!("%{n}"),
            // LLVM prints an integer constant signed.
            LlOperand::Const(n) => n.cast_signed().to_string(),
            LlOperand::Int(v) => v.to_string(),
        };
        let args = |words: &[LlOperand]| {
            let words = words.iter().map(|&operand| format!("i64 {}", word(operand)));
            std::iter::once("ptr %0".to_string()).chain(words).collect::<Vec<_>>().join(", ")
        };
        match self {
            LlInst::Alloca { slot } => format!("{} = alloca i64, align 8", value(*slot)),
            LlInst::Load { dst, slot } => format!("{} = load i64, ptr {}, align 8", value(*dst), value(*slot)),
            LlInst::Store { value: stored, slot } => {
                format!("store i64 {}, ptr {}, align 8", word(*stored), value(*slot))
            }
            LlInst::Br { to } => format!("br {}", label(*to)),
            LlInst::CondBr { cond, then, otherwise } => {
                format!("br i1 {}, {}, {}", value(*cond), label(*then), label(*otherwise))
            }
            LlInst::CallRt { dst: Some(dst), f, args: words } => {
                format!("{} = call i64 @{}({})", value(*dst), f.symbol(), args(words))
            }
            LlInst::CallRt { dst: None, f, args: words } => format!("call void @{}({})", f.symbol(), args(words)),
            LlInst::CallSub { dst, callee, args: words } => {
                format!("{} = call i64 @{}({})", value(*dst), functions[*callee as usize], args(words))
            }
            LlInst::CallIntrinsic { dst, f, x, y } => {
                format!("{} = call {} @{}(i64 {}, i64 {})", value(*dst), f.ret(), f.name(), word(*x), word(*y))
            }
            LlInst::Extract { dst, pair, part } => {
                let index = match part {
                    LlPart::Word => 0,
                    LlPart::Flag => 1,
                };
                format!("{} = extractvalue {OVERFLOW_PAIR} {}, {index}", value(*dst), value(*pair))
            }
            LlInst::Icmp { dst, pred, x, y } => {
                format!("{} = icmp {} i64 {}, {}", value(*dst), pred.name(), word(*x), word(*y))
            }
            LlInst::Zext { dst, bit } => format!("{} = zext i1 {} to i64", value(*dst), value(*bit)),
            LlInst::Select { dst, cond, then, otherwise } => {
                let (then, otherwise) = (word(*then), word(*otherwise));
                format!("{} = select i1 {}, i64 {then}, i64 {otherwise}", value(*dst), value(*cond))
            }
            LlInst::And { dst, x, y } => format!("{} = and i1 {}, {}", value(*dst), value(*x), value(*y)),
            LlInst::Sdiv { dst, x, y } => format!("{} = sdiv i64 {}, {}", value(*dst), word(*x), word(*y)),
            LlInst::Srem { dst, x, y } => format!("{} = srem i64 {}, {}", value(*dst), word(*x), word(*y)),
            LlInst::Ret { value } => format!("ret i64 {}", word(*value)),
        }
    }
}
