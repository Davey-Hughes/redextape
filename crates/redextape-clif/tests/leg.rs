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
use redextape_core::parser::parse;
use redextape_core::run;
use redextape_core::tm::{Caps, DEFAULT_CAPS, Instr, LowerError, Program};
use redextape_core::trace::RxmCap;
use redextape_core::ty::Ty;
use redextape_core::typeck::result_type;
use redextape_core::value::format_value_capped;
use redextape_native::Listing;
use redextape_native::measure::CORPUS;
use redextape_wire::{Decoded, RunStatus};

const LISTINGS: [Listing; 2] = [Listing::AsBuilt, Listing::Optimised];
const WINDOW: ClifWindow = ClifWindow { values: 0, frames: 0, cells: 0, boxes: 0, result: 0 };
const FACT: &str = include_str!("../../../web/src/examples/fact.rxt");

/// The leg of `src`, a λ program typed `ty`, under `caps`, built as `listing`.
fn leg(src: &str, ty: Ty, caps: Caps, listing: Listing) -> ClifLeg {
    let input = ClifInput { program: program_of(src, src), ty, caps };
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
    for (listing, steps) in [(Listing::AsBuilt, 189), (Listing::Optimised, 131)] {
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
    for (listing, steps) in [(Listing::AsBuilt, 189), (Listing::Optimised, 131)] {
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
    assert_eq!(step_to_stop(&mut paused), 1205);
    assert_eq!(
        paused.status(),
        ClifStatus { run: RunStatus::Capped, cap: Some(RxmCap::Steps), total_steps: Some(1205) },
        "the cursor's pause"
    );
}

/// The length and the value the cursor found outlast a rewind, so a worker that never sends the scout ahead
/// does not lose them.
#[test]
fn a_rewind_keeps_the_length_the_cursor_found() {
    for (listing, steps) in [(Listing::AsBuilt, 189), (Listing::Optimised, 131)] {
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

/// A pause the cursor reaches under the input's caps stays the run's length once a raise has carried the
/// cursor past it and a rewind has brought it back.
#[test]
fn a_pause_before_any_raise_is_kept() {
    let mut leg = leg(loop_src(), Ty::Nat, TIGHT, Listing::AsBuilt);
    assert_eq!(step_to_stop(&mut leg), 1205, "the cursor's pause");
    assert_eq!(leg.status().total_steps, Some(1205), "the cursor's pause");
    leg.raise_cap(40);
    let further = step_to_stop(&mut leg);
    assert!(further > 1205, "the next stop, {further}, is past the first");
    assert_eq!(leg.status().total_steps, Some(further), "past the pause the total is the cursor's");
    leg.rewind();
    assert_eq!(leg.status().total_steps, Some(1205), "rewound, the pause under the input's caps");
}

/// A cursor raised before it stops can go where the input's caps do not take the run, so its stop is not
/// kept as the run's length; rewound, its stop under the input's caps is.
#[test]
fn a_raised_end_is_not_the_runs_length() {
    let mut leg = leg(loop_src(), Ty::Nat, TIGHT, Listing::AsBuilt);
    leg.raise_cap(40);
    let raised = step_to_stop(&mut leg);
    assert!(raised > 1205, "the raised stop, {raised}, is past the input's");
    leg.rewind();
    assert_eq!(leg.status().total_steps, None, "rewound, the raised stop is not the run's");
    assert_eq!(step_to_stop(&mut leg), 1205, "a rewound cursor runs under the input's caps");
    assert_eq!(leg.status().total_steps, Some(1205), "the stop under the input's caps");
}

/// A program the leg cannot build is refused with a sentence a page can show after its own words.
#[test]
fn a_build_failure_is_a_sentence() {
    let program = Program { code: vec![Instr::Call("missing".into()), Instr::Halt], labels: vec![] };
    let input = ClifInput { program, ty: Ty::Nat, caps: DEFAULT_CAPS };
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
    for i in 0..189 {
        assert!(leg.step(), "step {i}");
    }
    assert!(!leg.step(), "the 190th step");
    assert_eq!(leg.status().run, RunStatus::Ended);
    assert_eq!(leg.value(), Decoded::Value { text: "24".to_string() });
    assert_eq!(leg.state(WINDOW).step, 189);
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

#[test]
fn a_word_past_two_to_the_53_decodes() {
    let mut leg = leg("18446744073709551615 + 1", Ty::Nat, DEFAULT_CAPS, Listing::AsBuilt);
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
    "if \"1\" == \"1\" { [1] == [2] } else { true }",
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
    assert_eq!(leg.status().total_steps, Some(1205), "the scout's stop");
    assert_eq!(step_to_stop(&mut leg), 1205, "the cursor's stop");
    assert_eq!(leg.status(), ClifStatus { run: RunStatus::Capped, cap: Some(RxmCap::Steps), total_steps: Some(1205) });
    assert_eq!(leg.value(), Decoded::Unfinished, "a capped scout defers to the cursor, which is paused");
    leg.raise_cap(40);
    assert_eq!(leg.status().run, RunStatus::Running, "a raised step cap resumes a steps pause");
    let further = step_to_stop(&mut leg);
    assert!(further > 1205, "the next stop, {further}, is past the first");
    assert_eq!(leg.status().total_steps, Some(further), "past the scout's stop the total is the cursor's");
    leg.rewind();
    assert_eq!(step_to_stop(&mut leg), 1205, "a rewound cursor runs under the input's caps");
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
