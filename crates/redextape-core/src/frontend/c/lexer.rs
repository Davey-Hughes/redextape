//! The rxC lexer. It reads what the front-end runs and also lexes the C it refuses (`#` lines, bitwise
//! and member operators, reserved words), so the parser can name each refusal at its span rather than
//! report an unknown character. `$` and anything outside C's character set is unlexable: `$` names are
//! the ones desugar mints. A character or string literal is read through `escape::scan_in` with C's
//! escapes, and what is wrong with one is reported here; its token is still emitted, so the parser
//! reads on.

use crate::diagnostic::{Diagnostic, LEX_ERRORS, Reported};
use crate::span::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tok {
    Nat(u64),
    Ident,
    True,
    False,
    // Statements.
    If,
    Else,
    While,
    For,
    Return,
    Break,
    Continue,
    Switch,
    Case,
    Default,
    Do,
    // The written types.
    NatTy,
    IntTy,
    /// `char`, which names `int`.
    CharTy,
    BoolTy,
    ListTy,
    Void,
    /// `struct` and `enum`, which declare a tag and name the type it stands for.
    Struct,
    Enum,
    /// `typedef`, which names a type at the top level.
    Typedef,
    /// A C keyword this front-end refuses wherever it stands: `union`, `sizeof`.
    Reserved,
    // Operators.
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    EqEq,
    Ne,
    Lt,
    Le,
    /// One `>`. `>>` is two of them, so `list<list<nat>>` closes twice; the parser refuses a shift as
    /// two adjacent `>`.
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Bang,
    Assign,
    /// `+= -= *= /= %=`, by the operator it stores.
    OpAssign(crate::ast::BinOp),
    PlusPlus,
    MinusMinus,
    // Refused operators, lexed so each refusal can name its construct.
    /// `&`: address-of or bitwise and.
    Amp,
    /// `| ^ ~ <<` and every compound assignment that stores one of them, or `>>`'s.
    Bitwise,
    /// `?`, opening the conditional operator's first value.
    Question,
    /// `->`, a member reached through a pointer.
    Arrow,
    // Delimiters.
    /// `.`, a member of a struct, or a designator in an initializer.
    Dot,
    /// After a `case` or `default` label, and before the second value of `?:`.
    Colon,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Semi,
    // Literals and refused lines.
    /// A string literal, `"…"`.
    Str,
    /// A character literal, `'…'`.
    Char,
    /// A `#` line, to its end.
    Directive,
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Token {
    pub kind: Tok,
    pub span: Span,
}

/// The kind a word lexes as: a keyword, a written type, a reserved C word, or an identifier.
fn word(text: &str) -> Tok {
    match text {
        "if" => Tok::If,
        "else" => Tok::Else,
        "while" => Tok::While,
        "for" => Tok::For,
        "return" => Tok::Return,
        "break" => Tok::Break,
        "continue" => Tok::Continue,
        "switch" => Tok::Switch,
        "case" => Tok::Case,
        "default" => Tok::Default,
        "do" => Tok::Do,
        "struct" => Tok::Struct,
        "enum" => Tok::Enum,
        "typedef" => Tok::Typedef,
        "true" => Tok::True,
        "false" => Tok::False,
        "nat" => Tok::NatTy,
        "int" => Tok::IntTy,
        "char" => Tok::CharTy,
        "bool" => Tok::BoolTy,
        "list" => Tok::ListTy,
        "void" => Tok::Void,
        _ if RESERVED.contains(&text) => Tok::Reserved,
        _ => Tok::Ident,
    }
}

/// On `Language`, since nothing outside this front-end can name this module.
impl crate::language::Language {
    /// Every word `word` reads as an rxC keyword or type, in its order, for completion to offer: a `match`
    /// cannot be listed, so a test in `complete` holds the two together. `void` and `RESERVED`'s are left out, as
    /// each is an error wherever it is written.
    pub(crate) const C_KEYWORDS: &'static [&'static str] = &[
        "if", "else", "while", "for", "return", "break", "continue", "switch", "case", "default", "do", "struct",
        "enum", "typedef", "true", "false", "nat", "int", "char", "bool", "list",
    ];
}

/// C's keywords that this front-end has no construct for. Reserved, so none of them can name a variable
/// and each refusal can name it.
pub(crate) const RESERVED: &[&str] = &[
    "auto", "const", "double", "extern", "float", "goto", "inline", "long", "register", "restrict", "short", "signed",
    "sizeof", "static", "union", "unsigned", "volatile",
];

/// `src` as tokens ending in `Eof`, the comment spans in source order, and what could not be lexed.
pub(crate) fn lex(src: &str) -> (Vec<Token>, Vec<Span>, Vec<Diagnostic>) {
    let bytes = src.as_bytes();
    let mut toks = Vec::new();
    let mut comments = Vec::new();
    let mut diags = Reported::default();
    let mut i = 0;
    while let Some(&c) = bytes.get(i) {
        let start = i;
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(b"//") {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            comments.push(Span::new(start, i));
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            // Comments do not nest: the first `*/` closes this one.
            if let Some(k) = src[i + 2..].find("*/") {
                i += k + 4;
            } else {
                i = bytes.len();
                diags.push(Diagnostic::error(Span::new(start, start + 2), "unterminated comment"));
            }
            comments.push(Span::new(start, i));
            continue;
        }
        let kind = if c.is_ascii_digit() {
            while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            let value = src[start..i].parse::<u64>();
            // A suffix, a hex prefix or a fraction is part of the literal C would read, so it is
            // refused as one rather than lexed as a number followed by a name.
            if bytes.get(i).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'.') {
                while bytes.get(i).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'.') {
                    i += 1;
                }
                diags.push(Diagnostic::error(Span::new(start, i), "a number is written in decimal digits only"));
            } else if c == b'0' && i - start > 1 {
                // C reads `010` as octal 8; reading it as 10 would run it differently.
                diags.push(Diagnostic::error(
                    Span::new(start, i),
                    "a number with a leading `0` is octal in C: drop the `0`",
                ));
            } else if value.is_err() {
                let message = format!("`{}` is larger than the largest `nat`, {}", &src[start..i], u64::MAX);
                diags.push(Diagnostic::error(Span::new(start, i), message));
            }
            Tok::Nat(value.unwrap_or(u64::MAX))
        } else if c == b'_' || c.is_ascii_alphabetic() {
            while bytes.get(i).is_some_and(|b| *b == b'_' || b.is_ascii_alphanumeric()) {
                i += 1;
            }
            word(&src[start..i])
        } else if c == b'"' || c == b'\'' {
            let scanned = crate::escape::scan_in(src, i, crate::language::Language::C);
            i = scanned.end;
            if c == b'\'' && scanned.diags.is_empty() && scanned.chars.len() != 1 {
                // redextape's words for the same two faults.
                let message = if scanned.chars.is_empty() {
                    "empty character literal"
                } else {
                    "a character literal holds one character; use `\"…\"` for a string"
                };
                diags.push(Diagnostic::error(Span::new(start, i), message));
            }
            diags.extend(scanned.diags);
            if c == b'"' { Tok::Str } else { Tok::Char }
        } else if c == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            Tok::Directive
        } else if let Some((kind, len)) = operator(&bytes[i..]) {
            i += len;
            kind
        } else {
            // One whole character, so a multi-byte one is reported once and the next starts on a boundary.
            let ch = src[i..].chars().next().unwrap_or('\u{fffd}');
            i += ch.len_utf8();
            diags.push(Diagnostic::error(Span::new(start, i), format!("unexpected character `{ch}`")));
            continue;
        };
        toks.push(Token { kind, span: Span::new(start, i) });
    }
    toks.push(Token { kind: Tok::Eof, span: Span::new(src.len(), src.len()) });
    (toks, comments, diags.finish(src, LEX_ERRORS))
}

/// The operator or delimiter `rest` starts with, and its length: longest first.
fn operator(rest: &[u8]) -> Option<(Tok, usize)> {
    use crate::ast::BinOp;
    const TABLE: &[(&[u8], Tok)] = &[
        (b"<<=", Tok::Bitwise),
        (b"+=", Tok::OpAssign(BinOp::Add)),
        (b"-=", Tok::OpAssign(BinOp::Sub)),
        (b"*=", Tok::OpAssign(BinOp::Mul)),
        (b"/=", Tok::OpAssign(BinOp::Div)),
        (b"%=", Tok::OpAssign(BinOp::Mod)),
        (b"&=", Tok::Bitwise),
        (b"|=", Tok::Bitwise),
        (b"^=", Tok::Bitwise),
        (b"++", Tok::PlusPlus),
        (b"--", Tok::MinusMinus),
        (b"==", Tok::EqEq),
        (b"!=", Tok::Ne),
        (b"<=", Tok::Le),
        (b">=", Tok::Ge),
        (b"&&", Tok::AndAnd),
        (b"||", Tok::OrOr),
        (b"<<", Tok::Bitwise),
        (b"->", Tok::Arrow),
        (b"+", Tok::Plus),
        (b"-", Tok::Minus),
        (b"*", Tok::Star),
        (b"/", Tok::Slash),
        (b"%", Tok::Percent),
        (b"<", Tok::Lt),
        (b">", Tok::Gt),
        (b"!", Tok::Bang),
        (b"=", Tok::Assign),
        (b"&", Tok::Amp),
        (b"|", Tok::Bitwise),
        (b"^", Tok::Bitwise),
        (b"~", Tok::Bitwise),
        (b"?", Tok::Question),
        (b":", Tok::Colon),
        (b".", Tok::Dot),
        (b"(", Tok::LParen),
        (b")", Tok::RParen),
        (b"{", Tok::LBrace),
        (b"}", Tok::RBrace),
        (b"[", Tok::LBracket),
        (b"]", Tok::RBracket),
        (b",", Tok::Comma),
        (b";", Tok::Semi),
    ];
    TABLE.iter().find(|(text, _)| rest.starts_with(text)).map(|&(text, kind)| (kind, text.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<Tok> {
        lex(src).0.into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn a_number_past_the_largest_nat_is_reported_once() {
        let messages = |src: &str| lex(src).2.into_iter().map(|d| d.message).collect::<Vec<_>>();
        assert!(messages("18446744073709551615").is_empty());
        assert_eq!(
            messages("18446744073709551616"),
            ["`18446744073709551616` is larger than the largest `nat`, 18446744073709551615"]
        );
        assert_eq!(messages("99999999999999999999999u"), ["a number is written in decimal digits only"]);
    }

    #[test]
    fn the_diagnostic_cap_bounds_the_report_without_bounding_the_lex() {
        let src = "$ 1\n".repeat(300);
        let (toks, _, diags) = lex(&src);
        assert_eq!(toks.len(), 301);
        assert_eq!(diags.len(), 101);
        assert_eq!(diags[99], Diagnostic::error(Span::new(396, 397), "unexpected character `$`"));
        let end = Span::new(src.len(), src.len());
        assert_eq!(diags[100], Diagnostic::error(end, "200 further character and literal errors not reported"));
        assert_eq!(lex(&"$ ".repeat(100)).2.len(), 100);
    }

    #[test]
    fn words_operators_and_comments_lex() {
        let (toks, comments, diags) = lex("nat x = 1; // one\n/* two */ x += 2;");
        assert!(diags.is_empty(), "{diags:?}");
        assert_eq!(
            toks.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [
                Tok::NatTy,
                Tok::Ident,
                Tok::Assign,
                Tok::Nat(1),
                Tok::Semi,
                Tok::Ident,
                Tok::OpAssign(crate::ast::BinOp::Add),
                Tok::Nat(2),
                Tok::Semi,
                Tok::Eof
            ]
        );
        assert_eq!(comments, [Span::new(11, 17), Span::new(18, 27)]);
    }

    #[test]
    fn a_shift_right_is_two_closing_angles() {
        assert_eq!(
            kinds("list<list<nat>>"),
            [Tok::ListTy, Tok::Lt, Tok::ListTy, Tok::Lt, Tok::NatTy, Tok::Gt, Tok::Gt, Tok::Eof]
        );
        assert_eq!(kinds("a << b")[1], Tok::Bitwise);
    }

    #[test]
    fn a_dollar_is_unlexable_and_refused_c_still_lexes() {
        let (toks, _, diags) = lex("$x");
        assert_eq!(diags, [Diagnostic::error(Span::new(0, 1), "unexpected character `$`")]);
        assert_eq!(toks[0].kind, Tok::Ident);
        assert_eq!(kinds("\"s\" 'c' int short"), [Tok::Str, Tok::Char, Tok::IntTy, Tok::Reserved, Tok::Eof]);
        assert_eq!(kinds("#include <x>\n1"), [Tok::Directive, Tok::Nat(1), Tok::Eof]);
    }

    #[test]
    fn struct_enum_typedef_and_switch_words_lex_as_their_own_and_a_dot_is_not_an_arrow() {
        assert_eq!(
            kinds("struct enum typedef switch case default union"),
            [Tok::Struct, Tok::Enum, Tok::Typedef, Tok::Switch, Tok::Case, Tok::Default, Tok::Reserved, Tok::Eof]
        );
        assert_eq!(kinds("p.x->y"), [Tok::Ident, Tok::Dot, Tok::Ident, Tok::Arrow, Tok::Ident, Tok::Eof]);
    }

    #[test]
    fn a_comment_does_not_nest_and_an_open_one_is_reported() {
        assert_eq!(kinds("/* a /* b */ 1"), [Tok::Nat(1), Tok::Eof]);
        let (_, comments, diags) = lex("1 /* open");
        assert_eq!(comments, [Span::new(2, 9)]);
        assert_eq!(diags, [Diagnostic::error(Span::new(2, 4), "unterminated comment")]);
    }

    #[test]
    fn a_number_with_a_suffix_or_prefix_is_refused_whole() {
        let (toks, _, diags) = lex("0x1F;");
        assert_eq!(toks[0].span, Span::new(0, 4));
        assert_eq!(diags, [Diagnostic::error(Span::new(0, 4), "a number is written in decimal digits only")]);
        let (_, _, diags) = lex("010 0");
        assert_eq!(
            diags,
            [Diagnostic::error(Span::new(0, 3), "a number with a leading `0` is octal in C: drop the `0`")]
        );
    }
}
