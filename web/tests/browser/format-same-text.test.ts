import { diagnosticCount } from '@codemirror/lint'
import { StateEffect } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { DEBOUNCE_MS } from '../../src/compile'
import { applyEdits } from '../../src/lsp-text'
import { idle, lambdaStepText, linkAt, linkedSource, SHELL, stateIdle, tmStepText, until } from './harness'

/**
 * **A FORMAT OF TEXT ALREADY FORMATTED LEAVES THE RUNS AND THE LINK WHERE THEY WERE.** An answer to one may
 * replace the whole document by the same text, which `lsp-text.ts`'s `applyEdits` dispatches and CodeMirror reports
 * as a change. Compiled again, the program would put every run back at step 0 and the edit would
 * clear the link, so with *format on blur* on, a click from the editor on a step control would undo the run it
 * stepped. The edit goes through `applyEdits` here, whatever the server answers.
 */

/** The program `setup.ts` stores for every browser file; `running-focus.test.ts` has its owners step by step. */
const SAMPLE = 'let x: Nat = 40; x + 2'
const PLUS = SAMPLE.indexOf('+')

/** The `compile` requests posted to a worker, by generation, once `Worker`'s own `postMessage` is wrapped below. */
const compiles: number[] = []
const post = Worker.prototype.postMessage
Worker.prototype.postMessage = function (this: Worker, message: unknown, ...rest: unknown[]): void {
  const sent = message as { kind?: unknown; gen?: unknown } | null
  if (sent?.kind === 'compile' && typeof sent.gen === 'number') compiles.push(sent.gen)
  ;(post as (...args: unknown[]) => void).apply(this, [message, ...rest])
}

let view: EditorView

const step = () =>
  [...document.querySelectorAll<HTMLButtonElement>('[data-leaf="lambda-0"] .controls button')]
    .find((b) => b.textContent === '▶')
    ?.click()
/** The running focus's text and its claim: `coincident` where the link is on the same construct. */
const focused = () => {
  const el = document.querySelector('.cm-editor [class*="is-focus-"]')
  return el === null ? '' : `${el.className.replace('is-focus-', '')}:${el.textContent ?? ''}`
}
/** Longer than the compile's debounce, so a compile that was scheduled has been posted. */
const pastDebounce = () => new Promise((r) => setTimeout(r, DEBOUNCE_MS + 200))
/** The server's answer to a format: one edit over the whole of the one-line document, applied as `main.ts` applies it. */
const format = (text: string) => {
  const end = { line: 0, character: view.state.doc.length }
  applyEdits(view, [{ range: { start: { line: 0, character: 0 }, end }, newText: text }], view.state.doc)
}

beforeAll(async () => {
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(idle, 'the first compile')
})

describe('a format that replaces the program with the same text', () => {
  it('compiles nothing, and leaves the runs, the link and the running focus as they were', async () => {
    expect(view.state.doc.toString(), 'precondition: the stored program').toBe(SAMPLE)
    step()
    step()
    expect(lambdaStepText()).toContain('step 2')
    linkAt(view, PLUS)
    await until(() => linkedSource() === 'x + 2', 'the link on `x + 2`')
    expect(focused(), 'precondition: step 2 is within the linked `x + 2`').toBe('coincident:x + 2')
    const tm = tmStepText()
    const before = compiles.length
    expect(before, 'precondition: the compiles posted are counted').toBeGreaterThan(0)

    let changes = 0
    const counted = EditorView.updateListener.of((u) => {
      if (u.docChanged) changes += 1
    })
    view.dispatch({ effects: StateEffect.appendConfig.of(counted) })
    format(SAMPLE)
    expect(changes, 'precondition: the format is an edit, as CodeMirror reports it').toBe(1)
    // `compile.ts`'s `schedule` MARKS THE RESULTS RUNNING AS IT IS CALLED, so this is read before any wait.
    expect(stateIdle(), 'a compile was scheduled').toBe(true)
    expect(linkedSource(), 'the link’s mark in the source').toBe('x + 2')
    expect(focused(), 'the running focus’s mark in the source').toBe('coincident:x + 2')

    await pastDebounce()
    expect(compiles.length, 'a compile was posted').toBe(before)
    expect(lambdaStepText(), 'the λ run was put back').toContain('step 2')
    expect(tmStepText(), 'the TM run was put back').toBe(tm)
    expect(linkedSource()).toBe('x + 2')
    expect(document.querySelectorAll('[data-leaf="tm-0"] .state-row.is-linked').length).toBeGreaterThan(0)
  })

  // ANY OTHER EDIT OF THE SAME TEXT IS AN EDIT STILL, as the suite's own `settled` relies on to start a run afresh.
  it('still compiles the same text again for an edit that is not a format’s, and clears the link', async () => {
    const before = compiles.length
    expect(lambdaStepText(), 'precondition: the run is where the case above left it').toContain('step 2')
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: SAMPLE } })
    expect(stateIdle(), 'the compile is scheduled at the edit').toBe(false)
    expect(linkedSource()).toBe('')
    await until(idle, 'the same program’s compile')
    expect(compiles.length).toBe(before + 1)
    expect(lambdaStepText()).toContain('step 0')
  })

  it('still compiles a format that changes the text', async () => {
    const before = compiles.length
    format(`${SAMPLE} `)
    expect(stateIdle(), 'the compile is scheduled at the edit').toBe(false)
    await until(idle, 'the formatted program’s compile')
    expect(compiles.length).toBe(before + 1)
  })

  // THE EDIT TAKES THE LINT MARKS WITH THE TEXT IT REPLACES, so the server is told of it: what it sends back is what
  // puts them there again.
  it('gets the lint marks back from the language server', async () => {
    const wrong = '1 + true'
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: wrong } })
    await until(() => diagnosticCount(view.state) > 0, 'the type error’s mark')
    format(wrong)
    expect(diagnosticCount(view.state), 'precondition: the edit drops the marks').toBe(0)
    await until(() => diagnosticCount(view.state) > 0, 'the mark to come back')
  })
})
