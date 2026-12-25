// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here, as in `redextape-clif`'s tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
#![cfg(feature = "llvm-jit")]
//! The stepper against LLVM's own JIT, which compiles the module inkwell builds, the one the stepper's module
//! prints as. `agreement.rs` compares the same runs with Cranelift's JIT, which needs no LLVM.

// Each test target uses its own part of the shared helpers.
#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;

use common::{
    TIGHT, agrees, corpus, every_form, faulting, forms_run, run_to_end, short, signed_faults, signed_programs,
    unsigned_programs,
};
use redextape_core::tm::{Caps, DEFAULT_CAPS, Instr, Program};
use redextape_native::{NativeRun, OptLevel, llvm};

/// Each of `programs` run by the JIT and stepped under `caps`: how many the JIT ends `Ran`, `Fault` and `HitCap`.
/// Fails naming each run that the stepper ends otherwise.
fn compare<'p>(programs: impl IntoIterator<Item = &'p (String, Program)>, caps: Caps) -> [usize; 3] {
    let mut disagreeing = Vec::new();
    let mut ends = [0; 3];
    for (key, prog) in programs {
        let jit = llvm::compile_and_run(prog, caps, OptLevel::O0);
        match jit {
            NativeRun::Ran(_) => ends[0] += 1,
            NativeRun::Fault(_) => ends[1] += 1,
            NativeRun::HitCap => ends[2] += 1,
            NativeRun::LowerError(_) => {}
        }
        let (end, _) = run_to_end(prog, caps);
        if !agrees(&end, &jit) {
            disagreeing.push(format!("{key} under {caps:?}: {}; the JIT {}", short(&end), short(&jit)));
        }
    }
    assert!(disagreeing.is_empty(), "{} runs disagree:\n  {}", disagreeing.len(), disagreeing.join("\n  "));
    ends
}

#[test]
fn the_stepper_ends_where_llvms_jit_does() {
    let programs = corpus();
    assert_eq!(compare(&programs, TIGHT), [59, 2, 20], "the JIT's Ran, Fault and HitCap");
    let quick = programs.iter().filter(|(key, _)| !key.starts_with("measure-"));
    assert_eq!(compare(quick, DEFAULT_CAPS), [74, 2, 0], "the JIT's Ran, Fault and HitCap");
}

/// The signed programs, the unsigned comparisons and every instruction that can fault. No snapshot divides, fails by
/// `fail` or compares by `ult`, `ule` or `uge`, so without these the stepper would step those forms unchecked by
/// LLVM. With the snapshots, they run every form there is.
#[test]
fn the_stepper_ends_where_llvms_jit_does_on_every_form() {
    let mut programs = signed_programs();
    programs.extend(unsigned_programs());
    programs.extend(signed_faults().into_iter().map(|(name, _, prog)| (name, prog)));
    for (name, mut code, last) in faulting() {
        code.extend([last, Instr::Halt]);
        programs.push((name.to_string(), Program { code, labels: vec![] }));
    }
    assert_eq!(compare(&programs, DEFAULT_CAPS), [105, 31, 0], "the JIT's Ran, Fault and HitCap");
    programs.extend(corpus().into_iter().filter(|(key, _)| !key.starts_with("measure-")));
    let ran: BTreeSet<String> = programs.iter().flat_map(|(_, prog)| forms_run(prog)).collect();
    assert_eq!(ran, every_form());
}
