//! The rxC front-end, `.rxc`: its lexer, its parser and the tree it builds, that tree's lowering to the
//! shared one, its token classes, and how it spells types, values and function heads.
//!
//! Spelling follows C where C has a form: `nat`, `list<nat>`, `void`, a function as `nat(nat, bool)`, a
//! list as `{4, 3, 2, 1}`, a struct type as `struct point` and its value as `{.x = 3, .y = 8}`. Where C
//! has none (a function that returns a function) the redextape spelling stands in. A `char` and an
//! `enum` tag name `int`, and a string literal is a `list<char>`, so no value or inferred type spells
//! one; only a written type does.

mod lexer;
mod lower;
mod parser;
mod tree;

use crate::analysis::{Classified, TokenClass};
use crate::ast::{Param, Program, Stmt, TypeExpr, TypeExprKind};
use crate::diagnostic::Diagnostic;
use crate::language::ParseFor;
use crate::ty::Ty;
use lexer::Tok;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// `src` as C, to the shared tree, every declaration an assignment reaches marked mutable. `Run`
/// answers a tree only for a parse with no error; `Nav` answers the recovered one, and `None` only
/// above the token cap.
pub(crate) fn parse(src: &str, purpose: ParseFor) -> (Option<Program>, Vec<Diagnostic>) {
    let parsed = parser::parse(src);
    let mut program = parsed.program;
    if let Some(p) = program.as_mut() {
        crate::mutability::mark_assigned_mutable(p);
    }
    match purpose {
        ParseFor::Run if !parsed.diags.is_empty() => (None, parsed.diags),
        ParseFor::Run | ParseFor::Nav => (program, parsed.diags),
    }
}

/// `src` as an rxC library file (`parser::parse_library`), with every comment's span for its doc lines:
/// a tree only when all of `src` parsed.
pub(crate) fn parse_library(src: &str) -> (Option<Program>, Vec<Diagnostic>, Vec<crate::span::Span>) {
    let parsed = parser::parse_library(src);
    if !parsed.diags.is_empty() {
        return (None, parsed.diags, Vec::new());
    }
    let mut program = parsed.program;
    if let Some(p) = program.as_mut() {
        crate::mutability::mark_assigned_mutable(p);
    }
    (program, parsed.diags, parsed.comments)
}

/// Every token and comment of `src`, classed. What the lexer could not read is left out, as are the
/// `#` lines the parser refuses.
pub(crate) fn classify(src: &str) -> Classified {
    let (tokens, comments, _diags) = lexer::lex(src);
    let mut out: Classified = tokens.iter().filter_map(|t| class_of(t.kind).map(|c| (t.span, c))).collect();
    out.extend(comments.into_iter().map(|span| (span, TokenClass::Comment)));
    out.sort_by_key(|(s, _)| s.start);
    out
}

fn class_of(kind: Tok) -> Option<TokenClass> {
    Some(match kind {
        Tok::Nat(_) => TokenClass::Nat,
        Tok::Ident => TokenClass::Ident,
        Tok::True | Tok::False => TokenClass::Bool,
        Tok::If
        | Tok::Else
        | Tok::While
        | Tok::For
        | Tok::Return
        | Tok::Break
        | Tok::Continue
        | Tok::Switch
        | Tok::Case
        | Tok::Default
        | Tok::Do
        | Tok::Struct
        | Tok::Enum
        | Tok::Typedef
        | Tok::NatTy
        | Tok::IntTy
        | Tok::CharTy
        | Tok::BoolTy
        | Tok::ListTy
        | Tok::Void
        | Tok::Reserved => TokenClass::Keyword,
        Tok::Plus
        | Tok::Minus
        | Tok::Star
        | Tok::Slash
        | Tok::Percent
        | Tok::EqEq
        | Tok::Ne
        | Tok::Lt
        | Tok::Le
        | Tok::Gt
        | Tok::Ge
        | Tok::AndAnd
        | Tok::OrOr
        | Tok::Bang
        | Tok::Assign
        | Tok::OpAssign(_)
        | Tok::PlusPlus
        | Tok::MinusMinus
        | Tok::Amp
        | Tok::Bitwise
        | Tok::Question
        | Tok::Arrow => TokenClass::Operator,
        Tok::LParen
        | Tok::RParen
        | Tok::LBrace
        | Tok::RBrace
        | Tok::LBracket
        | Tok::RBracket
        | Tok::Comma
        | Tok::Semi
        | Tok::Dot
        | Tok::Colon => TokenClass::Punct,
        Tok::Str | Tok::Char => TokenClass::Str,
        Tok::Directive | Tok::Eof => return None,
    })
}

/// `ty` as C writes it, each variable `names` holds as its name.
///
/// Iterative, as `ty::show` is: a type read from a header can nest past any recursion budget.
pub(crate) fn type_text(ty: &Ty, names: &HashMap<u32, String>) -> String {
    #[derive(Clone, Copy)]
    enum Part<'a> {
        Ty(&'a Ty),
        Text(&'static str),
    }
    let mut out = String::new();
    let mut todo = vec![Part::Ty(ty)];
    while let Some(part) = todo.pop() {
        match part {
            Part::Text(t) => out.push_str(t),
            Part::Ty(Ty::Nat) => out.push_str("nat"),
            Part::Ty(Ty::Int) => out.push_str("int"),
            Part::Ty(Ty::Bool) => out.push_str("bool"),
            Part::Ty(Ty::Unit) => out.push_str("void"),
            Part::Ty(Ty::Var(v)) => match names.get(v) {
                Some(name) => out.push_str(name),
                None => {
                    let _ = write!(out, "t{v}");
                }
            },
            Part::Ty(Ty::List(e)) => todo.extend([Part::Text(">"), Part::Ty(e), Part::Text("list<")]),
            // C writes a function's result first, `nat(nat, bool)`; a result that is itself a function
            // has no plain C form, so that type is written as redextape writes it.
            Part::Ty(f @ Ty::Fun(_, r)) if matches!(**r, Ty::Fun(..)) => {
                out.push_str(&crate::ty::show_named(f, names));
            }
            Part::Ty(Ty::Fun(ps, r)) => {
                todo.push(Part::Text(")"));
                push_list(&mut todo, ps, Part::Ty, Part::Text(", "));
                todo.extend([Part::Text("("), Part::Ty(r)]);
            }
            Part::Ty(Ty::WithDefs(_, root)) => todo.push(Part::Ty(root)),
            // The only named types C declares are structs, which take no parameters.
            Part::Ty(Ty::Named(name, args)) if args.is_empty() => {
                out.push_str("struct ");
                out.push_str(name);
            }
            Part::Ty(t @ (Ty::Char | Ty::String | Ty::Named(..) | Ty::Tuple(..))) => {
                out.push_str(&crate::ty::show_named(t, names));
            }
        }
    }
    out
}

/// Push `items` onto a last-first `todo`, `sep` between each two, so they pop in order.
fn push_list<'a, T, P>(todo: &mut Vec<P>, items: &'a [T], part: impl Fn(&'a T) -> P, sep: P)
where
    P: Copy,
{
    for (i, item) in items.iter().enumerate().rev() {
        todo.push(part(item));
        if i > 0 {
            todo.push(sep);
        }
    }
}

/// Each `enum` tag `program` declares: a written type naming one is `enum kind`, any other tag `struct`.
pub(crate) fn enum_tags(program: &Program) -> HashSet<String> {
    program
        .block
        .stmts
        .iter()
        .filter_map(|s| match s {
            Stmt::IntConsts { name: Some((name, _)), .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// Whether `stmt` is an untagged `struct` or `enum` a `typedef` names: its name follows its body.
pub(crate) fn untagged(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::RecordType { name_span, fields, .. } => fields.first().is_some_and(|f| f.span.start < name_span.start),
        Stmt::IntConsts { name: Some((_, name_span)), items, .. } => {
            items.first().is_some_and(|i| i.name_span.start < name_span.start)
        }
        _ => false,
    }
}

/// A written type, as the source spelled it, a tag in `enums` as an `enum`'s. Recursive: a written
/// type's nesting is bounded by the parser's `MAX_PARSE_DEPTH`.
pub(crate) fn type_expr(out: &mut String, ty: &TypeExpr, enums: &HashSet<String>) {
    match &ty.kind {
        TypeExprKind::Named { name, name_span, args } => match (name.as_str(), args.as_slice()) {
            ("Nat", []) => out.push_str("nat"),
            ("Int", []) => out.push_str("int"),
            ("char", []) => out.push_str("char"),
            ("Bool", []) => out.push_str("bool"),
            ("List", [item]) => {
                out.push_str("list<");
                type_expr(out, item, enums);
                out.push('>');
            }
            // A name written with no `struct` or `enum` before it is a typedef's, also one that is its tag's.
            _ if ty.span.start == name_span.start => out.push_str(name),
            _ => {
                out.push_str(if enums.contains(name) { "enum " } else { "struct " });
                out.push_str(name);
            }
        },
        // rxC spells none of these. Its lowering gives `Infer` where the parser refused a type, and never the others.
        TypeExprKind::Infer | TypeExprKind::Refused { .. } | TypeExprKind::Tuple(_) | TypeExprKind::Fun { .. } => {
            out.push('?');
        }
    }
}

/// A function's head as its declaration writes it: `nat fact(nat n)`.
pub(crate) fn fn_head(name: &str, params: &[Param], ret: Option<&TypeExpr>, enums: &HashSet<String>) -> String {
    let mut out = String::new();
    match ret {
        Some(ret) => type_expr(&mut out, ret, enums),
        None => out.push('?'),
    }
    out.push(' ');
    out.push_str(name);
    out.push('(');
    for (i, p) in params.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        if let Some(ty) = &p.ty {
            type_expr(&mut out, ty, enums);
            out.push(' ');
        }
        out.push_str(&p.name);
    }
    out.push(')');
    out
}

/// A struct member named `name` with the type its declaration writes, without the `;`: `enum kind kind`,
/// `nat w`.
pub(crate) fn member(name: &str, ty: Option<&TypeExpr>, enums: &HashSet<String>) -> String {
    let mut out = String::new();
    if let Some(ty) = ty {
        type_expr(&mut out, ty, enums);
        out.push(' ');
    }
    out.push_str(name);
    out
}

/// A builtin's signature as C declares one: `t0 head(list<t0>)`, or `list<t0> nil` for a value.
pub(crate) fn builtin_head(name: &str, ty: &Ty) -> String {
    let none = HashMap::new();
    match ty {
        Ty::Fun(ps, r) => {
            let params: Vec<String> = ps.iter().map(|p| type_text(p, &none)).collect();
            format!("{} {name}({})", type_text(r, &none), params.join(", "))
        }
        other => format!("{} {name}", type_text(other, &none)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &str) -> Result<crate::value::Value, Vec<String>> {
        crate::run_in(crate::language::Language::C, src).map_err(|e| match e {
            crate::RunError::Static(ds) => ds.into_iter().map(|d| d.message).collect(),
            crate::RunError::Runtime(e) => vec![e.message],
        })
    }

    /// The step runs after the body and after `continue`.
    #[test]
    fn a_step_loop_steps_after_its_body_and_after_continue() {
        let continuing =
            "nat main() { nat s = 0; for (nat i = 0; i < 6; i++) { if (i == 2) continue; s += i; } return s; }";
        assert_eq!(run(continuing), Ok(crate::value::Value::Nat(13)));
    }

    /// The loop's own declaration is gone once it ends: the checker refuses a later use before anything
    /// runs, and an outer declaration it shadowed is the one read after the loop.
    #[test]
    fn a_step_loop_scopes_its_declaration_to_the_loop() {
        let leaked = "nat main() { for (nat i = 0; i < 1; i++) {} return i; }";
        let Err(crate::RunError::Static(ds)) = crate::run_in(crate::language::Language::C, leaked) else {
            panic!("`{leaked}` must be refused before it runs")
        };
        assert_eq!(ds.into_iter().map(|d| d.message).collect::<Vec<_>>(), ["unbound variable `i`"]);
        let shadowed = "nat main() { nat i = 5; for (nat i = 0; i < 1; i++) {} return i; }";
        assert_eq!(run(shadowed), Ok(crate::value::Value::Nat(5)));
    }

    /// `break` and `return` leave without the step: one that ran would add one, or divide by zero.
    #[test]
    fn break_and_return_skip_the_step() {
        for src in [
            "nat main() { nat n = 1; for (; true; n++) break; return n; }",
            "nat main() { nat n = 1; for (; true; n /= 0) return n; return n; }",
        ] {
            assert_eq!(run(src), Ok(crate::value::Value::Nat(1)), "{src}");
        }
    }

    #[test]
    fn types_are_spelled_as_c_declares_them() {
        let none = HashMap::new();
        let list = |t| Ty::List(Box::new(t));
        for (ty, text) in [
            (Ty::Nat, "nat"),
            (Ty::Int, "int"),
            (Ty::Bool, "bool"),
            (Ty::Unit, "void"),
            (list(list(Ty::Nat)), "list<list<nat>>"),
            (Ty::Fun(vec![Ty::Nat, Ty::Bool], Box::new(Ty::Nat)), "nat(nat, bool)"),
            (Ty::Fun(vec![], Box::new(list(Ty::Var(0)))), "list<t0>()"),
            // No C form: redextape's.
            (Ty::Tuple(vec![Ty::Nat, list(Ty::Bool)]), "(Nat, List<Bool>)"),
            (Ty::String, "String"),
            (Ty::Fun(vec![Ty::Nat], Box::new(Ty::Fun(vec![], Box::new(Ty::Nat)))), "(Nat) -> () -> Nat"),
        ] {
            assert_eq!(type_text(&ty, &none), text);
        }
        let names = HashMap::from([(3, "T".to_string())]);
        assert_eq!(type_text(&list(Ty::Var(3)), &names), "list<T>");
        let tuple = Ty::Tuple(vec![Ty::Named("Box".to_string(), vec![list(Ty::Var(3))]), Ty::Var(4)]);
        assert_eq!(type_text(&tuple, &names), "(Box<List<T>>, t4)");
    }

    #[test]
    fn builtin_heads_are_declarations() {
        let env = crate::prelude::type_env();
        let ty = |n: &str| env.iter().find(|(name, _)| name == n).map(|(_, s)| s.ty.clone()).unwrap();
        assert_eq!(builtin_head("head", &ty("head")), "t0 head(list<t0>)");
        assert_eq!(builtin_head("is_empty", &ty("is_empty")), "bool is_empty(list<t0>)");
        assert_eq!(builtin_head("cons", &ty("cons")), "list<t0> cons(t0, list<t0>)");
        assert_eq!(builtin_head("nil", &ty("nil")), "list<t0> nil");
    }
}
