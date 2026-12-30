// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
//! The CLIF leg: its end found in chunks by a scout, its cursor stepped, paused and rewound, and its value
//! decoded as the rxm leg's is.

// Each test target uses its own part of the shared helpers.
#[allow(dead_code)]
mod common;

use common::{TIGHT, program_of};
use redextape_clif::{ClifInput, ClifLeg, ClifStatus, ClifWindow, decline_reason};
use redextape_core::core::NodeId;
use redextape_core::desugar::desugar;
use redextape_core::language::Language;
use redextape_core::parser::parse;
use redextape_core::tm::{Caps, DEFAULT_CAPS, Instr, LowerError, Program, lower_program};
use redextape_core::trace::RxmCap;
use redextape_core::ty::Ty;
use redextape_core::typeck::result_type;
use redextape_core::value::format_value_capped;
use redextape_core::{RunError, run};
use redextape_native::Listing;
use redextape_native::measure::CORPUS;
use redextape_wire::{Decoded, RunStatus};

const LISTINGS: [Listing; 2] = [Listing::AsBuilt, Listing::Optimized];
const WINDOW: ClifWindow = ClifWindow { values: 0, frames: 0, cells: 0, boxes: 0, result: 0 };
const FACT: &str = include_str!("../../../web/src/examples/fact.rxt");

/// The leg of `src`, a λ program typed `ty`, under `caps`, built as `listing`.
fn leg(src: &str, ty: Ty, caps: Caps, listing: Listing) -> ClifLeg {
    let input = ClifInput { program: program_of(src, src), ty, caps, language: Language::Redextape };
    ClifLeg::new(input, listing).unwrap()
}

/// `measure::CORPUS`'s `loop1000000`.
fn loop_src() -> &'static str {
    CORPUS.iter().find(|(name, _)| *name == "loop1000000").unwrap().1
}

/// Steps `leg`'s cursor until it stops: the steps it then stands at.
fn step_to_stop(leg: &mut ClifLeg) -> u64 {
    while leg.step() {}
    leg.state(WINDOW).step
}

#[test]
fn the_end_is_found_in_chunks() {
    for (listing, steps) in [(Listing::AsBuilt, 185), (Listing::Optimized, 127)] {
        let mut leg = leg(FACT, Ty::Nat, DEFAULT_CAPS, listing);
        assert!(!leg.find_end(100), "{}: the end is past 100 steps", listing.name());
        assert_eq!(
            leg.status(),
            ClifStatus { run: RunStatus::Running, cap: None, total_steps: None },
            "{}: no total before the scout ends",
            listing.name()
        );
        assert!(leg.find_end(100), "{}: the end is within 200 steps", listing.name());
        assert_eq!(
            leg.status(),
            ClifStatus { run: RunStatus::Running, cap: None, total_steps: Some(steps) },
            "{}",
            listing.name()
        );
    }
}

/// The length is known once the cursor stops, with no scout sent ahead, as a worker that reports the end when
/// the recording reaches it needs; a pause under the input's caps gives what a scout run to that cap would.
#[test]
fn a_cursor_that_ends_gives_the_length_without_the_scout() {
    for (listing, steps) in [(Listing::AsBuilt, 185), (Listing::Optimized, 127)] {
        let mut leg = leg(FACT, Ty::Nat, DEFAULT_CAPS, listing);
        assert_eq!(step_to_stop(&mut leg), steps, "{}", listing.name());
        assert_eq!(
            leg.status(),
            ClifStatus { run: RunStatus::Ended, cap: None, total_steps: Some(steps) },
            "{}: the cursor's end",
            listing.name()
        );
    }
    let mut paused = leg(loop_src(), Ty::Nat, TIGHT, Listing::AsBuilt);
    assert_eq!(step_to_stop(&mut paused), 1123);
    assert_eq!(
        paused.status(),
        ClifStatus { run: RunStatus::Capped, cap: Some(RxmCap::Steps), total_steps: Some(1123) },
        "the cursor's pause"
    );
}

/// The length and the value the cursor found outlast a rewind, so a worker that never sends the scout ahead
/// does not lose them.
#[test]
fn a_rewind_keeps_the_length_the_cursor_found() {
    for (listing, steps) in [(Listing::AsBuilt, 185), (Listing::Optimized, 127)] {
        let mut leg = leg(FACT, Ty::Nat, DEFAULT_CAPS, listing);
        assert_eq!(step_to_stop(&mut leg), steps, "{}", listing.name());
        assert_eq!(leg.status().total_steps, Some(steps), "{}: the cursor's end", listing.name());
        leg.rewind();
        assert_eq!(
            leg.status(),
            ClifStatus { run: RunStatus::Running, cap: None, total_steps: Some(steps) },
            "{}: rewound",
            listing.name()
        );
        assert_eq!(leg.value(), Decoded::Value { text: "24".into() }, "{}: rewound", listing.name());
    }
}

/// A rewound cursor still reads an `Int` signed.
#[test]
fn a_rewind_keeps_an_int_signed() {
    for listing in LISTINGS {
        let mut leg = leg("let x = -40; x - 2", Ty::Int, DEFAULT_CAPS, listing);
        for run in ["first", "rewound"] {
            step_to_stop(&mut leg);
            let state = leg.state(ClifWindow { values: 64, ..WINDOW });
            let returned = state.values.iter().find(|v| Some(v.value) == state.returned);
            assert_eq!(returned.map(|v| v.word.word.as_str()), Some("-42"), "{} {run}", listing.name());
            leg.rewind();
        }
    }
}

/// A pause the cursor reaches under the input's caps stays the run's length once a raise has carried the
/// cursor past it and a rewind has brought it back.
#[test]
fn a_pause_before_any_raise_is_kept() {
    let mut leg = leg(loop_src(), Ty::Nat, TIGHT, Listing::AsBuilt);
    assert_eq!(step_to_stop(&mut leg), 1123, "the cursor's pause");
    assert_eq!(leg.status().total_steps, Some(1123), "the cursor's pause");
    leg.raise_cap(40);
    let further = step_to_stop(&mut leg);
    assert!(further > 1123, "the next stop, {further}, is past the first");
    assert_eq!(leg.status().total_steps, Some(further), "past the pause the total is the cursor's");
    leg.rewind();
    assert_eq!(leg.status().total_steps, Some(1123), "rewound, the pause under the input's caps");
}

/// A cursor raised before it stops can go where the input's caps do not take the run, so its stop is not
/// kept as the run's length; rewound, its stop under the input's caps is.
#[test]
fn a_raised_end_is_not_the_runs_length() {
    let mut leg = leg(loop_src(), Ty::Nat, TIGHT, Listing::AsBuilt);
    leg.raise_cap(40);
    let raised = step_to_stop(&mut leg);
    assert!(raised > 1123, "the raised stop, {raised}, is past the input's");
    leg.rewind();
    assert_eq!(leg.status().total_steps, None, "rewound, the raised stop is not the run's");
    assert_eq!(step_to_stop(&mut leg), 1123, "a rewound cursor runs under the input's caps");
    assert_eq!(leg.status().total_steps, Some(1123), "the stop under the input's caps");
}

/// A program the leg cannot build is refused with a sentence a page can show after its own words.
#[test]
fn a_build_failure_is_a_sentence() {
    let program = Program { code: vec![Instr::Call("missing".into()), Instr::Halt], labels: vec![] };
    let input = ClifInput { program, ty: Ty::Nat, caps: DEFAULT_CAPS, language: Language::Redextape };
    let Err(e) = ClifLeg::new(input, Listing::AsBuilt) else {
        panic!("a call to an undefined label built");
    };
    assert_eq!(decline_reason(&e), "call to undefined label `missing`");
    assert_eq!(
        decline_reason(&LowerError::TooDeep { node: NodeId::default() }),
        "the program nests deeper than the rxm lowering's 580 levels"
    );
}

/// The listing's functions carry `partition`'s names, main's first.
#[test]
fn the_listing_names_each_function() {
    for listing in LISTINGS {
        let leg = leg(FACT, Ty::Nat, DEFAULT_CAPS, listing);
        let labels: Vec<&str> = leg.listing().functions.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(labels, ["$main", "fact.0"], "{}", listing.name());
    }
}

#[test]
fn stepping_to_the_end_reads_the_value() {
    let mut leg = leg(FACT, Ty::Nat, DEFAULT_CAPS, Listing::AsBuilt);
    assert_eq!(leg.value(), Decoded::Unfinished, "no end is known before a step");
    for i in 0..185 {
        assert!(leg.step(), "step {i}");
    }
    assert!(!leg.step(), "the 186th step");
    assert_eq!(leg.status().run, RunStatus::Ended);
    assert_eq!(leg.value(), Decoded::Value { text: "24".to_string() });
    assert_eq!(leg.state(WINDOW).step, 185);
}

#[test]
fn a_fault_names_the_call_that_faulted() {
    let fault = Decoded::Fault { message: "head of empty list at pc1".to_string() };
    for listing in LISTINGS {
        let mut scouted = leg("head(nil)", Ty::Nat, DEFAULT_CAPS, listing);
        assert!(scouted.find_end(u64::MAX));
        assert_eq!(scouted.value(), fault, "{}: the scout's end", listing.name());
        let mut stepped = leg("head(nil)", Ty::Nat, DEFAULT_CAPS, listing);
        step_to_stop(&mut stepped);
        assert_eq!(stepped.value(), fault, "{}: the cursor's end", listing.name());
    }
}

/// A `panic` faults with its own text, the second of two sites by the ordinal its call passes: the
/// leg hands the stepper the program's messages, in pc order, as the JIT's driver hands its runtime.
#[test]
fn a_panic_faults_with_the_text_of_its_own_site() {
    const PICK: &str =
        r#"fn pick(n) { if n == 0 { panic("zero") } else if n == 1 { panic("one") } else { n } } pick(1)"#;
    let fault = Decoded::Fault { message: "one at pc12".to_string() };
    for listing in LISTINGS {
        let mut scouted = leg(PICK, Ty::Nat, DEFAULT_CAPS, listing);
        assert!(scouted.find_end(u64::MAX));
        assert_eq!(scouted.value(), fault, "{}: the scout's end", listing.name());
        let mut stepped = leg(PICK, Ty::Nat, DEFAULT_CAPS, listing);
        step_to_stop(&mut stepped);
        assert_eq!(stepped.value(), fault, "{}: the cursor's end", listing.name());
    }
}

#[test]
fn a_word_past_two_to_the_53_decodes() {
    let mut leg = leg("let n: Nat = 18446744073709551615; n + 1", Ty::Nat, DEFAULT_CAPS, Listing::AsBuilt);
    assert!(leg.find_end(u64::MAX));
    assert_eq!(leg.value(), Decoded::Value { text: "18446744073709551615".to_string() });
}

#[test]
fn a_function_value_reads_as_fn() {
    let ty = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
    let mut leg = leg("|x| x + 1", ty, DEFAULT_CAPS, Listing::AsBuilt);
    assert!(leg.find_end(u64::MAX));
    assert_eq!(leg.value(), Decoded::Value { text: "<fn>".into() });
}

/// Programs whose result is a function, bare or in a list. A copy of `redextape-core`'s `three_way_oracle.rs`
/// `FUNCTION_RESULT_DEMOS`, kept equal to it by that file's `function_result_demos_stay_synced_with_every_copy`.
const FUNCTION_RESULT_DEMOS: &[&str] = &[
    "|x| x + 1",
    "fn f(x) { x + 1 } f",
    "let g = |x| x; g",
    "[|x| x]",
    "let xs = [1, 2]; |y| head(xs) + y",
    "[|x| x, |y| y + 1]",
    "let add = |y| |z| y + z; add(4)",
    "fn f(x) { x + 1 } fn g(x) { x * 2 } if true { g } else { f }",
    "[[|x| x], [], [|y| y + 1, |z| z]]",
];

/// **A FUNCTION RESULT READS AS THE REFERENCE PRINTS IT**: `value`, from the scout's end and the cursor's, in both
/// listings, and the last frame names no result cell, since `cells_light` lights none for a type that holds a function.
#[test]
fn a_function_result_reads_as_the_reference_prints_it() {
    for src in FUNCTION_RESULT_DEMOS {
        let want = Decoded::Value { text: format_value_capped(&run(src).unwrap(), &Ty::Var(0), usize::MAX).unwrap() };
        let ty = result_type(&parse(src).0.unwrap()).unwrap();
        for listing in LISTINGS {
            let mut scouted = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            assert!(scouted.find_end(u64::MAX));
            assert_eq!(scouted.value(), want, "{}: the scout's end of {src}", listing.name());
            let mut stepped = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            step_to_stop(&mut stepped);
            assert_eq!(stepped.value(), want, "{}: the cursor's end of {src}", listing.name());
            let st = stepped.state(ClifWindow { result: 64, ..WINDOW });
            assert_eq!((st.result, st.cells.len()), (None, 0), "{}: {src}", listing.name());
        }
    }
}

/// `else if`, `&&`, `||` and `!`, a copy of `redextape-core`'s `three_way_oracle.rs` `BOOL_OP_DEMOS`, kept equal
/// to it by that file's `bool_op_demos_stay_synced_with_every_copy`.
const BOOL_OP_DEMOS: &[&str] = &[
    "fn sign(n) { if n > 5 { 2 } else if n > 0 { 1 } else { 0 } } sign(0) + sign(3) * 3 + sign(9) * 9",
    "let a = 3; a > 1 && a < 5 || a == 9",
    "!(1 > 2) && !false",
    "false && head(nil) > 0",
    "true || head(nil) > 0",
    "fn ev(n) { n == 0 || od(n - 1) } fn od(n) { n != 0 && ev(n - 1) } ev(4)",
    "fn a(n) { if n == 0 { true } else { !b(n - 1) } } fn b(n) { if n == 0 { true } else { !a(n - 1) } } a(3)",
];

/// **A BOOL-OP DEMO ENDS WITH THE REFERENCE'S VALUE**: `value`, from the scout's end and the cursor's, in both
/// listings. The stepper interprets the CLIF rather than running the JIT's machine code, so the native oracle's
/// run of these demos does not cover it.
#[test]
fn a_bool_op_demo_ends_with_the_references_value() {
    for src in BOOL_OP_DEMOS {
        let want = Decoded::Value { text: format_value_capped(&run(src).unwrap(), &Ty::Var(0), usize::MAX).unwrap() };
        let ty = result_type(&parse(src).0.unwrap()).unwrap();
        for listing in LISTINGS {
            let mut scouted = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            assert!(scouted.find_end(u64::MAX));
            assert_eq!(scouted.value(), want, "{}: the scout's end of {src}", listing.name());
            let mut stepped = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            step_to_stop(&mut stepped);
            assert_eq!(stepped.value(), want, "{}: the cursor's end of {src}", listing.name());
        }
    }
}

/// `==` and `!=` on `Bool`s, lists, `Char`s, strings and tuples, a copy of `redextape-core`'s `three_way_oracle.rs`
/// `EQUALITY_DEMOS`, kept equal to it by that file's `equality_demos_stay_synced_with_every_copy`.
const EQUALITY_DEMOS: &[&str] = &[
    "true == true",
    "(1 > 2) != (2 > 1)",
    "[1, 2, 3] == [1, 2, 3]",
    "[1, 2] == [1, 2, 3]",
    "[1, 2, 3] == [1, 2]",
    "[1, 2, 3] != [1, 5, 3]",
    "[true, false] == [true, false]",
    "[] == []",
    "[[1], [], [2, 3]] == [[1], [], [2, 3]]",
    "[[1, 2]] == [[1, 3]]",
    "fn f(xs, ys) { tail(xs) == tail(ys) } f([1, 2], [3, 2])",
    "let mut n = 0; let mut xs = [1, 2]; while xs != [] { xs = tail(xs); n = n + 1; } n",
    // Shadows `head`, `tail` and `is_empty` and passes them as values, so the TM legs take the defunc
    // path, where a kept user `fn` wins over the builtin of its name.
    "fn head(x) { x + 1 } fn tail(x) { x } fn is_empty(x) { false } fn ap(g, x) { g(x) } \
     if [1, 2] == [1, 2] { if is_empty(0) { 0 } else { ap(head, ap(tail, 4)) } } else { 9 }",
    // A comparison inside a closure that defunc lifts, so its helper is emitted ahead of the lifted
    // lambda and its dispatcher.
    "fn ap(g, x) { g(x) } ap(|xs| xs == [1, 2], [1, 2])",
    // A comparison in each member of a mutually recursive pair, which desugar lowers as one
    // `LetRecGroup`, and one in the group's body.
    "fn ev(xs) { if xs == [] { true } else { od(tail(xs)) } } \
     fn od(xs) { if xs == [] { false } else { ev(tail(xs)) } } ev([1, 2]) != od([1, 2])",
    // A comparison as the value of an assignment, and one in the statement after it.
    "let mut b = false; b = [1] == [1]; b == true",
    // List comparisons as both operands of a `Bool` one.
    "([1] == [1]) != ([2] == [3])",
    // A comparison in a `then` branch and one in an `else` branch, each the branch that runs, each
    // bound by a `let`.
    "let a = if 1 < 2 { [1] == [1] } else { false }; let b = if 1 > 2 { true } else { [2] != [2] }; a != b",
    // A comparison in a loop body.
    "let mut n = 0; let mut xs = [[1], [2], [1]]; \
     while xs != [] { n = if head(xs) == [1] { n + 1 } else { n }; xs = tail(xs); } n",
    // A comparison in the callee of a call.
    "(if [1] == [1] { |x| x + 1 } else { |x| x })(1)",
    // `Char`s, strings and tuples: a tuple nested, holding a list or a string, in a list; parts that differ
    // first, in the middle and last; two tuple types in one program; a string beside a list of `Nat`s,
    // whose helper it shares; and a tuple compared inside a closure that defunc lifts.
    "\"12\" == \"12\"",
    "'1' != '2'",
    "(1, [true]) == (1, [true])",
    "[(1, 2)] == [(1, 3)]",
    "((1, \"2\"), ['3']) == ((1, \"2\"), ['3'])",
    "(1, (2, 3)) != (1, (2, 4))",
    "[\"0\", \"\", \"#!\"] == [\"0\", \"\", \"#!\"]",
    "(1, 2, 3) == (1, 5, 3)",
    "(\"1\", '2') == (\"1\", '3')",
    "(2, \"1\") == (1, \"1\")",
    "(1, [2]) == (1, [2]) && (true, 1) != (true, 2)",
    "if \"1\" == \"1\" { let xs: List<Nat> = [1]; xs == [2] } else { true }",
    "fn swap(p) { let (a, b) = p; (b, a) } swap((1, '!')) == ('!', 1)",
    "fn ap(g, x) { g(x) } ap(|p| p == (1, \"2\"), (1, \"2\"))",
];

/// **AN EQUALITY DEMO ENDS WITH THE REFERENCE'S VALUE**: `value`, from the scout's end and the cursor's, in both
/// listings, for the reason `a_bool_op_demo_ends_with_the_references_value` gives.
#[test]
fn an_equality_demo_ends_with_the_references_value() {
    for src in EQUALITY_DEMOS {
        let ty = result_type(&parse(src).0.unwrap()).unwrap();
        let want = Decoded::Value { text: format_value_capped(&run(src).unwrap(), &ty, usize::MAX).unwrap() };
        for listing in LISTINGS {
            let mut scouted = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            assert!(scouted.find_end(u64::MAX));
            assert_eq!(scouted.value(), want, "{}: the scout's end of {src}", listing.name());
            let mut stepped = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            step_to_stop(&mut stepped);
            assert_eq!(stepped.value(), want, "{}: the cursor's end of {src}", listing.name());
        }
    }
}

/// A tuple result reads by its type, from the scout's end and the cursor's, in both listings. A tuple is stored as the
/// list of its parts, so read untyped it would show `[1, 1]`.
#[test]
fn a_tuple_result_reads_by_its_type() {
    for (src, text) in [
        ("(1, true)", "(1, true)"),
        ("let t = ((1, true), [2, 3]); (t.1, t.0)", "([2, 3], (1, true))"),
        ("('1', \"2 3\")", "('1', \"2 3\")"),
    ] {
        let want = Decoded::Value { text: text.into() };
        let ty = result_type(&parse(src).0.unwrap()).unwrap();
        for listing in LISTINGS {
            let mut scouted = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            assert!(scouted.find_end(u64::MAX));
            assert_eq!(scouted.value(), want, "{}: the scout's end of {src}", listing.name());
            let mut stepped = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            step_to_stop(&mut stepped);
            assert_eq!(stepped.value(), want, "{}: the cursor's end of {src}", listing.name());
        }
    }
}

#[test]
fn a_raised_step_cap_resumes_and_rewind_restores_the_caps() {
    let mut leg = leg(loop_src(), Ty::Nat, TIGHT, Listing::AsBuilt);
    assert!(leg.find_end(10_000));
    assert_eq!(leg.status().total_steps, Some(1123), "the scout's stop");
    assert_eq!(step_to_stop(&mut leg), 1123, "the cursor's stop");
    assert_eq!(leg.status(), ClifStatus { run: RunStatus::Capped, cap: Some(RxmCap::Steps), total_steps: Some(1123) });
    assert_eq!(leg.value(), Decoded::Unfinished, "a capped scout defers to the cursor, which is paused");
    leg.raise_cap(40);
    assert_eq!(leg.status().run, RunStatus::Running, "a raised step cap resumes a steps pause");
    let further = step_to_stop(&mut leg);
    assert!(further > 1123, "the next stop, {further}, is past the first");
    assert_eq!(leg.status().total_steps, Some(further), "past the scout's stop the total is the cursor's");
    leg.rewind();
    assert_eq!(step_to_stop(&mut leg), 1123, "a rewound cursor runs under the input's caps");
}

#[test]
fn a_capped_scout_defers_to_a_cursor_that_ends() {
    let src = "let mut i = 0; let mut acc = 0; while i < 10 { acc = acc + i; i = i + 1; } acc";
    let mut leg = leg(src, Ty::Nat, Caps { steps: 5, ..DEFAULT_CAPS }, Listing::AsBuilt);
    assert!(leg.find_end(u64::MAX));
    step_to_stop(&mut leg);
    assert_eq!(leg.status().cap, Some(RxmCap::Steps), "the scout and the cursor pause at the steps cap");
    leg.raise_cap(1000);
    let ended = step_to_stop(&mut leg);
    assert_eq!(leg.status(), ClifStatus { run: RunStatus::Ended, cap: None, total_steps: Some(ended) });
    assert_eq!(leg.value(), Decoded::Value { text: "45".to_string() });
}

#[test]
fn a_stack_cap_is_final_for_the_leg() {
    let src = "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)";
    let mut leg = leg(src, Ty::Nat, Caps { stack: 3, ..DEFAULT_CAPS }, Listing::AsBuilt);
    step_to_stop(&mut leg);
    assert_eq!(leg.status().cap, Some(RxmCap::Stack));
    leg.raise_cap(1000);
    assert_eq!(
        (leg.status().run, leg.status().cap),
        (RunStatus::Capped, Some(RxmCap::Stack)),
        "a raised step cap leaves a stack pause"
    );
    assert!(!leg.step(), "the stack pause holds");
}

/// **A LIST OF FUNCTIONS LIGHTS NO CELLS**: typed as the list of functions it is, the leg reads it as `[<fn>]` and its
/// last frame names no result cell and carries none, where typed as a list of numbers the same run names the cells the
/// walk reaches, the closure's and those of the list it captures.
#[test]
fn a_list_of_functions_result_carries_no_result_cells() {
    let src = "let xs = [1, 2]; [|x| xs]";
    let funs = Ty::List(Box::new(Ty::Fun(vec![Ty::Nat], Box::new(Ty::List(Box::new(Ty::Nat))))));
    for listing in LISTINGS {
        let ended = |ty| {
            let mut leg = leg(src, ty, DEFAULT_CAPS, listing);
            step_to_stop(&mut leg);
            (leg.value(), leg.state(ClifWindow { result: 64, ..WINDOW }))
        };
        let (_, walked) = ended(Ty::List(Box::new(Ty::Nat)));
        assert!(
            walked.result.is_some_and(|r| r.len == 5),
            "{}: the premise, the walk reaches five cells",
            listing.name()
        );
        let (value, st) = ended(funs.clone());
        assert_eq!(value, Decoded::Value { text: "[<fn>]".into() }, "{}: the premise, a value", listing.name());
        assert_eq!((st.result, st.cells.len()), (None, 0), "{}", listing.name());
    }
}

/// **A STRING READS AS ITS LITERAL AND LIGHTS ITS CELLS** in both listings: the leg prints by the type it is
/// handed, and its last frame names the string's cells as a `List<Char>`'s, two here.
#[test]
fn a_string_result_reads_as_its_literal_and_carries_its_cells() {
    for listing in LISTINGS {
        let mut string_leg = leg("\"h\\n\"", Ty::String, DEFAULT_CAPS, listing);
        step_to_stop(&mut string_leg);
        assert_eq!(string_leg.value(), Decoded::Value { text: "\"h\\n\"".into() }, "{}", listing.name());
        let st = string_leg.state(ClifWindow { result: 64, ..WINDOW });
        assert!(st.result.is_some_and(|r| r.len == 2), "{}: the string's two cells", listing.name());
        let mut char_leg = leg("char(39)", Ty::Char, DEFAULT_CAPS, listing);
        step_to_stop(&mut char_leg);
        assert_eq!(char_leg.value(), Decoded::Value { text: "'\\''".into() }, "{}", listing.name());
    }
}

/// **A RESULT NO VIEW CAN MARK CARRIES NO CELLS, THOUGH ITS TYPE DECODES**: `[0, 0]` paired with itself 22 times, each
/// pair holding the one before twice, is a list of lists 23 deep that decodes and is past `MAX_PRINT_NODES` printed, so
/// the leg's last frame names no result cell and carries none, where typed as a list of numbers, which prints, the
/// same run names the 46 cells the walk reaches.
#[test]
fn a_result_too_large_to_print_carries_no_result_cells() {
    let pairs: String = (1..=22).map(|k| format!("let a{k} = [a{}, a{}]; ", k - 1, k - 1)).collect();
    let src = format!("let a0 = [0, 0]; {pairs}a22");
    let nested = (0..23).fold(Ty::Nat, |elem, _| Ty::List(Box::new(elem)));
    for listing in LISTINGS {
        let ended = |ty| {
            let mut leg = leg(&src, ty, DEFAULT_CAPS, listing);
            step_to_stop(&mut leg);
            (leg.value(), leg.state(ClifWindow { result: 64, ..WINDOW }))
        };
        let (value, walked) = ended(Ty::List(Box::new(Ty::Nat)));
        assert!(
            matches!(value, Decoded::Value { .. }) && walked.result.is_some_and(|r| r.len == 46),
            "{}: the premise, a printed list whose walk reaches 46 cells",
            listing.name()
        );
        let (value, st) = ended(nested.clone());
        assert_eq!(value, Decoded::TooLargeToPrint, "{}: the premise", listing.name());
        assert_eq!((st.result, st.cells.len()), (None, 0), "{}", listing.name());
    }
}

/// `for` loops over exclusive ranges, a copy of `redextape-core`'s `three_way_oracle.rs` `FOR_RANGE_DEMOS`, kept equal
/// to it by that file's `for_range_demos_stay_synced_with_every_copy`.
const FOR_RANGE_DEMOS: &[&str] = &[
    "let mut s = 0; for i in 0..5 { s = s + i; } s",
    "let mut c = 0; for _ in 5..2 { c = c + 1; } c",
    "let mut n = 3; let mut c = 0; for _ in 0..n { n = n + 1; c = c + 1; } c * 10 + n",
    "let i = 3; let mut s = 0; for i in 0..i { s = s + i; } s + i * 10",
    "let mut s = 0; for i in 0..3 { for j in 0..2 { s = s + i + j; } } s",
    "let mut s = 0; for i in 0..3 { let f = |x| x + i; s = s + f(1); } s",
];

/// **A FOR-LOOP DEMO ENDS WITH THE REFERENCE'S VALUE**: `value`, from the scout's end and the cursor's, in both
/// listings. The stepper interprets the CLIF rather than running the JIT's machine code, so the native oracle's run
/// of these demos does not cover it, and a loop's back edge is where a stepper's control flow is exercised.
#[test]
fn a_for_range_demo_ends_with_the_references_value() {
    for src in FOR_RANGE_DEMOS {
        let want = Decoded::Value {
            text: redextape_core::value::format_value_capped(&run(src).unwrap(), &Ty::Var(0), usize::MAX).unwrap(),
        };
        let ty = result_type(&parse(src).0.unwrap()).unwrap();
        for listing in LISTINGS {
            let mut scouted = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            assert!(scouted.find_end(u64::MAX));
            assert_eq!(scouted.value(), want, "{}: the scout's end of {src}", listing.name());
            let mut stepped = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            step_to_stop(&mut stepped);
            assert_eq!(stepped.value(), want, "{}: the cursor's end of {src}", listing.name());
        }
    }
}

/// Root names shadowing a builtin or an earlier root binder, and bindings named `nil`, copies of `redextape-core`'s
/// `three_way_oracle.rs` `CAPTURE_DEMOS`, `CAPTURE_FAULT_DEMOS`, `CAPTURE_TM_ONLY_DEMOS`, `CAPTURE_BOX_DEMOS`,
/// `CAPTURE_REFUSED_DEMOS` and `CAPTURE_LITERAL_DEMOS`, kept equal to them by that file's
/// `capture_demos_stay_synced_with_every_copy`.
const CAPTURE_DEMOS: &[&str] = &[
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let k = 0; fn head(x) { x + 10 } [1, 2].map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let k = 0; fn tail(x) { nil } [1, 2].map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let k = 0; fn is_empty(x) { true } [1, 2].map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let xs = [1, 2]; fn cons(a, b) { b } xs.map(|x| x * 10)",
    "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } let xs = [1, 2]; fn nil(x) { x + 1 } xs.map(nil)",
    "fn first(xs) { head(xs) } fn ap(g, x) { g(x) } let k = 0; fn head(x) { x + 10 } ap(first, [1, 2])",
    "fn f(x) { x + 1 } fn g(h, x) { h(f(x)) } let k = 0; fn f(x) { x * 10 } g(|y| y + f(1), 2)",
    "fn ap(f, x) { f(x) } fn twice(f, x) { ap(f, ap(f, x)) } let k = 0; fn ap(f, x) { f(x) * 10 } fn inc(x) { x + 1 } twice(inc, 1) + ap(inc, 1)",
    "fn f(xs) { head(xs) } let head = 5; fn ap(g, x) { g(x) } ap(f, [head])",
    "let f = 5; fn f(y) { y + 1 } fn ap(g, x) { g(x) } ap(f, 1)",
    "fn ev(n) { if n == 0 { 1 } else { od(n - 1) } } fn od(n) { if n == 0 { 0 } else { ev(n - 1) } } fn ap(g, x) { g(x) } let k = 0; fn ev(n) { n + 5 } ap(od, 3) + ev(1)",
    "fn f(xs) { head(xs) } fn ap(g, x) { g(x) } let mut head = 5; head = head + 1; ap(f, [head])",
    "fn f(xs) { head(xs) } let head = 5; fn ap(g, x) { g(x) } ap(|head| head + 1, 2) + ap(f, [head])",
    "let a = 1; let a = a + 1; fn ap(g, x) { g(x) } ap(|y| y + a, 1)",
    "fn f(x) { x + 1 } fn h(x) { f(x) } fn ap(g, x) { g(x) } let k = 0; fn f(n) { if n == 0 { 0 } else { f(n - 1) + 2 } } ap(f, 3) + ap(h, 1)",
    "fn od(n) { n * 30 } fn ap(g, x) { g(x) } let k = od(1); fn ev(n) { if n == 0 { 1 } else { od(n - 1) } } fn od(n) { if n == 0 { 0 } else { ev(n - 1) } } ap(ev, 4) + k",
    "fn ap(g, x) { g(x) } fn m(xs) { head(xs) } let k = 0; fn head(x) { x + 10 } fn h(y) { let head = |z| z * 2; head(y) } h(5) + m([1]) + head(0) + ap(|w| w + 1, 0)",
    "let nil = 3; let g = |x| x + nil; g(1)",
    "fn f(x) { let nil = 5; let g = |y| y + nil; g(x) } f(1)",
    "fn k(nil) { let g = |y| y + nil; g(1) } k(3)",
    "let g = |nil| { let h = |y| y + nil; h(1) }; g(3)",
    "let nil = 3; let g = |x| { let h = |y| y + nil; h(x) }; g(1)",
    "let nil = 2; let mut s = 0; for i in 0..3 { let f = |x| x + nil; s = s + f(i); } s",
    "fn ap(g, x) { g(x) } let (a, b) = (1, 2); let (c, d) = (a + 10, b); ap(|y| y + c, d)",
    "fn enc(c) { code(c) } fn ap(g, x) { g(x) } let k = 0; fn code(x) { x + 1 } int(ap(enc, char(3))) + code(1)",
];

const CAPTURE_FAULT_DEMOS: &[&str] = &[
    // The builtin `head` of `tail([1])`, the empty list.
    "fn first(xs) { head(xs) } fn ap(g, x) { g(x) } let k = 0; fn head(x) { x + 1 } ap(first, tail([1]))",
];

const CAPTURE_TM_ONLY_DEMOS: &[&str] = &[
    // `ap(n)` calls `fn n`, while `g` reads the mutable `n`.
    "let mut n = 0; let g = |x| x + n; fn n(z) { z + 1 } fn ap(h) { h(0) } ap(n) + g(5)",
];

const CAPTURE_BOX_DEMOS: &[&str] = &[
    // A closure made inside another reads the box the outer one captured.
    "fn ap(f, x) { f(x) } let mut n = 1; let mk = |x| |y| x + y + n; n = 5; ap(mk(1), 2)",
    // A closure calls a captured mutable named like a builtin function, at the root or in a `fn`, and from a
    // closure made inside another: the call is the mutable's function, not the builtin. The last, under a name
    // no builtin has.
    "fn ap(f, x) { f(x) } let mut head = |x| x + 1; let g = |y| head(y); ap(g, 1)",
    "fn ap(f, x) { f(x) } let mut tail = |x| x + 1; let g = |y| tail(y); ap(g, 1)",
    "fn ap(f, x) { f(x) } let mut cons = |a, b| a + b; let g = |y| cons(y, 1); ap(g, 1)",
    "fn ap(f, x) { f(x) } let mut is_empty = |x| x + 1; let g = |y| is_empty(y); ap(g, 1)",
    "fn ap(f, x) { f(x) } fn k(z) { let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) } k(1)",
    "fn ap(f, x) { f(x) } let mut head = |z| z + 1; let mk = |x| |y| head(y) + x; ap(mk(1), 2)",
    "fn ap(f, x) { f(x) } let mut h = |x| x + 1; let g = |y| h(y); ap(g, 1)",
    // A closure reads a captured mutable named like a builtin, `nil` included, at the root or in a `fn`.
    "let mut head = 5; let g = |x| x + head; head = 6; g(1)",
    "let mut nil = 5; let g = |x| x + nil; nil = 6; g(1)",
    "fn k(z) { let mut nil = z; let g = |x| x + nil; nil = nil + 1; g(1) } k(5)",
    // Outside the mutable's scope, in another `fn` or before its `let`, the name is still the builtin.
    "fn ap(f, x) { f(x) } fn m(xs) { head(xs) } fn k(z) { let mut head = 5; let g = |x| x + head; head = 6; ap(g, z) } m([1]) + k(1)",
    "fn ap(f, x) { f(x) } fn m(xs) { head(xs) } fn k(z) { let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) } m([1]) + k(1)",
    "fn ap(f, x) { f(x) } fn k(z) { let r = head([z]); let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) + r } k(1)",
];

const CAPTURE_REFUSED_DEMOS: &[&str] = &[
    // A nested `fn` reads a parameter named `nil` that a later `let` rebinds where the `fn` is called.
    "fn p(nil) { fn g(x) { x + nil } let nil = 100; g(1) } p(3)",
    // A nested `fn` writes a parameter named `nil`, whose box handle would have to stand in for the parameter.
    "fn p(nil) { fn bump() { nil = nil + 1; nil } bump() } p(3)",
];

const CAPTURE_LITERAL_DEMOS: &[&str] = &[
    "let nil = 3; is_empty(tail([7]))",
    "let nil = 3; fn f(x) { head([x]) } f(4) + nil == 7",
    "fn cons(a, b) { a + b } cons(1, 2) == 3 && head(tail([1, 2])) == 2",
    "fn ap(f, x) { f(x) } fn cons(a, b) { a + b + 1 } ap(|x| head([x, 5]), 1) == 1",
    "let nil = 5; is_empty(tail(tail(chars(\"\\n\\n\"))))",
    "fn cons(a, b) { b } code(head(chars(\"\\n\"))) == 10",
    "fn nil(x) { x } fn ap(g, x) { g(x) } is_empty(tail([1])) && ap(nil, 2) == 2",
    "let nil = 3; let g = |x| [x]; is_empty(tail(g(nil)))",
    "let mut nil = 0; let mut xs = [nil]; for i in 0..2 { nil = nil + 1; xs = cons(nil, xs); } head(xs) == 2 && is_empty(tail(tail(tail(xs))))",
    "fn cons(a, b) { b } [1, 2] == [1, 2] && [1] != [2]",
    "fn ap(f, x) { f(x) } fn k(z) { let mut nil = z; nil = nil + 1; nil } ap(|y| head([y]), 1) + k(1) == 3",
];

/// **A CAPTURE DEMO ENDS WITH THE REFERENCE'S VALUE**: `value`, from the scout's end and the cursor's, in both
/// listings. The stepper interprets the CLIF rather than running the JIT's machine code, so the native oracle's run
/// of these demos does not cover it.
#[test]
fn a_capture_demo_ends_with_the_references_value() {
    for src in CAPTURE_DEMOS.iter().chain(CAPTURE_TM_ONLY_DEMOS).chain(CAPTURE_BOX_DEMOS) {
        assert_ends_with_the_references_value(src);
    }
}

/// `src` ends with the reference's value, from the scout's end and the cursor's, in both listings.
fn assert_ends_with_the_references_value(src: &str) {
    let ty = result_type(&parse(src).0.unwrap()).unwrap();
    let want = Decoded::Value { text: format_value_capped(&run(src).unwrap(), &ty, usize::MAX).unwrap() };
    for listing in LISTINGS {
        let mut scouted = leg(src, ty.clone(), DEFAULT_CAPS, listing);
        assert!(scouted.find_end(u64::MAX));
        assert_eq!(scouted.value(), want, "{}: the scout's end of {src}", listing.name());
        let mut stepped = leg(src, ty.clone(), DEFAULT_CAPS, listing);
        step_to_stop(&mut stepped);
        assert_eq!(stepped.value(), want, "{}: the cursor's end of {src}", listing.name());
    }
}

/// The fault demo ends in the reference's fault, from the scout's end and the cursor's, in both listings: its
/// `head` is the builtin, so a stepper that called the user's `head` would end with a value instead.
#[test]
fn a_capture_fault_demo_faults_as_the_reference_does() {
    for src in CAPTURE_FAULT_DEMOS {
        let Err(RunError::Runtime(fault)) = run(src) else { panic!("the reference must fault on {src}") };
        let ty = result_type(&parse(src).0.unwrap()).unwrap();
        for listing in LISTINGS {
            let mut scouted = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            assert!(scouted.find_end(u64::MAX));
            let mut stepped = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            step_to_stop(&mut stepped);
            for (end, value) in [("scout", scouted.value()), ("cursor", stepped.value())] {
                assert!(
                    matches!(&value, Decoded::Fault { message } if message.starts_with(&fault.message)),
                    "{}: the {end}'s end of {src} is {value:?}, not the reference's {:?}",
                    listing.name(),
                    fault.message
                );
            }
        }
    }
}

/// The refused demos do not lower, so no leg is built for them: the page shows the lowering's sentence, not a run
/// that read the empty list for `nil`.
#[test]
fn a_refused_capture_demo_builds_no_leg() {
    for src in CAPTURE_REFUSED_DEMOS {
        let Err(e) = lower_program(&desugar(&parse(src).0.unwrap())) else { panic!("{src} lowered") };
        assert!(!decline_reason(&e).is_empty(), "{src}: no sentence");
    }
}

/// Root `let`s functions read and cyclic higher-order call graphs, copies of `redextape-core`'s
/// `three_way_oracle.rs` `ROOT_LET_AND_HO_CYCLE_DEMOS`, `ROOT_LET_WIDE_DEMOS` and `ROOT_LET_MUT_DEMOS`, kept equal
/// to them by that file's `root_let_and_ho_cycle_demos_stay_synced_with_every_copy`.
const ROOT_LET_AND_HO_CYCLE_DEMOS: &[&str] = &[
    "let base = 10; fn f(x) { x + base } f(5)",
    "let a = 1; fn f(x) { x + a } let b = 2; fn g(x) { f(x) + b } g(3)",
    "let n = 1; fn f(x) { x + n } fn g(n) { f(n) } g(5)",
    "let base = 10; fn a(n) { if n == 0 { base } else { b(n - 1) } } fn b(n) { if n == 0 { 0 } else { a(n - 1) } } b(1)",
    "let n = 5; fn f(x) { x + n } fn ap(g, x) { g(x) } f(1) + ap(f, 1)",
    "let k = 2; let add = |x| x + k; fn apply_add(y) { add(y) } apply_add(5)",
    "let nil = 3; fn f(x) { nil + x } f(1)",
    "let nil = 3; fn f(x) { let g = |y| y + nil; g(x) } f(1)",
    "fn ap(head, x) { head(x) } fn mk(x) { [x, x] } fn nil(xs) { if is_empty(xs) { 5 } else { ap(nil, tail(xs)) } } nil(mk(1))",
    "[1, 2].map(|x| [3, 4].map(|y| x * y).sum()).sum()",
    "fn inc(x) { x + 1 } fn t(g) { g(3) } fn ap(h, y) { h(y) } t(inc) + ap(t, inc)",
    "fn add(a, b) { a + b } fn inc(x) { x + 1 } fn f(g) { g(1, 2) } fn h(p, q) { p(q) } fn ap1(k, x) { k(x) } fn ap2(k, a, b) { k(a, b) } f(add) + h(inc, 5) + ap1(f, add) + ap2(h, inc, 5)",
    "fn p(n, d) { fn go(k) { if k == 0 { d } else { p(k - 1, d) + 1 } } go(n) } p(3, 5)",
];

const ROOT_LET_WIDE_DEMOS: &[&str] =
    &["let n = 1; fn f(x) { x + n } let n = 100; f(5)", "let n = 1; fn f(x) { x + n } { let n = 100; f(5) }"];

const ROOT_LET_MUT_DEMOS: &[&str] = &[
    "let mut nil = 3; fn f(x) { nil + x } f(1)",
    "let mut c = 0; fn inc(x) { c = c + x; c } inc(2) + inc(3) + c",
    "let mut c = 0; fn inc(x) { c = c + x; c } fn g(c) { c * 2 } inc(5) + g(3)",
    "let mut x = 0; while x < 3 { x = x + 1; } fn f(y) { y + x } f(1)",
    "let mut x = 0; fn set(v) { x = v; v } fn ap(g, v) { g(v) } ap(set, 5); x",
];

/// Each root `let` and cycle demo ends with the reference's value, for the reason
/// `a_capture_demo_ends_with_the_references_value` gives.
#[test]
fn a_root_let_or_cycle_demo_ends_with_the_references_value() {
    for src in ROOT_LET_AND_HO_CYCLE_DEMOS.iter().chain(ROOT_LET_WIDE_DEMOS).chain(ROOT_LET_MUT_DEMOS) {
        assert_ends_with_the_references_value(src);
    }
}

/// Each literal demo ends `true`, from the scout's end and the cursor's, in both listings: pinned to `true` for the
/// reason `three_way_oracle.rs`' `CAPTURE_LITERAL_DEMOS` gives.
#[test]
fn a_capture_literal_demo_ends_true() {
    let want = Decoded::Value { text: "true".to_string() };
    for src in CAPTURE_LITERAL_DEMOS {
        for listing in LISTINGS {
            let mut scouted = leg(src, Ty::Bool, DEFAULT_CAPS, listing);
            assert!(scouted.find_end(u64::MAX));
            assert_eq!(scouted.value(), want, "{}: the scout's end of {src}", listing.name());
            let mut stepped = leg(src, Ty::Bool, DEFAULT_CAPS, listing);
            step_to_stop(&mut stepped);
            assert_eq!(stepped.value(), want, "{}: the cursor's end of {src}", listing.name());
        }
    }
}

/// Copies of `redextape-core`'s `three_way_oracle.rs` `STDLIB_DEMOS` and `STDLIB_FAULT_DEMOS`, kept equal to them by
/// that file's `stdlib_demos_stay_synced_with_every_copy`.
const STDLIB_DEMOS: &[&str] = &[
    "[3, 1, 2].map(|x| x + 1) == [4, 2, 3]",
    "(1..6).filter(|x| x > 2).map(|x| x * x).sum() == 50",
    "(1..=4).fold(0, |acc, x| acc + x) == 10",
    "[1, 2, 3].reverse() == [3, 2, 1]",
    "[1, 2].append([3]) == [1, 2, 3]",
    "(4..2, 3..=2, 2..=2) == ([], [], [2])",
    "fn total(xss) { xss.map(|xs| xs.sum()).sum() } total([[1, 2], [3]]) == 6",
    "[1, 2, 3].zip([true, false]) == [(1, true), (2, false)]",
    "let mut s = 0; for i in (0..3) { s = s + i; } s == 3",
    "fn len(xs) { 42 } [1, 2].len() == 42",
    "let n = [1].map(|x| x).len(); fn len(xs) -> Nat { 40 } n + [5].len() == 41",
    "let k = 0; fn head(x) { x + 10 } [1, 2].map(|x| x * 10) == [10, 20]",
    "fn rev<T>(xs: List<T>) -> List<T> { xs.reverse() } let ys: List<Nat> = rev(1..=3); let mut s = 0; for i in (0..=3) { if i == 1 { continue; } s += i; } match ys { [h, t @ ..] => h + t.sum() + s == 11, [] => false }",
];

const STDLIB_FAULT_DEMOS: &[&str] = &["[0, 1].map(|x| head(0..x))"];

/// Each stdlib demo ends `true`, from the scout's end and the cursor's, in both listings: the library's functions
/// are spliced in ahead of the program, so the stepper walks them as it walks the program's own.
#[test]
fn a_stdlib_demo_ends_true() {
    let want = Decoded::Value { text: "true".to_string() };
    for src in STDLIB_DEMOS {
        let ty = result_type(&parse(src).0.unwrap()).unwrap();
        for listing in LISTINGS {
            let mut scouted = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            assert!(scouted.find_end(u64::MAX));
            assert_eq!(scouted.value(), want, "{}: the scout's end of {src}", listing.name());
            let mut stepped = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            step_to_stop(&mut stepped);
            assert_eq!(stepped.value(), want, "{}: the cursor's end of {src}", listing.name());
        }
    }
}

/// The fault demo ends in the reference's fault, raised inside the library's `map`, from both ends in both listings.
#[test]
fn a_stdlib_fault_demo_faults_as_the_reference_does() {
    for src in STDLIB_FAULT_DEMOS {
        let Err(RunError::Runtime(fault)) = run(src) else { panic!("the reference must fault on {src}") };
        let ty = result_type(&parse(src).0.unwrap()).unwrap();
        for listing in LISTINGS {
            let mut scouted = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            assert!(scouted.find_end(u64::MAX));
            let mut stepped = leg(src, ty.clone(), DEFAULT_CAPS, listing);
            step_to_stop(&mut stepped);
            for (end, value) in [("scout", scouted.value()), ("cursor", stepped.value())] {
                assert!(
                    matches!(&value, Decoded::Fault { message } if message.starts_with(&fault.message)),
                    "{}: the {end}'s end of {src} is {value:?}, not the reference's {:?}",
                    listing.name(),
                    fault.message
                );
            }
        }
    }
}
