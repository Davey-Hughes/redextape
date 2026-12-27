//! Printer for the mini-language: a parsed program plus its trivia back to canonical text.
//!
//! `redextape fmt` is exactly `print ∘ parse` (spec §7.2), so EVERY line break below is this module's
//! choice and none of it is recovered from the author's layout. That is what makes comment placement
//! a decision rather than bookkeeping.
//!
//! TWO SHAPES THE AST DOES NOT CARRY, both re-derived here:
//!
//!   * **Parentheses.** `(1 + 2) * 3` and `1 + 2 * 3` are different trees and the same token set minus
//!     two bytes. `expr_prec` re-adds exactly the parens the binding powers require.
//!   * **Nothing about the left spine's depth.** `parse_binary_inner` climbs precedence in a loop, so
//!     `a + b + c + …` nests as deep as the chain is long while the parser recurses once. `ast.rs`'s
//!     hand-written iterative `Drop` exists for that shape and records that the recursive version
//!     aborts the process; a recursive printer would abort on the same input. `binary_chain` and
//!     `postfix_chain` walk their spines iteratively. Everything else recurses, bounded by the
//!     parser's own `MAX_PARSE_DEPTH`.

use std::borrow::Borrow;
use std::collections::HashSet;

use crate::ast::{
    BinOp, Block, CastTarget, ExitLabel, Expr, FieldInit, IfLetElse, IntConstItem, Label, MatchArm, MatchForm, Message,
    Param, Pattern, PatternKind, Program, RangeEnd, RangeValue, Stmt, TypeExpr, TypeExprKind, TypeParam, Variant,
};
use crate::parser::Parsed;
use crate::span::Span;
use crate::token::Comment;

/// Column budget, matching this repo's `rustfmt.toml` `max_width`.
///
/// MEASURED IN BYTES, not display columns: every comparison against it goes through `col()`, which is
/// `out.len() - line_start`. A non-ASCII comment therefore spends more of the budget than it occupies
/// on screen — a line of two-byte characters is cut at 60 of them, in a comment or a literal alike.
/// Stated rather than fixed, because a grapheme-aware width would be a second measurement to keep in
/// step with the first.
///
/// **THIS IS THE DEFAULT, NOT THE RULE, AND IT IS BOTH OF THOSE WORDS THAT MATTER.** A caller may
/// choose another width through `print_with_width`, so a reader who meets this constant learns what
/// an un-parameterized `print` uses and nothing about what any given output is bounded by. It is
/// also not a bound at the default: `tests/format_properties.rs`'s
/// `no_line_exceeds_the_budget_except_the_three_documented_constructs` enumerates three constructs
/// that overrun it and pins each with an input that does.
pub const MAX_WIDTH: usize = 120;

/// Spaces per nesting level — rustfmt's default `tab_spaces`.
const INDENT: usize = 4;

/// A list element whose printed form is wider than this forces one-per-line instead of fill.
/// rustfmt's `short_array_element_width_threshold` default. `examples/rustfmt_calibration_probe.rs`
/// is what confirms or moves it; it is written down so the probe has something to disagree with.
const SHORT_ELEMENT: usize = 10;

/// Binding power of an expression in operand position: the operator's own for a `Binary`, zero for a
/// `Lambda` (its body is greedy, so it always parenthesises inside an operator), `NOT_BP` for a `!`,
/// and above every operator for anything else.
const ATOM_BP: u8 = 7;

/// Binding power of a prefix `!`: above every infix operator and below `ATOM_BP`, as the parser reads
/// it between the infix levels and the postfix calls. So `!(a + b)` keeps its parens, a `!` heading a
/// postfix chain prints as `(!a).m()`, and `!a.m()` and `!!a` need none.
const NOT_BP: u8 = 6;

/// Everything a speculative print can mutate that must be undone if the attempt is discarded — see
/// `Printer::mark`/`Printer::rewind`. The question for a field belonging here is never "is this a byte
/// offset into `out`?" (test-only `visited_len` is not); it is "does this need to rewind?" — if a print
/// inside a `mark`/`rewind` window can write it for real, the answer is yes.
///
/// `next` is on `Mark` because `bracketed` guards its own inline attempt with `must_break`, so THAT path
/// never flushes a comment during speculation — but `postfix_chain` has no such guard. Its inline
/// attempt calls `args` -> `bracketed` on each argument list, and if ONE of those holds a comment,
/// `bracketed` takes `must_break`, breaks vertically, and `vertical_rows` -> `open_line` ->
/// `flush_before` advances `next` and writes real output — inside a window `postfix_chain` may still
/// discard. Without `next` on `Mark`, a `rewind` there leaves the cursor already past those comments;
/// the reprint that follows starts looking from `next` onward and never sees them again. They are not
/// misplaced, they are gone.
#[derive(Clone, Copy)]
struct Mark {
    out_len: usize,
    line_start: usize,
    last_end: usize,
    next: usize,
    /// Saved length of `Printer::visited`, mirroring `out_len`: rewound by truncating back to a length
    /// rather than restoring a cloned snapshot, for the same reason `out` is truncated rather than
    /// replaced.
    #[cfg(test)]
    visited_len: usize,
}

struct Printer<'a> {
    /// The string every span in the tree indexes into. Blank lines are read back out of it rather
    /// than recorded, which is why the trivia list holds comments only.
    src: &'a str,
    /// Sorted by start offset and non-overlapping with any token, which is what lets `next` be a
    /// single forward cursor rather than a search.
    comments: &'a [Comment],
    /// Index into `comments` of the next comment not yet emitted.
    next: usize,
    out: String,
    /// Byte index in `out` at which the current line starts. The column is `out.len() - line_start`.
    line_start: usize,
    /// Nesting level, in units of `INDENT`.
    level: usize,
    /// The line budget this printer is working to. `MAX_WIDTH` unless a caller chose otherwise —
    /// see that constant's doc for why it is a budget rather than a bound at any value.
    width: usize,
    /// End offset of the last item written — construct OR comment. Gaps measure from here, so a
    /// comment sitting between two statements does not swallow the blank line on one side of it and
    /// invent one on the other.
    last_end: usize,
    /// How many enclosing inline attempts are in progress, all of which discard their output if a
    /// newline appears in it. NOT on `Mark`: it is a balanced counter that each attempt restores by
    /// its own decrement, so it is never in the wrong state at a `rewind`.
    ///
    /// The cost this exists for is exponential. An inline attempt that contains a construct which
    /// breaks is doomed — a newline inside it is exactly what disqualifies it — so printing that
    /// construct's broken form in full is work the enclosing `rewind` throws away. Do it at every
    /// level of a nested construct and each level costs two full prints of the level below. With this
    /// counter each doomed attempt stops at the first newline its own depth produces.
    ///
    /// Correctness rests on one invariant: `speculating` is incremented ONLY around an attempt that
    /// unconditionally discards its output when a newline appears in it. So an abort is never
    /// observable — some ancestor is guaranteed to rewind it and reprint, and that reprint runs with
    /// the counter one lower, until the outermost print runs at zero and prints for real.
    speculating: usize,
    /// Whether a struct literal printed here must take parentheses, as the parser's flag of the same
    /// name says: in the head of an `if`, `while`, `for` or `match`, outside any bracket. So must whatever
    /// else `takes_a_heads_brace`.
    no_struct: bool,
    /// Where in `out` the value of the `break` being printed starts, or `usize::MAX` outside one. A labelled
    /// `loop` that starts there takes parentheses: a label after `break` is the one it leaves. Not on `Mark`:
    /// the `break` that sets it restores it.
    break_value: usize,
    /// `Stmt::LetElse::ended_ifs` of each `let … else` begun, whose `;`s its `else` block cannot be read back without.
    ended_ifs: HashSet<Span>,
    /// Test-only count of `expr_prec` entries: the unit of work a discarded inline attempt repeats.
    /// DELIBERATELY NOT ON `Mark` — a rewind discards the OUTPUT of a speculative print, and what this
    /// counts is that the print happened at all. It is the only way to assert `speculating`'s
    /// guarantee without a wall-clock timer, whose failure mode for a regression here is a test run
    /// that never finishes rather than one that fails.
    #[cfg(test)]
    prints: usize,
    /// Node spans in visit order. Test-only: the whole trivia design rests on this sequence being
    /// non-decreasing, and a field is how that gets asserted without a second traversal to disagree
    /// with the first. Rewound alongside `out` by `Printer::rewind` — see `Mark`'s doc.
    #[cfg(test)]
    visited: Vec<Span>,
}

impl<'a> Printer<'a> {
    fn new(src: &'a str, comments: &'a [Comment]) -> Self {
        Printer::with_width(src, comments, MAX_WIDTH)
    }

    fn with_width(src: &'a str, comments: &'a [Comment], width: usize) -> Self {
        Printer {
            src,
            comments,
            next: 0,
            out: String::new(),
            line_start: 0,
            level: 0,
            last_end: 0,
            speculating: 0,
            no_struct: false,
            break_value: usize::MAX,
            ended_ifs: HashSet::new(),
            width,
            #[cfg(test)]
            prints: 0,
            #[cfg(test)]
            visited: Vec::new(),
        }
    }

    /// Current column: bytes since the last `newline`. BYTES, not display columns — see `MAX_WIDTH`,
    /// which this is compared against.
    fn col(&self) -> usize {
        self.out.len() - self.line_start
    }

    fn newline(&mut self) {
        self.out.push('\n');
        self.line_start = self.out.len();
    }

    /// Close the open line, if one is open. A no-op at column 0, which is the state every caller is
    /// in immediately after a comment was flushed, since `flush_before` writes its own terminating
    /// newline (§7's forced break, made structural).
    ///
    /// The forced break is not a caller's obligation. Each site below wants "the next thing starts
    /// on a fresh line", and pushing a newline is correct only while nothing else could have ended
    /// the line first; `flush_before` can, so an unconditional push would double up. Asking the
    /// buffer is not the same obligation restated: forgetting `end_line` merges two lines the
    /// printer chose to separate, while forgetting an unconditional newline merges a line into a
    /// `//` and changes the program.
    fn end_line(&mut self) {
        if self.col() != 0 {
            self.newline();
        }
    }

    /// Is everything printed since `mark` still a candidate for the inline form — within the width
    /// budget AND unbroken?
    ///
    /// `col()` alone is not the question: a nested construct can break internally on its own overrun,
    /// which leaves a short FINAL line even though the attempt was never one line. Accepting that
    /// gives the half-broken hybrid — one element vertical, everything around it still inline — which
    /// is not a shape rustfmt produces at this repo's settings.
    ///
    /// `line_start > mark.out_len` is the O(1) spelling of "a newline was written since the mark":
    /// `newline()` sets `line_start = out.len()`, so it can only exceed a length captured earlier if
    /// one ran in between.
    ///
    /// Monotone, which is what lets a caller stop the moment it goes false: absent a newline the
    /// buffer only grows, so the column only rises, and a newline cannot be unwritten.
    fn fits_inline_since(&self, mark: Mark) -> bool {
        self.col() <= self.width && self.line_start <= mark.out_len
    }

    /// Called by every construct that is about to print a form containing a newline. Inside an
    /// enclosing inline attempt that form is already discarded work, so emit the one newline that
    /// tells the caller its attempt failed and return without printing it. See `speculating`.
    fn abort_if_speculating(&mut self) -> bool {
        if self.speculating == 0 {
            return false;
        }
        self.newline();
        true
    }

    /// Capture every field a speculative print can write, so a discarded attempt leaves none of them
    /// describing text `out` no longer contains.
    ///
    /// THE RULE, and it is the whole of this doc: a site that saves a position to possibly truncate
    /// back to MUST go through `mark`/`rewind` rather than a bare `self.out.len()`, and a field added
    /// to `Printer` must be asked "can a print between `mark` and `rewind` write this for real?" —
    /// never "is it a byte offset?". `Mark` holds the five present fields; its doc states the rule they
    /// share and the reasoning for `next`. Their symptoms are all different, which is why the
    /// question and not the pattern is what carries: a `col()` underflow (`line_start`), a blank line
    /// measured against text that was thrown away (`last_end`), a visit order that goes backwards
    /// (`visited`), and comments consumed by a print that never shipped (`next`).
    fn mark(&self) -> Mark {
        Mark {
            out_len: self.out.len(),
            line_start: self.line_start,
            last_end: self.last_end,
            next: self.next,
            #[cfg(test)]
            visited_len: self.visited.len(),
        }
    }

    /// Undo everything printed since `mark`, restoring `out`, `line_start`, `last_end`, `next`, and
    /// (test-only) `visited` to that point.
    fn rewind(&mut self, mark: Mark) {
        self.out.truncate(mark.out_len);
        self.line_start = mark.line_start;
        self.last_end = mark.last_end;
        self.next = mark.next;
        #[cfg(test)]
        self.visited.truncate(mark.visited_len);
    }

    fn indent(&mut self) {
        for _ in 0..self.level * INDENT {
            self.out.push(' ');
        }
    }

    /// Record that a node is being visited. The body is test-only; the call sites are not, so the
    /// visit order asserted by the tests is the order production printing actually uses.
    // `self` is genuinely unused once the `#[cfg(test)]` push is compiled out, in a non-test build.
    // This allow is PERMANENT: `visit`'s body stays `#[cfg(test)]`-gated indefinitely, so `self` is
    // unused in every non-test build for good.
    #[allow(clippy::unused_self)]
    fn visit(&mut self, span: Span) {
        #[cfg(test)]
        self.visited.push(span);
        let _ = span;
    }

    fn expr(&mut self, e: &Expr) {
        self.expr_prec(e, 0);
    }

    /// Print `e`, wrapping it in parens when its binding power is below `min_bp` or a head cannot hold it bare.
    fn expr_prec(&mut self, e: &Expr, min_bp: u8) {
        #[cfg(test)]
        {
            self.prints += 1;
        }
        if bp_of(e) < min_bp || (self.no_struct && takes_a_heads_brace(e)) {
            self.out.push('(');
            self.allowing_struct(|p| p.expr_prec(e, 0));
            self.out.push(')');
            return;
        }
        self.visit(e.span());
        match e {
            Expr::Nat { value, .. } => self.out.push_str(&value.to_string()),
            Expr::Bool { value, .. } => self.out.push_str(if *value { "true" } else { "false" }),
            Expr::Char { value, .. } => {
                self.out.push('\'');
                crate::escape::write_code(&mut self.out, u64::from(*value), '\'');
                self.out.push('\'');
            }
            Expr::Str { chars, .. } => {
                self.out.push('"');
                for (c, _) in chars {
                    crate::escape::write_code(&mut self.out, u64::from(*c), '"');
                }
                self.out.push('"');
            }
            // Only the rxC front-end builds one, and C is not formatted: its name stands for it.
            Expr::Var { name, .. } | Expr::IntConst { name, .. } => self.out.push_str(name),
            Expr::Qualified { ty, variant, .. } => {
                self.out.push_str(ty);
                self.out.push_str("::");
                self.out.push_str(variant);
            }
            Expr::Binary { .. } => self.binary_chain(e),
            Expr::List { items, span } => self.list(items, *span),
            Expr::Tuple { items, span } => self.bracketed('(', ')', items, *span),
            // redextape has no `::`, so the rxML front-end's cons prints as the prelude call it lowers to.
            Expr::Cons { head, tail, .. } => {
                self.out.push_str("$cons(");
                self.expr_prec(head, 0);
                self.out.push_str(", ");
                self.expr_prec(tail, 0);
                self.out.push(')');
            }
            // Recursive, unlike `postfix_chain`: the parser charges each projection a level of
            // `MAX_PARSE_DEPTH`, so a chain of them is as deep as any other nesting.
            Expr::Project { recv, index, .. } => {
                self.expr_prec(recv, ATOM_BP);
                self.out.push('.');
                self.out.push_str(&index.to_string());
            }
            // Recursive for the same reason: the parser charges each field read a level.
            Expr::Field { recv, name, .. } => {
                self.expr_prec(recv, ATOM_BP);
                self.out.push('.');
                self.out.push_str(name);
            }
            Expr::RecordLit { name, name_span, fields, base, span, .. } => {
                self.record_lit(name, *name_span, fields, base.as_deref(), *span);
            }
            Expr::Lambda { params, body, .. } => {
                self.out.push('|');
                param_list(&mut self.out, params);
                self.out.push_str("| ");
                // Here and in Rust the value of a `return` in a closure is read as if in no head.
                if matches!(body.as_ref(), Expr::Return { value: Some(_), .. }) {
                    self.allowing_struct(|p| p.expr_prec(body, 0));
                } else {
                    self.expr_prec(body, 0);
                }
            }
            Expr::Call { .. } | Expr::Method { .. } | Expr::Match { form: MatchForm::Question(_), .. } => {
                self.postfix_chain(e);
            }
            Expr::Block { block, .. } => self.braced(block),
            Expr::Loop { label, body, .. } => self.loop_block(label.as_ref(), body),
            Expr::If { cond, then_blk, else_blk, else_if, .. } => {
                self.if_chain(cond, then_blk, else_blk.as_ref(), *else_if);
            }
            // Echo the source verbatim. Unreachable through `format`, which never sees a recovered
            // tree — written as a real echo so a formatter for broken files has the mechanism
            // rather than a crash. `self.src` is `&'a str`, so binding it out first keeps the
            // borrow off `&mut self`; see `comment_text`'s doc for the same pattern. Only the rxML parser
            // builds an `Annotated`, and only redextape formats.
            Expr::Error { span } | Expr::Annotated { span, .. } => {
                let text = self.src.get(span.start..span.end).unwrap_or("");
                self.out.push_str(text);
            }
            Expr::Not { .. } | Expr::Neg { .. } | Expr::Cast { .. } => self.unary(e),
            Expr::Fail { message, span } => {
                let msg = message_expr(message);
                self.fault_args("panic", &[&msg], *span, span.end);
            }
            Expr::Continue { label, .. } => self.exit("continue", label.as_ref(), None),
            Expr::Break { label, value, .. } => self.exit("break", label.as_ref(), value.as_deref()),
            Expr::Return { value, .. } => self.exit("return", None, value.as_deref()),
            Expr::Match { scrutinee, arms, form: MatchForm::IfLet(fallback), .. } => {
                self.if_let_chain(scrutinee, arms, *fallback);
            }
            Expr::Match { scrutinee, arms, span, .. } => self.match_arms(scrutinee, arms, *span),
            Expr::Range { start, end, inclusive, .. } => self.range(start, end, *inclusive),
        }
    }

    fn unary(&mut self, e: &Expr) {
        match e {
            Expr::Not { operand, .. } => {
                self.out.push('!');
                self.expr_prec(operand, NOT_BP);
            }
            // `--x`, which rustfmt makes of `- -x` too: redextape has no `--`, and parentheses would cost
            // each level of a run two levels of `MAX_PARSE_DEPTH` where the source paid one.
            Expr::Neg { operand, .. } => {
                self.out.push('-');
                self.expr_prec(operand, NOT_BP);
            }
            Expr::Cast { target, operand, .. } => {
                self.out.push_str(match target {
                    CastTarget::Int => "(int)",
                    CastTarget::Nat => "(nat)",
                });
                self.expr_prec(operand, NOT_BP);
            }
            _ => {}
        }
    }

    /// `break`, `continue` or `return`, the label it names and its value.
    fn exit(&mut self, keyword: &str, label: Option<&ExitLabel>, value: Option<&Expr>) {
        self.out.push_str(keyword);
        if let Some(ExitLabel { label, .. }) = label {
            self.out.push(' ');
            self.out.push_str(&label.name);
        }
        if let Some(value) = value {
            self.out.push(' ');
            let start = if keyword == "break" { self.out.len() } else { usize::MAX };
            let outer = std::mem::replace(&mut self.break_value, start);
            self.expr_prec(value, 0);
            self.break_value = outer;
        }
    }

    /// `'name: ` before a loop that has a label.
    fn loop_label(&mut self, label: Option<&Label>) {
        if let Some(label) = label {
            self.out.push_str(&label.name);
            self.out.push_str(": ");
        }
    }

    /// `loop { … }` and its label, in parentheses where the label would read as the one a `break` names.
    fn loop_block(&mut self, label: Option<&Label>, body: &Block) {
        let grouped = label.is_some() && self.out.len() == self.break_value;
        if grouped {
            self.out.push('(');
        }
        self.loop_label(label);
        self.out.push_str("loop ");
        self.braced(body);
        if grouped {
            self.out.push(')');
        }
    }

    /// Run `f` with `no_struct` set to `head`, then restore it.
    fn with_no_struct(&mut self, head: bool, f: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.no_struct, head);
        f(self);
        self.no_struct = outer;
    }

    /// Print the head of an `if`, `while`, `for` or `match`: see `no_struct`.
    fn head(&mut self, e: &Expr) {
        self.with_no_struct(true, |p| p.expr_prec(e, 0));
    }

    fn allowing_struct(&mut self, f: impl FnOnce(&mut Self)) {
        self.with_no_struct(false, f);
    }

    /// `P { x: 1, y, ..base }` on one line when it fits and holds no comment, as `bracketed` decides,
    /// and otherwise one field per line, each ending in a comma but the base, which Rust forbids one.
    fn record_lit(&mut self, name: &str, name_span: Span, fields: &[FieldInit], base: Option<&Expr>, span: Span) {
        self.out.push_str(name);
        let open = self.outside_comments(name_span.end, '{').unwrap_or(name_span.end);
        let region = Span::new(open, span.end);
        let must_break = self.contains_comment(region);
        if fields.is_empty() && base.is_none() && !must_break {
            self.out.push_str(" {}");
            return;
        }
        let outer = std::mem::replace(&mut self.no_struct, false);
        if !must_break {
            let mark = self.mark();
            self.speculating += 1;
            self.out.push_str(" { ");
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    self.out.push_str(", ");
                }
                self.field_init(f);
            }
            if let Some(base) = base {
                if !fields.is_empty() {
                    self.out.push_str(", ");
                }
                self.out.push_str("..");
                self.expr_prec(base, 0);
            }
            self.out.push_str(" }");
            self.speculating -= 1;
            if self.fits_inline_since(mark) {
                self.no_struct = outer;
                return;
            }
            self.rewind(mark);
        }
        if !self.abort_if_speculating() {
            self.out.push_str(" {");
            self.level += 1;
            for (i, f) in fields.iter().enumerate() {
                self.open_line(f.name_span.start, i == 0);
                self.field_init(f);
                self.out.push(',');
                self.last_end = f.value.span().end.max(f.name_span.end);
                let upto =
                    fields.get(i + 1).map_or_else(|| base.map_or(span.end, |b| b.span().start), |n| n.name_span.start);
                self.flush_before(upto.min(self.next_boundary(&f.value)), false);
            }
            if let Some(base) = base {
                self.open_line(base.span().start, fields.is_empty());
                self.out.push_str("..");
                self.expr_prec(base, 0);
                self.last_end = base.span().end;
            }
            // With no field and no base, `last_end` is the end of the last item written before the literal:
            // `first` keeps the gap from there to the comment from counting as a blank line the author left.
            self.flush_before(span.end, fields.is_empty() && base.is_none());
            self.level -= 1;
            self.end_line();
            self.indent();
            self.out.push('}');
        }
        self.no_struct = outer;
    }

    /// One field of a struct literal: `x: e`, or `x` for the shorthand.
    fn field_init(&mut self, f: &FieldInit) {
        self.out.push_str(&f.name);
        if !f.shorthand {
            self.out.push_str(": ");
            self.expr_prec(&f.value, 0);
        }
    }

    /// `match scrutinee {`, one arm per line, `}` at the keyword's indent. A `match` always breaks, as
    /// a block does, so an enclosing inline attempt holding one is doomed before it prints.
    ///
    /// An arm ends in a comma unless its body is a block, an `if` or a `match`, which end in their own
    /// `}`: rustfmt's spelling, and the parser accepts both. Comments are placed as `vertical_rows`
    /// places them, one arm standing for one element.
    fn match_arms(&mut self, scrutinee: &Expr, arms: &[MatchArm], span: Span) {
        if self.abort_if_speculating() {
            return;
        }
        self.out.push_str("match ");
        self.head(scrutinee);
        self.out.push_str(" {");
        self.level += 1;
        for (i, arm) in arms.iter().enumerate() {
            self.open_line(arm.span.start, i == 0);
            self.pattern(&arm.pattern);
            // Inside the braces, whatever head the `match` stands in.
            self.allowing_struct(|p| {
                if let Some(guard) = &arm.guard {
                    p.out.push_str(" if ");
                    p.expr_prec(guard, 0);
                }
                p.out.push_str(" => ");
                p.expr_prec(&arm.body, 0);
            });
            // A braced body needs no comma, except before a pattern that opens with `(` or `-`: the parser
            // would read `{ .. } (a, b)` as a call and `{ .. } -1` as a subtraction, so the comma keeps the
            // output reparsing as written.
            let braced =
                matches!(arm.body, Expr::Block { .. } | Expr::If { .. } | Expr::Match { .. } | Expr::Loop { .. })
                    && !arm.body.is_question();
            if !braced || arms.get(i + 1).is_some_and(|next| joins_a_braced_body(&next.pattern)) {
                self.out.push(',');
            }
            self.last_end = arm.span.end;
            let line_end = self
                .src
                .get(arm.span.end..)
                .and_then(|rest| rest.find('\n'))
                .map_or(self.src.len(), |off| arm.span.end + off);
            let upto = arms.get(i + 1).map_or(span.end, |n| n.span.start);
            self.flush_before(upto.min(line_end), false);
        }
        // Comments between the last arm and `}` stay inside the braces, at the arms' indent.
        self.flush_before(span.end, false);
        self.level -= 1;
        self.end_line();
        self.indent();
        self.out.push('}');
    }

    /// A pattern, inline, as `pattern` writes it.
    fn pattern(&mut self, p: &Pattern) {
        pattern(&mut self.out, p);
    }

    /// `start..end` or `start..=end`, unspaced as rustfmt prints a range. Each bound prints at `||`'s
    /// binding power, so an operator chain stays bare and a range or a lambda as a bound takes parens.
    fn range(&mut self, start: &Expr, end: &Expr, inclusive: bool) {
        let bound = bp_of_op(BinOp::Or);
        self.expr_prec(start, bound);
        self.out.push_str(if inclusive { "..=" } else { ".." });
        self.expr_prec(end, bound);
    }

    /// `keyword(items)` for a fault spelled `keyword` that starts at `at.start`, its arguments broken as a
    /// call's are. `close` bounds the search for the `)`: just past it for `panic`, the `;` for `assert`.
    /// `bracketed`'s region runs from the paren after the keyword through that `)`. It is generic over
    /// `Borrow<Expr>` so an `assert`'s condition passes by reference: cloning a `Binary` chain into an
    /// owned slice would recurse once per link.
    fn fault_args(&mut self, keyword: &str, items: &[&Expr], at: Span, close: usize) {
        self.out.push_str(keyword);
        let open = self.open_paren_after(at.start + keyword.len());
        let end = self.close_paren_before(close);
        self.bracketed('(', ')', items, Span::new(open, end));
    }

    /// A left-nested `Binary` run at one precedence level, printed without recursing down the spine.
    ///
    /// The spine is collected only while the left child's binding power is at least the parent's —
    /// which is exactly when no parens are needed — so a precedence drop ends the run and recurses
    /// once. There are five precedence levels, so that recursion is bounded by five, not by the
    /// chain's length.
    fn binary_chain(&mut self, e: &Expr) {
        let Expr::Binary { op, .. } = e else { return };
        let bp = bp_of_op(*op);
        let mut spine: Vec<(BinOp, &Expr)> = Vec::new();
        let mut cur = e;
        while let Expr::Binary { op: o, lhs, rhs, .. } = cur {
            if bp_of_op(*o) != bp {
                break;
            }
            spine.push((*o, rhs.as_ref()));
            cur = lhs.as_ref();
        }
        spine.reverse();
        // `cur` is the leftmost operand of the run. Left-associative: the left side accepts equal
        // binding power, the right side does not.
        self.expr_prec(cur, bp);
        for (o, rhs) in spine {
            self.out.push(' ');
            self.out.push_str(op_text(o));
            self.out.push(' ');
            self.expr_prec(rhs, bp + 1);
        }
    }

    /// The links of the chain that ends at `e`, first link first, and the expression they start from.
    fn postfix_links<'e>(&self, e: &'e Expr) -> (&'e Expr, Vec<Link<'e>>) {
        let mut links: Vec<Link<'_>> = Vec::new();
        let mut cur = e;
        loop {
            match cur {
                Expr::Call { callee, args, span } => {
                    let prev_end = callee.span().end;
                    let start = self.open_paren_after(prev_end);
                    let connector = self.contains_comment(Span::new(prev_end, start));
                    links.push(Link::Call(args, Span::new(start, span.end), connector));
                    cur = callee.as_ref();
                }
                Expr::Method { recv, name, args, span, .. } => {
                    let prev_end = recv.span().end;
                    let start = self.open_paren_after(prev_end);
                    let connector = self.contains_comment(Span::new(prev_end, start));
                    links.push(Link::Method(name, args, Span::new(start, span.end), connector));
                    cur = recv.as_ref();
                }
                Expr::Match { scrutinee, form: MatchForm::Question(mark), .. } => {
                    let connector = self.contains_comment(Span::new(scrutinee.span().end, mark.start));
                    links.push(Link::Question(*mark, connector));
                    cur = scrutinee.as_ref();
                }
                _ => break,
            }
        }
        links.reverse();
        (cur, links)
    }

    /// A left-nested run of calls, method calls and `?`s, printed without recursing down the spine.
    fn postfix_chain(&mut self, e: &Expr) {
        let (cur, links) = self.postfix_links(e);
        // A field called directly keeps its parentheses: `p.f(1)` reads as the method `f` on `p`.
        let base_bp = if matches!(cur, Expr::Field { .. }) && matches!(links.first(), Some(Link::Call(..))) {
            ATOM_BP + 1
        } else {
            ATOM_BP
        };
        // ONLY `.method(…)` LINKS ARE BREAKABLE FOR WIDTH. `f(1)(2)` has nowhere to put a newline
        // just because it is long, so a chain of plain calls stays on one line however wide it gets —
        // the same class of exception as §6.6's binary chains, and named here rather than discovered.
        // `breakable` gates the width-driven, one-link-per-line vertical form below; it does NOT gate
        // whether a connector comment gets flushed — see `has_connector_comment`, where a comment
        // forces a real newline regardless of whether the chain can also break for width.
        let breakable = links.iter().any(|l| matches!(l, Link::Method(..)));
        // A connector comment forces a break regardless of width: it sits between two links, outside
        // every argument list's own region, so no `bracketed` call below ever sees it and the fit
        // check has no way to know it exists. This applies to EVERY chain, breakable or not — `//`
        // runs to end of line no matter how many links follow it, so a chain of plain calls needs the
        // flush exactly as much as a method chain does. Gated on `breakable`, the flush would skip a
        // chain of plain calls: such a chain never reaches the vertical loop, and the comment would
        // drift to whatever flush point up the tree ran next — landing inside a LATER link's own
        // parentheses whenever that link broke for its own reasons, not merely "lost."
        let has_connector_comment = links.iter().any(|l| l.has_connector_comment());
        // The attempt is skipped, not made and discarded, when a comment has already decided the
        // outcome — the same discipline `bracketed` applies to `must_break`.
        if !has_connector_comment {
            let mark = self.mark();
            // COUNTED ONLY WHEN `breakable`. A non-breakable chain has no vertical form to fall back
            // to, so this is not an attempt at all — whatever it prints is KEPT, including an argument
            // list that broke internally, and a nested construct must not abort inside it.
            self.speculating += usize::from(breakable);
            // A `Binary`, `Not` or `Lambda` base would re-parse as something else without parens:
            // `|x| x (1)` reads the call as part of the lambda body, and `!a.m()` calls `m` on `a`.
            self.expr_prec(cur, base_bp);
            let mut fits_inline = self.fits_inline_since(mark);
            for link in &links {
                // Stop as soon as the attempt is doomed — `fits_inline_since` is monotone. Gated on
                // `breakable` because a non-breakable chain keeps what it prints and must finish.
                if breakable && !fits_inline {
                    break;
                }
                match *link {
                    Link::Call(args, region, _) => self.args(args, region),
                    Link::Method(name, args, region, _) => {
                        self.out.push('.');
                        self.out.push_str(name);
                        self.args(args, region);
                    }
                    Link::Question(..) => self.out.push('?'),
                }
                fits_inline = self.fits_inline_since(mark);
            }
            self.speculating -= usize::from(breakable);
            if !breakable || fits_inline {
                return;
            }
            self.rewind(mark);
        }
        if self.abort_if_speculating() {
            return;
        }
        self.expr_prec(cur, base_bp);
        self.last_end = cur.span().end;
        self.level += 1;
        for link in &links {
            // Flush a connector comment now, BEFORE this link's own newline below ends the previous
            // line — the same ordering `flush_before`'s doc requires for a trailing comment to land on
            // the line it trails rather than the one after it.
            self.flush_before(link.region().start, false);
            match *link {
                Link::Call(args, region, _) => {
                    // A plain `Call` link glues to whatever the previous link printed — there is
                    // nowhere in `f(1)(2)` to put a newline for width, so it never opens a line of its
                    // own. The one exception is not remembered here: `flush_before` has already ended
                    // the line if it emitted a connector comment, so column 0 is the signal, and all
                    // that is left to decide is the indent.
                    if self.col() == 0 {
                        self.indent();
                    }
                    self.args(args, region);
                }
                Link::Method(name, args, region, _) => {
                    self.end_line();
                    self.indent();
                    self.out.push('.');
                    self.out.push_str(name);
                    self.args(args, region);
                }
                Link::Question(..) => {
                    if self.col() == 0 {
                        self.indent();
                    }
                    self.out.push('?');
                }
            }
            self.last_end = link.region().end;
        }
        self.level -= 1;
    }

    fn list(&mut self, items: &[Expr], span: Span) {
        self.bracketed('[', ']', items, span);
    }

    fn args(&mut self, args: &[Expr], region: Span) {
        self.bracketed('(', ')', args, region);
    }

    /// A bracketed, comma-separated element sequence.
    ///
    /// Prints the inline form, and truncates back to `mark` when it overruns. That reuses ONE
    /// traversal rather than adding a measuring printer beside the real one — the
    /// "second parallel implementation" shape `analysis.rs`'s module doc treats as a defect rather
    /// than a style choice.
    ///
    /// Lists and argument lists use the same fill/vertical decision: under this project's
    /// `use_small_heuristics = "Max"`, rustfmt fills a short-element argument list exactly like an
    /// array, at the identical `SHORT_ELEMENT` width threshold (the "long argument list" case in
    /// `examples/rustfmt_calibration_probe.rs`). So there is one rule here, not one per caller.
    ///
    /// `region` is the span `must_break` tests for a comment: the bracket-to-bracket range, NOT a
    /// range reconstructed from `items`. A range built from `items.first().span().start ..
    /// items.last().span().end` misses a comment sitting between a bracket and its nearest element —
    /// which then prints on the (never-flushing) inline path and resurfaces far away, at the next
    /// flush point. Each caller derives `region` from the AST span it already carries, not from the
    /// elements:
    ///   * `Expr::List` and `Expr::Tuple` — `span` already runs bracket-to-bracket; passed straight through. A tuple
    ///     pattern recovers both parens, with `open_paren_after` and `close_paren_after`.
    ///   * `Expr::Call` and `Expr::Method` — the open paren's offset is NOT in the AST, so `postfix_chain`
    ///     recovers it with `open_paren_after(prev_end)` and passes `open_paren .. span.end`.
    ///
    /// A `region` starting at the callee's or receiver's end would not be harmless: the zone between
    /// one link's end and the next link's `(` is exactly where a connector comment sits, so
    /// `xs.first(1) // note` would put the comment inside `.second`'s region, force `.second`'s
    /// argument list to break, and print it after `.second`'s `(`. `postfix_chain`'s `Link` doc
    /// cross-references this list.
    fn bracketed<E: Borrow<Expr>>(&mut self, open: char, close: char, items: &[E], region: Span) {
        self.allowing_struct(|p| p.bracketed_inner(open, close, items, region));
    }

    fn bracketed_inner<E: Borrow<Expr>>(&mut self, open: char, close: char, items: &[E], region: Span) {
        // A COMMENT ANYWHERE INSIDE FORCES THE BREAK, and the inline attempt is skipped rather than
        // made and discarded: `//` runs to end of line, so an inline form holding a comment is not an
        // ugly candidate to measure, it is a different program.
        //
        // Computed before the empty case: `[ // inside\n]` and `f( // inside\n)` hold a comment and
        // have no elements, so an early return for them would skip §7's forced break for exactly the
        // constructs whose entire content is the comment. It would escape its own brackets and
        // reattach to whatever flushed next (`"let xs = []; // inside"`), which the anchoring property
        // sees as depth 1 dropping to 0.
        let must_break = self.contains_comment(region);
        if items.is_empty() {
            self.out.push(open);
            if must_break {
                // `first = true`: nothing is kept just inside a bracket, exactly as for `{`.
                self.level += 1;
                let flushed = self.flush_before(region.end, true);
                self.level -= 1;
                // GUARDED ON WHAT WAS ACTUALLY EMITTED, not on `must_break` alone: indenting with
                // nothing flushed would push four columns of whitespace between `open` and `close`
                // with nothing between them to justify it.
                if flushed {
                    self.indent();
                }
            }
            self.out.push(close);
            return;
        }
        let mark = self.mark();
        if !must_break {
            self.out.push(open);
            self.speculating += 1;
            let mut fits = true;
            for (i, item) in items.iter().enumerate() {
                let item: &Expr = item.borrow();
                if i > 0 {
                    self.out.push_str(", ");
                }
                self.expr_prec(item, 0);
                // Stop as soon as the attempt is doomed: `fits_inline_since` is monotone, so it
                // cannot recover, and every further element is a full print the `rewind` below
                // discards.
                if !self.fits_inline_since(mark) {
                    fits = false;
                    break;
                }
            }
            self.speculating -= 1;
            if fits {
                self.out.push(close);
                // The close bracket is the one character the loop could not account for.
                if self.col() <= self.width {
                    return;
                }
            }
            self.rewind(mark);
        }
        // This construct is about to write newlines. If an enclosing attempt is in progress it will
        // discard them, so say so and stop rather than printing a whole subtree to be thrown away.
        if self.abort_if_speculating() {
            return;
        }
        // Fill packs several elements per row, which puts a trailing comment mid-row. Vertical rows
        // are the only shape that can carry one, so a comment rules fill out.
        let fill = !must_break && items.iter().all(|item| width_of(item.borrow()) <= SHORT_ELEMENT);
        self.out.push(open);
        self.level += 1;
        if fill {
            self.fill_rows(items);
        } else {
            // `region.end` is THIS construct's own closing bracket — see `vertical_rows`'s `close`
            // parameter for why the last element's flush needs it.
            self.vertical_rows(items, true, region.end);
        }
        self.level -= 1;
        self.end_line();
        self.indent();
        self.out.push(close);
    }

    /// As many elements per row as fit, `", "`-separated, ending in a trailing comma: rustfmt adds
    /// one after the final element even in fill mode, same as vertical mode (the "long list of short
    /// elements" case in `examples/rustfmt_calibration_probe.rs`).
    ///
    /// Reserves one extra column beyond the element itself: breaking a row appends a single `,` to
    /// terminate it, so a row that were allowed to pack all the way to `MAX_WIDTH` would overflow by
    /// that comma the moment the *next* element doesn't fit. `+ 1` here keeps every row a byte short
    /// of the edge so the comma always lands inside budget — the same margin that leaves room for the
    /// unconditional trailing comma appended after the loop below.
    fn fill_rows<E: Borrow<Expr>>(&mut self, items: &[E]) {
        self.newline();
        self.indent();
        for (i, item) in items.iter().enumerate() {
            let item: &Expr = item.borrow();
            if i > 0 {
                // `saturating_add`: `width_of` returns `usize::MAX` as its own-line sentinel, and
                // plain `+` would overflow on it. Unreachable today — `fill` requires every element
                // `<= SHORT_ELEMENT` — but this keeps it that way if `fill`'s predicate ever loosens.
                if self.col().saturating_add(width_of(item)).saturating_add(3) > self.width {
                    self.out.push(',');
                    self.newline();
                    self.indent();
                } else {
                    self.out.push_str(", ");
                }
            }
            self.expr_prec(item, 0);
        }
        self.out.push(',');
    }

    /// One element per row, each comma-terminated.
    ///
    /// `i == 0` is the `first` flag, not `false`. §5's "no blank line just inside a brace" is
    /// implemented for `{` by `block_body` and `program` threading their own loop flag; hardcoding
    /// `false` here would leave `open_line` measuring the gap from the end of the last item written
    /// before the construct to the first element's start, a range that crosses the `[` or `(` and the
    /// newline after it, so a list broken across lines below another statement would gain a blank line
    /// just inside its own bracket.
    ///
    /// `close` is the construct's own closing bracket offset (`bracketed`'s `region.end`), not derived
    /// from `items`. It alone bounds the last element's flush, so every comment left before the bracket
    /// stays inside it: one trailing the element on its row, one on a line of its own below it at the
    /// elements' indent. §17.7: a flush past this construct's own `]` or `)` would pull in a later
    /// construct's comment.
    fn vertical_rows<E: Borrow<Expr>>(&mut self, items: &[E], trailing_comma: bool, close: usize) {
        for (i, item) in items.iter().enumerate() {
            let item: &Expr = item.borrow();
            self.open_line(item.span().start, i == 0);
            self.expr_prec(item, 0);
            if trailing_comma || i + 1 < items.len() {
                self.out.push(',');
            }
            self.last_end = item.span().end;
            // The next element's `open_line` flushes what this leaves. The last element has no next one,
            // so everything up to `close` is flushed here.
            let upto = items.get(i + 1).map_or(close, |n| n.borrow().span().start.min(self.next_boundary(item)));
            self.flush_before(upto, false);
        }
    }

    /// The end of the line `item` ends on, in the ORIGINAL source.
    ///
    /// `get` rather than indexing — a span end that is not a char boundary would panic on a slice,
    /// and the no-panic-on-user-input rule holds here as everywhere else.
    fn next_boundary(&self, item: &Expr) -> usize {
        let end = item.span().end;
        self.src.get(end..).and_then(|rest| rest.find('\n')).map_or(self.src.len(), |off| end + off)
    }

    /// `{` on the current line, body indented, `}` at the introducer's indent. Leaves the cursor
    /// immediately after `}` so `} else {` can continue on the same line.
    fn braced(&mut self, block: &Block) {
        // A block ALWAYS breaks — `block_body` opens a line for every item and `}` gets its own —
        // so an enclosing inline attempt holding one is doomed before the body is printed at all.
        if self.abort_if_speculating() {
            return;
        }
        self.out.push('{');
        self.level += 1;
        self.allowing_struct(|p| p.block_body(block));
        self.level -= 1;
        self.end_line();
        self.indent();
        self.out.push('}');
    }

    /// `if let p = e { A }` and its `else`, from the two arms the parser made: what the `_` arm holds is
    /// the `else` block, the next link of the chain, or nothing.
    fn if_let_chain(&mut self, scrutinee: &Expr, arms: &[MatchArm], fallback: IfLetElse) {
        let [found, miss] = arms else { unreachable!("an `if let` has its pattern's arm and the fallback") };
        self.out.push_str("if ");
        self.let_head(&found.pattern, scrutinee);
        self.out.push(' ');
        self.expr(&found.body);
        match fallback {
            IfLetElse::None => {}
            IfLetElse::Block | IfLetElse::If => {
                self.out.push_str(" else ");
                self.expr(&miss.body);
            }
        }
    }

    /// `let p = e` at the head of an `if let` or `while let`. A `&&` or `||` outside every parenthesis
    /// does not parse there, so a scrutinee holding one keeps its parentheses.
    fn let_head(&mut self, pattern: &Pattern, scrutinee: &Expr) {
        self.out.push_str("let ");
        self.pattern(pattern);
        self.out.push_str(" = ");
        let bare =
            is_lazy(scrutinee) || matches!(scrutinee, Expr::Range { start, end, .. } if is_lazy(start) || is_lazy(end));
        if bare {
            self.out.push('(');
            self.allowing_struct(|p| p.expr_prec(scrutinee, 0));
            self.out.push(')');
        } else {
            self.head(scrutinee);
        }
    }

    fn if_chain(&mut self, cond: &Expr, then_blk: &Block, else_blk: Option<&Block>, else_if: bool) {
        self.out.push_str("if ");
        self.head(cond);
        self.out.push(' ');
        self.braced(then_blk);
        let Some(else_blk) = else_blk else { return };
        self.out.push_str(" else ");
        // The printer prints what was written: `else if` when the source wrote it, and `else { if … }`
        // braced otherwise, NOT collapsed the way rustfmt would. A braced else can hold comments and
        // statements beside its `if`, and the parser's `else_if` flag is what tells the two apart.
        match else_blk.tail.as_deref() {
            Some(nested) if else_if => self.expr(nested),
            _ => self.braced(else_blk),
        }
    }
}

/// Printed width of one element, standalone.
///
/// Printed alone rather than sliced out of the inline attempt: elements are separated by `", "`
/// there, and an element's own text can contain `", "` too, so splitting the string would mis-measure
/// any list holding a call or a nested list.
fn width_of(item: &Expr) -> usize {
    let mut probe = Printer::new("", &[]);
    // The probe speculates from its first byte. This measurement is only ever compared against
    // `SHORT_ELEMENT`, and an element that cannot render on one line is not short by any reading —
    // so there is nothing to learn from printing its broken form, and printing it re-does the
    // caller's own work once per nesting level, which is the cost `speculating` exists to remove.
    probe.speculating = 1;
    probe.expr_prec(item, 0);
    if probe.line_start > 0 { usize::MAX } else { probe.out.len() }
}

/// A fault's message as the string literal it was written as, for `bracketed` to print and measure.
/// Every character takes the literal's span: only the printer reads this, and it reads the characters.
fn message_expr(m: &Message) -> Expr {
    Expr::Str { chars: m.text.chars().map(|c| (c, m.span)).collect(), span: m.span }
}

/// One link of a `postfix_chain`.
#[derive(Clone, Copy)]
enum Link<'a> {
    // The `Span` is the argument region passed to `bracketed` — see its doc comment for how
    // each variant derives one. The `bool` is whether a comment sits in the CONNECTOR zone
    // ahead of this link — between the previous link's true end and this link's own `(` — which
    // `region` deliberately excludes (see `bracketed`'s doc) but which still has to be noticed
    // by SOMETHING, or it is silently dropped rather than merely misattributed.
    Call(&'a [Expr], Span, bool),
    Method(&'a str, &'a [Expr], Span, bool),
    // Its region is the `?` itself.
    Question(Span, bool),
}
impl Link<'_> {
    fn region(self) -> Span {
        match self {
            Link::Call(_, r, _) | Link::Method(_, _, r, _) | Link::Question(r, _) => r,
        }
    }
    fn has_connector_comment(self) -> bool {
        match self {
            Link::Call(_, _, c) | Link::Method(_, _, _, c) | Link::Question(_, c) => c,
        }
    }
}

/// Whether `e`, bare in a head, would be read otherwise, here or in Rust: a struct literal, a `return` with no value,
/// an exit whose value starts with the `{` that would open the body, or an exit or a closure that ends in an operand
/// which takes that `{`.
fn takes_a_heads_brace(e: &Expr) -> bool {
    match e {
        Expr::RecordLit { .. } | Expr::Return { value: None, .. } => true,
        Expr::Return { value: Some(value), .. } | Expr::Break { value: Some(value), .. } => {
            starts_with_brace(value) || end_takes_brace(e)
        }
        Expr::Lambda { .. } => end_takes_brace(e),
        _ => false,
    }
}

/// Whether the operand that the exit or closure `e` ends in would take a `{` after it. This parser reads a closure's
/// body, and Rust's an exit's value, as if it stood in no head, so what counts is which of the two the operand is in.
fn end_takes_brace(e: &Expr) -> bool {
    let (mut in_exit, mut in_closure, mut returned) = (false, false, false);
    let mut e = e;
    while let Some(last) = last_operand(e) {
        in_exit |= matches!(e, Expr::Return { .. } | Expr::Break { .. });
        returned |= in_closure && matches!(e, Expr::Return { .. });
        in_closure |= matches!(e, Expr::Lambda { .. });
        e = last;
    }
    match e {
        Expr::Var { .. } | Expr::Return { value: None, .. } | Expr::Break { value: None, .. } => true,
        // Both read what a closure's `return` gives as if in no head.
        Expr::RecordLit { .. } => !returned,
        // Only Rust has a literal that a path can start.
        Expr::Qualified { .. } => in_exit,
        // It takes no value, so in a closure's body the `{` is an error.
        Expr::Continue { .. } => in_closure,
        _ => false,
    }
}

/// Whether `e` prints with a `{` first: a block's, or that of the operand it starts with.
fn starts_with_brace(e: &Expr) -> bool {
    let mut e = e;
    loop {
        let (first, min_bp) = match e {
            Expr::Block { .. } => return true,
            // `postfix_chain` prints `(p.f)(1)`.
            Expr::Call { callee, .. } if matches!(callee.as_ref(), Expr::Field { .. }) => return false,
            Expr::Binary { op, lhs, .. } => (lhs, bp_of_op(*op)),
            Expr::Range { start, .. } => (start, bp_of_op(BinOp::Or)),
            Expr::Call { callee: first, .. }
            | Expr::Method { recv: first, .. }
            | Expr::Project { recv: first, .. }
            | Expr::Field { recv: first, .. }
            | Expr::Match { scrutinee: first, form: MatchForm::Question(_), .. } => (first, ATOM_BP),
            _ => return false,
        };
        if bp_of(first) < min_bp {
            return false;
        }
        e = first;
    }
}

/// The operand `e` ends in, unless that one prints in parentheses.
fn last_operand(e: &Expr) -> Option<&Expr> {
    let (last, min_bp) = match e {
        Expr::Lambda { body, .. } => (body, 0),
        Expr::Return { value: Some(value), .. } | Expr::Break { value: Some(value), .. } => (value, 0),
        Expr::Binary { op, rhs, .. } => (rhs, bp_of_op(*op) + 1),
        Expr::Range { end, .. } => (end, bp_of_op(BinOp::Or)),
        Expr::Not { operand, .. } | Expr::Neg { operand, .. } => (operand, NOT_BP),
        _ => return None,
    };
    (bp_of(last) >= min_bp).then_some(last.as_ref())
}

/// Whether `e` is a `&&` or `||`, which a scrutinee and a `let … else`'s value take only in parentheses.
fn is_lazy(e: &Expr) -> bool {
    matches!(e, Expr::Binary { op: BinOp::And | BinOp::Or, .. })
}

/// Whether `e`, printed outside every bracket and head, ends in a `}`: its own, or that of the operand it
/// ends in, unless that one prints in parentheses. Iterative, as a chain ends in as many operands as it nests.
fn ends_in_brace(e: &Expr) -> bool {
    let mut e = e;
    while let Some(last) = last_operand(e) {
        e = last;
    }
    matches!(
        e,
        Expr::Block { .. }
            | Expr::If { .. }
            | Expr::Loop { .. }
            | Expr::RecordLit { .. }
            | Expr::Match { form: MatchForm::Match | MatchForm::IfLet(_), .. }
    )
}

fn bp_of(e: &Expr) -> u8 {
    match e {
        Expr::Binary { op, .. } => bp_of_op(*op),
        Expr::Not { .. } | Expr::Neg { .. } | Expr::Cast { .. } => NOT_BP,
        // A lambda body runs as far as it can, and a range binds below every operator.
        Expr::Lambda { .. } | Expr::Range { .. } => 0,
        // An open `if` takes no operator, call or method after it, so in any of those it parenthesises.
        Expr::If { .. } | Expr::Match { .. } if e.is_open_if() => 0,
        // `return` and `break` take the rest as their value, or with none would take the operator after
        // them.
        #[allow(clippy::match_same_arms)]
        Expr::Return { .. } | Expr::Break { .. } => 0,
        // `continue (1)` and `continue.m()` are not a call or method on `continue`, so those keep their parens.
        #[allow(clippy::match_same_arms)]
        Expr::Continue { .. } => NOT_BP,
        _ => ATOM_BP,
    }
}

/// Mirrors `parser::infix_op`'s binding powers. The two tables are pinned against each other by
/// `binding_powers_match_the_parser` below, because a printer that disagrees with its parser about
/// precedence emits programs that mean something else.
fn bp_of_op(op: BinOp) -> u8 {
    match op {
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 3,
        BinOp::Add | BinOp::Sub | BinOp::Concat => 4,
        BinOp::Mul | BinOp::Div | BinOp::Mod => 5,
        BinOp::Or => 1,
        BinOp::And => 2,
    }
}

pub(crate) fn op_text(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::Concat => "^",
        BinOp::And => "&&",
        BinOp::Or => "||",
    }
}

impl<'a> Printer<'a> {
    /// True when the author left at least one blank line between `prev_end` and `next_start`.
    /// Total: a reversed or out-of-range pair reads as no blank line rather than panicking.
    fn blank_between(&self, prev_end: usize, next_start: usize) -> bool {
        self.src.get(prev_end..next_start).is_some_and(|gap| gap.matches('\n').count() >= 2)
    }

    /// Comment text with trailing whitespace trimmed. A CRLF line ending leaves a `\r` inside the
    /// span (see `token::Comment`), and rustfmt trims trailing space; both are this one call.
    ///
    /// Returns `&'a str` — tied to `src`, not to `&self` — so the borrow does not overlap the `&mut
    /// self` writes `flush_before` makes right after reading it; eliding the lifetime here ties the
    /// return to `&self` instead and that borrow does span those writes.
    fn comment_text(&self, c: Comment) -> &'a str {
        self.src.get(c.span.start..c.span.end).unwrap_or("").trim_end()
    }

    /// Is there a comment, NOT YET EMITTED, anywhere inside `span`? A construct that holds one must
    /// break, because a comment printed mid-line would comment out the rest of that line.
    ///
    /// `self.next..` — CURSOR-BOUNDED, not a scan of every comment in the file. `span` is
    /// POSITION-based (bracket-to-bracket source offsets) while `self.next` is where printing actually
    /// stands; a comment already flushed still has a `span.start` inside some later sibling's range
    /// (the source doesn't know it moved), so an unbounded scan finds it there too and forces that
    /// sibling to break for a comment `flush_before` has already emitted elsewhere.
    fn contains_comment(&self, span: Span) -> bool {
        self.comments[self.next.min(self.comments.len())..]
            .iter()
            .any(|c| c.span.start >= span.start && c.span.start < span.end)
    }

    /// The offset of the first `(` at or after `from`, skipping any `(` that falls inside a comment —
    /// a comment's text can itself contain one (`xs // (\n.first(1)` is legal input), and a naive
    /// `str::find('(')` would land inside it and produce a region that is too wide in a different way.
    ///
    /// Used to recover a `Call`/`Method` argument list's own bracket-to-bracket span for `bracketed`'s
    /// `region` — see `bracketed`'s doc comment. The open bracket's offset is not stored in the AST.
    ///
    /// Total: falls back to `from` if no `(` is found before the end of `src`. That should be
    /// unreachable for a well-formed `Call`/`Method` (both always have an argument list), but the
    /// no-panic-on-user-input rule holds here as everywhere else, and `get` rather than indexing keeps
    /// it that way even if `from` is not a char boundary.
    fn open_paren_after(&self, from: usize) -> usize {
        self.outside_comments(from, '(').unwrap_or(from)
    }

    /// The offset just past the first `)` at or after `from` that no comment holds: where a tuple pattern's region
    /// ends, since the AST does not record its parens. Falls back to `from`, as `open_paren_after` does.
    fn close_paren_after(&self, from: usize) -> usize {
        self.outside_comments(from, ')').map_or(from, |at| at + 1)
    }

    /// The offset just past the last `)` before `end` that no comment holds: where an `assert`'s
    /// arguments end, since its span runs on to the `;`. Falls back to `end`, as `open_paren_after` does.
    fn close_paren_before(&self, end: usize) -> usize {
        let mut i = end;
        loop {
            let Some(at) = self.src.get(..i).and_then(|head| head.rfind(')')) else { return end };
            match self.comments.iter().find(|c| c.span.start <= at && at < c.span.end) {
                Some(c) => i = c.span.start,
                None => return at + 1,
            }
        }
    }

    /// The offset of the first `bracket` at or after `from` that no comment holds.
    fn outside_comments(&self, from: usize, bracket: char) -> Option<usize> {
        let mut i = from;
        loop {
            let off = self.src.get(i..)?.find(bracket)?;
            let candidate = i + off;
            match self.comments.iter().find(|c| c.span.start <= candidate && candidate < c.span.end) {
                Some(c) => i = c.span.end,
                None => return Some(candidate),
            }
        }
    }

    /// Emit every comment starting before `upto`.
    ///
    /// CALLED BEFORE THE PREVIOUS LINE IS TERMINATED, and that is what makes a trailing comment
    /// possible at all: a trailing comment's span starts after the preceding construct and before the
    /// next one, so the same cursor finds both kinds at the same moment. A flush that ran after the
    /// newline could only ever produce own-line comments.
    ///
    /// Emitting a comment always ends the line, and this function is what ends it. `//` runs to end of
    /// line, so anything written after one on the same line is inside it. §7 describes that as
    /// structural. The postcondition: if this returns `true`, `out` ends with a newline. Callers
    /// therefore ask `end_line()`/`col() == 0` rather than pushing a newline they may or may not need.
    ///
    /// Returns whether it emitted anything, which is what lets `open_line` tell "first thing in this
    /// block" from "first CONSTRUCT in this block, but a comment already opened it".
    fn flush_before(&mut self, upto: usize, first: bool) -> bool {
        let mut first = first;
        let mut emitted = false;
        while self.next < self.comments.len() && self.comments[self.next].span.start < upto {
            let c = self.comments[self.next];
            self.next += 1;
            if c.own_line {
                // Terminate the open line FIRST, then add the author's blank line on top of it. At
                // column 0 — an empty buffer, or the newline the previous comment in this same loop
                // wrote — there is no line to terminate, and terminating one that does not exist
                // would print a blank line above the file's first byte.
                self.end_line();
                if !first && self.blank_between(self.last_end, c.span.start) {
                    self.newline();
                }
                self.indent();
            } else if self.col() == 0 {
                // A comment the lexer classified as trailing, reached at column 0: the code it trails
                // in the SOURCE is not what precedes it in the OUTPUT — either nothing has been
                // printed yet, or the previous comment in this same loop already ended the line. It
                // opens its own line, so it takes the indent rather than a separating space.
                self.indent();
            } else {
                self.out.push(' ');
            }
            let text = self.comment_text(c);
            self.out.push_str(text);
            // §7 MADE STRUCTURAL. `//` runs to end of line, so anything written after a comment on the
            // same line is inside it — §7 calls that "the emit-comment path writes the newline itself,
            // not a case for a caller to remember", so it is written here, once. A caller left to
            // remember it can print an argument list straight onto a just-flushed comment, and
            // `f(1) // note\n(2)` then reparses with the `(2)` call gone.
            self.newline();
            // MONOTONE, never a plain assignment. A comment can start EARLIER in the source than text
            // already printed — a comment in a statement-interior position (between `=` and its value,
            // after `fn`, inside a parameter list) has no flush point of its own, so it is emitted at
            // the next one, by which time the whole statement is already in the buffer. A plain
            // `last_end = c.span.end` then moves the cursor BACKWARDS relative to `out`, and the next
            // `blank_between(last_end, …)` measures a gap that spans real code rather than whitespace —
            // inventing a blank line the author never wrote. Where such a comment RELOCATES to is a
            // separate question this design leaves open (see §17); the invented blank line is not.
            self.last_end = self.last_end.max(c.span.end);
            first = false;
            emitted = true;
        }
        emitted
    }

    /// Open the line for the item at `start`: flush any comments that precede it, then emit the blank
    /// line the author left, then the newline and indent for the item itself.
    ///
    /// `first` suppresses the blank line — nothing is kept just inside a brace or at file start.
    /// A comment flushed just now UNSUPPRESSES it: the comment has already opened the block, so a
    /// blank line between that comment and this construct is the author's and survives. The
    /// suppression must key off what THIS call emitted, not off the cursor's global position — a
    /// cursor that has passed any comment anywhere in the file is never at zero again, and using it
    /// as the test would let a blank line through just inside every brace after the file's first
    /// comment.
    fn open_line(&mut self, start: usize, first: bool) {
        let flushed = self.flush_before(start, first);
        // Order matters: terminate the open line first, then add the author's blank line on top.
        // `end_line` is conditional, so putting it second makes the blank line's own newline close
        // the open line and collapse the pair into one.
        self.end_line();
        if (!first || flushed) && self.blank_between(self.last_end, start) {
            self.newline();
        }
        self.indent();
    }
}

impl Printer<'_> {
    fn block_body(&mut self, block: &Block) {
        let mut first = true;
        for s in &block.stmts {
            self.open_line(s.span().start, first);
            first = false;
            self.stmt(s);
            self.last_end = s.span().end;
        }
        if let Some(tail) = block.tail.as_deref() {
            self.open_line(tail.span().start, first);
            self.expr(tail);
            self.last_end = tail.span().end;
        }
        // Comments between the last item and `}` belong inside the braces, at the body's indent. Pass
        // the loop's own `first` rather than hardcoding `false`: a block that is entirely comments (no
        // statements, no tail) never flips `first` to `false`, and hardcoding it here would suppress
        // that fact, leaking a blank line just inside the brace whenever the author left one.
        self.flush_before(block.span.end, first);
    }

    /// A `while`, or a `while let` as the parser builds one: a loop whose body is only the match of
    /// the head against the pattern, whose first arm holds the written body.
    fn while_stmt(&mut self, label: Option<&Label>, cond: &Expr, body: &Block) {
        self.loop_label(label);
        self.out.push_str("while ");
        if let (true, Some(Expr::Match { scrutinee, arms, form: MatchForm::WhileLet, .. })) =
            (body.stmts.is_empty(), body.tail.as_deref())
        {
            self.let_head(&arms[0].pattern, scrutinee);
            self.out.push(' ');
            self.expr(&arms[0].body);
        } else {
            self.head(cond);
            self.out.push(' ');
            self.braced(body);
        }
    }

    /// `let pattern = `, for the `let` statement at `span`.
    fn let_pattern(&mut self, pattern: &Pattern, span: Span) {
        self.out.push_str("let ");
        // A tuple of names and `_`s alone breaks as a tuple's parts do, so they go through
        // `bracketed` as the variables they spell. The region runs from the first `(` after `let`
        // to past the first `)` after the last name. Any other pattern prints inline, as an
        // arm's does.
        let parts = match &pattern.kind {
            PatternKind::Tuple(parts) => parts.as_slice(),
            _ => &[],
        };
        let names: Option<Vec<Expr>> = parts
            .iter()
            .map(|p| match &p.kind {
                PatternKind::Binding(name) => Some(Expr::Var { name: name.clone(), span: p.span }),
                PatternKind::Wildcard => Some(Expr::Var { name: "_".to_string(), span: p.span }),
                _ => None,
            })
            .collect();
        if let Some(names) = names.filter(|_| !parts.is_empty()) {
            let open = self.open_paren_after(span.start);
            let close = names.last().map_or(open, |p| self.close_paren_after(p.span().end));
            self.bracketed('(', ')', &names, Span::new(open, close));
        } else {
            self.binder(pattern);
        }
        self.out.push_str(" = ");
    }

    /// The pattern of a `let` or a `for`, which take alternatives only in parentheses.
    fn binder(&mut self, pattern: &Pattern) {
        if matches!(pattern.kind, PatternKind::Or(_)) {
            pattern_parts(&mut self.out, '(', ')', std::slice::from_ref(pattern));
        } else {
            self.pattern(pattern);
        }
    }

    /// `else ` after a `let`'s value that starts at `value` in `out`. As rustfmt has it, a value over several
    /// lines gives it a line of its own, unless the last of them is closing brackets alone at the `let`'s indent, and
    /// so does a value on one line where `else {` after it would reach the full width.
    fn let_else_keyword(&mut self, value: usize) {
        let last = self.out.get(self.line_start + self.level * INDENT..).unwrap_or("");
        let own_line = if self.line_start > value {
            !last.bytes().all(|b| b")]}".contains(&b))
        } else {
            self.col() + " else {".len() >= self.width
        };
        if own_line {
            self.newline();
            self.indent();
            self.out.push_str("else ");
        } else {
            self.out.push_str(" else ");
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        self.visit(s.span());
        match s {
            Stmt::Let { name, mutable, value, ty, .. } => {
                self.out.push_str(if *mutable { "let mut " } else { "let " });
                self.out.push_str(name);
                if let Some(ty) = ty {
                    self.out.push_str(": ");
                    type_expr(&mut self.out, ty);
                }
                self.out.push_str(" = ");
                self.expr_prec(value, 0);
                self.out.push(';');
            }
            Stmt::LetPat { pattern, value, span } => {
                self.let_pattern(pattern, *span);
                self.expr_prec(value, 0);
                self.out.push(';');
            }
            Stmt::LetElse { pattern, value, else_blk, ended_ifs, span, .. } => {
                self.ended_ifs.extend(ended_ifs);
                self.let_pattern(pattern, *span);
                // The parser refuses a `}` before `else` and a bare `&&` or `||`, and the tree does not record the
                // parentheses.
                let start = self.out.len();
                if ends_in_brace(value) || is_lazy(value) {
                    self.out.push('(');
                    self.expr_prec(value, 0);
                    self.out.push(')');
                } else {
                    self.expr_prec(value, 0);
                }
                self.let_else_keyword(start);
                self.braced(else_blk);
                self.out.push(';');
            }
            Stmt::Assign { target, path, value, op, .. } => {
                self.out.push_str(target);
                for field in path {
                    self.out.push('.');
                    self.out.push_str(&field.name);
                }
                self.out.push(' ');
                if let Some(op) = op {
                    self.out.push_str(op_text(*op));
                }
                self.out.push_str("= ");
                self.expr_prec(value, 0);
                self.out.push(';');
            }
            Stmt::Fn { name, params, body, type_params, ret, .. } => {
                fn_head(&mut self.out, name, type_params, params, ret.as_ref());
                self.out.push(' ');
                self.braced(body);
            }
            Stmt::While { label, cond, body, .. } => self.while_stmt(label.as_ref(), cond, body),
            Stmt::Expr(e) => {
                self.expr_prec(e, 0);
                // An open `if` ends at its `}`, but where an `else` block's type rests on the `;` after it. An `if`
                // with `else` keeps its `;`: a next statement starting `(` or `||` would otherwise continue it as
                // a call or an operator.
                if !e.is_open_if() || self.ended_ifs.contains(&e.span()) {
                    self.out.push(';');
                }
            }
            // Only the rxC front-end builds a `StepLoop`, and only redextape formats; its source text is the
            // answer that keeps this total.
            Stmt::Error { span } | Stmt::StepLoop { span, .. } => {
                let text = self.src.get(span.start..span.end).unwrap_or("");
                self.out.push_str(text);
            }
            Stmt::TypeAlias { name, target, .. } => self.type_alias(name, target),
            Stmt::For { label, var, start, end, inclusive, body, .. } => {
                self.loop_label(label.as_ref());
                self.out.push_str("for ");
                self.out.push_str(&var.name);
                self.out.push_str(" in ");
                self.with_no_struct(true, |p| p.range(start, end, *inclusive));
                self.out.push(' ');
                self.braced(body);
            }
            Stmt::ForEach { label, pattern, list, body, .. } => {
                self.loop_label(label.as_ref());
                self.out.push_str("for ");
                self.binder(pattern);
                self.out.push_str(" in ");
                self.head(list);
                self.out.push(' ');
                self.braced(body);
            }
            Stmt::Assert { cond, message, span } => {
                let msg = message.as_ref().map(message_expr);
                let items: Vec<&Expr> = std::iter::once(cond).chain(msg.as_ref()).collect();
                self.fault_args("assert", &items, *span, span.end);
                self.out.push(';');
            }
            Stmt::SumType { name, type_params: params, variants, span, .. } => {
                self.enum_type(name, params, variants, *span);
            }
            Stmt::RecordType { name, type_params: params, fields, span, .. } => {
                self.record_type(name, params, fields, *span);
            }
            // Only the rxC front-end builds one, and C is not formatted: written as C declares it.
            Stmt::IntConsts { name, items, .. } => self.int_consts(name.as_ref().map(|(n, _)| n.as_str()), items),
        }
    }

    fn type_alias(&mut self, name: &str, target: &TypeExpr) {
        type_alias(&mut self.out, name, target);
        self.out.push(';');
    }

    /// An rxC `enum` as C declares it, each enumerator with its value.
    fn int_consts(&mut self, name: Option<&str>, items: &[IntConstItem]) {
        self.out.push_str("enum ");
        if let Some(name) = name {
            self.out.push_str(name);
            self.out.push(' ');
        }
        self.out.push_str("{ ");
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                self.out.push_str(", ");
            }
            self.out.push_str(&item.name);
            self.out.push_str(" = ");
            self.out.push_str(&item.value.to_string());
        }
        self.out.push_str(" };");
    }

    /// An `enum`'s body: `{ A, B(T) }` on the declaration's line when it fits and holds no comment, and otherwise
    /// one variant to a line, each with a trailing comma, a comment kept before the variant it precedes.
    fn enum_type(&mut self, name: &str, params: &[TypeParam], variants: &[Variant], span: Span) {
        self.out.push_str("enum ");
        self.out.push_str(name);
        type_params(&mut self.out, params);
        self.out.push(' ');
        let commented = self.comments[self.next..].iter().any(|c| c.span.start < span.end);
        if !commented {
            let mark = self.mark();
            self.out.push_str("{ ");
            for (i, v) in variants.iter().enumerate() {
                if i > 0 {
                    self.out.push_str(", ");
                }
                variant(&mut self.out, v);
            }
            self.out.push_str(" }");
            if self.fits_inline_since(mark) {
                return;
            }
            self.rewind(mark);
        }
        if self.abort_if_speculating() {
            return;
        }
        self.out.push('{');
        self.level += 1;
        let mut first = true;
        for v in variants {
            self.open_line(v.span.start, first);
            first = false;
            variant(&mut self.out, v);
            self.out.push(',');
            self.last_end = v.fields.last().map_or(v.span.end, |f| f.span.end);
        }
        self.flush_before(span.end, first);
        self.level -= 1;
        self.end_line();
        self.indent();
        self.out.push('}');
    }

    /// `struct Name<T> {`, one field to a line with its trailing comma, `}` at the keyword's indent; a struct with
    /// no fields and no comment inside is `struct Name {}`.
    fn record_type(&mut self, name: &str, params: &[TypeParam], fields: &[Param], span: Span) {
        struct_head(&mut self.out, name, params);
        if fields.is_empty() && !self.contains_comment(span) {
            self.out.push_str(" {}");
            return;
        }
        if self.abort_if_speculating() {
            return;
        }
        self.out.push_str(" {");
        self.level += 1;
        for (i, field) in fields.iter().enumerate() {
            self.open_line(field.span.start, i == 0);
            field_line(&mut self.out, field);
            self.out.push(',');
            self.last_end = field.ty.as_ref().map_or(field.span.end, |t| t.span.end);
            let upto = fields.get(i + 1).map_or(span.end, |n| n.span.start);
            let line_end =
                self.src.get(self.last_end..).and_then(|r| r.find('\n')).map_or(self.src.len(), |o| self.last_end + o);
            self.flush_before(upto.min(line_end), false);
        }
        self.flush_before(span.end, fields.is_empty());
        self.level -= 1;
        self.end_line();
        self.indent();
        self.out.push('}');
    }

    /// The top-level block: same as `block_body` but with no braces and no leading newline before the
    /// first item.
    fn program(&mut self, program: &Program) {
        let mut first = true;
        for s in &program.block.stmts {
            self.open_first_or_next(s.span().start, &mut first);
            self.stmt(s);
            self.last_end = s.span().end;
        }
        if let Some(tail) = program.block.tail.as_deref() {
            self.open_first_or_next(tail.span().start, &mut first);
            self.expr(tail);
            self.last_end = tail.span().end;
        }
        // Anything after the last construct. `usize::MAX` drains the rest of the cursor. Pass `first`
        // rather than hardcoding `false`, for the same reason as `block_body`'s matching call: a
        // comment-only program never flips `first`, and hardcoding `false` here would leak a blank line
        // above the file's first byte.
        self.flush_before(usize::MAX, first);
        // NOT `end_line()`: the empty program's whole output is this one newline, and an empty buffer
        // is already at column 0. "Ends with exactly one newline" is the rule, so ask the buffer that
        // question directly.
        if !self.out.ends_with('\n') {
            self.newline();
        }
    }

    /// The top level has no braces, so its first item opens the file rather than opening a line.
    fn open_first_or_next(&mut self, start: usize, first: &mut bool) {
        if *first {
            self.flush_before(start, true);
            // `end_line` covers both cases: an empty buffer is at column 0, and so is a buffer a
            // just-flushed comment ended. Nothing else can reach here with `*first`.
            self.end_line();
            self.indent();
        } else {
            self.open_line(start, false);
        }
        *first = false;
    }
}

/// Print a parsed program back to canonical text.
///
/// The output always ends with exactly one newline, and re-parsing it yields a program with the same
/// meaning — see `tests/format_properties.rs` for the properties that hold this to account.
#[must_use]
pub fn print(parsed: &Parsed<'_>) -> String {
    let mut p = Printer::new(parsed.src, &parsed.comments);
    p.program(&parsed.program);
    p.out
}

/// Print `parsed` to a chosen line budget.
///
/// `print` is this at `MAX_WIDTH`. **`width` IS NOT VALIDATED HERE**: core prints to whatever it is
/// given, and what a human may write in a config file is a CLI policy that lives in
/// `redextape-cli`'s `config::WIDTH_RANGE`. Keeping the range in one place is what stops two
/// definitions of "a legal width" drifting apart.
#[must_use]
pub fn print_with_width(parsed: &Parsed<'_>, width: usize) -> String {
    let mut p = Printer::with_width(parsed.src, &parsed.comments, width);
    p.program(&parsed.program);
    p.out
}

/// One variant as its declaration writes it: `Leaf`, or `Node(Tree, Nat, Tree)`.
fn variant(out: &mut String, v: &Variant) {
    out.push_str(&v.name);
    if !v.fields.is_empty() {
        out.push('(');
        for (i, f) in v.fields.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            type_expr(out, f);
        }
        out.push(')');
    }
}

/// `<T, U>`, or nothing for no type parameters.
fn type_params(out: &mut String, params: &[TypeParam]) {
    if params.is_empty() {
        return;
    }
    out.push('<');
    out.push_str(&params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "));
    out.push('>');
}

/// A type alias without its `;`, as hover shows it too: `type Pair = (Int, Int)`.
pub(crate) fn type_alias(out: &mut String, name: &str, target: &TypeExpr) {
    out.push_str("type ");
    out.push_str(name);
    out.push_str(" = ");
    type_expr(out, target);
}

/// A written type, on one line: `List<Nat>`, `(Nat, Bool)`, `fn(Nat) -> Nat`, `_`. A grouping `(T)`
/// left no node, so it prints `T`. Recursive, bounded by the parser's `MAX_PARSE_DEPTH`.
fn type_expr(out: &mut String, ty: &TypeExpr) {
    let list = |out: &mut String, types: &[TypeExpr]| {
        for (i, t) in types.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            type_expr(out, t);
        }
    };
    match &ty.kind {
        TypeExprKind::Named { name, args, .. } => {
            out.push_str(name);
            if !args.is_empty() {
                out.push('<');
                list(out, args);
                out.push('>');
            }
        }
        TypeExprKind::Tuple(parts) => {
            out.push('(');
            list(out, parts);
            out.push(')');
        }
        TypeExprKind::Fun { params, ret } => {
            out.push_str("fn(");
            list(out, params);
            out.push_str(") -> ");
            type_expr(out, ret);
        }
        TypeExprKind::Refused { written, .. } => type_expr(out, written),
        TypeExprKind::Infer => out.push('_'),
    }
}

/// A pattern, inline. Nested patterns recurse here, bounded by `MAX_PARSE_DEPTH` as the parser
/// counts each nesting level against it.
fn pattern(out: &mut String, p: &Pattern) {
    match &p.kind {
        PatternKind::Wildcard => out.push('_'),
        PatternKind::Binding(name) | PatternKind::IntConst { name, .. } => out.push_str(name),
        PatternKind::Nat(value) => out.push_str(&value.to_string()),
        PatternKind::Int(value) => negative(out, *value),
        PatternKind::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        PatternKind::Char(value) => {
            out.push('\'');
            crate::escape::write_code(out, u64::from(*value), '\'');
            out.push('\'');
        }
        PatternKind::Str(chars) => {
            out.push('"');
            for (c, _) in chars {
                crate::escape::write_code(out, u64::from(*c), '"');
            }
            out.push('"');
        }
        PatternKind::Tuple(parts) => pattern_parts(out, '(', ')', parts),
        PatternKind::List { items, tail } => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                pattern(out, item);
            }
            if let Some(rest) = tail {
                if !items.is_empty() {
                    out.push_str(", ");
                }
                if let Some(binding) = &rest.binding {
                    out.push_str(&binding.name);
                    out.push_str(" @ ");
                }
                out.push_str("..");
            }
            out.push(']');
        }
        // A label that names the field it binds prints once, as it was written.
        PatternKind::Record { name, fields, rest, .. } => {
            out.push_str(name);
            out.push_str(" {");
            for (i, f) in fields.iter().enumerate() {
                out.push_str(if i > 0 { ", " } else { " " });
                out.push_str(&f.name);
                if !f.shorthand {
                    out.push_str(": ");
                    pattern(out, &f.pattern);
                }
            }
            if rest.is_some() {
                out.push_str(if fields.is_empty() { " .." } else { ", .." });
            }
            out.push_str(if fields.is_empty() && rest.is_none() { "}" } else { " }" });
        }
        PatternKind::Variant { ty, variant, fields, .. } => {
            out.push_str(ty);
            out.push_str("::");
            out.push_str(variant);
            if let Some(fields) = fields {
                pattern_parts(out, '(', ')', fields);
            }
        }
        PatternKind::Or(alternatives) => {
            for (i, alt) in alternatives.iter().enumerate() {
                if i > 0 {
                    out.push_str(" | ");
                }
                // `(a | b) | c` keeps its parens, so the printed pattern parses to the tree printed.
                if matches!(alt.kind, PatternKind::Or(_)) {
                    pattern_parts(out, '(', ')', std::slice::from_ref(alt));
                } else {
                    pattern(out, alt);
                }
            }
        }
        PatternKind::Range { start, end, inclusive } => range(out, *start, *end, *inclusive),
        // rxML's `p as x` has no formatter, and prints as redextape writes the same pattern. `@` binds
        // tighter than `|`, so alternatives under it keep their parens.
        PatternKind::As { pattern: inner, name, .. } => {
            out.push_str(name);
            out.push_str(" @ ");
            if matches!(inner.kind, PatternKind::Or(_)) {
                pattern_parts(out, '(', ')', std::slice::from_ref(inner));
            } else {
                pattern(out, inner);
            }
        }
    }
}

/// A range pattern, unspaced.
fn range(out: &mut String, start: RangeEnd, end: RangeEnd, inclusive: bool) {
    range_end(out, start);
    out.push_str(if inclusive { "..=" } else { ".." });
    range_end(out, end);
}

/// A number a pattern writes after a `-`. `-0` keeps its sign, which makes the pattern an `Int`.
fn negative(out: &mut String, value: i64) {
    out.push_str(if value == 0 { "-" } else { "" });
    out.push_str(&value.to_string());
}

/// An end of a range pattern.
fn range_end(out: &mut String, end: RangeEnd) {
    match end.value {
        RangeValue::Nat(value) => out.push_str(&value.to_string()),
        RangeValue::Int(value) => negative(out, value),
        RangeValue::Char(value) => {
            out.push('\'');
            crate::escape::write_code(out, u64::from(value), '\'');
            out.push('\'');
        }
    }
}

/// `p` as the printer writes it, for a message that names a pattern.
pub(crate) fn pattern_text(p: &Pattern) -> String {
    let mut out = String::new();
    pattern(&mut out, p);
    out
}

/// Patterns between `open` and `close`, `", "`-separated, inline.
fn pattern_parts(out: &mut String, open: char, close: char, parts: &[Pattern]) {
    out.push(open);
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        pattern(out, part);
    }
    out.push(close);
}

/// Parameters as a `fn` or a closure writes them: `x: T, y`.
fn param_list(out: &mut String, params: &[Param]) {
    for (i, p) in params.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        match &p.pattern {
            Some(written) => pattern(out, written),
            None => out.push_str(&p.name),
        }
        if let Some(ty) = &p.ty {
            out.push_str(": ");
            type_expr(out, ty);
        }
    }
}

/// Whether `p` prints starting with a `(` or a `-`, which right after a braced body read as a call of it
/// or a subtraction from it: a tuple, a negative number or start of a range, or alternatives whose first
/// one does or is itself alternatives, which print parenthesized. A `name @` opens with its name.
fn joins_a_braced_body(p: &Pattern) -> bool {
    let mut p = p;
    loop {
        match &p.kind {
            PatternKind::Tuple(_) | PatternKind::Int(_) => return true,
            PatternKind::Range { start, .. } => return matches!(start.value, RangeValue::Int(_)),
            PatternKind::Or(alternatives) => match alternatives.first() {
                Some(first) if matches!(first.kind, PatternKind::Or(_)) => return true,
                Some(first) => p = first,
                None => return false,
            },
            _ => return false,
        }
    }
}

/// A `fn`'s head as written, on one line: `fn id<T>(x: T) -> T`. The printer's `Fn` arm and hover's
/// title both write it here, so a hover cannot spell a signature the formatter would not.
pub(crate) fn fn_head(out: &mut String, name: &str, tps: &[TypeParam], params: &[Param], ret: Option<&TypeExpr>) {
    out.push_str("fn ");
    out.push_str(name);
    type_params(out, tps);
    out.push('(');
    param_list(out, params);
    out.push(')');
    if let Some(ret) = ret {
        out.push_str(" -> ");
        type_expr(out, ret);
    }
}

/// What hover shows for an `enum`: `enum Option<T>`, and one line per variant as it is declared.
pub(crate) fn sum_head(name: &str, tps: &[TypeParam], variants: &[Variant]) -> (String, Vec<String>) {
    let mut head = String::from("enum ");
    head.push_str(name);
    type_params(&mut head, tps);
    let lines = variants
        .iter()
        .map(|v| {
            let mut line = String::new();
            variant(&mut line, v);
            line
        })
        .collect();
    (head, lines)
}

/// A variant's constructor as hover shows it, `Option::Some : (T) -> Option<T>` or
/// `Option::None : Option<T>`, and the type it builds, `Option<T>`.
pub(crate) fn variant_signature(ty: &str, tps: &[TypeParam], v: &Variant) -> (String, String) {
    let mut built = String::from(ty);
    type_params(&mut built, tps);
    let mut sig = format!("{ty}::{} : ", v.name);
    if !v.fields.is_empty() {
        sig.push('(');
        for (i, f) in v.fields.iter().enumerate() {
            if i > 0 {
                sig.push_str(", ");
            }
            type_expr(&mut sig, f);
        }
        sig.push_str(") -> ");
    }
    sig.push_str(&built);
    (sig, built)
}

/// A `struct`'s head as written: `struct P<T>`. The printer and hover both write it here.
pub(crate) fn struct_head(out: &mut String, name: &str, tps: &[TypeParam]) {
    out.push_str("struct ");
    out.push_str(name);
    type_params(out, tps);
}

/// A declared field as written, `x: Nat`, without its comma. The printer and hover both write it here.
pub(crate) fn field_line(out: &mut String, field: &Param) {
    param_list(out, std::slice::from_ref(field));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    /// An rxML `::` has no redextape spelling, so the tree prints the prelude call it lowers to.
    #[test]
    fn a_cons_prints_as_the_prelude_call() {
        let src = "let main = 1 :: 2 :: []";
        let program = crate::language::Language::Ml.parse(src, crate::language::ParseFor::Run).0.unwrap();
        let printed = print(&Parsed { program, comments: Vec::new(), src });
        assert_eq!(printed, "$cons(1, $cons(2, []))\n");
    }

    /// Format a whole program through the public entry point.
    fn f(src: &str) -> String {
        let (parsed, diags) = crate::parser::parse_full(src);
        assert!(diags.is_empty(), "test input must parse: {diags:?}");
        print(&parsed.expect("parses"))
    }

    /// The lane's demos, each written on one line as a person might type it.
    const ENUM_SOURCES: [&str; 6] = [
        "enum Option<T> { None, Some(T) } [Option::None, Option::Some(1)]",
        "enum Tree { Leaf, Node(Tree, Nat, Tree) } fn build(n: Nat) -> Tree { if n == 0 { Tree::Leaf } else { Tree::Node(build(n - 1), n, Tree::Leaf) } } build(3)",
        "enum Either<A, B> { Left(A), Right(B) } [Either::Left(1), Either::Right(true)]",
        "enum Forest { Empty, Grove(Rose, Forest) } enum Rose { Rose(Nat, Forest) } Rose::Rose(1, Forest::Empty)",
        "enum Op { Inc(fn(Nat) -> Nat), Const(Nat) } Op::Inc(|x| x + 1)",
        "enum Option<T> { None, Some(T) } match Option::Some(1) { v => [v], }",
    ];

    #[test]
    fn an_enum_and_its_paths_print_as_declared_and_print_again_unchanged() {
        assert_eq!(
            f("enum  Option<T>{None,Some(T),} Option :: Some(1)"),
            "enum Option<T> { None, Some(T) }\nOption::Some(1)\n"
        );
        for src in ENUM_SOURCES {
            let once = f(src);
            assert_eq!(f(&once), once, "{src}");
        }
    }

    #[test]
    fn an_enum_too_wide_for_its_line_puts_each_variant_on_its_own() {
        let fields = "Nat, Nat, Nat, Nat, Nat, Nat, Nat, Nat, Nat, Nat";
        let src = format!("enum Wide {{ First({fields}), Second({fields}), Third }} Wide::Third");
        let printed = f(&src);
        assert_eq!(
            printed,
            format!("enum Wide {{\n    First({fields}),\n    Second({fields}),\n    Third,\n}}\nWide::Third\n")
        );
        assert_eq!(f(&printed), printed);
        // A comment inside keeps its place before the variant it precedes, which needs a line apiece.
        let commented = f("enum Op { Inc, // add one\n Dec } Op::Inc");
        assert_eq!(f(&commented), commented);
        assert!(commented.contains("// add one"), "{commented}");
    }

    #[test]
    fn prints_each_statement_kind() {
        assert_eq!(f("let x=1;x"), "let x = 1;\nx\n");
        assert_eq!(f("let mut x=1;x"), "let mut x = 1;\nx\n");
        assert_eq!(f("let mut x=1;x=2;x"), "let mut x = 1;\nx = 2;\nx\n");
        assert_eq!(f("f(1);0"), "f(1);\n0\n");
    }

    #[test]
    fn prints_fn_and_while_without_a_trailing_semicolon() {
        assert_eq!(f("fn f(a,b){a+b} f(1,2)"), "fn f(a, b) {\n    a + b\n}\nf(1, 2)\n");
        assert_eq!(f("fn f(){1} f()"), "fn f() {\n    1\n}\nf()\n");
        assert_eq!(f("let mut x=3; while x>0 { x=x-1; } x"), "let mut x = 3;\nwhile x > 0 {\n    x = x - 1;\n}\nx\n");
    }

    /// `..` prints with no spaces around it, as rustfmt prints a range, and the start before the end.
    #[test]
    fn prints_a_for_loop_like_a_while() {
        assert_eq!(
            f("let mut s=0; for i in 0 .. n+1 { s=s+i; } s"),
            "let mut s = 0;\nfor i in 0..n + 1 {\n    s = s + i;\n}\ns\n"
        );
    }

    #[test]
    fn prints_an_inclusive_range_with_dot_dot_eq() {
        assert_eq!(f("for i in 1 ..= n { i; } 0"), "for i in 1..=n {\n    i;\n}\n0\n");
    }

    #[test]
    fn prints_a_list_loop_with_its_list() {
        assert_eq!(f("for x in [1,2] { x; } 0"), "for x in [1, 2] {\n    x;\n}\n0\n");
    }

    #[test]
    fn prints_each_compound_assignment_with_its_operator() {
        assert_eq!(
            f("let mut x=1; x+=1; x-=1; x*=2; x/=2; x%=2; x=3; x"),
            "let mut x = 1;\nx += 1;\nx -= 1;\nx *= 2;\nx /= 2;\nx %= 2;\nx = 3;\nx\n"
        );
    }

    #[test]
    fn nests_blocks_at_four_spaces_per_level() {
        assert_eq!(
            f("fn f(a){ if a > 0 { let b = a; b } else { 0 } } f(1)"),
            "fn f(a) {\n    if a > 0 {\n        let b = a;\n        b\n    } else {\n        0\n    }\n}\nf(1)\n"
        );
    }

    #[test]
    fn output_ends_with_exactly_one_newline() {
        for src in ["1", "let x = 1; x", "fn f(){1} f()"] {
            let out = f(src);
            assert!(out.ends_with('\n'), "{src:?} -> {out:?}");
            assert!(!out.ends_with("\n\n"), "{src:?} -> {out:?}");
        }
    }

    // `output_ends_with_exactly_one_newline` above only rules out a *trailing* extra newline; a
    // spurious *leading* one (e.g. tail-only "1" printing as "\n1\n") would satisfy both of its
    // checks. `prints_each_statement_kind` etc. only exercise programs that start with a statement,
    // so `program`'s "no leading newline before the first item" branch for a tail-only program, a
    // statement-only program with no tail, and the empty program are otherwise never pinned. These
    // three assert the exact output for each shape.
    #[test]
    fn program_has_no_leading_newline_for_a_tail_only_program() {
        assert_eq!(f("1"), "1\n");
    }

    #[test]
    fn program_has_no_leading_newline_for_a_statement_with_no_tail() {
        assert_eq!(f("let x = 1;"), "let x = 1;\n");
    }

    #[test]
    fn the_empty_program_prints_a_single_newline() {
        // The empty string parses to a `Block` with no statements and no tail (the parser's `while`
        // loop over `parse_block_body` never runs), so `program` skips both loops and falls straight
        // to its trailing `newline()`.
        assert_eq!(f(""), "\n");
    }

    /// Print the tail expression of a one-expression program, driving `Printer` directly rather than
    /// going through `print`. `f` above is the whole-program helper; this one exists so an expression
    /// test asserts the expression's own text without a trailing newline or a program's framing.
    fn p(src: &str) -> String {
        let (program, diags) = parse(src);
        assert!(diags.is_empty(), "test input must parse: {diags:?}");
        let program = program.expect("parses");
        let tail = program.block.tail.as_ref().expect("test inputs are a single tail expression");
        let mut pr = Printer::new(src, &[]);
        pr.expr(tail);
        pr.out
    }

    #[test]
    fn prints_leaves() {
        assert_eq!(p("42"), "42");
        assert_eq!(p("true"), "true");
        assert_eq!(p("false"), "false");
        assert_eq!(p("some_name"), "some_name");
    }

    #[test]
    fn prints_binary_with_spaces_and_no_redundant_parens() {
        assert_eq!(p("1+2"), "1 + 2");
        assert_eq!(p("1 + 2 * 3"), "1 + 2 * 3");
        assert_eq!(p("1 - 2 - 3"), "1 - 2 - 3");
        assert_eq!(p("1 == 2"), "1 == 2");
        // `op_text` is a per-operator lookup table, not a shared match arm the way `bp_of_op` groups
        // all six comparisons into one arm — there, sampling `Eq` and `Gt` genuinely proxies for the
        // rest because they share code. Here they don't: a transposition typo on any untested line
        // (e.g. `Le => "<"`) would silently print a program that computes something else, and nothing
        // would catch it. So every operator's text is enumerated one by one rather than sampled. `>`
        // (`Gt`) is exercised by the `if` tests below; the remaining ten are asserted here.
        assert_eq!(p("1 != 2"), "1 != 2");
        assert_eq!(p("1 < 2"), "1 < 2");
        assert_eq!(p("1 <= 2"), "1 <= 2");
        assert_eq!(p("1 >= 2"), "1 >= 2");
        assert_eq!(p("a && b"), "a && b");
        assert_eq!(p("a || b"), "a || b");
    }

    #[test]
    fn prints_bang_tight_and_keeps_the_parens_its_operand_needs() {
        assert_eq!(p("! a"), "!a");
        assert_eq!(p("!(a + b)"), "!(a + b)");
        assert_eq!(p("!f(x) && !(a || b) == c"), "!f(x) && !(a || b) == c");
        assert_eq!(p("!(|x| x)"), "!(|x| x)");
    }

    #[test]
    fn an_else_if_prints_as_written() {
        assert_eq!(
            p("if a { 1 } else if b { 2 } else { 3 }"),
            "if a {\n    1\n} else if b {\n    2\n} else {\n    3\n}"
        );
    }

    /// A run of `-` the parser just accepts prints back within `MAX_PARSE_DEPTH`.
    #[test]
    fn a_negated_negation_prints_bare_and_no_deeper_than_written() {
        assert_eq!(p("-(-x)"), "--x");
        assert_eq!(p("- -x"), "--x");
        assert_eq!(p("a - -(-b)"), "a - --b");
        // A comment between the signs is printed outside the expression, so none splits the run.
        assert_eq!(f("- // why\n-x"), "--x // why\n");
        assert_eq!(p("-!-x"), "-!-x");
        // Before `else` and in a head, what both signs end in is what counts.
        let src = "let 1 = (--match x {\n    _ => 1,\n}) else {\n    return;\n};\n";
        assert_eq!(f(src), src);
        assert_eq!(f("while (|| -(-x)) { }"), "while (|| --x) {\n}\n");
        // The tail's `parse_binary` takes one level and the literal's atom none.
        let deepest = format!("{}1", "-".repeat(crate::parser::MAX_PARSE_DEPTH as usize - 1));
        let printed = f(&deepest);
        assert_eq!(f(&printed), printed);
        assert_eq!(unspanned(&printed), unspanned(&deepest));
    }

    #[test]
    fn re_adds_the_parens_the_ast_does_not_store() {
        assert_eq!(p("(1 + 2) * 3"), "(1 + 2) * 3");
        assert_eq!(p("1 * (2 + 3)"), "1 * (2 + 3)");
        // Left-associative, so the right operand of a same-precedence op needs parens and the left
        // does not.
        assert_eq!(p("1 - (2 - 3)"), "1 - (2 - 3)");
        assert_eq!(p("(1 - 2) - 3"), "1 - 2 - 3");
    }

    #[test]
    fn prints_lists_calls_methods_and_lambdas() {
        assert_eq!(p("[1, 2, 3]"), "[1, 2, 3]");
        assert_eq!(p("[]"), "[]");
        assert_eq!(p("f(1, 2)"), "f(1, 2)");
        assert_eq!(p("f()"), "f()");
        assert_eq!(p("xs.map(|x| x + 1)"), "xs.map(|x| x + 1)");
        assert_eq!(p("|x, y| x + y"), "|x, y| x + y");
        assert_eq!(p("|| 1"), "|| 1");
    }

    /// The tree `src` parses to, printed with every span blanked, so two spellings of one program compare
    /// equal.
    fn unspanned(src: &str) -> String {
        let (program, diags) = parse(src);
        assert!(diags.is_empty(), "must parse: {src}: {diags:?}");
        let tree = format!("{:?}", program.expect("parses"));
        let mut out = String::with_capacity(tree.len());
        let mut rest = tree.as_str();
        while let Some(at) = rest.find("Span { start: ") {
            out.push_str(&rest[..at]);
            out.push('_');
            let after = &rest[at..];
            rest = &after[after.find('}').expect("a span closes") + 1..];
        }
        out.push_str(rest);
        out
    }

    /// Struct, `let`, `for` and parameter patterns, each written on one line as a person might type it.
    const STRUCT_PATTERN_SOURCES: [&str; 9] = [
        "struct Point { x: Nat, y: Nat } match (Point { x: 1, y: 2 }) { Point { x: 0, y: b } => b, Point { x, .. } => x }",
        "struct Point { x: Nat, y: Nat } match (Point { x: 1, y: 2 }) { Point { .. } => 0 }",
        "struct Empty {} match (Empty {}) { Empty {} => 42 }",
        "struct Point { x: Nat, y: Nat } let Point { x, y } = Point { x: 1, y: 2 }; x + y",
        "let mut s = 0; for (a, b) in [(1, 2)] { s += a * b; } s",
        "struct Point { x: Nat, y: Nat } fn norm(Point { x, y }: Point) -> Nat { x * x + y * y } norm(Point { x: 3, y: 4 })",
        "struct Point { x: Nat, y: Nat } let f = |Point { x, y }| x + y; f(Point { x: 1, y: 2 })",
        "fn pick((a, b), c) { a + b + c } pick((1, 2), 5)",
        "struct Point { x: Nat, y: Nat } let mut s = 0; for Point { x: a, .. } in [Point { x: 1, y: 2 }] { s += a; } s",
    ];

    #[test]
    fn struct_patterns_print_as_written_and_print_again_unchanged() {
        for src in STRUCT_PATTERN_SOURCES {
            let once = f(src);
            assert_eq!(f(&once), once, "{src}");
            assert_eq!(unspanned(&once), unspanned(src), "the printed tree is the written one: {src}");
        }
    }

    /// `name @ pattern` in every place a pattern stands, and ranges of each kind.
    const AT_AND_RANGE_SOURCES: &[&str] = &[
        "match x { n @ 5 => n, m @ (1 | 2) => m, a @ b @ _ => a }",
        "match x { 0..=9 => 1, 10..20 => 2, -5..=-1 => 3, -9223372036854775808..0 => 4, _ => 5 }",
        "match x { -0 => 1, n @ -0 => n, -0..=-0 | (-1 | -0) => 2, _ => 3 }",
        "match c { 'a'..='z' | '_' => 1, '\\0'..'\\n' => 2, '\\''..='\\\\' => 3, _ => 4 }",
        "match xs { all @ [f @ 5..=9, rest @ ..] => f, [_, x @ (1 | 2 | 7..9)] => x, _ => 0 }",
        "struct P { x: Int } match p { P { x: x @ 5 } => x, q @ P { .. } => q.x }",
        "let p @ (a, b) = (1, 2); let f = |q @ (c, d)| c; fn g(r @ (e, _): (Int, Int), h @ _) { e } p.0",
        "for e @ (i, j) in [(1, 2)] { e; } while let [x @ 0..=9, r @ ..] = xs { xs = r; } if let n @ 1..3 = 1 { n } else { 0 }",
    ];

    #[test]
    fn at_and_range_patterns_print_as_written_and_print_again_unchanged() {
        for src in AT_AND_RANGE_SOURCES {
            let once = f(src);
            assert_eq!(f(&once), once, "{src}");
            assert_eq!(unspanned(&once), unspanned(src), "the printed tree is the written one: {src}");
        }
        assert_eq!(
            p("match x { n@5=>n, m  @  ( 1|2 ) => m, k @ ((3)) => k, 0 ..= 9 => 1, - 5 .. - 0 => 0 }"),
            "match x {\n    n @ 5 => n,\n    m @ (1 | 2) => m,\n    k @ 3 => k,\n    0..=9 => 1,\n    -5..-0 => 0,\n}"
        );
    }

    /// A `-` after a braced body would subtract from it, so the comma stays before a negative number and a
    /// range that starts at one.
    #[test]
    fn a_braced_arm_keeps_its_comma_before_a_minus() {
        for next in ["-1", "-0", "-5..=-1", "-0..3", "-1 | 2"] {
            let src = format!("match t {{\n    0 => {{\n        1\n    }},\n    {next} => 2,\n    _ => 3,\n}}\n");
            assert_eq!(f(&src), src);
        }
        for next in ["n @ -1", "0..=9", "1 | -1"] {
            let src = format!("match t {{\n    0 => {{\n        1\n    }}\n    {next} => 2,\n    _ => 3,\n}}\n");
            assert_eq!(f(&src), src);
        }
    }

    /// `n @ (a, b)` opens with a name, so the braced arm before it needs no comma to end at.
    #[test]
    fn a_braced_arm_drops_its_comma_before_a_named_pattern() {
        assert_eq!(
            f("match t { (0, _) => { 1 }, n @ (a, b) => 2 }"),
            "match t {\n    (0, _) => {\n        1\n    }\n    n @ (a, b) => 2,\n}\n"
        );
    }

    /// Sabotage: printing every field as `name: pattern` spells `Point { x, y }` as `Point { x: x, y: y }`.
    #[test]
    fn a_shorthand_field_prints_as_its_name_alone() {
        assert_eq!(
            f("struct Point{x:Nat,y:Nat} let Point{x,y}=Point{x:1,y:2}; x"),
            "struct Point {\n    x: Nat,\n    y: Nat,\n}\nlet Point { x, y } = Point { x: 1, y: 2 };\nx\n"
        );
    }

    #[test]
    fn a_struct_pattern_prints_its_renames_rest_and_empty_braces() {
        assert_eq!(
            p("match p { Point { x: a, y: (b, _) } => a, Point { x, .. } => x, Point { .. } => 0, E {} => 1 }"),
            "match p {\n    Point { x: a, y: (b, _) } => a,\n    Point { x, .. } => x,\n    Point { .. } => 0,\n    E {} => 1,\n}"
        );
    }

    #[test]
    fn a_pattern_parameter_prints_with_its_annotation() {
        assert_eq!(
            f("fn norm( Point {x,y} :Point)->Nat{x*x+y*y} 0"),
            "fn norm(Point { x, y }: Point) -> Nat {\n    x * x + y * y\n}\n0\n"
        );
        assert_eq!(p("|Point{x,y}|x+y"), "|Point { x, y }| x + y");
        assert_eq!(p("|(a,b),c|a+b+c"), "|(a, b), c| a + b + c");
    }

    #[test]
    fn a_for_loop_prints_its_tuple_pattern() {
        assert_eq!(f("for(a,b)in xs{f(a,b);} 0"), "for (a, b) in xs {\n    f(a, b);\n}\n0\n");
    }

    #[test]
    fn prints_tuples_projections_and_tuple_lets() {
        assert_eq!(p("( 1 ,true )"), "(1, true)");
        assert_eq!(p("(1, 2,)"), "(1, 2)");
        assert_eq!(p("((1, 2), [(3, 4)])"), "((1, 2), [(3, 4)])");
        assert_eq!(p("t . 0 . 1"), "t.0.1");
        assert_eq!(p("(1, 2).1"), "(1, 2).1");
        assert_eq!(p("f(x).0"), "f(x).0");
        assert_eq!(p("t.1.map(f)"), "t.1.map(f)");
        // The receiver is printed as an atom, so the parentheses an operator needs come back.
        assert_eq!(p("(a + b).0"), "(a + b).0");
        assert_eq!(p("(|x| x).0"), "(|x| x).0");
        assert_eq!(f("let(a,b)=t;a"), "let (a, b) = t;\na\n");
    }

    #[test]
    fn a_wide_tuple_breaks_one_part_per_line_and_reformats_unchanged() {
        let wide = "a_rather_long_name";
        let src = format!("({})", std::iter::repeat_n(wide, 8).collect::<Vec<_>>().join(", "));
        assert!(src.len() > MAX_WIDTH);
        let out = f(&src);
        assert!(out.starts_with("(\n") && out.ends_with(",\n)\n"), "{out:?}");
        assert!(out.lines().all(|l| l.len() <= MAX_WIDTH), "{out:?}");
        assert_eq!(f(&out), out, "the broken form is a fixed point");
    }

    /// A tuple pattern too wide for one line breaks as a tuple does, and a comment inside it stays on its name's row.
    #[test]
    fn a_wide_tuple_pattern_breaks_like_a_tuple_and_reformats_unchanged() {
        let names = [
            "a_rather_long_first_name",
            "another_rather_long_name",
            "a_third_rather_long_name",
            "and_a_fourth_rather_long_name",
            "a_fifth_name",
        ];
        let src = format!("let ({}) = (1, 2, 3, 4);\n{}", names.join(", "), names[0]);
        assert!(format!("let ({})", names.join(", ")).len() > MAX_WIDTH, "the premise: the pattern alone does not fit");
        let out = f(&src);
        assert!(out.starts_with("let (\n") && out.contains(",\n) = (1, 2, 3, 4);\n"), "{out:?}");
        assert!(out.lines().all(|l| l.len() <= MAX_WIDTH), "{out:?}");
        assert_eq!(f(&out), out, "the broken form is a fixed point");
        let commented = f("let (a, // the first\n b) = t;\na");
        assert_eq!(commented, "let (\n    a, // the first\n    b,\n) = t;\na\n");
        assert_eq!(f(&commented), commented);
        let last = f("let (a, b // the last\n) = t;\na");
        assert_eq!(last, "let (\n    a,\n    b, // the last\n) = t;\na\n");
        assert_eq!(f(&last), last);
        // A `_` among the names breaks with them.
        let src = format!("let ({}, _) = (1, 2, 3, 4, 5);\n{}", names.join(", "), names[0]);
        let out = f(&src);
        assert!(out.starts_with("let (\n") && out.contains("    _,\n) = (1, 2, 3, 4, 5);\n"), "{out:?}");
        let wild = f("let (a, // the first\n _) = t;\na");
        assert_eq!(wild, "let (\n    a, // the first\n    _,\n) = t;\na\n");
    }

    #[test]
    fn a_lambda_used_as_an_operand_or_a_callee_is_parenthesised() {
        // A lambda body is greedy, so `(|x| x) + 1` would re-parse as `|x| (x + 1)` without parens.
        assert_eq!(p("(|x| x) + 1"), "(|x| x) + 1");
        assert_eq!(p("(|x| x)(1)"), "(|x| x)(1)");
    }

    #[test]
    fn prints_if_as_an_expression() {
        assert_eq!(p("if a > b { 1 } else { 2 }"), "if a > b {\n    1\n} else {\n    2\n}");
    }

    #[test]
    fn a_nested_if_in_an_else_stays_fully_braced() {
        // NOT collapsed to `else if b { … }`: the printer prints what was written, and a braced else
        // can hold comments and statements beside its `if`.
        let out = p("if a { 1 } else { if b { 2 } else { 3 } }");
        assert_eq!(out, "if a {\n    1\n} else {\n    if b {\n        2\n    } else {\n        3\n    }\n}");
        let (program, diags) = parse(&out);
        assert!(diags.is_empty(), "nested if-in-else must reparse: {diags:?}\n{out}");
        assert!(program.is_some());
    }

    #[test]
    fn a_long_left_nested_chain_does_not_overflow_the_stack() {
        // `parse_binary_inner` climbs precedence in a LOOP, so this builds a `Binary` tree 20,000
        // deep while the parser's own recursion depth stays at one. `ast.rs`'s hand-written iterative
        // `Drop` exists for exactly this shape and records that the recursive version aborts the
        // process. A recursive printer has the identical defect, so this test is the guard on it.
        let src = std::iter::repeat_n("1", 20_000).collect::<Vec<_>>().join(" + ");
        let out = p(&src);
        assert_eq!(out, src);
    }

    #[test]
    fn a_long_postfix_chain_does_not_overflow_the_stack() {
        // Long chains break one `.method(…)` per line (§6 rule 5), so `out` is not byte-identical to
        // `src` — that is the feature working, not a regression. What this test actually guards is
        // stack safety (an overflow here aborts the process rather than failing an assertion, so a
        // silent abort is the failure mode to watch for) and that no link is lost or duplicated while
        // walking the 20,000-deep spine.
        let src = format!("x{}", ".f()".repeat(20_000));
        let out = p(&src);
        assert_eq!(out.matches(".f()").count(), 20_000, "every link survives: {} chars of output", out.len());
        assert!(
            out.lines().all(|l| l.len() <= MAX_WIDTH),
            "no line over the budget — a per-iteration `level` increment would compound over 20,000 \
             links and this is the only test long enough to notice"
        );
    }

    #[test]
    fn the_visit_order_is_non_decreasing_in_span_start() {
        // The load-bearing assumption of the whole trivia design (spec §4): a single forward cursor
        // into a sorted comment list is only correct while the printer visits nodes in source order.
        for src in [
            "f(a + b, [1, 2]).g(|x| x * 2)".to_string(),
            // Wide enough to overrun MAX_WIDTH and force `bracketed`'s rewind-then-reprint fallback:
            // the speculative inline attempt visits every item once, then the fill/vertical reprint
            // visits the same items again. If `visited` does not rewind with the buffer, the second
            // pass's first item goes backwards from the first pass's last item.
            format!("[{}]", (0..80).map(|i| i.to_string()).collect::<Vec<_>>().join(", ")),
        ] {
            let (program, _) = parse(&src);
            let program = program.expect("parses");
            let mut pr = Printer::new(&src, &[]);
            pr.expr(program.block.tail.as_ref().expect("tail"));
            assert!(
                pr.visited.windows(2).all(|w| w[0].start <= w[1].start),
                "visit order went backwards for {src:?}: {:?}",
                pr.visited
            );
        }
    }

    #[test]
    fn a_short_list_stays_inline() {
        assert_eq!(f("[1, 2, 3]"), "[1, 2, 3]\n");
    }

    #[test]
    fn a_list_of_short_elements_fills_when_it_does_not_fit() {
        let src = format!("[{}]", (0..80).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let out = f(&src);
        assert!(out.starts_with("[\n    "), "fill mode indents its first row: {out:?}");
        assert!(out.lines().all(|l| l.len() <= MAX_WIDTH), "no line over the budget: {out:?}");
        let body: Vec<&str> = out.lines().filter(|l| l.starts_with("    ")).collect();
        assert!(body.len() > 1, "it broke into rows: {out:?}");
        assert!(body[0].matches(',').count() > 1, "fill puts several elements on a row: {body:?}");
        // rustfmt adds a trailing comma after the final element in fill mode too; see `fill_rows`'s
        // doc comment.
        assert!(out.contains(",\n]"), "fill mode adds a trailing comma: {out:?}");
    }

    #[test]
    fn fill_switches_to_one_per_line_at_the_short_element_boundary() {
        // SHORT_ELEMENT is 10, checked against an element's PRINTED width via `width_of`, not its
        // source length — but for a bare identifier the two coincide, so `.repeat(width)` controls
        // it exactly. Twelve identifiers, one repeated letter each, so the width is visible at the
        // call site: `.repeat(10)` sits exactly at the boundary, `.repeat(11)` is one column past it.
        //
        // Inline length in both cases is `2` (brackets) + `12 * width` (elements) + `11 * 2` (", "
        // separators): 2 + 120 + 22 = 144 at width 10, 2 + 132 + 22 = 156 at width 11. Both exceed
        // MAX_WIDTH (120), so both must break — the boundary under test is only in HOW they break.
        let names = |width: usize| -> Vec<String> {
            (0..12u8).map(|i| ((b'a' + i) as char).to_string().repeat(width)).collect()
        };

        let ten = names(10);
        assert!(ten.iter().all(|s| s.len() == 10), "verify the width actually built: {ten:?}");
        let out = f(&format!("[{}]", ten.join(", ")));
        let body: Vec<&str> = out.lines().filter(|l| l.starts_with("    ")).collect();
        assert!(body.len() > 1, "it broke into rows: {out:?}");
        assert!(body[0].matches(',').count() > 1, "width-10 elements still fill: {body:?}");
        assert!(out.contains(",\n]"), "fill mode adds a trailing comma: {out:?}");

        let eleven = names(11);
        assert!(eleven.iter().all(|s| s.len() == 11), "verify the width actually built: {eleven:?}");
        let out = f(&format!("[{}]", eleven.join(", ")));
        let rows: Vec<&str> = out.lines().filter(|l| l.starts_with("    ")).collect();
        assert_eq!(rows.len(), 12, "width-11 elements break one per line: {out:?}");
        assert!(out.contains(",\n]"), "vertical mode adds a trailing comma: {out:?}");
    }

    #[test]
    fn a_construct_breaks_only_once_it_passes_the_width_budget() {
        // A single-element list as the whole program (a tail expression, so it starts at column 0
        // with no indentation), giving `[` + identifier + `]` as the full line. An 118-character
        // identifier makes that 2 + 118 = 120, exactly MAX_WIDTH; a 119-character one makes it
        // 2 + 119 = 121, one column over.
        let at_budget = "a".repeat(118);
        let out = f(&format!("[{at_budget}]"));
        assert_eq!(out, format!("[{at_budget}]\n"), "fits exactly at the budget, stays inline: {out:?}");
        assert_eq!(out.lines().next().unwrap().len(), MAX_WIDTH);

        let over_budget = "a".repeat(119);
        let out = f(&format!("[{over_budget}]"));
        assert_eq!(out, format!("[\n    {over_budget},\n]\n"), "one column past the budget, breaks: {out:?}");
    }

    #[test]
    fn a_list_with_a_wide_element_breaks_one_per_line_with_a_trailing_comma() {
        let wide = "a_rather_long_name";
        let src = format!("[{}]", std::iter::repeat_n(wide, 12).collect::<Vec<_>>().join(", "));
        let out = f(&src);
        let rows: Vec<&str> = out.lines().filter(|l| l.starts_with("    ")).collect();
        assert_eq!(rows.len(), 12, "one element per row: {out:?}");
        assert!(rows.iter().all(|r| r.ends_with(',')), "every row is comma-terminated: {rows:?}");
        assert!(out.contains(",\n]"), "vertical mode adds a trailing comma: {out:?}");
    }

    #[test]
    fn short_arguments_fill_the_same_as_short_list_elements() {
        // `examples/rustfmt_calibration_probe.rs`'s "long argument list" case: rustfmt fills a
        // short-element argument list exactly like an array, under this project's
        // `use_small_heuristics = "Max"`. Mirrors `a_list_of_short_elements_fills_when_it_does_not_fit`
        // with `f(...)` in place of `[...]`.
        let src = format!("f({})", (0..80).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let out = f(&src);
        assert!(out.starts_with("f(\n    "), "fill mode indents its first row: {out:?}");
        assert!(out.lines().all(|l| l.len() <= MAX_WIDTH), "no line over the budget: {out:?}");
        let body: Vec<&str> = out.lines().filter(|l| l.starts_with("    ")).collect();
        assert!(body.len() > 1, "it broke into rows: {out:?}");
        assert!(body[0].matches(',').count() > 1, "fill puts several arguments on a row: {body:?}");
        assert!(out.contains(",\n)"), "fill mode adds a trailing comma: {out:?}");
    }

    #[test]
    fn wide_arguments_break_one_per_line_with_a_trailing_comma() {
        // Mirrors `a_list_with_a_wide_element_breaks_one_per_line_with_a_trailing_comma`: elements
        // over `SHORT_ELEMENT` force vertical mode in an argument list too, same as an array literal.
        let wide = "a_rather_long_name";
        let src = format!("f({})", std::iter::repeat_n(wide, 12).collect::<Vec<_>>().join(", "));
        let out = f(&src);
        let rows: Vec<&str> = out.lines().filter(|l| l.starts_with("    ")).collect();
        assert_eq!(rows.len(), 12, "one argument per row: {out:?}");
        assert!(rows.iter().all(|r| r.ends_with(',')), "every row is comma-terminated: {rows:?}");
        assert!(out.contains(",\n)"), "vertical mode adds a trailing comma: {out:?}");
    }

    #[test]
    fn no_line_exceeds_the_budget_for_a_breakable_construct() {
        let src = format!("f({})", (0..300).map(|i| format!("x{i}")).collect::<Vec<_>>().join(", "));
        assert!(f(&src).lines().all(|l| l.len() <= MAX_WIDTH));
    }

    /// `depth` single-element list wrappers around a list wide enough that the innermost must break.
    /// Every level is then a construct whose inline attempt is doomed by the level below it.
    fn nested_lists(depth: usize) -> String {
        let mut s = format!("[{}]", (0..12).map(|i| format!("aaaaaaaaaaa{i}")).collect::<Vec<_>>().join(", "));
        for _ in 0..depth {
            s = format!("[{s}]");
        }
        s
    }

    /// `expr_prec` entries for a whole program — the work counter, including work later discarded.
    fn print_work(src: &str) -> usize {
        let (program, diags) = parse(src);
        assert!(diags.is_empty(), "test input must parse: {diags:?}");
        let mut pr = Printer::new(src, &[]);
        pr.program(&program.expect("parses"));
        pr.prints
    }

    #[test]
    fn a_nested_construct_that_breaks_breaks_the_one_around_it() {
        // A nested construct that broke internally leaves a SHORT final line even though the attempt
        // was never one line, so a fit check on `col()` alone accepts the half-broken hybrid: the inner
        // list vertical, the outer one still inline. rustfmt breaks the outer list at this repo's
        // settings, so this follows it.
        let wide = (1..=8).map(|i| i.to_string().repeat(13)).collect::<Vec<_>>().join(", ");
        let out = f(&format!("let xs = [[{wide}], 2];\nxs"));
        assert!(!out.contains("[["), "the outer list must break too, not stay inline around a broken inner: {out:?}");
        assert!(out.starts_with("let xs = [\n    [\n"), "{out:?}");
        assert!(out.contains("\n    ],\n    2,\n];\n"), "{out:?}");
        // Same rule for the other constructs that always break: a block and an `if` as list elements.
        assert_eq!(f("[{ 1 }, { 2 }]"), "[\n    {\n        1\n    },\n    {\n        2\n    },\n]\n");
        assert_eq!(
            f("[if 1 > 0 { 1 } else { 2 }, 3]"),
            "[\n    if 1 > 0 {\n        1\n    } else {\n        2\n    },\n    3,\n]\n"
        );
    }

    #[test]
    fn a_doomed_inline_attempt_costs_a_newline_rather_than_a_whole_subtree() {
        // Without `speculating` this is 2^depth: printing the broken form of a construct inside an
        // enclosing attempt that is about to discard it makes each level cost two full prints of the
        // level below. That is a hang on user input, which the no-panic rule exists to forbid the
        // milder version of.
        //
        // Asserted as a work count, not a wall clock, because the failure mode of a regression here is
        // a test that never returns. Doubling the depth must roughly double the work. The depths are
        // deliberately shallow. A regression has to fail this test, not hang the run, so the numbers
        // compared are 4 and 8, where the exponential version still finishes while the ratio still
        // separates the two shapes by 16x against a threshold of 4.
        let (d4, d6, d8) = (print_work(&nested_lists(4)), print_work(&nested_lists(6)), print_work(&nested_lists(8)));
        assert!(d4 < d6 && d6 < d8, "deeper input must cost more, or this measures nothing: {d4}/{d6}/{d8}");
        assert!(
            d8 <= 4 * d4,
            "work must be linear in the nesting depth, not exponential: depth 4 = {d4}, depth 6 = {d6}, \
             depth 8 = {d8} (exponential is roughly 16x over that span, linear roughly 1.5x)"
        );
        // The same shape through `postfix_chain`, whose inline attempt has the newline-aware fit check
        // and so would pay this cost too without `speculating`.
        let chain = |depth: usize| {
            let mut s = String::from("xs");
            for _ in 0..depth {
                s = format!("xs.filter(|a_long_parameter| {s})");
            }
            format!("{s}.map(|a_long_parameter| a_long_parameter > 2222222)")
        };
        let (c4, c12) = (print_work(&chain(4)), print_work(&chain(12)));
        // 20x rather than 4x: unlike the list shape, tripling this chain's depth also triples its
        // NODE count, so the honest bound is polynomial, not flat. Exponential over the same span is
        // 2^8 = 256x, so the threshold still separates the two by an order of magnitude.
        assert!(c12 <= 20 * c4, "chain nesting must stay polynomial: depth 4 = {c4}, depth 12 = {c12}");
    }

    #[test]
    fn a_short_method_chain_stays_on_one_line() {
        assert_eq!(f("xs.map(|x| x + 1).fold(0, |a, b| a + b)"), "xs.map(|x| x + 1).fold(0, |a, b| a + b)\n");
    }

    #[test]
    fn a_long_method_chain_breaks_one_link_per_line() {
        let src = format!("xs{}", ".filter(|a_long_parameter| a_long_parameter > 2)".repeat(5));
        let out = f(&src);
        let rows: Vec<&str> = out.lines().collect();
        assert_eq!(rows.len(), 6, "base then one row per link: {out:?}");
        assert_eq!(rows[0], "xs");
        assert!(rows[1..].iter().all(|r| r.starts_with("    .")), "links indent by four: {rows:?}");
        assert!(out.lines().all(|l| l.len() <= MAX_WIDTH), "no line over budget: {out:?}");
    }

    #[test]
    fn a_question_mark_breaks_a_chain_no_differently() {
        assert_eq!(f("fn g() { xs.first()?.abs()? + o?? }"), "fn g() {\n    xs.first()?.abs()? + o??\n}\n");
        assert_eq!(f("fn g() { p.f?(1)? }"), "fn g() {\n    p.f?(1)?\n}\n");
        let link = ".filter(|a_long_parameter| a_long_parameter > 2)";
        for marks in [["", "", "", ""], ["?", "", "", ""], ["", "?", "??", ""], ["", "", "", "?"], ["?", "?", "?", "?"]]
        {
            let src: String = marks.iter().map(|mark| format!("{link}{mark}")).collect();
            let rows: String = marks.iter().map(|mark| format!("\n    {link}{mark}")).collect();
            assert_eq!(f(&format!("xs{src}")), format!("xs{rows}\n"));
        }
        // The comment stays before the mark it was written before.
        assert_formats_and_reparses("xs.a(1) // note\n?.b(2)", "xs\n    .a(1) // note\n    ?\n    .b(2)\n");
        assert_formats_and_reparses("xs // note\n?", "xs // note\n    ?\n");
    }

    /// As rustfmt places it.
    #[test]
    fn a_let_else_after_a_broken_value_starts_a_line_unless_brackets_alone_close_it() {
        let long = "a_parameter_that_is_long, another_parameter_that_is_long, and_one_more_that_is_as_long_as_those";
        let args = format!("\n        {},\n        1,\n    ", long.replace(", ", ",\n        "));
        for (value, want) in [
            ("xs.get(0)".to_string(), "xs.get(0) else {".to_string()),
            (format!("xs.first({long}).last()"), format!("xs\n        .first({long})\n        .last()\n    else {{")),
            (format!("xs.first({long}).last()?"), format!("xs\n        .first({long})\n        .last()?\n    else {{")),
            (format!("the_function({long}, 1)"), format!("the_function({args}) else {{")),
            (format!("the_function({long}, 1)?"), format!("the_function({args})?\n    else {{")),
            ("(match o { _ => 1 })".to_string(), "(match o {\n        _ => 1,\n    }) else {".to_string()),
            ("(match o { _ => 1 }) + 1".to_string(), "match o {\n        _ => 1,\n    } + 1\n    else {".to_string()),
        ] {
            let src = format!("fn g() {{ let 1 = {value} else {{ return; }}; }}");
            let want = format!("fn g() {{\n    let 1 = {want}\n        return;\n    }};\n}}\n");
            assert_formats_and_reparses(&src, &want);
        }
    }

    /// As rustfmt places it, which never ends such a line at the full width.
    #[test]
    fn a_let_else_whose_else_would_reach_the_full_width_starts_a_line() {
        for width in [40, 120] {
            for line in [width - 1, width, width + 1] {
                let over = line >= width;
                // `let 1 = ` and ` else {` take 15 columns, 4 more inside a block.
                let name = "a".repeat(line - 15);
                let nested = &name[4..];
                let at = if over { "\n" } else { " " };
                let indent = |n: usize| if over { " ".repeat(n) } else { String::new() };
                let src = format!("let 1 = {name} else {{ return; }}; {{ let 1 = {nested} else {{ return; }}; }}");
                let want = format!(
                    "let 1 = {name}{at}else {{\n    return;\n}};\n{{\n    let 1 = {nested}{at}{}else {{\n        return;\n    }};\n}}\n",
                    indent(4)
                );
                let out = crate::format_with_width(&src, width).unwrap();
                assert_eq!(out, want);
                assert_eq!(crate::format_with_width(&out, width).unwrap(), out);
                assert_eq!(out.lines().next().map(str::len), Some(if over { line - 7 } else { line }));
            }
        }
    }

    #[test]
    fn a_chain_of_plain_calls_does_not_break() {
        // Only `.method(…)` links are breakable — there is nowhere to put a newline in `f(1)(2)`.
        assert_eq!(f("f(1)(2)(3)"), "f(1)(2)(3)\n");
    }

    #[test]
    fn a_bracketed_base_after_a_link_that_broke_internally_does_not_underflow_the_column() {
        // Guards the `line_start`/`out` desync `Mark` exists to prevent (see `mark`'s doc): `.map(...)`'s
        // own argument list overflows on its own, so `args` breaks internally and advances `line_start`
        // past `mark`; `postfix_chain` rewinds and reprints the base, a list literal, whose `bracketed`
        // call reads `col()` before any `newline()` of its own — an underflow unless the rewind
        // restored `line_start`.
        let src = "[1, 2, 3].map(aaaaaaaaaa, bbbbbbbbbb, cccccccccc, dddddddddd, eeeeeeeeee, ffffffffff, \
                    gggggggggg, hhhhhhhhhh, iiiiiiiiii, jjjjjjjjjj)";
        let out = f(src);
        assert!(out.lines().all(|l| l.len() <= MAX_WIDTH), "no line over budget: {out:?}");
    }

    #[test]
    fn last_end_rewinds_with_the_buffer() {
        // `bracketed`'s inline attempt prints every item via `expr_prec` before deciding whether to
        // keep the result. A list item that is a block expression routes through `braced` ->
        // `block_body`, which writes `self.last_end` for real, mid-speculation. If the attempt then
        // overruns, a `rewind` that does not restore `last_end` leaves it holding a value from
        // discarded work.
        //
        // That corruption never survives a full call to `bracketed`: on overrun, `bracketed`
        // unconditionally reprints every item in the fallback (fill or vertical) layout, and
        // `block_body`'s fixup writes are a pure function of the AST span — so the SAME item, reprinted
        // for real, converges back to the identical `last_end` value whether or not `Mark` carries it.
        // The corruption is only observable in the WINDOW between `rewind` and that reprint, which no
        // caller reads today (`block_body`/`program` read `last_end` only immediately after their own
        // unconditional fixup, or skip the read entirely on `first = true`). So this test drives
        // `bracketed`'s speculative phase directly — the same sequence `bracketed` itself runs — and
        // inspects `last_end` in that window, rather than relying on final output (which is identical
        // whether or not `Mark` carries `last_end`).
        //
        // Two list items: a block (so a real `block_body` write happens mid-speculation) followed by an
        // identifier wide enough that the combined line — the block's closing `}`, `, `, the identifier,
        // and the closing `]` — overruns MAX_WIDTH, exactly the condition `bracketed` checks via `col()`
        // before deciding to rewind.
        let wide = "a".repeat(130);
        let src = format!("[{{ let x = 1; x }}, {wide}]");
        let (program, diags) = parse(&src);
        assert!(diags.is_empty(), "test input must parse: {diags:?}");
        let program = program.expect("parses");
        let tail = program.block.tail.as_ref().expect("single tail expression");
        let Expr::List { items, .. } = &**tail else { panic!("expected a list literal: {tail:?}") };

        let mut pr = Printer::new(&src, &[]);
        let last_end_before = pr.last_end;

        // Replicate `bracketed`'s speculative phase exactly (mark, print every item inline, check the
        // same overrun condition) instead of calling `bracketed` itself: `bracketed`'s own fallback
        // would immediately reprint the block and self-heal `last_end` before this test could observe
        // the corruption.
        let mark = pr.mark();
        pr.out.push('[');
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                pr.out.push_str(", ");
            }
            pr.expr_prec(item, 0);
        }
        pr.out.push(']');
        assert!(pr.col() > MAX_WIDTH, "the attempt must actually overrun to exercise a rewind: col={}", pr.col());
        assert_ne!(
            pr.last_end, last_end_before,
            "the block's speculative print must touch last_end for the scenario to be meaningful"
        );

        pr.rewind(mark);
        assert_eq!(
            pr.last_end, last_end_before,
            "last_end must rewind with the buffer, not remain corrupted after rewind"
        );
    }

    #[test]
    fn a_single_blank_line_between_statements_survives() {
        assert_eq!(f("let a = 1;\n\nlet b = 2;\nb"), "let a = 1;\n\nlet b = 2;\nb\n");
    }

    #[test]
    fn runs_of_blank_lines_collapse_to_one() {
        assert_eq!(f("let a = 1;\n\n\n\n\nlet b = 2;\nb"), "let a = 1;\n\nlet b = 2;\nb\n");
    }

    #[test]
    fn no_blank_line_is_kept_just_after_the_open_brace() {
        assert_eq!(f("fn g(){\n\n  1\n}\ng()"), "fn g() {\n    1\n}\ng()\n");
    }

    #[test]
    fn no_blank_line_is_kept_just_before_the_close_brace() {
        assert_eq!(f("fn g(){\n  1\n\n}\ng()"), "fn g() {\n    1\n}\ng()\n");
    }

    #[test]
    fn no_blank_line_at_the_start_of_the_file() {
        assert_eq!(f("\n\n\nlet a = 1;\na"), "let a = 1;\na\n");
    }

    #[test]
    fn blank_lines_inside_a_block_survive() {
        assert_eq!(
            f("fn g(){ let a = 1;\n\nlet b = 2;\na + b } g()"),
            "fn g() {\n    let a = 1;\n\n    let b = 2;\n    a + b\n}\ng()\n"
        );
    }

    #[test]
    fn runs_of_blank_lines_collapse_to_one_inside_a_block() {
        // `runs_of_blank_lines_collapse_to_one` above only exercises the collapse rule at top level;
        // `blank_lines_inside_a_block_survive` only exercises a nested block with a SINGLE blank line.
        // Neither pins the collapse rule nested, so this mirrors the latter's shape with a run of five
        // blank lines in place of one.
        assert_eq!(
            f("fn g(){ let a = 1;\n\n\n\n\nlet b = 2;\na + b } g()"),
            "fn g() {\n    let a = 1;\n\n    let b = 2;\n    a + b\n}\ng()\n"
        );
    }

    #[test]
    fn binding_powers_match_the_parser() {
        // Enumerated rather than derived: `parser::infix_op` maps TOKENS to (op, bp) and is private
        // to that module, so the only mechanical link available is this table, checked by parsing.
        // Each case is a program whose tree depends on the two tables agreeing.
        for (src, expected) in [
            ("1 + 2 * 3", "1 + 2 * 3"),
            ("1 * 2 + 3", "1 * 2 + 3"),
            ("(1 + 2) * 3", "(1 + 2) * 3"),
            ("1 == 2 + 3", "1 == 2 + 3"),
            ("(1 == 2) == 3", "1 == 2 == 3"),
            ("1 == (2 == 3)", "1 == (2 == 3)"),
            ("(a || b) && c", "(a || b) && c"),
            ("a || b && c", "a || b && c"),
            ("!(a && b)", "!(a && b)"),
            ("!(a * b)", "!(a * b)"),
            ("(!a).m()", "(!a).m()"),
            ("!a.m()", "!a.m()"),
            ("!!a", "!!a"),
            ("(12 / 2) * 3", "12 / 2 * 3"),
            ("12 / (2 * 3)", "12 / (2 * 3)"),
            ("1 + 7 % 4", "1 + 7 % 4"),
            ("(1 + 7) % 4", "(1 + 7) % 4"),
        ] {
            assert_eq!(p(src), expected, "for {src:?}");
        }
    }

    #[test]
    fn an_own_line_comment_prints_above_the_construct_it_precedes() {
        assert_eq!(f("// why\nlet a = 1;\na"), "// why\nlet a = 1;\na\n");
    }

    #[test]
    fn a_trailing_comment_stays_on_its_line_with_exactly_one_space() {
        assert_eq!(f("let a = 1;   // note\na"), "let a = 1; // note\na\n");
    }

    #[test]
    fn a_comment_takes_the_indentation_of_what_it_anchors_to_and_gains_no_space() {
        assert_eq!(
            f("fn g(){\n// inner\nlet a = 1;\na\n}\ng()"),
            "fn g() {\n    // inner\n    let a = 1;\n    a\n}\ng()\n"
        );
    }

    #[test]
    fn comment_text_is_copied_byte_for_byte_with_trailing_space_trimmed() {
        assert_eq!(f("let a = 1; //   spaced   \na"), "let a = 1; //   spaced\na\n");
        assert_eq!(f("let a = 1; //no space after slashes\na"), "let a = 1; //no space after slashes\na\n");
    }

    #[test]
    fn a_comment_after_the_last_construct_still_prints() {
        assert_eq!(f("let a = 1;\na\n// last word\n"), "let a = 1;\na\n// last word\n");
    }

    #[test]
    fn a_comment_inside_a_list_forces_the_list_to_break() {
        // THE HAZARD THIS RULE EXISTS FOR: `//` runs to end of line, so `[1, // first 2]` is not an
        // ugly rendering of the input — it is a one-element list, or a parse error.
        let out = f("let xs = [\n1, // first\n2,\n];\nxs");
        assert_eq!(out, "let xs = [\n    1, // first\n    2,\n];\nxs\n");
        let (reparsed, diags) = crate::parser::parse_full(&out);
        assert!(diags.is_empty(), "output must reparse: {diags:?}");
        assert!(reparsed.is_some());
    }

    /// Assert a formatted output both matches exactly and reparses cleanly. Shared by the bracket-edge
    /// comment reproductions below, which all need both checks.
    fn assert_formats_and_reparses(src: &str, expected: &str) {
        let out = f(src);
        assert_eq!(out, expected, "for {src:?}");
        let (reparsed, diags) = crate::parser::parse_full(&out);
        assert!(diags.is_empty(), "output must reparse: {diags:?}\n{out}");
        assert!(reparsed.is_some());
    }

    #[test]
    fn a_comment_trailing_a_lists_last_element_forces_the_break_and_stays_attached() {
        // A comment between the last element and the closing `]`: if the span `must_break` tests ran only
        // first-element-start..last-element-end (see `bracketed`'s `region` doc), the comment would fall
        // outside it, `must_break` would miss it, the list would print inline (the path that never
        // flushes), and the comment would resurface at the next statement boundary, reattached to an
        // unrelated `;` and inventing a blank line.
        assert_formats_and_reparses(
            "let xs = [1, 2 // trailing\n];\nlet y = 3;\ny",
            "let xs = [\n    1,\n    2, // trailing\n];\nlet y = 3;\ny\n",
        );
    }

    #[test]
    fn a_comment_trailing_a_calls_last_argument_forces_the_break_and_stays_attached() {
        // Same hazard, on a call's argument list, where it would print `"f(1) // trailing\n"` — the
        // call staying inline and the comment jumping past the `)`.
        assert_formats_and_reparses("f(1 // trailing\n)", "f(\n    1, // trailing\n)\n");
    }

    #[test]
    fn a_comment_leading_a_list_forces_the_break() {
        // Same hazard, on the OTHER edge: a comment between `[` and the first element also falls
        // outside a first-element-start..last-element-end span.
        assert_formats_and_reparses("[ // leading\n1, 2]", "[ // leading\n    1,\n    2,\n]\n");
    }

    #[test]
    fn a_comment_leading_a_calls_argument_list_forces_the_break() {
        // Same hazard, on a call's argument list: a comment between `(` and the first argument.
        assert_formats_and_reparses("f( // leading\n1, 2)", "f( // leading\n    1,\n    2,\n)\n");
    }

    #[test]
    fn a_comment_only_file_has_no_leading_blank_line() {
        // `program`'s trailing `flush_before` has to pass the loop's own `first` flag:
        // hardcoding `first = false` would open content that is entirely comments with a blank line it was
        // never given, violating `no_blank_line_at_the_start_of_the_file`.
        assert_formats_and_reparses("\n\n// only", "// only\n");
    }

    #[test]
    fn a_comment_only_block_body_has_no_leading_blank_line() {
        // Same hazard in `block_body`'s trailing `flush_before(block.span.end, first)`: passing `false`
        // there would print `"fn g() {\n\n    // only\n}\ng()\n"`, violating
        // `no_blank_line_is_kept_just_after_the_open_brace`.
        assert_formats_and_reparses("fn g() {\n\n// only\n}\ng()", "fn g() {\n    // only\n}\ng()\n");
    }

    #[test]
    fn a_comment_flushed_from_a_statement_interior_invents_no_blank_line() {
        // `last_end` is maxed, not assigned: a comment emitted from a position with no flush point of
        // its own — the whole statement is already in `out` by the time the next flush point arrives
        // — would move the cursor BACKWARDS relative to the buffer. The following
        // `blank_between(last_end, next_start)` would then measure a gap running across the REST OF
        // THE STATEMENT rather than across whitespace, count its newlines, and invent a blank line.
        // WHERE the comment lands is a separate, deliberately open question (design §17); that it
        // does not drag a blank line along with it is not.
        assert_eq!(f("let a = // c\n1;\nb"), "let a = 1; // c\nb\n");
        assert_eq!(f("let mut a = 1;\na = // c\n2;\na"), "let mut a = 1;\na = 2; // c\na\n");
        assert_eq!(f("let f = |x| // c\nx;\nf(1)"), "let f = |x| x; // c\nf(1)\n");
    }

    #[test]
    fn a_trailing_comment_that_opens_the_file_gains_no_leading_space() {
        // The trailing branch of `flush_before` must not push its separating space onto an empty
        // buffer (its `col() == 0` arm indents instead): the space would become the file's first byte,
        // and not a fixed point, since reformatting lexes a line-leading `//` as own-line and drops it.
        //
        // The input is parenthesised for a reason. Every other way of putting a trailing comment at
        // the head of a file is closed: a comment with nothing but whitespace before it is `own_line`
        // by construction (`lexer::own_line_at`), and every `Expr` variant's span starts at its own
        // first token — including `Expr::Block`, whose span the parser starts at the `{`. `Expr` has
        // no `Paren` variant, so `(` is the one opening token that survives into printed output
        // without a span of its own, leaving `( // c` as the remaining door into this branch.
        assert_formats_and_reparses("( // c\n1 + 2)", "// c\n1 + 2\n");
    }

    #[test]
    fn a_broken_list_gains_no_blank_line_just_inside_its_own_bracket() {
        // §5's "no blank line just inside a brace" holds for `[` as well as `{`. A `vertical_rows` that
        // hardcoded `first = false` would have `open_line` measure the gap from the PREVIOUS
        // STATEMENT's end to the first element's start — a range crossing the `[` and the newline after
        // it. Then the first input would not be idempotent (pass 2 would gain `"[\n\n    1,"`), and the
        // second, already in this shape, would gain the blank line on pass ONE and then be a fixed
        // point, so idempotence could not catch it at all.
        assert_formats_and_reparses(
            "let a = 1;\nlet xs = [1, // c\n2];\nxs",
            "let a = 1;\nlet xs = [\n    1, // c\n    2,\n];\nxs\n",
        );
        assert_formats_and_reparses(
            "let a = 1;\nlet xs = [\n    1, // first\n    2,\n];\n0",
            "let a = 1;\nlet xs = [\n    1, // first\n    2,\n];\n0\n",
        );
    }

    #[test]
    fn a_block_element_starts_at_its_own_open_brace() {
        // `parse_block_body` starts a `Block`'s span at the first token INSIDE the braces, so
        // `Expr::Block` must not adopt it unchanged: the printer reads `item.span().start` as "the
        // offset this item's printed text begins at", and one pointing PAST the `{` has two
        // consequences, both pinned here: a comment between `{` and the first statement counts as
        // preceding the whole block and escapes its braces, and `blank_between` measures a gap running
        // across the `{` and its newline and invents a blank line.
        assert_formats_and_reparses(
            "let xs = [{ // c\nlet a = 1; a }, 2];\nxs",
            "let xs = [\n    { // c\n        let a = 1;\n        a\n    },\n    2,\n];\nxs\n",
        );
    }

    #[test]
    fn a_comment_inside_an_empty_bracket_pair_stays_inside_it() {
        // If `bracketed`'s `items.is_empty()` early return ran BEFORE `must_break` is computed, §7's
        // forced break would be skipped for exactly the constructs whose entire content is a comment,
        // and the comment would escape its own brackets and reattach to whatever flushed next:
        // `"let xs = []; // inside\n\nxs\n"` and `"f() // inside\n"` — the anchoring property sees
        // both as a comment at bracket depth 1 dropping to depth 0.
        assert_formats_and_reparses("let xs = [ // inside\n];\nxs", "let xs = [ // inside\n];\nxs\n");
        assert_formats_and_reparses("f( // inside\n)", "f( // inside\n)\n");
        // The own-line spelling takes the body indent, like any other own-line comment.
        assert_formats_and_reparses("let xs = [\n// inside\n];\nxs", "let xs = [\n    // inside\n];\nxs\n");
        // And an empty pair with NO comment is untouched — the early return still fires.
        assert_eq!(f("let xs = [];\nf()"), "let xs = [];\nf()\n");
    }

    #[test]
    fn a_comment_on_its_own_line_before_the_closing_bracket_stays_inside() {
        // Every caller of `bracketed` has a row, and the empty struct literal the last one. If the last
        // element's flush stopped at the end of its source line, the comment would wait for the next
        // flush and land outside the bracket.
        for (src, expected) in [
            ("let xs = [\n1,\n2\n// tail\n];\nxs", "let xs = [\n    1,\n    2,\n    // tail\n];\nxs\n"),
            ("let xs = [1, 2,\n\n// tail\n];\nxs", "let xs = [\n    1,\n    2,\n\n    // tail\n];\nxs\n"),
            (
                "let xs = [1, 2, // two\n\n// tail\n\n];\nxs",
                "let xs = [\n    1,\n    2, // two\n\n    // tail\n];\nxs\n",
            ),
            ("let xs = [1, 2\n, // tail\n];\nxs", "let xs = [\n    1,\n    2, // tail\n];\nxs\n"),
            (
                "let xs = [[1\n// in\n]\n// out\n];\nxs",
                "let xs = [\n    [\n        1,\n        // in\n    ],\n    // out\n];\nxs\n",
            ),
            ("let t = (1, 2\n// tail\n);\nt", "let t = (\n    1,\n    2,\n    // tail\n);\nt\n"),
            ("let (a, _\n// tail\n) = (1, 2);\na", "let (\n    a,\n    _,\n    // tail\n) = (1, 2);\na\n"),
            ("f(1, 2\n// tail\n)", "f(\n    1,\n    2,\n    // tail\n)\n"),
            ("f(1)(2\n// tail\n)", "f(1)(\n    2,\n    // tail\n)\n"),
            ("xs.append(ys\n// tail\n).len()", "xs\n    .append(\n        ys,\n        // tail\n    )\n    .len()\n"),
            ("assert(a, \"m\"\n// tail\n);", "assert(\n    a,\n    \"m\",\n    // tail\n);\n"),
            ("panic(\"m\"\n// tail\n)", "panic(\n    \"m\",\n    // tail\n)\n"),
            ("let a = 1;\nlet e = E {\n// tail\n};\ne", "let a = 1;\nlet e = E {\n    // tail\n};\ne\n"),
        ] {
            assert_formats_and_reparses(src, expected);
            assert_eq!(f(expected), expected, "not settled after one run for {src:?}");
        }
    }

    #[test]
    fn a_later_sibling_construct_on_the_same_line_does_not_donate_its_comment() {
        // §17.7. `vertical_rows` has to cap the LAST element's flush at this construct's own close:
        // without the cap it takes every comment left in the file, here the `// c` of the sibling that
        // follows.
        assert_formats_and_reparses(
            "fn e(x) { x }\n[{ e({}) }, [1 // c\n]]",
            "fn e(x) {\n    x\n}\n[\n    {\n        e(\n            {\n            },\n        )\n    },\n    [\n        1, // c\n    ],\n]\n",
        );
    }

    #[test]
    fn a_later_sibling_construct_on_the_same_line_does_not_starve_an_empty_bracket_pair() {
        // §17.7. Same root cause as the test above, but the donated comment is the ENTIRE content of
        // the next construct — an empty bracket pair whose only reason to break at all is that comment.
        // `indent()` called unconditionally inside `if must_break`, with nothing left to flush, would
        // leave `[    ]`, an empty bracket pair holding four columns of bare whitespace.
        assert_formats_and_reparses(
            "fn e(x) { x }\n[e({}), [ // c\n]]",
            "fn e(x) {\n    x\n}\n[\n    e(\n        {\n        },\n    ),\n    [ // c\n    ],\n]\n",
        );
    }

    #[test]
    fn flushing_a_comment_always_ends_the_line_itself() {
        // §7: "the emit-comment path writes the newline itself — not a case for a caller to
        // remember." If `flush_before` wrote no newline, each of its callers would have to, and one
        // that forgot would print an argument list onto a just-flushed comment, so that
        // `f(1) // note\n(2)` reparses with the call gone.
        //
        // Asserted against `flush_before` directly rather than through output, because output only
        // shows that today's callers happen to be right. Each input reaches the flush in a different
        // buffer state and each prefix puts it at a different column; the postcondition is the same in
        // all of them.
        for src in [
            "// own line\n1",
            "1 // trailing\n+ 2",
            "// one\n// two\n1",
            "1 // trailing\n// then own line\n+ 2",
            "let a = // interior\n1;\na",
        ] {
            let (parsed, diags) = crate::parser::parse_full(src);
            assert!(diags.is_empty(), "test input must parse: {diags:?}");
            let parsed = parsed.expect("parses");
            for prefix in ["", "x", "    x"] {
                let mut pr = Printer::new(parsed.src, &parsed.comments);
                pr.out.push_str(prefix);
                assert!(pr.flush_before(usize::MAX, false), "{src:?} must have something to flush");
                assert!(pr.out.ends_with('\n'), "{src:?} at prefix {prefix:?} left the line open: {:?}", pr.out);
            }
        }
    }

    #[test]
    fn blank_lines_measure_against_a_comment_when_one_sits_between() {
        assert_eq!(f("let a = 1;\n\n// note\nlet b = 2;\nb"), "let a = 1;\n\n// note\nlet b = 2;\nb\n");
        assert_eq!(f("let a = 1;\n// note\n\nlet b = 2;\nb"), "let a = 1;\n// note\n\nlet b = 2;\nb\n");
    }

    #[test]
    fn a_comment_between_chain_links_stays_trailing_the_link_it_followed() {
        // If `bracketed`'s region for a call/method link started at the END of the PREVIOUS link
        // (`callee.span().end` / `recv.span().end`), not at this link's own `(`, a comment trailing
        // `.first(1)` would fall inside `.second`'s region, force `.second`'s OWN argument list to
        // break, and print just after `.second`'s `(` — attached to the wrong call:
        // `"xs\n    .first(1)\n    .second( // note\n        2,\n    )\n"`.
        //
        // The comment stays on `.first(1)`'s line, the chain breaks one link per line to make room for
        // it, and the break goes no further than the comment requires: `.second`'s own argument list
        // stays INLINE, since nothing about `(2)` itself holds a comment.
        assert_formats_and_reparses("xs.first(1) // note\n.second(2)", "xs\n    .first(1) // note\n    .second(2)\n");
    }

    #[test]
    fn a_comment_trailing_the_bare_receiver_stays_before_the_first_link() {
        // Same hazard, one link shorter: the comment trails the bare receiver `xs`, before any `.` at
        // all, and such a region would absorb it into `.first`'s argument list.
        assert_formats_and_reparses("xs // note\n.first(1)", "xs // note\n    .first(1)\n");
    }

    #[test]
    fn a_comment_genuinely_inside_an_argument_list_still_forces_that_list_to_break() {
        // The other direction: a `region` that is only the link's own `(...)` must still catch a
        // comment that is actually inside the parens. A comment inside `.second`'s own argument list
        // forces THAT list to break internally — `must_break` fires — which in turn introduces a
        // newline before `postfix_chain`'s own `fits_inline` check runs, so the whole chain converges
        // on the same one-link-per-line form a too-long chain would (`fits_inline_since`'s "half-broken
        // hybrid" avoidance).
        assert_formats_and_reparses(
            "xs.first(1).second(2 // inside\n)",
            "xs\n    .first(1)\n    .second(\n        2, // inside\n    )\n",
        );
    }

    #[test]
    fn a_connector_comment_containing_an_open_paren_does_not_fool_the_bracket_scan() {
        // `xs // (\n.first(1)` is legal input: the comment's TEXT contains a `(`, so a naive
        // `str::find('(')` from `recv.span().end` would land inside the comment and misplace the
        // region. `open_paren_after` must skip past the comment span and keep scanning to the real `(`.
        assert_formats_and_reparses("xs // (\n.first(1)", "xs // (\n    .first(1)\n");
    }

    #[test]
    fn a_short_chain_with_an_inter_link_comment_is_not_force_broken_beyond_the_comment() {
        // A two-link chain that would otherwise fit on one line must not be forced into the full
        // vertical form when the only thing that actually needs a break is the comment's own
        // end-of-line. This is the same shape as
        // `a_comment_between_chain_links_stays_trailing_the_link_it_followed` but asserts the
        // negative space directly: nothing downstream of the comment (here, `.b(2)`'s own argument
        // list) is touched, and the chain is short enough that width alone would never have forced
        // a break.
        assert_formats_and_reparses("xs.a(1) // note\n.b(2)", "xs\n    .a(1) // note\n    .b(2)\n");
    }

    #[test]
    fn a_connector_comment_in_an_all_call_chain_survives_a_later_forced_break() {
        // An all-`Call` chain has to reach the connector-flushing loop: `breakable` (true only when a
        // `Link::Method` exists) must not gate the early return too, or the comment drifts until the
        // next thing that breaks, which here is the third call's own wide argument — landing inside
        // the THIRD call's parentheses, two links from where it was written.
        let wide = "a".repeat(130);
        let src = format!("f(1) // note\n(2)({wide})");
        let expected = format!("f(1) // note\n    (2)(\n        {wide},\n    )\n");
        assert_eq!(f(&src).matches("//").count(), 1, "exactly one comment in the source");
        assert_formats_and_reparses(&src, &expected);
        assert_eq!(expected.matches("//").count(), 1, "comment emitted exactly once, not lost or doubled");
    }

    #[test]
    fn a_connector_comment_in_an_all_call_chain_survives_when_nothing_else_breaks() {
        // Same hazard, one call shorter and with no width pressure at all: nothing else in the chain
        // forces a break, so the comment would drift all the way to the program's trailing catch-all
        // flush, attached to the whole chain's end rather than to the call it actually followed.
        assert_eq!(f("f(1) // note\n(2)").matches("//").count(), 1);
        assert_formats_and_reparses("f(1) // note\n(2)", "f(1) // note\n    (2)\n");
    }

    #[test]
    fn a_connector_comment_before_a_bare_call_link_in_a_mixed_chain_does_not_swallow_the_call() {
        // A connector comment before a bare `Call` link (legal: `xs.first(1)(2)` is `(2)` called on
        // `.first(1)`'s result) reaches the vertical reprint's `Link::Call` arm with the line already
        // ended by `flush_before`, so the arm only indents at column 0 and `(2)` opens its own line. A
        // `Link::Method` ends its line itself. Without a line end after the flushed trailing `// note`,
        // the comment absorbs the `(2)` that followed it on the same physical line —
        // `"xs\n    .first(1) // note(2)\n    .second(3)\n"`, which reparses to `xs.first(1).second(3)` —
        // the whole `(2)` call silently dropped, not merely misplaced. A `Call` link with nothing to
        // flush still glues to the previous link.
        let src = "xs.first(1) // note\n(2).second(3)";
        assert_eq!(f(src).matches("//").count(), 1, "exactly one comment in the source");
        assert_formats_and_reparses(src, "xs\n    .first(1) // note\n    (2)\n    .second(3)\n");
    }

    #[test]
    fn a_connector_comment_before_a_method_link_in_a_mixed_chain_is_unaffected() {
        // The `Link::Call` arm's column-0 indent must not change what `Link::Method` does — it ends its
        // own line with `end_line`, which is a no-op at column 0. A mixed chain (both link kinds
        // present) with the connector comment before the METHOD link exercises that arm.
        let src = "xs(1).second(2) // note\n.third(3)";
        assert_eq!(f(src).matches("//").count(), 1, "exactly one comment in the source");
        assert_formats_and_reparses(src, "xs(1)\n    .second(2) // note\n    .third(3)\n");
    }

    #[test]
    fn an_all_call_chain_with_no_comment_still_never_rewinds_for_width() {
        // `a_connector_comment_in_an_all_call_chain_survives_a_later_forced_break` with the comment
        // removed: the third call's wide argument still overruns `MAX_WIDTH` and `bracketed` still
        // breaks THAT argument list vertically on its own (introducing a newline into `self.out` since
        // `mark`), but with no connector comment, `has_connector_comment` is false, so `!breakable`
        // alone is enough to return early and keep the FIRST attempt's output — no chain-level rewind,
        // no `self.level` indent bump. `fits_inline` is irrelevant here, which is exactly what proves
        // the width check does not decide a `!breakable` chain's output.
        let wide = "a".repeat(130);
        let src = format!("f(1)(2)({wide})");
        assert_formats_and_reparses(&src, &format!("f(1)(2)(\n    {wide},\n)\n"));
    }

    #[test]
    fn every_comment_survives_regardless_of_where_it_sits() {
        let src = "// a\nfn g(a) { // b\n  // c\n  a // d\n} // e\n// f\ng(1) // g\n// h";
        let out = f(src);
        let count = |s: &str| s.matches("//").count();
        assert_eq!(count(&out), count(src), "no comment dropped:\n{out}");
    }

    #[test]
    fn an_error_node_prints_back_the_source_it_could_not_parse() {
        use crate::ast::{Block, Program, Stmt};
        use crate::parser::Parsed;
        // The span indexes `src`, so the printer echoes the bytes rather than inventing text. The
        // assertion names the exact slice: a printer that emitted a placeholder like `<error>`
        // would satisfy "output is non-empty" but not this.
        let src = "let x = 1;\n$$$ nonsense\n";
        let program = Program {
            block: Block {
                stmts: vec![Stmt::Error { span: Span::new(11, 23) }],
                tail: None,
                span: Span::new(0, src.len()),
            },
            language: crate::language::Language::Redextape,
            curried: false,
        };
        let parsed = Parsed { program, comments: Vec::new(), src };
        // The full output, not just a substring: a broken arm that echoed all of `self.src` instead of
        // `self.src[span]` would still contain "$$$ nonsense" (it is a substring of `src` too), so only
        // equality against the complete printed program pins the arm to the span it was given. The
        // expected value is exactly the span slice (`src[11..23]`) plus the one trailing newline `print`
        // appends: this program has a single top-level statement and no comments, so nothing else — no
        // indent (top-level, `level == 0`), no tail, no flushed comment — contributes any other byte.
        assert_eq!(print(&parsed), "$$$ nonsense\n");
    }

    // --- `match` ---

    #[test]
    fn a_match_prints_one_arm_per_line_with_its_commas() {
        assert_eq!(
            f("match x { 0 | 1 => 10, y if y > 10 => 20, _ => 30 }"),
            "match x {\n    0 | 1 => 10,\n    y if y > 10 => 20,\n    _ => 30,\n}\n"
        );
        // A braced body takes no comma, and the formatter does not add one.
        assert_eq!(
            f("match x { 0 => { 1 } _ => if true { 2 } else { 3 } }"),
            "match x {\n    0 => {\n        1\n    }\n    _ => if true {\n        2\n    } else {\n        3\n    }\n}\n"
        );
    }

    #[test]
    fn a_pattern_prints_as_written() {
        let src = "match t {\n    (a, [b, c @ ..]) => 1,\n    ('c', \"s\", true, [], [_, ..]) => 2,\n    (1 | 2, _) | (_, 3) => 3,\n}\n";
        assert_eq!(f(src), src);
        // An alternative inside an alternative keeps its parentheses, so it reads as it parses.
        assert_eq!(f("match x { (1 | 2) | 3 => 0, _ => 1 }"), "match x {\n    (1 | 2) | 3 => 0,\n    _ => 1,\n}\n");
        assert_eq!(f("let (a, _, (b, c)) = t; a"), "let (a, _, (b, c)) = t;\na\n");
    }

    #[test]
    fn a_comment_above_an_arm_stays_above_it() {
        let src = "match x {\n    // zero\n    0 => 1,\n    // the rest\n    _ => 2, // trailing\n}\n";
        assert_eq!(f(src), src);
    }

    /// After a braced body the comma is dropped, except before a pattern that opens with `(`, which
    /// would otherwise read back as a call on the block.
    #[test]
    fn a_braced_arm_keeps_its_comma_before_a_parenthesized_pattern() {
        let src = "match t {\n    (0, 0) => {\n        1\n    },\n    (1, _) | (_, 1) => if true {\n        2\n    } else {\n        3\n    },\n    (_, _) => 4,\n}\n";
        assert_eq!(f(src), src);
        assert_eq!(f(&src.replace('\n', " ")), src);
        let grouped = "match n {\n    0 => {\n        1\n    },\n    (-3 | 3) | 4 => 2,\n    _ => 3,\n}\n";
        assert_eq!(f(grouped), grouped);
        // Before any other pattern, the comma goes.
        assert_eq!(f("match t { 0 => { 1 }, _ => 2 }"), "match t {\n    0 => {\n        1\n    }\n    _ => 2,\n}\n");
    }

    #[test]
    fn return_keeps_its_parens_as_an_operand_and_break_as_a_callee() {
        assert_eq!(p("(return 1) + 2"), "(return 1) + 2");
        assert_eq!(p("1 + (return)"), "1 + (return)");
        assert_eq!(p("(break)(1)"), "(break)(1)");
        assert_eq!(p("(continue).m()"), "(continue).m()");
        assert_eq!(p("f(return 1, break)"), "f(return 1, break)");
    }

    /// `break` with or without a value binds as loosely as `return`, so as an operand it keeps the
    /// parentheses that stop its value swallowing the rest.
    #[test]
    fn loop_and_break_values_round_trip() {
        assert_eq!(p("loop { break 1 }"), "loop {\n    break 1\n}");
        assert_eq!(p("(break 1) + 2"), "(break 1) + 2");
        assert_eq!(p("(break) + 2"), "(break) + 2");
        assert_eq!(p("break (1 + 2)"), "break 1 + 2");
        assert_eq!(p("1 + loop { break 2 }"), "1 + loop {\n    break 2\n}");
        let src = "let v = match o { Option::Some(x) => x, Option::None => return 0 };";
        assert_eq!(f(src), "let v = match o {\n    Option::Some(x) => x,\n    Option::None => return 0,\n};\n");
        for src in ["let r = loop { if i == 5 { break s; } i += 1; };", "loop {\n    loop {}\n}\n"] {
            assert_eq!(f(&f(src)), f(src), "{src}");
        }
    }

    /// Each head on the left of its form prints as the right one, and the right one as itself.
    #[test]
    fn a_head_keeps_only_the_parentheses_it_needs() {
        let bare = [
            "break",
            "break 'a",
            "continue",
            "continue 'a",
            "break 1",
            "break 'a 1",
            "return 1",
            "break x.f",
            "return f(x)",
            "break o?",
            "break --1",
            "break x + 1",
            "return x == [x]",
            "break (|| x) + 1",
            "break (P { x: 1 }) == 1",
            "break ({ 1 }.f)(1)",
            "break ({ 1 } + 1) * 2",
            "return 2 * (1 + x)",
            "break 1 + (1 + x)",
            "break continue",
            "return continue 'a",
            "break 1..2",
            "break || 1",
            "|| 1",
            "|| { 1 }",
            "|| x.f",
            "|| O::N",
            "|| return 1",
            "|| return { 1 }",
            "|| return { 1 }.f + 1",
            "|| return P { x: 1 }",
            "|| return 1 + P { x: 1 }",
            "|| x + 1",
            "|| (P { x: 1 }).f",
            "!continue",
            "1 + continue",
        ];
        let grouped = [
            "return",
            "break { }",
            "break 'a { 1 }",
            "return { 1 } + 1",
            "break { 1 }.f",
            "break { (1, 2) }.0",
            "return { o }?",
            "break { 1 }..2",
            "break x",
            "break 'a x",
            "return x",
            "break 1 + x",
            "break !x",
            "break --x",
            "break 0..x",
            "break O::N",
            "return 1 == O::N",
            "break break",
            "break return",
            "return break 'a",
            "break P { x: 1 }",
            "return x == P { x: 1 }",
            "break |y| y",
            "break || O::N",
            "break || P { x: 1 }",
            "break || continue",
            "|x| x",
            "|| 1 + x",
            "|| return",
            "|| break",
            "|| continue",
            "|| return O::N",
            "|| break P { x: 1 }",
            "|| P { x: 1 }",
            "P { x: 1 }",
        ];
        // Each of these prints as it stands: what is inside other brackets, and the parentheses an operand needs.
        let as_written = [
            "1 + (return)",
            "x == (P { x: 1 })",
            "f(return, |x| x, P { x: 1 })",
            "[continue]",
            "(1 + P { x: 1 }) * 2",
            "break (return { 1 })",
        ];
        let laid_out = |head: &str| {
            head.replace("{ }", "{\n    }")
                .replace("{ 1 }", "{\n        1\n    }")
                .replace("{ o }", "{\n        o\n    }")
                .replace("{ (1, 2) }", "{\n        (1, 2)\n    }")
        };
        let cases = bare
            .iter()
            .map(|head| (format!("({head})"), (*head).to_string()))
            .chain(grouped.iter().map(|head| (format!("({head})"), format!("({head})"))))
            .chain(as_written.iter().map(|head| ((*head).to_string(), (*head).to_string())));
        for (head, printed) in cases {
            for (src, want) in [
                ("'a: while true { while HEAD { } }", "    while HEAD {\n    }\n"),
                ("'a: while true { if HEAD { } }", "    if HEAD {\n    }\n"),
                ("'a: while true { for x in HEAD { } }", "    for x in HEAD {\n    }\n"),
                ("'a: while true { match HEAD { _ => 1 } }", "    match HEAD {\n        _ => 1,\n    }\n"),
                ("'a: while true { if let 1 = HEAD { } }", "    if let 1 = HEAD {\n    }\n"),
                ("'a: while true { while let 1 = HEAD { } }", "    while let 1 = HEAD {\n    }\n"),
            ] {
                let want = format!("'a: while true {{\n{}}}\n", want.replace("HEAD", &laid_out(&printed)));
                assert_eq!(f(&src.replace("HEAD", &head)), want);
                assert_eq!(f(&want), want);
            }
        }
        // A value that ends in a `}` leaves the next `{` to the body.
        assert_eq!(
            f("loop { if (break match x { _ => 1 }) { } }"),
            "loop {\n    if break match x {\n        _ => 1,\n    } {\n    }\n}\n"
        );
        // Inside the braces of a `match` that is a head, nothing needs them.
        assert_eq!(
            f("while (match x { y if (P { x: 1 }) == y => (return), _ => (|x| x) }) { }"),
            "while match x {\n    y if P { x: 1 } == y => return,\n    _ => |x| x,\n} {\n}\n"
        );
    }

    /// Every exit, with every kind of value, in every head and before an `else`: the text parses to the tree it was
    /// printed from. The parentheses written here are what the tree does not hold.
    #[test]
    fn an_exit_in_any_head_or_before_else_reads_back() {
        let values = [
            "1",
            "x",
            "{ }",
            "{ 1 }",
            "{ 1 } + 1",
            "{ f }(1)",
            "{ f }.m()",
            "if c { 1 } else { 2 }",
            "if c { }",
            "if let 1 = x { }",
            "loop { }",
            "('b: loop { })",
            "match x { _ => 1 }",
            "P { x: 1 }",
            "x == (P { x: 1 })",
            "(P { x: 1 }) == 1",
            "O::N",
            "|| O::N",
            "|y| y",
            "|y| { y }",
            "|| continue",
            "|| P { x: 1 }",
            "a && b",
            "a || b",
            "1..2",
            "return",
            "break { 1 }",
            "break 'a",
            "continue",
            "-x",
            "!{ true }",
            "(1, 2)",
            "[1]",
            "x.f()",
            "o?",
            "{ o }?",
        ];
        let mut exits: Vec<String> =
            ["continue", "continue 'a", "return", "break", "break 'a"].map(String::from).into();
        for value in values {
            exits.extend(["return", "break", "break 'a"].map(|exit| format!("{exit} ({value})")));
            // The value alone too, which a head can hold as well.
            exits.push(value.to_string());
        }
        let operands = [
            "(E)",
            "(1 + (E))",
            "((E) + 1)",
            "(x || (E))",
            "(!(E))",
            "(-(E))",
            "((E).m())",
            "((E)?)",
            "f((E))",
            "[(E)]",
            "(|x| (E))",
            "((E)..3)",
            "(0..(E))",
            "(return (E))",
            "{ E }",
        ];
        let around = [
            "if H { }",
            "if H { 1 } else { 2 }",
            "if x { 1 } else if H { 2 } else { 3 }",
            "while H { }",
            "for x in H { }",
            "for (1 | _) in [H] { }",
            "match H { _ => 1 }",
            "match x { _ if H => (H), 2 => 1, (1, 2) => (H) }",
            "if (match x { _ if H => (H) }) { }",
            "if let 1 = H { }",
            "while let 1 = H { }",
            "let 1 = (H) else { (H); };",
        ];
        for exit in &exits {
            for operand in operands {
                let head = operand.replace('E', exit);
                for around in around {
                    let src = format!("'a: while true {{ {} }}", around.replace('H', &head));
                    let out = f(&src);
                    assert_eq!(unspanned(&out), unspanned(&src), "{src}\nprinted\n{out}");
                    assert_eq!(f(&out), out, "formatting twice: {src}");
                }
            }
        }
    }

    #[test]
    fn an_open_if_statement_prints_no_semicolon() {
        assert_eq!(f("if a { b(); }; c"), "if a {\n    b();\n}\nc\n");
        assert_eq!(f("if a { b(); } else if c { d(); }"), "if a {\n    b();\n} else if c {\n    d();\n}\n");
    }

    #[test]
    fn an_if_with_else_as_a_statement_keeps_its_semicolon() {
        // Without it, the next statement's `(` would call the `if`'s value.
        assert_eq!(
            f("if a { f } else { g } let x = (1, 2); x"),
            "if a {\n    f\n} else {\n    g\n};\nlet x = (1, 2);\nx\n"
        );
    }

    #[test]
    fn an_open_if_keeps_its_parens_before_an_operator_a_call_or_a_method() {
        assert_eq!(p("(if a { b(); }) + 1"), "(if a {\n    b();\n}) + 1");
        assert_eq!(p("(if a { b(); })()"), "(if a {\n    b();\n})()");
        // A base that breaks puts the method on the next line, as `postfix_chain` does for any.
        assert_eq!(p("(if a { b(); }).m()"), "(if a {\n    b();\n})\n    .m()");
        assert_eq!(p("(if a { 1 } else { 2 }) + 1"), "if a {\n    1\n} else {\n    2\n} + 1");
    }
}
