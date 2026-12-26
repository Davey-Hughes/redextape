//! rxm `Program` -> multi-tape `Machine`. Control flow becomes the TM's state graph: one entry state
//! per instruction index; each instruction is a block of states (a delta-gadget) that flows from its
//! `pc` to a successor `pc`. Straight-line instructions fall through to `pc[i+1]`; `jmp`/`jz`
//! jump to a label's `pc`. Value gadgets come from the `Encoding` seam. Total and panic-free on any
//! `Program`. `call`/`ret` lower via STACK frames + return-tag dispatch;
//! `Nil`/`Cons`/`IsEmpty` lower via the HEAP tape; `Head`/`Tail` dereference a pointer over the HEAP —
//! `nil`/dangling have no value and spin to a cap (matching λ/reference).

use crate::core::BinOp;
use crate::tm::build::{Builder, MAX_MACHINE_STATES, RuleSpec, Slot};
use crate::tm::cleanup;
use crate::tm::encoding::{Encoding, stack_is_empty};
use crate::tm::machine::{Machine, StateId};
use crate::tm::rxm::{Instr, Program, Reg, zigzag_encode};

/// What a `Call` frame saves of the `Loc` bank.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameMode {
    /// The return tag at the frame's bottom and every `Loc` above it, so `Ret` restores one fixed-height
    /// frame before it reads the tag. The as-built layout.
    #[default]
    FullBank,
    /// Only the `Loc`s live after each call site, below a tag on top, so `Ret` reads the tag first and
    /// restores just what that site's continuation reads. Falls back to `FullBank` where the liveness
    /// analysis declines the program or the per-site restores pass `MAX_MACHINE_STATES`.
    LiveLocs,
}

/// Upper bound on the register-field count a program may lay out on the REG tape. Mirrors
/// `rxm.rs`'s `MAX_REGISTERS`: it keeps `init_reg`'s allocation bounded and every gadget's seek
/// chain finite, so `lower_tm`/`run_tm_fitted` stay total on ANY `Program` (a hand-built or fuzzed one
/// with an absurd register index routes to a defensive halt instead of panicking or aborting).
/// Far above any real first-order program's slot count.
pub(crate) const MAX_SLOTS: u32 = 100_000;

/// Bound on the local count when a program contains calls. The STACK frame gadgets
/// (`push_frame`/`pop_frame_restore`) are `O(n_loc^2)` states (each field-copy re-seeks from home), so
/// an absurd local count in a call-containing program would build an OOM-sized machine. Real
/// first-order programs use « this. A program that exceeds it routes to a degenerate halt (total,
/// bounded). `MAX_SLOTS` (the `O(n_slots)` bank/init-tape bound) bounds no-call programs.
pub(crate) const MAX_FRAME_LOC: u32 = 1_000;

/// True when `lower_tm_mapped` will REFUSE to lay `prog` out over the `Loc` bank and return the
/// degenerate halt-immediately machine instead: a program that contains a `Call` (so the `O(n_loc^2)`
/// frame gadgets would be built) with an absurd local count.
///
/// The single definition of that condition, so a caller obliged to mirror the refusal — `attribute`,
/// which must not report a machine that never ran as a complete zero-cost execution — cannot drift
/// from the guard it mirrors.
pub(crate) fn frame_bank_unrepresentable(prog: &Program, sm: &SlotMap) -> bool {
    sm.n_loc() > MAX_FRAME_LOC && prog.code.iter().any(|i| matches!(i, Instr::Call(_)))
}

/// Upper bound on the number of `Mul` and `IMul` instructions a single program may contain.
///
/// `Add`/`Sub` cost O(width) states per instruction under either encoding, but `Binary::arith`'s `Mul`
/// gadget is O(width²) (and `IMul` builds on it). A chain of `Mul`/`IMul`s therefore grows the machine
/// far faster than a chain of any other instruction would, so it needs its own bound the way
/// `MAX_FRAME_LOC` bounds the `Loc` bank's own `O(n_loc^2)` blowup.
///
/// This is checked UNCONDITIONALLY — not only when `enc` happens to be `Binary` — because `Unary`'s
/// per-`Mul` cost (dominated by seeking to a growing slot index, not by width) grows with the same
/// instruction count too, just more slowly. `Unary` needs roughly an order of magnitude more `Mul`s to
/// reach the same danger zone, but it is not immune, so a guard that fired only for `Binary` would
/// leave that path open — see `mul_count_unrepresentable`.
///
/// 32 is far above any real program's `Mul` count (the corpus's demos and every property-test generator
/// in this workspace never exceed 2 in one program), while keeping the worst case this permits under
/// `MAX_MACHINE_STATES` at the 64-cell ceiling, inside what a single test process can build without
/// risking the abort this guard exists to prevent.
pub const MAX_MUL_INSTRS: u32 = 32;

/// True when `lower_tm_mapped` will REFUSE to build `prog`'s arithmetic gadgets and return the
/// degenerate halt-immediately machine instead: more `Mul` and `IMul` instructions than
/// `MAX_MUL_INSTRS` (see its doc for why the bound applies regardless of which `Encoding` ultimately
/// runs the machine).
///
/// The single definition of that condition, mirrored for the same reason `frame_bank_unrepresentable`
/// is: a caller obliged to mirror the refusal (`attribute`, `run_tm_fitted`) cannot drift from the guard it
/// mirrors.
pub(crate) fn mul_count_unrepresentable(prog: &Program) -> bool {
    let n_mul = prog.code.iter().filter(|i| matches!(i, Instr::Bin(BinOp::Mul | BinOp::IMul, ..))).count();
    // Compare in `usize` space (widen `MAX_MUL_INSTRS` up, never narrow `n_mul` down): `n_mul as u32`
    // would truncate for a `prog.code` longer than `u32::MAX`, and a truncated count could silently
    // pass this guard instead of tripping it — the exact failure this function exists to prevent.
    n_mul > MAX_MUL_INSTRS as usize
}

/// Upper bound on the number of `Div`, `Mod`, `IDiv`, and `IMod` instructions, together, a single program may contain.
///
/// `Binary::arith`'s long division is O(width²) states, like `Mul`, and each of its two gadgets is larger
/// than `Mul`'s. 20 is set so that a program of `Div`s alone builds fewer states than `MAX_MUL_INSTRS`
/// `Mul`s do, which keeps that bound's headroom under `MAX_MACHINE_STATES`; a program with both is still
/// bounded by `MAX_MACHINE_STATES` once its machine is built. A separate bound, so what each citation of
/// `MAX_MUL_INSTRS` says of `Mul` stays true.
pub const MAX_DIV_INSTRS: u32 = 20;

/// True when `lower_tm_mapped` will REFUSE to build `prog`'s arithmetic gadgets and return the
/// degenerate halt-immediately machine instead: more `Div`, `Mod`, `IDiv`, and `IMod` instructions
/// than `MAX_DIV_INSTRS`. Mirrored by `sized` and `attribute` as `mul_count_unrepresentable` is.
pub(crate) fn div_count_unrepresentable(prog: &Program) -> bool {
    let n_div = prog
        .code
        .iter()
        .filter(|i| matches!(i, Instr::Bin(BinOp::Div | BinOp::Mod | BinOp::IDiv | BinOp::IMod, ..)))
        .count();
    // In `usize` space for the reason `mul_count_unrepresentable` gives.
    n_div > MAX_DIV_INSTRS as usize
}

/// Maps the rxm register file onto REG-tape fields. Layout: slot 0 = `Rr` (the result), then the
/// `Loc` bank, then the `Arg` bank, then 0–3 spare fields (`spares`). Distinct registers -> distinct
/// slots. A gadget that writes its destination before it has finished reading its operands uses the
/// spare slots (either `writes_through_spare` for a single scratch destination, or `spare_slots` for
/// signed arithmetic's 2–3 magnitude/sign scratches). `Nat`-only programs keep 0 or 1 spare.
pub(crate) struct SlotMap {
    n_loc: u32,
    n_arg: u32,
    spares: u32,
}

/// True when `instr`'s gadget would write its destination before it has finished reading an operand
/// that is that destination, under either encoding (`n_slots_of` takes none, so the field count is the
/// same in both): `div`, `cmpeq`, `cmpne`, `icmpeq`, `icmpne` with `rd` either operand, `mod` with
/// `rd = rb`, `mul` with all three the same, `box` and `box_get` with `rd` the operand. `lower_tm_all`
/// runs such an instruction into the spare field and copies it to `rd`. `Encoding::arith`, `compare`,
/// `box_op` and `box_get_op` say why each gadget needs it; every other instruction writes `rd` last or
/// handles aliasing through `spare_slots`.
pub(crate) fn writes_through_spare(instr: &Instr) -> bool {
    match instr {
        Instr::Bin(BinOp::Div | BinOp::Eq | BinOp::Ne | BinOp::IEq | BinOp::INe, rd, ra, rb) => rd == ra || rd == rb,
        Instr::Bin(BinOp::Mod, rd, _, rb) => rd == rb,
        Instr::Bin(BinOp::Mul, rd, ra, rb) => rd == ra && rd == rb,
        Instr::Box(rd, rs) | Instr::BoxGet(rd, rs) => rd == rs,
        _ => false,
    }
}

impl SlotMap {
    pub(crate) fn of(prog: &Program) -> SlotMap {
        let mut n_loc = 0;
        let mut n_arg = 0;
        let mut spares = 0u32;
        for instr in &prog.code {
            for r in instr_regs(instr) {
                match r {
                    Reg::Loc(k) => n_loc = n_loc.max(k.saturating_add(1)),
                    Reg::Arg(k) => n_arg = n_arg.max(k.saturating_add(1)),
                    Reg::Rr => {}
                }
            }
            if writes_through_spare(instr) {
                spares = spares.max(1);
            }
            match instr {
                Instr::Bin(BinOp::IAdd | BinOp::ISub, ..) => spares = spares.max(2),
                Instr::Bin(BinOp::IMul | BinOp::IDiv | BinOp::IMod, ..) => spares = spares.max(3),
                _ => {}
            }
        }
        SlotMap { n_loc, n_arg, spares }
    }

    pub(crate) fn slot(&self, r: Reg) -> Slot {
        match r {
            Reg::Rr => 0,
            Reg::Loc(k) => 1u32.saturating_add(k),
            Reg::Arg(k) => 1u32.saturating_add(self.n_loc).saturating_add(k),
        }
    }

    fn spare_base(&self) -> Slot {
        1u32.saturating_add(self.n_loc).saturating_add(self.n_arg)
    }

    /// The first spare field, after the `Arg` bank, when at least one spare slot is allocated. Outside
    /// the `Loc` bank, so a `Call` frame neither saves it nor moves the `Arg` fields; live only within
    /// a single lowered instruction.
    pub(crate) fn spare(&self) -> Option<Slot> {
        (self.spares > 0).then(|| self.spare_base())
    }

    /// All allocated spare fields (`0..=3`), contiguous after the `Arg` bank.
    pub(crate) fn spare_slots(&self) -> Vec<Slot> {
        let base = self.spare_base();
        (0..self.spares).map(|k| base.saturating_add(k)).collect()
    }

    /// Total REG-tape slots: `Rr` + the `Loc` bank + the `Arg` bank + the spare fields, if any. Sizes
    /// every initial REG tape (`init_reg`) and the header's `slots`, so every spare must be counted
    /// here and nowhere else: a bank short of them lets the gadget walk off the end of the tape.
    pub(crate) fn n_slots(&self) -> u32 {
        self.spare_base().saturating_add(self.spares)
    }

    /// The `Loc` bank size (slots `1..=n_loc`): the fields a full-bank `Call` frame saves and restores,
    /// which `push_frame`/`pop_frame_restore` unroll over. A live-`Loc` frame saves some of them.
    pub(crate) fn n_loc(&self) -> u32 {
        self.n_loc
    }
}

/// The register operands of an instruction (for sizing the bank). Read and write operands alike.
pub(crate) fn instr_regs(i: &Instr) -> Vec<Reg> {
    match i {
        Instr::Li(rd, _) | Instr::LiInt(rd, _) | Instr::Jz(rd, _) | Instr::Nil(rd) => vec![*rd],
        Instr::Mov(a, b)
        | Instr::NatToInt(a, b)
        | Instr::IntToNat(a, b)
        | Instr::Head(a, b)
        | Instr::Tail(a, b)
        | Instr::IsEmpty(a, b)
        | Instr::Box(a, b)
        | Instr::BoxGet(a, b)
        | Instr::BoxSet(a, b) => vec![*a, *b],
        Instr::Bin(_, a, b, c) | Instr::Cons(a, b, c) => vec![*a, *b, *c],
        Instr::Jmp(_) | Instr::Call(_) | Instr::Ret | Instr::Halt | Instr::Fail(_) => vec![],
    }
}

/// The destination register of an instruction `writes_through_spare` can name: `Bin`'s `rd`, `Box`'s
/// and `BoxGet`'s. `None` for every other instruction, which never writes through the spare.
fn instr_dst(i: &Instr) -> Option<Reg> {
    match i {
        Instr::Bin(_, rd, _, _) | Instr::Box(rd, _) | Instr::BoxGet(rd, _) => Some(*rd),
        _ => None,
    }
}

/// True for unsigned arithmetic `BinOp`s (dispatch to `enc.arith`).
fn is_arith(op: BinOp) -> bool {
    matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod)
}

/// True for signed arithmetic `BinOp`s (dispatch to `enc.signed_arith`).
pub(crate) fn is_signed_arith(op: BinOp) -> bool {
    matches!(op, BinOp::IAdd | BinOp::ISub | BinOp::IMul | BinOp::IDiv | BinOp::IMod)
}

/// The shape every refusal in `lower_tm_all` returns: the degenerate halt-immediately machine, a state
/// map of all `None`s (nothing built past `b.state_count()` belongs to any instruction), the shared
/// overflow-guard state, and `true` for "refused". `b` is MOVED rather than borrowed — every call site
/// returns immediately after, including the one inside the per-instruction loop, so there is nothing
/// left for the caller to do with it. Named so the five refusals cannot drift from each other one at a time.
fn refused(b: Builder, halt: StateId, overflow: StateId) -> (Machine, Vec<Option<usize>>, StateId, bool) {
    let state_origins = vec![None; b.state_count()];
    (b.finish(halt), state_origins, overflow, true)
}

/// Lower `prog` to a Turing machine, returning the machine, its state map, the overflow-guard
/// state, and whether the layout was REFUSED: `state_origins[s]` is the `prog.code` index whose
/// gadgets built state `s`, or `None` for machine scaffolding that belongs to no single instruction
/// (the shared halt state, the call-site return-tag dispatch chain, the `Ret` handler's
/// frame-restore gadget).
///
/// An instruction's own entry state (`pc{i}`) bills that instruction, not scaffolding: it is the
/// state the machine occupies when the instruction begins, so its cost is the instruction's. The
/// `None` bucket is reserved for states that genuinely belong to no single instruction.
///
/// A REFUSED layout (the fourth element, `true`) returns the degenerate halt-immediately machine —
/// `b.finish(halt)` — and a state map of all `None`s. Every early return in this function is a
/// refusal; only the final return at the bottom is not.
///
/// Returned rather than stored on `Machine` deliberately: `Machine` derives `PartialEq` and the TM
/// text round-trip test asserts that parsing `print_tm_mapped(m).0` gives back `m`, which a side-table field would
/// break for a reason that has nothing to do with what the machine computes.
///
/// `clippy::many_single_char_names`: `b` (`Builder`), `n` (instruction count), and the `r`/`l`/`t`
/// bound in the per-instruction match are this module's terse, consistently-used names for "the
/// builder", "a register", "a label", "a jump target" — renaming them would not make the lowering
/// clearer, only longer.
#[allow(clippy::many_single_char_names)]
#[allow(clippy::too_many_lines, reason = "one arm per `Instr` variant")]
fn lower_tm_all(
    prog: &Program,
    enc: &dyn Encoding,
    mode: FrameMode,
    // Under `FrameMode::LiveLocs`, whether a machine past the ceiling is built again with full-bank frames.
    retry: bool,
) -> (Machine, Vec<Option<usize>>, StateId, bool) {
    let sm = SlotMap::of(prog);
    let mut b = Builder::new();
    let n = prog.code.len();
    // The single halt (accept) state: `halt`, an out-of-range/unimplemented instruction, and falling
    // off the end all route here.
    let halt = b.accept("halt");
    // The single overflow-guard state, allocated EAGERLY next to `halt` so the origin map bills it to
    // `None` (scaffolding) rather than to whichever instruction's gadget happened to request it first.
    // Every guard rule targets this one state; see `Builder::overflow`.
    let overflow = b.overflow();
    // An absurd register index (a hand-built or fuzzed Program; real `lower_rxm` output stays tiny)
    // would build a multi-million-state machine and an oversized init tape. Refuse to lay it out:
    // return a degenerate machine that halts immediately. Total, panic-free, no huge allocation.
    if sm.n_slots() > MAX_SLOTS {
        return refused(b, halt, overflow);
    }
    // Too many `Mul` instructions would build an oversized machine under EITHER encoding (see
    // `MAX_MUL_INSTRS`'s doc) — checked here, as early as `MAX_SLOTS`, since it depends on nothing built
    // below and refusing before laying out `pc` is strictly cheaper than refusing after.
    if mul_count_unrepresentable(prog) {
        return refused(b, halt, overflow);
    }
    // `MAX_DIV_INSTRS`, for `MAX_MUL_INSTRS`'s reason and at its point.
    if div_count_unrepresentable(prog) {
        return refused(b, halt, overflow);
    }
    // One `pc` entry state per instruction is a LOWER BOUND on the machine's size, so a `code`
    // longer than the ceiling cannot possibly fit and is refused before the `pc` loop below builds a
    // `format!("pc{i}")` String per instruction for a machine that is going to be thrown away.
    //
    // NOT AN ESTIMATE, which is the distinction that matters: `MAX_MACHINE_STATES` is enforced by
    // COUNTING states rather than predicting them precisely so no second copy of per-gadget cost
    // knowledge can go stale (see its doc). This is an exact lower bound on the count, so refusing on
    // it cannot reject a program the ceiling itself would have admitted. It is a fast path, not a
    // second opinion.
    if n >= MAX_MACHINE_STATES {
        return refused(b, halt, overflow);
    }
    // One entry state per instruction index. `pc[i]` means "about to execute instruction i".
    let pc: Vec<StateId> = (0..n).map(|i| b.state(format!("pc{i}"))).collect();
    // Successor entry for a (possibly past-the-end) instruction index.
    let succ = |k: usize| if k < n { pc[k] } else { halt };

    // The `Loc` bank size: how many fields a full-bank `Call` frame saves and restores (slots `1..=n_loc`).
    let n_loc = sm.n_loc();
    // Call sites in instruction order: `call_sites[c]` is the instruction index of call site `c`.
    // A `Call` pushes its ordinal `c` as the frame's return-tag; `Ret` reads it back to resume at
    // `succ(call_sites[c] + 1)` — the instruction after that `Call`.
    let call_sites: Vec<usize> =
        prog.code.iter().enumerate().filter(|(_, instr)| matches!(instr, Instr::Call(_))).map(|(idx, _)| idx).collect();
    // Instruction-index -> call-site ordinal, precomputed so the per-instruction loop reads each
    // `Call`'s tag in O(1) (entries at non-`Call` indices are unused).
    let mut call_ordinal = vec![0usize; n];
    for (c, &site) in call_sites.iter().enumerate() {
        call_ordinal[site] = c;
    }
    // The per-site return continuations: dispatching tag `c` resumes at the state after call site `c`.
    let exits: Vec<StateId> = call_sites.iter().map(|&site| succ(site + 1)).collect();

    // `push_frame`/`pop_frame_restore` are O(n_loc^2) states (each field-copy re-seeks from home).
    // They're only ever built when the program actually contains a `Call` (see `has_ret`/`ret_entry`
    // below and the `Call` arm in the per-instruction loop). Refuse an absurd local count in that case
    // *before* building any of them, so a call-containing program can't OOM the lowering.
    if frame_bank_unrepresentable(prog, &sm) {
        return refused(b, halt, overflow);
    }
    // Under `FrameMode::LiveLocs`, each call site's live `Loc`s as REG slots, or `None` for full-bank
    // frames: when the mode asks for them, when the analysis declines the program, or when no site
    // saves fewer than the whole bank, where per-site restores would only repeat the shared one.
    let live: Option<Vec<Vec<Slot>>> = (mode == FrameMode::LiveLocs && !call_sites.is_empty() && n_loc > 0)
        .then(|| cleanup::live_locs_at_calls(prog))
        .flatten()
        .filter(|sites| sites.iter().any(|locs| locs.len() < n_loc as usize))
        .map(|sites| sites.iter().map(|locs| locs.iter().map(|&k| sm.slot(Reg::Loc(k))).collect()).collect());

    let has_ret = prog.code.iter().any(|i| matches!(i, Instr::Ret));
    // One shared `Ret` handler (every `Ret` routes here). Built lazily, matching what the program can
    // actually reach:
    //   - no `Ret` at all: no arm ever routes here — `halt` is an unused placeholder, and no frame
    //     gadgets are built.
    //   - `Ret`s but no `Call`s: a `Ret` always sees an empty stack, so build only the empty-stack
    //     check (both branches halt; the non-empty one is unreachable), and no frame gadget.
    //   - `Call`s present: an empty stack halts defensively. Full-bank frames restore the caller's whole
    //     `Loc` bank, then dispatch on the tag below it; live-`Loc` frames dispatch on the tag on top
    //     first, then restore only the `Loc`s that call site saved. Either resumes at the originating
    //     `Call`'s continuation.
    let ret_entry = if !has_ret {
        halt
    } else if call_sites.is_empty() {
        let re = b.state("ret");
        stack_is_empty(&mut b, re, halt, halt);
        re
    } else if let Some(live) = &live {
        // Live-`Loc` frames carry the tag on top: dispatch on it first, then restore only the fields
        // that site's frame saved. A site that saved none resumes straight from the dispatch.
        let re = b.state("ret");
        let dispatch_start = b.state("ret.disp");
        stack_is_empty(&mut b, re, halt, dispatch_start);
        let mut ret_exits = Vec::with_capacity(call_sites.len());
        for (c, (&site, slots)) in call_sites.iter().zip(live).enumerate() {
            if slots.is_empty() {
                ret_exits.push(succ(site + 1));
                continue;
            }
            let rs = b.state(format!("ret.r{c}"));
            enc.pop_frame_slots(&mut b, rs, succ(site + 1), slots);
            if b.overflowed() {
                return if retry {
                    lower_tm_all(prog, enc, FrameMode::FullBank, true)
                } else {
                    refused(b, halt, overflow)
                };
            }
            ret_exits.push(rs);
        }
        enc.dispatch_tag(&mut b, dispatch_start, &ret_exits);
        if b.overflowed() {
            return if retry { lower_tm_all(prog, enc, FrameMode::FullBank, true) } else { refused(b, halt, overflow) };
        }
        re
    } else {
        let re = b.state("ret");
        let restore_start = b.state("ret.restore");
        let dispatch_start = b.state("ret.disp");
        stack_is_empty(&mut b, re, halt, restore_start);
        enc.pop_frame_restore(&mut b, restore_start, dispatch_start, n_loc);
        enc.dispatch_tag(&mut b, dispatch_start, &exits);
        re
    };

    // Everything built above this point (the halt state, the `pc` entry states, and any
    // `Ret`-handler scaffolding) starts out billed to no single instruction; the `pc` entries are
    // then re-billed to their own instruction just below.
    let mut state_origins: Vec<Option<usize>> = vec![None; b.state_count()];
    // An instruction's ENTRY state is part of that instruction's cost — it is the state the machine
    // occupies when the instruction begins, and a reader asking "what does this multiply cost?"
    // expects it counted there. The `pc` batch is allocated above, before the per-instruction loop,
    // so the loop's before/after span arithmetic alone would bill every entry state to scaffolding:
    // a systematic one-directional bias that understates EVERY construct's cost and correspondingly
    // inflates the scaffolding bucket — corrupting exactly the "cost of what the user wrote" vs
    // "cost the machinery added" split this map exists to measure. Bill them explicitly instead.
    // `get_mut` rather than indexing keeps this total: a `pc` id is always in range by construction,
    // but an out-of-range one must not panic a library path.
    for (i, &entry) in pc.iter().enumerate() {
        if let Some(origin) = state_origins.get_mut(entry as usize) {
            *origin = Some(i);
        }
    }

    let spares = sm.spare_slots();
    let targets = prog.jump_targets();

    for (i, instr) in prog.code.iter().enumerate() {
        // States are appended as gadgets are emitted, so the states created while lowering
        // instruction `i` are exactly those appended during this iteration.
        let before = b.state_count();
        // An instruction that `writes_through_spare` runs its gadget, unchanged, into the spare field
        // and exits to `copy`, which moves the result into its own `rd` before falling through. Built
        // inside this iteration so the copy's states are billed to instruction `i`.
        let (fall, dst) = match (writes_through_spare(instr), sm.spare(), instr_dst(instr)) {
            (true, Some(spare), Some(rd)) => {
                let copy = b.state(format!("pc{i}.spare"));
                enc.mov(&mut b, copy, succ(i + 1), spare, sm.slot(rd));
                (copy, Some(spare))
            }
            _ => (succ(i + 1), None),
        };
        // The destination field a gadget writes: the spare when the instruction needs it, else `rd`.
        let dst_of = |rd: Reg| dst.unwrap_or_else(|| sm.slot(rd));
        match instr {
            Instr::Li(rd, v) => enc.write_literal(&mut b, pc[i], fall, *v, sm.slot(*rd)),
            Instr::LiInt(rd, v) => enc.write_literal(&mut b, pc[i], fall, zigzag_encode(*v), sm.slot(*rd)),
            Instr::NatToInt(rd, rs) => enc.nat_to_int(&mut b, pc[i], fall, sm.slot(*rs), sm.slot(*rd)),
            Instr::IntToNat(rd, rs) => enc.int_to_nat(&mut b, pc[i], fall, sm.slot(*rs), sm.slot(*rd)),
            Instr::Mov(rd, rs) => enc.mov(&mut b, pc[i], fall, sm.slot(*rs), sm.slot(*rd)),
            Instr::Bin(op, rd, ra, rb) if is_signed_arith(*op) => {
                enc.signed_arith(&mut b, pc[i], fall, *op, sm.slot(*ra), sm.slot(*rb), sm.slot(*rd), &spares);
            }
            Instr::Bin(op, rd, ra, rb) if is_arith(*op) => {
                enc.arith(&mut b, pc[i], fall, *op, sm.slot(*ra), sm.slot(*rb), dst_of(*rd));
            }
            Instr::Bin(op, rd, ra, rb) => {
                enc.compare(&mut b, pc[i], fall, *op, sm.slot(*ra), sm.slot(*rb), dst_of(*rd));
            }
            Instr::Halt => b.add_rule(pc[i], RuleSpec::new(), halt),
            Instr::Jmp(_) => {
                let t = targets[i].map_or(halt, succ);
                b.add_rule(pc[i], RuleSpec::new(), t);
            }
            Instr::Jz(r, _) => {
                let t = targets[i].map_or(halt, succ);
                // jz jumps to the label when the field is ZERO; otherwise falls through.
                enc.jz(&mut b, pc[i], t, fall, sm.slot(*r));
            }
            Instr::Call(_) => {
                // Push a frame tagged with this call's ordinal (the whole `Loc` bank, or this site's live
                // `Loc`s), then jump to the target's entry (an unknown label halts, as `Jmp`/`Jz` do).
                let c = call_ordinal[i];
                let target = targets[i].map_or(halt, succ);
                let after = b.state(format!("call{i}.j"));
                match live.as_ref().and_then(|sites| sites.get(c)) {
                    Some(slots) => enc.push_frame_slots(&mut b, pc[i], after, slots, c as u64),
                    None => enc.push_frame(&mut b, pc[i], after, n_loc, c as u64),
                }
                b.add_rule(after, RuleSpec::new(), target);
            }
            // Every `Ret` funnels into the one shared handler built above.
            Instr::Ret => b.add_rule(pc[i], RuleSpec::new(), ret_entry),
            Instr::Nil(rd) => enc.write_literal(&mut b, pc[i], fall, 0, sm.slot(*rd)),
            Instr::Cons(rd, rh, rt) => enc.cons(&mut b, pc[i], fall, sm.slot(*rh), sm.slot(*rt), sm.slot(*rd)),
            Instr::IsEmpty(rd, rl) => enc.is_empty_op(&mut b, pc[i], fall, sm.slot(*rl), sm.slot(*rd)),
            Instr::Head(rd, rl) => enc.head_op(&mut b, pc[i], fall, sm.slot(*rl), sm.slot(*rd)),
            Instr::Tail(rd, rl) => enc.tail_op(&mut b, pc[i], fall, sm.slot(*rl), sm.slot(*rd)),
            Instr::Box(rd, rv) => enc.box_op(&mut b, pc[i], fall, sm.slot(*rv), dst_of(*rd)),
            Instr::BoxGet(rd, rb) => enc.box_get_op(&mut b, pc[i], fall, sm.slot(*rb), dst_of(*rd)),
            Instr::BoxSet(rb, rv) => enc.box_set_op(&mut b, pc[i], fall, sm.slot(*rb), sm.slot(*rv)),
            // A fault has no value on a TM: spin in an always-matching self-loop until the step cap, as
            // `head_op`'s nil fault does. Built here, beside `Halt`'s rule, rather than in each encoding:
            // the loop reads and writes nothing, so both encodings would build the same two states. The
            // message is not on the tape; a TM run says only that it hit its cap.
            Instr::Fail(_) => {
                let fault = b.state(format!("fl{}.fault", pc[i]));
                b.add_rule(fault, RuleSpec::new(), fault);
                b.add_rule(pc[i], RuleSpec::new(), fault);
            }
        }
        let after = b.state_count();
        for _ in before..after {
            state_origins.push(Some(i));
        }
        // The ceiling is reached MID-GADGET for any program the length pre-check waved through, so it
        // is checked per instruction rather than once at the end. Stopping here bounds the wasted work
        // at one instruction's worth; running on would keep attaching rules to the state-0 sentinel
        // that `Builder::state` hands back past the ceiling, growing the machine's rule count without
        // growing its state count.
        if b.overflowed() {
            // Per-site restores can pass the ceiling where one shared restore fits, so live-`Loc` frames
            // never refuse a program full-bank frames admit, unless the caller asked for them alone.
            if live.is_some() && retry {
                return lower_tm_all(prog, enc, FrameMode::FullBank, true);
            }
            return refused(b, halt, overflow);
        }
    }

    (b.finish(pc.first().copied().unwrap_or(halt)), state_origins, overflow, false)
}

/// Lower `prog` to a Turing machine, returning the machine AND its state map (see `lower_tm_all`) — or
/// `None` if the layout was REFUSED, the same five conditions `lower_tm_guarded` reports (see its doc).
///
/// `Option` RATHER THAN HANDING BACK A MAP OF ALL `None`s, for the same reason `lower_tm_guarded` is
/// `Option` rather than a bool beside a usable-looking `Machine`: a refusal that merely LOOKS like an
/// empty map is the easiest thing here to discard by accident, and this function has TWO callers for
/// which discarding it means two DIFFERENT things.
///
/// `sourcemap.rs`'s `build_tm_map` is one. Reading "every state maps to `None`" as "no ownership recorded" is
/// TRUE for it, and `SourceMap::build` already gives empty TM maps on every OTHER refusal along the same
/// lowering path (`Unsupported`-then-`defunc`-failure, `TooDeep`), which `sourcemap.rs`'s `rxm_half`
/// returns as `None` before `build_tm_map` is ever called — so on this `None` `build_tm_map` returns those same
/// empty maps.
///
/// `attribute.rs`'s `lower_mapped` is the other, and for it "no ownership recorded" does NOT hold:
/// simulating the degenerate machine reports `{ histogram: {}, total: 0, capped: false }` — a program
/// that RAN and cost NOTHING, which is `Attribution::unrepresentable`'s documented wrong answer. `Option`
/// is what makes the state ceiling's refusal impossible to leave unhandled there.
#[must_use]
pub fn lower_tm_mapped(prog: &Program, enc: &dyn Encoding) -> Option<(Machine, Vec<Option<usize>>)> {
    lower_tm_mapped_with(prog, enc, FrameMode::FullBank)
}

/// `lower_tm_mapped` with the `Call` frames `mode` asks for.
#[must_use]
pub fn lower_tm_mapped_with(
    prog: &Program,
    enc: &dyn Encoding,
    mode: FrameMode,
) -> Option<(Machine, Vec<Option<usize>>)> {
    let (m, origins, _, was_refused) = lower_tm_all(prog, enc, mode, true);
    if was_refused { None } else { Some((m, origins)) }
}

/// Lower `prog`, returning the machine AND its overflow-guard state — or `None` if the layout was
/// REFUSED. Halting in that guard state means a value did not fit the encoding's field width; retry
/// at a wider one (`run_tm_fitted` does exactly that).
///
/// `None` MEANS NO MACHINE EXISTS, and is a different thing from the guard state entirely: one is
/// "this program is too big to lay out", the other is "this value is too wide for its field". Five
/// produce it: `MAX_SLOTS`, `MAX_FRAME_LOC`, `MAX_MUL_INSTRS`, `MAX_DIV_INSTRS`, `MAX_MACHINE_STATES`.
///
/// `Option` RATHER THAN A THIRD TUPLE ELEMENT. A `bool` alongside a `Machine` that looks perfectly
/// usable is the easiest thing in this design to ignore, and ignoring it gives a `Ran` over empty
/// tapes: the degenerate machine halts immediately, so a caller that skips the check gets a
/// plausible-looking wrong answer rather than a crash. `Option` makes skipping it not compile.
///
/// Returned as an artifact rather than stored on `Machine` for the same reason as the origin map:
/// `Machine` derives `PartialEq` and the TM text round-trip asserts that parsing `print_tm_mapped(m).0` gives back `m`,
/// which a side-table field would break for a reason unrelated to what the machine computes.
#[must_use]
pub fn lower_tm_guarded(prog: &Program, enc: &dyn Encoding) -> Option<(Machine, StateId)> {
    lower_tm_guarded_with(prog, enc, FrameMode::FullBank)
}

/// `lower_tm_guarded` with the `Call` frames `mode` asks for.
#[must_use]
pub fn lower_tm_guarded_with(prog: &Program, enc: &dyn Encoding, mode: FrameMode) -> Option<(Machine, StateId)> {
    let (m, _, overflow, refused) = lower_tm_all(prog, enc, mode, true);
    if refused { None } else { Some((m, overflow)) }
}

/// Whether `prog`'s live-`Loc` machine fits under `MAX_MACHINE_STATES` as laid out, without the full-bank retry
/// `lower_tm_guarded_with` makes past the ceiling, for a caller that has built the full-bank machine already.
/// Where live-`Loc` frames do not apply, that machine is the full-bank one.
#[must_use]
pub(crate) fn live_frames_fit(prog: &Program, enc: &dyn Encoding) -> bool {
    !lower_tm_all(prog, enc, FrameMode::LiveLocs, false).3
}

/// The number of REG-bank fields `prog` needs — the argument `Encoding::init_reg` expects. Public
/// because a caller laying out a bank by hand (an invariant test, a report, a visualizer) needs it and
/// `SlotMap` is crate-internal.
#[must_use]
pub fn n_slots_of(prog: &Program) -> u32 {
    SlotMap::of(prog).n_slots()
}

/// Lower `prog` into a `TAPES`-tape `Machine`. Total and panic-free on any `Program` — but NOT total
/// in the sense of reporting success. `lower_tm_all` is still the ONE lowering implementation behind
/// this, `lower_tm_guarded` and `lower_tm_mapped`, so the three cannot drift on what a machine
/// computes; they DO differ on refusal, and this is the one that hides it.
///
/// **PAST ANY OF `lower_tm_mapped`'s FIVE LAYOUT REFUSALS, THIS DOES NOT FAIL.** `Builder::state`/
/// `accept` is the one choke point every lowering function shares, so past a refusal this silently
/// returns the degenerate machine that choke point built before giving up: a halt-immediately machine
/// starting at `halt`. How many states depends on WHICH refusal fired. `MAX_SLOTS`, `MAX_MUL_INSTRS`,
/// `MAX_DIV_INSTRS` and the `code.len()` pre-check for `MAX_MACHINE_STATES` all run before the `pc`
/// loop, so a refusal from any of those four returns with as few as two states (`halt`, `overflow`) —
/// nothing else laid out. `MAX_FRAME_LOC` is checked AFTER that loop, which allocates one `pc` state
/// per instruction, so ITS refusal returns `code.len() + 2` states, itself capped at the ceiling —
/// the one length where the formula does not hold is `code.len() == MAX_MACHINE_STATES - 1`, where
/// the loop's last `state` call is refused and the count lands on `MAX_MACHINE_STATES` rather than
/// one past it. That count SCALES WITH THE PROGRAM, which makes it the most convincing fake
/// measurement of the five: more so than the fixed `MAX_MACHINE_STATES` a refusal caught only
/// mid-layout, by `Builder::state`/`accept`'s own ceiling check, produces. Read bare —
/// `.states.len()`, a state count printed in a report — any of these looks like a real measurement;
/// each is the refusal `lower_tm_guarded` was built to make visible, wearing the costume of a number.
///
/// Use `lower_tm_guarded` (or `lower_tm_mapped`, if the state map is also needed) when the caller
/// must know whether the layout was refused — which is every caller near the ceiling. This function
/// exists for callers that have already proven, out of band, that refusal cannot happen (a bound on
/// `prog` established elsewhere) and so have no use for the `Option`.
#[must_use]
pub fn lower_tm(prog: &Program, enc: &dyn Encoding) -> Machine {
    lower_tm_with(prog, enc, FrameMode::FullBank)
}

/// `lower_tm` with the `Call` frames `mode` asks for.
#[must_use]
pub fn lower_tm_with(prog: &Program, enc: &dyn Encoding, mode: FrameMode) -> Machine {
    lower_tm_all(prog, enc, mode, true).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::BinOp;
    use crate::desugar::desugar;
    use crate::parser::parse;
    use crate::tm::build::REG;
    use crate::tm::build::TAPES;
    use crate::tm::build::WORK;
    use crate::tm::encoding::{Binary, Unary};
    use crate::tm::lower_rxm::lower_rxm;
    use crate::tm::rxm::{Instr, Program, Reg};
    use crate::tm::sim::{Caps, DEFAULT_CAPS as CAPS, Status, simulate_final, simulate_trace};
    use crate::tm::test_fixtures::{arithmetic_program, branch_program, head_of_tail_program};

    /// `lower_tm_guarded` hands the overflow state back as an ARTIFACT (like `lower_tm_mapped`'s origin
    /// map), and it is billed to no instruction — it is scaffolding, allocated alongside `halt`.
    #[test]
    fn lower_tm_guarded_returns_the_overflow_state_as_scaffolding() {
        let (prog, ds) = parse("1 + 2 * 3");
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let core = desugar(&prog.unwrap());
        let program = lower_rxm(&core).expect("lowers");

        let (m, overflow) = lower_tm_guarded(&program, &Unary::default()).expect("small demo must not be refused");
        assert!(m.states[overflow as usize].rules.is_empty());
        assert!(!m.states[overflow as usize].accept);

        let (_, origins) = lower_tm_mapped(&program, &Unary::default()).expect("small demo must not be refused");
        assert_eq!(origins[overflow as usize], None, "the guard belongs to no single instruction");

        // The unguarded entry point is the same machine.
        assert_eq!(lower_tm(&program, &Unary::default()), m);
    }

    /// Run `src` on a bank `width` cells wide and report whether it halted in the overflow guard.
    fn halts_in_overflow(src: &str, width: usize) -> bool {
        use crate::tm::sim::simulate_final;
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let core = desugar(&prog.unwrap());
        let program = lower_rxm(&core).expect("lowers");
        let enc = Unary::at(width);
        let (m, overflow) = lower_tm_guarded(&program, &enc).expect("small demo must not be refused");
        let mut init = vec![Vec::new(); TAPES];
        init[REG] = enc.init_reg(n_slots_of(&program));
        let (_, final_state, status, _) = simulate_final(&m, &init, CAPS);
        status == Status::Halted && final_state == overflow
    }

    /// A COMPUTED value that does not fit is caught by `append_work_to_field`'s guard — the universal
    /// REG store, reached by `mov`, `arith`, `compare`, `pop_frame_restore`, `cons`, `head`/`tail`,
    /// `is_empty` and the box ops alike. Both operands here fit a 4-cell field; only the result does not.
    ///
    /// Both overflow shapes are pinned, because one rule is claimed to cover both and they arrive at the
    /// guard differently. `v > width` reaches the trailing `#` with WORK still holding marks; `v ==
    /// width` reaches it with WORK exactly exhausted — the documented `rewind_home` miscount, and the
    /// case a guard that also read WORK would silently miss.
    #[test]
    fn a_computed_value_that_does_not_fit_is_reported() {
        assert!(halts_in_overflow("let a: Nat = 3; a + 3", 4), "6 > 4: overflow with WORK still holding marks");
        assert!(halts_in_overflow("let a: Nat = 2; a + 2", 4), "4 == 4: no padding blank left, WORK exactly exhausted");
        // Sufficient width: no overflow.
        assert!(!halts_in_overflow("let a: Nat = 3; a + 3", 8));
        assert!(!halts_in_overflow("let a: Nat = 2; a + 2", 8));
    }

    /// The two cases from the design spec that NO correctness-based test can catch. At width 4 both
    /// corrupt the REG bank and still decode to the RIGHT answer: `3 - 5` destroys the last field's
    /// trailing `#` and still returns 0; `0 + 5` merges two 4-cell fields into one 9-cell run and still
    /// returns 5. The oversized value in both is the LITERAL 5, so this is the static guard's case, not
    /// the computed-store one. The assertion is on the OUTCOME precisely because the value and even the
    /// decode succeed.
    #[test]
    fn a_literal_corruption_that_still_decodes_right_is_reported() {
        assert!(halts_in_overflow("let a: Nat = 3; a - 5", 4), "the literal 5 does not fit a 4-cell field");
        assert!(halts_in_overflow("let a: Nat = 0; a + 5", 4), "the literal 5 does not fit a 4-cell field");
        assert!(!halts_in_overflow("let a: Nat = 3; a - 5", 8));
        assert!(!halts_in_overflow("let a: Nat = 0; a + 5", 8));
    }

    /// A literal too large for the field is known at BUILD time — `n` is a compile-time constant — so
    /// the guard is static: the instruction routes straight to the overflow state and emits no write
    /// chain at all. `41` is stored directly, so widths 4 through 32 must all report overflow.
    #[test]
    fn an_oversized_literal_is_rejected_statically() {
        for w in [4usize, 8, 16, 32] {
            assert!(halts_in_overflow("let x: Nat = 41; x", w), "41 must not fit a field of width {w}");
        }
        assert!(!halts_in_overflow("let x: Nat = 41; x", 64));
    }

    /// The static check uses the same STRICT bound as the runtime one: a literal exactly equal to the
    /// width does not fit either.
    #[test]
    fn a_literal_exactly_equal_to_the_width_is_rejected() {
        assert!(halts_in_overflow("let x: Nat = 8; x", 8));
        assert!(!halts_in_overflow("let x: Nat = 7; x", 8));
    }

    /// The guard fires on a value that reaches the REG bank through a path OTHER than arithmetic, so
    /// the claim "every REG store funnels through `append_work_to_field`" is tested rather than argued.
    /// `mov` (a `let` binding read back) and `cons` (a heap pointer written into a field) are the two
    /// most distinct such paths.
    #[test]
    fn the_guard_covers_non_arithmetic_reg_stores() {
        assert!(halts_in_overflow("let x: Nat = 3 + 3; x", 4), "mov of an oversized value");
        assert!(!halts_in_overflow("let x: Nat = 3 + 3; x", 8));
    }

    /// As `halts_in_overflow`, but for a higher-order program that must be defunctionalized first.
    fn halts_in_overflow_defunc(src: &str, width: usize) -> bool {
        use crate::tm::sim::simulate_final;
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let core = desugar(&prog.unwrap());
        let defunced = crate::tm::defunc::defunc(&core).expect("defuncs");
        let program = lower_rxm(&defunced).expect("lowers");
        let enc = Unary::at(width);
        let (m, overflow) = lower_tm_guarded(&program, &enc).expect("small demo must not be refused");
        let mut init = vec![Vec::new(); TAPES];
        init[REG] = enc.init_reg(n_slots_of(&program));
        let (_, final_state, status, _) = simulate_final(&m, &init, CAPS);
        status == Status::Halted && final_state == overflow
    }

    /// A mutable-capture program at too narrow a width IS reported — but by the REG guard, not the BOX
    /// one. Every value entering a box is copied out of a register field first (`box_op` and
    /// `box_set_op` both take their value from a `Slot`), so it has already passed the REG guard at the
    /// same width: **a BOX overflow is unreachable through any lowered program.** The BOX guards are
    /// therefore defensive, against a hand-built machine or a future gadget that writes a box field
    /// from somewhere other than a register, and they are tested where they can actually fire — at the
    /// gadget level, in `encoding/unary.rs`. This test pins the reachable half, and the comment records
    /// why it is not evidence about the BOX guard.
    #[test]
    fn a_boxing_program_at_too_narrow_a_width_is_reported() {
        let src = "let mut c: Nat = 0; fn ap(f, x) { f(x) } ap(|x| { c = c + x; c }, 5) + c";
        assert!(halts_in_overflow_defunc(src, 4), "5 does not fit a 4-cell field");
        assert!(!halts_in_overflow_defunc(src, 16));
    }

    /// Lower `prog`, run it, and decode field 0 (the `Rr` result) as a unary Nat.
    fn run_nat(prog: &Program) -> Option<u64> {
        let enc = Unary::default();
        let m = lower_tm(prog, &enc);
        assert!(m.validate().is_empty(), "invalid machine: {:?}", m.validate());
        let sm = SlotMap::of(prog);
        let mut init = vec![Vec::new(); TAPES];
        init[REG] = enc.init_reg(sm.n_slots());
        let (tapes, _, status, _) = simulate_final(&m, &init, CAPS);
        assert_eq!(status, Status::Halted, "machine did not halt");
        enc.decode_nat(&tapes[REG].snapshot().0, 0)
    }

    #[test]
    fn straight_line_arithmetic() {
        let prog = arithmetic_program();
        assert_eq!(run_nat(&prog), Some(20));
    }

    #[test]
    fn monus_and_mov() {
        // r0=3; r1=5; r2 = 3 - 5 = 0; rr = r2. Exercises Sub + Mov.
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 3),
                Instr::Li(Reg::Loc(1), 5),
                Instr::Bin(BinOp::Sub, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)),
                Instr::Mov(Reg::Rr, Reg::Loc(2)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        assert_eq!(run_nat(&prog), Some(0));
    }

    #[test]
    fn slot_map_layout() {
        let prog = Program {
            code: vec![Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Arg(1)), Instr::Halt],
            labels: vec![],
        };
        let sm = SlotMap::of(&prog);
        assert_eq!(sm.slot(Reg::Rr), 0);
        assert_eq!(sm.slot(Reg::Loc(0)), 1);
        // n_loc = 1 (Loc(0)), so Arg(1) sits at 1 + 1 + 1 = 3; n_slots = 1 + 1 + 2 = 4.
        assert_eq!(sm.slot(Reg::Arg(1)), 3);
        assert_eq!(sm.n_slots(), 4);
    }

    #[test]
    fn jz_and_jmp_branch() {
        let prog = branch_program();
        assert_eq!(run_nat(&prog), Some(20));
    }

    #[test]
    fn while_loop_counts_down() {
        // n=3; acc=0; while n>0 { acc=acc+1; n=n-1 }; rr=acc == 3.
        // r0=n, r1=acc, r2=cond, r3=one.
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 3),                                     // 0: n = 3
                Instr::Li(Reg::Loc(1), 0),                                     // 1: acc = 0
                Instr::Li(Reg::Loc(3), 0),                                     // 2: zero (for the compare)
                Instr::Bin(BinOp::Gt, Reg::Loc(2), Reg::Loc(0), Reg::Loc(3)),  // 3: cond = n > 0   (top:)
                Instr::Jz(Reg::Loc(2), "done".to_string()),                    // 4: if !cond -> done
                Instr::Li(Reg::Loc(4), 1),                                     // 5: one = 1
                Instr::Bin(BinOp::Add, Reg::Loc(1), Reg::Loc(1), Reg::Loc(4)), // 6: acc = acc + 1
                Instr::Bin(BinOp::Sub, Reg::Loc(0), Reg::Loc(0), Reg::Loc(4)), // 7: n = n - 1
                Instr::Jmp("top".to_string()),                                 // 8: -> top
                Instr::Mov(Reg::Rr, Reg::Loc(1)),                              // 9: rr = acc   (done:)
                Instr::Halt,                                                   // 10
            ],
            labels: vec![("top".to_string(), 3), ("done".to_string(), 9)],
        };
        assert_eq!(run_nat(&prog), Some(3));
    }

    #[test]
    fn lower_tm_is_total_on_an_absurd_register_index() {
        // A hand-built Program with a huge register index must not panic or abort during lowering;
        // it routes to a degenerate halt machine (real `lower_rxm` never emits such indices).
        let prog = Program { code: vec![Instr::Li(Reg::Loc(u32::MAX), 1), Instr::Halt], labels: vec![] };
        let m = lower_tm(&prog, &Unary::default());
        assert!(m.validate().is_empty(), "degenerate machine must be valid: {:?}", m.validate());
        // And it simulates to a halt (does not hang / panic).
        let (_tapes, _, status, _) = simulate_final(&m, &vec![Vec::new(); TAPES], CAPS);
        assert_eq!(status, Status::Halted);
    }

    #[test]
    fn recursive_sum_through_the_tm() {
        // sum(n) = if n==0 {0} else { n + sum(n-1) };  sum(5) == 15.
        // Identical to rxm.rs's recursive_call_preserves_locals_across_the_call.
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Arg(0), 5),
                Instr::Call("sum".to_string()),
                Instr::Halt,
                // sum:
                Instr::Mov(Reg::Loc(0), Reg::Arg(0)), // r0 = n
                Instr::Li(Reg::Loc(1), 0),
                Instr::Bin(BinOp::Eq, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)),
                Instr::Jz(Reg::Loc(2), "rec".to_string()),
                Instr::Li(Reg::Rr, 0),
                Instr::Ret,
                // rec:
                Instr::Li(Reg::Loc(3), 1),
                Instr::Bin(BinOp::Sub, Reg::Arg(0), Reg::Loc(0), Reg::Loc(3)), // a0 = n-1
                Instr::Call("sum".to_string()),                                // rr = sum(n-1)
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Rr),         // n + sum(n-1)
                Instr::Ret,
            ],
            labels: vec![("sum".to_string(), 3), ("rec".to_string(), 9)],
        };
        assert_eq!(run_nat(&prog), Some(15));
    }

    #[test]
    fn two_distinct_call_sites_dispatch_correctly() {
        // f(x) = x + 1;  result = f(2) + f(10) == 3 + 11 == 14. Two call sites must each resume correctly.
        // r0 staging, a0 arg; the two calls have ordinals 0 and 1 -> tags 0 and 1.
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Arg(0), 2),
                Instr::Call("f".to_string()),     // site 0 -> resume at idx 2
                Instr::Mov(Reg::Loc(0), Reg::Rr), // r0 = f(2) = 3
                Instr::Li(Reg::Arg(0), 10),
                Instr::Call("f".to_string()), // site 1 -> resume at idx 5
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Rr), // 3 + 11
                Instr::Halt,
                // f:
                Instr::Mov(Reg::Loc(1), Reg::Arg(0)), // note: distinct local from caller's r0
                Instr::Li(Reg::Loc(2), 1),
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(1), Reg::Loc(2)),
                Instr::Ret,
            ],
            labels: vec![("f".to_string(), 7)],
        };
        assert_eq!(run_nat(&prog), Some(14));
    }

    #[test]
    fn no_call_program_does_not_build_frame_gadgets() {
        // A no-Call/no-Ret program with a large local count must NOT build the O(n_loc^2) Ret handler.
        let prog = Program { code: vec![Instr::Li(Reg::Loc(2_000), 1), Instr::Halt], labels: vec![] };
        let m = lower_tm(&prog, &Unary::default());
        assert!(m.validate().is_empty(), "{:?}", m.validate());
        // One Li gadget seeking slot 2000 is O(2000); a quadratic Ret handler would be ~O(2000^2)=4M.
        assert!(m.states.len() < 50_000, "no-Call program must not build frame gadgets; got {}", m.states.len());
    }

    #[test]
    fn is_empty_of_nil_and_of_cons() {
        // is_empty(nil) == 1 ; and is_empty(cons(1,nil)) == 0.
        let nil_prog = Program {
            code: vec![Instr::Nil(Reg::Loc(0)), Instr::IsEmpty(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        };
        assert_eq!(run_nat(&nil_prog), Some(1));

        let cons_prog = Program {
            code: vec![
                Instr::Nil(Reg::Loc(0)),
                Instr::Li(Reg::Loc(1), 1),
                Instr::Cons(Reg::Loc(2), Reg::Loc(1), Reg::Loc(0)), // cons(1, nil)
                Instr::IsEmpty(Reg::Rr, Reg::Loc(2)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        assert_eq!(run_nat(&cons_prog), Some(0));
    }

    #[test]
    fn head_tail_deref_reads_a_nested_element() {
        let prog = head_of_tail_program();
        assert_eq!(run_nat(&prog), Some(2));
    }

    #[test]
    fn head_tail_faults_spin_to_a_cap() {
        // head(nil), tail(nil), and a dangling pointer have no runtime value: the reference faults
        // (RunError::Runtime), λ's nil-branch is Ω (no normal form). The TM matches by DIVERGING — the
        // deref's fault state spins, so under any cap the machine hits it (HitCap), never Ran. This is
        // what lets the three-way oracle treat all three "no value" outcomes alike.
        // A small cap keeps the test fast (the spin has no fixed point; sim runs it to the step cap).
        fn hits_cap(prog: &Program) -> bool {
            let m = lower_tm(prog, &Unary::default());
            assert!(m.validate().is_empty(), "{:?}", m.validate());
            let sm = SlotMap::of(prog);
            let mut init = vec![Vec::new(); TAPES];
            init[REG] = Unary::default().init_reg(sm.n_slots());
            matches!(simulate_final(&m, &init, Caps { steps: 10_000, cells: 10_000 }).2, Status::HitCap)
        }
        // head(nil) / tail(nil): pointer 0.
        assert!(hits_cap(&Program {
            code: vec![Instr::Nil(Reg::Loc(0)), Instr::Head(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        }));
        assert!(hits_cap(&Program {
            code: vec![Instr::Nil(Reg::Loc(0)), Instr::Tail(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        }));
        // Dangling: pointer 5 into an empty heap.
        assert!(hits_cap(&Program {
            code: vec![Instr::Li(Reg::Loc(0), 5), Instr::Head(Reg::Rr, Reg::Loc(0)), Instr::Halt],
            labels: vec![],
        }));
    }

    #[test]
    fn call_program_with_absurd_local_count_routes_to_degenerate_halt() {
        // A Call-containing program with n_loc beyond MAX_FRAME_LOC must route to a degenerate halt,
        // not build an O(n_loc^2) machine. (Real programs use « MAX_FRAME_LOC.)
        let prog = Program {
            code: vec![
                Instr::Li(Reg::Loc(5_000), 1), // forces n_loc = 5001 > MAX_FRAME_LOC
                Instr::Call("f".to_string()),
                Instr::Halt,
                Instr::Ret, // f:
            ],
            labels: vec![("f".to_string(), 3)],
        };
        let m = lower_tm(&prog, &Unary::default());
        assert!(m.validate().is_empty(), "{:?}", m.validate());
        assert!(m.states.len() < 10_000, "must not build an O(n_loc^2) machine; got {}", m.states.len());
    }

    /// A chain of `n` `Mul`s: `Loc(0)=2; Loc(1)=2; Loc(2)=Loc(1)*Loc(1); Loc(3)=Loc(2)*Loc(1); ...`,
    /// built directly rather than through the front end so the test does not depend on the
    /// parser/desugarer's own instruction count.
    fn mul_chain(n: u32) -> Program {
        let mut code = vec![Instr::Li(Reg::Loc(0), 2), Instr::Li(Reg::Loc(1), 2)];
        for i in 0..n {
            code.push(Instr::Bin(BinOp::Mul, Reg::Loc(i + 2), Reg::Loc(i + 1), Reg::Loc(1)));
        }
        code.push(Instr::Halt);
        Program { code, labels: vec![] }
    }

    #[test]
    fn program_with_too_many_muls_routes_to_degenerate_halt() {
        // One MORE than MAX_MUL_INSTRS must route to a degenerate halt under EITHER encoding — not
        // build the O(width^2)-per-`Mul` machine (on the order of hundreds of thousands of states
        // under `Binary` at the bound itself — see `MAX_MUL_INSTRS`'s doc). The guard is
        // unconditional on encoding, so both must degenerate.
        let prog = mul_chain(MAX_MUL_INSTRS + 1);
        for m in [lower_tm(&prog, &Unary::default()), lower_tm(&prog, &Binary::default())] {
            assert!(m.validate().is_empty(), "{:?}", m.validate());
            assert!(m.states.len() < 10_000, "must route to a degenerate halt; got {}", m.states.len());
            let (_tapes, _, status, _) = simulate_final(&m, &vec![Vec::new(); TAPES], CAPS);
            assert_eq!(status, Status::Halted);
        }
    }

    #[test]
    fn at_the_mul_bound_the_machine_still_builds() {
        // Exactly MAX_MUL_INSTRS `Mul`s must still lower to a genuine (non-degenerate) machine: the
        // guard's boundary must not clip a program sitting exactly at the bound.
        let prog = mul_chain(MAX_MUL_INSTRS);
        for m in [lower_tm(&prog, &Unary::default()), lower_tm(&prog, &Binary::default())] {
            assert!(m.validate().is_empty(), "{:?}", m.validate());
            assert!(m.states.len() > 100, "the boundary case must build a real machine, got {} states", m.states.len());
        }
    }

    /// `n` divisions alternating `Div` and `Mod`, in `mul_chain`'s shape, so the bound is seen to count
    /// both together.
    fn div_chain(n: u32) -> Program {
        let mut code = vec![Instr::Li(Reg::Loc(0), 7), Instr::Li(Reg::Loc(1), 2)];
        for i in 0..n {
            let op = if i % 2 == 0 { BinOp::Div } else { BinOp::Mod };
            code.push(Instr::Bin(op, Reg::Loc(i + 2), Reg::Loc(i + 1), Reg::Loc(1)));
        }
        code.push(Instr::Halt);
        Program { code, labels: vec![] }
    }

    #[test]
    fn program_with_too_many_divs_routes_to_degenerate_halt() {
        use crate::tm::sim::simulate_final;
        // One past MAX_DIV_INSTRS routes to a degenerate halt under EITHER encoding, as one past
        // MAX_MUL_INSTRS does: the guard does not ask which encoding will run the machine.
        let prog = div_chain(MAX_DIV_INSTRS + 1);
        for m in [lower_tm(&prog, &Unary::default()), lower_tm(&prog, &Binary::default())] {
            assert!(m.validate().is_empty(), "{:?}", m.validate());
            assert!(m.states.len() < 10_000, "must route to a degenerate halt; got {}", m.states.len());
            let (_tapes, _, status, _) = simulate_final(&m, &vec![Vec::new(); TAPES], CAPS);
            assert_eq!(status, Status::Halted);
        }
    }

    #[test]
    fn at_the_div_bound_the_machine_still_builds() {
        // Exactly MAX_DIV_INSTRS divisions lower to a genuine machine, under the state ceiling at the
        // 64-cell width too (the bound is set by `Div`s alone, the larger gadget, so this mix is under it).
        let prog = div_chain(MAX_DIV_INSTRS);
        for m in [lower_tm(&prog, &Unary::default()), lower_tm(&prog, &Binary::default())] {
            assert!(m.validate().is_empty(), "{:?}", m.validate());
            assert!(m.states.len() > 100, "the boundary case must build a real machine, got {} states", m.states.len());
        }
        assert!(lower_tm_guarded(&prog, &Binary::default()).is_some(), "under the state ceiling at width 64");
    }

    #[test]
    fn tm_step_count_goldens() {
        // The exact number of TM steps a small program takes — a regression guard on gadget step cost and
        // a demonstration of the unary tape's cost. Deterministic (the TM has no nondeterminism). If a
        // gadget's step cost changes, re-capture the numbers below (a deliberate re-bless).
        fn steps(src: &str) -> usize {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "parse errors: {ds:?}");
            let core = desugar(&prog.unwrap());
            let program = lower_rxm(&core).expect("lowers");
            let m = lower_tm(&program, &Unary::default());
            let sm = SlotMap::of(&program);
            let mut init = vec![Vec::new(); TAPES];
            init[REG] = Unary::default().init_reg(sm.n_slots());
            let trace = simulate_trace(&m, &init, CAPS);
            assert_eq!(trace.status, crate::tm::sim::Status::Halted, "demo must halt: {src}");
            trace.steps.len()
        }
        // CAPTURE the actual counts (run once, paste the real numbers). Keep the demos SMALL so the trace
        // stays cheap — avoid step-heavy recursion.
        assert_eq!(steps("let a: Nat = 1; a + 2 * 3"), 8090);
        assert_eq!(steps("let a: Nat = 2; if a > 1 { 10 } else { 20 }"), 3398);
        assert_eq!(steps("head(cons(7, nil))"), 2419);
    }

    #[test]
    fn tm_step_count_golden_higher_order() {
        // Mirrors `tm_step_count_goldens` above, but for a demo that is higher-order and so must run
        // through `defunc` before `lower_rxm`. Pins the TM step cost of the defunctionalized
        // dispatch path (a HEAP closure `cons(tag, env)`, an `$apply1` dispatcher call per list element,
        // plus the existing list/recursion gadget costs) as a regression guard, same discipline as the
        // first-order goldens above. Keep the list SMALL (2 elements) so the trace stays cheap.
        fn steps(src: &str) -> usize {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "parse errors: {ds:?}");
            let core = desugar(&prog.unwrap());
            let defunced = crate::tm::defunc::defunc(&core).expect("defunc succeeds");
            let program = lower_rxm(&defunced).expect("defunc'd core lowers first-order");
            let m = lower_tm(&program, &Unary::default());
            let sm = SlotMap::of(&program);
            let mut init = vec![Vec::new(); TAPES];
            init[REG] = Unary::default().init_reg(sm.n_slots());
            let trace = simulate_trace(&m, &init, CAPS);
            assert_eq!(trace.status, crate::tm::sim::Status::Halted, "demo must halt: {src}");
            trace.steps.len()
        }
        assert_eq!(
            steps(
                "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } \
                 fn add1(x: Nat) { x + 1 } [1, 2].map(add1)"
            ),
            239_971
        );
    }

    #[test]
    fn tm_step_count_goldens_binary() {
        // The base-2 counterpart of `tm_step_count_goldens`, above: the SAME three programs at
        // `Binary::default()` — also a 64-cell field, so this is a same-width, cross-encoding
        // comparison rather than a same-program-narrower-bank one (see `width_report.rs`'s Section D /
        // `step_survey.rs`'s Part D for the auto-fit comparison). `init[WORK]` matters here in a way it
        // never did for the unary goldens above: `Binary::init_work()` is a real fixed-width scratch
        // field, not the empty vector `Unary::init_work()` returns.
        fn steps(src: &str) -> usize {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "parse errors: {ds:?}");
            let core = desugar(&prog.unwrap());
            let program = lower_rxm(&core).expect("lowers");
            let m = lower_tm(&program, &Binary::default());
            let sm = SlotMap::of(&program);
            let mut init = vec![Vec::new(); TAPES];
            init[REG] = Binary::default().init_reg(sm.n_slots());
            init[WORK] = Binary::default().init_work();
            let trace = simulate_trace(&m, &init, CAPS);
            assert_eq!(trace.status, crate::tm::sim::Status::Halted, "demo must halt: {src}");
            trace.steps.len()
        }
        // As with the unary goldens above, a gadget-cost re-bless moves these too, deliberately.
        assert_eq!(steps("let a: Nat = 1; a + 2 * 3"), 68408);
        assert_eq!(steps("let a: Nat = 2; if a > 1 { 10 } else { 20 }"), 3930);
        assert_eq!(steps("head(cons(7, nil))"), 3949);
    }

    #[test]
    fn tm_step_count_golden_higher_order_binary() {
        // The base-2 counterpart of `tm_step_count_golden_higher_order`, above: same demo, same defunc
        // retry, `Binary::default()` in place of `Unary::default()`.
        fn steps(src: &str) -> usize {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "parse errors: {ds:?}");
            let core = desugar(&prog.unwrap());
            let defunced = crate::tm::defunc::defunc(&core).expect("defunc succeeds");
            let program = lower_rxm(&defunced).expect("defunc'd core lowers first-order");
            let m = lower_tm(&program, &Binary::default());
            let sm = SlotMap::of(&program);
            let mut init = vec![Vec::new(); TAPES];
            init[REG] = Binary::default().init_reg(sm.n_slots());
            init[WORK] = Binary::default().init_work();
            let trace = simulate_trace(&m, &init, CAPS);
            assert_eq!(trace.status, crate::tm::sim::Status::Halted, "demo must halt: {src}");
            trace.steps.len()
        }
        assert_eq!(
            steps(
                "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } \
                 fn add1(x: Nat) { x + 1 } [1, 2].map(add1)"
            ),
            298_214
        );
    }

    #[test]
    fn box_program_runs_end_to_end_on_the_tm() {
        use crate::core::{Core, NodeGen};
        use crate::tm::{TM_DEFAULT_CAPS, TmRun, Unary, decode_tape_reason, run_tm_fitted};
        // let h = $box(1) in { $box_set(h, 6); $box_get(h) } ==> 6 on the TM
        let mut g = NodeGen::default();
        let ap = |g: &mut NodeGen, n: &str, a: Vec<Core>| {
            Core::Apply(g.fresh(), Box::new(Core::Var(g.fresh(), n.into())), a)
        };
        // Hoist each `vec![...]`'s `g.fresh()` args into `let` bindings before the `ap(&mut g, ...)`
        // call: passing `&mut g` as `ap`'s first argument while a `vec![Core::Nat(g.fresh(), ..), ..]`
        // literal in a later argument also needs `&mut g` is two concurrent mutable borrows of `g`.
        // The hoist only reorders `NodeId`s; it has no semantic effect.
        let one = Core::Nat(g.fresh(), 1);
        let boxed = ap(&mut g, "$box", vec![one]);
        let h_ref_1 = Core::Var(g.fresh(), "h".into());
        let six = Core::Nat(g.fresh(), 6);
        let set = ap(&mut g, "$box_set", vec![h_ref_1, six]);
        let h_ref_2 = Core::Var(g.fresh(), "h".into());
        let get = ap(&mut g, "$box_get", vec![h_ref_2]);
        let body = Core::Seq(g.fresh(), Box::new(set), Box::new(get));
        let prog =
            Core::Let { id: g.fresh(), name: "h".into(), mutable: false, value: Box::new(boxed), body: Box::new(body) };
        let expected = crate::interp::eval(&prog).unwrap();
        assert_eq!(expected, crate::value::Value::Nat(6));
        match run_tm_fitted(&prog, &Unary::default(), TM_DEFAULT_CAPS).0 {
            TmRun::Ran { tapes } => {
                assert_eq!(decode_tape_reason(&tapes, &expected, &Unary::default()).ok(), Some(expected))
            }
            other => panic!("box program did not run on TM: {other:?}"),
        }
    }

    #[test]
    fn every_state_maps_to_the_instruction_that_built_it_or_to_scaffolding() {
        let core = desugar(&parse("fn sum(n){ if n==0 {0} else { n + sum(n-1) } } sum(3)").0.unwrap());
        let prog = lower_rxm(&core).expect("lowers");
        let (m, state_origins) = lower_tm_mapped(&prog, &Unary::default()).expect("small demo must not be refused");
        assert_eq!(state_origins.len(), m.states.len(), "state origins must be parallel to states");
        for (s, origin) in state_origins.iter().enumerate() {
            if let Some(idx) = origin {
                assert!(*idx < prog.code.len(), "state {s} maps to instruction {idx}, out of range");
            }
        }
        // Non-vacuity: a real program must attribute the bulk of its states to instructions, not to
        // scaffolding. Without this the test would pass against an all-`None` map.
        let attributed = state_origins.iter().filter(|o| o.is_some()).count();
        assert!(
            attributed * 2 > m.states.len(),
            "most states should belong to an instruction, got {attributed}/{}",
            m.states.len()
        );
    }

    /// Every instruction's ENTRY state (`pc{i}` — the state the machine occupies when instruction
    /// `i` begins) must bill instruction `i`, never scaffolding.
    ///
    /// Pinned separately from the non-vacuity check above, which it does NOT subsume: that check
    /// would still pass with every entry state regressed to `None`. That regression is the dangerous
    /// kind — a systematic, one-directional bias that understates EVERY construct's cost and
    /// correspondingly inflates the scaffolding bucket, silently corrupting the very "cost the user
    /// wrote" vs "cost the machinery added" split this map exists to inform, while still looking
    /// entirely plausible in a report. So it gets an assertion that bites on it specifically
    /// rather than one that merely tolerates it.
    #[test]
    fn each_instructions_entry_state_bills_that_instruction() {
        let core = desugar(&parse("fn sum(n){ if n==0 {0} else { n + sum(n-1) } } sum(3)").0.unwrap());
        let prog = lower_rxm(&core).expect("lowers");
        let (m, state_origins) = lower_tm_mapped(&prog, &Unary::default()).expect("small demo must not be refused");
        for i in 0..prog.code.len() {
            let name = format!("pc{i}");
            let entries: Vec<usize> =
                m.states.iter().enumerate().filter(|(_, s)| s.name == name).map(|(s, _)| s).collect();
            assert_eq!(entries.len(), 1, "expected exactly one entry state named `{name}`, found {entries:?}");
            assert_eq!(
                state_origins[entries[0]],
                Some(i),
                "instruction {i}'s entry state `{name}` must bill instruction {i}, not scaffolding"
            );
        }
        // The machine begins by executing instruction 0, so its start state bills instruction 0.
        assert_eq!(state_origins[m.start as usize], Some(0), "the start state must bill instruction 0");
    }

    #[test]
    fn box_get_of_null_handle_spins_to_a_cap() {
        use crate::core::{Core, NodeGen};
        use crate::tm::{TmCaps, TmRun, Unary, run_tm_fitted};
        // $box_get(0) — a null handle. Mirrors head_tail_faults_spin_to_a_cap.
        let mut g = NodeGen::default();
        let get =
            Core::Apply(g.fresh(), Box::new(Core::Var(g.fresh(), "$box_get".into())), vec![Core::Nat(g.fresh(), 0)]);
        assert!(matches!(
            run_tm_fitted(&get, &Unary::default(), TmCaps { steps: 50_000, cells: 50_000 }).0,
            TmRun::HitCap
        ));
    }

    // ---- Live-`Loc` frames (`FrameMode::LiveLocs`) ----

    /// Run `prog` lowered under `mode` at `enc`'s width: the status, the decoded `Rr`, and whether
    /// STACK still holds a mark.
    fn run_in(prog: &Program, enc: &dyn Encoding, mode: FrameMode) -> (Status, Option<u64>, bool) {
        use crate::tm::build::STACK;
        let m = lower_tm_with(prog, enc, mode);
        assert!(m.validate().is_empty(), "invalid machine: {:?}", m.validate());
        let mut init = vec![Vec::new(); TAPES];
        init[REG] = enc.init_reg(n_slots_of(prog));
        init[WORK] = enc.init_work();
        let (tapes, _, status, _) = simulate_final(&m, &init, CAPS);
        let stacked = tapes[STACK].snapshot().0.iter().any(|&c| c != crate::tm::machine::BLANK);
        (status, enc.decode_nat(&tapes[REG].snapshot().0, 0), stacked)
    }

    /// `src`'s optimized program, as `--optimize` lowers it.
    fn optimized(language: crate::language::Language, src: &str) -> Program {
        let (prog, ds) = language.parse(src, crate::language::ParseFor::Run);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        crate::tm::lower_program_mapped_as(&desugar(&prog.unwrap()), crate::tm::RxmForm::Optimized)
            .expect("lowers")
            .program
    }

    /// A program liveness declines lowers to the full-bank machine, so it still runs and still agrees.
    ///
    /// The second program is the one the entry check exists for: `g` reads `r0` without writing it,
    /// so `call g` reads `r0` though a `Call` uses only `Arg`s, and a frame for `call f` that trusted
    /// liveness would save nothing and hand `g` the `1` that `f` left behind instead of `7`.
    #[test]
    fn live_loc_frames_fall_back_on_malformed_programs() {
        use crate::tm::symbolic::{self, RegTapes, SymbolicRun, resolve_reg_tapes, run_symbolic_program_with};
        use crate::tm::{OptConfig, OptPass, TM_DEFAULT_CAPS};
        use Instr::{Call, Halt, Li, Mov, Ret};
        let mut live_frames = OptConfig::default();
        live_frames.enable(OptPass::LiveFrames);
        // The symbolic machine falls back too, on a tape per register and on one shared tape.
        let symbolic_falls_back = |prog: &Program| {
            for reg_tapes in [resolve_reg_tapes(prog, live_frames, RegTapes::Auto).expect("`Auto` resolves"), 1] {
                let live = symbolic::lower_with(prog, reg_tapes, FrameMode::LiveLocs);
                assert!(live.is_some(), "at {reg_tapes}: {:?}", prog.labels);
                assert!(live == symbolic::lower(prog, reg_tapes), "at {reg_tapes}: {:?}", prog.labels);
            }
        };
        let (rr, r0) = (Reg::Rr, Reg::Loc(0));
        let reads_callers_loc =
            Program { code: vec![Li(r0, 7), Call("f".into()), Halt, Mov(rr, r0), Ret], labels: vec![("f".into(), 3)] };
        let reads_a_restored_loc = Program {
            code: vec![Li(r0, 7), Call("f".into()), Call("g".into()), Halt, Li(r0, 1), Ret, Mov(rr, r0), Ret],
            labels: vec![("f".into(), 4), ("g".into(), 6)],
        };
        for prog in [&reads_callers_loc, &reads_a_restored_loc] {
            for enc in [&Unary::default() as &dyn Encoding, &Binary::default()] {
                assert_eq!(run_in(prog, enc, FrameMode::LiveLocs), (Status::Halted, Some(7), false), "{prog:?}");
                assert_eq!(lower_tm_with(prog, enc, FrameMode::LiveLocs), lower_tm(prog, enc), "{prog:?}");
            }
            symbolic_falls_back(prog);
            for reg_tapes in [RegTapes::Auto, RegTapes::Count(1)] {
                let run = run_symbolic_program_with(prog, live_frames, reg_tapes, TM_DEFAULT_CAPS);
                assert!(
                    matches!(&run, Ok(SymbolicRun::Ran { outcome, .. }) if outcome.result == 7),
                    "{run:?}: {prog:?}"
                );
            }
            assert_eq!(cleanup::live_locs_at_calls(prog), None, "liveness must decline {prog:?}");
        }

        // The shapes `cleanup` leaves alone, each lowered under live-`Loc` frames without a panic and
        // to the very machine full-bank frames build.
        let dead = || Li(Reg::Loc(9), 9);
        let past = |n: usize| {
            let mut code = vec![Li(rr, 1)];
            code.extend(std::iter::repeat_n(dead(), n - 2));
            code.push(Halt);
            Program { code, labels: vec![] }
        };
        let program = |code: Vec<Instr>, labels: &[(&str, usize)]| Program {
            code,
            labels: labels.iter().map(|(l, i)| ((*l).to_owned(), *i)).collect(),
        };
        let cases = [
            program(vec![dead(), Call("f".into()), Halt, Ret], &[("f", 9)]),
            program(vec![Li(Reg::Loc(1), 1), Call("f".into()), Halt, Ret], &[("f", 3), ("f", 3)]),
            program(vec![Call("f".into()), Halt, Li(Reg::Loc(1_000_000), 1), Ret], &[("f", 2)]),
            program(vec![Li(Reg::Loc(1), 1), Call("f".into()), Mov(rr, Reg::Loc(1)), Halt, Li(rr, 1)], &[("f", 4)]),
            program(
                vec![Li(Reg::Loc(1), 1), Call("f".into()), Call("g".into()), Mov(rr, Reg::Loc(1)), Halt, dead(), Ret],
                &[("f", 5), ("g", 6)],
            ),
            program(vec![Li(Reg::Loc(1), 1), Call("f".into()), Mov(rr, Reg::Loc(1)), Halt, Halt], &[("f", 4)]),
            program(
                vec![Li(Reg::Loc(1), 1), Call("f".into()), Mov(rr, Reg::Loc(1)), Halt, Mov(rr, Reg::Loc(3)), Ret],
                &[("f", 4)],
            ),
            past(cleanup::MAX_CLEANUP_INSTRS + 1),
        ];
        for prog in &cases {
            assert_eq!(cleanup::live_locs_at_calls(prog), None, "liveness must decline {:?}", prog.labels);
            for enc in [&Unary::default() as &dyn Encoding, &Binary::default()] {
                assert_eq!(lower_tm_with(prog, enc, FrameMode::LiveLocs), lower_tm(prog, enc), "{:?}", prog.labels);
            }
            symbolic_falls_back(prog);
        }
    }

    /// A program whose per-site restores pass `MAX_MACHINE_STATES`, where the one shared restore
    /// fits, is built with full-bank frames rather than refused.
    ///
    /// Four call sites that each keep all but one of `locs` locals: full-bank frames build four saves
    /// and one restore, live-`Loc` frames four saves and four restores. At 300 locals both fit and the
    /// machines differ; at 340 only full-bank frames fit, so live-`Loc` frames come back as them.
    #[test]
    fn live_loc_frames_fallback_on_state_ceiling() {
        let calls_keeping_all_but_one = |locs: u32| {
            let mut code: Vec<Instr> = (0..locs).map(|k| Instr::Li(Reg::Loc(k), 1)).collect();
            code.extend(std::iter::repeat_n(Instr::Call("f".into()), 4));
            // Every local but the last is read after the calls, so no frame saves the whole bank.
            code.extend((1..locs - 1).map(|k| Instr::Bin(BinOp::Add, Reg::Loc(0), Reg::Loc(0), Reg::Loc(k))));
            code.extend([Instr::Mov(Reg::Rr, Reg::Loc(0)), Instr::Halt, Instr::Li(Reg::Rr, 0), Instr::Ret]);
            let f = code.len() - 2;
            let prog = Program { code, labels: vec![("f".into(), f)] };
            let live = cleanup::live_locs_at_calls(&prog).expect("liveness takes the program");
            assert!(live.iter().all(|locs_at| locs_at.len() == locs as usize - 1), "{locs} locals");
            prog
        };
        let enc = Unary::default();

        let fits = calls_keeping_all_but_one(300);
        let live = lower_tm_guarded_with(&fits, &enc, FrameMode::LiveLocs).expect("fits under the ceiling");
        assert_ne!(Some(&live), lower_tm_guarded(&fits, &enc).as_ref(), "at 300 locals the frames are live-`Loc`");

        let over = calls_keeping_all_but_one(340);
        let full = lower_tm_guarded(&over, &enc).expect("full-bank frames fit under the ceiling");
        assert_eq!(lower_tm_guarded_with(&over, &enc, FrameMode::LiveLocs), Some(full));
    }

    /// What live-`Loc` frames make three optimized programs cost on each encoding at its fitted
    /// width and on the symbolic machine, against full-bank frames on the same program: a move here is a
    /// change in what they do.
    #[test]
    fn live_loc_frame_step_goldens() {
        use crate::language::Language;
        use crate::tm::symbolic::{RegTapes, SymbolicRun, run_symbolic_program_with};
        use crate::tm::{
            EncodingKind, OptConfig, OptLevel, RxmForm, TM_DEFAULT_CAPS, run_tm_described_program,
            run_tm_described_program_as,
        };
        let map_fold =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples/map-fold.rxml"))
                .unwrap();
        // Steps as [full-bank unary, live unary, full-bank binary, live binary, full-bank symbolic, live
        // symbolic]. The last program's `f` is recursive, so `inline` keeps its calls; its 234 does not fit
        // the widest unary field, so its unary pair counts two overflowing runs.
        let cases = [
            (Language::Ml, map_fold.as_str(), [89752, 68464, 27941, 20114, 301, 239]),
            (
                Language::Redextape,
                "fn fib(n: Nat) { if n <= 1 { n } else { fib(n - 1) + fib(n - 2) } } fib(7)",
                [117_708, 83069, 46791, 32598, 841, 593],
            ),
            (
                Language::Redextape,
                "fn f(x: Nat) { if x > 9 { f(x - 1) } else { x + 1 } } \
                 let a = f(1); let b = f(2); let c = f(3); a * 100 + b * 10 + c",
                [26159, 17901, 8007, 6188, 68, 50],
            ),
        ];
        let mut got = Vec::new();
        for (language, src, _) in &cases {
            let (ast, _) = language.parse(src, crate::language::ParseFor::Run);
            let ty = crate::typeck::result_type(&ast.unwrap()).unwrap();
            let prog = optimized(*language, src);
            let mut row = [0; 6];
            for (j, kind) in [EncodingKind::Unary, EncodingKind::Binary].into_iter().enumerate() {
                let full = run_tm_described_program(&prog, kind, ty.clone(), TM_DEFAULT_CAPS).unwrap();
                let live =
                    run_tm_described_program_as(&prog, RxmForm::Optimized, kind, ty.clone(), TM_DEFAULT_CAPS).unwrap();
                assert_eq!(live.header.width, full.header.width, "{src}");
                let ran = |run: &crate::tm::TmRun| matches!(run, crate::tm::TmRun::Ran { .. });
                let overflows = kind == EncodingKind::Unary && src.contains("a * 100");
                assert_eq!((ran(&full.run), ran(&live.run)), (!overflows, !overflows), "{src} on {kind:?}");
                assert!(
                    live.steps < full.steps,
                    "{src} on {kind:?}: {} live against {} full-bank",
                    live.steps,
                    full.steps
                );
                row[2 * j] = full.steps;
                row[2 * j + 1] = live.steps;
            }
            let symbolic = |level| {
                let run =
                    run_symbolic_program_with(&prog, OptConfig::for_level(level), RegTapes::Auto, TM_DEFAULT_CAPS);
                let Ok(SymbolicRun::Ran { steps, .. }) = run else { panic!("{src} on symbolic: {run:?}") };
                steps
            };
            (row[4], row[5]) = (symbolic(OptLevel::O0), symbolic(OptLevel::O2));
            assert!(row[5] < row[4], "{src} on symbolic: {} live against {} full-bank", row[5], row[4]);
            got.push(row);
        }
        let want: Vec<[u64; 6]> = cases.iter().map(|case| case.2).collect();
        assert_eq!(got, want);
    }

    /// Live-`Loc` frames bill the `Call` side to its instruction and the shared `Ret` side, its
    /// empty-stack check, dispatch and every per-site restore, to scaffolding: a `ret` is its entry alone.
    #[test]
    fn live_loc_frames_bill_ret_restores_to_scaffolding() {
        use crate::tm::symbolic::{self, RegTapes, resolve_reg_tapes};
        use crate::tm::{OptConfig, OptLevel};
        let prog = optimized(
            crate::language::Language::Redextape,
            "fn leaf(n) { if n > 30 { leaf(n - 1) } else { n * 2 } } fn work(n) { if n > 4 { work(n - 1) } else { \
             let a = n + 1; let b = a + 2; let c = b + 3; let r = leaf(c); r + a } } work(4)",
        );
        // Each encoding's names for a frame save and a per-site restore.
        for (enc, save, restore) in
            [(&Unary::default() as &dyn Encoding, "pfs", "rfs"), (&Binary::default(), "bpfs", "bprs")]
        {
            let (m, origins) = lower_tm_mapped_with(&prog, enc, FrameMode::LiveLocs).expect("not refused");
            assert_ne!(
                (m.clone(), origins.clone()),
                lower_tm_mapped(&prog, enc).unwrap(),
                "live-`Loc` frames must be used"
            );
            let named = |prefix: &str| -> Vec<usize> {
                m.states.iter().enumerate().filter(|(_, s)| s.name.starts_with(prefix)).map(|(s, _)| s).collect()
            };
            for i in 0..prog.code.len() {
                let entry: Vec<usize> =
                    m.states.iter().enumerate().filter(|(_, s)| s.name == format!("pc{i}")).map(|(s, _)| s).collect();
                assert_eq!(entry.len(), 1, "pc{i}");
                assert_eq!(origins[entry[0]], Some(i), "pc{i}");
            }
            // A `Call`'s save chain is named for its entry state, `pc{i}`.
            for (i, _) in prog.code.iter().enumerate().filter(|(_, instr)| matches!(instr, Instr::Call(_))) {
                let entry = m.states.iter().position(|s| s.name == format!("pc{i}")).unwrap();
                let saves = named(&format!("{save}{entry}."));
                assert!(!saves.is_empty(), "call {i} builds a frame save");
                for s in saves {
                    assert_eq!(origins[s], Some(i), "`{}` saves call {i}'s frame", m.states[s].name);
                }
            }
            // The per-site restores, and the dispatch and site entries ahead of them.
            let restores = named(restore);
            assert!(!restores.is_empty(), "some site restores a local");
            for s in restores {
                assert_eq!(origins[s], None, "`{}` is scaffolding", m.states[s].name);
            }
            let ret = named("ret");
            assert!(ret.iter().any(|&s| m.states[s].name == "ret.disp"));
            assert!(ret.iter().any(|&s| m.states[s].name.starts_with("ret.r")), "some site restores a local");
            for s in ret {
                assert_eq!(origins[s], None, "`{}` is scaffolding", m.states[s].name);
            }
            let rets: Vec<usize> = (0..prog.code.len()).filter(|&i| matches!(prog.code[i], Instr::Ret)).collect();
            assert!(!rets.is_empty(), "the program returns");
            for i in rets {
                let billed: Vec<&str> =
                    (0..m.states.len()).filter(|&s| origins[s] == Some(i)).map(|s| m.states[s].name.as_str()).collect();
                assert_eq!(billed, [format!("pc{i}")], "the states billed to `ret` at {i}");
            }
        }

        // On the symbolic machine, with a tape per register, a push or a pop is one state: `pc{i}` makes a
        // `Call`'s first push, and `ret` tests for empty and takes the ordinal off before the pops. The
        // program's `Int` arithmetic can overflow, so its `overflow` halt is scaffolding too.
        let config = OptConfig::for_level(OptLevel::O2);
        let reg_tapes = resolve_reg_tapes(&prog, config, RegTapes::Auto).expect("`Auto` resolves");
        let lowering = symbolic::lower_with(&prog, reg_tapes, FrameMode::LiveLocs).expect("not refused");
        assert!(Some(&lowering) != symbolic::lower(&prog, reg_tapes).as_ref(), "live-`Loc` frames must be used");
        let billed_to = |origin: Option<usize>| -> Vec<&str> {
            let states = lowering.machine.states.iter().zip(&lowering.origins);
            states.filter(|(_, o)| **o == origin).map(|(s, _)| s.name.as_str()).collect()
        };
        let saved = cleanup::live_locs_at_calls(&prog).expect("liveness takes the program");
        let calls = (0..prog.code.len()).filter(|&i| matches!(prog.code[i], Instr::Call(_)));
        for (i, locs) in calls.zip(&saved) {
            let pushes = locs.iter().map(|k| format!("pc{i}.push.r{k}")).chain([format!("pc{i}.push")]).skip(1);
            let want: Vec<String> = [format!("pc{i}")].into_iter().chain(pushes).collect();
            assert_eq!(billed_to(Some(i)), want, "the states billed to call {i}");
        }
        for i in (0..prog.code.len()).filter(|&i| matches!(prog.code[i], Instr::Ret)) {
            assert_eq!(billed_to(Some(i)), [format!("pc{i}")], "the states billed to `ret` at {i}");
        }
        let pops = saved
            .iter()
            .enumerate()
            .flat_map(|(ordinal, locs)| locs.iter().rev().map(move |k| format!("ret.pop{ordinal}.r{k}")));
        let want: Vec<String> = ["halt", "overflow", "ret"].map(str::to_owned).into_iter().chain(pops).collect();
        assert_eq!(billed_to(None), want, "the scaffolding");
    }

    #[test]
    fn slot_map_allocates_zero_to_three_spares() {
        let nat_only = Program {
            code: vec![
                Instr::Li(Reg::Loc(0), 1),
                Instr::Li(Reg::Loc(1), 2),
                Instr::Bin(BinOp::Add, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        let sm0 = SlotMap::of(&nat_only);
        assert_eq!(sm0.spare(), None);
        assert!(sm0.spare_slots().is_empty());
        assert_eq!(sm0.n_slots(), 3);

        let ieq_aliased = Program {
            code: vec![
                Instr::LiInt(Reg::Loc(0), -1),
                Instr::LiInt(Reg::Loc(1), -1),
                Instr::Bin(BinOp::IEq, Reg::Loc(0), Reg::Loc(0), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        let sm1 = SlotMap::of(&ieq_aliased);
        assert_eq!(sm1.spare(), Some(3));
        assert_eq!(sm1.spare_slots(), vec![3]);
        assert_eq!(sm1.n_slots(), 4);

        for op in [BinOp::IAdd, BinOp::ISub] {
            let prog = Program {
                code: vec![
                    Instr::LiInt(Reg::Loc(0), 1),
                    Instr::LiInt(Reg::Loc(1), 2),
                    Instr::Bin(op, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                    Instr::Halt,
                ],
                labels: vec![],
            };
            let sm2 = SlotMap::of(&prog);
            assert_eq!(sm2.spare(), Some(3), "{op:?}");
            assert_eq!(sm2.spare_slots(), vec![3, 4], "{op:?}");
            assert_eq!(sm2.n_slots(), 5, "{op:?}");
        }

        for op in [BinOp::IMul, BinOp::IDiv, BinOp::IMod] {
            let prog = Program {
                code: vec![
                    Instr::LiInt(Reg::Loc(0), 4),
                    Instr::LiInt(Reg::Loc(1), 2),
                    Instr::Bin(op, Reg::Rr, Reg::Loc(0), Reg::Loc(1)),
                    Instr::Halt,
                ],
                labels: vec![],
            };
            let sm3 = SlotMap::of(&prog);
            assert_eq!(sm3.spare(), Some(3), "{op:?}");
            assert_eq!(sm3.spare_slots(), vec![3, 4, 5], "{op:?}");
            assert_eq!(sm3.n_slots(), 6, "{op:?}");
        }

        let mixed = Program {
            code: vec![
                Instr::LiInt(Reg::Loc(0), 4),
                Instr::LiInt(Reg::Loc(1), 2),
                Instr::Bin(BinOp::IAdd, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)),
                Instr::Bin(BinOp::IMul, Reg::Rr, Reg::Loc(2), Reg::Loc(1)),
                Instr::Halt,
            ],
            labels: vec![],
        };
        let sm_mixed = SlotMap::of(&mixed);
        assert_eq!(sm_mixed.spare(), Some(4));
        assert_eq!(sm_mixed.spare_slots(), vec![4, 5, 6]);
        assert_eq!(sm_mixed.n_slots(), 7);
    }

    #[test]
    fn signed_mul_and_div_count_toward_refusal_caps() {
        let imul_chain = |n: u32| -> Program {
            let mut code = vec![Instr::LiInt(Reg::Loc(0), 2), Instr::LiInt(Reg::Loc(1), -2)];
            for i in 0..n {
                code.push(Instr::Bin(BinOp::IMul, Reg::Loc(i + 2), Reg::Loc(i + 1), Reg::Loc(1)));
            }
            code.push(Instr::Halt);
            Program { code, labels: vec![] }
        };
        let idiv_chain = |n: u32| -> Program {
            let mut code = vec![Instr::LiInt(Reg::Loc(0), -7), Instr::LiInt(Reg::Loc(1), 2)];
            for i in 0..n {
                let op = if i % 2 == 0 { BinOp::IDiv } else { BinOp::IMod };
                code.push(Instr::Bin(op, Reg::Loc(i + 2), Reg::Loc(i + 1), Reg::Loc(1)));
            }
            code.push(Instr::Halt);
            Program { code, labels: vec![] }
        };

        // The caps bound the gadgets of the char machines; the symbolic machine computes in one rule.
        for enc in [&Unary::default() as &dyn Encoding, &Binary::default()] {
            assert!(lower_tm_guarded(&imul_chain(MAX_MUL_INSTRS + 1), enc).is_none());
            assert!(lower_tm_guarded(&imul_chain(MAX_MUL_INSTRS), enc).is_some());
            assert!(lower_tm_guarded(&idiv_chain(MAX_DIV_INSTRS + 1), enc).is_none());
            assert!(lower_tm_guarded(&idiv_chain(MAX_DIV_INSTRS), enc).is_some());
        }
    }

    #[test]
    fn binary_signed_rxm_end_to_end() {
        use crate::tm::decode::decode_tape_ty;
        use crate::ty::Ty;
        use crate::value::Value;

        let prog = Program {
            code: vec![
                Instr::LiInt(Reg::Loc(0), -10),
                Instr::LiInt(Reg::Loc(1), 3),
                Instr::Bin(BinOp::IAdd, Reg::Loc(2), Reg::Loc(0), Reg::Loc(1)), // -7
                Instr::Bin(BinOp::ISub, Reg::Loc(3), Reg::Loc(2), Reg::Loc(1)), // -10
                Instr::Bin(BinOp::IMul, Reg::Loc(4), Reg::Loc(3), Reg::Loc(1)), // -30
                Instr::Bin(BinOp::IDiv, Reg::Loc(5), Reg::Loc(4), Reg::Loc(1)), // -10
                Instr::Bin(BinOp::IMod, Reg::Loc(6), Reg::Loc(2), Reg::Loc(1)), // -1
                Instr::Bin(BinOp::ILt, Reg::Loc(7), Reg::Loc(5), Reg::Loc(6)),  // 1 (-10 < -1)
                Instr::NatToInt(Reg::Loc(8), Reg::Loc(7)),                      // Int(1)
                Instr::IntToNat(Reg::Loc(9), Reg::Loc(8)),                      // Nat(1)
                Instr::NatToInt(Reg::Loc(10), Reg::Loc(9)),                     // Int(1)
                Instr::Bin(BinOp::IMul, Reg::Loc(11), Reg::Loc(5), Reg::Loc(10)), // -10
                Instr::Bin(BinOp::IAdd, Reg::Rr, Reg::Loc(11), Reg::Loc(6)),    // -11
                Instr::Halt,
            ],
            labels: vec![],
        };
        let enc = Binary::at(8);
        let (m, overflow) = lower_tm_guarded(&prog, &enc).expect("lowers");
        assert!(m.validate().is_empty(), "{:?}", m.validate());
        let mut init = vec![Vec::new(); TAPES];
        init[REG] = enc.init_reg(SlotMap::of(&prog).n_slots());
        init[WORK] = enc.init_work();
        let (tapes, final_state, status, _) = simulate_final(&m, &init, CAPS);
        assert_eq!(status, Status::Halted);
        assert_ne!(final_state, overflow);
        assert_eq!(decode_tape_ty(&tapes, &Ty::Int, &enc), Some(Value::Int(-11)));
    }

    #[test]
    fn signed_tm_agrees_across_o0_and_o2_live_frames() {
        use crate::core::Core;
        use crate::interp::eval;
        use crate::tm::rxm::{DEFAULT_CAPS as RXM_DEFAULT_CAPS, RxmRun, decode_rxm_ty_reason, run_rxm};
        use crate::tm::symbolic::{RegTapes, SymbolicRun, run_symbolic_program_with};
        use crate::tm::{
            EncodingKind, OptConfig, OptLevel, RxmForm, TM_DEFAULT_CAPS, TmRun, decode_tape_ty, lower_program_with,
            run_tm_described_program_as,
        };
        use crate::ty::Ty;
        use crate::value::Value;

        let var = |s: &str| Core::Var(0, s.into());
        let int = |v: i64| Core::Int(0, v);
        let bin = |op, a, b| Core::BinOp(0, op, Box::new(a), Box::new(b));
        let call = |name: &str, args| Core::Apply(0, Box::new(var(name)), args);
        let let_ = |name: &str, val, body| Core::Let {
            id: 0,
            name: name.into(),
            mutable: false,
            value: Box::new(val),
            body: Box::new(body),
        };

        // Recursive signed program using IAdd, ISub, IMul, IDiv, IMod, ILt, IntToNat and NatToInt,
        // with locals both live (`keep`) and dead (`n`, `step`, `tmp`) across the recursive call.
        let body = Core::If(
            0,
            Box::new(bin(BinOp::ILt, var("n"), int(1))),
            Box::new(int(-2)),
            Box::new(let_(
                "keep",
                bin(
                    BinOp::IAdd,
                    bin(BinOp::IDiv, bin(BinOp::IMul, var("n"), int(-3)), int(2)),
                    bin(BinOp::IMod, var("n"), int(-2)),
                ),
                let_(
                    "step",
                    bin(BinOp::ISub, var("n"), int(1)),
                    let_(
                        "tmp",
                        call("$int", vec![call("$nat", vec![var("step")])]),
                        bin(BinOp::IAdd, call("f", vec![var("tmp")]), var("keep")),
                    ),
                ),
            )),
        );
        let core = Core::LetRec {
            id: 0,
            name: "f".into(),
            value: Box::new(Core::Lambda(0, vec!["n".into()].into(), std::sync::Arc::new(body))),
            body: Box::new(call("f", vec![int(3)])),
        };

        let expected = eval(&core).expect("reference evaluates");
        assert_eq!(expected, Value::Int(-8));

        let prog_o0 = lower_program_with(&core, OptConfig::for_level(OptLevel::O0)).expect("O0 lowers");
        let prog_o2 = lower_program_with(&core, OptConfig::for_level(OptLevel::O2)).expect("O2 lowers");

        for prog in [&prog_o0, &prog_o2] {
            let sm = SlotMap::of(prog);
            assert_eq!(sm.spare_slots().len(), 3, "signed mul/div/mod allocate 3 spare slots");
            assert!(
                sm.spare_slots().iter().all(|&s| s > sm.n_loc()),
                "spares {:?} must stay outside Loc bank 1..={}",
                sm.spare_slots(),
                sm.n_loc()
            );
            let RxmRun::Ran(outcome) = run_rxm(prog, RXM_DEFAULT_CAPS) else {
                panic!("expected rxm to halt");
            };
            assert_eq!(decode_rxm_ty_reason(&outcome, &Ty::Int), Ok(expected.clone()));
        }

        let live = cleanup::live_locs_at_calls(&prog_o2).expect("liveness accepts O2 signed program");
        assert!(
            live.iter().any(|locs| locs.len() < SlotMap::of(&prog_o2).n_loc() as usize),
            "at least one call site must save fewer Locs than the full bank: {live:?}"
        );

        for (kind, enc) in
            [(EncodingKind::Unary, &Unary::default() as &dyn Encoding), (EncodingKind::Binary, &Binary::default())]
        {
            assert_ne!(
                lower_tm_mapped_with(&prog_o2, enc, FrameMode::LiveLocs),
                lower_tm_mapped_with(&prog_o2, enc, FrameMode::FullBank),
                "{kind:?}: LiveLocs must be active, not a FullBank fallback"
            );

            let o0 =
                run_tm_described_program_as(&prog_o0, RxmForm::AsBuilt, kind, Ty::Int, TM_DEFAULT_CAPS).expect("O0");
            let o2_full = run_tm_described_program_as(&prog_o2, RxmForm::AsBuilt, kind, Ty::Int, TM_DEFAULT_CAPS)
                .expect("O2 full-bank");
            let o2_live = run_tm_described_program_as(&prog_o2, RxmForm::Optimized, kind, Ty::Int, TM_DEFAULT_CAPS)
                .expect("O2 live-frames");

            for (label, desc) in [("O0", &o0), ("O2 full", &o2_full), ("O2 live", &o2_live)] {
                let TmRun::Ran { tapes } = &desc.run else {
                    panic!("{kind:?} {label}: expected Ran, got {:?}", desc.run);
                };
                assert_eq!(decode_tape_ty(tapes, &Ty::Int, enc), Some(expected.clone()), "{kind:?} {label}");
                assert!(
                    tapes[crate::tm::build::STACK].snapshot().0.iter().all(|&c| c == crate::tm::machine::BLANK),
                    "{kind:?} {label}: STACK must be empty on halt"
                );
            }
            assert!(
                o2_live.steps < o2_full.steps,
                "{kind:?}: live frames ({}) must beat full-bank ({})",
                o2_live.steps,
                o2_full.steps
            );
        }

        let symbolic = |label: &str, prog: &Program, level: OptLevel| {
            let run = run_symbolic_program_with(prog, OptConfig::for_level(level), RegTapes::Auto, TM_DEFAULT_CAPS)
                .expect("`Auto` resolves");
            let SymbolicRun::Ran { outcome, steps } = run else {
                panic!("symbolic {label}: expected Ran, got {run:?}")
            };
            assert_eq!(decode_rxm_ty_reason(&outcome, &Ty::Int), Ok(expected.clone()), "symbolic {label}");
            steps
        };
        symbolic("O0", &prog_o0, OptLevel::O0);
        let full = symbolic("O2 full", &prog_o2, OptLevel::O0);
        let live = symbolic("O2 live", &prog_o2, OptLevel::O2);
        assert!(live < full, "symbolic: live frames ({live}) must beat full-bank ({full})");
    }
}
