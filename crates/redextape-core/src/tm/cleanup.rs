//! The optimized form of a lowered rxm program: the same value and the same first fault, usually in
//! fewer steps. See `docs/superpowers/specs/2026-12-16-rxm-cleanup-design.md`.
//!
//! Four rewrites, each within one function (index 0, or a `call` target): copies forwarded within a
//! block, dead and unreachable instructions removed, a function's self call in tail position turned
//! into a jump to its own entry, and its `Loc`s shared where their values never meet. An instruction
//! that can fault is never removed or moved, so the first fault stays the first.
//!
//! A program the pass cannot prove it understands comes back unchanged: one `validate` refuses, whose
//! functions share instructions, run past the end or `halt` outside the first, or that reads anything but
//! an `Arg` before writing it in a function. So does one past `MAX_CLEANUP_INSTRS` instructions or
//! `MAX_CLEANUP_LIVE` live registers.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::core::{BinOp, NodeId};
use crate::tm::Lowered;
use crate::tm::rxm::{Instr, Program, Reg, label_reg, reg_label};

/// The most instructions a program may have for the pass to touch it.
pub const MAX_CLEANUP_INSTRS: usize = 100_000;

/// The most live registers, summed over instructions, the liveness analysis may hold.
pub const MAX_CLEANUP_LIVE: usize = 10_000_000;

/// Rounds of copy forwarding and dead code removal. Any round leaves a correct program, so the cap
/// only bounds the work.
const MAX_ROUNDS: usize = 4;

/// `lowered` with its program cleaned up, or `lowered` itself when the pass declines it. `origins` loses
/// the same indices as `program.code`; `synthetic` is left alone.
#[must_use]
pub fn cleanup(lowered: Lowered) -> Lowered {
    match cleaned(&lowered.program, &lowered.origins) {
        Some((program, origins)) => Lowered { program, origins, synthetic: lowered.synthetic },
        None => lowered,
    }
}

fn cleaned(program: &Program, origins: &[NodeId]) -> Option<(Program, Vec<NodeId>)> {
    if program.code.len() > MAX_CLEANUP_INSTRS || origins.len() != program.code.len() {
        return None;
    }
    let mut work = Work { code: program.code.clone(), origins: origins.to_vec(), labels: program.labels.clone() };
    // Checked once on the input; every rewrite keeps what the check established.
    if !program.validate().is_empty() {
        return None;
    }
    for _ in 0..MAX_ROUNDS {
        let shape = Shape::of(&work)?;
        let forwarded = forward_copies(&mut work, &shape);
        let removed = remove_dead(&mut work)?;
        if !forwarded && !removed {
            break;
        }
    }
    let shape = Shape::of(&work)?;
    if jump_self_tail_calls(&mut work, &shape) {
        remove_dead(&mut work)?;
    }
    share_registers(&mut work)?;
    // The rewrites keep every property the check asks for; checking the result again turns a slip
    // into the input coming back rather than a wrong program.
    Shape::of(&work)?;
    let out = Program { code: work.code, labels: work.labels };
    out.validate().is_empty().then_some((out, work.origins))
}

/// A program being rewritten, with each instruction's origin beside it.
struct Work {
    code: Vec<Instr>,
    origins: Vec<NodeId>,
    labels: Vec<(String, usize)>,
}

impl Work {
    /// Drop every instruction `keep` says no to, from `code` and `origins` alike. A label moves to the
    /// next kept instruction, which is where a removed instruction would have fallen through to: only
    /// non-jumps and unreachable instructions are removed. A label nothing names is dropped.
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
        let code = &work.code;
        let n = code.len();
        let mut index: HashMap<&str, usize> = HashMap::new();
        for (name, at) in &work.labels {
            index.entry(name.as_str()).or_insert(*at);
        }
        let target = |i: &Instr| -> Option<usize> { target_label(i).and_then(|l| index.get(l).copied()) };
        let mut entries: BTreeSet<usize> = BTreeSet::from([0]);
        for i in code {
            if let Instr::Call(_) = i {
                entries.insert(target(i)?);
            }
        }
        let functions: Vec<usize> = entries.into_iter().collect();
        let mut succs = vec![Vec::new(); n];
        for (i, instr) in code.iter().enumerate() {
            succs[i] = match instr {
                Instr::Jz(..) => vec![i + 1, target(instr)?],
                Instr::Jmp(_) => vec![target(instr)?],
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

/// The registers `i` reads, `call` aside: `ret` and `halt` read `rr`.
fn reads(i: &Instr) -> Vec<Reg> {
    match i {
        Instr::Mov(_, a)
        | Instr::Jz(a, _)
        | Instr::Head(_, a)
        | Instr::Tail(_, a)
        | Instr::IsEmpty(_, a)
        | Instr::Box(_, a)
        | Instr::BoxGet(_, a) => vec![*a],
        Instr::Bin(_, _, a, b) | Instr::Cons(_, a, b) | Instr::BoxSet(a, b) => vec![*a, *b],
        Instr::Ret | Instr::Halt => vec![Reg::Rr],
        Instr::Li(..) | Instr::Nil(_) | Instr::Jmp(_) | Instr::Call(_) | Instr::Fail(_) => Vec::new(),
    }
}

/// The register `i` writes, `call` aside.
fn writes(i: &Instr) -> Option<Reg> {
    match i {
        Instr::Li(d, _)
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
        Instr::Li(d, _) | Instr::Nil(d) | Instr::Jz(d, _) => vec![d],
        Instr::Mov(d, a)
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
        Instr::Bin(op, ..) => !matches!(op, BinOp::Div | BinOp::Mod),
        Instr::Li(..) | Instr::Mov(..) | Instr::Nil(_) | Instr::Cons(..) | Instr::Box(..) | Instr::IsEmpty(..) => true,
        _ => false,
    }
}

/// Forward `mov`s within each block: a read of `d` after `mov d, s` reads `s` while neither has been
/// written since. Never across an `Arg`, whose reads set a function's arity natively, and never onto an
/// instruction's own destination, which the tape gadgets cannot share with an operand. `true` if
/// anything changed.
fn forward_copies(work: &mut Work, shape: &Shape) -> bool {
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

/// Turn each `call` of a function's own entry that returns straight after, through `jmp`s, into a `jmp`
/// to that entry. Only `Arg`s are live at an entry, so the frame the call would save holds nothing
/// the jump can lose. `true` if any call was turned.
fn jump_self_tail_calls(work: &mut Work, shape: &Shape) -> bool {
    let index: HashMap<&str, usize> = work.labels.iter().map(|(n, i)| (n.as_str(), *i)).collect();
    let mut turned = Vec::new();
    for (i, instr) in work.code.iter().enumerate() {
        let (Instr::Call(l), Some(f)) = (instr, shape.owner[i]) else { continue };
        if index.get(l.as_str()) != shape.functions.get(f) {
            continue;
        }
        let mut next = i + 1;
        for _ in 0..work.code.len() {
            match work.code.get(next) {
                Some(Instr::Jmp(to)) => match index.get(to.as_str()) {
                    Some(&t) => next = t,
                    None => break,
                },
                Some(Instr::Ret) => {
                    turned.push(i);
                    break;
                }
                _ => break,
            }
        }
    }
    for &i in &turned {
        if let Some(Instr::Call(l)) = work.code.get(i) {
            work.code[i] = Instr::Jmp(l.clone());
        }
    }
    !turned.is_empty()
}

/// Recolour each function's `Loc`s: join the two sides of a `mov` that never interfere, then give each
/// class, in order of its smallest index, the lowest index no interfering class holds. A class's index
/// is at most its smallest member's, so no register's index rises.
fn share_registers(work: &mut Work) -> Option<()> {
    let shape = Shape::of(work)?;
    let mut rename: Vec<HashMap<u32, u32>> = vec![HashMap::new(); shape.functions.len()];
    for (f, map) in rename.iter_mut().enumerate() {
        let body: Vec<usize> = (0..work.code.len()).filter(|&i| shape.owner[i] == Some(f)).collect();
        *map = colour(&work.code, &shape, &body);
    }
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

/// The new index of each `Loc` the instructions `body` of one function name.
fn colour(code: &[Instr], shape: &Shape, body: &[usize]) -> HashMap<u32, u32> {
    let locs: BTreeSet<u32> = body
        .iter()
        .flat_map(|&i| reads(&code[i]).into_iter().chain(writes(&code[i])))
        .filter_map(|r| if let Reg::Loc(n) = r { Some(n) } else { None })
        .collect();
    let locs: Vec<u32> = locs.into_iter().collect();
    let dense: HashMap<u32, usize> = locs.iter().enumerate().map(|(k, &n)| (n, k)).collect();
    let mut adj: Vec<HashSet<usize>> = vec![HashSet::new(); locs.len()];
    let mut edge = |a: usize, b: usize| {
        if a != b {
            adj[a].insert(b);
            adj[b].insert(a);
        }
    };
    let loc = |r: Reg| if let Reg::Loc(n) = r { dense.get(&n).copied() } else { None };
    for &i in body {
        let instr = &code[i];
        let Some(d) = writes(instr).and_then(loc) else { continue };
        let copied = if let Instr::Mov(_, s) = instr { loc(*s) } else { None };
        // A kept write lands even when nothing reads it, so it meets everything live after it.
        for k in shape.live_out_of(i) {
            if let Some(o) = loc(label_reg(k))
                && Some(o) != copied
            {
                edge(d, o);
            }
        }
        if !matches!(instr, Instr::Mov(..)) {
            for r in reads(instr) {
                if let Some(o) = loc(r) {
                    edge(d, o);
                }
            }
        }
    }
    let mut parent: Vec<usize> = (0..locs.len()).collect();
    let find = |parent: &mut Vec<usize>, mut x: usize| {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    };
    for &i in body {
        let Instr::Mov(d, s) = &code[i] else { continue };
        let (Some(d), Some(s)) = (loc(*d), loc(*s)) else { continue };
        let (a, b) = (find(&mut parent, d), find(&mut parent, s));
        if a == b || adj[a].contains(&b) {
            continue;
        }
        // Dense ids follow `Loc` order, so the smaller root is the class's smallest register.
        let (keep, gone) = (a.min(b), a.max(b));
        parent[gone] = keep;
        for o in std::mem::take(&mut adj[gone]) {
            adj[o].remove(&gone);
            adj[o].insert(keep);
            adj[keep].insert(o);
        }
    }
    let mut colour_of: Vec<Option<u32>> = vec![None; locs.len()];
    for root in 0..locs.len() {
        if find(&mut parent, root) != root {
            continue;
        }
        let taken: HashSet<u32> = adj[root].iter().filter_map(|&o| colour_of[o]).collect();
        // Of the first `taken.len() + 1` indices, at least one is free.
        let last = u32::try_from(taken.len()).unwrap_or(u32::MAX);
        colour_of[root] = (0..=last).find(|c| !taken.contains(c));
    }
    let mut out = HashMap::new();
    for (k, &n) in locs.iter().enumerate() {
        let root = find(&mut parent, k);
        if let Some(c) = colour_of[root] {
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
    use crate::tm::rxm::{DEFAULT_CAPS, run_rxm};
    use crate::tm::{EncodingKind, TM_DEFAULT_CAPS, TmRun, lower_program_mapped, run_tm_described_program};
    use crate::typeck::result_type;

    /// `code` under `labels`, each instruction its own origin.
    fn lowered(code: Vec<Instr>, labels: &[(&str, usize)]) -> Lowered {
        let origins = (0..u32::try_from(code.len()).unwrap()).collect();
        let labels = labels.iter().map(|(l, i)| ((*l).to_owned(), *i)).collect();
        Lowered { program: Program { code, labels }, origins, synthetic: BTreeSet::new() }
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
            let out = cleanup(input.clone());
            assert_eq!(out.program, input.program, "{what}");
            assert_eq!(out.origins, input.origins, "{what}");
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
        ];
        let parts = (0u8..23, arb_reg(), arb_reg(), arb_reg(), 0u64..4, label, prop::sample::select(ops));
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

        /// Any program at all is cleaned without a panic, and what comes back still validates where the
        /// input did, with one origin per instruction.
        #[test]
        fn any_program_is_cleaned_without_a_panic(program in arb_program()) {
            let input = lowered(program.code, &[]);
            let input = Lowered { program: Program { labels: program.labels, ..input.program }, ..input };
            let out = cleanup(input.clone());
            prop_assert_eq!(out.origins.len(), out.program.code.len());
            if input.program.validate().is_empty() {
                prop_assert!(out.program.validate().is_empty());
            }
        }
    }

    /// Steps to the end of `src`'s cleaned program, on rxm and the unary and binary TMs.
    fn steps(language: Language, src: &str) -> [u64; 3] {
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
        [cursor.steps_taken(), tm(EncodingKind::Unary), tm(EncodingKind::Binary)]
    }

    /// What the pass makes a few programs cost: a move here is a change in what it does.
    #[test]
    fn optimized_step_goldens() {
        let map_fold =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples/map-fold.rxml"))
                .unwrap();
        let cases = [
            (Language::Redextape, "1 + 2 * 3", [6, 1020, 613]),
            (
                Language::Redextape,
                "fn go(n, a, b) { if n == 0 { a * 10 + b } else { go(n - 1, b, a) } } go(3, 1, 2)",
                [56, 37873, 12600],
            ),
            (Language::Redextape, "fn f(x) { x + 1 } let a = f(1); let b = f(5); a * 10 + b", [21, 10048, 3586]),
            (Language::Ml, map_fold.as_str(), [607, 1035051, 340069]),
        ];
        let got: Vec<[u64; 3]> = cases.iter().map(|(language, src, _)| steps(*language, src)).collect();
        let want: Vec<[u64; 3]> = cases.iter().map(|case| case.2).collect();
        assert_eq!(got, want);
    }
}
