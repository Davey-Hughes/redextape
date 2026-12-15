import { beforeAll, describe, expect, it } from 'vitest'
import { Parser } from 'web-tree-sitter'
import goldenRaw from '../../../grammars/capture-golden.json?raw'
import redextapeHighlights from '../../../grammars/tree-sitter-redextape/queries/highlights.scm?raw'
import redextapeWasmUrl from '../../../grammars/tree-sitter-redextape/tree-sitter-redextape.wasm?url'
import cHighlights from '../../../grammars/tree-sitter-redextape-c/queries/highlights.scm?raw'
import cWasmUrl from '../../../grammars/tree-sitter-redextape-c/tree-sitter-redextape-c.wasm?url'
import lambdaHighlights from '../../../grammars/tree-sitter-redextape-lambda/queries/highlights.scm?raw'
import lambdaWasmUrl from '../../../grammars/tree-sitter-redextape-lambda/tree-sitter-redextape-lambda.wasm?url'
import mlHighlights from '../../../grammars/tree-sitter-redextape-ml/queries/highlights.scm?raw'
import mlWasmUrl from '../../../grammars/tree-sitter-redextape-ml/tree-sitter-redextape-ml.wasm?url'
import rxmHighlights from '../../../grammars/tree-sitter-redextape-rxm/queries/highlights.scm?raw'
import rxmWasmUrl from '../../../grammars/tree-sitter-redextape-rxm/tree-sitter-redextape-rxm.wasm?url'
import tmHighlights from '../../../grammars/tree-sitter-redextape-tm/queries/highlights.scm?raw'
import tmWasmUrl from '../../../grammars/tree-sitter-redextape-tm/tree-sitter-redextape-tm.wasm?url'
import init, { captureClasses } from '../../../pkg/redextape_wasm.js'
import {
  type CaptureTable,
  classMapFrom,
  colourSpans,
  createGrammarRegistry,
  type GrammarRegistry,
} from '../../src/colour'
import { tokenClassName } from '../../src/theme'
import { TOKEN_CLASSES, type TokenClass } from '../../src/types'

/**
 * **THE GRAMMAR DIFFERENTIAL, CROSSED INTO THE BROWSER.**
 *
 * `redextape-grammar-check` holds the six grammars to the hand-written front end span for span, and it
 * **cannot run here**: its `build.rs` compiles six generated `parser.c` into itself through `cc`, so
 * there is no wasm build of it. What runs here is the other artefact — the six committed `.wasm`, which no
 * Rust test can load, under `web-tree-sitter`, the runtime the app colours with. The two meet in
 * `grammars/capture-golden.json`, which that crate's `tests/golden.rs` emits and verifies.
 *
 * **SO THIS TEST FAILS IF THE ARTEFACT MOVES**: a grammar ABI bump, a bumped tree-sitter CLI, or a
 * committed `.wasm` that no longer matches its own `grammar.js`.
 *
 * **THE COLLAPSE IS THE WHOLE COMPARISON, NOT A DETAIL OF IT.** `Grammar::captures` does not return a
 * raw capture list: it keys captures by `(start, end)` into a `BTreeMap`, rejects two captures on one
 * range that disagree, and drains in offset order. A raw list is a different sequence, and asserting one
 * against the other would be a reconciliation dressed as an equality. `colourSpans` — the app's own
 * function, from `src/colour.ts` — collapses identically and by design, so it is called here rather
 * than reimplemented.
 *
 * **OFFSETS ARE UTF-16 CODE UNITS.** The golden is written in them and the Rust side does the converting,
 * because this side is the one under test and a conversion here would be a second thing that could be
 * wrong. The λ fixture is what makes the choice observable: over pure ASCII the two units agree, and its
 * first binder sits at 1..2 in code units against 1..3 in bytes.
 *
 * **THE SIX TABLES DISAGREE ON `@function`, `@variable.parameter`, `@label.reference` AND `@type.builtin`,
 * AND THAT IS WHY THE LOOP BELOW IS PER LANGUAGE.** One merged pass over six grammars would colour an rxm
 * mnemonic as an identifier and agree with itself while doing it. `capture-golden.json` is keyed by
 * `languageId` for the same reason, and the Rust side asserts each witness class stays with the languages
 * that own it.
 *
 * **REAL TIMERS.** The awaits below are wasm fetches; a fake clock plus an awaited fetch is a deadlock
 * rather than a slow test.
 */

/** One golden span: a UTF-16 start, a UTF-16 end, and a `TokenClass` name. */
type GoldenSpan = [start: number, end: number, cls: string]

/** One golden fixture: the text, and what `Grammar::captures` makes of it. */
type GoldenFixture = { src: string; spans: GoldenSpan[] }

/** The whole file: language, then fixture name. */
type Golden = Record<string, Record<string, GoldenFixture>>

const golden = JSON.parse(goldenRaw) as Golden

/** The language ids of the six grammars the repository ships, which the golden is keyed by. */
const GRAMMAR_IDS = [
  'redextape',
  'redextape_c',
  'redextape_ml',
  'redextape_lambda',
  'redextape_tm',
  'redextape_rxm',
] as const

type GrammarId = (typeof GRAMMAR_IDS)[number]

/**
 * The artefacts under test, named here: `colour.ts`'s own table holds the source's grammar alone.
 *
 * **THE POINT IS THAT THIS TEST SAYS WHICH `.wasm` IT READ.** `createGrammarRegistry` takes `sources`,
 * so swapping two rows below is the one-line sabotage that shows the comparison is reading the compiled
 * artefact and not merely the query text.
 */
const SOURCES: Record<GrammarId, { readonly wasmUrl: string; readonly highlights: string }> = {
  redextape: { wasmUrl: redextapeWasmUrl, highlights: redextapeHighlights },
  redextape_c: { wasmUrl: cWasmUrl, highlights: cHighlights },
  redextape_ml: { wasmUrl: mlWasmUrl, highlights: mlHighlights },
  redextape_lambda: { wasmUrl: lambdaWasmUrl, highlights: lambdaHighlights },
  redextape_tm: { wasmUrl: tmWasmUrl, highlights: tmHighlights },
  redextape_rxm: { wasmUrl: rxmWasmUrl, highlights: rxmHighlights },
}

/** The golden's class name as the app's `TokenClass`, or a failure naming the name it could not place. */
const asTokenClass = (name: string): TokenClass => {
  const hit = TOKEN_CLASSES.find((c) => c === name)
  if (hit === undefined) throw new Error(`the golden names \`${name}\`, which is not a TokenClass this app has`)
  return hit
}

/** The golden's key as a grammar's id, or a failure: an unknown one would otherwise be skipped silently. */
const asGrammarId = (id: string): GrammarId => {
  const hit = GRAMMAR_IDS.find((l) => l === id)
  if (hit === undefined) throw new Error(`the golden names the language \`${id}\`, which no grammar here has`)
  return hit
}

/** Per language, capture name to CSS class — built from the wasm export, every table of it. */
let classes: Map<string, Map<string, string>>

/** One registry for the file, as the app keeps one for the page. */
let registry: GrammarRegistry<GrammarId>

/** The failures the registry reported, so a grammar that did not load fails loudly instead of uncoloured. */
const failures: string[] = []

beforeAll(async () => {
  // `captureClasses()` is a wasm export and throws if the module is not live — the same ordering
  // constraint `main.ts` documents around its own call.
  await init()
  classes = classMapFrom(captureClasses() as CaptureTable[])
  registry = createGrammarRegistry({
    onFailure: (id, reason) => failures.push(`${id}: ${reason}`),
    // THE SHARED `web-tree-sitter.wasm`, WHICH IS NOT ANY ONE LANGUAGE'S FAILURE and is reported apart
    // from them. Into the same list: either way this file's assertion is that nothing failed at all.
    onRuntimeFailure: (reason) => failures.push(`the runtime: ${reason}`),
    sources: SOURCES,
  })
})

describe('the committed grammar .wasm agree with the Rust differential, span for span', () => {
  for (const [languageKey, fixtures] of Object.entries(golden)) {
    for (const [name, fixture] of Object.entries(fixtures)) {
      it(`${languageKey}: ${name}`, async () => {
        const languageId = asGrammarId(languageKey)
        const grammar = await registry.load(languageId)
        expect(failures, 'a grammar that will not load is this test failing, not this test skipping').toEqual([])
        if (grammar === null) throw new Error(`${languageId}: the grammar did not load`)

        const parser = new Parser()
        try {
          parser.setLanguage(grammar.language)
          const tree = parser.parse(fixture.src)
          if (tree === null) throw new Error(`${languageId}: the parser returned no tree`)
          try {
            // **A FIXTURE THAT DOES NOT PARSE CLEANLY YIELDS A SHORT CAPTURE LIST**, and a short list
            // that is a prefix of the truth is the shape of a comparison that passes while covering
            // nothing. The Rust side's authority check is the mirror of this one.
            expect(tree.rootNode.hasError, `${languageId}: \`${name}\` did not parse cleanly here`).toBe(false)

            const byCapture = classes.get(languageId)
            if (byCapture === undefined) throw new Error(`${languageId}: captureClasses() has no table for it`)

            // **THE DISAGREEMENT RULE, WHICH THE COLLAPSE CANNOT CARRY.** `Grammar::captures` returns
            // `Err` when two captures on one range project to different classes; `colourSpans` takes
            // the last of them, deliberately matching `BTreeMap::insert` rather than throwing inside a
            // render path. So the refusal lives here, over the raw captures, and without it this file
            // would compare a collapse whose soundness nothing on this side had checked.
            //
            // **THE RANGE IS DOUBLED AND THE CAPTURED NODE'S OFFSETS ARE NOT.** `QueryOptions`'
            // `startIndex`/`endIndex` are 2 × UTF-16 code units in web-tree-sitter 0.27.1, while
            // `node.startIndex` is plain code units — `colourSpans`'s own comment holds the doubling, and
            // `docs/superpowers/notes/2026-10-17-code-history-web-src.md`'s entry above `colourSpans` the
            // measurement that tells code units from bytes.
            const seen = new Map<string, string>()
            for (const c of grammar.query.captures(tree.rootNode, {
              startIndex: 0,
              endIndex: fixture.src.length * 2,
            })) {
              const cls = byCapture.get(c.name)
              if (cls === undefined) continue
              const key = `${c.node.startIndex}:${c.node.endIndex}`
              const prev = seen.get(key)
              expect(
                prev ?? cls,
                `${languageId}: \`${name}\`: two captures on ${key} disagree, the second via @${c.name}`,
              ).toBe(cls)
              seen.set(key, cls)
            }

            const got = colourSpans(grammar.query, tree.rootNode, [{ from: 0, to: fixture.src.length }], byCapture)
            const want = fixture.spans.map(([from, to, cls]) => ({ from, to, cls: tokenClassName(asTokenClass(cls)) }))
            expect(got).toEqual(want)
          } finally {
            tree.delete()
          }
        } finally {
          parser.delete()
        }
      })
    }
  }

  /**
   * The golden covers all six grammars.
   *
   * Without this, deleting a language from the fixture file would delete its coverage here and leave
   * every remaining test green — the loop above iterates the FILE, so an absent language is not a
   * failure, it is silence. The Rust side refuses a language the golden carries and no fixture
   * computes; this is the other direction.
   */
  it('covers every grammar the repo ships', () => {
    expect(Object.keys(golden).sort()).toEqual([...GRAMMAR_IDS].sort())
  })
})
