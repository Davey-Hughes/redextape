//! How a program written in `.rxml` reads its types, values and missing patterns back: `nat list`,
//! `[4; 3; 2; 1]`, `_ :: _ :: _`. Type variables are `'a`, `'b`, … in the order a message names them,
//! so one message's two types share their names.

use std::collections::HashMap;

use crate::pattern::{Ctor, Pat};
use crate::ty::Ty;
use crate::value::Spelling;

/// Values as OCaml's toplevel prints them: `[1; 2]` and an opaque `<fun>`.
pub(crate) const VALUES: Spelling =
    Spelling { list: ['[', ']'], list_separator: "; ", function: "<fun>", designated: false };

/// Each of `tys`, with one naming of variables across all of them. A variable in `rigid` keeps its
/// name; the others take `'a`, `'b`, … as they first appear.
pub(crate) fn types_text(tys: &[&Ty], rigid: &HashMap<u32, String>) -> Vec<String> {
    let mut names = rigid.clone();
    let mut next = 0usize;
    tys.iter().map(|ty| write_type(ty, &mut names, &mut next)).collect()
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
}

fn write_type(ty: &Ty, names: &mut HashMap<u32, String>, next: &mut usize) -> String {
    let mut out = String::new();
    let mut todo = vec![Part::Ty(ty, Level::Arrow)];
    while let Some(part) = todo.pop() {
        let (ty, at) = match part {
            Part::Text(text) => {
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
            Ty::Named(..) => out.push_str(&crate::ty::show_named(ty, names)),
            Ty::Nat => out.push_str("nat"),
            Ty::Bool => out.push_str("bool"),
            Ty::Unit => out.push_str("unit"),
            Ty::Char => out.push_str("char"),
            Ty::String => out.push_str("string"),
            Ty::Var(v) => {
                let name = names.entry(*v).or_insert_with(|| {
                    let name = var_name(*next);
                    *next += 1;
                    name
                });
                out.push_str(name);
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
        other @ Pat::Ctor(..) => out.push_str(&crate::pattern::show(other)),
    }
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
