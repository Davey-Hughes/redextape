//! Hindley–Milner type inference (Algorithm W) over the surface AST. Immutable `let`/`fn`
//! bindings are generalized; `let mut` bindings stay monomorphic (value restriction).

use crate::ast::{BinOp, Block, Expr, Program, Stmt, fn_run_at};
use crate::diagnostic::Diagnostic;
use crate::language::Language;
use crate::prelude::type_env;
use crate::span::Span;
use crate::ty::{Scheme, Ty};
use std::collections::{HashMap, HashSet};

#[must_use]
pub fn typecheck(program: &Program) -> Vec<Diagnostic> {
    infer_program(program).diags
}

/// Infer the program's top-level result type (the value `run` would produce), fully resolved.
/// `Err` carries the type errors when the program is ill-typed. Used by the AOT backend to decode
/// and print a standalone binary's result without a reference run.
///
/// # Errors
///
/// Returns `Err` with the complete diagnostic list if inference recorded at least one
/// `Severity::Error` diagnostic (the list may also carry non-error diagnostics alongside it) — the
/// caller should report all of them, not just the first.
pub fn result_type(program: &Program) -> Result<Ty, Vec<Diagnostic>> {
    let inferred = infer_program(program);
    if inferred.diags.iter().any(|d| d.severity == crate::diagnostic::Severity::Error) {
        return Err(inferred.diags);
    }
    Ok(inferred.ty)
}

/// The operand type of every `==` and `!=` in a program, keyed by the comparison's own span (no two
/// `Binary` nodes share one). `desugar` reads it to lower a comparison of `Bool`s, strings, lists or tuples,
/// which the backends cannot compare as `Nat`s.
pub type EqTypes = HashMap<Span, Ty>;

/// Infer `program` and return each `==`/`!=` site's resolved operand type. An ill-typed program still
/// gets a table: a site whose type stayed open reads `Nat`, as on a well-typed one.
#[must_use]
pub fn eq_types(program: &Program) -> EqTypes {
    infer_program(program).eq_types
}

/// What one inference run over a whole program found. `typecheck`, `result_type` and `eq_types` each
/// read one field of it, so the three cannot disagree about a program.
struct Inferred {
    diags: Vec<Diagnostic>,
    ty: Ty,
    eq_types: EqTypes,
}

fn infer_program(program: &Program) -> Inferred {
    let mut inf = Infer::new(program.language);
    let mut env = TyEnv::new();
    for (name, scheme) in type_env() {
        env.insert(name, scheme, false);
    }
    let ty = inf.infer_block(&env, &program.block);
    inf.settle_eq_sites();
    let ty = inf.resolve(&ty);
    Inferred { diags: inf.diags, ty, eq_types: inf.eq_types }
}

/// An `==` or `!=`: its span, its operator and its operands' type. It waits in `eq_pending` while
/// that type still holds a variable.
struct EqSite {
    span: Span,
    op: BinOp,
    ty: Ty,
    /// False when the operands failed to unify, which was reported already: one bad comparison gets one
    /// error.
    check: bool,
}

/// One `let`-scope entry.
struct Binding {
    name: String,
    scheme: Scheme,
    mutable: bool,
}

#[derive(Default)]
struct TyEnv {
    stack: Vec<Binding>,
}

impl TyEnv {
    fn new() -> Self {
        TyEnv::default()
    }

    fn insert(&mut self, name: String, scheme: Scheme, mutable: bool) {
        self.stack.push(Binding { name, scheme, mutable });
    }

    fn lookup(&self, name: &str) -> Option<&Binding> {
        self.stack.iter().rev().find(|b| b.name == name)
    }

    /// A cheap scope marker: bindings pushed after this length are dropped by `truncate`.
    fn mark(&self) -> usize {
        self.stack.len()
    }

    fn truncate(&mut self, mark: usize) {
        self.stack.truncate(mark);
    }
}

/// Maximum recursion depth of `infer_expr`/`infer_block` before inference gives up on a branch.
/// Every nested expression and block passes through one of these two functions, so counting their
/// combined recursion depth bounds the typechecker's native stack usage; input nested deeper than
/// this yields a `Diagnostic` instead of a typechecker stack overflow (an uncatchable process
/// abort). Set at roughly half the depth that overflows an 8 MiB debug main thread.
const MAX_TYPE_DEPTH: u32 = 1500;

struct Infer {
    subst: HashMap<u32, Ty>,
    next: u32,
    diags: Vec<Diagnostic>,
    depth: u32,
    /// `==`/`!=` sites whose operand type is still open. A site leaves once its type is ground.
    eq_pending: Vec<EqSite>,
    /// `==`/`!=` sites whose operand type is ground, checked and final.
    eq_types: EqTypes,
    /// What a message spells a type in: every type in a message goes through `type_text`.
    language: Language,
}

impl Infer {
    fn new(language: Language) -> Self {
        // Prelude schemes quantify over var 0, so start fresh ids above it.
        Infer {
            subst: HashMap::new(),
            next: 1,
            diags: Vec::new(),
            depth: 0,
            eq_pending: Vec::new(),
            eq_types: HashMap::new(),
            language,
        }
    }

    fn type_text(&self, ty: &Ty) -> String {
        self.language.type_text(ty)
    }

    fn fresh(&mut self) -> Ty {
        let v = self.next;
        self.next += 1;
        Ty::Var(v)
    }

    fn error(&mut self, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::error(span, msg));
    }

    /// Resolve a type through the current substitution (shallow at the head, deep on demand).
    fn resolve(&self, ty: &Ty) -> Ty {
        match ty {
            Ty::Var(v) => match self.subst.get(v) {
                Some(t) => self.resolve(&t.clone()),
                None => Ty::Var(*v),
            },
            Ty::List(t) => Ty::List(Box::new(self.resolve(t))),
            Ty::Fun(ps, r) => Ty::Fun(ps.iter().map(|p| self.resolve(p)).collect(), Box::new(self.resolve(r))),
            Ty::Tuple(ps) => Ty::Tuple(ps.iter().map(|p| self.resolve(p)).collect()),
            Ty::Nat | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => ty.clone(),
        }
    }

    fn occurs(&self, v: u32, ty: &Ty) -> bool {
        match self.resolve(ty) {
            Ty::Var(w) => v == w,
            Ty::List(t) => self.occurs(v, &t),
            Ty::Fun(ps, r) => ps.iter().any(|p| self.occurs(v, p)) || self.occurs(v, &r),
            Ty::Tuple(ps) => ps.iter().any(|p| self.occurs(v, p)),
            Ty::Nat | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => false,
        }
    }

    fn bind(&mut self, v: u32, ty: Ty) {
        self.subst.insert(v, ty);
    }

    /// Unify `a` and `b`; on failure report a mismatch at `span` and continue.
    fn unify(&mut self, a: &Ty, b: &Ty, span: Span) {
        let a = self.resolve(a);
        let b = self.resolve(b);
        match (&a, &b) {
            (Ty::Var(v), Ty::Var(w)) if v == w => {}
            (Ty::Var(v), other) | (other, Ty::Var(v)) => {
                if self.occurs(*v, other) {
                    self.error(span, "recursive type (occurs check failed)");
                } else {
                    self.bind(*v, other.clone());
                }
            }
            // Without `Char` and `String` here, `Char` meeting `Char` falls to the wildcard below as a mismatch.
            (Ty::Nat, Ty::Nat)
            | (Ty::Bool, Ty::Bool)
            | (Ty::Unit, Ty::Unit)
            | (Ty::Char, Ty::Char)
            | (Ty::String, Ty::String) => {}
            (Ty::List(x), Ty::List(y)) => self.unify(x, y, span),
            (Ty::Fun(p1, r1), Ty::Fun(p2, r2)) => {
                if p1.len() == p2.len() {
                    for (x, y) in p1.iter().zip(p2) {
                        self.unify(x, y, span);
                    }
                    self.unify(r1, r2, span);
                } else {
                    self.error(
                        span,
                        format!("this function takes {} argument(s) but {} were supplied", p1.len(), p2.len()),
                    );
                }
            }
            (Ty::Tuple(xs), Ty::Tuple(ys)) => {
                if xs.len() == ys.len() {
                    for (x, y) in xs.iter().zip(ys) {
                        self.unify(x, y, span);
                    }
                } else {
                    self.error(
                        span,
                        format!(
                            "type mismatch: expected `{}`, found `{}` (a tuple of {} parts where {} were expected)",
                            self.type_text(&a),
                            self.type_text(&b),
                            ys.len(),
                            xs.len()
                        ),
                    );
                }
            }
            _ => {
                let message =
                    format!("type mismatch: expected `{}`, found `{}`", self.type_text(&a), self.type_text(&b));
                self.error(span, message);
            }
        }
    }

    /// Type variables free in `ty` after resolution.
    fn free_vars(&self, ty: &Ty, out: &mut Vec<u32>) {
        match self.resolve(ty) {
            Ty::Var(v) => {
                if !out.contains(&v) {
                    out.push(v);
                }
            }
            Ty::List(t) => self.free_vars(&t, out),
            Ty::Fun(ps, r) => {
                for p in &ps {
                    self.free_vars(p, out);
                }
                self.free_vars(&r, out);
            }
            Ty::Tuple(ps) => {
                for p in &ps {
                    self.free_vars(p, out);
                }
            }
            Ty::Nat | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => {}
        }
    }

    fn env_free_vars(&self, env: &TyEnv) -> Vec<u32> {
        let mut out = Vec::new();
        for b in &env.stack {
            let mut vs = Vec::new();
            self.free_vars(&b.scheme.ty, &mut vs);
            for v in vs {
                if !b.scheme.vars.contains(&v) && !out.contains(&v) {
                    out.push(v);
                }
            }
        }
        out
    }

    /// Generalize `ty` over the variables not free in `env`.
    ///
    /// A variable about to be quantified that an `==`/`!=` site's operand type holds is bound to `Nat`
    /// first, so a comparison inside a function is monomorphic: `fn same(x, y) { x == y }` is
    /// `(Nat, Nat) -> Bool`, since a quantified operand type would leave desugar no single lowering. A
    /// variable still free in `env` is left alone, as a later use may yet fix it (`|y| x == y` called
    /// with a `Bool` makes `x` a `Bool`).
    fn generalize(&mut self, env: &TyEnv, ty: &Ty) -> Scheme {
        let env_free = self.env_free_vars(env);
        let mut ty_free = Vec::new();
        self.free_vars(ty, &mut ty_free);
        let mut site_vars = Vec::new();
        for site in &self.eq_pending {
            self.free_vars(&site.ty, &mut site_vars);
        }
        let mut vars = Vec::new();
        for v in ty_free.into_iter().filter(|v| !env_free.contains(v)) {
            if site_vars.contains(&v) {
                self.bind(v, Ty::Nat);
            } else {
                vars.push(v);
            }
        }
        self.settle_ground_eq_sites();
        Scheme { vars, ty: self.resolve(ty) }
    }

    /// Check and record every pending `==`/`!=` site whose operand type no longer holds a variable.
    fn settle_ground_eq_sites(&mut self) {
        let pending = std::mem::take(&mut self.eq_pending);
        for site in pending {
            let mut vs = Vec::new();
            self.free_vars(&site.ty, &mut vs);
            if vs.is_empty() {
                self.settle_eq_site(&site);
            } else {
                self.eq_pending.push(site);
            }
        }
    }

    /// After the program's block: every variable a site still holds becomes `Nat`, and every site is
    /// checked and recorded.
    fn settle_eq_sites(&mut self) {
        let pending = std::mem::take(&mut self.eq_pending);
        for site in &pending {
            let mut vs = Vec::new();
            self.free_vars(&site.ty, &mut vs);
            for v in vs {
                self.bind(v, Ty::Nat);
            }
        }
        for site in &pending {
            self.settle_eq_site(site);
        }
    }

    /// Check a site whose operand type is ground, and record it. Checked only once the type is ground,
    /// not at the comparison, since a function type can arrive after it:
    /// `fn g(x) { let b = x == x; x(1) } 0` compares functions.
    fn settle_eq_site(&mut self, site: &EqSite) {
        let ty = self.resolve(&site.ty);
        if site.check && !comparable(&ty) {
            let op = if site.op == BinOp::Ne { "!=" } else { "==" };
            self.error(site.span, format!("cannot compare values of type `{}` with `{op}`", self.type_text(&ty)));
        }
        self.eq_types.insert(site.span, ty);
    }

    /// Instantiate a scheme with fresh variables for each quantified variable.
    fn instantiate(&mut self, scheme: &Scheme) -> Ty {
        let mapping: HashMap<u32, Ty> = scheme.vars.iter().map(|&v| (v, self.fresh())).collect();
        subst_vars(&scheme.ty, &mapping)
    }

    // --- Inference ---

    /// Infer a block; returns its value type (`Unit` if there is no tail expression).
    ///
    /// Wraps `infer_block_inner` with the depth guard so every nesting level (mutually recursive
    /// with `infer_expr`) is counted and every return path decrements `self.depth`.
    fn infer_block(&mut self, env: &TyEnv, block: &Block) -> Ty {
        self.depth += 1;
        if self.depth > MAX_TYPE_DEPTH {
            // Only the first level over the limit reports, to avoid a flood of duplicate diagnostics.
            if self.depth == MAX_TYPE_DEPTH + 1 {
                self.error(block.span, "expression nested too deeply");
            }
            self.depth -= 1;
            return Ty::Unit;
        }
        let ty = self.infer_block_inner(env, block);
        self.depth -= 1;
        ty
    }

    fn infer_block_inner(&mut self, env: &TyEnv, block: &Block) -> Ty {
        let mut env = clone_env(env);
        let mark = env.mark();
        let mut i = 0;
        while i < block.stmts.len() {
            if matches!(&block.stmts[i], Stmt::Fn { .. }) {
                // The maximal run of consecutive `Stmt::Fn`: pre-bind every name in the run
                // monomorphically before checking any body, so a `fn` may forward-reference (or
                // mutually recurse with) any other `fn` in the same run. A non-`fn` statement — a
                // `let`, an `Assign`, a `while`, a bare `Expr` — ends the run; a `fn` after that
                // point starts a fresh one and cannot see the earlier run's names.
                let run = fn_run_at(&block.stmts, i);
                i = run.end;
                self.infer_fn_run(&mut env, &block.stmts[run]);
            } else {
                self.infer_stmt(&mut env, &block.stmts[i]);
                i += 1;
            }
        }
        let ty = match &block.tail {
            Some(e) => self.infer_expr(&env, e),
            None => Ty::Unit,
        };
        env.truncate(mark);
        ty
    }

    /// Typecheck a maximal run of consecutive `Stmt::Fn` as a single mutually-recursive group: every
    /// name in the run is bound monomorphically (its own `param_tys`/`ret`/`fun`) before any body is
    /// checked, then each body is checked in turn against that shared, fully-bound environment. This
    /// is what lets `fn a(n){ b(n) }` (or a genuine cycle) see a name defined later in the same run.
    ///
    /// Everything else is the per-`fn` discipline: `rec_mark`/`body_mark`,
    /// `unify(&ret, &body_ty, *span)`, and re-binding each name with a generalized scheme once all
    /// bodies are checked. `fns` is non-empty and every element is `Stmt::Fn` (the caller's run).
    ///
    /// Two members of one run may NOT share a name — that is an error, reported here. Pre-binding the
    /// whole run makes `fn a … fn a …` genuinely ambiguous rather than just shadowing: last-wins
    /// requires the second `a` to be the INNERMOST binding, while a sibling that calls `a` requires
    /// `a` to be OUTSIDE it, and with `fn b(z){ a(z) } fn a(x){ x } fn a(y){ true }` no ordering
    /// satisfies both — the program typechecks as `Bool` (last-wins) but evaluates through the first
    /// `a` to a `Nat`. There is no winner to pick, so the honest move is to reject, as Rust does
    /// ("the name `a` is defined multiple times"). Two runs separated by a non-`fn` statement are
    /// unaffected: those are ordinary shadowing, not a duplicate, and stay legal.
    fn infer_fn_run(&mut self, env: &mut TyEnv, fns: &[Stmt]) {
        let rec_mark = env.mark();
        // Pass 1: create every function's type and bind its name monomorphically, all before any
        // body is checked (monomorphic mutual recursion).
        let mut sigs: Vec<(Vec<Ty>, Ty, Ty)> = Vec::with_capacity(fns.len());
        let mut defined: HashSet<&str> = HashSet::with_capacity(fns.len());
        for stmt in fns {
            let Stmt::Fn { name, params, span, .. } = stmt else {
                continue;
            };
            if !defined.insert(name.as_str()) {
                // Report and carry on binding it: recovery keeps the rest of the block checkable, and
                // `sigs` must stay index-aligned with `fns` for pass 2.
                self.error(
                    *span,
                    format!("the name `{name}` is defined multiple times in the same group of functions"),
                );
            }
            let param_tys: Vec<Ty> = params.iter().map(|_| self.fresh()).collect();
            let ret = self.fresh();
            let fun = Ty::Fun(param_tys.clone(), Box::new(ret.clone()));
            env.insert(name.clone(), Scheme::mono(fun.clone()), false);
            sigs.push((param_tys, ret, fun));
        }
        // Pass 2: check each body in turn. Parameters are assignable locals within the function
        // body (e.g. `count_down` reassigns its own `n`), even though they aren't declared with
        // `let mut`.
        for (stmt, (param_tys, ret, _)) in fns.iter().zip(&sigs) {
            let Stmt::Fn { params, body, span, .. } = stmt else {
                continue;
            };
            let body_mark = env.mark();
            for (p, pt) in params.iter().zip(param_tys) {
                env.insert(p.name.clone(), Scheme::mono(pt.clone()), true);
            }
            let body_ty = self.infer_block(env, body);
            self.unify(ret, &body_ty, *span);
            env.truncate(body_mark);
        }
        // Re-bind every name in the run with a generalized scheme for the rest of the block, once
        // all of the run's monomorphic bindings (and the last body's params) are out of the way.
        env.truncate(rec_mark);
        for (stmt, (_, _, fun)) in fns.iter().zip(&sigs) {
            let Stmt::Fn { name, .. } = stmt else {
                continue;
            };
            let scheme = self.generalize(env, fun);
            env.insert(name.clone(), scheme, false);
        }
    }

    fn infer_stmt(&mut self, env: &mut TyEnv, stmt: &Stmt) {
        match stmt {
            Stmt::Let { name, mutable, value, .. } => {
                let vt = self.infer_expr(env, value);
                // A `let` binding a tail-less block (`Unit`) is using a statement as a value.
                self.require_value(&vt, value.span());
                let scheme = if *mutable { Scheme::mono(self.resolve(&vt)) } else { self.generalize(env, &vt) };
                env.insert(name.clone(), scheme, *mutable);
            }
            // `let (a, b) = e` binds each name as `let a = e.0; let b = e.1;` would, generalised the
            // same way, and refuses a name twice in one pattern (`_` aside, which binds nothing a
            // reader can tell apart).
            Stmt::LetTuple { names, value, .. } => {
                let vt = self.infer_expr(env, value);
                self.require_value(&vt, value.span());
                let parts: Vec<Ty> = names.iter().map(|_| self.fresh()).collect();
                self.unify(&Ty::Tuple(parts.clone()), &vt, value.span());
                let mut seen: HashSet<&str> = HashSet::with_capacity(names.len());
                for p in names {
                    if p.name != "_" && !seen.insert(p.name.as_str()) {
                        self.error(p.span, format!("the name `{}` is bound more than once in this pattern", p.name));
                    }
                }
                for (p, part) in names.iter().zip(&parts) {
                    let scheme = self.generalize(env, part);
                    env.insert(p.name.clone(), scheme, false);
                }
            }
            // A lone `fn` is the degenerate case of a run of one; `infer_block_inner` is the
            // normal call site (it groups consecutive `Stmt::Fn`s before reaching here), but
            // routing a singleton through the same function keeps this arm correct — rather than
            // a second, driftable copy — if `infer_stmt` is ever called on a `Stmt::Fn` directly.
            Stmt::Fn { .. } => self.infer_fn_run(env, std::slice::from_ref(stmt)),
            Stmt::Assign { target, value, target_span: _, span } => match env.lookup(target) {
                None => self.error(*span, format!("unbound variable `{target}`")),
                Some(b) => {
                    if !b.mutable {
                        self.error(*span, format!("cannot assign to immutable variable `{target}`"));
                    }
                    let target_ty = b.scheme.ty.clone();
                    let vt = self.infer_expr(env, value);
                    self.unify(&target_ty, &vt, *span);
                }
            },
            Stmt::While { cond, body, span } => {
                let ct = self.infer_expr(env, cond);
                self.expect(&ct, &Ty::Bool, *span);
                self.infer_block(env, body);
            }
            Stmt::Expr(e) => {
                self.infer_expr(env, e);
            }
            // Nothing was parsed, so nothing is inferred and nothing is bound. A binding invented
            // here would be a name the source does not contain.
            Stmt::Error { .. } => {}
            // Both bounds are checked in the statement's own env, before the variable exists, so a
            // range that names an outer binding of the same name sees that one. The variable is an
            // immutable `Nat` in `inner`, a clone only the body sees, so it cannot leak to the
            // statements after the loop. The body's value is discarded unchecked, as `While`'s is.
            Stmt::For { var, start, end, body, .. } => {
                let st = self.infer_expr(env, start);
                self.expect(&st, &Ty::Nat, start.span());
                let et = self.infer_expr(env, end);
                self.expect(&et, &Ty::Nat, end.span());
                let mut inner = clone_env(env);
                inner.insert(var.name.clone(), Scheme::mono(Ty::Nat), false);
                self.infer_block(&inner, body);
            }
        }
    }

    /// Wraps `infer_expr_inner` with the depth guard so every nesting level (mutually recursive with
    /// `infer_block`) is counted and every return path decrements `self.depth`.
    fn infer_expr(&mut self, env: &TyEnv, expr: &Expr) -> Ty {
        self.depth += 1;
        if self.depth > MAX_TYPE_DEPTH {
            if self.depth == MAX_TYPE_DEPTH + 1 {
                self.error(expr.span(), "expression nested too deeply");
            }
            self.depth -= 1;
            return self.fresh();
        }
        let ty = self.infer_expr_inner(env, expr);
        self.depth -= 1;
        ty
    }

    #[allow(clippy::too_many_lines)]
    fn infer_expr_inner(&mut self, env: &TyEnv, expr: &Expr) -> Ty {
        match expr {
            Expr::Nat { .. } => Ty::Nat,
            Expr::Bool { .. } => Ty::Bool,
            Expr::Char { .. } => Ty::Char,
            Expr::Str { .. } => Ty::String,
            Expr::Var { name, span } => {
                if let Some(b) = env.lookup(name) {
                    let scheme = b.scheme.clone();
                    self.instantiate(&scheme)
                } else {
                    self.error(*span, format!("unbound variable `{name}`"));
                    self.fresh()
                }
            }
            Expr::List { items, .. } => {
                let elem = self.fresh();
                for item in items {
                    let it = self.infer_expr(env, item);
                    self.unify(&elem, &it, item.span());
                }
                Ty::List(Box::new(elem))
            }
            Expr::Tuple { items, .. } => {
                let parts = items
                    .iter()
                    .map(|item| {
                        let it = self.infer_expr(env, item);
                        self.require_value(&it, item.span());
                        it
                    })
                    .collect();
                Ty::Tuple(parts)
            }
            Expr::Project { recv, index, span, .. } => {
                let before = self.diags.len();
                let rt = self.infer_expr(env, recv);
                // The parse error already said what is wrong; `.k` on it adds nothing. Nor does
                // "not known yet" on a receiver whose own error left its type unknown (`nope.0`).
                if matches!(recv.as_ref(), Expr::Error { .. })
                    || (self.diags.len() > before && matches!(self.resolve(&rt), Ty::Var(_)))
                {
                    return self.fresh();
                }
                // NO ROW TYPES: the receiver's type as the substitution stands HERE decides, so a
                // projection whose tuple is only learned later (`|p| p.0`) is refused.
                match self.resolve(&rt) {
                    Ty::Tuple(ps) => {
                        if let Some(part) = usize::try_from(*index).ok().and_then(|k| ps.get(k)) {
                            part.clone()
                        } else {
                            let ty = Ty::Tuple(ps);
                            self.error(
                                *span,
                                format!("`.{index}` is out of range: `{}` has no part {index}", self.type_text(&ty)),
                            );
                            self.fresh()
                        }
                    }
                    Ty::Var(_) => {
                        self.error(
                            *span,
                            format!(
                                "`.{index}` needs a tuple, but this value's type is not known yet here; \
                                 `let (a, b) = ...` destructures one without needing it"
                            ),
                        );
                        self.fresh()
                    }
                    other => {
                        self.error(*span, format!("`.{index}` needs a tuple, found `{}`", self.type_text(&other)));
                        self.fresh()
                    }
                }
            }
            Expr::Binary { op, lhs, rhs, span } => {
                let lt = self.infer_expr(env, lhs);
                let rt = self.infer_expr(env, rhs);
                if matches!(op, BinOp::Eq | BinOp::Ne) {
                    // The operands agree with each other, at any comparable type. Whether that type is
                    // comparable is checked once it is ground (`settle_eq_site`).
                    let before = self.diags.len();
                    self.unify(&lt, &rt, rhs.span());
                    let site = EqSite { span: *span, op: *op, ty: lt, check: self.diags.len() == before };
                    let mut vs = Vec::new();
                    self.free_vars(&site.ty, &mut vs);
                    if vs.is_empty() {
                        self.settle_eq_site(&site);
                    } else {
                        self.eq_pending.push(site);
                    }
                } else {
                    // `&&` and `||` take `Bool`s; every other operator here takes `Nat`s.
                    let operand = if op.is_logical() { Ty::Bool } else { Ty::Nat };
                    self.expect(&lt, &operand, lhs.span());
                    self.expect(&rt, &operand, rhs.span());
                }
                if op.is_comparison() || op.is_logical() { Ty::Bool } else { Ty::Nat }
            }
            Expr::If { cond, then_blk, else_blk, .. } => {
                let ct = self.infer_expr(env, cond);
                self.expect(&ct, &Ty::Bool, cond.span());
                let tt = self.infer_block(env, then_blk);
                let et = self.infer_block(env, else_blk);
                self.unify(&tt, &et, else_blk.span);
                self.require_value(&tt, then_blk.span);
                tt
            }
            Expr::Block { block, .. } => self.infer_block(env, block),
            Expr::Lambda { params, body, .. } => {
                let param_tys: Vec<Ty> = params.iter().map(|_| self.fresh()).collect();
                let mut env2 = clone_env(env);
                for (p, pt) in params.iter().zip(&param_tys) {
                    env2.insert(p.name.clone(), Scheme::mono(pt.clone()), true);
                }
                let body_ty = self.infer_expr(&env2, body);
                Ty::Fun(param_tys, Box::new(body_ty))
            }
            Expr::Call { callee, args, span } => {
                let ft = self.infer_expr(env, callee);
                let arg_tys: Vec<Ty> = args.iter().map(|a| self.infer_expr(env, a)).collect();
                let ret = self.fresh();
                self.unify(&ft, &Ty::Fun(arg_tys, Box::new(ret.clone())), *span);
                ret
            }
            Expr::Method { recv, name, args, span, .. } => {
                // UFCS: `recv.m(args)` types as `m(recv, args)`.
                let recv_ty = self.infer_expr(env, recv);
                let fun_ty = if let Some(b) = env.lookup(name) {
                    let scheme = b.scheme.clone();
                    self.instantiate(&scheme)
                } else {
                    self.error(*span, format!("unbound variable `{name}`"));
                    return self.fresh();
                };
                let mut arg_tys = vec![recv_ty];
                arg_tys.extend(args.iter().map(|a| self.infer_expr(env, a)));
                let ret = self.fresh();
                self.unify(&fun_ty, &Ty::Fun(arg_tys, Box::new(ret.clone())), *span);
                ret
            }
            // A fresh variable unifies with anything, so an unparsed expression adds no type error
            // of its own on top of the parse error already reported. This is the same answer this
            // function already gives an unbound variable and an over-deep expression.
            Expr::Error { .. } => self.fresh(),
            Expr::Not { operand, .. } => {
                let t = self.infer_expr(env, operand);
                self.expect(&t, &Ty::Bool, operand.span());
                Ty::Bool
            }
        }
    }

    /// Unify but phrase the failure as "expected `expected`" (used for operator operands).
    fn expect(&mut self, actual: &Ty, expected: &Ty, span: Span) {
        let a = self.resolve(actual);
        if matches!(a, Ty::Var(_)) {
            self.unify(&a, expected, span);
        } else if a != *expected {
            let message = format!("expected `{}`, found `{}`", self.type_text(expected), self.type_text(&a));
            self.error(span, message);
        }
    }

    /// Report if a type is `Unit` in a position that needs a real value.
    fn require_value(&mut self, ty: &Ty, span: Span) {
        if self.resolve(ty) == Ty::Unit {
            let message = format!("expected a value, found a statement (`{}`)", self.type_text(&Ty::Unit));
            self.error(span, message);
        }
    }
}

impl BinOp {
    fn is_comparison(self) -> bool {
        matches!(self, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
    }

    fn is_logical(self) -> bool {
        matches!(self, BinOp::And | BinOp::Or)
    }
}

/// Can `==` and `!=` compare values of `ty`? `Nat`, `Bool`, `Char`, `String`, a list of a comparable type
/// and a tuple whose parts are all comparable. Every arm is written out, with no `_`, so a new type has
/// to answer here.
///
/// A worklist, not recursion: nothing bounds how deep an inferred type nests.
fn comparable(ty: &Ty) -> bool {
    let mut work = vec![ty];
    while let Some(ty) = work.pop() {
        match ty {
            // `settle_eq_sites` binds every variable left in a site, so `Var` is never met here.
            Ty::Nat | Ty::Bool | Ty::Char | Ty::String | Ty::Var(_) => {}
            Ty::List(elem) => work.push(elem),
            Ty::Tuple(parts) => work.extend(parts),
            Ty::Fun(..) | Ty::Unit => return false,
        }
    }
    true
}

fn clone_env(env: &TyEnv) -> TyEnv {
    TyEnv {
        stack: env
            .stack
            .iter()
            .map(|b| Binding { name: b.name.clone(), scheme: b.scheme.clone(), mutable: b.mutable })
            .collect(),
    }
}

fn subst_vars(ty: &Ty, mapping: &HashMap<u32, Ty>) -> Ty {
    match ty {
        Ty::Var(v) => mapping.get(v).cloned().unwrap_or(Ty::Var(*v)),
        Ty::List(t) => Ty::List(Box::new(subst_vars(t, mapping))),
        Ty::Fun(ps, r) => {
            Ty::Fun(ps.iter().map(|p| subst_vars(p, mapping)).collect(), Box::new(subst_vars(r, mapping)))
        }
        Ty::Tuple(ps) => Ty::Tuple(ps.iter().map(|p| subst_vars(p, mapping)).collect()),
        Ty::Nat | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => ty.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    fn diags(src: &str) -> Vec<Diagnostic> {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        typecheck(&prog.unwrap())
    }

    fn assert_ok(src: &str) {
        let ds = diags(src);
        assert!(ds.is_empty(), "expected well-typed, got: {ds:?}");
    }

    fn assert_err(src: &str, needle: &str) {
        let ds = diags(src);
        assert!(ds.iter().any(|d| d.message.contains(needle)), "expected an error containing {needle:?}, got: {ds:?}");
    }

    #[test]
    fn arithmetic_and_comparison_are_well_typed() {
        assert_ok("1 + 2 * 3");
        assert_ok("if 1 > 0 { 1 } else { 2 }");
    }

    #[test]
    fn adding_a_bool_to_a_nat_is_an_error() {
        assert_err("1 + true", "expected `Nat`");
    }

    /// The one diagnostic `src` yields, as its message and the source it points at.
    fn only_error(src: &str) -> (String, &str) {
        let ds = diags(src);
        assert_eq!(ds.len(), 1, "expected exactly one error, got: {ds:?}");
        (ds[0].message.clone(), &src[ds[0].span.start..ds[0].span.end])
    }

    #[test]
    fn a_nat_left_of_a_logical_operator_is_an_error_at_that_operand() {
        assert_eq!(only_error("1 && true"), ("expected `Bool`, found `Nat`".to_string(), "1"));
    }

    #[test]
    fn a_nat_right_of_a_logical_operator_is_an_error_at_that_operand() {
        assert_eq!(only_error("true || 1 + 2"), ("expected `Bool`, found `Nat`".to_string(), "1 + 2"));
    }

    #[test]
    fn a_bang_on_a_nat_is_an_error_at_the_operand() {
        assert_eq!(only_error("!3"), ("expected `Bool`, found `Nat`".to_string(), "3"));
    }

    #[test]
    fn the_logical_operators_take_and_answer_bool() {
        assert_ok("true && 1 > 0");
        assert_ok("if !true || false { 1 } else { 2 }");
        assert_ok("let p = |x| x > 0 && !(x == 3); p(2)");
        assert_err("(true && false) + 1", "expected `Nat`, found `Bool`");
        assert_err("!true + 1", "expected `Nat`, found `Bool`");
    }

    #[test]
    fn dividing_a_nat_by_a_bool_is_an_error() {
        assert_err("1 / true", "expected `Nat`");
        assert_ok("7 / 2 % 3");
    }

    #[test]
    fn unbound_variable_is_reported() {
        assert_err("nope + 1", "unbound variable `nope`");
    }

    /// A condition that is not a `Bool` names `Bool` as the type expected and its own as the type
    /// found, as an operand of `+` names `Nat` and its own.
    #[test]
    fn a_while_condition_that_is_not_a_bool_reports_bool_as_expected() {
        let ms: Vec<String> = diags("while 1 { } 0").into_iter().map(|d| d.message).collect();
        assert_eq!(ms, vec!["expected `Bool`, found `Nat`".to_string()]);
    }

    #[test]
    fn an_if_condition_that_is_not_a_bool_reports_bool_as_expected() {
        let ms: Vec<String> = diags("if 1 { 2 } else { 3 }").into_iter().map(|d| d.message).collect();
        assert_eq!(ms, vec!["expected `Bool`, found `Nat`".to_string()]);
    }

    #[test]
    fn if_branches_must_agree() {
        assert_err("if true { 1 } else { false }", "type mismatch");
    }

    #[test]
    fn method_call_types_as_ufcs() {
        // `recv.m(args)` types as `m(recv, args)`.
        assert_ok("fn add(a, b) { a + b } 1.add(2)");
        // A wrong argument type through method syntax is a mismatch.
        assert_err("fn add(a, b) { a + b } 1.add(cons(1, nil))", "type mismatch");
        // An unknown method name is an unbound variable.
        assert_err("1.nope(2)", "unbound variable `nope`");
    }

    #[test]
    fn wrong_argument_count_is_an_arity_error() {
        assert_err("fn id(x) { x } id(1, 2)", "argument(s)");
    }

    #[test]
    fn self_application_fails_the_occurs_check() {
        assert_err("fn f(x) { x(x) } 0", "recursive type");
    }

    #[test]
    fn closure_applies_at_its_argument_type() {
        assert_ok("let add1 = |x| x + 1; add1(41)");
        // add1 wants a Nat; handing it a List is a mismatch.
        assert_err("let add1 = |x| x + 1; add1(cons(1, nil))", "type mismatch");
    }

    #[test]
    fn fn_bindings_are_let_polymorphic() {
        // `id` is used at both Bool and Nat — only sound if generalized at the `fn` binding.
        assert_ok("fn id(x) { x } if id(true) { id(1) } else { id(2) }");
    }

    #[test]
    fn map_and_fold_written_in_language_typecheck() {
        let src = "\
            fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
            fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }\n\
            fn add(a, b) { a + b }\n\
            fn add1(x) { x + 1 }\n\
            fold(map(cons(3, cons(1, cons(2, nil))), add1), 0, add)";
        assert_ok(src);
    }

    #[test]
    fn count_down_typechecks() {
        let src = "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(3)";
        assert_ok(src);
    }

    #[test]
    fn assignment_to_immutable_is_an_error() {
        assert_err("{ let x = 1; x = 2; x }", "cannot assign to immutable");
    }

    #[test]
    fn assignment_to_undeclared_is_an_error() {
        assert_err("{ let mut x = 1; y = 2; x }", "unbound variable `y`");
    }

    #[test]
    fn value_position_block_needs_a_tail() {
        // `let z = { let a = 1; };` binds z to a tail-less block -> Unit where a value is needed.
        assert_err("{ let z = { let a = 1; }; z }", "expected a value");
    }

    #[test]
    fn closure_params_are_assignable_like_fn_params() {
        // A closure may reassign its own parameter, consistent with named `fn`.
        assert_ok("let f = |x| { x = x + 1; x }; f(1)");
    }

    #[test]
    fn mutually_recursive_fns_typecheck() {
        let src = "fn is_even(n){ if n == 0 { true } else { is_odd(n - 1) } } \
                   fn is_odd(n){ if n == 0 { false } else { is_even(n - 1) } } is_even(10)";
        assert!(crate::analyze(src).diagnostics.is_empty(), "{:?}", crate::analyze(src).diagnostics);
    }

    #[test]
    fn a_forward_reference_without_a_cycle_typechecks() {
        // `a` calls `b`, defined after it, and `b` calls nothing — no cycle, but the same ordering gate.
        let src = "fn a(n){ b(n) + 1 } fn b(n){ n * 2 } a(3)";
        assert!(crate::analyze(src).diagnostics.is_empty(), "{:?}", crate::analyze(src).diagnostics);
    }

    #[test]
    fn two_fns_in_one_run_may_not_share_a_name() {
        // `fn a … fn a …` in one run is rejected: pre-binding the whole run makes it ambiguous
        // rather than redundant — see `infer_fn_run`'s doc comment.
        //
        // The unsound shape this closes: this program typechecks as `Bool` (last-wins picks the
        // second `a`) but, since `b` needs `a` bound OUTSIDE it, evaluates through the FIRST `a` to
        // `Nat(3)` — a well-typed program producing a value of the wrong type. No ordering can
        // satisfy both constraints, which is why the answer is rejection and not a better ordering.
        assert_err("fn b(z){ a(z) } fn a(x){ x } fn a(y){ true } a(3)", "the name `a` is defined multiple times");
        // Without the rejection, `b(3)` is 3 if the first `a` wins and 4 if the second does. Both
        // readings are defensible, which is the point — neither is on offer.
        assert_err("fn a(x){ x } fn b(y){ a(y) } fn a(z){ z + 1 } b(3)", "the name `a` is defined multiple times");
        // Three definitions: reported once per redefinition, and the run still typechecks onward.
        assert_err("fn a(x){a(x)} fn a(x){a(x)} fn a(x){x} a(1)", "the name `a` is defined multiple times");
        assert_eq!(
            diags("fn a(x){a(x)} fn a(x){a(x)} fn a(x){x} a(1)")
                .iter()
                .filter(|d| d.message.contains("defined multiple times"))
                .count(),
            2,
            "one diagnostic per REDEFINITION, not per definition"
        );
    }

    #[test]
    fn the_same_name_in_two_different_runs_is_still_legal() {
        // Only a duplicate WITHIN one adjacent run is rejected. A non-`fn` statement ends the run, so
        // the second `fn a` is ordinary shadowing and must not be caught by the duplicate check.
        assert_ok("fn a(x){ x } let sep = 0; fn a(y){ y + 1 } a(3)");
        assert_eq!(crate::run("fn a(x){ x } let sep = 0; fn a(y){ y + 1 } a(3)").unwrap(), crate::value::Value::Nat(4));
        // Same name at a different nesting level is likewise untouched.
        assert_ok("fn a(x){ x } fn outer(y){ fn a(z){ z + 1 } a(y) } outer(3)");
    }

    #[test]
    fn a_fn_separated_by_a_let_still_cannot_forward_reference() {
        // The documented bound: grouping stops at a non-`fn` statement.
        let src = "fn a(n){ b(n) } let k = 1; fn b(n){ n } a(3)";
        assert!(!crate::analyze(src).diagnostics.is_empty(), "expected an unbound-name diagnostic");
    }

    #[test]
    fn result_type_infers_top_level() {
        use crate::parser::parse;
        let ty = |src: &str| super::result_type(&parse(src).0.unwrap());
        assert_eq!(ty("1 + 2"), Ok(Ty::Nat));
        assert_eq!(ty("2 > 1"), Ok(Ty::Bool));
        assert_eq!(ty("[1, 2, 3]"), Ok(Ty::List(Box::new(Ty::Nat))));
        assert!(ty("head(nil)").is_ok()); // nil-typed head is polymorphic but well-typed
        assert!(ty("1 + true").is_err()); // ill-typed → diagnostics
    }

    #[test]
    fn an_error_expression_types_as_a_fresh_variable_and_adds_no_type_error() {
        use crate::ast::{BinOp, Block, Expr, Program};
        // `1 + <error>`. A fresh variable unifies with Nat, so the ONLY diagnostic a user sees for
        // a broken file is the parse error — not a type error stacked on top of it. An arm answering
        // `Ty::Bool` fails this.
        let program = Program {
            block: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::Binary {
                    op: BinOp::Add,
                    lhs: Box::new(Expr::Nat { value: 1, span: Span::new(0, 1) }),
                    rhs: Box::new(Expr::Error { span: Span::new(4, 7) }),
                    span: Span::new(0, 7),
                })),
                span: Span::new(0, 7),
            },
            language: crate::language::Language::Redextape,
        };
        assert_eq!(typecheck(&program), Vec::new(), "an error node must not cascade");
    }

    #[test]
    fn an_error_expression_in_a_bool_position_also_adds_no_type_error() {
        use crate::ast::{Block, Expr, Program};
        // The sibling of the test above, in a position the `Nat`-expecting one above cannot probe:
        // an `if` condition unifies against `Ty::Bool`. An arm that answered a hardcoded `Ty::Nat`
        // instead of `self.fresh()` would still pass the test above (a fresh `Var` unifies with
        // `Nat` too, same as it does here), while it would cascade a spurious "expected `Nat`,
        // found `Bool`" type-mismatch diagnostic on this one. An arm answering `Ty::Nat` fails this.
        let then_blk = Block {
            stmts: Vec::new(),
            tail: Some(Box::new(Expr::Nat { value: 1, span: Span::new(4, 5) })),
            span: Span::new(4, 5),
        };
        let else_blk = Block {
            stmts: Vec::new(),
            tail: Some(Box::new(Expr::Nat { value: 2, span: Span::new(6, 7) })),
            span: Span::new(6, 7),
        };
        let program = Program {
            block: Block {
                stmts: Vec::new(),
                tail: Some(Box::new(Expr::If {
                    cond: Box::new(Expr::Error { span: Span::new(0, 3) }),
                    then_blk,
                    else_blk,
                    else_if: false,
                    span: Span::new(0, 7),
                })),
                span: Span::new(0, 7),
            },
            language: crate::language::Language::Redextape,
        };
        assert_eq!(typecheck(&program), Vec::new(), "an error node in a Bool-expecting position must not cascade");
    }

    /// The result type of `src`, shown, or the first error's message.
    fn shown(src: &str) -> Result<String, String> {
        let (prog, ds) = parse(src);
        assert!(ds.is_empty(), "parse errors: {ds:?}");
        super::result_type(&prog.unwrap()).map(|t| crate::ty::show(&t)).map_err(|ds| ds[0].message.clone())
    }

    #[test]
    fn a_tuple_has_the_types_of_its_parts_and_a_projection_takes_one() {
        assert_eq!(shown("(1, true)").as_deref(), Ok("(Nat, Bool)"));
        assert_eq!(shown("(1, [2], (true, [3]))").as_deref(), Ok("(Nat, List<Nat>, (Bool, List<Nat>))"));
        assert_eq!(shown("[(1, 2), (3, 4)]").as_deref(), Ok("List<(Nat, Nat)>"));
        assert_eq!(shown("let t = ((1, 2), [3]); t.0.1 + head(t.1)").as_deref(), Ok("Nat"));
        assert_eq!(shown("(1, true).1").as_deref(), Ok("Bool"));
        assert_eq!(shown("(|x| x + 1, 2)").as_deref(), Ok("((Nat) -> Nat, Nat)"));
        assert_eq!(shown("let (a, b) = (1, [true]); b").as_deref(), Ok("List<Bool>"));
        assert_eq!(shown("fn head(x) { x + 1 } (1, 2).1").as_deref(), Ok("Nat"));
    }

    #[test]
    fn a_destructured_function_is_generalised_at_each_name() {
        // `swap` learns its parameter is a pair from the pattern, and is used at two pair types.
        let src = "fn swap(p) { let (a, b) = p; (b, a) } (swap((1, true)), swap((false, 2)))";
        assert_eq!(shown(src).as_deref(), Ok("((Bool, Nat), (Nat, Bool))"));
        // Each name of a pattern is generalised by itself, as a `let` name is.
        assert_ok("let (id, n) = (|x| x, 1); (id(n), id(true))");
        assert_ok("let (_, _) = (1, 2); 0");
        assert_ok("let mut p = (0, 1); while p.0 < 5 { let (a, b) = p; p = (b, a + b); } p");
    }

    #[test]
    fn each_tuple_error_says_what_is_wrong() {
        assert_err("let (a, b) = (1, 2, 3); a", "a tuple of 3 parts where 2 were expected");
        assert_err("let t = (1, 2); let u = (1, 2, 3); if true { t } else { u }", "where 2 were expected");
        assert_err("let (a, b) = 1; a", "type mismatch");
        assert_err("let (a, a) = (1, 2); a", "the name `a` is bound more than once in this pattern");
        assert_err("(1, 2).2", "`.2` is out of range: `(Nat, Nat)` has no part 2");
        assert_err("let t = (1, 2); t.18446744073709551615", "has no part 18446744073709551615");
        assert_err("[1].0", "`.0` needs a tuple, found `List<Nat>`");
        assert_err("1.0", "`.0` needs a tuple, found `Nat`");
        assert_err("(1, true).1 + 1", "expected `Nat`");
        // NO ROW TYPES: a projection on a value whose type is not yet known is refused, not deferred.
        assert_err("fn first(p) { p.0 } first((1, 2))", "this value's type is not known yet here");
        let map = "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }";
        assert_err(&format!("{map} [(1, 2)].map(|p| p.0)"), "this value's type is not known yet here");
        assert_ok(&format!("{map} [(1, 2)].map(|p| {{ let (a, _) = p; a }})"));
        // A receiver with an error of its own gets that error alone, not a second about `.0`.
        let ds = diags("nope.0");
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert!(ds[0].message.contains("unbound"), "{ds:?}");
    }

    #[test]
    fn a_part_must_be_a_value() {
        // As a list element must be: a statement-only block has no value to store.
        assert_err("(1, { let x = 1; })", "expected a value, found a statement (`Unit`)");
        assert_err("let (a, b) = { let x = 1; }; a", "expected a value, found a statement (`Unit`)");
    }

    #[test]
    fn bools_and_lists_compare_with_eq_and_ne() {
        assert_ok("true == false");
        assert_ok("true != false");
        assert_ok("[1, 2] == [1, 2]");
        assert_ok("[[1], []] != [[2]]");
        assert_ok("[] == []");
        assert_ok("[true] == [false]");
        // The operands must still agree with each other, and the one error is at the right operand.
        assert_eq!(only_error("1 == true"), ("type mismatch: expected `Nat`, found `Bool`".to_string(), "true"));
    }

    #[test]
    fn ordering_operators_stay_nat_only() {
        assert_err("true < false", "expected `Nat`");
        assert_err("[1] > [2]", "expected `Nat`");
        assert_err("true <= false", "expected `Nat`");
        assert_err("[1] >= [2]", "expected `Nat`");
        assert_err("'a' < 'b'", "expected `Nat`");
        assert_err("\"a\" > \"b\"", "expected `Nat`");
        assert_err("(1, 2) <= (1, 2)", "expected `Nat`");
    }

    #[test]
    fn strings_chars_and_tuples_compare_with_eq_and_ne() {
        assert_ok("\"hi\" == \"hi\"");
        assert_ok("'a' != 'b'");
        assert_ok("(1, [true]) == (1, [true])");
        assert_ok("[(1, \"a\")] != [(2, \"b\")]");
        assert_ok("((1, 'a'), [\"b\"]) == ((1, 'a'), [\"b\"])");
    }

    #[test]
    fn a_tuple_holding_a_function_cannot_be_compared() {
        assert_err("let f = |x| x; (1, f) == (1, f)", "cannot compare values of type `(Nat, (Nat) -> Nat)` with `==`");
        assert_err("let f = |x| x; (f, 1) == (f, 1)", "cannot compare values of type `((Nat) -> Nat, Nat)` with `==`");
        assert_err("let f = |x| x; [(1, f)] != [(1, f)]", "cannot compare");
        // Past a part that compares, in a tuple inside the tuple.
        assert_err("let f = |x| x; (1, (true, f)) == (1, (true, f))", "cannot compare");
    }

    #[test]
    fn functions_cannot_be_compared() {
        assert_err("let f = |x| x; f == f", "cannot compare values of type `(Nat) -> Nat` with `==`");
        assert_err("let f = |x| x; f != f", "cannot compare values of type `(Nat) -> Nat` with `!=`");
        assert_err("[|x| x] == [|y| y]", "cannot compare");
    }

    #[test]
    fn a_comparison_whose_operands_disagree_reports_once() {
        // The mismatch alone: whichever side is the function, it is not then called uncomparable too.
        for src in ["(|x| x) == 1", "1 == (|x| x)", "[|x| x] == [1]"] {
            let ds = diags(src);
            assert_eq!(ds.len(), 1, "{src}: {ds:?}");
            assert!(ds[0].message.contains("type mismatch"), "{src}: {ds:?}");
        }
    }

    #[test]
    fn a_function_type_that_arrives_after_the_comparison_is_refused() {
        // `x` is still a variable at `x == x`; only `x(1)` makes it a function.
        assert_err("fn g(x) { let b = x == x; x(1) } 0", "cannot compare");
    }

    #[test]
    fn a_comparison_inside_a_fn_defaults_its_operands_to_nat() {
        use crate::parser::parse;
        let ty = super::result_type(&parse("fn same(x, y) { x == y } same").0.unwrap());
        assert_eq!(ty, Ok(Ty::Fun(vec![Ty::Nat, Ty::Nat], Box::new(Ty::Bool))));
    }

    #[test]
    fn a_comparison_over_a_variable_still_in_scope_is_not_defaulted() {
        // At `let g`, the operand type is `x`'s, which `env` still holds; `g(true)` makes it `Bool`.
        let src = "fn f(x) { let g = |y| x == y; g(true) } f(false)";
        assert_eq!(crate::run(src).unwrap(), crate::value::Value::Bool(false));
    }
}
