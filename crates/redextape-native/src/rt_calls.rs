//! What a runtime call answers when a stepper makes it from Rust: the one copy of the rules for each import's
//! word and tag, and for the cap that refuses it, which every stepper follows whatever IR it steps.

use redextape_core::heap::{self, HeapFault, VecTags};
use redextape_core::trace::{RxmCap, WordTag};
use redextape_native_rt::{Runtime, Tripped};

use crate::rt_imports::RtFn;

/// The word `import`'s `Runtime` method returns, with its tag, or `None` for one that returns nothing.
/// `a` and `b` are the call's arguments after the runtime pointer, with their tags, `(0, Value)` past
/// those it takes. A cell or box stores its words' tags; a read returns the tag stored with the word it
/// read; every other import makes a plain number, as every import does once the run has stopped.
pub fn answer(rt: &mut Runtime<VecTags<WordTag>>, import: RtFn, [a, b]: [(u64, WordTag); 2]) -> Option<(u64, WordTag)> {
    let answer = match import {
        RtFn::Cons => Some((rt.cons(a, b), WordTag::List)),
        RtFn::Head => Some((rt.head(a.0), stored_tag(rt.heap().head(a.0)))),
        RtFn::Tail => Some((rt.tail(a.0), stored_tag(rt.heap().tail(a.0)))),
        RtFn::IsEmpty => Some((u64::from(heap::is_empty(a.0)), WordTag::Value)),
        RtFn::Box => Some((rt.new_box(a), WordTag::Box)),
        RtFn::BoxGet => Some((rt.box_get(a.0), stored_tag(rt.heap().box_get(a.0)))),
        RtFn::BoxSet => {
            rt.box_set(a.0, b);
            None
        }
        RtFn::Tick => Some((rt.tick(), WordTag::Value)),
        RtFn::Enter => Some((rt.enter(), WordTag::Value)),
        RtFn::Leave => {
            rt.leave();
            None
        }
        RtFn::Faulted => Some((rt.faulted(), WordTag::Value)),
        RtFn::Div => Some((rt.div(a.0, b.0), WordTag::Value)),
        RtFn::Mod => Some((rt.modulo(a.0, b.0), WordTag::Value)),
        RtFn::Fail => Some((rt.fail(a.0), WordTag::Value)),
        RtFn::Trap => Some((rt.trap(a.0), WordTag::Value)),
    };
    answer.map(|(word, tag)| (word, answered_tag(rt, tag)))
}

/// A cap's refusal of `import`: the call as `Runtime::raise_cap` names it, and the cap the run stops at.
/// `None` for an import no cap refuses.
#[must_use]
pub fn refusal(import: RtFn) -> Option<(Tripped, RxmCap)> {
    match import {
        RtFn::Tick => Some((Tripped::Tick, RxmCap::Steps)),
        RtFn::Enter => Some((Tripped::Enter, RxmCap::Stack)),
        RtFn::Cons | RtFn::Box => Some((Tripped::Alloc, RxmCap::Heap)),
        RtFn::Head
        | RtFn::Tail
        | RtFn::IsEmpty
        | RtFn::BoxGet
        | RtFn::BoxSet
        | RtFn::Leave
        | RtFn::Faulted
        | RtFn::Div
        | RtFn::Mod
        | RtFn::Fail
        | RtFn::Trap => None,
    }
}

/// The tag `read`, a read of the heap, found stored with its word, or `Value` for a read that faulted.
fn stored_tag(read: Result<(u64, WordTag), HeapFault>) -> WordTag {
    read.map_or(WordTag::Value, |(_, tag)| tag)
}

/// The tag of a word `rt` answered a call with: `tag`, or `Value` once a fault or a cap has stopped the run,
/// since `Runtime`'s heap calls then return 0 without allocating or reading, and its guards 1.
/// `Runtime::faulted` is the runtime's own answer to whether it has stopped, so the rule is not restated here.
fn answered_tag(rt: &Runtime<VecTags<WordTag>>, tag: WordTag) -> WordTag {
    if rt.faulted() != 0 { WordTag::Value } else { tag }
}

#[cfg(test)]
mod tests {
    use redextape_core::heap::VecTags;
    use redextape_core::tm::{Caps, DEFAULT_CAPS};
    use redextape_core::trace::{RxmCap, WordTag};
    use redextape_native_rt::Runtime;

    use super::{answer, answered_tag, refusal, stored_tag};
    use crate::rt_imports::RtFn;

    /// Past the arguments a call takes.
    const NONE: (u64, WordTag) = (0, WordTag::Value);

    /// A cell and a box give each word back with the tag it went in with, and answer their own pointers as a list
    /// and a box.
    #[test]
    fn a_cell_and_a_box_give_back_their_words_with_their_tags() {
        let (list, a_box, seven) = ((1, WordTag::List), (1, WordTag::Box), (7, WordTag::Value));
        let mut rt = Runtime::<VecTags<WordTag>>::new(DEFAULT_CAPS);
        let mut call = |import, a, b| answer(&mut rt, import, [a, b]);
        assert_eq!(call(RtFn::Cons, seven, NONE), Some(list));
        assert_eq!(call(RtFn::Box, list, NONE), Some(a_box));
        let both = (2, WordTag::List);
        assert_eq!(call(RtFn::Cons, a_box, list), Some(both));
        assert_eq!(call(RtFn::Head, both, NONE), Some(a_box));
        assert_eq!(call(RtFn::Tail, both, NONE), Some(list));
        assert_eq!(call(RtFn::Head, list, NONE), Some(seven));
        assert_eq!(call(RtFn::BoxGet, a_box, NONE), Some(list));
        assert_eq!(call(RtFn::BoxSet, a_box, both), None);
        assert_eq!(call(RtFn::BoxGet, a_box, NONE), Some(both));
        assert_eq!(call(RtFn::BoxSet, a_box, seven), None);
        assert_eq!(call(RtFn::BoxGet, a_box, NONE), Some(seven));
    }

    /// Every other call answers a plain number, whatever it is passed, or nothing.
    #[test]
    fn a_call_that_reads_no_word_answers_a_plain_number() {
        let (list, a_box, number) = ((7, WordTag::List), (2, WordTag::Box), |n| Some((n, WordTag::Value)));
        let mut rt = Runtime::<VecTags<WordTag>>::new(DEFAULT_CAPS);
        rt.messages = vec!["boom".to_string()];
        assert_eq!(answer(&mut rt, RtFn::IsEmpty, [list, NONE]), number(0));
        assert_eq!(answer(&mut rt, RtFn::IsEmpty, [(0, WordTag::List), NONE]), number(1));
        assert_eq!(answer(&mut rt, RtFn::Div, [list, a_box]), number(3));
        assert_eq!(answer(&mut rt, RtFn::Mod, [list, a_box]), number(1));
        assert_eq!(answer(&mut rt, RtFn::Tick, [NONE, NONE]), number(0));
        assert_eq!(answer(&mut rt, RtFn::Enter, [NONE, NONE]), number(0));
        assert_eq!((rt.steps, rt.depth), (1, 1));
        assert_eq!(answer(&mut rt, RtFn::Leave, [NONE, NONE]), None);
        assert_eq!((rt.steps, rt.depth), (1, 0));
        assert_eq!(answer(&mut rt, RtFn::Faulted, [NONE, NONE]), number(0));
        assert_eq!(answer(&mut rt, RtFn::Fail, [NONE, NONE]), number(0));
        assert_eq!(rt.fault.as_deref(), Some("boom"));
        assert_eq!(answer(&mut rt, RtFn::Faulted, [NONE, NONE]), number(1));
        assert_eq!(answer(&mut rt, RtFn::Cons, [list, a_box]), number(0), "a stopped run makes no cell");
        let mut trapped = Runtime::<VecTags<WordTag>>::new(DEFAULT_CAPS);
        assert_eq!(answer(&mut trapped, RtFn::Trap, [(1, WordTag::List), NONE]), number(0));
        assert_eq!(trapped.fault.as_deref(), Some("division by zero"));
    }

    /// With no room under any cap, the runtime stops exactly the calls `refusal` names. Raising the cap it names, for
    /// the call it names, lets the same call through and counts it once.
    #[test]
    fn a_refusal_names_the_cap_that_stops_its_call() {
        let full = Caps { steps: 1, stack: 1, heap: 0, mem: DEFAULT_CAPS.mem };
        for import in RtFn::ALL {
            let mut rt = Runtime::<VecTags<WordTag>>::new(full);
            // A count already made, for undoing the wrong one to take away.
            (rt.steps, rt.depth) = (1, 1);
            answer(&mut rt, import, [NONE, NONE]);
            assert_eq!(rt.hit_cap, refusal(import).is_some(), "{import:?}");
            let Some((tripped, cap)) = refusal(import) else { continue };
            let raised = match cap {
                RxmCap::Steps => Caps { steps: 2, ..full },
                RxmCap::Stack => Caps { stack: 2, ..full },
                RxmCap::Heap => Caps { heap: 1, ..full },
                RxmCap::Mem => panic!("{import:?}: no runtime call counts frame memory"),
            };
            rt.raise_cap(raised, tripped);
            answer(&mut rt, import, [NONE, NONE]);
            assert!(!rt.hit_cap, "{import:?} is refused again");
            let counts = (1 + u64::from(import == RtFn::Tick), 1 + u64::from(import == RtFn::Enter));
            assert_eq!((rt.steps, rt.depth), counts, "{import:?}");
        }
    }

    #[test]
    fn a_read_takes_the_tag_its_cell_stores() {
        let mut rt = Runtime::<VecTags<WordTag>>::new(DEFAULT_CAPS);
        let inner = rt.cons((7, WordTag::Value), (0, WordTag::Value));
        let outer = rt.cons((inner, WordTag::List), (0, WordTag::Value));
        assert_eq!(stored_tag(rt.heap().head(outer)), WordTag::List);
    }

    /// A read that faults, the head of nil here, finds no word stored, so the 0 it answers is no list.
    #[test]
    fn a_faulting_read_is_a_plain_number() {
        let rt = Runtime::<VecTags<WordTag>>::new(DEFAULT_CAPS);
        assert_eq!(stored_tag(rt.heap().head(0)), WordTag::Value);
    }

    #[test]
    fn a_word_answered_while_the_run_goes_on_keeps_its_tag() {
        let running = Runtime::<VecTags<WordTag>>::new(DEFAULT_CAPS);
        for tag in [WordTag::Value, WordTag::List, WordTag::Box] {
            assert_eq!(answered_tag(&running, tag), tag);
        }
    }

    /// Once the run has stopped, a heap call returns 0 without allocating or reading, so its word is no list
    /// or box, whatever the call would make or the cell it names holds.
    #[test]
    fn a_word_answered_after_the_run_stopped_is_a_plain_number() {
        let mut faulted = Runtime::<VecTags<WordTag>>::new(DEFAULT_CAPS);
        faulted.fault = Some("head of empty list".to_string());
        let mut capped = Runtime::<VecTags<WordTag>>::new(DEFAULT_CAPS);
        capped.hit_cap = true;
        for tag in [WordTag::Value, WordTag::List, WordTag::Box] {
            assert_eq!(answered_tag(&faulted, tag), WordTag::Value, "{tag:?} after a fault");
            assert_eq!(answered_tag(&capped, tag), WordTag::Value, "{tag:?} at a cap");
        }
    }
}
