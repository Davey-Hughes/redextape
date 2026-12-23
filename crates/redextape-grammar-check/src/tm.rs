//! TM's grammar: its generated parser, its highlight queries, its capture table, and the thin
//! wrappers over `print_tm_mapped`, `print_tm_with_mapped` and `print_symbolic_mapped` that make them
//! TM's authority.
//!
//! **A `.tm` FILE HAS TWO FORMS AND THREE PRINTERS, AND EACH EMITS A CLASS SET OF ITS OWN.** A char
//! machine's file is written by `print_tm_inner`, where the header `Option` is the only difference
//! between the entry points, and a symbolic machine's by `print_symbolic_mapped`:
//!
//! | printer | header | classes | `Comment`? |
//! |---|---|---|---|
//! | `print_tm_mapped` | `None` | 7 | no |
//! | `print_tm_with_mapped` | `Some(h)` | 9 — plus `Comment` and `Ident` | yes |
//! | `print_symbolic_mapped` | always | 10 — those 9 without `Comment`, plus `Operator` and `Register` | no |
//!
//! So this module carries a corpus builder per printer, and which one a test uses decides which classes
//! that test can possibly exercise. See `printed_machine`, `printed_machine_with_header` and
//! `printed_symbolic`.
//!
//! Model the layout on `lambda.rs` — but note the shapes genuinely differ here, and that difference
//! is the point rather than drift.

use crate::grammar::{Grammar, compare_classified};
use redextape_core::Span;
use redextape_core::analysis::TokenClass;
use redextape_core::core::Core;
use redextape_core::tm::symbolic::RegTapes;
use redextape_core::tm::{EncodingKind, MachineKind, OptConfig, StageKind};
use redextape_core::ty::Ty;
use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn tree_sitter_redextape_tm() -> *const ();
}

/// Hand-written corpus, for the capture and pattern checks — NOT for the differential, whose corpus
/// is printed (`printed_machine`, `printed_machine_with_header`, `printed_symbolic`).
///
/// **EVERY ENTRY MUST PARSE UNDER `parse_tm_file`**, which `tests/tm.rs` asserts: these are hand-typed, so
/// nothing else establishes that they are TM at all. That constraint is why each carries a `tapes`
/// line, a `start` line and a reachable state rather than being a bare fragment.
///
/// Between them they reach every pattern in `queries/highlights.scm`
/// (`every_tm_query_pattern_fires_over_the_corpus`). Some patterns are reachable ONLY from a headered file, some
/// only from a REDUCED one and some only from a SYMBOLIC one, so a corpus without one of those would leave its
/// patterns at zero coverage with every other test still green.
///
/// Some entries are what no printer writes and `parse_tm_file` reads, so the differential cannot reach
/// them and they rest on this corpus plus `tree-sitter test`: the comment positions that §6.3 of
/// `docs/superpowers/specs/2026-08-20-tree-sitter-grammars-design.md` leaves outside the differential, and a
/// symbolic file whose words stand in an order or a spacing the printer does not use.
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
        "a list of functions, each of which takes and gives a function, as the result type",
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
    (
        "a string and a list of characters as result types",
        "tapes 1\nstart s\nversion 1\nencoding binary\nwidth 4\nslots 1\nresult (String) -> List<Char>\n\nstate s: accept\n",
    ),
    (
        "an Int result type",
        "tapes 1\nstart s\nversion 1\nencoding binary\nwidth 4\nslots 1\nresult Int\n\nstate s: accept\n",
    ),
    // ---- comment positions that nothing in this project's pipeline emits ----
    ("a whole-line comment", "; what this machine does\ntapes 1\nstart s\n\nstate s: accept\n"),
    // `; stack` is the third such position and it is the subtlest: unlike the other two, the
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
    // ---- symbolic files, whose printer writes no comment, one order of the lines and one spacing ----
    (
        "a comment after every kind of line of a symbolic file",
        "; doubles\nversion 3 ; v\nencoding symbolic ; e\nreg-tapes 2 ; two\narithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked ; a\nresult P<Nat> ; r\nstruct P<T> { x: T } ; d\ntapes rr shared(r0 a0) stack ; t\nstart s ; s\n\nstate s: ; first\n  ; why\n  if stack == _ and rr > 1 -> rr := rr * 2, goto t ; rule\nstate t: accept ; last\n",
    ),
    (
        "a symbolic header out of order, its shared tape spaced out",
        "tapes heap shared ( r0 rr ) box\nstart s\nresult Nat\narithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked\nreg-tapes 1\nencoding symbolic\nversion 3\nstate s: accept\n",
    ),
    (
        "a guard before its tests, moves before writes, and no space where none is needed",
        "version 3\nencoding symbolic\nreg-tapes 2\narithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked\nresult Int\ntapes rr r0 stack heap box\nstart s\nstate s:\n if(r0 +i 1)>i -3 and stack is number and box == # -> move heap R,stack := _,r0 := i2n(n2i(r0)+i 1),goto t\nif stack == _ and(r0)-> goto t\nstate t:\n",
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
/// in what it returns — use `printed_machine_with_header` for those.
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
/// `None`.
///
/// `Unary::at(8)` rather than the default width: the field width is not what this corpus is about,
/// and a program that makes a box gets states for each cell of a field, so a narrow one prints less.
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
/// A symbolic machine is `printed_symbolic`'s, at a tape per register. The rest is about a char machine's file.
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
/// **WHAT IT ACTUALLY REACHES.** Every char entry yields all nine classes. `Unary` yields ONE
/// `Comment` span (`; reg`; `Unary::init_work()` is empty, so there is no `tape 1` line) and `Binary`
/// yields TWO (`; reg`, `; work`). Tapes 2-4 — `stack`, `heap`, `box` — start empty and
/// `TmHeader::new` drops empty tapes, so `; stack`, `; heap` and `; box` are unreachable from here, as the
/// whole-line comment is.
#[must_use]
pub fn printed_machine_with_header(src: &str, kind: MachineKind) -> Option<(String, Vec<(Span, TokenClass)>)> {
    let encoding = match kind {
        MachineKind::Unary => EncodingKind::Unary,
        MachineKind::Binary => EncodingKind::Binary,
        MachineKind::Symbolic => return printed_symbolic(src, RegTapes::Auto),
    };
    let d = described(src, encoding)?;
    Some(redextape_core::tm::print_tm_with_mapped(&d.machine, &d.header))
}

/// Lower a mini-language program to a symbolic machine with `reg_tapes` register tapes and print it with its
/// classification, or `None` when the program does not type or lower.
///
/// A count below the number of registers the program names puts some of them on one tape, which is the only
/// way a lowered machine's `tapes` line lists `shared(...)`. It simulates nothing: the header needs the
/// result's type and not a run.
#[must_use]
pub fn printed_symbolic(src: &str, reg_tapes: RegTapes) -> Option<(String, Vec<(Span, TokenClass)>)> {
    let (core, result) = core_and_type(src)?;
    let program = redextape_core::tm::lower_program(&core).ok()?;
    let lowering = redextape_core::tm::symbolic::lower_for(&program, OptConfig::default(), reg_tapes).ok()??;
    Some(redextape_core::tm::symbolic::print_symbolic_mapped(&lowering.machine, &result))
}

/// `src`'s described run under `kind`, or `None` when it does not parse, type or lower: the one place
/// the two corpus builders that simulate reach `run_tm_described`.
fn described(src: &str, kind: EncodingKind) -> Option<redextape_core::tm::DescribedRun> {
    let (core, result) = core_and_type(src)?;
    redextape_core::tm::run_tm_described(&core, kind, result, redextape_core::tm::TM_DEFAULT_CAPS).ok()
}

/// `src` desugared, and the type of its result, or `None` when it does not parse or type.
pub(crate) fn core_and_type(src: &str) -> Option<(Core, Ty)> {
    let (program, _diagnostics) = redextape_core::parser::parse(src);
    let program = program?;
    let result = redextape_core::typeck::result_type(&program).ok()?;
    Some((redextape_core::desugar::desugar(&program), result))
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

/// The FIXED list of programs the headered corpus is built from, with the kind of machine each is printed
/// as. Fixed rather than generated because `printed_machine_with_header` simulates — see its doc.
///
/// **AT LEAST ONE `Binary` ENTRY IS LOAD-BEARING.** `Unary::init_work()` is empty, so a `Unary`-only
/// list would carry exactly one `Comment` span per entry and would never exercise a second `tape`
/// line at all.
///
/// The last two programs are function-valued, so their headers name function types the way `emit` writes
/// them. Every program is printed as a symbolic machine too.
pub const HEADERED_CORPUS: &[(&str, MachineKind)] = &[
    ("1 + 2", MachineKind::Unary),
    ("1 + 2", MachineKind::Binary),
    ("1 + 2", MachineKind::Symbolic),
    ("3 - 5", MachineKind::Binary),
    ("3 - 5", MachineKind::Symbolic),
    ("if 2 > 1 { 10 } else { 20 }", MachineKind::Unary),
    ("if 2 > 1 { 10 } else { 20 }", MachineKind::Symbolic),
    ("cons(1, cons(2, nil))", MachineKind::Binary),
    ("cons(1, cons(2, nil))", MachineKind::Symbolic),
    ("|x| x + 1", MachineKind::Unary),
    ("|x| x + 1", MachineKind::Symbolic),
    ("|x, y| x + y", MachineKind::Binary),
    ("|x, y| x + y", MachineKind::Symbolic),
];

/// Programs whose symbolic machine is printed at the given number of register tapes, each fewer than the
/// registers the program names, so that a real machine's `tapes` line lists `shared(...)` and its rules read,
/// write and move that tape. `HEADERED_CORPUS` prints a tape per register, which has none.
pub const SHARED_CORPUS: &[(&str, usize)] = &[
    ("fn add1(x) { x + 1 } [3, 1, 2, 5, 4].map(add1)", 2),
    ("fn fib(n) { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } } fib(10)", 2),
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
