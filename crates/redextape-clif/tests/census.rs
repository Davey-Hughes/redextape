// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
//! No program the app compiles can end the stepper at a `ClifEnd::Trap` or a `ClifEnd::Broken`. A run steps
//! only the instructions of its listing; the lowering emits only `LOWERED`'s opcodes, and the optimiser
//! makes of them no opcode that traps, as below. The census builds both listings of the snapshot corpus and
//! of a fixed sample of random λ programs and finds only the opcodes of `LOWERED` and `OPTIMISED`, and only
//! calls the stepper can make, so a lowering change or a Cranelift release that brings another opcode to one
//! of them, or a call that does not fit its callee, fails here naming the program. Stepping programs and
//! finding none would show only that the programs stepped found none.
//!
//! **WHY NONE OF THE OPCODES TRAPS** in `cranelift-interpreter` 0.137.2, whose `step` traps only at a
//! division or remainder, a memory access or an address computed for one, a `trap` form, `uadd_overflow_trap`,
//! a float-to-integer conversion, a libcall, and a call whose arguments' types differ from the callee's own
//! signature:
//!
//! - `iconst` sets its immediate, `icmp` sets 0 or 1 from two words, and `uextend` widens that to a word;
//! - `uadd_overflow` and `umul_overflow` wrap and set a flag, which `select` reads to pick a word;
//! - `umin` sets the smaller word, `isub`, `iadd` and `ineg` wrap, and `bnot` flips every bit;
//! - `jump` and `brif` go to a block, and `return` leaves the function;
//! - `call` of a runtime import never reaches `step`, since the stepper answers it first; of a subroutine
//!   it passes only words, `I64`, to a signature of words, so no argument's type differs.
//!
//! Cranelift's optimiser at `speed` brings a trap only by turning a `brif` to a block that does nothing but
//! trap into a conditional trap, and no lowered block traps; it rewrites a division only where one is
//! already. Each listing is checked on its own all the same, so an opcode the optimiser brings fails here.
//! The interpreter's `unimplemented!` arms panic, which the worker meets as a throw rather than an end: no
//! opcode here has one but `call`, for a callee named by a known symbol, and the call check below allows
//! only callees the program names. The census checks opcodes against those this release steps without a
//! trap, so a release that makes one of them trap passes it, and only a run that steps that opcode notices:
//! the agreement tests step the corpus, whose listings hold none of `OPTIMISED`'s opcodes, and the last test
//! below steps a program holding each of those.
//!
//! **WHY NO `Broken` END COMES FROM THE CLIF.** Every function passes Cranelift's verifier, so each value
//! is set before it is read and every operand has its type; every block holds an instruction and ends in
//! its one terminator, so a step past any other instruction finds the next; main takes and returns one
//! word; no two functions share a name, which the interpreter's store needs; a runtime call passes the
//! words and takes the result its `Runtime` method has; and a subroutine call names a function of the
//! listing, by the name the interpreter finds it by, with as many words and results as that function's
//! signature has. The stepper's other `Broken` guards answer its own state going wrong, and the one at a
//! cap a runtime method with no refusal setting `hit_cap`, which `caps.rs`'s random moves meet at every
//! runtime call a cap refuses.

// Each test target uses its own part of the shared helpers.
#[allow(dead_code)]
mod common;

use std::collections::{BTreeSet, HashSet};

use common::corpus;
use cranelift_codegen::cursor::{Cursor, FuncCursor};
use cranelift_codegen::ir::types::{I32, I64};
use cranelift_codegen::ir::{AbiParam, ExternalName, Function, Inst, InstBuilder, InstructionData, Opcode};
use cranelift_codegen::settings::{self, Flags};
use cranelift_codegen::verify_function;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use redextape_clif::{ClifEnd, Stepper};
use redextape_core::desugar::desugar;
use redextape_core::diagnostic::Severity;
use redextape_core::parser::parse;
use redextape_core::tm::{DEFAULT_CAPS, Program, lower_program};
use redextape_core::typeck::typecheck;
use redextape_native::{Listing, RtFn, build_listing};

const LISTINGS: [Listing; 2] = [Listing::AsBuilt, Listing::Optimised];

/// The opcodes the lowering emits: all an as-built listing may hold.
const LOWERED: [Opcode; 12] = [
    Opcode::Iconst,
    Opcode::Icmp,
    Opcode::Uextend,
    Opcode::UaddOverflow,
    Opcode::UmulOverflow,
    Opcode::Select,
    Opcode::Umin,
    Opcode::Isub,
    Opcode::Call,
    Opcode::Brif,
    Opcode::Jump,
    Opcode::Return,
];

/// The opcodes Cranelift's optimiser makes of `LOWERED`'s, each with a λ program that brings it out:
/// `0 - b` an `ineg` of the `umin`, `18446744073709551615 - m` a `bnot` of it, `(a - b) == (c - d)` an `iadd`
/// on each side. Every optimised listing the census builds holds only these and `LOWERED`'s. The last
/// returns a comparison, widened by a `uextend` that no corpus program's optimised listing holds.
const OPTIMISED: [(Opcode, &str); 3] = [
    (Opcode::Ineg, "fn neg(b) { 0 - b } neg(5)"),
    (Opcode::Bnot, "fn flip(m) { 18446744073709551615 - m } flip(5)"),
    (Opcode::Iadd, "fn same(a, b, c, d) { (a - b) == (c - d) } same(1, 2, 3, 4)"),
];

/// How many random programs the census builds beside the corpus. It builds and never steps, so a program
/// that would run forever costs no more than one that ends.
const SAMPLE: usize = 256;

/// The release of `cranelift-interpreter` whose `step` the module doc reads.
const INTERPRETER: &str = "0.137.2";

/// The opcodes `listing` may hold.
fn allowed(listing: Listing) -> BTreeSet<String> {
    let optimised = OPTIMISED.iter().map(|&(opcode, _)| opcode).filter(|_| listing == Listing::Optimised);
    LOWERED.into_iter().chain(optimised).map(|opcode| opcode.to_string()).collect()
}

/// What the census found over the programs it has taken.
struct Census {
    /// Per listing, the opcodes seen in it.
    seen: [BTreeSet<String>; 2],
    /// Each thing that could trap or break a run, naming its program and listing.
    faults: Vec<String>,
    flags: Flags,
}

impl Census {
    fn new() -> Census {
        Census { seen: [BTreeSet::new(), BTreeSet::new()], faults: Vec::new(), flags: Flags::new(settings::builder()) }
    }

    /// Both listings of `prog`, named `key` in what it reports. A build error is a fault, not a panic, so the
    /// failure names every program: the optimised build stops at the verifier errors the as-built check names.
    fn take(&mut self, key: &str, prog: &Program) {
        for (i, listing) in LISTINGS.into_iter().enumerate() {
            let funcs = match build_listing(prog, listing) {
                Ok(funcs) => funcs,
                Err(e) => {
                    self.faults.push(format!("{key} {}: does not build: {e:?}", listing.name()));
                    continue;
                }
            };
            let allowed = allowed(listing);
            for fault in listing_faults(&funcs, &self.flags, &allowed, &mut self.seen[i]) {
                self.faults.push(format!("{key} {}: {fault}", listing.name()));
            }
        }
    }

    /// Every fault, and then each opcode of `held` for a listing that the census never saw in that listing
    /// of the programs `of` names, so that programs blind to one cannot pass for a census of it.
    fn problems(&self, of: &str, held: impl Fn(Listing) -> BTreeSet<String>) -> Vec<String> {
        let mut problems = self.faults.clone();
        for (seen, listing) in self.seen.iter().zip(LISTINGS) {
            let unseen: Vec<String> = held(listing).difference(seen).cloned().collect();
            if !unseen.is_empty() {
                problems.push(format!("no {} listing {of} holds {unseen:?}", listing.name()));
            }
        }
        problems
    }
}

/// Everything in `funcs` that could trap or break a run, adding each opcode they hold to `seen`.
fn listing_faults(
    funcs: &[Function],
    flags: &Flags,
    allowed: &BTreeSet<String>,
    seen: &mut BTreeSet<String>,
) -> Vec<String> {
    let mut faults = Vec::new();
    let one_word = |params: &[AbiParam]| params.len() == 1 && params[0].value_type == I64;
    match funcs.first() {
        // `Stepper::start` enters main with the runtime pointer alone, and `main_returned` reads one word.
        Some(main) if !one_word(&main.signature.params) || !one_word(&main.signature.returns) => {
            faults.push(format!("main is {}", main.signature));
        }
        Some(_) => {}
        None => faults.push("there is no main function".to_string()),
    }
    let mut names = HashSet::new();
    for func in funcs {
        if !names.insert(func.name.to_string()) {
            faults.push(format!("two functions are named {}", func.name));
        }
        if let Err(errors) = verify_function(func, flags) {
            faults.push(format!("{} fails the verifier: {errors}", func.name));
        }
        if func.layout.entry_block().is_none() {
            faults.push(format!("{} has no blocks", func.name));
        }
        for block in func.layout.blocks() {
            if func.layout.first_inst(block).is_none() {
                faults.push(format!("{}'s {block} is empty", func.name));
            }
            for inst in func.layout.block_insts(block) {
                let opcode = func.dfg.insts[inst].opcode().to_string();
                if !allowed.contains(&opcode) {
                    faults.push(format!("{} holds {}", func.name, func.dfg.display_inst(inst)));
                }
                seen.insert(opcode);
                if let Some(fault) = call_fault(funcs, func, inst) {
                    faults.push(format!("{}'s {}: {fault}", func.name, func.dfg.display_inst(inst)));
                }
            }
        }
    }
    faults
}

/// Why `inst` in `func`, if a call, could not be stepped: it can be if it calls a runtime import with the words and
/// result its `Runtime` method has, or one of `funcs` with that function's own count of words and results, all words.
/// The stepper writes a word into a call's result whatever its type.
fn call_fault(funcs: &[Function], func: &Function, inst: Inst) -> Option<String> {
    let InstructionData::Call { func_ref, .. } = func.dfg.insts[inst] else {
        return None;
    };
    let (args, results) = (func.dfg.inst_args(inst), func.dfg.inst_results(inst));
    if let Some(value) = args.iter().chain(results).find(|&&value| func.dfg.value_type(value) != I64) {
        return Some(format!("{value} is no word"));
    }
    let ext = &func.dfg.ext_funcs[func_ref];
    // The interpreter finds a subroutine by the name its import displays as.
    let name = ext.name.display(Some(&func.params)).to_string();
    let ExternalName::User(user) = &ext.name else {
        return Some(format!("{name} is no function of the program"));
    };
    // `build_clif` numbers the runtime imports first, in `RtFn::ALL`'s order, as the stepper reads them.
    if let Some(&import) = RtFn::ALL.get(func.params.user_named_funcs()[*user].index as usize) {
        let fits = args.len() == import.word_params() + 1 && results.len() == usize::from(import.returns_word());
        return (!fits).then(|| format!("{import:?} takes {} words", import.word_params()));
    }
    let Some(callee) = funcs.iter().find(|f| f.name.to_string() == name) else {
        return Some(format!("{name} is not in the listing"));
    };
    let sig = &callee.signature;
    let fits = args.len() == sig.params.len()
        && results.len() == sig.returns.len()
        && sig.params.iter().chain(&sig.returns).all(|p| p.value_type == I64);
    (!fits).then(|| format!("{name} is {sig}"))
}

/// The comparisons a λ program can write.
const COMPARISONS: [&str; 6] = ["<", "<=", ">", ">=", "==", "!="];

/// The arithmetic a λ program can write.
const ARITHMETIC: [&str; 3] = ["+", "-", "*"];

/// Numbers the optimiser rewrites around: 0 and 1 as identities, small numbers and powers of two and
/// their neighbours, and the largest word, where saturating arithmetic stops.
const EDGES: [u64; 9] = [0, 1, 2, 3, 8, 63, 64, 1 << 32, u64::MAX];

/// What a sampled program returns: a number, a bool, a list of numbers, a list of bools, or a function.
const RESULTS: [&str; 5] = ["a + c + head(l)", "b", "l", "map(l, |x| test(x, k))", "add"];

/// A number over `vars`, which may be empty, from arithmetic, conditionals, calls of `mix`, list reads, and `*` and the
/// comparisons, which `arb_expr_below` leaves out for its other callers.
fn int_over(vars: &'static [&'static str]) -> BoxedStrategy<String> {
    let number = prop_oneof![
        (0u64..1000).prop_map(|n| n.to_string()),
        prop::sample::select(&EDGES[..]).prop_map(|n| n.to_string()),
    ];
    let leaf = if vars.is_empty() {
        number.boxed()
    } else {
        prop_oneof![number, prop::sample::select(vars).prop_map(str::to_string)].boxed()
    };
    leaf.prop_recursive(3, 12, 3, |inner| {
        let condition = (inner.clone(), prop::sample::select(&COMPARISONS[..]), inner.clone())
            .prop_map(|(a, op, b)| format!("{a} {op} {b}"));
        prop_oneof![
            (inner.clone(), prop::sample::select(&ARITHMETIC[..]), inner.clone())
                .prop_map(|(a, op, b)| format!("({a} {op} {b})")),
            (condition, inner.clone(), inner.clone()).prop_map(|(c, a, b)| format!("if {c} {{ {a} }} else {{ {b} }}")),
            (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("mix({a}, {b})")),
            (inner.clone(), inner).prop_map(|(a, b)| format!("head([{a}, {b}])")),
        ]
    })
    .boxed()
}

/// A program defining a function of numbers, a comparison a function returns as a value, a recursive map,
/// a loop, and a closure that may read a mutable variable, which then makes a box. It calls each but `mix`,
/// which only a drawn expression calls, and returns one of `RESULTS`.
fn arb_program() -> impl Strategy<Value = String> {
    let test = (int_over(&["a", "b"]), prop::sample::select(&COMPARISONS[..]), int_over(&["a", "b"]))
        .prop_map(|(a, op, b)| format!("{a} {op} {b}"));
    let bindings = (int_over(&[]), int_over(&["k"]), int_over(&["x", "k", "m"]), int_over(&["k", "m"]));
    let args = prop::collection::vec(int_over(&["k", "m"]), 6);
    (int_over(&["a", "b"]), test, bindings, args, prop::sample::select(&RESULTS[..])).prop_map(
        |(mix, test, (k, m, add, m_again), args, result)| {
            format!(
                "fn mix(a, b) {{ {mix} }}\n\
                 fn test(a, b) {{ {test} }}\n\
                 fn map(xs, f) {{ if is_empty(xs) {{ nil }} else {{ cons(f(head(xs)), map(tail(xs), f)) }} }}\n\
                 fn count(n) {{ let mut i = 0; let mut t = 0; while i < n {{ t = t + i; i = i + 1; }} t }}\n\
                 let k = {k};\n\
                 let mut m = {m};\n\
                 let add = |x| {add};\n\
                 m = {m_again};\n\
                 let a = add({});\n\
                 let l = map([{}, {}], add);\n\
                 let b = test({}, {});\n\
                 let c = count({});\n\
                 {result}\n",
                args[0], args[1], args[2], args[3], args[4], args[5]
            )
        },
    )
}

/// `SAMPLE` programs from `arb_program` under proptest's fixed seed, so that every run builds the same ones
/// and what the census sees does not change from run to run.
fn sample() -> Vec<String> {
    let mut runner = TestRunner::deterministic();
    let strategy = arb_program();
    (0..SAMPLE).map(|_| strategy.new_tree(&mut runner).unwrap().current()).collect()
}

/// `src` parsed, type-checked and lowered, as the app compiles a program before its rxm leg runs.
fn compiled(src: &str) -> Program {
    let (ast, diagnostics) = parse(src);
    assert!(diagnostics.is_empty(), "parse diagnostics {diagnostics:?} in\n{src}");
    let ast = ast.unwrap();
    let errors: Vec<_> = typecheck(&ast).into_iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errors.is_empty(), "type errors {errors:?} in\n{src}");
    lower_program(&desugar(&ast)).unwrap_or_else(|e| panic!("{e:?} lowering\n{src}"))
}

/// Whether any function of `funcs` holds `opcode`.
fn holds(funcs: &[Function], opcode: Opcode) -> bool {
    funcs.iter().any(|func| {
        let mut insts = func.layout.blocks().flat_map(|block| func.layout.block_insts(block));
        insts.any(|inst| func.dfg.insts[inst].opcode() == opcode)
    })
}

/// The census passes a release that makes an allowed opcode trap, so only the module doc's reading of `step` says
/// none traps, and only of `INTERPRETER`. Cargo gives a test no dependency's version, so it reads the lockfile.
#[test]
fn the_lockfile_holds_the_interpreter_release_the_doc_reads() {
    let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock")).unwrap();
    let locked: Vec<&str> = lock
        .split("[[package]]")
        .filter(|block| block.lines().any(|line| line == "name = \"cranelift-interpreter\""))
        .filter_map(|block| block.lines().find_map(|line| line.strip_prefix("version = ")))
        .map(|version| version.trim_matches('"'))
        .collect();
    assert_eq!(
        locked,
        [INTERPRETER],
        "Cargo.lock holds cranelift-interpreter {locked:?}, not {INTERPRETER}: re-read the new release's `step` \
         against this file's doc, which says why none of `LOWERED`'s and `OPTIMISED`'s opcodes traps and why no \
         `Broken` end comes from the CLIF, then name that release in the doc and in `INTERPRETER`"
    );
}

/// The corpus with `OPTIMISED`'s programs must see every opcode each listing may hold, and the sample each of
/// `LOWERED`'s in both, so neither half goes blind to a lowered opcode behind the other. Random programs seldom hold
/// the patterns of the optimiser's own; `OPTIMISED`'s programs hold each.
#[test]
fn every_listing_holds_only_opcodes_and_calls_the_stepper_steps() {
    let mut fixed = Census::new();
    for (key, prog) in corpus() {
        fixed.take(&key, &prog);
    }
    for (opcode, src) in OPTIMISED {
        fixed.take(&format!("the {opcode} program"), &compiled(src));
    }
    let mut sampled = Census::new();
    for (i, src) in sample().iter().enumerate() {
        sampled.take(&format!("sample {i}:\n{src}\n"), &compiled(src));
    }
    let lowered = |_| allowed(Listing::AsBuilt);
    let problems =
        [fixed.problems("of the corpus and `OPTIMISED`", allowed), sampled.problems("of the sample", lowered)].concat();
    assert!(problems.is_empty(), "{} problems:\n  {}", problems.len(), problems.join("\n  "));
}

/// Each program `OPTIMISED` names brings out its opcode in the optimised listing and not in the as-built one.
#[test]
fn the_optimiser_makes_each_of_its_opcodes_from_the_lowerings() {
    for (opcode, src) in OPTIMISED {
        let prog = compiled(src);
        for listing in LISTINGS {
            let made = holds(&build_listing(&prog, listing).unwrap(), opcode);
            assert_eq!(made, listing == Listing::Optimised, "{src}: does the {} listing hold {opcode}", listing.name());
        }
    }
}

/// No corpus program's optimised listing holds an opcode of `OPTIMISED`, so the agreement tests never step
/// one; each program here runs its optimised listing to the end its as-built one reaches.
#[test]
fn each_optimiser_opcode_steps_to_the_as_built_listings_end() {
    for (opcode, src) in OPTIMISED {
        let prog = compiled(src);
        let [built, optimised] = LISTINGS.map(|listing| {
            let funcs = build_listing(&prog, listing).unwrap();
            let mut stepper = Stepper::new(&funcs, DEFAULT_CAPS);
            stepper.run(u64::MAX);
            stepper.status().cloned()
        });
        assert!(matches!(built, Some(ClifEnd::Ran(_))), "{src}: the as-built listing ends {built:?}");
        assert_eq!(optimised, built, "{src}: the optimised listing, which holds {opcode}");
    }
}

/// The as-built listing of `OPTIMISED`'s `neg`: main, which calls the runtime and the subroutine `neg`, then
/// `neg`. Each case below changes one thing in it by hand, so it must have no fault to begin with.
fn clean_listing() -> Vec<Function> {
    let funcs = build_listing(&compiled(OPTIMISED[0].1), Listing::AsBuilt).unwrap();
    assert_eq!(funcs.len(), 2, "main and `neg`");
    assert_eq!(faults_of(&funcs), Vec::<String>::new(), "the listing before any change");
    funcs
}

/// What the census finds in `funcs` as an as-built listing.
fn faults_of(funcs: &[Function]) -> Vec<String> {
    listing_faults(funcs, &Flags::new(settings::builder()), &allowed(Listing::AsBuilt), &mut BTreeSet::new())
}

/// Panics unless the census finds `fault`, word for word, in `funcs`.
fn assert_finds(funcs: &[Function], fault: &str) {
    let faults = faults_of(funcs);
    assert!(faults.iter().any(|f| f == fault), "the census must find `{fault}`; it found {faults:#?}");
}

/// The first call in `func` of the import that displays as `name`.
fn call_of(func: &Function, name: &str) -> Inst {
    let mut insts = func.layout.blocks().flat_map(|block| func.layout.block_insts(block));
    insts
        .find(|&inst| match func.dfg.insts[inst] {
            InstructionData::Call { func_ref, .. } => {
                func.dfg.ext_funcs[func_ref].name.display(Some(&func.params)).to_string() == name
            }
            _ => false,
        })
        .unwrap_or_else(|| panic!("{} calls no {name}", func.name))
}

/// What the census says of `inst`, a call in `func`, when `call_fault` answers `fault`.
fn call_message(func: &Function, inst: Inst, fault: &str) -> String {
    format!("{}'s {}: {fault}", func.name, func.dfg.display_inst(inst))
}

/// A listing with no function has no main for `Stepper::start` to enter.
#[test]
fn the_census_finds_a_listing_with_no_main_function() {
    let mut funcs = clean_listing();
    funcs.clear();
    assert_finds(&funcs, "there is no main function");
}

/// `neg` twice: the interpreter's store finds a function by its name, so the second could never be called.
#[test]
fn the_census_finds_two_functions_of_one_name() {
    let mut funcs = clean_listing();
    funcs.push(funcs[1].clone());
    assert_finds(&funcs, &format!("two functions are named {}", funcs[1].name));
}

/// `neg` with every block taken out of its layout: a call to it would find no instruction to step.
#[test]
fn the_census_finds_a_function_with_no_blocks() {
    let mut funcs = clean_listing();
    let neg = &mut funcs[1];
    let blocks: Vec<_> = neg.layout.blocks().collect();
    for block in blocks {
        neg.layout.remove_block_and_insts(block);
    }
    assert_finds(&funcs, &format!("{} has no blocks", funcs[1].name));
}

/// `neg` with a block that holds no instruction, so a step into it would find none. The verifier refuses the
/// same listing in its own words, so the case asks for the census's.
#[test]
fn the_census_finds_an_empty_block() {
    let mut funcs = clean_listing();
    let neg = &mut funcs[1];
    let block = neg.dfg.make_block();
    neg.layout.append_block(block);
    assert_finds(&funcs, &format!("{}'s {block} is empty", funcs[1].name));
}

/// Main's call of `neg` passing a 32-bit value where the stepper reads and writes only words.
#[test]
fn the_census_finds_a_call_of_a_value_that_is_no_word() {
    let mut funcs = clean_listing();
    let neg = funcs[1].name.to_string();
    let main = &mut funcs[0];
    let call = call_of(main, &neg);
    let narrow = FuncCursor::new(main).at_inst(call).ins().iconst(I32, 5);
    main.dfg.inst_args_mut(call)[1] = narrow;
    let fault = call_message(main, call, &format!("{narrow} is no word"));
    assert_finds(&funcs, &fault);
}

/// Main's call of `neg` made by a name that is no user name, so the interpreter finds no function of the
/// program by it.
#[test]
fn the_census_finds_a_call_of_no_function_of_the_program() {
    let mut funcs = clean_listing();
    let neg = funcs[1].name.to_string();
    let main = &mut funcs[0];
    let call = call_of(main, &neg);
    let InstructionData::Call { func_ref, .. } = main.dfg.insts[call] else { unreachable!() };
    main.dfg.ext_funcs[func_ref].name = ExternalName::testcase("neg");
    let name = main.dfg.ext_funcs[func_ref].name.display(Some(&main.params)).to_string();
    let fault = call_message(main, call, &format!("{name} is no function of the program"));
    assert_finds(&funcs, &fault);
}

/// Main's call of `Leave`, which takes no word after the runtime, passing one: the stepper answers a runtime
/// call with the words its `Runtime` method takes.
#[test]
fn the_census_finds_a_runtime_call_with_the_wrong_count_of_words() {
    let mut funcs = clean_listing();
    let main = &mut funcs[0];
    let leave = RtFn::ALL.iter().position(|&import| import == RtFn::Leave).unwrap();
    let old = call_of(main, &format!("u0:{leave}"));
    let InstructionData::Call { func_ref, .. } = main.dfg.insts[old] else { unreachable!() };
    let runtime = main.dfg.inst_args(old)[0];
    let mut cursor = FuncCursor::new(main).at_inst(old);
    let call = cursor.ins().call(func_ref, &[runtime, runtime]);
    cursor.remove_inst();
    let fault = call_message(main, call, "Leave takes 0 words");
    assert_finds(&funcs, &fault);
}

/// Main's call of `neg` with `neg` left out of the listing, so the interpreter has no function by that name.
#[test]
fn the_census_finds_a_call_of_a_function_not_in_the_listing() {
    let mut funcs = clean_listing();
    let neg = funcs.pop().unwrap().name.to_string();
    let call = call_of(&funcs[0], &neg);
    assert_finds(&funcs, &call_message(&funcs[0], call, &format!("{neg} is not in the listing")));
}
