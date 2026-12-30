//! `redextape-native-rt`: the native backend's runtime — the heap, the step and depth counters, and the
//! `extern "C"` host functions that JIT-generated code calls for heap allocation, faults, and cap
//! checks. The heap is `redextape_core::heap::Heap`, the core the rxm interpreter
//! (`redextape_core::trace::RxmCursor`, which `run_rxm` loops over) holds too, so the 1-based pointers,
//! `0` = nil, the faults with their text and the cap check are the interpreter's own code. This is what
//! lets the native backend reuse `decode_rxm_reason` and agree with the rxm interpreter in the oracle.
//!
//! This crate is split out from `redextape-native` (which depends on Cranelift) so its `rt_*`
//! functions can be **linked** into a standalone AOT binary without dragging Cranelift along:
//! `crate-type = ["rlib", "staticlib"]` — the JIT registers these as in-process fn pointers via the
//! rlib, while an AOT object resolves its `rt_*` imports against `libredextape_native_rt.a`. With the
//! `link-names` feature, on by default, every `rt_*` function below is `#[unsafe(no_mangle)]` so its
//! linker symbol is the literal name (`rt_cons`, `rt_head`, …) rather than a mangled Rust symbol —
//! required for the staticlib case, and for no other: the JITs bind each function by address. The
//! entry, `rt_run`, has the name `ENTRY_SYMBOL` gives it instead. A function with a name of its own is
//! exported from every `cdylib` that links the crate, so `redextape-clif` and `redextape-llvm`, which
//! call the runtime from Rust in a wasm32 build, turn the feature off.

// Test code is exempt from `pedantic`, for the reason `clippy.toml` gives for the
// unwrap/expect/panic set: an assertion is a deliberate panic, and a probe that casts a `u64` step
// count to `f64` to print a ratio is not a defect. `cfg_attr` rather than the one module-level
// attribute this crate's own single inline `#[cfg(test)] mod tests` would otherwise need — under
// `--all-targets` each lib compiles twice, and `cfg(test)` holds only in the test-harness pass, so
// production warnings still surface from the other one.
#![cfg_attr(test, allow(clippy::pedantic))]

use redextape_core::heap::{self, Heap, HeapCapped, NoTags, Tags};
use redextape_core::language::Language;
use redextape_core::tm::{Caps, RxmOutcome};
use redextape_core::trace::{ArithFault, checked_div, checked_mod};
use redextape_core::ty::Ty;
use std::io::Write as _;

/// The native backend's runtime state: the heap, step/depth counters, and fault/cap flags.
/// JIT-generated code holds a `*mut Runtime` for the duration of a run and calls the `rt_*` host
/// functions below for every heap/box operation and every cap check, mirroring the rxm interpreter's
/// machine state (`trace::RxmCursor`) one-for-one (`heap`/`steps`/`caps` are the same fields, `heap`
/// with the tags `T` records, none by default; `depth` plays the role the cursor's `stack().len()`
/// plays for the stack cap, without needing the actual frame data — the JIT-generated code keeps
/// locals on the native stack instead of a `Vec<RxmFrame>`).
pub struct Runtime<T: Tags = NoTags> {
    heap: Heap<T>,
    pub steps: u64,
    pub depth: u64,
    pub caps: Caps,
    /// The recursion-depth limit `rt_enter` trips at. Distinct from `caps.stack` because native
    /// keeps each frame's locals on the *real* OS call stack (not a `Vec<RxmFrame>`), so the backend
    /// derives a FRAME-SIZE-AWARE cap: `min(caps.stack, safe_depth)`, where `safe_depth` is how many
    /// worst-case frames fit in the run thread's reserved stack (see `redextape_native::shared::native_depth_cap`).
    /// This guarantees the depth cap always trips *before* the native stack overflows, for any
    /// program — no process abort. `Runtime::new` defaults it to `caps.stack` (the depth-only bound)
    /// for callers whose frames are not on the host stack.
    pub depth_cap: u64,
    pub fault: Option<String>,
    pub hit_cap: bool,
    /// The text of every `fail` in the program, in pc order (`rxm::Program::fail_messages`). Compiled
    /// code passes `rt_fail` a `fail`'s ordinal in this list rather than its text, so whoever runs the
    /// code fills it from the program; `with_depth_cap` leaves it empty.
    pub messages: Vec<String>,
}

/// The call that tripped a cap, which `Runtime::raise_cap` undoes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tripped {
    /// `tick`, past `caps.steps`.
    Tick,
    /// `enter`, past `depth_cap`.
    Enter,
    /// `cons` or `new_box`, refused at `caps.heap`.
    Alloc,
}

impl<T: Tags + Default> Runtime<T> {
    /// A runtime whose depth cap is just `caps.stack`, for a caller whose frames are not on the host
    /// stack and so need no frame-size bound; a driver of compiled code uses `with_depth_cap` instead.
    #[must_use]
    pub fn new(caps: Caps) -> Self {
        Self::with_depth_cap(caps, caps.stack)
    }

    /// A runtime whose recursion-depth limit is `depth_cap` — the frame-size-aware
    /// `min(caps.stack, safe_depth)` the JIT backend computes so `rt_enter` trips before the native
    /// stack is exhausted.
    #[must_use]
    pub fn with_depth_cap(caps: Caps, depth_cap: u64) -> Self {
        Self {
            heap: Heap::default(),
            steps: 0,
            depth: 0,
            caps,
            depth_cap,
            fault: None,
            hit_cap: false,
            messages: Vec::new(),
        }
    }
}

/// The calls the `rt_*` functions make, one each, for a caller that runs a program without them.
/// `cons`, `new_box` and `box_set` take each word with its tag; `head`, `tail` and `box_get` return
/// the bare word, as the `rt_*` functions do, and its tag is read from `heap()`.
impl<T: Tags> Runtime<T> {
    /// Once a fault or a cap trip has been recorded, every further faultable op is a no-op
    /// (returning `0`): the JIT-generated code branches out on `fault`/`hit_cap` after the call
    /// that set it, but may still be mid-block (e.g. an already-scheduled sibling op) before that
    /// branch executes, so the host side must not let a stale call corrupt or grow the arenas.
    fn stopped(&self) -> bool {
        self.fault.is_some() || self.hit_cap
    }

    /// Record `fault` as the run's; `0` is the word a faulted access returns.
    #[inline]
    fn latch(&mut self, fault: impl std::fmt::Display) -> u64 {
        self.fault = Some(fault.to_string());
        0
    }

    #[inline]
    pub fn cons(&mut self, h: (u64, T::Word), t: (u64, T::Word)) -> u64 {
        if self.stopped() {
            return 0;
        }
        self.heap.cons(self.caps.heap, h, t).unwrap_or_else(|HeapCapped| {
            self.hit_cap = true;
            0
        })
    }

    #[inline]
    pub fn head(&mut self, p: u64) -> u64 {
        if self.stopped() {
            return 0;
        }
        match self.heap.head(p) {
            Ok((h, _)) => h,
            Err(f) => self.latch(f),
        }
    }

    #[inline]
    pub fn tail(&mut self, p: u64) -> u64 {
        if self.stopped() {
            return 0;
        }
        match self.heap.tail(p) {
            Ok((t, _)) => t,
            Err(f) => self.latch(f),
        }
    }

    #[inline]
    pub fn new_box(&mut self, v: (u64, T::Word)) -> u64 {
        if self.stopped() {
            return 0;
        }
        self.heap.new_box(self.caps.heap, v).unwrap_or_else(|HeapCapped| {
            self.hit_cap = true;
            0
        })
    }

    #[inline]
    pub fn box_get(&mut self, p: u64) -> u64 {
        if self.stopped() {
            return 0;
        }
        match self.heap.box_get(p) {
            Ok((v, _)) => v,
            Err(f) => self.latch(f),
        }
    }

    #[inline]
    pub fn box_set(&mut self, p: u64, v: (u64, T::Word)) {
        if self.stopped() {
            return;
        }
        if let Err(f) = self.heap.box_set(p, v) {
            self.latch(f);
        }
    }

    #[inline]
    pub fn tick(&mut self) -> u64 {
        // If a fault (or an earlier cap) has already latched, divert immediately *without* touching
        // `hit_cap`. Otherwise a back-edge reached after a callee faulted would keep ticking `steps`
        // and eventually set `hit_cap`, and the driver (which checks `hit_cap` before `fault`) would
        // misreport a `Fault` run as `HitCap`. Returning `1` sends the generated code to its exit
        // block so the latched `fault` classification survives.
        if self.stopped() {
            return 1;
        }
        self.steps += 1;
        if self.steps > self.caps.steps {
            self.hit_cap = true;
            return 1;
        }
        0
    }

    #[inline]
    pub fn enter(&mut self) -> u64 {
        // As in `tick`: once stopped, divert without setting `hit_cap`, so a `Call` reached after a
        // callee faulted cannot mask the latched `fault` as a stack-cap `HitCap`.
        if self.stopped() {
            return 1;
        }
        self.depth += 1;
        if self.depth > self.depth_cap {
            self.hit_cap = true;
            return 1;
        }
        0
    }

    /// `a / b`, through the rxm interpreter's `checked_div`, so a zero `b` latches the text it faults with.
    #[inline]
    pub fn div(&mut self, a: u64, b: u64) -> u64 {
        if self.stopped() {
            return 0;
        }
        checked_div(a, b).unwrap_or_else(|f| self.latch(f))
    }

    /// `a % b`, through `checked_mod`, faulting as `div` does.
    #[inline]
    pub fn modulo(&mut self, a: u64, b: u64) -> u64 {
        if self.stopped() {
            return 0;
        }
        checked_mod(a, b).unwrap_or_else(|f| self.latch(f))
    }

    /// The `fail` at ordinal `k` in pc order: latch `messages[k]` as the run's fault, unless the run
    /// has already stopped. An ordinal the list does not hold latches `fault site {k} has no message`,
    /// so a runtime whose caller forgot to fill `messages` still faults, and says why.
    #[inline]
    pub fn fail(&mut self, k: u64) -> u64 {
        if self.stopped() {
            return 0;
        }
        match usize::try_from(k).ok().and_then(|i| self.messages.get(i)) {
            Some(text) => {
                let text = text.clone();
                self.latch(text)
            }
            None => self.latch(format!("fault site {k} has no message")),
        }
    }

    /// Latch the arithmetic or conversion fault `code` names, or `unknown trap code {code}` when
    /// `code` is out of range, unless the run has already stopped.
    #[inline]
    pub fn trap(&mut self, code: u64) -> u64 {
        if self.stopped() {
            return 0;
        }
        match ArithFault::from_trap_code(code) {
            Some(f) => self.latch(f),
            None => self.latch(format!("unknown trap code {code}")),
        }
    }

    #[inline]
    pub fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    #[inline]
    #[must_use]
    pub fn faulted(&self) -> u64 {
        u64::from(self.stopped())
    }

    #[inline]
    #[must_use]
    pub fn heap(&self) -> &Heap<T> {
        &self.heap
    }

    /// Install `caps`, raised past a cap stop, so the caller can repeat the call that tripped it. While
    /// `hit_cap` is set, the count that call made is undone, so the repeat does not count it twice (a
    /// refused allocation made none), and the stop is cleared. `depth_cap` becomes `caps.stack`, as
    /// `new` sets it: a runtime from `with_depth_cap` loses its frame-size bound. A latched fault stays.
    pub fn raise_cap(&mut self, caps: Caps, tripped: Tripped) {
        if self.hit_cap {
            match tripped {
                Tripped::Tick => self.steps = self.steps.saturating_sub(1),
                Tripped::Enter => self.depth = self.depth.saturating_sub(1),
                Tripped::Alloc => {}
            }
            self.hit_cap = false;
        }
        self.caps = caps;
        self.depth_cap = caps.stack;
    }

    /// Finish a run: pair the register-`rr` result word with the heap needed to decode it,
    /// mirroring `RxmCursor::into_outcome`, which `run_rxm` answers `RxmRun::Ran` with.
    #[must_use]
    pub fn into_outcome(self, result: u64) -> RxmOutcome {
        RxmOutcome { result, heap: self.heap.into_cells() }
    }
}

/// `rd <- cons(rh, rt)`: a new cell's 1-based pointer. The heap's `cons` refuses a cell once
/// `caps.heap` cells exist, which sets `hit_cap` and returns `0`.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call (the
/// pointer the JIT-generated code was handed for this run).
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_cons(rt: *mut Runtime, h: u64, t: u64) -> u64 {
    unsafe { &mut *rt }.cons((h, ()), (t, ()))
}

/// `rd <- head(rl)`: the cell's head field. Nil latches `HeadOfEmpty` and a pointer past the last
/// cell `HeadOfInvalid`, each as its `HeapFault` text, and returns `0`.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_head(rt: *mut Runtime, p: u64) -> u64 {
    unsafe { &mut *rt }.head(p)
}

/// `rd <- tail(rl)`: the cell's tail field, faulting `TailOfEmpty` and `TailOfInvalid` as
/// `rt_head` does.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_tail(rt: *mut Runtime, p: u64) -> u64 {
    unsafe { &mut *rt }.tail(p)
}

/// `rd <- is_empty(rl)`: `1` for nil, else `0`. Never faults and never touches the heap, so it is not
/// gated by `stopped` (there is nothing for it to corrupt).
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_is_empty(_rt: *mut Runtime, p: u64) -> u64 {
    u64::from(heap::is_empty(p))
}

/// `rd <- box(rv)`: a new box's 1-based handle. The heap's `new_box` refuses a box once `caps.heap`
/// boxes exist, counted apart from the cells, which sets `hit_cap` and returns `0`.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_box(rt: *mut Runtime, v: u64) -> u64 {
    unsafe { &mut *rt }.new_box((v, ()))
}

/// `rd <- box_get(rb)`: the box's word. Handle `0` latches `BoxGetOfNull` and a handle past the last
/// box `BoxGetOfInvalid`, each as its `HeapFault` text, and returns `0`.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_box_get(rt: *mut Runtime, p: u64) -> u64 {
    unsafe { &mut *rt }.box_get(p)
}

/// `box_set(rb, rv)`: overwrites the box in place, faulting `BoxSetOfNull` and `BoxSetOfInvalid` as
/// `rt_box_get` does; a fault writes nothing.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_box_set(rt: *mut Runtime, p: u64, v: u64) {
    unsafe { &mut *rt }.box_set(p, (v, ()));
}

/// Advance the step counter by one, mirroring the rxm interpreter's per-instruction step-cap check
/// (`steps`/`caps.steps`). Returns `1` (a trip signal for the generated code to branch on)
/// once `steps` exceeds `caps.steps`, setting `hit_cap`; else `0`.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_tick(rt: *mut Runtime) -> u64 {
    unsafe { &mut *rt }.tick()
}

/// Enter a call frame, incrementing `depth`, mirroring the rxm interpreter's `Instr::Call` stack-cap check
/// (`self.stack.len()`/`caps.stack`) — the JIT-generated code keeps locals on the native call
/// stack rather than a `Vec<RxmFrame>`, so `depth` is the counter that stands in for `stack.len()`.
/// Returns `1` (a trip signal) once `depth` exceeds `depth_cap`, setting `hit_cap`; else `0`.
///
/// The cap is `depth_cap` (the frame-size-aware `min(caps.stack, safe_depth)` the backend supplied),
/// NOT `caps.stack` directly: a program with a fat native frame gets a proportionally shallower cap
/// so recursion trips `HitCap` *before* the real call stack overflows (a process abort). For a
/// small-frame program `depth_cap == caps.stack`, so ordinary deep recursion still runs to the full
/// reference bound.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_enter(rt: *mut Runtime) -> u64 {
    unsafe { &mut *rt }.enter()
}

/// Leave a call frame, decrementing `depth`, mirroring the rxm interpreter's `Instr::Ret` popping a frame
/// off the cursor's call stack. Uses `saturating_sub` so a spurious `rt_leave` (e.g. one emitted on a path the
/// matching `rt_enter` never reached) can never wrap `depth` around — defense in depth, not a case
/// the generated code is expected to hit.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_leave(rt: *mut Runtime) {
    unsafe { &mut *rt }.leave();
}

/// Returns `1` if the run has stopped — a fault was latched (`fault.is_some()`) or a cap was hit
/// (`hit_cap`) — else `0`. The JIT-generated code calls this once after each faultable op
/// (`Head`/`Tail`/`BoxGet`/`BoxSet`) and each allocating op (`Cons`/`Box`, which trip `hit_cap` on
/// the heap cap) and `brif`s to its shared fault/cap-exit block on a nonzero result, so a single
/// host call replaces reading both flags back through the pointer.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_faulted(rt: *mut Runtime) -> u64 {
    unsafe { &*rt }.faulted()
}

/// `rd <- ra / rb`, truncating. A zero `rb` latches "division by zero" and returns `0`.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_div(rt: *mut Runtime, a: u64, b: u64) -> u64 {
    unsafe { &mut *rt }.div(a, b)
}

/// `rd <- ra % rb`. A zero `rb` latches "remainder by zero" and returns `0`.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_mod(rt: *mut Runtime, a: u64, b: u64) -> u64 {
    unsafe { &mut *rt }.modulo(a, b)
}

/// `fail` at ordinal `k`: latches `messages[k]`, the program's `k`th `fail` text in pc order, and
/// returns `0`.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_fail(rt: *mut Runtime, k: u64) -> u64 {
    unsafe { &mut *rt }.fail(k)
}

/// Latch an `ArithFault` identified by `code` (see `ArithFault::trap_code`) and return `0`.
///
/// # Safety
/// `rt` must be a valid, non-null, non-aliased `*mut Runtime` for the duration of the call.
#[cfg_attr(feature = "link-names", unsafe(no_mangle))]
pub unsafe extern "C" fn rt_trap(rt: *mut Runtime, code: u64) -> u64 {
    unsafe { &mut *rt }.trap(code)
}

/// The byte that names `language` in a CONFIG blob. `redextape_native::aot` writes it and `config` reads it
/// back by looking for the language it belongs to, so the two crates share this one table. The match has no
/// wildcard, so a language added to core does not compile here until it has a tag, and
/// `config_reads_each_language_back` holds the tags distinct.
#[must_use]
pub fn language_tag(language: Language) -> u8 {
    match language {
        Language::Redextape => 0,
        Language::C => 1,
        Language::Ml => 2,
    }
}

/// Deserialize the CONFIG data blob `redextape_native::aot::emit_object` writes into an AOT
/// object's `redextape_config` data section. The byte layout is a forward contract with
/// `aot::serialize_config`/`serialize_ty` and must be read back byte-for-byte:
///
/// ```text
/// [0..8)   caps.steps  u64 LE
/// [8..16)  caps.stack  u64 LE
/// [16..24) caps.heap   u64 LE
/// [24..32) depth_cap   u64 LE
/// [32]     the program's language, as `language_tag` numbers it
/// [33..)   Ty, tag-encoded: 0=Nat 1=Bool 2=Unit 3=List<elem follows recursively>
///          4=Fun<parameter count u64 LE, each parameter, then the result> 5=Char 6=String
///          7=Tuple<part count u64 LE, at least 2, then each part>
///          8=Named<name, argument count u64 LE, each argument>
///          9=a declaration's parameter<index u64 LE>, only in that declaration's fields, below its count
///          10=WithDefs<declaration count u64 LE; per declaration its name, kind byte 0 sum or 1 record,
///             parameter count u64 LE and each name, then a sum's variant count u64 LE and per variant its
///             name, field count u64 LE and each field type, or a record's field count u64 LE and per field
///             its name and type; then the root type>, only as the whole type
///          11=Int
///          a string is its byte count u64 LE, then its UTF-8
/// then     message count u64 LE, then per message its byte length u64 LE and its UTF-8
/// ```
pub(crate) mod config {
    use redextape_core::language::Language;
    use redextape_core::tm::Caps;
    use redextape_core::ty::{Ty, TyDef, TyDefKind, TyDefs};

    fn read_u64(b: &[u8], at: usize) -> Option<u64> {
        b.get(at..at + 8)?.try_into().ok().map(u64::from_le_bytes)
    }

    /// How deep `read_ty` nests before it calls a blob malformed: far past any type a writer here builds, and it bounds
    /// the reader's own stack on a blob that nests without end.
    const MAX_READ_DEPTH: usize = 1024;

    /// Where a type being read stands, which decides which tags may appear: `serialize_ty`'s `Place`.
    #[derive(Clone, Copy)]
    enum Place {
        /// The whole result: the one place tag 10, a declaration table, may stand.
        Root,
        /// Inside the result, outside every declaration: no tag 9.
        Plain,
        /// In a field of a declaration with this many parameters: tag 9 below that count.
        Def(usize),
    }

    fn read_str(b: &[u8], at: &mut usize) -> Option<String> {
        let len = usize::try_from(read_u64(b, *at)?).ok()?;
        *at += 8;
        let text = std::str::from_utf8(b.get(*at..at.checked_add(len)?)?).ok()?;
        *at += len;
        Some(text.to_string())
    }

    fn read_count(b: &[u8], at: &mut usize) -> Option<u64> {
        let count = read_u64(b, *at)?;
        *at += 8;
        Some(count)
    }

    fn read_ty(b: &[u8], at: &mut usize) -> Option<Ty> {
        let ty = read_at(b, at, Place::Root, 0)?;
        // A declaration table is checked as a header's is: every name it uses defined, at its arity, every
        // definition reached, and each one a line `parse_def` reads back.
        (!matches!(ty, Ty::WithDefs(..)) || redextape_core::ty::is_decodable_ground(&ty)).then_some(ty)
    }

    fn read_at(b: &[u8], at: &mut usize, place: Place, depth: usize) -> Option<Ty> {
        if depth > MAX_READ_DEPTH {
            return None;
        }
        let inner = match place {
            Place::Root => Place::Plain,
            other => other,
        };
        let next = |b: &[u8], at: &mut usize| read_at(b, at, inner, depth + 1);
        let tag = *b.get(*at)?;
        *at += 1;
        Some(match tag {
            0 => Ty::Nat,
            1 => Ty::Bool,
            2 => Ty::Unit,
            3 => Ty::List(Box::new(next(b, at)?)),
            4 => {
                let count = read_count(b, at)?;
                // Collected one at a time, never reserved by `count`: a count past the blob's end fails at the
                // first parameter the blob does not hold, having allocated no more than the blob holds.
                let params = (0..count).map(|_| next(b, at)).collect::<Option<Vec<Ty>>>()?;
                Ty::Fun(params, Box::new(next(b, at)?))
            }
            5 => Ty::Char,
            6 => Ty::String,
            7 => {
                let count = read_count(b, at)?;
                // A tuple has two or more parts, so fewer is malformed rather than a `Ty` nothing
                // else could have built. Collected one at a time, as `Fun`'s parameters are.
                if count < 2 {
                    return None;
                }
                Ty::Tuple((0..count).map(|_| next(b, at)).collect::<Option<Vec<Ty>>>()?)
            }
            8 => {
                let name = read_str(b, at)?;
                let count = read_count(b, at)?;
                Ty::Named(name, (0..count).map(|_| next(b, at)).collect::<Option<Vec<Ty>>>()?)
            }
            9 => {
                let index = read_count(b, at)?;
                let Place::Def(params) = place else { return None };
                if usize::try_from(index).ok()? >= params {
                    return None;
                }
                Ty::Var(u32::try_from(index).ok()?)
            }
            10 => {
                let Place::Root = place else { return None };
                let count = read_count(b, at)?;
                let mut defs = TyDefs::new();
                for _ in 0..count {
                    let name = read_str(b, at)?;
                    let kind = *b.get(*at)?;
                    *at += 1;
                    let params = (0..read_count(b, at)?).map(|_| read_str(b, at)).collect::<Option<Vec<String>>>()?;
                    let here = Place::Def(params.len());
                    let field = |b: &[u8], at: &mut usize| read_at(b, at, here, depth + 1);
                    let kind = match kind {
                        0 => TyDefKind::Sum(
                            (0..read_count(b, at)?)
                                .map(|_| {
                                    let variant = read_str(b, at)?;
                                    let fields =
                                        (0..read_count(b, at)?).map(|_| field(b, at)).collect::<Option<Vec<Ty>>>()?;
                                    Some((variant, fields))
                                })
                                .collect::<Option<Vec<_>>>()?,
                        ),
                        1 => TyDefKind::Record(
                            (0..read_count(b, at)?)
                                .map(|_| Some((read_str(b, at)?, field(b, at)?)))
                                .collect::<Option<Vec<_>>>()?,
                        ),
                        _ => return None,
                    };
                    // A name declared twice is malformed: the writer walks a map.
                    if defs.insert(name, TyDef { params, kind }).is_some() {
                        return None;
                    }
                }
                let root = read_at(b, at, Place::Plain, depth + 1)?;
                Ty::WithDefs(Box::new(defs), Box::new(root))
            }
            11 => Ty::Int,
            _ => return None,
        })
    }

    /// The fault messages after the type: a count, then each as a length and its UTF-8. Collected one
    /// at a time, never reserved by the count, as `read_ty` collects a function's parameters.
    fn read_messages(b: &[u8], at: &mut usize) -> Option<Vec<String>> {
        let count = read_u64(b, *at)?;
        *at += 8;
        (0..count)
            .map(|_| {
                let len = usize::try_from(read_u64(b, *at)?).ok()?;
                *at += 8;
                let text = std::str::from_utf8(b.get(*at..at.checked_add(len)?)?).ok()?;
                *at += len;
                Some(text.to_string())
            })
            .collect()
    }

    /// Parse a CONFIG blob into `(caps, depth_cap, language, ty, messages)`. Returns `None` on malformed
    /// input — the blob is too short for the four `u64`s, the language's tag, a `Ty` and the message list,
    /// the language or the `Ty` carries an unrecognized tag, a message is not UTF-8, or bytes follow the
    /// last message — so the caller (`rt_run`) can turn a `None` into exit code `4` rather than panicking.
    pub fn deserialize(b: &[u8]) -> Option<(Caps, u64, Language, Ty, Vec<String>)> {
        let steps = read_u64(b, 0)?;
        let stack = read_u64(b, 8)?;
        let heap = read_u64(b, 16)?;
        let depth = read_u64(b, 24)?;
        let tag = *b.get(32)?;
        let language = Language::ALL.into_iter().find(|&l| super::language_tag(l) == tag)?;
        let mut at = 33;
        let ty = read_ty(b, &mut at)?;
        let messages = read_messages(b, &mut at)?;
        if at != b.len() {
            return None;
        }
        // caps.mem has no native analog (see the JIT driver note); default it.
        Some((Caps { steps, stack, heap, mem: u64::MAX }, depth, language, ty, messages))
    }
}

/// A decoded `Value` in hand, printed through the CAPPED printer rather than an uncapped
/// walk — the same cap `redextape-cli/src/run.rs`'s five capped print sites and
/// `redextape-wire`'s `decoded_value` apply, here on this crate's own decode (`decode_rxm_ty_opaque`,
/// bounded by `MAX_DECODE_NODES` on DISTINCT nodes) whose answer can still be logically enormous once
/// the memo shares Rc nodes across the output. `decode_rxm_ty_opaque` succeeding is no guarantee
/// an uncapped walk would ever return.
///
/// Separate from `print_outcome` so a test can drive the too-large-to-print refusal directly from a
/// small fixture `Value`. `ty` and `language` are the CONFIG blob's: a tuple prints `(a, b)`, rxC's list `{1, 2}`.
fn print_value_or_refuse(
    v: &redextape_core::value::Value,
    ty: &Ty,
    language: Language,
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> i32 {
    if let Some(mut text) = language.value_text(v, ty, redextape_core::value::MAX_PRINT_NODES) {
        // The value is the sole thing on `out` (stdout) — exit 0, once it is there. In one piece, since
        // `AnswerOut` has no buffer to join a value and its newline in.
        text.push('\n');
        match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
            Ok(()) => 0,
            Err(e) => {
                let _ = writeln!(err, "{e}");
                4
            }
        }
    } else {
        // Too-large-to-print is a diagnostic → `err` (stderr), NOT `out`, for the same reason a decode
        // failure is: a caller grepping stdout for the result must never mistake a refusal for one.
        let _ = writeln!(err, "the result is too large to print");
        4
    }
}

/// Classify + render a finished run. `outcome` is `Some` iff the run produced a value (not a
/// fault/cap). Returns the process exit code: 0 value, 2 fault, 3 cap, 4 internal/decode failure
/// (which also covers a value that is too large to print or cannot be written — see `print_value_or_refuse`).
///
/// Two writers keep the "value → stdout; everything else → stderr" contract: the decoded value is
/// the ONLY thing written to `out` (a caller can grep `out` for the result unambiguously), while a
/// cap trip or a decode failure is a diagnostic and goes to `err`. Pure and `Write`-generic so it
/// is unit-testable without spawning a thread or capturing real stdout/stderr; `rt_run` wires in
/// the real `Runtime`, `AnswerOut` and `std::io::stderr()`. The fault path (which carries a `String`
/// message) is handled directly in `rt_run` instead of here, since `outcome`/`hit_cap` alone can't
/// distinguish "faulted" from "internal decode failure" — both would otherwise collapse to
/// `outcome: None`.
pub(crate) fn print_outcome(
    outcome: Option<RxmOutcome>,
    hit_cap: bool,
    ty: &Ty,
    language: Language,
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> i32 {
    if hit_cap {
        let _ = writeln!(err, "hit cap");
        return 3;
    }
    // `outcome: None` is unreachable via `rt_run` (it handles the `fault`/thread-failure cases
    // before ever calling `print_outcome`, and only ever passes `Some(outcome)` here) — kept as a
    // defensive exit-4 so `print_outcome` is total for any caller.
    let Some(o) = outcome else { return 4 };
    // The decoder that answers for a function too, bare or in a list, so that one prints as its language's word for it,
    // `<fn>` or `<fun>`.
    if let Some(v) = redextape_core::tm::decode_rxm_ty_opaque(&o, ty) {
        print_value_or_refuse(&v, ty, language, out, err)
    } else {
        // Decode failure is a diagnostic → `err` (stderr), NOT `out`, so it can't be mistaken
        // for a value by a caller grepping stdout — exit 4. "May", because the decoder answers `None`
        // for a result that does not fit its type too, which is a compiler defect.
        let _ = writeln!(err, "the result could not be decoded: it or its type may be too large or too deep");
        4
    }
}

/// Standard output, for the answer. `Stdout` counts a write to a closed descriptor as done, so on Unix each write goes
/// through a duplicate of the descriptor, which fails when it is closed.
struct AnswerOut;

impl std::io::Write for AnswerOut {
    #[cfg(unix)]
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        use std::os::fd::AsFd as _;
        std::fs::File::from(std::io::stdout().as_fd().try_clone_to_owned()?).write(bytes)
    }

    #[cfg(not(unix))]
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        std::io::stdout().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        std::io::stdout().flush()
    }
}

/// Reserved native-stack size for a run thread — the SINGLE SOURCE OF TRUTH shared by the JIT
/// drivers (`redextape_native::jit` and `redextape_native::llvm`, which spawn their compile+run
/// threads with this stack size) and this crate's own `rt_run` (which spawns the AOT run thread
/// with it). `redextape-native`'s emit-time `shared::native_depth_cap` computation bakes a
/// frame-size-aware recursion-depth cap into the AOT CONFIG blob sized against exactly this
/// constant (re-exported from this crate rather than duplicated, since `redextape-native` already
/// depends on `redextape-native-rt`), so the two can never drift out of sync: recursion always
/// trips `HitCap` before the OS stack overflows, whether the code is running under the JIT or as a
/// linked AOT binary.
pub const RUN_STACK_SIZE: usize = 512 << 20;

/// `rt_run`'s linker symbol under `link-names`: `rt_run_` and a hash of this crate's source and core's, from
/// `build.rs`. An emitted object calls the entry of the runtime its emitter was built with, so linking it with a
/// staticlib built from other source fails on this symbol, whatever else the two disagree about.
pub const ENTRY_SYMBOL: &str = concat!("rt_run_", env!("REDEXTAPE_NATIVE_RT_HASH"));

/// The AOT binary's entry point (called by the emitted `main`). Deserializes CONFIG, runs `main_fn`
/// on a big reserved stack with the emit-time frame-size-aware `depth_cap`, then decodes + prints the
/// result and returns the process exit code. Total: deep recursion → cap (exit 3), fault → exit 2,
/// a malformed CONFIG or a run-thread failure → exit 4 — `rt_run` never panics.
///
/// # Safety
/// `main_fn` must be the finalized `$main` (`extern "C" fn(*mut Runtime) -> u64`); `config_ptr`/
/// `config_len` must describe a CONFIG blob produced by `emit_object`.
#[cfg_attr(feature = "link-names", unsafe(export_name = concat!("rt_run_", env!("REDEXTAPE_NATIVE_RT_HASH"))))]
pub unsafe extern "C" fn rt_run(
    main_fn: extern "C" fn(*mut Runtime) -> u64,
    config_ptr: *const u8,
    config_len: u64,
) -> i32 {
    // No producer IN THIS TREE supplies `config_len` from anywhere but `aot::emit_object`'s own
    // `config.len() as i64` (see that function), baked into the emitted object as a compile-time
    // constant and widened back to u64 for this `extern "C"` signature — that blob is 32 bytes of
    // `Caps`/`depth_cap`, the language's tag, the result type's tags and the `fail` texts, so it can
    // never approach `usize::MAX` from that path. This function is exported from the `staticlib` built
    // for foreign linking, though, so nothing stops an external caller from passing something else: a
    // `config_len` this cast does not represent losslessly still only reaches `config::deserialize` on
    // a short slice, which exits 4 rather than reading out of bounds.
    #[allow(clippy::cast_possible_truncation)]
    let bytes = unsafe { std::slice::from_raw_parts(config_ptr, config_len as usize) };
    let Some((caps, depth_cap, language, ty, messages)) = config::deserialize(bytes) else {
        // Not `eprintln!`, here or below: it panics when standard error cannot be written, and a panic aborts here.
        let _ = writeln!(std::io::stderr(), "this executable is damaged: what it says of its program cannot be read");
        return 4;
    };
    // Run on a big reserved stack so the emit-time depth_cap trips before the OS stack overflows.
    let run = std::thread::Builder::new().stack_size(RUN_STACK_SIZE).spawn(move || {
        let mut rt = Runtime::with_depth_cap(caps, depth_cap);
        rt.messages = messages;
        let word = main_fn(&raw mut rt);
        (rt.hit_cap, rt.fault.take(), rt.into_outcome(word))
    });
    let Ok((hit_cap, fault, outcome)) = run.and_then(|h| h.join().map_err(|_| std::io::Error::other("panic"))) else {
        let _ = writeln!(std::io::stderr(), "the thread that runs the program could not start or did not finish");
        return 4;
    };
    if hit_cap {
        return print_outcome(None, true, &ty, language, &mut AnswerOut, &mut std::io::stderr());
    }
    if let Some(msg) = fault {
        let _ = writeln!(std::io::stderr(), "fault: {msg}");
        return 2;
    }
    print_outcome(Some(outcome), false, &ty, language, &mut AnswerOut, &mut std::io::stderr())
}

/// The build script, for the tests in it. Cargo runs a build script and never tests one.
#[cfg(test)]
#[path = "../build.rs"]
#[allow(dead_code)] // `main`, which only cargo runs
mod build_script;

#[cfg(test)]
mod tests {
    use super::*;
    use redextape_core::heap::VecTags;
    use redextape_core::tm::DEFAULT_CAPS;
    use redextape_core::trace::WordTag;

    fn rt() -> Runtime {
        Runtime::new(DEFAULT_CAPS)
    }

    #[test]
    fn cons_then_head_and_tail() {
        let mut r = rt();
        let p = unsafe { rt_cons(&mut r, 7, 0) }; // cons(7, nil)
        assert_eq!(p, 1);
        assert_eq!(unsafe { rt_head(&mut r, p) }, 7);
        assert_eq!(unsafe { rt_tail(&mut r, p) }, 0);
        assert_eq!(unsafe { rt_is_empty(&mut r, p) }, 0);
        assert_eq!(unsafe { rt_is_empty(&mut r, 0) }, 1);
        assert!(r.fault.is_none() && !r.hit_cap);
    }

    #[test]
    fn box_roundtrip_and_in_place_set() {
        let mut r = rt();
        let b = unsafe { rt_box(&mut r, 5) };
        assert_eq!(unsafe { rt_box_get(&mut r, b) }, 5);
        unsafe { rt_box_set(&mut r, b, 9) };
        assert_eq!(unsafe { rt_box_get(&mut r, b) }, 9);
    }

    #[test]
    fn head_of_nil_and_dangling_fault() {
        let cases: [(unsafe extern "C" fn(*mut Runtime, u64) -> u64, u64, &str); 4] = [
            (rt_head, 0, "head of empty list"),
            (rt_head, 99, "head of invalid list pointer"),
            (rt_tail, 0, "tail of empty list"),
            (rt_tail, 99, "tail of invalid list pointer"),
        ];
        for (op, p, words) in cases {
            let mut r = rt();
            assert_eq!(unsafe { op(&mut r, p) }, 0);
            assert_eq!(r.fault.as_deref(), Some(words));
        }
    }

    #[test]
    fn div_and_mod_truncate_and_leave_no_fault() {
        let mut r = rt();
        assert_eq!(unsafe { rt_div(&mut r, 7, 2) }, 3);
        assert_eq!(unsafe { rt_mod(&mut r, 7, 2) }, 1);
        assert_eq!(r.fault, None);
    }

    #[test]
    fn a_zero_divisor_faults_with_its_text_and_the_word_0() {
        let cases: [(unsafe extern "C" fn(*mut Runtime, u64, u64) -> u64, &str); 2] =
            [(rt_div, "division by zero"), (rt_mod, "remainder by zero")];
        for (op, words) in cases {
            let mut r = rt();
            assert_eq!(unsafe { op(&mut r, 7, 0) }, 0);
            assert_eq!(r.fault.as_deref(), Some(words));
            assert_eq!(unsafe { rt_faulted(&mut r) }, 1);
        }
    }

    #[test]
    fn box_get_and_set_fault_on_null_and_dangling_handles() {
        // null handle (0)
        let mut r = rt();
        let _ = unsafe { rt_box_get(&mut r, 0) };
        assert_eq!(r.fault.as_deref(), Some("box_get of null handle"));
        let mut r = rt();
        unsafe { rt_box_set(&mut r, 0, 1) };
        assert_eq!(r.fault.as_deref(), Some("box_set of null handle"));
        // dangling handle (5 into an empty box store)
        let mut r = rt();
        let _ = unsafe { rt_box_get(&mut r, 5) };
        assert_eq!(r.fault.as_deref(), Some("box_get of invalid handle"));
        let mut r = rt();
        unsafe { rt_box_set(&mut r, 5, 1) };
        assert_eq!(r.fault.as_deref(), Some("box_set of invalid handle"));
    }

    #[test]
    fn cons_and_box_trip_the_heap_cap() {
        // A `heap` cap of 1 lets the first alloc through and trips the second (matching `run_rxm`).
        let mut r = Runtime::new(Caps { heap: 1, ..DEFAULT_CAPS });
        assert_eq!(unsafe { rt_cons(&mut r, 7, 0) }, 1); // fills the sole slot
        assert_eq!(unsafe { rt_cons(&mut r, 8, 0) }, 0); // trips
        assert!(r.hit_cap);

        let mut r = Runtime::new(Caps { heap: 1, ..DEFAULT_CAPS });
        assert_eq!(unsafe { rt_box(&mut r, 7) }, 1);
        assert_eq!(unsafe { rt_box(&mut r, 8) }, 0);
        assert!(r.hit_cap);
    }

    #[test]
    fn rt_faulted_reflects_fault_and_cap_flags() {
        let mut r = rt();
        assert_eq!(unsafe { rt_faulted(&mut r) }, 0);
        let _ = unsafe { rt_head(&mut r, 0) }; // latches a fault
        assert_eq!(unsafe { rt_faulted(&mut r) }, 1);
        let mut r = Runtime::new(Caps { heap: 0, ..DEFAULT_CAPS });
        let _ = unsafe { rt_cons(&mut r, 1, 0) }; // trips the heap cap
        assert_eq!(unsafe { rt_faulted(&mut r) }, 1);
    }

    #[test]
    fn tick_and_enter_divert_without_latching_hit_cap_when_already_stopped() {
        // After a fault latches, a subsequent back-edge (`rt_tick`) or `Call` (`rt_enter`) must
        // return the `1` divert signal WITHOUT setting `hit_cap`, so the driver still classifies
        // the run as `Fault`, not `HitCap`.
        let mut r = rt();
        let _ = unsafe { rt_head(&mut r, 0) }; // latch a fault
        assert!(r.fault.is_some());
        let steps_before = r.steps;
        assert_eq!(unsafe { rt_tick(&mut r) }, 1);
        assert_eq!(unsafe { rt_enter(&mut r) }, 1);
        assert!(!r.hit_cap, "a latched fault must not be reclassified as a cap trip");
        assert_eq!(r.steps, steps_before, "rt_tick must not advance steps once stopped");
        assert_eq!(r.depth, 0, "rt_enter must not grow depth once stopped");
    }

    /// Each call here would succeed or fault anew on a running runtime, so any one of them that is not
    /// gated by `stopped` changes a word returned, an arena or the latched text.
    #[test]
    fn a_latched_fault_stops_every_heap_call() {
        let mut r = rt();
        let (cell, b) = unsafe { (rt_cons(&mut r, 7, 0), rt_box(&mut r, 5)) };
        let _ = unsafe { rt_head(&mut r, 0) };
        let words = unsafe { [rt_cons(&mut r, 8, 0), rt_head(&mut r, cell), rt_tail(&mut r, 99), rt_box(&mut r, 6)] };
        let got = unsafe { rt_box_get(&mut r, b) };
        unsafe { rt_box_set(&mut r, b, 9) };
        assert_eq!((words, got), ([0; 4], 0));
        assert_eq!(r.fault.as_deref(), Some("head of empty list"));
        assert_eq!((r.heap.cells(), r.heap.boxes()), (&[(7, 0)][..], &[5][..]));
    }

    #[test]
    fn tick_and_enter_hit_their_caps() {
        let mut r = Runtime::new(Caps { steps: 3, stack: 2, ..DEFAULT_CAPS });
        for _ in 0..3 {
            assert_eq!(unsafe { rt_tick(&mut r) }, 0);
        }
        assert_eq!(unsafe { rt_tick(&mut r) }, 1); // 4th tick trips steps=3
        assert!(r.hit_cap);
        let mut r2 = Runtime::new(Caps { steps: 999, stack: 2, ..DEFAULT_CAPS });
        assert_eq!(unsafe { rt_enter(&mut r2) }, 0);
        assert_eq!(unsafe { rt_enter(&mut r2) }, 0);
        assert_eq!(unsafe { rt_enter(&mut r2) }, 1); // 3rd enter trips stack=2
    }

    #[test]
    fn a_raised_step_cap_repeats_the_tick_that_tripped() {
        let mut r = Runtime::<NoTags>::new(Caps { steps: 3, ..DEFAULT_CAPS });
        for _ in 0..3 {
            assert_eq!(r.tick(), 0);
        }
        assert_eq!(r.tick(), 1);
        r.raise_cap(Caps { steps: 4, ..DEFAULT_CAPS }, Tripped::Tick);
        assert_eq!((r.steps, r.hit_cap), (3, false));
        assert_eq!(r.tick(), 0);
        assert_eq!(r.steps, 4);
        assert_eq!(r.tick(), 1);
    }

    #[test]
    fn a_raised_stack_cap_repeats_the_enter_that_tripped() {
        let mut r = Runtime::<NoTags>::new(Caps { stack: 2, ..DEFAULT_CAPS });
        assert_eq!([r.enter(), r.enter(), r.enter()], [0, 0, 1]);
        assert_eq!(r.depth, 3);
        r.raise_cap(Caps { stack: 3, ..DEFAULT_CAPS }, Tripped::Enter);
        assert_eq!((r.depth, r.depth_cap), (2, 3));
        assert_eq!(r.enter(), 0);
        assert_eq!(r.enter(), 1);
    }

    #[test]
    fn a_raised_heap_cap_repeats_the_refused_allocation() {
        let mut r = Runtime::<NoTags>::new(Caps { heap: 1, ..DEFAULT_CAPS });
        assert_eq!(r.cons((7, ()), (0, ())), 1);
        assert_eq!(r.cons((8, ()), (0, ())), 0);
        assert!(r.hit_cap);
        r.raise_cap(Caps { heap: 2, ..DEFAULT_CAPS }, Tripped::Alloc);
        assert_eq!(r.heap().cells().len(), 1);
        assert_eq!(r.cons((8, ()), (0, ())), 2);
    }

    #[test]
    fn raising_a_cap_that_did_not_trip_undoes_nothing() {
        let mut r = Runtime::<NoTags>::new(DEFAULT_CAPS);
        assert_eq!([r.tick(), r.tick()], [0, 0]);
        r.raise_cap(DEFAULT_CAPS, Tripped::Tick);
        assert_eq!(r.steps, 2);

        let mut r = Runtime::<NoTags>::new(DEFAULT_CAPS);
        assert_eq!(r.head(0), 0);
        r.raise_cap(DEFAULT_CAPS, Tripped::Tick);
        assert_eq!(r.fault.as_deref(), Some("head of empty list"));
    }

    #[test]
    fn a_tagged_heap_keeps_each_words_tag() {
        let mut r = Runtime::<VecTags<WordTag>>::new(DEFAULT_CAPS);
        assert_eq!(r.cons((7, WordTag::Value), (0, WordTag::List)), 1);
        assert_eq!(r.heap().tags().cells, [(WordTag::Value, WordTag::List)]);
        assert_eq!(r.new_box((1, WordTag::List)), 1);
        assert_eq!(r.heap().tags().boxes, [WordTag::List]);
        r.box_set(1, (5, WordTag::Value));
        assert_eq!(r.heap().tags().boxes, [WordTag::Value]);
        assert_eq!(r.head(1), 7);
        assert_eq!(r.heap().head(1), Ok((7, WordTag::Value)));
    }

    /// `b`, a blob that ends after its type, with the empty message list a whole blob ends with. A blob
    /// a test expects refused for its type is passed without it: `deserialize` reads the type first,
    /// so it refuses such a blob for the type and never reaches the list.
    fn with_no_messages(b: &[u8]) -> Vec<u8> {
        let mut b = b.to_vec();
        b.extend_from_slice(&0u64.to_le_bytes());
        b
    }

    /// Where a blob's type starts. A blob of this many zeros is zero caps, a zero depth cap and tag `0`, redextape.
    const TYPE_AT: usize = 33;

    /// The entry's symbol is `rt_run_` and 16 lowercase hex digits, the form `scripts/check-native-rt-symbols.sh`
    /// reads in the staticlib.
    #[test]
    fn the_entry_symbol_ends_in_the_sources_hash() {
        let hash = super::ENTRY_SYMBOL.strip_prefix("rt_run_").unwrap();
        assert_eq!(hash.len(), 16, "{hash}");
        assert!(hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{hash}");
    }

    /// Each language is its own tag, read back from the byte before the type, and a tag no language has is malformed in
    /// a blob that is otherwise whole.
    #[test]
    fn config_reads_each_language_back() {
        let blob = |tag: u8| {
            let mut b = vec![0u8; TYPE_AT];
            b[TYPE_AT - 1] = tag;
            b.push(0); // Nat
            with_no_messages(&b)
        };
        for (tag, language) in [(0, Language::Redextape), (1, Language::C), (2, Language::Ml)] {
            assert_eq!(super::language_tag(language), tag, "{language:?}");
            let read = super::config::deserialize(&blob(tag)).map(|(_, _, language, _, _)| language);
            assert_eq!(read, Some(language), "tag {tag}");
        }
        for language in Language::ALL {
            let read = super::config::deserialize(&blob(super::language_tag(language)));
            assert_eq!(read.map(|(_, _, language, _, _)| language), Some(language), "a tag two languages share");
        }
        assert!(super::config::deserialize(&blob(3)).is_none(), "a tag no language has");
    }

    #[test]
    fn config_roundtrips() {
        // Bytes must match aot::serialize_config exactly. Build them the same way here.
        let caps = Caps { steps: 10, stack: 20, heap: 30, mem: 40 };
        let mut bytes = Vec::new();
        for w in [caps.steps, caps.stack, caps.heap, 7u64] {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
        bytes.push(2); // rxML
        bytes.push(3);
        bytes.push(0); // List<Nat>
        bytes.extend_from_slice(&0u64.to_le_bytes()); // no messages
        let (c, depth, language, ty, messages) = super::config::deserialize(&bytes).unwrap();
        assert_eq!((c.steps, c.stack, c.heap), (10, 20, 30));
        assert_eq!(depth, 7);
        assert_eq!(language, Language::Ml);
        assert_eq!(ty, redextape_core::ty::Ty::List(Box::new(redextape_core::ty::Ty::Nat)));
        assert!(messages.is_empty());
    }

    /// The bytes `redextape-native`'s `a_function_type_is_written_whole` pins, read back as the type they were
    /// written from; and a count past the blob's end, or a function with no result, is malformed.
    #[test]
    fn config_reads_a_function_type_back_whole() {
        use redextape_core::ty::Ty;
        let mut bytes = vec![0u8; TYPE_AT];
        bytes.extend_from_slice(&[3, 4]);
        bytes.extend_from_slice(&2u64.to_le_bytes());
        bytes.extend_from_slice(&[0, 1, 3, 2]);
        let (_, _, _, ty, _) = super::config::deserialize(&with_no_messages(&bytes)).unwrap();
        let want = Ty::List(Box::new(Ty::Fun(vec![Ty::Nat, Ty::Bool], Box::new(Ty::List(Box::new(Ty::Unit))))));
        assert_eq!(ty, want);
        let mut past = vec![0u8; TYPE_AT];
        past.push(4);
        past.extend_from_slice(&u64::MAX.to_le_bytes());
        past.push(0);
        assert!(super::config::deserialize(&past).is_none(), "a count past the blob's end");
        bytes.pop();
        assert!(super::config::deserialize(&bytes).is_none(), "a function with no result");
    }

    /// The bytes `redextape-native`'s `char_and_string_are_tags_5_and_6` pins, read back as the type they
    /// were written from: tag 5 a Char, tag 6 a String.
    #[test]
    fn config_reads_char_and_string_back() {
        use redextape_core::ty::Ty;
        let mut bytes = vec![0u8; TYPE_AT];
        bytes.push(4);
        bytes.extend_from_slice(&1u64.to_le_bytes());
        bytes.extend_from_slice(&[6, 3, 5]);
        let (_, _, _, ty, _) = super::config::deserialize(&with_no_messages(&bytes)).unwrap();
        assert_eq!(ty, Ty::Fun(vec![Ty::String], Box::new(Ty::List(Box::new(Ty::Char)))));
        for (tag, want) in [(5, Ty::Char), (6, Ty::String)] {
            let mut bytes = vec![0u8; TYPE_AT];
            bytes.push(tag);
            let ty = super::config::deserialize(&with_no_messages(&bytes)).map(|(_, _, _, ty, _)| ty);
            assert_eq!(ty, Some(want), "tag {tag}");
        }
    }

    /// The bytes `redextape-native`'s `a_tuple_type_is_written_whole` pins, read back as the type they were
    /// written from; a tuple of fewer than two parts, or one whose parts run past the blob, is malformed.
    #[test]
    fn config_reads_a_tuple_type_back_whole() {
        use redextape_core::ty::Ty;
        let tuple = |parts: &[u8], count: u64| {
            let mut b = vec![0u8; TYPE_AT];
            b.push(7);
            b.extend_from_slice(&count.to_le_bytes());
            b.extend_from_slice(parts);
            b
        };
        let mut inner = vec![0u8, 3, 7];
        inner.extend_from_slice(&2u64.to_le_bytes());
        inner.extend_from_slice(&[1, 2]);
        let (_, _, _, ty, _) = super::config::deserialize(&with_no_messages(&tuple(&inner, 2))).unwrap();
        let want = Ty::Tuple(vec![Ty::Nat, Ty::List(Box::new(Ty::Tuple(vec![Ty::Bool, Ty::Unit])))]);
        assert_eq!(ty, want);
        assert!(super::config::deserialize(&tuple(&[0], 1)).is_none(), "a one-part tuple");
        assert!(super::config::deserialize(&tuple(&[], 0)).is_none(), "a tuple with no parts");
        assert!(super::config::deserialize(&tuple(&[0, 1], 3)).is_none(), "a part missing");
        assert!(super::config::deserialize(&tuple(&[0], u64::MAX)).is_none(), "a count past the blob's end");
    }

    /// The bytes `redextape-native`'s `a_declared_type_is_written_with_its_table` pins, read back as the type they were
    /// written from. A parameter outside a declaration or past its count, a table below the root, a definition named
    /// twice, an undeclared name and a table that leaves a definition unreached are each malformed.
    #[test]
    fn config_reads_a_declared_type_back_whole() {
        use redextape_core::ty::{Ty, TyDef, TyDefKind};
        let s = |t: &str, out: &mut Vec<u8>| {
            out.extend_from_slice(&(t.len() as u64).to_le_bytes());
            out.extend_from_slice(t.as_bytes());
        };
        let n = |k: u64, out: &mut Vec<u8>| out.extend_from_slice(&k.to_le_bytes());
        // `enum Option<T> { None, Some(<field>) }` declared `count` times, then `root`.
        let blob = |field: &[u8], count: u64, root: &[u8]| {
            let mut b = vec![0u8; TYPE_AT];
            b.push(10);
            n(count, &mut b);
            for _ in 0..count {
                s("Option", &mut b);
                b.push(0);
                n(1, &mut b);
                s("T", &mut b);
                n(2, &mut b);
                s("None", &mut b);
                n(0, &mut b);
                s("Some", &mut b);
                n(1, &mut b);
                b.extend_from_slice(field);
            }
            b.extend_from_slice(root);
            with_no_messages(&b)
        };
        let mut param = vec![9u8];
        n(0, &mut param);
        let mut option_nat = vec![8u8];
        s("Option", &mut option_nat);
        n(1, &mut option_nat);
        option_nat.push(0);
        let (_, _, _, ty, _) = super::config::deserialize(&blob(&param, 1, &option_nat)).unwrap();
        let def = TyDef {
            params: vec!["T".into()],
            kind: TyDefKind::Sum(vec![("None".into(), vec![]), ("Some".into(), vec![Ty::Var(0)])]),
        };
        let want = Ty::WithDefs(
            Box::new([("Option".to_string(), def)].into_iter().collect()),
            Box::new(Ty::Named("Option".into(), vec![Ty::Nat])),
        );
        assert_eq!(ty, want);
        let nested_field = |depth| {
            let mut field = vec![3; depth]; // each list wrapper
            field.push(0); // Nat
            super::config::deserialize(&blob(&field, 1, &option_nat))
        };
        assert!(nested_field(64).is_some());
        assert!(nested_field(65).is_none());
        let mut past = vec![9u8];
        n(1, &mut past);
        assert!(super::config::deserialize(&blob(&past, 1, &option_nat)).is_none(), "a parameter past the count");
        let mut root_param = vec![8u8];
        s("Option", &mut root_param);
        n(1, &mut root_param);
        root_param.extend_from_slice(&param);
        assert!(
            super::config::deserialize(&blob(&param, 1, &root_param)).is_none(),
            "a parameter outside a declaration"
        );
        assert!(super::config::deserialize(&blob(&param, 2, &option_nat)).is_none(), "a definition named twice");
        let mut nested = vec![3u8, 10];
        n(0, &mut nested);
        nested.push(0);
        assert!(super::config::deserialize(&blob(&param, 1, &nested)).is_none(), "a table below the root");
        let mut tree = vec![8u8];
        s("Tree", &mut tree);
        n(0, &mut tree);
        assert!(super::config::deserialize(&blob(&param, 1, &tree)).is_none(), "an undeclared name");
        assert!(super::config::deserialize(&blob(&param, 1, &[0])).is_none(), "a definition the root does not reach");
        let mut deep = vec![0u8; TYPE_AT];
        deep.extend(std::iter::repeat_n(3u8, 100_000));
        deep.push(0);
        assert!(super::config::deserialize(&with_no_messages(&deep)).is_none(), "nested past the read depth");
    }

    /// A tuple prints by its type, read from the heap at it: `(1, [2])`, and a function part as `<fn>`. A
    /// heap of another length than the type's parts is a decode failure, exit 4.
    #[test]
    fn print_outcome_prints_a_tuple_by_its_type() {
        use redextape_core::ty::Ty;
        let pair = Ty::Tuple(vec![Ty::Nat, Ty::List(Box::new(Ty::Nat))]);
        let with_fn = Ty::Tuple(vec![Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat)), Ty::Nat]);
        let texts = Ty::Tuple(vec![Ty::Char, Ty::String]);
        // `[2]` is cell 1; part 1 is cell 2, pointing at it; part 0 is cell 3, holding 1.
        let heap = vec![(2, 0), (1, 0), (1, 2)];
        for (word, heap, ty, want) in [
            (3, heap.clone(), pair.clone(), "(1, [2])\n"),
            // The closure is cell 1; part 1 is cell 2, holding 7; part 0 is cell 3, pointing at the closure.
            (3, vec![(0, 0), (7, 0), (1, 2)], with_fn, "(<fn>, 7)\n"),
            // "2 3" is cells 3, 2, 1; part 1 is cell 4, pointing at it; part 0 is cell 5, holding '1'.
            (5, vec![(51, 0), (32, 1), (50, 2), (3, 0), (49, 4)], texts, "('1', \"2 3\")\n"),
        ] {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = super::print_outcome(
                Some(RxmOutcome { result: word, heap }),
                false,
                &ty,
                Language::Redextape,
                &mut out,
                &mut err,
            );
            assert_eq!((code, String::from_utf8(out).unwrap()), (0, want.to_string()), "{ty:?}");
            assert!(err.is_empty(), "{ty:?}: a value run must write nothing to stderr");
        }
        let triple = Ty::Tuple(vec![Ty::Nat, Ty::List(Box::new(Ty::Nat)), Ty::Nat]);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = super::print_outcome(
            Some(RxmOutcome { result: 3, heap }),
            false,
            &triple,
            Language::Redextape,
            &mut out,
            &mut err,
        );
        assert_eq!(code, 4, "two cells under a three-part type");
        assert!(out.is_empty());
    }

    /// In redextape, a function, bare or in a list, prints as `<fn>`, exit 0: its word points at the heap cell
    /// holding its closure, which is not read.
    #[test]
    fn print_outcome_prints_a_function_as_fn() {
        use redextape_core::ty::Ty;
        let fun = Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat));
        for (word, heap, ty, want) in [
            (1, vec![(0, 0)], fun.clone(), "<fn>\n"),
            // `[f]`: the cons cell at 2 holds the closure at 1 and nil.
            (2, vec![(0, 0), (1, 0)], Ty::List(Box::new(fun)), "[<fn>]\n"),
        ] {
            let mut out = Vec::new();
            let mut err = Vec::new();
            let code = super::print_outcome(
                Some(RxmOutcome { result: word, heap }),
                false,
                &ty,
                Language::Redextape,
                &mut out,
                &mut err,
            );
            assert_eq!((code, String::from_utf8(out).unwrap()), (0, want.to_string()), "{ty:?}");
            assert!(err.is_empty(), "{ty:?}: a value run must write nothing to stderr");
        }
    }

    /// The language the blob names decides how a list and a function print; the outcome and its type are the same.
    #[test]
    fn print_outcome_prints_in_the_programs_language() {
        use redextape_core::ty::Ty;
        // The list 1, 2: the cell at 2 holds 1 and the cell at 1, which holds 2 and nil.
        let list = (2, vec![(2, 0), (1, 1)], Ty::List(Box::new(Ty::Nat)));
        let function = (1, vec![(0, 0)], Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat)));
        for (language, list_text, function_text) in [
            (Language::Redextape, "[1, 2]\n", "<fn>\n"),
            (Language::C, "{1, 2}\n", "<fn>\n"),
            (Language::Ml, "[1; 2]\n", "<fun>\n"),
        ] {
            for ((word, heap, ty), want) in [(list.clone(), list_text), (function.clone(), function_text)] {
                let (mut out, mut err) = (Vec::new(), Vec::new());
                let outcome = Some(RxmOutcome { result: word, heap });
                let code = super::print_outcome(outcome, false, &ty, language, &mut out, &mut err);
                assert_eq!((code, String::from_utf8(out).unwrap()), (0, want.to_string()), "{language:?} {ty:?}");
                assert!(err.is_empty(), "{language:?} {ty:?}: a value run must write nothing to stderr");
            }
        }
    }

    /// A String prints as its literal and a Char as its quoted character, exit 0: the words are numbers and
    /// heap cells, and the type is what reads them so.
    #[test]
    fn print_outcome_prints_strings_and_chars_as_their_literals() {
        use redextape_core::ty::Ty;
        for (word, heap, ty, want) in [
            // `"hi"`: the cell at 2 holds `h` and the cell at 1, which holds `i` and nil.
            (2, vec![(105, 0), (104, 1)], Ty::String, "\"hi\"\n"),
            (0, vec![], Ty::String, "\"\"\n"),
            (39, vec![], Ty::Char, "'\\''\n"),
            (2, vec![(105, 0), (104, 1)], Ty::List(Box::new(Ty::Char)), "['h', 'i']\n"),
        ] {
            let mut out = Vec::new();
            let mut err = Vec::new();
            let code = super::print_outcome(
                Some(RxmOutcome { result: word, heap }),
                false,
                &ty,
                Language::Redextape,
                &mut out,
                &mut err,
            );
            assert_eq!((code, String::from_utf8(out).unwrap()), (0, want.to_string()), "{ty:?}");
            assert!(err.is_empty(), "{ty:?}: a value run must write nothing to stderr");
        }
    }

    #[test]
    fn print_outcome_formats_and_exit_codes() {
        use redextape_core::ty::Ty;
        // Ran → value on `out`, nothing on `err`, exit 0.
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = super::print_outcome(
            Some(RxmOutcome { result: 5, heap: vec![] }),
            false,
            &Ty::Nat,
            Language::Redextape,
            &mut out,
            &mut err,
        );
        assert_eq!((code, String::from_utf8(out).unwrap()), (0, "5\n".to_string()));
        assert!(err.is_empty(), "value run must write nothing to stderr");
        // Cap → "hit cap" on `err`, nothing on `out`, exit 3.
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(super::print_outcome(None, true, &Ty::Nat, Language::Redextape, &mut out, &mut err), 3);
        assert_eq!(String::from_utf8(err).unwrap(), "hit cap\n");
        assert!(out.is_empty(), "cap trip must write nothing to stdout");
        // Fault → exit 2 (handled directly in `rt_run`, not via `print_outcome`).
    }

    #[test]
    fn print_outcome_routes_decode_failure_to_stderr_not_stdout() {
        use redextape_core::ty::Ty;
        // A `Bool` result whose word is 7 (not 0/1) fails `decode_rxm_ty_reason`. The failure is a
        // diagnostic: it must go to `err` (exit 4) and leave `out` EMPTY, so a caller grepping
        // stdout can never mistake it for a value.
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = super::print_outcome(
            Some(RxmOutcome { result: 7, heap: vec![] }),
            false,
            &Ty::Bool,
            Language::Redextape,
            &mut out,
            &mut err,
        );
        assert_eq!(code, 4);
        assert!(out.is_empty(), "decode failure must write NOTHING to stdout");
        assert_eq!(
            String::from_utf8(err).unwrap(),
            "the result could not be decoded: it or its type may be too large or too deep\n"
        );
    }

    /// A value nested past `MAX_VALUE_DEPTH`, one whose types cost too much to expand and one whose types nest past
    /// `MAX_TY_DEPTH` each stop the decode, so nothing reaches `out` and the line names size and depth.
    #[test]
    fn print_outcome_refuses_a_value_past_each_decode_limit() {
        use redextape_core::tm::{RxmRun, lower_program, run_rxm};
        let layered = |field: &str, layers: usize| {
            let (open, close) = ("P::S(".repeat(layers), ")".repeat(layers));
            format!("enum P<T> {{ Z(List<T>), S(P<{field}>) }} let p: P<Nat> = {open}P::Z([]){close}; p")
        };
        let deep = "enum N { Z, S(N) } let mut n = N::Z; for _i in 0..512 { n = N::S(n); } n".to_string();
        for (src, code, refused) in [
            (deep, 4, true),
            (layered("(T, T)", 12), 4, true),
            (layered("List<T>", 64), 4, true),
            (layered("List<T>", 63), 0, false),
        ] {
            let program = redextape_core::parser::parse(&src).0.unwrap();
            let ty = redextape_core::typeck::result_type(&program).unwrap();
            let rxm = lower_program(&redextape_core::desugar::desugar(&program)).unwrap();
            let RxmRun::Ran(outcome) = run_rxm(&rxm, DEFAULT_CAPS) else { panic!("{src} must run to its end") };
            let (mut out, mut err) = (Vec::new(), Vec::new());
            assert_eq!(
                super::print_outcome(Some(outcome), false, &ty, Language::Redextape, &mut out, &mut err),
                code,
                "{src}"
            );
            assert_eq!(out.is_empty(), refused, "{src}");
            let want = "the result could not be decoded: it or its type may be too large or too deep\n";
            assert_eq!(String::from_utf8(err).unwrap(), if refused { want } else { "" }, "{src}");
        }
    }

    /// The same fixture `redextape-cli/src/run.rs` and `redextape-wasm`'s `session.rs` tests use: 64
    /// levels of self-sharing, 65 allocations, 2^64 logical nodes — small enough to build here, but far
    /// too large for `format_value_capped` to walk within `MAX_PRINT_NODES`. Drives
    /// `print_value_or_refuse` directly rather than through a run that could build one:
    /// `print_outcome`'s only path to a `Value` is `decode_rxm_ty_opaque`, which this fixture was never built to
    /// survive as a heap.
    fn tiny_but_logically_enormous_dag() -> redextape_core::value::Value {
        use redextape_core::value::Value;
        use std::rc::Rc;
        let mut v = Value::Cons(Rc::new(Value::Nat(1)), Rc::new(Value::Nil));
        for _ in 0..64 {
            let shared = Rc::new(v);
            v = Value::Cons(Rc::clone(&shared), Rc::new(Value::Cons(shared, Rc::new(Value::Nil))));
        }
        v
    }

    /// **THIS TEST PINS THE CAP ON PRINTING.** Printing a decoded value uncapped is the defect class
    /// `redextape-wasm` guards against. `print_value_or_refuse` refuses past `MAX_PRINT_NODES` instead,
    /// reporting exit 4 (this tool's own limit) with a message distinct from a decode failure, and
    /// writing NOTHING to `out` so a caller grepping stdout can never mistake the refusal for a value.
    #[test]
    fn print_value_or_refuse_reports_a_logically_enormous_value_as_too_large_rather_than_hanging() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = super::print_value_or_refuse(
            &tiny_but_logically_enormous_dag(),
            &Ty::Var(0),
            Language::Redextape,
            &mut out,
            &mut err,
        );
        assert_eq!(code, 4);
        assert!(out.is_empty(), "a too-large-to-print value must write nothing to stdout");
        assert_eq!(String::from_utf8(err).unwrap(), "the result is too large to print\n");
    }

    /// The answer reaches nobody, so the run is no success, whichever of the two calls says so.
    #[test]
    fn an_answer_that_cannot_be_written_is_an_error() {
        struct Full {
            on_flush: bool,
        }
        impl std::io::Write for Full {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if self.on_flush { Ok(bytes.len()) } else { Err(std::io::Error::other("the disk is full")) }
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::Error::other("the disk is full"))
            }
        }
        for on_flush in [false, true] {
            let mut err = Vec::new();
            let outcome = Some(RxmOutcome { result: 5, heap: vec![] });
            let code =
                super::print_outcome(outcome, false, &Ty::Nat, Language::Redextape, &mut Full { on_flush }, &mut err);
            assert_eq!((code, String::from_utf8(err).unwrap().as_str()), (4, "the disk is full\n"), "{on_flush}");
        }
    }

    /// `rt_fail` latches the message at its ordinal, the program's `k`th `fail` in pc order, and
    /// answers the word a faulted call answers.
    #[test]
    fn fail_latches_the_message_at_its_ordinal() {
        let mut r = rt();
        r.messages = vec!["zero".to_string(), "one".to_string()];
        assert_eq!(unsafe { rt_fail(&mut r, 1) }, 0);
        assert_eq!(r.fault.as_deref(), Some("one"));
        assert_eq!(unsafe { rt_faulted(&mut r) }, 1);
    }

    /// An ordinal past the list still faults, and says why; a run that has already stopped keeps the
    /// text it stopped with, as every other faultable call does.
    #[test]
    fn fail_past_the_list_or_once_stopped() {
        let mut r = rt();
        let _ = unsafe { rt_fail(&mut r, 5) };
        assert_eq!(r.fault.as_deref(), Some("fault site 5 has no message"));
        let mut r = rt();
        r.messages = vec!["boom".to_string()];
        let _ = unsafe { rt_head(&mut r, 0) };
        let _ = unsafe { rt_fail(&mut r, 0) };
        assert_eq!(r.fault.as_deref(), Some("head of empty list"));
        let mut r = Runtime::new(Caps { heap: 0, ..DEFAULT_CAPS });
        r.messages = vec!["boom".to_string()];
        let _ = unsafe { rt_cons(&mut r, 1, 0) };
        let _ = unsafe { rt_fail(&mut r, 0) };
        assert_eq!((r.hit_cap, r.fault), (true, None), "a cap stop is not reclassified as a fault");
    }

    /// The bytes `redextape-native`'s `config_writes_the_fault_messages_after_the_type` pins, read back
    /// as the two messages they were written from; a length past the blob's end, text that is not UTF-8
    /// and a byte after the last message are each malformed.
    #[test]
    fn config_reads_two_messages_back() {
        let mut bytes = vec![0u8; TYPE_AT];
        bytes.push(0); // Nat
        bytes.extend_from_slice(&2u64.to_le_bytes());
        for m in ["boom", "a, b; \"c\" \u{e9}"] {
            bytes.extend_from_slice(&(m.len() as u64).to_le_bytes());
            bytes.extend_from_slice(m.as_bytes());
        }
        let (_, _, _, _, messages) = super::config::deserialize(&bytes).unwrap();
        assert_eq!(messages, ["boom", "a, b; \"c\" \u{e9}"]);
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(super::config::deserialize(&trailing).is_none(), "a byte after the last message");
        let mut short = vec![0u8; TYPE_AT + 1];
        short.extend_from_slice(&1u64.to_le_bytes());
        short.extend_from_slice(&5u64.to_le_bytes());
        short.extend_from_slice(b"boo");
        assert!(super::config::deserialize(&short).is_none(), "a length past the blob's end");
        let mut not_utf8 = vec![0u8; TYPE_AT + 1];
        not_utf8.extend_from_slice(&1u64.to_le_bytes());
        not_utf8.extend_from_slice(&1u64.to_le_bytes());
        not_utf8.push(0xff);
        assert!(super::config::deserialize(&not_utf8).is_none(), "text that is not UTF-8");
        let mut huge = vec![0u8; TYPE_AT + 1];
        huge.extend_from_slice(&u64::MAX.to_le_bytes());
        assert!(super::config::deserialize(&huge).is_none(), "a count past the blob's end");
    }

    #[test]
    fn rt_trap_latches_each_code_and_preserves_first_fault() {
        for (code, expected) in [
            (0, "integer overflow"),
            (1, "division by zero"),
            (2, "remainder by zero"),
            (3, "cannot convert a negative integer to a natural number"),
            (99, "unknown trap code 99"),
        ] {
            let mut r = rt();
            assert_eq!(unsafe { rt_trap(&mut r, code) }, 0);
            assert_eq!(r.fault.as_deref(), Some(expected));
            assert_eq!(unsafe { rt_faulted(&mut r) }, 1);
        }

        let mut r = rt();
        assert_eq!(unsafe { rt_trap(&mut r, 0) }, 0);
        assert_eq!(unsafe { rt_trap(&mut r, 1) }, 0);
        assert_eq!(r.fault.as_deref(), Some("integer overflow"));

        let mut r = Runtime::new(Caps { heap: 0, ..DEFAULT_CAPS });
        let _ = unsafe { rt_cons(&mut r, 1, 0) };
        assert_eq!(unsafe { rt_trap(&mut r, 0) }, 0);
        assert_eq!((r.hit_cap, r.fault), (true, None), "a cap stop is not overwritten by rt_trap");
    }

    #[test]
    fn config_reads_int_tag_11_bare_and_compound() {
        use redextape_core::ty::Ty;
        let read_ty = |payload: &[u8]| {
            let mut bytes = vec![0u8; TYPE_AT];
            bytes.extend_from_slice(payload);
            super::config::deserialize(&with_no_messages(&bytes)).map(|(_, _, _, ty, _)| ty)
        };
        assert_eq!(read_ty(&[11]), Some(Ty::Int));
        assert_eq!(read_ty(&[3, 11]), Some(Ty::List(Box::new(Ty::Int))));
        let mut tuple = vec![7u8];
        tuple.extend_from_slice(&2u64.to_le_bytes());
        tuple.extend_from_slice(&[11, 1]);
        assert_eq!(read_ty(&tuple), Some(Ty::Tuple(vec![Ty::Int, Ty::Bool])));
    }
}
