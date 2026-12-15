//! Helpers the native crate's integration tests share.

use redextape_core::RunError;
use redextape_core::ast::Program;
use redextape_core::core::Core;
use redextape_core::desugar::desugar;
use redextape_core::language::{Language, Options, ParseFor};
use redextape_core::value::Value;

/// Parse + desugar `src` to Core, panicking on a parse error (every demo string its
/// callers pass is known-good).
pub fn core_of(src: &str) -> Core {
    core_of_in(Language::Redextape, src)
}

/// `core_of` over `src` written in `language`.
pub fn core_of_in(language: Language, src: &str) -> Core {
    let (prog, ds) = language.parse(src, ParseFor::Run);
    assert!(ds.is_empty(), "parse errors for `{src}`: {ds:?}");
    desugar(&prog.unwrap())
}

/// `src` parsed in `language` under `options`, for an oracle twin whose reference leg ran it with
/// `run_with` and the same options. The twin types and desugars this one `Program`, so its reference
/// run and this parse are its only two reads of the language, and this is where they meet.
///
/// The reference must refuse `src` when this parse does: one that ran it read `src` in another
/// language, and the legs would be compared against a value from a program the oracle never built.
/// Asserted before the parse's own assertion because a twin's test drives it in a language whose
/// front-end refuses everything, and the first assertion to fail hides every later one.
pub fn parsed_with(language: Language, options: Options, src: &str, reference: &Result<Value, RunError>) -> Program {
    let (prog, ds) = language.parse_with(src, ParseFor::Run, options);
    assert!(
        ds.is_empty() || matches!(reference, Err(RunError::Static(_))),
        "the reference ran `{src}`, which does not parse as {}: {reference:?}",
        language.label()
    );
    assert!(ds.is_empty(), "parse errors for `{src}`: {ds:?}");
    prog.unwrap()
}

/// Panics unless `f` panics at the assertion whose message starts with `at`, carrying `language`'s
/// refusal of redextape syntax. The test input parses successfully as redextape, so a read that
/// ignores the requested language will pass its own parse step. If the other leg refused the
/// program, that disagreement can still produce a panic further along in the test. Pinning the
/// assertion as well as the refusal ensures the panic came from the parse being checked.
/// The prefix is supplied by the caller because the oracle and its helpers label inputs differently.
pub fn assert_refused_at(at: &str, language: Language, f: impl FnOnce()) {
    let refusal = match language {
        Language::C => "expected a function, found",
        Language::Ml => "a top-level item is a `let`",
        Language::Redextape => unreachable!("the program is written in redextape"),
    };
    let msg = redextape_test_support::panic_message(f).expect("a program ran though its parse refuses it");
    assert!(msg.starts_with(at), "stopped somewhere other than {at:?}: {msg}");
    assert!(msg.contains(refusal), "{msg}");
}
