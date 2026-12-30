import { beforeEach, describe, expect, it } from 'vitest'
import type { AsmState } from '../../src/asm-view'
import { LambdaPane } from '../../src/lambda-pane'
import { LEG_NAME, LEGS } from '../../src/legs'
import type { PaneEvents } from '../../src/pane-chrome'
import { MENU_ORDER, type ViewKind } from '../../src/panes'
import { createSession, defaultLegKey, PaneSlot, type Session } from '../../src/sessions'
import type { ClifState, LambdaState, RxmState, TmState } from '../../src/types'
import { sourceViewHeader, viewHeader } from '../../src/view-header'
import { legState } from '../node/leg-fixture'
import { fakeClient, paint } from '../node/session-fixtures'
import { newPaneHost, rect, viewTitleOf } from './harness'

/**
 * A λ VIEW'S TITLE-SELECTOR, in a real DOM against the real `LambdaPane`, painted the way `draw.ts`'s `createDraw`
 * paints it: `slot.resolve(session)` followed by `slot.render(session, pane, leg)`, the two calls `paint` makes.
 *
 * Section citations here are the 5d-i design's unless they name another.
 */

/** A session whose λ leg has one recorded frame, printing `text`, and whose other legs have none. */
function lambdaSession(text: string): Session {
  const lambda = legState<LambdaState>(true, 1_000_000)
  lambda.hist.push({ text, spans: new Uint8Array(), cut: null, step: 0, redex_span: null, owner: 'None' }, 1)
  return createSession(fakeClient(), {
    legs: [
      [defaultLegKey('lambda'), lambda],
      [defaultLegKey('rxm'), legState<RxmState>(false, 1_000_000)],
      [defaultLegKey('tm'), legState<TmState>(false, 1_000_000)],
      [defaultLegKey('clif'), legState<ClifState>(false, 1_000_000)],
      [defaultLegKey('asm'), legState<AsmState>(false, 1_000_000)],
    ],
  })
}

/** The term the pane is showing, read the way a user reads it. */
const term = (pane: HTMLElement) => pane.querySelector('.term')?.textContent ?? ''

/** The title's menu. */
const menuOf = (pane: HTMLElement) => document.getElementById(viewTitleOf(pane)?.getAttribute('aria-controls') ?? '')

/** Every kind the view's title menu offers, as `[kind, text, current]` — opens and closes the menu to read it. */
function offered(pane: HTMLElement): [string, string, boolean][] {
  const title = viewTitleOf(pane)
  if (title === null) return []
  title.click()
  const items = [...(menuOf(pane)?.querySelectorAll<HTMLButtonElement>('button') ?? [])].map(
    (b): [string, string, boolean] => [b.dataset.binding ?? '', b.textContent ?? '', b.hasAttribute('aria-current')],
  )
  menuOf(pane)?.hidePopover()
  return items
}

/**
 * `PaneEvents`'s nine required members. `pick` is the only one any test here fires, and it does what
 * `pane-host.ts`'s `pick` does for a pick of the view's own kind: nothing. A pick of another kind rebuilds the view
 * in the layout tree, which these hand-built panes have none of; `pane-kind-switch.test.ts` drives that through the
 * mounted app.
 */
const events = (picks: ViewKind[]): PaneEvents => ({
  back: () => undefined,
  forward: () => undefined,
  toNewest: () => undefined,
  play: () => undefined,
  restart: () => undefined,
  extend: () => undefined,
  speed: () => 8,
  setSpeed: () => undefined,
  pick: (kind: ViewKind) => {
    picks.push(kind)
  },
})

describe('the title-selector', () => {
  beforeEach(() => {
    document.body.replaceChildren()
  })

  /**
   * NAMED BY TEXT, NOT BY COLOUR OR POSITION: each kind is told apart by its name, which is also what a screen reader
   * gets.
   */
  it('names its kind and offers every kind, its own marked current', () => {
    const session = lambdaSession('a')
    const el = newPaneHost()
    const slot = new PaneSlot('lambda')
    const pane = new LambdaPane(el, events([]))
    paint(session, slot, pane)

    expect(el.querySelector('h2')?.textContent).toBe('λ')
    expect(viewTitleOf(el)?.dataset.binding).toBe('lambda')
    expect(offered(el)).toEqual(MENU_ORDER.map((k) => [k, LEG_NAME[k], k === 'lambda']))
    // A DISCLOSURE, NOT A MENU BUTTON: it names the popover it opens and claims no menu, whose arrow keys it has not.
    expect(viewTitleOf(el)?.hasAttribute('aria-haspopup')).toBe(false)
    expect(viewTitleOf(el)?.getAttribute('aria-controls')).toMatch(/^view-title-menu-/)
  })

  /**
   * **A PICK OF THE VIEW'S OWN KIND CLOSES THE MENU AND CHANGES NOTHING, AND THE TITLE KEEPS THE FOCUS** — Plan 7
   * part 2 spec §11, "focus never falls to `<body>`", and umbrella §4 rule 5. Nothing calls `focusPane` for this pick,
   * so the popover handing the focus back to the title that opened it is the whole of the guarantee.
   */
  it('keeps the view and the focus on its title when its own kind is picked', () => {
    const session = lambdaSession('from the program')
    const el = newPaneHost()
    const slot = new PaneSlot('lambda')
    const picks: ViewKind[] = []
    const pane = new LambdaPane(el, events(picks))
    paint(session, slot, pane)

    const title = viewTitleOf(el)
    title?.focus()
    title?.click()
    menuOf(el)?.querySelector<HTMLButtonElement>('button[data-binding="lambda"]')?.click()

    expect(picks).toEqual(['lambda'])
    expect(menuOf(el)?.matches(':popover-open')).toBe(false)
    expect(document.activeElement).toBe(title)
    expect(term(el)).toBe('from the program')
  })

  // THE HEADER IS BUILT ONCE, WITH THE VIEW, AND A RENDER NEVER TOUCHES IT. `draw()` renders every view on every
  // recorded frame during playback, and a heading rebuilt there would take the open menu out of the DOM under a user
  // in the middle of choosing; this case guards that. Asserted on the open menu and by identity, which is the only
  // thing that tells "left alone" from "replaced with an equal one".
  it('does not rebuild when nothing changed, so an open menu survives a frame', () => {
    const session = lambdaSession('a')
    const el = newPaneHost()
    const slot = new PaneSlot('lambda')
    const pane = new LambdaPane(el, events([]))

    paint(session, slot, pane)
    viewTitleOf(el)?.click()
    const first = menuOf(el)?.querySelector('button')
    paint(session, slot, pane)
    paint(session, slot, pane)
    expect(menuOf(el)?.matches(':popover-open')).toBe(true)
    expect(menuOf(el)?.querySelectorAll('button').length).toBe(LEGS.length)
    expect(menuOf(el)?.querySelector('button')).toBe(first)
    menuOf(el)?.hidePopover()
  })
})

/**
 * **EVERY TITLE IN A VIEW NARROWER THAN IT**, each header built alone on a body the case clears, as the cases above
 * build their views. A view of the app is never that narrow, since a title is only its kind's name, so the case
 * sets the view's width itself: half the title's text short of what the title needs on one line.
 */
describe('a view narrower than its title', () => {
  beforeEach(() => {
    document.body.replaceChildren()
  })

  /** The width of `text`'s own words, which a `Range` measures whatever its box clips. */
  const textWidth = (text: Element): number => {
    const range = document.createRange()
    range.selectNodeContents(text)
    return range.getBoundingClientRect().width
  }

  const headers = (): [string, HTMLElement][] => [
    ...LEGS.map((k): [string, HTMLElement] => [k, viewHeader(k, () => undefined).el]),
    ['source', sourceViewHeader().el],
  ]

  it('cuts the title with an ellipsis on one line, inside the view', async () => {
    await document.fonts.ready
    for (const [name, header] of headers()) {
      const view = newPaneHost()
      view.style.cssText = 'position: fixed; inset: 0 auto auto 0; width: 40rem'
      view.append(header)
      const title = header.querySelector<HTMLElement>('.view-title')
      const text = header.querySelector<HTMLElement>('.view-title-text, span.view-title')
      if (title === null || text === null) throw new Error(`${name}'s header has no title`)
      const s = getComputedStyle(header)
      const padding = Number.parseFloat(s.paddingInlineStart) + Number.parseFloat(s.paddingInlineEnd)
      // HALF THE TEXT SHORT, read while the view still has room for the whole title.
      view.style.width = `${padding + rect(title).width - textWidth(text) / 2}px`

      expect(rect(text).height, `${name}: the title is one line`).toBeLessThan(
        2 * Number.parseFloat(getComputedStyle(text).fontSize),
      )
      expect(text.scrollWidth, `${name}: the title is cut`).toBeGreaterThan(text.clientWidth)
      expect(getComputedStyle(text).textOverflow, `${name}: the cut ends in an ellipsis`).toBe('ellipsis')
      // THE CUT NAME WHOLE IN A TOOLTIP, for the pointer user; source's heading is a label, not a title button.
      if (name !== 'source') expect(text.title, `${name}: the cut title's tooltip`).toBe(text.textContent)
      expect(rect(title).right, `${name}: the title stays inside its view`).toBeLessThanOrEqual(rect(view).right + 0.5)
      view.remove()
    }
  })
})
