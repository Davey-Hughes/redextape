//! The optimized form of a lowered rxm program: the same value and the same first fault, usually in
//! fewer steps. See `docs/superpowers/specs/2026-12-16-rxm-cleanup-design.md`.
//!
//! Seven rewrites. Within one function (index 0, or a `call` target): copies forwarded, constants and
//! identities folded and a pure computation already made reused from the register holding it, each
//! within a block; jumps threaded; dead and unreachable instructions removed; and `Loc`s shared where
//! their values never meet. Across functions: a call in tail position turned into a jump, to the
//! caller's own entry, to a callee only that function's tail calls reach, or between the functions of a
//! cycle of tail calls, of which each function a call enters gets a copy of its own.
//!
//! An instruction that can fault is never moved, and is removed only where no run reaches it or, a
//! `div` or `mod` by a known divisor other than 0, where it cannot fault, so the first fault stays the
//! first. Constant folding is described in `docs/superpowers/specs/2026-12-17-rxm-constant-folding-design.md`.
//!
//! A program the pass cannot prove it understands comes back unchanged: one `validate` refuses, whose
//! functions share instructions, run past the end or `halt` outside the first, or that reads anything but
//! an `Arg` before writing it in a function. So does one past `MAX_CLEANUP_INSTRS` instructions or
//! `MAX_CLEANUP_LIVE` live registers.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::core::{BinOp, NodeId};
use crate::tm::build::{MAX_FIELD_WIDTH, MIN_FIELD_WIDTH};
use crate::tm::lower_tm::{
    FrameMode, div_count_unrepresentable, live_frames_fit, lower_tm_guarded, mul_count_unrepresentable,
};
use crate::tm::rxm::{Instr, Program, Reg, jump_targets, label_reg, reg_label};
use crate::tm::{EncodingKind, Lowered, OptConfig, OptLevel, OptPass};

/// The most instructions a program may have for the pass to touch it.
pub const MAX_CLEANUP_INSTRS: usize = 100_000;

/// The most live registers, summed over instructions, the liveness analysis may hold.
pub const MAX_CLEANUP_LIVE: usize = 10_000_000;

/// Rounds of copy forwarding, constant folding, common subexpression elimination, jump threading and
/// dead code removal. Any round leaves a correct program, so the cap only bounds the work.
const MAX_ROUNDS: usize = 8;

/// `lowered` with its program cleaned up, or `lowered` itself when the pass declines it. `origins` loses
/// the same indices as `program.code`; `synthetic` is left alone. Every pass `OptLevel::O2` runs.
#[must_use]
pub fn cleanup(lowered: Lowered) -> Lowered {
    cleanup_with(lowered, OptConfig::for_level(OptLevel::O2))
}

/// `cleanup`, running only the rewrites `config` turns on, in `cleanup`'s order: rounds of `copy-prop`,
/// `const-fold`, `cse`, `jump-thread` and `dce`, then `tco` with `cycle-copies`, `reg-share`, and
/// `jump-thread` once more. With none on, `lowered` comes back as it is, unexamined.
#[must_use]
pub fn cleanup_with(lowered: Lowered, config: OptConfig) -> Lowered {
    if !config.any_cleanup() {
        return lowered;
    }
    match cleaned(&lowered.program, &lowered.origins, config) {
        Some((program, origins)) => Lowered { program, origins, synthetic: lowered.synthetic },
        None => lowered,
    }
}

fn cleaned(program: &Program, origins: &[NodeId], config: OptConfig) -> Option<(Program, Vec<NodeId>)> {
    if program.code.len() > MAX_CLEANUP_INSTRS || origins.len() != program.code.len() {
        return None;
    }
    let mut work = Work { code: program.code.clone(), origins: origins.to_vec(), labels: program.labels.clone() };
    // Checked once on the input; every rewrite keeps what the check established.
    if !program.validate().is_empty() {
        return None;
    }
    let on = |pass| config.is_enabled(pass);
    let (copy_prop, const_fold, cse, jump_thread, dce) =
        (on(OptPass::CopyProp), on(OptPass::ConstFold), on(OptPass::Cse), on(OptPass::JumpThread), on(OptPass::Dce));
    if copy_prop || const_fold || cse || jump_thread || dce {
        for _ in 0..MAX_ROUNDS {
            let shape = Shape::of(&work)?;
            let forwarded = copy_prop && forward_copies(&mut work, &shape);
            let folded = const_fold && fold_constants(&mut work, &shape);
            // Forwarding and folding rewrite in place, but folding can also drop a branch never taken,
            // which moves every later instruction, so then CSE needs the blocks found afresh.
            let shape = if folded { Shape::of(&work)? } else { shape };
            let merged = cse && eliminate_common_subexprs(&mut work, &shape);
            let threaded = jump_thread && thread_jumps(&mut work);
            let removed = dce && remove_dead(&mut work)?;
            if !forwarded && !folded && !merged && !threaded && !removed {
                break;
            }
        }
    }
    // Copies can take the program past `MAX_CLEANUP_LIVE`, which the checks after them would refuse, or
    // past what the char machines build with the frames `config` picks; the cleanup then finishes without
    // any copy rather than giving the whole program back or one they refuse and would build without copies.
    let (without, wants_copies) = finished(work.clone(), config, false);
    // With no cycle left for want of copies, finishing with them would give `without` again.
    if on(OptPass::Tco)
        && on(OptPass::CycleCopies)
        && wants_copies
        && let (Some(with), _) = finished(work, config, true)
        && without.as_ref().is_none_or(|(w, _)| *w == with.0 || tms_still_build(&with.0, w, config.frame_mode()))
    {
        return Some(with);
    }
    without
}

/// Whether every char machine the program `without` copies builds in `mode`'s frames, `with` builds too: no more
/// `Mul`s, `Div`s and `Mod`s than `lower_tm` takes, and, by `states_still_fit`, no more states. A copy
/// repeats its cycle's instructions, so each bound can fall to it.
///
/// The symbolic machine is not asked: it builds fewer states than a char machine, so it builds `with` wherever
/// one does. Where both char machines refuse `without`, `with` passes unchecked, so there a copy could take the
/// symbolic machine past `MAX_MACHINE_STATES` on a program it builds without copies.
fn tms_still_build(with: &Program, without: &Program, mode: FrameMode) -> bool {
    let counted = |p: &Program| !mul_count_unrepresentable(p) && !div_count_unrepresentable(p);
    if !counted(with) {
        return !counted(without);
    }
    // `Binary`, whose machines grow with the width and so are the likelier to refuse, is last in `ALL`.
    EncodingKind::ALL.iter().rev().all(|&kind| states_still_fit(with, without, kind, mode))
}

/// Whether `kind`'s machine for `with` builds in `mode`'s frames at every width the fitted search tries where
/// `without`'s does. Live-`Loc` frames fall back to full-bank ones past the ceiling, so a live-`Loc` machine
/// builds wherever the full-bank one does. A machine's states never fall as the field widens: a gadget walks
/// a field or shifts it in a chain of a state a cell, and a literal too wide for the field is a jump to the
/// one overflow state. So `without` failing at the narrowest width fails at all, and `with` then passes
/// whatever its size; `with` building at the widest builds at all; and otherwise `with` need only build at the
/// widest width `without` builds at.
fn states_still_fit(with: &Program, without: &Program, kind: EncodingKind, mode: FrameMode) -> bool {
    let widths: Vec<usize> =
        std::iter::successors(Some(MIN_FIELD_WIDTH), |w| (w * 2 <= MAX_FIELD_WIDTH).then_some(w * 2)).collect();
    // Each machine is built once, keyed by program (`without` 0, `with` 1), width and whether it is the
    // live-`Loc` one, so live-`Loc` frames cost a build only where the full-bank machine does not fit.
    let mut fits: HashMap<(usize, usize, bool), bool> = HashMap::new();
    let mut builds = |p: usize, width: usize| {
        let prog = [without, with][p];
        let enc = kind.at(width);
        let full = *fits.entry((p, width, false)).or_insert_with(|| lower_tm_guarded(prog, &*enc).is_some());
        full || mode == FrameMode::LiveLocs
            && *fits.entry((p, width, true)).or_insert_with(|| live_frames_fit(prog, &*enc))
    };
    if !builds(0, MIN_FIELD_WIDTH) || builds(1, MAX_FIELD_WIDTH) {
        return true;
    }
    let widest = widths.iter().rev().copied().find(|&w| w == MIN_FIELD_WIDTH || builds(0, w));
    widest.is_some_and(|w| w < MAX_FIELD_WIDTH && builds(1, w))
}

/// The rewrites after the rounds `config` turns on, on `work`: tail calls, with copies of cycles where
/// `copies` says so, then register sharing and a last threading. The flag is `TailJumps::wants_copies`,
/// and it holds even where there is no program: with copies there may be one.
fn finished(mut work: Work, config: OptConfig, copies: bool) -> (Option<(Program, Vec<NodeId>)>, bool) {
    let mut wants_copies = false;
    if config.is_enabled(OptPass::Tco) {
        let rename = config.is_enabled(OptPass::RegShare);
        let jumps = Shape::of(&work).and_then(|shape| jump_tail_calls(&mut work, &shape, copies, rename));
        let Some(jumps) = jumps else { return (None, false) };
        wants_copies = jumps.wants_copies;
        // What a tail call's jump strands is unreachable, which every later step reads as owned by no
        // function, so it is removed only under `dce`: a pass turned off stays off.
        if jumps.changed && config.is_enabled(OptPass::Dce) && remove_dead(&mut work).is_none() {
            return (None, wants_copies);
        }
    }
    (shared_and_threaded(work, config), wants_copies)
}

/// The end of `finished`, after the tail calls.
fn shared_and_threaded(mut work: Work, config: OptConfig) -> Option<(Program, Vec<NodeId>)> {
    let (dce, jump_thread) = (config.is_enabled(OptPass::Dce), config.is_enabled(OptPass::JumpThread));
    if config.is_enabled(OptPass::RegShare) {
        share_registers(&mut work)?;
    }
    // Sharing turns some `mov`s into `mov r, r` and drops them, which can leave a `jmp` to the next
    // instruction.
    if jump_thread && thread_jumps(&mut work) && dce {
        remove_dead(&mut work)?;
    }
    // The rewrites keep every property the check asks for; checking the result again turns a slip
    // into the input coming back rather than a wrong program.
    Shape::of(&work)?;
    let out = Program { code: work.code, labels: work.labels };
    out.validate().is_empty().then_some((out, work.origins))
}

/// A program being rewritten, with each instruction's origin beside it.
#[derive(Clone)]
struct Work {
    code: Vec<Instr>,
    origins: Vec<NodeId>,
    labels: Vec<(String, usize)>,
}

impl Work {
    /// Drop every instruction `keep` says no to, from `code` and `origins` alike. A label moves to the
    /// next kept instruction, which is where a removed instruction would have fallen through to: only
    /// non-jumps, unreachable instructions, branches never taken and jumps to the next instruction are
    /// removed. A label nothing names is dropped.
    fn compact(&mut self, keep: &[bool]) {
        let mut at = Vec::with_capacity(self.code.len() + 1);
        let mut kept = 0;
        for k in keep {
            at.push(kept);
            kept += usize::from(*k);
        }
        at.push(kept);
        let mut i = 0;
        self.code.retain(|_| {
            i += 1;
            keep.get(i - 1).copied().unwrap_or(true)
        });
        let mut i = 0;
        self.origins.retain(|_| {
            i += 1;
            keep.get(i - 1).copied().unwrap_or(true)
        });
        let named: HashSet<&str> = self.code.iter().filter_map(target_label).collect();
        let labels = std::mem::take(&mut self.labels);
        self.labels = labels
            .into_iter()
            .filter(|(name, _)| named.contains(name.as_str()))
            .map(|(name, i)| (name, at.get(i).copied().unwrap_or(kept)))
            .collect();
    }
}

/// The label a jump, branch or call names.
fn target_label(i: &Instr) -> Option<&str> {
    match i {
        Instr::Jz(_, l) | Instr::Jmp(l) | Instr::Call(l) => Some(l),
        _ => None,
    }
}

/// What the rewrites need to know about a program: who owns each instruction, and what is live where.
struct Shape {
    /// Each function's entry, the first being index 0.
    functions: Vec<usize>,
    /// `owner[i]`: the position in `functions` of the function that reaches instruction `i`.
    owner: Vec<Option<usize>>,
    /// Each instruction's successors inside its function.
    succs: Vec<Vec<usize>>,
    /// The registers live before each reachable instruction, as sorted `reg_label` keys.
    live_in: Vec<Vec<u32>>,
    /// Every `Arg` the program names, as sorted keys: a `call` reads and overwrites all of them.
    args: Vec<u32>,
}

impl Shape {
    /// `None` when the program is one the pass leaves alone; see the module doc.
    fn of(work: &Work) -> Option<Shape> {
        Shape::of_program(&work.code, &work.labels)
    }

    /// `Shape::of` over a program's parts, for a reader that holds a `Program` rather than a `Work`.
    fn of_program(code: &[Instr], labels: &[(String, usize)]) -> Option<Shape> {
        let n = code.len();
        let targets = jump_targets(code, labels);
        let mut entries: BTreeSet<usize> = BTreeSet::from([0]);
        for (instr, target) in code.iter().zip(&targets) {
            if let Instr::Call(_) = instr {
                entries.insert((*target)?);
            }
        }
        let functions: Vec<usize> = entries.into_iter().collect();
        let mut succs = vec![Vec::new(); n];
        for (i, instr) in code.iter().enumerate() {
            succs[i] = match instr {
                Instr::Jz(..) => vec![i + 1, targets[i]?],
                Instr::Jmp(_) => vec![targets[i]?],
                Instr::Ret | Instr::Halt | Instr::Fail(_) => Vec::new(),
                _ => vec![i + 1],
            };
        }
        let mut owner = vec![None; n];
        for (f, &entry) in functions.iter().enumerate() {
            let mut stack = vec![entry];
            while let Some(i) = stack.pop() {
                match owner.get(i)? {
                    Some(g) if *g == f => continue,
                    Some(_) => return None,
                    None => {}
                }
                if f != 0 && code.get(i) == Some(&Instr::Halt) {
                    return None;
                }
                owner[i] = Some(f);
                stack.extend(succs[i].iter().copied());
            }
        }
        let mut args = BTreeSet::new();
        for instr in code {
            for r in reads(instr).into_iter().chain(writes(instr)) {
                if let Reg::Arg(_) = r {
                    args.insert(reg_label(r)?);
                }
            }
        }
        let mut shape =
            Shape { functions, owner, succs, live_in: vec![Vec::new(); n], args: args.into_iter().collect() };
        shape.solve_liveness(code)?;
        for &entry in &shape.functions {
            if shape.live_in[entry].iter().any(|&k| !matches!(label_reg(k), Reg::Arg(_))) {
                return None;
            }
        }
        Some(shape)
    }

    /// Backward liveness to a fixpoint over the reachable instructions. `None` past `MAX_CLEANUP_LIVE`.
    fn solve_liveness(&mut self, code: &[Instr]) -> Option<()> {
        let n = code.len();
        let mut preds = vec![Vec::new(); n];
        for i in (0..n).filter(|&i| self.owner[i].is_some()) {
            for &s in &self.succs[i] {
                preds[s].push(i);
            }
        }
        let mut uses = Vec::with_capacity(n);
        let mut defs = Vec::with_capacity(n);
        for instr in code {
            let (u, d) = self.uses_defs(instr)?;
            uses.push(u);
            defs.push(d);
        }
        let mut total = 0usize;
        let mut queued = vec![false; n];
        let mut work: Vec<usize> = (0..n).filter(|&i| self.owner[i].is_some()).collect();
        for &i in &work {
            queued[i] = true;
        }
        while let Some(i) = work.pop() {
            queued[i] = false;
            let out = self.live_out_of(i);
            let mut new: Vec<u32> = out.into_iter().filter(|k| defs[i].binary_search(k).is_err()).collect();
            new.extend(uses[i].iter().copied());
            new.sort_unstable();
            new.dedup();
            if new != self.live_in[i] {
                total = total - self.live_in[i].len() + new.len();
                if total > MAX_CLEANUP_LIVE {
                    return None;
                }
                self.live_in[i] = new;
                for &p in &preds[i] {
                    if !queued[p] {
                        queued[p] = true;
                        work.push(p);
                    }
                }
            }
        }
        Some(())
    }

    /// The registers `instr` reads and writes, as sorted keys, with a `call` reading and overwriting
    /// every `Arg` and overwriting `rr`.
    fn uses_defs(&self, instr: &Instr) -> Option<(Vec<u32>, Vec<u32>)> {
        let keys = |rs: Vec<Reg>| -> Option<Vec<u32>> {
            let mut ks = rs.into_iter().map(reg_label).collect::<Option<Vec<u32>>>()?;
            ks.sort_unstable();
            ks.dedup();
            Some(ks)
        };
        if let Instr::Call(_) = instr {
            let mut defs = self.args.clone();
            defs.insert(0, 0);
            return Some((self.args.clone(), defs));
        }
        Some((keys(reads(instr))?, keys(writes(instr).into_iter().collect())?))
    }

    /// The registers live after instruction `i`: the union of its successors' `live_in`.
    fn live_out_of(&self, i: usize) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        for &s in &self.succs[i] {
            out.extend(self.live_in.get(s).into_iter().flatten().copied());
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// For each `call` in `prog`, in instruction order, the `Loc` indices live after it returns, ascending:
/// the only `Loc`s a frame for that call must save, since the caller reads no other before writing it.
/// An unreachable `call` saves none. `None` when the cleanup pass would leave `prog` alone (see the
/// module doc): only then does every function read nothing but an `Arg` before writing it, which is
/// what lets a callee overwrite every `Loc` its caller's frame leaves out.
pub(crate) fn live_locs_at_calls(prog: &Program) -> Option<Vec<Vec<u32>>> {
    if prog.code.len() > MAX_CLEANUP_INSTRS || !prog.validate().is_empty() {
        return None;
    }
    let shape = Shape::of_program(&prog.code, &prog.labels)?;
    let live = prog
        .code
        .iter()
        .enumerate()
        .filter(|(_, instr)| matches!(instr, Instr::Call(_)))
        .map(|(i, _)| {
            if shape.owner[i].is_none() {
                return Vec::new();
            }
            // `live_out_of` is sorted and has no repeats, and `label_reg` keeps `Loc` order.
            shape
                .live_out_of(i)
                .into_iter()
                .filter_map(|k| if let Reg::Loc(n) = label_reg(k) { Some(n) } else { None })
                .collect()
        })
        .collect();
    Some(live)
}

/// The registers `i` reads, `call` aside: `ret` and `halt` read `rr`.
fn reads(i: &Instr) -> Vec<Reg> {
    match i {
        Instr::Mov(_, a)
        | Instr::NatToInt(_, a)
        | Instr::IntToNat(_, a)
        | Instr::Jz(a, _)
        | Instr::Head(_, a)
        | Instr::Tail(_, a)
        | Instr::IsEmpty(_, a)
        | Instr::Box(_, a)
        | Instr::BoxGet(_, a) => vec![*a],
        Instr::Bin(_, _, a, b) | Instr::Cons(_, a, b) | Instr::BoxSet(a, b) => vec![*a, *b],
        Instr::Ret | Instr::Halt => vec![Reg::Rr],
        Instr::Li(..) | Instr::LiInt(..) | Instr::Nil(_) | Instr::Jmp(_) | Instr::Call(_) | Instr::Fail(_) => {
            Vec::new()
        }
    }
}

/// The register `i` writes, `call` aside.
fn writes(i: &Instr) -> Option<Reg> {
    match i {
        Instr::Li(d, _)
        | Instr::LiInt(d, _)
        | Instr::NatToInt(d, _)
        | Instr::IntToNat(d, _)
        | Instr::Mov(d, _)
        | Instr::Bin(_, d, ..)
        | Instr::Nil(d)
        | Instr::Cons(d, ..)
        | Instr::Head(d, _)
        | Instr::Tail(d, _)
        | Instr::IsEmpty(d, _)
        | Instr::Box(d, _)
        | Instr::BoxGet(d, _) => Some(*d),
        _ => None,
    }
}

/// Every register operand `i` reads, mutably, `ret` and `halt`'s implicit `rr` aside.
fn reads_mut(i: &mut Instr) -> Vec<&mut Reg> {
    match i {
        Instr::Mov(_, a)
        | Instr::NatToInt(_, a)
        | Instr::IntToNat(_, a)
        | Instr::Jz(a, _)
        | Instr::Head(_, a)
        | Instr::Tail(_, a)
        | Instr::IsEmpty(_, a)
        | Instr::Box(_, a)
        | Instr::BoxGet(_, a) => vec![a],
        Instr::Bin(_, _, a, b) | Instr::Cons(_, a, b) | Instr::BoxSet(a, b) => vec![a, b],
        _ => Vec::new(),
    }
}

/// Every register operand of `i`, mutably.
fn regs_mut(i: &mut Instr) -> Vec<&mut Reg> {
    match i {
        Instr::Li(d, _) | Instr::LiInt(d, _) | Instr::Nil(d) | Instr::Jz(d, _) => vec![d],
        Instr::Mov(d, a)
        | Instr::NatToInt(d, a)
        | Instr::IntToNat(d, a)
        | Instr::Head(d, a)
        | Instr::Tail(d, a)
        | Instr::IsEmpty(d, a)
        | Instr::Box(d, a)
        | Instr::BoxGet(d, a)
        | Instr::BoxSet(d, a) => vec![d, a],
        Instr::Bin(_, d, a, b) | Instr::Cons(d, a, b) => vec![d, a, b],
        Instr::Jmp(_) | Instr::Call(_) | Instr::Ret | Instr::Halt | Instr::Fail(_) => Vec::new(),
    }
}

/// Whether removing `i` when its destination is dead leaves every run the same: it neither faults nor
/// jumps. A `cons` or `box` only allocates, so a run without it uses less heap.
fn removable(i: &Instr) -> bool {
    match i {
        Instr::Bin(op, ..) => {
            !matches!(op, BinOp::Div | BinOp::Mod | BinOp::IAdd | BinOp::ISub | BinOp::IMul | BinOp::IDiv | BinOp::IMod)
        }
        Instr::Li(..)
        | Instr::LiInt(..)
        | Instr::Mov(..)
        | Instr::Nil(_)
        | Instr::Cons(..)
        | Instr::Box(..)
        | Instr::IsEmpty(..) => true,
        _ => false,
    }
}

/// Whether each instruction starts a block: a function's entry, or the target of a jump or branch.
/// Any other instruction is reached only from the one before it, a `call` returning there included.
fn block_leaders(work: &Work, shape: &Shape) -> Vec<bool> {
    let mut leader = vec![false; work.code.len()];
    let named: HashSet<&str> =
        work.code.iter().filter(|i| !matches!(i, Instr::Call(_))).filter_map(target_label).collect();
    for (name, at) in &work.labels {
        if named.contains(name.as_str())
            && let Some(l) = leader.get_mut(*at)
        {
            *l = true;
        }
    }
    for &entry in &shape.functions {
        if let Some(l) = leader.get_mut(entry) {
            *l = true;
        }
    }
    leader
}

/// Forward `mov`s within each block: a read of `d` after `mov d, s` reads `s` while neither has been
/// written since. Never across an `Arg`, whose reads set a function's arity natively, and never onto an
/// instruction's own destination, which the tape gadgets cannot share with an operand. `true` if
/// anything changed.
fn forward_copies(work: &mut Work, shape: &Shape) -> bool {
    let leader = block_leaders(work, shape);
    let mut changed = false;
    // `(d, s)`: `d` holds what `s` holds.
    let mut facts: Vec<(Reg, Reg)> = Vec::new();
    for (i, instr) in work.code.iter_mut().enumerate() {
        if leader[i] {
            facts.clear();
        }
        let dest = writes(instr);
        let is_mov = matches!(instr, Instr::Mov(..));
        for r in reads_mut(instr) {
            if let Some(&(_, s)) = facts.iter().find(|(d, _)| d == r)
                && (is_mov || Some(s) != dest)
            {
                *r = s;
                changed = true;
            }
        }
        let written: Vec<Reg> = match instr {
            Instr::Call(_) => vec![Reg::Rr],
            _ => dest.into_iter().collect(),
        };
        facts.retain(|(d, s)| !written.contains(d) && !written.contains(s));
        if let Instr::Mov(d, s) = instr
            && d != s
            && !matches!(d, Reg::Arg(_))
            && !matches!(s, Reg::Arg(_))
        {
            facts.push((*d, *s));
        }
        if matches!(instr, Instr::Jmp(_) | Instr::Ret | Instr::Halt | Instr::Fail(_)) {
            facts.clear();
        }
    }
    changed
}

/// What a block knows of a register's word. `Nat` and `Int` stay separate so a signed immediate is
/// never aliased with an unsigned one: on TM tapes their encodings differ. A `nil` is the word 0 and
/// a `cons` or `box` handle is never 0, so a branch or `is_empty` on either is decided without the
/// word itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Known {
    Nat(u64),
    Int(i64),
    Nil,
    NonZero,
}

impl Known {
    /// The unsigned word, where the register holds a known `Nat` or `nil`.
    fn nat_word(self) -> Option<u64> {
        match self {
            Known::Nat(n) => Some(n),
            Known::Nil => Some(0),
            Known::Int(_) | Known::NonZero => None,
        }
    }

    /// The signed integer value, where the register holds a known `Int`.
    fn int_val(self) -> Option<i64> {
        match self {
            Known::Int(v) => Some(v),
            Known::Nat(_) | Known::Nil | Known::NonZero => None,
        }
    }

    fn is_zero(self) -> bool {
        match self {
            Known::Nat(n) => n == 0,
            Known::Int(v) => v == 0,
            Known::Nil => true,
            Known::NonZero => false,
        }
    }
}

/// Fold what each block knows of its registers' words: a `bin` with two known operands, or one that is
/// an identity, becomes an `li` or a `mov`; an `is_empty` of a known word an `li`; a `mov` of a known
/// number into `rr` an `li`; and a branch on a known word a `jmp` or nothing. A rewritten instruction
/// keeps its origin. A `div` or `mod` is folded only by a known divisor other than 0, which cannot
/// fault, and no fold drops a read of an `Arg`, whose reads set a function's arity natively. `true` if
/// anything changed.
fn fold_constants(work: &mut Work, shape: &Shape) -> bool {
    let leader = block_leaders(work, shape);
    let mut keep = vec![true; work.code.len()];
    let mut changed = false;
    // Keyed by `reg_label`. An `Arg` is never entered: a `call` overwrites every one, and a fold must
    // not drop its reads.
    let mut known: HashMap<u32, Known> = HashMap::new();
    for (i, instr) in work.code.iter_mut().enumerate() {
        if leader[i] {
            known.clear();
        }
        if let Some(to) = folded(instr, &known) {
            *instr = to;
            changed = true;
        }
        if let Instr::Jz(r, label) = instr
            && let Some(&k) = reg_label(*r).and_then(|key| known.get(&key))
        {
            // Never taken, the branch is dropped rather than replaced: a stand-in such as `mov rr, rr`
            // would read `rr` where nothing may have written it.
            if k.is_zero() {
                *instr = Instr::Jmp(std::mem::take(label));
            } else {
                keep[i] = false;
            }
            changed = true;
        }
        if let Instr::Call(_) = instr {
            known.retain(|&key, _| !matches!(label_reg(key), Reg::Rr | Reg::Arg(_)));
        } else if let Some(key) = writes(instr).and_then(reg_label) {
            let fact = match instr {
                Instr::Li(_, n) => Some(Known::Nat(*n)),
                Instr::LiInt(_, v) => Some(Known::Int(*v)),
                Instr::Nil(_) => Some(Known::Nil),
                Instr::Cons(..) | Instr::Box(..) => Some(Known::NonZero),
                Instr::Mov(_, s) => reg_label(*s).and_then(|s| known.get(&s)).copied(),
                _ => None,
            };
            match fact {
                Some(fact) if !matches!(label_reg(key), Reg::Arg(_)) => known.insert(key, fact),
                _ => known.remove(&key),
            };
        }
        if matches!(instr, Instr::Jmp(_) | Instr::Ret | Instr::Halt | Instr::Fail(_)) {
            known.clear();
        }
    }
    if keep.contains(&false) {
        work.compact(&keep);
    }
    changed
}

/// What `instr` folds to under `known`, if anything: see `fold_constants`.
fn folded(instr: &Instr, known: &HashMap<u32, Known>) -> Option<Instr> {
    let fact = |r: Reg| reg_label(r).and_then(|key| known.get(&key)).copied();
    match *instr {
        Instr::Bin(op, d, a, b) => folded_bin(op, d, a, b, fact(a), fact(b)),
        Instr::NatToInt(d, a) => {
            fact(a).and_then(Known::nat_word).and_then(|n| i64::try_from(n).ok()).map(|v| Instr::LiInt(d, v))
        }
        Instr::IntToNat(d, a) => {
            fact(a).and_then(Known::int_val).and_then(|v| u64::try_from(v).ok()).map(|n| Instr::Li(d, n))
        }
        Instr::IsEmpty(d, r) => fact(r).map(|k| Instr::Li(d, u64::from(k.is_zero()))),
        // Only into `rr`: `share_registers` can give a `Loc` and the `Loc` it copies one register, which
        // an `li` would hide, keeping both live through a loop at a cost in TM steps.
        Instr::Mov(Reg::Rr, s) if s != Reg::Rr => match fact(s) {
            Some(Known::Nat(n)) => Some(Instr::Li(Reg::Rr, n)),
            Some(Known::Int(v)) => Some(Instr::LiInt(Reg::Rr, v)),
            _ => None,
        },
        _ => None,
    }
}

/// `d <- a op b` with `a` and `b` holding `fa` and `fb` where known, folded as `run_rxm` evaluates it:
/// unsigned `+`, `-` and `*` saturate (`-` at 0), while signed arithmetic and conversions fold only when
/// the result is in `i64` range so faulting instructions stay in place. `None` where it does not fold:
/// a faulting case, mismatched `Nat`/`Int` facts, or an identity that would drop a read of an `Arg`.
fn folded_bin(op: BinOp, d: Reg, a: Reg, b: Reg, fa: Option<Known>, fb: Option<Known>) -> Option<Instr> {
    let li = |n: u64| Some(Instr::Li(d, n));
    let li_int = |v: i64| Some(Instr::LiInt(d, v));
    let mov = |r: Reg| Some(Instr::Mov(d, r));
    // Whether a fold may stop reading `r`.
    let droppable = |r: Reg| !matches!(r, Reg::Arg(_));
    let same = a == b && droppable(a);
    if op.is_signed() {
        let (va, vb) = (fa.and_then(Known::int_val), fb.and_then(Known::int_val));
        if let (Some(x), Some(y)) = (va, vb) {
            return match op {
                BinOp::IAdd => x.checked_add(y).and_then(li_int),
                BinOp::ISub => x.checked_sub(y).and_then(li_int),
                BinOp::IMul => x.checked_mul(y).and_then(li_int),
                BinOp::IDiv => x.checked_div(y).and_then(li_int),
                BinOp::IMod => x.checked_rem(y).and_then(li_int),
                BinOp::IEq => li(u64::from(x == y)),
                BinOp::INe => li(u64::from(x != y)),
                BinOp::ILt => li(u64::from(x < y)),
                BinOp::ILe => li(u64::from(x <= y)),
                BinOp::IGt => li(u64::from(x > y)),
                BinOp::IGe => li(u64::from(x >= y)),
                _ => None,
            };
        }
        return match (op, va, vb) {
            (BinOp::IAdd | BinOp::ISub, _, Some(0)) | (BinOp::IMul | BinOp::IDiv, _, Some(1)) if fa.is_none() => mov(a),
            (BinOp::IAdd, Some(0), _) | (BinOp::IMul, Some(1), _) if fb.is_none() => mov(b),
            (BinOp::IMul, _, Some(0)) | (BinOp::IMod, _, Some(1)) if droppable(a) => li_int(0),
            (BinOp::IMul, Some(0), _) if droppable(b) => li_int(0),
            (BinOp::ISub, ..) if same => li_int(0),
            (BinOp::INe | BinOp::ILt | BinOp::IGt, ..) if same => li(0),
            (BinOp::IEq | BinOp::ILe | BinOp::IGe, ..) if same => li(1),
            _ => None,
        };
    }
    let (va, vb) = (fa.and_then(Known::nat_word), fb.and_then(Known::nat_word));
    if let (Some(x), Some(y)) = (va, vb) {
        return match op {
            BinOp::Add => li(x.saturating_add(y)),
            BinOp::Sub => li(x.saturating_sub(y)),
            BinOp::Mul => li(x.saturating_mul(y)),
            BinOp::Eq => li(u64::from(x == y)),
            BinOp::Ne => li(u64::from(x != y)),
            BinOp::Lt => li(u64::from(x < y)),
            BinOp::Le => li(u64::from(x <= y)),
            BinOp::Gt => li(u64::from(x > y)),
            BinOp::Ge => li(u64::from(x >= y)),
            BinOp::Div => x.checked_div(y).and_then(li),
            BinOp::Mod => x.checked_rem(y).and_then(li),
            _ => None,
        };
    }
    match (op, va, vb) {
        (BinOp::Add | BinOp::Sub, _, Some(0)) | (BinOp::Mul | BinOp::Div, _, Some(1))
            if !matches!(fa, Some(Known::Int(_))) =>
        {
            mov(a)
        }
        (BinOp::Add, Some(0), _) | (BinOp::Mul, Some(1), _) if !matches!(fb, Some(Known::Int(_))) => mov(b),
        (BinOp::Mul | BinOp::Lt, _, Some(0)) | (BinOp::Mod, _, Some(1)) if droppable(a) => li(0),
        (BinOp::Ge, _, Some(0)) if droppable(a) => li(1),
        (BinOp::Sub | BinOp::Mul | BinOp::Gt, Some(0), _) if droppable(b) => li(0),
        (BinOp::Le, Some(0), _) if droppable(b) => li(1),
        (BinOp::Sub | BinOp::Ne | BinOp::Lt | BinOp::Gt, ..) if same => li(0),
        (BinOp::Eq | BinOp::Le | BinOp::Ge, ..) if same => li(1),
        _ => None,
    }
}

/// A pure computation as common subexpression elimination compares them: its operator and operands, with
/// the operands of a commutative operator in `reg_label` order and `>`/`>=` read as `<`/`<=` turned round.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pure {
    Bin(BinOp, Reg, Reg),
    IsEmpty(Reg),
}

impl Pure {
    /// `i`'s computation and destination, when `i` is one CSE may merge: a `Bin` that cannot fault, or an
    /// `is_empty`. Anything that faults, allocates, calls or only moves a value is left alone, so no
    /// fault moves and no heap cell is shared.
    fn of(i: &Instr) -> Option<(Pure, Reg)> {
        match *i {
            Instr::Bin(op, rd, ra, rb) => {
                let (op, a, b) = match op {
                    BinOp::Div | BinOp::Mod | BinOp::IAdd | BinOp::ISub | BinOp::IMul | BinOp::IDiv | BinOp::IMod => {
                        return None;
                    }
                    BinOp::Add | BinOp::Mul | BinOp::Eq | BinOp::Ne | BinOp::IEq | BinOp::INe => {
                        if reg_label(rb) < reg_label(ra) { (op, rb, ra) } else { (op, ra, rb) }
                    }
                    BinOp::Gt => (BinOp::Lt, rb, ra),
                    BinOp::Ge => (BinOp::Le, rb, ra),
                    BinOp::IGt => (BinOp::ILt, rb, ra),
                    BinOp::IGe => (BinOp::ILe, rb, ra),
                    BinOp::Sub | BinOp::Lt | BinOp::Le | BinOp::ILt | BinOp::ILe => (op, ra, rb),
                };
                Some((Pure::Bin(op, a, b), rd))
            }
            Instr::IsEmpty(rd, rl) => Some((Pure::IsEmpty(rl), rd)),
            _ => None,
        }
    }

    fn operands(self) -> [Option<Reg>; 2] {
        match self {
            Pure::Bin(_, a, b) => [Some(a), Some(b)],
            Pure::IsEmpty(a) => [Some(a), None],
        }
    }
}

/// Within each block, turn a pure computation whose value a register still holds into a `mov` from that
/// register; the next round forwards the copy and removes it. A remembered value is forgotten once its
/// operands or its holder are written, and a `call`, which leaves `rr` and every `Arg` changed, forgets
/// any that names one. A value is never remembered in an `Arg`, since a later read of it would raise its
/// function's native arity, nor in a register the computation overwrote one of its own operands with.
/// `true` if anything changed.
fn eliminate_common_subexprs(work: &mut Work, shape: &Shape) -> bool {
    let leader = block_leaders(work, shape);
    let mut changed = false;
    // `(p, r)`: `r` holds the value of `p`.
    let mut known: Vec<(Pure, Reg)> = Vec::new();
    for (i, instr) in work.code.iter_mut().enumerate() {
        if leader[i] {
            known.clear();
        }
        let pure = Pure::of(instr);
        let mut replaced = false;
        if let Some((p, rd)) = pure
            && let Some(&(_, held)) = known.iter().find(|(q, _)| *q == p)
        {
            *instr = Instr::Mov(rd, held);
            replaced = true;
            changed = true;
        }
        if let Instr::Call(_) = instr {
            let clobbered = |r: Reg| matches!(r, Reg::Rr | Reg::Arg(_));
            known.retain(|(p, held)| !clobbered(*held) && !p.operands().into_iter().flatten().any(clobbered));
        } else if let Some(w) = writes(instr) {
            known.retain(|(p, held)| *held != w && !p.operands().contains(&Some(w)));
        }
        if let Some((p, rd)) = pure
            && !replaced
            && !matches!(rd, Reg::Arg(_))
            && !p.operands().contains(&Some(rd))
        {
            known.push((p, rd));
        }
        if matches!(instr, Instr::Jmp(_) | Instr::Ret | Instr::Halt | Instr::Fail(_)) {
            known.clear();
        }
    }
    changed
}

/// Send each `jmp` and branch whose target is a `jmp` on to where that chain ends, and drop a `jmp` or
/// branch to the next instruction. No jump is retargeted into a chain that comes back on itself, so a
/// loop that never ends still runs through a jump. A branch on an `Arg` stays, since its read sets an
/// arity.
/// `true` if anything changed.
fn thread_jumps(work: &mut Work) -> bool {
    let index: HashMap<&str, usize> = work.labels.iter().map(|(n, i)| (n.as_str(), *i)).collect();
    let resolve = |start: &str| -> Option<String> {
        let mut label = start;
        let mut seen = HashSet::new();
        while let Some(&at) = index.get(label) {
            if !seen.insert(at) {
                return None;
            }
            match work.code.get(at) {
                Some(Instr::Jmp(next)) if index.contains_key(next.as_str()) => label = next,
                _ => break,
            }
        }
        (label != start).then(|| label.to_owned())
    };
    let retarget: Vec<Option<String>> = work
        .code
        .iter()
        .map(|instr| match instr {
            Instr::Jmp(l) | Instr::Jz(_, l) => resolve(l),
            _ => None,
        })
        .collect();
    let keep: Vec<bool> = work
        .code
        .iter()
        .zip(&retarget)
        .enumerate()
        .map(|(i, (instr, to))| {
            let next = |l: &str| index.get(to.as_deref().unwrap_or(l)) == Some(&(i + 1));
            match instr {
                Instr::Jmp(l) => !next(l),
                Instr::Jz(r, l) => matches!(r, Reg::Arg(_)) || !next(l),
                _ => true,
            }
        })
        .collect();
    let changed = retarget.iter().any(Option::is_some) || keep.contains(&false);
    for (instr, to) in work.code.iter_mut().zip(retarget) {
        if let (Instr::Jmp(l) | Instr::Jz(_, l), Some(to)) = (instr, to) {
            *l = to;
        }
    }
    if changed {
        work.compact(&keep);
    }
    changed
}

/// Remove unreachable instructions, `mov r, r`, and each removable instruction whose destination is
/// dead after it. `Some(true)` if anything went; `None` if the program is past the pass's bounds.
fn remove_dead(work: &mut Work) -> Option<bool> {
    let shape = Shape::of(work)?;
    let keep: Vec<bool> = work
        .code
        .iter()
        .enumerate()
        .map(|(i, instr)| {
            if shape.owner[i].is_none() {
                return false;
            }
            match (instr, writes(instr)) {
                (Instr::Mov(d, s), _) if d == s => false,
                (_, Some(d)) if removable(instr) => {
                    reg_label(d).is_some_and(|k| shape.live_out_of(i).binary_search(&k).is_ok())
                }
                _ => true,
            }
        })
        .collect();
    let any = keep.iter().any(|k| !k);
    if any {
        work.compact(&keep);
    }
    Some(any)
}

/// What reaches a function through tail calls: no externally called function, exactly one, or several.
/// A function is externally called when some `call` of it is not in tail position, or sits in a
/// function the entry never calls.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Roots {
    None,
    One(usize),
    Many,
}

impl Roots {
    fn join(self, other: Roots) -> Roots {
        match (self, other) {
            (Roots::None, x) | (x, Roots::None) => x,
            (Roots::One(a), Roots::One(b)) if a == b => self,
            _ => Roots::Many,
        }
    }
}

/// A `call` that returns straight after, through `jmp`s: at `at`, in function `from`, of function `to`,
/// both positions in `Shape::functions` and neither the first.
struct TailCall {
    at: usize,
    from: usize,
    to: usize,
}

/// The position in `shape.functions` of the function `label` is the entry of.
fn function_of(shape: &Shape, index: &HashMap<String, usize>, label: &str) -> Option<usize> {
    index.get(label).and_then(|entry| shape.functions.binary_search(entry).ok())
}

/// Each label's index, the first of a name winning as in `Shape::of`.
fn label_index(labels: &[(String, usize)]) -> HashMap<String, usize> {
    let mut index = HashMap::new();
    for (name, at) in labels {
        index.entry(name.clone()).or_insert(*at);
    }
    index
}

/// Every reachable `call` in tail position between two functions other than the first.
fn tail_calls(work: &Work, shape: &Shape) -> Vec<TailCall> {
    let index = label_index(&work.labels);
    let mut out = Vec::new();
    for (i, instr) in work.code.iter().enumerate() {
        let (Instr::Call(l), Some(from)) = (instr, shape.owner[i]) else { continue };
        let Some(to) = function_of(shape, &index, l) else { continue };
        if from == 0 || to == 0 {
            continue;
        }
        let mut next = i + 1;
        for _ in 0..work.code.len() {
            match work.code.get(next) {
                Some(Instr::Jmp(t)) => match index.get(t.as_str()) {
                    Some(&t) => next = t,
                    None => break,
                },
                Some(Instr::Ret) => {
                    out.push(TailCall { at: i, from, to });
                    break;
                }
                _ => break,
            }
        }
    }
    out
}

/// What turning tail calls into jumps did.
struct TailJumps {
    /// Whether anything changed.
    changed: bool,
    /// Whether a cycle was left only for want of `copies`, which is when the other value of `copies`
    /// gives another program.
    wants_copies: bool,
}

/// Turn tail calls into jumps, so a chain of them runs in one frame. Only `Arg`s are live at an entry,
/// so the frame a tail call would save holds nothing the jump can lose, and the callee's `ret` returns
/// to the caller's caller just as the caller's would have. Both rewrites leave the functions' bodies
/// disjoint, as the native backends need. `rename` first renames each function's `Loc`s apart, which only
/// `share_registers` gains from: without it, apart they take more registers. `None` if a rewrite left a
/// program the pass cannot read.
fn jump_tail_calls(work: &mut Work, shape: &Shape, copies: bool, rename: bool) -> Option<TailJumps> {
    if rename {
        rename_locs_apart(work, shape);
    }
    let absorbed = absorb_single_entry_tail_calls(work, shape);
    let cycles = if absorbed {
        let shape = Shape::of(work)?;
        copy_tail_call_cycles(work, &shape, copies)
    } else {
        copy_tail_call_cycles(work, shape, copies)
    };
    Some(TailJumps { changed: absorbed || cycles.changed, ..cycles })
}

/// Give each function's `Loc`s indices no other function uses, consecutive and in their old order. A
/// body that `jump_tail_calls` joins to another then keeps its registers apart from the other's, where
/// one name in both would be one register to `share_registers`, live in both and colored worse. Each
/// function's `Loc`s are its own, so this only renames, and coloring a function on its own gives
/// what it gave before, since it reads indices only for their order.
fn rename_locs_apart(work: &mut Work, shape: &Shape) {
    let mut locs: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); shape.functions.len()];
    for (i, instr) in work.code.iter().enumerate() {
        let Some(f) = shape.owner[i] else { continue };
        locs[f].extend(reads(instr).into_iter().chain(writes(instr)).filter_map(|r| match r {
            Reg::Loc(n) => Some(n),
            _ => None,
        }));
    }
    // At most three registers an instruction and `MAX_CLEANUP_INSTRS` instructions, so the indices stay
    // far below `u32::MAX`.
    let mut next = 0u32;
    let fresh: Vec<HashMap<u32, u32>> = locs
        .iter()
        .map(|own| {
            own.iter()
                .map(|&n| {
                    next += 1;
                    (n, next - 1)
                })
                .collect()
        })
        .collect();
    for (i, instr) in work.code.iter_mut().enumerate() {
        let Some(f) = shape.owner[i] else { continue };
        for r in regs_mut(instr) {
            if let Reg::Loc(n) = r
                && let Some(&to) = fresh[f].get(n)
            {
                *n = to;
            }
        }
    }
}

/// The first rewrite of `jump_tail_calls`: a tail call becomes a `jmp` to its callee when it is a self
/// call, or when every tail call into the callee comes, through other tail calls, from one externally
/// called function the caller is reached from too. The callee's body then joins that function's, with
/// no other way in. `true` if any call was turned.
fn absorb_single_entry_tail_calls(work: &mut Work, shape: &Shape) -> bool {
    let n = shape.functions.len();
    let index = label_index(&work.labels);
    // The functions the entry calls, directly or not. A call in any other is counted as external, so
    // a function only such a call reaches is never joined into a body something else also enters.
    let mut callees: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, instr) in work.code.iter().enumerate() {
        if let (Instr::Call(l), Some(f)) = (instr, shape.owner[i])
            && let Some(g) = function_of(shape, &index, l)
        {
            callees[f].push(g);
        }
    }
    let mut called = vec![false; n];
    let mut stack = vec![0];
    while let Some(f) = stack.pop() {
        if !std::mem::replace(&mut called[f], true) {
            stack.extend(callees[f].iter().copied());
        }
    }
    let sites: Vec<TailCall> = tail_calls(work, shape).into_iter().filter(|s| called[s.from]).collect();
    let in_tail: HashSet<usize> = sites.iter().map(|s| s.at).collect();
    let mut roots = vec![Roots::None; n];
    for (i, instr) in work.code.iter().enumerate() {
        if let Instr::Call(l) = instr
            && !in_tail.contains(&i)
            && let Some(g) = function_of(shape, &index, l)
        {
            roots[g] = roots[g].join(Roots::One(g));
        }
    }
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for s in &sites {
        out[s.from].push(s.to);
    }
    // Each function's roots change at most twice, so the work list empties.
    let mut pending: Vec<usize> = (0..n).filter(|&f| roots[f] != Roots::None).collect();
    while let Some(f) = pending.pop() {
        for &g in &out[f] {
            let joined = roots[g].join(roots[f]);
            if joined != roots[g] {
                roots[g] = joined;
                pending.push(g);
            }
        }
    }
    let mut turned = false;
    for s in &sites {
        let single = matches!(roots[s.to], Roots::One(_)) && roots[s.from] == roots[s.to];
        if (s.from == s.to || single)
            && let Some(Instr::Call(l)) = work.code.get(s.at)
        {
            work.code[s.at] = Instr::Jmp(l.clone());
            turned = true;
        }
    }
    turned
}

/// The second rewrite of `jump_tail_calls`, for each cycle of tail calls the first left: its tail calls
/// between members become `jmp`s, and each member a `call` still enters gets a copy of the whole cycle
/// as a function of its own; a cycle no call enters is left with no way in. A cycle that needs copies is
/// left as it is where `copies` is false, where its bodies hold another call, or where its copies would
/// pass `MAX_CLEANUP_INSTRS`, shared out in `tail_call_cycles`' order. A copied call would be a new
/// call site, and on the TMs a call costs more the later its site, and enough sites widen the binary
/// field.
fn copy_tail_call_cycles(work: &mut Work, shape: &Shape, copies: bool) -> TailJumps {
    let sites: Vec<TailCall> = tail_calls(work, shape).into_iter().filter(|s| s.from != s.to).collect();
    let n = shape.functions.len();
    let (cycles, cycle_of) = tail_call_cycles(&sites, n);
    let within = |s: &TailCall| cycle_of[s.from].is_some() && cycle_of[s.from] == cycle_of[s.to];
    let jumps: HashSet<usize> = sites.iter().filter(|s| within(s)).map(|s| s.at).collect();
    let index = label_index(&work.labels);
    let mut entered = vec![false; n];
    for (i, instr) in work.code.iter().enumerate() {
        if let (Instr::Call(l), Some(_)) = (instr, shape.owner[i])
            && !jumps.contains(&i)
            && let Some(g) = function_of(shape, &index, l)
        {
            entered[g] = true;
        }
    }
    // Each turned cycle's entered members, the first keeping the cycle's own bodies.
    let mut room = MAX_CLEANUP_INSTRS.saturating_sub(work.code.len());
    let mut turned = vec![false; cycles.len()];
    let mut ways_in: Vec<Vec<usize>> = Vec::new();
    let mut wants_copies = false;
    for (c, members) in cycles.iter().enumerate() {
        let ins: Vec<usize> = members.iter().copied().filter(|&f| entered[f]).collect();
        let owned = |i: usize| shape.owner[i].is_some_and(|f| members.binary_search(&f).is_ok());
        let body = (0..shape.owner.len()).filter(|&i| owned(i)).count();
        let calls_out =
            (0..shape.owner.len()).any(|i| owned(i) && matches!(work.code[i], Instr::Call(_)) && !jumps.contains(&i));
        let cost = ins.len().saturating_sub(1).saturating_mul(body);
        if ins.len() > 1 && (!copies || calls_out) || cost > room {
            // Without copies no turned cycle costs anything, so `room` is what a run with them starts from.
            wants_copies |= ins.len() > 1 && !calls_out && cost <= room;
            ways_in.push(Vec::new());
            continue;
        }
        room -= cost;
        turned[c] = true;
        ways_in.push(ins);
    }
    if !turned.contains(&true) {
        return TailJumps { changed: false, wants_copies };
    }
    for s in sites.iter().filter(|s| within(s)) {
        if cycle_of[s.from].is_some_and(|c| turned[c])
            && let Some(Instr::Call(l)) = work.code.get(s.at)
        {
            work.code[s.at] = Instr::Jmp(l.clone());
        }
    }
    // Every label that names its instruction, the first of a name winning as in `Shape::of`.
    let originals: Vec<(String, usize)> =
        work.labels.iter().filter(|(name, at)| index.get(name) == Some(at)).cloned().collect();
    let named_at = |at: usize| originals.iter().find(|(_, i)| *i == at).map(|(name, _)| name.clone());
    let mut taken: HashSet<String> = work.labels.iter().map(|(name, _)| name.clone()).collect();
    // `entry[f]`: the label a call of member `f` names from now on.
    let mut entry: Vec<Option<String>> = vec![None; n];
    for (members, ins) in cycles.iter().zip(&ways_in) {
        let Some((&first, rest)) = ins.split_first() else { continue };
        entry[first] = named_at(shape.functions[first]);
        let body: Vec<usize> = (0..shape.owner.len())
            .filter(|&i| shape.owner[i].is_some_and(|f| members.binary_search(&f).is_ok()))
            .collect();
        for &f in rest {
            let base = work.code.len();
            let moved: HashMap<usize, usize> = body.iter().enumerate().map(|(k, &i)| (i, base + k)).collect();
            let mut renamed: HashMap<String, String> = HashMap::new();
            for (name, at) in &originals {
                let Some(&to) = moved.get(at) else { continue };
                // Of the first `taken.len() + 1` names, at least one is free.
                let Some(fresh) = (0..=taken.len()).map(|k| format!("{name}.{k}")).find(|l| !taken.contains(l)) else {
                    continue;
                };
                taken.insert(fresh.clone());
                work.labels.push((fresh.clone(), to));
                renamed.insert(name.clone(), fresh);
            }
            for &i in &body {
                let mut instr = work.code[i].clone();
                if let Instr::Jz(_, l) | Instr::Jmp(l) = &mut instr
                    && let Some(to) = renamed.get(l.as_str())
                {
                    to.clone_into(l);
                }
                work.code.push(instr);
                work.origins.push(work.origins[i]);
            }
            entry[f] = named_at(shape.functions[f]).and_then(|name| renamed.get(&name).cloned());
        }
    }
    for instr in &mut work.code {
        if let Instr::Call(l) = instr
            && let Some(to) = function_of(shape, &index, l).and_then(|g| entry[g].clone())
        {
            *l = to;
        }
    }
    TailJumps { changed: true, wants_copies }
}

/// The cycles of `sites`, tail calls between distinct functions, in the order Tarjan's algorithm completes
/// them from the functions in program order, so a program always gets the same copies; each with its
/// members in order of entry, and the cycle each of the `n` functions is in.
fn tail_call_cycles(sites: &[TailCall], n: usize) -> (Vec<Vec<usize>>, Vec<Option<usize>>) {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for s in sites {
        out[s.from].push(s.to);
    }
    let mut cycle_of = vec![None; n];
    let mut cycles: Vec<Vec<usize>> = Vec::new();
    for mut members in strongly_connected(&out) {
        if members.len() < 2 {
            continue;
        }
        members.sort_unstable();
        for &f in &members {
            cycle_of[f] = Some(cycles.len());
        }
        cycles.push(members);
    }
    (cycles, cycle_of)
}

/// The strongly connected components of the graph whose edges from `v` are `out[v]`, by Tarjan's
/// algorithm with an explicit stack, so a long chain of functions cannot overflow the native one.
fn strongly_connected(out: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = out.len();
    let mut order = vec![usize::MAX; n];
    let mut low = vec![0; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut next = 0;
    let mut components = Vec::new();
    for root in 0..n {
        if order[root] != usize::MAX {
            continue;
        }
        order[root] = next;
        low[root] = next;
        next += 1;
        stack.push(root);
        on_stack[root] = true;
        // `(v, k)`: `v` is being visited and `out[v][k]` is its next edge.
        let mut visiting = vec![(root, 0)];
        while let Some(top) = visiting.last_mut() {
            let (v, k) = *top;
            top.1 += 1;
            if let Some(&w) = out[v].get(k) {
                if order[w] == usize::MAX {
                    order[w] = next;
                    low[w] = next;
                    next += 1;
                    stack.push(w);
                    on_stack[w] = true;
                    visiting.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(order[w]);
                }
                continue;
            }
            visiting.pop();
            if let Some(&(u, _)) = visiting.last() {
                low[u] = low[u].min(low[v]);
            }
            if low[v] == order[v] {
                let mut component = Vec::new();
                while let Some(w) = stack.pop() {
                    on_stack[w] = false;
                    component.push(w);
                    if w == v {
                        break;
                    }
                }
                components.push(component);
            }
        }
    }
    components
}

/// Recolour each function's `Loc`s: join the two sides of a `mov` that never interfere, then give each
/// class, in order of its smallest index, the lowest index no interfering class holds. A class's index
/// is at most its smallest member's, so no register's index rises.
fn share_registers(work: &mut Work) -> Option<()> {
    let shape = Shape::of(work)?;
    let mut bodies: Vec<Vec<usize>> = vec![Vec::new(); shape.functions.len()];
    for (i, owner) in shape.owner.iter().enumerate() {
        if let Some(body) = owner.and_then(|f| bodies.get_mut(f)) {
            body.push(i);
        }
    }
    let locs = work.code.iter().flat_map(|i| reads(i).into_iter().chain(writes(i))).filter_map(|r| match r {
        Reg::Loc(n) => Some(n as usize),
        _ => None,
    });
    let mut dense = vec![0; locs.max().map_or(0, |top| top + 1)];
    let rename: Vec<HashMap<u32, u32>> =
        bodies.iter().map(|body| colour(&work.code, &shape, body, &mut dense)).collect();
    let mut keep = vec![true; work.code.len()];
    for (i, instr) in work.code.iter_mut().enumerate() {
        let Some(map) = shape.owner[i].and_then(|f| rename.get(f)) else { continue };
        for r in regs_mut(instr) {
            if let Reg::Loc(n) = r
                && let Some(&to) = map.get(n)
            {
                *n = to;
            }
        }
        if let Instr::Mov(d, s) = instr
            && d == s
        {
            keep[i] = false;
        }
    }
    work.compact(&keep);
    Some(())
}

/// Which registers of one function, numbered densely, hold values that meet, and the classes `join` makes
/// of them, each named by its smallest member. Until the first `join`, a row's first `clean` entries are
/// sorted and without repeats. A class's row is its members' rows together and may repeat; an entry stands
/// for its class.
struct Meets {
    rows: Vec<Vec<usize>>,
    clean: Vec<usize>,
    parent: Vec<usize>,
    /// Pairs of classes `meet` has found to meet, which they do for good, so that copies between the same
    /// two registers read a row once.
    met: HashSet<(usize, usize)>,
}

impl Meets {
    fn new(n: usize) -> Meets {
        Meets { rows: vec![Vec::new(); n], clean: vec![0; n], parent: (0..n).collect(), met: HashSet::new() }
    }

    fn add(&mut self, a: usize, b: usize) {
        if a != b {
            self.push(a, b);
            self.push(b, a);
        }
    }

    /// Put `y` in `x`'s row. Registers mostly arrive in rising order, which keeps a row clean; one out
    /// of order is sorted in once the row has doubled, so repeats cannot outgrow the row.
    fn push(&mut self, x: usize, y: usize) {
        let row = &mut self.rows[x];
        if self.clean[x] == row.len() {
            match row.last() {
                Some(&last) if last == y => return,
                Some(&last) if last > y => {}
                _ => self.clean[x] += 1,
            }
        }
        row.push(y);
        if row.len() >= 2 * self.clean[x] + 32 {
            self.settle(x);
        }
    }

    fn settle(&mut self, x: usize) {
        let row = &mut self.rows[x];
        if self.clean[x] != row.len() {
            row.sort_unstable();
            row.dedup();
            self.clean[x] = row.len();
        }
    }

    /// The class `x` is in.
    fn class(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    /// Whether the classes `a` and `b` meet, read from the shorter of their rows.
    fn meet(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = if self.rows[a].len() <= self.rows[b].len() { (a, b) } else { (b, a) };
        if self.met.contains(&(a.min(b), a.max(b))) {
            return true;
        }
        let row = std::mem::take(&mut self.rows[a]);
        let found = row.iter().any(|&o| self.class(o) == b);
        self.rows[a] = row;
        if found {
            self.met.insert((a.min(b), a.max(b)));
        }
        found
    }

    /// Make the classes `a` and `b` one. The shorter row moves, so an entry moves few times.
    fn join(&mut self, a: usize, b: usize) {
        let (keep, gone) = (a.min(b), a.max(b));
        self.parent[gone] = keep;
        let (mut row, mut moved) = (std::mem::take(&mut self.rows[keep]), std::mem::take(&mut self.rows[gone]));
        if row.len() < moved.len() {
            std::mem::swap(&mut row, &mut moved);
        }
        row.extend(moved);
        self.rows[keep] = row;
    }
}

/// The new index of each `Loc` the instructions `body` of one function name. `dense` is scratch with a
/// slot for every `Loc` index in the program.
fn colour(code: &[Instr], shape: &Shape, body: &[usize], dense: &mut [usize]) -> HashMap<u32, u32> {
    let locs: BTreeSet<u32> = body
        .iter()
        .flat_map(|&i| reads(&code[i]).into_iter().chain(writes(&code[i])))
        .filter_map(|r| if let Reg::Loc(n) = r { Some(n) } else { None })
        .collect();
    let locs: Vec<u32> = locs.into_iter().collect();
    for (k, &n) in locs.iter().enumerate() {
        if let Some(slot) = dense.get_mut(n as usize) {
            *slot = k;
        }
    }
    let dense = &*dense;
    let mut adj = Meets::new(locs.len());
    // Only a register `body` names is looked up, one live in `body` being read in it, so no slot another
    // function left is read.
    let loc = |r: Reg| if let Reg::Loc(n) = r { dense.get(n as usize).copied() } else { None };
    for &i in body {
        let instr = &code[i];
        let Some(d) = writes(instr).and_then(loc) else { continue };
        let copied = if let Instr::Mov(_, s) = instr { loc(*s) } else { None };
        // A kept write lands even when nothing reads it, so it meets everything live after it: all
        // that is live before a successor.
        for &s in &shape.succs[i] {
            for &k in shape.live_in.get(s).into_iter().flatten() {
                if let Some(o) = loc(label_reg(k))
                    && Some(o) != copied
                {
                    adj.add(d, o);
                }
            }
        }
        if !matches!(instr, Instr::Mov(..)) {
            for r in reads(instr) {
                if let Some(o) = loc(r) {
                    adj.add(d, o);
                }
            }
        }
    }
    for &i in body {
        let Instr::Mov(d, s) = &code[i] else { continue };
        let (Some(d), Some(s)) = (loc(*d), loc(*s)) else { continue };
        // Dense ids follow `Loc` order, so a class is named by its smallest register.
        let (a, b) = (adj.class(d), adj.class(s));
        if a != b && !adj.meet(a, b) {
            adj.join(a, b);
        }
    }
    let mut colour_of: Vec<Option<usize>> = vec![None; locs.len()];
    // `taken_by[c]`: the last class with a neighbour coloured `c`. A class has fewer coloured
    // neighbours than there are registers, so its lowest free index has a slot.
    let mut taken_by: Vec<usize> = vec![usize::MAX; locs.len()];
    for root in 0..locs.len() {
        if adj.class(root) != root {
            continue;
        }
        for o in std::mem::take(&mut adj.rows[root]) {
            if let Some(slot) = colour_of[adj.class(o)].and_then(|c| taken_by.get_mut(c)) {
                *slot = root;
            }
        }
        colour_of[root] = taken_by.iter().position(|&by| by != root);
    }
    let mut out = HashMap::new();
    for (k, &n) in locs.iter().enumerate() {
        let root = adj.class(k);
        if let Some(c) = colour_of[root].and_then(|c| u32::try_from(c).ok()) {
            out.insert(n, c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::desugar::desugar;
    use crate::language::{Language, ParseFor};
    use crate::tm::lower_tm::lower_tm_guarded_with;
    use crate::tm::rxm::{DEFAULT_CAPS, run_rxm};
    use crate::tm::symbolic::{RegTapes, SymbolicRun, run_symbolic_program, run_symbolic_program_with};
    use crate::tm::{EncodingKind, TM_DEFAULT_CAPS, TmRun, lower_program_mapped, run_tm_described_program};
    use crate::typeck::result_type;

    /// `code` under `labels`, each instruction its own origin.
    fn lowered(code: Vec<Instr>, labels: &[(&str, usize)]) -> Lowered {
        let origins = (0..u32::try_from(code.len()).unwrap()).collect();
        let labels = labels.iter().map(|(l, i)| ((*l).to_owned(), *i)).collect();
        Lowered { program: Program { code, labels }, origins, synthetic: BTreeSet::new() }
    }

    /// The passes `cleanup_with` runs, in `OptPass::ALL`'s order.
    fn cleanup_passes() -> Vec<OptPass> {
        let alone = |pass| {
            let mut config = OptConfig::default();
            config.enable(pass);
            config
        };
        OptPass::ALL.into_iter().filter(|p| alone(*p).any_cleanup()).collect()
    }

    /// The combination of `cleanup_passes` whose bits `bits` sets.
    fn cleanup_config(bits: u32) -> OptConfig {
        let mut config = OptConfig::default();
        for (k, pass) in cleanup_passes().into_iter().enumerate() {
            if bits & (1 << k) != 0 {
                config.enable(pass);
            }
        }
        config
    }

    /// Every combination of `cleanup_passes`, none first and all last.
    fn every_config() -> Vec<OptConfig> {
        (0..1u32 << cleanup_passes().len()).map(cleanup_config).collect()
    }

    /// The pass would drop `li r9, 9` from any of these programs it took.
    fn dead() -> Instr {
        Instr::Li(Reg::Loc(9), 9)
    }

    #[test]
    fn a_malformed_program_comes_back_unchanged() {
        use Instr::{Call, Halt, Jmp, Li, Mov, Ret};
        let rr = Reg::Rr;
        let past = |n: usize| {
            let mut code = vec![Li(rr, 1)];
            code.extend(std::iter::repeat_n(dead(), n - 2));
            code.push(Halt);
            lowered(code, &[])
        };
        let cases = [
            ("an undefined label", lowered(vec![dead(), Li(rr, 1), Jmp("nowhere".into()), Halt], &[])),
            ("a duplicate label", lowered(vec![dead(), Li(rr, 1), Jmp("a".into()), Halt], &[("a", 3), ("a", 3)])),
            ("a register over the cap", lowered(vec![dead(), Li(Reg::Loc(1_000_000), 1), Li(rr, 1), Halt], &[])),
            ("running off the end", lowered(vec![dead(), Li(rr, 1)], &[])),
            (
                "two functions sharing a body",
                lowered(vec![Call("f".into()), Call("g".into()), Halt, dead(), Li(rr, 1), Ret], &[("f", 3), ("g", 4)]),
            ),
            ("halt in a function", lowered(vec![Call("f".into()), Halt, dead(), Li(rr, 1), Halt], &[("f", 2)])),
            ("an unwritten read", lowered(vec![dead(), Mov(rr, Reg::Loc(3)), Halt], &[])),
            ("one instruction past the limit", past(MAX_CLEANUP_INSTRS + 1)),
        ];
        for (what, input) in cases {
            for config in every_config() {
                let out = cleanup_with(input.clone(), config);
                assert_eq!(out.program, input.program, "{what} under {config:?}");
                assert_eq!(out.origins, input.origins, "{what} under {config:?}");
            }
        }
        let at_the_limit = past(MAX_CLEANUP_INSTRS);
        assert_eq!(cleanup(at_the_limit).program.code, vec![Li(rr, 1), Halt], "the limit itself is cleaned");
    }

    fn arb_reg() -> impl Strategy<Value = Reg> {
        (0u8..8, 0u32..4).prop_map(|(kind, n)| match kind {
            0..=4 => Reg::Loc(n),
            5 | 6 => Reg::Arg(n),
            _ => Reg::Rr,
        })
    }

    /// One instruction of any kind, over labels `a`, `b`, `c` and the undefined `d`.
    fn arb_instr() -> impl Strategy<Value = Instr> {
        let label = prop::sample::select(vec!["a", "b", "c", "d"]).prop_map(str::to_string);
        let ops = vec![
            BinOp::Add,
            BinOp::Sub,
            BinOp::Mul,
            BinOp::Eq,
            BinOp::Ne,
            BinOp::Lt,
            BinOp::Le,
            BinOp::Gt,
            BinOp::Ge,
            BinOp::Div,
            BinOp::Mod,
            BinOp::IAdd,
            BinOp::ISub,
            BinOp::IMul,
            BinOp::IDiv,
            BinOp::IMod,
            BinOp::IEq,
            BinOp::INe,
            BinOp::ILt,
            BinOp::ILe,
            BinOp::IGt,
            BinOp::IGe,
        ];
        let parts = (0u8..26, arb_reg(), arb_reg(), arb_reg(), 0u64..4, label, prop::sample::select(ops));
        parts.prop_map(|(kind, a, b, c, n, l, op)| match kind {
            0..=2 => Instr::Li(a, n),
            3 => Instr::Mov(a, b),
            4 => Instr::Bin(op, a, b, c),
            5 => Instr::Jz(a, l),
            6 => Instr::Jmp(l),
            7 => Instr::Call(l),
            8 => Instr::Ret,
            9 => Instr::Halt,
            10 => Instr::Nil(a),
            11 => Instr::IsEmpty(a, b),
            12..=14 => Instr::Cons(a, b, c),
            15 => Instr::Head(a, b),
            16 => Instr::Tail(a, b),
            17..=19 => Instr::Box(a, b),
            20 => Instr::BoxGet(a, b),
            21 => Instr::BoxSet(a, b),
            22 => Instr::LiInt(a, (n.cast_signed()) - 2),
            23 => Instr::NatToInt(a, b),
            24 => Instr::IntToNat(a, b),
            _ => Instr::Fail("boom".to_string()),
        })
    }

    /// Up to 16 instructions, with labels `a`, `b` and `c` each before an index from 0 to one past the end.
    fn arb_program() -> impl Strategy<Value = Program> {
        let code = prop::collection::vec(arb_instr(), 1..=16);
        (code, prop::array::uniform3(any::<prop::sample::Index>())).prop_map(|(code, at)| {
            let labels = ["a", "b", "c"].into_iter().zip(at).map(|(l, i)| (l.to_string(), i.index(code.len() + 1)));
            Program { labels: labels.collect(), code }
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

        /// Any program at all is cleaned without a panic, under every pass and under a combination of
        /// passes drawn with it, and what comes back still validates where the input did, with one origin
        /// per instruction.
        #[test]
        fn any_program_is_cleaned_without_a_panic(program in arb_program(), bits in 0u32..1 << 8) {
            let input = lowered(program.code, &[]);
            let input = Lowered { program: Program { labels: program.labels, ..input.program }, ..input };
            prop_assert_eq!(cleanup_passes().len(), 8);
            for config in [OptConfig::for_level(OptLevel::O2), cleanup_config(bits)] {
                let out = cleanup_with(input.clone(), config);
                prop_assert_eq!(out.origins.len(), out.program.code.len());
                if input.program.validate().is_empty() {
                    prop_assert!(out.program.validate().is_empty(), "{:?}", config);
                }
            }
        }

        /// Two classes meet when a member of one does a member of the other, however they were joined, and a
        /// class's row names every class it meets and no other.
        #[test]
        fn classes_meet_when_their_members_do(
            edges in prop::collection::vec((0usize..12, 0usize..12), 0..24),
            copies in prop::collection::vec((0usize..12, 0usize..12), 0..40),
        ) {
            let mut adj = Meets::new(12);
            for &(x, y) in &edges {
                adj.add(x, y);
            }
            let neighbours = |adj: &mut Meets, class: usize| -> BTreeSet<usize> {
                let both = edges.iter().flat_map(|&(x, y)| [(x, y), (y, x)]).filter(|(x, y)| x != y);
                both.filter(|&(x, _)| adj.class(x) == class).map(|(_, y)| y).collect::<Vec<_>>()
                    .into_iter().map(|y| adj.class(y)).collect()
            };
            for (x, y) in copies {
                let (a, b) = (adj.class(x), adj.class(y));
                if a == b {
                    continue;
                }
                let meet = neighbours(&mut adj, a).contains(&b);
                prop_assert_eq!(adj.meet(a, b), meet);
                prop_assert_eq!(adj.meet(b, a), meet, "asked again");
                if !meet {
                    adj.join(a, b);
                    prop_assert_eq!((adj.class(x), adj.class(y)), (a.min(b), a.min(b)));
                }
            }
            for class in (0..12).filter(|&x| adj.class(x) == x).collect::<Vec<_>>() {
                let row = adj.rows[class].clone();
                let row: BTreeSet<usize> = row.into_iter().map(|o| adj.class(o)).collect();
                prop_assert_eq!(row, neighbours(&mut adj, class));
            }
        }
    }

    /// `src`, a redextape program, lowered as built and cleaned.
    fn cleaned_source(src: &str) -> Program {
        let (prog, ds) = Language::Redextape.parse(src, ParseFor::Run);
        assert!(ds.is_empty(), "{ds:?}");
        cleanup(lower_program_mapped(&desugar(&prog.unwrap())).unwrap()).program
    }

    /// A constant expression, and one behind a branch taken and one never taken, each fold to an `ili`.
    #[test]
    fn constant_expression_folds_to_two_instructions() {
        for src in ["1 + 2 * 3", "if is_empty([1]) { 9 } else { 3 + 4 }", "if is_empty(nil) { 3 + 4 } else { 9 }"] {
            assert_eq!(cleaned_source(src).code, vec![Instr::LiInt(Reg::Rr, 7), Instr::Halt], "{src}");
        }
    }

    /// `code` under `labels`, ready to rewrite.
    fn work(code: Vec<Instr>, labels: &[(&str, usize)]) -> Work {
        let lowered = lowered(code, labels);
        Work { code: lowered.program.code, origins: lowered.origins, labels: lowered.program.labels }
    }

    #[test]
    fn jump_threading_handles_chains_fallthrough_and_cycles() {
        use Instr::{Halt, Jmp, Jz, Li};
        let (rr, a0) = (Reg::Rr, Reg::Arg(0));
        let labels = |w: &Work| w.labels.iter().map(|(l, i)| (l.clone(), *i)).collect::<Vec<_>>();
        // A jump to a jump goes straight on; the cleaned program is the one live instruction.
        let chain = vec![Li(rr, 1), Jmp("l1".into()), Li(rr, 2), Jmp("l2".into()), Li(rr, 3), Halt];
        let mut w = work(chain.clone(), &[("l1", 3), ("l2", 5)]);
        assert!(thread_jumps(&mut w));
        assert_eq!(w.code[1], Jmp("l2".into()));
        assert_eq!(cleanup(lowered(chain, &[("l1", 3), ("l2", 5)])).program.code, vec![Li(rr, 1), Halt]);
        // So does a branch, and on an `Arg`.
        let mut w = work(
            vec![Jz(a0, "l1".into()), Li(rr, 1), Halt, Jmp("l2".into()), Li(rr, 9), Li(rr, 2), Halt],
            &[("l1", 3), ("l2", 5)],
        );
        assert!(thread_jumps(&mut w));
        assert_eq!(w.code[0], Jz(a0, "l2".into()));
        // A jump or branch to the next instruction goes, the label with it, but not a branch on an `Arg`.
        let mut w = work(vec![Li(rr, 1), Jmp("l".into()), Halt], &[("l", 2)]);
        assert!(thread_jumps(&mut w));
        assert_eq!((labels(&w), w.code), (vec![], vec![Li(rr, 1), Halt]));
        let mut w = work(vec![Li(rr, 1), Jz(rr, "l".into()), Halt], &[("l", 2)]);
        assert!(thread_jumps(&mut w));
        assert_eq!(w.code, vec![Li(rr, 1), Halt]);
        let mut w = work(vec![Li(rr, 1), Jz(a0, "l".into()), Halt], &[("l", 2)]);
        assert!(!thread_jumps(&mut w));
        // No jump is retargeted into a loop of jumps: a jump to itself, two jumps to each other, and a jump
        // into a jump to itself, which keeps its target.
        for (code, at) in [
            (vec![Li(rr, 1), Jmp("l1".into())], vec![("l1", 1)]),
            (vec![Li(rr, 1), Jmp("l2".into()), Li(rr, 2), Jmp("l1".into())], vec![("l1", 1), ("l2", 3)]),
            (
                vec![Li(rr, 1), Jmp("a".into()), Li(rr, 2), Jmp("b".into()), Li(rr, 3), Jmp("b".into())],
                vec![("a", 3), ("b", 5)],
            ),
        ] {
            let mut w = work(code.clone(), &at);
            assert!(!thread_jumps(&mut w));
            assert_eq!(w.code, code);
            let out = cleanup(lowered(code, &at));
            assert!(out.program.validate().is_empty(), "{:?}", out.program);
            assert!(out.program.code.iter().any(|i| matches!(i, Jmp(_))), "{:?}", out.program);
        }
    }

    /// A fold that would drop a read of an `Arg` is not made: `a0 * 0` stays a `mul`, so the function
    /// still reads its argument and keeps its arity natively.
    #[test]
    fn identities_never_drop_arg_reads() {
        use Instr::{Bin, Call, Halt, Li, Ret};
        let (rr, a0, r0, r1) = (Reg::Rr, Reg::Arg(0), Reg::Loc(0), Reg::Loc(1));
        let code = vec![
            Li(a0, 7),
            Call("f".into()),
            Halt,
            Li(r0, 0),
            Bin(BinOp::Mul, r1, a0, r0),
            Call("g".into()),
            Bin(BinOp::Add, rr, rr, r1),
            Ret,
            Li(rr, 2),
            Ret,
        ];
        let out = cleanup(lowered(code, &[("f", 3), ("g", 8)])).program;
        let f = out.label_index("f").unwrap();
        let g = out.label_index("g").unwrap();
        assert!(out.code[f..g].iter().any(|i| reads(i).contains(&a0)), "{:?}", out.code);
        let crate::tm::rxm::RxmRun::Ran(outcome) = run_rxm(&out, DEFAULT_CAPS) else { panic!("{:?}", out.code) };
        assert_eq!(outcome.result, 2);
    }

    /// Steps to the end of `src`'s cleaned program, on rxm and the unary, binary and symbolic TMs, each TM
    /// with full-bank frames.
    fn steps(language: Language, src: &str) -> [u64; 4] {
        let (prog, ds) = language.parse(src, ParseFor::Run);
        assert!(ds.is_empty(), "{ds:?}");
        let prog = prog.unwrap();
        let ty = result_type(&prog).unwrap();
        let cleaned = cleanup(lower_program_mapped(&desugar(&prog)).unwrap()).program;
        let mut cursor = crate::trace::RxmCursor::new(&cleaned, DEFAULT_CAPS);
        for _ in cursor.by_ref() {}
        assert!(matches!(run_rxm(&cleaned, DEFAULT_CAPS), crate::tm::rxm::RxmRun::Ran(_)), "{src}");
        let tm = |kind| {
            let d = run_tm_described_program(&cleaned, kind, ty.clone(), TM_DEFAULT_CAPS).unwrap();
            assert!(matches!(d.run, TmRun::Ran { .. }), "{src}: {:?}", d.run);
            d.steps
        };
        let run = run_symbolic_program(&cleaned, RegTapes::Auto, TM_DEFAULT_CAPS);
        let Ok(SymbolicRun::Ran { steps: symbolic, .. }) = run else { panic!("{src}: {run:?}") };
        [cursor.steps_taken(), tm(EncodingKind::Unary), tm(EncodingKind::Binary), symbolic]
    }

    /// What the pass makes a few programs cost: a move here is a change in what it does.
    #[test]
    fn optimized_step_goldens() {
        let map_fold =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples/map-fold.rxml"))
                .unwrap();
        let cases = [
            (Language::Redextape, "1 + 2 * 3", [2, 68, 13, 2]),
            (
                Language::Redextape,
                "fn go(n, a, b) { if n == 0 { a * 10 + b } else { go(n - 1, b, a) } } go(3, 1, 2)",
                [56, 118643, 15056, 67],
            ),
            (Language::Redextape, "fn f(x) { x + 1 } let a = f(1); let b = f(5); a * 10 + b", [21, 39145, 5151, 35]),
            (Language::Ml, map_fold.as_str(), [603, 1075564, 340191, 3841]),
            // The loop's bound is a copy of a known `i`, and stays a copy that shares `i`'s register.
            (
                Language::Redextape,
                "let i: Nat = 3; let mut s = 0; for i in 0..i { s = s + i; } s + i * 10",
                [33, 35450, 5900, 33],
            ),
            // `List.rev`'s tail call of its helper becomes a jump, and the helper's loop keeps its own
            // registers rather than sharing names with `List.rev`'s.
            (Language::Ml, "let main = List.rev [1; 2; 3]", [109, 40658, 20813, 482]),
            // Two functions that tail-call each other, each called from `$main`, each with a copy of the
            // pair.
            (
                Language::Redextape,
                "fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } } \
                 fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } } is_even(4) && is_odd(5)",
                [96, 32804, 7957, 110],
            ),
        ];
        let got: Vec<[u64; 4]> = cases.iter().map(|(language, src, _)| steps(*language, src)).collect();
        let want: Vec<[u64; 4]> = cases.iter().map(|case| case.2).collect();
        assert_eq!(got, want);
    }

    /// `prog`'s result word on rxm.
    fn result_of(prog: &Program) -> u64 {
        match run_rxm(prog, DEFAULT_CAPS) {
            crate::tm::rxm::RxmRun::Ran(outcome) => outcome.result,
            other => panic!("ran to {other:?}"),
        }
    }

    /// `prog`'s result on the symbolic machine, laid out with the frames `config` picks.
    fn symbolic_result_of(prog: &Program, config: OptConfig) -> u64 {
        match run_symbolic_program_with(prog, config, RegTapes::Auto, TM_DEFAULT_CAPS) {
            Ok(SymbolicRun::Ran { outcome, .. }) => outcome.result,
            other => panic!("ran to {other:?}"),
        }
    }

    /// How many of `prog`'s instructions `which` picks.
    fn count(prog: &Program, which: impl Fn(&Instr) -> bool) -> usize {
        prog.code.iter().filter(|i| which(i)).count()
    }

    /// The instructions reached from `entry` through jumps and branches, calls falling through.
    fn body(prog: &Program, entry: usize) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut stack = vec![entry];
        while let Some(i) = stack.pop() {
            if !seen.insert(i) {
                continue;
            }
            let at = |l: &String| prog.label_index(l).unwrap();
            match &prog.code[i] {
                Instr::Jz(_, l) => stack.extend([i + 1, at(l)]),
                Instr::Jmp(l) => stack.push(at(l)),
                Instr::Ret | Instr::Halt | Instr::Fail(_) => {}
                _ => stack.push(i + 1),
            }
        }
        seen
    }

    /// The bodies of the entry and of every `call` target share no instruction, as the native backends
    /// need.
    fn assert_disjoint(prog: &Program) {
        let mut entries: BTreeSet<usize> = BTreeSet::from([0]);
        entries
            .extend(prog.code.iter().filter_map(|i| if let Instr::Call(l) = i { prog.label_index(l) } else { None }));
        let mut claimed = BTreeSet::new();
        for entry in entries {
            let b = body(prog, entry);
            assert!(b.is_disjoint(&claimed), "the body at {entry} overlaps another");
            claimed.extend(b);
        }
    }

    #[test]
    fn cse_eliminates_duplicate_pure_ops_and_keeps_side_effects() {
        use Instr::{Bin, Box, Call, Cons, Halt, Li, Mov, Nil, Ret};
        let sum_squared = cleaned_source("fn f(a: Nat, b: Nat) { (a + b) * (b + a) } f(3, 4)");
        assert_eq!(count(&sum_squared, |i| matches!(i, Bin(BinOp::Add, ..))), 1, "`a + b` and `b + a` are one sum");
        assert_eq!(result_of(&sum_squared), 49);
        let halves = cleaned_source("fn f(a: Nat, b: Nat) { a / b + a / b } f(6, 2)");
        assert_eq!(count(&halves, |i| matches!(i, Bin(BinOp::Div, ..))), 2, "a `div` can fault");
        assert_eq!(result_of(&halves), 6);
        let turned = cleaned_source(
            "fn f(x: Nat, y: Nat) { let a = x > y; let b = y < x; if a { if b { 1 } else { 2 } } else { 3 } } f(3, 2)",
        );
        assert_eq!(count(&turned, |i| matches!(i, Bin(BinOp::Gt | BinOp::Lt, ..))), 1, "`x > y` is `y < x`");
        assert_eq!(result_of(&turned), 1);
        let empties = cleaned_source(
            "fn f(xs) { let a = is_empty(xs); let b = is_empty(xs); if a { 1 } else if b { 2 } else { 3 } } f([5])",
        );
        assert_eq!(count(&empties, |i| matches!(i, Instr::IsEmpty(..))), 1, "one `is_empty` of `xs`");
        assert_eq!(result_of(&empties), 3);
        let (r0, r1, r2, r3) = (Reg::Loc(0), Reg::Loc(1), Reg::Loc(2), Reg::Loc(3));
        // A sum written over its own operand is not remembered: the `x + b` after `x = x + b` reads the
        // new `x`. The lowering never builds such an `add`; another program may. The operands are
        // copies of `Arg`s, which no fold knows, so both sums stay to be compared.
        let (a0, a1) = (Reg::Arg(0), Reg::Arg(1));
        let grown = vec![
            Li(a0, 3),
            Li(a1, 4),
            Call("f".into()),
            Halt,
            Mov(r0, a0),
            Mov(r1, a1),
            Bin(BinOp::Add, r0, r0, r1),
            Bin(BinOp::Add, r2, r0, r1),
            Mov(Reg::Rr, r2),
            Ret,
        ];
        let grown = cleanup(lowered(grown, &[("f", 4)])).program;
        assert_eq!(count(&grown, |i| matches!(i, Bin(BinOp::Add, ..))), 2, "the second sum reads the new `x`");
        assert_eq!(result_of(&grown), 11);
        // Two cells made from the same values are still two cells, so their pointers differ.
        let cells = vec![Nil(r0), Li(r1, 1), Cons(r2, r1, r0), Cons(r3, r1, r0), Bin(BinOp::Eq, Reg::Rr, r2, r3), Halt];
        let cells = cleanup(lowered(cells, &[])).program;
        assert_eq!(count(&cells, |i| matches!(i, Cons(..))), 2, "a `cons` allocates");
        assert_eq!(result_of(&cells), 0);
        let boxes = vec![Li(r1, 5), Box(r2, r1), Box(r3, r1), Bin(BinOp::Eq, Reg::Rr, r2, r3), Halt];
        let boxes = cleanup(lowered(boxes, &[])).program;
        assert_eq!(count(&boxes, |i| matches!(i, Box(..))), 2, "a `box` allocates");
        assert_eq!(result_of(&boxes), 0);
    }

    #[test]
    fn cross_function_tail_calls_eliminate_frames() {
        let parity = "fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } } \
                      fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } } ";
        let call = |i: &Instr| matches!(i, Instr::Call(_));
        let calls_of = |prog: &Program, name: &str| count(prog, |i| matches!(i, Instr::Call(l) if l.starts_with(name)));
        // One entry: `is_odd` is only ever reached from `is_even`, so it joins `is_even`'s body.
        let single = cleaned_source(&format!("{parity}is_even(4)"));
        assert_eq!(count(&single, call), 1, "only `$main` calls");
        assert_eq!(calls_of(&single, "is_even"), 1);
        assert_eq!(calls_of(&single, "is_odd"), 0);
        assert_eq!(result_of(&single), 1);
        assert_disjoint(&single);
        // Two entries: each gets a copy of the cycle as a function of its own, and neither copy calls.
        let double = cleaned_source(&format!("{parity}is_even(4) && is_odd(5)"));
        assert_eq!(count(&double, call), 2);
        for instr in &double.code {
            if let Instr::Call(l) = instr {
                let entry = double.label_index(l).unwrap();
                assert!(
                    body(&double, entry).iter().all(|&i| !call(&double.code[i])),
                    "the copy at {entry} calls nothing"
                );
            }
        }
        assert_eq!(result_of(&double), 1);
        assert_disjoint(&double);
        // A helper with two callers and no cycle stays a function of its own.
        let shared = cleaned_source("fn g(n) { n + 1 } fn f(n) { g(n * 2) } f(3) + g(1)");
        assert_eq!(calls_of(&shared, "g"), 2, "`f`'s tail call of `g` stays a call");
        assert_eq!(result_of(&shared), 9);
        assert_disjoint(&shared);
    }

    /// A cycle whose copies would take the program past `MAX_CLEANUP_INSTRS` keeps its calls: two
    /// functions that tail-call each other, both called from the entry, each with a body over a third of
    /// the cap, which the copy of `n` each passes on in `a1` keeps live. The pass still runs: the dead
    /// `li` goes.
    #[test]
    fn a_cycle_too_big_to_copy_keeps_its_calls() {
        use Instr::{Bin, Call, Halt, Jz, Li, Mov, Ret};
        let (a0, a1, r0, r1, rr) = (Reg::Arg(0), Reg::Arg(1), Reg::Loc(0), Reg::Loc(1), Reg::Rr);
        // `f(n) = if n == 0 { 1 } else { g(n - 1) }`, and `g` the same with 2 and `f`, each doubling a
        // copy of `n` a third of the cap's times first.
        let member = |done: &str, value: u64, callee: &str| {
            let mut body = vec![Jz(a0, done.into()), Mov(r0, a0)];
            body.extend(std::iter::repeat_n(Bin(BinOp::Add, r0, r0, r0), MAX_CLEANUP_INSTRS / 3));
            body.extend([Mov(a1, r0), Li(r1, 1), Bin(BinOp::Sub, a0, a0, r1), Call(callee.into()), Ret]);
            body.extend([Li(rr, value), Ret]);
            body
        };
        let mut code = vec![
            Li(Reg::Loc(2), 9),
            Li(a0, 1),
            Call("f".into()),
            Mov(r0, rr),
            Li(a0, 1),
            Call("g".into()),
            Bin(BinOp::Add, rr, r0, rr),
            Halt,
        ];
        let f = code.len();
        code.extend(member("f_done", 1, "g"));
        let g = code.len();
        code.extend(member("g_done", 2, "f"));
        let labels = [("f", f), ("f_done", g - 2), ("g", g), ("g_done", code.len() - 2)];
        let input = lowered(code, &labels);
        assert!(input.program.code.len() < MAX_CLEANUP_INSTRS);
        assert_eq!(result_of(&input.program), 3);
        let out = cleanup(input).program;
        assert_eq!(count(&out, |i| matches!(i, Call(_))), 4, "no copy, so both tail calls stay calls");
        assert!(!out.code.iter().any(|i| matches!(i, Li(_, 9))), "the pass ran");
        assert_eq!(result_of(&out), 3);
        assert_disjoint(&out);
    }

    /// Copies that would take the program past `MAX_CLEANUP_LIVE` are not made, and the rest of the
    /// cleanup still runs: two functions that tail-call each other, both called from the entry, each
    /// keeping 200 registers live across a third of the cap's worth of instructions over them. Copied, the
    /// cycle would hold four such bodies.
    #[test]
    fn copies_past_the_liveness_cap_are_dropped_for_the_rest_of_the_cleanup() {
        use Instr::{Bin, Call, Halt, Jz, Li, Mov, Ret};
        let (a0, a1, rr) = (Reg::Arg(0), Reg::Arg(1), Reg::Rr);
        let held = 200u32;
        let acc = Reg::Loc(held + 1);
        let member = |done: &str, value: u64, callee: &str| {
            let mut body = vec![Jz(a0, done.into())];
            body.extend((1..=held).map(|k| Li(Reg::Loc(k), u64::from(k))));
            body.push(Mov(acc, a0));
            body.extend(std::iter::repeat_n(Bin(BinOp::Add, acc, acc, acc), MAX_CLEANUP_LIVE / 600));
            body.extend((1..=held).map(|k| Bin(BinOp::Add, acc, acc, Reg::Loc(k))));
            body.extend([Mov(a1, acc), Li(Reg::Loc(0), 1), Bin(BinOp::Sub, a0, a0, Reg::Loc(0)), Call(callee.into())]);
            body.extend([Ret, Li(rr, value), Ret]);
            body
        };
        let (r0, dead) = (Reg::Loc(0), Reg::Loc(1));
        let mut code = vec![
            Li(dead, 9999),
            Li(a0, 1),
            Call("f".into()),
            Mov(r0, rr),
            Li(a0, 1),
            Call("g".into()),
            Bin(BinOp::Add, rr, r0, rr),
            Halt,
        ];
        let f = code.len();
        code.extend(member("f_done", 1, "g"));
        let g = code.len();
        code.extend(member("g_done", 2, "f"));
        let labels = [("f", f), ("f_done", g - 2), ("g", g), ("g_done", code.len() - 2)];
        let input = lowered(code, &labels);
        assert!(2 * input.program.code.len() < MAX_CLEANUP_INSTRS, "the copies would fit the instruction cap");
        assert_eq!(result_of(&input.program), 3);
        let out = cleanup(input).program;
        assert_eq!(count(&out, |i| matches!(i, Call(_))), 4, "no copy, so both tail calls stay calls");
        assert!(!out.code.iter().any(|i| matches!(i, Li(_, 9999))), "the rest of the cleanup ran");
        assert_eq!(result_of(&out), 3);
    }

    /// A cycle `f`, `g` of call-free functions that tail-call each other, both called from the entry, each
    /// doubling a register `adds` times, beside an `h` that keeps `held` locals live together. Each full-bank
    /// frame saves all `held` of them, and no live-`Loc` frame more than two. It gives 1 + 2 + 3 + `held`.
    fn frames_against_copies(held: u32, adds: usize) -> (Vec<Instr>, [(&'static str, usize); 5]) {
        use Instr::{Bin, Call, Halt, Jz, Li, Mov, Ret};
        let (a0, a1, r0, r1, r2, rr) = (Reg::Arg(0), Reg::Arg(1), Reg::Loc(0), Reg::Loc(1), Reg::Loc(2), Reg::Rr);
        let acc = Reg::Loc(held + 3);
        let member = |done: &str, value: u64, callee: &str| {
            let mut body = vec![Jz(a0, done.into()), Mov(r0, a0)];
            body.extend(std::iter::repeat_n(Bin(BinOp::Add, r0, r0, r0), adds));
            body.extend([Mov(a1, r0), Li(r1, 1), Bin(BinOp::Sub, a0, a0, r1), Call(callee.into()), Ret]);
            body.extend([Li(rr, value), Ret]);
            body
        };
        let mut code = vec![Li(a0, 3), Call("h".into()), Mov(r2, rr), Li(a0, 1), Call("f".into()), Mov(r0, rr)];
        code.extend([Li(a0, 1), Call("g".into()), Bin(BinOp::Add, rr, r0, rr), Bin(BinOp::Add, rr, rr, r2), Halt]);
        let h = code.len();
        code.push(Mov(acc, a0));
        code.extend((3..held + 3).map(|k| Li(Reg::Loc(k), 1)));
        code.extend((3..held + 3).map(|k| Bin(BinOp::Add, acc, acc, Reg::Loc(k))));
        code.extend([Mov(rr, acc), Ret]);
        let f = code.len();
        code.extend(member("f_done", 1, "g"));
        let g = code.len();
        code.extend(member("g_done", 2, "f"));
        let labels = [("h", h), ("f", f), ("f_done", g - 2), ("g", g), ("g_done", code.len() - 2)];
        (code, labels)
    }

    /// Finishing without copies says whether finishing with them would differ: it does for a cycle two
    /// calls enter, and not for one a single call enters.
    #[test]
    fn finishing_without_copies_says_whether_copies_would_differ() {
        let o2 = OptConfig::for_level(OptLevel::O2);
        let (two_ways_in, labels) = frames_against_copies(3, 1);
        let mut one_way_in = two_ways_in.clone();
        let calls_g = one_way_in.iter().position(|i| *i == Instr::Call("g".into())).unwrap();
        one_way_in[calls_g] = Instr::Call("f".into());
        for (code, differs) in [(two_ways_in, true), (one_way_in, false)] {
            let (without, wants_copies) = finished(work(code.clone(), &labels), o2, false);
            let (with, _) = finished(work(code, &labels), o2, true);
            assert_eq!(wants_copies, differs);
            assert_eq!(with.expect("finishes") != without.expect("finishes"), differs);
        }
    }

    /// Copies that would have the live-`Loc` machine refuse a program it builds without them are dropped,
    /// though the full-bank machine refuses both: with 300 locals held, full-bank frames take the machine
    /// past `MAX_MACHINE_STATES` without copies, and the copies take the live-`Loc` machine past it too.
    #[test]
    fn copies_past_the_live_frame_state_ceiling_are_dropped() {
        let (code, labels) = frames_against_copies(300, 6_000);
        let unary = EncodingKind::Unary.at(MIN_FIELD_WIDTH);
        let (copied, _) = finished(work(code.clone(), &labels), OptConfig::for_level(OptLevel::O2), true)
            .0
            .expect("the copies are made");
        assert_eq!(count(&copied, |i| matches!(i, Instr::Call(_))), 3, "copied, both tail calls are jumps");
        let live = |p: &Program| lower_tm_guarded_with(p, &*unary, FrameMode::LiveLocs).is_some();
        assert!(!live(&copied), "copied, the live-`Loc` machine passes the ceiling");
        let out = cleanup(lowered(code, &labels)).program;
        assert_eq!(count(&out, |i| matches!(i, Instr::Call(_))), 5, "no copy, so both tail calls stay calls");
        assert!(lower_tm_guarded(&out, &*unary).is_none(), "the full-bank machine passes the ceiling");
        assert!(live(&out), "the live-`Loc` machine without copies is built");
        assert_eq!(result_of(&out), 306);
    }

    /// The state bound holds copies to the frames they are checked in: with 200 locals held, the full-bank
    /// unary machine builds without copies and passes `MAX_MACHINE_STATES` with them, while the live-`Loc`
    /// one builds either way.
    #[test]
    fn copies_past_the_full_bank_state_ceiling_fail_the_bound_only_in_full_bank_frames() {
        let (code, labels) = frames_against_copies(200, 5_500);
        let unary = EncodingKind::Unary.at(MIN_FIELD_WIDTH);
        let o2 = OptConfig::for_level(OptLevel::O2);
        let (with, _) = finished(work(code.clone(), &labels), o2, true).0.expect("the copies are made");
        let (without, _) = finished(work(code, &labels), o2, false).0.expect("the cleanup finishes");
        assert!(lower_tm_guarded(&without, &*unary).is_some(), "without copies, the full-bank machine is built");
        assert!(lower_tm_guarded(&with, &*unary).is_none(), "copied, the full-bank machine passes the ceiling");
        assert!(lower_tm_guarded_with(&with, &*unary, FrameMode::LiveLocs).is_some(), "copied, the live one fits");
        assert!(!states_still_fit(&with, &without, EncodingKind::Unary, FrameMode::FullBank));
        assert!(states_still_fit(&with, &without, EncodingKind::Unary, FrameMode::LiveLocs));
    }

    /// A config keeps copies its own frames build: with 270 locals held and 800 doublings a member, the copies
    /// take the binary machine past `MAX_MACHINE_STATES` with live-`Loc` frames at a width it builds at
    /// without them, and not with full-bank ones. So `O2` drops them, and `O2` without `live-frames` keeps
    /// them. The symbolic machine builds the copied program with either frames.
    #[test]
    fn copies_are_held_to_the_frames_the_config_picks() {
        let (code, labels) = frames_against_copies(270, 800);
        let o2 = OptConfig::for_level(OptLevel::O2);
        let (with, _) = finished(work(code.clone(), &labels), o2, true).0.expect("the copies are made");
        let (without, _) = finished(work(code.clone(), &labels), o2, false).0.expect("the cleanup finishes");
        assert!(!states_still_fit(&with, &without, EncodingKind::Binary, FrameMode::LiveLocs));
        assert!(states_still_fit(&with, &without, EncodingKind::Binary, FrameMode::FullBank));
        let calls = |config: OptConfig| {
            let out = cleanup_with(lowered(code.clone(), &labels), config).program;
            assert_eq!(result_of(&out), 276, "{config:?}");
            for prog in [&out, &with] {
                assert_eq!(symbolic_result_of(prog, config), 276, "{config:?}");
            }
            count(&out, |i| matches!(i, Instr::Call(_)))
        };
        assert_eq!(calls(o2), 5, "no copy, so both tail calls stay calls");
        let mut full_bank = o2;
        full_bank.disable(OptPass::LiveFrames);
        assert_eq!(calls(full_bank), 3, "copied, both tail calls are jumps");
    }

    /// Copies that would have a TM refuse a program it builds without them are dropped: two functions
    /// that tail-call each other, both called from the entry, whose copies would take the binary machine at
    /// the widest field past `MAX_MACHINE_STATES`.
    #[test]
    fn copies_past_the_tm_state_ceiling_are_dropped() {
        use Instr::{Bin, Call, Halt, Jz, Li, Mov, Ret};
        let (a0, a1, r0, r1, rr) = (Reg::Arg(0), Reg::Arg(1), Reg::Loc(0), Reg::Loc(1), Reg::Rr);
        let member = |done: &str, value: u64, callee: &str| {
            let mut body = vec![Jz(a0, done.into()), Mov(r0, a0)];
            body.extend(std::iter::repeat_n(Bin(BinOp::Add, r0, r0, r0), 2_000));
            body.extend([Mov(a1, r0), Li(r1, 1), Bin(BinOp::Sub, a0, a0, r1), Call(callee.into()), Ret]);
            body.extend([Li(rr, value), Ret]);
            body
        };
        let mut code = vec![
            Li(a0, 1),
            Call("f".into()),
            Mov(r0, rr),
            Li(a0, 1),
            Call("g".into()),
            Bin(BinOp::Add, rr, r0, rr),
            Halt,
        ];
        let f = code.len();
        code.extend(member("f_done", 1, "g"));
        let g = code.len();
        code.extend(member("g_done", 2, "f"));
        let labels = [("f", f), ("f_done", g - 2), ("g", g), ("g_done", code.len() - 2)];
        let wide = EncodingKind::Binary.at(MAX_FIELD_WIDTH);
        let (copied, _) = finished(work(code.clone(), &labels), OptConfig::for_level(OptLevel::O2), true)
            .0
            .expect("the copies are made");
        assert_eq!(count(&copied, |i| matches!(i, Call(_))), 2, "copied, both tail calls are jumps");
        assert!(lower_tm_guarded(&copied, &*wide).is_none(), "copied, the machine passes the ceiling");
        assert_eq!(symbolic_result_of(&copied, OptConfig::default()), 3, "copied, the symbolic machine is built");
        let out = cleanup(lowered(code, &labels)).program;
        assert_eq!(count(&out, |i| matches!(i, Call(_))), 4, "no copy, so both tail calls stay calls");
        assert!(lower_tm_guarded(&out, &*wide).is_some(), "the machine without copies is built");
        assert_eq!(result_of(&out), 3);
        assert_eq!(symbolic_result_of(&out, OptConfig::default()), 3);
    }

    #[test]
    fn dead_faulting_signed_ops_and_conversions_are_preserved() {
        let (a0, a1, r0, r1, r2, rr) = (Reg::Arg(0), Reg::Arg(1), Reg::Loc(0), Reg::Loc(1), Reg::Loc(2), Reg::Rr);
        // Unknown operands: every faulting signed op and conversion must stay even when dead.
        for op in [BinOp::IAdd, BinOp::ISub, BinOp::IMul, BinOp::IDiv, BinOp::IMod] {
            let out = cleanup(lowered(vec![Instr::Bin(op, r2, a0, a1), Instr::Li(rr, 0), Instr::Halt], &[]));
            assert!(
                out.program.code.iter().any(|i| matches!(i, Instr::Bin(got, ..) if *got == op)),
                "{op:?} with unknown operands must be kept when dead"
            );
        }
        let n2i = cleanup(lowered(vec![Instr::NatToInt(r2, a0), Instr::Li(rr, 0), Instr::Halt], &[]));
        assert!(n2i.program.code.iter().any(|i| matches!(i, Instr::NatToInt(..))), "NatToInt must be kept when dead");
        let i2n = cleanup(lowered(vec![Instr::IntToNat(r2, a0), Instr::Li(rr, 0), Instr::Halt], &[]));
        assert!(i2n.program.code.iter().any(|i| matches!(i, Instr::IntToNat(..))), "IntToNat must be kept when dead");

        // Overflowing / faulting constants must NOT fold and must stay when dead.
        let faulting_bins = [
            (BinOp::IAdd, i64::MAX, 1),
            (BinOp::ISub, i64::MIN, 1),
            (BinOp::IMul, i64::MAX, 2),
            (BinOp::IDiv, 1, 0),
            (BinOp::IDiv, i64::MIN, -1),
            (BinOp::IMod, 1, 0),
            (BinOp::IMod, i64::MIN, -1),
        ];
        for (op, x, y) in faulting_bins {
            let out = cleanup(lowered(
                vec![
                    Instr::LiInt(r0, x),
                    Instr::LiInt(r1, y),
                    Instr::Bin(op, r2, r0, r1),
                    Instr::Li(rr, 0),
                    Instr::Halt,
                ],
                &[],
            ));
            assert!(
                out.program.code.iter().any(|i| matches!(i, Instr::Bin(got, ..) if *got == op)),
                "faulting {op:?}({x}, {y}) must not fold and must stay when dead"
            );
        }
        let n2i_fault = cleanup(lowered(
            vec![Instr::Li(r0, (i64::MAX as u64) + 1), Instr::NatToInt(r2, r0), Instr::Li(rr, 0), Instr::Halt],
            &[],
        ));
        assert!(
            n2i_fault.program.code.iter().any(|i| matches!(i, Instr::NatToInt(..))),
            "overflowing NatToInt must stay when dead"
        );
        let i2n_fault =
            cleanup(lowered(vec![Instr::LiInt(r0, -1), Instr::IntToNat(r2, r0), Instr::Li(rr, 0), Instr::Halt], &[]));
        assert!(
            i2n_fault.program.code.iter().any(|i| matches!(i, Instr::IntToNat(..))),
            "negative IntToNat must stay when dead"
        );

        let dead_li_int = cleanup(lowered(vec![Instr::LiInt(r2, -5), Instr::Li(rr, 0), Instr::Halt], &[]));
        assert_eq!(dead_li_int.program.code, vec![Instr::Li(rr, 0), Instr::Halt]);

        for op in [BinOp::IEq, BinOp::INe, BinOp::ILt, BinOp::ILe, BinOp::IGt, BinOp::IGe] {
            let out = cleanup(lowered(vec![Instr::Bin(op, r2, a0, a1), Instr::Li(rr, 0), Instr::Halt], &[]));
            assert_eq!(out.program.code, vec![Instr::Li(rr, 0), Instr::Halt], "{op:?} must be removed when dead");
        }
    }

    #[test]
    fn signed_const_fold_and_cse_preserve_nat_int_separation() {
        let (a0, a1, r0, r1, rr) = (Reg::Arg(0), Reg::Arg(1), Reg::Loc(0), Reg::Loc(1), Reg::Rr);

        // Non-faulting signed arithmetic and conversions fold to the right immediate kind.
        let folded_add = cleanup(lowered(
            vec![Instr::LiInt(r0, -7), Instr::LiInt(r1, 3), Instr::Bin(BinOp::IAdd, rr, r0, r1), Instr::Halt],
            &[],
        ));
        assert_eq!(folded_add.program.code, vec![Instr::LiInt(rr, -4), Instr::Halt]);

        let folded_n2i = cleanup(lowered(vec![Instr::Li(r0, 5), Instr::NatToInt(rr, r0), Instr::Halt], &[]));
        assert_eq!(folded_n2i.program.code, vec![Instr::LiInt(rr, 5), Instr::Halt]);

        let folded_i2n = cleanup(lowered(vec![Instr::LiInt(r0, 5), Instr::IntToNat(rr, r0), Instr::Halt], &[]));
        assert_eq!(folded_i2n.program.code, vec![Instr::Li(rr, 5), Instr::Halt]);

        // `Li(5)` and `LiInt(5)` must stay distinct when propagated to `rr`.
        let nat_mov = cleanup(lowered(vec![Instr::Li(r0, 5), Instr::Mov(rr, r0), Instr::Halt], &[]));
        assert_eq!(nat_mov.program.code, vec![Instr::Li(rr, 5), Instr::Halt]);
        let int_mov = cleanup(lowered(vec![Instr::LiInt(r0, 5), Instr::Mov(rr, r0), Instr::Halt], &[]));
        assert_eq!(int_mov.program.code, vec![Instr::LiInt(rr, 5), Instr::Halt]);

        // Cross-kind ops (`Li` fed to `IAdd` or `LiInt` fed to `Add`) must not fold across kinds,
        // including via algebraic identity rules (`x + 0`, `x * 1`).
        let cross_kind = cleanup(lowered(
            vec![Instr::Li(r0, 5), Instr::Li(r1, 6), Instr::Bin(BinOp::IAdd, rr, r0, r1), Instr::Halt],
            &[],
        ));
        assert!(
            cross_kind.program.code.iter().any(|i| matches!(i, Instr::Bin(BinOp::IAdd, ..))),
            "IAdd on Li operands must not fold as Int"
        );
        let cross_id_signed = cleanup(lowered(
            vec![Instr::Li(r0, 5), Instr::LiInt(r1, 0), Instr::Bin(BinOp::IAdd, rr, r0, r1), Instr::Halt],
            &[],
        ));
        assert!(
            cross_id_signed.program.code.iter().any(|i| matches!(i, Instr::Bin(BinOp::IAdd, ..))),
            "IAdd(Li(5), LiInt(0)) must not fold into Li(5)"
        );
        let cross_id_unsigned = cleanup(lowered(
            vec![Instr::LiInt(r0, -1), Instr::Li(r1, 0), Instr::Bin(BinOp::Add, rr, r0, r1), Instr::Halt],
            &[],
        ));
        assert!(
            cross_id_unsigned.program.code.iter().any(|i| matches!(i, Instr::Bin(BinOp::Add, ..))),
            "Add(LiInt(-1), Li(0)) must not fold into LiInt(-1)"
        );

        // CSE merges pure signed comparisons, keeps `Eq` and `IEq` distinct, and never merges faulting ops.
        let cse_eq_vs_ieq = cleanup(lowered(
            vec![
                Instr::Bin(BinOp::Eq, r0, a0, a1),
                Instr::Bin(BinOp::IEq, r1, a0, a1),
                Instr::Bin(BinOp::Add, rr, r0, r1),
                Instr::Halt,
            ],
            &[],
        ));
        assert!(
            cse_eq_vs_ieq.program.code.iter().any(|i| matches!(i, Instr::Bin(BinOp::Eq, ..)))
                && cse_eq_vs_ieq.program.code.iter().any(|i| matches!(i, Instr::Bin(BinOp::IEq, ..))),
            "Eq and IEq must stay distinct in CSE"
        );
        let cse_cmp = cleanup(lowered(
            vec![
                Instr::Bin(BinOp::ILt, r0, a0, a1),
                Instr::Bin(BinOp::IGt, r1, a1, a0),
                Instr::Bin(BinOp::Add, rr, r0, r1),
                Instr::Halt,
            ],
            &[],
        ));
        assert_eq!(
            cse_cmp.program.code.iter().filter(|i| matches!(i, Instr::Bin(BinOp::ILt | BinOp::IGt, ..))).count(),
            1,
            "a0 < a1 and a1 > a0 should CSE"
        );

        let cse_faulting = cleanup(lowered(
            vec![
                Instr::Bin(BinOp::IAdd, r0, a0, a1),
                Instr::Bin(BinOp::IAdd, r1, a0, a1),
                Instr::Bin(BinOp::IAdd, rr, r0, r1),
                Instr::Halt,
            ],
            &[],
        ));
        assert_eq!(
            cse_faulting.program.code.iter().filter(|i| matches!(i, Instr::Bin(BinOp::IAdd, ..))).count(),
            3,
            "faulting IAdd must never be CSE'd"
        );
    }
}
