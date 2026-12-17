import type { LanguageId, LspReplyMessage, LspRequestMessage, PublishDiagnosticsParams } from '../../src/lsp-protocol'

/**
 * What passes between the page and the language server about its documents and its settings, read at the worker, where
 * an order the client's own calls were made in has become the order the server hears.
 *
 * This file is not collected as a test — the browser project's `include` covers only files whose names end in
 * `.test.ts`, and this one does not.
 */

/** The source editor's document in each language. */
export const SOURCE_URIS: Readonly<Record<LanguageId, string>> = {
  redextape: 'redextape:///view/source.rxt',
  redextape_c: 'redextape:///view/source.rxc',
  redextape_ml: 'redextape:///view/source.rxml',
}

/** A message the page posted about a document: the method's last word, and the language and text it carries, if any. */
export type Sent = {
  readonly method: string
  readonly uri: string
  readonly languageId?: string
  readonly text?: string
}

/** A message that set the mode rxML documents are read in: the method's last word, and the mode. */
export type Told = { readonly method: string; readonly currying: string | undefined }

/** One document's diagnostics, as the server sent them. */
export type Published = { readonly uri: string; readonly messages: readonly string[] }

type Settings = { readonly ml?: { readonly currying?: string } }
type Params = {
  readonly initializationOptions?: Settings
  readonly settings?: Settings
  readonly textDocument?: { readonly uri: string; readonly languageId?: string; readonly text?: string }
  readonly contentChanges?: readonly { readonly text: string }[]
}

/**
 * Hear every language server's worker the page makes from here on, in the order its messages are posted and come back.
 * **INSTALLED BEFORE `main()`**, which makes the worker. It stays for the file: each file has a page of its own.
 *
 * `crash` gives the newest worker the `error` event an uncaught throw on its thread does.
 */
export function hearLsp(): {
  readonly sent: Sent[]
  readonly told: Told[]
  readonly published: Published[]
  readonly crash: () => void
} {
  const sent: Sent[] = []
  const told: Told[] = []
  const published: Published[] = []
  let newest: Worker | null = null
  globalThis.Worker = new Proxy(globalThis.Worker, {
    construct(target, args: ConstructorParameters<typeof Worker>, newTarget) {
      const worker: Worker = Reflect.construct(target, args, newTarget)
      if (!String(args[0]).includes('lsp-worker')) return worker
      newest = worker
      const post = worker.postMessage.bind(worker)
      worker.postMessage = (message: LspRequestMessage) => {
        const { method, params } = JSON.parse(message.json) as { method: string; params?: Params }
        const settings = params?.initializationOptions ?? params?.settings
        if (settings !== undefined)
          told.push({ method: method.replace('workspace/', ''), currying: settings.ml?.currying })
        const document = params?.textDocument
        if (document !== undefined) {
          const text = document.text ?? params?.contentChanges?.[0]?.text
          sent.push({
            method: method.replace('textDocument/', ''),
            uri: document.uri,
            ...(document.languageId === undefined ? {} : { languageId: document.languageId }),
            ...(text === undefined ? {} : { text }),
          })
        }
        post(message)
      }
      worker.addEventListener('message', (e: MessageEvent<LspReplyMessage>) => {
        if (e.data.kind !== 'out') return
        for (const m of e.data.messages) {
          if (!('method' in m) || m.method !== 'textDocument/publishDiagnostics') continue
          const { uri, diagnostics } = m.params as PublishDiagnosticsParams
          published.push({ uri, messages: diagnostics.map((d) => d.message) })
        }
      })
      return worker
    },
  })
  return { sent, told, published, crash: () => newest?.dispatchEvent(new Event('error')) }
}
