//! The `.rxml` parser: tokens to the shared surface AST, through `lower`. A top-level item that fails is
//! recorded and skipped to the next item, so navigation still sees the rest of a broken file.
//!
//! Precedence, loosest first: `let`, `fun`, `function`, `if` and `match`, which reach as far right as
//! they can and may stand as an operator's right operand; `||`, `&&` (both right); comparisons and `|>`
//! (left); `^` and `@@` (right); `::` (right); `+ -`; `* / mod`; application (left) and a constructor
//! with its payload; `not`, which takes one argument. A tuple is always written in parentheses, `(a, b)`.
//!
//! A `type` item declares a sum type, `Stmt::SumType`, which the rest of the program sees from there on:
//! the parser keeps the declared type names and a table from each constructor to its type and arity,
//! and lowers a constructor to `Expr::Qualified` or `PatternKind::Variant` with all its fields at once.
//!
//! `type pair = int * int` declares an abbreviation, `Stmt::TypeAlias`, which the checker reads through.
//! `abbreviations` orders a group's and bounds what they stand for before anything copies it.
//!
//! A `type` item may instead declare a record type, `Stmt::RecordType`. Each field name belongs to one
//! record type in a program, so the parser names the type of a literal `{ x = 1; y = 2 }` or an update
//! `{ p with x = 9 }` from its first field, and `p.x`, written after an atom, binds tighter than
//! application.
//!
//! The library's `type 'a option = None | Some of 'a` is seen from the start, in tables of its own that
//! a program's declarations shadow: a program's own `option` replaces it, and a program's constructor
//! `None` or `Some` of another type hides only that constructor, as OCaml's would.
//!
//! `a |> f` is `let $argN = a in f $argN`, so `a` runs first, and `f @@ a` is `f a`; each call starts
//! where its callee does, so `arity` reads the callee as written unparenthesized.

use std::collections::{HashMap, HashSet};

use super::abbreviations::{Abbreviation, Abbreviations, Size};
use super::lexer::{Keyword, Token, TokenKind, lex};
use super::lower::{Binding, Lowering, Written, builtin_type_name, cons_pattern, patterned, type_param_name};
use crate::ast::{
    BinOp, Block, Expr, FieldInit, FieldPat, MatchArm, MatchForm, Param, Pattern, PatternKind, Program, Stmt, TypeExpr,
    TypeExprKind, TypeParam, Variant,
};
use crate::diagnostic::{Diagnostic, PARSE_ERRORS, Reported};
use crate::language::{Currying, Language, ParseFor};
use crate::parser::{MAX_PARSE_DEPTH, MAX_TOKENS, MAX_TUPLE_PARTS};
use crate::span::Span;

type PResult<T> = Result<T, Diagnostic>;

/// A parse of `src` lowered as `currying` says, and its diagnostics. `None` for `ParseFor::Run` unless
/// all of `src` lexed, parsed and lowered cleanly, and for `ParseFor::Nav` only past `MAX_TOKENS`.
pub(crate) fn parse(src: &str, purpose: ParseFor, currying: Currying) -> (Option<Program>, Vec<Diagnostic>) {
    parse_items(src, purpose, currying, true)
}

/// A library file's text, read as `parse` reads a program for `ParseFor::Run` but with no `let main`
/// required: a library holds only functions, which `library::Library::build` checks.
pub(crate) fn parse_library(src: &str, currying: Currying) -> (Option<Program>, Vec<Diagnostic>) {
    parse_items(src, ParseFor::Run, currying, false)
}

/// `parse`, with `needs_main` false for a library file.
fn parse_items(
    src: &str,
    purpose: ParseFor,
    currying: Currying,
    needs_main: bool,
) -> (Option<Program>, Vec<Diagnostic>) {
    let (tokens, _comments, mut diags) = lex(src);
    let clean_lex = diags.is_empty();
    if tokens.len() > MAX_TOKENS {
        diags.push(Diagnostic::error(
            Span::new(0, src.len()),
            format!("program too large: {} tokens exceeds the maximum of {MAX_TOKENS}", tokens.len()),
        ));
        return (None, diags);
    }
    let lowering = Lowering { currying, split: false };
    let mut p = Parser {
        tokens,
        pos: 0,
        depth: 0,
        height: 0,
        missing_in: None,
        src,
        diags: Reported::default(),
        lowering,
        types: HashSet::new(),
        ctors: HashMap::new(),
        fields: HashMap::new(),
        abbreviations: Abbreviations::default(),
        library_types: HashSet::from([LIBRARY_OPTION.to_string()]),
        library_ctors: library_ctors(),
        decl: None,
        ctor_result_args_left: MAX_TOKENS,
        wildcard_fields_left: MAX_TOKENS,
        hidden: 0,
        needs_main,
    };
    let mut program = p.program();
    program.curried = currying == Currying::Curried && p.lowering.split;
    diags.extend(p.diags.finish(src, PARSE_ERRORS));
    // Only navigation can use a recovered tree, so skip the arity pass before discarding a run parse.
    if currying == Currying::AllAtOnce
        && (purpose == ParseFor::Nav || (clean_lex && diags.is_empty()))
        && let Err(diagnostic) = super::arity::resolve(&mut program.block)
    {
        diags.push(diagnostic);
    }
    diags.sort_by_key(|d| d.span.start);
    match purpose {
        ParseFor::Run if !clean_lex || !diags.is_empty() => (None, diags),
        ParseFor::Run | ParseFor::Nav => (Some(program), diags),
    }
}

struct Parser<'a> {
    tokens: Vec<Token>,
    pos: usize,
    depth: u32,
    /// The deepest `depth` reached since the innermost field chain began reading its receiver, which is
    /// where that receiver's tree ends: see `atom`.
    height: u32,
    missing_in: Option<usize>,
    src: &'a str,
    diags: Reported,
    lowering: Lowering,
    /// The type names declared so far: a type sees the earlier declarations and its own group only.
    types: HashSet<String>,
    /// Each constructor declared so far: the type it builds and how many fields it takes.
    ctors: HashMap<String, Ctor>,
    /// Each record field declared so far and the record type that declares it: a field name belongs to
    /// one record type, so a literal's type is named by its fields.
    fields: HashMap<String, String>,
    /// What each abbreviation declared so far costs written out, and what its uses may still copy.
    abbreviations: Abbreviations,
    /// The library's type names the program has not replaced: `option` (`library::types(Language::Ml)`).
    /// Apart from `types`, as a program may declare these names again.
    library_types: HashSet<String>,
    /// The library's constructors, `None` and `Some`, looked up after `ctors`, which shadow them.
    library_ctors: HashMap<String, Ctor>,
    /// Inside a type declaration's fields: its parameters and the type names they use.
    decl: Option<DeclScope>,
    /// The type checker gives each constructor its own copy of the result type's arguments.
    ctor_result_args_left: usize,
    /// The remaining fields a shorthand like `Rect _` can add to parsed patterns.
    wildcard_fields_left: usize,
    /// How many hidden parameters, `$arg{n}`, have been named: one for each patterned or `_`
    /// parameter and each `function`.
    hidden: usize,
    /// Whether a missing `let main` is an error: false only for a library file.
    needs_main: bool,
}

/// The library's one type, `type 'a option = None | Some of 'a`, whose constructors the parser seeds; a
/// test pins these against `library::types(Language::Ml)`, which the parser cannot read, as reading it
/// parses the library's file.
const LIBRARY_OPTION: &str = "option";

/// `None` and `Some`, building the library's `option`.
fn library_ctors() -> HashMap<String, Ctor> {
    HashMap::from([
        ("None".to_string(), Ctor { owner: LIBRARY_OPTION.to_string(), arity: 0 }),
        ("Some".to_string(), Ctor { owner: LIBRARY_OPTION.to_string(), arity: 1 }),
    ])
}

/// Where `,` joins a pattern's parts: nowhere, in a tuple pattern's parentheses, or in a constructor's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Parts {
    None,
    Tuple,
    Fields,
}

/// What a constructor name stands for.
#[derive(Clone)]
struct Ctor {
    owner: String,
    arity: usize,
}

/// The parameters of the declaration whose fields are being read, as written (`'a`), whether the type
/// being read stands outside every parenthesis of its field, where a `*` separates fields rather than
/// building a tuple, and each declared type name the fields use, which is checked once the whole
/// group's names are known.
struct DeclScope {
    params: Vec<String>,
    bare: bool,
    names: Vec<(String, Span)>,
}

/// One declaration of a `type … and …` group, read but not yet checked against the group.
struct Decl {
    kw: Span,
    name: String,
    name_span: Span,
    params: Vec<TypeParam>,
    body: DeclBody,
    names: Vec<(String, Span)>,
    end: Span,
}

/// What a declaration declares: a sum type's constructors, a record type's fields, or the type an
/// abbreviation stands for.
enum DeclBody {
    Sum(Vec<Variant>),
    Record(Vec<Param>),
    Abbreviation(TypeExpr),
}

/// Where `main` stands among the top-level items.
enum Main {
    NotYet,
    Found(Expr),
}

impl Parser<'_> {
    fn peek(&self) -> Token {
        self.tokens[self.pos]
    }

    fn peek_at(&self, ahead: usize) -> Token {
        self.tokens[(self.pos + ahead).min(self.tokens.len() - 1)]
    }

    fn bump(&mut self) -> Token {
        let t = self.peek();
        if t.kind != TokenKind::Eof {
            self.pos += 1;
        }
        t
    }

    fn is(&self, kind: TokenKind) -> bool {
        self.peek().kind == kind
    }

    fn is_kw(&self, kw: Keyword) -> bool {
        self.is(TokenKind::Keyword(kw))
    }

    fn text(&self, span: Span) -> &str {
        &self.src[span.start..span.end]
    }

    fn expect(&mut self, kind: TokenKind, what: &str) -> PResult<Token> {
        if self.is(kind) { Ok(self.bump()) } else { Err(self.unexpected(what)) }
    }

    fn expect_kw(&mut self, kw: Keyword, what: &str) -> PResult<Token> {
        self.expect(TokenKind::Keyword(kw), what)
    }

    /// "expected `what`" at the next token, naming an unsupported construct when it is one.
    fn unexpected(&self, what: &str) -> Diagnostic {
        let t = self.peek();
        let message = match t.kind {
            TokenKind::Eof => format!("expected {what}, found the end of the file"),
            TokenKind::Unsupported => format!("`{}` is not supported in rxML", self.text(t.span)),
            TokenKind::Comma => "a tuple is written in parentheses, `(a, b)`".to_string(),
            TokenKind::Semi => "sequencing with `;` is not supported".to_string(),
            TokenKind::Ctor => format!("expected {what}, found the constructor `{}`", self.text(t.span)),
            _ => format!("expected {what}, found `{}`", self.text(t.span)),
        };
        Diagnostic::error(t.span, message)
    }

    fn enter(&mut self, what: &str) -> PResult<()> {
        if self.depth == MAX_PARSE_DEPTH {
            return Err(Diagnostic::error(self.peek().span, format!("{what} nested too deeply")));
        }
        self.depth += 1;
        self.height = self.height.max(self.depth);
        Ok(())
    }

    fn program(&mut self) -> Program {
        let mut stmts = Vec::new();
        let mut main = Main::NotYet;
        let mut main_refused = false;
        while !self.is(TokenKind::Eof) {
            if self.is(TokenKind::SemiSemi) {
                self.bump();
                continue;
            }
            let start = self.pos;
            match self.item(&mut main) {
                Ok(items) => stmts.extend(items),
                Err(d) => {
                    // A `let main` written but refused says why itself, so it is not reported as lacking.
                    if self.writes_main(start) {
                        main_refused = true;
                    }
                    let from = self.tokens[start].span;
                    match self.skip_to_next_item(start) {
                        Some(next) => self.diags.push(Diagnostic::error(
                            next,
                            "this `let` begins the next item, so the item above it is unfinished",
                        )),
                        None => self.diags.push(d),
                    }
                    let to = self.tokens[self.pos.saturating_sub(1).max(start)].span;
                    stmts.push(Stmt::Error { span: from.merge(to) });
                }
            }
        }
        let end = Span::new(self.src.len(), self.src.len());
        let tail = match main {
            Main::Found(e) => Some(Box::new(e)),
            Main::NotYet => {
                if self.needs_main && !main_refused {
                    self.diags.push(Diagnostic::error(end, "an rxML program ends with `let main = …`, which it lacks"));
                }
                None
            }
        };
        let block = Block { stmts, tail, span: Span::new(0, self.src.len()) };
        Program { block, language: Language::Ml, curried: false }
    }

    /// Whether the item at token `start` is written `let main` or `let rec main`.
    fn writes_main(&self, start: usize) -> bool {
        let at = |i: usize| self.tokens.get(start + i).copied();
        if at(0).is_none_or(|t| t.kind != TokenKind::Keyword(Keyword::Let)) {
            return false;
        }
        let name = if at(1).is_some_and(|t| t.kind == TokenKind::Keyword(Keyword::Rec)) { at(2) } else { at(1) };
        name.is_some_and(|t| t.kind == TokenKind::Ident && self.text(t.span) == "main")
    }

    /// Back to a swallowed `let` only if the parser missed its `in` at an item boundary. A `let` at
    /// the same indentation or less can start a new item, unless a group is still open around it.
    /// Otherwise move forward, keeping the original error.
    fn skip_to_next_item(&mut self, start: usize) -> Option<Span> {
        let indent = self.line_indent(self.tokens[start].span).unwrap_or(0);
        let restart = self.missing_in.take();
        // A parsed binding can end at an inline `let`; forward scanning needs a line boundary.
        if let Some(i) = restart
            && (self.is_kw(Keyword::Let) || self.at_item_boundary(false))
            && self.line_indent(self.tokens[i].span).is_some_and(|column| column <= indent)
            && !self.in_group(start, i)
        {
            self.pos = i;
            return Some(self.tokens[i].span);
        }
        self.pos = self.pos.max(start + 1);
        // A type item cannot contain local declarations, so either keyword starts a new item.
        let allow_inline = self.tokens[start].kind == TokenKind::Keyword(Keyword::Type);
        while !self.at_item_boundary(allow_inline) {
            self.bump();
        }
        None
    }

    fn at_item_boundary(&self, allow_inline: bool) -> bool {
        self.is(TokenKind::Eof)
            || self.is(TokenKind::SemiSemi)
            || ((self.is_kw(Keyword::Let) || self.is_kw(Keyword::Type))
                && (allow_inline || self.line_indent(self.peek().span).is_some()))
    }

    fn line_indent(&self, span: Span) -> Option<usize> {
        let prefix = self.src[..span.start].rsplit('\n').next()?;
        prefix.trim().is_empty().then_some(prefix.len())
    }

    fn in_group(&self, start: usize, at: usize) -> bool {
        self.tokens[start..at].iter().fold(0, |depth: usize, token| match token.kind {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth + 1,
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => depth.saturating_sub(1),
            _ => depth,
        }) != 0
    }

    /// One top-level `let`, `let rec … and …` or `type … and …`. `let main = e` makes `e` the
    /// program's tail.
    fn item(&mut self, main: &mut Main) -> PResult<Vec<Stmt>> {
        if !self.is_kw(Keyword::Let) && !self.is_kw(Keyword::Type) {
            return Err(match self.peek().kind {
                TokenKind::Unsupported => self.unexpected("`let`"),
                _ => Diagnostic::error(
                    self.peek().span,
                    "a top-level item is a `let` or a `type`: write the program's value as `let main = …`",
                ),
            });
        }
        if let Main::Found(_) = main {
            return Err(Diagnostic::error(
                self.peek().span,
                "nothing may follow `let main = …`, the program's last item",
            ));
        }
        if self.is_kw(Keyword::Type) {
            return self.type_group();
        }
        let is_main = !matches!(self.peek_at(1).kind, TokenKind::Keyword(Keyword::Rec))
            && self.peek_at(1).kind == TokenKind::Ident
            && self.text(self.peek_at(1).span) == "main";
        if is_main {
            self.bump();
            self.bump();
            if !self.is(TokenKind::Eq) {
                return Err(Diagnostic::error(
                    self.peek().span,
                    "`main` takes no parameters or annotation: write `let main = …`",
                ));
            }
            self.bump();
            let e = self.expr()?;
            self.require_top_level_let()?;
            if self.is_kw(Keyword::And) {
                return Err(self.unexpected("the end of `main`"));
            }
            *main = Main::Found(e);
            return Ok(Vec::new());
        }
        let stmts = self.let_bindings()?;
        self.require_top_level_let()?;
        for s in &stmts {
            if let Stmt::Fn { name, name_span, .. } = s
                && name == "main"
            {
                return Err(Diagnostic::error(*name_span, "`main` cannot be recursive: write `let main = …` last"));
            }
        }
        Ok(stmts)
    }

    fn require_top_level_let(&self) -> PResult<()> {
        if self.is_kw(Keyword::In) {
            return Err(Diagnostic::error(
                self.peek().span,
                "a top-level `let … in` is an expression: write the program's value as `let main = …`",
            ));
        }
        Ok(())
    }

    /// `let x = e`, `let f p … = e`, or `let rec f p … = e and g p … = e …`, up to but not past `in`.
    fn let_bindings(&mut self) -> PResult<Vec<Stmt>> {
        let kw = self.expect_kw(Keyword::Let, "`let`")?;
        let rec = self.is_kw(Keyword::Rec);
        if rec {
            self.bump();
        } else if self.is(TokenKind::LParen) || self.is(TokenKind::LBrace) {
            return Ok(vec![self.let_pattern(kw.span)?]);
        }
        let mut stmts = vec![self.binding(kw.span, rec, true)?];
        while self.is_kw(Keyword::And) {
            let and = self.bump();
            if !rec {
                return Err(Diagnostic::error(and.span, "`and` is supported only after `let rec`"));
            }
            stmts.push(self.binding(and.span, rec, false)?);
        }
        Ok(stmts)
    }

    fn binding(&mut self, kw: Span, rec: bool, first: bool) -> PResult<Stmt> {
        let name_tok = self.peek();
        if name_tok.kind != TokenKind::Ident {
            return Err(self.unexpected("a name"));
        }
        self.bump();
        let mut params = Vec::new();
        let mut input_depth = 0;
        while !self.is(TokenKind::Eq) && !self.is(TokenKind::Colon) {
            let (param, depth) = self.param()?;
            // `let rec` keeps its first parameter outside the synthesized arrows.
            input_depth = input_depth.max(depth + (params.len() + 1).saturating_sub(usize::from(rec)));
            params.push(param);
        }
        // `let rec f = function …` takes `function`'s parameter as its own; annotated, or with a
        // `fun`, it keeps the refusal below.
        if rec
            && params.is_empty()
            && self.is(TokenKind::Eq)
            && self.peek_at(1).kind == TokenKind::Keyword(Keyword::Function)
        {
            self.bump();
            let (param, body, body_span) = self.function_parts()?;
            let span = kw.merge(body_span);
            let name = self.text(name_tok.span).to_string();
            let params = vec![param];
            let b = Binding { name, name_span: name_tok.span, params, ret: None, body, body_span, span };
            return Ok(self.lowering.binding(b, Some(first)));
        }
        let ret = if self.is(TokenKind::Colon) {
            self.bump();
            let (ret, depth) = self.ty()?;
            let result_depth = depth + params.len().saturating_sub(usize::from(rec));
            if input_depth.max(result_depth) > MAX_PARSE_DEPTH as usize {
                return Err(type_too_deep(ret.span));
            }
            Some(ret)
        } else {
            None
        };
        self.expect(TokenKind::Eq, "`=`")?;
        let (body, body_span) = self.spanned_expr()?;
        if rec && params.is_empty() {
            return Err(Diagnostic::error(name_tok.span, "`let rec` binds a function: give it a parameter"));
        }
        let span = kw.merge(body_span);
        let name = self.text(name_tok.span).to_string();
        let (params, body) = patterned(params, body, body_span, &mut self.hidden);
        let b = Binding { name, name_span: name_tok.span, params, ret, body, body_span, span };
        Ok(self.lowering.binding(b, rec.then_some(first)))
    }

    /// `let (p, …) = e` or `let { f = p; … } = e` after its `let` at `kw`: a tuple or record pattern whose
    /// parts may be any pattern, and no annotation, or a tuple, a record, a name or `_` that an `as` names
    /// whole, `let (a, b as p) = e` or `let (x as y) = e`.
    fn let_pattern(&mut self, kw: Span) -> PResult<Stmt> {
        let pattern = self.atom_pattern()?;
        let mut whole = &pattern;
        while let PatternKind::As { pattern, .. } = &whole.kind {
            whole = pattern;
        }
        let named = matches!(pattern.kind, PatternKind::As { .. });
        let takes = match whole.kind {
            PatternKind::Tuple(_) | PatternKind::Record { .. } => true,
            PatternKind::Binding(_) | PatternKind::Wildcard => named,
            _ => false,
        };
        if !takes {
            return Err(Diagnostic::error(pattern.span, "only a name, a tuple or a record pattern can stand here"));
        }
        if self.is(TokenKind::Colon) {
            return Err(Diagnostic::error(self.peek().span, "a pattern cannot be annotated"));
        }
        self.expect(TokenKind::Eq, "`=`")?;
        let (value, value_span) = self.spanned_expr()?;
        Ok(Stmt::LetPat { pattern, value, span: kw.merge(value_span) })
    }

    /// A fresh hidden parameter at `span`, `$arg{n}`, which no source can name.
    fn hidden_param(&mut self, span: Span, ty: Option<TypeExpr>) -> Param {
        let name = format!("$arg{}", self.hidden);
        self.hidden += 1;
        Param { name, span, ty, pattern: None }
    }

    /// `x`, `_`, `(x)`, `(x : t)`, a tuple of patterns `(a, b)` or `((a, b) : t)`, a record pattern
    /// `{ x; y }` or `({ x; y } : t)`, or one of those in parentheses named whole by `as`, `(a, b as p)` or
    /// `(x as y)`, as `let_pattern` takes one; with the depth of its type after a missing annotation
    /// becomes `_`.
    fn param(&mut self) -> PResult<(Written, usize)> {
        let t = self.peek();
        match t.kind {
            TokenKind::Ident => {
                self.bump();
                Ok((
                    Written::Name(Param { name: self.text(t.span).to_string(), span: t.span, ty: None, pattern: None }),
                    1,
                ))
            }
            TokenKind::Underscore => {
                self.bump();
                Ok((Written::Name(self.hidden_param(t.span, None)), 1))
            }
            TokenKind::LParen => {
                self.bump();
                if self.is(TokenKind::RParen) {
                    return Err(Diagnostic::error(t.span.merge(self.peek().span), "`()` is not supported"));
                }
                let (first, joined) = self.pattern_in(Parts::Tuple)?;
                let (pattern, ty, depth) = if joined {
                    if self.is(TokenKind::Colon) {
                        return Err(Diagnostic::error(self.peek().span, "a pattern cannot be annotated"));
                    }
                    let close = self.expect(TokenKind::RParen, "`,` or `)`")?;
                    (Pattern { span: t.span.merge(close.span), ..first }, None, 1)
                } else if self.is(TokenKind::Colon) {
                    self.bump();
                    let (ty, depth) = self.ty()?;
                    self.expect(TokenKind::RParen, "`)`")?;
                    (first, Some(ty), depth)
                } else {
                    self.expect(TokenKind::RParen, "`)`")?;
                    (first, None, 1)
                };
                let mut whole = &pattern;
                while let PatternKind::As { pattern, .. } = &whole.kind {
                    whole = pattern;
                }
                let named = matches!(
                    whole.kind,
                    PatternKind::Binding(_)
                        | PatternKind::Wildcard
                        | PatternKind::Tuple(_)
                        | PatternKind::Record { .. }
                );
                let written = match pattern.kind {
                    PatternKind::Binding(name) => Written::Name(Param { name, span: pattern.span, ty, pattern: None }),
                    PatternKind::Wildcard => Written::Name(self.hidden_param(pattern.span, ty)),
                    PatternKind::Tuple(_) | PatternKind::Record { .. } | PatternKind::As { .. } if named => {
                        Written::Pattern { param: self.hidden_param(pattern.span, ty), pattern }
                    }
                    _ => return Err(not_a_parameter(pattern.span)),
                };
                Ok((written, depth))
            }
            TokenKind::LBrace => {
                let pattern = self.atom_pattern()?;
                Ok((Written::Pattern { param: self.hidden_param(pattern.span, None), pattern }, 1))
            }
            _ if self.starts_atom_pattern() => Err(not_a_parameter(t.span)),
            _ => Err(self.unexpected("a parameter")),
        }
    }

    /// A type and its depth as one arrow per parameter, which limits it in both modes. `list` suffixes
    /// wrap the AST without recursing in the parser.
    fn ty(&mut self) -> PResult<(TypeExpr, usize)> {
        self.ty_chain().map(|(ty, depth, _)| (ty, depth))
    }

    /// `ty`, and whether the type is an arrow written without parentheses around it.
    fn ty_chain(&mut self) -> PResult<(TypeExpr, usize, bool)> {
        self.enter("type")?;
        let result = self.ty_arrow();
        self.depth -= 1;
        result
    }

    fn ty_arrow(&mut self) -> PResult<(TypeExpr, usize, bool)> {
        let (input, depth) = self.ty_tuple()?;
        if !self.is(TokenKind::Arrow) {
            return Ok((input, depth, false));
        }
        let arrow = self.bump();
        let (ret, ret_depth, ret_chain) = self.ty_chain()?;
        let depth = 1 + depth.max(ret_depth);
        if depth > MAX_PARSE_DEPTH as usize {
            return Err(type_too_deep(arrow.span));
        }
        Ok((self.lowering.arrow(input, ret, ret_chain), depth, true))
    }

    /// `t * u * …`, a tuple type of two or more parts, or one part alone. Outside every parenthesis of a
    /// declaration's field, a `*` separates fields instead, so the field ends before it.
    fn ty_tuple(&mut self) -> PResult<(TypeExpr, usize)> {
        let (first, mut depth) = self.ty_postfix()?;
        if !self.is(TokenKind::Star) || self.decl.as_ref().is_some_and(|d| d.bare) {
            return Ok((first, depth));
        }
        let mut parts = vec![first];
        while self.is(TokenKind::Star) {
            let star = self.bump();
            if parts.len() == MAX_TUPLE_PARTS {
                let message = format!("a tuple type has at most {MAX_TUPLE_PARTS} parts");
                return Err(Diagnostic::error(star.span, message));
            }
            let (part, part_depth) = self.ty_postfix()?;
            depth = depth.max(part_depth);
            parts.push(part);
        }
        depth += 1;
        let span = parts[0].span.merge(parts[parts.len() - 1].span);
        if depth > MAX_PARSE_DEPTH as usize {
            return Err(type_too_deep(span));
        }
        Ok((TypeExpr { kind: TypeExprKind::Tuple(parts), span }, depth))
    }

    /// An atom and the type constructors written after it: `nat`, `'a`, `_`, `t list`, `nat option`,
    /// `(nat, bool) either` or a parenthesized type.
    fn ty_postfix(&mut self) -> PResult<(TypeExpr, usize)> {
        let t = self.peek();
        let (mut ty, mut depth) = match t.kind {
            TokenKind::Underscore => {
                self.bump();
                (TypeExpr { kind: TypeExprKind::Infer, span: t.span }, 1)
            }
            TokenKind::Ident => {
                self.bump();
                let ty = self.named_type(t.span, Vec::new(), t.span)?;
                self.abbreviation_use(ty)
            }
            TokenKind::TyVar => {
                self.bump();
                (self.type_variable(t.span)?, 1)
            }
            TokenKind::LParen => {
                self.bump();
                let bare = self.decl.as_mut().map(|d| std::mem::replace(&mut d.bare, false));
                let inner = self.ty_group(t);
                if let (Some(scope), Some(bare)) = (&mut self.decl, bare) {
                    scope.bare = bare;
                }
                inner?
            }
            _ => return Err(self.unexpected("a type")),
        };
        while self.is(TokenKind::Ident) {
            let word = self.bump();
            depth += 1;
            if depth > MAX_PARSE_DEPTH as usize {
                return Err(type_too_deep(word.span));
            }
            let span = ty.span.merge(word.span);
            ty = self.named_type(word.span, vec![ty], span)?;
        }
        Ok((ty, depth))
    }

    /// What follows the `(` token `t` in a type: a grouped type, or `(t, u) name`'s arguments and name.
    fn ty_group(&mut self, t: Token) -> PResult<(TypeExpr, usize)> {
        let (mut first, mut depth) = self.ty()?;
        if !self.is(TokenKind::Comma) {
            let close = self.expect(TokenKind::RParen, "`)`")?;
            // The curried navigation tree nests both `a -> b -> c` and `a -> (b -> c)`.
            // Keep a grouped field arrow's extent so hover can preserve that distinction.
            if self.decl.is_some() && matches!(first.kind, TypeExprKind::Fun { .. }) {
                first.span = t.span.merge(close.span);
            }
            return Ok((first, depth));
        }
        let mut args = vec![first];
        while self.is(TokenKind::Comma) {
            self.bump();
            let (arg, arg_depth) = self.ty()?;
            depth = depth.max(arg_depth);
            args.push(arg);
        }
        let close = self.expect(TokenKind::RParen, "`,` or `)`")?;
        if !self.is(TokenKind::Ident) {
            let message = "a list of types in parentheses, `(t, u)`, is followed by the type it applies to";
            return Err(Diagnostic::error(t.span.merge(close.span), message));
        }
        let word = self.bump();
        depth += 1;
        if depth > MAX_PARSE_DEPTH as usize {
            return Err(type_too_deep(word.span));
        }
        Ok((self.named_type(word.span, args, t.span.merge(word.span))?, depth))
    }

    /// The type the name at `name_span` builds from `args`: a built-in, or a declared type this point
    /// of the program sees. Inside a declaration, a declared name waits for the group's names.
    fn named_type(&mut self, name_span: Span, args: Vec<TypeExpr>, span: Span) -> PResult<TypeExpr> {
        let name = self.text(name_span).to_string();
        if let Some(shared) = builtin_type_name(&name) {
            if shared != "List" && !args.is_empty() {
                return Err(Diagnostic::error(name_span, format!("`{name}` takes no type argument")));
            }
            return Ok(TypeExpr { kind: TypeExprKind::Named { name: shared.to_string(), name_span, args }, span });
        }
        match &mut self.decl {
            Some(scope) => scope.names.push((name.clone(), name_span)),
            None if self.types.contains(&name) || self.library_types.contains(&name) => {}
            None => return Err(unbound_type(&name, name_span)),
        }
        Ok(TypeExpr { kind: TypeExprKind::Named { name, name_span, args }, span })
    }

    /// `ty`, a name alone, and its depth, which for an abbreviation is that of the type it stands for.
    /// Inside a declaration a name costs one level until `price_group` knows the whole group.
    fn abbreviation_use(&mut self, mut ty: TypeExpr) -> (TypeExpr, usize) {
        let size = if self.decl.is_some() { Size::ONE } else { self.abbreviations.price(&mut ty, &mut self.diags) };
        (ty, size.depth)
    }

    /// Orders a group's abbreviations, each after those it mentions, into its `Stmt::TypeAlias`es, and
    /// prices every type the group writes. One that stands for itself or is too large is reported and
    /// refused, and costs a use no more than a name does, so no use of it is too large in turn.
    fn price_group(&mut self, decls: &mut Vec<Decl>) -> Vec<Stmt> {
        let mut group = Vec::new();
        for d in decls.extract_if(.., |d| matches!(d.body, DeclBody::Abbreviation(_))) {
            let DeclBody::Abbreviation(target) = d.body else { continue };
            let span = d.kw.merge(d.end);
            group.push(Abbreviation { name: d.name, name_span: d.name_span, target, mentions: d.names, span });
        }
        let ordered = self.abbreviations.declare(group, &mut self.diags);
        for d in decls {
            let types: Vec<&mut TypeExpr> = match &mut d.body {
                DeclBody::Sum(variants) => variants.iter_mut().flat_map(|v| &mut v.fields).collect(),
                DeclBody::Record(fields) => fields.iter_mut().filter_map(|f| f.ty.as_mut()).collect(),
                DeclBody::Abbreviation(_) => Vec::new(),
            };
            for ty in types {
                self.abbreviations.price_whole(ty, &mut self.diags);
            }
        }
        ordered
    }

    /// The type an abbreviation stands for, `int * int` in `type pair = int * int`, and its last token. One
    /// refused as written, for its type parameters or a `_`, is reported here.
    fn abbreviation(&mut self, params: &[TypeParam]) -> PResult<(DeclBody, Span)> {
        let (mut target, _) = self.ty()?;
        let end = self.tokens[self.pos - 1].span;
        let refusal = if let Some(param) = params.first() {
            Some((param.span, "a type abbreviation takes no type parameters"))
        } else {
            target
                .infer_span()
                .map(|hole| (hole, "a type abbreviation must be written out in full: `_` is not allowed here"))
        };
        if let Some((span, message)) = refusal {
            self.diags.push(Diagnostic::error(span, message));
            target.refuse(params.to_vec());
            if let Some(scope) = &mut self.decl {
                scope.names.clear();
            }
        }
        Ok((DeclBody::Abbreviation(target), end))
    }

    /// `'a`, which only a type declaration's fields may name, and only among its own parameters.
    fn type_variable(&self, span: Span) -> PResult<TypeExpr> {
        let written = self.text(span);
        let Some(scope) = &self.decl else {
            let message = format!("the type variable `{written}` can only be written in a type declaration");
            return Err(Diagnostic::error(span, message));
        };
        if !scope.params.iter().any(|p| p == written) {
            let message = format!("the type variable `{written}` is unbound in this type declaration");
            return Err(Diagnostic::error(span, message));
        }
        let name = type_param_name(written);
        Ok(TypeExpr { kind: TypeExprKind::Named { name, name_span: span, args: Vec::new() }, span })
    }

    /// `type … and …`: the group declares fresh type and constructor names. Every type its fields
    /// name must be an earlier type or one of the group.
    fn type_group(&mut self) -> PResult<Vec<Stmt>> {
        let mut kw = self.bump();
        let mut decls = vec![self.type_declaration(kw.span)?];
        while self.is_kw(Keyword::And) {
            kw = self.bump();
            decls.push(self.type_declaration(kw.span)?);
        }
        // A valid prefix of a broken declaration must not reserve names in the recovery tree.
        if !self.at_item_boundary(true) {
            if self.is(TokenKind::Comma) {
                return Err(Diagnostic::error(self.peek().span, "separate constructor fields with `*`, not `,`"));
            }
            return Err(self.unexpected("the end of a type declaration"));
        }
        // Only the program's own names count twice: a library name is replaced, not redeclared.
        let mut names = HashSet::new();
        for d in &decls {
            if self.types.contains(&d.name) || !names.insert(d.name.as_str()) {
                return Err(Diagnostic::error(d.name_span, format!("the type `{}` is declared twice", d.name)));
            }
        }
        for d in &decls {
            for (name, span) in &d.names {
                let seen = self.types.contains(name) || self.library_types.contains(name);
                if !seen && !names.contains(name.as_str()) {
                    return Err(unbound_type(name, *span));
                }
            }
        }
        let mut ctors: HashMap<String, Ctor> = HashMap::new();
        let mut fields: HashMap<String, String> = HashMap::new();
        let mut result_args_left = self.ctor_result_args_left;
        for d in &decls {
            let variants = match &d.body {
                DeclBody::Sum(variants) => variants,
                DeclBody::Record(declared) => {
                    // As a constructor is: a field name belongs to one record type, which names a literal's.
                    for f in declared {
                        if let Some(owner) = self.fields.get(&f.name).or_else(|| fields.get(&f.name)) {
                            let message = format!("the field `{}` is already declared by type `{owner}`", f.name);
                            return Err(Diagnostic::error(f.span, message));
                        }
                        fields.insert(f.name.clone(), d.name.clone());
                    }
                    continue;
                }
                DeclBody::Abbreviation(_) => continue,
            };
            for v in variants {
                if let Some(c) = self.ctors.get(&v.name).or_else(|| ctors.get(&v.name)) {
                    let message = format!("the constructor `{}` is already declared by type `{}`", v.name, c.owner);
                    return Err(Diagnostic::error(v.span, message));
                }
                ctors.insert(v.name.clone(), Ctor { owner: d.name.clone(), arity: v.fields.len() });
            }
            let result_args = d.params.len().checked_mul(variants.len());
            let Some(left) = result_args.and_then(|n| result_args_left.checked_sub(n)) else {
                let message = format!("rxML program exceeds the constructor result argument limit of {MAX_TOKENS}");
                return Err(Diagnostic::error(d.name_span, message));
            };
            result_args_left = left;
        }
        self.ctor_result_args_left = result_args_left;
        self.ctors.extend(ctors);
        self.fields.extend(fields);
        for d in &decls {
            if self.library_types.remove(&d.name) {
                self.library_ctors.retain(|_, c| c.owner != d.name);
            }
        }
        self.types.extend(decls.iter().map(|d| d.name.clone()));
        let mut stmts = self.price_group(&mut decls);
        stmts.extend(decls.into_iter().filter_map(|d| match d.body {
            DeclBody::Sum(variants) => Some(Stmt::SumType {
                name: d.name,
                name_span: d.name_span,
                type_params: d.params,
                variants,
                span: d.kw.merge(d.end),
            }),
            DeclBody::Record(fields) => Some(Stmt::RecordType {
                name: d.name,
                name_span: d.name_span,
                type_params: d.params,
                fields,
                span: d.kw.merge(d.end),
            }),
            DeclBody::Abbreviation(_) => None,
        }));
        Ok(stmts)
    }

    /// `['a | ('a, …)] name = [|] C [of t * …] | …`, `… name = { f : t; … }` or `name = t`, after its `type`
    /// or `and` at `kw`.
    fn type_declaration(&mut self, kw: Span) -> PResult<Decl> {
        let mut written: Vec<String> = Vec::new();
        let mut params = Vec::new();
        if self.is(TokenKind::TyVar) {
            let t = self.bump();
            self.type_param(t, &mut written, &mut params)?;
        } else if self.is(TokenKind::LParen) && self.peek_at(1).kind == TokenKind::TyVar {
            self.bump();
            loop {
                let t = self.expect(TokenKind::TyVar, "a type variable")?;
                self.type_param(t, &mut written, &mut params)?;
                if !self.is(TokenKind::Comma) {
                    break;
                }
                self.bump();
            }
            self.expect(TokenKind::RParen, "`,` or `)`")?;
        }
        let name_tok = self.peek();
        if name_tok.kind != TokenKind::Ident {
            return Err(self.unexpected("a type name"));
        }
        self.bump();
        let name = self.text(name_tok.span).to_string();
        if builtin_type_name(&name).is_some() {
            let message = format!("`{name}` is a built-in type and cannot be declared");
            return Err(Diagnostic::error(name_tok.span, message));
        }
        self.expect(TokenKind::Eq, "`=`")?;
        let record = self.is(TokenKind::LBrace);
        let abbreviation =
            matches!(self.peek().kind, TokenKind::Ident | TokenKind::LParen | TokenKind::Underscore | TokenKind::TyVar);
        let sum = !record && !abbreviation;
        if sum && self.is(TokenKind::Bar) {
            self.bump();
        } else if sum && params.is_empty() && !self.is(TokenKind::Ctor) {
            return Err(self.unexpected("a type or a constructor"));
        }
        // A record field's type or an abbreviation's is a whole type, so a `*` in it builds a tuple: it is
        // never bare.
        self.decl = Some(DeclScope { params: written, bare: sum, names: Vec::new() });
        let result = if record {
            self.record_fields().map(|(fields, end)| (DeclBody::Record(fields), end))
        } else if abbreviation {
            self.abbreviation(&params)
        } else {
            self.variants().map(|(variants, end)| (DeclBody::Sum(variants), end))
        };
        let scope = self.decl.take();
        let (body, end) = result?;
        let names = scope.map_or_default(|s| s.names);
        Ok(Decl { kw, name, name_span: name_tok.span, params, body, names, end })
    }

    /// `{ f : t; … [;] }`, a record type's fields, each named once, and the closing brace.
    fn record_fields(&mut self) -> PResult<(Vec<Param>, Span)> {
        let open = self.bump();
        let mut fields: Vec<Param> = Vec::new();
        while !self.is(TokenKind::RBrace) {
            let name_tok = self.peek();
            if name_tok.kind != TokenKind::Ident {
                return Err(self.unexpected("a field name"));
            }
            self.bump();
            let name = self.text(name_tok.span).to_string();
            if fields.iter().any(|f| f.name == name) {
                return Err(Diagnostic::error(name_tok.span, format!("the field `{name}` is declared twice")));
            }
            self.expect(TokenKind::Colon, "`:`")?;
            let (ty, _) = self.ty()?;
            fields.push(Param { name, span: name_tok.span, ty: Some(ty), pattern: None });
            if self.is(TokenKind::Semi) {
                self.bump();
            } else if !self.is(TokenKind::RBrace) {
                return Err(self.unexpected("`;` or `}`"));
            }
        }
        let close = self.bump();
        if fields.is_empty() {
            return Err(Diagnostic::error(open.span.merge(close.span), "a record type needs at least one field"));
        }
        Ok((fields, close.span))
    }

    /// Records the parameter `t` names, `'a`, which must be new and must not spell a built-in type.
    fn type_param(&self, t: Token, written: &mut Vec<String>, params: &mut Vec<TypeParam>) -> PResult<()> {
        let text = self.text(t.span).to_string();
        let name = type_param_name(&text);
        if crate::ty::HEADER_TYPE_NAMES.contains(&name.as_str()) {
            return Err(Diagnostic::error(t.span, format!("`{text}` cannot name a type parameter")));
        }
        if written.contains(&text) {
            return Err(Diagnostic::error(t.span, format!("the type parameter `{text}` is declared twice")));
        }
        written.push(text);
        params.push(TypeParam { name, span: t.span });
        Ok(())
    }

    /// `C [of t * …] | …`, and the last token read.
    fn variants(&mut self) -> PResult<(Vec<Variant>, Span)> {
        let mut variants = Vec::new();
        loop {
            let tok = self.peek();
            if tok.kind != TokenKind::Ctor {
                return Err(self.unexpected("a constructor"));
            }
            self.bump();
            let name = self.text(tok.span).to_string();
            let mut fields = Vec::new();
            if self.is_kw(Keyword::Of) {
                self.bump();
                loop {
                    let (field, chain) = self.field()?;
                    fields.push(field);
                    if chain && (fields.len() > 1 || self.is(TokenKind::Star)) {
                        let span = fields[fields.len() - 1].span;
                        let message = "a function field among several is written in parentheses: `(t -> u)`";
                        return Err(Diagnostic::error(span, message));
                    }
                    if !self.is(TokenKind::Star) {
                        break;
                    }
                    self.bump();
                }
            }
            variants.push(Variant { name, span: tok.span, fields });
            if !self.is(TokenKind::Bar) {
                break;
            }
            self.bump();
        }
        Ok((variants, self.tokens[self.pos - 1].span))
    }

    /// One field's type, and whether it is an arrow written without parentheses. A `*` after it is
    /// the next field's separator, not a tuple: `P of (t * u)` has one field, a tuple.
    fn field(&mut self) -> PResult<(TypeExpr, bool)> {
        if let Some(scope) = &mut self.decl {
            scope.bare = true;
        }
        self.ty_chain().map(|(ty, _, chain)| (ty, chain))
    }

    /// A whole expression.
    fn expr(&mut self) -> PResult<Expr> {
        self.enter("expression")?;
        let result = self.expr_inner();
        self.depth -= 1;
        result
    }

    /// The enclosing range includes written parentheses, even when the inner node is a name.
    fn spanned_expr(&mut self) -> PResult<(Expr, Span)> {
        let start = self.peek().span;
        let expr = self.expr()?;
        Ok((expr, start.merge(self.tokens[self.pos - 1].span)))
    }

    fn expr_inner(&mut self) -> PResult<Expr> {
        match self.peek().kind {
            TokenKind::Keyword(Keyword::Let) => self.let_in(),
            TokenKind::Keyword(Keyword::Fun) => self.fun(),
            TokenKind::Keyword(Keyword::Function) => self.function(),
            TokenKind::Keyword(Keyword::If) => self.if_expr(),
            TokenKind::Keyword(Keyword::Match) => self.match_expr(),
            _ => self.infix(0),
        }
    }

    /// `let … in e`, a run of them read as one block.
    fn let_in(&mut self) -> PResult<Expr> {
        let start = self.peek().span;
        let mut stmts = Vec::new();
        while self.is_kw(Keyword::Let) {
            let binding_start = self.pos;
            stmts.extend(self.let_bindings()?);
            if let Err(d) = self.expect_kw(Keyword::In, "`in`") {
                self.missing_in = Some(binding_start);
                return Err(d);
            }
        }
        let (tail, tail_span) = self.spanned_expr()?;
        let span = start.merge(tail_span);
        let block = Block { stmts, tail: Some(Box::new(tail)), span };
        Ok(Expr::Block { block: Box::new(block), span })
    }

    fn fun(&mut self) -> PResult<Expr> {
        let kw = self.bump();
        let mut params = Vec::new();
        while !self.is(TokenKind::Arrow) {
            params.push(self.param()?.0);
        }
        if params.is_empty() {
            return Err(self.unexpected("a parameter"));
        }
        self.bump();
        let (body, body_span) = self.spanned_expr()?;
        let span = kw.span.merge(body_span);
        let (params, body) = patterned(params, body, body_span, &mut self.hidden);
        let mut lambda = self.lowering.params(params, body, body_span);
        if let Expr::Lambda { span: s, .. } = &mut lambda {
            *s = span;
        }
        Ok(lambda)
    }

    /// `function [|] p -> e | …`: one parameter and a match on it, as a written `fun`.
    fn function(&mut self) -> PResult<Expr> {
        let (param, body, body_span) = self.function_parts()?;
        let mut lambda = self.lowering.params(vec![param], body, body_span);
        if let Expr::Lambda { span, .. } = &mut lambda {
            *span = body_span;
        }
        Ok(lambda)
    }

    /// `function`'s hidden parameter and the match on it, which a missed case is reported at the
    /// keyword of, and the span from the keyword to the last arm. The parameter's own span is empty
    /// past the keyword, so the lambda, which starts at the keyword, reads as written rather than
    /// as `let f x = …` sugar.
    fn function_parts(&mut self) -> PResult<(Param, Expr, Span)> {
        let kw = self.bump();
        let param = self.hidden_param(Span::new(kw.span.end, kw.span.end), None);
        let scrutinee = Expr::Var { name: param.name.clone(), span: kw.span };
        let arms = self.arms()?;
        let span = kw.span.merge(arms.last().map_or(kw.span, |a| a.span));
        let body = Expr::Match { scrutinee: Box::new(scrutinee), arms, form: MatchForm::Match, span };
        Ok((param, body, span))
    }

    fn if_expr(&mut self) -> PResult<Expr> {
        let kw = self.bump();
        let cond = self.expr()?;
        self.expect_kw(Keyword::Then, "`then`")?;
        let (then, then_span) = self.spanned_expr()?;
        if !self.is_kw(Keyword::Else) {
            return Err(Diagnostic::error(
                self.peek().span,
                "an `if` needs an `else` here: without one it has no value",
            ));
        }
        self.bump();
        let (other, other_span) = self.spanned_expr()?;
        let span = kw.span.merge(other_span);
        let else_if = matches!(other, Expr::If { .. });
        let then_blk = Block { span: then_span, stmts: Vec::new(), tail: Some(Box::new(then)) };
        let else_blk = Block { span: other_span, stmts: Vec::new(), tail: Some(Box::new(other)) };
        Ok(Expr::If { cond: Box::new(cond), then_blk, else_blk: Some(else_blk), else_if, span })
    }

    fn match_expr(&mut self) -> PResult<Expr> {
        let kw = self.bump();
        let scrutinee = self.expr()?;
        self.expect_kw(Keyword::With, "`with`")?;
        let arms = self.arms()?;
        let span = kw.span.merge(arms.last().map_or(kw.span, |a| a.span));
        Ok(Expr::Match { scrutinee: Box::new(scrutinee), arms, form: MatchForm::Match, span })
    }

    /// `[|] p -> e | …`: the arms of a `match` or a `function`.
    fn arms(&mut self) -> PResult<Vec<MatchArm>> {
        if self.is(TokenKind::Bar) {
            self.bump();
        }
        let mut arms = vec![self.arm()?];
        while self.is(TokenKind::Bar) {
            self.bump();
            arms.push(self.arm()?);
        }
        Ok(arms)
    }

    fn arm(&mut self) -> PResult<MatchArm> {
        let start = self.peek().span;
        let pattern = self.pattern()?;
        let guard = if self.is_kw(Keyword::When) {
            self.bump();
            Some(self.expr()?)
        } else {
            None
        };
        self.expect(TokenKind::Arrow, "`->`")?;
        let (body, body_span) = self.spanned_expr()?;
        let span = start.merge(body_span);
        Ok(MatchArm { pattern, guard, body, span })
    }

    /// The loosest operand forms: an operator's right operand may be `let`, `fun`, `if` or `match`.
    fn operand(&mut self, min_bp: u8) -> PResult<Expr> {
        match self.peek().kind {
            TokenKind::Keyword(Keyword::Let | Keyword::Fun | Keyword::Function | Keyword::If | Keyword::Match) => {
                self.expr()
            }
            _ => self.infix(min_bp),
        }
    }

    fn infix(&mut self, min_bp: u8) -> PResult<Expr> {
        self.enter("expression")?;
        let result = self.infix_inner(min_bp);
        self.depth -= 1;
        result
    }

    /// An operator chain, whose height is where its lowered tree ends, folded into the enclosing one.
    fn infix_inner(&mut self, min_bp: u8) -> PResult<Expr> {
        let (depth, height) = (self.depth, self.height);
        self.height = depth;
        let result = self.infix_chain(min_bp);
        self.depth = depth;
        self.height = height.max(self.height);
        result
    }

    /// **A `|>` PUTS BOTH ITS OPERANDS TWO LEVELS DOWN**, in a block's `let` and its tail call, and its
    /// left operand under every later `|>` too, where a written operator nests neither. The passes after
    /// the parser recurse into that tree, and its first operand is read first, at the chain's own depth,
    /// so `bottom` follows where the tree ends: each operand's height above the chain, the deepest of
    /// them plus two at each `|>`. A chain whose tree would pass `MAX_PARSE_DEPTH` is refused at the
    /// `|>` that takes it there.
    fn infix_chain(&mut self, min_bp: u8) -> PResult<Expr> {
        // Where the chain's first operand is written, parentheses included, as `|>`'s and `@@`'s calls
        // start where their callee is written.
        let start = self.peek().span;
        // Prefix `-` binds tighter than `*`/`/`/`mod` `(14, 15)` and looser than application, so
        // `-f x` is `-(f x)`, `-a * b` is `(-a) * b`, and `f -3` stays binary because `-` is not in
        // `starts_atom`.
        let mut lhs = if self.is(TokenKind::Minus) {
            let minus = self.bump();
            let operand = self.infix(15)?;
            let span = minus.span.merge(self.tokens[self.pos - 1].span);
            Expr::Neg { operand: Box::new(operand), span }
        } else {
            self.application()?
        };
        let mut bottom = self.height;
        while let Some((op, lbp, rbp)) = binding_power(self.peek().kind)
            && lbp >= min_bp
        {
            let op_token = self.bump();
            let rhs_start = self.peek().span;
            // All at once, a partial application puts `h @@ x`'s operand under a block's `let`, as it does
            // `h (x)`'s, so the operand costs the level a parenthesis around it would.
            let apply = matches!(op, Infix::Apply);
            if apply {
                self.enter("expression")?;
            }
            let height = std::mem::replace(&mut self.height, self.depth);
            let rhs = self.operand(rbp)?;
            bottom = bottom.max(self.height);
            self.height = height.max(self.height);
            if apply {
                self.depth -= 1;
            }
            if matches!(op, Infix::Pipe) {
                bottom += 2;
                if bottom > MAX_PARSE_DEPTH {
                    return Err(Diagnostic::error(op_token.span, "expression nested too deeply"));
                }
            }
            let rhs_written = rhs_start.merge(self.tokens[self.pos - 1].span);
            let span = lhs.span().merge(rhs.span());
            lhs = match op {
                Infix::Bin(op) => Expr::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs), span },
                Infix::Cons => Expr::Cons { head: Box::new(lhs), tail: Box::new(rhs), span },
                Infix::Pipe => self.pipe(lhs, rhs, rhs_written, span),
                Infix::Apply => {
                    let span = start.merge(rhs_written);
                    Expr::Call { callee: Box::new(lhs), args: vec![rhs], span }
                }
            };
        }
        self.height = self.height.max(bottom);
        Ok(lhs)
    }

    /// `lhs |> rhs` as `let $argN = lhs in rhs $argN`, so `lhs` runs before `rhs`, in either currying
    /// mode one call of one argument. The call starts where `rhs` is written, `rhs_written`, so a callee
    /// written bare reads as bare (`arity`), and spans `rhs`; the block spans both operands, `span`.
    fn pipe(&mut self, lhs: Expr, rhs: Expr, rhs_written: Span, span: Span) -> Expr {
        let at = lhs.span();
        let name = format!("$arg{}", self.hidden);
        self.hidden += 1;
        let arg = Expr::Var { name: name.clone(), span: at };
        let bind = Stmt::Let { name, mutable: false, value: lhs, name_span: at, span: at, ty: None };
        let call_span = Span::new(rhs_written.start, rhs_written.end.max(rhs.span().end));
        let call = Expr::Call { callee: Box::new(rhs), args: vec![arg], span: call_span };
        let block = Block { stmts: vec![bind], tail: Some(Box::new(call)), span };
        Expr::Block { block: Box::new(block), span }
    }

    /// `f a b`, or `not a`.
    fn application(&mut self) -> PResult<Expr> {
        let t = self.peek();
        if t.kind == TokenKind::Keyword(Keyword::Not) {
            self.bump();
            if !self.starts_atom() {
                return Err(self.unexpected("`not`'s argument"));
            }
            let operand = self.atom()?;
            if self.starts_atom() {
                return Err(Diagnostic::error(self.peek().span, "`not` takes one argument: write `not (f x)`"));
            }
            let span = t.span.merge(operand.span());
            return Ok(Expr::Not { operand: Box::new(operand), span });
        }
        if t.kind == TokenKind::Ctor {
            return self.construct();
        }
        let callee = self.atom()?;
        self.applied(t, callee)
    }

    /// `callee`, which starts at `start`, applied to the atoms after it.
    fn applied(&mut self, start: Token, callee: Expr) -> PResult<Expr> {
        let mut args = Vec::new();
        while self.starts_atom() {
            args.push(self.atom()?);
        }
        let span = start.span.merge(self.tokens[self.pos - 1].span);
        Ok(self.lowering.apply(callee, args, span))
    }

    /// A constructor and its payload, `Some x` or `Rect (w, h)`: one call of every field, whatever the
    /// currying mode, or a nullary constructor alone. A `.` after it makes it a library module instead,
    /// whose function is applied as any callee is.
    fn construct(&mut self) -> PResult<Expr> {
        let tok = self.bump();
        if self.is(TokenKind::Dot) {
            let callee = self.library_name(tok)?;
            return self.applied(tok, callee);
        }
        let (name, ctor) = self.constructor(tok)?;
        if !self.starts_atom() {
            return Ok(self.constructor_atom(tok, &name, &ctor));
        }
        let callee = qualified(&ctor.owner, tok, &name);
        // Only a constructor of several fields reads `(a, b)` as its fields; one field takes an atom,
        // which may be a tuple.
        let mut args = match self.peek().kind {
            _ if ctor.arity == 0 => Vec::new(),
            TokenKind::LParen if ctor.arity > 1 => self.payload()?,
            _ => vec![self.atom()?],
        };
        // Retain the constructor and all its arguments for navigation even when a run is refused.
        let grouped = args.len();
        while self.starts_atom() {
            args.push(self.atom()?);
        }
        let given = args.len();
        let span = tok.span.merge(self.tokens[self.pos - 1].span);
        if given != ctor.arity {
            self.diags.push(Diagnostic::error(span, format!("{}, but is given {given}", takes(&name, ctor.arity))));
        } else if given != grouped {
            let requirement = takes(&name, ctor.arity);
            let message = format!("{requirement}; put all fields together in parentheses, separated by commas");
            self.diags.push(Diagnostic::error(span, message));
        }
        Ok(Expr::Call { callee: Box::new(callee), args, span })
    }

    /// `(e1, …, ek)` after a constructor: its fields.
    fn payload(&mut self) -> PResult<Vec<Expr>> {
        let open = self.bump();
        if self.is(TokenKind::RParen) {
            return Err(Diagnostic::error(open.span.merge(self.peek().span), "`()` is not supported"));
        }
        let first = self.peek().span;
        let mut fields = vec![self.expr()?];
        while self.is(TokenKind::Comma) {
            self.bump();
            fields.push(self.expr()?);
        }
        // An annotated group is one value whatever it holds, `(a, b : t)` a tuple.
        if self.is(TokenKind::Colon) {
            return Ok(vec![self.annotated(open.span, first, fields)?]);
        }
        self.expect(TokenKind::RParen, "`,` or `)`")?;
        Ok(fields)
    }

    /// `Module.name`, the `.` next after the module at `module`: an `Expr::Var` named as written, spanning
    /// both halves. No binding's name holds a `.`, so only the library answers it. Reading one fixes
    /// `Program.curried` to the mode, as the library a program reaches is the one built in its mode.
    fn library_name(&mut self, module: Token) -> PResult<Expr> {
        self.bump();
        let module_name = self.text(module.span).to_string();
        if !self.is(TokenKind::Ident) {
            return Err(self.unexpected(&format!("a function name after `{module_name}.`")));
        }
        let member = self.bump();
        self.lowering.split = true;
        let name = format!("{module_name}.{}", self.text(member.span));
        Ok(Expr::Var { name, span: module.span.merge(member.span) })
    }

    /// The type and arity of the constructor `tok` names, which an earlier declaration or the library
    /// declares.
    fn constructor(&self, tok: Token) -> PResult<(String, Ctor)> {
        let name = self.text(tok.span).to_string();
        match self.ctors.get(&name).or_else(|| self.library_ctors.get(&name)) {
            Some(ctor) => Ok((name, ctor.clone())),
            None => Err(Diagnostic::error(tok.span, format!("unbound constructor `{name}`"))),
        }
    }

    fn constructor_atom(&mut self, tok: Token, name: &str, ctor: &Ctor) -> Expr {
        if ctor.arity > 0 {
            // Keep the known reference in the navigation tree even though a run will be refused.
            self.diags.push(bare_constructor(name, ctor.arity, tok.span));
        }
        qualified(&ctor.owner, tok, name)
    }

    fn starts_atom(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Nat(_)
                | TokenKind::Char(_)
                | TokenKind::Str
                | TokenKind::Ident
                | TokenKind::Ctor
                | TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::Keyword(Keyword::True | Keyword::False)
        )
    }

    /// A primary expression and the fields read from it, `p.x.y`: a field read binds tighter than
    /// application and `not`, so `f p.x` is `f (p.x)`.
    ///
    /// **EACH FIELD READ COSTS ONE LEVEL OF `MAX_PARSE_DEPTH`, ON TOP OF ITS RECEIVER'S HEIGHT.** The arity
    /// pass, typeck, desugar and hover recurse into a read's receiver, and every tree level they recurse
    /// into costs a parse level while it is parsed, so `height` after the receiver is where its tree
    /// ends. Charged from there, `((p.x…).x…).x…` cannot stack chains that each fit into a spine past
    /// the limit; the levels are given back when the chain ends, and its height folds into the enclosing
    /// one.
    fn atom(&mut self) -> PResult<Expr> {
        let (depth, height) = (self.depth, self.height);
        self.height = depth;
        let result = self.atom_inner();
        self.depth = depth;
        self.height = height.max(self.height);
        result
    }

    fn atom_inner(&mut self) -> PResult<Expr> {
        let mut expr = self.primary()?;
        self.depth = self.height;
        while self.is(TokenKind::Dot) {
            self.bump();
            if !self.is(TokenKind::Ident) {
                return Err(self.unexpected("a field name after `.`"));
            }
            let name_tok = self.bump();
            self.depth += 1;
            if self.depth > MAX_PARSE_DEPTH {
                return Err(Diagnostic::error(name_tok.span, "field chain nested too deeply"));
            }
            self.height = self.depth;
            let name = self.text(name_tok.span).to_string();
            let span = expr.span().merge(name_tok.span);
            expr = Expr::Field { recv: Box::new(expr), name, name_span: name_tok.span, span };
        }
        Ok(expr)
    }

    fn primary(&mut self) -> PResult<Expr> {
        let t = self.peek();
        match t.kind {
            TokenKind::Nat(value) => {
                self.bump();
                Ok(Expr::Nat { value, span: t.span })
            }
            TokenKind::Keyword(kw @ (Keyword::True | Keyword::False)) => {
                self.bump();
                Ok(Expr::Bool { value: kw == Keyword::True, span: t.span })
            }
            TokenKind::Char(value) => {
                self.bump();
                Ok(Expr::Char { value, span: t.span })
            }
            TokenKind::Str => {
                self.bump();
                Ok(Expr::Str { chars: self.string_chars(t.span), span: t.span })
            }
            TokenKind::Ident => {
                self.bump();
                Ok(Expr::Var { name: self.text(t.span).to_string(), span: t.span })
            }
            // A constructor as an argument takes no payload: `f Some x` passes `Some` to `f`.
            TokenKind::Ctor => {
                self.bump();
                if self.is(TokenKind::Dot) {
                    return self.library_name(t);
                }
                let (name, ctor) = self.constructor(t)?;
                Ok(self.constructor_atom(t, &name, &ctor))
            }
            TokenKind::LParen => {
                self.bump();
                if self.is(TokenKind::RParen) {
                    return Err(Diagnostic::error(t.span.merge(self.peek().span), "`()` is not supported"));
                }
                let start = self.peek().span;
                let inner = self.expr()?;
                match self.peek().kind {
                    TokenKind::Colon => self.annotated(t.span, start, vec![inner]),
                    TokenKind::Comma => self.tuple(t.span, start, inner),
                    _ => {
                        self.expect(TokenKind::RParen, "`)`")?;
                        Ok(inner)
                    }
                }
            }
            TokenKind::LBracket => {
                self.bump();
                let mut items = Vec::new();
                while !self.is(TokenKind::RBracket) {
                    items.push(self.expr()?);
                    if self.is(TokenKind::Semi) {
                        self.bump();
                    } else if !self.is(TokenKind::RBracket) {
                        return Err(self.list_separator());
                    }
                }
                let close = self.bump();
                Ok(Expr::List { items, span: t.span.merge(close.span) })
            }
            TokenKind::LBrace => self.record(),
            _ => Err(self.unexpected("an expression")),
        }
    }

    /// `{ f = p; g; … }`, a trailing `; _` or `;` allowed: a value of the record type that declares its
    /// first known field, each field written matching its pattern. A field alone, `g`, binds the variable
    /// `g`. **`rest` IS ALWAYS SET**, at no width where no `_` is written: a field left out matches
    /// anything in rxML, and the checker reads a `None` as every field being written.
    fn record_pattern(&mut self) -> PResult<Pattern> {
        let open = self.bump();
        let mut fields = Vec::new();
        let mut rest = None;
        while !self.is(TokenKind::RBrace) {
            if self.is(TokenKind::Underscore) {
                rest = Some(self.bump().span);
                if self.is(TokenKind::Semi) {
                    self.bump();
                }
                if !self.is(TokenKind::RBrace) {
                    return Err(self.unexpected("`}`"));
                }
                break;
            }
            fields.push(self.field_pattern()?);
            if self.is(TokenKind::Semi) {
                self.bump();
            } else if self.is(TokenKind::Colon) {
                return Err(Diagnostic::error(self.peek().span, "a pattern cannot be annotated"));
            } else if !self.is(TokenKind::RBrace) {
                return Err(self.unexpected("`;` or `}`"));
            }
        }
        let close = self.bump();
        let span = open.span.merge(close.span);
        if fields.is_empty() {
            return Err(Diagnostic::error(span, "a record pattern needs at least one field"));
        }
        let name = self.record_owner(fields.iter().map(|f| (f.name.as_str(), f.name_span)));
        let name_span = Span::new(open.span.start, open.span.start);
        let rest = rest.or(Some(Span::new(close.span.start, close.span.start)));
        Ok(Pattern { kind: PatternKind::Record { name, name_span, fields, rest }, span })
    }

    /// `f = p`, or `f` alone, which binds the variable `f`.
    fn field_pattern(&mut self) -> PResult<FieldPat> {
        let name_tok = self.peek();
        if name_tok.kind != TokenKind::Ident {
            return Err(self.unexpected("a field name"));
        }
        self.bump();
        let name = self.text(name_tok.span).to_string();
        let shorthand = !self.is(TokenKind::Eq);
        let pattern = if shorthand {
            Pattern { kind: PatternKind::Binding(name.clone()), span: name_tok.span }
        } else {
            self.bump();
            self.pattern()?
        };
        Ok(FieldPat { name, name_span: name_tok.span, pattern, shorthand })
    }

    /// The record type that declares the first known one of `fields`, or `""` when none is known. Every
    /// field is checked, so each unbound one is reported.
    fn record_owner<'f>(&mut self, fields: impl Iterator<Item = (&'f str, Span)>) -> String {
        let mut owner = None;
        for (name, span) in fields {
            if let Some(o) = self.fields.get(name) {
                owner.get_or_insert_with(|| o.clone());
            } else {
                self.diags.push(Diagnostic::error(span, format!("unbound record field `{name}`")));
            }
        }
        owner.unwrap_or_default()
    }

    /// `{ f = e; g; … }` or `{ base with f = e; … }`, a trailing `;` allowed: a record of the type that
    /// declares its first field. A field alone, `g`, reads the variable `g`. The base is read first and
    /// the fields after it, in the order they are written.
    fn record(&mut self) -> PResult<Expr> {
        let open = self.bump();
        if self.is(TokenKind::RBrace) {
            let message = "a record expression needs at least one field";
            return Err(Diagnostic::error(open.span.merge(self.peek().span), message));
        }
        let literal = self.is(TokenKind::Ident)
            && matches!(self.peek_at(1).kind, TokenKind::Eq | TokenKind::Semi | TokenKind::RBrace);
        let base = if literal {
            None
        } else {
            let base = self.expr()?;
            self.expect_kw(Keyword::With, "`with`")?;
            if self.is(TokenKind::RBrace) {
                return Err(self.unexpected("a field after `with`"));
            }
            Some(Box::new(base))
        };
        let mut fields = Vec::new();
        while !self.is(TokenKind::RBrace) {
            fields.push(self.field_init()?);
            if self.is(TokenKind::Semi) {
                self.bump();
            } else if !self.is(TokenKind::RBrace) {
                return Err(self.unexpected("`;` or `}`"));
            }
        }
        let close = self.bump();
        // The first known field names the type, so a navigation tree keeps the literal.
        let name = self.record_owner(fields.iter().map(|f| (f.name.as_str(), f.name_span)));
        let name_span = Span::new(open.span.start, open.span.start);
        Ok(Expr::RecordLit { name, name_span, fields, base, written: None, span: open.span.merge(close.span) })
    }

    /// `f = e`, or `f` alone, which reads the variable `f`.
    fn field_init(&mut self) -> PResult<FieldInit> {
        let name_tok = self.peek();
        if name_tok.kind != TokenKind::Ident {
            return Err(self.unexpected("a field name"));
        }
        self.bump();
        let name = self.text(name_tok.span).to_string();
        if !self.is(TokenKind::Eq) {
            let value = Expr::Var { name: name.clone(), span: name_tok.span };
            return Ok(FieldInit { name, name_span: name_tok.span, value, shorthand: true });
        }
        self.bump();
        let value = self.expr()?;
        Ok(FieldInit { name, name_span: name_tok.span, value, shorthand: false })
    }

    /// `(e : t)` or `(e1, e2, … : t)` after the `(` at `open`, whose `items` start at `start`, with the
    /// parser at the `:`. Several items are one tuple, which spans them alone, so a mismatch points at
    /// them and not at the type.
    fn annotated(&mut self, open: Span, start: Span, mut items: Vec<Expr>) -> PResult<Expr> {
        let items_span = start.merge(self.tokens[self.pos - 1].span);
        self.bump();
        let (ty, _) = self.ty()?;
        let close = self.expect(TokenKind::RParen, "`)`")?;
        let operand = match items.pop() {
            Some(only) if items.is_empty() => only,
            last => {
                items.extend(last);
                Expr::Tuple { items, span: items_span }
            }
        };
        Ok(Expr::Annotated { operand: Box::new(operand), ty, span: open.merge(close.span) })
    }

    /// `(e1, e2, …)` or `(e1, e2, … : t)` from its first part `first`, which starts at `start` after the `(`
    /// at `open`, with the parser at the first comma.
    fn tuple(&mut self, open: Span, start: Span, first: Expr) -> PResult<Expr> {
        let mut items = vec![first];
        while self.is(TokenKind::Comma) {
            let comma = self.bump();
            if items.len() == MAX_TUPLE_PARTS {
                return Err(Diagnostic::error(comma.span, format!("a tuple has at most {MAX_TUPLE_PARTS} parts")));
            }
            items.push(self.expr()?);
        }
        if self.is(TokenKind::Colon) {
            return self.annotated(open, start, items);
        }
        let close = self.expect(TokenKind::RParen, "`,` or `)`")?;
        Ok(Expr::Tuple { items, span: open.merge(close.span) })
    }

    /// The characters of the string literal at `span`, each with the span that spells it.
    fn string_chars(&self, span: Span) -> Vec<(char, Span)> {
        crate::escape::scan_in(self.src, span.start, Language::Ml).chars
    }

    /// The refusal for what ends a list item but `;` or `]`: OCaml reads `[1, 2]` as a list of one pair.
    fn list_separator(&self) -> Diagnostic {
        if self.is(TokenKind::Comma) {
            let message = "separate list items with `;`, or write a tuple in parentheses, `[(a, b)]`";
            return Diagnostic::error(self.peek().span, message);
        }
        self.unexpected("`;` or `]`")
    }

    /// A pattern: `p as x`, the loosest, naming what `p` matches, of alternatives `p | q`, each a `::`
    /// chain (right) of atoms.
    fn pattern(&mut self) -> PResult<Pattern> {
        Ok(self.pattern_in(Parts::None)?.0)
    }

    /// A pattern in which `,` joins `parts`, and whether its outermost node is a run of them joined here.
    fn pattern_in(&mut self, parts: Parts) -> PResult<(Pattern, bool)> {
        self.enter("pattern")?;
        let result = self.pattern_inner(parts);
        self.depth -= 1;
        result
    }

    /// A pattern whose height is where its tree ends, folded into the enclosing one.
    fn pattern_inner(&mut self, parts: Parts) -> PResult<(Pattern, bool)> {
        let (depth, height) = (self.depth, self.height);
        self.height = depth;
        let result = self.as_chain(parts);
        self.depth = depth;
        self.height = height.max(self.height);
        result
    }

    /// Alternatives, then `as` and, in parentheses, `,`, as OCaml reads them: `(p, q as x)` names the
    /// pair, and what an `as` builds goes on as the left side of a later `,` or `|`, so `(p as x, q)`
    /// names its first part. **AN `as`, AND A `,` OR `|` AFTER A NODE BUILT HERE, HOLDS WHAT CAME BEFORE
    /// ONE LEVEL DOWN**, which the passes recurse into, so it costs a level of `MAX_PARSE_DEPTH` on top
    /// of the height that reached; a first tuple stands where its parentheses already paid. Later parts
    /// and alternatives stand beside what came before, so they are read from where the pattern began.
    fn as_chain(&mut self, parts: Parts) -> PResult<(Pattern, bool)> {
        let start = self.depth;
        let mut pattern = self.or_pattern()?;
        let mut joined = false;
        let mut built = false;
        loop {
            if parts != Parts::None && self.is(TokenKind::Comma) {
                if built {
                    self.depth = self.height;
                    self.enter("pattern")?;
                }
                self.depth = start;
                pattern = self.joined(parts, pattern)?;
                joined = true;
                built = true;
            } else if self.is_kw(Keyword::As) {
                self.bump();
                self.depth = self.height;
                self.enter("pattern")?;
                let t = self.peek();
                if t.kind != TokenKind::Ident {
                    return Err(self.unexpected("a variable name after `as`"));
                }
                self.bump();
                let span = pattern.span.merge(t.span);
                let name = self.text(t.span).to_string();
                let kind = PatternKind::As { pattern: Box::new(pattern), name, name_span: t.span };
                pattern = Pattern { kind, span };
                joined = false;
                built = true;
                if self.is(TokenKind::Bar) {
                    self.depth = self.height;
                    self.enter("pattern")?;
                    self.depth = start;
                    pattern = self.alternatives(pattern)?;
                }
            } else {
                return Ok((pattern, joined));
            }
        }
    }

    /// `first, p, …` with the parser at the first `,`: a tuple's parts or a constructor's fields, each
    /// a run of alternatives, which an `as` after the run names together.
    fn joined(&mut self, parts: Parts, first: Pattern) -> PResult<Pattern> {
        let mut all = vec![first];
        while self.is(TokenKind::Comma) {
            let comma = self.bump();
            if parts == Parts::Tuple && all.len() == MAX_TUPLE_PARTS {
                let message = format!("a tuple pattern has at most {MAX_TUPLE_PARTS} parts");
                return Err(Diagnostic::error(comma.span, message));
            }
            if parts == Parts::Fields && all.len() == crate::pattern::MAX_VARIANT_PATTERN_FIELDS {
                return Err(too_many_fields(self.peek().span));
            }
            all.push(self.or_pattern()?);
        }
        let span = all[0].span.merge(all[all.len() - 1].span);
        Ok(Pattern { kind: PatternKind::Tuple(all), span })
    }

    fn or_pattern(&mut self) -> PResult<Pattern> {
        let first = self.cons_pattern()?;
        if !self.is(TokenKind::Bar) {
            return Ok(first);
        }
        self.alternatives(first)
    }

    /// `first | p | …` with the parser at the first `|`.
    fn alternatives(&mut self, first: Pattern) -> PResult<Pattern> {
        let mut alternatives = vec![first];
        while self.is(TokenKind::Bar) {
            self.bump();
            alternatives.push(self.cons_pattern()?);
        }
        let span = alternatives[0].span.merge(alternatives[alternatives.len() - 1].span);
        Ok(Pattern { kind: PatternKind::Or(alternatives), span })
    }

    fn cons_pattern(&mut self) -> PResult<Pattern> {
        let head = if self.is(TokenKind::Ctor) { self.constructor_pattern(true)? } else { self.atom_pattern()? };
        if !self.is(TokenKind::ColonColon) {
            return Ok(head);
        }
        self.bump();
        self.enter("pattern")?;
        let tail = self.cons_pattern();
        self.depth -= 1;
        cons_pattern(head, tail?)
    }

    /// `C`, `C p`, `C (p1, …, pk)` or a lone wildcard, which matches every field. Without
    /// `payload`, as an atom, the constructor takes no fields.
    fn constructor_pattern(&mut self, payload: bool) -> PResult<Pattern> {
        let tok = self.bump();
        let (name, ctor) = self.constructor(tok)?;
        let given = payload && self.starts_atom_pattern();
        let mut fields = match self.peek().kind {
            _ if !given => Vec::new(),
            TokenKind::LParen if ctor.arity > 1 => self.pattern_payload()?,
            _ => vec![self.atom_pattern()?],
        };
        if let [field] = fields.as_slice()
            && matches!(field.kind, PatternKind::Wildcard)
            && ctor.arity > 1
        {
            if ctor.arity > crate::pattern::MAX_VARIANT_PATTERN_FIELDS {
                return Err(too_many_fields(field.span));
            }
            self.wildcard_fields_left = self.wildcard_fields_left.checked_sub(ctor.arity - 1).ok_or_else(|| {
                let message = format!("rxML program exceeds the constructor wildcard expansion limit of {MAX_TOKENS}");
                Diagnostic::error(field.span, message)
            })?;
            fields.resize(ctor.arity, field.clone());
        }
        let span = tok.span.merge(self.tokens[self.pos - 1].span);
        if fields.len() != ctor.arity {
            let message = format!("{}, but the pattern gives {}", takes(&name, ctor.arity), fields.len());
            return Err(Diagnostic::error(span, message));
        }
        let ty_span = Span::new(tok.span.start, tok.span.start);
        let fields = (ctor.arity > 0).then_some(fields);
        let kind = PatternKind::Variant { ty: ctor.owner, ty_span, variant: name, variant_span: tok.span, fields };
        Ok(Pattern { kind, span })
    }

    /// `(p1, …, pk)` after a constructor: its fields' patterns.
    fn pattern_payload(&mut self) -> PResult<Vec<Pattern>> {
        self.bump();
        let (inner, joined) = self.pattern_in(Parts::Fields)?;
        if self.is(TokenKind::Colon) {
            return Err(Diagnostic::error(self.peek().span, "a pattern cannot be annotated"));
        }
        self.expect(TokenKind::RParen, "`,` or `)`")?;
        Ok(match inner.kind {
            PatternKind::Tuple(fields) if joined => fields,
            _ => vec![inner],
        })
    }

    fn starts_atom_pattern(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Underscore
                | TokenKind::Ident
                | TokenKind::Ctor
                | TokenKind::Nat(_)
                | TokenKind::Minus
                | TokenKind::Char(_)
                | TokenKind::Str
                | TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace
                | TokenKind::Keyword(Keyword::True | Keyword::False)
        )
    }

    fn atom_pattern(&mut self) -> PResult<Pattern> {
        let t = self.peek();
        let kind = match t.kind {
            TokenKind::Ctor => return self.constructor_pattern(false),
            TokenKind::Underscore => PatternKind::Wildcard,
            TokenKind::Ident => PatternKind::Binding(self.text(t.span).to_string()),
            TokenKind::Nat(n) => PatternKind::Nat(n),
            TokenKind::Minus => {
                self.bump();
                let num = self.peek();
                let TokenKind::Nat(v) = num.kind else {
                    return Err(self.unexpected("an integer literal after `-`"));
                };
                self.bump();
                let span = t.span.merge(num.span);
                let digits = self.text(num.span);
                // Digits past every `nat` are the lexer's error already.
                if v > i64::MIN.unsigned_abs() && digits.parse::<u64>().is_ok() {
                    return Err(Diagnostic::error(
                        span,
                        format!("integer literal `-{digits}` is out of range for `int`"),
                    ));
                }
                return Ok(Pattern { kind: PatternKind::Int(v.cast_signed().wrapping_neg()), span });
            }
            TokenKind::Char(c) => PatternKind::Char(c),
            TokenKind::Str => PatternKind::Str(self.string_chars(t.span)),
            TokenKind::Keyword(kw @ (Keyword::True | Keyword::False)) => PatternKind::Bool(kw == Keyword::True),
            TokenKind::LBrace => return self.record_pattern(),
            TokenKind::LParen => {
                self.bump();
                let (inner, joined) = self.pattern_in(Parts::Tuple)?;
                if self.is(TokenKind::Colon) {
                    return Err(Diagnostic::error(self.peek().span, "a pattern cannot be annotated"));
                }
                let close = self.expect(TokenKind::RParen, if joined { "`,` or `)`" } else { "`)`" })?;
                // A binding keeps its name's span, which navigation highlights.
                let span =
                    if matches!(inner.kind, PatternKind::Binding(_)) { inner.span } else { t.span.merge(close.span) };
                return Ok(Pattern { kind: inner.kind, span });
            }
            TokenKind::LBracket => {
                self.bump();
                let mut items = Vec::new();
                while !self.is(TokenKind::RBracket) {
                    items.push(self.pattern()?);
                    if self.is(TokenKind::Semi) {
                        self.bump();
                    } else if !self.is(TokenKind::RBracket) {
                        return Err(self.list_separator());
                    }
                }
                let close = self.bump();
                return Ok(Pattern { kind: PatternKind::List { items, tail: None }, span: t.span.merge(close.span) });
            }
            _ => return Err(self.unexpected("a pattern")),
        };
        self.bump();
        Ok(Pattern { kind, span: t.span })
    }
}

/// The refusal for a parameter written as a pattern no parameter takes, `0` or `(x :: r)`.
fn not_a_parameter(span: Span) -> Diagnostic {
    Diagnostic::error(span, "a parameter is a name, `_`, or a tuple or record pattern")
}

pub(super) fn type_too_deep(span: Span) -> Diagnostic {
    Diagnostic::error(span, "type nested too deeply")
}

fn too_many_fields(span: Span) -> Diagnostic {
    let max = crate::pattern::MAX_VARIANT_PATTERN_FIELDS;
    Diagnostic::error(span, format!("a constructor pattern has at most {max} fields"))
}

fn unbound_type(name: &str, span: Span) -> Diagnostic {
    Diagnostic::error(span, format!("unbound type constructor `{name}`"))
}

/// "takes 2 arguments" or "takes 1 argument".
fn takes(name: &str, arity: usize) -> String {
    let s = if arity == 1 { "" } else { "s" };
    format!("the constructor `{name}` takes {arity} argument{s}")
}

/// The refusal for a constructor of fields written where a value stands, `f Square` or `Square`
/// alone, which suggests the function that takes its fields.
fn bare_constructor(name: &str, arity: usize, span: Span) -> Diagnostic {
    let requirement = takes(name, arity);
    let (params, payload) = match arity {
        1 => ("x", "x"),
        2 => ("x y", "(x, y)"),
        3 => ("x y z", "(x, y, z)"),
        _ => {
            let message = format!(
                "{requirement}; as a function, write a lambda that passes its parameters together in parentheses, \
                 separated by commas"
            );
            return Diagnostic::error(span, message);
        }
    };
    let message = format!("{requirement}; as a function, write `fun {params} -> {name} {payload}`");
    Diagnostic::error(span, message)
}

/// `Type::Variant` as an ML constructor names it: no type is written, so the type's span is empty at
/// the constructor's start, and navigation reads no type occurrence there.
fn qualified(owner: &str, tok: Token, name: &str) -> Expr {
    Expr::Qualified {
        ty: owner.to_string(),
        ty_span: Span::new(tok.span.start, tok.span.start),
        variant: name.to_string(),
        variant_span: tok.span,
        span: tok.span,
    }
}

enum Infix {
    Bin(BinOp),
    Cons,
    /// `a |> f`, `f a` with `a` run first.
    Pipe,
    /// `f @@ a`, `f a`.
    Apply,
}

/// An infix operator, its left binding power, and the power its right operand parses at: a right
/// operand at the operator's own power makes it right-associative.
fn binding_power(kind: TokenKind) -> Option<(Infix, u8, u8)> {
    let bin = |op, lbp, rbp| Some((Infix::Bin(op), lbp, rbp));
    match kind {
        TokenKind::OrOr => bin(BinOp::Or, 2, 2),
        TokenKind::AndAnd => bin(BinOp::And, 4, 4),
        TokenKind::Eq => bin(BinOp::Eq, 6, 7),
        TokenKind::Ne => bin(BinOp::Ne, 6, 7),
        TokenKind::Lt => bin(BinOp::Lt, 6, 7),
        TokenKind::Gt => bin(BinOp::Gt, 6, 7),
        TokenKind::Le => bin(BinOp::Le, 6, 7),
        TokenKind::Ge => bin(BinOp::Ge, 6, 7),
        // OCaml's levels: `|>` with the comparisons, left; `@@` with `^`, right.
        TokenKind::PipeGt => Some((Infix::Pipe, 6, 7)),
        TokenKind::Caret => bin(BinOp::Concat, 8, 8),
        TokenKind::AtAt => Some((Infix::Apply, 8, 8)),
        TokenKind::ColonColon => Some((Infix::Cons, 10, 10)),
        TokenKind::Plus => bin(BinOp::Add, 12, 13),
        TokenKind::Minus => bin(BinOp::Sub, 12, 13),
        TokenKind::Star => bin(BinOp::Mul, 14, 15),
        TokenKind::Slash => bin(BinOp::Div, 14, 15),
        TokenKind::Keyword(Keyword::Mod) => bin(BinOp::Mod, 14, 15),
        _ => None,
    }
}

#[cfg(test)]
mod library_seeds {
    use super::{LIBRARY_OPTION, library_ctors};
    use crate::ast::Stmt;
    use crate::language::Language;

    /// The seeded type and constructors are the ones the library's file declares.
    #[test]
    fn the_seeds_are_the_librarys_option() {
        let [option] = crate::library::types(Language::Ml) else { panic!("rxML's library declares one type") };
        let Stmt::SumType { name, variants, .. } = &option.stmt else { panic!("`option` is a sum type") };
        assert_eq!(name, LIBRARY_OPTION);
        let mut declared: Vec<(String, String, usize)> =
            variants.iter().map(|v| (v.name.clone(), name.clone(), v.fields.len())).collect();
        let mut seeded: Vec<(String, String, usize)> =
            library_ctors().into_iter().map(|(ctor, c)| (ctor, c.owner, c.arity)).collect();
        declared.sort();
        seeded.sort();
        assert_eq!(seeded, declared);
    }
}
