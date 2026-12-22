//! Target-neutral bridge to `redextape_native_rt::Runtime` for browser machine-code execution.
//! Holds heap, step, and depth state across atomic `rt_*` calls and decodes the final word via `Ty`.

use std::collections::BTreeSet;

use redextape_core::heap::{self, VecTags};
use redextape_core::language::Language;
use redextape_core::tm::{Caps, RxmOutcome, decode_rxm_ty_opaque};
use redextape_core::trace::{RxmCap, WordTag};
use redextape_core::ty::Ty;
use redextape_core::viewmodel::{
    ResultCells, RxmBox, RxmCell, cells_light, heap_boxes, heap_cells, reached_by_ty, result_cells,
};
use redextape_native::RtFn;
use redextape_native_rt::{Runtime, Tripped};
use redextape_wire::{Decoded, decoded_or_undecodable};

/// Outcome of one atomic `rt_*` runtime call; splits 64-bit returns into two `u32` words so TypeScript
/// bindings stay `number` rather than `bigint` and never lose precision past 2^53.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct RtCallOutcome {
    pub returns_word: bool,
    pub value_lo: u32,
    pub value_hi: u32,
    pub tripped: Option<RxmCap>,
    pub fault: Option<String>,
}

/// Windowed snapshot of the native runtime's heap and box arenas, with optional result-cell markings.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct AsmHeapWindow {
    pub heap_len: usize,
    pub cells: Vec<RxmCell>,
    pub box_len: usize,
    pub boxes: Vec<RxmBox>,
    pub result: Option<ResultCells>,
}

/// How an executed machine-code run ended.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum AsmOutcomeKind {
    Value,
    Fault,
    HitCap,
}

/// Decoded outcome and final heap window of an executed machine-code run.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct AsmDecodeOutcome {
    pub kind: AsmOutcomeKind,
    pub decoded: Option<Decoded>,
    pub fault: Option<String>,
    pub cap: Option<RxmCap>,
    pub heap: AsmHeapWindow,
}

/// Stateful host runtime driving `redextape_native_rt::Runtime` for browser machine-code stepping.
pub struct NativeRuntime {
    rt: Runtime<VecTags<WordTag>>,
    caps: Caps,
    safe_depth: u64,
    ty: Ty,
    /// The source language the decoded result prints in.
    language: Language,
    last_tripped: Option<RxmCap>,
}

impl NativeRuntime {
    /// Initialise a runtime with `caps`, bounding recursion depth by `caps.stack.min(safe_depth)`, whose
    /// result decodes by `ty` and prints in `language`.
    #[must_use]
    pub fn new(caps: Caps, safe_depth: u64, ty: Ty, language: Language) -> Self {
        let depth_cap = caps.stack.min(safe_depth);
        Self { rt: Runtime::with_depth_cap(caps, depth_cap), caps, safe_depth, ty, language, last_tripped: None }
    }

    /// Execute runtime import `rt_index` with raw 64-bit ABI arguments `arg0` and `arg1`.
    ///
    /// # Errors
    /// Returns `Err` if `rt_index` does not identify a known `RtFn` import slot.
    pub fn call(&mut self, rt_index: u32, arg0: u64, arg1: u64) -> Result<RtCallOutcome, String> {
        let rt_fn = usize::try_from(rt_index)
            .ok()
            .and_then(|idx| RtFn::ALL.get(idx).copied())
            .ok_or_else(|| format!("unknown runtime import index {rt_index}"))?;

        let was_stopped = self.rt.faulted() != 0;
        let (returns_word, word, tripped_kind) = match rt_fn {
            RtFn::Cons => {
                let ptr = self.rt.cons((arg0, WordTag::Value), (arg1, WordTag::List));
                (true, ptr, Some(RxmCap::Heap))
            }
            RtFn::Head => (true, self.rt.head(arg0), None),
            RtFn::Tail => (true, self.rt.tail(arg0), None),
            RtFn::IsEmpty => (true, u64::from(heap::is_empty(arg0)), None),
            RtFn::Box => {
                let handle = self.rt.new_box((arg0, WordTag::Value));
                (true, handle, Some(RxmCap::Heap))
            }
            RtFn::BoxGet => (true, self.rt.box_get(arg0), None),
            RtFn::BoxSet => {
                self.rt.box_set(arg0, (arg1, WordTag::Value));
                (false, 0, None)
            }
            RtFn::Tick => (true, self.rt.tick(), Some(RxmCap::Steps)),
            RtFn::Enter => (true, self.rt.enter(), Some(RxmCap::Stack)),
            RtFn::Leave => {
                self.rt.leave();
                (false, 0, None)
            }
            RtFn::Faulted => (true, self.rt.faulted(), None),
            RtFn::Div => (true, self.rt.div(arg0, arg1), None),
            RtFn::Mod => (true, self.rt.modulo(arg0, arg1), None),
            RtFn::Fail => (true, self.rt.fail(arg0), None),
            RtFn::Trap => (true, self.rt.trap(arg0), None),
        };

        let tripped = if !was_stopped && self.rt.hit_cap { tripped_kind } else { None };
        if let Some(cap) = tripped {
            self.last_tripped = Some(cap);
        }
        let [b0, b1, b2, b3, b4, b5, b6, b7] = word.to_le_bytes();
        Ok(RtCallOutcome {
            returns_word,
            value_lo: u32::from_le_bytes([b0, b1, b2, b3]),
            value_hi: u32::from_le_bytes([b4, b5, b6, b7]),
            tripped,
            fault: self.rt.fault.clone(),
        })
    }

    /// This runtime, holding `messages`, the program's `fail` texts in pc order (`Program::fail_messages`),
    /// so a `rt_fail` call faults with the text its ordinal names.
    #[must_use]
    pub fn with_messages(mut self, messages: Vec<String>) -> Self {
        self.rt.messages = messages;
        self
    }

    /// Raise the step cap to `new_steps` and undo a paused `rt_tick` trip while preserving `safe_depth`.
    pub fn raise_step_cap(&mut self, new_steps: u64) {
        if matches!(self.last_tripped, Some(RxmCap::Stack | RxmCap::Heap)) {
            return;
        }
        let depth_cap = self.caps.stack.min(self.safe_depth);
        self.caps.steps = new_steps;
        self.rt.raise_cap(self.caps, Tripped::Tick);
        self.rt.depth_cap = depth_cap;
        if !self.rt.hit_cap {
            self.last_tripped = None;
        }
    }

    /// Return the newest `max_cells` cells and `max_boxes` boxes without result markings.
    #[must_use]
    pub fn heap_window(&self, max_cells: usize, max_boxes: usize) -> AsmHeapWindow {
        self.build_heap_window(max_cells, max_boxes, &BTreeSet::new(), 0)
    }

    /// Classify the finished or stopped run and decode `raw_word` against the program's `Ty`.
    #[must_use]
    pub fn decode_result(
        &self,
        raw_word: u64,
        max_cells: usize,
        max_boxes: usize,
        max_result: usize,
    ) -> AsmDecodeOutcome {
        if self.rt.hit_cap {
            return AsmDecodeOutcome {
                kind: AsmOutcomeKind::HitCap,
                decoded: None,
                fault: None,
                cap: self.last_tripped,
                heap: self.heap_window(max_cells, max_boxes),
            };
        }
        if let Some(msg) = &self.rt.fault {
            return AsmDecodeOutcome {
                kind: AsmOutcomeKind::Fault,
                decoded: None,
                fault: Some(msg.clone()),
                cap: None,
                heap: self.heap_window(max_cells, max_boxes),
            };
        }
        let heap = self.rt.heap();
        let outcome = RxmOutcome { result: raw_word, heap: heap.cells().to_vec() };
        let decoded = decoded_or_undecodable(decode_rxm_ty_opaque(&outcome, &self.ty), &self.ty, self.language);
        // Only mark and carry result cells when the decoded value prints cleanly and holds no function, matching rxm.
        let (reached, carry) = if cells_light(&self.ty) && matches!(decoded, Decoded::Value { .. }) {
            (reached_by_ty(raw_word, &self.ty, heap.cells()), max_result)
        } else {
            (BTreeSet::new(), 0)
        };
        AsmDecodeOutcome {
            kind: AsmOutcomeKind::Value,
            decoded: Some(decoded),
            fault: None,
            cap: None,
            heap: self.build_heap_window(max_cells, max_boxes, &reached, carry),
        }
    }

    /// Number of `rt_tick` steps recorded on the underlying runtime.
    #[must_use]
    pub fn steps(&self) -> u64 {
        self.rt.steps
    }

    /// Current call depth recorded on the underlying runtime.
    #[must_use]
    pub fn depth(&self) -> u64 {
        self.rt.depth
    }

    fn build_heap_window(
        &self,
        max_cells: usize,
        max_boxes: usize,
        reached: &BTreeSet<usize>,
        max_result: usize,
    ) -> AsmHeapWindow {
        let heap = self.rt.heap();
        let cells = heap_cells(heap.cells(), &heap.tags().cells, max_cells, std::iter::empty(), (reached, max_result));
        let boxes = heap_boxes(heap.boxes(), &heap.tags().boxes, max_boxes, std::iter::empty());
        AsmHeapWindow {
            heap_len: heap.cells().len(),
            result: result_cells(&cells, reached),
            cells,
            box_len: heap.boxes().len(),
            boxes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use redextape_core::tm::DEFAULT_CAPS;
    use redextape_core::trace::WordTag;
    use redextape_core::ty::Ty;

    fn word(outcome: &RtCallOutcome) -> u64 {
        assert!(outcome.returns_word, "expected word return, got {outcome:?}");
        u64::from(outcome.value_lo) | (u64::from(outcome.value_hi) << 32)
    }

    #[test]
    fn all_fifteen_rt_calls_execute_real_semantics_and_reject_unknown_index() {
        let mut rt = NativeRuntime::new(DEFAULT_CAPS, 16, Ty::Nat, Language::Redextape);
        let big = 0x1234_5678_9abc_def0_u64;

        let c = rt.call(0, big, 0).unwrap();
        assert_eq!((c.returns_word, c.tripped, c.fault.as_deref()), (true, None, None));
        assert_eq!(word(&c), 1);

        let h = rt.call(1, 1, 0).unwrap();
        assert_eq!((h.value_lo, h.value_hi), (0x9abc_def0, 0x1234_5678));
        assert_eq!(word(&h), big);

        let t = rt.call(2, 1, 0).unwrap();
        assert_eq!(word(&t), 0);

        assert_eq!(word(&rt.call(3, 0, 0).unwrap()), 1);
        assert_eq!(word(&rt.call(3, 1, 0).unwrap()), 0);

        let b = rt.call(4, 7, 0).unwrap();
        assert_eq!(word(&b), 1);
        assert_eq!(word(&rt.call(5, 1, 0).unwrap()), 7);

        let set = rt.call(6, 1, 99).unwrap();
        assert!(!set.returns_word);
        assert_eq!(word(&rt.call(5, 1, 0).unwrap()), 99);

        assert_eq!(word(&rt.call(7, 0, 0).unwrap()), 0);
        assert_eq!(rt.steps(), 1);

        assert_eq!(word(&rt.call(8, 0, 0).unwrap()), 0);
        assert_eq!(rt.depth(), 1);
        let leave = rt.call(9, 0, 0).unwrap();
        assert!(!leave.returns_word);
        assert_eq!(rt.depth(), 0);

        assert_eq!(word(&rt.call(10, 0, 0).unwrap()), 0);

        assert_eq!(word(&rt.call(11, 7, 2).unwrap()), 3);
        assert_eq!(word(&rt.call(12, 7, 2).unwrap()), 1);

        let win = rt.heap_window(10, 10);
        assert_eq!(win.heap_len, 1);
        assert_eq!(win.cells[0].head.tag, WordTag::Value);
        assert_eq!(win.cells[0].tail.tag, WordTag::List);
        assert_eq!(win.box_len, 1);
        assert_eq!(win.boxes[0].content.word, "99");
        assert_eq!(win.boxes[0].content.tag, WordTag::Value);
        assert!(win.result.is_none());

        assert!(rt.call(99, 0, 0).is_err());

        for (index, text) in [(11, "division by zero"), (12, "remainder by zero")] {
            let mut rt = NativeRuntime::new(DEFAULT_CAPS, 16, Ty::Nat, Language::Redextape);
            let zero = rt.call(index, 7, 0).unwrap();
            assert_eq!((word(&zero), zero.tripped, zero.fault.as_deref()), (0, None, Some(text)));
        }

        let messages = vec!["zero".to_string(), "one".to_string()];
        let mut rt = NativeRuntime::new(DEFAULT_CAPS, 16, Ty::Nat, Language::Redextape).with_messages(messages);
        let fail = rt.call(13, 1, 0).unwrap();
        assert_eq!((word(&fail), fail.tripped, fail.fault.as_deref()), (0, None, Some("one")));

        for (code, text) in [
            (0, "integer overflow"),
            (1, "division by zero"),
            (2, "remainder by zero"),
            (3, "cannot convert a negative integer to a natural number"),
        ] {
            let mut rt = NativeRuntime::new(DEFAULT_CAPS, 16, Ty::Int, Language::Redextape);
            let trapped = rt.call(14, code, 0).unwrap();
            assert_eq!((word(&trapped), trapped.tripped, trapped.fault.as_deref()), (0, None, Some(text)));
        }
    }

    /// A `List<String>` prints its strings as literals and marks every cell it reaches, each string's
    /// as well as the outer list's, as the `List<List<Nat>>` above does.
    #[test]
    fn a_list_of_strings_decodes_as_literals_and_marks_each_strings_cells() {
        let ty = Ty::List(Box::new(Ty::String));
        let mut rt = NativeRuntime::new(DEFAULT_CAPS, 16, ty, Language::Redextape);
        let i = word(&rt.call(0, u64::from('i'), 0).unwrap());
        let hi = word(&rt.call(0, u64::from('h'), i).unwrap());
        let outer_tail = word(&rt.call(0, 0, 0).unwrap());
        let outer = word(&rt.call(0, hi, outer_tail).unwrap());
        let _unrelated = word(&rt.call(0, 99, 0).unwrap());

        let outcome = rt.decode_result(outer, 10, 10, 10);
        assert_eq!(outcome.decoded, Some(Decoded::Value { text: "[\"hi\", \"\"]".to_string() }));
        let result = outcome.heap.result.expect("a list of strings marks its cells");
        assert_eq!(result.shown, vec![4, 3, 2, 1]);
        assert_eq!(result.len, 4);
    }

    #[test]
    fn nested_list_result_decodes_and_marks_all_inner_cells() {
        let ty = Ty::List(Box::new(Ty::List(Box::new(Ty::Nat))));
        let mut rt = NativeRuntime::new(DEFAULT_CAPS, 16, ty, Language::Redextape);
        let c1 = word(&rt.call(0, 10, 0).unwrap());
        let c2 = word(&rt.call(0, 20, 0).unwrap());
        let c3 = word(&rt.call(0, c2, 0).unwrap());
        let c4 = word(&rt.call(0, c1, c3).unwrap());
        let _unrelated = word(&rt.call(0, 99, 0).unwrap());

        let outcome = rt.decode_result(c4, 10, 10, 10);
        assert_eq!(outcome.kind, AsmOutcomeKind::Value);
        assert_eq!(outcome.decoded, Some(Decoded::Value { text: "[[10], [20]]".to_string() }));
        assert_eq!(outcome.fault, None);
        assert_eq!(outcome.cap, None);
        let result = outcome.heap.result.expect("nested list should mark result cells");
        assert_eq!(result.shown, vec![4, 3, 2, 1]);
        assert_eq!(result.len, 4);

        let tight = rt.decode_result(c4, 0, 0, 4);
        let tight_result = tight.heap.result.expect("carry should retain result cells");
        assert_eq!(tight_result.shown, vec![4, 3, 2, 1]);
        assert_eq!(tight_result.len, 4);
    }

    #[test]
    fn step_cap_trip_and_raise_step_cap_repeats_the_tick_cleanly() {
        let caps = Caps { steps: 1, stack: 100, ..DEFAULT_CAPS };
        let mut rt = NativeRuntime::new(caps, 2, Ty::Nat, Language::Redextape);

        let first = rt.call(7, 0, 0).unwrap();
        assert_eq!((word(&first), first.tripped, rt.steps()), (0, None, 1));

        let tripped = rt.call(7, 0, 0).unwrap();
        assert_eq!(tripped.tripped, Some(RxmCap::Steps));
        assert_eq!(word(&tripped), 1);

        let paused = rt.decode_result(0, 10, 10, 10);
        assert_eq!(paused.kind, AsmOutcomeKind::HitCap);
        assert_eq!(paused.cap, Some(RxmCap::Steps));
        assert_eq!(paused.decoded, None);
        assert_eq!(paused.fault, None);

        rt.raise_step_cap(3);
        let repeated = rt.call(7, 0, 0).unwrap();
        assert_eq!((word(&repeated), repeated.tripped, rt.steps()), (0, None, 2));

        let third = rt.call(7, 0, 0).unwrap();
        assert_eq!((word(&third), third.tripped, rt.steps()), (0, None, 3));

        assert_eq!(word(&rt.call(8, 0, 0).unwrap()), 0);
        assert_eq!(word(&rt.call(8, 0, 0).unwrap()), 0);
        let stack_trip = rt.call(8, 0, 0).unwrap();
        assert_eq!(stack_trip.tripped, Some(RxmCap::Stack));
        assert_eq!(word(&stack_trip), 1);
    }

    #[test]
    fn fault_latches_and_subsequent_calls_become_noops_preserving_fault() {
        let caps = Caps { steps: 1, ..DEFAULT_CAPS };
        let mut rt = NativeRuntime::new(caps, 16, Ty::Nat, Language::Redextape);
        let _c = word(&rt.call(0, 7, 0).unwrap());
        let _b = word(&rt.call(4, 5, 0).unwrap());

        let faulted = rt.call(1, 0, 0).unwrap();
        assert_eq!(faulted.fault.as_deref(), Some("head of empty list"));
        assert_eq!(faulted.tripped, None);
        assert_eq!(word(&faulted), 0);

        let check = rt.call(10, 0, 0).unwrap();
        assert_eq!(word(&check), 1);
        assert_eq!(check.tripped, None);

        let tick1 = rt.call(7, 0, 0).unwrap();
        assert_eq!(word(&tick1), 1);
        assert_eq!(tick1.tripped, None);
        let tick2 = rt.call(7, 0, 0).unwrap();
        assert_eq!(word(&tick2), 1);
        assert_eq!(tick2.tripped, None);
        assert_eq!(rt.steps(), 0);

        assert_eq!(word(&rt.call(0, 9, 0).unwrap()), 0);
        let _ = rt.call(6, 1, 99).unwrap();
        assert_eq!(word(&rt.call(8, 0, 0).unwrap()), 1);
        assert_eq!(rt.depth(), 0);

        let win = rt.heap_window(10, 10);
        assert_eq!(win.heap_len, 1);
        assert_eq!(win.boxes[0].content.word, "5");

        let outcome = rt.decode_result(0, 10, 10, 10);
        assert_eq!(outcome.kind, AsmOutcomeKind::Fault);
        assert_eq!(outcome.fault.as_deref(), Some("head of empty list"));
        assert_eq!(outcome.cap, None);
        assert_eq!(outcome.decoded, None);
    }

    #[test]
    fn heap_cap_trips_on_cons_and_box_and_is_not_cleared_by_raise_step_cap() {
        let caps = Caps { heap: 1, ..DEFAULT_CAPS };
        let mut rt = NativeRuntime::new(caps, 16, Ty::List(Box::new(Ty::Nat)), Language::Redextape);
        assert_eq!(word(&rt.call(0, 1, 0).unwrap()), 1);
        let capped = rt.call(0, 2, 0).unwrap();
        assert_eq!(capped.tripped, Some(RxmCap::Heap));
        assert_eq!(word(&capped), 0);

        rt.raise_step_cap(1_000);
        let decoded = rt.decode_result(0, 10, 10, 10);
        assert_eq!(decoded.kind, AsmOutcomeKind::HitCap);
        assert_eq!(decoded.cap, Some(RxmCap::Heap));

        let mut rt_box = NativeRuntime::new(caps, 16, Ty::Nat, Language::Redextape);
        assert_eq!(word(&rt_box.call(4, 1, 0).unwrap()), 1);
        let box_capped = rt_box.call(4, 2, 0).unwrap();
        assert_eq!(box_capped.tripped, Some(RxmCap::Heap));
        assert_eq!(word(&box_capped), 0);
    }

    /// A tuple reads by its type, `(1, true)`, where its cons list read untyped is `[1, 1]`, and lights its two cells.
    #[test]
    fn a_tuple_result_reads_by_its_type() {
        let mut rt = NativeRuntime::new(DEFAULT_CAPS, 16, Ty::Tuple(vec![Ty::Nat, Ty::Bool]), Language::Redextape);
        let part1 = word(&rt.call(0, 1, 0).unwrap());
        let pair = word(&rt.call(0, 1, part1).unwrap());
        let outcome = rt.decode_result(pair, 10, 10, 10);
        assert_eq!(outcome.kind, AsmOutcomeKind::Value);
        assert_eq!(outcome.decoded, Some(Decoded::Value { text: "(1, true)".to_string() }));
        assert_eq!(outcome.heap.result.map(|r| r.len), Some(2), "the tuple's two cells are its result cells");
    }

    /// A tuple of a character and a string reads as their literals, as each does alone.
    #[test]
    fn a_tuple_of_a_char_and_a_string_reads_as_literals() {
        let mut rt = NativeRuntime::new(DEFAULT_CAPS, 16, Ty::Tuple(vec![Ty::Char, Ty::String]), Language::Redextape);
        let mut s = 0;
        for c in "2 3".chars().rev() {
            s = word(&rt.call(0, u64::from(c), s).unwrap());
        }
        let part1 = word(&rt.call(0, s, 0).unwrap());
        let pair = word(&rt.call(0, u64::from('1'), part1).unwrap());
        let outcome = rt.decode_result(pair, 10, 10, 10);
        assert_eq!(outcome.decoded, Some(Decoded::Value { text: "('1', \"2 3\")".to_string() }));
    }

    #[test]
    fn undecodable_list_omits_result_cell_markings() {
        let ty = Ty::List(Box::new(Ty::Bool));
        let mut rt = NativeRuntime::new(DEFAULT_CAPS, 16, ty, Language::Redextape);
        let c = word(&rt.call(0, 7, 0).unwrap());
        let outcome = rt.decode_result(c, 10, 10, 10);
        assert_eq!(outcome.kind, AsmOutcomeKind::Value);
        assert_eq!(outcome.decoded, Some(Decoded::Undecodable));
        assert!(outcome.heap.result.is_none());
    }

    /// A bare function reads `<fn>`, and its word reaches no cell with or without `cells_light`, since
    /// `reached_by_ty` walks list spines alone; the list test below is the one that guards the gate.
    #[test]
    fn a_function_result_reads_as_fn_and_reaches_no_cell() {
        let mut rt =
            NativeRuntime::new(DEFAULT_CAPS, 16, Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat)), Language::Redextape);
        let closure = word(&rt.call(0, 0, 0).unwrap());
        let outcome = rt.decode_result(closure, 10, 10, 10);
        assert_eq!(outcome.kind, AsmOutcomeKind::Value);
        assert_eq!(outcome.decoded, Some(Decoded::Value { text: "<fn>".to_string() }));
        assert!(outcome.heap.result.is_none(), "a bare function's word reached a cell");
    }

    #[test]
    fn a_list_of_functions_reads_as_fns_and_carries_no_result_cells() {
        let fun = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        let mut rt = NativeRuntime::new(DEFAULT_CAPS, 16, Ty::List(Box::new(fun)), Language::Redextape);
        let f = word(&rt.call(0, 0, 0).unwrap());
        let g = word(&rt.call(0, 0, 0).unwrap());
        let tail = word(&rt.call(0, g, 0).unwrap());
        let list = word(&rt.call(0, f, tail).unwrap());
        let outcome = rt.decode_result(list, 10, 10, 10);
        assert_eq!(outcome.decoded, Some(Decoded::Value { text: "[<fn>, <fn>]".to_string() }));
        assert_eq!(outcome.heap.result, None, "the spine of a list of functions lit");
        assert_eq!(outcome.heap.cells.len(), 4, "precondition: both closures and the spine on the heap");
    }
}
