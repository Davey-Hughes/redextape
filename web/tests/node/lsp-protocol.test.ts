import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import {
  CURRYING_MODES,
  documentUri,
  EXTENSION_OF_LANGUAGE,
  isResponse,
  knownCurrying,
  knownLanguage,
  LANGUAGE_IDS,
  LANGUAGE_NAME,
} from '../../src/lsp-protocol'

/** The server's list: every grammar the repository ships. */
const LANGUAGE_RS = fileURLToPath(new URL('../../../crates/redextape-lsp/src/language.rs', import.meta.url))
/** Core's list: the languages a program can be written in. */
const CORE_LANGUAGE_RS = fileURLToPath(new URL('../../../crates/redextape-core/src/language.rs', import.meta.url))

describe('the language ids the client sends', () => {
  /**
   * **A CONTRACT WHOSE BREACH IS SILENT.** `Language::from_language_id` answers `None` for an id it
   * does not match, and every language request then returns empty — no error, no console warning,
   * and on screen a file with no problems in it.
   *
   * Read out of the Rust source rather than restated, so this fails when the server's list changes
   * rather than when someone remembers to update a copy. **A SUBSET, NOT AN EQUALITY**: the server
   * matches the languages of every grammar the repository ships, and the app sends only those a program is written in.
   */
  it('are each an id `Language::from_language_id` matches', () => {
    const rust = readFileSync(LANGUAGE_RS, 'utf8')
    const body = rust.slice(rust.indexOf('pub fn from_language_id'))
    const end = body.indexOf('\n    }')
    // Every `"id" => Some(...)` arm in the match, in source order.
    const arms = [...body.slice(0, end).matchAll(/"([a-z_]+)"\s*=>\s*Some\(/g)].map((m) => m[1])

    expect(arms.length, 'the parse found no arms — the match block has been reshaped').toBeGreaterThan(0)
    expect(arms).toEqual(expect.arrayContaining([...LANGUAGE_IDS]))
  })
})

/**
 * **THE APP'S LANGUAGES ARE CORE'S, IN CORE'S ORDER**, read out of the Rust source for the reason above: an id the
 * worker does not know throws out of its compile, and a name or an extension that differed would be the app's alone.
 */
describe('the languages a program can be written in', () => {
  const core = readFileSync(CORE_LANGUAGE_RS, 'utf8')
  const variants = [
    ...(/pub const ALL: \[Language; \d+\] = \[([^\]]+)\]/.exec(core)?.[1] ?? '').matchAll(/Language::(\w+)/g),
  ].map((m) => m[1])

  /** What core's `Language::<method>` answers for each of `Language::ALL`. */
  const declared = (method: string): (string | undefined)[] => {
    const at = core.indexOf(`pub fn ${method}(self)`)
    const body = core.slice(at, core.indexOf('\n    }', at))
    return variants.map((v) => new RegExp(`Language::${v} => "([^"]+)"`).exec(body)?.[1])
  }

  it('are the ids core declares, in its order', () => {
    expect(variants.length, 'the parse found no languages — `Language::ALL` has been reshaped').toBeGreaterThan(0)
    expect([...LANGUAGE_IDS]).toEqual(declared('lsp_id'))
  })

  it('have the extensions core declares', () => {
    expect(LANGUAGE_IDS.map((id) => EXTENSION_OF_LANGUAGE[id])).toEqual(declared('extension'))
  })

  it('have the names core declares', () => {
    expect(LANGUAGE_IDS.map((id) => LANGUAGE_NAME[id])).toEqual(declared('label'))
  })

  it('are known by their ids alone', () => {
    for (const id of LANGUAGE_IDS) expect(knownLanguage(id)).toBe(id)
    for (const v of ['rxC', 'rxc', 'REDEXTAPE', 'redextape_rxm', '', null, undefined, 1, ['redextape']])
      expect(knownLanguage(v), JSON.stringify(v)).toBeNull()
  })
})

/**
 * **THE APP'S MODES ARE CORE'S, IN CORE'S ORDER**, read out of the Rust source for the reason above: the worker throws
 * out of its compile for a mode it does not know, and the language server reads one as curried and says nothing.
 */
describe('the modes an rxML program is lowered in', () => {
  it('are the ones core names, the default first', () => {
    const core = readFileSync(CORE_LANGUAGE_RS, 'utf8')
    const names = [...core.matchAll(/Currying::\w+ => "([^"]+)"/g)].map((m) => m[1])
    expect(names.length, 'the parse found no modes — `Currying::name` has been reshaped').toBeGreaterThan(0)
    expect([...CURRYING_MODES]).toEqual(names)
  })

  it('are known by their names alone', () => {
    for (const mode of CURRYING_MODES) expect(knownCurrying(mode)).toBe(mode)
    for (const v of ['all at once', 'all_at_once', 'Curried', '', null, undefined, true, 1, ['curried']])
      expect(knownCurrying(v), JSON.stringify(v)).toBeNull()
  })
})

describe('document URIs', () => {
  it('are per view, so two views on one language are two documents', () => {
    expect(documentUri('v1', 'redextape')).not.toEqual(documentUri('v2', 'redextape'))
  })

  it('carry the language extension', () => {
    expect(documentUri('v1', 'redextape')).toBe('redextape:///view/v1.rxt')
  })
})

describe('isResponse', () => {
  it('splits on the presence of an id, which is what JSON-RPC uses', () => {
    expect(isResponse({ jsonrpc: '2.0', id: 1, result: null })).toBe(true)
    expect(isResponse({ jsonrpc: '2.0', method: 'textDocument/publishDiagnostics', params: {} })).toBe(false)
  })
})
