//! Rxm's grammar: its generated parser, its highlight queries, its capture table, and the thin
//! wrappers over `print_rxm_mapped`/`print_rxm_with_mapped` that make them rxm's authority.
//!
//! **TWO PRINTER ENTRY POINTS, ONE PRINTER.** Both call `print_rxm_with_inner`, and the header
//! `Option` is the only difference between them, which keeps their listings byte-identical.
//!
//! | printer | header | classes |
//! |---|---|---|
//! | `print_rxm_mapped` | none | 6 — `Label`, `Mnemonic`, `Nat`, `Punct`, `Register`, `Str` |
//! | `print_rxm_with_mapped` | `RxmHeader` | 8 — those, plus `Keyword` and `Ident` |
//!
//! **NEITHER EVER EMITS `Comment`.** `emit --lang rxm` writes one in `RXM_PREAMBLE`, but that is
//! the CLI prepending text no printer classifies, so `TokenClass::Comment` never appears on the
//! authority side of this crate's rxm differential. See `tests/rxm.rs`.
//!
//! Model the layout on `tm.rs` — but the shapes genuinely differ here and the differences are the
//! point rather than drift.

use crate::grammar::{Grammar, compare_classified};
use redextape_core::Span;
use redextape_core::analysis::TokenClass;
use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn tree_sitter_redextape_rxm() -> *const ();
}

/// Hand-written corpus, for the capture and pattern checks — NOT for the differential, whose corpus
/// is printed (`printed_program`, `printed_program_with_header`).
///
/// **EVERY ENTRY MUST PARSE UNDER `parse_rxm_full`**, which `tests/rxm.rs` asserts.
///
/// Between them they reach every pattern in `queries/highlights.scm`
/// (`every_rxm_query_pattern_fires_over_the_corpus`). Five of those patterns — `result`'s keyword,
/// the type names, `List`, the brackets and `@comment` — are unreachable from a header-less listing,
/// and `@comment` is unreachable from any printer at all, so a corpus of bare listings would leave them
/// at zero coverage with every other test still green.
///
/// The residue entries are two comment positions no printer produces, and label names spelled like the
/// reserved words `_label_name`'s aliases exist for.
pub const CORPUS: &[(&str, &str)] = &[
    ("an empty file", ""),
    ("one nullary instruction", "    halt\n"),
    ("a label and an instruction", "foo:\n    halt\n"),
    (
        "every operand kind",
        "    li\tr0, #1\n    mov\ta0, r0\n    add\trr, r0, a0\n    jz\trr, skip1\n    jmp\tskip1\nskip1:\n    call\tskip1\n    ret\n",
    ),
    (
        "the list instructions",
        "    nil\tr0\n    cons\tr1, r0, r0\n    head\tr2, r1\n    tail\tr3, r1\n    isempty\tr4, r1\n",
    ),
    ("the boxing instructions", "    box\tr0, r1\n    box_get\tr2, r0\n    box_set\tr0, r2\n"),
    ("a dotted, digit-bearing label name", "count_down.0:\n    ret\n"),
    ("the header, as the printer emits it", "result Nat\n\n    li\trr, #7\n    halt\n"),
    ("a nested result type", "result List<List<Nat>>\n\n    nil\trr\n    halt\n"),
    ("a function result type with every part", "result (List<Nat>, Bool) -> () -> Unit\n\n    halt\n"),
    ("tuple result types", "result (List<(Nat, Bool)>, ((Nat, Nat)) -> (Nat, Unit))\n\n    halt\n"),
    (
        "type declarations, generic, recursive and a record, written out of the printer's name order",
        "result (Tree<Nat>, P<Bool>)\nstruct P<T> { x: Nat, y: (T) -> Option<T> }\nenum Option<T> { None, Some(T) }\nenum Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }\n\n    halt\n",
    ),
    // ---- the residue: nothing in this project's PRINTER pipeline emits any of these ----
    ("a whole-line comment, as `emit --lang rxm` writes one", "; rxm listing\n    halt\n"),
    (
        "a trailing comment, which the parser accepts everywhere and no printer writes",
        "    halt\t; done\nfoo:  ; here\n",
    ),
    ("labels spelled like reserved words", "halt:\nresult:\n    halt\n"),
    ("labels spelled like the declaration keywords", "enum:\nstruct:\n    halt\n"),
    (
        "a string and a list of characters as result types",
        "result (String) -> List<Char>\n\n    li\trr, #0\n    halt\n",
    ),
    ("a fail whose message holds a comma, a semicolon and a quote", "    fail\t\"a, b; \\\"c\"\t; why\n"),
    (
        "an Int result type and the signed integer instructions",
        "result Int\n\n    ili\tr0, #-5\n    n2i\tr1, r0\n    i2n\tr2, r1\n    iadd\trr, r0, r1\n    halt\n",
    ),
];

/// Rxm's highlight queries, compiled into the binary so the test needs no file I/O and cannot read
/// a stale copy out of a build directory.
pub const HIGHLIGHTS: &str = include_str!("../../../grammars/tree-sitter-redextape-rxm/queries/highlights.scm");

/// Where the two vocabularies meet, for this language.
///
/// **THE TABLE LIVES IN `redextape_core::capture_map` AND THIS IS THE SAME DATA, NOT A COPY.** It
/// lives there because the web app needs it and cannot link this crate: `build.rs` compiles six
/// generated `parser.c` into this one, so there is no wasm build of it. What stays here is everything
/// that ties the table to a query — totality over `HIGHLIGHTS`, and the no-unused-row rule — because
/// those are tests about a grammar rather than facts about a naming map.
///
/// **THE MANY-TO-ONE `Label` ROWS ARE HELD APART BY A TEST, NOT BY THE MAP ITSELF.**
/// `capture_map_has_no_duplicate_keys` checks the map is a function, not an injection, so it says
/// nothing about the two rows that already share a class. `each_label_capture_lands_on_its_own_positions`
/// in `tests/rxm.rs` is what actually holds them apart, because `compare_classified` structurally
/// cannot.
///
/// `@comment`'s row exists only because a query uses it and `capture_map_is_total` requires one for
/// every capture a query emits.
///
/// An `@operator` row would fail `every_capture_row_is_used`.
pub use redextape_core::capture_map::REDEXTAPE_RXM as CAPTURE_CLASSES;

/// Rxm's grammar: its generated parser, its highlight queries and its capture table together as one
/// `Grammar` value.
///
/// See `mini::MINI`'s doc comment for why `LanguageFn::from_raw` over the generated symbol, rather
/// than a hand-rolled transmute, is the sanctioned conversion.
pub static RXM: Grammar = Grammar {
    name: "rxm",
    // SAFETY: `tree_sitter_redextape_rxm` is generated by `tree-sitter generate` and returns a
    // pointer to a `'static` `TSLanguage`, which is exactly what `LanguageFn::from_raw` requires.
    // The ABI it was generated at is pinned to 15 and checked by `abi_version_is_pinned` below, so
    // a toolchain bump that changes it fails here by name rather than as an opaque `set_language`
    // error.
    language_fn: unsafe { LanguageFn::from_raw(tree_sitter_redextape_rxm) },
    highlights: HIGHLIGHTS,
    capture_classes: CAPTURE_CLASSES,
};

/// Compare the rxm grammar's projected captures against the printer's own classification of the
/// same printed text.
///
/// **THE DIRECTION MATTERS**, the same as every sibling: the printer is the authority because it is
/// the only thing that can classify rxm text at all. A divergence is a defect in `grammar.js` or
/// `highlights.scm`, never a reason to relax the comparison.
///
/// # Errors
///
/// As `compare_classified`, run with rxm's shipped `HIGHLIGHTS`.
pub fn compare_printed(text: &str, want: &[(Span, TokenClass)]) -> Result<(), String> {
    compare_classified(&RXM, HIGHLIGHTS, text, want)
}

/// `redextape_core::tm::lower_program`, with `None` where it returns an `Err`: the program as
/// first-order Core first, then through `defunc` when the direct attempt rejects it as higher-order.
///
/// **THIS IS WHAT REACHES `box`/`box_get`/`box_set`.** Those three `Instr` variants are emitted only
/// by `defunc`'s mutable-capture boxing rewrite, so a builder that called `lower_rxm` alone would
/// leave three of the seventeen variants — and three of the twenty-seven mnemonics — outside every
/// corpus in this crate.
fn lower_via_program_template(core: &redextape_core::core::Core) -> Option<redextape_core::tm::Program> {
    redextape_core::tm::lower_program(core).ok()
}

/// Lower a mini-language program to a `Program` and print it HEADER-LESS with its classification,
/// or `None` when the program does not lower.
///
/// **FIVE CLASSES, NOT SEVEN.** This is `print_rxm_mapped`, so no `Keyword` and no `Ident` can
/// appear in what it returns — use `printed_program_with_header` for those.
///
/// **THIS MUST NOT RUN.** The pipeline stops at the lowering and the printer. `run_rxm` exists and
/// is one import away; calling it here would be the rxm analogue of the reduction the λ corpus is
/// forbidden from doing, and a reviewer should treat it as a defect.
///
/// **Lowering is allowed to fail and that is not this function's failure to report.** Callers
/// filter on `None`. The filter is real.
#[must_use]
pub fn printed_program(src: &str) -> Option<(String, Vec<(Span, TokenClass)>)> {
    let (program, _diagnostics) = redextape_core::parser::parse(src);
    let program = program?;
    let core = redextape_core::desugar::desugar(&program);
    let prog = lower_via_program_template(&core)?;
    Some(redextape_core::tm::print_rxm_mapped(&prog))
}

/// Lower a mini-language program and print it WITH a `result` header, or `None` when it does not
/// lower or its result type is not one the directive can express.
///
/// **THIS IS THE ONLY PATH IN THIS MODULE THAT REACHES `Keyword` AND `Ident`.**
///
/// **THE HEADER IS BUILT THE WAY `emit --lang rxm` BUILDS IT, DELIBERATELY: BY `RxmHeader::for_type`**,
/// the one function every writer in this project calls, which grounds a free type variable to `Nat`
/// and names no type nested past `MAX_TY_DEPTH` — `RxmHeader` must not carry anything its own reader
/// would reject. Constructing an `RxmHeader` some other way would produce text no writer in this project
/// emits, which is a corpus that checks something nobody would ever see.
///
/// **IT DOES NOT RUN ANYTHING.** `typeck::result_type` is a type, not an execution, which is why
/// this needs none of the bounds `tm::printed_machine_with_header` documents for its simulation.
#[must_use]
pub fn printed_program_with_header(src: &str) -> Option<(String, Vec<(Span, TokenClass)>)> {
    let (program, _diagnostics) = redextape_core::parser::parse(src);
    let program = program?;
    let ty = redextape_core::typeck::result_type(&program).ok()?;
    let core = redextape_core::desugar::desugar(&program);
    let prog = lower_via_program_template(&core)?;
    let header = redextape_core::tm::RxmHeader::for_type(&ty)?;
    Some(redextape_core::tm::print_rxm_with_mapped(&prog, &header))
}

/// The FIXED list the headered corpus is built from. Fixed rather than generated because
/// `arb_expr_over` is five arms over numeric leaves and reaches eight of the twenty-seven mnemonics;
/// everything structurally interesting in this form is here.
///
/// **THE FIRST TWELVE ARE `rxm_roundtrip.rs`'s `DEMOS`, IN ORDER**, reused because they were
/// already chosen for `Instr`-variant coverage and are already held to the round-trip properties.
/// There is no shared `const` between the two files, so the two lists can drift; that is accepted,
/// since they answer different questions.
///
/// **THE TEN AFTER THEM ARE THIS CRATE'S OWN ADDITIONS, EACH FOR A NAMED GAP.** The mutable-capture
/// closure is the only entry that needs the `defunc` retry and the only one that reaches
/// `box`/`box_get`/`box_set`. The four comparisons reach `cmpne`, `cmplt`, `cmple` and `cmpge`, and the
/// last two `div` and `mod`, which `DEMOS` alone does not; `the_fixed_corpus_reaches_every_mnemonic` checks it.
pub const FIXED_CORPUS: &[&str] = &[
    "1 + 2 * 3",
    "3 - 5",
    "if 2 > 1 { 10 } else { 20 }",
    "let add1 = |x| x + 1; add1(41)",
    "head(cons(7, nil))",
    "is_empty(nil)",
    "[1, 2, 3]",
    "fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(5)",
    "fn count_down(n) { let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc } count_down(4)",
    "let mut x = 1; x = x + 1; let x = x + 10; x",
    "let mut acc = 0; fn bump(n) { n + 1 } acc = bump(acc); acc = bump(acc); acc",
    "tail(cons(7, nil))",
    "let mut acc = 0; let bump = |n| { acc = acc + n; acc }; bump(1); acc",
    "if 1 != 2 { 1 } else { 0 }",
    "if 1 < 2 { 1 } else { 0 }",
    "if 1 <= 2 { 1 } else { 0 }",
    "if 1 >= 2 { 1 } else { 0 }",
    // Function-valued, so each header names a function type: between them an empty parameter list, a
    // `,`, and a function inside a `List<…>`.
    "|| 1",
    "|x, y| x + y",
    "[|f, b| if b { f(1) } else { 0 }]",
    "17 / 5",
    "17 % 5",
    // `DEMOS`'s thirteenth, after this crate's additions: it reaches `fail`, with a message holding a `,`,
    // a `;` and a `"`, the three characters the line reader must step over inside the quotes.
    r#"let x = 2; assert(x > 1, "a, b; \"c\""); x"#,
    // Signed integer programs reaching `ili`, `n2i`, `i2n`, `iadd..=imod`, and `icmpeq..=icmpge`,
    // plus `Nat`-typed programs keeping all ten `Nat` arithmetic/comparison mnemonics reached because
    // unconstrained integer literals default to `Int`.
    "let x: Int = -5; x",
    "let n: Nat = 3; int(n)",
    "let x: Int = 3; nat(x)",
    "let a: Int = 1; let b: Int = 2; a + b",
    "let a: Int = 1; let b: Int = 2; a - b",
    "let a: Int = 1; let b: Int = 2; a * b",
    "let a: Int = 7; let b: Int = 2; a / b",
    "let a: Int = 7; let b: Int = 2; a % b",
    "let a: Int = 1; let b: Int = 2; if a == b { 1 } else { 0 }",
    "let a: Int = 1; let b: Int = 2; if a != b { 1 } else { 0 }",
    "let a: Int = 1; let b: Int = 2; if a < b { 1 } else { 0 }",
    "let a: Int = 1; let b: Int = 2; if a <= b { 1 } else { 0 }",
    "let a: Int = 1; let b: Int = 2; if a > b { 1 } else { 0 }",
    "let a: Int = 1; let b: Int = 2; if a >= b { 1 } else { 0 }",
    "let a: Nat = 1; let b: Nat = 2; a + b",
    "let a: Nat = 3; let b: Nat = 5; a - b",
    "let a: Nat = 2; let b: Nat = 3; a * b",
    "let a: Nat = 17; let b: Nat = 5; a / b",
    "let a: Nat = 17; let b: Nat = 5; a % b",
    "let a: Nat = 1; let b: Nat = 2; if a != b { 1 } else { 0 }",
    "let a: Nat = 1; let b: Nat = 2; if a < b { 1 } else { 0 }",
    "let a: Nat = 1; let b: Nat = 2; if a <= b { 1 } else { 0 }",
    "let a: Nat = 1; let b: Nat = 2; if a > b { 1 } else { 0 }",
    "let a: Nat = 1; let b: Nat = 2; if a >= b { 1 } else { 0 }",
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The `tree-sitter` crate loads ABI 14, what the CLI writes when it misses `tree-sitter.json`,
    /// so only this assertion notices that drift. Above the crate's range it names the cause of what
    /// would otherwise be a bare `set_language` failure, which reads like a build error.
    #[test]
    fn abi_version_is_pinned() {
        assert_eq!(
            RXM.language().abi_version(),
            15,
            "regenerate with the pinned tree-sitter CLI 0.25.10; ABI 14 means tree-sitter.json was not picked up"
        );
    }
}
