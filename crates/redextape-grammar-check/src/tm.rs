//! TM's grammar: its generated parser, its highlight queries, its capture table, and the thin
//! wrappers over `print_tm_mapped`/`print_tm_with_mapped` that make them TM's authority.
//!
//! **THE TM FORM HAS TWO PRINTERS AND THEY EMIT DIFFERENT CLASS SETS.** `print_tm_inner` is the one
//! printer and the header `Option` is the only difference between the entry points:
//!
//! | printer | header | classes | `Comment`? |
//! |---|---|---|---|
//! | `print_tm_mapped` | `None` | 7 | no |
//! | `print_tm_with_mapped` | `Some(h)` | 9 — plus `Comment` and `Ident` | yes |
//!
//! So this module carries TWO corpus builders rather than one, and which one a test uses decides
//! which classes that test can possibly exercise. See `printed_machine` and
//! `printed_machine_with_header`.
//!
//! Model the layout on `lambda.rs` — but note the shapes genuinely differ here, and that difference
//! is the point rather than drift.

use crate::grammar::{Grammar, compare_classified};
use redextape_core::Span;
use redextape_core::analysis::TokenClass;
use redextape_core::tm::{EncodingKind, StageKind};
use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn tree_sitter_redextape_tm() -> *const ();
}

/// Hand-written corpus, for the capture and pattern checks — NOT for the differential, whose corpus
/// is printed (`printed_machine`, `printed_machine_with_header`).
///
/// **EVERY ENTRY MUST PARSE UNDER `parse_tm_full`**, which `tests/tm.rs` asserts: these are hand-typed, so
/// nothing else establishes that they are TM at all. That constraint is why each carries a `tapes`
/// line, a `start` line and a reachable state rather than being a bare fragment.
///
/// Between them they reach every pattern in `queries/highlights.scm`
/// (`every_tm_query_pattern_fires_over_the_corpus`). Four of those patterns — `encoding`'s operand,
/// `result`'s operand, a `tape` line's packed run, and `@comment` — are reachable ONLY from a headered
/// file, so a corpus of header-less machines would leave them at zero coverage with every other test
/// still green. That is the gap `every_query_pattern_fires` on `Grammar` catches. Two
/// more — a stage name and a two-symbol code's symbols — are reachable only from a REDUCED file.
///
/// The last three entries are design §6.3's residue: comment positions the differential cannot
/// reach, so they have no differential authority and rest on this corpus plus `tree-sitter test`.
pub const CORPUS: &[(&str, &str)] = &[
    ("a minimal machine", "tapes 1\nstart s\n\nstate s: accept\n"),
    (
        "a rule with wildcards in both groups",
        "tapes 3\nstart s\n\nstate s:\n  [* * *] -> write [* * *], move [S S S], goto t\nstate t: accept\n",
    ),
    (
        "dotted, digit-bearing state names",
        "tapes 1\nstart wl1s2.s.sk0\n\nstate wl1s2.s.sk0:\n  [*] -> write [*], move [S], goto add4.a.c.cwb\nstate add4.a.c.cwb: accept\n",
    ),
    ("a state with no rules that is not an accept state", "tapes 1\nstart s\n\nstate s:\nstate t: accept\n"),
    (
        "the full header block, as the printer emits it",
        "tapes 2\nstart s\nversion 1\nencoding binary\nwidth 4\nslots 5\nresult List<Nat>\ntape 0 #0000#  ; reg\ntape 1 #0000#  ; work\n\nstate s: accept\n",
    ),
    // A HEADER IS ALL-OR-NOTHING: `HeaderParts::finish` reports "incomplete header" unless all four
    // of `encoding`/`width`/`slots`/`result` are present once ANY header directive is. This entry
    // carries the full set for that reason, not for coverage — a `result` line on its own does not
    // parse. `tape 9` needs `tapes 10`, because the range check in `finish` rejects an index outside
    // `0..n_tapes`; index 9 is past this compiler's own five named tapes, which is what makes it a
    // `tape` line the printer would write with no trailing comment.
    (
        "a tape line with no comment, and a nested result type",
        "tapes 10\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult List<List<Nat>>\ntape 9 #\n\nstate s: accept\n",
    ),
    (
        "a function result type with every part",
        "tapes 1\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult List<((Nat) -> Nat, Bool) -> () -> Unit>\n\nstate s: accept\n",
    ),
    // A REDUCED HEADER, `version 2` with `reduced` and `steps` after `result`. Its stage list has a comma
    // straight after `fold`, which is the text a stage name extracted as a keyword would lex as one word,
    // and its symbols end in a `,`, which the authority reads as a symbol because they run to the end of
    // the line.
    (
        "a reduced header through all three stages",
        "tapes 1\nstart pre\nversion 2\nencoding unary\nwidth 8\nslots 4\nresult Nat\nreduced fold, single-tape 5, two-symbol _#1<>ABab|,\nsteps 7088578\ntape 0 _1\n\nstate pre: accept\n",
    ),
    // TUPLE RESULT TYPES: a tuple as a list element, as a function's parameter and result, and a
    // parenthesised one-part list that is a function's parameter list rather than a tuple.
    (
        "tuple result types",
        "tapes 1\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult (List<(Nat, Bool)>, ((Nat, Nat)) -> (Nat, Unit))\n\nstate s: accept\n",
    ),
    // TYPE DECLARATIONS after the `result` that reaches them: a generic, recursive sum, a record holding a function
    // and a sum named only from a field, written out of the printer's name order, which the reader accepts.
    (
        "type declarations, generic, recursive and a record",
        "tapes 1\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult (Tree<Nat>, P<Bool>)\nstruct P<T> { x: Nat, y: (T) -> Option<T> }\nenum Option<T> { None, Some(T) }\nenum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }\n\nstate s: accept\n",
    ),
    // ---- design §6.3's residue: nothing in this project's pipeline emits any of these ----
    ("a whole-line comment", "; what this machine does\ntapes 1\nstart s\n\nstate s: accept\n"),
    // `; stack` is the third residue shape and it is the subtlest: unlike the other two, the
    // PRINTER would happily write it — `tape_name` names indices 2, 3 and 4 `stack`, `heap` and
    // `box`. It is unreachable in practice because those three tapes start empty and
    // `TmHeader::new` drops empty tapes, so `run_tm_described` never produces a `tape 2` line at
    // all. Reachable-in-principle, unreachable-in-fact: the differential cannot get to it, so it is
    // carried here.
    (
        "a comment naming a tape this compiler never starts non-empty",
        "tapes 3\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult Nat\ntape 2 #  ; stack\n\nstate s: accept\n",
    ),
    (
        "a trailing comment on lines the printer never writes one on",
        "tapes 1  ; how many\nstart s  ; where it begins\n\nstate s:  ; the only state\n  [*] -> write [*], move [S], goto s  ; and its only rule\n",
    ),
    (
        "a string and a list of characters as result types",
        "tapes 1\nstart s\nversion 1\nencoding binary\nwidth 4\nslots 1\nresult (String) -> List<Char>\n\nstate s: accept\n",
    ),
    (
        "an Int result type",
        "tapes 1\nstart s\nversion 1\nencoding binary\nwidth 4\nslots 1\nresult Int\n\nstate s: accept\n",
    ),
];

/// TM's highlight queries, compiled into the binary so the test needs no file I/O and cannot read a
/// stale copy out of a build directory.
pub const HIGHLIGHTS: &str = include_str!("../../../grammars/tree-sitter-redextape-tm/queries/highlights.scm");

/// Where the two vocabularies meet, for this language.
///
/// **THE TABLE LIVES IN `redextape_core::capture_map` AND THIS IS THE SAME DATA, NOT A COPY.** It lives
/// there because the web app needs it and cannot link this crate: `build.rs` compiles six generated
/// `parser.c` into this one, so there is no wasm build of it. What stays here is everything that ties
/// the table to a query — totality over `HIGHLIGHTS`, and the no-unused-row rule — because those are
/// tests about a grammar rather than facts about a naming map.
///
/// Collapsing the `@variable`/`@type` split back into one row would fail `capture_map_is_total` the
/// moment the query file kept using both.
pub use redextape_core::capture_map::REDEXTAPE_TM as CAPTURE_CLASSES;

/// TM's grammar: its generated parser, its highlight queries and its capture table together as one
/// `Grammar` value.
///
/// See `mini::MINI`'s doc comment for why `LanguageFn::from_raw` over the generated symbol, rather
/// than a hand-rolled transmute, is the sanctioned conversion.
pub static TM: Grammar = Grammar {
    name: "tm",
    // SAFETY: `tree_sitter_redextape_tm` is generated by `tree-sitter generate` and returns a pointer
    // to a `'static` `TSLanguage`, which is exactly what `LanguageFn::from_raw` requires. The ABI it
    // was generated at is pinned to 15 and checked by `abi_version_is_pinned` below, so a toolchain
    // bump that changes it fails here by name rather than as an opaque `set_language` error.
    language_fn: unsafe { LanguageFn::from_raw(tree_sitter_redextape_tm) },
    highlights: HIGHLIGHTS,
    capture_classes: CAPTURE_CLASSES,
};

/// Lower a mini-language program to a `Machine` and print it HEADER-LESS with its classification, or
/// `None` when the program does not lower.
///
/// **SEVEN CLASSES, NOT NINE.** This is `print_tm_mapped`, so no `Comment` and no `Ident` can appear
/// in what it returns — use `printed_machine_with_header` for those. Design §6.3.
///
/// **THIS MUST NOT SIMULATE.** The pipeline stops at `lower_tm`, which builds a `Machine`, and
/// `print_tm_mapped`, which prints one. Simulation is the TM-side analogue of the reduction the λ
/// corpus is forbidden from doing. The cost that makes it worth forbidding is the LOWERING, not the
/// run: `run_tm_described` builds a whole `Machine` before it steps once, and `MAX_MACHINE_STATES`
/// bounds that at 1,000,000 states (`examples/state_cost_probe.rs` measures a state's cost),
/// refusing past it rather than growing. A reviewer should treat a `simulate_final` in this function as
/// a defect.
///
/// **Lowering is allowed to fail and that is not this function's failure to report** — `lower_rxm`
/// returns `Result` because `LowerError` outcomes are expected for some programs. Callers filter on
/// `None`. The filter is real; design §11.5 says what actually needs sizing.
///
/// `Unary::at(8)` rather than the default width: the field width is not what this corpus is about,
/// and a narrow one keeps a printed machine at roughly 19 KB instead of considerably more.
#[must_use]
pub fn printed_machine(src: &str) -> Option<(String, Vec<(Span, TokenClass)>)> {
    let (program, _diagnostics) = redextape_core::parser::parse(src);
    let program = program?;
    let core = redextape_core::desugar::desugar(&program);
    let prog = redextape_core::tm::lower_rxm(&core).ok()?;
    let machine = redextape_core::tm::lower_tm(&prog, &redextape_core::tm::Unary::at(8));
    Some(redextape_core::tm::print_tm_mapped(&machine))
}

/// Lower a mini-language program and print it WITH a header, or `None` when it does not run.
///
/// **THIS IS THE ONLY PATH IN THIS CRATE THAT REACHES `Comment` AND `Ident`.**
///
/// **IT SIMULATES, AND THAT IS PERMITTED HERE FOR EXACTLY THREE REASONS.** `run_tm_described` lowers,
/// fits the field width, RUNS the machine under `TM_DEFAULT_CAPS`, and hands back a `DescribedRun`
/// whose header the rest of the project already agrees is correct — `examples/tm_emit.rs` and
/// `examples/regen_fixtures.rs` both call it, and the two `.tm` fixtures `examples/regen_fixtures.rs`
/// writes are its output. The alternative, hand-building a `TmHeader::new`, runs nothing but
/// constructs a value no other non-test caller constructs that way, and a header built wrongly is a
/// corpus that checks text nobody would ever write. The three bounds that make the simulation safe:
/// `TM_DEFAULT_CAPS`, a FIXED hand-chosen program list (`HEADERED_CORPUS`), and small programs only.
/// **No generated program may reach this function.**
///
/// **WHAT IT ACTUALLY REACHES.** Every entry yields all nine classes. `Unary` yields ONE
/// `Comment` span (`; reg`; `Unary::init_work()` is empty, so there is no `tape 1` line) and `Binary`
/// yields TWO (`; reg`, `; work`). Tapes 2-4 — `stack`, `heap`, `box` — start empty and
/// `TmHeader::new` drops empty tapes, so `; stack`, `; heap` and `; box` are unreachable from here and
/// stay in §6.3's residue alongside the whole-line comment.
#[must_use]
pub fn printed_machine_with_header(src: &str, kind: EncodingKind) -> Option<(String, Vec<(Span, TokenClass)>)> {
    let d = described(src, kind)?;
    Some(redextape_core::tm::print_tm_with_mapped(&d.machine, &d.header))
}

/// `src`'s described run under `kind`, or `None` when it does not parse, type or lower: the one place
/// the two corpus builders that simulate reach `run_tm_described`.
fn described(src: &str, kind: EncodingKind) -> Option<redextape_core::tm::DescribedRun> {
    let (program, _diagnostics) = redextape_core::parser::parse(src);
    let program = program?;
    let result = redextape_core::typeck::result_type(&program).ok()?;
    let core = redextape_core::desugar::desugar(&program);
    redextape_core::tm::run_tm_described(&core, kind, result, redextape_core::tm::TM_DEFAULT_CAPS).ok()
}

/// Lower a mini-language program, reduce its run through `stages`, and print the reduced file with its
/// classification, or `None` when the program does not run or its run does not reduce.
///
/// **IT SIMULATES MORE THAN `printed_machine_with_header` DOES, UNDER THE SAME BOUNDS.** `reduce` runs the
/// reduced machine to check it before any text exists, so this is held to the three bounds that
/// function's doc gives, under `Unary`, and only `REDUCED_CORPUS` reaches it.
#[must_use]
pub fn printed_reduced(src: &str, stages: &[StageKind]) -> Option<(String, Vec<(Span, TokenClass)>)> {
    let d = described(src, EncodingKind::Unary)?;
    let (machine, header) = redextape_core::tm::reduce(&d, stages).ok()?;
    Some(redextape_core::tm::print_tm_with_mapped(&machine, &header))
}

/// The FIXED list of programs the headered corpus is built from, with the encoding each is printed
/// under. Fixed rather than generated because `printed_machine_with_header` simulates — see its doc.
///
/// **AT LEAST ONE `Binary` ENTRY IS LOAD-BEARING.** `Unary::init_work()` is empty, so a `Unary`-only
/// list would carry exactly one `Comment` span per entry and would never exercise a second `tape`
/// line at all.
///
/// The last two are function-valued, so their headers name function types the way `emit` writes them.
///
/// Only unary and binary have a `.tm` text form, so the symbolic machine has no entry.
pub const HEADERED_CORPUS: &[(&str, EncodingKind)] = &[
    ("1 + 2", EncodingKind::Unary),
    ("1 + 2", EncodingKind::Binary),
    ("3 - 5", EncodingKind::Binary),
    ("if 2 > 1 { 10 } else { 20 }", EncodingKind::Unary),
    ("cons(1, cons(2, nil))", EncodingKind::Binary),
    ("|x| x + 1", EncodingKind::Unary),
    ("|x, y| x + y", EncodingKind::Binary),
];

/// The FIXED list of reduced files the headered leg compares too, as a program and its stages: `3 - 5`
/// through each stage alone, and through the fold then stage 2, whose `reduced` line is the one here with
/// a comma in it. Fixed for the reason `HEADERED_CORPUS` is. Stage 1 paired with another stage prints many
/// times larger for this program, so no such pair is here.
pub const REDUCED_CORPUS: &[(&str, &[StageKind])] = &[
    ("3 - 5", &[StageKind::Fold]),
    ("3 - 5", &[StageKind::SingleTape]),
    ("3 - 5", &[StageKind::TwoSymbol]),
    ("3 - 5", &[StageKind::Fold, StageKind::TwoSymbol]),
];

/// Compare the TM grammar's projected captures against the printer's own classification of the same
/// printed text.
///
/// **THE DIRECTION MATTERS**, the same as `mini::compare` and `lambda::compare_printed`: the printer
/// is the authority because it is the only thing that can classify TM text at all. A divergence is
/// always a defect in `grammar.js` or `highlights.scm`, never a reason to relax the comparison.
///
/// # Errors
///
/// As `compare_classified`, run with TM's shipped `HIGHLIGHTS`.
pub fn compare_printed(text: &str, want: &[(Span, TokenClass)]) -> Result<(), String> {
    compare_classified(&TM, HIGHLIGHTS, text, want)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `tree-sitter` crate loads ABI 14, what the CLI writes when it misses `tree-sitter.json`,
    /// so only this assertion notices that drift. Above the crate's range it names the cause of what
    /// would otherwise be a bare `set_language` failure, which reads like a build error.
    #[test]
    fn abi_version_is_pinned() {
        assert_eq!(
            TM.language().abi_version(),
            15,
            "regenerate with the pinned tree-sitter CLI 0.25.10; ABI 14 means tree-sitter.json was not picked up"
        );
    }
}
