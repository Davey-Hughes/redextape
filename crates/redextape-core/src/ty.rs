//! The type language: monomorphic types `Ty` and polymorphic `Scheme`s (`forall vars. ty`).
//! `Unit` is internal — it types `while`/assignment/tail-less blocks and is never written by the
//! user.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use crate::analysis::{Classified, TokenClass, push_span};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Ty {
    Nat,
    Int,
    Bool,
    Unit,
    List(Box<Ty>),
    Fun(Vec<Ty>, Box<Ty>),
    /// A type variable. It names no shape, so a value printed at one prints untyped: `&Ty::Var(0)` is how
    /// a caller asks `value::format_value_capped` for the untyped print.
    Var(u32),
    /// A Unicode code point: a `Nat` at run time, so only the printer reads the difference.
    Char,
    /// A string: a `List<Char>` at run time, so only the printer reads the difference.
    String,
    /// Two or more parts, shown `(Nat, List<Nat>)`. Stored as the cons list of its parts, so only
    /// the typed decoders and the value printer tell it from a list.
    Tuple(Vec<Ty>),
    /// A declared type by name, with its type arguments: `Tree`, `Option<Nat>`. Unified by name, then
    /// argument by argument; inference never looks inside the definition. A value of a sum type is
    /// `$cons(tag, fields)` and one of a record type the cons list of its fields, so only the typed
    /// decoders and the value printer read the definition, which they find in the root's `WithDefs`.
    Named(String, Vec<Ty>),
    /// A result type with the definitions its `Named` parts reach, transitively: what
    /// `typeck::result_type` hands a decoder, a printer or a header writer, built by `with_defs`. Only
    /// ever at the root, and never inside inference. A type that names no definition has no wrapper.
    WithDefs(Box<TyDefs>, Box<Ty>),
}

/// The declared types a result reaches, by name: `Ty::WithDefs`'s table. Name order is the order a
/// header writes them in.
pub type TyDefs = BTreeMap<String, TyDef>;

/// One declared type: its parameter names, in order, and its body. Parameter `i` is `Ty::Var(i)` in
/// the body's field types, and no other variable appears there.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TyDef {
    pub params: Vec<String>,
    pub kind: TyDefKind,
}

/// A declared type's body, in declaration order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TyDefKind {
    /// An `enum`: each variant's name and field types. Variant `k` is tagged `k`.
    Sum(Vec<(String, Vec<Ty>)>),
    /// A `struct`: each field's name and type.
    Record(Vec<(String, Ty)>),
}

impl TyDef {
    /// Every field type of the body, in declaration order.
    pub fn field_types(&self) -> impl Iterator<Item = &Ty> {
        let (sum, record) = match &self.kind {
            TyDefKind::Sum(vs) => (Some(vs.iter().flat_map(|(_, fs)| fs.iter())), None),
            TyDefKind::Record(fs) => (None, Some(fs.iter().map(|(_, t)| t))),
        };
        sum.into_iter().flatten().chain(record.into_iter().flatten())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scheme {
    pub vars: Vec<u32>,
    pub ty: Ty,
}

impl Scheme {
    /// A monomorphic scheme (no quantified variables).
    #[must_use]
    pub fn mono(ty: Ty) -> Self {
        Scheme { vars: Vec::new(), ty }
    }
}

/// The deepest nesting `parse_ty` will build, as `depth` counts it: each `List<…>`, each function
/// type and each tuple is one level, a function's parameters and result and a tuple's parts one level
/// inside it.
///
/// This is a TOTALITY guard on untrusted input, not a language limit. The parse below is iterative,
/// so parsing itself cannot overflow — but `Ty::List` and `Ty::Fun` hold their parts on the heap, so
/// a 100,000-deep type overflows the stack in its recursive `Drop` on the way out of the function that
/// built it. Nothing the typechecker infers from real source comes close to 64.
pub const MAX_TY_DEPTH: usize = 64;

/// How deep `ty` nests, as `MAX_TY_DEPTH` counts: `Nat`, `Int`, `Bool`, `Unit`, `Char`, `String`, a variable and a name
/// without arguments are 0, and a `List<…>`, a function type, a tuple or a name's arguments one more than its
/// deepest part. Iterative, as `parse_ty` is.
#[must_use]
pub fn depth(ty: &Ty) -> usize {
    let (mut deepest, mut todo) = (0, vec![(ty, 0usize)]);
    while let Some((t, d)) = todo.pop() {
        deepest = deepest.max(d);
        match t {
            Ty::List(e) => todo.push((e, d + 1)),
            Ty::Fun(ps, r) => todo.extend(ps.iter().chain([&**r]).map(|p| (p, d + 1))),
            Ty::Tuple(ps) | Ty::Named(_, ps) => todo.extend(ps.iter().map(|p| (p, d + 1))),
            // The root at its own level and each definition's field types one level in, as a header
            // writes them on lines of their own.
            Ty::WithDefs(defs, root) => {
                todo.push((root, d));
                todo.extend(defs.values().flat_map(TyDef::field_types).map(|t| (t, d + 1)));
            }
            Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Var(_) | Ty::Char | Ty::String => {}
        }
    }
    deepest
}

/// Names types by structure, for the walks and memos keyed by the type a heap word is read at: equal types
/// get one id. Keyed by a node's address instead, a list held in two equal parts of a tuple is walked once
/// per part, and each level of nested tuples multiplies that by its part count.
///
/// Answers are cached by node address, so every type named must outlive the namer: a freed node's address
/// can come back as another type's, which would then get the freed type's id.
#[derive(Default)]
pub(crate) struct TyIds {
    /// `id`'s answers by node address.
    by_node: HashMap<usize, usize>,
    /// The ids handed out, by `(kind, Var number, name, part ids)`. The name is empty but for a `Named`.
    by_shape: HashMap<(u8, u32, String, Vec<usize>), usize>,
}

impl TyIds {
    /// `ty`'s id, equal for equal types. Iterative, as `depth` is, and each node is named once.
    pub(crate) fn id(&mut self, ty: &Ty) -> usize {
        fn parts(t: &Ty) -> Vec<&Ty> {
            match t {
                Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Var(_) | Ty::Char => Vec::new(),
                Ty::List(elem) => vec![elem.as_ref()],
                // Named as the `List<Char>` it is in a word, so a string and its `chars` share decodes.
                Ty::String => vec![&Ty::Char],
                Ty::Fun(params, result) => params.iter().chain(std::iter::once(result.as_ref())).collect(),
                Ty::Tuple(ps) | Ty::Named(_, ps) => ps.iter().collect(),
                // A walk peels the root before it names a type; named here by its root alone.
                Ty::WithDefs(_, root) => vec![root.as_ref()],
            }
        }
        let addr = |t: &Ty| std::ptr::from_ref(t) as usize;
        let mut todo = vec![(ty, false)];
        while let Some((t, ready)) = todo.pop() {
            if self.by_node.contains_key(&addr(t)) {
                continue;
            }
            if !ready {
                todo.push((t, true));
                todo.extend(parts(t).into_iter().map(|p| (p, false)));
                continue;
            }
            let (kind, var, name) = match t {
                Ty::Nat => (0, 0, ""),
                Ty::Bool => (1, 0, ""),
                Ty::Unit => (2, 0, ""),
                Ty::List(_) | Ty::String => (3, 0, ""),
                Ty::Fun(..) => (4, 0, ""),
                Ty::Var(n) => (5, *n, ""),
                Ty::Tuple(_) => (6, 0, ""),
                Ty::Char => (7, 0, ""),
                Ty::Named(name, _) => (8, 0, name.as_str()),
                Ty::WithDefs(..) => (9, 0, ""),
                Ty::Int => (10, 0, ""),
            };
            let shape = (kind, var, name.to_string(), parts(t).into_iter().map(|p| self.by_node[&addr(p)]).collect());
            let next = self.by_shape.len();
            let id = *self.by_shape.entry(shape).or_insert(next);
            self.by_node.insert(addr(t), id);
        }
        self.by_node[&addr(ty)]
    }
}

/// Render `ty` in the surface type syntax: `Nat`, `Bool`, `Unit`, `List<Nat>`, `(Nat) -> Bool`, `(Nat, Bool)`, `t0`.
///
/// Shared by `typeck`'s error messages and the TM text form's `result` directive, because a second
/// printer would be a second thing to keep in agreement. `parse_ty` is its partial inverse — partial
/// because a `Var` prints but does not parse back, nor does a type nested past `MAX_TY_DEPTH`.
///
/// ```
/// use redextape_core::ty::{Ty, show};
/// assert_eq!(show(&Ty::List(Box::new(Ty::Nat))), "List<Nat>");
/// ```
///
/// That example is also this tree's ONLY doctest, and it is load-bearing beyond documenting `show`.
/// The test runner is `cargo-nextest`, which does not run doctests at all — so `scripts/check-all.sh`
/// pairs every config with an explicit `cargo test --doc`. With no doctest anywhere, that paired run
/// would execute nothing and assert nothing, and a config added later with a bare `cargo nextest run`
/// would drop doctests with no failure to show for it. One real doctest makes the wiring OBSERVABLE:
/// the gate prints `1 passed` per config, so a dropped pairing shows up as a zero. Same
/// reasoning as the slow tier's `#[ignore]` marker rather than an env-var guard: `cargo test`
/// prints the ignored count.
#[must_use]
pub fn show(ty: &Ty) -> String {
    let mut out = String::new();
    show_mapped(&mut out, &mut Vec::new(), ty);
    out
}

/// Append `show(ty)` to `out`, pushing a span per part onto `spans`: `Ident` for each type name
/// (`Nat`, `Bool`, `Unit`, `Char`, `String`, `List`, a variable) and `Punct` for each `(` `)` `<` `>` `,` `->`.
///
/// The `result` directive's printers call this, so a header's type is classified a node per part, as
/// both grammars parse it, and `show` is this with the spans dropped, so the text cannot drift from
/// them. Iterative, as `parse_ty` and `depth` are.
pub(crate) fn show_mapped(out: &mut String, spans: &mut Classified, ty: &Ty) {
    show_parts(out, spans, ty, &HashMap::new());
}

/// `show(ty)`, except that a variable `names` holds prints as its name: a declared type parameter is
/// `T` in a message rather than `t5`. Only messages call this; a header never holds a named variable.
#[must_use]
pub(crate) fn show_named(ty: &Ty, names: &HashMap<u32, String>) -> String {
    let mut out = String::new();
    show_parts(&mut out, &mut Vec::new(), ty, names);
    out
}

/// `show_mapped`, with `names` for the variables that have one.
fn show_parts(out: &mut String, spans: &mut Classified, ty: &Ty, names: &HashMap<u32, String>) {
    use TokenClass::{Ident, Punct};
    /// What is left to write, last part first.
    enum Part<'a> {
        Ty(&'a Ty),
        Token(&'static str, TokenClass),
        Name(&'a str),
        Space,
    }
    let mut todo = vec![Part::Ty(ty)];
    while let Some(part) = todo.pop() {
        match part {
            Part::Token(text, class) => push_span(out, spans, text, class),
            Part::Name(name) => push_span(out, spans, name, Ident),
            Part::Space => out.push(' '),
            Part::Ty(Ty::Nat) => push_span(out, spans, "Nat", Ident),
            Part::Ty(Ty::Int) => push_span(out, spans, "Int", Ident),
            Part::Ty(Ty::Bool) => push_span(out, spans, "Bool", Ident),
            Part::Ty(Ty::Unit) => push_span(out, spans, "Unit", Ident),
            Part::Ty(Ty::Var(v)) => match names.get(v) {
                Some(name) => push_span(out, spans, name, Ident),
                None => push_span(out, spans, &format!("t{v}"), Ident),
            },
            Part::Ty(Ty::Char) => push_span(out, spans, "Char", Ident),
            Part::Ty(Ty::String) => push_span(out, spans, "String", Ident),
            Part::Ty(Ty::List(e)) => {
                todo.extend([
                    Part::Token(">", Punct),
                    Part::Ty(e),
                    Part::Token("<", Punct),
                    Part::Token("List", Ident),
                ]);
            }
            Part::Ty(Ty::Fun(ps, r)) => {
                todo.extend([Part::Ty(r), Part::Space, Part::Token("->", Punct), Part::Space, Part::Token(")", Punct)]);
                for (i, p) in ps.iter().enumerate().rev() {
                    todo.push(Part::Ty(p));
                    if i > 0 {
                        todo.extend([Part::Space, Part::Token(",", Punct)]);
                    }
                }
                todo.push(Part::Token("(", Punct));
            }
            Part::Ty(Ty::Tuple(ps)) => {
                todo.push(Part::Token(")", Punct));
                for (i, p) in ps.iter().enumerate().rev() {
                    todo.push(Part::Ty(p));
                    if i > 0 {
                        todo.extend([Part::Space, Part::Token(",", Punct)]);
                    }
                }
                todo.push(Part::Token("(", Punct));
            }
            Part::Ty(Ty::Named(name, args)) => {
                if !args.is_empty() {
                    todo.push(Part::Token(">", Punct));
                    for (i, a) in args.iter().enumerate().rev() {
                        todo.push(Part::Ty(a));
                        if i > 0 {
                            todo.extend([Part::Space, Part::Token(",", Punct)]);
                        }
                    }
                    todo.push(Part::Token("<", Punct));
                }
                todo.push(Part::Name(name));
            }
            // The definitions are written on lines of their own (`show_def_mapped`); the type is its root's.
            Part::Ty(Ty::WithDefs(_, root)) => todo.push(Part::Ty(root)),
        }
    }
}

/// `ty` with every free type variable written as `Nat`: what a `result` directive names for a program
/// whose type still has one — `[]` types as `List<t0>`, and `head([])` as `t0`.
///
/// **SOUND FOR A VALUE, BECAUSE A CLOSED VALUE HOLDS NOTHING OF A FREE VARIABLE'S TYPE.** `[]` has no
/// element and `[[]]` no element's element, so reading either as a list of `Nat` reads the same value;
/// and a program of bare type `t0` has no value to read at all (`head([])` faults). `Nat` is a
/// choice, not a finding — any value type would read the same — and it is the one `parse_ty` reads
/// back, so the header a writer builds from this is one its reader accepts.
///
/// **A `Fun` STAYS A `Fun`**, its variables grounded like any other, so `|x| x`'s `(t1) -> t1` is named
/// `(Nat) -> Nat`: a file's function result is read as the opaque `<fn>`, whatever its parts' types.
#[must_use]
///
/// **A DEFINITION'S PARAMETERS ARE NOT FREE**: a `WithDefs` keeps its definitions as they are, each
/// `Ty::Var(i)` there naming parameter `i`, and grounds only its root, whose `Named` arguments are grounded
/// as any other part is.
pub fn ground(ty: Ty) -> Ty {
    match ty {
        Ty::Var(_) => Ty::Nat,
        Ty::List(t) => Ty::List(Box::new(ground(*t))),
        Ty::Fun(ps, r) => Ty::Fun(ps.into_iter().map(ground).collect(), Box::new(ground(*r))),
        Ty::Tuple(ps) => Ty::Tuple(ps.into_iter().map(ground).collect()),
        Ty::Named(name, args) => Ty::Named(name, args.into_iter().map(ground).collect()),
        Ty::WithDefs(defs, root) => Ty::WithDefs(defs, Box::new(ground(*root))),
        other @ (Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String) => other,
    }
}

/// The element type of a type that is a list at run time: a `List<T>`'s `T`, and a `String`'s `Char`.
/// `None` for every other type. For a walk over cells, which follows a `String`'s spine as a list's.
#[must_use]
pub fn list_elem(ty: &Ty) -> Option<&Ty> {
    match ty {
        Ty::List(elem) => Some(elem),
        Ty::String => Some(&Ty::Char),
        _ => None,
    }
}

/// Parse a type in its `show` form, allowing ASCII whitespace between tokens. A name such as `t3`
/// denotes a named type; the header reader checks its declaration with `with_decls`.
///
/// A `(` opens a function's parameters when `->` follows its `)`, and a tuple of two or more parts
/// otherwise. A result runs to the next `,` `)` `>` or the end, so `(Nat) -> (Nat) -> Nat` returns a
/// function and every `show` output has one parse. ITERATIVE over an explicit stack (recursion would be
/// on untrusted nesting depth), and refused past `MAX_TY_DEPTH` so the built value's `Drop` is bounded.
#[must_use]
pub fn parse_ty(s: &str) -> Option<Ty> {
    parse_ty_in(s, &[])
}

/// `parse_ty`, reading each name in `params` as the definition parameter at its index, `Ty::Var(i)`: a declaration's
/// field types, where a parameter resolves and nowhere else.
pub(crate) fn parse_ty_in(s: &str, params: &[String]) -> Option<Ty> {
    let mut toks = Tokens { s: s.as_bytes(), at: 0 };
    let mut open: Vec<Open> = Vec::new();
    loop {
        let mut ty = match toks.next() {
            Tok::Nat => Ty::Nat,
            Tok::Int => Ty::Int,
            Tok::Bool => Ty::Bool,
            Tok::Unit => Ty::Unit,
            Tok::Char => Ty::Char,
            Tok::String => Ty::String,
            Tok::List => {
                toks.expect(Tok::Lt)?;
                push(&mut open, Open::List)?;
                continue;
            }
            Tok::Name(at, len) => {
                let name = &s[at..at + len];
                if let Some(i) = params.iter().position(|p| p == name) {
                    Ty::Var(u32::try_from(i).ok()?)
                } else if toks.peek() == Tok::Lt {
                    toks.next();
                    push(&mut open, Open::Named(name.to_string(), Vec::new()))?;
                    continue;
                } else {
                    Ty::Named(name.to_string(), Vec::new())
                }
            }
            Tok::LParen if toks.peek() == Tok::RParen => {
                toks.next();
                toks.expect(Tok::Arrow)?;
                push(&mut open, Open::Result(Vec::new()))?;
                continue;
            }
            Tok::LParen => {
                push(&mut open, Open::Params(Vec::new()))?;
                continue;
            }
            _ => return None,
        };
        // A finished type closes every level it completes, up to a parameter list that wants more.
        loop {
            match open.pop() {
                None => return (toks.next() == Tok::End).then_some(ty),
                Some(Open::List) => {
                    toks.expect(Tok::Gt)?;
                    ty = Ty::List(Box::new(ty));
                }
                Some(Open::Named(name, mut args)) => {
                    args.push(ty);
                    match toks.next() {
                        Tok::Comma => {
                            open.push(Open::Named(name, args));
                            break;
                        }
                        Tok::Gt => ty = Ty::Named(name, args),
                        _ => return None,
                    }
                }
                Some(Open::Params(mut ps)) => {
                    ps.push(ty);
                    match toks.next() {
                        Tok::Comma => open.push(Open::Params(ps)),
                        Tok::RParen if toks.peek() == Tok::Arrow => {
                            toks.next();
                            open.push(Open::Result(ps));
                        }
                        // No `->`: a tuple, complete, which closes the levels around it in turn.
                        Tok::RParen if ps.len() >= 2 => {
                            ty = Ty::Tuple(ps);
                            continue;
                        }
                        _ => return None,
                    }
                    break;
                }
                Some(Open::Result(ps)) => ty = Ty::Fun(ps, Box::new(ty)),
            }
        }
    }
}

/// What a `.tm` or `.rxm` header reader says of a `result` line `parse_ty` refuses: one text for both.
pub(crate) fn result_refusal(found: &str) -> String {
    format!(
        "`result` must name a type (Nat | Int | Bool | Unit | Char | String | List<T> | (T, ...) -> T | (T, T, ...) | Name<T, ...>) \
         nested at most {MAX_TY_DEPTH} deep, found `{found}`"
    )
}

/// A level `parse_ty` has opened and not closed: a `List<` awaiting its `>`, a name's `<` awaiting its next
/// argument, a parenthesised list (a function's parameters or a tuple's parts) awaiting its next part, or a
/// function's parameters awaiting its result.
enum Open {
    List,
    Named(String, Vec<Ty>),
    Params(Vec<Ty>),
    Result(Vec<Ty>),
}

/// Opens one more level, or `None` past `MAX_TY_DEPTH`, before anything deeper is built.
fn push(open: &mut Vec<Open>, level: Open) -> Option<()> {
    (open.len() < MAX_TY_DEPTH).then(|| open.push(level))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tok {
    Nat,
    Int,
    Bool,
    Unit,
    List,
    Lt,
    Gt,
    LParen,
    RParen,
    Comma,
    Arrow,
    End,
    Bad,
    Char,
    String,
    /// Any other identifier, by its byte offset and length.
    Name(usize, usize),
}

/// `parse_ty`'s tokens. `->` holds a `>`, which is why the reader tokenises rather than peeling
/// `List<`/`>` off the ends.
#[derive(Clone, Copy)]
struct Tokens<'a> {
    s: &'a [u8],
    at: usize,
}

impl Tokens<'_> {
    fn next(&mut self) -> Tok {
        while self.s.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        let rest = &self.s[self.at..];
        let (tok, len) = match rest {
            [] => (Tok::End, 0),
            [b'-', b'>', ..] => (Tok::Arrow, 2),
            [b'<', ..] => (Tok::Lt, 1),
            [b'>', ..] => (Tok::Gt, 1),
            [b'(', ..] => (Tok::LParen, 1),
            [b')', ..] => (Tok::RParen, 1),
            [b',', ..] => (Tok::Comma, 1),
            _ => {
                let len = rest.iter().take_while(|b| b.is_ascii_alphanumeric() || **b == b'_').count();
                let tok = match &rest[..len] {
                    b"Nat" => Tok::Nat,
                    b"Int" => Tok::Int,
                    b"Bool" => Tok::Bool,
                    b"Unit" => Tok::Unit,
                    b"List" => Tok::List,
                    b"Char" => Tok::Char,
                    b"String" => Tok::String,
                    // A bare `_` is the source language's wildcard, which names no type.
                    b"_" => Tok::Bad,
                    [first, ..] if first.is_ascii_alphabetic() || *first == b'_' => Tok::Name(self.at, len),
                    _ => Tok::Bad,
                };
                (tok, len)
            }
        };
        self.at += len;
        tok
    }

    fn peek(self) -> Tok {
        let mut ahead = self;
        ahead.next()
    }

    fn expect(&mut self, want: Tok) -> Option<()> {
        (self.next() == want).then_some(())
    }
}

/// The type names a header's `result` line and declarations reserve: every built-in type, `Unit` included, since a
/// header writes each by name. A declaration may name none of them.
pub const HEADER_TYPE_NAMES: [&str; 7] = ["Nat", "Int", "Bool", "Unit", "Char", "String", "List"];

/// Whether `s` is a name `parse_ty` reads as one: an identifier that is no built-in type.
fn is_type_name(s: &str) -> bool {
    let mut toks = Tokens { s: s.as_bytes(), at: 0 };
    matches!(toks.next(), Tok::Name(0, len) if len == s.len())
}

fn is_header_member_name(s: &str) -> bool {
    is_type_name(s) || HEADER_TYPE_NAMES.contains(&s)
}

/// The keyword a header line declaring `def` opens with: `enum` for a sum, `struct` for a record.
#[must_use]
pub fn def_keyword(def: &TyDef) -> &'static str {
    match def.kind {
        TyDefKind::Sum(_) => "enum",
        TyDefKind::Record(_) => "struct",
    }
}

/// Append the header line declaring `name` as `def`, `enum Tree { Leaf, Node(Tree, Nat, Tree) }` or
/// `struct P<T> { x: Nat, y: T }`, without its newline, pushing a span per token: the keyword `Keyword`, each name
/// (the type's, a parameter's, a variant's, a field's and every type name in a field type) `Ident`, and each
/// bracket, `,` and `:` `Punct`. `parse_def` is its inverse.
pub(crate) fn show_def_mapped(out: &mut String, spans: &mut Classified, name: &str, def: &TyDef) {
    use TokenClass::{Ident, Keyword, Punct};
    let names: HashMap<u32, String> =
        def.params.iter().enumerate().filter_map(|(i, p)| Some((u32::try_from(i).ok()?, p.clone()))).collect();
    push_span(out, spans, def_keyword(def), Keyword);
    out.push(' ');
    push_span(out, spans, name, Ident);
    if !def.params.is_empty() {
        push_span(out, spans, "<", Punct);
        for (i, p) in def.params.iter().enumerate() {
            if i > 0 {
                push_span(out, spans, ",", Punct);
                out.push(' ');
            }
            push_span(out, spans, p, Ident);
        }
        push_span(out, spans, ">", Punct);
    }
    out.push(' ');
    push_span(out, spans, "{", Punct);
    let comma = |out: &mut String, spans: &mut Classified, i: usize| {
        if i > 0 {
            push_span(out, spans, ",", Punct);
        }
        out.push(' ');
    };
    match &def.kind {
        TyDefKind::Sum(variants) => {
            for (i, (variant, fields)) in variants.iter().enumerate() {
                comma(out, spans, i);
                push_span(out, spans, variant, Ident);
                if !fields.is_empty() {
                    push_span(out, spans, "(", Punct);
                    for (j, f) in fields.iter().enumerate() {
                        if j > 0 {
                            push_span(out, spans, ",", Punct);
                            out.push(' ');
                        }
                        show_parts(out, spans, f, &names);
                    }
                    push_span(out, spans, ")", Punct);
                }
            }
        }
        TyDefKind::Record(fields) => {
            for (i, (field, ty)) in fields.iter().enumerate() {
                comma(out, spans, i);
                push_span(out, spans, field, Ident);
                push_span(out, spans, ":", Punct);
                out.push(' ');
                show_parts(out, spans, ty, &names);
            }
        }
    }
    if !matches!(&def.kind, TyDefKind::Record(fields) if fields.is_empty()) {
        out.push(' ');
    }
    push_span(out, spans, "}", Punct);
}

/// `show_def_mapped`'s text alone.
#[must_use]
pub fn show_def(name: &str, def: &TyDef) -> String {
    let mut out = String::new();
    show_def_mapped(&mut out, &mut Vec::new(), name, def);
    out
}

/// Parse a header's declaration line, `keyword` (`enum` or `struct`) and the `rest` after it, into its name and
/// definition. Whitespace between tokens is free and a trailing `,` in the body is allowed. A field type reads as
/// `parse_ty` reads a `result` (each within `MAX_TY_DEPTH`), with the declaration's own parameters as `Ty::Var`s.
/// Whether the names it uses are declared is `with_decls`'s question.
///
/// # Errors
///
/// What is wrong with the line, as a header reader reports it.
pub(crate) fn parse_def(keyword: &str, rest: &str) -> Result<(String, TyDef), String> {
    let shape = || {
        let form = if keyword == "enum" { "{ Variant, Variant(T, ...) }" } else { "{ field: T, ... }" };
        format!("expected `{keyword} Name<T, ...> {form}`, found `{keyword} {}`", rest.trim())
    };
    let rest = rest.trim();
    let name_len = rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
    let name = &rest[..name_len];
    if !is_type_name(name) {
        return Err(if HEADER_TYPE_NAMES.contains(&name) {
            format!("`{name}` is a built-in type and cannot be declared")
        } else {
            shape()
        });
    }
    let mut after = rest[name_len..].trim_start();
    let mut params: Vec<String> = Vec::new();
    if let Some(inner) = after.strip_prefix('<') {
        let close = inner.find('>').ok_or_else(shape)?;
        for p in inner[..close].split(',').map(str::trim) {
            if HEADER_TYPE_NAMES.contains(&p) {
                return Err(format!("`{p}` is a built-in type and cannot name a type parameter"));
            }
            if !is_type_name(p) {
                return Err(shape());
            }
            if params.iter().any(|q| q == p) {
                return Err(format!("`{p}` is declared twice in `{name}`'s parameters"));
            }
            params.push(p.to_string());
        }
        after = inner[close + 1..].trim_start();
    }
    let body = after.strip_prefix('{').and_then(|b| b.strip_suffix('}')).ok_or_else(shape)?;
    let mut items = split_top(body).ok_or_else(shape)?;
    if items.len() == 1 && items[0].trim().is_empty() {
        items.clear();
    }
    if items.last().is_some_and(|i| i.trim().is_empty()) && items.len() > 1 {
        items.pop(); // a trailing comma
    }
    let kind = if keyword == "enum" {
        let mut variants: Vec<(String, Vec<Ty>)> = Vec::new();
        for item in items {
            let item = item.trim();
            let len = item.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
            let (variant, fields) = (&item[..len], item[len..].trim());
            if !is_header_member_name(variant) {
                return Err(shape());
            }
            let fields = if fields.is_empty() {
                Vec::new()
            } else {
                let inner = fields.strip_prefix('(').and_then(|f| f.strip_suffix(')')).ok_or_else(shape)?;
                let parts = split_top(inner).ok_or_else(shape)?;
                parts.into_iter().map(|p| parse_ty_in(p, &params).ok_or_else(shape)).collect::<Result<Vec<_>, _>>()?
            };
            if variants.iter().any(|(v, _)| v == variant) {
                return Err(format!("`{variant}` is declared twice in `{name}`"));
            }
            variants.push((variant.to_string(), fields));
        }
        if variants.is_empty() {
            return Err(format!("`{name}` declares no variants"));
        }
        TyDefKind::Sum(variants)
    } else if keyword == "struct" {
        let mut fields: Vec<(String, Ty)> = Vec::new();
        for item in items {
            let (field, ty) = item.split_once(':').ok_or_else(shape)?;
            let field = field.trim();
            if !is_header_member_name(field) {
                return Err(shape());
            }
            let ty = parse_ty_in(ty, &params).ok_or_else(shape)?;
            if fields.iter().any(|(f, _)| f == field) {
                return Err(format!("`{field}` is declared twice in `{name}`"));
            }
            fields.push((field.to_string(), ty));
        }
        TyDefKind::Record(fields)
    } else {
        return Err(shape());
    };
    Ok((name.to_string(), TyDef { params, kind }))
}

/// `s` cut at each `,` outside brackets, or `None` when its brackets do not balance. A `>` that ends `->` closes
/// nothing.
fn split_top(s: &str) -> Option<Vec<&str>> {
    let (mut parts, mut depth, mut from) = (Vec::new(), 0usize, 0);
    let bytes = s.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'<' => depth += 1,
            b'>' if i > 0 && bytes[i - 1] == b'-' => {}
            b')' | b'>' => depth = depth.checked_sub(1)?,
            b',' if depth == 0 => {
                parts.push(&s[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    (depth == 0).then(|| {
        parts.push(&s[from..]);
        parts
    })
}

/// The names `ty` uses, each once, in the order first met.
fn names_in(ty: &Ty, out: &mut Vec<String>) {
    let mut todo = vec![ty];
    while let Some(t) = todo.pop() {
        match t {
            Ty::List(e) => todo.push(e),
            Ty::Fun(ps, r) => todo.extend(ps.iter().chain([&**r])),
            Ty::Tuple(ps) => todo.extend(ps),
            Ty::Named(name, args) => {
                if !out.contains(name) {
                    out.push(name.clone());
                }
                todo.extend(args);
            }
            Ty::WithDefs(_, root) => todo.push(root),
            Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Var(_) | Ty::Char | Ty::String => {}
        }
    }
}

/// The definitions in `defs` that `ty` reaches, transitively through their field types.
fn reachable(ty: &Ty, defs: &TyDefs) -> TyDefs {
    let mut names = Vec::new();
    names_in(ty, &mut names);
    let mut out = TyDefs::new();
    while let Some(name) = names.pop() {
        if out.contains_key(&name) {
            continue;
        }
        if let Some(def) = defs.get(&name) {
            for f in def.field_types() {
                names_in(f, &mut names);
            }
            out.insert(name, def.clone());
        }
    }
    out
}

/// `ty` wrapped in `Ty::WithDefs` with the definitions of `defs` it reaches, transitively, and none other; `ty`
/// itself when it reaches none, so a program without declared types writes the bytes it always has.
#[must_use]
pub fn with_defs(ty: Ty, defs: &TyDefs) -> Ty {
    let reached = reachable(&ty, defs);
    if reached.is_empty() { ty } else { Ty::WithDefs(Box::new(reached), Box::new(ty)) }
}

/// The root of `ty` and the definitions it carries: a `WithDefs` peeled, any other type as it is with none.
#[must_use]
pub fn peel(ty: &Ty) -> (&Ty, Option<&TyDefs>) {
    match ty {
        Ty::WithDefs(defs, root) => (root, Some(defs)),
        other => (other, None),
    }
}

/// Each declaration's place in name order, by its place in written order: where a comment on the `k`th declaration
/// written goes, since the header writers emit declarations in name order.
pub(crate) fn decl_order<'a>(names: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let names: Vec<&str> = names.collect();
    let mut by_name: Vec<usize> = (0..names.len()).collect();
    by_name.sort_by(|&a, &b| names[a].cmp(names[b]));
    let mut order = vec![0; names.len()];
    for (sorted, written) in by_name.into_iter().enumerate() {
        order[written] = sorted;
    }
    order
}

/// A header's `result` and its declarations, as one type: `with_defs` of the declarations, checked as `check_defs`
/// checks them, with a duplicate declaration refused. Declarations come in any order.
///
/// # Errors
///
/// The refusal, and the index into `decls` of the declaration it is about, when it is about one.
pub(crate) fn with_decls(result: Ty, decls: Vec<(String, TyDef)>) -> Result<Ty, (String, Option<usize>)> {
    let mut defs = TyDefs::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for (i, (name, def)) in decls.into_iter().enumerate() {
        if defs.contains_key(&name) {
            return Err((format!("the type `{name}` is declared twice"), Some(i)));
        }
        at.insert(name.clone(), i);
        defs.insert(name, def);
    }
    check_defs(&result, &defs).map_err(|(msg, name)| match name {
        Some(n) => (msg, at.get(&n).copied()),
        None => (format!("{msg} in `result`"), None),
    })?;
    Ok(if defs.is_empty() { result } else { Ty::WithDefs(Box::new(defs), Box::new(result)) })
}

/// `result` with `decls`, each a declaration line as a header writes it, checked as a header's reader checks them:
/// the type a test of a decoder or printer reads a declared type's value at.
///
/// # Panics
///
/// When a line or the whole does not read, which is the test's own mistake.
#[cfg(test)]
#[allow(clippy::panic)]
pub(crate) fn declared(result: &str, decls: &[&str]) -> Ty {
    let root = parse_ty(result).unwrap_or_else(|| panic!("`{result}` reads"));
    let decls = decls
        .iter()
        .map(|line| {
            let (keyword, rest) = line.split_once(' ').unwrap_or_default();
            parse_def(keyword, rest).unwrap_or_else(|why| panic!("`{line}`: {why}"))
        })
        .collect();
    with_decls(root, decls).unwrap_or_else(|why| panic!("{why:?}"))
}

/// Whether `defs` is a table a header can carry for a `result` of `root`: no definition takes a built-in name, every
/// name used in `root` or a field type is defined and given as many arguments as its definition has parameters,
/// each field's parameters are its own definition's, and `root` reaches every definition.
///
/// # Errors
///
/// The refusal, and the name of the definition it is about, when it is about one.
pub(crate) fn check_defs(root: &Ty, defs: &TyDefs) -> Result<(), (String, Option<String>)> {
    fn uses(ty: &Ty, params: usize, defs: &TyDefs) -> Result<(), String> {
        let mut todo = vec![ty];
        while let Some(t) = todo.pop() {
            match t {
                Ty::List(e) => todo.push(e),
                Ty::Fun(ps, r) => todo.extend(ps.iter().chain([&**r])),
                Ty::Tuple(ps) => todo.extend(ps),
                Ty::Named(name, args) => {
                    let def = defs.get(name).ok_or_else(|| format!("unknown type `{name}`"))?;
                    if def.params.len() != args.len() {
                        return Err(arity_refusal(name, def.params.len(), args.len()));
                    }
                    todo.extend(args);
                }
                Ty::Var(i) if usize::try_from(*i).is_ok_and(|i| i < params) => {}
                Ty::Var(_) => return Err("a type parameter is used outside its declaration".into()),
                Ty::WithDefs(..) => return Err("a declaration table nests inside a type".into()),
                Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => {}
            }
        }
        Ok(())
    }
    if matches!(root, Ty::WithDefs(..)) {
        return Err(("a declaration table nests inside a type".into(), None));
    }
    uses(root, 0, defs).map_err(|m| (m, None))?;
    for (name, def) in defs {
        if HEADER_TYPE_NAMES.contains(&name.as_str()) {
            return Err((format!("`{name}` is a built-in type and cannot be declared"), Some(name.clone())));
        }
        for f in def.field_types() {
            uses(f, def.params.len(), defs).map_err(|m| (m, Some(name.clone())))?;
        }
    }
    let reached = reachable(root, defs);
    if let Some(name) = defs.keys().find(|n| !reached.contains_key(*n)) {
        return Err((format!("the type `{name}` is declared but `result` does not reach it"), Some(name.clone())));
    }
    Ok(())
}

/// What a header reader says of a name given the wrong count of type arguments.
pub(crate) fn arity_refusal(name: &str, want: usize, found: usize) -> String {
    let s = if want == 1 { "" } else { "s" };
    format!("`{name}` takes {want} type argument{s}, found {found}")
}

/// Why a grounded result cannot round-trip through a compiled file's type header.
#[derive(Debug)]
pub enum HeaderTypeError<'a> {
    /// The deepest root or field type exceeds the header limit.
    TooDeep(usize),
    /// The header syntax cannot represent this declaration, parameter, variant or field name.
    IncompatibleName(&'a str),
    /// The result or its declarations fail another part of header validation.
    Invalid,
}

/// Check the root with `parse_ty`, each definition with `parse_def`, and their references with `check_defs`.
///
/// # Errors
/// Returns the reason that the already grounded type cannot round-trip through a header.
pub fn check_ground_header_type(ty: &Ty) -> Result<(), HeaderTypeError<'_>> {
    let (root, defs) = peel(ty);
    let empty = TyDefs::new();
    let declarations = defs.unwrap_or(&empty);
    let nesting = declarations.values().flat_map(TyDef::field_types).map(depth).fold(depth(root), usize::max);
    if nesting > MAX_TY_DEPTH {
        return Err(HeaderTypeError::TooDeep(nesting));
    }
    for (name, def) in defs.into_iter().flatten() {
        for name in std::iter::once(name).chain(&def.params) {
            if !is_type_name(name) {
                return Err(HeaderTypeError::IncompatibleName(name));
            }
        }
        if let Some(name) = match &def.kind {
            TyDefKind::Record(fields) => fields.iter().map(|(name, _)| name).find(|n| !is_header_member_name(n)),
            TyDefKind::Sum(variants) => variants.iter().map(|(name, _)| name).find(|n| !is_header_member_name(n)),
        } {
            return Err(HeaderTypeError::IncompatibleName(name));
        }
    }
    if parse_ty(&show(root)).is_none()
        || check_defs(root, declarations).is_err()
        || declarations.iter().any(|(name, def)| {
            let line = show_def(name, def);
            let (keyword, rest) = line.split_once(' ').unwrap_or_default();
            !parse_def(keyword, rest).is_ok_and(|(n, d)| n == *name && d == *def)
        })
    {
        return Err(HeaderTypeError::Invalid);
    }
    Ok(())
}

/// Check the header round-trip without grounding a type that a caller has already grounded.
#[must_use]
pub fn is_decodable_ground(ty: &Ty) -> bool {
    check_ground_header_type(ty).is_ok()
}

/// Whether `ty` names a type a header's `result` line can carry: grounded, shown, and read back
/// through the same validation as `is_decodable_ground`.
///
/// **THE ONE PREDICATE A HEADER WRITER ASKS BEFORE NAMING A `result` LINE — THROUGH `is_decodable_ground`
/// ABOVE, NOT THIS FUNCTION, ONCE A CALLER HAS ALREADY GROUNDED ITS OWN TYPE.** `RxmHeader::for_type` and
/// `redextape emit --lang tm`'s refusal (`emit_tm`) each already hold a type they grounded themselves —
/// `for_type`'s own `result` field, `emit_tm`'s local `grounded` — so both ask `is_decodable_ground` of it
/// directly, for the reason its own doc gives. THIS function is for a caller that has not: it grounds `ty`
/// itself before asking, as the tests below do of a bare `Ty`. Both halves round-trip through the identical
/// `parse_ty(&show(..))`, so the CLI and the rxm header cannot disagree with each other, or with `run`'s own
/// refusal, about which programs get a header.
#[must_use]
pub fn is_decodable(ty: &Ty) -> bool {
    is_decodable_ground(&ground(ty.clone()))
}

/// Replace definition parameters by their arguments. Typed walks first use
/// `reserve_instantiation` to bound the resulting type.
#[must_use]
pub fn subst_params(ty: &Ty, args: &[Ty]) -> Ty {
    match ty {
        Ty::Var(i) => usize::try_from(*i).ok().and_then(|i| args.get(i)).cloned().unwrap_or(Ty::Var(*i)),
        Ty::List(e) => Ty::List(Box::new(subst_params(e, args))),
        Ty::Fun(ps, r) => Ty::Fun(ps.iter().map(|p| subst_params(p, args)).collect(), Box::new(subst_params(r, args))),
        Ty::Tuple(ps) => Ty::Tuple(ps.iter().map(|p| subst_params(p, args)).collect()),
        Ty::Named(name, ps) => Ty::Named(name.clone(), ps.iter().map(|p| subst_params(p, args)).collect()),
        other @ (Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String | Ty::WithDefs(..)) => other.clone(),
    }
}

#[derive(Clone, Copy)]
pub(crate) enum UnfoldError {
    Mismatch,
    Limit,
}

#[derive(Clone, Copy)]
pub(crate) enum TypeVars<'a, 'trial> {
    Params(&'a [Ty]),
    Inferred(&'a HashMap<u32, Ty>),
    Trial { inferred: &'a HashMap<u32, Ty>, provisional: &'trial HashMap<u32, &'a Ty> },
}

impl<'a> TypeVars<'a, '_> {
    pub(crate) fn binding(self, var: u32) -> Option<&'a Ty> {
        match self {
            Self::Params(_) => None,
            Self::Inferred(subst) => subst.get(&var),
            Self::Trial { inferred, provisional } => provisional.get(&var).copied().or_else(|| inferred.get(&var)),
        }
    }
}

/// Charge repeated types at every use before allocating them.
pub(crate) fn reserve_type<'t>(
    mut ty: &'t Ty,
    vars: TypeVars<'t, '_>,
    depth_left: usize,
    left: &mut usize,
) -> Result<(), UnfoldError> {
    if let Ty::Var(i) = ty
        && let TypeVars::Params(args) = vars
        && let Some(arg) = usize::try_from(*i).ok().and_then(|i| args.get(i))
    {
        return reserve_type(arg, TypeVars::Params(&[]), depth_left, left);
    }
    while let Ty::Var(i) = ty
        && let Some(next) = vars.binding(*i)
    {
        *left = left.checked_sub(1).ok_or(UnfoldError::Limit)?;
        ty = next;
    }
    let name_bytes = if let Ty::Named(name, _) = ty { name.len() } else { 0 };
    *left = left.checked_sub(1 + name_bytes).ok_or(UnfoldError::Limit)?;
    let mut child = |part| reserve_type(part, vars, depth_left.checked_sub(1).ok_or(UnfoldError::Limit)?, left);
    match ty {
        Ty::List(elem) => child(elem),
        Ty::Fun(params, result) => params.iter().chain([result.as_ref()]).try_for_each(child),
        Ty::Tuple(parts) | Ty::Named(_, parts) => parts.iter().try_for_each(child),
        Ty::WithDefs(..) => Err(UnfoldError::Mismatch),
        _ => Ok(()),
    }
}

/// A named value's layout, read as a tuple even when it has fewer than two cells.
pub(crate) struct Unfolded<'d> {
    pub(crate) cells: Ty,
    pub(crate) layout: NamedLayout<'d>,
}

pub(crate) enum NamedLayout<'d> {
    /// The first cell is the tag; the rest are this variant's fields.
    Variant(&'d str),
    Record(&'d [(String, Ty)]),
}

/// Instantiates only the selected variant, once per distinct type and tag.
///
/// Every type it is handed must outlive it, as `TyIds` needs: the walk's own type, or a part of an `Unfolded` it
/// returned, each of which it keeps until it is dropped.
pub(crate) struct Unfolder<'d> {
    defs: Option<&'d TyDefs>,
    ids: TyIds,
    cache: HashMap<(usize, Option<usize>), Rc<Unfolded<'d>>>,
    left: usize,
}

/// Shared across all field layouts a typed walk builds, independent of its data budget.
pub(crate) const MAX_INSTANTIATION_WORK: usize = 16_384;

impl<'d> Unfolder<'d> {
    pub(crate) fn new(defs: Option<&'d TyDefs>) -> Self {
        Unfolder { defs, ids: TyIds::default(), cache: HashMap::new(), left: MAX_INSTANTIATION_WORK }
    }

    /// `ty`'s structural id, as `TyIds::id`.
    pub(crate) fn id(&mut self, ty: &Ty) -> usize {
        self.ids.id(ty)
    }

    pub(crate) fn unfold(
        &mut self,
        ty: &Ty,
        read_tag: impl FnOnce() -> Option<usize>,
    ) -> Result<Rc<Unfolded<'d>>, UnfoldError> {
        let Ty::Named(name, args) = ty else { return Err(UnfoldError::Mismatch) };
        let def = self.defs.and_then(|defs| defs.get(name)).ok_or(UnfoldError::Mismatch)?;
        if def.params.len() != args.len() {
            return Err(UnfoldError::Mismatch);
        }
        let (tag, layout, sum_fields) = match &def.kind {
            TyDefKind::Sum(variants) => {
                let tag = read_tag().ok_or(UnfoldError::Mismatch)?;
                let (name, fields) = variants.get(tag).ok_or(UnfoldError::Mismatch)?;
                (Some(tag), NamedLayout::Variant(name), fields.as_slice())
            }
            TyDefKind::Record(fields) => (None, NamedLayout::Record(fields), &[][..]),
        };
        let key = (self.ids.id(ty), tag);
        if let Some(u) = self.cache.get(&key) {
            return Ok(Rc::clone(u));
        }
        let record_fields = match layout {
            NamedLayout::Record(fields) => fields,
            NamedLayout::Variant(_) => &[],
        };
        let types = tag.map(|_| &Ty::Nat).into_iter().chain(sum_fields).chain(record_fields.iter().map(|(_, ty)| ty));
        self.left = self.left.checked_sub(1).ok_or(UnfoldError::Limit)?;
        types.clone().try_for_each(|t| reserve_type(t, TypeVars::Params(args), MAX_TY_DEPTH, &mut self.left))?;
        let cells = Ty::Tuple(types.map(|t| subst_params(t, args)).collect());
        let unfolded = Rc::new(Unfolded { cells, layout });
        self.cache.insert(key, Rc::clone(&unfolded));
        Ok(unfolded)
    }
}

/// Whether a value of type `ty` can hold a function anywhere: a function type, bare or as a part of a list, a tuple,
/// or a named type's field, its definitions read from `ty`'s own `WithDefs`. Each definition is read once, never
/// expanded at its arguments, so a recursive or polymorphically recursive one ends: a definition holds a function of
/// its own, or passes one in through a parameter its fields reach, and an argument is asked about only where its
/// parameter is reached.
#[must_use]
pub fn holds_function(ty: &Ty) -> bool {
    /// What a type reaches: a function, and which of its definition's parameters.
    fn scan(ty: &Ty, own: &HashMap<&str, bool>, live: &HashMap<&str, Vec<bool>>, params: &mut [bool]) -> bool {
        let mut function = false;
        let mut todo = vec![ty];
        while let Some(t) = todo.pop() {
            match t {
                Ty::Fun(..) => function = true,
                Ty::List(e) => todo.push(e),
                Ty::Tuple(ps) => todo.extend(ps),
                Ty::Var(i) => {
                    if let Some(p) = usize::try_from(*i).ok().and_then(|i| params.get_mut(i)) {
                        *p = true;
                    }
                }
                Ty::Named(name, args) => {
                    function |= own.get(name.as_str()).copied().unwrap_or(false);
                    let reached = live.get(name.as_str());
                    todo.extend(
                        args.iter()
                            .enumerate()
                            .filter(|(i, _)| reached.is_some_and(|r| r.get(*i) == Some(&true)))
                            .map(|(_, a)| a),
                    );
                }
                Ty::WithDefs(_, root) => todo.push(root),
                Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => {}
            }
        }
        function
    }
    let (root, defs) = peel(ty);
    let empty = TyDefs::new();
    let defs = defs.unwrap_or(&empty);
    let mut own: HashMap<&str, bool> = defs.keys().map(|n| (n.as_str(), false)).collect();
    let mut live: HashMap<&str, Vec<bool>> =
        defs.iter().map(|(n, d)| (n.as_str(), vec![false; d.params.len()])).collect();
    // Both tables only grow, and each is finite, so the loop ends.
    loop {
        let mut changed = false;
        for (name, def) in defs {
            let mut params = vec![false; def.params.len()];
            let mut function = false;
            for f in def.field_types() {
                function |= scan(f, &own, &live, &mut params);
            }
            if function && !own[name.as_str()] {
                own.insert(name, true);
                changed = true;
            }
            if live[name.as_str()] != params && params.iter().zip(&live[name.as_str()]).any(|(new, old)| *new && !old) {
                let merged = params.iter().zip(&live[name.as_str()]).map(|(a, b)| *a || *b).collect();
                live.insert(name, merged);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    scan(root, &own, &live, &mut [])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_types_round_trip_through_their_text_form() {
        for ty in [
            Ty::Nat,
            Ty::Bool,
            Ty::Unit,
            Ty::List(Box::new(Ty::Nat)),
            Ty::List(Box::new(Ty::List(Box::new(Ty::Bool)))),
            Ty::Char,
            Ty::String,
            Ty::List(Box::new(Ty::String)),
            Ty::Fun(vec![Ty::String], Box::new(Ty::List(Box::new(Ty::Char)))),
        ] {
            assert_eq!(parse_ty(&show(&ty)), Some(ty.clone()), "round-trip failed for {ty:?}");
        }
    }

    /// A free variable names no shape to read a value by and `ground` never writes one, so a file naming
    /// one is rejected where it is WRITTEN. It still `shows`, for `typeck`'s error messages.
    #[test]
    fn a_type_variable_shows_but_no_header_carries_it() {
        assert_eq!(show(&Ty::Var(3)), "t3");
        // `t3` is a name to the reader, of a type no declaration defines, so a header refuses it there.
        assert_eq!(parse_ty("t3"), Some(Ty::Named("t3".into(), vec![])));
        assert!(!is_decodable_ground(&Ty::Var(3)));
        assert!(!is_decodable_ground(&Ty::Fun(vec![Ty::Var(0)], Box::new(Ty::Nat))));
        assert_eq!(check_defs(&parse_ty("(t0) -> Nat").unwrap(), &TyDefs::new()).unwrap_err().0, "unknown type `t0`");
    }

    /// The `show` form of real programs' grounded types, each read back to a type that shows the same.
    const FUNCTION_FIXTURES: [&str; 11] = [
        "(Nat) -> Nat",
        "((Nat) -> Nat) -> Nat",
        "(Nat) -> (Nat) -> Nat",
        "(Nat, Nat) -> Nat",
        "(List<Nat>) -> Nat",
        "(Nat) -> List<Nat>",
        "(Nat) -> Unit",
        "List<(Nat) -> Nat>",
        "List<List<(Nat) -> Nat>>",
        "List<((Nat) -> Nat) -> Nat>",
        "() -> Nat",
    ];

    /// `show_mapped` writes `show`'s text with one span per token, so a header's type is classified a
    /// node per part: the spans, in order, are exactly the text's tokens, a type name `Ident` and every
    /// other token `Punct`, and only the single spaces `show` writes lie between them.
    #[test]
    fn show_mapped_writes_a_span_per_token_of_show() {
        let more = ["Nat", "List<Nat>", "List<List<Unit>>", "List<((Nat) -> Nat, Bool) -> () -> Unit>"];
        for s in FUNCTION_FIXTURES.iter().chain(&more) {
            let ty = parse_ty(s).unwrap_or_else(|| panic!("{s:?} parses"));
            let (mut text, mut spans) = (String::from("result "), Vec::new());
            show_mapped(&mut text, &mut spans, &ty);
            assert_eq!(&text["result ".len()..], *s, "the text is show's");
            let tokens: Vec<&str> = s.split(' ').flat_map(split_punct).collect();
            let named: Vec<(&str, TokenClass)> = spans.iter().map(|(sp, c)| (&text[sp.start..sp.end], *c)).collect();
            let want: Vec<(&str, TokenClass)> = tokens
                .iter()
                .map(|t| {
                    (*t, if t.chars().all(|c| c.is_ascii_alphabetic()) { TokenClass::Ident } else { TokenClass::Punct })
                })
                .collect();
            assert_eq!(named, want, "{s:?}");
        }
        let (mut text, mut spans) = (String::new(), Vec::new());
        show_mapped(&mut text, &mut spans, &Ty::List(Box::new(Ty::Var(3))));
        assert_eq!(text, "List<t3>");
        assert_eq!(spans.get(2).map(|(sp, c)| (&text[sp.start..sp.end], *c)), Some(("t3", TokenClass::Ident)));
    }

    /// `w` cut into type names and the punctuation between them, `->` as one token.
    fn split_punct(w: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let mut rest = w;
        while !rest.is_empty() {
            let n = if rest.starts_with("->") {
                2
            } else if rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
                rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len())
            } else {
                1
            };
            out.push(&rest[..n]);
            rest = &rest[n..];
        }
        out
    }

    #[test]
    fn function_types_round_trip_through_their_text_form() {
        for s in FUNCTION_FIXTURES {
            let ty = parse_ty(s).unwrap_or_else(|| panic!("{s:?} parses"));
            assert_eq!(show(&ty), s, "{s:?} shows back as written");
            assert_eq!(parse_ty(&show(&ty)), Some(ty.clone()), "round-trip failed for {ty:?}");
        }
    }

    /// A round trip alone passes a parser that reads a type wrong both ways, so these name the type.
    #[test]
    fn a_function_type_parses_to_the_type_it_names() {
        let fun = |ps: Vec<Ty>, r: Ty| Ty::Fun(ps, Box::new(r));
        let succ = fun(vec![Ty::Nat], Ty::Nat);
        assert_eq!(parse_ty("(Nat) -> (Nat) -> Nat"), Some(fun(vec![Ty::Nat], succ.clone())));
        assert_eq!(parse_ty("((Nat) -> Nat) -> Nat"), Some(fun(vec![succ.clone()], Ty::Nat)));
        assert_eq!(
            parse_ty("List<((Nat) -> Nat, Bool) -> Unit>"),
            Some(Ty::List(Box::new(fun(vec![succ, Ty::Bool], Ty::Unit))))
        );
        assert_eq!(parse_ty("() -> List<Bool>"), Some(fun(Vec::new(), Ty::List(Box::new(Ty::Bool)))));
    }

    /// A parenthesised list of two or more types with no `->` after it is a tuple; with one, it is a
    /// function's parameters.
    const TUPLE_FIXTURES: [&str; 6] = [
        "(Nat, List<Nat>)",
        "List<(Nat, Bool)>",
        "((Nat, Bool)) -> Nat",
        "(Nat) -> (Nat, Bool)",
        "((Nat) -> Nat, Bool)",
        "((Nat, Unit), (Bool, List<(Nat, Nat)>), () -> Nat)",
    ];

    #[test]
    fn tuple_types_round_trip_through_their_text_form() {
        for s in TUPLE_FIXTURES {
            let ty = parse_ty(s).unwrap_or_else(|| panic!("{s:?} parses"));
            assert_eq!(show(&ty), s, "{s:?} shows back as written");
            assert_eq!(parse_ty(&show(&ty)), Some(ty.clone()), "round-trip failed for {ty:?}");
        }
        let (mut text, mut spans) = (String::new(), Vec::new());
        show_mapped(&mut text, &mut spans, &parse_ty("(Nat, List<Bool>)").unwrap());
        let named: Vec<&str> = spans.iter().map(|(sp, _)| &text[sp.start..sp.end]).collect();
        assert_eq!(named, ["(", "Nat", ",", "List", "<", "Bool", ">", ")"]);
    }

    #[test]
    fn a_tuple_type_parses_to_the_type_it_names() {
        let fun = |ps: Vec<Ty>, r: Ty| Ty::Fun(ps, Box::new(r));
        let pair = Ty::Tuple(vec![Ty::Nat, Ty::Bool]);
        assert_eq!(parse_ty("(Nat, List<Nat>)"), Some(Ty::Tuple(vec![Ty::Nat, Ty::List(Box::new(Ty::Nat))])));
        assert_eq!(parse_ty("List<(Nat, Bool)>"), Some(Ty::List(Box::new(pair.clone()))));
        assert_eq!(parse_ty("((Nat, Bool)) -> Nat"), Some(fun(vec![pair.clone()], Ty::Nat)));
        assert_eq!(parse_ty("(Nat, Bool) -> Nat"), Some(fun(vec![Ty::Nat, Ty::Bool], Ty::Nat)));
        assert_eq!(parse_ty("(Nat) -> (Nat, Bool)"), Some(fun(vec![Ty::Nat], pair)));
        assert_eq!(parse_ty("((Nat) -> Nat, Bool)"), Some(Ty::Tuple(vec![fun(vec![Ty::Nat], Ty::Nat), Ty::Bool])));
        assert_eq!(parse_ty("( Nat ,Bool )"), parse_ty("(Nat, Bool)"));
        for s in ["(Nat,)", "(Nat, Bool,)", "()", "(Nat, Bool) Nat", "((Nat, Bool)", "(Nat, Bool))"] {
            assert_eq!(parse_ty(s), None, "expected None for {s:?}");
        }
        assert_eq!(ground(Ty::Tuple(vec![Ty::Var(0), Ty::Bool])), Ty::Tuple(vec![Ty::Nat, Ty::Bool]));
    }

    /// A tuple is one level of nesting, as a list is, and its deepest part sets its depth.
    #[test]
    fn tuple_nesting_is_capped_as_list_nesting_is() {
        let nested = |levels: usize| (0..levels).fold(Ty::Nat, |t, _| Ty::Tuple(vec![Ty::Bool, t]));
        let (at_cap, over) = (nested(MAX_TY_DEPTH), nested(MAX_TY_DEPTH + 1));
        assert_eq!((depth(&at_cap), depth(&over)), (MAX_TY_DEPTH, MAX_TY_DEPTH + 1));
        assert_eq!(parse_ty(&show(&at_cap)), Some(at_cap.clone()));
        assert_eq!(parse_ty(&show(&over)), None);
        assert!(is_decodable(&at_cap) && !is_decodable(&over));
        let deep = format!("{}Nat{}", "(Bool, ".repeat(100_000), ")".repeat(100_000));
        assert_eq!(parse_ty(&deep), None);
    }

    /// ASCII whitespace between tokens is skipped, so a spacing `show` never writes reads as the one it does.
    #[test]
    fn spacing_between_tokens_does_not_change_the_type() {
        for (spaced, canonical) in [
            ("(Nat,Bool)->Nat", "(Nat, Bool) -> Nat"),
            ("( Nat , Bool ) -> Nat", "(Nat, Bool) -> Nat"),
            ("()->Nat", "() -> Nat"),
            ("List< (Nat)->Nat >", "List<(Nat) -> Nat>"),
            ("(Nat)\t->\r\nNat", "(Nat) -> Nat"),
            ("List <Nat>", "List<Nat>"),
            ("List< Nat >", "List<Nat>"),
        ] {
            assert_eq!(parse_ty(spaced), parse_ty(canonical), "{spaced:?}");
            assert!(parse_ty(spaced).is_some(), "{spaced:?} parses");
        }
    }

    /// A free variable is `Nat` wherever it sits — bare, under lists, and inside a function's
    /// parameters and result — and a type with none is returned unchanged.
    #[test]
    fn ground_writes_every_free_variable_as_nat_and_leaves_the_rest() {
        let list = |t: Ty| Ty::List(Box::new(t));
        assert_eq!(ground(Ty::Var(3)), Ty::Nat);
        assert_eq!(ground(list(Ty::Var(0))), list(Ty::Nat));
        assert_eq!(ground(list(list(Ty::Var(2)))), list(list(Ty::Nat)));
        assert_eq!(
            ground(Ty::Fun(vec![Ty::Var(0), Ty::Bool], Box::new(list(Ty::Var(1))))),
            Ty::Fun(vec![Ty::Nat, Ty::Bool], Box::new(list(Ty::Nat)))
        );
        for ty in [Ty::Nat, Ty::Bool, Ty::Unit, list(list(Ty::Bool)), Ty::Fun(vec![Ty::Nat], Box::new(Ty::Unit))] {
            assert_eq!(ground(ty.clone()), ty);
        }
    }

    /// Malformed input yields `None`, never a panic. `List<Nat>>` is the interesting one: a naive
    /// peel-the-prefix parser accepts it by ignoring the extra `>`.
    #[test]
    fn malformed_type_text_is_none_not_a_panic() {
        for s in [
            "",
            "  ",
            "List",
            "List<",
            "List<>",
            "List<Nat",
            "List<Nat>>",
            "(Nat",
            "(Nat) ->",
            "(Nat)",
            "Nat -> Nat",
            "(Nat,) -> Nat",
            "(,) -> Nat",
            "(Nat Bool) -> Nat",
            "(Nat) - > Nat",
            "(Nat) => Nat",
            "List<(Nat) -> Nat",
            "(Nat) -> Nat>",
            "(Nat) -> Nat Nat",
            "((Nat)) -> Nat",
            "(Nat) -> Nat,",
            "Option<>",
            "Option<Nat",
            "Option<Nat,>",
            "Option<,Nat>",
            "Option<Nat>>",
            "Option Nat",
            "Nat<Nat>",
            "Unit<Nat>",
            "List<Nat, Bool>",
            "1Tree",
            "Tree-1",
            "Tree::Leaf",
        ] {
            assert_eq!(parse_ty(s), None, "expected None for {s:?}");
        }
    }

    /// Any other name reads as a declared type's, with or without arguments; whether a declaration defines it is the
    /// header reader's question (`check_defs`), not the type reader's.
    #[test]
    fn a_name_that_is_no_built_in_type_reads_as_a_declared_type() {
        let named = |n: &str, args: Vec<Ty>| Ty::Named(n.into(), args);
        for (s, want) in [
            ("ListNat", named("ListNat", vec![])),
            ("nat", named("nat", vec![])),
            ("List<Fun>", Ty::List(Box::new(named("Fun", vec![])))),
            ("Option<Nat>", named("Option", vec![Ty::Nat])),
            ("_x9", named("_x9", vec![])),
            ("Either<Nat, List<Bool>>", named("Either", vec![Ty::Nat, Ty::List(Box::new(Ty::Bool))])),
            (
                "(Tree) -> Option<(Nat, Bool)>",
                Ty::Fun(
                    vec![named("Tree", vec![])],
                    Box::new(named("Option", vec![Ty::Tuple(vec![Ty::Nat, Ty::Bool])])),
                ),
            ),
            ("Option< Option <Nat> >", named("Option", vec![named("Option", vec![Ty::Nat])])),
        ] {
            assert_eq!(parse_ty(s).as_ref(), Some(&want), "{s:?}");
            assert_eq!(parse_ty(&show(&want)).as_ref(), Some(&want), "{s:?} shows as text that reads back");
        }
        assert_eq!(show(&named("Either", vec![Ty::Nat, Ty::Bool])), "Either<Nat, Bool>");
        assert_eq!(show(&named("Tree", vec![])), "Tree");
    }

    /// A `.tm` file is untrusted input. A hostile nesting depth must be REFUSED, not parsed into a
    /// `Ty` whose recursive `Drop` then overflows the stack on the way out. The parse itself is
    /// iterative; the cap exists for the drop.
    #[test]
    fn absurd_nesting_is_refused_rather_than_built() {
        let deep = format!("{}Nat{}", "List<".repeat(100_000), ">".repeat(100_000));
        assert_eq!(parse_ty(&deep), None);
        let params = format!("{}Nat{}", "(".repeat(100_000), ") -> Nat".repeat(100_000));
        assert_eq!(parse_ty(&params), None);
        let curried = format!("{}Nat", "(Nat) -> ".repeat(100_000));
        assert_eq!(parse_ty(&curried), None);
        let nullary = format!("{}Nat", "() -> ".repeat(100_000));
        assert_eq!(parse_ty(&nullary), None);
        // At the cap it still parses; one past it does not.
        let at_cap = format!("{}Nat{}", "List<".repeat(MAX_TY_DEPTH), ">".repeat(MAX_TY_DEPTH));
        assert!(parse_ty(&at_cap).is_some());
        let over = format!("{}Nat{}", "List<".repeat(MAX_TY_DEPTH + 1), ">".repeat(MAX_TY_DEPTH + 1));
        assert_eq!(parse_ty(&over), None);
    }

    /// Function nesting counts as list nesting does: 64 levels are read and 65 refused, whether the
    /// levels are curried results, results of nullary functions, parameters, or functions and lists in turn.
    #[test]
    fn function_nesting_is_capped_as_list_nesting_is() {
        let fun = |ps: Vec<Ty>, r: Ty| Ty::Fun(ps, Box::new(r));
        type Wrap = fn(Ty, usize) -> Ty;
        let chains: [(&str, Wrap); 4] = [
            ("curried", |t, _| Ty::Fun(vec![Ty::Nat], Box::new(t))),
            ("nullary", |t, _| Ty::Fun(Vec::new(), Box::new(t))),
            ("parameter", |t, _| Ty::Fun(vec![t, Ty::Bool], Box::new(Ty::Nat))),
            ("mixed", |t, i| if i % 2 == 0 { Ty::List(Box::new(t)) } else { Ty::Fun(vec![t], Box::new(Ty::Unit)) }),
        ];
        for (name, wrap) in chains {
            let nested = |levels: usize| (0..levels).fold(Ty::Nat, wrap);
            let (at_cap, over) = (nested(MAX_TY_DEPTH), nested(MAX_TY_DEPTH + 1));
            assert_eq!((depth(&at_cap), depth(&over)), (MAX_TY_DEPTH, MAX_TY_DEPTH + 1), "{name}");
            assert_eq!(parse_ty(&show(&at_cap)), Some(at_cap), "{name}: at the cap it parses");
            assert_eq!(parse_ty(&show(&over)), None, "{name}: one past it does not");
        }
        assert_eq!(depth(&fun(vec![Ty::Nat, Ty::List(Box::new(Ty::Nat))], Ty::Nat)), 2);
        assert_eq!(depth(&fun(Vec::new(), Ty::Nat)), 1);
    }

    /// Every type is decodable, grounded or not, until it nests past `MAX_TY_DEPTH`: a function, bare,
    /// under a list or holding a free variable, is named as any other type is.
    #[test]
    fn is_decodable_answers_false_only_past_the_depth_limit() {
        let list = |t: Ty| Ty::List(Box::new(t));
        for ty in [
            Ty::Nat,
            Ty::Bool,
            Ty::Unit,
            list(Ty::Nat),
            list(list(Ty::Bool)),
            Ty::Var(0),
            list(Ty::Var(1)),
            Ty::Fun(vec![Ty::Nat], Box::new(Ty::Nat)),
            list(Ty::Fun(vec![Ty::Var(0)], Box::new(Ty::Var(0)))),
            Ty::Fun(vec![Ty::Var(0), Ty::Bool], Box::new(list(Ty::Nat))),
        ] {
            assert!(is_decodable(&ty), "expected decodable: {ty:?}");
        }
        let curried = |levels: usize| (0..levels).fold(Ty::Var(0), |t, _| Ty::Fun(vec![Ty::Var(1)], Box::new(t)));
        assert!(is_decodable(&curried(MAX_TY_DEPTH)));
        for ty in [curried(MAX_TY_DEPTH + 1), (0..=MAX_TY_DEPTH).fold(Ty::Nat, |t, _| list(t))] {
            assert!(!is_decodable(&ty), "expected undecodable past the depth limit: {}", show(&ty));
        }
    }

    /// A type crosses to the CLIF package as data, since the end value is decoded by type: each variant comes
    /// back as it went, `Var`'s number, `Fun`'s parameters and result, and `Tuple`'s parts included.
    #[cfg(feature = "serde")]
    #[test]
    fn a_type_round_trips_through_serde() {
        let fun = Ty::Fun(vec![Ty::List(Box::new(Ty::Nat)), Ty::Bool], Box::new(Ty::Var(3)));
        let tuple = Ty::Tuple(vec![Ty::Nat, Ty::List(Box::new(Ty::Tuple(vec![Ty::Bool, Ty::Var(1)])))]);
        for ty in [fun, Ty::Unit, tuple] {
            let json = serde_json::to_string(&ty).expect("a type serialises");
            assert_eq!(serde_json::from_str::<Ty>(&json).expect("and deserialises"), ty);
        }
        let tree = declared("Option<Tree<Nat>>", &OPTION_TREE);
        let json = serde_json::to_string(&tree).expect("a declared type serialises");
        assert_eq!(serde_json::from_str::<Ty>(&json).expect("and deserialises"), tree);
    }

    const OPTION_TREE: [&str; 2] =
        ["enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }", "enum Option<T> { None, Some(T) }"];

    fn def_of(line: &str) -> Result<(String, TyDef), String> {
        let (keyword, rest) = line.split_once(' ').unwrap_or_default();
        parse_def(keyword, rest)
    }

    #[test]
    fn a_declaration_line_round_trips_through_show_def() {
        for line in [
            "enum Option<T> { None, Some(T) }",
            "enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }",
            "enum Either<A, B> { Left(A), Right(B) }",
            "enum Op { Inc((Nat) -> Nat), Stop }",
            "struct P<T> { x: Nat, y: (T) -> Option<T> }",
            "struct Empty {}",
        ] {
            let (name, def) = def_of(line).unwrap_or_else(|why| panic!("`{line}`: {why}"));
            assert_eq!(show_def(&name, &def), line);
        }
        // Whitespace is free and a trailing comma is allowed; the shown line is the printer's.
        let (name, def) = def_of("enum   Tree<T>{Leaf,Node( Tree<T> ,T,Tree<T> ),}").expect("reads");
        assert_eq!(show_def(&name, &def), "enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }");
        assert_eq!(def.params, ["T"]);
        let TyDefKind::Sum(variants) = &def.kind else { panic!("a sum") };
        let tree = || Ty::Named("Tree".into(), vec![Ty::Var(0)]);
        assert_eq!(variants[1], ("Node".to_string(), vec![tree(), Ty::Var(0), tree()]));
    }

    #[test]
    fn a_declaration_line_that_does_not_read_says_why() {
        for (line, said) in [
            ("enum List<T> { Nil }", "`List` is a built-in type and cannot be declared"),
            ("enum Void { }", "`Void` declares no variants"),
            ("enum Tree { Leaf, Leaf }", "`Leaf` is declared twice in `Tree`"),
            ("struct P { x: Nat, x: Bool }", "`x` is declared twice in `P`"),
            ("enum Pair<T, T> { P(T) }", "`T` is declared twice in `Pair`'s parameters"),
            ("enum Box<Nat> { B(Nat) }", "`Nat` is a built-in type and cannot name a type parameter"),
        ] {
            assert_eq!(def_of(line).map(|_| ()), Err(said.to_string()), "{line}");
        }
        for line in
            ["enum Tree { Leaf", "enum Tree Leaf }", "enum Tree { Node(Nat }", "struct P { x Nat }", "enum { A }"]
        {
            let why = def_of(line).expect_err(line);
            assert!(why.starts_with("expected `"), "{line}: {why}");
        }
        // A field names no parameter the declaration does not have, and holds no `_`.
        assert!(def_of("enum Box { B(T) }").is_ok(), "`T` reads as a declared type, which `check_defs` judges");
        assert!(def_of("enum Box { B(_) }").is_err());
    }

    #[test]
    fn a_header_s_declarations_are_checked_against_its_result() {
        let decls = |lines: &[&str]| lines.iter().map(|l| def_of(l).expect("reads")).collect::<Vec<_>>();
        let tree = parse_ty("Tree<Nat>").expect("reads");
        // Either order reads the same table.
        let one = with_decls(tree.clone(), decls(&OPTION_TREE[..1])).expect("in");
        let mut both = OPTION_TREE;
        both.reverse();
        let opt = parse_ty("Option<Tree<Nat>>").expect("reads");
        assert_eq!(with_decls(opt.clone(), decls(&both)), with_decls(opt.clone(), decls(&OPTION_TREE)));
        assert!(matches!(one, Ty::WithDefs(..)));
        for (root, lines, said, at) in [
            (&tree, &["enum Tree { A }", "enum Tree { B }"][..], "the type `Tree` is declared twice", Some(1)),
            (&tree, &[][..], "unknown type `Tree` in `result`", None),
            (&opt, &OPTION_TREE[..1], "unknown type `Option` in `result`", None),
            (
                &tree,
                &["enum Tree<A, B> { L(A), R(B) }"][..],
                "`Tree` takes 2 type arguments, found 1 in `result`",
                None,
            ),
            (&tree, &["enum Tree<T> { Leaf, Node(Tree, T) }"][..], "`Tree` takes 1 type argument, found 0", Some(0)),
            (&tree, &["enum Tree<T> { Leaf, Node(Foo) }"][..], "unknown type `Foo`", Some(0)),
            (
                &tree,
                &["enum Foo { F }", "enum Tree<T> { Leaf, Node(T) }"][..],
                "the type `Foo` is declared but `result` does not reach it",
                Some(0),
            ),
        ] {
            assert_eq!(with_decls(root.clone(), decls(lines)), Err((said.to_string(), at)), "{lines:?}");
        }
        // No declarations, no table: a plain `result` reads as it always did.
        assert_eq!(with_decls(Ty::Nat, Vec::new()), Ok(Ty::Nat));
    }

    #[test]
    fn with_defs_carries_only_the_definitions_the_type_reaches() {
        let all = match declared("(Option<Nat>, Tree<Bool>)", &OPTION_TREE) {
            Ty::WithDefs(defs, _) => *defs,
            other => panic!("a table: {other:?}"),
        };
        let opt = parse_ty("Option<Nat>").expect("reads");
        let Ty::WithDefs(kept, root) = with_defs(opt.clone(), &all) else { panic!("a table") };
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["Option"]);
        assert_eq!(*root, opt);
        assert_eq!(with_defs(Ty::Nat, &all), Ty::Nat, "a type that names none carries none");
    }

    #[test]
    fn holds_function_looks_through_definitions() {
        let fun_field = ["enum Op { Inc((Nat) -> Nat), Stop }"];
        assert!(holds_function(&declared("Op", &fun_field)));
        assert!(holds_function(&declared("List<(Op, Nat)>", &fun_field)));
        assert!(!holds_function(&declared("Tree<Nat>", &OPTION_TREE[..1])), "a recursive type ends");
        assert!(holds_function(&declared("Tree<(Nat) -> Nat>", &OPTION_TREE[..1])), "at an argument");
        let deep = ["enum A { A(B) }", "enum B { B(C), Z }", "enum C { C((Nat) -> Nat) }"];
        assert!(holds_function(&declared("A", &deep)));
        assert!(!holds_function(&declared("Option<Nat>", &OPTION_TREE[1..])));
    }

    #[test]
    fn ground_keeps_a_definition_s_parameters() {
        let ty = Ty::WithDefs(
            match declared("Option<Nat>", &OPTION_TREE[1..]) {
                Ty::WithDefs(defs, _) => defs,
                other => panic!("a table: {other:?}"),
            },
            Box::new(Ty::Named("Option".into(), vec![Ty::Var(7)])),
        );
        assert_eq!(ground(ty), declared("Option<Nat>", &OPTION_TREE[1..]));
        assert!(is_decodable_ground(&declared("Option<Tree<Nat>>", &OPTION_TREE)));
        assert!(!is_decodable_ground(&Ty::Named("Option".into(), vec![Ty::Nat])), "with no definition to read it by");
    }

    #[test]
    fn int_type_parses_prints_and_is_reserved_in_headers() {
        assert_eq!(parse_ty("Int"), Some(Ty::Int));
        assert_eq!(show(&Ty::Int), "Int");
        assert_eq!(depth(&Ty::Int), 0);
        assert!(HEADER_TYPE_NAMES.contains(&"Int"));
        assert!(parse_def("struct", "Int { x: Nat }").is_err());
        let mut ids = TyIds::default();
        assert_ne!(ids.id(&Ty::Int), ids.id(&Ty::Nat));
    }
}
