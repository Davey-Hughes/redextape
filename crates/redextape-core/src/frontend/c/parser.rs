//! The rxC parser: tokens to the shared surface AST.
//!
//! A program is a run of functions; the parse appends a call of `main()` as the program's value, at
//! the end of `main`'s written name with no width, so the binder can tell it from a written call.
//! Each statement maps onto a redextape one: a declaration is an immutable `let` that
//! `mutability::mark_assigned_mutable` later marks when an assignment reaches it, `if` and a block are
//! expression statements whose blocks have no tail, `for (init; cond; step)` is `StepLoop`, and so is
//! `do body while (cond);`, marked to run its body first. `c ? a : b` is an `if` whose blocks hold only a
//! tail. A character literal is its code, a `nat`, and a string literal the list of its codes.
//!
//! `struct` and `enum` declarations stand at the top level, before the functions in the program, so
//! they never split the functions' run. They are read first, so a tag or an enumerator can be used
//! above its declaration as a function can: a use of an enumerator is `Expr::IntConst`, its value
//! already known. A `switch` is a `Match` over its sections, `default` moved last.
//!
//! Every refusal names its construct at its span. Recovery skips a statement it cannot read to its
//! `;` or past its block, leaving `Stmt::Error`, so navigation still reads a broken file.

use super::lexer::{Tok, Token, lex};
use crate::ast::{
    BinOp, Block, CastTarget, Expr, FieldInit, IntConstItem, MatchArm, MatchForm, Param, Pattern, PatternKind, Program,
    Stmt, TypeExpr, TypeExprKind, TypeParam,
};
use crate::diagnostic::Diagnostic;
use crate::language::Language;
use crate::parser::{MAX_PARSE_DEPTH, MAX_TOKENS};
use crate::span::Span;
use std::collections::{HashMap, HashSet};

type PResult<T> = Result<T, Diagnostic>;

/// What a parse read. `None` only above `MAX_TOKENS`, where the parser never ran.
pub(crate) struct Parsed {
    pub program: Option<Program>,
    pub diags: Vec<Diagnostic>,
}

/// The recorded-diagnostic cap, as redextape's parser has one: a file with thousands of errors
/// reports the first hundred and a count.
const MAX_RECOVERED_DIAGNOSTICS: usize = 100;

/// A switch section or contextual initializer adds recursive parser frames and extra AST levels.
/// Count their contents against a smaller limit so mixed nesting is bounded too.
const MAX_EXPANDED_DEPTH: u32 = 24;

/// Reserved words that stand where a type does, refused as that type.
const TYPE_WORDS: &[&str] = &[
    "auto", "const", "double", "extern", "float", "inline", "long", "register", "restrict", "short", "signed",
    "static", "unsigned", "volatile",
];

/// The type words an `int` or `nat` replaces, which the refusal suggests.
const NAT_WORDS: &[&str] = &["long", "short", "signed", "unsigned"];

pub(crate) fn parse(src: &str) -> Parsed {
    parse_as(src, false)
}

/// `src` as a library file: no `main`, and `T` names the item type of a function generic in it. Each
/// function whose signature or body writes `T` takes it as its one type parameter.
pub(crate) fn parse_library(src: &str) -> Parsed {
    parse_as(src, true)
}

fn parse_as(src: &str, library: bool) -> Parsed {
    let (tokens, _comments, lex_diags) = lex(src);
    if tokens.len() > MAX_TOKENS {
        let mut diags = lex_diags;
        diags.push(Diagnostic::error(
            Span::new(0, src.len()),
            format!("program too large: {} tokens exceeds the maximum of {MAX_TOKENS} (deeply nested or very long programs are rejected to avoid stack overflow)", tokens.len()),
        ));
        return Parsed { program: None, diags };
    }
    let mut p = Parser {
        src,
        tokens,
        pos: 0,
        depth: 0,
        depth_limit: MAX_PARSE_DEPTH,
        height: 0,
        diags: Vec::new(),
        recorded: 0,
        tags: HashMap::new(),
        members: HashMap::new(),
        consts: HashMap::new(),
        declared: HashMap::new(),
        typedefs: HashMap::new(),
        typedef_levels: HashMap::new(),
        untagged: HashMap::new(),
        library,
        wrote_type_param: None,
    };
    p.declarations();
    let program = p.program();
    if let Some(n) = p.recorded.checked_sub(MAX_RECOVERED_DIAGNOSTICS).filter(|n| *n > 0) {
        let end = Span::new(src.len(), src.len());
        p.diags.push(Diagnostic::error(end, format!("{n} further parse errors not reported")));
    }
    let mut diags = lex_diags;
    diags.extend(p.diags);
    diags.sort_by_key(|d| d.span.start);
    Parsed { program: Some(program), diags }
}

struct Parser<'a> {
    src: &'a str,
    tokens: Vec<Token>,
    pos: usize,
    depth: u32,
    depth_limit: u32,
    /// The deepest `depth` reached since the innermost member chain began reading its receiver, which is
    /// where that receiver's tree ends: see `postfix`.
    height: u32,
    diags: Vec<Diagnostic>,
    recorded: usize,
    /// Each tag the top level declares and what declares it, the first declaration's when two do.
    tags: HashMap<String, TagKind>,
    /// Each `struct`'s members and their written types, in declaration order.
    members: HashMap<String, Vec<(String, TypeExpr)>>,
    /// Each enumerator the top level declares.
    consts: HashMap<String, Enumerator>,
    /// Each declaration `declarations` read, by the index of its first token, with the index after its
    /// last: `program` takes it there rather than read it again. A `typedef` can declare two things.
    declared: HashMap<usize, (Vec<Stmt>, usize)>,
    /// Each `typedef` name and the type it stands for, a typedef it names already read through, so
    /// asking whether one holds a struct reads one entry.
    typedefs: HashMap<String, TypeExpr>,
    /// How many levels of written type each `typedef` name stands for below its own, where that is any:
    /// a use is charged them, as the checker walks the type it stands for.
    typedef_levels: HashMap<String, u32>,
    /// Each name an untagged `typedef struct { … } name;` or `typedef enum { … } name;` declares: its
    /// type has no tag, so `struct name` and `enum name` stay undeclared.
    untagged: HashMap<String, TagKind>,
    /// Reading a library file: `main` is not required and `T` is a type.
    library: bool,
    /// Where the function being read first wrote `T`, which makes it its type parameter.
    wrote_type_param: Option<Span>,
}

/// The type parameter a library file writes.
const LIBRARY_TYPE_PARAM: &str = "T";

/// What declares a tag. C keeps one namespace for both kinds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TagKind {
    Struct,
    Enum,
}

impl TagKind {
    fn word(self) -> &'static str {
        match self {
            TagKind::Struct => "struct",
            TagKind::Enum => "enum",
        }
    }

    fn article(self) -> &'static str {
        match self {
            TagKind::Struct => "a",
            TagKind::Enum => "an",
        }
    }
}

/// A declared enumerator: its value and the tag of its `enum`, `None` for an anonymous one.
#[derive(Clone)]
struct Enumerator {
    value: i64,
    owner: Option<String>,
    /// Whether `owner` is the typedef that names an untagged `enum`, rather than its tag.
    by_typedef: bool,
    /// Where its name is declared.
    at: Span,
}

impl Enumerator {
    /// The `enum` that declares it, as a message names it.
    fn owner_text(&self) -> String {
        match &self.owner {
            Some(alias) if self.by_typedef => format!("`{alias}`"),
            Some(tag) => format!("`enum {tag}`"),
            None => "an anonymous `enum`".to_string(),
        }
    }
}

/// One label of a `switch` section: a `case` and its pattern, `None` once refused, or `default`.
enum Label {
    Case(Option<Pattern>),
    Default,
}

/// One section of a `switch`: its stacked labels, each with its keyword's span, and its statements.
struct Section {
    labels: Vec<(Span, Label)>,
    stmts: Vec<Stmt>,
    /// The statements' span, zero width after the last label's `:` when there are none.
    span: Span,
}

/// `{word}` refused by name.
fn unsupported(span: Span, what: &str) -> Diagnostic {
    Diagnostic::error(span, unsupported_text(what))
}

fn unsupported_text(what: &str) -> String {
    format!("{what} is not supported in rxC")
}

/// `unsupported`, then `hint`, which names what to write instead.
fn unsupported_hint(span: Span, what: &str, hint: &str) -> Diagnostic {
    Diagnostic::error(span, format!("{}{hint}", unsupported_text(what)))
}

/// The hint a pointer or an array of `char` adds, naming the type a string has: C spells a string that way.
fn string_hint(ty: &TypeExpr) -> &'static str {
    match &ty.kind {
        TypeExprKind::Named { name, args, .. } if name == "char" && args.is_empty() => ": a string is a `list<char>`",
        _ => "",
    }
}

impl Parser<'_> {
    fn peek(&self) -> Token {
        self.tokens[self.pos]
    }

    fn peek_at(&self, ahead: usize) -> Token {
        self.tokens[(self.pos + ahead).min(self.tokens.len() - 1)]
    }

    fn at(&self, kind: Tok) -> bool {
        self.peek().kind == kind
    }

    fn bump(&mut self) -> Token {
        let t = self.peek();
        if t.kind != Tok::Eof {
            self.pos += 1;
        }
        t
    }

    fn eat(&mut self, kind: Tok) -> Option<Token> {
        if self.at(kind) { Some(self.bump()) } else { None }
    }

    fn text(&self, span: Span) -> &str {
        &self.src[span.start..span.end]
    }

    /// The end of the last token taken.
    fn prev_end(&self) -> usize {
        self.pos.checked_sub(1).map_or(0, |i| self.tokens[i].span.end)
    }

    fn expect(&mut self, kind: Tok, what: &str) -> PResult<Token> {
        let t = self.peek();
        if t.kind == kind {
            Ok(self.bump())
        } else {
            let found =
                if t.kind == Tok::Eof { "the end of the file".to_string() } else { format!("`{}`", self.text(t.span)) };
            Err(Diagnostic::error(t.span, format!("expected {what}, found {found}")))
        }
    }

    fn record(&mut self, d: Diagnostic) {
        self.recorded += 1;
        if self.recorded <= MAX_RECOVERED_DIAGNOSTICS {
            self.diags.push(d);
        }
    }

    /// Skip to the end of what started at `start`: past a `;` or a balanced `{ … }` at this nesting,
    /// stopping before a `}` that closes an enclosing block. At the top level, `items` also stops
    /// before a plausible function header.
    fn skip(&mut self, start: usize, items: bool) -> Span {
        let mut nest = 0usize;
        loop {
            let t = self.peek();
            match t.kind {
                Tok::Eof => break,
                Tok::RBrace if nest == 0 => break,
                // The lexer has already read the whole line. A directive needs no `;` to end it.
                Tok::Directive if nest == 0 => {
                    if t.span.start == start {
                        self.bump();
                    }
                    break;
                }
                _ if items
                    && nest == 0
                    && t.span.start > start
                    && (self.at_function_start() || self.declaration_at(self.pos)) =>
                {
                    break;
                }
                Tok::Semi if nest == 0 => {
                    self.bump();
                    break;
                }
                Tok::LBrace => {
                    nest += 1;
                    self.bump();
                }
                Tok::RBrace => {
                    nest -= 1;
                    self.bump();
                    if nest == 0 {
                        break;
                    }
                }
                _ => {
                    self.bump();
                }
            }
        }
        Span::new(start, self.prev_end().max(start))
    }

    // Items.

    fn program(&mut self) -> Program {
        let mut decls = Vec::new();
        let mut fns = Vec::new();
        let mut errors = Vec::new();
        while !self.at(Tok::Eof) {
            let start = self.peek().span.start;
            if let Some((read, end)) = self.declared.remove(&self.pos) {
                self.pos = end;
                for decl in read {
                    match decl {
                        e @ Stmt::Error { .. } => errors.push(e),
                        d => decls.push(d),
                    }
                }
                continue;
            }
            if self.declaration_at(self.pos) {
                for decl in self.declaration() {
                    match decl {
                        e @ Stmt::Error { .. } => errors.push(e),
                        d => decls.push(d),
                    }
                }
                continue;
            }
            match self.item() {
                Ok(e @ Stmt::Error { .. }) => errors.push(e),
                Ok(f) => fns.push(f),
                Err(d) => {
                    self.record(d);
                    let mut span = self.skip(start, true);
                    // A stray `}` at the top level closes nothing: take it so the loop moves on.
                    if span.start == span.end
                        && let Some(t) = self.eat(Tok::RBrace)
                    {
                        span = span.merge(t.span);
                    }
                    errors.push(Stmt::Error { span });
                }
            }
        }
        let main = fns.iter().find_map(|f| match f {
            Stmt::Fn { name, name_span, params, .. } if name == "main" => Some((*name_span, params.is_empty())),
            _ => None,
        });
        let end = self.src.len();
        let tail = match main {
            Some((name_span, true)) => {
                // Zero width at the end of the written name: no source spells this call.
                let at = Span::new(name_span.end, name_span.end);
                let callee = Expr::Var { name: "main".to_string(), span: at };
                Some(Box::new(Expr::Call { callee: Box::new(callee), args: Vec::new(), span: at }))
            }
            Some((_, false)) => None,
            None if self.library => None,
            None => {
                self.record(Diagnostic::error(Span::new(end, end), "the program has no `main` function"));
                None
            }
        };
        // A declaration the item loop skipped past, in a broken item, still declares its names.
        let mut skipped: Vec<_> = self.declared.drain().flat_map(|(_, (d, _))| d).collect();
        skipped.sort_by_key(|d| d.span().start);
        for d in skipped {
            match d {
                e @ Stmt::Error { .. } => errors.push(e),
                d => decls.push(d),
            }
        }
        decls.sort_by_key(|d| d.span().start);
        // The declarations before the functions and the errors after them, so neither splits their run.
        decls.extend(fns);
        decls.extend(errors);
        Program { block: Block { stmts: decls, tail, span: Span::new(0, end) }, language: Language::C, curried: false }
    }

    /// Read every top-level declaration before the functions: first each tag, so a member can name a
    /// tag declared below its `struct`, then each declaration whole and in order, its diagnostics
    /// reported once here, so a `typedef` names a type for the declarations after it and every function.
    /// Only a declaration outside every brace counts, so a broken function's body adds none. A tag
    /// written in a `typedef` counts too: its `struct` is found by the same tokens.
    fn declarations(&mut self) {
        let mut depth = 0usize;
        for i in 0..self.tokens.len() {
            let t = self.tokens[i];
            match t.kind {
                Tok::LBrace => depth += 1,
                Tok::RBrace => depth = depth.saturating_sub(1),
                Tok::Struct | Tok::Enum if depth == 0 => {
                    let (tag, after) = (self.tokens[(i + 1).min(self.tokens.len() - 1)], self.peek_at_index(i + 2));
                    if tag.kind == Tok::Ident && after.kind == Tok::LBrace {
                        let kind = if t.kind == Tok::Struct { TagKind::Struct } else { TagKind::Enum };
                        self.tags.entry(self.text(tag.span).to_string()).or_insert(kind);
                    }
                }
                _ => {}
            }
        }
        let mut depth = 0usize;
        let mut i = 0;
        while i < self.tokens.len() {
            if depth == 0 && self.declaration_at(i) {
                self.pos = i;
                let decl = self.declaration();
                self.declared.insert(i, (decl, self.pos));
                i = self.pos.max(i + 1);
                continue;
            }
            match self.tokens[i].kind {
                Tok::LBrace => depth += 1,
                Tok::RBrace => depth = depth.saturating_sub(1),
                _ => {}
            }
            i += 1;
        }
        self.pos = 0;
    }

    fn peek_at_index(&self, i: usize) -> Token {
        self.tokens[i.min(self.tokens.len() - 1)]
    }

    /// Whether the token at `i` starts a declaration: `typedef`, `enum {`, `enum tag {`, `struct tag {`,
    /// `struct {`, or a tag alone before `;`, which declares nothing and is refused. `struct tag name` is
    /// a type.
    fn declaration_at(&self, i: usize) -> bool {
        let kind = self.peek_at_index(i).kind;
        if kind == Tok::Typedef {
            return true;
        }
        if !matches!(kind, Tok::Struct | Tok::Enum) {
            return false;
        }
        match self.peek_at_index(i + 1).kind {
            Tok::LBrace => true,
            Tok::Ident => matches!(self.peek_at_index(i + 2).kind, Tok::LBrace | Tok::Semi),
            _ => false,
        }
    }

    /// The declaration at the cursor, through its `;`. One the parse cannot read is `Stmt::Error`.
    fn declaration(&mut self) -> Vec<Stmt> {
        let start = self.peek().span.start;
        let r = match self.peek().kind {
            Tok::Typedef => self.typedef_decl(),
            Tok::Enum => self.enum_decl().map(|d| vec![d]),
            _ => self.struct_decl().map(|d| vec![d]),
        };
        r.unwrap_or_else(|d| {
            self.record(d);
            vec![Stmt::Error { span: self.skip_declaration(start) }]
        })
    }

    /// Past the rest of a declaration that went wrong: through the `}` that closes a brace it left open,
    /// then its `;`, so the item after it starts clean.
    fn skip_declaration(&mut self, start: usize) -> Span {
        let taken = self.tokens[..self.pos].iter().rev().take_while(|t| t.span.start >= start);
        let mut open = taken.fold(0isize, |open, t| match t.kind {
            Tok::LBrace => open + 1,
            Tok::RBrace => open - 1,
            _ => open,
        });
        if open <= 0 {
            self.skip(start, true);
        }
        while open > 0 && !self.at(Tok::Eof) {
            match self.bump().kind {
                Tok::LBrace => open += 1,
                Tok::RBrace => open -= 1,
                _ => {}
            }
        }
        if self.pos > 0 && self.tokens[self.pos - 1].kind == Tok::RBrace {
            self.eat(Tok::Semi);
        }
        Span::new(start, self.prev_end().max(start))
    }

    /// `enum tag { A, B = 5, C = '+' };`, the tag optional. Each enumerator is a decimal natural or a
    /// character's code, written, or one past the one before; the source's digits are checked, as the lexer
    /// saturates.
    fn enum_decl(&mut self) -> PResult<Stmt> {
        let kw = self.bump();
        let tag = self.eat(Tok::Ident);
        let name = tag.map(|t| (self.text(t.span).to_string(), t.span));
        if !self.at(Tok::LBrace) {
            let at = tag.map_or(kw.span, |t| kw.span.merge(t.span));
            return Err(Diagnostic::error(at, "an `enum` declares its enumerators in `{ … }`"));
        }
        let items = self.enumerators(name.as_ref().map(|(n, _)| n.as_str()))?;
        if let Some(var) = self.eat(Tok::Ident) {
            return Err(unsupported(var.span, "a global variable"));
        }
        let semi = self.expect(Tok::Semi, "`;` after the `}`")?;
        Ok(Stmt::IntConsts { name, items, span: kw.span.merge(semi.span) })
    }

    /// `{ A, B = -1, C = '+' }` at the cursor, the enumerators of the `enum` tagged `owner`.
    fn enumerators(&mut self, owner: Option<&str>) -> PResult<Vec<IntConstItem>> {
        let open = self.bump();
        let mut items = Vec::new();
        let mut next = Some(0i64);
        while !self.at(Tok::RBrace) {
            let id = self.expect(Tok::Ident, "an enumerator name")?;
            let text = self.text(id.span).to_string();
            let (value, span) = if self.eat(Tok::Assign).is_some() {
                let minus = self.at(Tok::Minus).then(|| self.peek());
                let n = if minus.is_some() { self.peek_at(1) } else { self.peek() };
                let after = if minus.is_some() { self.peek_at(2).kind } else { self.peek_at(1).kind };
                let valid = if minus.is_some() {
                    matches!(n.kind, Tok::Nat(_))
                } else {
                    matches!(n.kind, Tok::Nat(_) | Tok::Char)
                };
                if !valid || !matches!(after, Tok::Comma | Tok::RBrace) {
                    let start = self.peek().span;
                    let mut end = start;
                    while !matches!(self.peek().kind, Tok::Comma | Tok::RBrace | Tok::Semi | Tok::Eof) {
                        end = self.bump().span;
                    }
                    return Err(Diagnostic::error(
                        start.merge(end),
                        "an enumerator's value is a decimal number or a character: `A = 3`",
                    ));
                }
                if minus.is_some() {
                    self.bump();
                }
                self.bump();
                let value = if n.kind == Tok::Char {
                    // A refused character was reported by the lexer; its enumerator still counts on.
                    self.literal(n).and_then(|chars| chars.first().map(|(c, _)| i64::from(u32::from(*c)))).unwrap_or(0)
                } else {
                    self.checked_signed_decimal(minus, n).unwrap_or_else(|d| {
                        self.record(d);
                        if minus.is_some() { i64::MIN } else { i64::MAX }
                    })
                };
                (value, id.span.merge(n.span))
            } else {
                let value = next.unwrap_or_else(|| {
                    self.record(Diagnostic::error(
                        id.span,
                        format!("`{text}` would be one past the largest `int`, {}", i64::MAX),
                    ));
                    i64::MAX
                });
                (value, id.span)
            };
            next = value.checked_add(1);
            if let Some(first) = self.consts.get(&text) {
                let msg = format!("the enumerator `{text}` is already declared in {}", first.owner_text());
                self.record(Diagnostic::error(id.span, msg));
            } else if self.typedefs.contains_key(&text) {
                self.record(Diagnostic::error(id.span, format!("`{text}` is a typedef; choose another name")));
            } else {
                self.consts.insert(
                    text.clone(),
                    Enumerator { value, owner: owner.map(str::to_owned), by_typedef: false, at: id.span },
                );
            }
            items.push(IntConstItem { name: text, name_span: id.span, value, span });
            if self.eat(Tok::Comma).is_none() {
                break;
            }
        }
        let close = self.expect(Tok::RBrace, "`,` or `}`")?;
        if items.is_empty() {
            self.record(Diagnostic::error(open.span.merge(close.span), "an `enum` declares at least one enumerator"));
        }
        Ok(items)
    }

    /// The lexer saturates numeric tokens; declaration and label values must fit exactly.
    fn checked_decimal(&self, token: Token) -> PResult<u64> {
        let digits = self.text(token.span);
        digits.parse().map_err(|_| {
            Diagnostic::error(token.span, format!("`{digits}` is larger than the largest `nat`, {}", u64::MAX))
        })
    }

    /// Signed `i64` bounds check for enumerators and negative `case` labels.
    fn checked_signed_decimal(&self, minus: Option<Token>, token: Token) -> PResult<i64> {
        let digits = self.text(token.span);
        let Some(minus) = minus else {
            return digits.parse().map_err(|_| {
                Diagnostic::error(token.span, format!("`{digits}` is larger than the largest `int`, {}", i64::MAX))
            });
        };
        match digits.parse::<u64>() {
            Ok(v) if v <= i64::MIN.unsigned_abs() => Ok(v.cast_signed().wrapping_neg()),
            _ => Err(Diagnostic::error(
                minus.span.merge(token.span),
                format!("`-{digits}` is smaller than the smallest `int`, {}", i64::MIN),
            )),
        }
    }

    /// `struct tag { T a; U b, c; };`: one type to each member declaration.
    fn struct_decl(&mut self) -> PResult<Stmt> {
        let kw = self.bump();
        let Some(tag) = self.eat(Tok::Ident) else {
            return Err(unsupported(kw.span, "a `struct` without a tag"));
        };
        if !self.at(Tok::LBrace) {
            return Err(Diagnostic::error(kw.span.merge(tag.span), "a `struct` declares its members in `{ … }`"));
        }
        let fields = self.members(tag.span)?;
        let name = self.text(tag.span).to_string();
        if let Some(var) = self.eat(Tok::Ident) {
            return Err(unsupported(var.span, "a global variable"));
        }
        let semi = self.expect(Tok::Semi, "`;` after the `}`")?;
        if self.tags.get(&name) == Some(&TagKind::Struct) {
            self.note_members(&name, &fields);
        }
        Ok(Stmt::RecordType {
            name,
            name_span: tag.span,
            type_params: Vec::new(),
            fields,
            span: kw.span.merge(semi.span),
        })
    }

    /// `{ T a; U b, c; }` at the cursor, a `struct`'s members, through its `}`. `at` is where a
    /// `struct` with none is reported.
    fn members(&mut self, at: Span) -> PResult<Vec<Param>> {
        self.bump();
        let mut fields = Vec::new();
        let mut refused = false;
        while !self.at(Tok::RBrace) && !self.at(Tok::Eof) {
            let start = self.peek().span.start;
            match self.member() {
                Ok(read) => fields.extend(read),
                Err(d) => {
                    refused = true;
                    self.record(d);
                    let span = self.skip(start, false);
                    if span.start == span.end && !self.at(Tok::RBrace) {
                        self.bump();
                    }
                }
            }
        }
        self.expect(Tok::RBrace, "`}`")?;
        if fields.is_empty() && !refused {
            self.record(Diagnostic::error(at, "a `struct` declares at least one member"));
        }
        Ok(fields)
    }

    /// Keep the members of the struct `name` and their written types, for its initializers: the first
    /// declaration's, when two declare it.
    fn note_members(&mut self, name: &str, fields: &[Param]) {
        if !self.members.contains_key(name) {
            let typed = fields.iter().filter_map(|f| Some((f.name.clone(), f.ty.clone()?))).collect();
            self.members.insert(name.to_string(), typed);
        }
    }

    /// `T a;` or `T a, b;`, members of a `struct` of one type. A name after the first writes no type
    /// of its own, so its type is `T` again at no width, the span holding one mention of `T`.
    fn member(&mut self) -> PResult<Vec<Param>> {
        let ty = self.ty()?;
        let mut read = Vec::new();
        loop {
            let name = self.expect(Tok::Ident, "a member name")?;
            let own = if read.is_empty() { ty.clone() } else { unwritten(&ty, name.span.start) };
            read.push(Param { name: self.text(name.span).to_string(), span: name.span, ty: Some(own), pattern: None });
            let t = self.peek();
            match t.kind {
                Tok::Semi => {
                    self.bump();
                    return Ok(read);
                }
                Tok::Comma => {
                    self.bump();
                    if let Some(star) = self.eat(Tok::Star) {
                        return Err(unsupported(star.span, "a pointer"));
                    }
                }
                Tok::Colon => return Err(unsupported(t.span, "a bit-field")),
                Tok::LBracket => return Err(unsupported_hint(t.span, "an array", string_hint(&ty))),
                _ => {
                    self.expect(Tok::Semi, "`;`")?;
                }
            }
        }
    }

    /// Refuse a function, parameter, local or typedef named as an enumerator or a typedef is: C keeps one
    /// namespace for them.
    fn not_a_declared_name(&mut self, name: Token) {
        let text = self.text(name.span);
        if let Some(e) = self.consts.get(text) {
            let msg = format!("`{text}` is an enumerator of {}; choose another name", e.owner_text());
            self.record(Diagnostic::error(name.span, msg));
        } else if self.typedefs.contains_key(text) {
            self.record(Diagnostic::error(name.span, format!("`{text}` is a typedef; choose another name")));
        }
    }

    /// `typedef T name;`, `typedef struct tag { … } name;` or `typedef enum tag { … } name;`, the tag
    /// optional, at the top level. Each declares the name `name` for its type: an alias is
    /// `Stmt::TypeAlias`; an untagged `struct` or `enum` takes `name` as its own, so `struct name` stays
    /// undeclared; a tagged one declares its tag as its own declaration would, over `struct tag { … }`,
    /// and `name` beside it over the whole declaration, unless `name` is the tag.
    fn typedef_decl(&mut self) -> PResult<Vec<Stmt>> {
        let kw = self.bump();
        let t = self.peek();
        let body = matches!(t.kind, Tok::Struct | Tok::Enum)
            && (self.peek_at(1).kind == Tok::LBrace
                || (self.peek_at(1).kind == Tok::Ident && self.peek_at(2).kind == Tok::LBrace));
        if !body {
            let target = self.ty().inspect_err(|_| self.past_declarator())?;
            let name = self.typedef_name()?;
            let span = kw.span.merge(self.prev_span());
            return Ok(self.declare_typedef(name, target, span).into_iter().collect());
        }
        let kind = if t.kind == Tok::Struct { TagKind::Struct } else { TagKind::Enum };
        self.bump();
        let tag = self.eat(Tok::Ident);
        let tag_name = tag.map(|t| self.text(t.span).to_string());
        let (fields, items) = match kind {
            TagKind::Struct => (self.members(tag.map_or(t.span, |tag| tag.span))?, Vec::new()),
            TagKind::Enum => (Vec::new(), self.enumerators(tag_name.as_deref())?),
        };
        let written = Span::new(t.span.start, self.prev_span().end);
        let name = self.typedef_name()?;
        let span = kw.span.merge(self.prev_span());
        let alias = self.text(name.span).to_string();
        let Some(tag) = tag else {
            // An untagged type takes the typedef's name as its own.
            if let Some(refused) = self.taken_typedef(name, None) {
                return Ok(vec![Stmt::Error { span: refused.merge(span) }]);
            }
            let written = TypeExpr {
                kind: TypeExprKind::Named { name: alias.clone(), name_span: name.span, args: Vec::new() },
                span: name.span,
            };
            self.typedefs.insert(alias.clone(), written);
            self.untagged.insert(alias.clone(), kind);
            return Ok(vec![match kind {
                TagKind::Struct => {
                    self.note_members(&alias, &fields);
                    Stmt::RecordType { name: alias, name_span: name.span, type_params: Vec::new(), fields, span }
                }
                TagKind::Enum => {
                    // Its enumerators are the typedef's, as hover names them, once its name is read.
                    for item in &items {
                        if let Some(e) = self.consts.get_mut(&item.name).filter(|e| e.at == item.name_span) {
                            e.owner = Some(alias.clone());
                            e.by_typedef = true;
                        }
                    }
                    Stmt::IntConsts { name: Some((alias, name.span)), items, span }
                }
            }]);
        };
        let tag_name = self.text(tag.span).to_string();
        // The tag's declaration already mentions it, so the typedef's own mention takes no width.
        let at = Span::new(tag.span.end, tag.span.end);
        let target = TypeExpr {
            kind: TypeExprKind::Named { name: tag_name.clone(), name_span: at, args: Vec::new() },
            span: Span::new(t.span.start, tag.span.end),
        };
        let alias = self.declare_typedef(name, target, span);
        // Beside a typedef, the tag's declaration is the `struct tag { … }` it is written as, which the
        // typedef's declaration holds; alone, it is the whole declaration.
        let span = if alias.is_some() { written } else { span };
        let declared = match kind {
            TagKind::Struct => {
                if self.tags.get(&tag_name) == Some(&TagKind::Struct) {
                    self.note_members(&tag_name, &fields);
                }
                Stmt::RecordType { name: tag_name, name_span: tag.span, type_params: Vec::new(), fields, span }
            }
            TagKind::Enum => Stmt::IntConsts { name: Some((tag_name, tag.span)), items, span },
        };
        let mut out = vec![declared];
        out.extend(alias);
        Ok(out)
    }

    /// The span of the last token taken.
    fn prev_span(&self) -> Span {
        self.pos.checked_sub(1).map_or(Span::new(0, 0), |i| self.tokens[i].span)
    }

    /// The name a `typedef` declares, through its `;`.
    fn typedef_name(&mut self) -> PResult<Token> {
        if let Some(star) = self.eat(Tok::Star) {
            self.past_declarator();
            return Err(unsupported(star.span, "a pointer"));
        }
        if self.at(Tok::LParen) && self.peek_at(1).kind == Tok::Star {
            let star = self.peek_at(1).span;
            self.past_parens();
            let function = self.at(Tok::LParen);
            self.past_parens();
            return Err(unsupported(star, if function { "a function pointer" } else { "a pointer" }));
        }
        if self.at(Tok::LParen) && self.peek_at(1).kind == Tok::Ident && self.peek_at(2).kind == Tok::RParen {
            let open = self.peek().span;
            self.past_parens();
            let after = self.peek();
            if after.kind == Tok::LParen {
                self.past_parens();
                return Err(unsupported(after.span, "a function type"));
            }
            return Err(unsupported(open, "a parenthesized name"));
        }
        let name = self.expect(Tok::Ident, "a typedef name")?;
        let t = self.peek();
        match t.kind {
            Tok::Semi => {
                self.bump();
                Ok(name)
            }
            Tok::Comma => Err(unsupported(t.span, "declaring more than one typedef at once")),
            Tok::LBracket => Err(unsupported(t.span, "an array")),
            Tok::LParen => {
                self.past_parens();
                Err(unsupported(t.span, "a function type"))
            }
            _ => {
                self.expect(Tok::Semi, "`;`")?;
                Ok(name)
            }
        }
    }

    /// Past the rest of a refused type and the function it returns from, `f( … )` or `(*f)( … )`: recovery
    /// would otherwise read `void f(`, or a function among the parameters, as the next function's header.
    /// A name with no `(` after it stays, as it can be the type of the item after a missing `;`.
    fn past_declarator(&mut self) {
        while matches!(self.peek().kind, Tok::Void | Tok::Star | Tok::Gt) {
            self.bump();
        }
        if self.at(Tok::Ident) && self.peek_at(1).kind == Tok::LParen {
            self.bump();
        } else {
            self.past_parens();
        }
        self.past_parens();
    }

    /// Past the `( … )` at the cursor, if one closes before a `;`, a `{` or a `typedef`: a refused function
    /// type's parameters, whose own function types recovery would otherwise read as the next function's
    /// header. No parentheses hold a `typedef`, so a run of unclosed ones is not scanned to its end by each.
    fn past_parens(&mut self) {
        let mut nest = 0usize;
        for i in self.pos..self.tokens.len() {
            match self.tokens[i].kind {
                Tok::LParen => nest += 1,
                _ if nest == 0 => return,
                Tok::RParen if nest == 1 => {
                    self.pos = i + 1;
                    return;
                }
                Tok::RParen => nest -= 1,
                Tok::Semi | Tok::LBrace | Tok::Typedef | Tok::Eof => return,
                _ => {}
            }
        }
    }

    /// Whether the typedef `name` cannot be declared, reporting why: it is a typedef already, an
    /// enumerator, or a tag of another type than `target`, which a typedef of the same name may
    /// write as `typedef struct pt pt;`. `None` when it is free.
    fn taken_typedef(&mut self, name: Token, target: Option<&TypeExpr>) -> Option<Span> {
        let text = self.text(name.span).to_string();
        let msg = if self.typedefs.contains_key(&text) {
            format!("the typedef `{text}` is declared twice")
        } else if let Some(e) = self.consts.get(&text) {
            format!("`{text}` is an enumerator of {}; choose another name", e.owner_text())
        } else if let Some(kind) = self.tags.get(&text).copied()
            && !target.is_some_and(|t| self.names_tag(t, &text))
        {
            format!("`{text}` is already declared as `{} {text}`", kind.word())
        } else {
            return None;
        };
        self.record(Diagnostic::error(name.span, msg));
        Some(name.span)
    }

    /// Whether the written type `ty` is the type the tag `tag` declares.
    fn names_tag(&self, ty: &TypeExpr, tag: &str) -> bool {
        matches!(&self.typedef_target(ty).kind, TypeExprKind::Named { name, args, .. }
            if name == tag && args.is_empty())
    }

    /// `name` declared a typedef for `target`: a `Stmt::TypeAlias`, or nothing where the name already
    /// names that type, being its tag.
    fn declare_typedef(&mut self, name: Token, target: TypeExpr, span: Span) -> Option<Stmt> {
        if let Some(refused) = self.taken_typedef(name, Some(&target)) {
            return Some(Stmt::Error { span: refused.merge(span) });
        }
        let text = self.text(name.span).to_string();
        let same = self.names_tag(&target, &text);
        let levels = self.levels_below(&target);
        if levels > 0 {
            self.typedef_levels.insert(text.clone(), levels);
        }
        let read = self.typedef_target(&target).clone();
        self.typedefs.insert(text.clone(), read);
        (!same).then_some(Stmt::TypeAlias { name: text, name_span: name.span, target, span })
    }

    /// How many levels of type stand below `ty`'s own, each typedef in it read through: 1 for `list<nat>`.
    /// Recursive over the written type, bounded by the parser's `MAX_PARSE_DEPTH`.
    fn levels_below(&self, ty: &TypeExpr) -> u32 {
        match &ty.kind {
            TypeExprKind::Named { name, args, .. } if args.is_empty() => {
                self.typedef_levels.get(name).copied().unwrap_or(0)
            }
            TypeExprKind::Named { args, .. } => 1 + args.iter().map(|a| self.levels_below(a)).max().unwrap_or(0),
            _ => 0,
        }
    }

    /// The written type `ty` read through the typedef it names, if it names one.
    fn typedef_target<'t>(&'t self, ty: &'t TypeExpr) -> &'t TypeExpr {
        match &ty.kind {
            TypeExprKind::Named { name, args, .. } if args.is_empty() => self.typedefs.get(name).unwrap_or(ty),
            _ => ty,
        }
    }

    /// `T name(params) { body }`. Anything else at the top level is refused by what it is; a whole
    /// prototype is refused as `Stmt::Error`, as there is nothing after it to skip.
    fn item(&mut self) -> PResult<Stmt> {
        self.wrote_type_param = None;
        let start = self.peek().span.start;
        let t = self.peek();
        if t.kind == Tok::Reserved && !TYPE_WORDS.contains(&self.text(t.span)) {
            // A `union` declares up to its `;`, braces included.
            self.record(unsupported(t.span, &format!("`{}`", self.text(t.span))));
            let mut nest = 0usize;
            loop {
                match self.bump().kind {
                    Tok::Eof => break,
                    Tok::LBrace => nest += 1,
                    Tok::RBrace => nest = nest.saturating_sub(1),
                    Tok::Semi if nest == 0 => break,
                    _ => {}
                }
            }
            return Ok(Stmt::Error { span: Span::new(start, self.prev_end().max(start)) });
        }
        if !self.at_type() {
            return Err(match t.kind {
                Tok::Directive => unsupported(t.span, "a `#` line"),
                _ => Diagnostic::error(t.span, format!("expected a function, found `{}`", self.text(t.span))),
            });
        }
        let ret = self.ty()?;
        let name = self.expect(Tok::Ident, "a function name")?;
        self.not_a_declared_name(name);
        if !self.at(Tok::LParen) {
            let t = self.peek();
            return Err(if matches!(t.kind, Tok::Assign | Tok::Semi | Tok::Comma) {
                unsupported(name.span, "a global variable")
            } else if t.kind == Tok::LBracket {
                unsupported_hint(t.span, "an array", string_hint(&ret))
            } else {
                Diagnostic::error(t.span, format!("expected `(`, found `{}`", self.text(t.span)))
            });
        }
        let params_at = self.bump().span;
        let params = self.params()?;
        let close = self.expect(Tok::RParen, "`)`")?;
        let name_text = self.text(name.span).to_string();
        if name_text == "main" && !params.is_empty() {
            self.record(Diagnostic::error(params_at.merge(close.span), "`main` takes no parameters"));
        }
        if let Some(semi) = self.eat(Tok::Semi) {
            let span = Span::new(start, semi.span.end);
            self.record(unsupported(span, "a function prototype"));
            return Ok(Stmt::Error { span });
        }
        let body = self.block()?;
        let span = Span::new(start, body.span.end);
        let type_params =
            self.wrote_type_param.take().map(|span| TypeParam { name: LIBRARY_TYPE_PARAM.to_string(), span });
        Ok(Stmt::Fn {
            starts_run: false,
            name: name_text,
            params,
            body,
            name_span: name.span,
            span,
            type_params: type_params.into_iter().collect(),
            ret: Some(ret),
        })
    }

    fn params(&mut self) -> PResult<Vec<Param>> {
        let mut params = Vec::new();
        if self.at(Tok::RParen) {
            return Ok(params);
        }
        loop {
            let ty = self.ty()?;
            let name = self.expect(Tok::Ident, "a parameter name")?;
            self.not_a_declared_name(name);
            if let Some(b) = self.eat(Tok::LBracket) {
                return Err(unsupported_hint(b.span, "an array", string_hint(&ty)));
            }
            params.push(Param { name: self.text(name.span).to_string(), span: name.span, ty: Some(ty), pattern: None });
            if self.eat(Tok::Comma).is_none() {
                return Ok(params);
            }
        }
    }

    // Types.

    /// Whether a type starts here: a written type, `void`, or a reserved word that stands for one.
    fn at_type(&self) -> bool {
        let t = self.peek();
        match t.kind {
            Tok::NatTy | Tok::IntTy | Tok::CharTy | Tok::BoolTy | Tok::ListTy | Tok::Void | Tok::Struct | Tok::Enum => {
                true
            }
            Tok::Reserved => {
                let w = self.text(t.span);
                TYPE_WORDS.contains(&w) || w == "union"
            }
            // `string s`, refused as a type by `ty_inner`, so the declaration it starts still binds `s`.
            // A typedef's name is a type wherever it stands.
            Tok::Ident => {
                let word = self.text(t.span);
                self.typedefs.contains_key(word)
                    || ((word == "string" || (self.library && word == LIBRARY_TYPE_PARAM))
                        && self.peek_at(1).kind == Tok::Ident)
            }
            _ => false,
        }
    }

    /// Recognize `type name (` during recovery. A type by itself could still belong to the
    /// broken signature, so don't restart at it or emit diagnostics while looking ahead.
    fn at_function_start(&self) -> bool {
        let limit = MAX_PARSE_DEPTH as usize;
        let mut words = 0;
        while words < limit {
            let t = self.peek_at(words);
            if t.kind != Tok::Reserved || !TYPE_WORDS.contains(&self.text(t.span)) {
                break;
            }
            words += 1;
        }
        let mut next = words;
        let mut lists = 0;
        while lists < limit && self.peek_at(next).kind == Tok::ListTy && self.peek_at(next + 1).kind == Tok::Lt {
            lists += 1;
            next += 2;
        }
        let named = self.peek_at(next);
        if matches!(named.kind, Tok::NatTy | Tok::IntTy | Tok::CharTy | Tok::BoolTy | Tok::Void)
            || (named.kind == Tok::Ident && self.typedefs.contains_key(self.text(named.span)))
        {
            next += 1;
        } else if matches!(self.peek_at(next).kind, Tok::Struct | Tok::Enum)
            && self.peek_at(next + 1).kind == Tok::Ident
        {
            next += 2;
        } else if words == 0 || lists != 0 {
            return false;
        }
        for _ in 0..lists {
            if self.peek_at(next).kind != Tok::Gt {
                return false;
            }
            next += 1;
        }
        if self.peek_at(next).kind == Tok::Star {
            next += 1;
        }
        self.peek_at(next).kind == Tok::Ident && self.peek_at(next + 1).kind == Tok::LParen
    }

    /// `nat`, `char`, `bool` or `list<T>`. A reserved type word, or `string`, is refused and read as a type
    /// left to inference, so the declaration it starts still binds its name for navigation.
    fn ty(&mut self) -> PResult<TypeExpr> {
        self.descend();
        let r = self.ty_inner();
        self.depth -= 1;
        let ty = r?;
        if let Some(star) = self.eat(Tok::Star) {
            return Err(Diagnostic::error(star.span, format!("{}{}", unsupported_text("a pointer"), string_hint(&ty))));
        }
        Ok(ty)
    }

    fn ty_inner(&mut self) -> PResult<TypeExpr> {
        if self.depth > self.depth_limit {
            return Err(Diagnostic::error(self.peek().span, "type nested too deeply"));
        }
        let t = self.peek();
        let named = |name: &str, args| TypeExprKind::Named { name: name.to_string(), name_span: t.span, args };
        match t.kind {
            Tok::NatTy => {
                self.bump();
                Ok(TypeExpr { kind: named("Nat", Vec::new()), span: t.span })
            }
            Tok::IntTy => {
                self.bump();
                Ok(TypeExpr { kind: named("Int", Vec::new()), span: t.span })
            }
            // The tree keeps the written word, which typeck reads as `Int` and hover writes back.
            Tok::CharTy => {
                self.bump();
                Ok(TypeExpr { kind: named("char", Vec::new()), span: t.span })
            }
            Tok::Ident if self.library && self.text(t.span) == LIBRARY_TYPE_PARAM => {
                self.bump();
                self.wrote_type_param.get_or_insert(t.span);
                Ok(TypeExpr { kind: named(LIBRARY_TYPE_PARAM, Vec::new()), span: t.span })
            }
            // The tree keeps the typedef's name, as it does `char`'s, and typeck reads it through.
            // It costs the levels that type would cost written out, so a chain of typedefs, each a list of
            // the one before, meets the cap a nested `list<…>` does. Past it the type is left to inference,
            // so the name it declares is not then reported as unknown.
            Tok::Ident if self.typedefs.contains_key(self.text(t.span)) => {
                self.bump();
                let name = self.text(t.span);
                if self.depth + self.typedef_levels.get(name).copied().unwrap_or(0) > self.depth_limit {
                    self.record(Diagnostic::error(t.span, "type nested too deeply"));
                    return Ok(TypeExpr { kind: TypeExprKind::Infer, span: t.span });
                }
                Ok(TypeExpr { kind: named(name, Vec::new()), span: t.span })
            }
            Tok::Ident if self.text(t.span) == "string" => {
                self.bump();
                self.record(unsupported_hint(t.span, "`string`", ": use `list<char>`"));
                Ok(TypeExpr { kind: TypeExprKind::Infer, span: t.span })
            }
            Tok::BoolTy => {
                self.bump();
                Ok(TypeExpr { kind: named("Bool", Vec::new()), span: t.span })
            }
            Tok::ListTy => {
                self.bump();
                self.expect(Tok::Lt, "`<` after `list`")?;
                let item = self.ty()?;
                let close = self.expect(Tok::Gt, "`>`")?;
                Ok(TypeExpr { kind: named("List", vec![item]), span: t.span.merge(close.span) })
            }
            Tok::Void => Err(unsupported(t.span, "`void`")),
            Tok::Struct | Tok::Enum => {
                self.bump();
                let kind = if t.kind == Tok::Struct { TagKind::Struct } else { TagKind::Enum };
                let word = kind.word();
                let Some(tag) = self.eat(Tok::Ident) else {
                    let found = self.peek();
                    if found.kind == Tok::LBrace {
                        let a = kind.article();
                        return Err(Diagnostic::error(
                            t.span,
                            format!("{a} `{word}` is declared at the top level only"),
                        ));
                    }
                    return Err(Diagnostic::error(found.span, format!("expected a tag after `{word}`")));
                };
                if self.at(Tok::LBrace) {
                    let a = kind.article();
                    let msg = format!("{a} `{word}` is declared at the top level only");
                    return Err(Diagnostic::error(t.span.merge(tag.span), msg));
                }
                let name = self.text(tag.span).to_string();
                match self.tags.get(&name) {
                    Some(declared) if *declared == kind => {}
                    Some(declared) => {
                        let (a, other) = (declared.article(), declared.word());
                        let msg = format!("`{name}` names {a} `{other}`: write `{other} {name}`");
                        self.record(Diagnostic::error(tag.span, msg));
                    }
                    None => self.record(Diagnostic::error(tag.span, format!("no `{word} {name}` is declared"))),
                }
                Ok(TypeExpr {
                    kind: TypeExprKind::Named { name, name_span: tag.span, args: Vec::new() },
                    span: t.span.merge(tag.span),
                })
            }
            Tok::Reserved if TYPE_WORDS.contains(&self.text(t.span)) => {
                let word = self.text(t.span).to_string();
                let mut span = t.span;
                while self.at(Tok::Reserved) && TYPE_WORDS.contains(&self.text(self.peek().span)) {
                    span = span.merge(self.bump().span);
                }
                let hint = if NAT_WORDS.contains(&word.as_str()) { ": use `int` or `nat`" } else { "" };
                self.record(Diagnostic::error(t.span, format!("`{word}` is not supported in rxC{hint}")));
                // A qualifier such as `static` or `const` before a written type leaves that type.
                if matches!(self.peek().kind, Tok::NatTy | Tok::IntTy | Tok::CharTy | Tok::BoolTy | Tok::ListTy) {
                    return self.ty_inner();
                }
                Ok(TypeExpr { kind: TypeExprKind::Infer, span })
            }
            Tok::Reserved => Err(unsupported(t.span, &format!("`{}`", self.text(t.span)))),
            _ => Err(Diagnostic::error(t.span, format!("expected a type, found `{}`", self.text(t.span)))),
        }
    }

    // Statements.

    /// `{ statements }`, with no tail: a C block has no value.
    fn block(&mut self) -> PResult<Block> {
        let open = self.expect(Tok::LBrace, "`{`")?;
        self.descend();
        if self.depth > self.depth_limit {
            self.depth -= 1;
            return Err(Diagnostic::error(open.span, "block nested too deeply"));
        }
        let mut stmts = Vec::new();
        while !self.at(Tok::RBrace) && !self.at(Tok::Eof) {
            self.stmt(&mut stmts);
        }
        self.depth -= 1;
        // An unclosed block keeps what it holds, as a file being typed has one: navigation reads its
        // names. Each block left open at the end reports the one missing `}` once.
        let close = match self.expect(Tok::RBrace, "`}`") {
            Ok(t) => t.span,
            Err(d) => {
                if self.diags.last() != Some(&d) {
                    self.record(d);
                }
                Span::new(self.prev_end(), self.prev_end())
            }
        };
        Ok(Block { stmts, tail: None, span: open.span.merge(close) })
    }

    /// One statement onto `out`, recovering: what cannot be read becomes `Stmt::Error`. An empty `;`
    /// adds none, and a declaration of several variables one `Let` each.
    fn stmt(&mut self, out: &mut Vec<Stmt>) {
        let start = self.peek().span.start;
        match self.stmt_inner() {
            Ok(read) => out.extend(read),
            Err(d) => {
                self.record(d);
                let mut span = self.skip(start, false);
                if span.start == span.end && !self.at(Tok::RBrace) {
                    span = span.merge(self.bump().span);
                }
                out.push(Stmt::Error { span });
            }
        }
    }

    /// A statement used as a body: a block as it is, anything else alone in a block of its own.
    fn body(&mut self) -> PResult<Block> {
        if self.at(Tok::LBrace) {
            return self.block();
        }
        let at = self.peek().span;
        self.descend();
        if self.depth > self.depth_limit {
            self.depth -= 1;
            return Err(Diagnostic::error(at, "block nested too deeply"));
        }
        let mut stmts = Vec::new();
        self.stmt(&mut stmts);
        self.depth -= 1;
        let span = match (stmts.first(), stmts.last()) {
            (Some(first), Some(last)) => first.span().merge(last.span()),
            _ => Span::new(at.start, at.start),
        };
        Ok(Block { stmts, tail: None, span })
    }

    fn stmt_inner(&mut self) -> PResult<Vec<Stmt>> {
        let t = self.peek();
        let s = match t.kind {
            Tok::Semi => {
                self.bump();
                return Ok(Vec::new());
            }
            Tok::LBrace => {
                let block = self.block()?;
                let span = block.span;
                Stmt::Expr(Expr::Block { block: Box::new(block), span })
            }
            Tok::If => self.if_stmt()?,
            Tok::While => {
                self.bump();
                self.expect(Tok::LParen, "`(` after `while`")?;
                let cond = self.expr_without_comma()?;
                self.expect(Tok::RParen, "`)`")?;
                let body = self.body()?;
                Stmt::While { cond, span: t.span.merge(body.span), body }
            }
            Tok::For => self.for_stmt()?,
            Tok::Do => self.do_stmt()?,
            Tok::Switch => self.switch_stmt()?,
            Tok::Case | Tok::Default => {
                return Err(Diagnostic::error(t.span, format!("`{}` outside a `switch`", self.text(t.span))));
            }
            Tok::Return => {
                self.bump();
                let value = if self.at(Tok::Semi) { None } else { Some(Box::new(self.expr_without_comma()?)) };
                let semi = self.expect(Tok::Semi, "`;`")?;
                Stmt::Expr(Expr::Return { value, span: t.span.merge(semi.span) })
            }
            Tok::Break | Tok::Continue => {
                self.bump();
                let semi = self.expect(Tok::Semi, "`;`")?;
                let span = t.span.merge(semi.span);
                Stmt::Expr(if t.kind == Tok::Break {
                    Expr::Break { value: None, span }
                } else {
                    Expr::Continue { span }
                })
            }
            Tok::Directive => return Err(unsupported(t.span, "a `#` line")),
            Tok::Else => return Err(Diagnostic::error(t.span, "`else` without an `if`")),
            Tok::Typedef => return Err(Diagnostic::error(t.span, "a `typedef` is declared at the top level only")),
            _ if self.at_type() => {
                let mut read = self.decl()?;
                let semi = self.expect(Tok::Semi, "`;`")?;
                if let Some(last) = read.pop() {
                    read.push(through(last, semi.span));
                }
                return Ok(read);
            }
            Tok::Reserved => return Err(unsupported(t.span, &format!("`{}`", self.text(t.span)))),
            _ => {
                let s = self.simple()?;
                let semi = self.expect(Tok::Semi, "`;`")?;
                through(s, semi.span)
            }
        };
        Ok(vec![s])
    }

    fn if_stmt(&mut self) -> PResult<Stmt> {
        let kw = self.bump();
        self.expect(Tok::LParen, "`(` after `if`")?;
        let cond = self.expr_without_comma()?;
        self.expect(Tok::RParen, "`)`")?;
        let then_blk = self.body()?;
        let else_blk = if self.eat(Tok::Else).is_some() { Some(self.body()?) } else { None };
        let end = else_blk.as_ref().map_or(then_blk.span, |b| b.span);
        Ok(Stmt::Expr(Expr::If { cond: Box::new(cond), then_blk, else_blk, else_if: false, span: kw.span.merge(end) }))
    }

    /// `for (init; cond; step) body`, each clause optional.
    fn for_stmt(&mut self) -> PResult<Stmt> {
        let kw = self.bump();
        self.expect(Tok::LParen, "`(` after `for`")?;
        let init = if self.at(Tok::Semi) {
            Vec::new()
        } else if self.at_type() {
            self.decl()?
        } else {
            vec![self.simple()?]
        };
        self.expect(Tok::Semi, "`;`")?;
        let cond = if self.at(Tok::Semi) { None } else { Some(self.expr_without_comma()?) };
        self.expect(Tok::Semi, "`;`")?;
        let step = if self.at(Tok::RParen) {
            None
        } else if self.at_type() {
            return Err(Diagnostic::error(self.peek().span, "a `for` step cannot declare a variable"));
        } else {
            Some(Box::new(self.simple()?))
        };
        self.expect(Tok::RParen, "`)`")?;
        let body = self.body()?;
        Ok(Stmt::StepLoop { init, cond, step, span: kw.span.merge(body.span), body, body_first: false })
    }

    /// `do body while (cond);`: a `StepLoop` whose body runs before the first test.
    fn do_stmt(&mut self) -> PResult<Stmt> {
        let kw = self.bump();
        let body = self.body()?;
        self.expect(Tok::While, "`while` after the body of `do`")?;
        self.expect(Tok::LParen, "`(` after `while`")?;
        let cond = self.expr_without_comma()?;
        self.expect(Tok::RParen, "`)`")?;
        let semi = self.expect(Tok::Semi, "`;`")?;
        Ok(Stmt::StepLoop {
            init: Vec::new(),
            cond: Some(cond),
            step: None,
            body,
            span: kw.span.merge(semi.span),
            body_first: true,
        })
    }

    /// `T a = value` or `T a = value, b = value`, without its `;`: one `Let` for each name, in order, so
    /// each value sees the names before it. A name after the first writes no type of its own, so its
    /// type is `T` again at no width, the span holding one mention of `T`.
    fn decl(&mut self) -> PResult<Vec<Stmt>> {
        let start = self.peek().span.start;
        let ty = self.ty()?;
        let mut read = Vec::new();
        loop {
            if let Some(star) = self.eat(Tok::Star) {
                return Err(Diagnostic::error(
                    star.span,
                    format!("{}{}", unsupported_text("a pointer"), string_hint(&ty)),
                ));
            }
            let name = self.expect(Tok::Ident, "a variable name")?;
            self.not_a_declared_name(name);
            let t = self.peek();
            match t.kind {
                Tok::Assign => {
                    self.bump();
                }
                Tok::LBracket => return Err(unsupported_hint(t.span, "an array", string_hint(&ty))),
                Tok::LParen => {
                    return Err(Diagnostic::error(name.span, "a function is declared at the top level only"));
                }
                Tok::Semi | Tok::Comma => {
                    return Err(Diagnostic::error(name.span, "a declaration needs an initial value: `T x = e;`"));
                }
                _ => {
                    self.expect(Tok::Assign, "`=`")?;
                }
            }
            let (ty, start) =
                if read.is_empty() { (ty.clone(), start) } else { (unwritten(&ty, name.span.start), name.span.start) };
            let value = self.init(Some(&ty))?;
            let span = Span::new(start, value.span().end);
            read.push(Stmt::Let {
                name: self.text(name.span).to_string(),
                mutable: false,
                value,
                name_span: name.span,
                span,
                ty: Some(ty),
            });
            if self.eat(Tok::Comma).is_none() {
                return Ok(read);
            }
        }
    }

    /// An assignment, an increment or decrement, or an expression, without its `;`.
    fn simple(&mut self) -> PResult<Stmt> {
        let s = self.simple_inner()?;
        if let Some(c) = self.eat(Tok::Comma) {
            return Err(unsupported(c.span, "the comma operator"));
        }
        Ok(s)
    }

    fn simple_inner(&mut self) -> PResult<Stmt> {
        let t = self.peek();
        if matches!(t.kind, Tok::PlusPlus | Tok::MinusMinus) {
            self.bump();
            let name = self.expect(Tok::Ident, "a variable name")?;
            let path = self.path(name)?;
            return self.step_by_one(t, name, path);
        }
        if t.kind == Tok::Ident {
            // A stored-into name is `x` or a member path `x.a.b`; anything else is read as an expression.
            let mut ahead = 1;
            while self.peek_at(ahead).kind == Tok::Dot && self.peek_at(ahead + 1).kind == Tok::Ident {
                ahead += 2;
            }
            let next = self.peek_at(ahead);
            match next.kind {
                Tok::Assign | Tok::OpAssign(_) => {
                    self.bump();
                    let path = self.path(t)?;
                    self.bump();
                    let value = self.expr()?;
                    let op = if let Tok::OpAssign(op) = next.kind { Some(op) } else { None };
                    let span = t.span.merge(value.span());
                    return Ok(Stmt::Assign {
                        target: self.text(t.span).to_string(),
                        path,
                        value,
                        op,
                        target_span: t.span,
                        span,
                    });
                }
                Tok::PlusPlus | Tok::MinusMinus => {
                    self.bump();
                    let path = self.path(t)?;
                    self.bump();
                    return self.step_by_one(next, t, path);
                }
                Tok::Bitwise if self.text(next.span).ends_with('=') => {
                    let op = self.text(next.span);
                    return Err(unsupported(next.span, &format!("the bitwise operator `{op}`")));
                }
                _ => {}
            }
        }
        Ok(Stmt::Expr(self.expr()?))
    }

    /// The members after a stored-into `name`, the `.` before each taken: `[a, b]` for `x.a.b`. An
    /// enumerator is a constant, so it is refused here.
    fn path(&mut self, name: Token) -> PResult<Vec<Param>> {
        let text = self.text(name.span);
        if let Some(e) = self.consts.get(text) {
            let msg = format!("`{text}` is an enumerator of {} and cannot be assigned", e.owner_text());
            return Err(Diagnostic::error(name.span, msg));
        }
        let mut path = Vec::new();
        // Rebuilding a field path recurses once per member. Reserve the root's level as a read does.
        let mut depth = self.depth + 1;
        while self.eat(Tok::Dot).is_some() {
            let member = self.expect(Tok::Ident, "a member name after `.`")?;
            if depth >= self.depth_limit {
                return Err(Diagnostic::error(member.span, "field path nested too deeply"));
            }
            depth += 1;
            path.push(Param { name: self.text(member.span).to_string(), span: member.span, ty: None, pattern: None });
        }
        Ok(path)
    }

    /// `x++`, `++x`, `x--` or `--x`, `x` maybe a member path: `x += 1` or `x -= 1`, the `1` at the
    /// operator.
    fn step_by_one(&self, op: Token, name: Token, path: Vec<Param>) -> PResult<Stmt> {
        if self.binary_op().is_some() || self.refused_infix(self.peek()).is_some() || self.at(Tok::Question) {
            return Err(self.statement_only(op));
        }
        let bin = if op.kind == Tok::PlusPlus { BinOp::Add } else { BinOp::Sub };
        let target = path.last().map_or(name.span, |m| name.span.merge(m.span));
        Ok(Stmt::Assign {
            target: self.text(name.span).to_string(),
            path,
            value: Expr::Nat { value: 1, span: op.span },
            op: Some(bin),
            target_span: name.span,
            span: op.span.merge(target),
        })
    }

    /// `switch (e) { case 1: case A: …; break; default: … }`: a `Match` on `e`, a `nat`, with an arm for
    /// each section in source order, stacked labels an `Or`, and `default`, or an empty wildcard just
    /// before the `}`, last. Each section but the last ends in `break;`, dropped here, or leaves on
    /// every path; any other `break` that would leave the `switch` is refused.
    fn switch_stmt(&mut self) -> PResult<Stmt> {
        self.with_expanded_depth("`switch` nested too deeply", Self::switch_inner)
    }

    fn with_expanded_depth<T>(&mut self, message: &str, parse: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        if self.depth >= MAX_EXPANDED_DEPTH {
            return Err(Diagnostic::error(self.peek().span, message));
        }
        let outer = std::mem::replace(&mut self.depth_limit, MAX_EXPANDED_DEPTH);
        let result = parse(self);
        self.depth_limit = outer;
        result
    }

    fn switch_inner(&mut self) -> PResult<Stmt> {
        let kw = self.bump();
        self.expect(Tok::LParen, "`(` after `switch`")?;
        let scrutinee = self.expr_without_comma()?;
        self.expect(Tok::RParen, "`)`")?;
        let open = self.expect(Tok::LBrace, "`{`")?;
        self.descend();
        if self.depth > self.depth_limit {
            self.depth -= 1;
            return Err(Diagnostic::error(open.span, "block nested too deeply"));
        }
        let mut sections: Vec<Section> = Vec::new();
        let mut seen: HashSet<i128> = HashSet::new();
        let mut default: Option<Span> = None;
        while !self.at(Tok::RBrace) && !self.at(Tok::Eof) {
            let t = self.peek();
            if !matches!(t.kind, Tok::Case | Tok::Default) {
                // A bare `;` separates labels and can follow a `break`, even though it does no work.
                let mut read = Vec::new();
                self.stmt(&mut read);
                if read.is_empty() {
                    let span = t.span;
                    let block = Box::new(Block { stmts: Vec::new(), tail: None, span });
                    read.push(Stmt::Expr(Expr::Block { block, span }));
                }
                if let Some(section) = sections.last_mut() {
                    for s in read {
                        section.span = if section.stmts.is_empty() { s.span() } else { section.span.merge(s.span()) };
                        section.stmts.push(s);
                    }
                } else {
                    let span = read[0].span().merge(read[read.len() - 1].span());
                    self.record(Diagnostic::error(
                        span,
                        "a statement in a `switch` follows a `case` or `default` label",
                    ));
                }
                continue;
            }
            self.bump();
            let label = if t.kind == Tok::Default {
                if default.is_some() {
                    self.record(Diagnostic::error(t.span, "a `switch` has one `default`"));
                } else {
                    default = Some(t.span);
                }
                Label::Default
            } else {
                let pattern = self.case_label(&mut seen);
                Label::Case(pattern)
            };
            let colon = self.label_colon();
            let stacked = sections.last().filter(|s| s.stmts.is_empty());
            let mixes = stacked.is_some_and(|s| {
                s.labels.iter().any(|(_, l)| matches!(l, Label::Default)) || matches!(label, Label::Default)
            });
            if mixes {
                self.record(Diagnostic::error(t.span, "`default` takes a section of its own, without `case` labels"));
            }
            let at = Span::new(colon.end, colon.end);
            match sections.last_mut() {
                Some(section) if section.stmts.is_empty() => {
                    section.labels.push((t.span, label));
                    section.span = at;
                }
                _ => sections.push(Section { labels: vec![(t.span, label)], stmts: Vec::new(), span: at }),
            }
        }
        self.depth -= 1;
        let close = match self.expect(Tok::RBrace, "`}`") {
            Ok(t) => t.span,
            Err(d) => {
                if self.diags.last() != Some(&d) {
                    self.record(d);
                }
                Span::new(self.prev_end(), self.prev_end())
            }
        };
        let arms = self.switch_arms(sections, close);
        let span = kw.span.merge(close);
        Ok(Stmt::Expr(Expr::Match { scrutinee: Box::new(scrutinee), arms, form: MatchForm::Switch, span }))
    }

    /// The arms of a `switch` from its sections: fall-through checked in source order, before `default`
    /// moves last, each section's final `break;` dropped, and an empty wildcard just before the `}` at
    /// `close` when no section is `default`.
    fn switch_arms(&mut self, sections: Vec<Section>, close: Span) -> Vec<MatchArm> {
        let last = sections.len().saturating_sub(1);
        let mut arms = Vec::new();
        let mut default_arm = None;
        for (i, mut section) in sections.into_iter().enumerate() {
            if matches!(section.stmts.last(), Some(Stmt::Expr(Expr::Break { .. }))) {
                section.stmts.pop();
            } else if i < last && crate::exits::falls_through(&section.stmts) {
                let (kw, label) = &section.labels[0];
                let word = if matches!(label, Label::Default) { "default" } else { "case" };
                self.record(Diagnostic::error(
                    *kw,
                    format!("this `{word}` falls through to the next; end it with `break;`"),
                ));
            }
            let mut breaks = Vec::new();
            switch_breaks(&section.stmts, &mut breaks);
            for at in breaks {
                self.record(Diagnostic::error(at, "`break` in a `switch` must be the last statement of its `case`"));
            }
            let body_span = section.span;
            let first = section.labels[0].0;
            let block = Block { stmts: section.stmts, tail: None, span: body_span };
            let body = Expr::Block { block: Box::new(block), span: body_span };
            let arm_span = first.merge(body_span);
            if let Some((kw, _)) = section.labels.iter().find(|(_, l)| matches!(l, Label::Default)) {
                let arm = MatchArm {
                    pattern: Pattern { kind: PatternKind::Wildcard, span: *kw },
                    guard: None,
                    body,
                    span: arm_span,
                };
                if default_arm.is_none() {
                    default_arm = Some(arm);
                } else {
                    arms.push(arm);
                }
                continue;
            }
            let mut pats: Vec<Pattern> = section
                .labels
                .into_iter()
                .filter_map(|(_, l)| match l {
                    Label::Case(p) => p,
                    Label::Default => None,
                })
                .collect();
            let pattern = match pats.len() {
                0 => continue,
                1 => pats.remove(0),
                _ => {
                    let span = pats[0].span.merge(pats[pats.len() - 1].span);
                    Pattern { kind: PatternKind::Or(pats), span }
                }
            };
            arms.push(MatchArm { pattern, guard: None, body, span: arm_span });
        }
        arms.push(default_arm.unwrap_or_else(|| {
            // No `default`: an arm that does nothing, of no width just before the `}`.
            let at = Span::new(close.start, close.start);
            let block = Block { stmts: Vec::new(), tail: None, span: at };
            let body = Expr::Block { block: Box::new(block), span: at };
            MatchArm { pattern: Pattern { kind: PatternKind::Wildcard, span: at }, guard: None, body, span: at }
        }));
        arms
    }

    /// The value after `case`: a decimal number, a character or an enumerator, each once in a `switch`.
    /// `None` once refused, the refusal recorded.
    fn case_label(&mut self, seen: &mut HashSet<i128>) -> Option<Pattern> {
        let first = self.peek();
        let second = self.peek_at(1);
        let end = self.pos + 1;
        let neg_end = self.pos + 2;
        let label = match self.expr() {
            // A character's value is its code, which its token does not spell in digits.
            Ok(Expr::Nat { value, span }) if self.pos == end && first.kind == Tok::Char => {
                Pattern { kind: PatternKind::Nat(value), span }
            }
            Ok(Expr::Nat { span, .. }) if self.pos == end => match self.checked_decimal(first) {
                Ok(value) => Pattern { kind: PatternKind::Nat(value), span },
                Err(d) => {
                    self.record(d);
                    return None;
                }
            },
            Ok(Expr::Neg { ref operand, span })
                if self.pos == neg_end
                    && first.kind == Tok::Minus
                    && matches!(second.kind, Tok::Nat(_))
                    && matches!(operand.as_ref(), Expr::Nat { .. }) =>
            {
                match self.checked_signed_decimal(Some(first), second) {
                    Ok(value) => Pattern { kind: PatternKind::Int(value), span },
                    Err(d) => {
                        self.record(d);
                        return None;
                    }
                }
            }
            // A refused character, reported by the lexer.
            Ok(Expr::Error { .. }) if self.pos == end => return None,
            Ok(Expr::IntConst { ref name, value, span }) if self.pos == end => {
                Pattern { kind: PatternKind::IntConst { name: name.clone(), value }, span }
            }
            Ok(_) => {
                let span = Span::new(first.span.start, self.prev_end());
                self.record(Diagnostic::error(span, "a `case` label is a number, a character or an enumerator"));
                return None;
            }
            Err(d) => {
                self.record(d);
                return None;
            }
        };
        let value = match label.kind {
            PatternKind::Nat(value) => i128::from(value),
            PatternKind::Int(value) | PatternKind::IntConst { value, .. } => i128::from(value),
            _ => return None,
        };
        if !seen.insert(value) {
            self.record(Diagnostic::error(label.span, format!("duplicate `case` value `{value}`")));
        }
        Some(label)
    }

    /// The `:` after a label, its span; one missing is reported and the rest of the label skipped.
    fn label_colon(&mut self) -> Span {
        if let Some(c) = self.eat(Tok::Colon) {
            return c.span;
        }
        let t = self.peek();
        let found =
            if t.kind == Tok::Eof { "the end of the file".to_string() } else { format!("`{}`", self.text(t.span)) };
        self.record(Diagnostic::error(t.span, format!("expected `:` after the label, found {found}")));
        while !matches!(self.peek().kind, Tok::Colon | Tok::Case | Tok::Default | Tok::RBrace | Tok::Semi | Tok::Eof) {
            self.bump();
        }
        self.eat(Tok::Colon).map_or(Span::new(self.prev_end(), self.prev_end()), |c| c.span)
    }

    fn statement_only(&self, t: Token) -> Diagnostic {
        Diagnostic::error(t.span, format!("`{}` is a statement here, not an expression", self.text(t.span)))
    }

    /// An expression outside the argument and list positions where comma is a separator.
    fn expr_without_comma(&mut self) -> PResult<Expr> {
        let expr = self.expr()?;
        if let Some(comma) = self.eat(Tok::Comma) {
            return Err(unsupported(comma.span, "the comma operator"));
        }
        Ok(expr)
    }

    // Expressions, loosest first: `?:`, `||`, `&&`, `== !=`, `< <= > >=`, `+ -`, `* / %`, then prefix `!`.

    fn expr(&mut self) -> PResult<Expr> {
        self.descend();
        let r = if self.depth > self.depth_limit {
            Err(Diagnostic::error(self.peek().span, "expression nested too deeply"))
        } else {
            self.binary(0).and_then(|e| if self.at(Tok::Question) { self.conditional(e) } else { Ok(e) })
        };
        self.depth -= 1;
        let e = r?;
        let t = self.peek();
        match t.kind {
            Tok::Assign | Tok::OpAssign(_) | Tok::PlusPlus | Tok::MinusMinus => Err(self.statement_only(t)),
            _ => Ok(e),
        }
    }

    /// `cond ? a : b`, its `?` at the cursor: an `if` whose blocks hold only a tail, so only the chosen
    /// value runs. It counts two levels against the nesting cap, as an `if` and its block do, and its
    /// second value is read by `expr`, so a chain groups to the right.
    fn conditional(&mut self, cond: Expr) -> PResult<Expr> {
        self.bump();
        self.descend();
        let r = if self.depth > self.depth_limit {
            Err(Diagnostic::error(self.peek().span, "expression nested too deeply"))
        } else {
            self.expr().and_then(|first| {
                self.expect(Tok::Colon, "`:` after the first value of `?:`")?;
                Ok((first, self.expr()?))
            })
        };
        self.depth -= 1;
        let (first, second) = r?;
        let tail = |e: Expr| {
            let span = e.span();
            Block { stmts: Vec::new(), tail: Some(Box::new(e)), span }
        };
        let span = cond.span().merge(second.span());
        Ok(Expr::If { cond: Box::new(cond), then_blk: tail(first), else_blk: Some(tail(second)), else_if: false, span })
    }

    /// The operator at the cursor, its level (0 loosest) and the tokens it takes.
    fn binary_op(&self) -> Option<(BinOp, u8)> {
        let t = self.peek();
        Some(match t.kind {
            Tok::OrOr => (BinOp::Or, 0),
            Tok::AndAnd => (BinOp::And, 1),
            Tok::EqEq => (BinOp::Eq, 2),
            Tok::Ne => (BinOp::Ne, 2),
            Tok::Lt => (BinOp::Lt, 3),
            Tok::Le => (BinOp::Le, 3),
            Tok::Gt => (BinOp::Gt, 3),
            Tok::Ge => (BinOp::Ge, 3),
            Tok::Plus => (BinOp::Add, 4),
            Tok::Minus => (BinOp::Sub, 4),
            Tok::Star => (BinOp::Mul, 5),
            Tok::Slash => (BinOp::Div, 5),
            Tok::Percent => (BinOp::Mod, 5),
            _ => return None,
        })
    }

    /// Left-associative precedence climbing from `min`. A loop per level, so a long chain at one level
    /// costs no stack.
    fn binary(&mut self, min: u8) -> PResult<Expr> {
        let mut lhs = if min > 5 { self.prefix()? } else { self.binary(min + 1)? };
        loop {
            let t = self.peek();
            if let Some(d) = self.refused_infix(t) {
                return Err(d);
            }
            let Some((op, level)) = self.binary_op() else { return Ok(lhs) };
            if level != min {
                return Ok(lhs);
            }
            self.bump();
            let rhs = if min >= 5 { self.prefix()? } else { self.binary(min + 1)? };
            let span = lhs.span().merge(rhs.span());
            lhs = Expr::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs), span };
        }
    }

    /// An infix C operator this front-end refuses, by what it is.
    fn refused_infix(&self, t: Token) -> Option<Diagnostic> {
        match t.kind {
            Tok::Amp | Tok::Bitwise => {
                Some(unsupported(t.span, &format!("the bitwise operator `{}`", self.text(t.span))))
            }
            // `>>` and `>>=` lex as `>` touching `>` or `>=`, so `list<list<nat>>` still closes.
            Tok::Gt
                if matches!(self.peek_at(1).kind, Tok::Gt | Tok::Ge) && self.peek_at(1).span.start == t.span.end =>
            {
                let span = t.span.merge(self.peek_at(1).span);
                Some(unsupported(span, &format!("the bitwise operator `{}`", self.text(span))))
            }
            Tok::LBracket => Some(unsupported(t.span, "an array")),
            Tok::Arrow => Some(unsupported(t.span, "`->`")),
            _ => None,
        }
    }

    fn unary_operand(&mut self) -> PResult<Expr> {
        self.descend();
        let r = if self.depth > self.depth_limit {
            Err(Diagnostic::error(self.peek().span, "expression nested too deeply"))
        } else {
            self.prefix()
        };
        self.depth -= 1;
        r
    }

    fn prefix(&mut self) -> PResult<Expr> {
        let t = self.peek();
        match t.kind {
            Tok::Bang => {
                self.bump();
                let operand = self.unary_operand()?;
                let span = t.span.merge(operand.span());
                Ok(Expr::Not { operand: Box::new(operand), span })
            }
            Tok::Minus => {
                self.bump();
                let operand = self.unary_operand()?;
                let span = t.span.merge(self.tokens[self.pos - 1].span);
                Ok(Expr::Neg { operand: Box::new(operand), span })
            }
            // Only `(int)e` and `(nat)e` are casts; a following `{` stays refused in `primary`.
            Tok::LParen
                if matches!(self.peek_at(1).kind, Tok::IntTy | Tok::NatTy)
                    && self.peek_at(2).kind == Tok::RParen
                    && self.peek_at(3).kind != Tok::LBrace =>
            {
                self.bump();
                let ty_tok = self.bump();
                self.bump();
                let target = if ty_tok.kind == Tok::IntTy { CastTarget::Int } else { CastTarget::Nat };
                let operand = self.unary_operand()?;
                let span = t.span.merge(self.tokens[self.pos - 1].span);
                Ok(Expr::Cast { target, operand: Box::new(operand), span })
            }
            Tok::Plus => Err(unsupported(t.span, "unary `+`")),
            Tok::Star => Err(unsupported(t.span, "a pointer")),
            Tok::Amp => Err(unsupported(t.span, "taking an address with `&`")),
            Tok::Bitwise => Err(unsupported(t.span, &format!("the bitwise operator `{}`", self.text(t.span)))),
            Tok::PlusPlus | Tok::MinusMinus => Err(self.statement_only(t)),
            _ => self.postfix(),
        }
    }

    /// One level deeper. Every tree level a recursive pass descends into inside an expression costs a parse
    /// level here, so `height` rises with it. An assignment path is counted apart: it is a statement, and no
    /// rxC expression holds one.
    fn descend(&mut self) {
        self.depth += 1;
        self.height = self.height.max(self.depth);
    }

    /// A primary and the members read from it, `e.a.b`, each counted against the nesting cap as the
    /// type checker walks them, **ON TOP OF THE PRIMARY'S HEIGHT**: every tree level a recursive pass
    /// descends into costs a parse level while it is parsed, so `height` after the primary is where its
    /// tree ends, and charged from there `((p.a…).a…).a…` cannot stack chains that each fit into a
    /// spine past the cap. The levels are given back when the chain ends, and its height folds into the
    /// enclosing one.
    fn postfix(&mut self) -> PResult<Expr> {
        let (depth, height) = (self.depth, self.height);
        self.height = depth;
        let r = self.postfix_inner();
        self.depth = depth;
        self.height = height.max(self.height);
        r
    }

    fn postfix_inner(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        self.depth = self.height;
        loop {
            if self.eat(Tok::Dot).is_none() {
                break Ok(e);
            }
            self.descend();
            if self.depth > self.depth_limit {
                break Err(Diagnostic::error(self.peek().span, "expression nested too deeply"));
            }
            let member = match self.expect(Tok::Ident, "a member name after `.`") {
                Ok(m) => m,
                Err(d) => break Err(d),
            };
            let span = e.span().merge(member.span);
            e = Expr::Field {
                recv: Box::new(e),
                name: self.text(member.span).to_string(),
                name_span: member.span,
                span,
            };
            if let Some(call) = self.eat(Tok::LParen) {
                break Err(Diagnostic::error(call.span, "only a named function can be called"));
            }
        }
    }

    /// A value for a variable, member or list item of written type `ty`: where `ty` holds a struct, a
    /// `{ … }` is that struct's designated initializer or a list of them; anything else is an expression.
    fn init(&mut self, ty: Option<&TypeExpr>) -> PResult<Expr> {
        let Some(ty) = ty.filter(|ty| self.at(Tok::LBrace) && self.holds_struct(ty)) else { return self.expr() };
        self.with_expanded_depth("initializer nested too deeply", |p| p.init_typed(ty))
    }

    fn init_typed(&mut self, ty: &TypeExpr) -> PResult<Expr> {
        self.descend();
        let ty = self.typedef_target(ty).clone();
        let r = match &ty.kind {
            TypeExprKind::Named { name, args, .. } if name == "List" && args.len() == 1 => {
                let open_at = self.pos;
                let open = self.bump();
                let mut items = Vec::new();
                let mut r = Ok(());
                while !self.at(Tok::RBrace) {
                    match self.init(Some(&args[0])) {
                        Ok(item) => items.push(item),
                        Err(d) => {
                            r = Err(d);
                            break;
                        }
                    }
                    if self.eat(Tok::Comma).is_none() {
                        break;
                    }
                }
                r.and_then(|()| self.expect(Tok::RBrace, "`}` or `,`"))
                    .map(|close| Expr::List { items, span: open.span.merge(close.span) })
                    .inspect_err(|_| {
                        self.past_braces(open_at);
                    })
            }
            TypeExprKind::Named { name, .. } => {
                let at = self.peek().span.start;
                self.designated(name, Span::new(at, at), at)
            }
            _ => self.expr(),
        };
        self.depth -= 1;
        r
    }

    /// Whether the written type `ty` is a declared struct or a list that holds one, read through a typedef
    /// it names. Recursive over the written type, bounded by the parser's `MAX_PARSE_DEPTH`.
    fn holds_struct(&self, ty: &TypeExpr) -> bool {
        match &self.typedef_target(ty).kind {
            TypeExprKind::Named { name, args, .. } if name == "List" && args.len() == 1 => self.holds_struct(&args[0]),
            TypeExprKind::Named { name, args, .. } => args.is_empty() && self.is_struct(name),
            _ => false,
        }
    }

    /// Whether `name` is a struct's: its tag, or an untagged struct's typedef.
    fn is_struct(&self, name: &str) -> bool {
        self.tags.get(name) == Some(&TagKind::Struct) || self.untagged.get(name) == Some(&TagKind::Struct)
    }

    /// `{.x = e, .y = e}` at the cursor, a value of `struct tag`: `name_span` is the written tag's, or of no
    /// width where the declared type supplies it. The members are as written; type checking checks
    /// each is given once.
    fn designated(&mut self, tag: &str, name_span: Span, start: usize) -> PResult<Expr> {
        let open_at = self.pos;
        self.with_expanded_depth("initializer nested too deeply", |p| p.designated_inner(tag, name_span, start))
            .inspect_err(|_| {
                // Past the whole initializer, so the statement's own recovery resumes after it.
                if self.pos > open_at {
                    self.past_braces(open_at);
                }
            })
    }

    fn designated_inner(&mut self, tag: &str, name_span: Span, start: usize) -> PResult<Expr> {
        let open_at = self.pos;
        let open = self.expect(Tok::LBrace, "`{`")?;
        let types = self.members.get(tag).cloned().unwrap_or_default();
        let mut fields = Vec::new();
        while !self.at(Tok::RBrace) {
            if self.eat(Tok::Dot).is_none() {
                return Err(self.name_each_member(tag, open_at));
            }
            let member = self.expect(Tok::Ident, "a member name after `.`")?;
            match self.peek().kind {
                Tok::Dot => return Err(unsupported(self.peek().span, "a nested designator")),
                Tok::LBracket => return Err(unsupported(self.peek().span, "an array")),
                _ => {}
            }
            self.expect(Tok::Assign, "`=`")?;
            let name = self.text(member.span).to_string();
            let ty = types.iter().find(|(n, _)| *n == name).map(|(_, ty)| ty.clone());
            let value = self.init(ty.as_ref())?;
            fields.push(FieldInit { name, name_span: member.span, value, shorthand: false });
            if self.eat(Tok::Comma).is_none() {
                break;
            }
        }
        let close = self.expect(Tok::RBrace, "`}` or `,`")?;
        if fields.is_empty() {
            return Err(self.name_each_member(tag, open_at));
        }
        let span = Span::new(start, close.span.end).merge(open.span);
        Ok(Expr::RecordLit { name: tag.to_string(), name_span, fields, base: None, written: None, span })
    }

    /// The end of the braces opened by the `{` at token `open`, and the cursor moved past them, so a
    /// refused initializer is skipped whole.
    fn past_braces(&mut self, open: usize) -> Span {
        self.pos = open;
        let start = self.peek().span.start;
        let mut nest = 0usize;
        loop {
            match self.bump().kind {
                Tok::Eof => break,
                Tok::LBrace => nest += 1,
                Tok::RBrace => {
                    nest -= 1;
                    if nest == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
        Span::new(start, self.prev_end().max(start))
    }

    /// A struct's initializer that does not name each member, refused whole with the form it takes.
    fn name_each_member(&mut self, tag: &str, open: usize) -> Diagnostic {
        let span = self.past_braces(open);
        let names: Vec<_> = self
            .members
            .get(tag)
            .map(|ms| ms.iter().map(|(n, _)| format!(".{n} = …")).collect())
            .filter(|ns: &Vec<String>| !ns.is_empty())
            .unwrap_or_else(|| vec![".member = …".to_string()]);
        Diagnostic::error(span, format!("name each member: `{{{}}}`", names.join(", ")))
    }

    /// The characters of the literal `t`, each with its span, or `None` when the lexer refused it.
    fn literal(&self, t: Token) -> Option<Vec<(char, Span)>> {
        let scanned = crate::escape::scan_in(self.src, t.span.start, Language::C);
        let one = t.kind != Tok::Char || scanned.chars.len() == 1;
        (scanned.diags.is_empty() && one).then_some(scanned.chars)
    }

    /// Each character as its code, at its own span.
    fn codes(chars: &[(char, Span)]) -> Vec<Expr> {
        chars.iter().map(|(c, span)| Expr::Nat { value: u64::from(u32::from(*c)), span: *span }).collect()
    }

    /// The character or string literal `t`, already taken. A character is its code, as in C. A string is
    /// the list of its characters' codes, with no terminating zero, each item at the source that spells
    /// it, and the string literals right after it join it, as C joins them. A refused literal, reported
    /// by the lexer, stands as an error with no value.
    fn literal_expr(&mut self, t: Token) -> Expr {
        if t.kind == Tok::Char {
            return match self.literal(t).as_deref() {
                Some([(c, _)]) => Expr::Nat { value: u64::from(u32::from(*c)), span: t.span },
                _ => Expr::Error { span: t.span },
            };
        }
        let mut span = t.span;
        let mut items = self.literal(t).map(|chars| Self::codes(&chars));
        while let Some(next) = self.eat(Tok::Str) {
            span = span.merge(next.span);
            let more = self.literal(next).map(|chars| Self::codes(&chars));
            items = items.zip(more).map(|(mut items, more)| {
                items.extend(more);
                items
            });
        }
        items.map_or(Expr::Error { span }, |items| Expr::List { items, span })
    }

    /// `(struct t){ … }` or `(point){ … }` after the `(` at `open`: a compound literal, a struct's value
    /// anywhere an expression stands. `None` when the parentheses hold no such type.
    fn compound_literal(&mut self, open: Span) -> Option<PResult<Expr>> {
        // `(struct t){ … }`.
        if self.at(Tok::Struct)
            && self.peek_at(1).kind == Tok::Ident
            && self.peek_at(2).kind == Tok::RParen
            && self.peek_at(3).kind == Tok::LBrace
        {
            return Some(self.with_expanded_depth("initializer nested too deeply", |p| {
                let ty = p.ty()?;
                p.bump();
                let TypeExprKind::Named { name, name_span, .. } = ty.kind else {
                    return Err(unsupported(open, "a cast"));
                };
                p.designated(&name, name_span, open.start)
            }));
        }
        // `(point){ … }`, through a typedef that names a struct.
        let alias = self.peek();
        if alias.kind == Tok::Ident
            && self.peek_at(1).kind == Tok::RParen
            && self.peek_at(2).kind == Tok::LBrace
            && let Some(TypeExprKind::Named { name, args, .. }) =
                self.typedefs.get(self.text(alias.span)).map(|ty| &ty.kind)
            && args.is_empty()
            && self.is_struct(name)
        {
            let name = name.clone();
            // The written name is the struct's own only when the typedef is its tag or names it
            // untagged; any other alias names its struct at no width, and is a mention of itself.
            let (name_span, written) = if name == self.text(alias.span) {
                (alias.span, None)
            } else {
                let kind = TypeExprKind::Named {
                    name: self.text(alias.span).to_string(),
                    name_span: alias.span,
                    args: Vec::new(),
                };
                (Span::new(alias.span.start, alias.span.start), Some(TypeExpr { kind, span: alias.span }))
            };
            return Some(self.with_expanded_depth("initializer nested too deeply", |p| {
                p.bump();
                p.bump();
                let mut literal = p.designated(&name, name_span, open.start)?;
                if let Expr::RecordLit { written: slot, .. } = &mut literal {
                    *slot = written;
                }
                Ok(literal)
            }));
        }
        None
    }

    fn primary(&mut self) -> PResult<Expr> {
        let t = self.peek();
        // Leave closing delimiters for the enclosing statement's recovery.
        if !matches!(t.kind, Tok::Semi | Tok::RBrace | Tok::RParen | Tok::Comma | Tok::RBracket) {
            self.bump();
        }
        match t.kind {
            Tok::Nat(value) => Ok(Expr::Nat { value, span: t.span }),
            Tok::True | Tok::False => Ok(Expr::Bool { value: t.kind == Tok::True, span: t.span }),
            Tok::Ident => {
                let name = self.text(t.span);
                if self.typedefs.contains_key(name) {
                    return Err(Diagnostic::error(t.span, format!("a type cannot stand in an expression: `{name}`")));
                }
                if let Some(e) = self.consts.get(name) {
                    if self.at(Tok::LParen) {
                        let msg = format!("`{name}` is an enumerator of {}, not a function", e.owner_text());
                        return Err(Diagnostic::error(t.span, msg));
                    }
                    return Ok(Expr::IntConst { name: name.to_string(), value: e.value, span: t.span });
                }
                let var = Expr::Var { name: name.to_string(), span: t.span };
                if !self.at(Tok::LParen) {
                    return Ok(var);
                }
                self.bump();
                let mut args = Vec::new();
                if !self.at(Tok::RParen) {
                    loop {
                        args.push(self.expr()?);
                        if self.eat(Tok::Comma).is_none() {
                            break;
                        }
                    }
                }
                let close = self.expect(Tok::RParen, "`)` or `,`")?;
                let call = Expr::Call { callee: Box::new(var), args, span: t.span.merge(close.span) };
                if let Some(again) = self.eat(Tok::LParen) {
                    return Err(Diagnostic::error(again.span, "only a named function can be called"));
                }
                Ok(call)
            }
            Tok::LParen => {
                if let Some(literal) = self.compound_literal(t.span) {
                    return literal;
                }
                if self.at_type() {
                    return Err(unsupported(self.peek().span, "a cast"));
                }
                let e = self.expr_without_comma()?;
                self.expect(Tok::RParen, "`)`")?;
                if let Some(call) = self.eat(Tok::LParen) {
                    return Err(Diagnostic::error(call.span, "only a named function can be called"));
                }
                Ok(e)
            }
            Tok::LBrace => {
                if self.at(Tok::Dot) {
                    let span = self.past_braces(self.pos - 1);
                    return Err(Diagnostic::error(span, "this initializer needs its type: write `(struct name){…}`"));
                }
                let mut items = Vec::new();
                if !self.at(Tok::RBrace) {
                    loop {
                        items.push(self.expr()?);
                        if self.eat(Tok::Comma).is_none() {
                            break;
                        }
                    }
                }
                let close = self.expect(Tok::RBrace, "`}` or `,`")?;
                Ok(Expr::List { items, span: t.span.merge(close.span) })
            }
            Tok::Char | Tok::Str => Ok(self.literal_expr(t)),
            Tok::NatTy | Tok::IntTy | Tok::CharTy | Tok::BoolTy | Tok::ListTy | Tok::Void => {
                Err(Diagnostic::error(t.span, format!("a type cannot stand in an expression: `{}`", self.text(t.span))))
            }
            Tok::Reserved => Err(unsupported(t.span, &format!("`{}`", self.text(t.span)))),
            Tok::Eof => Err(Diagnostic::error(t.span, "expected an expression, found the end of the file")),
            _ => Err(Diagnostic::error(t.span, format!("expected an expression, found `{}`", self.text(t.span)))),
        }
    }
}

/// The span of each `break` in `stmts` that would leave the `switch` they stand in: one in a nested
/// loop leaves that loop, and a nested `switch`, already a `Match`, has had its own taken. Recursive
/// over nested blocks, bounded by the parser's `MAX_PARSE_DEPTH`.
fn switch_breaks(stmts: &[Stmt], out: &mut Vec<Span>) {
    for s in stmts {
        let Stmt::Expr(e) = s else { continue };
        match e {
            Expr::Break { span, .. } => out.push(*span),
            Expr::If { then_blk, else_blk, .. } => {
                switch_breaks(&then_blk.stmts, out);
                if let Some(b) = else_blk {
                    switch_breaks(&b.stmts, out);
                }
            }
            Expr::Block { block, .. } => switch_breaks(&block.stmts, out),
            _ => {}
        }
    }
}

/// `ty` written again where no source writes it: every span at no width at `at`.
fn unwritten(ty: &TypeExpr, at: usize) -> TypeExpr {
    let none = Span::new(at, at);
    let kind = match &ty.kind {
        TypeExprKind::Named { name, args, .. } => TypeExprKind::Named {
            name: name.clone(),
            name_span: none,
            args: args.iter().map(|a| unwritten(a, at)).collect(),
        },
        TypeExprKind::Tuple(items) => TypeExprKind::Tuple(items.iter().map(|a| unwritten(a, at)).collect()),
        TypeExprKind::Fun { params, ret } => TypeExprKind::Fun {
            params: params.iter().map(|a| unwritten(a, at)).collect(),
            ret: Box::new(unwritten(ret, at)),
        },
        TypeExprKind::Infer => TypeExprKind::Infer,
    };
    TypeExpr { kind, span: none }
}

/// `s` with its span carried through `end`, the `;` that closes it.
fn through(s: Stmt, end: Span) -> Stmt {
    match s {
        Stmt::Let { name, mutable, value, name_span, span, ty } => {
            Stmt::Let { name, mutable, value, name_span, span: span.merge(end), ty }
        }
        Stmt::Assign { target, path, value, op, target_span, span } => {
            Stmt::Assign { target, path, value, op, target_span, span: span.merge(end) }
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use crate::language::{Language, ParseFor};
    use crate::value::Value;

    /// The messages `src`'s parse reports, each with the text its span covers.
    fn refusals(src: &str) -> Vec<(String, &str)> {
        super::parse(src).diags.into_iter().map(|d| (d.message, &src[d.span.start..d.span.end])).collect()
    }

    fn value(src: &str) -> Value {
        crate::run_in(Language::C, src).unwrap_or_else(|e| panic!("{src}: {e:?}"))
    }

    fn static_messages(src: &str) -> Vec<String> {
        match crate::run_in(Language::C, src) {
            Err(crate::RunError::Static(ds)) => ds.into_iter().map(|d| d.message).collect(),
            other => panic!("{src} was not refused before it ran: {other:?}"),
        }
    }

    #[test]
    fn each_statement_form_runs() {
        for (src, want) in [
            ("nat main() { nat x = 5; x -= 2; x *= 3; x /= 2; x %= 3; return x; }", Value::Nat(1)),
            ("nat main() { nat k = 0; --k; k--; return k; }", Value::Nat(0)),
            ("nat main() { nat k = 1; ++k; k++; return k; }", Value::Nat(3)),
            ("nat main() { nat x = 0; if (x == 0) x = 1; else x = 2; return x; }", Value::Nat(1)),
            ("nat main() { nat x = 0; if (x == 1) x = 1; else if (x == 0) x = 2; return x; }", Value::Nat(2)),
            ("nat main() { nat x = 3; if (x == 0) { x = 1; } return x; }", Value::Nat(3)),
            ("nat main() { nat n = 0; while (n < 4) n++; return n; }", Value::Nat(4)),
            ("nat main() { nat s = 0; for (nat i = 0; i < 4; ++i) s += i; return s; }", Value::Nat(6)),
            ("nat main() { nat i = 0; for (i = 2; i < 5; i += 2) { } return i; }", Value::Nat(6)),
            ("nat main() { nat n = 0; while (true) { n++; if (n < 2) continue; break; } return n; }", Value::Nat(2)),
            ("nat main() { ; { nat y = 1; y++; } ; head({1}); return 2; }", Value::Nat(2)),
            (
                "list<list<nat>> main() { return {{1}, {}}; }",
                value("list<list<nat>> main() { return cons({1}, cons({}, {})); }"),
            ),
            ("nat main() { // a line\n return /* a block, not /* nested */ 7; }", Value::Nat(7)),
            ("nat main() { return twice(2); } nat twice(nat n) { return n + n; }", Value::Nat(4)),
        ] {
            assert_eq!(value(src), want, "{src}");
        }
    }

    #[test]
    fn a_missing_return_value_is_void_and_mismatches() {
        for src in ["nat main() { return; }", "nat main() { }"] {
            assert_eq!(static_messages(src), ["type mismatch: expected `nat`, found `void`"], "{src}");
        }
    }

    /// `==` binds looser than `<`: read the other way, `true == 1` mismatches before `< 2` is reached.
    #[test]
    fn equality_binds_looser_than_comparison() {
        assert_eq!(value("bool main() { return true == 1 < 2; }"), Value::Bool(true));
    }

    #[test]
    fn binary_levels_and_associativity() {
        for (src, want) in [
            ("nat main() { return 1 + 2 * 3; }", Value::Nat(7)),
            ("nat main() { return 10 - 3 - 2; }", Value::Nat(5)),
            ("nat main() { return 12 / 3 / 2; }", Value::Nat(2)),
            ("bool main() { return true || false && false; }", Value::Bool(true)),
            ("bool main() { return !false && false; }", Value::Bool(false)),
            ("bool main() { return 1 + 1 == 2 && 3 > 2; }", Value::Bool(true)),
        ] {
            assert_eq!(value(src), want, "{src}");
        }
    }

    #[test]
    fn each_refusal_is_at_its_construct() {
        let unsupported = |what: &str| format!("{what} is not supported in rxC");
        for (src, message, at) in [
            (
                "nat main() { short x = 1; return x; }",
                "`short` is not supported in rxC: use `int` or `nat`".to_string(),
                "short",
            ),
            ("void f() { } nat main() { return 1; }", unsupported("`void`"), "void"),
            ("nat main() { nat *p = 0; return 1; }", unsupported("a pointer"), "*"),
            ("nat main() { nat x = 1; return &x; }", unsupported("taking an address with `&`"), "&"),
            ("nat main() { nat a[3] = 0; return 1; }", unsupported("an array"), "["),
            ("union u { nat x; }; nat main() { return 1; }", unsupported("`union`"), "union"),
            (
                "nat main() { typedef nat n; return 1; }",
                "a `typedef` is declared at the top level only".to_string(),
                "typedef",
            ),
            ("typedef nat a, b; nat main() { return 1; }", unsupported("declaring more than one typedef at once"), ","),
            ("nat main() { goto l; return 1; }", unsupported("`goto`"), "goto"),
            ("nat main() { return sizeof(nat); }", unsupported("`sizeof`"), "sizeof"),
            ("#include <x>\nnat main() { return 1; }", unsupported("a `#` line"), "#include <x>"),
            (
                "nat main() { return '\\0'; }",
                "`\\0` is not supported in rxC: a string has no terminating zero".to_string(),
                "\\0",
            ),
            (
                "nat main() { return '\\101'; }",
                "octal, hex and unicode escapes are not supported in rxC".to_string(),
                "\\101",
            ),
            (
                "nat main() { return '\\x41'; }",
                "octal, hex and unicode escapes are not supported in rxC".to_string(),
                "\\x41",
            ),
            (
                "nat main() { return '\\u0041'; }",
                "octal, hex and unicode escapes are not supported in rxC".to_string(),
                "\\u0041",
            ),
            (
                "nat main() { return 'é'; }",
                "`é` is not an ASCII character, so its value in C depends on the compiler".to_string(),
                "é",
            ),
            ("nat main() { return '\\q'; }", "unknown character escape `\\q`".to_string(), "\\q"),
            ("nat main() { return ''; }", "empty character literal".to_string(), "''"),
            (
                "nat main() { return 'ab'; }",
                "a character literal holds one character; use `\"…\"` for a string".to_string(),
                "'ab'",
            ),
            ("nat main() { char *s = 0; return 1; }", unsupported("a pointer") + ": a string is a `list<char>`", "*"),
            ("nat main() { char s[3] = 0; return 1; }", unsupported("an array") + ": a string is a `list<char>`", "["),
            ("nat main() { string s = {}; return 1; }", unsupported("`string`") + ": use `list<char>`", "string"),
            (
                "nat main() { return true ? 1 2; }",
                "expected `:` after the first value of `?:`, found `2`".to_string(),
                "2",
            ),
            (
                "nat main() { do { } true; return 1; }",
                "expected `while` after the body of `do`, found `true`".to_string(),
                "true",
            ),
            ("nat main() { nat x = 1; x = 1, 2; return x; }", unsupported("the comma operator"), ","),
            ("nat main() { return +1; }", unsupported("unary `+`"), "+"),
            ("nat main() { return 1 | 2; }", unsupported("the bitwise operator `|`"), "|"),
            ("nat main() { return 1 >> 2; }", unsupported("the bitwise operator `>>`"), ">>"),
            ("nat main() { return ~1; }", unsupported("the bitwise operator `~`"), "~"),
            ("nat main() { nat x = 1; x &= 1; return x; }", unsupported("the bitwise operator `&=`"), "&="),
            ("nat main() { nat x = 1; return x = 2; }", "`=` is a statement here, not an expression".to_string(), "="),
            ("nat main() { nat x = 1; return x++; }", "`++` is a statement here, not an expression".to_string(), "++"),
            ("nat main() { nat x; return 1; }", "a declaration needs an initial value: `T x = e;`".to_string(), "x"),
            (
                "nat main() { nat x = 1, y; return x; }",
                "a declaration needs an initial value: `T x = e;`".to_string(),
                "y",
            ),
            ("nat f(nat n); nat main() { return 1; }", unsupported("a function prototype"), "nat f(nat n);"),
            ("nat g = 1; nat main() { return 1; }", unsupported("a global variable"), "g"),
            ("nat main() { return (bool) 1; }", unsupported("a cast"), "bool"),
            (
                "nat main() { for (nat i = 0; i < 1; nat j = 1) { } return 1; }",
                "a `for` step cannot declare a variable".to_string(),
                "nat",
            ),
            (
                "nat main() { nat f() { return 1; } return 1; }",
                "a function is declared at the top level only".to_string(),
                "f",
            ),
            ("nat main(nat n) { return n; }", "`main` takes no parameters".to_string(), "(nat n)"),
            ("nat main() { return 0x1F; }", "a number is written in decimal digits only".to_string(), "0x1F"),
            ("nat main() { return 1; } /* open", "unterminated comment".to_string(), "/*"),
            ("nat main() { return $; }", "unexpected character `$`".to_string(), "$"),
            ("nat main() { return (f)(1); }", "only a named function can be called".to_string(), "("),
            ("nat main() { return nat; }", "a type cannot stand in an expression: `nat`".to_string(), "nat"),
            (
                "long f() { return 1; } nat main() { return f(); }",
                "`long` is not supported in rxC: use `int` or `nat`".to_string(),
                "long",
            ),
            ("static nat f() { return 1; } nat main() { return f(); }", unsupported("`static`"), "static"),
            ("nat main() { nat x = 4; x >>= 1; return x; }", unsupported("the bitwise operator `>>=`"), ">>="),
            ("nat main() { if (true) { return 1;", "expected `}`, found the end of the file".to_string(), ""),
        ] {
            assert_eq!(refusals(src), [(message, at)], "{src}");
        }
        let src = "nat f() { return 1; }";
        assert_eq!(refusals(src), [("the program has no `main` function".to_string(), "")]);
        assert_eq!(super::parse(src).diags[0].span.start, src.len(), "at the end");
    }

    /// An error is reported and the parse goes on: the next statement and the next function are read.
    #[test]
    fn the_parse_recovers_after_an_error() {
        let src = "nat f() { short x = 1; nat y = +1; return y; }\nunion s { };\nnat main() { return f(); }";
        let at: Vec<_> = refusals(src).into_iter().map(|(_, at)| at).collect();
        assert_eq!(at, ["short", "+", "union"]);
        let (tree, _) = Language::C.parse(src, ParseFor::Nav);
        let names: Vec<_> = tree
            .expect("a recovered tree")
            .block
            .stmts
            .iter()
            .filter_map(|s| match s {
                crate::ast::Stmt::Fn { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["f", "main"]);
        assert_eq!(Language::C.parse(src, ParseFor::Run).0, None, "a run needs a whole parse");
    }

    #[test]
    fn c_refusals_name_the_construct_at_its_span() {
        for (src, message, at) in [
            ("nat main() { return 1, 2; }", "the comma operator", ","),
            ("nat main() { nat x = 1; x++ + 3; return x; }", "not an expression", "++"),
            ("nat main() { nat x = 1; --x + 3; return x; }", "not an expression", "--"),
            ("nat xs[3]; nat main() { return 1; }", "an array", "["),
            ("nat main() { nat xs[3]; return 1; }", "an array", "["),
        ] {
            let found = refusals(src);
            assert_eq!(found.len(), 1, "{src}: {found:?}");
            assert_eq!(found[0].1, at, "{src}: {found:?}");
            assert!(found[0].0.contains(message), "{src}: {found:?}");
        }
    }

    /// A function left open at the end, as one being typed is, keeps its body for navigation.
    #[test]
    fn an_unclosed_function_keeps_its_body() {
        let src = "nat main() { nat x = 1; return x";
        let (tree, diags) = Language::C.parse(src, ParseFor::Nav);
        let messages: Vec<_> = diags.into_iter().map(|d| d.message).collect();
        assert_eq!(messages, ["expected `;`, found the end of the file", "expected `}`, found the end of the file"]);
        let tree = tree.expect("a recovered tree");
        let Some(crate::ast::Stmt::Fn { name, body, .. }) = tree.block.stmts.first() else {
            panic!("the open function is kept: {:?}", tree.block.stmts)
        };
        assert_eq!(name, "main");
        assert!(matches!(body.stmts.first(), Some(crate::ast::Stmt::Let { name, .. }) if name == "x"));
        assert!(tree.block.tail.is_some(), "the kept `main` is still called");
    }

    #[test]
    fn deep_nesting_is_refused_rather_than_overflowing() {
        let n = 5_000;
        let parens = format!("nat main() {{ return {}1{}; }}", "(".repeat(n), ")".repeat(n));
        assert!(refusals(&parens).iter().any(|(m, _)| m == "expression nested too deeply"));
        let blocks = format!("nat main() {{ {} {} return 1; }}", "{".repeat(n), "}".repeat(n));
        assert!(refusals(&blocks).iter().any(|(m, _)| m == "block nested too deeply"));
        let types = format!("nat main() {{ {}nat{} x = {{}}; return 1; }}", "list<".repeat(n), ">".repeat(n));
        assert!(refusals(&types).iter().any(|(m, _)| m == "type nested too deeply"));
        // Under the cap the whole pipeline runs it.
        let n = 250;
        let parens = format!("nat main() {{ return {}1{}; }}", "(".repeat(n), ")".repeat(n));
        assert_eq!(value(&parens), Value::Nat(1));
        let ifs = format!("nat main() {{ nat x = 0; {} x = 1; return x; }}", "if (true) ".repeat(n));
        assert_eq!(value(&ifs), Value::Nat(1));
    }

    #[test]
    fn a_program_over_the_token_cap_is_refused_whole() {
        let src = format!("nat main() {{ return {}0; }}", "0 + ".repeat(crate::parser::MAX_TOKENS));
        let parsed = super::parse(&src);
        assert!(parsed.program.is_none());
        assert!(parsed.diags[0].message.starts_with("program too large"), "{:?}", parsed.diags[0]);
        assert_eq!(Language::C.parse(&src, ParseFor::Nav).0, None, "navigation refuses it too");
    }

    /// A member chain is charged from its receiver's height, so chains under parentheses,
    /// `((p.x…).x…).x…`, add up rather than each fitting alone: every chain of the nest fits at its own
    /// paren level, the whole is a spine past twenty thousand reads, and it is refused at the second read
    /// of the chain around the innermost, which fills the cap. Two chains side by side each still get the
    /// whole budget.
    #[test]
    fn chains_under_parentheses_count_their_receivers_height() {
        let src = |body: &str| {
            format!(
                "struct r {{ nat x; }};\nnat g(nat a, nat b) {{ return a; }}\nnat f(struct r p) {{ return {body}; }}\nnat main() {{ return 0; }}"
            )
        };
        let parses = |body: &str| super::parse(&src(body)).diags.is_empty();
        let budget = |body: &dyn Fn(usize) -> String| {
            let (mut lo, mut hi) = (0, crate::parser::MAX_PARSE_DEPTH as usize);
            while lo < hi {
                let mid = (lo + hi).div_ceil(2);
                if parses(&body(mid)) { lo = mid } else { hi = mid - 1 }
            }
            lo
        };
        let chain = |k: usize| format!("p{}", ".x".repeat(k));
        let alone = budget(&|k| format!("g({}, 0)", chain(k)));
        assert_eq!(budget(&|k| format!("g({}, {})", chain(k), chain(k))), alone, "side by side");
        let at_level = |j: usize| budget(&|k| format!("{}{}{}", "(".repeat(j), chain(k), ")".repeat(j)));
        let reads: Vec<usize> = (0..).map(at_level).take_while(|&b| b >= 3).map(|b| b - 1).collect();
        let n = reads.len() - 1;
        let mut body = format!("{}{}", "(".repeat(n), chain(reads[n]));
        for k in reads[..n].iter().rev() {
            body.push(')');
            body.push_str(&".x".repeat(*k));
        }
        assert!(reads.iter().sum::<usize>() > 20_000, "the nest is {} reads", reads.iter().sum::<usize>());
        let nest = src(&body);
        let crossing = nest.find(&body).expect("the body") + body.find(')').expect("a closing parenthesis") + 4;
        assert_eq!(&nest[crossing..=crossing], "x");
        let diags = super::parse(&nest).diags;
        let at: Vec<_> =
            diags.iter().filter(|d| d.message == "expression nested too deeply").map(|d| d.span.start).collect();
        assert_eq!(at, [crossing], "{diags:?}");
        let shallow = "struct b { nat v; };\nstruct a { struct b w; };\nnat main() { struct a x = {.w = {.v = 7}}; return ((x.w).v); }";
        assert_eq!(value(shallow), Value::Nat(7));
    }

    #[test]
    fn parse_c_int_neg_cast_enum_and_negative_case() {
        use crate::ast::{CastTarget, Expr, PatternKind, Stmt, TypeExprKind};

        let parsed = super::parse("int f(int x) { return -x; } int main() { return f(1); }");
        assert!(parsed.diags.is_empty(), "{:?}", parsed.diags);
        let prog = parsed.program.expect("parsed");
        let Stmt::Fn { params, ret: Some(ret), body, .. } = &prog.block.stmts[0] else {
            panic!("expected fn f: {:?}", prog.block.stmts);
        };
        assert!(matches!(&ret.kind, TypeExprKind::Named { name, args, .. } if name == "Int" && args.is_empty()));
        assert!(matches!(
            params[0].ty.as_ref().map(|t| &t.kind),
            Some(TypeExprKind::Named { name, args, .. }) if name == "Int" && args.is_empty()
        ));
        assert!(matches!(
            body.stmts.first(),
            Some(Stmt::Expr(Expr::Return { value: Some(v), .. }))
                if matches!(v.as_ref(), Expr::Neg { operand, .. } if matches!(operand.as_ref(), Expr::Var { name, .. } if name == "x"))
        ));
        let mut spelled = String::new();
        super::super::type_expr(&mut spelled, ret, &std::collections::HashSet::new());
        assert_eq!(spelled, "int");

        let parsed = super::parse("int main(int x) { (int)x; (nat)x; return (int)(nat)x; }");
        assert!(parsed.diags.iter().all(|d| d.message == "`main` takes no parameters"), "{:?}", parsed.diags);
        let prog = parsed.program.expect("parsed");
        let Stmt::Fn { body, .. } = &prog.block.stmts[0] else { panic!("expected fn main") };
        assert!(matches!(
            &body.stmts[0],
            Stmt::Expr(Expr::Cast { target: CastTarget::Int, operand, .. })
                if matches!(operand.as_ref(), Expr::Var { name, .. } if name == "x")
        ));
        assert!(matches!(
            &body.stmts[1],
            Stmt::Expr(Expr::Cast { target: CastTarget::Nat, operand, .. })
                if matches!(operand.as_ref(), Expr::Var { name, .. } if name == "x")
        ));
        assert!(matches!(
            &body.stmts[2],
            Stmt::Expr(Expr::Return { value: Some(v), .. })
                if matches!(
                    v.as_ref(),
                    Expr::Cast { target: CastTarget::Int, operand, .. }
                        if matches!(operand.as_ref(), Expr::Cast { target: CastTarget::Nat, .. })
                )
        ));

        for (src, at) in [
            ("int main() { bool x = true; return (bool)x; }", "bool"),
            ("typedef nat u64; int main() { return (u64)1; }", "u64"),
            ("int main() { return (int){1}; }", "int"),
        ] {
            assert_eq!(refusals(src), [("a cast is not supported in rxC".to_string(), at)], "{src}");
        }

        let parsed = super::parse("enum { ERR = -1, ZERO, ONE }; int main() { return ERR; }");
        assert!(parsed.diags.is_empty(), "{:?}", parsed.diags);
        let prog = parsed.program.expect("parsed");
        let Stmt::IntConsts { items, .. } = &prog.block.stmts[0] else { panic!("expected IntConsts") };
        let got: Vec<_> = items.iter().map(|i| (i.name.as_str(), i.value)).collect();
        assert_eq!(got, [("ERR", -1), ("ZERO", 0), ("ONE", 1)]);

        let parsed = super::parse(
            "int main() { switch (0) { case -1: return 1; case -9223372036854775808: return 2; \
             case 18446744073709551615: return 3; default: return 0; } }",
        );
        assert!(parsed.diags.is_empty(), "{:?}", parsed.diags);
        let prog = parsed.program.expect("parsed");
        let Stmt::Fn { body, .. } = &prog.block.stmts[0] else { panic!("expected fn main") };
        let Stmt::Expr(Expr::Match { arms, .. }) = &body.stmts[0] else { panic!("expected Match") };
        assert!(matches!(arms[0].pattern.kind, PatternKind::Int(-1)));
        assert!(matches!(arms[1].pattern.kind, PatternKind::Int(i64::MIN)));
        assert!(matches!(arms[2].pattern.kind, PatternKind::Nat(u64::MAX)));

        let dup = "int main() { switch (0) { case 0: return 1; case -0: return 2; default: return 0; } }";
        assert_eq!(refusals(dup), [("duplicate `case` value `0`".to_string(), "-0")]);

        let underflow = "int main() { switch (0) { case -9223372036854775809: return 1; default: return 0; } }";
        assert_eq!(
            refusals(underflow),
            [(
                "`-9223372036854775809` is smaller than the smallest `int`, -9223372036854775808".to_string(),
                "-9223372036854775809",
            )]
        );

        assert_eq!(
            refusals("nat main() { short x = 1; return x; }"),
            [("`short` is not supported in rxC: use `int` or `nat`".to_string(), "short")]
        );
    }
}
