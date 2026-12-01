//! Codegen-agnostic preparation shared by the Cranelift and LLVM backends: the register-cap guard,
//! subroutine arity, the frame-size-aware recursion-depth cap, and the name LLVM gets for a subroutine.
//! No codegen-library types here — only `Program`/`Subroutine` analysis — so both backends (and
//! neither-needs-the-other) reuse it.

#[cfg(any(feature = "llvm", feature = "ll"))]
use std::borrow::Cow;

#[cfg(any(feature = "clif", feature = "cranelift", feature = "llvm"))]
use redextape_core::core::NodeId;
#[cfg(any(feature = "cranelift", feature = "llvm"))]
use redextape_core::tm::Caps;
use redextape_core::tm::{LowerError, Program, Reg};
#[cfg(any(feature = "cranelift", feature = "llvm"))]
use redextape_native_rt::RUN_STACK_SIZE;

#[cfg(any(feature = "clif", feature = "cranelift", feature = "llvm"))]
use crate::analysis::partition;
use crate::analysis::{Subroutine, for_each_operand};

/// Reserved off the top of `RUN_STACK_SIZE` (the crate-neutral run-thread stack size, defined once
/// in `redextape_native_rt` and shared by the JIT drivers' run threads and the AOT run thread in
/// `rt_run`, so they can never drift) for the outermost run frame plus host bookkeeping; the
/// recursion budget is `RUN_STACK_SIZE - STACK_MARGIN`.
#[cfg(any(feature = "cranelift", feature = "llvm"))]
const STACK_MARGIN: usize = 8 << 20;

/// Deliberately conservative bytes charged per register slot when estimating a native frame — one
/// Cranelift `Variable`, or one LLVM entry-block `alloca`, depending on the backend.
///
/// Measurements, both backends (this constant underwrites TWO frame layouts at SIX opt levels
/// each, so tightening it means clearing all of them):
/// * Cranelift at `opt_level=none`: ~8–16 bytes per local (i64 slot + no-reg-reuse spills).
/// * Cranelift at `speed`/`speed_and_size` — **the binding case for Cranelift, and LARGER than
///   `none`**: read out of the emitted prologue's `sp` adjustment for a recursive subroutine whose
///   every local is a non-rematerializable function of the argument and is live across the
///   self-call. Frames measured (aarch64, `sub sp` + saved-register pushes), unoptimized → optimized:
///   50 locals `432 → 832`, 100 `832 → 2368`, 200 `1632 → 4656`, 400 `3232 → 9376`,
///   800 `6432 → 18976`, 1600 `12832 → 38192`, 3200 `25632 → 76592`. Optimization roughly TRIPLES
///   the frame (live-range splitting spills more distinct values than there are rxm registers), and
///   the ratio converges from below to **~3.0 words per rxm register** — bounded, not growing.
/// * LLVM, a 203-local frame (`8832` bytes charged): ~1680 bytes actual, and the opt level barely
///   moves it — by under 2%, in a direction that is SHAPE-dependent rather than structural: `O1+` is
///   LARGER than `O0` for the independent shape `jit.rs`'s totality sweep ships (+1.9% at 200 fillers,
///   +0.5% at 800) and smaller (−1.9%) for the dependent chain the `llvm.rs` fixture uses.
///
///   Do not reason that `O1+` always shrinks LLVM's frames (`mem2reg`/SROA promoting the register banks
///   into SSA) and so makes `O0` its binding case: the shrink holds only for the fixture `llvm.rs`
///   happens to use, and that is the same "optimization only shrinks frames" reasoning the Cranelift row
///   above already disproves. No safety consequence either way: LLVM sits at ~8 bytes per register slot
///   against the 32 charged (4.3–5.2x headroom) at EVERY level, nowhere near binding.
///
/// **Cranelift at `speed`/`speed_and_size` is therefore the binding case for BOTH backends** — the
/// fattest frame measured anywhere, at any level, on either backend.
///
/// The Cranelift numbers above were read off AOT objects (`aot::emit_object`, the path `objdump` can
/// read) and transfer to the JIT verbatim: emitting with `is_pic=false` — the JIT's exact flag, see
/// `codegen::jit_flags` — produces byte-identical `countdown` prologues and identical object sizes. There is
/// no separate JIT calibration to keep in sync with this one.
///
/// `32` = 4 words charged per register slot, against the ~3.0 words optimized Cranelift was measured
/// to use: the margin is ~4.8x at 50 locals and converges to ~1.33x for thousands. It over-estimates
/// on purpose — over-estimating yields a SHALLOWER safe depth (earlier, harmless `HitCap`), whereas
/// under-estimating risks a real stack overflow (a process abort), which is unacceptable. Totality
/// wins over tightness, so this must not be tightened toward the measured numbers.
///
/// Inlining does not break the estimate even though it makes one native frame hold several
/// subroutines' worth of slots: inlining a call also inlines that callee's own `rt_enter`, so the
/// bytes-per-`rt_enter` ratio is preserved — a frame that is `k` merged frames deep also charges the
/// depth counter `k` times before recursing again.
#[cfg(any(feature = "clif", feature = "cranelift", feature = "llvm"))]
const BYTES_PER_VAR: u64 = 32;

/// Fixed per-frame overhead added on top of the per-slot estimate: return address, saved registers,
/// the backend's prologue (Cranelift's, or the one LLVM's register allocator emits), and ABI slop.
/// Also guarantees `frame_bytes >= 1`, so the `safe_depth` division can never divide by zero.
#[cfg(any(feature = "clif", feature = "cranelift", feature = "llvm"))]
const FRAME_BASE: u64 = 2048;

/// A few extra "words" folded into every subroutine's frame estimate to cover `Rr` and the temporary
/// `Variable`s codegen introduces beyond the `Loc`/`Arg` banks.
#[cfg(any(feature = "clif", feature = "cranelift", feature = "llvm"))]
const FRAME_SLACK_WORDS: u64 = 8;

/// Upper bound on a `Reg::Loc`/`Reg::Arg` index, matching `run_rxm`'s `MAX_REGISTERS` (`rxm.rs`).
/// Each register becomes a `Variable`, so a bank sized to a billion-plus index would make the
/// per-function `Vec::with_capacity(n_locals)`/arg allocation attempt tens of GB, whose failure
/// aborts the whole process. We reject any such `Program` up front (see `reg_over_cap`).
pub(crate) const MAX_REGISTERS: u32 = 1_000_000;

/// True if any `Reg::Loc(n)`/`Reg::Arg(n)` operand anywhere in `prog` reaches `MAX_REGISTERS`.
/// `run_rxm` faults on this to avoid an allocation-abort; we reject it as `LowerError` (both are
/// "not a value", so the oracle treats an over-cap register bank as out of scope). The KEY property
/// is that we never build a function for such a `Program`, so there is no multi-GB allocation.
pub(crate) fn reg_over_cap(prog: &Program) -> bool {
    prog.code.iter().any(|instr| {
        let mut over = false;
        for_each_operand(instr, |reg, _write| {
            if let Reg::Loc(n) | Reg::Arg(n) = reg {
                over |= n >= MAX_REGISTERS;
            }
        });
        over
    })
}

/// How many `Arg` params a subroutine's native function takes. The entry (`$main`, `entry == 0`) is
/// always invoked by the driver as `(rt_ptr) -> I64` with NO args, so it takes `0` regardless of the
/// `Arg`s its body reads (a hand-built `$main` reading `Arg(i)` sees the init-`0` value — an entry
/// takes no arguments); every other subroutine takes its `arity` args from the caller. Used
/// consistently for the signature, the `Call` argument count, and the from-params init.
pub(crate) fn param_count(sub: &Subroutine) -> u32 {
    if sub.entry == 0 { 0 } else { sub.arity }
}

/// Number of `Arg` `Variable`s `translate_subroutine` allocates for `sub`: every `Arg(i)` its body
/// references (read OR written — a write sets up a callee's argument), floored at `param_count`.
/// Shared with the frame-size estimate (`max_frame_words`) so the two never drift: the depth cap is
/// computed from exactly the `Variable` count codegen materialises.
pub(crate) fn n_arg_vars(prog: &Program, sub: &Subroutine) -> u32 {
    let mut max_arg: Option<u32> = None;
    // `.get()` rather than `prog.code[idx]`: `analysis::reachable_from` only records indices it
    // successfully read, so `sub.body` can never be out of range — but the panic-free style is
    // uniform across this crate, and a bounds panic here would be a totality violation.
    for instr in sub.body.iter().filter_map(|&idx| prog.code.get(idx)) {
        for_each_operand(instr, |reg, _write| {
            if let Reg::Arg(n) = reg {
                max_arg = Some(max_arg.map_or(n, |m| m.max(n)));
            }
        });
    }
    max_arg.map_or(0, |m| m + 1).max(param_count(sub))
}

/// Worst-case frame-size-aware recursion depth that fits inside `budget_bytes`.
#[cfg(any(feature = "clif", feature = "cranelift", feature = "llvm"))]
#[must_use]
pub(crate) fn safe_depth_for_subs(prog: &Program, subs: &[Subroutine], budget_bytes: u64) -> u64 {
    let max_frame_words =
        subs.iter().map(|sub| u64::from(n_arg_vars(prog, sub)) + u64::from(sub.n_locals)).max().unwrap_or(0)
            + FRAME_SLACK_WORDS;
    let frame_bytes = max_frame_words.saturating_mul(BYTES_PER_VAR).saturating_add(FRAME_BASE);
    budget_bytes / frame_bytes
}

/// The frame-size-aware recursion-depth cap: `min(caps.stack, safe_depth)`, where `safe_depth` is
/// how many worst-case native frames fit in the reserved recursion budget.
///
/// Native keeps each call frame's `Loc`/`Arg`/`Rr` on the REAL OS call stack (not a `Vec<RxmFrame>`
/// like the reference) — as Cranelift `Variable`s, or as LLVM entry-block `alloca`s — so a program
/// whose worst subroutine has many registers builds a fat native frame. If the plain depth cap
/// (`caps.stack`) let such a program recurse that deep, it would overflow the run thread's stack —
/// an uncatchable `SIGABRT`, violating totality. Instead we bound depth by the stack budget:
/// `max_frame_words` (the largest `n_locals + n_args` over all subroutines, plus
/// `FRAME_SLACK_WORDS`) × `BYTES_PER_VAR` + `FRAME_BASE` conservatively over-estimates one native
/// frame, and `safe_depth = budget / frame_bytes` is how many fit.
///
/// The estimate is BACKEND- and OPT-LEVEL-agnostic by construction: it is computed from the RXM
/// `Program` alone, and `BYTES_PER_VAR` is calibrated (see its doc) against **Cranelift at
/// `speed`/`speed_and_size` — the binding case for both backends**. LLVM is nowhere near binding at
/// any level (see `BYTES_PER_VAR`). Inlining, where a backend does it, preserves the
/// bytes-per-`rt_enter` ratio. So a level the constant was not measured at cannot make the bound
/// unsafe — but tightening the constant toward either backend's measurement would.
///
/// This cap is computed at EMIT time (both for the JIT, immediately before running, and for AOT,
/// baked into the CONFIG blob `emit_object` writes) against `RUN_STACK_SIZE` — the same constant the
/// run thread is spawned with, whether that's a JIT's thread (`jit.rs`, `llvm.rs`) or the AOT
/// binary's thread (`redextape_native_rt::rt_run`). All of them take `RUN_STACK_SIZE` from
/// `redextape_native_rt` rather than each declaring its own duplicate stack-size literal, so the
/// invariant below can never be violated by them drifting out of sync.
///
/// # Invariant (the totality guarantee)
/// `native_depth_cap * frame_bytes + STACK_MARGIN <= RUN_STACK_SIZE`. Integer division gives
/// `safe_depth * frame_bytes <= RUN_STACK_SIZE - STACK_MARGIN`, and `native_depth_cap <= safe_depth`,
/// so the depth cap ALWAYS trips before the native stack is exhausted — for ANY program, no process
/// abort, ever. `frame_bytes >= FRAME_BASE >= 1`, so the division never divides by zero.
#[cfg(any(feature = "cranelift", feature = "llvm"))]
pub(crate) fn native_depth_cap(prog: &Program, subs: &[Subroutine], caps: Caps) -> u64 {
    caps.stack.min(safe_depth_for_subs(prog, subs, (RUN_STACK_SIZE - STACK_MARGIN) as u64))
}

/// Conservative recursion-depth limit so native frames stay within `budget_bytes`, used by callers
/// managing their own stack budget (such as a guest stack in the browser).
///
/// # Errors
/// Returns [`LowerError::Unsupported`] if any register index reaches [`MAX_REGISTERS`] or
/// [`partition`] rejects `prog`.
#[cfg(any(feature = "clif", feature = "cranelift", feature = "llvm"))]
pub fn safe_depth_for_stack(prog: &Program, budget_bytes: u64) -> Result<u64, LowerError> {
    if reg_over_cap(prog) {
        return Err(LowerError::Unsupported {
            node: NodeId::default(),
            what: format!("register index exceeds MAX_REGISTERS ({MAX_REGISTERS})"),
        });
    }
    let subs = partition(prog)?;
    Ok(safe_depth_for_subs(prog, &subs, budget_bytes))
}

/// The name LLVM gets for the subroutine `label`: `label` itself, unless it starts with `llvm.`, the prefix LLVM
/// keeps for its intrinsics; LLVM refuses a body to any function so named, so such a label gets a `$` in front. A
/// source `fn llvm` is a subroutine `llvm.<n>`, so without this the LLVM backend's module fails to verify.
///
/// `$` names are the compiler's, never written in source, so the new name is no `fn`'s label. A hand-written rxm
/// label can still be the same name, and LLVM then numbers the one declared later, as for any other clash. The
/// prefix has no NUL in it, so a label takes it exactly when its part before a NUL does, the part inkwell hands LLVM.
///
/// `llvm.rs` names each function by this and the LLVM IR writer prints the same name, so the two cannot part.
#[cfg(any(feature = "llvm", feature = "ll"))]
pub(crate) fn llvm_function_name(label: &str) -> Cow<'_, str> {
    if label.starts_with("llvm.") { Cow::Owned(format!("${label}")) } else { Cow::Borrowed(label) }
}

/// Why `build_clif`, a build from it, or `llvm_text` refused a program, as a sentence a page can show:
/// `Unsupported`'s own words, and for `TooDeep` the guard it passed, since its node means nothing to a reader of the
/// CLIF or the LLVM IR.
#[cfg(any(feature = "clif", feature = "ll"))]
#[must_use]
pub fn decline_reason(e: &LowerError) -> String {
    match e {
        LowerError::Unsupported { what, .. } => what.clone(),
        LowerError::TooDeep { .. } => "the program nests deeper than the rxm lowering guard allows".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(feature = "llvm", feature = "ll"))]
    #[test]
    fn a_label_with_llvms_prefix_gets_a_dollar_and_every_other_label_is_kept() {
        assert_eq!(llvm_function_name("llvm.0"), "$llvm.0");
        assert_eq!(llvm_function_name("llvm.uadd.sat.i64"), "$llvm.uadd.sat.i64");
        assert_eq!(llvm_function_name("llvm.\0cut"), "$llvm.\0cut", "the prefix before a NUL is the prefix");
        for kept in ["$main", "fact.0", "llvm", "llvmx.0", "_llvm.0", "LLVM.0", "$llvm.0", "\0llvm.0", "llvm\0.0", ""] {
            assert!(matches!(llvm_function_name(kept), Cow::Borrowed(name) if name == kept), "{kept:?}");
        }
    }

    #[cfg(any(feature = "clif", feature = "cranelift", feature = "llvm"))]
    #[test]
    fn safe_depth_for_stack_scales_with_budget_and_frame_size() {
        let small = redextape_core::tm::Program { code: vec![redextape_core::tm::Instr::Halt], labels: vec![] };
        let d_7mib = safe_depth_for_stack(&small, 7 << 20).unwrap();
        let d_1mib = safe_depth_for_stack(&small, 1 << 20).unwrap();
        assert!(d_7mib > d_1mib && d_1mib > 0);
        // A fat subroutine with 200 locals must produce a strictly smaller safe depth than `small`.
        let fat = redextape_core::tm::Program {
            code: vec![
                redextape_core::tm::Instr::Li(redextape_core::tm::Reg::Loc(199), 1),
                redextape_core::tm::Instr::Halt,
            ],
            labels: vec![],
        };
        let d_fat = safe_depth_for_stack(&fat, 7 << 20).unwrap();
        assert!(d_fat < d_7mib && d_fat > 0);
    }
}
