// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
//! The stepper against the JIT at the same caps: over the snapshot corpus and random programs, in both
//! listings, a run ends with the JIT's value and heap, its fault text, or a stop at a cap where it stops.

mod common;

use common::{FRAME_MEMORY_LIST, TIGHT, agrees, corpus, listing_text, section, short, snapshot};
use cranelift_codegen::cursor::{Cursor, FuncCursor};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{AbiParam, Function, InstBuilder, Signature, TrapCode, UserFuncName};
use cranelift_codegen::isa::CallConv;
use proptest::prelude::*;
use redextape_clif::{ClifEnd, ClifWindow, Stepper};
use redextape_core::desugar::desugar;
use redextape_core::parser::parse;
use redextape_core::tm::{Caps, DEFAULT_CAPS, RxmOutcome, RxmRun, lower_program, parse_rxm, run_rxm};
use redextape_core::trace::{RxmCap, WordTag};
use redextape_core::viewmodel::RxmWord;
use redextape_native::{Listing, NativeRun, OptLevel, build_listing, jit};
use redextape_test_support::{arb_expr_below, nat_program};

const LISTINGS: [Listing; 2] = [Listing::AsBuilt, Listing::Optimized];

// The programs `TIGHT` stops at each cap, the same in both listings.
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

/// `funcs` stepped to their end under `caps`: the end, and the steps `run` reports.
fn run_to_end(funcs: &[Function], caps: Caps) -> (ClifEnd, u64) {
    let mut stepper = Stepper::new(funcs, caps);
    let steps = stepper.run(u64::MAX);
    assert_eq!(steps, stepper.steps_taken());
    (stepper.status().expect("run(u64::MAX) returns only at an end").clone(), steps)
}

/// What `compare` saw.
struct Tally {
    /// The JIT's ends: how many `Ran`, `Fault` and `HitCap`.
    jit: [usize; 3],
    /// Per listing, the programs the stepper stopped at a cap, with the cap, in key order.
    capped: [Vec<(RxmCap, String)>; 2],
}

impl Tally {
    /// The programs the stepper stopped at `cap` in listing `i`.
    fn capped_at(&self, i: usize, cap: RxmCap) -> Vec<&str> {
        self.capped[i].iter().filter(|(c, _)| *c == cap).map(|(_, key)| key.as_str()).collect()
    }
}

/// Every corpus program `keep` selects, run by the JIT and stepped in both listings under `caps`; fails
/// naming each run that does not end where the JIT's does.
fn compare(caps: Caps, keep: impl Fn(&str) -> bool) -> Tally {
    let mut tally = Tally { jit: [0; 3], capped: [Vec::new(), Vec::new()] };
    let mut disagreeing = Vec::new();
    for (key, prog) in corpus().into_iter().filter(|(key, _)| keep(key)) {
        let jit = jit::compile_and_run(&prog, caps, OptLevel::O0);
        match jit {
            NativeRun::Ran(_) => tally.jit[0] += 1,
            NativeRun::Fault(_) => tally.jit[1] += 1,
            NativeRun::HitCap => tally.jit[2] += 1,
            NativeRun::LowerError(_) => {}
        }
        for (i, listing) in LISTINGS.into_iter().enumerate() {
            let (end, _) = run_to_end(&build_listing(&prog, listing).unwrap(), caps);
            if !agrees(&end, &jit) {
                disagreeing.push(format!("{key} {}: {}; the JIT {}", listing.name(), short(&end), short(&jit)));
            }
            if let ClifEnd::Capped(cap) = end {
                tally.capped[i].push((cap, key.clone()));
            }
        }
    }
    assert!(disagreeing.is_empty(), "{} runs disagree:\n  {}", disagreeing.len(), disagreeing.join("\n  "));
    tally
}

/// The corpus is read from the snapshots' headers, so each program must build the listing its file records.
#[test]
fn the_corpus_is_the_snapshot_corpus() {
    let corpus = corpus();
    assert_eq!(corpus.len(), 81);
    for (key, prog) in &corpus {
        let built = listing_text(&build_listing(prog, Listing::AsBuilt).unwrap());
        assert_eq!(section(&snapshot(key), "built"), Some(built.as_str()), "{key}");
    }
}

#[test]
fn the_stepper_ends_where_the_jit_does_at_tight_caps() {
    let tally = compare(TIGHT, |_| true);
    assert_eq!(tally.jit, [59, 2, 20], "the JIT's Ran, Fault and HitCap");
    for (i, listing) in LISTINGS.into_iter().enumerate() {
        assert_eq!(tally.capped_at(i, RxmCap::Heap), HEAP_CAPPED, "{}", listing.name());
        assert_eq!(tally.capped_at(i, RxmCap::Stack), STACK_CAPPED, "{}", listing.name());
        assert_eq!(tally.capped_at(i, RxmCap::Steps), STEPS_CAPPED, "{}", listing.name());
    }
}

#[test]
fn the_stepper_ends_where_the_jit_does_at_default_caps() {
    let tally = compare(DEFAULT_CAPS, |key| !key.starts_with("measure-"));
    assert_eq!(tally.jit, [74, 2, 0], "the JIT's Ran, Fault and HitCap");
}

/// The measure programs end where the JIT's do at default caps, except those the frame-memory list names,
/// which stop at `caps.mem` in both listings.
#[test]
#[ignore = "slow tier: steps tens of millions of CLIF instructions; run via scripts/check-slow.sh"]
fn the_measure_programs_end_where_the_jit_does_at_default_caps() {
    let tally = compare(DEFAULT_CAPS, |key| key.starts_with("measure-") && !FRAME_MEMORY_LIST.contains(&key));
    assert_eq!(tally.jit, [4, 0, 0], "the JIT's Ran, Fault and HitCap");
    let corpus = corpus();
    for key in FRAME_MEMORY_LIST {
        let (_, prog) = corpus.iter().find(|(k, _)| k == key).unwrap();
        for listing in LISTINGS {
            let (end, _) = run_to_end(&build_listing(prog, listing).unwrap(), DEFAULT_CAPS);
            assert_eq!(end, ClifEnd::Capped(RxmCap::Mem), "{key} {}", listing.name());
        }
    }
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
            for listing in LISTINGS {
                let (end, _) = run_to_end(&build_listing(&prog, listing).unwrap(), DEFAULT_CAPS);
                prop_assert!(agrees(&end, &jit), "{} {}: {}; the JIT {}", src, listing.name(), short(&end), short(&jit));
            }
        }
    }
}

#[test]
fn a_trap_ends_the_run_with_its_name() {
    let mut sig = Signature::new(CallConv::SystemV);
    sig.params.push(AbiParam::new(I64));
    sig.returns.push(AbiParam::new(I64));
    let mut func = Function::with_name_signature(UserFuncName::user(0, 11), sig);
    let block = func.dfg.make_block();
    func.dfg.append_block_param(block, I64);
    let mut cursor = FuncCursor::new(&mut func);
    cursor.insert_block(block);
    cursor.ins().trap(TrapCode::INTEGER_OVERFLOW);
    let funcs = [func];
    let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
    assert!(!stepper.step());
    assert_eq!(stepper.status(), Some(&ClifEnd::Trap("user code: int_ovf".to_string())));
    assert_eq!(stepper.steps_taken(), 0);
    assert!(!stepper.step(), "a step after the end");
    assert_eq!(stepper.status(), Some(&ClifEnd::Trap("user code: int_ovf".to_string())));
}

/// `head(nil)` and `tail(nil)` fault at the call lowered from pc 1, and main returns from pc 2.
#[test]
fn a_fault_ends_with_the_pc_of_the_call_that_faulted() {
    let corpus = corpus();
    for (key, why) in [("fault-00", "head of empty list"), ("fault-01", "tail of empty list")] {
        let (_, prog) = corpus.iter().find(|(k, _)| k == key).unwrap();
        for listing in LISTINGS {
            let (end, _) = run_to_end(&build_listing(prog, listing).unwrap(), DEFAULT_CAPS);
            assert_eq!(end, ClifEnd::Fault { pc: Some(1), why: why.to_string() }, "{key} {}", listing.name());
        }
    }
}

/// `7 / 0` and `7 % 0` end at the `rt_div` or `rt_mod` call lowered from the `div` or `mod` at pc 2,
/// with the interpreter's text, as `head(nil)` does at its `rt_head`. The fault and its pc are latched at
/// the call and read when main returns, so they would be the same had the run gone on; the steps show
/// where it stopped, since an instruction after the call adds none.
#[test]
fn a_zero_divisor_ends_at_its_call() {
    use redextape_core::core::BinOp;
    use redextape_core::tm::{Instr, Program, Reg};
    let (l0, l1, rr) = (Reg::Loc(0), Reg::Loc(1), Reg::Rr);
    for (op, why) in [(BinOp::Div, "division by zero"), (BinOp::Mod, "remainder by zero")] {
        let program = |after: &[Instr]| {
            let mut code = vec![Instr::Li(l0, 7), Instr::Li(l1, 0), Instr::Bin(op, rr, l0, l1)];
            code.extend_from_slice(after);
            code.push(Instr::Halt);
            Program { code, labels: vec![] }
        };
        let (stop, more) = (program(&[]), program(&[Instr::Bin(BinOp::Add, rr, rr, rr)]));
        for listing in LISTINGS {
            let (end, steps) = run_to_end(&build_listing(&stop, listing).unwrap(), DEFAULT_CAPS);
            assert_eq!(end, ClifEnd::Fault { pc: Some(2), why: why.to_string() }, "{op:?} {}", listing.name());
            let (more_end, more_steps) = run_to_end(&build_listing(&more, listing).unwrap(), DEFAULT_CAPS);
            assert_eq!(more_end, end, "{op:?} {}", listing.name());
            assert_eq!(more_steps, steps, "{op:?} {}: an instruction after the faulting call ran", listing.name());
        }
    }
}

/// Every runtime call that can fault is followed by a guard that sends the run to the exit, so once it
/// faults nothing after it runs: a program with an instruction after the faulting one takes the steps of
/// the program that halts right there, and ends with the same fault. The JIT's end cannot show this:
/// once a fault is latched its runtime does nothing more (a faultable call answers 0, a guard diverts)
/// and the driver reads the latched text when main returns. The stepper's step count can.
#[test]
fn nothing_after_a_faulting_call_is_stepped() {
    use redextape_core::core::BinOp;
    use redextape_core::tm::{Instr, Program, Reg};
    let (l0, l1, rr) = (Reg::Loc(0), Reg::Loc(1), Reg::Rr);
    let cases = [
        ("head", vec![Instr::Nil(l0)], Instr::Head(rr, l0)),
        ("tail", vec![Instr::Nil(l0)], Instr::Tail(rr, l0)),
        ("box_get", vec![Instr::Li(l0, 0)], Instr::BoxGet(rr, l0)),
        ("box_set", vec![Instr::Li(l0, 0), Instr::Li(l1, 1)], Instr::BoxSet(l0, l1)),
        ("div", vec![Instr::Li(l0, 7), Instr::Li(l1, 0)], Instr::Bin(BinOp::Div, rr, l0, l1)),
        ("mod", vec![Instr::Li(l0, 7), Instr::Li(l1, 0)], Instr::Bin(BinOp::Mod, rr, l0, l1)),
        ("fail", vec![], Instr::Fail("boom".to_string())),
        ("iadd_ovf", vec![Instr::LiInt(l0, i64::MAX), Instr::LiInt(l1, 1)], Instr::Bin(BinOp::IAdd, rr, l0, l1)),
        ("isub_ovf", vec![Instr::LiInt(l0, i64::MIN), Instr::LiInt(l1, 1)], Instr::Bin(BinOp::ISub, rr, l0, l1)),
        ("imul_ovf", vec![Instr::LiInt(l0, i64::MIN), Instr::LiInt(l1, -1)], Instr::Bin(BinOp::IMul, rr, l0, l1)),
        ("idiv_zero", vec![Instr::LiInt(l0, 7), Instr::LiInt(l1, 0)], Instr::Bin(BinOp::IDiv, rr, l0, l1)),
        ("idiv_min", vec![Instr::LiInt(l0, i64::MIN), Instr::LiInt(l1, -1)], Instr::Bin(BinOp::IDiv, rr, l0, l1)),
        ("imod_zero", vec![Instr::LiInt(l0, 7), Instr::LiInt(l1, 0)], Instr::Bin(BinOp::IMod, rr, l0, l1)),
        ("imod_min", vec![Instr::LiInt(l0, i64::MIN), Instr::LiInt(l1, -1)], Instr::Bin(BinOp::IMod, rr, l0, l1)),
        ("n2i_ovf", vec![Instr::Li(l0, 1 << 63)], Instr::NatToInt(rr, l0)),
        ("i2n_neg", vec![Instr::LiInt(l0, -1)], Instr::IntToNat(rr, l0)),
    ];
    for (name, setup, faulting) in cases {
        let program = |after: &[Instr]| {
            let mut code = setup.clone();
            code.push(faulting.clone());
            code.extend_from_slice(after);
            code.push(Instr::Halt);
            Program { code, labels: vec![] }
        };
        let (stop, more) = (program(&[]), program(&[Instr::Bin(BinOp::Add, rr, rr, rr)]));
        for listing in LISTINGS {
            let (stop_end, stop_steps) = run_to_end(&build_listing(&stop, listing).unwrap(), DEFAULT_CAPS);
            let (more_end, more_steps) = run_to_end(&build_listing(&more, listing).unwrap(), DEFAULT_CAPS);
            assert!(
                matches!(stop_end, ClifEnd::Fault { .. }),
                "precondition: {name} {} faults: {stop_end:?}",
                listing.name()
            );
            assert_eq!(more_end, stop_end, "{name} {}", listing.name());
            assert_eq!(more_steps, stop_steps, "{name} {}: an instruction after the faulting call ran", listing.name());
        }
    }
}

/// `17 / 5` and `17 % 5` end `Ran` with 3 and 2: the stepper answers `rt_div` and `rt_mod` with the
/// runtime's own words, as the JIT's calls get them.
#[test]
fn a_nonzero_divisor_answers_the_quotient_and_the_remainder() {
    use redextape_core::core::BinOp;
    use redextape_core::tm::{Instr, Program, Reg};
    for (op, want) in [(BinOp::Div, 3), (BinOp::Mod, 2)] {
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 17),
                Instr::Li(Reg::Loc(1), 5),
                Instr::Bin(op, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        for listing in LISTINGS {
            let (end, _) = run_to_end(&build_listing(&prog, listing).unwrap(), DEFAULT_CAPS);
            assert!(matches!(end, ClifEnd::Ran(ref o) if o.result == want), "{op:?} {}: {end:?}", listing.name());
        }
    }
}

#[test]
fn steps_count_every_instruction() {
    let corpus = corpus();
    let cases = [
        ("example-sum-to", DEFAULT_CAPS, [183, 134]),
        ("example-fact", DEFAULT_CAPS, [185, 127]),
        ("measure-loop1000000", TIGHT, [1_123, 946]),
    ];
    for (key, caps, steps) in cases {
        let (_, prog) = corpus.iter().find(|(k, _)| k == key).unwrap();
        for (listing, want) in LISTINGS.into_iter().zip(steps) {
            let funcs = build_listing(prog, listing).unwrap();
            let mut stepper = Stepper::new(&funcs, caps);
            assert_eq!(stepper.run(100), 100, "{key} {}: a budget", listing.name());
            assert_eq!(stepper.status(), None, "{key} {}", listing.name());
            assert_eq!(stepper.run(10_000), want - 100, "{key} {}: the rest", listing.name());
            assert_eq!(stepper.steps_taken(), want, "{key} {}", listing.name());
            let end = stepper.status().unwrap();
            if key.starts_with("measure-") {
                assert_eq!(end, &ClifEnd::Capped(RxmCap::Steps), "{key} {}", listing.name());
            } else {
                assert!(matches!(end, ClifEnd::Ran(_)), "{key} {}: {}", listing.name(), short(end));
            }
            assert!(!stepper.step(), "{key} {}: a step after the end", listing.name());
            assert_eq!(stepper.steps_taken(), want, "{key} {}: after the end", listing.name());
        }
    }
}

/// Signed `.rxm` programs step identically to `run_rxm` in both `AsBuilt` and `Optimized`
/// listings (covering arithmetic, truncating div/mod quadrants, signed comparisons, conversions, and
/// all 4 `rt_trap` fault paths with exact `fault_pc`), while `redextape_clif::state` preserves raw
/// unsigned 64-bit word display (`WordTag::Value`).
#[test]
fn signed_rxm_programs_agree_with_rxm_and_keep_unsigned_clif_display() {
    let parse_ok = |name: &str, src: &str| {
        let (prog, ds) = parse_rxm(src);
        assert!(ds.is_empty(), "{name}: parse diagnostics {ds:?}");
        prog.unwrap()
    };

    let mut ran_cases: Vec<(String, String)> = vec![
        ("ili-zero".into(), "\tili\trr, #0\n\thalt\n".into()),
        ("ili-neg".into(), "\tili\trr, #-42\n\thalt\n".into()),
        ("ili-min".into(), format!("\tili\trr, #{}\n\thalt\n", i64::MIN)),
        ("ili-max".into(), format!("\tili\trr, #{}\n\thalt\n", i64::MAX)),
        (
            "min-plus-max".into(),
            format!("\tili\tr0, #{}\n\tili\tr1, #{}\n\tiadd\trr, r0, r1\n\thalt\n", i64::MIN, i64::MAX),
        ),
        ("min-sub-min".into(), format!("\tili\tr0, #{}\n\tisub\trr, r0, r0\n\thalt\n", i64::MIN)),
        ("min-mul-zero".into(), format!("\tili\tr0, #{}\n\tili\tr1, #0\n\timul\trr, r0, r1\n\thalt\n", i64::MIN)),
        ("min-mul-one".into(), format!("\tili\tr0, #{}\n\tili\tr1, #1\n\timul\trr, r0, r1\n\thalt\n", i64::MIN)),
        ("min-div-one".into(), format!("\tili\tr0, #{}\n\tili\tr1, #1\n\tidiv\trr, r0, r1\n\thalt\n", i64::MIN)),
        ("min-mod-one".into(), format!("\tili\tr0, #{}\n\tili\tr1, #1\n\timod\trr, r0, r1\n\thalt\n", i64::MIN)),
        (
            "sub-div-const-2".into(),
            "\tjmp\tmain\nf:\n\tili\tr0, #2\n\tidiv\trr, a0, r0\n\tret\nmain:\n\tili\ta0, #-7\n\tcall\tf\n\thalt\n"
                .into(),
        ),
        (
            "sub-div-const-max".into(),
            format!(
                "\tjmp\tmain\nf:\n\tili\tr0, #{}\n\tidiv\trr, a0, r0\n\tret\nmain:\n\tili\ta0, #{}\n\tcall\tf\n\thalt\n",
                i64::MAX,
                i64::MIN,
            ),
        ),
        (
            "sub-mod-const-max".into(),
            format!(
                "\tjmp\tmain\nf:\n\tili\tr0, #{}\n\timod\trr, a0, r0\n\tret\nmain:\n\tili\ta0, #{}\n\tcall\tf\n\thalt\n",
                i64::MAX,
                i64::MIN,
            ),
        ),
        (
            "sub-div-const-neg3".into(),
            "\tjmp\tmain\nf:\n\tili\tr0, #-3\n\tidiv\trr, a0, r0\n\tret\nmain:\n\tili\ta0, #-10\n\tcall\tf\n\thalt\n"
                .into(),
        ),
        (
            "sub-mod-const-neg3".into(),
            "\tjmp\tmain\nf:\n\tili\tr0, #-3\n\timod\trr, a0, r0\n\tret\nmain:\n\tili\ta0, #-10\n\tcall\tf\n\thalt\n"
                .into(),
        ),
    ];

    for (a, b) in [(7, 2), (7, -2), (-7, 2), (-7, -2), (5, -1), (-5, -1)] {
        for op in ["idiv", "imod"] {
            ran_cases.push((
                format!("{op}-{a}-{b}"),
                format!(
                    "\tjmp\tmain\nf:\n\t{op}\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #{a}\n\tili\ta1, #{b}\n\tcall\tf\n\thalt\n"
                ),
            ));
        }
    }

    for (a, b) in [(-1, 0), (0, -1), (i64::MIN, i64::MAX), (i64::MAX, i64::MIN), (-5, -2), (-5, -5)] {
        for op in ["icmpeq", "icmpne", "icmplt", "icmple", "icmpgt", "icmpge"] {
            ran_cases.push((
                format!("{op}-{a}-{b}"),
                format!(
                    "\tjmp\tmain\nf:\n\t{op}\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #{a}\n\tili\ta1, #{b}\n\tcall\tf\n\thalt\n"
                ),
            ));
        }
    }

    for n in [0u64, 42, i64::MAX as u64] {
        ran_cases.push((
            format!("n2i-{n}"),
            format!("\tjmp\tmain\nf:\n\tn2i\trr, a0\n\tret\nmain:\n\tli\ta0, #{n}\n\tcall\tf\n\thalt\n"),
        ));
    }
    for i in [0i64, 42, i64::MAX] {
        ran_cases.push((
            format!("i2n-{i}"),
            format!("\tjmp\tmain\nf:\n\ti2n\trr, a0\n\tret\nmain:\n\tili\ta0, #{i}\n\tcall\tf\n\thalt\n"),
        ));
    }

    for (name, src) in &ran_cases {
        let prog = parse_ok(name, src);
        let RxmRun::Ran(want) = run_rxm(&prog, DEFAULT_CAPS) else {
            panic!("{name}: expected rxm Ran");
        };
        for listing in LISTINGS {
            let (end, _) = run_to_end(&build_listing(&prog, listing).unwrap(), DEFAULT_CAPS);
            assert_eq!(end, ClifEnd::Ran(want.clone()), "{name} {}", listing.name());
        }
    }

    let fault_cases: Vec<(String, u32, String)> = vec![
        (
            "iadd-max-plus-1".into(),
            2,
            format!("\tili\tr0, #{}\n\tili\tr1, #1\n\tiadd\trr, r0, r1\n\tili\trr, #99\n\thalt\n", i64::MAX),
        ),
        (
            "iadd-min-plus-neg1".into(),
            1,
            format!(
                "\tjmp\tmain\nf:\n\tiadd\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #{}\n\tili\ta1, #-1\n\tcall\tf\n\thalt\n",
                i64::MIN
            ),
        ),
        (
            "isub-min-minus-1".into(),
            2,
            format!("\tili\tr0, #{}\n\tili\tr1, #1\n\tisub\trr, r0, r1\n\thalt\n", i64::MIN),
        ),
        (
            "isub-zero-minus-min".into(),
            2,
            format!("\tili\tr0, #0\n\tili\tr1, #{}\n\tisub\trr, r0, r1\n\thalt\n", i64::MIN),
        ),
        (
            "imul-min-times-neg1".into(),
            2,
            format!("\tili\tr0, #{}\n\tili\tr1, #-1\n\timul\trr, r0, r1\n\thalt\n", i64::MIN),
        ),
        ("imul-2p32-sq".into(), 1, format!("\tili\tr0, #{}\n\timul\trr, r0, r0\n\thalt\n", 1i64 << 32)),
        ("idiv-zero".into(), 2, "\tili\tr0, #7\n\tili\tr1, #0\n\tidiv\trr, r0, r1\n\tili\trr, #99\n\thalt\n".into()),
        (
            "idiv-min-neg1".into(),
            1,
            format!(
                "\tjmp\tmain\nf:\n\tidiv\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #{}\n\tili\ta1, #-1\n\tcall\tf\n\thalt\n",
                i64::MIN
            ),
        ),
        ("imod-zero".into(), 2, "\tili\tr0, #7\n\tili\tr1, #0\n\timod\trr, r0, r1\n\tili\trr, #99\n\thalt\n".into()),
        (
            "imod-min-neg1".into(),
            1,
            format!(
                "\tjmp\tmain\nf:\n\timod\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #{}\n\tili\ta1, #-1\n\tcall\tf\n\thalt\n",
                i64::MIN
            ),
        ),
        ("n2i-overflow".into(), 1, format!("\tli\tr0, #{}\n\tn2i\trr, r0\n\tili\trr, #99\n\thalt\n", 1u64 << 63)),
        ("i2n-negative".into(), 1, "\tili\tr0, #-1\n\ti2n\trr, r0\n\tili\trr, #99\n\thalt\n".into()),
        (
            "callee-trap-caller-continues-traps".into(),
            1,
            format!(
                "\tjmp\tmain\nf:\n\tidiv\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #7\n\tili\ta1, #0\n\tcall\tf\n\tili\tr0, #{}\n\tili\tr1, #1\n\tiadd\trr, r0, r1\n\tli\trr, #99\n\thalt\n",
                i64::MAX
            ),
        ),
        (
            "callee-trap-caller-continues-fail".into(),
            1,
            "\tjmp\tmain\nf:\n\tidiv\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #7\n\tili\ta1, #0\n\tcall\tf\n\tli\trr, #99\n\tfail\t\"caller fail\"\n"
                .into(),
        ),
        (
            "callee-trap-caller-continues-halt".into(),
            1,
            "\tjmp\tmain\nf:\n\tidiv\trr, a0, a1\n\tret\nmain:\n\tili\ta0, #7\n\tili\ta1, #0\n\tcall\tf\n\tli\trr, #99\n\thalt\n"
                .into(),
        ),
    ];

    let mut seen_faults = std::collections::BTreeSet::new();
    for (name, fault_pc, src) in &fault_cases {
        let prog = parse_ok(name, src);
        let RxmRun::Fault(why) = run_rxm(&prog, DEFAULT_CAPS) else {
            panic!("{name}: expected rxm Fault");
        };
        if name.starts_with("callee-trap-caller-continues-") {
            assert_eq!(why, "division by zero", "{name}: first callee fault must win");
        }
        seen_faults.insert(why.clone());
        for listing in LISTINGS {
            let (end, _) = run_to_end(&build_listing(&prog, listing).unwrap(), DEFAULT_CAPS);
            assert_eq!(end, ClifEnd::Fault { pc: Some(*fault_pc), why: why.clone() }, "{name} {}", listing.name());
        }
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

    let neg3 = parse_ok("ili-neg3-state", "\tili\trr, #-3\n\thalt\n");
    let window = ClifWindow { values: 64, frames: 8, cells: 16, boxes: 16, result: 64 };
    for listing in LISTINGS {
        let funcs = build_listing(&neg3, listing).unwrap();
        let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
        while stepper.step() {}
        assert_eq!(
            stepper.status(),
            Some(&ClifEnd::Ran(RxmOutcome { result: (-3i64).cast_unsigned(), heap: vec![] })),
            "{}",
            listing.name()
        );
        let state = stepper.state(window);
        let returned = state.returned.expect("returned value");
        let row = state.values.iter().find(|v| v.value == returned).expect("returned row");
        assert_eq!(row.word, RxmWord::of((-3i64).cast_unsigned(), WordTag::Value), "{}", listing.name());
        assert_eq!(row.word.word, "18446744073709551613", "{}", listing.name());
        assert_eq!(row.word.tag, WordTag::Value, "{}", listing.name());
        assert!(row.regs.iter().any(|r| r == "rr"), "{}: {:?}", listing.name(), row.regs);
    }
}
