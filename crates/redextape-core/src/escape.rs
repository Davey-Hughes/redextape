//! Character and string literals: reading one from source, and writing a code point back as a literal
//! holds it.
//!
//! **ONE READER AND ONE WRITER.** The lexer and the parser both read a literal through `scan`, or
//! `scan_in` for rxML and rxC: the lexer for where it ends and what is wrong with it, the parser for each
//! character and its span. The source printer and the value printer both write through `write_code`, so
//! `fmt`'s output and a printed result spell a character the same way.
//!
//! The escapes are Rust's: `\n \t \r \\ \" \' \0` and `\u{…}` of one to six hex digits naming a Unicode
//! scalar value. rxML reads the same set but `\0`, which OCaml would begin a decimal escape with, so
//! `"\065"` cannot read as three characters there. Either quote may stand bare in either literal. A raw
//! newline or carriage return ends a literal as unterminated, so an unclosed quote stops at the end of
//! its line rather than swallowing the rest of the file.
//!
//! `scan_in` reads a literal with another language's escapes. rxC's are C's `\n \t \r \a \b \f \v \\ \'
//! \" \?`; its literals hold ASCII only, as a character past it has no value C fixes, and C's `\0`,
//! octal, hex and unicode escapes are refused by name.

use crate::diagnostic::Diagnostic;
use crate::language::Language;
use crate::span::Span;
use std::fmt::Write as _;

/// What `scan` read of one literal.
pub(crate) struct Scanned {
    /// The byte offset just past the literal: past its closing quote, or where an unterminated literal
    /// stopped (its line's end or the input's).
    pub end: usize,
    /// Each character the literal holds, with the span of the source that spells it: one byte for `a`,
    /// the whole `\u{e9}` for an escape. A malformed escape contributes nothing here.
    pub chars: Vec<(char, Span)>,
    /// What is wrong with the literal, if anything. A well-formed literal has none.
    pub diags: Vec<Diagnostic>,
}

/// The literal's name in a diagnostic, by its quote.
fn kind_name(quote: u8) -> &'static str {
    if quote == b'\'' { "character literal" } else { "string literal" }
}

/// Read the literal whose opening quote (`'` or `"`) is at byte `start` of `src`, with redextape's escapes.
pub(crate) fn scan(src: &str, start: usize) -> Scanned {
    scan_in(src, start, Language::Redextape)
}

/// `scan` with `language`'s escapes.
pub(crate) fn scan_in(src: &str, start: usize, language: Language) -> Scanned {
    let bytes = src.as_bytes();
    let quote = bytes[start];
    let mut chars = Vec::new();
    let mut diags = Vec::new();
    let mut i = start + 1;
    while let Some(&b) = bytes.get(i) {
        if b == quote {
            return Scanned { end: i + 1, chars, diags };
        }
        if b == b'\n' || b == b'\r' {
            break;
        }
        if b == b'\\' {
            i = match language {
                Language::C => c_escape(src, i, &mut chars, &mut diags),
                Language::Redextape | Language::Ml => escape(src, i, language, &mut chars, &mut diags),
            };
            continue;
        }
        // `i` is always on a character boundary: every step above and in `escape` advances by whole
        // characters or by ASCII bytes.
        let Some(c) = src[i..].chars().next() else { break };
        let span = Span::new(i, i + c.len_utf8());
        if language == Language::C && !c.is_ascii() {
            let shown = if hides_or_reorders(c) { code_point(c) } else { format!("`{c}`") };
            let message = format!("{shown} is not an ASCII character, so its value in C depends on the compiler");
            diags.push(Diagnostic::error(span, message));
        } else {
            chars.push((c, span));
        }
        i += c.len_utf8();
    }
    diags.push(Diagnostic::error(Span::new(start, i), format!("unterminated {}", kind_name(quote))));
    Scanned { end: i, chars, diags }
}

/// Read the escape whose backslash is at byte `at`, answering the offset just past it.
///
/// A backslash with nothing after it on its line reads as nothing, and the newline (or the input's end)
/// then reports the literal unterminated: one fault, one message.
fn escape(
    src: &str,
    at: usize,
    language: Language,
    chars: &mut Vec<(char, Span)>,
    diags: &mut Vec<Diagnostic>,
) -> usize {
    let bytes = src.as_bytes();
    let simple = match bytes.get(at + 1) {
        Some(b'0') if language == Language::Ml => {
            diags.push(Diagnostic::error(Span::new(at, at + 2), "`\\0` is not an escape in rxML: write `\\u{0}`"));
            return at + 2;
        }
        None | Some(b'\n' | b'\r') => return at + 1,
        Some(b'n') => Some('\n'),
        Some(b't') => Some('\t'),
        Some(b'r') => Some('\r'),
        Some(b'\\') => Some('\\'),
        Some(b'"') => Some('"'),
        Some(b'\'') => Some('\''),
        Some(b'0') => Some('\0'),
        Some(b'u') => None,
        Some(_) => return unknown_escape(src, at, diags),
    };
    if let Some(c) = simple {
        chars.push((c, Span::new(at, at + 2)));
        return at + 2;
    }
    unicode_escape(src, at, chars, diags)
}

/// Refuse the escape whose backslash is at byte `at` as unknown, answering the offset just past the
/// character after it.
fn unknown_escape(src: &str, at: usize, diags: &mut Vec<Diagnostic>) -> usize {
    let Some(c) = src[at + 1..].chars().next() else { return at + 1 };
    let end = at + 1 + c.len_utf8();
    let message = if hides_or_reorders(c) {
        format!("unknown character escape: `\\` before {}", code_point(c))
    } else {
        format!("unknown character escape `\\{c}`")
    };
    diags.push(Diagnostic::error(Span::new(at, end), message));
    end
}

/// Read the C escape whose backslash is at byte `at`, answering the offset just past it: one of C's simple
/// escapes, or a refusal. A `\0` refused alone says why a string needs none; one before an octal digit
/// is an octal escape, refused with `\x`, `\u` and `\U` over all the digits each would read.
fn c_escape(src: &str, at: usize, chars: &mut Vec<(char, Span)>, diags: &mut Vec<Diagnostic>) -> usize {
    let bytes = src.as_bytes();
    let simple = match bytes.get(at + 1) {
        None | Some(b'\n' | b'\r') => return at + 1,
        Some(b'n') => '\n',
        Some(b't') => '\t',
        Some(b'r') => '\r',
        Some(b'a') => '\u{7}',
        Some(b'b') => '\u{8}',
        Some(b'f') => '\u{c}',
        Some(b'v') => '\u{b}',
        Some(b'\\') => '\\',
        Some(b'\'') => '\'',
        Some(b'"') => '"',
        Some(b'?') => '?',
        Some(b'0') if !bytes.get(at + 2).is_some_and(|b| (b'0'..=b'7').contains(b)) => {
            diags.push(Diagnostic::error(
                Span::new(at, at + 2),
                "`\\0` is not supported in rxC: a string has no terminating zero",
            ));
            return at + 2;
        }
        Some(&b @ (b'0'..=b'7' | b'x' | b'u' | b'U')) => {
            let (digits, most): (fn(&u8) -> bool, usize) = match b {
                b'x' => (u8::is_ascii_hexdigit, usize::MAX),
                b'u' => (u8::is_ascii_hexdigit, 4),
                b'U' => (u8::is_ascii_hexdigit, 8),
                // The first octal digit is the escape's own letter.
                _ => (|d: &u8| (b'0'..=b'7').contains(d), 2),
            };
            let mut end = at + 2;
            while end - (at + 2) < most && bytes.get(end).is_some_and(digits) {
                end += 1;
            }
            diags
                .push(Diagnostic::error(Span::new(at, end), "octal, hex and unicode escapes are not supported in rxC"));
            return end;
        }
        Some(_) => return unknown_escape(src, at, diags),
    };
    chars.push((simple, Span::new(at, at + 2)));
    at + 2
}

/// Read a `\u{…}` escape whose backslash is at byte `at`, answering the offset just past it.
fn unicode_escape(src: &str, at: usize, chars: &mut Vec<(char, Span)>, diags: &mut Vec<Diagnostic>) -> usize {
    let bytes = src.as_bytes();
    if bytes.get(at + 2) != Some(&b'{') {
        diags.push(Diagnostic::error(Span::new(at, at + 2), "a `\\u` escape must be written `\\u{…}`"));
        return at + 2;
    }
    let digits_start = at + 3;
    let mut j = digits_start;
    while bytes.get(j).is_some_and(u8::is_ascii_hexdigit) {
        j += 1;
    }
    if bytes.get(j) != Some(&b'}') {
        // A character that could go on the escape is one that is not hex; one that ends the literal or
        // its line means the `}` never came.
        let message = match bytes.get(j) {
            Some(&b) if !matches!(b, b'"' | b'\'' | b'\n' | b'\r') => "a unicode escape holds hex digits only",
            _ => "unterminated unicode escape: expected `}`",
        };
        diags.push(Diagnostic::error(Span::new(at, j), message));
        return j;
    }
    let end = j + 1;
    let span = Span::new(at, end);
    let digits = &src[digits_start..j];
    let message = if digits.is_empty() {
        Some("a unicode escape needs at least one hex digit".to_string())
    } else if digits.len() > 6 {
        Some("a unicode escape holds at most 6 hex digits".to_string())
    } else {
        // At most six hex digits, so the parse cannot fail and the value fits a `u32`.
        let code = u32::from_str_radix(digits, 16).unwrap_or(u32::MAX);
        match char::from_u32(code) {
            Some(c) => {
                chars.push((c, span));
                None
            }
            None if code > 0x10_FFFF => Some(format!("unicode escape `\\u{{{digits}}}` is past U+10FFFF")),
            None => {
                Some(format!("unicode escape `\\u{{{digits}}}` is a surrogate (U+D800 to U+DFFF), not a character"))
            }
        }
    };
    if let Some(message) = message {
        diags.push(Diagnostic::error(span, message));
    }
    end
}

/// Whether `c` hides or reorders the text around it: Unicode 18.0's general categories Cc (controls),
/// Cf (format characters, the bidi controls and zero-width characters among them), Zl and Zp (line and
/// paragraph separators). Every writer of a literal or a diagnostic escapes or names one, so neither a
/// literal `fmt` writes, a printed result nor a diagnostic can hide it or be reordered by it.
///
/// Spelled out here rather than read from the toolchain's tables, so a Rust update cannot change what `fmt`
/// writes. Anything else but the backslash and a literal's own quote is written as itself: a combining mark,
/// a non-breaking space, a character outside these categories that draws nothing (U+3164, U+034F, U+FE0F), a
/// private-use or unassigned code point, and a format character a later Unicode adds until it is added.
pub(crate) fn hides_or_reorders(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{890}'..='\u{891}'
            | '\u{8e2}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

/// `c` by its code point, `U+202E`: how a diagnostic speaks of a character that hides or reorders text
/// (`hides_or_reorders`), so the message can neither hide the character it is about nor be reordered by it.
pub(crate) fn code_point(c: char) -> String {
    format!("U+{:04X}", u32::from(c))
}

/// Append `code`, as a literal quoted by `quote` holds it, to `out`.
///
/// The backslash and `quote` itself are escaped, and `\n \t \r \0` are written by name. Every other
/// character that hides or reorders text (`hides_or_reorders`) and every code that is not a Unicode scalar
/// value (a surrogate, or a value past `U+10FFFF`, which `char(n)` can build at run time) is written as a
/// lowercase `\u{…}` of all its hex digits, so no literal `fmt` writes and no printed result holds a
/// control, a format character (a bidi control or a zero-width space among them) or a line or paragraph
/// separator. Everything else is written as itself, a combining mark and a character outside those
/// categories that draws nothing (U+3164, U+034F, U+FE0F) included, so `fmt` turns `"\u{e9}"` into `"é"`.
pub fn write_code(out: &mut String, code: u64, quote: char) {
    write_code_with(out, code, quote, "\\0");
}

/// `write_code` with NUL written as `nul`: rxML has no `\0`, and spells it `\u{0}`.
pub(crate) fn write_code_with(out: &mut String, code: u64, quote: char, nul: &str) {
    let c = u32::try_from(code).ok().and_then(char::from_u32);
    match c {
        Some('\\') => out.push_str("\\\\"),
        Some('\n') => out.push_str("\\n"),
        Some('\t') => out.push_str("\\t"),
        Some('\r') => out.push_str("\\r"),
        Some('\0') => out.push_str(nul),
        Some(c) if c == quote => {
            out.push('\\');
            out.push(c);
        }
        Some(c) if !hides_or_reorders(c) => out.push(c),
        // A control, a format character or a separator, or no character at all.
        _ => {
            let _ = write!(out, "\\u{{{code:x}}}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(src: &str) -> (String, Vec<String>, usize) {
        let s = scan(src, 0);
        (s.chars.iter().map(|(c, _)| *c).collect(), s.diags.into_iter().map(|d| d.message).collect(), s.end)
    }

    #[test]
    fn every_escape_reads_as_its_character() {
        assert_eq!(read(r#""\n\t\r\\\"\'\0\u{21}\u{1F600}""#).0, "\n\t\r\\\"'\0!\u{1F600}");
        assert_eq!(read(r"'\u{0}'").0, "\0");
        assert_eq!(read(r"'\u{10FFFF}'").0, "\u{10FFFF}");
    }

    #[test]
    fn either_quote_stands_bare_in_the_other_literal() {
        assert_eq!(read(r#"'"'"#).0, "\"");
        assert_eq!(read(r#""'""#).0, "'");
    }

    #[test]
    fn each_character_carries_the_span_of_its_spelling() {
        let src = "\"a\\n\u{e9}\\u{21}\"";
        let spans: Vec<&str> = scan(src, 0).chars.iter().map(|(_, s)| &src[s.start..s.end]).collect();
        assert_eq!(spans, ["a", "\\n", "\u{e9}", "\\u{21}"]);
    }

    #[test]
    fn every_refusal_names_its_fault() {
        let cases: [(&str, &str); 9] = [
            (r#""\q""#, "unknown character escape `\\q`"),
            (r#""\u21""#, "a `\\u` escape must be written `\\u{…}`"),
            (r#""\u{21""#, "unterminated unicode escape: expected `}`"),
            (r#""\u{}""#, "a unicode escape needs at least one hex digit"),
            (r#""\u{1000000}""#, "a unicode escape holds at most 6 hex digits"),
            (r#""\u{110000}""#, "unicode escape `\\u{110000}` is past U+10FFFF"),
            (r#""\u{d800}""#, "unicode escape `\\u{d800}` is a surrogate (U+D800 to U+DFFF), not a character"),
            ("\"ab", "unterminated string literal"),
            ("'a", "unterminated character literal"),
        ];
        for (src, want) in cases {
            assert_eq!(read(src).1, [want], "{src}");
        }
    }

    fn read_c(src: &str) -> (Vec<u32>, Vec<(String, &str)>) {
        let s = scan_in(src, 0, Language::C);
        let diags = s.diags.into_iter().map(|d| (d.message, &src[d.span.start..d.span.end])).collect();
        (s.chars.iter().map(|(c, _)| *c as u32).collect(), diags)
    }

    #[test]
    fn c_reads_its_simple_escapes() {
        let (codes, diags) = read_c(r#""\n\t\r\a\b\f\v\\\'\"\?""#);
        assert_eq!(diags, []);
        assert_eq!(codes, [10, 9, 13, 7, 8, 12, 11, 92, 39, 34, 63]);
    }

    #[test]
    fn c_refuses_what_its_compilers_read_otherwise() {
        let zero = "`\\0` is not supported in rxC: a string has no terminating zero";
        let octal = "octal, hex and unicode escapes are not supported in rxC";
        for (src, message, at) in [
            (r#""\0""#, zero, r"\0"),
            (r#""\09""#, zero, r"\0"),
            (r#""\0123""#, octal, r"\012"),
            (r#""\7""#, octal, r"\7"),
            (r#""\x4142g""#, octal, r"\x4142"),
            (r#""\u00e9x""#, octal, r"\u00e9"),
            (r#""\U0001F600x""#, octal, r"\U0001F600"),
            (r#""\q""#, "unknown character escape `\\q`", r"\q"),
            ("\"\u{e9}\"", "`\u{e9}` is not an ASCII character, so its value in C depends on the compiler", "\u{e9}"),
            ("\"\u{202e}\"", "U+202E is not an ASCII character, so its value in C depends on the compiler", "\u{202e}"),
        ] {
            assert_eq!(read_c(src).1, [(message.to_string(), at)], "{src}");
        }
    }

    #[test]
    fn redextape_keeps_its_own_escapes() {
        assert_eq!(scan_in(r#""\0\u{21}""#, 0, Language::Redextape).chars.len(), 2);
        assert_eq!(read(r#""\a""#).1, ["unknown character escape `\\a`"]);
    }

    #[test]
    fn a_raw_newline_ends_the_literal_at_its_line() {
        let (_, diags, end) = read("\"ab\ncd\"");
        assert_eq!(diags, ["unterminated string literal"]);
        assert_eq!(end, 3, "stops before the newline");
        let (_, diags, end) = read("\"ab\r\n\"");
        assert_eq!((diags.len(), end), (1, 3));
        // A backslash ending the line is not an escape of the newline: one fault, the unterminated one.
        let (_, diags, end) = read("\"ab\\\n\"");
        assert_eq!((diags, end), (vec!["unterminated string literal".to_string()], 4));
    }

    fn written(code: u64, quote: char) -> String {
        let mut out = String::new();
        write_code(&mut out, code, quote);
        out
    }

    #[test]
    fn the_writer_names_escapes_and_spells_the_rest() {
        assert_eq!(written('\\' as u64, '"'), "\\\\");
        assert_eq!(written('\n' as u64, '"'), "\\n");
        assert_eq!(written('\t' as u64, '"'), "\\t");
        assert_eq!(written('\r' as u64, '"'), "\\r");
        assert_eq!(written(0, '"'), "\\0");
        assert_eq!(written(1, '"'), "\\u{1}");
        assert_eq!(written(0x7f, '"'), "\\u{7f}");
        assert_eq!(written(0x9f, '"'), "\\u{9f}");
        assert_eq!(written(0xa0, '"'), "\u{a0}");
        assert_eq!(written(0xe9, '"'), "\u{e9}");
        assert_eq!(written(0xd800, '\''), "\\u{d800}");
        assert_eq!(written(0x11_0000, '\''), "\\u{110000}");
        assert_eq!(written(u64::MAX, '\''), "\\u{ffffffffffffffff}");
    }

    #[test]
    fn the_writer_escapes_only_its_own_quote() {
        assert_eq!(written('"' as u64, '"'), "\\\"");
        assert_eq!(written('\'' as u64, '"'), "'");
        assert_eq!(written('\'' as u64, '\''), "\\'");
        assert_eq!(written('"' as u64, '\''), "\"");
    }

    /// Each control, bidi control, zero-width or other format character, and the line and paragraph
    /// separators, are written as `\u{…}`, so `fmt` cannot leave one in a file to hide or reorder the text
    /// after it, and a printed result cannot hold one.
    #[test]
    fn the_writer_escapes_what_hides_or_reorders() {
        let bidi = [0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068, 0x2069, 0x200e, 0x200f, 0x61c];
        let zero_width = [0x200b, 0x200c, 0x200d, 0x2060, 0xfeff];
        let others = [0x1, 0x1b, 0x7f, 0x85, 0x9f, 0xad, 0x600, 0x2028, 0x2029, 0x1_d173, 0xe_0001, 0xe_007f];
        for code in bidi.into_iter().chain(zero_width).chain(others) {
            for quote in ['"', '\''] {
                assert_eq!(written(code, quote), format!("\\u{{{code:x}}}"), "U+{code:04X}");
            }
        }
    }

    /// The set is Unicode 18.0's Cc, Cf, Zl and Zp, held code point for code point against the 25 ranges
    /// `DerivedGeneralCategory-18.0.0.txt` lists for them: 65 controls, 170 format characters and the two
    /// separators. A count alone passes a range moved by one code point; this second copy does not.
    #[test]
    fn the_set_is_unicode_18s_controls_format_characters_and_separators() {
        let controls = [(0x0, 0x1f), (0x7f, 0x9f)];
        let format = [
            (0xad, 0xad),
            (0x600, 0x605),
            (0x61c, 0x61c),
            (0x6dd, 0x6dd),
            (0x70f, 0x70f),
            (0x890, 0x891),
            (0x8e2, 0x8e2),
            (0x180e, 0x180e),
            (0x200b, 0x200f),
            (0x202a, 0x202e),
            (0x2060, 0x2064),
            (0x2066, 0x206f),
            (0xfeff, 0xfeff),
            (0xfff9, 0xfffb),
            (0x1_10bd, 0x1_10bd),
            (0x1_10cd, 0x1_10cd),
            (0x1_3430, 0x1_343f),
            (0x1_bca0, 0x1_bca3),
            (0x1_d173, 0x1_d17a),
            (0xe_0001, 0xe_0001),
            (0xe_0020, 0xe_007f),
        ];
        let separators = [(0x2028, 0x2028), (0x2029, 0x2029)];
        let size = |ranges: &[(u32, u32)]| ranges.iter().map(|&(first, last)| last - first + 1).sum::<u32>();
        assert_eq!([size(&controls), size(&format), size(&separators)], [65, 170, 2]);
        let listed = |code: u32| {
            controls.iter().chain(&format).chain(&separators).any(|&(first, last)| (first..=last).contains(&code))
        };
        for c in (0..=0x10_ffff_u32).filter_map(char::from_u32) {
            let code = u32::from(c);
            assert_eq!(hides_or_reorders(c), listed(code), "U+{code:04X}");
        }
    }

    /// What neither hides nor reorders text is written as itself, so `fmt` keeps a script readable: a
    /// combining mark (Devanagari's virama and vowel signs among them), a non-breaking or other space, a
    /// private-use and an unassigned code point.
    #[test]
    fn the_writer_writes_marks_spaces_and_unassigned_code_points_as_themselves() {
        let shown = [0x301, 0x94d, 0x947, 0xa0, 0x202f, 0x3000, 0xe000, 0xf_0000, 0x378, 0xfffe, 0x10_ffff];
        for code in shown {
            let c = char::from_u32(code).unwrap_or_else(|| panic!("U+{code:04X} is a scalar value"));
            for quote in ['"', '\''] {
                assert_eq!(written(u64::from(code), quote), c.to_string(), "U+{code:04X}");
            }
        }
        assert_eq!(written(u64::from(' '), '"'), " ");
    }

    /// Whatever the writer spells, the reader reads back as the same character.
    #[test]
    fn the_reader_reads_back_what_the_writer_wrote() {
        let samples = [0x61c, 0xd7ff, 0xe000, 0xfeff, 0xfffd, 0x1_f600, 0x10_ffff];
        for code in (0u32..0x370).chain(0x2000..0x2070).chain(samples) {
            let Some(c) = char::from_u32(code) else { continue };
            for quote in ['"', '\''] {
                let mut src = String::from(quote);
                write_code(&mut src, u64::from(code), quote);
                src.push(quote);
                let s = scan(&src, 0);
                assert!(s.diags.is_empty(), "{src:?}");
                assert_eq!(s.chars.iter().map(|(c, _)| *c).collect::<Vec<_>>(), [c], "{src:?}");
            }
        }
    }
}
