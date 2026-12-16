import type { EditorView } from '@codemirror/view'
import { computeAccessibleName } from 'dom-accessibility-api'
import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { DEFAULT_ENCODING, EXAMPLES } from '../../src/examples'
import { example } from './examples-fixture'
import {
  chooseEncoding,
  encodingShown,
  enterWidth,
  examplesButton,
  noticeText,
  SHELL,
  segments,
  settled,
  stateIdle,
  undoButton,
  until,
  widthShown,
} from './harness'

/**
 * **`examples ▾`: THE MENU, A PICK AND ITS UNDO** — Plan 7 part 6a spec §4.2, §4.5 and §6. Driven by real pointer
 * clicks and by keys, because a synthetic `.click()` is not the gesture. The page opens on the program `setup.ts`
 * stores, `let x = 40; x + 2` under `unary`. ONE MOUNT FOR THE FILE, for the reason `app.test.ts` gives.
 */

const menu = () => document.querySelector<HTMLElement>('#examples-menu') as HTMLElement
const open = () => menu().matches(':popover-open')
const items = () => [...menu().querySelectorAll<HTMLButtonElement>('button.example')]
const item = (id: string) =>
  menu().querySelector<HTMLButtonElement>(`button[data-example="${id}"]`) as HTMLButtonElement
/** The TM leg's segment of the results strip. */
const tmSegment = () => segments()[2] ?? ''

let view: EditorView

beforeAll(async () => {
  await page.viewport(1280, 800)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(() => stateIdle() && segments().length > 0, 'the first compile')
})

describe('examples ▾', () => {
  it('sits after the views toggles, in the chrome of the header’s other buttons', () => {
    const group = document.querySelector<HTMLElement>('#views-shown') as HTMLElement
    expect(group.compareDocumentPosition(examplesButton()) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    expect(examplesButton().getBoundingClientRect().left).toBeGreaterThan(group.getBoundingClientRect().right)
    const workspace = document.querySelector<HTMLButtonElement>('#workspace') as HTMLButtonElement
    const [a, b] = [workspace, examplesButton()].map((el) => el.getBoundingClientRect())
    expect(b?.height).toBe(a?.height)
    const [x, y] = [workspace, examplesButton()].map((el) => getComputedStyle(el))
    for (const property of [
      'borderTopStyle',
      'borderTopWidth',
      'paddingLeft',
      'backgroundColor',
      'fontFamily',
    ] as const)
      expect(y?.[property], property).toBe(x?.[property])
  })

  it('opens on a click, with every example in the manifest’s order and the focus on the first', async () => {
    expect(computeAccessibleName(examplesButton())).toBe('examples')
    expect(examplesButton().getAttribute('aria-expanded')).toBe('false')
    await userEvent.click(examplesButton())
    expect(open()).toBe(true)
    expect(examplesButton().getAttribute('aria-expanded')).toBe('true')
    expect(items().map((b) => b.dataset.example)).toEqual(EXAMPLES.map((e) => e.id))
    expect(items().map((b) => b.querySelector('.example-description')?.textContent)).toEqual(
      EXAMPLES.map((e) => e.description),
    )
    // NAMED BY `aria-label`, SO THE NAME DOES NOT HANG ON THE TWO SPANS' `display` (spec §4.2).
    const names = EXAMPLES.map((e) => `${e.title} ${e.description}`)
    expect(items().map((b) => b.getAttribute('aria-label'))).toEqual(names)
    expect(items().map((b) => computeAccessibleName(b))).toEqual(names)
    expect(document.activeElement).toBe(items()[0])
  })

  it('draws each example as its title over a smaller, dimmer description', () => {
    const b = item('sum-to')
    const title = b.querySelector<HTMLElement>('.example-title') as HTMLElement
    const description = b.querySelector<HTMLElement>('.example-description') as HTMLElement
    expect(title.textContent).toBe('sum_to(5)')
    expect(description.getBoundingClientRect().top).toBeGreaterThanOrEqual(title.getBoundingClientRect().bottom - 0.5)
    expect(Number.parseFloat(getComputedStyle(description).fontSize)).toBeLessThan(
      Number.parseFloat(getComputedStyle(title).fontSize),
    )
    expect(getComputedStyle(description).color).not.toBe(getComputedStyle(title).color)
  })

  /**
   * **A PICK KEEPS THE ENCODING IN FORCE** (spec §4.5's note of 2026-11-30). The page opens under `unary`, the encoding
   * `setup.ts` stores its program under, which is not the default: a pick that set the default would fail this.
   */
  it('opens a picked example under the encoding in force, and says so with an undo', async () => {
    if (open()) menu().hidePopover()
    expect(encodingShown(), 'precondition: the page is on unary').toBe('unary')
    expect(DEFAULT_ENCODING, 'precondition: unary is not the default encoding').not.toBe('unary')

    await userEvent.click(examplesButton())
    await userEvent.click(item('fact'))
    expect(open()).toBe(false)
    expect(view.state.doc.toString()).toBe(example('fact').text)
    expect(encodingShown()).toBe('unary')
    expect(noticeText()).toBe('opened the example fact(4)')
    expect(undoButton()?.textContent).toBe('undo')
    await until(() => stateIdle() && (segments()[1] ?? '').startsWith('rxm 24'), 'the example’s compile')
  })

  it('puts back the text it replaced on undo, with the focus in the editor, and says so', async () => {
    // EVERY SENTENCE THE LIVE REGION CARRIES DURING THE UNDO, AND WHERE THE FOCUS WAS AS IT WAS WRITTEN. A mutation
    // observer runs after the whole undo, focus and all, so it cannot tell a sentence said before the focus moved
    // from one said after; the region's own `textContent` setter, wrapped for the click, is where it is written.
    const said: { readonly text: string; readonly focus: Element | null }[] = []
    const live = document.querySelector('#live') as HTMLElement
    const text = Object.getOwnPropertyDescriptor(Node.prototype, 'textContent') as PropertyDescriptor
    Object.defineProperty(live, 'textContent', {
      configurable: true,
      get: () => text.get?.call(live),
      set: (value: string) => {
        said.push({ text: value.trim(), focus: document.activeElement })
        text.set?.call(live, value)
      },
    })
    try {
      await userEvent.click(undoButton() as HTMLButtonElement)
    } finally {
      delete (live as { textContent?: unknown }).textContent
    }
    expect(view.state.doc.toString()).toBe('let x = 40; x + 2')
    expect(encodingShown()).toBe('unary')
    expect(document.activeElement).toBe(view.contentDOM)
    expect(said.map((s) => s.text)).toEqual(['put back the program'])
    expect(said[0]?.focus, 'said once the focus is in the editor').toBe(view.contentDOM)
    expect(noticeText()).toBe('put back the program')
    await until(() => stateIdle() && (segments()[0] ?? '').startsWith('λ 42'), 'the program’s compile')
  })

  /**
   * **A PICK'S UNDO GOES AT THE NEXT EDIT.** It puts back the whole document the pick replaced, so offered past an edit
   * it would throw that edit away with the example. Typed with real keys, as a user types.
   */
  it('withdraws its undo at the next edit, which the undo would throw away', async () => {
    await userEvent.click(examplesButton())
    await userEvent.click(item('is-even'))
    expect(undoButton()?.textContent).toBe('undo')
    view.dispatch({ selection: { anchor: view.state.doc.length } })
    view.focus()
    await userEvent.keyboard('// kept')
    expect(view.state.doc.toString()).toBe(`${example('is-even').text}// kept`)
    expect(undoButton()).toBeNull()
    expect(noticeText()).toBe('')
  })

  /**
   * **AND AT THE NEXT ENCODING CHOSEN IN A TM VIEW'S `⋯` MENU.** The undo puts back the encoding the program had as
   * well as the text, so offered past a choice of encoding it would take that choice back.
   */
  it('withdraws its undo when an encoding is chosen, which the undo would take back', async () => {
    expect(encodingShown(), 'precondition: the page is on unary').toBe('unary')
    await userEvent.click(examplesButton())
    await userEvent.click(item('map-fold'))
    expect(undoButton()?.textContent).toBe('undo')
    await chooseEncoding('binary')
    expect(encodingShown()).toBe('binary')
    expect(view.state.doc.toString()).toBe(example('map-fold').text)
    expect(undoButton()).toBeNull()
    expect(noticeText()).toBe('')
  })

  /**
   * **A PICK RESETS THE WIDTH TO AUTO, AND ITS UNDO PUTS BACK THE WIDTH IT REPLACED** (the TM width design, decision
   * 7): the manifest's outcomes and descriptions hold under auto, and under the encoding in force. `fact(4)` is 24,
   * which outgrows a 4-cell field and which auto fits at 8, so the TM's own line tells a pick that reset the width from
   * one that kept it. The width is chosen with the pointer on the TM view's header bar, as a user chooses it.
   */
  it('resets the width to auto, and its undo puts back the width it replaced', async () => {
    await chooseEncoding('binary')
    await settled(view, 'let x = 40; x + 2')
    await enterWidth('4')
    await until(stateIdle, 'the compile at width 4')
    expect(tmSegment(), 'precondition: the program runs at width 4').toMatch(/· width 4 \(pinned\)$/)

    await userEvent.click(examplesButton())
    await userEvent.click(item('fact'))
    expect(widthShown()).toBe('auto')
    expect(encodingShown(), 'a pick keeps binary as it keeps unary').toBe('binary')
    await until(() => stateIdle() && (segments()[1] ?? '').startsWith('rxm 24'), 'the example’s compile')
    expect(tmSegment()).toMatch(/^TM 24 · [\d,]+ transitions · width 8$/)

    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe('let x = 40; x + 2')
    expect(widthShown()).toBe('4')
    await until(() => stateIdle() && (segments()[0] ?? '').startsWith('λ 42'), 'the program’s compile')
    expect(tmSegment()).toMatch(/· width 4 \(pinned\)$/)
  })

  it('opens and picks by keys: Enter opens it, Tab moves on, Enter picks', async () => {
    examplesButton().focus()
    await userEvent.keyboard('{Enter}')
    expect(open()).toBe(true)
    expect(document.activeElement).toBe(items()[0])
    await userEvent.tab()
    expect(document.activeElement).toBe(items()[1])
    await userEvent.keyboard('{Enter}')
    expect(open()).toBe(false)
    expect(view.state.doc.toString()).toBe(example('closure').text)
    expect(noticeText()).toBe('opened the example a closure')
    expect(document.activeElement).toBe(examplesButton())
  })

  it('closes on Escape, with the focus back on its button', async () => {
    examplesButton().focus()
    await userEvent.keyboard('{Enter}')
    expect(open()).toBe(true)
    await userEvent.keyboard('{Escape}')
    expect(open()).toBe(false)
    expect(examplesButton().getAttribute('aria-expanded')).toBe('false')
    expect(document.activeElement).toBe(examplesButton())
  })

  it('opens the enum match example and runs it', async () => {
    await userEvent.click(examplesButton())
    expect(item('shapes'), 'the enum match example is in the menu').not.toBeNull()
    await userEvent.click(item('shapes'))
    expect(open()).toBe(false)
    expect(view.state.doc.toString()).toBe(example('shapes').text)
    await until(
      () => stateIdle() && (segments()[1] ?? '').startsWith(`rxm ${example('shapes').value}`),
      'the match result',
    )
  })

  /**
   * **AN UNDO LEFT TO RUN OUT GIVES THE FOCUS BACK TO `examples ▾`**, the control the pick was made from, and not to
   * `settings`, where the notice line leaves an action that names no control of its own (`NoticeAction`'s
   * `fallback`). The one long wait in this file, alone in its body for #99's reason: `NOTICE_MS` is a clock the app
   * started at the pick, which fake timers installed now could not reach.
   */
  it('gives the focus back to its button when the undo the focus is on runs out', async () => {
    await userEvent.click(examplesButton())
    await userEvent.click(item('arithmetic'))
    const undo = undoButton() as HTMLButtonElement
    expect(undo.textContent).toBe('undo')
    undo.focus()
    expect(document.activeElement, 'precondition: the focus is on the undo').toBe(undo)
    await until(() => undoButton() === null, 'the pick’s notice to run out')
    expect(document.activeElement).toBe(examplesButton())
  })

  /**
   * **WITH NO VIEW ON THE SOURCE, UNDO PUTS THE FOCUS ON `examples ▾`.** The undo's control is gone and an editor that
   * is not on the page takes no focus. A click puts the focus on the undo first, and the line's `fallback` and the
   * undo's own hand both put it on `examples ▾`; an undo activated where the focus is not on it, as assistive
   * technology can, is handed nothing by the line, and only the undo's own hand puts it there. Last in the file: the
   * source view stays closed.
   */
  it('puts the focus on its button after an undo, when no view shows the source', async () => {
    await userEvent.click(
      document.querySelector<HTMLButtonElement>('[data-leaf="source"] button.view-close') as Element,
    )
    await until(() => document.querySelector('[data-leaf="source"]') === null, 'the source view to close')
    const before = view.state.doc.toString()
    await userEvent.click(examplesButton())
    await userEvent.click(item('sum-to'))
    expect(view.state.doc.toString()).toBe(example('sum-to').text)
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe(before)
    expect(document.activeElement).toBe(examplesButton())

    // ACTIVATED WITHOUT THE FOCUS ON IT: a synthetic click, which moves no focus, stands for that activation here.
    await userEvent.click(examplesButton())
    await userEvent.click(item('sum-to'))
    ;(document.activeElement as HTMLElement | null)?.blur()
    expect(document.activeElement, 'precondition: the focus is on no control').toBe(document.body)
    undoButton()?.click()
    expect(view.state.doc.toString()).toBe(before)
    expect(document.activeElement).toBe(examplesButton())
  })
})
