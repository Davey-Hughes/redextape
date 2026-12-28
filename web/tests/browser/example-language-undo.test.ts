import { isolateHistory } from '@codemirror/commands'
import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import {
  colourOf,
  example,
  exampleItem,
  formatOffered,
  languageChoice,
  pickExample,
  redo,
  runsTo,
  undo,
} from './examples-fixture'
import { examplesButton, fourViewWorkspace, inNormalMode, SHELL, stateIdle, text, undoButton, until } from './harness'
import { hearLsp, SOURCE_URIS } from './lsp-ear'
import { stored } from './share-open-hashchange-fixture'

/**
 * **THE EDITOR'S OWN UNDO AFTER A PICK IN ANOTHER LANGUAGE.** It puts the language back with the text, and everything
 * that reads the program follows as it does at the pick: the colours, the language server, the source view's `⋯`, the
 * compile and the stored program. Driven with the editor's own keys. ONE MOUNT FOR THE FILE, for the reason
 * `app.test.ts` gives.
 *
 * **THE PROGRAM NAMES A VARIABLE `nat`**, which redextape colours as a name and rxC as its type, so one word tells the
 * two grammars apart; and as rxC the program does not parse, so its diagnostics do too.
 */

const PROGRAM = 'let nat = 40;\nnat + 2'

const { redextape: RXT, redextape_c: RXC } = SOURCE_URIS

let view: EditorView
let ear: ReturnType<typeof hearLsp>

const errorMarkers = () => document.querySelectorAll('.cm-editor .cm-lintRange-error, .cm-lint-marker-error').length
/** The newest diagnostics of the document at `uri` sent since `from` was `ear.published.length`. */
const diagnosed = (uri: string, from: number) =>
  ear.published.slice(from).findLast((p) => p.uri === uri)?.messages ?? null

/**
 * Put `src` in the editor as a redextape program and a step of its own in the undo history, and wait for its compile.
 * **A PICK FIRST**, since an edit keeps whatever language the case before left.
 */
async function start(src: string): Promise<void> {
  await pickExample('sum-to')
  view.dispatch({
    changes: { from: 0, to: view.state.doc.length, insert: src },
    annotations: isolateHistory.of('full'),
  })
  await runsTo('42')
}

beforeAll(async () => {
  ear = hearLsp()
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
})

describe('Mod-z after a pick in another language', () => {
  it('puts back the program in its own language, and redo puts back the pick in its', async () => {
    await start(PROGRAM)
    await until(() => colourOf('nat') === 'tok-ident', 'redextape’s colours')
    await pickExample('fact', 'redextape_c')
    await until(() => colourOf('nat') === 'tok-keyword', 'rxC’s colours')
    await runsTo('24')
    expect(stored()).toMatchObject({ text: example('fact', 'redextape_c').text, language: 'redextape_c' })

    let sent = ear.sent.length
    const published = ear.published.length
    view.focus()
    await undo()
    expect(text(view)).toBe(PROGRAM)
    expect(undoButton(), 'the pick’s own undo has nothing left to put back').toBeNull()
    expect(ear.sent.slice(sent), 'the rxC document closed, and then the redextape one opened').toEqual([
      { method: 'didClose', uri: RXC },
      { method: 'didOpen', uri: RXT, languageId: 'redextape', text: PROGRAM },
    ])
    expect(formatOffered()).toBe(true)
    await until(() => colourOf('nat') === 'tok-ident', 'redextape’s colours again')
    await until(() => diagnosed(RXT, published) !== null, 'redextape’s diagnostics')
    expect(diagnosed(RXT, published)).toEqual([])
    expect(errorMarkers()).toBe(0)
    await runsTo('42')
    expect(stored()).toMatchObject({ text: PROGRAM, language: 'redextape' })

    sent = ear.sent.length
    await redo()
    expect(text(view)).toBe(example('fact', 'redextape_c').text)
    expect(ear.sent.slice(sent)).toEqual([
      { method: 'didClose', uri: RXT },
      { method: 'didOpen', uri: RXC, languageId: 'redextape_c', text: example('fact', 'redextape_c').text },
    ])
    expect(formatOffered()).toBe(false)
    await until(() => colourOf('nat') === 'tok-keyword', 'rxC’s colours again')
    await runsTo('24')
    expect(stored()).toMatchObject({ text: example('fact', 'redextape_c').text, language: 'redextape_c' })
  })

  /**
   * **THE EDIT AND THE PICK ARE MADE IN ONE TASK**, inside the time the history joins edits over, so a pick that was
   * not a step of its own would take the edit back with it.
   */
  it('puts back what was typed just before the pick, and then takes back the typing', async () => {
    await start(PROGRAM)
    view.dispatch({
      changes: { from: view.state.doc.length, insert: ' + 1' },
      annotations: isolateHistory.of('before'),
      userEvent: 'input.type',
    })
    examplesButton().click()
    languageChoice('redextape_ml').click()
    exampleItem('fact', 'redextape_ml').click()
    expect(text(view), 'precondition: the pick was made').toBe(example('fact', 'redextape_ml').text)

    view.focus()
    await undo()
    expect(text(view)).toBe(`${PROGRAM} + 1`)
    await runsTo('43')
    await undo()
    expect(text(view)).toBe(PROGRAM)
    await runsTo('42')
    expect(stored()).toMatchObject({ text: PROGRAM, language: 'redextape' })
  })

  /**
   * **A CHANGE OF LANGUAGE ALONE IS A STEP BACK TOO**, though the text does not change: a link can carry the page's own
   * text in another language. The language is part of the program, so this step withdraws the link's undo as any edit
   * that changes the program does.
   */
  it('puts back the language where a link changed nothing else, and withdraws the link’s undo', async () => {
    await start(PROGRAM)
    location.hash = await linkBeforeFlags({
      program: PROGRAM,
      language: 'redextape_c',
      encoding: 'unary',
      workspace: serializeWorkspace(fourViewWorkspace()),
      positions: {},
    })
    // BEFORE THE LINK'S COMPILE, a wait on which could spend the seconds its undo is offered for.
    await until(() => undoButton() !== null && ear.sent.at(-1)?.uri === RXC, 'the open')
    view.focus()
    await undo()
    expect(text(view)).toBe(PROGRAM)
    expect(undoButton()).toBeNull()
    await runsTo('42')
    expect(stored()).toMatchObject({ text: PROGRAM, language: 'redextape' })
  })

  it('does the same for vim’s u', async () => {
    const keymap = document.querySelector<HTMLSelectElement>('#keymap') as HTMLSelectElement
    const choose = (mode: string): void => {
      keymap.value = mode
      keymap.dispatchEvent(new Event('change'))
    }
    await start(PROGRAM)
    choose('vim')
    try {
      await until(() => inNormalMode(view), 'vim’s normal mode')
      await pickExample('fact', 'redextape_ml')
      await runsTo('24')
      view.focus()
      await userEvent.keyboard('u')
      expect(text(view)).toBe(PROGRAM)
      await runsTo('42')
      expect(stored()).toMatchObject({ text: PROGRAM, language: 'redextape' })
    } finally {
      choose('default')
    }
  })
})
