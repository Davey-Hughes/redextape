//! The Cranelift JIT driver: build a `JITModule`, drive the shared `codegen` against it, finalize,
//! and run `$main` on a big-stack thread.
//!
//! The contract is agreement with `redextape_core::tm::run_rxm`: `compile_and_run(prog, caps, opt)`
//! must produce the outcome (`Ran`/`HitCap`/`Fault`) the rxm interpreter does, except where the crate
//! doc's "What native and the rxm interpreter do differently" says they part, at every `OptLevel` —
//! optimization changes the code generated, never the answer. We reach it by compiling **one Cranelift
//! function per subroutine** (from `analysis::partition`) via `codegen::translate_subroutine`, and
//! threading a `*mut Runtime` through every function so the `rt_*` host functions run the heap/box
//! operations on the heap core the rxm interpreter holds, and make the cap checks. This module owns
//! only the JIT-specific concerns: registering the in-process `rt_*` symbols, finalizing definitions,
//! and transmuting + calling the finalized `$main`. The `Module`-generic translation lives in
//! `codegen` so an `ObjectModule` (AOT) can reuse it.

use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_frontend::FunctionBuilderContext;
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::default_libcall_names;

use redextape_core::core::NodeId;
use redextape_core::tm::{Caps, LowerError, Program};

use crate::analysis::{Subroutine, partition};
use crate::codegen::{Decls, DefineError, Stage, define_all, jit_flags};
use crate::rt_imports::RtFn;
use crate::shared::{MAX_REGISTERS, native_depth_cap, reg_over_cap};
use crate::{NativeRun, OptLevel};
use redextape_native_rt::{RUN_STACK_SIZE, Runtime};

/// Wrap any Cranelift/module error as a `LowerError` outcome. These paths are not expected to fire
/// for a partitioned `Program` (the label/CFG invariants are already checked by `partition`); this
/// keeps the backend total instead of unwrapping.
fn internal_error(msg: impl std::fmt::Display) -> NativeRun {
    NativeRun::LowerError(LowerError::Unsupported { node: NodeId::default(), what: format!("native codegen: {msg}") })
}

/// JIT-compile `prog` at `opt` and run it against a fresh `Runtime`, agreeing with `run_rxm` except
/// where the crate doc's "What native and the rxm interpreter do differently" says they part.
///
/// `opt` reaches the host ISA as Cranelift's `opt_level` setting (see `codegen::cranelift_opt_level`
/// for the six-to-three collapse); it changes only how the machine code is generated, never the
/// outcome — the agreement contract holds at every level.
///
/// `partition` failures surface as `NativeRun::LowerError`. Everything else — compilation and the
/// run itself — happens on a dedicated big-stack thread (`RUN_STACK_SIZE`, a scoped thread so the
/// borrowed `prog`/`subs` need not be `'static`); its result is joined back and returned.
#[must_use]
pub fn compile_and_run(prog: &Program, caps: Caps, opt: OptLevel) -> NativeRun {
    // Reject an absurd register index BEFORE building any function: materialising a billion-plus
    // register `Variable` bank would attempt a multi-GB allocation whose failure aborts the process.
    // `run_rxm` guards the same way (returning `Fault`); we return `LowerError` (see `reg_over_cap`).
    if reg_over_cap(prog) {
        return internal_error(format!("register index exceeds MAX_REGISTERS ({MAX_REGISTERS})"));
    }
    let subs = match partition(prog) {
        Ok(subs) => subs,
        Err(e) => return NativeRun::LowerError(e),
    };
    // Run compile+execute on a dedicated big-stack thread. A spawn failure or a panic inside the
    // thread surfaces as `LowerError` rather than an `.expect` panic, so `compile_and_run` stays
    // total on every `Program`.
    std::thread::scope(|scope| {
        let handle = match std::thread::Builder::new()
            .stack_size(RUN_STACK_SIZE)
            .spawn_scoped(scope, || build_and_run(prog, &subs, caps, opt))
        {
            Ok(handle) => handle,
            Err(e) => return internal_error(format!("spawn JIT thread: {e}")),
        };
        match handle.join() {
            Ok(run) => run,
            Err(_) => internal_error("JIT thread panicked"),
        }
    })
}

/// Register the `rt_*` host-function addresses on a fresh `JITBuilder`.
fn register_symbols(builder: &mut JITBuilder) {
    for f in RtFn::ALL {
        builder.symbol(f.symbol(), f.address());
    }
}

/// Build the host ISA the JIT compiles against, with `codegen::jit_flags(opt)`.
///
/// The ISA is built here, not by `JITBuilder::new`: that delegates to `with_flags`, which builds an
/// ISA from default flags with no way to reach `opt_level`. Doing so also turns `with_flags`'s two
/// internal panics into `LowerError`s. This is the JIT's ONLY ISA construction site, and it is a
/// separate function so that `tests::the_opt_level_reaches_the_jits_own_isa` can measure the code it
/// actually emits (see `build_module`'s returned byte count). The AOT driver builds its own ISA in
/// `aot.rs`; a liveness test over that one says nothing about this one.
fn host_isa(opt: OptLevel) -> Result<OwnedTargetIsa, NativeRun> {
    let flags = jit_flags(opt).map_err(internal_error)?;
    cranelift_native::builder().map_err(internal_error)?.finish(flags).map_err(internal_error)
}

/// Build the JIT module against `host_isa(opt)` and define every subroutine, returning the module,
/// its declarations, and the TOTAL machine-code bytes Cranelift emitted across those definitions.
///
/// The byte count exists for the liveness guard: it is measured off the compilation this function
/// just performed, through the JIT's own ISA, so if `opt` ever stops reaching `host_isa` — a
/// Cranelift version bump forcing a rewrite of the flag block, a "simplification" to
/// `JITBuilder::new` — `O0` and `O3` start emitting the same number of bytes and
/// `tests::the_opt_level_reaches_the_jits_own_isa` fails. `build_and_run` discards it.
fn build_module(prog: &Program, subs: &[Subroutine], opt: OptLevel) -> Result<(JITModule, Decls, u64), NativeRun> {
    let mut jb = JITBuilder::with_isa(host_isa(opt)?, default_libcall_names());
    register_symbols(&mut jb);
    let mut module = JITModule::new(jb);
    let mut code_bytes: u64 = 0;
    let defined = define_all(&mut module, prog, subs, &mut FunctionBuilderContext::new(), |stage, _, ctx| {
        // `None` cannot occur after a successful `define_function` (it is what populates
        // `compiled_code`); counting it as 0 rather than unwrapping keeps this path total.
        if let Stage::Defined = stage {
            code_bytes =
                code_bytes.saturating_add(ctx.compiled_code().map_or(0, |cc| u64::from(cc.code_info().total_size)));
        }
    });
    match defined {
        Ok(decls) => Ok((module, decls, code_bytes)),
        Err(e) => {
            // SAFETY: no pointer into `module`'s memory was ever taken, so none of its code can run.
            unsafe { module.free_memory() };
            Err(match e {
                DefineError::Codegen(m) => internal_error(m),
                DefineError::Module(e) => internal_error(e),
            })
        }
    }
}

/// Build the module, define every subroutine, finalize, run `$main`, and free the module's memory.
/// Runs entirely on the spawning (big-stack) thread so the non-`Send` `JITModule` never crosses a
/// thread boundary and stays alive for the duration of the call into JIT-compiled code.
///
/// Dropping a `JITModule` leaks its code and data on purpose, in case a function pointer outlives it,
/// so each run would leave its machine code mapped for the life of the process.
fn build_and_run(prog: &Program, subs: &[Subroutine], caps: Caps, opt: OptLevel) -> NativeRun {
    let (mut module, decls, _code_bytes) = match build_module(prog, subs, opt) {
        Ok(built) => built,
        Err(run) => return run,
    };
    let run = finalize_and_run(&mut module, &decls, prog, subs, caps);
    // SAFETY: `finalize_and_run` has returned, so no function of `module` is executing: its code runs
    // only inside that call, on this thread. The one pointer into the module, `$main`'s, was a local
    // of that call, and the `NativeRun` it returned owns all it holds, so nothing calls or reads the
    // freed memory afterwards.
    unsafe { module.free_memory() };
    run
}

/// Finalize `module`'s definitions and run `$main` against a fresh `Runtime`.
fn finalize_and_run(
    module: &mut JITModule,
    decls: &Decls,
    prog: &Program,
    subs: &[Subroutine],
    caps: Caps,
) -> NativeRun {
    if let Err(e) = module.finalize_definitions() {
        return internal_error(e);
    }

    let main_id = decls.func_ids[&0];
    let code = module.get_finalized_function(main_id);
    // SAFETY: `code` is the finalized entry point of `$main`, compiled with the module's default
    // (host C) calling convention as `(I64) -> I64`, matching `extern "C" fn(*mut Runtime) -> u64`.
    // `module` outlives this call, so the code stays mapped and executable.
    let main: extern "C" fn(*mut Runtime) -> u64 = unsafe { std::mem::transmute::<*const u8, _>(code) };

    // `caps.mem` (the reference's cap on words held across cloned `Vec<RxmFrame>` locals) has no native
    // analog: each subroutine's `Loc`/`Arg` are fixed-size `Variable`s on the real call stack, so a
    // `Call` clones nothing. Native recursion is instead bounded by the frame-size-aware
    // `native_depth_cap` (= `min(caps.stack, safe_depth)`) via `rt_enter`'s depth counter, checked
    // before each guarded call — so a fat-frame program returns `HitCap` long before this reserved
    // stack overflows (no process abort), while small-frame recursion still runs to `caps.stack`.
    let mut runtime = Runtime::with_depth_cap(caps, native_depth_cap(prog, subs, caps));
    // The code passes `rt_fail` an ordinal; the runtime holds the texts it names.
    runtime.messages = prog.fail_messages();
    let result = main(&raw mut runtime);

    if runtime.hit_cap {
        NativeRun::HitCap
    } else {
        match runtime.fault.take() {
            Some(msg) => NativeRun::Fault(msg),
            None => NativeRun::Ran(runtime.into_outcome(result)),
        }
    }
}

#[cfg(all(test, feature = "cranelift"))]
mod tests {
    // Clippy's `allow-*-in-tests` keys (see `clippy.toml`) recognize a BARE `#[cfg(test)]` only, not
    // the feature-gated form this module needs, so the test exemption is restated here.
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use cranelift_module::{Linkage, Module};
    use redextape_core::core::BinOp;
    use redextape_core::tm::{DEFAULT_CAPS, Instr, Program, Reg, RxmRun, lower_program, run_rxm};

    /// Every Cranelift opt level. The frame-size estimate behind `native_depth_cap` is calibrated
    /// against OPTIMIZED frames (Cranelift's binding case), so each level must still be checked
    /// independently — `speed` changes frame layout.
    const OPT_LEVELS: [OptLevel; 6] =
        [OptLevel::O0, OptLevel::O1, OptLevel::O2, OptLevel::O3, OptLevel::Os, OptLevel::Oz];

    /// native `compile_and_run` must agree with `run_rxm` (same `Ran` outcome incl. heap, or both
    /// `Fault` with one text, or both `HitCap`) under `caps`, compiled at `opt`.
    fn agree_caps_at(prog: Program, caps: Caps, opt: OptLevel) {
        let native = compile_and_run(&prog, caps, opt);
        match (run_rxm(&prog, caps), native) {
            (RxmRun::Ran(a), NativeRun::Ran(n)) => assert_eq!(a, n, "outcome mismatch at {opt:?}"),
            (RxmRun::Fault(a), NativeRun::Fault(n)) => assert_eq!(a, n, "fault text mismatch at {opt:?}"),
            (RxmRun::HitCap, NativeRun::HitCap) => {}
            (a, n) => panic!("native vs rxm-interp mismatch at {opt:?}:\n rxm={a:?}\n native={n:?}"),
        }
    }

    /// `agree_caps_at` at the default opt level — what the public `run_native` compiles with.
    fn agree_caps(prog: Program, caps: Caps) {
        agree_caps_at(prog, caps, OptLevel::default());
    }

    fn agree(prog: Program) {
        agree_caps(prog, DEFAULT_CAPS);
    }

    /// Machine-code bytes the JIT emits for `src` at `opt`, summed over its subroutines — measured
    /// off `build_module`, i.e. through the JIT's OWN `host_isa`. Panics on a build failure (test
    /// code; a corpus this small must compile).
    fn jit_code_bytes(src: &str, opt: OptLevel) -> u64 {
        let ast = redextape_core::parser::parse(src).0.expect("fixture parses");
        let prog = lower_program(&redextape_core::desugar::desugar(&ast)).expect("fixture lowers");
        let subs = partition(&prog).expect("fixture partitions");
        match build_module(&prog, &subs, opt) {
            Ok((_module, _decls, bytes)) => bytes,
            Err(run) => panic!("JIT build failed at {opt:?}: {run:?}"),
        }
    }

    #[test]
    fn the_opt_level_reaches_the_jits_own_isa() {
        // LIVENESS GUARD for `host_isa`. `aot::tests::the_opt_level_reaches_the_cranelift_isa` covers
        // only the AOT's own ISA, and the snapshot test only `codegen::jit_flags`. Without this test,
        // `host_isa` dropping `opt` (passing `jit_flags` a fixed level, or switching to
        // `JITBuilder::new`, which has no way to reach `opt_level` at all) leaves the WHOLE suite green
        // while every native oracle leg — `reference == λ == TM == native`, `native == rxm-interp`,
        // the cross-backend sweep — quietly validates unoptimized codegen. The object-size baseline
        // cannot catch it either: Cranelift's optimized-vs-`none` object deltas on that corpus sit
        // well inside its ±10% band (see `tests/size_baseline.rs`).
        //
        // The fixture is chosen for margin, not for parity with the AOT test: redundant `a + b`
        // subexpressions are exactly what `speed`'s GVN eliminates. The AOT test's
        // `fn twice(x){ x + x } twice(21)` differs by a margin thin enough that an unrelated Cranelift
        // change could close it and make this guard vacuous.
        //
        // Both arms of the six-to-three collapse are checked: `O3` covers `speed`, `Os` covers
        // `speed_and_size`. A failure means `opt` stopped reaching the JIT's ISA — investigate the
        // wiring; do NOT relax the assertion.
        const SRC: &str = "fn f(a,b){ let c = a + b; let d = a + b; let e = c * d; e + (a+b) } f(3,4)";
        let none = jit_code_bytes(SRC, OptLevel::O0);
        for opt in [OptLevel::O3, OptLevel::Os] {
            let optimized = jit_code_bytes(SRC, opt);
            assert_ne!(
                none, optimized,
                "opt_level did not reach the JIT's ISA (O0 and {opt:?} emitted {none} bytes each)"
            );
        }
    }

    #[test]
    fn agreement_holds_at_every_opt_level() {
        // Per-level Cranelift agreement in the DEFAULT (cranelift-only) build: `tests/llvm_oracle.rs`
        // sweeps the levels too but needs an LLVM 23 toolchain, and `agree` runs at the default level only.
        //
        // Deliberately small programs — this runs on every `cargo test`. Between them they cover the
        // shapes where an optimizer could plausibly change the ANSWER rather than just the code:
        // saturating arithmetic, a backward edge (the step counter), a call/return with recursion, heap
        // `rt_*` calls the optimizer cannot see through, a fault, and a cap trip.
        for opt in OPT_LEVELS {
            // Saturating add/mul: `u64::MAX + u64::MAX` and `u64::MAX * u64::MAX` must saturate at
            // every level, not wrap.
            for op in [BinOp::Add, BinOp::Mul] {
                agree_caps_at(
                    Program {
                        code: vec![
                            Instr::Li(Reg::Loc(0), u64::MAX),
                            Instr::Bin(op, Reg::Rr, Reg::Loc(0), Reg::Loc(0)),
                            Instr::Halt,
                        ],
                        labels: vec![],
                    },
                    DEFAULT_CAPS,
                    opt,
                );
            }
            // A counting loop: backward edge (`rt_tick`) plus monus. rr = 50.
            agree_caps_at(
                Program {
                    code: vec![
                        Instr::Li(Reg::Loc(0), 5),
                        Instr::Li(Reg::Rr, 0),
                        Instr::Jz(Reg::Loc(0), "done".to_string()),
                        Instr::Li(Reg::Loc(1), 1),
                        Instr::Bin(BinOp::Sub, Reg::Loc(0), Reg::Loc(0), Reg::Loc(1)),
                        Instr::Li(Reg::Loc(2), 10),
                        Instr::Bin(BinOp::Add, Reg::Rr, Reg::Rr, Reg::Loc(2)),
                        Instr::Jmp("loop".to_string()),
                        Instr::Halt,
                    ],
                    labels: vec![("loop".to_string(), 2), ("done".to_string(), 8)],
                },
                DEFAULT_CAPS,
                opt,
            );
            // Recursion through `rt_enter`/`rt_leave`: sum(5) == 15.
            agree_caps_at(
                Program {
                    code: vec![
                        Instr::Li(Reg::Arg(0), 5),
                        Instr::Call("sum".to_string()),
                        Instr::Halt,
                        Instr::Mov(Reg::Loc(0), Reg::Arg(0)),
                        Instr::Li(Reg::Loc(1), 0),
                        Instr::Bin(BinOp::Eq, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)),
                        Instr::Jz(Reg::Loc(2), "rec".to_string()),
                        Instr::Li(Reg::Rr, 0),
                        Instr::Ret,
                        Instr::Li(Reg::Loc(3), 1),
                        Instr::Bin(BinOp::Sub, Reg::Arg(0), Reg::Loc(0), Reg::Loc(3)),
                        Instr::Call("sum".to_string()),
                        Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Rr),
                        Instr::Ret,
                    ],
                    labels: vec![("sum".to_string(), 3), ("rec".to_string(), 9)],
                },
                DEFAULT_CAPS,
                opt,
            );
            // Heap: build a list and read through it — the returned heap is compared too.
            agree_caps_at(
                Program {
                    code: vec![
                        Instr::Nil(Reg::Loc(0)),
                        Instr::Li(Reg::Loc(1), 2),
                        Instr::Cons(Reg::Loc(2), Reg::Loc(1), Reg::Loc(0)),
                        Instr::Li(Reg::Loc(3), 1),
                        Instr::Cons(Reg::Loc(4), Reg::Loc(3), Reg::Loc(2)),
                        Instr::Tail(Reg::Loc(5), Reg::Loc(4)),
                        Instr::Head(Reg::Rr, Reg::Loc(5)),
                        Instr::Halt,
                    ],
                    labels: vec![],
                },
                DEFAULT_CAPS,
                opt,
            );
            // Fault: head of nil must Fault (not HitCap, not a value) at every level.
            agree_caps_at(
                Program {
                    code: vec![Instr::Nil(Reg::Loc(0)), Instr::Head(Reg::Rr, Reg::Loc(0)), Instr::Halt],
                    labels: vec![],
                },
                DEFAULT_CAPS,
                opt,
            );
            // Cap: an infinite loop must HitCap at every level (the step counter survives whatever
            // the optimizer does to the loop body).
            let spin = Program { code: vec![Instr::Jmp("loop".into())], labels: vec![("loop".into(), 0)] };
            agree_caps_at(spin, Caps { steps: 1000, ..DEFAULT_CAPS }, opt);
        }
    }

    /// `a op b` over two literals, into `rr`.
    fn op_on(op: BinOp, a: u64, b: u64) -> Program {
        Program {
            code: vec![
                Instr::Li(Reg::Loc(0), a),
                Instr::Li(Reg::Loc(1), b),
                Instr::Bin(op, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        }
    }

    /// `/` and `%` are runtime calls the optimizer cannot see through, so each level must still answer
    /// the interpreter's words, including a dividend past 2^63 that a signed divide would misread.
    #[test]
    fn div_and_mod_agree_at_every_opt_level() {
        for opt in OPT_LEVELS {
            for (a, b) in [(17, 5), (4, 9), (u64::MAX, 1 << 63), (u64::MAX, 7)] {
                agree_caps_at(op_on(BinOp::Div, a, b), DEFAULT_CAPS, opt);
                agree_caps_at(op_on(BinOp::Mod, a, b), DEFAULT_CAPS, opt);
            }
            for (op, want) in [(BinOp::Div, 3), (BinOp::Mod, 2)] {
                let got = compile_and_run(&op_on(op, 17, 5), DEFAULT_CAPS, opt);
                assert!(matches!(got, NativeRun::Ran(ref o) if o.result == want), "17 {op:?} 5 at {opt:?}: {got:?}");
            }
        }
    }

    /// A zero divisor ends `Fault` with the interpreter's text at every level, like `head` of nil.
    #[test]
    fn a_zero_divisor_faults_at_every_opt_level() {
        for opt in OPT_LEVELS {
            for (op, text) in [(BinOp::Div, "division by zero"), (BinOp::Mod, "remainder by zero")] {
                agree_caps_at(op_on(op, 7, 0), DEFAULT_CAPS, opt);
                let got = compile_and_run(&op_on(op, 7, 0), DEFAULT_CAPS, opt);
                assert!(matches!(got, NativeRun::Fault(ref t) if t == text), "{op:?} at {opt:?}: {got:?}");
            }
        }
    }

    /// Fault ordinals follow pc order across subroutines, including sites excluded by reachability.
    #[test]
    fn a_fail_faults_with_its_own_text_at_every_opt_level() {
        let prog = Program {
            code: vec![
                Instr::Jmp("main".to_string()),
                Instr::Fail("unreachable".to_string()),
                Instr::Fail("callee".to_string()),
                Instr::Call("f".to_string()),
                Instr::Fail("caller".to_string()),
            ],
            labels: vec![("f".to_string(), 2), ("main".to_string(), 3)],
        };
        for opt in OPT_LEVELS {
            agree_caps_at(prog.clone(), DEFAULT_CAPS, opt);
            let got = compile_and_run(&prog, DEFAULT_CAPS, opt);
            assert!(matches!(got, NativeRun::Fault(ref t) if t == "callee"), "at {opt:?}: {got:?}");
        }
    }

    #[test]
    fn arithmetic() {
        // rr = 2 * 3 = 6
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 2),
                Instr::Li(Reg::Loc(1), 3),
                Instr::Bin(BinOp::Mul, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn straight_line_arithmetic() {
        // rr = (2 + 3) * 4 = 20
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 2),
                Instr::Li(Reg::Loc(1), 3),
                Instr::Bin(BinOp::Add, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)),
                Instr::Li(Reg::Loc(3), 4),
                Instr::Bin(BinOp::Mul, Reg::Rr, Reg::Loc(2), Reg::Loc(3)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn monus_saturates() {
        // rr = 3 - 5 = 0 (truncated)
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 3),
                Instr::Li(Reg::Loc(1), 5),
                Instr::Bin(BinOp::Sub, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn subtraction_when_it_does_not_saturate() {
        // rr = 9 - 4 = 5 (the non-truncating branch of monus)
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 9),
                Instr::Li(Reg::Loc(1), 4),
                Instr::Bin(BinOp::Sub, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn branch_and_compare() {
        // if (1 == 2) rr = 10 else rr = 20  ->  20
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 1),
                Instr::Li(Reg::Loc(1), 2),
                Instr::Bin(BinOp::Eq, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)), // 0 (false)
                Instr::Jz(Reg::Loc(2), "else".to_string()),
                Instr::Li(Reg::Rr, 10),
                Instr::Jmp("end".to_string()),
                Instr::Li(Reg::Rr, 20), // else:
                Instr::Halt,            // end:
            ],
            labels: vec![("else".to_string(), 6), ("end".to_string(), 7)],
        });
    }

    #[test]
    fn all_comparisons_agree() {
        // Exercise every comparison opcode against run_rxm on a fixed pair (7 vs 4).
        for op in [BinOp::Eq, BinOp::Ne, BinOp::Lt, BinOp::Le, BinOp::Gt, BinOp::Ge] {
            agree(Program {
                code: vec![
                    Instr::Li(Reg::Loc(0), 7),
                    Instr::Li(Reg::Loc(1), 4),
                    Instr::Bin(op, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                    Instr::Halt,
                ],
                labels: vec![],
            });
        }
    }

    #[test]
    fn a_counting_loop_terminates_and_agrees() {
        // r0 = 5; while r0 != 0 { r0 = r0 - 1; rr = rr + 10 }  -> rr = 50 (backward Jz + Jmp).
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 5),
                Instr::Li(Reg::Rr, 0),
                // loop:
                Instr::Jz(Reg::Loc(0), "done".to_string()), // 2
                Instr::Li(Reg::Loc(1), 1),
                Instr::Bin(BinOp::Sub, Reg::Loc(0), Reg::Loc(0), Reg::Loc(1)),
                Instr::Li(Reg::Loc(2), 10),
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Rr, Reg::Loc(2)),
                Instr::Jmp("loop".to_string()), // 7 (backward)
                // done:
                Instr::Halt, // 8
            ],
            labels: vec![("loop".to_string(), 2), ("done".to_string(), 8)],
        });
    }

    #[test]
    fn builds_and_reads_a_list() {
        // rr = head(tail(cons(1, cons(2, nil)))) == 2
        agree(Program {
            code: vec![
                Instr::Nil(Reg::Loc(0)),
                Instr::Li(Reg::Loc(1), 2),
                Instr::Cons(Reg::Loc(2), Reg::Loc(1), Reg::Loc(0)),
                Instr::Li(Reg::Loc(3), 1),
                Instr::Cons(Reg::Loc(4), Reg::Loc(3), Reg::Loc(2)),
                Instr::Tail(Reg::Loc(5), Reg::Loc(4)),
                Instr::Head(Reg::Rr, Reg::Loc(5)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn returns_a_list_and_its_heap_agrees() {
        // rr = cons(1, cons(2, nil)) — a heap-valued result; agree() compares the full heap too.
        agree(Program {
            code: vec![
                Instr::Nil(Reg::Loc(0)),
                Instr::Li(Reg::Loc(1), 2),
                Instr::Cons(Reg::Loc(2), Reg::Loc(1), Reg::Loc(0)),
                Instr::Li(Reg::Loc(3), 1),
                Instr::Cons(Reg::Rr, Reg::Loc(3), Reg::Loc(2)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn is_empty_distinguishes_nil_from_cons() {
        agree(Program {
            code: vec![Instr::Nil(Reg::Loc(0)), Instr::IsEmpty(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        });
    }

    #[test]
    fn recursion_sum() {
        // sum(n) = if n==0 {0} else { n + sum(n-1) };  sum(5) == 15
        agree(Program {
            code: vec![
                Instr::Li(Reg::Arg(0), 5),
                Instr::Call("sum".to_string()),
                Instr::Halt,
                // sum:
                Instr::Mov(Reg::Loc(0), Reg::Arg(0)),
                Instr::Li(Reg::Loc(1), 0),
                Instr::Bin(BinOp::Eq, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)),
                Instr::Jz(Reg::Loc(2), "rec".to_string()),
                Instr::Li(Reg::Rr, 0),
                Instr::Ret,
                // rec:
                Instr::Li(Reg::Loc(3), 1),
                Instr::Bin(BinOp::Sub, Reg::Arg(0), Reg::Loc(0), Reg::Loc(3)),
                Instr::Call("sum".to_string()),
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Rr),
                Instr::Ret,
            ],
            labels: vec![("sum".to_string(), 3), ("rec".to_string(), 9)],
        });
    }

    #[test]
    fn box_roundtrip() {
        // b = box(7); box_get==7; box_set(b,9); rr = box_get(b) == 9
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 7),
                Instr::Box(Reg::Loc(1), Reg::Loc(0)),
                Instr::BoxGet(Reg::Loc(2), Reg::Loc(1)),
                Instr::Li(Reg::Loc(3), 9),
                Instr::BoxSet(Reg::Loc(1), Reg::Loc(3)),
                Instr::BoxGet(Reg::Rr, Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn two_boxes_are_independent() {
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 3),
                Instr::Box(Reg::Loc(1), Reg::Loc(0)),
                Instr::Li(Reg::Loc(2), 4),
                Instr::Box(Reg::Loc(3), Reg::Loc(2)),
                Instr::Li(Reg::Loc(4), 5),
                Instr::BoxSet(Reg::Loc(1), Reg::Loc(4)),
                Instr::BoxGet(Reg::Rr, Reg::Loc(3)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn head_of_nil_faults() {
        agree(Program {
            code: vec![Instr::Nil(Reg::Loc(0)), Instr::Head(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        });
    }

    #[test]
    fn dangling_list_pointer_faults() {
        agree(Program {
            code: vec![Instr::Li(Reg::Loc(0), 5), Instr::Head(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        });
        agree(Program {
            code: vec![Instr::Li(Reg::Loc(0), 5), Instr::Tail(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        });
    }

    #[test]
    fn box_get_of_null_and_box_set_of_dangling_fault() {
        agree(Program {
            code: vec![Instr::Li(Reg::Loc(0), 0), Instr::BoxGet(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        });
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 5),
                Instr::Li(Reg::Loc(1), 1),
                Instr::BoxSet(Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn heap_cap_stops_unbounded_cons() {
        // r0 = nil; cons; cons — with heap:1 the second cons trips the cap (both HitCap).
        agree_caps(
            Program {
                code: vec![
                    Instr::Nil(Reg::Loc(0)),
                    Instr::Cons(Reg::Loc(1), Reg::Loc(0), Reg::Loc(0)),
                    Instr::Cons(Reg::Loc(2), Reg::Loc(1), Reg::Loc(1)),
                    Instr::Halt,
                ],
                labels: vec![],
            },
            Caps { heap: 1, ..DEFAULT_CAPS },
        );
    }

    #[test]
    fn infinite_loop_hits_cap() {
        let prog = Program { code: vec![Instr::Jmp("loop".into())], labels: vec![("loop".into(), 0)] };
        assert!(matches!(
            compile_and_run(&prog, Caps { steps: 1000, ..DEFAULT_CAPS }, OptLevel::default()),
            NativeRun::HitCap
        ));
    }

    #[test]
    fn infinite_recursion_hits_cap_without_stack_overflow() {
        // `$main: call $main; halt` — self-recursion that never returns. Must trip the stack-depth
        // cap (via rt_enter, before each native call) and NOT overflow the OS stack. A bare
        // `[Call("f")]` has no return point for the partition's reachability walk; a trailing
        // `Halt` gives one without changing the (never-taken) behaviour.
        let prog = Program { code: vec![Instr::Call("f".into()), Instr::Halt], labels: vec![("f".into(), 0)] };
        assert!(matches!(
            compile_and_run(&prog, Caps { stack: 5000, ..DEFAULT_CAPS }, OptLevel::default()),
            NativeRun::HitCap
        ));
        // And it agrees with run_rxm, which also HitCaps on the same program.
        assert!(matches!(run_rxm(&prog, Caps { stack: 5000, ..DEFAULT_CAPS }), RxmRun::HitCap));
    }

    #[test]
    fn mutual_style_recursion_terminates_via_stack_cap() {
        // main: call f; halt   |   f: call f; ret   — a two-subroutine non-terminating recursion.
        let prog = Program {
            code: vec![Instr::Call("f".into()), Instr::Halt, Instr::Call("f".into()), Instr::Ret],
            labels: vec![("f".into(), 2)],
        };
        assert!(matches!(
            compile_and_run(&prog, Caps { stack: 2000, ..DEFAULT_CAPS }, OptLevel::default()),
            NativeRun::HitCap
        ));
    }

    #[test]
    fn undefined_call_target_is_lower_error() {
        let prog = Program { code: vec![Instr::Call("missing".into()), Instr::Halt], labels: vec![] };
        assert!(matches!(compile_and_run(&prog, DEFAULT_CAPS, OptLevel::default()), NativeRun::LowerError(_)));
    }

    /// `compile_and_run` on its own thread, or `None` if it has not returned in a minute. A hijacked
    /// guard trips no cap, so a run that should stop can spin for ever: that must fail one test, not
    /// hang the suite.
    fn run_within_a_minute(prog: &Program, caps: Caps, opt: OptLevel) -> Option<NativeRun> {
        let (tx, rx) = std::sync::mpsc::channel();
        let prog = prog.clone();
        std::thread::spawn(move || tx.send(compile_and_run(&prog, caps, opt)));
        rx.recv_timeout(std::time::Duration::from_secs(60)).ok()
    }

    /// `prog`'s native run at `opt`, held to the rxm interpreter's under `caps`.
    fn agree_within_a_minute(prog: &Program, caps: Caps, opt: OptLevel, what: &str) {
        let native = run_within_a_minute(prog, caps, opt).unwrap_or_else(|| panic!("{what} at {opt:?}: hung"));
        match (run_rxm(prog, caps), native) {
            (RxmRun::Ran(a), NativeRun::Ran(n)) => assert_eq!(a, n, "{what} at {opt:?}"),
            (RxmRun::Fault(a), NativeRun::Fault(n)) => assert_eq!(a, n, "{what} at {opt:?}"),
            (RxmRun::HitCap, NativeRun::HitCap) => {}
            (a, n) => panic!("{what} at {opt:?}:\n rxm={a:?}\n native={n:?}"),
        }
    }

    /// A program whose subroutine `name` takes `arity` words and returns `2`, which no import here
    /// answers, and whose `$main` calls it and then goes through every runtime import a run without
    /// a fault reaches: rr = 2 + 7 + 3 + 1 + 3 = 16.
    fn every_import_beside_a_subroutine_named(name: &str, arity: u32) -> Program {
        let r = Reg::Loc;
        let mut code = vec![
            Instr::Call(name.to_string()),
            Instr::Mov(r(9), Reg::Rr),
            Instr::Nil(r(0)),
            Instr::Li(r(1), 7),
            Instr::Cons(r(2), r(1), r(0)),
            Instr::Head(r(3), r(2)),
            Instr::Tail(r(4), r(2)),
            Instr::IsEmpty(r(5), r(4)),
            Instr::Box(r(6), r(0)),
            Instr::BoxSet(r(6), r(3)),
            Instr::BoxGet(r(7), r(6)),
            Instr::Li(r(8), 2),
            Instr::Bin(BinOp::Div, r(10), r(7), r(8)),
            Instr::Bin(BinOp::Mod, r(11), r(7), r(8)),
            Instr::Bin(BinOp::Add, r(9), r(9), r(7)),
            Instr::Bin(BinOp::Add, r(9), r(9), r(10)),
            Instr::Bin(BinOp::Add, r(9), r(9), r(11)),
            // Three turns of a loop closed by a backward jump, each adding `is_empty`'s 1.
            Instr::Li(r(12), 3),
            Instr::Jz(r(12), "done".to_string()),
            Instr::Bin(BinOp::Sub, r(12), r(12), r(5)),
            Instr::Bin(BinOp::Add, r(9), r(9), r(5)),
            Instr::Jmp("loop".to_string()),
            Instr::Mov(Reg::Rr, r(9)),
            Instr::Halt,
        ];
        let (turn, done, entry) = (18, 22, code.len());
        code.extend((0..arity).map(|i| Instr::Mov(r(0), Reg::Arg(i))));
        code.extend([Instr::Li(Reg::Rr, 2), Instr::Ret]);
        Program {
            code,
            labels: vec![("loop".to_string(), turn), ("done".to_string(), done), (name.to_string(), entry)],
        }
    }

    /// The Cranelift twin of `llvm.rs`'s test of the same name. `Module::declare_function` hands back
    /// the `FuncId` a name already has when the signatures agree, so a subroutine declared under an
    /// import's name would become that import's body, and every call of the import would run it.
    #[test]
    fn a_subroutine_named_like_an_import_does_not_hijack_it() {
        let named = RtFn::ALL.map(|f| (f.symbol(), f.word_params()));
        let (entry, config) = (crate::codegen::AOT_RT_RUN, crate::codegen::AOT_CONFIG);
        let others = ["$main", "main", entry, config, "memcpy", "malloc", "free", ".Lfn0", "helper"];
        for (name, arity) in named.into_iter().chain(others.map(|name| (name, 0))) {
            let prog = every_import_beside_a_subroutine_named(name, u32::try_from(arity).unwrap());
            for opt in OPT_LEVELS {
                agree_within_a_minute(&prog, DEFAULT_CAPS, opt, name);
                match compile_and_run(&prog, DEFAULT_CAPS, opt) {
                    NativeRun::Ran(o) => assert_eq!(o.result, 16, "subroutine `{name}` at {opt:?}"),
                    other => panic!("subroutine `{name}` at {opt:?} must Ran(16), got {other:?}"),
                }
            }
        }
    }

    /// A loop that never ends beside a subroutine named `rt_tick`, which returns `0`: as the import's
    /// body it would let every backward jump pass, and the step cap would never stop the run.
    #[test]
    fn a_subroutine_named_rt_tick_leaves_the_step_cap_working() {
        let prog = Program {
            code: vec![
                Instr::Jmp("loop".to_string()),
                Instr::Call("rt_tick".to_string()),
                Instr::Halt,
                Instr::Li(Reg::Rr, 0),
                Instr::Ret,
            ],
            labels: vec![("loop".to_string(), 0), ("rt_tick".to_string(), 3)],
        };
        let caps = Caps { steps: 1000, ..DEFAULT_CAPS };
        assert!(matches!(run_rxm(&prog, caps), RxmRun::HitCap));
        for opt in OPT_LEVELS {
            let run = run_within_a_minute(&prog, caps, opt);
            assert!(matches!(run, Some(NativeRun::HitCap)), "at {opt:?}: {run:?}, where `None` is a hang");
        }
    }

    /// The structural half, on the module: a subroutine labelled `rt_cons`, with `rt_cons`'s own
    /// signature, is a function of its own, and `rt_cons` is still an import.
    #[test]
    fn an_import_keeps_its_bare_name_when_a_subroutine_collides() {
        let prog = every_import_beside_a_subroutine_named("rt_cons", 2);
        let subs = partition(&prog).unwrap();
        let sub = subs.iter().find(|sub| sub.name == "rt_cons").unwrap();
        let Ok((module, decls, _)) = build_module(&prog, &subs, OptLevel::O0) else { panic!("the module builds") };
        let (sub_id, import_id) = (decls.func_ids[&sub.entry], decls.rt[RtFn::Cons]);
        assert_ne!(sub_id, import_id, "the subroutine must not be the import");
        let import = module.declarations().get_function_decl(import_id);
        assert_eq!((import.name.as_deref(), import.linkage), (Some("rt_cons"), Linkage::Import));
        assert_eq!(module.declarations().get_function_decl(sub_id).name, None);
    }

    #[test]
    fn a_huge_register_index_is_rejected_not_a_process_abort() {
        // `run_rxm` scans for `Reg::Loc/Arg(n) >= MAX_REGISTERS` and faults to avoid a multi-GB
        // `Vec::resize` abort. Native must likewise reject up front (as `LowerError`) rather than
        // materialise a billion-slot `Variable` bank and abort the whole process.
        let prog = Program { code: vec![Instr::Li(Reg::Loc(4_000_000_000), 0), Instr::Halt], labels: vec![] };
        assert!(matches!(compile_and_run(&prog, DEFAULT_CAPS, OptLevel::default()), NativeRun::LowerError(_)));
        // `run_rxm` faults on the same program; both are "not a value" (out of oracle scope).
        assert!(matches!(run_rxm(&prog, DEFAULT_CAPS), RxmRun::Fault(_)));
    }

    #[test]
    fn add_saturates_on_overflow_like_run_rxm() {
        // u64::MAX + u64::MAX saturates to u64::MAX (run_rxm uses `saturating_add`).
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), u64::MAX),
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Loc(0)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn mul_saturates_on_overflow_like_run_rxm() {
        // u64::MAX * u64::MAX saturates to u64::MAX (run_rxm uses `saturating_mul`).
        agree(Program {
            code: vec![
                Instr::Li(Reg::Loc(0), u64::MAX),
                Instr::Bin(BinOp::Mul, Reg::Rr, Reg::Loc(0), Reg::Loc(0)),
                Instr::Halt,
            ],
            labels: vec![],
        });
    }

    #[test]
    fn a_faulting_callee_in_a_loop_is_fault_not_hit_cap() {
        // `main` loops calling `crash`, which faults (head of nil). `run_rxm` faults on the
        // first iteration. Native must ALSO report `Fault`: without the `stopped()` guard in
        // `rt_tick`/`rt_enter`, the loop's back-edge keeps ticking and eventually sets `hit_cap`,
        // masking the fault as `HitCap` (the driver checks `hit_cap` before `fault`).
        let prog = Program {
            code: vec![
                Instr::Call("crash".into()),       // 0  loop:
                Instr::Jmp("loop".into()),         // 1  (backward edge → rt_tick)
                Instr::Nil(Reg::Loc(0)),           // 2  crash:
                Instr::Head(Reg::Rr, Reg::Loc(0)), // 3  head of nil → fault
                Instr::Ret,                        // 4
            ],
            labels: vec![("loop".into(), 0), ("crash".into(), 2)],
        };
        agree_caps(prog, Caps { steps: 1000, ..DEFAULT_CAPS });
    }

    #[test]
    fn a_non_main_callee_containing_halt_is_rejected_not_miscompiled() {
        // `f` (a `Call` target) contains a `Halt`, which under `run_rxm` ends the whole program
        // with rr==7. Lowering it as a plain `Ret` would resume `main` and yield the WRONG rr==99, so a
        // non-`$main` `Halt` is rejected at partition time → `LowerError` (never `Ran(99)`).
        let prog = Program {
            code: vec![
                Instr::Call("f".into()), // 0
                Instr::Li(Reg::Rr, 99),  // 1
                Instr::Halt,             // 2
                Instr::Li(Reg::Rr, 7),   // 3  f:
                Instr::Halt,             // 4
            ],
            labels: vec![("f".into(), 3)],
        };
        let native = compile_and_run(&prog, DEFAULT_CAPS, OptLevel::default());
        assert!(matches!(native, NativeRun::LowerError(_)), "expected LowerError, got {native:?}");
    }

    #[test]
    fn main_reading_an_arg_sees_zero() {
        // The entry `$main` takes no args (the driver calls it as `(rt_ptr) -> i64`); a `$main`
        // that reads `Arg(0)` must see the init-0 value, matching `run_rxm` (args empty → get(0)=0),
        // not garbage from a mis-shaped multi-param signature called as a one-param fn.
        agree(Program {
            code: vec![Instr::Bin(BinOp::Add, Reg::Rr, Reg::Arg(0), Reg::Arg(0)), Instr::Halt],
            labels: vec![],
        });
    }

    /// `prog`'s result from the rxm interpreter and from native, each of which must run to a value.
    fn rxm_and_native_results(prog: &Program) -> (u64, u64) {
        let rxm = match run_rxm(prog, DEFAULT_CAPS) {
            RxmRun::Ran(o) => o.result,
            other => panic!("rxm did not run to a value: {other:?}"),
        };
        let native = match compile_and_run(prog, DEFAULT_CAPS, OptLevel::default()) {
            NativeRun::Ran(o) => o.result,
            other => panic!("native did not run to a value: {other:?}"),
        };
        (rxm, native)
    }

    /// The crate doc's "Registers across a call", which `agree` cannot test: the two differ on purpose.
    #[test]
    fn a_callee_finds_its_callers_locals_and_rr_in_rxm_and_zero_natively() {
        let callee_reads = |reg| Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 3),
                Instr::Li(Reg::Rr, 1),
                Instr::Call("g".into()),
                Instr::Halt,
                Instr::Mov(Reg::Rr, reg), // 4  g:
                Instr::Ret,
            ],
            labels: vec![("g".into(), 4)],
        };
        assert_eq!(rxm_and_native_results(&callee_reads(Reg::Loc(0))), (3, 0), "the callee's `l0`");
        assert_eq!(rxm_and_native_results(&callee_reads(Reg::Rr)), (1, 0), "the callee's `rr`");
    }

    #[test]
    fn after_a_call_an_rxm_caller_finds_what_its_callee_left_in_the_args() {
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Arg(0), 5),
                Instr::Call("g".into()),
                Instr::Mov(Reg::Rr, Reg::Arg(0)),
                Instr::Halt,
                Instr::Li(Reg::Arg(0), 7), // 4  g:
                Instr::Ret,
            ],
            labels: vec![("g".into(), 4)],
        };
        assert_eq!(rxm_and_native_results(&prog), (7, 5));
    }

    /// Build a recursive `countdown(n)` whose `countdown` subroutine writes `fillers` extra `Loc`
    /// registers and reads every one of them AFTER its self-call — keeping them live across the call so
    /// codegen spills them into the frame, making a genuinely FAT native frame. It self-calls `n` times
    /// before returning. With the frame-size-aware cap, a deep run of this program must `HitCap`
    /// rather than overflow the native stack and abort the process.
    ///
    /// Each filler is an INDEPENDENT function of the runtime argument — `Loc(i) = Arg(0) + (i+1)`,
    /// built as `Li(Loc(i), i+1)` then `Bin(Add, Loc(i), Arg(0), Loc(i))` — and every filler is read
    /// back in `READ_PASSES` full sweeps after the self-call. **Do not "simplify" this into
    /// `Li(Loc(i), 1)`, and do not chain it into `Loc(i) = Arg(0) + Loc(i-1)` either.** Both weaker
    /// shapes hollow out the optimized legs of the totality test below.
    ///
    /// Non-constness alone is not enough. A constant bank is rematerialized wholesale and the frame
    /// collapses, making five of the six legs vacuous. A dependent chain resists rematerialization,
    /// but each `Loc(i)` dies the moment `Loc(i+1)` is computed, so almost no live ranges overlap and
    /// the optimized frame lands a rounding error above the unoptimized one — non-vacuous, yet
    /// measuring the wrong thing. INDEPENDENCE is what bites: every filler is computed from `Arg(0)`
    /// alone at entry, so all of them are simultaneously live across the self-call and regalloc2
    /// splits their live ranges. The repeated read passes matter for the same reason.
    ///
    /// This is the shape `BYTES_PER_VAR`'s safety argument actually rests on (its doc's frame
    /// measurements are this program at 50..3200 fillers), and Cranelift is where that argument is
    /// thinnest: optimized Cranelift frames are LARGER than unoptimized ones, whereas LLVM's opt
    /// level barely moves its frame (see `BYTES_PER_VAR`). An under-charging estimate therefore bites
    /// on optimized Cranelift first, and those are exactly the legs the weaker shapes would silence;
    /// this test is what would notice if the estimate's headroom over this frame closed.
    ///
    /// Each `Loc(i)` is seeded by its own `Li` before being read, so no instruction here READS a
    /// `Loc` this body has not already written: `run_rxm`'s `Call` leaves the caller's locals in
    /// place, so a callee INHERITS them, whereas the native backends give each callee a zeroed
    /// bank. This helper's program is only ever asserted to `HitCap` (never compared against
    /// `run_rxm`), but keeping it inside the definite-assignment contract every `lower_rxm`/`defunc`
    /// output satisfies means it stays usable in an agreement test too.
    fn fat_recursive_countdown(fillers: u32, depth: u64) -> Program {
        // Sweeps over the whole filler bank after the self-call; 4 is where the frame saturates.
        const READ_PASSES: u32 = 4;

        let zero = fillers; // Loc holding the constant 0
        let eqbit = fillers + 1; // Loc holding (n == 0)
        let one = fillers + 2; // Loc holding the constant 1
        let mut code = vec![
            Instr::Li(Reg::Arg(0), depth),   // 0  $main: n = depth
            Instr::Call("countdown".into()), // 1
            Instr::Halt,                     // 2
        ];
        // countdown: entry at index 3. `Loc(i) = n + (i+1)` — each filler a distinct runtime value
        // computed from `Arg(0)` ALONE, so none is rematerializable and all are live at once.
        for i in 0..fillers {
            code.push(Instr::Li(Reg::Loc(i), u64::from(i) + 1));
            code.push(Instr::Bin(BinOp::Add, Reg::Loc(i), Reg::Arg(0), Reg::Loc(i)));
        }
        code.push(Instr::Li(Reg::Loc(zero), 0));
        code.push(Instr::Bin(BinOp::Eq, Reg::Loc(eqbit), Reg::Arg(0), Reg::Loc(zero)));
        code.push(Instr::Jz(Reg::Loc(eqbit), "rec".into())); // n != 0 → recurse
        code.push(Instr::Li(Reg::Rr, 0)); // base case: return 0
        code.push(Instr::Ret);
        let rec_idx = code.len(); // "rec:" label index
        code.push(Instr::Li(Reg::Loc(one), 1));
        code.push(Instr::Bin(BinOp::Sub, Reg::Arg(0), Reg::Arg(0), Reg::Loc(one))); // n -= 1
        code.push(Instr::Call("countdown".into()));
        // Read every filler after the call, several sweeps over the whole bank, so they all stay live
        // ACROSS the call and their live ranges overlap each other (a real, fat spilled frame).
        for _ in 0..READ_PASSES {
            for i in 0..fillers {
                code.push(Instr::Bin(BinOp::Add, Reg::Rr, Reg::Rr, Reg::Loc(i)));
            }
        }
        code.push(Instr::Ret);
        Program { code, labels: vec![("countdown".into(), 3), ("rec".into(), rec_idx)] }
    }

    #[test]
    fn a_fat_frame_deep_recursion_returns_hitcap_at_every_opt_level() {
        // A subroutine with a FAT native frame recursing far deeper than that frame size lets the
        // reserved stack hold must return `HitCap` — total, no abort (an overflow would ABORT the
        // whole process with an uncatchable SIGABRT). That this test completes in-suite (rather than
        // killing the test process) is the proof.
        //
        // Swept over every opt level because `speed`/`speed_and_size` change frame layout, and an
        // estimate that under-charges an optimized frame would let this recursion reach the real
        // stack's end. The optimized legs only MEAN anything because `fat_recursive_countdown`'s
        // fillers are mutually INDEPENDENT functions of `Arg(0)` (see its doc): constants fold away
        // and a dependent chain barely splits any live range, whereas this shape is the one optimized
        // Cranelift blows up — the case `BYTES_PER_VAR = 32` is calibrated against. A failure here is
        // a real totality bug in that constant, not a test to loosen.
        for opt in OPT_LEVELS {
            let prog = fat_recursive_countdown(200, 100_000);
            let run = compile_and_run(&prog, DEFAULT_CAPS, opt);
            assert!(
                matches!(run, NativeRun::HitCap),
                "fat-frame deep recursion must trip the depth cap, not abort, at {opt:?}; got {run:?}"
            );
        }
    }

    /// `$main` calls `fat` ONCE; `fat` writes `fillers` locals, folds them into `Rr` and returns —
    /// a fat frame that is only one call deep, so the depth cap must never trip on it. The dual of
    /// `fat_recursive_countdown`: same fat frame, no recursion.
    fn fat_shallow_call(fillers: u32) -> Program {
        let mut code = vec![
            Instr::Li(Reg::Arg(0), 42), // 0  $main
            Instr::Call("fat".into()),  // 1  (rr holds fat's return afterwards)
            Instr::Halt,                // 2
        ];
        // fat: entry at index 3.
        for i in 0..fillers {
            code.push(Instr::Li(Reg::Loc(i), 1));
        }
        code.push(Instr::Mov(Reg::Rr, Reg::Arg(0))); // return the argument (42)
        for i in 0..fillers {
            code.push(Instr::Bin(BinOp::Add, Reg::Rr, Reg::Rr, Reg::Loc(i))); // fold fillers in
        }
        code.push(Instr::Ret);
        Program { code, labels: vec![("fat".into(), 3)] }
    }

    #[test]
    fn shallow_but_fat_frame_still_runs_to_a_value_at_every_opt_level() {
        // The frame-size-aware cap must NOT spuriously `HitCap` a non-recursive fat-frame program:
        // ~150 locals but only one call deep. Native must `Ran` the value, agreeing with `run_rxm` —
        // at every opt level, since a level that made the cap too tight would show up here as a
        // spurious `HitCap` (the opposite failure mode to the deep-recursion sweep above).
        for opt in OPT_LEVELS {
            // 42 + 150*1 = 192; agree_caps_at checks native == run_rxm (both Ran, same value).
            agree_caps_at(fat_shallow_call(150), DEFAULT_CAPS, opt);
        }
    }

    #[test]
    fn normal_recursion_still_runs_to_a_value() {
        // A small-frame recursion `sum(100)` must still run to `Ran(5050)`, NOT an early `HitCap`:
        // for a small frame `safe_depth` (512 MiB / a tiny frame) is far larger than `caps.stack`,
        // so `native_depth_cap == caps.stack` and depth-100 recursion is nowhere near it.
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Arg(0), 100),
                Instr::Call("sum".to_string()),
                Instr::Halt,
                // sum:
                Instr::Mov(Reg::Loc(0), Reg::Arg(0)),
                Instr::Li(Reg::Loc(1), 0),
                Instr::Bin(BinOp::Eq, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)),
                Instr::Jz(Reg::Loc(2), "rec".to_string()),
                Instr::Li(Reg::Rr, 0),
                Instr::Ret,
                // rec:
                Instr::Li(Reg::Loc(3), 1),
                Instr::Bin(BinOp::Sub, Reg::Arg(0), Reg::Loc(0), Reg::Loc(3)),
                Instr::Call("sum".to_string()),
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Rr),
                Instr::Ret,
            ],
            labels: vec![("sum".to_string(), 3), ("rec".to_string(), 9)],
        };
        // Native must produce the value, not HitCap.
        match compile_and_run(&prog, DEFAULT_CAPS, OptLevel::default()) {
            NativeRun::Ran(o) => assert_eq!(o.result, 5050, "sum(100) should be 5050"),
            other => panic!("sum(100) must Ran(5050), got {other:?}"),
        }
        // And it agrees with the rxm interpreter.
        assert!(matches!(run_rxm(&prog, DEFAULT_CAPS), RxmRun::Ran(o) if o.result == 5050));
    }

    fn signed_bin_prog(op: BinOp, a: i64, b: i64) -> Program {
        Program {
            code: vec![
                Instr::LiInt(Reg::Loc(0), a),
                Instr::LiInt(Reg::Loc(1), b),
                Instr::Bin(op, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        }
    }

    #[test]
    fn signed_arith_cmp_and_conversions_match_rxm() {
        let mut progs = Vec::new();
        for v in [0i64, -42, i64::MIN, i64::MAX] {
            progs.push(Program { code: vec![Instr::LiInt(Reg::Rr, v), Instr::Halt], labels: vec![] });
        }
        for (op, a, b) in [
            (BinOp::IAdd, i64::MIN, i64::MAX),
            (BinOp::IAdd, -10, 3),
            (BinOp::IAdd, 10, -3),
            (BinOp::IAdd, -10, -3),
            (BinOp::ISub, i64::MIN, i64::MIN),
            (BinOp::ISub, -10, 3),
            (BinOp::ISub, 3, -10),
            (BinOp::ISub, 0, i64::MAX),
            (BinOp::IMul, i64::MIN, 0),
            (BinOp::IMul, i64::MIN, 1),
            (BinOp::IMul, -3, -4),
            (BinOp::IMul, -3, 4),
            (BinOp::IDiv, 7, 2),
            (BinOp::IDiv, 7, -2),
            (BinOp::IDiv, -7, 2),
            (BinOp::IDiv, -7, -2),
            (BinOp::IDiv, i64::MIN, 1),
            (BinOp::IDiv, i64::MIN, 2),
            (BinOp::IDiv, 0, -5),
            (BinOp::IMod, 7, 2),
            (BinOp::IMod, 7, -2),
            (BinOp::IMod, -7, 2),
            (BinOp::IMod, -7, -2),
            (BinOp::IMod, i64::MIN, 1),
            (BinOp::IMod, i64::MIN, 2),
            (BinOp::IMod, 0, -5),
        ] {
            progs.push(signed_bin_prog(op, a, b));
        }
        for (a, b) in [
            (-1, 0),
            (0, -1),
            (i64::MIN, i64::MAX),
            (i64::MAX, i64::MIN),
            (-5, -2),
            (-2, -5),
            (0, 0),
            (-5, -5),
            (i64::MIN, i64::MIN),
            (i64::MAX, i64::MAX),
        ] {
            for op in [BinOp::IEq, BinOp::INe, BinOp::ILt, BinOp::ILe, BinOp::IGt, BinOp::IGe] {
                progs.push(signed_bin_prog(op, a, b));
            }
        }
        for n in [0u64, 42, i64::MAX as u64] {
            progs.push(Program {
                code: vec![Instr::Li(Reg::Loc(0), n), Instr::NatToInt(Reg::Rr, Reg::Loc(0)), Instr::Halt],
                labels: vec![],
            });
        }
        for i in [0i64, 42, i64::MAX] {
            progs.push(Program {
                code: vec![Instr::LiInt(Reg::Loc(0), i), Instr::IntToNat(Reg::Rr, Reg::Loc(0)), Instr::Halt],
                labels: vec![],
            });
        }
        for prog in progs {
            for opt in OPT_LEVELS {
                agree_caps_at(prog.clone(), DEFAULT_CAPS, opt);
            }
        }
    }

    #[test]
    fn signed_traps_match_rxm_fault_text() {
        let mut progs = Vec::new();
        for (op, a, b) in [
            (BinOp::IAdd, i64::MAX, 1),
            (BinOp::IAdd, i64::MIN, -1),
            (BinOp::ISub, i64::MIN, 1),
            (BinOp::ISub, 0, i64::MIN),
            (BinOp::IMul, i64::MIN, -1),
            (BinOp::IMul, 1i64 << 32, 1i64 << 32),
            (BinOp::IDiv, i64::MIN, -1),
            (BinOp::IMod, i64::MIN, -1),
            (BinOp::IDiv, 7, 0),
            (BinOp::IDiv, i64::MIN, 0),
            (BinOp::IMod, 7, 0),
            (BinOp::IMod, i64::MIN, 0),
        ] {
            progs.push(signed_bin_prog(op, a, b));
        }
        for n in [1u64 << 63, u64::MAX] {
            progs.push(Program {
                code: vec![Instr::Li(Reg::Loc(0), n), Instr::NatToInt(Reg::Rr, Reg::Loc(0)), Instr::Halt],
                labels: vec![],
            });
        }
        for i in [-1i64, i64::MIN] {
            progs.push(Program {
                code: vec![Instr::LiInt(Reg::Loc(0), i), Instr::IntToNat(Reg::Rr, Reg::Loc(0)), Instr::Halt],
                labels: vec![],
            });
        }
        progs.push(Program {
            code: vec![
                Instr::LiInt(Reg::Loc(0), i64::MAX),
                Instr::LiInt(Reg::Loc(1), 1),
                Instr::Bin(BinOp::IAdd, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Li(Reg::Rr, 99),
                Instr::Halt,
            ],
            labels: vec![],
        });
        for prog in progs {
            let RxmRun::Fault(rxm_msg) = run_rxm(&prog, DEFAULT_CAPS) else {
                panic!("expected rxm Fault for {prog:?}");
            };
            for opt in OPT_LEVELS {
                match compile_and_run(&prog, DEFAULT_CAPS, opt) {
                    NativeRun::Fault(msg) => assert_eq!(msg, rxm_msg, "fault mismatch at {opt:?}"),
                    other => panic!("expected Fault({rxm_msg:?}) at {opt:?}, got {other:?}"),
                }
            }
        }
    }
}
