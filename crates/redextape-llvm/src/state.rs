//! The frame a view reads between two steps of an LLVM run: the line it stands at, the running frame's
//! temporaries and slots with their tags, the call stack, and the heap. Each list a run can grow is cut to an
//! `LlvmWindow`, beside the length it was cut from, as `RxmState` is cut to an `RxmWindow`.

use redextape_core::trace::WordTag;
use redextape_core::viewmodel::{ResultCells, RxmBox, RxmCell, RxmWord, heap_boxes, heap_cells, reached, result_cells};
use redextape_native::{LlBlockKind, LlInst, LlModule, LlOperand, ValueId};

use crate::stepper::{Held, LlvmEnd, Standing, Stepper, pc_of, temporaries_room};
use crate::{LlvmListing, index, listing};

/// How much of the run an `LlvmState` carries: at most this many of each list.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, serde::Deserialize)]
pub struct LlvmWindow {
    pub slots: usize,
    pub frames: usize,
    pub cells: usize,
    pub boxes: usize,
    /// At a `Ran` end, the newest this many of the returned list's cells, as `RxmWindow::result`.
    pub result: usize,
}

/// One temporary, or in the setup one parameter: `%r11.v`, `%1`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct LlvmTemp {
    pub name: String,
    /// A bit reads `true` or `false` and an overflow intrinsic's pair `{ -3, false }`, as LLVM writes them
    /// but for a `Nat` past `i64::MAX`, which LLVM writes signed and this unsigned. A bit and a pair are tagged
    /// `Value`.
    pub word: RxmWord,
}

/// One slot of the running frame.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct LlvmSlot {
    pub name: String,
    /// `None` before its first `store`.
    pub word: Option<RxmWord>,
    /// Whether it holds an argument, or anything stored it since the setup.
    pub written: bool,
}

/// One step of an LLVM run, cut to an `LlvmWindow`. A line is an index into `LlvmListing::lines`.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct LlvmState {
    /// Instructions completed, `Stepper::steps_taken`. `number`, not `bigint`, for the reason
    /// `redextape_wire::TmStatus::total_steps` records.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub step: u64,
    /// The line about to run, or the one the run ended at.
    pub at: u32,
    /// `at` while the run can go on, a pause at a cap included, and `None` at any other end.
    pub next: Option<u32>,
    /// The rxm pc of `at`'s instruction, `None` in a function's setup and in its `exit` block.
    pub pc: Option<u32>,
    /// Whether the run stands inside a function's setup, past its first instruction.
    pub in_setup: bool,
    /// What the running frame has set since it entered the current rxm instruction, in the order it was set; in
    /// the setup, the frame's parameters. Never cut, since `LlvmProgram::temps_room` bounds it.
    pub temps: Vec<LlvmTemp>,
    /// The first `LlvmWindow::slots` of the slots the running frame has made, in the order its setup makes them.
    pub slots: Vec<LlvmSlot>,
    /// How many slots the running frame has made, however many `slots` shows.
    pub slots_len: usize,
    /// The slot or temporary of the running frame that the last step wrote.
    pub wrote: Option<String>,
    /// At a `Ran` end, the value main's `ret` names, a temporary, whose word `temps` holds. `None` before the end
    /// and at any other end.
    pub returned: Option<String>,
    /// How many frames the run holds, however many `frames` shows.
    pub depth: usize,
    /// The top `LlvmWindow::frames` frames' lines, top first; in a caller, the call it waits on.
    pub frames: Vec<u32>,
    /// How many cons cells the heap holds.
    pub heap_len: usize,
    /// The newest `LlvmWindow::cells` cells, plus each cell a list word in `temps` or `slots` points at, newest
    /// first, plus at a `Ran` end the newest `LlvmWindow::result` of the returned list's cells.
    pub cells: Vec<RxmCell>,
    /// The returned list's cells, as `RxmState::result` names `rr`'s.
    pub result: Option<ResultCells>,
    /// How many boxes the heap holds.
    pub box_len: usize,
    /// The newest `LlvmWindow::boxes` boxes, plus each box a box handle in `temps` or `slots` names, newest first.
    pub boxes: Vec<RxmBox>,
}

/// A function's setup: the lines of its `prologue` block, its label first.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct LlvmSetup {
    pub first: u32,
    pub last: u32,
}

/// The listing with what a stepping view needs to know before it runs.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct LlvmProgram {
    pub listing: LlvmListing,
    /// One per function, in `listing.functions`' order.
    pub setups: Vec<LlvmSetup>,
    /// The most `temporaries_room` of any function.
    pub temps_room: usize,
}

/// `module` as a stepping view reads it.
#[must_use]
pub fn llvm_program(module: &LlModule) -> LlvmProgram {
    let setups = module.functions.iter().map(|function| {
        // The writer makes the prologue first, and LLVM runs a function's first block first.
        let (first, insts) = function.body.blocks.first().map_or((0, 0), |block| (block.first_line, block.insts.len()));
        LlvmSetup { first: index(first), last: index(first + insts) }
    });
    LlvmProgram {
        listing: listing(module),
        setups: setups.collect(),
        temps_room: module.functions.iter().map(|function| temporaries_room(&function.body)).max().unwrap_or(0),
    }
}

impl Stepper {
    /// The run between two steps, cut to `window`.
    #[must_use]
    pub fn state(&self, window: LlvmWindow) -> LlvmState {
        let standing = self.standing();
        let at = self.at();
        let in_prologue = standing.as_ref().is_some_and(|s| s.block.kind == LlBlockKind::Prologue);
        let temps = standing.as_ref().map_or_default(|s| temporaries(s, in_prologue));
        let made = standing.as_ref().map_or(&[][..], |s| &s.frame.slots);
        let shown = &made[..made.len().min(window.slots)];
        let named = |tag: WordTag| {
            let temps = temps.iter().filter_map(|(_, held)| match *held {
                Held::Word(word, tag) => Some((word, tag)),
                Held::Bit(_) | Held::Pair(..) => None,
            });
            let words = temps.chain(shown.iter().filter_map(|slot| slot.word));
            words.filter(move |&(_, held)| held == tag).map(|(word, _)| word)
        };
        let returned = standing.as_ref().and_then(|s| self.returned(s));
        let heap = self.runtime().heap();
        // The returned list's cells: `returned` is `Some` at a `Ran` end only.
        let result = match returned {
            Some((_, Held::Word(root, WordTag::List))) => reached(root, heap.cells(), &heap.tags().cells),
            _ => std::collections::BTreeSet::new(),
        };
        let cells =
            heap_cells(heap.cells(), &heap.tags().cells, window.cells, named(WordTag::List), (&result, window.result));
        let boxes = heap_boxes(heap.boxes(), &heap.tags().boxes, window.boxes, named(WordTag::Box));
        let name = |value: ValueId| standing.as_ref().map(|s| s.name(value));
        LlvmState {
            step: self.steps_taken(),
            at,
            next: match self.status() {
                None | Some(LlvmEnd::Capped(_)) => Some(at),
                Some(LlvmEnd::Ran(_) | LlvmEnd::Fault { .. } | LlvmEnd::Broken(_)) => None,
            },
            pc: standing.as_ref().and_then(|s| pc_of(s.block)),
            in_setup: in_prologue && standing.as_ref().is_some_and(|s| s.frame.inst > 0),
            slots_len: made.len(),
            wrote: standing.as_ref().and_then(|s| s.frame.wrote).and_then(name),
            returned: returned.and_then(|(value, _)| name(value)),
            depth: self.depth(),
            frames: self.lines().take(window.frames).collect(),
            heap_len: heap.cells().len(),
            result: result_cells(&cells, &result),
            cells,
            box_len: heap.boxes().len(),
            boxes,
            slots: standing.as_ref().map_or_default(|s| {
                let rows = s.body.slots.iter().zip(shown).map(|(&value, slot)| LlvmSlot {
                    name: s.name(value),
                    word: slot.word.map(|(word, tag)| RxmWord::of(word, tag)),
                    written: slot.written,
                });
                rows.collect()
            }),
            temps: temps.into_iter().map(|(name, held)| LlvmTemp { name, word: word(held) }).collect(),
        }
    }

    /// At a `Ran` end, the temporary main's `ret` names and what it holds: the run stands at that `ret`, main's
    /// frame kept. `None` before the end and at any other end.
    fn returned(&self, standing: &Standing<'_>) -> Option<(ValueId, Held)> {
        if !matches!(self.status(), Some(LlvmEnd::Ran(_))) {
            return None;
        }
        let LlInst::Ret { value: LlOperand::Value(value) } = standing.block.insts.get(standing.frame.inst)? else {
            return None;
        };
        Some((*value, standing.frame.held(*value)?))
    }
}

/// The running frame's temporaries by name, or in the setup its parameters.
fn temporaries(standing: &Standing<'_>, in_prologue: bool) -> Vec<(String, Held)> {
    if in_prologue {
        let params = (1..).zip(&standing.frame.params);
        return params.map(|(n, &(word, tag))| (format!("%{n}"), Held::Word(word, tag))).collect();
    }
    let set = standing.frame.temporaries.iter();
    set.map(|temporary| (standing.name(temporary.value), temporary.held)).collect()
}

/// `held` as a view writes it: a word, a pair's included, as `RxmWord::of` does, and the rest as LLVM does.
fn word(held: Held) -> RxmWord {
    let plain = |word: String| RxmWord { word, tag: WordTag::Value };
    match held {
        Held::Word(word, tag) => RxmWord::of(word, tag),
        Held::Bit(bit) => plain(bit.to_string()),
        Held::Pair(word, tag, flag) => plain(format!("{{ {}, {flag} }}", RxmWord::of(word, tag).word)),
    }
}
