import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { LINE_HEIGHT } from '../../src/lambda-body'
import { LambdaPane } from '../../src/lambda-pane'
import type { LambdaState } from '../../src/types'
import { lambdaFrame } from '../node/session-fixtures'
import { wireOf } from '../node/tree-fixture'
import { chromiumOnly } from './engine'
import { controlState, fixtureHost, frames, inertEvents, scrolled, until } from './harness'
import { inWindow } from './window-size'

/**
 * The λ view's permanent `follow` toggle (Plan 7 part 4 spec §5.3). The pane is built directly, as
 * `lambda-display`'s are — nothing here needs `main()`.
 */
const host = (): HTMLElement => fixtureHost('lambda-follow-fixture')

const frame = lambdaFrame('λx. x')
const CONTROLS = controlState(false, '0')

/** `f a0 … a399`, then a redex last: a spine of one argument per line, far taller than the view. */
const TALL = `f ${Array.from({ length: 400 }, (_, i) => `a${i}`).join(' ')} ((\\y. y) z)`
/** `f`, a redex first, then `a0 … a399`: same spine shape, with its next redex near the top. */
const HEAD_REDEX = `f ((\\y. y) z) ${Array.from({ length: 400 }, (_, i) => `a${i}`).join(' ')}`

const followButton = (el: HTMLElement) => el.querySelector<HTMLButtonElement>('.term-reattach')

const expectFollowing = (follow: HTMLButtonElement, because?: string) => {
  expect(follow.hidden, because).toBe(false)
  expect(follow.disabled, because).toBe(false)
  expect(follow.getAttribute('aria-pressed'), because).toBe('true')
}

const expectDetached = (follow: HTMLButtonElement, because?: string) => {
  expect(follow.hidden, because).toBe(false)
  expect(follow.disabled, because).toBe(false)
  expect(follow.getAttribute('aria-pressed'), because).toBe('false')
}

afterEach(() => {
  for (const el of document.querySelectorAll('.lambda-follow-fixture')) el.remove()
})

describe('a λ view’s follow toggle', () => {
  /**
   * The permanent `follow` toggle stays visible in the header: `aria-pressed="true"` while following,
   * `aria-pressed="false"` once a user scroll detaches it, and clicking re-attaches while keeping focus
   * on the toggle.
   */
  it('is permanently visible, detaches on user scroll, and re-attaches while keeping focus', async () => {
    const el = host()
    const pane = new LambdaPane(el, inertEvents())
    pane.render(frame, CONTROLS)
    pane.renderTree({ kind: 'tree', tree: wireOf(TALL) })
    await frames()
    const term = el.querySelector('.term') as HTMLElement
    const follow = followButton(el) as HTMLButtonElement
    expect(follow, 'the action is built').not.toBeNull()
    expect(follow.textContent).toBe('follow')
    expect(follow.title).toBe('follow redex')
    expectFollowing(follow, 'while following')
    const followed = term.scrollTop
    expect(followed).toBeGreaterThan(0)

    term.scrollTop = 0
    await frames()
    expectDetached(follow, 'once the user scrolled away')
    expect(follow.title).toBe('follow redex')
    expect(follow.closest('.view-header'), 'a header action').not.toBeNull()

    follow.focus()
    follow.click()
    expect(term.scrollTop).toBe(followed)
    expect(el.querySelector('.term .term-mark.is-next-redex')).not.toBeNull()
    expectFollowing(follow, 'following again')
    expect(document.activeElement).toBe(follow)
  })

  it('unfollows when active follow is clicked, holds position across steps, and re-attaches when clicked again', async () => {
    const el = host()
    const pane = new LambdaPane(el, inertEvents())
    pane.render(frame, CONTROLS)
    pane.renderTree({ kind: 'tree', tree: wireOf(HEAD_REDEX, { step: 0 }) })
    await frames()
    const term = el.querySelector('.term') as HTMLElement
    const follow = followButton(el) as HTMLButtonElement
    expect(term.scrollHeight).toBeGreaterThan(term.clientHeight)
    expect(term.scrollTop).toBe(0)
    expect(el.querySelector('.term .term-mark.is-next-redex')).not.toBeNull()
    expectFollowing(follow)
    expect(follow.title).toBe('follow redex')

    await userEvent.click(follow)
    expectDetached(follow, 'clicked while active')
    expect(follow.title).toBe('follow redex')
    expect(document.activeElement).toBe(follow)

    pane.renderTree({ kind: 'tree', tree: wireOf(TALL, { step: 1 }) })
    await frames()
    expect(term.scrollTop, 'holds position on next step while unfollowed').toBe(0)
    expect(el.querySelector('.term .term-mark.is-next-redex')).toBeNull()
    expectDetached(follow)

    await userEvent.click(follow)
    expectFollowing(follow, 'clicked again to re-attach')
    expect(term.scrollTop).toBeGreaterThan(0)
    expect(el.querySelector('.term .term-mark.is-next-redex')).not.toBeNull()
    expect(document.activeElement).toBe(follow)
  })

  /**
   * NO TREE, NOTHING TO FOLLOW. A user who scrolls a long flat text detaches the view by design, so the next
   * tree is not pulled away from where they are; while flat text shows, the toggle stays visible but disabled.
   */
  it('is disabled with a reason while the view shows flat text', async () => {
    const el = host()
    const pane = new LambdaPane(el, inertEvents())
    const long: LambdaState = { ...frame, text: `λx. ${'x '.repeat(6000)}` }
    pane.render(long, CONTROLS)
    pane.renderTree({ kind: 'none' })
    const term = el.querySelector('.term') as HTMLElement
    const follow = followButton(el) as HTMLButtonElement
    expect(follow.hidden, 'visible over flat text').toBe(false)
    expect(follow.disabled, 'disabled over flat text').toBe(true)
    expect(follow.getAttribute('aria-pressed')).toBe('false')
    expect(follow.title).toBe('follow applies to the tree view')
    expect(term.scrollHeight, 'the flat text scrolls').toBeGreaterThan(term.clientHeight)
    term.scrollTop = 200
    await frames()
    expect(follow.disabled, 'detached, over flat text').toBe(true)
    expect(follow.getAttribute('aria-pressed')).toBe('false')
    expect(follow.title).toBe('follow applies to the tree view')
    pane.renderTree({ kind: 'tree', tree: wireOf(TALL) })
    expectDetached(follow, 'detached, over a tree')
    expect(follow.title).toBe('follow redex')
    pane.renderTree({ kind: 'none' })
    expect(follow.disabled, 'over flat text again').toBe(true)
    expect(follow.getAttribute('aria-pressed')).toBe('false')
    expect(follow.title).toBe('follow applies to the tree view')
  })

  /** The umbrella's header order: a view's own actions, then `⋯`, then `✕` — however often those two come and go. */
  it('sits before ⋯ and ✕ in the header', () => {
    const el = host()
    const pane = new LambdaPane(el, { ...inertEvents(), close: vi.fn(), splitRow: vi.fn(), splitColumn: vi.fn() })
    const choices = { options: [], sourceAvailable: false, current: null }
    const order = () =>
      [...(el.querySelector('.view-actions')?.children ?? [])]
        .map((c) => (c.classList.contains('term-reattach') ? 'follow' : c.className))
        .filter((c) => c !== 'view-menu')
    pane.setLayoutControls(true, true, choices)
    expect(order()).toEqual(['follow', 'view-more', 'view-close'])
    pane.setLayoutControls(false, false, choices)
    pane.setLayoutControls(true, true, choices)
    expect(order(), 'after ⋯ and ✕ came back').toEqual(['follow', 'view-more', 'view-close'])
  })
})

/**
 * **THE BODY'S HEIGHT CHANGES WITH NO FRAME AND NO SCROLL TO REDRAW IT.** `.term` is capped at `60vh` on a host
 * without `data-kind="lambda"`, as this file's are, so a window that grows grows the body with it, and nothing the
 * view draws runs for that. A body following a redex near the term's end then has its scroll clamped, and the browser
 * reports the clamp as a `scroll`; a body following one in the middle has a band below its drawn rows. And a body
 * taken off the page — Stage shows one view at a time — can be sent the `scroll` of its last draw's write after it
 * has gone, where its `scrollTop` reads 0.
 *
 * REAL GESTURES WHERE THERE IS ONE: the view is taken off the page and put back as Stage does, with its host, and
 * each `scroll` a case is about is awaited, not counted in frames.
 *
 * **TWO RESIZES, BECAUSE THEY REACH THE BODY IN OPPOSITE ORDERS.** `page.viewport` sets the size of the iframe the
 * test runs in, from vitest's page around it; there, in every kept run, the body's resize observer was told of the
 * new height before the clamp's `scroll`. A resize of the WINDOW, as Playwright's `setViewportSize` makes one,
 * delivered the clamp's `scroll` first, before the observer could record it; that is `inWindow`'s case.
 */
describe('a λ view whose box changes size under it', () => {
  /** `f a0 … a199`, the redex, then `a200 … a399`: the redex in the middle of a term far taller than the view. */
  const args = (from: number) => Array.from({ length: 200 }, (_, i) => `a${from + i}`).join(' ')
  const MIDDLE = `f ${args(0)} ((\\y. y) z) ${args(200)}`

  function mount(term: string): { body: HTMLElement; follow: HTMLButtonElement } {
    const el = host()
    const pane = new LambdaPane(el, inertEvents())
    pane.render(frame, CONTROLS)
    pane.renderTree({ kind: 'tree', tree: wireOf(term) })
    const body = el.querySelector('.term') as HTMLElement
    const follow = followButton(el) as HTMLButtonElement
    return { body, follow }
  }
  /** Whether the redex's run, one row here, lies wholly inside the body's box, as it is drawn. */
  const redexShown = (body: HTMLElement) => {
    const redex = body.querySelector('.term-mark.is-next-redex')
    if (redex === null) return false
    const a = redex.getBoundingClientRect()
    const b = body.getBoundingClientRect()
    return a.height > 0 && a.top >= b.top && a.bottom <= b.bottom
  }

  beforeEach(async () => {
    await page.viewport(1280, 600)
  })

  // A SCROLL LANDS ON A PIXEL OF THE SCREEN, which at these scales is not on a line's edge.
  it.for([0.9375, 1.0625])(
    'moves its active line past each edge of the box at a page scale of %d',
    async (scale, ctx) => {
      chromiumOnly(ctx, 'the page’s scale is CDP’s Emulation.setDeviceMetricsOverride, which only Chromium has')
      await inWindow({ height: 600, scale }, async () => {
        const { body } = mount(TALL)
        await frames()
        const press = async (key: string) => {
          body.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
          await frames()
          return body.getAttribute('aria-activedescendant')
        }
        const lines = Math.ceil(body.clientHeight / LINE_HEIGHT) + 10
        const down = [await press('Home')]
        for (let i = 0; i < lines; i += 1) down.push(await press('ArrowDown'))
        expect(new Set(down).size, 'a new line at every press').toBe(lines + 1)
        const up = [down.at(-1)]
        for (let i = 0; i < lines; i += 1) up.push(await press('ArrowUp'))
        expect(up, 'and back over the same').toEqual(down.toReversed())
      })
    },
  )

  it('stays following when the WINDOW grows and its clamp is reported before its resize', async (ctx) => {
    chromiumOnly(
      ctx,
      'it resizes the top-level window through CDP’s Emulation.setDeviceMetricsOverride, which only Chromium has',
    )
    await inWindow({ height: 600 }, async (set) => {
      const { body, follow } = mount(TALL)
      await frames()
      // Following, and at the end: the redex is the term's last line, so the scroll is as far down as it goes.
      expectFollowing(follow)
      expect(body.scrollTop + body.clientHeight).toBe(body.scrollHeight)
      const before = { top: body.scrollTop, height: body.clientHeight }
      // THE ORDER THIS CASE IS ABOUT, OBSERVED RATHER THAN ASSUMED: the clamp's `scroll`, then the resize report.
      const order: string[] = []
      body.addEventListener('scroll', () => order.push('scroll'), { once: true })
      const reported = new Promise<void>((r) => {
        const o = new ResizeObserver(() => {
          if (body.clientHeight === before.height) return
          order.push('resize')
          o.disconnect()
          r()
        })
        o.observe(body)
      })
      await set({ height: 1000 })
      await reported
      await frames()
      expect(body.clientHeight, 'the body grew with the window').toBeGreaterThan(before.height)
      expect(body.scrollTop, 'and its scroll was clamped').toBeLessThan(before.top)
      expect(order, 'the clamp reported before the resize').toEqual(['scroll', 'resize'])
      expectFollowing(follow, 'the clamp was not the user scrolling')
      expect(redexShown(body)).toBe(true)
    })
  })

  it('stays following when the window grows and the browser clamps its scroll', async () => {
    const { body, follow } = mount(TALL)
    await frames()
    // Following, and at the end: the redex is the term's last line, so the scroll is as far down as it goes.
    expectFollowing(follow)
    expect(body.scrollTop + body.clientHeight).toBe(body.scrollHeight)
    const before = { top: body.scrollTop, height: body.clientHeight }
    const clamp = scrolled(body)
    await page.viewport(1280, 900)
    await until(() => body.clientHeight > before.height, 'the body to grow with the window')
    // THE PRECONDITION: the scroll was clamped, so the browser has a `scroll` of its own to report.
    expect(body.scrollTop).toBeLessThan(before.top)
    await clamp
    await frames()
    expectFollowing(follow, 'the clamp was not the user scrolling')
    expect(redexShown(body)).toBe(true)
  })

  /**
   * **A SCROLL OF FLAT TEXT IS THE USER'S, WHATEVER HEIGHT THE LAST TREE HAD.** The scroll handler reads a box whose
   * height changed since it was laid out as a clamp, so flat text records its own height: the browser lays it out,
   * not `#paint`. Here a tree shorter than the body's cap gives way to flat text as tall as the cap, and then the
   * window grows under the flat text; after each, a scroll of the user's takes control, as it does of a tree.
   */
  describe('flat text', () => {
    /** `f argument0 … argument11`, then a redex: a line per argument, shorter than the body's cap. */
    const SHORT = `f ${Array.from({ length: 12 }, (_, i) => `argument${i}`).join(' ')} ((\\y. y) z)`
    const LONG: LambdaState = { ...frame, text: `λx. ${'x '.repeat(6000)}` }

    function flatAfter(term: string): { pane: LambdaPane; body: HTMLElement; follow: HTMLButtonElement } {
      const el = host()
      const pane = new LambdaPane(el, inertEvents())
      pane.render(LONG, CONTROLS)
      pane.renderTree({ kind: 'tree', tree: wireOf(TALL) })
      if (term !== TALL) pane.renderTree({ kind: 'tree', tree: wireOf(term) })
      const body = el.querySelector('.term') as HTMLElement
      const follow = followButton(el) as HTMLButtonElement
      return { pane, body, follow }
    }

    it('takes a scroll of flat text taller than the tree before it as the user’s', async () => {
      const { pane, body, follow } = flatAfter(SHORT)
      await frames()
      const tree = body.clientHeight
      pane.renderTree({ kind: 'none' })
      await frames()
      expect(body.clientHeight, 'the flat text is taller than the tree was').toBeGreaterThan(tree)
      body.scrollTop = 200
      await frames()
      pane.renderTree({ kind: 'tree', tree: wireOf(TALL) })
      expectDetached(follow, 'the scroll took control')
    })

    it('takes a scroll of flat text as the user’s after the window grows it', async () => {
      const { pane, body, follow } = flatAfter(TALL)
      await frames()
      pane.renderTree({ kind: 'none' })
      await frames()
      const before = body.clientHeight
      await page.viewport(1280, 900)
      await until(() => body.clientHeight > before, 'the flat text to grow with the window')
      await frames()
      body.scrollTop = 200
      await frames()
      pane.renderTree({ kind: 'tree', tree: wireOf(TALL) })
      expectDetached(follow, 'the scroll took control')
    })
  })

  it('draws the rows the grown box shows, and keeps the redex centred', async () => {
    const { body, follow } = mount(MIDDLE)
    await frames()
    expectFollowing(follow)
    const before = body.clientHeight
    await page.viewport(1280, 900)
    await until(() => body.clientHeight > before, 'the body to grow with the window')
    await frames()
    const box = body.getBoundingClientRect()
    const lines = [...body.querySelectorAll<HTMLElement>('.term-line')].map((l) => l.getBoundingClientRect())
    // NO BAND WITHOUT ROWS: the drawn lines reach both edges of the box as it now is.
    expect(Math.min(...lines.map((l) => l.top))).toBeLessThanOrEqual(box.top)
    expect(Math.max(...lines.map((l) => l.bottom))).toBeGreaterThanOrEqual(box.bottom)
    const redex = (body.querySelector('.term-mark.is-next-redex') as HTMLElement).getBoundingClientRect()
    expect(Math.abs((redex.top + redex.bottom) / 2 - (box.top + box.bottom) / 2)).toBeLessThanOrEqual(LINE_HEIGHT)
    expectFollowing(follow)
  })

  it('comes back following, on its redex, when it is taken off the page before its scroll is reported', async () => {
    const el = host()
    const pane = new LambdaPane(el, inertEvents())
    pane.render(frame, CONTROLS)
    await frames()
    const body = el.querySelector('.term') as HTMLElement
    const follow = followButton(el) as HTMLButtonElement
    // The draw scrolls to the redex, and in the same task the view leaves the page, as a Stage tab chosen between two
    // frames of a run takes it: the draw's `scroll` is reported to a box that is no longer there.
    const echo = scrolled(body)
    pane.renderTree({ kind: 'tree', tree: wireOf(TALL) })
    expect(body.scrollTop).toBeGreaterThan(0)
    el.remove()
    await echo
    document.body.append(el)
    await frames()
    expectFollowing(follow, 'the echo was not the user scrolling')
    expect(redexShown(body)).toBe(true)
  })
})
