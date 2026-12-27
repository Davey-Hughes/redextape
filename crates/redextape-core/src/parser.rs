//! Hand-written Pratt (precedence-climbing) parser: `&str` -> `Program`. Produces spanned
//! diagnostics; `parse_full`/`parse` return `Some` only when complete, the test-only `parse_recovering`
//! always returns a tree (since a partial tree would be deleted by `format` = `print ∘ parse`).

use std::collections::HashSet;

use crate::ast::{
    BinOp, Block, ExitLabel, ExitTarget, Expr, FieldInit, FieldPat, IfLetElse, Label, ListRest, MatchArm, MatchForm,
    Message, Param, Pattern, PatternKind, Program, RangeEnd, RangeValue, RestBinding, Stmt, TypeExpr, TypeExprKind,
    TypeParam, Variant,
};
use crate::diagnostic::Diagnostic;
use crate::language::Language;
use crate::lexer::{keyword_kind, lex};
use crate::library::OPTION;
use crate::never;
use crate::span::Span;
use crate::token::{Comment, Token, TokenKind};

/// Maximum number of tokens (including the trailing `Eof`) a program may contain. This is only
/// a coarse resource bound — it caps the memory and time spent lexing/parsing pathological input —
/// NOT the stack-safety mechanism: each recursive pass (parser, typecheck, eval) has its own
/// depth guard (`MAX_PARSE_DEPTH`, `MAX_TYPE_DEPTH`, `MAX_EVAL_DEPTH`) that turns deep-but-narrow
/// input into a `Diagnostic`/`RuntimeError` well before a native stack overflow, independent of
/// how many tokens the program contains.
pub const MAX_TOKENS: usize = 100_000;

/// A parse and everything needed to print it back: the tree, its trivia, and the string both are
/// measured against.
///
/// THE THREE TRAVEL TOGETHER BECAUSE A MISMATCH AMONG THEM IS SILENT. Comments carry byte offsets;
/// resolving them against a different string yields text from the wrong place with no error and no
/// empty result. One value makes that unrepresentable.
#[derive(Debug)]
pub struct Parsed<'a> {
    pub program: Program,
    pub comments: Vec<Comment>,
    pub src: &'a str,
}

/// Parse `src`, keeping its trivia, and always answer a tree.
///
/// A failed parse yields a tree carrying `Stmt::Error`/`Expr::Error` nodes marking the source
/// recovery could not read. The diagnostics say what went wrong.
///
/// **THIS IS NOT A REPLACEMENT FOR `parse_full`, IT IS THE OTHER HALF OF A SPLIT CONTRACT.**
/// `format` is `print ∘ parse`, so a `parse` that answered a partial tree would have `format` write
/// that tree back over the author's buffer and delete the part that did not parse. Consumers that
/// print, lower, or evaluate must keep going through `parse`/`parse_full`. Navigation goes through
/// `parse_for_nav`, not this — the file navigation is worth most on is exactly the broken one.
/// `parse_recovering` is built for this crate's own tests only: it is a convenient way to get a
/// tree unconditionally, indifferent to completeness, without `parse_full`'s `Option` to unwrap first.
///
/// **IT ANSWERS A TREE EVEN WHEN THE PARSER NEVER RAN.** Above `MAX_TOKENS` the tree is an empty
/// `Program`, which a consumer counting statements reads as a document with none. `parse_for_nav`
/// is the entry point that distinguishes the two; anything that would draw a conclusion from an
/// empty tree wants that one.
#[cfg(test)]
#[must_use]
pub(crate) fn parse_recovering(src: &str) -> (Parsed<'_>, Vec<Diagnostic>) {
    let (parsed, diags, _completeness) = parse_inner(src);
    (parsed, diags)
}

/// Parse `src`, keeping its trivia. `Some` only when the entire input parsed.
///
/// `comments` is sorted by start offset and no comment overlaps a token, which is what lets the
/// printer walk it with a single forward cursor.
#[must_use]
pub fn parse_full(src: &str) -> (Option<Parsed<'_>>, Vec<Diagnostic>) {
    let (parsed, diags, completeness) = parse_inner(src);
    if matches!(completeness, Completeness::Complete) { (Some(parsed), diags) } else { (None, diags) }
}

/// Parse `src` for navigation. `Some` whenever the parser ran, recovery included.
///
/// `None` only for `Completeness::Refused` — the `MAX_TOKENS` refusal, where nothing was parsed.
/// That is the one case where an empty index would be a claim about the document rather than
/// about the cap, and `NameIndex`'s own doc reads an empty index as "this document contains no
/// names".
pub(crate) fn parse_for_nav(src: &str) -> (Option<Parsed<'_>>, Vec<Diagnostic>) {
    let (parsed, diags, completeness) = parse_inner(src);
    match completeness {
        Completeness::Refused => (None, diags),
        Completeness::Complete | Completeness::Recovered => (Some(parsed), diags),
    }
}

/// How much of `src` `parse_inner` actually read.
///
/// **THE THIRD STATE IS THE POINT.** `Refused` produces a tree that is not the whole document
/// (the parser never ran at all), while `Recovered` may be whole or partial. A `bool` would
/// collapse them — so a consumer could not tell a file the parser read and recovered from a file
/// the parser never started on. Navigation is the consumer that needs the difference: a recovered
/// tree is exactly what it exists to serve, and an empty one from `Refused` would be read as a
/// document containing no names.
enum Completeness {
    /// Clean lex, within `MAX_TOKENS`, nothing recovered.
    Complete,
    /// The lex found an unknown character or a bad literal, the parser recovered, or both. The
    /// tree is partial only in the recovery case — a lexer diagnostic alone leaves the token
    /// stream, minus any skipped character, as parseable as ever. Every name that made it into the
    /// tree is real.
    Recovered,
    /// The token cap refused the input before the parser ran. The tree is EMPTY, and that
    /// emptiness is a fact about the cap rather than about the document.
    Refused,
}

/// The one parse. `Completeness` says how much of `src` was read — see that enum.
fn parse_inner(src: &str) -> (Parsed<'_>, Vec<Diagnostic>, Completeness) {
    let (tokens, comments, lex_diags) = lex(src);
    let clean_lex = lex_diags.is_empty();
    let mut diags = lex_diags;
    let whole = Span::new(0, src.len());
    if tokens.len() > MAX_TOKENS {
        diags.push(Diagnostic::error(
            whole,
            format!("program too large: {} tokens exceeds the maximum of {MAX_TOKENS} (deeply nested or very long programs are rejected to avoid stack overflow)", tokens.len()),
        ));
        let program = Program {
            block: Block { stmts: Vec::new(), tail: None, span: whole },
            language: Language::Redextape,
            curried: false,
        };
        return (Parsed { program, comments, src }, diags, Completeness::Refused);
    }
    let mut p = Parser {
        src,
        tokens,
        pos: 0,
        depth: 0,
        depth_limit: MAX_PARSE_DEPTH,
        height: 0,
        diags: Vec::new(),
        recovered: 0,
        open_if_end: usize::MAX,
        no_struct: false,
        hidden: 0,
        record_braces: 0,
        closers: Vec::new(),
        variants: None,
        ended_ifs: Vec::new(),
        around: Vec::new(),
    };
    let program = p.parse_program();
    p.finish_diagnostics();
    let completeness = if clean_lex && p.recovered == 0 { Completeness::Complete } else { Completeness::Recovered };
    diags.extend(p.diags);
    // Two passes produce these — the lexer left to right, then the parser — so their concatenation
    // is not sorted by construction even though each half is.
    diags.sort_by_key(|d| d.span.start);
    (Parsed { program, comments, src }, diags, completeness)
}

/// Parse `src`, discarding trivia. The entry point for every consumer that wants a tree and nothing
/// else; none of them formats anything.
#[must_use]
pub fn parse(src: &str) -> (Option<Program>, Vec<Diagnostic>) {
    let (parsed, diags) = parse_full(src);
    (parsed.map(|p| p.program), diags)
}

/// Maximum nesting depth (parens, brackets, nested calls, nested blocks, runs of `!`, `else if`
/// links) the parser will descend before giving up. Sub-expressions pass through `parse_binary`, and
/// `parse_prefix` and `parse_else_if`, which recurse without it, count on the same counter, so the
/// count bounds the parser's native stack usage; input nested deeper than this yields a `Diagnostic`
/// instead of a parser stack overflow (an uncatchable process abort). Chosen at roughly half the
/// depth that overflows an 8 MiB debug main thread.
pub const MAX_PARSE_DEPTH: u32 = 300;

/// A let condition introduces synthetic match and block nodes in addition to the written nesting.
/// Reserve stack space for their parser and AST consumers on a 1 MiB debug stack.
const MAX_LET_CONDITION_DEPTH: u32 = 24;

/// The levels of `MAX_PARSE_DEPTH` one `?` costs, so that the longest chain checks on a 1 MiB debug stack.
/// Under `MAX_LET_CONDITION_DEPTH`, whose levels each reserve more than a `?` takes, it costs one.
const QUESTION_LEVELS: u32 = 5;

/// The most parts a tuple literal, and the most names a tuple pattern, may have. A tuple is the cons list
/// of its parts, so `t.k` desugars to `k` `$tail` calls and a `$head`: without a cap, a wide tuple projected
/// at its far end over and over costs (uses × width) `Core` nodes, which grows with the square of the file's
/// length. A pattern types its value as a tuple of its width, so an uncapped one would let a far projection
/// type-check on a tuple no literal can build. Capped, a projection costs at most `2 * MAX_TUPLE_PARTS` nodes.
pub const MAX_TUPLE_PARTS: usize = 64;

/// Recovered constructs past which diagnostics stop being recorded.
///
/// Recovery itself does NOT stop — the tree stays as complete as it can be, because navigation
/// reads the tree and not the diagnostics. What stops is the reporting: `MAX_TOKENS` is 100,000 and
/// a file of pure garbage recovers at roughly one construct per token, which is 100,000 diagnostics
/// pushed to an editor that re-parses on every keystroke.
const MAX_RECOVERED_DIAGNOSTICS: usize = 100;

/// The message for a `fn` or closure parameter written as a pattern no parameter can be.
const NOT_A_PARAMETER: &str = "a parameter is a name, `_`, a tuple pattern or a struct pattern";

/// The message for a `mut` in a pattern, whose names cannot be changed.
const NO_MUT_IN_A_PATTERN: &str = "a name a pattern binds cannot be `mut`";

/// The message for a `let mut` before a pattern no other message names.
const NO_MUT_BEFORE_A_PATTERN: &str = "a pattern takes no `mut`: `let mut` binds a name alone";

/// The message for a `&&` or `||` an `if let`, `while let` or `let … else` takes only in parentheses.
const BARE_LAZY_VALUE: &str = "put a value with `&&` or `||` in parentheses here";

/// The message for a `mut` before a parameter that is a name alone.
const NO_MUT_ON_A_PARAMETER: &str = "a parameter takes no `mut`: a name there can be changed without it";

/// The message for `()` where a pattern stands. It says no more, since `_` is refused too where the value matched is
/// `()` itself.
const UNIT_IS_NO_PATTERN: &str = "`()` is not a pattern";

/// The message for `()` as a whole parameter or `for` head, where a `_` takes any value.
const UNIT_IS_NO_PARAMETER: &str = "`()` is not a pattern: write `_` to match it";

/// The message for `let () = …;`. A `let` takes no `()` as its value, so `let _` would be refused too.
const UNIT_IS_NO_LET: &str = "a `let` cannot take `()` apart: write the call alone, as `f();`";

/// The message for a list pattern's rest beside a `|`.
const REST_IS_NO_ALTERNATIVE: &str = "the rest of a list cannot be one of several alternatives";

/// The message for a range pattern written without one of its ends.
const RANGE_NEEDS_BOTH_ENDS: &str = "a range pattern needs both ends";

/// The message for a range pattern between anything but two numbers or two characters.
const NOT_RANGE_ENDS: &str = "a range pattern's ends are two numbers or two characters";

struct Parser<'a> {
    src: &'a str,
    tokens: Vec<Token>,
    pos: usize,
    depth: u32,
    depth_limit: u32,
    /// The deepest `depth` reached since the innermost postfix chain began reading its receiver, which is
    /// where that receiver's tree ends: see `parse_postfix`.
    height: u32,
    /// Diagnostics recovery recorded rather than propagated through `PResult`.
    diags: Vec<Diagnostic>,
    /// How many times recovery fired. `parse_full` answers `None` when this is non-zero, which is
    /// the whole of the contract split — see the module's two entry points.
    recovered: usize,
    /// The token position just past the last open `if` (one whose chain ends without `else`), or
    /// `usize::MAX`. Such an `if` ends at its `}`: the postfix and infix loops stop when they stand
    /// here, so `if c { x = 1; } (1, 2)` is two items. A position rather than a look at the parsed
    /// node, because `(if c { x = 1; }) + 1` hands back the same node from its parens and must go on.
    open_if_end: usize,
    /// Whether an `Ident {` here starts a body rather than a struct literal: true in the head of an
    /// `if`, `while`, `for` or `match`, false again inside any bracket, argument list, closure body or
    /// field value written there.
    no_struct: bool,
    /// How many hidden parameters, `$arg{n}`, have been named: one for each `fn` or closure parameter
    /// written as a tuple or struct pattern.
    hidden: usize,
    /// How many struct patterns' `{` the pattern being read, or just refused, has opened and not closed.
    /// `skip_open_records` reads through each of their `}`, so the enclosing construct recovers past the pattern.
    record_braces: usize,
    /// For each position, that of the bracket which closes the one opened there, any kind closing any other, or
    /// `None` where a token no pattern holds comes first. Empty until `past_part` meets an opening bracket.
    closers: Vec<Option<usize>>,
    /// The name of every variant the file declares, once `function_after_let` has asked for one.
    variants: Option<HashSet<&'a str>>,
    /// Each `if` with no `else` read so far that a `;` follows at the end of its block, for the `let … else` around
    /// it to pick from.
    ended_ifs: Vec<Span>,
    /// What the exit read next stands in, innermost last: how a label finds its loop.
    around: Vec<Around>,
}

/// One thing around an exit that decides where a label sends it.
enum Around {
    /// A loop's body, with the loop's label. A `while let`'s value is in it too, as it is in the body of the
    /// `while` the parser makes.
    Loop { label: Option<String>, takes_value: bool },
    /// The condition of the `while` with this label, which is not inside that loop.
    Condition(String),
    /// A closure's or `fn`'s body, which sees no label from around it.
    Body,
}

type PResult<T> = Result<T, Diagnostic>;

/// One turn of `parse_block_body`'s loop: a statement, or the block's tail expression.
enum BlockItem {
    Stmt(Stmt),
    Tail(Expr),
}

/// One end of a range pattern, or a literal that is a pattern of its own: its value and its span. The value is
/// `None` for a number the lexer refused, and the pattern it is part of reads as `_`, which no check after this
/// one can object to.
type ReadEnd = (Option<RangeValue>, Span);

struct PatternFrame {
    open: Token,
    parts: Vec<Pattern>,
    outer_alternatives: Vec<Pattern>,
    /// For `Type::Variant(`, the path the fields belong to; `None` for a tuple, group or list.
    variant: Option<Box<VariantPath>>,
    /// For a struct pattern `Name {`, its name and the fields read so far; `None` otherwise. `open` is
    /// then the `{`.
    record: Option<Box<RecordFrame>>,
}

impl PatternFrame {
    /// A tuple's, group's or list's, opened at `open` after the alternatives read before it.
    fn new(open: Token, outer_alternatives: Vec<Pattern>) -> Self {
        PatternFrame { open, parts: Vec::new(), outer_alternatives, variant: None, record: None }
    }
}

/// A struct pattern's name and fields, held while a field's pattern is read.
struct RecordFrame {
    name: String,
    name_span: Span,
    fields: Vec<FieldPat>,
    /// The field `name: ` whose pattern is being read.
    pending: Option<(String, Span)>,
}

/// A variant pattern's path, held while its fields are read.
struct VariantPath {
    ty: String,
    ty_span: Span,
    variant: String,
    variant_span: Span,
}

impl Parser<'_> {
    fn peek(&self) -> Token {
        self.tokens[self.pos]
    }

    fn bump(&mut self) -> Token {
        let t = self.tokens[self.pos];
        if !matches!(t.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        t
    }

    fn text(&self, span: Span) -> String {
        self.src[span.start..span.end].to_string()
    }

    fn expect(&mut self, kind: TokenKind, what: &str) -> PResult<Token> {
        let t = self.peek();
        if t.kind == kind { Ok(self.bump()) } else { Err(Diagnostic::error(t.span, format!("expected {what}"))) }
    }

    /// Record a diagnostic recovery produced, and count the recovery.
    ///
    /// The COUNT is unconditional and the RECORDING is capped, so `parse_full`'s answer never
    /// depends on how many errors a file has — only on whether it had any.
    fn record(&mut self, d: Diagnostic) {
        self.recovered += 1;
        if self.recovered <= MAX_RECOVERED_DIAGNOSTICS {
            self.diags.push(d);
        }
    }

    /// Append the summary line when the cap suppressed anything. Called once, after parsing.
    fn finish_diagnostics(&mut self) {
        let Some(n) = self.recovered.checked_sub(MAX_RECOVERED_DIAGNOSTICS) else { return };
        if n == 0 {
            return;
        }
        let end = self.src.len();
        self.diags.push(Diagnostic::error(Span::new(end, end), format!("{n} further parse errors not reported")));
    }

    fn parse_program(&mut self) -> Program {
        let mut block = self.parse_block_body(TokenKind::Eof);
        // `parse_block_body`'s `Tail` arm can break its loop on a token that is not `close` (a tail
        // expression not followed by `;` stops the loop, not the input), and every OTHER exit is
        // followed by a caller-side `expect(close)` that turns leftover tokens into a recorded
        // diagnostic — except this one, the top level, which has no such caller. Without this check
        // trailing tokens are silently dropped and the parse reports as complete. `bump` never
        // advances past `Eof`, so the absorbing loop below always terminates.
        if self.peek().kind != TokenKind::Eof {
            let start = self.peek().span;
            let mut end = start;
            while self.peek().kind != TokenKind::Eof {
                end = self.bump().span;
            }
            let span = start.merge(end);
            self.record(Diagnostic::error(start, "expected end of input"));
            // `Block` holds `tail` conceptually AFTER `stmts`, but these absorbed tokens come LAST
            // in the source. Left in `tail`, the `Stmt::Error` pushed below would sit BEFORE it in
            // the tree while coming after it in the source -- exactly backwards, and a navigation
            // index that assumes source order would misplace every name in `tail`. Demoting the
            // tail into `stmts` first keeps the statement list in source order; it prints with a
            // trailing `;` the source never had, which is acceptable here because a tree containing
            // `Stmt::Error` never reaches `format`, and source order is what the recovered tree
            // exists to provide.
            if let Some(tail) = block.tail.take() {
                block.stmts.push(Stmt::Expr(*tail));
            }
            block.stmts.push(Stmt::Error { span });
            block.span = block.span.merge(span);
        }
        Program { block, language: Language::Redextape, curried: false }
    }

    /// What one turn of the statement loop produced. `close` is the token that ends the block.
    fn parse_block_item(&mut self, close: TokenKind) -> PResult<BlockItem> {
        // A labelled `loop` is an expression, so `parse_atom` reads its label.
        let before = self.pos;
        let looped = self.tokens[self.labels_end()].kind == TokenKind::Loop;
        let label = if looped { None } else { self.parse_labels() };
        let mislabelled = self.pos > before && label.is_none();
        // Nothing is labelled: a stray closing bracket is the next turn's to report.
        if mislabelled && (self.peek().kind == close || ends_group(self.peek().kind)) {
            let span = self.tokens[before].span.merge(self.tokens[self.pos - 1].span);
            return Ok(BlockItem::Stmt(Stmt::Error { span }));
        }
        // One slot holds what any of these parsers answers. Unwrapping and wrapping it in each arm would put a few
        // copies of a `Stmt` for each into a debug frame that every nested block has on the stack. `inline(never)`, on
        // most of them and a few more below, is for a release build's sake: inlined, their locals are in that frame.
        let stmt = match self.peek().kind {
            TokenKind::Let => self.parse_let(),
            TokenKind::Fn => self.parse_fn(),
            TokenKind::While => self.parse_while(label),
            TokenKind::For => self.parse_for(label),
            TokenKind::Assert => self.parse_assert(),
            TokenKind::Enum => self.parse_enum(),
            TokenKind::Struct => self.parse_struct(),
            TokenKind::Type => self.parse_type_alias(),
            // An identifier, any run of `.field` or `.k` after it, then `=` or a compound `op=`, is an
            // assignment statement.
            TokenKind::Ident if starts_assignment(self.tokens[self.assign_path_end()].kind) => self.parse_assign(),
            _ => return self.parse_expr_item(close, mislabelled),
        };
        stmt.map(BlockItem::Stmt)
    }

    /// The turn of the statement loop that starts with an expression, `mislabelled` if a label it cannot take
    /// has been refused before it.
    fn parse_expr_item(&mut self, close: TokenKind, mislabelled: bool) -> PResult<BlockItem> {
        let e = self.parse_expr()?;
        if self.peek().kind == TokenKind::Semi {
            self.bump();
            if self.peek().kind == close && e.is_open_if() {
                self.ended_ifs.push(e.span());
            }
            Ok(BlockItem::Stmt(Stmt::Expr(e)))
        } else if e.is_open_if()
            || ((matches!(e, Expr::If { .. } | Expr::Match { .. } | Expr::Loop { .. } | Expr::Error { .. })
                // Labelled, a block is written as Rust's labelled block, which ends a statement there.
                || (mislabelled && matches!(e, Expr::Block { .. })))
                && !e.is_question()
                && ![close, TokenKind::Eof].contains(&self.peek().kind))
        {
            // A closed `if`, a `match` (including a recovered match) or a `loop` can terminate a statement
            // before another item. Only a final one is the block's value.
            Ok(BlockItem::Stmt(Stmt::Expr(e)))
        } else if starts_assignment(self.peek().kind) {
            Ok(BlockItem::Stmt(self.refuse_assignment(&e)))
        } else {
            Ok(BlockItem::Tail(e))
        }
    }

    /// Read on past an assignment to `target`, which names nothing that can be assigned, or not as an assignment does.
    fn refuse_assignment(&mut self, target: &Expr) -> Stmt {
        self.record(Diagnostic::error(target.span(), why_not_assigned(target)));
        let target = target.span();
        // One error for the statement: a value that is missing, or is an assignment too, adds none.
        while starts_assignment(self.peek().kind) {
            self.bump();
            if self.peek().kind != TokenKind::Semi && !ends_group(self.peek().kind) {
                self.parse_expr_recovering();
            }
        }
        // A missing `;` is no second error.
        if self.peek().kind == TokenKind::Semi {
            self.bump();
        }
        Stmt::Error { span: target.merge(self.tokens[self.pos - 1].span) }
    }

    /// Run `f` inside `around`.
    fn inside<T>(&mut self, around: Around, f: impl FnOnce(&mut Self) -> T) -> T {
        self.around.push(around);
        let r = f(self);
        self.around.pop();
        r
    }

    /// A loop's body, or a `while let`'s value and body: where `label` names the loop.
    fn inside_loop<T>(&mut self, label: Option<&Label>, takes_value: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        self.inside(Around::Loop { label: label.map(|l| l.name.clone()), takes_value }, f)
    }

    /// Where an exit naming `name` goes from here: the innermost loop of the name wins.
    fn exit_target(&self, name: &str) -> ExitTarget {
        let mut crossed = 0;
        let mut outside = false;
        for around in self.around.iter().rev() {
            match around {
                Around::Body => outside = true,
                Around::Loop { label, .. } if label.as_deref() != Some(name) => crossed += 1,
                Around::Condition(label) if label != name => {}
                Around::Loop { .. } | Around::Condition(_) if outside => return ExitTarget::OutsideBody,
                Around::Loop { takes_value, .. } => return ExitTarget::Loop { crossed, takes_value: *takes_value },
                Around::Condition(_) => return ExitTarget::OwnCondition,
            }
        }
        ExitTarget::Unknown
    }

    /// The position just past the run of `'name:` that starts here.
    fn labels_end(&self) -> usize {
        let mut i = self.pos;
        while self.tokens[i].kind == TokenKind::Label && self.tokens[i + 1].kind == TokenKind::Colon {
            i += 2;
        }
        i
    }

    /// Take the run of `'name:` that starts here and answer the label of the loop after it. A label before
    /// anything else, another label included, is recorded as an error, and what follows is read without it. A
    /// name no label can have is recorded too, and kept, so the exits that name it still find their loop.
    fn parse_labels(&mut self) -> Option<Label> {
        let end = self.labels_end();
        while self.pos < end {
            let span = self.bump().span;
            self.bump(); // `:` (checked by `labels_end`)
            let label = Label { name: self.text(span), span };
            let before_loop =
                self.pos == end && matches!(self.peek().kind, TokenKind::Loop | TokenKind::While | TokenKind::For);
            if !before_loop {
                self.record(Diagnostic::error(span, "a label names a `loop`, `while` or `for`"));
                continue;
            }
            self.refuse_reserved_label(&label);
            return Some(label);
        }
        None
    }

    /// Refuse a name no label can have, as Rust does: `'_`, a keyword, and `'static`, a lifetime there. `type` is
    /// a keyword only by where it stands, so `keyword_kind` leaves it out. A letter outside ASCII is refused here
    /// too, as no name in the language has one.
    fn refuse_reserved_label(&mut self, label: &Label) {
        let word = label.name.trim_start_matches('\'');
        if !word.is_ascii() {
            self.record(Diagnostic::error(label.span, "a label is made of ASCII letters, digits and `_`"));
        } else if matches!(word, "_" | "static" | "type") || keyword_kind(word).is_some() {
            let message = format!("`{}` cannot be a label: use another name", label.name);
            self.record(Diagnostic::error(label.span, message));
        }
    }

    /// Skip forward to just past the next `;`, or to the `}` or end of input that closes the
    /// construct recovery started inside — whichever comes first.
    ///
    /// **THE DEPTH COUNTER IS WHAT MAKES THIS SAFE INSIDE A NESTED BLOCK.** Without it, resync
    /// cannot tell a nested block's own `;` from a statement boundary. On `"fn (a) { 1; } fn g(b) {
    /// b }"` — where the missing name fails `parse_fn` before it ever reaches the body — a
    /// depth-blind resync stops at the body's `;` instead of running past the `}` that closes it,
    /// leaving that `}` behind as a stray token that costs a second, unrelated diagnostic.
    ///
    /// Consumes nothing at `Eof` or at a `}` belonging to an enclosing block, which is what leaves
    /// the enclosing `parse_block_body` free to see its own close token. That also means resync can
    /// return without advancing, which is why its caller carries the progress rule.
    fn resync(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.peek().kind {
                TokenKind::Eof => return,
                TokenKind::LBrace => {
                    depth += 1;
                    self.bump();
                }
                TokenKind::RBrace => {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                    self.bump();
                    // A block closing back to the depth we started at IS a statement boundary.
                    // Without this, `fn (a) { 1; }` — which fails at the missing name, before its
                    // body — resyncs past the body's `}` and then keeps going, because there is no
                    // `;` after a braced construct. It would eat every following declaration.
                    //
                    // Unless an `else` follows: that `}` closed one branch of an `if` chain, and
                    // stopping there would make every later `else if` link a statement of its own,
                    // each costing another diagnostic.
                    if depth == 0 && self.peek().kind != TokenKind::Else {
                        // Ends the same statement, as after a `let`'s `else` block; left behind, it would
                        // cost a diagnostic of its own.
                        if self.peek().kind == TokenKind::Semi {
                            self.bump();
                        }
                        return;
                    }
                }
                TokenKind::Semi if depth == 0 => {
                    self.bump();
                    return;
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    /// `expect`, but a mismatch is recorded rather than propagated. Answers the span the construct
    /// should end at: the matched token's, when it was consumed, or a zero-width span at the
    /// current token's start when nothing matched.
    ///
    /// **ZERO-WIDTH, NOT THE MISMATCHED TOKEN'S FULL SPAN.** That token was never consumed here --
    /// it still belongs to whatever the caller parses next. Answering its full span would make the construct
    /// claim source that a following sibling also claims. A zero-width span at the same start point marks
    /// exactly where the construct ended without stealing source the next construct still owns.
    ///
    /// Recording here counts a recovery, so `parse_full` still answers `None` for the file.
    fn expect_or_record(&mut self, kind: TokenKind, what: &str) -> Span {
        let t = self.peek();
        if t.kind == kind {
            self.bump().span
        } else {
            self.record(Diagnostic::error(t.span, format!("expected {what}")));
            Span::new(t.span.start, t.span.start)
        }
    }

    /// Parse an expression, or record the failure and answer an `Expr::Error` covering what was
    /// consumed trying.
    ///
    /// **DOES NOT RESYNC.** The statement that called this owns the resync rule, and skipping ahead
    /// here would eat the `;` the caller is about to expect. When a token was consumed trying, the
    /// span covers it; when nothing was -- whether that is real end of input, or `parse_expr`
    /// failing on the very first token it saw -- the span is a zero-width position at that token's
    /// start, not the token's full span. The token was never consumed, so it still belongs to
    /// whatever the caller parses next; claiming its full span here would give this `Expr::Error` a
    /// span that overlaps the statement that follows. A zero-width span still marks the correct
    /// insertion point, and `record` still fires there so the source-loss invariant holds.
    fn parse_expr_recovering(&mut self) -> Expr {
        let before = self.pos;
        match self.parse_expr() {
            Ok(e) => e,
            Err(d) => {
                self.record(d);
                let start = self.tokens[before].span.start;
                let span = if self.pos == before {
                    Span::new(start, start)
                } else {
                    let end = self.tokens[self.pos - 1].span;
                    self.tokens[before].span.merge(end)
                };
                Expr::Error { span }
            }
        }
    }

    /// Parse statements + optional tail until (but not consuming) `close`, or until end of input.
    ///
    /// **INFALLIBLE, AND THAT IS THE RECOVERY.** A statement that does not parse becomes a
    /// `Stmt::Error` and the loop carries on, so one bad line costs one line rather than the file.
    /// Stopping at `Eof` as well as at `close` is what keeps an unclosed block's body: the caller
    /// records the missing brace instead of propagating an error that would discard everything
    /// collected here.
    fn parse_block_body(&mut self, close: TokenKind) -> Block {
        let start = self.peek().span;
        let mut stmts = Vec::new();
        let mut tail = None;
        // A statement loop cannot legitimately run more times than there are tokens. Exceeding that
        // turns a hang into a diagnostic, the same shape `MAX_TOKENS` and `MAX_PARSE_DEPTH` use.
        let bound = self.tokens.len() + 1;
        let mut turns = 0usize;
        while self.peek().kind != close && self.peek().kind != TokenKind::Eof {
            turns += 1;
            if turns > bound {
                self.record(Diagnostic::error(self.peek().span, "parser made no progress"));
                break;
            }
            let before = self.pos;
            match self.parse_block_item(close) {
                Ok(BlockItem::Stmt(s)) => stmts.push(s),
                Ok(BlockItem::Tail(e)) => {
                    tail = Some(Box::new(e));
                    break;
                }
                Err(d) => {
                    self.record(d);
                    self.resync();
                    // `resync` returns without advancing at a `}` that closes an enclosing block,
                    // and `parse_block_item` can fail without consuming (the depth guard does).
                    // One bump is what guarantees the loop terminates.
                    if self.pos == before {
                        self.bump();
                    }
                    let end = self.tokens[self.pos.saturating_sub(1).max(before)].span;
                    stmts.push(Stmt::Error { span: self.tokens[before].span.merge(end) });
                }
            }
        }
        // The loop above can exit two ways: at `close` (or `Eof`, when `close` IS `Eof`), where
        // `peek` is the token that ends this block and its full span belongs to the block -- a
        // brace-delimited block covers its own closing brace. Or via the `Tail` arm's `break`, on
        // whatever token stopped the tail expression, which was never consumed and still belongs to
        // whatever the caller parses next: in `"fn f(a) { 1 let x = 1; }"`, taking that `let`'s full
        // span into the block would extend `Stmt::Fn`'s own span over the sibling `Stmt::Let` parsed
        // from the very same `let`. A zero-width span at the stopping token's start marks the block's
        // end without claiming it.
        let peek = self.peek();
        let end = if peek.kind == close { peek.span } else { Span::new(peek.span.start, peek.span.start) };
        Block { stmts, tail, span: start.merge(end) }
    }

    #[inline(never)]
    fn parse_let(&mut self) -> PResult<Stmt> {
        let kw = self.expect(TokenKind::Let, "`let`")?;
        let mutable = if self.peek().kind == TokenKind::Mut {
            self.bump();
            true
        } else {
            false
        };
        let start = self.pos;
        if let Some(read) = self.parse_let_pattern(mutable) {
            let next = self.peek();
            let read = match next.kind {
                TokenKind::Assign | TokenKind::Colon => read,
                TokenKind::Pipe => {
                    let msg = "a `let` takes alternatives only in parentheses, as `let (A | B) = …`";
                    read.and(Err(Diagnostic::error(next.span, msg)))
                }
                _ => read.and(Err(Diagnostic::error(next.span, "expected `=`"))),
            };
            let pattern = self.or_refused(start, read, &[TokenKind::Assign, TokenKind::Colon])?;
            return self.finish_let_pattern(kw, pattern);
        }
        // Still propagating: with no name, or a name but no `=`, there is no well-formed binding
        // to salvage, and the statement is a `Stmt::Error` in full. Recovery in place begins at
        // the value, below.
        let name_tok = self.expect(TokenKind::Ident, "a variable name")?;
        let name = self.text(name_tok.span);
        let ty = self.parse_annotation()?;
        self.expect(TokenKind::Assign, "`=`")?;
        let at = self.pos;
        let value = self.parse_expr_recovering();
        if self.peek().kind == TokenKind::Else {
            if mutable || ty.is_some() {
                let msg = "`let … else` takes a pattern, with no `mut` or type";
                self.record(Diagnostic::error(self.peek().span, msg));
            }
            let kind = if name == "_" { PatternKind::Wildcard } else { PatternKind::Binding(name) };
            return self.parse_let_else(kw, Pattern { kind, span: name_tok.span }, value, at);
        }
        let semi = self.expect_or_record(TokenKind::Semi, "`;`");
        Ok(Stmt::Let { name, name_span: name_tok.span, mutable, value, span: kw.span.merge(semi), ty })
    }

    /// The pattern of a `let`, entered with `let` (and any `mut`) consumed. `None`, with nothing read, at a name
    /// alone, at what starts no pattern, and at what a `mut` cannot stand before, where the caller asks for a name.
    fn parse_let_pattern(&mut self, mutable: bool) -> Option<PResult<Pattern>> {
        if let Some(unit) = self.lone_unit() {
            return Some(Err(Diagnostic::error(unit, UNIT_IS_NO_LET)));
        }
        let kind = self.peek().kind;
        if kind == TokenKind::LParen {
            return Some(self.parse_let_tuple(mutable));
        }
        let after = self.tokens.get(self.pos + 1).map(|t| t.kind);
        if (kind, after) == (TokenKind::Ident, Some(TokenKind::LParen))
            && let Some(refusal) = self.function_after_let()
        {
            return Some(Err(refusal));
        }
        let no_mut = match (kind, after) {
            (TokenKind::Ident, Some(TokenKind::LBrace)) => Some("`let mut` cannot destructure a struct"),
            (TokenKind::Ident, Some(TokenKind::At)) => Some("`let mut` cannot bind with `@`"),
            (TokenKind::Ident, Some(TokenKind::ColonColon)) => Some(NO_MUT_BEFORE_A_PATTERN),
            // `f(` is no name: reading it as a pattern says what is wrong with it. So does a `|` after one.
            // A label is a character with no closing quote, an error of its own.
            (TokenKind::Ident, Some(TokenKind::LParen | TokenKind::Pipe))
            | (TokenKind::DotDot | TokenKind::DotDotEq | TokenKind::Label, _) => None,
            (TokenKind::Ident, _) => return None,
            _ if starts_pattern(kind) => Some(NO_MUT_BEFORE_A_PATTERN),
            _ => return None,
        };
        if let Some(message) = no_mut.filter(|_| mutable) {
            self.record(Diagnostic::error(self.peek().span, message));
        }
        Some(self.parse_pattern_no_top_or())
    }

    /// The refusal of `let f(x) = …`, entered at an `f` before a `(`, or `None` where `f(x)` is meant as a pattern: `f`
    /// starts as a variant does or is one the program declares, or the `let` has an `else`.
    #[inline(never)]
    fn function_after_let(&mut self) -> Option<Diagnostic> {
        let at = self.peek().span;
        let name = self.text(at);
        if name == "_" {
            return Some(Diagnostic::error(at, "`_` takes nothing in parentheses: write `let _ = …`"));
        }
        let past = self.past_part(self.pos + 1);
        if name.trim_start_matches('_').starts_with(|c: char| c.is_ascii_uppercase())
            || past.is_some_and(|past| self.else_follows(past))
            || self.names_a_variant(&name)
        {
            return None;
        }
        // Quoted where they read as one short line.
        let params = past
            .map(|past| &self.src[self.tokens[self.pos + 1].span.start..self.tokens[past - 1].span.end])
            .filter(|params| params.len() <= 40 && !params.contains('\n') && self.reads_as_parameters())
            .unwrap_or("(…)");
        Some(Diagnostic::error(at, format!("to declare a function, write `fn {name}{params} {{ … }}`")))
    }

    /// Whether the `(` after the name here opens a function's parameters. Reads them and goes back.
    fn reads_as_parameters(&mut self) -> bool {
        let before = (self.pos, self.recovered, self.hidden, self.record_braces);
        let diags = self.diags.len();
        self.pos += 2;
        let read = self.parse_param_list(TokenKind::RParen).is_ok();
        let reads = read && self.peek().kind == TokenKind::RParen && self.recovered == before.1;
        self.diags.truncate(diags);
        (self.pos, self.recovered, self.hidden, self.record_braces) = before;
        reads
    }

    /// Whether the `let` whose pattern ends before `at` has an `else`, one after a `}` being an `if`'s. No further
    /// than the next `let`, so that a file of them is read once.
    fn else_follows(&self, at: usize) -> bool {
        let mut depth = 0usize;
        for t in self.tokens[at..].windows(2) {
            match t[1].kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace if depth > 0 => depth -= 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace | TokenKind::Let => return false,
                TokenKind::Semi if depth == 0 => return false,
                TokenKind::Else if depth == 0 && t[0].kind != TokenKind::RBrace => return true,
                _ => {}
            }
        }
        false
    }

    fn names_a_variant(&mut self, name: &str) -> bool {
        let (src, tokens) = (self.src, &self.tokens);
        let declared = self.variants.get_or_insert_with(|| {
            let mut names = HashSet::new();
            // The brackets open inside an `enum`'s braces and those braces, or 0 before them.
            let mut depth = None;
            let mut last = TokenKind::Semi;
            for t in tokens {
                match (depth, t.kind) {
                    (_, TokenKind::Enum) => depth = Some(0),
                    (Some(0), kind) => depth = Some(usize::from(kind == TokenKind::LBrace)),
                    (Some(d), TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace | TokenKind::Lt) => {
                        depth = Some(d + 1);
                    }
                    (Some(d), TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace | TokenKind::Gt) => {
                        depth = (d > 1).then_some(d - 1);
                    }
                    (Some(1), TokenKind::Ident) if matches!(last, TokenKind::LBrace | TokenKind::Comma) => {
                        names.insert(&src[t.span.start..t.span.end]);
                    }
                    _ => {}
                }
                last = t.kind;
            }
            names
        });
        declared.contains(name)
    }

    /// `(p, q, ...)` in a `let`, entered at the `(`.
    ///
    /// Two or more patterns, with a trailing comma accepted after the second as a tuple literal takes
    /// one, or alternatives, which a `let` takes only in parentheses. `mut` is refused here rather than at
    /// the `let`: `let mut x` stays a binding.
    fn parse_let_tuple(&mut self, mutable: bool) -> PResult<Pattern> {
        let open = self.bump(); // `(` (checked by caller)
        if mutable {
            let message =
                if self.at_tuple() { "`let mut` cannot destructure a tuple" } else { NO_MUT_BEFORE_A_PATTERN };
            return Err(Diagnostic::error(open.span, message));
        }
        let mut parts = Vec::new();
        loop {
            let part = self.parse_pattern()?;
            if parts.len() == MAX_TUPLE_PARTS {
                let msg = format!("a tuple pattern has at most {MAX_TUPLE_PARTS} names");
                return Err(Diagnostic::error(part.span, msg));
            }
            parts.push(part);
            if self.peek().kind != TokenKind::Comma {
                break;
            }
            let comma = self.bump();
            if self.peek().kind == TokenKind::RParen {
                if parts.len() < 2 {
                    return Err(Diagnostic::error(comma.span, "a tuple pattern needs two or more names"));
                }
                break;
            }
        }
        let close = self.expect(TokenKind::RParen, "`)`")?;
        if parts.len() < 2 {
            let Some(alternatives) = parts.pop().filter(|p| matches!(p.kind, PatternKind::Or(_))) else {
                return Err(Diagnostic::error(open.span.merge(close.span), "a tuple pattern needs two or more names"));
            };
            return Ok(alternatives);
        }
        Ok(Pattern { kind: PatternKind::Tuple(parts), span: open.span.merge(close.span) })
    }

    /// Whether the parentheses just opened hold a tuple, so a comma of their own.
    fn at_tuple(&mut self) -> bool {
        let mut at = self.pos;
        while self.tokens[at].kind != TokenKind::RParen
            && let Some(next) = self.past_part(at)
        {
            if self.tokens[at].kind == TokenKind::Comma {
                return true;
            }
            at = next;
        }
        false
    }

    /// The span of the `()` where a whole pattern is one, under any `name @` and in any parentheses. A `_ @` has an
    /// error of its own to give.
    fn lone_unit(&self) -> Option<Span> {
        let (mut at, mut groups) = (self.pos, 0);
        let kind = |at: usize| self.tokens.get(at).map(|t| t.kind);
        loop {
            match (kind(at), kind(at + 1)) {
                (Some(TokenKind::Ident), Some(TokenKind::At)) if self.text(self.tokens[at].span) != "_" => at += 2,
                (Some(TokenKind::LParen), Some(TokenKind::RParen)) => break,
                (Some(TokenKind::LParen), _) => (at, groups) = (at + 1, groups + 1),
                _ => return None,
            }
        }
        let closed = (at + 2..at + 2 + groups).all(|at| kind(at) == Some(TokenKind::RParen));
        closed.then(|| self.tokens[at].span.merge(self.tokens[at + 1].span))
    }

    /// The pattern of a parameter or a `for` head, before one of `ends`.
    fn parse_binder(&mut self, ends: &[TokenKind]) -> PResult<Pattern> {
        let start = self.pos;
        let read = match self.lone_unit() {
            Some(unit) => Err(Diagnostic::error(unit, UNIT_IS_NO_PARAMETER)),
            None => self.parse_pattern_no_top_or(),
        };
        self.or_refused(start, read, ends)
    }

    /// The pattern `read` from `start`, or, where it was refused, its error and a `_` that stands in for all of it up
    /// to the one of `ends` that may follow it here. Reading on from there keeps a brace later in the statement from
    /// ending it early, which would add an error. The refusal is passed on where none of `ends` follows, or no pattern
    /// stands before it.
    fn or_refused(&mut self, start: usize, read: PResult<Pattern>, ends: &[TokenKind]) -> PResult<Pattern> {
        let Err(refusal) = read else { return read };
        let mut at = start;
        while let Some(next) = self.past_part(at) {
            at = next;
            if ends.contains(&self.tokens[at].kind) {
                let span = self.tokens[start].span.merge(self.tokens[at - 1].span);
                self.pos = at;
                self.record_braces = 0;
                self.record(refusal);
                return Ok(Pattern { kind: PatternKind::Wildcard, span });
            }
        }
        self.skip_open_records();
        Err(refusal)
    }

    /// The position past the token at `at`, or past the whole group where it opens one. `None` where it cannot stand
    /// in a pattern, or opens a group that is not closed before a token no pattern holds.
    ///
    /// Every group's end is found in one pass over the file: a scan that looked for its own would read to the end of
    /// the file from each bracket left open.
    fn past_part(&mut self, at: usize) -> Option<usize> {
        let kind = self.tokens[at].kind;
        if !matches!(kind, TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace) {
            return stands_in_pattern(kind).then_some(at + 1);
        }
        if self.closers.is_empty() {
            self.closers = vec![None; self.tokens.len()];
            let mut open = Vec::new();
            for (at, t) in self.tokens.iter().enumerate() {
                match t.kind {
                    TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => open.push(at),
                    TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                        if let Some(open) = open.pop() {
                            self.closers[open] = Some(at);
                        }
                    }
                    kind if stands_in_pattern(kind) => {}
                    _ => open.clear(),
                }
            }
        }
        self.closers[at].map(|close| close + 1)
    }

    /// Whether `pattern` is, under any `name @`, the `_` that stands in for one already refused, by `or_refused` or as
    /// a number past every `Nat`. That has its error, so nothing more is said of it.
    fn is_refused(&self, pattern: &Pattern) -> bool {
        let pattern = pattern.under_ats();
        pattern.kind == PatternKind::Wildcard && self.text(pattern.span) != "_"
    }

    /// The `= value;` of a `let` whose pattern has been read, or its `= value else { … };`.
    fn finish_let_pattern(&mut self, kw: Token, pattern: Pattern) -> PResult<Stmt> {
        let refused = self.is_refused(&pattern);
        // With no `name @` before it, a name or `_` got here past a refused `_ @`, and takes a type without it.
        let single = matches!(pattern.kind, PatternKind::Binding(_) | PatternKind::Wildcard);
        if let Some(ty) = self.parse_annotation()?
            && !refused
            && !single
        {
            // Recorded, not propagated: the type was read whole, so the `let` goes on past it.
            self.record(Diagnostic::error(ty.span, "a `let` takes a type only after a single name"));
        }
        self.expect(TokenKind::Assign, "`=`")?;
        let at = self.pos;
        let value = self.parse_expr_recovering();
        if self.peek().kind == TokenKind::Else {
            return self.parse_let_else(kw, pattern, value, at);
        }
        let semi = self.expect_or_record(TokenKind::Semi, "`;`");
        Ok(Stmt::LetPat { pattern, value, span: kw.span.merge(semi) })
    }

    /// The `else { … };` of a `let` whose pattern and value have been read, the value from the token at `at`. A
    /// value that ends in `}` needs parentheses, as Rust asks, so that the `}` and the `else` cannot read as an
    /// `if`'s. So does a `&&` or `||`, as in an `if let`.
    fn parse_let_else(&mut self, kw: Token, pattern: Pattern, value: Expr, at: usize) -> PResult<Stmt> {
        if let Some(op) = self.bare_lazy_op(&value, at) {
            self.record(Diagnostic::error(op, BARE_LAZY_VALUE));
        } else if self.tokens[self.pos - 1].kind == TokenKind::RBrace && !matches!(value, Expr::Error { .. }) {
            let msg = "put a value that ends in `}` in parentheses before `else`";
            self.record(Diagnostic::error(value.span(), msg));
        }
        self.bump(); // `else` (checked by caller)
        let open = self.peek().span;
        let outer = std::mem::take(&mut self.ended_ifs);
        let read = self.parse_braced_block();
        let ended = std::mem::replace(&mut self.ended_ifs, outer);
        let else_blk = read?;
        let ended_ifs = never::deciding_ifs(&else_blk, ended);
        let else_span = open.merge(else_blk.span);
        let semi = self.expect_or_record(TokenKind::Semi, "`;`");
        let span = kw.span.merge(semi);
        Ok(Stmt::LetElse { pattern: Box::new(pattern), value, else_blk, else_span, ended_ifs, span })
    }

    /// The `&&` or `||` that `value`, just read from the token at `at`, is at its top, unless parentheses hold
    /// it: the tree does not record those.
    fn bare_lazy_op(&self, value: &Expr, at: usize) -> Option<Span> {
        if !matches!(value, Expr::Binary { op: BinOp::And | BinOp::Or, .. }) {
            return None;
        }
        let mut depth = 0usize;
        for t in &self.tokens[at..self.pos] {
            match t.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => depth = depth.saturating_sub(1),
                TokenKind::AndAnd | TokenKind::OrOr if depth == 0 => return Some(t.span),
                _ => {}
            }
        }
        None
    }

    #[inline(never)]
    fn parse_fn(&mut self) -> PResult<Stmt> {
        let kw = self.expect(TokenKind::Fn, "`fn`")?;
        let name_tok = self.expect(TokenKind::Ident, "a function name")?;
        let name = self.text(name_tok.span);
        let type_params = self.parse_type_params()?;
        self.expect(TokenKind::LParen, "`(`")?;
        let params = self.parse_param_list(TokenKind::RParen)?;
        self.expect(TokenKind::RParen, "`)`")?;
        let ret = if self.peek().kind == TokenKind::Arrow {
            self.bump();
            Some(self.parse_type()?)
        } else {
            None
        };
        let body = self.inside(Around::Body, Self::parse_braced_block)?;
        let span = kw.span.merge(body.span);
        Ok(Stmt::Fn { name, name_span: name_tok.span, params, body, span, type_params, ret, starts_run: false })
    }

    /// `struct Name<T> { field: Type, ... }`, a trailing comma allowed. Read wherever a statement may
    /// stand; typeck refuses one below the top level.
    #[inline(never)]
    fn parse_struct(&mut self) -> PResult<Stmt> {
        let kw = self.expect(TokenKind::Struct, "`struct`")?;
        let name_tok = self.expect(TokenKind::Ident, "a type name")?;
        let type_params = self.parse_type_params()?;
        self.expect(TokenKind::LBrace, "`{`")?;
        let mut fields = Vec::new();
        while self.peek().kind != TokenKind::RBrace {
            let tok = self.expect(TokenKind::Ident, "a field name")?;
            self.expect(TokenKind::Colon, "`:` and the field's type")?;
            let ty = self.parse_type()?;
            if fields.len() == MAX_TUPLE_PARTS {
                let msg = format!("a struct has at most {MAX_TUPLE_PARTS} fields");
                return Err(Diagnostic::error(tok.span, msg));
            }
            fields.push(Param { name: self.text(tok.span), span: tok.span, ty: Some(ty), pattern: None });
            if self.peek().kind != TokenKind::Comma {
                break;
            }
            self.bump();
        }
        let close = self.expect(TokenKind::RBrace, "`}`")?;
        let name = self.text(name_tok.span);
        Ok(Stmt::RecordType { name, name_span: name_tok.span, type_params, fields, span: kw.span.merge(close.span) })
    }

    /// `type Name = T;`. Read wherever a statement may stand; typeck refuses one below the top level.
    #[inline(never)]
    fn parse_type_alias(&mut self) -> PResult<Stmt> {
        let kw = self.expect(TokenKind::Type, "`type`")?;
        let name_tok = self.expect(TokenKind::Ident, "a type name")?;
        if self.peek().kind == TokenKind::Lt {
            return Err(Diagnostic::error(self.peek().span, "a type alias takes no type parameters"));
        }
        self.expect(TokenKind::Assign, "`=`")?;
        let target = self.parse_type()?;
        let semi = self.expect_or_record(TokenKind::Semi, "`;`");
        let name = self.text(name_tok.span);
        Ok(Stmt::TypeAlias { name, name_span: name_tok.span, target, span: kw.span.merge(semi) })
    }

    /// Parse the head of an `if`, `while`, `for` or `match`, where `Ident {` starts the body.
    fn parse_head(&mut self) -> PResult<Expr> {
        self.parse_head_with_lazy_ops(true)
    }

    fn parse_head_with_lazy_ops(&mut self, allow_lazy_ops: bool) -> PResult<Expr> {
        let outer = std::mem::replace(&mut self.no_struct, true);
        let r = self.parse_expr_with_lazy_ops(allow_lazy_ops);
        self.no_struct = outer;
        r
    }

    /// Run `f` where `Ident {` starts a struct literal again: inside a bracket, an argument list, a
    /// closure body or a field value.
    fn allowing_struct<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        let outer = std::mem::replace(&mut self.no_struct, false);
        let r = f(self);
        self.no_struct = outer;
        r
    }

    fn parse_while(&mut self, label: Option<Label>) -> PResult<Stmt> {
        let kw = self.expect(TokenKind::While, "`while`")?;
        if self.peek().kind == TokenKind::Let {
            return self.with_let_condition_depth(kw, |p, kw| p.parse_while_let(kw, label));
        }
        self.parse_plain_while(kw, label)
    }

    /// A `while` with a condition, its keyword `kw` taken.
    #[inline(never)]
    fn parse_plain_while(&mut self, kw: Token, label: Option<Label>) -> PResult<Stmt> {
        let cond = match &label {
            Some(l) => self.inside(Around::Condition(l.name.clone()), Self::parse_head)?,
            None => self.parse_head()?,
        };
        let body = self.inside_loop(label.as_ref(), false, Self::parse_braced_block)?;
        let span = loop_span(label.as_ref(), kw, body.span);
        Ok(Stmt::While { label, cond, body, span })
    }

    /// Bound the entire subtree, including ordinary blocks and else-if links inside it.
    fn with_let_condition_depth<T>(
        &mut self,
        kw: Token,
        parse: impl FnOnce(&mut Self, Token) -> PResult<T>,
    ) -> PResult<T> {
        if self.depth >= MAX_LET_CONDITION_DEPTH {
            return Err(Diagnostic::error(kw.span, "let condition nested too deeply"));
        }
        let outer = std::mem::replace(&mut self.depth_limit, MAX_LET_CONDITION_DEPTH);
        let result = parse(self, kw);
        self.depth_limit = outer;
        result
    }

    /// `while let p = e { b }`, at `let`, as `while true { match e { p => { b }, _ => break } }`: the
    /// scrutinee is read again each turn, a miss leaves the loop, and `break` and `continue` in `b`
    /// belong to this loop, as they do in `e`. The `true`, the `_` and the `break` take the `while`
    /// keyword's span.
    #[inline(never)]
    fn parse_while_let(&mut self, kw: Token, label: Option<Label>) -> PResult<Stmt> {
        let (pattern, scrutinee, open, body) = self.inside_loop(label.as_ref(), false, |p| {
            let (pattern, scrutinee) = p.parse_let_head()?;
            let open = p.peek().span;
            Ok((pattern, scrutinee, open, p.parse_braced_block()?))
        })?;
        let body = while_let_turn(kw, pattern, scrutinee, open, body);
        let span = loop_span(label.as_ref(), kw, body.span);
        Ok(Stmt::While { label, cond: Expr::Bool { value: true, span: kw.span }, body, span })
    }

    /// `let p = e` in the head of an `if let` or `while let`, at `let`. A `&&` or `||` scrutinee needs
    /// parentheses, as Rust asks, so that a later let chain cannot change what a head means.
    fn parse_let_head(&mut self) -> PResult<(Pattern, Expr)> {
        self.expect(TokenKind::Let, "`let`")?;
        let start = self.pos;
        let read = self.parse_pattern();
        let pattern = self.or_refused(start, read, &[TokenKind::Assign])?;
        self.expect(TokenKind::Assign, "`=` and the value to match")?;
        let scrutinee = self.parse_head_with_lazy_ops(false)?;
        Ok((pattern, scrutinee))
    }

    /// A range head counts without allocating a list, even if it was parenthesized, and binds one
    /// name or `_`. Every other head is a list expression, whose elements match a pattern with no
    /// top-level `|`. Propagate header errors for the statement loop to recover.
    #[inline(never)]
    fn parse_for(&mut self, label: Option<Label>) -> PResult<Stmt> {
        let kw = self.expect(TokenKind::For, "`for`")?;
        // A `mut` is the pattern's to refuse.
        if !starts_pattern(self.peek().kind) && self.peek().kind != TokenKind::Mut {
            return Err(Diagnostic::error(self.peek().span, "expected a loop variable name"));
        }
        let mut pattern = self.parse_binder(&[TokenKind::In])?;
        // A bare `_` names the element `_`, so a body that reads `_` sees it.
        if pattern.kind == PatternKind::Wildcard {
            pattern.kind = PatternKind::Binding("_".to_string());
        }
        self.expect(TokenKind::In, "`in`")?;
        let mut head = self.parse_head()?;
        let body = self.inside_loop(label.as_ref(), false, Self::parse_braced_block)?;
        let span = loop_span(label.as_ref(), kw, body.span);
        let Expr::Range { start, end, inclusive, span: range_span } = &mut head else {
            return Ok(Stmt::ForEach { label, pattern, list: Box::new(head), body, span });
        };
        // A range loop counts in one variable, so its head is a name, `_` among them.
        let PatternKind::Binding(name) = pattern.kind else {
            if !self.is_refused(&pattern) {
                self.record(Diagnostic::error(pattern.span, "a range loop binds one name"));
            }
            return Ok(Stmt::ForEach { label, pattern, list: Box::new(head), body, span });
        };
        let var = Param { name, span: pattern.span, ty: None, pattern: None };
        // `Expr` has a `Drop`, so its fields are swapped out rather than moved.
        let hole = || Box::new(Expr::Error { span: *range_span });
        let (start, end) = (std::mem::replace(start, hole()), std::mem::replace(end, hole()));
        Ok(Stmt::For { label, var, start, end, inclusive: *inclusive, body, span })
    }

    /// `enum Name<P, ...> { V, W(T, ...), ... }`. Accepted in any block: whether it stands at the top level is
    /// typeck's question, as whether its names are declared is. A variant written `V()` is refused here, since the
    /// one spelling of a field-less variant is the bare name its path names.
    fn parse_enum(&mut self) -> PResult<Stmt> {
        let kw = self.expect(TokenKind::Enum, "`enum`")?;
        let name_tok = self.expect(TokenKind::Ident, "a type name")?;
        let name = self.text(name_tok.span);
        let type_params = self.parse_type_params()?;
        self.expect(TokenKind::LBrace, "`{`")?;
        let mut variants = Vec::new();
        while self.peek().kind != TokenKind::RBrace {
            let tok = self.expect(TokenKind::Ident, "a variant name")?;
            let mut fields = Vec::new();
            if self.peek().kind == TokenKind::LParen {
                let open = self.bump();
                fields = self.parse_type_list(TokenKind::RParen)?;
                let close = self.expect(TokenKind::RParen, "`)`")?;
                if fields.is_empty() {
                    let msg = "a variant with no fields is written without parentheses";
                    return Err(Diagnostic::error(open.span.merge(close.span), msg));
                }
            }
            variants.push(Variant { name: self.text(tok.span), span: tok.span, fields });
            if self.peek().kind == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        let close = self.expect(TokenKind::RBrace, "`}`")?;
        Ok(Stmt::SumType { name, name_span: name_tok.span, type_params, variants, span: kw.span.merge(close.span) })
    }

    /// `Type::Variant`, the `Type` already read as `ty`. A path names exactly a type and one of its variants, so a
    /// third segment is refused, and so are type arguments, which a binding's annotation gives instead. Its own
    /// function so a later pattern reads a path the way an expression does.
    fn parse_path(&mut self, ty: Token) -> PResult<Expr> {
        self.expect(TokenKind::ColonColon, "`::`")?;
        if matches!(self.peek().kind, TokenKind::Lt | TokenKind::Le) {
            let lt = self.peek().span;
            return Err(Diagnostic::error(lt, "type arguments are not written in a path; annotate the binding"));
        }
        let variant = self.expect(TokenKind::Ident, "a variant name after `::`")?;
        if self.peek().kind == TokenKind::ColonColon {
            let extra = self.peek().span;
            return Err(Diagnostic::error(extra, "a path names a type and one of its variants"));
        }
        Ok(Expr::Qualified {
            ty: self.text(ty.span),
            ty_span: ty.span,
            variant: self.text(variant.span),
            variant_span: variant.span,
            span: ty.span.merge(variant.span),
        })
    }

    /// `assert(COND);` or `assert(COND, "MESSAGE");`. The parentheses read as a call's arguments and
    /// their shape is checked after, so a wrong count and a computed message each get their own error
    /// rather than a bare "expected `)`". A shape error propagates, so the statement loop resyncs.
    #[inline(never)]
    fn parse_assert(&mut self) -> PResult<Stmt> {
        let kw = self.expect(TokenKind::Assert, "`assert`")?;
        let (mut args, call) = self.parse_fault_args(kw, "assert")?;
        if args.is_empty() || args.len() > 2 {
            return Err(Diagnostic::error(call, "`assert` takes a condition and an optional message"));
        }
        let message = if args.len() == 2 { args.pop().as_ref().map(message_of).transpose()? } else { None };
        let Some(cond) = args.pop() else { unreachable!("one or two arguments, checked above") };
        let semi = self.expect_or_record(TokenKind::Semi, "`;`");
        Ok(Stmt::Assert { cond, message, span: kw.span.merge(semi) })
    }

    /// The parenthesised arguments after the fault keyword `kw`, spelled `name`, and the span from
    /// the keyword to the `)`. A `!` after the keyword is Rust's macro spelling, refused by name.
    fn parse_fault_args(&mut self, kw: Token, name: &str) -> PResult<(Vec<Expr>, Span)> {
        if self.peek().kind == TokenKind::Bang {
            let bang = self.peek().span;
            return Err(Diagnostic::error(bang, format!("redextape has no macros: drop the `!` after `{name}`")));
        }
        self.expect(TokenKind::LParen, "`(`")?;
        let args = self.parse_expr_list(TokenKind::RParen)?;
        let close = self.expect(TokenKind::RParen, "`)`")?;
        Ok((args, kw.span.merge(close.span)))
    }

    /// The position just past the identifier here and any run of `.name` or `.k` after it.
    fn assign_path_end(&self) -> usize {
        let mut i = self.pos + 1;
        while self.tokens[i].kind == TokenKind::Dot
            && matches!(self.tokens[i + 1].kind, TokenKind::Ident | TokenKind::Nat(_))
        {
            i += 2;
        }
        i
    }

    #[inline(never)]
    fn parse_assign(&mut self) -> PResult<Stmt> {
        let name_tok = self.bump(); // Ident (checked by caller)
        let target = self.text(name_tok.span);
        let mut path = Vec::new();
        while self.peek().kind == TokenKind::Dot {
            self.bump();
            let seg = self.bump(); // Ident or Nat (checked by `assign_path_end`)
            if let TokenKind::Nat(index) = seg.kind {
                // One the lexer refused has its error already.
                if index.is_none() {
                    continue;
                }
                return Err(Diagnostic::error(seg.span, "a tuple part cannot be assigned"));
            }
            // Each field costs one level, as it does in an expression: the path rebuilds by recursion.
            if self.depth + u32::try_from(path.len()).unwrap_or(u32::MAX) >= self.depth_limit {
                return Err(Diagnostic::error(seg.span, "field path nested too deeply"));
            }
            self.reach(self.depth + u32::try_from(path.len() + 1).unwrap_or(u32::MAX));
            path.push(Param { name: self.text(seg.span), span: seg.span, ty: None, pattern: None });
        }
        // The caller saw `=` or a compound token here, so the `expect` only ever passes.
        let op = compound_op(self.peek().kind);
        if op.is_some() {
            self.bump();
        } else {
            self.expect(TokenKind::Assign, "`=`")?;
        }
        let value = self.parse_expr_recovering();
        let semi = self.expect_or_record(TokenKind::Semi, "`;`");
        Ok(Stmt::Assign { target, path, target_span: name_tok.span, value, op, span: name_tok.span.merge(semi) })
    }

    fn parse_param_list(&mut self, close: TokenKind) -> PResult<Vec<Param>> {
        let mut params = Vec::new();
        // A closure's list may also end at a `||`: `closing_pipe` splits it.
        while self.peek().kind != close && !(close == TokenKind::Pipe && self.peek().kind == TokenKind::OrOr) {
            params.push(self.parse_param(close)?);
            if self.peek().kind == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        Ok(params)
    }

    /// One `fn` or closure parameter: a name, `_`, a tuple pattern or a struct pattern, any of them after
    /// `name @`, then an optional `: T`. A pattern here never takes a top-level `|`, which in a closure's
    /// list is the `|` that closes it. A lone `_` names its value `_`, as a `for` head's does. Any other
    /// pattern keeps its pattern and takes a hidden name, `$arg{n}`, which no source can bind.
    fn parse_param(&mut self, close: TokenKind) -> PResult<Param> {
        let t = self.peek();
        if !starts_pattern(t.kind) && t.kind != TokenKind::Mut {
            return Err(Diagnostic::error(t.span, "expected a parameter name"));
        }
        // A closure's list may end at a `||`, as in `parse_param_list`.
        let last = if close == TokenKind::Pipe { TokenKind::OrOr } else { close };
        let ends = [TokenKind::Comma, TokenKind::Colon, close, last];
        // Only a name that is the whole parameter can be changed; one a pattern binds cannot.
        let whole = t.kind == TokenKind::Mut
            && self.tokens[self.pos + 1].kind == TokenKind::Ident
            && !matches!(
                self.tokens[self.pos + 2].kind,
                TokenKind::At | TokenKind::LBrace | TokenKind::ColonColon | TokenKind::LParen
            );
        let mut pattern = if whole {
            self.or_refused(self.pos, Err(Diagnostic::error(t.span, NO_MUT_ON_A_PARAMETER)), &ends)?
        } else {
            self.parse_binder(&ends)?
        };
        if pattern.kind == PatternKind::Wildcard {
            pattern.kind = PatternKind::Binding("_".to_string());
        }
        // Recorded, not propagated: the pattern was read whole, so the list goes on past it.
        if !matches!(
            pattern.under_ats().kind,
            PatternKind::Wildcard | PatternKind::Binding(_) | PatternKind::Tuple(_) | PatternKind::Record { .. }
        ) {
            self.record(Diagnostic::error(pattern.span, NOT_A_PARAMETER));
        }
        let ty = self.parse_annotation()?;
        let span = pattern.span;
        if let PatternKind::Binding(name) = pattern.kind {
            return Ok(Param { name, span, ty, pattern: None });
        }
        let name = format!("$arg{}", self.hidden);
        self.hidden += 1;
        Ok(Param { name, span, ty, pattern: Some(Box::new(pattern)) })
    }

    /// `fn`/`while`/`if`/block bodies all funnel through here, so it's a recursion choke point
    /// beside `parse_binary`, `parse_prefix` and `parse_else_if` — nested braced blocks never touch
    /// `parse_binary` themselves, so without this guard they could recurse past the native stack limit
    /// uncaught. Shares `self.depth`/`MAX_PARSE_DEPTH` with `parse_binary` so expression- and
    /// block-nesting accumulate on one counter, bounding total nesting. Mirrors `parse_binary`'s
    /// wrapper/inner split: the check wraps `parse_braced_block_inner` so every nesting level is
    /// counted and every return path (`Ok` and `?`-propagated `Err`) decrements `self.depth`.
    fn parse_braced_block(&mut self) -> PResult<Block> {
        self.descend();
        if self.depth > self.depth_limit {
            self.depth -= 1;
            return Err(Diagnostic::error(self.peek().span, "block nested too deeply"));
        }
        let r = self.allowing_struct(Self::parse_braced_block_inner);
        self.depth -= 1;
        r
    }

    fn parse_braced_block_inner(&mut self) -> PResult<Block> {
        // Still propagating: with no `{` there is no block, and the construct is a `Stmt::Error`.
        self.expect(TokenKind::LBrace, "`{`")?;
        let block = self.parse_block_body(TokenKind::RBrace);
        // **NOT `?`.** `parse_block_body` consumes to end of input looking for this brace, so
        // everything it collected belongs to the statement that would fail here. Propagating
        // discards the file from an unclosed brace onward, and an unclosed brace is what a buffer
        // looks like while its author is still inside the function.
        self.expect_or_record(TokenKind::RBrace, "`}`");
        Ok(block)
    }

    // --- Expression parsing (precedence climbing) ---

    /// A whole expression: operators, then at most one `..` or `..=` and its end. A range binds below
    /// `||` and does not associate, so `0..n + 1` ends at `n + 1`, `a || b..c` starts at `a || b`, and
    /// a bound that is itself a range needs parentheses.
    fn parse_expr(&mut self) -> PResult<Expr> {
        self.parse_expr_with_lazy_ops(true)
    }

    /// A let condition forbids lazy operators at its top level, including both range bounds.
    /// Grouped expressions enter through `parse_expr` and use ordinary precedence.
    fn parse_expr_with_lazy_ops(&mut self, allow_lazy_ops: bool) -> PResult<Expr> {
        let start = self.parse_binary(0, allow_lazy_ops)?;
        if self.pos == self.open_if_end {
            return Ok(start);
        }
        let inclusive = match self.peek().kind {
            TokenKind::DotDot => false,
            TokenKind::DotDotEq => true,
            _ => return Ok(start),
        };
        self.bump();
        let end = self.parse_binary(0, allow_lazy_ops)?;
        if matches!(self.peek().kind, TokenKind::DotDot | TokenKind::DotDotEq) {
            return Err(Diagnostic::error(self.peek().span, "a range bound cannot be a range; add parentheses"));
        }
        let span = start.span().merge(end.span());
        Ok(Expr::Range { start: Box::new(start), end: Box::new(end), inclusive, span })
    }

    /// Precedence climbing. `min_bp` is the minimum binding power this call will accept.
    ///
    /// This is the main recursion choke point: every nested sub-expression (parens, brackets, call/method
    /// args, nested blocks, `if`/lambda bodies) passes back through here, so it's where the depth
    /// guard lives. The check wraps `parse_binary_inner` so every nesting level is counted and every
    /// return path (`Ok` and `?`-propagated `Err`) decrements `self.depth`.
    fn parse_binary(&mut self, min_bp: u8, allow_lazy_ops: bool) -> PResult<Expr> {
        self.descend();
        if self.depth > self.depth_limit {
            self.depth -= 1;
            return Err(Diagnostic::error(self.peek().span, "expression nested too deeply"));
        }
        let r = self.parse_binary_inner(min_bp, allow_lazy_ops);
        self.depth -= 1;
        r
    }

    fn parse_binary_inner(&mut self, min_bp: u8, allow_lazy_ops: bool) -> PResult<Expr> {
        let mut lhs = self.parse_prefix()?;
        while let Some((op, bp)) = infix_op(self.peek().kind) {
            if bp < min_bp || self.pos == self.open_if_end {
                break;
            }
            let token = self.bump();
            if !allow_lazy_ops && matches!(op, BinOp::And | BinOp::Or) {
                return Err(Diagnostic::error(token.span, BARE_LAZY_VALUE));
            }
            let rhs = self.parse_binary(bp + 1, allow_lazy_ops)?; // left-associative: rhs binds tighter
            let span = lhs.span().merge(rhs.span());
            lhs = Expr::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs), span };
        }
        Ok(lhs)
    }

    /// Any run of prefix `!` or `-` before a postfix expression: looser than calls and method calls,
    /// tighter than every infix operator, so `!f(x)` is `!(f(x))`, `-5.abs()` is `-(5.abs())`, and
    /// `!a && b` is `(!a) && b`.
    ///
    /// Each prefix operator recurses here without passing through `parse_binary`, so each one counts
    /// against `MAX_PARSE_DEPTH` itself, with the same wrapper/inner split; a run the guard did not
    /// see would recurse past the native stack limit, in the printer and typeck as well as here.
    fn parse_prefix(&mut self) -> PResult<Expr> {
        if !matches!(self.peek().kind, TokenKind::Bang | TokenKind::Minus) {
            return self.parse_postfix();
        }
        self.descend();
        if self.depth > self.depth_limit {
            self.depth -= 1;
            return Err(Diagnostic::error(self.peek().span, "expression nested too deeply"));
        }
        let r = self.parse_unary();
        self.depth -= 1;
        r
    }

    fn parse_unary(&mut self) -> PResult<Expr> {
        let op = self.bump();
        let operand = self.parse_prefix()?;
        // To the last token consumed, not to `operand.span()`: a parenthesised operand's span stops
        // inside its `)`, and `!(a)` / `-(a)` should cover the `)` it was written with.
        let span = op.span.merge(self.tokens[self.pos - 1].span);
        let operand = Box::new(operand);
        Ok(match op.kind {
            TokenKind::Bang => Expr::Not { operand, span },
            TokenKind::Minus => Expr::Neg { operand, span },
            _ => unreachable!("guarded by parse_prefix"),
        })
    }

    /// One level deeper. Every tree level a recursive pass descends into costs a parse level here or in
    /// `reach`, so `height` rises with it.
    fn descend(&mut self) {
        self.depth += 1;
        self.reach(self.depth);
    }

    /// A tree level at `level`, counted without moving `depth`, as a pattern or an assignment path is.
    fn reach(&mut self, level: u32) {
        self.height = self.height.max(level);
    }

    /// Atoms followed by any run of call `(...)`, method `.m(...)` and projection `.k` postfixes.
    ///
    /// **EACH PROJECTION OR FIELD READ COSTS ONE LEVEL OF `MAX_PARSE_DEPTH`, ON TOP OF ITS RECEIVER'S
    /// HEIGHT.** A projection prints, typechecks and desugars by recursing into its receiver, and every
    /// tree level a recursive pass descends into costs a parse level while it is parsed, so `height`
    /// after the atom is where the receiver's tree ends. Charged from there, `((t.0…).0…).0…` cannot
    /// stack chains that each fit into a spine past the limit; the levels are given back when the chain
    /// ends, and its height folds into the enclosing one.
    fn parse_postfix(&mut self) -> PResult<Expr> {
        let (depth, height) = (self.depth, self.height);
        self.height = depth;
        let r = self.parse_postfix_inner();
        self.depth = depth;
        self.height = height.max(self.height);
        r
    }

    fn parse_postfix_inner(&mut self) -> PResult<Expr> {
        let start = self.depth;
        let mut e = self.parse_atom()?;
        if self.pos == self.open_if_end {
            return Ok(e);
        }
        self.depth = self.height;
        loop {
            match self.peek().kind {
                // Calls and methods cost no level of their own: the printer walks their spines iteratively
                // (`postfix_chain`). Their arguments are read by `arguments`.
                TokenKind::LParen => {
                    self.bump();
                    let args = self.arguments(start)?;
                    let close = self.expect(TokenKind::RParen, "`)`")?;
                    let span = e.span().merge(close.span);
                    e = Expr::Call { callee: Box::new(e), args, span };
                }
                TokenKind::Dot if matches!(self.tokens[self.pos + 1].kind, TokenKind::Nat(_)) => {
                    self.bump();
                    let index_tok = self.bump();
                    let TokenKind::Nat(index) = index_tok.kind else { unreachable!("checked by the guard") };
                    // One the lexer refused names no part, and the receiver's own names still matter.
                    let Some(index) = index else { continue };
                    self.descend();
                    if self.depth > self.depth_limit {
                        return Err(Diagnostic::error(index_tok.span, "projection chain nested too deeply"));
                    }
                    let span = e.span().merge(index_tok.span);
                    e = Expr::Project { recv: Box::new(e), index, index_span: index_tok.span, span };
                }
                TokenKind::Dot => {
                    self.bump();
                    let name_tok = self.expect(TokenKind::Ident, "a field or method name")?;
                    let name = self.text(name_tok.span);
                    if self.peek().kind != TokenKind::LParen {
                        // A field read recurses into its receiver as a projection does, so costs a level.
                        self.descend();
                        if self.depth > self.depth_limit {
                            return Err(Diagnostic::error(name_tok.span, "field chain nested too deeply"));
                        }
                        let span = e.span().merge(name_tok.span);
                        e = Expr::Field { recv: Box::new(e), name, name_span: name_tok.span, span };
                        continue;
                    }
                    self.bump();
                    let args = self.arguments(start)?;
                    let close = self.expect(TokenKind::RParen, "`)`")?;
                    let span = e.span().merge(close.span);
                    e = Expr::Method { recv: Box::new(e), name, name_span: name_tok.span, args, span };
                }
                TokenKind::Question => {
                    let mark = self.bump().span;
                    // Checking and lowering recurse into the operand, as for a field read.
                    self.depth += if self.depth_limit == MAX_LET_CONDITION_DEPTH { 1 } else { QUESTION_LEVELS };
                    self.reach(self.depth);
                    if self.depth > self.depth_limit {
                        return Err(Diagnostic::error(mark, "`?` chain nested too deeply"));
                    }
                    e = question(e, mark);
                }
                _ => break,
            }
        }
        Ok(e)
    }

    /// A call's or method's arguments, read from `start`, the depth the chain began at: they hang off one
    /// node of the chain beside its receiver, not on top of it, so `x.m(D).m(D)…` does not stack its `D`s.
    /// The reads after the call stand on the higher of the chain so far and the arguments' height.
    fn arguments(&mut self, start: u32) -> PResult<Vec<Expr>> {
        let (depth, height) = (self.depth, self.height);
        (self.depth, self.height) = (start, start);
        let args = self.allowing_struct(|p| p.parse_expr_list(TokenKind::RParen));
        let reach = self.height;
        (self.depth, self.height) = (depth.max(reach), height.max(reach));
        args
    }

    fn parse_expr_list(&mut self, close: TokenKind) -> PResult<Vec<Expr>> {
        let mut items = Vec::new();
        while self.peek().kind != close {
            items.push(self.parse_expr()?);
            if self.peek().kind == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        Ok(items)
    }

    /// The label a `break` or `continue` names, if one follows it, with where it goes from here.
    fn parse_exit_label(&mut self) -> Option<ExitLabel> {
        let t = self.peek();
        if t.kind != TokenKind::Label {
            return None;
        }
        self.bump();
        let label = Label { name: self.text(t.span), span: t.span };
        let target = self.exit_target(&label.name);
        // Where a loop has the name, the error is at the loop's label.
        if target == ExitTarget::Unknown {
            self.refuse_reserved_label(&label);
        }
        Some(ExitLabel { label, target })
    }

    /// The rest of `break`, `continue` or `return` once its keyword `t` is taken. A `break` or `continue` may
    /// name a loop's label first; a label with a `:` after it is a loop's own. `continue` takes no
    /// value; `break` and `return` take one unless the statement or enclosing list ends or a `let`'s `else`
    /// follows. In the head of an `if`, `while`, `for` or `match`, a `{` after any of them opens that construct's body.
    #[inline(never)]
    fn parse_exit_rest(&mut self, t: Token) -> PResult<Expr> {
        let own = self.labels_end() > self.pos;
        let label = if t.kind == TokenKind::Return || own { None } else { self.parse_exit_label() };
        let head = label.as_ref().map_or(t.span, |l| t.span.merge(l.label.span));
        let next = self.peek().kind;
        let body = self.no_struct && next == TokenKind::LBrace;
        if t.kind == TokenKind::Continue {
            if starts_value(next) && !body {
                return Err(Diagnostic::error(self.peek().span, "`continue` takes no value"));
            }
            return Ok(Expr::Continue { label, span: head });
        }
        // Read as the value it plainly is, so the one mistake is one error.
        if own && t.kind == TokenKind::Break && self.tokens[self.pos + 2].kind == TokenKind::Loop {
            self.record(Diagnostic::error(self.peek().span, "put a labelled `loop` after `break` in parentheses"));
        }
        let ends = [
            TokenKind::Semi,
            TokenKind::RBrace,
            TokenKind::RParen,
            TokenKind::Comma,
            TokenKind::RBracket,
            TokenKind::FatArrow,
            TokenKind::Else,
            TokenKind::Eof,
        ];
        let value = if ends.contains(&next) || body { None } else { Some(Box::new(self.parse_expr()?)) };
        let span = if value.is_some() { t.span.merge(self.tokens[self.pos - 1].span) } else { head };
        Ok(if t.kind == TokenKind::Return { Expr::Return { value, span } } else { Expr::Break { label, value, span } })
    }

    /// Read a label that stands where a value or a pattern does: a character whose closing quote is missing.
    fn refuse_label_as_character(&mut self) {
        let label = self.bump();
        self.record(Diagnostic::error(label.span, "unterminated character literal"));
    }

    /// An atom that starts with a label: a labelled `loop`. Without a `:` it is a character literal whose closing
    /// quote is missing, and it alone is consumed. A label before anything but a loop is refused, and that is
    /// read as an operand if it starts one; a `while` or `for`, which has no value, is refused for itself.
    fn parse_labelled(&mut self) -> PResult<Expr> {
        let t = self.peek();
        if self.labels_end() == self.pos {
            self.refuse_label_as_character();
            return Ok(Expr::Error { span: t.span });
        }
        let label = self.parse_labels();
        match self.peek().kind {
            TokenKind::Loop => self.parse_loop(label),
            next if label.is_some() || starts_value(next) || matches!(next, TokenKind::Minus | TokenKind::OrOr) => {
                self.parse_prefix()
            }
            _ => Ok(Expr::Error { span: t.span.merge(self.tokens[self.pos - 1].span) }),
        }
    }

    fn parse_loop(&mut self, label: Option<Label>) -> PResult<Expr> {
        let kw = self.expect(TokenKind::Loop, "`loop`")?;
        let body = self.inside_loop(label.as_ref(), true, Self::parse_braced_block)?;
        let span = loop_span(label.as_ref(), kw, body.span);
        Ok(Expr::Loop { label, body: Box::new(body), span })
    }

    #[allow(clippy::too_many_lines, reason = "one arm per token that starts an atom")]
    fn parse_atom(&mut self) -> PResult<Expr> {
        let t = self.peek();
        match t.kind {
            TokenKind::Nat(value) => {
                self.bump();
                Ok(value.map_or(Expr::Error { span: t.span }, |value| Expr::Nat { value, span: t.span }))
            }
            TokenKind::True => {
                self.bump();
                Ok(Expr::Bool { value: true, span: t.span })
            }
            TokenKind::False => {
                self.bump();
                Ok(Expr::Bool { value: false, span: t.span })
            }
            TokenKind::Ident => {
                self.bump();
                if self.peek().kind == TokenKind::ColonColon {
                    return self.parse_path(t);
                }
                if self.peek().kind == TokenKind::LBrace {
                    if !self.no_struct {
                        return self.parse_record_rest(t);
                    }
                    let kind = |i: usize| self.tokens.get(self.pos + i).map(|t| t.kind);
                    let (next, after) = (kind(1), kind(2));
                    let literal = next == Some(TokenKind::DotDot)
                        || (next == Some(TokenKind::Ident)
                            && matches!(after, Some(TokenKind::Colon | TokenKind::Comma)));
                    if literal {
                        // Read as the literal it plainly is, so the head's body after it still parses
                        // and the one mistake is one error.
                        let msg = "a struct literal is not allowed here; wrap it in parentheses";
                        self.record(Diagnostic::error(t.span.merge(self.peek().span), msg));
                        return self.allowing_struct(|p| p.parse_record_rest(t));
                    }
                }
                Ok(Expr::Var { name: self.text(t.span), span: t.span })
            }
            TokenKind::ColonColon => Err(Diagnostic::error(t.span, "a path names a type and one of its variants")),
            TokenKind::Char(value) => {
                self.bump();
                Ok(Expr::Char { value, span: t.span })
            }
            TokenKind::Str => {
                self.bump();
                // The lexer read this literal once to find its end and report its faults; this reads it
                // again for its characters. A malformed one has already stopped `parse_full`.
                let chars = crate::escape::scan(self.src, t.span.start).chars;
                Ok(Expr::Str { chars, span: t.span })
            }
            TokenKind::LParen => self.allowing_struct(|p| p.parse_paren_rest(t)),
            TokenKind::LBracket => {
                self.bump();
                let items = self.allowing_struct(|p| p.parse_expr_list(TokenKind::RBracket))?;
                let close = self.expect(TokenKind::RBracket, "`]`")?;
                Ok(Expr::List { items, span: t.span.merge(close.span) })
            }
            TokenKind::LBrace => {
                let block = self.parse_braced_block()?;
                // MERGED WITH THE `{`, not taken from `block.span`. `parse_block_body` starts its span
                // at the first token INSIDE the braces, so `block.span` runs first-inner-token..`}` —
                // fine for a `Block`, which is a body and not an expression, but wrong for the
                // expression that CONTAINS it. Every other `Expr` variant's span covers its own opening
                // token (`Expr::List` merges `t.span` with the `]` right above), and the printer relies
                // on that: it uses `item.span().start` as "the offset this item's printed text begins
                // at" to decide what a comment precedes and how many newlines the author left before it.
                // With the inner start, a comment between `{` and the first statement would read as
                // being BEFORE the block entirely and escape its braces, and the gap measured for blank
                // lines would run across the `{` and its newline, inventing one. Design §14 and §17.
                let span = t.span.merge(block.span);
                Ok(Expr::Block { block: Box::new(block), span })
            }
            TokenKind::If => {
                self.bump();
                self.parse_if_rest(t)
            }
            TokenKind::Loop => self.parse_loop(None),
            TokenKind::Label => self.parse_labelled(),
            TokenKind::Break | TokenKind::Continue | TokenKind::Return => {
                self.bump();
                self.parse_exit_rest(t)
            }
            TokenKind::Pipe => {
                self.bump();
                let params = self.parse_param_list(TokenKind::Pipe)?;
                self.closing_pipe()?;
                let body = self.inside(Around::Body, |p| p.allowing_struct(Self::parse_expr))?;
                let span = t.span.merge(body.span());
                Ok(Expr::Lambda { params, body: Box::new(body), span })
            }
            // `||` is one token, so a closure with no parameters starts with it rather than with two
            // `Pipe`s. After an operand the same token is the infix `||`, which `infix_op` claims
            // before an atom is looked for.
            TokenKind::OrOr => {
                self.bump();
                let body = self.inside(Around::Body, |p| p.allowing_struct(Self::parse_expr))?;
                let span = t.span.merge(body.span());
                Ok(Expr::Lambda { params: Vec::new(), body: Box::new(body), span })
            }
            TokenKind::Match => {
                self.bump();
                self.parse_match_rest(t)
            }
            TokenKind::Panic => {
                self.bump();
                let (mut args, span) = self.parse_fault_args(t, "panic")?;
                if args.len() != 1 {
                    return Err(Diagnostic::error(span, "`panic` takes one string literal"));
                }
                let Some(arg) = args.pop() else { unreachable!("one argument, checked above") };
                Ok(Expr::Fail { message: message_of(&arg)?, span })
            }
            // Statement position takes `assert` in `parse_block_item`, so reaching it here means an
            // expression was expected.
            TokenKind::Assert => Err(Diagnostic::error(t.span, "`assert` is a statement")),
            _ => Err(Diagnostic::error(t.span, "expected an expression")),
        }
    }

    /// The rest of `(e)` or a tuple `(e1, e2, ...)` after its `(`, `t`.
    fn parse_paren_rest(&mut self, t: Token) -> PResult<Expr> {
        self.bump();
        let first = self.parse_expr()?;
        if self.peek().kind != TokenKind::Comma {
            // `(e)` is grouping: the expression itself, its span unwidened.
            self.expect(TokenKind::RParen, "`)`")?;
            return Ok(first);
        }
        let comma = self.bump();
        if self.peek().kind == TokenKind::RParen {
            return Err(Diagnostic::error(comma.span, "a tuple needs two or more parts"));
        }
        let mut items = vec![first];
        while self.peek().kind != TokenKind::RParen {
            let part = self.parse_expr()?;
            if items.len() == MAX_TUPLE_PARTS {
                let msg = format!("a tuple has at most {MAX_TUPLE_PARTS} parts");
                return Err(Diagnostic::error(part.span(), msg));
            }
            items.push(part);
            if self.peek().kind == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        let close = self.expect(TokenKind::RParen, "`)`")?;
        Ok(Expr::Tuple { items, span: t.span.merge(close.span) })
    }

    /// The rest of a struct literal `Name { x: e, y, ..base }` after its name, `name`: the fields in
    /// source order, a trailing comma allowed except after the base, which comes last.
    fn parse_record_rest(&mut self, name: Token) -> PResult<Expr> {
        self.bump(); // `{` (checked by caller)
        let mut fields = Vec::new();
        let mut base = None;
        self.allowing_struct(|p| {
            while p.peek().kind != TokenKind::RBrace {
                if p.peek().kind == TokenKind::DotDot {
                    p.bump();
                    base = Some(Box::new(p.parse_expr()?));
                    break;
                }
                let tok = p.expect(TokenKind::Ident, "a field name or `..`")?;
                let field = p.text(tok.span);
                let (value, shorthand) = if p.peek().kind == TokenKind::Colon {
                    p.bump();
                    (p.parse_expr()?, false)
                } else {
                    (Expr::Var { name: field.clone(), span: tok.span }, true)
                };
                if fields.len() == MAX_TUPLE_PARTS {
                    let msg = format!("a struct literal has at most {MAX_TUPLE_PARTS} fields");
                    return Err(Diagnostic::error(tok.span, msg));
                }
                fields.push(FieldInit { name: field, name_span: tok.span, value, shorthand });
                if p.peek().kind != TokenKind::Comma {
                    break;
                }
                p.bump();
            }
            Ok(())
        })?;
        let close = self.expect(TokenKind::RBrace, "`}`")?;
        let span = name.span.merge(close.span);
        Ok(Expr::RecordLit { name: self.text(name.span), name_span: name.span, fields, base, written: None, span })
    }

    /// The `|` that closes a closure's parameter list. The lexer always takes `||` as one token, so in
    /// `|x||y| x` the `|` closing `x` and the `|` opening `|y|` arrive together: as rustc does, take
    /// the first half here and leave the second as a `Pipe` for the body to start with.
    fn closing_pipe(&mut self) -> PResult<Token> {
        let t = self.peek();
        if t.kind != TokenKind::OrOr {
            return self.expect(TokenKind::Pipe, "`|`");
        }
        let mid = t.span.start + 1;
        self.tokens[self.pos] = Token { kind: TokenKind::Pipe, span: Span::new(mid, t.span.end) };
        Ok(Token { kind: TokenKind::Pipe, span: Span::new(t.span.start, mid) })
    }

    // --- Types ---

    /// `: T` after a name, or `None` when no `:` follows it.
    fn parse_annotation(&mut self) -> PResult<Option<TypeExpr>> {
        if self.peek().kind != TokenKind::Colon {
            return Ok(None);
        }
        self.bump();
        self.parse_type().map(Some)
    }

    /// `<T, U>` after a declaration's name, or no parameters when no `<` follows it. Any declaration
    /// that takes type parameters reads them here. A trailing comma is accepted, an empty list and `_`
    /// are not: `_` asks inference for a type, which a declared parameter cannot be.
    fn parse_type_params(&mut self) -> PResult<Vec<TypeParam>> {
        if self.peek().kind != TokenKind::Lt {
            return Ok(Vec::new());
        }
        self.bump();
        let mut params = Vec::new();
        loop {
            let tok = self.expect(TokenKind::Ident, "a type parameter name")?;
            let name = self.text(tok.span);
            if name == "_" {
                return Err(Diagnostic::error(tok.span, "`_` cannot name a type parameter"));
            }
            params.push(TypeParam { name, span: tok.span });
            if self.peek().kind != TokenKind::Comma {
                break;
            }
            self.bump();
            if matches!(self.peek().kind, TokenKind::Gt | TokenKind::Ge) {
                break;
            }
        }
        self.closing_angle()?;
        Ok(params)
    }

    /// One type: `Name`, `Name<A, ...>`, `_`, `(T)` (grouping), `(A, B, ...)` or `fn(A, ...) -> R`.
    ///
    /// A recursion choke point like `parse_braced_block`, sharing `self.depth`/`MAX_PARSE_DEPTH` with it,
    /// so a type nested in a type nested in a closure all counts against one limit. A function type's
    /// result is a whole type, so it runs to whatever cannot continue one: `,` `)` `>` `|` `=` `{`.
    fn parse_type(&mut self) -> PResult<TypeExpr> {
        self.descend();
        if self.depth > self.depth_limit {
            self.depth -= 1;
            return Err(Diagnostic::error(self.peek().span, "type nested too deeply"));
        }
        let r = self.parse_type_inner();
        self.depth -= 1;
        r
    }

    fn parse_type_inner(&mut self) -> PResult<TypeExpr> {
        let t = self.peek();
        match t.kind {
            TokenKind::Ident => {
                self.bump();
                let name = self.text(t.span);
                if name == "_" {
                    return Ok(TypeExpr { kind: TypeExprKind::Infer, span: t.span });
                }
                let mut span = t.span;
                let mut args = Vec::new();
                if self.peek().kind == TokenKind::Lt {
                    self.bump();
                    args = self.parse_type_list(TokenKind::Gt)?;
                    if args.is_empty() {
                        return Err(Diagnostic::error(self.peek().span, "expected a type"));
                    }
                    span = span.merge(self.closing_angle()?.span);
                }
                Ok(TypeExpr { kind: TypeExprKind::Named { name, name_span: t.span, args }, span })
            }
            TokenKind::LParen => {
                self.bump();
                if self.peek().kind == TokenKind::RParen {
                    let span = t.span.merge(self.peek().span);
                    return Err(Diagnostic::error(span, "`()` is not a type: a tuple type needs two or more parts"));
                }
                let mut parts = vec![self.parse_type()?];
                if self.peek().kind == TokenKind::Comma {
                    let comma = self.bump();
                    if self.peek().kind == TokenKind::RParen {
                        return Err(Diagnostic::error(comma.span, "a tuple type needs two or more parts"));
                    }
                    parts.extend(self.parse_type_list(TokenKind::RParen)?);
                }
                let close = self.expect(TokenKind::RParen, "`)`")?;
                if parts.len() == 1 {
                    // `(T)` is grouping: the type itself, its span unwidened, as `(e)` is for an expression.
                    return Ok(parts.remove(0));
                }
                if parts.len() > MAX_TUPLE_PARTS {
                    let msg = format!("a tuple type has at most {MAX_TUPLE_PARTS} parts");
                    return Err(Diagnostic::error(parts[MAX_TUPLE_PARTS].span, msg));
                }
                Ok(TypeExpr { kind: TypeExprKind::Tuple(parts), span: t.span.merge(close.span) })
            }
            TokenKind::Fn => {
                self.bump();
                self.expect(TokenKind::LParen, "`(`")?;
                let params = self.parse_type_list(TokenKind::RParen)?;
                self.expect(TokenKind::RParen, "`)`")?;
                // No writable unit type means no function type without a result.
                self.expect(TokenKind::Arrow, "`->` and the function type's result")?;
                let ret = self.parse_type()?;
                let span = t.span.merge(ret.span);
                Ok(TypeExpr { kind: TypeExprKind::Fun { params, ret: Box::new(ret) }, span })
            }
            _ => Err(Diagnostic::error(t.span, "expected a type")),
        }
    }

    /// Types separated by commas, a trailing comma allowed, up to (not including) `close`. A `>=` ends
    /// a list closed by `>`, since `closing_angle` splits it.
    fn parse_type_list(&mut self, close: TokenKind) -> PResult<Vec<TypeExpr>> {
        let at_close = |k: TokenKind| k == close || (close == TokenKind::Gt && k == TokenKind::Ge);
        let mut types = Vec::new();
        while !at_close(self.peek().kind) {
            types.push(self.parse_type()?);
            if self.peek().kind == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        Ok(types)
    }

    /// The `>` that closes a type argument or type parameter list. The lexer takes `>=` as one token,
    /// so in `let xs: List<Nat>= []` the `>` closing the arguments and the `=` of the `let` arrive
    /// together: take the `>` here and leave the `=` as an `Assign`, as `closing_pipe` splits `||`.
    fn closing_angle(&mut self) -> PResult<Token> {
        let t = self.peek();
        if t.kind != TokenKind::Ge {
            return self.expect(TokenKind::Gt, "`>`");
        }
        let mid = t.span.start + 1;
        self.tokens[self.pos] = Token { kind: TokenKind::Assign, span: Span::new(mid, t.span.end) };
        Ok(Token { kind: TokenKind::Gt, span: Span::new(t.span.start, mid) })
    }

    /// The rest of an `if` after its keyword `kw`: condition, then-block, and an optional `else`,
    /// followed by a braced block or, for `else if`, the next `if` of the chain. A chain that ends
    /// without `else` is open: see `open_if_end`.
    fn parse_if_rest(&mut self, kw: Token) -> PResult<Expr> {
        if self.peek().kind == TokenKind::Let {
            return self.with_let_condition_depth(kw, Self::parse_if_let_rest);
        }
        let cond = self.parse_head()?;
        let then_blk = self.parse_braced_block()?;
        if self.peek().kind != TokenKind::Else {
            self.open_if_end = self.pos;
            let span = kw.span.merge(then_blk.span);
            return Ok(Expr::If { cond: Box::new(cond), then_blk, else_blk: None, else_if: false, span });
        }
        self.bump();
        let (else_blk, else_if) = if self.peek().kind == TokenKind::If {
            let nested = self.parse_else_if()?;
            let span = nested.span();
            (Block { stmts: Vec::new(), tail: Some(Box::new(nested)), span }, true)
        } else {
            (self.parse_braced_block()?, false)
        };
        let span = kw.span.merge(else_blk.span);
        Ok(Expr::If { cond: Box::new(cond), then_blk, else_blk: Some(else_blk), else_if, span })
    }

    /// The rest of an `if let p = e { A }` after its keyword `kw`, at `let`, as a two-arm `match`:
    /// `p => { A }`, then a `_` arm whose body is what follows: the `else` block, the next link of an
    /// `else if` chain, or, when the chain ends here, an empty block at `if`. An open chain ends at its
    /// `}` as an open `if` does.
    fn parse_if_let_rest(&mut self, kw: Token) -> PResult<Expr> {
        let (pattern, scrutinee) = self.parse_let_head()?;
        let open = self.peek().span;
        let then_blk = self.parse_braced_block()?;
        let then_span = open.merge(then_blk.span);
        let found = MatchArm {
            span: pattern.span.merge(then_span),
            pattern,
            guard: None,
            body: Expr::Block { block: Box::new(then_blk), span: then_span },
        };
        let (fallback, at, otherwise) = if self.peek().kind == TokenKind::Else {
            let else_tok = self.bump();
            if self.peek().kind == TokenKind::If {
                (IfLetElse::If, else_tok.span, self.parse_else_if()?)
            } else {
                let open = self.peek().span;
                let block = self.parse_braced_block()?;
                let span = open.merge(block.span);
                (IfLetElse::Block, else_tok.span, Expr::Block { block: Box::new(block), span })
            }
        } else {
            self.open_if_end = self.pos;
            let empty = Block { stmts: Vec::new(), tail: None, span: kw.span };
            (IfLetElse::None, kw.span, Expr::Block { block: Box::new(empty), span: kw.span })
        };
        let span = kw.span.merge(then_span).merge(otherwise.span());
        let miss = MatchArm {
            pattern: Pattern { kind: PatternKind::Wildcard, span: at },
            guard: None,
            span: at.merge(otherwise.span()),
            body: otherwise,
        };
        Ok(Expr::Match {
            scrutinee: Box::new(scrutinee),
            arms: vec![found, miss],
            form: MatchForm::IfLet(fallback),
            span,
        })
    }

    /// One `else if` link. Links recurse here without passing through `parse_braced_block` or
    /// `parse_binary`, so each counts against `MAX_PARSE_DEPTH` itself: the printer and typeck recurse
    /// on nested `if`s bounded only by that limit, and `redextape fmt` reaches the printer without
    /// typeck's guard.
    fn parse_else_if(&mut self) -> PResult<Expr> {
        self.descend();
        if self.depth > self.depth_limit {
            self.depth -= 1;
            return Err(Diagnostic::error(self.peek().span, "expression nested too deeply"));
        }
        let r = self.expect(TokenKind::If, "`if`").and_then(|kw| self.parse_if_rest(kw));
        self.depth -= 1;
        r
    }

    /// The rest of a `match` after its keyword `kw`: the scrutinee, then one or more arms in braces.
    ///
    /// An arm is `pattern [if guard] => body`, and a comma ends it. The comma may be left out after
    /// the last arm, and after a body that is a block, an `if` or a `match`, which end at their own
    /// `}`; no other body may run into the next arm's pattern.
    fn parse_match_rest(&mut self, kw: Token) -> PResult<Expr> {
        let scrutinee = self.parse_head()?;
        let open = self.expect(TokenKind::LBrace, "`{`")?;
        if self.peek().kind == TokenKind::RBrace {
            let close = self.bump();
            self.record(Diagnostic::error(open.span.merge(close.span), "a `match` needs at least one arm"));
            return Ok(Expr::Error { span: kw.span.merge(close.span) });
        }
        match self.allowing_struct(Self::parse_match_arms) {
            Ok(arms) => {
                let close = self.expect(TokenKind::RBrace, "`}`")?;
                Ok(Expr::Match {
                    scrutinee: Box::new(scrutinee),
                    arms,
                    form: MatchForm::Match,
                    span: kw.span.merge(close.span),
                })
            }
            Err(d) => {
                // Recover through the match's own brace as one expression. Propagating the error
                // after consuming that boundary would send the enclosing statement past its next item.
                let Some(close) = self.skip_past_close_brace() else { return Err(d) };
                self.record(d);
                Ok(Expr::Error { span: kw.span.merge(close) })
            }
        }
    }

    fn parse_match_arms(&mut self) -> PResult<Vec<MatchArm>> {
        let mut arms = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let pattern = self.parse_pattern().inspect_err(|_| self.skip_open_records())?;
            let guard = if self.peek().kind == TokenKind::If {
                self.bump();
                Some(self.parse_expr()?)
            } else {
                None
            };
            self.expect(TokenKind::FatArrow, "`=>`")?;
            let body = self.parse_expr()?;
            let span = pattern.span.merge(body.span());
            let braced = !body.is_question()
                && matches!(
                    body,
                    Expr::Block { .. } | Expr::If { .. } | Expr::Match { .. } | Expr::Loop { .. } | Expr::Error { .. }
                );
            arms.push(MatchArm { pattern, guard, body, span });
            if self.peek().kind == TokenKind::Comma {
                self.bump();
            } else if self.peek().kind != TokenKind::RBrace && !braced {
                return Err(Diagnostic::error(self.peek().span, "expected `,` or `}` after a `match` arm"));
            }
        }
        Ok(arms)
    }

    /// Consume tokens through the `}` that closes the brace we are inside, nested braces skipped whole.
    fn skip_past_close_brace(&mut self) -> Option<Span> {
        let mut depth = 0usize;
        loop {
            let token = self.bump();
            match token.kind {
                TokenKind::Eof => return None,
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace if depth == 0 => return Some(token.span),
                TokenKind::RBrace => depth -= 1,
                _ => {}
            }
        }
    }

    /// Past the `}` of each struct pattern a refused pattern left open, or to the end of the file where one has none.
    /// So this is only for a refusal that is passed on: a caller that then went back to read on from the pattern would
    /// come here from the next one too, and take time that grows with the square of the file's length.
    fn skip_open_records(&mut self) {
        for _ in 0..std::mem::take(&mut self.record_braces) {
            self.skip_past_close_brace();
        }
    }

    /// One pattern: alternatives separated by `|`, each a pattern atom after any number of `name @`.
    /// Open tuples, groups and lists use explicit frames, and names waiting for their pattern a list, so
    /// descending into any part costs the same native stack space. Each nested part and each `name @`
    /// still counts toward the shared depth limit for recursive AST consumers.
    fn parse_pattern(&mut self) -> PResult<Pattern> {
        self.parse_pattern_with(true)
    }

    /// One pattern whose top level takes no `|`, for a parameter, a `for` head or a `let`: there a `|`
    /// closes a closure's parameters, and an or-pattern could not be irrefutable anyway. A `|` inside
    /// brackets still separates alternatives.
    fn parse_pattern_no_top_or(&mut self) -> PResult<Pattern> {
        self.parse_pattern_with(false)
    }

    fn parse_pattern_with(&mut self, top_or: bool) -> PResult<Pattern> {
        let mut frames: Vec<PatternFrame> = Vec::new();
        let mut alternatives = Vec::new();
        // Each `name @` whose pattern is not read yet, with how many frames were open at it.
        let mut names: Vec<(Token, usize)> = Vec::new();
        'atom: loop {
            let open = frames.len();
            let mut atom = if let Some(frame) = frames.last_mut()
                && frame.open.kind == TokenKind::LBracket
                // Only where an item starts: past a `|` or an `@`, one is being read already.
                && matches!(self.tokens[self.pos - 1].kind, TokenKind::LBracket | TokenKind::Comma)
                && let Some(list) = self.try_finish_list_pattern(frame)?
            {
                // A list's rest or closing bracket is not itself a nested item.
                alternatives = std::mem::take(&mut frame.outer_alternatives);
                frames.pop();
                list
            } else {
                let token = self.peek();
                let levels = open + names.len();
                if self.depth as usize + levels >= self.depth_limit as usize {
                    return Err(Diagnostic::error(token.span, "pattern nested too deeply"));
                }
                self.reach(self.depth + u32::try_from(levels + 1).unwrap_or(u32::MAX));
                if self.at_names_a_pattern() {
                    if let Some(name) = self.parse_pattern_name() {
                        names.push((name, open));
                    }
                    continue 'atom;
                }
                if token.kind == TokenKind::LParen && self.tokens[self.pos + 1].kind == TokenKind::RParen {
                    let close = self.tokens[self.pos + 1].span;
                    return Err(Diagnostic::error(token.span.merge(close), UNIT_IS_NO_PATTERN));
                }
                if matches!(token.kind, TokenKind::LParen | TokenKind::LBracket) {
                    frames.push(PatternFrame::new(self.bump(), std::mem::take(&mut alternatives)));
                    continue 'atom;
                }
                if token.kind == TokenKind::Ident && self.tokens[self.pos + 1].kind == TokenKind::LBrace {
                    let name = self.bump();
                    self.record_braces += 1;
                    let mut frame = PatternFrame::new(self.bump(), Vec::new());
                    frame.record = Some(Box::new(RecordFrame {
                        name: self.text(name.span),
                        name_span: name.span,
                        fields: Vec::new(),
                        pending: None,
                    }));
                    if let Some(closed) = self.record_pattern_fields(&mut frame)? {
                        closed
                    } else {
                        frame.outer_alternatives = std::mem::take(&mut alternatives);
                        frames.push(frame);
                        continue 'atom;
                    }
                } else if token.kind == TokenKind::Ident && self.tokens[self.pos + 1].kind == TokenKind::ColonColon {
                    let path = self.parse_variant_path()?;
                    if self.peek().kind == TokenKind::LParen {
                        let open = self.bump();
                        if self.peek().kind == TokenKind::RParen {
                            let close = self.peek().span;
                            let msg = "a variant with no fields is written without parentheses";
                            return Err(Diagnostic::error(open.span.merge(close), msg));
                        }
                        let mut frame = PatternFrame::new(open, std::mem::take(&mut alternatives));
                        frame.variant = Some(Box::new(path));
                        frames.push(frame);
                        continue 'atom;
                    }
                    let span = path.ty_span.merge(path.variant_span);
                    let VariantPath { ty, ty_span, variant, variant_span } = path;
                    Pattern { kind: PatternKind::Variant { ty, ty_span, variant, variant_span, fields: None }, span }
                } else {
                    self.parse_pattern_leaf(token, &frames, !alternatives.is_empty())?
                }
            };
            loop {
                self.refuse_range_from(&atom)?;
                // `@` binds tighter than `|`, so its pattern ends here, before a `|` is looked for.
                while let Some((name, _)) = names.pop_if(|&mut (_, at)| at == frames.len()) {
                    atom = self.name_pattern(name, atom);
                }
                if self.peek().kind == TokenKind::Pipe && (top_or || !frames.is_empty()) {
                    self.bump();
                    alternatives.push(atom);
                    continue 'atom;
                }
                let part = if let Some(first) = alternatives.first() {
                    let span = first.span.merge(atom.span);
                    alternatives.push(atom);
                    Pattern { kind: PatternKind::Or(std::mem::take(&mut alternatives)), span }
                } else {
                    atom
                };
                let Some(frame) = frames.last_mut() else { return Ok(part) };
                let Some(closed) = self.finish_pattern_part(frame, part)? else { continue 'atom };
                alternatives = std::mem::take(&mut frame.outer_alternatives);
                frames.pop();
                atom = closed;
            }
        }
    }

    /// `Type::Variant` in a pattern, read as an expression's path is, with the same refusals.
    fn parse_variant_path(&mut self) -> PResult<VariantPath> {
        let ty = self.bump();
        let Expr::Qualified { ty, ty_span, variant, variant_span, .. } = &mut self.parse_path(ty)? else {
            unreachable!("`parse_path` reads only a path")
        };
        let (ty, variant) = (std::mem::take(ty), std::mem::take(variant));
        Ok(VariantPath { ty, ty_span: *ty_span, variant, variant_span: *variant_span })
    }

    /// Whether a `name @` stands here.
    fn at_names_a_pattern(&self) -> bool {
        self.peek().kind == TokenKind::Ident && self.tokens[self.pos + 1].kind == TokenKind::At
    }

    /// Read a `name @`, and answer the name. `_ @` is refused and names nothing; its pattern is read on.
    fn parse_pattern_name(&mut self) -> Option<Token> {
        let name = self.bump();
        let at = self.bump();
        if self.text(name.span) != "_" {
            return Some(name);
        }
        let msg = "`_` binds nothing: write the pattern without `_ @`";
        self.record(Diagnostic::error(name.span.merge(at.span), msg));
        None
    }

    /// `name @ pattern`, `pattern` just read: its span ends where the reading did, past any `)` that
    /// grouped `pattern`.
    fn name_pattern(&self, name: Token, pattern: Pattern) -> Pattern {
        let span = name.span.merge(self.tokens[self.pos - 1].span);
        let kind = PatternKind::As { pattern: Box::new(pattern), name: self.text(name.span), name_span: name.span };
        Pattern { kind, span }
    }

    /// Refuse a `..` or `..=` after a whole pattern: `parse_pattern_leaf` read past it where that pattern
    /// can start a range. A `..` no pattern follows is left to the enclosing construct, as `[a ..]` is.
    fn refuse_range_from(&self, start: &Pattern) -> PResult<()> {
        let t = self.peek();
        let next = self.tokens.get(self.pos + 1).is_some_and(|next| starts_pattern(next.kind));
        if t.kind == TokenKind::DotDotEq || (t.kind == TokenKind::DotDot && next) {
            return Err(Diagnostic::error(start.span.merge(t.span), NOT_RANGE_ENDS));
        }
        Ok(())
    }

    /// A number, signed or not, or a character: a pattern of its own, or an end of a range. `None`, with
    /// nothing read, at any other token.
    fn parse_range_end(&mut self) -> PResult<Option<ReadEnd>> {
        let t = self.peek();
        let value = match t.kind {
            TokenKind::Nat(value) => value.map(RangeValue::Nat),
            TokenKind::Char(value) => Some(RangeValue::Char(value)),
            TokenKind::Minus => {
                self.bump();
                let num = self.peek();
                let TokenKind::Nat(v) = num.kind else {
                    return Err(Diagnostic::error(num.span, "expected an integer literal after `-`"));
                };
                self.bump();
                let span = t.span.merge(num.span);
                if v.is_some_and(|v| v > i64::MIN.unsigned_abs()) {
                    let digits = self.text(num.span);
                    return Err(Diagnostic::error(
                        span,
                        format!("integer literal `-{digits}` is out of range for `Int`"),
                    ));
                }
                return Ok(Some((v.map(|v| RangeValue::Int(v.cast_signed().wrapping_neg())), span)));
            }
            _ => return Ok(None),
        };
        self.bump();
        Ok(Some((value, t.span)))
    }

    /// The rest of a range pattern after its start, at the `..` or `..=`. An empty one is recorded here,
    /// since typeck reads no pattern of a dead arm; the pattern was read whole, so parsing goes on.
    fn parse_range_rest(&mut self, (low, low_span): ReadEnd) -> PResult<Pattern> {
        let op = self.bump();
        let next = self.peek();
        if next.kind == TokenKind::Label {
            self.refuse_label_as_character();
            return Ok(Pattern { kind: PatternKind::Wildcard, span: low_span.merge(next.span) });
        }
        let Some((high, high_span)) = self.parse_range_end()? else {
            return Err(if starts_pattern(next.kind) {
                Diagnostic::error(low_span.merge(next.span), NOT_RANGE_ENDS)
            } else {
                Diagnostic::error(low_span.merge(op.span), RANGE_NEEDS_BOTH_ENDS)
            });
        };
        let span = low_span.merge(high_span);
        let is_char = |end| matches!(end, Some(RangeValue::Char(_)));
        if is_char(low) != is_char(high) {
            return Err(Diagnostic::error(span, NOT_RANGE_ENDS));
        }
        let (Some(low), Some(high)) = (low, high) else { return Ok(Pattern { kind: PatternKind::Wildcard, span }) };
        let (start, end) = (RangeEnd { value: low, span: low_span }, RangeEnd { value: high, span: high_span });
        let inclusive = op.kind == TokenKind::DotDotEq;
        let pattern = Pattern { kind: PatternKind::Range { start, end, inclusive }, span };
        if start.position() + i128::from(!inclusive) > end.position() {
            let range = crate::printer::pattern_text(&pattern);
            self.record(Diagnostic::error(span, format!("the range `{range}` is empty")));
        }
        Ok(pattern)
    }

    /// Why a `..` that is not a list pattern's whole last item is refused, inside `frames` and before `after`. In a
    /// list, a `(` that only groups or a `|` came before it. `alternative` is whether a `|` stands before it in its own
    /// brackets; one before or after a group it is alone in counts too.
    fn misplaced_rest(&mut self, frames: &[PatternFrame], alternative: bool, after: usize) -> &'static str {
        let may_group =
            |f: &&PatternFrame| f.open.kind == TokenKind::LParen && f.variant.is_none() && f.parts.is_empty();
        let groups = frames.iter().rev().take_while(may_group).count();
        let in_list = frames.iter().rev().nth(groups).is_some_and(|f| f.open.kind == TokenKind::LBracket);
        let ahead = &self.tokens[after..];
        let closed = ahead.iter().take(groups).take_while(|t| t.kind == TokenKind::RParen).count();
        let before_bar = ahead.get(closed).is_some_and(|t| t.kind == TokenKind::Pipe);
        let after_bar = alternative || frames.iter().rev().take(groups).any(|f| !f.outer_alternatives.is_empty());
        if !in_list || !self.only_group(groups, after) {
            "`..` stands for the rest of a list, in a list pattern only"
        } else if before_bar || after_bar {
            REST_IS_NO_ALTERNATIVE
        } else {
            "the rest of a list takes no parentheses"
        }
    }

    /// Whether the innermost `groups` open `(` all only group, with what is at `at` still to come in them: none has a
    /// `,` of its own, which would make it a tuple. One the pattern ends without closing is no tuple yet.
    fn only_group(&mut self, mut groups: usize, mut at: usize) -> bool {
        while groups > 0 {
            match self.tokens[at].kind {
                TokenKind::RParen => (groups, at) = (groups - 1, at + 1),
                TokenKind::Comma => return false,
                _ => match self.past_part(at) {
                    Some(next) => at = next,
                    None => break,
                },
            }
        }
        true
    }

    /// The pattern of one token at `t`, or a range. `frames` are the brackets open around it, and
    /// `alternative` is whether a `|` stands before it.
    fn parse_pattern_leaf(&mut self, t: Token, frames: &[PatternFrame], alternative: bool) -> PResult<Pattern> {
        if let Some((value, span)) = self.parse_range_end()? {
            if matches!(self.peek().kind, TokenKind::DotDot | TokenKind::DotDotEq) {
                return self.parse_range_rest((value, span));
            }
            let kind = match value {
                Some(RangeValue::Nat(value)) => PatternKind::Nat(value),
                Some(RangeValue::Int(value)) => PatternKind::Int(value),
                Some(RangeValue::Char(value)) => PatternKind::Char(value),
                None => PatternKind::Wildcard,
            };
            return Ok(Pattern { kind, span });
        }
        let kind = match t.kind {
            TokenKind::Ident => {
                if self.tokens[self.pos + 1].kind == TokenKind::LParen {
                    return Err(Diagnostic::error(t.span, "a variant pattern names its type, as `Option::Some(…)`"));
                }
                self.bump();
                let name = self.text(t.span);
                if name == "_" { PatternKind::Wildcard } else { PatternKind::Binding(name) }
            }
            TokenKind::True | TokenKind::False => {
                self.bump();
                PatternKind::Bool(t.kind == TokenKind::True)
            }
            // The pattern stands as a `_`, so the rest is still read, a range's other end with it.
            TokenKind::Label => {
                self.refuse_label_as_character();
                if matches!(self.peek().kind, TokenKind::DotDot | TokenKind::DotDotEq) {
                    self.bump();
                    if self.peek().kind == TokenKind::Label {
                        self.refuse_label_as_character();
                    } else {
                        self.parse_range_end()?;
                    }
                }
                PatternKind::Wildcard
            }
            TokenKind::Str => {
                self.bump();
                PatternKind::Str(crate::escape::scan(self.src, t.span.start).chars)
            }
            TokenKind::DotDotEq => return Err(Diagnostic::error(t.span, RANGE_NEEDS_BOTH_ENDS)),
            TokenKind::DotDot if starts_literal(self.tokens[self.pos + 1].kind) => {
                return Err(Diagnostic::error(t.span, RANGE_NEEDS_BOTH_ENDS));
            }
            TokenKind::DotDot => {
                let message = self.misplaced_rest(frames, alternative, self.pos + 1);
                return Err(Diagnostic::error(t.span, message));
            }
            TokenKind::Mut => return Err(Diagnostic::error(t.span, NO_MUT_IN_A_PATTERN)),
            _ => return Err(Diagnostic::error(t.span, "expected a pattern")),
        };
        Ok(Pattern { kind, span: t.span.merge(self.tokens[self.pos - 1].span) })
    }

    /// Finish one part of a tuple, group, list, variant or struct pattern; `None` means another part
    /// follows.
    fn finish_pattern_part(&mut self, frame: &mut PatternFrame, part: Pattern) -> PResult<Option<Pattern>> {
        if let Some(record) = frame.record.as_mut() {
            let Some((name, name_span)) = record.pending.take() else {
                unreachable!("a struct pattern's frame waits only on a field's pattern")
            };
            record.fields.push(FieldPat { name, name_span, pattern: part, shorthand: false });
            match self.peek().kind {
                TokenKind::Comma => {
                    self.bump();
                }
                TokenKind::RBrace => {}
                _ => return Err(Diagnostic::error(self.peek().span, "expected `,` or `}`")),
            }
            return self.record_pattern_fields(frame);
        }
        if frame.variant.is_some() {
            let max_fields = crate::pattern::MAX_VARIANT_PATTERN_FIELDS;
            if frame.parts.len() == max_fields {
                let msg = format!("a variant pattern has at most {max_fields} fields");
                return Err(Diagnostic::error(part.span, msg));
            }
            frame.parts.push(part);
            if self.peek().kind == TokenKind::Comma {
                self.bump();
                if self.peek().kind != TokenKind::RParen {
                    return Ok(None);
                }
            }
            return self.close_pattern(frame, None).map(Some);
        }
        let tuple = frame.open.kind == TokenKind::LParen;
        let first = frame.parts.is_empty();
        if tuple && first && self.peek().kind != TokenKind::Comma {
            // Grouping leaves the enclosed pattern's span unwidened.
            self.expect(TokenKind::RParen, "`)`")?;
            return Ok(Some(part));
        }
        if tuple && frame.parts.len() == MAX_TUPLE_PARTS {
            let msg = format!("a tuple pattern has at most {MAX_TUPLE_PARTS} parts");
            return Err(Diagnostic::error(part.span, msg));
        }
        frame.parts.push(part);
        if self.peek().kind == TokenKind::Comma {
            let comma = self.bump();
            if !tuple || self.peek().kind != TokenKind::RParen {
                return Ok(None);
            }
            if first {
                return Err(Diagnostic::error(comma.span, "a tuple pattern needs two or more parts"));
            }
        }
        self.close_pattern(frame, None).map(Some)
    }

    /// Read a struct pattern's fields from here: shorthand fields, a final `..` and the closing `}`.
    /// Answers the closed pattern, or `None` at a field `name:` whose pattern is read next, with that
    /// field left pending in the frame.
    fn record_pattern_fields(&mut self, frame: &mut PatternFrame) -> PResult<Option<Pattern>> {
        let Some(record) = frame.record.as_mut() else { unreachable!("called for a struct pattern only") };
        let mut rest = None;
        loop {
            let t = self.peek();
            match t.kind {
                TokenKind::RBrace => break,
                TokenKind::DotDot => {
                    self.bump();
                    rest = Some(t.span);
                    if self.peek().kind == TokenKind::Comma {
                        let comma = self.peek().span;
                        return Err(Diagnostic::error(comma, "`..` must be the last item in a struct pattern"));
                    }
                    break;
                }
                TokenKind::Ident if self.text(t.span) != "_" => {
                    if record.fields.len() == MAX_TUPLE_PARTS {
                        let msg = format!("a struct pattern has at most {MAX_TUPLE_PARTS} fields");
                        return Err(Diagnostic::error(t.span, msg));
                    }
                    self.bump();
                    let name = self.text(t.span);
                    if self.peek().kind == TokenKind::Colon {
                        self.bump();
                        record.pending = Some((name, t.span));
                        return Ok(None);
                    }
                    let pattern = Pattern { kind: PatternKind::Binding(name.clone()), span: t.span };
                    record.fields.push(FieldPat { name, name_span: t.span, pattern, shorthand: true });
                    match self.peek().kind {
                        TokenKind::Comma => {
                            self.bump();
                        }
                        TokenKind::RBrace => break,
                        _ => return Err(Diagnostic::error(self.peek().span, "expected `,` or `}`")),
                    }
                }
                TokenKind::Mut => return Err(Diagnostic::error(t.span, NO_MUT_IN_A_PATTERN)),
                _ => return Err(Diagnostic::error(t.span, "expected a field name")),
            }
        }
        let close = self.expect(TokenKind::RBrace, "`}`")?;
        self.record_braces -= 1;
        let Some(record) = frame.record.take() else { unreachable!("checked above") };
        let RecordFrame { name, name_span, fields, .. } = *record;
        let kind = PatternKind::Record { name, name_span, fields, rest };
        Ok(Some(Pattern { kind, span: name_span.merge(close.span) }))
    }

    fn try_finish_list_pattern(&mut self, frame: &mut PatternFrame) -> PResult<Option<Pattern>> {
        let tail = self.parse_list_rest()?;
        if tail.is_none() && self.peek().kind != TokenKind::RBracket {
            return Ok(None);
        }
        self.close_pattern(frame, tail).map(Some)
    }

    fn close_pattern(&mut self, frame: &mut PatternFrame, tail: Option<ListRest>) -> PResult<Pattern> {
        if let Some(path) = frame.variant.take() {
            let close = self.expect(TokenKind::RParen, "`,` or `)`")?;
            let VariantPath { ty, ty_span, variant, variant_span } = *path;
            let fields = Some(std::mem::take(&mut frame.parts));
            let kind = PatternKind::Variant { ty, ty_span, variant, variant_span, fields };
            return Ok(Pattern { kind, span: ty_span.merge(close.span) });
        }
        let (close, kind) = if frame.open.kind == TokenKind::LParen {
            (self.expect(TokenKind::RParen, "`)`")?, PatternKind::Tuple(std::mem::take(&mut frame.parts)))
        } else {
            (
                self.expect(TokenKind::RBracket, "`]`")?,
                PatternKind::List { items: std::mem::take(&mut frame.parts), tail },
            )
        };
        Ok(Pattern { kind, span: frame.open.span.merge(close.span) })
    }

    /// A list pattern's rest, `..` or `name @ ..`, and the comma that may follow it, where an item starts.
    /// `None`, with nothing read, where the item is another: a `name @` before any other pattern, or a `..` a
    /// literal follows, a range with one end. Every `name @` before the `..` is read here, so that what is
    /// wrong with them is one error.
    fn parse_list_rest(&mut self) -> PResult<Option<ListRest>> {
        let first = self.pos;
        let mut at = first;
        while self.tokens[at].kind == TokenKind::Ident && self.tokens[at + 1].kind == TokenKind::At {
            at += 2;
        }
        let dots = self.tokens[at];
        if dots.kind != TokenKind::DotDot || starts_literal(self.tokens[at + 1].kind) {
            return Ok(None);
        }
        self.pos = at + 1;
        let (blanks, names): (Vec<usize>, Vec<usize>) =
            (first..at).step_by(2).partition(|&i| self.text(self.tokens[i].span) == "_");
        if names.len() > 1 {
            return Err(Diagnostic::error(dots.span, "the rest of a list takes one name, as `rest @ ..`"));
        }
        let binding =
            names.first().map(|&i| self.tokens[i].span).map(|span| RestBinding { name: self.text(span), span });
        if let Some(&i) = blanks.first() {
            let name = binding.as_ref().map_or_else(String::new, |b| format!("{} @ ", b.name));
            let span = self.tokens[i].span.merge(self.tokens[i + 1].span);
            self.record(Diagnostic::error(span, format!("`_` binds nothing: write `{name}..`")));
        }
        let rest = ListRest { binding, span: self.tokens[first].span.merge(dots.span) };
        if self.peek().kind == TokenKind::Pipe {
            return Err(Diagnostic::error(dots.span, REST_IS_NO_ALTERNATIVE));
        }
        if self.peek().kind == TokenKind::Comma {
            self.bump();
        }
        if self.peek().kind != TokenKind::RBracket {
            return Err(Diagnostic::error(rest.span, "`..` must come last in a list pattern"));
        }
        Ok(Some(rest))
    }
}

/// A loop's span: from its label when it has one, else from its keyword, to `end`.
fn loop_span(label: Option<&Label>, kw: Token, end: Span) -> Span {
    label.map_or(kw.span, |l| l.span).merge(end)
}

/// True for a token that can start a pattern. A parameter or a `for` head that starts any other way
/// is refused as a missing name, before any pattern is read.
fn starts_pattern(kind: TokenKind) -> bool {
    starts_literal(kind) || matches!(kind, TokenKind::Ident | TokenKind::LParen | TokenKind::LBracket)
}

/// True for a token that can stand in a pattern, its closing brackets aside. A scan for a pattern's end stops at any
/// other, so that a bracket left open is not followed through the rest of the file.
fn stands_in_pattern(kind: TokenKind) -> bool {
    starts_pattern(kind)
        || matches!(
            kind,
            TokenKind::Mut
                | TokenKind::At
                | TokenKind::Pipe
                | TokenKind::ColonColon
                | TokenKind::DotDot
                | TokenKind::DotDotEq
                | TokenKind::Comma
                | TokenKind::Colon
        )
}

/// True for a token that can start a literal pattern: after a `..`, it is the end of a range.
fn starts_literal(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Nat(_)
            | TokenKind::Minus
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Char(_)
            | TokenKind::Label
            | TokenKind::Str
    )
}

/// True for a token that would start the value a `break` or `continue` cannot take. `(` counts, as in
/// Rust's `break (1)`; an operator or `.` does not start a value, so `break + 1` reads as an operand.
fn starts_value(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Nat(_)
            | TokenKind::Ident
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Char(_)
            | TokenKind::Label
            | TokenKind::Str
            | TokenKind::LParen
            | TokenKind::LBracket
            | TokenKind::LBrace
            | TokenKind::If
            | TokenKind::Loop
            | TokenKind::Match
            | TokenKind::Panic
            | TokenKind::Pipe
            | TokenKind::Bang
            | TokenKind::Break
            | TokenKind::Continue
            | TokenKind::Return
    )
}

/// One turn of the `while let` at `kw`, whose body's `{` is at `open`: see `parse_while_let`.
fn while_let_turn(kw: Token, pattern: Pattern, scrutinee: Expr, open: Span, body: Block) -> Block {
    let body_span = open.merge(body.span);
    let span = kw.span.merge(body.span);
    let found = MatchArm {
        span: pattern.span.merge(body_span),
        pattern,
        guard: None,
        body: Expr::Block { block: Box::new(body), span: body_span },
    };
    let miss = MatchArm {
        pattern: Pattern { kind: PatternKind::Wildcard, span: kw.span },
        guard: None,
        body: Expr::Break { label: None, value: None, span: kw.span },
        span: kw.span,
    };
    let turn = Expr::Match { scrutinee: Box::new(scrutinee), arms: vec![found, miss], form: MatchForm::WhileLet, span };
    Block { stmts: Vec::new(), tail: Some(Box::new(turn)), span }
}

/// `operand?`, its `?` at `mark`, as the match it means: see `MatchForm::Question`. No source can
/// write a `$`, so `$v` hides no name of the program's.
#[inline(never)]
fn question(operand: Expr, mark: Span) -> Expr {
    let span = operand.span().merge(mark);
    let arm = |variant: &str, at: Span, field: Option<Pattern>, body: Expr| MatchArm {
        pattern: Pattern {
            kind: PatternKind::Variant {
                ty: OPTION.to_string(),
                ty_span: at,
                variant: variant.to_string(),
                variant_span: at,
                fields: field.map(|f| vec![f]),
            },
            span: at,
        },
        guard: None,
        body,
        span: at,
    };
    let value = "$v".to_string();
    let bound = Pattern { kind: PatternKind::Binding(value.clone()), span };
    let none = Expr::Qualified {
        ty: OPTION.to_string(),
        ty_span: mark,
        variant: "None".to_string(),
        variant_span: mark,
        span: mark,
    };
    let leave = Expr::Return { value: Some(Box::new(none)), span: mark };
    let arms = vec![arm("Some", span, Some(bound), Expr::Var { name: value, span }), arm("None", mark, None, leave)];
    Expr::Match { scrutinee: Box::new(operand), arms, form: MatchForm::Question(mark), span }
}

/// A fault's message: a string literal, and nothing computed, so that saying what went wrong costs
/// the program no steps.
fn message_of(arg: &Expr) -> PResult<Message> {
    match arg {
        Expr::Str { chars, span } => Ok(Message { text: chars.iter().map(|&(c, _)| c).collect(), span: *span }),
        other => Err(Diagnostic::error(other.span(), "a fault message is a string literal")),
    }
}

/// Infix operators and their binding powers (higher binds tighter), Rust's order: `||` below `&&`,
/// both below comparisons, comparisons below additive, additive below multiplicative, where `/` and
/// `%` bind as `*` does. All are left-associative.
fn infix_op(kind: TokenKind) -> Option<(BinOp, u8)> {
    Some(match kind {
        TokenKind::Eq => (BinOp::Eq, 3),
        TokenKind::Ne => (BinOp::Ne, 3),
        TokenKind::Lt => (BinOp::Lt, 3),
        TokenKind::Le => (BinOp::Le, 3),
        TokenKind::Gt => (BinOp::Gt, 3),
        TokenKind::Ge => (BinOp::Ge, 3),
        TokenKind::Plus => (BinOp::Add, 4),
        TokenKind::Minus => (BinOp::Sub, 4),
        TokenKind::Star => (BinOp::Mul, 5),
        TokenKind::Slash => (BinOp::Div, 5),
        TokenKind::Percent => (BinOp::Mod, 5),
        TokenKind::OrOr => (BinOp::Or, 1),
        TokenKind::AndAnd => (BinOp::And, 2),
        _ => return None,
    })
}

/// True for a token that closes a group, or the file: no statement starts there.
fn ends_group(kind: TokenKind) -> bool {
    matches!(kind, TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace | TokenKind::Eof)
}

/// Why `target = …` is refused, `target` being no bare variable or field path.
fn why_not_assigned(target: &Expr) -> &'static str {
    let braces = "put an assignment here in braces, as `{ x = 1; }`";
    let (mut root, mut inside, mut part) = (target, None, false);
    loop {
        match root {
            Expr::Return { value: Some(value), .. } => (root, inside) = (value, Some(braces)),
            // A `break` may have no value to take, and in braces the assignment would be one.
            Expr::Break { value: Some(value), .. } => {
                (root, inside) = (value, Some("put an assignment here before the `break`, as `{ x = 1; break; }`"));
            }
            Expr::Lambda { body, .. } => (root, inside) = (body, Some(braces)),
            Expr::Field { recv, .. } => root = recv,
            Expr::Project { recv, .. } => (root, part) = (recv, true),
            Expr::Var { .. } if part => return "a tuple part cannot be assigned",
            Expr::Var { .. } => return inside.unwrap_or("an assignment takes no parentheses around its target"),
            _ => return "only a variable or a field of one can be assigned",
        }
    }
}

/// Whether the token after a name makes the statement an assignment: `=` or a compound `op=`.
fn starts_assignment(kind: TokenKind) -> bool {
    kind == TokenKind::Assign || compound_op(kind).is_some()
}

/// The operator a compound `op=` token stores with, and `None` for every other token, `=` included.
fn compound_op(kind: TokenKind) -> Option<BinOp> {
    Some(match kind {
        TokenKind::PlusAssign => BinOp::Add,
        TokenKind::MinusAssign => BinOp::Sub,
        TokenKind::StarAssign => BinOp::Mul,
        TokenKind::SlashAssign => BinOp::Div,
        TokenKind::PercentAssign => BinOp::Mod,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(src: &str) -> Program {
        let (prog, diags) = parse(src);
        assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
        prog.expect("expected a program")
    }

    fn expr(src: &str) -> Expr {
        let prog = program(src);
        assert!(prog.block.stmts.is_empty(), "expected a single tail expression");
        *prog.block.tail.expect("expected a tail expression")
    }

    #[test]
    fn parse_full_returns_the_comments_beside_the_program() {
        let src = "// lead\nlet x = 1; // trail\nx";
        let (parsed, diags) = parse_full(src);
        assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
        let parsed = parsed.expect("a clean program parses");
        assert_eq!(parsed.src, src);
        let texts: Vec<&str> = parsed.comments.iter().map(|c| &src[c.span.start..c.span.end]).collect();
        assert_eq!(texts, vec!["// lead", "// trail"]);
        assert_eq!(parsed.program.block.stmts.len(), 1);
    }

    #[test]
    fn parse_full_yields_none_and_diagnostics_on_malformed_input() {
        let (parsed, diags) = parse_full("let x = ;");
        assert!(parsed.is_none(), "a program that does not parse yields no Parsed");
        assert!(!diags.is_empty(), "and says why");
    }

    #[test]
    fn parse_returns_the_program_and_its_diagnostics() {
        let (program, diags) = parse("let x = 1; x");
        assert!(diags.is_empty());
        assert!(program.is_some());
    }

    #[test]
    fn comments_are_sorted_by_start_offset() {
        let src = "// a\nlet x = 1; // b\n// c\nx";
        let (parsed, _) = parse_full(src);
        let parsed = parsed.expect("parses");
        assert!(
            parsed.comments.windows(2).all(|w| w[0].span.start < w[1].span.start),
            "the printer's cursor walks this list once, forwards"
        );
    }

    #[test]
    fn parses_additive_and_multiplicative_precedence() {
        // 1 + 2 * 3  ==  1 + (2 * 3)
        let e = expr("1 + 2 * 3");
        // Match by reference: `Expr` has a hand-written `Drop`, so its fields cannot be moved out by value.
        match &e {
            Expr::Binary { op: BinOp::Add, rhs, .. } => {
                assert!(matches!(&**rhs, Expr::Binary { op: BinOp::Mul, .. }));
            }
            other => panic!("expected top-level Add, got {other:?}"),
        }
    }

    #[test]
    fn additive_is_left_associative() {
        // 1 - 2 - 3  ==  (1 - 2) - 3
        match &expr("1 - 2 - 3") {
            Expr::Binary { op: BinOp::Sub, lhs, .. } => {
                assert!(matches!(&**lhs, Expr::Binary { op: BinOp::Sub, .. }));
            }
            other => panic!("expected left-nested Sub, got {other:?}"),
        }
    }

    #[test]
    fn parses_comparison_below_arithmetic() {
        // n > 0  parses the comparison at the top
        assert!(matches!(expr("n > 0"), Expr::Binary { op: BinOp::Gt, .. }));
    }

    #[test]
    fn parses_call_and_ufcs_chain() {
        // [3,1,2].map(add1).fold(0, add)
        let e = expr("[3, 1, 2].map(add1).fold(0, add)");
        // Match by reference: `Expr` has a hand-written `Drop`, so its fields cannot be moved out by value.
        match &e {
            Expr::Method { name, args, recv, .. } => {
                assert_eq!(name, "fold");
                assert_eq!(args.len(), 2);
                assert!(matches!(&**recv, Expr::Method { .. }));
            }
            other => panic!("expected outer .fold method, got {other:?}"),
        }
    }

    #[test]
    fn parses_closure_and_let() {
        // let add1 = |x| x + 1; add1
        let prog = program("let add1 = |x| x + 1; add1");
        assert_eq!(prog.block.stmts.len(), 1);
        assert!(matches!(&prog.block.stmts[0], Stmt::Let { name, mutable: false, .. } if name == "add1"));
    }

    #[test]
    fn parses_fn_while_and_assignment() {
        let src = "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(3)";
        let prog = program(src);
        assert!(
            matches!(&prog.block.stmts[0], Stmt::Fn { name, params, .. } if name == "count_down" && params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>() == vec!["n"])
        );
    }

    #[test]
    fn if_else_is_an_expression() {
        assert!(matches!(expr("if true { 1 } else { 2 }"), Expr::If { .. }));
    }

    #[test]
    fn reports_unclosed_paren_with_a_span() {
        let (prog, diags) = parse("(1 + 2");
        assert!(prog.is_none());
        assert_eq!(diags.len(), 1);
        assert!(diags[0].message.contains(')'), "message was: {}", diags[0].message);
    }

    #[test]
    fn deeply_nested_parens_is_a_diagnostic_not_a_stack_overflow() {
        // Nesting well above MAX_PARSE_DEPTH must yield a Diagnostic from the depth guard, never a
        // native parser stack overflow (an uncatchable process abort).
        let depth = (MAX_PARSE_DEPTH as usize) * 4;
        let src = format!("{}1{}", "(".repeat(depth), ")".repeat(depth));
        let (prog, diags) = parse(&src);
        assert!(prog.is_none());
        assert!(diags.iter().any(|d| d.message.contains("nested too deeply")), "diags: {diags:?}");
    }

    #[test]
    fn deeply_nested_fn_blocks_are_a_diagnostic_not_a_stack_overflow() {
        // Nested `fn` bodies recurse through parse_fn -> parse_braced_block without ever entering
        // parse_binary, so this exercises the block-nesting guard specifically.
        let n = 1000usize;
        let src = format!("{}0{}", "fn f() { ".repeat(n), " }".repeat(n));
        let (prog, diags) = parse(&src);
        assert!(prog.is_none());
        assert!(diags.iter().any(|d| d.message.contains("too deeply")), "diags: {diags:?}");
    }

    #[test]
    fn deeply_nested_while_blocks_are_a_diagnostic_not_a_stack_overflow() {
        let n = 1000usize;
        let src = format!("{}{}", "while true { ".repeat(n), "}".repeat(n));
        let (prog, diags) = parse(&src);
        assert!(prog.is_none());
        assert!(diags.iter().any(|d| d.message.contains("too deeply")), "diags: {diags:?}");
    }

    #[test]
    fn a_long_projection_chain_is_a_diagnostic_not_a_stack_overflow() {
        // Each projection is one more level of recursion in the printer, typeck and desugar, so it
        // costs a level here too.
        let src = format!("let t = 0; t{}", ".0".repeat(1000));
        let (prog, diags) = parse(&src);
        assert!(prog.is_none());
        assert!(diags.iter().any(|d| d.message == "projection chain nested too deeply"), "diags: {diags:?}");
        // Under the limit the chain parses, formats and typechecks, and the level is given back once the
        // chain ends, so a chain inside a list item does not count against the next item.
        let n = MAX_PARSE_DEPTH as usize - 10;
        let chain = format!("t{}", ".0".repeat(n));
        let src = format!("let t = 0; [{chain}, {chain}]");
        let (prog, diags) = parse(&src);
        assert!(diags.is_empty(), "{diags:?}");
        let formatted = crate::format(&src).expect("formats");
        assert_eq!(crate::format(&formatted).as_deref(), Ok(formatted.as_str()));
        assert!(!crate::typeck::typecheck(&prog.unwrap()).is_empty(), "a projection on a Nat is a type error");
    }

    /// A chain is charged from its receiver's height, and the reads after a call or method from its
    /// arguments', so chains nested under groups or arguments, `((t.0…).0…).0…`, add up rather than each
    /// fitting alone: every chain of the nest fits at its own level, the whole is a spine past twenty
    /// thousand reads, and it is refused at the second read of the chain around the innermost, which fills
    /// the limit. Two chains side by side each still get the whole budget.
    #[test]
    fn chains_under_parentheses_count_their_receivers_height() {
        for (program, read, message, shallow, value) in [
            (
                "fn f(t: (Nat, Nat)) -> Nat { BODY }\n0",
                ".0",
                "projection chain nested too deeply",
                "let a: Nat = 1; let t = (((a, 2), 3), 4); ((t.0).0).0",
                1,
            ),
            (
                "struct R { x: R }\nfn f(t: R) -> R { BODY }\n0",
                ".x",
                "field chain nested too deeply",
                "struct B { b: Nat } struct A { a: B } let v = A { a: B { b: 7 } }; (v.a).b",
                7,
            ),
        ] {
            let src = |body: &str| program.replace("BODY", body);
            let parses = |body: &str| parse(&src(body)).1.is_empty();
            // The most reads a chain of `body(k)` takes.
            let budget = |body: &dyn Fn(usize) -> String| {
                let (mut lo, mut hi) = (0, MAX_PARSE_DEPTH as usize);
                while lo < hi {
                    let mid = (lo + hi).div_ceil(2);
                    if parses(&body(mid)) { lo = mid } else { hi = mid - 1 }
                }
                lo
            };
            let chain = |k: usize| format!("t{}", read.repeat(k));
            let alone = budget(&|k| format!("[{}]", chain(k)));
            assert_eq!(budget(&|k| format!("[{}, {}]", chain(k), chain(k))), alone, "{read} side by side");
            // Under a group, a call's argument and a method's argument alike: `((t.0…).0…)`, `g(g(t.0…).0…)`
            // and `t.m(t.m(t.0…).0…)`.
            for open in ["(", "g(", "t.m("] {
                let at_level = |j: usize| budget(&|k| format!("{}{}{}", open.repeat(j), chain(k), ")".repeat(j)));
                let reads: Vec<usize> = (0..).map(at_level).take_while(|&b| b >= 3).map(|b| b - 1).collect();
                let n = reads.len() - 1;
                let mut body = format!("{}{}", open.repeat(n), chain(reads[n]));
                for k in reads[..n].iter().rev() {
                    body.push(')');
                    body.push_str(&read.repeat(*k));
                }
                let total: usize = reads.iter().sum();
                assert!(total > 20_000, "{read} under {open}: the nest is {total} reads");
                let nest = src(&body);
                let crossing = nest.find(&body).expect("the body") + body.find(')').expect("a closing parenthesis") + 4;
                assert_eq!(&nest[crossing..=crossing], &read[1..]);
                let (prog, diags) = parse(&nest);
                assert!(prog.is_none(), "{read} under {open}");
                let at: Vec<_> = diags.iter().filter(|d| d.message == message).map(|d| d.span.start).collect();
                assert_eq!(at, [crossing], "{read} under {open}: {diags:?}");
            }
            assert_eq!(crate::run(shallow).ok(), Some(crate::value::Value::Nat(value)), "{shallow}");
        }
    }

    /// A call's or method's arguments stand beside the chain, not on it: one deep argument fits as deep
    /// after two more calls of the same shape as alone, `t.m(D).m(D).m(D)` and `g(D)(D)(D)`.
    #[test]
    fn arguments_stand_beside_the_chain_they_are_given_to() {
        let parses = |body: &str| parse(&format!("fn f(t: (Nat, Nat)) -> Nat {{ {body} }}\n0")).1.is_empty();
        let deepest = |shape: &dyn Fn(&str) -> String| {
            let group = |k: usize| format!("{}t{}", "(".repeat(k), ")".repeat(k));
            (1..).take_while(|&k| parses(&shape(&group(k)))).last().expect("one group fits")
        };
        let method = deepest(&|d| format!("t.m({d})"));
        assert_eq!(deepest(&|d| format!("t.m({d}).m({d}).m({d})")), method);
        let call = deepest(&|d| format!("g({d})"));
        assert_eq!(deepest(&|d| format!("g({d})({d})({d})")), call);
    }

    /// A receiver's height counts the patterns and assignment paths inside it, which cost levels without
    /// moving `depth`: a hundred-deep pattern or path in the receiver leaves its chain a hundred fewer reads.
    #[test]
    fn a_receivers_patterns_and_assignment_paths_count_toward_its_height() {
        let reads = |receiver: &dyn Fn(usize) -> String, depth: usize| {
            let fits = |k: usize| {
                parse(&format!("fn f(t: (Nat, Nat)) -> Nat {{ {}{} }}\n0", receiver(depth), ".0".repeat(k)))
                    .1
                    .is_empty()
            };
            (0..).take_while(|&k| fits(k)).last().expect("no read fits")
        };
        let pattern = |p: usize| format!("(match t {{ {}y{} => t }})", "(".repeat(p), ")".repeat(p));
        let path = |p: usize| format!("({{ let mut q = t; q{} = t; q }})", ".x".repeat(p));
        for (what, receiver) in [("pattern", &pattern as &dyn Fn(usize) -> String), ("path", &path)] {
            let (shallow, deep) = (reads(receiver, 1), reads(receiver, 100));
            assert!(shallow >= deep + 99, "a {what} 100 deep leaves {deep} reads, 1 deep {shallow}");
        }
    }

    #[test]
    fn parse_recovering_always_answers_a_tree_and_parse_full_only_answers_a_complete_one() {
        // BOTH HALVES ARE LOAD-BEARING. Without the clean-input half, a `parse_recovering` that
        // always returned an empty tree would satisfy the broken-input half.
        let clean = "let x = 1; x + 1";
        let (recovered, rd) = parse_recovering(clean);
        let (full, fd) = parse_full(clean);
        assert!(rd.is_empty() && fd.is_empty(), "clean input: {rd:?} {fd:?}");
        assert_eq!(recovered.program, full.expect("clean input parses").program, "same tree");

        let broken = "let x = ";
        let (_, rd) = parse_recovering(broken);
        let (full, fd) = parse_full(broken);
        assert!(full.is_none(), "parse_full must not hand a partial tree to `format`");
        assert!(!rd.is_empty() && !fd.is_empty(), "both report the error: {rd:?} {fd:?}");
    }

    #[test]
    fn diagnostics_come_back_ordered_by_span() {
        // The editor renders them in list order. Lexer diagnostics and parser diagnostics are
        // produced by two separate passes, so their concatenation is not sorted by construction.
        // `"let = 1;\n$"` gives both: the parser fails immediately at the `=` (offset 4, where a
        // variable name was expected), while the lexer's unknown-character diagnostic for `$` sits
        // near the end (offset 9) — lexer-first concatenation puts the higher offset ahead of the
        // lower one, so the assertion below is false without the sort.
        let (_, diags) = parse_recovering("let = 1;\n$");
        assert!(diags.len() >= 2, "need both a lexer and a parser diagnostic: {diags:?}");
        assert!(diags.windows(2).all(|w| w[0].span.start <= w[1].span.start), "diagnostics out of order: {diags:?}");
    }

    #[test]
    fn oversized_program_is_a_diagnostic_not_a_stack_overflow() {
        // A program exceeding MAX_TOKENS must yield a Diagnostic, never a native stack overflow during
        // the deep recursive passes. A long `1 + 1 + ...` chain parses iteratively but would otherwise
        // build a very deep tree that overflows typecheck/desugar/eval.
        let src = format!("1{}", " + 1".repeat(MAX_TOKENS));
        let (prog, diags) = parse(&src);
        assert!(prog.is_none());
        assert!(diags.iter().any(|d| d.message.contains("too large")), "diags: {diags:?}");
    }

    #[test]
    fn every_parse_error_is_reported_not_just_the_first() {
        // This pins the recovery machinery at the `parse_recovering` entry point: three broken
        // statements, three diagnostics, and the two good statements around them survive. But
        // `parse_recovering` has no caller outside this crate's own tests — this module's, and
        // `ast.rs`'s `fn_run_at` tests, which use it as a convenient way to get a tree without
        // `parse_full`'s `Option` to unwrap first. The shipping path is `analyze` -> `parser::parse`
        // -> `parse_full` -> `parse_inner`, which this test never exercises even though it shares
        // `parse_inner` with `parse_recovering`. `analyze_reports_every_parse_error_not_just_the_first`
        // (in this crate's root, alongside `analyze`) asserts the same property on that path, and
        // is the one that covers what actually ships.
        let src = "let a = ; let b = 1; let c = ; let d = 2; let e = ;";
        let (parsed, diags) = parse_recovering(src);
        assert_eq!(diags.len(), 3, "one per broken statement: {diags:?}");
        let good = parsed
            .program
            .block
            .stmts
            .iter()
            .filter(|s| matches!(s, Stmt::Let { name, .. } if name == "b" || name == "d"))
            .count();
        assert_eq!(good, 2, "the statements between the errors must survive");
    }

    #[test]
    fn recovery_makes_progress_on_a_token_it_cannot_start_a_statement_with() {
        // A stray `}` at top level starts no statement and `resync` returns on it without
        // consuming, so without the progress bump `parse_block_body` spins forever. With the
        // iteration bound in place the failure is a diagnostic rather than a hang, and this
        // asserts that bound never fires.
        let (parsed, diags) = parse_recovering("} } } let x = 1; x");
        assert!(
            !diags.iter().any(|d| d.message.contains("parser made no progress")),
            "the progress bump should have kept the bound from firing: {diags:?}"
        );
        // An assertion of absence alone would also pass an implementation that silently swallowed
        // the three stray `}` with no diagnostic at all — the same defect class as a parse that
        // drops tokens without recording them. Pin what recovery actually did: one diagnostic per
        // stray `}`, one `Stmt::Error` per stray `}` at its own span, and the `let` and its tail
        // surviving past them.
        assert_eq!(diags.len(), 3, "one diagnostic per stray `}}`: {diags:?}");
        assert!(diags.iter().all(|d| d.message.contains("expected an expression")), "{diags:?}");
        let error_spans: Vec<Span> = parsed
            .program
            .block
            .stmts
            .iter()
            .filter_map(|s| match s {
                Stmt::Error { span } => Some(*span),
                _ => None,
            })
            .collect();
        assert_eq!(error_spans, vec![Span::new(0, 1), Span::new(2, 3), Span::new(4, 5)], "{error_spans:?}");
        assert!(
            parsed.program.block.stmts.iter().any(|s| matches!(s, Stmt::Let { name, .. } if name == "x")),
            "the `let` after the stray `}}`s must survive: {:?}",
            parsed.program.block.stmts
        );
        assert!(parsed.program.block.tail.is_some(), "the tail expression must survive");
    }

    #[test]
    fn resync_skips_a_whole_nested_block_and_stops_at_its_end() {
        // A `fn` with no name fails BEFORE its body, so resync meets the body's braces. It must
        // consume the block whole and stop at the `}` that closes it — not stop at the `{`, and
        // not run past the `}` looking for a `;` that a braced construct never has. Either
        // mistake swallows `g`.
        let src = "fn (a) { 1; } fn g(b) { b }";
        let (parsed, diags) = parse_recovering(src);
        let names: Vec<&str> = parsed
            .program
            .block
            .stmts
            .iter()
            .filter_map(|s| match s {
                Stmt::Fn { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(names, vec!["g"], "the next function must survive recovery: {names:?}");
        // The direct property: the `Stmt::Error` covers exactly the malformed `fn`'s span, "fn (a) {
        // 1; }", and nothing of `fn g`.
        let error_spans: Vec<Span> = parsed
            .program
            .block
            .stmts
            .iter()
            .filter_map(|s| match s {
                Stmt::Error { span } => Some(*span),
                _ => None,
            })
            .collect();
        assert_eq!(error_spans, vec![Span::new(0, 13)], "{error_spans:?}");
        // The depth counter is what makes this ONE diagnostic rather than two: with it broken,
        // resync cannot tell the body's own `;` from a statement boundary and stops there instead
        // of running past the `}` that closes the body, leaving that `}` behind as a stray token
        // that trips a second, unrelated diagnostic on the way out.
        assert_eq!(diags.len(), 1, "resync must swallow the malformed fn whole, in one diagnostic: {diags:?}");
    }

    #[test]
    fn trailing_tokens_after_a_complete_program_are_not_silently_dropped() {
        // `parse_block_body`'s `Tail` arm stops the loop on the first token that cannot extend the
        // tail expression, not on `close`/`Eof`. Without a caller-side check, `parse_program` reports
        // a complete parse while the tokens after the tail sit unconsumed, and `format` = `print ∘
        // parse` then prints only what it saw and deletes the rest of the author's buffer.
        assert!(crate::format("1 2").is_err(), "trailing `2` must not be silently discarded");
        assert!(crate::format("fn f(a) { a } 9 8 7").is_err(), "trailing `8 7` must not be silently discarded");
        assert!(crate::format("1 }").is_err(), "trailing `}}` must not be silently discarded");
        // Positive controls: the assertions above must not pass by rejecting everything.
        assert!(crate::format("1").is_ok(), "a single tail expression must still format");
        assert!(crate::format("fn f(a) { a }").is_ok(), "a single complete statement must still format");
    }

    #[test]
    fn a_binding_whose_value_does_not_parse_still_binds_its_name() {
        // THE REASON Expr::Error EXISTS. `$$$` is skipped by the lexer, so the parser meets
        // `let x = ;` and has nothing to put in `value`. Dropping the statement would lose `x` --
        // which is the name under the cursor at the moment someone is typing its value.
        let (parsed, diags) = parse_recovering("let x = $$$; let y = 2; x + y");
        assert!(!diags.is_empty(), "the broken value must be reported");
        let bound: Vec<&str> = parsed
            .program
            .block
            .stmts
            .iter()
            .filter_map(|s| match s {
                Stmt::Let { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(bound, vec!["x", "y"], "both bindings survive: {bound:?}");
    }

    #[test]
    fn the_error_expression_spans_the_source_that_did_not_parse() {
        // `let x = ;` -- the `;` is where an expression was expected, at offset 8. Nothing was
        // consumed trying to parse it (the `;` isn't a valid expression start and `parse_atom`'s
        // failing arm never bumps), so the span is zero-width AT that offset, not the `;` token's
        // full 8..9: that token was never consumed and still belongs to the statement's own `;`
        // (`expect_or_record` claims it right after). An over-wide span here would claim a
        // not-yet-consumed token twice -- once for this `Expr::Error` and once for whatever
        // construct actually consumes it next, which is how sibling spans end up overlapping.
        let (parsed, _) = parse_recovering("let x = ;");
        let value_span = parsed.program.block.stmts.iter().find_map(|s| match s {
            Stmt::Let { value: Expr::Error { span }, .. } => Some(*span),
            _ => None,
        });
        assert_eq!(value_span, Some(Span::new(8, 8)), "zero-width at the position the value was expected");
    }

    #[test]
    fn absorbed_trailing_tokens_come_after_a_demoted_tail_not_before_it() {
        // `Block` holds `tail` conceptually AFTER `stmts`, but the trailing tokens `parse_program`
        // absorbs come LAST in the source. `"1 2"` -- `1` parses as the block's tail, then `2` is
        // trailing and gets absorbed into a `Stmt::Error`. Left in `tail`, that `Error` would sit
        // BEFORE the `1` in the tree while coming after it in the source: a navigation index
        // scanning `stmts` first would see the space `2` occupies before it saw `1`'s.
        let (parsed, diags) = parse_recovering("1 2");
        assert!(!diags.is_empty(), "the trailing `2` must be reported");
        assert!(parsed.program.block.tail.is_none(), "the tail is demoted into `stmts`, not left behind");
        assert_eq!(
            parsed.program.block.stmts,
            vec![Stmt::Expr(Expr::Nat { value: 1, span: Span::new(0, 1) }), Stmt::Error { span: Span::new(2, 3) }],
            "the demoted tail comes first, in source order, then the absorbed trailing token"
        );
    }

    #[test]
    fn a_mismatched_expect_or_record_does_not_claim_the_next_statements_first_token() {
        // `expect_or_record` must not answer a MISMATCHED token's full span, since that token was never
        // consumed. `"let x = 1 let y = 2; y"` -- `Let(x)`'s `;` check meets the second `let` instead,
        // which `expect_or_record` records and must not claim: it still belongs to `Let(y)`, parsed right after.
        let (parsed, diags) = parse_recovering("let x = 1 let y = 2; y");
        assert!(!diags.is_empty(), "the missing `;` must be reported");
        let spans: Vec<Span> = parsed.program.block.stmts.iter().map(Stmt::span).collect();
        assert_eq!(
            spans,
            vec![Span::new(0, 10), Span::new(10, 20)],
            "Let(x) ends exactly where the unconsumed second `let` starts, not past it"
        );
        assert!(spans.windows(2).all(|w| w[0].end <= w[1].start), "siblings must not overlap: {spans:?}");
        let names: Vec<&str> = parsed
            .program
            .block
            .stmts
            .iter()
            .filter_map(|s| match s {
                Stmt::Let { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(names, vec!["x", "y"], "both bindings must still be recovered: {names:?}");
    }

    #[test]
    fn an_expr_recovering_failure_that_consumes_nothing_does_not_claim_the_next_statements_keyword() {
        // `parse_expr_recovering` must not answer `tokens[before]`'s full span when `parse_expr` consumed
        // nothing trying it. `"let x =\nlet y = 1;\ny"` -- `Let(x)`'s value meets the keyword `let`
        // instead of an expression, consumes nothing, and must not claim it: it still belongs to `Let(y)`.
        let (parsed, diags) = parse_recovering("let x =\nlet y = 1;\ny");
        assert!(!diags.is_empty(), "the missing value must be reported");
        let spans: Vec<Span> = parsed.program.block.stmts.iter().map(Stmt::span).collect();
        assert_eq!(
            spans,
            vec![Span::new(0, 8), Span::new(8, 18)],
            "Let(x) ends exactly where the unconsumed `let` starts, not past it"
        );
        assert!(spans.windows(2).all(|w| w[0].end <= w[1].start), "siblings must not overlap: {spans:?}");
        let value_span = parsed.program.block.stmts.iter().find_map(|s| match s {
            Stmt::Let { value: Expr::Error { span }, .. } => Some(*span),
            _ => None,
        });
        assert_eq!(value_span, Some(Span::new(8, 8)), "zero-width at the `let` keyword's start");
    }

    #[test]
    fn a_block_that_stops_on_its_tail_does_not_claim_the_next_statements_first_token() {
        // `parse_block_body`'s own end span must not be `self.peek().span` unconditionally, since the loop
        // can stop on the `Tail` arm's `break` rather than at `close`. `"fn f(a) { 1 let x = 1; } g()"` --
        // the body's tail (`1`) is followed by `let`, not `}`, so the body never reaches its own
        // closing brace; the `let` was never consumed and still belongs to the top-level `Stmt::Let` parsed
        // right after, so `Fn`'s span must not run into it.
        let (parsed, diags) = parse_recovering("fn f(a) { 1 let x = 1; } g()");
        assert!(!diags.is_empty(), "the missing `}}` must be reported");
        let spans: Vec<Span> = parsed.program.block.stmts.iter().map(Stmt::span).collect();
        assert_eq!(
            spans,
            vec![Span::new(0, 12), Span::new(12, 22), Span::new(23, 24)],
            "Fn(f) ends exactly where the unconsumed `let` starts, not past it"
        );
        assert!(spans.windows(2).all(|w| w[0].end <= w[1].start), "siblings must not overlap: {spans:?}");
        let body_span = parsed.program.block.stmts.iter().find_map(|s| match s {
            Stmt::Fn { name, body, .. } if name == "f" => Some(body.span),
            _ => None,
        });
        assert_eq!(body_span, Some(Span::new(10, 12)), "the body itself ends at the unconsumed `let`'s start");
    }

    #[test]
    fn a_recovered_value_makes_parse_full_answer_none() {
        // `a_binding_whose_value_does_not_parse_still_binds_its_name` uses `$$$`, which is a LEXER
        // error -- its `!diags.is_empty()` assertion holds even if `parse_expr_recovering` never
        // called `record`, because the lexer's own diagnostic covers for it. This input lexes clean,
        // so the only diagnostic `parse_full` can see is the one `record` produces, which is what
        // actually flips `parse_full` to `None` and keeps a lossy tree away from `format`.
        let src = "let x = ; let y = 2; x + y";
        let (parsed, diags) = parse_recovering(src);
        assert!(!diags.is_empty(), "the missing value must be reported");
        let bound: Vec<(&str, bool)> = parsed
            .program
            .block
            .stmts
            .iter()
            .filter_map(|s| match s {
                Stmt::Let { name, value, .. } => Some((name.as_str(), matches!(value, Expr::Error { .. }))),
                _ => None,
            })
            .collect();
        assert_eq!(bound, vec![("x", true), ("y", false)], "x survives as an error value, y is untouched: {bound:?}");

        let (full, _) = parse_full(src);
        assert!(full.is_none(), "recovery must count against parse_full, or a lossy tree reaches format");
        assert!(crate::format(src).is_err(), "format must refuse a source that needed recovery");
    }

    #[test]
    fn an_unclosed_block_keeps_the_body_it_collected() {
        // THE CASE THE WHOLE RECOVERY DESIGN TURNS ON. parse_block_body consumes to end of input
        // looking for its `}`, so everything after the brace belongs to the statement that then
        // fails. Propagating that failure discards the file from the brace onward -- and a brace
        // still open is what a buffer looks like while its author is inside the function.
        //
        // This input lexes clean, so -- as with `a_recovered_value_makes_parse_full_answer_none`
        // above -- the only diagnostic in play is the one `expect_or_record` produces. A version
        // that reported the missing brace via a lexer error and then threw the body away would
        // satisfy an assertion built on `$$$`; it cannot satisfy one built on this input.
        let src = "fn f(a) { let y = 1;";
        let (parsed, diags) = parse_recovering(src);
        assert!(!diags.is_empty(), "the missing `}}` must be reported");
        let body_names: Vec<&str> = parsed
            .program
            .block
            .stmts
            .iter()
            .filter_map(|s| match s {
                Stmt::Fn { name, body, .. } if name == "f" => Some(body),
                _ => None,
            })
            .flat_map(|b| {
                b.stmts.iter().filter_map(|s| match s {
                    Stmt::Let { name, .. } => Some(name.as_str()),
                    _ => None,
                })
            })
            .collect();
        // Asserting the BINDING and not the diagnostic count is what makes this test able to fail:
        // a scheme that reported the missing brace and then threw the body away satisfies the
        // assertion above and not this one.
        assert_eq!(body_names, vec!["y"], "the body's bindings must survive: {body_names:?}");

        // The recovery counter, not just the tree's shape: an unclosed block still needed
        // recovery, so `parse_full` must refuse it and `format` -- which writes the tree straight
        // back over the author's buffer -- must not be handed it.
        let (full, _) = parse_full(src);
        assert!(full.is_none(), "an unclosed block recovered, and must count against parse_full");
        assert!(crate::format(src).is_err(), "format must refuse a source with an unclosed block");
    }

    #[test]
    fn the_diagnostic_cap_bounds_the_report_without_bounding_the_recovery() {
        // BOTH HALVES. A cap that also stopped recovering would answer a truncated tree, and
        // navigation reads the tree. 300 broken statements, capped at 100 reports plus one
        // summary, and every one of the 300 still present in the tree.
        let src = "let a = ; ".repeat(300);
        let (parsed, diags) = parse_recovering(&src);
        assert_eq!(diags.len(), MAX_RECOVERED_DIAGNOSTICS + 1, "100 reports and one summary: {}", diags.len());
        assert!(
            diags.last().is_some_and(|d| d.message.contains("further parse errors not reported")),
            "the summary must say how many were suppressed: {:?}",
            diags.last()
        );
        assert_eq!(parsed.program.block.stmts.len(), 300, "recovery itself must not stop at the cap");
    }

    #[test]
    fn parameters_carry_the_span_of_their_own_name() {
        // Both producers go through `parse_param_list`, but they are reached by different callers,
        // so both are pinned. Spans are sliced back out of the source rather than compared to
        // literals: a span that is merely non-empty would satisfy a literal comparison written to
        // match whatever the code happened to produce.
        let src = "fn f(alpha, beta) { 1 }\nlet g = |gamma| gamma;\n0";
        let (program, diags) = parse(src);
        assert!(diags.is_empty(), "{diags:?}");
        let stmts = &program.expect("parses").block.stmts;

        let Stmt::Fn { params, .. } = &stmts[0] else { panic!("expected a fn, got {:?}", stmts[0]) };
        let text: Vec<&str> = params.iter().map(|p| &src[p.span.start..p.span.end]).collect();
        assert_eq!(text, vec!["alpha", "beta"]);
        assert_eq!(params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["alpha", "beta"]);

        let Stmt::Let { value: Expr::Lambda { params, .. }, .. } = &stmts[1] else {
            panic!("expected a let holding a lambda, got {:?}", stmts[1])
        };
        assert_eq!(params.len(), 1);
        assert_eq!(&src[params[0].span.start..params[0].span.end], "gamma");
    }

    #[test]
    fn format_never_sees_a_recovered_tree() {
        // Asserted at `format`'s own level, not by reasoning about parse_full's callers. This is
        // the property that keeps a recovered tree from being written back over the author's
        // buffer with the unparsed part deleted.
        assert!(crate::format("let x = ").is_err());
        assert!(crate::format("fn f(a) { let y = 1;").is_err());
        assert!(crate::format("let x = $$$;").is_err());
        // And the converse, so the assertions above are not passing because `format` rejects
        // everything.
        assert!(crate::format("let x = 1; x").is_ok());
    }

    #[test]
    fn definitions_and_the_method_callee_carry_the_span_of_their_own_name() {
        // The statement spans these four sit beside are deliberately WIDER than the name — `Let` and
        // `Assign` swallow their `;`, `Fn` runs to the body's `}`, and `Method` covers the whole call
        // — so slicing the name span back out of the source is what separates a real name span from
        // a copy of the statement span.
        let src = "let mut counter = 1; fn compute(a) { a } counter = 2; 1.method()";
        let (program, diags) = parse(src);
        assert!(diags.is_empty(), "{diags:?}");
        let block = program.expect("parses").block;
        let slice = |s: Span| &src[s.start..s.end];

        let Stmt::Let { name_span, span, .. } = &block.stmts[0] else { panic!("{:?}", block.stmts[0]) };
        assert_eq!(slice(*name_span), "counter");
        assert_ne!(name_span, span, "the name span must not be the statement span");

        let Stmt::Fn { name_span, .. } = &block.stmts[1] else { panic!("{:?}", block.stmts[1]) };
        assert_eq!(slice(*name_span), "compute");

        let Stmt::Assign { target_span, .. } = &block.stmts[2] else { panic!("{:?}", block.stmts[2]) };
        assert_eq!(slice(*target_span), "counter");

        let Some(Expr::Method { name_span, .. }) = block.tail.as_deref() else {
            panic!("expected a method call tail, got {:?}", block.tail)
        };
        assert_eq!(slice(*name_span), "method");
    }

    /// The tree as an S-expression of operators and names, so a precedence test reads as the grouping
    /// it pins.
    fn shape(e: &Expr) -> String {
        let all = |es: &[Expr]| es.iter().map(|a| format!(" {}", shape(a))).collect::<String>();
        match e {
            Expr::Var { name, .. } => name.clone(),
            Expr::Nat { value, .. } => value.to_string(),
            Expr::Bool { value, .. } => value.to_string(),
            Expr::Binary { op, lhs, rhs, .. } => format!("({op:?} {} {})", shape(lhs), shape(rhs)),
            Expr::Not { operand, .. } => format!("(! {})", shape(operand)),
            Expr::Call { callee, args, .. } => format!("(call {}{})", shape(callee), all(args)),
            Expr::Method { recv, name, args, .. } => format!("(.{name} {}{})", shape(recv), all(args)),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn a_logical_or_takes_a_logical_and_under_it() {
        assert_eq!(shape(&expr("a || b && c")), "(Or a (And b c))");
        assert_eq!(shape(&expr("a && b || c")), "(Or (And a b) c)");
    }

    #[test]
    fn a_logical_and_takes_a_comparison_under_it() {
        assert_eq!(shape(&expr("a && b == c")), "(And a (Eq b c))");
        assert_eq!(shape(&expr("a < b || c")), "(Or (Lt a b) c)");
    }

    #[test]
    fn the_logical_operators_are_left_associative() {
        assert_eq!(shape(&expr("a || b || c")), "(Or (Or a b) c)");
        assert_eq!(shape(&expr("a && b && c")), "(And (And a b) c)");
    }

    #[test]
    fn a_bang_takes_a_call_or_a_method_call_under_it() {
        assert_eq!(shape(&expr("!f(x)")), "(! (call f x))");
        assert_eq!(shape(&expr("!xs.m()")), "(! (.m xs))");
    }

    #[test]
    fn a_bang_sits_under_every_infix_operator() {
        assert_eq!(shape(&expr("!a && b")), "(And (! a) b)");
        // A type error until `==` takes `Bool`, but the grouping is the parser's.
        assert_eq!(shape(&expr("!a == b")), "(Eq (! a) b)");
        assert_eq!(shape(&expr("!!a")), "(! (! a))");
        assert_eq!(shape(&expr("!(a || b)")), "(! (Or a b))");
    }

    #[test]
    fn a_bang_spans_from_itself_to_the_end_of_its_operand() {
        for (src, want) in [("x && !f(y)", "!f(y)"), ("x && !(y)", "!(y)"), ("x && !!y", "!!y")] {
            let Expr::Binary { rhs, .. } = &expr(src) else { panic!() };
            assert_eq!(&src[rhs.span().start..rhs.span().end], want);
        }
    }

    #[test]
    fn an_if_right_after_else_is_the_else_branch_and_sets_the_flag() {
        let src = "if a { 1 } else if b { 2 } else { 3 }";
        let Expr::If { else_blk: Some(else_blk), else_if, span, .. } = &expr(src) else { panic!() };
        assert!(*else_if);
        assert!(else_blk.stmts.is_empty(), "the else branch holds the nested `if` and nothing else");
        let Some(nested @ Expr::If { else_if: inner_flag, .. }) = else_blk.tail.as_deref() else {
            panic!("expected the nested `if` as the tail, got {else_blk:?}")
        };
        assert!(!*inner_flag, "the last link ends in a braced `else`");
        assert_eq!(&src[nested.span().start..nested.span().end], "if b { 2 } else { 3 }");
        assert_eq!(else_blk.span, nested.span(), "the else branch takes the nested `if`'s span");
        assert_eq!(*span, Span::new(0, src.len()));
    }

    #[test]
    fn a_braced_if_in_an_else_leaves_the_flag_clear() {
        let Expr::If { else_if, .. } = &expr("if a { 1 } else { if b { 2 } else { 3 } }") else { panic!() };
        assert!(!*else_if);
    }

    #[test]
    fn an_else_if_chain_without_a_final_else_is_an_open_if_statement() {
        let src = "if a { 1 } else if b { 2 }";
        let p = program(src);
        assert!(p.block.tail.is_none(), "an open `if` is a statement, not the block's value: {p:?}");
        let [Stmt::Expr(e @ Expr::If { else_blk: Some(else_blk), else_if: true, .. })] = p.block.stmts.as_slice()
        else {
            panic!("one open `if` statement: {p:?}")
        };
        assert!(e.is_open_if());
        let Some(Expr::If { else_blk: None, else_if: false, span, .. }) = else_blk.tail.as_deref() else {
            panic!("the last link has no `else`: {else_blk:?}")
        };
        assert_eq!(&src[span.start..span.end], "if b { 2 }");
        assert_eq!(e.span(), Span::new(0, src.len()));
    }

    #[test]
    fn a_deep_run_of_bangs_is_a_diagnostic_not_a_stack_overflow() {
        let src = format!("{}true", "!".repeat(4 * MAX_PARSE_DEPTH as usize));
        let (prog, diags) = parse(&src);
        assert!(prog.is_none());
        assert!(diags.iter().any(|d| d.message.contains("too deeply")), "diags: {diags:?}");
    }

    #[test]
    fn a_long_else_if_chain_is_a_diagnostic_not_a_stack_overflow() {
        let src = format!("{}{{ 0 }}", "if true { 1 } else ".repeat(4 * MAX_PARSE_DEPTH as usize));
        let (prog, diags) = parse(&src);
        assert!(prog.is_none());
        assert!(diags.iter().any(|d| d.message.contains("too deeply")), "diags: {diags:?}");
    }

    #[test]
    fn a_broken_else_if_link_costs_one_diagnostic() {
        let src = "let a = true;\nif a { 1 } else if ) { 2 } else if a { 3 } else if a { 4 } else { 5 }\nlet b = ;";
        let (prog, diags) = parse(src);
        assert!(prog.is_none());
        let messages: Vec<_> = diags.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, ["expected an expression", "expected an expression"], "{diags:?}");
        assert_eq!(&src[diags[1].span.start..diags[1].span.end], ";");
    }

    #[test]
    fn an_over_deep_else_if_chain_costs_two_diagnostics_not_one_per_link() {
        // One where the depth runs out inside a then-block, which recovers its own statements, and
        // one at the next link's condition. Resync then runs past every later link.
        let src = format!("{}{{ 0 }}", "if true { 1 } else ".repeat(4 * MAX_PARSE_DEPTH as usize));
        let (_, diags) = parse(&src);
        let messages: Vec<_> = diags.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, ["expression nested too deeply", "expression nested too deeply"]);
    }

    #[test]
    fn a_double_bar_at_the_start_of_an_expression_is_a_closure_with_no_parameters() {
        let Expr::Lambda { params, body, .. } = &expr("|| 1") else { panic!() };
        assert!(params.is_empty());
        assert!(matches!(&**body, Expr::Nat { value: 1, .. }));
        let prog = program("let f = || 2; f()");
        assert!(
            matches!(&prog.block.stmts[0], Stmt::Let { value: Expr::Lambda { params, .. }, .. } if params.is_empty())
        );
    }

    /// The outer closure's parameter count, and the inner one's, with the inner closure's text from
    /// its span: the second half of the split `||` must start it.
    fn closure_in_closure(src: &str) -> (usize, usize, &str) {
        let Expr::Lambda { params: outer, body, .. } = &expr(src) else { panic!("{src}: expected a closure") };
        let Expr::Lambda { params: inner, span, .. } = &**body else {
            panic!("{src}: expected a closure body: {body:?}")
        };
        (outer.len(), inner.len(), &src[span.start..span.end])
    }

    #[test]
    fn a_double_bar_that_closes_closure_parameters_also_opens_the_next_closure() {
        assert_eq!(closure_in_closure("|x||y| x"), (1, 1, "|y| x"));
        assert_eq!(closure_in_closure("|x||| x"), (1, 0, "|| x"));
    }

    #[test]
    fn a_closure_parameter_list_ends_before_a_double_bar() {
        assert_eq!(closure_in_closure("|x,||y| x"), (1, 1, "|y| x"));
        assert_eq!(closure_in_closure("| ||y| x"), (0, 1, "|y| x"));
    }

    /// The only error diagnostic `src` produces.
    fn only_error(src: &str) -> Diagnostic {
        let (_, diags) = parse(src);
        assert_eq!(diags.len(), 1, "{src}: {diags:?}");
        diags.into_iter().next().unwrap()
    }

    #[test]
    fn a_tuple_needs_a_comma_and_a_grouping_does_not_make_one() {
        let src = "(1, 2)";
        let Expr::Tuple { ref items, span } = expr(src) else { panic!("expected a tuple") };
        assert_eq!(items.len(), 2);
        assert_eq!(span, Span::new(0, src.len()), "a tuple spans its parentheses");
        assert!(matches!(expr("(1)"), Expr::Nat { value: 1, .. }), "`(e)` groups");
        let Expr::Tuple { ref items, span } = expr("(1, 2,)") else { panic!("a trailing comma after two parts") };
        assert_eq!((items.len(), span), (2, Span::new(0, 7)));
        let Expr::Tuple { ref items, .. } = expr("(1, (2, 3), [4])") else { panic!("expected a tuple") };
        assert!(matches!(items[1], Expr::Tuple { .. }) && matches!(items[2], Expr::List { .. }));
        assert!(!parse("()").1.is_empty(), "`()` is an error, not a tuple");
    }

    #[test]
    fn a_one_part_tuple_is_an_error() {
        let d = only_error("(1,)");
        assert_eq!(d.message, "a tuple needs two or more parts");
    }

    #[test]
    fn a_tuple_has_at_most_max_tuple_parts_parts() {
        let parts = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
        let src = format!("({})", parts(MAX_TUPLE_PARTS));
        let (prog, ds) = parse(&src);
        assert!(ds.is_empty(), "{ds:?}");
        let prog = prog.unwrap();
        let Some(Expr::Tuple { items, .. }) = prog.block.tail.as_deref() else { panic!("expected a tuple") };
        assert_eq!(items.len(), MAX_TUPLE_PARTS);
        let src = format!("({})", parts(MAX_TUPLE_PARTS + 1));
        let d = only_error(&src);
        assert_eq!(d.message, format!("a tuple has at most {MAX_TUPLE_PARTS} parts"));
        assert_eq!(&src[d.span.start..d.span.end], MAX_TUPLE_PARTS.to_string(), "the first part past the cap");
    }

    #[test]
    fn a_projection_chain_records_each_index_and_its_digits() {
        let src = "let t = 0; t.0.1";
        let prog = program(src);
        let slice = |s: Span| &src[s.start..s.end];
        let Some(Expr::Project { recv, index: 1, index_span, span }) = prog.block.tail.as_deref() else {
            panic!("expected `.1` outermost, got {:?}", prog.block.tail)
        };
        assert_eq!((slice(*index_span), slice(*span)), ("1", "t.0.1"));
        let Expr::Project { recv: inner, index: 0, index_span, span } = &**recv else { panic!("expected `.0` inside") };
        assert_eq!((slice(*index_span), slice(*span)), ("0", "t.0"));
        assert!(matches!(&**inner, Expr::Var { name, .. } if name == "t"));
        // A projection binds tighter than a call or a binary operator, and a method call follows one.
        assert!(matches!(expr("f(1).0 + 2"), Expr::Binary { .. }));
        assert!(matches!(expr("t.1.map(f)"), Expr::Method { .. }));
    }

    #[test]
    fn a_nat_with_a_fraction_is_a_projection_on_the_nat() {
        // The lexer has no decimals, so `1.0` reads as part 0 of the number 1, which typeck refuses.
        let Expr::Project { ref recv, index: 0, .. } = expr("1.0") else { panic!("expected a projection") };
        assert!(matches!(**recv, Expr::Nat { value: 1, .. }));
    }

    #[test]
    fn let_destructures_a_tuple_into_names_with_their_own_spans() {
        let src = "let t = (1, 2); let (a, b) = t; a";
        let prog = program(src);
        let Stmt::LetPat { pattern: Pattern { kind: PatternKind::Tuple(parts), .. }, value, span } =
            &prog.block.stmts[1]
        else {
            panic!("{:?}", prog.block.stmts[1])
        };
        let slice = |s: Span| &src[s.start..s.end];
        assert_eq!(
            parts
                .iter()
                .map(|p| match &p.kind {
                    PatternKind::Binding(name) => (name.as_str(), slice(p.span)),
                    other => panic!("a name, not {other:?}"),
                })
                .collect::<Vec<_>>(),
            [("a", "a"), ("b", "b")]
        );
        assert!(matches!(value, Expr::Var { name, .. } if name == "t"));
        assert_eq!(slice(*span), "let (a, b) = t;");
        let Stmt::LetPat { pattern: Pattern { kind: PatternKind::Tuple(parts), .. }, .. } =
            &program("let (x, _, z) = (1, 2, 3); x").block.stmts[0]
        else {
            panic!("three names")
        };
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[1].kind, PatternKind::Wildcard, "`_` binds nothing");
    }

    #[test]
    fn a_tuple_pattern_has_at_most_max_tuple_parts_names() {
        let names = |n: usize| (0..n).map(|i| format!("a{i}")).collect::<Vec<_>>().join(", ");
        let src = format!("let t = 0; let ({}) = t; 0", names(MAX_TUPLE_PARTS));
        let Stmt::LetPat { pattern: Pattern { kind: PatternKind::Tuple(got), .. }, .. } = &program(&src).block.stmts[1]
        else {
            panic!("a pattern")
        };
        assert_eq!(got.len(), MAX_TUPLE_PARTS);
        let src = format!("let t = 0; let ({}) = t; 0", names(MAX_TUPLE_PARTS + 1));
        let d = only_error(&src);
        assert_eq!(d.message, format!("a tuple pattern has at most {MAX_TUPLE_PARTS} names"));
        assert_eq!(&src[d.span.start..d.span.end], format!("a{MAX_TUPLE_PARTS}"), "the first name past the cap");
    }

    #[test]
    fn a_pattern_refuses_mut_and_a_single_name() {
        assert_eq!(only_error("let t = (1, 2); let mut (a, b) = t; 0").message, "`let mut` cannot destructure a tuple");
        assert_eq!(only_error("let (a) = 1; 0").message, "a tuple pattern needs two or more names");
        assert_eq!(only_error("let (a,) = 1; 0").message, "a tuple pattern needs two or more names");
    }

    /// `src`'s text under `span`, so the span assertions below read as the source they point at.
    fn text_at(src: &str, span: Span) -> &str {
        &src[span.start..span.end]
    }

    /// The written type as the same notation, so one assertion covers a whole nested type.
    fn written(t: &TypeExpr) -> String {
        let list = |ts: &[TypeExpr]| ts.iter().map(written).collect::<Vec<_>>().join(", ");
        match &t.kind {
            TypeExprKind::Infer | TypeExprKind::Refused { .. } => "_".to_string(),
            TypeExprKind::Named { name, args, .. } if args.is_empty() => name.clone(),
            TypeExprKind::Named { name, args, .. } => format!("{name}<{}>", list(args)),
            TypeExprKind::Tuple(parts) => format!("({})", list(parts)),
            TypeExprKind::Fun { params, ret } => format!("fn({}) -> {}", list(params), written(ret)),
        }
    }

    #[test]
    fn each_annotation_form_parses_with_its_spans() {
        let src = "let x: List<(Nat, fn(Bool) -> _)> = []; 0";
        let prog = program(src);
        let Stmt::Let { ty: Some(ty), mutable: false, .. } = &prog.block.stmts[0] else { panic!("{:?}", prog.block) };
        assert_eq!(written(ty), "List<(Nat, fn(Bool) -> _)>");
        assert_eq!(text_at(src, ty.span), "List<(Nat, fn(Bool) -> _)>");
        let TypeExprKind::Named { name_span, args, .. } = &ty.kind else { panic!("{ty:?}") };
        assert_eq!(text_at(src, *name_span), "List");
        assert_eq!(text_at(src, args[0].span), "(Nat, fn(Bool) -> _)");

        let src = "let mut y: Nat = 1; y";
        let Stmt::Let { ty: Some(ty), mutable: true, .. } = &program(src).block.stmts[0] else { panic!() };
        assert_eq!(written(ty), "Nat");

        let src = "fn f<T, U>(x: T, y: U) -> (U, T) { (y, x) } 0";
        let prog = program(src);
        let Stmt::Fn { type_params, params, ret: Some(ret), .. } = &prog.block.stmts[0] else { panic!() };
        let tps: Vec<&str> = type_params.iter().map(|tp| text_at(src, tp.span)).collect();
        assert_eq!(tps, ["T", "U"]);
        assert_eq!(type_params.iter().map(|tp| tp.name.as_str()).collect::<Vec<_>>(), ["T", "U"]);
        let pts: Vec<String> = params.iter().map(|p| written(p.ty.as_ref().unwrap())).collect();
        assert_eq!(pts, ["T", "U"]);
        assert_eq!(written(ret), "(U, T)");
        assert_eq!(text_at(src, ret.span), "(U, T)");

        // A closure may annotate some parameters and not others.
        let src = "|x: Nat, y| x + y";
        let e = expr(src);
        let Expr::Lambda { params, .. } = &e else { panic!() };
        assert_eq!(params.iter().map(|p| p.ty.as_ref().map(written)).collect::<Vec<_>>(), [Some("Nat".into()), None]);
    }

    #[test]
    fn a_grouping_type_is_its_inner_type_and_a_trailing_comma_is_allowed() {
        let Stmt::Let { ty: Some(ty), .. } = &program("let y: (Nat) = 1; y").block.stmts[0] else { panic!() };
        assert_eq!(written(ty), "Nat");
        let Stmt::Fn { type_params, .. } = &program("fn f<T,>(x: T) -> T { x } 0").block.stmts[0] else { panic!() };
        assert_eq!(type_params.len(), 1);
    }

    /// `>=` lexes as one token, so the annotation's closing `>` is split from the `=` that follows.
    #[test]
    fn a_generic_type_closed_by_a_greater_equal_splits_it() {
        let src = "let xs: List<Nat>= []; xs";
        let Stmt::Let { ty: Some(ty), value, .. } = &program(src).block.stmts[0] else { panic!() };
        assert_eq!(written(ty), "List<Nat>");
        assert_eq!(text_at(src, value.span()), "[]");
        let Stmt::Let { ty: Some(ty), .. } = &program("let xs: List<List<Nat>>= []; xs").block.stmts[0] else {
            panic!()
        };
        assert_eq!(written(ty), "List<List<Nat>>");
    }

    #[test]
    fn each_malformed_type_is_a_parse_error_at_its_place() {
        for (src, message, at) in [
            ("let x: () = 1;", "`()` is not a type: a tuple type needs two or more parts", "()"),
            ("let x: (Nat,) = 1;", "a tuple type needs two or more parts", ","),
            ("let f: fn(Nat) = 1;", "expected `->` and the function type's result", "="),
            ("let x: List<> = [];", "expected a type", ">"),
            ("fn f<>() { 1 }", "expected a type parameter name", ">"),
            ("fn f<_>() { 1 }", "`_` cannot name a type parameter", "_"),
        ] {
            let d = only_error(src);
            assert_eq!((d.message.as_str(), text_at(src, d.span)), (message, at), "{src}");
        }
    }

    /// The items of `src`'s top-level block, as statement texts and a tail text.
    fn items(src: &str) -> (Vec<&str>, Option<&str>) {
        let p = program(src);
        let stmts = p.block.stmts.iter().map(|s| &src[s.span().start..s.span().end]).collect();
        (stmts, p.block.tail.as_deref().map(|t| &src[t.span().start..t.span().end]))
    }

    #[test]
    fn return_takes_a_value_unless_the_statement_or_block_ends() {
        let p = program("fn f(x) { if x { return; } return x }");
        let [Stmt::Fn { body, .. }] = p.block.stmts.as_slice() else { panic!("{p:?}") };
        assert!(
            matches!(body.tail.as_deref(), Some(Expr::Return { value: Some(v), .. }) if matches!(**v, Expr::Var { .. }))
        );
        let Some(Stmt::Expr(Expr::If { then_blk, .. })) = body.stmts.first() else { panic!("{body:?}") };
        assert!(matches!(then_blk.stmts.as_slice(), [Stmt::Expr(Expr::Return { value: None, .. })]));
        for src in ["f(return)", "[return]", "(return, 1)", "{ return }"] {
            assert!(parse(src).1.is_empty(), "{src} should parse");
        }
        assert!(
            matches!(&expr("return 1 + 2"), Expr::Return { value: Some(v), .. } if matches!(**v, Expr::Binary { .. }))
        );
    }

    #[test]
    fn break_takes_a_value_and_continue_takes_none() {
        let (_, ds) = parse("while c { continue (x); }");
        assert_eq!(ds.first().map(|d| d.span), Some(Span { start: 19, end: 20 }), "{ds:?}");
        assert_eq!(ds[0].message, "`continue` takes no value");
        let value = |src: &str| match &expr(src) {
            Expr::Break { value, .. } => value.as_ref().map(|v| v.span()),
            other => panic!("{src}: {other:?}"),
        };
        assert_eq!(value("break"), None);
        assert_eq!(value("break 1"), Some(Span { start: 6, end: 7 }));
        assert_eq!(value("break (x)"), Some(Span { start: 7, end: 8 }));
        assert!(matches!(expr("continue"), Expr::Continue { .. }));
        assert!(matches!(expr("loop { break 1 }"), Expr::Loop { .. }));
        // A `break` ends at whatever cannot start its value.
        let Expr::Tuple { items, .. } = &expr("(break, 2)") else { panic!() };
        assert!(matches!(items[0], Expr::Break { value: None, .. }));
        // Where a `{` would open a body, a bare exit takes no block as its value.
        for exit in ["break", "break 'a", "continue", "continue 'a", "return"] {
            for head in ["if", "while", "for x in", "match"] {
                let src = format!("'a: loop {{ {head} {exit} {{ {} }} }}", if head == "match" { "_ => 1" } else { "" });
                let (p, ds) = parse(&src);
                assert!(p.is_some() && ds.is_empty(), "{src}: {ds:?}");
            }
        }
        // A closure's body stands in no head.
        let (_, ds) = parse("loop { if || continue { } }");
        assert_eq!(ds.first().map(|d| d.message.as_str()), Some("`continue` takes no value"), "{ds:?}");
        // A guard's bare exit ends at the arm's `=>`.
        for src in ["match o { n if n > 3 || break => n, _ => 0 }", "match o { n if return => n }"] {
            let (p, ds) = parse(src);
            assert!(p.is_some() && ds.is_empty(), "{src}: {ds:?}");
        }
    }

    #[test]
    fn an_open_if_ends_at_its_brace_and_takes_no_call_after_it() {
        assert_eq!(items("if c { x = 1; } (1, 2)"), (vec!["if c { x = 1; }"], Some("(1, 2)")));
        assert_eq!(items("if c { x = 1; } let y = 2;"), (vec!["if c { x = 1; }", "let y = 2;"], None));
        assert_eq!(items("fn f() { if c { x = 1; } }"), (vec!["fn f() { if c { x = 1; } }"], None));
        let p = program("fn f() { if c { x = 1; } }");
        let [Stmt::Fn { body, .. }] = p.block.stmts.as_slice() else { panic!() };
        assert!(body.tail.is_none() && body.stmts.len() == 1, "the open `if` is the body's statement: {body:?}");
        // A `;` after one is accepted and printed away.
        assert_eq!(items("if c { x = 1; }; 3"), (vec!["if c { x = 1; }"], Some("3")));
    }

    #[test]
    fn an_open_if_takes_no_operator_or_method_but_parenthesised_it_does() {
        assert!(parse("if c { x = 1; } + 1").0.is_none());
        assert!(parse("if c { x = 1; }.m()").0.is_none());
        let Expr::Binary { lhs, .. } = &expr("(if c { x = 1; }) + 1") else { panic!() };
        assert!(lhs.is_open_if());
    }

    #[test]
    fn an_open_if_on_the_right_still_ends_before_the_next_operator() {
        assert!(parse("1 + if c {} + 2").0.is_none());
        assert!(parse("1 + if c {} else if d {} + 2").0.is_none());
        let Expr::Binary { lhs, .. } = &expr("1 + (if c {}) + 2") else { panic!() };
        assert!(matches!(lhs.as_ref(), Expr::Binary { rhs, .. } if rhs.is_open_if()));
    }

    #[test]
    fn an_if_with_else_ends_its_statement_unless_a_semicolon_or_the_blocks_end_follows() {
        assert_eq!(items("if c { 1 } else { 2 } x"), (vec!["if c { 1 } else { 2 }"], Some("x")));
        assert_eq!(items("if c { 1 } else { 2 }; x"), (vec!["if c { 1 } else { 2 }"], Some("x")));
        assert_eq!(items("x; if c { 1 } else { 2 }"), (vec!["x"], Some("if c { 1 } else { 2 }")));
        // As before, it still takes a call or an operator after it.
        assert_eq!(items("if c { f } else { g } (1)"), (vec![], Some("if c { f } else { g } (1)")));
        assert_eq!(items("if c { 1 } else { 2 } + 3"), (vec![], Some("if c { 1 } else { 2 } + 3")));
    }

    /// A head with no `..` or `..=` after it is a list.
    #[test]
    fn a_for_over_an_expression_is_a_list_loop() {
        let src = "for x in xs.tail() { x; } 0";
        let prog = program(src);
        let Stmt::ForEach { pattern, list, span, .. } = &prog.block.stmts[0] else {
            panic!("{:?}", prog.block.stmts[0])
        };
        assert_eq!(pattern.kind, PatternKind::Binding("x".into()));
        assert_eq!(&src[list.span().start..list.span().end], "xs.tail()");
        assert_eq!(&src[span.start..span.end], "for x in xs.tail() { x; }");
    }

    /// `..=` makes the range inclusive, and its end is a whole expression: `n + 1`, not `n`.
    #[test]
    fn a_for_over_dot_dot_eq_is_an_inclusive_range() {
        let src = "for i in 0..=n + 1 { i; } 0";
        let prog = program(src);
        let Stmt::For { end, inclusive, .. } = &prog.block.stmts[0] else { panic!("{:?}", prog.block.stmts[0]) };
        assert!(*inclusive, "`..=` is inclusive");
        assert_eq!(&src[end.span().start..end.span().end], "n + 1");
    }

    #[test]
    fn a_for_over_dot_dot_is_an_exclusive_range() {
        let prog = program("for i in 0..3 { i; } 0");
        let Stmt::For { inclusive, .. } = &prog.block.stmts[0] else { panic!("{:?}", prog.block.stmts[0]) };
        assert!(!*inclusive, "`..` is exclusive");
    }

    #[test]
    fn a_method_on_a_parenthesized_range_is_a_list_for_head() {
        let prog = program("for i in (0..3).reverse() { i; } 0");
        assert!(matches!(&prog.block.stmts[0], Stmt::ForEach { list, .. } if matches!(**list, Expr::Method { .. })));
    }

    /// Each compound token records its operator; `=` records none.
    #[test]
    fn a_compound_assignment_records_its_operator() {
        let op_of = |src: &str| {
            let prog = program(src);
            let Stmt::Assign { op, .. } = &prog.block.stmts[1] else { panic!("{:?}", prog.block.stmts[1]) };
            *op
        };
        assert_eq!(op_of("let mut x = 1; x %= 2; x"), Some(BinOp::Mod));
        assert_eq!(op_of("let mut x = 1; x += 2; x"), Some(BinOp::Add));
        assert_eq!(op_of("let mut x = 1; x -= 2; x"), Some(BinOp::Sub));
        assert_eq!(op_of("let mut x = 1; x *= 2; x"), Some(BinOp::Mul));
        assert_eq!(op_of("let mut x = 1; x /= 2; x"), Some(BinOp::Div));
        assert_eq!(op_of("let mut x = 1; x = 2; x"), None);
    }

    /// A compound assignment's spans are a plain one's: the target alone, and the statement to its `;`.
    #[test]
    fn a_compound_assignment_spans_its_target_and_statement() {
        let src = "let mut x = 1; x += 2; x";
        let prog = program(src);
        let Stmt::Assign { target_span, span, .. } = &prog.block.stmts[1] else { panic!("{:?}", prog.block.stmts[1]) };
        assert_eq!(&src[target_span.start..target_span.end], "x");
        assert_eq!(&src[span.start..span.end], "x += 2;");
    }
}

#[cfg(test)]
mod match_tests {
    use super::*;

    fn program(src: &str) -> Program {
        let (program, diags) = parse(src);
        assert!(diags.is_empty(), "{src}: {diags:?}");
        program.expect("parses")
    }

    /// The arms of the `match` that is `src`'s tail.
    fn arms(src: &str) -> Vec<MatchArm> {
        let p = program(src);
        let Some(Expr::Match { arms, .. }) = p.block.tail.as_deref() else { panic!("no match tail") };
        arms.clone()
    }

    fn only_error(src: &str) -> Diagnostic {
        let (_, diags) = parse(src);
        assert_eq!(diags.len(), 1, "{src}: {diags:?}");
        diags.into_iter().next().unwrap()
    }

    #[test]
    fn each_pattern_form_parses_with_its_span() {
        let src = "match t { _ => 0, x => 1, 3 => 2, true => 3, 'c' => 4, \"ab\" => 5, (a, b) => 6, [] => 7, \
                   [a, b] => 8, [a, ..] => 9, [a, t @ ..] => 10, 1 | 2 => 11, (1) => 12 }";
        let arms = arms(src);
        let slices: Vec<&str> = arms.iter().map(|a| &src[a.pattern.span.start..a.pattern.span.end]).collect();
        assert_eq!(
            slices,
            ["_", "x", "3", "true", "'c'", "\"ab\"", "(a, b)", "[]", "[a, b]", "[a, ..]", "[a, t @ ..]", "1 | 2", "1"]
        );
        let kinds: Vec<&PatternKind> = arms.iter().map(|a| &a.pattern.kind).collect();
        assert_eq!(kinds[0], &PatternKind::Wildcard);
        assert_eq!(kinds[1], &PatternKind::Binding("x".into()));
        assert_eq!(kinds[2], &PatternKind::Nat(3));
        assert_eq!(kinds[3], &PatternKind::Bool(true));
        assert_eq!(kinds[4], &PatternKind::Char('c'));
        assert!(matches!(kinds[5], PatternKind::Str(chars) if chars.iter().map(|c| c.0).collect::<String>() == "ab"));
        assert!(matches!(kinds[6], PatternKind::Tuple(parts) if parts.len() == 2));
        assert!(matches!(kinds[7], PatternKind::List { items, tail: None } if items.is_empty()));
        assert!(matches!(kinds[8], PatternKind::List { items, tail: None } if items.len() == 2));
        assert!(
            matches!(kinds[9], PatternKind::List { items, tail: Some(ListRest { binding: None, .. }) } if items.len() == 1)
        );
        let PatternKind::List { tail: Some(rest), .. } = kinds[10] else { panic!("a rest") };
        let binding = rest.binding.as_ref().expect("`t @ ..` binds `t`");
        assert_eq!((binding.name.as_str(), &src[binding.span.start..binding.span.end]), ("t", "t"));
        assert_eq!(&src[rest.span.start..rest.span.end], "t @ ..");
        assert!(matches!(kinds[11], PatternKind::Or(alts) if alts.len() == 2));
        assert_eq!(kinds[12], &PatternKind::Nat(1), "`(p)` is `p`");
    }

    #[test]
    fn an_arm_takes_a_guard_and_its_comma_is_optional_after_a_braced_body() {
        let src = "match n { x if x > 1 => { x } 0 => if true { 1 } else { 2 } y => match y { _ => 3 } _ => 4 }";
        let arms = arms(src);
        assert_eq!(arms.len(), 4);
        assert!(matches!(arms[0].guard, Some(Expr::Binary { .. })));
        assert!(arms[1..].iter().all(|a| a.guard.is_none()));
        assert_eq!(&src[arms[0].span.start..arms[0].span.end], "x if x > 1 => { x }");
        // A trailing comma after the last arm is accepted too.
        assert_eq!(super::match_tests::arms("match n { _ => 1, }").len(), 1);
        assert_eq!(
            only_error("match n { 0 => 1 _ => 2 }").message,
            "expected `,` or `}` after a `match` arm",
            "an expression body ends at a comma"
        );
    }

    #[test]
    fn a_statement_match_ends_in_a_semicolon_as_an_if_does() {
        let p = program("match 1 { _ => 2 }; 3");
        assert!(matches!(p.block.stmts[0], Stmt::Expr(Expr::Match { .. })));

        let p = program("(match 0 { _ => {} }) let x = 1; x");
        assert!(
            matches!(p.block.stmts.as_slice(), [Stmt::Expr(Expr::Match { .. }), Stmt::Let { name, .. }] if name == "x")
        );
    }

    #[test]
    fn let_takes_a_pattern_per_part() {
        let p = program("let (a, (b, c)) = t; a");
        let Stmt::LetPat { pattern: Pattern { kind: PatternKind::Tuple(parts), .. }, .. } = &p.block.stmts[0] else {
            panic!("a tuple let")
        };
        assert_eq!(parts[0].kind, PatternKind::Binding("a".into()));
        assert!(matches!(&parts[1].kind, PatternKind::Tuple(inner) if inner.len() == 2));
        assert_eq!(p.block.stmts[0].span(), Span::new(0, 20));
    }

    #[test]
    fn a_name_at_a_pattern_spans_both() {
        let src = "match n { a @ b @ (1 | 2) => 1, (n @ (x, _), 'a'..='z') => 2, [f @ -3..4, r @ ..] => 3 }";
        let arms = arms(src);
        let slice = |s: Span| &src[s.start..s.end];
        let PatternKind::As { pattern, name, name_span } = &arms[0].pattern.kind else { panic!("a name") };
        assert_eq!((name.as_str(), slice(*name_span)), ("a", "a"));
        assert_eq!(slice(arms[0].pattern.span), "a @ b @ (1 | 2)", "past the `)` that groups the alternatives");
        assert!(matches!(&pattern.kind, PatternKind::As { pattern, .. } if matches!(pattern.kind, PatternKind::Or(_))));
        let PatternKind::Tuple(parts) = &arms[1].pattern.kind else { panic!("a tuple") };
        assert_eq!(slice(parts[0].span), "n @ (x, _)");
        let PatternKind::Range { start, end, inclusive: true } = &parts[1].kind else { panic!("a range") };
        assert_eq!((start.value, slice(start.span)), (RangeValue::Char('a'), "'a'"));
        assert_eq!((end.value, slice(end.span)), (RangeValue::Char('z'), "'z'"));
        let PatternKind::List { items, tail: Some(rest) } = &arms[2].pattern.kind else { panic!("a list") };
        assert!(matches!(rest.binding, Some(RestBinding { .. })));
        let PatternKind::Range { start, end, inclusive: false } = &items[0].under_ats().kind else { panic!("a range") };
        assert_eq!((start.value, slice(start.span)), (RangeValue::Int(-3), "-3"));
        assert_eq!((end.value, slice(end.span)), (RangeValue::Nat(4), "4"));
    }

    /// `name @ p` lists its name first, where it is written.
    #[test]
    fn a_name_before_its_pattern_is_the_first_it_binds() {
        let arms = arms("match n { n @ (a, m @ [b, c @ ..]) => 1 }");
        let names: Vec<&str> = arms[0].pattern.bindings().into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["n", "a", "m", "b", "c"]);
    }

    #[test]
    fn each_match_parse_error_has_its_message() {
        assert_eq!(only_error("match 1 { }").message, "a `match` needs at least one arm");
        assert_eq!(only_error("match xs { [.., a] => 1 }").message, "`..` must come last in a list pattern");
        assert_eq!(only_error("match xs { [t @ .., a] => 1 }").message, "`..` must come last in a list pattern");
        assert_eq!(only_error("match xs { | 1 => 1 }").message, "expected a pattern");
        assert_eq!(only_error("match xs { 1 if => 1 }").message, "expected an expression");
        assert_eq!(only_error("match xs { (1,) => 1 }").message, "a tuple pattern needs two or more parts");
    }

    #[test]
    fn a_grouped_braced_arm_body_may_omit_its_comma_but_still_takes_a_call() {
        let src = "match 0 { 0 => ({ 1 }) _ => 0 }";
        assert_eq!(arms(src).len(), 2);
        assert_eq!(
            only_error("match 0 { 0 => ({ 1 }) (x) => 2, _ => 3 }").message,
            "expected `,` or `}` after a `match` arm"
        );
    }

    #[test]
    fn a_deep_pattern_is_refused_rather_than_overflowing() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                for (open, close) in [("[", "]"), ("(", ", _)"), ("(_, ", ")"), ("[(_ | (", "))]")] {
                    let src = format!("match t {{ {}x{} => 1 }}", open.repeat(2000), close.repeat(2000));
                    assert_eq!(only_error(&src).message, "pattern nested too deeply");
                }
            })
            .expect("spawn")
            .join()
            .expect("no stack overflow");
    }
}

#[cfg(test)]
mod enum_tests {
    use super::*;

    fn program(src: &str) -> Program {
        let (program, diags) = parse(src);
        assert!(diags.is_empty(), "{src}: {diags:?}");
        program.expect("parses")
    }

    /// The first diagnostic `src` parses to, as its message and the text under its span.
    fn first_error(src: &str) -> (String, String) {
        let (_, diags) = parse(src);
        let d = diags.first().unwrap_or_else(|| panic!("{src} should not parse"));
        (d.message.clone(), src[d.span.start..d.span.end].to_string())
    }

    fn text(src: &str, span: Span) -> &str {
        &src[span.start..span.end]
    }

    #[test]
    fn a_declaration_reads_its_parameters_and_variants_with_spans() {
        let src = "enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>), } 0";
        let prog = program(src);
        let Stmt::SumType { name, name_span, type_params, variants, span } = &prog.block.stmts[0] else {
            panic!("{:?}", prog.block.stmts[0])
        };
        assert_eq!((name.as_str(), text(src, *name_span)), ("Tree", "Tree"));
        assert_eq!(type_params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["T"]);
        let shape: Vec<(&str, &str, usize)> =
            variants.iter().map(|v| (v.name.as_str(), text(src, v.span), v.fields.len())).collect();
        assert_eq!(shape, [("Leaf", "Leaf", 0), ("Node", "Node", 3)]);
        assert_eq!(text(src, variants[1].fields[0].span), "Tree<T>");
        assert_eq!(text(src, *span), "enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>), }");
    }

    #[test]
    fn an_empty_declaration_parses_for_the_type_checker_to_refuse() {
        let prog = program("enum Void {} 0");
        assert!(matches!(&prog.block.stmts[0], Stmt::SumType { variants, .. } if variants.is_empty()));
    }

    #[test]
    fn a_path_is_an_atom_with_each_name_s_span() {
        let src = "Tree :: Node(Tree::Leaf, 1, Tree::Leaf)";
        let prog = program(src);
        let Some(Expr::Call { callee, args, .. }) = prog.block.tail.as_deref() else { panic!("{:?}", prog.block.tail) };
        let Expr::Qualified { ty, ty_span, variant, variant_span, span } = &**callee else { panic!("{callee:?}") };
        assert_eq!((ty.as_str(), variant.as_str()), ("Tree", "Node"));
        assert_eq!((text(src, *ty_span), text(src, *variant_span)), ("Tree", "Node"));
        assert_eq!(text(src, *span), "Tree :: Node");
        assert_eq!(text(src, args[0].span()), "Tree::Leaf");
        // A path binds as an atom: a method call and a projection reach it whole.
        let prog = program("Option::None.f()");
        assert!(
            matches!(prog.block.tail.as_deref(), Some(Expr::Method { recv, .. }) if matches!(**recv, Expr::Qualified { .. }))
        );
    }

    #[test]
    fn a_malformed_variant_or_path_says_what_is_wrong() {
        assert_eq!(
            first_error("enum A { B() } 0"),
            ("a variant with no fields is written without parentheses".to_string(), "()".to_string())
        );
        let three = ("a path names a type and one of its variants".to_string(), "::".to_string());
        assert_eq!(first_error("A::B::C"), three);
        assert_eq!(first_error("::B"), three);
        assert_eq!(
            first_error("Option::<Nat>::None"),
            ("type arguments are not written in a path; annotate the binding".to_string(), "<".to_string())
        );
    }

    #[test]
    fn parse_unary_neg_precedence_and_min() {
        let expr = |src: &str| {
            let prog = program(src);
            assert!(prog.block.stmts.is_empty(), "expected a single tail expression");
            *prog.block.tail.expect("expected a tail expression")
        };
        match &expr("-5.abs()") {
            Expr::Neg { operand, .. } => match operand.as_ref() {
                Expr::Method { recv, name, args, .. } => {
                    assert!(matches!(recv.as_ref(), Expr::Nat { value: 5, .. }));
                    assert_eq!(name, "abs");
                    assert!(args.is_empty());
                }
                other => panic!("expected Method inside Neg, got {other:?}"),
            },
            other => panic!("expected Neg, got {other:?}"),
        }
        match &expr("(-5).abs()") {
            Expr::Method { recv, name, args, .. } => {
                assert!(
                    matches!(recv.as_ref(), Expr::Neg { operand, .. } if matches!(operand.as_ref(), Expr::Nat { value: 5, .. }))
                );
                assert_eq!(name, "abs");
                assert!(args.is_empty());
            }
            other => panic!("expected Method, got {other:?}"),
        }
        match &expr("- -3") {
            Expr::Neg { operand, .. } => {
                assert!(
                    matches!(operand.as_ref(), Expr::Neg { operand, .. } if matches!(operand.as_ref(), Expr::Nat { value: 3, .. }))
                );
            }
            other => panic!("expected Neg(Neg(3)), got {other:?}"),
        }
        match &expr("break -1") {
            Expr::Break { value: Some(value), .. } => {
                assert!(
                    matches!(value.as_ref(), Expr::Neg { operand, .. } if matches!(operand.as_ref(), Expr::Nat { value: 1, .. }))
                );
            }
            other => panic!("expected Break(Some(Neg(1))), got {other:?}"),
        }
        match &expr("return -1") {
            Expr::Return { value: Some(value), .. } => {
                assert!(
                    matches!(value.as_ref(), Expr::Neg { operand, .. } if matches!(operand.as_ref(), Expr::Nat { value: 1, .. }))
                );
            }
            other => panic!("expected Return(Some(Neg(1))), got {other:?}"),
        }
        match &expr("-9223372036854775808") {
            Expr::Neg { operand, .. } => {
                assert!(matches!(operand.as_ref(), Expr::Nat { value: 9_223_372_036_854_775_808, .. }));
            }
            other => panic!("expected Neg(Nat(1<<63)), got {other:?}"),
        }
        let prog = program("match x { -9223372036854775808 => 1, _ => 0 }");
        match prog.block.tail.as_deref() {
            Some(Expr::Match { arms, .. }) => {
                assert!(matches!(arms[0].pattern.kind, PatternKind::Int(i64::MIN)));
            }
            other => panic!("expected Match, got {other:?}"),
        }
        let (bad, diags) = parse("match x { -9223372036854775809 => 1, _ => 0 }");
        assert!(bad.is_none());
        assert_eq!(diags[0].message, "integer literal `-9223372036854775809` is out of range for `Int`");

        let (parsed, diags) = parse_full("-(-x)");
        assert!(diags.is_empty(), "{diags:?}");
        let printed = crate::printer::print(&parsed.expect("clean parse"));
        assert!(!printed.contains("--"), "printed `{printed}` must not form `--`");
        match &expr(&printed) {
            Expr::Neg { operand, .. } => {
                assert!(
                    matches!(operand.as_ref(), Expr::Neg { operand, .. } if matches!(operand.as_ref(), Expr::Var { name, .. } if name == "x"))
                );
            }
            other => panic!("round-tripped `{printed}` as {other:?}"),
        }

        let deep = format!("{}1", "-".repeat((MAX_PARSE_DEPTH + 10) as usize));
        let (parsed, diags) = parse(&deep);
        assert!(parsed.is_none());
        assert_eq!(diags[0].message, "expression nested too deeply");
    }
}
