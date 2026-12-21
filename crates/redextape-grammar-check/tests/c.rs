#![cfg_attr(test, allow(clippy::pedantic))]

//! The rxC grammar held to `analysis::classify(Language::C, _)` and to the C front end's parser.
//!
//! The capture, corpus and differential checks `tests/{captures,corpus,differential}.rs` run for the
//! mini-language, run here for C, plus two this grammar needs and the mini-language's does not: every
//! `web/src/examples` `.rxc` file, and every input the `tree-sitter test` corpus pins a tree for.

use redextape_core::analysis::TokenClass;
use redextape_core::language::{Language, ParseFor};
use redextape_grammar_check::c::{CORPUS, TREE_SITTER_CORPUS, compare, compare_with};
use redextape_grammar_check::{C, corpus_file_cases};

#[test]
fn nul_inside_a_comment_is_captured() {
    for comment in ["/* plain */", "/*\0*\0*/", "//\0\n"] {
        let src = format!("{comment}nat main() {{ return 1; }}");
        assert!(Language::C.parse(&src, ParseFor::Run).1.is_empty(), "{src:?}");
        compare(&src).unwrap_or_else(|why| panic!("{src:?}: {why}"));
    }
}

#[test]
fn reserved_words_are_not_names_but_longer_words_are() {
    let mut accepted = Vec::new();
    for word in [
        "if", "else", "while", "for", "return", "break", "continue", "true", "false", "nat", "bool", "list", "void",
        "auto", "case", "char", "const", "default", "do", "double", "enum", "extern", "float", "goto", "inline", "int",
        "long", "register", "restrict", "short", "signed", "sizeof", "static", "struct", "switch", "typedef", "union",
        "unsigned", "volatile",
    ] {
        let src = format!("nat main() {{ nat {word} = 1; return 1; }}");
        let (_, diagnostics) = Language::C.parse(&src, ParseFor::Run);
        assert!(!diagnostics.is_empty(), "the front end accepts {word:?}");
        let tree = C.parse(&src).expect("the grammar must return a tree");
        if C.error_nodes(&tree).is_empty() {
            accepted.push(word);
        }
        let src = format!("nat main() {{ nat {word}_1 = 1; return {word}_1; }}");
        assert!(Language::C.parse(&src, ParseFor::Run).1.is_empty(), "{src}");
        compare(&src).unwrap_or_else(|why| panic!("{src}: {why}"));
    }
    assert!(accepted.is_empty(), "grammar accepted reserved words as names: {accepted:?}");
}

#[test]
fn unsupported_keywords_only_recover_between_top_level_items() {
    let src = "nat f() { return 1; }\nvoid\nstruct s { nat x; };\nshort\nenum e { A };\nnat main() { return f(); }";
    assert!(!Language::C.parse(src, ParseFor::Run).1.is_empty());
    let tree = C.parse(src).expect("the grammar must return a tree");
    assert!(C.error_nodes(&tree).is_empty(), "{}", tree.root_node().to_sexp());
    let mut cursor = tree.walk();
    let kinds: Vec<_> = tree.root_node().named_children(&mut cursor).map(|node| node.kind()).collect();
    assert_eq!(
        kinds,
        [
            "function_definition",
            "unsupported_keyword",
            "struct_declaration",
            "unsupported_keyword",
            "enum_declaration",
            "function_definition",
        ]
    );
    compare(src).unwrap_or_else(|why| panic!("{src}: {why}"));

    for src in ["voided", "short f() { return 1; }", "nat main() { return short; }", "nat main() { return f(short); }"]
    {
        assert!(!Language::C.parse(src, ParseFor::Run).1.is_empty(), "{src}");
        let tree = C.parse(src).expect("the grammar must return a tree");
        assert!(!C.error_nodes(&tree).is_empty(), "grammar accepted {src}");
    }
}

#[test]
fn struct_and_switch_keywords_are_not_top_level_recovery_items() {
    for keyword in ["struct", "enum", "switch", "case", "default"] {
        let src = format!("{keyword}\nnat main() {{ return 1; }}");
        let tree = C.parse(&src).expect("the grammar must return a tree");
        assert!(!C.error_nodes(&tree).is_empty(), "grammar accepted bare {keyword}");
    }
}

#[test]
fn the_capture_map_is_total_over_the_queries() {
    if let Err(why) = C.capture_map_is_total() {
        panic!("{why}");
    }
}

#[test]
fn the_capture_map_has_no_duplicate_keys() {
    if let Err(why) = C.capture_map_has_no_duplicate_keys() {
        panic!("{why}");
    }
}

#[test]
fn every_map_row_is_used_by_a_query() {
    if let Err(why) = C.every_capture_row_is_used() {
        panic!("{why}");
    }
}

#[test]
fn the_shipped_queries_never_disagree() {
    if let Err(why) = C.shipped_queries_never_disagree(CORPUS) {
        panic!("{why}");
    }
}

/// As the mini-language's: the collapse in `captures` is sound only because overlapping captures
/// agree, so the check that they do must be seen to fire. `@variable` is `Ident` and `@operator` is
/// `Operator`, so this captures every name as two classes at one range.
#[test]
fn a_conflicting_query_is_rejected() {
    let conflicting = "(identifier) @variable\n(identifier) @operator\n";
    let err = C
        .captures_with(conflicting, "nat main() { return 1; }")
        .expect_err("two captures projecting to different classes must not be collapsed silently");
    assert!(err.contains("disagree"), "the message must say what happened, got: {err}");
}

#[test]
fn every_c_query_pattern_fires_over_the_corpus() {
    if let Err(why) = C.every_query_pattern_fires(CORPUS) {
        panic!("{why}");
    }
}

#[test]
fn every_corpus_program_parses_without_error_nodes() {
    if let Err(why) = C.every_corpus_program_parses_without_error_nodes(CORPUS) {
        panic!("{why}");
    }
}

/// `CORPUS` holds only what the language has, so the grammar's few widenings cannot stand in for it.
#[test]
fn every_corpus_program_parses_under_the_c_front_end() {
    for (name, src) in CORPUS {
        let (program, diagnostics) = Language::C.parse(src, ParseFor::Run);
        assert!(diagnostics.is_empty(), "`{name}`: the C front end refuses it: {diagnostics:?}");
        assert!(program.is_some(), "`{name}`: the C front end returned no program");
    }
}

#[test]
fn the_grammar_agrees_with_the_c_classifier_on_every_corpus_program() {
    for (name, src) in CORPUS {
        if let Err(why) = compare(src) {
            panic!("`{name}` diverges:\n{why}");
        }
    }
}

/// Every input `tree-sitter test` pins a tree for is a C program the front end parses, and the
/// grammar's spans over it are the classifier's. A corpus case only the grammar accepts would pin a
/// shape the language does not have.
#[test]
fn every_tree_sitter_corpus_input_is_a_c_program_the_grammar_classifies_as_the_front_end_does() {
    let mut cases = 0;
    for file in TREE_SITTER_CORPUS {
        for (name, src) in corpus_file_cases(file) {
            cases += 1;
            let (program, diagnostics) = Language::C.parse(&src, ParseFor::Run);
            assert!(
                diagnostics.is_empty() && program.is_some(),
                "`{name}`: the C front end refuses it: {diagnostics:?}"
            );
            if let Err(why) = compare(&src) {
                panic!("`{name}` diverges:\n{why}");
            }
        }
    }
    assert_eq!(cases, 39, "the corpus files changed size; update this count with them");
}

/// The ERROR-node guard: `$` is not C, so the grammar produces an `ERROR` node and the comparison
/// returns before its per-index and length checks run.
#[test]
fn the_comparison_can_fail() {
    let err = compare("nat main() { return $; }").expect_err("the comparison must reject un-lexable input");
    assert!(err.contains("ERROR/MISSING nodes"), "expected the ERROR-node guard's message, got: {err}");
}

/// The length branch, with the authority side longer: the query captures only the leading `nat`, which
/// both sides agree is a `Keyword`, so the first difference is the classifier's next span.
#[test]
fn compare_reports_the_extra_span_when_the_grammar_side_is_short() {
    let err = compare_with("\"nat\" @type.builtin\n", "nat main() { return 1; }")
        .expect_err("a query that captures one keyword must not agree with the classifier's full token list");
    assert!(err.contains("the authority produced"), "expected the authority to be the longer side, got: {err}");
    assert!(err.contains("\"main\""), "expected the message to name the extra span's text, got: {err}");
}

/// The per-index loop: the query captures every token of the program, but `main` as `@keyword`.
#[test]
fn compare_reports_a_class_disagreement_at_a_shared_index() {
    let query = concat!(
        "\"nat\" @type.builtin\n",
        "(identifier) @keyword\n",
        "[\"(\" \")\" \"{\" \"}\"] @punctuation.bracket\n",
        "\"return\" @keyword\n",
        "(number) @number\n",
        "\";\" @punctuation.delimiter\n",
    );
    let err = compare_with(query, "nat main() { return 1; }")
        .expect_err("the classifier says `main` is Ident, the query says Keyword — they must not agree");
    assert!(err.contains("at index 1"), "expected the disagreement to land at index 1, got: {err}");
    assert!(err.contains("Ident") && err.contains("Keyword"), "expected both classes in the message, got: {err}");
}

/// What `captures` returns for one program, text and class together: the type words are `Keyword`, a
/// list type's angles and a nested `>>` are two `Operator`s each, and a list's braces are brackets.
#[test]
fn captures_pin_text_and_class_for_one_program() {
    let src = "bool f(list<list<nat>> xs) { return !true; } // hi";
    let got = C.captures(src).expect("the shipped query must run");
    let pairs: Vec<(&str, TokenClass)> = got.iter().map(|(s, c)| (&src[s.start..s.end], *c)).collect();
    use TokenClass::*;
    assert_eq!(
        pairs,
        vec![
            ("bool", Keyword),
            ("f", Ident),
            ("(", Punct),
            ("list", Keyword),
            ("<", Operator),
            ("list", Keyword),
            ("<", Operator),
            ("nat", Keyword),
            (">", Operator),
            (">", Operator),
            ("xs", Ident),
            (")", Punct),
            ("{", Punct),
            ("return", Keyword),
            ("!", Operator),
            ("true", Bool),
            (";", Punct),
            ("}", Punct),
            ("// hi", Comment),
        ]
    );
}

/// Every `.rxc` example the web app ships, chosen by `Language::from_extension` rather than by a list
/// here, so a new example is compared without anyone remembering to add it.
#[test]
fn the_grammar_agrees_with_the_c_classifier_on_every_web_example() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples");
    let mut stems = Vec::new();
    for entry in std::fs::read_dir(dir).expect("web/src/examples must be readable") {
        let path = entry.expect("a directory entry").path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else { continue };
        if Language::from_extension(ext) != Some(Language::C) {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("an example must be UTF-8");
        if let Err(why) = compare(&src) {
            panic!("{} diverges:\n{why}", path.display());
        }
        stems.push(path.file_stem().and_then(|s| s.to_str()).expect("a UTF-8 stem").to_string());
    }
    for stem in ["fact", "sum-to", "countdown", "map-fold", "is-even"] {
        assert!(stems.iter().any(|s| s == stem), "no `{stem}.rxc` was compared; compared: {stems:?}");
    }
}

/// The grammar's `extras` accept exactly the whitespace the C lexer does: SPACE, TAB, LF, FF and CR,
/// and not VT or NBSP.
///
/// **THIS CANNOT BE A DIFFERENTIAL TEST**, for the mini-language's reason: the classifier skips a byte
/// the lexer refuses and emits no span for it, so the spans agree whether or not the grammar accepts
/// it. The parser is what refuses, so the lexer's answer is pinned through it first, and only then is
/// the tree checked against it.
#[test]
fn the_grammar_and_the_lexer_agree_on_every_whitespace_candidate() {
    for (name, sep, lexer_accepts) in [
        ("SPACE", ' ', true),
        ("TAB", '\t', true),
        ("LF", '\n', true),
        ("FF", '\u{0c}', true),
        ("CR", '\r', true),
        ("VT", '\u{0b}', false),
        ("NBSP", '\u{a0}', false),
    ] {
        let src = format!("nat main() {{ return{sep}1; }}");
        let (_, diagnostics) = Language::C.parse(&src, ParseFor::Run);
        assert_eq!(
            diagnostics.is_empty(),
            lexer_accepts,
            "{name}: the LEXER moved, not the grammar — re-measure before editing grammar.js"
        );
        let tree = C.parse(&src).expect("the grammar must return a tree");
        assert_eq!(C.error_nodes(&tree).is_empty(), lexer_accepts, "{name}: the grammar and the lexer disagree");
    }
}
