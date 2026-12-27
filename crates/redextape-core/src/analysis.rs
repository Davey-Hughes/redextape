//! Token classification for every language in the project (§8, §9.4). One vocabulary spans all four,
//! so a renderer learns one enum rather than four.
//!
//! Core emits classes, never colours. No ANSI, no CSS, no theme — those belong to consumers (the CLI,
//! the web UI), which keeps this crate WASM-clean and matches the model/renderer split §9.1 locks in.
//!
//! Why the printers report spans instead of something re-lexing their output: only the source language
//! has a reusable lexer. λ's parser scans chars inline with no token type, and TM's and rxm's are
//! line-oriented and hand back a `Machine` and a `Program` — a shape, never a classified span. So
//! "re-lex the printed text" would still mean three new scanners recovering structure the printer
//! just discarded, each obliged to stay in step with its printer and nothing forcing them to agree.
//! That is the second-parallel-implementation failure this project's conventions treat as a defect
//! rather than a style choice.
//!
//! **Name resolution is not here.** It is in `binder` (`binder::nav_rxt`): this module classifies
//! tokens, and a scoping pass is a different concern with a different consumer. The LSP navigation
//! design's phrasing places it in this module.

use crate::core::NodeId;
use crate::language::Language;
use crate::lexer::lex;
use crate::sourcemap::SourceMap;
use crate::span::Span;
use crate::token::TokenKind;

/// What a span of printed or authored text IS. Shared variants first, then form-specific ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum TokenClass {
    Ident,
    Nat,
    Bool,
    Keyword,
    Operator,
    Punct,
    Comment,
    /// A λ binder: the `λ` and the name it binds.
    Binder,
    /// An rxm mnemonic (`add`, `jz`, `cons`).
    Mnemonic,
    /// An rxm register (`r0`, `a1`, `rr`).
    Register,
    /// An rxm label in EITHER position — a definition or a `jz`/`jmp`/`call` target — or a TM state
    /// name in DEFINING position, or a redextape loop's `'name` in either position. Rxm's printer
    /// collapses both label positions into this one class; TM keeps them apart, which is what
    /// `StateName` below is for.
    Label,
    /// A TM state name in REFERENCE position (a `start`/`goto` target). TM-only: rxm has no
    /// equivalent row, because rxm folds a label reference into `Label` above instead.
    StateName,
    /// A symbol on a TM tape, or a wildcard.
    TapeSymbol,
    /// A TM head move (`L`, `R`, `S`).
    Move,
    /// A character or string literal, the whole literal with its quotes and escapes: one span, as a
    /// `Nat` literal is one.
    Str,
}

/// Every `TokenClass` variant's name, in declaration order, so `names[c as usize] == name of c`.
///
/// Exported so the TypeScript copy can be checked rather than trusted. `web/src/types.ts` holds the
/// same list by hand; the residual risk its own doc names is a variant added here and not mirrored
/// there. `LinkIndex` ships classes as a `Uint8Array` of discriminants, so a REORDERING (not just an
/// addition) would silently mis-colour every span past the moved variant instead of producing an
/// unrecognised string.
///
/// The list is written out rather than derived from a macro because the enum is written out too;
/// a macro pairing the two would be a third thing to keep in step. The test below is what makes the
/// pairing mechanical: it asserts every variant's index against its discriminant and pins the count,
/// so an insertion or a transposition anywhere fails.
#[must_use]
pub fn token_class_names() -> &'static [&'static str] {
    &[
        "Ident",
        "Nat",
        "Bool",
        "Keyword",
        "Operator",
        "Punct",
        "Comment",
        "Binder",
        "Mnemonic",
        "Register",
        "Label",
        "StateName",
        "TapeSymbol",
        "Move",
        "Str",
    ]
}

impl TokenClass {
    /// Every variant in declaration order, so `ALL[c as usize] == c`: the inverse of `c as usize`, for a reader of a
    /// class that crossed a boundary as its index (`LinkIndex`'s classes, a λ frame's spans).
    pub const ALL: [TokenClass; 15] = [
        TokenClass::Ident,
        TokenClass::Nat,
        TokenClass::Bool,
        TokenClass::Keyword,
        TokenClass::Operator,
        TokenClass::Punct,
        TokenClass::Comment,
        TokenClass::Binder,
        TokenClass::Mnemonic,
        TokenClass::Register,
        TokenClass::Label,
        TokenClass::StateName,
        TokenClass::TapeSymbol,
        TokenClass::Move,
        TokenClass::Str,
    ];

    /// The class whose discriminant is `index`, or `None` past the last.
    #[must_use]
    pub fn from_index(index: usize) -> Option<TokenClass> {
        Self::ALL.get(index).copied()
    }
}

pub type Classified = Vec<(Span, TokenClass)>;

/// Append `text` to `out` and record the span it just occupied as `class`. The whole point of the
/// mapped printers: a span is produced BY the write that creates the text, so an offset cannot drift
/// from what was printed — there is no second pass to keep in step.
///
/// Sets the argument order every write-in-place helper follows: `(out, spans, ..payload)`. The two
/// sinks lead, always in that order, so a reader never has to check which end of a call the buffer is
/// at — and so the payload, the part that actually varies between helpers, is the part that varies in
/// the call.
pub(crate) fn push_span(out: &mut String, spans: &mut Classified, text: &str, class: TokenClass) {
    let start = out.len();
    out.push_str(text);
    spans.push((Span::new(start, out.len()), class));
}

/// A classified span plus the Core node it came from, when one is known. `None` covers machine
/// scaffolding and `defunc`-minted constructs, which have no source construct to point at — the same
/// asymmetry `tm::attribute`'s `StepBucket` already models. It is NOT a gap to be filled: the map says
/// nothing where the lowering said nothing, and a nearest-enclosing-node fallback is the caller's UI
/// heuristic to compute at its own call site, where it reads as one.
pub type Attributed = Vec<(Span, TokenClass, Option<NodeId>)>;

/// Cross printed TM spans with the source map: a span NAMING a state is attributed to whichever Core
/// node produced that state. This is what lets one construct light up in source, λ and TM at once.
///
/// Only `Label` (a state definition) and `StateName` (a `start`/`goto` target) can carry an origin. A
/// mnemonic, tape symbol or move is not a state reference even when its text happens to be spelled
/// like one, so it is left unattributed rather than looked up.
///
/// Takes no `Machine`, and that is the whole of the guarantee. `SourceMap` records the association
/// between its `StateId`s and the names the text uses itself, at build time, against the very machine
/// it was built from (`SourceMap::tm_owner`), so there is no second object to pass and no wrong one
/// to pass. A map indexed through a machine lowered at another encoding would attribute state-naming
/// spans to the wrong construct, with no error and no empty result.
///
/// Takes `text` because a `Span` carries offsets, not the bytes at those offsets — resolving a state
/// name means slicing the string the spans were produced against. Total: an out-of-range span or an
/// unknown name yields `None`, never a panic, and the span sequence is returned unchanged in order.
#[must_use]
pub fn attribute_tm_spans(text: &str, map: &SourceMap, spans: &Classified) -> Attributed {
    spans
        .iter()
        .map(|(span, class)| {
            let node = matches!(class, TokenClass::Label | TokenClass::StateName)
                .then(|| text.get(span.start..span.end).and_then(|name| map.tm_owner(name)))
                .flatten();
            (*span, *class, node)
        })
        .collect()
}

/// Classify mini-language source. Reuses the existing lexer — no second scanner. Diagnostics are
/// discarded here on purpose: highlighting a file with errors is exactly when it matters most, so
/// whatever tokens the lexer recovered are classified and the errors are surfaced through `analyze`.
#[must_use]
pub fn classify_source(src: &str) -> Classified {
    classify(Language::Redextape, src)
}

/// `classify_source` for `src` written in `language`, using that front-end's lexer.
#[must_use]
pub fn classify(language: Language, src: &str) -> Classified {
    match language {
        Language::Redextape => classify_rxt(src),
        Language::C => crate::frontend::c::classify(src),
        Language::Ml => classify_ml(src),
    }
}

/// `classify_rxt` with the rxML front-end's own lexer, comments included.
fn classify_ml(src: &str) -> Classified {
    use crate::frontend::ml::lexer::{self, Keyword, TokenKind as Ml};
    let (tokens, comments, _diagnostics) = lexer::lex(src);
    let class = |kind: Ml| match kind {
        Ml::Nat(_) => TokenClass::Nat,
        Ml::Char(_) | Ml::Str => TokenClass::Str,
        Ml::Ident | Ml::Ctor | Ml::TyVar | Ml::Underscore => TokenClass::Ident,
        Ml::Keyword(Keyword::True | Keyword::False) => TokenClass::Bool,
        Ml::Keyword(_) | Ml::Unsupported => TokenClass::Keyword,
        Ml::Plus
        | Ml::Minus
        | Ml::Star
        | Ml::Slash
        | Ml::Caret
        | Ml::Eq
        | Ml::Ne
        | Ml::Lt
        | Ml::Gt
        | Ml::Le
        | Ml::Ge
        | Ml::AndAnd
        | Ml::OrOr
        | Ml::PipeGt
        | Ml::AtAt
        | Ml::ColonColon => TokenClass::Operator,
        Ml::LParen
        | Ml::RParen
        | Ml::LBracket
        | Ml::RBracket
        | Ml::LBrace
        | Ml::RBrace
        | Ml::Semi
        | Ml::SemiSemi
        | Ml::Comma
        | Ml::Colon
        | Ml::Arrow
        | Ml::Bar
        | Ml::Dot
        | Ml::Eof => TokenClass::Punct,
    };
    let mut out: Classified = tokens.iter().filter(|t| t.kind != Ml::Eof).map(|t| (t.span, class(t.kind))).collect();
    out.extend(comments.iter().map(|span| (*span, TokenClass::Comment)));
    out.sort_by_key(|(s, _)| s.start);
    out
}

fn classify_rxt(src: &str) -> Classified {
    let (tokens, comments, _diagnostics) = lex(src);
    let mut out: Classified =
        tokens.iter().filter(|t| t.kind != TokenKind::Eof).map(|t| (t.span, class_of(t.kind))).collect();
    // A MERGE, NOT A RECONCILIATION. A comment can never overlap a token — the lexer consumes it whole
    // before emitting anything else — so ordering the union by start offset is the entire operation.
    out.extend(comments.iter().map(|c| (c.span, TokenClass::Comment)));
    out.sort_by_key(|(s, _)| s.start);
    out
}

fn class_of(k: TokenKind) -> TokenClass {
    match k {
        TokenKind::Nat(_) => TokenClass::Nat,
        TokenKind::Ident => TokenClass::Ident,
        TokenKind::True | TokenKind::False => TokenClass::Bool,
        TokenKind::Fn
        | TokenKind::Let
        | TokenKind::Mut
        | TokenKind::If
        | TokenKind::Else
        | TokenKind::While
        | TokenKind::Loop
        | TokenKind::For
        | TokenKind::In
        | TokenKind::Break
        | TokenKind::Continue
        | TokenKind::Return
        | TokenKind::Match
        | TokenKind::Panic
        | TokenKind::Assert
        | TokenKind::Enum
        | TokenKind::Struct
        | TokenKind::Type => TokenClass::Keyword,
        TokenKind::Plus
        | TokenKind::Minus
        | TokenKind::Star
        | TokenKind::Eq
        | TokenKind::Ne
        | TokenKind::Lt
        | TokenKind::Le
        | TokenKind::Gt
        | TokenKind::Ge
        | TokenKind::Assign
        | TokenKind::AndAnd
        | TokenKind::OrOr
        | TokenKind::Bang
        | TokenKind::DotDot
        | TokenKind::Slash
        | TokenKind::Percent
        | TokenKind::DotDotEq
        | TokenKind::PlusAssign
        | TokenKind::MinusAssign
        | TokenKind::StarAssign
        | TokenKind::SlashAssign
        | TokenKind::PercentAssign
        | TokenKind::Question => TokenClass::Operator,
        TokenKind::LParen
        | TokenKind::RParen
        | TokenKind::LBrace
        | TokenKind::RBrace
        | TokenKind::LBracket
        | TokenKind::RBracket
        | TokenKind::Comma
        | TokenKind::Semi
        | TokenKind::Pipe
        | TokenKind::Dot
        | TokenKind::Colon
        | TokenKind::Arrow
        | TokenKind::FatArrow
        | TokenKind::At
        | TokenKind::ColonColon => TokenClass::Punct,
        TokenKind::Char(_) | TokenKind::Str => TokenClass::Str,
        TokenKind::Label => TokenClass::Label,
        // Kept apart from the real-punctuation arm above rather than merged into it, even though both
        // produce `Punct` today: `Eof` is a synthetic end-of-scan marker with no source character
        // behind it (and `classify_source` already filters it out before classifying), not a
        // punctuation glyph — the two are different "not real content" cases that happen to share a
        // rendering class now but are not the same case.
        #[allow(clippy::match_same_arms)]
        TokenKind::Eof => TokenClass::Punct,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_label_is_a_label_and_a_character_is_not() {
        let src = "'a: loop { break 'a 'a' }";
        let got: Vec<_> = classify_source(src).into_iter().map(|(s, c)| (&src[s.start..s.end], c)).collect();
        assert_eq!(
            [got[0], got[4], got[5], got[6]],
            [
                ("'a", TokenClass::Label),
                ("break", TokenClass::Keyword),
                ("'a", TokenClass::Label),
                ("'a'", TokenClass::Str)
            ]
        );
    }

    #[test]
    fn classify_reads_ml_with_its_own_lexer_and_keeps_its_comments() {
        let src = "let rec f x = x :: [] (* c *)";
        let got: Vec<_> = classify(Language::Ml, src).into_iter().map(|(s, c)| (&src[s.start..s.end], c)).collect();
        assert_eq!(
            got,
            [
                ("let", TokenClass::Keyword),
                ("rec", TokenClass::Keyword),
                ("f", TokenClass::Ident),
                ("x", TokenClass::Ident),
                ("=", TokenClass::Operator),
                ("x", TokenClass::Ident),
                ("::", TokenClass::Operator),
                ("[", TokenClass::Punct),
                ("]", TokenClass::Punct),
                ("(* c *)", TokenClass::Comment),
            ]
        );
    }

    /// The rxC front-end's struct, enum and `switch` words are keywords, `.` and `:` are punctuation and a
    /// label's number is a number.
    #[test]
    fn classify_reads_c_struct_enum_and_switch_words_as_keywords() {
        let src = "enum e { A = 3 }; struct s { nat x; }; nat f(struct s p) { switch (p.x) { case 1: default: } }";
        let got: Vec<_> = classify(Language::C, src)
            .into_iter()
            .filter(|(s, _)| {
                ["enum", "struct", "switch", "case", "default", ".", ":", "3", "1", "x", "A"]
                    .contains(&&src[s.start..s.end])
            })
            .map(|(s, c)| (&src[s.start..s.end], c))
            .collect();
        assert_eq!(
            got,
            [
                ("enum", TokenClass::Keyword),
                ("A", TokenClass::Ident),
                ("3", TokenClass::Nat),
                ("struct", TokenClass::Keyword),
                ("x", TokenClass::Ident),
                ("struct", TokenClass::Keyword),
                ("switch", TokenClass::Keyword),
                (".", TokenClass::Punct),
                ("x", TokenClass::Ident),
                ("case", TokenClass::Keyword),
                ("1", TokenClass::Nat),
                (":", TokenClass::Punct),
                ("default", TokenClass::Keyword),
                (":", TokenClass::Punct),
            ]
        );
    }

    #[test]
    fn classify_source_labels_keywords_names_and_literals() {
        let src = "let mut x = 1 + y;";
        let got = classify_source(src);
        let slice = |s: Span| &src[s.start..s.end];
        let pairs: Vec<(&str, TokenClass)> = got.iter().map(|(s, c)| (slice(*s), *c)).collect();
        assert_eq!(
            pairs,
            vec![
                ("let", TokenClass::Keyword),
                ("mut", TokenClass::Keyword),
                ("x", TokenClass::Ident),
                ("=", TokenClass::Operator),
                ("1", TokenClass::Nat),
                ("+", TokenClass::Operator),
                ("y", TokenClass::Ident),
                (";", TokenClass::Punct),
            ]
        );
    }

    #[test]
    fn classify_source_omits_eof_and_stays_in_bounds() {
        let src = "1 + 2";
        for (span, _) in classify_source(src) {
            assert!(span.start <= span.end && span.end <= src.len(), "span out of bounds: {span:?}");
            assert!(span.start < span.end, "no zero-width spans: {span:?}");
        }
    }

    #[test]
    fn classify_source_is_total_on_malformed_input() {
        // Lexing a program with an illegal character must not panic, AND a file with a parse error
        // still has tokens to highlight -- highlighting a file with errors is exactly when it matters
        // most (see `classify_source`'s own doc).
        let malformed = classify_source("let x = $$$;");
        assert!(!malformed.is_empty(), "a parse error still leaves tokens to classify and highlight");
        assert!(classify_source("").is_empty(), "an empty file has no tokens and no spans");
    }

    #[test]
    fn classify_source_emits_comment_spans_in_offset_order() {
        let src = "1 + // why\n2 // and again";
        let got = classify_source(src);
        let slice = |s: Span| &src[s.start..s.end];
        let pairs: Vec<(&str, TokenClass)> = got.iter().map(|(s, c)| (slice(*s), *c)).collect();
        assert_eq!(
            pairs,
            vec![
                ("1", TokenClass::Nat),
                ("+", TokenClass::Operator),
                ("// why", TokenClass::Comment),
                ("2", TokenClass::Nat),
                ("// and again", TokenClass::Comment),
            ]
        );
    }

    #[test]
    fn classified_spans_are_sorted_and_do_not_overlap() {
        let src = "// lead\nlet x = 1; // trail\nx";
        let got = classify_source(src);
        // BOTH COMMENTS MUST BE PRESENT, and this assertion is what makes the ordering check below
        // mean something. The tokens alone are already sorted and non-overlapping, so without this a
        // regression that dropped every comment span would leave the ordering assertion green.
        assert_eq!(
            got.iter().filter(|(_, c)| *c == TokenClass::Comment).count(),
            2,
            "both comments must reach the output: {got:?}"
        );
        assert!(
            got.windows(2).all(|w| w[0].0.end <= w[1].0.start),
            "a consumer indexes these in order; overlapping spans would double-colour bytes"
        );
    }

    /// A literal is one `Str` span, quotes and escapes and all, as a `Nat` literal is one span: the grammar
    /// captures each as one node, and the two must meet span for span.
    #[test]
    fn classify_source_gives_each_literal_one_str_span() {
        let src = "f('a', \"h\\n\u{e9}\", '\\'')";
        let got = classify_source(src);
        let strs: Vec<&str> =
            got.iter().filter(|(_, c)| *c == TokenClass::Str).map(|(s, _)| &src[s.start..s.end]).collect();
        assert_eq!(strs, ["'a'", "\"h\\n\u{e9}\"", "'\\''"]);
    }

    #[test]
    fn token_class_names_is_indexed_by_discriminant() {
        // EVERY VARIANT, AND THE INDEX IS THE DISCRIMINANT. `LinkIndex` ships span classes across the
        // wasm boundary as a `Uint8Array` of these indices, so a name at the wrong index mis-colours
        // silently rather than producing an unrecognised string.
        //
        // EVERY VARIANT IS NAMED, NOT THREE SPOT-CHECKS. Anchoring only the ends and the middle misses
        // a TRANSPOSITION: swapping two variants between the anchors moves neither anchor's
        // discriminant nor the count. And comparing `names` against a bare array literal would be
        // worse — it pins one literal against another and never evaluates a discriminant at all, so an
        // enum reordered without touching the literal would still pass. Writing `c as usize` beside
        // each spelling is what makes this test about the enum.
        let names = token_class_names();
        let expected = [
            (TokenClass::Ident, "Ident"),
            (TokenClass::Nat, "Nat"),
            (TokenClass::Bool, "Bool"),
            (TokenClass::Keyword, "Keyword"),
            (TokenClass::Operator, "Operator"),
            (TokenClass::Punct, "Punct"),
            (TokenClass::Comment, "Comment"),
            (TokenClass::Binder, "Binder"),
            (TokenClass::Mnemonic, "Mnemonic"),
            (TokenClass::Register, "Register"),
            (TokenClass::Label, "Label"),
            (TokenClass::StateName, "StateName"),
            (TokenClass::TapeSymbol, "TapeSymbol"),
            (TokenClass::Move, "Move"),
            (TokenClass::Str, "Str"),
        ];
        assert_eq!(names.len(), expected.len(), "a variant was added or removed without updating either list");
        for (class, spelling) in expected {
            assert_eq!(names[class as usize], spelling, "{spelling} is not at its own discriminant");
            // AND BACK: the index a class crosses a boundary as reads as that class again.
            assert_eq!(TokenClass::from_index(class as usize), Some(class), "{spelling} does not read back");
        }
        assert_eq!(TokenClass::ALL.len(), expected.len(), "`ALL` is missing a variant or has one twice");
        assert_eq!(TokenClass::from_index(expected.len()), None, "an index past the last variant is no class");
    }

    #[test]
    fn the_boolean_operators_are_operators() {
        let src = "!a && b || c";
        let got = classify_source(src);
        let ops: Vec<&str> =
            got.iter().filter(|(_, c)| *c == TokenClass::Operator).map(|(s, _)| &src[s.start..s.end]).collect();
        assert_eq!(ops, vec!["!", "&&", "||"]);
    }
}
