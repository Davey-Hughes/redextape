#![cfg_attr(test, allow(clippy::pedantic))]

//! The rxML grammar held to `analysis::classify(Language::Ml, _)` and to the ML front end's parser.
//!
//! The capture, corpus and differential checks `tests/{captures,corpus,differential}.rs` run for the
//! mini-language, run here for ML, plus two this grammar needs and the mini-language's does not: every
//! `web/src/examples` `.rxml` file, and every input the `tree-sitter test` corpus pins a tree for.

use redextape_core::analysis::TokenClass;
use redextape_core::language::{Language, ParseFor};
use redextape_grammar_check::ml::{CORPUS, TREE_SITTER_CORPUS, compare, compare_with};
use redextape_grammar_check::{ML, corpus_file_cases};

/// The one `tree-sitter test` case the ML front end refuses. A comment reaches its first `*)` in the
/// grammar, which has no scanner to count nesting, while the ML lexer refuses a `(*` inside a comment;
/// the corpus pins the grammar's reading so an editor's colouring of it is at least stable.
const NESTED_OPENER_CASE: &str = "a comment is one token up to the first closer";

#[test]
fn type_words_are_whole_identifiers() {
    for ty in ["nat list", "bool list list", "(nat)list", "nat(* comment *)list", "_ list"] {
        let src = format!("let f (x : {ty}) = x let main = 1");
        assert!(Language::Ml.parse(&src, ParseFor::Run).1.is_empty(), "{src}");
        compare(&src).unwrap_or_else(|why| panic!("{src}: {why}"));
    }
    let src = "let nat = 1 let bool = nat let list = bool let natlist = list let main = natlist";
    assert!(Language::Ml.parse(src, ParseFor::Run).1.is_empty(), "{src}");
    compare(src).unwrap_or_else(|why| panic!("{src}: {why}"));

    // A longer word is a declared type's name to the grammar, which cannot know the program declares
    // none: the front end refuses it as unbound, and the grammar reads it whole, never `nat` and `list`.
    for (ty, word) in
        [("natlist", "natlist"), ("boollist", "boollist"), ("nat listlist", "listlist"), ("_list", "_list")]
    {
        let src = format!("let f (x : {ty}) = x let main = 1");
        assert!(!Language::Ml.parse(&src, ParseFor::Run).1.is_empty(), "{src}");
        let tree = ML.parse(&src).expect("the grammar must return a tree");
        let start = src.find(word).expect("the word");
        let node = tree.root_node().descendant_for_byte_range(start, start + word.len()).expect("a node");
        assert_eq!(
            (node.kind(), node.start_byte(), node.end_byte()),
            ("type_identifier", start, start + word.len()),
            "grammar split one identifier in {src}"
        );
        compare(&src).unwrap_or_else(|why| panic!("{src}: {why}"));
    }
}

#[test]
fn grouping_does_not_change_which_patterns_can_be_cons_tails() {
    for (tail, valid) in [
        ("(rest)", true),
        ("((_))", true),
        ("([])", true),
        ("((y :: []))", true),
        ("(y) :: []", true),
        ("(1) :: []", true),
        ("(1 | 2) :: []", true),
        ("(1)", false),
        ("((true))", false),
        ("([] | [])", false),
    ] {
        let src = format!("let main = match [1] with x :: {tail} -> 1 | _ -> 0");
        assert_eq!(Language::Ml.parse(&src, ParseFor::Run).1.is_empty(), valid, "front end: {src}");
        let tree = ML.parse(&src).expect("the grammar must return a tree");
        assert_eq!(ML.error_nodes(&tree).is_empty(), valid, "grammar: {src}");
    }
}

#[test]
fn nul_inside_a_comment_is_captured() {
    for comment in ["(* plain *)", "(*\0*\0*)"] {
        let src = format!("{comment}let main = 1");
        assert!(Language::Ml.parse(&src, ParseFor::Run).1.is_empty(), "{src:?}");
        compare(&src).unwrap_or_else(|why| panic!("{src:?}: {why}"));
    }
}

#[test]
fn reserved_words_are_not_names_but_longer_words_are() {
    let mut accepted = Vec::new();
    for word in [
        "let",
        "rec",
        "and",
        "in",
        "fun",
        "if",
        "then",
        "else",
        "match",
        "with",
        "when",
        "true",
        "false",
        "not",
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
        "of",
        "open",
        "or",
        "private",
        "raise",
        "ref",
        "sig",
        "struct",
        "to",
        "try",
        "type",
        "val",
        "virtual",
        "while",
    ] {
        let src = format!("let {word} = 1 let main = 1");
        let (_, diagnostics) = Language::Ml.parse(&src, ParseFor::Run);
        assert!(!diagnostics.is_empty(), "the front end accepts {word:?}");
        let tree = ML.parse(&src).expect("the grammar must return a tree");
        if ML.error_nodes(&tree).is_empty() {
            accepted.push(word);
        }
        let src = format!("let {word}_1 = 1 let main = {word}_1");
        assert!(Language::Ml.parse(&src, ParseFor::Run).1.is_empty(), "{src}");
        compare(&src).unwrap_or_else(|why| panic!("{src}: {why}"));
    }
    assert!(accepted.is_empty(), "grammar accepted reserved words as names: {accepted:?}");
}

#[test]
fn unsupported_keywords_only_recover_between_items() {
    let src = "open\nlet f x = x;;\nmodule\nlet main = f 1";
    assert!(!Language::Ml.parse(src, ParseFor::Run).1.is_empty());
    let tree = ML.parse(src).expect("the grammar must return a tree");
    assert!(ML.error_nodes(&tree).is_empty(), "{}", tree.root_node().to_sexp());
    let mut cursor = tree.walk();
    let kinds: Vec<_> = tree.root_node().named_children(&mut cursor).map(|node| node.kind()).collect();
    assert_eq!(kinds, ["unsupported_keyword", "let_definition", "unsupported_keyword", "let_definition"]);
    compare(src).unwrap_or_else(|why| panic!("{src}: {why}"));

    for src in [
        "valalias",
        "val t = nat\nlet main = 1",
        "let main = val",
        "let main = f val",
        "let main = f val\nlet g = 1",
        "let main = f\nval\nlet g = 1",
        "let main = f (val)",
        "let f (x : val) = x let main = 1",
        "let f (x : val list) = x let main = 1",
    ] {
        assert!(!Language::Ml.parse(src, ParseFor::Run).1.is_empty(), "{src}");
        let tree = ML.parse(src).expect("the grammar must return a tree");
        assert!(!ML.error_nodes(&tree).is_empty(), "grammar accepted {src}");
    }
}

/// A `type` is an item now, so it no longer recovers as an unsupported word does: each malformed
/// declaration, and `type` or `of` where an item or a name stands, is refused by both.
#[test]
fn a_malformed_type_declaration_is_refused_by_both() {
    for src in [
        "type\nlet main = 1",
        "type t =\nlet main = 1",
        "type 'a t = 'a\nlet main = 1",
        "type t = | int\nlet main = 1",
        "type t = int | A\nlet main = 1",
        "type t = int, bool\nlet main = 1",
        "type T = A\nlet main = 1",
        "type t = A of\nlet main = 1",
        "type t = A |\nlet main = 1",
        "type t = A of nat *\nlet main = 1",
        "type 'a = A\nlet main = 1",
        "type ('a) t = A\nlet main = 1 + ,",
        "type t = A of 'b c d,\nlet main = 1",
        "let main = type",
        "let main = f of",
        "let main = match 1 with A x y -> 1",
    ] {
        assert!(!Language::Ml.parse(src, ParseFor::Run).1.is_empty(), "{src}");
        let tree = ML.parse(src).expect("the grammar must return a tree");
        assert!(!ML.error_nodes(&tree).is_empty(), "grammar accepted {src}");
    }
}

/// The grammar cannot know which names are bound or how many fields a constructor has, nor that an
/// abbreviation is written out in full, so it takes what only the front end refuses.
#[test]
fn what_only_the_front_end_refuses_still_reads() {
    for src in [
        "type t = a\nlet main = 1",
        "type t = _ list\nlet main = 1",
        "type t = 'a\nlet main = 1",
        "type t = t\nlet main = 1",
        "type int = nat\nlet main = 1",
        "let main = (1 : 'a)",
        "type r = R of int * int\nlet main = R (1, 2 : int * int)",
    ] {
        assert!(!Language::Ml.parse(src, ParseFor::Run).1.is_empty(), "the front end accepts {src}");
        compare(src).unwrap_or_else(|why| panic!("{src}: {why}"));
    }
}

/// Each form of a record pattern, an abbreviation and an annotated expression is read, or refused, by both.
#[test]
fn record_patterns_abbreviations_and_annotations_are_read_alike() {
    for (rest, valid) in [
        ("let f { x; y } = 1", true),
        ("let f { x; } = 1", true),
        ("let f { x; _ } = 1", true),
        ("let f { x; _; } = 1", true),
        ("let f { x = (a as b) as c; y = 1 | 2 } = 1", true),
        ("let f ({ x } : p) = 1", true),
        ("let f (({ x }) : p) = 1", true),
        ("let f ({ x } as q) ({ y }, z) = 1", true),
        ("let { x } = q", true),
        ("let ({ x }) = q", true),
        ("let (({ x }) as r) = q", true),
        ("let f = function { x } :: _ -> x | { y } as p :: _ -> y", false),
        ("let f = function [{ x }] | { x } :: _ -> x | _ -> 0", true),
        ("let f {} = 1", false),
        ("let f { _ } = 1", false),
        ("let f { _; x } = 1", false),
        ("let f { x : int } = 1", false),
        ("let f (({ x } : p)) = 1", false),
        ("let f { x = 1, 2 } = 1", false),
        ("let { x } as p = q", false),
        ("let { x } : p = q", false),
        ("let rec { x } = q", false),
        ("type t = int", true),
        ("type t = int * (int -> int) list and u = A of t", true),
        ("type ('a, 'b) e = L of 'a | R of 'b type t = (int, bool) e", true),
        ("let a = ((1 : int), 2 : _)", true),
        ("let a = f (g x : int) (y : int).z", true),
        ("let a = (1 : int : int)", false),
        ("let a = (1 : int, 2)", false),
        ("let a = [1 : int]", false),
        ("let a = 1 : int", false),
        ("let a = (1 :)", false),
        ("let a = (: int)", false),
    ] {
        let src = format!("type p = {{ x : int; y : int; z : int }}\n{rest}\nlet main = 1");
        assert_eq!(Language::Ml.parse(&src, ParseFor::Run).1.is_empty(), valid, "front end: {src}");
        let tree = ML.parse(&src).expect("the grammar must return a tree");
        assert_eq!(ML.error_nodes(&tree).is_empty(), valid, "grammar: {src}");
        if valid {
            compare(&src).unwrap_or_else(|why| panic!("{src}: {why}"));
        }
    }
}

/// What the front end refuses among the everyday forms, the grammar refuses too: a bare comma, a list
/// separated by commas, a parameter or a `let` that is no name, tuple or record, an annotated tuple `let`,
/// `()`, `%` and a quoted word.
#[test]
fn an_everyday_refusal_is_refused_by_both() {
    for src in [
        "let main = 1, 2",
        "let main = [1, 2]",
        "let main = match [(1, 2)] with [a, b] -> 1 | _ -> 0",
        "let f (x :: r) = x let main = 1",
        "let f (Some x) = x let main = 1",
        "let (x) = 1 let main = x",
        "let (a, b) : nat * nat = (1, 2) let main = a",
        "let main = (fun () -> 1)",
        "let main = 5 % 2",
        "let main = 'ab'",
        "let main = (1 : nat, 2)",
    ] {
        assert!(!Language::Ml.parse(src, ParseFor::Run).1.is_empty(), "the front end accepts {src}");
        let tree = ML.parse(src).expect("the grammar must return a tree");
        assert!(!ML.error_nodes(&tree).is_empty(), "grammar accepted {src}");
    }
}

/// More parentheses go around what a parameter or a `let` takes, but none around an annotation, and a
/// `let` takes no name or `_` alone in them, in the grammar as in the front end.
#[test]
fn parentheses_around_a_parameter_or_a_let_pattern_are_read_alike() {
    for (binding, valid) in [
        ("let f ((x)) = 1", true),
        ("let f ((_)) = 1", true),
        ("let f (((a, b))) = 1", true),
        ("let f ((x) : int) = 1", true),
        ("let f (((a, b)) : int * int) = 1", true),
        ("let f ((x) as y) = 1", true),
        ("let f ((x as y)) = 1", true),
        ("let f ((a, b as p)) = 1", true),
        ("let f ((x), (y)) = 1", true),
        ("let g = fun ((x)) ((a, b)) -> 1", true),
        ("let ((a, b)) = (1, 2)", true),
        ("let ((a, b as p)) = (1, 2)", true),
        ("let (((x)) as y) = 1", true),
        ("let ((x), (y)) = (1, 2)", true),
        ("let ((x)) = 1", false),
        ("let ((_)) = 1", false),
        ("let f ((x : int)) = 1", false),
        ("let f ((a, b : int * int)) = 1", false),
        ("let f ((1)) = 1", false),
        ("let f ((x | y)) = 1", false),
    ] {
        let src = format!("{binding}\nlet main = 1");
        assert_eq!(Language::Ml.parse(&src, ParseFor::Run).1.is_empty(), valid, "front end: {src}");
        let tree = ML.parse(&src).expect("the grammar must return a tree");
        assert_eq!(ML.error_nodes(&tree).is_empty(), valid, "grammar: {src}");
        if valid {
            compare(&src).unwrap_or_else(|why| panic!("{src}: {why}"));
        }
    }
}

/// A quote is a character where one character and a quote, or an escape, follow it, and a type
/// variable otherwise, in the grammar as in the lexer.
#[test]
fn a_quote_is_a_character_or_a_type_variable_by_what_follows() {
    let src = "type 'a t = A of 'a | B of 'a * char\nlet main = [A 'a'; B ('\\'', 'b'); A '\\u{e9}'; A 'é']";
    assert!(Language::Ml.parse(src, ParseFor::Run).1.is_empty(), "{src}");
    compare(src).unwrap_or_else(|why| panic!("{src}: {why}"));
    let got = ML.captures(src).expect("the shipped query must run");
    let strs: Vec<&str> =
        got.iter().filter(|(_, c)| *c == TokenClass::Str).map(|(s, _)| &src[s.start..s.end]).collect();
    assert_eq!(strs, ["'a'", "'\\''", "'b'", "'\\u{e9}'", "'é'"]);
}

#[test]
fn the_capture_map_is_total_over_the_queries() {
    if let Err(why) = ML.capture_map_is_total() {
        panic!("{why}");
    }
}

#[test]
fn the_capture_map_has_no_duplicate_keys() {
    if let Err(why) = ML.capture_map_has_no_duplicate_keys() {
        panic!("{why}");
    }
}

#[test]
fn every_map_row_is_used_by_a_query() {
    if let Err(why) = ML.every_capture_row_is_used() {
        panic!("{why}");
    }
}

#[test]
fn the_shipped_queries_never_disagree() {
    if let Err(why) = ML.shipped_queries_never_disagree(CORPUS) {
        panic!("{why}");
    }
}

/// As the mini-language's: the collapse in `captures` is sound only because overlapping captures
/// agree, so the check that they do must be seen to fire. `@variable` is `Ident` and `@operator` is
/// `Operator`, so this captures every name as two classes at one range.
#[test]
fn a_conflicting_query_is_rejected() {
    let conflicting = "(identifier) @variable\n(identifier) @operator\n";
    let err = ML
        .captures_with(conflicting, "let main = 1")
        .expect_err("two captures projecting to different classes must not be collapsed silently");
    assert!(err.contains("disagree"), "the message must say what happened, got: {err}");
}

#[test]
fn every_ml_query_pattern_fires_over_the_corpus() {
    if let Err(why) = ML.every_query_pattern_fires(CORPUS) {
        panic!("{why}");
    }
}

#[test]
fn every_corpus_program_parses_without_error_nodes() {
    if let Err(why) = ML.every_corpus_program_parses_without_error_nodes(CORPUS) {
        panic!("{why}");
    }
}

/// `CORPUS` holds only what the language has, so the grammar's few widenings cannot stand in for it.
#[test]
fn every_corpus_program_parses_under_the_ml_front_end() {
    for (name, src) in CORPUS {
        let (program, diagnostics) = Language::Ml.parse(src, ParseFor::Run);
        assert!(diagnostics.is_empty(), "`{name}`: the ML front end refuses it: {diagnostics:?}");
        assert!(program.is_some(), "`{name}`: the ML front end returned no program");
    }
}

#[test]
fn the_grammar_agrees_with_the_ml_classifier_on_every_corpus_program() {
    for (name, src) in CORPUS {
        if let Err(why) = compare(src) {
            panic!("`{name}` diverges:\n{why}");
        }
    }
}

/// Every input `tree-sitter test` pins a tree for, but one, is an ML program the front end parses, and
/// the grammar's spans over it are the classifier's. The one is `NESTED_OPENER_CASE`, and this checks
/// the reason it is left out rather than taking it on trust: the front end refuses it.
#[test]
fn every_tree_sitter_corpus_input_is_an_ml_program_the_grammar_classifies_as_the_front_end_does() {
    let mut cases = 0;
    let mut nested = 0;
    for file in TREE_SITTER_CORPUS {
        for (name, src) in corpus_file_cases(file) {
            cases += 1;
            let (program, diagnostics) = Language::Ml.parse(&src, ParseFor::Run);
            if name == NESTED_OPENER_CASE {
                nested += 1;
                assert!(!diagnostics.is_empty(), "`{name}`: the ML lexer now accepts a nested opener; move it in");
                continue;
            }
            assert!(
                diagnostics.is_empty() && program.is_some(),
                "`{name}`: the ML front end refuses it: {diagnostics:?}"
            );
            if let Err(why) = compare(&src) {
                panic!("`{name}` diverges:\n{why}");
            }
        }
    }
    assert_eq!(nested, 1, "`{NESTED_OPENER_CASE}` is no longer in the corpus");
    assert_eq!(cases, 49, "the corpus files changed size; update this count with them");
}

/// The ERROR-node guard: `$` is not ML, so the grammar produces an `ERROR` node and the comparison
/// returns before its per-index and length checks run.
#[test]
fn the_comparison_can_fail() {
    let err = compare("let main = $").expect_err("the comparison must reject un-lexable input");
    assert!(err.contains("ERROR/MISSING nodes"), "expected the ERROR-node guard's message, got: {err}");
}

/// The length branch, with the authority side longer: the query captures only the leading `let`, which
/// both sides agree is a `Keyword`, so the first difference is the classifier's next span.
#[test]
fn compare_reports_the_extra_span_when_the_grammar_side_is_short() {
    let err = compare_with("\"let\" @keyword\n", "let main = 1")
        .expect_err("a query that captures one keyword must not agree with the classifier's full token list");
    assert!(err.contains("the authority produced"), "expected the authority to be the longer side, got: {err}");
    assert!(err.contains("\"main\""), "expected the message to name the extra span's text, got: {err}");
}

/// The per-index loop: the query captures every token of the program, but `main` as `@keyword`.
#[test]
fn compare_reports_a_class_disagreement_at_a_shared_index() {
    let query = concat!("\"let\" @keyword\n", "(identifier) @keyword\n", "\"=\" @operator\n", "(number) @number\n");
    let err = compare_with(query, "let main = 1")
        .expect_err("the classifier says `main` is Ident, the query says Keyword — they must not agree");
    assert!(err.contains("at index 1"), "expected the disagreement to land at index 1, got: {err}");
    assert!(err.contains("Ident") && err.contains("Keyword"), "expected both classes in the message, got: {err}");
}

/// What `captures` returns for one program, text and class together. The type words are `Ident`, a
/// binding's `=` and a pattern's `::` are `Operator`s, `[]` is two brackets, `_` is a name, and
/// `;;`, `::` and `->` are one span each.
#[test]
fn captures_pin_text_and_class_for_one_program() {
    let src = "let f (x : bool list) = match x with [] -> true | _ :: r -> not false;; (* hi *)";
    let got = ML.captures(src).expect("the shipped query must run");
    let pairs: Vec<(&str, TokenClass)> = got.iter().map(|(s, c)| (&src[s.start..s.end], *c)).collect();
    use TokenClass::*;
    assert_eq!(
        pairs,
        vec![
            ("let", Keyword),
            ("f", Ident),
            ("(", Punct),
            ("x", Ident),
            (":", Punct),
            ("bool", Ident),
            ("list", Ident),
            (")", Punct),
            ("=", Operator),
            ("match", Keyword),
            ("x", Ident),
            ("with", Keyword),
            ("[", Punct),
            ("]", Punct),
            ("->", Punct),
            ("true", Bool),
            ("|", Punct),
            ("_", Ident),
            ("::", Operator),
            ("r", Ident),
            ("->", Punct),
            ("not", Keyword),
            ("false", Bool),
            (";;", Punct),
            ("(* hi *)", Comment),
        ]
    );
}

/// Every `.rxml` example the web app ships, chosen by `Language::from_extension` rather than by a list
/// here, so a new example is compared without anyone remembering to add it.
#[test]
fn the_grammar_agrees_with_the_ml_classifier_on_every_web_example() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples");
    let mut stems = Vec::new();
    for entry in std::fs::read_dir(dir).expect("web/src/examples must be readable") {
        let path = entry.expect("a directory entry").path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else { continue };
        if Language::from_extension(ext) != Some(Language::Ml) {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("an example must be UTF-8");
        if let Err(why) = compare(&src) {
            panic!("{} diverges:\n{why}", path.display());
        }
        stems.push(path.file_stem().and_then(|s| s.to_str()).expect("a UTF-8 stem").to_string());
    }
    for stem in ["fact", "sum-to", "countdown", "map-fold", "is-even"] {
        assert!(stems.iter().any(|s| s == stem), "no `{stem}.rxml` was compared; compared: {stems:?}");
    }
}

/// The grammar's `extras` accept exactly the whitespace the ML lexer does: SPACE, TAB, LF, FF and CR,
/// and not VT or NBSP. Not a differential test, for the reason `tests/c.rs`'s copy gives: the lexer's
/// answer is pinned through the parser first, and only then is the tree checked against it.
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
        let src = format!("let main ={sep}1");
        let (_, diagnostics) = Language::Ml.parse(&src, ParseFor::Run);
        assert_eq!(
            diagnostics.is_empty(),
            lexer_accepts,
            "{name}: the LEXER moved, not the grammar — re-measure before editing grammar.js"
        );
        let tree = ML.parse(&src).expect("the grammar must return a tree");
        assert_eq!(ML.error_nodes(&tree).is_empty(), lexer_accepts, "{name}: the grammar and the lexer disagree");
    }
}
