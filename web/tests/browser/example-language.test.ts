import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { compiledAs, hearSessionWorkers } from './clif-fixture'
import { colourOf, example, formatOffered, messagesIn, pickExample, runsTo } from './examples-fixture'
import {
  fourViewWorkspace,
  retryUntilTooltipOpens,
  retype,
  SHELL,
  sourcePane,
  stateIdle,
  text,
  tooltipTextOf,
  until,
} from './harness'
import { hearLsp, SOURCE_URIS } from './lsp-ear'

/**
 * **OPENING AN EXAMPLE OF ANOTHER LANGUAGE, AS THE EDITOR AND THE LANGUAGE SERVER MEET IT**: what it runs as, its
 * colours, its document, its diagnostics and its formatter. `example-language-views.test.ts` holds what it does to the
 * views, and `examples-menu.test.ts` the menu. ONE MOUNT FOR THE FILE, for the reason `app.test.ts` gives.
 */

let view: EditorView
let lsp: ReturnType<typeof hearLsp>
let session: ReturnType<typeof hearSessionWorkers>

const errors = () => [...document.querySelectorAll('.cm-editor .cm-lintRange-error')].map((el) => el.textContent)
const messages = () => messagesIn(view)
/** What a user's leaving the editor gives it. */
const blur = () => view.contentDOM.dispatchEvent(new FocusEvent('blur'))

beforeAll(async () => {
  lsp = hearLsp()
  session = hearSessionWorkers()
  await page.viewport(1280, 800)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
})

afterAll(() => session.restore())

describe('an example of another language', () => {
  it('runs as its language and is coloured by its grammar', async () => {
    await pickExample('fact', 'redextape_c')
    await runsTo('24')
    expect(compiledAs(session.heard)).toBe('redextape_c')
    await until(() => colourOf('nat') === 'tok-keyword', 'rxC’s colours')
  })

  /**
   * **NO SERVER READS ONE LANGUAGE'S TEXT AS ANOTHER'S**: the new text is never sent under the old name, and the old
   * document is gone before the new one comes.
   */
  it('closes the old document on the language server, and then opens the new one in its language', async () => {
    await pickExample('sum-to')
    const from = lsp.sent.length
    const picks = ['redextape_c', 'redextape_ml', 'redextape'] as const
    for (const language of picks) await pickExample('fact', language)
    expect(lsp.sent.slice(from).filter((m) => m.method.startsWith('did'))).toEqual(
      picks.flatMap((language, i) => [
        { method: 'didClose', uri: SOURCE_URIS[picks[i - 1] ?? 'redextape'] },
        { method: 'didOpen', uri: SOURCE_URIS[language], languageId: language, text: example('fact', language).text },
      ]),
    )
  })

  it('has an error typed into it flagged where it stands, in its language’s words', async () => {
    await pickExample('fact', 'redextape_c')
    const at = text(view).indexOf('nat r = 1')
    view.dispatch({ selection: { anchor: at, head: at + 'nat'.length } })
    view.focus()
    await userEvent.keyboard('short')
    // THE WHOLE WORD'S, since each letter is an edit of its own and has diagnostics of its own.
    await until(() => messages().some((m) => m.includes('`short`')), 'the diagnostics of the whole word')
    expect(messages()).toEqual(['`short` is not supported in rxC: use `int` or `nat`'])
    expect(errors()).toEqual(['short'])
  })

  it('offers format for redextape alone, and asks for none when the editor is left', async () => {
    const onBlur = document.querySelector<HTMLInputElement>('#format-on-blur') as HTMLInputElement
    const set = (on: boolean): void => {
      onBlur.checked = on
      onBlur.dispatchEvent(new Event('change'))
    }
    const formatted = () => lsp.sent.filter((m) => m.method === 'formatting').map((m) => m.uri)
    set(true)
    try {
      for (const language of ['redextape_c', 'redextape_ml'] as const) {
        await pickExample('fact', language)
        expect(formatOffered(), language).toBe(false)
        blur()
        expect(formatted(), language).toEqual([])
      }
      await pickExample('fact')
      expect(formatOffered()).toBe(true)
      blur()
      expect(formatted(), 'the blur reaches the formatter where there is one').toEqual([SOURCE_URIS.redextape])
    } finally {
      set(false)
    }
  })
})

/**
 * **THE OUTLINE, HOVER AND F12 EACH NAME THE DOCUMENT THEY ASK ABOUT**, and one that named another language's would get
 * nothing back and say nothing, since the server has no such document open.
 */
describe('an rxC program’s', () => {
  /** Put the caret on the name in `fact(4)`, the call in `main`. */
  const onCall = (): number => {
    const at = text(view).indexOf('fact(4)')
    view.dispatch({ selection: { anchor: at } })
    view.focus()
    return at
  }

  beforeAll(() => pickExample('fact', 'redextape_c'))

  it('outline lists its names', async () => {
    const toggle = sourcePane().querySelector<HTMLButtonElement>('[data-panel="outline"] button[aria-expanded]')
    const rows = () => [...sourcePane().querySelectorAll('.outline-row')].map((r) => r.textContent)
    await userEvent.click(toggle as HTMLButtonElement)
    await until(() => rows().length > 0, 'the outline to fill')
    expect(rows()).toEqual(['fact', 'r', 'i', 'main'])
    await userEvent.click(toggle as HTMLButtonElement)
  })

  it('names say what they are at F2', async () => {
    onCall()
    await retryUntilTooltipOpens(view, () => userEvent.keyboard('{F2}'))
    expect(tooltipTextOf(view)).toContain('fact')
    await userEvent.keyboard('{ArrowRight}')
    await until(() => tooltipTextOf(view) === null, 'the tooltip to close')
  }, 30_000)

  it('call goes to its definition at F12', async () => {
    const call = onCall()
    await userEvent.keyboard('{F12}')
    await until(() => view.state.selection.main.from < call, 'the caret to leave the call')
    const { from, to } = view.state.selection.main
    expect({ at: from, name: text(view).slice(from, to) }).toEqual({ at: text(view).indexOf('fact'), name: 'fact' })
  })
})

/** **THE TEXT IS NO PROGRAM OF redextape'S AND ONE OF rxML'S**, so only a compile in the new language comes to 42. */
it('compiles the same text again when only its language changes', async () => {
  const program = 'let main = 40 + 2'
  await pickExample('sum-to')
  retype(view, program)
  await until(() => errors().length > 0, 'redextape’s diagnostics')
  location.hash = await linkBeforeFlags({
    program,
    language: 'redextape_ml',
    encoding: 'unary',
    workspace: serializeWorkspace(fourViewWorkspace()),
    positions: {},
  })
  await runsTo('42')
  expect(text(view)).toBe(program)
  expect(compiledAs(session.heard)).toBe('redextape_ml')
  await until(() => errors().length === 0, 'rxML’s diagnostics')
})
