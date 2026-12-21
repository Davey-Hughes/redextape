//! What the rxML spelling means in the shared AST. Currying lives in `Lowering` and, for an
//! application all at once, in `arity`, which needs the whole tree to know what each name owes.

use std::collections::HashSet;

use crate::ast::{
    Block, Expr, ListRest, MatchArm, MatchForm, Param, Pattern, PatternKind, RestBinding, Stmt, TypeExpr, TypeExprKind,
};
use crate::diagnostic::Diagnostic;
use crate::language::Currying;
use crate::span::Span;

/// One `let` or `and` binding as written: `name p1 … pk : R = body`.
pub(super) struct Binding {
    pub name: String,
    pub name_span: Span,
    pub params: Vec<Param>,
    pub ret: Option<TypeExpr>,
    pub body: Expr,
    pub body_span: Span,
    /// From the `let` or `and` keyword to the end of `body`.
    pub span: Span,
}

/// One parameter as written: a name, or a tuple pattern matched against the hidden parameter that
/// takes its place.
pub(super) enum Written {
    Name(Param),
    Pattern { param: Param, pattern: Pattern },
}

/// `params` as one function's parameters and `body` inside them, the same in both currying modes. Each
/// pattern becomes its hidden parameter and a one-arm `match` on it, the matches nested in parameter
/// order inside the last parameter, so a later pattern's name hides an earlier one. A plain parameter
/// after a pattern that binds its name would be hidden by that pattern's `match`, so it takes a hidden
/// name too and is bound again under its own name at its place among the matches.
pub(super) fn patterned(params: Vec<Written>, body: Expr, body_span: Span, hidden: &mut usize) -> (Vec<Param>, Expr) {
    enum Wrap {
        Match(Param, Pattern),
        Rebind { name: String, hidden: String, span: Span },
    }
    let mut out = Vec::with_capacity(params.len());
    let mut wraps = Vec::new();
    let mut bound: HashSet<String> = HashSet::new();
    for written in params {
        match written {
            Written::Name(mut p) if bound.contains(&p.name) => {
                let name = std::mem::replace(&mut p.name, format!("$arg{hidden}"));
                *hidden += 1;
                wraps.push(Wrap::Rebind { name, hidden: p.name.clone(), span: p.span });
                out.push(p);
            }
            Written::Name(p) => out.push(p),
            Written::Pattern { param, pattern } => {
                bound.extend(pattern.bindings().into_iter().map(|(name, _)| name.to_string()));
                out.push(param.clone());
                wraps.push(Wrap::Match(param, pattern));
            }
        }
    }
    let body = wraps.into_iter().rev().fold(body, |body, wrap| match wrap {
        Wrap::Match(param, pattern) => {
            let span = pattern.span.merge(body_span);
            let scrutinee = Box::new(Expr::Var { name: param.name, span: pattern.span });
            let arm = MatchArm { pattern, guard: None, body, span };
            Expr::Match { scrutinee, arms: vec![arm], form: MatchForm::Match, span }
        }
        Wrap::Rebind { name, hidden, span } => {
            let value = Expr::Var { name: hidden, span };
            let stmt = Stmt::Let { name, mutable: false, value, name_span: span, span, ty: None };
            let span = span.merge(body_span);
            Expr::Block { block: Box::new(Block { stmts: vec![stmt], tail: Some(Box::new(body)), span }), span }
        }
    });
    (out, body)
}

/// How the parser lowers functions and applications: the mode it was asked for, and whether a curried
/// lowering has yet split anything of several parameters or arguments or read a library name, which
/// `Program.curried` reports.
pub(super) struct Lowering {
    pub currying: Currying,
    pub split: bool,
}

impl Lowering {
    /// `fun p1 … pk -> body`. Curried: one lambda per parameter, each spanning its parameter to `body`'s
    /// end, so a lambda the sugar made starts at its parameter and a written `fun` starts before it.
    /// All at once: one lambda of every parameter, spanning the first to `body`'s end.
    pub(super) fn params(&mut self, params: Vec<Param>, body: Expr, body_span: Span) -> Expr {
        if self.currying == Currying::AllAtOnce {
            let Some(first) = params.first() else { return body };
            let span = first.span.merge(body_span);
            return Expr::Lambda { params, body: Box::new(body), span };
        }
        self.split |= params.len() > 1;
        params.into_iter().rev().fold(body, |body, p| {
            let span = p.span.merge(body_span);
            Expr::Lambda { params: vec![p], body: Box::new(body), span }
        })
    }

    /// `f a b`, read from `span`'s start to its end. Curried: one call per argument,
    /// `Call(Call(f, [a]), [b])`. All at once: one call of every argument, which `arity::resolve` later
    /// shapes by what `f` owes; `span` reaching before `f` tells it `f` was written in parentheses.
    pub(super) fn apply(&mut self, callee: Expr, args: Vec<Expr>, span: Span) -> Expr {
        if args.is_empty() {
            return callee;
        }
        if self.currying == Currying::AllAtOnce {
            return Expr::Call { callee: Box::new(callee), args, span };
        }
        self.split |= args.len() > 1;
        args.into_iter().fold(callee, |callee, arg| {
            let span = callee.span().merge(arg.span());
            Expr::Call { callee: Box::new(callee), args: vec![arg], span }
        })
    }

    /// `let rec` and `and` bind a `Stmt::Fn`, and a plain `let` a `Stmt::Let` of every parameter's
    /// lambda, which sees an earlier binding of its name rather than itself. Curried, the `Stmt::Fn`
    /// takes the first parameter and its body is the rest's lambdas; all at once it takes them all.
    /// `starts_run` is `Some` for `let rec` and `and`.
    pub(super) fn binding(&mut self, b: Binding, starts_run: Option<bool>) -> Stmt {
        let Binding { name, name_span, mut params, ret, body, body_span, span } = b;
        let all_at_once = self.currying == Currying::AllAtOnce;
        let Some(starts_run) = starts_run else {
            let ty =
                ret.map(|r| if all_at_once && !params.is_empty() { one_arrow(&params, r) } else { arrows(&params, r) });
            let value = self.params(params, body, body_span);
            return Stmt::Let { name, mutable: false, value, name_span, span, ty };
        };
        let rest = if all_at_once { Vec::new() } else { params.split_off(1.min(params.len())) };
        self.split |= !rest.is_empty();
        let fn_ret = ret.map(|r| arrows(&rest, r));
        let tail = lower_curried(rest, body, body_span);
        let body = Block { span: body_span.merge(tail.span()), stmts: Vec::new(), tail: Some(Box::new(tail)) };
        Stmt::Fn { name, params, body, name_span, span, type_params: Vec::new(), ret: fn_ret, starts_run }
    }

    /// `input -> ret`, as written. All at once, an unparenthesized arrow to the right, `ret_chain`, joins
    /// this one: `a -> b -> r` is one function of two parameters, `a -> (b -> r)` one that returns one.
    pub(super) fn arrow(&self, input: TypeExpr, ret: TypeExpr, ret_chain: bool) -> TypeExpr {
        let span = input.span.merge(ret.span);
        if self.currying == Currying::AllAtOnce
            && ret_chain
            && let TypeExprKind::Fun { params, ret } = ret.kind
        {
            let params = std::iter::once(input).chain(params).collect();
            return TypeExpr { kind: TypeExprKind::Fun { params, ret }, span };
        }
        TypeExpr { kind: TypeExprKind::Fun { params: vec![input], ret: Box::new(ret) }, span }
    }
}

/// One lambda per parameter, as `Lowering::params` makes them curried; `body` itself for none.
fn lower_curried(params: Vec<Param>, body: Expr, body_span: Span) -> Expr {
    params.into_iter().rev().fold(body, |body, p| {
        let span = p.span.merge(body_span);
        Expr::Lambda { params: vec![p], body: Box::new(body), span }
    })
}

/// `p1 -> … -> R` over `params`' written types, one arrow per parameter, a parameter with none read
/// as `_`.
fn arrows(params: &[Param], ret: TypeExpr) -> TypeExpr {
    params.iter().rev().fold(ret, |ret, p| {
        let span = p.span.merge(ret.span);
        TypeExpr { kind: TypeExprKind::Fun { params: vec![written(p)], ret: Box::new(ret) }, span }
    })
}

/// One function type of every parameter in `params`, which is not empty, to `ret`.
fn one_arrow(params: &[Param], ret: TypeExpr) -> TypeExpr {
    let span = params.first().map_or(ret.span, |p| p.span.merge(ret.span));
    TypeExpr { kind: TypeExprKind::Fun { params: params.iter().map(written).collect(), ret: Box::new(ret) }, span }
}

/// A parameter's written type, or `_`.
fn written(p: &Param) -> TypeExpr {
    p.ty.clone().unwrap_or(TypeExpr { kind: TypeExprKind::Infer, span: p.span })
}

/// The shared name of a built-in written type: `nat`, `int`, `bool`, `list`, `char` and `string` are
/// `Nat`, `Int`, `Bool`, `List`, `Char` and `String`.
pub(super) fn builtin_type_name(name: &str) -> Option<&'static str> {
    match name {
        "nat" => Some("Nat"),
        "int" => Some("Int"),
        "bool" => Some("Bool"),
        "list" => Some("List"),
        "char" => Some("Char"),
        "string" => Some("String"),
        _ => None,
    }
}

/// A type parameter's shared name: `'a` is `A`, `'elem` is `Elem`.
pub(super) fn type_param_name(written: &str) -> String {
    let mut chars = written.trim_start_matches('\'').chars();
    chars.next().map_or_default(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
}

/// `head :: tail` as a list pattern: `x :: y :: t` is `[x, y]` with the rest bound to `t`, a `_` rest
/// binds nothing, and a fixed list tail lends its items, `x :: [y]` being `[x, y]`.
pub(super) fn cons_pattern(head: Pattern, tail: Pattern) -> Result<Pattern, Diagnostic> {
    let span = head.span.merge(tail.span);
    let (items, rest) = match tail.kind {
        PatternKind::Binding(name) => {
            let binding = Some(RestBinding { name, span: tail.span });
            (vec![head], Some(ListRest { binding, span: tail.span }))
        }
        PatternKind::Wildcard => (vec![head], Some(ListRest { binding: None, span: tail.span })),
        PatternKind::List { mut items, tail } => {
            items.insert(0, head);
            (items, tail)
        }
        _ => {
            return Err(Diagnostic::error(
                tail.span,
                "the tail of a `::` pattern must be a name, `_` or a list pattern",
            ));
        }
    };
    Ok(Pattern { kind: PatternKind::List { items, tail: rest }, span })
}
