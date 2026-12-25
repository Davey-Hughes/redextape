//! The TM text form: a flat, line-oriented, human-readable language for a `Machine`. `print_tm_mapped`
//! renders it; `parse_tm_full` reads it back; they round-trip. Reserved markers: `_` is the
//! blank symbol, `*` is the read-wildcard / write-unchanged marker, and `;` starts a comment
//! (whole-line or trailing). The round-trip guarantee — `parse_tm_full` of `print_tm_mapped(m).0` is
//! `Some(m)` with no diagnostics — holds for every `Machine` that passes `Machine::validate()` **and
//! declares `tapes <= MAX_TAPES`** — i.e. identifier-ish state names (no whitespace or reserved
//! `; * : [ ]`), data symbols outside the reserved set, and a tape count the parser will accept back.
//! `lower_tm` produces only such machines; a machine outside this representable subset is *rejected*
//! by `validate` rather than silently corrupted.
//!
//! **The tape-count clause is a real caveat, not a formality, and `validate()` does not enforce it.**
//! `validate()` places no bound on `tapes`, and an accept-only machine has no rules, so the
//! rule-arity check is vacuous for it — making `Machine { tapes: 100, states: [accept], .. }`
//! validate()-clean. `print_tm_mapped` writes `tapes 100` faithfully and `parse_tm_full` then refuses it,
//! because `MAX_TAPES` is a totality guard on untrusted input (see `build::MAX_TAPES`). The asymmetry is
//! deliberate — the guard protects a reader from a hostile file — but it means "representable" is a
//! slightly narrower set than "validate()-clean", and this is where that is written down.
//!
//! `print_tm_mapped` prints without a header, `print_tm_with` with one, and `parse_tm_full` reads either,
//! returning the header beside the machine. A file may additionally record a `TmHeader` (initial tapes,
//! plus the `encoding`/`width`/`slots`/`result` recipe for interpreting the answer — see `tm::header`'s
//! module doc for why that lives on the side rather than on `Machine`). The header is OPTIONAL, so a
//! header-less file and a headered one both parse to the same machine.
//!
//! Each printer has a `_mapped` form returning the text plus a class per span: `print_tm_mapped`, whose
//! `.0` is the header-less text, and `print_tm_with`/`print_tm_with_mapped`. The suffix means the same
//! thing here as in `print_rxm_with`/`print_rxm_with_mapped` and `print_lambda`/`print_lambda_mapped` —
//! adding it never changes WHICH text is produced, only whether the classification comes back with it.
//!
//! ## What a reader must assume beyond δ and q₀
//!
//! These are properties of the FORMAT, not of any one machine, and a foreign simulator that assumes
//! otherwise diverges silently:
//!
//! - **Each tape's head starts at cell 0** of its literal contents (an omitted `tape` line means an
//!   empty tape, whose head is at its single blank cell).
//! - **Tapes are TWO-WAY infinite.** Moving left from cell 0 is legal and yields a blank; it does not
//!   halt or error. A reader modelling a one-way tape computes a different function.
//! - **A state with no rule matching the current symbols HALTS**, and halting is not failure — the
//!   final tapes are the result. Only an `accept` state is distinguished, and only for readers that
//!   care about acceptance rather than output.

use crate::analysis::{Classified, TokenClass as C, push_span};
use crate::diagnostic::Severity;
use crate::nav::{DefKind, NameIndex};
use crate::tm::build::MAX_TAPES;
use crate::tm::comments::{self, AnchoredComment, CommentWriter, TmAnchor, TmDirective, attach};
use crate::tm::file::Form;
use crate::tm::header::{HeaderParts, TmHeader, write_header};
use crate::tm::machine::{Machine, Move, Rule, State, StateId, Symbol};
use crate::tm::symbolic;
use crate::{Diagnostic, Span};

/// One read/write entry: `*` for the wildcard (read) / unchanged (write) marker, else the symbol.
/// Takes `s` by value: `Option<Symbol>` is `Copy` (`Symbol` is `char`), so passing the 4-byte value is
/// cheaper than a reference to it (`clippy::trivially_copy_pass_by_ref`/`clippy::ref_option`).
fn write_sym(out: &mut String, spans: &mut Classified, s: Option<Symbol>) {
    let mut buf = [0u8; 4];
    let text: &str = match s {
        None => "*",
        Some(c) => c.encode_utf8(&mut buf),
    };
    push_span(out, spans, text, C::TapeSymbol);
}

/// A space-separated symbol list, as it appears inside a `[..]` group.
fn write_syms(out: &mut String, spans: &mut Classified, v: &[Option<Symbol>]) {
    for (i, s) in v.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        write_sym(out, spans, *s);
    }
}

/// A space-separated move list, as it appears inside `move [..]`.
fn write_moves(out: &mut String, spans: &mut Classified, v: &[Move]) {
    for (i, m) in v.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let text = match m {
            Move::L => "L",
            Move::R => "R",
            Move::S => "S",
        };
        push_span(out, spans, text, C::Move);
    }
}

/// The name of a state by id, or a fallback so printing never panics on a malformed `Machine`. `class`
/// is the caller's, because the same name is `Label` where it is DEFINED and `StateName` where it is
/// referenced (`start`, `goto`) — that distinction is the whole reason a renderer can link the two.
fn write_state_name(out: &mut String, spans: &mut Classified, m: &Machine, id: u32, class: C) {
    match m.states.get(id as usize) {
        Some(s) => push_span(out, spans, &s.name, class),
        None => push_span(out, spans, &format!("<state {id}>"), class),
    }
}

/// Render `m` with `h`'s directives between `start` and the states. The result is a complete,
/// self-describing `.tm` file: a reader can build the initial configuration and simulate it with no
/// knowledge of this project, and decode the answer given the encoding implementations.
#[must_use]
pub fn print_tm_with(m: &Machine, h: &TmHeader) -> String {
    print_tm_with_mapped(m, h).0
}

/// Render `m` as the readable TM text form, with NO header, plus a class per span of the produced text. A
/// machine printed without a header must be exactly as readable, and as parseable, as it would be if headers
/// did not exist. `.0` is the text alone.
#[must_use]
pub fn print_tm_mapped(m: &Machine) -> (String, Classified) {
    print_tm_inner(m, None, &[])
}

/// `print_tm_with`, plus a class per span of the produced text — header directives included.
#[must_use]
pub fn print_tm_with_mapped(m: &Machine, h: &TmHeader) -> (String, Classified) {
    print_tm_inner(m, Some(h), &[])
}

/// The one printer. The header's presence is the ONLY difference between the entry points above, which
/// is what keeps them from drifting. Spans are pushed as each piece is appended, so an offset is exact
/// by construction and nothing re-scans the output.
///
/// `comments` is `&[]` from `print_tm_mapped`/`print_tm_with_mapped`: an empty slice makes every
/// `CommentWriter` call below write nothing and `has_trailing` answer `false` for every anchor, so
/// those two entry points' output holds no comment bytes — by construction, not by care taken here.
fn print_tm_inner(
    m: &Machine,
    header: Option<&TmHeader>,
    comments: &[AnchoredComment<TmAnchor>],
) -> (String, Classified) {
    let mut out = String::new();
    let mut spans: Classified = Vec::new();
    let (o, s) = (&mut out, &mut spans);
    let cw = CommentWriter::new(comments);
    cw.own_line(o, s, TmAnchor::Tapes, "");
    push_span(o, s, "tapes", C::Keyword);
    o.push(' ');
    push_span(o, s, &m.tapes.to_string(), C::Nat);
    cw.trailing(o, s, TmAnchor::Tapes);
    o.push('\n');
    cw.own_line(o, s, TmAnchor::Start, "");
    push_span(o, s, "start", C::Keyword);
    o.push(' ');
    write_state_name(o, s, m, m.start, C::StateName);
    cw.trailing(o, s, TmAnchor::Start);
    o.push('\n');
    if let Some(h) = header {
        write_header(o, s, h, &cw);
    }
    o.push('\n');
    for (idx, st) in m.states.iter().enumerate() {
        // Definition order assigns the id, matching how `parse_tm_nav` assigns it (see the `ids`
        // map there) — the same "no caller in this tree can construct that input" argument bounds
        // this cast, since a `Vec<State>` this large cannot exist in memory.
        #[allow(clippy::cast_possible_truncation)]
        let id = idx as StateId;
        cw.own_line(o, s, TmAnchor::State(id), "");
        push_span(o, s, "state", C::Keyword);
        o.push(' ');
        push_span(o, s, &st.name, C::Label);
        push_span(o, s, ":", C::Punct);
        if st.accept {
            o.push(' ');
            push_span(o, s, "accept", C::Keyword);
            cw.trailing(o, s, TmAnchor::State(id));
            o.push('\n');
            continue;
        }
        cw.trailing(o, s, TmAnchor::State(id));
        o.push('\n');
        for (index, r) in st.rules.iter().enumerate() {
            let anchor = TmAnchor::Rule { state: id, index };
            cw.own_line(o, s, anchor, "  ");
            o.push_str("  ");
            push_span(o, s, "[", C::Punct);
            write_syms(o, s, &r.read);
            push_span(o, s, "]", C::Punct);
            o.push(' ');
            push_span(o, s, "->", C::Punct);
            o.push(' ');
            push_span(o, s, "write", C::Keyword);
            o.push(' ');
            push_span(o, s, "[", C::Punct);
            write_syms(o, s, &r.write);
            push_span(o, s, "]", C::Punct);
            push_span(o, s, ",", C::Punct);
            o.push(' ');
            push_span(o, s, "move", C::Keyword);
            o.push(' ');
            push_span(o, s, "[", C::Punct);
            write_moves(o, s, &r.moves);
            push_span(o, s, "]", C::Punct);
            push_span(o, s, ",", C::Punct);
            o.push(' ');
            push_span(o, s, "goto", C::Keyword);
            o.push(' ');
            write_state_name(o, s, m, r.next, C::StateName);
            cw.trailing(o, s, anchor);
            o.push('\n');
        }
    }
    cw.own_line(o, s, TmAnchor::Eof, "");
    (out, spans)
}

pub(super) fn err(span: Span, message: impl Into<String>) -> Diagnostic {
    Diagnostic { span, severity: Severity::Error, message: message.into() }
}

/// Diagnostics past which the parser of either form of `.tm` file only counts them, as the `.rxt` parser does: one
/// wrong `tapes` line is an error on every rule of the file.
pub(super) const MAX_REPORTED_DIAGNOSTICS: usize = 100;

/// The diagnostics of one parse. Every one is counted and the first `MAX_REPORTED_DIAGNOSTICS` are kept.
#[derive(Default)]
pub(super) struct Reported {
    kept: Vec<Diagnostic>,
    count: usize,
}

impl Reported {
    pub(super) fn push(&mut self, d: Diagnostic) {
        self.count += 1;
        if self.count <= MAX_REPORTED_DIAGNOSTICS {
            self.kept.push(d);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The diagnostics kept, then one at the end of `src` that counts the rest.
    pub(super) fn finish(mut self, src: &str) -> Vec<Diagnostic> {
        if let Some(n) = self.count.checked_sub(MAX_REPORTED_DIAGNOSTICS).filter(|n| *n > 0) {
            let end = src.len();
            self.kept.push(err(Span { start: end, end }, format!("{n} further parse errors not reported")));
        }
        self.kept
    }
}

/// A rule whose `goto` is still a name (resolved after all states are seen), as a slice of the source.
struct RawRule<'s> {
    read: Vec<Option<Symbol>>,
    write: Vec<Option<Symbol>>,
    moves: Vec<Move>,
    goto: &'s str,
    span: Span,
    /// Where the goto target begins, relative to the start of the line `parse_rule_line` was
    /// given — which is the line already trimmed of its indentation. The caller adds the line's
    /// own start and that indentation back.
    goto_at: usize,
}

struct RawState<'s> {
    name: &'s str,
    accept: bool,
    rules: Vec<RawRule<'s>>,
}

/// Parse one read/write symbol token: `*` -> wildcard/unchanged, any other single char -> that symbol
/// (`_` is the blank symbol). A longer token is refused: taking its first char would turn `*x` into a
/// concrete `*`, which the printer can only write back as the wildcard. The message counts its characters, since a
/// letter and a combining mark are two and look like one.
fn parse_sym(tok: &str, span: Span) -> Result<Option<Symbol>, Diagnostic> {
    let mut chars = tok.chars();
    match (chars.next(), chars.next()) {
        (Some('*'), None) => Ok(None),
        (Some(c), None) => Ok(Some(c)),
        _ => {
            let found = tok.chars().count();
            Err(err(span, format!("bad symbol `{tok}` (expected a single character, found {found})")))
        }
    }
}

/// `s` with surrounding whitespace removed, plus how far into `s` the result begins.
///
/// Spans are built by ARITHMETIC over lengths, not by pointer comparison between a slice and its
/// parent. Both work; only one is checkable by reading it. The subtraction cannot underflow:
/// `trim_start` only ever removes bytes, so its result is never longer than its input.
///
/// **THE PAD IS ONLY MEANINGFUL IF THE CALLER PASSES UN-TRIMMED TEXT.** `trimmed_at` has five callers —
/// three in this file (`goto`, `start`, `state`) and two in `rxm_syntax`. The two NAME-KEYWORD sites
/// here, `start` and `state`, must not feed this `comments::content_before_comment(..)`, which is
/// `split_trailing(..).0.trim()`: the pad would be structurally zero, and every name span correct only
/// when exactly one space followed its keyword (`start  scan` would report a span beginning on the
/// space). Pass `split_trailing(..).0`, which removes a trailing comment without touching the leading
/// whitespace this measures.
pub(super) fn trimmed_at(s: &str) -> (&str, usize) {
    (s.trim(), s.len() - s.trim_start().len())
}

fn parse_move(tok: &str) -> Option<Move> {
    match tok {
        "L" => Some(Move::L),
        "R" => Some(Move::R),
        "S" => Some(Move::S),
        _ => None,
    }
}

/// Strip a leading `[...]` group, returning `(inside, rest_after_bracket)`.
fn bracket(s: &str, span: Span) -> Result<(&str, &str), Diagnostic> {
    let s = s.trim_start();
    let s = s.strip_prefix('[').ok_or_else(|| err(span, "expected `[`"))?;
    let close = s.find(']').ok_or_else(|| err(span, "expected `]`"))?;
    Ok((&s[..close], &s[close + 1..]))
}

/// Parse a single rule line body (already known to start with `[`). Strips a trailing `;` comment.
fn parse_rule_line(line: &str, span: Span) -> Result<RawRule<'_>, Diagnostic> {
    let line = comments::content_before_comment(line);
    let (read_s, rest) = bracket(line, span)?;
    let rest = rest.trim_start().strip_prefix("->").ok_or_else(|| err(span, "expected `->`"))?;
    let rest = rest.trim_start().strip_prefix("write").ok_or_else(|| err(span, "expected `write`"))?;
    let (write_s, rest) = bracket(rest, span)?;
    let rest = rest.trim_start().strip_prefix(',').ok_or_else(|| err(span, "expected `,`"))?;
    let rest = rest.trim_start().strip_prefix("move").ok_or_else(|| err(span, "expected `move`"))?;
    let (moves_s, rest) = bracket(rest, span)?;
    let rest = rest.trim_start().strip_prefix(',').ok_or_else(|| err(span, "expected `,`"))?;
    let after_goto = rest.trim_start().strip_prefix("goto").ok_or_else(|| err(span, "expected `goto`"))?;
    let (goto, goto_pad) = trimmed_at(after_goto);
    if goto.is_empty() {
        return Err(err(span, "expected a goto target"));
    }
    // `line` here is the comment-stripped line; every slice above came from it by prefix
    // stripping, so the goto's offset is the whole line's length minus what is left after it.
    let goto_at = line.len() - after_goto.len() + goto_pad;
    let read = read_s.split_whitespace().map(|tok| parse_sym(tok, span)).collect::<Result<_, _>>()?;
    let write = write_s.split_whitespace().map(|tok| parse_sym(tok, span)).collect::<Result<_, _>>()?;
    // Named `moves_s` (not `move_s`) to stay clear of `moves` below (`clippy::similar_names`),
    // keeping the `<field>_s` (raw bracket text) vs `<field>` (parsed value) convention that
    // `read_s`/`write_s` already use.
    let moves = moves_s
        .split_whitespace()
        .map(parse_move)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| err(span, "bad move (expected L/R/S)"))?;
    Ok(RawRule { read, write, moves, goto, span, goto_at })
}

/// What one rule line says, read out of that line alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleFacts {
    pub reads: Vec<Option<Symbol>>,
    pub writes: Vec<Option<Symbol>>,
    pub moves: Vec<Move>,
    pub goto: String,
}

/// The rule on the line containing `offset`, read from that line's own text.
///
/// **THIS NEVER TOUCHES A `Machine`, AND THAT IS THE WHOLE REASON IT EXISTS.** `TmDocument::machine`
/// is `None` whenever the file carries an error diagnostic, so an answer built on it goes quiet on
/// exactly the mid-edit file navigation is worth most on — where `definition` deliberately still
/// answers. `parse_rule_line` already reads a rule out of one line, so a hover that reads lines has
/// one code path rather than a clean one and a broken one.
///
/// `None` for a line that is not a rule, which includes a rule line that is itself malformed: there
/// is no rule there to describe.
#[must_use]
pub fn rule_at(src: &str, offset: usize) -> Option<(Span, RuleFacts)> {
    let (line_span, line) = line_containing(src, offset)?;
    let trimmed = line.trim_start();
    let raw = parse_rule_line(trimmed, line_span).ok()?;
    Some((line_span, RuleFacts { reads: raw.read, writes: raw.write, moves: raw.moves, goto: raw.goto.to_string() }))
}

/// How many rule lines follow the `state` line that `state_span` sits on, before the next one, in a `.tm`
/// file whose lines are each in one of `forms`.
///
/// Line-oriented for `rule_at`'s reason: counting `Machine::states` would make this row go quiet on a
/// file the other row answers for.
#[must_use]
pub fn state_rule_count(src: &str, state_span: Span, forms: &[Form]) -> usize {
    let Some((line_span, _)) = line_containing(src, state_span.start) else { return 0 };
    let is_state = |line: &str| forms.iter().any(|&form| state_line(line, form).is_some());
    let is_rule = |line: &str| {
        forms.iter().any(|form| match form {
            Form::Char => parse_rule_line(line, Span { start: 0, end: 0 }).is_ok(),
            Form::Symbolic => symbolic::is_rule(line),
        })
    };
    let mut count = 0;
    for raw_line in src.get(line_span.end..).unwrap_or("").split_inclusive('\n').skip(1) {
        let trimmed = raw_line.trim_end_matches(['\r', '\n']).trim_start();
        if is_state(trimmed) {
            break;
        }
        if is_rule(trimmed) {
            count += 1;
        }
    }
    count
}

/// The span and text of the line `offset` sits on, terminator excluded.
///
/// The same walk `parse_tm_nav` does — `split_inclusive('\n')` with a running offset — so a line's
/// span means the same thing in both.
///
/// **AN OFFSET INSIDE THE LINE'S OWN TERMINATOR (`\n`, OR EITHER BYTE OF A CRLF `\r\n`) STILL
/// RESOLVES TO THAT LINE**, even though the returned span's `end` stops before the terminator: the
/// guard below checks against the RAW line's end, not the trimmed span's. Checking the trimmed span
/// instead is exactly wrong on a CRLF file — the `\r` sits past `span.end` with a byte still after
/// it, and an offset landing on that `\n` byte would fall through the whole loop to `None` rather
/// than resolve to the line whose terminator it is. `offset == src.len()` (the very end of the
/// file) also resolves, to the last line; only `offset > src.len()` answers `None`.
pub(super) fn line_containing(src: &str, offset: usize) -> Option<(Span, &str)> {
    let mut start = 0usize;
    for raw_line in src.split_inclusive('\n') {
        let end = start + raw_line.len();
        let content = raw_line.trim_end_matches(['\r', '\n']);
        if offset < end || end == src.len() {
            let span = Span { start, end: start + content.len() };
            return (offset <= end).then_some((span, content));
        }
        start = end;
    }
    None
}

/// Reject a header directive that appears AFTER the first `state`.
///
/// The grammar says directives "must precede the first `state`". A parser that accepted them anywhere
/// would let files that break the stated grammar pile up, each one a file a stricter parser breaks.
/// The printer emits them in position unconditionally, so no file this project produces is affected.
pub(super) fn header_position<S>(key: &str, states: &[S]) -> Result<(), String> {
    if states.is_empty() {
        Ok(())
    } else {
        Err(format!("`{key}` must precede the first `state` (header directives come before the states)"))
    }
}

const STATE_UNFINISHED: &str = "expected `state <name>:`";
const STATE_UNNAMED: &str = "empty state name";

/// What a `state` line says of the state it defines.
pub(super) struct StateLine<'s> {
    pub name: &'s str,
    /// How far into the line the name begins.
    pub at: usize,
    /// What follows the `:`, trimmed. Anything but nothing or `accept` is a mistake.
    pub tail: &'s str,
}

/// Reads `line` as a `state` line of a file in `form`: the state it defines, or why it defines none. `None` when it
/// is no `state` line.
///
/// Both parsers, `state_rule_count` and the search for a file's `encoding` line ask this one function, so that a
/// mistake reads alike in both forms and hover ends a state's rules at the lines where the parser does.
pub(super) fn state_line(line: &str, form: Form) -> Option<Result<StateLine<'_>, &'static str>> {
    let after = line.trim_start().strip_prefix("state")?;
    let after_at = line.len() - after.len();
    let after = comments::split_trailing(after).0.trim_end();
    match (after.chars().next(), form) {
        (None, _) => return Some(Err(STATE_UNFINISHED)),
        (Some(':'), _) => {
            // A last `accept` is what follows the name, as in `state: accept`, and not the name itself.
            let name = after.strip_suffix("accept").unwrap_or(after);
            let unnamed = name.chars().all(|c| c == ':' || c.is_whitespace());
            return Some(Err(if unnamed { STATE_UNNAMED } else { "`state` needs a space after it, not a `:`" }));
        }
        (Some(' '), Form::Char) => {}
        (Some('\t'), Form::Char) => return Some(Err("`state` needs a space after it, not a tab")),
        (Some(c), Form::Symbolic) if symbolic::ends_word(c) => {}
        (Some(_), Form::Char | Form::Symbolic) => return None,
    }
    let Some((name, tail)) = after.split_once(':') else { return Some(Err(STATE_UNFINISHED)) };
    let (name, pad) = trimmed_at(name);
    if name.is_empty() {
        return Some(Err(STATE_UNNAMED));
    }
    Some(Ok(StateLine { name, at: after_at + pad, tail: tail.trim() }))
}

/// A `.tm` file as authored: the machine it describes, its optional header, and the comments that
/// belong to neither.
///
/// Returned by `parse_tm_full`. A struct rather than a wider tuple because a new field costs no call
/// site here and would cost all of them in a tuple.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TmDocument {
    /// `None` exactly when `diagnostics` holds an error.
    pub machine: Option<Machine>,
    /// `None` means the file carried no header, which is not an error.
    pub header: Option<TmHeader>,
    /// Recovered only from lines that parsed. A file with an error has no machine, so nothing will
    /// print it and there is nothing for a partial recovery to be right about.
    pub comments: Vec<AnchoredComment<TmAnchor>>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Render a document — machine, header and comments — as `.tm` text.
///
/// `None` when the document has no machine, which is exactly when it carried an error diagnostic.
/// A formatter has nothing to write for a file that does not parse, and saying so with `None` is
/// what lets the caller leave the buffer alone rather than replace it with something.
#[must_use]
pub fn print_tm_doc(d: &TmDocument) -> Option<String> {
    let m = d.machine.as_ref()?;
    Some(print_tm_inner(m, d.header.as_ref(), &d.comments).0)
}

/// The anchor for a header directive line. `rest` is everything after the key, which for `tape` is
/// the index followed by the cells.
///
/// Returns `None` when a `tape` line's index does not parse — that line is about to produce a
/// diagnostic, so the caller attaches nothing and the comment waits for a line that works.
fn directive_anchor(key: &str, rest: &str) -> Option<TmDirective> {
    Some(match key {
        "version" => TmDirective::Version,
        "encoding" => TmDirective::Encoding,
        "width" => TmDirective::Width,
        "slots" => TmDirective::Slots,
        "result" => TmDirective::Result,
        "reduced" => TmDirective::Reduced,
        "steps" => TmDirective::Steps,
        "tape" => TmDirective::Tape(rest.split_whitespace().next()?.parse().ok()?),
        _ => return None,
    })
}

/// Parse the TM text form.
///
/// `parse_tm_nav`'s document half, exactly as `print_tm_with` is `print_tm_with_mapped`'s text half. One
/// parser, two entry points, and no way for them to disagree: this one only skips the navigation index,
/// which costs an allocation for each state and each rule of a machine nothing will navigate.
///
/// **REFERENCES ELSEWHERE TO THIS FUNCTION OR TO `parse_tm_nav` DIAGNOSING OR CAPPING SOMETHING MEAN THE
/// LOOP IN `parse_tm_into`.** Each of the two is a call to it, so a reader following
/// such a pointer should continue there rather than conclude the check is unenforced.
#[must_use]
pub fn parse_tm_full(src: &str) -> TmDocument {
    parse_tm_into(src, None)
}

/// Parse the TM text form, returning the header and a navigation index too.
#[must_use]
pub fn parse_tm_nav(src: &str) -> (TmDocument, NameIndex) {
    let mut nav = NameIndex::default();
    let document = parse_tm_into(src, Some(&mut nav));
    nav.link();
    (document, nav)
}

/// The parser behind `parse_tm_full` and `parse_tm_nav`, which records each name in `nav` when given one.
/// Iterative (flat grammar, no recursion). Never panics.
///
/// A `None` header means the file carried none, which is NOT an error — see `HeaderParts::finish`.
///
/// `clippy::too_many_lines`: this is one coherent per-line dispatch loop over a flat grammar, and its
/// mutable state is shared across every line kind. Splitting it would mean threading that state through
/// new function boundaries for no gain in clarity — the loop body's length comes from the number of line
/// kinds the grammar has, not from doing too much in one place.
#[allow(clippy::too_many_lines)]
fn parse_tm_into(src: &str, mut nav: Option<&mut NameIndex>) -> TmDocument {
    let mut diags = Reported::default();
    let mut tapes: Option<usize> = None;
    let mut start_name: Option<(&str, Span)> = None;
    let mut states: Vec<RawState> = Vec::new();
    // The name of every `state` line seen so far, as slices of `src`, so a duplicate is found in one
    // lookup; scanning `states` for it would compare each line's name with every earlier one,
    // quadratic in the number of states.
    let mut state_names: std::collections::HashSet<&str> = std::collections::HashSet::new();
    // Whether the last `state` line defines no state. The rules below such a line are no part of the state above
    // it, so they go in `stray_rules`, to be checked like any others.
    let mut state_refused = false;
    let mut stray_rules: Vec<RawRule> = Vec::new();
    let mut header = HeaderParts::default();
    let mut comments: Vec<AnchoredComment<TmAnchor>> = Vec::new();
    // Own-line comments seen but not yet attached: they belong to the NEXT line that parses, which
    // has not been read. Drained at each anchor and, if any survive, at end of input.
    let mut pending: Vec<String> = Vec::new();
    let mut offset = 0usize;
    for raw_line in src.split_inclusive('\n') {
        let line_start = offset;
        offset += raw_line.len();
        let content = raw_line.trim_end_matches(['\r', '\n']);
        let span = Span { start: line_start, end: line_start + content.len() };
        let trimmed = content.trim_start();
        // How far the line's content sits from the line's own start. Every name span below is
        // `line_start + indent + <offset within `trimmed`>`.
        let indent = content.len() - trimmed.len();
        if let Some(body) = comments::whole_line(trimmed) {
            pending.push(body.to_string());
            continue;
        }
        if trimmed.is_empty() {
            // Blank lines are structure, not content: the printer decides where they go.
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("tapes ") {
            // A duplicate `tapes` line is an error, on the same rule `HeaderParts::directive` states
            // for the four header directives: the file states a thing once, so a SECOND line — even
            // one that agrees with the first — is refused rather than silently taken as last-wins.
            // The duplicate's value is ignored and its line contributes no comment attachment, mirroring
            // `directive`'s `(Some(_), _) => Err(...)` arm, which never overwrites `self.<field>`
            // either: the first `tapes` line THAT PARSES is the only one that can ever set `tapes` or
            // attach to `TmAnchor::Tapes` — a malformed first `tapes` line (e.g. `tapes abc`) sets
            // nothing and reports only its own error, so a well-formed SECOND line is the one that
            // sets `tapes` and attaches, and no diagnostic here says the document is clean.
            if tapes.is_some() {
                diags.push(err(span, "duplicate `tapes` line"));
            } else {
                match comments::content_before_comment(rest).parse::<usize>() {
                    Ok(n) if (1..=MAX_TAPES).contains(&n) => {
                        tapes = Some(n);
                        attach(&mut comments, &mut pending, TmAnchor::Tapes, content);
                    }
                    _ => diags.push(err(span, format!("expected `tapes <1..={MAX_TAPES}>`"))),
                }
            }
        } else if let Some((key, rest)) = trimmed.split_once(' ').filter(|(k, _)| {
            matches!(
                *k,
                "version"
                    | "encoding"
                    | "width"
                    | "slots"
                    | "result"
                    | "reduced"
                    | "steps"
                    | "tape"
                    | "enum"
                    | "struct"
            )
        }) {
            if let Err(msg) = header_position(key, &states) {
                diags.push(err(span, msg));
            } else if let Some(Err(msg)) = header.directive(key, rest, span) {
                diags.push(err(span, msg));
            } else if matches!(key, "enum" | "struct") {
                // By written order for now; re-anchored by name order once every declaration is in.
                let dir = TmDirective::Decl(header.result.decls_parsed() - 1);
                attach(&mut comments, &mut pending, TmAnchor::Directive(dir), content);
            } else if let Some(dir) = directive_anchor(key, rest) {
                attach(&mut comments, &mut pending, TmAnchor::Directive(dir), content);
            }
        } else if trimmed == "version" {
            // The one directive with no required argument shape to key off: every other directive's
            // dispatch above needs a space to find its `key`/`rest` split, but a bare `version` line
            // (no number at all) is exactly one of the malformed forms `directive` must still name as
            // a version error rather than fall through to "unrecognized line" — see
            // `an_unknown_version_is_an_error_not_a_warning`.
            if let Err(msg) = header_position("version", &states) {
                diags.push(err(span, msg));
            } else if let Some(Err(msg)) = header.directive("version", "", span) {
                diags.push(err(span, msg));
            }
        } else if let Some(rest) = trimmed.strip_prefix("start ") {
            // Same rule as `tapes` above, for the same reason: a second `start` line is an error,
            // its value is ignored (the first line's target is kept), and it attaches no comment.
            // **RECORDED BEFORE THE DUPLICATE CHECK, AND OUTSIDE IT.** A second `start` line is an
            // error whose VALUE is ignored, but the name on it is still a name the user can put a
            // cursor on — and a file with two `start` lines is the ordinary mid-edit state of
            // someone renaming the entry state, who types the new line before deleting the old. The
            // `state` branch below already records both definitions of a duplicated name for exactly
            // this reason.
            //
            // `split_trailing(..).0`, NOT `content_before_comment`. The latter is
            // `split_trailing(..).0.trim()`, and that leading trim is exactly the whitespace this
            // pad has to measure — feeding it a trimmed string makes `pad` structurally zero and
            // the span correct only for a single space after the keyword. Stripping the comment is
            // safe here because a comment is removed from the END.
            let (name, pad) = trimmed_at(comments::split_trailing(rest).0);
            if let Some(nav) = nav.as_deref_mut()
                && !name.is_empty()
            {
                let at = line_start + indent + "start ".len() + pad;
                nav.push_reference(name, Span { start: at, end: at + name.len() });
            }
            if start_name.is_some() {
                diags.push(err(span, "duplicate `start` line"));
            } else {
                start_name = Some((comments::content_before_comment(rest), span));
                attach(&mut comments, &mut pending, TmAnchor::Start, content);
            }
        } else if let Some(read) = state_line(content, Form::Char) {
            state_refused = read.is_err();
            let StateLine { name, at, tail } = match read {
                Ok(line) => line,
                Err(why) => {
                    diags.push(err(span, why));
                    continue;
                }
            };
            let accept = tail == "accept";
            if !accept && !tail.is_empty() {
                diags.push(err(span, "expected `:` or `: accept` after the state name"));
            }
            // The line reported is the SECOND to name a state.
            if !state_names.insert(name) {
                diags.push(err(span, format!("duplicate state name `{name}`")));
            }
            // Recorded even when this line also produced a `duplicate state name` diagnostic:
            // the file really does define the name twice, and an outline should show that.
            if let Some(nav) = nav.as_deref_mut() {
                let at = line_start + at;
                nav.push_definition(name, Span { start: at, end: at + name.len() }, DefKind::State, None);
            }
            states.push(RawState { name, accept, rules: Vec::new() });
            #[allow(clippy::cast_possible_truncation)] // see the `ids` map below for why this is sound
            let id = (states.len() - 1) as StateId;
            attach(&mut comments, &mut pending, TmAnchor::State(id), content);
        } else if trimmed.starts_with('[') {
            let owner = states.last_mut().filter(|_| !state_refused);
            if owner.is_none() && !state_refused {
                diags.push(err(span, "rule outside any state"));
                continue;
            }
            // Defense in depth: an accept state has no rules (`print_tm_mapped` drops them, and
            // `Machine::validate()` rejects any that carry them), so a rule line under an accept
            // header can never round-trip — flag it instead of silently accepting it.
            if let Some(state) = owner.as_ref().filter(|state| state.accept) {
                diags
                    .push(err(span, format!("rule after accept state `{}` (accept states have no rules)", state.name)));
                continue;
            }
            match parse_rule_line(trimmed, span) {
                Ok(r) => {
                    if let Some(nav) = nav.as_deref_mut() {
                        let at = line_start + indent + r.goto_at;
                        nav.push_reference(r.goto, Span { start: at, end: at + r.goto.len() });
                    }
                    let Some(state) = owner else {
                        stray_rules.push(r);
                        continue;
                    };
                    state.rules.push(r);
                    let index = state.rules.len() - 1; // still inside `state`'s borrow
                    #[allow(clippy::cast_possible_truncation)] // see the `ids` map below for why this is sound
                    let id = (states.len() - 1) as StateId; // `state` is dead from here
                    attach(&mut comments, &mut pending, TmAnchor::Rule { state: id, index }, content);
                }
                Err(d) => diags.push(d),
            }
        } else {
            // A symbolic machine's rule is an error here, but its file is read as a char machine's while the
            // `encoding` line is being typed, and an editor still asks where the rule goes.
            if let Some(nav) = nav.as_deref_mut()
                && let Some((goto, at)) = symbolic::rule_target(content)
            {
                let at = line_start + at;
                nav.push_reference(goto, Span { start: at, end: at + goto.len() });
            }
            diags.push(err(span, "unrecognized line"));
        }
    }
    for text in pending.drain(..) {
        comments.push(AnchoredComment { text, anchor: TmAnchor::Eof, own_line: true });
    }
    header.result.place_comments(&mut comments);

    let Some(tapes) = tapes else {
        diags.push(err(Span { start: 0, end: 0 }, "missing `tapes <n>`"));
        return TmDocument { machine: None, header: None, comments: Vec::new(), diagnostics: diags.finish(src) };
    };

    let (parsed_header, header_errs) = header.finish(tapes);
    for (msg, sp) in header_errs {
        diags.push(err(sp.unwrap_or(Span { start: 0, end: 0 }), msg));
    }

    // Resolve names -> ids (definition order). Keys are slices of `src`, so it does not borrow `states`
    // and the final builder can consume `states` freely. (Duplicate names were diagnosed above; if any exist
    // the error gate below returns `None` before this map is used to build.)
    // Bounded by `src.len()`, not by any explicit cap: `states` holds one entry per `state <name>:`
    // LINE actually present in `src`, which this function takes as a single in-memory `&str` up
    // front (no streaming) — so reaching `StateId::MAX` (u32, ~4.29 billion) states requires a source
    // text of tens of GB already resident in memory, not a compact trigger for a disproportionate
    // allocation the way `tapes N` is (see `build::MAX_TAPES`'s doc for that distinction). No caller in
    // this tree can construct that input.
    //
    // Parsing has a multiplier of ONE: this function produces at most one state per `state <name>:`
    // line, so the input bounds the count directly and the allocator refuses first. Lowering is the
    // dangerous case because its state count is a PRODUCT (see `build::MAX_MACHINE_STATES`'s doc) and no
    // such multiplier exists here. See `docs/superpowers/specs/2026-08-11-count-bounds-design.md` §6,
    // which records the corollary this site is an instance of: `MAX_MACHINE_STATES` bounds machines
    // built through `Builder`, not machines parsed from text.
    #[allow(clippy::cast_possible_truncation)]
    let ids: std::collections::HashMap<&str, StateId> =
        states.iter().enumerate().map(|(i, s)| (s.name, i as StateId)).collect();
    for rr in states.iter().flat_map(|rs| &rs.rules).chain(&stray_rules) {
        if rr.read.len() != tapes || rr.write.len() != tapes || rr.moves.len() != tapes {
            diags.push(err(rr.span, format!("rule arity does not match `tapes {tapes}`")));
        }
        if !ids.contains_key(rr.goto) {
            diags.push(err(rr.span, format!("unknown goto target `{}`", rr.goto)));
        }
    }
    let start = if let Some((name, span)) = start_name {
        if let Some(id) = ids.get(name).copied() {
            id
        } else {
            diags.push(err(span, format!("unknown start state `{name}`")));
            0
        }
    } else {
        diags.push(err(Span { start: 0, end: 0 }, "missing `start <name>`"));
        0
    };

    if diags.kept.iter().any(|d| d.severity == Severity::Error) {
        return TmDocument { machine: None, header: None, comments: Vec::new(), diagnostics: diags.finish(src) };
    }

    let machine = Machine {
        tapes,
        start,
        states: states
            .into_iter()
            .map(|rs| State {
                name: rs.name.to_string(),
                accept: rs.accept,
                rules: rs
                    .rules
                    .into_iter()
                    .map(|rr| Rule {
                        read: rr.read,
                        write: rr.write,
                        moves: rr.moves,
                        next: ids.get(rr.goto).copied().unwrap_or(0),
                    })
                    .collect(),
            })
            .collect(),
    };
    // Comments ride with a machine or not at all. A document with `machine: None` is never printed,
    // so a partial recovery from a half-parsed file would be a value nothing can be right or wrong
    // about — and it is the shape in which an anchor could name a line the printer never emits.
    TmDocument { machine: Some(machine), header: parsed_header, comments, diagnostics: diags.finish(src) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tm::encoding::Unary;
    use crate::tm::lower_rxm::lower_rxm;
    use crate::tm::lower_tm::lower_tm;
    use crate::tm::machine::{Rule, State};
    use crate::tm::test_fixtures::increment;
    use crate::{desugar::desugar, parser::parse};

    #[test]
    fn print_tm_mapped_is_a_stable_readable_listing() {
        let expected = "\
tapes 1
start scan

state scan:
  [1] -> write [*], move [R], goto scan
  [*] -> write [1], move [S], goto halt
state halt: accept
";
        assert_eq!(print_tm_mapped(&increment()).0, expected);
    }

    use crate::tm::header::{EncodingKind, TmHeader};
    use crate::ty::Ty;

    fn a_header() -> TmHeader {
        TmHeader::new(EncodingKind::Unary, 4, 1, Ty::Nat, vec![(0, vec!['#', '_', '_', '_', '_', '#'])])
    }

    /// `print_tm_with` is `print_tm_mapped`'s text plus a header block, in that exact position: after `start`, before
    /// the blank line that precedes the states.
    #[test]
    fn print_tm_with_inserts_the_header_after_start() {
        let expected = "\
tapes 1
start scan
version 1
encoding unary
width 4
slots 1
result Nat
tape 0 #____#  ; reg

state scan:
  [1] -> write [*], move [R], goto scan
  [*] -> write [1], move [S], goto halt
state halt: accept
";
        assert_eq!(print_tm_with(&increment(), &a_header()), expected);
    }

    /// `print_tm_mapped`'s output is recovered exactly by removing the header from `print_tm_with`'s output —
    /// if the two printers had been allowed to drift, this is what catches it.
    #[test]
    fn print_tm_mapped_is_print_tm_with_minus_the_header() {
        let m = increment();
        let plain = print_tm_mapped(&m).0;
        let headered = print_tm_with(&m, &a_header());
        // The margin here is ONE CHARACTER. The only machine-authored line that comes close to a stripped
        // prefix is `tapes {n}`, which survives the `"tape "` prefix strip solely because index 4 is `s`
        // and not a space. State/rule lines are safe by construction (`"state "` and two leading spaces).
        // If either keyword ever loses its trailing space this test starts silently removing real content.
        let stripped: String = headered
            .lines()
            .filter(|l| {
                !["version ", "encoding ", "width ", "slots ", "result ", "tape "].iter().any(|p| l.starts_with(p))
            })
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(stripped, plain);
    }

    /// The classified form of `print_tm_mapped`, asserted as the FULL ORDERED sequence of `(text, class)`.
    /// Nothing weaker will do: `scan` occurs three times — once referenced by `start`, once DEFINING a
    /// state, once as a `goto` target — so any "some span has class Label" assertion is satisfied by the
    /// wrong occurrence and never looks at the text at all. The sequence pins which is which.
    #[test]
    fn print_tm_mapped_classifies_states_symbols_and_moves() {
        use crate::analysis::TokenClass;
        use TokenClass::{Keyword as Kw, Label as Lb, Move as Mv, Nat as Nt, Punct as Pu};
        use TokenClass::{StateName as Sn, TapeSymbol as Ts};
        let m = increment();
        let (text, spans) = print_tm_mapped(&m);
        for w in spans.windows(2) {
            assert!(w[0].0.end <= w[1].0.start, "spans overlap or are unordered: {:?} then {:?}", w[0], w[1]);
        }
        for (s, _) in &spans {
            assert!(s.end <= text.len() && s.start < s.end, "bad span {s:?}");
            assert!(text.is_char_boundary(s.start) && text.is_char_boundary(s.end), "{s:?} splits a char");
        }
        let named: Vec<(&str, TokenClass)> = spans.iter().map(|(s, c)| (&text[s.start..s.end], *c)).collect();
        assert_eq!(
            named,
            vec![
                ("tapes", Kw),
                ("1", Nt),
                ("start", Kw),
                ("scan", Sn),
                ("state", Kw),
                ("scan", Lb),
                (":", Pu),
                ("[", Pu),
                ("1", Ts),
                ("]", Pu),
                ("->", Pu),
                ("write", Kw),
                ("[", Pu),
                ("*", Ts),
                ("]", Pu),
                (",", Pu),
                ("move", Kw),
                ("[", Pu),
                ("R", Mv),
                ("]", Pu),
                (",", Pu),
                ("goto", Kw),
                ("scan", Sn),
                ("[", Pu),
                ("*", Ts),
                ("]", Pu),
                ("->", Pu),
                ("write", Kw),
                ("[", Pu),
                ("1", Ts),
                ("]", Pu),
                (",", Pu),
                ("move", Kw),
                ("[", Pu),
                ("S", Mv),
                ("]", Pu),
                (",", Pu),
                ("goto", Kw),
                ("halt", Sn),
                ("state", Kw),
                ("halt", Lb),
                (":", Pu),
                ("accept", Kw),
            ]
        );
        // Stated again as the property, independent of the layout above: ONE name, three positions,
        // and the class tracks the position rather than the name. A printer that classified every
        // state name identically would still satisfy any per-text assertion, and fails this.
        let scans: Vec<TokenClass> = named.iter().filter(|(t, _)| *t == "scan").map(|(_, c)| *c).collect();
        assert_eq!(scans, vec![Sn, Lb, Sn], "`start`/`goto` references are StateName, the definition is Label");
    }

    /// The header block classifies too, in position: `print_tm_with_mapped` is `print_tm_with`'s text plus
    /// spans, so the directives between `start` and the states carry classes like everything else.
    #[test]
    fn print_tm_with_mapped_still_agrees() {
        use crate::analysis::TokenClass;
        use TokenClass::{Comment as Cm, Ident as Id, Keyword as Kw, Nat as Nt, TapeSymbol as Ts};
        let m = increment();
        let h = a_header();
        let (text, spans) = print_tm_with_mapped(&m, &h);
        assert_eq!(text, print_tm_with(&m, &h));
        for w in spans.windows(2) {
            assert!(w[0].0.end <= w[1].0.start, "spans overlap or are unordered: {:?} then {:?}", w[0], w[1]);
        }
        let named: Vec<(&str, TokenClass)> = spans.iter().map(|(s, c)| (&text[s.start..s.end], *c)).collect();
        // The header occupies exactly the spans after the four of `tapes N` / `start scan` and
        // before the states.
        assert_eq!(
            &named[4..18],
            &[
                ("version", Kw),
                ("1", Nt),
                ("encoding", Kw),
                ("unary", Id),
                ("width", Kw),
                ("4", Nt),
                ("slots", Kw),
                ("1", Nt),
                ("result", Kw),
                ("Nat", Id),
                ("tape", Kw),
                ("0", Nt),
                ("#____#", Ts),
                ("; reg", Cm),
            ]
        );
        assert_eq!(&named[..4], &[("tapes", Kw), ("1", Nt), ("start", Kw), ("scan", TokenClass::StateName)]);
        assert_eq!(named[18], ("state", Kw), "the states resume immediately after the header");
    }

    /// A function-typed `result` is classified a span per part, as both grammars parse it: each type
    /// name `Ident`, each bracket, `,` and `->` `Punct`.
    #[test]
    fn a_function_typed_result_is_classified_a_span_per_part() {
        use crate::analysis::TokenClass;
        use TokenClass::{Ident as Id, Keyword as Kw, Punct as Pu};
        let fun = |ps: Vec<Ty>, r: Ty| Ty::Fun(ps, Box::new(r));
        let mut h = a_header();
        h.result = Ty::List(Box::new(fun(vec![fun(vec![Ty::Nat], Ty::Nat), Ty::Bool], fun(vec![], Ty::Unit))));
        let (text, spans) = print_tm_with_mapped(&increment(), &h);
        assert!(text.contains("\nresult List<((Nat) -> Nat, Bool) -> () -> Unit>\n"), "{text}");
        let named: Vec<(&str, TokenClass)> = spans.iter().map(|(s, c)| (&text[s.start..s.end], *c)).collect();
        let at = named.iter().position(|n| *n == ("result", Kw)).expect("the header has a `result` line");
        assert_eq!(
            &named[at..at + 19],
            &[
                ("result", Kw),
                ("List", Id),
                ("<", Pu),
                ("(", Pu),
                ("(", Pu),
                ("Nat", Id),
                (")", Pu),
                ("->", Pu),
                ("Nat", Id),
                (",", Pu),
                ("Bool", Id),
                (")", Pu),
                ("->", Pu),
                ("(", Pu),
                (")", Pu),
                ("->", Pu),
                ("Unit", Id),
                (">", Pu),
                ("tape", Kw),
            ]
        );
    }

    use crate::Severity;

    fn parse_ok(src: &str) -> Machine {
        let TmDocument { machine: m, diagnostics: ds, .. } = parse_tm_full(src);
        assert!(ds.iter().all(|d| d.severity != Severity::Error), "unexpected errors: {ds:?}");
        m.expect("expected a machine")
    }

    #[test]
    fn parse_then_print_round_trips() {
        let m = increment();
        // `increment()` has the shape the round-trip contract is stated for: unique state names and
        // an accept state (`halt`) carrying no rules. Confirm it clears `validate()` before relying
        // on the round-trip, since `validate()` is what gates the guarantee.
        assert!(m.validate().is_empty(), "increment() must be validate()-clean: {:?}", m.validate());
        let printed = print_tm_mapped(&m).0;
        assert_eq!(parse_ok(&printed), m, "parse(print(m)) must equal m");
        // print is idempotent on a re-parse.
        assert_eq!(print_tm_mapped(&parse_ok(&printed)).0, printed);
    }

    #[test]
    fn parse_handles_comments_and_blank_lines() {
        let src = "\
; a unary incrementer
tapes 1
start scan

state scan:
  [1] -> write [*], move [R], goto scan   ; keep scanning
  [*] -> write [1], move [S], goto halt
state halt: accept
";
        assert_eq!(parse_ok(src), increment());
    }

    #[test]
    fn unknown_goto_target_is_a_spanned_error() {
        let src = "tapes 1\nstart s\nstate s:\n  [*] -> write [*], move [S], goto nowhere\n";
        let TmDocument { machine: m, diagnostics: ds, .. } = parse_tm_full(src);
        assert!(m.is_none());
        assert!(ds.iter().any(|d| d.message.contains("nowhere")));
        let d = &ds[0];
        assert!(d.span.start <= d.span.end && d.span.end <= src.len());
    }

    #[test]
    fn rule_after_accept_state_is_a_spanned_error() {
        let src = "tapes 1\nstart s\nstate s: accept\n  [1] -> write [*], move [S], goto s\n";
        let TmDocument { machine: m, diagnostics: ds, .. } = parse_tm_full(src);
        assert!(m.is_none());
        assert!(ds.iter().any(|d| d.message.contains("accept") && d.message.contains("rules")), "{ds:?}");
        let d = &ds[0];
        assert!(d.span.start <= d.span.end && d.span.end <= src.len());
    }

    #[test]
    fn duplicate_state_name_is_an_error() {
        let src = "tapes 1\nstart s\nstate s: accept\nstate s: accept\n";
        let TmDocument { machine: m, diagnostics: ds, .. } = parse_tm_full(src);
        assert!(m.is_none());
        assert!(ds.iter().any(|d| d.message.contains("duplicate")));
    }

    #[test]
    fn arity_mismatch_is_an_error() {
        // 2 tapes declared, but a rule lists only one symbol per bracket.
        let src = "tapes 2\nstart s\nstate s:\n  [1] -> write [*], move [S], goto s\n";
        let TmDocument { machine: m, diagnostics: ds, .. } = parse_tm_full(src);
        assert!(m.is_none());
        assert!(ds.iter().any(|d| d.message.contains("arity") || d.message.contains("tapes")));
    }

    /// Reading `*x` by its first character would give a concrete `*`, which prints as the wildcard, so `fmt` would
    /// change what the machine does. `e\u{301}` looks like one character, and the message says why it is refused.
    #[test]
    fn a_symbol_token_of_more_than_one_character_is_refused() {
        for (read, write, bad, found) in [
            ("*x", "*", "*x", 2),
            ("**", "1", "**", 2),
            ("1", "*x", "*x", 2),
            ("abc", "*", "abc", 3),
            ("e\u{301}", "*", "e\u{301}", 2),
        ] {
            let src = format!("tapes 1\nstart s\nstate s:\n  [{read}] -> write [{write}], move [S], goto s\n");
            let doc = parse_tm_full(&src);
            let got: Vec<(&str, usize, usize)> =
                doc.diagnostics.iter().map(|d| (d.message.as_str(), d.span.start, d.span.end)).collect();
            let want = format!("bad symbol `{bad}` (expected a single character, found {found})");
            assert_eq!(got, vec![(want.as_str(), 25, src.len() - 1)], "{src}");
            assert!(doc.machine.is_none(), "{src}");
        }
        let m = parse_ok("tapes 2\nstart s\nstate s:\n  [𝟙 *] -> write [* _], move [S S], goto s\n");
        assert_eq!(m.states[0].rules[0].read, vec![Some('𝟙'), None]);
        assert_eq!(m.states[0].rules[0].write, vec![None, Some('_')]);
    }

    /// One cause can be an error on every line. The cap bounds what is reported and nothing else: the names are
    /// all still indexed, and a file under the cap reports every one.
    #[test]
    fn the_diagnostic_cap_bounds_the_report_and_not_the_index() {
        let rules = "  [1] -> write [*], move [S], goto s\n".repeat(300);
        let src = format!("tapes 2\nstart s\nstate s:\n{rules}bogus\n");
        let (doc, nav) = parse_tm_nav(&src);
        assert!(doc.machine.is_none());
        assert_eq!(doc.diagnostics.len(), MAX_REPORTED_DIAGNOSTICS + 1);
        assert_eq!(doc.diagnostics[0].message, "unrecognized line", "in the order found");
        assert!(doc.diagnostics[1..100].iter().all(|d| d.message == "rule arity does not match `tapes 2`"));
        let last = &doc.diagnostics[MAX_REPORTED_DIAGNOSTICS];
        assert_eq!((last.message.as_str(), last.span.start), ("201 further parse errors not reported", src.len()));
        assert_eq!(nav.references_to(1).count() + nav.definitions().count(), 302, "start, the state, 300 gotos");

        let at_cap = "bogus\n".repeat(MAX_REPORTED_DIAGNOSTICS - 1);
        let ds = parse_tm_full(&at_cap).diagnostics;
        assert_eq!(ds.len(), MAX_REPORTED_DIAGNOSTICS, "99 lines and the missing `tapes`, with no summary");
        assert_eq!(ds.last().map(|d| d.message.as_str()), Some("missing `tapes <n>`"));
    }

    #[test]
    fn garbage_never_panics() {
        for src in ["", "tapes\n", "state\n", "[bad", "goto", "tapes 0\n", "start x\n"] {
            let _ = parse_tm_full(src); // must return, never panic
        }
    }

    #[test]
    fn identifier_name_with_dot_round_trips() {
        // The real `lower_tm` shape: an identifier state name containing `.`. It is representable
        // (passes `validate`) and must round-trip exactly, with no diagnostics.
        let m = Machine {
            tapes: 1,
            start: 0,
            states: vec![
                State {
                    name: "sum.rec".into(),
                    accept: false,
                    rules: vec![Rule { read: vec![Some('1')], write: vec![None], moves: vec![Move::R], next: 1 }],
                },
                State { name: "halt".into(), accept: true, rules: vec![] },
            ],
        };
        assert!(m.validate().is_empty(), "machine should be representable: {:?}", m.validate());
        let TmDocument { machine: parsed, diagnostics: ds, .. } = parse_tm_full(&print_tm_mapped(&m).0);
        assert!(ds.is_empty(), "unexpected diagnostics: {ds:?}");
        assert_eq!(parsed, Some(m));
    }

    #[test]
    fn compiled_machines_round_trip_through_the_text_form() {
        // parse_tm_full(&print_tm_mapped(&m).0) reads back Some(m) and no diagnostics for machines produced by the real
        // compiler, not just hand-built ones. lower_tm guarantees validate()-clean machines (state names use only `.`
        // and alphanumerics — no reserved `; * : [ ]`/whitespace), which is exactly what gates the round-trip.
        for src in ["1 + 2 * 3", "if 1 == 2 { 10 } else { 20 }", "head(cons(7, nil))", "cons(1, cons(2, nil))"] {
            let (prog, ds) = parse(src);
            assert!(ds.is_empty(), "parse errors for {src}: {ds:?}");
            let core = desugar(&prog.unwrap());
            let m = lower_tm(&lower_rxm(&core).expect("lowers"), &Unary::default());
            assert!(m.validate().is_empty(), "compiled machine must be validate()-clean for {src}: {:?}", m.validate());
            let doc = parse_tm_full(&print_tm_mapped(&m).0);
            assert_eq!((doc.machine, doc.diagnostics), (Some(m.clone()), vec![]), "round-trip must equal m for {src}");
        }
    }

    /// A header directive AFTER the first `state` is refused, as the grammar says.
    ///
    /// Nothing this project emits is affected — `write_header` writes the block between `start` and
    /// the states unconditionally.
    #[test]
    fn a_header_directive_after_the_first_state_is_refused() {
        for bad in ["encoding unary", "width 4", "slots 1", "result Nat", "tape 0 #_#", "version 1"] {
            let src = format!("tapes 1\nstart s\n\nstate s: accept\n{bad}\n");
            let doc = parse_tm_full(&src);
            assert!(doc.machine.is_none() && doc.header.is_none(), "{bad:?} after a state must be refused");
            assert!(
                doc.diagnostics.iter().any(|d| d.message.contains("must precede the first `state`")),
                "{bad:?}: {:?}",
                doc.diagnostics
            );
        }
    }

    /// ...and the same directives BEFORE the first state still parse, so the guard is positional
    /// rather than a blanket rejection.
    #[test]
    fn the_same_directives_before_the_first_state_still_parse() {
        let src = "tapes 1\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult Nat\ntape 0 #_#\n\nstate s: accept\n";
        let doc = parse_tm_full(src);
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        assert!(doc.machine.is_some() && doc.header.is_some());
    }

    /// PROPERTY 1: the plain round-trip, untouched by the header.
    #[test]
    fn property_1_plain_round_trip_is_untouched() {
        let m = increment();
        let doc = parse_tm_full(&print_tm_mapped(&m).0);
        assert_eq!((doc.machine, doc.diagnostics), (Some(m), vec![]));
    }

    /// PROPERTIES 2 AND 3: the headered round-trip. A header printed is a header parsed back, equal, and
    /// the file still reads as its plain machine with no diagnostics.
    #[test]
    fn property_2_headered_round_trip_returns_both_halves() {
        let (m, h) = (increment(), a_header());
        let doc = parse_tm_full(&print_tm_with(&m, &h));
        assert!(doc.diagnostics.is_empty(), "diagnostics: {:?}", doc.diagnostics);
        assert_eq!(doc.machine, Some(m));
        assert_eq!(doc.header, Some(h));
    }

    #[test]
    fn declarations_after_the_result_round_trip_in_any_order() {
        let ty = crate::ty::declared(
            "(Option<Tree<Nat>>, P<Bool>)",
            &[
                "enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }",
                "struct P<T> { x: Nat, y: (T) -> Option<T> }",
                "enum Option<T> { None, Some(T) }",
            ],
        );
        let h = TmHeader::new(EncodingKind::Unary, 4, 1, ty, vec![(0, vec!['#', '_', '_', '_', '_', '#'])]);
        let printed = print_tm_with(&increment(), &h);
        assert!(
            printed.contains(
                "result (Option<Tree<Nat>>, P<Bool>)\n\
enum Option<T> { None, Some(T) }\n\
struct P<T> { x: Nat, y: (T) -> Option<T> }\n\
enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }\n"
            ),
            "declarations follow the result in name order:\n{printed}"
        );
        let doc = parse_tm_full(&printed);
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        assert_eq!(doc.header.as_ref(), Some(&h));
        // Written in another order, with a comment on each, it reads the same and prints each comment with its line.
        let shuffled = printed.replace("enum Option<T> { None, Some(T) }\n", "").replace(
            "enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }\n",
            "enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }  ; tree\n; option\nenum Option<T> { None, Some(T) }\n",
        );
        let doc = parse_tm_full(&shuffled);
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        assert_eq!(doc.header.as_ref(), Some(&h));
        let again = print_tm_doc(&doc).expect("prints");
        assert!(
            again.contains("; option\nenum Option<T> { None, Some(T) }\n")
                && again.contains("enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }  ; tree\n"),
            "{again}"
        );
    }

    #[test]
    fn a_declaration_the_tm_header_cannot_carry_is_refused_on_its_line() {
        let head = "tapes 1\nstart s\nencoding unary\nwidth 4\nslots 1\n";
        for (rest, said, line) in [
            ("result Tree\nenum Tree { A }\nenum Tree { B }\n", "the type `Tree` is declared twice", "enum Tree { B }"),
            (
                "result Tree<Nat, Nat>\nenum Tree<T> { A(T) }\n",
                "`Tree` takes 1 type argument, found 2 in `result`",
                "result Tree<Nat, Nat>",
            ),
            (
                "result Nat\nenum Foo { F }\n",
                "the type `Foo` is declared but `result` does not reach it",
                "enum Foo { F }",
            ),
            ("result Wobble\n", "unknown type `Wobble` in `result`", "result Wobble"),
        ] {
            let src = format!("{head}{rest}\nstate s: accept\n");
            let doc = parse_tm_full(&src);
            assert_eq!(doc.header, None, "{src}");
            let found = doc.diagnostics.iter().find(|d| d.message == said);
            let d = found.unwrap_or_else(|| panic!("{src}: {:?}", doc.diagnostics));
            assert_eq!(&src[d.span.start..d.span.end], line, "{src}");
        }
    }

    /// PROPERTY 4: a header-less file yields NO HEADER, NOT AN ERROR.
    ///
    /// This is the property most likely to regress silently, because a parser taught to recognize
    /// directives is a parser that can start requiring them.
    #[test]
    fn property_4_a_headerless_file_yields_none_not_a_diagnostic() {
        let m = increment();
        let doc = parse_tm_full(&print_tm_mapped(&m).0);
        assert_eq!(doc.machine, Some(m));
        assert_eq!(doc.header, None);
        assert!(doc.diagnostics.is_empty(), "a missing header is not an error, got: {:?}", doc.diagnostics);
    }

    /// `tapes N` and `tape I …` are told apart by the MANDATORY SPACE in each keyword, not by dispatch
    /// order: `"tape 0 …".strip_prefix("tapes ")` fails at position 4 (`s` vs ` `) and the reverse fails
    /// too. This test is what fails if either prefix ever loses its space.
    #[test]
    fn tapes_and_tape_are_distinguished_by_the_mandatory_space() {
        let src = "\
tapes 1
start s
encoding unary
width 4
slots 1
result Nat
tape 0 #____#

state s: accept
";
        let doc = parse_tm_full(src);
        assert!(doc.diagnostics.is_empty(), "diagnostics: {:?}", doc.diagnostics);
        assert_eq!(doc.machine.expect("a machine").tapes, 1, "`tapes 1` must set the tape COUNT");
        assert_eq!(doc.header.expect("a header").tapes(), &[(0, vec!['#', '_', '_', '_', '_', '#'])]);
    }

    /// A PARTIAL header is a diagnostic naming what is missing — not a `None`. Silently discarding a
    /// half-written header would turn a typo into "this file has no header".
    #[test]
    fn a_partial_header_names_the_missing_directives() {
        let src = "tapes 1\nstart s\nencoding unary\nwidth 4\n\nstate s: accept\n";
        let doc = parse_tm_full(src);
        assert!(doc.machine.is_none(), "an error gate must suppress the machine too");
        assert!(doc.header.is_none());
        let joined = doc.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join(" | ");
        assert!(joined.contains("slots") && joined.contains("result"), "must name both: {joined}");
        assert!(!joined.contains("encoding") && !joined.contains("width"), "must not name present ones: {joined}");
    }

    /// `tape` lines with none of the four header directives would otherwise be SILENTLY DROPPED — the
    /// same data loss the partial-header rule exists to prevent.
    #[test]
    fn tape_lines_without_a_header_are_a_diagnostic_not_silent_data_loss() {
        let src = "tapes 1\nstart s\ntape 0 #____#\n\nstate s: accept\n";
        let doc = parse_tm_full(src);
        assert!(doc.header.is_none());
        assert!(doc.diagnostics.iter().any(|d| d.message.contains("tape")), "{:?}", doc.diagnostics);
    }

    #[test]
    fn malformed_header_directives_are_spanned_diagnostics_never_panics() {
        // Each case is a COMPLETE header with exactly one thing wrong. Building them by APPENDING a bad
        // line to a valid header would test something else entirely: every bad line would be a second
        // directive of its own key, so all of them would hit the duplicate arm and none would reach the
        // validation under test.
        let depth = crate::ty::MAX_TY_DEPTH + 1;
        let deep =
            format!("encoding unary\nwidth 4\nslots 1\nresult {}Nat{}", "(".repeat(depth), ") -> Nat".repeat(depth));
        let cases: &[(&str, &str)] = &[
            ("encoding ternary\nwidth 4\nslots 1\nresult Nat", "ternary"),
            ("encoding unary\nwidth 0\nslots 1\nresult Nat", "width"),
            ("encoding unary\nwidth -1\nslots 1\nresult Nat", "width"),
            ("encoding unary\nwidth nine\nslots 1\nresult Nat", "width"),
            ("encoding unary\nwidth 4\nslots nine\nresult Nat", "slots"),
            // A well-formed type no header names: a free variable, and a type nested one past the cap.
            ("encoding unary\nwidth 4\nslots 1\nresult t0", "result"),
            (&deep, "64 deep"),
            ("encoding unary\nwidth 4\nslots 1\nresult Wobble", "result"),
            // Index >= the file's `tapes 1`. Checked after the loop, since directives are order-independent.
            ("encoding unary\nwidth 4\nslots 1\nresult Nat\ntape 9 #____#", "out of range"),
            ("encoding unary\nwidth 4\nslots 1\nresult Nat\ntape x #____#", "tape"),
            ("encoding unary\nencoding binary\nwidth 4\nslots 1\nresult Nat", "duplicate"),
            ("encoding unary\nwidth 4\nwidth 8\nslots 1\nresult Nat", "duplicate"),
            ("encoding unary\nwidth 4\nslots 1\nresult Nat\ntape 0 #_#\ntape 0 #_#", "duplicate"),
            // `version` gets the same duplicate rule as the other four. Two AGREEING lines are still
            // an error: the rule is about the file stating a thing once, not about the values matching.
            ("version 1\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult Nat", "duplicate"),
        ];
        for (header, needle) in cases {
            let src = format!("tapes 1\nstart s\n{header}\n\nstate s: accept\n");
            let doc = parse_tm_full(&src);
            assert!(
                doc.diagnostics.iter().any(|d| d.message.contains(needle)),
                "expected a diagnostic mentioning {needle:?} for:\n{header}\ngot {:?}",
                doc.diagnostics
            );
            assert!(
                doc.machine.is_none() && doc.header.is_none(),
                "an error gate must suppress both halves for:\n{header}"
            );
            for d in &doc.diagnostics {
                assert!(d.span.start <= d.span.end && d.span.end <= src.len(), "bad span for:\n{header}");
            }
            // The out-of-range `tape` diagnostic is about ONE specific line, whose real span was in scope
            // when `directive` saw it. `start <= end <= len` is trivially true of `{0, 0}` too, so check
            // the span is non-empty and actually covers the offending `tape` line — exactly, not by
            // substring: `covered.contains("tape")` would also pass for the `tapes 1` line above it,
            // which is the same defect class this test exists to catch. The other cases legitimately have
            // no single offending line and keep the loose check above.
            if *needle == "out of range" {
                let d = doc
                    .diagnostics
                    .iter()
                    .find(|d| d.message.contains("out of range"))
                    .expect("out of range diagnostic");
                assert!(d.span.start < d.span.end, "expected a non-empty span for:\n{header}\ngot {d:?}");
                let covered = &src[d.span.start..d.span.end];
                assert_eq!(
                    covered.trim(),
                    "tape 9 #____#",
                    "span must cover exactly the offending `tape` line for:\n{header}\ngot span {:?} -> {covered:?}",
                    d.span
                );
            }
        }
    }

    /// An `encoding` line this parser cannot take says what could stand there, or, when it names the machine this
    /// parser does not read, what reads the file.
    #[test]
    fn an_encoding_that_is_not_a_char_machines_says_why() {
        for (name, want) in [
            ("ternary", "unknown `encoding` name `ternary` (expected `unary`, `binary` or `symbolic`)"),
            (
                "symbolic",
                "`encoding symbolic` belongs to a symbolic machine's file: write `encoding symbolic` as the file's \
                 only `encoding` line, above the states",
            ),
        ] {
            let line = format!("encoding {name}");
            let src = format!("tapes 1\nstart s\n{line}\nwidth 4\nslots 1\nresult Nat\n\nstate s: accept\n");
            let doc = parse_tm_full(&src);
            let on_the_line: Vec<&str> = doc
                .diagnostics
                .iter()
                .filter(|d| src[d.span.start..d.span.end] == line)
                .map(|d| d.message.as_str())
                .collect();
            assert_eq!(on_the_line, [want]);
            assert!(doc.machine.is_none());
        }
    }

    /// The range check lives in `finish`, not in `directive`, precisely because directives are
    /// order-independent — a `tape` line may precede the `tapes N` that makes it out of range. Every
    /// other test writes `tapes` first, so without this one the scenario the design cites as its own
    /// reason is asserted nowhere.
    #[test]
    fn an_out_of_range_tape_is_caught_even_when_it_precedes_the_tapes_line() {
        let src = "tape 9 #____#\ntapes 1\nstart s\nencoding unary\nwidth 4\nslots 1\nresult Nat\n\nstate s: accept\n";
        let doc = parse_tm_full(src);
        assert!(doc.machine.is_none() && doc.header.is_none());
        assert!(doc.diagnostics.iter().any(|d| d.message.contains("out of range")), "{:?}", doc.diagnostics);
    }

    #[test]
    fn header_directives_are_order_independent() {
        let a = "tapes 1\nstart s\nencoding unary\nwidth 4\nslots 1\nresult Nat\n\nstate s: accept\n";
        let b = "tapes 1\nresult Nat\nslots 1\nstart s\nwidth 4\nencoding unary\n\nstate s: accept\n";
        let ha = parse_tm_full(a).header;
        let hb = parse_tm_full(b).header;
        assert_eq!(ha, hb);
        assert!(ha.is_some());
    }

    #[test]
    fn headered_garbage_never_panics() {
        for src in [
            "encoding\n",
            "width\n",
            "slots\n",
            "result\n",
            "tape\n",
            "tape 0\n",
            "encoding unary\n",
            "tapes 1\nstart s\nresult List<\n\nstate s: accept\n",
        ] {
            let _ = parse_tm_full(src); // must return, never panic
        }
    }

    /// A `.tm` file is untrusted. `tapes N` drives `TmHeader::init`'s allocation directly, and a machine
    /// whose only state is `state s: accept` has no rules — so the rule-arity check never constrains it.
    /// Without a cap, `tapes 10000000000` parses clean and the documented next step allocates 10^10 Vecs.
    /// `sim.rs`'s `a_huge_tape_count_hits_the_cap_instead_of_allocating` tests this exact scenario; the
    /// header path reaches it one call earlier.
    #[test]
    fn an_absurd_tape_count_is_refused_rather_than_allocated() {
        let src = "tapes 10000000000\nstart s\n\nstate s: accept\n";
        let TmDocument { machine: m, diagnostics: ds, .. } = parse_tm_full(src);
        assert!(m.is_none(), "an absurd tape count must not yield a machine");
        assert!(ds.iter().any(|d| d.message.contains("tapes")), "{ds:?}");
        for d in &ds {
            assert!(d.span.start <= d.span.end && d.span.end <= src.len());
        }
    }

    /// BOTH DIRECTIONS. A cap tested only from above proves the rejection fires, never that it fires at
    /// the right place — the value one below it must still be accepted.
    #[test]
    fn the_tape_cap_admits_the_value_just_below_it() {
        let at_cap = format!("tapes {MAX_TAPES}\nstart s\n\nstate s: accept\n");
        let TmDocument { machine: m, diagnostics: ds, .. } = parse_tm_full(&at_cap);
        assert!(m.is_some() && ds.is_empty(), "at the cap must parse: {ds:?}");
        let over = format!("tapes {}\nstart s\n\nstate s: accept\n", MAX_TAPES + 1);
        let TmDocument { machine: m, diagnostics: ds, .. } = parse_tm_full(&over);
        assert!(m.is_none(), "one over the cap must not parse");
        // Naming the directive matters: `is_none()` alone would also be satisfied by an unrelated
        // parse error, so it cannot tell "the cap fired" from "something else rejected this file".
        assert!(ds.iter().any(|d| d.message.contains("tapes")), "must be refused BY THE CAP: {ds:?}");
    }

    /// `slots` and `width` feed `init_reg`, which allocates `slots * (width + 1)` cells — the
    /// recipe evaluation the header exists for, and what the consistency check itself performs.
    /// `MAX_SLOTS` and `MAX_FIELD_WIDTH` bound this for in-memory programs, and the file path is
    /// held to the same ceilings.
    #[test]
    fn absurd_slots_and_width_are_refused_at_the_in_memory_ceilings() {
        let hdr = |s: &str, w: &str| {
            format!("tapes 1\nstart s\nencoding unary\nwidth {w}\nslots {s}\nresult Nat\n\nstate s: accept\n")
        };
        // At each ceiling: accepted.
        assert!(parse_tm_full(&hdr("100000", "64")).header.is_some(), "at both ceilings must parse");
        // One over: refused, each naming its own directive.
        let doc = parse_tm_full(&hdr("100001", "64"));
        assert!(
            doc.header.is_none() && doc.diagnostics.iter().any(|d| d.message.contains("slots")),
            "{:?}",
            doc.diagnostics
        );
        let doc = parse_tm_full(&hdr("100000", "65"));
        assert!(
            doc.header.is_none() && doc.diagnostics.iter().any(|d| d.message.contains("width")),
            "{:?}",
            doc.diagnostics
        );
    }

    /// Absent means version 1, so a file with no `version` line stays valid.
    #[test]
    fn an_absent_version_means_one() {
        let src = "tapes 1\nstart s\nencoding unary\nwidth 4\nslots 1\nresult Nat\n\nstate s: accept\n";
        let doc = parse_tm_full(src);
        assert!(doc.machine.is_some() && doc.header.is_some(), "{:?}", doc.diagnostics);
        assert!(doc.diagnostics.is_empty(), "an absent version is not a diagnostic: {:?}", doc.diagnostics);
    }

    /// An unknown version is a hard ERROR, not a warning. A version can change what the header's fields
    /// MEAN, so decoding a file under the wrong version's rules would produce a confidently wrong value —
    /// the exact failure the header exists to prevent.
    #[test]
    fn an_unknown_version_is_an_error_not_a_warning() {
        for bad in ["version 3", "version 7", "version 0", "version foo", "version"] {
            let src =
                format!("tapes 1\nstart s\n{bad}\nencoding unary\nwidth 4\nslots 1\nresult Nat\n\nstate s: accept\n");
            let doc = parse_tm_full(&src);
            assert!(doc.machine.is_none() && doc.header.is_none(), "{bad:?} must be refused");
            assert!(doc.diagnostics.iter().any(|d| d.message.contains("version")), "{bad:?}: {:?}", doc.diagnostics);
        }
        let doc = parse_header_lines("version 7\n");
        let messages: Vec<&str> = doc.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, ["unsupported header version `7` (this build reads versions 1, 2 and 3)"]);
    }

    /// A symbolic machine's file says `version 3` and spells it no other way, so another spelling of 3 is told the
    /// spelling and not the `encoding` line that such a file needs.
    #[test]
    fn a_version_3_spelt_another_way_is_told_the_spelling() {
        for spelt in ["03", "+3"] {
            let doc = parse_header_lines(&format!("version {spelt}\n"));
            let messages: Vec<&str> = doc.diagnostics.iter().map(|d| d.message.as_str()).collect();
            assert_eq!(messages, [format!("expected `version 1`, `version 2` or `version 3`, found `{spelt}`")]);
        }
    }

    /// `version` is NOT a member of the four-directive header set, so the four optionality properties are
    /// untouched — but a lone `version` must not be silently dropped, on the same reasoning as a stray
    /// `tape` line: discarding it turns a typo into "this file has no header".
    #[test]
    fn a_lone_version_without_a_header_is_a_diagnostic() {
        let src = "tapes 1\nstart s\nversion 1\n\nstate s: accept\n";
        let doc = parse_tm_full(src);
        assert!(doc.header.is_none());
        assert!(doc.diagnostics.iter().any(|d| d.message.contains("version")), "{:?}", doc.diagnostics);
    }

    /// The printer always emits it, and it leads the block.
    #[test]
    fn print_tm_with_emits_version_first() {
        let out = print_tm_with(&increment(), &a_header());
        let block: Vec<&str> = out.lines().skip(2).take(1).collect();
        assert_eq!(block, vec!["version 1"], "got:\n{out}");
    }

    use crate::tm::header::{MAX_REDUCED_STEPS, Reduction, Stage};
    use crate::tm::single_tape::MAX_ENCODABLE_TAPES;

    /// `a_header` as a reduced one.
    fn a_reduced_header(stages: Vec<Stage>, steps: u64) -> TmHeader {
        let mut h = a_header();
        h.reduction = Some(Reduction { stages, steps });
        h
    }

    /// A one-state file whose header is `lines` on top of `a_header`'s recipe.
    fn parse_header_lines(lines: &str) -> TmDocument {
        parse_tm_full(&format!(
            "tapes 1\nstart s\n{lines}encoding unary\nwidth 4\nslots 1\nresult Nat\n\nstate s: accept\n"
        ))
    }

    /// Property 2 for reduced headers: every stage alone and all three together, `single-tape` at both
    /// ends of its range, `steps` at both ends of its range, and a `,` among the code's symbols, which
    /// is why the symbols are the rest of the line rather than one comma-separated item.
    #[test]
    fn a_reduced_header_round_trips_through_the_text_form() {
        let lists = [
            vec![Stage::Fold],
            vec![Stage::SingleTape { k: 1 }],
            vec![Stage::TwoSymbol { symbols: vec!['_'] }],
            vec![
                Stage::Fold,
                Stage::SingleTape { k: MAX_ENCODABLE_TAPES },
                Stage::TwoSymbol { symbols: vec!['_', ',', '#'] },
            ],
        ];
        for stages in lists {
            for steps in [1, MAX_REDUCED_STEPS] {
                let h = a_reduced_header(stages.clone(), steps);
                let text = print_tm_with(&increment(), &h);
                let doc = parse_tm_full(&text);
                assert_eq!((doc.machine, doc.header, doc.diagnostics), (Some(increment()), Some(h), vec![]), "{text}");
            }
        }
    }

    /// Under version 1, explicit or absent, `reduced` and `steps` are errors, each pointing at its line.
    #[test]
    fn reduced_and_steps_are_errors_under_version_1() {
        for version in ["version 1\n", ""] {
            for line in ["reduced fold", "steps 5"] {
                let src = format!("{version}{line}\n");
                let doc = parse_header_lines(&src);
                let key = line.split(' ').next().unwrap_or_default();
                let want = format!("`{key}` requires `version 2`; this header is version 1");
                let d = doc
                    .diagnostics
                    .iter()
                    .find(|d| d.message == want)
                    .unwrap_or_else(|| panic!("{src:?}: no {want:?} in {:?}", doc.diagnostics));
                let full = format!("tapes 1\nstart s\n{src}");
                assert_eq!(&full[d.span.start..d.span.end], line, "{src:?}: the diagnostic points at the line");
                assert!(doc.header.is_none(), "{src:?}");
            }
        }
    }

    /// Under version 2, each of `reduced` and `steps` is required.
    #[test]
    fn version_2_requires_reduced_and_steps() {
        for (lines, missing) in [("version 2\nsteps 5\n", "reduced"), ("version 2\nreduced fold\n", "steps")] {
            let doc = parse_header_lines(lines);
            let want = format!("`version 2` requires a `{missing}` directive");
            assert!(
                doc.diagnostics.iter().any(|d| d.message == want),
                "{lines:?}: no {want:?} in {:?}",
                doc.diagnostics
            );
            assert!(doc.header.is_none(), "{lines:?}");
        }
    }

    /// `steps` outside `1..=MAX_REDUCED_STEPS` is refused, and both ends are admitted — a cap tested only
    /// from outside proves the refusal fires, never that it fires at the right place.
    #[test]
    fn steps_is_refused_outside_one_to_its_ceiling_and_admitted_at_both_ends() {
        for steps in [1, MAX_REDUCED_STEPS] {
            let doc = parse_header_lines(&format!("version 2\nreduced fold\nsteps {steps}\n"));
            assert!(doc.diagnostics.is_empty() && doc.header.is_some(), "steps {steps}: {:?}", doc.diagnostics);
        }
        for steps in [0, MAX_REDUCED_STEPS + 1] {
            let doc = parse_header_lines(&format!("version 2\nreduced fold\nsteps {steps}\n"));
            let want = format!("expected `steps <1..={MAX_REDUCED_STEPS}>`, found `{steps}`");
            assert!(doc.diagnostics.iter().any(|d| d.message == want), "steps {steps}: {:?}", doc.diagnostics);
        }
    }

    /// THE KNOWN TRAP: a key in `parse_tm_nav`'s header filter with no arm in `HeaderParts::directive`
    /// is skipped with no diagnostic at all. So `reduced` and `steps` each get malformed values, and
    /// each must be refused BY that key's own arm, naming the key.
    #[test]
    fn a_malformed_reduced_or_steps_value_is_refused_by_that_key() {
        let over = MAX_ENCODABLE_TAPES + 1;
        let reduced = [
            String::new(),
            "fold,".into(),
            "fold, fold".into(),
            "single-tape 5, fold".into(),
            "single-tape 0".into(),
            format!("single-tape {over}"),
            "single-tape x".into(),
            "single-tape".into(),
            "two-symbol".into(),
            "two-symbol a_".into(),
            "two-symbol _aa".into(),
            "unfold".into(),
        ];
        for val in &reduced {
            let doc = parse_header_lines(&format!("version 2\nreduced {val}\nsteps 5\n"));
            assert!(
                doc.diagnostics.iter().any(|d| d.message.starts_with("expected `reduced`")),
                "reduced {val:?}: {:?}",
                doc.diagnostics
            );
            assert!(doc.header.is_none(), "reduced {val:?}");
        }
        for val in ["", "x", "-1"] {
            let doc = parse_header_lines(&format!("version 2\nreduced fold\nsteps {val}\n"));
            assert!(
                doc.diagnostics.iter().any(|d| d.message.starts_with("expected `steps")),
                "steps {val:?}: {:?}",
                doc.diagnostics
            );
            assert!(doc.header.is_none(), "steps {val:?}");
        }
    }

    #[test]
    fn a_duplicate_reduced_or_steps_directive_is_an_error() {
        for (lines, key) in [
            ("version 2\nreduced fold\nreduced fold\nsteps 5\n", "reduced"),
            ("version 2\nreduced fold\nsteps 5\nsteps 5\n", "steps"),
        ] {
            let doc = parse_header_lines(lines);
            let want = format!("duplicate `{key}` directive");
            assert!(doc.diagnostics.iter().any(|d| d.message == want), "{lines:?}: {:?}", doc.diagnostics);
        }
    }

    /// A `version` line that does not parse is reported once. It says nothing about which version's rules
    /// the rest of the header meant, so no version rule adds a diagnostic of its own.
    #[test]
    fn a_version_that_does_not_parse_adds_no_version_rule_diagnostic() {
        let doc = parse_header_lines("version foo\nreduced fold\nsteps 5\n");
        let messages: Vec<&str> = doc.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, vec!["expected `version 1`, `version 2` or `version 3`, found `foo`"]);
    }

    /// A lone `reduced` or `steps`, with none of the four directives, must not read as "no header" — the
    /// same reasoning as a stray `tape` or `version` line.
    #[test]
    fn a_lone_reduced_or_steps_without_a_header_is_a_diagnostic() {
        for line in ["reduced fold", "steps 5"] {
            let doc = parse_tm_full(&format!("tapes 1\nstart s\n{line}\n\nstate s: accept\n"));
            assert!(doc.header.is_none(), "{line:?}");
            assert!(
                doc.diagnostics.iter().any(|d| d.message.contains("without a header")),
                "{line:?}: {:?}",
                doc.diagnostics
            );
        }
    }

    /// `scan` appears three times, which is the point: an assertion that only checked the NAME would be
    /// satisfied by any of them.
    const NAV_TM: &str = "tapes 1\nstart scan\nstate scan:\n  [1] -> write [*], move [R], goto scan\n  [*] -> write [1], move [S], goto halt\nstate halt: accept\n";

    #[test]
    fn tm_navigation_records_definitions_and_references_at_name_spans() {
        let (doc, nav) = parse_tm_nav(NAV_TM);
        assert!(doc.machine.is_some(), "the fixture's premise: it parses");

        // Every span is asserted BOTH as text and as an offset. Text alone cannot tell three
        // `scan`s apart; an offset alone would not catch a span that is off by the length of
        // the keyword before it.
        let names: Vec<_> =
            nav.definitions().map(|o| (o.name.as_str(), o.span.start, &NAV_TM[o.span.start..o.span.end])).collect();
        assert_eq!(names, vec![("scan", 25, "scan"), ("halt", 117, "halt")]);

        // `start scan` at 14 resolves to the DEFINITION at 25, not to itself and not to the
        // `goto scan` at 66.
        let (i, occ) = nav.at(14).expect("a name at 14");
        assert_eq!(occ.span, Span { start: 14, end: 18 });
        assert_eq!(nav.get(nav.definition_of(i).expect("resolves")).map(|o| o.span), Some(Span { start: 25, end: 29 }));
    }

    /// `parse_tm_nav`'s only call to `push_definition` passes `None` for the extent, and this runs
    /// THAT call, unlike `nav.rs`'s `an_artifact_form_definition_has_no_extent`, which builds a
    /// `NameIndex` by hand and would not notice if this call site started passing `Some(..)`.
    #[test]
    fn tm_navigation_definitions_carry_no_extent() {
        let (doc, nav) = parse_tm_nav(NAV_TM);
        assert!(doc.machine.is_some(), "the fixture's premise: it parses");
        let defs: Vec<_> = nav.definitions().collect();
        assert_eq!(defs.len(), 2, "scan and halt, so this cannot pass over an empty index");
        for def in defs {
            assert_eq!(def.extent(), None, "{:?} at {:?}", def.name, def.span);
        }
    }

    #[test]
    fn a_goto_resolves_to_a_state_defined_further_down() {
        // `goto halt` at 106 precedes `state halt:` at 117. Linking after the scan is what
        // makes a forward reference resolve; linking during it could not.
        let (_, nav) = parse_tm_nav(NAV_TM);
        let (i, occ) = nav.at(106).expect("a name at 106");
        assert_eq!(&NAV_TM[occ.span.start..occ.span.end], "halt");
        assert_eq!(nav.definition_of(i).and_then(|d| nav.get(d)).map(|o| o.span), Some(Span { start: 117, end: 121 }));
    }

    #[test]
    fn a_line_that_does_not_parse_contributes_no_occurrences() {
        // This reports one diagnostic, `bad move (expected L/R/S)`, spanning the WHOLE rule line
        // 31..70 — and `parse_rule_line` reads `goto` last, so the `halt` at 66 is never reached.
        // The `state halt:` definition at 77 is on a line that DOES parse and is recorded. That
        // asymmetry is the per-line rule, stated as a test.
        let src = "tapes 1\nstart scan\nstate scan:\n  [1] -> write [*], move [X], goto halt\nstate halt: accept\n";
        let (doc, nav) = parse_tm_nav(src);
        assert!(doc.machine.is_none(), "the fixture's premise: it does not parse");
        assert_eq!(nav.at(66), None, "the goto on the failed line contributes nothing");
        assert_eq!(nav.at(77).map(|(_, o)| o.span), Some(Span { start: 77, end: 81 }), "the state line still counts");
    }

    #[test]
    fn an_index_survives_a_document_that_produced_no_machine() {
        // THE WHOLE REASON THE INDEX IS RETURNED BESIDE THE DOCUMENT RATHER THAN INSIDE IT.
        // This reports `unknown goto target `nowhere`` and `machine` is None, while `comments` would
        // have been emptied. Navigation is not.
        let src = "tapes 1\nstart scan\nstate scan:\n  [*] -> write [*], move [S], goto nowhere\n";
        let (doc, nav) = parse_tm_nav(src);
        assert!(doc.machine.is_none());
        assert_eq!(nav.definitions().count(), 1, "`state scan:` is still a definition");
        let (i, _) = nav.at(66).expect("`nowhere` is still a reference");
        assert_eq!(nav.definition_of(i), None, "and it resolves to nothing");
    }

    #[test]
    fn a_duplicate_state_line_records_both_definitions() {
        // §3.1 of the LSP navigation design (`docs/superpowers/specs/2026-09-06-lsp-navigation-design.md`)
        // claims the index records BOTH definitions of a duplicated name. A duplicate `state` IS diagnosed
        // here (unlike `.rxm`, which accepts it silently), so `machine` is `None` and this doubles as a
        // per-line-recovery case.
        let src = "tapes 1\nstart scan\nstate scan: accept\nstate scan: accept\n";
        let (doc, nav) = parse_tm_nav(src);
        assert!(doc.machine.is_none(), "the premise: a duplicate state name is an error");
        let defs: Vec<_> = nav.definitions().map(|o| o.span.start).collect();
        assert_eq!(defs, vec![25, 44], "both, at their own name spans");
        for &at in &defs {
            assert_eq!(src.get(at..at + 4), Some("scan"));
        }
    }

    /// Everything a duplicated `state` line does to the diagnostics, not just that one mentions
    /// `duplicate`: every message, every span, and their order. The duplicate line here also carries
    /// an error the parser reports before it checks the name, and a later line carries one after, so a
    /// duplicate diagnostic moved earlier or later in the list shows up. The navigation definitions are
    /// pinned too, since the duplicate line still records its own.
    #[test]
    fn a_duplicate_state_line_keeps_every_diagnostic_in_place() {
        let src = "tapes 1\nstart s\nstate s:\n  [*] -> write [*], move [S], goto s\nstate s: acceptx\n  [*] -> \
                   write [*], move [S], goto s\nbogus\n";
        let (doc, nav) = parse_tm_nav(src);
        let got: Vec<(&str, usize, usize)> =
            doc.diagnostics.iter().map(|d| (d.message.as_str(), d.span.start, d.span.end)).collect();
        assert_eq!(
            got,
            vec![
                ("expected `:` or `: accept` after the state name", 62, 78),
                ("duplicate state name `s`", 62, 78),
                ("unrecognized line", 116, 121),
            ]
        );
        assert!(doc.diagnostics.iter().all(|d| d.severity == Severity::Error));
        assert!(doc.machine.is_none());
        let defs: Vec<(usize, usize)> = nav.definitions().map(|o| (o.span.start, o.span.end)).collect();
        assert_eq!(defs, vec![(22, 23), (68, 69)], "both `state s` lines, at their own name spans");
    }

    /// A padded name is the same name, so the name checked for a duplicate and the name entered into the
    /// set of names seen must both be trimmed. Both `state` lines pad `s`, and differently: the first so
    /// an untrimmed insert would miss, the second so an untrimmed lookup would.
    #[test]
    fn a_padded_duplicate_state_name_keeps_every_diagnostic_in_place() {
        let src = "tapes 1\nstart s\nstate  s : accept\nstate   s: accept\n";
        let (doc, nav) = parse_tm_nav(src);
        let got: Vec<(&str, usize, usize)> =
            doc.diagnostics.iter().map(|d| (d.message.as_str(), d.span.start, d.span.end)).collect();
        assert_eq!(got, vec![("duplicate state name `s`", 34, 51)]);
        assert!(doc.diagnostics.iter().all(|d| d.severity == Severity::Error));
        assert!(doc.machine.is_none());
        let defs: Vec<(usize, usize)> = nav.definitions().map(|o| (o.span.start, o.span.end)).collect();
        assert_eq!(defs, vec![(23, 24), (42, 43)], "both `state s` lines, at their own name spans");
    }

    /// The same for a duplicated `tape` line: the whole diagnostic list, with a later header error so
    /// the duplicate's position in the list is visible.
    #[test]
    fn a_duplicate_tape_line_keeps_every_diagnostic_in_place() {
        let src = "tapes 1\nstart s\nencoding unary\nwidth 4\nslots 1\nresult Nat\ntape 0 #_#\ntape 0 #_#\nwidth 8\n\n\
                   state s: accept\n";
        let doc = parse_tm_full(src);
        let got: Vec<(&str, usize, usize)> =
            doc.diagnostics.iter().map(|d| (d.message.as_str(), d.span.start, d.span.end)).collect();
        assert_eq!(got, vec![("duplicate `tape 0` directive", 69, 79), ("duplicate `width` directive", 80, 87)]);
        assert!(doc.diagnostics.iter().all(|d| d.severity == Severity::Error));
        assert!(doc.machine.is_none() && doc.header.is_none());
    }

    #[test]
    fn a_duplicate_start_line_records_its_name_too() {
        // The two duplicate-line arms in `parse_tm_nav` must take the same decision: `state` records
        // both lines, so `start` must too. Two `start` lines is the ordinary mid-edit state
        // of renaming the entry state — the new line typed before the old one is deleted — and `nav.rs`'s
        // module doc says navigation is worth most exactly then.
        let src = "tapes 1\nstart a\nstart b\nstate a: accept\nstate b: accept\n";
        let (doc, nav) = parse_tm_nav(src);
        assert!(doc.machine.is_none(), "the premise: a duplicate start line is an error");
        let mut spans = Vec::new();
        let mut i = 0;
        while let Some(o) = nav.get(i) {
            assert_eq!(src.get(o.span.start..o.span.end), Some(o.name.as_str()));
            spans.push(o.span.start);
            i += 1;
        }
        assert_eq!(spans, vec![14, 22, 30, 46], "start a, start b, state a:, state b:");
        assert_eq!(src.get(22..23), Some("b"), "the name on the DUPLICATE line");
    }

    #[test]
    fn a_trailing_comment_does_not_shift_any_span() {
        // The sibling invariant to `rxm_syntax`'s test of the same name, which pins an
        // off-by-the-comment-length defect there. This form's arithmetic uses a LEADING pad and is
        // not exposed to it — which is a thing to hold with a test rather than to conclude from
        // reading, since the two parsers compute their offsets differently.
        // **SPACING THE PRINTER NEVER EMITS, WHICH IS THE POINT.** Every other fixture in this
        // file uses one space after each keyword — printer layout — and the population this
        // feature exists for is hand-written files, where names get aligned. A fixture with single
        // spaces throughout would pass even while `start  scan` reports a span beginning on the space.
        let src = "tapes 1 ; t\nstart  scan ; go\n   state   scan: ; here\n  [1] -> write [*], move [R], goto   scan ; loop\nstate halt: accept ; done\n";
        let (_doc, nav) = parse_tm_nav(src);
        let mut seen = 0;
        while let Some(occ) = nav.get(seen) {
            assert_eq!(
                src.get(occ.span.start..occ.span.end),
                Some(occ.name.as_str()),
                "occurrence {seen} ({:?}) spans {}..{}, which is not its own name",
                occ.name,
                occ.span.start,
                occ.span.end
            );
            seen += 1;
        }
        assert_eq!(seen, 4, "start, two state definitions, one goto");
    }

    #[test]
    fn parse_tm_full_is_exactly_the_documents_half_of_parse_tm_nav() {
        // The two share `parse_tm_into` and differ in whether it is handed an index to fill, so the
        // sources reach each place the index is written: a `start`, a state, a rule's `goto`, a rule
        // below a refused state, and a symbolic rule among a char machine's.
        let stray = "tapes 1\nstart s\nstate:\n  [*] -> write [*], move [S], goto t\nstate s: accept\n";
        let symbolic = "tapes 1\nstart s\nstate s:\n  if r0 == 0 -> goto halt\n";
        let broken = "tapes 2\nstart nowhere\nstate s:\n  [*] -> write [*], move [S], goto t\nstate s:\n";
        for src in [NAV_TM, stray, symbolic, broken, "tapes 1\nstate q0:\n", "", "tapes\n"] {
            assert_eq!(parse_tm_full(src), parse_tm_nav(src).0, "disagreement on {src:?}");
        }
        assert_eq!(parse_tm_full(NAV_TM).machine, Some(increment()));
    }

    /// **`line_containing` MUST RESOLVE AN OFFSET SITTING INSIDE A LINE'S TERMINATOR, CRLF
    /// INCLUDED.** `rule_at` and `state_rule_count` are `pub`-reachable and read files that may be
    /// CRLF, and both are keyed on this private helper — a hole here answers `null` at the end of
    /// every CRLF line. Every offset in `0..=src.len()` is covered for both an LF and a CRLF
    /// document, plus one offset past `src.len()` for each.
    #[test]
    fn line_containing_resolves_every_offset_including_inside_a_crlf_terminator() {
        let lf = "abc\ndef\n";
        // LF has nothing to expose: a one-byte terminator has no second byte to fall through on, so
        // every offset up to and including `src.len()` already lands on the line it terminates.
        let want_lf = ["abc", "abc", "abc", "abc", "def", "def", "def", "def", "def"];
        for (offset, want) in want_lf.iter().enumerate() {
            let (_, line) = line_containing(lf, offset).unwrap_or_else(|| panic!("offset {offset} answered None"));
            assert_eq!(line, *want, "offset {offset}");
        }
        assert_eq!(line_containing(lf, lf.len() + 1), None, "past end of file");

        let crlf = "abc\r\ndef\r\n";
        // CRLF: offsets 4 and 9 sit ON the terminator's `\n` byte (`\r` is at 3 and 8) and resolve to
        // the line the terminator belongs to. Offset 10 is end-of-file (`== crlf.len()`) and still
        // resolves; offset 11 is genuinely past it and must not.
        let want_crlf = ["abc", "abc", "abc", "abc", "abc", "def", "def", "def", "def", "def", "def"];
        for (offset, want) in want_crlf.iter().enumerate() {
            let (_, line) = line_containing(crlf, offset)
                .unwrap_or_else(|| panic!("offset {offset} (inside a CRLF terminator, or at EOF) answered None"));
            assert_eq!(line, *want, "offset {offset}");
        }
        assert_eq!(line_containing(crlf, crlf.len() + 1), None, "past end of file");

        // Named individually too, so the boundary each covers is legible without counting indices.
        assert_eq!(line_containing(crlf, 4).map(|(_, l)| l), Some("abc"), "inside the FIRST line's CRLF terminator");
        assert_eq!(line_containing(crlf, 9).map(|(_, l)| l), Some("def"), "inside the LAST line's CRLF terminator");
        assert_eq!(line_containing(crlf, 3).map(|(_, l)| l), Some("abc"), "end-of-line, right before the terminator");
        assert_eq!(line_containing(crlf, crlf.len()).map(|(_, l)| l), Some("def"), "end-of-file");
        assert_eq!(line_containing(crlf, crlf.len() + 1), None, "past end-of-file");
    }
}
