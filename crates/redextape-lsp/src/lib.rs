//! `redextape-lsp` — the pure half.
//!
//! **THE SPLIT BETWEEN THIS FILE AND `main.rs` IS NOT STYLISTIC, AND IT BUYS TWO THINGS.**
//!
//! It is what makes the workspace's 90% line-coverage merge gate reachable with a new crate in the
//! tree: `Server::handle` is a function from one client message and the server's state to the
//! messages that go back, so a test constructs a message and asserts on what comes out — no
//! process spawn, no stdio, no threads, no sleeping, no timing.
//!
//! And it is what keeps the web phase possible: `redextape-lsp-wasm` wraps this crate for the browser's
//! language-server worker. `Server::handle` is pure over `gen-lsp-types` structs, which are plain serde
//! types, so a wasm caller drives the identical code. `lsp-server`'s threads and channels — the part
//! that cannot compile to wasm — live in `main.rs` and nowhere else. That the JSON-RPC envelope types
//! come from `gen_lsp_types::json_rpc` rather than from `lsp-server` is what makes "nowhere else"
//! achievable without hand-writing a second copy of a shape defined elsewhere.

pub mod document;
pub mod language;
mod outline;
pub mod position;

use std::collections::HashMap;

use gen_lsp_types::json_rpc::{Error, Id, RequestObject, ResponseObject};
use gen_lsp_types::{
    BaseSymbolInformation, Contents, Definition, DefinitionParams, DefinitionProvider, DefinitionRequest,
    DefinitionResponse, DiagnosticSeverity, DidChangeTextDocumentParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, DocumentFormattingParams, DocumentFormattingProvider, DocumentFormattingRequest,
    DocumentSymbol, DocumentSymbolParams, DocumentSymbolProvider, DocumentSymbolRequest, DocumentSymbolResponse,
    ErrorCodes, Hover, HoverParams, HoverProvider, HoverRequest, InitializeParams, InitializeRequest, InitializeResult,
    Location, LspErrorCodes, MarkupContent, MarkupKind, Position, PrepareRenameParams, PrepareRenamePlaceholder,
    PrepareRenameRequest, PublishDiagnosticsNotification, PublishDiagnosticsParams, Range, ReferenceParams,
    ReferencesProvider, ReferencesRequest, RenameOptions, RenameParams, RenameProvider, RenameRequest,
    ServerCapabilities, ServerInfo, ShutdownRequest, SymbolInformation, TextDocumentContentChangeEvent,
    TextDocumentPositionParams, TextDocumentSync, TextDocumentSyncKind, TextEdit, WorkspaceEdit,
};
use gen_lsp_types::{
    CompletionItem, CompletionItemKind, CompletionOptions, CompletionParams, CompletionRequest, CompletionResponse,
};
use redextape_core::complete::ItemKind;
use redextape_core::language::{Currying, Options};
use redextape_core::nav::NameIndex;
use redextape_core::rename::Form;

use crate::document::Documents;
use crate::outline::{OutlineNode, outline};
use crate::position::Encoding;

/// One message the server sends because of one message from the client.
///
/// **A `handle(&mut self, Request) -> Response` SHAPE CANNOT CARRY DIAGNOSTICS.**
/// `textDocument/publishDiagnostics` is a server-to-client notification with no request behind it,
/// and the messages that produce it — `didOpen`, `didChange` — are notifications too, so neither the
/// input nor the output of that signature has a place for that traffic; this enum gives it one.
/// `handle` is still a pure function of the client's message and the server's state, which is the
/// property the split from `main.rs` is for.
#[derive(Debug, PartialEq)]
pub enum Outgoing {
    /// An answer to a request, carrying the request's id.
    Response(ResponseObject),
    /// A server-to-client notification, carrying no id. `RequestObject` is the JSON-RPC envelope
    /// for both, distinguished by whether the id is present.
    Notification(RequestObject),
}

/// The language server, and all of its state.
pub struct Server {
    documents: Documents,
    /// Whether the client said it understands `DocumentSymbol[]`, from
    /// `textDocument.documentSymbol.hierarchicalDocumentSymbolSupport`.
    ///
    /// **THE PROTOCOL MAKES THIS THE PRECONDITION FOR THE RICHER RESPONSE, NOT A PREFERENCE.**
    /// `false` until `initialize` says otherwise, which is both the protocol's default and the
    /// right answer for the window in which nothing has been negotiated — the same rule
    /// `encoding` follows.
    hierarchical_symbols: bool,
    /// Whether the client listed `markdown` in `textDocument.hover.contentFormat`.
    ///
    /// Negotiated exactly as `hierarchical_symbols` is, and for the same reason: the client says what
    /// it can render and the server renders that, rather than both guessing. The web client advertises
    /// plaintext, which is what lets `web/` hold no markdown renderer for a tooltip.
    hover_markdown: bool,
    /// Settled by `initialize`. `Utf16` until then, which is the protocol's default and the right
    /// answer for the window in which no negotiation has happened.
    encoding: Encoding,
    /// How an rxML document's diagnostics lower a function of several parameters: `ml.currying` in
    /// `initializationOptions`, then in each `workspace/didChangeConfiguration`'s `settings`. Curried
    /// when missing or unreadable. Hover, definitions, references, the outline
    /// and the names a rename finds keep the curried parse.
    currying: Currying,
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

impl Server {
    #[must_use]
    pub fn new() -> Self {
        Server {
            documents: Documents::default(),
            hierarchical_symbols: false,
            hover_markdown: false,
            encoding: Encoding::Utf16,
            currying: Currying::Curried,
        }
    }

    /// The encoding settled by `initialize`.
    #[must_use]
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// Answer one message from the client.
    ///
    /// A request always produces exactly one response — a client that gets none waits forever. A
    /// notification produces zero or more notifications and never a response, because there is no
    /// id to answer to.
    pub fn handle(&mut self, msg: RequestObject) -> Vec<Outgoing> {
        let (method, id, params) = msg.into_parts();
        let params = params.unwrap_or(serde_json::Value::Null);
        match (method.as_str(), id) {
            ("initialize", Some(id)) => vec![self.initialize(id, params)],
            // ANSWERED HERE, AND UNREACHABLE FROM THE BINARY. `main.rs` calls
            // `Connection::handle_shutdown` before it dispatches, and that helper answers the
            // request itself, so no `shutdown` ever arrives at this arm over stdio — see that
            // file's module doc. The arm is for the OTHER caller this file's own doc argues for: a
            // wasm driver has no `lsp-server` and no `handle_shutdown`, and a request that gets no
            // answer is a client that waits forever.
            ("shutdown", Some(id)) => {
                vec![Outgoing::Response(ResponseObject::from_success::<ShutdownRequest>(id, ()))]
            }
            ("textDocument/didOpen", None) => self.did_open(params),
            ("textDocument/didChange", None) => self.did_change(params),
            ("textDocument/didClose", None) => self.did_close(params),
            ("workspace/didChangeConfiguration", None) => self.did_change_configuration(&params),
            ("textDocument/formatting", Some(id)) => vec![self.formatting(id, params)],
            ("textDocument/definition", Some(id)) => vec![self.definition(id, params)],
            ("textDocument/hover", Some(id)) => vec![self.hover(id, params)],
            ("textDocument/references", Some(id)) => vec![self.references(id, params)],
            ("textDocument/documentSymbol", Some(id)) => vec![self.document_symbol(id, params)],
            ("textDocument/prepareRename", Some(id)) => vec![self.prepare_rename(id, params)],
            ("textDocument/rename", Some(id)) => vec![self.rename(id, params)],
            ("textDocument/completion", Some(id)) => vec![self.completion(id, params)],
            (_, Some(id)) => vec![Outgoing::Response(ResponseObject::from_error(
                id,
                Error {
                    code: ErrorCodes::MethodNotFound,
                    message: format!("redextape-lsp does not serve {method}"),
                    data: None,
                },
            ))],
            // `initialized` and `exit` land here along with every notification this server does
            // not recognise: a notification carries no id, so there is never a response to send.
            (_, None) => Vec::new(),
        }
    }

    fn initialize(&mut self, id: Id, params: serde_json::Value) -> Outgoing {
        // A client whose `initialize` params do not deserialize still gets a server: every field
        // this server reads is optional, so `default()` answers exactly as a client that sent none
        // would be answered. Failing the handshake over an unrecognised extension field would be a
        // worse trade than ignoring it.
        self.currying = currying_in(params.get("initializationOptions"));
        let params: InitializeParams = serde_json::from_value(params).unwrap_or_default();
        let offered = params.capabilities.general.as_ref().and_then(|g| g.position_encodings.as_deref());
        self.encoding = Encoding::negotiate(offered);
        self.hierarchical_symbols = params
            .capabilities
            .text_document
            .as_ref()
            .and_then(|t| t.document_symbol.as_ref())
            .and_then(|d| d.hierarchical_document_symbol_support)
            .unwrap_or(false);
        // `as_deref` rather than `as_ref`, for the same reason the `position_encodings` line above
        // uses it: `content_format` is `Option<Vec<MarkupKind>>`, and a `&[MarkupKind]` is what can
        // be tested without moving out of a borrow. `MarkupKind` is not `Copy` — it carries a
        // `Custom(Cow<'static, str>)` variant — so this compares by reference.
        self.hover_markdown = params
            .capabilities
            .text_document
            .as_ref()
            .and_then(|t| t.hover.as_ref())
            .and_then(|h| h.content_format.as_deref())
            .is_some_and(|formats| formats.contains(&MarkupKind::Markdown));

        // THE PROTOCOL SENDS `RenameOptions` ONLY TO A CLIENT THAT SAID IT PREPARES: another may read the
        // object as no answer to whether this server renames.
        let prepares = params
            .capabilities
            .text_document
            .as_ref()
            .and_then(|t| t.rename.as_ref())
            .and_then(|r| r.prepare_support)
            .unwrap_or(false);
        let rename_provider = if prepares {
            RenameProvider::RenameOptions(RenameOptions { prepare_provider: Some(true), ..RenameOptions::default() })
        } else {
            RenameProvider::Bool(true)
        };

        let capabilities = ServerCapabilities {
            position_encoding: Some(self.encoding.kind()),
            // FULL, deliberately: these files are small, and incremental sync is an optimization
            // that buys a class of bugs before it buys anything else.
            text_document_sync: Some(TextDocumentSync::Kind(TextDocumentSyncKind::Full)),
            document_formatting_provider: Some(DocumentFormattingProvider::Bool(true)),
            definition_provider: Some(DefinitionProvider::Bool(true)),
            hover_provider: Some(HoverProvider::Bool(true)),
            references_provider: Some(ReferencesProvider::Bool(true)),
            document_symbol_provider: Some(DocumentSymbolProvider::Bool(true)),
            rename_provider: Some(rename_provider),
            // A client asks by itself as a word is typed; these two ask where no word has begun.
            completion_provider: Some(CompletionOptions {
                trigger_characters: Some(vec![".".to_string(), ":".to_string()]),
                ..CompletionOptions::default()
            }),
            // Everything else stays `None`. Diagnostics are PUSHED, via `publishDiagnostics`, which
            // needs no capability entry: it is universally supported, where pull diagnostics are a
            // 3.17 addition this server does not need.
            ..ServerCapabilities::default()
        };

        Outgoing::Response(ResponseObject::from_success::<InitializeRequest>(
            id,
            InitializeResult {
                capabilities,
                server_info: Some(ServerInfo {
                    name: "redextape-lsp".to_string(),
                    version: Some(env!("CARGO_PKG_VERSION").to_string()),
                }),
            },
        ))
    }

    fn did_open(&mut self, params: serde_json::Value) -> Vec<Outgoing> {
        let Ok(params) = serde_json::from_value::<DidOpenTextDocumentParams>(params) else {
            return Vec::new();
        };
        let item = params.text_document;
        let uri = item.uri.to_string();
        self.documents.open(uri.clone(), &item.language_id.to_string(), item.version, item.text);
        vec![self.publish(&uri)]
    }

    fn did_change(&mut self, params: serde_json::Value) -> Vec<Outgoing> {
        self.change(params).map(|uri| self.publish(&uri)).into_iter().collect()
    }

    /// The first half of a `textDocument/didChange`: take its text, and answer the URI whose
    /// diagnostics are now owed, or `None` for a notification that changed nothing.
    ///
    /// For a caller that can see another change queued behind this one. `handle` publishes at every
    /// change; such a caller takes each change in order with this and pays with [`Server::diagnostics`]
    /// once, when the queue holds something else or nothing, so a run of queued changes costs one analysis
    /// of each document.
    pub fn change(&mut self, params: serde_json::Value) -> Option<String> {
        let params = serde_json::from_value::<DidChangeTextDocumentParams>(params).ok()?;
        let uri = params.text_document.text_document_identifier.uri.to_string();
        // `FULL` sync, so the LAST whole-document change is the document. A partial change is not
        // something a client should send us — we advertised `Full` — and taking its text as the
        // whole file would corrupt the buffer, so it is skipped rather than misread.
        let text = params.content_changes.into_iter().rev().find_map(|c| match c {
            TextDocumentContentChangeEvent::TextDocumentContentChangeWholeDocument(w) => Some(w.text),
            TextDocumentContentChangeEvent::TextDocumentContentChangePartial(_) => None,
        })?;
        self.documents.replace(&uri, params.text_document.version, text);
        Some(uri)
    }

    /// The `publishDiagnostics` notification for `uri` as it stands now: what [`Server::change`] left owed.
    #[must_use]
    pub fn diagnostics(&self, uri: &str) -> Outgoing {
        self.publish(uri)
    }

    /// A new `ml.currying` republishes every open document, since an rxML one's diagnostics may
    /// change with it; the same mode again publishes nothing.
    fn did_change_configuration(&mut self, params: &serde_json::Value) -> Vec<Outgoing> {
        let currying = currying_in(params.get("settings"));
        if currying == self.currying {
            return Vec::new();
        }
        self.currying = currying;
        self.documents.uris().iter().map(|uri| self.publish(uri)).collect()
    }

    fn did_close(&mut self, params: serde_json::Value) -> Vec<Outgoing> {
        let Ok(params) = serde_json::from_value::<DidCloseTextDocumentParams>(params) else {
            return Vec::new();
        };
        let uri = params.text_document.uri.to_string();
        self.documents.close(&uri);
        // AN EMPTY PUBLISH ON CLOSE IS NOT A FORMALITY. Without it the editor keeps showing the
        // diagnostics of a file that is no longer open, and nothing will ever clear them.
        //
        // This is `publish`, not a hand-built notification, so it DERIVES from the document map
        // rather than assuming what `close` did: an untracked URI already publishes an empty list
        // with no version, which is what this needs, but if `close` failed to remove the document
        // `publish` would find it still present and emit its real diagnostics instead — making a
        // broken `close` observable here rather than silently producing the right-looking output.
        vec![self.publish(&uri)]
    }

    /// Format a whole document.
    ///
    /// **THE ANSWER IS `null`, NOT AN ERROR, FOR EVERY CASE THIS SERVER CANNOT FORMAT** — an
    /// unknown URI, a language it does not serve, a language it serves with no printer (rxC,
    /// rxML), a file that does not parse. `null` is what LSP
    /// says "no edits" is, and an error would surface in the editor as a failed command for the
    /// ordinary case of formatting a file that currently has a syntax error in it.
    ///
    /// A document that is already what the printer writes answers an empty list: an edit that
    /// replaced the text with itself would still be a change to the client that applied it.
    fn formatting(&self, id: Id, params: serde_json::Value) -> Outgoing {
        let params = match serde_json::from_value::<DocumentFormattingParams>(params) {
            Ok(p) => p,
            Err(e) => return invalid_params(id, "textDocument/formatting", &e),
        };
        let edits = Some(params).and_then(|p| {
            let uri = p.text_document.uri.to_string();
            let doc = self.documents.get(&uri)?;
            let formatted = doc.language?.format(&doc.text)?;
            if formatted == doc.text {
                return Some(Vec::new());
            }
            // ONE EDIT OVER THE WHOLE BUFFER. `textDocumentSync` is `FULL` and the formatter is
            // `print ∘ parse`, so there is no diff to express: the new text IS the file. A
            // range that stopped short would append the formatted file to the remains of the
            // old one.
            Some(vec![TextEdit {
                range: Range::new(Position::new(0, 0), doc.index.end_position(&doc.text, self.encoding)),
                new_text: formatted,
            }])
        });
        Outgoing::Response(ResponseObject::from_success::<DocumentFormattingRequest>(id, edits))
    }

    /// Go to the definition of the name under the cursor.
    ///
    /// `null` for every case with no answer — an unknown URI, a form with no index, a cursor
    /// that is not on a name, a reference to a name nothing defines. `null` is what LSP says
    /// "no definition" is, and an error would surface in the editor as a failed command for the
    /// ordinary case of a cursor sitting on a keyword.
    fn definition(&self, id: Id, params: serde_json::Value) -> Outgoing {
        let params = match serde_json::from_value::<DefinitionParams>(params) {
            Ok(p) => p,
            Err(e) => return invalid_params(id, "textDocument/definition", &e),
        };
        let found = Some(params).and_then(|p| {
            let pos = p.text_document_position_params;
            let (doc, nav, offset) = self.locate(pos.text_document.uri.as_ref(), pos.position)?;
            let (i, _) = nav.at(offset)?;
            let target = nav.get(nav.definition_of(i)?)?;
            Some(DefinitionResponse::Definition(Definition::Location(Location::new(
                pos.text_document.uri,
                doc.index.range(&doc.text, target.span, self.encoding),
            ))))
        });
        Outgoing::Response(ResponseObject::from_success::<DefinitionRequest>(id, found))
    }

    /// What the construct under the cursor means.
    ///
    /// **THIS DOES NOT GO THROUGH `locate`, THOUGH IT SHARES WHAT `locate` CACHES.** That helper
    /// answers "the name under the cursor", and three of hover's seven answers are not about a name
    /// at all — a TM rule, an rxm instruction and a `.rxt` literal are resolved from the text itself,
    /// not from an occurrence `NameIndex` records — so `locate`'s question is the wrong one for
    /// those three, and hover does not ask it. But the *index* `locate` reaches into `doc.nav` for is
    /// exactly what the other four rows want, so `Document::hover` passes `doc.nav` straight through
    /// to `Language::hover` rather than re-parsing per request, and the four name-based rows read the
    /// same cache `definition` does. A source form's own parse is kept per version beside it.
    ///
    /// `null` for every case with no answer, which is what LSP says "nothing to show" is.
    fn hover(&self, id: Id, params: serde_json::Value) -> Outgoing {
        let params = match serde_json::from_value::<HoverParams>(params) {
            Ok(p) => p,
            Err(e) => return invalid_params(id, "textDocument/hover", &e),
        };
        let found = Some(params).and_then(|p| {
            let pos = p.text_document_position_params;
            let doc = self.documents.get(pos.text_document.uri.as_ref())?;
            let offset = doc.index.offset(&doc.text, pos.position, self.encoding);
            let answer = doc.hover(offset)?;
            Some(Hover {
                contents: Contents::MarkupContent(self.markup(&answer)),
                range: Some(doc.index.range(&doc.text, answer.span, self.encoding)),
            })
        });
        Outgoing::Response(ResponseObject::from_success::<HoverRequest>(id, found))
    }

    /// What can be written at the cursor.
    ///
    /// The client filters the list by the word it has so far, which is why the word is no part of the
    /// answer. `null` for every position core does not place, so that an editor's own word completion can
    /// step in, where an empty list would say that nothing can be written there.
    fn completion(&self, id: Id, params: serde_json::Value) -> Outgoing {
        let params = match serde_json::from_value::<CompletionParams>(params) {
            Ok(p) => p,
            Err(e) => return invalid_params(id, "textDocument/completion", &e),
        };
        let found = Some(params).and_then(|p| {
            let pos = p.text_document_position_params;
            let doc = self.documents.get(pos.text_document.uri.as_ref())?;
            let offset = doc.index.offset(&doc.text, pos.position, self.encoding);
            let items = doc.language?.complete(&doc.text, offset)?;
            Some(CompletionResponse::CompletionItemList(
                items.into_iter().enumerate().map(|(rank, item)| to_completion_item(rank, item)).collect(),
            ))
        });
        Outgoing::Response(ResponseObject::from_success::<CompletionRequest>(id, found))
    }

    /// One answer, rendered as whatever the client said it could read.
    ///
    /// The answer is authored once and rendered twice; neither arm is a second copy of the words.
    fn markup(&self, answer: &redextape_core::hover::HoverAnswer) -> MarkupContent {
        let (kind, title) = if self.hover_markdown {
            (MarkupKind::Markdown, format!("```\n{}\n```", answer.title))
        } else {
            (MarkupKind::PlainText, answer.title.clone())
        };
        let separator = if self.hover_markdown { "\n\n" } else { "\n" };
        let value = std::iter::once(title).chain(answer.lines.iter().cloned()).collect::<Vec<_>>().join(separator);
        MarkupContent { kind, value }
    }

    /// Every mention of the name under the cursor, in this document.
    ///
    /// **THE DECLARATION IS INCLUDED ONLY WHEN THE CLIENT ASKS FOR IT.** `include_declaration`
    /// is a parameter, not a preference: answering the same list either way would be ignoring
    /// it. It comes first when present, which is where an editor's quickfix list wants it.
    fn references(&self, id: Id, params: serde_json::Value) -> Outgoing {
        let params = match serde_json::from_value::<ReferenceParams>(params) {
            Ok(p) => p,
            Err(e) => return invalid_params(id, "textDocument/references", &e),
        };
        let found = Some(params).and_then(|p| {
            let include = p.context.include_declaration;
            let pos = p.text_document_position_params;
            let uri = pos.text_document.uri;
            let (doc, nav, offset) = self.locate(uri.as_ref(), pos.position)?;
            let (i, _) = nav.at(offset)?;
            // A name nothing defines still has other mentions, and the index holds them:
            // with no binding, every occurrence of the name is a reference, including the one
            // under the cursor, so `include_declaration` has nothing to include and is not consulted.
            let spans: Vec<_> = match nav.definition_of(i) {
                Some(def) => include
                    .then(|| nav.get(def).map(|o| o.span))
                    .flatten()
                    .into_iter()
                    .chain(nav.references_to(def).map(|o| o.span))
                    .collect(),
                None => nav.dangling_like(i).map(|o| o.span).collect(),
            };
            Some(
                spans
                    .into_iter()
                    .map(|s| Location::new(uri.clone(), doc.index.range(&doc.text, s, self.encoding)))
                    .collect::<Vec<_>>(),
            )
        });
        Outgoing::Response(ResponseObject::from_success::<ReferencesRequest>(id, found))
    }

    /// Every name this document DEFINES, in source order — nested under the innermost construct
    /// that contains it where the form records one, flat where it does not.
    ///
    /// **RULES NEVER NEST UNDER THEIR STATE.** A `.tm` document mixes states and rules, but the
    /// demo suite contains a machine with **thousands of states and more rules**, and an outline
    /// nesting the second under the first is not one a human uses — so no `.tm` parser records a
    /// state's extent, and `outline` therefore never nests a rule under one.
    ///
    /// `selection_range` is the name; `range` is the construct's extent when the form records one
    /// and the enclosing line when it does not. `.tm` and `.rxm` record none — no parser knows
    /// where a state's rules end — so both keep the line-shaped range, and `.rxt` gets the `fn` or
    /// `let` statement itself. `outline` builds the nesting; see that module for why containment is
    /// the rule.
    ///
    /// The `SymbolKind` comes from `outline_kind(DefKind)`, per occurrence rather than per
    /// document — a `.rxt` file mixes `fn`s, `let`s and parameters, so one language does not imply
    /// one kind. `nav.rs` still holds no grammar; `DefKind` is the parser's answer and
    /// `outline_kind` is this crate's mapping of it to the protocol.
    fn document_symbol(&self, id: Id, params: serde_json::Value) -> Outgoing {
        let params = match serde_json::from_value::<DocumentSymbolParams>(params) {
            Ok(p) => p,
            Err(e) => return invalid_params(id, "textDocument/documentSymbol", &e),
        };
        let found = Some(params).and_then(|p| {
            let uri = p.text_document.uri;
            let doc = self.documents.get(uri.as_ref())?;
            let nav = doc.nav.as_ref()?;
            let tree = outline(nav, &doc.text);
            Some(if self.hierarchical_symbols {
                DocumentSymbolResponse::DocumentSymbolList(
                    tree.iter().map(|n| self.to_document_symbol(doc, n)).collect(),
                )
            } else {
                // **THE FLAT SHAPE IS NOT A FALLBACK, IT IS WHAT THE PROTOCOL SAYS THIS CLIENT
                // ASKED FOR.** `DocumentSymbol[]` is conditional on
                // `hierarchicalDocumentSymbolSupport`; a client without it expects
                // `SymbolInformation[]`, whose members carry a `location` rather than a `range`.
                // `DocumentSymbolResponse` is `#[serde(untagged)]`, so sending the wrong arm is
                // not a protocol error the client can report — it is an empty outline with
                // nothing logged on either side.
                //
                // `SymbolInformation` has no `children` field, so this arm lists every node in the
                // tree, preorder, rather than only the roots — the same ranges the hierarchical arm
                // reports, just without the nesting `SymbolInformation` has no way to carry.
                DocumentSymbolResponse::SymbolInformationList(
                    crate::outline::flatten(&tree)
                        .into_iter()
                        .map(|(n, container)| {
                            #[allow(deprecated)]
                            SymbolInformation {
                                deprecated: None,
                                location: Location::new(
                                    uri.clone(),
                                    doc.index.range(&doc.text, n.range, self.encoding),
                                ),
                                base_symbol_information: BaseSymbolInformation {
                                    name: n.name.clone(),
                                    kind: n.kind,
                                    tags: None,
                                    container_name: container.map(str::to_string),
                                },
                            }
                        })
                        .collect(),
                )
            })
        });
        Outgoing::Response(ResponseObject::from_success::<DocumentSymbolRequest>(id, found))
    }

    /// One `OutlineNode` and its children as the protocol's `DocumentSymbol`.
    ///
    /// Recursive, and bounded by the outline's nesting rather than by the file's: `outline` builds
    /// the tree iteratively, and a tree deep enough to matter here would need that many nested
    /// `fn`/`let` constructs, each of which the parser's own `MAX_PARSE_DEPTH` already refused.
    fn to_document_symbol(&self, doc: &crate::document::Document, node: &OutlineNode) -> DocumentSymbol {
        // `DocumentSymbol::deprecated` is a #[deprecated] field with no default and a positional
        // slot in `::new`, so BOTH construction routes trip the lint that `-D warnings` makes fatal.
        #[allow(deprecated)]
        DocumentSymbol {
            name: node.name.clone(),
            detail: None,
            kind: node.kind,
            tags: None,
            deprecated: None,
            range: doc.index.range(&doc.text, node.range, self.encoding),
            selection_range: doc.index.range(&doc.text, node.selection_range, self.encoding),
            children: if node.children.is_empty() {
                None
            } else {
                Some(node.children.iter().map(|c| self.to_document_symbol(doc, c)).collect())
            },
        }
    }

    /// Whether the name under the cursor can be renamed: its range and the name as written, `null` when no
    /// name is there, or the reason it cannot be, before the editor asks for a new one.
    fn prepare_rename(&self, id: Id, params: serde_json::Value) -> Outgoing {
        let params = match serde_json::from_value::<PrepareRenameParams>(params) {
            Ok(p) => p,
            Err(e) => return invalid_params(id, "textDocument/prepareRename", &e),
        };
        let pos = params.text_document_position_params;
        let found = self.rename_target(&pos).map_or(Ok(None), |(doc, nav, offset, form)| {
            let span = form.prepare(&doc.text, nav, offset)?;
            Ok(span.map(|s| {
                let placeholder = doc.text.get(s.start..s.end).unwrap_or_default().to_string();
                PrepareRenamePlaceholder::new(doc.index.range(&doc.text, s, self.encoding), placeholder).into()
            }))
        });
        match found {
            Ok(found) => Outgoing::Response(ResponseObject::from_success::<PrepareRenameRequest>(id, found)),
            Err(reason) => request_failed(id, reason),
        }
    }

    /// Rename the name under the cursor everywhere this document writes it, or say why that would change
    /// what the file means. `redextape_core::rename` decides, and words the reason.
    fn rename(&self, id: Id, params: serde_json::Value) -> Outgoing {
        let params = match serde_json::from_value::<RenameParams>(params) {
            Ok(p) => p,
            Err(e) => return invalid_params(id, "textDocument/rename", &e),
        };
        let pos = params.text_document_position_params;
        let found = self.rename_target(&pos).map_or(Ok(None), |(doc, nav, offset, form)| {
            let edits = form.rename(&doc.text, nav, offset, &params.new_name)?;
            Ok(edits.map(|edits| {
                let edits = edits
                    .into_iter()
                    .map(|e| TextEdit { range: doc.index.range(&doc.text, e.span, self.encoding), new_text: e.text })
                    .collect();
                WorkspaceEdit {
                    changes: Some(HashMap::from([(pos.text_document.uri.clone(), edits)])),
                    ..WorkspaceEdit::default()
                }
            }))
        });
        match found {
            Ok(found) => Outgoing::Response(ResponseObject::from_success::<RenameRequest>(id, found)),
            Err(reason) => request_failed(id, reason),
        }
    }

    /// `locate`'s answer for a request at `pos`, beside what renames a name in the document's form.
    fn rename_target(
        &self,
        pos: &TextDocumentPositionParams,
    ) -> Option<(&crate::document::Document, &NameIndex, usize, Form)> {
        let (doc, nav, offset) = self.locate(pos.text_document.uri.as_ref(), pos.position)?;
        let form = doc.language?.rename_form(Options { currying: self.currying })?;
        Some((doc, nav, offset, form))
    }

    /// The document, its index and the cursor as a byte offset — the three things every
    /// navigation handler starts from.
    ///
    /// One place, so the three handlers cannot disagree about what "the name under the cursor"
    /// means. `None` for an untracked URI or a form this server does not index.
    fn locate(&self, uri: &str, pos: Position) -> Option<(&crate::document::Document, &NameIndex, usize)> {
        let doc = self.documents.get(uri)?;
        // The index is CACHED per document version beside `LineIndex` — see `Document::nav`.
        let nav = doc.nav.as_ref()?;
        let offset = doc.index.offset(&doc.text, pos, self.encoding);
        Some((doc, nav, offset))
    }

    /// The `publishDiagnostics` notification for one document.
    ///
    /// Always a notification, never nothing: an EMPTY list is the message that clears the previous
    /// one, so a server that goes silent when a file becomes clean leaves the editor showing errors
    /// the user has already fixed. An untracked URI and a document in a language this server does
    /// not serve both produce an empty list, for the same reason.
    fn publish(&self, uri: &str) -> Outgoing {
        // ONE LOOKUP FEEDS BOTH FIELDS: the diagnostics and the version they are reported against
        // are one answer about one document.
        let doc = self.documents.get(uri);
        let version = doc.map(|d| d.version);
        let options = Options { currying: self.currying };
        let diagnostics = doc.map_or_default(|doc| {
            doc.language.map_or_else(Vec::new, |lang| {
                let found = lang.diagnostics_with(&doc.text, options);
                found.into_iter().map(|d| to_lsp_diagnostic(&d, doc, self.encoding)).collect()
            })
        });
        Outgoing::Notification(RequestObject::from_notification::<PublishDiagnosticsNotification>(
            PublishDiagnosticsParams { uri: uri.into(), version, diagnostics },
        ))
    }
}

/// One of core's completion items as the protocol's, `rank`th in the list. A client sorts by `sortText`, or by
/// label without one, so the rank goes there to keep core's order: an inner name before an outer one.
fn to_completion_item(rank: usize, item: redextape_core::complete::Item) -> CompletionItem {
    CompletionItem {
        label: item.label,
        kind: Some(match item.kind {
            ItemKind::Function => CompletionItemKind::Function,
            ItemKind::Method => CompletionItemKind::Method,
            ItemKind::Field => CompletionItemKind::Field,
            ItemKind::Variable => CompletionItemKind::Variable,
            ItemKind::EnumMember => CompletionItemKind::EnumMember,
            ItemKind::Enum => CompletionItemKind::Enum,
            ItemKind::Struct => CompletionItemKind::Struct,
            ItemKind::Module => CompletionItemKind::Module,
            ItemKind::Keyword => CompletionItemKind::Keyword,
        }),
        detail: item.detail,
        documentation: item.doc.map(Into::into),
        sort_text: Some(format!("{rank:05}")),
        ..CompletionItem::default()
    }
}

/// `ml.currying` in an `initializationOptions` or `settings` object, as core spells the mode. A missing
/// object, key or string, or a name core does not know, is the curried default.
fn currying_in(object: Option<&serde_json::Value>) -> Currying {
    object
        .and_then(|o| o.get("ml"))
        .and_then(|ml| ml.get("currying"))
        .and_then(serde_json::Value::as_str)
        .and_then(Currying::parse)
        .unwrap_or_default()
}

/// The answer to a request this server could not READ.
///
/// **`null` IS THE ANSWER TO A QUESTION WITH NO ANSWER; IT IS NOT THE ANSWER TO A QUESTION THAT DID
/// NOT PARSE.** Deserializing with `.ok()` would answer a client that sent
/// `textDocument/references` without the required `context`, or a `position.line` as a string, with
/// a SUCCESS response of `null` — indistinguishable from "this name has no references", which is a
/// plausible answer, so the client bug would never surface to anyone. The `null`-for-no-answer rule
/// `formatting` established is about cases the SERVER cannot answer, and that argument does not
/// reach a request it could not read.
fn invalid_params(id: Id, method: &str, err: &serde_json::Error) -> Outgoing {
    Outgoing::Response(ResponseObject::from_error(
        id,
        Error { code: ErrorCodes::InvalidParams, message: format!("{method}: {err}"), data: None },
    ))
}

/// The answer to a request this server read and refuses, with the reason an editor shows.
fn request_failed(id: Id, message: String) -> Outgoing {
    // `ErrorCodes` is JSON-RPC's own set; the protocol's are another enum over the same numbers.
    let code = ErrorCodes::from(i32::from(LspErrorCodes::RequestFailed));
    Outgoing::Response(ResponseObject::from_error(id, Error { code, message, data: None }))
}

/// A `redextape-core` diagnostic as the protocol's.
///
/// `source` names this server so a buffer with several language servers attached shows which one
/// said what. There is no `code`: these diagnostics do not carry one, and inventing a stable
/// identifier here would be a second naming scheme with nothing behind it.
fn to_lsp_diagnostic(
    d: &redextape_core::Diagnostic,
    doc: &crate::document::Document,
    enc: Encoding,
) -> gen_lsp_types::Diagnostic {
    gen_lsp_types::Diagnostic {
        range: doc.index.range(&doc.text, d.span, enc),
        severity: Some(match d.severity {
            redextape_core::Severity::Error => DiagnosticSeverity::Error,
            redextape_core::Severity::Warning => DiagnosticSeverity::Warning,
        }),
        message: d.message.clone().into(),
        source: Some("redextape".to_string()),
        ..gen_lsp_types::Diagnostic::default()
    }
}

#[cfg(test)]
mod tests {
    use gen_lsp_types::json_rpc::{Id, RequestObject};
    use gen_lsp_types::{InitializeParams, InitializeResult, PositionEncodingKind};
    use serde_json::json;

    use super::*;
    use crate::language::Language;
    use crate::position::Encoding;

    /// Exactly ONE diagnostic: "duplicate `tapes` line", on line 1 (0-indexed).
    const TM_DUP: &str = "tapes 1\ntapes 2\nstart q0\nstate q0: accept\n";

    /// Clean — zero diagnostics.
    const TM_CLEAN: &str = "tapes 1\nstart q0\nstate q0: accept\n";

    /// Clean. Seven `\n` characters, and it ends with one — so the document ends at line 7, character 0.
    const TM_COMMENTS: &str = "\
; a machine
tapes 1
start q0

state q0:
  [a] -> write [b], move [R], goto q1 ; and a trailing one
state q1: accept
";

    /// Build a client request. Named rather than inlined because every test below needs one and
    /// `RequestObject`'s fields are private — `serde_json::from_value` is the constructor.
    ///
    /// Takes `params` by reference: `json!` only ever borrows it to build the envelope, and a
    /// by-value parameter that is never consumed is `clippy::needless_pass_by_value`.
    fn request(id: i64, method: &str, params: &serde_json::Value) -> RequestObject {
        serde_json::from_value(json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params
        }))
        .expect("a well-formed request object")
    }

    fn notification(method: &str, params: &serde_json::Value) -> RequestObject {
        serde_json::from_value(json!({ "jsonrpc": "2.0", "method": method, "params": params }))
            .expect("a well-formed notification object")
    }

    fn initialize_result(out: &[Outgoing]) -> InitializeResult {
        let [Outgoing::Response(r)] = out else { panic!("expected exactly one response, got {out:?}") };
        serde_json::from_value(r.result().expect("a success response").clone()).expect("an InitializeResult")
    }

    /// The raw JSON value of one successful response. Untyped, unlike `initialize_result` and
    /// `format_edits`: the navigation tests below assert on individual fields of a `Location` or
    /// on `null`, and a single shared shape for both would have to be `Option<Location>` anyway.
    fn success_value(out: &[Outgoing]) -> serde_json::Value {
        let [Outgoing::Response(r)] = out else { panic!("expected exactly one response, got {out:?}") };
        r.result().expect("a success response").clone()
    }

    /// The error half of `success_value`.
    fn error_of(out: &[Outgoing]) -> gen_lsp_types::json_rpc::Error {
        let [Outgoing::Response(r)] = out else { panic!("expected exactly one response, got {out:?}") };
        r.error().expect("an error response").clone()
    }

    #[test]
    fn references_on_a_name_nothing_defines_lists_its_other_mentions() {
        // This parses with `program: Some` and no diagnostics of the parser's own — the
        // parser never checks jump targets; `rxm_label_diagnostics` marks both, and navigation
        // answers anyway — and records two dangling references to `nowhere`.
        // `include_declaration` has nothing to include: with no binding, every
        // occurrence IS a reference, so both are listed either way.
        let mut server = Server::new();
        server.handle(notification(
            "textDocument/didOpen",
            &json!({"textDocument": {
                "uri": "file:///d.rxm", "languageId": "redextape_rxm", "version": 1,
                "text": "result Nat\nf:\n\tjmp\tnowhere\n\tjz\tr0, nowhere\n\tret\n"
            }}),
        ));
        for include in [false, true] {
            let out = server.handle(request(
                3,
                "textDocument/references",
                &json!({
                    "textDocument": {"uri": "file:///d.rxm"},
                    "position": {"line": 2, "character": 5},
                    "context": {"includeDeclaration": include}
                }),
            ));
            let v = success_value(&out);
            let lines: Vec<_> =
                v.as_array().expect("an array").iter().map(|l| l["range"]["start"]["line"].as_u64()).collect();
            assert_eq!(lines, vec![Some(2), Some(3)], "both jumps, includeDeclaration={include}");
        }
    }

    #[test]
    fn a_request_this_server_cannot_read_is_an_error_not_a_null() {
        // **`null` IS THE ANSWER TO A QUESTION WITH NO ANSWER, NOT TO ONE THAT DID NOT PARSE.**
        // Deserializing with `.ok()` would tell a client omitting `context` — a required field with
        // no serde default — that the name has no references, which is a plausible answer and
        // therefore one nobody investigates.
        let mut server = Server::new();
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        let cases = [
            // `references` with no `context` at all.
            (
                "textDocument/references",
                json!({"textDocument": {"uri": "file:///a.tm"}, "position": {"line": 1, "character": 6}}),
            ),
            // `definition` with no `position`.
            ("textDocument/definition", json!({"textDocument": {"uri": "file:///a.tm"}})),
            // `definition` with a `line` of the wrong type.
            (
                "textDocument/definition",
                json!({"textDocument": {"uri": "file:///a.tm"}, "position": {"line": "1", "character": 6}}),
            ),
            // `documentSymbol` with no `textDocument`.
            ("textDocument/documentSymbol", json!({})),
            // `formatting`, whose doc states the `null` rule.
            // NOTE it needs a missing `textDocument`, not a missing `options`: `FormattingOptions`
            // deserializes from an absent field, so the obvious malformed formatting request is
            // not malformed at all.
            ("textDocument/formatting", json!({})),
        ];
        for (method, params) in cases {
            let out = server.handle(request(9, method, &params));
            assert!(
                matches!(&out[..], [Outgoing::Response(r)] if r.error().is_some()),
                "{method} with {params} was not an error: {out:?}"
            );
            let e = error_of(&out);
            assert_eq!(e.code, ErrorCodes::InvalidParams, "{method} with {params}");
            assert!(e.message.starts_with(method), "the message names the method: {:?}", e.message);
        }
    }

    #[test]
    fn initialize_advertises_full_sync_and_formatting() {
        let mut server = Server::new();
        let out = server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        let caps = initialize_result(&out).capabilities;

        assert_eq!(caps.text_document_sync, Some(TextDocumentSync::Kind(TextDocumentSyncKind::Full)));
        assert_eq!(caps.document_formatting_provider, Some(DocumentFormattingProvider::Bool(true)));
        // No semantic tokens: the six grammars already highlight all six forms in the target editor,
        // so the server would be a second, competing answer to a solved question. Asserted so that
        // adding one is a deliberate edit to this line.
        assert_eq!(caps.semantic_tokens_provider, None);
        assert_eq!(caps.hover_provider, Some(HoverProvider::Bool(true)));
        assert_eq!(caps.definition_provider, Some(DefinitionProvider::Bool(true)));
        assert_eq!(caps.rename_provider, Some(RenameProvider::Bool(true)));
    }

    #[test]
    fn the_negotiated_encoding_is_echoed_in_the_capabilities() {
        // The client's offer and the server's answer are two halves of one handshake, and a server
        // that negotiates utf-8 internally while echoing utf-16 would place every diagnostic
        // wrongly in exactly the files where the two differ.
        let mut server = Server::new();
        let params = json!({ "capabilities": { "general": { "positionEncodings": ["utf-8", "utf-16"] } } });
        let out = server.handle(request(1, "initialize", &params));
        assert_eq!(initialize_result(&out).capabilities.position_encoding, Some(PositionEncodingKind::UTF8));
        assert_eq!(server.encoding(), Encoding::Utf8);

        let mut server = Server::new();
        let params = json!({ "capabilities": { "general": { "positionEncodings": ["utf-16"] } } });
        let out = server.handle(request(1, "initialize", &params));
        assert_eq!(initialize_result(&out).capabilities.position_encoding, Some(PositionEncodingKind::UTF16));
        assert_eq!(server.encoding(), Encoding::Utf16);

        let mut server = Server::new();
        let out = server.handle(request(1, "initialize", &json!({ "capabilities": {} })));
        assert_eq!(initialize_result(&out).capabilities.position_encoding, Some(PositionEncodingKind::UTF16));
        assert_eq!(server.encoding(), Encoding::Utf16);
    }

    #[test]
    fn shutdown_is_answered_and_initialized_and_exit_are_silent() {
        let mut server = Server::new();
        let out = server.handle(request(2, "shutdown", &json!(null)));
        let [Outgoing::Response(r)] = out.as_slice() else { panic!("expected one response") };
        assert!(r.is_ok());
        assert_eq!(r.id(), &Id::from(2i64));

        assert_eq!(server.handle(notification("initialized", &json!({}))), [] as [Outgoing; 0]);
        assert_eq!(server.handle(notification("exit", &json!(null))), [] as [Outgoing; 0]);
    }

    #[test]
    fn an_unhandled_request_gets_method_not_found_and_an_unhandled_notification_gets_silence() {
        // A request MUST be answered or the client waits forever; a notification MUST NOT be,
        // because there is no id to answer to. The two halves are why this is one test.
        let mut server = Server::new();
        // This test is about the arm that answers a method this server does not serve, so it uses
        // `textDocument/signatureHelp`, not `textDocument/hover`, which is served.
        let out = server.handle(request(3, "textDocument/signatureHelp", &json!({})));
        let [Outgoing::Response(r)] = out.as_slice() else { panic!("expected one response") };
        assert_eq!(r.error().map(|e| e.code), Some(ErrorCodes::MethodNotFound));

        assert_eq!(server.handle(notification("$/setTrace", &json!({ "value": "off" }))), [] as [Outgoing; 0]);
    }

    fn published(out: &[Outgoing]) -> PublishDiagnosticsParams {
        let [Outgoing::Notification(n)] = out else { panic!("expected exactly one notification, got {out:?}") };
        assert_eq!(n.method(), "textDocument/publishDiagnostics");
        serde_json::from_value(n.params().expect("params").clone()).expect("PublishDiagnosticsParams")
    }

    fn did_open(server: &mut Server, uri: &str, language_id: &str, text: &str) -> Vec<Outgoing> {
        server.handle(notification(
            "textDocument/didOpen",
            &json!({ "textDocument": { "uri": uri, "languageId": language_id, "version": 1, "text": text } }),
        ))
    }

    fn format_edits(server: &mut Server, uri: &str) -> Option<Vec<TextEdit>> {
        let out = server.handle(request(
            9,
            "textDocument/formatting",
            &json!({
                "textDocument": { "uri": uri },
                "options": { "tabSize": 2, "insertSpaces": true }
            }),
        ));
        let [Outgoing::Response(r)] = out.as_slice() else { panic!("expected one response, got {out:?}") };
        serde_json::from_value(r.result().expect("a success response").clone()).expect("Option<Vec<TextEdit>>")
    }

    #[test]
    fn formatting_replaces_the_whole_document_and_keeps_every_comment() {
        let mut server = Server::new();
        server.handle(request(
            1,
            "initialize",
            &json!({ "capabilities": { "general": { "positionEncodings": ["utf-8"] } } }),
        ));

        did_open(&mut server, "file:///a.tm", "redextape_tm", TM_COMMENTS);

        let edits = format_edits(&mut server, "file:///a.tm").expect("a formattable file");
        assert_eq!(edits.len(), 1, "FULL sync, so formatting is one whole-document edit");

        // The range covers the whole buffer: from the very start to the very end. Getting this
        // wrong appends the formatted file to the unformatted one rather than replacing it.
        assert_eq!(edits[0].range.start, Position::new(0, 0));
        assert_eq!(edits[0].range.end, Position::new(7, 0), "TM_COMMENTS has 7 newlines and ends with one");

        assert!(edits[0].new_text.contains("; a machine"), "own-line comment lost:\n{}", edits[0].new_text);
        assert!(edits[0].new_text.contains("; and a trailing one"), "trailing comment lost:\n{}", edits[0].new_text);

        // The three assertions above would ALSO pass if the handler returned the raw, unformatted
        // `doc.text` instead of the printer's output — `TM_COMMENTS` already contains both comment
        // substrings verbatim. This one only the printer can satisfy: it normalises the single
        // space before a trailing comment to two, so a real `format ∘ parse` round trip must differ
        // from the input, byte for byte.
        assert_ne!(
            edits[0].new_text, TM_COMMENTS,
            "the edit must carry the PRINTER's output, not the buffer's own text — these assertions \
             would otherwise pass against a handler that returned doc.text unchanged"
        );
    }

    /// A document the printer would write back byte for byte answers no edits, in every form with a
    /// printer, where one edit replacing the text with itself would be a change to whoever applied it.
    /// One space out of place and the whole-document edit is back.
    #[test]
    fn formatting_a_document_that_is_already_formatted_answers_no_edits() {
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        for (language_id, src) in [
            ("redextape", "let x = 1;\nx + 1\n"),
            ("redextape_lambda", "λx. x"),
            ("redextape_tm", TM_COMMENTS),
            ("redextape_rxm", "result Nat\nf: ; the entry\n    li\tr0, #1\n    ret\n"),
        ] {
            let language = Language::from_language_id(language_id).expect("a served form");
            let canonical = language.format(src).expect("the fixture parses");
            did_open(&mut server, "file:///canonical", language_id, &canonical);
            assert_eq!(format_edits(&mut server, "file:///canonical"), Some(Vec::new()), "{language_id}");

            let spaced = format!("{canonical} ");
            did_open(&mut server, "file:///spaced", language_id, &spaced);
            let edits = format_edits(&mut server, "file:///spaced").expect("a formattable file");
            assert_eq!(edits.len(), 1, "{language_id}");
            assert_eq!(edits[0].new_text, canonical, "{language_id}");
        }
    }

    /// The λ printer writes no final newline, so formatting leaves a λ text the one it has, or none. An `.rxm` file
    /// of blank lines is a program of nothing, and formats to the empty text that `redextape fmt` writes for it.
    #[test]
    fn only_a_lambda_document_keeps_its_own_final_newline() {
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        for (language_id, src, formatted) in [
            ("redextape_lambda", "λx.  x", "λx. x"),
            ("redextape_lambda", "λx.\n  x", "λx. x"),
            ("redextape_lambda", "λx.  x\n", "λx. x\n"),
            ("redextape_lambda", "λx.  x\r\n", "λx. x\r\n"),
            ("redextape_lambda", "λx. x\n\n", "λx. x\n"),
            ("redextape_rxm", "\n\n", ""),
        ] {
            did_open(&mut server, "file:///a", language_id, src);
            let edits = format_edits(&mut server, "file:///a").expect("a formattable file");
            let texts: Vec<_> = edits.iter().map(|e| e.new_text.as_str()).collect();
            assert_eq!(texts, [formatted], "{language_id} {src:?}");
            did_open(&mut server, "file:///a", language_id, formatted);
            assert_eq!(format_edits(&mut server, "file:///a"), Some(Vec::new()), "{language_id} {formatted:?}");
        }
    }

    #[test]
    fn formatting_a_file_that_does_not_parse_answers_null_rather_than_a_partial_buffer() {
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        did_open(&mut server, "file:///a.tm", "redextape_tm", "tapes\n");
        assert_eq!(format_edits(&mut server, "file:///a.tm"), None);
    }

    #[test]
    fn formatting_an_untracked_uri_answers_null_rather_than_erroring() {
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        assert_eq!(format_edits(&mut server, "file:///never-opened.tm"), None);
    }

    #[test]
    fn opening_a_file_publishes_its_diagnostics_at_the_right_span() {
        let mut server = Server::new();
        server.handle(request(
            1,
            "initialize",
            &json!({ "capabilities": { "general": { "positionEncodings": ["utf-8"] } } }),
        ));

        // A `.tm` whose second line is the error, so a handler that reported everything at 0:0
        // would be visibly wrong rather than accidentally right.
        let out = did_open(&mut server, "file:///a.tm", "redextape_tm", TM_DUP);
        let p = published(&out);

        assert_eq!(p.uri.to_string(), "file:///a.tm");
        assert_eq!(p.version, Some(1));
        assert_eq!(p.diagnostics.len(), 1, "expected the duplicate-tapes error: {:?}", p.diagnostics);
        assert_eq!(p.diagnostics[0].range.start.line, 1, "the SECOND line is the duplicate");
        assert_eq!(p.diagnostics[0].severity, Some(DiagnosticSeverity::Error));
    }

    #[test]
    fn a_clean_file_publishes_an_empty_list_rather_than_nothing() {
        // AN EMPTY PUBLISH IS THE MESSAGE THAT CLEARS THE PREVIOUS ONE. A server that stays silent
        // when a file becomes clean leaves the editor showing errors the user has already fixed —
        // which is worse than never having shown them.
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));

        assert_eq!(published(&did_open(&mut server, "file:///a.tm", "redextape_tm", TM_DUP)).diagnostics.len(), 1);

        let out = server.handle(notification(
            "textDocument/didChange",
            &json!({
                "textDocument": { "uri": "file:///a.tm", "version": 2 },
                "contentChanges": [{ "text": TM_CLEAN }]
            }),
        ));
        let p = published(&out);
        assert_eq!(p.diagnostics, vec![], "a fixed file must publish an EMPTY list, not stay silent");
        assert_eq!(p.version, Some(2));
    }

    #[test]
    fn a_partial_change_is_skipped_rather_than_taken_for_the_whole_file() {
        // `FULL` sync is what this server advertises, so a partial change is not something a client
        // should send — and taking its `text` for the whole document would replace the buffer with
        // the fragment. The skip is the behaviour under test, and it is only observable from here:
        // nothing is stored, so the editor keeps the file and the diagnostics it already has rather
        // than being told a five-character document is clean.
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        assert_eq!(published(&did_open(&mut server, "file:///a.tm", "redextape_tm", TM_DUP)).diagnostics.len(), 1);

        let out = server.handle(notification(
            "textDocument/didChange",
            &json!({
                "textDocument": { "uri": "file:///a.tm", "version": 2 },
                "contentChanges": [{
                    "range": {
                        "start": { "line": 0, "character": 0 },
                        "end": { "line": 0, "character": 5 }
                    },
                    "text": "tapes"
                }]
            }),
        ));
        assert!(out.is_empty(), "a partial change must publish nothing, got {out:?}");

        let doc = server.documents.get("file:///a.tm").expect("the document is still tracked");
        assert_eq!(doc.text, TM_DUP, "the buffer must keep its own text, not become the fragment");
        assert_eq!(doc.version, 1, "a change that was not applied must not advance the version");

        // The same else-arm reached the other way: `contentChanges` empty. There is nothing to
        // apply, so there is nothing to publish, and the document is left exactly as it was.
        let out = server.handle(notification(
            "textDocument/didChange",
            &json!({ "textDocument": { "uri": "file:///a.tm", "version": 3 }, "contentChanges": [] }),
        ));
        assert!(out.is_empty(), "an empty contentChanges must publish nothing, got {out:?}");
        let doc = server.documents.get("file:///a.tm").expect("the document is still tracked");
        assert_eq!(doc.text, TM_DUP);
        assert_eq!(doc.version, 1);
    }

    #[test]
    fn closing_a_file_clears_its_diagnostics_and_forgets_it() {
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        did_open(&mut server, "file:///a.tm", "redextape_tm", TM_DUP);

        let out =
            server.handle(notification("textDocument/didClose", &json!({ "textDocument": { "uri": "file:///a.tm" } })));
        assert_eq!(published(&out).diagnostics, vec![]);

        // The document is gone, so formatting it answers null rather than erroring — the same
        // "cannot serve this" answer as any other untracked URI.
        let out = server.handle(request(
            9,
            "textDocument/formatting",
            &json!({
                "textDocument": { "uri": "file:///a.tm" },
                "options": { "tabSize": 2, "insertSpaces": true }
            }),
        ));
        let [Outgoing::Response(r)] = out.as_slice() else { panic!("expected one response") };
        assert_eq!(r.result(), Some(&serde_json::Value::Null));
    }

    #[test]
    fn unknown_language_id_is_answered() {
        // §3.2's fallback, asserted rather than assumed. The document is tracked — it must not
        // vanish — and every language-specific answer is empty.
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));

        let out = did_open(&mut server, "file:///a.rs", "rust", "fn main() { let x: i32 = \"\"; }\n");
        assert_eq!(published(&out).diagnostics, vec![], "a Rust buffer must not get redextape errors");

        // Rust is not a language this server serves, so formatting it answers null
        // rather than erroring — same "cannot serve this" answer as an unparseable file.
        let out = server.handle(request(
            9,
            "textDocument/formatting",
            &json!({
                "textDocument": { "uri": "file:///a.rs" },
                "options": { "tabSize": 4, "insertSpaces": true }
            }),
        ));
        let [Outgoing::Response(r)] = out.as_slice() else { panic!("expected one response") };
        assert_eq!(r.result(), Some(&serde_json::Value::Null));
    }

    #[test]
    fn all_four_forms_publish_the_diagnostics_their_front_ends_report() {
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        for (uri, id, src) in [
            ("file:///a.rxt", "redextape", "1 + true"),
            ("file:///a.rxlambda", "redextape_lambda", "λx."),
            ("file:///a.tm", "redextape_tm", "tapes\n"),
            ("file:///a.rxm", "redextape_rxm", "li\n"),
        ] {
            let out = did_open(&mut server, uri, id, src);
            let p = published(&out);
            let expected = Language::from_language_id(id).expect("a served id").diagnostics(src).len();
            assert_eq!(p.diagnostics.len(), expected, "{id} published the wrong count");
            assert!(expected > 0, "{id}'s fixture must actually error or this proves nothing");
        }
    }

    /// Ask for completion at `line`:`character` of `uri`, as a client that sends no context does.
    fn complete_at(server: &mut Server, uri: &str, line: u64, character: u64) -> serde_json::Value {
        let at = json!({ "textDocument": { "uri": uri }, "position": { "line": line, "character": character } });
        success_value(&server.handle(request(5, "textDocument/completion", &at)))
    }

    /// The capability, then one request after a character that is two UTF-16 units, four bytes and one
    /// character: only a column read in the negotiated encoding lands after the `.`.
    #[test]
    fn completion_is_advertised_with_its_triggers() {
        let mut server = Server::new();
        let caps =
            initialize_result(&server.handle(request(1, "initialize", &json!({ "capabilities": {} })))).capabilities;
        let completion = caps.completion_provider.expect("completion is advertised");
        assert_eq!(completion.trigger_characters, Some(vec![".".to_string(), ":".to_string()]));
        assert_eq!(completion.resolve_provider, None);
        assert_eq!(server.encoding(), Encoding::Utf16);

        let line = "let s = \"\u{1f600}\"; let xs = [1]; xs.";
        did_open(&mut server, "file:///a.rxt", "redextape", &format!("let a = 1;\n{line}\n"));
        let character = u64::try_from(line.encode_utf16().count()).expect("a column");
        let v = complete_at(&mut server, "file:///a.rxt", 1, character);
        let items = v.as_array().expect("a list of items");
        let map = items.iter().find(|i| i["label"] == "map").expect("a list's `map`");
        assert_eq!(
            map,
            &json!({
                "label": "map",
                "kind": CompletionItemKind::Method,
                "detail": "List::map : (List<t0>, (t0) -> t1) -> List<t1>",
                "documentation": "The list of `f` applied to each item.",
                "sortText": map["sortText"],
            })
        );
        assert!(items.iter().all(|i| i["label"] != "xs"), "{items:?}");
        // The list keeps core's order in a client that sorts it, which two items of one text would leave to it.
        let order: Vec<_> = items.iter().map(|i| i["sortText"].as_str().expect("a sort text")).collect();
        assert!(order.is_sorted_by(|a, b| a < b) && order.len() > 10, "{order:?}");
    }

    /// Each kind core names has the protocol's of that meaning, and the forms and documents with no
    /// completion answer `null` rather than an error or an empty list.
    #[test]
    fn completion_items_carry_their_kinds_and_other_documents_answer_null() {
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!({ "capabilities": {} })));
        let src = "struct P { x: Int }\nenum E { A }\nfn f(p: P) -> Int { \n }\nf(P { x: 1 })\n";
        did_open(&mut server, "file:///a.rxt", "redextape", src);
        let kinds = |v: &serde_json::Value, names: &[&str]| -> Vec<Option<u64>> {
            let items = v.as_array().expect("a list of items");
            names.iter().map(|n| items.iter().find(|i| i["label"] == *n).and_then(|i| i["kind"].as_u64())).collect()
        };
        let v = complete_at(&mut server, "file:///a.rxt", 2, 20);
        assert_eq!(kinds(&v, &["f", "p", "P", "E", "if"]), [Some(3), Some(6), Some(22), Some(13), Some(14)]);
        did_open(&mut server, "file:///b.rxt", "redextape", &src.replace("{ \n }", "{ p. }"));
        let v = complete_at(&mut server, "file:///b.rxt", 2, 22);
        assert_eq!(kinds(&v, &["x"]), [Some(5)]);
        did_open(&mut server, "file:///a.rxml", "redextape_ml", "let main = ");
        let v = complete_at(&mut server, "file:///a.rxml", 0, 11);
        assert_eq!(kinds(&v, &["Some", "List"]), [Some(20), Some(9)]);

        did_open(&mut server, "file:///a.tm", "redextape_tm", TM_CLEAN);
        did_open(&mut server, "file:///a.rs", "rust", "fn main() { }");
        for uri in ["file:///a.tm", "file:///a.rs", "file:///never-opened.rxt"] {
            assert_eq!(complete_at(&mut server, uri, 0, 3), serde_json::Value::Null, "{uri}");
        }
        let out = server.handle(request(7, "textDocument/completion", &json!({})));
        assert_eq!(error_of(&out).code, ErrorCodes::InvalidParams);
    }

    /// An rxC program that `f`'s declared `x` is read and written in.
    const NAV_RXC: &str =
        "nat f(nat n) {\n    nat x = n;\n    x += 1;\n    return x;\n}\nnat main() { return f(1); }\n";

    /// Ask `method` at `line`:`character` of `uri`, with no references context.
    fn ask_at(server: &mut Server, method: &str, uri: &str, line: u64, character: u64) -> serde_json::Value {
        let out = server.handle(request(
            5,
            method,
            &json!({
                "textDocument": {"uri": uri},
                "position": {"line": line, "character": character},
                "context": {"includeDeclaration": false}
            }),
        ));
        success_value(&out)
    }

    #[test]
    fn an_rxc_document_is_answered_by_its_own_front_end() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, "file:///a.rxc", "redextape_c", NAV_RXC);
        assert_eq!(published(&out).diagnostics, Vec::new());

        let v = ask_at(&mut server, "textDocument/definition", "file:///a.rxc", 3, 11);
        assert_eq!(v["range"]["start"], json!({"line": 1, "character": 8}), "`return x` jumps to the declared `x`");

        let refs = |v: serde_json::Value| -> Vec<(Option<u64>, Option<u64>)> {
            v.as_array()
                .expect("an array")
                .iter()
                .map(|l| (l["range"]["start"]["line"].as_u64(), l["range"]["start"]["character"].as_u64()))
                .collect()
        };
        let x = ask_at(&mut server, "textDocument/references", "file:///a.rxc", 1, 8);
        assert_eq!(refs(x), vec![(Some(2), Some(4)), (Some(3), Some(11))]);
        let main = ask_at(&mut server, "textDocument/references", "file:///a.rxc", 5, 4);
        assert_eq!(refs(main), vec![], "the call the front-end adds to `main` is no reference");

        let out = server.handle(request(
            6,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxc"}}),
        ));
        let value = success_value(&out);
        let roots = value.as_array().expect("the hierarchical arm is an array");
        let names: Vec<_> = roots.iter().map(|s| s["name"].as_str().expect("a name")).collect();
        assert_eq!(names, vec!["f", "main"]);
        let children: Vec<_> =
            roots[0]["children"].as_array().expect("`f` has children").iter().map(|s| s["name"].as_str()).collect();
        assert_eq!(children, vec![Some("x")]);

        let hover = |server: &mut Server, line, character| {
            ask_at(server, "textDocument/hover", "file:///a.rxc", line, character)["contents"]["value"]
                .as_str()
                .map(str::to_owned)
        };
        let call = hover(&mut server, 5, 20).expect("the call hovers");
        assert!(call.contains("nat f(nat n)"), "{call}");
        let literal = hover(&mut server, 5, 22).expect("the literal hovers");
        assert!(literal.contains("nat") && !literal.contains("Nat"), "{literal}");

        let out = server.handle(request(
            7,
            "textDocument/formatting",
            &json!({ "textDocument": { "uri": "file:///a.rxc" }, "options": { "tabSize": 4, "insertSpaces": true } }),
        ));
        assert_eq!(success_value(&out), serde_json::Value::Null, "nothing formats rxC source");
    }

    /// An rxC tagged struct, an `enum` and a `switch` over it.
    const SHAPES_RXC: &str = "enum kind { SQUARE, RECT };\nstruct shape { enum kind kind; nat w; nat h; };\nnat area(struct shape s) { switch (s.kind) { case SQUARE: return s.w * s.w; default: return s.w * s.h; } }\nnat main() { return area((struct shape){.kind = RECT, .w = 2, .h = 5}); }\n";

    /// `(line, start, end)` of each location `v` lists, all on one line each.
    fn ranges(v: &serde_json::Value) -> Vec<(u64, u64, u64)> {
        let at = |l: &serde_json::Value, end: &str, key: &str| l["range"][end][key].as_u64().expect("a position");
        let mut out: Vec<_> = v
            .as_array()
            .expect("an array")
            .iter()
            .map(|l| {
                assert_eq!(at(l, "start", "line"), at(l, "end", "line"), "{l}");
                (at(l, "start", "line"), at(l, "start", "character"), at(l, "end", "character"))
            })
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn rxc_structs_enumerators_and_switch_labels_navigate_and_hover() {
        let uri = "file:///s.rxc";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape_c", SHAPES_RXC);
        assert_eq!(published(&out).diagnostics, Vec::new());
        let refs = |server: &mut Server, line: u64, character: u64| {
            let out = server.handle(request(
                5,
                "textDocument/references",
                &json!({
                    "textDocument": {"uri": uri},
                    "position": {"line": line, "character": character},
                    "context": {"includeDeclaration": true}
                }),
            ));
            ranges(&success_value(&out))
        };
        assert_eq!(refs(&mut server, 0, 12), [(0, 12, 18), (2, 50, 56)], "`SQUARE` and its `case` label");
        assert_eq!(refs(&mut server, 2, 52), [(0, 12, 18), (2, 50, 56)], "from the label too");
        assert_eq!(refs(&mut server, 0, 5), [(0, 5, 9), (1, 20, 24)], "the tag `kind`, not the member `kind`");
        assert_eq!(refs(&mut server, 1, 25), [(1, 25, 29), (2, 37, 41), (3, 41, 45)], "the member `kind`");
        for (line, character) in [(2, 67), (3, 55)] {
            let v = ask_at(&mut server, "textDocument/definition", uri, line, character);
            assert_eq!(
                (v["range"]["start"].clone(), v["range"]["end"].clone()),
                (json!({"line": 1, "character": 35}), json!({"line": 1, "character": 36})),
                "`w` at {line}:{character} is the member `w`"
            );
        }

        let hover = |server: &mut Server, line, character| {
            ask_at(server, "textDocument/hover", uri, line, character)["contents"]["value"]
                .as_str()
                .map(str::to_owned)
                .expect("a hover")
        };
        assert_eq!(hover(&mut server, 2, 52), "SQUARE = 0\nAn enumerator of `enum kind`.");
        assert_eq!(hover(&mut server, 0, 12), "SQUARE = 0\nAn enumerator of `enum kind`.");
        assert_eq!(hover(&mut server, 1, 7), "struct shape\nenum kind kind;\nnat w;\nnat h;");
        assert_eq!(hover(&mut server, 1, 35), "nat w\nA member of `struct shape`.");
        assert_eq!(hover(&mut server, 2, 67), "nat w\nA member of `struct shape`.");
        assert_eq!(hover(&mut server, 0, 5), "enum kind\nSQUARE = 0\nRECT = 1");

        let out = server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
        let value = success_value(&out);
        let roots = value.as_array().expect("the hierarchical arm is an array");
        let outline: Vec<_> = roots
            .iter()
            .map(|s| {
                let children = s["children"].as_array().map_or_else(Vec::new, |c| {
                    c.iter().map(|c| (c["name"].as_str().expect("a name").to_owned(), c["kind"].clone())).collect()
                });
                (s["name"].as_str().expect("a name").to_owned(), s["kind"].clone(), children)
            })
            .collect();
        let (enum_, member, struct_, field, function) = (json!(10), json!(22), json!(23), json!(8), json!(12));
        assert_eq!(
            outline,
            [
                ("kind".to_owned(), enum_, vec![("SQUARE".to_owned(), member.clone()), ("RECT".to_owned(), member)]),
                (
                    "shape".to_owned(),
                    struct_,
                    vec![("kind".to_owned(), field.clone()), ("w".to_owned(), field.clone()), ("h".to_owned(), field)]
                ),
                ("area".to_owned(), function.clone(), Vec::new()),
                ("main".to_owned(), function, Vec::new()),
            ]
        );
    }

    #[test]
    fn an_rxc_builtin_hovers_as_a_c_declaration() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///b.rxc", "redextape_c", "list<nat> main() { return cons(1, {}); }");
        let value = ask_at(&mut server, "textDocument/hover", "file:///b.rxc", 0, 27);
        let text = value["contents"]["value"].as_str().expect("the builtin hovers");
        assert!(text.contains("list<t0> cons(t0, list<t0>)"), "{text}");
    }

    /// rxC's characters, `char` and library names in the editor: a function hovers with `char` as written,
    /// a character as the `int` it is, a refused literal with nothing, and a library name as a C
    /// declaration with its doc line; it has no definition, its references group by spelling, and it adds
    /// no outline row.
    #[test]
    fn rxc_chars_and_library_names_hover_and_navigate() {
        let uri = "file:///c.rxc";
        let src = "int f(char c) { return c; }\n\
                   int main() { int n = length({1}) + strlen(\"ab\"); return f('7') + n + length({2}); }";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape_c", src);
        assert_eq!(published(&out).diagnostics, Vec::new());
        let hover = |server: &mut Server, line, character| {
            ask_at(server, "textDocument/hover", uri, line, character)["contents"]["value"].as_str().map(str::to_owned)
        };
        let line1 = src.lines().nth(1).expect("two lines");
        let col = |needle: &str| u64::try_from(line1.find(needle).expect("in the line")).expect("fits");
        assert_eq!(hover(&mut server, 0, 4).as_deref(), Some("int f(char c)\n1 parameter"));
        assert_eq!(hover(&mut server, 1, col("'7'") + 1).as_deref(), Some("int\n55  ·  0x37  ·  0b110111"));
        assert_eq!(
            hover(&mut server, 1, col("length") + 1).as_deref(),
            Some("int length(list<t0>)\nThe number of items in `xs`.\nstandard library")
        );
        assert_eq!(
            hover(&mut server, 1, col("strlen") + 1).as_deref(),
            Some(
                "int strlen(list<int>)\nThe number of characters in the string `s`, which has no terminating zero.\n\
                 standard library"
            )
        );
        let definition = ask_at(&mut server, "textDocument/definition", uri, 1, col("length") + 1);
        assert_eq!(definition, serde_json::Value::Null, "a library name has no definition in the document");
        let out = server.handle(request(
            5,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": uri},
                "position": {"line": 1, "character": col("length") + 1},
                "context": {"includeDeclaration": true}
            }),
        ));
        let second = u64::try_from(line1.rfind("length").expect("twice")).expect("fits");
        assert_eq!(ranges(&success_value(&out)), [(1, col("length"), col("length") + 6), (1, second, second + 6)]);
        let out = server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
        let names: Vec<String> = success_value(&out)
            .as_array()
            .expect("an array")
            .iter()
            .map(|s| s["name"].as_str().expect("a name").to_owned())
            .collect();
        assert_eq!(names, ["f", "main"]);

        let refused = "file:///r.rxc";
        did_open(&mut server, refused, "redextape_c", "nat main() { return '\\q'; }");
        let value = ask_at(&mut server, "textDocument/hover", refused, 0, 21);
        assert_eq!(value, serde_json::Value::Null, "a refused literal hovers with nothing");
    }

    /// A name bound inside a `loop` and read in a `break` value is found and referenced like any other block's,
    /// and hover reaches into the value.
    #[test]
    fn a_name_read_in_a_break_value_is_hovered_found_and_referenced() {
        let uri = "file:///loop.rxt";
        let src = "let r = loop {\n  let x = 1;\n  break x + 1\n};\nr";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let opened = did_open(&mut server, uri, "redextape", src);
        assert_eq!(published(&opened).diagnostics, Vec::new());
        // A `let` local answers no hover anywhere, so the literal in the break value stands for the walk reaching it.
        let hover = ask_at(&mut server, "textDocument/hover", uri, 2, 12)["contents"]["value"].clone();
        assert_eq!(hover.as_str(), Some("Int\n1  ·  0x1  ·  0b1"));
        let def = ask_at(&mut server, "textDocument/definition", uri, 2, 8);
        assert_eq!(
            (def["range"]["start"].clone(), def["range"]["end"].clone()),
            (json!({"line": 1, "character": 6}), json!({"line": 1, "character": 7})),
            "`x` in the break value jumps to the `let` inside the loop"
        );
        let out = server.handle(request(
            5,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": uri},
                "position": {"line": 1, "character": 6},
                "context": {"includeDeclaration": true}
            }),
        ));
        assert_eq!(ranges(&success_value(&out)), [(1, 6, 7), (2, 8, 9)]);
        let def = ask_at(&mut server, "textDocument/definition", uri, 4, 0);
        assert_eq!(def["range"]["start"], json!({"line": 0, "character": 4}), "`r` is the loop's value");
    }

    /// rxC typedefs in the editor: a typedef's name hovers as its declaration, a function hovers with the
    /// type names it was written with, a typedef of an anonymous struct shows its members, the new list
    /// helpers hover from the library, a typedef's name navigates to its declaration and finds its uses,
    /// and the outline lists a typedef as a type parameter.
    #[test]
    fn rxc_typedefs_hover_navigate_and_outline() {
        let uri = "file:///t.rxc";
        let src = "typedef int i64;\n\
                   typedef struct { int x; int y; } point;\n\
                   typedef struct { int w; } coord;\n\
                   coord span(list<point> pts) { return (coord){.w = max(head(pts).x, nth(pts, 0).y)}; }\n\
                   i64 main() { point p = {.x = 1, .y = 2}; i64 a = span({p}).w; return min(a, 3); }";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape_c", src);
        assert_eq!(published(&out).diagnostics, Vec::new());
        let hover = |server: &mut Server, line, character| {
            ask_at(server, "textDocument/hover", uri, line, character)["contents"]["value"].as_str().map(str::to_owned)
        };
        let col = |line: usize, needle: &str| {
            u64::try_from(src.lines().nth(line).expect("a line").find(needle).expect("in the line")).expect("fits")
        };
        assert_eq!(hover(&mut server, 0, col(0, "i64") + 1).as_deref(), Some("typedef int i64"));
        assert_eq!(hover(&mut server, 4, col(4, "i64 a") + 1).as_deref(), Some("typedef int i64"));
        assert_eq!(
            hover(&mut server, 3, col(3, "span") + 1).as_deref(),
            Some("coord span(list<point> pts)\n1 parameter")
        );
        assert_eq!(
            hover(&mut server, 4, col(4, "point") + 1).as_deref(),
            Some("typedef struct { … } point\nint x;\nint y;")
        );
        assert_eq!(hover(&mut server, 1, col(1, "x;")).as_deref(), Some("int x\nA member of `point`."));
        assert_eq!(
            hover(&mut server, 4, col(4, "min") + 1).as_deref(),
            Some("int min(int, int)\nThe smaller of `a` and `b`.\nstandard library")
        );
        assert_eq!(
            hover(&mut server, 3, col(3, "nth") + 1).as_deref(),
            Some(
                "t0 nth(list<t0>, int)\nThe item of `xs` at index `i`, counting from 0. Negative or past the last item, it faults \
                 as `head({})` does.\nstandard library"
            )
        );

        for (name, def_line, use_line, use_at) in [("i64", 0, 4, col(4, "i64 a")), ("point", 1, 4, col(4, "point"))] {
            let def_at = col(def_line, &format!("{name};"));
            let width = u64::try_from(name.len()).expect("fits");
            let def_line = u64::try_from(def_line).expect("fits");
            let definition = ask_at(&mut server, "textDocument/definition", uri, use_line, use_at + 1);
            assert_eq!(
                (definition["range"]["start"].clone(), definition["range"]["end"].clone()),
                (
                    json!({"line": def_line, "character": def_at}),
                    json!({"line": def_line, "character": def_at + width})
                ),
                "`{name}`'s definition"
            );
            let out = server.handle(request(
                5,
                "textDocument/references",
                &json!({
                    "textDocument": {"uri": uri},
                    "position": {"line": use_line, "character": use_at + 1},
                    "context": {"includeDeclaration": true}
                }),
            ));
            let found = ranges(&success_value(&out));
            assert_eq!(found.first(), Some(&(def_line, def_at, def_at + width)), "`{name}`'s references");
            assert!(found.contains(&(use_line, use_at, use_at + width)), "`{name}`'s references: {found:?}");
        }

        // A typedef's members nest under it though its name follows them, and a tagged struct's
        // typedef holds the struct it is declared as.
        let tagged = "file:///s.rxc";
        did_open(&mut server, tagged, "redextape_c", "typedef struct s { nat v; } s_t;\nnat main() { return 0; }");
        assert_eq!(outline_of(&mut server, uri), "i64 point[x y] coord[w] span main[p a]");
        assert_eq!(outline_of(&mut server, tagged), "s_t[s[v]] main");
        let kinds = |server: &mut Server| {
            let out = server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
            success_value(&out).as_array().expect("an array").iter().map(|s| s["kind"].clone()).collect::<Vec<_>>()
        };
        let (type_parameter, struct_, function) = (json!(26), json!(23), json!(12));
        assert_eq!(kinds(&mut server), [type_parameter, struct_.clone(), struct_, function.clone(), function]);
    }

    /// A type alias in the editor: its name hovers as the formatter writes its declaration where it is declared
    /// and where it is used, a library type in its target hovers from the library, its uses above and below it
    /// go to its declaration and are its references, a type parameter that hides it is another name, the outline
    /// lists it, and formatting writes it out.
    #[test]
    fn type_aliases_hover_navigate_outline_and_format() {
        let uri = "file:///t.rxt";
        let src = "fn first(p: Pair) -> Int { p.0 }\n\
                   type  Pair=(Int,Int);\n\
                   type M = Option<Pair>;\n\
                   fn id<Pair>(x: Pair) -> Pair { x }\n\
                   let m: M = Option::Some((1, 2));\n\
                   first(id((3, 4)))";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape", src);
        assert!(
            published(&out).diagnostics.iter().all(|d| d.severity != Some(gen_lsp_types::DiagnosticSeverity::Error))
        );
        let hover = |server: &mut Server, line, character| {
            ask_at(server, "textDocument/hover", uri, line, character)["contents"]["value"].as_str().map(str::to_owned)
        };
        for (line, character) in [(0, 13), (1, 7), (2, 17)] {
            assert_eq!(
                hover(&mut server, line, character).as_deref(),
                Some("type Pair = (Int, Int)"),
                "{line}:{character}"
            );
        }
        for (line, character) in [(2, 5), (4, 7)] {
            assert_eq!(
                hover(&mut server, line, character).as_deref(),
                Some("type M = Option<Pair>"),
                "{line}:{character}"
            );
        }
        let library = hover(&mut server, 2, 10).expect("hover on the target's `Option`");
        assert!(library.starts_with("enum Option<T>"), "{library}");

        let at = |line: u64, start: u64, end: u64| json!({"start": {"line": line, "character": start}, "end": {"line": line, "character": end}});
        for (line, character) in [(0, 13), (2, 17)] {
            let definition = ask_at(&mut server, "textDocument/definition", uri, line, character);
            assert_eq!(definition["range"], at(1, 6, 10), "{line}:{character}");
        }
        let hidden = ask_at(&mut server, "textDocument/definition", uri, 3, 16);
        assert_eq!(hidden["range"], at(3, 6, 10), "the type parameter hides the alias");
        let out = server.handle(request(
            5,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": uri},
                "position": {"line": 1, "character": 7},
                "context": {"includeDeclaration": true}
            }),
        ));
        assert_eq!(ranges(&success_value(&out)), [(0, 12, 16), (1, 6, 10), (2, 16, 20)]);
        assert_eq!(outline_of(&mut server, uri), "first Pair M id m");
        let out = server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
        assert_eq!(success_value(&out)[1]["kind"], json!(26), "a `TypeParameter`, as an rxC typedef is");

        let formatted = redextape_core::format(src).expect("formats");
        assert!(formatted.contains("\ntype Pair = (Int, Int);\ntype M = Option<Pair>;\n"), "{formatted}");
    }

    /// The outline of `uri` as names, each node's children in brackets after it.
    fn outline_of(server: &mut Server, uri: &str) -> String {
        fn shape(nodes: &[serde_json::Value]) -> String {
            nodes
                .iter()
                .map(|n| {
                    let name = n["name"].as_str().expect("a name");
                    match n["children"].as_array() {
                        Some(c) if !c.is_empty() => format!("{name}[{}]", shape(c)),
                        _ => name.to_owned(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        }
        let out = server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
        shape(success_value(&out).as_array().expect("the hierarchical arm is an array"))
    }

    #[test]
    fn an_rxc_outline_recovers_following_functions_and_locals() {
        let uri = "file:///recovery.rxc";
        for (src, at) in [
            ("nat f(nat x\nnat main() { nat good = 2; return good; }", (1, 34, 1, 17)),
            ("#include <x>\nnat main() { nat good = 2; return good; }", (1, 34, 1, 17)),
            ("nat main() {\n #include <x>\n nat a = ;\n nat good = 2;\n return good;\n}", (4, 8, 3, 5)),
            ("nat main() {\n nat a = ;\n nat good = 2;\n return good;\n}", (3, 8, 2, 5)),
            ("nat main() {\n #include <x>\n nat good = 2;\n return good;\n}", (3, 8, 2, 5)),
        ] {
            let mut server = Server::new();
            init_hierarchical(&mut server);
            let opened = did_open(&mut server, uri, "redextape_c", src);
            let diagnostics = &published(&opened).diagnostics;
            assert!(!diagnostics.is_empty(), "{src}");
            let symbols =
                server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
            let value = success_value(&symbols);
            let roots = value.as_array().expect("hierarchical outline");
            let names_found: Vec<_> = roots.iter().map(|root| root["name"].as_str().unwrap()).collect();
            assert_eq!(names_found, ["main"], "{src}");
            let locals_found: Vec<_> =
                roots[0]["children"].as_array().unwrap().iter().map(|local| local["name"].as_str().unwrap()).collect();
            assert_eq!(locals_found, ["good"], "{src}");
            let (line, character, def_line, def_character) = at;
            let def = ask_at(&mut server, "textDocument/definition", uri, line, character);
            assert_eq!(def["range"]["start"], json!({"line": def_line, "character": def_character}), "{src}");
            assert!(
                !diagnostics.iter().any(|d| json!(d.message).as_str().is_some_and(|m| m.contains("no `main`"))),
                "{src}"
            );
        }
    }

    #[test]
    fn an_rxc_type_error_is_published_in_c_spelling() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, "file:///c.rxc", "redextape_c", "nat main() { return true; }");
        let messages: Vec<_> = published(&out).diagnostics.iter().map(|d| json!(d.message)).collect();
        assert_eq!(messages, vec![json!("type mismatch: expected `nat`, found `bool`")]);
    }

    #[test]
    fn rxc_recovery_does_not_restart_at_a_parameter_type() {
        let uri = "file:///bad-parameters.rxc";
        for (bad, main, message) in [
            ("nat f(void) { return 1; }", "nat main() { return 2; }", "`void`"),
            ("nat f(nat a[3], nat b)", "nat main() { return 2; }", "an array"),
            ("nat f(nat x", "list<list<nat>> main() { return {{2}}; }", "expected `)`"),
        ] {
            let mut server = Server::new();
            init_hierarchical(&mut server);
            let src = format!("{bad}\n{main}");
            let opened = did_open(&mut server, uri, "redextape_c", &src);
            let diagnostics = &published(&opened).diagnostics;
            assert_eq!(diagnostics.len(), 1, "{src}: {diagnostics:?}");
            assert!(json!(diagnostics[0].message).as_str().is_some_and(|m| m.starts_with(message)), "{src}");
            let symbols =
                server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
            let outline = success_value(&symbols);
            let names: Vec<_> = outline.as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
            assert_eq!(names, ["main"], "{src}");
        }
    }

    /// `scan` is defined at 25 and referenced at 14 (`start`) and 66 (`goto`). Three
    /// occurrences of one name, so a handler that returns "some scan" is distinguishable
    /// from one that returns the right one.
    const NAV_TM: &str = "tapes 1\nstart scan\nstate scan:\n  [1] -> write [*], move [R], goto scan\n  [*] -> write [1], move [S], goto halt\nstate halt: accept\n";

    /// `initialize` with `hierarchicalDocumentSymbolSupport`, which is what Neovim and VS Code
    /// both send. Without it the server answers `documentSymbol` with `SymbolInformation[]`, which
    /// the protocol says is what a client that does not advertise it asked for.
    fn init_hierarchical(server: &mut Server) {
        server.handle(request(
            1,
            "initialize",
            &json!({"capabilities": {"textDocument": {"documentSymbol": {"hierarchicalDocumentSymbolSupport": true}}}}),
        ));
    }

    fn open_tm(server: &mut Server, uri: &str, text: &str) {
        server.handle(notification(
            "textDocument/didOpen",
            &json!({"textDocument": {"uri": uri, "languageId": "redextape_tm", "version": 1, "text": text}}),
        ));
    }

    #[test]
    fn definition_on_a_goto_answers_the_state_that_defines_it() {
        let mut server = Server::new();
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        // The `goto scan` at byte 66 is on line 3. Under the default (utf-16) encoding with no
        // multi-byte characters in this fixture, the character column is the byte column.
        let out = server.handle(request(
            2,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///a.tm"}, "position": {"line": 3, "character": 35}}),
        ));
        let v = success_value(&out);
        // Line 2 is `state scan:`; the name begins at character 6. NOT line 1 (`start scan`),
        // which is the other place the string `scan` appears before this one.
        assert_eq!(v["uri"], "file:///a.tm");
        assert_eq!(v["range"]["start"], json!({"line": 2, "character": 6}));
        assert_eq!(v["range"]["end"], json!({"line": 2, "character": 10}));
    }

    #[test]
    fn definition_off_a_name_is_null_rather_than_an_error() {
        // A cursor on whitespace, on a keyword, in a file this server does not serve, or in a
        // file it has never opened. All four are ordinary, and an error would surface in the
        // editor as a failed command.
        let mut server = Server::new();
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        for (uri, line, character) in
            [("file:///a.tm", 0, 0), ("file:///a.tm", 3, 2), ("file:///nope.tm", 2, 6), ("file:///a.tm", 99, 0)]
        {
            let out = server.handle(request(
                2,
                "textDocument/definition",
                &json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}}),
            ));
            assert_eq!(success_value(&out), serde_json::Value::Null, "{uri} {line}:{character}");
        }
    }

    #[test]
    fn definition_in_a_broken_file_still_answers() {
        // THE REASON THE INDEX SURVIVES A FAILED PARSE. This file has an unknown goto target,
        // so `machine` is None and it publishes a diagnostic — and go-to-definition on the
        // `start scan` reference still lands on `state scan:`.
        let mut server = Server::new();
        let broken = "tapes 1\nstart scan\nstate scan:\n  [*] -> write [*], move [S], goto nowhere\n";
        open_tm(&mut server, "file:///b.tm", broken);
        let out = server.handle(request(
            2,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///b.tm"}, "position": {"line": 1, "character": 6}}),
        ));
        // The WHOLE location, as the sibling test does: a range whose end or uri were wrong would
        // still satisfy a start-only assertion, and this test's own claim is that navigation is
        // fully answerable in a file that does not parse.
        let v = success_value(&out);
        assert_eq!(v["uri"], "file:///b.tm");
        assert_eq!(v["range"]["start"], json!({"line": 2, "character": 6}));
        assert_eq!(v["range"]["end"], json!({"line": 2, "character": 10}));
    }

    #[test]
    fn definition_works_with_the_cursor_at_the_end_of_a_name() {
        // WHERE THE CARET ACTUALLY SITS after typing a name, after `e`/`w` in Vim, and after a
        // double-click or `End`. `NameIndex::at` counts adjacency: a caret one past the last byte
        // is on the name. `start scan` occupies characters 6..10 on line 1, so character 10 is one
        // past the final `n`.
        let mut server = Server::new();
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        for character in [6, 9, 10] {
            let out = server.handle(request(
                2,
                "textDocument/definition",
                &json!({"textDocument": {"uri": "file:///a.tm"}, "position": {"line": 1, "character": character}}),
            ));
            assert_eq!(
                success_value(&out)["range"]["start"],
                json!({"line": 2, "character": 6}),
                "cursor at character {character}"
            );
        }
        // **AND A COLUMN PAST THE END OF THE LINE CANNOT BE THE NEGATIVE CASE ON THIS LINE, WHICH
        // IS WORTH KNOWING RATHER THAN WORKING AROUND.** `LineIndex::offset` clamps such a column
        // to the line's CONTENT end, and line 1 ends with `scan` — so character 11, or 400, is
        // the same byte offset as character 10 and resolves to the same name. That is the right
        // answer (the caret is visually at the end of the name, and there is nothing else on the
        // line) but it means the negative case needs a line with something AFTER the name.
        // Line 2 is `state scan:`, so character 11 is past the colon.
        let out = server.handle(request(
            2,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///a.tm"}, "position": {"line": 2, "character": 11}}),
        ));
        assert_eq!(success_value(&out), serde_json::Value::Null, "past the colon is not the name");
    }

    #[test]
    fn definition_on_a_form_this_server_does_not_serve_is_null() {
        // Coverage for `locate`'s `doc.language?` check. An unrecognised `languageId` still
        // tracks the document — see `unknown_language_id_is_answered` — but `language` is `None`
        // for it, and nothing here may hand that document to any form's `nav`.
        //
        // THE TEXT IS DELIBERATELY VALID `.tm` SYNTAX. A sabotage that drops the check and falls
        // back to some default `Language` would answer this with a real location rather than
        // null, and an arbitrary non-TM fixture (Rust source, say) would not tell the two apart:
        // it parses to an empty index either way, so `null` comes out whether or not the check
        // ran. Sabotage-verified against `doc.language.unwrap_or(Language::Tm)`, which this
        // fixture turns red.
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        did_open(&mut server, "file:///a.rs", "rust", NAV_TM);
        let out = server.handle(request(
            2,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///a.rs"}, "position": {"line": 3, "character": 35}}),
        ));
        assert_eq!(success_value(&out), serde_json::Value::Null);
    }

    /// An over-cap `.rxt` document has no outline, and `null` is not `[]`.
    ///
    /// **THE TWO ANSWERS MEAN DIFFERENT THINGS AND THE PROTOCOL DISTINGUISHES THEM.** `[]` is
    /// "this document has no symbols"; `null` is "no outline for this document". A 100,001-token
    /// file is full of names, and the parser refused it before reading one — so `[]` would be a
    /// claim about the file that nothing in the server ever checked.
    ///
    /// The fixture is generated because the cap is 100,000 tokens; the count is asserted in
    /// `binder`'s own `a_program_over_the_token_cap_is_not_indexed_and_one_under_it_is`, and this
    /// test exists to prove the refusal reaches the wire.
    #[test]
    fn document_symbol_on_an_over_cap_rxt_file_is_null_rather_than_an_empty_list() {
        use std::fmt::Write as _;

        let mut src = String::from("let a0 = 0;");
        for i in 1..20_000 {
            let _ = write!(src, " let a{i} = a0;");
        }
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        did_open(&mut server, "file:///big.rxt", "redextape", &src);
        let out = server.handle(request(
            2,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///big.rxt"}}),
        ));
        assert_eq!(success_value(&out), serde_json::Value::Null);
    }

    #[test]
    fn initialize_advertises_the_three_navigation_providers() {
        let mut server = Server::new();
        let out = server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        let caps = initialize_result(&out).capabilities;
        assert_eq!(caps.definition_provider, Some(DefinitionProvider::Bool(true)));
        assert_eq!(caps.references_provider, Some(ReferencesProvider::Bool(true)));
        assert_eq!(caps.document_symbol_provider, Some(DocumentSymbolProvider::Bool(true)));
    }

    #[test]
    fn references_lists_every_mention_and_honours_include_declaration() {
        // `scan` is referenced twice — `start scan` on line 1 and `goto scan` on line 3 — and
        // defined once on line 2. The declaration's inclusion is the CLIENT's choice, so the
        // two calls below must differ; a handler that ignored the flag would pass one of them.
        let mut server = Server::new();
        open_tm(&mut server, "file:///a.tm", NAV_TM);

        let ask = |server: &mut Server, include: bool| {
            let out = server.handle(request(
                3,
                "textDocument/references",
                &json!({
                    "textDocument": {"uri": "file:///a.tm"},
                    "position": {"line": 2, "character": 6},
                    "context": {"includeDeclaration": include}
                }),
            ));
            success_value(&out)
                .as_array()
                .expect("an array")
                .iter()
                .map(|l| (l["range"]["start"]["line"].as_u64(), l["range"]["start"]["character"].as_u64()))
                .collect::<Vec<_>>()
        };

        assert_eq!(ask(&mut server, false), vec![(Some(1), Some(6)), (Some(3), Some(35))]);
        assert_eq!(ask(&mut server, true), vec![(Some(2), Some(6)), (Some(1), Some(6)), (Some(3), Some(35))]);
    }

    #[test]
    fn references_from_a_reference_finds_its_siblings_not_just_itself() {
        // Asking from `goto scan` on line 3 must give the same set as asking from the
        // definition. A handler that returned only the occurrence under the cursor would pass
        // a test that asked from the definition and nothing else.
        let mut server = Server::new();
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        let out = server.handle(request(
            3,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": "file:///a.tm"},
                "position": {"line": 3, "character": 35},
                "context": {"includeDeclaration": false}
            }),
        ));
        let lines: Vec<_> = success_value(&out)
            .as_array()
            .expect("an array")
            .iter()
            .map(|l| l["range"]["start"]["line"].as_u64())
            .collect();
        assert_eq!(lines, vec![Some(1), Some(3)]);
    }

    #[test]
    fn references_from_a_reference_can_include_the_declaration() {
        // The fourth cell of the (start position × `include_declaration`) square; the other three
        // are covered above. `include` is read before `locate` and is independent of which
        // occurrence the lookup began from, so this cell FOLLOWS from the other three — which is
        // an argument, and an argument is what a test replaces.
        let mut server = Server::new();
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        let out = server.handle(request(
            3,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": "file:///a.tm"},
                "position": {"line": 3, "character": 35},
                "context": {"includeDeclaration": true}
            }),
        ));
        let lines: Vec<_> = success_value(&out)
            .as_array()
            .expect("an array")
            .iter()
            .map(|l| l["range"]["start"]["line"].as_u64())
            .collect();
        assert_eq!(lines, vec![Some(2), Some(1), Some(3)], "the declaration first, then both references");
    }

    #[test]
    fn references_off_a_name_is_null() {
        let mut server = Server::new();
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        let out = server.handle(request(
            3,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": "file:///a.tm"},
                "position": {"line": 0, "character": 0},
                "context": {"includeDeclaration": true}
            }),
        ));
        assert_eq!(success_value(&out), serde_json::Value::Null);
    }

    #[test]
    fn document_symbol_lists_the_states_a_tm_file_defines() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        let out =
            server.handle(request(4, "textDocument/documentSymbol", &json!({"textDocument": {"uri": "file:///a.tm"}})));
        let v = success_value(&out);
        let syms = v.as_array().expect("an array");
        let names: Vec<_> = syms.iter().map(|s| s["name"].as_str()).collect();
        // The DEFINITIONS, in source order. `start scan` is a reference and must not appear.
        assert_eq!(names, vec![Some("scan"), Some("halt")]);
        // `range` is the whole `state scan:` LINE and `selectionRange` is the name inside it.
        // `range` is what a client tests the cursor against, so with both set to the name span an
        // outline would report no symbol anywhere except the four columns of the name.
        assert_eq!(
            syms[0]["range"],
            json!({"start": {"line": 2, "character": 0}, "end": {"line": 2, "character": 11}})
        );
        assert_eq!(
            syms[0]["selectionRange"],
            json!({"start": {"line": 2, "character": 6}, "end": {"line": 2, "character": 10}})
        );
        assert!(
            syms[0]["children"].is_null(),
            "flat, not nested: thousands of rules under their states is not an outline"
        );
    }

    #[test]
    fn a_tm_state_and_an_rxm_label_get_different_symbol_kinds() {
        // The `SymbolKind` comes from `outline_kind(DefKind)` per occurrence, not per document —
        // a single `.rxt` file mixes several kinds, so knowing the document's language does not
        // determine the kind. A single hardcoded kind would pass a test that only looked at one
        // form, which is why this test opens two documents.
        let mut server = Server::new();
        init_hierarchical(&mut server);
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        server.handle(notification(
            "textDocument/didOpen",
            &json!({"textDocument": {
                "uri": "file:///a.rxm", "languageId": "redextape_rxm", "version": 1,
                "text": "result Nat\nf:\n\tret\n"
            }}),
        ));
        let kind = |server: &mut Server, uri: &str| {
            let out = server.handle(request(4, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
            success_value(&out)[0]["kind"].as_u64()
        };
        let tm = kind(&mut server, "file:///a.tm");
        let rxm = kind(&mut server, "file:///a.rxm");
        assert!(tm.is_some() && rxm.is_some());
        assert_ne!(tm, rxm, "a state and a label are not the same kind of thing");
    }

    #[test]
    fn a_client_without_hierarchical_support_gets_symbol_information() {
        // **THE SHAPE IS THE CLIENT'S CHOICE, AND `DocumentSymbolResponse` IS `#[serde(untagged)]`
        // SO A WRONG CHOICE IS SILENT.** A client that does not advertise
        // `hierarchicalDocumentSymbolSupport` expects `SymbolInformation[]`, whose members carry a
        // `location` rather than a `range` — sending the other arm gives it objects with no `location`
        // field, which it cannot report as a protocol error and renders as an empty outline.
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        let out =
            server.handle(request(4, "textDocument/documentSymbol", &json!({"textDocument": {"uri": "file:///a.tm"}})));
        let syms = success_value(&out);
        let first = &syms.as_array().expect("an array")[0];
        assert_eq!(first["name"], "scan");
        // The distinguishing field: `location`, carrying the uri, and NO bare `range`.
        assert_eq!(first["location"]["uri"], "file:///a.tm");
        assert_eq!(first["location"]["range"]["start"], json!({"line": 2, "character": 0}));
        assert!(first["range"].is_null(), "a SymbolInformation has no bare `range`: {first}");
        assert!(first["selectionRange"].is_null(), "nor a selectionRange");
    }

    #[test]
    fn a_client_without_hierarchical_support_gets_the_right_kind_per_symbol() {
        // The flat `SymbolInformation[]` arm threads a per-occurrence `kind` same as the
        // hierarchical arm does, but `DocumentSymbolResponse` is `#[serde(untagged)]`, so a wrong
        // `kind` there is silent to the client rather than a protocol error — nothing short of a
        // test on this arm's own JSON can catch it. `.tm` only ever defines one kind of thing, so
        // this opens a `.rxt` buffer instead: it mixes a `let` and a `fn`, which is what lets the
        // assertion below tell an implementation that reused one kind for every symbol from one
        // that read the kind per occurrence.
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        server.handle(notification(
            "textDocument/didOpen",
            &json!({"textDocument": {
                "uri": "file:///a.rxt", "languageId": "redextape", "version": 1,
                "text": "let top = 1;\nfn compute(alpha) { alpha }\ncompute(top)\n"
            }}),
        ));
        let out = server.handle(request(
            5,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxt"}}),
        ));
        let v = success_value(&out);
        let syms = v.as_array().expect("an array");
        // The distinguishing field of `SymbolInformation`, confirming this is the flat arm and not
        // the hierarchical one: `location`, and no bare `range`.
        assert_eq!(syms[0]["location"]["uri"], "file:///a.rxt");
        assert!(syms[0]["range"].is_null(), "a SymbolInformation has no bare `range`: {}", syms[0]);
        let names: Vec<_> = syms.iter().map(|s| s["name"].as_str()).collect();
        assert_eq!(names, vec![Some("top"), Some("compute")], "`alpha` excluded, both in source order");
        let kinds: Vec<_> = syms.iter().map(|s| s["kind"].as_u64()).collect();
        assert_eq!(kinds, vec![Some(13), Some(12)], "Variable then Function, not one kind reused for both");
    }

    #[test]
    fn the_flat_arm_lists_every_node_not_just_the_roots() {
        // Every fixture the two tests above use is depth 1 — `scan`/`halt`, `top`/`compute` — so a
        // `flatten` replaced with `nodes.iter().collect()` (roots only, no recursion into
        // `children`) would leave both of them green. This one nests `x` under `f`, which a
        // roots-only walk drops from the list entirely.
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        did_open(&mut server, "file:///a.rxt", "redextape", "fn f(a) {\n  let x = 1;\n  x\n}\nlet y = 2;\ny");
        let out = server.handle(request(
            5,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxt"}}),
        ));
        let v = success_value(&out);
        let syms = v.as_array().expect("an array");
        let names: Vec<_> = syms.iter().map(|s| s["name"].as_str()).collect();
        assert_eq!(names, vec![Some("f"), Some("x"), Some("y")], "preorder: f, then its child x, then y");

        // `f`'s range is its whole extent, not just its header line — probed (0, 28), four lines,
        // the same fixture and figure `a_hierarchical_client_gets_a_lets_children_under_their_fn`
        // checks on the hierarchical arm's bare `range` rather than this arm's `location.range`.
        assert_eq!(syms[0]["location"]["range"]["start"]["line"], 0);
        assert_eq!(syms[0]["location"]["range"]["end"]["line"], 3);
    }

    /// A client without `hierarchicalDocumentSymbolSupport` gets every symbol the tree holds, not
    /// only its roots — the nesting reaches it through `containerName`.
    ///
    /// `the_flat_arm_lists_every_node_not_just_the_roots` already pins the node LIST, and `f`'s
    /// `location.range` being the extent, which this test never asserts; what is new here is the
    /// container on each row. This test's own assertion — `x`'s container is `Some("f")` — also
    /// fails against a roots-only `flatten`, since a roots-only walk drops `x` from the list rather
    /// than merely clearing its container.
    ///
    /// **THE FLAT SHAPE IS WHAT THIS CLIENT ASKED FOR, NOT A FALLBACK**, and
    /// `DocumentSymbolResponse` is `#[serde(untagged)]`, so sending the wrong arm is not an error
    /// the client can report. A pass that emitted only the roots would look like a working outline
    /// with the body of every function missing.
    #[test]
    fn a_client_without_hierarchical_support_gets_every_symbol_with_its_container() {
        let src = "fn f(a) {\n  let x = 1;\n  x\n}\nlet y = 2;\ny";
        let mut server = Server::new();
        server.handle(request(1, "initialize", &json!(InitializeParams::default())));
        did_open(&mut server, "file:///a.rxt", "redextape", src);
        let out = server.handle(request(
            2,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxt"}}),
        ));
        let value = success_value(&out);
        let names: Vec<_> = value
            .as_array()
            .expect("the flat arm is an array")
            .iter()
            .map(|s| (s["name"].as_str().expect("a name"), s["containerName"].as_str()))
            .collect();
        assert_eq!(names, vec![("f", None), ("x", Some("f")), ("y", None)]);
    }

    #[test]
    fn the_cached_index_is_rebuilt_when_the_document_changes() {
        // THE CLASSIC CACHE DEFECT. `Document::replace` rebuilds `index` and `nav` together and
        // nowhere else; a stale `nav` would answer navigation against text the buffer no longer
        // holds, which is worse than a parse per request.
        let mut server = Server::new();
        init_hierarchical(&mut server);
        open_tm(&mut server, "file:///a.tm", NAV_TM);
        server.handle(notification(
            "textDocument/didChange",
            &json!({
                "textDocument": {"uri": "file:///a.tm", "version": 2},
                "contentChanges": [{"text": "tapes 1\nstart only\nstate only: accept\n"}]
            }),
        ));
        let out =
            server.handle(request(4, "textDocument/documentSymbol", &json!({"textDocument": {"uri": "file:///a.tm"}})));
        let v = success_value(&out);
        let names: Vec<_> = v.as_array().expect("an array").iter().map(|s| s["name"].as_str()).collect();
        assert_eq!(names, vec![Some("only")], "the NEW text's definitions, not the opened text's");
    }

    #[test]
    fn document_symbol_is_null_for_a_form_this_server_does_not_index() {
        // A `.rxlambda` buffer is served diagnostics and formatting and no navigation — it waits
        // on a term type that carries no source positions at all. Null, not an empty array: an
        // empty array claims the file defines nothing.
        let mut server = Server::new();
        init_hierarchical(&mut server);
        server.handle(notification(
            "textDocument/didOpen",
            &json!({"textDocument": {
                "uri": "file:///a.rxlambda", "languageId": "redextape_lambda", "version": 1, "text": "λx. x"
            }}),
        ));
        let out = server.handle(request(
            4,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxlambda"}}),
        ));
        assert_eq!(success_value(&out), serde_json::Value::Null);

        let out = server.handle(request(
            4,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///gone.tm"}}),
        ));
        assert_eq!(success_value(&out), serde_json::Value::Null, "an untracked URI too");
    }

    #[test]
    fn document_symbol_lists_a_rxt_fn_and_its_let_but_not_its_parameters() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        server.handle(notification(
            "textDocument/didOpen",
            &json!({"textDocument": {
                "uri": "file:///a.rxt", "languageId": "redextape", "version": 1,
                "text": "let top = 1;\nfn compute(alpha) { alpha }\ncompute(top)\n"
            }}),
        ));
        let out = server.handle(request(
            5,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxt"}}),
        ));
        let v = success_value(&out);
        let syms = v.as_array().expect("an array");
        let names: Vec<_> = syms.iter().map(|s| s["name"].as_str()).collect();
        // `alpha` is deliberately absent, and `top` and `compute` are in SOURCE order.
        assert_eq!(names, vec![Some("top"), Some("compute")]);
        let kinds: Vec<_> = syms.iter().map(|s| s["kind"].as_u64()).collect();
        assert_eq!(kinds, vec![Some(13), Some(12)], "Variable then Function");
    }

    /// A client that asked for `DocumentSymbol[]` gets the nesting, not a flattened list.
    #[test]
    fn a_hierarchical_client_gets_a_lets_children_under_their_fn() {
        let src = "fn f(a) {\n  let x = 1;\n  x\n}\nlet y = 2;\ny";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///a.rxt", "redextape", src);
        let out = server.handle(request(
            2,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxt"}}),
        ));
        let value = success_value(&out);
        let roots = value.as_array().expect("the hierarchical arm is an array");
        let names: Vec<_> = roots.iter().map(|s| s["name"].as_str().expect("a name")).collect();
        assert_eq!(names, vec!["f", "y"], "only the two top-level constructs are roots");
        let children: Vec<_> = roots[0]["children"]
            .as_array()
            .expect("`f` has children")
            .iter()
            .map(|s| s["name"].as_str().expect("a name"))
            .collect();
        assert_eq!(children, vec!["x"]);
        // The `fn` folds to its body, not its header: probed extent (0, 28) is four lines.
        assert_eq!(roots[0]["range"]["start"]["line"], 0);
        assert_eq!(roots[0]["range"]["end"]["line"], 3);
        assert_eq!(roots[0]["selectionRange"]["start"]["line"], 0);
    }

    /// Struct patterns in a parameter, a `let` and two `match` arms. Line 4's `x: 0` and `x: a` name the
    /// field `x`, the second binding `a`; every bare field name there is a shorthand that binds it.
    const STRUCT_PATTERN_RXT: &str = "\
struct Point { x: Nat, y: Nat }
fn norm(Point { x, y }: Point) -> Nat { x * x + y * y }
fn f(p: Point) -> Nat {
    let Point { x, y } = p;
    x + y + match p { Point { x: 0, y } => y, Point { x: a, y } => a + y }
}
f(Point { x: 3, y: 4 }) + norm(Point { x: 0, y: 2 })
";

    fn open_struct_patterns(server: &mut Server) -> &'static str {
        let uri = "file:///p.rxt";
        init_hierarchical(server);
        let out = did_open(server, uri, "redextape", STRUCT_PATTERN_RXT);
        assert_eq!(published(&out).diagnostics, Vec::new());
        uri
    }

    fn references_with_declaration(server: &mut Server, uri: &str, line: u64, character: u64) -> Vec<(u64, u64, u64)> {
        let out = server.handle(request(
            5,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": uri},
                "position": {"line": line, "character": character},
                "context": {"includeDeclaration": true}
            }),
        ));
        ranges(&success_value(&out))
    }

    /// The struct's name in each pattern is a mention of its declaration, as it is in a literal.
    #[test]
    fn a_struct_pattern_names_its_struct() {
        let mut server = Server::new();
        let uri = open_struct_patterns(&mut server);
        let point = [
            (0, 7, 12),
            (1, 8, 13),
            (1, 24, 29),
            (2, 8, 13),
            (3, 8, 13),
            (4, 22, 27),
            (4, 46, 51),
            (6, 2, 7),
            (6, 31, 36),
        ];
        for (line, character) in [(0, 8), (3, 9), (4, 47)] {
            assert_eq!(
                references_with_declaration(&mut server, uri, line, character),
                point,
                "from {line}:{character}"
            );
            let v = ask_at(&mut server, "textDocument/definition", uri, line, character);
            assert_eq!(v["range"]["start"], json!({"line": 0, "character": 7}), "from {line}:{character}");
        }
    }

    /// Sabotage: with no mention recorded for a field written `x: pattern`, definition on that `x`
    /// answers `null`.
    #[test]
    fn a_renamed_field_in_a_struct_pattern_names_the_field() {
        let mut server = Server::new();
        let uri = open_struct_patterns(&mut server);
        for character in [30, 54] {
            let v = ask_at(&mut server, "textDocument/definition", uri, 4, character);
            assert_eq!(
                (v["range"]["start"].clone(), v["range"]["end"].clone()),
                (json!({"line": 0, "character": 15}), json!({"line": 0, "character": 16})),
                "`x` at 4:{character} is the field `x`"
            );
        }
        let field = [(0, 15, 16), (4, 30, 31), (4, 54, 55), (6, 10, 11), (6, 39, 40)];
        assert_eq!(references_with_declaration(&mut server, uri, 0, 15), field);
    }

    /// A shorthand field binds a variable, which the body's mentions go to.
    #[test]
    fn a_shorthand_field_and_a_renamed_one_bind_what_the_body_reads() {
        let mut server = Server::new();
        let uri = open_struct_patterns(&mut server);
        assert_eq!(references_with_declaration(&mut server, uri, 3, 16), [(3, 16, 17), (4, 4, 5)], "the `let`'s `x`");
        assert_eq!(references_with_declaration(&mut server, uri, 1, 16), [(1, 16, 17), (1, 40, 41), (1, 44, 45)]);
        let v = ask_at(&mut server, "textDocument/definition", uri, 4, 67);
        assert_eq!(v["range"]["start"], json!({"line": 4, "character": 57}), "`a` goes to the `a` its arm binds");
    }

    /// Labels beside a variable of their name. Lines 2 and 5 each label a loop `'a`, one inside the other.
    const LABEL_RXT: &str = "\
let a = 3;
let mut n = a;
'a: loop {
    n += a;
    if n > 9 { continue 'a; }
    'a: loop { break 'a; }
    let f = || { break 'a; };
    break 'a;
}
n
";

    /// An exit and its loop's label are one name, quote included, apart from the variable `a`. The label is seen
    /// from inside its own loop alone, so the last `break` goes to the outer one.
    #[test]
    fn a_loop_label_and_its_exits_name_each_other() {
        let mut server = Server::new();
        let uri = "file:///l.rxt";
        init_hierarchical(&mut server);
        did_open(&mut server, uri, "redextape", LABEL_RXT);
        let outer = [(2, 0, 2), (4, 24, 26), (7, 10, 12)];
        let inner = [(5, 4, 6), (5, 21, 23)];
        for (line, character, name) in [
            (2, 0, &outer[..]),
            (4, 24, &outer),
            (4, 25, &outer),
            (7, 11, &outer),
            (5, 5, &inner),
            (5, 21, &inner),
            (0, 4, &[(0, 4, 5), (1, 12, 13), (3, 9, 10)]),
        ] {
            assert_eq!(references_with_declaration(&mut server, uri, line, character), name, "from {line}:{character}");
            let v = ask_at(&mut server, "textDocument/definition", uri, line, character);
            assert_eq!(
                v["range"]["start"],
                json!({"line": name[0].0, "character": name[0].1}),
                "from {line}:{character}"
            );
        }
        // The exit in the closure cannot leave the loop, so its label is defined nowhere it can reach.
        assert_eq!(ask_at(&mut server, "textDocument/definition", uri, 6, 23), serde_json::Value::Null);
    }

    #[test]
    fn a_loop_label_after_a_loop_of_its_name_goes_to_the_outer_one() {
        let mut server = Server::new();
        let uri = "file:///l.rxt";
        did_open(&mut server, uri, "redextape", "'a: loop { 'a: loop { break 'a; } break 'a; }");
        for (from, to) in [(28, 11), (40, 0)] {
            let v = ask_at(&mut server, "textDocument/definition", uri, 0, from);
            assert_eq!(v["range"]["start"], json!({"line": 0, "character": to}), "`'a` at {from}");
        }
        assert_eq!(references_with_declaration(&mut server, uri, 0, 0), [(0, 0, 2), (0, 40, 42)]);
        assert_eq!(references_with_declaration(&mut server, uri, 0, 28), [(0, 11, 13), (0, 28, 30)]);
    }

    /// Every loop that takes a label, named from a loop inside it.
    #[test]
    fn a_label_on_each_kind_of_loop_is_where_its_exits_go() {
        let mut server = Server::new();
        let uri = "file:///l.rxt";
        let src = "\
'a: loop { loop { break 'a; } }
'a: while true { loop { break 'a; } }
'a: while let 1 = 1 { loop { break 'a; } }
'a: for i in 0..3 { loop { continue 'a; } }
'a: for i in [1, 2] { loop { continue 'a; } }
";
        did_open(&mut server, uri, "redextape", src);
        for (line, text) in (0..).zip(src.lines()) {
            let exit = text.rfind("'a").unwrap() as u64;
            let v = ask_at(&mut server, "textDocument/definition", uri, line, exit);
            assert_eq!(v["range"]["start"], json!({"line": line, "character": 0}), "{text}");
            let both = [(line, 0, 2), (line, exit, exit + 2)];
            assert_eq!(references_with_declaration(&mut server, uri, line, 0), both, "{text}");
        }
    }

    /// A literal hovers in the pattern of a `let … else`, in its value and in its `else` block, and a function
    /// declared in the block hovers with its head.
    #[test]
    fn a_let_else_hovers_in_its_pattern_its_value_and_its_else() {
        let mut server = Server::new();
        let uri = "file:///l.rxt";
        let line = "let (12, x) = (34, 5) else { fn g(n) { n } g(67); panic(\"no\") };";
        did_open(&mut server, uri, "redextape", &format!("{line}\nx\n"));
        let rows = [
            ("12", "Int\n12  ·  0xc  ·  0b1100"),
            ("34", "Int\n34  ·  0x22  ·  0b100010"),
            ("67", "Int\n67  ·  0x43  ·  0b1000011"),
            ("g(67", "fn g(n)\n1 parameter"),
        ];
        for (text, title) in rows {
            let character = line.find(text).unwrap() as u64;
            let v = ask_at(&mut server, "textDocument/hover", uri, 0, character);
            assert_eq!(v["contents"]["value"], json!(title), "at `{text}`");
            assert_eq!(v["range"]["start"], json!({"line": 0, "character": character}), "at `{text}`");
        }
    }

    /// The `Option` paths of a `?`'s arms are the parser's, and no one wrote them.
    #[test]
    fn a_question_mark_has_no_hover() {
        let mut server = Server::new();
        let uri = "file:///q.rxt";
        did_open(&mut server, uri, "redextape", "fn f(o) { Option::Some(o? + 1) } f(Option::Some(1))");
        assert_eq!(ask_at(&mut server, "textDocument/hover", uri, 0, 24), serde_json::Value::Null);
        let v = ask_at(&mut server, "textDocument/hover", uri, 0, 10);
        assert_ne!(v, serde_json::Value::Null, "`Option` where it is written");
    }

    #[test]
    fn a_loop_label_has_no_hover_and_no_place_in_the_outline() {
        let mut server = Server::new();
        let uri = "file:///l.rxt";
        init_hierarchical(&mut server);
        did_open(&mut server, uri, "redextape", LABEL_RXT);
        for (line, character) in [(2, 0), (2, 1), (4, 25), (5, 21)] {
            let v = ask_at(&mut server, "textDocument/hover", uri, line, character);
            assert_eq!(v, serde_json::Value::Null, "at {line}:{character}");
        }
        let out = server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
        let outline = success_value(&out).to_string();
        assert!(outline.contains("\"n\"") && !outline.contains("'a"), "{outline}");
    }

    #[test]
    fn a_fn_with_a_pattern_parameter_hovers_with_its_head_as_written() {
        let mut server = Server::new();
        let uri = open_struct_patterns(&mut server);
        let v = ask_at(&mut server, "textDocument/hover", uri, 6, 27);
        assert_eq!(v["contents"]["value"], json!("fn norm(Point { x, y }: Point) -> Nat\n1 parameter"));
    }

    #[test]
    fn a_literal_in_a_struct_pattern_hovers() {
        let mut server = Server::new();
        let uri = open_struct_patterns(&mut server);
        let v = ask_at(&mut server, "textDocument/hover", uri, 4, 33);
        assert!(v["contents"].to_string().contains("Nat"), "{v}");
        assert_eq!(v["range"]["start"], json!({"line": 4, "character": 33}));
    }

    /// A struct `let`'s names reach the outline side by side, under the `fn` that holds the `let`.
    #[test]
    fn a_struct_let_patterns_names_reach_the_outline() {
        fn names(symbols: &serde_json::Value) -> String {
            let parts: Vec<String> = symbols
                .as_array()
                .expect("an array")
                .iter()
                .map(|s| match s.get("children") {
                    Some(c) if c.as_array().is_some_and(|c| !c.is_empty()) => {
                        format!("{}[{}]", s["name"].as_str().unwrap_or("?"), names(c))
                    }
                    _ => s["name"].as_str().unwrap_or("?").to_string(),
                })
                .collect();
            parts.join(" ")
        }
        let mut server = Server::new();
        let uri = open_struct_patterns(&mut server);
        let out = server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
        assert_eq!(names(&success_value(&out)), "Point[x y] norm f[x y]");
    }

    /// The binder walks into `return`'s value: `x` there goes to its `let`.
    #[test]
    fn definition_reaches_a_name_in_a_returns_value() {
        let mut server = Server::new();
        let src = "fn f(a) {\n    let x = a + 1;\n    return x;\n}\nf(1)\n";
        did_open(&mut server, "file:///r.rxt", "redextape", src);
        let out = server.handle(request(
            2,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///r.rxt"}, "position": {"line": 2, "character": 11}}),
        ));
        let v = success_value(&out);
        assert_eq!(v["range"]["start"], json!({"line": 1, "character": 8}), "the `let x`");
        assert_eq!(v["range"]["end"], json!({"line": 1, "character": 9}));
    }

    /// `x` is bound before a `let … else` and again by its pattern: the `else` sees the first, the rest of
    /// the block the second. The `?` after it names nothing, so `Option` has the source's two mentions.
    #[test]
    fn a_let_else_binds_its_names_for_the_rest_of_the_block_alone() {
        let mut server = Server::new();
        let src = "fn f(o) {\n    let x = 9;\n    let Option::Some(x) = o? else {\n        return Option::Some(x);\n    };\n    x\n}\n";
        did_open(&mut server, "file:///l.rxt", "redextape", src);
        for (line, character, start) in [(3, 28, (1, 8)), (5, 4, (2, 21))] {
            let at =
                json!({"textDocument": {"uri": "file:///l.rxt"}, "position": {"line": line, "character": character}});
            let v = success_value(&server.handle(request(2, "textDocument/definition", &at)));
            assert_eq!(v["range"]["start"], json!({"line": start.0, "character": start.1}), "from line {line}");
        }
        let at = json!({
            "textDocument": {"uri": "file:///l.rxt"}, "position": {"line": 2, "character": 8},
            "context": {"includeDeclaration": true}
        });
        let v = success_value(&server.handle(request(3, "textDocument/references", &at)));
        let lines: Vec<_> = v.as_array().unwrap().iter().map(|l| l["range"]["start"]["line"].clone()).collect();
        assert_eq!(lines, [json!(2), json!(3)], "{v}");
    }

    /// Shadowing, so a wrong answer is available: `x` is bound twice. `let x = x + 1;`'s
    /// right-hand `x` (line 1, character 8) is bound by the FIRST `let`, and line 2's bare `x`
    /// (character 0) is bound by the SECOND — the same fixture `nav_rxt`'s own doc names, one
    /// layer down. A name-keyed implementation cannot answer both: `binder` resolves each mention
    /// against the scope chain as it walks, rather than through `NameIndex::link`'s
    /// first-definition-wins rule.
    const NAV_RXT_SHADOWED: &str = "let x = 1;\nlet x = x + 1;\nx\n";

    #[test]
    fn definition_on_rxt_resolves_a_shadowed_name_to_its_own_binding() {
        let mut server = Server::new();
        did_open(&mut server, "file:///a.rxt", "redextape", NAV_RXT_SHADOWED);

        let out = server.handle(request(
            2,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///a.rxt"}, "position": {"line": 1, "character": 8}}),
        ));
        let v = success_value(&out);
        assert_eq!(v["uri"], "file:///a.rxt");
        assert_eq!(v["range"]["start"], json!({"line": 0, "character": 4}), "the FIRST let, not the second");
        assert_eq!(v["range"]["end"], json!({"line": 0, "character": 5}));

        let out = server.handle(request(
            2,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///a.rxt"}, "position": {"line": 2, "character": 0}}),
        ));
        let v = success_value(&out);
        assert_eq!(v["range"]["start"], json!({"line": 1, "character": 4}), "the SECOND let, not the first");
        assert_eq!(v["range"]["end"], json!({"line": 1, "character": 5}));
    }

    #[test]
    fn references_on_rxt_only_lists_mentions_of_the_same_binding() {
        // The same shadowed fixture, from the other direction: a name-keyed `references` would
        // answer both `x` mentions for either `let`, since both share the string `x`. The
        // binder-resolved index must keep the two bindings' references apart.
        let mut server = Server::new();
        did_open(&mut server, "file:///a.rxt", "redextape", NAV_RXT_SHADOWED);

        let ask = |server: &mut Server, line: u64, character: u64| {
            let out = server.handle(request(
                3,
                "textDocument/references",
                &json!({
                    "textDocument": {"uri": "file:///a.rxt"},
                    "position": {"line": line, "character": character},
                    "context": {"includeDeclaration": false}
                }),
            ));
            success_value(&out)
                .as_array()
                .expect("an array")
                .iter()
                .map(|l| (l["range"]["start"]["line"].as_u64(), l["range"]["start"]["character"].as_u64()))
                .collect::<Vec<_>>()
        };

        assert_eq!(
            ask(&mut server, 0, 4),
            vec![(Some(1), Some(8))],
            "the FIRST let's only reference is line 2's right-hand x, not line 3's"
        );
        assert_eq!(
            ask(&mut server, 1, 4),
            vec![(Some(2), Some(0))],
            "the SECOND let's only reference is line 3's bare x, not line 2's own right-hand x"
        );
    }

    /// The shadowed fixture in the rxML spelling. Each `let` is its own binding, as in redextape,
    /// and `main` is the program's value: an `.rxml` document served by redextape's parser would
    /// refuse this text, so a clean publish and these answers come from the rxML front-end.
    const NAV_RXML_SHADOWED: &str = "let x = 1\nlet x = x + 1\nlet main = x\n";

    #[test]
    fn an_rxml_document_navigates_by_its_own_bindings() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, "file:///a.rxml", "redextape_ml", NAV_RXML_SHADOWED);
        assert_eq!(published(&out).diagnostics, Vec::new());

        let definition = |server: &mut Server, line: u64, character: u64| {
            let out = server.handle(request(
                2,
                "textDocument/definition",
                &json!({"textDocument": {"uri": "file:///a.rxml"}, "position": {"line": line, "character": character}}),
            ));
            let v = success_value(&out);
            (v["range"]["start"].clone(), v["range"]["end"].clone())
        };
        assert_eq!(
            definition(&mut server, 1, 8),
            (json!({"line": 0, "character": 4}), json!({"line": 0, "character": 5})),
            "the FIRST let, not the second"
        );
        assert_eq!(
            definition(&mut server, 2, 11),
            (json!({"line": 1, "character": 4}), json!({"line": 1, "character": 5})),
            "the SECOND let, not the first"
        );

        let references = |server: &mut Server, line: u64, character: u64| {
            let out = server.handle(request(
                3,
                "textDocument/references",
                &json!({
                    "textDocument": {"uri": "file:///a.rxml"},
                    "position": {"line": line, "character": character},
                    "context": {"includeDeclaration": false}
                }),
            ));
            let v = success_value(&out);
            v.as_array()
                .expect("an array")
                .iter()
                .map(|l| (l["range"]["start"]["line"].as_u64(), l["range"]["start"]["character"].as_u64()))
                .collect::<Vec<_>>()
        };
        assert_eq!(references(&mut server, 0, 4), vec![(Some(1), Some(8))]);
        assert_eq!(references(&mut server, 1, 4), vec![(Some(2), Some(11))]);

        let out = server.handle(request(
            4,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxml"}}),
        ));
        let v = success_value(&out);
        let syms = v.as_array().expect("an array");
        let outline: Vec<_> = syms.iter().map(|s| (s["name"].as_str(), s["kind"].as_u64())).collect();
        // `main` is the program's value rather than a name anything can mention, so it is not listed.
        assert_eq!(outline, vec![(Some("x"), Some(13)), (Some("x"), Some(13))]);
        assert_eq!(syms[1]["selectionRange"]["start"], json!({"line": 1, "character": 4}), "the name, not the `let`");

        let out = did_open(&mut server, "file:///b.rxml", "redextape_ml", "let main = 1 + true\n");
        let messages: Vec<_> = published(&out).diagnostics.iter().map(|d| json!(d.message)).collect();
        assert_eq!(messages, vec![json!("expected `int`, found `bool`")]);

        // A `let rec` binds its name, not the whole item, so a definition lands on the `f` alone.
        did_open(&mut server, "file:///c.rxml", "redextape_ml", "let rec f n = n\nlet main = f 1\n");
        let out = server.handle(request(
            5,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///c.rxml"}, "position": {"line": 1, "character": 11}}),
        ));
        let range = &success_value(&out)["range"];
        assert_eq!(
            (&range["start"], &range["end"]),
            (&json!({"line": 0, "character": 8}), &json!({"line": 0, "character": 9}))
        );
    }

    /// An ML variant type, a function matching on it and a constructor call, one item a line.
    const SHAPES_RXML: &str = "type shape = Square of nat | Rect of nat * nat\nlet area (s : shape) = match s with Square n -> n * n | Rect (w, h) -> w * h\nlet main = area (Rect (2, 5))\n";

    /// The ranges of `v`'s locations as `((line, character), (line, character))`, sorted.
    fn line_ranges(v: &serde_json::Value) -> Vec<((u64, u64), (u64, u64))> {
        let pos =
            |p: &serde_json::Value| (p["line"].as_u64().expect("a line"), p["character"].as_u64().expect("a column"));
        let mut out: Vec<_> = v
            .as_array()
            .expect("an array")
            .iter()
            .map(|l| (pos(&l["range"]["start"]), pos(&l["range"]["end"])))
            .collect();
        out.sort_unstable();
        out
    }

    /// A constructor writes no type, so a type's references are its declaration and the annotation, and
    /// no empty range at a constructor; a constructor's own references are the declaration, the pattern
    /// and the call, and it hovers as its declaration writes it.
    #[test]
    fn ml_variant_types_and_constructors_navigate_and_hover() {
        let uri = "file:///s.rxml";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape_ml", SHAPES_RXML);
        assert_eq!(published(&out).diagnostics, Vec::new());
        let refs = |server: &mut Server, line: u64, character: u64| {
            let out = server.handle(request(
                5,
                "textDocument/references",
                &json!({
                    "textDocument": {"uri": uri},
                    "position": {"line": line, "character": character},
                    "context": {"includeDeclaration": true}
                }),
            ));
            line_ranges(&success_value(&out))
        };
        assert_eq!(refs(&mut server, 0, 7), [((0, 5), (0, 10)), ((1, 14), (1, 19))], "the type `shape`");
        assert_eq!(refs(&mut server, 1, 16), [((0, 5), (0, 10)), ((1, 14), (1, 19))], "from the annotation");
        let rect = [((0, 29), (0, 33)), ((1, 56), (1, 60)), ((2, 17), (2, 21))];
        for (line, character) in [(0, 30), (1, 56), (2, 17)] {
            assert_eq!(refs(&mut server, line, character), rect, "`Rect` from {line}:{character}");
        }
        let def = ask_at(&mut server, "textDocument/definition", uri, 1, 56);
        assert_eq!(
            def["range"],
            json!({"start": {"line": 0, "character": 29}, "end": {"line": 0, "character": 33}}),
            "the pattern's `Rect` is the declared one"
        );

        let hover = |server: &mut Server, line, character| {
            ask_at(server, "textDocument/hover", uri, line, character)["contents"]["value"]
                .as_str()
                .map(str::to_owned)
                .expect("a hover")
        };
        assert_eq!(hover(&mut server, 2, 17), "Rect of nat * nat\nA constructor of `shape`.");
        assert_eq!(hover(&mut server, 1, 37), "Square of nat\nA constructor of `shape`.");
        assert_eq!(hover(&mut server, 0, 6), "type shape\n| Square of nat\n| Rect of nat * nat");

        let out = server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
        let value = success_value(&out);
        let roots = value.as_array().expect("the hierarchical arm is an array");
        let outline: Vec<_> = roots
            .iter()
            .map(|s| {
                let children = s["children"].as_array().map_or_else(Vec::new, |c| {
                    c.iter().map(|c| (c["name"].as_str().expect("a name").to_owned(), c["kind"].clone())).collect()
                });
                (s["name"].as_str().expect("a name").to_owned(), s["kind"].clone(), children)
            })
            .collect();
        // An ML `let` is a variable to the outline, and `main` is the program's value, not listed.
        let (enum_, member, variable) = (json!(10), json!(22), json!(13));
        assert_eq!(
            outline,
            [
                ("shape".to_owned(), enum_, vec![("Square".to_owned(), member.clone()), ("Rect".to_owned(), member)]),
                ("area".to_owned(), variable, Vec::new()),
            ]
        );
        assert_eq!(
            roots[0]["selectionRange"],
            json!({"start": {"line": 0, "character": 5}, "end": {"line": 0, "character": 10}})
        );
        assert_eq!(
            roots[0]["range"],
            json!({"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 46}}),
            "the type's extent holds its constructors"
        );
        let selections: Vec<_> =
            roots[0]["children"].as_array().expect("children").iter().map(|c| c["selectionRange"].clone()).collect();
        assert_eq!(
            selections,
            [
                json!({"start": {"line": 0, "character": 13}, "end": {"line": 0, "character": 19}}),
                json!({"start": {"line": 0, "character": 29}, "end": {"line": 0, "character": 33}}),
            ]
        );

        let out = server.handle(request(
            7,
            "textDocument/formatting",
            &json!({"textDocument": {"uri": uri}, "options": {"tabSize": 4, "insertSpaces": true}}),
        ));
        assert_eq!(success_value(&out), serde_json::Value::Null, "nothing formats rxML source");
    }

    /// A `match` that misses a constructor is reported with the ML spelling of what it misses.
    #[test]
    fn an_incomplete_ml_match_names_the_missing_constructor() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let src = "type shape = Square of nat | Rect of nat * nat\nlet area s = match s with Square n -> n * n\nlet main = 0\n";
        let out = did_open(&mut server, "file:///i.rxml", "redextape_ml", src);
        let [diagnostic] = published(&out).diagnostics.try_into().expect("one diagnostic");
        assert_eq!(json!(diagnostic.message), json!("non-exhaustive match: `Rect (_, _)` is not covered"));
    }

    #[test]
    fn an_ml_outline_recovers_an_indented_declaration() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let src = "  let x =\n  let y = 2\n  let main = y";
        did_open(&mut server, "file:///a.rxml", "redextape_ml", src);
        let out = server.handle(request(
            2,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxml"}}),
        ));
        let v = success_value(&out);
        let [y] = v.as_array().expect("an array").as_slice() else { panic!("{v}") };
        assert_eq!(y["name"], "y");
        assert_eq!(y["selectionRange"]["start"], json!({"line": 1, "character": 6}));
    }

    #[test]
    fn an_ml_outline_recovers_a_declaration_followed_by_inline_main() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let src = "let x =\nlet y = 2 let main = y";
        let out = did_open(&mut server, "file:///a.rxml", "redextape_ml", src);
        let publish = published(&out);

        let out = server.handle(request(
            2,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxml"}}),
        ));
        let v = success_value(&out);
        let [y] = v.as_array().expect("an array").as_slice() else { panic!("{v}") };
        assert_eq!(y["name"], "y");
        assert_eq!(y["range"]["end"], json!({"line": 1, "character": 9}));
        let [diagnostic] = publish.diagnostics.as_slice() else { panic!("{:?}", publish.diagnostics) };
        assert_eq!(
            json!(diagnostic.message),
            json!("this `let` begins the next item, so the item above it is unfinished")
        );

        let out = server.handle(request(
            3,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///a.rxml"}, "position": {"line": 1, "character": 21}}),
        ));
        assert_eq!(
            success_value(&out)["range"],
            json!({"start": {"line": 1, "character": 4}, "end": {"line": 1, "character": 5}})
        );
    }

    #[test]
    fn an_ml_outline_includes_the_closing_parenthesis_of_a_body() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let src = "let f x = (x + 1)\nlet main = f 1";
        did_open(&mut server, "file:///a.rxml", "redextape_ml", src);
        let out = server.handle(request(
            2,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///a.rxml"}}),
        ));
        let v = success_value(&out);
        let [f] = v.as_array().expect("an array").as_slice() else { panic!("{v}") };
        assert_eq!(f["range"]["end"], json!({"line": 0, "character": 17}));
        assert_eq!(
            f["selectionRange"],
            json!({"start": {"line": 0, "character": 4}, "end": {"line": 0, "character": 5}})
        );
    }

    /// A type parameter and a value parameter share the name `x`, so a namespace-blind binder has a
    /// wrong answer for every type use: five `x`s are types (`<x>` and four uses) and one, the first
    /// parameter, is a value.
    const NAV_RXT_TYPE_PARAM: &str = "fn pick<x>(x: x, y: x) -> x {\n    let z: x = y;\n    z\n}\n";

    #[test]
    fn a_type_parameter_navigates_apart_from_a_value_of_its_name() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///t.rxt", "redextape", NAV_RXT_TYPE_PARAM);

        // `z: x` on line 2 is a type use, so its definition is `<x>`, not the parameter `x`.
        let out = server.handle(request(
            2,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///t.rxt"}, "position": {"line": 1, "character": 11}}),
        ));
        let v = success_value(&out);
        assert_eq!(v["range"]["start"], json!({"line": 0, "character": 8}), "`<x>`, not the value `x`");

        // `<x>`'s references are the four type uses and not the value parameter at character 11.
        let out = server.handle(request(
            3,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": "file:///t.rxt"},
                "position": {"line": 0, "character": 8},
                "context": {"includeDeclaration": false}
            }),
        ));
        let refs: Vec<_> = success_value(&out)
            .as_array()
            .expect("an array")
            .iter()
            .map(|l| (l["range"]["start"]["line"].as_u64(), l["range"]["start"]["character"].as_u64()))
            .collect();
        assert_eq!(refs, vec![(Some(0), Some(14)), (Some(0), Some(20)), (Some(0), Some(26)), (Some(1), Some(11))]);

        // The outline holds the `fn` and its `let`, and neither kind of parameter.
        let out = server.handle(request(
            4,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///t.rxt"}}),
        ));
        let value = success_value(&out);
        let roots = value.as_array().expect("the hierarchical arm is an array");
        let names: Vec<_> = roots.iter().map(|s| s["name"].as_str().expect("a name")).collect();
        assert_eq!(names, vec!["pick"]);
        let children: Vec<_> = roots[0]["children"]
            .as_array()
            .expect("`pick` has children")
            .iter()
            .map(|s| s["name"].as_str().expect("a name"))
            .collect();
        assert_eq!(children, vec!["z"]);

        // The fixture is already canonical, annotations included, so formatting has nothing to change.
        let rxt = Language::from_language_id("redextape").expect("a served form");
        assert_eq!(rxt.format(NAV_RXT_TYPE_PARAM).as_deref(), Some(NAV_RXT_TYPE_PARAM));
        assert_eq!(format_edits(&mut server, "file:///t.rxt"), Some(Vec::new()));
    }

    /// A list loop: the body's `x` is the loop variable, the list's `x` the `let` the loop shadows, and a
    /// compound assignment's target is a reference to the variable it stores to.
    #[test]
    fn a_list_loop_binds_its_variable_for_the_body_and_reads_its_list_outside() {
        let src = "let x = 1; let mut s = 0; for x in [x] { s += x; } s";
        let col = |needle: &str| u64::try_from(src.find(needle).expect("the fixture holds it")).expect("fits");
        let mut server = Server::new();
        did_open(&mut server, "file:///a.rxt", "redextape", src);
        let definition = |server: &mut Server, character: u64| {
            let out = server.handle(request(
                2,
                "textDocument/definition",
                &json!({"textDocument": {"uri": "file:///a.rxt"}, "position": {"line": 0, "character": character}}),
            ));
            success_value(&out)["range"]["start"]["character"].as_u64()
        };
        assert_eq!(definition(&mut server, col("x; }")), Some(col("x in")), "the body's `x` is the loop variable");
        assert_eq!(definition(&mut server, col("x] {")), Some(col("x = 1")), "the list's `x` is the outer `let`");

        let out = server.handle(request(
            3,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": "file:///a.rxt"},
                "position": {"line": 0, "character": col("s = 0")},
                "context": {"includeDeclaration": false}
            }),
        ));
        let refs: Vec<_> = success_value(&out)
            .as_array()
            .expect("an array")
            .iter()
            .map(|l| l["range"]["start"]["character"].as_u64())
            .collect();
        let tail = u64::try_from(src.rfind('s').expect("the tail")).expect("fits");
        assert_eq!(refs, vec![Some(col("s +=")), Some(tail)], "`s +=` and the tail `s`");
    }

    /// An `assert`'s condition is a use like any other: from its `x`, definition finds the `let` and
    /// references find both mentions, the condition's and the tail's.
    #[test]
    fn definition_and_references_reach_an_asserts_condition() {
        let mut server = Server::new();
        did_open(&mut server, "file:///a.rxt", "redextape", "let x = 1;\nassert(x > 0);\nx\n");

        let out = server.handle(request(
            2,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///a.rxt"}, "position": {"line": 1, "character": 7}}),
        ));
        let v = success_value(&out);
        assert_eq!(v["range"]["start"], json!({"line": 0, "character": 4}), "the condition's x is the let's");

        let out = server.handle(request(
            3,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": "file:///a.rxt"},
                "position": {"line": 0, "character": 4},
                "context": {"includeDeclaration": false}
            }),
        ));
        let found: Vec<_> = success_value(&out)
            .as_array()
            .expect("an array")
            .iter()
            .map(|l| (l["range"]["start"]["line"].as_u64(), l["range"]["start"]["character"].as_u64()))
            .collect();
        assert_eq!(found, vec![(Some(1), Some(7)), (Some(2), Some(0))], "the condition's x, then the tail's");
    }

    #[test]
    fn hover_off_anything_this_server_can_say_nothing_about_is_null() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///a.rxlambda", "redextape_lambda", "λx. x");
        let out = server.handle(request(
            7,
            "textDocument/hover",
            &json!({ "textDocument": { "uri": "file:///a.rxlambda" }, "position": { "line": 0, "character": 3 } }),
        ));
        assert_eq!(success_value(&out), serde_json::Value::Null);
    }

    #[test]
    fn hover_over_the_three_text_forms_that_dispatch_answers_each_documents_own_content() {
        // `hover_off_anything_this_server_can_say_nothing_about_is_null` above only ever opens a
        // `.rxlambda` document, and `Language::hover`'s `Lambda` arm is a hard-coded `None` that
        // never calls into `redextape_core::hover`, never looks up the document, and never computes
        // an offset. So that test alone never proves the document lookup or the offset computation
        // run for the three forms that DO dispatch.
        //
        // **EACH FORM IS DRIVEN AT A POSITION WITH REAL CONTENT, NOT ONE CHOSEN TO HAVE NOTHING TO
        // SAY.** Three `null`s prove far less than three distinct sentences would: a crossed
        // dispatch — `.tm`'s request reaching `hover::rxm`, or `self.documents` handing back the wrong
        // document for a URI — usually ALSO answers `null`, because a `.tm` rule grammar has nothing
        // to say about `.rxt` source and vice versa (true of every pairing this test exercises).
        // A null-only assertion cannot tell "wired correctly, nothing here" from "wired
        // backward, nothing there either"; requiring each answer to be that document's OWN content
        // needs BOTH the right document AND the right language handler to line up, so a crossed
        // dispatch shows up as the wrong text (or nothing) instead of passing by coincidence.
        //
        // No null case here: `redextape_core::hover`'s own test modules already cover the null rule
        // at the logic level (`rxt`'s `a_cursor_on_nothing_answers_nothing`, `tm`'s
        // `a_malformed_rule_line_answers_nothing`), so this test's job is the dispatch plumbing
        // around them, not re-proving that a position with nothing to say answers nothing.
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///a.rxt", "redextape", "let x = 1;\nx");
        did_open(&mut server, "file:///a.tm", "redextape_tm", NAV_TM);
        did_open(&mut server, "file:///a.rxm", "redextape_rxm", "result Nat\nf:\n\tret\n");

        // rxt: the literal `1` on line 0 — its own "Int" row. tm: the DEFINITION of state `scan` on
        // line 2, character 6 (`state scan:` — the keyword itself has nothing to say) — its own rule
        // count, asserted by the word "rule" rather than by the name `scan`, since a crossed dispatch into
        // `hover::rxm`'s label fallback would answer "label state scan" for this position (`.rxm`'s
        // label grammar reads any colon-terminated line as a label, `state scan` included) and a
        // `scan`-only assertion would not catch that. rxm: the `r` of `ret` on line 2, character 1.
        for (uri, line, character, own_content) in
            [("file:///a.rxt", 0, 8, "Int"), ("file:///a.tm", 2, 6, "rule"), ("file:///a.rxm", 2, 1, "ret")]
        {
            let out = server.handle(request(
                7,
                "textDocument/hover",
                &json!({ "textDocument": { "uri": uri }, "position": { "line": line, "character": character } }),
            ));
            let value = success_value(&out);
            let text = value["contents"]["value"].as_str();
            assert_eq!(
                text.map(|t| t.contains(own_content)),
                Some(true),
                "hover over {uri} should answer its own content (containing `{own_content}`), got {value}"
            );
        }
    }

    #[test]
    fn a_hover_request_this_server_cannot_read_is_an_error_not_a_null() {
        // The same rule `invalid_params` states for the other four handlers: a request that did not
        // PARSE is not a question with no answer.
        let mut server = Server::new();
        let out =
            server.handle(request(8, "textDocument/hover", &json!({ "textDocument": { "uri": "file:///a.tm" } })));
        assert_eq!(error_of(&out).code, ErrorCodes::InvalidParams);
    }

    #[test]
    fn the_markup_kind_is_the_one_the_client_advertised() {
        // Two servers, two handshakes, one answer type. A client that lists neither format gets
        // plaintext, which is the conservative default and what a client omitting the field means.
        let answer = redextape_core::hover::HoverAnswer {
            title: "t".to_string(),
            lines: vec!["l".to_string()],
            span: redextape_core::Span { start: 0, end: 1 },
        };

        let mut plain = Server::new();
        plain.handle(request(1, "initialize", &json!({ "capabilities": {} })));
        assert_eq!(plain.markup(&answer).kind, MarkupKind::PlainText);
        assert_eq!(plain.markup(&answer).value, "t\nl");

        let mut md = Server::new();
        md.handle(request(
            1,
            "initialize",
            &json!({ "capabilities": { "textDocument": { "hover": { "contentFormat": ["markdown", "plaintext"] } } } }),
        ));
        assert_eq!(md.markup(&answer).kind, MarkupKind::Markdown);
        // Full equality, not `starts_with`: the markdown branch joins with `"\n\n"` while the
        // plaintext branch above joins with `"\n"`. A `starts_with("```\nt\n```")` check is
        // satisfied by EITHER separator — `"```\nt\n```\nl"` (the plaintext separator, copy-pasted
        // into this branch by mistake) still starts with that prefix — so only a full-value
        // assertion can catch the separator itself going wrong.
        assert_eq!(md.markup(&answer).value, "```\nt\n```\n\nl");
    }

    // --- `match` ---

    const MATCH_SUM: &str = "fn sum(xs) { match xs { [] => 0, [h, t @ ..] => h + sum(t) } } sum([1, 2, 3])";

    #[test]
    fn definition_survives_a_malformed_match_statement() {
        for broken_match in ["match 0 { | 0 => {} }", "match 0 {}"] {
            let src = format!("fn f() {{ {broken_match} let y = 1; y }} f()");
            let mut server = Server::new();
            did_open(&mut server, "file:///m.rxt", "redextape", &src);
            let use_at = src.rfind('y').expect("fixture");
            let out = server.handle(request(
                2,
                "textDocument/definition",
                &json!({"textDocument": {"uri": "file:///m.rxt"}, "position": {"line": 0, "character": use_at}}),
            ));
            let def_at = src.find('y').expect("fixture");
            let v = success_value(&out);
            assert_eq!(v["range"]["start"], json!({"line": 0, "character": def_at}), "{src}");
            assert_eq!(v["range"]["end"], json!({"line": 0, "character": def_at + 1}), "{src}");
        }
    }

    /// The `t` in `sum(t)` is bound by the list pattern's rest, not by anything outside the arm.
    #[test]
    fn definition_from_an_arm_body_lands_on_its_pattern() {
        let mut server = Server::new();
        did_open(&mut server, "file:///m.rxt", "redextape", MATCH_SUM);
        let use_at = MATCH_SUM.find("sum(t)").expect("fixture") + 4;
        let out = server.handle(request(
            2,
            "textDocument/definition",
            &json!({"textDocument": {"uri": "file:///m.rxt"}, "position": {"line": 0, "character": use_at}}),
        ));
        let v = success_value(&out);
        let def_at = MATCH_SUM.find("t @").expect("fixture");
        assert_eq!(v["range"]["start"], json!({"line": 0, "character": def_at}));
        assert_eq!(v["range"]["end"], json!({"line": 0, "character": def_at + 1}));
    }

    /// Alternatives that bind the same name bind one variable: references from the first `x` list the
    /// second alternative's `x` and the body's.
    #[test]
    fn references_from_an_alternative_list_every_alternative_and_the_body() {
        let src = "match (0, 5) { (x, 0) | (0, x) => x, _ => 9 }";
        let mut server = Server::new();
        did_open(&mut server, "file:///m.rxt", "redextape", src);
        let xs: Vec<usize> = src.match_indices('x').map(|(i, _)| i).collect();
        let out = server.handle(request(
            3,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": "file:///m.rxt"},
                "position": {"line": 0, "character": xs[0]},
                "context": {"includeDeclaration": false}
            }),
        ));
        let got: Vec<_> = success_value(&out)
            .as_array()
            .expect("an array")
            .iter()
            .map(|l| l["range"]["start"]["character"].as_u64())
            .collect();
        assert_eq!(got, vec![Some(xs[1] as u64), Some(xs[2] as u64)]);
    }

    /// A pattern's names are an arm's locals, as a closure's parameters are, so the outline holds `sum`
    /// and nothing under it.
    #[test]
    fn a_patterns_names_stay_out_of_the_outline() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///m.rxt", "redextape", MATCH_SUM);
        let out = server.handle(request(
            4,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///m.rxt"}}),
        ));
        let value = success_value(&out);
        let roots = value.as_array().expect("the hierarchical arm is an array");
        let names: Vec<_> = roots.iter().map(|s| s["name"].as_str()).collect();
        assert_eq!(names, vec![Some("sum")]);
        let children = roots[0]["children"].as_array().map_or(0, Vec::len);
        assert_eq!(children, 0, "no pattern name under `sum`: {value}");
    }

    /// A literal in a pattern hovers as one in an expression does.
    #[test]
    fn a_pattern_literal_hovers() {
        let src = "fn c(n) { match n { 0 | 1 => 10, x if x > 10 => 20, _ => 30 } } [c(1), c(11), c(5)]";
        let mut server = Server::new();
        did_open(&mut server, "file:///m.rxt", "redextape", src);
        let at = src.find("0 |").expect("fixture");
        let out = server.handle(request(
            5,
            "textDocument/hover",
            &json!({"textDocument": {"uri": "file:///m.rxt"}, "position": {"line": 0, "character": at}}),
        ));
        let v = success_value(&out);
        assert!(v["contents"].to_string().contains("Int"), "{v}");
        assert_eq!(v["range"]["start"], json!({"line": 0, "character": at}));
    }

    /// `name @ pattern` in a `match`, and a range with an end of each kind.
    const AT_AND_RANGE: &str = "match (7, 'q') { all @ (n @ -5..=9, 'a'..='z') => n + all.0, _ => 0 }";

    fn open_at_and_range(server: &mut Server) -> &'static str {
        let uri = "file:///m.rxt";
        init_hierarchical(server);
        let out = did_open(server, uri, "redextape", AT_AND_RANGE);
        assert_eq!(published(&out).diagnostics, Vec::new());
        uri
    }

    /// A name before an `@` is a binding of its arm: the body's mention goes to it, and its references are
    /// itself and that mention.
    #[test]
    fn a_name_before_an_at_has_a_definition_and_references() {
        let mut server = Server::new();
        let uri = open_at_and_range(&mut server);
        for (name, written, read) in [("all", "all @", "all.0"), ("n", "n @", "n + all")] {
            let [def, usage] = [written, read].map(|s| AT_AND_RANGE.find(s).expect("fixture") as u64);
            let end = |start: u64| start + name.len() as u64;
            let v = ask_at(&mut server, "textDocument/definition", uri, 0, usage);
            assert_eq!(ranges(&json!([v])), [(0, def, end(def))], "`{name}`");
            let refs = references_with_declaration(&mut server, uri, 0, def);
            assert_eq!(refs, [(0, def, end(def)), (0, usage, end(usage))], "`{name}`");
        }
    }

    /// A name before an `@` hovers as any name a pattern binds does, with no answer, and never as the
    /// builtin it is spelled like.
    #[test]
    fn a_name_before_an_at_does_not_hover_as_a_builtin() {
        let mut server = Server::new();
        let uri = "file:///h.rxt";
        let src = "match [1] { head @ [_, ..] => head.len(), xs => head(xs) }";
        did_open(&mut server, uri, "redextape", src);
        let hover = |server: &mut Server, at: &str| {
            ask_at(server, "textDocument/hover", uri, 0, src.find(at).expect("fixture") as u64)
        };
        assert_eq!(hover(&mut server, "head @"), json!(null));
        assert_eq!(hover(&mut server, "head.len"), json!(null));
        assert!(hover(&mut server, "head(xs)")["contents"].to_string().contains("first element"));
    }

    /// Each end of a range hovers as that literal alone, over its own text, the `-` of a negative one
    /// included; the `..=` between them is no literal.
    #[test]
    fn a_ranges_end_hovers_as_its_literal() {
        let mut server = Server::new();
        let uri = open_at_and_range(&mut server);
        for (end, ty) in [("-5", "Int"), ("9,", "Int"), ("'a'", "Char"), ("'z'", "Char")] {
            let at = AT_AND_RANGE.find(end).expect("fixture");
            let v = ask_at(&mut server, "textDocument/hover", uri, 0, at as u64);
            assert!(v["contents"].to_string().contains(ty), "{end}: {v}");
            let width = end.trim_end_matches(',').len();
            assert_eq!(ranges(&json!([v])), [(0, at as u64, (at + width) as u64)], "{end}");
        }
        let dots = AT_AND_RANGE.find("..=").expect("fixture") as u64;
        assert_eq!(ask_at(&mut server, "textDocument/hover", uri, 0, dots), json!(null));
    }

    /// A number past every `Nat` hovers as nothing, since any number shown for it would be another one. The
    /// rest of its statement still answers.
    #[test]
    fn a_number_past_every_nat_does_not_hover() {
        let mut server = Server::new();
        let uri = "file:///n.rxt";
        let src = "let t = (1, 2); (t.18446744073709551616, 18446744073709551617, \
                   match 3 { 18446744073709551618 | 0..=18446744073709551619 => 4, _ => 5 })";
        did_open(&mut server, uri, "redextape", src);
        let hover = |server: &mut Server, at: &str| {
            ask_at(server, "textDocument/hover", uri, 0, src.find(at).expect("fixture") as u64)
        };
        for n in 6..=9 {
            assert_eq!(hover(&mut server, &format!("1844674407370955161{n}")), json!(null), "ends in {n}");
        }
        for n in ["3 {", "4,", "5 })"] {
            assert!(hover(&mut server, n)["contents"].to_string().contains("Int"), "{n}");
        }
        let v = ask_at(&mut server, "textDocument/definition", uri, 0, src.find("t.1").expect("fixture") as u64);
        assert_eq!(ranges(&json!([v])), [(0, 4, 5)]);
    }

    /// A `let`'s name before the `@` stands in the outline beside the names its pattern binds.
    #[test]
    fn a_lets_name_before_an_at_reaches_the_outline() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///l.rxt", "redextape", "let p @ (a, b) = (1, 2);\np.0 + a + b");
        assert_eq!(outline_of(&mut server, "file:///l.rxt"), "p a b");
    }

    /// Definition, references and hover reach what stands under an `@`: a declared `enum` and its variant, a
    /// `struct` and its field, and a library path, whose hover is the pattern walk's and not a declaration's.
    #[test]
    fn a_path_under_an_at_navigates_and_hovers() {
        let mut server = Server::new();
        let uri = "file:///w.rxt";
        let src = "enum E { V(Int) }\n\
                   struct P { x: Int }\n\
                   let a = match E::V(3) { _w @ E::V(n @ 1..=9) => n, _ => 0 };\n\
                   let b = match Option::Some(a) { _w @ Option::Some(k) => k, Option::None => 0 };\n\
                   match (P { x: b }) { _w @ P { x: n @ 0..18 } => n, _ => 1 }";
        init_hierarchical(&mut server);
        assert_eq!(published(&did_open(&mut server, uri, "redextape", src)).diagnostics, Vec::new());
        // The column of `name` in `written`, which line `line` holds under an `@`.
        let col = |line: usize, written: &str, name: &str| {
            let at = src.lines().nth(line).expect("a line").find(written).expect("in the line");
            (at + written.find(name).expect("in the text")) as u64
        };
        let cases = [
            (2, col(2, "@ E::V", "E"), (0, 5, 6), "enum E\nV(Int)"),
            (2, col(2, "@ E::V", "V"), (0, 9, 10), "E::V : (Int) -> E\nA variant of `E`."),
            (4, col(4, "@ P {", "P"), (1, 7, 8), "struct P\nx: Int"),
            (4, col(4, "@ P { x", "x"), (1, 11, 12), "x: Int"),
        ];
        for (line, at, def, hover) in cases {
            let v = ask_at(&mut server, "textDocument/definition", uri, line, at);
            assert_eq!(ranges(&json!([v])), [def], "{hover}");
            let refs = references_with_declaration(&mut server, uri, def.0, def.1);
            assert!(refs.contains(&(line, at, at + 1)), "{hover}: {refs:?}");
            let v = ask_at(&mut server, "textDocument/hover", uri, line, at);
            assert_eq!(v["contents"]["value"], json!(hover));
        }
        for (name, head) in [("Option", "enum Option<T>\n"), ("Some", "Option::Some : (T) -> Option<T>\n")] {
            let v = ask_at(&mut server, "textDocument/hover", uri, 3, col(3, "@ Option::Some", name));
            assert!(v["contents"]["value"].as_str().is_some_and(|text| text.starts_with(head)), "{name}: {v}");
        }
    }

    /// An alias cannot build or match a value, and each place that tries still leads to the alias: its
    /// definition, its references and its hover.
    #[test]
    fn a_refused_use_of_an_alias_goes_to_the_alias() {
        let mut server = Server::new();
        let uri = "file:///r.rxt";
        let src = "struct Point { x: Int }\n\
                   type P = Point;\n\
                   type O = Option<Int>;\n\
                   let p = P { x: 1 };\n\
                   let n = match O::Some(1) { O::Some(n) => n, _ => 0 };\n\
                   match p { P { x } => x + n, _ => n }";
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape", src);
        let refused =
            |d: &&gen_lsp_types::Diagnostic| format!("{:?}", d.message).contains("is a type alias and cannot");
        assert_eq!(published(&out).diagnostics.iter().filter(refused).count(), 4, "{out:?}");
        for (def, uses, hover) in [
            ((1, 5, 6), [(3, 8, 9), (5, 10, 11)], "type P = Point"),
            ((2, 5, 6), [(4, 14, 15), (4, 27, 28)], "type O = Option<Int>"),
        ] {
            for (line, at, _) in uses {
                let v = ask_at(&mut server, "textDocument/definition", uri, line, at);
                assert_eq!(ranges(&json!([v])), [def], "{line}:{at}");
                let v = ask_at(&mut server, "textDocument/hover", uri, line, at);
                assert_eq!(v["contents"]["value"], json!(hover), "{line}:{at}");
            }
            let refs = references_with_declaration(&mut server, uri, def.0, def.1);
            assert_eq!(refs, [def, uses[0], uses[1]], "{hover}");
        }
    }

    // --- The standard library: a library method is an unresolved mention, hover names it ---

    /// A program that calls two library methods and builds a range.
    const STDLIB: &str = "let a = [1].map(|x| x).len();\n(0..2).len() + a";

    /// The server's answer to `method` at `line`/`character` in `file:///s.rxt`, holding `STDLIB`.
    fn ask_stdlib(method: &str, line: u64, character: u64) -> serde_json::Value {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///s.rxt", "redextape", STDLIB);
        let out = server.handle(request(
            4,
            method,
            &json!({
                "textDocument": {"uri": "file:///s.rxt"},
                "position": {"line": line, "character": character},
                "context": {"includeDeclaration": true}
            }),
        ));
        success_value(&out)
    }

    #[test]
    fn a_program_using_the_library_has_no_diagnostics() {
        let mut server = Server::new();
        let out = did_open(&mut server, "file:///s.rxt", "redextape", STDLIB);
        assert_eq!(published(&out).diagnostics, vec![]);
    }

    #[test]
    fn a_library_method_hovers_as_the_library_one() {
        let value = ask_stdlib("textDocument/hover", 0, 12);
        let text = value["contents"]["value"].as_str().unwrap_or_default();
        assert!(text.contains("List::map : (List<t0>, (t0) -> t1) -> List<t1>"), "{value}");
        assert!(text.contains("standard library"), "{value}");
    }

    #[test]
    fn a_library_method_has_no_definition() {
        assert_eq!(ask_stdlib("textDocument/definition", 0, 12), serde_json::Value::Null);
    }

    #[test]
    fn references_on_a_library_method_list_each_call_of_it() {
        let value = ask_stdlib("textDocument/references", 0, 24);
        let lines: Vec<_> =
            value.as_array().expect("an array").iter().map(|l| l["range"]["start"]["line"].clone()).collect();
        assert_eq!(lines, vec![json!(0), json!(1)], "{value}");
    }

    #[test]
    fn the_outline_holds_only_the_programs_own_names() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///s.rxt", "redextape", STDLIB);
        let out = server.handle(request(
            5,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///s.rxt"}}),
        ));
        let value = success_value(&out);
        let names: Vec<_> = value.as_array().expect("an array").iter().map(|s| s["name"].clone()).collect();
        assert_eq!(names, vec![json!("a")]);
    }

    /// An rxML program naming `List.map` and `List.length` beside a user function `map`.
    const ML_LIBRARY: &str = "let map f x = f (f x)\n\
        let main = map (fun n -> n + 1) 0 + List.length (List.map (fun n -> n) [1; 2]) + List.length [3]\n";

    /// The server's answer to `method` at `needle`'s `nth` occurrence, plus `skip` bytes, in `ML_LIBRARY`.
    fn ask_ml_library(method: &str, needle: &str, nth: usize, skip: usize) -> serde_json::Value {
        let (line, text) = ML_LIBRARY.lines().enumerate().find(|(_, l)| l.contains(needle)).expect("fixture");
        let character = text.match_indices(needle).nth(nth).expect("fixture").0 + skip;
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///l.rxml", "redextape_ml", ML_LIBRARY);
        let out = server.handle(request(
            4,
            method,
            &json!({
                "textDocument": {"uri": "file:///l.rxml"},
                "position": {"line": line, "character": character},
                "context": {"includeDeclaration": true}
            }),
        ));
        success_value(&out)
    }

    #[test]
    fn an_rxml_program_naming_the_library_has_no_diagnostics() {
        let mut server = Server::new();
        let out = did_open(&mut server, "file:///l.rxml", "redextape_ml", ML_LIBRARY);
        assert_eq!(published(&out).diagnostics, vec![]);
    }

    #[test]
    fn either_half_of_a_library_name_hovers_as_the_library_function() {
        for skip in [0, "List.".len()] {
            let value = ask_ml_library("textDocument/hover", "List.map", 0, skip);
            let text = value["contents"]["value"].as_str().unwrap_or_default();
            assert!(text.contains("List.map : ('a -> 'b) -> 'a list -> 'b list"), "{value}");
            assert!(text.contains("The list of the function applied to each item."), "{value}");
            assert!(text.contains("standard library"), "{value}");
        }
    }

    #[test]
    fn a_library_function_has_no_definition() {
        assert_eq!(ask_ml_library("textDocument/definition", "List.map", 0, 5), serde_json::Value::Null);
    }

    #[test]
    fn references_keep_a_library_function_apart_from_a_users_name() {
        let starts = |value: serde_json::Value| -> Vec<serde_json::Value> {
            value.as_array().expect("an array").iter().map(|l| l["range"]["start"].clone()).collect()
        };
        let line1 = ML_LIBRARY.lines().nth(1).expect("fixture");
        let at = |needle: &str, nth: usize| json!({"line": 1, "character": line1.match_indices(needle).nth(nth).expect("fixture").0});
        assert_eq!(starts(ask_ml_library("textDocument/references", "List.map", 0, 5)), vec![at("List.map", 0)]);
        assert_eq!(
            starts(ask_ml_library("textDocument/references", "List.length", 1, 0)),
            vec![at("List.length", 0), at("List.length", 1)]
        );
        assert_eq!(
            starts(ask_ml_library("textDocument/references", "map (", 0, 0)),
            vec![json!({"line": 0, "character": 4}), at("map (", 0)]
        );
    }

    #[test]
    fn the_rxml_outline_holds_no_library_function() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///l.rxml", "redextape_ml", ML_LIBRARY);
        let out = server.handle(request(
            5,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///l.rxml"}}),
        ));
        let value = success_value(&out);
        let names: Vec<_> = value.as_array().expect("an array").iter().map(|s| s["name"].clone()).collect();
        // `let main = …` is the program's value, which the outline never lists.
        assert_eq!(names, vec![json!("map")], "{value}");
    }

    #[test]
    fn formatting_keeps_a_ranges_parentheses() {
        let mut server = Server::new();
        did_open(&mut server, "file:///s.rxt", "redextape", STDLIB);
        let edits = format_edits(&mut server, "file:///s.rxt").expect("a formattable file");
        assert_eq!(edits[0].new_text, "let a = [1].map(|x| x).len();\n(0..2).len() + a\n");
    }

    // --- The library's `Option`: a type the program sees and does not declare ---

    /// A program naming the library's `Option` in an annotation and a path, and calling one of its methods.
    const OPTION: &str = "let x: Option<Nat> = Option::Some(1);\nx.unwrap_or(0)";

    /// The server's answer to `method` at `line`/`character` in `file:///o.rxt`, holding `src`.
    fn ask_option(src: &str, method: &str, line: u64, character: u64) -> serde_json::Value {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///o.rxt", "redextape", src);
        let out = server.handle(request(
            4,
            method,
            &json!({
                "textDocument": {"uri": "file:///o.rxt"},
                "position": {"line": line, "character": character},
                "context": {"includeDeclaration": true}
            }),
        ));
        success_value(&out)
    }

    #[test]
    fn a_program_using_the_library_option_has_no_diagnostics() {
        let mut server = Server::new();
        let out = did_open(&mut server, "file:///o.rxt", "redextape", OPTION);
        assert_eq!(published(&out).diagnostics, vec![]);
    }

    #[test]
    fn the_library_option_hovers_as_its_declaration_at_an_annotation_and_a_path() {
        for character in [7, 21] {
            let value = ask_option(OPTION, "textDocument/hover", 0, character);
            let text = value["contents"]["value"].as_str().unwrap_or_default();
            assert!(text.contains("enum Option<T>"), "{value}");
            assert!(text.contains("Some(T)"), "{value}");
            assert!(text.contains("A value that may be missing"), "{value}");
            assert!(text.contains("standard library"), "{value}");
        }
    }

    #[test]
    fn a_library_variant_hovers_at_a_path_and_not_bare() {
        let value = ask_option(OPTION, "textDocument/hover", 0, 29);
        let text = value["contents"]["value"].as_str().unwrap_or_default();
        assert!(text.contains("Option::Some : (T) -> Option<T>"), "{value}");
        assert!(text.contains("A variant of `Option<T>`."), "{value}");
        assert!(text.contains("standard library"), "{value}");
        assert_eq!(ask_option("Some(1)", "textDocument/hover", 0, 1), serde_json::Value::Null);
    }

    #[test]
    fn the_library_option_has_no_definition() {
        assert_eq!(ask_option(OPTION, "textDocument/definition", 0, 7), serde_json::Value::Null);
        assert_eq!(ask_option(OPTION, "textDocument/definition", 0, 29), serde_json::Value::Null);
    }

    #[test]
    fn references_on_the_library_option_list_its_annotation_and_its_path() {
        let value = ask_option(OPTION, "textDocument/references", 0, 7);
        let starts: Vec<_> = value.as_array().expect("an array").iter().map(|l| l["range"]["start"].clone()).collect();
        assert_eq!(starts, vec![json!({"line": 0, "character": 7}), json!({"line": 0, "character": 21})], "{value}");
    }

    #[test]
    fn the_outline_holds_no_row_for_the_library_option() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///o.rxt", "redextape", OPTION);
        let out = server.handle(request(
            5,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///o.rxt"}}),
        ));
        let value = success_value(&out);
        let names: Vec<_> = value.as_array().expect("an array").iter().map(|s| s["name"].clone()).collect();
        assert_eq!(names, vec![json!("x")]);
    }

    /// A program calling the two library `len`s, a list's on line 0 and a string's on line 1, and
    /// `to_string` on line 2.
    const SHARED_LEN: &str = "let n = [1].len();\nlet s = \"ab\".len();\n(n + s).to_string() + \"!\"";

    /// The server's answer to `method` at `line`/`character` in `file:///l.rxt`, holding `SHARED_LEN`.
    fn ask_shared_len(method: &str, line: u64, character: u64) -> serde_json::Value {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///l.rxt", "redextape", SHARED_LEN);
        let out = server.handle(request(
            4,
            method,
            &json!({
                "textDocument": {"uri": "file:///l.rxt"},
                "position": {"line": line, "character": character},
                "context": {"includeDeclaration": true}
            }),
        ));
        success_value(&out)
    }

    /// Each `len` hovers as the one its receiver picks, and only that one.
    #[test]
    fn a_shared_method_name_hovers_as_the_method_its_receiver_picks() {
        let mut server = Server::new();
        let out = did_open(&mut server, "file:///l.rxt", "redextape", SHARED_LEN);
        assert_eq!(published(&out).diagnostics, vec![]);
        for (line, character, mine, other) in [
            (0, 12, "List::len : (List<t0>) -> Nat", "String::len"),
            (1, 13, "String::len : (String) -> Nat", "List::len"),
        ] {
            let value = ask_shared_len("textDocument/hover", line, character);
            let text = value["contents"]["value"].as_str().unwrap_or_default();
            assert!(text.contains(mine), "line {line}: {value}");
            assert!(!text.contains(other), "line {line}: {value}");
            assert!(text.contains("standard library"), "line {line}: {value}");
        }
        let value = ask_shared_len("textDocument/hover", 2, 9);
        assert!(value["contents"]["value"].as_str().unwrap_or_default().contains("Nat::to_string : (Nat) -> String"));
    }

    #[test]
    fn a_shared_method_name_has_no_definition() {
        assert_eq!(ask_shared_len("textDocument/definition", 0, 12), serde_json::Value::Null);
        assert_eq!(ask_shared_len("textDocument/definition", 1, 13), serde_json::Value::Null);
    }

    /// References group a library name by its spelling, as they do for any name with no definition, so
    /// both `len`s answer each other.
    #[test]
    fn references_on_a_shared_method_name_list_both_receivers_calls() {
        for (line, character) in [(0, 12), (1, 13)] {
            let value = ask_shared_len("textDocument/references", line, character);
            let lines: Vec<_> =
                value.as_array().expect("an array").iter().map(|l| l["range"]["start"]["line"].clone()).collect();
            assert_eq!(lines, vec![json!(0), json!(1)], "{value}");
        }
    }

    #[test]
    fn the_outline_leaves_out_the_shared_methods() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///l.rxt", "redextape", SHARED_LEN);
        let out = server.handle(request(
            5,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///l.rxt"}}),
        ));
        let value = success_value(&out);
        let names: Vec<_> = value.as_array().expect("an array").iter().map(|s| s["name"].clone()).collect();
        assert_eq!(names, vec![json!("n"), json!("s")]);
    }

    #[test]
    fn formatting_spaces_a_string_join_in_a_method_chain() {
        let mut server = Server::new();
        let src = "let x =  \"12\".len( ).to_string()+\"3\" ;\nx.parse_nat( )<=7";
        did_open(&mut server, "file:///f.rxt", "redextape", src);
        let edits = format_edits(&mut server, "file:///f.rxt").expect("a formattable file");
        assert_eq!(edits[0].new_text, "let x = \"12\".len().to_string() + \"3\";\nx.parse_nat() <= 7\n");
    }

    #[test]
    fn a_user_method_of_a_library_name_hovers_as_the_users_function() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let head = "fn map<T>(xs: List<T>, f: fn(T) -> T) -> List<T>";
        let src = format!("{head} {{ xs }}\n(0..2).map(|x| x)");
        did_open(&mut server, "file:///u.rxt", "redextape", &src);
        let out = server.handle(request(
            6,
            "textDocument/hover",
            &json!({"textDocument": {"uri": "file:///u.rxt"}, "position": {"line": 1, "character": 8}}),
        ));
        let value = success_value(&out);
        assert!(value["contents"]["value"].as_str().unwrap_or_default().contains(head), "{value}");
    }

    /// Navigation over an `enum` on one line, so each character column is its byte offset: a path's
    /// variant jumps to the variant, the type's references include a field and an annotation, and a
    /// constructor hovers with its signature.
    #[test]
    fn an_enum_navigates_from_its_paths_and_hovers_with_signatures() {
        let src = "enum Tree { Leaf, Node(Tree, Nat, Tree) } let t: Tree = Tree::Node(Tree::Leaf, 1, Tree::Leaf); t";
        let col = |needle: &str, nth: usize| src.match_indices(needle).nth(nth).expect("present").0;
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///e.rxt", "redextape", src);
        let at = |server: &mut Server, method: &str, character: usize, extra: serde_json::Value| {
            let mut params =
                json!({"textDocument": {"uri": "file:///e.rxt"}, "position": {"line": 0, "character": character}});
            if let (Some(p), Some(e)) = (params.as_object_mut(), extra.as_object()) {
                p.extend(e.clone());
            }
            success_value(&server.handle(request(4, method, &params)))
        };

        let def = at(&mut server, "textDocument/definition", col("Node", 1) + 1, json!({}));
        assert_eq!(def["range"]["start"], json!({"line": 0, "character": col("Node", 0)}));

        let refs = at(
            &mut server,
            "textDocument/references",
            col("Tree", 0) + 1,
            json!({"context": {"includeDeclaration": false}}),
        );
        let starts: Vec<u64> = refs
            .as_array()
            .expect("an array")
            .iter()
            .filter_map(|l| l["range"]["start"]["character"].as_u64())
            .collect();
        let field = u64::try_from(col("Tree", 1)).expect("small");
        let annotation = u64::try_from(col("Tree", 3)).expect("small");
        assert!(starts.contains(&field) && starts.contains(&annotation), "{starts:?}");
        assert_eq!(starts.len(), 6, "two fields, the annotation and three paths: {starts:?}");

        let hover = at(&mut server, "textDocument/hover", col("Node", 1), json!({}));
        let text = hover["contents"]["value"].as_str().unwrap_or_default();
        assert!(text.contains("Tree::Node : (Tree, Nat, Tree) -> Tree"), "{hover}");
        assert!(text.contains("A variant of `Tree`."), "{hover}");
    }

    /// `method` at byte `character` of the one-line `src` open as `file:///m.rxt`.
    fn ask_line(src: &str, method: &str, character: usize, extra: &serde_json::Value) -> serde_json::Value {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///m.rxt", "redextape", src);
        let mut params =
            json!({"textDocument": {"uri": "file:///m.rxt"}, "position": {"line": 0, "character": character}});
        if let (Some(p), Some(e)) = (params.as_object_mut(), extra.as_object()) {
            p.extend(e.clone());
        }
        success_value(&server.handle(request(4, method, &params)))
    }

    /// A variant pattern, in a `match` and in a tuple `let`, on one line: its type component jumps to the
    /// type and its variant component to the variant, the variant's references include both patterns'
    /// spellings of it, and each component hovers as the path in an expression does.
    const VARIANT_PATTERNS: &str = "enum Option<T> { None, Some(T) } enum W { Wrap(Nat) } \
        fn f(o) { match o { Option::Some(x) => x, Option::None => 0 } } \
        let (W::Wrap(y), z) = (W::Wrap(1), 2); f(Option::Some(y)) + z";

    #[test]
    fn a_variant_pattern_jumps_to_its_type_and_its_variant() {
        let src = VARIANT_PATTERNS;
        let col = |needle: &str, nth: usize| src.match_indices(needle).nth(nth).expect("present").0;
        for (from, to) in [
            (col("Option::Some(x)", 0), col("Option", 0)),
            (col("Some(x)", 0), col("Some(T)", 0)),
            (col("None => 0", 0), col("None,", 0)),
            (col("W::Wrap(y)", 0), col("W {", 0)),
            (col("Wrap(y)", 0), col("Wrap(Nat)", 0)),
        ] {
            let def = ask_line(src, "textDocument/definition", from + 1, &json!({}));
            assert_eq!(def["range"]["start"], json!({"line": 0, "character": to}), "from {from}: {def}");
        }
    }

    #[test]
    fn a_variants_references_include_its_patterns() {
        let src = VARIANT_PATTERNS;
        let refs = ask_line(
            src,
            "textDocument/references",
            src.find("Some(T)").expect("declared") + 1,
            &json!({"context": {"includeDeclaration": false}}),
        );
        let mut starts: Vec<u64> = refs
            .as_array()
            .expect("an array")
            .iter()
            .filter_map(|l| l["range"]["start"]["character"].as_u64())
            .collect();
        starts.sort_unstable();
        let want: Vec<u64> = src
            .match_indices("Option::Some")
            .map(|(i, _)| u64::try_from(i + "Option::".len()).expect("small"))
            .collect();
        assert_eq!(starts, want, "the pattern and the call: {refs}");
        let refs = ask_line(
            src,
            "textDocument/references",
            src.find("Wrap(Nat)").expect("declared") + 1,
            &json!({"context": {"includeDeclaration": false}}),
        );
        assert_eq!(refs.as_array().expect("an array").len(), 2, "the tuple let's pattern and the call: {refs}");
    }

    #[test]
    fn a_variant_pattern_hovers_as_its_path_does() {
        let src = VARIANT_PATTERNS;
        let hover_at =
            |character: usize| ask_line(src, "textDocument/hover", character, &json!({}))["contents"].clone();
        for (pattern, call) in [("Some(x)", "Some(y)"), ("Wrap(y)", "Wrap(1)")] {
            let got = hover_at(src.find(pattern).expect("pattern") + 1);
            assert_eq!(got, hover_at(src.find(call).expect("call") + 1), "{pattern}");
            assert!(got["value"].as_str().unwrap_or_default().contains("A variant of"), "{got}");
        }
    }

    /// An arm's pattern binds no name the outline lists, so it is the declarations, the `fn` and the tuple
    /// `let`'s names.
    #[test]
    fn variant_patterns_leave_the_outline_as_it_was() {
        fn names(symbols: &serde_json::Value) -> String {
            let parts: Vec<String> = symbols
                .as_array()
                .expect("an array")
                .iter()
                .map(|s| match s.get("children") {
                    Some(c) if c.as_array().is_some_and(|c| !c.is_empty()) => {
                        format!("{}[{}]", s["name"].as_str().unwrap_or("?"), names(c))
                    }
                    _ => s["name"].as_str().unwrap_or("?").to_string(),
                })
                .collect();
            parts.join(" ")
        }
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///m.rxt", "redextape", VARIANT_PATTERNS);
        let out = server.handle(request(
            5,
            "textDocument/documentSymbol",
            &json!({"textDocument": {"uri": "file:///m.rxt"}}),
        ));
        assert_eq!(names(&success_value(&out)), "Option[None Some] W[Wrap] f y z");
    }

    /// An `if let` binder shadows the outer `x` in its then-branch alone: the else-branch's `x` is still
    /// the outer `let`'s.
    #[test]
    fn an_if_let_binder_shadows_only_its_then_branch() {
        let src = "let x = 7; let o = [1]; if let [x] = o { x } else { x }";
        let outer = src.find("x =").expect("outer");
        let binder = src.find("[x]").expect("binder") + 1;
        for (from, to) in
            [(src.find("{ x }").expect("then") + 2, binder), (src.rfind("{ x }").expect("else") + 2, outer)]
        {
            let def = ask_line(src, "textDocument/definition", from, &json!({}));
            assert_eq!(def["range"]["start"], json!({"line": 0, "character": to}), "from {from}: {def}");
        }
    }

    #[test]
    fn a_type_parameter_shadows_annotations_but_not_paths() {
        let src = "enum E { Z } fn f<E>(x: E) { E::Z } f(1)";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, "file:///e.rxt", "redextape", src);
        for (from, to) in [("E::", "E {"), ("Z } f(1)", "Z } fn"), ("E) {", "E>(")] {
            let character = src.find(from).expect("reference");
            let def = success_value(&server.handle(request(
                4,
                "textDocument/definition",
                &json!({"textDocument": {"uri": "file:///e.rxt"}, "position": {"line": 0, "character": character}}),
            )));
            assert_eq!(def["range"]["start"], json!({"line": 0, "character": src.find(to).expect("definition")}));
        }
    }

    /// R1: a one-argument function receives `add` and calls it with two. Clean curried; all at once the
    /// call is one of two arguments, which the shared unifier refuses.
    const R1_RXML: &str = "let apply1 g = g 1\nlet add a b = a + b\nlet main = apply1 add 2\n";
    const R1_ARITY: &str = "this function takes 1 argument(s) but 2 were supplied";

    fn configure(server: &mut Server, settings: &serde_json::Value) -> Vec<Outgoing> {
        server.handle(notification("workspace/didChangeConfiguration", &json!({ "settings": settings })))
    }

    /// Every notification in `out`, each a `publishDiagnostics`.
    fn every_published(out: &[Outgoing]) -> Vec<PublishDiagnosticsParams> {
        out.iter().map(|o| published(std::slice::from_ref(o))).collect()
    }

    fn messages(p: &PublishDiagnosticsParams) -> Vec<serde_json::Value> {
        p.diagnostics.iter().map(|d| json!(d.message)).collect()
    }

    #[test]
    fn ml_currying_follows_the_settings_and_republishes_every_open_document() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, "file:///r1.rxml", "redextape_ml", R1_RXML);
        assert_eq!(published(&out).diagnostics, Vec::new(), "curried by default, and R1 is clean curried");
        did_open(&mut server, "file:///b.rxt", "redextape", "fn add(a, b) { a + b }\nadd(1, 2)\n");

        let out = configure(&mut server, &json!({"ml": {"currying": "all-at-once"}}));
        let all = every_published(&out);
        let uris: Vec<_> = all.iter().map(|p| p.uri.to_string()).collect();
        assert_eq!(uris, ["file:///b.rxt", "file:///r1.rxml"], "every open document, in URI order");
        assert_eq!(all[0].diagnostics, Vec::new());
        assert_eq!(messages(&all[1]), [json!(R1_ARITY)]);
        assert_eq!(all[1].version, Some(1), "reported against the version the document has");

        let same = configure(&mut server, &json!({"ml": {"currying": "all-at-once"}}));
        assert_eq!(same, [] as [Outgoing; 0], "the same mode again publishes nothing");
        let out = did_open(&mut server, "file:///r2.rxml", "redextape_ml", R1_RXML);
        assert_eq!(messages(&published(&out)), [json!(R1_ARITY)], "a document opened later is read in the mode");

        let out = configure(&mut server, &json!({"ml": {"currying": "curried"}}));
        let all = every_published(&out);
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|p| p.diagnostics.is_empty()), "curried again, and clean again: {all:?}");
    }

    #[test]
    fn a_missing_or_unreadable_mode_is_curried() {
        for settings in [
            json!(null),
            json!({}),
            json!({"ml": {}}),
            json!({"ml": {"currying": "sideways"}}),
            json!({"ml": {"currying": "all_at_once"}}),
            json!({"ml": {"currying": 1}}),
        ] {
            let mut server = Server::new();
            init_hierarchical(&mut server);
            configure(&mut server, &json!({"ml": {"currying": "all-at-once"}}));
            did_open(&mut server, "file:///r1.rxml", "redextape_ml", R1_RXML);
            let all = every_published(&configure(&mut server, &settings));
            assert_eq!(all.len(), 1, "{settings}");
            assert_eq!(all[0].diagnostics, Vec::new(), "{settings}");
        }
    }

    #[test]
    fn initialization_options_set_the_mode_before_the_first_open() {
        let mut server = Server::new();
        server.handle(request(
            1,
            "initialize",
            &json!({"capabilities": {}, "initializationOptions": {"ml": {"currying": "all-at-once"}}}),
        ));
        let out = did_open(&mut server, "file:///r1.rxml", "redextape_ml", R1_RXML);
        assert_eq!(messages(&published(&out)), [json!(R1_ARITY)]);
        assert_eq!(configure(&mut server, &json!({"ml": {"currying": "all-at-once"}})), [] as [Outgoing; 0]);
    }

    #[test]
    fn ml_constructor_hover_distinguishes_returning_a_function_from_taking_two_arguments() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        configure(&mut server, &json!({"ml": {"currying": "all-at-once"}}));
        let uri = "file:///callbacks.rxml";
        let declaration = "type callback = Grouped of nat -> (* ) -> *) (nat -> nat)\n\
                           | Flat of nat (* -> *) -> (* ( -> *) nat -> nat\n\
                           | Higher of nat -> (nat -> nat) -> nat";
        let out = did_open(&mut server, uri, "redextape_ml", &format!("{declaration}\nlet main = 0\n"));
        assert_eq!(published(&out).diagnostics, Vec::new());
        for (line, col, want) in [
            (0, 16, "Grouped of nat -> (nat -> nat)\nA constructor of `callback`."),
            (1, 2, "Flat of nat -> nat -> nat\nA constructor of `callback`."),
            (2, 2, "Higher of nat -> (nat -> nat) -> nat\nA constructor of `callback`."),
            (
                0,
                5,
                "type callback\n| Grouped of nat -> (nat -> nat)\n| Flat of nat -> nat -> nat\n| Higher of nat -> (nat -> nat) -> nat",
            ),
        ] {
            let hover = ask_at(&mut server, "textDocument/hover", uri, line, col);
            assert_eq!(hover["contents"]["value"], want, "{line}:{col}");
        }
    }

    #[test]
    fn ml_type_parameter_hover_uses_the_source_spelling() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let uri = "file:///box.rxml";
        let declaration = "type 'a box = Box of 'a";
        let out = did_open(&mut server, uri, "redextape_ml", &format!("{declaration}\nlet main = Box 0\n"));
        assert_eq!(published(&out).diagnostics, Vec::new());
        for (col, _) in declaration.match_indices("'a") {
            let hover = ask_at(&mut server, "textDocument/hover", uri, 0, u64::try_from(col).expect("column"));
            assert_eq!(hover["contents"]["value"], "type parameter 'a", "column {col}");
        }
    }

    /// A parameter written as a tuple binds its names and nothing else: each name is its own
    /// definition, and no name the front-end mints for the whole pair is one.
    #[test]
    fn a_tuple_parameter_binds_only_the_names_it_writes() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let uri = "file:///pair.rxml";
        let out =
            did_open(&mut server, uri, "redextape_ml", "let f (a, b) = a + b\nlet main = f (1, 2) + fst (3, 4)\n");
        assert_eq!(published(&out).diagnostics, Vec::new());
        for col in [7, 15] {
            let range = &ask_at(&mut server, "textDocument/definition", uri, 0, col)["range"];
            assert_eq!(
                (&range["start"], &range["end"]),
                (&json!({"line": 0, "character": 7}), &json!({"line": 0, "character": 8})),
                "column {col}"
            );
        }
        let out = server.handle(request(
            9,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": uri},
                "position": {"line": 0, "character": 7},
                "context": {"includeDeclaration": false}
            }),
        ));
        assert_eq!(line_ranges(&success_value(&out)), vec![((0, 15), (0, 16))]);
        let hover = ask_at(&mut server, "textDocument/hover", uri, 1, 23);
        assert_eq!(hover["contents"]["value"], "fst : 'a * 'b -> 'a\nThe first part of a pair.");
    }

    /// A constructor's one tuple field keeps its parentheses wherever it is shown, so it never reads
    /// as two fields.
    #[test]
    fn ml_constructor_hover_tells_one_tuple_field_from_two_fields() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let uri = "file:///fields.rxml";
        let declaration = "type 'a t = P of (nat * 'a) list | R of (nat * bool) | S of nat * bool";
        let out = did_open(&mut server, uri, "redextape_ml", &format!("{declaration}\nlet main = R (1, true)\n"));
        assert_eq!(published(&out).diagnostics, Vec::new());
        for (col, want) in [
            (12, "P of (nat * 'a) list\nA constructor of `'a t`."),
            (35, "R of (nat * bool)\nA constructor of `'a t`."),
            (55, "S of nat * bool\nA constructor of `'a t`."),
            (8, "type 'a t\n| P of (nat * 'a) list\n| R of (nat * bool)\n| S of nat * bool"),
        ] {
            let hover = ask_at(&mut server, "textDocument/hover", uri, 0, col);
            assert_eq!(hover["contents"]["value"], want, "column {col}");
        }
    }

    /// All at once changes only an rxML document's diagnostics: rxC and redextape documents publish
    /// what they publish curried, and an rxML one navigates and outlines by the curried parse.
    #[test]
    fn the_mode_leaves_other_forms_and_ml_navigation_as_they_were() {
        let servers = || {
            let [mut curried, mut all] = [Server::new(), Server::new()];
            init_hierarchical(&mut curried);
            init_hierarchical(&mut all);
            configure(&mut all, &json!({"ml": {"currying": "all-at-once"}}));
            (curried, all)
        };
        let (mut curried, mut all) = servers();
        for (uri, id, src) in [
            (
                "file:///c.rxc",
                "redextape_c",
                "nat add(nat a, nat b) { return a + b; }\nnat main() { return add(1); }\n",
            ),
            ("file:///t.rxt", "redextape", "fn add(a, b) { a + b }\nadd(1, true)\n"),
        ] {
            let want = did_open(&mut curried, uri, id, src);
            assert_ne!(published(&want).diagnostics, Vec::new(), "{uri} has a diagnostic to compare");
            assert_eq!(did_open(&mut all, uri, id, src), want, "{uri}");
        }

        let src = "let add a b = a + b\nlet main = let inc = add 1 in inc 2 + add 3 4\n";
        did_open(&mut curried, "file:///m.rxml", "redextape_ml", src);
        did_open(&mut all, "file:///m.rxml", "redextape_ml", src);
        let at = |line: u64, character: u64| json!({"textDocument": {"uri": "file:///m.rxml"}, "position": {"line": line, "character": character}});
        let asks = [
            ("textDocument/definition", at(1, 38)),
            ("textDocument/hover", at(1, 23)),
            (
                "textDocument/references",
                json!({"textDocument": {"uri": "file:///m.rxml"}, "position": {"line": 0, "character": 4}, "context": {"includeDeclaration": true}}),
            ),
            ("textDocument/documentSymbol", json!({"textDocument": {"uri": "file:///m.rxml"}})),
        ];
        for (method, params) in asks {
            let want = curried.handle(request(2, method, &params));
            assert_ne!(success_value(&want), serde_json::Value::Null, "{method} has an answer to compare");
            assert_eq!(all.handle(request(2, method, &params)), want, "{method}");
        }
    }
    const RECORDS_RXML: &str = "type point = { x : nat; y : nat }\ntype ops = { f : nat -> nat }\nlet f n = n + 1\nlet move p = { p with x = p.x + 1 }\nlet main = (move { x = 1; y = 2 }).x + ({ f }).f 2\n";

    /// An rxML record type hovers as its head over a line per field, and a field, wherever a label or a
    /// read names it, as its declaration writes it. A shorthand `{ f }` reads the variable `f`, so it
    /// hovers, resolves and counts as that variable and never as the field. Every read and label of `x`
    /// is among the field's references, and the outline nests each field under its type.
    #[test]
    fn ml_record_types_and_fields_navigate_and_hover() {
        let uri = "file:///r.rxml";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape_ml", RECORDS_RXML);
        assert_eq!(published(&out).diagnostics, Vec::new());
        let hover = |server: &mut Server, line, character| {
            ask_at(server, "textDocument/hover", uri, line, character)["contents"]["value"]
                .as_str()
                .map(str::to_owned)
                .expect("a hover")
        };
        assert_eq!(hover(&mut server, 0, 6), "type point\nx : nat;\ny : nat;");
        let x = "x : nat\nA field of `point`.";
        for (line, character) in [(0, 15), (3, 22), (3, 28), (4, 19), (4, 35)] {
            assert_eq!(hover(&mut server, line, character), x, "`x` at {line}:{character}");
        }
        assert_eq!(hover(&mut server, 4, 47), "f : nat -> nat\nA field of `ops`.", "the read `.f`");
        assert_eq!(hover(&mut server, 4, 42), "let f\n1 parameter", "the shorthand reads the function `f`");

        let def = |server: &mut Server, line, character| {
            let range = &ask_at(server, "textDocument/definition", uri, line, character)["range"];
            (
                (
                    range["start"]["line"].as_u64().expect("a line"),
                    range["start"]["character"].as_u64().expect("a column"),
                ),
                (range["end"]["line"].as_u64().expect("a line"), range["end"]["character"].as_u64().expect("a column")),
            )
        };
        for (line, character) in [(3, 22), (3, 28), (4, 19), (4, 35)] {
            assert_eq!(def(&mut server, line, character), ((0, 15), (0, 16)), "`x` at {line}:{character}");
        }
        assert_eq!(def(&mut server, 4, 42), ((2, 4), (2, 5)), "the shorthand's definition is the variable");
        assert_eq!(def(&mut server, 4, 47), ((1, 13), (1, 14)), "the read `.f` is the field");

        let refs = |server: &mut Server, line: u64, character: u64| {
            let out = server.handle(request(
                5,
                "textDocument/references",
                &json!({
                    "textDocument": {"uri": uri},
                    "position": {"line": line, "character": character},
                    "context": {"includeDeclaration": true}
                }),
            ));
            line_ranges(&success_value(&out))
        };
        let x_refs =
            [((0, 15), (0, 16)), ((3, 22), (3, 23)), ((3, 28), (3, 29)), ((4, 19), (4, 20)), ((4, 35), (4, 36))];
        for (line, character) in [(0, 15), (3, 28), (4, 35)] {
            assert_eq!(refs(&mut server, line, character), x_refs, "`x` from {line}:{character}");
        }
        assert_eq!(
            refs(&mut server, 1, 13),
            [((1, 13), (1, 14)), ((4, 47), (4, 48))],
            "the field `f`, not the shorthand"
        );
        assert_eq!(
            refs(&mut server, 2, 4),
            [((2, 4), (2, 5)), ((4, 42), (4, 43))],
            "the function `f` and the shorthand"
        );

        let out = server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
        let value = success_value(&out);
        let outline: Vec<_> = value
            .as_array()
            .expect("the hierarchical arm is an array")
            .iter()
            .map(|s| {
                let children = s["children"].as_array().map_or_else(Vec::new, |c| {
                    c.iter().map(|c| (c["name"].as_str().expect("a name").to_owned(), c["kind"].clone())).collect()
                });
                (s["name"].as_str().expect("a name").to_owned(), s["kind"].clone(), children)
            })
            .collect();
        let (struct_, field, variable) = (json!(23), json!(8), json!(13));
        assert_eq!(
            outline,
            [
                (
                    "point".to_owned(),
                    struct_.clone(),
                    vec![("x".to_owned(), field.clone()), ("y".to_owned(), field.clone())]
                ),
                ("ops".to_owned(), struct_, vec![("f".to_owned(), field)]),
                ("f".to_owned(), variable.clone(), Vec::new()),
                ("move".to_owned(), variable, Vec::new()),
            ]
        );
    }

    /// rxML abbreviations in the editor: each hovers as its declaration, declared or used, in a parameter, a
    /// field, another's target or an annotated expression, and navigates to it from there; a library type an
    /// abbreviation names hovers too; and the outline lists one as rxC's `typedef` is listed.
    #[test]
    fn ml_abbreviations_hover_navigate_and_outline() {
        let uri = "file:///a.rxml";
        let src = "type row = cell list and cell = int * (int -> bool)\n\
                   type maybe = cell option\n\
                   type r = { c : cell }\n\
                   let f (x : cell) = (x : cell)\n\
                   let main = (f, ([] : row))\n";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape_ml", src);
        assert_eq!(published(&out).diagnostics, Vec::new());
        let hover = |server: &mut Server, line, character| {
            ask_at(server, "textDocument/hover", uri, line, character)["contents"]["value"].as_str().map(str::to_owned)
        };
        let at = |line: u64, needle: &str| {
            let text = src.lines().nth(usize::try_from(line).expect("fits")).expect("a line");
            u64::try_from(text.find(needle).expect("in the line")).expect("fits")
        };
        // Where each mention of `cell` starts, its declaration among them.
        let declared = (0, at(0, "cell ="));
        let mentions = [
            (0, at(0, "cell list")),
            declared,
            (1, at(1, "cell option")),
            (2, at(2, "cell }")),
            (3, at(3, "cell) =")),
            (3, at(3, "= (x : ") + 7),
        ];
        for (line, start) in mentions {
            assert_eq!(
                hover(&mut server, line, start + 1).as_deref(),
                Some("type cell = int * (int -> bool)"),
                "`cell` at {line}:{start}"
            );
            let definition = ask_at(&mut server, "textDocument/definition", uri, line, start + 1);
            assert_eq!(
                definition["range"],
                json!({
                    "start": {"line": declared.0, "character": declared.1},
                    "end": {"line": declared.0, "character": declared.1 + 4}
                }),
                "`cell` at {line}:{start}"
            );
        }
        assert_eq!(hover(&mut server, 4, at(4, "row")).as_deref(), Some("type row = cell list"));
        assert_eq!(hover(&mut server, 1, at(1, "maybe")).as_deref(), Some("type maybe = cell option"));
        let option = hover(&mut server, 1, at(1, "option")).expect("the library's type hovers in a target");
        assert!(option.starts_with("type 'a option\n| None\n| Some of 'a"), "{option}");

        let out = server.handle(request(
            5,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": uri},
                "position": {"line": 3, "character": mentions[4].1},
                "context": {"includeDeclaration": true}
            }),
        ));
        assert_eq!(ranges(&success_value(&out)), mentions.map(|(line, start)| (line, start, start + 4)));

        assert_eq!(outline_of(&mut server, uri), "row cell maybe r[c] f");
        let out = server.handle(request(6, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
        let kinds: Vec<_> =
            success_value(&out).as_array().expect("an array").iter().map(|s| s["kind"].clone()).collect();
        let (type_parameter, struct_, variable) = (json!(26), json!(23), json!(13));
        assert_eq!(kinds, [type_parameter.clone(), type_parameter.clone(), type_parameter, struct_, variable]);
    }

    /// An abbreviation the parser refuses still hovers as it was written, its type parameters included, and the
    /// names it mentions navigate, as does a use refused because the uses before it copied too much.
    #[test]
    fn a_refused_ml_abbreviation_keeps_what_was_written() {
        // Each name asked about, where it is declared, and its hover.
        type Asked<'a> = &'a [(&'a str, &'a str, Option<&'a str>)];
        let doublings =
            (1..=13).fold("type t0 = int * int ".to_string(), |src, i| format!("{src}type t{i} = t{0} * t{0} ", i - 1));
        let lists = " list".repeat(290);
        let deep = format!("type c = int{lists} type d = c{lists}");
        let deep_hover = format!("type d = c{lists}");
        let to_t11 = doublings.split("type t12").next().expect("a prefix");
        let over_budget = format!("{to_t11}let f (x : {}t11) = 0", "t11 * ".repeat(50));
        let field = format!("type c = int{lists} type u = U of (c{lists} * int) ");
        let field_hover = format!("U of (c{lists} * int)\nA constructor of `u`.");
        let cases: [(&str, Asked); 7] = [
            (
                "type q = p2 and p2 = q ",
                &[("p2 and", "p2 =", Some("type p2 = q")), ("q  ", "q =", Some("type q = p2"))],
            ),
            (
                "type c = int type h = c * _",
                &[("c * _", "c =", Some("type c = int")), ("h =", "h =", Some("type h = c * _"))],
            ),
            (
                "type c = int type 'a p = 'a * c ",
                &[
                    ("c  ", "c =", Some("type c = int")),
                    ("p =", "p =", Some("type 'a p = 'a * c")),
                    ("'a *", "'a p", None),
                ],
            ),
            (
                &doublings,
                &[
                    ("t12 * t12", "t12 =", Some("type t12 = t11 * t11")),
                    ("t13 =", "t13 =", Some("type t13 = t12 * t12")),
                ],
            ),
            (&deep, &[("d =", "d =", Some(&deep_hover)), ("c list", "c =", None)]),
            (&field, &[("U of", "U of", Some(&field_hover)), ("c list", "c =", None)]),
            (&over_budget, &[("t11) =", "t11 =", Some("type t11 = t10 * t10"))]),
        ];
        for (line, asked) in cases {
            let uri = "file:///refused.rxml";
            let line = format!("{line} ");
            let mut server = Server::new();
            init_hierarchical(&mut server);
            let out = did_open(&mut server, uri, "redextape_ml", &format!("{line}\nlet main = 0\n"));
            assert_eq!(published(&out).diagnostics.len(), 1, "{line}: {:?}", published(&out).diagnostics);
            let column = |needle: &str| u64::try_from(line.find(needle).expect(needle)).expect("fits");
            for (used, declared, shown) in asked {
                let definition = ask_at(&mut server, "textDocument/definition", uri, 0, column(used));
                assert_eq!(definition["range"]["start"], json!({"line": 0, "character": column(declared)}), "{used}");
                if let Some(shown) = shown {
                    let hover = ask_at(&mut server, "textDocument/hover", uri, 0, column(used));
                    assert_eq!(hover["contents"]["value"], json!(shown), "{used}");
                }
            }
        }
        let uri = "file:///refused.rxml";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, uri, "redextape_ml", "type h = int option * _\nlet main = 0\n");
        let hover = ask_at(&mut server, "textDocument/hover", uri, 0, 13)["contents"]["value"].clone();
        let hover = hover.as_str().expect("a library type in a refused target hovers");
        assert!(hover.starts_with("type 'a option\n| None\n| Some of 'a"), "{hover}");

        // Inference reads `_` for the refused type, so its `nat` does not reach the `3`.
        let src = "type n = nat * _\nlet f ((a, b) : n) = a\nlet main = f (3, 4)\n";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        did_open(&mut server, uri, "redextape_ml", src);
        let hover = ask_at(&mut server, "textDocument/hover", uri, 2, 14);
        assert_eq!(hover["contents"]["value"], json!("int\n3  ·  0x3  ·  0b11"));
    }

    /// A type of the library's hovers inside a constructor's field, whose own names keep their answers.
    #[test]
    fn a_library_type_in_an_ml_constructors_field_hovers() {
        let uri = "file:///v.rxml";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let src = "type t = A of int option | B of (t option * int)\nlet main = 0\n";
        let out = did_open(&mut server, uri, "redextape_ml", src);
        assert_eq!(published(&out).diagnostics, Vec::new());
        let mut hover = |character| {
            ask_at(&mut server, "textDocument/hover", uri, 0, character)["contents"]["value"]
                .as_str()
                .map(str::to_owned)
        };
        for (i, _) in src.match_indices("option") {
            let option = hover(u64::try_from(i).expect("fits")).expect("the field's type hovers");
            assert!(option.starts_with("type 'a option\n| None\n| Some of 'a"), "{option}");
        }
        let t = "type t\n| A of int option\n| B of (t option * int)";
        assert_eq!((hover(5).as_deref(), hover(33).as_deref()), (Some(t), Some(t)), "the type and its mention");
    }

    /// The names inside `e` of `(e : t)` resolve and are found from their declarations.
    #[test]
    fn a_name_inside_an_ml_annotation_navigates() {
        let uri = "file:///e.rxml";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape_ml", "let inc n = n + 1\nlet main = (inc 2 : int)\n");
        assert_eq!(published(&out).diagnostics, Vec::new());
        let definition = ask_at(&mut server, "textDocument/definition", uri, 1, 12);
        assert_eq!(definition["range"]["start"], json!({"line": 0, "character": 4}));
        let out = server.handle(request(
            5,
            "textDocument/references",
            &json!({
                "textDocument": {"uri": uri},
                "position": {"line": 0, "character": 4},
                "context": {"includeDeclaration": true}
            }),
        ));
        assert_eq!(ranges(&success_value(&out)), [(0, 4, 7), (1, 12, 15)]);
    }

    /// Both halves of `(e : t)` hover: a literal in `e`, and in `t` a type of the library's.
    #[test]
    fn both_halves_of_an_ml_annotation_hover() {
        let uri = "file:///h.rxml";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape_ml", "let main = (Some 2 : int option)\n");
        assert_eq!(published(&out).diagnostics, Vec::new());
        let mut hover = |character| {
            ask_at(&mut server, "textDocument/hover", uri, 0, character)["contents"]["value"]
                .as_str()
                .map(str::to_owned)
        };
        assert_eq!(hover(17).as_deref(), Some("int\n2  ·  0x2  ·  0b10"), "the literal");
        let option = hover(25).expect("the annotation's type hovers");
        assert!(option.starts_with("type 'a option\n| None\n| Some of 'a"), "{option}");
    }

    /// A record pattern in the editor: a label hovers and resolves as the field it names, a shorthand is the
    /// variable it binds, and nothing stands at the `{`, whose type the program does not write.
    #[test]
    fn an_ml_record_pattern_navigates_by_its_fields_and_bindings() {
        let uri = "file:///p.rxml";
        let src = "type point = { x : int; y : int }\nlet f { x = a; y } = a + y\nlet main = f { x = 1; y = 2 }\n";
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let out = did_open(&mut server, uri, "redextape_ml", src);
        assert_eq!(published(&out).diagnostics, Vec::new());
        let label = ask_at(&mut server, "textDocument/hover", uri, 1, 8);
        assert_eq!(label["contents"]["value"], json!("x : int\nA field of `point`."));
        let start = |server: &mut Server, character| {
            ask_at(server, "textDocument/definition", uri, 1, character)["range"]["start"].clone()
        };
        assert_eq!(start(&mut server, 8), json!({"line": 0, "character": 15}), "the label is the field");
        assert_eq!(start(&mut server, 21), json!({"line": 1, "character": 12}), "`a` is the pattern's");
        assert_eq!(start(&mut server, 25), json!({"line": 1, "character": 15}), "`y` is the shorthand");
        for method in ["textDocument/hover", "textDocument/definition"] {
            assert_eq!(ask_at(&mut server, method, uri, 1, 6), serde_json::Value::Null, "{method} at the `{{`");
        }
    }

    /// A record type's parameters are spelled as the source writes them, in its head and its fields.
    #[test]
    fn ml_record_hover_uses_the_source_spelling_of_its_parameters() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let uri = "file:///box.rxml";
        let out = did_open(
            &mut server,
            uri,
            "redextape_ml",
            "type 'a box = { value : 'a }\nlet main = { value = 1 }.value\n",
        );
        assert_eq!(published(&out).diagnostics, Vec::new());
        for (line, col, want) in [
            (0, 9, "type 'a box\nvalue : 'a;"),
            (0, 16, "value : 'a\nA field of `'a box`."),
            (1, 13, "value : 'a\nA field of `'a box`."),
            (1, 25, "value : 'a\nA field of `'a box`."),
        ] {
            let hover = ask_at(&mut server, "textDocument/hover", uri, line, col);
            assert_eq!(hover["contents"]["value"], want, "{line}:{col}");
        }
    }

    /// Three files of `rename`'s: a `|>` chain over a function, a struct whose field one use has no known
    /// type for, and a function whose body does not parse.
    const PIPE_RXML: &str = "let double n = n * 2\n\
                             let total xs = xs |> List.map double |> List.fold_left (fun a b -> a + b) 0\n\
                             let main = total [1; 2; 3]\n";
    const OPEN_FIELD_RXT: &str =
        "struct Point { x: Int, y: Int }\nfn g(p) { p.x }\nlet q = Point { x: 1, y: 2 };\nq.x\n";
    const BROKEN_RXT: &str = "fn f(total: Int) -> Int {\n  let y = total +\n}\nf(1)\n";

    /// The line and character of the `n`th `needle` in `src`, counting from 0. The source is ASCII.
    fn place(src: &str, needle: &str, n: usize) -> (u64, u64) {
        let at = src.match_indices(needle).nth(n).expect("the source holds it").0;
        let line_start = src[..at].rfind('\n').map_or(0, |i| i + 1);
        (src[..at].matches('\n').count() as u64, (at - line_start) as u64)
    }

    fn rename_at(server: &mut Server, uri: &str, (line, character): (u64, u64), new_name: &str) -> Vec<Outgoing> {
        server.handle(request(
            6,
            "textDocument/rename",
            &json!({
                "textDocument": {"uri": uri},
                "position": {"line": line, "character": character},
                "newName": new_name
            }),
        ))
    }

    fn prepare_at(server: &mut Server, uri: &str, (line, character): (u64, u64)) -> Vec<Outgoing> {
        server.handle(request(
            7,
            "textDocument/prepareRename",
            &json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}}),
        ))
    }

    /// Each edit a rename answered for `uri`, as its line, first and last character, and text.
    fn rename_edits(out: &[Outgoing], uri: &str) -> Vec<(u64, u64, u64, String)> {
        let v = success_value(out);
        assert_eq!(v.as_object().map(serde_json::Map::len), Some(1), "only `changes`: {v}");
        assert_eq!(v["changes"].as_object().map(serde_json::Map::len), Some(1), "only this document: {v}");
        let edits: Vec<TextEdit> = serde_json::from_value(v["changes"][uri].clone()).expect("the document's edits");
        edits
            .into_iter()
            .map(|e| {
                assert_eq!(e.range.start.line, e.range.end.line, "a name is on one line");
                let (start, end) = (e.range.start.character, e.range.end.character);
                (u64::from(e.range.start.line), u64::from(start), u64::from(end), e.new_text)
            })
            .collect()
    }

    /// The reason of a request refused with the protocol's `RequestFailed`.
    fn refusal(out: &[Outgoing]) -> String {
        let e = error_of(out);
        assert_eq!(i32::from(e.code), -32803, "{}", e.message);
        e.message
    }

    /// The name `|>` gives its left operand covers every name written there, and is no name of the file.
    #[test]
    fn names_left_of_a_pipe_navigate() {
        let mut server = Server::new();
        init_hierarchical(&mut server);
        let uri = "file:///pipe.rxml";
        assert_eq!(published(&did_open(&mut server, uri, "redextape_ml", PIPE_RXML)).diagnostics, Vec::new());
        let word = |name: &str, n: usize| {
            let (line, start) = place(PIPE_RXML, name, n);
            (line, start, start + name.len() as u64)
        };
        for name in ["double", "xs"] {
            let both = [word(name, 0), word(name, 1)];
            for (line, start, _) in both {
                let v = ask_at(&mut server, "textDocument/definition", uri, line, start);
                assert_eq!(ranges(&json!([v])), [both[0]], "`{name}` at {line}:{start}");
                let edits = rename_edits(&rename_at(&mut server, uri, (line, start), "other"), uri);
                assert_eq!(edits, both.map(|(l, s, e)| (l, s, e, "other".to_string())), "`{name}` at {line}:{start}");
            }
        }
        let out = server.handle(request(8, "textDocument/documentSymbol", &json!({"textDocument": {"uri": uri}})));
        let v = success_value(&out);
        let names: Vec<_> = v.as_array().expect("symbols").iter().map(|s| (&s["name"], s.get("children"))).collect();
        assert_eq!(names, [(&json!("double"), None), (&json!("total"), None)]);
    }

    #[test]
    fn prepare_rename_answers_a_range_nothing_or_a_reason() {
        let method = "fn double(n: Int) -> Int { n * 2 }\n[1].len() + 3.double()\n";
        let no_main = "int f(int n) { return n; }\n";
        let tm = "tapes 1\nstart scan\nstate scan:\n  [1] -> write [1], move [S], goto overflow\nstate overflow:\n";
        let symbolic = "version 3\nencoding symbolic\nreg-tapes 2\n\
                        arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked\nresult Int\n\
                        tapes rr r1\nstart pc0\nstate pc0:\n  -> r1 := 1, goto pc1\nstate pc1:\n\
                        \x20 -> rr := r1 +i r1, goto halt\n  -> goto overflow\nstate halt: accept\nstate overflow:\n";
        let mut server = Server::new();
        for (uri, id, src) in [
            ("file:///m.rxt", "redextape", method),
            ("file:///b.rxt", "redextape", BROKEN_RXT),
            ("file:///o.rxt", "redextape", OPEN_FIELD_RXT),
            ("file:///n.rxc", "redextape_c", no_main),
            ("file:///s.tm", "redextape_tm", tm),
            ("file:///y.tm", "redextape_tm", symbolic),
            ("file:///l.rxlambda", "redextape_lambda", "λx. x"),
        ] {
            did_open(&mut server, uri, id, src);
        }

        for (uri, src, name, n) in [("file:///m.rxt", method, "double", 1), ("file:///y.tm", symbolic, "pc1", 1)] {
            let (line, start) = place(src, name, n);
            let v = success_value(&prepare_at(&mut server, uri, (line, start)));
            let end = start + name.len() as u64;
            let range = json!({"start": {"line": line, "character": start}, "end": {"line": line, "character": end}});
            assert_eq!(v, json!({"range": range, "placeholder": name}));
        }

        // Off a name, a form with no index and a document never opened: nothing, to both requests.
        for (uri, pos) in [
            ("file:///m.rxt", (0, 0)),
            ("file:///m.rxt", place(method, "Int", 0)),
            ("file:///y.tm", place(symbolic, "r1 :=", 0)),
            ("file:///l.rxlambda", (0, 1)),
            ("file:///none.rxt", (0, 1)),
        ] {
            assert_eq!(success_value(&prepare_at(&mut server, uri, pos)), json!(null), "{uri} {pos:?}");
            assert_eq!(success_value(&rename_at(&mut server, uri, pos, "w")), json!(null), "{uri} {pos:?}");
        }

        for (uri, pos, reason) in [
            ("file:///m.rxt", place(method, "len", 0), "`len` is not defined in this file"),
            ("file:///b.rxt", place(BROKEN_RXT, "total", 0), "fix this error before renaming: expected an expression"),
            (
                "file:///n.rxc",
                place(no_main, "n)", 0),
                "fix this error before renaming: the program has no `main` function",
            ),
            (
                "file:///o.rxt",
                place(OPEN_FIELD_RXT, "x", 0),
                "fix this file's errors before renaming `x`: the `x` on line 2 is not known to be the same one",
            ),
            (
                "file:///s.tm",
                place(tm, "overflow", 0),
                "the state name `overflow` tells the tools the machine overflowed",
            ),
            (
                "file:///y.tm",
                place(symbolic, "overflow", 0),
                "the state name `overflow` tells the tools the machine overflowed",
            ),
        ] {
            assert_eq!(refusal(&prepare_at(&mut server, uri, pos)), reason);
            assert_eq!(refusal(&rename_at(&mut server, uri, pos, "w")), reason);
        }

        for method in ["textDocument/prepareRename", "textDocument/rename"] {
            let e = error_of(&server.handle(request(9, method, &json!({}))));
            assert_eq!(e.code, ErrorCodes::InvalidParams);
            assert!(e.message.starts_with(method), "{}", e.message);
        }
    }

    #[test]
    fn prepare_is_offered_only_to_a_client_that_supports_it() {
        let offer = |rename: &serde_json::Value| {
            let params = json!({"capabilities": {"textDocument": {"rename": rename}}});
            let out = Server::new().handle(request(1, "initialize", &params));
            success_value(&out)["capabilities"]["renameProvider"].clone()
        };
        assert_eq!(offer(&json!({"prepareSupport": true})), json!({"prepareProvider": true}));
        assert_eq!(offer(&json!({"prepareSupport": false})), json!(true));
        assert_eq!(offer(&json!({})), json!(true));
        let mut server = Server::new();
        let out = server.handle(request(1, "initialize", &json!({"capabilities": {}})));
        assert_eq!(success_value(&out)["capabilities"]["renameProvider"], json!(true));

        // This client counts UTF-16 units, of which the character in the string is two and four bytes.
        assert_eq!(server.encoding(), Encoding::Utf16);
        let uri = "file:///u.rxt";
        let src = "let s = \"\u{1F600}\"; let b = 2; b + b + s.len()\n";
        assert_eq!(published(&did_open(&mut server, uri, "redextape", src)).diagnostics, Vec::new());
        let edits = rename_edits(&rename_at(&mut server, uri, (0, 18), "wide"), uri);
        let want = [(18, 19), (25, 26), (29, 30)].map(|(start, end)| (0, start, end, "wide".to_string()));
        assert_eq!(edits, want);
        let range = json!({"start": {"line": 0, "character": 18}, "end": {"line": 0, "character": 19}});
        let prepared = success_value(&prepare_at(&mut server, uri, (0, 25)));
        assert_eq!(prepared["placeholder"], "b");
        assert_eq!(prepared["range"]["start"], json!({"line": 0, "character": 25}));
        assert_eq!(success_value(&prepare_at(&mut server, uri, (0, 18)))["range"], range);
    }

    /// The errors a rename is held to are the ones the editor shows, which `ml.currying` moves.
    #[test]
    fn a_rename_reads_errors_in_the_server_s_currying_mode() {
        let src = "type box = { x : int }\nlet apply1 g = g 1\nlet add a b = a + b\nlet b = { x = 2 }\n\
                   let main = apply1 add b.x\n";
        let uri = "file:///c.rxml";
        let mut server = Server::new();
        assert_eq!(published(&did_open(&mut server, uri, "redextape_ml", src)).diagnostics, Vec::new());
        let edits = rename_edits(&rename_at(&mut server, uri, place(src, "x :", 0), "g"), uri);
        assert_eq!(edits.iter().map(|e| e.0).collect::<Vec<_>>(), [0, 3, 4]);
        configure(&mut server, &json!({"ml": {"currying": "all-at-once"}}));
        assert_eq!(
            refusal(&rename_at(&mut server, uri, place(src, "x :", 0), "g")),
            "fix this file's errors before renaming `x` to `g`: they can hide a clash with the `g` on line 2"
        );
    }
}
