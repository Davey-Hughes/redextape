// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here, as in `redextape-clif`'s tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
//! The llvm leg: its end found in chunks by a scout, its cursor stepped, paused and rewound, and its value
//! decoded as the clif leg's is.

// Each test target uses its own part of the shared helpers.
#[allow(dead_code)]
mod common;

use common::{TIGHT, corpus, module_of, program_of, run_to_end, source};
use redextape_clif::{ClifInput, ClifLeg};
use redextape_core::language::Language;
use redextape_core::parser::parse;
use redextape_core::tm::{Caps, DEFAULT_CAPS, Instr, Program};
use redextape_core::trace::RxmCap;
use redextape_core::ty::Ty;
use redextape_core::typeck::result_type;
use redextape_llvm::{LlvmLeg, LlvmRunInput, LlvmStatus, LlvmWindow, decline_reason, llvm_program};
use redextape_native::Listing;
use redextape_wire::{Decoded, RunStatus};

const WINDOW: LlvmWindow = LlvmWindow { slots: 0, frames: 0, cells: 0, boxes: 0, result: 0 };
const FACT: &str = include_str!("../../../web/src/examples/fact.rxt");
const FACT_STEPS: u64 = 388;
/// Under `TIGHT` it pauses at the steps cap, and raised by 40 iterations it pauses again further on.
const LOOP: &str = "let mut i = 0; while i < 1000000 { i = i + 1; } i";

/// The sum of 0 to 9, 45, whose loop goes past a steps cap of 5.
const SUM: &str = "let mut i = 0; let mut acc = 0; while i < 10 { acc = acc + i; i = i + 1; } acc";

/// The leg of `src`, a λ program typed `ty`, under `caps`.
fn leg(src: &str, ty: Ty, caps: Caps) -> LlvmLeg {
    let input = LlvmRunInput { program: program_of(src, src), ty, caps, language: Language::Redextape };
    LlvmLeg::new(input).unwrap()
}

/// Steps `leg`'s cursor until it stops: the steps it then stands at.
fn step_to_stop(leg: &mut LlvmLeg) -> u64 {
    while leg.step() {}
    leg.state(WINDOW).step
}

/// Where `LOOP` pauses under `TIGHT`.
fn loop_pause() -> u64 {
    run_to_end(&program_of(LOOP, LOOP), TIGHT).1
}

/// `src`'s value typed `ty`, which its scout and its cursor find alike.
fn value_of(src: &str, ty: &Ty) -> Decoded {
    let mut scouted = leg(src, ty.clone(), DEFAULT_CAPS);
    assert!(scouted.find_end(u64::MAX));
    let mut stepped = leg(src, ty.clone(), DEFAULT_CAPS);
    step_to_stop(&mut stepped);
    assert_eq!(scouted.value(), stepped.value(), "{src}: the scout's end and the cursor's");
    stepped.value()
}

fn text(text: &str) -> Decoded {
    Decoded::Value { text: text.to_string() }
}

fn running(total_steps: Option<u64>) -> LlvmStatus {
    LlvmStatus { run: RunStatus::Running, cap: None, total_steps }
}

#[test]
fn the_end_is_found_in_chunks() {
    let mut leg = leg(FACT, Ty::Nat, DEFAULT_CAPS);
    assert!(!leg.find_end(200), "the end is past 200 steps");
    assert_eq!(leg.status(), running(None), "no total before the scout ends");
    assert!(leg.find_end(200), "the end is within 400 steps");
    assert_eq!(leg.status(), running(Some(FACT_STEPS)));
    assert_eq!(leg.value(), text("24"), "the scout's end, the cursor still at step 0");
}

/// The length and the value are known once the cursor stops, with no scout sent ahead, and outlast a rewind.
#[test]
fn a_rewind_keeps_the_length_the_cursor_found() {
    let mut leg = leg(FACT, Ty::Nat, DEFAULT_CAPS);
    assert_eq!(leg.value(), Decoded::Unfinished, "no end is known before a step");
    assert_eq!(step_to_stop(&mut leg), FACT_STEPS);
    let ended = LlvmStatus { run: RunStatus::Ended, cap: None, total_steps: Some(FACT_STEPS) };
    assert_eq!((leg.status(), leg.value()), (ended, text("24")));
    leg.rewind();
    assert_eq!((leg.status(), leg.value()), (running(Some(FACT_STEPS)), text("24")), "rewound");
    assert_eq!(leg.state(WINDOW).step, 0);
}

#[test]
fn a_raised_step_cap_resumes_and_rewind_restores_the_caps() {
    let pause = loop_pause();
    let mut leg = leg(LOOP, Ty::Nat, TIGHT);
    assert!(leg.find_end(10_000));
    assert_eq!(leg.status().total_steps, Some(pause), "the scout's stop");
    assert_eq!(step_to_stop(&mut leg), pause, "the cursor's stop");
    let capped = LlvmStatus { run: RunStatus::Capped, cap: Some(RxmCap::Steps), total_steps: Some(pause) };
    assert_eq!(leg.status(), capped);
    assert_eq!(leg.value(), Decoded::Unfinished, "a capped scout defers to the cursor, which is paused");
    leg.raise_cap(40);
    assert_eq!(leg.status().run, RunStatus::Running, "a raised step cap resumes a steps pause");
    let further = step_to_stop(&mut leg);
    assert!(further > pause, "the next stop, {further}, is past the first");
    assert_eq!(leg.status().total_steps, Some(further), "past the scout's stop the total is the cursor's");
    leg.rewind();
    assert_eq!(leg.status().total_steps, Some(pause), "rewound, the pause under the input's caps");
    assert_eq!(step_to_stop(&mut leg), pause, "a rewound cursor runs under the input's caps");
}

/// A cursor raised before it stops can go where the input's caps do not take the run, so its stop is not
/// kept as the run's length; rewound, its stop under the input's caps is.
#[test]
fn a_raised_end_is_not_the_runs_length() {
    let pause = loop_pause();
    let mut leg = leg(LOOP, Ty::Nat, TIGHT);
    leg.raise_cap(40);
    let raised = step_to_stop(&mut leg);
    assert!(raised > pause, "the raised stop, {raised}, is past the input's");
    let paused = LlvmStatus { run: RunStatus::Capped, cap: Some(RxmCap::Steps), total_steps: None };
    assert_eq!(leg.status(), paused, "a raise can carry the pause on, so it is no length");
    leg.rewind();
    assert_eq!(leg.status().total_steps, None, "rewound, the raised stop is not the run's");
    assert_eq!(step_to_stop(&mut leg), pause, "a rewound cursor runs under the input's caps");
    assert_eq!(leg.status().total_steps, Some(pause), "the stop under the input's caps");
}

/// A cursor that a raise carries to the run's end knows the length, though the scout has not run. The largest raise
/// there is saturates: added to a cap of 5 and wrapped, it would leave a cap of 4.
#[test]
fn a_raised_cursor_that_ends_knows_the_length_before_the_scout() {
    let (_, steps) = run_to_end(&program_of(SUM, SUM), DEFAULT_CAPS);
    for raise in [1000, u64::MAX] {
        let mut leg = leg(SUM, Ty::Nat, Caps { steps: 5, ..DEFAULT_CAPS });
        leg.raise_cap(raise);
        assert_eq!(step_to_stop(&mut leg), steps, "raised by {raise}");
        assert_eq!(leg.status(), LlvmStatus { run: RunStatus::Ended, cap: None, total_steps: Some(steps) });
        assert_eq!(leg.value(), text("45"));
    }
}

#[test]
fn a_capped_scout_defers_to_a_cursor_that_ends() {
    let mut leg = leg(SUM, Ty::Nat, Caps { steps: 5, ..DEFAULT_CAPS });
    assert!(leg.find_end(u64::MAX));
    step_to_stop(&mut leg);
    assert_eq!(leg.status().cap, Some(RxmCap::Steps), "the scout and the cursor pause at the steps cap");
    leg.raise_cap(1000);
    let ended = step_to_stop(&mut leg);
    assert_eq!(leg.status(), LlvmStatus { run: RunStatus::Ended, cap: None, total_steps: Some(ended) });
    assert_eq!(leg.value(), text("45"));
}

#[test]
fn a_stack_cap_is_final_for_the_leg() {
    let src = "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)";
    let mut leg = leg(src, Ty::Nat, Caps { stack: 3, ..DEFAULT_CAPS });
    step_to_stop(&mut leg);
    assert_eq!(leg.status().cap, Some(RxmCap::Stack));
    leg.raise_cap(1000);
    let status = leg.status();
    assert_eq!((status.run, status.cap), (RunStatus::Capped, Some(RxmCap::Stack)), "a stack pause stays");
    assert!(!leg.step(), "the stack pause holds");
}

/// A program the writer refuses builds no leg, and the reason is a sentence a page can show after its own words.
#[test]
fn a_program_the_writer_refuses_builds_no_leg() {
    let program = Program { code: vec![Instr::Call("missing".into()), Instr::Halt], labels: vec![] };
    let input = LlvmRunInput { program, ty: Ty::Nat, caps: DEFAULT_CAPS, language: Language::Redextape };
    let Err(e) = LlvmLeg::new(input) else { panic!("a call to an undefined label built") };
    assert_eq!(decline_reason(&e), "call to undefined label `missing`");
}

#[test]
fn the_program_is_the_listing_with_a_setup_for_each_function() {
    let leg = leg(FACT, Ty::Nat, DEFAULT_CAPS);
    let program = leg.program();
    assert_eq!(*program, llvm_program(&module_of(&program_of(FACT, FACT))));
    let labels: Vec<&str> = program.listing.functions.iter().map(|function| function.label.as_str()).collect();
    assert_eq!((labels, program.setups.len()), (vec!["$main", "fact.0"], 2));
}

#[test]
fn a_fault_names_the_call_that_faulted() {
    let fault = |message: &str| Decoded::Fault { message: message.to_string() };
    assert_eq!(value_of("head(nil)", &Ty::Nat), fault("head of empty list at pc1"));
    // The second of two sites, by the ordinal its call passes: the leg hands the stepper the program's messages.
    let pick = r#"fn pick(n) { if n == 0 { panic("zero") } else if n == 1 { panic("one") } else { n } } pick(1)"#;
    assert_eq!(value_of(pick, &Ty::Nat), fault("one at pc12"));
}

/// The rewound cursor is the first run to end here, so the fault's text is the one its own runtime holds.
#[test]
fn a_rewound_cursor_faults_with_the_programs_message() {
    let src = r#"fn pick(n) { if n == 0 { panic("zero") } else if n == 1 { panic("one") } else { n } } pick(1)"#;
    let mut leg = leg(src, Ty::Nat, DEFAULT_CAPS);
    assert!(leg.step());
    leg.rewind();
    assert_eq!(leg.value(), Decoded::Unfinished, "precondition: nothing has ended before the rewind");
    step_to_stop(&mut leg);
    assert_eq!(leg.value(), Decoded::Fault { message: "one at pc12".to_string() });
}

#[test]
fn a_run_decodes_by_the_programs_type() {
    let cases = [
        ("let n: Nat = 18446744073709551615; n + 1", "18446744073709551615"),
        ("1 == 1", "true"),
        ("|x| x + 1", "<fn>"),
        ("(1, true)", "(1, true)"),
        ("[[1], [2, 3]]", "[[1], [2, 3]]"),
        ("char(39)", "'\\''"),
        ("\"h\\n\"", "\"h\\n\""),
    ];
    for (src, want) in cases {
        let ty = result_type(&parse(src).0.unwrap()).unwrap();
        assert_eq!(value_of(src, &ty), text(want), "{src}");
    }
}

/// `src` typed `ty` and stepped to its end: its value, how many cells its last frame says the result reaches, and
/// how many cells it carries.
fn ended(src: &str, ty: Ty) -> (Decoded, Option<usize>, usize) {
    let mut leg = leg(src, ty, DEFAULT_CAPS);
    step_to_stop(&mut leg);
    let state = leg.state(LlvmWindow { result: 64, ..WINDOW });
    (leg.value(), state.result.map(|result| result.len), state.cells.len())
}

/// A string's cells light, as a `List<Char>`'s do.
#[test]
fn a_string_result_carries_its_cells() {
    assert_eq!(ended("\"h\\n\"", Ty::String), (text("\"h\\n\""), Some(2), 2));
}

/// Typed as the list of functions it is, a result names no cell, where typed as a list of numbers the same run names
/// the cells the walk reaches, the closure's and those of the list it captures. The one cell the frame carries is the
/// one `%rr.v`, which it shows, points at.
#[test]
fn a_list_of_functions_result_names_no_result_cells() {
    let src = "let xs = [1, 2]; [|x| xs]";
    let numbers = Ty::List(Box::new(Ty::Nat));
    let functions = Ty::List(Box::new(Ty::Fun(vec![Ty::Nat], Box::new(numbers.clone()))));
    assert_eq!(ended(src, numbers).1, Some(5), "the premise, the walk reaches five cells");
    assert_eq!(ended(src, functions), (text("[<fn>]"), None, 1));
}

/// `[0, 0]` paired with itself 22 times, each pair holding the one before twice, decodes and is too large to print,
/// so no result cell is named, where typed as a list of numbers, which prints, the same run names the 46 the walk
/// reaches.
#[test]
fn a_result_too_large_to_print_names_no_result_cells() {
    let pairs: String = (1..=22).map(|k| format!("let a{k} = [a{}, a{}]; ", k - 1, k - 1)).collect();
    let src = format!("let a0 = [0, 0]; {pairs}a22");
    let nested = (0..23).fold(Ty::Nat, |elem, _| Ty::List(Box::new(elem)));
    let (value, reached, _) = ended(&src, Ty::List(Box::new(Ty::Nat)));
    assert!(matches!(value, Decoded::Value { .. }), "the premise, a printed list: {value:?}");
    assert_eq!(reached, Some(46), "the premise");
    assert_eq!(ended(&src, nested), (Decoded::TooLargeToPrint, None, 1));
}

/// Every corpus program `keep` selects with the llvm leg's value and the clif leg's, each from its scout, typed as
/// the program is; a program written as rxm has no type and reads as a number.
fn values(keep: impl Fn(&str) -> bool) -> Vec<(String, Decoded, Decoded)> {
    let programs = corpus().into_iter().filter(|(key, _)| keep(key)).map(|(key, program)| {
        let typed = !key.starts_with("rxm-");
        let ty = if typed { result_type(&parse(&source(&key)).0.unwrap()).unwrap() } else { Ty::Nat };
        let (caps, language) = (DEFAULT_CAPS, Language::Redextape);
        let mut llvm = LlvmLeg::new(LlvmRunInput { program: program.clone(), ty: ty.clone(), caps, language }).unwrap();
        let mut clif = ClifLeg::new(ClifInput { program, ty, caps, language }, Listing::AsBuilt).unwrap();
        assert!(llvm.find_end(u64::MAX) && clif.find_end(u64::MAX), "{key}");
        (key, llvm.value(), clif.value())
    });
    programs.collect()
}

#[test]
fn every_example_reads_the_value_clif_reads() {
    let values = values(|key| !key.starts_with("measure-"));
    assert_eq!(values.len(), 76);
    for (key, llvm, clif) in values {
        assert_ne!(llvm, Decoded::Unfinished, "{key}");
        assert_eq!(llvm, clif, "{key}");
    }
}

/// `measure-box30000` is the one whose value clif has none to compare with: its stepper stops at `caps.mem`.
#[test]
#[ignore = "slow tier: steps tens of millions of LLVM and CLIF instructions; run via scripts/check-slow.sh"]
fn every_measure_program_reads_the_value_clif_reads() {
    let values = values(|key| key.starts_with("measure-"));
    assert_eq!(values.len(), 5);
    for (key, llvm, clif) in values {
        assert!(matches!(llvm, Decoded::Value { .. }), "{key}: {llvm:?}");
        assert_eq!(clif, if key == "measure-box30000" { Decoded::Unfinished } else { llvm }, "{key}");
    }
}
