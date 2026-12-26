import { StateEffect } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { FORMAT_ON_BLUR_KEY } from '../../src/editor-prefs'
import { applyEdits } from '../../src/lsp-text'
import { example } from './examples-fixture'
import { chooseEncoding, encodingShown, examplesButton, SHELL, stateIdle, undoButton, until } from './harness'

/**
 * **A PICK'S UNDO OUTLIVES A FORMAT ON BLUR THAT CHANGES NOTHING** — Plan 7 part 6a spec §4.5. The undo is withdrawn
 * at the next edit to the program, since it would throw that edit away. With *format on blur* on, leaving the editor
 * for the undo button asks the language server to format, and a formatted example comes back as it went: the server
 * answers either no edit, or one edit replacing the whole document by the same text, a transaction that changes the
 * document and leaves it equal. Neither is an edit anything could lose, so the undo stays. *Format on blur* is stored
 * at module scope, before `main()` reads it, as a returning visitor's choice would be. ONE MOUNT FOR THE FILE, for the
 * reason `app.test.ts` gives.
 */

localStorage.setItem(FORMAT_ON_BLUR_KEY, 'true')

/**
 * The format requests posted to a worker and those answered, counted from before the app mounts: **THE FORMAT PASS
 * HAS LANDED WHEN ITS REQUEST IS ANSWERED**, whichever answer the server gives. The language server is sent each
 * message as `{ kind: 'msg', json }` and answers `{ kind: 'out', messages }` (`lsp-protocol.ts`). The answer is heard
 * here after the client's own listener, attached when the app built the worker, so its edits are applied by then.
 */
const formats = { asked: 0, answered: 0 }
const post = Worker.prototype.postMessage
Worker.prototype.postMessage = function (this: Worker, message: unknown, ...rest: unknown[]): void {
  const sent = message as { kind?: unknown; json?: unknown } | null
  const rpc = sent?.kind === 'msg' && typeof sent.json === 'string' ? JSON.parse(sent.json) : null
  if (rpc?.method === 'textDocument/formatting') {
    formats.asked += 1
    const heard = (e: MessageEvent) => {
      if (e.data?.kind !== 'out' || !e.data.messages.some((m: { id?: number }) => m.id === rpc.id)) return
      this.removeEventListener('message', heard)
      formats.answered += 1
    }
    this.addEventListener('message', heard)
  }
  ;(post as (...args: unknown[]) => void).apply(this, [message, ...rest])
}

const item = (id: string) =>
  document.querySelector<HTMLButtonElement>(`#examples-menu button[data-example="${id}"]`) as HTMLButtonElement

let view: EditorView

beforeAll(async () => {
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
})

describe('a pick, with format on blur', () => {
  /**
   * **THE FOCUS LEAVES THE EDITOR BY KEYS, AND THE FORMAT PASS LANDS BEFORE THE UNDO IS CLICKED.** A pointer click
   * races the pass — its mousedown blurs the editor, and whether the answer lands before its click is timing, which a
   * test's instant click nearly always wins and a hand's slower one can lose. Going by keys leaves the editor well
   * before the undo is pressed, so the pass has landed by then, every time.
   */
  it('can still be undone once the focus has left the editor and its format pass has landed', async () => {
    expect(document.querySelector<HTMLInputElement>('#format-on-blur')?.checked).toBe(true)
    // THE PAGE OPENS UNDER `unary`, the encoding `setup.ts` stores its program under, and a pick keeps it (the 6a
    // spec's §4.5 note of 2026-11-30), so the undo leaves it where the pick did.
    expect(encodingShown(), 'precondition: the page is on unary').toBe('unary')

    await userEvent.click(examplesButton())
    await userEvent.click(item('sum-to'))
    expect(view.state.doc.toString()).toBe(example('sum-to').text)
    await userEvent.click(view.contentDOM)
    expect(view.hasFocus).toBe(true)
    await until(() => formats.answered === formats.asked, 'the formats asked on the way here to be answered')
    const before = formats.asked

    // BACK ALONG THE TAB ORDER TO THE NOTICE LINE, a key at a time, as a keyboard user reaches the undo: Escape
    // first, since in the editor Shift+Tab takes an indent off an indented line (`editor-tab.ts`), an edit that would
    // withdraw the undo.
    await userEvent.keyboard('{Escape}')
    for (let i = 0; i < 40 && document.activeElement !== undoButton(); i += 1) {
      await userEvent.keyboard('{Shift>}{Tab}{/Shift}')
    }
    await until(() => formats.asked > before && formats.answered === formats.asked, 'the format pass on blur')
    expect(view.state.doc.toString(), 'the pass changed nothing').toBe(example('sum-to').text)
    expect(document.activeElement, 'the undo was withdrawn before it could be reached').toBe(undoButton())

    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe('let x: Nat = 40; x + 2')
    expect(encodingShown()).toBe('unary')
  })

  /**
   * **AND BY A CLICK HELD AS A HAND HOLDS ONE.** The mousedown blurs the editor, and a quarter of a second passes
   * before the click: the format pass lands in between, which a test's own instant click does not give it time to.
   */
  it('can still be undone by a click on undo, straight from the editor', async () => {
    // FORMATTED ALREADY, so the pass that leaving the editor for the menu asks for cannot change what the pick replaces.
    const formatted = 'let x = 40;\nx + 2\n'
    // ON `unary` WHATEVER THE CASE ABOVE LEFT, so this case fails for its own undo and not for that one's.
    if (encodingShown() !== 'unary') await chooseEncoding('unary')
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: formatted } })
    await until(stateIdle, 'the formatted program’s compile')
    expect(encodingShown(), 'precondition: the page is on unary').toBe('unary')

    await userEvent.click(examplesButton())
    await userEvent.click(item('fact'))
    expect(view.state.doc.toString()).toBe(example('fact').text)
    await userEvent.click(view.contentDOM)
    expect(view.hasFocus).toBe(true)

    await userEvent.click(undoButton() as HTMLButtonElement, { delay: 250 })
    expect(view.state.doc.toString()).toBe(formatted)
    expect(encodingShown()).toBe('unary')
  })

  /**
   * **AND THROUGH AN ANSWER OF THE SAME TEXT AS ONE EDIT, WHATEVER THE SERVER ANSWERS**: applied here as `main.ts`
   * applies a format's answer (`lsp-text.ts`'s `applyEdits`), as a transaction that changes the document.
   */
  it('outlives a format answered with one edit that replaces the document by the same text', async () => {
    await userEvent.click(examplesButton())
    await userEvent.click(item('sum-to'))
    const picked = example('sum-to').text
    expect(view.state.doc.toString()).toBe(picked)
    expect(undoButton(), 'precondition: the pick offers its undo').not.toBeNull()
    await until(stateIdle, 'the picked example’s compile')

    let changes = 0
    const counted = EditorView.updateListener.of((u) => {
      if (u.docChanged) changes += 1
    })
    view.dispatch({ effects: StateEffect.appendConfig.of(counted) })
    const doc = view.state.doc
    const end = { line: doc.lines - 1, character: doc.line(doc.lines).length }
    applyEdits(view, [{ range: { start: { line: 0, character: 0 }, end }, newText: picked }], doc)
    expect(changes, 'precondition: the answer is applied as a change to the document').toBe(1)
    expect(view.state.doc.toString()).toBe(picked)
    expect(undoButton(), 'the undo was withdrawn for an edit that changed nothing').not.toBeNull()
    expect(stateIdle(), 'a compile was scheduled for an edit that changed nothing').toBe(true)

    // ANY OTHER EDIT WITHDRAWS IT: it is one the undo would throw away.
    view.dispatch({ changes: { from: 0, insert: ' ' } })
    expect(undoButton()).toBeNull()
  })
})
