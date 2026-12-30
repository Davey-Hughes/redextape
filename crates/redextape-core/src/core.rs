//! The Core AST — the minimal, desugared IR that is the synchronization anchor (spec §5.4). Both
//! backends read this tree; every node carries a stable `NodeId` used as the source-map key.

use std::borrow::Cow;
use std::sync::Arc;

/// Stable identifier for a Core node (the source-map / sync anchor key).
pub type NodeId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Div,
    Mod,
    IAdd,
    ISub,
    IMul,
    IDiv,
    IMod,
    IEq,
    INe,
    ILt,
    ILe,
    IGt,
    IGe,
}

impl BinOp {
    /// True for signed (`Int`) operators; false for unsigned (`Nat`) operators.
    #[must_use]
    pub const fn is_signed(self) -> bool {
        matches!(
            self,
            BinOp::IAdd
                | BinOp::ISub
                | BinOp::IMul
                | BinOp::IDiv
                | BinOp::IMod
                | BinOp::IEq
                | BinOp::INe
                | BinOp::ILt
                | BinOp::ILe
                | BinOp::IGt
                | BinOp::IGe
        )
    }

    /// True for the operators whose result is an `Int`: the signed ones but for the comparisons.
    #[must_use]
    pub const fn makes_int(self) -> bool {
        matches!(self, BinOp::IAdd | BinOp::ISub | BinOp::IMul | BinOp::IDiv | BinOp::IMod)
    }
}

#[derive(Clone, Debug)]
pub enum Core {
    Nat(NodeId, u64),
    Int(NodeId, i64),
    Bool(NodeId, bool),
    /// The internal unit value — the result of a tail-less block (used only for its statements'
    /// effects). Never written by the user; the typechecker keeps it out of value positions.
    /// Distinct from `Nat(_, 0)` so the oracle's observable result is unambiguous.
    Unit(NodeId),
    Var(NodeId, String),
    BinOp(NodeId, BinOp, Box<Core>, Box<Core>),
    If(NodeId, Box<Core>, Box<Core>, Box<Core>),
    /// n-ary abstraction `|p0, p1, ...| body`. A closure the reference interpreter makes shares both
    /// parts, so making one copies nothing. `Arc`, as a `Core` may be built on one thread and run on another.
    Lambda(NodeId, Arc<[String]>, Arc<Core>),
    /// n-ary application `callee(a0, a1, ...)`.
    Apply(NodeId, Box<Core>, Vec<Core>),
    /// Non-recursive binding: `let name = value in body`. `mutable` drives backend lowering
    /// (tape cell / store-passing) — the interpreter treats every binding as a mutable slot.
    Let {
        id: NodeId,
        name: String,
        mutable: bool,
        value: Box<Core>,
        body: Box<Core>,
    },
    /// Recursive binding (from `fn`): `letrec name = value in body`; `value` is always a Lambda.
    LetRec {
        id: NodeId,
        name: String,
        value: Box<Core>,
        body: Box<Core>,
    },
    /// Mutually recursive bindings: `letrec f1 = v1 and … and fn = vn in body`. Every value is a
    /// `Lambda`, and every name is in scope in every value AND in the body.
    ///
    /// Constructed only for a genuine group (n >= 2) — a single recursive binding stays `LetRec`.
    LetRecGroup(NodeId, Vec<(String, Core)>, Box<Core>),
    /// Evaluate `first` for effect (discard its value), then evaluate `then` for the result.
    Seq(NodeId, Box<Core>, Box<Core>),
    /// `name = value` — evaluates to the internal unit value.
    Assign(NodeId, String, Box<Core>),
    /// `while cond { body }` — evaluates to the internal unit value.
    While(NodeId, Box<Core>, Box<Core>),
    /// Stop the program with this text: `panic("text")`, or the failing branch of an `assert`. It
    /// produces no value, so it stands in any position. The text is a literal the program carries,
    /// costing no steps.
    Fail(NodeId, String),
    /// `inner`, whose value the λ-calculus must read in full before going on, because a fault in it is
    /// the program's answer even when nothing else reads it. Every other leg runs `inner` as written:
    /// they work out every value, so a strict leg's `Demand` is `inner` and costs no step. Desugar
    /// wraps a bound value or a statement's value in one, with the shape its type gives (see
    /// `docs/language.md`, "What each backend can run").
    Demand(NodeId, Shape, Box<Core>),
}

/// The shape of a value, as far as λ can check it: how to walk the value to its leaves so that every
/// fault inside it happens. From the value's type, by `desugar`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A Church numeral: a `Nat`, a `Char`, or the unit value.
    Nat,
    /// A signed integer.
    Int,
    /// A Scott boolean.
    Bool,
    /// A Scott list of these.
    List(Box<Shape>),
    /// A fixed run of parts, as a tuple or a record lowers: a Scott list of exactly these.
    Cells(Vec<Shape>),
    /// A named sum's value: a tag, then the fields of the variant the tag names, by tag.
    Sum(Vec<Vec<Shape>>),
    /// A recursive type: `Back(0)` inside it stands for the whole of it again.
    Fix(Box<Shape>),
    /// The `Fix` this many binders out.
    Back(u32),
    /// Nothing λ can walk: a function, or a type the program leaves open.
    Opaque,
}

impl Core {
    #[must_use]
    pub fn id(&self) -> NodeId {
        match self {
            Core::Nat(id, _)
            | Core::Int(id, _)
            | Core::Bool(id, _)
            | Core::Unit(id)
            | Core::Var(id, _)
            | Core::BinOp(id, ..)
            | Core::If(id, ..)
            | Core::Lambda(id, ..)
            | Core::Apply(id, ..)
            | Core::Seq(id, ..)
            | Core::Assign(id, ..)
            | Core::While(id, ..)
            | Core::Let { id, .. }
            | Core::LetRec { id, .. }
            | Core::LetRecGroup(id, ..)
            | Core::Demand(id, ..)
            | Core::Fail(id, _) => *id,
        }
    }

    /// The id `id` reads, to give a node a new one.
    pub fn id_mut(&mut self) -> &mut NodeId {
        match self {
            Core::Nat(id, _)
            | Core::Int(id, _)
            | Core::Bool(id, _)
            | Core::Unit(id)
            | Core::Var(id, _)
            | Core::BinOp(id, ..)
            | Core::If(id, ..)
            | Core::Lambda(id, ..)
            | Core::Apply(id, ..)
            | Core::Seq(id, ..)
            | Core::Assign(id, ..)
            | Core::While(id, ..)
            | Core::Let { id, .. }
            | Core::LetRec { id, .. }
            | Core::LetRecGroup(id, ..)
            | Core::Demand(id, ..)
            | Core::Fail(id, _) => id,
        }
    }

    /// `self` with every `Demand` around it taken off: what a strict leg runs.
    #[must_use]
    pub fn without_demand(&self) -> &Core {
        let mut c = self;
        while let Core::Demand(_, _, inner) = c {
            c = inner;
        }
        c
    }

    /// `self` with no `Demand` anywhere in it, every other node and id as it was: the program a strict leg
    /// runs. The rxm lowerings start from it, so no pass after them has to look past a `Demand` for the
    /// shape it matches, count one as a node or a level, or number its own nodes past one. Borrowed when
    /// there is none. Iterative, for the reason `for_each_child` gives.
    #[must_use]
    pub fn without_demands(&self) -> Cow<'_, Core> {
        enum Step<'a> {
            Visit(&'a Core),
            Build(&'a Core),
        }
        if !self.holds_demand() {
            return Cow::Borrowed(self);
        }
        let mut todo = vec![Step::Visit(self)];
        let mut built = Vec::new();
        while let Some(step) = todo.pop() {
            match step {
                Step::Visit(node) => {
                    let node = node.without_demand();
                    todo.push(Step::Build(node));
                    node.for_each_child(&mut |c| todo.push(Step::Visit(c)));
                }
                Step::Build(node) => {
                    let node = node.with_children(&mut built);
                    built.push(node);
                }
            }
        }
        built.pop().map_or(Cow::Borrowed(self), Cow::Owned)
    }

    fn holds_demand(&self) -> bool {
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            if matches!(node, Core::Demand(..)) {
                return true;
            }
            node.for_each_child(&mut |c| stack.push(c));
        }
        false
    }

    /// `self`'s own node over the children at the end of `built`, its first child last.
    fn with_children(&self, built: &mut Vec<Core>) -> Core {
        // `without_demands` builds every child first, so there is always one here.
        let mut next = || built.pop().unwrap_or(Core::Unit(self.id()));
        match self {
            Core::Nat(id, n) => Core::Nat(*id, *n),
            Core::Int(id, n) => Core::Int(*id, *n),
            Core::Bool(id, b) => Core::Bool(*id, *b),
            Core::Unit(id) => Core::Unit(*id),
            Core::Var(id, name) => Core::Var(*id, name.clone()),
            Core::Fail(id, text) => Core::Fail(*id, text.clone()),
            Core::BinOp(id, op, ..) => Core::BinOp(*id, *op, Box::new(next()), Box::new(next())),
            Core::Seq(id, ..) => Core::Seq(*id, Box::new(next()), Box::new(next())),
            Core::While(id, ..) => Core::While(*id, Box::new(next()), Box::new(next())),
            Core::If(id, ..) => Core::If(*id, Box::new(next()), Box::new(next()), Box::new(next())),
            Core::Lambda(id, params, _) => Core::Lambda(*id, params.clone(), Arc::new(next())),
            Core::Assign(id, name, _) => Core::Assign(*id, name.clone(), Box::new(next())),
            Core::Demand(id, shape, _) => Core::Demand(*id, shape.clone(), Box::new(next())),
            Core::Apply(id, _, args) => {
                let callee = Box::new(next());
                Core::Apply(*id, callee, args.iter().map(|_| next()).collect())
            }
            Core::Let { id, name, mutable, .. } => {
                let value = Box::new(next());
                Core::Let { id: *id, name: name.clone(), mutable: *mutable, value, body: Box::new(next()) }
            }
            Core::LetRec { id, name, .. } => {
                let value = Box::new(next());
                Core::LetRec { id: *id, name: name.clone(), value, body: Box::new(next()) }
            }
            Core::LetRecGroup(id, bindings, _) => {
                let bindings = bindings.iter().map(|(name, _)| (name.clone(), next())).collect();
                Core::LetRecGroup(*id, bindings, Box::new(next()))
            }
        }
    }

    /// Visit each direct child once. NON-RECURSIVE by contract: `Core` carries a hand-written
    /// iterative `Drop` precisely because a big list literal or long statement sequence desugars to a
    /// spine tens of thousands of nodes deep, and recursive traversal of that spine aborts the process
    /// with an uncatchable stack overflow. A caller walks the tree with its own explicit worklist (see
    /// `all_ids` in `tests/sourcemap_coverage.rs`); this method must never call itself.
    pub fn for_each_child<'a>(&'a self, f: &mut impl FnMut(&'a Core)) {
        match self {
            Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Var(..) | Core::Fail(..) => {}
            Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
                f(a);
                f(b);
            }
            Core::If(_, c, t, e) => {
                f(c);
                f(t);
                f(e);
            }
            Core::Lambda(_, _, body) => f(body),
            Core::Assign(_, _, body) | Core::Demand(_, _, body) => f(body),
            Core::Apply(_, callee, args) => {
                f(callee);
                for a in args {
                    f(a);
                }
            }
            Core::Let { value, body, .. } | Core::LetRec { value, body, .. } => {
                f(value);
                f(body);
            }
            Core::LetRecGroup(_, bindings, body) => {
                for (_, value) in bindings {
                    f(value);
                }
                f(body);
            }
        }
    }

    /// `for_each_child` with each child mutable, and non-recursive for the same reason.
    pub(crate) fn for_each_child_mut<'a>(&'a mut self, f: &mut impl FnMut(&'a mut Core)) {
        match self {
            Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Var(..) | Core::Fail(..) => {}
            Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
                f(a);
                f(b);
            }
            Core::If(_, c, t, e) => {
                f(c);
                f(t);
                f(e);
            }
            Core::Lambda(_, _, body) => f(Arc::make_mut(body)),
            Core::Assign(_, _, body) | Core::Demand(_, _, body) => f(body),
            Core::Apply(_, callee, args) => {
                f(callee);
                args.iter_mut().for_each(f);
            }
            Core::Let { value, body, .. } | Core::LetRec { value, body, .. } => {
                f(value);
                f(body);
            }
            Core::LetRecGroup(_, bindings, body) => {
                for (_, value) in bindings {
                    f(value);
                }
                f(body);
            }
        }
    }
}

/// Hand-written iterative destructor. `Core` is a recursively-owned tree (`Box<Core>` / `Vec<Core>`
/// children), and a big list literal or long statement sequence desugars to a spine tens of
/// thousands of nodes deep. The compiler-generated recursive `drop_in_place` would recurse once per
/// level and abort the process with a stack overflow (SIGABRT — uncatchable) when that spine is
/// dropped in `run`/`analyze`. Instead we unlink every owned child into an explicit heap worklist
/// and drain it, so teardown uses bounded stack regardless of tree depth.
impl Drop for Core {
    fn drop(&mut self) {
        let mut stack: Vec<Core> = Vec::new();
        take_core_children(self, &mut stack);
        while let Some(mut node) = stack.pop() {
            take_core_children(&mut node, &mut stack);
            // `node` is now childless, so its own (re-entrant) drop here is shallow.
        }
    }
}

/// Move every owned `Core` child of `n` into `stack`, leaving a trivial childless leaf
/// (`Core::Nat(0, 0)`) behind so `n`'s subsequent drop does not recurse into the moved-out subtree.
fn take_core_children(n: &mut Core, stack: &mut Vec<Core>) {
    match n {
        // Same grouping `for_each_child` above uses: all three have exactly two `Box<Core>` children
        // in the same positions, so the teardown is identical — and if one of them ever grows a third
        // child, this `|`-pattern stops compiling rather than silently under-draining it.
        Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
            stack.push(*std::mem::replace(a, Box::new(Core::Nat(0, 0))));
            stack.push(*std::mem::replace(b, Box::new(Core::Nat(0, 0))));
        }
        Core::If(_, a, b, c) => {
            stack.push(*std::mem::replace(a, Box::new(Core::Nat(0, 0))));
            stack.push(*std::mem::replace(b, Box::new(Core::Nat(0, 0))));
            stack.push(*std::mem::replace(c, Box::new(Core::Nat(0, 0))));
        }
        // A body a closure or another copy of the tree still shares is theirs to take apart.
        Core::Lambda(_, _, b) => {
            if let Some(b) = Arc::get_mut(b) {
                stack.push(std::mem::replace(b, Core::Nat(0, 0)));
            }
        }
        Core::Assign(_, _, b) | Core::Demand(_, _, b) => {
            stack.push(*std::mem::replace(b, Box::new(Core::Nat(0, 0))));
        }
        Core::Apply(_, f, args) => {
            stack.push(*std::mem::replace(f, Box::new(Core::Nat(0, 0))));
            stack.extend(std::mem::take(args));
        }
        Core::Let { value, body, .. } | Core::LetRec { value, body, .. } => {
            stack.push(*std::mem::replace(value, Box::new(Core::Nat(0, 0))));
            stack.push(*std::mem::replace(body, Box::new(Core::Nat(0, 0))));
        }
        Core::LetRecGroup(_, bindings, body) => {
            // Every binding's value is an unboxed `Core` in the vec (not a `Box<Core>`), so draining
            // the vec moves each one directly onto the worklist — no placeholder needed for them (the
            // vec itself becomes empty, which is already childless). The body is still `Box<Core>`, so
            // it gets the usual placeholder swap.
            for (_, value) in std::mem::take(bindings) {
                stack.push(value);
            }
            stack.push(*std::mem::replace(body, Box::new(Core::Nat(0, 0))));
        }
        // Truly childless leaves.
        Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Var(..) | Core::Fail(..) => {}
    }
}

/// The largest `NodeId` `NodeGen` will issue. Reaching it stops issuance rather than wrapping.
///
/// **The value is chosen against `i32`, not against memory.** It is below `i32::MAX`
/// (2,147,483,647), which is what makes `viewmodel::LinkIndex::build`'s `i32::try_from(node)`
/// provably succeed instead of merely usually succeeding: the `tm_owner` leg crosses to JavaScript as
/// an `Int32Array`, and a `NodeId` past `2^31` would go negative under the cast — landing on `-1` for
/// the one id that turns it exactly, and so becoming indistinguishable from "this state has no
/// owner", or on some other negative value that `web/src/link.ts`'s `nodeForState` collapses to the
/// same `null`.
///
/// `desugar` has no depth guard of its own, so `parser::MAX_TOKENS` (100,000) is what bounds real
/// issuance — roughly one id per token, and at most `2 * parser::MAX_TUPLE_PARTS` for a projection's.
/// No memory argument justifies a tighter number: a `Core` tree of 10^9 nodes is impossible at >= 40
/// bytes a node, so this ceiling exists to bound the COUNTER, not the tree.
///
/// See `docs/superpowers/specs/2026-08-11-count-bounds-design.md` §4.3.
pub const MAX_NODE_ID: NodeId = 1_000_000_000;

/// Monotonic `NodeId` source. Every desugar run uses a fresh one starting at 0.
#[derive(Default)]
pub struct NodeGen {
    next: NodeId,
    /// Whether issuance has reached `MAX_NODE_ID`. Once true, every `fresh()` returns `MAX_NODE_ID` again,
    /// so ids are no longer unique and anything keyed by `NodeId` — all three legs of `SourceMap` — would
    /// collide on that one id. Only this module's tests read it.
    exhausted: bool,
}

impl NodeGen {
    /// A generator whose first `fresh()` returns `next`. Used by synthetic passes (e.g. `defunc`)
    /// that mint new nodes and must not collide with an existing tree's ids: seed past its max id.
    ///
    /// **CLAMPED TO `MAX_NODE_ID`, because this is the door a wrap would be reachable through.** A `Core`
    /// tree of 4.29 billion nodes cannot be built — `MAX_TOKENS` holds real issuance to ~100,000 — but
    /// `seeded` is `pub` and takes an arbitrary `u32`, so without the clamp `seeded(u32::MAX)` plus one
    /// `fresh()` would wrap from outside this module. A seed past the ceiling has already lost ids, so the
    /// generator is marked `exhausted` immediately rather than pretending the clamp was free.
    #[must_use]
    pub fn seeded(next: NodeId) -> Self {
        NodeGen { next: next.min(MAX_NODE_ID), exhausted: next > MAX_NODE_ID }
    }

    /// Issue the next id. **SATURATES AT `MAX_NODE_ID` rather than wrapping.**
    ///
    /// Wrapping is silent in release (the workspace's only `[profile]` setting is dev debug info, so no
    /// debug assertion catches it) and would re-issue id 0 to whatever mints next, colliding with the root
    /// of the tree and every early node, in the map the UI resolves clicks through.
    ///
    /// **SATURATION STILL REPEATS AN ID, and that is the honest trade rather than an oversight.** One
    /// known repeated id at a documented ceiling beats a silent restart at 0 that collides with the
    /// nodes most likely to be clicked. Making this fallible is the only fully correct fix — no id
    /// ever issued twice — and it ripples through every call site and `desugar`'s own return type,
    /// which cannot express refusal; `panic`/`expect`/`unwrap` are denied in library code
    /// (`[workspace.lints.clippy]` in `Cargo.toml`), so aborting is not available either.
    /// It sets the `exhausted` flag, but only this module's tests read it, so no caller outside them can
    /// find out that issuance saturated.
    ///
    /// `MAX_NODE_ID < i32::MAX`, so `LinkIndex::build`'s `NodeId -> i32` cast provably succeeds; its
    /// refusal stays as defence in depth — see its own doc.
    pub fn fresh(&mut self) -> NodeId {
        let id = self.next;
        if self.next >= MAX_NODE_ID {
            self.exhausted = true;
        } else {
            self.next += 1;
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(core: &Core) -> Vec<(NodeId, std::mem::Discriminant<Core>)> {
        let mut out = Vec::new();
        let mut stack = vec![core];
        while let Some(n) = stack.pop() {
            if !matches!(n, Core::Demand(..)) {
                out.push((n.id(), std::mem::discriminant(n)));
            }
            n.for_each_child(&mut |c| stack.push(c));
        }
        out
    }

    /// Every other node stays, in its place and with its id, and a tree with no `Demand` is not copied. The
    /// program holds every variant a source can write.
    #[test]
    fn without_demands_takes_off_every_demand_and_nothing_else() {
        let src = "fn even(n) { if n == 0 { true } else { odd(n - 1) } } fn odd(n) { if n == 0 { false } else { even(n - 1) } } \
                   fn g(x) { assert(x > 0, \"g\"); x } let mut s = 0; for x in [g(1), g(2)] { s += g(x); } \
                   let f = |y| y + s; while s > 100 { s = g(s); } let (a, b) = (f(1), even(4)); g(a);";
        let (program, ds) = crate::parser::parse(src);
        assert!(ds.is_empty(), "{ds:?}");
        let core = crate::desugar::desugar(&program.expect("parses"));
        let plain = core.without_demands();
        assert!(matches!(plain, Cow::Owned(_)), "the program holds a `Demand`");
        assert!(!plain.holds_demand());
        assert_eq!(ids(&plain), ids(&core));
        assert!(matches!(plain.without_demands(), Cow::Borrowed(_)), "a tree with none is lent back");
    }

    /// Lambdas nested to any depth are dropped on a small stack. No source program nests them so deep, but a
    /// `Core` built by hand can.
    #[test]
    fn nested_lambdas_drop_on_a_small_stack() {
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(|| {
                let mut core = Core::Unit(0);
                for id in 1..100_000 {
                    core = Core::Lambda(id, Arc::new([]), Arc::new(core));
                }
            })
            .expect("spawns")
            .join()
            .expect("drops without overflowing");
    }

    /// A statement spine of any length is copied on a small stack.
    #[test]
    fn without_demands_copies_a_long_spine_on_a_small_stack() {
        let copied = std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(|| {
                let mut core = Core::Demand(0, Shape::Nat, Box::new(Core::Nat(1, 7)));
                for id in 2..100_002 {
                    core = Core::Seq(id, Box::new(Core::Unit(id)), Box::new(core));
                }
                ids(&core.without_demands()).len()
            })
            .expect("spawns")
            .join()
            .expect("copies without overflowing");
        assert_eq!(copied, 200_001);
    }

    /// A seed past the ceiling must not wrap `next` to 0, which would collide the next id with the root of
    /// whatever tree is being built.
    #[test]
    fn a_seed_past_the_ceiling_never_recycles_id_zero() {
        let mut g = NodeGen::seeded(NodeId::MAX);
        assert!(g.exhausted, "a seed past MAX_NODE_ID has already lost ids, and says so");

        let first = g.fresh();
        let second = g.fresh();
        assert_eq!(first, MAX_NODE_ID, "clamped to the ceiling, not left at u32::MAX");
        assert_eq!(second, MAX_NODE_ID, "saturates rather than wrapping");
        assert_ne!(second, 0, "the wrap this guards against re-issued id 0");
    }

    /// THE POINT OF THE SPECIFIC VALUE. `viewmodel::LinkIndex::build` casts `NodeId -> i32` for the
    /// `tm_owner` leg (an `Int32Array` crossing to JavaScript). The ceiling sitting under `i32::MAX`
    /// is what turns that cast from "usually succeeds" into "provably succeeds", so the RELATION is
    /// what is pinned — not the literal, which may be tuned.
    #[test]
    fn every_issuable_node_id_fits_i32() {
        assert!(i32::try_from(MAX_NODE_ID).is_ok(), "MAX_NODE_ID must fit i32 for LinkIndex::build");
        let mut g = NodeGen::seeded(MAX_NODE_ID);
        assert!(i32::try_from(g.fresh()).is_ok(), "even the last id issuable must fit");
    }

    /// Ordinary issuance is untouched: consecutive, from zero, not exhausted. The guard must be
    /// invisible to every real tree.
    #[test]
    fn fresh_still_issues_consecutive_ids_from_zero() {
        let mut g = NodeGen::default();
        assert_eq!((g.fresh(), g.fresh(), g.fresh()), (0, 1, 2));
        assert!(!g.exhausted);

        // `seeded` below the ceiling is unchanged too — the `defunc` use, seeding past a tree's max id.
        let mut s = NodeGen::seeded(500);
        assert_eq!((s.fresh(), s.fresh()), (500, 501));
        assert!(!s.exhausted);
    }
}
