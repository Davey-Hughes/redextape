#![cfg_attr(test, allow(clippy::pedantic))]

use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use redextape_core::Span;
use redextape_core::analysis::TokenClass;
use redextape_core::tm::symbolic::{RegTapes, every_form, print_symbolic_mapped};
use redextape_core::tm::{MachineKind, parse_tm_file};
use redextape_core::ty::Ty;
use redextape_grammar_check::TM;
use redextape_grammar_check::tm::{
    CORPUS, HEADERED_CORPUS, REDUCED_CORPUS, SHARED_CORPUS, compare_printed, printed_machine,
    printed_machine_with_header, printed_reduced, printed_symbolic,
};
use redextape_test_support::arb_expr_over;

/// One printed file: a name for it, its text and the printer's own classification of that text.
type Printed = (String, String, Vec<(Span, TokenClass)>);

/// `REDUCED_CORPUS`, printed.
#[allow(clippy::panic)]
fn printed_reduced_corpus() -> Vec<Printed> {
    REDUCED_CORPUS
        .iter()
        .map(|(src, stages)| {
            let (text, want) = printed_reduced(src, stages)
                .unwrap_or_else(|| panic!("`{src}` through {stages:?} must reduce and print"));
            (format!("`{src}` through {stages:?}"), text, want)
        })
        .collect()
}

/// Every capture name any query emits must have a class.
///
/// Calls `Grammar::capture_map_is_total`; see `src/grammar.rs`.
#[test]
fn the_capture_map_is_total_over_the_queries() {
    if let Err(why) = TM.capture_map_is_total() {
        panic!("{why}");
    }
}

/// The map is a function: one capture name, one class.
#[test]
fn the_capture_map_has_no_duplicate_keys() {
    if let Err(why) = TM.capture_map_has_no_duplicate_keys() {
        panic!("{why}");
    }
}

/// A row no query uses is a row a query edit left behind. Testable only because the tables are
/// per-grammar.
#[test]
fn every_map_row_is_used_by_a_query() {
    if let Err(why) = TM.every_capture_row_is_used() {
        panic!("{why}");
    }
}

/// `captures` collapses overlapping captures, so its output has one entry per byte range.
///
/// **TM's QUERIES ARE WRITTEN NEVER TO OVERLAP AT ALL**, which is a stronger position than the
/// mini-language's or λ's. A state's name, an encoding's, a `tape` line's cells and a `two-symbol` code's symbols
/// are each one `identifier` token, and the queries tell those apart by FIELD, so `state s:` matches only the
/// `name:` pattern and `goto s` only the `target:` one.
/// There is no catch-all `(identifier) @variable` to collide with anything — see
/// `a_conflicting_query_is_rejected` for what adding one would do.
#[test]
fn the_shipped_queries_never_disagree() {
    if let Err(why) = TM.shipped_queries_never_disagree(CORPUS) {
        panic!("{why}");
    }
}

/// Pins what `captures` returns for one headered machine, text and class together, as the FULL
/// ORDERED sequence — the same standard `print_tm_mapped_classifies_states_symbols_and_moves`
/// holds the printer to in `tm/syntax.rs`.
///
/// **THIS IS THE ONE TEST THAT WOULD CATCH A WHOLE CLASS BEING SILENTLY DROPPED.** All nine classes
/// the headered printer emits appear below. The two that only a headered file can reach are `Comment`
/// (`; reg`) and `Ident`, and `Ident` arrives twice from two different captures — `@variable` for
/// `encoding`'s operand and `@type` for `result`'s — which is why both rows must exist in the map even
/// though they project to the same class.
///
/// **`#1#` IS ONE SPAN AND `*` IS ANOTHER, AND THAT ASYMMETRY IS THE POINT.** `write_header` pushes a
/// single `TapeSymbol` span for a whole packed cell run; `write_syms` pushes one per symbol inside
/// `[..]`. Same-looking text, two span shapes, which is why the grammar has both `cells` and `symbol`.
#[test]
fn captures_pins_text_and_class_for_a_headered_machine() {
    let src = "tapes 1\nstart s\nencoding unary\nresult Nat\ntape 0 #1#  ; reg\n\nstate s:\n  [*] -> write [_], move [R], goto s\n";
    let got = TM.captures(src).expect("the query must run");
    let pairs: Vec<(&str, TokenClass)> = got.iter().map(|(s, c)| (&src[s.start..s.end], *c)).collect();
    assert_eq!(
        pairs,
        vec![
            ("tapes", TokenClass::Keyword),
            ("1", TokenClass::Nat),
            ("start", TokenClass::Keyword),
            ("s", TokenClass::StateName),
            ("encoding", TokenClass::Keyword),
            ("unary", TokenClass::Ident),
            ("result", TokenClass::Keyword),
            ("Nat", TokenClass::Ident),
            ("tape", TokenClass::Keyword),
            ("0", TokenClass::Nat),
            ("#1#", TokenClass::TapeSymbol),
            ("; reg", TokenClass::Comment),
            ("state", TokenClass::Keyword),
            ("s", TokenClass::Label),
            (":", TokenClass::Punct),
            ("[", TokenClass::Punct),
            ("*", TokenClass::TapeSymbol),
            ("]", TokenClass::Punct),
            ("->", TokenClass::Punct),
            ("write", TokenClass::Keyword),
            ("[", TokenClass::Punct),
            ("_", TokenClass::TapeSymbol),
            ("]", TokenClass::Punct),
            (",", TokenClass::Punct),
            ("move", TokenClass::Keyword),
            ("[", TokenClass::Punct),
            ("R", TokenClass::Move),
            ("]", TokenClass::Punct),
            (",", TokenClass::Punct),
            ("goto", TokenClass::Keyword),
            ("s", TokenClass::StateName),
        ]
    );
}

/// THE COLLAPSE IS ONLY SOUND BECAUSE OVERLAPPING CAPTURES AGREE, so the check that they do must be
/// shown capable of failing.
///
/// The conflicting query below is exactly the edit a future reader is most likely to make to this
/// grammar: adding a broad `(identifier) @variable` catch-all "so unnamed identifiers still get a
/// colour". Because a state's name is an `identifier` token, that catch-all lands on the SAME byte
/// range as `(state name: ...) @label` and asks for `Ident` where the printer says `Label`.
///
/// **PER GRAMMAR, unlike the checks above**: the query has to name capture rows that exist in *this*
/// grammar's table, so a grammar-agnostic version would have no query to hand it.
#[test]
fn a_conflicting_query_is_rejected() {
    let conflicting = "(state name: (identifier) @label)\n(identifier) @variable\n";
    let err = TM
        .captures_with(conflicting, "tapes 1\nstart s\n\nstate s: accept\n")
        .expect_err("a state name captured as both Label and Ident must not be collapsed silently");
    assert!(err.contains("disagree"), "the message must say what happened, got: {err}");
}

/// `Grammar::parse` succeeds even on a syntax error — it returns a `Tree` CONTAINING `ERROR`/`MISSING`
/// nodes — and `captures` never inspects them, so a corpus entry that stopped parsing cleanly would
/// still pass every capture check above with a short-but-consistent list.
#[test]
fn every_corpus_program_parses_without_error_nodes() {
    if let Err(why) = TM.every_corpus_program_parses_without_error_nodes(CORPUS) {
        panic!("{why}");
    }
}

/// TM's mandatory half of `every_query_pattern_fires`. It matters more here than for any sibling: TM
/// has the largest query file of the four, and several of its patterns — `encoding`'s operand,
/// `result`'s operand, a `tape` line's packed run, a comment — are reachable ONLY from a headered
/// file. A `CORPUS` of header-less machines would leave four patterns with zero coverage while every
/// other test in this file stayed green.
///
/// The printed reduced files join the hand-written corpus here, so a reduced file's own patterns are
/// reached by text the printer wrote as well as by text typed for this corpus.
#[test]
fn every_tm_query_pattern_fires_over_the_corpus() {
    let printed = printed_reduced_corpus();
    let mut corpus: Vec<(&str, &str)> = CORPUS.to_vec();
    corpus.extend(printed.iter().map(|(name, text, _)| (name.as_str(), text.as_str())));
    if let Err(why) = TM.every_query_pattern_fires(&corpus) {
        panic!("{why}");
    }
}

/// The corpus is hand-written here (unlike the differential's, which is printed), so nothing but this
/// checks that the strings are TM at all. `parse_tm_file` is the authority, which reads a file of either form;
/// if it rejects an entry, that entry is not evidence about anything.
///
/// This is the analogue of λ's `parse_lambda_succeeds_on_every_backslash_spelled_corpus_entry`, and
/// it exists for the same reason: a whole-line comment, and a trailing comment on a line the printer never
/// writes one on, have no printed text to be compared against, so "the grammar accepts it" and "the authority
/// accepts it" have to be checked as two separate facts.
///
/// The printed reduced files are held to the same check. They come from the printer, but a reduced
/// header the parser refused would leave the differential below comparing text no reader accepts.
#[test]
fn parse_tm_file_accepts_every_corpus_entry() {
    let printed = printed_reduced_corpus();
    let printed = printed.iter().map(|(name, text, _)| (name.as_str(), text.as_str()));
    for (name, src) in CORPUS.iter().copied().chain(printed) {
        let file = parse_tm_file(src);
        let found = file.diagnostics();
        assert!(found.is_empty(), "`{name}` must parse under the real authority cleanly, got: {found:?}");
        assert!(file.has_machine(), "`{name}` produced no machine despite no diagnostics");
    }
}

/// The comment positions that no printed corpus here holds, pinned by name so a corpus edit cannot
/// quietly drop them: a whole-line comment, and a trailing comment on a line that is not a named `tape`
/// line. They have no differential authority and rest on `tree-sitter test` plus
/// `parse_tm_file_accepts_every_corpus_entry` above. That is weaker than the
/// differential, and saying so is the point.
#[test]
fn the_corpus_carries_the_comment_positions_no_printer_emits() {
    let whole_line = CORPUS.iter().filter(|(_, s)| s.lines().any(|l| l.trim_start().starts_with(';'))).count();
    let trailing_off_a_tape_line = CORPUS
        .iter()
        .filter(|(_, s)| {
            s.lines().any(|l| {
                let t = l.trim_start();
                !t.starts_with(';') && !t.starts_with("tape ") && t.contains(';')
            })
        })
        .count();
    assert!(whole_line > 0, "no corpus entry carries a whole-line comment");
    assert!(trailing_off_a_tape_line > 0, "no corpus entry carries a trailing comment off a `tape` line");
}

/// The headered leg: `HEADERED_CORPUS`, compared span for span, and its `Comment` and `Ident` spans counted.
///
/// `HEADERED_CORPUS` is FIXED rather than generated because `printed_machine_with_header` simulates;
/// see its doc for the three bounds that make that safe. The comment floor is what stops a future edit
/// from quietly dropping the `Binary` entries and leaving this leg comparing nine classes it no longer
/// reaches: a file of each kind has a fixed number of `Comment` spans, and of `Ident` spans outside its types.
#[test]
fn the_tm_grammar_agrees_with_the_headered_printer() {
    let mut comments = 0;
    let mut results = 0;
    let mut idents = 0;
    let mut type_names = 0;
    let mut want_comments = 0;
    let mut want_names = 0;
    for (src, kind) in HEADERED_CORPUS {
        let (text, want) = printed_machine_with_header(src, *kind)
            .unwrap_or_else(|| panic!("`{src}` under {kind:?} must run and print"));
        // `; reg`, and `; work` where the encoding starts that tape non-empty. A symbolic file starts none.
        want_comments += match kind {
            MachineKind::Unary => 1,
            MachineKind::Binary => 2,
            MachineKind::Symbolic => 0,
        };
        // The `encoding` line's name, and a symbolic file's `arithmetic` text.
        want_names += match kind {
            MachineKind::Unary | MachineKind::Binary => 1,
            MachineKind::Symbolic => 2,
        };
        comments += want.iter().filter(|(_, c)| *c == TokenClass::Comment).count();
        results += want.iter().filter(|(s, c)| *c == TokenClass::Keyword && &text[s.start..s.end] == "result").count();
        idents += want.iter().filter(|(_, c)| *c == TokenClass::Ident).count();
        type_names += type_names_on_result_lines(&text);
        if let Err(why) = compare_printed(&text, &want) {
            panic!("`{src}` under {kind:?} diverged:\n{why}");
        }
    }
    assert_eq!(want_comments, 11, "the headered corpus must reach Comment, through both char encodings");
    assert_eq!(comments, want_comments, "Unary yields 1 Comment per entry, Binary 2 and Symbolic none");
    assert_eq!(results, HEADERED_CORPUS.len(), "every headered file carries exactly one `result`");
    assert_eq!(
        idents,
        want_names + type_names,
        "the Ident spans are the `encoding` name, a symbolic file's `arithmetic` text and each type name in a `result` line"
    );
}

/// Every form the symbolic text has, among them those no lowering emits, so that what the grammar reads is the
/// format and not only what programs happen to print. The classes are `src/tm.rs`'s table for this printer.
#[test]
fn the_tm_grammar_agrees_with_the_symbolic_printer_on_every_form() {
    let (text, want) = print_symbolic_mapped(&every_form(), &Ty::Int);
    if let Err(why) = compare_printed(&text, &want) {
        panic!("a machine of every form diverged:\n{why}");
    }
    let mut classes: Vec<TokenClass> = Vec::new();
    for (_, class) in want {
        if !classes.contains(&class) {
            classes.push(class);
        }
    }
    assert_eq!(
        classes,
        [
            TokenClass::Keyword,
            TokenClass::Nat,
            TokenClass::Ident,
            TokenClass::Register,
            TokenClass::Punct,
            TokenClass::StateName,
            TokenClass::Label,
            TokenClass::Operator,
            TokenClass::TapeSymbol,
            TokenClass::Move,
        ],
        "the ten classes a symbolic file carries, in the order this one reaches them"
    );
}

/// Real machines whose registers share a tape, which no `HEADERED_CORPUS` entry lists.
#[test]
fn the_tm_grammar_agrees_with_the_symbolic_printer_on_a_shared_tape() {
    for (src, reg_tapes) in SHARED_CORPUS {
        let (text, want) = printed_symbolic(src, RegTapes::Count(*reg_tapes))
            .unwrap_or_else(|| panic!("`{src}` at {reg_tapes} register tapes must lower and print"));
        assert!(
            text.lines().any(|l| l.starts_with("tapes ") && l.contains(" shared(")),
            "`{src}` at {reg_tapes} register tapes must share one, or this compares no `shared(...)`"
        );
        if let Err(why) = compare_printed(&text, &want) {
            panic!("`{src}` at {reg_tapes} register tapes diverged:\n{why}");
        }
    }
}

/// The type names on `text`'s `result` lines, counted from the text alone, so the printer's own spans
/// are not what the count is checked against.
fn type_names_on_result_lines(text: &str) -> usize {
    text.lines()
        .filter_map(|l| l.strip_prefix("result "))
        .flat_map(|t| t.split(|c: char| !c.is_ascii_alphabetic()))
        .filter(|w| matches!(*w, "Nat" | "Int" | "Bool" | "Unit" | "Char" | "String" | "List"))
        .count()
}

/// The counter knows every type name a `result` line can hold, so an entry of any result type adds one
/// to it per name rather than failing the Ident total with a count that blames the printer.
#[test]
fn type_names_on_result_lines_counts_every_type_name() {
    assert_eq!(
        type_names_on_result_lines("result (Char, Bool) -> List<String>\nresult Unit\nresult Int\nresult Nat\n"),
        7
    );
}

/// The reduced leg: `REDUCED_CORPUS`, printed by the same printer as the headered leg above, for the text only
/// a reduced header carries.
///
/// **ITS OWN TEST RATHER THAN MORE OF THE ONE ABOVE**, because together the two would not fit this project's
/// fast tier, which is under one second.
///
/// The comma floor is what stops an edit to `REDUCED_CORPUS` from quietly leaving every stage list one stage
/// long, which would leave the one token here that follows a stage name directly uncompared.
#[test]
fn the_tm_grammar_agrees_with_the_reduced_printer() {
    let printed = printed_reduced_corpus();
    assert!(
        printed.iter().any(|(_, text, _)| text.lines().any(|l| l.starts_with("reduced ") && l.contains(", "))),
        "the reduced corpus must print a stage list with a comma in it"
    );
    for (name, text, want) in printed {
        if let Err(why) = compare_printed(&text, &want) {
            panic!("{name} diverged:\n{why}");
        }
    }
}

/// The header-less leg, generated.
///
/// **`cases` IS SET EXPLICITLY, NOT A DEFAULT**, because a printed machine is long: item 5 of §11 in
/// `docs/superpowers/specs/2026-08-20-tree-sitter-grammars-design.md` has the measurement. Raising it would
/// buy little: `arb_expr_over` is five arms over numeric leaves, so a 64th case of the same shape adds little
/// the 32nd did not, and the hand-written `CORPUS` and `HEADERED_CORPUS` are where the structurally
/// interesting constructs actually live. If you raise it, raise it with a new measurement rather than on the
/// theory that more is better.
///
/// Driven through `TestRunner` directly rather than the `proptest!` macro so the lowering pass rate
/// can be logged once after every case has run — the same reason λ's generated leg does.
///
/// The pass rate is logged because lowering can refuse a program, and a leg that skips most of them compares
/// little. The final assertion requires only half, so a rate well under 100% is worth a look rather than a
/// failure.
#[test]
fn the_tm_grammar_agrees_with_the_printer_on_generated_programs() {
    let strategy = arb_expr_over((0u64..100).prop_map(|n| n.to_string()));
    // `source_file` set the way the `proptest!` macro sets it internally, so a shrunk counterexample
    // persists to `.proptest-regressions` and replays instead of printing once and being forgotten.
    let mut runner =
        TestRunner::new(ProptestConfig { cases: 32, source_file: Some(file!()), ..ProptestConfig::default() });
    let total = std::cell::Cell::new(0usize);
    let lowered = std::cell::Cell::new(0usize);
    let spans = std::cell::Cell::new(0usize);
    let outcome = runner.run(&strategy, |src| {
        total.set(total.get() + 1);
        let Some((text, want)) = printed_machine(&src) else { return Ok(()) };
        lowered.set(lowered.get() + 1);
        spans.set(spans.get() + want.len());
        if let Err(why) = compare_printed(&text, &want) {
            return Err(TestCaseError::fail(why));
        }
        Ok(())
    });
    let (total, lowered, spans) = (total.get(), lowered.get(), spans.get());
    // Written every run, but `cargo nextest` discards a passing test's output, so this is not
    // something a green run shows anyone — the floor below is what catches a regression.
    eprintln!("tm generated leg: {lowered}/{total} programs lowered, {spans} spans compared");
    if let Err(why) = outcome {
        panic!("{why}");
    }
    assert!(lowered >= total / 2, "only {lowered}/{total} generated programs lowered; the leg is not exercising TM");
}

/// The comparison must be capable of failing.
///
/// **THIS FIRES THE LENGTH BRANCH, NOT THE PER-INDEX ONE, AND THE CHOICE IS DELIBERATE.** A subset
/// query like `["[" "]"] @punctuation.bracket` would diverge at index 0 (`tapes`/`Keyword` against
/// `[`/`Punct`) and never reach the length comparison. `(comment) @comment` over HEADER-LESS printed
/// text captures nothing at all — `print_tm_mapped` writes no comment — so `got` is empty, the
/// per-index loop runs zero times, and every one of `want`'s spans becomes an extra on the authority
/// side. The length branch is what catches a grammar that silently captures too little, so it is the
/// branch worth proving can fire.
#[test]
fn the_tm_comparison_can_fail() {
    let (text, want) = printed_machine("1 + 2").expect("this program lowers");
    assert!(!want.is_empty(), "the fixture must produce spans, or this test proves nothing");
    let err = redextape_grammar_check::compare_classified(&TM, "(comment) @comment", &text, &want)
        .expect_err("a query capturing nothing must not compare equal to a full classification");
    assert!(err.contains("more span(s)"), "expected a length mismatch, got: {err}");
}

/// TM's printer spans EVERY token it writes, separators included, so the grammar's captures must be
/// total over its own tokens — there is no unclassified text for a query to legitimately miss.
///
/// `compare_printed` already enforces this implicitly through its length check. This names the
/// property, so a future query edit that drops a pattern fails with a legible reason rather than as
/// an off-by-N span count buried in a generated case.
#[test]
fn every_printed_token_is_captured() {
    for (src, kind) in HEADERED_CORPUS {
        let (text, want) = printed_machine_with_header(src, *kind).expect("runs and prints");
        let got = TM.captures(&text).expect("the query must run");
        assert_eq!(
            got.len(),
            want.len(),
            "`{src}` under {kind:?}: the printer wrote {} spans and the queries captured {} — TM has no \
             unclassified tokens, so any difference is a query that does not cover one",
            want.len(),
            got.len()
        );
    }
}

/// The type declarations a header carries after `result`, printed by the printer the authority is: a corpus file
/// that declares them out of name order, read and printed back. The printer writes them in name order, and the
/// grammar must agree with that text span for span.
#[test]
fn the_tm_grammar_agrees_with_the_printer_on_type_declarations() {
    let (_, src) = CORPUS
        .iter()
        .find(|(name, _)| name.starts_with("type declarations"))
        .expect("the corpus carries a file with type declarations");
    let doc = redextape_core::tm::parse_tm_full(src);
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    let (machine, header) = (doc.machine.expect("a machine"), doc.header.expect("a header"));
    let (text, want) = redextape_core::tm::print_tm_with_mapped(&machine, &header);
    let decls: Vec<&str> = text.lines().filter(|l| l.starts_with("enum ") || l.starts_with("struct ")).collect();
    assert_eq!(
        decls,
        [
            "enum Option<T> { None, Some(T) }",
            "struct P<T> { x: Nat, y: (T) -> Option<T> }",
            "enum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }",
        ],
        "in name order, after `result`"
    );
    if let Err(why) = compare_printed(&text, &want) {
        panic!("the declarations diverged:\n{why}");
    }
}

/// One edit to a file that both this grammar and `parse_tm_file` read: the file, a piece of it and what replaces the
/// piece; whether the grammar then parses it with no error node; and whether the parser then reads it, or a part of
/// what it refuses it with first.
type Edit<'a> = (&'static str, &'static str, &'a str, bool, Result<(), &'static str>);

/// A char machine's file with a header.
const CHAR: &str = "tapes 2\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult P<Nat>\nstruct P<T> { x: T }\ntape 0 #1##\ntape 1 #\n\nstate s:\n  [* 1] -> write [* _], move [S R], goto t\nstate t: accept\n";

/// A reduced char machine's file with all three stages.
const REDUCED: &str = "tapes 1\nstart s\nversion 2\nencoding binary\nwidth 8\nslots 4\nresult (Nat) -> List<Nat>\nreduced fold, single-tape 5, two-symbol _#1\nsteps 70\ntape 0 _1\n\nstate s: accept\n";

/// A symbolic machine's file whose rules test, compute, write and move.
const SYMBOLIC: &str = "version 3\nencoding symbolic\nreg-tapes 3\narithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked\nresult Option<Nat>\nenum Option<T> { None, Some(T) }\ntapes rr r1 shared(r0 a0) stack heap box\nstart s\n\nstate s:\n  if stack == _ and r1 > 1 -> rr := n2i(shared) +i -3, stack := _, move heap R, goto t\n  -> goto s\nstate t: accept\n";

/// The examples under "Divergences from `parse_tm_file`, stated" in the grammar's README, in its order, so that a
/// change to either side that closes a divergence, or gives a refusal another reason, says which sentence there is
/// wrong.
#[test]
fn the_grammar_and_the_parser_part_where_the_readme_says() {
    let deep_type = format!("result {}Nat{}", "List<".repeat(65), ">".repeat(65));
    let deep_expression = format!("-> r1 := {}1{}, goto s", "(".repeat(65), ")".repeat(65));
    // `CHAR`'s header but for its `tapes` and `start` lines.
    let directives =
        "version 1\nencoding unary\nwidth 4\nslots 1\nresult P<Nat>\nstruct P<T> { x: T }\ntape 0 #1##\ntape 1 #\n";
    let edits: Vec<Edit> = vec![
        // 1. One construct per line.
        (CHAR, "tapes 2\nstart s", "tapes 2 start s", true, Err("expected `tapes <1..=64>`")),
        (CHAR, "encoding unary", "encoding\nunary", true, Err("unrecognized line")),
        // 2. Directives above the states.
        (CHAR, "state t: accept", "state t: accept\nwidth 4", true, Err("`width` must precede the first `state`")),
        // 3. A whole header.
        (SYMBOLIC, "start s\n", "", true, Err("incomplete header: missing start")),
        (CHAR, "tapes 2\n", "", true, Err("missing `tapes <n>`")),
        (CHAR, "start s\n", "", true, Err("missing `start <name>`")),
        (CHAR, "width 4\n", "", true, Err("incomplete header: missing width")),
        (CHAR, directives, "version 1\n", true, Err("directives without a header")),
        (CHAR, directives, "tape 0 #\n", true, Err("directives without a header")),
        (CHAR, directives, "struct P<T> { x: T }\n", true, Err("a type declaration without a header")),
        (
            REDUCED,
            "reduced fold, single-tape 5, two-symbol _#1\n",
            "",
            true,
            Err("`version 2` requires a `reduced` directive"),
        ),
        (REDUCED, "steps 70\n", "", true, Err("`version 2` requires a `steps` directive")),
        (CHAR, "tape 1 #", "tape 2 #", true, Err("`tape 2` is out of range for `tapes 2`")),
        // 4. Ascending stages.
        (
            REDUCED,
            "fold, single-tape 5, two-symbol _#1",
            "fold, fold, fold",
            true,
            Err("expected `reduced` followed by"),
        ),
        (
            REDUCED,
            "fold, single-tape 5, two-symbol _#1",
            "single-tape 5, fold",
            true,
            Err("expected `reduced` followed by"),
        ),
        // 5. A `\r` inside a line.
        (REDUCED, "fold, single", "fold\r, single", true, Err("expected `reduced` followed by")),
        // 6. Blanks between words.
        (CHAR, "version 1", "version1", true, Err("unrecognized line")),
        (CHAR, "state t:", "statet:", true, Err("unrecognized line")),
        (CHAR, "tape 0 #1##", "tape0 #1##", true, Err("unrecognized line")),
        (CHAR, "tape 0 #1##", "tape 0#1##", true, Err("expected `tape <index> <cells>`")),
        (CHAR, "[* 1]", "[*1]", true, Err("bad symbol `*1` (expected a single character, found 2)")),
        (CHAR, "move [S R]", "move [SR]", true, Err("bad move (expected L/R/S)")),
        (CHAR, "width 4", "width\t4", true, Err("unrecognized line")),
        (REDUCED, "fold, single", "fold,single", true, Err("expected `reduced` followed by")),
        (SYMBOLIC, "tapes rr r1", "tapes rrr1", true, Err("unknown tape `rrr1`")),
        (SYMBOLIC, "-> goto s", "-> rr :=r1+1, goto s", true, Err("expected `:=`")),
        (SYMBOLIC, "-> goto s", "->goto s", true, Err("`->` needs a space after it")),
        // 7. One form to a file.
        (SYMBOLIC, "-> goto s", "[*] -> write [*], move [S], goto s", true, Err("unrecognized line")),
        (SYMBOLIC, "start s", "start s\nwidth 4", true, Err("`width` has no meaning for a symbolic machine")),
        (SYMBOLIC, "tapes rr r1 shared(r0 a0) stack heap box", "tapes 5", true, Err("unknown tape `5`")),
        (CHAR, "version 1", "version 3", true, Err("belongs to a symbolic machine's file")),
        (CHAR, "goto t", "goto t\n  -> goto t", true, Err("unrecognized line")),
        // The checks on a value or across the file.
        (CHAR, "tapes 2", "tapes 0", true, Err("expected `tapes <1..=64>`")),
        (CHAR, "tapes 2", "tapes 65", true, Err("expected `tapes <1..=64>`")),
        (CHAR, "width 4", "width 0", true, Err("expected `width <1..=64>`")),
        (CHAR, "width 4", "width 65", true, Err("expected `width <1..=64>`")),
        (CHAR, "slots 1", "slots 99999999", true, Err("expected `slots <0..=100000>`")),
        (REDUCED, "steps 70", "steps 0", true, Err("expected `steps <1..=1000000000>`")),
        (REDUCED, "single-tape 5", "single-tape 0", true, Err("expected `reduced` followed by")),
        (REDUCED, "two-symbol _#1", "two-symbol #_1", true, Err("expected `reduced` followed by")),
        (REDUCED, "two-symbol _#1", "two-symbol _##", true, Err("expected `reduced` followed by")),
        (
            CHAR,
            "version 1",
            "version 7",
            true,
            Err("unsupported header version `7` (this build reads versions 1, 2 and 3)"),
        ),
        (
            CHAR,
            "width 4",
            "width 4\nreduced fold",
            true,
            Err("`reduced` requires `version 2`; this header is version 1"),
        ),
        (CHAR, "width 4", "width 4\nsteps 5", true, Err("`steps` requires `version 2`; this header is version 1")),
        (CHAR, "encoding unary", "encoding banana", true, Err("unknown `encoding` name `banana`")),
        (CHAR, "tape 0 #1##", "tape 0", true, Err("expected `tape <index> <cells>`")),
        (CHAR, "result P<Nat>\nstruct P<T> { x: T }", &deep_type, true, Err("`result` must name a type")),
        (CHAR, "width 4", "width 4\nwidth 4", true, Err("duplicate `width` directive")),
        (
            CHAR,
            "result P<Nat>\nstruct P<T> { x: T }",
            "result P<Nat>\nstruct P<T> { x: T }\nstruct P<T> { x: T }",
            true,
            Err("the type `P` is declared twice"),
        ),
        (
            CHAR,
            "result P<Nat>\nstruct P<T> { x: T }",
            "result E\nenum E { A, A }",
            true,
            Err("`A` is declared twice in `E`"),
        ),
        (CHAR, "{ x: T }", "{ x: Q }", true, Err("unknown type `Q`")),
        (CHAR, "result P<Nat>", "result P", true, Err("`P` takes 1 type argument, found 0 in `result`")),
        (CHAR, "result P<Nat>", "result Nat", true, Err("the type `P` is declared but `result` does not reach it")),
        (
            CHAR,
            "result P<Nat>\nstruct P<T> { x: T }",
            "result Nat\nstruct Nat { x: Bool }",
            true,
            Err("`Nat` is a built-in type and cannot be declared"),
        ),
        (CHAR, "result P<Nat>\nstruct P<T> { x: T }", "result E\nenum E { }", true, Err("`E` declares no variants")),
        (
            CHAR,
            "result P<Nat>\nstruct P<T> { x: T }",
            "result _\nstruct _ { a: Nat }",
            true,
            Err("`result` must name a type"),
        ),
        (CHAR, "state t: accept", "state t: accept\nstate t: accept", true, Err("duplicate state name `t`")),
        (CHAR, "start s", "start nowhere", true, Err("unknown start state `nowhere`")),
        (CHAR, "goto t", "goto nowhere", true, Err("unknown goto target `nowhere`")),
        (CHAR, "[* 1]", "[*]", true, Err("rule arity does not match `tapes 2`")),
        (CHAR, "state t:", "state \u{a0}:", true, Err("empty state name")),
        (SYMBOLIC, "state t: accept", "state t: accept\nstate a\u{a0}b: accept", true, Err("is not representable")),
        (SYMBOLIC, "version 3", "version 4", true, Err("a symbolic machine's file is `version 3`")),
        (SYMBOLIC, "reg-tapes 3", "reg-tapes 2", true, Err("`reg-tapes 2` does not match the `tapes` line")),
        (SYMBOLIC, "stack heap box", "stack heap heap", true, Err("two tapes are named `heap`")),
        (SYMBOLIC, "tapes rr r1", "tapes r2 r1", true, Err("unknown tape `rr`")),
        (SYMBOLIC, "shared(r0 a0)", "shared(a0 a0)", true, Err("register `a0` has two cells")),
        (SYMBOLIC, "shared(r0 a0)", "shared(r0 r0)", true, Err("register `r0` has two cells")),
        (SYMBOLIC, "shared(r0 a0)", "shared(rr a0)", true, Err("register `rr` has two cells")),
        (SYMBOLIC, "shared(r0 a0)", "shared(r1)", true, Err("register `r1` has two cells")),
        (SYMBOLIC, "shared(r0 a0)", "shared(rr stack)", true, Err("`stack` is not a register")),
        (SYMBOLIC, "tapes rr r1", "tapes rr r01", true, Err("unknown tape `r01`")),
        (SYMBOLIC, "tapes rr r1", "tapes rr r00", true, Err("unknown tape `r00`")),
        (SYMBOLIC, "tapes rr r1", "tapes rr a4294967296", true, Err("unknown tape `a4294967296`")),
        (SYMBOLIC, "-> goto s", "-> r1 := r7, goto s", true, Err("unknown tape `r7`")),
        (SYMBOLIC, "-> goto s", "-> r1 := r01, goto s", true, Err("unknown tape `r01`")),
        (SYMBOLIC, "-> goto s", "if r1 and r1 -> goto s", true, Err("a rule has at most one guard")),
        (SYMBOLIC, "-> goto s", "-> r1 := 1, r1 := 2, goto s", true, Err("writes tape 1 (`r1`) twice")),
        (SYMBOLIC, "-> goto s", "-> move heap R, move heap L, goto s", true, Err("moves tape 4 (`heap`) twice")),
        (SYMBOLIC, "-> goto s", "-> move rr R, goto s", true, Err("a `rr` tape's head stays on cell 0")),
        (SYMBOLIC, "-> goto s", "-> move heap S, goto s", true, Err("bad move (expected L/R)")),
        (SYMBOLIC, "-> goto s", "-> r1 := 18446744073709551616, goto s", true, Err("does not fit 64 bits")),
        (SYMBOLIC, "-> goto s", "-> r1 := -0, goto s", true, Err("the literal 0 is signed but not negative")),
        (SYMBOLIC, "-> goto s", &deep_expression, true, Err("an expression nests deeper than 64")),
        // Accept-less.
        (CHAR, "goto t\nstate t:", "goto a b\nstate a b:", false, Ok(())),
        (CHAR, "goto t\nstate t:", "goto a*b\nstate a*b:", false, Ok(())),
        (CHAR, "goto t\nstate t:", "goto a[b\nstate a[b:", false, Ok(())),
        (CHAR, "goto t\nstate t:", "goto a]b\nstate a]b:", false, Ok(())),
        (CHAR, "tapes 2", "tapes +2", false, Ok(())),
        (CHAR, "version 1", "version +1", false, Ok(())),
        (CHAR, "width 4", "width +4", false, Ok(())),
        (CHAR, "slots 1", "slots +1", false, Ok(())),
        (CHAR, "tape 0 #1##", "tape +0 #1##", false, Ok(())),
        (REDUCED, "steps 70", "steps +70", false, Ok(())),
        (REDUCED, "single-tape 5", "single-tape +5", false, Ok(())),
        (CHAR, "tapes 2", "\u{c}tapes 2", false, Ok(())),
        (CHAR, "tapes 2", "tapes 2\u{a0}", false, Ok(())),
        (CHAR, "state s:", "state s:\u{a0}", false, Ok(())),
        (CHAR, "state t: accept", "state t: accept\u{a0}", false, Ok(())),
        (SYMBOLIC, "r1 > 1", "r1\u{a0}> 1", false, Ok(())),
        (CHAR, "tape 0 #1##", "tape 0 steps", false, Ok(())),
        (CHAR, "tape 0 #1##", "tape 0 # 1##", false, Ok(())),
        (CHAR, "tape 0 #1##", "tape 0 #*#", false, Ok(())),
        (CHAR, "tape 0 #1##", "tape 0 #:#", false, Ok(())),
        (CHAR, "tape 0 #1##", "tape 0 #[#", false, Ok(())),
        (CHAR, "tape 0 #1##", "tape 0 #]#", false, Ok(())),
        (CHAR, "[* 1]", "[: 1]", false, Ok(())),
        (CHAR, "[* 1]", "[[ 1]", false, Ok(())),
        (CHAR, "write [* _]", "write [* :]", false, Ok(())),
        (CHAR, "goto t\nstate t:", "goto(t)\nstate (t):", false, Ok(())),
        (CHAR, "goto t", "gotot", false, Ok(())),
        (SYMBOLIC, "goto t\n  -> goto s\nstate t:", "goto(t)\n  -> goto s\nstate (t):", false, Ok(())),
        (SYMBOLIC, "goto t\n  -> goto s\nstate t:", "goto)t\n  -> goto s\nstate )t:", false, Ok(())),
        (SYMBOLIC, "goto t\n  -> goto s\nstate t:", "goto,t\n  -> goto s\nstate ,t:", false, Ok(())),
        (REDUCED, "two-symbol _#1", "two-symbol _# 1", false, Ok(())),
        (REDUCED, "two-symbol _#1", "two-symbol _#*", false, Ok(())),
        (REDUCED, "two-symbol _#1", "two-symbol _#:", false, Ok(())),
        (REDUCED, "two-symbol _#1", "two-symbol _#[", false, Ok(())),
        (REDUCED, "two-symbol _#1", "two-symbol _#]", false, Ok(())),
        (REDUCED, "two-symbol _#1", "two-symbol _#, fold", false, Ok(())),
        // What the README says of a spelling both read, or neither.
        (CHAR, "start s", "start s\u{a0}", true, Ok(())),
        (CHAR, "goto t", "goto t\u{a0}", true, Ok(())),
        (CHAR, "goto t", "goto <state 7>", false, Err("unknown goto target `<state 7>`")),
        (CHAR, "result P<Nat>\nstruct P<T> { x: T }", "result Banana", true, Err("unknown type `Banana` in `result`")),
        (CHAR, "result P<Nat>\nstruct P<T> { x: T }", "result (Nat) ->", false, Err("`result` must name a type")),
    ];
    let read = |src: &str| {
        let tree = TM.parse(src).expect("the grammar must load");
        let file = parse_tm_file(src);
        let refusal = file.diagnostics().first().map(|d| d.message.clone());
        assert_eq!(file.has_machine(), refusal.is_none(), "{refusal:?} in:\n{src}");
        (TM.error_nodes(&tree).is_empty(), refusal)
    };
    for file in [CHAR, REDUCED, SYMBOLIC] {
        assert_eq!(read(file), (true, None), "both must read the file the edits are made to:\n{file}");
    }
    let wrong: Vec<String> = edits
        .iter()
        .filter_map(|(file, piece, with, clean, reads)| {
            assert_eq!(file.matches(piece).count(), 1, "{piece:?} must be in the file once:\n{file}");
            let (got_clean, refusal) = read(&file.replace(piece, with));
            let same = match (reads, &refusal) {
                (Ok(()), None) => true,
                (Err(part), Some(why)) => why.contains(part),
                (Ok(()), Some(_)) | (Err(_), None) => false,
            };
            (got_clean != *clean || !same).then(|| {
                format!(
                    "{piece:?} to {with:?} reads as ({got_clean}, {refusal:?}), where the row says ({clean}, {reads:?})"
                )
            })
        })
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}
