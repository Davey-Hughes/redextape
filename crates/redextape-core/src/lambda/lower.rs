//! Core AST -> de Bruijn lambda-term. This module has the functional path and the store-passing path
//! for `let mut`/`while`. Lowering is syntax-directed and total (returns `LowerError`, never panics).

use std::cell::OnceCell;
use std::collections::HashSet;

use crate::core::{Core, NodeId};
use crate::diagnostic::source_name;
use crate::lambda::encode;
use crate::lambda::force::forcer;
use crate::lambda::reduce::{MAX_TERM_DEPTH, depth_exceeds};
use crate::lambda::stores::{Calls, worked_out};
use crate::lambda::term::{Dir, LambdaTerm, Path, abs, app, app_owned, shift, var};
use std::sync::Arc;

/// Scope sentinel for a store binder introduced by store-passing. `$` is not a legal identifier
/// character, so this can never collide with a user variable (reads resolve to the innermost one).
const STORE: &str = "$store";
/// Scope sentinel for a `while`'s recursive `loop` binder.
const LOOP: &str = "$loop";
/// Scope sentinel for the tuple binder of a mutually recursive group's single fixpoint.
const GROUP: &str = "$group";
/// Scope sentinel for the binder a forcer hands a demanded value to (see `lower_value`).
const DEMANDED: &str = "$demanded";
/// Scope sentinel for each slot of a store taken apart by `on_slots`.
const SLOT: &str = "$slot";

/// Bounds EVERY recursive tree-walk in this module — the lowering itself
/// (`lower_expr`/`lower_group`/`lower_lambda`/`lower_region`/`lower_region_body`/`build_while`), and the
/// renaming and analyses run ahead of what they read (`check_closures`, `first_free_mention`,
/// `param_assigned_off_spine`, `assigns_captured`, `collect_region_vars`) — so lowering is TOTAL:
/// `LowerError::TooDeep`, never a native stack overflow, on any Core however deep. Deep-but-valid input is
/// routine: a long list literal desugars to a `cons`-`Apply` spine and a long statement sequence to a `Seq`
/// spine, neither bounded by `MAX_PARSE_DEPTH` (300), which counts only `parse_binary`/block nesting.
///
/// Rather than thread a live counter through all of those, this module measures the input's nesting
/// depth ONCE, ITERATIVELY (`too_deep_node`, an explicit worklist — no native recursion, mirroring
/// the `Drop` impl in `core.rs` and `defunc`'s guard of the same shape), before any recursive pass runs:
/// each of those walks descends only into sub-trees of `core`, so bounding `core`'s own height bounds
/// them all. THE ANALYSES ARE WHY. `check_closures` walks a lambda's whole body before that body
/// is lowered, so a counter carried by `lower_expr` alone would still abort on a shallow `fn` wrapping
/// a deep list.
///
/// 700 rather than the 580 of `lower_rxm::MAX_LOWER_DEPTH`/`defunc::MAX_DEFUNC_DEPTH`: same 8 MiB
/// production stack and the same ~2x margin (the invariant is the margin, not a numeric match to
/// another guard), but these frames differ in size from `lower_into`'s, so the number follows this
/// module's own measurement: an unguarded lowering overflows an 8 MiB debug-build stack by depth 1473
/// on its fattest reachable shape, a store-passing region's statement spine. 700 keeps ~2.1x below that,
/// and it is exactly `interp::MAX_EVAL_DEPTH`, so the λ backend refuses nothing the reference
/// interpreter can evaluate: structural nesting past 700 already faults there. Do NOT tune this against
/// a smaller test thread — see `lower_rxm::MAX_LOWER_DEPTH`'s doc for why.
const MAX_LAMBDA_LOWER_DEPTH: u32 = 700;

/// The largest literal the λ lowering accepts. Its Church numeral is as deep as the reducer will step
/// (`MAX_TERM_DEPTH`, the numeral's two binders on top of its spine), so a larger one could only be
/// refused at its first step, and the bound loses nothing the λ view could show; a literal inside a larger
/// program sits deeper still. It also bounds the numeral's size, which is as large as its value: wasm32's memory is
/// bounded, and running out of it aborts the whole module, every other leg with it.
pub const MAX_LAMBDA_LITERAL: u64 = MAX_TERM_DEPTH as u64 - 2;

/// The largest signed-literal magnitude the λ lowering accepts. Its sign-magnitude encoding
/// `\s. s sign (church |v|)` sits four nodes deeper than the magnitude's spine (the numeral's
/// two binders plus the outer `Abs` and `App` wrapping it), so a larger magnitude exceeds
/// `MAX_TERM_DEPTH` on its own.
pub const MAX_LAMBDA_INT_LITERAL: u64 = MAX_TERM_DEPTH as u64 - 4;

// `lower` refuses nothing on shared-subterm grounds: `term.rs`'s `shift` and `subst` return their argument's
// allocation when no free index is in range, and `reduce.rs`'s `depth_exceeds` reads a stored `depth`, so a
// shared subterm's logical size is not paid per step.
//
// Full record: the λ section of `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`;
// `docs/superpowers/specs/2026-07-31-lambda-shared-subterm-guard-design.md` §10; instruments
// `examples/shift_cost_probe.rs` for the `shift`/`subst` short-circuit and `examples/guard_hole_probe.rs`
// for a shared-subterm guard's verdict per row.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LowerError {
    /// A closure assigns a variable captured from an outer scope (§5.3 — v1 limitation).
    StatefulClosure { node: NodeId },
    /// A construct the lambda backend does not yet support.
    Unsupported { node: NodeId, what: String },
    /// Core nested deeper than the lowering guard allows (bounds this module's native recursion).
    TooDeep { node: NodeId },
    /// A value a store would hold whose term is too deep to `shift` (`refuse_unshiftable`). Apart from
    /// `Unsupported` because it refuses the whole program wherever it turns up, where `lower_region_body`
    /// has another way to lower a statement whose value is `Unsupported`.
    DeepValue { node: NodeId },
}

/// The reason a reader is shown for each decline. The session's λ status and the command line's refusal both
/// print it, so the page and the terminal give a program the same reason.
impl std::fmt::Display for LowerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LowerError::StatefulClosure { .. } => {
                f.write_str("a closure assigns a variable captured from an outer scope")
            }
            LowerError::Unsupported { what, .. } => write!(f, "the λ backend does not support {what}"),
            LowerError::TooDeep { .. } => {
                write!(f, "the program nests deeper than the λ lowering's {MAX_LAMBDA_LOWER_DEPTH} levels")
            }
            LowerError::DeepValue { .. } => {
                write!(f, "the λ backend does not support a value nested past {MAX_TERM_DEPTH} levels")
            }
        }
    }
}

/// The `fix` combinator (call-by-name Y): `\f. (\x. f (x x)) (\x. f (x x))`.
fn fix() -> LambdaTerm {
    let inner = abs("x", app(var(1), app(var(0), var(0))));
    abs("f", app(inner.clone(), inner))
}

// --- Store-passing helpers (§5.2) -----------------------------------------------------------
//
// The store of `k` mutable variables is the Scott k-tuple `\sel. sel v0 v1 ... v(k-1)`. Reading
// slot `i` applies the store to a selector that projects the i-th of k arguments; updating slot `i`
// rebuilds the tuple with the other slots re-projected from the old store. All three are pure
// `LambdaTerm` builders unit-tested via the reducer.

/// Build the store `\sel. sel v0 ... v(k-1)`. Each value moves under the new `\sel` binder, so its
/// free variables shift by one.
fn store_of(values: &[LambdaTerm]) -> LambdaTerm {
    let mut body = var(0); // sel
    for v in values {
        body = app(body, shift(1, 0, v));
    }
    abs("sel", body)
}

/// The selector `\v0. ... \v(k-1). vi` — picks the i-th of `k` arguments. Under `k` binders the
/// i-th (from the outside) is `var(k - 1 - i)`.
fn selector(i: usize, k: usize) -> LambdaTerm {
    // `k` is `StoreCtx::k()` — the count of distinct mutable-variable names in one store-passing
    // region — and a region's mutable-variable count cannot exceed `core`'s nesting depth: each `let
    // mut` inside a region adds one level of `Seq`/`Let` nesting to reach it, and `too_deep_node`
    // refuses any `core` deeper than `MAX_LAMBDA_LOWER_DEPTH` (700) before `lower_expr` — and hence
    // this function — ever runs. `k` is therefore at most 700, far inside `u32`.
    #[allow(clippy::cast_possible_truncation)]
    let mut body = var((k - 1 - i) as u32);
    for _ in 0..k {
        body = abs("v", body);
    }
    body
}

/// A region's `k` selectors, each built when first asked for and shared from then on.
///
/// A selector is closed and `k` nodes, and `update` projects every slot it does not replace: a selector
/// built per projection is `k * k` nodes for each statement of a region, where sharing costs them once.
struct Selectors(Vec<OnceCell<LambdaTerm>>);

impl Selectors {
    fn new(k: usize) -> Selectors {
        Selectors(vec![OnceCell::new(); k])
    }

    /// `selector(i, k)`, for `i` below `k`.
    fn get(&self, i: usize) -> LambdaTerm {
        self.0[i].get_or_init(|| selector(i, self.0.len())).clone()
    }
}

/// Read slot `i`: `store (\v0...v(k-1). vi)`.
fn project(store: LambdaTerm, i: usize, selectors: &Selectors) -> LambdaTerm {
    app(store, selectors.get(i))
}

/// Rebuild the store with slot `i` replaced by `new` (other slots re-projected from `store`).
///
/// `new` is taken by value even though the loop below only ever `.clone()`s it (once, on the single
/// iteration where `j == i`) — narrowing the parameter to `&LambdaTerm` would fix that, but `update`
/// is called directly from `#[cfg(test)] mod tests` (`store_update_replaces_one_slot`, further down
/// this file) with an owned `LambdaTerm`, so narrowing the signature would force an edit to that test
/// call site for a lint's sake alone — not something worth doing here.
/// Consuming `new` by move instead (e.g. `Option::take`) does not help: every escape needs an
/// infallible fallback, and `unwrap`/`expect` are denied in library code, so the only honest fallback
/// is one more clone — no smaller than the loop's own.
#[allow(clippy::needless_pass_by_value)]
fn update(store: &LambdaTerm, i: usize, new: LambdaTerm, selectors: &Selectors) -> LambdaTerm {
    let k = selectors.0.len();
    let mut slots: Vec<LambdaTerm> = Vec::with_capacity(k);
    for j in 0..k {
        if j == i {
            slots.push(new.clone());
        } else {
            slots.push(project(store.clone(), j, selectors));
        }
    }
    store_of(&slots)
}

/// `\v0 … \v(k-1). next (\sel. sel v0 … v(k-1))`: what a store is applied to where a region works it out
/// to its slots. `next` takes the store rebuilt from them, and is lowered under the `k` binders; without it
/// the rebuilt store is the result. `new` names a slot and the value to put there instead, lowered outside
/// the binders.
///
/// The slots are handed on as they stand. `update` projects them from the old store again, so a slot nothing
/// assigns would sit one projection deeper after every statement, and a loop would nest it past
/// `MAX_TERM_DEPTH`.
fn on_slots(new: Option<(usize, &LambdaTerm)>, next: Option<LambdaTerm>, k: usize) -> LambdaTerm {
    let store = rebuilt(new, k, 0);
    let body = match next {
        Some(next) => app(next, store),
        None => store,
    };
    under_slots(body, k)
}

/// `\v0 … \v(k-1). \next. next (\sel. sel v0 … v(k-1))`: `on_slots` with what follows as an argument of its
/// own, `store (hand_on new k) next`. `next` then stands outside the `k` binders, so the rest of a block nests
/// 2 levels down for a store that is worked out, as it does for one that is not, and not `k + 3`.
fn hand_on(new: Option<(usize, &LambdaTerm)>, k: usize) -> LambdaTerm {
    under_slots(abs("next", app(var(0), rebuilt(new, k, 1))), k)
}

/// The store of the `k` slots that `under_slots` binds, `inner` binders further in. `new` is `on_slots`'s.
fn rebuilt(new: Option<(usize, &LambdaTerm)>, k: usize, inner: u32) -> LambdaTerm {
    // `k` is bounded as `selector`'s is.
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
    let slots: Vec<LambdaTerm> = (0..k as u32)
        .map(|j| match new {
            Some((i, value)) if i == j as usize => shift(k as i64 + i64::from(inner), 0, value),
            _ => var(k as u32 - 1 - j + inner),
        })
        .collect();
    store_of(&slots)
}

/// `\v0 … \v(k-1). body`.
fn under_slots(body: LambdaTerm, k: usize) -> LambdaTerm {
    (0..k).fold(body, |body, _| abs(SLOT, body))
}

/// Refuses a value a store would have to `shift` through more levels than the reducer steps
/// (`MAX_TERM_DEPTH`). `shift` recurses once per level and lowering bounds only Core's nesting, not the
/// term's: in a region that may fault each statement nests the rest `k + 3` levels down. A closed value is
/// handed back unwalked, so it is left for the reducer to decline.
fn refuse_unshiftable(value: &LambdaTerm, node: NodeId) -> Result<(), LowerError> {
    if value.maxfree() == 0 || !depth_exceeds(value, MAX_TERM_DEPTH) {
        return Ok(());
    }
    Err(LowerError::DeepValue { node })
}

/// Directions from the root of a store built by `store_of`/`update` down to slot `i` of `k`. The
/// store is `\sel. sel s0 … s(k-1)`, so slot `i` is the argument of the application `k - 1 - i`
/// levels up the spine from the outermost one.
fn wrap_into_slot(origins: &mut Origins, from: usize, i: usize, k: usize) {
    origins.wrap(from, Dir::AppR);
    origins.wrap_n(from, Dir::AppL, k - 1 - i);
    origins.wrap(from, Dir::AbsBody);
}

/// The ordered mutable variables live in a store-passing region. The store binder itself is found
/// by name (`STORE`) via `resolve`, so its de Bruijn index tracks the current binder depth for free.
struct StoreCtx {
    vars: Vec<String>,
    selectors: Selectors,
    /// Set while the rest of a region after a `fn` statement lowers as a plain expression.
    /// `loses_the_store` has judged that whole continuation, its blocks included, and let it
    /// through only where no read sees a stale slot, so `refuse_outer_mutables_in_a_nested_region`
    /// stays out of it: there it could only refuse an assignment nothing reads later.
    in_fn_continuation: bool,
    /// Whether running the region may fault: it holds a `Demand` or a `Fail`. Every store in it is then
    /// worked out to its slots (`on_slots`) before what follows gets it. That runs the statement that built
    /// the store though nothing after it reads a slot, and runs it once: handed on as it is, each read
    /// would run it again, and in a loop each turn's reads would run every turn before it. In a region with
    /// neither, `worked` says which stores are. An `if` statement that cannot leave its block is a `Demand`
    /// whether or not it can fault, so a region holding one counts as one that may.
    may_fault: bool,
    /// In a region that cannot fault, the statements that work a store out all the same (`stores.rs`): a loop
    /// the one each turn leaves, a `Seq` the one its first statement leaves, and a `let mut` or an assignment
    /// the one it changes, whose other slots it then hands on as they stand. Each such store is certain to be
    /// read. Every other store here is left to its reads, since one that nothing reads must not run, and so
    /// is the value a `let mut` or an assignment puts in its slot.
    worked: HashSet<NodeId>,
}

impl StoreCtx {
    fn index_of(&self, name: &str) -> Option<usize> {
        self.vars.iter().position(|n| n == name)
    }
    fn k(&self) -> usize {
        self.vars.len()
    }
    /// Whether the statement at `id` works a store out to its slots, as `worked` says for each kind.
    fn works_out(&self, id: NodeId) -> bool {
        self.may_fault || self.worked.contains(&id)
    }
    /// The context a `fn` statement's continuation lowers under: the same slots, judged already.
    fn continuation(&self) -> StoreCtx {
        StoreCtx {
            vars: self.vars.clone(),
            selectors: Selectors(self.selectors.0.clone()),
            in_fn_continuation: true,
            may_fault: self.may_fault,
            worked: HashSet::new(),
        }
    }
}

/// Position of a node within a region: does it yield the region's value, or the threaded store?
#[derive(Clone, Copy)]
enum Pos {
    Value,
    Store,
}

/// Records `NodeId -> Path` while the term is built. Paths accumulate LEAF-TO-ROOT (`push`, never
/// `insert(0, ..)`) and are reversed once in `lower_mapped`; prefixing at every level would be
/// O(entries * depth) per level. `wrap` is called by each parent as it wraps its children.
///
/// `wrap` only ever extends a SUFFIX of `pairs`, so a parent must apply a child's complete chain of
/// directions before it lowers the next child — otherwise the later child's entries, which sit at
/// higher indices, would pick the earlier child's directions up too.
#[derive(Default)]
struct Origins {
    pairs: Vec<(NodeId, Path)>,
    /// The whole program's calls, carried to each region's `StoreCtx::worked`.
    calls: Calls,
}

impl Origins {
    /// Record that `id` produced the subterm currently at the accumulation root.
    fn at_root(&mut self, id: NodeId) {
        self.pairs.push((id, Vec::new()));
    }

    /// Every path recorded at or after `from` gains `d` — the parent just wrapped those subterms.
    fn wrap(&mut self, from: usize, d: Dir) {
        for (_, p) in &mut self.pairs[from..] {
            p.push(d);
        }
    }

    /// `wrap` with `d` repeated `n` times (all `n` copies land on the same subterms).
    fn wrap_n(&mut self, from: usize, d: Dir, n: usize) {
        for _ in 0..n {
            self.wrap(from, d);
        }
    }

    fn mark(&self) -> usize {
        self.pairs.len()
    }

    /// Drop everything recorded at or after `from`: the subterm those entries describe was discarded
    /// (a store that never escapes its region), so their paths would not resolve.
    fn forget(&mut self, from: usize) {
        self.pairs.truncate(from);
    }

    /// Drop the entry at `at`. Used where one Core node is recorded twice — `lower_expr` records a
    /// region carrier against the whole region term, then `lower_region_body` records it again
    /// against the store-lambda's body — so that every node keeps exactly one path.
    fn drop_at(&mut self, at: usize) {
        if at < self.pairs.len() {
            debug_assert!(
                at == 0 || self.pairs[at - 1].0 == self.pairs[at].0,
                "drop_at({at}): entry does not duplicate its predecessor's NodeId — a caller stopped calling at_root first"
            );
            self.pairs.remove(at);
        }
    }
}

/// Lower `core` to a de Bruijn `LambdaTerm`.
///
/// # Errors
///
/// See `lower_mapped`, which this wraps and discards the path map from: the same `TooDeep`,
/// `StatefulClosure` and `Unsupported` cases apply.
pub fn lower(core: &Core) -> Result<LambdaTerm, LowerError> {
    lower_mapped(core).map(|(t, _)| t)
}

/// `lower`, plus a `NodeId -> Path` map into the produced term. Paths are root-relative and
/// forward-ordered. Compilation is syntax-directed, so the map falls out of the traversal (§5.4).
///
/// # Errors
///
/// Returns `LowerError::TooDeep` if `core`'s nesting exceeds `MAX_LAMBDA_LOWER_DEPTH` (checked once,
/// before any recursive pass runs — see the guard's own doc), `LowerError::StatefulClosure` if a
/// closure assigns a variable captured from an outer scope (§5.3 — a v1 limitation), and
/// `LowerError::Unsupported` for a `Core` construct the lambda backend does not yet lower, a mutable
/// variable that a closure, nested block or local function would need its store for included (the
/// `what` field names which). `LowerError::DeepValue` is for a value a store cannot hold
/// (`refuse_unshiftable`). Lowering is total otherwise: every other `Core` within the depth bound
/// produces a term.
pub fn lower_mapped(core: &Core) -> Result<(LambdaTerm, Vec<(NodeId, Path)>), LowerError> {
    // The depth guard, before ANY recursive pass — including the renaming and the analyses, which run
    // ahead of the sub-tree they analyse. See `MAX_LAMBDA_LOWER_DEPTH`.
    if let Some(node) = too_deep_node(core) {
        return Err(LowerError::TooDeep { node });
    }
    let renamed = rename_shadowing_let_muts(core);
    let core = renamed.as_ref().unwrap_or(core);
    check_closures(core, &[])?;
    let mut scope: Vec<String> = Vec::new();
    let mut origins = Origins { calls: Calls::of(core), ..Origins::default() };
    let term = lower_expr(core, &mut scope, None, &mut origins)?;
    for (_, p) in &mut origins.pairs {
        p.reverse();
    }
    // No shared-subterm refusal runs here (see the note above `LowerError`): `too_deep_node` is the only
    // guard this function applies, and the passes above refuse only as its `# Errors` lists.
    Ok((term, origins.pairs))
}

/// The id of the first node found deeper than `MAX_LAMBDA_LOWER_DEPTH`, or `None` if `core`'s whole
/// nesting depth is within bound. Iterative (an explicit `(node, depth)` worklist, no native recursion,
/// via `Core::for_each_child`) so the guard's own scan is unconditionally total however deep `core` is —
/// a recursive measurement would abort on exactly the input the guard exists to refuse.
fn too_deep_node(core: &Core) -> Option<NodeId> {
    let mut stack: Vec<(&Core, u32)> = vec![(core, 1)];
    while let Some((n, d)) = stack.pop() {
        if d > MAX_LAMBDA_LOWER_DEPTH {
            return Some(n.id());
        }
        n.for_each_child(&mut |c| stack.push((c, d + 1)));
    }
    None
}

/// Resolve a name to a de Bruijn index (innermost binding), or fall back to a prelude encoder.
// The aliases keep arms of their own, apart from the names they alias, so the set of aliases reads as one list.
#[allow(clippy::match_same_arms)]
fn resolve(name: &str, scope: &[String]) -> Option<LambdaTerm> {
    if let Some(pos) = scope.iter().rposition(|n| n == name) {
        // `scope` grows by one entry per enclosing `Core::Lambda`/store binder, so its length is
        // bounded the same way `selector`'s `k` is: `too_deep_node` refuses any `core` nested past
        // `MAX_LAMBDA_LOWER_DEPTH` (700) before this function's caller, `lower_expr`, ever runs.
        #[allow(clippy::cast_possible_truncation)]
        return Some(var((scope.len() - 1 - pos) as u32));
    }
    match name {
        "nil" => Some(encode::nil()),
        "cons" => Some(encode::cons()),
        "head" => Some(encode::head()),
        "tail" => Some(encode::tail()),
        "is_empty" => Some(encode::is_empty()),
        "chars" | "string" | "code" | "char" => Some(encode::identity()),
        "int" => Some(encode::nat_to_int()),
        "nat" => Some(encode::int_to_nat()),
        // The uncapturable aliases desugar-minted code calls (`desugar.rs`'s module doc) reach the encoders
        // of the names they alias. Never in `scope`: `$` names no binding.
        "$cons" => Some(encode::cons()),
        "$head" => Some(encode::head()),
        "$tail" => Some(encode::tail()),
        "$nil" => Some(encode::nil()),
        "$is_empty" => Some(encode::is_empty()),
        "$chars" | "$string" | "$code" | "$char" => Some(encode::identity()),
        "$int" => Some(encode::nat_to_int()),
        "$nat" => Some(encode::int_to_nat()),
        _ => None,
    }
}

fn lower_expr(
    core: &Core,
    scope: &mut Vec<String>,
    ctx: Option<&StoreCtx>,
    origins: &mut Origins,
) -> Result<LambdaTerm, LowerError> {
    // The node owns whatever this call returns, so it sits at the accumulation root; its ancestors
    // add the directions that reach it. A region carrier records here and NOT in `lower_region_body`
    // (which `lower_region` re-enters on the same node), so each node keeps exactly one path.
    origins.at_root(core.id());
    match core {
        Core::Nat(id, n) if *n > MAX_LAMBDA_LITERAL => Err(LowerError::Unsupported {
            node: *id,
            // The literal stays as the source writes it, so the reader can find it there.
            what: format!("a literal above {} (this one is {n})", crate::grouped(MAX_LAMBDA_LITERAL)),
        }),
        Core::Nat(_, n) => Ok(encode::church(*n)),
        Core::Int(id, v) => lower_int(*id, *v),
        Core::Bool(_, b) => Ok(if *b { encode::tru() } else { encode::fls() }),
        // A mutable variable in a region reads by projecting from the current store; everything else
        // resolves to a de Bruijn index (or a prelude encoder).
        Core::Var(id, name) => {
            if let Some(ctx) = ctx
                && let Some(i) = ctx.index_of(name)
            {
                return Ok(project(cur_store(scope)?, i, &ctx.selectors));
            }
            let what = format!("unbound `{}`", source_name(name));
            resolve(name, scope).ok_or(LowerError::Unsupported { node: *id, what })
        }
        Core::BinOp(_, op, a, b) => {
            // `(binop la) lb`: `la` reaches its final place before `lb` is lowered, so `lb`'s entries
            // (which come later in `pairs`) never pick up `la`'s directions.
            let ma = origins.mark();
            let la = lower_expr(a, scope, ctx, origins)?;
            origins.wrap(ma, Dir::AppR); // argument of `binop la`
            origins.wrap(ma, Dir::AppL); // `binop la` is the function of the outer application
            let mb = origins.mark();
            let lb = lower_expr(b, scope, ctx, origins)?;
            origins.wrap(mb, Dir::AppR);
            Ok(app_owned(app(encode::binop(*op), la), lb, core.id()))
        }
        Core::If(_, c, t, e) => {
            let mc = origins.mark();
            let lc = lower_expr(c, scope, ctx, origins)?;
            origins.wrap_n(mc, Dir::AppL, 2); // the Scott bool is the head of both applications
            let mt = origins.mark();
            let lt = lower_expr(t, scope, ctx, origins)?;
            origins.wrap(mt, Dir::AppR);
            origins.wrap(mt, Dir::AppL);
            let me = origins.mark();
            let le = lower_expr(e, scope, ctx, origins)?;
            origins.wrap(me, Dir::AppR);
            Ok(app_owned(app(lc, lt), le, core.id())) // Scott bool selects the branch
        }
        // Closures always take the functional path: `check_closures` has refused every closure that
        // assigns, or reads a mutable variable of, its body, so no store context crosses the boundary.
        Core::Lambda(_, params, body) => lower_lambda(params, body, scope, origins),
        Core::Apply(_, f, args) => {
            let mf = origins.mark();
            let mut term = lower_expr(f, scope, ctx, origins)?;
            // Only the LAST application built here is this node's own root — the one `Ok(term)`
            // returns. Earlier ones are the (curried) spine leading up to it, not the construct
            // itself, so they stay untagged. A zero-arg call (`f()`) never enters the loop, so
            // `term` is just whatever `f` lowered to and nothing here is tagged: there is no App
            // that is this node's root to tag.
            let last = args.len().saturating_sub(1);
            for (i, a) in args.iter().enumerate() {
                // Everything lowered so far becomes the function side of one more application.
                origins.wrap(mf, Dir::AppL);
                let ma = origins.mark();
                let la = lower_expr(a, scope, ctx, origins)?;
                origins.wrap(ma, Dir::AppR);
                term = if i == last { app_owned(term, la, core.id()) } else { app(term, la) };
            }
            Ok(term)
        }
        Core::Let { id, name, mutable: false, value, body } => {
            refuse_shadowing(*id, name, ctx)?;
            let mv = origins.mark();
            let (lv, forced) = lower_value(value, scope, ctx, origins)?;
            origins.wrap(mv, if forced { Dir::AppL } else { Dir::AppR });
            scope.push(name.clone());
            let mb = origins.mark();
            let lb = lower_expr(body, scope, ctx, origins);
            scope.pop();
            let lb = lb?;
            origins.wrap(mb, Dir::AbsBody);
            Ok(bind(lv, forced, name, lb, core.id(), mb, origins))
        }
        Core::LetRec { id, name, value, body } => {
            refuse_shadowing(*id, name, ctx)?;
            // (\name. body) (fix (\name. value))
            scope.push(name.clone());
            let mv = origins.mark();
            let lvalue = lower_expr(value, scope, ctx, origins);
            origins.wrap(mv, Dir::AbsBody); // under `\name.`
            origins.wrap_n(mv, Dir::AppR, 2); // `fix (\name. value)`, itself the outer argument
            let mb = origins.mark();
            let lbody = lower_expr(body, scope, ctx, origins);
            scope.pop();
            let recval = app(fix(), abs(name.clone(), lvalue?));
            let lbody = lbody?;
            origins.wrap(mb, Dir::AbsBody);
            origins.wrap(mb, Dir::AppL);
            Ok(app_owned(abs(name.clone(), lbody), recval, core.id()))
        }
        // A tail-less block's discarded carrier: any closed value (never observed by the oracle).
        Core::Unit(_) => Ok(encode::church(0)),
        // Mutation / statement carriers open (or continue) a store-passing region.
        Core::Let { mutable: true, .. } | Core::Assign(..) | Core::While(..) | Core::Seq(..) => {
            if let Some(ctx) = ctx
                && !ctx.in_fn_continuation
            {
                refuse_outer_mutables_in_a_nested_region(core, ctx)?;
            }
            lower_region(core, scope, origins)
        }
        Core::LetRecGroup(id, bindings, body) => lower_group(*id, bindings, body, scope, ctx, origins),
        // λ has no fault: Ω, which has no normal form, so the leg hits its cap where the others fault.
        // Normal order reaches it only when something needs its value, as it reaches `head`'s nil
        // branch. A bound value or a statement that may fault is in a `Demand`, which a `let` and a
        // region's statements walk (`lower_value`), so its fault happens though nothing reads it.
        Core::Fail(..) => Ok(encode::diverge()),
        // Anywhere else its value is read as it is: nothing goes on without it.
        Core::Demand(_, _, inner) => lower_expr(inner, scope, ctx, origins),
    }
}

/// `value` lowered, and whether it is a `Demand`'s. Then the term is `F v`: the forcer for its shape
/// (`force.rs`) applied to the value, waiting for the continuation it hands the walked value to, so
/// that nothing after it runs until the whole value is worked out and any fault in it has happened. The
/// `Demand` is recorded at that term's root and the value under the forcer's argument; the caller wraps
/// both.
fn lower_value(
    value: &Core,
    scope: &mut Vec<String>,
    ctx: Option<&StoreCtx>,
    origins: &mut Origins,
) -> Result<(LambdaTerm, bool), LowerError> {
    if let Core::Demand(id, shape, inner) = value {
        origins.at_root(*id);
        let mi = origins.mark();
        let lv = lower_expr(inner, scope, ctx, origins)?;
        origins.wrap(mi, Dir::AppR);
        return Ok((app_owned(forcer(shape), lv, *id), true));
    }
    Ok((lower_expr(value, scope, ctx, origins)?, false))
}

/// A `let`'s term, owned by `id`, from `lower_value`'s `(lv, forced)` and the body `lb`, recorded from `mb`
/// and already wrapped in its binder: `(\name. lb) lv`, or `lv (\name. lb)` when `lv` is a forcer waiting
/// for its continuation.
fn bind(
    lv: LambdaTerm,
    forced: bool,
    name: &str,
    lb: LambdaTerm,
    id: NodeId,
    mb: usize,
    origins: &mut Origins,
) -> LambdaTerm {
    if forced {
        origins.wrap(mb, Dir::AppR);
        app_owned(lv, abs(name, lb), id)
    } else {
        origins.wrap(mb, Dir::AppL);
        app_owned(abs(name, lb), lv, id)
    }
}

/// Whether running `node` may fault: it holds a `Demand` or a `Fail` outside any closure.
fn may_fault(node: &Core) -> bool {
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        match n {
            Core::Demand(..) | Core::Fail(..) => return true,
            // A closure's body runs only when it is called.
            Core::Lambda(..) => {}
            _ => n.for_each_child(&mut |c| stack.push(c)),
        }
    }
    false
}

fn lower_int(id: NodeId, v: i64) -> Result<LambdaTerm, LowerError> {
    if v.unsigned_abs() > MAX_LAMBDA_INT_LITERAL {
        return Err(LowerError::Unsupported {
            node: id,
            what: format!(
                "a signed integer literal with magnitude above {} (this one is {v})",
                crate::grouped(MAX_LAMBDA_INT_LITERAL)
            ),
        });
    }
    Ok(encode::signed_int(v))
}

/// Lower a mutually recursive binding group as ONE fixpoint over an n-tuple, then project each
/// member out of it:
///
/// ```text
/// G   = fix (\g. (\f1 … fn. TUPLE(v1, …, vn)) (proj_1 g) … (proj_n g))
/// out = (\f1 … fn. body) (proj_1 G) … (proj_n G)
/// ```
///
/// The tuple is the existing Scott list encoding (`cons`/`nil`), so `proj_j` is `head` after `j`
/// `tail`s — no new combinator and no new encoding primitive. Applying `\f1 … fn. …` to the
/// projections is exactly "replace every `fj` inside a value by `proj_j g`", done with binders
/// instead of a substitution walk, so it reuses ordinary scope resolution.
///
/// Scope: all n names are pushed before ANY value (or the body) is lowered — the n-ary analogue of
/// `LetRec`'s single `scope.push(name)` — so every member sees every other member and itself. The
/// `GROUP` sentinel is pushed first because the `\g` binder sits outside all n name binders: it
/// keeps the de Bruijn index of every enclosing-scope reference inside a value counting it.
///
/// Cost note: call-by-name `fix` re-expands the whole tuple at EVERY projection rather than sharing
/// it, so a group costs meaningfully more reduction steps than an equivalent self-recursive `fn`.
/// That is a step-cap limit, not a correctness one.
fn lower_group(
    id: NodeId,
    bindings: &[(String, Core)],
    body: &Core,
    scope: &mut Vec<String>,
    ctx: Option<&StoreCtx>,
    origins: &mut Origins,
) -> Result<LambdaTerm, LowerError> {
    // A member name that also names one of the enclosing region's mutable variables would be read
    // back through the store, not through this group's binder: the `Var` arm checks `ctx` FIRST, so
    // every reference to the member — in a sibling's value or in the body — would silently project a
    // slot instead of resolving the function. Reject cleanly rather than miscompile, exactly as the
    // immutable-`let` arm of `lower_region_body` does for the same collision.
    if let Some(ctx) = ctx
        && let Some((name, _)) = bindings.iter().find(|(name, _)| ctx.index_of(name).is_some())
    {
        return Err(LowerError::Unsupported {
            node: id,
            what: format!("group member `{}` shadowing a mutable variable (v1 limitation)", source_name(name)),
        });
    }

    let n = bindings.len();
    let base = scope.len();

    // --- G = fix (\g. (\f1 … fn. TUPLE) (proj_1 g) … (proj_n g)) ---
    scope.push(GROUP.to_string());
    for (name, _) in bindings {
        scope.push(name.clone());
    }
    // `group` is cloned once per projection, so each value occurs `n` times in the result. The map
    // points at the copy inside `proj_0 G`; the whole chain from a value up to `out`'s root is known
    // from `n` and `j` alone, so it can be applied while that value is still the last thing recorded.
    let mut values: Vec<LambdaTerm> = Vec::with_capacity(n);
    let mut failed: Option<LowerError> = None;
    for (j, (_, value)) in bindings.iter().enumerate() {
        let mv = origins.mark();
        match lower_expr(value, scope, ctx, origins) {
            Ok(lv) => values.push(lv),
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
        origins.wrap(mv, Dir::AppR); // argument of `cons v_j`
        origins.wrap(mv, Dir::AppL); // `cons v_j` heads the j-th cons cell
        origins.wrap_n(mv, Dir::AppR, j); // the j-th cell is j tails down the tuple
        origins.wrap_n(mv, Dir::AbsBody, n); // under `\f1 … \fn.`
        origins.wrap_n(mv, Dir::AppL, n); // that abstraction heads the n projection applications
        origins.wrap(mv, Dir::AbsBody); // under `\g.`
        origins.wrap_n(mv, Dir::AppR, 3); // fix's argument, then `head`'s, then `proj_0 G`'s
        origins.wrap_n(mv, Dir::AppL, n - 1); // `proj_0 G` is the innermost of the n arguments
    }
    scope.truncate(base);
    if let Some(e) = failed {
        return Err(e);
    }

    // TUPLE(v1, …, vn) as a cons-list, then `\f1 … fn.` over it.
    let mut fix_body = encode::nil();
    for v in values.into_iter().rev() {
        fix_body = app(app(encode::cons(), v), fix_body);
    }
    for (name, _) in bindings.iter().rev() {
        fix_body = abs(name.clone(), fix_body);
    }
    // The arguments sit outside the n name binders but under `\g`, so `g` is `var(0)` here.
    for j in 0..n {
        fix_body = app(fix_body, projection(var(0), j));
    }
    let group = app(fix(), abs(GROUP, fix_body));

    // --- out = (\f1 … fn. body) (proj_1 G) … (proj_n G) ---
    for (name, _) in bindings {
        scope.push(name.clone());
    }
    let mb = origins.mark();
    let lbody = lower_expr(body, scope, ctx, origins);
    scope.truncate(base);
    let mut out = lbody?;
    origins.wrap_n(mb, Dir::AbsBody, n); // under `\f1 … \fn.`
    origins.wrap_n(mb, Dir::AppL, n); // that abstraction heads the n projection applications
    for (name, _) in bindings.iter().rev() {
        out = abs(name.clone(), out);
    }
    for j in 0..n {
        out = app(out, projection(group.clone(), j));
    }
    Ok(out)
}

/// `proj_j t` — the `j`-th (0-based) member of a cons-list tuple: `head (tail^j t)`. Iterative.
fn projection(tuple: LambdaTerm, j: usize) -> LambdaTerm {
    let mut t = tuple;
    for _ in 0..j {
        t = app(encode::tail(), t);
    }
    app(encode::head(), t)
}

fn lower_lambda(
    params: &[String],
    body: &Core,
    scope: &mut Vec<String>,
    origins: &mut Origins,
) -> Result<LambdaTerm, LowerError> {
    if let Some((node, name)) = param_assigned_off_spine(body) {
        let what = format!("the parameter `{}` assigned inside a nested block (v1 limitation)", source_name(name));
        return Err(LowerError::Unsupported { node, what });
    }
    for p in params {
        scope.push(p.clone());
    }
    // The body lowers functionally (no store context): a closure never threads its enclosing store.
    let mb = origins.mark();
    let lbody = lower_expr(body, scope, None, origins);
    for _ in params {
        scope.pop();
    }
    let mut term = lbody?;
    origins.wrap_n(mb, Dir::AbsBody, params.len());
    for p in params.iter().rev() {
        term = abs(p.clone(), term);
    }
    Ok(term)
}

/// The refusal for an immutable binding that shadows a region's mutable variable. It names the
/// binding, not a `let`: a `for` loop's variable reaches it through a `let` the user never wrote.
fn shadowing(name: &str) -> String {
    format!("an immutable binding of `{name}` that shadows a mutable variable (v1 limitation)")
}

/// Inside a region (`ctx`), every read of a region variable projects from the store, so a binding
/// of the same name would never be read: refuse it rather than miscompile.
fn refuse_shadowing(id: NodeId, name: &str, ctx: Option<&StoreCtx>) -> Result<(), LowerError> {
    match ctx {
        Some(ctx) if ctx.index_of(name).is_some() => Err(LowerError::Unsupported { node: id, what: shadowing(name) }),
        _ => Ok(()),
    }
}

/// The current store term (the innermost `$store` binder). This is an internal invariant — a region
/// always pushes `$store` before lowering its body — so the error is unreachable, but keeping it a
/// `Result` preserves totality (`lower` never panics).
fn cur_store(scope: &[String]) -> Result<LambdaTerm, LowerError> {
    resolve(STORE, scope).ok_or(LowerError::Unsupported { node: 0, what: "internal: store binder missing".to_string() })
}

/// Enter a store-passing region rooted at `node` (§5.2). Collects the ordered mutable variables `M`,
/// builds the initial store (`let mut` slots start as a placeholder they overwrite before any read;
/// externally-bound mutated names — e.g. a mutated parameter — start at their current value), binds
/// it, and threads it through the statement chain, collapsing to the region's value.
fn lower_region(node: &Core, scope: &mut Vec<String>, origins: &mut Origins) -> Result<LambdaTerm, LowerError> {
    let (vars, letmut) = collect_region_vars(node);
    let k = vars.len();

    // Initial store slot for each mutable variable.
    let mut slots: Vec<LambdaTerm> = Vec::with_capacity(k);
    for name in &vars {
        if letmut.contains(name) {
            slots.push(encode::church(0)); // overwritten by the `let mut` before it is read
        } else {
            // A mutated variable bound outside the region (e.g. a parameter): seed with its value.
            let v = resolve(name, scope).ok_or_else(|| LowerError::Unsupported {
                node: node.id(),
                what: format!("unbound mutable `{}`", source_name(name)),
            })?;
            slots.push(v);
        }
    }
    let initial_store = store_of(&slots);

    let may_fault = may_fault(node);
    let worked = if may_fault { HashSet::new() } else { worked_out(node, &origins.calls) };
    let ctx = StoreCtx { vars, selectors: Selectors::new(k), in_fn_continuation: false, may_fault, worked };
    scope.push(STORE.to_string());
    let mb = origins.mark();
    let body = lower_region_body(node, scope, &ctx, Pos::Value, origins);
    scope.pop();
    let body = body?;
    // `lower_expr` already recorded `node` against this whole term; `lower_region_body` recorded it
    // again, at `mb`, against the store-lambda's body. Keep the outer (larger) one only.
    origins.drop_at(mb);
    origins.wrap(mb, Dir::AbsBody);
    origins.wrap(mb, Dir::AppL);
    Ok(app(abs(STORE, body), initial_store))
}

/// Lower a node inside a region. In `Pos::Value` it yields the region's result value; in `Pos::Store`
/// it yields the store threaded past this node's effects. Reads of `M` variables project from the
/// current `$store`; assignments/`while` rebind it.
///
/// One `match` over every `Core` variant a region body can contain — a single syntax-directed state
/// machine, not several loosely related responsibilities. Splitting the arms into separate functions
/// would not shorten the function so much as scatter the `Origins` path-bookkeeping across call
/// boundaries: `wrap`/`mark`/`forget` calls must run in the exact order the surrounding arm issues
/// them (see `Origins`'s own doc — "a parent must apply a child's complete chain of directions before
/// it lowers the next child"), an invariant that is easy to preserve within one function body and
/// easy to break by moving half of it behind a new call.
#[allow(clippy::too_many_lines)]
fn lower_region_body(
    node: &Core,
    scope: &mut Vec<String>,
    ctx: &StoreCtx,
    pos: Pos,
    origins: &mut Origins,
) -> Result<LambdaTerm, LowerError> {
    // Recorded per arm rather than up front: the `_` arm hands `node` to `lower_expr`, which records
    // it there, and `lower_region`'s entry call re-enters a node `lower_expr` already recorded.
    match node {
        // `let mut m = v` seeds slot `m` (overwriting its placeholder), then continues under the
        // updated store.
        Core::Let { mutable: true, id, name, value, body, .. } => {
            origins.at_root(*id);
            let mv = origins.mark();
            let (lv, forced) = lower_value(value, scope, Some(ctx), origins)?;
            // `collect_region_vars` always records a region `let mut` name, so this is total.
            let i = ctx.index_of(name).ok_or_else(|| LowerError::Unsupported {
                node: *id,
                what: format!("`let mut {}` outside its region", source_name(name)),
            })?;
            if !forced {
                refuse_unshiftable(&lv, *id)?;
            }
            // `$store (\v0 … \v(k-1). (\$store. cont) (\sel. sel v0 … v … v(k-1)))`, `v` in slot `i`. A walked
            // value comes first, `F v (\x. …)`, and the slot takes `x`.
            if ctx.may_fault {
                let k = ctx.k();
                let base = scope.len();
                if forced {
                    origins.wrap(mv, Dir::AppL);
                    scope.push(DEMANDED.to_string());
                } else {
                    wrap_into_slot(origins, mv, i, k);
                    origins.wrap(mv, Dir::AppR);
                    origins.wrap_n(mv, Dir::AbsBody, k);
                    origins.wrap(mv, Dir::AppR);
                }
                let store = cur_store(scope);
                scope.extend(std::iter::repeat_n(SLOT.to_string(), k));
                scope.push(STORE.to_string());
                let mc = origins.mark();
                let cont = lower_region_body(body, scope, ctx, pos, origins);
                scope.truncate(base);
                let (store, cont) = (store?, abs(STORE, cont?));
                origins.wrap(mc, Dir::AbsBody);
                origins.wrap(mc, Dir::AppL);
                origins.wrap_n(mc, Dir::AbsBody, k);
                origins.wrap(mc, Dir::AppR);
                if !forced {
                    return Ok(app_owned(store, on_slots(Some((i, &lv)), Some(cont), k), *id));
                }
                origins.wrap(mc, Dir::AbsBody);
                origins.wrap(mc, Dir::AppR);
                let rest = app(store, on_slots(Some((i, &var(0))), Some(cont), k));
                return Ok(app_owned(lv, abs(DEMANDED, rest), *id));
            }
            // `$store (\v0 … \v(k-1). \next. next (\sel. sel v0 … v … v(k-1))) (\$store. cont)`.
            if ctx.works_out(*id) {
                let k = ctx.k();
                wrap_into_slot(origins, mv, i, k);
                origins.wrap(mv, Dir::AppR);
                origins.wrap_n(mv, Dir::AbsBody, k + 1);
                origins.wrap(mv, Dir::AppR);
                origins.wrap(mv, Dir::AppL);
                let handed_on = app(cur_store(scope)?, hand_on(Some((i, &lv)), k));
                scope.push(STORE.to_string());
                let mc = origins.mark();
                let cont = lower_region_body(body, scope, ctx, pos, origins);
                scope.pop();
                let cont = cont?;
                origins.wrap(mc, Dir::AbsBody);
                origins.wrap(mc, Dir::AppR);
                return Ok(app_owned(handed_on, abs(STORE, cont), *id));
            }
            let new_store = update(&cur_store(scope)?, i, lv, &ctx.selectors);
            wrap_into_slot(origins, mv, i, ctx.k());
            origins.wrap(mv, Dir::AppR); // the rebuilt store is the argument
            scope.push(STORE.to_string());
            let mc = origins.mark();
            let cont = lower_region_body(body, scope, ctx, pos, origins);
            scope.pop();
            let cont = cont?;
            origins.wrap(mc, Dir::AbsBody);
            origins.wrap(mc, Dir::AppL);
            Ok(app_owned(abs(STORE, cont), new_store, *id))
        }
        // A non-mutable `let` inside a region is a value binder over the continuation; the functional
        // path handles it with `ctx` threaded (so reads in its body still project). If `name` shadows
        // one of the region's mutable variables, that projection would be wrong: the `Var` arm above
        // checks `ctx` first, so reads inside this `let`'s body would silently keep projecting from
        // the store instead of resolving the (correct) immutable binding. Reject cleanly rather than
        // miscompile.
        Core::Let { mutable: false, id, name, value, body, .. } => {
            origins.at_root(*id);
            refuse_shadowing(*id, name, Some(ctx))?;
            let mv = origins.mark();
            let (lv, forced) = lower_value(value, scope, Some(ctx), origins)?;
            origins.wrap(mv, if forced { Dir::AppL } else { Dir::AppR });
            scope.push(name.clone());
            let mb = origins.mark();
            let lb = lower_region_body(body, scope, ctx, pos, origins);
            scope.pop();
            let lb = lb?;
            origins.wrap(mb, Dir::AbsBody);
            Ok(bind(lv, forced, name, lb, *id, mb, origins))
        }
        // `fail; rest` is Ω, not Ω passed as the store `rest` may never read: a fault that comes first
        // in a sequence ends the program, and normal order would otherwise reduce on to `rest`.
        Core::Seq(id, first, _) if matches!(first.as_ref(), Core::Fail(..)) => {
            origins.at_root(*id);
            origins.at_root(first.id());
            Ok(encode::diverge())
        }
        // Thread the store: run `first` for its effect on the store, then continue with `then`. Where the
        // store `first` leaves is worked out, `then` waits for it. In a region that may fault it does so under
        // the slots: `first_store (\v0 … \v(k-1). (\$store. cont) (\sel. sel v0 … v(k-1)))`.
        Core::Seq(id, first, then) if ctx.may_fault => {
            origins.at_root(*id);
            let mf = origins.mark();
            let first_store = lower_region_body(first, scope, ctx, Pos::Store, origins)?;
            origins.wrap(mf, Dir::AppL);
            let k = ctx.k();
            let base = scope.len();
            scope.extend(std::iter::repeat_n(SLOT.to_string(), k));
            scope.push(STORE.to_string());
            let mc = origins.mark();
            let cont = lower_region_body(then, scope, ctx, pos, origins);
            scope.truncate(base);
            let cont = cont?;
            origins.wrap(mc, Dir::AbsBody);
            origins.wrap(mc, Dir::AppL);
            origins.wrap_n(mc, Dir::AbsBody, k);
            origins.wrap(mc, Dir::AppR);
            Ok(app_owned(first_store, on_slots(None, Some(abs(STORE, cont)), k), *id))
        }
        // `first_store (\v0 … \v(k-1). \next. next (\sel. sel v0 … v(k-1))) (\$store. cont)`.
        Core::Seq(id, first, then) if ctx.works_out(*id) => {
            origins.at_root(*id);
            let mf = origins.mark();
            let first_store = lower_region_body(first, scope, ctx, Pos::Store, origins)?;
            origins.wrap_n(mf, Dir::AppL, 2);
            scope.push(STORE.to_string());
            let mc = origins.mark();
            let cont = lower_region_body(then, scope, ctx, pos, origins);
            scope.pop();
            let cont = cont?;
            origins.wrap(mc, Dir::AbsBody);
            origins.wrap(mc, Dir::AppR);
            Ok(app_owned(app(first_store, hand_on(None, ctx.k())), abs(STORE, cont), *id))
        }
        Core::Seq(id, first, then) => {
            origins.at_root(*id);
            let mf = origins.mark();
            let first_store = lower_region_body(first, scope, ctx, Pos::Store, origins)?;
            origins.wrap(mf, Dir::AppR);
            scope.push(STORE.to_string());
            let mc = origins.mark();
            let cont = lower_region_body(then, scope, ctx, pos, origins);
            scope.pop();
            let cont = cont?;
            origins.wrap(mc, Dir::AbsBody);
            origins.wrap(mc, Dir::AppL);
            Ok(app_owned(abs(STORE, cont), first_store, *id))
        }
        // `m = e` produces a new store with slot `m` replaced.
        Core::Assign(id, name, value) => {
            origins.at_root(*id);
            let i = ctx.index_of(name).ok_or_else(|| LowerError::Unsupported {
                node: *id,
                what: format!("assign to non-region `{}`", source_name(name)),
            })?;
            let mv = origins.mark();
            let (lv, forced) = lower_value(value, scope, Some(ctx), origins)?;
            // `F v (\x. store with x in slot i)`, or `F v (\x. unit)` where the store is discarded.
            let k = ctx.k();
            if forced {
                origins.wrap(mv, Dir::AppL);
                scope.push(DEMANDED.to_string());
                let after = match pos {
                    Pos::Store => cur_store(scope).map(|s| app(s, on_slots(Some((i, &var(0))), None, k))),
                    Pos::Value => Ok(encode::church(0)),
                };
                scope.pop();
                return Ok(app(lv, abs(DEMANDED, after?)));
            }
            if matches!(pos, Pos::Value) {
                // The store is discarded unbuilt, and with it everything lowered for `value`.
                origins.forget(mv);
                return Ok(encode::church(0));
            }
            refuse_unshiftable(&lv, *id)?;
            if ctx.works_out(*id) {
                wrap_into_slot(origins, mv, i, k);
                origins.wrap_n(mv, Dir::AbsBody, k);
                origins.wrap(mv, Dir::AppR);
                return Ok(app_owned(cur_store(scope)?, on_slots(Some((i, &lv)), None, k), *id));
            }
            let new_store = update(&cur_store(scope)?, i, lv, &ctx.selectors);
            wrap_into_slot(origins, mv, i, ctx.k());
            Ok(new_store)
        }
        // `while cond { body }` loops until `cond` is false, threading the store via `fix`.
        Core::While(id, cond, body) => {
            origins.at_root(*id);
            let ml = origins.mark();
            let loop_term = build_while(*id, cond, body, scope, ctx, origins)?;
            if matches!(pos, Pos::Value) {
                origins.forget(ml); // `in_position` discards the loop, and with it its subterms
            }
            Ok(in_position(loop_term, pos))
        }
        // `if` splits the store/value across branches; the Scott bool selects one.
        Core::If(id, c, t, e) => {
            origins.at_root(*id);
            let mc = origins.mark();
            let lc = lower_expr(c, scope, Some(ctx), origins)?;
            origins.wrap_n(mc, Dir::AppL, 2);
            let mt = origins.mark();
            let lt = lower_region_body(t, scope, ctx, pos, origins)?;
            origins.wrap(mt, Dir::AppR);
            origins.wrap(mt, Dir::AppL);
            let me = origins.mark();
            let le = lower_region_body(e, scope, ctx, pos, origins)?;
            origins.wrap(me, Dir::AppR);
            Ok(app_owned(app(lc, lt), le, *id))
        }
        // A tail-less carrier: yield the current store (in store position) or a closed value.
        Core::Unit(id) => {
            origins.at_root(*id);
            match pos {
                Pos::Store => cur_store(scope),
                Pos::Value => Ok(encode::church(0)),
            }
        }
        // A `fn` statement's continuation lowers as a plain expression, outside this region's store
        // threading; `loses_the_store` says when that answers a wrong value. The refusal stands at
        // the `fn` statement with the continuation unlowered: a closure in it that reads the mutable
        // was refused already, by `check_closures`, and anything else a continuation lowered outside
        // its region fails on is a slot it lost ("unbound mutable"), not what the program does.
        Core::LetRec { id, body, .. } | Core::LetRecGroup(id, _, body) if loses_the_store(body, ctx, pos) => {
            Err(LowerError::Unsupported {
                node: *id,
                what: "a `fn` statement followed by a use of a mutable variable from before it (v1 limitation)"
                    .to_string(),
            })
        }
        Core::LetRec { .. } | Core::LetRecGroup(..) if matches!(pos, Pos::Value) => {
            lower_expr(node, scope, Some(&ctx.continuation()), origins) // records `node` itself
        }
        // A statement's value that may fault: `F v (\x. store)`, the store unchanged once the value is
        // walked. Its own assignments, if it has any, keep its own arm. So does a value λ cannot lower on its
        // own, a block with a mutable of its own that reads one of this region's: its statements run in
        // this region's store, and only the value it ends with goes unwalked.
        Core::Demand(..) if matches!(pos, Pos::Store) && !assigns_captured(node, &[]) => {
            let mv = origins.mark();
            let lv = match lower_value(node, scope, Some(ctx), origins) {
                Ok((lv, _)) => lv,
                // These refuse the program, not this way of lowering the statement. Lowered without its `Demand`, a
                // call statement is dropped, and the fault it may end in with it.
                Err(e @ (LowerError::TooDeep { .. } | LowerError::DeepValue { .. })) => return Err(e),
                Err(_) => {
                    origins.forget(mv);
                    origins.at_root(node.id());
                    return lower_region_body(node.without_demand(), scope, ctx, pos, origins);
                }
            };
            origins.wrap(mv, Dir::AppL);
            scope.push(DEMANDED.to_string());
            let store = cur_store(scope);
            scope.pop();
            Ok(app(lv, abs(DEMANDED, store?)))
        }
        Core::Demand(id, _, inner) => {
            origins.at_root(*id);
            lower_region_body(inner, scope, ctx, pos, origins)
        }
        // Ω in both positions. The `_` arm below would answer the unchanged store in `Pos::Store`, and
        // drop the fault: `while n > 0 { n = n - 1; assert(n != 1); }` would run on to `n == 0`.
        Core::Fail(id, _) => {
            origins.at_root(*id);
            Ok(encode::diverge())
        }
        // Any other node is a value expression (the region's tail, or a discarded effect-free
        // statement): lower it against the current store's projections.
        _ => match pos {
            Pos::Value => lower_expr(node, scope, Some(ctx), origins), // records `node` itself
            // Effect-free statement: the store is unchanged and the node contributes no subterm, so
            // there is nothing to record for it.
            Pos::Store if !assigns_captured(node, &[]) => cur_store(scope),
            // Dropping it would lose its assignment; lowered as a value, the nested-region check refuses it.
            Pos::Store => {
                lower_expr(node, scope, Some(ctx), origins)?;
                let what = "internal: a discarded statement that assigns lowered".to_string();
                Err(LowerError::Unsupported { node: node.id(), what })
            }
        },
    }
}

/// Would `body`, a `fn` statement's continuation, answer a wrong value if lowered as a plain
/// expression instead of threaded through the region at `pos`? Only a region variable whose name
/// no binding inside `body` reuses counts. In store position `body` is skipped: wrong when it
/// assigns one, in a closure's body too. In value position a `body` that opens no block outside its
/// closures lowers as the region would; one that does is wrong when a read sees the name's binding
/// (a parameter's value on entry) instead of this store, as a read in such a block or a closure
/// does, or when a read outside them follows a block's assignment, which ends with the block.
fn loses_the_store(body: &Core, ctx: &StoreCtx, pos: Pos) -> bool {
    fn opens_a_region(node: &Core) -> bool {
        let mut stack = vec![node];
        while let Some(n) = stack.pop() {
            match n {
                Core::Let { mutable: true, .. } | Core::Assign(..) | Core::While(..) | Core::Seq(..) => return true,
                // A closure's body lowers apart from any region, so what it holds opens none here.
                Core::Lambda(..) => {}
                _ => n.for_each_child(&mut |c| stack.push(c)),
            }
        }
        false
    }
    /// `stale`: a read here sees the binding, not the store; `hidden`: names a binding inside
    /// `body` reuses; `assigned`: region variables a block has assigned so far, in evaluation order.
    fn uses(
        c: &Core,
        ctx: &StoreCtx,
        pos: Pos,
        stale: bool,
        hidden: &mut Vec<String>,
        assigned: &mut Vec<String>,
    ) -> bool {
        let outer = |name: &String, hidden: &[String]| ctx.index_of(name).is_some() && !hidden.contains(name);
        let stale = stale
            || matches!(
                c,
                Core::Let { mutable: true, .. } | Core::Assign(..) | Core::While(..) | Core::Seq(..) | Core::Lambda(..)
            );
        let base = hidden.len();
        let hit = match c {
            // A read in a block counts even after the block assigned the name itself, or before the
            // region ever did: telling those apart needs what the region ran before the `fn`.
            Core::Var(_, name) => {
                outer(name, hidden)
                    && match pos {
                        // A skipped continuation's reads change nothing.
                        Pos::Store => false,
                        Pos::Value => stale || assigned.contains(name),
                    }
            }
            Core::Assign(_, name, value) => {
                let hit = uses(value, ctx, pos, stale, hidden, assigned);
                let region_var = outer(name, hidden);
                if region_var {
                    assigned.push(name.clone());
                }
                hit || (region_var && matches!(pos, Pos::Store))
            }
            Core::Lambda(_, params, lambda_body) => {
                hidden.extend(params.iter().cloned());
                uses(lambda_body, ctx, pos, stale, hidden, assigned)
            }
            Core::Let { name, value, body, .. } => {
                uses(value, ctx, pos, stale, hidden, assigned) || {
                    hidden.push(name.clone()); // a `let`'s own name is not in scope in its value
                    uses(body, ctx, pos, stale, hidden, assigned)
                }
            }
            Core::LetRec { name, value, body, .. } => {
                hidden.push(name.clone());
                uses(value, ctx, pos, stale, hidden, assigned) || uses(body, ctx, pos, stale, hidden, assigned)
            }
            Core::LetRecGroup(_, bindings, body) => {
                hidden.extend(bindings.iter().map(|(name, _)| name.clone()));
                bindings.iter().any(|(_, value)| uses(value, ctx, pos, stale, hidden, assigned))
                    || uses(body, ctx, pos, stale, hidden, assigned)
            }
            _ => {
                let mut hit = false;
                c.for_each_child(&mut |k| hit = hit || uses(k, ctx, pos, stale, hidden, assigned));
                hit
            }
        };
        hidden.truncate(base);
        hit
    }
    let (mut hidden, mut assigned) = (Vec::new(), Vec::new());
    match pos {
        Pos::Store => uses(body, ctx, pos, false, &mut hidden, &mut assigned),
        Pos::Value => opens_a_region(body) && uses(body, ctx, pos, false, &mut hidden, &mut assigned),
    }
}

/// Adapt a computed store term to the requested position: in `Pos::Store` it is the result; in
/// `Pos::Value` the store never escapes, so the region's observable value is a closed carrier. (A
/// bare statement in value position occurs only for a discarded effect; the demo suite never relies
/// on such a value.)
fn in_position(store: LambdaTerm, pos: Pos) -> LambdaTerm {
    match pos {
        Pos::Store => store,
        Pos::Value => encode::church(0),
    }
}

/// `fix (\loop. \s. (cond@s) (loop (body@s)) s) store` — the Scott bool `cond@s` selects
/// `loop (body@s)` (continue with the updated store) when true, else `s` (the final store). Where a turn's
/// store is worked out (`StoreCtx::works_out`), the next turn waits for the store the body leaves:
/// `(body@s) (\v0 … \v(k-1). loop (\sel. sel v0 … v(k-1)))` in place of `loop (body@s)`. `loop` is one
/// variable, which nests nothing under the slots, so `hand_on` would only add a step to each turn.
fn build_while(
    id: NodeId,
    cond: &Core,
    body: &Core,
    scope: &mut Vec<String>,
    ctx: &StoreCtx,
    origins: &mut Origins,
) -> Result<LambdaTerm, LowerError> {
    let s_init = cur_store(scope)?;
    let worked = ctx.works_out(id);
    scope.push(LOOP.to_string());
    scope.push(STORE.to_string());
    // `\loop. \s.` sits at `AppL, AppR` of `(fix g) s_init`; inside its body `iter`, the condition is
    // at `AppL, AppL` and the body's store at `AppL, AppR, AppR`, or `AppL, AppR, AppL` where the next
    // turn waits for it. The chains are known up front, so each is applied in full before the next child
    // is lowered.
    let mcond = origins.mark();
    let cond_term = lower_expr(cond, scope, Some(ctx), origins);
    origins.wrap_n(mcond, Dir::AppL, 2);
    origins.wrap_n(mcond, Dir::AbsBody, 2);
    origins.wrap(mcond, Dir::AppR);
    origins.wrap(mcond, Dir::AppL);
    let mbody = origins.mark();
    let body_store = lower_region_body(body, scope, ctx, Pos::Store, origins);
    origins.wrap(mbody, if worked { Dir::AppL } else { Dir::AppR });
    origins.wrap(mbody, Dir::AppR);
    origins.wrap(mbody, Dir::AppL);
    origins.wrap_n(mbody, Dir::AbsBody, 2);
    origins.wrap(mbody, Dir::AppR);
    origins.wrap(mbody, Dir::AppL);
    let loop_var = resolve(LOOP, scope)
        .ok_or(LowerError::Unsupported { node: 0, what: "internal: loop binder missing".to_string() });
    let store_var = cur_store(scope);
    scope.pop();
    scope.pop();
    let (loop_var, body_store) = (loop_var?, body_store?);
    let k = ctx.k();
    let next = if worked {
        // `loop` is used under the slot binders; `k` is bounded as `selector`'s is.
        #[allow(clippy::cast_possible_wrap)]
        let loop_var = shift(k as i64, 0, &loop_var);
        app(body_store, on_slots(None, Some(loop_var), k))
    } else {
        app(loop_var, body_store)
    };
    // (cond@s) next s
    let iter = app(app(cond_term?, next), store_var?);
    let g = abs(LOOP, abs(STORE, iter));
    // THE LOOP'S OWN ROOT. `(fix g)` is the inner application and belongs to no source construct;
    // applying it to the initial store is the node the `while` IS. Tagged here rather than at the
    // `Core::While` arm because the arm never sees this App — `in_position` either passes it through
    // or discards it wholesale.
    Ok(app_owned(app(fix(), g), s_init, id))
}

/// The ordered mutable variables of a region (first-assignment / first-`let mut` order) and the set
/// of names introduced by `let mut` inside it. Nested closures are skipped: their assignments belong
/// to their own region (and captured mutations are rejected up front).
fn collect_region_vars(node: &Core) -> (Vec<String>, Vec<String>) {
    fn push_unique(v: &mut Vec<String>, name: &str) {
        if !v.iter().any(|n| n == name) {
            v.push(name.to_string());
        }
    }
    fn walk(c: &Core, vars: &mut Vec<String>, letmut: &mut Vec<String>) {
        match c {
            Core::Assign(_, name, value) => {
                push_unique(vars, name);
                walk(value, vars, letmut);
            }
            Core::Demand(_, _, inner) => walk(inner, vars, letmut),
            Core::Let { mutable, name, value, body, .. } => {
                if *mutable {
                    push_unique(vars, name);
                    push_unique(letmut, name);
                }
                walk(value, vars, letmut);
                walk(body, vars, letmut);
            }
            Core::LetRec { value, body, .. } => {
                walk(value, vars, letmut);
                walk(body, vars, letmut);
            }
            Core::LetRecGroup(_, bindings, body) => {
                for (_, value) in bindings {
                    walk(value, vars, letmut);
                }
                walk(body, vars, letmut);
            }
            Core::Seq(_, a, b) | Core::While(_, a, b) | Core::BinOp(_, _, a, b) => {
                walk(a, vars, letmut);
                walk(b, vars, letmut);
            }
            Core::If(_, a, b, c) => {
                walk(a, vars, letmut);
                walk(b, vars, letmut);
                walk(c, vars, letmut);
            }
            Core::Apply(_, f, args) => {
                walk(f, vars, letmut);
                for a in args {
                    walk(a, vars, letmut);
                }
            }
            // A nested closure's assignments are not part of this region's store.
            Core::Lambda(..)
            | Core::Nat(..)
            | Core::Int(..)
            | Core::Bool(..)
            | Core::Var(..)
            | Core::Unit(..)
            | Core::Fail(..) => {}
        }
    }
    let mut vars = Vec::new();
    let mut letmut = Vec::new();
    walk(node, &mut vars, &mut letmut);
    (vars, letmut)
}

/// True if `body` assigns a variable not bound within it (captured from an outer scope). A
/// conservative walk: track names bound *inside* `body`; any `Assign` to a name not locally bound
/// (and not a `params` name) is a captured mutation.
fn assigns_captured(body: &Core, params: &[String]) -> bool {
    fn walk(c: &Core, local: &mut Vec<String>, params: &[String]) -> bool {
        match c {
            Core::Assign(_, name, v) => {
                let bound = params.contains(name) || local.contains(name);
                (!bound) || walk(v, local, params)
            }
            Core::Demand(_, _, inner) => walk(inner, local, params),
            Core::Let { name, value, body, .. } => {
                if walk(value, local, params) {
                    return true;
                }
                local.push(name.clone());
                let r = walk(body, local, params);
                local.pop();
                r
            }
            Core::LetRec { name, value, body, .. } => {
                local.push(name.clone());
                let r = walk(value, local, params) || walk(body, local, params);
                local.pop();
                r
            }
            Core::LetRecGroup(_, bindings, body) => {
                let n = local.len();
                for (name, _) in bindings {
                    local.push(name.clone());
                }
                let r = bindings.iter().any(|(_, v)| walk(v, local, params)) || walk(body, local, params);
                local.truncate(n);
                r
            }
            Core::Lambda(_, ps, b) => {
                let n = local.len();
                for p in ps.iter() {
                    local.push(p.clone());
                }
                let r = walk(b, local, params);
                local.truncate(n);
                r
            }
            Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
                walk(a, local, params) || walk(b, local, params)
            }
            Core::If(_, a, b, c) => walk(a, local, params) || walk(b, local, params) || walk(c, local, params),
            Core::Apply(_, f, args) => walk(f, local, params) || args.iter().any(|a| walk(a, local, params)),
            Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Var(..) | Core::Unit(..) | Core::Fail(..) => false,
        }
    }
    let mut local = Vec::new();
    walk(body, &mut local, params)
}

/// Whether a `let mut` in `c` shadows a binding in `scope` or in `c`, or a prelude function, scoped
/// as `rename_shadowing_let_muts` scopes names: its rename rebuilds the whole tree, which a program
/// with nothing to rename then does not pay for.
fn a_let_mut_shadows<'a>(c: &'a Core, scope: &mut Vec<&'a str>) -> bool {
    match c {
        Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Var(..) | Core::Fail(..) => false,
        Core::Let { name, mutable, value, body, .. } => {
            if a_let_mut_shadows(value, scope) || (*mutable && (scope.contains(&name.as_str()) || a_prelude_name(name)))
            {
                return true;
            }
            scope.push(name);
            let r = a_let_mut_shadows(body, scope);
            scope.pop();
            r
        }
        Core::Lambda(_, params, body) => {
            let n = scope.len();
            scope.extend(params.iter().map(String::as_str));
            let r = a_let_mut_shadows(body, scope);
            scope.truncate(n);
            r
        }
        Core::LetRec { name, value, body, .. } => {
            scope.push(name);
            let r = a_let_mut_shadows(value, scope) || a_let_mut_shadows(body, scope);
            scope.pop();
            r
        }
        Core::LetRecGroup(_, bindings, body) => {
            let n = scope.len();
            scope.extend(bindings.iter().map(|(name, _)| name.as_str()));
            let r = bindings.iter().any(|(_, v)| a_let_mut_shadows(v, scope)) || a_let_mut_shadows(body, scope);
            scope.truncate(n);
            r
        }
        Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
            a_let_mut_shadows(a, scope) || a_let_mut_shadows(b, scope)
        }
        Core::If(_, a, b, c) => {
            a_let_mut_shadows(a, scope) || a_let_mut_shadows(b, scope) || a_let_mut_shadows(c, scope)
        }
        Core::Apply(_, f, args) => a_let_mut_shadows(f, scope) || args.iter().any(|a| a_let_mut_shadows(a, scope)),
        Core::Assign(_, _, v) | Core::Demand(_, _, v) => a_let_mut_shadows(v, scope),
    }
}

/// A `let mut x` that shadows any binding of `x` in scope, a prelude function's included, renamed
/// `x$<its id>` with every mention that resolves to it: store slots are keyed by name, so the two
/// would share one, and a region would read the shadowed binding from the slot. `None` when nothing
/// shadows, so every other program lowers from its own `Core`, unchanged.
fn rename_shadowing_let_muts(core: &Core) -> Option<Core> {
    fn lookup(scope: &[(&str, String)], name: &str) -> String {
        scope.iter().rev().find(|(src, _)| *src == name).map_or_else(|| name.to_string(), |(_, to)| to.clone())
    }
    fn walk<'a>(c: &'a Core, scope: &mut Vec<(&'a str, String)>) -> Core {
        match c {
            Core::Nat(id, n) => Core::Nat(*id, *n),
            Core::Int(id, n) => Core::Int(*id, *n),
            Core::Bool(id, b) => Core::Bool(*id, *b),
            Core::Unit(id) => Core::Unit(*id),
            Core::Var(id, name) => Core::Var(*id, lookup(scope, name)),
            Core::Fail(id, text) => Core::Fail(*id, text.clone()),
            Core::BinOp(id, op, a, b) => {
                let a = walk(a, scope);
                Core::BinOp(*id, *op, Box::new(a), Box::new(walk(b, scope)))
            }
            Core::If(id, c, t, e) => {
                let c = walk(c, scope);
                let t = walk(t, scope);
                Core::If(*id, Box::new(c), Box::new(t), Box::new(walk(e, scope)))
            }
            Core::Lambda(id, params, body) => {
                let n = scope.len();
                scope.extend(params.iter().map(|p| (p.as_str(), p.clone())));
                let body = walk(body, scope);
                scope.truncate(n);
                Core::Lambda(*id, params.clone(), Arc::new(body))
            }
            Core::Apply(id, f, args) => {
                let f = walk(f, scope);
                Core::Apply(*id, Box::new(f), args.iter().map(|a| walk(a, scope)).collect())
            }
            Core::Let { id, name, mutable, value, body } => {
                let value = walk(value, scope);
                let to = if *mutable && (scope.iter().any(|(src, _)| src == name) || a_prelude_name(name)) {
                    format!("{name}${id}")
                } else {
                    name.clone()
                };
                scope.push((name, to.clone()));
                let body = walk(body, scope);
                scope.pop();
                Core::Let { id: *id, name: to, mutable: *mutable, value: Box::new(value), body: Box::new(body) }
            }
            Core::LetRec { id, name, value, body } => {
                scope.push((name, name.clone()));
                let value = walk(value, scope);
                let body = walk(body, scope);
                scope.pop();
                Core::LetRec { id: *id, name: name.clone(), value: Box::new(value), body: Box::new(body) }
            }
            Core::LetRecGroup(id, bindings, body) => {
                let n = scope.len();
                scope.extend(bindings.iter().map(|(name, _)| (name.as_str(), name.clone())));
                let bindings = bindings.iter().map(|(name, v)| (name.clone(), walk(v, scope))).collect();
                let body = walk(body, scope);
                scope.truncate(n);
                Core::LetRecGroup(*id, bindings, Box::new(body))
            }
            Core::Seq(id, a, b) => {
                let a = walk(a, scope);
                Core::Seq(*id, Box::new(a), Box::new(walk(b, scope)))
            }
            Core::Assign(id, name, value) => Core::Assign(*id, lookup(scope, name), Box::new(walk(value, scope))),
            Core::Demand(id, shape, inner) => Core::Demand(*id, shape.clone(), Box::new(walk(inner, scope))),
            Core::While(id, cond, body) => {
                let cond = walk(cond, scope);
                Core::While(*id, Box::new(cond), Box::new(walk(body, scope)))
            }
        }
    }
    a_let_mut_shadows(core, &mut Vec::new()).then(|| walk(core, &mut Vec::new()))
}

/// A name `resolve` falls back to the prelude for: bound around every program, so a `let mut` of it
/// shadows a binding.
pub(super) fn a_prelude_name(name: &str) -> bool {
    resolve(name, &[]).is_some()
}

/// A region nested in an expression of another opens a store of its own, so the enclosing region's
/// slots are out of its reach. A `fn` statement's continuation is the exception
/// (`StoreCtx::in_fn_continuation`): `loses_the_store` judges it instead.
fn refuse_outer_mutables_in_a_nested_region(core: &Core, ctx: &StoreCtx) -> Result<(), LowerError> {
    let Some((node, name)) = first_free_mention(core, &mut Vec::new(), &|name| ctx.index_of(name).is_some()) else {
        return Ok(());
    };
    let name = source_name(name);
    let what = format!("the mutable variable `{name}` used inside a nested block (v1 limitation)");
    Err(LowerError::Unsupported { node, what })
}

/// What a closure's free name resolves to in the body around it: one of the body's parameters, or
/// the `let`, `fn` or group member (by its index) bound at a node.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Binder {
    Param(usize),
    At(NodeId, usize),
}

/// The bindings in scope at a point of a body, innermost last, each with whether it is a `let mut`.
type Scope<'a> = Vec<(&'a str, Binder, bool)>;

/// What a body's assignments resolve to: bindings in it or its parameters, and the names of those
/// that resolve to none.
#[derive(Default)]
struct Assigned<'a> {
    to: Vec<Binder>,
    free: Vec<&'a str>,
}

impl<'a> Assigned<'a> {
    /// A closure's own assignments are left out: one to a binding outside it is refused whole.
    fn collect(&mut self, c: &'a Core, scope: &mut Scope<'a>) {
        match c {
            Core::Assign(_, name, v) => {
                match scope.iter().rev().find(|(n, ..)| n == name) {
                    Some(&(_, b, _)) => self.to.push(b),
                    None => self.free.push(name),
                }
                self.collect(v, scope);
            }
            Core::Let { id, name, mutable, value, body } => {
                self.collect(value, scope);
                scope.push((name, Binder::At(*id, 0), *mutable));
                self.collect(body, scope);
                scope.pop();
            }
            Core::LetRec { id, name, value, body } => {
                scope.push((name, Binder::At(*id, 0), false));
                self.collect(value, scope);
                self.collect(body, scope);
                scope.pop();
            }
            Core::LetRecGroup(id, bindings, body) => {
                let n = scope.len();
                scope.extend(group_binders(*id, bindings));
                for (_, v) in bindings {
                    self.collect(v, scope);
                }
                self.collect(body, scope);
                scope.truncate(n);
            }
            Core::Lambda(..) => {}
            _ => c.for_each_child(&mut |k| self.collect(k, scope)),
        }
    }

    /// Whether a read of `name` where `scope` holds reads a mutable binding of the body.
    fn mutable(&self, scope: &Scope<'_>, name: &str) -> bool {
        match scope.iter().rev().find(|(n, ..)| *n == name) {
            Some(&(_, b, let_mut)) => let_mut || self.to.contains(&b),
            None => self.free.contains(&name),
        }
    }
}

/// A group's members as `Scope` entries, in the group's order.
fn group_binders(id: NodeId, bindings: &[(String, Core)]) -> impl Iterator<Item = (&str, Binder, bool)> {
    bindings.iter().enumerate().map(move |(i, (name, _))| (name.as_str(), Binder::At(id, i), false))
}

/// A closure or local function lowers with no store (the `Lambda` arm), so one that assigns a
/// variable declared outside it, or reads a mutable binding of the body it stands in, is refused
/// here, in every body and before any lowering: a discarded statement that assigns nothing is never
/// lowered, so a closure in one would otherwise go unseen. A read counts by the binding its name
/// resolves to where the closure stands, not by its name: a `let mut q` in an earlier block does not
/// make a later closure's read of an immutable `q` a read of it.
/// The same walk checks strictly evaluated rxC loop clauses, even when a store update is discarded.
fn check_closures(body: &Core, params: &[String]) -> Result<(), LowerError> {
    fn closure(
        id: NodeId,
        params: &[String],
        body: &Core,
        scope: &Scope<'_>,
        m: &Assigned<'_>,
    ) -> Result<(), LowerError> {
        if assigns_captured(body, params) {
            return Err(LowerError::StatefulClosure { node: id });
        }
        let mut bound: Vec<&str> = params.iter().map(String::as_str).collect();
        if let Some((node, name)) = first_free_mention(body, &mut bound, &|name| m.mutable(scope, name)) {
            let name = source_name(name);
            let what = format!("a closure or local function using the mutable variable `{name}` (v1 limitation)");
            return Err(LowerError::Unsupported { node, what });
        }
        check_closures(body, params)
    }
    fn walk<'a>(c: &'a Core, scope: &mut Scope<'a>, m: &Assigned<'_>) -> Result<(), LowerError> {
        match c {
            Core::Lambda(id, params, body) => closure(*id, params, body, scope, m),
            Core::Let { id, name, .. } if name == crate::desugar::STRICT_FOR_CLAUSE => Err(LowerError::Unsupported {
                node: *id,
                what: "an rxC `for` initializer or step that may fault or diverge".to_string(),
            }),
            Core::Let { id, name, mutable, value, body } => {
                walk(value, scope, m)?;
                scope.push((name, Binder::At(*id, 0), *mutable));
                let r = walk(body, scope, m);
                scope.pop();
                r
            }
            Core::LetRec { id, name, value, body } => {
                scope.push((name, Binder::At(*id, 0), false));
                let r = walk(value, scope, m).and_then(|()| walk(body, scope, m));
                scope.pop();
                r
            }
            Core::LetRecGroup(id, bindings, body) => {
                let n = scope.len();
                scope.extend(group_binders(*id, bindings));
                let r = bindings.iter().try_for_each(|(_, v)| walk(v, scope, m)).and_then(|()| walk(body, scope, m));
                scope.truncate(n);
                r
            }
            Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
                walk(a, scope, m)?;
                walk(b, scope, m)
            }
            Core::If(_, a, b, c) => {
                walk(a, scope, m)?;
                walk(b, scope, m)?;
                walk(c, scope, m)
            }
            Core::Apply(_, f, args) => {
                walk(f, scope, m)?;
                args.iter().try_for_each(|a| walk(a, scope, m))
            }
            Core::Assign(_, _, v) | Core::Demand(_, _, v) => walk(v, scope, m),
            Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Var(..) | Core::Unit(..) | Core::Fail(..) => Ok(()),
        }
    }
    let mut scope: Scope<'_> = params.iter().enumerate().map(|(i, p)| (p.as_str(), Binder::Param(i), false)).collect();
    let mut m = Assigned::default();
    m.collect(body, &mut scope);
    walk(body, &mut scope, &m)
}

/// The first mention in `c`, in source order, of a name `target` picks that neither `bound` nor a
/// binder inside `c` captures: a `Var`, or an `Assign` by its target.
pub(super) fn first_free_mention<'a>(
    c: &'a Core,
    bound: &mut Vec<&'a str>,
    target: &dyn Fn(&str) -> bool,
) -> Option<(NodeId, &'a str)> {
    fn free(name: &str, bound: &[&str], target: &dyn Fn(&str) -> bool) -> bool {
        !bound.contains(&name) && target(name)
    }
    match c {
        Core::Var(id, name) => free(name, bound, target).then_some((*id, name.as_str())),
        Core::Assign(id, name, v) => {
            if free(name, bound, target) {
                return Some((*id, name.as_str()));
            }
            first_free_mention(v, bound, target)
        }
        Core::Demand(_, _, inner) => first_free_mention(inner, bound, target),
        Core::Let { name, value, body, .. } => first_free_mention(value, bound, target).or_else(|| {
            bound.push(name);
            let r = first_free_mention(body, bound, target);
            bound.pop();
            r
        }),
        Core::LetRec { name, value, body, .. } => {
            bound.push(name);
            let r = first_free_mention(value, bound, target).or_else(|| first_free_mention(body, bound, target));
            bound.pop();
            r
        }
        Core::LetRecGroup(_, bindings, body) => {
            let n = bound.len();
            bound.extend(bindings.iter().map(|(name, _)| name.as_str()));
            let r = bindings
                .iter()
                .find_map(|(_, v)| first_free_mention(v, bound, target))
                .or_else(|| first_free_mention(body, bound, target));
            bound.truncate(n);
            r
        }
        Core::Lambda(_, params, body) => {
            let n = bound.len();
            bound.extend(params.iter().map(String::as_str));
            let r = first_free_mention(body, bound, target);
            bound.truncate(n);
            r
        }
        Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
            first_free_mention(a, bound, target).or_else(|| first_free_mention(b, bound, target))
        }
        Core::If(_, a, b, c) => first_free_mention(a, bound, target)
            .or_else(|| first_free_mention(b, bound, target))
            .or_else(|| first_free_mention(c, bound, target)),
        Core::Apply(_, f, args) => first_free_mention(f, bound, target)
            .or_else(|| args.iter().find_map(|a| first_free_mention(a, bound, target))),
        Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Fail(..) => None,
    }
}

/// A block in a value position off a function body's spine lowers as a region of its own, whose
/// store keeps a parameter's change from the rest of the body: the first assignment there to a name
/// no `let mut` in that block declares. The spine runs through tail positions and `if` branches and
/// stops where λ opens one of the body's own regions, which thread the parameter through their store.
fn param_assigned_off_spine(body: &Core) -> Option<(NodeId, &str)> {
    fn off<'a>(c: &'a Core, declared: &mut Vec<&'a str>) -> Option<(NodeId, &'a str)> {
        match c {
            Core::Assign(id, name, v) => {
                if declared.contains(&name.as_str()) {
                    off(v, declared)
                } else {
                    Some((*id, name.as_str()))
                }
            }
            Core::Demand(_, _, inner) => off(inner, declared),
            Core::Let { name, mutable, value, body, .. } => off(value, declared).or_else(|| {
                let n = declared.len();
                if *mutable {
                    declared.push(name);
                }
                let r = off(body, declared);
                declared.truncate(n);
                r
            }),
            Core::LetRec { value: a, body: b, .. }
            | Core::BinOp(_, _, a, b)
            | Core::Seq(_, a, b)
            | Core::While(_, a, b) => off(a, declared).or_else(|| off(b, declared)),
            Core::LetRecGroup(_, bindings, body) => {
                bindings.iter().find_map(|(_, v)| off(v, declared)).or_else(|| off(body, declared))
            }
            Core::If(_, a, b, c) => off(a, declared).or_else(|| off(b, declared)).or_else(|| off(c, declared)),
            Core::Apply(_, f, args) => off(f, declared).or_else(|| args.iter().find_map(|a| off(a, declared))),
            Core::Lambda(..)
            | Core::Nat(..)
            | Core::Int(..)
            | Core::Bool(..)
            | Core::Var(..)
            | Core::Unit(..)
            | Core::Fail(..) => None,
        }
    }
    fn spine(c: &Core) -> Option<(NodeId, &str)> {
        match c {
            Core::Let { mutable: false, value, body, .. } | Core::LetRec { value, body, .. } => {
                off(value, &mut Vec::new()).or_else(|| spine(body))
            }
            Core::LetRecGroup(_, bindings, body) => {
                bindings.iter().find_map(|(_, v)| off(v, &mut Vec::new())).or_else(|| spine(body))
            }
            Core::If(_, c, t, e) => off(c, &mut Vec::new()).or_else(|| spine(t)).or_else(|| spine(e)),
            Core::Demand(_, _, inner) => spine(inner),
            Core::BinOp(_, _, a, b) => off(a, &mut Vec::new()).or_else(|| off(b, &mut Vec::new())),
            Core::Apply(_, f, args) => {
                off(f, &mut Vec::new()).or_else(|| args.iter().find_map(|a| off(a, &mut Vec::new())))
            }
            Core::Let { mutable: true, .. }
            | Core::Assign(..)
            | Core::While(..)
            | Core::Seq(..)
            | Core::Lambda(..)
            | Core::Nat(..)
            | Core::Int(..)
            | Core::Bool(..)
            | Core::Var(..)
            | Core::Unit(..)
            | Core::Fail(..) => None,
        }
    }
    spine(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::BinOp;
    use crate::desugar::desugar;
    use crate::lambda::decode::decode;
    use crate::lambda::reduce::{MAX_REDUCTION_STEPS, reduce_to_normal_form};
    use crate::lambda::term::Node;
    use crate::parser::parse;
    use crate::value::Value;

    /// End-to-end: source -> desugar -> lower -> reduce -> decode, guided by the reference
    /// interpreter's result as the type witness (decode is type-directed: the encodings overlap,
    /// e.g. `church(0) == Scott false`).
    fn run_lambda(src: &str) -> Value {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let core = desugar(&prog.unwrap());
        let expected = crate::run(src).expect("reference interpreter failed");
        let term = lower(&core).expect("lowering failed");
        let (nf, _) = reduce_to_normal_form(&term, MAX_REDUCTION_STEPS);
        decode(&nf, &expected).expect("normal form did not decode")
    }

    #[test]
    fn arithmetic_matches_the_reference() {
        assert_eq!(run_lambda("1 + 2 * 3"), Value::Int(7));
        assert_eq!(run_lambda("let a: Nat = 3; a - 5"), Value::Nat(0)); // monus
    }

    #[test]
    fn comparisons_and_if() {
        assert_eq!(run_lambda("if 2 > 1 { 10 } else { 20 }"), Value::Int(10));
        assert_eq!(run_lambda("if 1 == 2 { 10 } else { 20 }"), Value::Int(20));
    }

    #[test]
    fn closures_and_application() {
        assert_eq!(run_lambda("let add1 = |x| x + 1; add1(41)"), Value::Int(42));
    }

    #[test]
    fn list_builtins() {
        assert_eq!(run_lambda("head(cons(7, nil))"), Value::Int(7));
        assert_eq!(run_lambda("is_empty(nil)"), Value::Bool(true));
        assert_eq!(run_lambda("[1, 2, 3]"), Value::list_of_ints(&[1, 2, 3]));
    }

    #[test]
    fn recursion_via_fix() {
        let src = "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)";
        assert_eq!(run_lambda(src), Value::Int(15));
    }

    #[test]
    fn mutual_recursion_reduces_to_the_same_value_as_the_reference() {
        // `is_even`/`is_odd` are observably DIFFERENT members: a SWAPPED projection (proj_2 for
        // `is_even`, proj_1 for `is_odd`) computes `false` at an even argument, so a mis-indexed
        // tuple fails rather than agreeing by symmetry.
        //
        // The ODD argument is NOT redundant. Under the OTHER natural projection mutant — every member
        // projected to `proj_1` — `is_odd` collapses onto `is_even`, and the pair degenerates into the
        // single self-recursive `is_even(n) = if n == 0 { true } else { is_even(n - 1) }`. That still
        // returns `true` at every EVEN argument, so `is_even(6)` alone PASSES under the mutant. Only
        // an odd argument, whose answer must come out of the OTHER member's base case, falsifies it.
        let defs = "fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } }\n\
                    fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } }\n";
        assert_eq!(run_lambda(&format!("{defs}is_even(6)")), Value::Bool(true));
        assert_eq!(run_lambda(&format!("{defs}is_even(5)")), Value::Bool(false));
    }

    #[test]
    fn a_three_member_cycle_projects_the_right_member() {
        // Exercises `proj_2` (TWO `tail`s): each member returns a DIFFERENT constant at n == 0, so
        // an off-by-one in the projection chain lands on the wrong constant.
        // a(4) -> b(3) -> c(2) -> a(1) -> b(0) == 8.
        let src = "fn a(n) { if n == 0 { 7 } else { b(n - 1) } }\n\
                   fn b(n) { if n == 0 { 8 } else { c(n - 1) } }\n\
                   fn c(n) { if n == 0 { 9 } else { a(n - 1) } }\n\
                   a(4)";
        assert_eq!(run_lambda(src), Value::Int(8));
    }

    #[test]
    fn a_group_member_reads_an_enclosing_binding() {
        // The `\g` binder sits outside the group's n name binders, so a value's reference to an
        // ENCLOSING binding has to count it. Without the `GROUP` scope sentinel this resolves one
        // binder off and the program computes the wrong value (or fails to decode).
        let src = "let k = 10;\n\
                   fn f(n) { if n == 0 { k } else { g(n - 1) } }\n\
                   fn g(n) { if n == 0 { 0 } else { f(n - 1) } }\n\
                   f(2)";
        assert_eq!(run_lambda(src), Value::Int(10));
    }

    #[test]
    fn a_group_member_shadowing_a_mutable_is_rejected() {
        // Inside a store-passing region, a member name that also names a mutable would be read back
        // out of the store instead of the group's binder. Without the guard this normalizes to a
        // term that does not decode at all (the reference says 5), so reject it up front.
        let src = "{ let mut f = 0; fn f(n) { g(n) } fn g(n) { if n == 0 { 5 } else { f(n - 1) } } f(1) }";
        let (prog, _) = parse(src);
        let core = desugar(&prog.unwrap());
        let err = lower(&core).unwrap_err();
        assert!(matches!(err, LowerError::Unsupported { .. }), "got {err:?}");
    }

    #[test]
    fn map_and_fold_functional_demo() {
        let src = "\
            fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
            fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }\n\
            fn add(a, b) { a + b }\n\
            fn add1(x) { x + 1 }\n\
            fold([3, 1, 2].map(add1), 0, add)";
        assert_eq!(run_lambda(src), Value::Int(9));
    }

    // --- Store helpers (unit-tested via the reducer) ---

    fn nf(t: &LambdaTerm) -> LambdaTerm {
        let (n, _) = reduce_to_normal_form(t, MAX_REDUCTION_STEPS);
        n
    }

    #[test]
    fn store_project_reads_the_right_slot() {
        let store = store_of(&[encode::church(7), encode::church(9)]);
        let two = Selectors::new(2);
        assert_eq!(nf(&project(store.clone(), 0, &two)), encode::church(7));
        assert_eq!(nf(&project(store, 1, &two)), encode::church(9));
    }

    #[test]
    fn store_update_replaces_one_slot() {
        let store = store_of(&[encode::church(7), encode::church(9)]);
        let two = Selectors::new(2);
        let updated = update(&store, 1, encode::church(5), &two);
        assert_eq!(nf(&project(updated.clone(), 0, &two)), encode::church(7)); // untouched
        assert_eq!(nf(&project(updated, 1, &two)), encode::church(5)); // replaced
    }

    /// Allocations in `t`, each counted once however many places it is used from.
    fn allocations(t: &LambdaTerm) -> usize {
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![t];
        while let Some(n) = stack.pop() {
            if !seen.insert(n.alloc_id()) {
                continue;
            }
            match n.node() {
                Node::Var(_) => {}
                Node::Abs(_, b) => stack.push(b),
                Node::App(f, a, _) => stack.extend([f, a]),
            }
        }
        seen.len()
    }

    /// `n` variables is `n` statements, each projecting `n - 1` slots through an `n`-node selector: a selector
    /// built per projection makes the allocations grow with `n` cubed, and shared ones with its square. The
    /// term denoted is the same either way.
    #[test]
    fn a_regions_statements_share_its_selectors() {
        let region = |n: usize| {
            let lets: String = (0..n).map(|i| format!("let mut a{i}: Nat = {i}; ")).collect();
            lower(&core_of(&format!("{lets}a0 + a{}", n - 1))).expect("lowers")
        };
        let (small, large) = (region(30), region(60));
        assert!(allocations(&large) < 5 * allocations(&small), "twice the variables, four times the nodes");
        assert_eq!(crate::lambda::term::logical_size(&large), 230_965, "the denoted term must not change");
    }

    // --- Store-passing lowering (simplest-first) ---

    #[test]
    fn single_mutable_binding_and_read() {
        // No loop: one `let mut`, one assignment, then read it back.
        assert_eq!(run_lambda("{ let mut x = 1; x = x + 4; x }"), Value::Int(5));
    }

    #[test]
    fn while_loop_accumulator() {
        // count-up: increment acc while n > 0.
        let src = "{ let mut acc = 0; let mut n = 3; while n > 0 { acc = acc + 1; n = n - 1; } acc }";
        assert_eq!(run_lambda(src), Value::Int(3));
    }

    #[test]
    fn count_down_matches_the_reference() {
        let src = "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(4)";
        assert_eq!(run_lambda(src), Value::Int(4));
    }

    #[test]
    fn stateful_closure_is_rejected() {
        // A closure that assigns a captured outer `let mut` is not representable in v1.
        let (prog, _) = parse("let mut c = 0; let inc = |x| { c = c + x; c }; inc(1)");
        let core = desugar(&prog.unwrap());
        let err = lower(&core).unwrap_err();
        assert!(matches!(err, LowerError::StatefulClosure { .. }), "got {err:?}");
    }

    /// The node and the reason `src`'s lowering is refused with; anything else fails the test.
    fn refusal(src: &str) -> Result<(NodeId, String), String> {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let core = desugar(&prog.unwrap());
        match lower(&core) {
            Err(LowerError::Unsupported { node, what }) => Ok((node, what)),
            other => Err(format!("{src}: expected a refusal, got {:?}", other.map(|_| "a term"))),
        }
    }

    /// The `Core` node with id `id` in `core`, found without recursion.
    fn node_with_id(core: &Core, id: NodeId) -> Option<&Core> {
        let mut stack = vec![core];
        while let Some(n) = stack.pop() {
            if n.id() == id {
                return Some(n);
            }
            n.for_each_child(&mut |c| stack.push(c));
        }
        None
    }

    /// A `fn` statement's continuation lowers as a plain expression, outside the region's store
    /// threading: an assignment after it would be dropped (in a loop body or a bare block), a
    /// block after it would read a parameter's value on entry, or a read after a block would miss
    /// the block's assignment. Every shape is refused at the `fn` statement itself: in a `for`
    /// body, in a hand-written `while` body, as a mutually recursive group, in a bare block, and
    /// after a mutated parameter (assigned, read, or read into a `let mut` after it). A closure
    /// after it that reads or assigns such a mutable is refused first, at the closure, because
    /// `check_closures` runs before any lowering.
    #[test]
    fn a_fn_statement_followed_by_a_use_of_an_earlier_mutable_is_refused() {
        let group = "fn a(n) { if n == 0 { 0 } else { b(n - 1) } } fn b(n) { if n == 0 { 1 } else { a(n - 1) } }";
        let shapes = [
            "let mut s = 0; for i in 0..3 { fn g(x) { x + 1 } s = s + g(1); } s".to_string(),
            "let mut s = 0; let mut c = 0; while c < 3 { fn g(x) { x + 1 } s = s + g(1); c = c + 1; } s".to_string(),
            format!("let mut s = 0; for i in 0..3 {{ {group} s = s + b(2); }} s"),
            "let mut s = 0; { fn g(x) { x + 1 } s = s + g(1); }; s".to_string(),
            "fn f(n) { n = n + 1; fn g(x) { x } n = g(n); n } f(1)".to_string(),
            "fn f(n) { n = n + 1; fn g(x) { x } g(0); n } f(1)".to_string(),
            "fn f(n) { n = n + 1; fn g(x) { x } let mut t = n; t = t + 1; t } f(1)".to_string(),
            "fn f(n) { n = 1; fn g(x) { x } let a = { n = 5; 0 }; a + n } f(1)".to_string(),
        ];
        let mut wrong = Vec::new();
        for src in &shapes {
            let core = desugar(&parse(src).0.unwrap());
            match refusal(src) {
                Ok((node, what)) => {
                    let at = node_with_id(&core, node);
                    if what != "a `fn` statement followed by a use of a mutable variable from before it (v1 limitation)"
                        || !matches!(at, Some(Core::LetRec { .. } | Core::LetRecGroup(..)))
                    {
                        wrong.push(format!("{src}: refused with {what:?} at {at:?}"));
                    }
                }
                Err(e) => wrong.push(e),
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");

        let read = "fn f(n) { n = n + 1; fn g(x) { x } let k = |y| y + n; let mut t = 0; t = k(0); t } f(1)";
        let core = core_of(read);
        assert_eq!(
            refusal(read),
            Ok((
                vars_named(&core, "n")[1],
                "a closure or local function using the mutable variable `n` (v1 limitation)".to_string()
            )),
            "the read inside the closure"
        );
        let write = "let mut s = 0; { fn g(y) { y } let k = |y| { s = y; 0 }; k(5); }; s";
        let core = core_of(write);
        let closure = ids_where(&core, &|c| matches!(c, Core::Lambda(_, ps, _) if **ps == ["y"]));
        assert_eq!(lower(&core), Err(LowerError::StatefulClosure { node: closure[1] }));
    }

    /// A `fn` statement whose block uses no mutable variable from before it, in a loop body or
    /// ahead of a region's tail, still lowers and agrees, as does one followed only by a `let mut`
    /// of its own.
    #[test]
    fn a_fn_statement_with_no_earlier_mutable_after_it_still_lowers() {
        assert_eq!(run_lambda("let mut s = 0; for i in 0..3 { s = s + i; fn g(x) { x } } s"), Value::Int(3));
        assert_eq!(run_lambda("let mut s = 0; for i in 0..3 { fn g(x) { x } g(i); } s"), Value::Int(0));
        assert_eq!(run_lambda("let mut s = 0; s = 1; fn g(x) { x + 10 } g(s)"), Value::Int(11));
        assert_eq!(run_lambda("let mut s = 0; s = 1; fn g(x) { x } let mut t = 5; t = t + 1; g(t)"), Value::Int(6));
        assert_eq!(run_lambda("let mut s = 0; s = 1; fn g(x) { x } g(1); g(2)"), Value::Int(2));
        assert_eq!(
            run_lambda("let mut s = 0; for i in 0..3 { fn g(x) { x } let mut t = g(i); t = t + 1; } s"),
            Value::Int(0)
        );
    }

    /// Each program in `srcs` that λ refuses, or answers with other than the reference's value.
    fn refused_or_wrong(srcs: &[&str]) -> Vec<String> {
        srcs.iter()
            .filter_map(|src| match lower(&desugar(&parse(src).0.unwrap())) {
                Err(e) => Some(format!("{src}: refused: {e:?}")),
                Ok(_) => {
                    let (got, want) = (run_lambda(src), crate::run(src).unwrap());
                    (got != want).then(|| format!("{src}: {got:?}, reference {want:?}"))
                }
            })
            .collect()
    }

    /// A read outside every block the continuation opens sees this region's store as it stands at
    /// the `fn` statement, so a `fn` statement followed by one lowers and agrees.
    #[test]
    fn a_read_outside_a_block_after_a_fn_statement_still_lowers() {
        let wrong = refused_or_wrong(&[
            "let mut s = 0; s = 1; fn g(x) { x } g(s) + { let mut t = 1; t }",
            "fn f(n) { n = n + 1; fn g(x) { x } g(n) + { let mut t = 1; t } } f(1)",
            "fn f(n) { n = n + 1; fn g(x) { x } let a = n; a + { let mut t = 1; t = t + 1; t } } f(1)",
            "let mut s = 0; s = 5; fn g(x) { x } let r = s; { let mut t = r; t = t + 1; t }",
            "let mut s = 0; s = 1; fn g(x) { x } let k = |y| { let mut t = y; t = t + 1; t }; k(s)",
        ]);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// An assignment in a block after a `fn` statement ends with the block, which is still right
    /// where nothing reads the variable after it.
    #[test]
    fn an_assignment_after_a_fn_statement_that_nothing_reads_later_still_lowers() {
        let wrong = refused_or_wrong(&[
            "fn f(n) { n = 1; fn g(x) { x } n = 5; 0 } f(1)",
            "fn f(n) { n = 1; fn g(x) { x } g(n) + { n = 5; 0 } } f(1)",
        ]);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// A name that a binding after the `fn` statement reuses (a parameter, a `let` in a block)
    /// reads that binding, not the region's mutable, in value and in store position.
    #[test]
    fn a_name_rebound_after_a_fn_statement_is_not_the_mutable() {
        let wrong = refused_or_wrong(&[
            "fn f(n) { n = n + 1; fn g(x) { x } let mut t = 0; t = 5; fn h(n) { n } h(t) } f(1)",
            "let mut s = 0; s = 2; fn g(x) { x } let mut t = 0; t = 5; fn h(s) { s + 1 } h(t)",
            "let mut x = 0; x = 1; { fn g(y) { y } fn h(x) { x = x + 1; x } h(5); }; x",
            "fn f(n) { n = 1; fn g(x) { x } { let mut t = 0; let n = 5; t = n; t } } f(1)",
        ]);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// In store position the continuation is skipped, so what it reads, even in a block of its
    /// own, changes nothing.
    #[test]
    fn a_skipped_fn_statement_block_may_read_an_earlier_mutable() {
        let wrong = refused_or_wrong(&[
            "let mut s = 0; s = 1; for i in 0..3 { fn g(x) { x } let mut t = s; t = t + 1; } s",
            "let mut s = 2; { fn g(x) { x } let mut t = s; t = g(t) + 1; }; s",
        ]);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// A continuation that opens no block outside its closures lowers as the region would lower
    /// it, so a closure in it, here one with a block of its own, does not refuse the `fn`
    /// statement.
    #[test]
    fn a_fn_statement_followed_only_by_a_closure_is_not_refused() {
        let wrong = refused_or_wrong(&[
            "fn f(n) { let mut c = 0; if n > 5 { n = 5; n } else { fn g(x) { x } let k = |y| { let mut t = y; t = t + 1; t }; k(c + 1) } } f(2)",
        ]);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Nothing in a `fn` statement's continuation is lowered before the refusal: a closure in it
    /// that reads the mutable is refused at the read, before any lowering, and the app marks it
    /// there; any other continuation is refused at the `fn` statement, not with the "unbound"
    /// reason it would meet lowered outside its region.
    #[test]
    fn a_fn_statement_refusal_names_the_closure_or_the_fn_statement() {
        let src = "let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)";
        assert_eq!(
            refusal(src).map(|(_, what)| what),
            Ok("a closure or local function using the mutable variable `n` (v1 limitation)".to_string())
        );
        let top = "let mut s = 0; fn g(x) { x + 1 } s = s + g(1); s";
        let fn_statement = ids_where(&core_of(top), &|c| matches!(c, Core::LetRec { .. }))[0];
        assert_eq!(
            refusal(top),
            Ok((
                fn_statement,
                "a `fn` statement followed by a use of a mutable variable from before it (v1 limitation)".to_string()
            ))
        );
    }

    #[test]
    fn immutable_let_shadowing_a_mutable_is_rejected() {
        // Shadowing a `let mut` with an immutable `let` is not representable in the v1 store-passing.
        let (prog, _) = parse("{ let mut x = 1; let x = 99; x }");
        let core = desugar(&prog.unwrap());
        let err = lower(&core).unwrap_err();
        assert!(matches!(err, LowerError::Unsupported { .. }), "got {err:?}");
    }

    /// A block inside a region's expression is lowered with the region's variables still read
    /// from the store, so a `let` or `fn` in it that reuses a mutable's name would read the
    /// mutable instead of itself. Each shape is refused at that binding.
    #[test]
    fn a_binding_in_an_expression_that_shadows_a_mutable_is_refused() {
        let shapes = [
            ("let mut s = 0; s = { let s = 3; s + 1 }; s", "let s = 3;"),
            ("let mut s = 0; s = 2; let t = { let s = 7; s }; t + s", "let s = 7;"),
            ("let mut s = 0; s = 2; let t = { fn s(x) { x } s(7) }; t", "fn s(x) { x }"),
            ("let mut s = 1; while { let s = 0; s == 1 } { s = 0; } s", "let s = 0;"),
            ("let mut s = 0; s = 1; fn s(x) { x + 10 } s(1)", "fn s(x) { x + 10 }"),
            ("let mut s = 0; for i in 0..3 { s = { let s = i; s + 1 }; } s", "let s = i;"),
        ];
        let mut wrong = Vec::new();
        for (src, at) in shapes {
            let spans = crate::desugar::desugar_mapped(&parse(src).0.unwrap()).1;
            match refusal(src) {
                Ok((node, what)) => {
                    let text = spans.iter().find(|(id, _)| *id == node).map(|(_, sp)| &src[sp.start..sp.end]);
                    if what != shadowing("s") || text != Some(at) {
                        wrong.push(format!("{src}: refused with {what:?} at {text:?}"));
                    }
                }
                Err(e) => wrong.push(e),
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The refusal names the binding without saying `let`: a `for` loop's variable reaches it
    /// through a `let` the user never wrote.
    #[test]
    fn a_shadowing_refusal_names_the_binding_not_a_let() {
        let want =
            |name: &str| format!("an immutable binding of `{name}` that shadows a mutable variable (v1 limitation)");
        assert_eq!(refusal("let mut i = 0; for i in 0..3 { } i").map(|(_, what)| what), Ok(want("i")));
        assert_eq!(refusal("{ let mut x = 1; let x = 99; x }").map(|(_, what)| what), Ok(want("x")));
    }

    // --- Source map (`lower_mapped`) ---

    /// Walk `path` from the root of `t`. Returns `None` if the path leaves the term.
    fn subterm_at<'a>(t: &'a LambdaTerm, path: &[Dir]) -> Option<&'a LambdaTerm> {
        let mut cur = t;
        for d in path {
            cur = match (d, cur.node()) {
                (Dir::AppL, Node::App(f, _, _)) => f,
                (Dir::AppR, Node::App(_, a, _)) => a,
                (Dir::AbsBody, Node::Abs(_, b)) => b,
                _ => return None,
            };
        }
        Some(cur)
    }

    fn path_of(pairs: &[(NodeId, Path)], id: NodeId) -> Option<&Path> {
        pairs.iter().find(|(n, _)| *n == id).map(|(_, p)| p)
    }

    #[test]
    fn lower_mapped_agrees_with_lower_and_locates_the_root() {
        let (prog, ds) = parse("1 + 2");
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let core = desugar(&prog.unwrap());
        let (mapped, pairs) = lower_mapped(&core).expect("lowers");
        // One implementation: the wrapper must return exactly what the mapped form's first element is.
        assert_eq!(lower(&core).expect("lowers"), mapped);
        // The root Core node maps to the empty path — it IS the whole term.
        let root = path_of(&pairs, core.id()).expect("root node is mapped");
        assert_eq!(*root, Vec::<Dir>::new(), "the root node's path must be empty");
        // Every recorded path must actually resolve to a subterm of the produced term.
        for (id, path) in &pairs {
            assert!(subterm_at(&mapped, path).is_some(), "node {id} path {path:?} does not resolve");
        }
        // `1 + 2` lowers to `(binop 1) 2`, so the two operands land in DIFFERENT subterms: a swapped
        // direction, or a wrap whose range bleeds from one operand into the other, is caught here even
        // though both paths would still resolve to *some* subterm.
        let Core::BinOp(_, _, a, b) = &core else { panic!("expected a binop at the root, got {core:?}") };
        let pa = path_of(&pairs, a.id()).expect("left operand is mapped");
        let pb = path_of(&pairs, b.id()).expect("right operand is mapped");
        assert_eq!(subterm_at(&mapped, pa), Some(&encode::signed_int(1)), "left operand path {pa:?}");
        assert_eq!(subterm_at(&mapped, pb), Some(&encode::signed_int(2)), "right operand path {pb:?}");
        // Every node is recorded exactly once.
        for (i, (id, _)) in pairs.iter().enumerate() {
            assert!(path_of(&pairs[..i], *id).is_none(), "node {id} recorded twice");
        }
    }

    /// Copied from `examples/tm_demo.rs`'s `first_order` array.
    const FIRST_ORDER: &[&str] = &[
        "1 + 2 * 3",
        "3 - 5",
        "if 2 > 1 { 10 } else { 20 }",
        "let x = 1; let y = x + x; y * 3",
        "let mut x = 1; x = x + 10; x = x * 2; x",
        "let mut n = 4; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc",
        "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)",
        "[1, 2, 3]",
        "head(cons(1, cons(2, nil)))",
        "head(tail(cons(1, cons(2, nil))))",
    ];

    /// Regions that may fault, whose stores are taken apart: a `let mut`, an assignment and a loop, each with a
    /// value that is walked and one that is not, in a slot that is neither first nor last, and a block λ cannot
    /// lower on its own.
    const MAY_FAULT: &[&str] = &[
        "let mut a = 11; let mut b = head([12]); let mut c = 13; b = 14; b = head([15]); c = b + 16; \
         while a > 17 { a = a - 18; b = head([19]); b = 20; } a + b + c + 21",
        "let mut n = 3; n += 4; if n > 5 { let mut i = n; i -= 6; assert(i > 7); } n + 8",
    ];

    #[test]
    fn lower_mapped_agrees_with_lower_on_every_demo() {
        for src in FIRST_ORDER.iter().chain(MAY_FAULT) {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "parse errors in {src:?}: {ds:?}");
            let core = desugar(&prog.unwrap());
            match (lower(&core), lower_mapped(&core)) {
                (Ok(plain), Ok((mapped, pairs))) => {
                    assert_eq!(plain, mapped, "term differs for {src:?}");
                    assert_eq!(path_of(&pairs, core.id()), Some(&Vec::new()), "{src:?}: root path");
                    for (id, path) in &pairs {
                        assert!(subterm_at(&mapped, path).is_some(), "{src:?}: node {id} path {path:?} unresolvable");
                    }
                    for (i, (id, _)) in pairs.iter().enumerate() {
                        assert!(path_of(&pairs[..i], *id).is_none(), "{src:?}: node {id} recorded twice");
                    }
                }
                (Err(a), Err(b)) => assert_eq!(format!("{a:?}"), format!("{b:?}"), "error differs for {src:?}"),
                (a, b) => panic!("{src:?}: one form succeeded and the other did not: {a:?} vs {b:?}"),
            }
        }
    }

    /// Every `Core::Nat` node in the tree, paired with its `NodeId` and value.
    ///
    /// Iterative with an explicit worklist, like `all_ids` in `tests/sourcemap_coverage.rs`, because
    /// `Core::for_each_child` is non-recursive BY CONTRACT: a list literal or statement sequence
    /// desugars to a spine tens of thousands of nodes deep, and recursing it overflows the stack.
    /// Nothing in `FIRST_ORDER` is that deep today, but a helper that recurses is a trap for whoever
    /// extends the corpus.
    fn nat_nodes(core: &Core) -> Vec<(NodeId, u64)> {
        let mut out = Vec::new();
        let mut stack = vec![core];
        while let Some(n) = stack.pop() {
            if let Core::Nat(id, v) = n {
                out.push((*id, *v));
            }
            n.for_each_child(&mut |c| stack.push(c));
        }
        out
    }

    /// `encode::church(n)` is a CLOSED term, so `shift` (applied whenever a subterm moves under a new
    /// binder on its way to the root) is the identity on it. So the subterm sitting at a `Core::Nat`
    /// node's recorded path must be `encode::church(n)` EXACTLY — not merely present, not merely
    /// nested under its parent's path. A wrong-but-nesting path (e.g. `BinOp`'s two wraps swapped, or
    /// a `wrap` range that bled from one sibling into another) lands on a *different* subterm, which
    /// `assert_eq!` here catches even though such a path would still resolve via `subterm_at` and
    /// would still nest under its parent.
    #[test]
    fn every_nat_node_resolves_to_its_church_encoding() {
        for src in FIRST_ORDER.iter().chain(MAY_FAULT) {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "parse errors in {src:?}: {ds:?}");
            let core = desugar(&prog.unwrap());
            let (mapped, pairs) = lower_mapped(&core).expect("lowers");
            let mut found = false;
            let mut stack = vec![&core];
            while let Some(node) = stack.pop() {
                match node {
                    Core::Nat(id, n) => {
                        found = true;
                        let path = path_of(&pairs, *id).unwrap_or_else(|| panic!("{src:?}: Nat node {id} unmapped"));
                        let sub = subterm_at(&mapped, path)
                            .unwrap_or_else(|| panic!("{src:?}: Nat node {id} path {path:?} unresolvable"));
                        assert_eq!(*sub, encode::church(*n), "{src:?}: Nat node {id} path {path:?} != church({n})");
                    }
                    Core::Int(id, n) => {
                        found = true;
                        let path = path_of(&pairs, *id).unwrap_or_else(|| panic!("{src:?}: Int node {id} unmapped"));
                        let sub = subterm_at(&mapped, path)
                            .unwrap_or_else(|| panic!("{src:?}: Int node {id} path {path:?} unresolvable"));
                        assert_eq!(*sub, encode::signed_int(*n), "{src:?}: Int node {id} path {path:?} != int({n})");
                    }
                    _ => {}
                }
                node.for_each_child(&mut |c| stack.push(c));
            }
            assert!(found, "{src:?}: corpus entry has no integer node to check");
        }
    }

    // --- `forget` is reachable only through direct `Core` construction --------------------------

    /// `\x. (x = x + 1)`: the lambda body is a BARE `Assign`, with no enclosing `Seq`, so
    /// `lower_region` enters `lower_region_body` with `Pos::Value` directly on the `Assign` node —
    /// the store-discard branch that calls `forget`, in `lower.rs`'s `lower_region_body`, in its
    /// `Core::Assign` arm. `desugar` never builds this shape (`Stmt::Assign`/`Stmt::While` always
    /// land inside a `Core::Seq`, a compound's `Assign` inside a `Let` inside it — `desugar.rs`'s
    /// `lower_stmts_at`, in its `Stmt::Assign` and `Stmt::While` arms), but `core` is a `pub mod` and `lower_mapped` takes `&Core`, so it is
    /// reachable through the public API. Without `forget`, the discarded `x + 1` subtree's origins
    /// would survive and pick up the coarse ancestor wraps meant for the (also-discarded) rebuilt
    /// store, landing on paths that do not resolve against the actual — much shallower — produced
    /// term.
    #[test]
    fn forget_discards_a_store_discarding_assigns_subtree_without_dangling_paths() {
        let value = Core::BinOp(2, BinOp::Add, Box::new(Core::Var(3, "x".to_string())), Box::new(Core::Nat(4, 1)));
        let assign = Core::Assign(1, "x".to_string(), Box::new(value));
        let core = Core::Lambda(0, vec!["x".to_string()].into(), Arc::new(assign));

        let (mapped, pairs) = lower_mapped(&core).expect("lowers");
        assert!(!pairs.is_empty(), "at least the lambda and the assign must be mapped");
        for (id, path) in &pairs {
            assert!(subterm_at(&mapped, path).is_some(), "node {id} path {path:?} dangles");
        }
    }

    // --- The depth guard (`MAX_LAMBDA_LOWER_DEPTH`) ------------------------------------------------

    fn core_of(src: &str) -> Core {
        let (p, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors in a {}-byte program: {ds:?}", src.len());
        desugar(&p.unwrap())
    }

    /// A list literal of `n` elements — `$cons(0, $cons(1, … $nil))`, a Core spine of depth `n + 1`.
    /// Parsing and desugaring it are both iterative, so only the lowering's recursion is under test.
    fn deep_list(n: usize) -> Core {
        core_of(&format!("[{}]", (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join(", ")))
    }

    /// Depth 2049 is past the ~1470 at which an unguarded lowering overflows an 8 MiB debug-build
    /// stack, and a stack overflow is an uncatchable `SIGABRT` — not something a test could assert
    /// against. The guard measures depth iteratively before recursing, so it answers `TooDeep`.
    ///
    /// 2049 is chosen to fail LOUDLY rather than fatally if the guard is ever removed: the suite runs
    /// on 32 MiB threads (`.cargo/config.toml` raises `RUST_MIN_STACK`), where an unguarded lowering
    /// survives depth ~4000, so a regression makes this assertion fail instead of killing the test process.
    #[test]
    fn a_core_deeper_than_the_guard_errors_instead_of_overflowing_the_stack() {
        let core = deep_list(2048);
        assert!(matches!(lower(&core), Err(LowerError::TooDeep { .. })), "a 2048-element list must be refused");
        assert!(matches!(lower_mapped(&core), Err(LowerError::TooDeep { .. })), "the mapped path refuses too");
    }

    /// A `fn` whose BODY is deep but which is itself shallow: `assigns_captured` walks that body before
    /// the body is lowered, so a depth counter carried by `lower_expr` alone would recurse right past it
    /// and abort. Pins that the guard is measured over the whole input.
    #[test]
    fn a_deep_lambda_body_is_refused_before_the_capture_analysis_walks_it() {
        let items = (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
        let core = core_of(&format!("fn f(x) {{ let l = [{items}]; x }}\nf(0)"));
        assert!(matches!(lower(&core), Err(LowerError::TooDeep { .. })), "the deep body must be refused");
    }

    /// The guard admits everything up to its bound: a list literal at the bound lowers, and the
    /// refusal starts exactly one level above it.
    #[test]
    fn the_guard_admits_a_core_at_the_bound_and_refuses_only_past_it() {
        let at_bound = deep_list(MAX_LAMBDA_LOWER_DEPTH as usize - 1); // depth == MAX
        assert!(lower(&at_bound).is_ok(), "a Core exactly at the bound must lower");
        let past_bound = deep_list(MAX_LAMBDA_LOWER_DEPTH as usize); // depth == MAX + 1
        assert!(matches!(lower(&past_bound), Err(LowerError::TooDeep { .. })), "one level past must refuse");
    }

    /// **`TOODEEP`'S SENTENCE NAMES THE LIMIT THE GUARD HOLDS**, as `tm::run_tm_tests` holds the rxm lowering's: a list
    /// of `0`s or a block of `let`s is refused first at 700 of them, and a list of `[0]`s or a block of `1 + 1;`s at
    /// 699.
    #[test]
    fn too_deep_names_the_limit_the_guard_holds() {
        for (what, refused) in [("[0, …]", 700), ("let …; 0", 700), ("[[0], …]", 699), ("1 + 1; … 0", 698)] {
            let core = |n: usize| core_of(&crate::tm::test_fixtures::too_deep_shape(what, n));
            assert!(lower(&core(refused - 1)).is_ok(), "{what} of {}", refused - 1);
            let Err(e) = lower(&core(refused)) else { panic!("{what} of {refused} lowered") };
            assert_eq!(e.to_string(), "the program nests deeper than the λ lowering's 700 levels", "{what}");
        }
    }

    /// A function whose mutable `g` is given a block of `n` `let mut`s by `store`, a statement that ends just
    /// before the value. The block ends in `tail`, a closure: where that reads `c`, the block is an open
    /// value `n * (n + 3)` levels deep or so, which the outer store must `shift`.
    fn deep_block_in_a_store(store: &str, n: usize, tail: &str) -> Core {
        let lets: String = (0..n).map(|i| format!("let mut a{i} = {i}; ")).collect();
        core_of(&format!("fn f(c: Int) -> Int {{ {store} {{ {lets}a0 = a0 + 1; {tail} }}; g(1) }}\nf(1)"))
    }

    /// Both statements that put a value in a store refuse one too deep to `shift`, which recurses once per
    /// level. The suite's 32 MiB threads hold that walk, so without the refusal this fails and does not abort.
    #[test]
    fn a_deep_open_value_is_refused_before_a_store_shifts_it() {
        for store in ["let mut g = |y: Int| y; g =", "let mut g ="] {
            let core = deep_block_in_a_store(store, 240, "|y: Int| y + c");
            let Err(e @ LowerError::DeepValue { .. }) = lower(&core) else {
                panic!("`{store}`: the deep value must be refused")
            };
            let want = "the λ backend does not support a value nested past 3000 levels";
            assert_eq!(e.to_string(), want, "`{store}`");
            let mapped = lower_mapped(&core);
            assert!(matches!(mapped, Err(LowerError::DeepValue { .. })), "`{store}`: the mapped path refuses too");
            // A closed value that deep is no walk at all, and a shallow open one is a short one.
            let lowers = |n: usize, tail: &str| lower(&deep_block_in_a_store(store, n, tail)).is_ok();
            assert!(lowers(240, "|y: Int| y + 1"), "`{store}`: a closed value is the reducer's to decline");
            assert!(lowers(8, "|y: Int| y + c"), "`{store}`: a shallow open value must lower");
        }
    }

    /// The bound is the reducer's: an open value of `MAX_TERM_DEPTH` levels goes into a store, and one level
    /// more does not.
    #[test]
    fn a_store_takes_a_value_exactly_as_deep_as_the_reducer_steps() {
        // `levels` binders around a variable that none of them binds.
        let open = |levels: u32| (0..levels).fold(var(levels), |t, _| abs("x", t));
        let (at, past) = (open(MAX_TERM_DEPTH), open(MAX_TERM_DEPTH + 1));
        assert!(!depth_exceeds(&at, MAX_TERM_DEPTH) && depth_exceeds(&past, MAX_TERM_DEPTH), "one on each side");
        assert_eq!(refuse_unshiftable(&at, 7), Ok(()));
        assert_eq!(refuse_unshiftable(&past, 7), Err(LowerError::DeepValue { node: 7 }));
    }

    /// A call statement in a region, whose argument is a block too deep to store, refuses the program.
    /// Dropped instead, it would take `h`'s division by zero with it and leave λ an answer. The same statements
    /// lower with a small block.
    #[test]
    fn a_deep_value_inside_a_statement_refuses_the_program() {
        let program = |statements: &str, n: usize| {
            let lets: String = (0..n).map(|i| format!("let mut a{i} = {i}; ")).collect();
            let deep = format!("{{ {lets}a0 = a0 + 1; |y: Int| y + c }}");
            let body = statements.replace("DEEP", &deep);
            core_of(&format!("fn h(n: Int) -> Int {{ 1 / (n - n) }}\nfn f(c: Int) -> Int {{ {body} x }}\nf(1)"))
        };
        let shapes = [
            "let mut x = 1; h({ let mut g = DEEP; g(1) });",
            "let mut x = 1; h({ let mut g = |y: Int| y; g = DEEP; g(1) });",
            "let mut x = 1; if c > 0 { h({ let mut g = DEEP; g(1) }); };",
            "let mut x = 2; while x > 0 { x = x - 1; h({ let mut g = DEEP; g(1) }); }",
        ];
        let refused = |s: &str| matches!(lower(&program(s, 60)), Err(LowerError::DeepValue { .. }));
        let not_refused: Vec<&str> = shapes.into_iter().filter(|s| !refused(s)).collect();
        assert!(not_refused.is_empty(), "lowered or refused otherwise: {not_refused:#?}");
        for statements in shapes {
            lower(&program(statements, 8)).unwrap_or_else(|e| panic!("{statements} with a small block: {e}"));
        }
    }

    // --- Shared-subterm measurements ------------------------
    //
    // These two assert what `max_shared_logical_size` reports, not what `lower` does with it (no guard reads
    // it; see the note above `LowerError`). They pin the numbers because both are the extremes of the corpus
    // profile, and either moving means the LOWERING changed shape, which is a thing a later reader wants told.

    /// A 699-element list literal has NO sharing, so its `max_shared` is exactly 0; `max_shared` is blind
    /// to the cost of stepping a large unshared term.
    #[test]
    fn a_large_unshared_list_measures_zero_shared_nodes() {
        let big = deep_list(MAX_LAMBDA_LOWER_DEPTH as usize - 1);
        let term = lower(&big).expect("a 699-element list must lower");
        assert_eq!(
            crate::lambda::term::max_shared_logical_size(&term),
            0,
            "a list literal shares nothing; if this is non-zero the lowering changed"
        );
    }

    /// The corpus maximum, pinned: 684 — the three-way mutual recursion at index 31 of
    /// `FIRST_ORDER_DEMOS`, and the largest `max_shared` any of the 46 demos produces. Re-derive with
    /// `examples/list_reduction_probe.rs corpus` rather than trusting this number.
    #[test]
    fn the_corpus_maximum_shared_subterm_is_684() {
        let core = core_of(
            "fn s0(n: Nat) -> Nat { if n == 0 { 0 } else { 1 + s1(n - 1) } } \
             fn s1(n: Nat) -> Nat { if n == 0 { 0 } else { 2 + s2(n - 1) } } \
             fn s2(n: Nat) -> Nat { if n == 0 { 0 } else { 4 + s0(n - 1) } } s0(4)",
        );
        let term = lower(&core).expect("the corpus maximum must lower");
        assert_eq!(crate::lambda::term::max_shared_logical_size(&term), 684, "the corpus maximum, pinned");
    }

    /// The largest literal lowers to a numeral the reducer steps; one more declines, naming the literal.
    #[test]
    fn a_literal_above_the_bound_declines_and_the_bound_itself_lowers() {
        let at = lower(&Core::Nat(0, MAX_LAMBDA_LITERAL)).expect("the bound itself must lower");
        assert_eq!(at.depth(), MAX_TERM_DEPTH, "the bound's numeral must be exactly as deep as the reducer steps");
        assert!(!crate::lambda::reduce::depth_exceeds(&at, MAX_TERM_DEPTH));

        let above = MAX_LAMBDA_LITERAL + 1;
        let core = core_of(&format!("let a: Nat = 1; a + {above}"));
        let Err(LowerError::Unsupported { node, what }) = lower(&core) else {
            panic!("a literal above the bound must decline as unsupported")
        };
        assert_eq!(what, format!("a literal above 2,998 (this one is {above})"));
        assert!(nat_nodes(&core).contains(&(node, above)), "the decline must name the literal's own node");
    }

    #[test]
    fn a_signed_literal_above_the_bound_declines_and_the_bound_itself_lowers() {
        for (id, v) in [(1, MAX_LAMBDA_INT_LITERAL as i64), (2, -(MAX_LAMBDA_INT_LITERAL as i64))] {
            let term = lower(&Core::Int(id, v)).expect("the bound itself must lower");
            assert_eq!(term.depth(), MAX_TERM_DEPTH, "bound term depth for {v}");
            assert!(!crate::lambda::reduce::depth_exceeds(&term, MAX_TERM_DEPTH));
        }

        for v in [MAX_LAMBDA_INT_LITERAL as i64 + 1, -(MAX_LAMBDA_INT_LITERAL as i64 + 1), i64::MAX, i64::MIN] {
            let lit_id = 42;
            let core = Core::BinOp(10, BinOp::IAdd, Box::new(Core::Int(11, 1)), Box::new(Core::Int(lit_id, v)));
            let Err(LowerError::Unsupported { node, what }) = lower(&core) else {
                panic!("signed literal {v} above the bound must decline as unsupported");
            };
            assert_eq!(node, lit_id, "must blame the literal's own node for {v}");
            assert_eq!(what, format!("a signed integer literal with magnitude above 2,996 (this one is {v})"));
        }
    }

    fn eval_core(core: &Core, expected: &Value) -> Value {
        let term = lower(core).expect("lowering failed");
        let (nf, status) = reduce_to_normal_form(&term, MAX_REDUCTION_STEPS);
        assert_eq!(status, crate::lambda::reduce::Status::Normalized, "did not normalize");
        decode(&nf, expected).expect("normal form did not decode")
    }

    #[test]
    fn signed_core_ops_and_conversions_lower_and_reduce() {
        let op_cases = [
            (BinOp::IAdd, -7, 10, Value::Int(3)),
            (BinOp::ISub, 3, 10, Value::Int(-7)),
            (BinOp::IMul, -3, 4, Value::Int(-12)),
            (BinOp::IDiv, -13, 4, Value::Int(-3)),
            (BinOp::IMod, -13, 4, Value::Int(-1)),
            (BinOp::IEq, -5, -5, Value::Bool(true)),
            (BinOp::IEq, -5, 5, Value::Bool(false)),
            (BinOp::ILt, -5, -3, Value::Bool(true)),
            (BinOp::ILt, 3, -5, Value::Bool(false)),
        ];
        for (op, a, b, expected) in op_cases {
            let core = Core::BinOp(0, op, Box::new(Core::Int(1, a)), Box::new(Core::Int(2, b)));
            assert_eq!(eval_core(&core, &expected), expected, "{op:?}({a}, {b})");
        }

        for name in ["int", "$int"] {
            let core = Core::Apply(0, Box::new(Core::Var(1, name.to_string())), vec![Core::Nat(2, 5)]);
            assert_eq!(eval_core(&core, &Value::Int(5)), Value::Int(5), "{name}(5)");
        }
        for name in ["nat", "$nat"] {
            let core = Core::Apply(0, Box::new(Core::Var(1, name.to_string())), vec![Core::Int(2, 5)]);
            assert_eq!(eval_core(&core, &Value::Nat(5)), Value::Nat(5), "{name}(5)");
        }

        assert_eq!(run_lambda("(|f| f(5))(int)"), Value::Int(5));

        let binop_id = 100;
        let left_id = 101;
        let right_id = 102;
        let core =
            Core::BinOp(binop_id, BinOp::IAdd, Box::new(Core::Int(left_id, -3)), Box::new(Core::Int(right_id, 5)));
        let (mapped, pairs) = lower_mapped(&core).expect("signed binop lowers");
        assert_eq!(mapped.owner(), Some(binop_id));
        let p_left = path_of(&pairs, left_id).expect("left Int node is mapped");
        let p_right = path_of(&pairs, right_id).expect("right Int node is mapped");
        assert_eq!(subterm_at(&mapped, p_left), Some(&encode::signed_int(-3)));
        assert_eq!(subterm_at(&mapped, p_right), Some(&encode::signed_int(5)));
    }

    /// The character twin of the test above: a character is a numeral, so `'\u{bb6}'` (2,998) lowers and
    /// `'\u{bb7}'` declines, and so does the `€` (8,364) inside `"a€"`. Each decline names a node whose
    /// `desugar_mapped` span is exactly that character's bytes, so the editor marks the character rather
    /// than the whole literal.
    #[test]
    fn a_character_above_the_bound_declines_at_its_own_bytes() {
        assert!(lower(&core_of("'\\u{bb6}'")).is_ok(), "the bound itself must lower as a character");
        for (src, at, code) in [("'\\u{bb7}'", 0..9, 2_999_u64), ("\"a€\"", 2..5, 8_364)] {
            let (program, ds) = parse(src);
            assert!(ds.is_empty(), "{src}: {ds:?}");
            let (core, spans) = crate::desugar::desugar_mapped(&program.unwrap());
            let Err(LowerError::Unsupported { node, what }) = lower(&core) else {
                panic!("{src}: a character above the bound must decline as unsupported")
            };
            assert_eq!(what, format!("a literal above 2,998 (this one is {code})"), "{src}");
            assert!(nat_nodes(&core).contains(&(node, code)), "{src}: the decline names the character's own node");
            let span = spans.iter().find(|(id, _)| *id == node).map(|(_, span)| *span);
            assert_eq!(
                span,
                Some(crate::span::Span { start: at.start, end: at.end }),
                "{src}: the character's own bytes"
            );
        }
    }

    #[test]
    fn the_largest_u64_declines() {
        let what = match lower(&core_of("let x: Nat = 18446744073709551615; x")) {
            Err(LowerError::Unsupported { what, .. }) => what,
            other => panic!("expected a decline, got {other:?}"),
        };
        assert_eq!(what, "a literal above 2,998 (this one is 18446744073709551615)");
    }

    // --- mutable variables a closure, nested block or local function would need a store for ---

    const AP: &str = "fn ap(g, v) { g(v) } ";

    /// Every node of `core` matching `pick`, in source order.
    fn ids_where(core: &Core, pick: &dyn Fn(&Core) -> bool) -> Vec<NodeId> {
        fn walk(c: &Core, pick: &dyn Fn(&Core) -> bool, out: &mut Vec<NodeId>) {
            if pick(c) {
                out.push(c.id());
            }
            c.for_each_child(&mut |child| walk(child, pick, out));
        }
        let mut out = Vec::new();
        walk(core, pick, &mut out);
        out
    }

    fn vars_named(core: &Core, name: &str) -> Vec<NodeId> {
        ids_where(core, &|c| matches!(c, Core::Var(_, n) if n == name))
    }

    fn assigns_to(core: &Core, name: &str) -> Vec<NodeId> {
        ids_where(core, &|c| matches!(c, Core::Assign(_, n, _) if n == name))
    }

    fn unsupported(core: &Core) -> (NodeId, String) {
        match lower(core) {
            Err(LowerError::Unsupported { node, what }) => (node, what),
            other => panic!("expected an Unsupported decline, got {other:?}"),
        }
    }

    #[test]
    fn a_closure_assigning_a_captured_variable_in_a_discarded_statement_is_stateful() {
        let core = core_of(&format!("{AP}let mut n = 0; ap(|y| {{ n = n + y; n }}, 5); n"));
        let lambda = ids_where(&core, &|c| matches!(c, Core::Lambda(_, ps, _) if **ps == ["y"]));
        assert_eq!(lower(&core), Err(LowerError::StatefulClosure { node: lambda[0] }));
    }

    #[test]
    fn a_closure_reading_a_mutable_of_its_body_declines_at_the_read() {
        let core = core_of(&format!("{AP}let mut n = 5; ap(|y| y + n, 1); n"));
        let (node, what) = unsupported(&core);
        assert_eq!(what, "a closure or local function using the mutable variable `n` (v1 limitation)");
        assert_eq!(node, vars_named(&core, "n")[0], "the read inside the closure, not the tail");
    }

    /// The body's mutables are one set for the whole body, not per path: `n` is assigned only on
    /// the other branch, and the reference answers 3, but a closure that reads it is refused.
    #[test]
    fn a_closure_reading_a_mutable_assigned_on_another_branch_declines() {
        let core = core_of(
            "fn f(n) { let mut c = 0; if n > 5 { n = 5; n } else { fn g(x) { x } let k = |y| { let mut t = y; t = t + n; t }; k(c + 1) } } f(2)",
        );
        let (node, what) = unsupported(&core);
        assert_eq!(what, "a closure or local function using the mutable variable `n` (v1 limitation)");
        assert_eq!(node, vars_named(&core, "n")[2], "the read inside the closure");
    }

    /// A function that calls a builtin, defined before a `let mut` of the builtin's name, calls
    /// the builtin: the `let mut` is not in scope where the function stands.
    #[test]
    fn a_function_calling_a_builtin_named_like_a_later_let_mut_lowers() {
        for (f, name, arg) in [
            ("fn f(xs) { head(xs) }", "head", "[head]"),
            ("fn f(xs) { head(tail(xs)) }", "tail", "[1, tail]"),
            ("fn f(x) { head(cons(x, nil)) }", "cons", "cons"),
            ("fn f(xs) { if is_empty(xs) { 0 } else { head(xs) } }", "is_empty", "[is_empty]"),
            ("fn f(x) { if is_empty(nil) { x } else { 0 } }", "nil", "nil"),
        ] {
            let src = format!("{f} fn ap(g, x) {{ g(x) }} let mut {name} = 5; {name} = {name} + 1; ap(f, {arg})");
            assert_eq!(run_lambda(&src), Value::Int(6), "{src}");
        }
    }

    /// An assignment no binding in the body resolves to (the checker refuses one) still makes a
    /// closure's read of the name a refusal, not a read of the prelude function `resolve` finds.
    #[test]
    fn a_closure_reading_a_name_assigned_without_a_binding_declines() {
        let core = core_of(&format!("{AP}ap(|y| head(y), [1]); head = 5; 0"));
        let (node, what) = unsupported(&core);
        assert_eq!(what, "a closure or local function using the mutable variable `head` (v1 limitation)");
        assert_eq!(node, vars_named(&core, "head")[0]);
    }

    #[test]
    fn a_renamed_mutable_is_named_as_the_source_writes_it() {
        let core = core_of("let n = 3; let mut n = 0; n = 5; let g = |x| x + n; g(0)");
        let (node, what) = unsupported(&core);
        assert_eq!(what, "a closure or local function using the mutable variable `n` (v1 limitation)");
        assert_eq!(node, vars_named(&core, "n")[0]);

        let core = core_of("fn f(n) { let mut n = n; n = n + 1; let r = 1 + { n = 5; 0 }; r + n } f(1)");
        let (node, what) = unsupported(&core);
        assert_eq!(what, "the mutable variable `n` used inside a nested block (v1 limitation)");
        assert_eq!(node, assigns_to(&core, "n")[1], "the assignment inside the block");

        let (_, what) = unsupported(&core_of("let n = 1; let mut n = 0; n = 1; fn g(x) { x } n + { n = 5; 0 }"));
        assert_eq!(what, "unbound mutable `n`");
    }

    #[test]
    fn a_nested_block_using_an_outer_mutable_declines_at_the_first_mention() {
        let core = core_of("fn f(x) { x = x + 1; 1 + { let mut m = 0; m = x; m } } f(1)");
        let (node, what) = unsupported(&core);
        assert_eq!(what, "the mutable variable `x` used inside a nested block (v1 limitation)");
        assert_eq!(node, vars_named(&core, "x")[1], "the `x` in `m = x`, inside the block");
    }

    #[test]
    fn a_discarded_statement_that_assigns_is_lowered_and_declines_at_the_assignment() {
        let core = core_of("let mut n = 0; 1 + { n = n + 1; 0 }; n");
        let (node, what) = unsupported(&core);
        assert_eq!(what, "the mutable variable `n` used inside a nested block (v1 limitation)");
        assert_eq!(node, assigns_to(&core, "n")[0]);
    }

    /// A `fn` statement inside a block expression is reached through `lower_expr`, not a region
    /// body, so its continuation is not one `loses_the_store` judged: the nested-block check still
    /// refuses the assignment there, which would otherwise end with the block while `r + n` reads
    /// the outer slot.
    #[test]
    fn a_local_function_in_a_nested_block_before_an_outer_assignment_declines() {
        let core = core_of("fn f(n) { n = 1; let r = 1 + { fn h(y) { y } n = 5; 0 }; r + n } f(1)");
        let (node, what) = unsupported(&core);
        assert_eq!(what, "the mutable variable `n` used inside a nested block (v1 limitation)");
        assert_eq!(node, assigns_to(&core, "n")[1], "the assignment after the local function");

        let group = "fn a(y) { if y == 0 { 0 } else { b(y - 1) } } fn b(y) { if y == 0 { 1 } else { a(y - 1) } }";
        let core = core_of(&format!("fn f(n) {{ n = 1; let r = 1 + {{ {group} n = 5; 0 }}; r + n }} f(1)"));
        let (node, what) = unsupported(&core);
        assert_eq!(what, "the mutable variable `n` used inside a nested block (v1 limitation)");
        assert_eq!(node, assigns_to(&core, "n")[1], "the assignment after the group");
    }

    #[test]
    fn a_parameter_assigned_in_a_block_off_the_spine_declines_at_the_assignment() {
        let core = core_of("fn f(x) { let r = { x = x + 1; x }; r + x } f(1)");
        let (node, what) = unsupported(&core);
        assert_eq!(what, "the parameter `x` assigned inside a nested block (v1 limitation)");
        assert_eq!(node, assigns_to(&core, "x")[0]);
    }

    /// The `let mut n` shadows the function `n` its value calls, so it is renamed and the call
    /// still reaches the function.
    #[test]
    fn a_let_mut_shadowing_a_function_it_calls_is_renamed() {
        assert_eq!(run_lambda("fn n(x) { x + 1 } let mut n = n(5); n"), Value::Int(6));
    }

    /// A read of a prelude function before a region's `let mut` of its name reads the function: the
    /// `let mut` gets a slot of its own, as one that shadows a binding does.
    #[test]
    fn a_let_mut_named_like_a_prelude_function_is_renamed() {
        for (k, name) in [
            ("head([5])", "head"),
            ("head(tail([1, 5]))", "tail"),
            ("head(cons(5, nil))", "cons"),
            ("if is_empty([1]) { 0 } else { 5 }", "is_empty"),
            ("if is_empty(nil) { 5 } else { 0 }", "nil"),
            ("code(char(5))", "code"),
            ("code(char(5))", "char"),
            ("code(head(chars(string([char(5)]))))", "chars"),
            ("code(head(chars(string([char(5)]))))", "string"),
            ("nat(int(5))", "int"),
            ("nat(int(5))", "nat"),
        ] {
            let want = if k.starts_with("code(") || k.starts_with("nat(") { Value::Nat(10) } else { Value::Int(10) };
            let src = format!("let mut a = 1; a = 2; let k = {k}; let mut {name} = 3; {name} = {name} + a; k + {name}");
            assert_eq!(run_lambda(&src), want, "{src}");
        }
        let src = "fn f(n) { let mut a = 0; a = 1; let r = 1 + { let mut t = head([n]); t = t + 1; t }; let mut head = 2; head = head + a; r + head } f(1)";
        assert_eq!(run_lambda(src), Value::Int(6), "the block's `head` is the prelude's, not the outer slot");
    }

    #[test]
    fn only_a_shadowing_let_mut_is_renamed() {
        let core = core_of("let mut n = 0; n = n + 1; fn f(x) { let mut m = x; m = m + 1; m } f(n)");
        assert!(rename_shadowing_let_muts(&core).is_none(), "nothing shadows, so nothing is renamed");

        let core = core_of("fn f(n) { let mut n = n; n } f(3)");
        let renamed = rename_shadowing_let_muts(&core).expect("the `let mut n` shadows the parameter");
        let Some(&id) = ids_where(&core, &|c| matches!(c, Core::Let { mutable: true, .. })).first() else {
            panic!("expected a `let mut`")
        };
        let to = format!("n${id}");
        assert_eq!(vars_named(&renamed, "n").len(), 1, "the parameter read in the value keeps its name");
        assert_eq!(vars_named(&renamed, &to).len(), 1, "the tail reads the renamed slot");
        assert_eq!(source_name(&to), "n");
        assert_eq!(source_name("$for12"), "$for12");
        assert_eq!(run_lambda("fn f(n) { let mut n = n; n } f(3)"), Value::Int(3));
    }
}
