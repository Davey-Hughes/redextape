//! Surface AST -> Core AST. Reduces sugar: UFCS method calls, list literals, tuples, `&&`, `||` and
//! `!` (each an `if`), `for` loops, and the block/statement structure. Assumes the program has
//! already parsed and typechecked.
//!
//! A tuple is the cons list of its parts, built from the `$`-prefixed aliases `$cons`, `$head`,
//! `$tail` and `$nil` rather than the bare builtin names: `$` is unforgeable in source, so a user
//! `fn head` cannot capture a projection the way it would capture a call to `head`.

use crate::ast::{self, Block, Expr, Param, Program, Stmt, fn_run_at};
use crate::core::{BinOp, Core, NodeGen, NodeId};
use crate::span::Span;
use std::collections::{BTreeMap, BTreeSet};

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
/// to the purpose above, not the purpose itself, and the two diverge for a list literal's `cons` cells:
/// mechanically each cell is a CHILD of the literal, so "nearest enclosing" would point every cell at
/// the whole literal. The honest answer to "what produced this cell" is not the literal as a whole,
/// though — it is the one element the cell exists for. So the i-th `cons` cell takes the i-th element's
/// own span; `nil` keeps the literal's span, since it marks the literal's END rather than any element.
/// See `Expr::List`'s arm in `lower_expr_at`.
#[must_use]
pub fn desugar_mapped(program: &Program) -> (Core, Vec<(NodeId, Span)>) {
    let mut g = NodeGen::default();
    let mut spans = Vec::new();
    let core = lower_block_at(&mut g, &program.block, &mut spans);
    (core, spans)
}

#[must_use]
pub fn desugar(program: &Program) -> Core {
    desugar_mapped(program).0
}

/// The Core operator for a surface one, or `None` for `&&` and `||`, which short-circuit and so
/// lower to `Core::If` rather than to an operator that evaluates both sides.
fn map_op(op: ast::BinOp) -> Option<BinOp> {
    Some(match op {
        ast::BinOp::Add => BinOp::Add,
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
fn bool_at(g: &mut NodeGen, value: bool, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let id = g.fresh();
    spans.push((id, at));
    Core::Bool(id, value)
}

/// A `Var` with no source text of its own — `nil`/`cons` synthesized for a list literal, or a method
/// call's UFCS callee — so the caller passes the span of the construct that caused it (`at`).
fn var_at(g: &mut NodeGen, name: &str, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let id = g.fresh();
    spans.push((id, at));
    Core::Var(id, name.to_string())
}

/// A string literal: the cons chain a list literal of its characters builds, each character a node of
/// its own at the span that spells it, as a list's elements are. `nil` takes the whole literal's `at`.
fn str_at(g: &mut NodeGen, chars: &[(char, Span)], at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let mut acc = var_at(g, "nil", at, spans);
    for (c, char_span) in chars.iter().rev() {
        let id = g.fresh();
        spans.push((id, *char_span));
        let elem = Core::Nat(id, u64::from(*c));
        let cons = var_at(g, "cons", *char_span, spans);
        let id = g.fresh();
        spans.push((id, *char_span));
        acc = Core::Apply(id, Box::new(cons), vec![elem, acc]);
    }
    acc
}

/// A tuple literal, built as a list literal is but through the aliases: cell `i` takes part `i`'s
/// span, and `$nil` the tuple's `at`.
fn tuple_at(g: &mut NodeGen, items: &[Expr], at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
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
fn lower_block_at(g: &mut NodeGen, block: &Block, spans: &mut Vec<(NodeId, Span)>) -> Core {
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
    g: &mut NodeGen,
    stmts: &[Stmt],
    tail: Option<&Expr>,
    at: Span,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    // A tail-less block appears only in statement (discarded) position; its value is the internal
    // unit. `Core::Unit` makes that explicit (and distinct from the literal 0). It has no source text
    // of its own, so it inherits `at`.
    let mut acc = if let Some(e) = tail {
        lower_expr_at(g, e, spans)
    } else {
        let id = g.fresh();
        spans.push((id, at));
        Core::Unit(id)
    };
    let mut i = stmts.len();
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
        acc = match stmt {
            Stmt::Let { name, mutable, value, name_span: _, span } => {
                let value = Box::new(lower_expr_at(g, value, spans));
                let id = g.fresh();
                spans.push((id, *span));
                Core::Let { id, name: name.clone(), mutable: *mutable, value, body: Box::new(acc) }
            }
            // `let (a, b) = e; rest` is `let $tuple = e; let a = $head($tuple);
            // let $tuple = $tail($tuple); let b = $head($tuple); rest`. Each later name steps one
            // `$tail` on from the one before, rather than taking `k` of its own, so a pattern of `n`
            // names costs `O(n)` nodes, not `O(n^2)`. Lowered in the order that `let` sequence would
            // be — last binding first, as this fold meets statements — so ids keep the same shape.
            // Each name's `let`, its `$head` and the step before it take the name's span; the first
            // `$tuple` binding takes the statement's.
            Stmt::LetTuple { names, value, span } => {
                for (k, p) in names.iter().enumerate().rev() {
                    let base = var_at(g, "$tuple", p.span, spans);
                    let part = project_at(g, base, 0, p.span, spans);
                    let id = g.fresh();
                    spans.push((id, p.span));
                    acc = Core::Let {
                        id,
                        name: p.name.clone(),
                        mutable: false,
                        value: Box::new(part),
                        body: Box::new(acc),
                    };
                    if k > 0 {
                        let base = var_at(g, "$tuple", p.span, spans);
                        let tail = var_at(g, "$tail", p.span, spans);
                        let app = g.fresh();
                        spans.push((app, p.span));
                        let step = Core::Apply(app, Box::new(tail), vec![base]);
                        let id = g.fresh();
                        spans.push((id, p.span));
                        acc = Core::Let {
                            id,
                            name: "$tuple".into(),
                            mutable: false,
                            value: Box::new(step),
                            body: Box::new(acc),
                        };
                    }
                }
                let value = Box::new(lower_expr_at(g, value, spans));
                let id = g.fresh();
                spans.push((id, *span));
                Core::Let { id, name: "$tuple".into(), mutable: false, value, body: Box::new(acc) }
            }
            // Unreachable: the branch above consumes every `Stmt::Fn` as part of a run. Routing a
            // lone one through the same helper (a run of one) keeps this arm correct rather than a
            // second, driftable copy of the lowering.
            Stmt::Fn { .. } => lower_fn_run_at(g, std::slice::from_ref(stmt), acc, spans),
            Stmt::Assign { target, value, target_span: _, span } => {
                // `g.fresh()` for the `Assign` id is read BEFORE `value` is lowered, so the `Assign` id
                // precedes every id minted inside `value`.
                let assign_id = g.fresh();
                let assign = Core::Assign(assign_id, target.clone(), Box::new(lower_expr_at(g, value, spans)));
                spans.push((assign_id, *span));
                let seq_id = g.fresh();
                spans.push((seq_id, *span));
                Core::Seq(seq_id, Box::new(assign), Box::new(acc))
            }
            Stmt::While { cond, body, span } => {
                // As in `Assign` above, `while_id` is read before `cond` and `body` are lowered, so it
                // precedes every id minted inside them.
                let while_id = g.fresh();
                let while_ = Core::While(
                    while_id,
                    Box::new(lower_expr_at(g, cond, spans)),
                    Box::new(lower_block_at(g, body, spans)),
                );
                spans.push((while_id, *span));
                let seq_id = g.fresh();
                spans.push((seq_id, *span));
                Core::Seq(seq_id, Box::new(while_), Box::new(acc))
            }
            Stmt::Expr(e) => {
                let first = lower_expr_at(g, e, spans);
                let seq_id = g.fresh();
                spans.push((seq_id, e.span()));
                Core::Seq(seq_id, Box::new(first), Box::new(acc))
            }
            // An error statement contributes no link to the chain: it bound nothing and computed
            // nothing, so the accumulator passes through unchanged.
            Stmt::Error { .. } => acc,
            Stmt::For { var, start, end, body, span } => lower_for_at(g, var, start, end, body, *span, acc, spans),
        };
    }
    acc
}

/// `for var in start..end { body }` onto `acc`, as the `while` a person would write: `let mut $for{n} =
/// start; let $end{n} = end; while $for{n} < $end{n} { let var = $for{n}; body; $for{n} = $for{n} + 1 }`.
/// Both bounds are read once, outside `var`'s scope, and the test precedes the step, so the counter
/// never passes `end`. `n` is the `While`'s own id: λ gives every same-named mutable in one region one
/// store slot, so nested loops sharing one `$for` would share one counter. Spans: the hidden `let`s,
/// the outer `Seq` and the `While` take the statement's; the test, the step and the `Seq` placing it
/// take the range's; `let var` and its `Var` take the variable's.
#[allow(clippy::too_many_arguments)]
fn lower_for_at(
    g: &mut NodeGen,
    var: &Param,
    start: &Expr,
    end: &Expr,
    body: &Block,
    span: Span,
    acc: Core,
    spans: &mut Vec<(NodeId, Span)>,
) -> Core {
    fn at(g: &mut NodeGen, spans: &mut Vec<(NodeId, Span)>, s: Span) -> NodeId {
        let id = g.fresh();
        spans.push((id, s));
        id
    }
    let while_id = at(g, spans, span);
    let counter = format!("$for{while_id}");
    let bound = format!("$end{while_id}");
    let range = start.span().merge(end.span());
    let start = lower_expr_at(g, start, spans);
    let end = lower_expr_at(g, end, spans);
    let test = Core::BinOp(
        at(g, spans, range),
        BinOp::Lt,
        Box::new(Core::Var(at(g, spans, range), counter.clone())),
        Box::new(Core::Var(at(g, spans, range), bound.clone())),
    );
    let body = lower_block_at(g, body, spans);
    let next = Core::BinOp(
        at(g, spans, range),
        BinOp::Add,
        Box::new(Core::Var(at(g, spans, range), counter.clone())),
        Box::new(Core::Nat(at(g, spans, range), 1)),
    );
    let step = Core::Assign(at(g, spans, range), counter.clone(), Box::new(next));
    let rest = Core::Seq(at(g, spans, range), Box::new(body), Box::new(step));
    let each = Core::Let {
        id: at(g, spans, var.span),
        name: var.name.clone(),
        mutable: false,
        value: Box::new(Core::Var(at(g, spans, var.span), counter.clone())),
        body: Box::new(rest),
    };
    let loop_ = Core::While(while_id, Box::new(test), Box::new(each));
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

/// Lower one maximal run of adjacent `fn` statements onto `acc` (the already-lowered rest of the
/// block), in dependency order.
///
/// The right-to-left accumulator discipline is preserved: each component WRAPS `acc`, so the
/// component emitted LAST ends up OUTERMOST — and an outer binding is exactly the one an inner one
/// can see. `fn_run_groups` returns components callees-first, so we wrap them in REVERSE, putting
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
fn lower_fn_run_at(g: &mut NodeGen, run: &[Stmt], acc: Core, spans: &mut Vec<(NodeId, Span)>) -> Core {
    let groups = fn_run_groups(run);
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
                    let lam = Core::Lambda(
                        lam_id,
                        params.iter().map(|p| p.name.clone()).collect(),
                        Box::new(lower_block_at(g, body, spans)),
                    );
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
                        let lam = Core::Lambda(
                            lam_id,
                            params.iter().map(|p| p.name.clone()).collect(),
                            Box::new(lower_block_at(g, body, spans)),
                        );
                        spans.push((lam_id, *span));
                        bindings.push((name.clone(), lam));
                    }
                }
                let group_id = g.fresh();
                // `group_span` is `None` only if `group` held no `Stmt::Fn` at all, which cannot
                // happen — `lower_stmts_at` only ever hands `lower_fn_run_at` (and so `fn_run_groups`) a
                // `run` slice that is ALL `Stmt::Fn`: the run-boundary scan that builds it stops at the
                // first non-`Fn` statement, so every index `fn_run_groups` returns names a `Stmt::Fn`
                // (`fn_run_groups` itself indexes every statement in `run`, not just the `Fn` ones — it
                // is the caller's slice, not a filter inside it, that guarantees this). `Span::new(0, 0)`
                // is an unreachable, total fallback rather than a panic on that impossible case.
                spans.push((group_id, group_span.unwrap_or(Span::new(0, 0))));
                Core::LetRecGroup(group_id, bindings, Box::new(acc))
            }
        };
    }
    acc
}

/// For one maximal run of adjacent `Stmt::Fn`, return its strongly connected components in
/// DEPENDENCY ORDER — callees before callers — as indices into the run.
///
/// Dependency order matters as much as the grouping: `desugar` nests bindings, so a component must
/// be emitted OUTSIDE every component that calls it. Source order is not enough — `fn a(n){ b(n) }
/// fn b(n){ n }` has no cycle but still needs `b` outermost.
///
/// An edge `i -> j` means member `i`'s body references member `j`'s name free — by call or as a
/// value (`free_member_refs`). Self-edges are dropped: a lone self-recursive `fn` is a component of
/// one, and `LetRec` already handles it.
fn fn_run_groups(stmts: &[Stmt]) -> Vec<Vec<usize>> {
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
            for name in free_member_refs(&members, params, body) {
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
    strongly_connected(&adj)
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
fn bind<'a>(chain: &mut Vec<Shadow<'a>>, scope: usize, members: &BTreeSet<&'a str>, name: &'a str) -> usize {
    if members.contains(name) {
        chain.push((scope, name));
        chain.len() - 1
    } else {
        scope
    }
}

/// The `members` names that appear FREE in one `fn` body — the references that make this member
/// depend on the others. Scope-aware: a name rebound inside the body (a parameter, a `let`, a lambda
/// parameter, a nested `fn`) shadows the member of the same name and is NOT a dependency, exactly as
/// the typechecker resolves it.
///
/// ITERATIVE: an explicit worklist over `Expr`/`Block`, never recursion. A surface tree is as deep as
/// the program is long (`ast.rs`'s hand-written iterative `Drop` exists for the same reason), and a
/// recursive walk here would abort the process with an uncatchable stack overflow.
///
/// A list literal's synthetic `cons`/`nil` are deliberately NOT references: `typeck` types a list
/// literal structurally without consulting either name, so counting them would make this analysis
/// disagree with the scope the typechecker checked against. Nor are a tuple's `$` aliases.
#[allow(clippy::too_many_lines)]
// One arm per `Expr` and `Stmt` variant over one worklist, so the length tracks the surface syntax;
// split, the scope rules would no longer read side by side.
fn free_member_refs<'a>(members: &BTreeSet<&'a str>, params: &'a [Param], body: &'a Block) -> BTreeSet<&'a str> {
    let mut out: BTreeSet<&'a str> = BTreeSet::new();
    if members.is_empty() {
        return out;
    }
    let mut chain: Vec<Shadow<'a>> = Vec::new();
    let mut scope = NO_SHADOW;
    for p in params {
        scope = bind(&mut chain, scope, members, p.name.as_str());
    }
    let mut work: Vec<Work<'a>> = vec![Work::B(body, scope)];
    while let Some(item) = work.pop() {
        match item {
            Work::E(expr, scope) => match expr {
                Expr::Nat { .. } | Expr::Bool { .. } | Expr::Error { .. } | Expr::Char { .. } | Expr::Str { .. } => {}
                Expr::Var { name, .. } => note(&mut out, members, &chain, scope, name.as_str()),
                Expr::List { items, .. } | Expr::Tuple { items, .. } => {
                    work.extend(items.iter().map(|e| Work::E(e, scope)));
                }
                Expr::Project { recv, .. } => work.push(Work::E(recv, scope)),
                Expr::Binary { lhs, rhs, .. } => {
                    work.push(Work::E(lhs, scope));
                    work.push(Work::E(rhs, scope));
                }
                Expr::If { cond, then_blk, else_blk, .. } => {
                    work.push(Work::E(cond, scope));
                    work.push(Work::B(then_blk, scope));
                    work.push(Work::B(else_blk, scope));
                }
                Expr::Block { block, .. } => work.push(Work::B(block, scope)),
                Expr::Lambda { params, body, .. } => {
                    let mut inner = scope;
                    for p in params {
                        inner = bind(&mut chain, inner, members, p.name.as_str());
                    }
                    work.push(Work::E(body, inner));
                }
                Expr::Call { callee, args, .. } => {
                    work.push(Work::E(callee, scope));
                    work.extend(args.iter().map(|e| Work::E(e, scope)));
                }
                Expr::Method { recv, name, args, .. } => {
                    // UFCS: `recv.m(args)` is a reference to whatever `m` names in scope, both here
                    // and in `typeck` (which looks `m` up in the environment).
                    note(&mut out, members, &chain, scope, name.as_str());
                    work.push(Work::E(recv, scope));
                    work.extend(args.iter().map(|e| Work::E(e, scope)));
                }
                Expr::Not { operand, .. } => work.push(Work::E(operand, scope)),
            },
            Work::B(block, scope) => {
                // Statements bind progressively: a `let`'s name covers the rest of the block (but not
                // its own value), and a nested `fn` run's names cover the rest of the block AND every
                // body in that run — the rule `typeck::infer_fn_run` applies.
                let mut cur = scope;
                let mut i = 0;
                while let Some(stmt) = block.stmts.get(i) {
                    match stmt {
                        Stmt::Let { name, value, .. } => {
                            work.push(Work::E(value, cur));
                            cur = bind(&mut chain, cur, members, name.as_str());
                            i += 1;
                        }
                        Stmt::LetTuple { names, value, .. } => {
                            work.push(Work::E(value, cur));
                            for p in names {
                                cur = bind(&mut chain, cur, members, p.name.as_str());
                            }
                            i += 1;
                        }
                        Stmt::Fn { .. } => {
                            let range = fn_run_at(&block.stmts, i);
                            i = range.end;
                            let nested = &block.stmts[range];
                            for stmt in nested {
                                if let Stmt::Fn { name, .. } = stmt {
                                    cur = bind(&mut chain, cur, members, name.as_str());
                                }
                            }
                            for stmt in nested {
                                if let Stmt::Fn { params, body, .. } = stmt {
                                    let mut inner = cur;
                                    for p in params {
                                        inner = bind(&mut chain, inner, members, p.name.as_str());
                                    }
                                    work.push(Work::B(body, inner));
                                }
                            }
                        }
                        Stmt::Assign { target, value, .. } => {
                            note(&mut out, members, &chain, cur, target.as_str());
                            work.push(Work::E(value, cur));
                            i += 1;
                        }
                        Stmt::While { cond, body, .. } => {
                            work.push(Work::E(cond, cur));
                            work.push(Work::B(body, cur));
                            i += 1;
                        }
                        Stmt::Expr(e) => {
                            work.push(Work::E(e, cur));
                            i += 1;
                        }
                        // An error statement references nothing and binds nothing, so it neither
                        // contributes a dependency nor shadows a member name.
                        Stmt::Error { .. } => {
                            i += 1;
                        }
                        // The bounds sit in the statement's own scope; the variable shadows a member
                        // of the same name in the body only, as a lambda's parameter does.
                        Stmt::For { var, start, end, body, .. } => {
                            work.push(Work::E(start, cur));
                            work.push(Work::E(end, cur));
                            let inner = bind(&mut chain, cur, members, var.name.as_str());
                            work.push(Work::B(body, inner));
                            i += 1;
                        }
                    }
                }
                if let Some(tail) = &block.tail {
                    work.push(Work::E(tail, cur));
                }
            }
        }
    }
    out
}

/// A pending subtree in `free_member_refs`'s worklist, paired with the scope it sits in.
enum Work<'a> {
    E(&'a Expr, usize),
    B(&'a Block, usize),
}

/// Record `name` as a dependency if it names a member and is not shadowed at `scope`.
fn note<'a>(
    out: &mut BTreeSet<&'a str>,
    members: &BTreeSet<&'a str>,
    chain: &[Shadow<'_>],
    scope: usize,
    name: &'a str,
) {
    if members.contains(name) && !shadowed(chain, scope, name) {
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
fn strongly_connected(adj: &[Vec<usize>]) -> Vec<Vec<usize>> {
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
fn project_at(g: &mut NodeGen, base: Core, index: u64, at: Span, spans: &mut Vec<(NodeId, Span)>) -> Core {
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

fn lower_expr_at(g: &mut NodeGen, expr: &Expr, spans: &mut Vec<(NodeId, Span)>) -> Core {
    match expr {
        Expr::Nat { value, span } => {
            let id = g.fresh();
            spans.push((id, *span));
            Core::Nat(id, *value)
        }
        Expr::Bool { value, span } => {
            let id = g.fresh();
            spans.push((id, *span));
            Core::Bool(id, *value)
        }
        Expr::Var { name, span } => {
            let id = g.fresh();
            spans.push((id, *span));
            Core::Var(id, name.clone())
        }
        Expr::List { items, span } => {
            // Build cons(i0, cons(i1, ... nil)) from the right. `nil` is synthesized with no source
            // text of its own to point at — it marks the literal's END, not any element — so it
            // inherits the whole list literal's span. Each `cons` cell is different: it exists BECAUSE
            // its own element is in the list, so `desugar_mapped`'s doc names this the case where
            // "what produced this node" and "nearest enclosing expression" diverge, and the i-th
            // cell's callee `Var` AND its `Apply` take `item.span()` — that element's own span — rather
            // than `*span`. `item.span()` is read before `item` is consumed by `lower_expr_at`, so
            // taking it first costs nothing extra.
            let mut acc = var_at(g, "nil", *span, spans);
            for item in items.iter().rev() {
                let elem_span = item.span();
                let elem = lower_expr_at(g, item, spans);
                let cons = var_at(g, "cons", elem_span, spans);
                let id = g.fresh();
                spans.push((id, elem_span));
                acc = Core::Apply(id, Box::new(cons), vec![elem, acc]);
            }
            acc
        }
        // A character is its code point.
        Expr::Char { value, span } => {
            let id = g.fresh();
            spans.push((id, *span));
            Core::Nat(id, u64::from(*value))
        }
        Expr::Str { chars, span } => str_at(g, chars, *span, spans),
        Expr::Tuple { items, span } => tuple_at(g, items, *span, spans),
        Expr::Project { recv, index, span, .. } => {
            let base = lower_expr_at(g, recv, spans);
            project_at(g, base, *index, *span, spans)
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
            let e = Box::new(lower_block_at(g, else_blk, spans));
            let id = g.fresh();
            spans.push((id, *span));
            Core::If(id, c, t, e)
        }
        Expr::Block { block, .. } => lower_block_at(g, block, spans),
        Expr::Lambda { params, body, span } => {
            // `id` is read before `body` is lowered, so `id` precedes every id minted inside `body`.
            let id = g.fresh();
            spans.push((id, *span));
            let inner = Box::new(lower_expr_at(g, body, spans));
            Core::Lambda(id, params.iter().map(|p| p.name.clone()).collect(), inner)
        }
        Expr::Call { callee, args, span } => {
            let f = Box::new(lower_expr_at(g, callee, spans));
            let args: Vec<Core> = args.iter().map(|a| lower_expr_at(g, a, spans)).collect();
            let id = g.fresh();
            spans.push((id, *span));
            Core::Apply(id, f, args)
        }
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::NodeId;
    use crate::tm::test_fixtures::core_of;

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
            Core::Assign(_, _, v) => vec![v],
            Core::While(_, cond, body) => vec![cond, body],
            // Truly childless leaves.
            Core::Nat(..) | Core::Bool(..) | Core::Unit(..) | Core::Var(..) => vec![],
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

    #[test]
    fn list_literal_desugars_to_cons_nil() {
        let c = core_of("[1, 2]");
        // Expect cons(1, cons(2, nil)): two `cons` applications and one `nil` var.
        let conses = count(
            &c,
            &|n| matches!(n, Core::Apply(_, callee, _) if matches!(callee.as_ref(), Core::Var(_, name) if name == "cons")),
        );
        let nils = count(&c, &|n| matches!(n, Core::Var(_, name) if name == "nil"));
        assert_eq!((conses, nils), (2, 1));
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
        let c = core_of(
            "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(3)",
        );
        let mut ids = Vec::new();
        collect_ids(&c, &mut ids);
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(ids.len(), sorted.len(), "duplicate NodeIds found");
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
        assert_eq!(crate::run("fn a(n){ b(n) + 1 } fn b(n){ n * 2 } a(3)").unwrap(), crate::value::Value::Nat(7));
    }

    #[test]
    fn a_three_member_cycle_runs() {
        // n = 2 can pass while an n-ary bug lurks; pin n = 3.
        let src = "fn f(n){ if n == 0 { 0 } else { g(n - 1) } } \
                   fn g(n){ if n == 0 { 1 } else { h(n - 1) } } \
                   fn h(n){ if n == 0 { 2 } else { f(n - 1) } } f(7)";
        assert_eq!(crate::run(src).unwrap(), crate::value::Value::Nat(1));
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
        // raw AST though, so it must still not scramble the shape — which is what `fn_run_groups`'s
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
            crate::value::Value::Nat(3),
            "an enclosing `let` of the same name must lose to the run's `fn`"
        );
        assert_eq!(
            crate::run("fn g(x){ x * 10 } let sep = 0; fn f(x){ g(x) + sep } fn g(y){ y } f(3)").unwrap(),
            crate::value::Value::Nat(3),
            "a same-named `fn` from a PREVIOUS run must lose to this run's `fn`"
        );
        assert_eq!(
            crate::run("fn outer(g){ fn f(x){ g(x) } fn g(y){ y } f(3) } outer(|x| x * 10)").unwrap(),
            crate::value::Value::Nat(3),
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
        // shape `fn_run_groups` actually hands over for a run of independent `fn`s — it strips
        // self-edges, so its graphs are genuinely edgeless, not self-looping.
        assert_eq!(strongly_connected(&vec![Vec::new(); 4]), vec![vec![0], vec![1], vec![2], vec![3]]);
        // Self-loops must not change that (they cannot reach `strongly_connected` from
        // `fn_run_groups`, but a self-loop is still a legitimate SCC input and must stay a singleton).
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
        assert_eq!(value_of(src), crate::value::Value::Nat(21));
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
        assert_eq!(value_of("let f = || 2; f()"), crate::value::Value::Nat(2));
        assert_eq!(value_of("(|| 1)()"), crate::value::Value::Nat(1));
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
        assert!(matches!(crate::run(src), Ok(crate::value::Value::Nat(3))), "{:?}", crate::run(src));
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
        assert!(matches!(crate::interp::eval(&c), Ok(crate::value::Value::Nat(v)) if v == (n - 1) as u64));
    }
}
