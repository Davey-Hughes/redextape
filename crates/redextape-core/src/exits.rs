//! Where `break`, `continue` and `return` may stand, and which code always leaves or faults.
//!
//! An exit may stand in any position, a statement's or a value's, inside something it can leave: a
//! `break` or `continue` inside a loop of the same fn or closure body, a `return` inside a fn or
//! closure. `break value` leaves only a `loop`, which takes that value; a `while` or `for` has no value
//! to give. An exit with a label is for the loop of that name; the parser counted the loop bodies it
//! crosses on the way (`ast::ExitTarget`), and each walk here reads that count. `check` reports the
//! exits that break these rules; `typeck::infer_program` adds its diagnostics to the type errors.
//!
//! A `panic` faults in any position. `desugar` and the type checker rely on `always_exits`:
//! code after an item that always exits never runs, so a tail-less block ending in one
//! has whatever type its context asks for.

use crate::ast::{BinOp, Block, ExitLabel, ExitTarget, Expr, MatchForm, PatternKind, Stmt, crossed};
use crate::diagnostic::Diagnostic;
use crate::pattern::Sums;

/// True when `e` leaves its block on every path: an exit, a block with an item that always exits, an
/// `if` with `else` whose blocks both do, an exhaustive `match` whose reachable arms all do, a `loop`
/// that no `break` leaves, or an expression one of whose parts runs on every path and always exits,
/// as `return 0` does in `1 + return 0`. A step loop whose first turn must leave the function also
/// ends its enclosing block. `sums` is the program's, which a variant pattern's coverage reads.
///
/// Recursive over nested control positions, so the parser's `MAX_PARSE_DEPTH` bounds it; the parts
/// of an expression are a worklist, so a long chain of operators adds no depth.
#[must_use]
pub fn always_exits(e: &Expr, sums: &Sums) -> bool {
    let mut work = vec![e];
    while let Some(e) = work.pop() {
        let exits = match e {
            Expr::Break { .. } | Expr::Continue { .. } | Expr::Return { .. } | Expr::Fail { .. } => true,
            Expr::If { cond, then_blk, else_blk, .. } => {
                work.push(cond);
                else_blk
                    .as_ref()
                    .is_some_and(|else_blk| block_always_exits(then_blk, sums) && block_always_exits(else_blk, sums))
            }
            Expr::Match { form: MatchForm::Switch, .. } => !Turn::expr(e).falls_through,
            Expr::Match { scrutinee, arms, .. } => {
                work.push(scrutinee);
                // No earlier pattern can hide the first arm. Check its body before running coverage
                // analysis so a match that plainly falls through doesn't need the extra check.
                arms.first().is_some_and(|first| always_exits(&first.body, sums))
                    && crate::pattern::check_arms(arms, sums).is_ok_and(|report| {
                        report.missing.is_none()
                            && report.reachable_arms(arms).skip(1).all(|arm| always_exits(&arm.body, sums))
                    })
            }
            Expr::Block { block, .. } => block_always_exits(block, sums),
            Expr::Loop { body, .. } => !breaks_loop(body),
            // The right side of `&&` or `||` runs only when the left does not decide the answer.
            Expr::Binary { op: BinOp::And | BinOp::Or, lhs, .. } => {
                work.push(lhs);
                false
            }
            Expr::Binary { lhs, rhs, .. }
            | Expr::Range { start: lhs, end: rhs, .. }
            | Expr::Cons { head: lhs, tail: rhs, .. } => {
                work.extend([lhs.as_ref(), rhs.as_ref()]);
                false
            }
            Expr::List { items, .. } | Expr::Tuple { items, .. } => {
                work.extend(items);
                false
            }
            Expr::Call { callee: recv, args, .. } | Expr::Method { recv, args, .. } => {
                work.push(recv);
                work.extend(args);
                false
            }
            Expr::Project { recv, .. }
            | Expr::Field { recv, .. }
            | Expr::Not { operand: recv, .. }
            | Expr::Neg { operand: recv, .. }
            | Expr::Cast { operand: recv, .. }
            | Expr::Annotated { operand: recv, .. } => {
                work.push(recv);
                false
            }
            Expr::RecordLit { fields, base, .. } => {
                work.extend(fields.iter().map(|f| &f.value));
                work.extend(base.as_deref());
                false
            }
            _ => false,
        };
        if exits {
            return true;
        }
    }
    false
}

/// True when some `break` in `body` leaves the `loop` whose body it is: one that crosses exactly the loops
/// between, and so a bare one outside every loop nested in `body`. A fn or closure owns the exits inside it.
/// A worklist, like `check`.
pub(crate) fn breaks_loop(body: &Block) -> bool {
    // The count is of the loops of `body` around the node.
    let mut work: Vec<(&Expr, u32)> = Vec::new();
    let mut blocks = vec![(body, 0)];
    loop {
        if let Some((b, depth)) = blocks.pop() {
            for s in &b.stmts {
                match s {
                    Stmt::Let { value, .. } | Stmt::LetPat { value, .. } | Stmt::Assign { value, .. } => {
                        work.push((value, depth));
                    }
                    // An `else` block is no loop: it stands as deep as its `let`.
                    Stmt::LetElse { value, else_blk, .. } => {
                        work.push((value, depth));
                        blocks.push((else_blk, depth));
                    }
                    Stmt::While { cond, body, .. } => {
                        work.push((cond, depth));
                        blocks.push((body, depth + 1));
                    }
                    Stmt::For { start, end, body, .. } => {
                        work.extend([(start.as_ref(), depth), (end.as_ref(), depth)]);
                        blocks.push((body, depth + 1));
                    }
                    Stmt::ForEach { list, body, .. } => {
                        work.push((list, depth));
                        blocks.push((body, depth + 1));
                    }
                    Stmt::StepLoop { init, cond, step, body, .. } => {
                        work.extend(clause_values(init.iter().chain(step.as_deref())).map(|v| (v, depth)));
                        work.extend(cond.iter().map(|c| (c, depth)));
                        blocks.push((body, depth + 1));
                    }
                    Stmt::Expr(e) | Stmt::Assert { cond: e, .. } => work.push((e, depth)),
                    Stmt::Fn { .. }
                    | Stmt::Error { .. }
                    | Stmt::SumType { .. }
                    | Stmt::RecordType { .. }
                    | Stmt::IntConsts { .. }
                    | Stmt::TypeAlias { .. } => {}
                }
            }
            work.extend(b.tail.as_deref().map(|t| (t, depth)));
        } else if let Some((e, depth)) = work.pop() {
            match e {
                Expr::Break { label, .. } if crossed(label.as_ref()) == Some(depth) => return true,
                Expr::Break { value: Some(v), .. } | Expr::Return { value: Some(v), .. } => work.push((v, depth)),
                Expr::Loop { body, .. } => blocks.push((body, depth + 1)),
                Expr::If { cond, then_blk, else_blk, .. } => {
                    work.push((cond, depth));
                    blocks.push((then_blk, depth));
                    blocks.extend(else_blk.iter().map(|b| (b, depth)));
                }
                Expr::Match { scrutinee, arms, .. } => {
                    work.push((scrutinee, depth));
                    for arm in arms {
                        work.extend(arm.guard.iter().map(|guard| (guard, depth)));
                        work.push((&arm.body, depth));
                    }
                }
                Expr::Block { block, .. } => blocks.push((block, depth)),
                Expr::List { items, .. } | Expr::Tuple { items, .. } => work.extend(items.iter().map(|i| (i, depth))),
                Expr::Project { recv, .. }
                | Expr::Field { recv, .. }
                | Expr::Not { operand: recv, .. }
                | Expr::Neg { operand: recv, .. }
                | Expr::Cast { operand: recv, .. }
                | Expr::Annotated { operand: recv, .. } => {
                    work.push((recv, depth));
                }
                Expr::RecordLit { fields, base, .. } => {
                    work.extend(fields.iter().map(|f| (&f.value, depth)));
                    work.extend(base.as_deref().map(|b| (b, depth)));
                }
                Expr::Binary { lhs, rhs, .. }
                | Expr::Range { start: lhs, end: rhs, .. }
                | Expr::Cons { head: lhs, tail: rhs, .. } => {
                    work.extend([(lhs.as_ref(), depth), (rhs.as_ref(), depth)]);
                }
                Expr::Call { callee: recv, args, .. } | Expr::Method { recv, args, .. } => {
                    work.push((recv, depth));
                    work.extend(args.iter().map(|a| (a, depth)));
                }
                // A closure owns the exits inside it; the rest hold no expression.
                _ => {}
            }
        } else {
            return false;
        }
    }
}

/// True when some item of `b`, a statement or its tail, always exits.
#[must_use]
pub fn block_always_exits(b: &Block, sums: &Sums) -> bool {
    first_always_exiting(&b.stmts, sums).is_some() || b.tail.as_deref().is_some_and(|t| always_exits(t, sums))
}

/// The index of the first of `stmts` that always exits, if any: every item after it is unreachable.
#[must_use]
pub fn first_always_exiting(stmts: &[Stmt], sums: &Sums) -> Option<usize> {
    stmts.iter().position(|s| match s {
        Stmt::Expr(e)
        | Stmt::Assert { cond: e, .. }
        | Stmt::Let { value: e, .. }
        | Stmt::LetPat { value: e, .. }
        // Its `else` block always leaves, but runs only on a miss.
        | Stmt::LetElse { value: e, .. }
        | Stmt::Assign { value: e, .. } => always_exits(e, sums),
        Stmt::StepLoop { cond, body, body_first, .. } => {
            step_loop_exits_on_first_turn(cond.as_ref(), body, *body_first)
        }
        _ => false,
    })
}

/// A guaranteed first turn can't fall through if every path exits and none can break or continue
/// this loop. Nested loops' own exits don't count. A body that runs first has its first turn whatever
/// the condition.
pub(crate) fn step_loop_exits_on_first_turn(cond: Option<&Expr>, body: &Block, body_first: bool) -> bool {
    (body_first || cond.is_none() || matches!(cond, Some(Expr::Bool { value: true, .. })))
        && Turn::block(body) == Turn::LEAVES_FN
}

/// Only a continue can reach the step after exiting the body. A `for` whose condition is a literal
/// `false` never turns; a body that runs first does, and its step is the test that ends the loop.
pub(crate) fn step_loop_skips_step(cond: Option<&Expr>, body: &Block, body_first: bool) -> bool {
    if !body_first && matches!(cond, Some(Expr::Bool { value: false, .. })) {
        return true;
    }
    let turn = Turn::block(body);
    !turn.falls_through && !turn.continues
}

/// Whether some path through `stmts` reaches their end: a C `switch` section that does may not fall
/// through to the next. A `break`, which the section's own rules handle, leaves it.
pub(crate) fn falls_through(stmts: &[Stmt]) -> bool {
    Turn::stmts(stmts).falls_through
}

/// The cut used when lowering the body with the same literal-branch rules as the loop proof.
pub(crate) fn first_always_exiting_literal_branches(stmts: &[Stmt]) -> Option<usize> {
    stmts.iter().position(|stmt| !Turn::stmt(stmt).falls_through)
}

/// The paths that stay in the function on one turn of an rxC loop. A nested loop owns its
/// own `break` and `continue`, and an unreachable suffix contributes no paths.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Turn {
    falls_through: bool,
    breaks: bool,
    continues: bool,
}

impl Turn {
    const LEAVES_FN: Self = Self { falls_through: false, breaks: false, continues: false };
    const FALLS_THROUGH: Self = Self { falls_through: true, ..Self::LEAVES_FN };

    fn either(self, other: Self) -> Self {
        Self {
            falls_through: self.falls_through || other.falls_through,
            breaks: self.breaks || other.breaks,
            continues: self.continues || other.continues,
        }
    }

    fn stmts(stmts: &[Stmt]) -> Self {
        let mut turn = Self::FALLS_THROUGH;
        for stmt in stmts {
            turn = Self { falls_through: false, ..turn }.either(Self::stmt(stmt));
            if !turn.falls_through {
                return turn;
            }
        }
        turn
    }

    fn block(block: &Block) -> Self {
        let turn = Self::stmts(&block.stmts);
        if !turn.falls_through {
            return turn;
        }
        match block.tail.as_deref() {
            Some(tail) => Self { falls_through: false, ..turn }.either(Self::expr(tail)),
            None => turn,
        }
    }

    fn stmt(stmt: &Stmt) -> Self {
        match stmt {
            Stmt::Expr(expr) => Self::expr(expr),
            Stmt::StepLoop { cond, body, body_first, .. }
                if step_loop_exits_on_first_turn(cond.as_ref(), body, *body_first) =>
            {
                Self::LEAVES_FN
            }
            _ => Self::FALLS_THROUGH,
        }
    }

    fn expr(expr: &Expr) -> Self {
        match expr {
            Expr::Return { .. } | Expr::Fail { .. } => Self::LEAVES_FN,
            Expr::Break { .. } => Self { breaks: true, ..Self::LEAVES_FN },
            Expr::Continue { .. } => Self { continues: true, ..Self::LEAVES_FN },
            Expr::Block { block, .. } => Self::block(block),
            Expr::If { cond, then_blk, else_blk, .. } => match cond.as_ref() {
                Expr::Bool { value: true, .. } => Self::block(then_blk),
                Expr::Bool { value: false, .. } => else_blk.as_ref().map_or(Self::FALLS_THROUGH, Self::block),
                _ => Self::block(then_blk).either(else_blk.as_ref().map_or(Self::FALLS_THROUGH, Self::block)),
            },
            // A C `switch`: any arm may run, and with no catch-all last arm, none may.
            Expr::Match { arms, .. } => {
                let caught = arms.last().is_some_and(|arm| {
                    arm.guard.is_none() && matches!(arm.pattern.kind, PatternKind::Wildcard | PatternKind::Binding(_))
                });
                let start = if caught { Self::LEAVES_FN } else { Self::FALLS_THROUGH };
                arms.iter().fold(start, |turn, arm| turn.either(Self::expr(&arm.body)))
            }
            _ => Self::FALLS_THROUGH,
        }
    }
}

/// True when some exit in `b` would leave `b`: a `break` or `continue` for a loop around `b`, so one that
/// crosses every loop of `b` around it, or a `return` outside every fn and closure of `b`. A worklist, like `check`.
#[must_use]
pub fn has_exit(b: &Block) -> bool {
    any_exit(Vec::new(), vec![(b, 0)])
}

/// `has_exit` of an expression.
pub(crate) fn expr_has_exit(e: &Expr) -> bool {
    any_exit(vec![(e, 0)], Vec::new())
}

/// `has_exit` of any of `work` and `blocks`, each with how many loops of what is asked about are around it.
fn any_exit<'a>(mut work: Vec<(&'a Expr, u32)>, mut blocks: Vec<(&'a Block, u32)>) -> bool {
    loop {
        if let Some((b, depth)) = blocks.pop() {
            for s in &b.stmts {
                match s {
                    Stmt::Let { value, .. } | Stmt::LetPat { value, .. } | Stmt::Assign { value, .. } => {
                        work.push((value, depth));
                    }
                    Stmt::LetElse { value, else_blk, .. } => {
                        work.push((value, depth));
                        blocks.push((else_blk, depth));
                    }
                    Stmt::While { cond, body, .. } => {
                        work.push((cond, depth));
                        blocks.push((body, depth + 1));
                    }
                    Stmt::For { start, end, body, .. } => {
                        work.push((start, depth));
                        work.push((end, depth));
                        blocks.push((body, depth + 1));
                    }
                    Stmt::ForEach { list, body, .. } => {
                        work.push((list, depth));
                        blocks.push((body, depth + 1));
                    }
                    Stmt::StepLoop { init, cond, step, body, .. } => {
                        work.extend(clause_values(init.iter().chain(step.as_deref())).map(|v| (v, depth)));
                        work.extend(cond.iter().map(|c| (c, depth)));
                        blocks.push((body, depth + 1));
                    }
                    Stmt::Expr(e) | Stmt::Assert { cond: e, .. } => work.push((e, depth)),
                    Stmt::Fn { .. }
                    | Stmt::Error { .. }
                    | Stmt::SumType { .. }
                    | Stmt::RecordType { .. }
                    | Stmt::IntConsts { .. }
                    | Stmt::TypeAlias { .. } => {}
                }
            }
            work.extend(b.tail.as_deref().map(|t| (t, depth)));
        } else if let Some((e, depth)) = work.pop() {
            match e {
                Expr::Break { label, .. } | Expr::Continue { label, .. }
                    if crossed(label.as_ref()).is_some_and(|n| n >= depth) =>
                {
                    return true;
                }
                Expr::Return { .. } => return true,
                Expr::Break { value: Some(v), .. } => work.push((v, depth)),
                Expr::Loop { body, .. } => blocks.push((body, depth + 1)),
                Expr::If { cond, then_blk, else_blk, .. } => {
                    work.push((cond, depth));
                    blocks.push((then_blk, depth));
                    blocks.extend(else_blk.iter().map(|b| (b, depth)));
                }
                Expr::Match { scrutinee, arms, .. } => {
                    work.push((scrutinee, depth));
                    for arm in arms {
                        work.extend(arm.guard.as_ref().map(|guard| (guard, depth)));
                        work.push((&arm.body, depth));
                    }
                }
                Expr::Block { block, .. } => blocks.push((block, depth)),
                Expr::List { items, .. } | Expr::Tuple { items, .. } => work.extend(items.iter().map(|i| (i, depth))),
                Expr::Project { recv, .. }
                | Expr::Field { recv, .. }
                | Expr::Not { operand: recv, .. }
                | Expr::Neg { operand: recv, .. }
                | Expr::Cast { operand: recv, .. }
                | Expr::Annotated { operand: recv, .. } => {
                    work.push((recv, depth));
                }
                Expr::RecordLit { fields, base, .. } => {
                    work.extend(fields.iter().map(|f| (&f.value, depth)));
                    work.extend(base.as_deref().map(|b| (b, depth)));
                }
                Expr::Binary { lhs, rhs, .. }
                | Expr::Range { start: lhs, end: rhs, .. }
                | Expr::Cons { head: lhs, tail: rhs, .. } => {
                    work.push((lhs, depth));
                    work.push((rhs, depth));
                }
                Expr::Call { callee: recv, args, .. } | Expr::Method { recv, args, .. } => {
                    work.push((recv, depth));
                    work.extend(args.iter().map(|a| (a, depth)));
                }
                _ => {}
            }
        } else {
            return false;
        }
    }
}

/// The loop a bare `break` or `continue` would leave, as seen from where it stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LoopKind {
    /// No loop encloses it.
    None,
    /// The nearest loop is outside the fn or closure it stands in.
    Outside,
    /// A `while`, `for` or rxC step loop of the same fn or closure body, which has no value.
    Statement,
    /// A `loop` of the same fn or closure body, whose `break` may carry its value.
    Value,
}

/// What the walk knows at one node.
#[derive(Clone, Copy)]
struct Ctx {
    /// A fn or closure encloses it.
    in_fn: bool,
    looped: LoopKind,
}

impl Ctx {
    /// A fn or closure body.
    fn body(self) -> Ctx {
        let looped = if self.looped == LoopKind::None { LoopKind::None } else { LoopKind::Outside };
        Ctx { in_fn: true, looped }
    }

    /// The body of a `while`, `for` or step loop.
    fn loop_body(self) -> Ctx {
        Ctx { looped: LoopKind::Statement, ..self }
    }

    /// The body of a `loop`.
    fn value_loop_body(self) -> Ctx {
        Ctx { looped: LoopKind::Value, ..self }
    }
}

enum Work<'a> {
    E(&'a Expr, Ctx),
    B(&'a Block, Ctx),
}

/// Every exit in `program_block` that has nothing to leave, and every `break` with a value that
/// would leave a loop with no value, in source order. A worklist, not recursion, so it is safe on
/// any tree the parser returns.
#[must_use]
pub fn check(program_block: &Block) -> Vec<Diagnostic> {
    let top = Ctx { in_fn: false, looped: LoopKind::None };
    let mut out = Vec::new();
    let mut work = vec![Work::B(program_block, top)];
    while let Some(w) = work.pop() {
        match w {
            Work::B(b, cx) => {
                for s in &b.stmts {
                    stmt(s, cx, &mut work);
                }
                if let Some(tail) = b.tail.as_deref() {
                    work.push(Work::E(tail, cx));
                }
            }
            Work::E(e, cx) => expr(e, cx, &mut work, &mut out),
        }
    }
    out.sort_by_key(|d| d.span.start);
    out
}

/// The expressions a `StepLoop`'s `init` and `step` hold: a declaration's or an assignment's value,
/// or the clause's own expression. No front-end puts any other statement there.
pub(crate) fn clause_values<'a>(clauses: impl IntoIterator<Item = &'a Stmt>) -> impl Iterator<Item = &'a Expr> {
    clauses.into_iter().filter_map(|s| match s {
        Stmt::Let { value, .. } | Stmt::Assign { value, .. } | Stmt::Expr(value) => Some(value),
        _ => None,
    })
}

fn stmt<'a>(s: &'a Stmt, cx: Ctx, work: &mut Vec<Work<'a>>) {
    match s {
        Stmt::Let { value, .. } | Stmt::LetPat { value, .. } | Stmt::Assign { value, .. } => {
            work.push(Work::E(value, cx));
        }
        Stmt::LetElse { value, else_blk, .. } => {
            work.push(Work::E(value, cx));
            work.push(Work::B(else_blk, cx));
        }
        Stmt::Fn { body, .. } => work.push(Work::B(body, cx.body())),
        Stmt::While { cond, body, .. } => {
            work.push(Work::E(cond, cx));
            work.push(Work::B(body, cx.loop_body()));
        }
        Stmt::For { start, end, body, .. } => {
            work.push(Work::E(start, cx));
            work.push(Work::E(end, cx));
            work.push(Work::B(body, cx.loop_body()));
        }
        Stmt::ForEach { list, body, .. } => {
            work.push(Work::E(list, cx));
            work.push(Work::B(body, cx.loop_body()));
        }
        Stmt::StepLoop { init, cond, step, body, .. } => {
            work.extend(clause_values(init.iter().chain(step.as_deref())).map(|v| Work::E(v, cx)));
            work.extend(cond.iter().map(|c| Work::E(c, cx)));
            work.push(Work::B(body, cx.loop_body()));
        }
        Stmt::Expr(e) => work.push(Work::E(e, cx)),
        Stmt::Assert { cond, .. } => work.push(Work::E(cond, cx)),
        Stmt::Error { .. }
        | Stmt::SumType { .. }
        | Stmt::RecordType { .. }
        | Stmt::IntConsts { .. }
        | Stmt::TypeAlias { .. } => {}
    }
}

/// The loop an exit standing at `cx` is for, or the error at a label that names none it can be for.
fn exit_loop(label: Option<&ExitLabel>, cx: Ctx) -> Result<LoopKind, Diagnostic> {
    let Some(ExitLabel { label, target }) = label else { return Ok(cx.looped) };
    match target {
        ExitTarget::Loop { takes_value: true, .. } => Ok(LoopKind::Value),
        ExitTarget::Loop { takes_value: false, .. } => Ok(LoopKind::Statement),
        ExitTarget::OutsideBody => Ok(LoopKind::Outside),
        ExitTarget::Unknown => Err(Diagnostic::error(label.span, format!("unknown label `{}`", label.name))),
        ExitTarget::OwnCondition => {
            Err(Diagnostic::error(label.span, "an exit in a `while` condition cannot name its own loop"))
        }
    }
}

fn expr<'a>(e: &'a Expr, cx: Ctx, work: &mut Vec<Work<'a>>, out: &mut Vec<Diagnostic>) {
    match e {
        Expr::Break { label, value, span } => {
            match exit_loop(label.as_ref(), cx) {
                Err(refused) => out.push(refused),
                Ok(LoopKind::None) => out.push(Diagnostic::error(*span, "`break` outside a loop")),
                Ok(LoopKind::Outside) => out.push(Diagnostic::error(*span, "`break` cannot leave a closure or `fn`")),
                Ok(LoopKind::Statement) if value.is_some() => {
                    out.push(Diagnostic::error(*span, "`break` with a value is only allowed in a `loop`"));
                }
                Ok(LoopKind::Statement | LoopKind::Value) => {}
            }
            // The value is computed where the `break` stands, so its own exits leave what this one does.
            if let Some(value) = value {
                work.push(Work::E(value, cx));
            }
        }
        Expr::Continue { label, span } => match exit_loop(label.as_ref(), cx) {
            Err(refused) => out.push(refused),
            Ok(LoopKind::None) => out.push(Diagnostic::error(*span, "`continue` outside a loop")),
            Ok(LoopKind::Outside) => out.push(Diagnostic::error(*span, "`continue` cannot leave a closure or `fn`")),
            Ok(LoopKind::Statement | LoopKind::Value) => {}
        },
        Expr::Return { value, span } => {
            if !cx.in_fn {
                out.push(Diagnostic::error(*span, "`return` outside a function"));
            }
            if let Some(value) = value {
                work.push(Work::E(value, cx));
            }
        }
        Expr::Loop { body, .. } => work.push(Work::B(body, cx.value_loop_body())),
        Expr::If { cond, then_blk, else_blk, .. } => {
            work.push(Work::E(cond, cx));
            work.push(Work::B(then_blk, cx));
            if let Some(else_blk) = else_blk {
                work.push(Work::B(else_blk, cx));
            }
        }
        // Reported as what is written: the `return` in its made arm is the parser's.
        Expr::Match { scrutinee, form: MatchForm::Question(at), .. } => {
            if !cx.in_fn {
                out.push(Diagnostic::error(*at, "`?` outside a function"));
            }
            work.push(Work::E(scrutinee, cx));
        }
        Expr::Match { scrutinee, arms, .. } => {
            work.push(Work::E(scrutinee, cx));
            for arm in arms {
                work.extend(arm.guard.as_ref().map(|guard| Work::E(guard, cx)));
                work.push(Work::E(&arm.body, cx));
            }
        }
        Expr::Block { block, .. } => work.push(Work::B(block, cx)),
        Expr::Lambda { body, .. } => work.push(Work::E(body, cx.body())),
        Expr::List { items, .. } | Expr::Tuple { items, .. } => work.extend(items.iter().map(|i| Work::E(i, cx))),
        Expr::Project { recv, .. }
        | Expr::Field { recv, .. }
        | Expr::Not { operand: recv, .. }
        | Expr::Neg { operand: recv, .. }
        | Expr::Cast { operand: recv, .. }
        | Expr::Annotated { operand: recv, .. } => {
            work.push(Work::E(recv, cx));
        }
        Expr::RecordLit { fields, base, .. } => {
            work.extend(fields.iter().map(|f| Work::E(&f.value, cx)));
            work.extend(base.as_deref().map(|b| Work::E(b, cx)));
        }
        Expr::Binary { lhs, rhs, .. }
        | Expr::Range { start: lhs, end: rhs, .. }
        | Expr::Cons { head: lhs, tail: rhs, .. } => {
            work.push(Work::E(lhs, cx));
            work.push(Work::E(rhs, cx));
        }
        Expr::Call { callee: recv, args, .. } | Expr::Method { recv, args, .. } => {
            work.push(Work::E(recv, cx));
            work.extend(args.iter().map(|a| Work::E(a, cx)));
        }
        Expr::Nat { .. }
        | Expr::Bool { .. }
        | Expr::Var { .. }
        | Expr::Qualified { .. }
        | Expr::IntConst { .. }
        | Expr::Char { .. }
        | Expr::Str { .. }
        | Expr::Error { .. }
        | Expr::Fail { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages(src: &str) -> Vec<(String, String)> {
        let (program, diags) = crate::parser::parse(src);
        assert!(diags.is_empty(), "{src}: {diags:?}");
        check(&program.expect("parses").block)
            .into_iter()
            .map(|d| (src[d.span.start..d.span.end].to_string(), d.message))
            .collect()
    }

    fn says(src: &str, at: &str, message: &str) {
        assert_eq!(messages(src), vec![(at.to_string(), message.to_string())], "{src}");
    }

    #[test]
    fn exits_in_control_positions_are_allowed() {
        for src in [
            "fn f(x) { if x > 0 { return 1; } return 2; } f(1)",
            "fn f(x) { if x > 0 { return 1 } else { 2 } } f(1)",
            "fn f(x) { { return x } } f(1)",
            "while true { if true { break; } else { continue; } }",
            "for i in 0..3 { { continue } }",
            "let f = |x| return x; f(1)",
            "let f = || { while true { break; } 1 }; f()",
            "fn f() { while true { return 1; } 2 } f()",
            "let v = { while true { break; } 1 }; v",
            "fn f() { return; } f()",
        ] {
            assert_eq!(messages(src), Vec::new(), "{src}");
        }
    }

    #[test]
    fn an_exit_in_a_value_position_is_allowed() {
        for src in [
            "fn f() { (return 1) + 2 } f()",
            "fn f(c) { let v = if c { 1 } else { return 0 }; v } f(true)",
            "while true { f(break); }",
            "for i in 0..2 { while if i == 0 { continue } else { false } { } }",
            "fn f() { let v = { return 1; }; v } f()",
            "fn f() { for i in 0..return 1 { } } f()",
            "fn f() { [return 1] } f()",
            "fn f() { let v = { while true { return 1; } 2 }; v } f()",
            "let v = loop { break 1 }; v",
            "loop { if true { break; } }",
            "let v = loop { while true { break; } break 2 }; v",
        ] {
            assert_eq!(messages(src), Vec::new(), "{src}");
        }
    }

    #[test]
    fn an_exit_with_nothing_to_leave_says_what_is_missing() {
        says("break", "break", "`break` outside a loop");
        says("break 1", "break 1", "`break` outside a loop");
        says("fn f() { continue; } f()", "continue", "`continue` outside a loop");
        says("while true { let f = || { break; }; }", "break", "`break` cannot leave a closure or `fn`");
        says("loop { let f = || { break 1 }; }", "break 1", "`break` cannot leave a closure or `fn`");
        says("for i in 0..1 { fn g() { continue; } }", "continue", "`continue` cannot leave a closure or `fn`");
        says("return 1", "return 1", "`return` outside a function");
        says("while true { return; }", "return", "`return` outside a function");
        says("loop { return 1 }", "return 1", "`return` outside a function");
        // A `while`'s condition runs before its body, so an exit there leaves the loop around it.
        says("while if true { continue } else { true } { }", "continue", "`continue` outside a loop");
    }

    #[test]
    fn only_a_loop_expression_takes_a_break_value() {
        let msg = "`break` with a value is only allowed in a `loop`";
        says("while true { break 1; }", "break 1", msg);
        says("for i in 0..3 { break i; }", "break i", msg);
        says("loop { while true { break 1; } }", "break 1", msg);
        assert_eq!(messages("while true { loop { break 1; } break; }"), Vec::new());
    }

    #[test]
    fn always_exits_needs_every_path_to_leave() {
        let tail = |src: &str| {
            let (program, _) = crate::parser::parse(src);
            let program = program.expect("parses");
            let sums = Sums::of(&program);
            let block = program.block;
            match (block.tail.as_deref(), block.stmts.last()) {
                (Some(tail), _) => always_exits(tail, &sums),
                (None, Some(Stmt::Expr(e))) => always_exits(e, &sums),
                _ => panic!("{src} has no item"),
            }
        };
        assert!(tail("return 1"));
        assert!(tail("{ f(); break; }"));
        assert!(tail("if c { return 1 } else { continue }"));
        assert!(tail("if c { return 1 } else if d { break } else { { return 2; } }"));
        assert!(!tail("if c { return 1 } else { 2 }"));
        assert!(!tail("if c { return 1; }"));
        assert!(!tail("{ while c { break; } }"));
        assert!(!tail("{ let x = 1; x }"));
        assert!(tail("match n { _ => return 7, 0 => {} }"));
        assert!(tail("match b { true => return 1, false => return 2, _ => {} }"));
        assert!(!tail("match n { 0 => return 7 }"));
        assert!(!tail("match n { _ if n > 0 => return 7, _ => {} }"));
        // A variant's coverage reads the program's own declaration.
        let o = "enum Option<T> { None, Some(T) } ";
        assert!(tail(&format!("{o}match o {{ Option::None => return 1, Option::Some(_) => break }}")));
        assert!(!tail(&format!("{o}match o {{ Option::Some(_) => break }}")));
        assert!(tail(&format!("{o}if let Option::Some(_) = o {{ return 1 }} else {{ break }}")));
        assert!(!tail(&format!("{o}if let Option::Some(_) = o {{ return 1 }}")));
        // A `loop` leaves only by a `break` of its own, and a value is wanted before its user goes on.
        assert!(tail("loop { return 1; }"));
        assert!(tail("loop { }"));
        assert!(!tail("loop { break; }"));
        assert!(!tail("loop { if c { break 1 } }"));
        assert!(tail("loop { loop { break; } }"));
        assert!(tail("loop { while c { break; } }"));
        assert!(tail("loop { let f = || { loop { break 1 } }; }"));
        assert!(tail("(return 1) + 2"));
        assert!(tail("{ let x = return 1; x }"));
        assert!(tail("f(1, continue)"));
        assert!(!tail("c && (return 1)"));
    }

    /// No value rxC writes holds an exit, so one is put there by hand: each walk reads every declaration
    /// of a `for`, not the first alone.
    #[test]
    fn an_exit_in_a_later_declaration_of_a_for_is_found() {
        let src = "nat main() { for (nat i = 0, s = 1; i < s; i++) { } return 0; }";
        let (program, _) = crate::language::Language::C.parse(src, crate::language::ParseFor::Run);
        let mut program = program.expect("parses");
        let Some(Stmt::Fn { body, .. }) = program.block.stmts.first_mut() else { panic!("a function") };
        body.stmts.truncate(1);
        let Some(Stmt::StepLoop { init, .. }) = body.stmts.first_mut() else { panic!("a `for`") };
        let Some(Stmt::Let { value, .. }) = init.last_mut() else { panic!("a declaration") };
        let at = value.span();
        *value = Expr::Break { label: None, value: None, span: at };
        assert_eq!((has_exit(body), breaks_loop(body)), (true, true));
        let refused: Vec<_> = check(&program.block).into_iter().map(|d| d.span).collect();
        assert_eq!(refused, [at]);
    }

    #[test]
    fn exit_inside_neg_and_cast_is_detected() {
        let s = crate::span::Span::new(0, 1);
        let neg_break = Expr::Neg { operand: Box::new(Expr::Break { label: None, value: None, span: s }), span: s };
        let cast_return = Expr::Cast {
            target: crate::ast::CastTarget::Int,
            operand: Box::new(Expr::Return { value: None, span: s }),
            span: s,
        };
        let sums = Sums::default();
        assert!(always_exits(&neg_break, &sums));
        assert!(always_exits(&cast_return, &sums));
        let neg_blk = Block { stmts: vec![], tail: Some(Box::new(neg_break)), span: s };
        let cast_blk = Block { stmts: vec![], tail: Some(Box::new(cast_return)), span: s };
        assert!(breaks_loop(&neg_blk));
        assert!(has_exit(&neg_blk));
        assert!(has_exit(&cast_blk));
    }
}
