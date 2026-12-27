//! Spanned diagnostics. Malformed user input turns into these — the front end never panics on it.

use crate::span::Span;

// SERIALIZED FOR THE SAME REASON `Span` AND `TokenClass` ARE, and by the same one-line mechanism: a
// consumer across a serialization boundary needs these, and a second copy of the same shape declared
// on the far side is drift waiting to happen. `redextape-wasm`'s `compile` returns diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Diagnostic {
    pub span: Span,
    pub severity: Severity,
    pub message: String,
}

impl Diagnostic {
    pub fn error(span: Span, message: impl Into<String>) -> Self {
        Diagnostic { span, severity: Severity::Error, message: message.into() }
    }

    /// A `Severity::Warning` diagnostic. Warnings never block compilation: `analyze` sets `core` from
    /// the presence of an ERROR, so a program that only warns still desugars, runs, and lowers.
    pub fn warning(span: Span, message: impl Into<String>) -> Self {
        Diagnostic { span, severity: Severity::Warning, message: message.into() }
    }
}

/// Diagnostics past which the lexer of each language, the rxML parser and the parser of either form of `.tm` file
/// only count them, as the redextape and rxC parsers do. In a `.tm` file one wrong `tapes` line is an error on every
/// rule.
pub(crate) const MAX_REPORTED_DIAGNOSTICS: usize = 100;

/// What `Reported::finish` calls the errors of a lexer, and those of a parser.
pub(crate) const LEX_ERRORS: &str = "character and literal errors";
pub(crate) const PARSE_ERRORS: &str = "parse errors";

/// The diagnostics of one lex or parse. Every one is counted and the first `MAX_REPORTED_DIAGNOSTICS` are kept, so
/// whether there was any never depends on the cap.
#[derive(Default)]
pub(crate) struct Reported {
    pub(crate) kept: Vec<Diagnostic>,
    count: usize,
}

impl Reported {
    pub(crate) fn push(&mut self, d: Diagnostic) {
        self.count += 1;
        if self.count <= MAX_REPORTED_DIAGNOSTICS {
            self.kept.push(d);
        }
    }

    pub(crate) fn extend(&mut self, ds: impl IntoIterator<Item = Diagnostic>) {
        ds.into_iter().for_each(|d| self.push(d));
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The diagnostics kept, then one at the end of `src` that counts the rest as `what`.
    pub(crate) fn finish(mut self, src: &str, what: &str) -> Vec<Diagnostic> {
        if let Some(n) = self.count.checked_sub(MAX_REPORTED_DIAGNOSTICS).filter(|n| *n > 0) {
            let end = Span::new(src.len(), src.len());
            self.kept.push(Diagnostic::error(end, format!("{n} further {what} not reported")));
        }
        self.kept
    }
}

/// Recover the source spelling of a binder renamed to `name$N` by lowering. Generated names that
/// start with `$` have no source spelling and are left intact.
pub(crate) fn source_name(name: &str) -> &str {
    match name.rsplit_once('$') {
        Some((src, id)) if !src.is_empty() && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => src,
        _ => name,
    }
}
