import type { EditorView } from '@codemirror/view'
import { computeAccessibleName } from 'dom-accessibility-api'
import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { DEFAULT_ENCODING, EXAMPLE_GROUPS } from '../../src/examples'
import { LANGUAGE_IDS, type LanguageId } from '../../src/lsp-protocol'
import { example, exampleList, exampleItem as item } from './examples-fixture'
import {
  chooseEncoding,
  encodingShown,
  enterWidth,
  examplesButton,
  frames,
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
 * stores, `let x: Nat = 40; x + 2` under `unary`, which is redextape. ONE MOUNT FOR THE FILE, for the reason
 * `app.test.ts` gives.
 */

const menu = () => document.querySelector<HTMLElement>('#examples-menu') as HTMLElement
const open = () => menu().matches(':popover-open')
/** The items of `language`'s list. */
const items = (language: LanguageId = 'redextape') => [
  ...exampleList(language).querySelectorAll<HTMLButtonElement>('button.example'),
]
/** The menu's lists, in the order it holds them. */
const lists = () => [...menu().querySelectorAll<HTMLElement>('.example-list')]
/** The languages whose lists can be reached: not `inert`. */
const reachable = () => lists().flatMap((l) => (l.inert ? [] : [l.dataset.language]))
/** The choice of language at the menu's head. */
const choices = () => [...menu().querySelectorAll<HTMLButtonElement>('[role="radiogroup"] [role="radio"]')]
const choice = (language: LanguageId) => choices().find((b) => b.dataset.value === language) as HTMLButtonElement
/** The languages the choice says are chosen. */
const chosen = () => choices().flatMap((b) => (b.getAttribute('aria-checked') === 'true' ? [b.dataset.value] : []))
/** The TM leg's segment of the results strip. */
const tmSegment = () => segments()[2] ?? ''

/** How close text may come to an edge before it reads as clipped, as `edge-spacing.test.ts` holds it. */
const CLEAR_PX = 4

/** Each text run drawn in `el` within `CLEAR_PX` of the inside of its border, left or right, as `text · side · gap`. */
function textNearEdge(el: HTMLElement): string[] {
  const left = el.getBoundingClientRect().left + el.clientLeft
  const right = left + el.clientWidth
  const out: string[] = []
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
  for (let n = walker.nextNode(); n !== null; n = walker.nextNode()) {
    if (n.parentElement?.checkVisibility({ visibilityProperty: true }) !== true) continue
    const range = document.createRange()
    range.selectNodeContents(n)
    const rects = [...range.getClientRects()]
    const gaps = {
      left: Math.min(...rects.map((r) => r.left)) - left,
      right: right - Math.max(...rects.map((r) => r.right)),
    }
    for (const [side, gap] of Object.entries(gaps)) if (gap < CLEAR_PX) out.push(`${n.nodeValue} · ${side} · ${gap}`)
  }
  return out
}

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

  it('opens on a click, with every language’s examples in the manifest’s order', async () => {
    expect(computeAccessibleName(examplesButton())).toBe('examples')
    expect(examplesButton().getAttribute('aria-expanded')).toBe('false')
    await userEvent.click(examplesButton())
    expect(open()).toBe(true)
    expect(examplesButton().getAttribute('aria-expanded')).toBe('true')
    expect(lists().map((l) => l.dataset.language)).toEqual([...LANGUAGE_IDS])
    expect(lists().map((l) => l.getAttribute('aria-label'))).toEqual([
      'redextape examples',
      'rxC examples',
      'rxML examples',
    ])
    for (const { language, about, examples } of EXAMPLE_GROUPS) {
      expect(exampleList(language).querySelector('.example-about')?.textContent, language).toBe(about)
      expect(
        items(language).map((b) => b.dataset.example),
        language,
      ).toEqual(examples.map((e) => e.id))
      expect(
        items(language).map((b) => b.querySelector('.example-description')?.textContent),
        language,
      ).toEqual(examples.map((e) => e.description))
      // NAMED BY `aria-label`, SO THE NAME DOES NOT HANG ON THE TWO SPANS' `display` (spec §4.2).
      const names = examples.map((e) => `${e.title} ${e.description}`)
      expect(
        items(language).map((b) => b.getAttribute('aria-label')),
        language,
      ).toEqual(names)
      await userEvent.click(choice(language))
      expect(
        items(language).map((b) => computeAccessibleName(b)),
        language,
      ).toEqual(names)
      // SAID WITH THE GROUP, as no Tab stops on the line.
      expect(exampleList(language)).toHaveAccessibleDescription(about)
    }
    menu().hidePopover()
  })

  it('opens on the program’s language, with the focus on the choice of it', async () => {
    await userEvent.click(examplesButton())
    expect(computeAccessibleName(menu().querySelector('[role="radiogroup"]') as Element)).toBe('language')
    expect(choices().map((b) => computeAccessibleName(b))).toEqual(['redextape', 'rxC', 'rxML'])
    expect(chosen()).toEqual(['redextape'])
    expect(reachable()).toEqual(['redextape'])
    expect(document.activeElement).toBe(choice('redextape'))
  })

  /**
   * **THE LISTS NOT CHOSEN ARE OUT OF REACH AND OUT OF SIGHT**, though each is in the menu: walked with real Tabs,
   * since what `inert` and the choice's one Tab stop promise together is the order a keyboard meets.
   */
  it.each(EXAMPLE_GROUPS)(
    'shows the $language list alone, and Tab reaches no other',
    async ({ language, examples }) => {
      if (!open()) await userEvent.click(examplesButton())
      const program = view.state.doc.toString()
      await userEvent.click(choice(language))
      expect(open(), 'a choice of language leaves the menu open').toBe(true)
      expect(view.state.doc.toString(), 'and the program as it was').toBe(program)
      expect(chosen()).toEqual([language])
      expect(reachable()).toEqual([language])
      for (const list of lists()) {
        const drawn = list.dataset.language === language
        expect(list.checkVisibility({ visibilityProperty: true }), `${list.dataset.language} drawn`).toBe(drawn)
        if (!drawn) expect(list.getBoundingClientRect().height, `${list.dataset.language} takes no room`).toBe(0)
      }
      expect(document.activeElement).toBe(choice(language))
      const met: (string | undefined)[] = []
      for (let i = 0; i < examples.length; i += 1) {
        await userEvent.tab()
        const on = document.activeElement as HTMLElement
        met.push(`${on.closest<HTMLElement>('.example-list')?.dataset.language} ${on.dataset.example}`)
      }
      expect(met).toEqual(examples.map((e) => `${language} ${e.id}`))
      await userEvent.tab()
      expect(menu().contains(document.activeElement), 'one Tab more leaves the menu').toBe(false)
    },
  )

  it('changes the language by the arrow keys on the choice, round from the last to the first', async () => {
    if (open()) menu().hidePopover()
    examplesButton().focus()
    await userEvent.keyboard('{Enter}')
    const met: (string | undefined)[][] = []
    for (const key of ['{ArrowRight}', '{ArrowDown}', '{ArrowRight}', '{ArrowLeft}', '{ArrowUp}']) {
      await userEvent.keyboard(key)
      expect(document.activeElement, key).toBe(choice(chosen()[0] as LanguageId))
      expect(reachable(), key).toEqual(chosen())
      met.push(chosen())
    }
    expect(met).toEqual([['redextape_c'], ['redextape_ml'], ['redextape'], ['redextape_ml'], ['redextape_c']])
    // LEFT ON rxC AND CLOSED WITHOUT A PICK, so the next open says whether it goes by the program or by this choice.
    await userEvent.keyboard('{Escape}')
    await userEvent.keyboard('{Enter}')
    expect(chosen()).toEqual(['redextape'])
    expect(reachable()).toEqual(['redextape'])
    menu().hidePopover()
  })

  /**
   * **A LANGUAGE CHOSEN CHANGES THE MENU'S HEIGHT AND NOT ITS WIDTH**, so no choice moves under the pointer that made
   * it, and no text meets the menu's edge, or its own control's. By the glyphs' own boxes, since a block's box runs to
   * its container's edges whatever its text does. At a desktop's width, and at a phone's, where descriptions wrap.
   */
  it.each([
    [1280, 800],
    [360, 640],
  ])('keeps its width in every language, and its text off its edges, at %i × %i', async (width, height) => {
    if (open()) menu().hidePopover()
    await page.viewport(width, height)
    try {
      await userEvent.click(examplesButton())
      const placed: string[] = []
      for (const language of LANGUAGE_IDS) {
        await userEvent.click(choice(language))
        await frames()
        const at = menu().getBoundingClientRect()
        placed.push(`${at.left} to ${at.right}, ${choices().map((b) => b.getBoundingClientRect().left)}`)
        expect(menu().scrollWidth, `${language}: nothing runs past the menu’s sides`).toBe(menu().clientWidth)
        expect(textNearEdge(menu()), language).toEqual([])
        for (const control of [...choices(), ...items(language)]) expect(textNearEdge(control), language).toEqual([])
        const about = document.createRange()
        about.selectNodeContents(exampleList(language).querySelector('.example-about') as HTMLElement)
        if (width === 1280) expect(about.getClientRects(), `${language}’s line, on one row`).toHaveLength(1)
      }
      expect(placed, 'the menu’s sides, and where each choice starts').toEqual(LANGUAGE_IDS.map(() => placed[0]))
    } finally {
      menu().hidePopover()
      await page.viewport(1280, 800)
    }
  })

  it('draws each example as its title over a smaller, dimmer description', async () => {
    await userEvent.click(examplesButton())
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
    expect(view.state.doc.toString()).toBe('let x: Nat = 40; x + 2')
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
    await settled(view, 'let x: Nat = 40; x + 2')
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
    expect(view.state.doc.toString()).toBe('let x: Nat = 40; x + 2')
    expect(widthShown()).toBe('4')
    await until(() => stateIdle() && (segments()[0] ?? '').startsWith('λ 42'), 'the program’s compile')
    expect(tmSegment()).toMatch(/· width 4 \(pinned\)$/)
  })

  /**
   * **A PICK IN ANOTHER LANGUAGE NAMES IT**, and the menu opens next on the program's language, which is the pick's
   * until its undo puts back the program it replaced.
   */
  it.each([
    ['redextape_c', 'opened the rxC example fact(4)'],
    ['redextape_ml', 'opened the rxML example fact 4'],
  ] as const)('opens the %s example of a task, says its language, and opens on it next', async (language, said) => {
    const before = view.state.doc.toString()
    await userEvent.click(examplesButton())
    await userEvent.click(choice(language))
    await userEvent.click(item('fact', language))
    expect(open()).toBe(false)
    expect(view.state.doc.toString()).toBe(example('fact', language).text)
    expect(noticeText()).toBe(said)

    await userEvent.click(examplesButton())
    expect(chosen()).toEqual([language])
    expect(reachable()).toEqual([language])
    expect(document.activeElement, 'the focus on the language chosen, and not on the first').toBe(choice(language))
    menu().hidePopover()

    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe(before)
    await userEvent.click(examplesButton())
    expect(chosen()).toEqual(['redextape'])
    menu().hidePopover()
  })

  it('runs an rxC example as rxC', async () => {
    await userEvent.click(examplesButton())
    await userEvent.click(choice('redextape_c'))
    await userEvent.click(item('fact', 'redextape_c'))
    await until(() => stateIdle() && (segments()[1] ?? '').startsWith('rxm 24'), 'the example’s compile')
    await userEvent.click(undoButton() as HTMLButtonElement)
    await until(() => stateIdle() && (segments()[0] ?? '').startsWith('λ 42'), 'the program’s compile')
  })

  it('opens and picks by keys: Enter opens it, Tab moves on, Enter picks', async () => {
    examplesButton().focus()
    await userEvent.keyboard('{Enter}')
    expect(open()).toBe(true)
    expect(document.activeElement).toBe(choice('redextape'))
    await userEvent.tab()
    expect(document.activeElement).toBe(items()[0])
    await userEvent.tab()
    expect(document.activeElement).toBe(items()[1])
    await userEvent.keyboard('{Enter}')
    expect(open()).toBe(false)
    expect(view.state.doc.toString()).toBe(example('signed').text)
    expect(noticeText()).toBe('opened the example signed deltas')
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
