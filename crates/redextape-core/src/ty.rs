//! The type language: monomorphic types `Ty` and polymorphic `Scheme`s (`forall vars. ty`).
//! `Unit` is internal — it types `while`/assignment/tail-less blocks and is never written by the
//! user.

use std::collections::HashMap;

use crate::analysis::{Classified, TokenClass, push_span};

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Ty {
    Nat,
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

/// How deep `ty` nests, as `MAX_TY_DEPTH` counts: `Nat`, `Bool`, `Unit`, `Char`, `String` and a variable are 0,
/// and a `List<…>`, a function type or a tuple is one more than its deepest part. Iterative, as `parse_ty` is.
#[must_use]
pub fn depth(ty: &Ty) -> usize {
    let (mut deepest, mut todo) = (0, vec![(ty, 0usize)]);
    while let Some((t, d)) = todo.pop() {
        deepest = deepest.max(d);
        match t {
            Ty::List(e) => todo.push((e, d + 1)),
            Ty::Fun(ps, r) => todo.extend(ps.iter().chain([&**r]).map(|p| (p, d + 1))),
            Ty::Tuple(ps) => todo.extend(ps.iter().map(|p| (p, d + 1))),
            Ty::Nat | Ty::Bool | Ty::Unit | Ty::Var(_) | Ty::Char | Ty::String => {}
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
    /// The ids handed out, by `(kind, Var number, part ids)`.
    by_shape: HashMap<(u8, u32, Vec<usize>), usize>,
}

impl TyIds {
    /// `ty`'s id, equal for equal types. Iterative, as `depth` is, and each node is named once.
    pub(crate) fn id(&mut self, ty: &Ty) -> usize {
        fn parts(t: &Ty) -> Vec<&Ty> {
            match t {
                Ty::Nat | Ty::Bool | Ty::Unit | Ty::Var(_) | Ty::Char => Vec::new(),
                Ty::List(elem) => vec![elem.as_ref()],
                // Named as the `List<Char>` it is in a word, so a string and its `chars` share decodes.
                Ty::String => vec![&Ty::Char],
                Ty::Fun(params, result) => params.iter().chain(std::iter::once(result.as_ref())).collect(),
                Ty::Tuple(ps) => ps.iter().collect(),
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
            let (kind, var) = match t {
                Ty::Nat => (0, 0),
                Ty::Bool => (1, 0),
                Ty::Unit => (2, 0),
                Ty::List(_) | Ty::String => (3, 0),
                Ty::Fun(..) => (4, 0),
                Ty::Var(n) => (5, *n),
                Ty::Tuple(_) => (6, 0),
                Ty::Char => (7, 0),
            };
            let shape = (kind, var, parts(t).into_iter().map(|p| self.by_node[&addr(p)]).collect());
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
        Space,
    }
    let mut todo = vec![Part::Ty(ty)];
    while let Some(part) = todo.pop() {
        match part {
            Part::Token(text, class) => push_span(out, spans, text, class),
            Part::Space => out.push(' '),
            Part::Ty(Ty::Nat) => push_span(out, spans, "Nat", Ident),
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
pub fn ground(ty: Ty) -> Ty {
    match ty {
        Ty::Var(_) => Ty::Nat,
        Ty::List(t) => Ty::List(Box::new(ground(*t))),
        Ty::Fun(ps, r) => Ty::Fun(ps.into_iter().map(ground).collect(), Box::new(ground(*r))),
        Ty::Tuple(ps) => Ty::Tuple(ps.into_iter().map(ground).collect()),
        other @ (Ty::Nat | Ty::Bool | Ty::Unit | Ty::Char | Ty::String) => other,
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

/// Parse a type from its `show` form, `Nat | Bool | Unit | Char | String | List<T> | ([T {, T}]) -> T | (T, T {, T})`,
/// with ASCII whitespace allowed between tokens. `None` for anything else, INCLUDING the well-formed `Var`: a file
/// naming one is rejected where it is written rather than decoding to a silent `None` where it is read.
///
/// A `(` opens a function's parameters when `->` follows its `)`, and a tuple of two or more parts
/// otherwise. A result runs to the next `,` `)` `>` or the end, so `(Nat) -> (Nat) -> Nat` returns a
/// function and every `show` output has one parse. ITERATIVE over an explicit stack (recursion would be
/// on untrusted nesting depth), and refused past `MAX_TY_DEPTH` so the built value's `Drop` is bounded.
#[must_use]
pub fn parse_ty(s: &str) -> Option<Ty> {
    let mut toks = Tokens { s: s.as_bytes(), at: 0 };
    let mut open: Vec<Open> = Vec::new();
    loop {
        let mut ty = match toks.next() {
            Tok::Nat => Ty::Nat,
            Tok::Bool => Ty::Bool,
            Tok::Unit => Ty::Unit,
            Tok::Char => Ty::Char,
            Tok::String => Ty::String,
            Tok::List => {
                toks.expect(Tok::Lt)?;
                push(&mut open, Open::List)?;
                continue;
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
        "`result` must name a type (Nat | Bool | Unit | Char | String | List<T> | (T, ...) -> T | (T, T, ...)) nested \
         at most {MAX_TY_DEPTH} deep, found `{found}`"
    )
}

/// A level `parse_ty` has opened and not closed: a `List<` awaiting its `>`, a parenthesised list
/// (a function's parameters or a tuple's parts) awaiting its next part, or a function's parameters
/// awaiting its result.
enum Open {
    List,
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
                    b"Bool" => Tok::Bool,
                    b"Unit" => Tok::Unit,
                    b"List" => Tok::List,
                    b"Char" => Tok::Char,
                    b"String" => Tok::String,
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

/// The round-trip half of `is_decodable` alone — `ty` MUST already be grounded, and this asks nothing
/// about whether it is. Split out so a caller that has already run `ground` for its own reasons, as
/// `RxmHeader::for_type` has (its own `result` field holds exactly the value this checks), asks this
/// directly rather than paying for a second walk of the same tree through `is_decodable`'s own
/// grounding.
///
/// `pub`, NOT `pub(crate)`: `redextape-cli`'s `emit_tm` holds a `ty` it grounded already, for its refusal's
/// own message, so it asks this directly too, for the identical reason `RxmHeader::for_type` does.
#[must_use]
pub fn is_decodable_ground(ty: &Ty) -> bool {
    parse_ty(&show(ty)).is_some()
}

/// Whether `ty` names a type a header's `result` line can carry: grounded, shown, and read back
/// through `parse_ty`. Once grounded every type round-trips but one nested past `MAX_TY_DEPTH`: a free
/// variable does once `ground` writes it as `Nat`, and a function does as it is.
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
    fn a_type_variable_shows_but_does_not_parse() {
        assert_eq!(show(&Ty::Var(3)), "t3");
        assert_eq!(parse_ty("t3"), None);
        assert_eq!(parse_ty("(t0) -> Nat"), None);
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
            "ListNat",
            "nat",
            "List<Fun>",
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
        ] {
            assert_eq!(parse_ty(s), None, "expected None for {s:?}");
        }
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
    }
}
