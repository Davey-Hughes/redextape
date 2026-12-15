//! The C-like parser: tokens to the shared surface AST.
//!
//! A program is a run of functions; the parse appends a call of `main()` as the program's value, at
//! the end of `main`'s written name with no width, so the binder can tell it from a written call.
//! Each statement maps onto a redextape one: a declaration is an immutable `let` that
//! `mutability::mark_assigned_mutable` later marks when an assignment reaches it, `if` and a block are
//! expression statements whose blocks have no tail, and `for (init; cond; step)` is `StepLoop`.
//!
//! Every refusal names its construct at its span. Recovery skips a statement it cannot read to its
//! `;` or past its block, leaving `Stmt::Error`, so navigation still reads a broken file.

use super::lexer::{Tok, Token, lex};
use crate::ast::{BinOp, Block, Expr, Param, Program, Stmt, TypeExpr, TypeExprKind};
use crate::diagnostic::Diagnostic;
use crate::language::Language;
use crate::parser::{MAX_PARSE_DEPTH, MAX_TOKENS};
use crate::span::Span;

type PResult<T> = Result<T, Diagnostic>;

/// What a parse read. `None` only above `MAX_TOKENS`, where the parser never ran.
pub(crate) struct Parsed {
    pub program: Option<Program>,
    pub diags: Vec<Diagnostic>,
}

/// The recorded-diagnostic cap, as redextape's parser has one: a file with thousands of errors
/// reports the first hundred and a count.
const MAX_RECOVERED_DIAGNOSTICS: usize = 100;

/// Reserved words that stand where a type does, refused as that type.
const TYPE_WORDS: &[&str] = &[
    "auto", "char", "const", "double", "extern", "float", "inline", "int", "long", "register", "restrict", "short",
    "signed", "static", "unsigned", "volatile",
];

/// The type words a `nat` replaces, which the refusal suggests.
const NAT_WORDS: &[&str] = &["int", "long", "short", "signed", "unsigned"];

pub(crate) fn parse(src: &str) -> Parsed {
    let (tokens, _comments, lex_diags) = lex(src);
    if tokens.len() > MAX_TOKENS {
        let mut diags = lex_diags;
        diags.push(Diagnostic::error(
            Span::new(0, src.len()),
            format!("program too large: {} tokens exceeds the maximum of {MAX_TOKENS} (deeply nested or very long programs are rejected to avoid stack overflow)", tokens.len()),
        ));
        return Parsed { program: None, diags };
    }
    let mut p = Parser { src, tokens, pos: 0, depth: 0, diags: Vec::new(), recorded: 0 };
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
    diags: Vec<Diagnostic>,
    recorded: usize,
}

/// `{word}` refused by name.
fn unsupported(span: Span, what: &str) -> Diagnostic {
    Diagnostic::error(span, format!("{what} is not supported in the C-like front-end"))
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
                _ if items && nest == 0 && t.span.start > start && self.at_function_start() => break,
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
        let mut fns = Vec::new();
        let mut errors = Vec::new();
        while !self.at(Tok::Eof) {
            let start = self.peek().span.start;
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
            None => {
                self.record(Diagnostic::error(Span::new(end, end), "the program has no `main` function"));
                None
            }
        };
        // The errors after the functions, so a broken item does not split their run.
        fns.extend(errors);
        Program { block: Block { stmts: fns, tail, span: Span::new(0, end) }, language: Language::C, curried: false }
    }

    /// `T name(params) { body }`. Anything else at the top level is refused by what it is; a whole
    /// prototype is refused as `Stmt::Error`, as there is nothing after it to skip.
    fn item(&mut self) -> PResult<Stmt> {
        let start = self.peek().span.start;
        let t = self.peek();
        if t.kind == Tok::Reserved && !TYPE_WORDS.contains(&self.text(t.span)) {
            // `struct`, `union`, `enum` and `typedef` declare up to their `;`, braces included.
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
        if !self.at(Tok::LParen) {
            let t = self.peek();
            return Err(if matches!(t.kind, Tok::Assign | Tok::Semi | Tok::Comma) {
                unsupported(name.span, "a global variable")
            } else if t.kind == Tok::LBracket {
                unsupported(t.span, "an array")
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
        Ok(Stmt::Fn {
            starts_run: false,
            name: name_text,
            params,
            body,
            name_span: name.span,
            span,
            type_params: Vec::new(),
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
            if let Some(b) = self.eat(Tok::LBracket) {
                return Err(unsupported(b.span, "an array"));
            }
            params.push(Param { name: self.text(name.span).to_string(), span: name.span, ty: Some(ty) });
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
            Tok::NatTy | Tok::BoolTy | Tok::ListTy | Tok::Void => true,
            Tok::Reserved => {
                let w = self.text(t.span);
                TYPE_WORDS.contains(&w) || ["struct", "union", "enum"].contains(&w)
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
        if matches!(self.peek_at(next).kind, Tok::NatTy | Tok::BoolTy | Tok::Void) {
            next += 1;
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

    /// `nat`, `bool` or `list<T>`. A reserved type word is refused and read as a type left to inference,
    /// so the declaration it starts still binds its name for navigation.
    fn ty(&mut self) -> PResult<TypeExpr> {
        self.depth += 1;
        let r = self.ty_inner();
        self.depth -= 1;
        let ty = r?;
        if let Some(star) = self.eat(Tok::Star) {
            return Err(unsupported(star.span, "a pointer"));
        }
        Ok(ty)
    }

    fn ty_inner(&mut self) -> PResult<TypeExpr> {
        if self.depth > MAX_PARSE_DEPTH {
            return Err(Diagnostic::error(self.peek().span, "type nested too deeply"));
        }
        let t = self.peek();
        let named = |name: &str, args| TypeExprKind::Named { name: name.to_string(), name_span: t.span, args };
        match t.kind {
            Tok::NatTy => {
                self.bump();
                Ok(TypeExpr { kind: named("Nat", Vec::new()), span: t.span })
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
            Tok::Reserved if TYPE_WORDS.contains(&self.text(t.span)) => {
                let word = self.text(t.span).to_string();
                let mut span = t.span;
                while self.at(Tok::Reserved) && TYPE_WORDS.contains(&self.text(self.peek().span)) {
                    span = span.merge(self.bump().span);
                }
                let hint = if NAT_WORDS.contains(&word.as_str()) { ": use `nat`" } else { "" };
                self.record(Diagnostic::error(
                    t.span,
                    format!("`{word}` is not supported in the C-like front-end{hint}"),
                ));
                // A qualifier such as `static` or `const` before a written type leaves that type.
                if matches!(self.peek().kind, Tok::NatTy | Tok::BoolTy | Tok::ListTy) {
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
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            self.depth -= 1;
            return Err(Diagnostic::error(open.span, "block nested too deeply"));
        }
        let mut stmts = Vec::new();
        while !self.at(Tok::RBrace) && !self.at(Tok::Eof) {
            if let Some(s) = self.stmt() {
                stmts.push(s);
            }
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

    /// One statement, recovering: what cannot be read becomes `Stmt::Error`. `None` for an empty `;`.
    fn stmt(&mut self) -> Option<Stmt> {
        let start = self.peek().span.start;
        match self.stmt_inner() {
            Ok(s) => s,
            Err(d) => {
                self.record(d);
                let mut span = self.skip(start, false);
                if span.start == span.end && !self.at(Tok::RBrace) {
                    span = span.merge(self.bump().span);
                }
                Some(Stmt::Error { span })
            }
        }
    }

    /// A statement used as a body: a block as it is, anything else alone in a block of its own.
    fn body(&mut self) -> PResult<Block> {
        if self.at(Tok::LBrace) {
            return self.block();
        }
        let at = self.peek().span;
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            self.depth -= 1;
            return Err(Diagnostic::error(at, "block nested too deeply"));
        }
        let s = self.stmt();
        self.depth -= 1;
        let span = s.as_ref().map_or(Span::new(at.start, at.start), Stmt::span);
        Ok(Block { stmts: s.into_iter().collect(), tail: None, span })
    }

    fn stmt_inner(&mut self) -> PResult<Option<Stmt>> {
        let t = self.peek();
        let s = match t.kind {
            Tok::Semi => {
                self.bump();
                return Ok(None);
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
                Stmt::Expr(if t.kind == Tok::Break { Expr::Break { span } } else { Expr::Continue { span } })
            }
            Tok::Directive => return Err(unsupported(t.span, "a `#` line")),
            Tok::Else => return Err(Diagnostic::error(t.span, "`else` without an `if`")),
            _ if self.at_type() => {
                let s = self.decl()?;
                let semi = self.expect(Tok::Semi, "`;`")?;
                through(s, semi.span)
            }
            Tok::Reserved => return Err(unsupported(t.span, &format!("`{}`", self.text(t.span)))),
            _ => {
                let s = self.simple()?;
                let semi = self.expect(Tok::Semi, "`;`")?;
                through(s, semi.span)
            }
        };
        Ok(Some(s))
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
            None
        } else if self.at_type() {
            Some(Box::new(self.decl()?))
        } else {
            Some(Box::new(self.simple()?))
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
        Ok(Stmt::StepLoop { init, cond, step, span: kw.span.merge(body.span), body })
    }

    /// `T name = value`, without its `;`.
    fn decl(&mut self) -> PResult<Stmt> {
        let start = self.peek().span.start;
        let ty = self.ty()?;
        let name = self.expect(Tok::Ident, "a variable name")?;
        let t = self.peek();
        match t.kind {
            Tok::Assign => {
                self.bump();
            }
            Tok::LBracket => return Err(unsupported(t.span, "an array")),
            Tok::LParen => return Err(Diagnostic::error(name.span, "a function is declared at the top level only")),
            Tok::Comma => return Err(unsupported(t.span, "declaring more than one variable at once")),
            Tok::Semi => {
                return Err(Diagnostic::error(name.span, "a declaration needs an initial value: `T x = e;`"));
            }
            _ => {
                self.expect(Tok::Assign, "`=`")?;
            }
        }
        let value = self.expr()?;
        if let Some(c) = self.eat(Tok::Comma) {
            return Err(unsupported(c.span, "declaring more than one variable at once"));
        }
        let span = Span::new(start, value.span().end);
        Ok(Stmt::Let {
            name: self.text(name.span).to_string(),
            mutable: false,
            value,
            name_span: name.span,
            span,
            ty: Some(ty),
        })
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
            return self.step_by_one(t, name);
        }
        if t.kind == Tok::Ident {
            let next = self.peek_at(1);
            match next.kind {
                Tok::Assign | Tok::OpAssign(_) => {
                    self.bump();
                    self.bump();
                    let value = self.expr()?;
                    let op = if let Tok::OpAssign(op) = next.kind { Some(op) } else { None };
                    let span = t.span.merge(value.span());
                    return Ok(Stmt::Assign {
                        target: self.text(t.span).to_string(),
                        path: Vec::new(),
                        value,
                        op,
                        target_span: t.span,
                        span,
                    });
                }
                Tok::PlusPlus | Tok::MinusMinus => {
                    self.bump();
                    self.bump();
                    return self.step_by_one(next, t);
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

    /// `x++`, `++x`, `x--` or `--x`: `x += 1` or `x -= 1`, the `1` at the operator.
    fn step_by_one(&self, op: Token, name: Token) -> PResult<Stmt> {
        if self.binary_op().is_some() || self.refused_infix(self.peek()).is_some() || self.at(Tok::Question) {
            return Err(self.statement_only(op));
        }
        let bin = if op.kind == Tok::PlusPlus { BinOp::Add } else { BinOp::Sub };
        Ok(Stmt::Assign {
            target: self.text(name.span).to_string(),
            path: Vec::new(),
            value: Expr::Nat { value: 1, span: op.span },
            op: Some(bin),
            target_span: name.span,
            span: op.span.merge(name.span),
        })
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

    // Expressions, loosest first: `||`, `&&`, `== !=`, `< <= > >=`, `+ -`, `* / %`, then prefix `!`.

    fn expr(&mut self) -> PResult<Expr> {
        self.depth += 1;
        let r = if self.depth > MAX_PARSE_DEPTH {
            Err(Diagnostic::error(self.peek().span, "expression nested too deeply"))
        } else {
            self.binary(0)
        };
        self.depth -= 1;
        let e = r?;
        let t = self.peek();
        match t.kind {
            Tok::Assign | Tok::OpAssign(_) | Tok::PlusPlus | Tok::MinusMinus => Err(self.statement_only(t)),
            Tok::Question => Err(unsupported(t.span, "the conditional operator `?:`")),
            _ => Ok(e),
        }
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
            Tok::Member => Some(unsupported(t.span, &format!("`{}`", self.text(t.span)))),
            _ => None,
        }
    }

    fn prefix(&mut self) -> PResult<Expr> {
        let t = self.peek();
        match t.kind {
            Tok::Bang => {
                self.bump();
                self.depth += 1;
                let r = if self.depth > MAX_PARSE_DEPTH {
                    Err(Diagnostic::error(self.peek().span, "expression nested too deeply"))
                } else {
                    self.prefix()
                };
                self.depth -= 1;
                let operand = r?;
                let span = t.span.merge(operand.span());
                Ok(Expr::Not { operand: Box::new(operand), span })
            }
            Tok::Minus => Err(Diagnostic::error(
                t.span,
                "unary `-` is not supported in the C-like front-end: a `nat` is never negative",
            )),
            Tok::Plus => Err(unsupported(t.span, "unary `+`")),
            Tok::Star => Err(unsupported(t.span, "a pointer")),
            Tok::Amp => Err(unsupported(t.span, "taking an address with `&`")),
            Tok::Bitwise => Err(unsupported(t.span, &format!("the bitwise operator `{}`", self.text(t.span)))),
            Tok::PlusPlus | Tok::MinusMinus => Err(self.statement_only(t)),
            _ => self.primary(),
        }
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
                let var = Expr::Var { name: self.text(t.span).to_string(), span: t.span };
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
            Tok::Str => Err(unsupported(t.span, "a string literal")),
            Tok::Char => Err(unsupported(t.span, "a character literal")),
            Tok::NatTy | Tok::BoolTy | Tok::ListTy | Tok::Void => {
                Err(Diagnostic::error(t.span, format!("a type cannot stand in an expression: `{}`", self.text(t.span))))
            }
            Tok::Reserved => Err(unsupported(t.span, &format!("`{}`", self.text(t.span)))),
            Tok::Eof => Err(Diagnostic::error(t.span, "expected an expression, found the end of the file")),
            _ => Err(Diagnostic::error(t.span, format!("expected an expression, found `{}`", self.text(t.span)))),
        }
    }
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
        let unsupported = |what: &str| format!("{what} is not supported in the C-like front-end");
        for (src, message, at) in [
            (
                "nat main() { int x = 1; return x; }",
                "`int` is not supported in the C-like front-end: use `nat`".to_string(),
                "int",
            ),
            ("void f() { } nat main() { return 1; }", unsupported("`void`"), "void"),
            ("nat main() { nat *p = 0; return 1; }", unsupported("a pointer"), "*"),
            ("nat main() { nat x = 1; return &x; }", unsupported("taking an address with `&`"), "&"),
            ("nat main() { nat a[3] = 0; return 1; }", unsupported("an array"), "["),
            ("struct s { nat x; }; nat main() { return 1; }", unsupported("`struct`"), "struct"),
            ("union u { nat x; }; nat main() { return 1; }", unsupported("`union`"), "union"),
            ("enum e { A }; nat main() { return 1; }", unsupported("`enum`"), "enum"),
            ("typedef nat n; nat main() { return 1; }", unsupported("`typedef`"), "typedef"),
            ("nat main() { switch (1) { } return 1; }", unsupported("`switch`"), "switch"),
            ("nat main() { do { } while (true); return 1; }", unsupported("`do`"), "do"),
            ("nat main() { goto l; return 1; }", unsupported("`goto`"), "goto"),
            ("nat main() { return sizeof(nat); }", unsupported("`sizeof`"), "sizeof"),
            ("#include <x>\nnat main() { return 1; }", unsupported("a `#` line"), "#include <x>"),
            ("nat main() { return \"s\"; }", unsupported("a string literal"), "\"s\""),
            ("nat main() { return 'c'; }", unsupported("a character literal"), "'c'"),
            ("nat main() { return true ? 1 : 2; }", unsupported("the conditional operator `?:`"), "?"),
            ("nat main() { nat x = 1; x = 1, 2; return x; }", unsupported("the comma operator"), ","),
            ("nat main() { return -1; }", unsupported("unary `-`") + ": a `nat` is never negative", "-"),
            ("nat main() { return +1; }", unsupported("unary `+`"), "+"),
            ("nat main() { return 1 | 2; }", unsupported("the bitwise operator `|`"), "|"),
            ("nat main() { return 1 >> 2; }", unsupported("the bitwise operator `>>`"), ">>"),
            ("nat main() { return ~1; }", unsupported("the bitwise operator `~`"), "~"),
            ("nat main() { nat x = 1; x &= 1; return x; }", unsupported("the bitwise operator `&=`"), "&="),
            ("nat main() { nat x = 1; return x = 2; }", "`=` is a statement here, not an expression".to_string(), "="),
            ("nat main() { nat x = 1; return x++; }", "`++` is a statement here, not an expression".to_string(), "++"),
            ("nat main() { nat x; return 1; }", "a declaration needs an initial value: `T x = e;`".to_string(), "x"),
            (
                "nat main() { nat x = 1, y = 2; return x; }",
                unsupported("declaring more than one variable at once"),
                ",",
            ),
            ("nat f(nat n); nat main() { return 1; }", unsupported("a function prototype"), "nat f(nat n);"),
            ("nat g = 1; nat main() { return 1; }", unsupported("a global variable"), "g"),
            ("nat main() { return (nat) 1; }", unsupported("a cast"), "nat"),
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
                "int f() { return 1; } nat main() { return f(); }",
                "`int` is not supported in the C-like front-end: use `nat`".to_string(),
                "int",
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
        let src = "nat f() { int x = 1; nat y = -1; return y; }\nstruct s { };\nnat main() { return f(); }";
        let at: Vec<_> = refusals(src).into_iter().map(|(_, at)| at).collect();
        assert_eq!(at, ["int", "-", "struct"]);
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
}
