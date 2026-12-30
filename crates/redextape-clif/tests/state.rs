// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
//! The frame a view reads from a CLIF run: the running frame's values with their tags and registers, the
//! call stack top first, and the heap the shown values reach.

// Each test target uses its own part of the shared helpers.
#[allow(dead_code)]
mod common;

use common::{TIGHT, corpus, program_of};
use cranelift_codegen::ir::{ExternalName, Function, Inst, InstructionData, Opcode};
use redextape_clif::{ClifAt, ClifEnd, ClifState, ClifValue, ClifWindow, Origin, Stepper};
use redextape_core::tm::{Caps, DEFAULT_CAPS, Program};
use redextape_core::trace::{RxmCap, RxmCursor, RxmStatus, WordTag};
use redextape_core::viewmodel::{RxmBox, RxmCell, RxmWord};
use redextape_native::{Listing, RtFn, build_listing};

const LISTINGS: [Listing; 2] = [Listing::AsBuilt, Listing::Optimized];
const WINDOW: ClifWindow = ClifWindow { values: 64, frames: 8, cells: 16, boxes: 16, result: 64 };
// Cuts the corpus's runs reach, so that cutting is tested.
const NARROW: ClifWindow = ClifWindow { values: 2, frames: 2, cells: 16, boxes: 16, result: 64 };
// A window no run's values reach, so its `values` are every value the running frame has set.
const EVERY: ClifWindow = ClifWindow { values: usize::MAX, ..WINDOW };
const FACT: &str = include_str!("../../../web/src/examples/fact.rxt");
const FACT_12: &str = include_str!("../../../web/src/examples/fact-12.rxt");
const IS_EVEN: &str = include_str!("../../../web/src/examples/is-even.rxt");
const SUM_TO: &str = include_str!("../../../web/src/examples/sum-to.rxt");

/// `src`, a λ program, built as `listing`.
fn build(src: &str, listing: Listing) -> Vec<Function> {
    build_listing(&program_of(src, src), listing).unwrap()
}

/// The result of the one call `func` makes to runtime import `import`.
fn result_of_call(func: &Function, import: RtFn) -> u32 {
    let calls: Vec<_> = func
        .layout
        .blocks()
        .flat_map(|block| func.layout.block_insts(block))
        .filter(|&inst| match func.dfg.insts[inst] {
            InstructionData::Call { func_ref, .. } => match func.dfg.ext_funcs[func_ref].name {
                ExternalName::User(name) => func.params.user_named_funcs()[name].index == import as u32,
                _ => false,
            },
            _ => false,
        })
        .collect();
    assert_eq!(calls.len(), 1, "{} calls {import:?} {} times", func.name, calls.len());
    func.dfg.inst_results(calls[0])[0].as_u32()
}

/// `src` built as `listing` and run to its end, which must be `Ran`: the state there.
fn ran(src: &str, listing: Listing) -> ClifState {
    let funcs = build(src, listing);
    let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
    stepper.run(u64::MAX);
    assert!(matches!(stepper.status(), Some(ClifEnd::Ran(_))), "{src} {}: {:?}", listing.name(), stepper.status());
    stepper.state(WINDOW)
}

/// The value main's `return` at `at` names, read from the listing, its aliases followed, and whether
/// the operand was an alias.
fn return_operand(funcs: &[Function], at: ClifAt) -> (u32, bool) {
    assert_eq!(at.function, 0, "the run ended outside main");
    let main = &funcs[0];
    let inst = Inst::from_u32(at.inst);
    assert_eq!(main.dfg.insts[inst].opcode(), Opcode::Return, "{inst} is not a return");
    let operand = main.dfg.inst_args(inst)[0];
    let resolved = main.dfg.resolve_aliases(operand);
    (resolved.as_u32(), resolved != operand)
}

/// Checks `state`, a `Ran` end's frame cut to `window` values, against `set`, every value the frame has
/// set: `values` holds the returned value's row, ascends and fits the window, and where the first `window`
/// set values miss the returned one, it is the first `window - 1` and then its row. True when they missed it.
fn assert_the_window_holds_the_returned_value(set: &[ClifValue], state: &ClifState, window: usize, at: &str) -> bool {
    let returned = state.returned.unwrap_or_else(|| panic!("{at}: no returned value"));
    let row = set.iter().find(|v| v.value == returned).unwrap_or_else(|| panic!("{at}: v{returned} is not set"));
    let numbers: Vec<u32> = state.values.iter().map(|v| v.value).collect();
    assert!(numbers.contains(&returned), "{at}: v{returned} is not in {numbers:?}");
    assert!(numbers.windows(2).all(|w| w[0] < w[1]), "{at}: {numbers:?}");
    assert!(state.values.len() <= window, "{at}: {numbers:?}");
    let first = &set[..set.len().min(window)];
    let missed = !first.contains(row);
    if missed {
        assert_eq!(state.values[..window - 1], first[..window - 1], "{at}");
        assert_eq!(state.values.last(), Some(row), "{at}");
    } else {
        assert_eq!(state.values[..], first[..], "{at}");
    }
    missed
}

/// `stepper`'s state after steps until `until` holds of it; fails if the run ends first.
fn step_until(stepper: &mut Stepper<'_>, until: impl Fn(&ClifState) -> bool) -> ClifState {
    loop {
        let state = stepper.state(WINDOW);
        if until(&state) {
            return state;
        }
        assert!(stepper.step(), "the run ended at step {} with {:?}", state.step, stepper.status());
    }
}

#[test]
fn tags_follow_the_runtime_calls() {
    for listing in LISTINGS {
        let src = "head(cons(cons(7, nil), nil))";
        let funcs = build(src, listing);
        let state = ran(src, listing);
        let cells = [
            RxmCell { cell: 2, head: RxmWord::of(1, WordTag::List), tail: RxmWord::of(0, WordTag::Value) },
            RxmCell { cell: 1, head: RxmWord::of(7, WordTag::Value), tail: RxmWord::of(0, WordTag::Value) },
        ];
        assert_eq!(state.cells, cells, "{}", listing.name());
        // The inner `cons` returns a list word 1 as well, so the `rt_head` result is named by its value.
        let head = result_of_call(&funcs[0], RtFn::Head);
        let read = state.values.iter().find(|v| v.value == head);
        assert_eq!(read.map(|v| &v.word), Some(&RxmWord::of(1, WordTag::List)), "{}", listing.name());
    }
}

#[test]
fn tags_cross_block_parameters() {
    let src = "let xs = if 1 == 1 { cons(7, nil) } else { nil }; head(cons(xs, nil))";
    let cells = ran(src, Listing::AsBuilt).cells;
    let cell = cells.iter().find(|c| c.cell == 2).unwrap();
    assert_eq!(cell.head, RxmWord::of(1, WordTag::List));
}

#[test]
fn a_tail_takes_the_tag_its_cell_stores() {
    for listing in LISTINGS {
        let src = "tail(cons(1, cons(7, nil)))";
        let funcs = build(src, listing);
        let state = ran(src, listing);
        let tail = result_of_call(&funcs[0], RtFn::Tail);
        let read = state.values.iter().find(|v| v.value == tail);
        assert_eq!(read.map(|v| &v.word), Some(&RxmWord::of(1, WordTag::List)), "{}", listing.name());
    }
}

/// `make`'s list reaches `main` through its call's result, and `wrap` through its parameter.
#[test]
fn tags_cross_calls() {
    for listing in LISTINGS {
        let state = ran("fn wrap(xs) { cons(xs, nil) } fn make(n) { cons(n, nil) } wrap(make(7))", listing);
        assert_eq!(state.heap_len, 2, "{}", listing.name());
        let wrapped = RxmCell { cell: 2, head: RxmWord::of(1, WordTag::List), tail: RxmWord::of(0, WordTag::Value) };
        assert_eq!(state.cells.first(), Some(&wrapped), "{}", listing.name());
    }
}

/// The closure's capture boxes `v`: the box stores the list's tag, `v = ..` replaces it, a read returns it,
/// and the handle is a box word.
#[test]
fn tags_follow_boxes() {
    let cases = [
        ("let mut v = cons(7, nil); let get = |x| v; cons(get(0), nil)", 1),
        ("let mut v = cons(7, nil); let get = |x| v; v = cons(8, nil); cons(get(0), nil)", 4),
    ];
    for (src, list) in cases {
        for listing in LISTINGS {
            let state = ran(src, listing);
            let name = format!("{src} {}", listing.name());
            assert_eq!(state.box_len, 1, "{name}");
            assert_eq!(state.boxes, [RxmBox { handle: 1, content: RxmWord::of(list, WordTag::List) }], "{name}");
            assert!(state.values.iter().any(|v| v.word == RxmWord::of(1, WordTag::Box)), "{name}: {:?}", state.values);
            // The newest cell is the program's `cons(get(0), nil)`.
            assert_eq!(state.cells.first().map(|c| &c.head), Some(&RxmWord::of(list, WordTag::List)), "{name}");
        }
    }
}

/// A callee that faults returns to its caller, which runs on to its next guard, so the caller's `cons` or
/// box runs after the fault. The runtime then returns 0 without allocating, a plain number, as a read in
/// the same state is. Every case's word is read in both listings before one assertion holds them all, so a
/// failure shows each case and listing that fails rather than stopping at the first.
#[test]
fn a_cons_or_box_after_a_fault_is_a_plain_number() {
    let cases = [
        ("fn f(x) { head(nil) } cons(f(0), nil)", RtFn::Cons),
        ("fn f(x) { head(nil) } let mut v = f(0); let get = |x| v; get(0)", RtFn::Box),
    ];
    let mut made = Vec::new();
    for (src, import) in cases {
        for listing in LISTINGS {
            let name = format!("{src} {}", listing.name());
            let funcs = build(src, listing);
            let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
            stepper.run(u64::MAX);
            assert!(matches!(stepper.status(), Some(ClifEnd::Fault { .. })), "{name}: {:?}", stepper.status());
            let state = stepper.state(WINDOW);
            assert_eq!((state.heap_len, state.box_len), (0, 0), "{name}: nothing was allocated");
            let value = result_of_call(&funcs[0], import);
            let word = state.values.into_iter().find(|v| v.value == value).map(|v| v.word);
            made.push((name, word));
        }
    }
    let plain: Vec<_> = made.iter().map(|(name, _)| (name.clone(), Some(RxmWord::of(0, WordTag::Value)))).collect();
    assert_eq!(made, plain);
}

/// The heap cap refuses a `cons` or box before the call sets its value, so the run pauses at the call
/// with that value unset. `Stepper::raise_caps` clears the runtime's stop, and the call runs again on the
/// next step; the run has not stopped then, so the word it makes is a list or box, not the plain 0 a
/// stopped run makes. Every case's word is read in both listings before one assertion holds them all.
#[test]
fn a_cons_or_box_repeated_after_a_heap_pause_is_a_list_or_box() {
    let cases = [
        ("fn f(x) { x } cons(f(0), nil)", RtFn::Cons, RxmWord::of(1, WordTag::List)),
        ("fn f(x) { x } let mut v = f(0); let get = |x| v; get(0)", RtFn::Box, RxmWord::of(1, WordTag::Box)),
    ];
    let no_heap = Caps { heap: 0, ..DEFAULT_CAPS };
    let mut made = Vec::new();
    let mut want = Vec::new();
    for (src, import, word) in cases {
        for listing in LISTINGS {
            let name = format!("{src} {}", listing.name());
            let funcs = build(src, listing);
            let value = result_of_call(&funcs[0], import);
            let mut stepper = Stepper::new(&funcs, no_heap);
            stepper.run(u64::MAX);
            assert_eq!(stepper.status(), Some(&ClifEnd::Capped(RxmCap::Heap)), "{name}");
            let unset = stepper.state(WINDOW).values.iter().all(|v| v.value != value);
            assert!(unset, "{name}: the refused call set v{value}");
            stepper.raise_caps(DEFAULT_CAPS);
            assert!(stepper.step(), "{name}: the repeat ended the run with {:?}", stepper.status());
            let state = stepper.state(WINDOW);
            made.push((name.clone(), state.values.into_iter().find(|v| v.value == value).map(|v| v.word)));
            want.push((name, Some(word.clone())));
        }
    }
    assert_eq!(made, want);
}

#[test]
fn frames_read_top_first() {
    let funcs = build(FACT, Listing::AsBuilt);
    let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
    let state = step_until(&mut stepper, |state| state.depth == 3);
    assert_eq!(state.frames.len(), 3);
    assert_eq!(state.frames[0], state.at);
    assert_eq!(state.frames[1].function, 1);
    assert_eq!(state.frames[2].function, 0);
}

#[test]
fn values_carry_their_registers() {
    let funcs = build(FACT, Listing::AsBuilt);
    let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
    let start = stepper.state(WINDOW);
    let main = &funcs[0];
    let entry = main.layout.entry_block().unwrap();
    let first = main.layout.first_inst(entry).unwrap();
    assert_eq!(start.at, ClifAt { function: 0, inst: first.as_u32() });
    assert_eq!(start.next, Some(start.at));
    let params: Vec<u32> = main.dfg.block_params(entry).iter().map(|v| v.as_u32()).collect();
    assert_eq!(start.values.iter().map(|v| v.value).collect::<Vec<_>>(), params, "main's one parameter");
    assert_eq!(start.values_len, 1);

    let state = step_until(&mut stepper, |state| state.at.function == 1);
    assert!(state.values.iter().any(|v| v.regs.iter().any(|r| r == "a0") && v.word.word == "4"), "{:?}", state.values);
}

/// Every step's state builds without reading a value the run has not set, which `Frame::get` would panic
/// on, and is cut to the window.
#[test]
fn the_state_reads_only_set_values_at_every_step() {
    for (key, prog) in corpus().into_iter().filter(|(key, _)| !key.starts_with("measure-")) {
        for listing in LISTINGS {
            let funcs = build_listing(&prog, listing).unwrap();
            let mut stepper = Stepper::new(&funcs, TIGHT);
            let name = format!("{key} {}", listing.name());
            loop {
                let state = stepper.state(WINDOW);
                let at = format!("{name} step {}", state.step);
                assert_eq!(state.step, stepper.steps_taken(), "{at}");
                let numbers: Vec<u32> = state.values.iter().map(|v| v.value).collect();
                assert!(numbers.windows(2).all(|w| w[0] < w[1]), "{at}: {numbers:?}");
                assert!(state.values.len() <= WINDOW.values.min(state.values_len), "{at}");
                assert_eq!(state.frames.len(), state.depth.min(WINDOW.frames), "{at}");
                let func = &funcs[state.at.function as usize];
                let loc = func.srcloc(Inst::from_u32(state.at.inst));
                assert_eq!(state.pc, (!loc.is_default()).then(|| loc.bits()), "{at}");
                let narrow = stepper.state(NARROW);
                assert_eq!(narrow.values_len, state.values_len, "{at}");
                if matches!(stepper.status(), Some(ClifEnd::Ran(_))) {
                    let set = stepper.state(EVERY).values;
                    assert_the_window_holds_the_returned_value(&set, &narrow, NARROW.values, &at);
                } else {
                    assert_eq!(narrow.values[..], state.values[..state.values_len.min(NARROW.values)], "{at}");
                }
                assert_eq!(narrow.frames[..], state.frames[..state.depth.min(NARROW.frames)], "{at}");
                if !stepper.step() {
                    break;
                }
                assert_eq!(state.next, Some(state.at), "{at}: the run went on");
            }
            let state = stepper.state(WINDOW);
            let next = match stepper.status() {
                Some(ClifEnd::Capped(_)) => Some(state.at),
                _ => None,
            };
            assert_eq!(state.next, next, "{name}: {:?}", stepper.status());
        }
    }
}

/// At a `Ran` end `returned` is the value main's `return` names, through its aliases, and `values` holds
/// it with the run's result; before the end, and at a `Fault` end, there is none.
#[test]
fn the_returned_value_is_main_s_return_operand_with_aliases_followed() {
    let runs = [
        (SUM_TO, RxmWord::of(15, WordTag::Value)),
        (FACT_12, RxmWord::of(479_001_600, WordTag::Value)),
        (IS_EVEN, RxmWord::of(1, WordTag::Value)),
        ("[1, 2]", RxmWord::of(2, WordTag::List)),
    ];
    let mut aliased = 0;
    for (src, word) in runs {
        for listing in LISTINGS {
            let name = format!("{} {}", src.lines().last().unwrap(), listing.name());
            let funcs = build(src, listing);
            let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
            while stepper.status().is_none() {
                assert_eq!(stepper.state(WINDOW).returned, None, "{name} step {}", stepper.steps_taken());
                stepper.step();
            }
            assert!(matches!(stepper.status(), Some(ClifEnd::Ran(_))), "{name}: {:?}", stepper.status());
            let state = stepper.state(WINDOW);
            let (operand, alias) = return_operand(&funcs, state.at);
            aliased += usize::from(alias);
            assert_eq!(state.returned, Some(operand), "{name}");
            let row = state.values.iter().find(|v| v.value == operand);
            assert_eq!(row.map(|v| &v.word), Some(&word), "{name}: {:?}", state.values);
        }
    }
    // Without a run that returns an alias this case would pass without `resolve_aliases`: sum_to(5) as built
    // returns `v9`, an alias of `v8`.
    assert!(aliased > 0, "no run returned an alias");
    assert_eq!(ran(SUM_TO, Listing::AsBuilt).returned, Some(8));

    for listing in LISTINGS {
        let funcs = build("head([])", listing);
        let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
        stepper.run(u64::MAX);
        let name = format!("head([]) {}", listing.name());
        assert!(matches!(stepper.status(), Some(ClifEnd::Fault { .. })), "{name}: {:?}", stepper.status());
        assert_eq!(stepper.state(WINDOW).returned, None, "{name}");
    }
}

/// At a `Ran` end the values window holds the returned value however few values it shows, and the cells
/// hold the cell a returned list points at.
#[test]
fn the_values_window_holds_the_returned_value() {
    let mut programs: Vec<(String, Program)> = vec![("[1, 2]".to_string(), program_of("[1, 2]", "[1, 2]"))];
    programs.extend(corpus().into_iter().filter(|(key, _)| !key.starts_with("measure-")));
    let (mut missed, mut lists) = (0, 0);
    for (key, prog) in programs {
        for listing in LISTINGS {
            let funcs = build_listing(&prog, listing).unwrap();
            let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
            stepper.run(u64::MAX);
            let Some(ClifEnd::Ran(outcome)) = stepper.status() else { continue };
            let result = outcome.result;
            let set = stepper.state(EVERY).values;
            for window in [NARROW, WINDOW] {
                let at = format!("{key} {} under {} values", listing.name(), window.values);
                let state = stepper.state(window);
                let missed_here = assert_the_window_holds_the_returned_value(&set, &state, window.values, &at);
                missed += usize::from(missed_here && window.values == NARROW.values);
            }
            // With no newest cells the window's cells are only those its words point at.
            let state = stepper.state(ClifWindow { cells: 0, result: 0, ..NARROW });
            let returned = state.values.iter().find(|v| Some(v.value) == state.returned).unwrap();
            if returned.word.tag == WordTag::List && result != 0 {
                let cells: Vec<u64> = state.cells.iter().map(|c| c.cell as u64).collect();
                assert!(cells.contains(&result), "{key} {}: #{result} not in {cells:?}", listing.name());
                lists += usize::from(!set[..set.len().min(NARROW.values)].contains(returned));
            }
        }
    }
    // Without a returned value past the first two, and a list's past them, this case would pass on a window that
    // never moved the returned row.
    assert!(missed > 0, "every returned value was among the first {}", NARROW.values);
    assert!(lists > 0, "no run returned a list past the first {} values", NARROW.values);
}

/// At a `Ran` end `result` names every cell the returned list reaches, its lists' cells too, and `cells`
/// carries the newest `ClifWindow::result` of them with no values shown: `[9]`'s cell and `cons`'s, the newest,
/// are garbage. At the step before the end, and for a returned `nil` or number, there is none: the number 1 names the
/// heap's one cell.
#[test]
fn a_ran_end_names_the_cells_its_returned_list_reaches() {
    let none = ClifWindow { values: 0, frames: 0, cells: 0, boxes: 0, result: 0 };
    for listing in LISTINGS {
        let src = "tail(cons([9], [[1], [2, 3]]))";
        let funcs = build(src, listing);
        let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
        stepper.run(u64::MAX);
        let mut before = Stepper::new(&funcs, DEFAULT_CAPS);
        before.run(stepper.steps_taken() - 1);
        assert!(before.status().is_none(), "{}: the premise, the step before the end", listing.name());
        assert_eq!(before.state(WINDOW).result, None, "{}", listing.name());
        let state = stepper.state(WINDOW);
        let result = state.result.unwrap();
        assert_eq!((result.len, state.heap_len), (5, 7), "{}", listing.name());
        assert!(!result.shown.contains(&7) && result.shown.len() == 5, "{}: {:?}", listing.name(), result.shown);
        let carried = stepper.state(ClifWindow { result: 2, ..none });
        let cells: Vec<usize> = carried.cells.iter().map(|c| c.cell).collect();
        assert_eq!(
            (&cells, &carried.result.unwrap().shown),
            (&result.shown[..2].to_vec(), &result.shown[..2].to_vec())
        );

        for src in ["tail(cons(1, nil))", "head(cons(1, nil))"] {
            let ended = ran(src, listing);
            assert_eq!((ended.heap_len, ended.result), (1, None), "{src} {}", listing.name());
        }
    }
}

/// Every value and heap word `prog`'s run shows at any step, and the returned word where it ends `Ran`.
fn words_shown(prog: &Program, listing: Listing) -> (Vec<RxmWord>, Option<RxmWord>) {
    let funcs = build_listing(prog, listing).unwrap();
    let mut stepper = Stepper::with_origin(&funcs, DEFAULT_CAPS, Origin::of(prog, &funcs));
    let mut words = Vec::new();
    loop {
        let state = stepper.state(EVERY);
        words.extend(state.values.iter().map(|v| v.word.clone()));
        words.extend(state.cells.iter().flat_map(|c| [c.head.clone(), c.tail.clone()]));
        words.extend(state.boxes.iter().map(|b| b.content.clone()));
        if !stepper.step() {
            let returned = state.values.into_iter().find(|v| Some(v.value) == state.returned);
            return (words, returned.map(|v| v.word));
        }
    }
}

/// Programs whose numbers are all `Int`s, among them each signed operation with constants the optimizer rewrites.
fn int_programs() -> Vec<(String, Program)> {
    let mut programs: Vec<(String, Program)> = [
        "-3",
        "[-1, 2]",
        "head([-7])",
        "let mut n = -5; let get = |x| n; get(0)",
        include_str!("../../../web/src/examples/signed.rxt"),
    ]
    .map(|src| (src.to_string(), program_of(src, src)))
    .into();
    for op in ["iadd", "isub", "imul", "idiv", "imod"] {
        for c in [1, -1, 2, -2, 3, -3, 4, -4, 7, 8, -8, 10, i64::MIN, i64::MAX] {
            for x in [-7, 7, -1000, 1000] {
                for (a, b) in [("a0", "r0"), ("r0", "a0")] {
                    let src = format!(
                        "\tjmp\tmain\nf:\n\tili\tr0, #{c}\n\t{op}\trr, {a}, {b}\n\tret\nmain:\n\tili\ta0, #{x}\n\tcall\tf\n\thalt\n"
                    );
                    programs.push((format!("{op} {a}, {b} of {x} with {c}"), program_of("rxm-int", &src)));
                }
                let src = format!("\tili\tr0, #{x}\n\tili\tr1, #{c}\n\t{op}\trr, r0, r1\n\thalt\n");
                programs.push((format!("{op} of the constants {x} and {c}"), program_of("rxm-int", &src)));
            }
        }
    }
    // The optimizer compares the dividend's sum instead of the quotient, whose shift it then drops.
    let src = "\tjmp\tmain\nf:\n\tili\tr0, #8\n\tidiv\tr1, a0, r0\n\tili\tr2, #0\n\ticmpge\trr, r1, r2\n\tret\nmain:\n\tili\ta0, #-80\n\tcall\tf\n\thalt\n";
    programs.push(("a quotient compared with 0".to_string(), program_of("rxm-int", src)));
    programs
}

/// Where every number is an `Int`, no step of either listing shows one as an unsigned number past `i64::MAX`,
/// and the returned word reads as the rxm view's `rr` does.
#[test]
fn an_int_reads_signed_at_every_step() {
    let mut negative = 0;
    for (key, prog) in int_programs() {
        let mut cursor = RxmCursor::new(&prog, DEFAULT_CAPS);
        while cursor.next().is_some() {}
        let halted = matches!(cursor.status(), Some(RxmStatus::Halted));
        let rr = RxmWord::of(cursor.rr(), cursor.rr_tag());
        for listing in LISTINGS {
            let (words, returned) = words_shown(&prog, listing);
            let unsigned = words.iter().find(|w| w.word.parse::<u64>().is_ok_and(|n| i64::try_from(n).is_err()));
            assert_eq!(unsigned, None, "{key} {}", listing.name());
            assert_eq!(returned.map(|w| w.word), halted.then(|| rr.word.clone()), "{key} {}", listing.name());
            negative += usize::from(rr.word.starts_with('-'));
        }
    }
    assert!(negative > 0, "no run returned a negative number");
}

/// A `Nat` past `i64::MAX` keeps its unsigned number, also where `n2i` reads it into its own register and faults.
#[test]
fn a_nat_never_reads_signed() {
    let programs = [
        ("let a: Nat = 18446744073709551615; a", false),
        ("let a: Nat = 18446744073709551615; a - 1", false),
        ("fn f(a: Nat) -> Nat { a * 3 } f(9223372036854775808)", false),
        ("fn f(a: Nat, b: Nat) -> Nat { a + b } f(9223372036854775808, 5)", false),
        // The word past `i64::MAX` here is the `u64::MAX` a sum saturates at.
        ("fn f(a: Nat, b: Nat) -> Nat { a + b } f(1, 2)", false),
        ("let xs: List<Nat> = [18446744073709551615]; xs", false),
        (
            "fn same(a: Nat, b: Nat, c: Nat, d: Nat) -> Bool { (a - b) == (c - d) } same(18446744073709551615, 2, 3, 4)",
            false,
        ),
        ("fn flip(m: Nat) -> Nat { 18446744073709551615 - m } flip(5)", false),
        (
            "\tjmp\tmain\nf:\n\tn2i\ta0, a0\n\tmov\trr, a0\n\tret\nmain:\n\tli\ta0, #18446744073709551615\n\tcall\tf\n\thalt\n",
            true,
        ),
    ];
    for (src, rxm) in programs {
        let prog = program_of(if rxm { "rxm-nat" } else { src }, src);
        for listing in LISTINGS {
            let (words, _) = words_shown(&prog, listing);
            assert_eq!(words.iter().find(|w| w.word.starts_with('-')), None, "{src} {}", listing.name());
            let past = words.iter().any(|w| w.word.parse::<u64>().is_ok_and(|n| i64::try_from(n).is_err()));
            assert!(past, "{src} {}: no word past i64::MAX was shown", listing.name());
        }
    }
}

/// Programs whose `Int`s and `Nat`s the optimizer brings together: a `-1` beside the `u64::MAX` a sum saturates
/// at, in either order; a quotient that a rewritten `sub` reads; and a `sub` copied into both arms, of a quotient
/// and as a dividend.
const MIXED: [&str; 6] = [
    "\tjmp\tmain\nf:\n\tadd\tr0, a0, a1\n\tili\trr, #-1\n\tret\nmain:\n\tli\ta0, #1\n\tli\ta1, #2\n\tcall\tf\n\thalt\n",
    "\tjmp\tmain\nf:\n\tadd\tr0, a0, a1\n\tili\tr1, #-1\n\tcons\trr, r1, r0\n\tret\nmain:\n\tli\ta0, #1\n\tli\ta1, #2\n\tcall\tf\n\thalt\n",
    "\tjmp\tmain\nf:\n\tili\tr1, #-1\n\tadd\tr0, a0, a1\n\tcons\trr, r1, r0\n\tret\nmain:\n\tli\ta0, #1\n\tli\ta1, #2\n\tcall\tf\n\thalt\n",
    "\tjmp\tmain\nf:\n\tili\tr0, #8\n\tidiv\tr1, a0, r0\n\ti2n\tr2, r1\n\tli\tr3, #18446744073709551615\n\tsub\trr, r3, r2\n\tret\nmain:\n\tili\ta0, #80\n\tcall\tf\n\thalt\n",
    "\tjmp\tmain\nf:\n\tili\tr0, #8\n\tidiv\tr1, a0, r0\n\ti2n\tr2, r1\n\tsub\tr3, a1, r2\n\tjz\ta2, other\n\tcons\trr, r3, r3\n\tret\nother:\n\tbox\trr, r3\n\tret\nmain:\n\tili\ta0, #80\n\tli\ta1, #18446744073709551615\n\tli\ta2, #1\n\tcall\tf\n\thalt\n",
    "\tjmp\tmain\nf:\n\tsub\tr3, a0, a1\n\tjz\ta2, other\n\tbox\tr5, r3\n\tjz\ta3, skip\n\tn2i\tr4, r3\n\tili\tr0, #8\n\tidiv\trr, r4, r0\n\tret\nskip:\n\tmov\trr, r3\n\tret\nother:\n\tbox\trr, r3\n\tret\nmain:\n\tli\ta0, #18446744073709551615\n\tli\ta1, #1\n\tli\ta2, #1\n\tli\ta3, #0\n\tcall\tf\n\thalt\n",
];

/// At a `Ran` end the returned word and every word of the heap read as the rxm view reads them.
#[test]
fn a_ran_end_reads_as_the_rxm_view_does() {
    let mut programs = int_programs();
    programs.extend(MIXED.map(|src| (src.to_string(), program_of("rxm-mixed", src))));
    programs.extend(corpus().into_iter().filter(|(key, _)| !key.starts_with("measure-")));
    let mut negative = 0;
    for (key, prog) in programs {
        let mut cursor = RxmCursor::new(&prog, DEFAULT_CAPS);
        while cursor.next().is_some() {}
        if !matches!(cursor.status(), Some(RxmStatus::Halted)) {
            continue;
        }
        let read = |word: u64, tag: WordTag| RxmWord::of(word, tag).word;
        let cells = cursor.heap().iter().zip(cursor.heap_tags());
        let want: Vec<String> = [read(cursor.rr(), cursor.rr_tag())]
            .into_iter()
            .chain(cells.flat_map(|(&(h, t), &(ht, tt))| [read(h, ht), read(t, tt)]))
            .chain(cursor.boxes().iter().zip(cursor.box_tags()).map(|(&word, &tag)| read(word, tag)))
            .collect();
        negative += want.iter().filter(|word| word.starts_with('-')).count();
        for listing in LISTINGS {
            let funcs = build_listing(&prog, listing).unwrap();
            let mut stepper = Stepper::with_origin(&funcs, DEFAULT_CAPS, Origin::of(&prog, &funcs));
            stepper.run(u64::MAX);
            let every = ClifWindow { values: usize::MAX, frames: 0, cells: usize::MAX, boxes: usize::MAX, result: 0 };
            let mut state = stepper.state(every);
            state.cells.sort_by_key(|c| c.cell);
            state.boxes.sort_by_key(|b| b.handle);
            let returned = state.values.iter().find(|v| Some(v.value) == state.returned).unwrap();
            let got: Vec<String> = [returned.word.word.clone()]
                .into_iter()
                .chain(state.cells.iter().flat_map(|c| [c.head.word.clone(), c.tail.word.clone()]))
                .chain(state.boxes.iter().map(|b| b.content.word.clone()))
                .collect();
            assert_eq!(got, want, "{key} {}", listing.name());
        }
    }
    assert!(negative > 0, "no run left a negative number");
}

/// Functions that end in a cell of an `Int` and a `Nat` with the same bits, and whether the `Int` is one constant
/// with a `Nat` in the optimized listing: two literals, in either order; a difference the optimizer works out, with
/// its first operand read again and not; a `Nat` read twice; an `Int` sum, which stays one; and a `Nat` with 0 taken
/// from it and added to it.
const SAME_BITS: [(&str, i64, bool); 8] = [
    ("\tili\tr0, #-1\n\tli\tr1, #18446744073709551615\n", -1, true),
    ("\tli\tr1, #18446744073709551615\n\tili\tr0, #-1\n", -1, true),
    ("\tili\tr0, #-2\n\tli\tr2, #18446744073709551615\n\tli\tr3, #1\n\tsub\tr1, r2, r3\n", -2, true),
    ("\tili\tr0, #-2\n\tli\tr2, #18446744073709551615\n\tli\tr3, #1\n\tsub\tr1, r2, r3\n\tbox\tr4, r2\n", -2, true),
    ("\tili\tr0, #-1\n\tli\tr1, #18446744073709551615\n\tbox\tr4, r1\n\tbox\tr5, r1\n", -1, true),
    ("\tili\tr2, #-3\n\tili\tr3, #2\n\tiadd\tr0, r2, r3\n\tli\tr1, #18446744073709551615\n", -1, false),
    ("\tili\tr0, #-6\n\tli\tr2, #18446744073709551610\n\tli\tr3, #0\n\tsub\tr1, r2, r3\n", -6, true),
    ("\tili\tr0, #-6\n\tli\tr2, #18446744073709551610\n\tli\tr3, #0\n\tadd\tr1, r2, r3\n", -6, true),
];

/// A `Nat` reads as itself beside an `Int` with its bits. The `Int` does too, but for one the optimized listing
/// holds as one constant with the `Nat`, which reads unsigned.
#[test]
fn a_nat_reads_as_itself_beside_an_int_with_its_bits() {
    for (body, int, one) in SAME_BITS {
        let nat = int.cast_unsigned().to_string();
        let src = format!("\tjmp\tmain\nf:\n{body}\tcons\trr, r0, r1\n\tret\nmain:\n\tcall\tf\n\thalt\n");
        let prog = program_of("rxm-same-bits", &src);
        for listing in LISTINGS {
            let funcs = build_listing(&prog, listing).unwrap();
            let mut stepper = Stepper::with_origin(&funcs, DEFAULT_CAPS, Origin::of(&prog, &funcs));
            stepper.run(u64::MAX);
            let state = stepper.state(EVERY);
            let [cell] = &state.cells[..] else { panic!("{body} {}: {:?}", listing.name(), state.cells) };
            assert_eq!(cell.tail.word, nat, "the Nat of {body} {}", listing.name());
            let int = if one && listing == Listing::Optimized { nat.clone() } else { int.to_string() };
            assert_eq!(cell.head.word, int, "the Int of {body} {}", listing.name());
        }
    }
}

/// A `Nat` past `i64::MAX` leaves an `Int` with other bits signed in its own function, also where the optimizer drops
/// it, unread, or works the `Int` out. A difference of small `Nat`s does too.
#[test]
fn an_int_reads_signed_beside_a_nat_with_other_bits() {
    let max = "18446744073709551615";
    for (src, want) in [
        ("let a: Nat = 18446744073709551615; -5", vec!["-5"]),
        ("let a: Nat = 18446744073709551615; (a, -5)", vec![max, "-5"]),
        ("let a: Nat = 18446744073709551615; (a, -7 / 2)", vec![max, "-3"]),
        ("let a: Nat = 5; (a - 3, -5, -7 / 2)", vec!["-5", "-3"]),
        // The large `Nat` is unread, and the difference is none of its.
        (
            "\tjmp\tmain\nf:\n\tli\tr0, #18446744073709551615\n\tsub\tr1, a0, a1\n\tili\tr2, #-5\n\tcons\trr, r2, r1\n\tret\nmain:\n\tli\ta0, #9\n\tli\ta1, #2\n\tcall\tf\n\thalt\n",
            vec!["-5"],
        ),
    ] {
        let prog = program_of(if src.starts_with('\t') { "rxm-other-bits" } else { src }, src);
        for listing in LISTINGS {
            let (words, _) = words_shown(&prog, listing);
            for want in &want {
                assert!(words.iter().any(|w| w.word == *want), "{src} {}: no {want}", listing.name());
            }
            let past = |w: &&RxmWord| w.word != max && w.word.parse::<u64>().is_ok_and(|n| i64::try_from(n).is_err());
            assert_eq!(words.iter().find(past), None, "{src} {}", listing.name());
        }
    }
}

/// Comparing two `Nat` differences that stay in the listing brings an offset between them, which reads as no
/// negative `Int` where one of them starts past `i64::MAX`.
#[test]
fn a_comparison_of_large_nat_differences_shows_no_negative_number() {
    let src = "\tjmp\tmain\nf:\n\tli\tr0, #18446744073709551610\n\tsub\tr1, r0, a0\n\tbox\tr2, r1\n\tli\tr3, #3\n\tsub\tr3, r3, a1\n\tbox\tr5, r3\n\tcmpeq\trr, r3, r1\n\tret\nmain:\n\tli\ta0, #5\n\tli\ta1, #2\n\tcall\tf\n\thalt\n";
    let prog = program_of("rxm-compared", src);
    for listing in LISTINGS {
        let (words, _) = words_shown(&prog, listing);
        assert_eq!(words.iter().find(|w| w.word.starts_with('-')), None, "{}", listing.name());
    }
}

/// The constants of a function that writes no `Nat` past `i64::MAX` read signed whatever another function writes,
/// the copies the optimizer makes in later blocks among them.
#[test]
fn an_int_reads_signed_beside_a_function_that_writes_a_large_nat() {
    let src = "\tjmp\tmain\nf:\n\tli\trr, #18446744073709551615\n\tret\nmain:\n\tili\tr1, #-1\n\tbox\tr4, r1\n\tbox\tr5, r1\n\tcall\tf\n\thalt\n";
    let prog = program_of("rxm-two-functions", src);
    for listing in LISTINGS {
        let funcs = build_listing(&prog, listing).unwrap();
        let mut stepper = Stepper::with_origin(&funcs, DEFAULT_CAPS, Origin::of(&prog, &funcs));
        stepper.run(u64::MAX);
        let state = stepper.state(EVERY);
        let boxes: Vec<&str> = state.boxes.iter().map(|b| b.content.word.as_str()).collect();
        assert_eq!(boxes, ["-1", "-1"], "{}", listing.name());
        let returned = state.values.iter().find(|v| Some(v.value) == state.returned);
        assert_eq!(returned.map(|v| v.word.word.as_str()), Some("18446744073709551615"), "{}", listing.name());
    }
}
