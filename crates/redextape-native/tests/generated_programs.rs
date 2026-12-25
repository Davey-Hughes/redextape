//! The random programs of `redextape-core`'s test file of this name, on Cranelift: as built at
//! `OptLevel::O0` and optimized at `O3`, each held to the reference's value or its fault's text.
//!
//! That file's note on what such a test cannot see holds here too: both sides run the same `Core`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
#![cfg(feature = "cranelift")]

use redextape_core::desugar::desugar;
use redextape_core::parser::parse;
use redextape_core::tm::{DEFAULT_CAPS, RxmForm, decode_rxm_ty_opaque, lower_program_as};
use redextape_core::typeck::result_type;
use redextape_core::value::Value;
use redextape_core::{RunError, run};
use redextape_native::{NativeRun, OptLevel, jit};
use redextape_test_support::programs::{Answer, CONSTRUCTS, Generated, Short, Size, Sweep, caught};
use std::cell::Cell;

const FORMS: [(RxmForm, OptLevel, &str); 2] =
    [(RxmForm::AsBuilt, OptLevel::O0, "as built"), (RxmForm::Optimized, OptLevel::O3, "optimized")];

fn cranelift(src: &str, form: RxmForm, opt: OptLevel) -> Result<Answer<Value>, String> {
    let program = parse(src).0.ok_or("it parses")?;
    let ty = result_type(&program).map_err(|e| format!("{e:?}\n{src}"))?;
    let lowered = match lower_program_as(&desugar(&program), form) {
        Ok(lowered) => lowered,
        Err(e) => return Ok(Answer::Refused(format!("{e:?}"))),
    };
    Ok(match jit::compile_and_run(&lowered, DEFAULT_CAPS, opt) {
        NativeRun::Ran(outcome) => match decode_rxm_ty_opaque(&outcome, &ty) {
            Some(value) => Answer::Value(value),
            None => Answer::Unreadable(format!("{outcome:?}")),
        },
        NativeRun::Fault(message) => Answer::Fault(message),
        NativeRun::HitCap => Answer::Short(Short::Cap),
        // A panic while it compiles or runs comes back as one of these too.
        NativeRun::LowerError(e) => Answer::Refused(format!("{e:?}")),
    })
}

/// Holds Cranelift to the reference on `generated`, and says whether the reference faults.
fn compare(generated: &Generated) -> Result<bool, String> {
    let want = reference(&generated.source)?;
    agree(&generated.source, &want)?;
    match (want, &generated.fault) {
        (Ok(_), _) => Ok(false),
        (Err(message), None) => Err(format!("the reference faults with {message:?}, and no fault was placed")),
        // The twin's value too, as the legs that show a fault only as a cap are compared on it.
        (Err(_), Some(fault)) => {
            agree(&fault.twin, &reference(&fault.twin)?).map_err(|e| format!("on the twin, {e}"))?;
            Ok(true)
        }
    }
}

/// The reference's value or its fault's text.
fn reference(src: &str) -> Result<Result<Value, String>, String> {
    match run(src) {
        Ok(value) => Ok(Ok(value.observable())),
        Err(RunError::Runtime(e)) => Ok(Err(e.message)),
        Err(RunError::Static(errors)) => Err(format!("this program does not type-check: {errors:?}\n{src}")),
    }
}

/// Holds both forms of `src` to the reference's `want`. Cranelift has no reason to stop short on any program, so there is
/// nothing to count but the programs themselves.
fn agree(src: &str, want: &Result<Value, String>) -> Result<(), String> {
    for (form, opt, name) in FORMS {
        caught(|| cranelift(src, form, opt)?.agrees(want, &[])).map_err(|e| {
            let level = if form == RxmForm::Optimized { " -O 2" } else { "" };
            format!(
                "Cranelift, {name}: {e}\nNo command runs Cranelift. This one writes the rxm program it was given:\n\
                 redextape emit p.rxt --lang rxm{level} -o p.rxm"
            )
        })?;
    }
    Ok(())
}

/// Holds Cranelift to the reference on `programs` programs.
fn sweep(programs: u32, slow: bool) {
    assert!(programs as usize >= CONSTRUCTS.len(), "Cranelift does not see every construct in {programs} programs");
    let faults = Cell::new(0);
    // The turn of a kind of fault needs a program that reaches it. On any other, one that goes round its fault is kept: no
    // other shows a Cranelift that runs a fault it should not, or a reference that misses one.
    let usable = |generated: &Generated, wanted: &str| {
        !wanted.starts_with("fault: ") || !reference(&generated.source).is_ok_and(|outcome| outcome.is_ok())
    };
    let run = Sweep::new(programs, Size::Full, slow).unwrap().run(env!("CARGO_PKG_NAME"), usable, |_, generated| {
        faults.set(faults.get() + u32::from(compare(generated)?));
        Ok(())
    });
    if let Err(e) = run {
        panic!("{e}");
    }
    println!("Cranelift, each form: {programs} values {} faults", faults.get());
}

#[test]
fn generated_programs_agree() {
    sweep(154, false);
}

#[test]
#[ignore = "slow tier: 2,000 random programs on Cranelift"]
fn generated_programs_agree_slow() {
    sweep(2_000, true);
}
