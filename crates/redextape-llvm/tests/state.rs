// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here, as in `redextape-clif`'s tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
//! What a view reads from an LLVM run: the line it stands at, the running frame's temporaries and slots with
//! their tags, the call stack top first, the heap they reach, and where each function's setup is.

// Each test target uses its own part of the shared helpers.
#[allow(dead_code)]
mod common;

use std::collections::HashMap;

use common::{TIGHT, corpus, corpus_program, inst_at, module_of, program_of, stepper};
use redextape_core::tm::{Caps, DEFAULT_CAPS, Instr, Program, Reg};
use redextape_core::trace::WordTag;
use redextape_core::viewmodel::{RxmBox, RxmCell, RxmWord};
use redextape_llvm::{
    LlvmEnd, LlvmSetup, LlvmState, LlvmTemp, LlvmWindow, Stepper, llvm_listing, llvm_program, temporaries_room,
};
use redextape_native::{LlBlockKind, LlInst, LlModule, LlOperand, LlPart, RtFn};

const WINDOW: LlvmWindow = LlvmWindow { slots: 64, frames: 8, cells: 16, boxes: 16, result: 64 };
// Cuts the corpus's runs reach, so that cutting is tested.
const NARROW: LlvmWindow = LlvmWindow { slots: 2, frames: 2, cells: 1, boxes: 0, result: 0 };

fn value(word: u64) -> RxmWord {
    RxmWord::of(word, WordTag::Value)
}

/// Each temporary's name and word, in the order `state` lists them.
fn temps(state: &LlvmState) -> Vec<(&str, &str)> {
    state.temps.iter().map(|temp| (temp.name.as_str(), temp.word.word.as_str())).collect()
}

/// What `state` shows `name`, a slot or a temporary, holding: `None` for a slot nothing has stored.
fn word_of(state: &LlvmState, name: &str) -> Option<RxmWord> {
    let temp = state.temps.iter().find(|temp| temp.name == name).map(|temp| Some(temp.word.clone()));
    temp.or_else(|| state.slots.iter().find(|slot| slot.name == name).map(|slot| slot.word.clone()))
        .unwrap_or_else(|| panic!("no {name} at step {}", state.step))
}

/// The name `operand` prints, in the function line `at` of `module` stands in.
fn name_of(module: &LlModule, at: u32, operand: LlOperand) -> String {
    match operand {
        LlOperand::Value(id) => format!("%{}", function_at(module, at).body.values[id as usize]),
        LlOperand::Param(n) => format!("%{n}"),
        LlOperand::Const(n) => n.to_string(),
    }
}

/// The function whose lines hold line `at`.
fn function_at(module: &LlModule, at: u32) -> &redextape_native::LlFunction {
    module.functions.iter().rev().find(|function| function.first_line <= at as usize).unwrap()
}

/// Every state of `prog`'s run under `caps`, its end's last, each with the one before it.
fn each_step(prog: &Program, caps: Caps, mut see: impl FnMut(Option<&LlvmState>, &LlvmState, &Stepper)) {
    let mut stepper = stepper(prog, caps);
    let mut before = None;
    loop {
        let state = stepper.state(WINDOW);
        see(before.as_ref(), &state, &stepper);
        before = Some(state);
        if !stepper.step() {
            return;
        }
    }
}

/// `src`, a λ program, run to its end: the state there.
fn ended(src: &str, window: LlvmWindow) -> (LlvmEnd, LlvmState) {
    let mut stepper = stepper(&program_of(src, src), DEFAULT_CAPS);
    stepper.run(u64::MAX);
    (stepper.status().unwrap().clone(), stepper.state(window))
}

/// The corpus's site examples.
fn examples() -> impl Iterator<Item = (String, Program)> {
    corpus().into_iter().filter(|(key, _)| key.starts_with("example-"))
}

#[test]
fn sum_to_reads_as_its_run() {
    let prog = corpus_program("example-sum-to");
    let module = module_of(&prog);
    let mut stepper = stepper(&prog, DEFAULT_CAPS);
    assert_eq!(stepper.run(89), 89);
    let state = stepper.state(WINDOW);
    let text = |line: u32| module.lines[line as usize].text.as_str();
    assert_eq!((state.step, text(state.at)), (89, "  store i64 %ssub, ptr %r0, align 8"));
    assert_eq!(function_at(&module, state.at).label, "sum_to.0");
    assert_eq!((state.next, state.pc, state.in_setup), (Some(state.at), Some(13), false));
    assert_eq!(temps(&state), [("%r11.v", "5"), ("%r12.v", "1"), ("%ssub", "4")]);
    assert_eq!(state.wrote.as_deref(), Some("%ssub"));
    assert_eq!((state.depth, state.frames.len(), state.frames[0]), (2, 2, state.at));
    assert!(text(state.frames[1]).contains("call i64 @sum_to.0("), "main waits at {}", text(state.frames[1]));
    let slots: Vec<(&str, &str)> =
        state.slots.iter().map(|slot| (slot.name.as_str(), slot.word.as_ref().unwrap().word.as_str())).collect();
    let want = [
        ("%a0", "5"),
        ("%r0", "5"),
        ("%r1", "5"),
        ("%r2", "0"),
        ("%r3", "1"),
        ("%r4", "5"),
        ("%r5", "0"),
        ("%r6", "0"),
        ("%r7", "0"),
        ("%r8", "0"),
        ("%r9", "5"),
        ("%r10", "0"),
        ("%r11", "5"),
        ("%r12", "1"),
        ("%rr", "0"),
    ];
    assert_eq!(slots, want);
    assert_eq!(state.slots_len, 15);
    let unwritten: Vec<&str> = state.slots.iter().filter(|slot| !slot.written).map(|slot| slot.name.as_str()).collect();
    assert_eq!(unwritten, ["%r2", "%r6", "%r10", "%rr"]);
    assert_eq!(state.returned, None);
}

#[test]
fn the_setup_shows_its_parameters_and_the_slots_made_so_far() {
    let prog = corpus_program("example-sum-to");
    let module = module_of(&prog);
    let mut stepper = stepper(&prog, DEFAULT_CAPS);
    let mut after = |steps: u64| {
        stepper.run(steps - stepper.steps_taken());
        let state = stepper.state(WINDOW);
        let text = module.lines[state.at as usize].text.clone();
        (state, text)
    };

    let (entered, text) = after(18);
    assert_eq!((text.as_str(), entered.in_setup), ("  %a0 = alloca i64, align 8", false));
    assert_eq!(function_at(&module, entered.at).label, "sum_to.0");
    assert_eq!((entered.slots.len(), entered.slots_len, entered.pc), (0, 0, None));
    assert_eq!((temps(&entered), &entered.wrote), (vec![("%1", "5")], &None));

    let (made, text) = after(19);
    assert_eq!((text.as_str(), made.in_setup), ("  store i64 %1, ptr %a0, align 8", true));
    let [a0] = &made.slots[..] else { panic!("{:?}", made.slots) };
    assert_eq!((a0.name.as_str(), &a0.word, a0.written, made.wrote), ("%a0", &None, false, None));

    let (stored, _) = after(20);
    let [a0] = &stored.slots[..] else { panic!("{:?}", stored.slots) };
    assert_eq!((&a0.word, a0.written), (&Some(value(5)), true));
    assert_eq!((stored.wrote.as_deref(), temps(&stored)), (Some("%a0"), vec![("%1", "5")]));

    let (body, _) = after(49);
    assert_eq!(module.lines[body.at as usize - 1].text.split(':').next(), Some("i1"));
    assert_eq!((body.slots.len(), body.in_setup, body.pc), (15, false, Some(1)));
    assert!(body.temps.is_empty(), "{:?}", body.temps);
    assert_eq!(body.wrote, None);
    let written: Vec<&str> = body.slots.iter().filter(|slot| slot.written).map(|slot| slot.name.as_str()).collect();
    assert_eq!(written, ["%a0"], "the setup's zeroes are no writes");
}

/// A temporary is on show only while the run stands in the rxm instruction that set it, so a loop's second pass
/// shows its own values. The `exit` block a fault goes to belongs to no instruction, so it shows none.
#[test]
fn temporaries_are_the_current_instructions() {
    let (l0, l1) = (Reg::Loc(0), Reg::Loc(1));
    let add = Instr::Bin(redextape_core::core::BinOp::IAdd, Reg::Rr, l0, l1);
    let code = vec![Instr::LiInt(l0, i64::MAX), Instr::LiInt(l1, 1), add, Instr::Halt];
    let trap = ("signed trap".to_string(), Program { code, labels: vec![] });
    let faults = ["fault-00", "fault-01"].map(|key| (key.to_string(), corpus_program(key)));
    let mut exits = std::collections::BTreeSet::new();
    for (key, prog) in examples().chain(faults).chain([trap]) {
        let module = module_of(&prog);
        let room = llvm_program(&module).temps_room;
        // Each function's temporaries, by its `define` line, with the pc of the instruction that sets each.
        let mut set_at: HashMap<usize, HashMap<String, Option<u32>>> = HashMap::new();
        for function in &module.functions {
            for line in &module.lines[function.first_line..] {
                if line.text == "}" {
                    break;
                }
                let Some((name, _)) = line.text.trim_start().split_once(" = ") else { continue };
                let pc = line.pc.map(|pc| u32::try_from(pc).unwrap());
                set_at.entry(function.first_line).or_default().insert(name.to_string(), pc);
            }
        }
        each_step(&prog, DEFAULT_CAPS, |_, state, _| {
            assert!(state.temps.len() <= room, "{key} step {}: {} past {room}", state.step, state.temps.len());
            let function = function_at(&module, state.at);
            let exit = function.body.blocks.iter().find(|block| block.kind == LlBlockKind::Exit);
            if exit.is_some_and(|exit| {
                (exit.first_line..=exit.first_line + exit.insts.len()).contains(&(state.at as usize))
            }) {
                assert_eq!(state.temps, [], "{key} step {}: in the exit block", state.step);
                exits.insert(key.clone());
            }
            let in_function = &set_at[&function.first_line];
            for temp in &state.temps {
                if state.pc.is_none() {
                    let param = temp.name.strip_prefix('%').and_then(|n| n.parse::<u32>().ok());
                    assert!(param.is_some_and(|n| n > 0), "{key} step {}: {temp:?} outside an instruction", state.step);
                } else {
                    assert_eq!(in_function[&temp.name], state.pc, "{key} step {}: {temp:?}", state.step);
                }
            }
        });
    }
    assert_eq!(
        exits.into_iter().collect::<Vec<_>>(),
        ["fault-00", "fault-01", "signed trap"],
        "the runs that reach an exit block"
    );
    let mut passes = Vec::new();
    each_step(&corpus_program("example-sum-to"), DEFAULT_CAPS, |_, state, _| {
        if state.wrote.as_deref() == Some("%ssub") {
            passes.push(word_of(state, "%ssub").unwrap().word);
        }
    });
    assert_eq!(passes, ["4", "3", "2", "1", "0"], "%ssub at each pass of the loop");
}

/// Over every step of `example-map-fold`, what a load, an argument, the setup and a return carry over is the word
/// with its tag, and each carries a list at least once.
#[test]
fn tags_cross_slots_calls_and_returns() {
    let prog = corpus_program("example-map-fold");
    let module = module_of(&prog);
    let (mut loaded, mut stored, mut passed, mut set_up, mut returned) = (0, 0, 0, 0, 0);
    each_step(&prog, DEFAULT_CAPS, |before, state, _| {
        let Some(before) = before else { return };
        let list = |word: &Option<RxmWord>| usize::from(word.as_ref().unwrap().tag == WordTag::List);
        let name = |operand| name_of(&module, before.at, operand);
        let at = state.step;
        match inst_at(&module, before.at) {
            LlInst::Load { dst, slot } => {
                let (dst, slot) = (name(LlOperand::Value(*dst)), name(LlOperand::Value(*slot)));
                let word = word_of(before, &slot);
                assert_eq!(word_of(state, &dst), word, "{dst} from {slot} at step {at}");
                loaded += list(&word);
            }
            LlInst::Store { value: stored_value @ (LlOperand::Value(_) | LlOperand::Param(_)), slot } => {
                let (from, slot) = (name(*stored_value), name(LlOperand::Value(*slot)));
                let word = word_of(before, &from);
                assert_eq!(word_of(state, &slot), word, "{slot} from {from} at step {at}");
                match stored_value {
                    LlOperand::Param(_) if slot == "%a0" => set_up += list(&word),
                    _ => stored += list(&word),
                }
            }
            LlInst::CallSub { args, .. } => {
                let words: Vec<LlvmTemp> = (1..)
                    .zip(args)
                    .map(|(n, arg)| LlvmTemp { name: format!("%{n}"), word: word_of(before, &name(*arg)).unwrap() })
                    .collect();
                assert_eq!(state.temps, words, "the parameters at step {at}");
                passed += list(&Some(words[0].word.clone()));
            }
            LlInst::Ret { value } if state.depth < before.depth => {
                let word = word_of(before, &name(*value));
                assert_eq!(word_of(state, state.wrote.as_ref().unwrap()), word, "the returned word at step {at}");
                returned += list(&word);
            }
            _ => {}
        }
    });
    let counts = [loaded, stored, passed, set_up, returned];
    assert!(counts.iter().all(|&n| n > 0), "lists loaded, stored, passed, set up and returned: {counts:?}");

    let prog = corpus_program("lambda-limitation-02");
    let module = module_of(&prog);
    let mut boxes = 0;
    each_step(&prog, DEFAULT_CAPS, |before, state, _| {
        let Some(before) = before else { return };
        if matches!(inst_at(&module, before.at), LlInst::CallRt { f: RtFn::Box, .. }) {
            assert_eq!(state.wrote.as_deref(), Some("%box"));
            assert_eq!(word_of(state, "%box"), Some(RxmWord::of(1, WordTag::Box)));
            let mut stored = stepper(&prog, DEFAULT_CAPS);
            stored.run(state.step + 1);
            let stored = stored.state(WINDOW);
            let slot = stored.wrote.clone().unwrap();
            assert!(stored.slots.iter().any(|s| s.name == slot), "{slot} is a slot");
            assert_eq!(word_of(&stored, &slot), Some(RxmWord::of(1, WordTag::Box)), "{slot}");
            boxes += 1;
        }
    });
    assert_eq!(boxes, 1, "the program makes one box");
}

#[test]
fn bits_and_pairs_read_as_llvm_writes_them() {
    let mut last_mulo = None;
    let (mut bits, mut read) = (0, Vec::new());
    let prog = corpus_program("example-fact");
    let module = module_of(&prog);
    each_step(&prog, DEFAULT_CAPS, |before, state, _| {
        if state.wrote.as_deref() == Some("%mulo") {
            last_mulo = word_of(state, "%mulo");
        }
        let Some(before) = before else { return };
        if let LlInst::Icmp { .. } | LlInst::Extract { part: LlPart::Flag, .. } = inst_at(&module, before.at) {
            let word = word_of(state, state.wrote.as_ref().unwrap()).unwrap();
            assert!(["true", "false"].contains(&word.word.as_str()) && word.tag == WordTag::Value, "{word:?}");
            bits += 1;
            read.push(word.word);
        }
    });
    assert_eq!(last_mulo, Some(RxmWord { word: "{ 24, false }".to_string(), tag: WordTag::Value }));
    assert!(bits > 0 && ["true", "false"].iter().all(|bit| read.iter().any(|r| r == bit)), "{read:?}");

    let (l0, l1) = (Reg::Loc(0), Reg::Loc(1));
    let add = Instr::Bin(redextape_core::core::BinOp::IAdd, Reg::Rr, l0, l1);
    let code = vec![Instr::LiInt(l0, i64::MAX), Instr::LiInt(l1, 1), add, Instr::Halt];
    let mut pair = None;
    let mut end = None;
    each_step(&Program { code, labels: vec![] }, DEFAULT_CAPS, |_, state, stepper| {
        if state.wrote.as_deref() == Some("%addo") {
            assert_eq!(stepper.runtime().fault, None, "the pair is read before the trap");
            pair = word_of(state, "%addo");
        }
        end = stepper.status().cloned();
    });
    assert_eq!(pair.unwrap().word, "{ 9223372036854775808, true }");
    assert_eq!(end, Some(LlvmEnd::Fault { pc: Some(2), why: "integer overflow".to_string() }));
}

/// At a `Ran` end `returned` names the temporary main's `ret` reads, which `temps` holds with the run's result, and
/// `result` every cell a returned list reaches: `[9]`'s cell and `cons`'s, the newest, are garbage. Before the end
/// nothing is returned; a returned `nil` or number has no cells.
#[test]
fn a_ran_end_names_the_returned_value_and_its_cells() {
    let src = "tail(cons([9], [[1], [2, 3]]))";
    let prog = program_of(src, src);
    let module = module_of(&prog);
    let mut last = None;
    each_step(&prog, DEFAULT_CAPS, |_, state, stepper| {
        if stepper.status().is_none() {
            assert_eq!((&state.returned, &state.result), (&None, &None), "step {}", state.step);
        }
        last = Some((state.clone(), stepper.status().cloned()));
    });
    let (state, end) = last.unwrap();
    let Some(LlvmEnd::Ran(outcome)) = end else { panic!("{end:?}") };
    let LlInst::Ret { value: operand } = inst_at(&module, state.at) else { panic!("the run ended at no ret") };
    assert_eq!(state.returned, Some(name_of(&module, state.at, *operand)));
    assert_eq!(word_of(&state, "%rr.v"), Some(RxmWord::of(outcome.result, WordTag::List)));
    assert_eq!(state.next, None);
    let result = state.result.unwrap();
    assert_eq!((result.len, state.heap_len), (5, 7));
    assert!(!result.shown.contains(&7) && result.shown.len() == 5, "{:?}", result.shown);
    // With no other cells to show, those the returned word points at and the newest the window takes of the result's.
    for newest in [2, 4] {
        let (_, carried) = ended(src, LlvmWindow { slots: 0, frames: 0, cells: 0, boxes: 0, result: newest });
        let cells: Vec<usize> = carried.cells.iter().map(|cell| cell.cell).collect();
        assert_eq!(
            (&cells[..], &carried.result.unwrap().shown[..]),
            (&result.shown[..newest], &result.shown[..newest])
        );
    }

    for src in ["tail(cons(1, nil))", "head(cons(1, nil))"] {
        let (_, state) = ended(src, WINDOW);
        assert_eq!((state.heap_len, state.result, state.returned.as_deref()), (1, None, Some("%rr.v")), "{src}");
    }
}

/// A faulted run returned nothing. Main's own fault leaves by the `exit` block, whose `ret` names no temporary, but a
/// callee's is latched while main goes on to its own `ret`, which does.
#[test]
fn a_fault_returns_nothing_whichever_ret_main_ends_at() {
    for (src, names_a_temporary) in [("head([])", false), ("fn f(x) { head(nil) } f(0)", true)] {
        let (end, state) = ended(src, WINDOW);
        assert!(matches!(end, LlvmEnd::Fault { .. }), "{src}: {end:?}");
        let module = module_of(&program_of(src, src));
        let LlInst::Ret { value } = inst_at(&module, state.at) else { panic!("{src}: the run ended at no ret") };
        assert_eq!(matches!(value, LlOperand::Value(_)), names_a_temporary, "{src}: precondition: {value:?}");
        assert_eq!((state.returned, state.result, state.next), (None, None, None), "{src}");
    }
}

/// Each list is cut to its window from the wide window's, beside the length it was cut from.
#[test]
fn a_window_cuts_each_list_and_keeps_its_length() {
    let mut cut = [false; 4];
    for (key, prog) in corpus().into_iter().filter(|(key, _)| !key.starts_with("measure-")) {
        each_step(&prog, TIGHT, |_, state, stepper| {
            let at = format!("{key} step {}", state.step);
            let narrow = stepper.state(NARROW);
            assert_eq!(
                (narrow.slots_len, narrow.depth, narrow.heap_len, narrow.box_len),
                (state.slots_len, state.depth, state.heap_len, state.box_len),
                "{at}"
            );
            assert_eq!((state.slots.len(), state.frames.len()), (state.slots_len.min(64), state.depth.min(8)), "{at}");
            assert_eq!(narrow.slots[..], state.slots[..state.slots_len.min(NARROW.slots)], "{at}");
            assert_eq!(narrow.frames[..], state.frames[..state.depth.min(NARROW.frames)], "{at}");
            assert_eq!(narrow.temps, state.temps, "{at}: every temporary is shown");
            // The newest cell, and what the rows shown point at.
            let newest: Vec<&RxmCell> = state.cells.iter().take(NARROW.cells).collect();
            assert!(newest.iter().all(|cell| narrow.cells.contains(cell)), "{at}");
            let words = narrow.slots.iter().filter_map(|slot| slot.word.as_ref());
            let words: Vec<&RxmWord> = words.chain(narrow.temps.iter().map(|temp| &temp.word)).collect();
            let named = |tag: WordTag, n: usize| words.iter().any(|w| w.tag == tag && w.word == n.to_string());
            for cell in narrow.cells.iter().filter(|cell| cell.cell != state.heap_len) {
                assert!(named(WordTag::List, cell.cell), "{at}: cell {}", cell.cell);
            }
            assert!(narrow.boxes.iter().all(|b| named(WordTag::Box, b.handle)), "{at}: {:?}", narrow.boxes);
            for word in &words {
                let n = word.word.parse().unwrap_or(0);
                if n > 0 && word.tag == WordTag::List {
                    assert!(narrow.cells.iter().any(|cell| cell.cell == n), "{at}: {word:?} has no cell");
                }
                if n > 0 && word.tag == WordTag::Box {
                    assert!(narrow.boxes.iter().any(|b| b.handle == n), "{at}: {word:?} has no box");
                }
            }
            let shorter = [
                narrow.slots.len() < state.slots.len(),
                narrow.frames.len() < state.frames.len(),
                narrow.cells.len() < state.cells.len(),
                narrow.boxes.len() < state.boxes.len(),
            ];
            cut.iter_mut().zip(shorter).for_each(|(cut, shorter)| *cut |= shorter);
        });
    }
    assert_eq!(cut, [true; 4], "slots, frames, cells and boxes are each cut somewhere");
}

/// A callee that faults returns to its caller, which runs on to its next guard, so the caller's `cons` or
/// box runs after the fault. The runtime then returns 0 without allocating, a plain number.
#[test]
fn a_cons_after_a_fault_is_a_plain_number() {
    let cases = [
        ("fn f(x) { head(nil) } cons(f(0), nil)", RtFn::Cons),
        ("fn f(x) { head(nil) } let mut v = f(0); let get = |x| v; get(0)", RtFn::Box),
    ];
    for (src, import) in cases {
        let prog = program_of(src, src);
        let module = module_of(&prog);
        let mut made = Vec::new();
        each_step(&prog, DEFAULT_CAPS, |before, state, _| {
            let Some(before) = before else { return };
            if matches!(inst_at(&module, before.at), LlInst::CallRt { f, .. } if *f == import) {
                made.push(word_of(state, state.wrote.as_ref().unwrap()));
            }
        });
        assert_eq!(made, [Some(value(0))], "{src}");
        let (end, state) = ended(src, WINDOW);
        assert!(matches!(end, LlvmEnd::Fault { .. }), "{src}: {end:?}");
        assert_eq!((state.heap_len, state.box_len), (0, 0), "{src}: nothing was allocated");
    }
}

/// The closure's capture boxes `v`: the box stores the list's tag, and `v = ..` replaces it.
#[test]
fn a_box_reads_with_the_tag_of_what_it_holds() {
    let (_, state) = ended("let mut v = cons(7, nil); let get = |x| v; v = cons(8, nil); cons(get(0), nil)", WINDOW);
    assert_eq!(state.boxes, [RxmBox { handle: 1, content: RxmWord::of(4, WordTag::List) }]);
    assert_eq!(state.cells.first().map(|cell| &cell.head), Some(&RxmWord::of(4, WordTag::List)));
}

#[test]
fn every_position_is_an_instructions_line() {
    for (key, prog) in examples() {
        let module = module_of(&prog);
        each_step(&prog, DEFAULT_CAPS, |_, state, stepper| {
            let at = format!("{key} step {}", state.step);
            assert_eq!((state.step, state.at, state.depth), (stepper.steps_taken(), stepper.at(), stepper.depth()));
            assert_eq!(state.frames[0], state.at, "{at}");
            // `inst_at` fails on a line that is no instruction.
            inst_at(&module, state.at);
            for &caller in &state.frames[1..] {
                assert!(matches!(inst_at(&module, caller), LlInst::CallSub { .. }), "{at}: line {caller}");
            }
            assert_eq!(state.pc.map(|pc| pc as usize), module.lines[state.at as usize].pc, "{at}");
            assert_eq!(state.next, stepper.status().is_none().then_some(state.at), "{at}");
        });
    }
}

/// A run paused at a cap goes on from where it stands, so its `next` is still there. The refused step did not
/// complete, so the frame reads as the last one that did left it, what that one wrote included.
#[test]
fn a_pause_still_has_a_next_line() {
    let mut wrote = 0;
    for (key, prog) in corpus() {
        let mut stepper = stepper(&prog, TIGHT);
        stepper.run(u64::MAX);
        if !matches!(stepper.status(), Some(LlvmEnd::Capped(_))) {
            continue;
        }
        let state = stepper.state(WINDOW);
        assert_eq!(state.next, Some(state.at), "{key}");
        let mut before = common::stepper(&prog, TIGHT);
        before.run(state.step);
        assert_eq!(before.status(), None, "{key}: precondition: the next step is the refused one");
        assert_eq!(before.state(WINDOW), state, "{key}");
        wrote += usize::from(state.wrote.is_some());
    }
    assert!(wrote > 0, "precondition: a step before a refused one wrote something");
}

/// A function's setup shows a temporary for each parameter, which can be more than any of its instructions sets.
#[test]
fn the_room_for_temporaries_holds_the_parameters() {
    let src = "fn f(a, b, c, d, e, g, h, i) { 1 } f(1, 2, 3, 4, 5, 6, 7, 8)";
    let prog = program_of(src, src);
    let module = module_of(&prog);
    let room = temporaries_room(&module.functions[1].body);
    let mut shown = [0, 0];
    each_step(&prog, DEFAULT_CAPS, |_, state, _| {
        if state.depth == 2 {
            let most = &mut shown[usize::from(state.pc.is_some())];
            *most = state.temps.len().max(*most);
        }
    });
    assert_eq!(room, 8);
    assert!(shown[0] == 8 && shown[1] < 8, "{shown:?} temporaries in the setup and after it");
}

#[test]
fn setups_are_the_prologue_blocks() {
    for (key, prog) in corpus() {
        let module = module_of(&prog);
        let program = llvm_program(&module);
        assert_eq!(program.listing, llvm_listing(&prog).unwrap(), "{key}");
        assert_eq!(program.setups.len(), program.listing.functions.len(), "{key}");
        for (setup, function) in program.setups.iter().zip(&module.functions) {
            let LlvmSetup { first, last } = *setup;
            let text = |line: u32| program.listing.lines[line as usize].text.as_str();
            assert_eq!((first as usize, text(first)), (function.first_line + 1, "prologue:"), "{key}");
            assert!(text(last).starts_with("  br label %"), "{key}: {}", text(last));
            let prologue = &function.body.blocks[0];
            assert_eq!(prologue.kind, LlBlockKind::Prologue, "{key}");
            assert_eq!((last - first) as usize, prologue.insts.len(), "{key}: a line for each of its instructions");
        }
    }
}
