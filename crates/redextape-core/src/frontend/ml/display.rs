//! How a program written in `.rxml` reads its types, values and missing patterns back: `nat list`,
//! `[4; 3; 2; 1]`, `_ :: _ :: _`. Type variables are `'a`, `'b`, … in the order a message names them,
//! so one message's two types share their names.

use std::collections::HashMap;

use crate::ast::{Param, TypeExpr, TypeExprKind, TypeParam, Variant};
use crate::escape::write_code_with;
use crate::pattern::{Ctor, Pat};
use crate::ty::Ty;
use crate::value::{RecordStyle, Spelling};

/// Values as OCaml's toplevel prints them: `[1; 2]`, `Rect (2, 5)`, `{ x = 1; y = 2 }` and an opaque `<fun>`. NUL is
/// `\u{0}`, as rxML has no `\0` escape.
pub(crate) const VALUES: Spelling = Spelling {
    list: ['[', ']'],
    list_separator: "; ",
    function: "<fun>",
    record: RecordStyle::Brace,
    applied: true,
    nul: NUL,
};

/// NUL in an rxML literal.
const NUL: &str = "\\u{0}";

/// Each of `tys`, with one naming of variables across all of them. A variable in `rigid` keeps its
/// name; the others take `'a`, `'b`, … as they first appear.
pub(crate) fn types_text(tys: &[&Ty], rigid: &HashMap<u32, String>) -> Vec<String> {
    let mut names: HashMap<u32, String> = rigid.iter().map(|(v, name)| (*v, quoted(name))).collect();
    let mut next = 0usize;
    let mut texts: Vec<_> = tys.iter().map(|ty| write_type(ty, &mut names, &mut next)).collect();
    // ML permits a declaration named `unit`, which no rxML program can write but which the shared
    // checker can still name.
    if let ([a, b], [left, right]) = (tys, texts.as_mut_slice())
        && left == right
    {
        match (crate::ty::peel(a).0, crate::ty::peel(b).0) {
            (Ty::Named(..), Ty::Unit) => right.insert_str(0, "built-in "),
            (Ty::Unit, Ty::Named(..)) => left.insert_str(0, "built-in "),
            _ => {}
        }
    }
    texts
}

/// A rigid variable's shared name as ML writes it: `A` is `'a`. Inference's `{integer}` constraint keeps its braces.
fn quoted(name: &str) -> String {
    if name.starts_with('\'') || name == "{integer}" {
        return name.to_string();
    }
    let mut chars = name.chars();
    chars.next().map_or_default(|c| format!("'{}{}", c.to_ascii_lowercase(), chars.as_str()))
}

/// The `n`th generated variable name: `'a` to `'z`, then `'a1`, `'b1`, ….
fn var_name(n: usize) -> String {
    let letter = char::from(b'a' + u8::try_from(n % 26).unwrap_or(0));
    match n / 26 {
        0 => format!("'{letter}"),
        round => format!("'{letter}{round}"),
    }
}

/// How tightly a type binds: an operand looser than its place needs parentheses.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Level {
    Arrow,
    Tuple,
    Postfix,
}

fn level(ty: &Ty) -> Level {
    match crate::ty::peel(ty).0 {
        Ty::Fun(..) => Level::Arrow,
        Ty::Tuple(_) => Level::Tuple,
        _ => Level::Postfix,
    }
}

/// One step of the iterative walk: types nest as deep as a program allows, so no recursion.
enum Part<'a> {
    Ty(&'a Ty, Level),
    Text(&'static str),
    Name(&'a str),
}

fn write_type(ty: &Ty, names: &mut HashMap<u32, String>, next: &mut usize) -> String {
    let mut out = String::new();
    let mut todo = vec![Part::Ty(ty, Level::Arrow)];
    while let Some(part) = todo.pop() {
        let (ty, at) = match part {
            Part::Text(text) | Part::Name(text) => {
                out.push_str(text);
                continue;
            }
            Part::Ty(ty, at) => (ty, at),
        };
        if level(ty) < at {
            out.push('(');
            todo.push(Part::Text(")"));
        }
        match ty {
            Ty::WithDefs(_, root) => todo.push(Part::Ty(root, Level::Arrow)),
            // `shape`, `nat option`, `(nat, bool) either`: arguments before the name, as OCaml writes them.
            Ty::Named(name, args) => match args.as_slice() {
                [] => out.push_str(name),
                [arg] => todo.extend([Part::Name(name), Part::Text(" "), Part::Ty(arg, Level::Postfix)]),
                args => {
                    todo.extend([Part::Name(name), Part::Text(") ")]);
                    for (i, arg) in args.iter().enumerate().rev() {
                        todo.push(Part::Ty(arg, Level::Arrow));
                        if i > 0 {
                            todo.push(Part::Text(", "));
                        }
                    }
                    out.push('(');
                }
            },
            Ty::Nat => out.push_str("nat"),
            Ty::Int => out.push_str("int"),
            Ty::Bool => out.push_str("bool"),
            Ty::Unit => out.push_str("unit"),
            Ty::Char => out.push_str("char"),
            Ty::String => out.push_str("string"),
            Ty::Var(v) => {
                if !names.contains_key(v) {
                    // A generated name skips any a rigid variable already has.
                    let mut name = var_name(*next);
                    while names.values().any(|n| *n == name) {
                        *next += 1;
                        name = var_name(*next);
                    }
                    *next += 1;
                    names.insert(*v, name);
                }
                out.push_str(&names[v]);
            }
            Ty::List(elem) => {
                todo.extend([Part::Text(" list"), Part::Ty(elem, Level::Postfix)]);
            }
            Ty::Tuple(parts) => {
                for (i, p) in parts.iter().enumerate().rev() {
                    todo.push(Part::Ty(p, Level::Postfix));
                    if i > 0 {
                        todo.push(Part::Text(" * "));
                    }
                }
            }
            Ty::Fun(params, ret) => {
                todo.push(Part::Ty(ret, Level::Arrow));
                if params.is_empty() {
                    todo.push(Part::Text("unit -> "));
                }
                for p in params.iter().rev() {
                    todo.extend([Part::Text(" -> "), Part::Ty(p, Level::Tuple)]);
                }
            }
        }
    }
    out
}

/// A missing pattern: a list that ends is `[a; b]`, one that goes on is `a :: b :: _`.
pub(crate) fn pattern_text(p: &Pat) -> String {
    let mut out = String::new();
    write_pattern(&mut out, p, false);
    out
}

/// `tight` is true where a `::` chain or alternatives need parentheses: a `::` head or a tuple part.
fn write_pattern(out: &mut String, p: &Pat, tight: bool) {
    match p {
        Pat::Wild => out.push('_'),
        Pat::Or(alternatives) => {
            if tight {
                out.push('(');
            }
            for (i, alt) in alternatives.iter().enumerate() {
                if i > 0 {
                    out.push_str(" | ");
                }
                write_pattern(out, alt, true);
            }
            if tight {
                out.push(')');
            }
        }
        Pat::Ctor(Ctor::Nil | Ctor::Cons, _) => write_list(out, p, tight),
        Pat::Ctor(Ctor::Tuple(_), fields) => {
            out.push('(');
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_pattern(out, f, false);
            }
            out.push(')');
        }
        // `None`, `Some x`, `Rect (w, h)`: a single field that is itself an application, a `::` chain
        // or alternatives takes parentheses, `Some (Some x)`.
        Pat::Ctor(Ctor::Variant(sum, i), fields) => {
            out.push_str(&sum.variants[*i].0);
            match fields.as_slice() {
                [] => {}
                [field] => {
                    out.push(' ');
                    let wrap = match field {
                        Pat::Ctor(Ctor::Variant(..), inner) => !inner.is_empty(),
                        Pat::Ctor(Ctor::Cons, _) => !closed_list(field),
                        Pat::Ctor(Ctor::Num(n), _) => *n < 0,
                        Pat::Or(_) => true,
                        _ => false,
                    };
                    if wrap {
                        out.push('(');
                    }
                    write_pattern(out, field, false);
                    if wrap {
                        out.push(')');
                    }
                }
                fields => {
                    out.push_str(" (");
                    for (i, f) in fields.iter().enumerate() {
                        if i > 0 {
                            out.push_str(", ");
                        }
                        write_pattern(out, f, false);
                    }
                    out.push(')');
                }
            }
        }
        Pat::Ctor(Ctor::Char(c), _) => {
            out.push('\'');
            write_code_with(out, u64::from(*c), '\'', NUL);
            out.push('\'');
        }
        Pat::Ctor(Ctor::Str(s), _) => {
            out.push('"');
            for c in s.chars() {
                write_code_with(out, u64::from(c), '"', NUL);
            }
            out.push('"');
        }
        other @ Pat::Ctor(Ctor::Num(_) | Ctor::Range(_) | Ctor::Bool(_), _) => {
            out.push_str(&crate::pattern::show(other));
        }
        // Every field in declaration order, `{ x = 1; y = _ }`.
        Pat::Ctor(Ctor::Record(rec), fields) => {
            out.push('{');
            for (i, (name, f)) in rec.fields.iter().zip(fields).enumerate() {
                out.push_str(if i > 0 { "; " } else { " " });
                out.push_str(name);
                out.push_str(" = ");
                write_pattern(out, f, false);
            }
            out.push_str(if fields.is_empty() { "}" } else { " }" });
        }
    }
}

/// Whether a `::` chain ends in `[]`, and so prints as a bracketed list.
fn closed_list(mut p: &Pat) -> bool {
    while let Pat::Ctor(Ctor::Cons, fields) = p
        && let [_, rest] = fields.as_slice()
    {
        p = rest;
    }
    matches!(p, Pat::Ctor(Ctor::Nil, _))
}

fn write_list(out: &mut String, p: &Pat, tight: bool) {
    let mut heads = Vec::new();
    let mut end = p;
    while let Pat::Ctor(Ctor::Cons, fields) = end
        && let [head, rest] = fields.as_slice()
    {
        heads.push(head);
        end = rest;
    }
    if matches!(end, Pat::Ctor(Ctor::Nil, _)) {
        out.push('[');
        for (i, h) in heads.iter().enumerate() {
            if i > 0 {
                out.push_str("; ");
            }
            write_pattern(out, h, false);
        }
        out.push(']');
        return;
    }
    if tight {
        out.push('(');
    }
    for h in heads {
        write_pattern(out, h, true);
        out.push_str(" :: ");
    }
    write_pattern(out, end, true);
    if tight {
        out.push(')');
    }
}

/// A declared type as ML writes it, `'a option` or `(nat, bool) either`: `params`' shared names are
/// its type variables.
pub(crate) fn type_head(name: &str, params: &[TypeParam]) -> String {
    let quoted: Vec<String> = params.iter().map(|p| quoted(&p.name)).collect();
    match quoted.as_slice() {
        [] => name.to_string(),
        [one] => format!("{one} {name}"),
        many => format!("({}) {name}", many.join(", ")),
    }
}

/// A constructor as its declaration writes it, `Square of nat` or `Rect of nat * nat`, so it reads back
/// as the same declaration: a function field among several, and a tuple field, take parentheses.
pub(crate) fn constructor_text(v: &Variant, params: &[TypeParam]) -> String {
    let mut out = v.name.clone();
    for (i, f) in v.fields.iter().enumerate() {
        out.push_str(if i == 0 { " of " } else { " * " });
        let arrow = match f.written().kind {
            TypeExprKind::Fun { .. } => v.fields.len() > 1,
            TypeExprKind::Tuple(_) => true,
            TypeExprKind::Named { .. } | TypeExprKind::Infer | TypeExprKind::Refused { .. } => false,
        };
        if arrow {
            out.push('(');
        }
        write_type_expr(&mut out, f, params, false);
        if arrow {
            out.push(')');
        }
    }
    out
}

/// A record field as its declaration writes it, `value : 'a`.
pub(crate) fn field_text(field: &Param, params: &[TypeParam]) -> String {
    let mut out = format!("{} : ", field.name);
    if let Some(ty) = &field.ty {
        write_type_expr(&mut out, ty, params, false);
    }
    out
}

/// An abbreviation's declaration as written, refused or not: `type pair = int * int`, and the parameters
/// of `type 'a pair = 'a * 'a`.
pub(crate) fn abbreviation_text(name: &str, target: &TypeExpr) -> String {
    let params = if let TypeExprKind::Refused { params, .. } = &target.kind { params.as_slice() } else { &[] };
    let mut out = format!("type {} = ", type_head(name, params));
    write_type_expr(&mut out, target, params, false);
    out
}

/// A written type in ML's spelling. `wrap_arrow` preserves grouping where a bare arrow would bind
/// differently. A written type nests no deeper than the parser's limit.
fn write_type_expr(out: &mut String, t: &TypeExpr, params: &[TypeParam], wrap_arrow: bool) {
    match &t.kind {
        TypeExprKind::Infer => out.push('_'),
        TypeExprKind::Refused { written, .. } => write_type_expr(out, written, params, wrap_arrow),
        TypeExprKind::Named { name, args, .. } => {
            match args.as_slice() {
                [] => {}
                [arg] => {
                    let tuple = matches!(arg.kind, TypeExprKind::Tuple(_));
                    if tuple {
                        out.push('(');
                    }
                    write_type_expr(out, arg, params, true);
                    if tuple {
                        out.push(')');
                    }
                    out.push(' ');
                }
                args => {
                    out.push('(');
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            out.push_str(", ");
                        }
                        write_type_expr(out, a, params, false);
                    }
                    out.push_str(") ");
                }
            }
            match name.as_str() {
                _ if params.iter().any(|p| p.name == *name) => out.push_str(&quoted(name)),
                "Nat" => out.push_str("nat"),
                "Int" => out.push_str("int"),
                "Bool" => out.push_str("bool"),
                "List" => out.push_str("list"),
                "Char" => out.push_str("char"),
                "String" => out.push_str("string"),
                other => out.push_str(other),
            }
        }
        // A part that is itself a tuple keeps its parentheses, as `(a * b) * c` is not `a * b * c`.
        TypeExprKind::Tuple(parts) => {
            for (i, p) in parts.iter().enumerate() {
                if i > 0 {
                    out.push_str(" * ");
                }
                let tuple = matches!(p.kind, TypeExprKind::Tuple(_));
                if tuple {
                    out.push('(');
                }
                write_type_expr(out, p, params, true);
                if tuple {
                    out.push(')');
                }
            }
        }
        TypeExprKind::Fun { params: inputs, ret } => {
            if wrap_arrow {
                out.push('(');
            }
            for p in inputs {
                write_type_expr(out, p, params, true);
                out.push_str(" -> ");
            }
            // Only a parenthesized arrow starts before its first input.
            let grouped = matches!(&ret.kind, TypeExprKind::Fun { params, .. }
                if params.first().is_some_and(|p| ret.span.start < p.span.start));
            write_type_expr(out, ret, params, grouped);
            if wrap_arrow {
                out.push(')');
            }
        }
    }
}
