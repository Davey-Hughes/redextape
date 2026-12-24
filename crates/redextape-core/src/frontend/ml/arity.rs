//! What an application means all at once. `Lowering::apply` leaves each written application as one
//! call of every argument, and this pass shapes it by what its callee owes, which needs the whole tree:
//! a `let rec … and …` member calls a later one.
//!
//! A name owes the arity of the function it binds: a `let rec` or `and` member, or a `let`
//! of a `fun`, of a name that owes, or of a partial application, which owes what it left. An annotated
//! one, `(add : t)`, owes the same. A library function, `List.map`, owes its parameter count, as no
//! binding can shadow it. In `h a1 … an` with a bare `h` owing k, n = k is one call, n > k calls the
//! first k and then calls the result with the rest, and 0 < n < k is one lambda for the owed suffix
//! that calls `h` with all k. Every other callee, a parameter, a call's result or a name written in
//! parentheses, takes all its arguments in one call, so a function it receives must be passed them all
//! at once.
//!
//! A nonrecursive `let` sees the scope before it; a `let rec … and …` group sees all of itself.
//! Parameters, pattern bindings, a `let` pattern's names and `let`s of unknown arity shadow what came
//! before. `fst` and `snd`, where nothing binds them, owe 1.

use crate::ast::{Block, Expr, Param, Stmt};
use crate::diagnostic::Diagnostic;
use crate::language::Language;
use crate::span::Span;

/// Limit the generated AST separately from the parsed tokens: one short call can fill many slots.
const MAX_PARTIAL_APPLICATION_NODES: usize = crate::parser::MAX_TOKENS;

/// Shapes applications by what their callees owe. On exhaustion the rest of the tree stays as parsed.
pub(super) fn resolve(block: &mut Block) -> Result<(), Diagnostic> {
    Resolver { scope: Vec::new(), next: 0, remaining: MAX_PARTIAL_APPLICATION_NODES }.block(block).map_err(|span| {
        Diagnostic::error(
            span,
            format!(
                "rxML program exceeds the partial application expansion limit of {MAX_PARTIAL_APPLICATION_NODES} nodes"
            ),
        )
    })
}

struct Resolver {
    /// Arity alone lets even long alias chains share what a wide function owes at constant cost.
    scope: Vec<(String, Option<usize>)>,
    next: usize,
    remaining: usize,
}

impl Resolver {
    /// What `name` owes: its binding's in scope, or else, for a library function (`List.map`), its
    /// parameter count in the all-at-once library, and for an unbound `fst` or `snd`, one. Only a
    /// name with a `.` asks the library: the library's own parse runs this pass while the library is
    /// being built, and its reader refuses every such name first, so that parse never asks.
    fn lookup(&self, name: &str) -> Option<usize> {
        if let Some((_, owed)) = self.scope.iter().rev().find(|(n, _)| n == name) {
            return *owed;
        }
        if !name.contains('.') {
            return matches!(name, "fst" | "snd").then_some(1);
        }
        match &crate::library::of(Language::Ml, false).named(name)?.stmt {
            Stmt::Fn { params, .. } => Some(params.len()),
            _ => None,
        }
    }

    fn shadow(&mut self, name: &str) {
        self.scope.push((name.to_string(), None));
    }

    /// Reserve `$ml$` for these bindings: a single `$` also prefixes helpers inserted by desugaring.
    fn mint(&mut self) -> String {
        let id = self.next;
        self.next += 1;
        format!("$ml${id}")
    }

    fn block(&mut self, b: &mut Block) -> Result<(), Span> {
        let mark = self.scope.len();
        self.stmts(&mut b.stmts)?;
        if let Some(tail) = &mut b.tail {
            self.expr(tail)?;
        }
        self.scope.truncate(mark);
        Ok(())
    }

    fn stmts(&mut self, stmts: &mut [Stmt]) -> Result<(), Span> {
        let mut i = 0;
        while i < stmts.len() {
            if let Stmt::Let { name, value, .. } = &mut stmts[i] {
                let owed = self.expr(value)?;
                self.scope.push((name.clone(), owed));
                i += 1;
                continue;
            }
            if let Stmt::LetPat { pattern, value, .. } = &mut stmts[i] {
                self.expr(value)?;
                for (name, _) in pattern.bindings() {
                    self.shadow(name);
                }
                i += 1;
                continue;
            }
            if !matches!(stmts[i], Stmt::Fn { .. }) {
                i += 1;
                continue;
            }
            // A `let rec` group: its first member starts a run and each `and` continues it.
            let end =
                i + 1 + stmts[i + 1..].iter().take_while(|s| matches!(s, Stmt::Fn { starts_run: false, .. })).count();
            for s in &stmts[i..end] {
                if let Stmt::Fn { name, params, .. } = s {
                    self.scope.push((name.clone(), Some(params.len())));
                }
            }
            for s in &mut stmts[i..end] {
                if let Stmt::Fn { params, body, .. } = s {
                    let mark = self.scope.len();
                    for p in params.iter() {
                        self.shadow(&p.name);
                    }
                    self.block(body)?;
                    self.scope.truncate(mark);
                }
            }
            i = end;
        }
        Ok(())
    }

    /// Shapes the applications in `e` and answers what `e`'s value owes.
    fn expr(&mut self, e: &mut Expr) -> Result<Option<usize>, Span> {
        if matches!(e, Expr::Binary { .. }) {
            // Iterative down the left spine: an operator chain nests one level per operator, which no
            // parse depth limits.
            let mut rights = Vec::new();
            let mut cur = e;
            while let Expr::Binary { lhs, rhs, .. } = cur {
                rights.push(&mut **rhs);
                cur = &mut **lhs;
            }
            self.expr(cur)?;
            for r in rights.into_iter().rev() {
                self.expr(r)?;
            }
            return Ok(None);
        }
        Ok(match e {
            Expr::Var { name, .. } => self.lookup(name),
            Expr::Lambda { params, body, .. } => {
                let mark = self.scope.len();
                for p in params.iter() {
                    self.shadow(&p.name);
                }
                self.expr(body)?;
                self.scope.truncate(mark);
                Some(params.len())
            }
            Expr::Call { .. } => return self.call(e),
            Expr::Cons { head, tail, .. } => {
                self.expr(head)?;
                self.expr(tail)?;
                None
            }
            Expr::Not { operand, .. } | Expr::Neg { operand, .. } | Expr::Cast { operand, .. } => {
                self.expr(operand)?;
                None
            }
            // An annotation is no function boundary: `(add : t)` owes what `add` does.
            Expr::Annotated { operand, .. } => return self.expr(operand),
            Expr::List { items, .. } | Expr::Tuple { items, .. } => {
                for item in items {
                    self.expr(item)?;
                }
                None
            }
            Expr::Block { block, .. } => {
                self.block(block)?;
                None
            }
            // A field may hold a partial application, `{ f = add 1 }`, as a list item may.
            Expr::RecordLit { fields, base, .. } => {
                if let Some(base) = base {
                    self.expr(base)?;
                }
                for field in fields {
                    self.expr(&mut field.value)?;
                }
                None
            }
            Expr::Field { recv, .. } => {
                self.expr(recv)?;
                None
            }
            Expr::If { cond, then_blk, else_blk, .. } => {
                self.expr(cond)?;
                self.block(then_blk)?;
                if let Some(b) = else_blk {
                    self.block(b)?;
                }
                None
            }
            Expr::Match { scrutinee, arms, .. } => {
                self.expr(scrutinee)?;
                for arm in arms {
                    let mark = self.scope.len();
                    for (name, _) in arm.pattern.bindings() {
                        self.shadow(name);
                    }
                    if let Some(guard) = &mut arm.guard {
                        self.expr(guard)?;
                    }
                    self.expr(&mut arm.body)?;
                    self.scope.truncate(mark);
                }
                None
            }
            // `Binary` is walked above, down the left spine. A literal or a constructor's name owes
            // nothing, and the rxML parser builds none of the rest.
            Expr::Binary { .. }
            | Expr::Nat { .. }
            | Expr::Bool { .. }
            | Expr::Char { .. }
            | Expr::Str { .. }
            | Expr::Qualified { .. }
            | Expr::Project { .. }
            | Expr::Method { .. }
            | Expr::Error { .. }
            | Expr::Break { .. }
            | Expr::Continue { .. }
            | Expr::Return { .. }
            | Expr::Loop { .. }
            | Expr::Range { .. }
            | Expr::Fail { .. }
            | Expr::IntConst { .. } => None,
        })
    }

    /// `x |> h a` and `h a @@ x` apply `h a` to one more argument, and only those build a call whose
    /// callee is a call starting where it does, at `h`: `(h a) x` starts at its parenthesis. When `h`
    /// still owes arguments after `a`, the two calls become `h a x`, so no closure holds `h a` between
    /// them. The arguments keep their order, `a` before `x`.
    fn merge_piped(&self, callee: &mut Box<Expr>, args: &mut Vec<Expr>, span: Span) {
        let Expr::Call { callee: head, args: inner, span: inner_span } = &mut **callee else { return };
        let Expr::Var { name, span: at } = &**head else { return };
        let owes = |k: usize| inner.len() < k;
        if at.start != inner_span.start || inner_span.start != span.start || !self.lookup(name).is_some_and(owes) {
            return;
        }
        let mut merged = std::mem::take(inner);
        merged.append(args);
        *args = merged;
        let head = std::mem::replace(&mut **head, Expr::Nat { value: 0, span });
        **callee = head;
    }

    /// One written application, `h a1 … an`.
    fn call(&mut self, e: &mut Expr) -> Result<Option<usize>, Span> {
        let Expr::Call { callee, args, span } = e else { return Ok(None) };
        self.merge_piped(callee, args, *span);
        // A callee in parentheses starts after the application does.
        let owed = match &mut **callee {
            Expr::Var { name, span: at } if at.start == span.start => self.lookup(name),
            Expr::Var { .. } => None,
            other => {
                self.expr(other)?;
                None
            }
        };
        for a in args.iter_mut() {
            self.expr(a)?;
        }
        let Some(k) = owed else { return Ok(None) };
        let n = args.len();
        if n == k {
            return Ok(None);
        }
        let span = *span;
        if n > k {
            let h = std::mem::replace(&mut **callee, Expr::Nat { value: 0, span });
            let rest = args.split_off(k);
            let first = std::mem::replace(args, rest);
            let inner = Span::new(span.start, first[k - 1].span().end);
            **callee = Expr::Call { callee: Box::new(h), args: first, span: inner };
            return Ok(None);
        }
        let missing = k - n;
        let eager = args.iter().filter(|arg| !copyable_argument(arg)).count();
        // Pay for the call, lambda, optional block, and each new binding and variable use.
        let cost = 2 + usize::from(eager != 0) + 2 * (missing + eager);
        self.remaining = self.remaining.checked_sub(cost).ok_or(span)?;
        let h = std::mem::replace(&mut **callee, Expr::Nat { value: 0, span });
        // Partial: a literal or a name is copied into the call, and anything else is evaluated once, here
        // and in order, so a fault in it is not put off until the closure is called.
        let mut stmts = Vec::with_capacity(eager);
        let mut passed = Vec::with_capacity(k);
        for arg in std::mem::take(args) {
            if copyable_argument(&arg) {
                passed.push(arg);
                continue;
            }
            let name = self.mint();
            passed.push(Expr::Var { name: name.clone(), span });
            stmts.push(Stmt::Let { name, mutable: false, value: arg, name_span: span, span, ty: None });
        }
        let mut params = Vec::with_capacity(missing);
        for _ in 0..missing {
            let name = self.mint();
            passed.push(Expr::Var { name: name.clone(), span });
            params.push(Param { name, span, ty: None, pattern: None });
        }
        let body = Expr::Call { callee: Box::new(h), args: passed, span };
        let lambda = Expr::Lambda { params, body: Box::new(body), span };
        *e = if stmts.is_empty() {
            lambda
        } else {
            Expr::Block { block: Box::new(Block { stmts, tail: Some(Box::new(lambda)), span }), span }
        };
        Ok(Some(missing))
    }
}

fn copyable_argument(arg: &Expr) -> bool {
    matches!(arg.unannotated(), Expr::Nat { .. } | Expr::Bool { .. } | Expr::Char { .. } | Expr::Var { .. })
}
