//! Random well-typed redextape programs, each leg held to the reference: λ, and rxm and the unary, binary
//! and symbolic Turing machines, each as built and optimized. `redextape-native`'s file of this name runs
//! the same programs on Cranelift.
//!
//! **What this cannot see.** Every leg runs the same `Core`, the reference included, so a bug in the parser, the
//! checker or desugar that changes a program for all of them passes here. The one check on that side is that
//! the reference's value fits the program's type.
//!
//! A fault here is `head` of an empty list, a division or remainder by zero on either number type, `to_nat` of a
//! negative `Int`, an `assert` or a `panic`. An `Int` that overflows and `to_int` of a `Nat` too large for one are left
//! out: both take a number near 2^63, which λ refuses, and a Turing machine reports an overflow as a number too large
//! for its field. No fault stands on the lesser side of a strict comparison of `Nat`s, or on the second side of a `Nat`
//! `+` in a comparison or a `fn`, where λ is known to miss some:
//! `lambda_misses_a_fault_that_a_nat_comparison_leaves_out` holds those answers.
//!
//! No leg may give another value, fault where the reference has a value, or answer where the reference faults,
//! but for λ in a gap `Gap` names. Nor may it stop short of an answer, but for the reasons its row of `Tier::held`
//! gives it, and no more often than that says. Those ceilings hold at any seed, so they are too wide to show that one
//! operator never ends: `every_operator_ends_on_every_machine` is for that. λ and the machines have no text for a fault,
//! so one counts as met there only where the leg gives the value of the program's twin, which holds a harmless value in
//! the fault's place. A machine also has to be seen to stay at the fault; λ shows it only as a cap.
//!
//! A leg that may reach a cap for being slow fails where a fault is seen to be what stopped it. A machine shows that on
//! any program that has a value, as it stays at a fault. λ shows it only on a program whose fault the reference goes
//! round, by answering the twin and not the program: where it caps on the twin too, or the program holds no fault, only
//! the ceiling holds it.
//!
//! As built, the unary and binary machines seldom finish a full-size program, so there they run small ones of their own.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use redextape_core::core::Core;
use redextape_core::interp;
use redextape_core::lambda::{LambdaRun, LowerError, MAX_REDUCTION_STEPS, decode_lambda_ty_opaque, run_lambda};
use redextape_core::parser::parse;
use redextape_core::tm::symbolic::{self, RegTapes, SymbolicRun, run_symbolic_program_with};
use redextape_core::tm::{
    Caps as RxmCaps, DEFAULT_CAPS as RXM_CAPS, Instr, MAX_FIELD_WIDTH, MIN_FIELD_WIDTH, Machine, MachineKind, Move,
    OptConfig, Program, Rule, RxmForm, RxmRun, State, StateId, TM_DEFAULT_CAPS, TmCaps, TmRun, TmStatus,
    decode_rxm_ty_opaque, decode_tape_ty_opaque, is_overflow_guard, lower_program_as, run_rxm,
    run_tm_described_program_at_with, run_tm_described_program_with,
};
use redextape_core::trace::TmCursor;
use redextape_core::ty::{Ty, TyDefKind, TyDefs, peel, subst_params};
use redextape_core::typeck::result_type;
use redextape_core::value::Value;
use redextape_core::{Severity, analyze};
use redextape_test_support::programs::{
    Answer, CONSTRUCTS, Fault, Gap, Generated, Short, Size, Sweep, answering, caught, program,
};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// A program ready to run on any leg.
struct Compiled {
    source: String,
    core: Core,
    ty: Ty,
}

fn compiled(src: &str) -> Result<Compiled, String> {
    let analysis = analyze(src);
    let errors: Vec<_> = analysis.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
    match (analysis.core, parse(src).0.map(|program| result_type(&program))) {
        (Some(core), Some(Ok(ty))) if errors.is_empty() => Ok(Compiled { source: src.to_owned(), core, ty }),
        _ => Err(format!("this program does not type-check: {errors:?}\n{src}")),
    }
}

/// The reference's value or its fault's text.
fn reference(program: &Compiled) -> Result<Value, String> {
    interp::eval(&program.core).map(|value| value.observable()).map_err(|e| e.message)
}

/// Whether `value` has the shape of `ty`: a tuple and a record are the list of their parts, and a variant is
/// its tag before the list of its fields.
fn fits(value: &Value, ty: &Ty, defs: &TyDefs) -> bool {
    let row = |value: &Value, types: &[Ty]| {
        let mut rest = value;
        for ty in types {
            let Value::Cons(part, more) = rest else { return false };
            if !fits(part, ty, defs) {
                return false;
            }
            rest = more;
        }
        matches!(rest, Value::Nil)
    };
    match ty {
        Ty::Int => matches!(value, Value::Int(_)),
        Ty::Nat => matches!(value, Value::Nat(_)),
        Ty::Bool => matches!(value, Value::Bool(_)),
        Ty::Tuple(parts) => row(value, parts),
        Ty::List(item) => {
            let mut rest = value;
            while let Value::Cons(part, more) = rest {
                if !fits(part, item, defs) {
                    return false;
                }
                rest = more;
            }
            matches!(rest, Value::Nil)
        }
        Ty::Named(name, args) => {
            let given = |types: Vec<&Ty>| types.into_iter().map(|ty| subst_params(ty, args)).collect::<Vec<_>>();
            match (defs.get(name).map(|def| &def.kind), value) {
                (Some(TyDefKind::Record(fields)), _) => row(value, &given(fields.iter().map(|(_, ty)| ty).collect())),
                (Some(TyDefKind::Sum(variants)), Value::Cons(tag, fields)) => {
                    let Value::Nat(tag) = **tag else { return false };
                    let variant = usize::try_from(tag).ok().and_then(|tag| variants.get(tag));
                    variant.is_some_and(|(_, types)| row(fields, &given(types.iter().collect())))
                }
                _ => false,
            }
        }
        _ => false,
    }
}

// --- The legs ---

fn lambda(program: &Compiled, steps: u64) -> Answer<Value> {
    match run_lambda(&program.core, steps) {
        LambdaRun::Reduced(nf) => match decode_lambda_ty_opaque(&nf, &program.ty) {
            Some(value) => Answer::Value(value),
            None => Answer::Unreadable("a normal form".to_owned()),
        },
        LambdaRun::HitCap => Answer::Short(Short::Cap),
        LambdaRun::LowerError(LowerError::Unsupported { what, .. }) if refuses_let_mut(&what) => {
            Answer::Short(Short::LetMut)
        }
        LambdaRun::LowerError(e) => Answer::Refused(format!("{e:?}")),
    }
}

/// Whether `what` is one of the two uses of a `let mut` that λ refuses and a generated program can hold.
fn refuses_let_mut(what: &str) -> bool {
    what.starts_with("a closure or local function using the mutable variable `")
        || (what.starts_with("the mutable variable `") && what.contains("` used inside a nested block"))
}

fn lowered(program: &Compiled, form: RxmForm) -> Result<Program, String> {
    lower_program_as(&program.core, form).map_err(|e| format!("it has no rxm program: {e:?}"))
}

fn rxm(program: &Program, ty: &Ty) -> Answer<Value> {
    match run_rxm(program, RXM_CAPS) {
        RxmRun::Ran(outcome) => match decode_rxm_ty_opaque(&outcome, ty) {
            Some(value) => Answer::Value(value),
            None => Answer::Unreadable(format!("{outcome:?}")),
        },
        RxmRun::Fault(message) => Answer::Fault(message),
        RxmRun::HitCap => Answer::Short(Short::Cap),
    }
}

/// `kind`'s machine and the steps it took.
fn machine(program: &Program, form: RxmForm, kind: MachineKind, ty: &Ty, caps: TmCaps) -> (Answer<Value>, u64) {
    let config = OptConfig::for_level(form.level());
    let read = |value: Option<Value>, steps| match value {
        Some(value) => (Answer::Value(value), steps),
        None => (Answer::Unreadable("its final tapes".to_owned()), steps),
    };
    let Some(encoding) = kind.encoding() else {
        let run = run_symbolic_program_with(program, config, RegTapes::Auto, caps);
        return match run.expect("`RegTapes::Auto` resolves for every program") {
            SymbolicRun::Ran { outcome, steps } => read(decode_rxm_ty_opaque(&outcome, ty), steps),
            SymbolicRun::HitCap => (Answer::Short(Short::Cap), 0),
            SymbolicRun::Overflow => (Answer::Short(Short::Overflow), 0),
            other => (Answer::Refused(format!("{other:?}")), 0),
        };
    };
    match run_tm_described_program_with(program, config, encoding, ty.clone(), caps) {
        Ok(d) => match &d.run {
            TmRun::Ran { tapes } => read(decode_tape_ty_opaque(tapes, ty, &*d.header.encoding()), d.steps),
            TmRun::HitCap => (Answer::Short(Short::Cap), 0),
            TmRun::Overflow => (Answer::Short(Short::Overflow), 0),
            other => (Answer::Refused(format!("{other:?}")), 0),
        },
        Err(refused) => (Answer::Refused(format!("{refused:?}")), 0),
    }
}

/// Whether `machine` stays in `state` for ever, as it does at a fault: its one rule always holds, leads back to it and
/// changes nothing.
fn stays(machine: &Machine, state: StateId) -> bool {
    matches!(&machine.states[state as usize].rules[..], [rule] if rule.next == state
        && rule.read.iter().chain(&rule.write).all(Option::is_none)
        && rule.moves.iter().all(|&to| to == Move::S))
}

/// The same of a symbolic machine that is in `state` at its cap, so the rule there holds.
fn symbolic_stays(machine: &symbolic::Machine, state: StateId) -> bool {
    matches!(&machine.states[state as usize].rules[..], [rule] if rule.next == state
        && rule.writes.is_empty() && rule.moves.is_empty())
}

/// How `kind`'s machine ends on `program`, where it does not stay at a fault: it has no text for one, and goes on for ever
/// in a state that changes nothing. A cap alone does not show that, as a machine that went past the fault, or is only slow,
/// can run on to one too.
fn past_the_fault(program: &Program, form: RxmForm, kind: MachineKind, ty: &Ty, caps: TmCaps) -> Option<String> {
    let config = OptConfig::for_level(form.level());
    let Some(encoding) = kind.encoding() else {
        let lowered = symbolic::lower_for(program, config, RegTapes::Auto);
        let Some(symbolic::Lowering { machine, .. }) = lowered.expect("`RegTapes::Auto` resolves for every program")
        else {
            return Some("it has too many states".to_owned());
        };
        let end = symbolic::simulate(&machine, caps, &mut |_| {});
        return (end.status != TmStatus::HitCap || !symbolic_stays(&machine, end.state))
            .then(|| format!("{:?} after {} steps", end.status, end.steps));
    };
    let mut width = MIN_FIELD_WIDTH;
    loop {
        // A run of no steps builds the machine and its tapes.
        let built = TmCaps { steps: 0, ..caps };
        let d = match run_tm_described_program_at_with(program, config, encoding, ty.clone(), built, width) {
            Ok(d) => d,
            Err(refused) => return Some(format!("{refused:?}")),
        };
        let mut cursor = TmCursor::new(&d.machine, &d.header.init(d.machine.tapes), caps);
        while !stays(&d.machine, cursor.state()) {
            if cursor.next().is_none() {
                break;
            }
        }
        let status = cursor.status()?;
        // The product widens the fields and starts again here.
        if width < MAX_FIELD_WIDTH && status == TmStatus::Halted && is_overflow_guard(&d.machine, cursor.state()) {
            width *= 2;
            continue;
        }
        return Some(format!("{status:?} after {} steps", cursor.steps_taken()));
    }
}

// --- The comparison ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leg {
    Lambda,
    Rxm,
    Machine(MachineKind),
}

impl Leg {
    fn name(self) -> &'static str {
        match self {
            Leg::Lambda => "λ",
            Leg::Rxm => "rxm",
            Leg::Machine(kind) => kind.name(),
        }
    }

    /// How to run `p.rxt` on this leg by hand.
    fn command(self, form: RxmForm) -> String {
        let level = if form == RxmForm::Optimized { " -O 2" } else { "" };
        match self {
            Leg::Lambda => "redextape run p.rxt --backend lambda".to_owned(),
            Leg::Rxm => format!("redextape emit p.rxt --lang rxm{level} -o p.rxm && redextape run p.rxm"),
            Leg::Machine(kind) => format!("redextape run p.rxt --backend tm --encoding {}{level}", kind.name()),
        }
    }

    /// What `command` shows on a program that the test in `tier` saw stop short for `why`.
    fn shows(self, why: Short, tier: &Tier) -> String {
        let (here, there) = match (self, why) {
            (_, Short::Skipped) => return "This answers, and the reference faults:".to_owned(),
            (_, Short::Overflow | Short::LetMut) => return "This stops as the test did:".to_owned(),
            (Leg::Machine(_), _) => (tier.machine.steps, TM_DEFAULT_CAPS.steps),
            _ => (tier.lambda_steps, MAX_REDUCTION_STEPS),
        };
        if here == there {
            return format!("This stops as the test did, at a cap of {there}:");
        }
        format!("The test's cap is {here}, and this one's {there}, so it may answer:")
    }
}

type Form = (RxmForm, &'static str);

const AS_BUILT: Form = (RxmForm::AsBuilt, "as built");
const OPTIMIZED: Form = (RxmForm::Optimized, "optimized");
const FORMS: [Form; 2] = [AS_BUILT, OPTIMIZED];

const UNARY: Leg = Leg::Machine(MachineKind::Unary);
const BINARY: Leg = Leg::Machine(MachineKind::Binary);
const SYMBOLIC: Leg = Leg::Machine(MachineKind::Symbolic);

/// How far one tier runs its programs, and what each leg is held to there.
struct Tier {
    slow: bool,
    lambda_steps: u64,
    /// For a machine that `held` lets reach a cap.
    machine: TmCaps,
    /// The longest small program that is run: the unary and binary machines seldom finish a longer one as built.
    small_instructions: usize,
    held: [Held; 9],
}

/// What one leg is held to in one form.
struct Held {
    leg: Leg,
    form: Form,
    size: Size,
    programs: u32,
    /// The reasons it may stop short for, and on how many programs at the most. Any other stop fails the program that
    /// shows it. A change to the generator redraws every program, so a ceiling has to hold at any seed: `PROPTEST_RNG_SEED`
    /// runs the tests at another.
    short: &'static [(Short, usize)],
}

const fn held(leg: Leg, form: Form, size: Size, programs: u32, short: &'static [(Short, usize)]) -> Held {
    Held { leg, form, size, programs, short }
}

const FAST: Tier = Tier {
    slow: false,
    lambda_steps: 100_000,
    machine: TmCaps { steps: 1_000_000, cells: 1_000_000 },
    small_instructions: 100,
    held: [
        held(Leg::Lambda, AS_BUILT, Size::Full, 500, &[(Short::LetMut, 50), (Short::Cap, 8), (Short::Skipped, 28)]),
        held(Leg::Rxm, AS_BUILT, Size::Full, 500, &[]),
        held(Leg::Rxm, OPTIMIZED, Size::Full, 500, &[]),
        held(UNARY, AS_BUILT, Size::Small, 120, &[(Short::Cap, 8), (Short::Overflow, 3)]),
        held(UNARY, OPTIMIZED, Size::Full, 77, &[(Short::Cap, 16), (Short::Overflow, 12)]),
        held(BINARY, AS_BUILT, Size::Small, 120, &[]),
        held(BINARY, OPTIMIZED, Size::Full, 77, &[]),
        held(SYMBOLIC, AS_BUILT, Size::Full, 77, &[]),
        held(SYMBOLIC, OPTIMIZED, Size::Full, 77, &[]),
    ],
};

const SLOW: Tier = Tier {
    slow: true,
    lambda_steps: 5_000_000,
    machine: TmCaps { steps: 5_000_000, cells: 5_000_000 },
    small_instructions: 250,
    held: [
        held(Leg::Lambda, AS_BUILT, Size::Full, 2_000, &[(Short::LetMut, 150), (Short::Cap, 8), (Short::Skipped, 75)]),
        held(Leg::Rxm, AS_BUILT, Size::Full, 2_000, &[]),
        held(Leg::Rxm, OPTIMIZED, Size::Full, 2_000, &[]),
        held(UNARY, AS_BUILT, Size::Small, 400, &[(Short::Cap, 22), (Short::Overflow, 8)]),
        held(UNARY, OPTIMIZED, Size::Full, 400, &[(Short::Overflow, 50)]),
        held(BINARY, AS_BUILT, Size::Small, 400, &[]),
        held(BINARY, OPTIMIZED, Size::Full, 400, &[]),
        held(SYMBOLIC, AS_BUILT, Size::Full, 400, &[]),
        held(SYMBOLIC, OPTIMIZED, Size::Full, 400, &[]),
    ],
};

impl Tier {
    fn held(&self, leg: Leg, form: Form) -> &Held {
        let row = self.held.iter().find(|held| (held.leg, held.form) == (leg, form));
        row.unwrap_or_else(|| panic!("give {}, {}, a row in each tier's `held`", leg.name(), form.1))
    }
}

impl Held {
    fn may_stop(&self) -> Vec<Short> {
        self.short.iter().map(|(why, _)| *why).collect()
    }
}

/// What shows that λ had to meet a fault. `Fault` says how the programs behind the last three are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Told {
    /// It is in no gap.
    NoGap,
    /// Another value in its place changes a root variable.
    Place,
    /// Another value for its block does.
    Block,
    /// Only the second other value for its block does.
    SecondBlock,
}

/// How many of the faults λ met each has to be the first to show, in either tier. Where one never does, the program behind
/// it is written wrong, and λ could skip a fault it has to meet.
const TOLD: [(Told, u32); 4] = [(Told::NoGap, 20), (Told::Place, 3), (Told::Block, 3), (Told::SecondBlock, 8)];

/// The caps of a machine that has to answer every program: far enough past what one of `MACHINE_RXM_STEPS` takes that only
/// a machine that spins reaches them.
const HAS_TO_ANSWER: TmCaps = TmCaps { steps: 20_000_000, cells: 5_000_000 };

/// How many times its twin's steps a machine may take to reach a fault.
const TO_THE_FAULT: u64 = 10;

/// What one leg was compared on, in one form.
#[derive(Debug, Default)]
struct Count {
    /// Programs and twins whose value it gave.
    values: u32,
    /// The faults it met, where it gave the twin's value.
    faults: u32,
    short: BTreeMap<Short, Vec<Stop>>,
}

/// A program that a leg stopped short on.
#[derive(Debug)]
struct Stop {
    /// Its place in the run.
    place: u32,
    /// Whether it is the twin of the program at that place.
    twin: bool,
    source: String,
}

#[derive(Debug, Default)]
struct Tally {
    legs: BTreeMap<(&'static str, &'static str), Count>,
    /// The faults λ met and had to, by what shows it.
    told: BTreeMap<Told, u32>,
}

impl Count {
    /// Counts a stop on `case`'s program, or on its twin.
    fn stopped(&mut self, why: Short, case: &Case, twin: bool) {
        let source = if twin { case.answers() } else { &case.program }.source.clone();
        self.short.entry(why).or_default().push(Stop { place: case.place, twin, source });
    }
}

/// One program as the legs are given it.
struct Case<'a> {
    place: u32,
    program: Compiled,
    /// Where the reference faults: the fault, its text, and the program's twin.
    fault: Option<(&'a Fault, String, Compiled)>,
    /// The fault that the program holds and the reference goes round.
    unreached: Option<&'a Fault>,
    /// The reference's value of `answers`.
    value: Value,
}

impl<'a> Case<'a> {
    fn new(place: u32, generated: &'a Generated) -> Result<Self, String> {
        let program = compiled(&generated.source)?;
        let (fault, value) = match (reference(&program), &generated.fault) {
            (Ok(value), _) => (None, value),
            (Err(message), None) => {
                return Err(format!("the reference faults with {message:?}, and no fault was placed"));
            }
            (Err(message), Some(fault)) => {
                let twin = compiled(&fault.twin)?;
                let value = reference(&twin).map_err(|e| format!("the twin faults with {e:?}"))?;
                (Some((fault, message, twin)), value)
            }
        };
        let unreached = generated.fault.as_ref().filter(|_| fault.is_none());
        let (ty, defs) = peel(&program.ty);
        if !fits(&value, ty, defs.unwrap_or(&TyDefs::new())) {
            return Err(format!("the reference's {value:?} does not fit {ty:?}"));
        }
        Ok(Case { place, program, fault, unreached, value })
    }

    /// The program every leg must give `value` for: the twin of one that faults.
    fn answers(&self) -> &Compiled {
        self.fault.as_ref().map_or(&self.program, |(.., twin)| twin)
    }

    /// Whether `got` is the value of `answers`, counted: `false` where the leg stopped short as it may.
    fn gives(&self, got: &Answer<Value>, held: &Held, count: &mut Count) -> Result<bool, String> {
        let short = got
            .agrees(&Ok(self.value.clone()), &held.may_stop())
            .map_err(|e| if self.fault.is_some() { format!("on the twin, {e}") } else { e })?;
        match short {
            Some(why) => count.stopped(why, self, self.fault.is_some()),
            None => count.values += 1,
        }
        Ok(short.is_none())
    }
}

/// What shows that λ had to meet `fault`: that it is in no gap, or that a root variable reads its place or its block, as λ
/// works each of those out before it goes on. `Fault` says what its programs show. Where they agree on every variable they
/// prove nothing, since a program can read the place and answer alike: that excuses λ, and the ceiling on
/// `Short::Skipped` bounds how often.
fn lambda_must_meet(generated: &Generated, fault: &Fault) -> Result<Option<Told>, String> {
    if fault.gap.is_none() {
        return Ok(Some(Told::NoGap));
    }
    let every_variable = |src: &str| reference(&compiled(&answering(src, &generated.roots))?);
    let twin = every_variable(&fault.twin)?;
    for (told, other) in [Told::Place, Told::Block, Told::SecondBlock].into_iter().zip(&fault.others) {
        if every_variable(other)? != twin {
            return Ok(Some(told));
        }
    }
    Ok(None)
}

/// Whether λ, ending in `got` where the reference faults, met the fault: `false` when it answered as a gap lets
/// it, with the value of the program's twin.
fn lambda_met(generated: &Generated, fault: &Fault, twin: &Value, got: &Answer<Value>) -> Result<bool, String> {
    match got {
        Answer::Short(Short::Cap) => Ok(true),
        Answer::Value(value) if value == twin && lambda_must_meet(generated, fault)?.is_none() => Ok(false),
        _ => Err(format!("λ missed a fault it had to meet: it gives {got:?}, and the twin {twin:?}")),
    }
}

fn on_lambda(case: &Case, generated: &Generated, tier: &Tier, tally: &mut Tally) -> Result<(), String> {
    let count = tally.legs.entry((Leg::Lambda.name(), AS_BUILT.1)).or_default();
    // λ runs to the cap at a fault it meets, and takes about the twin's steps past one it skips. So the twin is tried under
    // a short cap first, and the fault is given twice the one the twin fitted in.
    let mut steps = tier.lambda_steps / 8;
    let mut got = lambda(case.answers(), steps);
    if got == Answer::Short(Short::Cap) {
        steps = tier.lambda_steps;
        got = lambda(case.answers(), steps);
    }
    if !case.gives(&got, tier.held(Leg::Lambda, AS_BUILT), count)? {
        // λ may only be slow. Its answer to the twin does not rule that out: desugar has it work out a value nothing reads
        // where that may fault, so it can skip in the twin what it works out in the program. So the program gets at
        // least the steps λ has by default.
        if let (Answer::Short(Short::Cap), Some(fault)) = (&got, case.unreached)
            && matches!(lambda(&compiled(&fault.twin)?, steps), Answer::Value(_))
            && lambda(&case.program, (2 * steps).max(MAX_REDUCTION_STEPS)) == got
        {
            return Err(format!("the reference goes round the fault, to {:?}, and λ runs it", case.value));
        }
        return Ok(());
    }
    let Some((fault, ..)) = &case.fault else { return Ok(()) };
    if lambda_met(generated, fault, &case.value, &lambda(&case.program, 2 * steps))? {
        count.faults += 1;
        if let Some(told) = lambda_must_meet(generated, fault)? {
            *tally.told.entry(told).or_default() += 1;
        }
    } else {
        count.stopped(Short::Skipped, case, false);
    }
    Ok(())
}

fn on_rxm(case: &Case, form: Form, tier: &Tier, tally: &mut Tally) -> Result<(), String> {
    let count = tally.legs.entry((Leg::Rxm.name(), form.1)).or_default();
    let ty = &case.program.ty;
    case.gives(&rxm(&lowered(case.answers(), form.0)?, ty), tier.held(Leg::Rxm, form), count)?;
    if let Some((_, message, _)) = &case.fault {
        rxm(&lowered(&case.program, form.0)?, ty).agrees(&Err(message.clone()), &[])?;
        count.faults += 1;
    }
    Ok(())
}

fn on_machine(kind: MachineKind, case: &Case, form: Form, tier: &Tier, tally: &mut Tally) -> Result<(), String> {
    let count = tally.legs.entry((kind.name(), form.1)).or_default();
    let held = tier.held(Leg::Machine(kind), form);
    let ty = &case.program.ty;
    let program = lowered(case.answers(), form.0)?;
    let caps = if held.may_stop().contains(&Short::Cap) { tier.machine } else { HAS_TO_ANSWER };
    let (got, steps) = machine(&program, form.0, kind, ty, caps);
    if !case.gives(&got, held, count)? {
        // A machine that is only slow is never in a state it stays in.
        if got == Answer::Short(Short::Cap) && past_the_fault(&program, form.0, kind, ty, caps).is_none() {
            let on = if case.fault.is_some() { "on the twin, " } else { "" };
            return Err(format!("{on}the reference gives {:?}, and this leg stays at a fault", case.value));
        }
        return Ok(());
    }
    if let Some((_, message, _)) = &case.fault {
        // Up to the fault the two programs run alike.
        let caps = TmCaps { steps: steps.saturating_mul(TO_THE_FAULT), ..caps };
        if let Some(end) = past_the_fault(&lowered(&case.program, form.0)?, form.0, kind, ty, caps) {
            return Err(format!("the reference faults with {message:?}, and this leg goes past that: {end}"));
        }
        count.faults += 1;
    }
    Ok(())
}

/// Holds `leg` to the reference on `case`, in one form.
fn compare(
    (leg, form): (Leg, Form),
    case: &Case,
    generated: &Generated,
    tier: &Tier,
    tally: &mut Tally,
) -> Result<(), String> {
    let run = || match leg {
        Leg::Lambda => on_lambda(case, generated, tier, tally),
        Leg::Rxm => on_rxm(case, form, tier, tally),
        Leg::Machine(kind) => on_machine(kind, case, form, tier, tally),
    };
    caught(run).map_err(|e| format!("{}, {}: {e}\n{}", leg.name(), form.1, leg.command(form.0)))
}

impl Tally {
    fn print(&self) {
        for ((leg, form), Count { values, faults, short }) in &self.legs {
            let short: Vec<_> = short.iter().map(|(why, stops)| format!("{} {why:?}", stops.len())).collect();
            println!("{leg:8} {form:9} {values:5} values {faults:5} faults  short: {}", short.join(", "));
        }
        if !self.told.is_empty() {
            println!("λ had to meet, as shown by: {:?}", self.told);
        }
    }

    /// The bounds of `tier` that a run of `legs` on `programs` broke.
    fn broken(&self, programs: Sweep, legs: &[(Leg, Form)], tier: &Tier) -> Vec<String> {
        let Sweep { programs, seed, size, .. } = programs;
        let small = size.name();
        let mut broken = Vec::new();
        for &(leg, form) in legs {
            for (why, most) in tier.held(leg, form).short {
                let Some(stops) = self.legs[&(leg.name(), form.1)].short.get(why).filter(|stops| stops.len() > *most)
                else {
                    continue;
                };
                let Stop { place, twin, source } = &stops[0];
                let places: Vec<_> = stops.iter().map(|stop| stop.place).collect();
                broken.push(format!(
                    "seed {seed}: {}, {}: {why:?} on {} of {programs} {small}programs, and may {most}: {places:?}\n{}\n{}\n\n\
                     // p.rxt: {small}program {place}{}\n{source}",
                    leg.name(),
                    form.1,
                    stops.len(),
                    leg.shows(*why, tier),
                    leg.command(form.0),
                    if *twin { "'s twin, with a harmless value where that faults" } else { "" },
                ));
            }
            if leg == Leg::Lambda {
                for (told, least) in TOLD {
                    let got = self.told.get(&told).copied().unwrap_or(0);
                    if got < least {
                        broken.push(format!(
                            "seed {seed}: {told:?} was first to show that λ had to meet {got} faults of {programs} \
                             programs, and has to be for {least}. No one program shows that. `Told` says which text of \
                             `Fault` to look at in `programs.rs`.\n"
                        ));
                    }
                }
            }
        }
        broken
    }
}

const PACKAGE: &str = env!("CARGO_PKG_NAME");

/// The most rxm steps of a program the machines run, which few programs pass. A machine takes hundreds or thousands of
/// steps for each, so one long program would reach a cap that only a machine that spins should.
const MACHINE_RXM_STEPS: u64 = 2_000;

/// Whether the tests can use `generated` on the turn of `wanted`. The turn of a kind of fault needs a program that reaches
/// it. On any other, one that goes round its fault is kept: no other shows a leg that runs a fault it should not, or a
/// reference that misses one. A machine finishes only short programs. A program that does not compile is for the check to
/// report, and one that rxm runs for ever for the test of rxm, which takes it.
fn usable(generated: &Generated, wanted: &str, size: Size, tier: &Tier, on_machines: bool) -> bool {
    let answers = generated.fault.as_ref().map_or(&generated.source, |fault| &fault.twin);
    let gives_a_value = |src: &str| compiled(src).is_ok_and(|program| reference(&program).is_ok());
    let too_long = |src: &str| {
        let program = compiled(src).and_then(|program| lowered(&program, RxmForm::AsBuilt));
        program.is_ok_and(|program| {
            let caps = RxmCaps { steps: MACHINE_RXM_STEPS, ..RXM_CAPS };
            size == Size::Small && program.code.len() > tier.small_instructions
                || run_rxm(&program, caps) == RxmRun::HitCap
        })
    };
    !(wanted.starts_with("fault: ") && gives_a_value(&generated.source) || on_machines && too_long(answers))
}

/// Holds `legs`, which run the same programs, to the reference.
fn sweep(tier: &Tier, legs: &[(Leg, Form)]) {
    let Held { programs, size, .. } = *tier.held(legs[0].0, legs[0].1);
    assert!(programs as usize >= CONSTRUCTS.len(), "no leg sees every construct in {programs} programs");
    let programs = Sweep::new(programs, size, tier.slow).unwrap();
    let tally = RefCell::new(Tally::default());
    let on_machines = legs.iter().any(|(leg, _)| matches!(leg, Leg::Machine(_)));
    let run = programs.run(
        PACKAGE,
        |generated, wanted| usable(generated, wanted, size, tier, on_machines),
        |place, generated| {
            let case = Case::new(place, generated)?;
            legs.iter().try_for_each(|&leg| compare(leg, &case, generated, tier, &mut tally.borrow_mut()))
        },
    );
    if let Err(e) = run {
        panic!("{e}");
    }
    let tally = tally.into_inner();
    tally.print();
    let broken = tally.broken(programs, legs, tier);
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

#[test]
fn generated_programs_agree() {
    sweep(&FAST, &[(Leg::Lambda, AS_BUILT), (Leg::Rxm, AS_BUILT), (Leg::Rxm, OPTIMIZED)]);
}

#[test]
fn generated_programs_agree_on_unary() {
    sweep(&FAST, &[(UNARY, OPTIMIZED)]);
    sweep(&FAST, &[(UNARY, AS_BUILT)]);
}

#[test]
fn generated_programs_agree_on_binary() {
    sweep(&FAST, &[(BINARY, OPTIMIZED)]);
    sweep(&FAST, &[(BINARY, AS_BUILT)]);
}

/// Every machine without a test of its own above. These finish the full-size programs as built.
fn other_machines() -> Vec<Leg> {
    MachineKind::ALL.iter().map(|&kind| Leg::Machine(kind)).filter(|leg| ![UNARY, BINARY].contains(leg)).collect()
}

#[test]
fn generated_programs_agree_on_the_other_machines() {
    for leg in other_machines() {
        sweep(&FAST, &[(leg, AS_BUILT), (leg, OPTIMIZED)]);
    }
}

#[test]
#[ignore = "slow tier: 2,000 random programs on λ and rxm"]
fn generated_programs_agree_slow() {
    sweep(&SLOW, &[(Leg::Lambda, AS_BUILT), (Leg::Rxm, AS_BUILT), (Leg::Rxm, OPTIMIZED)]);
}

#[test]
#[ignore = "slow tier: 400 random programs on each machine in each form"]
fn generated_programs_agree_on_the_machines_slow() {
    for leg in [UNARY, BINARY] {
        sweep(&SLOW, &[(leg, OPTIMIZED)]);
        sweep(&SLOW, &[(leg, AS_BUILT)]);
    }
    for leg in other_machines() {
        sweep(&SLOW, &[(leg, AS_BUILT), (leg, OPTIMIZED)]);
    }
}

/// How far a machine may run to work out one operator on two small numbers.
const FOR_ONE_OPERATOR: TmCaps = TmCaps { steps: 100_000, cells: 100_000 };

/// A leg that may reach a cap on a random program may not on these, so an operator that never ends on operands like these
/// fails here by itself, whatever the ceilings. The unary `*` that writes over its first operand is a rule of its own,
/// which nothing here runs.
#[test]
fn every_operator_ends_on_every_machine() {
    let numbers = ["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!="];
    let rows = [
        (
            "Int",
            &numbers[..],
            &[
                ("5", "2"),
                ("2", "5"),
                ("3", "3"),
                ("(-5)", "2"),
                ("5", "(-2)"),
                ("(-3)", "(-3)"),
                ("0", "2"),
                ("0", "(-2)"),
                ("5", "0"),
                ("0", "0"),
                ("(-5)", "0"),
            ][..],
        ),
        ("Nat", &numbers, &[("5", "2"), ("2", "5"), ("3", "3"), ("0", "3"), ("5", "0"), ("0", "0")]),
        ("Bool", &["&&", "||", "==", "!="], &[("true", "true"), ("true", "false"), ("false", "true")]),
    ];
    for (ty, operators, operands) in rows {
        for (op, (a, b)) in operators.iter().flat_map(|op| operands.iter().map(move |pair| (op, pair))) {
            if ["/", "%"].contains(op) && *b == "0" {
                continue;
            }
            // The optimizer works out an operator on two values it knows, and the machine then has none to run. It does not
            // see through `head`.
            let known = compiled(&format!("let a: {ty} = {a}; let b: {ty} = {b}; a {op} b")).unwrap();
            let hidden = compiled(&format!("let a: {ty} = head([{a}]); let b: {ty} = head([{b}]); a {op} b")).unwrap();
            let code = lowered(&hidden, OPTIMIZED.0).unwrap().code;
            let operates = code.iter().any(|instr| matches!(instr, Instr::Bin(..) | Instr::Jz(..)));
            assert!(operates, "the optimizer works out {a} {op} {b} of {ty}");
            let want = reference(&known);
            for (program, form) in [(&known, AS_BUILT), (&known, OPTIMIZED), (&hidden, OPTIMIZED)] {
                let rxm = lowered(program, form.0).unwrap();
                for &kind in MachineKind::ALL {
                    let (got, _) = machine(&rxm, form.0, kind, &program.ty, FOR_ONE_OPERATOR);
                    let on = format!("{}, {}: {a} {op} {b} of {ty}", kind.name(), form.1);
                    assert_eq!(got.agrees(&want, &[]), Ok(None), "{on}");
                }
            }
        }
    }
}

/// `past_the_fault` takes only a machine that stays in one state for a fault. One that runs on to its cap is not at one,
/// and neither is one that answers, or one whose state leads back to itself but reads, writes or moves.
#[test]
fn only_a_machine_that_stays_is_at_a_fault() {
    let turns = "let mut i: Int = 0; while i < 1 { if i < 0 { i += 1; } else { i -= 1; } } i";
    let caps = TmCaps { steps: 20_000, cells: 20_000 };
    for form in FORMS {
        let [faults, answers, turns] =
            ["1 / 0", "3", turns].map(|src| lowered(&compiled(src).unwrap(), form.0).unwrap());
        for &kind in MachineKind::ALL {
            let on = format!("{}, {}", kind.name(), form.1);
            assert_eq!(past_the_fault(&faults, form.0, kind, &Ty::Int, caps), None, "{on}");
            let end = past_the_fault(&answers, form.0, kind, &Ty::Int, caps);
            assert!(end.as_ref().is_some_and(|end| end.starts_with("Halted after ")), "{on}: {end:?}");
            let end = past_the_fault(&turns, form.0, kind, &Ty::Int, caps);
            assert_eq!(end.as_deref(), Some("HitCap after 20000 steps"), "{on}");
        }
    }
    let at = |read, write, to| {
        let rules = vec![Rule { read: vec![read], write: vec![write], moves: vec![to], next: 0 }];
        stays(&Machine { states: vec![State { name: "s".to_owned(), accept: false, rules }], start: 0, tapes: 1 }, 0)
    };
    assert!(at(None, None, Move::S));
    assert!(!at(Some('1'), None, Move::S) && !at(None, Some('1'), Move::S) && !at(None, None, Move::R));
    let at = |writes, moves| {
        let rules = vec![symbolic::Rule { tests: Vec::new(), guard: None, writes, moves, next: 0 }];
        let states = vec![symbolic::State { name: "s".to_owned(), accept: false, rules }];
        symbolic_stays(&symbolic::Machine { tapes: Vec::new(), states, start: 0 }, 0)
    };
    assert!(at(Vec::new(), Vec::new()));
    assert!(!at(vec![(0, symbolic::Write::Blank)], Vec::new()) && !at(Vec::new(), vec![(0, Move::R)]));
}

/// The sweeps hold the programs they run to this too, and most of the programs that judge a fault. This adds the others.
#[test]
fn generated_programs_type_check() {
    let empty = program(&[], Size::Full);
    assert!(reference(&compiled(&empty.source).unwrap()).is_ok(), "{}", empty.source);
    let check = |_, generated: &Generated| {
        compiled(&generated.source)?;
        let Some(Fault { twin, others, .. }) = &generated.fault else { return Ok(()) };
        compiled(twin)?;
        for src in [twin].into_iter().chain(others) {
            compiled(&answering(src, &generated.roots))?;
        }
        Ok(())
    };
    if let Err(e) = Sweep::new(100, Size::Full, false).unwrap().run(PACKAGE, |_, _| true, check) {
        panic!("{e}");
    }
}

/// A panic in a check, or in what picks the programs, fails the program that caused it, however far proptest then shrinks
/// that program.
#[test]
fn a_panic_fails_at_its_own_program() {
    let check = |place, _: &Generated| if place < 3 { Ok(()) } else { panic!("a leg's own") };
    let programs = Sweep { programs: 5, seed: 7, size: Size::Full, slow: false };
    let why = programs.run(PACKAGE, |_, _| true, check).unwrap_err();
    assert!(why.starts_with("program 3 of seed 7: it panicked: a leg's own\n"), "{why}");
    let takes = |_: &Generated, wanted: &str| if wanted == CONSTRUCTS[1] { panic!("the choice's own") } else { true };
    let why = programs.run(PACKAGE, takes, |_, _| Ok(())).unwrap_err();
    assert!(why.starts_with("program 2 of seed 7: it panicked: the choice's own\n"), "{why}");
}

/// Three faults λ misses, in shapes the generator does not write: a value that ends a loop's body, which a
/// statement that always stops does too, and a bare `panic` in a list in a block's `let`. λ's answers here are
/// known to be wrong: `docs/language.md` lists none of them among what λ may skip.
#[test]
fn lambda_misses_these_faults() {
    let three = Answer::Value(Value::Int(3));
    let rows = [
        ("for a in 0..1 { 1 + panic(\"p\"); } 3", "p", three.clone()),
        ("for a in 0..1 { head([]) } 3", "head of empty list", three),
        ("if true { let k = [panic(\"p\")]; } 3", "p", Answer::Unreadable("a normal form".to_owned())),
    ];
    for (src, fault, answer) in rows {
        let program = compiled(src).unwrap();
        assert_eq!(reference(&program), Err(fault.to_owned()), "{src}");
        assert_eq!(
            lambda(&program, FAST.lambda_steps),
            answer,
            "λ no longer misses the fault in `{src}`: delete this row, and let `programs.rs` write the shape"
        );
    }
}

/// λ works out no more of a `Nat` than a comparison needs: nothing of the lesser side of a strict one with 0, and no second
/// side of a `+` whose first settles it. The rows where it answers are known to be wrong: `docs/language.md` lets λ skip
/// the fault in `z * head([])`, and names no comparison. `programs.rs` puts no fault in either place, nor in a `fn` called
/// there.
///
/// The test of a `for` over a range is such a comparison, so λ works the start out before it, but for the value that a
/// block, `if` or `match` there ends with where the end holds a `loop` or an exit. `programs.rs` puts no fault in the
/// start of a range like that which ends at 0.
#[test]
fn lambda_misses_a_fault_that_a_nat_comparison_leaves_out() {
    let comparisons = [
        ("z > head([])", Answer::Value(Value::Int(3))),
        ("head([]) < z", Answer::Value(Value::Int(3))),
        ("z > f((-1))", Answer::Value(Value::Int(3))),
        ("z >= 5 + head([])", Answer::Value(Value::Int(3))),
        ("5 + head([]) <= z", Answer::Value(Value::Int(3))),
        ("z >= head([]) + 5", Answer::Short(Short::Cap)),
        ("z < head([])", Answer::Short(Short::Cap)),
        ("z <= head([])", Answer::Short(Short::Cap)),
        ("z >= head([])", Answer::Short(Short::Cap)),
        ("head([]) <= z", Answer::Short(Short::Cap)),
    ]
    .map(|(test, answer)| (format!("let b: Bool = {test};"), answer));
    let ranges = [
        ("({ head([]) })..(loop { break z; })", Answer::Value(Value::Int(3))),
        ("({ head([]) })..=(loop { break z; })", Answer::Short(Short::Cap)),
        ("({ head([]) })..(loop { break 1; })", Answer::Short(Short::Cap)),
        ("({ head([]) })..z", Answer::Short(Short::Cap)),
        ("head([])..(loop { break z; })", Answer::Short(Short::Cap)),
    ]
    .map(|(range, answer)| (format!("for a in {range} {{ }}"), answer));
    for (statement, answer) in comparisons.into_iter().chain(ranges) {
        let f = "fn f(p: Int) -> Nat { if p < 0 { head([]) } else { 0 } }";
        let program = compiled(&format!("{f} let z: Nat = 0; {statement} let r: Nat = f(1); 3")).unwrap();
        assert_eq!(reference(&program), Err("head of empty list".to_owned()), "{statement}");
        assert_eq!(
            lambda(&program, FAST.lambda_steps),
            answer,
            "λ on `{statement}` changed: if it meets every fault, delete this test and what bars its faults in `programs.rs`"
        );
    }
}

/// No generated program needs more than 64 bits, so a machine whose fields hold them and overflows is wrong. Only
/// unary has no room for some of what a program holds.
#[test]
fn only_unary_may_stop_short_by_overflowing() {
    let program = compiled("9223372036854775807 + 1").unwrap();
    for form in FORMS {
        let rxm = lowered(&program, form.0).unwrap();
        for &kind in MachineKind::ALL {
            let on = format!("{}, {}", kind.name(), form.1);
            let (got, _) = machine(&rxm, form.0, kind, &program.ty, FAST.machine);
            assert_eq!(got, Answer::Short(Short::Overflow), "{on}");
            let agrees = got.agrees(&Ok(Value::Int(0)), &FAST.held(Leg::Machine(kind), form).may_stop());
            assert_eq!(agrees.is_ok(), kind == MachineKind::Unary, "{on}: {agrees:?}");
        }
    }
}

/// `sort` reads its receiver, so λ must meet the fault although a method's receiver is a gap: the program's answer
/// leaves `b` out, and only the two twins' values of `b` tell.
#[test]
fn a_tag_excuses_no_fault_the_program_reads() {
    let with = |value: &str| {
        format!("let b: List<Int> = ({{ let t: List<Int> = {value}; t }}).sort();\nlet out: Int = 3;\n(out, 1)\n")
    };
    let generated = Generated {
        source: with("({ let t: List<Int> = [4]; let _ = 1 / 0; t })"),
        fault: Some(Fault { twin: with("[4]"), gap: Some(Gap::Argument), others: vec![with("[]")] }),
        roots: vec!["b".to_owned(), "out".to_owned()],
        constructs: std::collections::BTreeSet::new(),
    };
    let fault = generated.fault.as_ref().unwrap();
    assert_eq!(reference(&compiled(&generated.source).unwrap()), Err("division by zero".to_owned()));
    let answer = reference(&compiled("(3, 1)").unwrap()).unwrap();
    assert_eq!(reference(&compiled(&fault.twin).unwrap()), Ok(answer.clone()));
    let met = lambda_met(&generated, fault, &answer, &Answer::Value(answer.clone()));
    assert!(met.as_ref().is_err_and(|e| e.starts_with("λ missed a fault")), "{met:?}");
}

/// λ skips a fault in the body of a `fn` whose call sits in a gap, be it an argument nothing reads, a part of a
/// calculation or a statement that can `return`, and meets the same fault where a `let` holds the call. `programs.rs`
/// gives them these tags.
#[test]
fn a_fault_in_a_fn_may_be_skipped_only_where_its_call_is_unread() {
    let f = "fn f(b: Bool, k: Int) -> Int { if b { 1 } else { k } }\n";
    let exits = "fn f(n: Int) -> Int { if n > 5 { return 1; } else { g(0) }; 3 }\n";
    let through = "fn h(n: Int) -> Int { g(n) }\n";
    let rows = [
        ("Int", f, "let out: Int = f(true, g(0));", vec!["out"], Some(Gap::Argument), false),
        ("Int", "", "let out: Int = (1, g(0)).0;", vec!["out"], Some(Gap::Part), false),
        ("Nat", "", "let z: Nat = 0;\nlet out: Nat = z * g(0);", vec!["z", "out"], Some(Gap::Part), false),
        ("Int", exits, "let out: Int = f(0);", vec!["out"], Some(Gap::Exit), false),
        ("Int", through, "let out: Int = (1, h(0)).0;", vec!["out"], Some(Gap::Part), false),
        ("Int", "", "let r: Int = g(0);\nlet out: Int = 3;", vec!["r", "out"], None, true),
        ("Int", through, "let r: Int = h(0);\nlet out: Int = 3;", vec!["r", "out"], None, true),
    ];
    for (ty, fns, calls, roots, gap, meets) in rows {
        let with = |value: &str| format!("fn g(n: {ty}) -> {ty} {{ {value} + n }}\n{fns}{calls}\n(out, 1)\n");
        let generated = Generated {
            source: with("head([])"),
            fault: Some(Fault { twin: with("0"), gap, others: vec![with("1")] }),
            roots: roots.into_iter().map(str::to_owned).collect(),
            constructs: std::collections::BTreeSet::new(),
        };
        let fault = generated.fault.as_ref().unwrap();
        let program = compiled(&generated.source).unwrap();
        assert_eq!(reference(&program), Err("head of empty list".to_owned()), "{calls}");
        assert_eq!(lambda_must_meet(&generated, fault).map(|told| told.is_some()), Ok(meets), "{calls}");
        let twin = reference(&compiled(&fault.twin).unwrap()).unwrap();
        let got = lambda(&program, FAST.lambda_steps);
        assert_eq!(lambda_met(&generated, fault, &twin, &got), Ok(meets), "{calls}: {got:?}");
        let skipped = lambda_met(&generated, fault, &twin, &Answer::Value(twin.clone()));
        assert_eq!(skipped.is_err(), meets, "{calls}: {skipped:?}");
        let wrong = lambda_met(&generated, fault, &twin, &Answer::Value(Value::Nil));
        assert!(wrong.is_err(), "{calls}: a skipped fault gives the twin's value and no other");
    }
}

/// λ works out each statement of a block it reads, so nothing excuses it here, though the program reads no part of what
/// faults: only another value for the whole block changes `n`.
#[test]
fn lambda_meets_a_fault_in_a_statement_of_a_block_it_reads() {
    let rows = [
        (
            "Int",
            "({ let t: List<Int> = [1, 2]; t }).fold(0, |a: Int, b: Int| {})",
            ["({ let y: Int = head([]); 3 })", "({ let y: Int = 0; 3 })", "3", "(-2)"],
        ),
        ("Nat", "{}.len()", ["({ let t: List<Int> = [head([])]; t })", "[0]", "[3]", "({ let t: List<Int> = []; t })"]),
        ("Int", "{}.1", ["({ let t: (Int, Int) = (head([]), 1); t })", "(0, 1)", "(3, 3)", "(-2, -2)"]),
        (
            "List<Int>",
            "{}.take(1)",
            ["({ let t: List<Int> = [1, head([])]; t })", "[1, 0]", "[3]", "({ let t: List<Int> = []; t })"],
        ),
    ];
    for (ty, place, blocks) in rows {
        let [source, twin, first, second] =
            blocks.map(|block| format!("let n: {ty} = {};\n(3, 1)\n", place.replace("{}", block)));
        let program = compiled(&source).unwrap();
        assert_eq!(reference(&program), Err("head of empty list".to_owned()), "{source}");
        assert_eq!(lambda(&program, FAST.lambda_steps), Answer::Short(Short::Cap), "{source}");
        let fault = Fault { twin, gap: Some(Gap::Argument), others: vec![first, second] };
        let roots = vec!["n".to_owned()];
        let generated = Generated { source, fault: None, roots, constructs: std::collections::BTreeSet::new() };
        assert!(lambda_must_meet(&generated, &fault).unwrap().is_some(), "{generated}");
    }
}
