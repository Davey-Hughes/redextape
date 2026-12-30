//! redextape core: the mini-language front end, the λ and TM backends, and the shared analysis
//! layer. This crate is compiled to WASM for the web UI and reused by the CLI and LSP.
//!
//! Pipeline: lexer -> parser -> typecheck -> desugar -> Core AST, from which the reference
//! interpreter, the λ backend, and the TM backend each independently produce a `Value` (the
//! three-way oracle).

// Test code is exempt from `pedantic`, for the reason `clippy.toml` gives for the
// unwrap/expect/panic set: an assertion is a deliberate panic, and a probe that casts a `u64` step
// count to `f64` to print a ratio is not a defect. `cfg_attr` rather than a module-level attribute
// on every inline `#[cfg(test)]` module in this crate — under `--all-targets` each lib compiles
// twice, and `cfg(test)` holds only in the test-harness pass, so production warnings still surface
// from the other one.
#![cfg_attr(test, allow(clippy::pedantic))]

pub mod analysis;
pub mod ast;
pub mod binder;
pub mod capture_map;
pub mod complete;
pub mod core;
pub mod counter;
pub mod desugar;
pub mod diagnostic;
pub mod escape;
pub mod exits;
pub mod flags;
pub mod frontend;
pub mod heap;
pub mod hover;
pub mod interp;
pub mod lambda;
pub mod language;
pub mod lexer;
pub mod library;
pub mod lints;
mod mutability;
pub mod nav;
mod never;
pub mod parser;
pub mod pattern;
pub mod prelude;
pub mod printer;
pub mod rename;
pub mod sourcemap;
pub mod span;
pub mod tm;
pub mod token;
pub mod trace;
pub mod ty;
pub mod typeck;
pub mod value;
pub mod viewmodel;

pub use diagnostic::{Diagnostic, Severity};
pub use interp::RuntimeError;
pub use span::Span;

/// The library version string, used by the smoke test.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The result of static analysis: all diagnostics plus the Core AST when the program is clean.
#[derive(Debug)]
pub struct Analysis {
    pub diagnostics: Vec<Diagnostic>,
    pub core: Option<core::Core>,
}

/// What one pass of the front end makes of a program with no error-severity diagnostic.
pub struct FrontEnd {
    pub program: ast::Program,
    /// `program` desugared, with no backend's lowering made yet.
    pub prepared: sourcemap::Prepared,
    /// The type of the program's value (`typeck::result_type`).
    pub result_type: ty::Ty,
}

/// Parse, typecheck, and desugar `src`, collecting every static diagnostic. `core` is `Some` only
/// when there are no error-severity diagnostics. `analyze_in` for redextape's own syntax.
#[must_use]
pub fn analyze(src: &str) -> Analysis {
    analyze_in(language::Language::Redextape, src)
}

/// `analyze` for `src` written in `language`.
#[must_use]
pub fn analyze_in(language: language::Language, src: &str) -> Analysis {
    analyze_with(language, language::Options::default(), src)
}

/// `analyze_in`, parsing with `options`.
#[must_use]
pub fn analyze_with(language: language::Language, options: language::Options, src: &str) -> Analysis {
    let (mut diagnostics, front) = front_end_with(language, options, src);
    if let Some(front) = &front {
        diagnostics.extend(lints::check(&front.program));
    }
    Analysis { diagnostics, core: front.map(|front| front.prepared.into_core()) }
}

/// Parse `src`, infer it and desugar it, each once, for a caller that goes on to run or lower the program.
/// `None` exactly when an error is among the diagnostics, which are the parser's and inference's. The lints
/// are left to a caller that shows warnings (`lints::check` on `FrontEnd::program`), since one that prints
/// only errors would throw them away.
#[must_use]
pub fn front_end_with(
    language: language::Language,
    options: language::Options,
    src: &str,
) -> (Vec<Diagnostic>, Option<FrontEnd>) {
    let (diagnostics, clean) = check(language, options, src);
    let front = clean.map(|(program, inferred)| {
        let prepared = sourcemap::Prepared::from_inferred(&program, &inferred);
        FrontEnd { program, prepared, result_type: inferred.ty() }
    });
    (diagnostics, front)
}

/// `analyze_with`'s diagnostics and nothing else: the same list in the same order, without the
/// lowering to Core that a caller who only reports them would throw away.
#[must_use]
pub fn diagnostics_with(language: language::Language, options: language::Options, src: &str) -> Vec<Diagnostic> {
    let (mut diagnostics, clean) = check(language, options, src);
    // Lints run only on a program that is otherwise clean, here and in `analyze_with`. A file with a type
    // error does not also need to be told one of its bindings is unused — and it keeps the blast radius of
    // these rules to programs that report no other diagnostic, which is the set the tree's `is_empty()`
    // assertions are about.
    if let Some((program, _)) = &clean {
        diagnostics.extend(lints::check(program));
    }
    diagnostics
}

/// Parse `src` and infer it once: every diagnostic but the lints', and the program with that one inference
/// run when none of them is an error.
fn check(
    language: language::Language,
    options: language::Options,
    src: &str,
) -> (Vec<Diagnostic>, Option<(ast::Program, typeck::Inferred)>) {
    let (program, mut diagnostics) = language.parse_with(src, language::ParseFor::Run, options);
    let Some(program) = program else {
        return (diagnostics, None);
    };
    let inferred = typeck::infer(&program);
    diagnostics.extend_from_slice(inferred.diagnostics());
    if diagnostics.iter().any(|d| d.severity == Severity::Error) {
        return (diagnostics, None);
    }
    (diagnostics, Some((program, inferred)))
}

/// Why a `run` did not produce a value.
#[derive(Debug)]
pub enum RunError {
    /// Parse or type errors — the program never ran.
    Static(Vec<Diagnostic>),
    /// The program ran but faulted (e.g. `head` of an empty list, or the step budget).
    Runtime(RuntimeError),
}

/// End-to-end: analyze then evaluate. The convenience entry point for tests and examples.
///
/// # Errors
///
/// Returns `RunError::Static` if `src` fails to parse or typecheck — the diagnostics say why, and no
/// evaluation is attempted — or `RunError::Runtime` if evaluation itself faults (the step budget,
/// `head`/`tail` of an empty list, or any other dynamic error `interp::eval` can raise).
pub fn run(src: &str) -> Result<value::Value, RunError> {
    run_in(language::Language::Redextape, src)
}

/// `run` for `src` written in `language`.
///
/// # Errors
///
/// As `run`'s.
pub fn run_in(language: language::Language, src: &str) -> Result<value::Value, RunError> {
    run_with(language, language::Options::default(), src)
}

/// `run_in`, parsing with `options`.
///
/// # Errors
///
/// As `run`'s.
pub fn run_with(language: language::Language, options: language::Options, src: &str) -> Result<value::Value, RunError> {
    let analysis = analyze_with(language, options, src);
    match analysis.core {
        Some(core) => interp::eval(&core).map_err(RunError::Runtime),
        None => Err(RunError::Static(analysis.diagnostics)),
    }
}

/// Format `src`: parse it and print it back canonically. The formatter is exactly `print ∘ parse`
/// (spec §7.2), so nothing about the input's layout is preserved except its comments and its blank
/// lines, both of which are trivia the printer places by rule.
///
/// # Errors
///
/// Returns the parse diagnostics when `src` does not parse. There is no partial format: a file that
/// does not parse is returned untouched to the caller, which is the only safe thing to do with it.
pub fn format(src: &str) -> Result<String, Vec<Diagnostic>> {
    format_with_width(src, printer::MAX_WIDTH)
}

/// `format`, to a chosen line budget.
///
/// # Errors
///
/// The parse diagnostics when `src` does not parse — identical to `format`, which is this at
/// `printer::MAX_WIDTH`.
pub fn format_with_width(src: &str, width: usize) -> Result<String, Vec<Diagnostic>> {
    format_rxt(src, width)
}

/// `format_with_width` for `src` written in `language`, or `None` for a language with no printer.
///
/// Formatting is redextape's alone: the rxC and rxML front-ends parse and report, and print
/// nothing back. It keeps `parse_full` rather than the dispatcher because the printer needs trivia.
#[must_use]
pub fn format_in(language: language::Language, src: &str, width: usize) -> Option<Result<String, Vec<Diagnostic>>> {
    match language {
        language::Language::Redextape => Some(format_rxt(src, width)),
        language::Language::C | language::Language::Ml => None,
    }
}

/// Redextape's formatter: what `format_in` answers for redextape and `format_with_width` returns. A
/// function of its own so `format_with_width` holds no arm for `format_in`'s `None`, which it could
/// only meet with a panic, and no library path may panic.
fn format_rxt(src: &str, width: usize) -> Result<String, Vec<Diagnostic>> {
    let (parsed, diagnostics) = parser::parse_full(src);
    match parsed {
        Some(p) => Ok(printer::print_with_width(&p, width)),
        None => Err(diagnostics),
    }
}

/// `n` with a comma between every three digits: `6100000` reads `6,100,000`.
///
/// **FOR THE COUNTS THE APP WRITES INTO A MESSAGE A PANE SHOWS**, beside lines the pane composes itself with
/// `web/src/format.ts`'s `n`, which groups the same way; a raw `11571215` next to `241,666 steps` reads as a
/// different kind of number. It lives in the core so a count the core writes into a reason, such as the λ lowering's
/// ceiling, is grouped as that `n` groups.
#[must_use]
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

#[cfg(test)]
mod grouped_tests {
    use super::grouped;

    /// Commas every three digits from the right, and none in a number of three digits or fewer.
    #[test]
    fn grouped_puts_a_comma_between_every_three_digits() {
        let cases = [
            (0, "0"),
            (7, "7"),
            (999, "999"),
            (1_000, "1,000"),
            (241_666, "241,666"),
            (6_100_000, "6,100,000"),
            (11_571_215, "11,571,215"),
            (u64::MAX, "18,446,744,073,709,551,615"),
        ];
        for (n, want) in cases {
            assert_eq!(grouped(n), want);
        }
    }
}

#[cfg(test)]
mod smoke_tests {
    use super::*;

    #[test]
    fn version_is_exposed() {
        assert_eq!(VERSION, "0.0.0");
    }

    #[test]
    fn format_returns_canonical_text_or_the_diagnostics_that_stopped_it() {
        assert_eq!(format("let  x=1;x").expect("formats"), "let x = 1;\nx\n");
        let err = format("let x = ;").expect_err("does not parse");
        assert!(!err.is_empty(), "and says why");
    }
}

#[cfg(test)]
mod api_tests {
    use super::*;

    #[test]
    fn analyze_reports_parse_errors_with_spans() {
        let src = "(1 + 2";
        let a = analyze(src);
        assert!(a.core.is_none());
        let d = a.diagnostics.iter().find(|d| d.message.contains(')')).expect("the missing `)` must be reported");
        assert_eq!(d.span, Span::new(6, 6));
        assert_eq!(
            a.diagnostics.iter().filter(|d| d.message.contains(')')).count(),
            1,
            "duplicate diagnostics for the same missing `)`: {:?}",
            a.diagnostics
        );
    }

    #[test]
    fn analyze_reports_every_parse_error_not_just_the_first() {
        // Asserted on the path a user actually travels: `analyze` -> `parser::parse` -> `parse_full` ->
        // `parse_inner`, which is also what `Language::diagnostics` in redextape-lsp calls through.
        // `parser::parse_recovering` has no caller outside this crate's own tests — navigation ships
        // through `parse_for_nav` instead — so pinning the multi-error behaviour there alone would leave
        // the shipping path unverified.
        //
        // Every character here lexes cleanly — no lexer diagnostic can satisfy this assertion in its place.
        // Three statements each fail to parse at their empty `;`, and `analyze` must report all three, not
        // just the first.
        let src = "let a = ; let b = 1; let c = ; let d = 2; let e = ;";
        let a = analyze(src);
        assert!(a.core.is_none(), "a file with parse errors must produce no Core");
        assert_eq!(a.diagnostics.len(), 3, "one diagnostic per broken statement: {:?}", a.diagnostics);
    }

    #[test]
    fn analyze_reports_type_errors() {
        let a = analyze("1 + true");
        assert!(a.core.is_none());
        assert!(a.diagnostics.iter().any(|d| d.message.contains("Int")));
    }

    #[test]
    fn analyze_succeeds_on_valid_program() {
        let a = analyze("let x = 1; x + 2");
        assert!(a.diagnostics.is_empty());
        assert!(a.core.is_some());
    }

    /// Inference is most of the front end's work, so a pass reads its diagnostics, its types and what it
    /// lowers by from one run, and a caller that wants only the diagnostics pays for no lowering.
    #[test]
    fn a_front_end_pass_infers_once_and_lowers_only_for_a_caller_that_reads_the_core() {
        let counts = || (typeck::INFERENCES.with(std::cell::Cell::get), desugar::LOWERINGS.with(std::cell::Cell::get));
        let spent = |(inferred, lowered): (usize, usize)| (counts().0 - inferred, counts().1 - lowered);
        let (language, options) = (language::Language::Redextape, language::Options::default());
        let src = "enum E { A, B(Nat) } fn f(e) { match e { E::A => 0, E::B(n) => n } } let x = 40; f(E::B(x)) + 2";
        let before = counts();
        let (diagnostics, front) = front_end_with(language, options, src);
        assert_eq!(spent(before), (1, 1), "front_end_with");
        assert!(diagnostics.is_empty(), "diags: {diagnostics:?}");
        assert_eq!(front.expect("a clean program").result_type, ty::Ty::Nat);
        let before = counts();
        assert!(analyze(src).core.is_some());
        assert_eq!(spent(before), (1, 1), "analyze");
        let before = counts();
        assert!(diagnostics_with(language, options, src).is_empty());
        assert_eq!(spent(before), (1, 0), "diagnostics_with");
    }

    /// What the callers of one shared inference run read is what the paths that infer for themselves answer:
    /// the diagnostics, with a Core or without one, the result type, the Core and its spans. Each source is
    /// here for the errors and warnings counted beside it, and rxML is read in both currying modes.
    #[test]
    fn the_shared_inference_run_changes_no_diagnostic_and_no_core() {
        use language::{Currying, Language, Options};
        let rxt = [
            (0, 0, "let x = 1; x + 2"),
            (0, 1, "let mut x = 1; x + 1"),
            (0, 0, "struct P { x: Nat, y: Bool } let p = P { x: 1, y: true }; p == p"),
            (0, 0, "enum E { A, B(Nat) } fn f(e) { match e { E::A => 0, E::B(n) => n } } f(E::B(2))"),
            (0, 0, "fn f(xs) { for x in xs { if x == \"a\" { return true; } } false } f([\"a\", \"b\"])"),
            (1, 0, "1 + true"),
            (2, 0, "(1 + true, nope)"),
            (1, 0, "let x = ;"),
        ];
        let rxc = [
            (0, 0, "nat twice(nat n) { return n * 2; } nat main() { return twice(3); }"),
            (0, 0, "struct P { nat x; bool y; }; nat main() { struct P p = {.x = 1, .y = true}; return p.x; }"),
            (0, 1, "nat main() { nat unused = 1; return 2; }"),
            (2, 0, "nat main() { nat x = true; return nope; }"),
            (1, 0, "nat main() { return 1 }"),
        ];
        let rxml = [
            (0, 0, "let add a b = a + b let inc = add 1 let main = inc 2"),
            (0, 0, "type t = A | B of int let f e = match e with A -> 0 | B n -> n let main = f (B 2) = 2"),
            (0, 1, "let main = let unused = 1 in 2"),
            (2, 0, "let main = (1 + true, nope)"),
            (1, 0, "let main = "),
        ];
        let all_at_once = Options { currying: Currying::AllAtOnce };
        for (language, options, sources) in [
            (Language::Redextape, Options::default(), &rxt[..]),
            (Language::C, Options::default(), &rxc),
            (Language::Ml, Options::default(), &rxml),
            (Language::Ml, all_at_once, &rxml),
        ] {
            for &(errors, warnings, src) in sources {
                let (program, mut reported) = language.parse_with(src, language::ParseFor::Run, options);
                if let Some(program) = &program {
                    reported.extend(typeck::typecheck(program));
                    assert_eq!(typeck::result_type(program).err().unwrap_or_default(), reported, "{src}");
                }
                let clean = program.filter(|_| reported.is_empty());
                let lints = clean.as_ref().map(lints::check).unwrap_or_default();
                assert_eq!((reported.len(), lints.len()), (errors, warnings), "{src}: {reported:?} {lints:?}");

                let (diagnostics, front) = front_end_with(language, options, src);
                assert_eq!(diagnostics, reported, "{src}");
                let shared = front.map(|front| {
                    let lowered = format!("{:?} {:?}", front.prepared.core(), front.prepared.spans());
                    (lowered, front.result_type, front.program.curried)
                });
                let own = clean.as_ref().map(|program| {
                    let (core, spans) = desugar::desugar_mapped(program);
                    (format!("{core:?} {spans:?}"), typeck::result_type(program).unwrap(), program.curried)
                });
                assert_eq!(shared, own, "{src}");

                let analysis = analyze_with(language, options, src);
                let own = clean.as_ref().map(|program| format!("{:?}", desugar::desugar(program)));
                assert_eq!(analysis.core.map(|core| format!("{core:?}")), own, "{src}");
                let all = [reported, lints].concat();
                assert_eq!(analysis.diagnostics, all, "{src}");
                assert_eq!(diagnostics_with(language, options, src), all, "{src}");
            }
        }
    }

    /// `Prepared::from_inferred` holds what `from_program` holds, and infers nothing to build it.
    #[test]
    fn a_prepared_program_built_from_an_inference_run_infers_no_more() {
        let runs = || typeck::INFERENCES.with(std::cell::Cell::get);
        let program = parser::parse("fn f(n) { n + 1 } f(2) == 3").0.expect("parses");
        let inferred = typeck::infer(&program);
        let before = runs();
        let shared = sourcemap::Prepared::from_inferred(&program, &inferred);
        assert_eq!(runs(), before);
        let own = sourcemap::Prepared::from_program(&program);
        assert_eq!(format!("{:?}", shared.core()), format!("{:?}", own.core()));
        assert_eq!(shared.spans(), own.spans());
    }

    #[test]
    fn run_returns_value_for_valid_program() {
        assert_eq!(run("let x = 40; x + 2").unwrap(), value::Value::Int(42));
    }

    #[test]
    fn run_returns_static_errors_for_invalid_program() {
        match run("1 + true") {
            Err(RunError::Static(ds)) => assert!(!ds.is_empty()),
            other => panic!("expected static error, got {other:?}"),
        }
    }

    #[test]
    fn run_returns_runtime_error_for_head_of_empty() {
        match run("head(nil)") {
            Err(RunError::Runtime(e)) => assert!(e.message.contains("empty list")),
            other => panic!("expected runtime error, got {other:?}"),
        }
    }

    #[test]
    fn deep_binary_chain_is_a_diagnostic_not_a_stack_overflow() {
        // A `1 + 1 + ...` chain nested well above the typechecker's depth guard must surface as a
        // Diagnostic (with `core: None`), never a native typecheck stack overflow.
        let src = format!("1{}", " + 1".repeat(5000));
        let a = analyze(&src);
        assert!(a.core.is_none());
        assert!(a.diagnostics.iter().any(|d| d.message.contains("nested too deeply")), "diags: {:?}", a.diagnostics);
    }
}

/// Each of the three recursively-owned types (`Core`, `Expr`, `Value`) is torn down by a
/// hand-written iterative `Drop`, so dropping a tree tens of thousands of nodes deep uses bounded
/// stack instead of aborting the process (SIGABRT) via recursive `drop_in_place`.
///
/// The `.cargo/config.toml` `RUST_MIN_STACK = 32 MiB` means the default test threads are far too
/// large to overflow at these depths — so each test runs on an EXPLICIT 512 KiB thread that a naive
/// recursive drop of the same tree WOULD overflow (a plain 40 000-deep `Box` cons list
/// aborts a 512 KiB thread). Each test building its tree without overflowing and then joining
/// cleanly proves the iterative teardown works; a regression would abort the whole test process.
///
/// Depth 40 000 is within the token/step limits (`~80 001 < MAX_TOKENS = 100 000`; the `while` loop
/// is `O(1)` eval depth so `MAX_EVAL_DEPTH` never trips). Each test isolates the target type's
/// build+drop from any deep-recursive analysis pass that would itself overflow 512 KiB:
///   - Core  via `analyze` (parse/typecheck/desugar of a list literal are all shallow-iterative),
///     NOT `run`, because evaluating the deep `cons`-`Apply` spine needs several MiB to reach the
///     `MAX_EVAL_DEPTH` guard.
///   - Expr  via `parser::parse` (an iterative left-nested build), NOT `analyze`, because
///     typecheck's own depth guard recurses to `MAX_TYPE_DEPTH = 1500`, overflowing 512 KiB before
///     the drop is ever reached.
///   - Value via `run` of a `while` loop (`O(1)` eval depth), whose deep runtime `Cons` list is
///     dropped when the environment tears down as `eval` returns.
#[cfg(test)]
mod drop_tests {
    /// Deep `Core` (`Box`/`Vec` cons-`Apply` spine from a big list literal): built by `analyze`,
    /// dropped when the returned `Analysis` drops.
    #[test]
    fn dropping_deep_core_tree_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                let src = format!("[{}]", vec!["1"; 40_000].join(", "));
                let a = crate::analyze(&src); // builds the deep Core...
                assert!(a.core.is_some(), "expected a clean list literal to desugar");
                drop(a); // ...and tears it down iteratively here.
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Deep `Expr` (left-nested `Binary` chain): built by the parser, dropped when the returned
    /// `Program` drops.
    #[test]
    fn dropping_deep_expr_tree_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                let src = format!("1{}", " + 1".repeat(40_000));
                let (program, _diags) = crate::parser::parse(&src); // builds the deep Expr...
                assert!(program.is_some(), "expected the binary chain to parse");
                drop(program); // ...and tears it down iteratively here.
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Deep `Value` (runtime `Cons` list): built by the interpreter in a `while` loop and dropped
    /// when the environment holding it tears down as `run` returns.
    #[test]
    fn dropping_deep_value_list_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                let src = "let mut xs = nil; let mut i = 0; while i < 40000 { xs = cons(i, xs); i = i + 1; } i";
                let _ = crate::run(src); // building + dropping the deep list must not overflow.
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A block expression carrying `fn`/`while`/expr statements exercises the iterative-drop
    /// teardown for every `Stmt` kind (`take_stmt_children`) when the parsed `Program` drops.
    #[test]
    fn dropping_block_with_statements_tears_down_cleanly() {
        let src = "{ fn g() { 0 } let mut x = 0; while x > 5 { x = x + 1; } g(); g() }";
        let (program, diags) = crate::parser::parse(src);
        assert!(diags.is_empty(), "diags: {diags:?}");
        assert!(program.is_some());
        drop(program); // exercises take_stmt_children's Fn/While/expr-statement arms
    }

    /// `Core::LetRecGroup` is the highest-risk arm of `take_core_children`: a binding group's
    /// children live in TWO places — every binding's VALUE (an unboxed `Core` inside a `Vec`, not a
    /// `Box<Core>`) and the `body`. Missing either one means the compiler's own field drop-glue (which
    /// runs after our custom `drop()` returns) recurses into that un-unlinked child via a genuine Rust
    /// function call instead of our explicit worklist — and if that child is another `LetRecGroup`
    /// down a long chain, each level adds one more native stack frame until it overflows. It is built
    /// directly here, the same way `interp.rs`'s own unit test does.
    /// Two chains, so each half of the invariant is independently falsifiable: chaining through
    /// `body` (bindings shallow) would only catch a forgotten `body`; chaining through a binding's
    /// VALUE (body shallow) would only catch a forgotten bindings-vec drain.
    #[test]
    fn dropping_deep_letrecgroup_chain_through_body_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                use crate::core::{Core, NodeGen};
                let mut g = NodeGen::default();
                let mut acc = Core::Nat(g.fresh(), 0);
                for _ in 0..40_000 {
                    let bindings =
                        vec![("f".to_string(), Core::Nat(g.fresh(), 0)), ("g".to_string(), Core::Nat(g.fresh(), 0))];
                    acc = Core::LetRecGroup(g.fresh(), bindings, Box::new(acc)); // chain via body
                }
                drop(acc); // must tear down iteratively, not recurse 40,000 deep.
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// The binding-value half of the pair: bindings deep, `body` shallow. Its twin above carries
    /// the shared reason for building two chains rather than one; this one is what makes a
    /// forgotten bindings-vec drain falsifiable.
    #[test]
    fn dropping_deep_letrecgroup_chain_through_a_binding_value_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                use crate::core::{Core, NodeGen};
                let mut g = NodeGen::default();
                let mut acc = Core::Nat(g.fresh(), 0);
                for _ in 0..40_000 {
                    // chain via the binding's VALUE this time; the body is a shallow leaf.
                    acc = Core::LetRecGroup(g.fresh(), vec![("f".to_string(), acc)], Box::new(Core::Nat(g.fresh(), 0)));
                }
                drop(acc);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Deep `LambdaTerm` via a right-nested `Abs` chain: exercises the `Abs` arm of `LambdaTerm`'s
    /// `Drop` — both of them, the root unlink and the worklist descent.
    ///
    /// `term.rs` gives `LambdaTerm` the same hand-written iterative `Drop` the types above have.
    ///
    /// Built with an iterative loop, not a recursive helper: the build must not be what overflows.
    #[test]
    fn dropping_deep_lambda_abs_chain_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                use crate::lambda::term::{abs, var};
                let mut acc = var(0);
                for _ in 0..40_000 {
                    acc = abs("x", acc);
                }
                drop(acc); // must tear down iteratively, not recurse 40,000 deep.
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Deep `LambdaTerm` via a left-nested `App` chain: exercises the `App` arm of `LambdaTerm`'s
    /// `Drop`, which unlinks TWO children rather than one. This is the left-nested half of a pair — the same
    /// device the `LetRecGroup` pair above uses — so it is falsifiable only for a forgotten `f`;
    /// its twin below (deep via `a`) is what makes a forgotten `a` falsifiable too.
    #[test]
    fn dropping_deep_lambda_app_chain_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                use crate::lambda::term::{app, var};
                let mut acc = var(0);
                for _ in 0..40_000 {
                    acc = app(acc, var(1)); // chain via the LEFT child; the right is a shallow leaf.
                }
                drop(acc);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// The right-nested twin: deep via `a`, with `f` a shallow leaf. The `App` arm unlinks TWO
    /// children, so it needs TWO chains, and without this one the pair is not the device the test
    /// above claims it is.
    ///
    /// Concretely: a destructor that unlinked `f` and forgot `a` would leave `a` to the
    /// compiler's recursive drop glue — which is O(1) when `a` is always `var(1)`, so the left-nested
    /// test PASSES with that half broken.
    #[test]
    fn dropping_deep_lambda_app_chain_through_the_argument_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                use crate::lambda::term::{app, var};
                let mut acc = var(0);
                for _ in 0..40_000 {
                    acc = app(var(1), acc); // chain via the RIGHT child; the left is a shallow leaf.
                }
                drop(acc);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Deep `LambdaTerm` where EVERY child is SHARED: each level is `App(c, c)` over one allocation.
    ///
    /// Under `Box` this term is a tree of 2^40,000 nodes and could not be built, but `subst` installs the
    /// substituted argument at every occurrence as a refcount bump, so a node holding two handles to the same
    /// child is the ordinary product of reducing `(\x. x x) M`, and iterating that nests it.
    ///
    /// THE THREE CHAINS ABOVE CANNOT CATCH WHAT THIS CATCHES. In each of them every child is uniquely
    /// owned, so a destructor that unlinked only uniquely-owned children — leaving shared ones to the
    /// compiler's glue on the reasoning that a decrement frees nothing — passes all three. Here it
    /// overflows: at each level the glue's SECOND decrement is the one that reaches zero, and the free
    /// it triggers recurses into the next level through drop glue rather than through the worklist.
    /// `Drop` maintains the invariant that prevents it: unlink ALL children, so the handle that
    /// finally reaches zero does so inside the loop.
    #[test]
    fn dropping_deep_lambda_shared_child_chain_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                use crate::lambda::term::{app, var};
                let mut acc = var(0);
                for _ in 0..40_000 {
                    acc = app(acc.clone(), acc); // BOTH children are the same allocation.
                }
                drop(acc);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A deep chain SHARED partway down — the failure mode `Rc` introduces and `Box` could not have.
    /// The walk must stop unlinking where the strong count exceeds one and merely decrement, without
    /// either corrupting the still-live `keep` or falling back to a recursive teardown of the rest.
    ///
    /// THIS IS A DIFFERENT SHAPE FROM `dropping_deep_lambda_shared_child_chain_does_not_overflow`
    /// ABOVE, and deliberately so — do not fold one into the other. That test shares at EVERY level
    /// and everything dies together in one `drop`; it cannot catch a corrupted survivor because
    /// nothing survives. Here sharing is at exactly ONE interior node — the top of `keep`'s chain —
    /// unique above it (in `outer`'s own 20,000 "y" levels) and unique below it (in `keep`'s 20,000
    /// "x" levels), and `outer` is dropped while `keep` is still alive, so the shared node IS shared
    /// at teardown time. The property only this test can catch is non-corruption of a survivor: after
    /// `drop(outer)`, `keep` must still be a valid, fully intact 20,000-deep term.
    ///
    /// That check has to be more than "did not crash", and what it does and does not distinguish is
    /// worth being exact about. `Drop` contains no `unsafe`, so "corrupted" here cannot mean torn or
    /// freed memory: `Rc` will not hand out an owned `Node` while another handle holds it, and code
    /// that tries to force one does not compile. What the depth assert distinguishes is a
    /// STRUCTURAL LOGIC bug — a walk that unlinked a shared child anyway would leave `keep` TRUNCATED
    /// at the shared node — from a run that merely did not crash. Walking and counting the spine
    /// BEFORE `keep` is dropped is what turns that into a failed assertion here, rather than a silently
    /// shortened term that tears down fine at the second `drop`.
    ///
    /// Two drops, in this order on purpose: the outer chain goes first while `keep` is still alive
    /// (so the shared node IS shared at teardown time — the whole point), then `keep` goes, which is
    /// itself a 20,000-deep uniquely-owned teardown.
    #[test]
    fn dropping_a_deep_chain_shared_partway_down_does_not_overflow() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                use crate::lambda::term::{Node, abs, var};
                let mut keep = var(0);
                for _ in 0..20_000 {
                    keep = abs("x", keep);
                }
                let mut outer = keep.clone(); // strong count 2 at this node
                for _ in 0..20_000 {
                    outer = abs("y", outer);
                }
                drop(outer); // must stop at the shared node, not recurse past it

                // Observe that `keep` survived intact, rather than merely not crashing: walk its
                // spine iteratively and count the levels.
                let mut depth = 0u32;
                let mut cur = &keep;
                loop {
                    match cur.node() {
                        Node::Abs(_, body) => {
                            depth += 1;
                            cur = body;
                        }
                        Node::Var(_) => break,
                        Node::App(..) => panic!("keep should be a pure Abs chain over a Var leaf"),
                    }
                }
                assert_eq!(depth, 20_000, "keep must still be a fully intact 20,000-deep chain");

                drop(keep); // now uniquely owned again; tears down iteratively
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
