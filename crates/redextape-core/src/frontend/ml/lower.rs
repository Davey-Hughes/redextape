//! What the ML-like spelling means in the shared AST. Currying lives in `Lowering` and, for an
//! application all at once, in `arity`, which needs the whole tree to know what each name owes.

use crate::ast::{Block, Expr, ListRest, Param, Pattern, PatternKind, RestBinding, Stmt, TypeExpr, TypeExprKind};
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

/// How the parser lowers functions and applications: the mode it was asked for, and whether a curried
/// lowering has yet split anything of several parameters or arguments, which `Program.curried` reports.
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

/// A written type name as the shared one: `nat`, `bool` and `list` are `Nat`, `Bool` and `List`.
/// `span` is the whole written type, `t list` included.
pub(super) fn type_name(name: &str, name_span: Span, args: Vec<TypeExpr>, span: Span) -> Result<TypeExpr, Diagnostic> {
    let shared = match name {
        "nat" => "Nat",
        "bool" => "Bool",
        "list" => "List",
        _ => {
            let message = format!("unknown type `{name}`: the types are `nat`, `bool`, `t list` and `t -> t`");
            return Err(Diagnostic::error(name_span, message));
        }
    };
    Ok(TypeExpr { kind: TypeExprKind::Named { name: shared.to_string(), name_span, args }, span })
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
