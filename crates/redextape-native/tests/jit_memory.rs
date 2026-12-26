//! What a JIT run leaves mapped. The measure is the executable memory of the whole process, so this file holds one
//! test: Cargo runs each file here as a process of its own, and a second test in it would map code beside the first.

// The `allow-*-in-tests` keys in `clippy.toml` reach `#[test]` functions alone, not the helpers they call.
#![allow(clippy::unwrap_used)]
#![cfg(all(feature = "cranelift", target_os = "linux"))]

use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Module, default_libcall_names};
use redextape_core::core::BinOp;
use redextape_core::tm::{Caps, DEFAULT_CAPS, Instr, Program, Reg};
use redextape_native::jit::compile_and_run;
use redextape_native::{NativeRun, OptLevel};

/// The bytes of executable memory that no file backs, as JIT code is. A sum and not a count of mappings, since the
/// kernel joins neighbours into one.
fn executable_bytes() -> u64 {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
    maps.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let (range, permissions) = (fields.next()?, fields.next()?);
            // The offset, the device and the inode come before the path, which an anonymous mapping lacks.
            if !permissions.contains('x') || fields.nth(3).is_some() {
                return None;
            }
            let (start, end) = range.split_once('-')?;
            Some(u64::from_str_radix(end, 16).unwrap() - u64::from_str_radix(start, 16).unwrap())
        })
        .sum()
}

/// Map one function's code through Cranelift's JIT and drop the module, which leaves the code mapped.
fn leak_a_module() {
    let mut module = JITModule::new(JITBuilder::new(default_libcall_names()).unwrap());
    let id = module.declare_anonymous_function(&module.make_signature()).unwrap();
    // Any byte will do: nothing calls the function.
    module.define_function_bytes(id, 1, &[0], &[]).unwrap();
    module.finalize_definitions().unwrap();
}

#[test]
fn a_run_leaves_none_of_its_code_mapped() {
    let at_first = executable_bytes();
    leak_a_module();
    let before = executable_bytes();
    assert!(before > at_first, "the count must see code Cranelift's JIT has mapped: {at_first}, then {before}");

    let bin = |op, x, y| Program {
        code: vec![
            Instr::LiInt(Reg::Loc(0), x),
            Instr::LiInt(Reg::Loc(1), y),
            Instr::Bin(op, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
            Instr::Halt,
        ],
        labels: vec![],
    };
    let forever = Program { code: vec![Instr::Jmp("loop".into())], labels: vec![("loop".into(), 0)] };
    let caps = Caps { steps: 1000, ..DEFAULT_CAPS };
    let run = |prog: &Program| compile_and_run(prog, caps, OptLevel::default());

    assert!(matches!(run(&bin(BinOp::IAdd, 6, 1)), NativeRun::Ran(_)));
    assert_eq!(executable_bytes(), before, "after a run that ends in a value");
    assert!(matches!(run(&bin(BinOp::IDiv, 6, 0)), NativeRun::Fault(_)));
    assert_eq!(executable_bytes(), before, "after a run that faults");
    assert!(matches!(run(&forever), NativeRun::HitCap));
    assert_eq!(executable_bytes(), before, "after a run a cap stops");
}
