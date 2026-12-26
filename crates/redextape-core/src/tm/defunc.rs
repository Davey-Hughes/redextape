//! Core -> Core defunctionalization: rewrite higher-order Core into the first-order subset
//! `lower_rxm`/`lower_tm`/`decode` handle, or `LowerError::Unsupported`.
//!
//! A function or lambda *used as a value* (occurring anywhere other than as the immediate callee of
//! an `Apply`) becomes a closure `cons(tag, env)` on the HEAP; an `Apply` of a value becomes a call
//! to a generated per-arity `applyN` dispatcher that inlines the target bodies as its arms. The
//! output BINDERS are emitted in dependency order (callees outer of callers); a mutually recursive
//! `LetRecGroup` is ONE binder, so calls among its own members need no ordering at all — the
//! reference and `lower_rxm` both bind every name in a group before evaluating any of its values. A
//! cycle between two *distinct* binders is emitted the same way, as ONE group of its own (step 8).
//!
//! **Immutable environment capture**: an anonymous `Lambda` used as a value (e.g. as an `Apply`
//! argument) captures its free immutable variables **by value** — the closure env carries the
//! captured *values*, built at the creation site, and the dispatcher arm unpacks them from the env
//! before binding params. Capture-by-value is exact for immutables (they never change).
//!
//! **Mutable environment capture by boxing**: a `let mut` (or any assigned name) that some lambda
//! captures is BOXED — its binding becomes an immutable handle `let $boxh{k} = $box(v)`, every read
//! `$box_get($boxh{k})`, every write `$box_set($boxh{k}, v)`, and a capturing closure carries the
//! *handle* (an immutable, so no closure ever captures a mutable). Capturing the handle by value is
//! exactly by-reference capture of the shared cell, matching the reference. A mutable NO lambda
//! captures is left byte-for-byte unchanged (purely-imperative loop counters never box).
//!
//! **The root spine**: a top-level `fn` may come after statements, an `assert` or a fault test, so the
//! root is read as a spine, from the program's top down through `let` and `fn` bodies, a `Seq`'s second
//! part, and the one branch of an `if` that goes on when the other ends in a fault. Every `fn` on the
//! spine is a root function and is hoisted; one anywhere else (a loop, a block, an ordinary `if` branch,
//! a lambda, a body) is nested.
//!
//! **Nested functions are lifted**: a nested function becomes a top-level one that takes the values it
//! reads from its own scope (a parameter or `let` around it, also one a function it calls reads) as
//! *extras*, extra parameters after its own, in name order. Every direct call passes them, and a use as
//! a value carries them in its closure env, as a lambda's captures are; a boxed mutable goes as its
//! handle, so a write through it reaches the cell the reference shares. A use where an extra's name means
//! another binding than the one the function read is `Unsupported` rather than passed the wrong value.
//! A lifted function that calls the function that defined it closes a cycle, which step 8 emits as
//! one group.
//!
//! **Root `let`s a function reads are lifted too**: the output binds every function outer of the root
//! `let`s, which it puts around main, so a root `fn` cannot read one from its scope. Instead it takes
//! each root `let` it reads (directly or through a function it calls) as an extra, exactly as a nested
//! function takes its enclosing `let`s, and a `let mut` one goes as its box handle. Step 0b first gives
//! each such `let` a spelling apart from every local of its name, so the extra reaches the binder the
//! reference reads.
//!
//! **Root names are resolved before they are flattened**: hoisting every top-level `fn` and keying
//! every later step on a bare name would let `map`'s call of the builtin `head` find a user `fn head`
//! defined after `map`, or two top-level `fn`s of one name in different runs collide. So the first
//! step (`rename_root_shadows`) gives each root binder of a name that means two or more things its
//! own spelling, `head$1`, `head$2`, and points every reference at the binder the reference's scope
//! gives it; the builtin keeps its name. Nested functions count as root binders here, since they are
//! lifted, and one whose name a parameter or a `let` also binds is spelled apart from it. A program
//! that shadows nothing at the root passes this step unchanged. This is the shared layer under every
//! front-end, so a front-end's builtins belong in `prelude::BUILTIN_NAMES`, where this step reads them.
//!
//! `Unsupported` (never a silent miscompile): a builtin used as a bare value, and a function used where
//! one of its extras is rebound.
//!
//! **Cycles between binders**: the emitted BINDER graph (kept `fn`s and `$applyN` dispatchers, with an
//! edge for every call and every dispatcher arm) can have a cycle between two distinct binders, and step
//! 8 finds each one as a strongly connected component (`scc_order`), which step 9 emits as ONE
//! `LetRecGroup` with a binder of its own. A function both called-by-name and used-as-a-value (see
//! `Emitted`'s doc comment for how it is emitted without duplicating any id) closes one whenever the
//! graph returns to its OWN dispatcher, however it gets there: not only when its body applies a value at
//! its own arity, or calls another kept `fn` whose body does, since the cycle can also leave through one
//! dispatcher and re-enter through ANOTHER, of a different arity, reachable through other kept `fn`s
//! along the way. Direct (own arity, own body): `fn inc(x) { x + 1 } fn t(g) { g(3) } fn ap(h, y) {
//! h(y) } t(inc) + ap(t, inc)` — `t` is BOTH (`t(inc)` calls it by name, `ap(t, inc)` uses it as a
//! value), and `t`'s own body `g(3)` applies `g` (on the dispatched path, `t` itself) at `t`'s own
//! arity, closing `$apply1 -> t -> $apply1` through `t`'s own forwarding arm. Own arity, via another
//! kept `fn`: `fn ap(g, y) { g(y) } fn f(x) { x + 1 } fn q(z) { ap(f, z) } q(1) + ap(q, 2)` closes
//! `$apply1 -> q -> ap -> $apply1` one hop further out. Through two dispatchers: `fn add(a, b) { a + b }
//! fn inc(x) { x + 1 } fn f(g) { g(1, 2) } fn h(p, q) { p(q) } fn ap1(k, x) { k(x) } fn ap2(k, a, b) {
//! k(a, b) } f(add) + h(inc, 5) + ap1(f, add) + ap2(h, inc, 5)` closes `$apply1 -> f -> $apply2 -> h ->
//! $apply1`, though `f`'s body applies at arity 2 and calls no kept `fn`. `scc_order` walks the actual
//! graph, so it finds all three without testing for any named shape. A `map` whose callback is itself a
//! `map` (`$list_map -> $apply1 -> $list_map`) is the same: one group.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::core::{BinOp, Core, NodeGen, NodeId};
use crate::diagnostic::source_name;
use crate::tm::lower_rxm::LowerError;

/// Bounds every recursive tree-walk in this module (`RootNames::walk`, `collect_lifted`, `ExtrasWalk::walk`,
/// `analyze`, `free_vars`/`fv_into`, `Rewriter::rewrite`/`rewrite_apply`/`rewrite_lambda_value`, `collect_calls`)
/// so `defunc` is TOTAL -- `LowerError::TooDeep`, never a native stack overflow -- on any Core, incl. a deep
/// FIRST-order Core (that `run_tm_fitted` does not even route here, see `tm.rs::lower_program_mapped`) and a
/// deep HIGHER-order one (which it does).
///
/// Rather than thread a live counter through every one of those functions, `defunc` measures the
/// input's nesting depth ONCE, ITERATIVELY (`too_deep_node`, an explicit worklist -- no native
/// recursion, mirroring the `Drop` impl in `core.rs` and this module's own `max_id`), before any
/// recursive pass runs. `RootNames::walk`/`analyze`/`free_vars`/`Rewriter::rewrite`/`peel` recurse only on
/// `core`, its sub-trees or a copy of its shape, so bounding `core`'s height bounds them too; `collect_calls`
/// walks the *rewritten* output instead (structurally close to the input, plus a small constant), so it
/// additionally carries its own depth counter as defense-in-depth (cheap to add).
///
/// Same bound as `lower_rxm::MAX_LOWER_DEPTH` (580): both are tuned against the same 8 MiB production
/// stack, and `defunc`'s frames are not meaningfully fatter than `lower_into`'s, so reusing the
/// measured ~2x-margin bound is conservative rather than a guess. See `lower_rxm`'s doc comment for why
/// this must NOT be tuned against a smaller test thread.
const MAX_DEFUNC_DEPTH: u32 = 580;
// `LowerError::TooDeep`'s sentence names one limit, `MAX_LOWER_DEPTH`'s, for both guards. It counts the program's
// nesting, which is what `too_deep_node` measures; `collect_calls`' counter stands behind that check.
const _: () = assert!(MAX_DEFUNC_DEPTH == crate::tm::lower_rxm::MAX_LOWER_DEPTH);

/// Prelude functions that are always applied directly (never used as a bare value). The `$box*`
/// trio joins them so `is_builtin_fn` keeps them as static direct-call callees — the
/// boxing rewrite emits `$box`/`$box_get`/`$box_set` applications, never a bare value-use of them.
/// `$cons`/`$head`/`$tail` join them because desugar calls them for tuples and projections, and
/// `$is_empty` with `$head`/`$tail` for its `==`/`!=` helpers, in programs that reach here
/// (`dollar_aliases_stay_direct_calls`); the four conversions' aliases for the standard library's
/// `String` and `Nat` methods.
const BUILTIN_FNS: [&str; 23] = [
    "cons",
    "head",
    "tail",
    "is_empty",
    "$box",
    "$box_get",
    "$box_set",
    "chars",
    "string",
    "code",
    "char",
    "int",
    "nat",
    "$cons",
    "$head",
    "$tail",
    "$is_empty",
    "$chars",
    "$string",
    "$code",
    "$char",
    "$int",
    "$nat",
];

fn is_builtin_fn(name: &str) -> bool {
    BUILTIN_FNS.contains(&name)
}

/// The node generator this pass mints synthetic ids from: a `core::NodeGen` that also RECORDS every
/// id it hands out. Everything `defunc` builds takes its id either from the input node it rewrites
/// (carried through, keeping the user's construct identifiable downstream) or from here — so
/// `minted` is exactly the set of output nodes with no source analogue, which is what
/// `defunc_mapped` returns.
///
/// Wrapping `NodeGen` rather than teaching `core::NodeGen` to record keeps the bookkeeping where the
/// need is: `desugar`'s generator (the other user) mints ids for a tree whose nodes ARE the source,
/// so a `minted` set there would be pure overhead, and `core`'s public API does not grow a field
/// only one pass reads.
struct SynthGen {
    inner: NodeGen,
    /// Every id this generator minted — i.e. every node in the output with no source analogue.
    /// Returned by `defunc_mapped` so the survey can bucket closure scaffolding separately from the
    /// constructs the user actually wrote.
    minted: BTreeSet<NodeId>,
}

impl SynthGen {
    /// A generator whose first `fresh()` returns `next` — seed it past the input's max id so a
    /// synthetic node can never collide with (and be mistaken for) a source one.
    fn seeded(next: NodeId) -> Self {
        SynthGen { inner: NodeGen::seeded(next), minted: BTreeSet::new() }
    }

    fn fresh(&mut self) -> NodeId {
        let id = self.inner.fresh();
        self.minted.insert(id);
        id
    }
}

/// Which source binder a peeled function came from — and therefore which node re-emits it, and with
/// which id. A KEPT (name-called) function is re-emitted as exactly the `fn` it was, so it carries
/// the source id rather than a fresh one: `lower_rxm` bills a function's prologue (one `Mov` per
/// parameter) and its `Ret` to the binder node, and those run on EVERY call, so minting here would
/// report a user function's whole per-call frame cost as defunctionalization scaffolding. A function in a
/// cycle between binders is the exception: `emit_cycle` binds it in a group with a minted id, so its frame
/// cost bills as scaffolding.
#[derive(Clone, Copy, Debug)]
enum Origin {
    /// A standalone `fn`: the peeled `LetRec`'s own id, re-emitted as its own `LetRec`.
    Solo(NodeId),
    /// One member of a mutually recursive `LetRecGroup`: the GROUP node's own id. Every surviving
    /// member of that group shares this id and they are re-emitted together, by the one binder that
    /// carries it — so no output node id is duplicated (see `Emitted`) and the members stay
    /// simultaneously bound, which is the whole point of the group.
    Group(NodeId),
}

impl Origin {
    /// The id of the binder node this function came from.
    fn id(self) -> NodeId {
        match self {
            Origin::Solo(id) | Origin::Group(id) => id,
        }
    }
}

/// A peeled top-level `fn name(params) { body }` — a `LetRec` whose value is a `Lambda`, or one
/// member of a `LetRecGroup` (whose values are all `Lambda`s) — or a nested one, lifted to the top
/// level by step 1c.
struct Func<'a> {
    /// The binder this `fn` was peeled from, carrying its id (see `Origin`).
    origin: Origin,
    /// The peeled `Lambda`'s own id — a member's own, never the group's, so each member keeps its
    /// identity in the source map. A VALUE-used function is dropped (inlined into a dispatcher arm),
    /// so its ids simply do not appear in the output.
    lambda_id: NodeId,
    name: String,
    params: Vec<String>,
    /// The values a function reads from the scope it was defined in (see `lift_extras`), in name
    /// order: passed after `params` on a direct call and carried in the closure env of a value. A
    /// nested function's are its enclosing parameters and `let`s; a root function's, the root `let`s
    /// it reads, since those are bound around main, inner of every function. Each includes those of
    /// the functions it calls or uses as values.
    extras: Vec<String>,
    body: &'a Core,
}

/// A function to emit as a `LetRec { name, Lambda(params, body) }` in the output.
///
/// WHY NO INPUT ID CAN BE CARRIED BY TWO OUTPUT NODES (the invariant the step survey rests on —
/// attributing a step to an id only means something if that id names ONE node, and this pass INLINES
/// bodies, so duplication is a live hazard rather than a theoretical one). Nothing structurally
/// forbids it; it is emergent, from three separate properties, and a future change to ANY of them
/// reintroduces the hazard:
///   1. `peel`, `hoist_spine` (from `peel`'s split) and `collect_lifted` PARTITION the input — every node lands in
///      exactly one of the prelude `let` VALUES, the `fn` BODIES (lifted ones too), or main, so each reaches
///      `Rewriter::rewrite` at most once. (The binder nodes are in none of the three: they are not rewritten at all,
///      but re-emitted from the ids recorded in `Func`/`LetBinding`, once each.)
///   2. `dispatcher` consumes each arm with `arms.remove(name)`, so an inlined body is emitted once.
///   3. The forwarding arm for a function both called-by-name AND used-as-a-value HOLDS ONE
///      `Apply` node (`f($a1..$aN)`), never a copy of the body: the function itself is emitted ONCE,
///      as a kept `fn`, and the dispatcher arm just calls it. Duplicating the body — the
///      obvious alternative, which buys one fewer frame on the dispatched path — would put every id
///      inside it on two nodes, silently doubling the cost billed to the user's arithmetic, so a
///      future change that prefers duplication MUST re-id one of the copies.
///
/// `no_output_node_id_is_duplicated` fails loudly if any of the three stops holding.
///
/// A binding group is the one case where several `Emitted`s share a source id (their `Origin::Group`
/// id) — and it is not an exception to the invariant, because they are re-emitted by ONE
/// `LetRecGroup` node carrying that id once. Their `Lambda` ids stay one per member.
struct Emitted {
    name: String,
    params: Vec<String>,
    body: Core,
    /// The source binder and this function's own `Lambda` id when it IS a user `fn` carried through
    /// (a kept function, see `Func`); `None` for a generated `$applyN` dispatcher, which has no
    /// source analogue at all and takes fresh ids.
    src: Option<(Origin, NodeId)>,
}

impl Emitted {
    /// The output binder that will bind this function (see `Unit`).
    fn unit(&self) -> Unit {
        match self.src {
            Some((Origin::Group(id), _)) => Unit::Group(id),
            _ => Unit::Solo(self.name.clone()),
        }
    }
}

/// One OUTPUT BINDER: a lone function's own `LetRec`, or the whole `LetRecGroup` a peeled group is
/// re-emitted as (keyed by the source group node's id).
///
/// `scc_order` orders UNITS, not names, and that is the only shape that can be right: a group's
/// members call one another, so ordering them individually would find a cycle for exactly the
/// construct the group exists to express — and there is nothing to order between them anyway, since
/// ONE binder binds them all simultaneously. Edges within a unit are dropped for the same reason
/// self-edges are: the binder binds every one of its names before any of its values is evaluated.
/// Edges in and out of the group are kept, so a cycle through a group (a dispatcher arm that calls a
/// member while a member calls that dispatcher) is one component, emitted as one larger group.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Unit {
    Solo(String),
    Group(NodeId),
}

impl Unit {
    /// How this unit is named in an `Unsupported` message.
    fn label(&self) -> String {
        match self {
            Unit::Solo(name) => format!("`{name}`"),
            Unit::Group(id) => format!("the binding group at node {id}"),
        }
    }
}

/// A peeled top-level `let name = value` value-binding sitting in the prelude chain (interleaved with
/// the `fn` definitions). Re-emitted AROUND the rewritten main expression (inner of the hoisted
/// functions); captured immutables are read from here at the closure-creation site.
struct LetBinding<'a> {
    id: NodeId,
    name: String,
    mutable: bool,
    value: &'a Core,
}

/// A dispatcher arm: the (inlined) body of a value-used function or an anonymous value-lambda, plus
/// the names it needs bound around that body — captured free variables (unpacked from the closure env)
/// and its own parameters (bound to the dispatcher's `$a_i` inputs).
struct ArmData {
    params: Vec<String>,
    captures: Vec<String>,
    body: Core,
}

/// An anonymous `Lambda` used as a value, discovered and tagged lazily during the rewrite (unlike a
/// named function, which is classified up front). Its body is inlined as a dispatcher arm; its
/// captured immutables are read at the creation site into the closure env.
struct AnonClosure {
    name: String,
    arity: usize,
    tag: u64,
    params: Vec<String>,
    captures: Vec<String>,
    body: Core,
}

/// Rewrite higher-order `core` into first-order Core (or `Unsupported` for a construct this pass does
/// not handle), returning the rewritten tree AND the set of ids that have no source analogue —
/// closure-dispatch scaffolding (`$applyN` dispatchers and their tag tests, the `cons(tag, env)`
/// closure representation, the `$box*` cells). Nodes carried through from the input keep their ids, so
/// the step survey can distinguish what the user wrote from what defunctionalization added.
///
/// The invariant the survey needs is one-directional and holds exactly: every id in the output is
/// either an input id or in the returned set. The set is a slight SUPERSET in one benign direction —
/// the unique-name counter for anonymous lambdas (`$lam{k}`) draws from the same generator, so a
/// handful of returned ids label no node at all. A bucket that collects zero steps costs nothing;
/// the reverse (an output node in neither set) is what would silently misattribute cost.
///
/// # Errors
///
/// `Err(LowerError::TooDeep)` if `core`'s nesting exceeds `MAX_DEFUNC_DEPTH`, checked iteratively
/// before any recursive pass runs (see that constant's doc) — the caller's only recourse is a
/// shallower program. `Err(LowerError::Unsupported)` for every higher-order construct this pass
/// cannot rewrite: a builtin used as a bare value, a function used where one of its extras is
/// rebound (step 1c, see `lift_extras`), or a boxed mutable that collides with a parameter or
/// function name (the box-handle guard). A cyclic higher-order call graph among the emitted binders
/// is not one: step 8's `scc_order` finds each cycle and step 9 emits it as one group (see the
/// module doc for the shapes a cycle takes). Each `Unsupported` names the offending
/// construct; the caller's only recourse is rewriting the source to avoid it.
///
/// `clippy::too_many_lines`: this is ONE coherent, numbered pass (steps 0-9 in the comments below),
/// each step consuming state built by the last — `g`, `tags`, `kept`, `arms`, `emitted` thread through
/// the whole function. Splitting it into helpers would mean passing that accumulating state through
/// new function boundaries for no gain in clarity; the length comes from the number of steps
/// defunctionalization has, not from any one step doing too much.
#[allow(clippy::too_many_lines)]
pub fn defunc_mapped(core: &Core) -> Result<(Core, BTreeSet<NodeId>), LowerError> {
    // 0. Total-by-construction: measure `core`'s nesting depth iteratively (no native recursion) and
    // reject as `TooDeep` BEFORE any recursive pass runs. See `MAX_DEFUNC_DEPTH`'s doc comment.
    if let Some(node) = too_deep_node(core) {
        return Err(LowerError::TooDeep { node });
    }

    // 0b. Resolve the root's names before anything flattens them: each later step keys on a bare name,
    // so a name with two meanings at the root gets one spelling per meaning first (see
    // `rename_root_shadows`). Node ids do not change, so the seed below is the same either way.
    let renamed = rename_root_shadows(core);
    let core = renamed.as_ref().unwrap_or(core);

    let mut g = SynthGen::seeded(max_id(core).saturating_add(1));

    // 1. Peel the outer prelude: leading `let` value-bindings and `LetRec`-with-`Lambda` (`fn`) defs,
    // in whatever order they interleave. The first non-such node is the main tail expression.
    let (lets, mut funcs, main) = peel(core)?;

    // 1b. Hoist the root functions past that split: a `fn` after a statement or `assert` is a root
    // function as much as a leading one (see `Spine`). Its binder stays in the tail for steps 3 and 5d
    // to step over. The tail's `let`s are emitted where they stand.
    let spine = hoist_spine(main)?;
    funcs.extend(spine.funcs);

    // 1c. Lift every other function to the top level: a `fn` in a body, a loop, a block, an ordinary
    // `if` branch or a lambda. Its binder, like a past-split root binder, stays where it stood for
    // steps 3 and 5 to step over. Then give every function, root or lifted, the values it reads from
    // its own scope as extra parameters (`lift_extras`), so it no longer needs that scope: a nested
    // one's enclosing parameters and `let`s, and any function's root `let`s, which are emitted around
    // main and so inner of every function binder. Step 0b has spelled each function apart from every
    // other binder and every local, and each root `let` a function reads apart from every local, so a
    // name means one binding wherever it is read.
    let root_ids: BTreeSet<NodeId> = funcs.iter().map(|f| f.origin.id()).collect();
    let mut lifted = Vec::new();
    collect_lifted(core, &root_ids, &mut lifted)?;
    let mut skipped = spine.binders.clone();
    skipped.extend(lifted.iter().map(|f| f.origin.id()));
    let nested_names: BTreeSet<String> = lifted.iter().map(|f| f.name.clone()).collect();
    funcs.extend(lifted);
    let (all_extras, rebound_uses) = lift_extras(core, &funcs, &root_ids);
    for (f, extras) in funcs.iter_mut().zip(all_extras) {
        f.extras = extras;
    }
    let extras: BTreeMap<String, Vec<String>> =
        funcs.iter().filter(|f| !f.extras.is_empty()).map(|f| (f.name.clone(), f.extras.clone())).collect();
    // Only a nested function or a function with extras needs step 3's reachability walk; every other
    // program is classified by `analyze` over each body, which fixes its tags and emitted functions.
    let has_lifted = !nested_names.is_empty() || !extras.is_empty();
    let func_names: BTreeSet<String> = funcs.iter().map(|f| f.name.clone()).collect();
    let let_names: BTreeSet<String> = lets.iter().map(|l| l.name.clone()).collect();

    // Names bound `let mut` or `Assign`ed anywhere in the program. A mutable that some lambda
    // captures must be BOXED: the closure captures a shared mutable cell by reference,
    // matching the reference's by-reference capture.
    let mutable_names = collect_mutable_names(core);

    // `boxed_names` = the mutables that some lambda captures = mutable_names ∩ (⋃ over
    // every `Lambda` node of free_vars(body) \ params). A mutable NO lambda captures is left
    // untouched (purely-imperative mutables — loop counters — stay byte-for-byte unchanged). Each
    // boxed name gets a stable, uncollidable handle `$boxh{k}` ($-prefixed so no user identifier can
    // collide), so every site for the same mutable resolves to the same handle. Computed once, up
    // front, before any recursive rewrite pass runs.
    let captured_by_lambda = lambda_captured_names(core);
    let boxed_names: BTreeSet<String> = mutable_names.intersection(&captured_by_lambda).cloned().collect();

    // Only `let` bindings are boxed. `locals` records names, not binder kinds, so a parameter
    // that reuses a boxed name would make the rewriter read an unbound handle. Conservatively
    // exclude clashes with either non-`let` binder kind (parameters and functions, lifted ones
    // included).
    // Inner `let`s that shadow a boxed name still box consistently.
    if !boxed_names.is_empty() {
        let mut clashers = param_names(core);
        clashers.extend(func_names.iter().cloned());
        if let Some(clash) = boxed_names.intersection(&clashers).next() {
            return Err(LowerError::Unsupported {
                node: core.id(),
                what: format!("boxed mutable `{clash}` is also used as a parameter or function name"),
            });
        }
    }

    let mut box_handle: BTreeMap<String, String> = BTreeMap::new();
    for (k, n) in boxed_names.iter().enumerate() {
        box_handle.insert(n.clone(), format!("$boxh{k}"));
    }

    // 2. (No step: the hoisted functions are emitted OUTER of the `let` bindings, which wrap only
    // main, so a function that reads a root `let` takes it as an extra, from step 1c, rather than read
    // it out of scope.)

    // 3. Classify each named function: is it used as a value or called by name?
    let mut value_used = BTreeSet::new();
    let mut name_called = BTreeSet::new();
    analyze(main, &func_names, &skipped, &let_names, &mut value_used, &mut name_called);
    for l in &lets {
        analyze(l.value, &func_names, &skipped, &BTreeSet::new(), &mut value_used, &mut name_called);
    }
    if has_lifted {
        classify_reachable(&funcs, &func_names, &skipped, &mut value_used, &mut name_called);
    } else {
        // Preserve the emitted functions and tags for programs that do not need lifting.
        for f in &funcs {
            let locals = f.params.iter().cloned().collect();
            analyze(f.body, &func_names, &skipped, &locals, &mut value_used, &mut name_called);
        }
    }

    // KEPT = called by name (stays a named subroutine). VALUE = used as a value (tagged, reachable
    // through a dispatcher). BOTH is both at once: a named subroutine that ALSO has a dispatcher arm,
    // and the arm FORWARDS to the subroutine rather than duplicating its body (see step 5c and
    // `Emitted`'s doc comment). Neither is dead (dropped).
    let mut kept: Vec<&Func> = Vec::new();
    let mut value_funcs: Vec<&Func> = Vec::new();
    for f in &funcs {
        let vu = value_used.contains(&f.name);
        let nc = name_called.contains(&f.name);
        match (vu, nc) {
            (true, true) => {
                kept.push(f);
                value_funcs.push(f);
            }
            (true, false) => value_funcs.push(f),
            (false, true) => kept.push(f),
            (false, false) => {} // dead: drop it
        }
    }

    // 4. Assign a tag to each value-used function, grouped by arity (the dispatcher is per-arity).
    let mut tags: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_arity: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for f in &value_funcs {
        let slot = by_arity.entry(f.params.len()).or_default();
        tags.insert(f.name.clone(), slot.len() as u64);
        slot.push(f.name.clone());
    }
    let kept_names: BTreeSet<String> = kept.iter().map(|f| f.name.clone()).collect();

    // 5. Rewrite every body: value-uses -> `cons(tag, env)`, value-applies -> `applyN`; anonymous
    // value-lambdas are tagged lazily and their captures recorded (continuing the per-arity tag count).
    let next_tag = by_arity.iter().map(|(&a, v)| (a, v.len() as u64)).collect();
    let mut rw = Rewriter {
        g: &mut g,
        tags: &tags,
        kept: &kept_names,
        hoisted: &skipped,
        extras: &extras,
        nested: &nested_names,
        rebound_uses: &rebound_uses,
        mutable_names: &mutable_names,
        box_handle: &box_handle,
        arities_used: BTreeSet::new(),
        next_tag,
        anon: Vec::new(),
    };

    // 5a. Prelude `let` values (each in the scope of the lets that precede it).
    let mut seen_lets: BTreeSet<String> = BTreeSet::new();
    let mut let_values_rw: Vec<Core> = Vec::with_capacity(lets.len());
    for l in &lets {
        let v = rw.rewrite(l.value, &seen_lets)?;
        let_values_rw.push(v);
        seen_lets.insert(l.name.clone());
    }

    // 5b. Kept functions keep their binding — and their identity: re-emitted from the source `fn`'s
    // own binder and `Lambda` ids (see `Func`), since this IS that function, only with its body
    // rewritten. A function's extras follow its own parameters, a boxed one as its handle, and
    // every direct call passes them in the same order (`rewrite_apply`).
    let mut emitted: Vec<Emitted> = Vec::new();
    for f in &kept {
        let mut params = f.params.clone();
        params.extend(f.extras.iter().map(|e| box_handle.get(e).unwrap_or(e).clone()));
        let locals: BTreeSet<String> = params.iter().cloned().collect();
        let body = rw.rewrite(f.body, &locals)?;
        emitted.push(Emitted { name: f.name.clone(), params, body, src: Some((f.origin, f.lambda_id)) });
    }

    // 5c. Value functions: rewrite each body into a dispatcher arm, binding the function's extras
    // (its captures) from the closure env.
    //
    // A BOTH function is the exception: it is ALSO `kept`, so its body is already emitted once as a
    // named subroutine (5b). Its arm FORWARDS to that subroutine — `f($a1, .., $aN)`, with NO param
    // bindings (an empty `ArmData.params` makes `dispatcher` emit none, so `$a_i` reaches the call
    // directly). Forwarding rather than duplicating is what keeps every input id labelling exactly ONE
    // output node; see `Emitted`'s doc comment. It costs one extra frame on the DISPATCHED path only —
    // the by-name path stays a direct call.
    let mut arms: BTreeMap<String, ArmData> = BTreeMap::new();
    for f in &value_funcs {
        // A function captures its extras: `rewrite_value_name` puts them in the closure env, and the
        // arm binds them from it (a boxed one as its handle), then its params, or passes them on after
        // `$a1, .., $aN` when it forwards, since the kept function reads them as parameters too.
        let captures: Vec<String> = f.extras.iter().map(|e| box_handle.get(e).unwrap_or(e).clone()).collect();
        if kept_names.contains(&f.name) {
            let callee = var(rw.g, &f.name);
            let mut args: Vec<Core> = (1..=f.params.len()).map(|i| var(rw.g, &format!("$a{i}"))).collect();
            args.extend(captures.iter().map(|c| var(rw.g, c)));
            let body = apply(rw.g, callee, args);
            arms.insert(f.name.clone(), ArmData { params: Vec::new(), captures, body });
            continue;
        }
        let locals: BTreeSet<String> = f.params.iter().chain(&captures).cloned().collect();
        let body = rw.rewrite(f.body, &locals)?;
        arms.insert(f.name.clone(), ArmData { params: f.params.clone(), captures, body });
    }

    // 5d. The main expression, in the scope of the prelude lets (so a lambda there can capture them).
    let main_rw = rw.rewrite(main, &let_names)?;

    // Extract what the rewrite accumulated, then release its borrows of `g`/`tags`.
    let arities_used = std::mem::take(&mut rw.arities_used);
    let anon = std::mem::take(&mut rw.anon);
    drop(rw);

    // 6. Fold the anonymous value-lambdas into the same per-arity tag space as the named value fns.
    for a in anon {
        tags.insert(a.name.clone(), a.tag);
        by_arity.entry(a.arity).or_default().push(a.name.clone());
        arms.insert(a.name.clone(), ArmData { params: a.params, captures: a.captures, body: a.body });
    }

    // 7. Generate one `applyN` dispatcher per arity that is actually applied.
    for &arity in &arities_used {
        let empty = Vec::new();
        let group = by_arity.get(&arity).unwrap_or(&empty);
        let (params, body) = dispatcher(&mut g, arity, group, &tags, &mut arms)?;
        // Pure scaffolding: a dispatcher exists only because closures do — no source `fn` corresponds
        // to it, so its `LetRec`/`Lambda` are minted (`src: None`).
        emitted.push(Emitted { name: dispatcher_name(arity), params, body, src: None });
    }

    // 8. Emit in dependency order (callees outer of callers), one BINDER at a time — a lone function
    // or a whole binding group (see `Unit`); the units of a cycle between binders share one binder.
    let order = scc_order(&emitted)?;

    // 9. Assemble: the function binders wrap the prelude `let`s, which wrap the rewritten main. Each
    // unit's members in `emitted` order, which for a group is source order.
    let mut members: BTreeMap<Unit, Vec<String>> = BTreeMap::new();
    let mut by_name: BTreeMap<String, Emitted> = BTreeMap::new();
    let mut position: BTreeMap<String, usize> = BTreeMap::new();
    for (i, e) in emitted.into_iter().enumerate() {
        members.entry(e.unit()).or_default().push(e.name.clone());
        position.insert(e.name.clone(), i);
        by_name.insert(e.name.clone(), e);
    }
    let mut acc = main_rw;
    // Prelude lets AROUND main: first let outermost of the let-group (so a later let's value can see
    // an earlier one). Innermost-first here means iterating in reverse.
    let mut let_pairs: Vec<(&LetBinding, Core)> = lets.iter().zip(let_values_rw).collect();
    while let Some((l, v)) = let_pairs.pop() {
        // A boxed prelude mutable is re-emitted as an immutable box-handle binding
        // `let $boxh(n) = $box(value)`, so the closure built at a later let's site captures the box.
        if let Some(h) = box_handle.get(&l.name) {
            let boxed_val = box1(&mut g, v);
            acc = Core::Let {
                id: l.id,
                name: h.clone(),
                mutable: false,
                value: Box::new(boxed_val),
                body: Box::new(acc),
            };
        } else {
            acc = Core::Let {
                id: l.id,
                name: l.name.clone(),
                mutable: l.mutable,
                value: Box::new(v),
                body: Box::new(acc),
            };
        }
    }
    // Function chain OUTERMOST (outermost = `order[0]`).
    for scc in order.iter().rev() {
        let [unit] = scc.as_slice() else {
            acc = emit_cycle(&mut g, scc, &mut members, &mut by_name, &position, acc, main)?;
            continue;
        };
        // Defensive: `order` partitions the units of `emitted` (`scc_order` over exactly them), so
        // every unit has members. Degrade an internal-invariant violation to `Unsupported` rather than
        // `expect`/panic — `defunc`/`run_tm_fitted` must stay total on ANY input.
        let Some(names) = members.remove(unit) else {
            return Err(LowerError::Unsupported {
                node: main.id(),
                what: format!("ordered unit {} was emitted", unit.label()),
            });
        };
        // Each member as a `(name, Lambda)` binding, and the id for the binder around them: the source
        // `LetRec`'s / `LetRecGroup`'s own, or a fresh one for a dispatcher (which has no source
        // analogue). A carried-through user `fn` likewise keeps its own `Lambda` id. None can collide:
        // the source ids belong to a peeled node that appears nowhere else in the output, and `g` is
        // seeded past every input id. ONE node ends up carrying the binder id, however many members
        // the unit has — a group's shared `Origin::Group` id is spent exactly once, here.
        let mut binder_id: Option<NodeId> = match unit {
            Unit::Group(id) => Some(*id),
            // A lone unit whose one member carries no source origin is a generated dispatcher, which
            // mints BOTH of its ids here. Mint the binder's now, BEFORE the member loop mints the
            // lambda's — this loop is the only place either is minted.
            Unit::Solo(name) => match by_name.get(name) {
                Some(e) if e.src.is_none() => Some(g.fresh()),
                _ => None,
            },
        };
        let mut bindings: Vec<(String, Core)> = Vec::with_capacity(names.len());
        for name in &names {
            // Unreachable from source: two emitted functions of one name would be two root `fn`s of
            // one name, which step 0b spells apart. Kept for hand-built Core, which can still name a
            // `fn` like a dispatcher.
            let Some(Emitted { params, body, src, .. }) = by_name.remove(name) else {
                return Err(LowerError::Unsupported {
                    node: main.id(),
                    what: format!("ordered name `{name}` was emitted"),
                });
            };
            let lambda_id = match src {
                Some((Origin::Solo(letrec_id), lam_id)) => {
                    binder_id = Some(letrec_id);
                    lam_id
                }
                Some((Origin::Group(_), lam_id)) => lam_id,
                None => g.fresh(),
            };
            bindings.push((name.clone(), Core::Lambda(lambda_id, params.into(), Arc::new(body))));
        }
        let binder_id = match binder_id {
            Some(id) => id,
            None => g.fresh(),
        };
        acc = match bindings.len() {
            // Cannot happen (a unit exists only because a member was emitted into it); folding it
            // away keeps this total.
            0 => acc,
            // ONE member — a lone `fn`, or a group all but one of whose members were inlined into a
            // dispatcher arm. Either way `LetRec` already binds its own name in its own value, and
            // `LetRecGroup` is built only for a genuine group of two or more (see `Core::LetRecGroup`).
            1 => match bindings.pop() {
                Some((name, lam)) => Core::LetRec { id: binder_id, name, value: Box::new(lam), body: Box::new(acc) },
                None => acc, // unreachable: the length was just checked
            },
            _ => Core::LetRecGroup(binder_id, bindings, Box::new(acc)),
        };
    }
    Ok((acc, g.minted))
}

/// Defunctionalize `core`. Exactly `defunc_mapped` with the synthetic-id set discarded — ONE
/// implementation, so the two cannot drift.
///
/// # Errors
///
/// Exactly `defunc_mapped`'s — see that function's `# Errors` section.
pub fn defunc(core: &Core) -> Result<Core, LowerError> {
    defunc_mapped(core).map(|(c, _)| c)
}

// --- resolving the root's names before anything flattens them -----------------------------------

/// What a name means at one point of the program, as the reference's scope gives it. A name in no
/// scope at all is free: a builtin, if `BUILTIN_NAMES` lists it.
#[derive(Clone, Copy, Debug)]
enum Meaning {
    /// The binder at this index of `RootNames::binders`: a root binder, or a nested function, which
    /// step 1c lifts to the root. Counted from 0 in walk order.
    Binder(usize),
    /// A parameter, or a value binder below the root. Shadows as usual and is never renamed.
    Local,
}

/// The names in scope at one point of a walk, and what each means there.
type Scope = BTreeMap<String, Meaning>;

/// One resolver serves both of `rename_root_shadows`' walks, so the walk that counts meanings and the
/// walk that renames cannot disagree about what a name means.
#[derive(Default)]
struct RootNames {
    /// The new spelling of each root binder, by its index in spine order; a missing or `None` entry
    /// keeps the binder's own name. Empty in the counting walk.
    spelling: Vec<Option<String>>,
    /// Each root binder's and nested function's name, in walk order (its index here is its
    /// `Meaning::Binder` index).
    binders: Vec<String>,
    /// The builtins some reference resolves to: a free name that `BUILTIN_NAMES` lists.
    builtin_uses: BTreeSet<String>,
    /// The names of the nested functions among `binders`.
    nested: BTreeSet<String>,
    /// Every name a parameter or a value binder below the root binds.
    locals: BTreeSet<String>,
    /// The indices in `binders` of the root `let`s (never a `fn` or a group member).
    root_lets: BTreeSet<usize>,
    /// The root `let`s some root function reads, by name: a reference from inside a root `fn`'s value,
    /// nested `fn`s included, that resolves to a root `let`. Step 1c passes each one to the function as
    /// an extra, so it needs a spelling of its own wherever a local of its name could take its
    /// references. A `fn` nested in a root closure is left out: step 1c refuses its root `let` extra
    /// wherever that is rebound, so that `let` never needs a spelling of its own.
    captured_root_lets: BTreeSet<String>,
}

impl RootNames {
    /// The spelling root binder `index` gets in the output.
    fn spelled(&self, index: usize, name: &str) -> String {
        self.spelling.get(index).cloned().flatten().unwrap_or_else(|| name.to_string())
    }

    /// Bind `name` in `scope`: as the next root binder when `at_root`, otherwise as a local.
    fn bind(&mut self, name: &str, scope: &mut Scope, at_root: bool) -> String {
        if !at_root {
            self.locals.insert(name.to_string());
            scope.insert(name.to_string(), Meaning::Local);
            return name.to_string();
        }
        self.root_lets.insert(self.binders.len());
        self.bind_binder(name, scope)
    }

    /// Bind a function's `name` in `scope`: a root function's like any root binder, and a nested one's
    /// as a binder too, since lifting it to the root makes its name global.
    fn bind_fn(&mut self, name: &str, scope: &mut Scope, at_root: bool) -> String {
        if !at_root {
            self.nested.insert(name.to_string());
        }
        self.bind_binder(name, scope)
    }

    fn bind_binder(&mut self, name: &str, scope: &mut Scope) -> String {
        let index = self.binders.len();
        self.binders.push(name.to_string());
        scope.insert(name.to_string(), Meaning::Binder(index));
        self.spelled(index, name)
    }

    /// Resolve one reference (a `Var`, or an `Assign` target, which names the same binder a read
    /// would) and return its spelling in the output. `in_fn` is `walk`'s.
    fn reference(&mut self, name: &str, scope: &Scope, in_fn: bool) -> String {
        match scope.get(name) {
            Some(Meaning::Binder(index)) => {
                if in_fn && self.root_lets.contains(index) {
                    self.captured_root_lets.insert(name.to_string());
                }
                self.spelled(*index, name)
            }
            Some(Meaning::Local) => name.to_string(),
            None => {
                if crate::prelude::BUILTIN_NAMES.contains(&name) {
                    self.builtin_uses.insert(name.to_string());
                }
                name.to_string()
            }
        }
    }

    /// Rebuild `node` with every root binder and every reference to one respelled. `at_root` holds
    /// along the root spine exactly as `peel` and `hoist_spine` walk it (`spine_next`): through each
    /// binder's body, a `Seq`'s second part and the branch past a fault test, never into a value, a
    /// statement, a condition or a fault branch. A `fn` or group member off the spine is lifted (step 1c),
    /// so it is a binder too. A parameter or a `let` in a body or a statement is entered as `Local` so
    /// that it shadows a root binder of its name; an arm for a new kind of binder must enter its names too,
    /// or the references under it reach the root binder. Recursion is bounded as `analyze`'s is. `in_fn`
    /// holds inside a root `fn`'s value (see `captured_root_lets`); a lambda keeps it as is.
    fn walk(&mut self, node: &Core, scope: &Scope, at_root: bool, in_fn: bool) -> Core {
        match node {
            Core::Nat(id, n) => Core::Nat(*id, *n),
            Core::Int(id, n) => Core::Int(*id, *n),
            Core::Bool(id, b) => Core::Bool(*id, *b),
            Core::Unit(id) => Core::Unit(*id),
            Core::Fail(id, text) => Core::Fail(*id, text.clone()),
            // Only λ reads a `Demand`, so the strict program goes on without it.
            Core::Demand(_, _, inner) => self.walk(inner, scope, at_root, in_fn),
            Core::Var(id, name) => Core::Var(*id, self.reference(name, scope, in_fn)),
            Core::Assign(id, name, value) => {
                let name = self.reference(name, scope, in_fn);
                Core::Assign(*id, name, Box::new(self.walk(value, scope, false, in_fn)))
            }
            Core::BinOp(id, op, a, b) => Core::BinOp(
                *id,
                *op,
                Box::new(self.walk(a, scope, false, in_fn)),
                Box::new(self.walk(b, scope, false, in_fn)),
            ),
            // Past a fault test the root goes on in the branch that does not fault (`spine_next`).
            Core::If(id, c, t, e) => {
                let rest = if at_root { fault_free_branch(t, e) } else { None };
                Core::If(
                    *id,
                    Box::new(self.walk(c, scope, false, in_fn)),
                    Box::new(self.walk(t, scope, rest == Some(Branch::Then), in_fn)),
                    Box::new(self.walk(e, scope, rest == Some(Branch::Else), in_fn)),
                )
            }
            Core::Seq(id, a, b) => Core::Seq(
                *id,
                Box::new(self.walk(a, scope, false, in_fn)),
                Box::new(self.walk(b, scope, at_root, in_fn)),
            ),
            Core::While(id, c, b) => Core::While(
                *id,
                Box::new(self.walk(c, scope, false, in_fn)),
                Box::new(self.walk(b, scope, false, in_fn)),
            ),
            Core::Apply(id, callee, args) => {
                let callee = self.walk(callee, scope, false, in_fn);
                let args = args.iter().map(|a| self.walk(a, scope, false, in_fn)).collect();
                Core::Apply(*id, Box::new(callee), args)
            }
            Core::Lambda(id, params, body) => {
                let mut inner = scope.clone();
                for p in params.iter() {
                    self.locals.insert(p.clone());
                    inner.insert(p.clone(), Meaning::Local);
                }
                Core::Lambda(*id, params.clone(), Arc::new(self.walk(body, &inner, false, in_fn)))
            }
            // The value is evaluated before the name is bound, so it sees the enclosing scope only.
            Core::Let { id, name, mutable, value, body } => {
                let value = self.walk(value, scope, false, in_fn);
                let mut inner = scope.clone();
                let name = self.bind(name, &mut inner, at_root);
                Core::Let {
                    id: *id,
                    name,
                    mutable: *mutable,
                    value: Box::new(value),
                    body: Box::new(self.walk(body, &inner, at_root, in_fn)),
                }
            }
            // A `fn` sees itself; a group's members see one another. Both are bound before any value.
            Core::LetRec { id, name, value, body } => {
                let mut inner = scope.clone();
                let name = self.bind_fn(name, &mut inner, at_root);
                let value = self.walk(value, &inner, false, in_fn || at_root);
                Core::LetRec {
                    id: *id,
                    name,
                    value: Box::new(value),
                    body: Box::new(self.walk(body, &inner, at_root, in_fn)),
                }
            }
            Core::LetRecGroup(id, bindings, body) => {
                let mut inner = scope.clone();
                let names: Vec<String> =
                    bindings.iter().map(|(name, _)| self.bind_fn(name, &mut inner, at_root)).collect();
                let bindings = names
                    .into_iter()
                    .zip(bindings)
                    .map(|(name, (_, value))| (name, self.walk(value, &inner, false, in_fn || at_root)))
                    .collect();
                Core::LetRecGroup(*id, bindings, Box::new(self.walk(body, &inner, at_root, in_fn)))
            }
        }
    }
}

/// Give each root name that means two or more things one spelling per meaning, so the later steps, which key
/// on bare names, resolve names as the reference's scope does. A name's meanings are its root binders (the
/// root spine's `Let`, `LetRec` and `LetRecGroup` members, see `spine_next`), its nested functions, its builtin
/// when some reference calls it, and any local of a nested function's or a root-function-read root `let`'s name. Its
/// i-th binder in walk order (source order at the root: `typeck` refuses one name twice in a run, and `desugar`
/// reorders only within one) becomes `name$i` from 1, references follow, and the builtin keeps `name`. Locals
/// and node ids never change. `None` when no name has two meanings, so a program that shadows nothing passes as
/// it was. `name$i` collides with no source name (no `$`) and no scaffolding name (a leading `$`).
fn rename_root_shadows(core: &Core) -> Option<Core> {
    let mut counted = RootNames::default();
    counted.walk(core, &Scope::new(), true, false);
    let RootNames { binders, builtin_uses, nested, locals, captured_root_lets, .. } = counted;

    // `$`-named binders are desugar's (`$match{n}`, `$part{n}`, `$eq{n}`, `$for{n}`): no builtin has their names and no `fn`
    // reads one, so a rebinding down the root spine already means what the reference's scope gives it.
    let mut meanings: BTreeMap<&str, usize> = BTreeMap::new();
    for name in binders.iter().filter(|name| !name.starts_with('$')) {
        *meanings.entry(name).or_default() += 1;
    }
    for name in &builtin_uses {
        if let Some(count) = meanings.get_mut(name.as_str()) {
            *count += 1;
        }
    }
    // A nested function is lifted out of the scopes that hold it, so a parameter or a `let` below the
    // root that binds its name anywhere would take its references there: the function needs a spelling
    // of its own. So does a root `let` a function reads, which step 1c passes as an extra by its name.
    for name in nested.union(&captured_root_lets).filter(|name| locals.contains(*name)) {
        if let Some(count) = meanings.get_mut(name.as_str()) {
            *count += 1;
        }
    }

    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let spelling: Vec<Option<String>> = binders
        .iter()
        .map(|name| {
            if meanings.get(name.as_str()).copied().unwrap_or(0) < 2 {
                return None;
            }
            let nth = seen.entry(name).or_default();
            *nth += 1;
            Some(format!("{name}${nth}"))
        })
        .collect();
    if spelling.iter().all(Option::is_none) {
        return None;
    }
    let mut renamer = RootNames { spelling, ..RootNames::default() };
    Some(renamer.walk(core, &Scope::new(), true, false))
}

/// Peel the outermost prelude chain of `let name = value` value-bindings,
/// `LetRec { name, Lambda(params, body), .. }` (`fn`) definitions and `LetRecGroup` binding groups, in
/// whatever order they interleave; the first non-such node is the main tail expression. A `LetRec` (or
/// group member) whose value is not a `Lambda` is `Unsupported`.
///
/// A group contributes EVERY member as its own `Func` — they are ordinary top-level functions to the
/// rest of the pass (classified, rewritten and possibly inlined one by one); all that distinguishes
/// them is the `Origin::Group` that re-assembles the survivors under one binder at the end.
///
/// Flattening is sound only after `rename_root_shadows`, so that no root name means two things.
#[allow(clippy::type_complexity)]
fn peel(core: &Core) -> Result<(Vec<LetBinding<'_>>, Vec<Func<'_>>, &Core), LowerError> {
    let mut lets = Vec::new();
    let mut funcs = Vec::new();
    let mut cur = core;
    loop {
        match cur {
            Core::LetRec { body, .. } | Core::LetRecGroup(_, _, body) => {
                push_funcs(cur, &mut funcs)?;
                cur = body;
            }
            Core::Let { id, name, mutable, value, body } => {
                lets.push(LetBinding { id: *id, name: name.clone(), mutable: *mutable, value });
                cur = body;
            }
            _ => break,
        }
    }
    Ok((lets, funcs, cur))
}

/// The functions a `LetRec` or `LetRecGroup` binds, each a `Func` (see `peel`); any other node binds none.
fn push_funcs<'a>(node: &'a Core, funcs: &mut Vec<Func<'a>>) -> Result<(), LowerError> {
    match node {
        Core::LetRec { id, name, value, .. } => {
            let Core::Lambda(lam_id, params, lam_body) = value.as_ref() else {
                return Err(unsupported(node, "letrec value is not a function".to_string()));
            };
            funcs.push(Func {
                origin: Origin::Solo(*id),
                lambda_id: *lam_id,
                name: name.clone(),
                params: params.to_vec(),
                extras: Vec::new(),
                body: lam_body,
            });
        }
        Core::LetRecGroup(id, bindings, _) => {
            for (name, value) in bindings {
                // Every value must be a `Lambda` (`desugar` builds a group only out of `fn`s, but
                // `Core` is public and this must stay total either way) — same rejection as the
                // `LetRec` arm above, named per member.
                let Core::Lambda(lam_id, params, lam_body) = value else {
                    return Err(unsupported(value, format!("group binding `{name}` is not a function")));
                };
                funcs.push(Func {
                    origin: Origin::Group(*id),
                    lambda_id: *lam_id,
                    name: name.clone(),
                    params: params.to_vec(),
                    extras: Vec::new(),
                    body: lam_body,
                });
            }
        }
        _ => {}
    }
    Ok(())
}

/// What `hoist_spine` takes from `peel`'s main tail.
struct Spine<'a> {
    /// The root functions the tail binds, in spine order, each as `peel` would have peeled it.
    funcs: Vec<Func<'a>>,
    /// Their `LetRec` and `LetRecGroup` binders, which the tail's analysis and rewrite step over.
    binders: BTreeSet<NodeId>,
}

/// The root spine of `main`, the tail `peel` stops at, from its first node: every `LetRec` and group
/// member on it is a root function, hoisted as the leading ones are. Binding a function evaluates
/// nothing, so moving it out of a `Seq` or an `If` branch moves no effect, and the statements,
/// conditions and `let`s around it keep their order. Iterative (see `spine_next`).
fn hoist_spine(main: &Core) -> Result<Spine<'_>, LowerError> {
    let mut spine = Spine { funcs: Vec::new(), binders: BTreeSet::new() };
    let mut cur = Some(main);
    while let Some(node) = cur {
        if let Core::LetRec { id, .. } | Core::LetRecGroup(id, ..) = node {
            push_funcs(node, &mut spine.funcs)?;
            spine.binders.insert(*id);
        }
        cur = spine_next(node);
    }
    Ok(spine)
}

/// The node after `node` on the root spine, which runs through every binder's body, a `Seq`'s second
/// part, and the other branch of an `If` one of whose branches ends in a `Fail` (`assert`, or `if c {
/// panic(..) }`): what follows a statement or a fault test is still the program's own top level. A
/// condition, a statement and a fault branch are off the spine, and so is everything else.
fn spine_next(node: &Core) -> Option<&Core> {
    match node {
        Core::Let { body, .. } | Core::LetRec { body, .. } | Core::LetRecGroup(_, _, body) | Core::Seq(_, _, body) => {
            Some(body)
        }
        Core::If(_, _, t, e) => match fault_free_branch(t, e)? {
            Branch::Then => Some(t),
            Branch::Else => Some(e),
        },
        _ => None,
    }
}

/// A branch of an `If`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Branch {
    Then,
    Else,
}

/// The branch of `If(_, t, e)` the root spine goes on in: the other one, when exactly one ends in a `Fail`.
fn fault_free_branch(t: &Core, e: &Core) -> Option<Branch> {
    match (ends_in_fail(t), ends_in_fail(e)) {
        (true, false) => Some(Branch::Else),
        (false, true) => Some(Branch::Then),
        _ => None,
    }
}

/// Whether following `spine_next` from `node` ends at a `Fail`. An `If` never does: the spine goes on
/// only in a branch that does not end in one. Stopping there keeps this linear, not exponential, in
/// a chain of nested `If`s.
fn ends_in_fail(node: &Core) -> bool {
    let mut cur = node;
    loop {
        match cur {
            Core::Fail(..) => return true,
            Core::If(..) => return false,
            _ => match spine_next(cur) {
                Some(next) => cur = next,
                None => return false,
            },
        }
    }
}

/// Every function `core` binds off the root, as a `Func` each, in the order `RootNames::walk` meets
/// them: a binder before its value, a value before the body. `root` holds the binder ids of the root
/// functions, which steps 1 and 1b took; a group stays one `Origin::Group`, so its lifted members
/// are emitted together under one binder, and every lifted solo or group is a unit of its own.
/// Recursion is bounded by the up-front `too_deep_node` check (see `MAX_DEFUNC_DEPTH`).
fn collect_lifted<'a>(node: &'a Core, root: &BTreeSet<NodeId>, out: &mut Vec<Func<'a>>) -> Result<(), LowerError> {
    if let Core::LetRec { id, .. } | Core::LetRecGroup(id, ..) = node
        && !root.contains(id)
    {
        push_funcs(node, out)?;
    }
    let mut children = Vec::new();
    push_children(node, &mut children);
    for child in children {
        collect_lifted(child, root, out)?;
    }
    Ok(())
}

/// What a binder in `ExtrasWalk`'s table binds.
#[derive(Clone, Copy)]
enum Bound {
    /// A parameter or a `let`: a value.
    Value,
    /// A function: the index of a lifted one in `lifted`, or `None` for a root function.
    Fn(Option<usize>),
}

/// A call or value use of a lifted function, with its position in the binding history.
struct Use {
    /// The lifted function whose body holds the use, or `None` outside every lifted function.
    user: Option<usize>,
    callee: usize,
    node: NodeId,
    position: usize,
}

/// The walk behind `lift_extras`. It numbers every binder in walk order, so a binder inside a lifted
/// function numbers at least that function's `start` and one outside it numbers less.
struct ExtrasWalk<'a> {
    /// The lifted function each `Lambda` id belongs to.
    lifted_at: BTreeMap<NodeId, usize>,
    bound: Vec<Bound>,
    /// Per lifted function: the number of its first binder inside, its parameters' first.
    start: Vec<usize>,
    /// Per lifted function: the values its own body reads from outside it, by name, with their binder.
    direct: Vec<BTreeMap<String, usize>>,
    uses: Vec<Use>,
    /// Binding changes in walk order, including the previous meaning restored on scope exit.
    bindings: BTreeMap<&'a str, Vec<(usize, Option<usize>)>>,
    undo: Vec<(&'a str, Option<usize>)>,
    position: usize,
}

impl<'a> ExtrasWalk<'a> {
    fn bind(&mut self, name: &'a str, bound: Bound) {
        let changes = self.bindings.entry(name).or_default();
        self.undo.push((name, changes.last().and_then(|&(_, binder)| binder)));
        self.position += 1;
        changes.push((self.position, Some(self.bound.len())));
        self.bound.push(bound);
    }

    fn restore(&mut self, mark: usize) {
        for (name, previous) in self.undo.drain(mark..).rev() {
            self.position += 1;
            self.bindings.entry(name).or_default().push((self.position, previous));
        }
    }

    /// A `Var` or an `Assign` target at node `at`, inside lifted function `inside`.
    fn reference(&mut self, at: NodeId, name: &str, inside: Option<usize>) {
        // A name in no scope is a builtin, which every function reaches from anywhere.
        let Some(&(_, Some(binder))) = self.bindings.get(name).and_then(|changes| changes.last()) else { return };
        match self.bound[binder] {
            Bound::Fn(Some(callee)) => {
                self.uses.push(Use { user: inside, callee, node: at, position: self.position });
            }
            Bound::Fn(None) => {}
            Bound::Value => {
                if let Some(user) = inside
                    && binder < self.start[user]
                {
                    self.direct[user].entry(name.to_string()).or_insert(binder);
                }
            }
        }
    }

    /// A function binder's value: a lifted function's body is walked inside it, from `start`.
    fn function(&mut self, value: &'a Core, inside: Option<usize>, start: usize) {
        if let Core::Lambda(id, params, body) = value
            && let Some(&lifted) = self.lifted_at.get(id)
        {
            self.start[lifted] = start;
            self.lambda(params, body, Some(lifted));
        } else {
            self.walk(value, inside);
        }
    }

    fn lambda(&mut self, params: &'a [String], body: &'a Core, inside: Option<usize>) {
        let mark = self.undo.len();
        for p in params {
            self.bind(p, Bound::Value);
        }
        self.walk(body, inside);
        self.restore(mark);
    }

    fn fn_bound(&self, value: &Core) -> Bound {
        match value {
            Core::Lambda(id, ..) => Bound::Fn(self.lifted_at.get(id).copied()),
            _ => Bound::Fn(None),
        }
    }

    /// Recursion is bounded by the up-front `too_deep_node` check (see `MAX_DEFUNC_DEPTH`).
    fn walk(&mut self, node: &'a Core, inside: Option<usize>) {
        match node {
            Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Fail(..) => {}
            Core::Var(id, name) => self.reference(*id, name, inside),
            Core::Demand(_, _, inner) => self.walk(inner, inside),
            Core::Assign(id, name, value) => {
                self.reference(*id, name, inside);
                self.walk(value, inside);
            }
            Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
                self.walk(a, inside);
                self.walk(b, inside);
            }
            Core::If(_, c, t, e) => {
                self.walk(c, inside);
                self.walk(t, inside);
                self.walk(e, inside);
            }
            Core::Apply(_, callee, args) => {
                self.walk(callee, inside);
                for a in args {
                    self.walk(a, inside);
                }
            }
            Core::Lambda(_, params, body) => self.lambda(params, body, inside),
            Core::Let { name, value, body, .. } => {
                self.walk(value, inside);
                let mark = self.undo.len();
                self.bind(name, Bound::Value);
                self.walk(body, inside);
                self.restore(mark);
            }
            Core::LetRec { name, value, body, .. } => {
                let mark = self.undo.len();
                let bound = self.fn_bound(value);
                self.bind(name, bound);
                let start = self.bound.len();
                self.function(value, inside, start);
                self.walk(body, inside);
                self.restore(mark);
            }
            // The members see one another, and each one's binders count from after all their names.
            Core::LetRecGroup(_, bindings, body) => {
                let mark = self.undo.len();
                for (name, value) in bindings {
                    let bound = self.fn_bound(value);
                    self.bind(name, bound);
                }
                let start = self.bound.len();
                for (_, value) in bindings {
                    self.function(value, inside, start);
                }
                self.walk(body, inside);
                self.restore(mark);
            }
        }
    }
}

/// Each of `lifted`'s extras, in its order: the names it reads from outside itself, bound there by a
/// parameter or a `let`, and those every function it calls or uses as a value reads from outside it,
/// to a least fixed point. `lifted` is every function, root ones included (whose binder ids `root`
/// holds), since a root function that reads a root `let` takes it as an extra too. A builtin and a
/// function are no extra: each is reachable from the top level. A use where an extra's name means
/// another binding is recorded by source node id so the rewriter refuses it only if it emits that use.
fn lift_extras(
    core: &Core,
    lifted: &[Func],
    root: &BTreeSet<NodeId>,
) -> (Vec<Vec<String>>, BTreeMap<NodeId, LowerError>) {
    let mut walk = ExtrasWalk {
        lifted_at: lifted.iter().enumerate().map(|(i, f)| (f.lambda_id, i)).collect(),
        bound: Vec::new(),
        start: vec![0; lifted.len()],
        direct: vec![BTreeMap::new(); lifted.len()],
        uses: Vec::new(),
        bindings: BTreeMap::new(),
        undo: Vec::new(),
        position: 0,
    };
    walk.walk(core, None);
    let ExtrasWalk { start, direct: mut extras, uses, bindings, .. } = walk;
    let mut changed = true;
    while changed {
        changed = false;
        for u in &uses {
            let Some(user) = u.user else { continue };
            if user == u.callee {
                continue;
            }
            let needed: Vec<(String, usize)> = extras[u.callee].iter().map(|(e, &b)| (e.clone(), b)).collect();
            for (extra, binder) in needed {
                // An extra bound inside the user is in its scope already, as the check below makes sure.
                if binder < start[user] && !extras[user].contains_key(&extra) {
                    extras[user].insert(extra, binder);
                    changed = true;
                }
            }
        }
    }
    let mut rebound_uses = BTreeMap::new();
    for u in uses {
        let binding_at_use = |name: &str| {
            let history = bindings.get(name)?;
            let end = history.partition_point(|&(position, _)| position <= u.position);
            history[..end].last().and_then(|&(_, binder)| binder)
        };
        if let Some((extra, _)) =
            extras[u.callee].iter().find(|(extra, binder)| binding_at_use(extra) != Some(**binder))
        {
            let callee = &lifted[u.callee];
            rebound_uses.insert(
                u.node,
                LowerError::Unsupported {
                    node: u.node,
                    what: format!(
                        "{} `{}` used where `{}` is rebound",
                        function_kind(root.contains(&callee.origin.id())),
                        source_name(&callee.name),
                        source_name(extra)
                    ),
                },
            );
        }
    }
    (extras.into_iter().map(|e| e.into_keys().collect()).collect(), rebound_uses)
}

/// How an `Unsupported` about a function's extras names the function: a root one plainly, a lifted one
/// as nested, so the message says which scope the extra came from.
fn function_kind(root: bool) -> &'static str {
    if root { "function" } else { "nested function" }
}

/// Record, over `node`, which `funcs` names occur as a value (`value_used`) and which occur as an
/// `Apply` callee that resolves to a function (`name_called`). `locals` shadow function names. A
/// `hoisted` binder is passed through to its body: its functions are in `funcs`, analyzed on their own.
fn analyze(
    node: &Core,
    funcs: &BTreeSet<String>,
    hoisted: &BTreeSet<NodeId>,
    locals: &BTreeSet<String>,
    value_used: &mut BTreeSet<String>,
    name_called: &mut BTreeSet<String>,
) {
    match node {
        Core::Var(_, name) => {
            if funcs.contains(name) && !locals.contains(name) {
                value_used.insert(name.clone());
            }
        }
        Core::Apply(_, callee, args) => {
            if let Core::Var(_, name) = callee.as_ref() {
                if funcs.contains(name) && !locals.contains(name) {
                    name_called.insert(name.clone()); // a direct call, not a value-use
                } else {
                    analyze(callee, funcs, hoisted, locals, value_used, name_called);
                }
            } else {
                analyze(callee, funcs, hoisted, locals, value_used, name_called);
            }
            for a in args {
                analyze(a, funcs, hoisted, locals, value_used, name_called);
            }
        }
        Core::Let { name, value, body, .. } => {
            analyze(value, funcs, hoisted, locals, value_used, name_called);
            analyze(body, funcs, hoisted, &with(locals, name), value_used, name_called);
        }
        // Its names stay `funcs` here, not locals: the hoisted binder still binds them in its body.
        Core::LetRec { id, body, .. } | Core::LetRecGroup(id, _, body) if hoisted.contains(id) => {
            analyze(body, funcs, hoisted, locals, value_used, name_called);
        }
        Core::LetRec { name, value, body, .. } => {
            let inner = with(locals, name);
            analyze(value, funcs, hoisted, &inner, value_used, name_called);
            analyze(body, funcs, hoisted, &inner, value_used, name_called);
        }
        Core::LetRecGroup(_, bindings, body) => {
            let mut inner = locals.clone();
            inner.extend(bindings.iter().map(|(name, _)| name.clone()));
            for (_, value) in bindings {
                analyze(value, funcs, hoisted, &inner, value_used, name_called);
            }
            analyze(body, funcs, hoisted, &inner, value_used, name_called);
        }
        Core::Lambda(_, params, body) => {
            let mut inner = locals.clone();
            inner.extend(params.iter().cloned());
            analyze(body, funcs, hoisted, &inner, value_used, name_called);
        }
        Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
            analyze(a, funcs, hoisted, locals, value_used, name_called);
            analyze(b, funcs, hoisted, locals, value_used, name_called);
        }
        Core::If(_, a, b, c) => {
            analyze(a, funcs, hoisted, locals, value_used, name_called);
            analyze(b, funcs, hoisted, locals, value_used, name_called);
            analyze(c, funcs, hoisted, locals, value_used, name_called);
        }
        Core::Assign(_, _, value) | Core::Demand(_, _, value) => {
            analyze(value, funcs, hoisted, locals, value_used, name_called);
        }
        Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Fail(..) => {}
    }
}

/// Follow calls and closure creation from the main expression and strict `let` initializers.
/// A discarded body's uses must not keep its lifted helpers alive, even if they call one another.
fn classify_reachable(
    funcs: &[Func],
    func_names: &BTreeSet<String>,
    hoisted: &BTreeSet<NodeId>,
    value_used: &mut BTreeSet<String>,
    name_called: &mut BTreeSet<String>,
) {
    let by_name: BTreeMap<&str, &Func> = funcs.iter().map(|f| (f.name.as_str(), f)).collect();
    let mut pending: Vec<String> = value_used.union(name_called).cloned().collect();
    let mut visited = BTreeSet::new();
    while let Some(name) = pending.pop() {
        if !visited.insert(name.clone()) {
            continue;
        }
        let f = by_name[name.as_str()];
        let locals = f.params.iter().chain(&f.extras).cloned().collect();
        let mut values = BTreeSet::new();
        let mut calls = BTreeSet::new();
        analyze(f.body, func_names, hoisted, &locals, &mut values, &mut calls);
        pending.extend(values.union(&calls).filter(|name| !visited.contains(*name)).cloned());
        value_used.extend(values);
        name_called.extend(calls);
    }
}

/// The body rewriter: it carries the node generator, the (named) tag/kept classification, the mutable
/// name set, and accumulates the set of arities at which a value is applied (so exactly those
/// dispatchers are generated) plus the anonymous value-lambdas it tags on the fly.
struct Rewriter<'a> {
    g: &'a mut SynthGen,
    tags: &'a BTreeMap<String, u64>,
    kept: &'a BTreeSet<String>,
    /// The binders of the root functions step 1b hoisted and the nested ones step 1c lifted, which
    /// leave the body they stood in.
    hoisted: &'a BTreeSet<NodeId>,
    /// Each function's extras (see `Func`), by its name; a function with none is absent.
    extras: &'a BTreeMap<String, Vec<String>>,
    /// The names of the nested functions step 1c lifted, for naming one in a refusal.
    nested: &'a BTreeSet<String>,
    /// Rebinding diagnostics for use sites, including those in bodies that are never rewritten.
    rebound_uses: &'a BTreeMap<NodeId, LowerError>,
    mutable_names: &'a BTreeSet<String>,
    /// Boxed name → its stable immutable handle name `$boxh{k}` (the box the closure
    /// captures). Its KEY set IS `boxed_names` (the mutables some lambda captures), so a `.get(name)`
    /// both tests boxed-membership and yields the handle in one lookup.
    box_handle: &'a BTreeMap<String, String>,
    arities_used: BTreeSet<usize>,
    /// Next free tag per arity, seeded past the named value fns so anonymous lambdas never collide.
    next_tag: BTreeMap<usize, u64>,
    anon: Vec<AnonClosure>,
}

impl Rewriter<'_> {
    /// Whether `name` is bound where `locals` is the scope. A boxed mutable is bound under its own name
    /// in its `let`'s body, but a closure that captured it binds only the handle, so inside that
    /// closure's arm the handle is what shows the name is in scope.
    fn in_scope(&self, name: &str, locals: &BTreeSet<String>) -> bool {
        locals.contains(name) || self.box_handle.get(name).is_some_and(|h| locals.contains(h))
    }

    fn rewrite(&mut self, node: &Core, locals: &BTreeSet<String>) -> Result<Core, LowerError> {
        if let Some(error) = self.rebound_uses.get(&node.id()) {
            return Err(error.clone());
        }
        match node {
            Core::Nat(id, n) => Ok(Core::Nat(*id, *n)),
            Core::Int(id, n) => Ok(Core::Int(*id, *n)),
            Core::Bool(id, b) => Ok(Core::Bool(*id, *b)),
            Core::Unit(id) => Ok(Core::Unit(*id)),
            Core::Fail(id, text) => Ok(Core::Fail(*id, text.clone())),
            Core::Demand(_, _, inner) => self.rewrite(inner, locals),
            Core::Var(id, name) => self.rewrite_value_name(*id, name, locals),
            Core::BinOp(id, op, a, b) => {
                Ok(Core::BinOp(*id, *op, Box::new(self.rewrite(a, locals)?), Box::new(self.rewrite(b, locals)?)))
            }
            Core::If(id, c, t, e) => Ok(Core::If(
                *id,
                Box::new(self.rewrite(c, locals)?),
                Box::new(self.rewrite(t, locals)?),
                Box::new(self.rewrite(e, locals)?),
            )),
            Core::Seq(id, a, b) => {
                Ok(Core::Seq(*id, Box::new(self.rewrite(a, locals)?), Box::new(self.rewrite(b, locals)?)))
            }
            Core::While(id, c, b) => {
                Ok(Core::While(*id, Box::new(self.rewrite(c, locals)?), Box::new(self.rewrite(b, locals)?)))
            }
            Core::Assign(id, name, v) => {
                let rv = self.rewrite(v, locals)?;
                // A write to a boxed mutable is `$box_set($boxh(n), v)`, which (like
                // `Assign`) evaluates to unit — semantics preserved. The `$box_set` call IS this
                // assignment, rewritten, so it carries the `Assign`'s own id.
                if let Some(h) = self.box_handle.get(name).cloned() {
                    let hv = var(self.g, &h);
                    return Ok(box_set2(self.g, *id, hv, rv));
                }
                Ok(Core::Assign(*id, name.clone(), Box::new(rv)))
            }
            Core::Let { id, name, mutable, value, body, .. } => {
                let value = self.rewrite(value, locals)?;
                // `body` is rewritten with the ORIGINAL `name` in scope (never the handle): capture
                // detection in a nested lambda matches on the original free-var name.
                let body = self.rewrite(body, &with(locals, name))?;
                // A binding of a boxed mutable becomes an IMMUTABLE box-handle binding
                // `let $boxh(n) = $box(value)`. Keyed on box-set membership (not the `mutable` flag) so
                // an immutable inner `let n` shadowing an outer boxed mutable is boxed consistently —
                // otherwise its reads (rewritten to `$box_get($boxh(n))`) would hit the wrong cell.
                if let Some(h) = self.box_handle.get(name).cloned() {
                    let boxed_val = box1(self.g, value);
                    return Ok(Core::Let {
                        id: *id,
                        name: h,
                        mutable: false,
                        value: Box::new(boxed_val),
                        body: Box::new(body),
                    });
                }
                Ok(Core::Let {
                    id: *id,
                    name: name.clone(),
                    mutable: *mutable,
                    value: Box::new(value),
                    body: Box::new(body),
                })
            }
            Core::Apply(id, callee, args) => self.rewrite_apply(*id, callee, args, locals),
            // An anonymous lambda used as a value: a closure `cons(tag, env)` capturing its free
            // immutable locals by value.
            Core::Lambda(_, params, body) => self.rewrite_lambda_value(params, body, locals),
            // A root function past `peel`'s split (step 1b) and a nested one (step 1c) are emitted with
            // the other top-level functions, so the binder leaves and its body takes the binder's place.
            Core::LetRec { id, body, .. } | Core::LetRecGroup(id, _, body) if self.hoisted.contains(id) => {
                self.rewrite(body, locals)
            }
            // Steps 1, 1b and 1c cover every binder in the program, so none reaches here from source.
            // Kept for hand-built Core.
            Core::LetRec { .. } => Err(unsupported(node, "nested function definition".to_string())),
            Core::LetRecGroup(..) => {
                Err(unsupported(node, "nested mutually recursive function definition".to_string()))
            }
        }
    }

    /// A `Var` in value position (not an immediate static-call callee).
    fn rewrite_value_name(&mut self, id: NodeId, name: &str, locals: &BTreeSet<String>) -> Result<Core, LowerError> {
        // A boxed name resolves through the cell only where its binding or captured handle is in
        // scope. Elsewhere the same name can still be a builtin, such as `nil`. The `$box_get` call
        // carries the `Var`'s own id because it implements that read.
        if let Some(h) = self.box_handle.get(name)
            && (locals.contains(name) || locals.contains(h))
        {
            let hv = var(self.g, h);
            return Ok(box_get1(self.g, id, hv));
        }
        if locals.contains(name) {
            return Ok(Core::Var(id, name.to_string())); // a local value
        }
        // The `tags` check MUST run before the literal-`nil` fallback below: `nil` is just an ordinary
        // identifier in this language (not a keyword — see `prelude.rs`'s module doc), so a user
        // `fn nil` used as a value SHADOWS the empty list exactly the way the reference interpreter's
        // frame lookup shadows it (a `LetRecGroup` frame nearer than the prelude frame). Checking
        // `name == "nil"` first would resolve every value-use of a user `fn nil` to the empty list
        // instead of its closure.
        if let Some(&tag) = self.tags.get(name) {
            // A named function-value: `cons(tag, env)`, with the function's extras in `env` (`$nil`
            // for one that has none).
            let captures = self.extra_names(id, name, locals)?;
            let t = nat(self.g, tag);
            let env = build_env(self.g, &captures);
            return Ok(cons(self.g, t, env));
        }
        // `$nil` too: desugar ends every list, string and tuple literal with it; `$` keeps it from naming a binding.
        if name == "nil" || name == "$nil" {
            return Ok(Core::Var(id, name.to_string())); // the empty list
        }
        if self.kept.contains(name) {
            // A kept function in a value position. A BOTH function never reaches here — it is also
            // tagged, and the `tags` check above fires first, yielding `cons(tag, $nil)`. So this is a
            // kept-ONLY function, which by definition is not value-used; reaching it means the
            // classification and the rewrite disagree. Guard rather than build a tagless closure.
            return Err(LowerError::Unsupported { node: id, what: format!("`{name}` used as a value") });
        }
        if is_builtin_fn(name) {
            return Err(LowerError::Unsupported { node: id, what: format!("builtin `{name}` used as a value") });
        }
        Err(LowerError::Unsupported { node: id, what: format!("free variable `{name}` (capture)") })
    }

    /// An anonymous `|params| body` used as a value: capture its free immutable locals BY VALUE. The
    /// closure built here is `cons(tag, env)` where `env` is the list of captured *values* (evaluated
    /// at this creation site); the matching dispatcher arm unpacks them back out.
    fn rewrite_lambda_value(
        &mut self,
        params: &[String],
        body: &Core,
        locals: &BTreeSet<String>,
    ) -> Result<Core, LowerError> {
        // Captures = free variables of the lambda that resolve to an in-scope local (a prelude `let`,
        // an enclosing parameter, or a box an enclosing closure captured, see `in_scope`). Free names
        // that are functions/builtins/`nil` are NOT captured —
        // the recursive body rewrite turns them into nested closures or calls. Sorted (BTreeSet) so the
        // creation-site env order and the dispatcher-arm unpack order agree.
        let mut fv = free_vars(body);
        // A function with extras that the body calls or uses reads them where the body runs, so the
        // closure carries them too. They are closed over their own calls already (`lift_extras`).
        let extra_names: Vec<String> = fv.iter().filter_map(|name| self.extras.get(name)).flatten().cloned().collect();
        fv.extend(extra_names);
        for p in params {
            fv.remove(p);
        }
        // Captures in original-name order (BTreeSet). A captured mutable contributes its IMMUTABLE box
        // HANDLE `$boxh(c)` (not `c`) — capturing the box handle by value is exactly by-reference capture
        // of the underlying cell. An immutable capture stays by-value. The mapping preserves order, so the
        // creation-site env and the arm-unpack still pair up 1:1; and since a box handle is immutable, no
        // closure captures a mutable.
        let raw_captures = fv.iter().filter(|v| self.in_scope(v, locals));
        let mut captures: Vec<String> = Vec::new();
        for c in raw_captures {
            if let Some(h) = self.box_handle.get(c) {
                captures.push(h.clone());
            } else if self.mutable_names.contains(c) {
                // Defensive invariant: boxed_names ⊇ every captured mutable, so a captured mutable is
                // always boxed and this is unreachable. Degrade rather than by-value-capture a mutable
                // (which would be a silent miscompile) — `defunc` must never miscompile.
                return Err(LowerError::Unsupported {
                    node: body.id(),
                    what: format!("lambda captures unboxed mutable `{c}`"),
                });
            } else {
                captures.push(c.clone());
            }
        }

        let arity = params.len();
        let tag = {
            let slot = self.next_tag.entry(arity).or_insert(0);
            let t = *slot;
            *slot += 1;
            t
        };
        // GUARANTEED-UNIQUE, independent of push order. The invariant this name needs is exactly: a
        // MONOTONIC counter, read BEFORE the recursive body rewrite. `self.anon.len()` would
        // satisfy "read before the recursion" but is not a monotonic ticket dispenser at read time:
        // `len()` only advances on the `self.anon.push` below, which happens AFTER the recursive
        // rewrite. So a value-lambda whose body contains ANOTHER value-lambda (currying, nested
        // callbacks) would have both read `0` and mint the SAME `$lam0` — a duplicate key that
        // corrupts `tags`/`by_arity`/`arms`.
        //
        // `self.g` satisfies that invariant, but nothing here NEEDS it to be the node generator: a
        // dedicated monotonic counter would be equally collision-proof. Borrowing `g` is a deliberate
        // convenience, and it costs one thing worth knowing — the id is consumed as a NAME, never
        // labelling a node, so `defunc_mapped`'s returned set is a slight superset of the ids that
        // actually appear in the output (see its doc comment). Harmless: a declared id that labels no
        // node collects no steps.
        let name = format!("$lam{}", self.g.fresh());

        // The arm body is closed over exactly params + captures (bound by the dispatcher).
        let mut arm_locals: BTreeSet<String> = params.iter().cloned().collect();
        arm_locals.extend(captures.iter().cloned());
        let arm_body = self.rewrite(body, &arm_locals)?;
        self.anon.push(AnonClosure {
            name,
            arity,
            tag,
            params: params.to_vec(),
            captures: captures.clone(),
            body: arm_body,
        });

        // Build the closure at the creation site: `cons(tag, cons(c1, cons(c2, … $nil)))`. Each captured
        // value is just `Var(c_i)` (a local in scope here).
        let env = build_env(self.g, &captures);
        let t = nat(self.g, tag);
        Ok(cons(self.g, t, env))
    }

    fn rewrite_apply(
        &mut self,
        id: NodeId,
        callee: &Core,
        args: &[Core],
        locals: &BTreeSet<String>,
    ) -> Result<Core, LowerError> {
        if let Core::Var(_, name) = callee {
            // A named callee bypasses `rewrite`, so it needs the same lexical check here.
            if let Some(error) = self.rebound_uses.get(&callee.id()) {
                return Err(error.clone());
            }
            // `in_scope`, not `locals` alone: inside a closure's arm a captured box is bound under its
            // handle, and a builtin of the mutable's name must not take the call there.
            let is_local = self.in_scope(name, locals);
            let is_value_fn = self.tags.contains_key(name.as_str());
            let is_static = self.kept.contains(name) || is_builtin_fn(name);
            if !is_local && is_static {
                // A direct call to a kept function or a builtin: keep the callee, rewrite the args, and
                // pass the function's extras after them, as fresh `Var`s.
                let mut new_args = args.iter().map(|a| self.rewrite(a, locals)).collect::<Result<Vec<_>, _>>()?;
                for extra in self.extra_names(id, name, locals)? {
                    new_args.push(var(self.g, &extra));
                }
                return Ok(Core::Apply(id, Box::new(Core::Var(callee.id(), name.clone())), new_args));
            }
            if is_local || is_value_fn {
                // Applying a value (a param holding a closure, or a named function-value): dispatch.
                let clos = self.rewrite_value_name(callee.id(), name, locals)?;
                return self.build_dispatch(id, clos, args, locals);
            }
            return Err(LowerError::Unsupported { node: id, what: format!("call of unbound `{name}`") });
        }
        // Applying an arbitrary expression that evaluates to a closure (e.g. an inline lambda IIFE).
        let clos = self.rewrite(callee, locals)?;
        self.build_dispatch(id, clos, args, locals)
    }

    /// The names that carry function `name`'s extras at node `at`, where `locals` is the scope:
    /// each extra's own name, or its handle when it is boxed. Empty for any other function.
    /// Rebinding has already been checked at the use site. An extra absent from the rewritten
    /// scope is refused rather than read unbound.
    fn extra_names(&self, at: NodeId, name: &str, locals: &BTreeSet<String>) -> Result<Vec<String>, LowerError> {
        let Some(extras) = self.extras.get(name) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(extras.len());
        for extra in extras {
            if !self.in_scope(extra, locals) {
                return Err(LowerError::Unsupported {
                    node: at,
                    what: format!(
                        "`{}` of {} `{}` is out of scope",
                        source_name(extra),
                        function_kind(!self.nested.contains(name)),
                        source_name(name)
                    ),
                });
            }
            out.push(self.box_handle.get(extra).unwrap_or(extra).clone());
        }
        Ok(out)
    }

    /// `Apply(applyN, [clos, a1..aN])` — route a value-application through its per-arity dispatcher.
    fn build_dispatch(
        &mut self,
        id: NodeId,
        clos: Core,
        args: &[Core],
        locals: &BTreeSet<String>,
    ) -> Result<Core, LowerError> {
        let arity = args.len();
        self.arities_used.insert(arity);
        let mut call_args = Vec::with_capacity(arity + 1);
        call_args.push(clos);
        for a in args {
            call_args.push(self.rewrite(a, locals)?);
        }
        let f = var(self.g, &dispatcher_name(arity));
        Ok(Core::Apply(id, Box::new(f), call_args))
    }
}

/// Build `fn applyN($clos, $a1..$aN)` dispatching on `head($clos)`: one arm per tagged function/lambda
/// of this arity (the tag guards it), and a faulting `else`. An arm binds its captures from the closure
/// env (`let c1 = head($env); let c2 = head(tail($env)); …`, `$env = tail($clos)`) then its params
/// (`let p1 = $a1; …`) around the (rewritten) body.
fn dispatcher(
    g: &mut SynthGen,
    arity: usize,
    group: &[String],
    tags: &BTreeMap<String, u64>,
    arms: &mut BTreeMap<String, ArmData>,
) -> Result<(Vec<String>, Core), LowerError> {
    // The default is unreachable for well-typed programs; `$head($nil)` faults on every backend, so a
    // bad tag never silently returns a value.
    let n = nil_scaffold(g);
    let mut chain = head1(g, n);

    // Fold the arms into an `if tag == k { arm } else …` chain (tag 0 outermost).
    for name in group.iter().rev() {
        // Defensive: `group`/`tags`/`arms` are built together in phases 4, 5c and 6, so every
        // `name` here has a tag and an unconsumed arm. Rather than `expect`/panic on a would-be
        // internal-invariant violation (e.g. a future duplicate-name regression), degrade to
        // `Unsupported` — `run_tm_fitted` must stay panic-free on ANY input.
        let Some(&tag) = tags.get(name) else {
            return Err(LowerError::Unsupported { node: g.fresh(), what: format!("missing tag for `{name}`") });
        };
        let Some(ArmData { params, captures, body }) = arms.remove(name) else {
            return Err(LowerError::Unsupported { node: g.fresh(), what: format!("arm was rewritten for `{name}`") });
        };
        let mut arm = body;
        // Bind the function's real parameters to the dispatcher's `$a_i` (innermost, closest to body).
        //
        // These param bindings are SCAFFOLDING (fresh ids), and that is a deliberate asymmetry worth
        // stating: for a KEPT function the equivalent parameter binding bills to the user's `LetRec`
        // (see `Func`), whereas here the same semantic act bills to the dispatcher. The dropped
        // `Lambda`'s id IS available and unused — it could have been reused here — so this is a
        // declined option, not a forced one. Declined because these bindings exist ONLY because
        // arguments now arrive through a dispatcher's positional `$a_i` slots: that is a
        // defunctionalization artifact, and billing it to closure dispatch is the honest measurement
        // the survey is for, not a distortion of it.
        for (i, p) in params.iter().enumerate().rev() {
            let a = var(g, &format!("$a{}", i + 1));
            arm = Core::Let { id: g.fresh(), name: p.clone(), mutable: false, value: Box::new(a), body: Box::new(arm) };
        }
        // Bind the captured values from the env (outer of the params): c_i = head(tail^i($env)).
        if !captures.is_empty() {
            for (i, c) in captures.iter().enumerate().rev() {
                let mut acc = var(g, "$env");
                for _ in 0..i {
                    acc = tail1(g, acc);
                }
                let val = head1(g, acc);
                arm = Core::Let {
                    id: g.fresh(),
                    name: c.clone(),
                    mutable: false,
                    value: Box::new(val),
                    body: Box::new(arm),
                };
            }
            let clos = var(g, "$clos");
            let env_val = tail1(g, clos);
            arm = Core::Let {
                id: g.fresh(),
                name: "$env".to_string(),
                mutable: false,
                value: Box::new(env_val),
                body: Box::new(arm),
            };
        }
        let clos = var(g, "$clos");
        let cond = Core::BinOp(g.fresh(), BinOp::Eq, Box::new(head1(g, clos)), Box::new(nat(g, tag)));
        chain = Core::If(g.fresh(), Box::new(cond), Box::new(arm), Box::new(chain));
    }

    let mut params = vec!["$clos".to_string()];
    for i in 1..=arity {
        params.push(format!("$a{i}"));
    }
    Ok((params, chain))
}

fn dispatcher_name(arity: usize) -> String {
    // `$`-prefixed so it can never collide with a user identifier (the lexer only allows
    // `[A-Za-z_][A-Za-z0-9_]*`) — same convention as the pass's other synthetic names (`$clos`, `$a{i}`,
    // `$env`, `$lam{k}`).
    format!("$apply{arity}")
}

/// The emitted BINDERS (`Unit`s: a lone function, or a whole binding group) condensed into strongly
/// connected components, in a post-order with edges caller -> callee, so a callee's component is emitted
/// outer of every caller's. A call WITHIN a unit is ignored, since its binder binds every one of its names
/// before any of its values is evaluated. A component of two or more units is a cycle between binders,
/// which step 9 emits as one group (`emit_cycle`). Tarjan's walk, iterative (an explicit frame stack),
/// from `emitted`'s units in order and each unit's callees in `BTreeSet` order: on an acyclic graph every
/// component is one unit, completed in the DFS post-order a recursive visit gives, which is the order
/// step 9 emits an acyclic program's binders in.
fn scc_order(emitted: &[Emitted]) -> Result<Vec<Vec<Unit>>, LowerError> {
    let names: BTreeSet<String> = emitted.iter().map(|e| e.name.clone()).collect();
    let unit_of: BTreeMap<String, Unit> = emitted.iter().map(|e| (e.name.clone(), e.unit())).collect();
    let mut first_seen: BTreeMap<Unit, usize> = BTreeMap::new();
    let mut edges: BTreeMap<Unit, BTreeSet<Unit>> = BTreeMap::new();
    for (i, e) in emitted.iter().enumerate() {
        let mut callees = BTreeSet::new();
        collect_calls(&e.body, &names, &mut callees, 0)?;
        let from = e.unit();
        first_seen.entry(from.clone()).or_insert(i);
        // A unit's out-edges are the union of its members' — one group member's callee is a callee of
        // the whole group, since they are emitted together.
        let out = edges.entry(from.clone()).or_default();
        for callee in &callees {
            // A callee with no unit cannot happen (`callees` ⊆ `names`, and every name has one);
            // skipping it rather than indexing keeps this total.
            if let Some(u) = unit_of.get(callee)
                && *u != from
            {
                out.insert(u.clone());
            }
        }
    }

    // Callees in `BTreeSet` order, indexed, so a frame finds its next callee in constant time.
    let edges: BTreeMap<Unit, Vec<Unit>> = edges.into_iter().map(|(u, out)| (u, out.into_iter().collect())).collect();
    // Tarjan's bookkeeping: each unit's discovery index and low link, the units on the component
    // stack, and the walk's frames (a unit and how many of its callees it has followed).
    let mut index: BTreeMap<Unit, usize> = BTreeMap::new();
    let mut low: BTreeMap<Unit, usize> = BTreeMap::new();
    let mut stack: Vec<Unit> = Vec::new();
    let mut on_stack: BTreeSet<Unit> = BTreeSet::new();
    let mut order: Vec<Vec<Unit>> = Vec::new();
    let no_callees: Vec<Unit> = Vec::new();
    for e in emitted {
        let start = e.unit();
        if index.contains_key(&start) {
            continue;
        }
        let mut frames: Vec<(Unit, usize)> = Vec::new();
        discover(&start, &mut index, &mut low, &mut stack, &mut on_stack);
        frames.push((start, 0));
        while let Some((unit, next)) = frames.last_mut() {
            // `.get` rather than `edges[unit]`: every unit does have an entry (they are built over
            // exactly these units), but indexing PANICS if that ever stops holding.
            let callees = edges.get(unit).unwrap_or(&no_callees);
            if let Some(callee) = callees.get(*next) {
                *next += 1;
                let unit = unit.clone();
                if !index.contains_key(callee) {
                    discover(callee, &mut index, &mut low, &mut stack, &mut on_stack);
                    frames.push((callee.clone(), 0));
                } else if on_stack.contains(callee) {
                    let reach = index[callee].min(low[&unit]);
                    low.insert(unit, reach);
                }
                continue;
            }
            let unit = unit.clone();
            frames.pop();
            if let Some((parent, _)) = frames.last() {
                let reach = low[&unit].min(low[parent]);
                low.insert(parent.clone(), reach);
            }
            if low[&unit] == index[&unit] {
                let mut scc = Vec::new();
                while let Some(member) = stack.pop() {
                    on_stack.remove(&member);
                    let done = member == unit;
                    scc.push(member);
                    if done {
                        break;
                    }
                }
                scc.sort_by_key(|u| first_seen.get(u).copied().unwrap_or(usize::MAX));
                order.push(scc);
            }
        }
    }
    Ok(order)
}

/// Give `unit` the next discovery index, which is also its first low link, and push it on Tarjan's
/// component stack.
fn discover(
    unit: &Unit,
    index: &mut BTreeMap<Unit, usize>,
    low: &mut BTreeMap<Unit, usize>,
    stack: &mut Vec<Unit>,
    on_stack: &mut BTreeSet<Unit>,
) {
    let next = index.len();
    index.insert(unit.clone(), next);
    low.insert(unit.clone(), next);
    stack.push(unit.clone());
    on_stack.insert(unit.clone());
}

/// Emit a cycle of two or more units (`scc_order`), such as a dispatcher that calls back into a function
/// applying a value through it, as ONE `LetRecGroup` around `acc`, which binds them all simultaneously:
/// every member of every unit, in `emitted` order, each keeping its own `Lambda` id (a user function's
/// source one, a dispatcher's minted here). The group's binder id is minted too. No member's source binder id can
/// serve: a solo function's `LetRec` id or a peeled group's id names ONE source binder, and this group
/// binds others with it, so reusing it would bill the whole cycle's frames to one function's binder.
/// None of those source ids appears elsewhere in the output, so dropping them duplicates nothing.
fn emit_cycle(
    g: &mut SynthGen,
    scc: &[Unit],
    members: &mut BTreeMap<Unit, Vec<String>>,
    by_name: &mut BTreeMap<String, Emitted>,
    position: &BTreeMap<String, usize>,
    acc: Core,
    main: &Core,
) -> Result<Core, LowerError> {
    let mut names: Vec<String> = Vec::new();
    for unit in scc {
        // Defensive, as for a lone unit in step 9: every unit `scc_order` returns has members.
        let Some(unit_names) = members.remove(unit) else {
            return Err(LowerError::Unsupported {
                node: main.id(),
                what: format!("ordered unit {} was emitted", unit.label()),
            });
        };
        names.extend(unit_names);
    }
    names.sort_by_key(|name| position.get(name).copied().unwrap_or(usize::MAX));
    let binder_id = g.fresh();
    let mut bindings: Vec<(String, Core)> = Vec::with_capacity(names.len());
    for name in names {
        let Some(Emitted { params, body, src, .. }) = by_name.remove(&name) else {
            return Err(LowerError::Unsupported {
                node: main.id(),
                what: format!("ordered name `{name}` was emitted"),
            });
        };
        let lambda_id = match src {
            Some((_, lam_id)) => lam_id,
            None => g.fresh(),
        };
        bindings.push((name, Core::Lambda(lambda_id, params.into(), Arc::new(body))));
    }
    Ok(Core::LetRecGroup(binder_id, bindings, Box::new(acc)))
}

/// Names in `targets` that appear as an `Apply` callee `Var(name)` anywhere in `node`. `depth` guards
/// this tree-walk (defense-in-depth; see `MAX_DEFUNC_DEPTH`) since it recurses over the *rewritten*
/// output, not `core` itself.
fn collect_calls(
    node: &Core,
    targets: &BTreeSet<String>,
    out: &mut BTreeSet<String>,
    depth: u32,
) -> Result<(), LowerError> {
    if depth > MAX_DEFUNC_DEPTH {
        return Err(LowerError::TooDeep { node: node.id() });
    }
    match node {
        Core::Apply(_, callee, args) => {
            if let Core::Var(_, name) = callee.as_ref()
                && targets.contains(name)
            {
                out.insert(name.clone());
            } else {
                collect_calls(callee, targets, out, depth + 1)?;
            }
            for a in args {
                collect_calls(a, targets, out, depth + 1)?;
            }
        }
        Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
            collect_calls(a, targets, out, depth + 1)?;
            collect_calls(b, targets, out, depth + 1)?;
        }
        Core::If(_, a, b, c) => {
            collect_calls(a, targets, out, depth + 1)?;
            collect_calls(b, targets, out, depth + 1)?;
            collect_calls(c, targets, out, depth + 1)?;
        }
        Core::Lambda(_, _, b) => collect_calls(b, targets, out, depth + 1)?,
        Core::Assign(_, _, b) | Core::Demand(_, _, b) => {
            collect_calls(b, targets, out, depth + 1)?;
        }
        Core::Let { value, body, .. } | Core::LetRec { value, body, .. } => {
            collect_calls(value, targets, out, depth + 1)?;
            collect_calls(body, targets, out, depth + 1)?;
        }
        Core::LetRecGroup(_, bindings, body) => {
            for (_, value) in bindings {
                collect_calls(value, targets, out, depth + 1)?;
            }
            collect_calls(body, targets, out, depth + 1)?;
        }
        Core::Var(..) | Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Fail(..) => {}
    }
    Ok(())
}

/// The free variables of `node` (every `Var`/`Assign`-lvalue name not bound by an inner binder). Used
/// to compute a lambda's captures and the mutables some lambda captures (`lambda_captured_names`). Recurses
/// only over `core` sub-trees (a lambda/function body), so it is bounded by the up-front
/// `too_deep_node` depth check (see `MAX_DEFUNC_DEPTH`) — no separate counter needed, like `analyze`.
fn free_vars(node: &Core) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    fv_into(node, &mut out);
    out
}

fn fv_into(node: &Core, out: &mut BTreeSet<String>) {
    match node {
        Core::Var(_, name) => {
            out.insert(name.clone());
        }
        Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Fail(..) => {}
        Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
            fv_into(a, out);
            fv_into(b, out);
        }
        Core::If(_, a, b, c) => {
            fv_into(a, out);
            fv_into(b, out);
            fv_into(c, out);
        }
        Core::Apply(_, f, args) => {
            fv_into(f, out);
            for a in args {
                fv_into(a, out);
            }
        }
        Core::Lambda(_, params, body) => {
            let mut inner = BTreeSet::new();
            fv_into(body, &mut inner);
            for p in params.iter() {
                inner.remove(p);
            }
            out.extend(inner);
        }
        Core::Let { name, value, body, .. } => {
            fv_into(value, out);
            let mut inner = BTreeSet::new();
            fv_into(body, &mut inner);
            inner.remove(name);
            out.extend(inner);
        }
        Core::LetRec { name, value, body, .. } => {
            let mut inner = BTreeSet::new();
            fv_into(value, &mut inner);
            fv_into(body, &mut inner);
            inner.remove(name);
            out.extend(inner);
        }
        Core::LetRecGroup(_, bindings, body) => {
            let mut inner = BTreeSet::new();
            for (_, value) in bindings {
                fv_into(value, &mut inner);
            }
            fv_into(body, &mut inner);
            for (name, _) in bindings {
                inner.remove(name);
            }
            out.extend(inner);
        }
        Core::Demand(_, _, inner) => fv_into(inner, out),
        Core::Assign(_, name, value) => {
            // The lvalue is a read/write reference (must be in scope) — treat it as free so a lambda
            // that assigns an outer name captures it, and `defunc_mapped` boxes that name.
            out.insert(name.clone());
            fv_into(value, out);
        }
    }
}

/// The names bound `let mut` or `Assign`ed anywhere in `core`; a captured one is boxed. Iterative
/// (explicit worklist via `push_children`), so it can never overflow. Name-based and therefore
/// conservative under shadowing (an immutable inner binding sharing a name with a captured outer
/// `let mut` is boxed too).
fn collect_mutable_names(core: &Core) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack = vec![core];
    while let Some(n) = stack.pop() {
        match n {
            // A `let mut` binder and an `Assign` use-site are the two ways a name becomes "mutable" by
            // this function's own definition (see its doc comment) — genuinely the same case, not a
            // coincidence, so one arm.
            Core::Let { mutable: true, name, .. } | Core::Assign(_, name, _) => {
                out.insert(name.clone());
            }
            _ => {}
        }
        push_children(n, &mut stack);
    }
    out
}

/// The union, over every `Lambda` node in `core`, of the lambda body's free variables minus its
/// params — every name some lambda captures. Iterative outer walk (explicit worklist, no native
/// recursion); `free_vars` per lambda recurses only over a lambda body, so it is depth-bounded by the
/// up-front `too_deep_node` check (see `MAX_DEFUNC_DEPTH`) — totality preserved. Intersected with the
/// mutables (`collect_mutable_names`) to decide which mutables must be boxed.
fn lambda_captured_names(core: &Core) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack = vec![core];
    while let Some(n) = stack.pop() {
        if let Core::Lambda(_, params, body) = n {
            let mut fv = free_vars(body);
            for p in params.iter() {
                fv.remove(p);
            }
            out.extend(fv);
        }
        push_children(n, &mut stack);
    }
    out
}

/// Every name that appears as a lambda/fn PARAMETER anywhere in `core`. A `fn` desugars to a `LetRec`
/// whose value is a `Lambda`, so collecting every `Core::Lambda` node's params covers both bare
/// value-lambdas and named `fn` definitions. Iterative outer walk (explicit worklist, no native
/// recursion), so it is unconditionally total, like `collect_mutable_names`/`lambda_captured_names`.
/// Intersected with `boxed_names` to reject a boxed mutable whose name is also reused as a parameter
/// (the by-name box interception would miscompile such a param — see `defunc_mapped`).
fn param_names(core: &Core) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack = vec![core];
    while let Some(n) = stack.pop() {
        if let Core::Lambda(_, params, _) = n {
            out.extend(params.iter().cloned());
        }
        push_children(n, &mut stack);
    }
    out
}

// --- small Core builders --------------------------------------------------------------------------

// Every builder here mints a FRESH id for the node it makes: each exists only to represent a closure
// (`cons(tag, env)`), to take one apart inside a dispatcher, or to hold a boxed cell — none of them
// corresponds to a construct in the source. The two exceptions are `box_get1`/`box_set2`, whose outer
// `Apply` REPLACES a source `Var`/`Assign` and therefore takes that node's id (`at`).

fn var(g: &mut SynthGen, name: &str) -> Core {
    Core::Var(g.fresh(), name.to_string())
}

fn nat(g: &mut SynthGen, n: u64) -> Core {
    Core::Nat(g.fresh(), n)
}

fn apply(g: &mut SynthGen, callee: Core, args: Vec<Core>) -> Core {
    Core::Apply(g.fresh(), Box::new(callee), args)
}

fn cons(g: &mut SynthGen, head: Core, tail: Core) -> Core {
    // `$cons`, not `cons`: this builds the closure representation itself, so a user `fn cons` must
    // never be able to capture it. `$` is rejected by the lexer in an identifier, so no user
    // binding can ever collide with this name — the same holds for its three siblings, `$head`/
    // `$tail`/`$nil` (see the comment in `prelude.rs`'s `runtime_env`, which enumerates all four, and
    // `lower_rxm.rs`).
    let c = var(g, "$cons");
    apply(g, c, vec![head, tail])
}

fn head1(g: &mut SynthGen, list: Core) -> Core {
    // `$head`, not `head`: this is the dispatcher's tag test (and its default-arm/nil sentinel), so
    // a user `fn head` must never be able to capture it. Uncapturable for the same reason as `$cons`
    // above.
    let h = var(g, "$head");
    apply(g, h, vec![list])
}

fn tail1(g: &mut SynthGen, list: Core) -> Core {
    // `$tail`, not `tail`: this unpacks a closure's env when a dispatcher arm binds captures, so a
    // user `fn tail` must never be able to capture it. Uncapturable for the same reason as `$cons`
    // above.
    let t = var(g, "$tail");
    apply(g, t, vec![list])
}

/// The uncapturable empty-list scaffolding term. Every call site builds SCAFFOLDING with it — the
/// closed-function-value closure's env (`rewrite_value_name`'s `tags` arm), the dispatcher's
/// default/fault arm (an out-of-range tag `$head`s this and faults), and the env-list terminator
/// (`build_env`) — never a stand-in for a genuine user reference to the empty list, which
/// `rewrite_value_name` handles separately (its own `nil` arm, resolving the bare name, or a tuple's
/// `$nil`).
fn nil_scaffold(g: &mut SynthGen) -> Core {
    // `$nil`, not `nil`: a user `fn nil` (or any other binding named `nil`) must never be able to
    // capture this. Uncapturable for the same reason as `$cons`/`$head`/`$tail` above.
    var(g, "$nil")
}

// Box builders: `$box(init)` allocates a fresh cell, `$box_get(h)` reads it, and
// `$box_set(h, v)` writes it (evaluating to unit). `$box*` are `BUILTIN_FNS`, so these applications
// stay static direct calls — the reference resolves them to the `Builtin::Box*` builtins and
// `lower_rxm` to the `Box`/`BoxGet`/`BoxSet` instructions.
//
// `box1` is the only one of the three with no source analogue: the cell allocation is new (the `let`
// that holds it keeps its own id), so its `Apply` is minted. `box_get1`/`box_set2` each REPLACE a
// source node — a `Var` read, an `Assign` write — so their outer `Apply` bills to `at`, that node's
// id: a read/write through a box is still the read/write the user wrote, and the survey should say so.
fn box1(g: &mut SynthGen, init: Core) -> Core {
    let f = var(g, "$box");
    apply(g, f, vec![init])
}

fn box_get1(g: &mut SynthGen, at: NodeId, h: Core) -> Core {
    let f = var(g, "$box_get");
    Core::Apply(at, Box::new(f), vec![h])
}

fn box_set2(g: &mut SynthGen, at: NodeId, h: Core, v: Core) -> Core {
    let f = var(g, "$box_set");
    Core::Apply(at, Box::new(f), vec![h, v])
}

/// `cons(c1, cons(c2, … $nil))` of the captured names as plain `Var`s (each in scope at the creation
/// site). Empty captures → `$nil` (a closed closure's env), so a closed closure is `cons(tag, $nil)`.
fn build_env(g: &mut SynthGen, captures: &[String]) -> Core {
    let mut env = nil_scaffold(g);
    for c in captures.iter().rev() {
        let cv = var(g, c);
        env = cons(g, cv, env);
    }
    env
}

fn unsupported(node: &Core, what: String) -> LowerError {
    LowerError::Unsupported { node: node.id(), what }
}

/// `locals` with `name` added — a fresh set for descending into a binder's scope.
fn with(locals: &BTreeSet<String>, name: &str) -> BTreeSet<String> {
    let mut s = locals.clone();
    s.insert(name.to_string());
    s
}

/// The id of the first node found deeper than `MAX_DEFUNC_DEPTH`, or `None` if `core`'s whole nesting
/// depth is within bound. Iterative (explicit `(node, depth)` worklist, no native recursion) so this
/// itself can never overflow, however deep `core` is -- the guard's own scan must be unconditionally
/// total. Mirrors `max_id`'s traversal shape, reusing `push_children`.
pub(crate) fn too_deep_node(core: &Core) -> Option<NodeId> {
    let mut stack: Vec<(&Core, u32)> = vec![(core, 1)];
    while let Some((n, d)) = stack.pop() {
        if d > MAX_DEFUNC_DEPTH {
            return Some(n.id());
        }
        let mut children = Vec::new();
        push_children(n, &mut children);
        for c in children {
            stack.push((c, d + 1));
        }
    }
    None
}

/// The maximum `NodeId` in `core`, used to seed a synthetic `NodeGen` past the input's ids.
pub(crate) fn max_id(core: &Core) -> NodeId {
    let mut max = core.id();
    let mut stack = vec![core];
    while let Some(n) = stack.pop() {
        max = max.max(n.id());
        push_children(n, &mut stack);
    }
    max
}

fn push_children<'a>(node: &'a Core, stack: &mut Vec<&'a Core>) {
    match node {
        Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
            stack.push(a);
            stack.push(b);
        }
        Core::If(_, a, b, c) => {
            stack.push(a);
            stack.push(b);
            stack.push(c);
        }
        Core::Lambda(_, _, b) => stack.push(b),
        Core::Assign(_, _, b) | Core::Demand(_, _, b) => stack.push(b),
        Core::Apply(_, f, args) => {
            stack.push(f);
            stack.extend(args.iter());
        }
        Core::Let { value, body, .. } | Core::LetRec { value, body, .. } => {
            stack.push(value);
            stack.push(body);
        }
        Core::LetRecGroup(_, bindings, body) => {
            for (_, value) in bindings {
                stack.push(value);
            }
            stack.push(body);
        }
        Core::Var(..) | Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Fail(..) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desugar::desugar;
    use crate::parser::parse;

    /// Every owned `Core` id, reachable from `core` by an ITERATIVE walk (reusing this module's own
    /// `push_children`, the same child enumeration `too_deep_node`/`max_id` walk with): a big list
    /// literal desugars to a spine tens of thousands of nodes deep, and a recursive walk here would
    /// overflow the native stack just like an unguarded recursive `Drop` would.
    fn all_node_ids(core: &Core) -> BTreeSet<NodeId> {
        let mut out = BTreeSet::new();
        let mut stack = vec![core];
        while let Some(n) = stack.pop() {
            out.insert(n.id());
            push_children(n, &mut stack);
        }
        out
    }

    /// A node in `core` satisfying `pred`, or `None`. Iterative for the same reason as
    /// `all_node_ids`; the worklist order is not source order, so "first" only pins a unique answer
    /// when the program contains exactly one match — which is how every caller below uses it.
    fn find_first<'a>(core: &'a Core, pred: &dyn Fn(&Core) -> bool) -> Option<&'a Core> {
        let mut stack = vec![core];
        while let Some(n) = stack.pop() {
            if pred(n) {
                return Some(n);
            }
            push_children(n, &mut stack);
        }
        None
    }

    /// How many nodes `core` has, by the same iterative walk: equal to `all_node_ids(core).len()`
    /// exactly when no id labels two nodes.
    fn count_nodes(core: &Core) -> usize {
        let mut n = 0;
        let mut stack = vec![core];
        while let Some(x) = stack.pop() {
            n += 1;
            push_children(x, &mut stack);
        }
        n
    }

    /// The id of an `Add` or `IAdd` `BinOp` node in `core`, or `None`.
    fn find_add_binop_id(core: &Core) -> Option<NodeId> {
        find_first(core, &|n| matches!(n, Core::BinOp(_, BinOp::Add | BinOp::IAdd, ..))).map(|n| n.id())
    }

    /// Every `Apply` in `core` whose callee is `Var(callee)`, by the same iterative walk the rest of
    /// this module uses (a big list literal desugars to a spine deep enough to overflow a recursive one).
    fn count_calls_to(core: &Core, callee: &str) -> usize {
        let mut n = 0;
        let mut stack = vec![core];
        while let Some(node) = stack.pop() {
            if let Core::Apply(_, f, _) = node
                && let Core::Var(_, name) = f.as_ref()
                && name == callee
            {
                n += 1;
            }
            push_children(node, &mut stack);
        }
        n
    }

    /// Reference-equivalence: `defunc` preserves meaning. Parse+desugar `src`, run the reference on the
    /// ORIGINAL and on `defunc(original)`, and require the same value. Also require `defunc`'s output to
    /// lower first-order (lower_rxm accepts it) — the whole point.
    fn defunc_preserves_and_lowers(src: &str) {
        use crate::tm::lower_rxm::lower_rxm;
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        let core = desugar(&prog.unwrap());
        let reference = crate::run(src).expect("reference runs");
        let d = defunc(&core).expect("defunc succeeds");
        // 1. meaning preserved: the reference evaluates defunc(core) to the same value.
        let via_defunc = crate::interp::eval(&d).expect("defunc'd core runs on the reference");
        assert_eq!(via_defunc, reference, "defunc changed the meaning of: {src}");
        // 2. defunc(core) is first-order: lower_rxm accepts it (no fn-as-value left).
        lower_rxm(&d).unwrap_or_else(|e| panic!("defunc(core) must lower first-order for {src}: {e:?}"));
    }

    #[test]
    fn one_closed_function_value_through_a_dispatcher() {
        // `lower_rxm`'s `function_as_a_value_is_unsupported` program: `apply2` takes a function argument.
        defunc_preserves_and_lowers("fn apply2(f, x) { f(x) } fn add1(x) { x + 1 } apply2(add1, 5)");
    }

    #[test]
    fn map_over_a_list_defuncs_and_agrees() {
        defunc_preserves_and_lowers(
            "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
             fn add1(x) { x + 1 }\n\
             [3, 1, 2].map(add1)",
        );
    }

    #[test]
    fn map_and_fold_with_two_arities_agree() {
        defunc_preserves_and_lowers(
            "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
             fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }\n\
             fn add(a, b) { a + b }\n\
             fn add1(x) { x + 1 }\n\
             fold([3, 1, 2].map(add1), 0, add)",
        );
    }

    #[test]
    fn two_value_fns_of_the_same_arity_get_distinct_tags() {
        // This exercises the multi-arm path — `add1`/`dbl` share `apply1` as tags 0 and 1.
        defunc_preserves_and_lowers(
            "fn ap(f, x) { f(x) }\n\
             fn add1(x) { x + 1 }\n\
             fn dbl(x) { x * 2 }\n\
             ap(add1, 5) + ap(dbl, 5)",
        );
    }

    #[test]
    fn user_fn_named_apply_does_not_collide_with_a_dispatcher() {
        // A user fn literally named `apply1` in a higher-order program must NOT collide with the
        // generated dispatcher (which is `$apply1`). Reference and defunc must agree (6), not miscompile.
        defunc_preserves_and_lowers(
            "fn apply1(xs, y) { head(xs) + y } fn ap(f, x) { f(x) } fn add1(x) { x + 1 } apply1([0, 9], ap(add1, 5))",
        );
    }

    #[test]
    fn a_capturing_lambda_defuncs_by_value() {
        defunc_preserves_and_lowers(
            "let n = 5; fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } [1, 2, 3].map(|x| x + n)",
        );
    }

    /// A value-lambda whose body is ANOTHER value-lambda (currying: `|y| |z| y + z`) must mint a
    /// distinct `$lam` name for each: a shared name is a duplicate key in `tags`/`by_arity`/`arms`,
    /// and the dispatcher then refuses the program with `Unsupported`. With unique names it defuncs
    /// semantics-exact and lowers (result 9).
    #[test]
    fn nested_value_lambdas_curry_and_lower_after_defunc() {
        defunc_preserves_and_lowers("fn ap(f, x) { f(x) } let add = |y| |z| y + z; ap(ap(add, 4), 5)");
    }

    /// A nested higher-order callback (`|x| head([x].map(|y| y + x))`, an inner value-lambda passed to
    /// `map` inside an outer value-lambda) closes the cycle `map -> $apply1 -> map` (the outer lambda's
    /// arm calls `map`), which step 9 emits as one binding group, so it keeps its meaning and lowers.
    #[test]
    fn nested_hof_callback_lowers_as_one_group() {
        defunc_preserves_and_lowers(
            "fn map(xs,f){ if is_empty(xs){nil} else {cons(f(head(xs)), map(tail(xs),f))} } fn ap(f,x){f(x)} ap(|x| head([x].map(|y| y + x)), 3)",
        );
    }

    /// Totality guard: `run_tm_fitted` (which routes through `defunc`) must NEVER panic on the nested / curried
    /// value-lambda programs — every input is either `Ran` or a clean `LowerError`.
    #[test]
    fn nested_value_lambdas_never_panic_run_tm_fitted() {
        use crate::tm::{TM_DEFAULT_CAPS, TmRun, Unary, run_tm_fitted};
        for src in [
            "fn ap(f, x) { f(x) } let add = |y| |z| y + z; ap(ap(add, 4), 5)",
            "fn map(xs,f){ if is_empty(xs){nil} else {cons(f(head(xs)), map(tail(xs),f))} } fn ap(f,x){f(x)} ap(|x| head([x].map(|y| y + x)), 3)",
        ] {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "{src}: {ds:?}");
            let core = desugar(&prog.unwrap());
            assert!(
                matches!(
                    run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0,
                    TmRun::Ran { .. } | TmRun::LowerError(_)
                ),
                "run_tm_fitted must not panic on: {src}"
            );
        }
    }

    /// A mutable captured by a VALUE-USED lambda is BOXED and runs. `m` (a `let mut`) is captured by
    /// `|x| x + m`, which is passed to `ap` — defunc boxes `m` into a shared cell, and the reference agrees
    /// on the value.
    #[test]
    fn value_used_mutable_capture_is_boxed_and_runs() {
        defunc_preserves_and_lowers("let mut m = 0; fn ap(f) { f(1) } ap(|x| x + m)");
    }

    /// A `fn` both CALLED BY NAME and USED AS A VALUE. Non-commutative at arity 2 (`sub`, not `add`):
    /// a forwarder that swapped `$a1`/`$a2` computes a plausible wrong answer, so a commutative
    /// fixture would pass while the pass was broken. 5 + 7 = 12; swapped, 5 + 0 = 5.
    #[test]
    fn both_called_by_name_and_used_as_a_value() {
        defunc_preserves_and_lowers("fn sub(a, b) { a - b } fn ap2(g, a, b) { g(a, b) } sub(9, 4) + ap2(sub, 10, 3)");
    }

    /// A BOTH function's by-name call must stay a DIRECT call, not go through the dispatcher.
    /// `rewrite_apply` tests `is_static` before its dispatch branch, which is what makes this hold —
    /// and if a refactor ever swaps that order every answer stays correct and only gets slower, which
    /// no oracle leg can see. Hence a structural assertion.
    ///
    /// In this program the ONLY value-application is `g(a, b)` inside `ap2`, so exactly one `$apply2`
    /// call site may exist. Routing `sub(9, 4)` through dispatch would make it two.
    #[test]
    fn a_both_functions_by_name_call_stays_direct() {
        let src = "fn sub(a, b) { a - b } fn ap2(g, a, b) { g(a, b) } sub(9, 4) + ap2(sub, 10, 3)";
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "{ds:?}");
        let core = desugar(&prog.unwrap());
        let d = defunc(&core).expect("defunc succeeds");
        assert_eq!(
            count_calls_to(&d, &dispatcher_name(2)),
            1,
            "exactly one $apply2 site (`g(a, b)` in `ap2`); the by-name `sub(9, 4)` must not dispatch"
        );
        // Two direct calls to `sub`: the user's `sub(9, 4)` and the dispatcher arm's forwarder.
        assert_eq!(count_calls_to(&d, "sub"), 2, "the by-name call plus the forwarding arm");
    }

    /// Pins the REAL `Unsupported` rejection boundary: every one of these returns
    /// `Err(LowerError::Unsupported { .. })` (not `Ok`, not a downstream panic). `needle` also pins
    /// *why* (the `what` message), so this can't accidentally pass by tripping a different, unrelated
    /// rejection than the one the case names.
    #[test]
    fn unsupported_boundary() {
        use crate::tm::lower_rxm::LowerError;
        fn rejects(src: &str, needle: &str) {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "{src}: {ds:?}");
            let core = desugar(&prog.unwrap());
            match defunc(&core) {
                Err(LowerError::Unsupported { what, .. }) => {
                    assert!(what.contains(needle), "{src}: Unsupported, but `{what}` does not mention `{needle}`");
                }
                other => panic!("must be Unsupported (mentioning `{needle}`): {src}\n  got: {other:?}"),
            }
        }

        // A builtin used as a bare value (never applied): every prelude builtin hits the same check.
        rejects("fn ap(f, x) { f(x) } ap(cons, 1)", "builtin `cons`");
        rejects("fn ap(f, x) { f(x) } ap(head, cons(1, nil))", "builtin `head`");
        rejects("fn ap(f, x) { f(x) } ap(tail, cons(1, nil))", "builtin `tail`");
        rejects("fn ap(f, x) { f(x) } ap(is_empty, nil)", "builtin `is_empty`");

        // A nested function is lifted with its extras, which every use passes as they stand where it
        // is. A use where an extra's name means another binding would pass that one, so it is refused:
        // here `g(1)` would read the `let n = 100`, not `p`'s `n`.
        rejects(
            "fn p(n) { fn g(x) { x + n } let n = 100; g(1) } p(5)",
            "nested function `g` used where `n` is rebound",
        );
        rejects(
            "fn ap(f, v) { f(v) } fn p(n) { fn g(x) { x + n } let n = 100; ap(g, 1) } p(5)",
            "nested function `g` used where `n` is rebound",
        );
        rejects(
            "fn p(n) { fn g(x) { x + n } fn h(y) { let n = 1; g(y) } h(1) } p(5)",
            "nested function `g` used where `n` is rebound",
        );

        // A boxed mutable that is also a parameter: `bump` assigns `c`, which it captures, so `c` is
        // boxed, and `c` is also `p`'s parameter.
        rejects(
            "fn p(c) { fn bump() { c = c + 1; c } bump() } p(3)",
            "boxed mutable `c` is also used as a parameter or function name",
        );
    }

    /// Run `src` through `defunc` and every first-order leg: the reference must give `want`,
    /// `eval(defunc(core))` and the rxm interpreter the same value, and every TM that value (unary may
    /// instead find a value too wide for its field). The output must carry no id twice, and
    /// every id in it must be a source id or one `defunc_mapped` minted. Returns the output, its
    /// minted ids and the input's ids.
    fn lifted_agrees_everywhere(src: &str, want: &crate::value::Value) -> (Core, BTreeSet<NodeId>, BTreeSet<NodeId>) {
        use crate::tm::symbolic::{RegTapes, SymbolicRun, run_symbolic};
        use crate::tm::{Binary, Encoding, RxmForm, TM_DEFAULT_CAPS, TmRun, Unary, decode_tape_reason, run_tm_fitted};
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "{src}: {ds:?}");
        let core = desugar(&prog.unwrap());
        let reference = crate::run(src).unwrap_or_else(|e| panic!("{src}: the reference must run: {e:?}"));
        assert_eq!(&reference, want, "{src}: reference");
        let (out, minted) = defunc_mapped(&core).unwrap_or_else(|e| panic!("{src}: defunc must accept it: {e:?}"));
        assert_eq!(crate::interp::eval(&out).ok().as_ref(), Some(want), "{src}: eval(defunc(core))");
        let rxm = crate::tm::lower_rxm(&out).unwrap_or_else(|e| panic!("{src}: defunc's output must lower: {e:?}"));
        match crate::tm::run_rxm(&rxm, crate::tm::DEFAULT_CAPS) {
            crate::tm::RxmRun::Ran(o) => {
                assert_eq!(crate::tm::decode_rxm_reason(&o, want).ok().as_ref(), Some(want), "{src}: rxm");
            }
            other => panic!("{src}: rxm did not run: {other:?}"),
        }
        for (name, enc) in [("unary", &Unary::default() as &dyn Encoding), ("binary", &Binary::default())] {
            match run_tm_fitted(&core, enc, TM_DEFAULT_CAPS).0 {
                TmRun::Ran { tapes } => {
                    assert_eq!(decode_tape_reason(&tapes, want, enc).ok().as_ref(), Some(want), "{src}: {name} TM");
                }
                TmRun::Overflow if name == "unary" => {}
                other => panic!("{src}: the {name} TM did not run: {other:?}"),
            }
        }
        match run_symbolic(&core, RxmForm::AsBuilt, RegTapes::Auto, TM_DEFAULT_CAPS) {
            Ok(SymbolicRun::Ran { outcome, .. }) => {
                let got = crate::tm::decode_rxm_reason(&outcome, want).ok();
                assert_eq!(got.as_ref(), Some(want), "{src}: symbolic TM");
            }
            other => panic!("{src}: the symbolic TM did not run: {other:?}"),
        }
        assert_eq!(count_nodes(&out), all_node_ids(&out).len(), "{src}: an output id labels two nodes");
        let input = all_node_ids(&core);
        let stray: Vec<NodeId> =
            all_node_ids(&out).into_iter().filter(|id| !input.contains(id) && !minted.contains(id)).collect();
        assert!(stray.is_empty(), "{src}: output ids neither source nor minted: {stray:?}");
        (out, minted, input)
    }

    /// The root `let`s a function reads, which step 1c passes as extras: directly, through another
    /// function, shadowed by a later `let`, a parameter or a block local, in a group, from a function
    /// both called and used as a value, a closure value, a `let mut` (boxed, so the write reaches the
    /// cell main reads), past `peel`'s split and past an `assert`.
    #[test]
    fn root_lets_captured_by_fns_lower_and_run() {
        use crate::value::Value;
        for (src, want) in [
            ("let base = 10; fn f(x) { x + base } f(5)", 15),
            ("let a = 1; fn f(x) { x + a } let b = 2; fn g(x) { f(x) + b } g(3)", 6),
            ("let n = 1; fn f(x) { x + n } let n = 100; f(5)", 6),
            ("let n = 1; fn f(x) { x + n } fn g(n) { f(n) } g(5)", 6),
            ("let n = 1; fn f(x) { x + n } { let n = 100; f(5) }", 6),
            (
                "let base = 10; fn a(n) { if n == 0 { base } else { b(n - 1) } } \
                 fn b(n) { if n == 0 { 0 } else { a(n - 1) } } b(1)",
                10,
            ),
            ("let n = 5; fn f(x) { x + n } fn ap(g, x) { g(x) } f(1) + ap(f, 1)", 12),
            ("let n = 5; fn f(x) { x + n } fn ap(g,x){g(x)} ap(f, 1)", 6),
            ("let k = 2; let add = |x| x + k; fn apply_add(y) { add(y) } apply_add(5)", 7),
            ("let nil = 3; fn f(x) { nil + x } f(1)", 4),
            ("let nil = 3; fn f(x) { let g = |y| y + nil; g(x) } f(1)", 4),
            ("let k = 2; fn p(x) { fn g(y) { y + k } g(x) } p(1)", 3),
            ("let k = 5; fn g(x) { fn dead(y) { y + k } x } g(1)", 1),
            ("let a = 0; a; assert(a == 0); let x = 4; fn f(y) { y + x } fn ap(g, v) { g(v) } ap(f, 1)", 5),
            // `let mut`s, each boxed because a function captures it.
            ("let mut n = 5; fn f(x) { x + n } f(1)", 6),
            ("let mut nil = 3; fn f(x) { nil + x } f(1)", 4),
            ("let mut c = 0; fn inc(x) { c = c + x; c } inc(2) + inc(3) + c", 12),
            ("let mut c = 0; fn inc(x) { c = c + x; c } fn g(c) { c * 2 } inc(5) + g(3)", 11),
            ("let mut x = 0; while x < 3 { x = x + 1; } fn f(y) { y + x } f(1)", 4),
            ("let mut x = 0; x = 2; fn f(y) { y + x } fn ap(g, v) { g(v) } ap(f, 1)", 3),
            ("let mut x = 0; fn set(v) { x = v; v } fn ap(g, v) { g(v) } ap(set, 5); x", 5),
            ("let mut x = 0; x = 1; fn set(v) { x = v; v } fn ap(g, v) { g(v) } ap(set, 5); x", 5),
            // Shadowed by a parameter and read only in a closure inside the function, or only by a group member.
            ("let n = 1; fn f(x) { let g = |y| y + n; g(x) } fn h(n) { f(n) } h(5)", 6),
            ("let n = 1; fn a(x) { if x == 0 { n } else { b(x - 1) } } fn b(n) { a(n) } b(1)", 1),
        ] {
            lifted_agrees_everywhere(src, &Value::Int(want));
        }

        // A shadowed root `let` a function reads gets a spelling of its own, which the function takes
        // as an extra, so the parameter or `let` of its name keeps its own.
        let out = defunc(&desugar(&parse("let n = 1; fn f(x) { x + n } fn g(n) { f(n) } g(5)").0.unwrap())).unwrap();
        assert_eq!(emitted_params(&out, "f"), ["x", "n$1"]);
        assert_eq!(emitted_params(&out, "g"), ["n", "n$1"]);
        let src = "let mut c = 0; fn inc(x) { c = c + x; c } fn g(c) { c * 2 } inc(5) + g(3)";
        let out = defunc(&desugar(&parse(src).0.unwrap())).unwrap();
        assert_eq!(emitted_params(&out, "inc"), ["x", "$boxh0"]);
        assert_eq!(emitted_params(&out, "g"), ["c"]);

        // The first has no higher-order use, so `lower_program` tries direct lowering first, which
        // refuses its read of `x`, and the retry through `defunc` takes it.
        let core = desugar(&parse("let mut x = 0; while x < 3 { x = x + 1; } fn f(y) { y + x } f(1)").0.unwrap());
        crate::tm::lower_program(&core).expect("the retry through defunc lowers it");
    }

    /// Cyclic call graphs between emitted binders, each emitted as ONE binding group with a minted
    /// binder: a BOTH function that dispatches at its own arity, directly or through another kept
    /// `fn`, a cycle that leaves through one dispatcher and returns through another, one through a
    /// source group, a nested `map`, a function passed as a value in its own body, and a lifted
    /// function that calls its parent.
    #[test]
    fn cyclic_higher_order_call_graphs_lower_and_run() {
        use crate::value::Value;
        use std::rc::Rc;
        let list = |items: &[bool]| {
            items.iter().rev().fold(Value::Nil, |tail, &b| Value::Cons(Rc::new(Value::Bool(b)), Rc::new(tail)))
        };
        for (src, want) in [
            ("fn inc(x) { x + 1 } fn t(g) { g(3) } fn ap(h, y) { h(y) } t(inc) + ap(t, inc)", Value::Int(8)),
            ("fn ap(g, y) { g(y) } fn f(x) { x + 1 } fn q(z) { ap(f, z) } q(1) + ap(q, 2)", Value::Int(5)),
            (
                "fn add(a, b) { a + b } fn inc(x) { x + 1 } fn f(g) { g(1, 2) } fn h(p, q) { p(q) } \
                 fn ap1(k, x) { k(x) } fn ap2(k, a, b) { k(a, b) } \
                 f(add) + h(inc, 5) + ap1(f, add) + ap2(h, inc, 5)",
                Value::Int(18),
            ),
            (
                "fn ap(f, x) { f(x) } fn inc(x) { x + 1 } fn again(x) { ap(inc, x) } \
                 fn use_it(g, y) { g(y) } use_it(again, 5)",
                Value::Int(6),
            ),
            (
                "fn ap(f, x) { f(x) } fn a(n) { if n == 0 { 0 } else { ap(b, n - 1) } } \
                 fn b(n) { if n == 0 { 1 } else { a(n - 1) } } a(4)",
                Value::Int(0),
            ),
            ("[1, 2].map(|x| [3, 4].map(|y| x * y).sum()).sum()", Value::Int(21)),
            ("[[1, 2], [3]].map(|xs| xs.any(|x| x > 2))", list(&[false, true])),
            (
                "fn ap(head, x) { head(x) } fn mk(x) { [x, x] } \
                 fn nil(xs) { if is_empty(xs) { 5 } else { ap(nil, tail(xs)) } } nil(mk(1))",
                Value::Int(5),
            ),
            ("fn p(n, d) { fn go(k) { if k == 0 { d } else { p(k - 1, d) + 1 } } go(n) } p(3, 5)", Value::Int(8)),
        ] {
            let (out, minted, _) = lifted_agrees_everywhere(src, &want);
            // The cycle's group has a binder of its own: no member's source binder bills its frames.
            let groups = find_all_groups(&out);
            assert!(
                groups.iter().any(|(id, members)| *members >= 2 && minted.contains(id)),
                "{src}: no binding group with a minted binder in the output: {groups:?}"
            );
        }
    }

    /// Every `LetRecGroup` in `core`, as its binder id and member count.
    fn find_all_groups(core: &Core) -> Vec<(NodeId, usize)> {
        let mut out = Vec::new();
        let mut stack = vec![core];
        while let Some(n) = stack.pop() {
            if let Core::LetRecGroup(id, bindings, _) = n {
                out.push((*id, bindings.len()));
            }
            push_children(n, &mut stack);
        }
        out
    }

    /// The function binders around main, outermost first: each lone function's name, or a group's
    /// member names joined by `+`.
    fn binder_chain(core: &Core) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = core;
        loop {
            match cur {
                Core::LetRec { name, body, .. } => {
                    out.push(name.clone());
                    cur = body;
                }
                Core::LetRecGroup(_, bindings, body) => {
                    out.push(bindings.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join("+"));
                    cur = body;
                }
                _ => return out,
            }
        }
    }

    /// `existing_acyclic_programs_keep_their_binder_chains`' programs, none with a cycle or a function
    /// reading a root `let`, and the binder chain `defunc` gives each.
    const EXISTING_CHAINS: &[(&str, &[&str])] = &[
        ("[3, 1, 2].map(|x| x + 1).fold(0, |acc, x| acc + x)", &["$apply1", "$list_map", "$apply2", "$list_fold"]),
        ("let n = 2;\nlet add_n = |x| x + n;\nadd_n(40)", &["$apply1"]),
        ("fn apply2(f, x) { f(x) } fn add1(x) { x + 1 } apply2(add1, 5)", &["$apply1", "apply2"]),
        (
            "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
             fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }\n\
             fn add(a, b) { a + b }\n\
             fn add1(x) { x + 1 }\n\
             fold([3, 1, 2].map(add1), 0, add)",
            &["$apply1", "map", "$apply2", "fold"],
        ),
        (
            "fn first(xs) { head(xs) } fn ap(g, x) { g(x) } let k = 0; fn head(x) { x + 10 } ap(first, [1, 2])",
            &["$apply1", "ap"],
        ),
        (
            "fn ap(f, x) { f(x) } fn twice(f, x) { ap(f, ap(f, x)) } let k = 0; fn ap(f, x) { f(x) * 10 } \
             fn inc(x) { x + 1 } twice(inc, 1) + ap(inc, 1)",
            &["$apply1", "ap$1", "twice", "ap$2"],
        ),
        (
            "fn ev(n) { if n == 0 { 1 } else { od(n - 1) } } fn od(n) { if n == 0 { 0 } else { ev(n - 1) } } \
             fn ap(g, x) { g(x) } let k = 0; fn ev(n) { n + 5 } ap(od, 3) + ev(1)",
            &["ev$1+od", "$apply1", "ap", "ev$2"],
        ),
        (
            "fn od(n) { n * 30 } fn ap(g, x) { g(x) } let k = od(1); fn ev(n) { if n == 0 { 1 } else { od(n - 1) } } \
             fn od(n) { if n == 0 { 0 } else { ev(n - 1) } } ap(ev, 4) + k",
            &["od$1", "ev+od$2", "$apply1", "ap"],
        ),
        ("let nil = 2; let mut s = 0; for i in 0..3 { let f = |x| x + nil; s = s + f(i); } s", &["$apply1"]),
        ("fn ap(g, x) { g(x) } let (a, b) = (1, 2); let (c, d) = (a + 10, b); ap(|y| y + c, d)", &["$apply1", "ap"]),
        ("fn outer(n) { fn add(x) { x + n } add(1) + add(2) } outer(5)", &["add", "outer"]),
        (
            "fn compose(f, g, x) { f(g(x)) } fn inc(x) { x + 1 } fn dbl(x) { x * 2 } \
             compose(inc, dbl, 5) + compose(dbl, inc, 5)",
            &["$apply1", "compose"],
        ),
    ];

    /// Programs with no cycle and no function reading a root `let` keep the binders `EXISTING_CHAINS`
    /// pins, in its order, outermost first, and no group but the source's own. The programs are
    /// `map-fold.rxt`, `closure.rxt`, some of `three_way_oracle.rs`' `CAPTURE_DEMOS` and this module's own
    /// higher-order programs.
    #[test]
    fn existing_acyclic_programs_keep_their_binder_chains() {
        for (src, chain) in EXISTING_CHAINS {
            let core = desugar(&parse(src).0.unwrap());
            let out = defunc(&core).unwrap_or_else(|e| panic!("{src}: {e:?}"));
            crate::tm::lower_rxm(&out).unwrap_or_else(|e| panic!("{src}: defunc's output must lower: {e:?}"));
            assert_eq!(binder_chain(&out), *chain, "{src}");
            let input = all_node_ids(&core);
            for (id, _) in find_all_groups(&out) {
                assert!(input.contains(&id), "{src}: a group with a minted binder, {id}");
            }
        }
    }

    /// The nested functions `unsupported_boundary` refused before step 1c: in a body (alone and as a
    /// group), in a loop, in an `if` whose branches both go on and in a statement block. Each keeps its
    /// meaning and lowers first-order, as do capturing ones, transitive and nested extras and a
    /// function used as a value. The program with no capture, which direct lowering takes, goes
    /// through `defunc` as well.
    #[test]
    fn nested_functions_are_lifted() {
        for src in [
            "fn outer(x) { fn inner(y) { y + 1 } inner(x) } outer(5)",
            "fn outer(x) { fn a(n) { if n == 0 { 0 } else { b(n - 1) } } fn b(n) { a(n) + 1 } a(x) } outer(3)",
            "fn outer(n) { fn add(x) { x + n } add(1) + add(2) } outer(5)",
            "fn parity(n, one) { fn ev(k) { if k == 0 { one } else { od(k - 1) } } \
             fn od(k) { if k == 0 { 0 } else { ev(k - 1) } } ev(n) } parity(4, 7)",
            "fn p(n) { fn q(m) { fn r(k) { k + n - m } r(1) } q(2) } p(4)",
            "fn ap(g, v) { g(v) } fn p(k) { fn add(x) { x + k } add(1) + ap(add, 2) } p(10)",
            "fn ap(g, v) { g(v) } let mut x = 0; while x < 1 { fn f(y) { y + 1 } x = ap(f, x); } x",
            "fn ap(g, v) { g(v) } let n = 3; if n > 0 { fn inc(x) { x + 1 } ap(inc, n) } else { 0 }",
            "fn ap(g, v) { g(v) } ap(|x| x, 0); { fn inc(x) { x + 1 } ap(inc, 2); }; 4",
        ] {
            defunc_preserves_and_lowers(src);
        }
    }

    #[test]
    fn lifted_capture_resolves_to_the_outer_binding_after_a_shadow_ends() {
        defunc_preserves_and_lowers("fn p(n) { fn g(x) { x + n } { let n = 100; n }; g(1) } p(5)");
    }

    #[test]
    fn one_capture_propagates_around_a_wide_lifted_recursive_group() {
        use std::fmt::Write as _;

        let width = 64;
        let mut src = "fn outer(k) { fn f0(n) { if n == 0 { k } else { f1(n - 1) } }\n".to_string();
        for member in 1..width {
            let next = (member + 1) % width;
            writeln!(src, "fn f{member}(n) {{ f{next}(n) }}").unwrap();
        }
        src.push_str("f0(1) } outer(5)");
        defunc_preserves_and_lowers(&src);
    }

    #[test]
    fn closed_named_closure_mints_its_tag_before_its_empty_environment() {
        let src = "fn ap(f, x) { f(x) } fn inc(x) { x + 1 } ap(inc, 4)";
        let core = desugar(&parse(src).0.unwrap());
        let (out, synthetic) = defunc_mapped(&core).unwrap();
        let closure = find_first(&out, &|node| {
            matches!(node, Core::Apply(_, callee, args)
                if matches!(callee.as_ref(), Core::Var(_, name) if name == "$cons")
                && matches!(args.as_slice(), [Core::Nat(..), Core::Var(_, name)] if name == "$nil"))
        });
        let Some(Core::Apply(_, _, args)) = closure else { panic!("missing closed named closure") };
        let [tag, env] = args.as_slice() else { panic!("closure should have two fields") };
        assert!(synthetic.contains(&tag.id()) && synthetic.contains(&env.id()));
        assert_eq!(tag.id() + 1, env.id());
    }

    /// The emitted function named `name`: its parameters, extras included.
    fn emitted_params(core: &Core, name: &str) -> Vec<String> {
        let found = find_first(core, &|n| match n {
            Core::LetRec { name: n, .. } => n == name,
            Core::LetRecGroup(_, bindings, _) => bindings.iter().any(|(n, _)| n == name),
            _ => false,
        });
        let lambda = match found {
            Some(Core::LetRec { value, .. }) => value.as_ref(),
            Some(Core::LetRecGroup(_, bindings, _)) => &bindings.iter().find(|(n, _)| n == name).expect("member").1,
            _ => panic!("no emitted function `{name}`"),
        };
        let Core::Lambda(_, params, _) = lambda else { panic!("`{name}` is not a function") };
        params.to_vec()
    }

    /// A lifted function's extras follow its own parameters, and a boxed one is its handle, not the
    /// value in the cell (which would let `bump`'s write miss `count`'s `c`).
    #[test]
    fn lifted_functions_take_their_extras() {
        let defunced = |src: &str| defunc(&desugar(&parse(src).0.unwrap())).expect("defuncs");
        let out = defunced("fn outer(n) { fn add(x) { x + n } add(1) + add(2) } outer(5)");
        assert_eq!(emitted_params(&out, "add"), ["x", "n"]);
        let out = defunced("fn count(n) { let mut c = 0; fn bump(k) { c = c + k; c } bump(n); bump(1) } count(3)");
        assert_eq!(emitted_params(&out, "bump"), ["k", "$boxh0"]);
        // Name order, whatever order the body reads them in.
        let out = defunced("fn p(n) { fn q(m) { fn r(k) { k + n - m } r(1) } q(2) } p(4)");
        assert_eq!(emitted_params(&out, "r"), ["k", "m", "n"]);
        assert_eq!(emitted_params(&out, "q"), ["m", "n"]);
    }

    /// Two nested functions of one name are numbered from 1 in the order Core binds them, which for a
    /// run of `fn`s is callees first: `a` calls `b`, so `b` and its `go` come first.
    #[test]
    fn nested_functions_of_one_name_are_numbered_from_one() {
        let renamed =
            root_renamed("fn a(n) { fn go(k) { k + n } go(1) } fn b(n) { fn go(k) { k * n } go(2) } a(3) + b(4)")
                .expect("renamed");
        let out = defunc(&renamed).expect("defuncs");
        assert!(find_first(&out, &|n| matches!(n, Core::LetRec { name, .. } if name == "go$1")).is_some());
        assert!(find_first(&out, &|n| matches!(n, Core::LetRec { name, .. } if name == "go$2")).is_some());
        let src = "fn a(x) { fn go(k) { k + x } go(b(x)) } fn b(y) { fn go(k) { k + y } go(1) } a(2)";
        defunc_preserves_and_lowers(src);
        let renamed = root_renamed(src).expect("renamed");
        let binds = |body: &Core, go: &str| {
            find_first(body, &|n| matches!(n, Core::LetRec { name, .. } if name == go)).is_some()
        };
        assert!(binds(root_fn_body(&renamed, "b"), "go$1"), "{renamed:?}");
        assert!(binds(root_fn_body(&renamed, "a"), "go$2"), "{renamed:?}");
    }

    /// A nested function is spelled apart from a root function, and from a parameter that intercepts
    /// its name, so neither takes its calls once it is lifted.
    #[test]
    fn a_lifted_function_is_spelled_apart_from_root_functions_and_locals() {
        for src in [
            "fn go(k) { k + 50 } fn p(n) { fn go(k) { k + n } go(1) } p(2) + go(0)",
            "fn p(g, n) { let r = g + n; fn g(x) { x * n } g(r) } p(3, 4)",
        ] {
            defunc_preserves_and_lowers(src);
        }
        let renamed = root_renamed("fn p(g, n) { let r = g + n; fn g(x) { x * n } g(r) } p(3, 4)").expect("renamed");
        assert!(find_first(&renamed, &|n| matches!(n, Core::LetRec { name, .. } if name == "g$1")).is_some());
    }

    /// A closure that calls a lifted function carries its extras, also the closure an ML function's
    /// remaining parameters make.
    #[test]
    fn a_closure_calling_a_lifted_function_captures_its_extras() {
        defunc_preserves_and_lowers("fn ap(g, v) { g(v) } fn p(n) { fn g(x) { x + n } ap(|x| g(x), 2) } p(5)");
        defunc_preserves_and_lowers("fn ap(g, v) { g(v) } ap(|x| { fn d(y) { y * 2 } d(x) + 1 }, 3)");
        let src = "let rec sum_to n = let rec go acc k = if k > n then acc else go (acc + k) (k + 1) in go 0 1\n\
                   let main = sum_to 4";
        let program = crate::language::Language::Ml.parse(src, crate::language::ParseFor::Run).0.expect("parses");
        let core = desugar(&program);
        let d = defunc(&core).expect("defuncs");
        assert_eq!(crate::interp::eval(&d).expect("runs"), crate::interp::eval(&core).expect("runs"));
        crate::tm::lower_rxm::lower_rxm(&d).expect("first-order");
    }

    /// Two root `fn f`s and two root `let x`s: the second `f` reads the second `x`, which step 0b respells
    /// `x$2` since the name means two root binders, and which that `f` takes as an extra.
    #[test]
    fn a_function_reads_the_root_let_its_scope_gives_it_among_shadowed_ones() {
        let src =
            "fn ap(g, v) { g(v) } fn f(y) { y } let x = 1; ap(f, 0); let x = 2; fn f(y) { y + x } ap(f, 1) + f(10)";
        defunc_preserves_and_lowers(src);
        let out = defunc(&desugar(&parse(src).0.unwrap())).expect("defuncs");
        assert_eq!(emitted_params(&out, "f$2"), ["y", "x$2"]);
    }

    /// A `fn` nested in a root closure reads a root `let` that a parameter elsewhere shadows: no root
    /// function reads the `let`, so it keeps its name, and the nested function takes it as an extra by it.
    #[test]
    fn a_root_let_read_only_outside_root_functions_keeps_its_name() {
        let src = "let k = 2; fn h(k) { k } [1].map(|x| { fn g(y) { y + k } g(x) }).sum() + h(0)";
        defunc_preserves_and_lowers(src);
        let out = defunc(&desugar(&parse(src).0.unwrap())).expect("defuncs");
        assert_eq!(emitted_params(&out, "g"), ["y", "k"]);
        assert!(!format!("{out:?}").contains("k$"), "{out:?}");
    }

    #[test]
    fn an_always_faulting_statement_block_lowers_as_the_root() {
        let block = r#"fn ap(g, v) { g(v) } ap(|x| x, 0); { fn inc(x) { x + 1 } ap(inc, 2); panic("end"); }; 4"#;
        let root = r#"fn ap(g, v) { g(v) } ap(|x| x, 0); fn inc(x) { x + 1 } ap(inc, 2); panic("end");"#;
        let block = desugar(&parse(block).0.unwrap());
        let root = desugar(&parse(root).0.unwrap());
        assert_eq!(format!("{block:?}"), format!("{root:?}"));
        let program = crate::tm::lower_program(&block).expect("the root spine includes inc");
        assert!(matches!(
            crate::tm::run_rxm(&program, crate::tm::DEFAULT_CAPS),
            crate::tm::RxmRun::Fault(message) if message == "end"
        ));
    }

    /// The dispatcher's fault arm (`$head($nil)`), not `Unsupported`, is how a partial-application /
    /// arity-mismatched closure call is handled: `defunc` has no static arity check on a
    /// value-application, so a mismatched call simply lands on a per-arity dispatcher with no matching
    /// arm and falls through to the faulting `else`. Both the reference (dynamic arity check on
    /// `Value::Closure`) and `defunc`'s output fault — never a silently wrong value. (`crate::run`
    /// would reject this SRC statically as a type error before it ever reached `defunc`, so this
    /// exercises the untyped parse+desugar path directly, exactly as `defunc`'s other unit tests
    /// build `core`.)
    #[test]
    fn arity_mismatch_on_closure_call_faults_not_unsupported() {
        let src = "fn ap(f, x) { f(x) } fn add(a, b) { a + b } ap(add, 5)";
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "{ds:?}");
        let core = desugar(&prog.unwrap());
        assert!(crate::interp::eval(&core).is_err(), "the reference must fault on a mismatched closure call");
        let d = defunc(&core).expect("defunc must NOT reject an arity mismatch as Unsupported");
        assert!(crate::interp::eval(&d).is_err(), "defunc's output must also fault (never silently wrong)");
    }

    /// The by-reference case: a value-used closure captures a mutable; a later assignment is
    /// observed (by-reference). `defunc` must box the mutable and preserve the reference's value.
    #[test]
    fn boxed_mutable_capture_is_semantics_preserving() {
        let src = "let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)";
        let (prog, ds) = parse(src);
        assert!(ds.is_empty());
        let core = desugar(&prog.unwrap());
        let reference = crate::interp::eval(&core).unwrap();
        assert_eq!(reference, crate::value::Value::Int(10)); // by-reference: 0 + 10
        let d = defunc(&core).expect("boxing lowers");
        assert_eq!(crate::interp::eval(&d).unwrap(), reference); // reference(P) == reference(defunc(P))
    }

    /// The defunc'd program is first-order: no Lambda survives in value position, and no closure
    /// captures a mutable (every capture is a $boxh handle, bound immutably).
    #[test]
    fn boxed_capture_output_is_first_order_and_captures_no_mutable() {
        let src = "let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)";
        let core = desugar(&parse(src).0.unwrap());
        let d = defunc(&core).expect("lowers");
        // It lowers first-order (the ultimate structural check).
        assert!(crate::tm::lower_rxm(&d).is_ok(), "defunc'd boxing program must be first-order");
    }

    /// A purely imperative mutable (never captured by any lambda) is NOT boxed.
    #[test]
    fn uncaptured_mutable_is_not_boxed() {
        let src = "let mut n = 3; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc";
        let core = desugar(&parse(src).0.unwrap());
        // defunc is only invoked on higher-order fallback; here lower_rxm already handles it directly,
        // but defunc must still be identity-preserving if called: reference matches.
        let reference = crate::interp::eval(&core).unwrap();
        let d = defunc(&core).expect("a purely-imperative program (no higher-order construct) must defunc");
        assert_eq!(crate::interp::eval(&d).unwrap(), reference);
        // No mutable here is captured by any lambda, so NOTHING is boxed: the output is byte-for-byte
        // un-boxed — a loop counter never grows a box.
        assert!(!format!("{d:?}").contains("$box"), "an uncaptured loop counter must not be boxed:\n{d:?}");
    }

    /// End-to-end proof the whole box pipeline runs: `run_tm_fitted` defunctionalizes the headline boxing
    /// program, lowers the `$box*` ops to the BOX tape, simulates, and decodes to the SAME value the
    /// reference computes — `reference == TM` for mutable capture (λ cannot express it).
    #[test]
    fn boxed_mutable_capture_runs_reference_equals_tm() {
        use crate::tm::{TM_DEFAULT_CAPS, TmRun, Unary, decode_tape_reason, run_tm_fitted};
        let src = "let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)";
        let core = desugar(&parse(src).0.unwrap());
        let reference = crate::interp::eval(&core).unwrap();
        match run_tm_fitted(&core, &Unary::default(), TM_DEFAULT_CAPS).0 {
            TmRun::Ran { tapes } => assert_eq!(
                decode_tape_reason(&tapes, &reference, &Unary::default()).ok(),
                Some(reference.clone()),
                "reference vs TM disagree on boxed mutable capture"
            ),
            other => panic!("boxed capture must run to a value on the TM: {other:?}"),
        }
    }

    /// Two distinct value-lambdas capture the SAME mutable `n`; both must see the by-reference write
    /// (`n = 5`). They share the one box handle `$boxh0` — each closure carries it, each arm reads
    /// through it. `ap(a) + ap(b) = 5 + 5 = 10`, reference-exact and first-order.
    #[test]
    fn two_lambdas_capture_the_same_mutable_share_one_box() {
        defunc_preserves_and_lowers(
            "let mut n = 1; fn ap(f) { f(0) } let a = |x| x + n; let b = |y| y + n; n = 5; ap(a) + ap(b)",
        );
    }

    /// A boxed mutable that is ALSO used imperatively (read-modify-write `n = n + 5` on the box)
    /// between creation and the capturing call: the closure observes the imperative update through the
    /// shared cell. `g(10) = 10 + 5 = 15`, reference-exact and first-order.
    #[test]
    fn mutable_captured_and_mutated_imperatively_is_boxed() {
        defunc_preserves_and_lowers("let mut n = 0; fn ap(f) { f(10) } let g = |x| x + n; n = n + 5; ap(g)");
    }

    /// A boxed mutable whose NAME is ALSO reused as a lambda/fn PARAMETER cannot be boxed safely. The
    /// read/write interception (`box_handle.get(name)`) is keyed by NAME, so a param that shadows the
    /// boxed mutable would have its (never-boxed) reads rewritten to `$box_get($boxh)` — a handle NOT
    /// in scope inside that param's body — producing malformed `Ok` Core with a free `$boxh`. That
    /// violates the contract (accept ⟹ semantics-exact), so the program must degrade to `Unsupported`,
    /// never `Ok` with a free variable.
    #[test]
    fn boxed_mutable_reused_as_a_parameter_is_unsupported() {
        use crate::tm::lower_rxm::LowerError;
        // Both are well-typed programs the full pipeline evaluates to Int(14); a lambda param `n` (first
        // case) / fn param `n` (second case) shadows the outer boxed `let mut n`.
        for src in [
            "let mut n = 1; fn ap(g){g(0)} let f = |x| x + n; let t = |n| n + 1; n = 10; ap(f) + t(3)",
            "let mut n = 1; fn ap(g){g(0)} fn t(n){ n + 1 } let f = |x| x + n; n = 10; ap(f) + t(3)",
        ] {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "{src}: {ds:?}");
            let core = desugar(&prog.unwrap());
            // Sanity: these are meaningful programs the reference evaluates to 14 (0 + 10, plus 3 + 1).
            assert_eq!(crate::interp::eval(&core).unwrap(), crate::value::Value::Int(14), "{src}");
            // MUST be Unsupported — not `Ok` (with a free `$boxh0`), which would be a silent miscompile.
            assert!(
                matches!(defunc(&core), Err(LowerError::Unsupported { .. })),
                "a boxed mutable reused as a param must be Unsupported (not Ok with a free $boxh): {src}"
            );
        }
    }

    /// A boxed `let mut n` beside a root `fn n` of the same name runs because `rename_root_shadows`
    /// gives the two binders different names before the boxed-name guard checks for clashes.
    #[test]
    fn a_boxed_mutable_and_a_root_fn_of_its_name_run_apart() {
        // Well-typed, 0 diagnostics: the outer boxed `let mut n` (captured by `g`) shares its name with
        // the top-level `fn n`. Reference = ap(n) + g(5) = n(0) + (5 + 0) = 1 + 5 = 6.
        let src = "let mut n = 0; let g = |x| x + n; fn n(z) { z + 1 } fn ap(h) { h(0) } ap(n) + g(5)";
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "{src}: {ds:?}");
        let core = desugar(&prog.unwrap());
        let expected = crate::interp::eval(&core).unwrap();
        assert_eq!(expected, crate::value::Value::Int(6), "{src}");
        let out = defunc(&core).unwrap_or_else(|e| panic!("a boxed mutable and a root fn of its name must run: {e:?}"));
        let prog = crate::tm::lower_rxm(&out).expect("and then lower");
        match crate::tm::run_rxm(&prog, crate::tm::DEFAULT_CAPS) {
            crate::tm::RxmRun::Ran(o) => assert_eq!(crate::tm::decode_rxm_reason(&o, &expected).ok(), Some(expected)),
            other => panic!("did not run: {other:?}"),
        }
    }

    /// A boxed mutable below the root keeps its name, so one that shares it with a root `fn` still
    /// reaches the boxed-name guard's conservative refusal. Reference = n(0) + g(1) = 4.
    #[test]
    fn a_boxed_mutable_below_the_root_named_like_a_root_fn_is_unsupported() {
        use crate::tm::lower_rxm::LowerError;
        let src = "fn n(z) { z + 1 } fn f(y) { let mut n = y; let g = |x| x + n; g(1) } fn ap(h) { h(0) } ap(n) + f(2)";
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "{src}: {ds:?}");
        let core = desugar(&prog.unwrap());
        assert_eq!(crate::interp::eval(&core).unwrap(), crate::value::Value::Int(4), "{src}");
        assert!(
            matches!(defunc(&core), Err(LowerError::Unsupported { .. })),
            "a boxed mutable named like a root fn must be Unsupported: {src}"
        );
    }

    /// A closure calling a boxed mutable named like a builtin function calls the function the mutable holds,
    /// at the root, below it and from a closure made inside another: inside a closure's arm the box is bound
    /// under its handle, and a call of the mutable's name there must read the box rather than take the name
    /// for the builtin's. The reference answers 2, 2, 2, 2, 2 and 4.
    #[test]
    fn a_closure_calling_a_boxed_mutable_named_like_a_builtin_calls_the_mutable() {
        for src in [
            "fn ap(f, x) { f(x) } let mut head = |x| x + 1; let g = |y| head(y); ap(g, 1)",
            "fn ap(f, x) { f(x) } let mut tail = |x| x + 1; let g = |y| tail(y); ap(g, 1)",
            "fn ap(f, x) { f(x) } let mut cons = |a, b| a + b; let g = |y| cons(y, 1); ap(g, 1)",
            "fn ap(f, x) { f(x) } let mut is_empty = |x| x + 1; let g = |y| is_empty(y); ap(g, 1)",
            "fn ap(f, x) { f(x) } fn k(z) { let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) } k(1)",
            "fn ap(f, x) { f(x) } let mut head = |z| z + 1; let mk = |x| |y| head(y) + x; ap(mk(1), 2)",
        ] {
            defunc_preserves_and_lowers(src);
        }
    }

    /// Outside a boxed mutable's scope its name is still the builtin's: in another `fn`, and before the
    /// mutable's `let` in its own. A box looked up by name alone would turn these calls into reads of a box
    /// the call cannot see. The reference answers 8, 3 and 3.
    #[test]
    fn a_builtin_called_outside_a_boxed_mutables_scope_stays_the_builtin() {
        for src in [
            "fn ap(f, x) { f(x) } fn m(xs) { head(xs) } fn k(z) { let mut head = 5; let g = |x| x + head; head = 6; ap(g, z) } m([1]) + k(1)",
            "fn ap(f, x) { f(x) } fn m(xs) { head(xs) } fn k(z) { let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) } m([1]) + k(1)",
            "fn ap(f, x) { f(x) } fn k(z) { let r = head([z]); let mut head = |x| x + z; let g = |y| head(y); ap(g, 1) + r } k(1)",
        ] {
            defunc_preserves_and_lowers(src);
        }
    }

    #[test]
    fn nil_outside_a_boxed_mutables_scope_stays_the_empty_list() {
        for src in [
            "fn ap(g, v) { g(v) } { let mut nil = 1; }; fn empty(x) { nil } ap(empty, 1)",
            "fn ap(g, v) { g(v) } { let mut nil = 1; }; ap(|x| nil, 1)",
        ] {
            defunc_preserves_and_lowers(src);
        }
    }

    /// A closure made inside a closure reads the box the outer one captured: the outer arm binds the box under
    /// its handle, not the mutable's name, and the inner closure must capture it from there. The reference
    /// answers 8.
    #[test]
    fn a_closure_inside_a_closure_reads_the_box_the_outer_one_captured() {
        defunc_preserves_and_lowers(
            "fn ap(f, x) { f(x) } let mut n = 1; let mk = |x| |y| x + y + n; n = 5; ap(mk(1), 2)",
        );
    }

    /// The SOUND inner-`let`-shadowing-a-boxed-mutable case the `boxed_names` membership keying exists
    /// for. The inner immutable `let n = 5` shadows the outer boxed `let mut
    /// n`; because `collect_mutable_names` is name-based, `n ∈ boxed_names`, so the inner `let n` is
    /// boxed to a fresh `$boxh` that shadows the outer handle exactly as `n` shadows. The closure `f`
    /// captured the OUTER box (holding 1, un-reassigned here), so `ap(f) = 0 + 1 = 1`; the inner read
    /// sees 5; `5 + 1 = 6`. `n` is never a PARAMETER, so the parameter-name clash check must NOT reject
    /// this (only lets, not params, are boxed here).
    #[test]
    fn inner_let_shadowing_a_boxed_mutable_is_boxed_consistently() {
        let src = "let mut n = 1; fn ap(g){g(0)} let f = |x| x + n; { let n = 5; n + ap(f) }";
        let core = desugar(&parse(src).0.unwrap());
        let reference = crate::interp::eval(&core).unwrap();
        assert_eq!(reference, crate::value::Value::Int(6));
        let d = defunc(&core).expect("inner-let shadow of a boxed mutable must still box and lower");
        assert_eq!(crate::interp::eval(&d).unwrap(), reference); // reference(P) == reference(defunc(P))
    }

    /// THE EXHAUSTIVENESS INVARIANT: every id in `defunc`'s output is either an id that existed in the
    /// input (a construct carried through) or one `defunc` declared it minted (closure-dispatch
    /// scaffolding). Nothing in between — otherwise the step survey would bill TM cost to node ids that
    /// do not exist in the user's program.
    #[test]
    fn defunc_reports_exactly_the_ids_it_minted() {
        let core = desugar(
            &parse(
                "fn map(xs,f){ if is_empty(xs){nil}else{cons(f(head(xs)),map(tail(xs),f))} } fn add1(x){x+1} map([1,2],add1)",
            )
            .0
            .unwrap(),
        );
        let before = all_node_ids(&core);
        let (out, synthetic) = defunc_mapped(&core).expect("defuncs");
        let after = all_node_ids(&out);

        // Every id in the output is either one that existed before, or one declared synthetic.
        for id in &after {
            assert!(
                before.contains(id) || synthetic.contains(id),
                "id {id} is neither original nor declared synthetic"
            );
        }
        // The declared set must not claim ids that were already there.
        for id in &synthetic {
            assert!(!before.contains(id), "id {id} declared synthetic but existed in the input");
        }
        // A higher-order program genuinely needs scaffolding, so the set must be non-empty — otherwise
        // this test would pass vacuously against a `defunc` that minted nothing.
        //
        // NOTE the direction this test does NOT constrain: it is satisfied by a `defunc` that
        // preserves NOTHING (mint every node and all three assertions still hold), and by one that
        // recycles a DROPPED input id for a scaffolding node. Preservation is pinned positively, per
        // construct, by `defunc_pins_which_constructs_keep_their_identity` below.
        assert!(!synthetic.is_empty(), "defunc of a higher-order program minted no ids");
    }

    /// THE CLASSIFICATION ITSELF, pinned per construct. `defunc_reports_exactly_the_ids_it_minted`
    /// checks only that the two buckets TOGETHER cover the output; it cannot tell whether a given
    /// node landed in the right one, so on its own it admits a pass that mints everything. These
    /// assertions name the three judgement calls the classification rests on, so flipping any of them
    /// fails the build instead of silently re-billing a higher-order program's cost.
    #[test]
    fn defunc_pins_which_constructs_keep_their_identity() {
        let core = desugar(
            &parse(
                "fn map(xs,f){ if is_empty(xs){nil}else{cons(f(head(xs)),map(tail(xs),f))} } fn add1(x){x+1} map([1,2],add1)",
            )
            .0
            .unwrap(),
        );
        let letrec = |name: &'static str| {
            find_first(&core, &move |n| matches!(n, Core::LetRec { name: m, .. } if m.as_str() == name))
                .unwrap_or_else(|| panic!("the source defines `{name}`"))
        };
        let map_letrec_id = letrec("map").id();
        let add1 = letrec("add1");
        let add1_letrec_id = add1.id();
        let Core::LetRec { value, .. } = add1 else { panic!("a `fn` desugars to a LetRec") };
        let add1_lambda_id = value.id();
        // The user's higher-order call site. `f` is applied exactly once (its other occurrence,
        // `map(tail(xs), f)`, is an argument, not a callee), so this pins a unique node.
        let call_f_id = find_first(
            &core,
            &|n| matches!(n, Core::Apply(_, c, _) if matches!(c.as_ref(), Core::Var(_, v) if v == "f")),
        )
        .expect("`map` applies its `f` parameter")
        .id();

        let (out, synthetic) = defunc_mapped(&core).expect("defuncs");
        let after = all_node_ids(&out);

        // KEPT function: this IS the user's `fn map`, only with its body rewritten. `lower_rxm` bills
        // a function's per-call prologue (a `Mov` per parameter) and its `Ret` to the `LetRec`, and
        // those run on EVERY call — minting here would report a recursive user function's entire
        // frame cost as defunctionalization scaffolding.
        assert!(
            after.contains(&map_letrec_id),
            "kept fn `map` lost its LetRec identity: its whole per-call frame cost would bill to scaffolding"
        );
        // CALL SITE: the user wrote a call at `f(head(xs))`. It now routes through `$apply1`, but the
        // call is still theirs — mint it and every call site the user wrote reports zero cost, with
        // 100% of a `map`-heavy program landing in scaffolding.
        assert!(
            after.contains(&call_f_id),
            "the user's higher-order call site `f(head(xs))` lost its identity: calls the user wrote would report zero cost"
        );
        // VALUE-used function: `add1` is DISSOLVED into a dispatcher arm, so its own `fn` nodes must
        // not reappear.
        //
        // SCOPE, stated so nobody over-trusts this: these two assertions pin `add1`'s `LetRec` and
        // `Lambda` ids SPECIFICALLY. They do NOT close the general hazard of a scaffolding node
        // recycling some OTHER dropped input id — the value-mention `Var(add1)` that becomes
        // `cons(tag, $nil)`, or an unapplied lambda's body. Making the `cons(tag, $nil)` below carry the
        // dropped `Var(add1)` id instead of minting one still passes this whole module. Closing that
        // in general means asserting over the ENTIRE scaffolding set, a much larger test than the id
        // classification needs; this is a deliberate bound, not an oversight.
        assert!(
            !after.contains(&add1_letrec_id),
            "`add1` is used as a value and dropped, so its LetRec id must not appear in the output"
        );
        assert!(
            !after.contains(&add1_lambda_id),
            "`add1` is used as a value and dropped, so its Lambda id must not appear in the output"
        );
        // SCAFFOLDING, positively declared rather than merely absent from the input: the dispatcher's
        // tag test. `is_empty` is an `Apply`, so this `Eq` is the only one in the program.
        let tag_test_id = find_first(&out, &|n| matches!(n, Core::BinOp(_, BinOp::Eq, ..)))
            .expect("`$apply1` tests the closure tag")
            .id();
        assert!(
            synthetic.contains(&tag_test_id),
            "the `$apply1` tag test is closure-dispatch scaffolding and must be DECLARED synthetic"
        );
    }

    #[test]
    fn defunc_preserves_the_id_of_a_body_it_carried_through() {
        // `add1`'s `x + 1` survives defunctionalization as the dispatcher's callee body. Its BinOp node
        // must keep its original id, or the survey would bill user arithmetic to scaffolding.
        let core = desugar(
            &parse(
                "fn map(xs,f){ if is_empty(xs){nil}else{cons(f(head(xs)),map(tail(xs),f))} } fn add1(x){x+1} map([1,2],add1)",
            )
            .0
            .unwrap(),
        );
        let add_id = find_add_binop_id(&core).expect("the source has an Add BinOp");
        let (out, _) = defunc_mapped(&core).expect("defuncs");
        assert!(all_node_ids(&out).contains(&add_id), "the user's `x + 1` lost its identity through defunc");
    }

    /// A mutually recursive binding group survives defunctionalization: `ev`/`od` are BOTH mutually
    /// recursive AND higher-order (they take a continuation `k` and apply it), so `lower_rxm` alone
    /// reports `Unsupported` and the real pipeline routes the program through `defunc` — exactly the
    /// shape that reaches this pass.
    ///
    /// The two members contribute DIFFERENT arithmetic PER LEVEL (`+ 2` in `ev`, `+ 5` in `od`), not
    /// just different base constants: with `ev(4, id) == 1 + 5 + 2 + 5 + 2 == 15`, binding either body
    /// to the other's name gives 20, so a name<->body swap FAILS here instead of passing by symmetry
    /// (a constant-only difference can cancel out).
    #[test]
    fn a_binding_group_survives_defunctionalization() {
        let src = "fn ev(n,k){ if n == 0 { k(1) } else { od(n - 1, k) + 2 } } \
                   fn od(n,k){ if n == 0 { k(0) } else { ev(n - 1, k) + 5 } } \
                   fn id(x){ x } ev(4, id)";
        let core = crate::desugar::desugar(&crate::parser::parse(src).0.unwrap());
        // The premise: this program really is beyond the first-order backend on its own.
        assert!(
            matches!(crate::tm::lower_rxm(&core), Err(LowerError::Unsupported { .. })),
            "the test program must be higher-order enough that `lower_rxm` alone rejects it"
        );
        let out = defunc(&core).expect("a binding group must defunctionalize");
        let prog = crate::tm::lower_rxm(&out).expect("and then lower");
        let expected = crate::run(src).unwrap();
        assert_eq!(expected, crate::value::Value::Int(15), "the members' per-level arithmetic must differ");
        match crate::tm::run_rxm(&prog, crate::tm::DEFAULT_CAPS) {
            crate::tm::RxmRun::Ran(o) => assert_eq!(crate::tm::decode_rxm_reason(&o, &expected).ok(), Some(expected)),
            other => panic!("did not run: {other:?}"),
        }

        // Structurally: the group comes out a GROUP — both members under ONE binder, in source
        // order, and that binder carries the SOURCE group node's own id (the source map's claim that
        // a construct the user wrote keeps its identity through the pass). A nested chain would bind
        // whichever member came second too late for the first one's body.
        let is_group = |c: &Core| matches!(c, Core::LetRecGroup(..));
        let src_id = find_first(&core, &is_group).map(Core::id).expect("the source has a group");
        match find_first(&out, &is_group) {
            Some(Core::LetRecGroup(id, bindings, _)) => {
                let names: Vec<&str> = bindings.iter().map(|(n, _)| n.as_str()).collect();
                assert_eq!(names, ["ev", "od"], "both members, in source order, under one binder");
                assert_eq!(*id, src_id, "the re-emitted group must keep the source group's id");
            }
            _ => panic!("defunc must re-emit the group as ONE LetRecGroup:\n{out:?}"),
        }
        // And each member keeps its OWN `Lambda` id (never the group's, never a fresh one).
        let member_lambda_ids: Vec<NodeId> = match find_first(&core, &is_group) {
            Some(Core::LetRecGroup(_, bindings, _)) => bindings.iter().map(|(_, v)| v.id()).collect(),
            _ => Vec::new(),
        };
        let out_ids = all_node_ids(&out);
        for id in member_lambda_ids {
            assert!(out_ids.contains(&id), "member lambda {id} lost its identity through defunc");
        }
    }

    /// THREE members, not two: a group is a `Vec` of bindings, and two is the one length where
    /// "swap" and "reverse" and "rotate" are the same mistake. `p`/`q`/`r` each add a different
    /// amount per level (`+ 2`, `+ 5`, `+ 11`) over different bases (1, 0, 7). Reference == defunc'd,
    /// and the output lowers first-order.
    ///
    /// **`p(4, id)`, not `p(5, id)` — the ARGUMENT is what makes a permutation visible, not the
    /// constants.** A rotation permutes *which* constant lands at *which* level; when the walk
    /// consumes a whole number of laps, the multiset of constants summed — and the base body finally
    /// reached — are both unchanged, so the answer is identical.
    ///
    /// At `p(5, id)` one of the two rotations returns exactly the correct answer, so a test there
    /// would stay green under the n-ary-only mispairing it exists to catch; at `p(4, id)` every
    /// non-identity pairing differs.
    #[test]
    fn a_three_member_group_defuncs_and_agrees() {
        defunc_preserves_and_lowers(
            "fn p(n,k){ if n == 0 { k(1) } else { q(n - 1, k) + 2 } }\n\
             fn q(n,k){ if n == 0 { k(0) } else { r(n - 1, k) + 5 } }\n\
             fn r(n,k){ if n == 0 { k(7) } else { p(n - 1, k) + 11 } }\n\
             fn id(x){ x }\n p(4, id)",
        );
    }

    /// No output node id is DUPLICATED. Attributing a TM step to a node id is only meaningful if an
    /// id names one node: a duplicate would silently merge (or double-bill) two constructs' cost —
    /// the same misattribution the mapped pass exists to prevent, one level down. `defunc` INLINES
    /// bodies (a value-used function's body becomes a dispatcher arm), so duplication is a live
    /// hazard here, not a theoretical one. The corpus below includes a function both called-by-name
    /// and used-as-a-value (`sub`/`ap2`); it passes because that function's dispatcher arm FORWARDS to
    /// the kept subroutine (`sub($a1, $a2)`) rather than inlining a second copy of its body. If a
    /// future change made that arm duplicate the body, THIS is the test that would fail — with a
    /// duplicate id, not by silently doubling the arithmetic inside it.
    #[test]
    fn no_output_node_id_is_duplicated() {
        for src in [
            // A named function value (`add1`) dispatched through `$apply1`, plus a kept recursive `map`.
            "fn map(xs,f){ if is_empty(xs){nil}else{cons(f(head(xs)),map(tail(xs),f))} } fn add1(x){x+1} map([1,2],add1)",
            // Two value fns sharing one dispatcher (two arms, two tags).
            "fn ap(f, x) { f(x) } fn add1(x) { x + 1 } fn dbl(x) { x * 2 } ap(add1, 5) + ap(dbl, 5)",
            // An anonymous lambda capturing an immutable by value.
            "let n = 5; fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } [1, 2, 3].map(|x| x + n)",
            // A boxed mutable capture: `$box`/`$box_get`/`$box_set` rewrites over a `let mut`/`Assign`.
            "let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)",
            // Nested value-lambdas (currying): two anon closures, one inside the other's body.
            "fn ap(f, x) { f(x) } let add = |y| |z| y + z; ap(ap(add, 4), 5)",
            // A mutually recursive binding group: its members SHARE one source id (`Origin::Group`),
            // spent on exactly ONE `LetRecGroup` node in the output. The one case where a shared
            // source id is by design is also the one where duplicating it would go unnoticed.
            "fn ev(n,k){ if n == 0 { k(1) } else { od(n - 1, k) + 2 } } \
             fn od(n,k){ if n == 0 { k(0) } else { ev(n - 1, k) + 5 } } fn id(x){ x } ev(4, id)",
            // Two arities, so two dispatchers.
            "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
             fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }\n\
             fn add(a, b) { a + b }\n fn add1(x) { x + 1 }\n fold([3, 1, 2].map(add1), 0, add)",
            // The BOTH case: `sub` is called by name (`sub(9, 4)`) AND used as a value (`ap2(sub, ..)`),
            // so it is kept AND has a dispatcher arm. This is what makes item 3 of `Emitted`'s invariant
            // (see its doc comment) actually guarded — without this entry, nothing in this corpus
            // exercises the forwarding arm's id behaviour at all.
            "fn sub(a, b) { a - b } fn ap2(g, a, b) { g(a, b) } sub(9, 4) + ap2(sub, 10, 3)",
            // A lifted function used only as a value, its extra `k` in the closure env.
            "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } \
             fn scale(xs, k) { fn times(x) { x * k } map(xs, times) } scale([1, 2, 3], 2)",
            // A lifted BOTH function: its arm forwards its extra to the kept function, never a copy of it.
            "fn ap(g, v) { g(v) } fn p(k) { fn add(x) { x + k } add(1) + ap(add, 2) } p(10)",
            // A root BOTH function that reads a root `let`: its arm forwards the extra too.
            "let n = 5; fn f(x) { x + n } fn ap(g, x) { g(x) } f(1) + ap(f, 1)",
            // A cycle through a BOTH function's own dispatcher, emitted as one minted group.
            "fn inc(x) { x + 1 } fn t(g) { g(3) } fn ap(h, y) { h(y) } t(inc) + ap(t, inc)",
            // A cycle through a source group: the group's members and the dispatcher share one binder.
            "fn ap(f, x) { f(x) } fn a(n) { if n == 0 { 0 } else { ap(b, n - 1) } } \
             fn b(n) { if n == 0 { 1 } else { a(n - 1) } } a(4)",
        ] {
            let core = desugar(&parse(src).0.unwrap());
            // The premise: desugar itself hands out one id per node, so a duplicate in the output is
            // `defunc`'s doing and not inherited.
            assert_eq!(count_nodes(&core), all_node_ids(&core).len(), "INPUT has duplicate ids: {src}");
            let out = defunc(&core).expect("defuncs");
            assert_eq!(count_nodes(&out), all_node_ids(&out).len(), "OUTPUT has duplicate ids: {src}");
        }
    }

    /// A user `fn` named after a list builtin must not capture `defunc`'s own scaffolding:
    /// `lower_rxm` resolves a bound function before the builtin table, so the dispatcher's
    /// synthesized `head($clos)` tag test would resolve to the user's `head` and MISCOMPILE SILENTLY;
    /// the `$`-aliases avoid that.
    #[test]
    fn a_user_fn_named_like_a_builtin_does_not_capture_scaffolding() {
        for src in [
            "fn head(x) { x + 1 } fn ap(g, x) { g(x) } fn add1(y) { y + 1 } head(1) + ap(add1, 2)",
            "fn head(x) { x + 1 } fn ap(g, x) { g(x) } head(1) + ap(head, 2)",
            "fn cons(a, b) { a + b } fn ap2(g, a, b) { g(a, b) } cons(1, 2) + ap2(cons, 3, 4)",
            // NOT `"fn tail(x) { x + 1 } fn ap(g, x) { g(x) } tail(1) + ap(tail, 2)"`: that program is
            // VACUOUS — `tail` there is a NAMED value-fn, which never captures, so `tail1()` (the
            // helper that only fires to unpack a dispatched closure's non-empty env) is never invoked
            // and a `tail1` emitting bare `tail` would pass unnoticed. This entry adds a capturing
            // value-lambda (`|y| y + n`) at the SAME arity alongside the shadowing `fn tail`, so its
            // dispatcher arm actually calls `tail1()` while a real top-level `tail` binder exists to
            // collide with.
            "let n = 7; fn tail(x) { x + 1 } fn ap(g, y) { g(y) } tail(3) + ap(tail, 2) + ap(|y| y + n, 5)",
        ] {
            defunc_preserves_and_lowers(src);
        }
    }

    /// `$cons`/`$head`/`$tail`/`$is_empty` are in `BUILTIN_FNS` and `rewrite_value_name` takes `$nil`,
    /// because a tuple and a list comparison desugar to them (`desugar.rs`'s module doc) and a program holding
    /// one reaches `defunc` whenever it also uses a function as a value. Without them `defunc` refuses the alias
    /// calls as unbound and `$nil` as a free variable. A capturing lambda puts a projection inside a dispatcher
    /// arm, so the check covers a rewritten body as well as the top level.
    #[test]
    fn dollar_aliases_stay_direct_calls() {
        let src = "fn ap(g, x) { g(x) } let t = (1, 2); let (a, b) = t; \
                   if [a] != [b] { ap(|y| y + t.1, a) + b } else { 0 }";
        defunc_preserves_and_lowers(src);
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "{ds:?}");
        let d = defunc(&desugar(&prog.unwrap())).expect("defunc succeeds");
        let (mut calls, mut nils) = (BTreeSet::new(), 0);
        let mut stack = vec![&d];
        while let Some(node) = stack.pop() {
            if let Core::Apply(_, callee, _) = node
                && let Core::Var(_, name) = callee.as_ref()
                && name.starts_with('$')
            {
                calls.insert(name.as_str());
            }
            if let Core::Var(_, name) = node
                && name == "$nil"
            {
                nils += 1;
            }
            push_children(node, &mut stack);
        }
        for alias in ["$cons", "$head", "$tail", "$is_empty"] {
            assert!(calls.contains(alias), "no direct call to `{alias}` survived defunc: {calls:?}");
        }
        assert!(nils > 0, "no `$nil` value survived defunc");

        // The conversion aliases the `String` and `Nat` methods call, inside a program that also passes
        // closures, so defunc's own walk meets each of them.
        let src = "fn ap(g, x) { g(x) } ap(|s: String| s.len(), \"ab\") + \"7\".parse_nat() + ap(|n: Nat| n.to_string(), 3).len()";
        defunc_preserves_and_lowers(src);
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "{ds:?}");
        let d = defunc(&desugar(&prog.unwrap())).expect("defunc succeeds");
        let mut calls = BTreeSet::new();
        let mut stack = vec![&d];
        while let Some(node) = stack.pop() {
            if let Core::Apply(_, callee, _) = node
                && let Core::Var(_, name) = callee.as_ref()
                && name.starts_with('$')
            {
                calls.insert(name.as_str());
            }
            push_children(node, &mut stack);
        }
        for alias in ["$chars", "$string", "$code", "$char"] {
            assert!(calls.contains(alias), "no direct call to `{alias}` survived defunc: {calls:?}");
        }

        // Still refused as a VALUE: `fn ap(f) { f(1) } ap($head)`, hand-built since `$` cannot appear
        // in a source string.
        let mut g = NodeGen::default();
        let f_body =
            Core::Apply(g.fresh(), Box::new(Core::Var(g.fresh(), "f".to_string())), vec![Core::Nat(g.fresh(), 1)]);
        let ap_value = Core::Lambda(g.fresh(), vec!["f".to_string()].into(), Arc::new(f_body));
        let main = Core::Apply(
            g.fresh(),
            Box::new(Core::Var(g.fresh(), "ap".to_string())),
            vec![Core::Var(g.fresh(), "$head".to_string())],
        );
        let core =
            Core::LetRec { id: g.fresh(), name: "ap".to_string(), value: Box::new(ap_value), body: Box::new(main) };
        match defunc(&core) {
            Err(LowerError::Unsupported { what, .. }) => {
                assert!(
                    what.contains("used as a value") && what.contains("$head"),
                    "expected a builtin-as-value rejection naming `$head`, got: {what}"
                );
            }
            other => panic!("expected Unsupported, got: {other:?}"),
        }
    }

    /// `defunc` never synthesizes a call to a bare list builtin, `is_empty` included: a synthesized
    /// call names a `$` alias (`$is_empty` is `desugar`'s, for its comparison helpers), which a user
    /// `fn` cannot capture. A bare call in its output would reintroduce that capture, and this fails.
    #[test]
    fn defunc_synthesizes_no_unaliased_builtin_call() {
        for src in [
            "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
             fn add1(x) { x + 1 }\n\
             [3, 1, 2].map(add1)",
            // `tail1()` (the helper that emits a bare/aliased call to `tail`) only fires when a
            // DISPATCHED closure has a non-empty env to unpack (see `dispatcher`'s capture-unpacking
            // loop) — a NAMED value-fn like `add1` above never captures, so the demo above alone never
            // reaches it, and a mutation of `tail1` to emit any other name stays invisible. A capturing
            // value-lambda dispatched through `$apply1` (`|y| y + n`, closing over `n`) forces the arm
            // to actually bind from `$env`, so this entry is what makes the check below cover all
            // three helpers (`cons`/`head1`/`tail1`) rather than just two of them.
            "let n = 7; fn ap(g, x) { g(x) } ap(|y| y + n, 5)",
        ] {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "{ds:?}");
            let core = desugar(&prog.unwrap());
            let (d, synthetic) = defunc_mapped(&core).expect("defunc succeeds");
            // Every `Apply` of a bare list-builtin name in the output must come from a node the USER
            // wrote (not in `synthetic`). A synthesized one would be capturable.
            let mut stack = vec![&d];
            while let Some(node) = stack.pop() {
                if let Core::Apply(id, callee, _) = node
                    && let Core::Var(_, name) = callee.as_ref()
                    && matches!(name.as_str(), "cons" | "head" | "tail" | "is_empty")
                {
                    assert!(!synthetic.contains(id), "synthesized call to bare `{name}` at {id} is capturable");
                }
                // `nil` is a VALUE, not a call — the same hazard shows up as a bare `Var`, not an `Apply`
                // callee, so it gets its own check rather than being silently uncovered by the one above.
                if let Core::Var(id, name) = node
                    && name == "nil"
                {
                    assert!(!synthetic.contains(id), "synthesized bare `nil` at {id} is capturable");
                }
                push_children(node, &mut stack);
            }
        }
    }

    // --- `rename_root_shadows` ---------------------------------------------------------------------

    /// `rename_root_shadows` on `src`'s Core.
    fn root_renamed(src: &str) -> Option<Core> {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "{src}: {ds:?}");
        rename_root_shadows(&desugar(&prog.unwrap()))
    }

    /// The root chain's binder names, in chain order.
    fn root_binder_names(core: &Core) -> Vec<String> {
        let mut names = Vec::new();
        let mut cur = core;
        loop {
            match cur {
                Core::Let { name, body, .. } | Core::LetRec { name, body, .. } => {
                    names.push(name.clone());
                    cur = body;
                }
                Core::LetRecGroup(_, bindings, body) => {
                    names.extend(bindings.iter().map(|(name, _)| name.clone()));
                    cur = body;
                }
                _ => return names,
            }
        }
    }

    /// The `Lambda` body of the `fn` named `name`.
    fn root_fn_body<'a>(core: &'a Core, name: &str) -> &'a Core {
        let is_it = |c: &Core| matches!(c, Core::LetRec { name: n, .. } if n == name);
        let Some(Core::LetRec { value, .. }) = find_first(core, &is_it) else { panic!("no `fn {name}` in {core:?}") };
        let Core::Lambda(_, _, body) = value.as_ref() else { panic!("`fn {name}` is not a lambda") };
        body
    }

    /// A program in which no name means two things at the root comes back `None`, so this step hands
    /// `defunc` its input as it was. A root `fn` named like a builtin counts as one meaning when nothing
    /// calls the builtin, and a list literal, which desugars to `$cons` and `$nil`, is no use of `cons` or
    /// `nil`. The programs are those of `a_user_fn_named_like_a_builtin_does_not_capture_scaffolding`
    /// and `map_over_a_list_defuncs_and_agrees`, and two root tuple patterns, which bind `$match{n}` once per
    /// pattern and `$part{n}` once per part read twice.
    #[test]
    fn a_root_that_shadows_nothing_is_left_alone() {
        for src in [
            "fn head(x) { x + 1 } fn ap(g, x) { g(x) } fn add1(y) { y + 1 } head(1) + ap(add1, 2)",
            "fn head(x) { x + 1 } fn ap(g, x) { g(x) } head(1) + ap(head, 2)",
            "fn cons(a, b) { a + b } fn ap2(g, a, b) { g(a, b) } cons(1, 2) + ap2(cons, 3, 4)",
            "let n = 7; fn tail(x) { x + 1 } fn ap(g, y) { g(y) } tail(3) + ap(tail, 2) + ap(|y| y + n, 5)",
            "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
             fn add1(x) { x + 1 }\n\
             [3, 1, 2].map(add1)",
            "fn ap(g, x) { g(x) } let (a, b) = (1, 2); let (c, d) = (a + 10, b); ap(|y| y + c, d)",
        ] {
            assert!(root_renamed(src).is_none(), "nothing at the root of this program means two things: {src}");
        }
    }

    /// Two root `fn`s of one name, in different runs, are numbered from 1 in source order, and each call
    /// follows the binder the reference's scope gives it: `twice` calls the first `ap`, main the second.
    #[test]
    fn two_root_fns_of_one_name_are_numbered_from_one() {
        let src = "fn ap(f, x) { f(x) } fn twice(f, x) { ap(f, ap(f, x)) } let k = 0; \
                   fn ap(f, x) { f(x) * 10 } fn inc(x) { x + 1 } twice(inc, 1) + ap(inc, 1)";
        let out = root_renamed(src).expect("`ap` has two meanings");
        assert_eq!(root_binder_names(&out), ["ap$1", "twice", "k", "ap$2", "inc"]);
        assert_eq!(count_calls_to(root_fn_body(&out, "twice"), "ap$1"), 2, "`twice` calls the first `ap`");
        assert_eq!(count_calls_to(&out, "ap$2"), 1, "main calls the second `ap`");
        assert_eq!(count_calls_to(&out, "ap"), 0, "no call is left on the bare name");
    }

    /// A root `fn` named like a builtin that an earlier `fn` calls: the user's `head` becomes `head$1`,
    /// and `map`'s body still calls the builtin `head`.
    #[test]
    fn a_root_fn_named_like_a_called_builtin_is_respelled_and_the_builtin_kept() {
        let src = "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } \
                   let k = 0; fn head(x) { x + 10 } [1, 2].map(|x| x * 10)";
        let out = root_renamed(src).expect("`head` has two meanings");
        assert_eq!(root_binder_names(&out), ["map", "k", "head$1"]);
        assert_eq!(count_calls_to(root_fn_body(&out, "map"), "head"), 1, "`map` still calls the builtin");
        assert_eq!(count_calls_to(&out, "head$1"), 0, "nothing in this program calls the user's `head`");
    }

    // --- root functions after statements ----------------------------------------------------------

    /// A `fn` after a statement or an `assert` defuncs as a leading one does: past a call, through a
    /// group past an assignment, dead, past an `assert`, and in the `else` of a final `if` whose `then`
    /// panics. The dead one is dropped, not re-emitted.
    #[test]
    fn a_root_fn_after_a_statement_defuncs_and_agrees() {
        for src in [
            "fn a(x) { x } a(1); fn b(f) { f(1) } b(a)",
            "let mut k = 3; k = k + 1; fn even(n) { if n == 0 { true } else { odd(n - 1) } } \
             fn odd(n) { if n == 0 { false } else { even(n - 1) } } fn pick(p, x) { if p(x) { 1 } else { 0 } } \
             pick(even, k) * 10 + pick(odd, k)",
            "fn ap(g, v) { g(v) } ap(|x| x, 1); fn inc(x) { x + 1 }",
            "fn ap(g, v) { g(v) } assert(ap(|x| x, true)); fn inc(x) { x + 1 } ap(inc, 2)",
            "fn ap(g, v) { g(v) } let n = 3; if n == 0 { panic(\"zero\") } else { fn inc(x) { x + 1 } ap(inc, n) }",
        ] {
            defunc_preserves_and_lowers(src);
        }
        let (prog, ds) = parse("fn ap(g, v) { g(v) } ap(|x| x, 1); fn inc(x) { x + 1 }");
        assert!(ds.is_empty(), "{ds:?}");
        let d = defunc(&desugar(&prog.unwrap())).expect("defunc succeeds");
        let is_inc = |c: &Core| matches!(c, Core::LetRec { name, .. } if name == "inc");
        assert!(find_first(&d, &is_inc).is_none(), "the unused `inc` was re-emitted: {d:?}");
    }

    /// The spine goes on past a fault in EITHER branch: `If(c, Fail, LetRec(f, ..))`, built by hand so
    /// the shape is fixed whatever desugar does with the source. `f` is collected once, and `defunc`
    /// hoists it and runs.
    #[test]
    fn a_fn_past_a_then_branch_fault_is_collected_once() {
        let mut g = NodeGen::default();
        let x = |g: &mut NodeGen| Core::Var(g.fresh(), "x".to_string());
        let body = Core::BinOp(g.fresh(), BinOp::Add, Box::new(x(&mut g)), Box::new(Core::Nat(g.fresh(), 1)));
        let lam = Core::Lambda(g.fresh(), vec!["x".to_string()].into(), Arc::new(body));
        let call =
            Core::Apply(g.fresh(), Box::new(Core::Var(g.fresh(), "f".to_string())), vec![Core::Nat(g.fresh(), 2)]);
        let letrec = Core::LetRec { id: g.fresh(), name: "f".to_string(), value: Box::new(lam), body: Box::new(call) };
        let fail = Core::Fail(g.fresh(), "no".to_string());
        let core = Core::If(g.fresh(), Box::new(Core::Bool(g.fresh(), false)), Box::new(fail), Box::new(letrec));

        let (lets, funcs, main) = peel(&core).expect("peels");
        assert!(lets.is_empty() && funcs.is_empty(), "`peel` stops at the `If`");
        let spine = hoist_spine(main).expect("walks");
        let names: Vec<&str> = spine.funcs.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["f"], "the spine collects `f` once");
        assert_eq!(spine.binders.len(), 1);

        let d = defunc(&core).expect("defunc succeeds");
        assert_eq!(crate::interp::eval(&d).ok(), crate::interp::eval(&core).ok(), "defunc changed the value");
        crate::tm::lower_rxm::lower_rxm(&d).unwrap_or_else(|e| panic!("must lower first-order: {e:?}"));
    }

    /// `peel` and the spine walk partition the root: the native corpus's captured-`n` `map` program
    /// binds `n` and `map` before main, so the walk from `peel`'s split collects nothing more, and
    /// `defunc` emits `map` once. A walk from the Core root would collect `map` twice.
    #[test]
    fn a_leading_fn_is_not_collected_again() {
        let src = "let n = 5; fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } \
                   [1, 2, 3].map(|x| x + n)";
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "{ds:?}");
        let core = desugar(&prog.unwrap());
        let (_, funcs, main) = peel(&core).expect("peels");
        let spine = hoist_spine(main).expect("walks");
        let names: Vec<&str> = funcs.iter().chain(&spine.funcs).map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["map"], "each root function is collected once");
        let d = defunc(&core).expect("defunc succeeds");
        let is_map = |c: &Core| matches!(c, Core::LetRec { name, .. } if name == "map");
        let mut maps = 0;
        let mut stack = vec![&d];
        while let Some(node) = stack.pop() {
            maps += usize::from(is_map(node));
            push_children(node, &mut stack);
        }
        assert_eq!(maps, 1, "`map` is emitted once: {d:?}");
    }

    /// The root binder names along the spine, statements and fault tests stepped over.
    fn spine_binder_names(core: &Core) -> Vec<String> {
        let mut names = Vec::new();
        let mut cur = Some(core);
        while let Some(node) = cur {
            match node {
                Core::Let { name, .. } | Core::LetRec { name, .. } => names.push(name.clone()),
                Core::LetRecGroup(_, bindings, _) => names.extend(bindings.iter().map(|(name, _)| name.clone())),
                _ => {}
            }
            cur = spine_next(node);
        }
        names
    }

    /// A root `fn head` after an assignment that calls the builtin `head`: the assignment, a `Seq`'s
    /// first part, still counts as a use of the builtin, so the user's `head` becomes `head$1` and the
    /// assignment keeps calling the builtin. The renamed Core gives the reference's value.
    #[test]
    fn a_root_fn_after_a_statement_is_respelled_apart_from_the_builtin() {
        let src = "let mut r = 0; r = head([3, 4]); fn head(x) { x + 10 } fn ap(g, v) { g(v) } ap(head, r)";
        let out = root_renamed(src).expect("`head` has two meanings");
        assert_eq!(spine_binder_names(&out), ["r", "head$1", "ap"]);
        assert_eq!(count_calls_to(&out, "head"), 1, "the assignment still calls the builtin");
        let reads_user_head = |c: &Core| matches!(c, Core::Var(_, name) if name == "head$1");
        assert!(find_first(&out, &reads_user_head).is_some(), "main passes the user's `head`");
        assert_eq!(crate::interp::eval(&out).ok(), crate::run(src).ok(), "the renamed Core's value");
        assert_eq!(crate::run(src).ok(), Some(crate::value::Value::Int(13)));
    }
}
