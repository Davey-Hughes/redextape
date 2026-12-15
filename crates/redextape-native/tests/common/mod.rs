//! Helpers the native crate's integration tests share.

use redextape_core::RunError;
use redextape_core::ast::Program;
use redextape_core::core::Core;
use redextape_core::desugar::desugar;
use redextape_core::language::{Language, ParseFor};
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

/// `src` parsed in `language`, for an oracle twin whose reference leg ran it with `run_in`. The twin types
/// and desugars this one `Program`, so its reference run and this parse are its only two reads of the
/// language, and this is where they meet.
///
/// The reference must refuse `src` when this parse does: one that ran it read `src` in another
/// language, and the legs would be compared against a value from a program the oracle never built.
/// Asserted before the parse's own assertion because a twin's test drives it in a language whose
/// front-end refuses everything, and the first assertion to fail hides every later one.
pub fn parsed(language: Language, src: &str, reference: &Result<Value, RunError>) -> Program {
    let (prog, ds) = language.parse(src, ParseFor::Run);
    assert!(
        ds.is_empty() || matches!(reference, Err(RunError::Static(_))),
        "the reference ran `{src}`, which does not parse as {}: {reference:?}",
        language.label()
    );
    assert!(ds.is_empty(), "parse errors for `{src}`: {ds:?}");
    prog.unwrap()
}

/// Panics unless `f` panics at the assertion whose message starts with `at`, carrying `language`'s
/// "not in this build yet" refusal. A test drives a twin or helper in a language whose front-end
/// refuses everything, so nothing after the first assertion that sees the refusal runs; a read that ignored the
/// language moves the panic to a later assertion whose message carries the same refusal, which is why
/// the assertion is pinned as well as the refusal.
pub fn assert_refused_at(at: &str, language: Language, f: impl FnOnce()) {
    assert_refused_with(at, &format!("the {} front-end is not in this build yet", language.label()), f);
}

/// `assert_refused_at` for a front-end that is built, whose parse refuses the program with `refusal`.
#[allow(dead_code, reason = "each test binary that includes this module uses its own subset")]
pub fn assert_refused_with(at: &str, refusal: &str, f: impl FnOnce()) {
    let msg = redextape_test_support::panic_message(f).expect("a program ran though its parse refuses it");
    assert!(msg.starts_with(at), "stopped somewhere other than {at:?}: {msg}");
    assert!(msg.contains(refusal), "{msg}");
}
