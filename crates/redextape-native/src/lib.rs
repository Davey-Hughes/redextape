//! The native backend: Core -> rxm -> machine code (JIT/AOT via Cranelift, or JIT via
//! LLVM), a fourth oracle leg with two swappable codegen backends behind the `Codegen` seam.
//!
//! # What native and the rxm interpreter do differently
//! Both machines hold the heap core (`redextape_core::heap`), so cells, boxes, the heap cap and the heap faults are
//! one piece of code. Outside it they differ as follows, each for the reason given.
//!
//! * **Steps.** The rxm interpreter charges a step for every instruction it completes; native charges one only at a
//!   backward `jz` or `jmp`, and bounds calls with the depth cap instead. A guard is a runtime call, so one per
//!   instruction would cost what the JIT saves, and a guard on every loop and every call is enough to end any run
//!   that would not end. A run the rxm interpreter stops at its step cap can therefore run to its end natively.
//! * **The mem cap.** Only the rxm interpreter has one. It bounds the words the interpreter copies aside at a `call`
//!   to save the caller's locals. A native `call` passes only its argument words: the caller's registers stay in the
//!   caller's own native frame, and the depth cap bounds how many of those frames there are.
//! * **The stack cap.** Both refuse a `call` made while `caps.stack` calls have not returned: the rxm interpreter
//!   checks `stack.len() >= caps.stack` before it saves a frame, and native counts the call into `depth` first and
//!   checks `depth > min(caps.stack, safe_depth)`. The one difference is `safe_depth`, a safe-side estimate of how
//!   many of the program's largest frames fit on the run thread's stack (`shared::native_depth_cap`): native frames
//!   are on that real stack, and a call past its end would abort the process instead of ending the run at a cap.
//! * **Registers across a call.** Both keep the convention `tm::Reg` states: a `call` keeps the caller's `Loc`s and
//!   promises nothing for its `Arg`s or `rr`. The rxm interpreter runs every frame in one register file and saves
//!   only what the convention keeps, the caller's locals. Native compiles each subroutine to a function of its own,
//!   whose registers are its own: its parameter `Arg`s from the call's arguments and every other register at zero.
//!   So an rxm callee finds its caller's locals and `rr` where a native one finds zero, and after a `call` an rxm
//!   caller finds what its callee left in the `Arg`s where a native one finds its own.
//! * **A malformed program.** Native compiles every subroutine before the run starts, so it refuses, as a
//!   `NativeRun::LowerError` (an `AotError` from `emit_object`), a program `analysis::partition` cannot split into
//!   subroutines (an undefined label, control flow past the end of `code`, a `halt` in a callee, two subroutines
//!   sharing code) and one with a register index at or over `MAX_REGISTERS`. The rxm interpreter needs no
//!   subroutines and resolves a label only when a run takes it: it faults when a run takes a jump or call to an
//!   undefined label or runs past the end of `code`, faults before its first step on an over-cap register, and runs
//!   a `halt` in a callee or shared code as written.
//! * **After a fault.** The rxm interpreter stops on the instruction that faulted. A native callee that faults or
//!   trips a cap leaves through its exit block, which returns to its caller, and the caller runs on to its next guard
//!   or its own `ret` before it leaves too: a native return leaves only the callee, and the walk puts no guard after
//!   a call. Running on cannot change the answer: once the runtime has latched the stop its heap calls do nothing
//!   and every guard leaves, every loop and every recursion passes a guard, and the driver reports the latched fault
//!   or cap, not the word returned.

// Test code is exempt from `pedantic`, for the reason `clippy.toml` gives for the
// unwrap/expect/panic set: an assertion is a deliberate panic, and a probe that casts a `u64` step
// count to `f64` to print a ratio is not a defect. `cfg_attr` rather than an attribute on each test
// module — under `--all-targets` each lib compiles twice, and `cfg(test)` holds only in the
// test-harness pass, so production warnings still surface from the other one.
//
// This ALSO covers the six `#[cfg(all(test, ...))]` modules in redextape-native that
// clippy.toml's header calls out as unreachable by clippy's own in-test detection: that limitation
// is specific to clippy's `is_in_test` heuristic, and this is ordinary `cfg` evaluation.
#![cfg_attr(test, allow(clippy::pedantic))]
use redextape_core::core::{Core, NodeId};
#[cfg(any(feature = "cranelift", feature = "llvm"))]
use redextape_core::tm::lower_program;
use redextape_core::tm::{Caps, LowerError, RxmOutcome};
use std::path::PathBuf;

pub mod analysis;
#[cfg(feature = "cranelift")]
pub mod aot;
#[cfg(feature = "clif")]
pub mod codegen;
#[cfg(all(test, any(feature = "cranelift", feature = "llvm")))]
mod codegen_snapshots;
#[cfg(feature = "cranelift")]
pub mod jit;
#[cfg(feature = "ll")]
mod ll_inst;
#[cfg(feature = "ll")]
mod ll_text;
#[cfg(feature = "llvm")]
pub mod llvm;
#[cfg(any(feature = "clif", feature = "llvm", feature = "ll"))]
mod lower;
#[cfg(any(feature = "cranelift", feature = "llvm"))]
pub mod measure;
#[cfg(feature = "clif")]
mod module_free;
#[cfg(feature = "step")]
mod rt_calls;
#[cfg(any(feature = "clif", feature = "llvm", feature = "ll", feature = "step"))]
mod rt_imports;
#[cfg(any(feature = "clif", feature = "llvm", feature = "ll"))]
pub mod shared;

#[cfg(feature = "cranelift")]
pub use aot::{LinkOptions, LinkerChoice, emit_object, link_executable};
#[cfg(feature = "ll")]
pub use ll_inst::{Intrinsic, LlBlock, LlBlockKind, LlBody, LlInst, LlOperand, LlPart, LlPred, ValueId};
#[cfg(feature = "ll")]
pub use ll_text::{LlFunction, LlLine, LlModule, llvm_text};
#[cfg(feature = "clif")]
pub use module_free::{
    CodeRange, CodeReloc, Listing, MachineFunction, build_clif, build_listing, isa_free_config, machine_code,
    machine_function, machine_isa,
};
#[cfg(feature = "step")]
pub use rt_calls::{answer, refusal};
#[cfg(any(feature = "clif", feature = "ll", feature = "step"))]
pub use rt_imports::RtFn;
#[cfg(any(feature = "clif", feature = "ll"))]
pub use shared::decline_reason;
#[cfg(any(feature = "clif", feature = "cranelift", feature = "llvm"))]
pub use shared::safe_depth_for_stack;

/// An ahead-of-time (AOT) object-emission / link failure. Defined unconditionally (not behind the
/// `cranelift` feature) so the no-`cranelift` `emit_object` stub can name it too. `emit_object` yields
/// `Unsupported`/`Lower`/`Codegen`/`Object`, and `link_executable` the rest.
#[derive(Debug)]
pub enum AotError {
    /// The program is out of scope for AOT emission (a result type with a type variable in it, or an
    /// over-cap register index) — rejected before emitting, never a panic.
    Unsupported(String),
    /// Partitioning the rxm `Program` into subroutines failed (`analysis::partition`).
    Lower(LowerError),
    /// The shared Cranelift codegen reported an error translating a subroutine.
    Codegen(String),
    /// Building or emitting the object (ISA setup, `declare`/`define`, `emit`) failed.
    Object(String),
    /// The link failed, or its output names no file, or the object could not be written next to it.
    Link(String),
    /// The C compiler that drives the link was not found by the name held here.
    NoLinker(String),
    /// `cargo`, which builds the runtime, was not found by the name held here.
    NoCargo(String),
    /// The checkout this crate was compiled from, named here, is gone. The runtime is built there.
    NoCheckout(PathBuf),
    /// The runtime did not build in `checkout`. `output` is what cargo said.
    RuntimeBuild { checkout: PathBuf, output: String },
    /// The runtime built in the checkout, named here, does not define the entry the object calls: its source has
    /// changed since this crate was compiled.
    RuntimeChanged(PathBuf),
}

impl std::fmt::Display for AotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AotError::Unsupported(m) => write!(f, "unsupported for AOT emission: {m}"),
            AotError::Lower(e) => write!(f, "lowering/partition error: {e:?}"),
            AotError::Codegen(m) => write!(f, "native codegen error: {m}"),
            AotError::Object(m) => write!(f, "object emission error: {m}"),
            AotError::Link(m) => write!(f, "link error: {m}"),
            AotError::NoLinker(cc) => write!(
                f,
                "no C compiler: {}\n  \
                 linking an executable needs one; install it, or name another with `CC`",
                not_found(cc)
            ),
            AotError::NoCargo(cargo) => {
                write!(f, "{}\n  it builds the runtime an executable is linked with", not_found(cargo))
            }
            AotError::NoCheckout(checkout) => write!(
                f,
                "the checkout this `redextape` was built from is gone: `{}`\n  \
                 the runtime an executable is linked with is built there",
                checkout.display()
            ),
            AotError::RuntimeBuild { checkout, output } => write!(
                f,
                "the runtime an executable is linked with did not build in `{}`:\n{output}",
                checkout.display()
            ),
            AotError::RuntimeChanged(checkout) => write!(
                f,
                "the checkout `{}` has changed since this `redextape` was built, so its runtime no longer matches\n  \
                 build `redextape` again",
                checkout.display()
            ),
        }
    }
}

impl std::error::Error for AotError {}

/// Whether `program` is a path to a file, which is not looked for on the `PATH`.
fn has_directory(program: &str) -> bool {
    program.contains(std::path::MAIN_SEPARATOR)
}

fn not_found(program: &str) -> String {
    if has_directory(program) {
        format!("`{program}` is not a file")
    } else {
        format!("`{program}` is not on the `PATH`")
    }
}

/// Without the `cranelift` feature there is no codegen backend to emit an object file; report that
/// as `Unsupported` (mirroring how `run_native` stubs) rather than failing to build the crate.
///
/// # Errors
/// Always returns `AotError::Unsupported` — this build has no `cranelift` feature, so there is no
/// codegen to run. Caller: rebuild with `--features cranelift` (the default) to emit an object.
#[cfg(not(feature = "cranelift"))]
pub fn emit_object(
    _prog: &redextape_core::tm::Program,
    _caps: Caps,
    _ty: &redextape_core::ty::Ty,
    _language: redextape_core::language::Language,
    _opt: OptLevel,
) -> Result<Vec<u8>, AotError> {
    Err(AotError::Unsupported("redextape-native built without the `cranelift` feature".into()))
}

/// Which system linker to request via `cc`. Defined here (rather than only in `aot`) so the
/// no-`cranelift` stub `link_executable` below can still name it -- see `aot::LinkerChoice` for the
/// real (feature-gated) type and its selection policy.
#[cfg(not(feature = "cranelift"))]
#[derive(Clone, Debug)]
pub enum LinkerChoice {
    Auto,
    Default,
    Named(String),
}

/// Options for `link_executable`. See `aot::LinkOptions` (the feature-gated real type) for details.
#[cfg(not(feature = "cranelift"))]
#[derive(Clone, Debug)]
pub struct LinkOptions {
    pub linker: LinkerChoice,
    pub strip: bool,
}

#[cfg(not(feature = "cranelift"))]
impl Default for LinkOptions {
    fn default() -> Self {
        LinkOptions { linker: LinkerChoice::Auto, strip: false }
    }
}

/// Without the `cranelift` feature there is no linker driver to invoke; report that as
/// `Unsupported` (mirroring `emit_object`'s stub) rather than failing to build the crate.
///
/// # Errors
/// Always returns `AotError::Unsupported` — this build has no `cranelift` feature, so there is no
/// object to link. Caller: rebuild with `--features cranelift` (the default) to link an executable.
#[cfg(not(feature = "cranelift"))]
pub fn link_executable(_obj: &[u8], _out: &std::path::Path, _opts: &LinkOptions) -> Result<(), AotError> {
    Err(AotError::Unsupported("redextape-native built without the `cranelift` feature".into()))
}

/// The outcome of running a program natively. Decoding to a `Value` is separate (`decode_rxm_reason`),
/// mirroring `run_tm_fitted` + `decode_tape_reason`.
#[derive(Clone, Debug)]
pub enum NativeRun {
    Ran(RxmOutcome),
    HitCap,
    Fault(String),
    LowerError(LowerError),
}

/// A `LowerError::Unsupported` reporting that `redextape-native` was built without `feature`'s
/// codegen backend compiled in. Available in every feature config (including neither), so both
/// `run_native_with` variants below can name it. When BOTH backends are compiled in, every call site
/// is `#[cfg]`'d out (every arm has its real backend), so this legitimately goes unused there.
#[allow(dead_code)]
fn unsupported(feature: &str) -> NativeRun {
    NativeRun::LowerError(LowerError::Unsupported {
        node: NodeId::default(),
        what: format!("redextape-native built without the `{feature}` feature"),
    })
}

/// The optimization level, shared by BOTH backends. Unconditional (no feature gate) so downstream
/// code can name it in any build configuration.
///
/// The naming follows LLVM, which is the backend that can express every variant distinctly: `O0`..`O3`
/// are its speed-oriented ladder, and `Os`/`Oz` are its two SIZE-oriented levels, which are not
/// simply points on that ladder — they trade throughput for code size. They are opt-in: `O3` remains
/// the default. See `llvm::pass_pipeline` / `llvm::opt_level` / `llvm::size_attributes` for how each
/// variant reaches LLVM, and `codegen::cranelift_opt_level` for how the six collapse onto Cranelift's
/// three (`none`/`speed`/`speed_and_size`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OptLevel {
    /// No optimization: the IR pass pipeline is skipped entirely and codegen runs unoptimized. The
    /// unoptimized leg the `O0 == O1..O3/Os/Oz` differential compares every other level against.
    O0,
    /// `-O1`: the cheap, mostly-local pipeline.
    O1,
    /// `-O2`: the standard optimization pipeline.
    O2,
    /// `-O3`: the most aggressive speed-oriented pipeline (more inlining and unrolling than `-O2`).
    #[default]
    O3,
    /// `-Os`: optimize for SIZE while keeping most of `-O2`'s speed work — the passes back off
    /// the transforms that trade code size for throughput (inlining thresholds, loop unrolling,
    /// vectorization). Carried by the `default<O2>` pipeline plus the `optsize` function attribute.
    Os,
    /// `-Oz`: aggressively MINIMIZE size, accepting a speed cost `Os` would not. Carried by the
    /// `default<O2>` pipeline plus the `minsize` AND `optsize` function attributes (matching what
    /// `clang -Oz` emits).
    Oz,
}

/// Which native codegen backend to run. Unconditional (no feature gate) for the same reason as
/// `OptLevel`; an arm whose backend isn't compiled in reports `unsupported(..)` at call time.
#[derive(Clone, Copy, Debug)]
pub enum Codegen {
    /// The Cranelift backend. `opt` selects the ISA's `opt_level` — see `codegen::cranelift_opt_level`
    /// for the six-to-three collapse. Cranelift has no IR-pass-pipeline knob equivalent to LLVM's
    /// `default<O_>`; the level reaches instruction selection and register allocation only.
    Cranelift { opt: OptLevel },
    /// The LLVM backend. `opt` selects BOTH the IR pass pipeline (`llvm::pass_pipeline`'s
    /// `default<O_>`, plus the `optsize`/`minsize` attributes for the size levels) and the JIT's own
    /// codegen level (`llvm::opt_level`) — so all six variants stay distinct here, unlike Cranelift.
    Llvm { opt: OptLevel },
}

/// Lower `core` and run it on the selected native codegen backend. `run_native` == Cranelift.
///
/// This is the `any(cranelift, llvm)` half of `run_native_with`: at least one backend is compiled
/// in, so lowering to `Program` is always worth attempting first; each match arm then runs its own
/// backend if compiled in, or reports `unsupported(..)` otherwise.
#[cfg(any(feature = "cranelift", feature = "llvm"))]
#[must_use]
pub fn run_native_with(core: &Core, caps: Caps, codegen: Codegen) -> NativeRun {
    let prog = match lower_program(core) {
        Ok(p) => p,
        Err(e) => return NativeRun::LowerError(e),
    };
    match codegen {
        Codegen::Cranelift { opt } => {
            #[cfg(feature = "cranelift")]
            {
                jit::compile_and_run(&prog, caps, opt)
            }
            #[cfg(not(feature = "cranelift"))]
            {
                let _ = (&prog, caps, opt);
                unsupported("cranelift")
            }
        }
        Codegen::Llvm { opt } => {
            #[cfg(feature = "llvm")]
            {
                llvm::compile_and_run(&prog, caps, opt)
            }
            #[cfg(not(feature = "llvm"))]
            {
                let _ = (&prog, caps, opt);
                unsupported("llvm")
            }
        }
    }
}

/// Neither backend is compiled in: there is no codegen to lower a `Program` for, so this variant
/// skips `lower_program` entirely and reports `unsupported(..)` for whichever backend was asked for.
#[cfg(not(any(feature = "cranelift", feature = "llvm")))]
#[must_use]
pub fn run_native_with(_core: &Core, caps: Caps, codegen: Codegen) -> NativeRun {
    let _ = caps;
    match codegen {
        Codegen::Cranelift { opt } => {
            let _ = opt;
            unsupported("cranelift")
        }
        Codegen::Llvm { opt } => {
            let _ = opt;
            unsupported("llvm")
        }
    }
}

/// Lower `core` (reusing `lower_rxm`/`defunc`), JIT-compile, and run on the Cranelift backend at the
/// default optimization level. Panic-free, bounded by `caps`. Exactly
/// `run_native_with(core, caps, Codegen::Cranelift { opt: OptLevel::default() })`.
#[must_use]
pub fn run_native(core: &Core, caps: Caps) -> NativeRun {
    run_native_with(core, caps, Codegen::Cranelift { opt: OptLevel::default() })
}

#[cfg(test)]
mod tests {
    #[test]
    fn crate_builds_and_exposes_run_native() {
        // A trivial smoke test: the public surface exists and links.
        use redextape_core::desugar::desugar;
        use redextape_core::parser::parse;
        use redextape_core::tm::DEFAULT_CAPS;
        let core = desugar(&parse("1 + 2").0.unwrap());
        let _ = crate::run_native(&core, DEFAULT_CAPS);
    }
}

#[cfg(all(test, feature = "cranelift"))]
mod run_native_tests {
    // Clippy's `allow-*-in-tests` keys (see `clippy.toml`) recognize a BARE `#[cfg(test)]` only, not
    // the feature-gated form this module needs, so the test exemption is restated here.
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use redextape_core::tm::{DEFAULT_CAPS, decode_rxm_reason};
    use redextape_core::{desugar::desugar, parser::parse, run, value::Value};

    fn native_value(src: &str) -> Value {
        let core = desugar(&parse(src).0.unwrap());
        let expected = run(src).unwrap();
        match run_native(&core, DEFAULT_CAPS) {
            NativeRun::Ran(o) => decode_rxm_reason(&o, &expected).expect("decode"),
            other => panic!("native did not run {src}: {other:?}"),
        }
    }

    #[test]
    fn end_to_end_values() {
        assert_eq!(native_value("1 + 2 * 3"), Value::Int(7));
        assert_eq!(native_value("3 - 5"), Value::Int(-2));
        assert_eq!(native_value("let a: Nat = 3; a - 5"), Value::Nat(0));
        assert_eq!(native_value("if 2 > 1 { 10 } else { 20 }"), Value::Int(10));
        assert_eq!(native_value("fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)"), Value::Int(15));
        assert_eq!(native_value("head(tail([1, 2, 3]))"), Value::Int(2));
        // Escapes unary's `MAX_FIELD_WIDTH` ceiling: a value the unary TM can't represent (> 64).
        assert_eq!(native_value("100 * 100"), Value::Int(10_000));
    }

    #[test]
    fn higher_order_defuncs_and_runs() {
        assert_eq!(
            native_value(
                "fn map(xs,f){ if is_empty(xs){nil}else{cons(f(head(xs)),map(tail(xs),f))} } fn add1(x){x+1} \
                 head([5,6].map(add1))"
            ),
            Value::Int(6)
        );
    }

    #[test]
    fn faults_and_caps() {
        let core = desugar(&parse("head(nil)").0.unwrap());
        assert!(matches!(run_native(&core, DEFAULT_CAPS), NativeRun::Fault(_)));
        let spin = desugar(&parse("fn spin(n){ spin(n) } spin(0)").0.unwrap());
        assert!(matches!(run_native(&spin, DEFAULT_CAPS), NativeRun::HitCap));
    }
}
