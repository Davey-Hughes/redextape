//! The `.rxml` parser: tokens to the shared surface AST, through `lower`. A top-level item that fails is
//! recorded and skipped to the next item, so navigation still sees the rest of a broken file.
//!
//! Precedence, loosest first: `let`, `fun`, `if` and `match`, which reach as far right as they can and
//! may stand as an operator's right operand; `||`, `&&` (both right); comparisons (left); `::` (right);
//! `+ -`; `*`; application (left); `not`, which takes one argument.

use super::lexer::{Keyword, Token, TokenKind, lex};
use super::lower::{Binding, Lowering, cons_pattern, type_name};
use crate::ast::{
    BinOp, Block, Expr, MatchArm, MatchForm, Param, Pattern, PatternKind, Program, Stmt, TypeExpr, TypeExprKind,
};
use crate::diagnostic::Diagnostic;
use crate::language::{Currying, Language, ParseFor};
use crate::parser::{MAX_PARSE_DEPTH, MAX_TOKENS};
use crate::span::Span;

type PResult<T> = Result<T, Diagnostic>;

/// A parse of `src` lowered as `currying` says, and its diagnostics. `None` for `ParseFor::Run` unless
/// all of `src` lexed, parsed and lowered cleanly, and for `ParseFor::Nav` only past `MAX_TOKENS`.
pub(crate) fn parse(src: &str, purpose: ParseFor, currying: Currying) -> (Option<Program>, Vec<Diagnostic>) {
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
    let mut p = Parser { tokens, pos: 0, depth: 0, missing_in: None, src, diags: Vec::new(), lowering };
    let mut program = p.program();
    program.curried = currying == Currying::Curried && p.lowering.split;
    diags.extend(p.diags);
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
    missing_in: Option<usize>,
    src: &'a str,
    diags: Vec<Diagnostic>,
    lowering: Lowering,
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
            TokenKind::Unsupported => format!("`{}` is not supported in the ML-like front-end", self.text(t.span)),
            TokenKind::Comma => "tuples are not supported: separate list items with `;`".to_string(),
            TokenKind::Semi => "sequencing with `;` is not supported".to_string(),
            _ => format!("expected {what}, found `{}`", self.text(t.span)),
        };
        Diagnostic::error(t.span, message)
    }

    fn enter(&mut self, what: &str) -> PResult<()> {
        if self.depth == MAX_PARSE_DEPTH {
            return Err(Diagnostic::error(self.peek().span, format!("{what} nested too deeply")));
        }
        self.depth += 1;
        Ok(())
    }

    fn program(&mut self) -> Program {
        let mut stmts = Vec::new();
        let mut main = Main::NotYet;
        while !self.is(TokenKind::Eof) {
            if self.is(TokenKind::SemiSemi) {
                self.bump();
                continue;
            }
            let start = self.pos;
            match self.item(&mut main) {
                Ok(items) => stmts.extend(items),
                Err(d) => {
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
                self.diags.push(Diagnostic::error(end, "an ML-like program ends with `let main = …`, which it lacks"));
                None
            }
        };
        let block = Block { stmts, tail, span: Span::new(0, self.src.len()) };
        Program { block, language: Language::Ml, curried: false }
    }

    /// Back to a swallowed `let` only if the parser missed its `in` at an item boundary. A `let` at
    /// the same indentation or less can start a new item, unless a group is still open around it.
    /// Otherwise move forward, keeping the original error.
    fn skip_to_next_item(&mut self, start: usize) -> Option<Span> {
        let indent = self.line_indent(self.tokens[start].span).unwrap_or(0);
        let restart = self.missing_in.take();
        // A parsed binding can end at an inline `let`; forward scanning needs a line boundary.
        if let Some(i) = restart
            && (self.is_kw(Keyword::Let) || self.at_item_boundary())
            && self.line_indent(self.tokens[i].span).is_some_and(|column| column <= indent)
            && !self.in_group(start, i)
        {
            self.pos = i;
            return Some(self.tokens[i].span);
        }
        self.pos = self.pos.max(start + 1);
        while !self.at_item_boundary() {
            self.bump();
        }
        None
    }

    fn at_item_boundary(&self) -> bool {
        self.is(TokenKind::Eof)
            || self.is(TokenKind::SemiSemi)
            || (self.is_kw(Keyword::Let) && self.line_indent(self.peek().span).is_some())
    }

    fn line_indent(&self, span: Span) -> Option<usize> {
        let prefix = self.src[..span.start].rsplit('\n').next()?;
        prefix.trim().is_empty().then_some(prefix.len())
    }

    fn in_group(&self, start: usize, at: usize) -> bool {
        self.tokens[start..at].iter().fold(0, |depth: usize, token| match token.kind {
            TokenKind::LParen | TokenKind::LBracket => depth + 1,
            TokenKind::RParen | TokenKind::RBracket => depth.saturating_sub(1),
            _ => depth,
        }) != 0
    }

    /// One top-level `let`, or `let rec … and …`. `let main = e` makes `e` the program's tail.
    fn item(&mut self, main: &mut Main) -> PResult<Vec<Stmt>> {
        if !self.is_kw(Keyword::Let) {
            return Err(match self.peek().kind {
                TokenKind::Unsupported => self.unexpected("`let`"),
                _ => Diagnostic::error(
                    self.peek().span,
                    "a top-level item is a `let`: write the program's value as `let main = …`",
                ),
            });
        }
        if let Main::Found(_) = main {
            return Err(Diagnostic::error(
                self.peek().span,
                "nothing may follow `let main = …`, the program's last item",
            ));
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
        let b = Binding { name, name_span: name_tok.span, params, ret, body, body_span, span };
        Ok(self.lowering.binding(b, rec.then_some(first)))
    }

    /// `x` or `(x : t)`, with the depth of its type after a missing annotation becomes `_`.
    fn param(&mut self) -> PResult<(Param, usize)> {
        match self.peek().kind {
            TokenKind::Ident => {
                let t = self.bump();
                Ok((Param { name: self.text(t.span).to_string(), span: t.span, ty: None }, 1))
            }
            TokenKind::LParen
                if self.peek_at(1).kind == TokenKind::Ident && self.peek_at(2).kind == TokenKind::Colon =>
            {
                self.bump();
                let t = self.bump();
                self.bump();
                let (ty, depth) = self.ty()?;
                self.expect(TokenKind::RParen, "`)`")?;
                Ok((Param { name: self.text(t.span).to_string(), span: t.span, ty: Some(ty) }, depth))
            }
            _ => Err(self.unexpected("a parameter name or `(name : type)`")),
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
        let (input, depth) = self.ty_postfix()?;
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

    fn ty_postfix(&mut self) -> PResult<(TypeExpr, usize)> {
        let t = self.peek();
        let (mut ty, mut depth) = match t.kind {
            TokenKind::Underscore => {
                self.bump();
                (TypeExpr { kind: TypeExprKind::Infer, span: t.span }, 1)
            }
            TokenKind::Ident => {
                self.bump();
                (type_name(self.text(t.span), t.span, Vec::new(), t.span)?, 1)
            }
            TokenKind::LParen => {
                self.bump();
                let inner = self.ty()?;
                if self.is(TokenKind::Star) || self.is(TokenKind::Comma) {
                    return Err(Diagnostic::error(self.peek().span, "tuple types are not supported"));
                }
                self.expect(TokenKind::RParen, "`)`")?;
                inner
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
            ty = type_name(self.text(word.span), word.span, vec![ty], span)?;
            if !matches!(&ty.kind, TypeExprKind::Named { name, .. } if name == "List") {
                return Err(Diagnostic::error(word.span, format!("`{}` takes no type argument", self.text(word.span))));
            }
        }
        if self.is(TokenKind::Star) {
            return Err(Diagnostic::error(self.peek().span, "tuple types are not supported"));
        }
        Ok((ty, depth))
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
        let mut lambda = self.lowering.params(params, body, body_span);
        if let Expr::Lambda { span: s, .. } = &mut lambda {
            *s = span;
        }
        Ok(lambda)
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
        if self.is(TokenKind::Bar) {
            self.bump();
        }
        let mut arms = vec![self.arm()?];
        while self.is(TokenKind::Bar) {
            self.bump();
            arms.push(self.arm()?);
        }
        let span = kw.span.merge(arms.last().map_or(kw.span, |a| a.span));
        Ok(Expr::Match { scrutinee: Box::new(scrutinee), arms, form: MatchForm::Match, span })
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
            TokenKind::Keyword(Keyword::Let | Keyword::Fun | Keyword::If | Keyword::Match) => self.expr(),
            _ => self.infix(min_bp),
        }
    }

    fn infix(&mut self, min_bp: u8) -> PResult<Expr> {
        self.enter("expression")?;
        let result = self.infix_inner(min_bp);
        self.depth -= 1;
        result
    }

    fn infix_inner(&mut self, min_bp: u8) -> PResult<Expr> {
        let mut lhs = self.application()?;
        while let Some((op, lbp, rbp)) = binding_power(self.peek().kind)
            && lbp >= min_bp
        {
            self.bump();
            let rhs = self.operand(rbp)?;
            let span = lhs.span().merge(rhs.span());
            lhs = match op {
                Infix::Bin(op) => Expr::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs), span },
                Infix::Cons => Expr::Cons { head: Box::new(lhs), tail: Box::new(rhs), span },
            };
        }
        Ok(lhs)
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
        if t.kind == TokenKind::Minus {
            return Err(Diagnostic::error(t.span, "unary minus is not supported: numbers are naturals"));
        }
        let callee = self.atom()?;
        let mut args = Vec::new();
        while self.starts_atom() {
            args.push(self.atom()?);
        }
        let span = t.span.merge(self.tokens[self.pos - 1].span);
        Ok(self.lowering.apply(callee, args, span))
    }

    fn starts_atom(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Nat(_)
                | TokenKind::Ident
                | TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::Keyword(Keyword::True | Keyword::False)
        )
    }

    fn atom(&mut self) -> PResult<Expr> {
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
            TokenKind::Ident => {
                self.bump();
                Ok(Expr::Var { name: self.text(t.span).to_string(), span: t.span })
            }
            TokenKind::LParen => {
                self.bump();
                if self.is(TokenKind::RParen) {
                    return Err(Diagnostic::error(t.span.merge(self.peek().span), "`()` is not supported"));
                }
                let inner = self.expr()?;
                match self.peek().kind {
                    TokenKind::Colon => Err(Diagnostic::error(
                        self.peek().span,
                        "an expression cannot be annotated: annotate a parameter, `(x : t)`, or a result, `: t =`",
                    )),
                    TokenKind::Comma => Err(Diagnostic::error(self.peek().span, "tuples are not supported")),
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
                        return Err(self.unexpected("`;` or `]`"));
                    }
                }
                let close = self.bump();
                Ok(Expr::List { items, span: t.span.merge(close.span) })
            }
            _ => Err(self.unexpected("an expression")),
        }
    }

    /// A pattern: alternatives `p | q`, each a `::` chain (right) of atoms.
    fn pattern(&mut self) -> PResult<Pattern> {
        self.enter("pattern")?;
        let result = self.pattern_inner();
        self.depth -= 1;
        result
    }

    fn pattern_inner(&mut self) -> PResult<Pattern> {
        let first = self.cons_pattern()?;
        if !self.is(TokenKind::Bar) {
            return Ok(first);
        }
        let mut alternatives = vec![first];
        while self.is(TokenKind::Bar) {
            self.bump();
            alternatives.push(self.cons_pattern()?);
        }
        let span = alternatives[0].span.merge(alternatives[alternatives.len() - 1].span);
        Ok(Pattern { kind: PatternKind::Or(alternatives), span })
    }

    fn cons_pattern(&mut self) -> PResult<Pattern> {
        let head = self.atom_pattern()?;
        if !self.is(TokenKind::ColonColon) {
            return Ok(head);
        }
        self.bump();
        self.enter("pattern")?;
        let tail = self.cons_pattern();
        self.depth -= 1;
        cons_pattern(head, tail?)
    }

    fn atom_pattern(&mut self) -> PResult<Pattern> {
        let t = self.peek();
        let kind = match t.kind {
            TokenKind::Underscore => PatternKind::Wildcard,
            TokenKind::Ident => PatternKind::Binding(self.text(t.span).to_string()),
            TokenKind::Nat(n) => PatternKind::Nat(n),
            TokenKind::Keyword(kw @ (Keyword::True | Keyword::False)) => PatternKind::Bool(kw == Keyword::True),
            TokenKind::LParen => {
                self.bump();
                let inner = self.pattern()?;
                match self.peek().kind {
                    TokenKind::Comma => {
                        return Err(Diagnostic::error(self.peek().span, "tuple patterns are not supported"));
                    }
                    TokenKind::Colon => {
                        return Err(Diagnostic::error(self.peek().span, "a pattern cannot be annotated"));
                    }
                    _ => {}
                }
                let close = self.expect(TokenKind::RParen, "`)`")?;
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
                        return Err(self.unexpected("`;` or `]`"));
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

fn type_too_deep(span: Span) -> Diagnostic {
    Diagnostic::error(span, "type nested too deeply")
}

enum Infix {
    Bin(BinOp),
    Cons,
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
        TokenKind::ColonColon => Some((Infix::Cons, 8, 8)),
        TokenKind::Plus => bin(BinOp::Add, 10, 11),
        TokenKind::Minus => bin(BinOp::Sub, 10, 11),
        TokenKind::Star => bin(BinOp::Mul, 12, 13),
        _ => None,
    }
}
