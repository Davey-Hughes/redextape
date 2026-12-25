// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here, as in `redextape-clif`'s tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
//! The stepper against the JIT at the same caps: over the snapshot corpus and random programs, a run ends with
//! the JIT's value and heap, its fault text, or a stop at a cap where it stops.

// Each test target uses its own part of the shared helpers.
#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;
use std::rc::Rc;

use common::{
    TIGHT, agrees, built, corpus, corpus_program, every_form, faulting, forms_run, module_of, program_of, run_to_end,
    short, signed_faults, signed_programs, stepper, unsigned_programs,
};
use proptest::prelude::*;
use redextape_core::core::BinOp;
use redextape_core::desugar::desugar;
use redextape_core::parser::parse;
use redextape_core::tm::{Caps, DEFAULT_CAPS, Instr, Program, Reg, RxmRun, lower_program, run_rxm};
use redextape_core::trace::RxmCap;
use redextape_llvm::{LlvmEnd, LlvmWindow, Stepper};
use redextape_native::{
    Intrinsic, LlBlockKind, LlInst, LlOperand, LlPart, LlPred, NativeRun, OptLevel, RtFn, jit, llvm_text,
};
use redextape_test_support::{arb_expr_below, nat_program};

// The programs `TIGHT` stops at each cap.
const HEAP_CAPPED: [&str; 12] = [
    "example-box-span",
    "example-count-passing",
    "example-first-big",
    "example-map-fold",
    "example-rect-move",
    "example-run-lengths",
    "example-shapes",
    "first-order-24",
    "first-order-25",
    "first-order-26",
    "first-order-37",
    "measure-box30000",
];
const STACK_CAPPED: [&str; 7] = [
    "beyond-field-width-02",
    "example-fact-12",
    "example-is-even",
    "first-order-36",
    "measure-list30000",
    "measure-map30000",
    "measure-sum30000",
];
const STEPS_CAPPED: [&str; 1] = ["measure-loop1000000"];

/// What `compare` saw.
struct Tally {
    /// The JIT's ends: how many `Ran`, `Fault` and `HitCap`.
    jit: [usize; 3],
    /// The programs the stepper stopped at a cap, with the cap, in key order.
    capped: Vec<(RxmCap, String)>,
}

impl Tally {
    /// The programs the stepper stopped at `cap`.
    fn capped_at(&self, cap: RxmCap) -> Vec<&str> {
        self.capped.iter().filter(|(c, _)| *c == cap).map(|(_, key)| key.as_str()).collect()
    }
}

/// Every corpus program `keep` selects, run by the JIT and stepped under `caps`; fails naming each run that
/// does not end where the JIT's does.
fn compare(caps: Caps, keep: impl Fn(&str) -> bool) -> Tally {
    let mut tally = Tally { jit: [0; 3], capped: Vec::new() };
    let mut disagreeing = Vec::new();
    for (key, prog) in corpus().into_iter().filter(|(key, _)| keep(key)) {
        let jit = jit::compile_and_run(&prog, caps, OptLevel::O0);
        match jit {
            NativeRun::Ran(_) => tally.jit[0] += 1,
            NativeRun::Fault(_) => tally.jit[1] += 1,
            NativeRun::HitCap => tally.jit[2] += 1,
            NativeRun::LowerError(_) => {}
        }
        let (end, _) = run_to_end(&prog, caps);
        if !agrees(&end, &jit) {
            disagreeing.push(format!("{key}: {}; the JIT {}", short(&end), short(&jit)));
        }
        if let LlvmEnd::Capped(cap) = end {
            tally.capped.push((cap, key));
        }
    }
    assert!(disagreeing.is_empty(), "{} runs disagree:\n  {}", disagreeing.len(), disagreeing.join("\n  "));
    tally
}

/// The corpus is read from the snapshots' headers, so each program must build the module its file records.
#[test]
fn the_corpus_is_the_snapshot_corpus() {
    let corpus = corpus();
    assert_eq!(corpus.len(), 81);
    for (key, prog) in &corpus {
        assert_eq!(module_of(prog).text(), built(key), "{key}");
    }
}

#[test]
fn the_stepper_ends_where_the_jit_does_at_tight_caps() {
    let tally = compare(TIGHT, |_| true);
    assert_eq!(tally.jit, [59, 2, 20], "the JIT's Ran, Fault and HitCap");
    assert_eq!(tally.capped_at(RxmCap::Heap), HEAP_CAPPED);
    assert_eq!(tally.capped_at(RxmCap::Stack), STACK_CAPPED);
    assert_eq!(tally.capped_at(RxmCap::Steps), STEPS_CAPPED);
}

#[test]
fn the_stepper_ends_where_the_jit_does_at_default_caps() {
    let tally = compare(DEFAULT_CAPS, |key| !key.starts_with("measure-"));
    assert_eq!(tally.jit, [74, 2, 0], "the JIT's Ran, Fault and HitCap");
}

/// `measure-box30000` among them, whose frames clif's stepper cannot hold under the same `caps.mem`.
#[test]
#[ignore = "slow tier: steps tens of millions of LLVM instructions; run via scripts/check-slow.sh"]
fn the_measure_programs_end_where_the_jit_does_at_default_caps() {
    let tally = compare(DEFAULT_CAPS, |key| key.starts_with("measure-"));
    assert_eq!(tally.jit, [5, 0, 0], "the JIT's Ran, Fault and HitCap");
}

// The native oracle's random programs, on `Int` and on `Nat`, filtered as
// `native_agrees_with_reference_and_rxm_on_random_programs` filters them.
proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    #[test]
    fn the_stepper_ends_where_the_jit_does_on_random_programs(src in arb_expr_below(1000)) {
        for src in [nat_program(&src), src] {
            let (ast, ds) = parse(&src);
            prop_assume!(ds.is_empty());
            let prog = lower_program(&desugar(&ast.unwrap())).unwrap();
            let jit = jit::compile_and_run(&prog, DEFAULT_CAPS, OptLevel::O0);
            let (end, _) = run_to_end(&prog, DEFAULT_CAPS);
            prop_assert!(agrees(&end, &jit), "{}: {}; the JIT {}", src, short(&end), short(&jit));
        }
    }
}

#[test]
fn steps_count_every_instruction() {
    for (key, want, result) in [("example-sum-to", 305, 15), ("example-fact", 388, 24), ("example-arithmetic", 23, 42)]
    {
        let mut stepper = stepper(&corpus_program(key), DEFAULT_CAPS);
        assert_eq!(stepper.run(20), 20, "{key}: a budget");
        assert_eq!(stepper.status(), None, "{key}");
        assert_eq!(stepper.run(10_000), want - 20, "{key}: the rest");
        assert_eq!(stepper.steps_taken(), want, "{key}");
        let end = stepper.status().unwrap().clone();
        assert!(matches!(&end, LlvmEnd::Ran(outcome) if outcome.result == result), "{key}: {}", short(&end));
        assert!(!stepper.step(), "{key}: a step after the end");
        assert_eq!((stepper.steps_taken(), stepper.status()), (want, Some(&end)), "{key}: after the end");
    }
}

/// Every unsigned operator at the bounds a word can pass ends as `run_rxm` ends it: `Add` and `Mul` saturate, `Sub`
/// stops at 0, and a comparison reads a word past `i64::MAX` as the larger.
#[test]
fn unsigned_operators_agree_with_rxm_at_the_bounds() {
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
    let words = [1, 2, 7, 1 << 63, u64::MAX];
    for op in ops {
        for (x, y) in words.into_iter().flat_map(|x| words.map(|y| (x, y))) {
            let (l0, l1) = (Reg::Loc(0), Reg::Loc(1));
            let code = vec![Instr::Li(l0, x), Instr::Li(l1, y), Instr::Bin(op, Reg::Rr, l0, l1), Instr::Halt];
            let prog = Program { code, labels: vec![] };
            let RxmRun::Ran(want) = run_rxm(&prog, DEFAULT_CAPS) else { panic!("{x} {op:?} {y}: expected rxm Ran") };
            assert_eq!(run_to_end(&prog, DEFAULT_CAPS).0, LlvmEnd::Ran(want), "{x} {op:?} {y}");
        }
    }
}

/// `head(nil)` and `tail(nil)` fault at the call lowered from pc 1, and main returns from pc 2.
#[test]
fn a_fault_ends_with_the_pc_of_the_call_that_faulted() {
    for (key, why) in [("fault-00", "head of empty list"), ("fault-01", "tail of empty list")] {
        let (end, _) = run_to_end(&corpus_program(key), DEFAULT_CAPS);
        assert_eq!(end, LlvmEnd::Fault { pc: Some(1), why: why.to_string() }, "{key}");
    }
}

/// Every call that can fault is followed by a guard, or stands in a `trap` block, that sends the run to the exit,
/// so once it faults nothing after it runs: a program with an instruction after the faulting one takes the steps
/// of the program that halts right there. The end cannot show this, since a fault is latched at its call.
#[test]
fn every_faulting_instruction_ends_at_its_call() {
    let rr = Reg::Rr;
    let cases = faulting();
    assert_eq!(cases.len(), 16);
    for (name, setup, faulting) in cases {
        let program = |after: &[Instr]| {
            let mut code = setup.clone();
            code.push(faulting.clone());
            code.extend_from_slice(after);
            code.push(Instr::Halt);
            Program { code, labels: vec![] }
        };
        let (stop, more) = (program(&[]), program(&[Instr::Bin(BinOp::Add, rr, rr, rr)]));
        let RxmRun::Fault(want) = run_rxm(&stop, DEFAULT_CAPS) else { panic!("precondition: {name} faults") };
        let at = u32::try_from(setup.len()).unwrap();
        let (stop_end, stop_steps) = run_to_end(&stop, DEFAULT_CAPS);
        assert_eq!(stop_end, LlvmEnd::Fault { pc: Some(at), why: want }, "{name}");
        let (more_end, more_steps) = run_to_end(&more, DEFAULT_CAPS);
        assert_eq!(more_end, stop_end, "{name}");
        assert_eq!(more_steps, stop_steps, "{name}: an instruction after the faulting call ran");
    }
}

/// Signed `.rxm` programs end as `run_rxm` ends them: arithmetic at the bounds, truncating division in each
/// quadrant, signed comparisons, conversions, and each fault with the pc of its instruction.
#[test]
fn signed_programs_agree_with_rxm() {
    for (name, prog) in signed_programs() {
        let RxmRun::Ran(want) = run_rxm(&prog, DEFAULT_CAPS) else {
            panic!("{name}: expected rxm Ran");
        };
        assert_eq!(run_to_end(&prog, DEFAULT_CAPS).0, LlvmEnd::Ran(want), "{name}");
    }

    let mut seen_faults = BTreeSet::new();
    for (name, fault_pc, prog) in signed_faults() {
        let RxmRun::Fault(why) = run_rxm(&prog, DEFAULT_CAPS) else {
            panic!("{name}: expected rxm Fault");
        };
        if name.starts_with("callee-trap-caller-continues-") {
            assert_eq!(why, "division by zero", "{name}: first callee fault must win");
        }
        seen_faults.insert(why.clone());
        assert_eq!(run_to_end(&prog, DEFAULT_CAPS).0, LlvmEnd::Fault { pc: Some(fault_pc), why }, "{name}");
    }
    assert_eq!(
        seen_faults.into_iter().collect::<Vec<_>>(),
        [
            "cannot convert a negative integer to a natural number",
            "division by zero",
            "integer overflow",
            "remainder by zero",
        ]
    );
}

/// Unsigned comparisons end as `run_rxm` ends them, over words a signed comparison would order the other way and
/// one equal pair.
#[test]
fn unsigned_comparisons_agree_with_rxm() {
    for (name, prog) in unsigned_programs() {
        let RxmRun::Ran(want) = run_rxm(&prog, DEFAULT_CAPS) else {
            panic!("{name}: expected rxm Ran");
        };
        assert_eq!(run_to_end(&prog, DEFAULT_CAPS).0, LlvmEnd::Ran(want), "{name}");
    }
}

/// Two subroutines called one after the other, each under a name LLVM quotes or numbers: a call runs the one it
/// names, which `run_rxm` finds by its label.
#[test]
fn a_call_runs_the_subroutine_it_names() {
    let rr = Reg::Rr;
    let names = ["rt_cons", "with space", "llvm.usub.sat.i64", "plain"];
    for (first, second) in names.into_iter().flat_map(|first| names.map(|second| (first, second))) {
        if first == second {
            continue;
        }
        let code = vec![
            Instr::Call(first.into()),
            Instr::Mov(Reg::Loc(0), rr),
            Instr::Call(second.into()),
            Instr::Bin(BinOp::Sub, rr, Reg::Loc(0), rr),
            Instr::Halt,
            Instr::Li(rr, 70),
            Instr::Ret,
            Instr::Li(rr, 7),
            Instr::Ret,
        ];
        let prog = Program { code, labels: vec![(first.into(), 5), (second.into(), 7)] };
        let RxmRun::Ran(want) = run_rxm(&prog, DEFAULT_CAPS) else { panic!("precondition: {first}, {second} runs") };
        assert_eq!(want.result, 63, "precondition: the two differ");
        assert_eq!(run_to_end(&prog, DEFAULT_CAPS).0, LlvmEnd::Ran(want), "{first}, {second}");
    }
}

/// The runs these tests hold to the JIT and to rxm execute every instruction form, comparison, intrinsic and
/// runtime call there is, so none of them is stepped by no test.
#[test]
fn every_form_is_run() {
    let mut programs = corpus();
    programs.retain(|(key, _)| !key.starts_with("measure-"));
    programs.extend(signed_programs());
    programs.extend(unsigned_programs());
    for (name, mut code, last) in faulting() {
        code.extend([last, Instr::Halt]);
        programs.push((name.to_string(), Program { code, labels: vec![] }));
    }
    let ran: BTreeSet<String> = programs.iter().flat_map(|(_, prog)| forms_run(prog)).collect();
    assert_eq!(ran, every_form());
}

/// A binary search finds a temporary while they are set in ascending order, the writer's. In a module that sets
/// them in another, each still reads as it was set, and none can be set twice.
#[test]
fn temporaries_set_out_of_order_are_still_found() {
    const X: u32 = 3;
    const Y: u32 = 4;
    const Z: u32 = 5;
    let set =
        |dst, n| LlInst::CallIntrinsic { dst, f: Intrinsic::UaddSat, x: LlOperand::Const(n), y: LlOperand::Const(0) };
    for (value, name, word) in [(X, "x", 10), (Y, "y", 20), (Z, "z", 30)] {
        let all = [set(Z, 30), set(X, 10), set(Y, 20)];
        let read = [&all[..], &[LlInst::Ret { value: LlOperand::Value(value) }]].concat();
        let end = run_instead_of_li(read);
        assert!(matches!(&end, LlvmEnd::Ran(outcome) if outcome.result == word), "%{name}: {}", short(&end));
        let again = [&all[..], &[set(value, 0)]].concat();
        assert_eq!(run_instead_of_li(again), LlvmEnd::Broken(format!("%{name} is set twice")));
    }
}

/// `code` as the body of a program's one `li`, whose block stands where the setup has made `%r0` and `%rr`, then
/// `ret i64 0`: the end of its run. `%x`, `%y` and `%z` are temporaries it can name, as `X`, `Y` and `Z`.
fn run_instead_of_li(code: Vec<LlInst>) -> LlvmEnd {
    let mut module = llvm_text(&program_of("rxm-li", "\tli\tr0, #7\n\thalt\n")).unwrap();
    let body = &mut module.functions[0].body;
    assert_eq!(body.values, ["r0", "rr", "rr.v"], "precondition: the temporaries X, Y and Z follow these");
    body.values.extend(["x", "y", "z"].map(String::from));
    let block = &mut body.blocks[1];
    assert_eq!((block.kind, block.pc), (LlBlockKind::Body, Some(0)), "precondition: the block of the li");
    block.insts = code;
    block.insts.push(LlInst::Ret { value: LlOperand::Const(0) });
    let mut stepper = Stepper::new(Rc::new(module), DEFAULT_CAPS, Vec::new());
    stepper.run(1000);
    // A view may read the run wherever it ends.
    let state = stepper.state(LlvmWindow { slots: 64, frames: 8, cells: 16, boxes: 16, result: 64 });
    assert_eq!((state.at, state.next), (stepper.at(), None));
    stepper.status().expect("the run ends").clone()
}

/// What no module the writer makes holds ends the run `Broken`, saying what is wrong, and never panics.
#[test]
fn an_impossible_instruction_ends_the_run_broken() {
    const R0: u32 = 0;
    const X: u32 = 3;
    const Y: u32 = 4;
    const Z: u32 = 5;
    let word = |n: i64| LlOperand::Const(n.cast_unsigned());
    let bit = || LlInst::Icmp { dst: X, pred: LlPred::Eq, x: word(0), y: word(0) };
    let pair = || LlInst::CallIntrinsic { dst: X, f: Intrinsic::SaddOverflow, x: word(1), y: word(1) };
    let store = |value| LlInst::Store { value, slot: R0 };
    let cases = [
        (vec![LlInst::Sdiv { dst: X, x: word(7), y: word(0) }], "sdiv of 7 by 0 is undefined"),
        (vec![LlInst::Srem { dst: X, x: word(7), y: word(0) }], "srem of 7 by 0 is undefined"),
        (
            vec![LlInst::Sdiv { dst: X, x: word(i64::MIN), y: word(-1) }],
            "sdiv of -9223372036854775808 by -1 is undefined",
        ),
        (
            vec![LlInst::Srem { dst: X, x: word(i64::MIN), y: word(-1) }],
            "srem of -9223372036854775808 by -1 is undefined",
        ),
        (vec![store(LlOperand::Value(X))], "%x is read before it is set"),
        (vec![store(LlOperand::Value(R0))], "%r0 is read before it is set"),
        (vec![store(LlOperand::Value(99))], "value 99 is read before it is set"),
        (vec![store(LlOperand::Param(1))], "%1 is no parameter of the setup"),
        (vec![LlInst::Load { dst: X, slot: Y }], "%y is no slot of this frame"),
        (vec![LlInst::Alloca { slot: R0 }], "%r0 is not the next slot to make"),
        (vec![bit(), bit()], "%x is set twice"),
        (vec![bit(), store(LlOperand::Value(X))], "%x is not a word"),
        (vec![pair(), LlInst::Zext { dst: Y, bit: X }], "%x is not an i1"),
        (vec![bit(), LlInst::Extract { dst: Y, pair: X, part: LlPart::Flag }], "%x is not a pair"),
        (vec![LlInst::Br { to: 99 }], "there is no block 99"),
        (vec![LlInst::Br { to: 0 }], "a branch goes back to prologue"),
        (vec![LlInst::CallSub { dst: Z, callee: 9, args: vec![] }], "the module has no function 9"),
        (vec![LlInst::CallSub { dst: Z, callee: 0, args: vec![word(1)] }], "\"$main\" takes 0 words, not 1"),
        (
            vec![LlInst::CallRt { dst: None, f: RtFn::Cons, args: vec![word(1), word(0)] }],
            "i0 does not call rt_cons with its signature",
        ),
    ];
    for (code, why) in cases {
        assert_eq!(run_instead_of_li(code.clone()), LlvmEnd::Broken(why.to_string()), "{code:?}");
    }
    let mut empty = llvm_text(&program_of("rxm-li", "\tli\tr0, #7\n\thalt\n")).unwrap();
    empty.functions[0].body.blocks[1].insts.clear();
    let mut stepper = Stepper::new(Rc::new(empty.clone()), DEFAULT_CAPS, Vec::new());
    stepper.run(1000);
    assert_eq!(stepper.status(), Some(&LlvmEnd::Broken("i0 ends with no branch or return".to_string())));
    empty.functions.clear();
    let mut stepper = Stepper::new(Rc::new(empty), DEFAULT_CAPS, Vec::new());
    assert!(!stepper.step());
    assert_eq!(stepper.status(), Some(&LlvmEnd::Broken("the module has no function 0".to_string())));
}
