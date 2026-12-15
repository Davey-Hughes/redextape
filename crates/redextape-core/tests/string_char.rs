// Test target: a fixture that fails to build IS the failure this file reports, so panicking is
// deliberate here. The `allow-*-in-tests` keys in `clippy.toml` only reach `#[test]` functions and
// `#[cfg(test)]` modules, not the free helpers below, so the exemption is stated per target.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]
//! The front end of character and string literals, from source text: what the lexer refuses and how
//! often, what `fmt` writes back, what the typechecker makes of the literals and the four conversions,
//! and the value a string literal builds. The escape reader and writer have unit tests of their own in `escape.rs`; these drive
//! them through `parse`, `format` and `result_type`, as a program does.

use redextape_core::parser::parse;
use redextape_core::ty::Ty;
use redextape_core::typeck::result_type;
use redextape_core::value::Value;
use redextape_core::{format, run};

/// The messages `parse` reports for `src`, which must not produce a program a backend could run.
fn refused(src: &str) -> Vec<String> {
    let (program, ds) = parse(src);
    assert!(!ds.is_empty(), "{src:?} should be refused");
    assert!(program.is_none(), "{src:?} should produce no program");
    ds.into_iter().map(|d| d.message).collect()
}

/// Every refusal is one diagnostic, the lexer's: the token is still emitted, so the parser does not
/// add a second error for a literal it could not read.
#[test]
fn each_bad_literal_is_one_diagnostic_naming_its_fault() {
    let cases: &[(&str, &str)] = &[
        ("''", "empty character literal"),
        ("'ab'", "a character literal holds one character; use `\"…\"` for a string"),
        ("\"\\q\"", "unknown character escape `\\q`"),
        ("\"\\\u{202e}\"", "unknown character escape: `\\` before U+202E"),
        ("\"\\\u{301}\"", "unknown character escape `\\\u{301}`"),
        ("'\\u21'", "a `\\u` escape must be written `\\u{…}`"),
        ("\"\\u{21\"", "unterminated unicode escape: expected `}`"),
        ("\"\\u{g1}\"", "a unicode escape holds hex digits only"),
        ("'\\u{}'", "a unicode escape needs at least one hex digit"),
        ("'\\u{1234567}'", "a unicode escape holds at most 6 hex digits"),
        ("'\\u{110000}'", "unicode escape `\\u{110000}` is past U+10FFFF"),
        ("\"\\u{d800}\"", "unicode escape `\\u{d800}` is a surrogate (U+D800 to U+DFFF), not a character"),
        ("'a", "unterminated character literal"),
        ("\"ab", "unterminated string literal"),
    ];
    for &(src, message) in cases {
        assert_eq!(refused(src), [message], "{src:?}");
    }
}

/// A raw newline or carriage return ends the literal as unterminated, so an unclosed quote stops at its
/// own line and the next line lexes as code: one diagnostic, not a cascade through the file.
#[test]
fn a_raw_newline_ends_an_unclosed_literal_at_its_line() {
    // The `;` on the next line closes the `let`, which it could not if the literal had swallowed it.
    assert_eq!(refused("let s = \"ab\n; s"), ["unterminated string literal"]);
    assert_eq!(refused("let c = 'a\r\n; c"), ["unterminated character literal"]);
    // A backslash before the newline is still the end of the literal, not a continuation.
    assert_eq!(refused("let s = \"ab\\\n; s"), ["unterminated string literal"]);
}

/// `fmt` prints every literal through the one escape writer, so it canonicalises: a `\u{…}` of a
/// character that shows becomes the character, a control becomes its name or a lowercase `\u{…}`, and
/// either quote is escaped only inside its own literal. A character written raw that hides or reorders
/// text (a bidi control, a zero-width or other format character, a line separator) becomes a `\u{…}`, so
/// the file cannot hide it; a combining mark, a non-breaking space, a private-use and an unassigned code
/// point stay as written, so a script such as Devanagari reads as itself. Formatting the output again
/// changes nothing.
#[test]
fn fmt_canonicalises_literals_and_is_idempotent() {
    let cases: &[(&str, &str)] = &[
        ("\"\\u{e9}\"", "\"é\"\n"),
        ("'\\u{41}'", "'A'\n"),
        ("\"\\u{9}\\u{a}\\u{1b}\\u{7F}\"", "\"\\t\\n\\u{1b}\\u{7f}\"\n"),
        ("'\\\"'", "'\"'\n"),
        ("\"\\'\"", "\"'\"\n"),
        ("'\\''", "'\\''\n"),
        ("[ 'a' ,\"b\\\\\" ]", "['a', \"b\\\\\"]\n"),
        ("\"\"", "\"\"\n"),
        ("\"a\u{202e}b\u{200b}\u{feff}\u{2028}\"", "\"a\\u{202e}b\\u{200b}\\u{feff}\\u{2028}\"\n"),
        ("\"नमस्ते\"", "\"नमस्ते\"\n"),
        ("\"e\u{301}\"", "\"e\u{301}\"\n"),
        ("\"\\u{301}\"", "\"\u{301}\"\n"),
        ("'\u{301}'", "'\u{301}'\n"),
        ("\"\u{a0}\u{e000}\u{378}\"", "\"\u{a0}\u{e000}\u{378}\"\n"),
    ];
    for &(src, want) in cases {
        let once = format(src).unwrap_or_else(|ds| panic!("{src:?}: {ds:?}"));
        assert_eq!(once, want, "{src:?}");
        assert_eq!(format(&once).as_deref(), Ok(want), "{src:?}: formatting twice must change nothing");
    }
}

/// `fmt` writes each bidi control and the zero-width space as a `\u{…}`, in a string or a character
/// literal, so a formatted file cannot hold one that reorders or hides the text after it.
#[test]
fn fmt_escapes_each_bidi_control_and_the_zero_width_space() {
    let codes = [0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068, 0x2069, 0x200e, 0x200f, 0x61c, 0x200b];
    for code in codes {
        let c = char::from_u32(code).unwrap();
        for (src, want) in [
            (format!("\"a{c}b\""), format!("\"a\\u{{{code:x}}}b\"\n")),
            (format!("'{c}'"), format!("'\\u{{{code:x}}}'\n")),
        ] {
            assert_eq!(format(&src).as_deref(), Ok(want.as_str()), "U+{code:04X}");
        }
    }
}

/// A literal the lexer refused stops `fmt`, as any diagnostic does: there is no text to print it back as.
#[test]
fn fmt_refuses_a_bad_literal() {
    for src in ["''", "\"\\q\"", "'\\u{d800}'", "\"ab"] {
        assert!(format(src).is_err(), "{src:?}");
    }
}

fn type_of(src: &str) -> Result<Ty, Vec<String>> {
    let (program, ds) = parse(src);
    assert!(ds.is_empty(), "{src:?}: {ds:?}");
    result_type(&program.unwrap()).map_err(|ds| ds.into_iter().map(|d| d.message).collect())
}

/// `Char` and `String` are types of their own: a character meets a character, a list of them is a
/// `List<Char>`, the conversions take and give exactly their types, and UFCS reaches each.
#[test]
fn literals_and_conversions_have_their_types() {
    let list = |t| Ty::List(Box::new(t));
    let cases = [
        ("'a'", Ty::Char),
        ("\"hi\"", Ty::String),
        ("['a', 'b']", list(Ty::Char)),
        ("[\"a\", \"\"]", list(Ty::String)),
        ("\"x\".chars()", list(Ty::Char)),
        ("chars(\"x\")", list(Ty::Char)),
        ("['x'].string()", Ty::String),
        ("code('a') + 1", Ty::Nat),
        ("97.char()", Ty::Char),
        ("if true { 'a' } else { 'b' }", Ty::Char),
        ("let s = \"\"; if is_empty(chars(s)) { s } else { \"x\" }", Ty::String),
        ("fn code(c) { 7 } code('a')", Ty::Nat),
    ];
    for (src, want) in cases {
        assert_eq!(type_of(src), Ok(want), "{src:?}");
    }
}

/// None of these is a `Nat`, a list or the other type, so each is a type error rather than a value.
#[test]
fn a_char_or_string_is_not_a_number_a_list_or_the_other() {
    for src in [
        "'a' + 1",
        "\"a\" == 'a'",
        "\"a\" < 'a'",
        "'a' + 'b'",
        "['a', \"b\"]",
        "['a', 1]",
        "head(\"ab\")",
        "chars('a')",
        "string([1])",
        "code(97)",
        "char('a')",
        "if true { 'a' } else { \"a\" }",
    ] {
        assert!(type_of(src).is_err(), "{src:?} should not typecheck: {:?}", type_of(src));
    }
}

/// A string is the list of its characters in the order they are written. Every backend runs the one
/// desugared cons chain, so the oracles, which compare the backends with each other, cannot see an order
/// the desugar got wrong; the reference's value can.
#[test]
fn a_string_is_the_list_of_its_characters_in_order() {
    assert_eq!(run("\"ab\"").ok(), Some(Value::list_of_nats(&[97, 98])));
    assert_eq!(run("\"\"").ok(), Some(Value::Nil));
    assert_eq!(run("\"h\\u{e9}!\".chars()").ok(), Some(Value::list_of_nats(&[104, 0xe9, 33])));
}
