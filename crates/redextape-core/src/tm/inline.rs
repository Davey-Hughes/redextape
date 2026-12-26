//! Core -> Core: copy the bodies of small non-recursive functions into the places that call them, a pass
//! `RxmForm::Optimized` runs after `known_closures` and before `defunc` and `lower_rxm`. See
//! `docs/superpowers/specs/2026-12-17-core-inline-direct-calls-design.md`.
//!
//! On the TMs every `call` saves the `Loc`s its caller reads afterwards and every `ret` restores them, and
//! rxm moves each argument into an `Arg` on the way in. A call this pass replaces with the callee's body does
//! neither, and the body then sits where `cleanup` can forward copies through it.
//!
//! **What is a callee.** A `fn` (`LetRec`) or an immutable `let` bound to a lambda whose body does not
//! name the function itself and holds no lambda, `fn`, binding group or `while`. A member of a
//! `LetRecGroup` is mutually recursive by construction and never one. Only a direct call at the callee's
//! own arity is replaced; a function used as a value stays bound for that use.
//!
//! **Strict order.** Arguments are still evaluated once each, left to right, before the body: an argument
//! is put in its parameter's place only when that cannot be told apart from evaluating it first (an
//! immutable variable, or a literal read at most once), and every other is bound by a fresh `let` in
//! argument order, so an argument that faults or assigns still does so, and before the next one runs.
//!
//! **Names.** Every binder is spelled apart first, as `known_closures` does, so a body moved to a call site
//! still reads the variables it read where it was defined, and each copy of a body takes fresh names for
//! the `let`s inside it (`name$i1`, `name$i2`, …).
//!
//! **Ids.** Every node a copy makes takes a fresh id past the input's largest, mapped by `Rewrite::origin`
//! to the source node it copies; a parameter's `let` maps to the call it came from, and the root takes the
//! last id issued, so the ids `defunc` mints after it are new. Every other node keeps its id and maps to
//! itself.
//!
//! **Bounds.** A function the pass copies to more than one call has at most `MAX_MULTI_USE_NODES` nodes;
//! one with a single call, whose definition goes away, has at most `MAX_SINGLE_USE_NODES`. The output
//! has at most `SIZE_FACTOR` times the input's nodes, at most `lower_tm::MAX_MUL_INSTRS` multiplications
//! and `lower_tm::MAX_DIV_INSTRS` divisions where the input had no more, and no copy lands deeper than
//! `MAX_INLINE_DEPTH`. A call past any bound stays a call.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::core::{BinOp, Core, MAX_NODE_ID, NodeGen, NodeId};
use crate::tm::defunc::{max_id, too_deep_node};
use crate::tm::known_closures::{Rewrite, rename_tagged, reserved};
use crate::tm::lower_rxm::MAX_LOWER_DEPTH;
use crate::tm::lower_tm::{MAX_DIV_INSTRS, MAX_MUL_INSTRS};

/// The most nodes a function's body may have to be copied into more than one call.
pub const MAX_MULTI_USE_NODES: usize = 16;
/// The most nodes a function's body may have to be moved into its only call.
pub const MAX_SINGLE_USE_NODES: usize = 48;
/// The output may have this many times the input's nodes. No flat allowance, for `known_closures`'
/// reason: a small program that grows past it grows its machines toward the TMs' state ceiling.
const SIZE_FACTOR: usize = 2;
/// How deep a copied body may reach, leaving `lower_rxm` room for the frames it adds around it.
const MAX_INLINE_DEPTH: u32 = MAX_LOWER_DEPTH - 32;

/// `core` with small direct calls replaced by their callee's body, or `None` when no call was replaced
/// or the input is deeper than `defunc` takes.
#[must_use]
pub fn rewrite(core: &Core) -> Option<Rewrite> {
    if too_deep_node(core).is_some() {
        return None;
    }
    let renamed = rename_tagged(core, "i");
    let mut pre = Pre::default();
    pre.walk(&renamed);
    let input = measure(&renamed);
    let mut inl = Inliner {
        assigned: &pre.assigned,
        candidates: &pre.candidates,
        refs: pre.refs,
        taken: pre.names,
        next_name: 0,
        defs: BTreeMap::new(),
        ids: NodeGen::seeded(max_id(core).saturating_add(1)),
        issued: u64::from(max_id(core)) + 1,
        origin: BTreeMap::new(),
        nodes: input.nodes,
        max_nodes: input.nodes.saturating_mul(SIZE_FACTOR),
        muls: input.muls,
        divs: input.divs,
        inlined: 0,
    };
    let mut out = inl.walk(&renamed, 1);
    if inl.inlined == 0 {
        return None;
    }
    // `defunc` mints ids past its input's largest. A dropped definition can take the largest source id
    // or copy id out of the output, so the root takes the last id: no id `defunc` mints is then one
    // `origin` maps or one the source spells.
    let root = inl.fresh(out.id());
    *out.id_mut() = root;
    Some(Rewrite { core: out, origin: inl.origin })
}

// --- measures --------------------------------------------------------------------------------------

/// What a tree costs: its nodes, and its `Mul`s and `Div`s and `Mod`s, which `lower_tm` bounds.
#[derive(Clone, Copy, Default)]
struct Measure {
    nodes: usize,
    muls: usize,
    divs: usize,
}

/// `core`'s measure, walked with a worklist so a long spine costs no stack.
fn measure(core: &Core) -> Measure {
    let mut m = Measure::default();
    let mut stack = vec![core];
    while let Some(n) = stack.pop() {
        m.nodes += 1;
        match n {
            Core::BinOp(_, BinOp::Mul | BinOp::IMul, ..) => m.muls += 1,
            Core::BinOp(_, BinOp::Div | BinOp::Mod | BinOp::IDiv | BinOp::IMod, ..) => m.divs += 1,
            _ => {}
        }
        n.for_each_child(&mut |c| stack.push(c));
    }
    m
}

/// How many nodes deep `core` reaches, itself counting as one, walked with a worklist.
pub(crate) fn height(core: &Core) -> u32 {
    let mut deepest = 0;
    let mut stack = vec![(core, 1)];
    while let Some((n, d)) = stack.pop() {
        deepest = deepest.max(d);
        n.for_each_child(&mut |c| stack.push((c, d + 1)));
    }
    deepest
}

/// Each `Var` name in `core` with how often it occurs.
fn var_counts(core: &Core, counts: &mut BTreeMap<String, usize>, sign: Sign) {
    let mut stack = vec![core];
    while let Some(n) = stack.pop() {
        if let Core::Var(_, name) = n {
            let c = counts.entry(name.clone()).or_default();
            *c = match sign {
                Sign::Add => *c + 1,
                Sign::Sub => c.saturating_sub(1),
            };
        }
        n.for_each_child(&mut |c| stack.push(c));
    }
}

#[derive(Clone, Copy)]
enum Sign {
    Add,
    Sub,
}

/// Whether `body` holds a construct this pass does not copy: a lambda, a `fn`, a group or a loop.
fn holds_uncopyable(body: &Core) -> bool {
    let mut stack = vec![body];
    while let Some(n) = stack.pop() {
        if matches!(n, Core::Lambda(..) | Core::LetRec { .. } | Core::LetRecGroup(..) | Core::While(..)) {
            return true;
        }
        n.for_each_child(&mut |c| stack.push(c));
    }
    false
}

// --- pre-analysis ----------------------------------------------------------------------------------

/// What the renamed input says before anything moves.
#[derive(Default)]
struct Pre {
    /// Every name a mutable `let` binds or an assignment writes.
    assigned: BTreeSet<String>,
    /// Every function this pass may copy.
    candidates: BTreeSet<String>,
    /// How often each name is read.
    refs: BTreeMap<String, usize>,
    /// Every name the input binds or reads, which a fresh name must miss.
    names: BTreeSet<String>,
}

impl Pre {
    /// Recursive: the input passed `too_deep_node`, so its height is bounded.
    fn walk(&mut self, node: &Core) {
        match node {
            Core::Var(_, name) => {
                *self.refs.entry(name.clone()).or_default() += 1;
                self.names.insert(name.clone());
            }
            Core::Assign(_, name, _) => {
                self.assigned.insert(name.clone());
                self.names.insert(name.clone());
            }
            Core::Let { name, mutable, value, .. } => {
                self.names.insert(name.clone());
                if *mutable {
                    self.assigned.insert(name.clone());
                } else if Self::copyable(name, value) {
                    self.candidates.insert(name.clone());
                }
            }
            Core::LetRec { name, value, .. } => {
                self.names.insert(name.clone());
                if Self::copyable(name, value) {
                    self.candidates.insert(name.clone());
                }
            }
            Core::LetRecGroup(_, bindings, _) => self.names.extend(bindings.iter().map(|(n, _)| n.clone())),
            Core::Lambda(_, params, _) => self.names.extend(params.iter().cloned()),
            _ => {}
        }
        node.for_each_child(&mut |c| self.walk(c));
    }

    /// Whether `value`, bound to `name`, is a lambda this pass may copy: its body names neither the
    /// function (no recursion, renamed apart so any `name` in it is this one) nor holds an uncopyable form.
    fn copyable(name: &str, value: &Core) -> bool {
        let Core::Lambda(_, _, body) = value else { return false };
        let mut reads = BTreeMap::new();
        var_counts(body, &mut reads, Sign::Add);
        !reads.contains_key(name) && !holds_uncopyable(body)
    }
}

// --- the rewrite -----------------------------------------------------------------------------------

/// A function in scope that calls may take the body of: its body as already rewritten, with its costs.
struct Callee {
    params: Vec<String>,
    body: Core,
    measure: Measure,
    height: u32,
    /// How often each parameter is read in `body`.
    uses: Vec<usize>,
}

/// How one argument reaches the body.
enum Pass {
    /// Put in place of every read of its parameter.
    Substitute(Core),
    /// Bound by a fresh `let` of this name, mutable when the body assigns the parameter.
    Bind(String, Core),
}

struct Inliner<'a> {
    assigned: &'a BTreeSet<String>,
    candidates: &'a BTreeSet<String>,
    /// How often each name is read in the tree being built, kept current as reads are copied and dropped.
    refs: BTreeMap<String, usize>,
    taken: BTreeSet<String>,
    next_name: usize,
    defs: BTreeMap<String, Callee>,
    ids: NodeGen,
    /// The next id `ids` hands out, counted wide so the ceiling check cannot wrap.
    issued: u64,
    origin: BTreeMap<NodeId, NodeId>,
    /// The output's size so far, an upper estimate.
    nodes: usize,
    max_nodes: usize,
    muls: usize,
    divs: usize,
    inlined: usize,
}

impl Inliner<'_> {
    /// The source node `id` copies.
    fn source(&self, id: NodeId) -> NodeId {
        self.origin.get(&id).copied().unwrap_or(id)
    }

    /// A node that keeps its id, mapped to itself.
    fn keep(&mut self, id: NodeId) -> NodeId {
        self.origin.entry(id).or_insert(id);
        id
    }

    /// A fresh id copying `of`'s source.
    fn fresh(&mut self, of: NodeId) -> NodeId {
        let src = self.source(of);
        let id = self.ids.fresh();
        self.issued += 1;
        self.origin.insert(id, src);
        id
    }

    /// A fresh spelling of `name` that no binder or read of the program takes.
    fn fresh_name(&mut self, name: &str) -> String {
        loop {
            self.next_name += 1;
            let candidate = format!("{name}$i{}", self.next_name);
            if !reserved(&candidate) && self.taken.insert(candidate.clone()) {
                return candidate;
            }
        }
    }

    /// `node` rewritten, `depth` its depth in the output. Recursive: the input's height is bounded, and a
    /// copied body is built by `copy`, not walked again.
    fn walk(&mut self, node: &Core, depth: u32) -> Core {
        let d = depth + 1;
        match node {
            Core::Nat(id, n) => Core::Nat(self.keep(*id), *n),
            Core::Int(id, n) => Core::Int(self.keep(*id), *n),
            Core::Bool(id, b) => Core::Bool(self.keep(*id), *b),
            Core::Unit(id) => Core::Unit(self.keep(*id)),
            Core::Fail(id, t) => Core::Fail(self.keep(*id), t.clone()),
            Core::Var(id, n) => Core::Var(self.keep(*id), n.clone()),
            // Only λ reads a `Demand`: the strict program goes on without it.
            Core::Demand(_, _, inner) => self.walk(inner, depth),
            Core::Assign(id, n, v) => Core::Assign(self.keep(*id), n.clone(), Box::new(self.walk(v, d))),
            Core::BinOp(id, op, a, b) => {
                Core::BinOp(self.keep(*id), *op, Box::new(self.walk(a, d)), Box::new(self.walk(b, d)))
            }
            Core::If(id, c, t, e) => Core::If(
                self.keep(*id),
                Box::new(self.walk(c, d)),
                Box::new(self.walk(t, d)),
                Box::new(self.walk(e, d)),
            ),
            Core::Seq(id, a, b) => Core::Seq(self.keep(*id), Box::new(self.walk(a, d)), Box::new(self.walk(b, d))),
            Core::While(id, a, b) => Core::While(self.keep(*id), Box::new(self.walk(a, d)), Box::new(self.walk(b, d))),
            Core::Lambda(id, params, body) => {
                Core::Lambda(self.keep(*id), params.clone(), Arc::new(self.walk(body, d)))
            }
            Core::Apply(id, f, args) => {
                let args: Vec<Core> = args.iter().map(|a| self.walk(a, d)).collect();
                if let Core::Var(fid, name) = &**f {
                    match self.inline(*id, name, args, depth) {
                        Ok(body) => body,
                        Err(args) => {
                            Core::Apply(self.keep(*id), Box::new(Core::Var(self.keep(*fid), name.clone())), args)
                        }
                    }
                } else {
                    let f = self.walk(f, d);
                    Core::Apply(self.keep(*id), Box::new(f), args)
                }
            }
            Core::Let { id, name, mutable, value, body } => {
                let value = self.walk(value, d);
                self.bind(*id, name, value, body, d, |id, name, value, body| Core::Let {
                    id,
                    name,
                    mutable: *mutable,
                    value: Box::new(value),
                    body: Box::new(body),
                })
            }
            Core::LetRec { id, name, value, body } => {
                let value = self.walk(value, d);
                self.bind(*id, name, value, body, d, |id, name, value, body| Core::LetRec {
                    id,
                    name,
                    value: Box::new(value),
                    body: Box::new(body),
                })
            }
            Core::LetRecGroup(id, bindings, body) => {
                let bindings = bindings.iter().map(|(n, v)| (n.clone(), self.walk(v, d))).collect();
                Core::LetRecGroup(self.keep(*id), bindings, Box::new(self.walk(body, d)))
            }
        }
    }

    /// A binding whose value is already rewritten: a callee is offered to the calls in its scope while
    /// `body` is rewritten, and its binding is dropped once nothing reads it.
    fn bind(
        &mut self,
        id: NodeId,
        name: &str,
        value: Core,
        body: &Core,
        d: u32,
        build: impl FnOnce(NodeId, String, Core, Core) -> Core,
    ) -> Core {
        let callee = self.candidates.contains(name).then_some(()).and_then(|()| match &value {
            Core::Lambda(_, params, lam_body) => {
                let mut reads = BTreeMap::new();
                var_counts(lam_body, &mut reads, Sign::Add);
                Some(Callee {
                    params: params.to_vec(),
                    body: (**lam_body).clone(),
                    measure: measure(lam_body),
                    height: height(lam_body),
                    uses: params.iter().map(|p| reads.get(p).copied().unwrap_or(0)).collect(),
                })
            }
            _ => None,
        });
        let is_callee = callee.is_some();
        if let Some(callee) = callee {
            self.defs.insert(name.to_owned(), callee);
        }
        let body = self.walk(body, d);
        if is_callee {
            self.defs.remove(name);
            if self.refs.get(name).copied().unwrap_or(0) == 0 {
                let m = measure(&value);
                self.nodes = self.nodes.saturating_sub(m.nodes + 1);
                self.muls = self.muls.saturating_sub(m.muls);
                self.divs = self.divs.saturating_sub(m.divs);
                var_counts(&value, &mut self.refs, Sign::Sub);
                return body;
            }
        }
        build(self.keep(id), name.to_owned(), value, body)
    }

    /// The call `call` of `name` with `args` (already rewritten), as the callee's body, or `args` back when
    /// `name` is no callee in scope or a bound says no. `depth` is the call's depth in the output.
    fn inline(&mut self, call: NodeId, name: &str, args: Vec<Core>, depth: u32) -> Result<Core, Vec<Core>> {
        let Some(callee) = self.defs.get(name) else { return Err(args) };
        if callee.params.len() != args.len() {
            return Err(args);
        }
        // The call is the only read left, so the definition goes once this copy is made: its body moves.
        let single = self.refs.get(name).copied() == Some(1);
        let m = callee.measure;
        let cap = if single { MAX_SINGLE_USE_NODES } else { MAX_MULTI_USE_NODES };
        // A parameter takes its argument in place only when that cannot be told from evaluating it first.
        let substitutes: Vec<bool> = callee
            .params
            .iter()
            .zip(&args)
            .zip(&callee.uses)
            .map(|((p, a), &uses)| {
                !self.assigned.contains(p)
                    && match a {
                        Core::Var(_, v) => !self.assigned.contains(v) && !reserved(v),
                        Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) => uses <= 1,
                        _ => false,
                    }
            })
            .collect();
        let lets = substitutes.iter().filter(|s| !**s).count();
        let reach = args
            .iter()
            .zip(&substitutes)
            .filter(|(_, s)| !**s)
            .map(|(a, _)| height(a))
            .max()
            .unwrap_or(0)
            .max(callee.height);
        let lets_u32 = u32::try_from(lets).unwrap_or(u32::MAX);
        let cost = m.nodes + lets;
        let fits = m.nodes <= cap
            && self.nodes.saturating_add(cost) <= self.max_nodes
            && (single || self.muls + m.muls <= MAX_MUL_INSTRS as usize)
            && (single || self.divs + m.divs <= MAX_DIV_INSTRS as usize)
            && depth.saturating_add(lets_u32).saturating_add(reach) <= MAX_INLINE_DEPTH
            && self.issued + (cost as u64) * 2 < u64::from(MAX_NODE_ID);
        if !fits {
            return Err(args);
        }
        let Some(callee) = self.defs.remove(name) else { return Err(args) };
        let mut map: BTreeMap<String, Pass> = BTreeMap::new();
        let mut order = Vec::new();
        for ((p, a), sub) in callee.params.iter().zip(args).zip(substitutes) {
            if sub {
                map.insert(p.clone(), Pass::Substitute(a));
            } else {
                let fresh = self.fresh_name(p);
                order.push(p.clone());
                map.insert(p.clone(), Pass::Bind(fresh, a));
            }
        }
        let mut locals = Vec::new();
        let mut body = self.copy(&callee.body, &map, &mut locals);
        // The substituted arguments are gone from where they stood; their reads now live in the copy.
        for pass in map.values() {
            if let Pass::Substitute(a) = pass {
                var_counts(a, &mut self.refs, Sign::Sub);
            }
        }
        for p in order.iter().rev() {
            let Some(Pass::Bind(fresh, value)) = map.remove(p) else { continue };
            body = Core::Let {
                id: self.fresh(call),
                name: fresh,
                mutable: self.assigned.contains(p),
                value: Box::new(value),
                body: Box::new(body),
            };
        }
        if let Some(c) = self.refs.get_mut(name) {
            *c = c.saturating_sub(1);
        }
        self.nodes += cost;
        self.muls += m.muls;
        self.divs += m.divs;
        self.inlined += 1;
        self.defs.insert(name.to_owned(), callee);
        Ok(body)
    }

    /// A copy of a callee's `node` with fresh ids, each parameter read as `map` says and each `let` inside
    /// renamed apart (`locals`, innermost last). Recursive over a body `MAX_INLINE_DEPTH` bounds.
    fn copy(&mut self, node: &Core, map: &BTreeMap<String, Pass>, locals: &mut Vec<(String, String)>) -> Core {
        match node {
            Core::Nat(id, n) => Core::Nat(self.fresh(*id), *n),
            Core::Int(id, n) => Core::Int(self.fresh(*id), *n),
            Core::Bool(id, b) => Core::Bool(self.fresh(*id), *b),
            Core::Unit(id) => Core::Unit(self.fresh(*id)),
            Core::Fail(id, t) => Core::Fail(self.fresh(*id), t.clone()),
            Core::Var(id, n) => self.copy_read(*id, n, map, locals),
            Core::Demand(_, _, inner) => self.copy(inner, map, locals),
            Core::Assign(id, n, v) => {
                let target = locals.iter().rev().find(|(from, _)| from == n).map(|(_, l)| l.clone()).or_else(|| {
                    match map.get(n) {
                        Some(Pass::Bind(fresh, _)) => Some(fresh.clone()),
                        _ => None,
                    }
                });
                let id = self.fresh(*id);
                let v = self.copy(v, map, locals);
                Core::Assign(id, target.unwrap_or_else(|| n.clone()), Box::new(v))
            }
            Core::BinOp(id, op, a, b) => {
                let id = self.fresh(*id);
                let a = self.copy(a, map, locals);
                let b = self.copy(b, map, locals);
                Core::BinOp(id, *op, Box::new(a), Box::new(b))
            }
            Core::If(id, c, t, e) => {
                let id = self.fresh(*id);
                let c = self.copy(c, map, locals);
                let t = self.copy(t, map, locals);
                let e = self.copy(e, map, locals);
                Core::If(id, Box::new(c), Box::new(t), Box::new(e))
            }
            Core::Seq(id, a, b) => {
                let id = self.fresh(*id);
                let a = self.copy(a, map, locals);
                let b = self.copy(b, map, locals);
                Core::Seq(id, Box::new(a), Box::new(b))
            }
            Core::Apply(id, f, args) => {
                let id = self.fresh(*id);
                let f = self.copy(f, map, locals);
                let args = args.iter().map(|a| self.copy(a, map, locals)).collect();
                Core::Apply(id, Box::new(f), args)
            }
            Core::Let { id, name, mutable, value, body } => {
                let id = self.fresh(*id);
                let value = self.copy(value, map, locals);
                let fresh = self.local(name, locals);
                let body = self.copy(body, map, locals);
                locals.pop();
                Core::Let { id, name: fresh, mutable: *mutable, value: Box::new(value), body: Box::new(body) }
            }
            Core::While(id, a, b) => {
                let id = self.fresh(*id);
                let a = self.copy(a, map, locals);
                let b = self.copy(b, map, locals);
                Core::While(id, Box::new(a), Box::new(b))
            }
            Core::Lambda(id, params, body) => {
                let id = self.fresh(*id);
                let mark = locals.len();
                let params = params.iter().map(|p| self.local(p, locals)).collect();
                let body = self.copy(body, map, locals);
                locals.truncate(mark);
                Core::Lambda(id, params, Arc::new(body))
            }
            Core::LetRec { id, name, value, body } => {
                let id = self.fresh(*id);
                let name = self.local(name, locals);
                let value = self.copy(value, map, locals);
                let body = self.copy(body, map, locals);
                locals.pop();
                Core::LetRec { id, name, value: Box::new(value), body: Box::new(body) }
            }
            Core::LetRecGroup(id, bindings, body) => {
                let id = self.fresh(*id);
                let mark = locals.len();
                let names: Vec<String> = bindings.iter().map(|(n, _)| self.local(n, locals)).collect();
                let bindings =
                    names.into_iter().zip(bindings).map(|(n, (_, v))| (n, self.copy(v, map, locals))).collect();
                let body = self.copy(body, map, locals);
                locals.truncate(mark);
                Core::LetRecGroup(id, bindings, Box::new(body))
            }
        }
    }

    /// A copied read of `n`: a local of the copy, a parameter's fresh name or argument, or a free name.
    fn copy_read(&mut self, id: NodeId, n: &str, map: &BTreeMap<String, Pass>, locals: &[(String, String)]) -> Core {
        if let Some((_, local)) = locals.iter().rev().find(|(from, _)| from == n) {
            let local = local.clone();
            return Core::Var(self.fresh(id), local);
        }
        match map.get(n) {
            Some(Pass::Bind(fresh, _)) => Core::Var(self.fresh(id), fresh.clone()),
            Some(Pass::Substitute(arg)) => {
                let at = arg.id();
                match arg {
                    Core::Var(_, v) => {
                        *self.refs.entry(v.clone()).or_default() += 1;
                        Core::Var(self.fresh(at), v.clone())
                    }
                    Core::Nat(_, k) => Core::Nat(self.fresh(at), *k),
                    Core::Int(_, k) => Core::Int(self.fresh(at), *k),
                    Core::Bool(_, b) => Core::Bool(self.fresh(at), *b),
                    // `inline` substitutes nothing else.
                    _ => Core::Unit(self.fresh(at)),
                }
            }
            None => {
                *self.refs.entry(n.to_owned()).or_default() += 1;
                Core::Var(self.fresh(id), n.to_owned())
            }
        }
    }

    /// A fresh spelling of the binder `name` for the copy being made, in scope until `locals` drops it.
    fn local(&mut self, name: &str, locals: &mut Vec<(String, String)>) -> String {
        let fresh = self.fresh_name(name);
        locals.push((name.to_owned(), fresh.clone()));
        fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desugar::desugar;
    use crate::language::{Language, Options, ParseFor};
    use crate::tm::decode::decode_tape_ty;
    use crate::tm::rxm::{DEFAULT_CAPS, Instr, Program, RxmRun, decode_rxm_ty_opaque, run_rxm};
    use crate::tm::symbolic::{RegTapes, SymbolicRun, run_symbolic_program};
    use crate::tm::{
        EncodingKind, MachineKind, RxmForm, TM_DEFAULT_CAPS, TmRun, cleanup, known_closures, lower_program,
        lower_program_as, lower_program_mapped, lower_program_mapped_as, run_tm_described_program,
    };
    use crate::ty::Ty;
    use crate::value::Value;

    fn core_in(language: Language, src: &str) -> Core {
        let (prog, ds) = language.parse_with(src, ParseFor::Run, Options::default());
        assert!(ds.is_empty(), "parse errors in {src}: {ds:?}");
        desugar(&prog.unwrap())
    }

    fn core_of(src: &str) -> Core {
        core_in(Language::Redextape, src)
    }

    fn calls(program: &Program) -> usize {
        program.code.iter().filter(|i| matches!(i, Instr::Call(_))).count()
    }

    fn tm_steps(program: &Program, kind: MachineKind) -> u64 {
        match kind {
            MachineKind::Unary | MachineKind::Binary => {
                let encoding = kind.encoding().expect("a char machine");
                let d = run_tm_described_program(program, encoding, Ty::Nat, TM_DEFAULT_CAPS)
                    .unwrap_or_else(|why| panic!("no machine: {why:?}"));
                assert!(matches!(d.run, TmRun::Ran { .. }), "{:?}", d.run);
                d.steps
            }
            MachineKind::Symbolic => symbolic_run(program).1,
        }
    }

    /// `program`'s value and steps on the symbolic TM.
    fn symbolic_run(program: &Program) -> (Value, u64) {
        let run = run_symbolic_program(program, RegTapes::Auto, TM_DEFAULT_CAPS).expect("`Auto` resolves");
        let SymbolicRun::Ran { outcome, steps } = run else { panic!("{run:?}") };
        (decode_rxm_ty_opaque(&outcome, &Ty::Nat).expect("a Nat"), steps)
    }

    fn rxm_run(program: &Program) -> Result<Value, String> {
        match run_rxm(program, DEFAULT_CAPS) {
            RxmRun::Ran(outcome) => Ok(decode_rxm_ty_opaque(&outcome, &Ty::Nat).expect("a Nat")),
            RxmRun::Fault(why) => Err(why),
            RxmRun::HitCap => Err("cap".to_owned()),
        }
    }

    /// `program`'s result as a `Nat` on the binary TM, which the symbolic one must give too, or its fault.
    fn tm_nat(program: &Program) -> Result<Value, String> {
        let d = run_tm_described_program(program, EncodingKind::Binary, Ty::Nat, TM_DEFAULT_CAPS)
            .unwrap_or_else(|why| panic!("no machine: {why:?}"));
        match d.run {
            TmRun::Ran { tapes } => {
                let value = decode_tape_ty(&tapes, &Ty::Nat, &*EncodingKind::Binary.at(64)).expect("a Nat");
                assert_eq!(symbolic_run(program).0, value, "symbolic against binary");
                Ok(value)
            }
            other => Err(format!("{other:?}")),
        }
    }

    /// The rxm `core` lowers to without `inline`: the closure rewrite where it applies, then `cleanup`.
    fn without_inline(core: &Core) -> Program {
        let core = known_closures::rewrite(core).map_or_else(|| core.clone(), |kc| kc.core);
        cleanup::cleanup(lower_program_mapped(&core).unwrap()).program
    }

    fn map_fold() -> Core {
        core_of(include_str!("../../../../web/src/examples/map-fold.rxt"))
    }

    #[test]
    fn small_direct_calls_eliminate_call_instructions() {
        // (source, value, [unary, binary, symbolic] steps of the optimized form)
        let cases: [(Core, u64, [u64; 3]); 3] = [
            (
                core_of("fn sq(x: Nat) { x * x } fn sum_sq(a: Nat, b: Nat) { sq(a) + sq(b) } sum_sq(3, 4)"),
                25,
                [122, 21, 2],
            ),
            (core_of("fn inc(x: Nat) { x + 1 } fn dbl(x: Nat) { x * 2 } dbl(inc(dbl(3)))"), 14, [68, 13, 2]),
            (map_fold(), 9, [64374, 20985, 275]),
        ];
        for (core, value, steps) in cases {
            let before = known_closures::rewrite(&core).map_or_else(|| core.clone(), |kc| kc.core);
            assert!(rewrite(&before).is_some(), "nothing inlined in {core:?}");
            let without = without_inline(&core);
            let with = lower_program_as(&core, RxmForm::Optimized).unwrap();
            assert_eq!(rxm_run(&with), Ok(Value::Nat(value)));
            assert_eq!(rxm_run(&without), Ok(Value::Nat(value)));
            assert!(calls(&with) < calls(&without), "calls {} vs {} without inline", calls(&with), calls(&without));
            for (&kind, pinned) in MachineKind::ALL.iter().zip(steps) {
                let (with, without) = (tm_steps(&with, kind), tm_steps(&without, kind));
                assert_eq!(with, pinned, "{kind:?} steps");
                assert!(with < without, "{kind:?}: {with} steps, {without} without inline");
            }
        }
    }

    #[test]
    fn strict_order_and_mutables_are_preserved() {
        let cases = [
            (core_of("fn sq(x: Nat) { x * x } let mut n: Nat = 1; sq({ n = n + 1; n }) * 10 + n"), Ok(Value::Nat(42))),
            (
                core_of("fn swap_sub(a: Nat, b: Nat) { b - a } let mut n: Nat = 1; swap_sub(n, { n = n + 5; n })"),
                Ok(Value::Nat(5)),
            ),
            (
                core_of("fn k(a: Nat, b: Nat) { a } let mut n: Nat = 1; let r = k(10, { n = n + 4; n }); r + n"),
                Ok(Value::Nat(15)),
            ),
            (core_of("fn k(a: Nat, b: Nat) { a } k(1, 1 / 0)"), Err("division by zero".to_owned())),
            (core_of("fn second(a, b) { b } second(head(nil), 1 / 0)"), Err("head of empty list".to_owned())),
            (
                core_in(Language::C, "nat f(nat x) { x = x + 1; return x; } nat main() { return f(4); }"),
                Ok(Value::Nat(5)),
            ),
        ];
        for (core, want) in cases {
            assert!(rewrite(&core).is_some(), "nothing inlined in {core:?}");
            let program = lower_program_as(&core, RxmForm::Optimized).unwrap();
            assert_eq!(calls(&program), 0);
            assert_eq!(rxm_run(&program), want);
            if let Ok(v) = &want {
                assert_eq!(tm_nat(&program).as_ref(), Ok(v));
            }
        }
    }

    #[test]
    fn recursive_and_mutual_functions_are_not_inlined() {
        for src in [
            "fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } } fact(5)",
            "fn ev(n) { if n == 0 { true } else { od(n - 1) } } fn od(n) { if n == 0 { false } else { ev(n - 1) } } ev(4)",
        ] {
            assert!(rewrite(&core_of(src)).is_none(), "{src}");
        }
    }

    /// A body that loops, or one that makes a closure, stays a call.
    #[test]
    fn loops_and_closure_makers_are_not_inlined() {
        for src in ["fn f(n) { let mut i = 0; while i < n { i = i + 1; } i } f(3)", "fn mk(k) { |x| x + k } mk(2)(3)"] {
            assert!(rewrite(&core_of(src)).is_none(), "{src}");
        }
    }

    #[test]
    fn budgets_prevent_blowup_and_too_large() {
        // (a) Each of f1..f8 calls the next twice: copied out in full, 2^8 copies of f9's body.
        let mut src = String::from("fn f9(x: Nat) { x + 1 } ");
        for i in (1..9).rev() {
            src += &format!("fn f{i}(x: Nat) {{ f{}(x) + f{}(x) }} ", i + 1, i + 1);
        }
        src += "f1(1)";
        let core = core_of(&src);
        let out = rewrite(&core).expect("some calls inlined");
        assert!(measure(&out.core).nodes <= SIZE_FACTOR * measure(&core).nodes);
        let program = lower_program_as(&core, RxmForm::Optimized).unwrap();
        assert_eq!(rxm_run(&program), Ok(Value::Nat(512)));
        // The body bound stops that chain first; 30 calls of a 15-node body meet the growth bound.
        let calls_h: Vec<String> = (1..=30).map(|i| format!("h({i})")).collect();
        let core = core_of(&format!("fn h(x: Nat) {{ x + 1 + 2 + 3 + 4 + 5 + 6 + 7 }} {}", calls_h.join(" + ")));
        let out = rewrite(&core).expect("some calls inlined");
        assert!(measure(&out.core).nodes <= SIZE_FACTOR * measure(&core).nodes);
        let program = lower_program_as(&core, RxmForm::Optimized).unwrap();
        assert!(calls(&program) > 0, "every call copied");
        assert_eq!(rxm_run(&program), Ok(Value::Nat((1..=30).map(|i| i + 28).sum())));

        // (b) 35 copies of `x * x` would pass `lower_tm`'s bound on multiplications.
        let calls_m: Vec<String> = (1..=35).map(|i| format!("m({i})")).collect();
        let core = core_of(&format!("fn m(x: Nat) {{ x * x }} {}", calls_m.join(" + ")));
        let program = lower_program_as(&core, RxmForm::Optimized).unwrap();
        assert_eq!(tm_nat(&program), Ok(Value::Nat((1..=35).map(|i| i * i).sum())));
        let muls = program.code.iter().filter(|i| matches!(i, Instr::Bin(BinOp::Mul, ..))).count();
        assert!(muls <= MAX_MUL_INSTRS as usize, "{muls} multiplications");
        assert!(measure(&rewrite(&core).expect("some calls inlined").core).muls <= MAX_MUL_INSTRS as usize);
        // ... and 25 copies of `x / 2` its bound on divisions.
        let calls_d: Vec<String> = (1..=25).map(|i| format!("d({i})")).collect();
        let core = core_of(&format!("fn d(x: Nat) {{ x / 2 }} {}", calls_d.join(" + ")));
        let program = lower_program_as(&core, RxmForm::Optimized).unwrap();
        assert_eq!(tm_nat(&program), Ok(Value::Nat((1..=25).map(|i| i / 2).sum())));
        let divs = program.code.iter().filter(|i| matches!(i, Instr::Bin(BinOp::Div | BinOp::Mod, ..))).count();
        assert!(divs <= MAX_DIV_INSTRS as usize, "{divs} divisions");

        // (c) 575 calls in a chain as deep as `lower_rxm` takes: the deepest stay calls.
        let core = core_of(&format!("fn g(x) {{ x + 1 }} 0{}", " + g(1)".repeat(575)));
        assert!(lower_program(&core).is_ok());
        let program = lower_program_as(&core, RxmForm::Optimized).expect("not TooDeep");
        assert!((1..575).contains(&calls(&program)), "{} calls", calls(&program));
        assert_eq!(rxm_run(&program), Ok(Value::Nat(1150)));
    }

    /// Every node of `core` by id.
    fn nodes_by_id(core: &Core) -> BTreeMap<NodeId, &Core> {
        let mut out = BTreeMap::new();
        let mut stack = vec![core];
        while let Some(n) = stack.pop() {
            assert!(out.insert(n.id(), n).is_none(), "id {} twice", n.id());
            n.for_each_child(&mut |c| stack.push(c));
        }
        out
    }

    /// Every name `core` binds, once for each binder.
    fn binders(core: &Core) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![core];
        while let Some(n) = stack.pop() {
            match n {
                Core::Let { name, .. } | Core::LetRec { name, .. } => out.push(name.clone()),
                Core::Lambda(_, params, _) => out.extend(params.iter().cloned()),
                Core::LetRecGroup(_, bindings, _) => out.extend(bindings.iter().map(|(name, _)| name.clone())),
                _ => {}
            }
            n.for_each_child(&mut |c| stack.push(c));
        }
        out
    }

    #[test]
    fn origins_name_the_source() {
        let sources = [
            core_of("fn sq(x) { x * x } fn sum_sq(a, b) { sq(a) + sq(b) } sum_sq(3, 4)"),
            core_of("fn add(a, b) { a + b } [1, 2, 3].map(|x| add(x, 1)).sum()"),
            core_of("fn f(x) { let y = x + 1; y * y } f(2) + f(3)"),
            core_of("fn swap_sub(a, b) { b - a } let mut n = 1; swap_sub(n, { n = n + 5; n })"),
            map_fold(),
            // `f` moves into `g`, which nothing calls, so both go, with the largest ids, and `defunc` runs.
            core_of("fn f(x) { x + 1 } fn g(y) { f(y) } head([|x| x + 1])(3)"),
        ];
        for core in sources {
            // Each copy binds its own names, so no two binders of the rewrite share one.
            let before = known_closures::rewrite(&core).map_or_else(|| core.clone(), |kc| kc.core);
            let rw = rewrite(&before).expect("some calls inlined");
            let binders = binders(&rw.core);
            let distinct: BTreeSet<&String> = binders.iter().collect();
            assert_eq!(distinct.len(), binders.len(), "a name bound twice in {binders:?}");
            let source = nodes_by_id(&core);
            let lowered = lower_program_mapped_as(&core, RxmForm::Optimized).unwrap();
            assert!(!lowered.origins.is_empty());
            let mapped: Vec<_> = lowered.synthetic.iter().filter(|id| rw.origin.contains_key(id)).collect();
            assert!(mapped.is_empty(), "defunc minted ids the rewrite maps {mapped:?}");
            let minted: Vec<_> = lowered.synthetic.iter().filter(|id| source.contains_key(id)).collect();
            assert!(minted.is_empty(), "defunc minted source ids {minted:?}");
            for (instr, origin) in lowered.program.code.iter().zip(&lowered.origins) {
                let in_source = source.get(origin);
                assert!(
                    in_source.is_some() != lowered.synthetic.contains(origin),
                    "origin {origin} of {instr:?} is in source and synthetic, or in neither"
                );
                // `defunc`'s dispatch compares tags with `Bin`s of its own.
                if let Instr::Bin(op, ..) = instr
                    && !lowered.synthetic.contains(origin)
                {
                    assert!(
                        matches!(in_source, Some(Core::BinOp(_, o, ..)) if o == op),
                        "{instr:?} maps to {in_source:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn inlines_core_int_literals_and_signed_ops() {
        // `let f = |x| x i+ (-3) in f(-7)`
        let core = Core::Let {
            id: 0,
            name: "f".to_string(),
            mutable: false,
            value: Box::new(Core::Lambda(
                1,
                vec!["x".to_string()].into(),
                Arc::new(Core::BinOp(
                    2,
                    BinOp::IAdd,
                    Box::new(Core::Var(3, "x".to_string())),
                    Box::new(Core::Int(4, -3)),
                )),
            )),
            body: Box::new(Core::Apply(5, Box::new(Core::Var(6, "f".to_string())), vec![Core::Int(7, -7)])),
        };
        let rw = rewrite(&core).expect("direct call with Core::Int inlines");
        let lowered = lower_program_mapped_as(&rw.core, RxmForm::Optimized).expect("lowers");
        let crate::tm::rxm::RxmRun::Ran(out) = crate::tm::rxm::run_rxm(&lowered.program, crate::tm::DEFAULT_CAPS)
        else {
            panic!("expected rxm run");
        };
        assert_eq!(out.result.cast_signed(), -10);
    }
}
