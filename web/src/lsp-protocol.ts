/**
 * The slice of the Language Server Protocol this app speaks, hand-written.
 *
 * **NOT GENERATED, AN EXCEPTION TO THIS PROJECT'S WIRE-TYPE CONVENTION.** That convention generates a
 * type crossing the wasm boundary from its Rust declaration by `ts-rs` (`web/bindings/`, built by
 * `scripts/build-web-bindings.sh`) because the Rust side DECLARES the shape. It does not declare
 * these: LSP's types are generated into `gen-lsp-types` from Microsoft's official MetaModel, so a
 * generated TypeScript copy would be a second description of a shape nobody in this repository owns
 * — and it would be enormous, because the protocol is vastly larger than the slice below.
 *
 * **SO THE RISK THIS FILE CARRIES IS DRIFT AGAINST THE SERVER.** `tests/node/lsp-protocol.test.ts`
 * asserts every id in `LANGUAGE_IDS` is one `Language::from_language_id` matches. That is the direction
 * where a mismatch is SILENT rather than loud: an unmatched id makes the server answer every request
 * with nothing, which on screen is indistinguishable from a file with no problems in it.
 */

/** A request id. Monotonic, assigned by `LspClient`; `0` is never used, so it can mean "none". */
export type RequestId = number

/** Zero-based line, and a UTF-16 code-unit offset within it — which is what CodeMirror counts in. */
export type LspPosition = { line: number; character: number }

/** Half-open: `end` is the first position NOT in the range. */
export type LspRange = { start: LspPosition; end: LspPosition }

/**
 * `1` error, `2` warning, `3` information, `4` hint.
 *
 * The server emits only `1` and `2` — `to_lsp_diagnostic` maps `redextape_core::Severity`, which has
 * two variants. The other two are in the type because the protocol defines them and a server that
 * gains a hint later should not need this file edited to be understood.
 */
export type LspSeverity = 1 | 2 | 3 | 4

export type LspDiagnostic = {
  range: LspRange
  severity?: LspSeverity
  message: string
  source?: string
}

export type LspTextEdit = { range: LspRange; newText: string }

export type LspLocation = { uri: string; range: LspRange }

/**
 * What the server can render a hover as. The client asks for `plaintext` only, which is
 * what lets this app hold no markdown renderer for a tooltip — see the `initialize` request
 * `LspClient.start` sends.
 */
export type LspMarkupContent = { kind: 'plaintext' | 'markdown'; value: string }

export type LspHover = { contents: LspMarkupContent; range?: LspRange }

/**
 * One outline entry. `children` is what makes it the hierarchical shape rather than the flat
 * `SymbolInformation[]`, and the server only sends this shape when the client has declared
 * `hierarchicalDocumentSymbolSupport` — see `LspClient.start`'s doc.
 */
export type LspDocumentSymbol = {
  name: string
  detail?: string
  kind: number
  range: LspRange
  selectionRange: LspRange
  children?: LspDocumentSymbol[]
}

/**
 * The `languageId` values the app sends, each one the server matches, and **the app's half of a contract
 * whose failure is silent**.
 *
 * `Language::from_language_id` answers `None` for anything else, after which every language request
 * returns empty and no diagnostic is ever published for that document. There is no error, no
 * console warning and no visible difference from a clean file.
 */
export const LANGUAGE_IDS = ['redextape', 'redextape_c', 'redextape_ml'] as const

export type LanguageId = (typeof LANGUAGE_IDS)[number]

/** `v` as a language of this build, or `null`: what a stored program or a link names. */
export const knownLanguage = (v: unknown): LanguageId | null => LANGUAGE_IDS.find((id) => id === v) ?? null

/**
 * Each language's name on the page, as core's `Language::label` has it: the examples menu's lists, a pick's notice, and
 * the source view's title and editor.
 */
export const LANGUAGE_NAME = {
  redextape: 'redextape',
  redextape_c: 'rxC',
  redextape_ml: 'rxML',
} as const satisfies Record<LanguageId, string>

/**
 * How an rxML function of several parameters is lowered, as core's `Currying::name` spells the modes: one call for each
 * argument, or one call for them all. No other language's program reads it.
 *
 * **A MODE THE LANGUAGE SERVER DOES NOT KNOW READS AS CURRIED THERE, AND THE SERVER DOES NOT SAY SO.**
 */
export const CURRYING_MODES = ['curried', 'all-at-once'] as const

export type Currying = (typeof CURRYING_MODES)[number]

/**
 * The setting's name and each mode's in the source view's `⋯`. **WHAT THE READOUT SAYS TO CHOOSE IS SPELT FROM THESE**,
 * and `pages.test.ts` holds the help page to them, so neither can name a choice the menu does not have.
 */
export const CURRYING_SETTING = 'functions'
export const CURRYING_NAME = {
  curried: 'curried',
  'all-at-once': 'all at once',
} as const satisfies Record<Currying, string>

/** `v` as a mode of this build, or `null`: what a stored program or a link names. */
export const knownCurrying = (v: unknown): Currying | null => CURRYING_MODES.find((mode) => mode === v) ?? null

/**
 * How each language reads in a sentence shown to a user — the colourer's failure notice, which
 * `main.ts` builds from `colour.ts`'s `createGrammarRegistry`, and its ceiling notice.
 *
 * **THE WORD IS THE APP'S EXISTING ONE, NOT A NEW ONE**, per the umbrella's rule that every
 * user-visible word is the umbrella's: `source` is what `main.ts`'s `layoutChanged` calls the source
 * view. `satisfies Record<LanguageId, string>` is what keeps this map total, so a language added without a
 * word here fails here rather than at the call site.
 */
export const LANGUAGE_LABEL = {
  redextape: 'source',
  redextape_c: 'source',
  redextape_ml: 'source',
} as const satisfies Record<LanguageId, string>

/** The file extension each language's synthetic document URI carries. Never fetched, never parsed. */
export const EXTENSION_OF_LANGUAGE = {
  redextape: 'rxt',
  redextape_c: 'rxc',
  redextape_ml: 'rxml',
} as const satisfies Record<LanguageId, string>

/**
 * A synthetic document URI, naming a view and the language its text is in.
 *
 * **A VIEW HAS A DOCUMENT OF ITS OWN IN EACH LANGUAGE**: the server keys documents by this string and reads one in the
 * language it was opened with, so a view whose language changes closes one document and opens another. The URI is never
 * fetched and never parsed: `gen-lsp-types` is taken with default features precisely so `Uri` stays a newtype over
 * `String`, and nothing on either side resolves it.
 */
export function documentUri(viewId: string, language: LanguageId): string {
  return `redextape:///view/${viewId}.${EXTENSION_OF_LANGUAGE[language]}`
}

/** A JSON-RPC response, as the server sends it. Exactly one of `result`/`error` is present. */
export type LspResponse = {
  jsonrpc: '2.0'
  id: RequestId
  result?: unknown
  error?: { code: number; message: string }
}

/** A JSON-RPC notification: no `id`, which is the only thing distinguishing it from a request. */
export type LspNotification = {
  jsonrpc: '2.0'
  method: string
  params?: unknown
}

/** What the server sends. `id` present means a response; absent means a notification. */
export type LspOutgoing = LspResponse | LspNotification

export function isResponse(m: LspOutgoing): m is LspResponse {
  return 'id' in m && m.id !== undefined
}

/** `textDocument/publishDiagnostics`' payload — the only notification the server sends today. */
export type PublishDiagnosticsParams = {
  uri: string
  version?: number
  diagnostics: LspDiagnostic[]
}

/** Posted to the worker. One JSON-RPC message, already serialized. */
export type LspRequestMessage = { kind: 'msg'; json: string }

/**
 * Posted back by the worker.
 *
 * `ready` is sent once, after `init()` resolves, and it is **load-bearing rather than informational**:
 * the wasm module is fetched and instantiated asynchronously, so a message posted before it lands
 * would be handled by a worker with no `LspServer` in it. The client queues until `ready` arrives.
 *
 * `failed` is sent when the module will not load at all, which is a different outcome from the worker
 * dying and gets a different notice — there is nothing to restart.
 */
export type LspReplyMessage =
  | { kind: 'ready' }
  | { kind: 'failed'; reason: string }
  | { kind: 'out'; messages: LspOutgoing[] }
