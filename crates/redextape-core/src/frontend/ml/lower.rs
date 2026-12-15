//! What the ML-like spelling means in the shared AST. Currying lives in `lower_params` and
//! `lower_apply` alone, so a later front-end lane can change how functions of several parameters lower
//! without touching the parser.

use crate::ast::{Block, Expr, ListRest, Param, Pattern, PatternKind, RestBinding, Stmt, TypeExpr, TypeExprKind};
use crate::diagnostic::Diagnostic;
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

/// `fun p1 … pk -> body`: one lambda per parameter, each spanning its parameter to `body`'s end, so a
/// lambda the sugar made starts at its parameter and a written `fun` starts before it.
pub(super) fn lower_params(params: Vec<Param>, body: Expr, body_span: Span) -> Expr {
    params.into_iter().rev().fold(body, |body, p| {
        let span = p.span.merge(body_span);
        Expr::Lambda { params: vec![p], body: Box::new(body), span }
    })
}

/// `f a b`: one call per argument, `Call(Call(f, [a]), [b])`.
pub(super) fn lower_apply(callee: Expr, args: Vec<Expr>) -> Expr {
    args.into_iter().fold(callee, |callee, arg| {
        let span = callee.span().merge(arg.span());
        Expr::Call { callee: Box::new(callee), args: vec![arg], span }
    })
}

/// `let rec` and `and` bind a `Stmt::Fn` of the first parameter whose body is the rest's lambdas; a
/// plain `let` binds a `Stmt::Let` of every parameter's lambda, which sees an earlier binding of its
/// name rather than itself. `starts_run` is `Some` for `let rec` and `and`.
pub(super) fn lower_binding(b: Binding, starts_run: Option<bool>) -> Stmt {
    let Binding { name, name_span, mut params, ret, body, body_span, span } = b;
    let Some(starts_run) = starts_run else {
        let ty = ret.map(|r| arrows(&params, r));
        let value = lower_params(params, body, body_span);
        return Stmt::Let { name, mutable: false, value, name_span, span, ty };
    };
    let rest = params.split_off(1.min(params.len()));
    let fn_ret = ret.map(|r| arrows(&rest, r));
    let tail = lower_params(rest, body, body_span);
    let body = Block { span: body_span.merge(tail.span()), stmts: Vec::new(), tail: Some(Box::new(tail)) };
    Stmt::Fn { name, params, body, name_span, span, type_params: Vec::new(), ret: fn_ret, starts_run }
}

/// `p1 -> … -> R` over `params`' written types, a parameter with none read as `_`.
fn arrows(params: &[Param], ret: TypeExpr) -> TypeExpr {
    params.iter().rev().fold(ret, |ret, p| {
        let input = p.ty.clone().unwrap_or(TypeExpr { kind: TypeExprKind::Infer, span: p.span });
        let span = p.span.merge(ret.span);
        TypeExpr { kind: TypeExprKind::Fun { params: vec![input], ret: Box::new(ret) }, span }
    })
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
