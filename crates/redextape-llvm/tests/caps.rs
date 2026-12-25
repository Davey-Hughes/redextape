// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here, as in `redextape-clif`'s tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
//! Caps that pause a run: a pause stands at the call a cap refused, a call whose frame would take the run's frames past
//! `caps.mem` is refused before it pushes, and a paused run continued under raised caps ends where a fresh run under
//! those caps does. No mix of steps, raises and rewinds drawn below, with a scout run ahead, ends a corpus program or
//! one of `BOTH_COUNTS` at a `LlvmEnd::Broken`.

// Each test target uses its own part of the shared helpers.
#[allow(dead_code)]
mod common;

use std::rc::Rc;

use common::{TIGHT, corpus, corpus_program, inst_at, module_of, program_of, short};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use redextape_core::tm::{Caps, DEFAULT_CAPS, Program};
use redextape_core::trace::RxmCap;
use redextape_llvm::{FRAME_BYTES_PER_VALUE, LlvmEnd, Stepper, temporaries_room};
use redextape_native::{LlInst, LlModule, RtFn, llvm_text};

/// `TIGHT` with its steps, stack and heap caps doubled.
const DOUBLE: Caps = Caps { steps: 80, stack: 12, heap: 8, mem: DEFAULT_CAPS.mem };
const FACT: &str = include_str!("../../../web/src/examples/fact.rxt");
/// The least `caps.mem` `fact.rxt` runs under, which its five `fact` frames fill, and the steps it takes.
const FACT_LEAST: u64 = 2040;
const FACT_STEPS: u64 = 388;
/// Programs `TIGHT` pauses at each runtime cap with both the steps and the depth count non-zero, so that an
/// undo of a count other than the refused call's own shows. None of the corpus's pauses has both: its steps
/// pause is in main, and its stack and heap pauses come before any tick.
const BOTH_COUNTS: [(&str, &str, RxmCap); 3] = [
    ("spin", "fn spin(n) { let mut i = 0; while i < n { i = i + 1; } i } spin(100)", RxmCap::Steps),
    (
        "down",
        "fn down(n) { let mut i = 0; while i < 2 { i = i + 1; } if n == 0 { 0 } else { down(n - 1) } } down(100)",
        RxmCap::Stack,
    ),
    (
        "build",
        "fn build(n) { let mut i = 0; let mut xs = nil; while i < n { xs = cons(i, xs); i = i + 1; } xs } build(10)",
        RxmCap::Heap,
    ),
];

/// A run of `module` under `caps`. No program here holds a `fail`.
fn run_of(module: &Rc<LlModule>, caps: Caps) -> Stepper {
    Stepper::new(Rc::clone(module), caps, Vec::new())
}

/// What a run's runtime holds: its caps as `(steps, stack, heap, mem)` and its depth cap, its steps and
/// depth counts, its cells and boxes, and its stops.
type Held = ((u64, u64, u64, u64), u64, u64, u64, usize, usize, bool, Option<String>);

/// What `stepper`'s runtime holds.
fn held(stepper: &Stepper) -> Held {
    let rt = stepper.runtime();
    let caps = (rt.caps.steps, rt.caps.stack, rt.caps.heap, rt.caps.mem);
    let heap = rt.heap();
    (caps, rt.depth_cap, rt.steps, rt.depth, heap.cells().len(), heap.boxes().len(), rt.hit_cap, rt.fault.clone())
}

/// The corpus programs `TIGHT` pauses, which `agreement.rs` names by cap.
fn paused_at_tight() -> Vec<(String, Program)> {
    let paused: Vec<(String, Program)> = corpus()
        .into_iter()
        .filter(|(_, prog)| {
            let mut stepper = run_of(&module_of(prog), TIGHT);
            stepper.run(u64::MAX);
            matches!(stepper.status(), Some(LlvmEnd::Capped(_)))
        })
        .collect();
    assert_eq!(paused.len(), 20, "the programs TIGHT pauses");
    paused
}

/// `module` run under `caps` until it ends, which must be a pause: the stepper, standing at it.
fn pause(module: &Rc<LlModule>, caps: Caps, name: &str) -> Stepper {
    let mut stepper = run_of(module, caps);
    stepper.run(u64::MAX);
    assert!(matches!(stepper.status(), Some(LlvmEnd::Capped(_))), "{name}: {}", short(&stepper.status()));
    stepper
}

/// What `continue_like_fresh` saw: the cap the run paused at, what its runtime held there, and its end.
struct Continued {
    cap: RxmCap,
    at_pause: Held,
    end: LlvmEnd,
    steps: u64,
}

/// `module` paused under `low`, then raised to `high` and run on, beside a fresh run under `high`. Once raised,
/// the paused run stands where the fresh one stands after as many steps, its runtime holding the same, so
/// the refused call is not counted twice; run on, both end alike after as many steps.
fn continue_like_fresh(module: &Rc<LlModule>, low: Caps, high: Caps, name: &str) -> Continued {
    let mut paused = pause(module, low, name);
    let Some(&LlvmEnd::Capped(cap)) = paused.status() else { unreachable!() };
    let at_pause = held(&paused);
    let steps = paused.steps_taken();
    paused.raise_caps(high);
    assert_eq!(paused.status(), None, "{name}: still ended once raised");
    let mut fresh = run_of(module, high);
    assert_eq!(fresh.run(steps), steps, "{name}: the fresh run");
    assert_eq!(
        (paused.at(), paused.depth(), held(&paused)),
        (fresh.at(), fresh.depth(), held(&fresh)),
        "{name}: raised, against a fresh run at step {steps}"
    );
    paused.run(u64::MAX);
    fresh.run(u64::MAX);
    let end = paused.status().unwrap().clone();
    assert!(
        (Some(&end), paused.steps_taken()) == (fresh.status(), fresh.steps_taken()),
        "{name}: {} after {}; fresh {} after {}",
        short(&end),
        paused.steps_taken(),
        short(&fresh.status()),
        fresh.steps_taken()
    );
    Continued { cap, at_pause, end, steps: paused.steps_taken() }
}

/// The runtime import the call `stepper` stands at makes, or `None` at a call of a subroutine.
fn called(module: &LlModule, stepper: &Stepper) -> Option<RtFn> {
    match inst_at(module, stepper.at()) {
        LlInst::CallRt { f, .. } => Some(*f),
        LlInst::CallSub { .. } => None,
        other => panic!("{other:?} is no call"),
    }
}

/// `fact.rxt`'s fifth `fact` frame fills its least `caps.mem`: a byte less refuses the call that would push
/// it, so the run stands at that call with main's and four `fact` frames.
#[test]
fn the_frame_memory_cap_stops_a_call_before_it_pushes() {
    let module = module_of(&program_of(FACT, FACT));
    let body = &module.functions[1].body;
    let frame = FRAME_BYTES_PER_VALUE * (body.slots.len() + temporaries_room(body));
    assert_eq!(FACT_LEAST, 5 * frame as u64, "five frames of {frame} bytes");
    let mut ran = run_of(&module, Caps { mem: FACT_LEAST, ..DEFAULT_CAPS });
    ran.run(u64::MAX);
    let Some(LlvmEnd::Ran(outcome)) = ran.status() else { panic!("{}", short(&ran.status())) };
    assert_eq!((outcome.result, ran.steps_taken()), (24, FACT_STEPS));
    let mut stopped = run_of(&module, Caps { mem: FACT_LEAST - 1, ..DEFAULT_CAPS });
    stopped.run(u64::MAX);
    assert_eq!(stopped.status(), Some(&LlvmEnd::Capped(RxmCap::Mem)));
    assert_eq!(stopped.depth(), 5);
    assert_eq!(called(&module, &stopped), None, "the call of fact");
    assert!(!stopped.step(), "a step at the pause");
}

/// A returned call's frame no longer counts: two `fact` chains, one after the other, run under the least
/// `caps.mem` one chain runs under, and stop a byte below it.
#[test]
fn a_returned_frame_no_longer_counts() {
    let src = FACT.replace("\nfact(4)", "\nfact(4) + fact(4)");
    let module = module_of(&program_of(&src, &src));
    let mut ran = run_of(&module, Caps { mem: FACT_LEAST, ..DEFAULT_CAPS });
    ran.run(u64::MAX);
    let Some(LlvmEnd::Ran(outcome)) = ran.status() else { panic!("{}", short(&ran.status())) };
    assert_eq!(outcome.result, 48);
    let mut stopped = run_of(&module, Caps { mem: FACT_LEAST - 1, ..DEFAULT_CAPS });
    stopped.run(u64::MAX);
    assert_eq!(stopped.status(), Some(&LlvmEnd::Capped(RxmCap::Mem)));
}

/// Away from a pause a raise installs the caps and nothing else: a run that has ended stays ended, and a
/// run raised before a cap stops it goes on as a fresh run under the raised caps.
#[test]
fn raising_caps_elsewhere_changes_only_the_caps() {
    for key in ["example-fact", "fault-00"] {
        let mut stepper = run_of(&module_of(&corpus_program(key)), DEFAULT_CAPS);
        stepper.run(u64::MAX);
        let (end, steps, at) = (stepper.status().cloned(), stepper.steps_taken(), stepper.at());
        assert!(matches!(end, Some(LlvmEnd::Ran(_) | LlvmEnd::Fault { .. })), "{key}: {}", short(&end));
        stepper.raise_caps(DOUBLE);
        assert_eq!(stepper.status(), end.as_ref(), "{key}");
        assert!(!stepper.step(), "{key}: a step after the end");
        assert_eq!((stepper.steps_taken(), stepper.at()), (steps, at), "{key}");
        assert_eq!(held(&stepper).0, (DOUBLE.steps, DOUBLE.stack, DOUBLE.heap, DOUBLE.mem), "{key}");
    }
    let module = module_of(&corpus_program("measure-loop1000000"));
    let mut raised = run_of(&module, TIGHT);
    assert_eq!(raised.run(100), 100);
    raised.raise_caps(DOUBLE);
    raised.run(u64::MAX);
    let mut fresh = run_of(&module, DOUBLE);
    fresh.run(u64::MAX);
    assert_eq!(fresh.status(), Some(&LlvmEnd::Capped(RxmCap::Steps)));
    assert_eq!((raised.status(), raised.steps_taken()), (fresh.status(), fresh.steps_taken()));
}

/// The frames are a list on the heap, so a run dropped at any depth takes the same host stack: the thread's here is
/// under nine bytes a frame.
#[test]
fn a_deep_run_drops_on_a_small_stack() {
    const DEPTH: usize = 30_000;
    let module = llvm_text(&corpus_program("measure-sum30000")).unwrap();
    let run = move || {
        let mut stepper = Stepper::new(Rc::new(module), DEFAULT_CAPS, Vec::new());
        while stepper.depth() < DEPTH && stepper.step() {}
        assert_eq!((stepper.depth(), stepper.status()), (DEPTH, None));
    };
    std::thread::Builder::new().stack_size(1 << 18).spawn(run).unwrap().join().unwrap();
}

/// Each runtime cap's pause stands at a call of the import that cap refuses.
#[test]
fn a_pause_stands_at_the_call_that_tripped() {
    let mut steps_capped = Vec::new();
    for (key, prog) in paused_at_tight() {
        let module = module_of(&prog);
        let stepper = pause(&module, TIGHT, &key);
        let refusing: &[RtFn] = match stepper.status() {
            Some(LlvmEnd::Capped(RxmCap::Steps)) => {
                steps_capped.push(key.clone());
                &[RtFn::Tick]
            }
            Some(LlvmEnd::Capped(RxmCap::Stack)) => &[RtFn::Enter],
            Some(LlvmEnd::Capped(RxmCap::Heap)) => &[RtFn::Cons, RtFn::Box],
            other => panic!("{key}: {other:?}"),
        };
        let called = called(&module, &stepper);
        assert!(called.is_some_and(|import| refusing.contains(&import)), "{key}: stands at a call of {called:?}");
    }
    assert_eq!(steps_capped, ["measure-loop1000000"]);
}

#[test]
fn continuing_from_a_pause_reaches_where_a_fresh_run_does() {
    for (key, prog) in paused_at_tight() {
        continue_like_fresh(&module_of(&prog), TIGHT, DOUBLE, &key);
    }
    let (low, least) = (Caps { mem: FACT_LEAST - 1, ..DEFAULT_CAPS }, Caps { mem: FACT_LEAST, ..DEFAULT_CAPS });
    let continued = continue_like_fresh(&module_of(&program_of(FACT, FACT)), low, least, "fact.rxt");
    assert_eq!(continued.cap, RxmCap::Mem);
    assert!(matches!(continued.end, LlvmEnd::Ran(_)), "{}", short(&continued.end));
    assert_eq!(continued.steps, FACT_STEPS);
}

/// A raise undoes the refused call's own count and no other: each runtime cap's pause here holds both the
/// steps and the depth count, which `continue_like_fresh` checks against a fresh run.
#[test]
fn continuing_undoes_only_the_refused_calls_count() {
    for (key, src, cap) in BOTH_COUNTS {
        let continued = continue_like_fresh(&module_of(&program_of(key, src)), TIGHT, DOUBLE, key);
        assert_eq!(continued.cap, cap, "{key}");
        let (_, _, steps, depth, ..) = continued.at_pause;
        assert!(steps > 0 && depth > 0, "{key}: steps {steps}, depth {depth} at the pause");
    }
}

/// What the cases below are drawn from and run on.
struct Pool {
    /// Each corpus program's module and each of `BOTH_COUNTS`'.
    modules: Vec<(String, Rc<LlModule>)>,
    /// The indices of the modules a steps cap of 1 stops at a tick. Few programs tick, so a fifth of the cases
    /// draw one of these.
    ticking: Vec<usize>,
    /// Each index with a heap cap at or below `TIGHT`'s that stops that module at a box. Few programs make one,
    /// so a fifth of the cases start one of these under that cap alone.
    boxing: Vec<(usize, u64)>,
}

impl Pool {
    fn new() -> Pool {
        let both = BOTH_COUNTS.iter().map(|&(key, src, _)| (key.to_string(), program_of(key, src)));
        let modules: Vec<_> = corpus().into_iter().chain(both).map(|(key, prog)| (key, module_of(&prog))).collect();
        let stops = |i: usize, caps, import| stops_at(&modules[i].1, caps, import);
        let ticking = (0..modules.len()).filter(|&i| stops(i, Caps { steps: 1, ..DEFAULT_CAPS }, RtFn::Tick)).collect();
        let boxing = (0..modules.len())
            .flat_map(|i| (0..=TIGHT.heap).map(move |heap| (i, heap)))
            .filter(|&(i, heap)| stops(i, Caps { heap, ..DEFAULT_CAPS }, RtFn::Box))
            .collect();
        Pool { modules, ticking, boxing }
    }
}

/// Whether `module`'s run under `caps` stops within 2000 instructions at a call of `import`, paused or `Broken`: a
/// call that has lost its refusal breaks there, and its program stays among the cases below to meet that.
fn stops_at(module: &Rc<LlModule>, caps: Caps, import: RtFn) -> bool {
    let mut stepper = run_of(module, caps);
    stepper.run(2000);
    matches!(stepper.status(), Some(LlvmEnd::Capped(_) | LlvmEnd::Broken(_)))
        && matches!(inst_at(module, stepper.at()), LlInst::CallRt { f, .. } if *f == import)
}

/// Caps that pause runs at each cap: all of them at or below `TIGHT`'s, or one of them so and the rest
/// the defaults, so that a cap other runs meet first still pauses some. Frame memory runs from less than a
/// frame up to `TIGHT`'s, and small raises pause a run again.
fn arb_caps() -> impl Strategy<Value = Caps> {
    let mem = prop::sample::select(&[200, 500, 1000, 2000, 4000, TIGHT.mem][..]);
    let low = (1..=TIGHT.steps / 4, 1..=TIGHT.stack, 0..=TIGHT.heap, mem);
    low.prop_flat_map(|(steps, stack, heap, mem)| {
        prop::sample::select(vec![
            Caps { steps, stack, heap, mem },
            Caps { steps, ..DEFAULT_CAPS },
            Caps { stack, ..DEFAULT_CAPS },
            Caps { heap, ..DEFAULT_CAPS },
            Caps { mem, ..DEFAULT_CAPS },
        ])
    })
}

/// What the llvm leg does to a run, and the one thing it does not: raise every cap.
#[derive(Clone, Debug)]
enum Move {
    /// Steps the cursor this many instructions.
    Step(u64),
    /// Raises the cursor's steps cap by this many, only while it runs or stands at a steps pause.
    RaiseSteps(u64),
    /// Raises every cap by this many, and `mem` by a thousand times as many, which `Stepper::raise_caps`
    /// takes at any pause and any end.
    RaiseAll(u64),
    /// Back to step 0 under the caps the run started under.
    Rewind,
    /// Steps the scout, a second run under those caps that is never raised, this many instructions.
    FindEnd(u64),
}

fn arb_move() -> impl Strategy<Value = Move> {
    prop_oneof![
        6 => (1u64..256).prop_map(Move::Step),
        2 => (1u64..16).prop_map(Move::RaiseSteps),
        1 => (1u64..4).prop_map(Move::RaiseAll),
        1 => Just(Move::Rewind),
        1 => (1u64..128).prop_map(Move::FindEnd),
    ]
}

/// A case: a module of the pool by its index, the caps its runs start under, and the moves made on them.
type Case = (usize, Caps, Vec<Move>);

fn arb_case(pool: &Pool) -> impl Strategy<Value = Case> + use<> {
    let boxing = prop::sample::select(pool.boxing.clone()).prop_map(|(i, heap)| (i, Caps { heap, ..DEFAULT_CAPS }));
    let start = prop_oneof![
        3 => (0..pool.modules.len(), arb_caps()),
        1 => (prop::sample::select(pool.ticking.clone()), arb_caps()),
        1 => boxing,
    ];
    let moves = prop::collection::vec(arb_move(), 1..32);
    (start, moves).prop_map(|((program, caps), moves)| (program, caps, moves))
}

/// Where a run can stand paused, as `Reach` counts them: each runtime call a cap refuses, by its cap and
/// the import it calls, and a subroutine call the frames' memory cap refuses.
const SITES: [(RxmCap, Option<RtFn>); 5] = [
    (RxmCap::Steps, Some(RtFn::Tick)),
    (RxmCap::Stack, Some(RtFn::Enter)),
    (RxmCap::Heap, Some(RtFn::Cons)),
    (RxmCap::Heap, Some(RtFn::Box)),
    (RxmCap::Mem, None),
];

/// Per site of `SITES`, whether the cursor stood paused there, and whether a raise let it go on from there
/// and a step then made the refused call again.
#[derive(Default)]
struct Reach {
    paused: [bool; 5],
    resumed: [bool; 5],
}

/// The case's moves made on a cursor and a scout: what they reached, or the first broken end either run met,
/// with the moves made up to it.
fn drive(pool: &Pool, (program, start, moves): &Case) -> Result<Reach, String> {
    let (key, module) = &pool.modules[*program];
    let (mut cursor, mut scout) = (run_of(module, *start), run_of(module, *start));
    let mut reach = Reach::default();
    let mut raised_at = None;
    for (i, made) in moves.iter().enumerate() {
        let caps = cursor.runtime().caps;
        let paused_at = match cursor.status() {
            Some(&LlvmEnd::Capped(cap)) => {
                let site = (cap, called(module, &cursor));
                Some(SITES.iter().position(|s| *s == site).unwrap_or_else(|| panic!("{key} paused at {site:?}")))
            }
            _ => None,
        };
        match *made {
            Move::Step(n) => {
                if cursor.run(n) > 0
                    && let Some(site) = raised_at.take()
                {
                    reach.resumed[site] = true;
                }
            }
            Move::RaiseSteps(n) => {
                if matches!(cursor.status(), None | Some(LlvmEnd::Capped(RxmCap::Steps))) {
                    cursor.raise_caps(Caps { steps: caps.steps.saturating_add(n), ..caps });
                }
            }
            Move::RaiseAll(n) => cursor.raise_caps(Caps {
                steps: caps.steps.saturating_add(n),
                stack: caps.stack.saturating_add(n),
                heap: caps.heap.saturating_add(n),
                mem: caps.mem.saturating_add(1000 * n),
            }),
            Move::Rewind => {
                cursor = run_of(module, *start);
                raised_at = None;
            }
            Move::FindEnd(n) => {
                scout.run(n);
            }
        }
        if let Some(site) = paused_at {
            reach.paused[site] = true;
            if matches!(made, Move::RaiseSteps(_) | Move::RaiseAll(_)) && cursor.status().is_none() {
                raised_at = Some(site);
            }
        }
        for (run, stepper) in [("cursor", &cursor), ("scout", &scout)] {
            if let Some(end @ LlvmEnd::Broken(_)) = stepper.status() {
                return Err(format!("{key} from {start:?}: the {run} after {:?}: {}", &moves[..=i], short(end)));
            }
        }
    }
    Ok(reach)
}

/// Under caps low enough to pause a run at each kind of call a cap refuses, a call with no refusal to name
/// would end the run `Broken`; a raise makes the refused call again, so the stepper's other guards meet
/// resumed runs too.
#[test]
fn no_raise_or_rewind_breaks_a_run() {
    let pool = Pool::new();
    let config = ProptestConfig { cases: 1024, source_file: Some(file!()), ..ProptestConfig::default() };
    let ran = TestRunner::new(config)
        .run(&arb_case(&pool), |case| drive(&pool, &case).map(|_| ()).map_err(TestCaseError::fail));
    if let Err(why) = ran {
        panic!("{why}");
    }
}

/// `arb_case`'s cases under proptest's fixed seed pause at each site of `SITES` and go on from each after a
/// raise, so a change to the strategies that lost one fails here. The test above draws its cases afresh each
/// run, and a green one says nothing of what it drew. A program added to the corpus re-draws every case here, as a
/// proptest release can, so there are enough cases that each count stays well clear of the floor.
#[test]
fn the_raise_and_rewind_cases_go_on_from_every_call_a_cap_refuses() {
    let pool = Pool::new();
    let mut runner = TestRunner::deterministic();
    let strategy = arb_case(&pool);
    let (mut paused, mut resumed) = ([0; 5], [0; 5]);
    for _ in 0..2048 {
        let reach = drive(&pool, &strategy.new_tree(&mut runner).unwrap().current()).unwrap();
        for at in 0..SITES.len() {
            paused[at] += usize::from(reach.paused[at]);
            resumed[at] += usize::from(reach.resumed[at]);
        }
    }
    for ((cap, import), (paused, resumed)) in SITES.iter().zip(paused.into_iter().zip(resumed)) {
        let counts = format!("{paused} cases paused there and {resumed} went on");
        assert!(paused >= 10 && resumed >= 10, "{cap:?} at {import:?}: {counts}");
    }
}
