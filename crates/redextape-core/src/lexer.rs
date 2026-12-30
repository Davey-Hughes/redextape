//! Hand-written lexer. Skips whitespace and COLLECTS `//` line comments; recognizes keywords, `Nat`, character
//! and string literals, loop labels, identifiers, the v1 operator set, and delimiters. Unknown characters
//! become a `Diagnostic` and are skipped (no token emitted).

use crate::diagnostic::{Diagnostic, LEX_ERRORS, Reported};
use crate::span::Span;
use crate::token::{Comment, Token, TokenKind};
use std::collections::{BTreeSet, HashSet};

type Lexed = (Vec<Token>, Vec<Comment>, Vec<Diagnostic>);

/// Read `src` by Rust's rule for a label, a `'` and a name with no `'` right after it, wherever that can be a
/// program. A line where it cannot be, by an error or a label out of place, is read again with `QuotedText`: what
/// that guesses may only word the errors of a program that has one, never refuse one that has none.
#[must_use]
pub fn lex(src: &str) -> Lexed {
    let plain = read(src, None);
    let quoted = QuotedText::after(src, &plain);
    let (toks, comments, found) = if quoted.doubts.is_empty() { plain } else { read(src, Some(quoted)) };
    // Capped here and not in `read`: each error of the plain reading is a place that `quoted` doubts, so losing one
    // would read other tokens there.
    let mut diags = Reported::default();
    diags.extend(found);
    (toks, comments, diags.finish(src, LEX_ERRORS))
}

fn read<'a>(src: &'a str, mut quoted: Option<QuotedText<'a>>) -> Lexed {
    let mut toks: Vec<Token> = Vec::new();
    let mut comments = Vec::new();
    let mut diags = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let c = bytes[i];
        // Whitespace.
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comments. Kept rather than skipped: a `print ∘ parse` formatter over an AST that never
        // saw them would delete every comment in the file.
        if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            let start = i;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            comments.push(Comment { span: Span::new(start, i), own_line: own_line_at(bytes, start) });
            continue;
        }
        // `..=` before the two-character table, which would split it into `..` and `=`.
        if bytes[i..].starts_with(b"..=") {
            toks.push(Token { kind: TokenKind::DotDotEq, span: Span::new(i, i + 3) });
            i += 3;
            continue;
        }
        // Two-character operators (must be tried before their one-char prefixes).
        if let Some(kind) = two_char_kind(c, bytes.get(i + 1).copied()) {
            toks.push(Token { kind, span: Span::new(i, i + 2) });
            i += 2;
            continue;
        }
        // One-character operators and delimiters.
        if let Some(kind) = one_char_kind(c) {
            toks.push(Token { kind, span: Span::new(i, i + 1) });
            i += 1;
            continue;
        }
        // Nat literals.
        if c.is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let (text, span) = (&src[start..i], Span::new(start, i));
            let value: Option<u64> = text.parse().ok();
            if value.is_none() {
                let msg = format!("`{text}` is larger than the largest `Nat`, {}", u64::MAX);
                diags.push(Diagnostic::error(span, msg));
            }
            toks.push(Token { kind: TokenKind::Nat(value), span });
            continue;
        }
        // Identifiers and keywords.
        if c == b'_' || c.is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len() && (bytes[i] == b'_' || bytes[i].is_ascii_alphanumeric()) {
                i += 1;
            }
            let kind = keyword_kind(&src[start..i]).unwrap_or(TokenKind::Ident);
            // `type` is a name anyone may use, and the keyword only before another name: no program has
            // two names in a row, so reading the first as the keyword there takes none away.
            if kind == TokenKind::Ident
                && let Some(last) = toks.last_mut()
                && last.kind == TokenKind::Ident
                && &src[last.span.start..last.span.end] == "type"
            {
                last.kind = TokenKind::Type;
            }
            toks.push(Token { kind, span: Span::new(start, i) });
            continue;
        }
        // A label. Decided before the literal's reader, which would take `'outer: loop { break '` as one.
        if c == b'\''
            && let Some(end) = label_end(src, i, toks.last(), quoted.as_mut())
        {
            toks.push(Token { kind: TokenKind::Label, span: Span::new(i, end) });
            i = end;
            continue;
        }
        // Character and string literals. A malformed one is reported and its token still emitted, so the
        // parser reads on without a second error of its own.
        if c == b'\'' || c == b'"' {
            let scanned = crate::escape::scan(src, i);
            let span = Span::new(i, scanned.end);
            let clean = scanned.diags.is_empty();
            diags.extend(scanned.diags);
            let kind = if c == b'"' {
                TokenKind::Str
            } else {
                if clean && scanned.chars.len() != 1 {
                    let message = if scanned.chars.is_empty() {
                        "empty character literal"
                    } else {
                        "a character literal holds one character; use `\"…\"` for a string"
                    };
                    diags.push(Diagnostic::error(span, message));
                }
                TokenKind::Char(scanned.chars.first().map_or('\0', |(c, _)| *c))
            };
            toks.push(Token { kind, span });
            i = scanned.end;
            continue;
        }
        // Anything else: one diagnostic per unknown character, then skip it.
        let ch_len = utf8_len(c);
        diags.push(Diagnostic::error(Span::new(i, i + ch_len), unexpected(&src[i..i + ch_len])));
        i += ch_len;
    }

    toks.push(Token { kind: TokenKind::Eof, span: Span::new(src.len(), src.len()) });
    (toks, comments, diags)
}

/// The message for `text`, one character that starts no token.
fn unexpected(text: &str) -> String {
    match text.chars().next() {
        Some(ch) if crate::escape::hides_or_reorders(ch) => {
            format!("unexpected character {}", crate::escape::code_point(ch))
        }
        _ => format!("unexpected character `{text}`"),
    }
}

/// True when only whitespace separates `start` from the previous newline, or from the start of input.
/// Byte-wise and backwards from `start`, so it costs the length of one line at most.
fn own_line_at(bytes: &[u8], start: usize) -> bool {
    let mut j = start;
    while j > 0 {
        j -= 1;
        if bytes[j] == b'\n' {
            return true;
        }
        if !bytes[j].is_ascii_whitespace() {
            return false;
        }
    }
    true
}

/// The end of the label the `'` at `start` begins, or `None` when it begins none. As in Rust, a `'` and a
/// letter or `_` start a run of identifier characters, which is a label unless a `'` right after closes it as
/// a character literal. Where `quoted` takes it for text in the wrong quotes, it is no label either. A letter
/// outside ASCII is read as part of the name, for the parser to refuse as one.
fn label_end<'a>(
    src: &'a str,
    start: usize,
    last: Option<&Token>,
    quoted: Option<&mut QuotedText<'a>>,
) -> Option<usize> {
    let end = start + label_len(&src[start..])?;
    if src[end..].starts_with('\'') {
        return None;
    }
    let Some(quoted) = quoted else { return Some(end) };
    if start >= quoted.end {
        quoted.read(src, start, last.is_some_and(|t| exits(t.kind)));
    }
    (!quoted.starts.contains(&start)).then_some(end)
}

/// The length of the `'` that starts `text` and the name right after it, if one is there.
fn label_len(text: &str) -> Option<usize> {
    let name = &text[1..];
    if !name.starts_with(|c: char| c == '_' || c.is_alphabetic()) {
        return None;
    }
    Some(1 + name.find(|c| !in_name(c)).unwrap_or(name.len()))
}

fn in_name(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

fn exits(kind: TokenKind) -> bool {
    matches!(kind, TokenKind::Break | TokenKind::Continue)
}

/// The quotes that open text in single quotes, such as `'hello world'`, in a stretch of one line that ends at
/// `end`. Read once for the stretch, so that a line of many labels takes time in its length alone.
#[derive(Default)]
struct QuotedText<'a> {
    /// Where the plain reading has an error, or a label that no program has there.
    doubts: BTreeSet<usize>,
    /// Each name that may be a loop's label, with its `'`.
    labels: HashSet<&'a str>,
    /// Where the line read last ends.
    line_end: usize,
    end: usize,
    starts: HashSet<usize>,
}

/// A `'` and a name that nothing has closed yet.
struct OpenName {
    at: usize,
    /// Where it stands as a loop's label does, how many braces were open there.
    of_loop: Option<isize>,
    /// It can be no label, so a `//` or a `\` after it is text too, as in `'see https://…'`.
    text: bool,
}

impl<'a> QuotedText<'a> {
    /// What the plain reading of `src` leaves in doubt. In a program a label comes before the `:` of a loop, or
    /// right after a `break` or `continue`, with a loop's label of that name earlier in the file. Tokens tell, so no
    /// comment or line break can.
    fn after(src: &'a str, (toks, _, diags): &Lexed) -> Self {
        let mut quoted = Self { doubts: diags.iter().map(|d| d.span.start).collect(), ..Self::default() };
        for (i, t) in toks.iter().enumerate().filter(|(_, t)| t.kind == TokenKind::Label) {
            let name = &src[t.span.start..t.span.end];
            let placed = if i > 0 && exits(toks[i - 1].kind) {
                quoted.labels.contains(name)
            } else {
                toks[i + 1].kind == TokenKind::Colon
                    && matches!(toks[i + 2].kind, TokenKind::Loop | TokenKind::While | TokenKind::For)
            };
            if placed {
                quoted.labels.insert(name);
            } else {
                quoted.doubts.insert(t.span.start);
            }
        }
        quoted
    }

    /// Read the line on from `start`, a `'` outside every literal, `after_exit` where a `break` or `continue` is
    /// the token before it. In a program with no mistake in it each `'` is a label's or a character's, so one that can
    /// be neither closes the nearest name left open. Where that name is sure to be a loop's label, it opens text
    /// instead. A `break` or `continue` names a loop only if one may have the name, and has text after it otherwise.
    fn read(&mut self, src: &'a str, start: usize, after_exit: bool) {
        if start >= self.line_end {
            self.line_end = start + src[start..].find(['\n', '\r']).unwrap_or(src.len() - start);
            if self.doubts.range(start..self.line_end).next().is_none() {
                (self.end, self.starts) = (self.line_end, HashSet::new());
                return;
            }
        }
        let line = &src[start..self.line_end];
        let (mut open, mut starts) = (Vec::<OpenName>::new(), HashSet::new());
        let mut braces = 0_isize;
        let (mut strings_close, mut quotes_close) = (true, true);
        let mut at = 0;
        while let Some(c) = line[at..].chars().next() {
            let rest = &line[at..];
            let comment = rest.starts_with("//");
            if comment || c == '\\' {
                let text =
                    open.pop_if(|name| name.text && quotes_close).map(|name| (name.at, literal_len(&line[name.at..])));
                match text {
                    // In a comment, a `'` before a letter is an apostrophe, as in `it's`.
                    Some((name, Some(len)))
                        if name + len > at && !(comment && line[name + len..].starts_with(in_name)) =>
                    {
                        starts.insert(start + name);
                        at = name + len;
                    }
                    _ if comment => break,
                    _ => {
                        quotes_close &= !matches!(text, Some((_, None)));
                        at += 1;
                    }
                }
                continue;
            }
            at += match c {
                '"' if strings_close => literal_len(rest).unwrap_or_else(|| {
                    strings_close = false;
                    1
                }),
                '\'' => match label_len(rest) {
                    Some(len) if rest[len..].starts_with('\'') => len + 1,
                    Some(len) => {
                        let (name, next) = (&rest[..len], rest[len..].trim_start());
                        let exits =
                            (at == 0 && after_exit) || matches!(last_word(line[..at].trim_end()), "break" | "continue");
                        if !(exits && self.labels.contains(name)) {
                            let of_loop = labels_loop(next).then_some(braces);
                            let label = !exits && of_loop.is_some();
                            if label {
                                self.labels.insert(name);
                            }
                            let ended = exits && next.starts_with([';', ',', ')', ']', '}']);
                            open.push(OpenName { at, of_loop, text: !label && !ended });
                        }
                        len
                    }
                    None => character_len(&line[..at], rest).unwrap_or_else(|| match open.last() {
                        Some(OpenName { of_loop: Some(outside), .. })
                            if braces > *outside || operand_stands(&line[..at]) =>
                        {
                            rest[1..].find('\'').map_or(1, |close| close + 2)
                        }
                        _ => {
                            starts.extend(open.pop().map(|name| start + name.at));
                            1
                        }
                    }),
                },
                '{' | '}' => {
                    braces += if c == '{' { 1 } else { -1 };
                    1
                }
                _ => c.len_utf8(),
            };
        }
        (self.end, self.starts) = (start + at, starts);
    }
}

/// Whether `next`, what follows a name on its line, makes it a loop's label.
fn labels_loop(next: &str) -> bool {
    next.strip_prefix(':').is_some_and(|next| {
        let next = next.trim_start();
        matches!(&next[..next.find(|c| !in_name(c)).unwrap_or(next.len())], "loop" | "while" | "for")
    })
}

/// Whether `before` ends in an operator or keyword whose operand comes next.
fn operand_stands(before: &str) -> bool {
    let before = before.trim_end();
    before.ends_with(|c| "+-*/%<>=|&!".contains(c)) || matches!(last_word(before), "return" | "match" | "if")
}

fn last_word(text: &str) -> &str {
    &text[text.trim_end_matches(in_name).len()..]
}

/// The length of the literal whose quote starts `text`, or `None` where nothing closes it.
fn literal_len(text: &str) -> Option<usize> {
    let quote = *text.as_bytes().first()?;
    let mut escaped = false;
    let close = text.bytes().skip(1).position(|b| {
        let closes = b == quote && !escaped;
        escaped = b == b'\\' && !escaped;
        closes
    })?;
    Some(close + 2)
}

/// The length of the character literal that starts `rest`, one of too many characters included, or `None`
/// where the `'` closes text instead: after a word that is no keyword it can do nothing else, so `['a b','c d']`
/// holds no `','`. Where only a value can stand, after a `(` or an `=`, it always opens one. Elsewhere one of too many
/// characters starts with nothing that follows a value, since `'x '; break '` closes text at its first `'`.
fn character_len(before: &str, rest: &str) -> Option<usize> {
    let word = last_word(before);
    if !word.is_empty() && keyword_kind(word).is_none() {
        return None;
    }
    let value_stands = before.trim_end().ends_with(|b| "([{,=".contains(b));
    let mut chars = rest[1..].chars();
    let c = chars.next()?;
    if c == '\'' {
        return value_stands.then_some(2);
    }
    // Past the character, or past an escape's own `\'`.
    let from = 1 + c.len_utf8() + if c == '\\' { chars.next()?.len_utf8() } else { 0 };
    let close = from + rest[from..].find('\'')? + 1;
    let opens = value_stands || (before.ends_with(char::is_whitespace) && !c.is_whitespace() && !";)]},".contains(c));
    (c == '\\' || close == from + 1 || opens).then_some(close)
}

fn two_char_kind(c: u8, next: Option<u8>) -> Option<TokenKind> {
    match (c, next) {
        (b'=', Some(b'=')) => Some(TokenKind::Eq),
        (b'!', Some(b'=')) => Some(TokenKind::Ne),
        (b'<', Some(b'=')) => Some(TokenKind::Le),
        (b'>', Some(b'=')) => Some(TokenKind::Ge),
        (b'&', Some(b'&')) => Some(TokenKind::AndAnd),
        (b'|', Some(b'|')) => Some(TokenKind::OrOr),
        (b'.', Some(b'.')) => Some(TokenKind::DotDot),
        (b'-', Some(b'>')) => Some(TokenKind::Arrow),
        (b'+', Some(b'=')) => Some(TokenKind::PlusAssign),
        (b'-', Some(b'=')) => Some(TokenKind::MinusAssign),
        (b'*', Some(b'=')) => Some(TokenKind::StarAssign),
        (b'/', Some(b'=')) => Some(TokenKind::SlashAssign),
        (b'%', Some(b'=')) => Some(TokenKind::PercentAssign),
        (b'=', Some(b'>')) => Some(TokenKind::FatArrow),
        // Before `one_char_kind`'s `:`, so a path's `::` is one token and `x: T` stays a `Colon`.
        (b':', Some(b':')) => Some(TokenKind::ColonColon),
        _ => None,
    }
}

fn one_char_kind(c: u8) -> Option<TokenKind> {
    Some(match c {
        b'+' => TokenKind::Plus,
        b'-' => TokenKind::Minus,
        b'*' => TokenKind::Star,
        b'<' => TokenKind::Lt,
        b'>' => TokenKind::Gt,
        b'=' => TokenKind::Assign,
        b'(' => TokenKind::LParen,
        b')' => TokenKind::RParen,
        b'{' => TokenKind::LBrace,
        b'}' => TokenKind::RBrace,
        b'[' => TokenKind::LBracket,
        b']' => TokenKind::RBracket,
        b',' => TokenKind::Comma,
        b';' => TokenKind::Semi,
        b'|' => TokenKind::Pipe,
        b'.' => TokenKind::Dot,
        b'!' => TokenKind::Bang,
        // `/` is division only here: `//` is a comment, matched in `lex` before this is consulted.
        b'/' => TokenKind::Slash,
        b'%' => TokenKind::Percent,
        b':' => TokenKind::Colon,
        b'@' => TokenKind::At,
        b'?' => TokenKind::Question,
        _ => return None,
    })
}

/// Every word `keyword_kind` reads as a keyword, in its order, for completion to offer: a `match` cannot be
/// listed, so a test in `complete` holds the two together.
pub(crate) const KEYWORDS: &[&str] = &[
    "fn", "let", "mut", "if", "else", "while", "loop", "true", "false", "for", "in", "break", "continue", "return",
    "match", "panic", "assert", "enum", "struct",
];

pub(crate) fn keyword_kind(text: &str) -> Option<TokenKind> {
    Some(match text {
        "fn" => TokenKind::Fn,
        "let" => TokenKind::Let,
        "mut" => TokenKind::Mut,
        "if" => TokenKind::If,
        "else" => TokenKind::Else,
        "while" => TokenKind::While,
        "loop" => TokenKind::Loop,
        "true" => TokenKind::True,
        "false" => TokenKind::False,
        "for" => TokenKind::For,
        "in" => TokenKind::In,
        "break" => TokenKind::Break,
        "continue" => TokenKind::Continue,
        "return" => TokenKind::Return,
        "match" => TokenKind::Match,
        "panic" => TokenKind::Panic,
        "assert" => TokenKind::Assert,
        "enum" => TokenKind::Enum,
        "struct" => TokenKind::Struct,
        _ => return None,
    })
}

/// Byte length of the UTF-8 character whose leading byte is `c` (for advancing past unknown input).
fn utf8_len(c: u8) -> usize {
    match c {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<TokenKind> {
        let (toks, _comments, diags) = lex(src);
        assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
        toks.into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn lexes_keywords_and_identifiers() {
        use TokenKind::*;
        assert_eq!(
            kinds("fn let mut if else while true false foo"),
            vec![Fn, Let, Mut, If, Else, While, True, False, Ident, Eof,]
        );
    }

    /// A quote right after the run makes it a character literal, whatever its length; without one it is a label,
    /// and nothing after the run is taken with it.
    #[test]
    fn a_label_is_a_quote_and_a_name_with_no_closing_quote() {
        use TokenKind::*;
        assert_eq!(kinds("'a'"), vec![Char('a'), Eof]);
        assert_eq!(kinds("'_'"), vec![Char('_'), Eof]);
        assert_eq!(kinds("['a','b']"), vec![LBracket, Char('a'), Comma, Char('b'), RBracket, Eof]);
        assert_eq!(kinds("'é'"), vec![Char('é'), Eof]);
        assert_eq!(kinds("'a"), vec![Label, Eof]);
        assert_eq!(kinds("'a\n1"), vec![Label, Nat(Some(1)), Eof]);
        assert_eq!(kinds("'outer: loop { break 'outer_2 'a'; }")[..6], [Label, Colon, Loop, LBrace, Break, Label]);
        let src = "'outer: loop { break 'outer_2 'a'; }";
        let labels: Vec<&str> =
            lex(src).0.iter().filter(|t| t.kind == Label).map(|t| &src[t.span.start..t.span.end]).collect();
        assert_eq!(labels, ["'outer", "'outer_2"]);
    }

    #[test]
    fn more_than_one_character_in_quotes_is_still_a_malformed_literal() {
        let (tokens, _, diags) = lex("'ab'");
        assert_eq!(tokens[0], Token { kind: TokenKind::Char('a'), span: Span::new(0, 4) });
        let message = "a character literal holds one character; use `\"…\"` for a string";
        assert_eq!(diags, [Diagnostic::error(Span::new(0, 4), message)]);
    }

    #[test]
    fn lexes_operators_longest_match_first() {
        use TokenKind::*;
        assert_eq!(kinds("== != <= >= < > = + - *"), vec![Eq, Ne, Le, Ge, Lt, Gt, Assign, Plus, Minus, Star, Eof,]);
    }

    #[test]
    fn slash_is_division_unless_doubled_into_a_comment() {
        use TokenKind::*;
        assert_eq!(kinds("7 / 2 % 3 // c"), vec![Nat(Some(7)), Slash, Nat(Some(2)), Percent, Nat(Some(3)), Eof]);
    }

    #[test]
    fn lexes_delimiters_and_nat_literals() {
        use TokenKind::*;
        assert_eq!(
            kinds("(){}[],;|. 0 42"),
            vec![
                LParen,
                RParen,
                LBrace,
                RBrace,
                LBracket,
                RBracket,
                Comma,
                Semi,
                Pipe,
                Dot,
                Nat(Some(0)),
                Nat(Some(42)),
                Eof,
            ]
        );
    }

    #[test]
    fn skips_whitespace_and_line_comments() {
        use TokenKind::*;
        assert_eq!(kinds("1 // a comment\n  2"), vec![Nat(Some(1)), Nat(Some(2)), Eof]);
    }

    /// A number past every `Nat` has no value, so nothing after the lexer can read it as another number.
    #[test]
    fn a_number_past_every_nat_is_refused_and_has_no_value() {
        let src = "18446744073709551616 0018446744073709551615";
        let (toks, _, diags) = lex(src);
        let kinds: Vec<_> = toks.iter().map(|t| t.kind).collect();
        assert_eq!(kinds, [TokenKind::Nat(None), TokenKind::Nat(Some(u64::MAX)), TokenKind::Eof]);
        let msg = "`18446744073709551616` is larger than the largest `Nat`, 18446744073709551615";
        assert_eq!(diags, [Diagnostic::error(Span::new(0, 20), msg)]);
    }

    /// The first hundred are the ones an uncapped lex reports, and every token is still read.
    #[test]
    fn the_diagnostic_cap_bounds_the_report_without_bounding_the_lex() {
        let src = "$ 1\n".repeat(300);
        let (toks, _, diags) = lex(&src);
        assert_eq!(toks.len(), 301);
        assert_eq!(diags.len(), 101);
        for (i, d) in diags[..100].iter().enumerate() {
            assert_eq!(*d, Diagnostic::error(Span::new(4 * i, 4 * i + 1), "unexpected character `$`"));
        }
        let end = Span::new(src.len(), src.len());
        assert_eq!(diags[100], Diagnostic::error(end, "200 further character and literal errors not reported"));
        assert_eq!(lex(&"$ ".repeat(100)).2.len(), 100);
    }

    /// Text in single quotes is told from a label by the errors around it, which the cap must not hide. Here only
    /// the lone closing `'` is one: `'a` stands where a loop's label does.
    #[test]
    fn text_in_single_quotes_reads_the_same_past_the_diagnostic_cap() {
        let quoted = "'a: loop { }'";
        let after = lex(&format!("{}{quoted}", "$\n".repeat(300)));
        let kinds = |toks: &[Token]| toks.iter().map(|t| t.kind).collect::<Vec<_>>();
        assert_eq!(kinds(&after.0), kinds(&lex(quoted).0));
        assert_eq!(after.2.last().unwrap().message, "201 further character and literal errors not reported");
    }

    #[test]
    fn ident_text_is_recovered_by_span() {
        let src = "count_down";
        let (toks, _, _) = lex(src);
        assert_eq!(toks[0].kind, TokenKind::Ident);
        assert_eq!(&src[toks[0].span.start..toks[0].span.end], "count_down");
    }

    /// The message quotes the character unless it hides or reorders text, and names such a one by its code
    /// point, so the message never holds a control, a format character or a separator. A character outside
    /// those that draws nothing or looks like a space is quoted as it is.
    #[test]
    fn an_unknown_char_is_quoted_or_named_by_its_code_point() {
        let messages = |src: &str| lex(src).2.into_iter().map(|d| d.message).collect::<Vec<_>>();
        assert_eq!(messages("1 $ 2"), ["unexpected character `$`"]);
        assert_eq!(messages("1 \u{a0} 2"), ["unexpected character `\u{a0}`"]);
        assert_eq!(messages("1 \u{301} 2"), ["unexpected character `\u{301}`"]);
        assert_eq!(messages("1 \u{202e} 2"), ["unexpected character U+202E"]);
        assert_eq!(messages("1 \u{b} 2"), ["unexpected character U+000B"]);
    }

    #[test]
    fn unknown_char_becomes_a_diagnostic_and_is_skipped() {
        let (toks, _, diags) = lex("1 $ 2");
        assert_eq!(diags.len(), 1);
        assert_eq!(&"1 $ 2"[diags[0].span.start..diags[0].span.end], "$");
        assert_eq!(
            toks.iter().map(|t| t.kind).collect::<Vec<_>>(),
            vec![TokenKind::Nat(Some(1)), TokenKind::Nat(Some(2)), TokenKind::Eof,]
        );
    }

    #[test]
    fn comments_are_collected_with_their_spans_and_text() {
        let src = "1 // a comment\n2";
        let (toks, comments, diags) = lex(src);
        assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
        assert_eq!(
            toks.iter().map(|t| t.kind).collect::<Vec<_>>(),
            vec![TokenKind::Nat(Some(1)), TokenKind::Nat(Some(2)), TokenKind::Eof,]
        );
        assert_eq!(comments.len(), 1);
        assert_eq!(&src[comments[0].span.start..comments[0].span.end], "// a comment");
    }

    #[test]
    fn own_line_is_true_only_when_nothing_but_whitespace_precedes_on_the_line() {
        let (_, comments, _) = lex("1 // trailing\n  // leading\n2");
        assert_eq!(comments.len(), 2);
        assert!(!comments[0].own_line, "a comment after code on the same line is trailing");
        assert!(comments[1].own_line, "a comment with only whitespace before it owns its line");
    }

    #[test]
    fn a_comment_at_the_very_start_of_input_owns_its_line() {
        let (_, comments, _) = lex("// first thing\n1");
        assert_eq!(comments.len(), 1);
        assert!(comments[0].own_line);
    }

    #[test]
    fn a_comment_with_no_trailing_newline_ends_at_end_of_input() {
        let src = "1 // to the end";
        let (_, comments, _) = lex(src);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].span.end, src.len());
        assert_eq!(&src[comments[0].span.start..comments[0].span.end], "// to the end");
    }

    #[test]
    fn a_crlf_line_ending_leaves_the_carriage_return_inside_the_span() {
        // The span stops at `\n`, so a `\r` before it is inside the comment text. The printer trims
        // trailing whitespace (design §3), which is where that is handled — recorded here so the
        // trimming has a reason rather than looking defensive.
        let src = "1 // note\r\n2";
        let (_, comments, _) = lex(src);
        assert_eq!(&src[comments[0].span.start..comments[0].span.end], "// note\r");
    }

    #[test]
    fn a_bare_double_slash_is_still_a_comment() {
        let src = "1 //\n2";
        let (_, comments, _) = lex(src);
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].span.end - comments[0].span.start, 2);
    }

    #[test]
    fn lexes_the_boolean_operators_and_keeps_bang_equals_one_token() {
        use TokenKind::*;
        // `!=` is in the two-character table, which runs before the one-character `!`.
        assert_eq!(kinds("&& || ! != !x"), vec![AndAnd, OrOr, Bang, Ne, Bang, Ident, Eof]);
    }

    #[test]
    fn a_lone_ampersand_is_still_an_unknown_character() {
        let (toks, _, diags) = lex("a & b");
        assert_eq!(diags.len(), 1);
        assert_eq!(&"a & b"[diags[0].span.start..diags[0].span.end], "&");
        assert_eq!(
            toks.iter().map(|t| t.kind).collect::<Vec<_>>(),
            vec![TokenKind::Ident, TokenKind::Ident, TokenKind::Eof]
        );
    }

    /// `..` is one token where `.` is another, and `for`/`in` are words only when they stand alone:
    /// `forx` and `index` are names, and `0..3` is a range rather than a method call on `0`.
    #[test]
    fn lexes_the_for_header_tokens() {
        use TokenKind::*;
        assert_eq!(
            kinds("for in .. . forx index 0..3"),
            vec![For, In, DotDot, Dot, Ident, Ident, Nat(Some(0)), DotDot, Nat(Some(3)), Eof]
        );
    }

    /// `..=` is one token, not `..` then `=`; a `..` after it is still `..`.
    #[test]
    fn lexes_dot_dot_eq_as_one_token() {
        use TokenKind::*;
        assert_eq!(kinds("a..=b .."), vec![Ident, DotDotEq, Ident, DotDot, Eof]);
    }

    /// Each compound assignment is one token, and `//` is still a comment rather than `/` then `/=`.
    #[test]
    fn lexes_the_compound_assignment_operators() {
        use TokenKind::*;
        assert_eq!(
            kinds("+= -= *= /= %= // c"),
            vec![PlusAssign, MinusAssign, StarAssign, SlashAssign, PercentAssign, Eof]
        );
    }

    /// `=>` is one token where `=` and `>` are two others, `@` is a token of its own, and `match` is a word
    /// only when it stands alone: `matches` is a name.
    #[test]
    fn lexes_the_match_tokens() {
        use TokenKind::*;
        assert_eq!(
            kinds("match => = > >= @ matches t@.."),
            vec![Match, FatArrow, Assign, Gt, Ge, At, Ident, Ident, At, DotDot, Eof]
        );
    }
}
