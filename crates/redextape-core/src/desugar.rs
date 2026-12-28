//! Surface AST -> Core AST. Reduces sugar: UFCS method calls, list literals, tuples, `match` and tuple
//! patterns, `&&`, `||` and `!` (each an `if`), `for` loops, early exits, `assert`, and the block/statement structure.
//! Assumes the program has
//! already parsed and typechecked, and reads the operand type of each `==` and `!=` from the
//! typechecker (`typeck::node_types`) to lower a comparison of `Bool`s, strings, lists or tuples.
//!
//! A list, string or tuple literal is a cons list built from the `$`-prefixed aliases `$cons` and `$nil`, and a
//! projection reads one with `$head` and `$tail`, rather than the bare builtin names: `$` is unforgeable in source, so
//! a user `let nil` or `fn cons` cannot capture a literal, nor a user `fn head` a projection.
//!
//! # Early exits
//!
//! `break`, `continue` and `return` lower to the `if`s and `while`s a person would write without
//! them, so no backend sees an exit. The fold in `lower_items_at` knows, through `Cx`, which loop
//! and which fn or closure each exit leaves, and whether anything of that target runs after the
//! item. Then:
//!
//! 1. An item with no exit lowers as it always did, so a program without exits keeps its Core.
//! 2. An item that always exits drops the items after it.
//! 3. A guard clause, an `if` whose branches all always exit but one that has no exit at all,
//!    takes the rest of its block into that one: `If(c, A', Seq(F', rest))`. No flag is tested. A
//!    `let … else` is one wherever it stands: `If(test, names around rest, E')`.
//! 4. Any other item that may exit is followed by a guard, `Seq(S', If(flag, v, rest))` per flag
//!    S may set (`guard_at`): `v` is `$head($return{f})` outside loops and `Unit` inside them.
//! 5. With nothing of its target after it, `return e` is `e` and `continue` is `Unit`; otherwise
//!    `$return{f} = $cons(e, $nil)` and `$continue{n} = true`. `break` always sets `$break{n}`, and so
//!    does a labelled `continue` its loop's flag when it crosses a loop, which has to stop first.
//! 6. A flag exists only when set: `let mut $break{n}` and `$continue{n}` wrap the loop alone, and
//!    `let mut $return{f} = $nil` opens the body. `n` is the `While`'s id, `f` the `Lambda`'s.
//! 7. A loop's test reads `$break{n}`, then `$is_empty($return{f})` for a `return` inside it and the flag of
//!    each labelled exit inside it for a loop around it, then its condition, which is not evaluated again
//!    once an exit is pending.
//! 8. `while` and `for` share `loop_at`; a `for` hands it the step that runs after the body.
//! 9. An exit outside a control position lowers as `Expr::Error` does: `exits::check` refused it.
//!
//! # Patterns
//!
//! A `match` lowers arm by arm: `let $match{n} = scrutinee;` then `if test1 { body1 } else if ...`, each test
//! and each body's bindings reading the scrutinee's parts through `$head`, `$tail` and `$is_empty`, a part read
//! twice bound once to `$part{n}`. Arms the checker proves unreachable are dropped, and a last arm that covers
//! the rest is not tested. No new Core node is needed.
//!
//! # Enums
//!
//! A value of an `enum` is the cons list `$cons(tag, fields)`, its variant's zero-based position in
//! the declaration first, then its fields: `Option::Some(3)` is `$cons(1, $cons(3, $nil))` and
//! `Option::None` is `$cons(0, $nil)`. A path called with its fields builds that list in place; a path
//! that is not called is the value itself when its variant has no fields, and otherwise the function
//! `|$f0, ...| $cons(tag, $cons($f0, ...))`. The declaration lowers to nothing. No new Core node is needed.
//!
//! # Records
//!
//! A record is the cons list of its fields in declaration order, so a literal builds one as a tuple is built
//! and `p.x` reads one as `p.0` does, finding `x`'s place from the record type the checker recorded there
//! (`TypedSite::Field`). A literal evaluates its written values in written order, then its base: when that is
//! not declaration order, each value is first bound to `$field{n}` and the base to `$base{n}`. `p.x.y = e`
//! binds `e` to `$rhs{n}`, then stores into `p` a rebuilt copy of it. The fields one record gives another
//! are read along one chain of `$tail`s, a step two reads share bound to `$spine{n}`.
//!
//! # Standard library
//!
//! A method call no binding in scope answers, and a range, reach the standard library
//! (`library.rs`): `include_library` binds the functions the program uses, and what they reach,
//! around the whole program under their `$` names.

use crate::ast::{
    self, Block, ExitLabel, ExitTarget, Expr, FieldInit, FieldPat, MatchArm, MatchForm, Param, Pattern, PatternKind,
    Program, RangeEnd, RangeValue, Stmt, crossed, fn_run_at,
};
use crate::core::{BinOp, Core, NodeGen, NodeId, Shape};
use crate::language::Language;
use crate::library::{self, Library};
use crate::pattern::Sums;
use crate::span::Span;
use crate::ty::{MAX_INSTANTIATION_WORK, MAX_TY_DEPTH, Ty, TyDefKind, TyDefs, TypeVars, reserve_type, subst_params};
use crate::typeck::{Inferred, NodeTypes, TypedSite, node_types_and_defs};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::sync::Arc;

/// The text a bare `assert(c)` faults with. It does not quote `c`: the backends carry a message, not
/// the source, and a front-end's printing of `c` would put one spelling into every backend's output.
pub const ASSERTION_FAILED: &str = "assertion failed";

/// `desugar`, plus the span each minted `NodeId` came from — §5.4's third leg.
///
/// A SYNTHESIZED NODE'S SPAN ANSWERS "WHAT DID THE USER WRITE THAT PRODUCED THIS NODE" — that is the
/// rule's PURPOSE, and everything below serves it. Desugaring mints ids that correspond to no source
/// text: the `Core::Unit` standing for a tail-less block's value, the scaffolding inside a
/// `LetRecGroup`. `None` would leave holes precisely where the interesting lowering happened, which is
/// the opposite of what a highlighter wants; `None` is a highlighter's report of nothing, and there is
/// always an answer here. This is a deliberate difference from `node_to_tm`, which DOES say nothing
/// where the lowering said nothing — that map answers "which states did this node emit", and the honest
/// answer is sometimes none.
///
/// MECHANICALLY, the answer is usually the nearest enclosing expression: the construct that caused a
/// synthesized node is, in the ordinary case, whatever surrounds it. But "nearest enclosing" is a means
/// to the purpose above, not the purpose itself, and the two diverge for a list literal's `$cons` cells:
/// mechanically each cell is a CHILD of the literal, so "nearest enclosing" would point every cell at
/// the whole literal. The honest answer to "what produced this cell" is not the literal as a whole,
/// though — it is the one element the cell exists for. So the i-th `$cons` cell takes the i-th element's
/// own span; `$nil` keeps the literal's span, since it marks the literal's END rather than any element.
/// See `Expr::List`'s arm in `lower_expr_at`.
#[must_use]
pub fn desugar_mapped(program: &Program) -> (Core, Vec<(NodeId, Span)>) {
    let _sums = SumsInScope::enter(Sums::of(program));
    let (types, defs) = node_types_and_defs(program);
    lower_program(program, &types, &defs)
}

/// `desugar_mapped`, lowering by an inference run the caller already made over this same `program`
/// (`typeck::infer`) rather than inferring it again.
#[must_use]
pub(crate) fn desugar_mapped_inferred(program: &Program, inferred: &Inferred) -> (Core, Vec<(NodeId, Span)>) {
    let _sums = SumsInScope::enter(Sums::of(program));
    let (types, defs) = inferred.tables();
    lower_program(program, types, defs)
}

#[cfg(test)]
thread_local! {
    /// How many programs this thread has lowered to `Core`, so a test can check that a diagnostics path lowers none.
    pub(crate) static LOWERINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What both `desugar_mapped`s do once they hold the program's types, inside its `SumsInScope`.
fn lower_program(program: &Program, types: &NodeTypes, defs: &TyDefs) -> (Core, Vec<(NodeId, Span)>) {
    #[cfg(test)]
    LOWERINGS.with(|n| n.set(n.get() + 1));
    let mut g = Lower::new(program, types, defs);
    let mut spans = Vec::new();
    let core = lower_block_at(&mut g, &program.block, &mut spans);
    g.demands = false;
    let mut core = include_library(&mut g, core, &spans, library::of(program.language, program.curried));
    if types.iter().any(|((_, site), ty)| *site == TypedSite::Operands && *ty != Ty::Nat) {
        core = lower_typed_eq(&mut g, core, &mut spans);
    }
    number_demands(&mut g, &mut core, &mut spans);
    (core, spans)
}

/// The id a `Demand` carries until `number_demands` gives it its own.
const UNNUMBERED: NodeId = NodeId::MAX;

/// `core`, the lowered `value`, in a `Demand` with the shape of `value`'s type, when `value` may fault and
/// λ can walk that shape: the λ-calculus then reads the whole value before it goes on, so a fault in it is
/// the answer there as on the other legs, even when nothing else reads the value. Every other leg runs
/// `core` as written. The `Demand` is numbered once the whole program is lowered (`number_demands`), so
/// adding it moves no other node's id.
fn demand_at(g: &Lower<'_>, value: &Expr, core: Core) -> Core {
    if !g.demands || !value_may_fault(g, value) {
        return core;
    }
    let Some(ty) = g.types.get(&(value.span(), TypedSite::Value)) else { return core };
    match shape_of(ty, g.defs) {
        Shape::Opaque => core,
        shape => Core::Demand(UNNUMBERED, shape, Box::new(core)),
    }
}

/// Whether working out `value` may fault or not finish: a call, a division by what may be zero, a block,
/// a `match`, anything that is not built from values alone. A value built only from literals, names,
/// functions and the parts of other such values cannot, so it needs no `Demand`. Nor does one the builtin
/// `cons` builds from such values, as `xs = cons(i, xs)` does: a loop that builds a list would otherwise
/// walk the whole list again on every turn.
fn value_may_fault(g: &Lower<'_>, value: &Expr) -> bool {
    let mut work = vec![value];
    while let Some(expr) = work.pop() {
        match expr {
            Expr::Nat { .. }
            | Expr::IntConst { .. }
            | Expr::Bool { .. }
            | Expr::Var { .. }
            | Expr::Char { .. }
            | Expr::Str { .. }
            | Expr::Lambda { .. }
            | Expr::Qualified { .. } => {}
            Expr::Neg { operand, .. } => {
                if !matches!(operand.unannotated(), Expr::Nat { .. }) {
                    return true;
                }
            }
            Expr::Cast { target, operand, span } => {
                let same = matches!(
                    (target, g.types.get(&(*span, TypedSite::Cast))),
                    (ast::CastTarget::Int, Some(Ty::Int)) | (ast::CastTarget::Nat, Some(Ty::Nat))
                );
                if !same {
                    return true;
                }
                work.push(operand);
            }
            Expr::List { items, .. } | Expr::Tuple { items, .. } => work.extend(items),
            Expr::Cons { head, tail, .. } => work.extend([head.as_ref(), tail.as_ref()]),
            Expr::Call { callee, args, .. }
                if matches!(callee.unannotated(), Expr::Var { name, .. } if name == "cons") && !g.binds_cons() =>
            {
                work.extend(args);
            }
            Expr::Project { recv, .. } | Expr::Field { recv, .. } => work.push(recv),
            Expr::Not { operand, .. } | Expr::Annotated { operand, .. } => work.push(operand),
            Expr::RecordLit { fields, base, .. } => {
                work.extend(fields.iter().map(|f| &f.value));
                work.extend(base.as_deref());
            }
            Expr::If { cond, then_blk, else_blk: Some(else_blk), .. }
                if then_blk.stmts.is_empty() && else_blk.stmts.is_empty() =>
            {
                work.push(cond);
                work.extend(then_blk.tail.as_deref());
                work.extend(else_blk.tail.as_deref());
            }
            Expr::Binary { op, lhs, rhs, span } => {
                if division_may_fault(*op, rhs)
                    || (matches!(
                        op,
                        crate::ast::BinOp::Add
                            | crate::ast::BinOp::Sub
                            | crate::ast::BinOp::Mul
                            | crate::ast::BinOp::Div
                            | crate::ast::BinOp::Mod
                    ) && g.types.get(&(*span, TypedSite::Operands)) == Some(&Ty::Int))
                {
                    return true;
                }
                work.extend([lhs.as_ref(), rhs.as_ref()]);
            }
            _ => return true,
        }
    }
    false
}

/// `core`, a loop's lowered test, in a `Demand` when the test may fault. λ reads the test on every turn
/// anyway, so the `Demand` walks nothing new. It makes the region around the loop one that may fault, which
/// works out every store in it (`lambda/lower.rs`) and so runs the loop though nothing reads what it assigns.
/// A loop whose test cannot fault, such as `while true`, is left for its store's reads, unless one is certain
/// (`lambda/stores.rs`), as on every leg a loop that never ends is no error.
fn demand_test(g: &Lower<'_>, test: &Expr, core: Core) -> Core {
    if g.demands && value_may_fault(g, test) { Core::Demand(UNNUMBERED, Shape::Bool, Box::new(core)) } else { core }
}

/// How many shape nodes `shape_of` builds before it gives up on the rest, which it leaves `Opaque`: a type
/// whose definition grows its own arguments (`Nest<T>` holding a `Nest<List<T>>`) has no end, and a large
/// one would build a large walk for every value of it.
const MAX_SHAPE_NODES: usize = 64;

/// The shape λ walks a value of type `ty` in, with `defs` for the types it names. A function and a type
/// variable are `Opaque`: λ cannot check a function without calling it, nor a value whose type the program
/// leaves open. A declared type is a `Fix`, so that a recursive one refers back to itself by `Back`.
fn shape_of(ty: &Ty, defs: &TyDefs) -> Shape {
    fn go(ty: &Ty, defs: &TyDefs, open: &mut Vec<(String, Vec<Ty>)>, left: &mut usize) -> Shape {
        if *left == 0 {
            return Shape::Opaque;
        }
        *left -= 1;
        match ty {
            Ty::Nat | Ty::Char | Ty::Unit => Shape::Nat,
            Ty::Int => Shape::Int,
            Ty::Bool => Shape::Bool,
            Ty::String => Shape::List(Box::new(Shape::Nat)),
            Ty::List(elem) => Shape::List(Box::new(go(elem, defs, open, left))),
            Ty::Tuple(parts) => Shape::Cells(parts.iter().map(|p| go(p, defs, open, left)).collect()),
            Ty::WithDefs(_, ty) => go(ty, defs, open, left),
            Ty::Fun(..) | Ty::Var(_) => Shape::Opaque,
            Ty::Named(name, args) => {
                if let Some(at) = open.iter().rposition(|(n, a)| n == name && a == args) {
                    // `open` is never longer than `MAX_SHAPE_NODES`, so the count fits.
                    #[allow(clippy::cast_possible_truncation)]
                    return Shape::Back((open.len() - 1 - at) as u32);
                }
                let Some(def) = defs.get(name) else { return Shape::Opaque };
                open.push((name.clone(), args.clone()));
                let mut field = |t: &Ty| go(&subst_params(t, args), defs, open, left);
                let body = match &def.kind {
                    TyDefKind::Sum(variants) => {
                        Shape::Sum(variants.iter().map(|(_, fields)| fields.iter().map(&mut field).collect()).collect())
                    }
                    TyDefKind::Record(fields) => Shape::Cells(fields.iter().map(|(_, t)| field(t)).collect()),
                };
                open.pop();
                Shape::Fix(Box::new(body))
            }
        }
    }
    go(ty, defs, &mut Vec::new(), &mut { MAX_SHAPE_NODES })
}

/// Give every `Demand` in `core` an id of its own, after every other node's, with the span of the value
/// it wraps.
fn number_demands(g: &mut Lower<'_>, core: &mut Core, spans: &mut Vec<(NodeId, Span)>) {
    let mut span_of: Option<HashMap<NodeId, Span>> = None;
    let mut work: Vec<&mut Core> = vec![core];
    while let Some(node) = work.pop() {
        if let Core::Demand(id, _, inner) = node
            && *id == UNNUMBERED
        {
            let span_of = span_of.get_or_insert_with(|| spans.iter().copied().collect());
            let span = span_of.get(&inner.id()).copied();
            *id = g.fresh();
            if let Some(span) = span {
                spans.push((*id, span));
            }
        }
        push_children_mut(node, &mut work);
    }
}

/// What lowering carries down: the source of ids, the type the checker resolved at each typed site, the
/// types the program declares, and each declared record's field names in declaration order.
struct Lower<'t> {
    g: NodeGen,
    types: &'t NodeTypes,
    /// From the same inference run as `types`, so a comparison reads the fields of the very types the
    /// checker accepted it at.
    defs: &'t TyDefs,
    records: HashMap<String, Vec<String>>,
    program: &'t Program,
    /// `assigned_names(program)`, walked on the first `is_assigned`: only a call with an exit in an
    /// argument asks, so most programs never pay for the walk.
    assigned: std::cell::OnceCell<BTreeSet<String>>,
    /// `ctl_table` of the program, built on the first `needs_ctl`.
    ctl: std::cell::OnceCell<HashMap<*const Expr, Ctl>>,
    /// A `ctl_table` for each expression lowering built that is being lowered now, innermost last: see
    /// `with_owned`.
    owned: Vec<HashMap<*const Expr, Ctl>>,
    /// The `While` id of each loop whose body is being lowered, innermost last, which a labelled exit's count
    /// indexes. A closure or `fn` in between needs no mark: no exit's count reaches past one.
    loops: Vec<NodeId>,
    /// Whether a value that may fault is wrapped in a `Demand` (see `demand_at`). Off while the library's
    /// functions lower: their spans are not the program's, so the program's types say nothing of them.
    demands: bool,
    /// Whether the program binds a `cons` of its own, worked out on the first `binds_cons`.
    binds_cons: std::cell::OnceCell<bool>,
}

impl<'t> Lower<'t> {
    /// Remember each record's field order for lowering to cons cells.
    fn new(program: &'t Program, types: &'t NodeTypes, defs: &'t TyDefs) -> Self {
        let mut records = HashMap::new();
        for stmt in &program.block.stmts {
            if let Stmt::RecordType { name, fields, .. } = stmt {
                records.entry(name.clone()).or_insert_with(|| fields.iter().map(|f| f.name.clone()).collect());
            }
        }
        Lower {
            g: NodeGen::default(),
            types,
            defs,
            records,
            program,
            assigned: std::cell::OnceCell::new(),
            ctl: std::cell::OnceCell::new(),
            owned: Vec::new(),
            loops: Vec::new(),
            demands: true,
            binds_cons: std::cell::OnceCell::new(),
        }
    }

    /// The `While` id of the loop an exit with this label is for, and whether its `break` carries a value.
    /// `None` for an exit `exits::check` refused.
    fn exit_loop(&self, cx: Cx, label: Option<&ExitLabel>) -> Option<(NodeId, bool)> {
        match label.map(|l| l.target) {
            None => Some((cx.loop_id?, cx.loop_value)),
            Some(ExitTarget::Loop { crossed, takes_value }) => {
                Some((*self.loops.iter().rev().nth(crossed as usize)?, takes_value))
            }
            Some(_) => None,
        }
    }

    /// `e`'s `Ctl`. The tables hold expressions by address, which stay put: the program's because `program`
    /// is borrowed for as long as `self` lives, and those `with_owned` adds because their roots are
    /// borrowed until it takes them out again. An expression in neither (a library body) is worked out on
    /// its own.
    fn ctl(&self, e: &Expr) -> Ctl {
        let key = std::ptr::from_ref(e);
        if let Some(&ctl) = self.program_ctl().get(&key) {
            return ctl;
        }
        if let Some(&ctl) = self.owned.iter().rev().find_map(|t| t.get(&key)) {
            return ctl;
        }
        ctl_table(vec![(e, Reach::ALL)]).get(&key).copied().unwrap_or_default()
    }

    fn program_ctl(&self) -> &HashMap<*const Expr, Ctl> {
        self.ctl.get_or_init(|| {
            let mut roots = Vec::new();
            block_children(&self.program.block, Reach::ALL, &mut roots);
            ctl_table(roots)
        })
    }

    /// `f`, with every expression under `roots` in a table `ctl` reads. A root lowering built (what
    /// `lower_val_at` leaves, holding copied parts and closures) is about to be lowered, which asks
    /// `needs_ctl` at every level of it: one walk here, where each question would otherwise walk what is
    /// under it again. A root the program's table holds needs none.
    fn with_owned<R>(&mut self, roots: &[&Expr], f: impl FnOnce(&mut Self) -> R) -> R {
        let built: Vec<(&Expr, Reach)> = roots
            .iter()
            .filter(|&&e| !self.program_ctl().contains_key(&std::ptr::from_ref(e)))
            .map(|&e| (e, Reach::ALL))
            .collect();
        if built.is_empty() {
            return f(self);
        }
        self.owned.push(ctl_table(built));
        let out = f(self);
        self.owned.pop();
        out
    }

    /// Does `e` hold a `loop`, or an exit that leaves `e`?
    fn needs_ctl(&self, e: &Expr) -> bool {
        self.ctl(e).any()
    }

    /// `needs_ctl` of `b` read as a block expression.
    fn block_needs_ctl(&self, b: &Block) -> bool {
        let mut kids = Vec::new();
        block_children(b, Reach::ALL, &mut kids);
        kids.into_iter().any(|(c, reach)| reach.counts(self.ctl(c)).any())
    }

    /// Whether `cons` may name something other than the builtin somewhere in the program.
    fn binds_cons(&self) -> bool {
        *self.binds_cons.get_or_init(|| crate::binder::binds_value(self.program, "cons"))
    }

    /// Whether any assignment in the program stores into a binding called `name`.
    fn is_assigned(&self, name: &str) -> bool {
        self.assigned.get_or_init(|| assigned_names(self.program)).contains(name)
    }

    fn fresh(&mut self) -> NodeId {
        self.g.fresh()
    }

    /// The field names of the record type the checker recorded at `site`, and `name`'s place among them.
    fn field_at(&self, site: Span, name: &str) -> Option<(usize, usize)> {
        let Some(Ty::Named(record, _)) = self.types.get(&(site, TypedSite::Field)) else { return None };
        let fields = self.records.get(record)?;
        Some((fields.len(), fields.iter().position(|f| f == name)?))
    }
}

#[must_use]
pub fn desugar(program: &Program) -> Core {
    desugar_mapped(program).0
}

thread_local! {
    /// The `Sums` of the program `desugar_mapped` is lowering: each declared variant's tag, its index in
    /// declaration order, and field count, what a path needs to build a value and a pattern to test one,
    /// and the table typeck's and the lints' coverage reads. Set for one call and put back after it,
    /// rather than threaded through every lowering function, since only paths and patterns read it.
    /// A caller outside lowering sets it too: see `fn_run_dependencies`.
    static SUMS: RefCell<Sums> = RefCell::new(Sums::default());
}

/// `f` with the program's `Sums`.
fn with_sums<R>(f: impl FnOnce(&Sums) -> R) -> R {
    SUMS.with(|s| f(&s.borrow()))
}

/// While alive, `SUMS` holds one program's table; dropping it restores the table that was there.
struct SumsInScope(Option<Sums>);

impl SumsInScope {
    fn enter(sums: Sums) -> Self {
        SumsInScope(Some(SUMS.with(|s| s.replace(sums))))
    }
}

impl Drop for SumsInScope {
    fn drop(&mut self) {
        if let Some(previous) = self.0.take() {
            SUMS.with(|s| s.replace(previous));
        }
    }
}

/// `ty::variant`'s tag and field count, or `None` for a path no declaration answers (never, once the
/// program has typechecked).
fn variant_of(ty: &str, variant: &str) -> Option<(u64, usize)> {
    with_sums(|sums| match sums.variant(ty, variant)? {
        (crate::pattern::Ctor::Variant(_, tag), fields) => Some((tag as u64, fields)),
        _ => None,
    })
}

/// Whether `ty` declares one variant only, whose values need no tag test.
fn single_variant(ty: &str) -> bool {
    with_sums(|sums| sums.get(ty).is_some_and(|sum| sum.variants.len() == 1))
}

/// `$cons(tag, fields)`: the tag and the outer cell at the path's span, the fields' list as a list
/// literal's, at `at`.
fn variant_at(g: &mut Lower<'_>, tag: u64, path: Span, fields: Core, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let id = g.fresh();
    spans.push((id, path));
    let tag = Core::Nat(id, tag);
    let cons = var_at(g, "$cons", path, spans);
    let id = g.fresh();
    spans.push((id, path));
    Core::Apply(id, Box::new(cons), vec![tag, fields])
}

/// A path that is not called: the value of a variant with no fields, or the function that builds a
/// variant from its fields. Every node takes the path's span.
fn path_at(g: &mut Lower<'_>, tag: u64, fields: usize, path: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    if fields == 0 {
        let nil = var_at(g, "$nil", path, spans);
        return variant_at(g, tag, path, nil, spans);
    }
    let id = g.fresh();
    spans.push((id, path));
    let params: Vec<String> = (0..fields).map(|i| format!("$f{i}")).collect();
    let mut list = var_at(g, "$nil", path, spans);
    for p in params.iter().rev() {
        let field = var_at(g, p, path, spans);
        let cons = var_at(g, "$cons", path, spans);
        let cell = g.fresh();
        spans.push((cell, path));
        list = Core::Apply(cell, Box::new(cons), vec![field, list]);
    }
    let body = variant_at(g, tag, path, list, spans);
    Core::Lambda(id, params.into(), Arc::new(body))
}

/// `callee(args)` at `span`. A variant called with its fields builds its value in place: no function is made only to
/// be applied. The fields' cells take their own spans and `$nil` the call's, as a list literal's do.
fn call_at(g: &mut Lower<'_>, callee: &Expr, args: &[Expr], span: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    if let Expr::Qualified { ty, variant, span: path, .. } = callee
        && let Some((tag, fields)) = variant_of(ty, variant)
        && fields == args.len()
        && fields > 0
    {
        let list = sequence_at(g, args, span, spans);
        return variant_at(g, tag, *path, list, spans);
    }
    let f = Box::new(lower_expr_at(g, callee, spans));
    let args: Vec<Core> = args.iter().map(|a| lower_expr_at(g, a, spans)).collect();
    let id = g.fresh();
    spans.push((id, span));
    Core::Apply(id, f, args)
}

/// The Core operator for a surface one, or `None` for `&&` and `||`, which short-circuit and so
/// lower to `Core::If` rather than to an operator that evaluates both sides.
fn map_op(op: ast::BinOp) -> Option<BinOp> {
    Some(match op {
        // typeck records a join's operands as `String`, so `lower_typed_eq` makes rxML's `^` `$cat0`.
        ast::BinOp::Add | ast::BinOp::Concat => BinOp::Add,
        ast::BinOp::Sub => BinOp::Sub,
        ast::BinOp::Mul => BinOp::Mul,
        ast::BinOp::Eq => BinOp::Eq,
        ast::BinOp::Ne => BinOp::Ne,
        ast::BinOp::Lt => BinOp::Lt,
        ast::BinOp::Le => BinOp::Le,
        ast::BinOp::Gt => BinOp::Gt,
        ast::BinOp::Ge => BinOp::Ge,
        ast::BinOp::Div => BinOp::Div,
        ast::BinOp::Mod => BinOp::Mod,
        ast::BinOp::And | ast::BinOp::Or => return None,
    })
}

/// A `Core::Bool` the desugar made up, answering for the operator expression at `at`.
fn bool_at(g: &mut Lower<'_>, value: bool, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let id = g.fresh();
    spans.push((id, at));
    Core::Bool(id, value)
}

/// A `Var` with no source text of its own — `$nil`/`$cons` synthesized for a literal, or a method
/// call's UFCS callee — so the caller passes the span of the construct that caused it (`at`).
fn var_at(g: &mut Lower<'_>, name: &str, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let id = g.fresh();
    spans.push((id, at));
    Core::Var(id, name.to_string())
}

/// A string literal: the cons chain a list literal of its characters builds, each character a node of
/// its own at the span that spells it, as a list's elements are. `$nil` takes the whole literal's `at`.
fn str_at(g: &mut Lower<'_>, chars: &[(char, Span)], at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let mut acc = var_at(g, "$nil", at, spans);
    for (c, char_span) in chars.iter().rev() {
        let id = g.fresh();
        spans.push((id, *char_span));
        let elem = Core::Nat(id, u64::from(*c));
        let cons = var_at(g, "$cons", *char_span, spans);
        let id = g.fresh();
        spans.push((id, *char_span));
        acc = Core::Apply(id, Box::new(cons), vec![elem, acc]);
    }
    acc
}

/// A list or tuple literal: each `$cons` and its call exist for one element, so both take its span.
/// The terminating `$nil` takes the whole literal's span.
fn sequence_at(g: &mut Lower<'_>, items: &[Expr], at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let mut acc = var_at(g, "$nil", at, spans);
    for item in items.iter().rev() {
        let elem_span = item.span();
        let elem = lower_expr_at(g, item, spans);
        let cons = var_at(g, "$cons", elem_span, spans);
        let id = g.fresh();
        spans.push((id, elem_span));
        acc = Core::Apply(id, Box::new(cons), vec![elem, acc]);
    }
    acc
}

/// Lower a block by processing its statements right-to-left into nested `Let`/`LetRec`/`Seq`, ending
/// in the tail expression (or the unit value for a tail-less block). A `Block` always carries its own
/// span, so it is read straight off `block` rather than taken as a parameter; it is what the tail-less
/// unit value inherits, having no source text of its own.
fn lower_block_at(g: &mut Lower<'_>, block: &Block, spans: &mut Vec<(NodeId, Span)>) -> Core {
    lower_stmts_at(g, &block.stmts, block.tail.as_deref(), block.span, spans)
}

/// Iterative: fold the statements right-to-left onto an accumulator that starts as the lowered
/// tail (or the internal unit value for a tail-less block), building the same right-nested
/// `Let`/`LetRec`/`Seq` structure the naive per-statement recursion would, but with a single loop
/// instead of one native stack frame per statement — so an arbitrarily long statement sequence
/// cannot overflow the stack while desugaring (bounded instead by the typecheck depth guard that
/// already ran over the same program upstream, and by the eval depth guard when it's run).
///
/// Each `Seq` folded on here is itself synthesized — no single `Expr` is "the seq" — so it inherits the
/// span of the STATEMENT that caused it (the nearest thing with a span), not `at`: that is strictly more
/// precise than the whole enclosing block, and `at` is reserved for the one node in this function with
/// no nearby span to borrow at all, the tail-less block's `Core::Unit`. EXCEPTION: `Stmt::Expr` carries
/// no span of its own — it wraps a bare `Expr`, not a spanned statement — so its `Seq` inherits
/// `e.span()` instead, which ends AT the expression and so EXCLUDES a trailing `;` that the `Assign`
/// and `While` arms' statement spans DO include.
fn lower_stmts_at(
    g: &mut Lower<'_>,
    stmts: &[Stmt],
    tail: Option<&Expr>,
    at: Span,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    lower_items_at(g, stmts, tail, at, Cx::VALUE, &mut Flags::new(), spans)
}

/// `target` read through the fields `path` names, stored where `cx` puts the block's value: the block's value
/// after an assignment that always exits, for `lower_items_at`.
#[inline(never)]
fn read_back_at(
    g: &mut Lower<'_>,
    target: &str,
    path: &[Param],
    at: Span,
    cx: Cx,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let mut v = var_at(g, target, at, spans);
    for seg in path {
        let Some((_, place)) = g.field_at(seg.span, &seg.name) else { return var_at(g, "$error", at, spans) };
        let mut lets = Vec::new();
        let read = field_reads_at(g, v, &[place], seg.span, &mut lets, spans).pop();
        v = wrap_lets(lets, read.unwrap_or_else(|| var_at(g, "$error", at, spans)));
    }
    store_at(g, cx, v, at, spans)
}

/// `lower_stmts_at` for a block whose items stand in control positions as `cx` says. The exits in
/// it record the flags they set in `log`; see "Early exits" below for the rules.
#[allow(clippy::too_many_lines)]
fn lower_items_at(
    g: &mut Lower<'_>,
    stmts: &[Stmt],
    tail: Option<&Expr>,
    at: Span,
    cx: Cx,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    // Rule 2: nothing after an item that always exits runs, so it is not lowered at all.
    let cut = if cx.literal_exits {
        crate::exits::first_always_exiting_literal_branches(stmts)
    } else {
        with_sums(|sums| crate::exits::first_always_exiting(stmts, sums))
    };
    let (stmts, tail) = match cut {
        Some(k) => (&stmts[..=k], None),
        None => (stmts, tail),
    };
    // The last item is in the block's own tail position; every other item is followed by the rest.
    let last = if tail.is_none() { stmts.len().checked_sub(1) } else { None };
    let mut i = stmts.len();
    // A tail-less block appears only in statement (discarded) position; its value is the internal
    // unit. `Core::Unit` makes that explicit (and distinct from the literal 0). It has no source text
    // of its own, so it inherits `at`.
    let mut acc = if let Some(e) = tail {
        lower_ctl_expr_at(g, e, cx, log, spans)
    } else if let (Some(k), Some(Stmt::Expr(e))) = (cut, stmts.last()) {
        i = k;
        lower_ctl_expr_at(g, e, cx.discarded(), log, spans)
    } else if let (Some(k), Some(Stmt::Let { value, .. } | Stmt::LetPat { value, .. } | Stmt::LetElse { value, .. })) =
        (cut, stmts.last())
    {
        // A binding that always exits binds nothing but the dead rest reads, so its value is the block's
        // value, as an exiting expression statement's is. λ then faults where the block's value is read
        // or walked (`let x = 1 + panic(..); x`).
        i = k;
        lower_ctl_expr_at(g, value, cx, log, spans)
    } else if let (Some(_), Some(Stmt::Assign { target, path, .. })) = (cut, stmts.last()) {
        // The assignment stays, since its variable may be read after the block, and the block's value
        // reads back what it stored, so λ reads a fault in the value as the binding above does.
        read_back_at(g, target, path, at, cx, spans)
    } else {
        let id = g.fresh();
        spans.push((id, at));
        Core::Unit(id)
    };
    while i > 0 {
        let Some(stmt) = stmts.get(i - 1) else { break };
        if matches!(stmt, Stmt::Fn { .. }) {
            // `fn`s are lowered a RUN at a time: the maximal block of adjacent `fn` statements is a
            // mutually-recursive scope (the same run `typeck::infer_fn_run` pre-binds), so its
            // members must be grouped and ordered together rather than emitted one by one in source
            // order.
            // Walking right-to-left we meet a run's END first, so this asks at its last statement
            // and `fn_run_at`'s backward scan finds the rest. The four left-to-right callers ask
            // at a run's first statement instead; the range is the same either way, which is the
            // whole reason one function serves both.
            let run = fn_run_at(stmts, i - 1);
            i = run.start;
            acc = lower_fn_run_at(g, &stmts[run], acc, spans);
            continue;
        }
        i -= 1;
        let item_cx = if last == Some(i) { cx.discarded() } else { cx.inner() };
        let mut flags = Flags::new();
        if let Stmt::Expr(e) = stmt {
            match guard_clause_at(g, e, cx, acc, &mut flags, spans) {
                Ok(core) => {
                    acc = core;
                    log.extend(flags);
                    continue;
                }
                Err(back) => acc = back,
            }
        }
        acc = match stmt {
            Stmt::Let { value, .. } | Stmt::Assign { value, .. } if g.needs_ctl(value) => {
                lower_exiting_clause_at(g, stmt, item_cx, acc, log, spans)
            }
            Stmt::Let { .. } | Stmt::Assign { .. } => lower_clause_at(g, stmt, acc, spans),
            Stmt::LetPat { value, .. } | Stmt::Assert { cond: value, .. } if g.needs_ctl(value) => {
                lower_exiting_head_stmt_at(g, stmt, item_cx, acc, log, spans)
            }
            // `let (a, b) = e; rest` is `let $match{n} = e; let a = $head($match{n}); let b =
            // $head($tail($match{n})); rest`, the binding half of a `match` arm; a struct pattern reads its
            // fields' cells the same way. The `$match{n}` binding takes the statement's span.
            Stmt::LetPat { pattern, value, span } => lower_let_pat_at(g, pattern, value, *span, acc, spans),
            // `let P = e else { E }; rest` is a guard clause, `let $match{n} = e; if T { names; rest } else { E }`.
            // `E` leaves, so it stands where the block does, and its flags go straight to `log`: the rest of
            // this block is not on its path, and only an enclosing block's is still to be guarded.
            Stmt::LetElse { .. } => lower_let_else_at(g, stmt, cx, acc, log, spans),
            // Unreachable: the branch above consumes every `Stmt::Fn` as part of a run. Routing a
            // lone one through the same helper (a run of one) keeps this arm correct rather than a
            // second, driftable copy of the lowering.
            Stmt::Fn { .. } => lower_fn_run_at(g, std::slice::from_ref(stmt), acc, spans),
            // `while true { cond's items; if c { body } else { $break{n} = true } }`: the condition, which
            // has an exit in it, runs again on every turn, on the spine. A flag it sets for an outer loop
            // stops this one too.
            Stmt::While { cond, body, span, .. } if g.needs_ctl(cond) => {
                let while_ = lower_exiting_while_at(g, cond, body, *span, item_cx, &mut flags, spans);
                Core::Seq(mint(g, *span, spans), Box::new(while_), Box::new(acc))
            }
            Stmt::While { cond, body, span, .. } => {
                // As in `Assign` above, `while_id` is read before `cond` and `body` are lowered, so it
                // precedes every id minted inside them.
                let while_id = g.fresh();
                let lowered = lower_expr_at(g, cond, spans);
                let cond = demand_test(g, cond, lowered);
                let mut inner = Flags::new();
                let body = lower_loop_body_at(g, body, item_cx.loop_body(while_id), &mut inner, spans);
                let parts = LoopParts { id: while_id, span: *span, test: cond, body, step: None, guard_step: false };
                let while_ = loop_at(g, parts, |_, _, iter| iter, inner, &mut flags, spans);
                spans.push((while_id, *span));
                let seq_id = g.fresh();
                spans.push((seq_id, *span));
                Core::Seq(seq_id, Box::new(while_), Box::new(acc))
            }
            Stmt::Expr(e) => {
                let mut first = lower_ctl_expr_at(g, e, item_cx, &mut flags, spans);
                // A statement that may leave its block sets flags its value says nothing of.
                if flags.is_empty() {
                    first = demand_at(g, e, first);
                }
                let seq_id = g.fresh();
                spans.push((seq_id, e.span()));
                Core::Seq(seq_id, Box::new(first), Box::new(acc))
            }
            // An error statement contributes no link to the chain: it bound nothing and computed
            // nothing, so the accumulator passes through unchanged. A declaration is a type's, and
            // computes nothing either; its constructors are built where a path names them.
            // An enumerator's uses are its value, so its declaration lowers to nothing.
            Stmt::Error { .. }
            | Stmt::SumType { .. }
            | Stmt::RecordType { .. }
            | Stmt::IntConsts { .. }
            | Stmt::TypeAlias { .. } => acc,
            // A bound or list with an exit in it is evaluated first, on the spine.
            Stmt::For { .. } | Stmt::ForEach { .. } if needs_ctl_head(g, stmt) => {
                let guard = (last != Some(i)).then_some(cx);
                lower_exiting_head_loop_at(g, stmt, item_cx, guard, acc, &mut flags, log, spans)
            }
            Stmt::For { var, start, end, inclusive: false, body, span, .. } => {
                lower_for_at(g, ForParts { var, start, end, body, span: *span }, item_cx, acc, &mut flags, spans)
            }
            Stmt::For { var, start, end, inclusive: true, body, span, .. } => lower_inclusive_for_at(
                g,
                ForParts { var, start, end, body, span: *span },
                item_cx,
                acc,
                &mut flags,
                spans,
            ),
            Stmt::ForEach { pattern, list, body, span, .. } => {
                lower_for_each_at(g, ForEachParts { pattern, list, body, span: *span }, item_cx, acc, &mut flags, spans)
            }
            // The only turn leaves the function, so its result or return flag belongs to this
            // block's continuation. Neither the test nor the step needs to run.
            Stmt::StepLoop { init, cond, body, body_first, .. }
                if crate::exits::step_loop_exits_on_first_turn(cond.as_ref(), body, *body_first) =>
            {
                let result = lower_ctl_block_at(g, body, item_cx.with_literal_exits(), &mut flags, spans);
                init.iter().rev().fold(result, |rest, init| lower_for_clause_at(g, init, rest, spans))
            }
            // `init; while cond { body; step }`, `init`'s `let` scoping over the loop alone; an absent
            // condition holds. The step runs only after a turn that neither breaks nor returns. Ids as
            // `While`'s: the loop's first, then the test's, the body's and the step's.
            // `let mut $more{n} = true; while $more{n} { body; $more{n} = cond }`: the body runs before the
            // first test, and the test is the step, so a `continue` still reaches it and a `break` or
            // `return` skips it. Not a `for` clause: the test's value is demanded by the next turn, so
            // λ need not refuse a call or a division in it. Ids as a `for`'s, `$more{n}`'s `let` and
            // the outer `Seq` last.
            Stmt::StepLoop { cond, body, span, body_first: true, .. } => {
                let while_id = mint(g, *span, spans);
                let more = format!("$more{while_id}");
                let test = var_at(g, &more, *span, spans);
                let mut inner = Flags::new();
                let turn =
                    lower_loop_body_at(g, body, item_cx.loop_body(while_id).with_literal_exits(), &mut inner, spans);
                let step =
                    cond.as_ref().filter(|_| !crate::exits::step_loop_skips_step(cond.as_ref(), body, true)).map(|c| {
                        let at = c.span();
                        let assign_id = mint(g, at, spans);
                        let lowered = lower_expr_at(g, c, spans);
                        let recheck = Core::Assign(assign_id, more.clone(), Box::new(demand_test(g, c, lowered)));
                        (recheck, at)
                    });
                let parts = LoopParts { id: while_id, span: *span, test, body: turn, step, guard_step: true };
                let loop_ = loop_at(g, parts, |_, _, iter| iter, inner, &mut flags, spans);
                let first = bool_at(g, true, *span, spans);
                let with_more = Core::Let {
                    id: mint(g, *span, spans),
                    name: more,
                    mutable: true,
                    value: Box::new(first),
                    body: Box::new(loop_),
                };
                Core::Seq(mint(g, *span, spans), Box::new(with_more), Box::new(acc))
            }
            Stmt::StepLoop { init, cond, step, body, span, body_first: false } => {
                let while_id = mint(g, *span, spans);
                let test = match cond {
                    Some(c) => {
                        let lowered = lower_expr_at(g, c, spans);
                        demand_test(g, c, lowered)
                    }
                    None => bool_at(g, true, *span, spans),
                };
                let mut inner = Flags::new();
                let turn =
                    lower_loop_body_at(g, body, item_cx.loop_body(while_id).with_literal_exits(), &mut inner, spans);
                let step = step
                    .as_deref()
                    .filter(|_| !crate::exits::step_loop_skips_step(cond.as_ref(), body, false))
                    .map(|s| {
                        let at = s.span();
                        let done = Core::Unit(mint(g, at, spans));
                        (lower_for_clause_at(g, s, done, spans), at)
                    });
                let parts = LoopParts { id: while_id, span: *span, test, body: turn, step, guard_step: true };
                let loop_ = loop_at(g, parts, |_, _, iter| iter, inner, &mut flags, spans);
                let scoped = init.iter().rev().fold(loop_, |rest, init| lower_for_clause_at(g, init, rest, spans));
                Core::Seq(mint(g, *span, spans), Box::new(scoped), Box::new(acc))
            }
            // `assert(c, m); rest` is `if c { rest } else { fail m }`. The condition SELECTS the rest
            // rather than running before it (`Seq(If(c, Unit, Fail), rest)`), so normal-order λ, which
            // drops a `Seq`'s first part when nothing demands its value, cannot skip the check. The
            // `If` takes the statement's span; the `Fail` the message's, or the statement's when there
            // is none. The `If`'s id is read before `c` is lowered, as `While`'s is.
            Stmt::Assert { cond, message, span } => lower_assert_at(g, cond, message.as_ref(), *span, acc, spans),
        };
        // Rule 4: an item that may exit, with more of its block after it, skips that rest once it has.
        if !flags.is_empty() && last != Some(i) {
            acc = guard_at(g, acc, &flags, cx, stmt.span(), spans);
        }
        log.extend(flags);
    }
    acc
}

/// `let pattern = value; acc`, as `lower_items_at`'s `LetPat` arm describes.
fn lower_let_pat_at(
    g: &mut Lower<'_>,
    pattern: &Pattern,
    value: &Expr,
    span: Span,
    acc: Core,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let id = g.fresh();
    spans.push((id, span));
    let root = format!("$match{id}");
    let lowered = lower_expr_at(g, value, spans);
    let value = Box::new(demand_at(g, value, lowered));
    let body = lower_irrefutable_pat_at(g, pattern, &root, acc, spans);
    Core::Let { id, name: root, mutable: false, value, body: Box::new(body) }
}

/// `let pattern = value else { … }; acc`, as `lower_items_at`'s `LetElse` arm describes, `cx` being the
/// block's own. The test and the names are a `match` arm's. A pattern that covers every value tests
/// nothing, and its `else` block is not lowered. An exit in the value runs first, on the spine.
#[inline(never)]
fn lower_let_else_at(
    g: &mut Lower<'_>,
    stmt: &Stmt,
    cx: Cx,
    acc: Core,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let Stmt::LetElse { pattern, value, else_blk, span, .. } = stmt else { unreachable!("a `let … else`") };
    let mut pre = Vec::new();
    let value = lower_head_at(g, value, cx, &mut pre, log, spans);
    if with_sums(|sums| matches!(crate::pattern::check_pattern(pattern, sums), Ok(None))) {
        let core = g.with_owned(&[&value], |g| lower_let_pat_at(g, pattern, &value, *span, acc, spans));
        return assemble_at(g, pre, core, spans);
    }
    let id = mint(g, *span, spans);
    let root = format!("$match{id}");
    let lowered = g.with_owned(&[&value], |g| lower_expr_at(g, &value, spans));
    let bound = Box::new(demand_at(g, &value, lowered));
    let mut plan = Plan::default();
    let mut tests = Vec::new();
    plan.test(pattern, ROOT, g.types, &mut tests);
    let mut emit = Emit::new(g, spans, &plan, &root);
    let mut steps = Vec::new();
    emit.tests(&tests, &mut steps);
    let test = Box::new(emit.fold_test(steps, None, pattern.span));
    let found = Box::new(lower_irrefutable_pat_at(g, pattern, &root, acc, spans));
    let missed = Box::new(lower_ctl_block_at(g, else_blk, cx, log, spans));
    let if_ = Core::If(mint(g, *span, spans), test, found, missed);
    let core = Core::Let { id, name: root, mutable: false, value: bound, body: Box::new(if_) };
    assemble_at(g, pre, core, spans)
}

/// `assert(cond, message); acc`, as `lower_items_at`'s `Assert` arm describes.
fn lower_assert_at(
    g: &mut Lower<'_>,
    cond: &Expr,
    message: Option<&crate::ast::Message>,
    span: Span,
    acc: Core,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let if_id = g.fresh();
    spans.push((if_id, span));
    let c = Box::new(lower_expr_at(g, cond, spans));
    let (text, at) = match message {
        Some(m) => (m.text.clone(), m.span),
        None => (ASSERTION_FAILED.to_string(), span),
    };
    let fail_id = g.fresh();
    spans.push((fail_id, at));
    Core::If(if_id, c, Box::new(acc), Box::new(Core::Fail(fail_id, text)))
}

/// A pattern `let` or an `assert` whose value has an exit in it: the value's statements run first, on
/// the spine, and the statement reads what is left.
#[inline(never)]
fn lower_exiting_head_stmt_at(
    g: &mut Lower<'_>,
    stmt: &Stmt,
    cx: Cx,
    acc: Core,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let mut pre = Vec::new();
    let core = match stmt {
        Stmt::LetPat { pattern, value, span } => {
            let value = lower_val_at(g, value, cx.inner(), &mut pre, log, spans);
            g.with_owned(&[&value], |g| lower_let_pat_at(g, pattern, &value, *span, acc, spans))
        }
        Stmt::Assert { cond, message, span } => {
            let cond = lower_val_at(g, cond, cx.inner(), &mut pre, log, spans);
            g.with_owned(&[&cond], |g| lower_assert_at(g, &cond, message.as_ref(), *span, acc, spans))
        }
        _ => unreachable!("only a pattern `let` or an `assert`"),
    };
    assemble_at(g, pre, core, spans)
}

/// `value` as the parts a statement reads: itself when nothing in it exits, and otherwise the residual
/// `lower_val_at` leaves, its statements pushed onto `pre`. Kept out of `lower_items_at`, whose frame
/// every nested block pays for.
#[inline(never)]
fn lower_head_at<'e>(
    g: &mut Lower<'_>,
    value: &'e Expr,
    cx: Cx,
    pre: &mut Vec<Pre>,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> std::borrow::Cow<'e, Expr> {
    if g.needs_ctl(value) {
        std::borrow::Cow::Owned(lower_val_at(g, value, cx.inner(), pre, log, spans))
    } else {
        std::borrow::Cow::Borrowed(value)
    }
}

/// A `let` or an assignment whose value has an exit in it: the value's statements run first, on the
/// spine, and the clause binds what is left.
#[inline(never)]
fn lower_exiting_clause_at(
    g: &mut Lower<'_>,
    stmt: &Stmt,
    cx: Cx,
    acc: Core,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let mut pre = Vec::new();
    // The clause again around what is left of its value, which is all that is new: copying the whole
    // statement would copy its value too, at every level of a nest of them.
    let stmt = match stmt {
        Stmt::Let { name, mutable, value, name_span, span, ty } => Stmt::Let {
            name: name.clone(),
            mutable: *mutable,
            value: lower_val_at(g, value, cx.inner(), &mut pre, log, spans),
            name_span: *name_span,
            span: *span,
            ty: ty.clone(),
        },
        Stmt::Assign { target, path, value, op, target_span, span } => Stmt::Assign {
            target: target.clone(),
            path: path.clone(),
            value: lower_val_at(g, value, cx.inner(), &mut pre, log, spans),
            op: *op,
            target_span: *target_span,
            span: *span,
        },
        _ => unreachable!("only a `let` or an assignment"),
    };
    let (Stmt::Let { value, .. } | Stmt::Assign { value, .. }) = &stmt else { unreachable!("rebuilt above") };
    let core = g.with_owned(&[value], |g| lower_clause_at(g, &stmt, acc, spans));
    assemble_at(g, pre, core, spans)
}

/// A counted or list loop whose bound or list has an exit in it: the head runs first, on the spine.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn lower_exiting_head_loop_at(
    g: &mut Lower<'_>,
    stmt: &Stmt,
    cx: Cx,
    guard: Option<Cx>,
    acc: Core,
    flags: &mut Flags,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let mut pre = Vec::new();
    let core = match stmt {
        Stmt::For { var, start, end, inclusive, body, span, .. } => {
            let start = lower_val_at(g, start, cx.inner(), &mut pre, log, spans);
            let (start, end) = if g.needs_ctl(end) {
                let start = keep_at(g, std::borrow::Cow::Owned(start), &mut pre, spans);
                (start, lower_val_at(g, end, cx.inner(), &mut pre, log, spans))
            } else {
                (start, end.as_ref().clone())
            };
            let parts = ForParts { var, start: &start, end: &end, body, span: *span };
            g.with_owned(&[&start, &end], |g| {
                if *inclusive {
                    lower_inclusive_for_at(g, parts, cx, acc, flags, spans)
                } else {
                    lower_for_at(g, parts, cx, acc, flags, spans)
                }
            })
        }
        Stmt::ForEach { pattern, list, body, span, .. } => {
            let list = lower_val_at(g, list, cx.inner(), &mut pre, log, spans);
            let parts = ForEachParts { pattern, list: &list, body, span: *span };
            g.with_owned(&[&list], |g| lower_for_each_at(g, parts, cx, acc, flags, spans))
        }
        _ => unreachable!("only a `for` has a head"),
    };
    // Rule 4 here, before the head's items wrap the loop: past them `guard_at` would find no `Seq`. The
    // body's flags then go straight to `log`, so the caller does not guard the rest a second time.
    let core = match guard {
        Some(outer) if !flags.is_empty() => guard_at(g, core, flags, outer, stmt.span(), spans),
        _ => core,
    };
    log.append(flags);
    assemble_at(g, pre, core, spans)
}

/// Whether a `for`'s bounds or a list loop's list has an exit in it.
fn needs_ctl_head(g: &Lower<'_>, stmt: &Stmt) -> bool {
    match stmt {
        Stmt::For { start, end, .. } => g.needs_ctl(start) || g.needs_ctl(end),
        Stmt::ForEach { list, .. } => g.needs_ctl(list),
        _ => false,
    }
}

/// `while true { cond's items; if c { body } else { $break{n} = true } }`: the condition, which has an
/// exit in it, runs again on every turn, on the spine. A flag it sets for an outer loop stops this one
/// too.
#[inline(never)]
fn lower_exiting_while_at(
    g: &mut Lower<'_>,
    cond: &Expr,
    body: &Block,
    span: Span,
    cx: Cx,
    flags: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let while_id = mint(g, span, spans);
    let mut pre = Vec::new();
    let mut heads = Flags::new();
    let c = lower_value_at(g, cond, cx.inner(), &mut pre, &mut heads, spans);
    let mut inner = Flags::new();
    let body = lower_loop_body_at(g, body, cx.loop_body(while_id), &mut inner, spans);
    inner.insert(Flag::Break(while_id));
    let t = bool_at(g, true, span, spans);
    let stop = set_flag_at(g, Flag::Break(while_id), t, span, spans);
    let turn = Core::If(mint(g, span, spans), Box::new(c), Box::new(body), Box::new(stop));
    let turn = assemble_at(g, pre, turn, spans);
    let mut test = bool_at(g, true, span, spans);
    for &flag in &heads {
        let no = bool_at(g, false, span, spans);
        test = match flag {
            Flag::Return(_) => continue,
            Flag::BreakVal(_) => {
                let empty = call_on_flag_at(g, "$is_empty", flag, span, spans);
                Core::If(mint(g, span, spans), Box::new(empty), Box::new(test), Box::new(no))
            }
            Flag::Break(_) | Flag::Continue(_) => {
                let set = var_at(g, &flag.name(), span, spans);
                Core::If(mint(g, span, spans), Box::new(set), Box::new(no), Box::new(test))
            }
        };
    }
    // `loop_at` tests every flag it is handed but the ones tested here, which go straight on.
    let (ret, tested): (Flags, Flags) = heads.into_iter().partition(|f| matches!(f, Flag::Return(_)));
    inner.extend(ret);
    let inner = &inner - &tested;
    flags.extend(tested);
    let parts = LoopParts { id: while_id, span, test, body: turn, step: None, guard_step: false };
    loop_at(g, parts, |_, _, iter| iter, inner, flags, spans)
}

/// An internal binding on an rxC loop clause whose evaluation cannot be dropped by λ.
pub(crate) const STRICT_FOR_CLAUSE: &str = "$strictForClause";

fn lower_for_clause_at(g: &mut Lower<'_>, stmt: &Stmt, rest: Core, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let may_fault = match stmt {
        Stmt::Let { value, .. } | Stmt::Expr(value) => expr_may_fault(g, value),
        Stmt::Assign { op, value, span, .. } => {
            op.is_some_and(|op| {
                division_may_fault(op, value)
                    || (matches!(
                        op,
                        crate::ast::BinOp::Add
                            | crate::ast::BinOp::Sub
                            | crate::ast::BinOp::Mul
                            | crate::ast::BinOp::Div
                            | crate::ast::BinOp::Mod
                    ) && g.types.get(&(*span, TypedSite::Operands)) == Some(&Ty::Int))
            }) || expr_may_fault(g, value)
        }
        _ => false,
    };
    let body = lower_clause_at(g, stmt, rest, spans);
    if !may_fault {
        return body;
    }
    let at = stmt.span();
    Core::Let {
        id: mint(g, at, spans),
        name: STRICT_FOR_CLAUSE.to_string(),
        mutable: false,
        value: Box::new(Core::Unit(mint(g, at, spans))),
        body: Box::new(body),
    }
}

fn division_may_fault(op: crate::ast::BinOp, rhs: &Expr) -> bool {
    let rhs = rhs.unannotated();
    matches!(op, crate::ast::BinOp::Div | crate::ast::BinOp::Mod)
        && !matches!(rhs, Expr::Nat { value, .. } if *value > 0)
        && !matches!(rhs, Expr::IntConst { value, .. } if *value > 0)
}

/// Calls can fault or diverge, even when their results are unused. The other rxC expressions are
/// total apart from division or remainder by a possibly zero divisor: an enumerator is a number, a
/// struct's value and its members are read without a test, and `?:` reads its condition and one of
/// its two values.
fn expr_may_fault(g: &Lower<'_>, expr: &Expr) -> bool {
    let mut work = vec![expr];
    while let Some(expr) = work.pop() {
        match expr {
            Expr::Nat { .. } | Expr::IntConst { .. } | Expr::Bool { .. } | Expr::Var { .. } => {}
            Expr::Neg { operand, .. } => {
                if !matches!(operand.as_ref(), Expr::Nat { .. }) {
                    return true;
                }
            }
            Expr::Cast { target, operand, span } => {
                let same = matches!(
                    (target, g.types.get(&(*span, TypedSite::Cast))),
                    (ast::CastTarget::Int, Some(Ty::Int)) | (ast::CastTarget::Nat, Some(Ty::Nat))
                );
                if !same {
                    return true;
                }
                work.push(operand);
            }
            Expr::List { items, .. } => work.extend(items),
            Expr::If { cond, then_blk, else_blk: Some(else_blk), .. }
                if then_blk.stmts.is_empty() && else_blk.stmts.is_empty() =>
            {
                work.push(cond);
                work.extend(then_blk.tail.as_deref());
                work.extend(else_blk.tail.as_deref());
            }
            Expr::Field { recv, .. } => work.push(recv),
            Expr::RecordLit { fields, base, .. } => {
                work.extend(fields.iter().map(|f| &f.value));
                work.extend(base.as_deref());
            }
            Expr::Not { operand, .. } => work.push(operand),
            Expr::Binary { op, lhs, rhs, span } => {
                if division_may_fault(*op, rhs)
                    || (matches!(
                        op,
                        crate::ast::BinOp::Add
                            | crate::ast::BinOp::Sub
                            | crate::ast::BinOp::Mul
                            | crate::ast::BinOp::Div
                            | crate::ast::BinOp::Mod
                    ) && g.types.get(&(*span, TypedSite::Operands)) == Some(&Ty::Int))
                {
                    return true;
                }
                work.extend([lhs.as_ref(), rhs.as_ref()]);
            }
            _ => return true,
        }
    }
    false
}

/// A `let`, an assignment or an expression statement onto `rest`: the item forms a `StepLoop` clause
/// shares with a block. No front-end makes a clause of any other statement.
fn lower_clause_at(g: &mut Lower<'_>, stmt: &Stmt, rest: Core, spans: &mut Vec<(NodeId, Span)>) -> Core {
    match stmt {
        Stmt::Let { name, mutable, value, name_span: _, span, ty: _ } => {
            let lowered = lower_expr_at(g, value, spans);
            let value = Box::new(demand_at(g, value, lowered));
            let id = g.fresh();
            spans.push((id, *span));
            Core::Let { id, name: name.clone(), mutable: *mutable, value, body: Box::new(rest) }
        }
        Stmt::Assign { target, path, value, op, span, .. } if !path.is_empty() => {
            lower_path_assign_at(g, target, path, *op, value, *span, rest, spans)
        }
        Stmt::Assign { target, value, op: Some(op), span, .. } => {
            lower_compound_at(g, target, *op, value, *span, rest, spans)
        }
        Stmt::Assign { target, value, op: None, span, .. } => {
            // `g.fresh()` for the `Assign` id is read BEFORE `value` is lowered, so the `Assign` id
            // precedes every id minted inside `value`.
            let assign_id = g.fresh();
            let lowered = lower_expr_at(g, value, spans);
            let assign = Core::Assign(assign_id, target.clone(), Box::new(demand_at(g, value, lowered)));
            spans.push((assign_id, *span));
            let seq_id = g.fresh();
            spans.push((seq_id, *span));
            Core::Seq(seq_id, Box::new(assign), Box::new(rest))
        }
        Stmt::Expr(e) => {
            let first = lower_expr_at(g, e, spans);
            Core::Seq(mint(g, e.span(), spans), Box::new(first), Box::new(rest))
        }
        _ => rest,
    }
}

// Early exits: the rules `lower_items_at` and these helpers follow are in the module doc.

/// Where an item stands, for its exits.
#[derive(Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
struct Cx {
    /// The `Lambda` id of the fn or closure a `return` leaves.
    fn_id: Option<NodeId>,
    /// The `While` id of the loop a `break` or `continue` leaves.
    loop_id: Option<NodeId>,
    /// Nothing of the fn or closure runs after this item.
    ret_tail: bool,
    /// Nothing of the loop's body runs after this item.
    loop_tail: bool,
    /// In an rxC step loop or switch section, where exit analysis uses literal conditions.
    literal_exits: bool,
    /// The loop a `break` leaves is a `loop` expression, whose `break` carries its value.
    loop_value: bool,
    /// The `$val{n}` an item's value is stored into, when it stands where a value is wanted but has an
    /// exit inside: the value goes there and the item itself stays on the statement spine.
    dest: Option<NodeId>,
}

impl Cx {
    /// A value position, or the program's top level: no exit has anything to leave.
    const VALUE: Cx = Cx {
        fn_id: None,
        loop_id: None,
        ret_tail: false,
        loop_tail: false,
        literal_exits: false,
        loop_value: false,
        dest: None,
    };

    /// The body of the fn or closure whose `Lambda` is `id`.
    fn body(id: NodeId) -> Cx {
        Cx { fn_id: Some(id), ret_tail: true, ..Self::VALUE }
    }

    /// The body of the loop whose `While` is `id`.
    fn loop_body(self, id: NodeId) -> Cx {
        Cx { loop_id: Some(id), ret_tail: false, loop_tail: true, loop_value: false, dest: None, ..self }
    }

    /// The body of the `loop` expression whose `While` is `id`.
    fn value_loop_body(self, id: NodeId) -> Cx {
        Cx { loop_value: true, ..self.loop_body(id) }
    }

    /// An item whose value goes into `$val{id}`, with more after it.
    fn into(self, id: NodeId) -> Cx {
        Cx { dest: Some(id), ..self.inner() }
    }

    /// The same position, its value not wanted.
    fn discarded(self) -> Cx {
        Cx { dest: None, ..self }
    }

    fn with_literal_exits(self) -> Cx {
        Cx { literal_exits: true, ..self }
    }

    /// An item with more of its block after it.
    fn inner(self) -> Cx {
        Cx { ret_tail: false, loop_tail: false, dest: None, ..self }
    }
}

/// A flag an exit sets, by the id of what it leaves.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Flag {
    Break(NodeId),
    Continue(NodeId),
    Return(NodeId),
    /// A `loop` expression's `break`, which holds `$cons(value, $nil)` once taken and `$nil` before.
    BreakVal(NodeId),
}

impl Flag {
    fn name(self) -> String {
        match self {
            // A `loop` takes only `BreakVal`, and a `while` or `for` only `Break`, so one id never has both.
            Flag::Break(n) | Flag::BreakVal(n) => format!("$break{n}"),
            Flag::Continue(n) => format!("$continue{n}"),
            Flag::Return(f) => format!("$return{f}"),
        }
    }
}

/// The flags the exits lowered so far set, and that are still to be tested.
type Flags = BTreeSet<Flag>;

fn mint(g: &mut Lower<'_>, at: Span, spans: &mut Vec<(NodeId, Span)>) -> NodeId {
    let id = g.fresh();
    spans.push((id, at));
    id
}

/// `flag = value`, the flag assignment an exit lowers to, at the exit's span.
fn set_flag_at(g: &mut Lower<'_>, flag: Flag, value: Core, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    Core::Assign(mint(g, at, spans), flag.name(), Box::new(value))
}

/// `let mut flag = value; body`, at the loop's or fn's span.
fn flag_let_at(
    g: &mut Lower<'_>,
    flag: Flag,
    value: Core,
    body: Core,
    at: Span,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    Core::Let { id: mint(g, at, spans), name: flag.name(), mutable: true, value: Box::new(value), body: Box::new(body) }
}

/// `$name(flag)`, a call of a list builtin on `$return{f}`.
fn call_on_flag_at(g: &mut Lower<'_>, name: &str, flag: Flag, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let callee = var_at(g, name, at, spans);
    let arg = var_at(g, &flag.name(), at, spans);
    Core::Apply(mint(g, at, spans), Box::new(callee), vec![arg])
}

/// An exit lowered in a control position `cx`, or any other expression there. Blocks, `if` branches,
/// and `match` arm bodies inherit `cx`. An expression with an exit or a `loop` inside, which a value
/// position cannot hold, goes through `lower_val_at`; when `cx` has a `dest`, a value is stored there.
#[allow(clippy::too_many_lines)]
fn lower_ctl_expr_at(g: &mut Lower<'_>, expr: &Expr, cx: Cx, log: &mut Flags, spans: &mut Vec<(NodeId, Span)>) -> Core {
    match expr {
        Expr::Break { label, value, span } => match g.exit_loop(cx, label.as_ref()) {
            Some((n, true)) => lower_exit_value_at(g, value.as_deref(), Flag::BreakVal(n), *span, cx, log, spans),
            Some((n, false)) if value.is_none() => {
                log.insert(Flag::Break(n));
                let t = bool_at(g, true, *span, spans);
                set_flag_at(g, Flag::Break(n), t, *span, spans)
            }
            _ => var_at(g, "$error", *span, spans),
        },
        Expr::Continue { label, span } => match g.exit_loop(cx, label.as_ref()) {
            // At the end of the nearest loop's body nothing is left to skip; a loop crossed on the way still runs.
            Some(_) if cx.loop_tail && crossed(label.as_ref()) == Some(0) => Core::Unit(mint(g, *span, spans)),
            Some((n, _)) => {
                log.insert(Flag::Continue(n));
                let t = bool_at(g, true, *span, spans);
                set_flag_at(g, Flag::Continue(n), t, *span, spans)
            }
            None => lower_expr_at(g, expr, spans),
        },
        Expr::Return { value, span } => match cx.fn_id {
            Some(f) => lower_exit_value_at(g, value.as_deref(), Flag::Return(f), *span, cx, log, spans),
            None => lower_expr_at(g, expr, spans),
        },
        // A literal picks the same branch here as the exit analysis.
        Expr::If { cond, then_blk, else_blk, span, .. }
            if cx.literal_exits && matches!(cond.as_ref(), Expr::Bool { .. }) =>
        {
            let branch = if matches!(cond.as_ref(), Expr::Bool { value: true, .. }) {
                Some(then_blk)
            } else {
                else_blk.as_ref()
            };
            match branch {
                Some(block) => lower_ctl_block_at(g, block, cx, log, spans),
                None => Core::Unit(mint(g, *span, spans)),
            }
        }
        // In the order `lower_expr_at`'s `If` arm mints, so an `if` without exits lowers the same. A
        // condition with an exit in it runs first, on the spine.
        Expr::If { cond, .. } if g.needs_ctl(cond) => lower_exiting_if_at(g, expr, cx, log, spans),
        Expr::If { cond, then_blk, else_blk, span, .. } => {
            let test = Box::new(lower_expr_at(g, cond, spans));
            let then_c = Box::new(lower_ctl_block_at(g, then_blk, cx, log, spans));
            let else_c = Box::new(match else_blk {
                Some(b) => lower_ctl_block_at(g, b, cx, log, spans),
                None => lower_else_at(g, None, *span, spans),
            });
            Core::If(mint(g, *span, spans), test, then_c, else_c)
        }
        Expr::Block { block, .. } => lower_ctl_block_at(g, block, cx, log, spans),
        Expr::Annotated { operand, .. } => lower_ctl_expr_at(g, operand, cx, log, spans),
        // A guard with an exit in it is tested on the spine, which needs a place for the value.
        Expr::Match { arms, .. }
            if cx.dest.is_none() && arms.iter().any(|a| a.guard.as_ref().is_some_and(|c| g.needs_ctl(c))) =>
        {
            lower_through_val_at(g, expr, cx, log, spans)
        }
        Expr::Match { scrutinee, arms, .. }
            if g.needs_ctl(scrutinee) || arms.iter().any(|a| a.guard.as_ref().is_some_and(|c| g.needs_ctl(c))) =>
        {
            lower_exiting_match_at(g, expr, cx, log, spans)
        }
        Expr::Match { scrutinee, arms, span, form } => {
            let cx = if *form == MatchForm::Switch { cx.with_literal_exits() } else { cx };
            lower_match_at(g, scrutinee, arms, *span, cx, log, spans)
        }
        _ if g.needs_ctl(expr) => lower_through_val_at(g, expr, cx, log, spans),
        // A fault is never stored: on the spine it stops the program, where a stored one might be skipped.
        Expr::Fail { .. } => lower_expr_at(g, expr, spans),
        _ => {
            let mut v = lower_expr_at(g, expr, spans);
            if cx.dest.is_some() {
                v = demand_at(g, expr, v);
            }
            store_at(g, cx, v, expr.span(), spans)
        }
    }
}

/// `return v` or a value loop's `break v`: `v`'s own statements first, then `flag` set to `[v]`, or, for
/// a `return` in the function's tail, `v` itself. Kept out of `lower_ctl_expr_at`, whose frame every
/// nested block pays for.
#[inline(never)]
fn lower_exit_value_at(
    g: &mut Lower<'_>,
    value: Option<&Expr>,
    flag: Flag,
    span: Span,
    cx: Cx,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let mut pre = Vec::new();
    let v = match value {
        Some(v) => lower_value_at(g, v, cx.inner(), &mut pre, log, spans),
        None => Core::Unit(mint(g, span, spans)),
    };
    if matches!(flag, Flag::Return(_)) && cx.ret_tail {
        return assemble_at(g, pre, v, spans);
    }
    log.insert(flag);
    let list = cons_nil_at(g, v, span, spans);
    let set = set_flag_at(g, flag, list, span, spans);
    assemble_at(g, pre, set, spans)
}

/// An `if` whose condition has an exit in it: the condition's statements run first, on the spine, in
/// the order `lower_ctl_expr_at`'s own `If` arm mints.
#[inline(never)]
fn lower_exiting_if_at(
    g: &mut Lower<'_>,
    expr: &Expr,
    cx: Cx,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let Expr::If { cond, then_blk, else_blk, span, .. } = expr else { unreachable!("an `if`") };
    let mut pre = Vec::new();
    let test = Box::new(lower_value_at(g, cond, cx.inner(), &mut pre, log, spans));
    let then_c = Box::new(lower_ctl_block_at(g, then_blk, cx, log, spans));
    let else_c = Box::new(match else_blk {
        Some(b) => lower_ctl_block_at(g, b, cx, log, spans),
        None => lower_else_at(g, None, *span, spans),
    });
    let if_ = Core::If(mint(g, *span, spans), test, then_c, else_c);
    assemble_at(g, pre, if_, spans)
}

/// A `match` whose scrutinee or a guard has an exit in it: the scrutinee's statements run first, and a
/// guard that can exit is tested on the spine.
#[inline(never)]
fn lower_exiting_match_at(
    g: &mut Lower<'_>,
    expr: &Expr,
    cx: Cx,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let Expr::Match { scrutinee, arms, span, form } = expr else { unreachable!("a `match`") };
    let cx = if *form == MatchForm::Switch { cx.with_literal_exits() } else { cx };
    let mut pre = Vec::new();
    let scrutinee = lower_head_at(g, scrutinee, cx, &mut pre, log, spans);
    let guarded = arms.iter().any(|a| a.guard.as_ref().is_some_and(|c| g.needs_ctl(c)));
    let match_ = g.with_owned(&[&scrutinee], |g| {
        if guarded {
            lower_guarded_match_at(g, &scrutinee, arms, *span, cx, log, spans)
        } else {
            lower_match_at(g, &scrutinee, arms, *span, cx, log, spans)
        }
    });
    assemble_at(g, pre, match_, spans)
}

/// `$val{n} = v` when `cx` stores its value, else `v`. A caller with a stored value that may fault passes it
/// through `demand_at`: an exit after the store can leave before anything reads `$val{n}`.
fn store_at(g: &mut Lower<'_>, cx: Cx, v: Core, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    match cx.dest {
        Some(d) => Core::Assign(mint(g, at, spans), val_name(d), Box::new(v)),
        None => v,
    }
}

/// `expr`, which has an exit or a `loop` in it, as its spine items and then its value.
fn lower_through_val_at(
    g: &mut Lower<'_>,
    expr: &Expr,
    cx: Cx,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let mut pre = Vec::new();
    let rest = lower_val_at(g, expr, cx.inner(), &mut pre, log, spans);
    let mut v = g.with_owned(&[&rest], |g| lower_expr_at(g, &rest, spans));
    if cx.dest.is_some() {
        v = demand_at(g, &rest, v);
    }
    let v = store_at(g, cx, v, expr.span(), spans);
    assemble_at(g, pre, v, spans)
}

/// `$cons(v, $nil)`, the value a taken `return` or `loop` `break` holds.
fn cons_nil_at(g: &mut Lower<'_>, v: Core, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let cons = var_at(g, "$cons", at, spans);
    let nil = var_at(g, "$nil", at, spans);
    Core::Apply(mint(g, at, spans), Box::new(cons), vec![v, nil])
}

/// The variable an item with an exit in it stores its value into, by the id `Cx::into` was given.
fn val_name(id: NodeId) -> String {
    format!("$val{id}")
}

// Exits in value positions. λ threads its store only along the statement spine (`Let`, `Seq`, `Assign`,
// `While` and `If`'s branches), so a flag set inside a value would be out of its reach. An expression with
// an exit or a `loop` inside is taken apart instead: its parts run as spine items, left to right, each
// item that may exit guarding the ones after it as rule 4 does, and what is left is an expression with no
// exit, which reads the parts' results from `$tmp{n}` and `$val{n}` variables. An expression with neither
// lowers as it always has.

/// One spine item an expression with an exit in it runs before its value.
enum Pre {
    /// `let name = value;`, or `let mut` for a `$val{n}` an exit's branches store into.
    Bind { name: String, mutable: bool, value: Core, at: Span },
    /// `first;` and, when it may set one of `flags`, the rest only while none is set.
    Run { first: Core, flags: Flags, cx: Cx, at: Span },
}

/// `pre`'s items around `last`, right to left.
fn assemble_at(g: &mut Lower<'_>, pre: Vec<Pre>, last: Core, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let mut acc = last;
    for item in pre.into_iter().rev() {
        acc = match item {
            Pre::Bind { name, mutable, value, at } => {
                Core::Let { id: mint(g, at, spans), name, mutable, value: Box::new(value), body: Box::new(acc) }
            }
            Pre::Run { first, flags, cx, at } => {
                let seq = Core::Seq(mint(g, at, spans), Box::new(first), Box::new(acc));
                if flags.is_empty() { seq } else { guard_at(g, seq, &flags, cx, at, spans) }
            }
        };
    }
    acc
}

/// Every name an assignment anywhere in `program` stores into, in a `fn` or closure body too. A binding
/// whose name is not here keeps the value it was bound to, so reading it later reads the same value.
fn assigned_names(program: &Program) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut blocks: Vec<&Block> = vec![&program.block];
    let mut stmts: Vec<&Stmt> = Vec::new();
    let mut exprs: Vec<&Expr> = Vec::new();
    loop {
        if let Some(b) = blocks.pop() {
            stmts.extend(&b.stmts);
            exprs.extend(b.tail.as_deref());
            continue;
        }
        if let Some(s) = stmts.pop() {
            match s {
                Stmt::Assign { target, value, .. } => {
                    out.insert(target.clone());
                    exprs.push(value);
                }
                Stmt::Let { value, .. } | Stmt::LetPat { value, .. } | Stmt::Expr(value) => exprs.push(value),
                Stmt::LetElse { value, else_blk, .. } => {
                    exprs.push(value);
                    blocks.push(else_blk);
                }
                Stmt::Assert { cond, .. } => exprs.push(cond),
                Stmt::Fn { body, .. } => blocks.push(body),
                Stmt::While { cond, body, .. } => {
                    exprs.push(cond);
                    blocks.push(body);
                }
                Stmt::For { start, end, body, .. } => {
                    exprs.extend([start.as_ref(), end.as_ref()]);
                    blocks.push(body);
                }
                Stmt::ForEach { list, body, .. } => {
                    exprs.push(list);
                    blocks.push(body);
                }
                Stmt::StepLoop { init, cond, step, body, .. } => {
                    stmts.extend(init);
                    exprs.extend(cond.as_ref());
                    stmts.extend(step.as_deref());
                    blocks.push(body);
                }
                Stmt::Error { .. }
                | Stmt::SumType { .. }
                | Stmt::RecordType { .. }
                | Stmt::IntConsts { .. }
                | Stmt::TypeAlias { .. } => {}
            }
            continue;
        }
        let Some(e) = exprs.pop() else { return out };
        match e {
            Expr::Block { block, .. } | Expr::Loop { body: block, .. } => blocks.push(block),
            Expr::If { cond, then_blk, else_blk, .. } => {
                exprs.push(cond);
                blocks.push(then_blk);
                if let Some(b) = else_blk {
                    blocks.push(b);
                }
            }
            Expr::Match { scrutinee, arms, .. } => {
                exprs.push(scrutinee);
                for arm in arms {
                    exprs.extend(arm.guard.as_ref());
                    exprs.push(&arm.body);
                }
            }
            Expr::List { items, .. } | Expr::Tuple { items, .. } => exprs.extend(items),
            Expr::Binary { lhs, rhs, .. }
            | Expr::Cons { head: lhs, tail: rhs, .. }
            | Expr::Range { start: lhs, end: rhs, .. } => exprs.extend([lhs.as_ref(), rhs.as_ref()]),
            Expr::Project { recv, .. }
            | Expr::Field { recv, .. }
            | Expr::Not { operand: recv, .. }
            | Expr::Neg { operand: recv, .. }
            | Expr::Cast { operand: recv, .. }
            | Expr::Annotated { operand: recv, .. }
            | Expr::Lambda { body: recv, .. } => exprs.push(recv),
            Expr::RecordLit { fields, base, .. } => {
                exprs.extend(fields.iter().map(|f| &f.value));
                exprs.extend(base.as_deref());
            }
            Expr::Call { callee: recv, args, .. } | Expr::Method { recv, args, .. } => {
                exprs.push(recv);
                exprs.extend(args);
            }
            Expr::Return { value, .. } | Expr::Break { value, .. } => exprs.extend(value.as_deref()),
            Expr::Continue { .. }
            | Expr::Nat { .. }
            | Expr::IntConst { .. }
            | Expr::Bool { .. }
            | Expr::Var { .. }
            | Expr::Char { .. }
            | Expr::Str { .. }
            | Expr::Qualified { .. }
            | Expr::Error { .. }
            | Expr::Fail { .. } => {}
        }
    }
}

/// What an expression's subtree holds that `Lower::needs_ctl` asks about. A closure's or a `fn`'s body is
/// its own, so nothing inside one counts for the expressions around it.
#[derive(Clone, Copy, Default)]
struct Ctl {
    /// A `loop` or a `return`.
    leaves: bool,
    /// The most loops outside the expression that a `break` or `continue` in it crosses, 0 for one that is
    /// for the nearest, or `None` when a loop inside the expression owns every one.
    loose: Option<u32>,
}

impl Ctl {
    fn any(self) -> bool {
        self.leaves || self.loose.is_some()
    }
}

/// How much of a child's `Ctl` counts for the expression that holds it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// All but the `break`s and `continue`s owned by this many loops, whose bodies the child is in.
    Loops(u32),
    /// None: in a closure's or a `fn`'s body.
    Nothing,
}

impl Reach {
    const ALL: Reach = Reach::Loops(0);

    fn into_loop_body(self) -> Reach {
        match self {
            Reach::Loops(n) => Reach::Loops(n + 1),
            Reach::Nothing => Reach::Nothing,
        }
    }

    fn counts(self, child: Ctl) -> Ctl {
        match self {
            Reach::Loops(n) => Ctl { leaves: child.leaves, loose: child.loose.and_then(|left| left.checked_sub(n)) },
            Reach::Nothing => Ctl::default(),
        }
    }
}

/// The nearest expressions under `b`'s statements and tail, each with how it reaches the expression that
/// holds `b`. A statement loop's body nests without an expression between, so its statements are
/// walked here too.
fn block_children<'a>(b: &'a Block, reach: Reach, out: &mut Vec<(&'a Expr, Reach)>) {
    let mut blocks = vec![(b, reach)];
    while let Some((b, reach)) = blocks.pop() {
        for s in &b.stmts {
            match s {
                Stmt::Let { value, .. }
                | Stmt::LetPat { value, .. }
                | Stmt::Assign { value, .. }
                | Stmt::Expr(value) => {
                    out.push((value, reach));
                }
                Stmt::LetElse { value, else_blk, .. } => {
                    out.push((value, reach));
                    blocks.push((else_blk, reach));
                }
                Stmt::Assert { cond, .. } => out.push((cond, reach)),
                Stmt::While { cond, body, .. } => {
                    out.push((cond, reach));
                    blocks.push((body, reach.into_loop_body()));
                }
                Stmt::For { start, end, body, .. } => {
                    out.extend([(start.as_ref(), reach), (end.as_ref(), reach)]);
                    blocks.push((body, reach.into_loop_body()));
                }
                Stmt::ForEach { list, body, .. } => {
                    out.push((list, reach));
                    blocks.push((body, reach.into_loop_body()));
                }
                Stmt::StepLoop { init, cond, step, body, .. } => {
                    out.extend(crate::exits::clause_values(init.iter().chain(step.as_deref())).map(|v| (v, reach)));
                    out.extend(cond.iter().map(|c| (c, reach)));
                    blocks.push((body, reach.into_loop_body()));
                }
                Stmt::Fn { body, .. } => blocks.push((body, Reach::Nothing)),
                Stmt::Error { .. }
                | Stmt::SumType { .. }
                | Stmt::RecordType { .. }
                | Stmt::IntConsts { .. }
                | Stmt::TypeAlias { .. } => {}
            }
        }
        out.extend(b.tail.as_deref().map(|t| (t, reach)));
    }
}

/// The nearest expressions under `e`, each with how it reaches `e`.
fn children<'a>(e: &'a Expr, out: &mut Vec<(&'a Expr, Reach)>) {
    let all = Reach::ALL;
    match e {
        Expr::List { items, .. } | Expr::Tuple { items, .. } => out.extend(items.iter().map(|i| (i, all))),
        Expr::Binary { lhs, rhs, .. }
        | Expr::Cons { head: lhs, tail: rhs, .. }
        | Expr::Range { start: lhs, end: rhs, .. } => out.extend([(lhs.as_ref(), all), (rhs.as_ref(), all)]),
        Expr::Project { recv, .. }
        | Expr::Field { recv, .. }
        | Expr::Not { operand: recv, .. }
        | Expr::Neg { operand: recv, .. }
        | Expr::Cast { operand: recv, .. }
        | Expr::Annotated { operand: recv, .. } => {
            out.push((recv, all));
        }
        Expr::RecordLit { fields, base, .. } => {
            out.extend(fields.iter().map(|f| (&f.value, all)));
            out.extend(base.as_deref().map(|b| (b, all)));
        }
        Expr::Call { callee: recv, args, .. } | Expr::Method { recv, args, .. } => {
            out.push((recv, all));
            out.extend(args.iter().map(|a| (a, all)));
        }
        Expr::Break { value, .. } | Expr::Return { value, .. } => out.extend(value.as_deref().map(|v| (v, all))),
        Expr::Match { scrutinee, arms, .. } => {
            out.push((scrutinee, all));
            for arm in arms {
                out.extend(arm.guard.as_ref().map(|g| (g, all)));
                out.push((&arm.body, all));
            }
        }
        Expr::If { cond, then_blk, else_blk, .. } => {
            out.push((cond, all));
            block_children(then_blk, all, out);
            if let Some(b) = else_blk {
                block_children(b, all, out);
            }
        }
        Expr::Block { block: b, .. } => block_children(b, all, out),
        Expr::Loop { body: b, .. } => block_children(b, all.into_loop_body(), out),
        Expr::Lambda { body, .. } => out.push((body, Reach::Nothing)),
        Expr::Continue { .. }
        | Expr::Nat { .. }
        | Expr::IntConst { .. }
        | Expr::Bool { .. }
        | Expr::Var { .. }
        | Expr::Char { .. }
        | Expr::Str { .. }
        | Expr::Qualified { .. }
        | Expr::Error { .. }
        | Expr::Fail { .. } => {}
    }
}

/// How often `b` reads each name, in a `fn` or closure body too and whichever binding of the name is meant.
pub(crate) fn reads(b: &Block) -> HashMap<&str, usize> {
    let (mut reads, mut work) = (HashMap::new(), Vec::new());
    block_children(b, Reach::ALL, &mut work);
    while let Some((e, _)) = work.pop() {
        if let Expr::Var { name, .. } = e {
            *reads.entry(name.as_str()).or_default() += 1;
        }
        children(e, &mut work);
    }
    reads
}

/// The `Ctl` of every expression under `roots`, worked out bottom-up in one pass, so asking about each
/// expression in turn costs no more than the tree's size. Keyed by address: see `Lower::ctl`.
fn ctl_table(roots: Vec<(&Expr, Reach)>) -> HashMap<*const Expr, Ctl> {
    let mut order = Vec::new();
    let mut work: Vec<&Expr> = roots.into_iter().map(|(e, _)| e).collect();
    let mut kids = Vec::new();
    while let Some(e) = work.pop() {
        order.push(e);
        children(e, &mut kids);
        work.extend(kids.drain(..).map(|(c, _)| c));
    }
    #[cfg(test)]
    tests::CTL_NODES.with(|n| n.set(n.get() + order.len()));
    // `order` has each expression before its children, so walking it backwards meets the children first.
    let mut table: HashMap<*const Expr, Ctl> = HashMap::with_capacity(order.len());
    for &e in order.iter().rev() {
        let mut ctl = match e {
            Expr::Return { .. } | Expr::Loop { .. } => Ctl { leaves: true, loose: None },
            Expr::Break { label, .. } | Expr::Continue { label, .. } => {
                Ctl { leaves: false, loose: crossed(label.as_ref()) }
            }
            _ => Ctl::default(),
        };
        children(e, &mut kids);
        for (c, reach) in kids.drain(..) {
            let child = reach.counts(table.get(&std::ptr::from_ref(c)).copied().unwrap_or_default());
            ctl.leaves |= child.leaves;
            ctl.loose = ctl.loose.max(child.loose);
        }
        table.insert(std::ptr::from_ref(e), ctl);
    }
    table
}

/// The expressions lowering takes out of an expression with an exit in it, each into a variable that the exit
/// may leave unread: the parts `lower_val_at` keeps before an exit, and the value each branch of an exiting
/// part stores, and each `loop`, whose value comes from its flag. `typeck` records the type of each, for
/// `demand_at`. Empty for a program with no exit and no `loop`. Each expression is met a fixed number of
/// times, however deep the program nests, and one with an exit in it is kept only where a branch ends with
/// it: `(1, (1, (1, return 7)))` would otherwise have a type recorded for every level, each holding the next.
pub(crate) fn kept_parts(program: &Program) -> HashSet<*const Expr> {
    let mut roots = Vec::new();
    block_children(&program.block, Reach::ALL, &mut roots);
    let mut work: Vec<&Expr> = roots.iter().map(|&(e, _)| e).collect();
    let table = ctl_table(roots);
    let mut kept = HashSet::new();
    if !table.values().any(|ctl| ctl.any()) {
        return kept;
    }
    let exits = |e: &Expr| table.get(&std::ptr::from_ref(e)).is_some_and(|ctl| ctl.any());
    // Where a branch of an exiting part ends, met before the expression itself is.
    let mut stored: HashSet<*const Expr> = HashSet::new();
    let mut kids = Vec::new();
    while let Some(e) = work.pop() {
        if exits(e) {
            let parts = parts_of(e);
            let last = parts.iter().rposition(|p| exits(p)).unwrap_or(0);
            kept.extend(parts[..last].iter().map(|&p| std::ptr::from_ref(p)));
        }
        let ends_a_branch = stored.contains(&std::ptr::from_ref(e));
        if exits(e) || ends_a_branch {
            match e {
                Expr::If { then_blk, else_blk, .. } => {
                    let blocks = std::iter::once(then_blk).chain(else_blk);
                    stored.extend(blocks.filter_map(|b| b.tail.as_deref()).map(std::ptr::from_ref));
                }
                Expr::Block { block, .. } => stored.extend(block.tail.as_deref().map(std::ptr::from_ref)),
                Expr::Match { arms, .. } => stored.extend(arms.iter().map(|a| std::ptr::from_ref(&a.body))),
                Expr::Annotated { operand, .. } => {
                    stored.insert(std::ptr::from_ref(operand.as_ref()));
                }
                _ if ends_a_branch || matches!(e, Expr::Loop { .. }) => {
                    kept.insert(std::ptr::from_ref(e));
                }
                _ => {}
            }
        }
        children(e, &mut kids);
        work.extend(kids.drain(..).map(|(c, _)| c));
    }
    kept
}

/// `lower_val_at` when `e` needs it, else `e` lowered as it always is.
fn lower_value_at(
    g: &mut Lower<'_>,
    e: &Expr,
    cx: Cx,
    pre: &mut Vec<Pre>,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    if g.needs_ctl(e) {
        let rest = lower_val_at(g, e, cx, pre, log, spans);
        g.with_owned(&[&rest], |g| lower_expr_at(g, &rest, spans))
    } else {
        lower_expr_at(g, e, spans)
    }
}

/// `e` in a value position, `cx` (an inner one) saying what its exits leave: its exits, `loop`s and the
/// parts evaluated before them become spine items on `pre`, left to right, and what is returned is the
/// rest of `e`, with no exit in it, reading their results. The flags the items set go to `log`.
#[allow(clippy::too_many_lines)]
fn lower_val_at(
    g: &mut Lower<'_>,
    e: &Expr,
    cx: Cx,
    pre: &mut Vec<Pre>,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Expr {
    let span = e.span();
    let unused = Expr::Nat { value: 0, span };
    match e {
        // The exits: the flag is set, and the value in their place is never read.
        Expr::Return { .. } | Expr::Break { .. } | Expr::Continue { .. } => {
            let mut flags = Flags::new();
            let first = lower_ctl_expr_at(g, e, cx.inner(), &mut flags, spans);
            log.extend(flags.iter().copied());
            pre.push(Pre::Run { first, flags, cx, at: span });
            unused
        }
        // `let mut $break{n} = $nil; while $is_empty($break{n}) { body }` and then `$head($break{n})`, or
        // with no `break` to take, `while true { body }`; a `return` in the body stops it as well.
        Expr::Loop { body, span, .. } => {
            let id = mint(g, *span, spans);
            let mut inner = Flags::new();
            let turn = lower_loop_body_at(g, body, cx.value_loop_body(id), &mut inner, spans);
            let brk = inner.remove(&Flag::BreakVal(id));
            let test = if brk {
                call_on_flag_at(g, "$is_empty", Flag::BreakVal(id), *span, spans)
            } else {
                bool_at(g, true, *span, spans)
            };
            let parts = LoopParts { id, span: *span, test, body: turn, step: None, guard_step: false };
            let mut flags = Flags::new();
            let loop_ = loop_at(g, parts, |_, _, turn| turn, inner, &mut flags, spans);
            if brk {
                let nil = var_at(g, "$nil", *span, spans);
                pre.push(Pre::Bind { name: Flag::BreakVal(id).name(), mutable: true, value: nil, at: *span });
            }
            log.extend(flags.iter().copied());
            pre.push(Pre::Run { first: loop_, flags, cx, at: *span });
            if !brk {
                return unused;
            }
            let value = call_on_flag_at(g, "$head", Flag::BreakVal(id), *span, spans);
            let value = demand_at(g, e, value);
            let name = val_name(id);
            pre.push(Pre::Bind { name: name.clone(), mutable: false, value, at: *span });
            Expr::Var { name, span: *span }
        }
        // `let mut $val{n} = ();` then the whole `if`, `match` or block on the spine, each branch
        // storing its value there.
        Expr::If { .. } | Expr::Match { .. } | Expr::Block { .. } => {
            let id = mint(g, span, spans);
            let name = val_name(id);
            let unit = Core::Unit(mint(g, span, spans));
            pre.push(Pre::Bind { name: name.clone(), mutable: true, value: unit, at: span });
            let mut flags = Flags::new();
            let first = lower_ctl_expr_at(g, e, cx.into(id), &mut flags, spans);
            log.extend(flags.iter().copied());
            pre.push(Pre::Run { first, flags, cx, at: span });
            Expr::Var { name, span }
        }
        // The right side runs only when it decides the answer, as `lower_expr_at`'s `&&` and `||` do.
        Expr::Binary { op: op @ (ast::BinOp::And | ast::BinOp::Or), lhs, rhs, span } => {
            let left = if g.needs_ctl(lhs) {
                std::borrow::Cow::Owned(lower_val_at(g, lhs, cx, pre, log, spans))
            } else {
                std::borrow::Cow::Borrowed(lhs.as_ref())
            };
            if !g.needs_ctl(rhs) {
                return Expr::Binary { op: *op, lhs: Box::new(left.into_owned()), rhs: rhs.clone(), span: *span };
            }
            let id = mint(g, *span, spans);
            let name = val_name(id);
            let value = g.with_owned(&[&left], |g| lower_expr_at(g, &left, spans));
            pre.push(Pre::Bind { name: name.clone(), mutable: true, value, at: *span });
            let mut flags = Flags::new();
            let right = Box::new(lower_ctl_expr_at(g, rhs, cx.into(id), &mut flags, spans));
            let test = Box::new(var_at(g, &name, *span, spans));
            let skip = Box::new(Core::Unit(mint(g, *span, spans)));
            let (then, els) = if *op == ast::BinOp::And { (right, skip) } else { (skip, right) };
            let first = Core::If(mint(g, *span, spans), test, then, els);
            log.extend(flags.iter().copied());
            pre.push(Pre::Run { first, flags, cx, at: *span });
            Expr::Var { name, span: *span }
        }
        // Every other expression evaluates its parts left to right. Those up to the last one with an
        // exit are evaluated first, each kept in a `$tmp{n}` unless reading it again changes nothing.
        _ => {
            let parts = parts_of(e);
            let Some(last) = parts.iter().rposition(|p| g.needs_ctl(p)) else { return e.clone() };
            // A called name is read in place, after the arguments, so a call to a `fn` keeps its name, but only
            // when no assignment anywhere in the program stores into that name: an argument can call a
            // closure or `fn` that does, which the argument's own text does not show. Any other callee is
            // read first, into a `$tmp{n}`.
            let fixed_callee = match e {
                Expr::Call { callee, .. } => match callee.unannotated() {
                    Expr::Var { name, .. } => !g.is_assigned(name),
                    Expr::Qualified { .. } => true,
                    _ => false,
                },
                _ => false,
            };
            let mut done = Vec::with_capacity(last + 1);
            for (i, part) in parts.into_iter().enumerate().take(last + 1) {
                let callee = i == 0 && fixed_callee;
                let rest = if g.needs_ctl(part) {
                    std::borrow::Cow::Owned(lower_val_at(g, part, cx, pre, log, spans))
                } else {
                    std::borrow::Cow::Borrowed(part)
                };
                done.push(if i < last && !callee { keep_at(g, rest, pre, spans) } else { rest.into_owned() });
            }
            rebuild(e, done)
        }
    }
}

/// The parts of `e` in the order they are evaluated; none for an expression that has none to hoist.
fn parts_of(e: &Expr) -> Vec<&Expr> {
    match e {
        Expr::Binary { lhs, rhs, .. } | Expr::Cons { head: lhs, tail: rhs, .. } => vec![lhs.as_ref(), rhs.as_ref()],
        Expr::Range { start, end, .. } => vec![start.as_ref(), end.as_ref()],
        Expr::List { items, .. } | Expr::Tuple { items, .. } => items.iter().collect(),
        Expr::Call { callee, args, .. } => std::iter::once(callee.as_ref()).chain(args).collect(),
        Expr::Method { recv, args, .. } => std::iter::once(recv.as_ref()).chain(args).collect(),
        Expr::RecordLit { fields, base, .. } => fields.iter().map(|f| &f.value).chain(base.as_deref()).collect(),
        Expr::Project { recv, .. }
        | Expr::Field { recv, .. }
        | Expr::Not { operand: recv, .. }
        | Expr::Neg { operand: recv, .. }
        | Expr::Cast { operand: recv, .. }
        | Expr::Annotated { operand: recv, .. } => vec![recv.as_ref()],
        _ => Vec::new(),
    }
}

/// `e` with its first parts, in `parts_of`'s order, replaced by `done`. Only `e`'s own node and the parts
/// after `done` are copied: copying the parts `done` stands for would copy the rest of a chain or a nest
/// again at every level `lower_val_at` descends.
fn rebuild(e: &Expr, done: Vec<Expr>) -> Expr {
    let mut done = done.into_iter();
    let mut next = |p: &Expr| done.next().unwrap_or_else(|| p.clone());
    match e {
        Expr::Binary { op, lhs, rhs, span } => {
            let lhs = Box::new(next(lhs));
            Expr::Binary { op: *op, lhs, rhs: Box::new(next(rhs)), span: *span }
        }
        Expr::Cons { head, tail, span } => {
            let head = Box::new(next(head));
            Expr::Cons { head, tail: Box::new(next(tail)), span: *span }
        }
        Expr::Range { start, end, inclusive, span } => {
            let start = Box::new(next(start));
            Expr::Range { start, end: Box::new(next(end)), inclusive: *inclusive, span: *span }
        }
        Expr::List { items, span } => Expr::List { items: items.iter().map(next).collect(), span: *span },
        Expr::Tuple { items, span } => Expr::Tuple { items: items.iter().map(next).collect(), span: *span },
        Expr::Call { callee, args, span } => {
            let callee = Box::new(next(callee));
            Expr::Call { callee, args: args.iter().map(next).collect(), span: *span }
        }
        Expr::Method { recv, name, args, name_span, span } => {
            let recv = Box::new(next(recv));
            Expr::Method {
                recv,
                name: name.clone(),
                args: args.iter().map(next).collect(),
                name_span: *name_span,
                span: *span,
            }
        }
        Expr::RecordLit { name, name_span, fields, base, written, span } => {
            let fields = fields
                .iter()
                .map(|f| FieldInit {
                    name: f.name.clone(),
                    name_span: f.name_span,
                    value: next(&f.value),
                    shorthand: f.shorthand,
                })
                .collect();
            let base = base.as_deref().map(|b| Box::new(next(b)));
            let written = written.clone();
            Expr::RecordLit { name: name.clone(), name_span: *name_span, fields, base, written, span: *span }
        }
        Expr::Project { recv, index, index_span, span } => {
            Expr::Project { recv: Box::new(next(recv)), index: *index, index_span: *index_span, span: *span }
        }
        Expr::Field { recv, name, name_span, span } => {
            Expr::Field { recv: Box::new(next(recv)), name: name.clone(), name_span: *name_span, span: *span }
        }
        Expr::Not { operand, span } => Expr::Not { operand: Box::new(next(operand)), span: *span },
        Expr::Neg { operand, span } => Expr::Neg { operand: Box::new(next(operand)), span: *span },
        Expr::Cast { target, operand, span } => {
            Expr::Cast { target: *target, operand: Box::new(next(operand)), span: *span }
        }
        Expr::Annotated { operand, ty, span } => {
            Expr::Annotated { operand: Box::new(next(operand)), ty: ty.clone(), span: *span }
        }
        _ => e.clone(),
    }
}

/// `e`, already evaluated: `let $tmp{n} = e;` on `pre`, unless reading `e` later answers the same. A
/// borrowed `e` is copied only when it is read again in place.
fn keep_at(
    g: &mut Lower<'_>,
    e: std::borrow::Cow<'_, Expr>,
    pre: &mut Vec<Pre>,
    spans: &mut Vec<(NodeId, Span)>,
) -> Expr {
    let fixed = match e.unannotated() {
        Expr::Var { name, .. } => name.starts_with('$'),
        Expr::Nat { .. }
        | Expr::IntConst { .. }
        | Expr::Bool { .. }
        | Expr::Char { .. }
        | Expr::Str { .. }
        | Expr::Qualified { .. }
        | Expr::Lambda { .. } => true,
        Expr::Neg { operand, .. } => matches!(operand.unannotated(), Expr::Nat { .. }),
        _ => false,
    };
    if fixed {
        return e.into_owned();
    }
    let span = e.span();
    let id = mint(g, span, spans);
    let name = format!("$tmp{id}");
    // An exit after the part may leave before anything reads it, so λ walks it here.
    let lowered = g.with_owned(&[&e], |g| lower_expr_at(g, &e, spans));
    let value = demand_at(g, &e, lowered);
    pre.push(Pre::Bind { name: name.clone(), mutable: false, value, at: span });
    Expr::Var { name, span }
}

/// A `match` with a guard that has an exit in it, storing into `cx`'s `dest`: `let $match{n} = e; let
/// mut $go{n} = true;` and then, for each arm, `if $go{n} { if T { binds; if G { $go{n} = false; B } } }`,
/// each arm after one that may exit guarded by its flags.
fn lower_guarded_match_at(
    g: &mut Lower<'_>,
    scrutinee: &Expr,
    arms: &[MatchArm],
    span: Span,
    cx: Cx,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let id = mint(g, span, spans);
    let root = format!("$match{id}");
    let go = format!("$go{id}");
    let lowered = lower_expr_at(g, scrutinee, spans);
    let value = demand_at(g, scrutinee, lowered);
    let (kept, exhaustive): (Vec<&MatchArm>, bool) = match with_sums(|sums| crate::pattern::check_arms(arms, sums)) {
        Ok(report) => (report.reachable_arms(arms).collect(), report.missing.is_none()),
        Err(_) => (arms.iter().collect(), false),
    };
    let mut pre = vec![Pre::Bind { name: root.clone(), mutable: false, value, at: span }];
    let yes = bool_at(g, true, span, spans);
    pre.push(Pre::Bind { name: go.clone(), mutable: true, value: yes, at: span });
    for arm in kept {
        let at = arm.span;
        let mut flags = Flags::new();
        let mut plan = Plan::default();
        let mut binds = Vec::new();
        plan.binds(&arm.pattern, ROOT, g.types, &mut binds);
        let mut test_plan = Plan::default();
        let mut tests = Vec::new();
        test_plan.test(&arm.pattern, ROOT, g.types, &mut tests);
        let mut emit = Emit::new(g, spans, &test_plan, &root);
        let mut steps = Vec::new();
        emit.tests(&tests, &mut steps);
        let test = emit.fold_test(steps, None, arm.pattern.span);
        let mut emit = Emit::new(g, spans, &plan, &root);
        let mut bound = Vec::new();
        emit.binds(&binds, &mut bound);
        let (g2, spans2) = (&mut *emit.g, &mut *emit.spans);
        let no = bool_at(g2, false, at, spans2);
        let taken = Core::Assign(mint(g2, at, spans2), go.clone(), Box::new(no));
        let body = lower_ctl_expr_at(g2, &arm.body, cx, &mut flags, spans2);
        let hit = Core::Seq(mint(g2, at, spans2), Box::new(taken), Box::new(body));
        let hit = match &arm.guard {
            Some(guard) => {
                let mut gpre = Vec::new();
                let gv = lower_value_at(g2, guard, cx.inner(), &mut gpre, &mut flags, spans2);
                let miss = Core::Unit(mint(g2, at, spans2));
                let if_ = Core::If(mint(g2, at, spans2), Box::new(gv), Box::new(hit), Box::new(miss));
                assemble_at(g2, gpre, if_, spans2)
            }
            None => hit,
        };
        let hit = emit.fold(bound, hit);
        let miss = Core::Unit(mint(g, at, spans));
        let tested = Core::If(mint(g, at, spans), Box::new(test), Box::new(hit), Box::new(miss));
        let searching = var_at(g, &go, at, spans);
        let miss = Core::Unit(mint(g, at, spans));
        let first = Core::If(mint(g, at, spans), Box::new(searching), Box::new(tested), Box::new(miss));
        log.extend(flags.iter().copied());
        pre.push(Pre::Run { first, flags, cx: cx.inner(), at });
    }
    if !exhaustive {
        let searching = var_at(g, &go, span, spans);
        let error = var_at(g, "$error", span, spans);
        let error = store_at(g, cx, error, span, spans);
        let miss = Core::Unit(mint(g, span, spans));
        let first = Core::If(mint(g, span, spans), Box::new(searching), Box::new(error), Box::new(miss));
        pre.push(Pre::Run { first, flags: Flags::new(), cx: cx.inner(), at: span });
    }
    let done = Core::Unit(mint(g, span, spans));
    assemble_at(g, pre, done, spans)
}

/// A loop's body, `cx` being the loop's own: inside it `g.loops` ends with that loop.
fn lower_loop_body_at(g: &mut Lower<'_>, b: &Block, cx: Cx, log: &mut Flags, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let around = g.loops.len();
    g.loops.extend(cx.loop_id);
    let body = lower_ctl_block_at(g, b, cx, log, spans);
    g.loops.truncate(around);
    body
}

fn lower_ctl_block_at(g: &mut Lower<'_>, b: &Block, cx: Cx, log: &mut Flags, spans: &mut Vec<(NodeId, Span)>) -> Core {
    if cx.dest.is_some() && b.stmts.iter().any(|s| matches!(s, Stmt::Fn { .. })) {
        return lower_stored_fn_block_at(g, b, cx, log, spans);
    }
    lower_items_at(g, &b.stmts, b.tail.as_deref(), b.span, cx, log, spans)
}

/// A block holding a `fn`, whose value goes to `cx`'s `dest`: with no exit in it, the whole block is the
/// value stored, since λ refuses a store into `$val{n}` after a `fn` statement.
#[inline(never)]
fn lower_stored_fn_block_at(
    g: &mut Lower<'_>,
    b: &Block,
    cx: Cx,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    if g.block_needs_ctl(b) {
        return lower_items_at(g, &b.stmts, b.tail.as_deref(), b.span, cx, log, spans);
    }
    // What `lower_expr_at` makes of `b` as a block expression, without building one.
    let v = lower_block_at(g, b, spans);
    store_at(g, cx, v, b.span, spans)
}

/// The body of the fn or closure whose `Lambda` is `id`, written at `at`, opened by
/// `let mut $return{id} = $nil` when a `return` in it sets that flag.
fn with_return_at(
    g: &mut Lower<'_>,
    id: NodeId,
    body: Core,
    log: &Flags,
    at: Span,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let flag = Flag::Return(id);
    if !log.contains(&flag) {
        return body;
    }
    let nil = var_at(g, "$nil", at, spans);
    flag_let_at(g, flag, nil, body, at, spans)
}

/// A fn's body block, lowered as `with_return_at` says.
fn lower_fn_body_at(g: &mut Lower<'_>, id: NodeId, body: &Block, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let mut log = Flags::new();
    let core = lower_ctl_block_at(g, body, Cx::body(id), &mut log, spans);
    with_return_at(g, id, core, &log, at, spans)
}

/// Rule 3, when `e` is a guard clause: `if c { A } else { F } rest` where `A` always exits and `F`
/// (perhaps missing) has no exit, or the other way round, is `if c { A' } else { F'; rest }`. `F'`
/// is lowered on its own, so its `let`s do not reach `rest`. `Err` hands `acc` back otherwise.
fn guard_clause_at(
    g: &mut Lower<'_>,
    expr: &Expr,
    cx: Cx,
    acc: Core,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Result<Core, Core> {
    use crate::exits::{block_always_exits, has_exit};
    let Expr::If { cond, then_blk, else_blk, span, .. } = expr else { return Err(acc) };
    if g.needs_ctl(cond) || cx.literal_exits && matches!(cond.as_ref(), Expr::Bool { .. }) {
        return Err(acc);
    }
    if cx.fn_id.is_none() && cx.loop_id.is_none() {
        return Err(acc);
    }
    let leaves = |b: &Block| with_sums(|sums| block_always_exits(b, sums));
    let then_leaves = leaves(then_blk) && !else_blk.as_ref().is_some_and(has_exit);
    let else_leaves = else_blk.as_ref().is_some_and(leaves) && !has_exit(then_blk);
    if !then_leaves && !else_leaves {
        return Err(acc);
    }
    let test = Box::new(lower_expr_at(g, cond, spans));
    // The branch that falls through to `rest` stands before it, as any other item does.
    let mut branch = |g: &mut Lower<'_>, b: &Block, leaves: bool, spans: &mut Vec<(NodeId, Span)>| {
        lower_ctl_block_at(g, b, if leaves { cx } else { cx.inner() }, log, spans)
    };
    let then_c = branch(g, then_blk, then_leaves, spans);
    let else_c = else_blk.as_ref().map(|b| branch(g, b, else_leaves, spans));
    let rest = |g: &mut Lower<'_>, spans: &mut Vec<(NodeId, Span)>, first: Option<Core>| match first {
        Some(first) => Core::Seq(mint(g, *span, spans), Box::new(first), Box::new(acc)),
        None => acc,
    };
    let (then_c, else_c) = if then_leaves {
        (then_c, rest(g, spans, else_c))
    } else {
        (rest(g, spans, Some(then_c)), else_c.unwrap_or_else(|| Core::Unit(mint(g, *span, spans))))
    };
    Ok(Core::If(mint(g, *span, spans), test, Box::new(then_c), Box::new(else_c)))
}

/// Rule 4 on `item`, an item lowered as `Seq(id, S', rest)`: `rest` runs only while none of
/// `flags` is set. Every node takes the item's span `at`.
fn guard_at(g: &mut Lower<'_>, item: Core, flags: &Flags, cx: Cx, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let mut item = item;
    let Core::Seq(_, _, slot) = &mut item else { return item };
    // A placeholder, not a minted node: it is replaced below before anything can see it.
    let mut rest = std::mem::replace(slot.as_mut(), Core::Unit(0));
    for &flag in flags.iter().rev() {
        let v = match (cx.loop_id, cx.fn_id) {
            (None, Some(f)) => call_on_flag_at(g, "$head", Flag::Return(f), at, spans),
            _ => Core::Unit(mint(g, at, spans)),
        };
        rest = match flag {
            Flag::Return(_) | Flag::BreakVal(_) => {
                let empty = call_on_flag_at(g, "$is_empty", flag, at, spans);
                Core::If(mint(g, at, spans), Box::new(empty), Box::new(rest), Box::new(v))
            }
            Flag::Break(_) | Flag::Continue(_) => {
                let set = var_at(g, &flag.name(), at, spans);
                Core::If(mint(g, at, spans), Box::new(set), Box::new(v), Box::new(rest))
            }
        };
    }
    **slot = rest;
    item
}

/// A loop's parts as its statement gives them: the `While` id and span, the condition, the
/// lowered body, and a `for`'s step with the span its `Seq` takes.
struct LoopParts {
    id: NodeId,
    span: Span,
    test: Core,
    body: Core,
    step: Option<(Core, Span)>,
    /// Skip the step after a turn that set this loop's `break` flag or a `return` flag: a written
    /// step is observable, a hidden counter's is not.
    guard_step: bool,
}

/// A `for` statement's parts.
#[derive(Clone, Copy)]
struct ForParts<'a> {
    var: &'a Param,
    start: &'a Expr,
    end: &'a Expr,
    body: &'a Block,
    span: Span,
}

#[derive(Clone, Copy)]
struct ForEachParts<'a> {
    pattern: &'a Pattern,
    list: &'a Expr,
    body: &'a Block,
    span: Span,
}

/// `test` while `flag` is unset, and `false` once an exit has set it.
fn until_set_at(g: &mut Lower<'_>, flag: Flag, test: Core, span: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let (read, unset) = match flag {
        Flag::Return(_) | Flag::BreakVal(_) => (call_on_flag_at(g, "$is_empty", flag, span, spans), true),
        Flag::Break(_) | Flag::Continue(_) => (var_at(g, &flag.name(), span, spans), false),
    };
    let no = Box::new(bool_at(g, false, span, spans));
    let test = Box::new(test);
    let (then, els) = if unset { (test, no) } else { (no, test) };
    Core::If(mint(g, span, spans), Box::new(read), then, els)
}

/// Rules 6 to 8: the `While` for `parts`, its body's flags `inner` tested in its test, its own declared
/// around it. `each` wraps one turn of the body (and step). The rest of `inner`, a `return`'s flag and those of
/// the loops around this one, goes on to `log`.
fn loop_at(
    g: &mut Lower<'_>,
    parts: LoopParts,
    each: impl FnOnce(&mut Lower<'_>, &mut Vec<(NodeId, Span)>, Core) -> Core,
    mut inner: Flags,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let LoopParts { id, span, test, body, step, guard_step } = parts;
    let brk = inner.remove(&Flag::Break(id));
    let cont = inner.remove(&Flag::Continue(id));
    let ret = inner.iter().find(|f| matches!(f, Flag::Return(_))).copied();
    log.extend(inner.iter().copied());
    let mut turn = match step {
        Some((mut step, at)) => {
            if guard_step && let Some(flag) = ret {
                let empty = call_on_flag_at(g, "$is_empty", flag, at, spans);
                let skip = Core::Unit(mint(g, at, spans));
                step = Core::If(mint(g, at, spans), Box::new(empty), Box::new(step), Box::new(skip));
            }
            if guard_step && brk {
                let set = var_at(g, &Flag::Break(id).name(), at, spans);
                let skip = Core::Unit(mint(g, at, spans));
                step = Core::If(mint(g, at, spans), Box::new(set), Box::new(skip), Box::new(step));
            }
            Core::Seq(mint(g, at, spans), Box::new(body), Box::new(step))
        }
        None => body,
    };
    if cont {
        let f = bool_at(g, false, span, spans);
        let reset = set_flag_at(g, Flag::Continue(id), f, span, spans);
        turn = Core::Seq(mint(g, span, spans), Box::new(reset), Box::new(turn));
    }
    let turn = each(g, spans, turn);
    let mut test = test;
    for &flag in &inner {
        test = until_set_at(g, flag, test, span, spans);
    }
    if brk {
        test = until_set_at(g, Flag::Break(id), test, span, spans);
    }
    let mut loop_ = Core::While(id, Box::new(test), Box::new(turn));
    for (on, flag) in [(cont, Flag::Continue(id)), (brk, Flag::Break(id))] {
        if on {
            let f = bool_at(g, false, span, spans);
            loop_ = flag_let_at(g, flag, f, loop_, span, spans);
        }
    }
    loop_
}

/// `for var in start..end { body }` onto `acc`, as the `while` a person would write: `let mut $for{n} =
/// start; let $end{n} = end; while $for{n} < $end{n} { let var = $for{n}; body; $for{n} = $for{n} + 1 }`.
/// Both bounds are read once, outside `var`'s scope, and the test precedes the step, so the counter
/// never passes `end`. `n` is the `While`'s own id: λ gives every same-named mutable in one region one
/// store slot, so nested loops sharing one `$for` would share one counter. Spans: the hidden `let`s,
/// the outer `Seq` and the `While` take the statement's; the test, the step and the `Seq` placing it
/// take the range's; `let var` and its `Var` take the variable's.
fn lower_for_at(
    g: &mut Lower<'_>,
    f: ForParts<'_>,
    cx: Cx,
    acc: Core,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    fn at(g: &mut Lower<'_>, spans: &mut Vec<(NodeId, Span)>, s: Span) -> NodeId {
        let id = g.fresh();
        spans.push((id, s));
        id
    }
    let ForParts { var, start, end, body, span } = f;
    let is_int = g.types.get(&(span, TypedSite::Range)) == Some(&Ty::Int);
    let while_id = at(g, spans, span);
    let counter = format!("$for{while_id}");
    let bound = format!("$end{while_id}");
    let range = start.span().merge(end.span());
    let (start, end) = lower_bounds_at(g, start, end, spans);
    let test = Core::BinOp(
        at(g, spans, range),
        if is_int { BinOp::ILt } else { BinOp::Lt },
        Box::new(Core::Var(at(g, spans, range), counter.clone())),
        Box::new(Core::Var(at(g, spans, range), bound.clone())),
    );
    let mut inner = Flags::new();
    let body = lower_loop_body_at(g, body, cx.loop_body(while_id), &mut inner, spans);
    let step_one = if is_int { Core::Int(at(g, spans, range), 1) } else { Core::Nat(at(g, spans, range), 1) };
    let next = Core::BinOp(
        at(g, spans, range),
        if is_int { BinOp::IAdd } else { BinOp::Add },
        Box::new(Core::Var(at(g, spans, range), counter.clone())),
        Box::new(step_one),
    );
    let step = Core::Assign(at(g, spans, range), counter.clone(), Box::new(next));
    // The step runs after the body, so a `continue` still steps the counter.
    let parts = LoopParts { id: while_id, span, test, body, step: Some((step, range)), guard_step: false };
    let each = |g: &mut Lower<'_>, spans: &mut Vec<(NodeId, Span)>, iter: Core| Core::Let {
        id: at(g, spans, var.span),
        name: var.name.clone(),
        mutable: false,
        value: Box::new(Core::Var(at(g, spans, var.span), counter.clone())),
        body: Box::new(iter),
    };
    let loop_ = loop_at(g, parts, each, inner, log, spans);
    let with_end =
        Core::Let { id: at(g, spans, span), name: bound, mutable: false, value: Box::new(end), body: Box::new(loop_) };
    let with_start = Core::Let {
        id: at(g, spans, span),
        name: counter,
        mutable: true,
        value: Box::new(start),
        body: Box::new(with_end),
    };
    Core::Seq(at(g, spans, span), Box::new(with_start), Box::new(acc))
}

/// A counted loop's bounds, lowered in order. λ walks each that may fault: `i < 0` reads only the `0`, so a
/// fault in the start would be lost.
fn lower_bounds_at(g: &mut Lower<'_>, start: &Expr, end: &Expr, spans: &mut Vec<(NodeId, Span)>) -> (Core, Core) {
    let lowered = lower_expr_at(g, start, spans);
    let start = demand_at(g, start, lowered);
    let lowered = lower_expr_at(g, end, spans);
    (start, demand_at(g, end, lowered))
}

/// `for var in start..=end { body }` onto `acc`: `let mut $for{n} = start; let $end{n} = end; let mut
/// $more{n} = $for{n} <= $end{n}; while $more{n} { let var = $for{n}; body; $more{n} = $for{n} < $end{n};
/// if $more{n} { $for{n} = $for{n} + 1 } }`. Skip the final increment: it could exceed the backend's
/// numeric ceiling even when the last item fits. Names and spans as `lower_for_at`'s, `$more{n}`'s `let`
/// taking the statement's span and its two comparisons the range's.
fn lower_inclusive_for_at(
    g: &mut Lower<'_>,
    f: ForParts<'_>,
    cx: Cx,
    acc: Core,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    fn at(g: &mut Lower<'_>, spans: &mut Vec<(NodeId, Span)>, s: Span) -> NodeId {
        let id = g.fresh();
        spans.push((id, s));
        id
    }
    let ForParts { var, start, end, body, span } = f;
    let is_int = g.types.get(&(span, TypedSite::Range)) == Some(&Ty::Int);
    let while_id = at(g, spans, span);
    let counter = format!("$for{while_id}");
    let bound = format!("$end{while_id}");
    let more = format!("$more{while_id}");
    let range = start.span().merge(end.span());
    let (start, end) = lower_bounds_at(g, start, end, spans);
    let mut compare = |g: &mut Lower<'_>, op: BinOp| {
        Core::BinOp(
            at(g, spans, range),
            op,
            Box::new(Core::Var(at(g, spans, range), counter.clone())),
            Box::new(Core::Var(at(g, spans, range), bound.clone())),
        )
    };
    let first = compare(g, if is_int { BinOp::ILe } else { BinOp::Le });
    let again = compare(g, if is_int { BinOp::ILt } else { BinOp::Lt });
    let test = Core::Var(at(g, spans, range), more.clone());
    let mut inner = Flags::new();
    let body = lower_loop_body_at(g, body, cx.loop_body(while_id), &mut inner, spans);
    let step_one = if is_int { Core::Int(at(g, spans, range), 1) } else { Core::Nat(at(g, spans, range), 1) };
    let next = Core::BinOp(
        at(g, spans, range),
        if is_int { BinOp::IAdd } else { BinOp::Add },
        Box::new(Core::Var(at(g, spans, range), counter.clone())),
        Box::new(step_one),
    );
    let advance = Core::Assign(at(g, spans, range), counter.clone(), Box::new(next));
    let recheck = Core::Assign(at(g, spans, range), more.clone(), Box::new(again));
    let advance = Core::If(
        at(g, spans, range),
        Box::new(var_at(g, &more, range, spans)),
        Box::new(advance),
        Box::new(Core::Unit(at(g, spans, range))),
    );
    let step = Core::Seq(at(g, spans, range), Box::new(recheck), Box::new(advance));
    let parts = LoopParts { id: while_id, span, test, body, step: Some((step, range)), guard_step: false };
    let each = |g: &mut Lower<'_>, spans: &mut Vec<(NodeId, Span)>, iter: Core| Core::Let {
        id: at(g, spans, var.span),
        name: var.name.clone(),
        mutable: false,
        value: Box::new(Core::Var(at(g, spans, var.span), counter.clone())),
        body: Box::new(iter),
    };
    let loop_ = loop_at(g, parts, each, inner, log, spans);
    let with_more =
        Core::Let { id: at(g, spans, span), name: more, mutable: true, value: Box::new(first), body: Box::new(loop_) };
    let with_end = Core::Let {
        id: at(g, spans, span),
        name: bound,
        mutable: false,
        value: Box::new(end),
        body: Box::new(with_more),
    };
    let with_start = Core::Let {
        id: at(g, spans, span),
        name: counter,
        mutable: true,
        value: Box::new(start),
        body: Box::new(with_end),
    };
    Core::Seq(at(g, spans, span), Box::new(with_start), Box::new(acc))
}

/// `for var in list { body }` onto `acc`: `let mut $rest{n} = list; while !$is_empty($rest{n}) { let var
/// = $head($rest{n}); body; $rest{n} = $tail($rest{n}) }`, the `!` lowered as `Expr::Not`'s is. `list` is
/// read once, outside `var`'s scope, and the step reads only `$rest{n}`, so a body that reassigns the
/// variable `list` named neither lengthens nor shortens the loop. Names and spans as `lower_for_at`'s,
/// the list standing for the range.
fn lower_for_each_at(
    g: &mut Lower<'_>,
    f: ForEachParts<'_>,
    cx: Cx,
    acc: Core,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    fn at(g: &mut Lower<'_>, spans: &mut Vec<(NodeId, Span)>, s: Span) -> NodeId {
        let id = g.fresh();
        spans.push((id, s));
        id
    }
    fn call(g: &mut Lower<'_>, spans: &mut Vec<(NodeId, Span)>, f: &str, rest: &str, s: Span) -> Core {
        let callee = var_at(g, f, s, spans);
        let arg = var_at(g, rest, s, spans);
        Core::Apply(at(g, spans, s), Box::new(callee), vec![arg])
    }
    let ForEachParts { pattern, list, body, span } = f;
    let while_id = at(g, spans, span);
    let rest_name = format!("$rest{while_id}");
    let range = list.span();
    let lowered = lower_expr_at(g, list, spans);
    let list = demand_at(g, list, lowered);
    let empty = call(g, spans, "$is_empty", &rest_name, range);
    let test = Core::If(
        at(g, spans, range),
        Box::new(empty),
        Box::new(bool_at(g, false, range, spans)),
        Box::new(bool_at(g, true, range, spans)),
    );
    let mut inner = Flags::new();
    let body = lower_loop_body_at(g, body, cx.loop_body(while_id), &mut inner, spans);
    let next = call(g, spans, "$tail", &rest_name, range);
    let step = Core::Assign(at(g, spans, range), rest_name.clone(), Box::new(next));
    let parts = LoopParts { id: while_id, span, test, body, step: Some((step, range)), guard_step: false };
    // A name (the parser reads a bare `_` as the name `_`) binds the item itself; any other pattern binds
    // it to `$match{n}` and reads its names from there, as a `let` pattern does.
    let each = |g: &mut Lower<'_>, spans: &mut Vec<(NodeId, Span)>, iter: Core| {
        let id = at(g, spans, pattern.span);
        let value = Box::new(call(g, spans, "$head", &rest_name, pattern.span));
        if let PatternKind::Binding(name) = &pattern.kind {
            Core::Let { id, name: name.clone(), mutable: false, value, body: Box::new(iter) }
        } else {
            let root = format!("$match{id}");
            let body = lower_irrefutable_pat_at(g, pattern, &root, iter, spans);
            Core::Let { id, name: root, mutable: false, value, body: Box::new(body) }
        }
    };
    let loop_ = loop_at(g, parts, each, inner, log, spans);
    let with_rest = Core::Let {
        id: at(g, spans, span),
        name: rest_name,
        mutable: true,
        value: Box::new(list),
        body: Box::new(loop_),
    };
    Core::Seq(at(g, spans, span), Box::new(with_rest), Box::new(acc))
}

/// `body` under the names irrefutable `pattern` binds, each read from the value `root` names: a part
/// read twice is bound to `$part{n}` first, so a pattern of `n` names costs `n - 1` `$tail`s, not
/// `O(n^2)`. Each name's `let`, its `$head` and the step before it take its sub-pattern's span.
fn lower_irrefutable_pat_at(
    g: &mut Lower<'_>,
    pattern: &Pattern,
    root: &str,
    body: Core,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let mut plan = Plan::default();
    let mut binds = Vec::new();
    plan.binds(pattern, ROOT, g.types, &mut binds);
    let mut emit = Emit::new(g, spans, &plan, root);
    let mut steps = Vec::new();
    emit.binds(&binds, &mut steps);
    emit.fold(steps, body)
}

/// A function's parameter names and its lowered body, the names a parameter written as a pattern binds
/// read from its `$arg{n}` around the body, in written order. A plain parameter after a pattern that
/// binds its name is renamed to `$param{n}` and bound to its own name after that pattern's names, so the
/// later one wins, as `typeck` binds them. Each `let` takes its parameter's span.
fn params_at(
    g: &mut Lower<'_>,
    params: &[Param],
    lower_body: impl FnOnce(&mut Lower<'_>, &mut Vec<(NodeId, Span)>) -> Core,
    spans: &mut Vec<(NodeId, Span)>,
) -> (Vec<String>, Core) {
    enum Wrap<'p> {
        Match(&'p Param, &'p Pattern),
        Rebind(&'p Param, String),
    }
    let mut names = Vec::with_capacity(params.len());
    let mut wraps = Vec::new();
    let mut bound: BTreeSet<&str> = BTreeSet::new();
    for p in params {
        if let Some(pattern) = &p.pattern {
            bound.extend(pattern.bindings().into_iter().map(|(name, _)| name));
            names.push(p.name.clone());
            wraps.push(Wrap::Match(p, pattern));
        } else if bound.contains(p.name.as_str()) {
            let hidden = format!("$param{}", mint(g, p.span, spans));
            names.push(hidden.clone());
            wraps.push(Wrap::Rebind(p, hidden));
        } else {
            names.push(p.name.clone());
        }
    }
    let mut body = lower_body(g, spans);
    for wrap in wraps.into_iter().rev() {
        body = match wrap {
            Wrap::Match(p, pattern) => lower_irrefutable_pat_at(g, pattern, &p.name, body, spans),
            // A plain parameter is mutable, and so is the name that stands for it.
            Wrap::Rebind(p, hidden) => {
                let value = Box::new(var_at(g, &hidden, p.span, spans));
                Core::Let {
                    id: mint(g, p.span, spans),
                    name: p.name.clone(),
                    mutable: true,
                    value,
                    body: Box::new(body),
                }
            }
        };
    }
    (names, body)
}

/// `target op= value` onto `acc`: `let $rhs{n} = value; target = target op $rhs{n}`, so `value` runs
/// before `target` is read, as Rust orders a compound assignment. `n` is the `Assign`'s id, minted first;
/// every node minted here takes the statement's span.
fn lower_compound_at(
    g: &mut Lower<'_>,
    target: &str,
    op: ast::BinOp,
    value: &Expr,
    span: Span,
    acc: Core,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let assign_id = g.fresh();
    spans.push((assign_id, span));
    let rhs = format!("$rhs{assign_id}");
    let divides = division_may_fault(op, value);
    let int_ops = g.types.get(&(span, TypedSite::Operands)) == Some(&Ty::Int);
    let lowered = lower_expr_at(g, value, spans);
    let value = demand_at(g, value, lowered);
    let lhs = var_at(g, target, span, spans);
    let operand = var_at(g, &rhs, span, spans);
    // A front-end builds a compound only from an arithmetic operator, which `map_op` always maps. The other
    // arm answers as `Expr::Error` does, with an unbound name that faults.
    let next = match map_op(op) {
        Some(op) => {
            let id = g.fresh();
            spans.push((id, span));
            Core::BinOp(id, op, Box::new(lhs), Box::new(operand))
        }
        None => var_at(g, "$error", span, spans),
    };
    // Signed ops and `x /= 0` fault at the operation, which nothing after it need read.
    let next = if g.demands && int_ops {
        Core::Demand(UNNUMBERED, Shape::Int, Box::new(next))
    } else if g.demands && divides {
        Core::Demand(UNNUMBERED, Shape::Nat, Box::new(next))
    } else {
        next
    };
    let store = Core::Assign(assign_id, target.to_string(), Box::new(next));
    let id = g.fresh();
    spans.push((id, span));
    let with_rhs = Core::Let { id, name: rhs, mutable: false, value: Box::new(value), body: Box::new(store) };
    let seq_id = g.fresh();
    spans.push((seq_id, span));
    Core::Seq(seq_id, Box::new(with_rhs), Box::new(acc))
}

/// Lower one maximal run of adjacent `fn` statements onto `acc` (the already-lowered rest of the
/// block), in dependency order.
///
/// The right-to-left accumulator discipline is preserved: each component WRAPS `acc`, so the
/// component emitted LAST ends up OUTERMOST — and an outer binding is exactly the one an inner one
/// can see. `strongly_connected` returns components callees-first, so we wrap them in reverse, putting
/// callees outermost where every caller in the run can reach them.
///
/// Hoisting a run's members above each other decides what a name inside the run means, in two
/// directions:
///
/// 1. Against an ENCLOSING binding of the same name — an outer `let`, a `fn` from an earlier run, or
///    an enclosing function's parameter — the RUN's `fn` wins. `typeck::infer_fn_run` binds
///    the whole run before checking any body, so desugar binds to the scope the program was
///    typechecked against; the alternative is a program that typechecks against one
///    binding and runs against another. It matches how Rust's own block-scoped `fn` items hoist.
///    `a_member_name_wins_over_an_enclosing_binding_of_the_same_name` pins it: `let g = |x| x * 10;
///    fn f(x){ g(x) } fn g(y){ y } f(3)` is 3.
/// 2. Against ANOTHER MEMBER OF THE SAME RUN with the same name, there is no answer to give, so the
///    program is rejected — `typeck::infer_fn_run` reports it. Last-wins wants the second definition
///    INNERMOST while a sibling that calls the name wants it OUTERMOST, and no nesting satisfies
///    both. See `infer_fn_run`'s doc comment for the unsound shape it closes.
fn lower_fn_run_at(g: &mut Lower<'_>, run: &[Stmt], acc: Core, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let groups = strongly_connected(&run_dependencies(run));
    let mut acc = acc;
    for group in groups.iter().rev() {
        acc = match group.as_slice() {
            // Cannot happen (an SCC is never empty); folding it away keeps this total.
            [] => acc,
            // A component of ONE is a plain `LetRec`. `LetRec` already binds its own name in its
            // value, so a self-recursive member needs nothing more. Both minted ids are the member's
            // own `Stmt::Fn` span — this member IS the source construct, not scaffolding.
            [i] => match run.get(*i) {
                Some(Stmt::Fn { name, params, body, span, .. }) => {
                    // `lam_id` is read before `body` is lowered, so `lam_id` precedes every id minted
                    // inside `body`.
                    let lam_id = g.fresh();
                    let (names, body) =
                        params_at(g, params, |g, spans| lower_fn_body_at(g, lam_id, body, *span, spans), spans);
                    let lam = Core::Lambda(lam_id, names.into(), Arc::new(body));
                    spans.push((lam_id, *span));
                    let id = g.fresh();
                    spans.push((id, *span));
                    Core::LetRec { id, name: name.clone(), value: Box::new(lam), body: Box::new(acc) }
                }
                // Cannot happen: every index comes from `run`, and `lower_stmts_at` only ever passes a
                // run of `Stmt::Fn`.
                _ => acc,
            },
            // Two or more members that reference each other: ONE `LetRecGroup`, every name bound
            // before any value is evaluated. Bindings keep source order (the indices are sorted).
            // `LetRecGroup`'s own id is scaffolding no single member's `Stmt::Fn` owns, so it inherits
            // the SPAN OF THE GROUP — the HULL of its members' spans (the smallest `Span` covering all
            // of them), not the whole block. A hull is not a set: `Span` is a single contiguous
            // `[start, end)` range, so it cannot exclude a non-member that sits BETWEEN two cycle
            // members in source order — the hull swallows it too. `fn a(m){b(m)} fn indep(n){n}
            // fn b(m){a(m)}` has its cycle members at indices 0 and 2 with `indep` sandwiched at index
            // 1, so the hull IS the whole run, `indep` included. This is unavoidable given `Span`'s
            // shape, not a bug; `letrecgroup_span_is_the_hull_and_can_cover_an_interleaved_non_member`
            // in `sourcemap_coverage.rs` pins the interleaved case alongside the tight one.
            _ => {
                let group_span = group.iter().filter_map(|i| run.get(*i)).fold(None::<Span>, |hull, stmt| {
                    let Stmt::Fn { span, .. } = stmt else { return hull };
                    Some(match hull {
                        Some(h) => h.merge(*span),
                        None => *span,
                    })
                });
                let mut bindings = Vec::with_capacity(group.len());
                for i in group {
                    if let Some(Stmt::Fn { name, params, body, span, .. }) = run.get(*i) {
                        let lam_id = g.fresh();
                        let (names, body) =
                            params_at(g, params, |g, spans| lower_fn_body_at(g, lam_id, body, *span, spans), spans);
                        let lam = Core::Lambda(lam_id, names.into(), Arc::new(body));
                        spans.push((lam_id, *span));
                        bindings.push((name.clone(), lam));
                    }
                }
                let group_id = g.fresh();
                // `group_span` is `None` only if `group` held no `Stmt::Fn` at all, which cannot
                // happen: `lower_stmts_at` passes a run of only `Stmt::Fn`, and the graph preserves
                // the indices into that slice.
                spans.push((group_id, group_span.unwrap_or(Span::new(0, 0))));
                Core::LetRecGroup(group_id, bindings, Box::new(acc))
            }
        };
    }
    acc
}

/// An edge `i -> j` means member `i`'s body references member `j`'s name free — by call or as a
/// value (`free_member_refs`). Self-edges are dropped: a lone self-recursive `fn` is a component of
/// one, and `LetRec` already handles it.
///
/// `sums` is the program's `enum` table, which decides which `match` arms are reachable and which
/// statements an exiting `match` cuts off. Typeck and the library loader group functions with this
/// walk before lowering runs, so they pass the table in; lowering's own grouping must see the same.
pub(crate) fn fn_run_dependencies(stmts: &[Stmt], sums: &Sums) -> Vec<Vec<usize>> {
    let _sums = SumsInScope::enter(sums.clone());
    run_dependencies(stmts)
}

/// `fn_run_dependencies` with the table `SUMS` holds.
fn run_dependencies(stmts: &[Stmt]) -> Vec<Vec<usize>> {
    // name -> index. `typeck::infer_fn_run` rejects a run that binds the same name twice, so on any
    // program that got here from source this is a bijection and the insert never collides. It stays
    // last-wins for the raw-AST case (`desugar` is `pub`), matching `TyEnv::lookup`'s reverse scan
    // rather than inventing a second resolution rule.
    let mut index_of: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, stmt) in stmts.iter().enumerate() {
        if let Stmt::Fn { name, .. } = stmt {
            index_of.insert(name.as_str(), i);
        }
    }
    let members: BTreeSet<&str> = index_of.keys().copied().collect();
    let mut adj: Vec<Vec<usize>> = Vec::with_capacity(stmts.len());
    for (i, stmt) in stmts.iter().enumerate() {
        let mut edges: Vec<usize> = Vec::new();
        if let Stmt::Fn { name: own, params, body, .. } = stmt {
            for name in free_member_refs(Some(&members), params, Work::block(body, NO_SHADOW)).values {
                // A member's reference to its OWN name is a SELF-reference, full stop: the
                // `LetRec`/`LetRecGroup` this member is emitted into binds that name in its own
                // value, so nothing outside the member can be meant. Decided BEFORE the lookup,
                // because `index_of` is keyed by name and a name is only unique across the run once
                // `typeck::infer_fn_run` has rejected duplicates — and `desugar` is `pub`, so it also
                // runs on ASTs that never met the typechecker. On such an AST a name→last-index
                // lookup would turn a self-call into a cross-edge to the same-named sibling and
                // invert their nesting; this keeps the pass honest without depending on an upstream
                // check. Cheap either way: one string comparison per reference.
                if name == own.as_str() {
                    continue;
                }
                match index_of.get(name) {
                    Some(&j) if j != i => edges.push(j),
                    _ => {}
                }
            }
            edges.sort_unstable();
            edges.dedup();
        }
        adj.push(edges);
    }
    adj
}

/// A scope in `free_member_refs`'s shadow chain: `(enclosing scope, the one name it shadows)`.
/// Scopes live in a flat arena and are addressed by index; `NO_SHADOW` (an index no arena slot can
/// have) is the root, where nothing is shadowed. Only names in the member set ever get a node, so a
/// body that shadows nothing costs nothing to build or to walk.
type Shadow<'a> = (usize, &'a str);
const NO_SHADOW: usize = usize::MAX;

/// Is `name` shadowed at scope `scope`? Walks the chain to the root — a loop, not recursion.
///
/// Cost is O(chain depth), and the chain is never truncated within one `free_member_refs` call, so a
/// body that binds K member names in sequence makes this O(K^2) overall. K is the number of DISTINCT
/// member names actually rebound inside one `fn` body — nothing else gets a node — so in practice it
/// is 0 or 1. Noted as a bound, not a live cost.
fn shadowed(chain: &[Shadow<'_>], scope: usize, name: &str) -> bool {
    let mut cur = scope;
    // `get` returns `None` for `NO_SHADOW`, which ends the walk at the root.
    while let Some(&(parent, bound)) = chain.get(cur) {
        if bound == name {
            return true;
        }
        cur = parent;
    }
    false
}

/// Extend `scope` with a binding of `name`, if `name` could shadow a member reference. Returns the
/// new scope (or `scope` unchanged when `name` is not a member name — nothing to track).
fn bind<'a>(chain: &mut Vec<Shadow<'a>>, scope: usize, members: Option<&BTreeSet<&str>>, name: &'a str) -> usize {
    if members.is_none_or(|set| set.contains(name)) {
        chain.push((scope, name));
        chain.len() - 1
    } else {
        scope
    }
}

/// Extend `scope` with each parameter's name and, for one written as a pattern, the names it binds, in
/// the order the parameters are written: a later one shadows an earlier one, as `typeck` binds them.
fn bind_params<'a>(
    chain: &mut Vec<Shadow<'a>>,
    scope: usize,
    members: Option<&BTreeSet<&str>>,
    params: &'a [Param],
) -> usize {
    let mut cur = scope;
    for p in params {
        cur = bind(chain, cur, members, p.name.as_str());
        for (name, _) in p.pattern.iter().flat_map(|pattern| pattern.bindings()) {
            cur = bind(chain, cur, members, name);
        }
    }
    cur
}

#[derive(Default)]
pub(crate) struct ScopeRefs<'a> {
    pub(crate) values: BTreeSet<&'a str>,
    pub(crate) types: BTreeSet<&'a str>,
}

/// Lexical value captures and type names mentioned by annotations in a discarded suffix.
pub(crate) fn discarded_scope_refs<'a>(stmts: &'a [Stmt], tail: Option<&'a Expr>) -> ScopeRefs<'a> {
    free_member_refs(None, &[], Work::B(stmts, tail, NO_SHADOW))
}

pub(crate) fn discarded_arm_refs(arm: &MatchArm) -> ScopeRefs<'_> {
    free_member_refs(None, &[], Work::Arm(arm, NO_SHADOW))
}

/// The names that appear free in these items. For the dependency graph, keep only references to
/// `members` in reachable items. Bindings inside the items shadow names as in type checking.
///
/// ITERATIVE: an explicit worklist over `Expr`/`Block`, never recursion. A surface tree is as deep as
/// the program is long (`ast.rs`'s hand-written iterative `Drop` exists for the same reason), and a
/// recursive walk here would abort the process with an uncatchable stack overflow.
///
/// A literal's synthetic `$cons`/`$nil` are deliberately NOT references: `typeck` types a literal
/// structurally without consulting either name, so counting them would make this analysis disagree
/// with the scope the typechecker checked against.
#[allow(clippy::too_many_lines)]
// One arm per `Expr` and `Stmt` variant over one worklist, so the length tracks the surface syntax;
// split, the scope rules would no longer read side by side.
fn free_member_refs<'a>(members: Option<&BTreeSet<&str>>, params: &'a [Param], root: Work<'a>) -> ScopeRefs<'a> {
    let mut out = ScopeRefs::default();
    if members.is_some_and(BTreeSet::is_empty) {
        return out;
    }
    let mut chain: Vec<Shadow<'a>> = Vec::new();
    let scope = bind_params(&mut chain, NO_SHADOW, members, params);
    // Parameters exist only for a function dependency walk, whose root is its body.
    let mut work = vec![match root {
        Work::B(stmts, tail, _) => Work::B(stmts, tail, scope),
        other => other,
    }];
    while let Some(item) = work.pop() {
        match item {
            Work::E(expr, scope) => match expr {
                Expr::Nat { .. }
                | Expr::Bool { .. }
                | Expr::Error { .. }
                | Expr::Char { .. }
                | Expr::Str { .. }
                | Expr::Qualified { .. }
                | Expr::IntConst { .. }
                | Expr::Continue { .. }
                | Expr::Fail { .. } => {}
                Expr::Var { name, .. } => note(&mut out.values, members, &chain, scope, name.as_str()),
                Expr::List { items, .. } | Expr::Tuple { items, .. } => {
                    work.extend(items.iter().map(|e| Work::E(e, scope)));
                }
                Expr::Project { recv, .. } | Expr::Field { recv, .. } => work.push(Work::E(recv, scope)),
                Expr::RecordLit { fields, base, .. } => {
                    work.extend(fields.iter().map(|f| Work::E(&f.value, scope)));
                    work.extend(base.as_deref().map(|b| Work::E(b, scope)));
                }
                Expr::Binary { lhs, rhs, .. } | Expr::Cons { head: lhs, tail: rhs, .. } => {
                    work.push(Work::E(lhs, scope));
                    work.push(Work::E(rhs, scope));
                }
                Expr::If { cond, then_blk, else_blk, .. } => {
                    work.push(Work::E(cond, scope));
                    work.push(Work::block(then_blk, scope));
                    if let Some(else_blk) = else_blk {
                        work.push(Work::block(else_blk, scope));
                    }
                }
                Expr::Block { block, .. } => work.push(Work::block(block, scope)),
                Expr::Lambda { params, body, .. } => {
                    let mut inner = scope;
                    for p in params {
                        if members.is_none() {
                            work.extend(p.ty.as_ref().map(Work::Type));
                        }
                    }
                    inner = bind_params(&mut chain, inner, members, params);
                    work.push(Work::E(body, inner));
                }
                Expr::Call { callee, args, .. } => {
                    work.push(Work::E(callee, scope));
                    work.extend(args.iter().map(|e| Work::E(e, scope)));
                }
                Expr::Method { recv, name, args, .. } => {
                    // UFCS: `recv.m(args)` is a reference to whatever `m` names in scope, both here
                    // and in `typeck` (which looks `m` up in the environment).
                    note(&mut out.values, members, &chain, scope, name.as_str());
                    work.push(Work::E(recv, scope));
                    work.extend(args.iter().map(|e| Work::E(e, scope)));
                }
                Expr::Not { operand, .. } | Expr::Neg { operand, .. } | Expr::Cast { operand, .. } => {
                    work.push(Work::E(operand, scope));
                }
                Expr::Annotated { operand, ty, .. } => {
                    if members.is_none() {
                        work.push(Work::Type(ty));
                    }
                    work.push(Work::E(operand, scope));
                }
                Expr::Return { value, .. } | Expr::Break { value, .. } => {
                    work.extend(value.as_deref().map(|v| Work::E(v, scope)));
                }
                Expr::Loop { body, .. } => work.push(Work::block(body, scope)),
                Expr::Match { scrutinee, arms, .. } => {
                    work.push(Work::E(scrutinee, scope));
                    let coverage = members.and_then(|_| with_sums(|sums| crate::pattern::check_arms(arms, sums).ok()));
                    for (i, arm) in arms.iter().enumerate() {
                        if coverage.as_ref().is_none_or(|report| report.is_reachable(i)) {
                            work.push(Work::Arm(arm, scope));
                        }
                    }
                }
                // A range calls a `$` function, which no member is named, so only its bounds refer.
                Expr::Range { start, end, .. } => {
                    work.push(Work::E(start, scope));
                    work.push(Work::E(end, scope));
                }
            },
            Work::Arm(arm, scope) => {
                let mut inner = scope;
                for (name, _) in arm.pattern.bindings() {
                    inner = bind(&mut chain, inner, members, name);
                }
                work.extend(arm.guard.as_ref().map(|guard| Work::E(guard, inner)));
                work.push(Work::E(&arm.body, inner));
            }
            Work::B(stmts, tail, scope) => {
                // Statements bind progressively: a `let`'s name covers the rest of the block (but not
                // its own value), and a nested `fn` run's names cover the rest of the block AND every
                // body in that run — the rule `typeck::infer_fn_run` applies.
                // A discarded suffix must not create a recursive component in the live code.
                let (stmts, tail) = if members.is_some()
                    && let Some(cut) = with_sums(|sums| crate::exits::first_always_exiting(stmts, sums))
                {
                    (&stmts[..=cut], None)
                } else {
                    (stmts, tail)
                };
                let mut cur = scope;
                let mut i = 0;
                while let Some(stmt) = stmts.get(i) {
                    match stmt {
                        Stmt::Let { name, value, ty, .. } => {
                            work.push(Work::E(value, cur));
                            if members.is_none() {
                                work.extend(ty.as_ref().map(Work::Type));
                            }
                            cur = bind(&mut chain, cur, members, name.as_str());
                            i += 1;
                        }
                        Stmt::LetPat { pattern, value, .. } => {
                            work.push(Work::E(value, cur));
                            for (name, _) in pattern.bindings() {
                                cur = bind(&mut chain, cur, members, name);
                            }
                            i += 1;
                        }
                        Stmt::LetElse { pattern, value, else_blk, .. } => {
                            work.push(Work::E(value, cur));
                            work.push(Work::block(else_blk, cur));
                            for (name, _) in pattern.bindings() {
                                cur = bind(&mut chain, cur, members, name);
                            }
                            i += 1;
                        }
                        Stmt::Fn { .. } => {
                            let range = fn_run_at(stmts, i);
                            i = range.end;
                            let nested = &stmts[range];
                            for stmt in nested {
                                if let Stmt::Fn { name, .. } = stmt {
                                    cur = bind(&mut chain, cur, members, name.as_str());
                                }
                            }
                            for stmt in nested {
                                if let Stmt::Fn { params, body, ret, .. } = stmt {
                                    let mut inner = cur;
                                    if members.is_none() {
                                        work.extend(ret.as_ref().map(Work::Type));
                                    }
                                    for p in params {
                                        if members.is_none() {
                                            work.extend(p.ty.as_ref().map(Work::Type));
                                        }
                                    }
                                    inner = bind_params(&mut chain, inner, members, params);
                                    work.push(Work::block(body, inner));
                                }
                            }
                        }
                        Stmt::Assign { target, value, .. } => {
                            note(&mut out.values, members, &chain, cur, target.as_str());
                            work.push(Work::E(value, cur));
                            i += 1;
                        }
                        Stmt::While { cond, body, .. } => {
                            work.push(Work::E(cond, cur));
                            work.push(Work::block(body, cur));
                            i += 1;
                        }
                        Stmt::Expr(e) => {
                            work.push(Work::E(e, cur));
                            i += 1;
                        }
                        // An error statement references nothing and binds nothing, so it neither
                        // contributes a dependency nor shadows a member name. Nor does a declaration:
                        // its variants are reached by path, never by a value name.
                        Stmt::Error { .. }
                        | Stmt::SumType { .. }
                        | Stmt::RecordType { .. }
                        | Stmt::IntConsts { .. }
                        | Stmt::TypeAlias { .. } => {
                            i += 1;
                        }
                        // The bounds sit in the statement's own scope; the variable shadows a member
                        // of the same name in the body only, as a lambda's parameter does.
                        Stmt::For { var, start, end, body, .. } => {
                            work.push(Work::E(start, cur));
                            work.push(Work::E(end, cur));
                            let inner = bind(&mut chain, cur, members, var.name.as_str());
                            work.push(Work::block(body, inner));
                            i += 1;
                        }
                        // As `For`, the list standing for the bounds.
                        Stmt::ForEach { pattern, list, body, .. } => {
                            work.push(Work::E(list, cur));
                            let mut inner = cur;
                            for (name, _) in pattern.bindings() {
                                inner = bind(&mut chain, inner, members, name);
                            }
                            work.push(Work::block(body, inner));
                            i += 1;
                        }
                        Stmt::Assert { cond, .. } => {
                            work.push(Work::E(cond, cur));
                            i += 1;
                        }
                        // `init`'s name covers the condition, the step and the body, not the rest of
                        // the block.
                        Stmt::StepLoop { init, cond, step, body, .. } => {
                            let mut inner = cur;
                            for clause in init.iter().chain(step.as_deref()) {
                                match clause {
                                    Stmt::Let { name, value, ty, .. } => {
                                        work.push(Work::E(value, inner));
                                        if members.is_none() {
                                            work.extend(ty.as_ref().map(Work::Type));
                                        }
                                        inner = bind(&mut chain, inner, members, name.as_str());
                                    }
                                    Stmt::Assign { target, value, .. } => {
                                        note(&mut out.values, members, &chain, inner, target.as_str());
                                        work.push(Work::E(value, inner));
                                    }
                                    Stmt::Expr(e) => work.push(Work::E(e, inner)),
                                    _ => {}
                                }
                            }
                            work.extend(cond.iter().map(|c| Work::E(c, inner)));
                            work.push(Work::block(body, inner));
                            i += 1;
                        }
                    }
                }
                if let Some(tail) = tail {
                    work.push(Work::E(tail, cur));
                }
            }
            Work::Type(ty) => match &ty.kind {
                ast::TypeExprKind::Infer | ast::TypeExprKind::Refused { .. } => {}
                ast::TypeExprKind::Named { name, args, .. } => {
                    out.types.insert(name.as_str());
                    work.extend(args.iter().map(Work::Type));
                }
                ast::TypeExprKind::Tuple(parts) => work.extend(parts.iter().map(Work::Type)),
                ast::TypeExprKind::Fun { params, ret } => {
                    work.extend(params.iter().map(Work::Type));
                    work.push(Work::Type(ret));
                }
            },
        }
    }
    out
}

/// A pending subtree in `free_member_refs`'s worklist, paired with the scope it sits in.
enum Work<'a> {
    E(&'a Expr, usize),
    B(&'a [Stmt], Option<&'a Expr>, usize),
    Arm(&'a MatchArm, usize),
    Type(&'a ast::TypeExpr),
}

impl<'a> Work<'a> {
    fn block(block: &'a Block, scope: usize) -> Self {
        Self::B(&block.stmts, block.tail.as_deref(), scope)
    }
}

/// Record `name` as a dependency if it names a member and is not shadowed at `scope`.
fn note<'a>(
    out: &mut BTreeSet<&'a str>,
    members: Option<&BTreeSet<&str>>,
    chain: &[Shadow<'_>],
    scope: usize,
    name: &'a str,
) {
    if members.is_none_or(|set| set.contains(name)) && !shadowed(chain, scope, name) {
        out.insert(name);
    }
}

/// Tarjan's strongly connected components, ITERATIVE — an explicit frame stack, never recursion.
/// Tarjan's is naturally recursive, and a recursive walk over a long `fn` run would reintroduce
/// exactly the uncatchable stack overflow `Core`'s hand-written `Drop` exists to prevent.
///
/// Components come out in REVERSE TOPOLOGICAL order of the condensation: a component is emitted
/// before every component with an edge INTO it, so with `i -> j` meaning "i calls j", callees are
/// emitted before their callers. Roots are visited in index order, so a graph with no edges yields
/// one singleton per node IN SOURCE ORDER. Each component's indices are sorted ascending (source order).
pub(crate) fn strongly_connected(adj: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = adj.len();
    let mut index: Vec<Option<usize>> = vec![None; n];
    let mut low: Vec<usize> = vec![0; n];
    let mut on_stack: Vec<bool> = vec![false; n];
    let mut stack: Vec<usize> = Vec::new(); // Tarjan's component stack.
    let mut frames: Vec<(usize, usize)> = Vec::new(); // (node, next edge to visit) — the "call" stack.
    let mut counter = 0usize;
    let mut out: Vec<Vec<usize>> = Vec::new();

    for root in 0..n {
        if index.get(root).copied().flatten().is_some() {
            continue;
        }
        frames.push((root, 0));
        while let Some(&(v, edge)) = frames.last() {
            // First time this frame is on top: assign its index and put it on the component stack.
            // A frame is opened the moment it is pushed (it is immediately the top), so no node is
            // ever pushed twice.
            if index.get(v).copied().flatten().is_none() {
                if let Some(slot) = index.get_mut(v) {
                    *slot = Some(counter);
                }
                if let Some(slot) = low.get_mut(v) {
                    *slot = counter;
                }
                if let Some(slot) = on_stack.get_mut(v) {
                    *slot = true;
                }
                counter += 1;
                stack.push(v);
            }
            if let Some(w) = adj.get(v).and_then(|e| e.get(edge)).copied() {
                if let Some(frame) = frames.last_mut() {
                    frame.1 = edge + 1;
                }
                match index.get(w).copied().flatten() {
                    // Not yet visited: descend.
                    None => frames.push((w, 0)),
                    // Visited and still on the stack: a back/cross edge within this component.
                    Some(iw) if on_stack.get(w).copied().unwrap_or(false) => {
                        if let Some(slot) = low.get_mut(v) {
                            *slot = (*slot).min(iw);
                        }
                    }
                    // Visited and already assigned to a finished component: ignore.
                    Some(_) => {}
                }
            } else {
                // Every edge explored: close the frame.
                frames.pop();
                let v_low = low.get(v).copied().unwrap_or(0);
                if index.get(v).copied().flatten() == Some(v_low) {
                    // `v` roots a component: everything above it on the stack belongs to it.
                    let mut component: Vec<usize> = Vec::new();
                    while let Some(w) = stack.pop() {
                        if let Some(slot) = on_stack.get_mut(w) {
                            *slot = false;
                        }
                        component.push(w);
                        if w == v {
                            break;
                        }
                    }
                    component.sort_unstable();
                    out.push(component);
                }
                if let Some(&(parent, _)) = frames.last()
                    && let Some(slot) = low.get_mut(parent)
                {
                    *slot = (*slot).min(v_low);
                }
            }
        }
    }
    out
}

/// Part `index` of the tuple `base`: `$head` after `index` `$tail`s, every node minted here at `at`.
fn project_at(g: &mut Lower<'_>, base: Core, index: u64, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let mut acc = base;
    for _ in 0..index {
        let tail = var_at(g, "$tail", at, spans);
        let id = g.fresh();
        spans.push((id, at));
        acc = Core::Apply(id, Box::new(tail), vec![acc]);
    }
    let head = var_at(g, "$head", at, spans);
    let id = g.fresh();
    spans.push((id, at));
    Core::Apply(id, Box::new(head), vec![acc])
}

/// rxML's `fst` or `snd`, named at `at`, as a function of one pair that takes its part: a lambda and
/// not a builtin, as a builtin cannot stand as a value on the rxm backends. Every node is at `at`.
fn pair_part_at(g: &mut Lower<'_>, name: &str, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let id = mint(g, at, spans);
    let pair = var_at(g, "$pair", at, spans);
    let index = u64::from(crate::typeck::pair_part(name) == Some(false));
    Core::Lambda(id, vec!["$pair".to_string()].into(), Arc::new(project_at(g, pair, index, at, spans)))
}

/// `f(arg)` for a `$` function `f`, both nodes at `at`.
fn apply_at(g: &mut Lower<'_>, f: &str, arg: Core, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let f = var_at(g, f, at, spans);
    let id = mint(g, at, spans);
    Core::Apply(id, Box::new(f), vec![arg])
}

/// `$cons(cell, $cons(…, $nil))` of `cells`, each with its span, `$nil` at `at`.
fn cells_at(g: &mut Lower<'_>, cells: Vec<(Core, Span)>, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let mut acc = var_at(g, "$nil", at, spans);
    for (cell, cell_span) in cells.into_iter().rev() {
        let cons = var_at(g, "$cons", cell_span, spans);
        let id = mint(g, cell_span, spans);
        acc = Core::Apply(id, Box::new(cons), vec![cell, acc]);
    }
    acc
}

/// `body` inside `let`s of `lets`, the first outermost: each was minted with its own span.
fn wrap_lets(lets: Vec<(NodeId, String, Core)>, body: Core) -> Core {
    lets.into_iter().rev().fold(body, |body, (id, name, value)| Core::Let {
        id,
        name,
        mutable: false,
        value: Box::new(value),
        body: Box::new(body),
    })
}

/// `$head` of the cell at each place in `places`, ascending, of the record `src`, an expression used at most
/// once. The reads walk one chain of `$tail`s: a step that both a read and the next step use is bound in
/// `lets` to `$spine{n}` (or read twice where it is already a name), so reading the fields after place `k`
/// costs `k` `$tail`s in all, not one chain each. Every node minted here takes `at`.
fn field_reads_at(
    g: &mut Lower<'_>,
    src: Core,
    places: &[usize],
    at: Span,
    lets: &mut Vec<(NodeId, String, Core)>,
    spans: &mut Vec<(NodeId, Span)>,
) -> Vec<Core> {
    let Some(&last) = places.last() else { return Vec::new() };
    let mut out = Vec::with_capacity(places.len());
    let mut step = src;
    for k in 0..=last {
        if k == last {
            out.push(apply_at(g, "$head", step, at, spans));
            break;
        }
        if places.binary_search(&k).is_ok() {
            let name = if let Core::Var(_, name) = &step {
                name.clone()
            } else {
                let id = mint(g, at, spans);
                let name = format!("$spine{id}");
                lets.push((id, name.clone(), step));
                name
            };
            let read = var_at(g, &name, at, spans);
            out.push(apply_at(g, "$head", read, at, spans));
            step = var_at(g, &name, at, spans);
        }
        step = apply_at(g, "$tail", step, at, spans);
    }
    out
}

/// `recv.name`: the part at the field's place among the record's cells, read as `.k` reads a tuple's. Only an
/// ill-typed read has no place, and is `$error`.
fn field_read_at(g: &mut Lower<'_>, recv: &Expr, name: &str, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let base = lower_expr_at(g, recv, spans);
    match g.field_at(at, name).and_then(|(_, place)| u64::try_from(place).ok()) {
        Some(place) => project_at(g, base, place, at, spans),
        None => var_at(g, "$error", at, spans),
    }
}

/// A record literal, `name { fields, ..base }`: written in declaration order with no base, each value is
/// lowered into its cell; otherwise each written value is bound to `$field{n}` in written order, and the
/// base to `$base{n}`, and the cells read those. redextape binds the base after the fields; rxML's
/// `{ base with fields }` binds it before them, as it is written. A cell's `$cons` and call take the span
/// of the field that gives its value, or the base's span for one the base gives, as do the base's reads;
/// `$nil` takes the literal's. Only an ill-typed literal names no declared record or leaves a field out,
/// and such a cell is `$error`.
fn record_lit_at(
    g: &mut Lower<'_>,
    name: &str,
    fields: &[FieldInit],
    base: Option<&Expr>,
    at: Span,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let field_span = |f: &FieldInit| f.name_span.merge(f.value.span());
    let declared = g.records.get(name).cloned().unwrap_or_else(|| fields.iter().map(|f| f.name.clone()).collect());
    if base.is_none() && fields.iter().map(|f| &f.name).eq(declared.iter()) {
        let cells = fields.iter().map(|f| (lower_expr_at(g, &f.value, spans), field_span(f))).collect();
        return cells_at(g, cells, at, spans);
    }
    let from_base: Vec<usize> =
        (0..declared.len()).filter(|&k| !fields.iter().any(|f| f.name == declared[k])).collect();
    let mut lets = Vec::new();
    let base_first = g.program.language == Language::Ml;
    let mut reads = Vec::new();
    if base_first && let Some(base) = base {
        reads = base_reads_at(g, base, &from_base, &mut lets, spans);
    }
    let mut written: Vec<(&str, String, Span)> = Vec::with_capacity(fields.len());
    for f in fields {
        let span = field_span(f);
        let id = mint(g, span, spans);
        let bound = format!("$field{id}");
        let value = lower_expr_at(g, &f.value, spans);
        lets.push((id, bound.clone(), value));
        written.push((&f.name, bound, span));
    }
    if !base_first && let Some(base) = base {
        reads = base_reads_at(g, base, &from_base, &mut lets, spans);
    }
    let mut reads = reads.into_iter();
    let mut cells = Vec::with_capacity(declared.len());
    for field in &declared {
        let cell = match written.iter().find(|(n, _, _)| *n == field.as_str()) {
            Some((_, bound, span)) => (var_at(g, bound, *span, spans), *span),
            None => match reads.next() {
                Some(read) => read,
                None => (var_at(g, "$error", at, spans), at),
            },
        };
        cells.push(cell);
    }
    let built = cells_at(g, cells, at, spans);
    wrap_lets(lets, built)
}

/// `base` bound to `$base{n}`, onto `lets`, and its reads of the fields at `from_base`, each with the base's
/// span.
fn base_reads_at(
    g: &mut Lower<'_>,
    base: &Expr,
    from_base: &[usize],
    lets: &mut Vec<(NodeId, String, Core)>,
    spans: &mut Vec<(NodeId, Span)>,
) -> Vec<(Core, Span)> {
    let span = base.span();
    let id = mint(g, span, spans);
    let bound = format!("$base{id}");
    // The fields written out may replace every one the base would give, or the only ones that fault.
    let lowered = lower_expr_at(g, base, spans);
    let value = demand_at(g, base, lowered);
    lets.push((id, bound.clone(), value));
    let src = var_at(g, &bound, span, spans);
    field_reads_at(g, src, from_base, span, lets, spans).into_iter().zip(std::iter::repeat(span)).collect()
}

/// `target.path = value`, or `op=`, onto `acc`: `let $rhs{n} = value; target = rebuilt`, where `rebuilt` is
/// `target` with the field `path` names replaced by `$rhs{n}`, or by the old field `op` `$rhs{n}`. `value`
/// runs before `target` is read, as `lower_compound_at` orders it. `n` is the `Assign`'s id, minted first.
/// The assignment, binding, cells and `$nil`s take the statement's span; each record's reads take the span of
/// the path segment that names its field.
#[allow(clippy::too_many_arguments)]
fn lower_path_assign_at(
    g: &mut Lower<'_>,
    target: &str,
    path: &[Param],
    op: Option<ast::BinOp>,
    value: &Expr,
    span: Span,
    acc: Core,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let assign_id = g.fresh();
    spans.push((assign_id, span));
    let rhs = format!("$rhs{assign_id}");
    let divides = op.is_some_and(|op| division_may_fault(op, value));
    let lowered = lower_expr_at(g, value, spans);
    let value = demand_at(g, value, lowered);
    let root = var_at(g, target, span, spans);
    let mut lets = Vec::new();
    let rebuilt = rebuild_at(g, root, path, op, divides, &rhs, span, &mut lets, spans);
    let store = Core::Assign(assign_id, target.to_string(), Box::new(rebuilt));
    let id = mint(g, span, spans);
    let with_rhs =
        Core::Let { id, name: rhs, mutable: false, value: Box::new(value), body: Box::new(wrap_lets(lets, store)) };
    let seq_id = mint(g, span, spans);
    Core::Seq(seq_id, Box::new(with_rhs), Box::new(acc))
}

/// The record `src` with the field `path` names replaced, for `lower_path_assign_at`: every other cell is
/// read from `src`, and the field's own only when `op` combines it with `$rhs{n}`, so a plain store reads
/// nothing it overwrites. A longer path rebuilds the record in that field the same way.
#[allow(clippy::too_many_arguments)]
fn rebuild_at(
    g: &mut Lower<'_>,
    src: Core,
    path: &[Param],
    op: Option<ast::BinOp>,
    divides: bool,
    rhs: &str,
    span: Span,
    lets: &mut Vec<(NodeId, String, Core)>,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let Some((seg, rest)) = path.split_first() else { return src };
    let Some((count, place)) = g.field_at(seg.span, &seg.name) else { return var_at(g, "$error", span, spans) };
    let leaf = rest.is_empty();
    let places: Vec<usize> = (0..count).filter(|&k| k != place || !leaf || op.is_some()).collect();
    let mut reads = field_reads_at(g, src, &places, seg.span, lets, spans).into_iter();
    let mut cells = Vec::with_capacity(count);
    for k in 0..count {
        let cell = if k == place && leaf {
            let stored = var_at(g, rhs, span, spans);
            match op.map(map_op) {
                None => stored,
                Some(Some(op)) => {
                    let old = reads.next().unwrap_or_else(|| var_at(g, "$error", span, spans));
                    let bin = Core::BinOp(mint(g, span, spans), op, Box::new(old), Box::new(stored));
                    // Signed ops and `p.x /= 0` fault at the operation, which nothing after it need read.
                    // Bind the demand outside `Assign` so λ forces it even when `target` is never read.
                    if g.demands && g.types.get(&(span, TypedSite::Operands)) == Some(&Ty::Int) {
                        let op_id = mint(g, span, spans);
                        let op_name = format!("$op{op_id}");
                        let demanded = Core::Demand(UNNUMBERED, Shape::Int, Box::new(bin));
                        lets.push((op_id, op_name.clone(), demanded));
                        var_at(g, &op_name, span, spans)
                    } else if g.demands && divides {
                        let op_id = mint(g, span, spans);
                        let op_name = format!("$op{op_id}");
                        let demanded = Core::Demand(UNNUMBERED, Shape::Nat, Box::new(bin));
                        lets.push((op_id, op_name.clone(), demanded));
                        var_at(g, &op_name, span, spans)
                    } else {
                        bin
                    }
                }
                // As in `lower_compound_at`, a front-end builds a compound only from an operator `map_op` maps.
                Some(None) => var_at(g, "$error", span, spans),
            }
        } else {
            let read = reads.next().unwrap_or_else(|| var_at(g, "$error", span, spans));
            if k == place { rebuild_at(g, read, rest, op, divides, rhs, span, lets, spans) } else { read }
        };
        cells.push((cell, span));
    }
    cells_at(g, cells, span, spans)
}

/// Lowers an `if`'s `else` block. A missing `else` does nothing: the unit value, at the `if`'s
/// span `if_span`.
fn lower_else_at(g: &mut Lower<'_>, else_blk: Option<&Block>, if_span: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    if let Some(else_blk) = else_blk {
        lower_block_at(g, else_blk, spans)
    } else {
        let id = g.fresh();
        spans.push((id, if_span));
        Core::Unit(id)
    }
}

/// A range, `$range(start, end)` / `$range_inclusive(start, end)` or their `Int` counterparts, every
/// node at the range's span.
fn range_at(
    g: &mut Lower<'_>,
    start: &Expr,
    end: &Expr,
    inclusive: bool,
    at: Span,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let is_int = g.types.get(&(at, TypedSite::Range)) == Some(&Ty::Int);
    let name = match (inclusive, is_int) {
        (false, false) => "$range",
        (true, false) => "$range_inclusive",
        (false, true) => "$range_int",
        (true, true) => "$range_inclusive_int",
    };
    let callee = Box::new(var_at(g, name, at, spans));
    let args = vec![lower_expr_at(g, start, spans), lower_expr_at(g, end, spans)];
    let id = g.fresh();
    spans.push((id, at));
    Core::Apply(id, callee, args)
}

/// `head :: tail` as the prelude's `$cons(head, tail)`, with the call and callee at the cons span.
fn cons_at(g: &mut Lower<'_>, head: &Expr, tail: &Expr, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let head = lower_expr_at(g, head, spans);
    let tail = lower_expr_at(g, tail, spans);
    let cons = var_at(g, "$cons", at, spans);
    let id = g.fresh();
    spans.push((id, at));
    Core::Apply(id, Box::new(cons), vec![head, tail])
}

#[allow(clippy::too_many_lines, reason = "one arm per expression form, each lowered in place or by its own helper")]
fn lower_expr_at(g: &mut Lower<'_>, expr: &Expr, spans: &mut Vec<(NodeId, Span)>) -> Core {
    match expr {
        // An enumerator is its value where it is written: the declaration binds nothing at run time.
        Expr::Nat { value, span } => {
            let id = g.fresh();
            spans.push((id, *span));
            if g.types.get(&(*span, TypedSite::Literal)) == Some(&Ty::Nat) {
                Core::Nat(id, *value)
            } else {
                Core::Int(id, value.cast_signed())
            }
        }
        Expr::IntConst { value, span, .. } => {
            let id = g.fresh();
            spans.push((id, *span));
            Core::Int(id, *value)
        }
        Expr::Bool { value, span } => {
            let id = g.fresh();
            spans.push((id, *span));
            Core::Bool(id, *value)
        }
        Expr::Var { name, span } if g.types.contains_key(&(*span, TypedSite::PairPart)) => {
            pair_part_at(g, name, *span, spans)
        }
        Expr::Var { name, span } => {
            let id = g.fresh();
            spans.push((id, *span));
            Core::Var(id, name.clone())
        }
        Expr::List { items, span } | Expr::Tuple { items, span } => sequence_at(g, items, *span, spans),
        Expr::Cons { head, tail, span } => cons_at(g, head, tail, *span, spans),
        // A character is its code point.
        Expr::Char { value, span } => {
            let id = g.fresh();
            spans.push((id, *span));
            Core::Nat(id, u64::from(*value))
        }
        Expr::Str { chars, span } => str_at(g, chars, *span, spans),
        Expr::Project { recv, index, span, .. } => {
            let base = lower_expr_at(g, recv, spans);
            project_at(g, base, *index, *span, spans)
        }
        Expr::Field { recv, name, span, .. } => field_read_at(g, recv, name, *span, spans),
        Expr::RecordLit { name, fields, base, span, .. } => {
            record_lit_at(g, name, fields, base.as_deref(), *span, spans)
        }
        Expr::Binary { op, lhs, rhs, span } => {
            let l = Box::new(lower_expr_at(g, lhs, spans));
            let r = Box::new(lower_expr_at(g, rhs, spans));
            if let Some(core_op) = map_op(*op) {
                let id = g.fresh();
                spans.push((id, *span));
                return Core::BinOp(id, core_op, l, r);
            }
            // `a && b` is `if a { b } else { false }` and `a || b` is `if a { true } else { b }`, so
            // `b` runs only when it decides the answer. The made-up `Bool` and the `If` take the
            // whole operator expression's span: that is what the user wrote to produce them.
            let or = *op == ast::BinOp::Or;
            let made_up = Box::new(bool_at(g, or, *span, spans));
            let id = g.fresh();
            spans.push((id, *span));
            if or { Core::If(id, l, made_up, r) } else { Core::If(id, l, r, made_up) }
        }
        Expr::If { cond, then_blk, else_blk, span, .. } => {
            let c = Box::new(lower_expr_at(g, cond, spans));
            let t = Box::new(lower_block_at(g, then_blk, spans));
            let e = Box::new(lower_else_at(g, else_blk.as_ref(), *span, spans));
            let id = g.fresh();
            spans.push((id, *span));
            Core::If(id, c, t, e)
        }
        Expr::Block { block, .. } => lower_block_at(g, block, spans),
        Expr::Lambda { params, body, span } => {
            // `id` is read before `body` is lowered, so `id` precedes every id minted inside `body`.
            let id = g.fresh();
            spans.push((id, *span));
            let (names, inner) = params_at(
                g,
                params,
                |g, spans| {
                    let mut log = Flags::new();
                    let inner = lower_ctl_expr_at(g, body, Cx::body(id), &mut log, spans);
                    with_return_at(g, id, inner, &log, *span, spans)
                },
                spans,
            );
            Core::Lambda(id, names.into(), Arc::new(inner))
        }
        Expr::Qualified { ty, variant, span, .. } => match variant_of(ty, variant) {
            Some((tag, fields)) => path_at(g, tag, fields, *span, spans),
            None => var_at(g, "$error", *span, spans),
        },
        Expr::Call { callee, args, span } => call_at(g, callee, args, *span, spans),
        Expr::Method { recv, name, args, span, .. } => {
            // UFCS: recv.m(args) -> m(recv, args). The callee `Var` is synthesized and inherits the
            // whole call's span, NOT the method name's: navigation uses `name_span`, but feeding it
            // here would move sourcemap entries that `sourcemap_coverage` pins.
            let callee = Box::new(var_at(g, name, *span, spans));
            let mut all = vec![lower_expr_at(g, recv, spans)];
            all.extend(args.iter().map(|a| lower_expr_at(g, a, spans)));
            let id = g.fresh();
            spans.push((id, *span));
            Core::Apply(id, callee, all)
        }
        // `a..b` is `$range(a, b)` and `a..=b` `$range_inclusive(a, b)`, the bounds lowered left
        // first, so evaluated left first. The callee and the call both take the range's span, as a
        // method call's do; `include_library` binds the function the name reaches.
        Expr::Range { start, end, inclusive, span } => range_at(g, start, end, *inclusive, *span, spans),
        // An expression position demands a value, so this is the one desugar arm that must produce
        // a node. `Core` has no fault variant and adding one would ripple into `interp`,
        // `lambda/lower`, `tm/lower_rxm`, `tm/defunc` and `redextape-native`'s codegen. An unbound
        // `Core::Var` already faults rather than panics (`interp::eval_inner`'s `Core::Var` arm), and
        // `$` is unforgeable in user source (`lexer::lex` only starts an identifier on `_` or an
        // ASCII letter), so this collides with no program a user can write.
        Expr::Error { span } => {
            let id = g.fresh();
            spans.push((id, *span));
            Core::Var(id, "$error".into())
        }
        Expr::Match { scrutinee, arms, span, .. } => {
            lower_match_at(g, scrutinee, arms, *span, Cx::VALUE, &mut Flags::new(), spans)
        }
        // `!a` is `if a { false } else { true }`. Both made-up `Bool`s and the `If` take the `!`
        // expression's span, by the rule `Binary`'s `&&` and `||` follow.
        Expr::Not { operand, span } => {
            let c = Box::new(lower_expr_at(g, operand, spans));
            let f = Box::new(bool_at(g, false, *span, spans));
            let t = Box::new(bool_at(g, true, *span, spans));
            let id = g.fresh();
            spans.push((id, *span));
            Core::If(id, c, f, t)
        }
        Expr::Neg { operand, span } => {
            if let Expr::Nat { value, .. } = operand.unannotated() {
                Core::Int(mint(g, *span, spans), value.wrapping_neg().cast_signed())
            } else {
                let zero = Core::Int(mint(g, *span, spans), 0);
                let rhs = lower_expr_at(g, operand, spans);
                Core::BinOp(mint(g, *span, spans), BinOp::ISub, Box::new(zero), Box::new(rhs))
            }
        }
        // An annotation guides the checker alone: the operand's own nodes are all it lowers to.
        Expr::Annotated { operand, .. } => lower_expr_at(g, operand, spans),
        Expr::Cast { target, operand, span } => {
            let lowered = lower_expr_at(g, operand, spans);
            let helper = match (g.types.get(&(*span, TypedSite::Cast)), target) {
                (Some(Ty::Nat), ast::CastTarget::Int) => Some("$int"),
                (Some(Ty::Int), ast::CastTarget::Nat) => Some("$nat"),
                _ => None,
            };
            match helper {
                Some(name) => {
                    let callee = Box::new(var_at(g, name, *span, spans));
                    Core::Apply(mint(g, *span, spans), callee, vec![lowered])
                }
                None => lowered,
            }
        }
        // Rule 9: an exit in a value position, which `exits::check` refused, lowers as an error does.
        // So does a `loop`, which `lower_val_at` takes before it gets here.
        Expr::Break { span, .. }
        | Expr::Continue { span, .. }
        | Expr::Return { span, .. }
        | Expr::Loop { span, .. } => var_at(g, "$error", *span, spans),
        Expr::Fail { message, span } => {
            let id = g.fresh();
            spans.push((id, *span));
            Core::Fail(id, message.text.clone())
        }
    }
}

/// Bind the library functions `core` names, and what they reach, around it, and answer `core`
/// unchanged when it names none. Each file's functions lower as ONE `fn` run, as a program's own do,
/// callees first, and the files' runs nest in library order; their spans are thrown away, as a library
/// node has no source text. Inside a file's run every function of that file and every aliased builtin
/// is renamed to its `$` name, binders included, before the runs are joined: two files may spell a
/// function alike (`len`), and a library body calls only its own file's (`Library::build` refuses a
/// local spelled like either). `lower_typed_eq`'s helpers wrap the result, so they stay outermost.
fn include_library(g: &mut Lower<'_>, mut core: Core, spans: &[(NodeId, Span)], library: &Library) -> Core {
    if library.functions().is_empty() {
        return core;
    }
    let roots = name_library_calls(&mut core, spans, g.types, library);
    if roots.is_empty() {
        return core;
    }
    let reached: Vec<&library::Function> =
        library.reach(&roots).iter().filter_map(|&i| library.functions().get(i)).collect();
    let mut files: Vec<usize> = reached.iter().map(|f| f.file).collect();
    files.dedup();
    // Innermost first: the last file's run takes `core`, and each earlier one wraps the next.
    let empty = NodeTypes::new();
    for file in files.into_iter().rev() {
        let run: Vec<Stmt> = reached.iter().filter(|f| f.file == file).map(|f| f.stmt.clone()).collect();
        let file_types = library.types_in(file).unwrap_or(&empty);
        core = include_file(g, &run, &library.renames_in(file), file_types, core);
    }
    core
}

/// Rewrite every `Core::BinOp` in a lowered library file whose own `file_types` records `Ty::Int`.
fn rewrite_library_signed_ops(core: &mut Core, spans: &[(NodeId, Span)], types: &NodeTypes) {
    let span_of: HashMap<NodeId, Span> = spans.iter().copied().collect();
    let mut work: Vec<&mut Core> = vec![core];
    while let Some(node) = work.pop() {
        if let Core::BinOp(id, op, _, _) = node
            && let Some(span) = span_of.get(id)
            && types.get(&(*span, TypedSite::Operands)) == Some(&Ty::Int)
        {
            *op = signed_op(*op);
        }
        push_children_mut(node, &mut work);
    }
}

/// One file's reached functions, `run`, lowered as one `fn` run with its own type table and names renamed
/// by `renames`, around `core`.
fn include_file(
    g: &mut Lower<'_>,
    run: &[Stmt],
    renames: &HashMap<&str, &str>,
    file_types: &NodeTypes,
    core: Core,
) -> Core {
    let mut lib_spans = Vec::new();
    let mut lib_g = Lower {
        g: std::mem::take(&mut g.g),
        types: file_types,
        defs: g.defs,
        records: HashMap::new(),
        program: g.program,
        assigned: std::cell::OnceCell::new(),
        ctl: std::cell::OnceCell::new(),
        owned: Vec::new(),
        loops: Vec::new(),
        demands: false,
        binds_cons: std::cell::OnceCell::new(),
    };
    let mut included = lower_fn_run_at(&mut lib_g, run, Core::Unit(0), &mut lib_spans);
    g.g = lib_g.g;
    rewrite_library_signed_ops(&mut included, &lib_spans, file_types);
    {
        let mut work: Vec<&mut Core> = vec![&mut included];
        while let Some(node) = work.pop() {
            match node {
                Core::Var(_, name) | Core::LetRec { name, .. } => {
                    if let Some(alias) = renames.get(name.as_str()) {
                        *name = (*alias).to_string();
                    }
                }
                Core::LetRecGroup(_, bindings, _) => {
                    for (name, _) in bindings.iter_mut() {
                        if let Some(alias) = renames.get(name.as_str()) {
                            *name = (*alias).to_string();
                        }
                    }
                }
                Core::Nat(..)
                | Core::Int(..)
                | Core::Bool(..)
                | Core::Unit(..)
                | Core::Fail(..)
                | Core::BinOp(..)
                | Core::If(..)
                | Core::Lambda(..)
                | Core::Apply(..)
                | Core::Let { .. }
                | Core::Seq(..)
                | Core::Assign(..)
                | Core::While(..)
                | Core::Demand(..) => {}
            }
            push_children_mut(node, &mut work);
        }
    }
    // The run is a chain of `LetRec`/`LetRecGroup` bodies ending at the placeholder: put the program
    // there.
    let mut slot = &mut included;
    loop {
        match slot {
            Core::LetRec { body, .. } | Core::LetRecGroup(_, _, body) => slot = body,
            Core::Nat(..)
            | Core::Int(..)
            | Core::Bool(..)
            | Core::Unit(..)
            | Core::Fail(..)
            | Core::Var(..)
            | Core::BinOp(..)
            | Core::If(..)
            | Core::Lambda(..)
            | Core::Apply(..)
            | Core::Let { .. }
            | Core::Seq(..)
            | Core::Assign(..)
            | Core::While(..)
            | Core::Demand(..) => {
                *slot = core;
                break;
            }
        }
    }
    included
}

/// Rename each method call no enclosing binder answers that names a library method, and each
/// library function's name (`List.map`, rxC's `length`), to its `$` name, and answer the index of every library
/// function `core` names. ITERATIVE, with a scope chain as `free_member_refs` keeps one.
///
/// A method call is an `Apply` whose callee is a bare `Var` with the call's own span: the
/// `Expr::Method` arm gives its callee the whole call's span, while a `Call`'s callee is an expression
/// strictly inside the call. Reading it off the spans keeps the lowering signatures as they are. A name
/// several types' methods share is the method of the receiver type typeck recorded at that span; with
/// none recorded (an ill-typed call), the name is left bare, as an unbound one is.
fn name_library_calls(core: &mut Core, spans: &[(NodeId, Span)], types: &NodeTypes, library: &Library) -> Vec<usize> {
    /// Push `body` with `names` bound, those among library names only, as nothing else is looked up.
    fn bind<'n>(
        chain: &mut Vec<(String, usize)>,
        mut scope: usize,
        names: impl Iterator<Item = &'n String>,
        library: &Library,
    ) -> usize {
        for name in names {
            if library.methods(name).next().is_some() || library.named(name).is_some() {
                chain.push((name.clone(), scope));
                scope = chain.len() - 1;
            }
        }
        scope
    }
    let mut span_of: Option<HashMap<NodeId, Span>> = None;
    let mut chain: Vec<(String, usize)> = Vec::new();
    let mut roots: Vec<usize> = Vec::new();
    let mut work: Vec<(&mut Core, usize)> = vec![(core, NO_SHADOW)];
    let bound = |chain: &[(String, usize)], mut at: usize, name: &str| {
        while let Some((b, parent)) = chain.get(at) {
            if b == name {
                return true;
            }
            at = *parent;
        }
        false
    };
    while let Some((node, scope)) = work.pop() {
        if let Core::Var(_, name) = &mut *node
            && let Some(f) = library.named(name)
            && !bound(&chain, scope, name)
        {
            *name = f.alias.clone();
        }
        if let Core::Apply(call, callee, _) = &mut *node
            && let Core::Var(id, name) = &mut **callee
            && library.methods(name).next().is_some()
        {
            let span_of = span_of.get_or_insert_with(|| spans.iter().copied().collect());
            if !bound(&chain, scope, name)
                && let Some(span) = span_of.get(id).filter(|s| span_of.get(call) == Some(*s))
                && let Some(method) = pick_method(library, name, types.get(&(*span, TypedSite::Receiver)))
            {
                *name = method.alias.clone();
            }
        }
        match node {
            Core::Var(_, name) => {
                if let Some(i) = library.index_of_alias(name) {
                    roots.push(i);
                }
            }
            Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Fail(..) => {}
            Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
                work.push((a, scope));
                work.push((b, scope));
            }
            Core::If(_, c, t, e) => {
                work.push((c, scope));
                work.push((t, scope));
                work.push((e, scope));
            }
            Core::Lambda(_, params, body) => {
                let inner = bind(&mut chain, scope, params.iter(), library);
                work.push((Arc::make_mut(body), inner));
            }
            Core::Assign(_, _, value) | Core::Demand(_, _, value) => work.push((value, scope)),
            Core::Apply(_, callee, args) => {
                work.push((callee, scope));
                work.extend(args.iter_mut().map(|a| (a, scope)));
            }
            Core::Let { name, value, body, .. } => {
                let inner = bind(&mut chain, scope, std::iter::once(&*name), library);
                work.push((value, scope));
                work.push((body, inner));
            }
            Core::LetRec { name, value, body, .. } => {
                let inner = bind(&mut chain, scope, std::iter::once(&*name), library);
                work.push((value, inner));
                work.push((body, inner));
            }
            Core::LetRecGroup(_, bindings, body) => {
                let inner = bind(&mut chain, scope, bindings.iter().map(|(n, _)| n), library);
                work.extend(bindings.iter_mut().map(|(_, value)| (value, inner)));
                work.push((body, inner));
            }
        }
    }
    roots
}

/// The method a call of `name` on a receiver typed `receiver` means: the only one so spelled, or the one
/// whose type `receiver` is.
fn pick_method<'l>(library: &'l Library, name: &str, receiver: Option<&Ty>) -> Option<&'l library::Function> {
    let mut methods = library.methods(name);
    let first = methods.next()?;
    if methods.next().is_none() {
        return Some(first);
    }
    let receiver = receiver?;
    library.methods(name).find(|f| f.receiver().is_some_and(|r| r.holds(receiver)))
}

/// Rewrite every `==`/`!=` typed other than `Nat` or `Int`, and every `String` `+` or ordering: `l + r` becomes
/// `$cat0(l, r)` and `l < r` becomes `$cmp0(l, r) < 1` (`$cmp0` answers 0, 1 or 2), keeping the
/// operator's id. `eq` is keyed by a `Core::BinOp`'s span (a `+=`'s is its statement's) and must match
/// the operator, so a `Nat` `+` or a numeric test desugar mints keeps its shape.
///
/// The helpers sit at the root, as `tm::defunc` refuses a nested function, and call only
/// `$`-named list operations, as defunc peels the root binders into one namespace, where a user's
/// `fn head` would win over the builtin. `$` is unforgeable in source, so no user name collides.
///
/// ITERATIVE: an explicit worklist, as `Core::for_each_child` requires.
fn lower_typed_eq(g: &mut Lower<'_>, mut core: Core, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let span_of: HashMap<NodeId, Span> = spans.iter().copied().collect();
    let (types, defs) = (g.types, g.defs);
    let mut eqs = EqLowering {
        g: &mut g.g,
        spans,
        span: Span::new(0, 0),
        helpers: Vec::new(),
        by_key: HashMap::new(),
        defs,
        left: MAX_INSTANTIATION_WORK,
        pending: VecDeque::new(),
    };
    {
        let mut work: Vec<&mut Core> = vec![&mut core];
        while let Some(node) = work.pop() {
            let site = match node {
                Core::BinOp(id, op, l, r) => span_of
                    .get(id)
                    .and_then(|span| types.get(&(*span, TypedSite::Operands)).map(|ty| (*span, ty)))
                    .filter(|(_, ty)| match op {
                        BinOp::Eq | BinOp::Ne => true,
                        BinOp::Add | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                            **ty == Ty::String || **ty == Ty::Int
                        }
                        BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => **ty == Ty::Int,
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
                        | BinOp::IGe => false,
                    })
                    .map(|(span, ty)| (*id, *op, span, ty, take_core(l), take_core(r))),
                _ => None,
            };
            if let Some((id, op, span, ty, l, r)) = site {
                eqs.span = span;
                *node = match op {
                    BinOp::Eq | BinOp::Ne => eqs.compare(ty, op, id, l, r),
                    BinOp::Add if *ty == Ty::String => eqs.concat(id, l, r),
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge if *ty == Ty::String => eqs.order(op, id, l, r),
                    other => Core::BinOp(id, signed_op(other), Box::new(l), Box::new(r)),
                };
            }
            push_children_mut(node, &mut work);
        }
    }
    eqs.bind_helpers(core)
}

fn signed_op(op: BinOp) -> BinOp {
    match op {
        BinOp::Eq => BinOp::IEq,
        BinOp::Ne => BinOp::INe,
        BinOp::Add => BinOp::IAdd,
        BinOp::Sub => BinOp::ISub,
        BinOp::Mul => BinOp::IMul,
        BinOp::Div => BinOp::IDiv,
        BinOp::Mod => BinOp::IMod,
        BinOp::Lt => BinOp::ILt,
        BinOp::Le => BinOp::ILe,
        BinOp::Gt => BinOp::IGt,
        BinOp::Ge => BinOp::IGe,
        other => other,
    }
}

/// Move a child out of its box, leaving a placeholder that is dropped with the old node.
fn take_core(slot: &mut Box<Core>) -> Core {
    std::mem::replace(&mut **slot, Core::Unit(0))
}

/// Push each direct child of `node`, mutably. Every `Core` variant is written out, with no `_`, as
/// `Core::for_each_child` does.
fn push_children_mut<'a>(node: &'a mut Core, work: &mut Vec<&'a mut Core>) {
    match node {
        Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Var(..) | Core::Fail(..) => {}
        Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) | Core::While(_, a, b) => {
            work.push(a);
            work.push(b);
        }
        Core::If(_, c, t, e) => {
            work.push(c);
            work.push(t);
            work.push(e);
        }
        Core::Lambda(_, _, body) => work.push(Arc::make_mut(body)),
        Core::Assign(_, _, body) | Core::Demand(_, _, body) => work.push(body),
        Core::Apply(_, callee, args) => {
            work.push(callee);
            work.extend(args.iter_mut());
        }
        Core::Let { value, body, .. } | Core::LetRec { value, body, .. } => {
            work.push(value);
            work.push(body);
        }
        Core::LetRecGroup(_, bindings, body) => {
            work.extend(bindings.iter_mut().map(|(_, value)| value));
            work.push(body);
        }
    }
}

/// The state of `lower_typed_eq`: the comparison being lowered and the helpers minted so far.
struct EqLowering<'a> {
    g: &'a mut NodeGen,
    spans: &'a mut Vec<(NodeId, Span)>,
    /// The span of the comparison being lowered, which every node minted for it takes: the `==`
    /// produced them. A helper's nodes take it until `bind_helpers` gives them the helper's `site`.
    span: Span,
    /// Every helper minted, in order: the `$eq{n}`s, `$cat0` and `$cmp0`, each kind numbered from 0.
    helpers: Vec<Helper>,
    /// The index in `helpers` of each type's helper, so a type has one however many comparisons use it.
    by_key: HashMap<HelperKey, usize>,
    /// The program's declared types, whose fields a declared type's helper compares.
    defs: &'a TyDefs,
    /// What is left of the comparison's `MAX_INSTANTIATION_WORK`, spent on a declared type's field types as
    /// `typeck::comparable` spends it, so a type the checker refused for growing without end mints a bounded
    /// set of helpers here too. Afresh per comparison, as the checker's: a budget shared by all of them could
    /// run out on a program the checker accepted.
    left: usize,
    /// The declared types whose helpers are reserved, by index, with bodies still to build: built from this
    /// queue rather than by recursing through fields, so no number of declared types deepens the stack.
    pending: VecDeque<(usize, Ty)>,
}

/// A `$eq{n}`, `$cat0` or `$cmp0` helper, built and not yet bound.
struct Helper {
    name: String,
    lambda: Core,
    /// The span of the earliest comparison, by start and then end, that uses this helper, directly or
    /// for a type inside the compared one (a list's layer, a tuple's part): of the comparisons that
    /// produced it, the first in the source.
    site: Span,
    /// The entries of `EqLowering::spans` that hold this helper's nodes.
    spans: Range<usize>,
}

/// How two values of one type are compared.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Compare {
    /// As numbers, by a `BinOp`.
    Nat,
    /// As signed numbers, by `IEq` or `INe`.
    Int,
    /// As numbers, each operand turned into 1 or 0 first.
    Bool,
    /// By calling the helper at this index of `EqLowering::helpers`.
    Helper(usize),
}

/// The type a helper compares, each type inside it named by how it is compared. Equal types get equal
/// keys, and a key is built in one step from the keys of the types inside it, never by walking a whole
/// type, which nothing bounds the depth of. A new kind of helper is a new variant here.
#[derive(PartialEq, Eq, Hash)]
enum HelperKey {
    /// A list whose elements compare as this says.
    List(Compare),
    /// A tuple whose parts compare as these say, in order.
    Tuple(Vec<Compare>),
    /// `String`s, joined (`$cat0`).
    Concat,
    /// `String`s, ordered (`$cmp0`).
    Order,
    /// A declared type, by its name and arguments, the `Ty::Named` itself: keys built from its fields' would
    /// hold its own for a recursive type, and never end.
    Named(Ty),
}

impl EqLowering<'_> {
    fn fresh(&mut self) -> NodeId {
        let id = self.g.fresh();
        self.spans.push((id, self.span));
        id
    }

    fn var(&mut self, name: &str) -> Core {
        Core::Var(self.fresh(), name.to_string())
    }

    fn call(&mut self, name: &str, args: Vec<Core>) -> Core {
        let callee = self.var(name);
        Core::Apply(self.fresh(), Box::new(callee), args)
    }

    /// `if c { 1 } else { 0 }`: a `Bool` as a `Nat`, since the interpreter refuses a `BinOp` on
    /// `Bool`s. The operand runs once, in order, with no binder.
    fn bool_as_nat(&mut self, c: Core) -> Core {
        let one = Core::Nat(self.fresh(), 1);
        let zero = Core::Nat(self.fresh(), 0);
        Core::If(self.fresh(), Box::new(c), Box::new(one), Box::new(zero))
    }

    /// Lower `l op r`, `op` being `Eq` or `Ne`, for operands of type `ty`. The node that replaces the
    /// comparison keeps its `id`.
    fn compare(&mut self, ty: &Ty, op: BinOp, id: NodeId, l: Core, r: Core) -> Core {
        self.left = MAX_INSTANTIATION_WORK;
        let how = self.how_to_compare(ty);
        self.build_pending();
        self.compare_as(how, op, id, l, r)
    }

    /// How two values of `ty` are compared, minting the helpers that takes. Every type is written out,
    /// with no `_`, so a new comparable type has to answer here. `Fun`, `Unit` and `Var` cannot reach
    /// this after typeck and take the `Nat` arm. A declared type's helper is only reserved here, its body
    /// left to `build_pending`.
    ///
    /// Recursive into a tuple's parts: that costs a frame per tuple layer of `ty`, as typeck's `resolve`
    /// spent recursing through this same type before desugar ran. A list's layers cost none
    /// (`list_helpers`), so a list type nested as deep as typeck allows cannot exhaust the stack here, and
    /// a declared type's fields none, as they wait in `pending`.
    fn how_to_compare(&mut self, ty: &Ty) -> Compare {
        match ty {
            // A `Char` is its code point at run time.
            Ty::Nat | Ty::Char | Ty::Fun(..) | Ty::Unit | Ty::Var(_) | Ty::WithDefs(..) => Compare::Nat,
            Ty::Int => Compare::Int,
            Ty::Named(..) => self.named_helper(ty),
            Ty::Bool => Compare::Bool,
            // A `String` is the list of its `Char`s at run time, so it shares `List<Char>`'s helper.
            Ty::String => self.helper(HelperKey::List(Compare::Nat)),
            Ty::List(elem) => self.list_helpers(elem),
            Ty::Tuple(parts) => {
                let parts = parts.iter().map(|part| self.how_to_compare(part)).collect();
                self.helper(HelperKey::Tuple(parts))
            }
        }
    }

    /// `l op r`, compared as `how` says. The node that replaces the comparison keeps its `id`.
    fn compare_as(&mut self, how: Compare, op: BinOp, id: NodeId, l: Core, r: Core) -> Core {
        match how {
            Compare::Nat => Core::BinOp(id, op, Box::new(l), Box::new(r)),
            Compare::Int => {
                let op = if op == BinOp::Ne { BinOp::INe } else { BinOp::IEq };
                Core::BinOp(id, op, Box::new(l), Box::new(r))
            }
            Compare::Bool => {
                let l = self.bool_as_nat(l);
                let r = self.bool_as_nat(r);
                Core::BinOp(id, op, Box::new(l), Box::new(r))
            }
            Compare::Helper(index) => {
                let name = self.helpers[index].name.clone();
                let callee = self.var(&name);
                if op == BinOp::Ne {
                    let call = Core::Apply(self.fresh(), Box::new(callee), vec![l, r]);
                    let f = Core::Bool(self.fresh(), false);
                    let t = Core::Bool(self.fresh(), true);
                    Core::If(id, Box::new(call), Box::new(f), Box::new(t))
                } else {
                    Core::Apply(id, Box::new(callee), vec![l, r])
                }
            }
        }
    }

    /// The helper for a list of `elem`, with one for each `List` layer inside it, innermost first. The
    /// layers are taken in a loop, not by recursion, as nothing bounds how deep a list type nests.
    fn list_helpers(&mut self, mut elem: &Ty) -> Compare {
        let mut layers = 1;
        while let Ty::List(inner) = elem {
            layers += 1;
            elem = inner;
        }
        // `elem` is not a list, so this does not come back to `list_helpers`.
        let mut how = self.how_to_compare(elem);
        for _ in 0..layers {
            how = self.helper(HelperKey::List(how));
        }
        how
    }

    /// The helper comparing two values of the type `key` names, minted the first time a comparison needs
    /// it, and the earlier of its `site` and this comparison's span kept as its `site`.
    fn helper(&mut self, key: HelperKey) -> Compare {
        let index = if let Some(&index) = self.by_key.get(&key) {
            index
        } else {
            let index = match &key {
                HelperKey::List(heads) => self.mint_list_helper(*heads),
                HelperKey::Tuple(parts) => self.mint_tuple_helper(parts),
                HelperKey::Concat => self.mint_concat_helper(),
                HelperKey::Order => self.mint_order_helper(),
                HelperKey::Named(ty) => return self.named_helper(ty),
            };
            self.by_key.insert(key, index);
            index
        };
        self.keep_earlier_site(index);
        Compare::Helper(index)
    }

    /// Keep the earlier of the helper at `index`'s `site` and this comparison's span as its `site`.
    fn keep_earlier_site(&mut self, index: usize) {
        let span = self.span;
        let helper = &mut self.helpers[index];
        if (span.start, span.end) < (helper.site.start, helper.site.end) {
            helper.site = span;
        }
    }

    /// The helper comparing two values of the declared type `ty`, `Name<args>`, reserved the first time a
    /// comparison needs it: its index and name are taken before its fields are looked at, so a field of the
    /// same type, or of one that leads back to it, finds it. Its body waits in `pending`.
    ///
    /// Reserving charges the type's field types to `left` as `typeck::comparable` does; past the limit the
    /// checker refused the program, and `Compare::Nat` ends the walk.
    fn named_helper(&mut self, ty: &Ty) -> Compare {
        let key = HelperKey::Named(ty.clone());
        if let Some(&index) = self.by_key.get(&key) {
            self.keep_earlier_site(index);
            return Compare::Helper(index);
        }
        let defs = self.defs;
        let Ty::Named(name, args) = ty else { return Compare::Nat };
        let Some(def) = defs.get(name).filter(|def| def.params.len() == args.len()) else { return Compare::Nat };
        for field in def.field_types() {
            if reserve_type(field, TypeVars::Params(args), MAX_TY_DEPTH, &mut self.left).is_err() {
                return Compare::Nat;
            }
        }
        let index = self.helpers.len();
        let name = self.helper_name("$eq");
        // The body replaces this placeholder in `build_pending`, before anything binds it.
        self.helpers.push(Helper { name, lambda: Core::Unit(0), site: self.span, spans: 0..0 });
        self.by_key.insert(key, index);
        self.pending.push_back((index, ty.clone()));
        Compare::Helper(index)
    }

    /// Build the body of each reserved declared type's helper, in the order they were reserved. Every field
    /// comparison of one body is settled, minting what helpers it needs, before the body's first node, so
    /// each helper's nodes are one unbroken range of `spans`.
    fn build_pending(&mut self) {
        let defs = self.defs;
        while let Some((index, ty)) = self.pending.pop_front() {
            let Ty::Named(name, args) = &ty else { continue };
            let Some(def) = defs.get(name) else { continue };
            let mut how = |fields: &mut dyn Iterator<Item = &Ty>| -> Vec<Compare> {
                fields.map(|field| self.how_to_compare(&subst_params(field, args))).collect()
            };
            match &def.kind {
                TyDefKind::Record(fields) => {
                    let parts = how(&mut fields.iter().map(|(_, ty)| ty));
                    self.mint_record_body(index, &parts);
                }
                TyDefKind::Sum(variants) => {
                    let variants: Vec<Vec<Compare>> =
                        variants.iter().map(|(_, fields)| how(&mut fields.iter())).collect();
                    self.mint_sum_body(index, &variants);
                }
            }
        }
    }

    /// Put the helper at `index`'s body in place, its nodes those minted since `first`.
    fn fill_helper(&mut self, index: usize, first: usize, lam_id: NodeId, body: Core) {
        let lambda = Core::Lambda(lam_id, vec!["$xs".to_string(), "$ys".to_string()].into(), Arc::new(body));
        let end = self.spans.len();
        let helper = &mut self.helpers[index];
        helper.lambda = lambda;
        helper.spans = first..end;
    }

    /// A record's helper: the record is the cons list of its fields, compared as a tuple of them is. Two
    /// records of no fields are equal.
    fn mint_record_body(&mut self, index: usize, fields: &[Compare]) {
        let first = self.spans.len();
        // The `Lambda`'s id is read before its body is built, as `lower_expr_at` does.
        let lam_id = self.fresh();
        let body = match self.cells_equal(fields, false) {
            Some(body) => body,
            None => Core::Bool(self.fresh(), true),
        };
        self.fill_helper(index, first, lam_id, body);
    }

    /// A sum's helper. A value is `$cons(tag, fields)`, so the tags are compared first, then the fields of
    /// the variant both share, picked by tag, which start after one `$tail`:
    ///
    /// ```text
    /// |$xs, $ys| if $head($xs) == $head($ys) {
    ///                if $head($xs) == k { let $xs = $tail($xs); let $ys = $tail($ys); <fields of k> }
    ///                else ... else { true }
    ///            } else { false }
    /// ```
    ///
    /// A variant of no fields has no branch: equal tags settle it, the last `else`. When every variant has
    /// fields the last is not tested, and when none has the tags alone decide. One variant's tag is always
    /// 0, so its helper tests no tag, but still steps past the tag's cell to the fields.
    fn mint_sum_body(&mut self, index: usize, variants: &[Vec<Compare>]) {
        let first = self.spans.len();
        // The `Lambda`'s id is read before its body is built, as `lower_expr_at` does.
        let lam_id = self.fresh();
        let body = if let [only] = variants {
            match self.cells_equal(only, true) {
                Some(body) => body,
                None => Core::Bool(self.fresh(), true),
            }
        } else {
            let xs = self.var("$xs");
            let x_tag = self.call("$head", vec![xs]);
            let ys = self.var("$ys");
            let y_tag = self.call("$head", vec![ys]);
            let same_tag = Core::BinOp(self.fresh(), BinOp::Eq, Box::new(x_tag), Box::new(y_tag));
            let with_fields = variants.iter().filter(|fields| !fields.is_empty()).count();
            if with_fields == 0 {
                same_tag
            } else {
                let every = with_fields == variants.len();
                let mut branches = Vec::with_capacity(with_fields);
                for (tag, fields) in variants.iter().enumerate().filter(|(_, fields)| !fields.is_empty()) {
                    let test = if every && branches.len() + 1 == with_fields {
                        None
                    } else {
                        let xs = self.var("$xs");
                        let x_tag = self.call("$head", vec![xs]);
                        let tag = Core::Nat(self.fresh(), tag as u64);
                        Some(Core::BinOp(self.fresh(), BinOp::Eq, Box::new(x_tag), Box::new(tag)))
                    };
                    if let Some(same) = self.cells_equal(fields, true) {
                        branches.push((test, same));
                    }
                }
                let mut picked = if every { None } else { Some(Core::Bool(self.fresh(), true)) };
                for (test, same) in branches.into_iter().rev() {
                    picked = Some(match (test, picked) {
                        (Some(test), Some(rest)) => {
                            Core::If(self.fresh(), Box::new(test), Box::new(same), Box::new(rest))
                        }
                        // The last variant when every one has fields: equal tags leave no other.
                        (None, _) | (Some(_), None) => same,
                    });
                }
                match picked {
                    Some(picked) => {
                        let differ = Core::Bool(self.fresh(), false);
                        Core::If(self.fresh(), Box::new(same_tag), Box::new(picked), Box::new(differ))
                    }
                    None => same_tag,
                }
            }
        };
        self.fill_helper(index, first, lam_id, body);
    }

    /// Mint `$eq{n}`, `n` counting the `$eq` helpers before it, and answer the index it is recorded at:
    ///
    /// ```text
    /// |$xs, $ys| if $is_empty($xs) { $is_empty($ys) }
    ///            else if $is_empty($ys) { false }
    ///            else if <$head($xs) == $head($ys)> { $eq{n}($tail($xs), $tail($ys)) }
    ///            else { false }
    /// ```
    ///
    /// The heads compare as `heads` says: at a type that is not a list, or by the helper for the layer
    /// inside this one.
    fn mint_list_helper(&mut self, heads: Compare) -> usize {
        let index = self.helpers.len();
        let name = self.helper_name("$eq");
        let first = self.spans.len();
        // The `Lambda`'s id is read before its body is built, as `lower_expr_at` does.
        let lam_id = self.fresh();
        let xs = self.var("$xs");
        let x_empty = self.call("$is_empty", vec![xs]);
        let ys = self.var("$ys");
        let y_empty = self.call("$is_empty", vec![ys]);
        let ys = self.var("$ys");
        let y_empty_too = self.call("$is_empty", vec![ys]);
        let y_longer = Core::Bool(self.fresh(), false);
        let xs = self.var("$xs");
        let x_head = self.call("$head", vec![xs]);
        let ys = self.var("$ys");
        let y_head = self.call("$head", vec![ys]);
        let heads_id = self.fresh();
        let heads = self.compare_as(heads, BinOp::Eq, heads_id, x_head, y_head);
        let xs = self.var("$xs");
        let x_tail = self.call("$tail", vec![xs]);
        let ys = self.var("$ys");
        let y_tail = self.call("$tail", vec![ys]);
        let rest = self.call(&name, vec![x_tail, y_tail]);
        let differ = Core::Bool(self.fresh(), false);
        let on_heads = Core::If(self.fresh(), Box::new(heads), Box::new(rest), Box::new(differ));
        let x_longer = Core::If(self.fresh(), Box::new(y_empty_too), Box::new(y_longer), Box::new(on_heads));
        let body = Core::If(self.fresh(), Box::new(x_empty), Box::new(y_empty), Box::new(x_longer));
        let lambda = Core::Lambda(lam_id, vec!["$xs".to_string(), "$ys".to_string()].into(), Arc::new(body));
        self.helpers.push(Helper { name, lambda, site: self.span, spans: first..self.spans.len() });
        index
    }

    /// Mint `$eq{n}` for a tuple whose parts compare as `parts` say, `n` counting the `$eq` helpers
    /// before it, and answer the index it is recorded at. A tuple is the cons list of its parts, and each part after the first rebinds `$xs` and
    /// `$ys` to their tails, so the helper takes one `$tail` per part, not one per part before it:
    ///
    /// ```text
    /// |$xs, $ys| if <$head($xs) == $head($ys)> {
    ///                let $xs = $tail($xs); let $ys = $tail($ys);
    ///                ... <$head($xs) == $head($ys)>
    ///            } else { false }
    /// ```
    fn mint_tuple_helper(&mut self, parts: &[Compare]) -> usize {
        let index = self.helpers.len();
        let name = self.helper_name("$eq");
        let first = self.spans.len();
        // The `Lambda`'s id is read before its body is built, as `lower_expr_at` does.
        let lam_id = self.fresh();
        // `None` only for a tuple of no parts, which the parser never builds; two of those are equal.
        let body = match self.cells_equal(parts, false) {
            Some(body) => body,
            None => Core::Bool(self.fresh(), true),
        };
        let lambda = Core::Lambda(lam_id, vec!["$xs".to_string(), "$ys".to_string()].into(), Arc::new(body));
        self.helpers.push(Helper { name, lambda, site: self.span, spans: first..self.spans.len() });
        index
    }

    /// Whether the cells of the cons lists `$xs` and `$ys` are equal, the `i`th compared as `parts[i]` says,
    /// each after the one before and only while those were equal; `None` for no parts. Each cell after the
    /// first rebinds `$xs` and `$ys` to their tails, and with `skip_first` the first does too, stepping past
    /// a cell that is not compared here.
    fn cells_equal(&mut self, parts: &[Compare], skip_first: bool) -> Option<Core> {
        let mut steps = Vec::with_capacity(parts.len());
        for (i, &how) in parts.iter().enumerate() {
            let tails = if i == 0 && !skip_first {
                None
            } else {
                let xs = self.var("$xs");
                let x_tail = self.call("$tail", vec![xs]);
                let ys = self.var("$ys");
                let y_tail = self.call("$tail", vec![ys]);
                Some((x_tail, y_tail))
            };
            let xs = self.var("$xs");
            let x_head = self.call("$head", vec![xs]);
            let ys = self.var("$ys");
            let y_head = self.call("$head", vec![ys]);
            let same_id = self.fresh();
            let same = self.compare_as(how, BinOp::Eq, same_id, x_head, y_head);
            steps.push((tails, same));
        }
        // Built from the last part out: each part's comparison guards the parts after it.
        let mut body: Option<Core> = None;
        for (tails, same) in steps.into_iter().rev() {
            let mut here = match body {
                None => same,
                Some(rest) => {
                    let differ = Core::Bool(self.fresh(), false);
                    Core::If(self.fresh(), Box::new(same), Box::new(rest), Box::new(differ))
                }
            };
            if let Some((x_tail, y_tail)) = tails {
                for (name, tail) in [("$ys", y_tail), ("$xs", x_tail)] {
                    let id = self.fresh();
                    here = Core::Let {
                        id,
                        name: name.into(),
                        mutable: false,
                        value: Box::new(tail),
                        body: Box::new(here),
                    };
                }
            }
            body = Some(here);
        }
        body
    }

    /// `prefix` and how many helpers already carry it: `$eq0`, `$eq1`, …; `$cat0`; `$cmp0`.
    fn helper_name(&self, prefix: &str) -> String {
        let n = self
            .helpers
            .iter()
            .filter(|h| h.name.strip_prefix(prefix).is_some_and(|rest| rest.bytes().all(|b| b.is_ascii_digit())))
            .count();
        format!("{prefix}{n}")
    }

    /// `l + r` for `String`s: `$cat0(l, r)`, which keeps the `+`'s `id`.
    fn concat(&mut self, id: NodeId, l: Core, r: Core) -> Core {
        let Compare::Helper(index) = self.helper(HelperKey::Concat) else {
            unreachable!("a helper key mints a helper")
        };
        let name = self.helpers[index].name.clone();
        let callee = self.var(&name);
        Core::Apply(id, Box::new(callee), vec![l, r])
    }

    /// `l op r` for `String`s, `op` an ordering: `$cmp0(l, r) op 1`, which keeps the operator's `id`.
    /// `$cmp0` answers 0, 1 or 2, so comparing its answer with 1 by `op` orders `l` and `r` by `op`.
    fn order(&mut self, op: BinOp, id: NodeId, l: Core, r: Core) -> Core {
        let Compare::Helper(index) = self.helper(HelperKey::Order) else { unreachable!("a helper key mints a helper") };
        let name = self.helpers[index].name.clone();
        let call = self.call(&name, vec![l, r]);
        let one = Core::Nat(self.fresh(), 1);
        Core::BinOp(id, op, Box::new(call), Box::new(one))
    }

    /// `let mut name = value; body`.
    fn let_mut(&mut self, name: &str, value: Core, body: Core) -> Core {
        Core::Let {
            id: self.fresh(),
            name: name.to_string(),
            mutable: true,
            value: Box::new(value),
            body: Box::new(body),
        }
    }

    /// `while !$is_empty(from) { to = $cons($head(from), to); from = $tail(from); }`: `from`'s items moved
    /// onto the front of `to`, so `to` ends with them in the opposite order. A loop, not recursion: a
    /// string can be longer than any backend's depth limit.
    fn move_items(&mut self, from: &str, to: &str) -> Core {
        let loop_id = self.fresh();
        let source = self.var(from);
        let empty = self.call("$is_empty", vec![source]);
        let stop = Core::Bool(self.fresh(), false);
        let go = Core::Bool(self.fresh(), true);
        let cond = Core::If(self.fresh(), Box::new(empty), Box::new(stop), Box::new(go));
        let source = self.var(from);
        let item = self.call("$head", vec![source]);
        let dest = self.var(to);
        let pushed = self.call("$cons", vec![item, dest]);
        let push = Core::Assign(self.fresh(), to.to_string(), Box::new(pushed));
        let source = self.var(from);
        let rest = self.call("$tail", vec![source]);
        let pop = Core::Assign(self.fresh(), from.to_string(), Box::new(rest));
        let unit = Core::Unit(self.fresh());
        let pop = Core::Seq(self.fresh(), Box::new(pop), Box::new(unit));
        let body = Core::Seq(self.fresh(), Box::new(push), Box::new(pop));
        Core::While(loop_id, Box::new(cond), Box::new(body))
    }

    /// Mint `$cat0`, and answer the index it is recorded at: `$xs` reversed onto nothing, then that moved
    /// onto `$ys`, which leaves `$xs`'s items, in order, before `$ys`'s:
    ///
    /// ```text
    /// |$xs, $ys| let mut $rest = $xs; let mut $rev = $nil; <move $rest onto $rev>;
    ///            let mut $out = $ys; <move $rev onto $out>; $out
    /// ```
    fn mint_concat_helper(&mut self) -> usize {
        let index = self.helpers.len();
        let name = self.helper_name("$cat");
        let first = self.spans.len();
        // The `Lambda`'s id is read before its body is built, as `lower_expr_at` does.
        let lam_id = self.fresh();
        let reverse = self.move_items("$rest", "$rev");
        let prepend = self.move_items("$rev", "$out");
        let out = self.var("$out");
        let after = Core::Seq(self.fresh(), Box::new(prepend), Box::new(out));
        let ys = self.var("$ys");
        let with_out = self.let_mut("$out", ys, after);
        let rest = Core::Seq(self.fresh(), Box::new(reverse), Box::new(with_out));
        let nil = self.var("$nil");
        let with_rev = self.let_mut("$rev", nil, rest);
        let xs = self.var("$xs");
        let body = self.let_mut("$rest", xs, with_rev);
        let lambda = Core::Lambda(lam_id, vec!["$xs".to_string(), "$ys".to_string()].into(), Arc::new(body));
        self.helpers.push(Helper { name, lambda, site: self.span, spans: first..self.spans.len() });
        index
    }

    /// Mint `$cmp0`, and answer the index it is recorded at: past the equal heads, the first string to
    /// end, or the smaller head, decides.
    ///
    /// ```text
    /// |$xs, $ys| let mut $x = $xs; let mut $y = $ys;
    ///            while if $is_empty($x) { false } else if $is_empty($y) { false }
    ///                  else { $head($x) == $head($y) } { $x = $tail($x); $y = $tail($y); }
    ///            if $is_empty($x) { if $is_empty($y) { 1 } else { 0 } }
    ///            else if $is_empty($y) { 2 } else if $head($x) < $head($y) { 0 } else { 2 }
    /// ```
    fn mint_order_helper(&mut self) -> usize {
        let index = self.helpers.len();
        let name = self.helper_name("$cmp");
        let first = self.spans.len();
        // The `Lambda`'s id is read before its body is built, as `lower_expr_at` does.
        let lam_id = self.fresh();
        let loop_id = self.fresh();
        let x = self.var("$x");
        let x_empty = self.call("$is_empty", vec![x]);
        let x_ended = Core::Bool(self.fresh(), false);
        let y = self.var("$y");
        let y_empty = self.call("$is_empty", vec![y]);
        let y_ended = Core::Bool(self.fresh(), false);
        let x = self.var("$x");
        let x_head = self.call("$head", vec![x]);
        let y = self.var("$y");
        let y_head = self.call("$head", vec![y]);
        let same = Core::BinOp(self.fresh(), BinOp::Eq, Box::new(x_head), Box::new(y_head));
        let on_y = Core::If(self.fresh(), Box::new(y_empty), Box::new(y_ended), Box::new(same));
        let cond = Core::If(self.fresh(), Box::new(x_empty), Box::new(x_ended), Box::new(on_y));
        let x = self.var("$x");
        let x_rest = self.call("$tail", vec![x]);
        let x_step = Core::Assign(self.fresh(), "$x".to_string(), Box::new(x_rest));
        let y = self.var("$y");
        let y_rest = self.call("$tail", vec![y]);
        let y_step = Core::Assign(self.fresh(), "$y".to_string(), Box::new(y_rest));
        let unit = Core::Unit(self.fresh());
        let y_step = Core::Seq(self.fresh(), Box::new(y_step), Box::new(unit));
        let step = Core::Seq(self.fresh(), Box::new(x_step), Box::new(y_step));
        let skip = Core::While(loop_id, Box::new(cond), Box::new(step));
        let x = self.var("$x");
        let x_empty = self.call("$is_empty", vec![x]);
        let y = self.var("$y");
        let y_empty = self.call("$is_empty", vec![y]);
        let equal = Core::Nat(self.fresh(), 1);
        let less = Core::Nat(self.fresh(), 0);
        let x_ends = Core::If(self.fresh(), Box::new(y_empty), Box::new(equal), Box::new(less));
        let y = self.var("$y");
        let y_empty = self.call("$is_empty", vec![y]);
        let greater = Core::Nat(self.fresh(), 2);
        let x = self.var("$x");
        let x_head = self.call("$head", vec![x]);
        let y = self.var("$y");
        let y_head = self.call("$head", vec![y]);
        let smaller = Core::BinOp(self.fresh(), BinOp::Lt, Box::new(x_head), Box::new(y_head));
        let less = Core::Nat(self.fresh(), 0);
        let greater_too = Core::Nat(self.fresh(), 2);
        let on_heads = Core::If(self.fresh(), Box::new(smaller), Box::new(less), Box::new(greater_too));
        let y_ends = Core::If(self.fresh(), Box::new(y_empty), Box::new(greater), Box::new(on_heads));
        let answer = Core::If(self.fresh(), Box::new(x_empty), Box::new(x_ends), Box::new(y_ends));
        let rest = Core::Seq(self.fresh(), Box::new(skip), Box::new(answer));
        let ys = self.var("$ys");
        let with_y = self.let_mut("$y", ys, rest);
        let xs = self.var("$xs");
        let body = self.let_mut("$x", xs, with_y);
        let lambda = Core::Lambda(lam_id, vec!["$xs".to_string(), "$ys".to_string()].into(), Arc::new(body));
        self.helpers.push(Helper { name, lambda, site: self.span, spans: first..self.spans.len() });
        index
    }

    /// Bind the helpers around `core` at the root, one binder per strongly connected component of their
    /// calls, callees outermost: a `LetRec` for one helper, a `LetRecGroup` for helpers that call each other,
    /// as `struct T { v: Nat, kids: List<T> }`'s and `List<T>`'s do. Not one group for all: the λ lowering
    /// repeats a group's whole tuple in each member's projection. Index order is no binding order, since a
    /// declared type's helper is reserved before its fields'.
    ///
    /// A helper's `site` becomes the earliest of its own and those of every helper that calls it, directly
    /// or not; its nodes and binder take it, and a group's members share one.
    fn bind_helpers(self, mut core: Core) -> Core {
        let EqLowering { g, spans, helpers, .. } = self;
        let calls = helper_calls(&helpers);
        let components = strongly_connected(&calls);
        let earlier = |a: Span, b: Span| (a.start, a.end) < (b.start, b.end);
        let mut sites: Vec<Span> = helpers.iter().map(|helper| helper.site).collect();
        // Callers first, so a component's site is final before it is passed to what it calls.
        for component in components.iter().rev() {
            let site = component.iter().map(|&i| sites[i]).reduce(|a, b| if earlier(b, a) { b } else { a });
            let Some(site) = site else { continue };
            for &i in component {
                sites[i] = site;
            }
            for &callee in component.iter().flat_map(|&i| &calls[i]) {
                if earlier(site, sites[callee]) {
                    sites[callee] = site;
                }
            }
        }
        for (helper, site) in helpers.iter().zip(&sites) {
            for (_, span) in &mut spans[helper.spans.clone()] {
                *span = *site;
            }
        }
        let mut slots: Vec<Option<Helper>> = helpers.into_iter().map(Some).collect();
        for mut component in components.into_iter().rev() {
            component.sort_unstable();
            let id = g.fresh();
            spans.push((id, sites[component[0]]));
            let mut members: Vec<Helper> = component.iter().filter_map(|&i| slots[i].take()).collect();
            core = if members.len() == 1 {
                let helper = members.remove(0);
                Core::LetRec { id, name: helper.name, value: Box::new(helper.lambda), body: Box::new(core) }
            } else {
                let bindings = members.into_iter().map(|helper| (helper.name, helper.lambda)).collect();
                Core::LetRecGroup(id, bindings, Box::new(core))
            };
        }
        core
    }
}

/// For each helper, the indices of the helpers its body calls, itself included when it recurses.
fn helper_calls(helpers: &[Helper]) -> Vec<Vec<usize>> {
    let index_of: HashMap<&str, usize> =
        helpers.iter().enumerate().map(|(i, helper)| (helper.name.as_str(), i)).collect();
    helpers
        .iter()
        .map(|helper| {
            let mut called = BTreeSet::new();
            let mut work = vec![&helper.lambda];
            while let Some(node) = work.pop() {
                if let Core::Var(_, name) = node
                    && let Some(&i) = index_of.get(name.as_str())
                {
                    called.insert(i);
                }
                node.for_each_child(&mut |child| work.push(child));
            }
            called.into_iter().collect()
        })
        .collect()
}

/// `match e { … }` as `let $match{n} = e;` then `if T1 { B1 } else if T2 { B2 } … else { Bk }`, `n` the
/// `Let`'s id. Bodies appear once, in order. Tests read with `$is_empty`, `$head` and `$tail`, never
/// the bare builtins; a guard comes last, inside the arm's bindings. Unreachable arms are not lowered,
/// an exhaustive match's last arm is tested by nothing, and a match the checker could not pass ends in
/// `$error`. Spans: a test takes its sub-pattern's, a binding's `let` its name's, arm i's `If` the
/// arm's, `let $match{n}` the match's; a minted `==` takes a literal's, which keys no `node_types` entry.
fn lower_match_at(
    g: &mut Lower<'_>,
    scrutinee: &Expr,
    arms: &[MatchArm],
    span: Span,
    cx: Cx,
    log: &mut Flags,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    let id = g.fresh();
    spans.push((id, span));
    let root = format!("$match{id}");
    let lowered = lower_expr_at(g, scrutinee, spans);
    let value = Box::new(demand_at(g, scrutinee, lowered));
    let (kept, exhaustive): (Vec<&MatchArm>, bool) = match with_sums(|sums| crate::pattern::check_arms(arms, sums)) {
        Ok(report) => (report.reachable_arms(arms).collect(), report.missing.is_none()),
        Err(_) => (arms.iter().collect(), false),
    };
    // A checked program's last arm is unguarded: a guarded one after arms that cover everything would
    // itself be unreachable. Tested anyway when it is not, so an unchecked program cannot skip a guard.
    let untested_last = exhaustive && kept.last().is_some_and(|a| a.guard.is_none());
    let mut lowered: Vec<(Option<Core>, Core, Span)> = Vec::with_capacity(kept.len());
    for (i, arm) in kept.iter().enumerate() {
        let mut plan = Plan::default();
        let mut binds = Vec::new();
        plan.binds(&arm.pattern, ROOT, g.types, &mut binds);
        let test = if untested_last && i + 1 == kept.len() {
            None
        } else {
            let mut test_plan = Plan::default();
            let mut tests = Vec::new();
            test_plan.test(&arm.pattern, ROOT, g.types, &mut tests);
            let mut emit = Emit::new(g, spans, &test_plan, &root);
            let mut steps = Vec::new();
            emit.tests(&tests, &mut steps);
            let guard = arm.guard.as_ref().map(|guard| {
                let mut emit = Emit::new(emit.g, emit.spans, &plan, &root);
                let mut bound = Vec::new();
                emit.binds(&binds, &mut bound);
                let guard = lower_expr_at(emit.g, guard, emit.spans);
                emit.fold(bound, guard)
            });
            Some(emit.fold_test(steps, guard, arm.pattern.span))
        };
        let mut emit = Emit::new(g, spans, &plan, &root);
        let mut bound = Vec::new();
        emit.binds(&binds, &mut bound);
        let body = lower_ctl_expr_at(emit.g, &arm.body, cx, log, emit.spans);
        let body = emit.fold(bound, body);
        lowered.push((test, body, arm.span));
    }
    let mut acc: Option<Core> = None;
    for (test, body, arm_span) in lowered.into_iter().rev() {
        acc = Some(match (test, acc) {
            (None, _) => body,
            (Some(test), rest) => {
                let rest = rest.unwrap_or_else(|| var_at(g, "$error", span, spans));
                let id = g.fresh();
                spans.push((id, arm_span));
                Core::If(id, Box::new(test), Box::new(body), Box::new(rest))
            }
        });
    }
    let chain = acc.unwrap_or_else(|| var_at(g, "$error", span, spans));
    Core::Let { id, name: root, mutable: false, value, body: Box::new(chain) }
}

/// The scrutinee itself, read from its `$match{n}` binding.
const ROOT: usize = 0;

/// One value an arm reads, bound to `$part{n}` when needed more than once.
struct Access<'a> {
    source: AccessSource<'a>,
    span: Span,
    uses: usize,
}

enum AccessSource<'a> {
    Project {
        parent: usize,
        op: &'static str,
    },
    /// Select the first matching alternative's varying bindings together.
    Select(Vec<BindingCase<'a>>),
}

struct BindingCase<'a> {
    tests: Vec<Test<'a>>,
    fields: Vec<(usize, Span)>,
}

/// A test on one read, at a sub-pattern's span.
enum Check {
    Empty,
    NonEmpty,
    True,
    False,
    Nat(Side, u64),
    Int(Side, i64),
}

/// Which values a test against a number passes: that number, or, for a range pattern's low or high end, it
/// and every number above or below it.
enum Side {
    Is,
    Low,
    High,
}

enum Test<'a> {
    Check(Check, usize, Span),
    /// A string literal: tested a character at a time, iteratively.
    Str(usize, &'a [(char, Span)], Span),
    /// Alternatives, any one of which passes.
    Any(Vec<Vec<Test<'a>>>, Span),
}

type Binding<'a> = (&'a str, usize, Span);

/// The reads one half of an arm makes, its test or its bindings, numbered from the scrutinee.
struct Plan<'a> {
    accesses: Vec<Access<'a>>,
    children: HashMap<(usize, &'static str), usize>,
}

impl Default for Plan<'_> {
    fn default() -> Self {
        Plan {
            accesses: vec![Access {
                source: AccessSource::Project { parent: ROOT, op: "" },
                span: Span::new(0, 0),
                uses: 0,
            }],
            children: HashMap::new(),
        }
    }
}

/// Does `p` test anything, or does every value of its type match it? A variant of a one-variant
/// `enum` tests only its fields.
fn refutable(p: &Pattern, types: &NodeTypes) -> bool {
    match &p.kind {
        PatternKind::Wildcard | PatternKind::Binding(_) => false,
        PatternKind::Nat(_)
        | PatternKind::Int(_)
        | PatternKind::IntConst { .. }
        | PatternKind::Bool(_)
        | PatternKind::Char(_)
        | PatternKind::Str(_) => true,
        PatternKind::Range { start, end, inclusive } => range_refutable(*start, *end, *inclusive, types),
        PatternKind::Tuple(parts) => parts.iter().any(|q| refutable(q, types)),
        PatternKind::Record { fields, .. } => fields.iter().any(|f| refutable(&f.pattern, types)),
        PatternKind::List { items, tail } => tail.is_none() || !items.is_empty(),
        PatternKind::Or(alternatives) => alternatives.iter().all(|q| refutable(q, types)),
        PatternKind::Variant { ty, fields, .. } => {
            !single_variant(ty) || fields.as_deref().unwrap_or_default().iter().any(|q| refutable(q, types))
        }
        PatternKind::As { pattern, .. } => refutable(pattern, types),
    }
}

/// Did inference type the unsigned literal a pattern writes at `span` a `Nat`? It is an `Int` otherwise.
fn is_nat_literal(span: Span, types: &NodeTypes) -> bool {
    types.get(&(span, TypedSite::Literal)) == Some(&Ty::Nat)
}

/// The checks a range pattern makes, `lo <= x` then `x <= hi`, each left out where every value of the
/// range's type passes it. λ and the unary machine cannot hold the largest literals, so they run a match
/// whose ranges cover `Int` or `Nat` only because its outer ends are not compared.
fn range_checks(start: RangeEnd, end: RangeEnd, inclusive: bool, types: &NodeTypes) -> [Option<Check>; 2] {
    let unsigned = [start, end].iter().all(|end| match end.value {
        RangeValue::Nat(_) => is_nat_literal(end.span, types),
        RangeValue::Int(_) => false,
        RangeValue::Char(_) => true,
    });
    let (lo, hi) = (start.position(), end.position() - i128::from(!inclusive));
    if unsigned {
        let [lo, hi] = [lo, hi].map(|n| u64::try_from(n).unwrap_or(u64::MAX));
        [(lo > 0).then_some(Check::Nat(Side::Low, lo)), (hi < u64::MAX).then_some(Check::Nat(Side::High, hi))]
    } else {
        // Only an ill-typed pattern has an end above `i64::MAX` here.
        let [lo, hi] = [lo, hi].map(|n| i64::try_from(n).unwrap_or(i64::MAX));
        [(lo > i64::MIN).then_some(Check::Int(Side::Low, lo)), (hi < i64::MAX).then_some(Check::Int(Side::High, hi))]
    }
}

/// `refutable` for a range pattern, out of its frame, which nested patterns stack once per level.
#[inline(never)]
fn range_refutable(start: RangeEnd, end: RangeEnd, inclusive: bool, types: &NodeTypes) -> bool {
    range_checks(start, end, inclusive, types).iter().any(Option::is_some)
}

/// A record pattern's written fields, each with its place in the declaration, in declaration order. A
/// record's value is its fields' cells in that order with no tag, so field `k` is the `$head` after `k`
/// `$tail`s. A field the declaration lacks, which only an ill-typed pattern writes, is left out.
fn record_slots<'a>(name: &str, fields: &'a [FieldPat]) -> Vec<(usize, &'a Pattern)> {
    let declared = with_sums(|sums| sums.record(name).map(|rec| rec.fields.clone())).unwrap_or_default();
    let mut slots: Vec<(usize, &Pattern)> =
        fields.iter().filter_map(|f| declared.iter().position(|d| *d == f.name).map(|k| (k, &f.pattern))).collect();
    slots.sort_by_key(|&(k, _)| k);
    slots
}

/// Does `p` bind a name?
fn binds_any(p: &Pattern) -> bool {
    !p.bindings().is_empty()
}

impl<'a> Plan<'a> {
    fn child(&mut self, parent: usize, op: &'static str, span: Span) -> usize {
        if let Some(&id) = self.children.get(&(parent, op)) {
            return id;
        }
        self.accesses[parent].uses += 1;
        self.accesses.push(Access { source: AccessSource::Project { parent, op }, span, uses: 0 });
        let id = self.accesses.len() - 1;
        self.children.insert((parent, op), id);
        id
    }

    fn read(&mut self, at: usize) {
        self.accesses[at].uses += 1;
    }

    fn check(&mut self, check: Check, at: usize, span: Span, out: &mut Vec<Test<'a>>) {
        self.read(at);
        out.push(Test::Check(check, at, span));
    }

    /// `test` for a range pattern, out of its frame as `range_refutable` is out of `refutable`'s.
    #[inline(never)]
    fn test_range(
        &mut self,
        [start, end]: [RangeEnd; 2],
        inclusive: bool,
        at: usize,
        span: Span,
        types: &NodeTypes,
        out: &mut Vec<Test<'a>>,
    ) {
        for check in range_checks(start, end, inclusive, types).into_iter().flatten() {
            self.check(check, at, span, out);
        }
    }

    /// The tests `p` makes of the value read at `at`. Recursion is per nested pattern, which the
    /// parser bounds; a list's items are iterated.
    fn test(&mut self, p: &'a Pattern, at: usize, types: &NodeTypes, out: &mut Vec<Test<'a>>) {
        match &p.kind {
            PatternKind::Wildcard | PatternKind::Binding(_) => {}
            PatternKind::Nat(n) if is_nat_literal(p.span, types) => {
                self.check(Check::Nat(Side::Is, *n), at, p.span, out);
            }
            PatternKind::Nat(n) => self.check(Check::Int(Side::Is, n.cast_signed()), at, p.span, out),
            PatternKind::Int(n) | PatternKind::IntConst { value: n, .. } => {
                self.check(Check::Int(Side::Is, *n), at, p.span, out);
            }
            PatternKind::Char(c) => self.check(Check::Nat(Side::Is, u64::from(*c)), at, p.span, out),
            PatternKind::Bool(b) => self.check(if *b { Check::True } else { Check::False }, at, p.span, out),
            PatternKind::Range { start, end, inclusive } => {
                self.test_range([*start, *end], *inclusive, at, p.span, types, out);
            }
            PatternKind::Str(chars) => {
                self.read(at);
                out.push(Test::Str(at, chars, p.span));
            }
            PatternKind::Tuple(parts) => {
                let Some(last) = parts.iter().rposition(|q| refutable(q, types)) else { return };
                let mut cur = at;
                for (i, part) in parts.iter().enumerate().take(last + 1) {
                    if i > 0 {
                        cur = self.child(cur, "$tail", part.span);
                    }
                    if refutable(part, types) {
                        let head = self.child(cur, "$head", part.span);
                        self.test(part, head, types, out);
                    }
                }
            }
            PatternKind::Record { name, fields, .. } => {
                let slots = record_slots(name, fields);
                let Some(last) = slots.iter().rposition(|(_, field)| refutable(field, types)) else { return };
                let mut cur = at;
                let mut place = 0;
                for &(k, field) in slots.iter().take(last + 1) {
                    while place < k {
                        cur = self.child(cur, "$tail", field.span);
                        place += 1;
                    }
                    if refutable(field, types) {
                        let head = self.child(cur, "$head", field.span);
                        self.test(field, head, types, out);
                    }
                }
            }
            PatternKind::List { items, tail } => {
                let mut cur = at;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        cur = self.child(cur, "$tail", item.span);
                    }
                    self.check(Check::NonEmpty, cur, item.span, out);
                    if refutable(item, types) {
                        let head = self.child(cur, "$head", item.span);
                        self.test(item, head, types, out);
                    }
                }
                if tail.is_none() {
                    let end = if items.is_empty() { at } else { self.child(cur, "$tail", p.span) };
                    self.check(Check::Empty, end, p.span, out);
                }
            }
            // `$head` of a variant's value is its tag, which is tested before any field is read; field
            // `i` is the `$head` after `i + 1` `$tail`s. The path takes the tag's reads and test, and
            // each field's pattern its own projection.
            PatternKind::Variant { ty, ty_span, variant, variant_span, fields } => {
                let path = ty_span.merge(*variant_span);
                if !single_variant(ty) {
                    let tag = variant_of(ty, variant).map_or(u64::MAX, |(tag, _)| tag);
                    let head = self.child(at, "$head", path);
                    self.check(Check::Nat(Side::Is, tag), head, path, out);
                }
                let fields = fields.as_deref().unwrap_or_default();
                let Some(last) = fields.iter().rposition(|q| refutable(q, types)) else { return };
                let mut cur = at;
                for field in fields.iter().take(last + 1) {
                    cur = self.child(cur, "$tail", field.span);
                    if refutable(field, types) {
                        let head = self.child(cur, "$head", field.span);
                        self.test(field, head, types, out);
                    }
                }
            }
            PatternKind::Or(alternatives) => {
                if !refutable(p, types) {
                    return;
                }
                let tests = alternatives
                    .iter()
                    .map(|alt| {
                        let mut v = Vec::new();
                        self.test(alt, at, types, &mut v);
                        v
                    })
                    .collect();
                out.push(Test::Any(tests, p.span));
            }
            // The name tests nothing; the pattern tests the same value.
            PatternKind::As { pattern, .. } => self.test(pattern, at, types, out),
        }
    }

    /// The names `p` binds, with where each one's value is read, in the order the pattern writes them.
    fn binds(&mut self, p: &'a Pattern, at: usize, types: &NodeTypes, out: &mut Vec<Binding<'a>>) {
        match &p.kind {
            PatternKind::Binding(name) => {
                self.read(at);
                out.push((name.as_str(), at, p.span));
            }
            PatternKind::Wildcard
            | PatternKind::Nat(_)
            | PatternKind::Int(_)
            | PatternKind::IntConst { .. }
            | PatternKind::Bool(_)
            | PatternKind::Char(_)
            | PatternKind::Range { .. }
            | PatternKind::Str(_) => {}
            PatternKind::Tuple(parts) => self.bind_parts(parts, at, types, out),
            PatternKind::Record { name, fields, .. } => {
                let slots = record_slots(name, fields);
                let Some(last) = slots.iter().rposition(|(_, field)| binds_any(field)) else { return };
                let mut cur = at;
                let mut place = 0;
                for &(k, field) in slots.iter().take(last + 1) {
                    while place < k {
                        cur = self.child(cur, "$tail", field.span);
                        place += 1;
                    }
                    if binds_any(field) {
                        let head = self.child(cur, "$head", field.span);
                        self.binds(field, head, types, out);
                    }
                }
            }
            PatternKind::Variant { fields, .. } => {
                let fields = fields.as_deref().unwrap_or_default();
                let Some(last) = fields.iter().rposition(binds_any) else { return };
                let mut cur = at;
                for field in fields.iter().take(last + 1) {
                    cur = self.child(cur, "$tail", field.span);
                    if binds_any(field) {
                        let head = self.child(cur, "$head", field.span);
                        self.binds(field, head, types, out);
                    }
                }
            }
            PatternKind::List { items, tail } => {
                let rest = tail.as_ref().and_then(|t| t.binding.as_ref().map(|b| (b, t.span)));
                let last = if rest.is_some() { Some(items.len()) } else { items.iter().rposition(binds_any) };
                let Some(last) = last else { return };
                let mut cur = at;
                for (i, item) in items.iter().enumerate().take(last + 1) {
                    if i > 0 {
                        cur = self.child(cur, "$tail", item.span);
                    }
                    if binds_any(item) {
                        let head = self.child(cur, "$head", item.span);
                        self.binds(item, head, types, out);
                    }
                }
                if let Some((binding, rest_span)) = rest {
                    let end = if items.is_empty() { at } else { self.child(cur, "$tail", rest_span) };
                    self.read(end);
                    out.push((binding.name.as_str(), end, binding.span));
                }
            }
            PatternKind::Or(alternatives) => self.bind_alternatives(alternatives, at, p.span, types, out),
            // The pattern's names and the name for the whole value, as the pattern writes them.
            PatternKind::As { pattern, name, name_span } => {
                self.read(at);
                let first = Pattern::name_comes_first(*name_span, pattern);
                if first {
                    out.push((name.as_str(), at, *name_span));
                }
                self.binds(pattern, at, types, out);
                if !first {
                    out.push((name.as_str(), at, *name_span));
                }
            }
        }
    }

    /// Names at the same read need no choice. For the other names, choose one binding tuple so all
    /// their reads share the alternative's tests and projections.
    fn bind_alternatives(
        &mut self,
        alternatives: &'a [Pattern],
        at: usize,
        span: Span,
        types: &NodeTypes,
        out: &mut Vec<Binding<'a>>,
    ) {
        let each: Vec<Vec<Binding<'a>>> = alternatives
            .iter()
            .map(|alt| {
                let mut bindings = Vec::new();
                self.binds(alt, at, types, &mut bindings);
                bindings
            })
            .collect();
        let Some((first, others)) = each.split_first() else { return };
        let mut fields = vec![Vec::new(); each.len()];
        let mut bindings = Vec::with_capacity(first.len());
        for &(name, read, name_span) in first {
            let other_reads = others.iter().map(|bindings| {
                bindings.iter().find(|(n, ..)| *n == name).map_or((at, name_span), |&(_, read, span)| (read, span))
            });
            let reads = std::iter::once((read, name_span)).chain(other_reads).collect::<Vec<_>>();
            let common = reads.iter().all(|&(other, _)| other == read);
            if !common {
                for (field, read) in fields.iter_mut().zip(reads) {
                    field.push(read);
                }
            }
            bindings.push((name, common.then_some(read), name_span));
        }
        let varying = fields[0].len();
        if varying == 0 {
            out.extend(first.iter().copied());
            return;
        }

        let mut cases = Vec::with_capacity(fields.len());
        for (i, (alt, fields)) in alternatives.iter().zip(fields).enumerate() {
            let mut tests = Vec::new();
            // The last alternative needs no test: these bindings open only after the pattern matched.
            if i + 1 < alternatives.len() {
                self.test(alt, at, types, &mut tests);
            }
            cases.push(BindingCase { tests, fields });
        }
        let selected = self.accesses.len();
        self.accesses.push(Access { source: AccessSource::Select(cases), span, uses: 0 });
        let mut spine = selected;
        let mut field = 0;
        for (name, common, name_span) in bindings {
            let read = match common {
                Some(read) => read,
                None if varying == 1 => {
                    self.read(selected);
                    selected
                }
                None => {
                    if field > 0 {
                        spine = self.child(spine, "$tail", name_span);
                    }
                    field += 1;
                    let head = self.child(spine, "$head", name_span);
                    self.read(head);
                    head
                }
            };
            out.push((name, read, name_span));
        }
    }

    /// A tuple's parts, read as far along its spine as the last part that binds a name.
    fn bind_parts(&mut self, parts: &'a [Pattern], at: usize, types: &NodeTypes, out: &mut Vec<Binding<'a>>) {
        let Some(last) = parts.iter().rposition(binds_any) else { return };
        let mut cur = at;
        for (i, part) in parts.iter().enumerate().take(last + 1) {
            if i > 0 {
                cur = self.child(cur, "$tail", part.span);
            }
            if binds_any(part) {
                let head = self.child(cur, "$head", part.span);
                self.binds(part, head, types, out);
            }
        }
    }
}

/// One link of a test or a body's bindings, folded into Core from the last.
enum Step {
    Let(NodeId, String, Core),
    /// A condition the rest needs, or needs false when the flag is set.
    Check(Core, bool, Span),
}

/// Core for a `Plan`'s reads, binding a read used twice to `$part{n}` the first time it is needed.
/// The binding is local to the chain it is made in, so an alternative's test starts from a copy.
struct Emit<'g, 'p, 't> {
    g: &'g mut Lower<'t>,
    spans: &'g mut Vec<(NodeId, Span)>,
    plan: &'p Plan<'p>,
    root: &'p str,
    bound: HashMap<usize, String>,
}

impl<'g, 'p, 't> Emit<'g, 'p, 't> {
    fn new(g: &'g mut Lower<'t>, spans: &'g mut Vec<(NodeId, Span)>, plan: &'p Plan<'p>, root: &'p str) -> Self {
        Emit { g, spans, plan, root, bound: HashMap::new() }
    }

    fn at(&mut self, span: Span) -> NodeId {
        let id = self.g.fresh();
        self.spans.push((id, span));
        id
    }

    fn var(&mut self, name: &str, span: Span) -> Core {
        var_at(self.g, name, span, self.spans)
    }

    fn call(&mut self, f: &str, arg: Core, span: Span) -> Core {
        let f = self.var(f, span);
        Core::Apply(self.at(span), Box::new(f), vec![arg])
    }

    /// The value read at `a`; the scrutinee's own `Var` takes `span`, the span of what reads it.
    /// Recursion follows the plan's reads back toward the scrutinee and stops at a bound read.
    fn read(&mut self, a: usize, span: Span, steps: &mut Vec<Step>) -> Core {
        if a == ROOT {
            return self.var(self.root, span);
        }
        let access = &self.plan.accesses[a];
        let (own, uses) = (access.span, access.uses);
        if let Some(name) = self.bound.get(&a).cloned() {
            return self.var(&name, own);
        }
        let value = self.access_value(access, steps);
        if uses < 2 {
            return value;
        }
        let id = self.at(own);
        let name = format!("$part{id}");
        steps.push(Step::Let(id, name.clone(), value));
        self.bound.insert(a, name.clone());
        self.var(&name, own)
    }

    /// The name the value read at `a` is bound to, binding it to `$part{n}` now if it is not yet.
    fn read_name(&mut self, a: usize, steps: &mut Vec<Step>) -> String {
        if a == ROOT {
            return self.root.to_string();
        }
        if let Some(name) = self.bound.get(&a) {
            return name.clone();
        }
        let access = &self.plan.accesses[a];
        let own = access.span;
        let value = self.access_value(access, steps);
        let id = self.at(own);
        let name = format!("$part{id}");
        steps.push(Step::Let(id, name.clone(), value));
        self.bound.insert(a, name.clone());
        name
    }

    fn access_value(&mut self, access: &Access<'_>, steps: &mut Vec<Step>) -> Core {
        match &access.source {
            AccessSource::Project { parent, op } => {
                let base = self.read(*parent, access.span, steps);
                self.call(op, base, access.span)
            }
            AccessSource::Select(cases) => self.select(cases, access.span),
        }
    }

    fn tests(&mut self, tests: &[Test<'_>], steps: &mut Vec<Step>) {
        for t in tests {
            match t {
                Test::Check(check, a, span) => {
                    let value = self.read(*a, *span, steps);
                    let (cond, negated) = match check {
                        Check::Empty => (self.call("$is_empty", value, *span), false),
                        Check::NonEmpty => (self.call("$is_empty", value, *span), true),
                        Check::True => (value, false),
                        Check::False => (value, true),
                        Check::Nat(side, n) => {
                            let k = Core::Nat(self.at(*span), *n);
                            (self.compare(side, [BinOp::Eq, BinOp::Le], value, k, *span), false)
                        }
                        Check::Int(side, n) => {
                            let k = Core::Int(self.at(*span), *n);
                            (self.compare(side, [BinOp::IEq, BinOp::ILe], value, k, *span), false)
                        }
                    };
                    steps.push(Step::Check(cond, negated, *span));
                }
                Test::Str(a, chars, span) => {
                    let mut cur = self.read_name(*a, steps);
                    let mut end = None;
                    for (i, (c, c_span)) in chars.iter().enumerate() {
                        let v = self.var(&cur, *c_span);
                        let empty = self.call("$is_empty", v, *c_span);
                        steps.push(Step::Check(empty, true, *c_span));
                        let v = self.var(&cur, *c_span);
                        let head = self.call("$head", v, *c_span);
                        let k = Core::Nat(self.at(*c_span), u64::from(*c));
                        let eq = Core::BinOp(self.at(*c_span), BinOp::Eq, Box::new(head), Box::new(k));
                        steps.push(Step::Check(eq, false, *c_span));
                        let v = self.var(&cur, *c_span);
                        let rest = self.call("$tail", v, *c_span);
                        if i + 1 == chars.len() {
                            end = Some(rest);
                        } else {
                            let id = self.at(*c_span);
                            let name = format!("$part{id}");
                            steps.push(Step::Let(id, name.clone(), rest));
                            cur = name;
                        }
                    }
                    let end = match end {
                        Some(rest) => rest,
                        None => self.var(&cur, *span),
                    };
                    let empty = self.call("$is_empty", end, *span);
                    steps.push(Step::Check(empty, false, *span));
                }
                Test::Any(alternatives, span) => {
                    let mut options = Vec::with_capacity(alternatives.len());
                    for alt in alternatives {
                        let saved = self.bound.clone();
                        let mut inner = Vec::new();
                        self.tests(alt, &mut inner);
                        options.push(self.fold_test(inner, None, *span));
                        self.bound = saved;
                    }
                    let mut acc = options.pop().unwrap_or_else(|| Core::Bool(self.at(*span), true));
                    while let Some(option) = options.pop() {
                        let yes = Core::Bool(self.at(*span), true);
                        acc = Core::If(self.at(*span), Box::new(option), Box::new(yes), Box::new(acc));
                    }
                    steps.push(Step::Check(acc, false, *span));
                }
            }
        }
    }

    /// Whether `value` is on `side` of the literal `k`, by one of its type's `==` and `<=`.
    fn compare(&mut self, side: &Side, [eq, le]: [BinOp; 2], value: Core, k: Core, span: Span) -> Core {
        let (op, l, r) = match side {
            Side::Is => (eq, value, k),
            Side::Low => (le, k, value),
            Side::High => (le, value, k),
        };
        Core::BinOp(self.at(span), op, Box::new(l), Box::new(r))
    }

    /// A `let` per name, in the order the pattern writes them.
    fn binds(&mut self, binds: &[Binding<'_>], steps: &mut Vec<Step>) {
        for (name, read, span) in binds {
            let value = self.read(*read, *span, steps);
            let id = self.at(*span);
            steps.push(Step::Let(id, (*name).to_string(), value));
        }
    }

    fn select(&mut self, cases: &[BindingCase<'_>], span: Span) -> Core {
        let Some((last, earlier)) = cases.split_last() else { return self.var("$error", span) };
        let mut acc = self.binding_values(&last.fields, span);
        for case in earlier.iter().rev() {
            let saved = self.bound.clone();
            let mut steps = Vec::new();
            self.tests(&case.tests, &mut steps);
            let test = self.fold_test(steps, None, span);
            self.bound = saved;
            let values = self.binding_values(&case.fields, span);
            acc = Core::If(self.at(span), Box::new(test), Box::new(values), Box::new(acc));
        }
        acc
    }

    fn binding_values(&mut self, fields: &[(usize, Span)], span: Span) -> Core {
        let saved = self.bound.clone();
        let mut steps = Vec::new();
        let result = if let [(read, at)] = fields {
            // A single varying binding needs no tuple.
            self.read(*read, *at, &mut steps)
        } else {
            let values: Vec<_> = fields.iter().map(|&(read, at)| (self.read(read, at, &mut steps), at)).collect();
            let mut tuple = self.var("$nil", span);
            for (value, at) in values.into_iter().rev() {
                let cons = self.var("$cons", at);
                tuple = Core::Apply(self.at(at), Box::new(cons), vec![value, tuple]);
            }
            tuple
        };
        self.bound = saved;
        self.fold(steps, result)
    }

    /// `steps` around `last`: each `let` binds over the rest, and each check guards it, `false` when it
    /// fails.
    fn fold(&mut self, steps: Vec<Step>, last: Core) -> Core {
        let mut acc = last;
        for step in steps.into_iter().rev() {
            acc = match step {
                Step::Let(id, name, value) => {
                    Core::Let { id, name, mutable: false, value: Box::new(value), body: Box::new(acc) }
                }
                Step::Check(cond, negated, span) => {
                    let no = Core::Bool(self.at(span), false);
                    let id = self.at(span);
                    if negated {
                        Core::If(id, Box::new(cond), Box::new(no), Box::new(acc))
                    } else {
                        Core::If(id, Box::new(cond), Box::new(acc), Box::new(no))
                    }
                }
            };
        }
        acc
    }

    /// A test's steps as one `Bool`, ending in `last` (a guard) when there is one. Without, a final check
    /// is the value itself, negated by an `if` when it must fail, and no steps at all are `true` at `span`.
    fn fold_test(&mut self, mut steps: Vec<Step>, last: Option<Core>, span: Span) -> Core {
        if let Some(last) = last {
            return self.fold(steps, last);
        }
        let last = match steps.pop() {
            None => Core::Bool(self.at(span), true),
            Some(Step::Check(cond, false, _)) => cond,
            Some(Step::Check(cond, true, at)) => {
                let no = Core::Bool(self.at(at), false);
                let yes = Core::Bool(self.at(at), true);
                Core::If(self.at(at), Box::new(cond), Box::new(no), Box::new(yes))
            }
            Some(step @ Step::Let(..)) => {
                steps.push(step);
                Core::Bool(self.at(span), true)
            }
        };
        self.fold(steps, last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::NodeId;
    use crate::tm::test_fixtures::core_of;

    thread_local! {
        /// How many expressions `ctl_table` has worked out on this thread.
        pub(super) static CTL_NODES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// The expressions `ctl_table` works out while desugaring `src`, on a thread with room for a deep tree.
    fn ctl_nodes_for(src: String) -> usize {
        std::thread::Builder::new()
            .stack_size(256 * 1024 * 1024)
            .spawn(move || {
                let program = crate::parser::parse(&src).0.expect("parses");
                CTL_NODES.with(|n| n.set(0));
                let _ = desugar(&program);
                CTL_NODES.with(std::cell::Cell::get)
            })
            .expect("spawns")
            .join()
            .expect("desugars")
    }

    /// `needs_ctl` over a method chain with a `return` in its innermost receiver works out each expression
    /// once, so twice the links cost about twice the work. Copying each level's receiver, or walking it
    /// again at each level, makes it about four times.
    #[test]
    fn a_chain_over_an_exit_is_worked_out_in_proportion_to_its_length() {
        let chain = |n: usize| {
            format!(
                "fn m(a: Nat) -> Nat {{ a }} fn f(c: Bool) -> Nat {{ (if c {{ return 0 }} else {{ 1 }}){} }} f(true)",
                ".m()".repeat(n)
            )
        };
        let (short, long) = (ctl_nodes_for(chain(700)), ctl_nodes_for(chain(1400)));
        assert!(long < 3 * short, "700 links: {short} expressions worked out, 1,400 links: {long}");
    }

    /// The `Le`s and `ILe`s in `src`'s lowering, each with the literal it compares with.
    fn range_ends(src: &str) -> Vec<(BinOp, i128)> {
        let core = core_of(src);
        let mut ends = Vec::new();
        let mut work = vec![&core];
        while let Some(node) = work.pop() {
            if let Core::BinOp(_, op @ (BinOp::Le | BinOp::ILe), l, r) = node {
                for side in [l, r] {
                    match **side {
                        Core::Nat(_, n) => ends.push((*op, i128::from(n))),
                        Core::Int(_, n) => ends.push((*op, i128::from(n))),
                        _ => {}
                    }
                }
            }
            node.for_each_child(&mut |child| work.push(child));
        }
        ends.sort_unstable_by_key(|&(_, n)| n);
        ends
    }

    /// An end that every value of the range's type is on the right side of makes no comparison: λ refuses
    /// a literal that large, and the unary machine overflows on it. The `_` keeps the range from being an
    /// exhaustive match's last arm, which is tested by nothing.
    #[test]
    fn an_end_the_type_guarantees_is_not_compared() {
        let ends = |ty: &str, range: &str| {
            range_ends(&format!("fn f(x: {ty}) {{ match x {{ {range} if x == x => 1, _ => 2 }} }} 0"))
        };
        assert_eq!(ends("Nat", "0..=9"), [(BinOp::Le, 9)]);
        assert_eq!(ends("Nat", "10..=18446744073709551615"), [(BinOp::Le, 10)]);
        assert_eq!(ends("Nat", "0..=18446744073709551615"), []);
        assert_eq!(ends("Nat", "10..20"), [(BinOp::Le, 10), (BinOp::Le, 19)]);
        assert_eq!(ends("Int", "0..=9"), [(BinOp::ILe, 0), (BinOp::ILe, 9)]);
        assert_eq!(ends("Int", "-9223372036854775808..=-1"), [(BinOp::ILe, -1)]);
        assert_eq!(ends("Int", "1..=9223372036854775807"), [(BinOp::ILe, 1)]);
        assert_eq!(ends("Int", "-9223372036854775808..=9223372036854775807"), []);
        assert_eq!(ends("Char", "'\\0'..='z'"), [(BinOp::Le, 122)]);
        assert_eq!(ends("Char", "'a'..'z'"), [(BinOp::Le, 97), (BinOp::Le, 121)]);
    }

    /// A range that tests nothing is read by nothing: the part beside it decides, as after a `_`.
    #[test]
    fn a_range_of_every_value_lowers_as_a_blank_does() {
        let lowered = |p: &str| {
            core_of(&format!("fn f(t: (Nat, Bool)) {{ match t {{ ({p}, true) => 1, _ => 2 }} }} f((3, true))"))
        };
        assert_eq!(format!("{:?}", lowered("0..=18446744073709551615")), format!("{:?}", lowered("_")));
    }

    /// The same for a nest of blocks, each a `let` whose value is the next block, around a `return`.
    #[test]
    fn a_nest_of_blocks_over_an_exit_is_worked_out_in_proportion_to_its_depth() {
        let nest = |n: usize| {
            let mut s = String::from("if c { return 0 } else { 1 }");
            for _ in 0..n {
                s = format!("{{ let v = {s}; v }}");
            }
            format!("fn f(c: Bool) -> Nat {{ {s} }} f(true)")
        };
        let (shallow, deep) = (ctl_nodes_for(nest(70)), ctl_nodes_for(nest(140)));
        assert!(deep < 3 * shallow, "70 levels: {shallow} expressions worked out, 140 levels: {deep}");
    }

    /// `n` links of `.m()` on a receiver that may `return`, as the body of a closure that an argument holds
    /// after the call's own exit (`after`) or before it. Either way lowering copies the closure, so what it
    /// works out about the copy must cost no more than what it works out about the program.
    fn closure_call(n: usize, after: bool) -> String {
        let closure = format!("|x: Nat| (if x == 0 {{ return 0 }} else {{ 1 }}){}", ".m()".repeat(n));
        let (h, args) = if after {
            ("fn h(a: Nat, g: fn(Nat) -> Nat) -> Nat { g(a) }", format!("if c {{ return 0 }} else {{ 1 }}, {closure}"))
        } else {
            ("fn h(g: fn(Nat) -> Nat, a: Nat) -> Nat { g(a) }", format!("{closure}, if c {{ return 0 }} else {{ 1 }}"))
        };
        format!("fn m(a: Nat) -> Nat {{ a }} {h} fn f(c: Bool) -> Nat {{ h({args}) }} f(false)")
    }

    #[test]
    fn a_chain_in_a_closure_after_an_exit_is_worked_out_in_proportion_to_its_length() {
        let (short, long) = (ctl_nodes_for(closure_call(700, true)), ctl_nodes_for(closure_call(1400, true)));
        assert!(long < 3 * short, "700 links: {short} expressions worked out, 1,400 links: {long}");
    }

    #[test]
    fn a_chain_in_a_closure_before_an_exit_is_worked_out_in_proportion_to_its_length() {
        let (short, long) = (ctl_nodes_for(closure_call(700, false)), ctl_nodes_for(closure_call(1400, false)));
        assert!(long < 3 * short, "700 links: {short} expressions worked out, 1,400 links: {long}");
    }

    #[test]
    fn a_private_library_helper_cannot_capture_generated_equality() {
        use crate::library::{File, Kind};
        use crate::value::Value;

        let file = File::read(
            "// An endpoint for this test.\nfn eq0() { 0 }\n\
             // A range with one item.\nfn range_int(a: Int, b: Int) { [a + eq0()] }\n",
            Kind::DesugarOnly,
        )
        .unwrap();
        let library = Library::build(vec![file]).unwrap();
        let program = crate::parser::parse("(0..1) == [0]").0.unwrap();
        let (types, defs) = node_types_and_defs(&program);
        let mut g = Lower::new(&program, &types, &defs);
        let mut spans = Vec::new();
        let core = lower_block_at(&mut g, &program.block, &mut spans);
        let core = include_library(&mut g, core, &spans, &library);
        let core = lower_typed_eq(&mut g, core, &mut spans);

        assert_eq!(crate::interp::eval(&core).unwrap(), Value::Bool(true));
    }

    /// Count nodes of a shape matching `pred` in the tree.
    fn count(node: &Core, pred: &dyn Fn(&Core) -> bool) -> usize {
        let here = usize::from(pred(node));
        let kids: usize = children(node).iter().map(|c| count(c, pred)).sum();
        here + kids
    }

    /// Every `Core` variant's children, mirroring `core.rs::take_core_children` (the authority).
    /// Deliberately EXHAUSTIVE — no catch-all arm — so a new `Core` variant is a compile error here,
    /// not a silently childless node that makes `count`/`collect_ids`/`contains_group` under-report.
    fn children(node: &Core) -> Vec<&Core> {
        match node {
            Core::BinOp(_, _, a, b) | Core::Seq(_, a, b) => vec![a, b],
            Core::If(_, a, b, c) => vec![a, b, c],
            Core::Lambda(_, _, b) => vec![b],
            Core::Apply(_, f, args) => {
                let mut v = vec![f.as_ref()];
                v.extend(args.iter());
                v
            }
            Core::Let { value, body, .. } | Core::LetRec { value, body, .. } => vec![value, body],
            Core::LetRecGroup(_, bindings, body) => {
                let mut v: Vec<&Core> = bindings.iter().map(|(_, value)| value).collect();
                v.push(body);
                v
            }
            Core::Assign(_, _, v) | Core::Demand(_, _, v) => vec![v],
            Core::While(_, cond, body) => vec![cond, body],
            // Truly childless leaves.
            Core::Nat(..) | Core::Int(..) | Core::Bool(..) | Core::Unit(..) | Core::Var(..) | Core::Fail(..) => vec![],
        }
    }

    /// Does the tree contain a `LetRecGroup` anywhere? ITERATIVE (a worklist, never recursion):
    /// `Core` spines reach tens of thousands of nodes deep, and a recursive walk would abort the
    /// test process with an uncatchable stack overflow on one.
    fn contains_group(root: &Core) -> bool {
        let mut work: Vec<&Core> = vec![root];
        while let Some(node) = work.pop() {
            if matches!(node, Core::LetRecGroup(..)) {
                return true;
            }
            work.extend(children(node));
        }
        false
    }

    #[test]
    fn method_chain_desugars_to_nested_applies() {
        // xs.map(f) -> map(xs, f)
        let c = core_of("fn map(xs, f) { xs } fn f(x) { x } map(nil, f).map(f)");
        // The tail `map(nil, f).map(f)` becomes map(map(nil, f), f): two Applies of `map`.
        let applies_of_map = count(
            &c,
            &|n| matches!(n, Core::Apply(_, callee, _) if matches!(callee.as_ref(), Core::Var(_, name) if name == "map")),
        );
        assert_eq!(applies_of_map, 2);
    }

    /// A list or string literal is `$cons` cells ending in `$nil`, so a program's own `cons` or `nil` cannot
    /// capture it: no bare `cons` or `nil` is left.
    #[test]
    fn list_and_string_literals_desugar_to_dollar_cons_and_nil() {
        for (src, cells) in [("[1, 2]", 2), ("\"ab\"", 2), ("let nil = 3; fn cons(a, b) { b } [[1], []]", 2)] {
            let c = core_of(src);
            let calls_to = |want: &str| {
                count(&c, &|n| matches!(n, Core::Apply(_, f, _) if matches!(f.as_ref(), Core::Var(_, v) if v == want)))
            };
            let vars = |want: &str| count(&c, &|n| matches!(n, Core::Var(_, v) if v == want));
            let ends = if src.contains("[]") { 3 } else { 1 };
            let nested = if src.contains("[[1]") { 1 } else { 0 };
            assert_eq!(calls_to("$cons"), cells + nested, "{src}");
            assert_eq!(vars("$nil"), ends, "{src}");
            assert_eq!((calls_to("cons"), vars("nil")), (0, 0), "a bare `cons` or `nil` is left in {src}");
        }
    }

    #[test]
    fn fn_becomes_letrec_and_let_becomes_let() {
        let c = core_of("fn f(x) { x } let y = 1; f(y)");
        assert!(matches!(&c, Core::LetRec { name, .. } if name == "f"));
        if let Core::LetRec { body, .. } = &c {
            assert!(matches!(body.as_ref(), Core::Let { name, .. } if name == "y"));
        }
    }

    #[test]
    fn node_ids_are_unique() {
        for src in [
            "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(3)",
            "[[1], [], [2, 3]] == [[1], [], [2, 3]]",
            "\"a\" + \"b\" < \"c\" + \"d\" && \"e\" >= \"f\"",
            "struct S { t: String } let mut s = S { t: \"\" }; s.t += \"x\"; let mut u = \"\"; u += s.t; u.len()",
            "struct T { v: Nat, kids: List<T> } enum Shape { Circle(Nat), Rect(Nat, Nat), Dot } \
             let t = T { v: 1, kids: [] }; [t == t, [Shape::Dot] != [Shape::Rect(1, 2)]]",
        ] {
            let c = core_of(src);
            let mut ids = Vec::new();
            collect_ids(&c, &mut ids);
            let mut sorted = ids.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(ids.len(), sorted.len(), "duplicate NodeIds found in {src}");
        }
    }

    #[test]
    fn expr_statement_lowers_to_seq_with_unique_ids() {
        // `f(1);` is a non-tail expression statement -> Seq(apply f, tail).
        let c = core_of("fn f(x) { x } f(1); f(2)");
        // The LetRec body is a Seq: first the discarded `f(1)`, then the tail `f(2)`.
        if let Core::LetRec { body, .. } = &c {
            assert!(matches!(body.as_ref(), Core::Seq(..)), "expected Seq body, got {:?}", body);
        } else {
            panic!("expected LetRec at the root, got {c:?}");
        }
        // NodeIds remain unique through the Seq path.
        let mut ids = Vec::new();
        collect_ids(&c, &mut ids);
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(ids.len(), sorted.len(), "duplicate NodeIds found");
    }

    fn collect_ids(node: &Core, out: &mut Vec<NodeId>) {
        out.push(node.id());
        for c in children(node) {
            collect_ids(c, out);
        }
    }

    #[test]
    fn mutual_recursion_runs_end_to_end() {
        let src = "fn is_even(n){ if n == 0 { true } else { is_odd(n - 1) } } \
                   fn is_odd(n){ if n == 0 { false } else { is_even(n - 1) } } is_even(10)";
        assert_eq!(crate::run(src).unwrap(), crate::value::Value::Bool(true));
    }

    #[test]
    fn a_forward_reference_without_a_cycle_runs() {
        // No cycle — but `a` still needs to see `b`, which is defined after it.
        assert_eq!(crate::run("fn a(n){ b(n) + 1 } fn b(n){ n * 2 } a(3)").unwrap(), crate::value::Value::Int(7));
    }

    #[test]
    fn a_three_member_cycle_runs() {
        // n = 2 can pass while an n-ary bug lurks; pin n = 3.
        let src = "fn f(n){ if n == 0 { 0 } else { g(n - 1) } } \
                   fn g(n){ if n == 0 { 1 } else { h(n - 1) } } \
                   fn h(n){ if n == 0 { 2 } else { f(n - 1) } } f(7)";
        assert_eq!(crate::run(src).unwrap(), crate::value::Value::Int(1));
    }

    #[test]
    fn an_independent_fn_still_lowers_as_a_plain_letrec() {
        // A non-mutual `fn` must NOT become a group.
        let core = desugar(&crate::parser::parse("fn f(n){ n + 1 } f(2)").0.unwrap());
        assert!(!contains_group(&core), "a singleton must stay a LetRec, or every step golden moves");
    }

    #[test]
    fn a_mutual_pair_lowers_to_one_group_holding_both_names() {
        // The other side: a genuine cycle DOES become one `LetRecGroup`, with its members in source
        // order — not two nested `LetRec`s (which could never see each other).
        let c = core_of(
            "fn is_even(n){ if n == 0 { true } else { is_odd(n - 1) } } \
                      fn is_odd(n){ if n == 0 { false } else { is_even(n - 1) } } is_even(10)",
        );
        let Core::LetRecGroup(_, bindings, _) = &c else {
            panic!("expected a LetRecGroup at the root, got {c:?}");
        };
        let names: Vec<&str> = bindings.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["is_even", "is_odd"]);
        assert!(bindings.iter().all(|(_, v)| matches!(v, Core::Lambda(..))), "every value must be a Lambda");
    }

    #[test]
    fn a_run_ends_at_a_non_fn_statement() {
        // Grouping spans one MAXIMAL run of adjacent `fn`s — the same bound `typeck::infer_fn_run`
        // enforces. A `let` between them splits the run, so `a` cannot see `b` and the program is
        // still rejected (statically, by the typechecker) rather than silently grouped.
        assert!(crate::run("fn a(n){ b(n) } let k = 1; fn b(n){ n } a(3)").is_err());
        // Split by a `let`, each run lowers on its own — and each is a singleton, so no group.
        let c = core_of("fn a(x){ x } let k = 1; fn b(y){ a(y) + k } b(2)");
        assert!(!contains_group(&c));
    }

    #[test]
    fn a_duplicate_fn_name_keeps_the_later_definition_innermost() {
        // `typeck` REJECTS two members of one run sharing a name (see `infer_fn_run`), so no
        // program reaching the compiler from source can hit this. `desugar` is `pub` and runs on a
        // raw AST though, so it must still not scramble the shape — which is what `fn_run_dependencies`'
        // own-name check buys, and this test is its guard. Asserted structurally, since `crate::run`
        // does not get this far.
        //
        // Source order must survive: the FIRST definition outermost, the SECOND innermost, so a
        // reader (and any consumer that resolves names the way `TyEnv::lookup` does, last-wins)
        // still finds the second. Reading the first definition's self-call as a reference to the
        // second turns a dropped self-edge into a cross-edge and inverts exactly that.
        let c = core_of("fn a(n){ if n == 0 { 99 } else { a(n - 1) } } fn a(n){ n + 1 } a(3)");
        let Core::LetRec { name: outer, value: outer_value, body, .. } = &c else {
            panic!("expected a LetRec at the root, got {c:?}");
        };
        assert_eq!(outer, "a");
        assert!(
            matches!(outer_value.as_ref(), Core::Lambda(_, _, b) if matches!(b.as_ref(), Core::If(..))),
            "the OUTER binding must be the FIRST definition (the one whose body is the `if`)"
        );
        let Core::LetRec { name: inner, value: inner_value, .. } = body.as_ref() else {
            panic!("expected a second LetRec, got {body:?}");
        };
        assert_eq!(inner, "a");
        assert!(
            matches!(inner_value.as_ref(), Core::Lambda(_, _, b) if matches!(b.as_ref(), Core::BinOp(..))),
            "the INNER binding must be the SECOND definition (`n + 1`), the one a last-wins lookup finds"
        );
        // A self-call must never pull a same-named sibling into the same component.
        assert!(!contains_group(&core_of("fn a(x){ a(x) } fn a(x){ x } a(1)")));
        assert!(!contains_group(&core_of("fn a(x){ a(x) } fn a(x){ x } fn b(x){ a(x) } b(1)")));
    }

    #[test]
    fn a_member_name_wins_over_an_enclosing_binding_of_the_same_name() {
        // A run's members are hoisted above each other, so a name bound BOTH by an enclosing binding and
        // by a later member of the run resolves, inside the run, to the run's `fn`.
        //
        // `typeck::infer_fn_run` already binds the whole run before checking any body: the typechecker
        // checks `g(x)` against the run's `g`, so desugar binding it to the enclosing `g` would mean a
        // program typechecked against one binding and run against another. Rust's own block-scoped `fn`
        // items hoist the same way.
        assert_eq!(
            crate::run("let g = |x| x * 10; fn f(x){ g(x) } fn g(y){ y } f(3)").unwrap(),
            crate::value::Value::Int(3),
            "an enclosing `let` of the same name must lose to the run's `fn`"
        );
        assert_eq!(
            crate::run("fn g(x){ x * 10 } let sep = 0; fn f(x){ g(x) + sep } fn g(y){ y } f(3)").unwrap(),
            crate::value::Value::Int(3),
            "a same-named `fn` from a PREVIOUS run must lose to this run's `fn`"
        );
        assert_eq!(
            crate::run("fn outer(g){ fn f(x){ g(x) } fn g(y){ y } f(3) } outer(|x| x * 10)").unwrap(),
            crate::value::Value::Int(3),
            "an enclosing PARAMETER must lose to the nested run's `fn`"
        );
    }

    #[test]
    fn a_shadowed_member_name_is_not_a_dependency() {
        // `f` mentions `g`, but as its own local — the later `fn g` is NOT a dependency, so the two
        // stay independent singletons and lower exactly as they would without grouping.
        let c = core_of("fn f(x){ let g = 1; g + x } fn g(y){ y } f(1)");
        assert!(!contains_group(&c), "a shadowed name must not create an edge");
        assert!(matches!(&c, Core::LetRec { name, .. } if name == "f"), "source order must be preserved: {c:?}");
    }

    #[test]
    fn a_member_name_shadowed_by_a_tuple_pattern_is_not_a_dependency() {
        // As above, through a pattern, and by a name that is not its first: each name shadows the later `fn g`.
        let c = core_of("fn f(x){ let (h, g) = (1, 2); g + h + x } fn g(y){ y } f(1)");
        assert!(!contains_group(&c), "a shadowed name must not create an edge");
        assert!(matches!(&c, Core::LetRec { name, .. } if name == "f"), "source order must be preserved: {c:?}");
    }

    #[test]
    fn a_long_fn_chain_groups_without_stack_overflow() {
        // The SCC pass is iterative, so a `fn` run whose dependency chain is thousands deep — the
        // worst case for a recursive Tarjan, which would recurse once per link and abort the process
        // with an uncatchable stack overflow — must still desugar. Each link is its own component,
        // so the result is a chain of plain `LetRec`s with the LAST `fn` outermost (callees first).
        const N: usize = 5_000;
        let mut src = String::new();
        for i in 0..N {
            if i + 1 == N {
                src.push_str(&format!("fn f{i}(n){{ n }} "));
            } else {
                src.push_str(&format!("fn f{i}(n){{ f{}(n) }} ", i + 1));
            }
        }
        src.push_str("f0(1)");
        let c = core_of(&src);
        assert!(!contains_group(&c), "a chain has no cycle, so every component is a singleton");
        assert!(
            matches!(&c, Core::LetRec { name, .. } if *name == format!("f{}", N - 1)),
            "the callee-most `fn` must be outermost"
        );
    }

    /// Cross-check the hand-written iterative Tarjan against the DEFINITION of an SCC, on a few
    /// thousand small random graphs: `u` and `v` share a component iff each reaches the other. Also
    /// checks the two properties `lower_fn_run_at` relies on — every node appears exactly once, and the
    /// components come out callees-first (a component is emitted before any component with an edge
    /// into it). A hand-rolled Tarjan is easy to get subtly wrong; this is the guard.
    #[test]
    fn strongly_connected_matches_the_definition_and_is_callees_first() {
        // A deterministic LCG, so a failure is reproducible without a proptest dependency.
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        for _ in 0..3_000 {
            let n = next() % 8;
            let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
            for edges in adj.iter_mut() {
                for v in 0..n {
                    // ~30% edge density, self-edges included.
                    if next() % 10 < 3 {
                        edges.push(v);
                    }
                }
            }
            // Brute-force reachability (transitive closure of the edge relation).
            let mut reach = vec![vec![false; n]; n];
            for (u, edges) in adj.iter().enumerate() {
                for v in edges {
                    reach[u][*v] = true;
                }
            }
            for k in 0..n {
                for i in 0..n {
                    for j in 0..n {
                        if reach[i][k] && reach[k][j] {
                            reach[i][j] = true;
                        }
                    }
                }
            }
            let comps = strongly_connected(&adj);
            // 1. A partition: every node exactly once.
            let mut seen: Vec<usize> = comps.iter().flatten().copied().collect();
            seen.sort_unstable();
            assert_eq!(seen, (0..n).collect::<Vec<_>>(), "components must partition the nodes: {adj:?}");
            // 2. Exactly the mutual-reachability classes.
            let mut comp_of = vec![usize::MAX; n];
            for (ci, comp) in comps.iter().enumerate() {
                for v in comp {
                    comp_of[*v] = ci;
                }
            }
            for u in 0..n {
                for v in 0..n {
                    let mutual = u == v || (reach[u][v] && reach[v][u]);
                    assert_eq!(mutual, comp_of[u] == comp_of[v], "u={u} v={v} in {adj:?} -> {comps:?}");
                }
            }
            // 3. Callees first: an edge u -> v puts v's component no later than u's.
            for (u, edges) in adj.iter().enumerate() {
                for v in edges {
                    assert!(comp_of[*v] <= comp_of[u], "edge {u}->{v} is out of order in {adj:?} -> {comps:?}");
                }
            }
        }
    }

    #[test]
    fn an_edgeless_run_keeps_source_order() {
        // With no dependencies at all, the components are singletons in source order. This is the
        // shape `fn_run_dependencies` actually hands over for a run of independent `fn`s — it strips
        // self-edges, so its graphs are genuinely edgeless, not self-looping.
        assert_eq!(strongly_connected(&vec![Vec::new(); 4]), vec![vec![0], vec![1], vec![2], vec![3]]);
        // Self-loops must not change that (they cannot reach `strongly_connected` from
        // `fn_run_dependencies`, but a self-loop is still a legitimate SCC input and must stay a singleton).
        let with_self_loops: Vec<Vec<usize>> = vec![Vec::new(), vec![1], Vec::new(), vec![3]];
        assert_eq!(strongly_connected(&with_self_loops), vec![vec![0], vec![1], vec![2], vec![3]]);
    }

    #[test]
    fn long_statement_sequence_desugars_without_stack_overflow() {
        // `lower_stmts_at` is iterative, so a statement count well above what per-statement recursion could
        // survive must still desugar cleanly into a deeply right-nested Seq chain with unique NodeIds.
        let stmts: Vec<String> = (0..20_000).map(|i| format!("{i};")).collect();
        let src = stmts.join("");
        let c = core_of(&src);
        assert!(matches!(&c, Core::Seq(..)), "expected a Seq chain, got {c:?}");
        let mut ids = Vec::new();
        collect_ids(&c, &mut ids);
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(ids.len(), sorted.len(), "duplicate NodeIds found");
    }

    #[test]
    fn an_error_expression_lowers_to_a_fault_rather_than_a_panic() {
        use crate::ast::{Block, Expr, Program};
        use crate::interp;
        // The arm must produce something EVALUABLE that fails loudly. Both halves matter: a panic
        // would abort the process, and `Core::Unit` would make an unparsed expression evaluate
        // successfully to a value.
        let program = Program {
            block: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::Error { span: Span::new(0, 3) })),
                span: Span::new(0, 3),
            },
            language: crate::language::Language::Redextape,
            curried: false,
        };
        let core = desugar(&program);
        let err = interp::eval(&core).expect_err("an error node must not evaluate to a value");
        assert!(format!("{err:?}").contains("$error"), "the fault should name the node: {err:?}");
    }

    /// What `src` evaluates to through the reference interpreter. The oracles show that the backends
    /// agree with each other; this is what shows that the desugar of `else if`, `&&`, `||` and `!`
    /// computes the right answer in the first place.
    fn value_of(src: &str) -> crate::value::Value {
        crate::run(src).unwrap_or_else(|e| panic!("{src}: {e:?}"))
    }

    fn bool_of(src: &str) -> bool {
        match value_of(src) {
            crate::value::Value::Bool(b) => b,
            other => panic!("{src}: expected a Bool, got {other:?}"),
        }
    }

    #[test]
    fn an_else_if_chain_takes_the_first_branch_whose_condition_holds() {
        let src = "fn sign(n) { if n > 5 { 2 } else if n > 0 { 1 } else { 0 } } sign(0) + sign(3) * 3 + sign(9) * 9";
        assert_eq!(value_of(src), crate::value::Value::Int(21));
    }

    #[test]
    fn logical_and_answers_its_truth_table() {
        for (src, want) in
            [("true && true", true), ("true && false", false), ("false && true", false), ("false && false", false)]
        {
            assert_eq!(bool_of(src), want, "{src}");
        }
    }

    #[test]
    fn logical_or_answers_its_truth_table() {
        for (src, want) in
            [("true || true", true), ("true || false", true), ("false || true", true), ("false || false", false)]
        {
            assert_eq!(bool_of(src), want, "{src}");
        }
    }

    #[test]
    fn bang_answers_its_truth_table() {
        assert!(!bool_of("!true"));
        assert!(bool_of("!false"));
        assert!(bool_of("!!true"));
    }

    #[test]
    fn the_operators_combine_by_their_precedence() {
        assert!(bool_of("let a = 3; a > 1 && a < 5 || a == 9"));
        assert!(bool_of("!(1 > 2) && !false"));
        assert!(!bool_of("let a = 7; a > 1 && a < 5 || a == 9"));
    }

    #[test]
    fn logical_and_skips_its_right_side_when_the_left_is_false() {
        assert!(!bool_of("false && head(nil) > 0"));
    }

    #[test]
    fn logical_or_skips_its_right_side_when_the_left_is_true() {
        assert!(bool_of("true || head(nil) > 0"));
    }

    #[test]
    fn short_circuit_is_what_ends_a_mutual_recursion() {
        // Without short-circuit, `ev(0)` calls `od(0 - 1)`, then `ev` again, and never returns.
        assert!(bool_of("fn ev(n) { n == 0 || od(n - 1) } fn od(n) { n != 0 && ev(n - 1) } ev(4)"));
    }

    #[test]
    fn a_bang_on_a_call_keeps_the_mutual_recursion_it_hides() {
        // `free_member_refs` has to walk through `!` to see that `a` and `b` call each other.
        let src =
            "fn a(n) { if n == 0 { true } else { !b(n - 1) } } fn b(n) { if n == 0 { true } else { !a(n - 1) } } a(3)";
        assert!(!bool_of(src));
    }

    #[test]
    fn a_closure_with_no_parameters_runs() {
        assert_eq!(value_of("let f = || 2; f()"), crate::value::Value::Int(2));
        assert_eq!(value_of("(|| 1)()"), crate::value::Value::Int(1));
    }

    /// A call in a `for` loop's bound is a reference like any other: `f` calls `g` from its range
    /// and `g` calls `f`, so the two are one cycle and one group. Missing the bound would nest them
    /// as two `LetRec`s, and `f` could not reach `g`.
    #[test]
    fn a_call_in_a_loops_start_joins_the_callers_group() {
        let src = "fn f(n) { for i in g(n)..3 { } 0 } fn g(n) { if n == 0 { 0 } else { f(n - 1) } } g(2)";
        assert!(contains_group(&core_of(src)), "{:?}", core_of(src));
    }

    #[test]
    fn a_call_in_a_loops_end_joins_the_callers_group() {
        let src = "fn f(n) { for i in 0..g(n) { } 0 } fn g(n) { if n == 0 { 0 } else { f(n - 1) } } g(2)";
        assert!(contains_group(&core_of(src)), "{:?}", core_of(src));
    }

    /// A `for` loop variable shadows a sibling `fn` of the same name in the loop's body, as a
    /// lambda's parameter does. `f`'s `g` is its loop variable, so `f` does not call `g`, the two
    /// are no cycle, and no group forms. Counting that `g` as a reference to the `fn` would put
    /// `f` and `g` in one `LetRecGroup`.
    #[test]
    fn a_loop_variable_shadows_a_sibling_fn_in_its_body() {
        let src = "fn f(n) { let mut s = 0; for g in 0..n { s = s + g; } s } fn g(n) { f(n) } g(3)";
        assert!(!contains_group(&core_of(src)), "{:?}", core_of(src));
        assert!(matches!(crate::run(src), Ok(crate::value::Value::Int(3))), "{:?}", crate::run(src));
    }

    /// A list loop's variable shadows a sibling `fn` of the same name in the loop's body, as a range
    /// loop's does: `f`'s `g` is its loop variable, so `f` and `g` are no cycle and no group forms.
    #[test]
    fn a_list_loop_variable_shadows_a_sibling_fn_in_its_body() {
        let src = "fn f(xs) { let mut s = 0; for g in xs { s += g; } s } fn g(n) { f([n]) } g(3)";
        assert!(!contains_group(&core_of(src)), "{:?}", core_of(src));
        assert!(matches!(crate::run(src), Ok(crate::value::Value::Int(3))), "{:?}", crate::run(src));
    }

    /// The list is in the statement's own scope, so a call in it is a reference the `fn` depends on.
    #[test]
    fn a_call_in_a_list_loops_head_joins_the_callers_group() {
        let src = "fn f(n) { for g in g(n) { } [] } fn g(n) { if n == 0 { [] } else { f(n - 1) } } g(2)";
        assert!(contains_group(&core_of(src)), "{:?}", core_of(src));
    }

    #[test]
    fn a_shadowed_match_arm_does_not_emit_a_recursive_group() {
        for arm in ["false => g(x)", "false if g(x) == 1 => x"] {
            let src =
                format!("fn f(x: Nat) -> Nat {{ match true {{ _ => x, {arm} }} }} fn g(x: Nat) -> Nat {{ f(x) }} g(1)");
            assert!(!contains_group(&core_of(&src)), "{src}");
        }
    }

    /// A pattern of `n` names steps `$tail` once between each name and the next, so it costs `n - 1`
    /// `$tail` calls in all. Taking `k` of them for name `k` would cost `n(n - 1)/2`, which
    /// grows with the square of the pattern's length.
    #[test]
    fn a_tuple_pattern_steps_its_tail_once_per_name() {
        let n = 60;
        let parts = (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
        let names = (0..n).map(|i| format!("a{i}")).collect::<Vec<_>>().join(", ");
        let c = core_of(&format!("let t = ({parts}); let ({names}) = t; a{}", n - 1));
        let tails = count(&c, &|node| matches!(node, Core::Var(_, name) if name == "$tail"));
        assert_eq!(tails, n - 1);
        assert!(matches!(crate::interp::eval(&c), Ok(crate::value::Value::Int(v)) if v == (n - 1) as i64));
    }

    #[test]
    fn a_bool_comparison_lowers_to_a_binop_over_two_ifs() {
        let c = core_of("true == false");
        let Core::BinOp(_, BinOp::Eq, l, r) = &c else { panic!("expected a BinOp at the root, got {c:?}") };
        for side in [l, r] {
            assert!(
                matches!(side.as_ref(), Core::If(_, cond, one, zero)
                    if matches!(cond.as_ref(), Core::Bool(..))
                        && matches!(one.as_ref(), Core::Nat(_, 1))
                        && matches!(zero.as_ref(), Core::Nat(_, 0))),
                "expected `if <bool> {{ 1 }} else {{ 0 }}`, got {side:?}"
            );
        }
    }

    #[test]
    fn a_list_comparison_calls_a_root_helper_over_dollar_names() {
        let c = core_of("[1, 2] == [1, 2]");
        let Core::LetRec { name, value, body, .. } = &c else { panic!("expected a LetRec at the root, got {c:?}") };
        assert_eq!(name, "$eq0");
        let Core::Lambda(_, params, helper) = value.as_ref() else { panic!("expected a Lambda, got {value:?}") };
        assert_eq!(**params, ["$xs", "$ys"]);
        let bare =
            count(helper, &|n| matches!(n, Core::Var(_, v) if matches!(v.as_str(), "head" | "tail" | "is_empty")));
        assert_eq!(bare, 0, "the helper must call only `$` names: {helper:?}");
        let call =
            count(body, &|n| matches!(n, Core::Apply(_, f, _) if matches!(f.as_ref(), Core::Var(_, v) if v == "$eq0")));
        assert_eq!(call, 1, "the comparison must call the helper: {body:?}");
        // The literals build from `$cons`, as every literal does.
        assert_eq!(count(body, &|n| matches!(n, Core::Var(_, v) if v == "$cons")), 4);
    }

    /// A tuple of `n` parts steps `$tail` once per part after the first, on each side: `2(n - 1)` calls in
    /// its helper. Taking `k` of them for part `k` would cost `n(n - 1)`, which grows with the square of
    /// the tuple's length.
    #[test]
    fn a_tuple_comparison_steps_each_tail_once_per_part() {
        let n = 60;
        let parts = (0..n).map(|i| i.to_string()).collect::<Vec<_>>();
        let same = parts.join(", ");
        let c = core_of(&format!("({same}) == ({same})"));
        let Core::LetRec { name, value, .. } = &c else { panic!("expected a LetRec at the root, got {c:?}") };
        assert_eq!(name, "$eq0");
        let tails = count(value, &|node| matches!(node, Core::Var(_, name) if name == "$tail"));
        assert_eq!(tails, 2 * (n - 1));
        assert!(matches!(crate::interp::eval(&c), Ok(crate::value::Value::Bool(true))));
        // The last part alone differs, so each part is read where it is.
        let last = format!("{}, 99", parts[..n - 1].join(", "));
        let c = core_of(&format!("({same}) == ({last})"));
        assert!(matches!(crate::interp::eval(&c), Ok(crate::value::Value::Bool(false))));
    }

    /// A `String` is the list of its `Char`s at run time, and a `Char` its code point, so a string and a
    /// list of `Nat`s share one helper.
    #[test]
    fn a_string_shares_the_helper_of_a_list_of_nats() {
        let c = core_of("let xs: List<Nat> = [1]; let ys: List<Nat> = [2]; \"1\" == \"1\" && xs != ys");
        let helpers = count(&c, &|n| matches!(n, Core::LetRec { name, .. } if name.starts_with("$eq")));
        assert_eq!(helpers, 1, "{c:?}");
        assert!(matches!(crate::interp::eval(&c), Ok(crate::value::Value::Bool(true))));
    }

    #[test]
    fn an_int_comparison_lowers_to_signed_binop_and_distinct_list_helper() {
        let eq = core_of("int(3) == int(4)");
        assert!(matches!(eq, Core::BinOp(_, BinOp::IEq, ..)), "expected IEq: {eq:?}");
        let ne = core_of("int(3) != int(4)");
        assert!(matches!(ne, Core::BinOp(_, BinOp::INe, ..)), "expected INe: {ne:?}");
        let both = core_of("let xs: List<Nat> = [1]; let ys: List<Nat> = [2]; xs == ys && [3] == [4]");
        let helpers = count(&both, &|n| matches!(n, Core::LetRec { name, .. } if name.starts_with("$eq")));
        assert_eq!(helpers, 2, "List<Nat> and List<Int> must mint separate helpers: {both:?}");
        assert_eq!(count(&both, &|n| matches!(n, Core::BinOp(_, BinOp::Eq, ..))), 1, "{both:?}");
        assert_eq!(count(&both, &|n| matches!(n, Core::BinOp(_, BinOp::IEq, ..))), 1, "{both:?}");
        assert!(matches!(crate::interp::eval(&both), Ok(crate::value::Value::Bool(false))));
    }

    /// The rxML `::` is the prelude's own cons cell, `$cons`, never a user-nameable `cons`: a program
    /// may bind `cons` itself. Both the call and its callee take the `::`'s span.
    #[test]
    fn a_cons_expression_is_the_prelude_cons_at_its_span() {
        let src = "let main = 1 :: []";
        let program = crate::language::Language::Ml.parse(src, crate::language::ParseFor::Run).0.unwrap();
        let (core, spans) = desugar_mapped(&program);
        let span_of: HashMap<NodeId, Span> = spans.iter().copied().collect();
        let text = |id: &NodeId| &src[span_of[id].start..span_of[id].end];
        let Core::Apply(id, callee, args) = &core else { panic!("{core:?}") };
        let Core::Var(callee_id, name) = callee.as_ref() else { panic!("{callee:?}") };
        let [Core::Int(head_id, 1), Core::Var(tail_id, nil)] = args.as_slice() else { panic!("{args:?}") };
        assert_eq!((name.as_str(), nil.as_str()), ("$cons", "$nil"));
        assert_eq!((text(id), text(callee_id)), ("1 :: []", "1 :: []"));
        assert_eq!((text(head_id), text(tail_id)), ("1", "[]"));
    }

    #[test]
    fn every_node_a_comparison_mints_takes_its_span() {
        let src = "let a = [[1]]; a == [[1]]";
        let program = crate::parser::parse(src).0.unwrap();
        // The ids the plain lowering mints; the rewrite mints every id after them.
        let (types, defs) = (NodeTypes::new(), crate::ty::TyDefs::new());
        let mut g = Lower::new(&program, &types, &defs);
        lower_block_at(&mut g, &program.block, &mut Vec::new());
        let first_minted = g.fresh();
        let (core, spans) = desugar_mapped(&program);
        let span_of: HashMap<NodeId, Span> = spans.iter().copied().collect();
        let site = Span::new(15, 25);
        assert_eq!(&src[site.start..site.end], "a == [[1]]");
        let mut ids = Vec::new();
        collect_ids(&core, &mut ids);
        let mut minted = 0;
        for id in ids {
            let span = span_of.get(&id).unwrap_or_else(|| panic!("node {id} has no span"));
            if id >= first_minted {
                minted += 1;
                assert_eq!(*span, site, "node {id}, minted for the comparison, must take its span");
            }
        }
        assert!(minted > 0, "the comparison minted nothing");
    }

    /// A copy of `three_way_oracle.rs`'s `EQUALITY_DEMOS`, kept equal to it by that file's
    /// `equality_demos_stay_synced_with_every_copy`, so a demo added there cannot be left without an
    /// answer in `typed_comparisons_run_to_their_answers`.
    const EQUALITY_DEMOS: &[&str] = &[
        "true == true",
        "(1 > 2) != (2 > 1)",
        "[1, 2, 3] == [1, 2, 3]",
        "[1, 2] == [1, 2, 3]",
        "[1, 2, 3] == [1, 2]",
        "[1, 2, 3] != [1, 5, 3]",
        "[true, false] == [true, false]",
        "[] == []",
        "[[1], [], [2, 3]] == [[1], [], [2, 3]]",
        "[[1, 2]] == [[1, 3]]",
        "fn f(xs, ys) { tail(xs) == tail(ys) } f([1, 2], [3, 2])",
        "let mut n = 0; let mut xs = [1, 2]; while xs != [] { xs = tail(xs); n = n + 1; } n",
        // Shadows `head`, `tail` and `is_empty` and passes them as values, so the TM legs take the defunc
        // path, where a kept user `fn` wins over the builtin of its name.
        "fn head(x) { x + 1 } fn tail(x) { x } fn is_empty(x) { false } fn ap(g, x) { g(x) } \
         if [1, 2] == [1, 2] { if is_empty(0) { 0 } else { ap(head, ap(tail, 4)) } } else { 9 }",
        // A comparison inside a closure that defunc lifts, so its helper is emitted ahead of the lifted
        // lambda and its dispatcher.
        "fn ap(g, x) { g(x) } ap(|xs| xs == [1, 2], [1, 2])",
        // A comparison in each member of a mutually recursive pair, which desugar lowers as one
        // `LetRecGroup`, and one in the group's body.
        "fn ev(xs) { if xs == [] { true } else { od(tail(xs)) } } \
         fn od(xs) { if xs == [] { false } else { ev(tail(xs)) } } ev([1, 2]) != od([1, 2])",
        // A comparison as the value of an assignment, and one in the statement after it.
        "let mut b = false; b = [1] == [1]; b == true",
        // List comparisons as both operands of a `Bool` one.
        "([1] == [1]) != ([2] == [3])",
        // A comparison in a `then` branch and one in an `else` branch, each the branch that runs, each
        // bound by a `let`.
        "let a = if 1 < 2 { [1] == [1] } else { false }; let b = if 1 > 2 { true } else { [2] != [2] }; a != b",
        // A comparison in a loop body.
        "let mut n = 0; let mut xs = [[1], [2], [1]]; \
         while xs != [] { n = if head(xs) == [1] { n + 1 } else { n }; xs = tail(xs); } n",
        // A comparison in the callee of a call.
        "(if [1] == [1] { |x| x + 1 } else { |x| x })(1)",
        // `Char`s, strings and tuples: a tuple nested, holding a list or a string, in a list; parts that differ
        // first, in the middle and last; two tuple types in one program; a string beside a list of `Nat`s,
        // whose helper it shares; and a tuple compared inside a closure that defunc lifts.
        "\"12\" == \"12\"",
        "'1' != '2'",
        "(1, [true]) == (1, [true])",
        "[(1, 2)] == [(1, 3)]",
        "((1, \"2\"), ['3']) == ((1, \"2\"), ['3'])",
        "(1, (2, 3)) != (1, (2, 4))",
        "[\"0\", \"\", \"#!\"] == [\"0\", \"\", \"#!\"]",
        "(1, 2, 3) == (1, 5, 3)",
        "(\"1\", '2') == (\"1\", '3')",
        "(2, \"1\") == (1, \"1\")",
        "(1, [2]) == (1, [2]) && (true, 1) != (true, 2)",
        "if \"1\" == \"1\" { let xs: List<Nat> = [1]; xs == [2] } else { true }",
        "fn swap(p) { let (a, b) = p; (b, a) } swap((1, '!')) == ('!', 1)",
        "fn ap(g, x) { g(x) } ap(|p| p == (1, \"2\"), (1, \"2\"))",
    ];

    /// Each of `EQUALITY_DEMOS` runs to the answer at its index.
    #[test]
    fn typed_comparisons_run_to_their_answers() {
        use crate::value::Value::{Bool, Int};
        let answers = [
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(false),
            Bool(false),
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(false),
            Bool(true),
            Int(2),
            Int(5),
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(true),
            Int(2),
            Int(2),
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(false),
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(false),
            Bool(false),
            Bool(false),
            Bool(true),
            Bool(false),
            Bool(true),
            Bool(true),
        ];
        assert_eq!(answers.len(), EQUALITY_DEMOS.len(), "one answer per demo");
        for (src, want) in EQUALITY_DEMOS.iter().zip(answers) {
            assert_eq!(crate::run(src).unwrap_or_else(|e| panic!("{src}: {e:?}")), want, "{src}");
        }
    }

    /// Each `Bool` operand runs once, left before right: right first, `n` would end at 4, and an operand
    /// run a second time would move it past 6.
    #[test]
    fn a_bool_operand_runs_once_and_in_order() {
        let src = "let mut n = 1; if { n = n + 1; n > 1 } == { n = n * 3; n > 5 } { n } else { 0 }";
        assert_eq!(crate::run(src).unwrap(), crate::value::Value::Int(6));
    }

    /// The names of the `$eq{n}` helpers the root binds, outermost first, a `LetRecGroup`'s in its order.
    fn root_helpers(core: &Core) -> Vec<&str> {
        let mut names = Vec::new();
        let mut node = core;
        loop {
            match node {
                Core::LetRec { name, body, .. } if name.starts_with("$eq") => {
                    names.push(name.as_str());
                    node = body;
                }
                Core::LetRecGroup(_, bindings, body) if bindings.iter().all(|(name, _)| name.starts_with("$eq")) => {
                    names.extend(bindings.iter().map(|(name, _)| name.as_str()));
                    node = body;
                }
                _ => return names,
            }
        }
    }

    /// Every helper the root binds, by name, with its `Lambda`.
    fn root_helper_bodies(core: &Core) -> Vec<(&str, &Core)> {
        let mut helpers = Vec::new();
        let mut node = core;
        loop {
            match node {
                Core::LetRec { name, value, body, .. } if name.starts_with('$') => {
                    helpers.push((name.as_str(), value.as_ref()));
                    node = body;
                }
                Core::LetRecGroup(_, bindings, body) if bindings.iter().all(|(name, _)| name.starts_with('$')) => {
                    helpers.extend(bindings.iter().map(|(name, value)| (name.as_str(), value)));
                    node = body;
                }
                _ => return helpers,
            }
        }
    }

    /// One helper per instantiated declared type, however many comparisons use it: `Option<Int>`'s, used
    /// three times, once directly and twice through `List<Option<Int>>`'s, `Option<Bool>`'s, and the list's.
    /// Each sits in a `LetRec` of its own, as none calls itself back through another.
    #[test]
    fn a_declared_type_has_one_helper_however_many_comparisons_use_it() {
        let src = "enum Option<T> { None, Some(T) } let a = Option::Some(1) == Option::None; \
                   let b = Option::Some(2) != Option::Some(2); let c = Option::Some(true) == Option::None; \
                   let d = [Option::Some(1)] == []; let e = [Option::None] != [Option::Some(3)]; [a, b, c, d, e]";
        let core = core_of(src);
        assert_eq!(root_helpers(&core), ["$eq0", "$eq1", "$eq2"], "one helper per instantiated type");
        assert!(!contains_group(&core), "no helper here calls another that calls it back: {core:?}");
        let helpers = count(&core, &|n| matches!(n, Core::LetRec { name, .. } if name.starts_with("$eq")));
        assert_eq!(helpers, 3, "every helper is bound at the root");
        assert_eq!(crate::run(src).unwrap(), crate::run("[false, false, false, false, true]").unwrap());
    }

    /// `T`'s helper calls `List<T>`'s, which calls `T`'s back: the two share one root `LetRecGroup`, however
    /// many comparisons use them. Bound as single `LetRec`s, the outer one would call a name bound only
    /// inside it.
    #[test]
    fn helpers_that_call_each_other_share_one_group() {
        let src = "struct T { v: Nat, kids: List<T> } let t = T { v: 1, kids: [T { v: 2, kids: [] }] }; \
                   let u = T { v: 1, kids: [] }; [t == t, t != u]";
        let core = core_of(src);
        let Core::LetRecGroup(_, bindings, body) = &core else { panic!("expected a group at the root, got {core:?}") };
        let names: Vec<&str> = bindings.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["$eq0", "$eq1"], "`T`'s and `List<T>`'s");
        assert!(!contains_group(body), "one group: {body:?}");
        assert_eq!(count(body, &|n| matches!(n, Core::LetRec { name, .. } if name.starts_with("$eq"))), 0);
        assert_eq!(crate::run(src).unwrap(), crate::run("[true, true]").unwrap());
    }

    /// `struct B { a: A }` reserves `B`'s helper before `A`'s, so `B`'s calls a later one: bound callees
    /// outermost, `A`'s is outside `B`'s. A program comparing lists alone keeps the first minted outermost.
    #[test]
    fn a_callee_is_bound_outside_its_caller_whatever_its_index() {
        let core = core_of("struct A { x: Nat } struct B { a: A } let b = B { a: A { x: 1 } }; b == b");
        assert_eq!(root_helpers(&core), ["$eq1", "$eq0"], "`A`'s outside `B`'s");
        assert_eq!(root_helpers(&core_of("[[1]] == [[1]]")), ["$eq0", "$eq1"], "the list helpers as minted");
    }

    /// A declared type's helper calls only `$` names, as the list helpers do: through defunc, a user's
    /// `fn head` would otherwise answer for the builtin. Counted, as for a list, in the helpers of every
    /// shape of body: a struct, a struct of none, one variant, variants of no fields, a mix, and a recursive
    /// pair.
    #[test]
    fn a_declared_type_helper_calls_only_dollar_names() {
        for src in [
            "struct P { x: Nat, y: Bool } let p = P { x: 1, y: true }; p == p",
            "struct U {} U {} == U {}",
            "enum V { One(Nat, Bool) } V::One(1, true) != V::One(1, false)",
            "enum E { A, B } E::A == E::B",
            "enum Shape { Circle(Nat), Rect(Nat, Nat), Dot } Shape::Dot == Shape::Rect(1, 2)",
            "enum Even { Z, S(Odd) } enum Odd { S(Even) } Even::Z == Even::S(Odd::S(Even::Z))",
            "struct T { v: Nat, kids: List<T> } let t = T { v: 1, kids: [] }; t == t",
        ] {
            let core = core_of(src);
            let helpers = root_helper_bodies(&core);
            assert!(!helpers.is_empty(), "{src} binds a helper");
            for (name, helper) in helpers {
                let bare = count(helper, &|n| matches!(n, Core::Var(_, v) if !v.starts_with('$')));
                assert_eq!(bare, 0, "{name} of {src} must call only `$` names: {helper:?}");
                // Two values of a struct of no fields are equal unread.
                let ops = count(helper, &|n| matches!(n, Core::Var(_, v) if matches!(v.as_str(), "$head" | "$tail")));
                assert_eq!(ops > 0, !src.starts_with("struct U {}"), "{name} of {src} reads cells: {helper:?}");
            }
        }
    }

    /// A chain of declared types, each holding the one before, is checked and lowered without recursing
    /// through their fields: the checker walks a queue and the lowering builds bodies from one, so a
    /// thousand types cost no stack, one helper each.
    #[test]
    fn a_long_chain_of_declared_types_mints_one_helper_each_without_recursing() {
        let n = 1000;
        let decls: String = (1..n).map(|k| format!("struct S{k} {{ s: S{} }} ", k - 1)).collect();
        let src = format!("struct S0 {{ n: Nat }} {decls}fn f(a: S{0}, b: S{0}) -> Bool {{ a == b }} 0", n - 1);
        let program = crate::parser::parse(&src).0.unwrap();
        assert_eq!(crate::typeck::typecheck(&program), vec![]);
        let core = desugar(&program);
        assert_eq!(root_helpers(&core).len(), n, "one helper per type");
    }

    /// A helper's nodes and binder take the span of the earliest comparison that uses it, directly or through
    /// other helpers. `c == c` reaches `B`'s and `A`'s through `C`'s, so all three take its span, though
    /// `b == b` later finds `B`'s already in the table and walks none of the helpers below it again.
    #[test]
    fn a_helper_takes_the_span_of_the_earliest_comparison_that_reaches_it() {
        let src = "struct A { x: Nat } struct B { a: A } struct C { b: B } let b = B { a: A { x: 1 } }; \
                   let c = C { b: b }; let t = c == c; let u = b == b; t == u";
        let program = crate::parser::parse(src).0.unwrap();
        let (core, spans) = desugar_mapped(&program);
        let span_of: HashMap<NodeId, Span> = spans.iter().copied().collect();
        let start = src.find("c == c").unwrap();
        let site = Span::new(start, start + "c == c".len());
        let mut node = &core;
        let mut bound = 0;
        while let Core::LetRec { id, name, value, body } = node
            && name.starts_with("$eq")
        {
            assert_eq!(span_of[id], site, "the LetRec of {name}");
            let mut ids = Vec::new();
            collect_ids(value, &mut ids);
            for id in ids {
                assert_eq!(span_of[&id], site, "node {id} of {name}");
            }
            bound += 1;
            node = body;
        }
        assert_eq!(bound, 3, "`A`'s, `B`'s and `C`'s: {core:?}");
    }

    #[test]
    fn a_type_has_one_helper_however_many_comparisons_use_it() {
        // Two comparisons of `List<Int>`, two of `List<List<Int>>`, whose helper calls `List<Int>`'s,
        // and two of `List<Bool>`, the last over the five answers.
        let src = "let a = [1] == [1]; let b = [2] != [3]; let c = [[1]] == [[1]]; let d = [[2]] != [[2]]; \
                   let e = [true] == [false]; [a, b, c, d, e] == [true, true, true, false, false]";
        let core = core_of(src);
        assert_eq!(root_helpers(&core), ["$eq0", "$eq1", "$eq2"], "one helper per list type");
        let helpers = count(&core, &|n| matches!(n, Core::LetRec { name, .. } if name.starts_with("$eq")));
        assert_eq!(helpers, 3, "every helper is bound at the root");
        assert_eq!(crate::run(src).unwrap(), crate::value::Value::Bool(true));
        // Two comparisons of `(Int, List<Int>)`: the tuple's helper and the `List<Int>` one it calls.
        let src = "let a = (1, [2]) == (1, [2]); let b = (3, [4]) != (3, [5]); a == b";
        assert_eq!(root_helpers(&core_of(src)), ["$eq0", "$eq1"], "one helper per tuple type");
        assert_eq!(crate::run(src).unwrap(), crate::value::Value::Bool(true));
    }

    #[test]
    fn a_shared_helper_takes_the_span_of_the_first_comparison_that_uses_it() {
        // Both comparisons use `List<Int>`'s helper, and the second also `List<List<Int>>`'s.
        let src = "let a = [1] == [1]; let b = [[2]] == [[2]]; a == b";
        let program = crate::parser::parse(src).0.unwrap();
        let (core, spans) = desugar_mapped(&program);
        let span_of: HashMap<NodeId, Span> = spans.iter().copied().collect();
        let (first, second) = (Span::new(8, 18), Span::new(28, 42));
        assert_eq!(&src[first.start..first.end], "[1] == [1]");
        assert_eq!(&src[second.start..second.end], "[[2]] == [[2]]");
        let Core::LetRec { id: outer_id, value: outer, body, .. } = &core else {
            panic!("expected a LetRec at the root, got {core:?}")
        };
        let Core::LetRec { id: inner_id, value: inner, .. } = body.as_ref() else {
            panic!("expected a second LetRec, got {body:?}")
        };
        // `List<Int>`'s helper is bound outermost, as `List<List<Int>>`'s calls it.
        for (binder, helper, site) in [(outer_id, outer, first), (inner_id, inner, second)] {
            assert_eq!(span_of[binder], site, "the LetRec {binder} takes its helper's span");
            let mut ids = Vec::new();
            collect_ids(helper, &mut ids);
            for id in ids {
                assert_eq!(span_of[&id], site, "node {id} of the helper bound by {binder}");
            }
        }
    }

    /// A `String` join keeps its `+`'s node ID and span, now on a call of the root helper `$cat0`.
    #[test]
    fn a_string_join_calls_the_root_join_helper_in_its_place() {
        let src = "\"1\" + \"2\"";
        let program = crate::parser::parse(src).0.unwrap();
        let (core, spans) = desugar_mapped(&program);
        let span_of: HashMap<NodeId, Span> = spans.iter().copied().collect();
        let Core::LetRec { name, value, body, .. } = &core else {
            panic!("expected a LetRec at the root, got {core:?}")
        };
        assert_eq!(name, "$cat0");
        let Core::Lambda(_, params, _) = value.as_ref() else { panic!("expected a Lambda, got {value:?}") };
        assert_eq!(**params, ["$xs", "$ys"]);
        let Core::Apply(id, callee, args) = body.as_ref() else { panic!("expected the call, got {body:?}") };
        assert!(matches!(callee.as_ref(), Core::Var(_, f) if f == "$cat0"), "{callee:?}");
        assert_eq!(args.len(), 2);
        assert_eq!(span_of[id], Span::new(0, src.len()));
        assert_eq!(crate::interp::eval(&core).unwrap(), crate::value::Value::list_of_nats(&[49, 50]));
    }

    /// A `String` ordering compares `$cmp0`'s 0, 1 or 2 (less, equal, greater) with 1 by the same operator,
    /// in a node that keeps the ordering's ID and span.
    #[test]
    fn a_string_ordering_compares_the_order_helpers_answer_with_one() {
        for (op, src) in [(BinOp::Lt, "\"1\" < \"2\""), (BinOp::Ge, "\"1\" >= \"2\"")] {
            let program = crate::parser::parse(src).0.unwrap();
            let (core, spans) = desugar_mapped(&program);
            let span_of: HashMap<NodeId, Span> = spans.iter().copied().collect();
            let Core::LetRec { name, body, .. } = &core else { panic!("expected a LetRec at the root, got {core:?}") };
            assert_eq!(name, "$cmp0");
            let Core::BinOp(id, got, call, one) = body.as_ref() else {
                panic!("expected the comparison, got {body:?}")
            };
            assert_eq!(*got, op);
            assert!(matches!(one.as_ref(), Core::Nat(_, 1)), "{one:?}");
            let Core::Apply(_, callee, _) = call.as_ref() else { panic!("expected the call, got {call:?}") };
            assert!(matches!(callee.as_ref(), Core::Var(_, f) if f == "$cmp0"), "{callee:?}");
            assert_eq!(span_of[id], Span::new(0, src.len()));
        }
    }

    /// `Nat` operators keep their direct `BinOp`s, with no helper and no call, also beside a `String`
    /// join, which sends the program through the rewrite.
    #[test]
    fn nat_addition_and_ordering_stay_direct() {
        let c = core_of("let mut n: Nat = 1 + 2; n += 3; n < 7");
        assert_eq!(count(&c, &|n| matches!(n, Core::Apply(..) | Core::LetRec { .. })), 0, "{c:?}");
        assert_eq!(count(&c, &|n| matches!(n, Core::BinOp(_, BinOp::Add, ..))), 2, "{c:?}");
        assert_eq!(count(&c, &|n| matches!(n, Core::BinOp(_, BinOp::Lt, ..))), 1, "{c:?}");
        let c = core_of("let s = \"a\" + \"b\"; let mut n: Nat = 1 + 2; n += 3; n < 7");
        let Core::LetRec { name, body, .. } = &c else { panic!("expected the join helper at the root, got {c:?}") };
        assert_eq!(name, "$cat0");
        assert_eq!(count(body, &|n| matches!(n, Core::Var(_, f) if f == "$cat0")), 1, "{c:?}");
        assert_eq!(count(body, &|n| matches!(n, Core::BinOp(_, BinOp::Add, ..))), 2, "{c:?}");
        assert_eq!(count(body, &|n| matches!(n, Core::BinOp(_, BinOp::Lt, ..))), 1, "{c:?}");
    }

    /// The helpers take list operations by their `$` names, so the program's own `cons` and `head` cannot
    /// capture them.
    #[test]
    fn the_string_helpers_call_list_operations_by_their_aliases() {
        let src = "fn cons(a, b) { b } fn head(x) { x } \"1\" + \"2\" < \"13\"";
        let c = core_of(src);
        let mut helpers = Vec::new();
        let mut node = &c;
        while let Core::LetRec { name, value, body, .. } = node {
            if name.starts_with('$') {
                helpers.push((name.as_str(), value.as_ref()));
            }
            node = body;
        }
        assert_eq!(helpers.iter().map(|(name, _)| *name).collect::<Vec<_>>(), ["$cmp0", "$cat0"], "{c:?}");
        for (_, helper) in &helpers {
            let bare =
                count(helper, &|n| matches!(n, Core::Var(_, v) if crate::prelude::BUILTIN_NAMES.contains(&v.as_str())));
            assert_eq!(bare, 0, "a helper names a builtin bare: {helper:?}");
        }
        let (_, join) = helpers[1];
        assert!(count(join, &|n| matches!(n, Core::Var(_, v) if v == "$cons")) > 0, "{join:?}");
        assert_eq!(crate::interp::eval(&c).unwrap(), crate::value::Value::Bool(true));
    }

    /// The root helper and every node in it take the span of the operator that first uses it, not the
    /// program around it.
    #[test]
    fn a_string_helper_takes_the_span_of_its_first_operator() {
        let src = "let a = 1; let b = \"x\" + \"y\"; let c = \"z\" + b; a";
        let program = crate::parser::parse(src).0.unwrap();
        let (core, spans) = desugar_mapped(&program);
        let span_of: HashMap<NodeId, Span> = spans.iter().copied().collect();
        let start = src.find("\"x\" + \"y\"").unwrap();
        let site = Span::new(start, start + "\"x\" + \"y\"".len());
        let Core::LetRec { id, name, value, .. } = &core else { panic!("expected a LetRec at the root, got {core:?}") };
        assert_eq!(name, "$cat0");
        assert_eq!(span_of[id], site);
        let mut ids = Vec::new();
        collect_ids(value, &mut ids);
        for id in ids {
            assert_eq!(span_of[&id], site, "node {id} of the helper");
        }
    }

    /// A compound join lowers to an assignment of a call at the statement, for a variable and a field.
    #[test]
    fn a_compound_join_assigns_the_helpers_call() {
        let c =
            core_of("struct S { t: String } let mut s = S { t: \"a\" }; s.t += \"b\"; let mut u = s.t; u += \"c\"; u");
        let calls =
            count(&c, &|n| matches!(n, Core::Apply(_, f, _) if matches!(f.as_ref(), Core::Var(_, v) if v == "$cat0")));
        assert_eq!(calls, 2, "{c:?}");
        assert_eq!(crate::interp::eval(&c).unwrap(), crate::value::Value::list_of_nats(&[97, 98, 99]));
    }

    /// `n` top-level `let`s, each comparing two one-element lists, then `0`.
    fn list_comparisons(n: usize) -> String {
        (0..n).map(|i| format!("let b{i} = [{i}] == [{i}]; ")).collect::<String>() + "0"
    }

    /// Comparisons of one type share one root `LetRec`, so each nests the program one level deeper, as
    /// its `let` does, and not two: 400 of them stay inside the reference interpreter's, the λ lowering's
    /// and the rxm lowering's depth limits, which a `LetRec` per comparison would take them past.
    #[test]
    fn many_comparisons_of_one_type_nest_no_deeper_than_their_lets() {
        let src = list_comparisons(400);
        assert_eq!(crate::run(&src).unwrap_or_else(|e| panic!("reference: {e:?}")), crate::value::Value::Int(0));
        let core = core_of(&src);
        if let Err(e) = crate::lambda::lower(&core) {
            panic!("λ lowering: {e}");
        }
        if let Err(e) = crate::tm::lower_program(&core) {
            panic!("rxm lowering: {e}");
        }
    }

    /// The largest `n` for which `count(n)`, one call per unit, runs on the reference interpreter after
    /// `prefix`, found by bisection: past its depth limit the interpreter refuses the recursion.
    fn deepest_count(prefix: &str) -> u64 {
        let runs = |n: u64| {
            let src = format!("fn count(n) {{ if n == 0 {{ 0 }} else {{ 1 + count(n - 1) }} }} {prefix}count({n})");
            matches!(crate::run(&src), Ok(crate::value::Value::Int(m)) if m as u64 == n)
        };
        let (mut lo, mut hi) = (0, 1000);
        assert!(runs(lo) && !runs(hi), "count must run at {lo} and be refused at {hi}");
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if runs(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }

    /// Every recursion runs under the root binders, so list comparisons of one type may take from its
    /// depth no more than one `count` call beyond what as many `Int` comparisons take: their helper's
    /// `LetRec` is one level.
    #[test]
    fn list_comparisons_leave_a_recursion_the_depth_int_comparisons_leave() {
        let lists: String = (0..50).map(|i| format!("let c{i} = [{i}] == [{i}]; ")).collect();
        let ints: String = (0..50).map(|i| format!("let c{i} = {i} < {i}; ")).collect();
        let (with_lists, with_ints) = (deepest_count(&lists), deepest_count(&ints));
        assert!(
            with_lists + 1 >= with_ints,
            "count ran to {with_lists} after the lists, to {with_ints} after the Ints"
        );
    }

    #[test]
    fn a_guard_clause_needs_no_flag() {
        let core = core_of("fn f(n) { if n == 0 { return 7; } n + 1 } f(0) + f(4) * 2");
        let named = count(&core, &|c| match c {
            Core::Var(_, n) | Core::Assign(_, n, _) | Core::Let { name: n, .. } => n.starts_with('$'),
            _ => false,
        });
        assert_eq!(named, 0, "{core:?}");
    }

    /// No node is lowered twice: each number in the source becomes exactly one `Nat` or `Int`.
    #[test]
    fn each_literal_of_an_exiting_program_maps_to_one_node() {
        for src in [
            "let mut s = 0; let mut i = 0; while i < 5 { i = i + 1; if i > 1 { if i == 3 { continue; } s = s + 2; } else { s = s + 1; } s = s + 5; } s",
            "fn g(n) { let mut r = 0; if n > 2 { if n == 5 { return 20; } r = 1; } else { r = 2; } r + 10 } g(5) + g(3) + g(1)",
            "fn m(n) { if n > 1 { if n > 2 { return 3 } else { 1 } } else { 2 }; 9 } m(3) * 10 + m(2) + m(0)",
        ] {
            let (core, spans) = desugar_mapped(&crate::parser::parse(src).0.unwrap());
            let mut nats = Vec::new();
            collect_numbers(&core, &mut nats);
            let mut at: Vec<Span> =
                nats.iter().map(|id| spans.iter().find(|(i, _)| i == id).expect("a span").1).collect();
            at.sort_by_key(|s| s.start);
            let mut literals = Vec::new();
            let bytes = src.as_bytes();
            let mut k = 0;
            while k < bytes.len() {
                if bytes[k].is_ascii_digit() {
                    let start = k;
                    while k < bytes.len() && bytes[k].is_ascii_digit() {
                        k += 1;
                    }
                    literals.push(Span::new(start, k));
                } else {
                    k += 1;
                }
            }
            assert_eq!(at, literals, "{src}");
        }
    }

    fn collect_numbers(node: &Core, out: &mut Vec<NodeId>) {
        if let Core::Nat(id, _) | Core::Int(id, _) = node {
            out.push(*id);
        }
        for c in children(node) {
            collect_numbers(c, out);
        }
    }

    #[test]
    fn a_return_in_a_tail_and_a_continue_at_a_loops_end_set_no_flag() {
        for src in [
            "fn f(x) { if x > 0 { return 1; } return 2; } f(1)",
            "let mut s = 0; for i in 0..4 { if i == 2 { continue; } s = s + i; } s",
            "fn f(x) { if x { 1 } else { return 2 } } f(true)",
        ] {
            let core = core_of(src);
            let flags = count(
                &core,
                &|c| matches!(c, Core::Assign(_, n, _) if n.starts_with("$return") || n.starts_with("$continue")),
            );
            assert_eq!(flags, 0, "{src}: {core:?}");
        }
    }

    #[test]
    fn a_flag_is_declared_only_where_it_is_set() {
        let core = core_of("let mut n = 0; while true { n = n + 1; if n == 3 { break; } } n");
        let lets = |prefix: &str| count(&core, &|c| matches!(c, Core::Let { name, .. } if name.starts_with(prefix)));
        assert_eq!((lets("$break"), lets("$continue"), lets("$return")), (1, 0, 0));
    }

    // --- `match` ---

    const MATCH_SOURCES: &[&str] = &[
        "fn sum(xs) { match xs { [] => 0, [h, t @ ..] => h + sum(t) } } sum([1, 2, 3])",
        "fn c(n) { match n { 0 | 1 => 10, x if x > 10 => 20, _ => 30 } } [c(1), c(11), c(5)]",
        "fn g(s) { match s { \"12\" => 1, \"\" => 0, _ => 2 } } [g(\"12\"), g(\"\"), g(\"1\")]",
        "match (0, 5) { (x, 0) | (0, x) => x, _ => 9 }",
        "fn zip(xs, ys) { match (xs, ys) { ([x, xt @ ..], [y, yt @ ..]) => cons((x, y), zip(xt, yt)), _ => [] } } zip([1], [true])",
        "let (a, (b, c)) = (1, (2, 3)); a + b + c",
    ];

    /// The body of the recursive function the program opens with.
    fn fn_body(c: &Core) -> &Core {
        let Core::LetRec { value, .. } = c else { panic!("expected a LetRec at the root, got {c:?}") };
        let Core::Lambda(_, _, body) = value.as_ref() else { panic!("expected a Lambda, got {value:?}") };
        body
    }

    #[test]
    fn a_two_arm_list_match_is_one_if_on_is_empty() {
        let c = core_of(MATCH_SOURCES[0]);
        let body = fn_body(&c);
        assert_eq!(count(body, &|n| matches!(n, Core::If(..))), 1, "{body:?}");
        let Core::Let { name, body: chain, .. } = body else { panic!("expected the `$match` let, got {body:?}") };
        assert!(name.starts_with("$match"), "{name}");
        let Core::If(_, cond, _, _) = chain.as_ref() else { panic!("expected an If, got {chain:?}") };
        let Core::Apply(_, f, args) = cond.as_ref() else { panic!("expected a call, got {cond:?}") };
        assert!(matches!(f.as_ref(), Core::Var(_, v) if v == "$is_empty"), "{f:?}");
        assert!(matches!(&args[..], [Core::Var(_, v)] if v == name), "{args:?}");
        // The last arm covers what the first misses, so it is not tested and nothing is left for `$error`.
        assert_eq!(count(body, &|n| matches!(n, Core::Var(_, v) if v == "$error")), 0, "{body:?}");
    }

    #[test]
    fn a_match_calls_no_bare_builtin() {
        for src in MATCH_SOURCES {
            let c = core_of(src);
            let bare = count(
                &c,
                &|n| matches!(n, Core::Var(_, v) if matches!(v.as_str(), "head" | "tail" | "is_empty" | "error")),
            );
            assert_eq!(bare, 0, "{src}: {c:?}");
        }
    }

    /// A part read twice is bound once, so a long list pattern steps its tail once per item in its test
    /// and once per item in its bindings, rather than once per item per read.
    #[test]
    fn a_long_list_pattern_steps_its_tail_once_per_item() {
        let n = 60;
        let items = (0..n).map(|i| format!("a{i}")).collect::<Vec<_>>().join(", ");
        let list = (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
        let c = core_of(&format!("match [{list}] {{ [{items}, ..] => a{}, _ => 0 }}", n - 1));
        let tails = count(&c, &|node| matches!(node, Core::Var(_, name) if name == "$tail"));
        assert_eq!(tails, 2 * (n - 1), "{n} items: {} in the test, {} in the bindings", n - 1, n - 1);
        assert!(matches!(crate::interp::eval(&c), Ok(crate::value::Value::Int(v)) if v == (n - 1) as i64));
    }

    #[test]
    fn list_alternatives_share_projections_across_their_bindings() {
        let n = 60;
        let names = |start| (start..start + n).map(|i| format!("x{}", i % n)).collect::<Vec<_>>().join(", ");
        let src = format!(
            "match [1, {}] {{ [0, {}, ..] | [1, {}, ..] => x0 + 62, _ => 0 }}",
            "1, ".repeat(n),
            names(0),
            names(1)
        );
        let (program, diags) = crate::parser::parse(&src);
        assert!(diags.is_empty(), "{diags:?}");
        let (core, spans) = desugar_mapped(&program.unwrap());
        let tails = count(&core, &|node| matches!(node, Core::Var(_, name) if name == "$tail"));
        // Two predicate paths, one selection test, two binding paths, and one tuple to unpack.
        assert!(tails <= 6 * n, "two {n}-binding alternatives emitted {tails} tail reads");
        assert_eq!(count(&core, &|node| matches!(node, Core::Int(_, 62))), 1, "the arm body is emitted once");
        assert!(matches!(crate::interp::eval(&core), Ok(crate::value::Value::Int(63))));
        let mut ids = Vec::new();
        collect_ids(&core, &mut ids);
        let mut mapped = HashMap::new();
        for (id, span) in spans {
            assert!(mapped.insert(id, span).is_none(), "duplicate span entry for {id}");
        }
        let mut seen = BTreeSet::new();
        for id in ids {
            assert!(seen.insert(id), "duplicate node {id}");
            let span = mapped[&id];
            assert!(span.start < span.end && span.end <= src.len(), "node {id}: {span:?}");
        }
        let binding_names = count(&core, &|node| {
            let Core::Let { id, name, .. } = node else { return false };
            if !name.starts_with('x') {
                return false;
            }
            let span = mapped[id];
            assert_eq!(&src[span.start..span.end], name);
            true
        });
        assert_eq!(binding_names, n);
    }

    #[test]
    fn match_node_ids_are_unique_and_every_one_has_a_span_in_the_source() {
        for src in MATCH_SOURCES {
            let (program, diags) = crate::parser::parse(src);
            assert!(diags.is_empty(), "{src}: {diags:?}");
            let (c, spans) = desugar_mapped(&program.unwrap());
            let mut ids = Vec::new();
            collect_ids(&c, &mut ids);
            let mut sorted = ids.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(ids.len(), sorted.len(), "duplicate NodeIds in {src}");
            let mapped: std::collections::HashMap<NodeId, Span> = spans.into_iter().collect();
            for id in &ids {
                let span = mapped.get(id).unwrap_or_else(|| panic!("{src}: node {id:?} has no span"));
                assert!(span.start <= span.end && span.end <= src.len(), "{src}: {span:?}");
            }
        }
    }

    /// An arm the checker proves unreachable is dropped, so its body is not in the Core at all.
    #[test]
    fn an_unreachable_arm_is_not_lowered() {
        let c = core_of("match true { true => 0, false => 1, _ => 2 }");
        assert_eq!(count(&c, &|n| matches!(n, Core::Int(_, 2))), 0, "{c:?}");
        assert!(matches!(crate::interp::eval(&c), Ok(crate::value::Value::Int(0))));
    }

    /// Each arm's `If` carries the arm's span, and the scrutinee's `let` the whole `match`'s.
    #[test]
    fn a_match_maps_to_its_arms() {
        let src = "match 3 { 0 => 1, _ => 2 }";
        let (program, _) = crate::parser::parse(src);
        let (c, spans) = desugar_mapped(&program.unwrap());
        let mapped: std::collections::HashMap<NodeId, Span> = spans.into_iter().collect();
        let Core::Let { id, body, .. } = &c else { panic!("expected the `$match` let, got {c:?}") };
        assert_eq!(&src[mapped[id].start..mapped[id].end], src);
        let Core::If(arm, ..) = body.as_ref() else { panic!("expected an If, got {body:?}") };
        assert_eq!(&src[mapped[arm].start..mapped[arm].end], "0 => 1");
    }

    /// Each node of `core` as text with the source its span covers: `$cons@Option::Some(...)`.
    fn shaped(core: &Core, src: &str, span_of: &HashMap<NodeId, Span>) -> String {
        let at = |id: &NodeId| {
            let s = span_of[id];
            src[s.start..s.end].to_string()
        };
        match core {
            Core::Nat(id, n) => format!("{n}@{}", at(id)),
            Core::Int(id, n) => format!("{n}@{}", at(id)),
            Core::Var(id, name) => format!("{name}@{}", at(id)),
            Core::Apply(id, f, args) => {
                let args: Vec<String> = args.iter().map(|a| shaped(a, src, span_of)).collect();
                format!("{}({})@{}", shaped(f, src, span_of), args.join(", "), at(id))
            }
            Core::Lambda(id, params, body) => {
                format!("|{}| {}@{}", params.join(", "), shaped(body, src, span_of), at(id))
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    fn enum_core(src: &str) -> String {
        let program = crate::parser::parse(src).0.expect("parses");
        let (core, spans) = desugar_mapped(&program);
        shaped(&core, src, &spans.into_iter().collect())
    }

    /// The tag and the outer cell are the path's; each field's cell is its field's; `$nil` is the call's.
    #[test]
    fn a_called_variant_is_its_tag_consed_onto_its_fields() {
        assert_eq!(
            enum_core("enum Option<T> { None, Some(T) } Option::Some(3)"),
            "$cons@Option::Some(1@Option::Some, $cons@3(3@3, $nil@Option::Some(3))@3)@Option::Some"
        );
        assert_eq!(
            enum_core("enum Pair { P(Nat, Nat) } Pair::P(1, 2)"),
            "$cons@Pair::P(0@Pair::P, $cons@1(1@1, $cons@2(2@2, $nil@Pair::P(1, 2))@2)@1)@Pair::P"
        );
    }

    #[test]
    fn a_path_not_called_is_its_value_or_its_constructor() {
        assert_eq!(
            enum_core("enum Option<T> { None, Some(T) } Option::None"),
            "$cons@Option::None(0@Option::None, $nil@Option::None)@Option::None"
        );
        let p = "@Option::Some";
        assert_eq!(
            enum_core("enum Option<T> { None, Some(T) } Option::Some"),
            format!("|$f0| $cons{p}(1{p}, $cons{p}($f0{p}, $nil{p}){p}){p}{p}")
        );
    }

    /// No value rxC writes holds a statement, so a block is put there by hand: the walks for assigned names
    /// and for exits read every declaration of a `for`, not the first alone.
    #[test]
    fn a_later_declaration_of_a_for_is_walked() {
        let src = "nat main() { nat x = 0; for (nat i = 0, s = 1; i < s; i++) { } { x = 2; } return x; }";
        let (program, _) = crate::language::Language::C.parse(src, crate::language::ParseFor::Run);
        let mut program = program.expect("parses");
        let Some(Stmt::Fn { body, .. }) = program.block.stmts.first_mut() else { panic!("a function") };
        let Stmt::Expr(moved) = body.stmts.remove(2) else { panic!("a block") };
        let Stmt::StepLoop { init, .. } = &mut body.stmts[1] else { panic!("a `for`") };
        let Some(Stmt::Let { value, .. }) = init.last_mut() else { panic!("a declaration") };
        let at = moved.span();
        *value = moved;
        let mut children = Vec::new();
        block_children(body, Reach::ALL, &mut children);
        assert_eq!(children.iter().filter(|(e, _)| e.span() == at).count(), 1);
        assert_eq!(assigned_names(&program), BTreeSet::from(["i".to_string(), "x".to_string()]));
    }

    #[test]
    fn neg_min_literal_desugars_to_core_int_min() {
        let s = Span::new(0, 20);
        let expr = Expr::Neg { operand: Box::new(Expr::Nat { value: 1u64 << 63, span: Span::new(1, 20) }), span: s };
        let program = Program {
            block: Block { stmts: Vec::new(), tail: Some(Box::new(expr)), span: s },
            language: crate::language::Language::Redextape,
            curried: false,
        };
        let core = desugar_mapped(&program).0;
        assert!(matches!(core, Core::Int(_, i64::MIN)), "expected Core::Int(i64::MIN), got {core:?}");
    }

    #[test]
    fn signed_compound_and_path_assign_emit_shape_int_demand() {
        let program = crate::parser::parse(
            "struct P { x: Int } fn f(a: Int, y: Int) { let mut x = a; let mut p = P { x: a }; x += y; p.x *= y; } 0",
        )
        .0
        .expect("parses");
        let (core, _spans) = desugar_mapped(&program);
        let has_iadd_demand = |node: &Core| matches!(node, Core::Demand(_, Shape::Int, inner) if matches!(inner.as_ref(), Core::BinOp(_, BinOp::IAdd, ..)));
        let has_imul_demand = |node: &Core| matches!(node, Core::Demand(_, Shape::Int, inner) if matches!(inner.as_ref(), Core::BinOp(_, BinOp::IMul, ..)));
        assert_eq!(count(&core, &has_iadd_demand), 1, "expected Demand(Shape::Int, IAdd) in {core:?}");
        assert_eq!(count(&core, &has_imul_demand), 1, "expected Demand(Shape::Int, IMul) in {core:?}");
    }

    #[test]
    fn rewrite_library_signed_ops_maps_int_eq_and_ne() {
        let int_eq_span = Span::new(0, 4);
        let int_ne_span = Span::new(5, 9);
        let nat_eq_span = Span::new(10, 14);
        let nat_ne_span = Span::new(15, 19);
        let mut core = Core::Seq(
            0,
            Box::new(Core::Seq(
                1,
                Box::new(Core::BinOp(2, BinOp::Eq, Box::new(Core::Int(3, 1)), Box::new(Core::Int(4, 2)))),
                Box::new(Core::BinOp(5, BinOp::Ne, Box::new(Core::Int(6, 1)), Box::new(Core::Int(7, 2)))),
            )),
            Box::new(Core::Seq(
                8,
                Box::new(Core::BinOp(9, BinOp::Eq, Box::new(Core::Nat(10, 1)), Box::new(Core::Nat(11, 2)))),
                Box::new(Core::BinOp(12, BinOp::Ne, Box::new(Core::Nat(13, 1)), Box::new(Core::Nat(14, 2)))),
            )),
        );
        let spans = [(2, int_eq_span), (5, int_ne_span), (9, nat_eq_span), (12, nat_ne_span)];
        let mut types = NodeTypes::new();
        types.insert((int_eq_span, TypedSite::Operands), Ty::Int);
        types.insert((int_ne_span, TypedSite::Operands), Ty::Int);
        types.insert((nat_eq_span, TypedSite::Operands), Ty::Nat);
        types.insert((nat_ne_span, TypedSite::Operands), Ty::Nat);

        rewrite_library_signed_ops(&mut core, &spans, &types);

        let ops = |node: &Core| match node {
            Core::BinOp(id, op, ..) => Some((*id, *op)),
            _ => None,
        };
        let mut found = Vec::new();
        let mut stack = vec![&core];
        while let Some(node) = stack.pop() {
            if let Some(pair) = ops(node) {
                found.push(pair);
            }
            node.for_each_child(&mut |c| stack.push(c));
        }
        found.sort_by_key(|(id, _)| *id);
        assert_eq!(found, vec![(2, BinOp::IEq), (5, BinOp::INe), (9, BinOp::Eq), (12, BinOp::Ne)]);
    }
}
