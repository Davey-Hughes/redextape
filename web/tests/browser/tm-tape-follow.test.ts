import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { TM_RADIUS } from '../../src/protocol'
import type { TmProgram, TmState } from '../../src/types'
import { chromiumOnly } from './engine'
import { controlState, frames } from './harness'
import { mountTmFixture } from './tm-fixture'

/**
 * **A TM VIEW'S TAPE ROWS FOLLOW THEIR HEADS** (the user's choice): a row with a head keeps it at its middle, as the
 * rule table and the state diagram keep the current state in view, until the user scrolls a row by hand; that stops
 * every row following, and the *follow the tapes* check in the view's `⋯` menu starts them again. Following is on
 * for a new program, as the table's is (`tape-follow.ts`).
 *
 * In a TM view 300 px wide, built by hand, two tapes overflow their rows: WORK, whose window is the same 81 cells at
 * every step with its head one cell further along it at each, so following moves its row; and STACK, whose head is a
 * whole `TM_RADIUS` from its tape's start, so its window moves under the head, which stands at the same index of it.
 */

/** The class of the views built by hand, which each case removes. */
const FIXTURE = 'tm-tape-follow-fixture'
const NAMES = ['REG', 'WORK', 'STACK', 'HEAP', 'BOX']
const [WORK, STACK] = [1, 2]
/** A tape longer than any window of it this file draws. */
const TAPE = '#0110#1011#0001#1110#0111'.repeat(5)
/** WORK's head's index in its window at step 0. */
const WORK_HEAD = 30
/** A machine of one accept state on five tapes, for frames built by hand. */
const MACHINE: TmProgram = {
  states: [{ name: 'done', accept: true, rules: [], instr: null }],
  alphabet: ['_', '#', '0', '1', '@'],
  tapes: 5,
  width: 4,
  start: 0,
  listing: [],
  labels: [],
  symbolic: null,
}

/** The frame at `step`: WORK's head at cell `WORK_HEAD + step` of 81, STACK's `TM_RADIUS + step`, every other blank. */
const frameAt = (step: number): TmState => ({
  state: 0,
  step,
  heads: NAMES.map((_, i) => (i === WORK ? WORK_HEAD + step : i === STACK ? TM_RADIUS + step : 0)),
  window_start: NAMES.map((_, i) => (i === STACK ? step : 0)),
  window: NAMES.map((_, i) =>
    i === WORK ? TAPE.slice(0, 2 * TM_RADIUS + 1) : i === STACK ? TAPE.slice(step, step + 2 * TM_RADIUS + 1) : '_',
  ),
  source_node: null,
  rule: null,
  result: null,
})

const mount = () => {
  const fixture = mountTmFixture(MACHINE, NAMES, { width: 300, height: 400 })
  fixture.host.classList.add(FIXTURE)
  return fixture
}
const rows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.tapes > .tape')]
const cellsOf = (host: HTMLElement, tape: number) =>
  (rows(host)[tape] as HTMLElement).querySelector<HTMLElement>(':scope > .cells') as HTMLElement
const itemOf = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('.tapes-follow') as HTMLButtonElement
const menuOf = (host: HTMLElement) => itemOf(host).closest('.view-menu') as HTMLElement
const following = (host: HTMLElement) => itemOf(host).getAttribute('aria-checked') === 'true'
/** Open the view's `⋯` as the user does, where it is not open already. */
const openMenu = async (host: HTMLElement): Promise<void> => {
  if (!menuOf(host).matches(':popover-open')) await userEvent.click(host.querySelector('.view-more') as HTMLElement)
}
/** Tick or untick *follow the tapes* as the user does: `⋯` opened, then the check clicked. */
const check = async (host: HTMLElement): Promise<void> => {
  await openMenu(host)
  await userEvent.click(itemOf(host))
}
const stepText = (step: number) => controlState(step > 0, `step ${step} of 9`)

/** How far `tape`'s head's middle stands from the middle of its row's box, in px: 0 for a head centred. */
const offCentre = (host: HTMLElement, tape: number): number => {
  const box = cellsOf(host, tape)
  const head = box.querySelector('.cell.head') as HTMLElement
  const cell = head.getBoundingClientRect()
  return cell.left + cell.width / 2 - (box.getBoundingClientRect().left + box.clientLeft + box.clientWidth / 2)
}

/** `step`'s frame drawn, and the frames after it, where the scroll events of the draw's writes are heard. */
const drawn = async (pane: ReturnType<typeof mount>['pane'], step: number): Promise<void> => {
  pane.render(frameAt(step), stepText(step))
  await frames()
}

/**
 * Scroll `box` sideways to `left` as the user does, with no word to the view first, and wait for its `scroll` event,
 * which the view hears before this file's listener, added after its own.
 */
const byHand = async (box: HTMLElement, left: number): Promise<void> => {
  const heard = new Promise<void>((done) => box.addEventListener('scroll', () => done(), { once: true }))
  box.scrollLeft = left
  await heard
  await frames()
}

/** WORK and STACK each overflowing its row, and each head centred in it: what every case after the first starts on. */
const centred = (host: HTMLElement, when: string): void => {
  for (const tape of [WORK, STACK]) {
    const box = cellsOf(host, tape)
    expect(box.scrollWidth - box.clientWidth, `${NAMES[tape]}’s row overflows, ${when}`).toBeGreaterThan(100)
    const off = Math.abs(offCentre(host, tape))
    expect(off, `${NAMES[tape]}’s head off its row’s middle, ${when}`).toBeLessThanOrEqual(1)
  }
}

beforeAll(async () => {
  await page.viewport(1000, 700)
})

afterEach(() => {
  for (const el of document.querySelectorAll(`.${FIXTURE}`)) el.remove()
})

describe('a TM view’s tape rows, following their heads', () => {
  it('follow from the first frame, each head centred, with the check on in the view’s ⋯ menu', async () => {
    const { host, pane } = mount()
    await drawn(pane, 0)
    centred(host, 'at the first frame')
    const item = itemOf(host)
    expect(
      {
        menu: item.parentElement?.matches('.view-menu > .view-menu-main'),
        bar: host.querySelector('.view-header .view-actions > .follow-toggle'),
        role: item.getAttribute('role'),
        checked: item.getAttribute('aria-checked'),
        name: item.getAttribute('aria-label'),
        disabled: item.disabled,
      },
      'the tapes’ check',
    ).toEqual({ menu: true, bar: null, role: 'checkbox', checked: 'true', name: 'follow the tapes', disabled: false })
  })

  /**
   * **THE ECHO OF A ROW'S OWN SCROLL IS NOT THE USER'S**: each step's centring is a write whose `scroll` event comes a
   * frame later, and read as the user's it would stop the rows following at the first step.
   */
  it('keep following from step to step, WORK’s row moving with its head', async () => {
    const { host, pane } = mount()
    await drawn(pane, 0)
    const start = cellsOf(host, WORK).scrollLeft
    await drawn(pane, 1)
    await drawn(pane, 2)
    centred(host, 'at step 2')
    expect(cellsOf(host, WORK).scrollLeft, 'WORK’s row moved on with its head').toBeGreaterThan(start)
    expect(following(host), 'still following at step 2').toBe(true)
  })

  it('stop following, every row, when one is scrolled by hand, and stay put at the next step', async () => {
    const { host, pane } = mount()
    await drawn(pane, 0)
    centred(host, 'precondition')
    const stack = cellsOf(host, STACK)
    await byHand(stack, stack.scrollLeft - 40)
    expect(following(host), 'following, once STACK’s row was scrolled by hand').toBe(false)
    const before = [WORK, STACK].map((tape) => cellsOf(host, tape).scrollLeft)
    await drawn(pane, 1)
    expect(
      [WORK, STACK].map((tape) => cellsOf(host, tape).scrollLeft),
      'WORK’s and STACK’s rows at the next step',
    ).toEqual(before)
    expect(Math.abs(offCentre(host, WORK)), 'WORK’s head left behind its row’s middle').toBeGreaterThan(5)
  })

  /**
   * **A ROW RESIZED WITH NO STEP DRAWN IS STILL THE USER'S TO SCROLL.** A row's scroll is told apart from its own
   * writes by a width recorded with it; a resize the row's resize observer heard but no draw followed must still be
   * recorded, or the user's next scroll reads as a resize's clamp and following stays on. WORK's head two cells from
   * its row's start is centred as far as the row goes, its start, at either width, so nothing is written to WORK's row
   * and only its resize observer can record the new width.
   */
  it('stop following when a row resized with no step drawn is scrolled by hand', async () => {
    const { host, pane } = mount()
    const first = frameAt(0)
    pane.render({ ...first, heads: first.heads.map((h, i) => (i === WORK ? 2 : h)) }, stepText(0))
    await frames()
    const work = cellsOf(host, WORK)
    expect(
      work.scrollWidth - work.clientWidth,
      'precondition: WORK’s row overflows by more than 40 px',
    ).toBeGreaterThan(40)
    const width = work.clientWidth
    host.style.width = '360px'
    await frames()
    expect(
      { wider: work.clientWidth > width, left: work.scrollLeft, following: following(host) },
      'precondition: WORK’s row widened, still at its start, and following',
    ).toEqual({ wider: true, left: 0, following: true })
    await byHand(work, 40)
    expect(following(host), 'following, once WORK’s row was scrolled by hand').toBe(false)
  })

  /**
   * **A ROW RESIZED WITH NO STEP DRAWN HAS ITS HEAD CENTRED AGAIN**: the row's middle moved, and no draw comes to
   * centre the head in the new width.
   */
  it('centre every head again when the rows are resized with no step drawn', async () => {
    const { host, pane } = mount()
    await drawn(pane, 0)
    centred(host, 'precondition')
    const width = cellsOf(host, WORK).clientWidth
    host.style.width = '340px'
    await frames()
    expect(cellsOf(host, WORK).clientWidth, 'precondition: WORK’s row widened').toBeGreaterThan(width)
    centred(host, 'once the rows were widened, with no step drawn')
  })

  /**
   * **A ROW WIDENED WITH ITS SCROLL AT ITS END IS CLAMPED BY THE BROWSER, AND THE CLAMP IS REPORTED AS A SCROLL** after
   * the row's resize observer has run, so the observer must announce it, or its `scroll` reads as the user's. WORK's
   * head on its window's last cell is centred as far as the row goes, its end, which a wider row brings nearer; the
   * centring then has nothing to write. Nothing reads the row's layout between the widening and the frame, so the clamp
   * comes in the frame's layout, after its scroll events.
   */
  it('keep following a head at its row’s end when the row is widened with no step drawn', async () => {
    const { host, pane } = mount()
    const first = frameAt(0)
    pane.render({ ...first, heads: first.heads.map((h, i) => (i === WORK ? 2 * TM_RADIUS : h)) }, stepText(0))
    await frames()
    const work = cellsOf(host, WORK)
    const end = work.scrollWidth - work.clientWidth
    expect(work.scrollLeft, 'precondition: WORK’s row at its end').toBe(end)
    host.style.width = '360px'
    await frames()
    expect(
      { clamped: work.scrollLeft < end, following: following(host) },
      'WORK’s row once widened, with no step drawn',
    ).toEqual({ clamped: true, following: true })
  })

  /**
   * **A SCROLL EVENT ON A ROW WITH NO WIDTH SAYS NOTHING**: nobody scrolls a row they cannot see, and a view taken off
   * the page before a write's event comes gets it where `scrollLeft` reads 0. WORK's head two cells from its start is
   * centred at the row's start, so nothing has been written to WORK's row for its `Follow` to tell the event from; the
   * row is scrolled with no word to the view, then the view hidden before the event comes. **HIDDEN, NOT NARROWED**: a
   * row on the page is never 0 wide, as `.cells` keeps its end padding.
   */
  it('keep following when a row’s scroll event comes once its view is hidden', async (ctx) => {
    chromiumOnly(ctx, 'Firefox sends no scroll event to a box hidden before the event comes')
    const { host, pane } = mount()
    const first = frameAt(0)
    pane.render({ ...first, heads: first.heads.map((h, i) => (i === WORK ? 2 : h)) }, stepText(0))
    await frames()
    const work = cellsOf(host, WORK)
    let heard = 0
    work.addEventListener('scroll', () => {
      heard += 1
    })
    work.scrollLeft = 40
    host.style.display = 'none'
    await frames()
    expect(heard, 'precondition: WORK’s scroll event came').toBeGreaterThan(0)
    expect(following(host), 'following, once the event came with the view hidden').toBe(true)
  })

  it('follow again, every head centred at once, when the check is ticked', async () => {
    const { host, pane } = mount()
    await drawn(pane, 0)
    await byHand(cellsOf(host, STACK), 0)
    await drawn(pane, 3)
    expect(following(host), 'precondition: not following').toBe(false)
    await check(host)
    await frames()
    expect(following(host), 'following, once the check was ticked').toBe(true)
    centred(host, 'once the check was ticked, with no step drawn')
  })

  it('stop following, where the rows stand, when the check is unticked while they follow', async () => {
    const { host, pane } = mount()
    await drawn(pane, 0)
    await check(host)
    await frames()
    expect(following(host), 'following, once the check was unticked').toBe(false)
    const before = cellsOf(host, WORK).scrollLeft
    await drawn(pane, 2)
    expect(cellsOf(host, WORK).scrollLeft, 'WORK’s row two steps on').toBe(before)
  })

  it('follow again under a new program', async () => {
    const { host, pane } = mount()
    await drawn(pane, 0)
    await check(host)
    expect(following(host), 'precondition: not following').toBe(false)
    pane.setProgram({ ...MACHINE }, NAMES)
    await drawn(pane, 0)
    expect(following(host), 'following under the new program').toBe(true)
    centred(host, 'at the new program’s first frame')
  })

  /**
   * **A ROW NO LONGER FOLLOWED SAYS NOTHING**: a new program's rows are built at its first draw, and until then the old
   * rows stay on the page, no longer followed; a scroll of one is of a row on its way out.
   */
  it('keep following under a new program when an old row is scrolled before its first draw', async () => {
    const { host, pane } = mount()
    await drawn(pane, 0)
    const stack = cellsOf(host, STACK)
    pane.setProgram({ ...MACHINE }, NAMES)
    expect(stack.isConnected, 'precondition: STACK’s old row still on the page').toBe(true)
    await byHand(stack, stack.scrollLeft - 40)
    expect(following(host), 'following, once an old row was scrolled before the new program’s first draw').toBe(true)
  })

  /**
   * **A SETTING, KEPT WHILE NO TAPE IS DRAWN**, as `⋯`'s other checks are: unticked before the first frame, the rows
   * that frame draws stay at their start.
   */
  it('keep the check while no tape is drawn, and draw the next rows as it stands', async () => {
    const { host, pane } = mount()
    const told = () => ({ checked: itemOf(host).getAttribute('aria-checked'), disabled: itemOf(host).disabled })
    expect(told(), 'before the first frame').toEqual({ checked: 'true', disabled: false })
    await check(host)
    expect(told(), 'unticked before the first frame').toEqual({ checked: 'false', disabled: false })
    await drawn(pane, 0)
    expect(cellsOf(host, WORK).scrollLeft, 'WORK’s row at the first frame').toBe(0)
    await check(host)
    await frames()
    centred(host, 'once the check was ticked again')
  })

  /**
   * **THE CHECK SAYS WHAT HOLDS WHILE `⋯` IS OPEN**: a row scrolled by hand turns following off without the menu
   * closing, and the check must say so then, not at the menu's next opening.
   */
  it('untick the check in an open ⋯ when a row is scrolled by hand', async () => {
    const { host, pane } = mount()
    await drawn(pane, 0)
    await openMenu(host)
    const told = () => ({
      open: menuOf(host).matches(':popover-open'),
      checked: itemOf(host).getAttribute('aria-checked'),
    })
    expect(told(), 'precondition: ⋯ open, the check ticked').toEqual({ open: true, checked: 'true' })
    const stack = cellsOf(host, STACK)
    await byHand(stack, stack.scrollLeft - 40)
    expect(told(), 'once STACK’s row was scrolled by hand').toEqual({ open: true, checked: 'false' })
  })

  /**
   * **A ROW WHOSE WINDOW SHORTENS UNDER ITS SCROLL IS CLAMPED BY THE BROWSER, AND THE CLAMP IS REPORTED AS A SCROLL.**
   * WORK's head on its window's last cell is centred as far as the row goes, its end; one step on, the window is three
   * cells shorter, the end is nearer, and the browser's clamp puts the row on the head's centring, so the draw writes
   * nothing to announce it.
   */
  it('keep following a head at its row’s end as the window shortens under it', async () => {
    const { host, pane } = mount()
    const atEnd = (step: number): TmState => {
      const length = 2 * TM_RADIUS + 1 - 3 * step
      const frame = frameAt(step)
      return {
        ...frame,
        heads: frame.heads.map((h, i) => (i === WORK ? length - 1 : h)),
        window: frame.window.map((w, i) => (i === WORK ? TAPE.slice(0, length) : w)),
      }
    }
    const work = () => cellsOf(host, WORK)
    pane.render(atEnd(0), stepText(0))
    await frames()
    const end = () => work().scrollWidth - work().clientWidth
    expect(work().scrollLeft, 'precondition: WORK’s row at its end').toBe(end())
    pane.render(atEnd(1), stepText(1))
    await frames()
    expect({ left: work().scrollLeft, following: following(host) }, 'WORK’s row a step on').toEqual({
      left: end(),
      following: true,
    })
  })
})
