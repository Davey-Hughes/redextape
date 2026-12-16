//! The `.rxml` lexer: OCaml's spelling of the subset the ML-like front-end reads, with `(* *)` comments
//! kept for classification. What OCaml spells and this subset lacks is lexed far enough to be named in
//! a diagnostic rather than reported as stray characters.

use crate::diagnostic::Diagnostic;
use crate::span::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Nat(u64),
    /// A lowercase name, `[a-z_][A-Za-z0-9_]*`, other than a lone `_`.
    Ident,
    /// A capitalized name, `[A-Z][A-Za-z0-9_]*`: a constructor.
    Ctor,
    /// A type variable, `'a`: a quote and a lowercase name, which only a type declaration reads.
    TyVar,
    /// A keyword this subset reads.
    Keyword(Keyword),
    /// An OCaml keyword this subset does not read: the parser names it in its refusal.
    Unsupported,
    Underscore,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Semi,
    SemiSemi,
    Comma,
    ColonColon,
    Colon,
    Arrow,
    Bar,
    Plus,
    Minus,
    Star,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    AndAnd,
    OrOr,
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyword {
    Let,
    Rec,
    And,
    In,
    Fun,
    If,
    Then,
    Else,
    Match,
    With,
    When,
    True,
    False,
    Not,
    Type,
    Of,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// The OCaml keywords outside the subset, each refused by name wherever it stands.
const UNSUPPORTED: &[&str] = &[
    "as",
    "assert",
    "begin",
    "class",
    "constraint",
    "do",
    "done",
    "downto",
    "end",
    "exception",
    "external",
    "for",
    "function",
    "functor",
    "include",
    "inherit",
    "initializer",
    "land",
    "lazy",
    "lor",
    "lsl",
    "lsr",
    "lxor",
    "asr",
    "method",
    "mod",
    "module",
    "mutable",
    "new",
    "nonrec",
    "object",
    "open",
    "or",
    "private",
    "raise",
    "ref",
    "sig",
    "struct",
    "to",
    "try",
    "val",
    "virtual",
    "while",
];

fn keyword(word: &str) -> Option<Keyword> {
    Some(match word {
        "let" => Keyword::Let,
        "rec" => Keyword::Rec,
        "and" => Keyword::And,
        "in" => Keyword::In,
        "fun" => Keyword::Fun,
        "if" => Keyword::If,
        "then" => Keyword::Then,
        "else" => Keyword::Else,
        "match" => Keyword::Match,
        "with" => Keyword::With,
        "when" => Keyword::When,
        "true" => Keyword::True,
        "false" => Keyword::False,
        "not" => Keyword::Not,
        "type" => Keyword::Type,
        "of" => Keyword::Of,
        _ => return None,
    })
}

/// `src` as tokens ending in `Eof`, its comments' spans, and what the lexer refused. A refused
/// character is skipped; a refused name or number still yields its token, so the parser reads on.
#[must_use]
pub fn lex(src: &str) -> (Vec<Token>, Vec<Span>, Vec<Diagnostic>) {
    let bytes = src.as_bytes();
    let (mut toks, mut comments, mut diags) = (Vec::new(), Vec::new(), Vec::new());
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(b"(*") {
            let (end, diag) = comment(bytes, i);
            comments.push(Span::new(i, end));
            diags.extend(diag);
            i = end;
            continue;
        }
        let start = i;
        if c.is_ascii_digit() {
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let value = src[start..i].parse().unwrap_or_else(|_| {
                diags.push(Diagnostic::error(Span::new(start, i), "this number is too large"));
                u64::MAX
            });
            toks.push(Token { kind: TokenKind::Nat(value), span: Span::new(start, i) });
            continue;
        }
        if c == b'\'' {
            let end = type_variable(src, start, &mut diags);
            if end > start + 1 {
                toks.push(Token { kind: TokenKind::TyVar, span: Span::new(start, end) });
            }
            i = end.max(start + 1);
            continue;
        }
        if c == b'_' || c.is_ascii_alphabetic() {
            let (kind, end) = word(src, start, &mut diags);
            toks.push(Token { kind, span: Span::new(start, end) });
            i = end;
            continue;
        }
        let Some((kind, len)) = punctuation(c, bytes.get(i + 1).copied()) else {
            let ch = src[i..].chars().next().unwrap_or('\u{fffd}');
            diags.push(Diagnostic::error(Span::new(i, i + ch.len_utf8()), unexpected(ch)));
            i += ch.len_utf8();
            continue;
        };
        let span = Span::new(i, i + len);
        match &src[i..i + len] {
            "==" => diags.push(Diagnostic::error(span, "`==` is physical equality in ML: write `=`")),
            "!=" => diags.push(Diagnostic::error(span, "`!=` is physical inequality in ML: write `<>`")),
            _ => {}
        }
        toks.push(Token { kind, span });
        i += len;
    }
    toks.push(Token { kind: TokenKind::Eof, span: Span::new(src.len(), src.len()) });
    (toks, comments, diags)
}

/// The name, constructor or keyword starting at `start`, and where it ends. A capitalized word is a
/// constructor. A prime is refused, but the word still lexes, so the parser reads on past it.
fn word(src: &str, start: usize, diags: &mut Vec<Diagnostic>) -> (TokenKind, usize) {
    let bytes = src.as_bytes();
    let mut i = start;
    while i < bytes.len() && (bytes[i] == b'_' || bytes[i].is_ascii_alphanumeric()) {
        i += 1;
    }
    let primes = i;
    while i < bytes.len() && bytes[i] == b'\'' {
        i += 1;
    }
    let word = &src[start..primes];
    let span = Span::new(start, i);
    if i > primes {
        let message = format!("`{}` has a prime: names in the ML-like front-end cannot contain `'`", &src[start..i]);
        diags.push(Diagnostic::error(span, message));
    }
    if bytes[start].is_ascii_uppercase() {
        return (TokenKind::Ctor, i);
    }
    let kind = match keyword(word) {
        Some(k) => TokenKind::Keyword(k),
        None if word == "_" => TokenKind::Underscore,
        None if UNSUPPORTED.contains(&word) => TokenKind::Unsupported,
        None => TokenKind::Ident,
    };
    (kind, i)
}

/// The end of the type variable `'a` starting at `start`, its quote included, or `start + 1` past a
/// lone quote. A quote with no name after it, a character literal and a capitalized variable are
/// refused, the last still lexing as a type variable so the parser reads on.
fn type_variable(src: &str, start: usize, diags: &mut Vec<Diagnostic>) -> usize {
    let bytes = src.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() && (bytes[i] == b'_' || bytes[i].is_ascii_alphanumeric()) {
        i += 1;
    }
    if bytes.get(i) == Some(&b'\'') {
        diags.push(Diagnostic::error(Span::new(start, i + 1), "character literals are not supported"));
        return i + 1;
    }
    if i == start + 1 {
        diags.push(Diagnostic::error(Span::new(start, i), unexpected('\'')));
        return i;
    }
    if !bytes[start + 1].is_ascii_lowercase() {
        let message = format!("the type variable `{}` must start with a lowercase letter", &src[start..i]);
        diags.push(Diagnostic::error(Span::new(start, i), message));
    }
    i
}

/// The operator or bracket that `c`, then `next`, open, and its length. `==` and `!=` lex as `=` and
/// `<>` so a refused one still parses as the comparison it was meant to be.
fn punctuation(c: u8, next: Option<u8>) -> Option<(TokenKind, usize)> {
    Some(match (c, next) {
        (b';', Some(b';')) => (TokenKind::SemiSemi, 2),
        (b':', Some(b':')) => (TokenKind::ColonColon, 2),
        (b'-', Some(b'>')) => (TokenKind::Arrow, 2),
        (b'<', Some(b'>')) | (b'!', Some(b'=')) => (TokenKind::Ne, 2),
        (b'<', Some(b'=')) => (TokenKind::Le, 2),
        (b'>', Some(b'=')) => (TokenKind::Ge, 2),
        (b'&', Some(b'&')) => (TokenKind::AndAnd, 2),
        (b'|', Some(b'|')) => (TokenKind::OrOr, 2),
        (b'=', Some(b'=')) => (TokenKind::Eq, 2),
        (b'(', _) => (TokenKind::LParen, 1),
        (b')', _) => (TokenKind::RParen, 1),
        (b'[', _) => (TokenKind::LBracket, 1),
        (b']', _) => (TokenKind::RBracket, 1),
        (b';', _) => (TokenKind::Semi, 1),
        (b',', _) => (TokenKind::Comma, 1),
        (b':', _) => (TokenKind::Colon, 1),
        (b'|', _) => (TokenKind::Bar, 1),
        (b'+', _) => (TokenKind::Plus, 1),
        (b'-', _) => (TokenKind::Minus, 1),
        (b'*', _) => (TokenKind::Star, 1),
        (b'=', _) => (TokenKind::Eq, 1),
        (b'<', _) => (TokenKind::Lt, 1),
        (b'>', _) => (TokenKind::Gt, 1),
        _ => return None,
    })
}

/// The refusal for a character no token starts with, naming the construct it most likely opens.
fn unexpected(ch: char) -> String {
    let what = match ch {
        '\'' => "a type variable is a quote and a lowercase name, `'a`, and character literals are not supported",
        '"' => "strings are not supported",
        '/' => "division is not supported",
        '.' => "`.` is not supported: there are no modules, records or floats",
        '$' => "`$` cannot appear in a name",
        _ => "this character is not part of the ML-like front-end",
    };
    format!("unexpected `{ch}`: {what}")
}

/// The end of the comment opening at `start`, and a refusal for a nested opener or a missing `*)`.
/// A nested `(*` is refused rather than counted, so the comment still ends at the first `*)`.
fn comment(bytes: &[u8], start: usize) -> (usize, Option<Diagnostic>) {
    let mut i = start + 2;
    let mut diag = None;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"*)") {
            return (i + 2, diag);
        }
        if bytes[i..].starts_with(b"(*") && diag.is_none() {
            diag = Some(Diagnostic::error(Span::new(i, i + 2), "nested comments are not supported"));
            i += 2;
            continue;
        }
        i += 1;
    }
    (bytes.len(), Some(Diagnostic::error(Span::new(start, start + 2), "this comment is never closed: add `*)`")))
}
