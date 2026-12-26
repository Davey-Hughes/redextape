//! Core -> Core: call known closures directly, an opt-in pass in front of `defunc` for `RxmForm::Optimized`.
//!
//! `defunc` turns every function value into a tagged heap cell and every call of one into a dispatch through
//! `$applyN`. Most callees are known where they are called: a lambda or a function name written in place, an
//! immutable `let` bound to one, a parameter that every caller fills with one, or the lambda a curried
//! function's body returns. This pass copies each function once for each pattern of known closures it is
//! called with, so the call inside the copy names its callee, and leaves everything else to `defunc`.
//!
//! **A known closure** is a lambda plus a value for each variable it reads from outside (its captures).
//! Inside the pass it is an abstract value (`Abs::Kn`); its run-time leftovers are the captures that are
//! run-time values, its *leaves*. A copy takes a closure parameter's leaves in at most that parameter's
//! place: none, the one leaf, or one `$cons` list of them, packed once where the closure is made.
//!
//! **Only names that are only called** take one (`Analysis::only_called`): a parameter or an immutable
//! `let` whose every use calls it or hands it to another such name. Any other is a run-time value, and a
//! known closure that reaches it, or any other value position, is written out as a `Lambda` there, for
//! `defunc`. So is every lambda that reads a mutable variable, with the functions that do (`in_place`).
//!
//! **Names.** Every binder is spelled apart first (`rename`), so a capture keeps its meaning when it leaves
//! its scope and a copy keeps its own when it moves to the root. No output binder takes a builtin's name.
//!
//! **Ids.** Every output node takes a fresh id past the input's largest, mapped to the source node it
//! copies (`Rewrite::origin`), so `defunc`'s minted ids never meet a source id.
//!
//! **Bounds.** Input `defunc` would refuse as too deep is refused. A closure bound to a name may nest
//! `MAX_NESTING` deep, and the output may have `SIZE_FACTOR` times the input's nodes. Past either, the name
//! at fault becomes a run-time value and the rewrite starts again, at most `MAX_RESTARTS` times.
//!
//! **The native stack.** Closure bodies written out inside one another are walked inside one another while
//! their heights add up to `MAX_LOWER_DEPTH` at most. A body past that is walked on its own afterwards
//! (`Late`) and put in its place at the end (`Kc::fill`), so no program is refused for the walk's depth:
//! a `let` of a known closure is a level of it and leaves none in the output.
//!
//! **The source's order.** Which name a bound blames, and so what the next try makes a run-time value,
//! depends on what the walk met first. `Kc::in_order` therefore counts nodes, takes copies and stops as if
//! each body left for later had been walked where it stands.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use crate::core::{Core, MAX_NODE_ID, NodeId};
use crate::prelude::BUILTIN_NAMES;
use crate::tm::defunc::{max_id, too_deep_node};
use crate::tm::inline::height;
use crate::tm::lower_rxm::{LowerError, MAX_LOWER_DEPTH, lower_rxm_mapped};
use crate::tm::{Lowered, lower_program_mapped};

/// How deep a closure bound to a name may nest closures in its captures.
const MAX_NESTING: usize = 4;
/// The output may have this many times the input's nodes. No flat allowance: a small program that copies
/// itself past this is one whose copies would grow its machines past the TMs' state ceiling.
const SIZE_FACTOR: usize = 4;
/// How many times a bound may send the rewrite back to the start before the pass gives up.
const MAX_RESTARTS: usize = 8;

/// The rewritten program and, for each of its node ids, the source node it copies.
pub struct Rewrite {
    pub core: Core,
    pub origin: BTreeMap<NodeId, NodeId>,
}

/// `core` lowered with this pass alone, for its own tests: `RxmForm::Optimized` lowers through
/// `tm::lower_optimized_core`, which inlines as well. A program `lower_rxm` takes directly is lowered as built;
/// otherwise the rewrite is lowered when there is one and it lowers, and the as-built lowering answers when it does
/// not.
///
/// # Errors
///
/// As `lower_program_mapped` on `core`: a rewrite that does not lower is dropped, so a program refused in
/// both forms is refused as built.
pub fn lower(core: &Core) -> Result<Lowered, LowerError> {
    match lower_rxm_mapped(core) {
        Ok((program, origins)) => return Ok(Lowered { program, origins, synthetic: BTreeSet::new() }),
        Err(LowerError::Unsupported { .. }) => {}
        Err(e @ LowerError::TooDeep { .. }) => return Err(e),
    }
    let Some(rw) = rewrite(core) else {
        return lower_program_mapped(core);
    };
    match lower_program_mapped(&rw.core) {
        Ok(mut lowered) => {
            for o in &mut lowered.origins {
                if let Some(src) = rw.origin.get(o) {
                    *o = *src;
                }
            }
            Ok(lowered)
        }
        Err(_) => lower_program_mapped(core),
    }
}

/// `core` with every known closure called directly, or `None` when nothing was known (calling a `fn` by
/// name does not count), when the input is too deep, or when the bounds could not be met.
#[must_use]
pub fn rewrite(core: &Core) -> Option<Rewrite> {
    if too_deep_node(core).is_some() {
        return None;
    }
    let renamed = rename(core);
    let an = Analysis::of(&renamed);
    let budget = an.nodes.saturating_mul(SIZE_FACTOR);
    let first_id = max_id(core).saturating_add(1);
    let mut forced: BTreeSet<String> = BTreeSet::new();
    for _ in 0..=MAX_RESTARTS {
        let s = an.only_called(&forced);
        match Kc::new(&an, &s, budget, first_id).run(&renamed) {
            Ok(found) => return found,
            Err(Stop::Fault(name)) if !forced.contains(&name) => {
                forced.insert(name);
            }
            Err(_) => return None,
        }
    }
    None
}

// --- names ---------------------------------------------------------------------------------------

/// Whether `name` is a builtin an output binder must not take: a reference to it would find the binder.
pub(crate) fn reserved(name: &str) -> bool {
    BUILTIN_NAMES.contains(&name) || name.starts_with("$box") || name == "$nil"
}

/// `core` with every binder spelled apart from every other and from every free name. A binder keeps its
/// name the first time; later ones become `name$r1`, `name$r2`, …, which no source or scaffolding name
/// spells (`defunc` spells its own `name$1`). Node ids do not change.
fn rename(core: &Core) -> Core {
    rename_tagged(core, "r")
}

/// `rename`, with later binders spelled `name${tag}1`, `name${tag}2`, …, so a second pass that renames
/// again picks names the first pass's cannot be.
pub(crate) fn rename_tagged(core: &Core, tag: &'static str) -> Core {
    let mut free = BTreeSet::new();
    collect_free(core, &mut Vec::new(), &mut free);
    let mut r = Renamer { taken: free, next: 0, tag };
    r.walk(core, &mut Vec::new())
}

fn collect_free(node: &Core, scope: &mut Vec<String>, free: &mut BTreeSet<String>) {
    let mark = scope.len();
    match node {
        Core::Var(_, n) => {
            if !scope.contains(n) {
                free.insert(n.clone());
            }
        }
        Core::Assign(_, n, v) => {
            if !scope.contains(n) {
                free.insert(n.clone());
            }
            collect_free(v, scope, free);
        }
        Core::Lambda(_, params, body) => {
            scope.extend(params.iter().cloned());
            collect_free(body, scope, free);
        }
        Core::Let { name, value, body, .. } => {
            collect_free(value, scope, free);
            scope.push(name.clone());
            collect_free(body, scope, free);
        }
        Core::LetRec { name, value, body, .. } => {
            scope.push(name.clone());
            collect_free(value, scope, free);
            collect_free(body, scope, free);
        }
        Core::LetRecGroup(_, bindings, body) => {
            scope.extend(bindings.iter().map(|(n, _)| n.clone()));
            for (_, v) in bindings {
                collect_free(v, scope, free);
            }
            collect_free(body, scope, free);
        }
        _ => node.for_each_child(&mut |c| collect_free(c, scope, free)),
    }
    scope.truncate(mark);
}

struct Renamer {
    taken: BTreeSet<String>,
    next: usize,
    tag: &'static str,
}

impl Renamer {
    fn spell(&mut self, name: &str) -> String {
        if !reserved(name) && self.taken.insert(name.to_string()) {
            return name.to_string();
        }
        loop {
            self.next += 1;
            let candidate = format!("{name}${}{}", self.tag, self.next);
            if self.taken.insert(candidate.clone()) {
                return candidate;
            }
        }
    }

    fn get(scope: &[(String, String)], name: &str) -> String {
        scope.iter().rev().find(|(n, _)| n == name).map_or_else(|| name.to_string(), |(_, s)| s.clone())
    }

    fn walk(&mut self, node: &Core, scope: &mut Vec<(String, String)>) -> Core {
        let mark = scope.len();
        let out = match node {
            Core::Nat(id, n) => Core::Nat(*id, *n),
            Core::Int(id, n) => Core::Int(*id, *n),
            Core::Bool(id, b) => Core::Bool(*id, *b),
            Core::Unit(id) => Core::Unit(*id),
            Core::Fail(id, t) => Core::Fail(*id, t.clone()),
            // Only λ reads a `Demand`: the rxm program goes on without it.
            Core::Demand(_, _, inner) => self.walk(inner, scope),
            Core::Var(id, n) => Core::Var(*id, Self::get(scope, n)),
            Core::Assign(id, n, v) => {
                let n = Self::get(scope, n);
                Core::Assign(*id, n, Box::new(self.walk(v, scope)))
            }
            Core::BinOp(id, op, a, b) => {
                Core::BinOp(*id, *op, Box::new(self.walk(a, scope)), Box::new(self.walk(b, scope)))
            }
            Core::If(id, c, t, e) => Core::If(
                *id,
                Box::new(self.walk(c, scope)),
                Box::new(self.walk(t, scope)),
                Box::new(self.walk(e, scope)),
            ),
            Core::Seq(id, a, b) => Core::Seq(*id, Box::new(self.walk(a, scope)), Box::new(self.walk(b, scope))),
            Core::While(id, a, b) => Core::While(*id, Box::new(self.walk(a, scope)), Box::new(self.walk(b, scope))),
            Core::Apply(id, f, args) => {
                let f = self.walk(f, scope);
                let args = args.iter().map(|a| self.walk(a, scope)).collect();
                Core::Apply(*id, Box::new(f), args)
            }
            Core::Lambda(id, params, body) => {
                let params = params
                    .iter()
                    .map(|p| {
                        let s = self.spell(p);
                        scope.push((p.clone(), s.clone()));
                        s
                    })
                    .collect();
                Core::Lambda(*id, params, Arc::new(self.walk(body, scope)))
            }
            Core::Let { id, name, mutable, value, body } => {
                let value = self.walk(value, scope);
                let s = self.spell(name);
                scope.push((name.clone(), s.clone()));
                Core::Let {
                    id: *id,
                    name: s,
                    mutable: *mutable,
                    value: Box::new(value),
                    body: Box::new(self.walk(body, scope)),
                }
            }
            Core::LetRec { id, name, value, body } => {
                let s = self.spell(name);
                scope.push((name.clone(), s.clone()));
                let value = self.walk(value, scope);
                Core::LetRec { id: *id, name: s, value: Box::new(value), body: Box::new(self.walk(body, scope)) }
            }
            Core::LetRecGroup(id, bindings, body) => {
                let names: Vec<String> = bindings
                    .iter()
                    .map(|(n, _)| {
                        let s = self.spell(n);
                        scope.push((n.clone(), s.clone()));
                        s
                    })
                    .collect();
                let bindings = names.into_iter().zip(bindings).map(|(n, (_, v))| (n, self.walk(v, scope))).collect();
                Core::LetRecGroup(*id, bindings, Box::new(self.walk(body, scope)))
            }
        };
        scope.truncate(mark);
        out
    }
}

// --- analysis --------------------------------------------------------------------------------------

/// What a name binds.
#[derive(Clone, Copy)]
enum Binder<'a> {
    /// A lambda's parameter, `depth` lambdas in.
    Param { depth: usize },
    /// A `let`, `depth` lambdas in.
    Let { depth: usize, value: &'a Core, mutable: bool, inner: Option<NodeId> },
    /// A `fn`: its lambda.
    Fn { depth: usize, lam: NodeId },
}

impl Binder<'_> {
    fn depth(self) -> usize {
        match self {
            Binder::Param { depth, .. } | Binder::Let { depth, .. } | Binder::Fn { depth, .. } => depth,
        }
    }
}

/// A lambda of the input: a lambda literal or a `fn`'s value.
struct Lam<'a> {
    params: &'a [String],
    body: &'a Core,
    /// How many lambdas enclose it.
    depth: usize,
    /// The name its copies are spelled after.
    hint: String,
    /// The node a copy's binder copies: the `fn`'s binder, or the lambda itself.
    binder: NodeId,
    /// Whether the hint is a `fn` the output never binds, so a first copy may take its name.
    own_name: bool,
    /// The value variables it reads from outside, its own and those of the functions it names, sorted.
    caps: Vec<String>,
    /// Whether it reads a mutable variable: then it, and any `fn` it is, stays where it stands.
    in_place: bool,
}

/// How a variable is used, for `only_called`.
enum UseCtx<'a> {
    Callee,
    Arg { callee: &'a Core, index: usize, arity: usize },
    Alias(&'a str),
    Other,
}

struct Use<'a> {
    name: &'a str,
    ctx: UseCtx<'a>,
    /// The innermost lambda around the use.
    inner: Option<NodeId>,
}

struct Analysis<'a> {
    binders: BTreeMap<&'a str, Binder<'a>>,
    lams: BTreeMap<NodeId, Lam<'a>>,
    mutable: BTreeSet<&'a str>,
    uses: Vec<Use<'a>>,
    /// Every name a binder takes.
    names: BTreeSet<&'a str>,
    nodes: usize,
}

struct Scan<'a> {
    an: Analysis<'a>,
    stack: Vec<NodeId>,
    /// Per lambda: the value variables read inside it and bound outside it.
    fv: BTreeMap<NodeId, BTreeSet<&'a str>>,
    /// Per lambda: the functions named inside it.
    refs: BTreeMap<NodeId, BTreeSet<&'a str>>,
}

impl<'a> Analysis<'a> {
    fn of(core: &'a Core) -> Analysis<'a> {
        let mut scan = Scan {
            an: Analysis {
                binders: BTreeMap::new(),
                lams: BTreeMap::new(),
                mutable: BTreeSet::new(),
                uses: Vec::new(),
                names: BTreeSet::new(),
                nodes: 0,
            },
            stack: Vec::new(),
            fv: BTreeMap::new(),
            refs: BTreeMap::new(),
        };
        scan.declare(core, None);
        scan.walk(core);
        let Scan { mut an, fv, refs, .. } = scan;
        an.close_caps(&fv, &refs);
        an
    }

    fn lam(&self, id: NodeId) -> Option<&Lam<'a>> {
        self.lams.get(&id)
    }

    /// The lambda of the `fn` `name` binds.
    fn fn_lam(&self, name: &str) -> Option<NodeId> {
        match self.binders.get(name) {
            Some(Binder::Fn { lam, .. }) => Some(*lam),
            _ => None,
        }
    }

    fn is_mutable(&self, name: &str) -> bool {
        self.mutable.contains(name)
    }

    /// Each lambda's captures: what it reads from outside, and what the functions it names read from
    /// outside it, to a fixpoint (a function's captures come with its name).
    fn close_caps(&mut self, fv: &BTreeMap<NodeId, BTreeSet<&'a str>>, refs: &BTreeMap<NodeId, BTreeSet<&'a str>>) {
        let ids: Vec<NodeId> = self.lams.keys().copied().collect();
        let mut caps: BTreeMap<NodeId, BTreeSet<&'a str>> =
            ids.iter().map(|id| (*id, fv.get(id).cloned().unwrap_or_default())).collect();
        loop {
            let mut changed = false;
            for id in &ids {
                let depth = self.lams.get(id).map_or(0, |l| l.depth);
                let mut add = Vec::new();
                for f in refs.get(id).into_iter().flatten() {
                    let Some(Binder::Fn { lam, .. }) = self.binders.get(f) else { continue };
                    for c in caps.get(lam).into_iter().flatten() {
                        // A capture of the named function bound inside this lambda is not one of its own.
                        if self.binders.get(c).is_some_and(|b| b.depth() <= depth) {
                            add.push(*c);
                        }
                    }
                }
                let mine = caps.entry(*id).or_default();
                for c in add {
                    changed |= mine.insert(c);
                }
            }
            if !changed {
                break;
            }
        }
        for (id, set) in caps {
            if let Some(l) = self.lams.get_mut(&id) {
                l.in_place = set.iter().any(|c| self.mutable.contains(c));
                l.caps = set.into_iter().map(str::to_string).collect();
            }
        }
    }

    /// The names that may take a known closure: parameters and immutable `let`s, less `forced`, whose
    /// every use calls them or hands them to another such name (the greatest such set).
    fn only_called(&self, forced: &BTreeSet<String>) -> BTreeSet<String> {
        let mut s: BTreeSet<String> = self
            .binders
            .iter()
            .filter(|(n, b)| {
                matches!(b, Binder::Param { .. } | Binder::Let { mutable: false, .. })
                    && !self.mutable.contains(*n)
                    && !forced.contains(**n)
            })
            .map(|(n, _)| (*n).to_string())
            .collect();
        loop {
            let mut drop = Vec::new();
            for u in &self.uses {
                if s.contains(u.name) && !self.use_ok(u, &s) {
                    drop.push(u.name);
                }
            }
            if drop.is_empty() {
                return s;
            }
            for n in drop {
                s.remove(n);
            }
        }
    }

    fn use_ok(&self, u: &Use<'a>, s: &BTreeSet<String>) -> bool {
        match &u.ctx {
            UseCtx::Callee => true,
            UseCtx::Arg { callee, index, arity } => {
                self.resolve(callee, s).and_then(|l| self.lam(l)).is_some_and(|l| {
                    l.params.len() == *arity && l.params.get(*index).is_some_and(|p| s.contains(p.as_str()))
                })
            }
            UseCtx::Alias(y) => s.contains(*y),
            UseCtx::Other => false,
        }
    }

    /// The lambda a callee is when the program text alone says so.
    fn resolve(&self, callee: &Core, s: &BTreeSet<String>) -> Option<NodeId> {
        let mut cur = callee;
        // Each step moves into a strictly smaller subterm or a `let`'s value, which is smaller than the
        // `let`, so the walk ends; the fuel bounds it anyway.
        for _ in 0..10_000 {
            match cur {
                Core::Var(_, n) => match self.binders.get(n.as_str())? {
                    Binder::Fn { lam, .. } => return self.lam(*lam).filter(|l| !l.in_place).map(|_| *lam),
                    Binder::Let { value, mutable: false, .. } if s.contains(n.as_str()) => cur = value,
                    _ => return None,
                },
                Core::Lambda(id, ..) => return self.lam(*id).filter(|l| !l.in_place).map(|_| *id),
                Core::Apply(_, f, args) => {
                    let l = self.lam(self.resolve(f, s)?)?;
                    if l.params.len() != args.len() {
                        return None;
                    }
                    let Core::Lambda(inner, ..) = l.body else { return None };
                    return self.lam(*inner).filter(|l| !l.in_place).map(|_| *inner);
                }
                Core::Let { mutable: false, body, .. } | Core::LetRec { body, .. } | Core::LetRecGroup(_, _, body) => {
                    cur = body;
                }
                _ => return None,
            }
        }
        None
    }

    /// Whether a `let` name is handed on or read inside another lambda: then a closure it takes is
    /// packed once, at the `let`.
    fn handed(&self, name: &str) -> bool {
        let Some(Binder::Let { inner, .. }) = self.binders.get(name) else { return true };
        self.uses.iter().filter(|u| u.name == name).any(|u| !matches!(u.ctx, UseCtx::Callee) || u.inner != *inner)
    }
}

impl<'a> Scan<'a> {
    /// Register every binder and lambda, depth-first, before any use is read.
    fn declare(&mut self, node: &'a Core, hint: Option<(&'a str, NodeId, bool)>) {
        self.an.nodes += 1;
        let depth = self.stack.len();
        let inner = self.stack.last().copied();
        match node {
            Core::Lambda(id, params, body) => {
                let (name, binder, own) = hint.unwrap_or(("$known", *id, false));
                self.an.lams.insert(
                    *id,
                    Lam {
                        params,
                        body,
                        depth,
                        hint: name.to_string(),
                        binder,
                        own_name: own,
                        caps: Vec::new(),
                        in_place: false,
                    },
                );
                self.stack.push(*id);
                for p in params.iter() {
                    self.an.binders.insert(p, Binder::Param { depth: depth + 1 });
                    self.an.names.insert(p);
                }
                // A curried function's inner lambdas are copied under its name too.
                let inner_hint = hint.map(|(n, _, own)| (n, *id, own));
                match body.as_ref() {
                    Core::Lambda(..) => self.declare(body, inner_hint),
                    _ => self.declare(body, None),
                }
                self.stack.pop();
            }
            Core::Let { name, value, body, mutable, .. } => {
                self.an.binders.insert(name, Binder::Let { depth, value, mutable: *mutable, inner });
                self.an.names.insert(name);
                if *mutable {
                    self.an.mutable.insert(name);
                }
                self.declare(
                    value,
                    matches!(value.as_ref(), Core::Lambda(..)).then_some((name.as_str(), value.id(), false)),
                );
                self.declare(body, None);
            }
            Core::LetRec { id, name, value, body } => {
                if let Core::Lambda(lam, ..) = value.as_ref() {
                    self.an.binders.insert(name, Binder::Fn { depth, lam: *lam });
                }
                self.an.names.insert(name);
                self.declare(value, Some((name, *id, true)));
                self.declare(body, None);
            }
            Core::LetRecGroup(id, bindings, body) => {
                for (name, value) in bindings {
                    if let Core::Lambda(lam, ..) = value {
                        self.an.binders.insert(name, Binder::Fn { depth, lam: *lam });
                    }
                    self.an.names.insert(name);
                }
                for (name, value) in bindings {
                    self.declare(value, Some((name, *id, true)));
                }
                self.declare(body, None);
            }
            Core::Assign(_, name, value) => {
                if let Some(n) = self.an.binders.get_key_value(name.as_str()).map(|(k, _)| *k) {
                    self.an.mutable.insert(n);
                }
                self.declare(value, None);
            }
            _ => node.for_each_child(&mut |c| self.declare(c, None)),
        }
    }

    /// Record each read of a variable: its use for `only_called`, and the lambdas it is free in. A
    /// function's name is recorded in every lambda around it; `close_caps` keeps those of its captures
    /// that are bound outside each.
    fn read(&mut self, name: &'a str, ctx: UseCtx<'a>) {
        let Some(b) = self.an.binders.get(name).copied() else { return };
        if matches!(b, Binder::Fn { .. }) {
            for lam in &self.stack {
                self.refs.entry(*lam).or_default().insert(name);
            }
            return;
        }
        for lam in &self.stack[b.depth().min(self.stack.len())..] {
            self.fv.entry(*lam).or_default().insert(name);
        }
        self.an.uses.push(Use { name, ctx, inner: self.stack.last().copied() });
    }

    fn walk(&mut self, node: &'a Core) {
        match node {
            Core::Var(_, n) => self.read(n, UseCtx::Other),
            Core::Assign(_, n, v) => {
                self.read(n, UseCtx::Other);
                self.walk(v);
            }
            Core::Lambda(id, _, body) => {
                self.stack.push(*id);
                self.walk(body);
                self.stack.pop();
            }
            Core::Apply(_, f, args) => {
                match f.as_ref() {
                    Core::Var(_, n) => self.read(n, UseCtx::Callee),
                    _ => self.walk(f),
                }
                for (index, a) in args.iter().enumerate() {
                    match a {
                        Core::Var(_, n) => self.read(n, UseCtx::Arg { callee: f, index, arity: args.len() }),
                        _ => self.walk(a),
                    }
                }
            }
            Core::Let { name, mutable: false, value, body, .. } if matches!(value.as_ref(), Core::Var(..)) => {
                if let Core::Var(_, n) = value.as_ref() {
                    self.read(n, UseCtx::Alias(name));
                }
                self.walk(body);
            }
            _ => node.for_each_child(&mut |c| self.walk(c)),
        }
    }
}

// --- abstract values ---------------------------------------------------------------------------------

/// A run-time value the rewrite can name more than once: a variable, or a constant with its source node.
#[derive(Clone, Debug)]
enum Atom {
    Var(String),
    Nat(u64, NodeId),
    Int(i64, NodeId),
    Bool(bool, NodeId),
    Unit(NodeId),
    /// A leaf that is only in a pack, not in any variable here.
    Hole,
}

#[derive(Clone, Debug)]
enum Abs {
    Rt(Atom),
    Kn(Rc<Clo>),
}

/// A known closure: its lambda, a value for each of the lambda's captures (in `Lam::caps` order), and, once
/// packed, the one value that holds its leaves.
#[derive(Debug)]
struct Clo {
    lam: NodeId,
    env: Vec<Abs>,
    pack: Option<Atom>,
}

/// What a copy is keyed on: for each value, whether it is a run-time value or which closure, packed or not.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Shape {
    Rt,
    Kn(NodeId, Vec<Shape>, bool),
}

impl Shape {
    fn of(abs: &Abs) -> Shape {
        match abs {
            Abs::Rt(_) => Shape::Rt,
            Abs::Kn(k) => Shape::of_clo(k),
        }
    }

    fn of_clo(k: &Clo) -> Shape {
        Shape::Kn(k.lam, k.env.iter().map(Shape::of).collect(), k.pack.is_some())
    }

    /// How many run-time values stand for it.
    fn leaves(&self) -> usize {
        match self {
            Shape::Rt | Shape::Kn(_, _, true) => 1,
            Shape::Kn(_, env, false) => env.iter().map(Shape::leaves).sum(),
        }
    }

    /// How deep closures nest in it.
    fn depth(&self) -> usize {
        match self {
            Shape::Rt => 0,
            Shape::Kn(_, env, _) => 1 + env.iter().map(Shape::depth).max().unwrap_or(0),
        }
    }
}

/// The run-time values that stand for a closure, in order.
fn rep(k: &Clo, out: &mut Vec<Atom>) {
    if let Some(p) = &k.pack {
        out.push(p.clone());
        return;
    }
    for a in &k.env {
        match a {
            Abs::Rt(atom) => out.push(atom.clone()),
            Abs::Kn(sub) => rep(sub, out),
        }
    }
}

/// An abstract value of `shape` whose leaves are `atoms`, in order.
fn fill(shape: &Shape, atoms: &mut impl Iterator<Item = Atom>) -> Abs {
    match shape {
        Shape::Rt => Abs::Rt(atoms.next().unwrap_or(Atom::Hole)),
        Shape::Kn(lam, env, true) => {
            let pack = atoms.next().unwrap_or(Atom::Hole);
            let env = env.iter().map(|s| fill(s, &mut std::iter::repeat(Atom::Hole))).collect();
            Abs::Kn(Rc::new(Clo { lam: *lam, env, pack: Some(pack) }))
        }
        Shape::Kn(lam, env, false) => {
            let env = env.iter().map(|s| fill(s, atoms)).collect();
            Abs::Kn(Rc::new(Clo { lam: *lam, env, pack: None }))
        }
    }
}

fn has_hole(k: &Clo) -> bool {
    k.env.iter().any(|a| match a {
        Abs::Rt(Atom::Hole) => true,
        Abs::Rt(_) => false,
        Abs::Kn(sub) => matches!(sub.pack, Some(Atom::Hole)) || (sub.pack.is_none() && has_hole(sub)),
    })
}

/// The abstract environment: each source name in scope and its value. Persistent, so a closure's captures
/// and each branch keep the scope they were made in.
#[derive(Clone, Default)]
struct Env(Option<Rc<Frame>>);

struct Frame {
    name: String,
    abs: Abs,
    next: Env,
}

impl Env {
    fn with(&self, name: &str, abs: Abs) -> Env {
        Env(Some(Rc::new(Frame { name: name.to_string(), abs, next: self.clone() })))
    }

    fn get(&self, name: &str) -> Option<&Abs> {
        let mut cur = self.0.as_ref();
        while let Some(f) = cur {
            if f.name == name {
                return Some(&f.abs);
            }
            cur = f.next.0.as_ref();
        }
        None
    }
}

// --- the rewrite -------------------------------------------------------------------------------------

/// Why a rewrite stopped: a name to make a run-time value before starting again, or nothing to try.
#[derive(Debug)]
enum Stop {
    Fault(String),
    GiveUp,
}

type Step<T> = Result<T, Stop>;

/// A `let` the rewrite puts in front of the expression that uses its value.
struct Pre {
    id: NodeId,
    name: String,
    mutable: bool,
    value: Core,
}

/// What an expression evaluates to here: Core for a run-time value, or a known closure.
enum R {
    Val(Core),
    Kn(Rc<Clo>),
}

struct CopyDef {
    name: String,
    /// Whether `in_order` has come to a call of it.
    asked: bool,
    lam: NodeId,
    /// How many of the curried lambdas from `lam` in it takes at once.
    levels: usize,
    callee: Shape,
    params: Vec<Shape>,
    out: Option<(Vec<String>, Core)>,
    callees: BTreeSet<usize>,
}

/// A closure body `materialize` left out for want of stack: what the walk needs to write it later.
struct Late<'a> {
    /// The output lambda whose body it is.
    lambda: NodeId,
    body: &'a Core,
    env: Env,
    materializing: Vec<NodeId>,
}

/// What a walk did that `Kc::in_order` has to see in the source's order.
enum Event<'a> {
    /// It asked for this copy.
    Copy(usize),
    /// It left this body for later.
    Body(Late<'a>),
    /// It ended, or stopped.
    End(Step<()>),
}

struct Kc<'a, 'b> {
    an: &'b Analysis<'a>,
    s: &'b BTreeSet<String>,
    next: NodeId,
    origin: BTreeMap<NodeId, NodeId>,
    /// The nodes made before the point in the source's order that `in_order` has come to.
    nodes: usize,
    /// The nodes the walk under way has made. Those of the bodies it left are not among them.
    ahead: usize,
    budget: usize,
    temps: usize,
    copies: BTreeMap<(Shape, usize, Vec<Shape>), usize>,
    defs: Vec<CopyDef>,
    work: Vec<usize>,
    current: Option<usize>,
    used_known: bool,
    materializing: Vec<NodeId>,
    /// The heights of the bodies being walked, added up: at least how many nodes the walk is inside.
    open: u32,
    /// What the walk under way did, each with `ahead` as it was then.
    events: Vec<(usize, Event<'a>)>,
    /// The bodies walked late, by the output lambda each belongs to.
    late_bodies: BTreeMap<NodeId, Core>,
    names: BTreeSet<String>,
}

impl<'a, 'b> Kc<'a, 'b> {
    fn new(an: &'b Analysis<'a>, s: &'b BTreeSet<String>, budget: usize, first: NodeId) -> Self {
        Kc {
            an,
            s,
            next: first,
            origin: BTreeMap::new(),
            nodes: 0,
            ahead: 0,
            budget,
            temps: 0,
            copies: BTreeMap::new(),
            defs: Vec::new(),
            work: Vec::new(),
            current: None,
            used_known: false,
            materializing: Vec::new(),
            open: 0,
            events: Vec::new(),
            late_bodies: BTreeMap::new(),
            names: an.names.iter().map(|n| (*n).to_string()).collect(),
        }
    }

    fn run(&mut self, root: &Core) -> Step<Option<Rewrite>> {
        self.open = self.height(root);
        let main = self.val(root, &Env::default());
        let main = self.in_order(main)?;
        while let Some(ix) = self.work.pop() {
            self.materializing.clear();
            let built = self.build(ix);
            self.in_order(built)?;
        }
        if !self.used_known {
            return Ok(None);
        }
        let core = self.assemble(main);
        let mut core = self.in_order(core)?;
        if !self.late_bodies.is_empty() {
            self.fill(&mut core);
            // `lower_rxm` counts at least every other level, so it refuses this. Its scan for a function
            // used as a value recurses over a whole body before that.
            if height(&core) > 2 * MAX_LOWER_DEPTH {
                return Ok(None);
            }
        }
        Ok(Some(Rewrite { core, origin: std::mem::take(&mut self.origin) }))
    }

    /// Take what the walk that ended in `walked` did in the source's order, walking each body it left at
    /// the place it was left, and answer `walked` or the first stop in that order.
    ///
    /// A walk goes on past the bodies it leaves. When the stop turns out to lie in one of them, what the
    /// walk made after it is thrown away: at most the budget, once for each body the stop lies in.
    fn in_order<T>(&mut self, walked: Step<T>) -> Step<T> {
        let (out, end) = match walked {
            Ok(out) => (Some(out), Ok(())),
            Err(stop) => (None, Err(stop)),
        };
        let mut todo = Vec::new();
        self.unroll(end, &mut todo);
        while let Some((nodes, event)) = todo.pop() {
            self.nodes += nodes;
            if self.nodes > self.budget {
                return Err(self.size_fault());
            }
            match event {
                Event::Copy(ix) => {
                    if !std::mem::replace(&mut self.defs[ix].asked, true) {
                        self.work.push(ix);
                    }
                }
                Event::Body(late) => {
                    self.open = self.height(late.body);
                    self.materializing = late.materializing;
                    let body = self.val(late.body, &late.env);
                    if body.is_err() {
                        // `materialize` counts the lambdas around a body that stopped. The ones around this
                        // body were counted by the walks that left it, at points after the stop.
                        self.ahead += self.materializing.len();
                    }
                    let end = body.map(|body| {
                        self.late_bodies.insert(late.lambda, body);
                    });
                    self.unroll(end, &mut todo);
                }
                Event::End(end) => end?,
            }
        }
        out.ok_or(Stop::GiveUp)
    }

    /// Put what the walk just done did on `todo`, its first event on top, each with the nodes the walk made
    /// since the event before.
    fn unroll(&mut self, end: Step<()>, todo: &mut Vec<(usize, Event<'a>)>) {
        let from = todo.len();
        let last = (std::mem::take(&mut self.ahead), Event::End(end));
        let mut before = 0;
        for (at, event) in self.events.drain(..).chain([last]) {
            todo.push((at - before, event));
            before = at;
        }
        todo[from..].reverse();
    }

    /// A fresh output id copying source node `src`.
    fn id(&mut self, src: NodeId) -> Step<NodeId> {
        self.ahead += 1;
        if self.nodes + self.ahead > self.budget {
            // `in_order` finds the budget passed before it comes to this stop, and picks the name there.
            return Err(Stop::GiveUp);
        }
        if self.next >= MAX_NODE_ID {
            return Err(Stop::GiveUp);
        }
        let id = self.next;
        self.next += 1;
        self.origin.insert(id, src);
        Ok(id)
    }

    /// The name to make a run-time value when the output outgrows its bound: a closure parameter of the
    /// lambda copied most, or else a closure it captures.
    fn size_fault(&self) -> Stop {
        let mut count: BTreeMap<NodeId, usize> = BTreeMap::new();
        for d in self.defs.iter().filter(|d| d.asked) {
            *count.entry(d.lam).or_default() += 1;
        }
        let mut order: Vec<(usize, NodeId)> = count.into_iter().map(|(l, n)| (n, l)).collect();
        order.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, lam) in order {
            let Some(l) = self.an.lam(lam) else { continue };
            let defs: Vec<&CopyDef> = self.defs.iter().filter(|d| d.asked && d.lam == lam).collect();
            for (i, p) in l.params.iter().enumerate() {
                if self.s.contains(p) && defs.iter().any(|d| matches!(d.params.get(i), Some(Shape::Kn(..)))) {
                    return Stop::Fault(p.clone());
                }
            }
            for (i, c) in l.caps.iter().enumerate() {
                let closure = |d: &&CopyDef| matches!(&d.callee, Shape::Kn(_, env, _) if matches!(env.get(i), Some(Shape::Kn(..))));
                if self.s.contains(c) && defs.iter().any(closure) {
                    return Stop::Fault(c.clone());
                }
            }
        }
        Stop::GiveUp
    }

    fn temp(&mut self) -> String {
        loop {
            self.temps += 1;
            let name = format!("$kc{}", self.temps);
            if self.names.insert(name.clone()) {
                return name;
            }
        }
    }

    fn atom(&mut self, a: &Atom, at: NodeId) -> Step<Core> {
        Ok(match a {
            Atom::Var(n) => Core::Var(self.id(at)?, n.clone()),
            Atom::Nat(n, src) => Core::Nat(self.id(*src)?, *n),
            Atom::Int(n, src) => Core::Int(self.id(*src)?, *n),
            Atom::Bool(b, src) => Core::Bool(self.id(*src)?, *b),
            Atom::Unit(src) => Core::Unit(self.id(*src)?),
            Atom::Hole => return Err(Stop::GiveUp),
        })
    }

    /// `c` as an atom, when evaluating it again costs nothing and cannot change its value.
    fn as_atom(&self, c: &Core) -> Option<Atom> {
        let src = |id: &NodeId| self.origin.get(id).copied().unwrap_or(*id);
        match c {
            Core::Nat(id, n) => Some(Atom::Nat(*n, src(id))),
            Core::Int(id, n) => Some(Atom::Int(*n, src(id))),
            Core::Bool(id, b) => Some(Atom::Bool(*b, src(id))),
            Core::Unit(id) => Some(Atom::Unit(src(id))),
            Core::Var(_, n) if !self.an.is_mutable(n) => Some(Atom::Var(n.clone())),
            _ => None,
        }
    }

    fn var(&mut self, at: NodeId, name: &str) -> Step<Core> {
        Ok(Core::Var(self.id(at)?, name.to_string()))
    }

    fn call(&mut self, at: NodeId, name: &str, args: Vec<Core>) -> Step<Core> {
        let f = self.var(at, name)?;
        Ok(Core::Apply(self.id(at)?, Box::new(f), args))
    }

    fn wrap(pre: Vec<Pre>, core: Core) -> Core {
        pre.into_iter().rev().fold(core, |body, p| Core::Let {
            id: p.id,
            name: p.name,
            mutable: p.mutable,
            value: Box::new(p.value),
            body: Box::new(body),
        })
    }

    fn finish(pre: Vec<Pre>, r: R) -> (Vec<Pre>, R) {
        match r {
            R::Val(c) => (Vec::new(), R::Val(Self::wrap(pre, c))),
            kn @ R::Kn(_) => (pre, kn),
        }
    }

    fn lam(&self, id: NodeId) -> Step<&'b Lam<'a>> {
        self.an.lam(id).ok_or(Stop::GiveUp)
    }

    /// The closure `lam` makes here: a value for each of its captures, read from `env`.
    fn capture(&self, lam: NodeId, env: &Env) -> Step<Rc<Clo>> {
        let l = self.lam(lam)?;
        let mut vals = Vec::with_capacity(l.caps.len());
        for c in &l.caps {
            vals.push(env.get(c).cloned().ok_or(Stop::GiveUp)?);
        }
        Ok(Rc::new(Clo { lam, env: vals, pack: None }))
    }

    fn env_of(&self, k: &Clo) -> Step<Env> {
        let l = self.lam(k.lam)?;
        let mut env = Env::default();
        for (c, a) in l.caps.iter().zip(&k.env) {
            env = env.with(c, a.clone());
        }
        Ok(env)
    }

    fn check_depth(k: &Clo, name: &str) -> Step<()> {
        if Shape::of_clo(k).depth() > MAX_NESTING { Err(Stop::Fault(name.to_string())) } else { Ok(()) }
    }

    /// A `$cons` list of `atoms`.
    fn pack(&mut self, atoms: &[Atom], at: NodeId) -> Step<Core> {
        let mut acc = self.var(at, "$nil")?;
        for a in atoms.iter().rev() {
            let head = self.atom(a, at)?;
            acc = self.call(at, "$cons", vec![head, acc])?;
        }
        Ok(acc)
    }

    /// `k` with its leaves in variables: a packed closure's are read out of its pack here.
    fn unpacked(&mut self, k: &Rc<Clo>, at: NodeId) -> Step<(Vec<Pre>, Rc<Clo>)> {
        let Some(pack) = &k.pack else { return Ok((Vec::new(), k.clone())) };
        if !has_hole(k) {
            return Ok((Vec::new(), Rc::new(Clo { lam: k.lam, env: k.env.clone(), pack: None })));
        }
        let Shape::Kn(_, env, _) = Shape::of_clo(k) else { return Err(Stop::GiveUp) };
        let n: usize = env.iter().map(Shape::leaves).sum();
        let (pre, leaves) = self.unpack(pack, n, at)?;
        let plain = Shape::Kn(k.lam, env, false);
        match fill(&plain, &mut leaves.into_iter()) {
            Abs::Kn(k) => Ok((pre, k)),
            Abs::Rt(_) => Err(Stop::GiveUp),
        }
    }

    /// `let`s reading `n` leaves out of `pack`, a `$cons` list, and the leaves.
    fn unpack(&mut self, pack: &Atom, n: usize, at: NodeId) -> Step<(Vec<Pre>, Vec<Atom>)> {
        let mut pre = Vec::new();
        let mut leaves = Vec::new();
        let mut rest = pack.clone();
        for i in 0..n {
            let list = self.atom(&rest, at)?;
            let head = self.call(at, "$head", vec![list])?;
            let leaf = self.temp();
            pre.push(Pre { id: self.id(at)?, name: leaf.clone(), mutable: false, value: head });
            leaves.push(Atom::Var(leaf));
            if i + 1 < n {
                let list = self.atom(&rest, at)?;
                let tail = self.call(at, "$tail", vec![list])?;
                let next = self.temp();
                pre.push(Pre { id: self.id(at)?, name: next.clone(), mutable: false, value: tail });
                rest = Atom::Var(next);
            }
        }
        Ok((pre, leaves))
    }

    /// `k` as a run-time value: its lambda, written out here.
    fn materialize(&mut self, k: &Rc<Clo>, at: NodeId) -> Step<(Vec<Pre>, Core)> {
        if self.materializing.contains(&k.lam) {
            return Err(Stop::GiveUp);
        }
        let (pre, k) = self.unpacked(k, at)?;
        let l = self.lam(k.lam)?;
        let mut env = self.env_of(&k)?;
        for p in l.params {
            env = env.with(p, Abs::Rt(Atom::Var(p.clone())));
        }
        self.materializing.push(k.lam);
        let height = self.height(l.body);
        let body = if self.open + height > MAX_LOWER_DEPTH {
            // Left before the lambda takes the next id: a body walked in place is counted before its lambda.
            self.leave(self.next, l.body, env);
            None
        } else {
            self.open += height;
            let body = self.val(l.body, &env);
            self.open -= height;
            Some(body)
        };
        self.materializing.pop();
        // The lambda counts even when its body stopped. Where that passes the output's bound, the bound picks
        // the name to blame, so `in_order` has to count the same for a body walked late.
        let id = self.id(k.lam)?;
        let body = body.unwrap_or(Ok(Core::Unit(id)))?;
        Ok((pre, Core::Lambda(id, l.params.into(), Arc::new(body))))
    }

    /// Leave the body of the output lambda `lambda` for `in_order` to walk.
    #[inline(never)]
    fn leave(&mut self, lambda: NodeId, body: &'a Core, env: Env) {
        let materializing = self.materializing.clone();
        self.events.push((self.ahead, Event::Body(Late { lambda, body, env, materializing })));
    }

    /// How many nodes deep the walk of `body` goes. It stops at a lambda, whose body `build` or
    /// `materialize` walks, unless the lambda stays in place.
    fn height(&self, body: &Core) -> u32 {
        let mut deepest = 0;
        let mut stack = vec![(body, 1)];
        while let Some((n, d)) = stack.pop() {
            deepest = deepest.max(d);
            if !matches!(n, Core::Lambda(id, ..) if self.an.lam(*id).is_some_and(|l| !l.in_place)) {
                n.for_each_child(&mut |c| stack.push((c, d + 1)));
            }
        }
        deepest
    }

    /// Put each body walked late into its lambda. With a worklist: the bodies may nest without bound.
    fn fill(&mut self, core: &mut Core) {
        let mut stack = vec![core];
        while let Some(node) = stack.pop() {
            if let Core::Lambda(id, _, body) = node
                && let Some(late) = self.late_bodies.remove(id)
            {
                *Arc::make_mut(body) = late;
            }
            node.for_each_child_mut(&mut |c| stack.push(c));
        }
    }

    /// Evaluate `e` for its value.
    ///
    /// `val`, `clo` and `apply` recurse once per level of `e`, so each stays a dispatcher and every arm
    /// is a function of its own: a frame holds only its own arm's locals, and the `MAX_LOWER_DEPTH` levels
    /// `open` is held to fit an 8 MiB stack unoptimized.
    fn val(&mut self, e: &Core, env: &Env) -> Step<Core> {
        match e {
            Core::Nat(id, n) => Ok(Core::Nat(self.id(*id)?, *n)),
            Core::Int(id, n) => Ok(Core::Int(self.id(*id)?, *n)),
            Core::Bool(id, b) => Ok(Core::Bool(self.id(*id)?, *b)),
            Core::Unit(id) => Ok(Core::Unit(self.id(*id)?)),
            Core::Fail(id, t) => Ok(Core::Fail(self.id(*id)?, t.clone())),
            Core::BinOp(..) | Core::If(..) | Core::Seq(..) | Core::While(..) => self.val_plain(e, env),
            Core::Assign(id, name, v) => self.val_assign(*id, name, v, env),
            Core::Let { mutable: true, .. } => self.val_mutable_let(e, env),
            Core::Apply(id, callee, args) if self.is_free_call(callee, env) => {
                self.val_free_call(*id, callee, args, env)
            }
            _ => self.val_via_clo(e, env),
        }
    }

    #[inline(never)]
    fn val_plain(&mut self, e: &Core, env: &Env) -> Step<Core> {
        Ok(match e {
            Core::BinOp(id, op, a, b) => {
                let a = self.val(a, env)?;
                let b = self.val(b, env)?;
                Core::BinOp(self.id(*id)?, *op, Box::new(a), Box::new(b))
            }
            Core::If(id, c, t, f) => {
                let c = self.val(c, env)?;
                let t = self.val(t, env)?;
                let f = self.val(f, env)?;
                Core::If(self.id(*id)?, Box::new(c), Box::new(t), Box::new(f))
            }
            Core::Seq(id, a, b) => {
                let a = self.val(a, env)?;
                let b = self.val(b, env)?;
                Core::Seq(self.id(*id)?, Box::new(a), Box::new(b))
            }
            Core::While(id, a, b) => {
                let a = self.val(a, env)?;
                let b = self.val(b, env)?;
                Core::While(self.id(*id)?, Box::new(a), Box::new(b))
            }
            _ => return Err(Stop::GiveUp),
        })
    }

    #[inline(never)]
    fn val_assign(&mut self, id: NodeId, name: &str, v: &Core, env: &Env) -> Step<Core> {
        let target = match env.get(name) {
            Some(Abs::Rt(Atom::Var(n))) => n.clone(),
            None if !self.an.binders.contains_key(name) => name.to_string(),
            _ => return Err(Stop::GiveUp),
        };
        let v = self.val(v, env)?;
        Ok(Core::Assign(self.id(id)?, target, Box::new(v)))
    }

    #[inline(never)]
    fn val_mutable_let(&mut self, e: &Core, env: &Env) -> Step<Core> {
        let Core::Let { id, name, value, body, .. } = e else { return Err(Stop::GiveUp) };
        let (pre, env) = self.bind_let(*id, name, true, value, env)?;
        let body = self.val(body, &env)?;
        Ok(Self::wrap(pre, body))
    }

    /// Whether `callee` is a name bound nowhere in the program: a builtin.
    fn is_free_call(&self, callee: &Core, env: &Env) -> bool {
        matches!(callee, Core::Var(_, n) if env.get(n).is_none() && !self.an.binders.contains_key(n.as_str()))
    }

    #[inline(never)]
    fn val_free_call(&mut self, id: NodeId, callee: &Core, args: &[Core], env: &Env) -> Step<Core> {
        let Core::Var(at, name) = callee else { return Err(Stop::GiveUp) };
        let f = self.var(*at, name)?;
        let mut out = Vec::with_capacity(args.len());
        for a in args {
            out.push(self.val(a, env)?);
        }
        Ok(Core::Apply(self.id(id)?, Box::new(f), out))
    }

    #[inline(never)]
    fn val_via_clo(&mut self, e: &Core, env: &Env) -> Step<Core> {
        let (mut pre, r) = self.clo(e, env)?;
        let core = match r {
            R::Val(c) => c,
            R::Kn(k) => {
                let (more, c) = self.materialize(&k, e.id())?;
                pre.extend(more);
                c
            }
        };
        Ok(Self::wrap(pre, core))
    }

    /// Evaluate `e` where a known closure may stand: a callee, a closure parameter's argument, a `let`.
    /// The `let`s in front come back only with a closure, which is valid inside them.
    fn clo(&mut self, e: &Core, env: &Env) -> Step<(Vec<Pre>, R)> {
        match e {
            Core::Var(id, x) => self.clo_var(*id, x, env),
            Core::Lambda(id, params, body) => self.clo_lambda(*id, params, body, env),
            Core::Apply(id, callee, args) => self.apply(*id, callee, args, env),
            Core::Let { mutable: false, .. } => self.clo_let(e, env),
            Core::LetRec { .. } | Core::LetRecGroup(..) => self.clo_fns(e, env),
            _ => Ok((Vec::new(), R::Val(self.val(e, env)?))),
        }
    }

    #[inline(never)]
    fn clo_var(&mut self, id: NodeId, x: &str, env: &Env) -> Step<(Vec<Pre>, R)> {
        if let Some(abs) = env.get(x) {
            return Ok(match abs.clone() {
                Abs::Rt(a) => (Vec::new(), R::Val(self.atom(&a, id)?)),
                Abs::Kn(k) => (Vec::new(), R::Kn(k)),
            });
        }
        if let Some(lam) = self.an.fn_lam(x) {
            if self.lam(lam)?.in_place {
                return Ok((Vec::new(), R::Val(self.var(id, x)?)));
            }
            return Ok((Vec::new(), R::Kn(self.capture(lam, env)?)));
        }
        if self.an.binders.contains_key(x) {
            return Err(Stop::GiveUp);
        }
        Ok((Vec::new(), R::Val(self.var(id, x)?)))
    }

    /// A function that stays where it stands, with its body rewritten in a scope where its parameters
    /// are run-time values.
    fn in_place(&mut self, lam: NodeId, params: &[String], body: &Core, env: &Env) -> Step<Core> {
        let mut inner = env.clone();
        for p in params {
            inner = inner.with(p, Abs::Rt(Atom::Var(p.clone())));
        }
        let body = self.val(body, &inner)?;
        Ok(Core::Lambda(self.id(lam)?, params.into(), Arc::new(body)))
    }

    #[inline(never)]
    fn clo_lambda(&mut self, id: NodeId, params: &[String], body: &Core, env: &Env) -> Step<(Vec<Pre>, R)> {
        if self.lam(id)?.in_place {
            return Ok((Vec::new(), R::Val(self.in_place(id, params, body, env)?)));
        }
        Ok((Vec::new(), R::Kn(self.capture(id, env)?)))
    }

    #[inline(never)]
    fn clo_let(&mut self, e: &Core, env: &Env) -> Step<(Vec<Pre>, R)> {
        let Core::Let { id, name, value, body, .. } = e else { return Err(Stop::GiveUp) };
        let (mut pre, env) = self.bind_let(*id, name, false, value, env)?;
        let (more, r) = self.clo(body, &env)?;
        pre.extend(more);
        Ok(Self::finish(pre, r))
    }

    /// A `fn` or a group of them: those that stay in place are bound here; the rest leave only copies.
    #[inline(never)]
    fn clo_fns(&mut self, e: &Core, env: &Env) -> Step<(Vec<Pre>, R)> {
        let (id, bindings, body): (NodeId, Vec<(&String, &Core)>, &Core) = match e {
            Core::LetRec { id, name, value, body } => (*id, vec![(name, value.as_ref())], body),
            Core::LetRecGroup(id, bindings, body) => (*id, bindings.iter().map(|(n, v)| (n, v)).collect(), body),
            _ => return Err(Stop::GiveUp),
        };
        let mut kept = Vec::new();
        for (name, value) in bindings {
            let Core::Lambda(lam, params, fbody) = value else { return Err(Stop::GiveUp) };
            if self.lam(*lam)?.in_place {
                kept.push((name.clone(), self.in_place(*lam, params, fbody, env)?));
            }
        }
        if kept.is_empty() {
            return self.clo(body, env);
        }
        let body = self.val(body, env)?;
        let id = self.id(id)?;
        let out = if kept.len() == 1 {
            let (name, lam) = kept.remove(0);
            Core::LetRec { id, name, value: Box::new(lam), body: Box::new(body) }
        } else {
            Core::LetRecGroup(id, kept, Box::new(body))
        };
        Ok((Vec::new(), R::Val(out)))
    }

    /// Bind a `let`: the `let`s it puts in front of its body, and the scope of its body.
    fn bind_let(&mut self, id: NodeId, name: &str, mutable: bool, value: &Core, env: &Env) -> Step<(Vec<Pre>, Env)> {
        if mutable || !self.s.contains(name) {
            let v = self.val(value, env)?;
            let pre = vec![Pre { id: self.id(id)?, name: name.to_string(), mutable, value: v }];
            return Ok((pre, env.with(name, Abs::Rt(Atom::Var(name.to_string())))));
        }
        let (mut pre, r) = self.clo(value, env)?;
        match r {
            R::Val(v) => {
                pre.push(Pre { id: self.id(id)?, name: name.to_string(), mutable: false, value: v });
                Ok((pre, env.with(name, Abs::Rt(Atom::Var(name.to_string())))))
            }
            R::Kn(k) => {
                Self::check_depth(&k, name)?;
                let leaves = Shape::of_clo(&k).leaves();
                if leaves >= 2 && k.pack.is_none() && self.an.handed(name) {
                    let mut atoms = Vec::new();
                    rep(&k, &mut atoms);
                    let v = self.pack(&atoms, id)?;
                    pre.push(Pre { id: self.id(id)?, name: name.to_string(), mutable: false, value: v });
                    let packed = Clo { lam: k.lam, env: k.env.clone(), pack: Some(Atom::Var(name.to_string())) };
                    return Ok((pre, env.with(name, Abs::Kn(Rc::new(packed)))));
                }
                Ok((pre, env.with(name, Abs::Kn(k))))
            }
        }
    }

    /// The values passed for a closure argument, and its shape in the callee's key: at most one value.
    fn pass(&mut self, k: &Rc<Clo>, at: NodeId) -> Step<(Shape, Vec<Core>)> {
        let shape = Shape::of_clo(k);
        let mut atoms = Vec::new();
        rep(k, &mut atoms);
        if shape.leaves() <= 1 {
            let mut out = Vec::new();
            for a in &atoms {
                out.push(self.atom(a, at)?);
            }
            return Ok((shape, out));
        }
        let Shape::Kn(lam, env, _) = shape else { return Err(Stop::GiveUp) };
        let v = if k.pack.is_some() { self.atom(&atoms[0], at)? } else { self.pack(&atoms, at)? };
        Ok((Shape::Kn(lam, env, true), vec![v]))
    }

    fn apply(&mut self, id: NodeId, callee: &Core, args: &[Core], env: &Env) -> Step<(Vec<Pre>, R)> {
        if matches!(callee, Core::Apply(..))
            && let Some(r) = self.apply_spine(id, callee, args, env)?
        {
            return Ok(r);
        }
        let by_name = matches!(callee, Core::Var(_, n) if env.get(n).is_none() && self.an.fn_lam(n).is_some());
        let (pre, r) = self.clo(callee, env)?;
        match r {
            R::Val(c) => self.apply_value(id, pre, c, args, env),
            R::Kn(k) => self.apply_known(id, callee.id(), pre, &k, args, env, by_name),
        }
    }

    /// A curried call written out in full, `f(a)(b)`, as one call of one copy with every argument.
    #[inline(never)]
    fn apply_spine(&mut self, id: NodeId, callee: &Core, args: &[Core], env: &Env) -> Step<Option<(Vec<Pre>, R)>> {
        let mut spine: Vec<&[Core]> = vec![args];
        let mut head = callee;
        while let Core::Apply(_, f, a) = head {
            spine.push(a);
            head = f;
        }
        spine.reverse();
        let Some(chain) = self.saturates(head, &spine, env) else { return Ok(None) };
        let (pre, r) = self.clo(head, env)?;
        let R::Kn(k) = r else { return Err(Stop::GiveUp) };
        self.direct(id, head.id(), pre, &k, &chain, &spine, env, false).map(Some)
    }

    /// A call of a run-time value.
    #[inline(never)]
    fn apply_value(&mut self, id: NodeId, pre: Vec<Pre>, c: Core, args: &[Core], env: &Env) -> Step<(Vec<Pre>, R)> {
        let mut out = Vec::with_capacity(args.len());
        for a in args {
            out.push(self.val(a, env)?);
        }
        let call = Core::Apply(self.id(id)?, Box::new(c), out);
        Ok(Self::finish(pre, R::Val(call)))
    }

    /// A call of a known closure: direct, or a partial application when the lambda's body is a lambda.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn apply_known(
        &mut self,
        id: NodeId,
        callee_at: NodeId,
        mut pre: Vec<Pre>,
        k: &Rc<Clo>,
        args: &[Core],
        env: &Env,
        by_name: bool,
    ) -> Step<(Vec<Pre>, R)> {
        let l = self.lam(k.lam)?;
        if l.params.len() != args.len() {
            let (more, c) = self.materialize(k, callee_at)?;
            pre.extend(more);
            return self.apply_value(id, pre, c, args, env);
        }
        if let Core::Lambda(inner, ..) = l.body
            && !self.lam(*inner)?.in_place
        {
            return self.apply_partial(id, callee_at, pre, k, *inner, args, env);
        }
        self.direct(id, callee_at, pre, k, &[k.lam], &[args], env, by_name)
    }

    /// A call of a function whose body is a lambda makes that lambda's closure, its arguments among the
    /// captures: one that is not a constant or an immutable variable is bound to a name first.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn apply_partial(
        &mut self,
        id: NodeId,
        callee_at: NodeId,
        mut pre: Vec<Pre>,
        k: &Rc<Clo>,
        inner: NodeId,
        args: &[Core],
        env: &Env,
    ) -> Step<(Vec<Pre>, R)> {
        let l = self.lam(k.lam)?;
        let items = self.items(&mut pre, args.iter().zip(l.params), env, id)?;
        let (more, k) = self.unpacked(k, callee_at)?;
        pre.extend(more);
        let mut inner_env = self.env_of(&k)?;
        for (it, p) in items.into_iter().zip(l.params) {
            let abs = match it {
                R::Kn(kk) => {
                    Self::check_depth(&kk, p)?;
                    Abs::Kn(kk)
                }
                R::Val(c) => {
                    if let Some(a) = self.as_atom(&c) {
                        Abs::Rt(a)
                    } else {
                        let at = self.origin.get(&c.id()).copied().unwrap_or(id);
                        let t = self.temp();
                        pre.push(Pre { id: self.id(at)?, name: t.clone(), mutable: false, value: c });
                        Abs::Rt(Atom::Var(t))
                    }
                }
            };
            inner_env = inner_env.with(p, abs);
        }
        let made = self.capture(inner, &inner_env)?;
        Ok((pre, R::Kn(made)))
    }

    /// The lambdas a curried call `head(a)(b)…` runs through, when `head` is a known closure whose body
    /// takes each argument list in turn and the last one's body is no closure.
    fn saturates(&self, head: &Core, spine: &[&[Core]], env: &Env) -> Option<Vec<NodeId>> {
        let mut cur = match head {
            Core::Var(_, x) => match env.get(x) {
                Some(Abs::Kn(k)) => k.lam,
                Some(Abs::Rt(_)) => return None,
                None => self.an.fn_lam(x)?,
            },
            Core::Lambda(id, ..) => *id,
            _ => return None,
        };
        let mut chain = Vec::with_capacity(spine.len());
        for (i, args) in spine.iter().enumerate() {
            let l = self.an.lam(cur)?;
            if l.in_place || l.params.len() != args.len() {
                return None;
            }
            chain.push(cur);
            match l.body {
                Core::Lambda(next, ..) if i + 1 < spine.len() => cur = *next,
                Core::Lambda(next, ..) if !self.an.lam(*next)?.in_place => return None,
                _ if i + 1 < spine.len() => return None,
                _ => {}
            }
        }
        Some(chain)
    }

    /// Evaluate a call's arguments once, left to right: when one puts `let`s in front of the call,
    /// every earlier argument that is not a constant or an immutable variable goes in a `let` first.
    fn items<'c>(
        &mut self,
        pre: &mut Vec<Pre>,
        pairs: impl Iterator<Item = (&'c Core, &'c String)>,
        env: &Env,
        id: NodeId,
    ) -> Step<Vec<R>> {
        let mut items: Vec<R> = Vec::new();
        for (a, p) in pairs {
            let (more, r) =
                if self.s.contains(p) { self.clo(a, env)? } else { (Vec::new(), R::Val(self.val(a, env)?)) };
            if !more.is_empty() {
                for it in &mut items {
                    if let R::Val(c) = it
                        && self.as_atom(c).is_none()
                    {
                        let at = self.origin.get(&c.id()).copied().unwrap_or(id);
                        let t = self.temp();
                        let v = std::mem::replace(c, Core::Unit(0));
                        pre.push(Pre { id: self.id(at)?, name: t.clone(), mutable: false, value: v });
                        *c = self.var(at, &t)?;
                    }
                }
                pre.extend(more);
            }
            items.push(r);
        }
        Ok(items)
    }

    /// A direct call of the copy for closure `k` taking the argument lists `spine` through the lambdas
    /// `chain`, its captures after its arguments.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn direct(
        &mut self,
        id: NodeId,
        callee_at: NodeId,
        mut pre: Vec<Pre>,
        k: &Rc<Clo>,
        chain: &[NodeId],
        spine: &[&[Core]],
        env: &Env,
        by_name: bool,
    ) -> Step<(Vec<Pre>, R)> {
        let mut pairs = Vec::new();
        for (lam, args) in chain.iter().zip(spine) {
            pairs.extend(args.iter().zip(self.lam(*lam)?.params));
        }
        let params: Vec<&String> = pairs.iter().map(|(_, p)| *p).collect();
        let items = self.items(&mut pre, pairs.into_iter(), env, id)?;
        let mut out = Vec::with_capacity(items.len());
        let mut shapes = Vec::with_capacity(items.len());
        for (it, p) in items.into_iter().zip(params) {
            match it {
                R::Val(c) => {
                    shapes.push(Shape::Rt);
                    out.push(c);
                }
                R::Kn(kk) => {
                    Self::check_depth(&kk, p)?;
                    let (shape, vals) = self.pass(&kk, id)?;
                    shapes.push(shape);
                    out.extend(vals);
                }
            }
        }
        let mut atoms = Vec::new();
        rep(k, &mut atoms);
        for a in &atoms {
            out.push(self.atom(a, callee_at)?);
        }
        let name = self.copy(Shape::of_clo(k), chain.len(), shapes)?;
        if !by_name || chain.len() > 1 {
            self.used_known = true;
        }
        let call = self.call(id, &name, out)?;
        Ok(Self::finish(pre, R::Val(call)))
    }

    /// The copy for a callee of this shape called with arguments of these shapes, made on first use.
    fn copy(&mut self, callee: Shape, levels: usize, params: Vec<Shape>) -> Step<String> {
        let key = (callee, levels, params);
        let ix = if let Some(&ix) = self.copies.get(&key) {
            ix
        } else {
            let Shape::Kn(lam, ..) = key.0 else { return Err(Stop::GiveUp) };
            let name = self.copy_name(lam)?;
            let ix = self.defs.len();
            self.defs.push(CopyDef {
                name,
                asked: false,
                lam,
                levels,
                callee: key.0.clone(),
                params: key.2.clone(),
                out: None,
                callees: BTreeSet::new(),
            });
            self.copies.insert(key, ix);
            ix
        };
        if !self.defs[ix].asked {
            self.events.push((self.ahead, Event::Copy(ix)));
        }
        if let Some(cur) = self.current {
            self.defs[cur].callees.insert(ix);
        }
        Ok(self.defs[ix].name.clone())
    }

    fn copy_name(&mut self, lam: NodeId) -> Step<String> {
        let l = self.lam(lam)?;
        let hint = l.hint.clone();
        if l.own_name && !self.defs.iter().any(|d| d.name == hint) {
            return Ok(hint);
        }
        let mut n = self.defs.len();
        loop {
            n += 1;
            let name = format!("{hint}$k{n}");
            if self.names.insert(name.clone()) {
                return Ok(name);
            }
        }
    }

    /// Write out copy `ix`: its parameters (its own, then its captures') and its body.
    fn build(&mut self, ix: usize) -> Step<()> {
        let (lam, levels, callee, params) = {
            let d = &self.defs[ix];
            (d.lam, d.levels, d.callee.clone(), d.params.clone())
        };
        let l = self.lam(lam)?;
        let mut last = l;
        let mut all_params: Vec<&String> = l.params.iter().collect();
        for _ in 1..levels {
            let Core::Lambda(next, ..) = last.body else { return Err(Stop::GiveUp) };
            last = self.lam(*next)?;
            all_params.extend(last.params);
        }
        let Shape::Kn(_, env_shapes, packed) = callee else { return Err(Stop::GiveUp) };
        let mut out_params = Vec::new();
        let mut env = Env::default();
        let mut pre = Vec::new();
        for (p, shape) in all_params.into_iter().zip(&params) {
            let n = shape.leaves();
            let names: Vec<String> = match n {
                0 => Vec::new(),
                1 => vec![p.clone()],
                _ => (0..n).map(|_| self.temp()).collect(),
            };
            out_params.extend(names.iter().cloned());
            env = env.with(p, fill(shape, &mut names.into_iter().map(Atom::Var)));
        }
        let caps: Vec<String> = l.caps.clone();
        if packed {
            let pack = self.temp();
            out_params.push(pack.clone());
            let n: usize = env_shapes.iter().map(Shape::leaves).sum();
            let (unpack, leaves) = self.unpack(&Atom::Var(pack), n, lam)?;
            pre.extend(unpack);
            let mut leaves = leaves.into_iter();
            for (c, shape) in caps.iter().zip(&env_shapes) {
                env = env.with(c, fill(shape, &mut leaves));
            }
        } else {
            for (c, shape) in caps.iter().zip(&env_shapes) {
                let mut names = Vec::new();
                for _ in 0..shape.leaves() {
                    let name = if *shape == Shape::Rt { c.clone() } else { self.temp() };
                    out_params.push(name.clone());
                    names.push(Atom::Var(name));
                }
                env = env.with(c, fill(shape, &mut names.into_iter()));
            }
        }
        self.current = Some(ix);
        self.open = self.height(last.body);
        let body = self.val(last.body, &env)?;
        self.defs[ix].out = Some((out_params, Self::wrap(pre, body)));
        Ok(())
    }

    /// The copies around `main`, each bound outside its callers; a cycle is one `LetRecGroup`.
    fn assemble(&mut self, main: Core) -> Step<Core> {
        let order = sccs(&self.defs);
        let mut acc = main;
        for scc in order.iter().rev() {
            let mut bindings = Vec::with_capacity(scc.len());
            let mut binder = None;
            for &ix in scc {
                let lam = self.defs[ix].lam;
                let l = self.lam(lam)?;
                let src_binder = l.binder;
                let (params, body) = self.defs[ix].out.take().ok_or(Stop::GiveUp)?;
                let lam_id = self.id(lam)?;
                binder.get_or_insert(src_binder);
                bindings.push((self.defs[ix].name.clone(), Core::Lambda(lam_id, params.into(), Arc::new(body))));
            }
            let id = self.id(binder.unwrap_or(0))?;
            acc = if bindings.len() == 1 {
                let (name, value) = bindings.remove(0);
                Core::LetRec { id, name, value: Box::new(value), body: Box::new(acc) }
            } else {
                Core::LetRecGroup(id, bindings, Box::new(acc))
            };
        }
        Ok(acc)
    }
}

/// The strongly connected components of the copies' call graph, each after every component it calls.
fn sccs(defs: &[CopyDef]) -> Vec<Vec<usize>> {
    struct Tarjan<'d> {
        defs: &'d [CopyDef],
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        on: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        out: Vec<Vec<usize>>,
    }
    impl Tarjan<'_> {
        fn visit(&mut self, v: usize) {
            self.index[v] = Some(self.next);
            self.low[v] = self.next;
            self.next += 1;
            self.stack.push(v);
            self.on[v] = true;
            for &w in &self.defs[v].callees {
                match self.index[w] {
                    None => {
                        self.visit(w);
                        self.low[v] = self.low[v].min(self.low[w]);
                    }
                    Some(i) if self.on[w] => self.low[v] = self.low[v].min(i),
                    Some(_) => {}
                }
            }
            if Some(self.low[v]) == self.index[v] {
                let mut scc = Vec::new();
                while let Some(w) = self.stack.pop() {
                    self.on[w] = false;
                    scc.push(w);
                    if w == v {
                        break;
                    }
                }
                scc.sort_unstable();
                self.out.push(scc);
            }
        }
    }
    let n = defs.len();
    let mut t = Tarjan {
        defs,
        index: vec![None; n],
        low: vec![0; n],
        on: vec![false; n],
        stack: Vec::new(),
        next: 0,
        out: Vec::new(),
    };
    for v in 0..n {
        if t.index[v].is_none() {
            t.visit(v);
        }
    }
    t.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desugar::desugar;
    use crate::language::{Currying, Language, Options, ParseFor};
    use crate::tm::rxm::{DEFAULT_CAPS, Instr, Program, RxmRun, decode_rxm_ty_opaque, run_rxm};
    use crate::tm::{
        EncodingKind, OptConfig, OptLevel, OptPass, RxmForm, TM_DEFAULT_CAPS, lower_program, lower_program_as,
        lower_program_with, lower_rxm, run_tm_described_program,
    };
    use crate::ty::Ty;
    use crate::value::Value;

    fn core_in(language: Language, currying: Currying, src: &str) -> Core {
        let (prog, ds) = language.parse_with(src, ParseFor::Run, Options { currying });
        assert!(ds.is_empty(), "parse errors in {src}: {ds:?}");
        desugar(&prog.unwrap())
    }

    fn core_of(src: &str) -> Core {
        core_in(Language::Redextape, Currying::Curried, src)
    }

    fn example(file: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/examples").join(file);
        std::fs::read_to_string(&path).unwrap_or_else(|why| panic!("{}: {why}", path.display()))
    }

    fn unary_steps(program: &Program) -> u64 {
        run_tm_described_program(program, EncodingKind::Unary, Ty::Nat, TM_DEFAULT_CAPS)
            .unwrap_or_else(|why| panic!("no machine: {why:?}"))
            .steps
    }

    fn rxm_nat(program: &Program) -> Value {
        match run_rxm(program, DEFAULT_CAPS) {
            RxmRun::Ran(outcome) => decode_rxm_ty_opaque(&outcome, &Ty::Nat).expect("a Nat"),
            other => panic!("no value: {other:?}"),
        }
    }

    fn walk<'a>(core: &'a Core, f: &mut impl FnMut(&'a Core)) {
        let mut stack = vec![core];
        while let Some(node) = stack.pop() {
            f(node);
            node.for_each_child(&mut |c| stack.push(c));
        }
    }

    /// Every function the rewrite binds, with its parameters.
    fn functions(core: &Core) -> Vec<(String, Vec<String>)> {
        let mut out = Vec::new();
        walk(core, &mut |node| {
            let bound: Vec<(&String, &Core)> = match node {
                Core::LetRec { name, value, .. } => vec![(name, value)],
                Core::LetRecGroup(_, bindings, _) => bindings.iter().map(|(n, v)| (n, v)).collect(),
                _ => Vec::new(),
            };
            for (name, value) in bound {
                if let Core::Lambda(_, params, _) = value {
                    out.push((name.clone(), params.to_vec()));
                }
            }
        });
        out
    }

    fn nodes(core: &Core) -> usize {
        let mut n = 0;
        walk(core, &mut |_| n += 1);
        n
    }

    /// Each example's rewrite lowers first order, with no `$applyN` and nothing `defunc` minted, in the
    /// steps pinned here. The steps are the pass's own output's, lowered as built, so a change to how
    /// `lower_program_as` picks a program cannot move them.
    #[test]
    fn examples_end_first_order() {
        let runs = [
            ("closure.rxt", Language::Redextape, Currying::Curried, 13_857),
            ("map-fold.rxt", Language::Redextape, Currying::Curried, 247_617),
            ("shapes.rxt", Language::Redextape, Currying::Curried, 765_640),
            ("map-fold.rxml", Language::Ml, Currying::Curried, 468_557),
            ("map-fold.rxml", Language::Ml, Currying::AllAtOnce, 422_904),
        ];
        for (file, language, currying, steps) in runs {
            let core = core_in(language, currying, &example(file));
            let rw = rewrite(&core).unwrap_or_else(|| panic!("{file} ({currying:?}): no rewrite"));
            let program = lower_program(&rw.core).unwrap_or_else(|e| panic!("{file} ({currying:?}): {e:?}"));
            let dispatch: Vec<&String> =
                program.labels.iter().map(|(name, _)| name).filter(|name| name.starts_with("$apply")).collect();
            assert!(dispatch.is_empty(), "{file} ({currying:?}) keeps {dispatch:?}");
            lower_rxm(&rw.core).unwrap_or_else(|e| panic!("{file} ({currying:?}) is not first order: {e:?}"));
            let lowered = crate::tm::lower_program_mapped_as(&core, RxmForm::Optimized).unwrap();
            assert!(lowered.synthetic.is_empty(), "{file} ({currying:?})");
            assert_eq!(unary_steps(&program), steps, "{file} ({currying:?})");
        }
    }

    /// A closure with five captures passes through `go` as one packed list: `go` takes `n` and that.
    #[test]
    fn a_closure_takes_at_most_its_parameters_place() {
        let core = core_of(
            "fn go(n, f) { if n == 0 { f(0) } else { go(n - 1, f) } } let a = 1; let b = 2; let c = 3; let d = 4; \
             let e = 5; go(12, |x| x + a + b + c + d + e)",
        );
        let rw = rewrite(&core).expect("a rewrite");
        let go: Vec<_> = functions(&rw.core).into_iter().filter(|(name, _)| name.starts_with("go")).collect();
        assert_eq!(go.len(), 1, "{go:?}");
        assert_eq!(go[0].1.len(), 2, "{go:?}");
        assert_eq!(rxm_nat(&lower_program(&rw.core).unwrap()), Value::Nat(15));
    }

    /// No node `defunc` minted is a source node, every instruction's origin is one or the other, and an
    /// arithmetic instruction's source node is the operation it does.
    #[test]
    fn origins_name_the_source() {
        let programs = [
            // `CAPTURE_TM_ONLY_DEMOS`: `defunc` boxes the mutable `n` the rewrite leaves to it.
            "let mut n = 0; let g = |x| x + n; fn n(z) { z + 1 } fn ap(h) { h(0) } ap(n) + g(5)",
            "fn compose(f, g) { |x| f(g(x)) } compose(compose(|x| x + 1, |x| x * 2), |x| x + 3)(4)",
            "fn ap(f, x) { f(x) } fn inc(x) { x + 1 } let fs = [inc, |x| x * 2]; \
             if fs.map(|f| f(3)).sum() == 10 { head(fs)(1) } else { ap(inc, 5) }",
        ];
        for src in programs {
            let core = core_of(src);
            assert!(rewrite(&core).is_some(), "{src}");
            let mut source: BTreeMap<NodeId, &Core> = BTreeMap::new();
            walk(&core, &mut |node| {
                source.insert(node.id(), node);
            });
            let lowered = crate::tm::lower_program_mapped_as(&core, RxmForm::Optimized).unwrap();
            let both: Vec<_> = lowered.synthetic.iter().filter(|id| source.contains_key(id)).collect();
            assert!(both.is_empty(), "{src}: minted ids that are source nodes: {both:?}");
            for (pc, (instr, origin)) in lowered.program.code.iter().zip(&lowered.origins).enumerate() {
                let from_source = source.get(origin);
                assert!(
                    from_source.is_some() != lowered.synthetic.contains(origin),
                    "{src}: pc {pc}'s origin {origin} is in the source: {}, minted: {}",
                    from_source.is_some(),
                    lowered.synthetic.contains(origin)
                );
                if let (Instr::Bin(op, ..), Some(node)) = (instr, from_source) {
                    assert!(matches!(node, Core::BinOp(_, o, ..) if o == op), "{src}: pc {pc} {instr:?} from {node:?}");
                }
            }
        }
    }

    /// A function whose closure argument grows each call has that parameter made a run-time value, and
    /// the rest of the program stays known; one that copies past the size bound comes back as built.
    #[test]
    fn an_endless_function_leaves_the_rest_known() {
        let src = "fn f(g, n) { if n == 0 { g(0) } else { f(|x| g(x) + 1, n - 1) } } f(|x| x, 6) + [1, 2].map(|x| x + 1).sum()";
        let rw = rewrite(&core_of(src)).expect("the `map` stays known when `f` cannot");
        let fns = functions(&rw.core);
        let map: Vec<_> = fns.iter().filter(|(name, _)| name.starts_with("$list_map")).collect();
        assert_eq!(map.len(), 1, "{fns:?}");
        assert_eq!(map[0].1.len(), 1, "`$list_map` takes the list alone: {fns:?}");
        assert!(fns.iter().any(|(name, params)| name.starts_with('f') && params.len() == 2), "{fns:?}");
        assert_eq!(rxm_nat(&lower_program_as(&core_of(src), RxmForm::Optimized).unwrap()), Value::Nat(11));

        let src = "fn go(n, a, b, c, d) { if n == 0 { a(b(c(d(0)))) } else { go(n - 1, b, c, d, a) + \
                   go(n - 1, b, a, c, d) } } go(1, |x| x + 1, |x| x * 2, |x| x + 3, |x| x)";
        let core = core_of(src);
        if let Some(rw) = rewrite(&core) {
            panic!("{} nodes for {}: {:?}", nodes(&rw.core), nodes(&core), functions(&rw.core));
        }
        assert_eq!(lower(&core).unwrap().program, lower_program(&core).unwrap());
    }

    /// When the rewrite does not lower, the program is lowered as built.
    #[test]
    fn a_rewrite_that_does_not_lower_is_dropped() {
        // Deeper than `MAX_LOWER_DEPTH` once rewritten. Run on an 8 MiB stack as `tm.rs`' deep tests are.
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let src = format!("[{}]{}.sum()", vec!["0"; 556].join(", "), ".map(|x| x + 1)".repeat(12));
                let core = core_of(&src);
                let rw = rewrite(&core).expect("a rewrite");
                assert!(matches!(lower_program(&rw.core), Err(LowerError::TooDeep { .. })));
                let program = lower(&core).unwrap().program;
                assert_eq!(program, lower_program(&core).unwrap());
                assert_eq!(rxm_nat(&program), Value::Nat(556 * 12));
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// `fns` functions, each with the body `body`, which has `NEXT` where it writes the next one out as a value.
    fn chain(fns: usize, body: &str) -> Core {
        let mut src = format!("fn ap(f, v) {{ f(v) }}\nfn k(f) {{ |y| y }}\nfn f{fns}(x: Int) -> Int {{ x }}\n");
        for i in (1..fns).rev() {
            let body = body.replace("NEXT", &format!("head(cons(f{}, nil))(x)", i + 1));
            src += &format!("fn f{i}(x: Int) -> Int {{ {body} }}\n");
        }
        core_of(&(src + "ap(|x| x, f1(1))"))
    }

    /// `test` on a thread with the stack `tm.rs`' deep tests run on.
    fn on_8_mib(test: impl FnOnce() + Send + 'static) {
        std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(test).unwrap().join().unwrap();
    }

    fn rxm_int(program: &Program) -> Option<Value> {
        match run_rxm(program, DEFAULT_CAPS) {
            RxmRun::Ran(outcome) => decode_rxm_ty_opaque(&outcome, &Ty::Int),
            other => panic!("no value: {other:?}"),
        }
    }

    /// Each function's body writes the next function out as a value, so the bodies' depths add up, here to
    /// far more than the stack takes. The output is as deep, so the pass drops it.
    #[test]
    fn a_chain_of_functions_used_as_values_keeps_to_the_stack() {
        on_8_mib(|| {
            let core = chain(120, &format!("if x == 0 {{ {}NEXT }} else {{ x }}", "- ".repeat(120)));
            assert!(rewrite(&core).is_none());
            let built = lower_program(&core).unwrap();
            assert_eq!(lower(&core).unwrap().program, built);
            for program in [built, lower_program_as(&core, RxmForm::Optimized).unwrap()] {
                assert_eq!(rxm_int(&program), Some(Value::Int(1)));
            }
        });
    }

    /// Where the pass drops an output too deep to lower, the program gets the other passes: `inline` still
    /// copies `ap`.
    #[test]
    fn an_output_dropped_for_its_depth_keeps_inline() {
        on_8_mib(|| {
            let core = chain(12, &format!("if x == 0 {{ {}NEXT }} else {{ x }}", "- ".repeat(150)));
            let optimized = lower_program_as(&core, RxmForm::Optimized).unwrap();
            let without = |passes: &[OptPass]| {
                let config = OptConfig::from_flags(OptLevel::O2, passes.iter().map(|&p| (p, false)));
                lower_program_with(&core, config).unwrap()
            };
            assert_eq!(optimized, without(&[OptPass::KnownClosures]));
            assert_ne!(optimized, without(&[OptPass::KnownClosures, OptPass::Inline]));
        });
    }

    /// An output of nearly twice the levels the lowering takes can still lower: a function in a `let` is two, the
    /// `let` and the lambda, and the lowering counts one. Each `v` here is a run-time value, since `u` hands it
    /// back, and nothing calls `u`, so the output is a nest of such `let`s.
    #[test]
    fn an_output_the_lowering_counts_as_half_as_deep_is_kept() {
        on_8_mib(|| {
            let fns = 500;
            let mut src = format!("fn ap(f, v) {{ f(v) }}\nfn f{fns}(x: Int) -> Int {{ x }}\n");
            for i in (1..fns).rev() {
                let next = i + 1;
                src += &format!("fn f{i}(x: Int) -> Int {{ let v = f{next}; fn u(z: Int) {{ v }} v(x) }}\n");
            }
            let rw = rewrite(&core_of(&(src + "ap(|x| x, f1(1))"))).expect("the output is kept");
            assert!(height(&rw.core) > MAX_LOWER_DEPTH * 3 / 2);
            assert_eq!(rxm_int(&lower_program(&rw.core).unwrap()), Some(Value::Int(1)));
        });
    }

    /// Levels of the walk that leave none in the output do not count against a program, however the source
    /// nests them: `let`s one after another and inside one another's values, functions in functions, and
    /// closures handed to closures. Each program here is too deep as built and lowers once rewritten.
    #[test]
    fn levels_that_leave_no_output_refuse_nothing() {
        on_8_mib(|| {
            let lets: String = (0..280).map(|k| format!("let g{k} = |y: Int| y + {k}; ")).collect();
            let fns: String = (0..280).map(|k| format!("fn h{k}(y: Int) -> Int {{ y + {k} }} ")).collect();
            let values = (0..60)
                .fold("let v = NEXT; |y| y + v".to_owned(), |inner, k| format!("let h{k} = {{ {inner} }}; |y| y"));
            let calls = format!("{}{{ let v = NEXT; |y| y + v }}{}", "k(".repeat(60), ")".repeat(60));
            let shapes = [
                ("lets", 12, format!("{lets}g0(x) + NEXT")),
                ("lets in values", 1, format!("{lets}let h = {{ {values} }}; g0(x) + h(0)")),
                ("functions", 12, format!("{lets}{fns}h0(g0(x)) + NEXT")),
                ("closures in calls", 1, format!("{lets}g0(x) + ap({calls}, 0)")),
            ];
            for (what, value, body) in shapes {
                let core = chain(12, &body);
                assert!(lower_program(&core).is_err(), "{what}: lowers as built");
                let mut free = BTreeSet::new();
                collect_free(&rewrite(&core).expect(what).core, &mut Vec::new(), &mut free);
                assert!(free.iter().all(|n| BUILTIN_NAMES.contains(&n.as_str())), "{what}: unbound in {free:?}");
                let program = lower(&core).unwrap_or_else(|e| panic!("{what}: {e}")).program;
                assert_eq!(rxm_int(&program), Some(Value::Int(value)), "{what}");
            }
        });
    }

    /// `let`s for more than half the levels a walk may nest: of two bodies that open with them, one written out
    /// inside the other is left for later. They leave nothing in the output.
    fn lets() -> String {
        (0..=MAX_LOWER_DEPTH / 2).map(|k| format!("let l{k} = |y: Int| y + {k}; ")).collect()
    }

    /// `let`s of `n` closures, `v1` to `vn`, each capturing the one before.
    fn nested(v: &str, n: usize) -> String {
        let first = format!("let {v}1 = |y: Int| y + 1; ");
        (2..=n).fold(first, |s, i| s + &format!("let {v}{i} = |y: Int| {v}{}(y) + 1; ", i - 1))
    }

    /// `main` with the functions `fns` and `written`, each of `written` a name, its parameters and its body.
    /// When `late`, those open with `lets`, so each one written out as a value inside another is left for later.
    /// Otherwise functions called by name hold the `let`s: the program is as large, and nothing is left.
    fn written_out(late: bool, fns: &str, written: &[(&str, &str, &str)], main: &str) -> Core {
        let (open, pad) = if late { (lets(), String::new()) } else { (String::new(), lets()) };
        let (mut src, mut pads, mut end) = (fns.to_owned(), String::new(), main.to_owned());
        for (i, (name, params, body)) in written.iter().enumerate() {
            src += &format!("fn {name}({params}) -> Int {{ {open}{body} }}\n");
            pads += &format!("fn pad{i}(x: Int) -> Int {{ {pad}x }}\n");
            end += &format!(" + pad{i}(0)");
        }
        core_of(&(src + &pads + &end))
    }

    /// A body walked late makes the same names run-time values as one walked in place, where the name is the
    /// first of several the bounds could blame: for a closure nested too deep, in the body or in a copy it
    /// asks for, and for the output's size. Blaming one of the nine `h` first runs out of tries.
    #[test]
    fn a_body_walked_late_is_blamed_in_its_place() {
        on_8_mib(|| {
            let sum = |terms: Vec<String>| terms.join(" + ");
            let nine = 0..=MAX_RESTARTS;
            let hs: String =
                nine.clone().map(|i| format!("fn b{i}(h{i}, v: Int) -> Int {{ h{i}(v) + {i} }}\n")).collect();
            let calls = sum(nine.map(|i| format!("b{i}(|y: Int| p(y) + 1, x)")).collect());
            let (fits, over) = (nested("c", MAX_NESTING - 1), nested("d", MAX_NESTING));
            let copied: String = [1, 2]
                .map(|f| {
                    let sites =
                        |g: usize| sum((20 * g..20 * g + 20).map(|k| format!("m{f}(|y: Int| y + {k}, x)")).collect());
                    let groups: String =
                        (0..3).map(|g| format!("fn s{f}{g}(x: Int) -> Int {{ {} }}\n", sites(g))).collect();
                    format!(
                        "fn m{f}(h{f}, v: Int) -> Int {{ h{f}(v){} }}\n{groups}\
                         fn r{f}(x: Int) -> Int {{ s{f}0(x) + s{f}1(x) + s{f}2(x) }}\n",
                        " + v".repeat(100)
                    )
                })
                .concat();
            let shapes = [
                (
                    "a",
                    104,
                    hs.clone(),
                    ("p, x: Int", format!("if x == 0 {{ p(0) }} else {{ head(cons(xf, nil))(0) + {calls} }}")),
                    format!("{over}a(|y: Int| d4(y) + 1, n)"),
                    format!("{fits}a(|y: Int| c3(y) + 1, 2)"),
                ),
                (
                    "u",
                    189,
                    format!(
                        "{hs}fn u(p, x: Int) -> Int {{ {calls} }}\n\
                         fn w(x: Int) -> Int {{ {over}u(|y: Int| d4(y) + 1, x) }}\n"
                    ),
                    ("x: Int", "head(cons(xf, nil))(x) + w(x)".to_owned()),
                    format!("{fits}u(|y: Int| c3(y) + 1, n)"),
                    "a(1)".to_owned(),
                ),
                (
                    "m2",
                    15_660,
                    copied,
                    ("x: Int", "head(cons(xf, nil))(x) + r2(x)".to_owned()),
                    "r1(n)".to_owned(),
                    "a(1)".to_owned(),
                ),
            ];
            for (blamed, value, fns, (params, a), xf, main) in shapes {
                let [in_place, late] = [false, true].map(|late| {
                    let written = [("a", params, a.as_str()), ("xf", "n: Int", xf.as_str())];
                    let core = written_out(late, &fns, &written, &main);
                    let rw = rewrite(&core).unwrap_or_else(|| panic!("{blamed}, late {late}: gave up"));
                    let program = lower(&core).unwrap_or_else(|e| panic!("{blamed}, late {late}: {e}")).program;
                    assert_eq!(rxm_int(&program), Some(Value::Int(value)), "{blamed}, late {late}");
                    let mut fns: Vec<(String, usize)> = functions(&rw.core)
                        .into_iter()
                        .map(|(name, params)| (name.split("$k").next().unwrap_or_default().to_owned(), params.len()))
                        .collect();
                    fns.sort();
                    (fns, nodes(&rw.core))
                });
                // Its closure parameter is a run-time value, so one copy takes both parameters.
                let copies: Vec<usize> = in_place.0.iter().filter(|(n, _)| n == blamed).map(|(_, p)| *p).collect();
                assert_eq!(copies, [2], "{blamed}: {:?}", in_place.0);
                assert_eq!(late, in_place, "{blamed}");
            }
        });
    }

    /// How the first try stops.
    fn first_stop(core: &Core) -> Option<Stop> {
        let core = rename(core);
        let an = Analysis::of(&core);
        let s = an.only_called(&BTreeSet::new());
        Kc::new(&an, &s, an.nodes * SIZE_FACTOR, max_id(&core) + 1).run(&core).err()
    }

    /// Where the walk passes the output's bound, only what comes before that in the source counts. `a` writes out
    /// `xf`, and `xf` writes out `xg`, where the stop is. The copies the two outer bodies ask for after it,
    /// however many, are not blamed, nor is the bound where `xg` has a closure nested too deep and what passes the
    /// bound follows it.
    #[test]
    fn the_output_bound_counts_in_the_source_order() {
        on_8_mib(|| {
            // Shallow, so that a hundred of them pass the bound and each still has room inside a body.
            let group = format!("({})", vec!["v"; 20].join(" + "));
            let big = format!("fn big(v: Int) -> Int {{ {} }}\n", vec![group; 10].join(" + "));
            let many = vec!["head(cons(big, nil))(x)"; 100].join(" + ");
            let one = "fn q(hq, v: Int) -> Int { hq(v) }\nfn m(hm, v: Int) -> Int { hm(v) }\n";
            let three = "m(|y: Int| y + 1, x) + m(|y: Int| y + 2, x) + m(|y: Int| y + 3, x)";
            let over = nested("d", MAX_NESTING);
            let shapes = [
                ("hq", format!("q(|y: Int| y, x) + head(cons(NEXT, nil))(x) + {three}"), many.clone()),
                ("hm", format!("head(cons(NEXT, nil))(x) + {many}"), format!("{over}m(|y: Int| d4(y) + 1, x)")),
            ];
            for (blamed, outer, xg) in shapes {
                let (a, xf) = (outer.replace("NEXT", "xf"), outer.replace("NEXT", "xg"));
                let written =
                    [("a", "x: Int", a.as_str()), ("xf", "x: Int", xf.as_str()), ("xg", "x: Int", xg.as_str())];
                for late in [false, true] {
                    let stop = first_stop(&written_out(late, &format!("{big}{one}"), &written, "a(1)"));
                    assert!(
                        matches!(&stop, Some(Stop::Fault(name)) if name == blamed),
                        "{blamed}, late {late}: {stop:?}"
                    );
                }
            }
        });
    }

    /// A body walked late still knows which closures it is written out inside, so a function that writes
    /// itself out as a value ends the pass there and not at the output's bound, which would blame `f`.
    #[test]
    fn a_function_that_writes_itself_out_late_ends_the_pass() {
        on_8_mib(|| {
            let lets = lets();
            let stop = first_stop(&core_of(&format!(
                "fn ap(f, v) {{ f(v) }}\n\
                 fn r(x: Int) -> Int {{ {lets}if x == 0 {{ x }} else {{ head(cons(r, nil))(0) }} }}\n\
                 ap(|x| x, r(1))"
            )));
            assert!(matches!(stop, Some(Stop::GiveUp)), "{stop:?}");
        });
    }

    /// The closures a body walked late is written out inside are not around the copies built after it. `f` leaves
    /// `g`'s body for later, and then `ap`'s copy writes `g` out again, which is no function inside itself.
    #[test]
    fn a_copy_built_after_a_late_body_starts_outside_its_closures() {
        on_8_mib(|| {
            let lets = lets();
            let core = core_of(&format!(
                "fn g(x: Int) -> Int {{ {lets}x + 1 }}\n\
                 fn f(x: Int) -> Int {{ {lets}head(cons(g, nil))(x) }}\n\
                 fn ap(h, v: Int) -> Int {{ h(v) + head(cons(g, nil))(v) }}\n\
                 head(cons(f, nil))(1) + ap(|y: Int| y + 1, 2)"
            ));
            let rw = rewrite(&core).expect("a rewrite");
            assert_eq!(rxm_int(&lower_program(&rw.core).unwrap()), Some(Value::Int(8)));
        });
    }

    /// Bodies written out one after another do not add up: only one inside another does. `b` has room in `main`, and
    /// has it again after the first is done, but none inside `c`.
    #[test]
    fn bodies_side_by_side_are_not_left_for_later() {
        on_8_mib(|| {
            let lets = lets();
            // How many bodies the walk of `main` leaves.
            let left = |main: &str| {
                let core = rename(&core_of(&format!(
                    "fn b(x: Int) -> Int {{ {lets}x }}\nfn c(x: Int) -> Int {{ {lets}head(cons(b, nil))(x) }}\n{main}"
                )));
                let an = Analysis::of(&core);
                let s = an.only_called(&BTreeSet::new());
                let mut kc = Kc::new(&an, &s, an.nodes * SIZE_FACTOR, max_id(&core) + 1);
                kc.open = kc.height(&core);
                kc.val(&core, &Env::default()).expect("the walk ends");
                kc.events.iter().filter(|(_, event)| matches!(event, Event::Body(_))).count()
            };
            assert_eq!(left("head(cons(b, nil))(1) + head(cons(b, nil))(2)"), 0);
            assert_eq!(left("head(cons(c, nil))(1)"), 1);
        });
    }

    /// Each function writes the next one out as a value and the last hands `h` a closure nested too deep. The
    /// lambdas of the bodies around that stop count against the output's bound, walked late or in place: with a
    /// bound one lower, the bound is what stops the walk, and it blames `hm`.
    #[test]
    fn a_body_that_stops_counts_the_lambdas_around_it() {
        // The least bound under which the nesting is blamed.
        let least = |late: bool, fns: usize| -> usize {
            let lets = if late { lets() } else { String::new() };
            let mut src = "fn m(hm, v: Int) -> Int { hm(v) }\nfn h(hh, v: Int) -> Int { hh(v) }\n".to_owned();
            for i in 1..fns {
                let next = i + 1;
                src +=
                    &format!("fn f{i}(x: Int) -> Int {{ {lets}m(|y: Int| y + 1, x) + head(cons(f{next}, nil))(x) }}\n");
            }
            let over = nested("d", MAX_NESTING);
            src += &format!("fn f{fns}(x: Int) -> Int {{ {lets}{over}h(|y: Int| d4(y) + 1, x) }}\nf1(1)");
            let core = rename(&core_of(&src));
            let an = Analysis::of(&core);
            let s = an.only_called(&BTreeSet::new());
            let blames = |bound: usize, name: &str| {
                let stop = Kc::new(&an, &s, bound, max_id(&core) + 1).run(&core).err();
                matches!(stop, Some(Stop::Fault(blamed)) if blamed == name)
            };
            let least = (1..200).find(|&bound| blames(bound, "hh")).expect("the nesting is blamed");
            assert!(blames(least - 1, "hm"), "late {late}, {fns} functions");
            least
        };
        on_8_mib(move || {
            for late in [false, true] {
                // A function more makes six nodes before the stop: three for the call of `m`, then `head`,
                // `cons` and the lambda of the next body.
                assert_eq!(least(late, 5), least(late, 2) + 3 * 6, "late {late}");
            }
        });
    }

    /// Known `go` closures meet at `ap`'s parameter, so the rewrite keeps a cycle, which `defunc` emits as one
    /// binding group: the rewrite lowers, and it and the program as built give the same value.
    #[test]
    fn a_rewrite_that_keeps_a_cycle_lowers() {
        let src = "let inc x = x + 1 let ap f x = f x let rec go n f x = if n = 0 then f x else go (n - 1) f (f x) \
                   let main = ap (if 1 = 1 then go 2 inc else inc) (go 0 inc 0)";
        let core = core_in(Language::Ml, Currying::Curried, src);
        let rw = rewrite(&core).expect("a rewrite");
        assert_eq!(rxm_nat(&lower_program(&rw.core).expect("the rewrite lowers")), Value::Nat(4));
        assert_eq!(rxm_nat(&lower_program(&core).unwrap()), Value::Nat(4));
    }

    /// A program `lower_program` refuses can still run optimized; one refused both ways is refused as built.
    #[test]
    fn refused_as_built_runs_optimized() {
        // The nested `g` is used where a later `let` rebinds the `n` it reads, which `defunc` refuses; the
        // rewrite calls the known closure `ap` receives directly, with the `n` it read.
        let core = core_of("fn ap(f, v) { f(v) } fn p(n) { fn g(x) { x + n } let n = 100; ap(g, 1) } p(5)");
        let Err(LowerError::Unsupported { what, .. }) = lower_program(&core) else { panic!("lowers as built") };
        assert_eq!(what, "nested function `g` used where `n` is rebound");
        assert_eq!(rxm_nat(&lower_program_as(&core, RxmForm::Optimized).unwrap()), Value::Nat(6));

        let core = core_of("fn ap(f, x) { f(x) } ap(head, [1])");
        let built = lower_program(&core).expect_err("refused as built");
        assert_eq!(lower_program_as(&core, RxmForm::Optimized).expect_err("refused optimized"), built);
    }

    /// A packed closure that captures only packed closures (no bare run-time capture) still unpacks its
    /// own pack instead of leaking `Atom::Hole` and falling back to as-built.
    #[test]
    fn packed_closure_capturing_only_packed_closures_unpacks() {
        let src = "fn apply_then(k, x) { let m = k(x); m(10) } \
                   fn wrap(f, g) { apply_then(|x| |y| f(x) + g(y), 5) } \
                   let a = 1; let b = 2; let c = 3; let d = 4; \
                   wrap(|x| x + a + b, |x| x * c + d)";
        let core = core_of(src);
        let rw = rewrite(&core).expect("specializes instead of falling back to as-built");
        lower_rxm(&rw.core).expect("lowers first order");
        assert_eq!(rxm_nat(&lower_program(&rw.core).unwrap()), Value::Nat(42));
    }
}
