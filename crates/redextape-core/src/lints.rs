//! Lint rules over the surface AST.
//!
//! These rules are syntactic and run only on a program with no error-severity diagnostic, so they
//! never add noise to a file that is already broken.
//!
//! `check` is fully recursive over the surface tree (`block` → `stmt` → `expr` → `block`, mutually).
//! `desugar.rs`'s `free_member_refs` walks the same shape of scoping rule ITERATIVELY instead, and
//! says why: "a recursive walk here would abort the process with an uncatchable stack overflow." This
//! module relies on a guard it never names itself to be safe from the same failure: `check` is given only
//! a program the crate root's `front_end_with` or `diagnostics_with` has parsed and typechecked with no
//! error-severity diagnostic, and `typeck.rs`'s `MAX_TYPE_DEPTH`
//! bounds every program that clears that gate to a nesting typeck itself can recurse over — a program
//! deep enough to matter here has already failed typechecking with "expression nested too deeply"
//! first, and `check` never sees it. `check` is `pub`: a caller that skips that gate and hands it an
//! unchecked tree loses this guarantee and can recurse without bound.

use crate::ast::{Block, ExitLabel, Expr, IfLetElse, Label, MatchForm, Param, Pattern, Program, Stmt, fn_run_at};
use crate::diagnostic::Diagnostic;
use crate::pattern::Sums;
use crate::span::Span;

/// The warning at an `if let` or `let … else` pattern that leaves its `else` nothing.
const ALWAYS_MATCHES_BEFORE_ELSE: &str = "this pattern always matches, so the `else` branch never runs";

/// One binding, live while the walk is inside the block that introduced it.
///
/// `mutable` is `None` for a binding this module does not report on — a function parameter or a lambda
/// parameter. They are pushed anyway, because a parameter SHADOWS an outer binding and leaving it out
/// would credit the outer one with a use it never had. Folding "is this reportable" and "is it `mut`"
/// into one `Option<bool>` (rather than two independent flags) is also what keeps this struct under
/// `clippy::struct_excessive_bools`'s three-bool threshold — a parameter never carries a mutability
/// this module cares about, so the two were never really separate questions.
struct Local {
    name: String,
    span: Span,
    used: bool,
    assigned: bool,
    mutable: Option<bool>,
}

/// A loop's label, live while the walk is inside the loop's body.
struct LoopLabel {
    label: Label,
    used: bool,
}

#[derive(Default)]
struct Lints {
    scope: Vec<Local>,
    /// The labels of the loops around the walk in the same fn or closure body, innermost last.
    labels: Vec<LoopLabel>,
    out: Vec<Diagnostic>,
    /// Inside code already reported unreachable, which reports nothing unreachable again.
    dead: bool,
    /// The program's `enum`s, which a variant pattern's coverage reads.
    sums: Sums,
}

/// Every binding this program declares `mut` and never assigns, plus every binding (`mut` or not)
/// that nothing ever reads, plus every loop label that no exit names or that hides an outer loop's.
///
/// Diagnostics come back ordered by span so the CLI and the editor both render them in source order.
#[must_use]
pub fn check(program: &Program) -> Vec<Diagnostic> {
    let mut l = Lints { sums: Sums::of(program), ..Lints::default() };
    l.block(&program.block);
    l.out.sort_by_key(|d| d.span.start);
    l.out
}

impl Lints {
    fn block(&mut self, b: &Block) {
        // Desugaring drops the items after one that always exits; this says why they are gone.
        let cut = crate::exits::first_always_exiting(&b.stmts, &self.sums);
        if let Some(k) = cut {
            let next = b.stmts.get(k + 1).map(Stmt::span).or_else(|| b.tail.as_deref().map(Expr::span));
            if let (Some(span), false) = (next, self.dead) {
                self.out.push(Diagnostic::warning(span, "unreachable code"));
            }
        }
        let was_dead = self.dead;
        let mark = self.scope.len();
        let mut i = 0;
        while i < b.stmts.len() {
            self.dead = was_dead || cut.is_some_and(|k| i > k);
            if matches!(b.stmts[i], Stmt::Fn { .. }) {
                // Mirrors `infer_block_inner`: group the maximal run of consecutive `Stmt::Fn`s
                // and scope it as one unit. See `fn_run`.
                let run = fn_run_at(&b.stmts, i);
                i = run.end;
                self.fn_run(&b.stmts[run]);
            } else {
                self.stmt(&b.stmts[i]);
                i += 1;
            }
        }
        self.dead = was_dead || cut.is_some();
        if let Some(tail) = &b.tail {
            self.expr(tail);
        }
        self.dead = was_dead;
        self.close(mark);
    }

    /// Scope a maximal run of consecutive `Stmt::Fn`s the way typeck's `infer_fn_run` types one:
    /// every name in the run is pushed BEFORE any of the run's bodies are walked, so a `fn` may
    /// forward-reference, or mutually recurse with, any other `fn` in the same run — the tree has
    /// fixtures like `fn a(m) { b(m) } fn b(m) { a(m) }`, and `a`'s call to `b` must resolve to the
    /// sibling, not fall through to (or find nothing but) an outer binding of the same name.
    ///
    /// The pushed names are NOT closed here: like typeck's `TyEnv`, which re-binds each name after
    /// `env.truncate(rec_mark)` rather than dropping it, they stay live for the rest of the
    /// enclosing block and are only cleared by that block's own `close`. Each name is
    /// non-reportable (see `Local::mutable`) — this module does not add an "unused function" rule.
    /// `fns` is non-empty and every element is `Stmt::Fn` (the caller's run).
    fn fn_run(&mut self, fns: &[Stmt]) {
        for f in fns {
            if let Stmt::Fn { name, .. } = f {
                self.push_param(name);
            }
        }
        for f in fns {
            if let Stmt::Fn { params, body, .. } = f {
                let mark = self.scope.len();
                self.push_params(params);
                self.own_body(|l| l.block(body));
                self.close(mark);
            }
        }
    }

    /// Drop every binding introduced since `mark`, reporting the ones nothing used.
    ///
    /// A binding can trip both rules at once (`let mut x = 1;` alone is neither read nor assigned),
    /// but only ONE diagnostic comes out of it: unused-variable takes priority and the
    /// does-not-need-`mut` warning is suppressed for a binding that is unused outright. The two
    /// warnings would name the same span and the same fix (rename to `_x`, or delete the binding),
    /// so reporting both is repetition, not more information.
    fn close(&mut self, mark: usize) {
        while self.scope.len() > mark {
            let Some(l) = self.scope.pop() else { break };
            let Some(mutable) = l.mutable else { continue };
            if !l.used && !l.name.starts_with('_') {
                self.out.push(Diagnostic::warning(l.span, format!("unused variable: `{}`", l.name)));
            } else if mutable && !l.assigned {
                self.out
                    .push(Diagnostic::warning(l.span, format!("variable `{}` does not need to be mutable", l.name)));
            }
        }
    }

    /// A fn or closure body, which sees no label from around it.
    fn own_body(&mut self, walk: impl FnOnce(&mut Self)) {
        let around = std::mem::take(&mut self.labels);
        walk(self);
        self.labels = around;
    }

    /// The body of a loop with `label`. As in Rust, a name that starts with `_` may go unused.
    fn loop_body(&mut self, label: Option<&Label>, body: &Block) {
        let Some(label) = label else { return self.block(body) };
        if self.labels.iter().any(|l| l.label.name == label.name) {
            let message = format!("label `{}` hides the label of an outer loop", label.name);
            self.out.push(Diagnostic::warning(label.span, message));
        }
        self.labels.push(LoopLabel { label: label.clone(), used: false });
        self.block(body);
        if let Some(LoopLabel { label, used: false }) = self.labels.pop()
            && !label.name.starts_with("'_")
        {
            self.out.push(Diagnostic::warning(label.span, format!("unused label: `{}`", label.name)));
        }
    }

    /// Mark the label an exit names: the innermost loop's of that name, as the parser resolved it.
    fn mark_label(&mut self, label: Option<&ExitLabel>) {
        let Some(ExitLabel { label, .. }) = label else { return };
        if let Some(l) = self.labels.iter_mut().rev().find(|l| l.label.name == label.name) {
            l.used = true;
        }
    }

    /// Mark the INNERMOST binding of `name`. Later pushes shadow earlier ones, so the search runs
    /// from the top of the stack down.
    fn mark_use(&mut self, name: &str) {
        if let Some(l) = self.scope.iter_mut().rev().find(|l| l.name == name) {
            l.used = true;
        }
    }

    fn mark_assign(&mut self, name: &str) {
        if let Some(l) = self.scope.iter_mut().rev().find(|l| l.name == name) {
            l.assigned = true;
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            // The value is inferred in the scope BEFORE the binding exists, so it is walked first.
            Stmt::Let { name, mutable, value, name_span: _, span, ty: _ } => {
                self.expr(value);
                self.scope.push(Local {
                    name: name.clone(),
                    span: *span,
                    used: false,
                    assigned: false,
                    mutable: Some(*mutable),
                });
            }
            // Each name its own binding, warned at its own span: the statement's span would put
            // two names' warnings on the same squiggle. Never mutable — the parser refuses `mut`.
            Stmt::LetPat { pattern, value, .. } => {
                self.expr(value);
                self.push_pattern(pattern);
            }
            // The `else` block runs before the names bind. A pattern that covers its type says so as an
            // `if let`'s does.
            Stmt::LetElse { pattern, value, else_blk, .. } => {
                self.expr(value);
                self.block(else_blk);
                if matches!(crate::pattern::check_pattern(pattern, &self.sums), Ok(None)) {
                    self.out.push(Diagnostic::warning(pattern.span, ALWAYS_MATCHES_BEFORE_ELSE));
                }
                self.push_pattern(pattern);
            }
            // An assignment is not a READ. `let mut x = 1; x = 2;` never reads `x`, and both rules
            // should say so independently — this is the behaviour rustc has for the same shapes. A
            // store into a field, `x.f = 2;`, is both: the rest of `x` is read to rebuild it.
            Stmt::Assign { target, path, value, .. } => {
                self.expr(value);
                if !path.is_empty() {
                    self.mark_use(target);
                }
                self.mark_assign(target);
            }
            // A lone `fn` is the degenerate case of a run of one; `block`'s loop is the normal call
            // site (it groups consecutive `Stmt::Fn`s before reaching here), but routing a
            // singleton through `fn_run` keeps this arm correct — rather than a second, driftable
            // copy — if `stmt` is ever called on a `Stmt::Fn` directly. Mirrors typeck's
            // `infer_stmt`.
            Stmt::Fn { .. } => self.fn_run(std::slice::from_ref(s)),
            Stmt::While { label, cond, body, .. } => {
                self.expr(cond);
                self.loop_body(label.as_ref(), body);
            }
            Stmt::Expr(e) => self.expr(e),
            // No binding to push and no children to walk. A declaration's variants are reached by path,
            // never by name, so they are no locals to report.
            Stmt::Error { .. }
            | Stmt::SumType { .. }
            | Stmt::RecordType { .. }
            | Stmt::IntConsts { .. }
            | Stmt::TypeAlias { .. } => {}
            // The bounds are read before the variable exists. The variable is an immutable local,
            // reported when unused as a `let` is (rustc does the same), and closed with the body.
            Stmt::For { label, var, start, end, body, .. } => {
                self.expr(start);
                self.expr(end);
                let mark = self.scope.len();
                self.scope.push(Local {
                    name: var.name.clone(),
                    span: var.span,
                    used: false,
                    assigned: false,
                    mutable: Some(false),
                });
                self.loop_body(label.as_ref(), body);
                self.close(mark);
            }
            // As `For`, the list standing for the bounds.
            Stmt::ForEach { label, pattern, list, body, .. } => {
                self.expr(list);
                let mark = self.scope.len();
                self.push_pattern(pattern);
                self.loop_body(label.as_ref(), body);
                self.close(mark);
            }
            // The condition reads; nothing binds.
            Stmt::Assert { cond, .. } => self.expr(cond),
            // `init`'s name is a local closed with the loop. The step is walked before the body, so a
            // body name of the same spelling cannot take its reads.
            Stmt::StepLoop { init, cond, step, body, .. } => {
                let mark = self.scope.len();
                for init in init {
                    self.stmt(init);
                }
                if let Some(cond) = cond {
                    self.expr(cond);
                }
                if let Some(step) = step.as_deref() {
                    self.stmt(step);
                }
                self.block(body);
                self.close(mark);
            }
        }
    }

    /// Every name `p` binds, each an immutable local warned at its own span. A name a later
    /// alternative binds again is the first one's, as typeck types it, so it is pushed once.
    fn push_pattern(&mut self, p: &Pattern) {
        let mut pushed: Vec<&str> = Vec::new();
        for (name, span) in p.bindings() {
            if pushed.contains(&name) {
                continue;
            }
            pushed.push(name);
            self.scope.push(Local { name: name.to_string(), span, used: false, assigned: false, mutable: Some(false) });
        }
    }

    /// Each parameter and each name a parameter's pattern binds, in written order. A name bound in a
    /// parameter's pattern is a parameter too: it shadows but is never reported.
    fn push_params(&mut self, params: &[Param]) {
        for p in params {
            self.push_param(p.name.as_str());
            for (name, _) in p.pattern.iter().flat_map(|pattern| pattern.bindings()) {
                self.push_param(name);
            }
        }
    }

    /// A parameter shadows but is never reported. See `Local::mutable`.
    fn push_param(&mut self, name: &str) {
        self.scope.push(Local {
            name: name.to_string(),
            span: Span { start: 0, end: 0 },
            used: false,
            assigned: false,
            mutable: None,
        });
    }

    fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Nat { .. }
            | Expr::Bool { .. }
            | Expr::Error { .. }
            | Expr::Char { .. }
            | Expr::Str { .. }
            | Expr::Qualified { .. }
            | Expr::IntConst { .. }
            | Expr::Fail { .. } => {}
            Expr::Continue { label, .. } => self.mark_label(label.as_ref()),
            Expr::Var { name, .. } => self.mark_use(name),
            Expr::List { items, .. } | Expr::Tuple { items, .. } => {
                for i in items {
                    self.expr(i);
                }
            }
            Expr::Project { recv, .. } | Expr::Field { recv, .. } => self.expr(recv),
            Expr::RecordLit { fields, base, .. } => {
                for f in fields {
                    self.expr(&f.value);
                }
                if let Some(base) = base {
                    self.expr(base);
                }
            }
            Expr::Binary { lhs, rhs, .. } | Expr::Cons { head: lhs, tail: rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            Expr::If { cond, then_blk, else_blk, .. } => {
                self.expr(cond);
                self.block(then_blk);
                if let Some(else_blk) = else_blk {
                    self.block(else_blk);
                }
            }
            Expr::Block { block, .. } => self.block(block),
            Expr::Loop { label, body, .. } => self.loop_body(label.as_ref(), body),
            Expr::Lambda { params, body, .. } => {
                let mark = self.scope.len();
                self.push_params(params);
                self.own_body(|l| l.expr(body));
                self.close(mark);
            }
            Expr::Call { callee, args, .. } => {
                self.expr(callee);
                for a in args {
                    self.expr(a);
                }
            }
            // UFCS: typeck resolves `recv.name(args)` as `name(recv, args)` and looks `name` up in
            // the environment exactly like a call target — so `name` is a genuine binding
            // reference, not just a field-style accessor, and a binding used ONLY as a method
            // target must count as read.
            Expr::Method { recv, name, args, .. } => {
                self.expr(recv);
                self.mark_use(name);
                for a in args {
                    self.expr(a);
                }
            }
            // Both bounds are values, read left first.
            Expr::Range { start, end, .. } => {
                self.expr(start);
                self.expr(end);
            }
            Expr::Not { operand, .. }
            | Expr::Neg { operand, .. }
            | Expr::Cast { operand, .. }
            | Expr::Annotated { operand, .. } => self.expr(operand),
            Expr::Return { value, .. } | Expr::Break { value, .. } => {
                if let Expr::Break { label, .. } = e {
                    self.mark_label(label.as_ref());
                }
                if let Some(value) = value {
                    self.expr(value);
                }
            }
            Expr::Match { scrutinee, form: MatchForm::Question(_), .. } => self.expr(scrutinee),
            // Each arm's names live over its guard and body. An arm no earlier unguarded arm leaves
            // anything for warns at its pattern; typeck has already refused a match too large or too
            // complex to check, so a limit here only means there is nothing to add. An `if let` or
            // `while let` whose fallback the pattern leaves nothing for says so at the pattern: its
            // `_` is the parser's, never the author's, so it never warns itself.
            Expr::Match { scrutinee, arms, form, .. } => {
                self.expr(scrutinee);
                for arm in arms {
                    let mark = self.scope.len();
                    self.push_pattern(&arm.pattern);
                    if let Some(guard) = &arm.guard {
                        self.expr(guard);
                    }
                    self.expr(&arm.body);
                    self.close(mark);
                }
                if let Ok(report) = crate::pattern::check_arms(arms, &self.sums) {
                    for i in report.unreachable {
                        let message = match form {
                            MatchForm::Match | MatchForm::Switch | MatchForm::Question(_) => "unreachable pattern",
                            MatchForm::IfLet(IfLetElse::None) => "this pattern always matches",
                            MatchForm::IfLet(IfLetElse::Block | IfLetElse::If) => ALWAYS_MATCHES_BEFORE_ELSE,
                            MatchForm::WhileLet => "this pattern always matches; the loop has no pattern-based exit",
                        };
                        // A conditional form has one written pattern, and only its fallback can be unreachable.
                        let at = if matches!(form, MatchForm::Match | MatchForm::Switch) { i } else { 0 };
                        self.out.push(Diagnostic::warning(arms[at].pattern.span, message));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::Severity;

    #[test]
    fn a_mut_binding_that_is_never_assigned_warns() {
        let ds = crate::analyze("let mut x = 1; x + 1").diagnostics;
        assert_eq!(ds.len(), 1, "expected exactly one diagnostic, got {ds:?}");
        assert_eq!(ds[0].severity, Severity::Warning);
        assert!(ds[0].message.contains("does not need to be mutable"), "got {:?}", ds[0].message);
    }

    #[test]
    fn a_mut_binding_that_is_assigned_does_not_warn() {
        let ds = crate::analyze("let mut x = 1; x = 2; x + 1").diagnostics;
        assert!(ds.is_empty(), "an assigned `mut` is used as intended: {ds:?}");
    }

    #[test]
    fn an_immutable_binding_never_triggers_the_mut_rule() {
        let ds = crate::analyze("let x = 1; x + 1").diagnostics;
        assert!(ds.is_empty(), "{ds:?}");
    }

    #[test]
    fn the_rule_reads_the_innermost_binding_when_a_name_is_shadowed() {
        // The inner `mut y` is assigned; the OUTER `mut y` never is, so exactly one warning fires and
        // it names the outer binding's span, which starts at offset 0.
        let ds = crate::analyze("let mut y = 1; { let mut y = 2; y = 3; y }; y").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(ds[0].span.start, 0, "the OUTER binding is the unassigned one: {ds:?}");
    }

    #[test]
    fn lints_do_not_run_on_a_program_that_already_has_an_error() {
        // `nope` is unbound. That is an error, and a broken program must not also be nagged.
        let ds = crate::analyze("let mut x = 1; nope").diagnostics;
        assert!(ds.iter().all(|d| d.severity == Severity::Error), "no warnings beside an error: {ds:?}");
    }

    #[test]
    fn push_param_credits_the_inner_fn_parameter_not_the_outer_shadowed_binding() {
        // The fn parameter `n` shadows the outer `mut n` and IS assigned inside the body; the
        // OUTER `mut n` is never assigned. Pins `push_param`: without it, the inner assignment
        // has nothing to resolve against but the outer `n` (the only one left on the stack) and
        // wrongly marks IT assigned, silencing the warning this test exists to catch.
        let ds = crate::analyze("let mut n = 1; fn f(n) { n = n + 1; n } f(2) + n").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(ds[0].span.start, 0, "the OUTER `n` is the unassigned one: {ds:?}");
        // Count and span alone stay put even if `fn_run` forgets to `close` the inner scope — only
        // the MESSAGE would flip, from "does not need to be mutable" to "unused variable", because an
        // inner `n` left on the stack marks the outer `n` used by name lookup instead of being popped
        // and reported itself. Assert the message so that swap cannot pass silently.
        assert!(ds[0].message.contains("does not need to be mutable"), "got {:?}", ds[0].message);
    }

    #[test]
    fn push_param_credits_the_inner_lambda_parameter_not_the_outer_shadowed_binding() {
        // The `|…|` analogue of the previous test: a lambda's own `n` parameter shadows the outer
        // `mut n`, and only the inner one gets assigned.
        let ds = crate::analyze("let mut n = 1; (|n| { n = n + 1; n })(2) + n").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(ds[0].span.start, 0, "the OUTER `n` is the unassigned one: {ds:?}");
        // Same reason as the `fn` sibling test above: count and span survive a missing `close` after
        // `Expr::Lambda`'s body, and only the message would flip. Assert it.
        assert!(ds[0].message.contains("does not need to be mutable"), "got {:?}", ds[0].message);
    }

    #[test]
    fn a_mut_declared_inside_a_fn_body_still_warns() {
        // Pins `Stmt::Fn`'s descent into `body`: without it, `b` is never pushed onto the scope
        // stack at all, so nothing reports it.
        let ds = crate::analyze("fn f(a) { let mut b = 1; b + a } f(2)").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
    }

    #[test]
    fn a_while_body_can_assign_an_outer_mut_while_its_own_inner_mut_still_warns() {
        // `k` is declared and never assigned inside the loop body, so it must warn; `i` IS
        // assigned inside that same body, so it must not. Both facts depend on `Stmt::While`
        // descending into `body` — without it, `k`'s declaration is never seen (no warning for
        // `k`) and `i`'s assignment is never seen either (a wrong warning for `i` instead).
        let ds = crate::analyze("let mut i = 3; while i > 0 { let mut k = 1; i = i - k; } i").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains('k'), "the warning should name `k`, not `i`: {ds:?}");
    }

    #[test]
    fn a_mut_declared_inside_an_if_branch_still_warns() {
        // Pins `Expr::If`'s descent into `then_blk`/`else_blk`.
        let ds = crate::analyze("if true { let mut m = 1; m } else { 0 }").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
    }

    #[test]
    fn a_mut_declared_inside_a_list_element_still_warns() {
        // Pins `Expr::List`'s descent into `items`.
        let ds = crate::analyze("[{ let mut m = 1; m }]").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
    }

    #[test]
    fn a_mut_declared_inside_a_binary_operand_still_warns() {
        // Pins `Expr::Binary`'s descent into `lhs`/`rhs`.
        let ds = crate::analyze("{ let mut m = 1; m } + 1").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
    }

    #[test]
    fn a_mut_declared_inside_a_call_argument_still_warns() {
        // Pins `Expr::Call`'s descent into `args`.
        let ds = crate::analyze("fn id(x) { x } id({ let mut m = 1; m })").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
    }

    #[test]
    fn a_mut_declared_inside_a_method_receiver_still_warns() {
        // Pins `Expr::Method`'s descent into `recv`.
        let ds = crate::analyze("fn id2(x) { x } { let mut m = 1; m }.id2()").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
    }

    #[test]
    fn a_mut_declared_inside_a_lambda_body_still_warns() {
        // Pins `Expr::Lambda`'s descent into `body`.
        let ds = crate::analyze("let f = |x| { let mut m = 1; m + x }; f(1)").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
    }

    #[test]
    fn a_binding_that_is_never_read_warns() {
        let ds = crate::analyze("let x = 1; 2").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains("unused variable"), "got {:?}", ds[0].message);
    }

    #[test]
    fn an_underscore_name_is_exempt() {
        let ds = crate::analyze("let _x = 1; 2").diagnostics;
        assert!(ds.is_empty(), "a leading underscore suppresses the rule: {ds:?}");
    }

    #[test]
    fn a_bare_underscore_is_exempt_too() {
        let ds = crate::analyze("let _ = 1; 2").diagnostics;
        assert!(ds.is_empty(), "{ds:?}");
    }

    #[test]
    fn assigning_to_a_binding_is_not_reading_it() {
        // `x = 2` is an assignment, not a read, so `x` is still unused even though it was written
        // to. The does-not-need-`mut` rule does not fire here either way: `x` IS assigned, so its
        // own `mutable && !assigned` condition is false, regardless of `close`'s `if`/`else if`.
        let ds = crate::analyze("let mut x = 1; x = 2; 3").diagnostics;
        assert_eq!(ds.len(), 1, "only the unused-variable rule fires: {ds:?}");
        assert!(ds[0].message.contains("unused variable"), "got {:?}", ds[0].message);
    }

    #[test]
    fn a_shadowed_binding_is_reported_when_only_the_inner_one_is_read() {
        let ds = crate::analyze("let z = 1; { let z = 2; z }").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(ds[0].span.start, 0, "the OUTER `z` is the unread one: {ds:?}");
    }

    #[test]
    fn rebinding_a_name_with_its_own_old_value_reads_the_old_binding_not_the_new_one() {
        // The commonest shadowing idiom: `let x = x + 1;` must resolve the `x` on its RIGHT-hand side to
        // the binding that already exists, not to the one this very statement is about to introduce.
        // `stmt`'s `Stmt::Let` arm is documented to walk `value` before pushing the new `Local` for
        // exactly this reason ("The value is inferred in the scope BEFORE the binding exists"). Both the
        // first `x` and the second are read, so this must produce zero diagnostics. Pushing the new
        // `Local` before walking `value` would instead make the second `let`'s value expression read
        // ITSELF, leaving the first `x` never read and wrongly warned "unused variable".
        let ds = crate::analyze("let x = 1; let x = x + 1; x").diagnostics;
        assert!(ds.is_empty(), "both bindings are read; the outer one via the inner's own value: {ds:?}");
    }

    #[test]
    fn a_lambda_parameter_is_not_reported() {
        let ds = crate::analyze("let f = |a| 1; f(2)").diagnostics;
        assert!(ds.is_empty(), "parameters are out of scope for these rules: {ds:?}");
    }

    #[test]
    fn a_binding_that_is_neither_read_nor_assigned_warns_exactly_once() {
        // `x` is `mut`, never assigned, AND never read: both rules' conditions are met, but this
        // module deliberately reports only the unused-variable warning and suppresses the
        // does-not-need-to-be-mutable one as redundant — renaming to `_x` fixes both problems in a
        // single edit, so telling the user about both is noise, not more information.
        let ds = crate::analyze("let mut x = 1; 2").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains("unused variable"), "got {:?}", ds[0].message);
    }

    #[test]
    fn an_underscore_prefixed_mut_binding_that_is_never_assigned_still_warns() {
        // `_x` is exempt from the unused-variable rule, so `close`'s `if` is false and falls
        // through to `else if`: `_x` is still `mut` and never assigned, so the does-not-need-`mut`
        // warning fires anyway. A leading underscore says "I mean for this to go unread," not "I
        // mean for this to stay needlessly `mut`" — the two exemptions are independent.
        let ds = crate::analyze("let mut _x = 1; 2").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains("does not need to be mutable"), "got {:?}", ds[0].message);
    }

    #[test]
    fn a_method_target_is_a_use() {
        // Typeck resolves `recv.m(args)` UFCS-style: `m` is looked up in the environment exactly
        // like a call target would be, so a binding used only as a method name is a genuine read.
        let ds = crate::analyze("let hd = |xs| 1; [1].hd()").diagnostics;
        assert!(ds.is_empty(), "the method target IS a use of `hd`: {ds:?}");
    }

    #[test]
    fn a_fn_shadows_an_outer_let_of_the_same_name() {
        // If `Stmt::Fn` did not push its own name onto the scope, `f(2)` would have nothing to
        // resolve against but the outer `let f`, and would wrongly mark IT used — hiding a genuinely
        // dead binding. The `fn`'s own name must shadow it, exactly as typeck's `TyEnv` does (a
        // later `insert` shadows on lookup regardless of statement kind).
        let ds = crate::analyze("let f = 1; fn f(x) { x } f(2)").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains("unused variable"), "got {:?}", ds[0].message);
        assert_eq!(ds[0].span.start, 0, "the OUTER `let f` is the unread one: {ds:?}");
    }

    #[test]
    fn a_fn_run_pre_binds_every_sibling_before_any_body_is_walked() {
        // `a` and `b` are one maximal run of consecutive `Stmt::Fn`s. Typeck's `infer_fn_run`
        // pre-binds every name in the run before checking ANY body, so `a`'s call to `b` resolves
        // to the SIBLING fn even though `b` is declared textually after `a` — not to the outer
        // `let b`, which is why the outer `let b` is reported unused here.
        let ds = crate::analyze("let b = 99; fn a(m) { b(m) } fn b(m) { a(m) } a(1)").diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains("unused variable"), "got {:?}", ds[0].message);
        assert_eq!(ds[0].span.start, 0, "the outer `let b` is the unread one: {ds:?}");
    }

    #[test]
    fn two_unused_bindings_come_back_in_source_order_not_close_s_pop_order() {
        // `close` pops one flat scope LIFO — `b` was pushed after `a`, so it is popped, and pushed
        // onto `out`, FIRST. Without `check`'s own `sort_by_key(|d| d.span.start)`, this pair would
        // come back as `b` then `a`: backwards from how they read in the source. `check`'s own doc
        // says diagnostics come back ordered by span "so the CLI and the editor both render them in
        // source order" — this is the test that fails if that sort is ever dropped.
        let ds = crate::analyze("let a = 1; let b = 2; 3").diagnostics;
        assert_eq!(ds.len(), 2, "{ds:?}");
        assert!(ds[0].message.contains("`a`"), "the FIRST-declared binding must be reported first: {ds:?}");
        assert!(ds[1].message.contains("`b`"), "the SECOND-declared binding must be reported second: {ds:?}");
        assert!(ds[0].span.start < ds[1].span.start, "span order must match declaration order: {ds:?}");
    }

    #[test]
    fn an_error_statement_warns_about_nothing() {
        use crate::ast::{Block, Program, Stmt};
        // `Stmt::Error`'s arm introduces no binding and marks no use -- the only answer available,
        // since an unparsed statement might have read any binding in scope and there is no way to
        // know which. That means a binding whose only other reader was this statement DOES get
        // reported unused, as `x` is below: a real gap, but one that cannot reach a user through
        // `analyze`. `analyze` gets its tree from `parser::parse` (`parse_full`), which answers
        // `None` for any input that needed recovery to produce a tree -- exactly the inputs that can
        // contain a `Stmt::Error` -- so `analyze` never has one to hand to `check`. This test reaches
        // the arm only by building the tree by hand and calling `check` directly, as below.
        let program = Program {
            block: Block {
                stmts: vec![
                    Stmt::Let {
                        name: "x".into(),
                        mutable: false,
                        value: Expr::Nat { value: 1, span: Span::new(8, 9) },
                        name_span: Span::new(4, 5),
                        span: Span::new(0, 10),
                        ty: None,
                    },
                    Stmt::Error { span: Span::new(11, 15) },
                ],
                tail: None,
                span: Span::new(0, 15),
            },
            language: crate::language::Language::Redextape,
            curried: false,
        };
        let ds = check(&program);
        assert_eq!(ds.len(), 1, "only the unused-variable warning for `x`: {ds:?}");
        assert!(ds[0].message.contains("unused variable"), "got {:?}", ds[0].message);
    }

    #[test]
    fn a_binding_read_only_under_a_bang_is_used() {
        let ds = crate::analyze("let x = true; !x").diagnostics;
        assert!(ds.is_empty(), "{ds:?}");
    }

    /// Each name a tuple pattern binds is its own binding: an unused one warns at its own span, an
    /// underscore-prefixed one does not, and none is ever told it need not be mutable.
    #[test]
    fn each_name_of_a_tuple_pattern_is_linted_by_itself() {
        let src = "let (a, b) = (1, 2); a";
        let ds = crate::analyze(src).diagnostics;
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!((ds[0].severity, ds[0].message.as_str()), (Severity::Warning, "unused variable: `b`"));
        assert_eq!(&src[ds[0].span.start..ds[0].span.end], "b");
        assert!(crate::analyze("let (a, _b) = (1, 2); a").diagnostics.is_empty());
        assert!(crate::analyze("let (_, b) = (1, 2); b").diagnostics.is_empty());
        let ds = crate::analyze("let (a, b) = (1, 2); 0").diagnostics;
        assert_eq!(
            ds.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(),
            ["unused variable: `a`", "unused variable: `b`"]
        );
        // A pattern name shadows an outer one, so the outer one's use is not credited to it.
        let ds = crate::analyze("let a = 1; let (a, b) = (2, 3); a + b").diagnostics;
        assert_eq!(ds.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(), ["unused variable: `a`"]);
        assert_eq!(
            ds[0].span.start, 0,
            "the outer `let a`, which nothing reads, warned at its statement as a `let` is"
        );
    }

    /// A name before an `@` is a binding like any other its pattern makes, in an arm and in a `let`, and rxML's
    /// `as` binds one the same way. A parameter's is a parameter, which is never reported.
    #[test]
    fn a_name_bound_with_at_is_linted_as_any_pattern_name() {
        use crate::language::Language;
        let unused = |language, src: &str| -> Vec<(String, usize)> {
            let ds = crate::analyze_in(language, src).diagnostics;
            assert!(ds.iter().all(|d| d.severity == Severity::Warning), "{src}: {ds:?}");
            ds.into_iter().map(|d| (d.message, d.span.start)).collect()
        };
        let n_at = |at| vec![("unused variable: `n`".to_string(), at)];
        for (src, want) in [
            ("match 5 { n @ 5 => 1, _ => 2 }", n_at(10)),
            ("match 5 { _n @ 5 => 1, _ => 2 }", vec![]),
            ("match 5 { n @ 5 => n, _ => 2 }", vec![]),
            ("match 5 { n @ 1..=9 if n > 3 => 1, _ => 2 }", vec![]),
            ("match (5, 6) { (n @ 1..=9, m) => m, _ => 2 }", n_at(16)),
            ("let n @ (a, _) = (1, 2); a", n_at(4)),
            ("let _n @ (a, _) = (1, 2); a", vec![]),
            ("fn f(n @ (a, _)) { a } f((1, 2))", vec![]),
            ("let f = |n @ (a, _)| a; f((1, 2))", vec![]),
        ] {
            assert_eq!(unused(Language::Redextape, src), want, "{src}");
        }
        for (src, want) in [
            ("let main = match 5 with 5 as n -> 1 | _ -> 2\n", n_at(29)),
            ("let main = match 5 with 5 as n -> n | _ -> 2\n", vec![]),
        ] {
            assert_eq!(unused(Language::Ml, src), want, "{src}");
        }
    }

    // --- `match` ---

    #[test]
    fn an_arm_that_can_never_be_taken_warns_on_its_pattern() {
        for (src, at) in [
            ("match [1] { _ => 0, [] => 1 }", "[] => 1"),
            ("match 1 { 0 => 1, 0 => 2, _ => 3 }", "0 => 2"),
            ("match true { true => 0, false => 1, _ => 2 }", "_ => 2"),
        ] {
            let ds = crate::analyze(src).diagnostics;
            assert_eq!(ds.len(), 1, "{src}: {ds:?}");
            assert_eq!(ds[0].severity, Severity::Warning);
            assert_eq!(ds[0].message, "unreachable pattern");
            assert_eq!(ds[0].span.start, src.find(at).unwrap(), "{src}");
        }
    }

    #[test]
    fn a_guarded_arm_covers_nothing_so_the_arm_after_it_is_reachable() {
        let ds = crate::analyze("match 1 { x if x > 0 => 1, _ => 2 }").diagnostics;
        assert!(ds.is_empty(), "{ds:?}");
    }

    /// An `assert`'s condition reads its names, so a binding read only there is used.
    #[test]
    fn a_name_read_only_by_an_asserts_condition_is_used() {
        let ds = crate::analyze("let x = 1; assert(x > 0); 5").diagnostics;
        assert!(ds.is_empty(), "the condition reads `x`: {ds:?}");
        let ds = crate::analyze("let x = 1; assert(true, \"m\"); 5").diagnostics;
        assert_eq!(ds.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(), ["unused variable: `x`"]);
    }
}
