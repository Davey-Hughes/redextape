//! The open documents, one `LineIndex` per version.
//!
//! `textDocumentSync` is `FULL`, so "update" means "replace": these files are small, and
//! incremental sync is an optimization that buys a class of bugs before it buys anything else.
//! `replace` rebuilding the `LineIndex` and, for a form that has one, the name index from scratch is
//! the honest cost of that choice.

use std::cell::OnceCell;
use std::collections::HashMap;

use crate::language::Language;
use crate::position::LineIndex;
use redextape_core::hover::{HoverAnswer, Parsed};
use redextape_core::nav::NameIndex;

/// One open document, at one version.
pub struct Document {
    /// `None` for a `languageId` this server does not serve. The document is still tracked — see
    /// `Language::from_language_id` for why answering is better than guessing.
    pub language: Option<Language>,
    pub version: i32,
    pub text: String,
    pub index: LineIndex,
    /// The name index for this version, or `None` when this server has none to give — either the
    /// form carries no index at all, or (`.rxt` only) the document is over `MAX_TOKENS` and the
    /// parser refused it before running. See `Language::nav`.
    ///
    /// **CACHED FOR THE SAME REASON `index` IS.** Both derive from `text` alone and both are
    /// invalidated by exactly one event, the `replace` below — so a rebuild per request for one and a
    /// rebuild per version for the other would be an inconsistency, not a decision. `main.rs` drives
    /// one strictly sequential message loop, so a rebuild per navigation request would block the
    /// `publishDiagnostics` queued behind it — and advertising `documentSymbolProvider` invites
    /// outline plugins to re-request on every change.
    pub nav: Option<NameIndex>,
    /// What hover reads of a source form, for this version: its parse, and the types inferred from it
    /// once a hover needs them. Made at the first hover rather than with `nav`, since most versions
    /// of a document being typed into are never hovered over.
    parsed: OnceCell<Parsed>,
}

impl Document {
    #[must_use]
    pub fn new(language_id: &str, version: i32, text: String) -> Self {
        let language = Language::from_language_id(language_id);
        let index = LineIndex::new(&text);
        let nav = language.and_then(|l| l.nav(&text));
        Document { language, version, text, index, nav, parsed: OnceCell::new() }
    }

    /// What hover says at `offset`: `Language::hover`, with a source form parsed once per version
    /// rather than once per request.
    #[must_use]
    pub fn hover(&self, offset: usize) -> Option<HoverAnswer> {
        match self.language? {
            Language::Source(l) => {
                self.parsed.get_or_init(|| Parsed::new(l, &self.text)).hover(&self.text, offset, self.nav.as_ref())
            }
            language => language.hover(&self.text, offset, self.nav.as_ref()),
        }
    }

    /// Replace the whole text. Under `FULL` sync this is the only update there is.
    ///
    /// Both derived values are rebuilt here and nowhere else, which is what makes "cached per
    /// version" true rather than aspirational. What hover keeps is dropped with them.
    pub fn replace(&mut self, version: i32, text: String) {
        self.index = LineIndex::new(&text);
        self.nav = self.language.and_then(|l| l.nav(&text));
        self.parsed = OnceCell::new();
        self.text = text;
        self.version = version;
    }
}

/// Every open document, keyed by URI string.
///
/// The key is the URI as the client spelled it, not a parsed URL. `gen-lsp-types` under default
/// features makes `Uri` a newtype over `String`, and nothing here needs a scheme, a host or a
/// path — only that the same buffer comes back under the same key.
#[derive(Default)]
pub struct Documents(HashMap<String, Document>);

impl Documents {
    pub fn open(&mut self, uri: String, language_id: &str, version: i32, text: String) {
        self.0.insert(uri, Document::new(language_id, version, text));
    }

    #[must_use]
    pub fn get(&self, uri: &str) -> Option<&Document> {
        self.0.get(uri)
    }

    /// Replace an open document's text. A URI that was never opened is left alone: a `didChange`
    /// with no `didOpen` behind it is a client bug, and inventing a document with no `languageId`
    /// would start answering questions about a file nobody described.
    pub fn replace(&mut self, uri: &str, version: i32, text: String) {
        if let Some(doc) = self.0.get_mut(uri) {
            doc.replace(version, text);
        }
    }

    pub fn close(&mut self, uri: &str) {
        self.0.remove(uri);
    }

    /// Every open document's URI, sorted, so a republish of them all goes out in one order every time.
    #[must_use]
    pub fn uris(&self) -> Vec<String> {
        let mut uris: Vec<String> = self.0.keys().cloned().collect();
        uris.sort();
        uris
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Server;
    use crate::position::Encoding;
    use serde_json::json;

    #[test]
    fn a_document_is_opened_replaced_and_closed_under_its_uri() {
        let mut docs = Documents::default();
        assert!(docs.get("file:///a.tm").is_none());

        docs.open("file:///a.tm".to_string(), "redextape_tm", 1, "tapes 1\n".to_string());
        let d = docs.get("file:///a.tm").expect("just opened");
        assert_eq!(d.language, Some(Language::Tm));
        assert_eq!(d.version, 1);
        assert_eq!(d.text, "tapes 1\n");

        docs.replace("file:///a.tm", 2, "tapes 2\n\n".to_string());
        let d = docs.get("file:///a.tm").expect("still open");
        assert_eq!(d.version, 2);
        assert_eq!(d.text, "tapes 2\n\n");
        // The index moved with the text: the new file has three line starts, the old had two.
        assert_eq!(d.index.end_position(&d.text, Encoding::Utf8), gen_lsp_types::Position::new(2, 0));

        docs.close("file:///a.tm");
        assert!(docs.get("file:///a.tm").is_none());
    }

    /// Hover parses a source form at the first request of a version and not again, answers from that
    /// parse what a fresh one answers, and a `replace` drops it with the text it was made from.
    #[test]
    fn hover_keeps_one_parse_for_each_version() {
        let language = Language::from_language_id("redextape").expect("a served form");
        let fresh = |text: &str, offset: usize| language.hover(text, offset, language.nav(text).as_ref());
        let (first, second) = ("let x = 41;\nx + 1\n", "let y = true;\n\"s\"\n");
        let mut docs = Documents::default();
        docs.open("file:///a.rxt".to_string(), "redextape", 1, first.to_string());
        assert!(docs.get("file:///a.rxt").expect("open").parsed.get().is_none(), "no hover has asked yet");

        for (version, text) in [(1, first), (2, second)] {
            docs.replace("file:///a.rxt", version, text.to_string());
            let d = docs.get("file:///a.rxt").expect("open");
            assert!(d.parsed.get().is_none(), "version {version} starts with no parse kept");
            let mut answered = 0;
            for offset in 0..=text.len() {
                assert_eq!(d.hover(offset), fresh(text, offset), "version {version} at {offset}");
                answered += usize::from(d.hover(offset).is_some());
            }
            assert!(answered > 0, "the fixture has something to hover on");
            assert!(d.parsed.get().is_some(), "and the parse that answered is kept");
        }
    }

    /// A hover asked of the server is answered from the parse the document keeps, and so leaves one there.
    #[test]
    fn a_hover_request_reads_the_parse_the_document_keeps() {
        let mut server = Server::new();
        let mut handle = |message| server.handle(serde_json::from_value(message).expect("a well-formed message"));
        let document = json!({ "uri": "file:///a.rxt", "languageId": "redextape", "version": 1, "text": "41 + 1\n" });
        handle(json!({ "jsonrpc": "2.0", "method": "textDocument/didOpen", "params": { "textDocument": document } }));
        let at = json!({ "textDocument": { "uri": "file:///a.rxt" }, "position": { "line": 0, "character": 0 } });
        let answer = handle(json!({ "jsonrpc": "2.0", "id": 1, "method": "textDocument/hover", "params": at }));
        let [crate::Outgoing::Response(answer)] = &answer[..] else { panic!("one answer: {answer:?}") };
        assert!(answer.result().is_some_and(serde_json::Value::is_object), "the number answers: {answer:?}");
        assert!(server.documents.get("file:///a.rxt").expect("open").parsed.get().is_some());
    }

    #[test]
    fn replacing_a_document_that_was_never_opened_does_nothing() {
        // A `didChange` for a URI with no `didOpen` is a client bug, not a reason to invent a
        // document with no `languageId` and start answering questions about it.
        let mut docs = Documents::default();
        docs.replace("file:///ghost.tm", 1, "tapes 1\n".to_string());
        assert!(docs.get("file:///ghost.tm").is_none());
    }

    #[test]
    fn an_unknown_language_id_is_tracked_with_no_language() {
        let mut docs = Documents::default();
        docs.open("file:///a.rs".to_string(), "rust", 1, "fn main() {}\n".to_string());
        let d = docs.get("file:///a.rs").expect("tracked anyway");
        assert_eq!(d.language, None);
        assert_eq!(d.text, "fn main() {}\n");
    }
}
