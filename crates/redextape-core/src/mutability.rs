//! Which declarations a front-end with no `mut` makes mutable: exactly those an assignment reaches.
//!
//! The rxC front-end parses every declaration immutable and marks it here, once the whole tree
//! exists, because an assignment can follow its declaration by any distance. Resolution is the
//! binder's (`binder::assigned_bindings`), so an assignment reaches the binding `typeck` would check it
//! against: an inner declaration that shadows an outer one is marked alone, and a declaration that
//! shares a name with an assigned one elsewhere is not marked at all.

use crate::ast::{Block, Expr, Program, Stmt};
use crate::span::Span;
use std::collections::HashSet;

/// Mark mutable every `let` of `program` an assignment resolves to, by the span of its name.
///
/// Iterative, as the binder is: a front-end's tree can nest past any recursion budget.
pub(crate) fn mark_assigned_mutable(program: &mut Program) {
    let assigned = crate::binder::assigned_bindings(program);
    if assigned.is_empty() {
        return;
    }
    let mut blocks: Vec<&mut Block> = vec![&mut program.block];
    let mut exprs: Vec<&mut Expr> = Vec::new();
    let mut stmts: Vec<&mut Stmt> = Vec::new();
    loop {
        if let Some(b) = blocks.pop() {
            stmts.extend(b.stmts.iter_mut());
            exprs.extend(b.tail.as_deref_mut());
        } else if let Some(s) = stmts.pop() {
            stmt(s, &assigned, &mut blocks, &mut exprs, &mut stmts);
        } else if let Some(e) = exprs.pop() {
            expr(e, &mut blocks, &mut exprs);
        } else {
            return;
        }
    }
}

fn stmt<'a>(
    s: &'a mut Stmt,
    assigned: &HashSet<Span>,
    blocks: &mut Vec<&'a mut Block>,
    exprs: &mut Vec<&'a mut Expr>,
    stmts: &mut Vec<&'a mut Stmt>,
) {
    match s {
        Stmt::Let { mutable, name_span, value, .. } => {
            *mutable |= assigned.contains(name_span);
            exprs.push(value);
        }
        Stmt::Assign { value, .. } | Stmt::LetPat { value, .. } | Stmt::Expr(value) => exprs.push(value),
        Stmt::Fn { body, .. } => blocks.push(body),
        Stmt::While { cond, body, .. } => {
            exprs.push(cond);
            blocks.push(body);
        }
        Stmt::For { start, end, body, .. } => {
            exprs.push(start);
            exprs.push(end);
            blocks.push(body);
        }
        Stmt::ForEach { list, body, .. } => {
            exprs.push(list);
            blocks.push(body);
        }
        Stmt::Assert { cond, .. } => exprs.push(cond),
        Stmt::StepLoop { init, cond, step, body, .. } => {
            stmts.extend(init.iter_mut());
            exprs.extend(cond.as_mut());
            stmts.extend(step.as_deref_mut());
            blocks.push(body);
        }
        // rxC writes no `let … else`.
        Stmt::LetElse { .. }
        | Stmt::Error { .. }
        | Stmt::SumType { .. }
        | Stmt::RecordType { .. }
        | Stmt::IntConsts { .. }
        | Stmt::TypeAlias { .. } => {}
    }
}

/// Every block and expression `e` holds: a declaration can stand in any block.
fn expr<'a>(e: &'a mut Expr, blocks: &mut Vec<&'a mut Block>, exprs: &mut Vec<&'a mut Expr>) {
    match e {
        Expr::List { items, .. } | Expr::Tuple { items, .. } => exprs.extend(items.iter_mut()),
        Expr::Field { recv: inner, .. }
        | Expr::Project { recv: inner, .. }
        | Expr::Not { operand: inner, .. }
        | Expr::Neg { operand: inner, .. }
        | Expr::Cast { operand: inner, .. }
        | Expr::Annotated { operand: inner, .. }
        | Expr::Lambda { body: inner, .. } => {
            exprs.push(inner);
        }
        Expr::RecordLit { fields, base, .. } => {
            exprs.extend(fields.iter_mut().map(|field| &mut field.value));
            exprs.extend(base.as_deref_mut());
        }
        Expr::Binary { lhs, rhs, .. }
        | Expr::Range { start: lhs, end: rhs, .. }
        | Expr::Cons { head: lhs, tail: rhs, .. } => {
            exprs.push(lhs);
            exprs.push(rhs);
        }
        Expr::If { cond, then_blk, else_blk, .. } => {
            exprs.push(cond);
            blocks.push(then_blk);
            blocks.extend(else_blk.as_mut());
        }
        Expr::Block { block, .. } => blocks.push(block),
        Expr::Call { callee: head, args, .. } | Expr::Method { recv: head, args, .. } => {
            exprs.push(head);
            exprs.extend(args.iter_mut());
        }
        Expr::Return { value, .. } | Expr::Break { value, .. } => exprs.extend(value.as_deref_mut()),
        Expr::Loop { body, .. } => blocks.push(body),
        Expr::Match { scrutinee, arms, .. } => {
            exprs.push(scrutinee);
            for arm in arms {
                exprs.extend(arm.guard.as_mut());
                exprs.push(&mut arm.body);
            }
        }
        Expr::Nat { .. }
        | Expr::Bool { .. }
        | Expr::Var { .. }
        | Expr::Qualified { .. }
        | Expr::IntConst { .. }
        | Expr::Char { .. }
        | Expr::Str { .. }
        | Expr::Error { .. }
        | Expr::Continue { .. }
        | Expr::Fail { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::Stmt;
    use crate::language::{Language, ParseFor};

    /// Each declaration's name and whether it was marked, in source order.
    fn marks(src: &str) -> Vec<(String, bool)> {
        let program = Language::C.parse(src, ParseFor::Run).0.expect("parses");
        let mut out = Vec::new();
        let mut stack: Vec<&Stmt> = program.block.stmts.iter().rev().collect();
        while let Some(s) = stack.pop() {
            match s {
                Stmt::Let { name, mutable, .. } => out.push((name.clone(), *mutable)),
                Stmt::Fn { body, .. } => stack.extend(body.stmts.iter().rev()),
                Stmt::Expr(crate::ast::Expr::Block { block, .. }) => stack.extend(block.stmts.iter().rev()),
                Stmt::StepLoop { init, body, .. } => {
                    stack.extend(body.stmts.iter().rev());
                    stack.extend(init.iter().rev());
                }
                _ => {}
            }
        }
        out
    }

    #[test]
    fn only_the_declaration_an_assignment_resolves_to_is_mutable() {
        let src = "nat main() { nat a = 1; nat b = 2; b += a; { nat a = 3; a++; } return a + b; }";
        let want = [("a", false), ("b", true), ("a", true)].map(|(n, m)| (n.to_string(), m));
        assert_eq!(marks(src), want);
        assert!(matches!(crate::run_in(Language::C, src), Ok(crate::value::Value::Nat(4))));
    }

    #[test]
    fn a_loop_clause_declaration_is_marked_by_its_step() {
        let src = "nat main() { nat s = 0; for (nat i = 0; i < 3; i++) s += i; return s; }";
        let want = [("s", true), ("i", true)].map(|(n, m)| (n.to_string(), m));
        assert_eq!(marks(src), want);
    }
}
