import { afterEach, describe, expect, it, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { ROW_HEIGHT, restoreScroll } from '../../src/state-table'
import { type GridOptions, type GridRows, OVERSCAN, VirtualGrid } from '../../src/virtual-grid'
import { MAX_SCROLL_HEIGHT, scrollCap, scrollScale, type VisibleWindow } from '../../src/virtual-list'
import { chromiumOnly } from './engine'
import { CHORDS, frame, frames, scrolled, steady, until } from './harness'
import { inWindow } from './window-size'

/**
 * `VirtualGrid` on its own, with nothing of a view around it: the contract the TM rule table and the rxm listing both
 * draw on. The rule table's own suites (`tm-grid`, `tm-pointer`, `tm-follow-clamp`, `app`) hold the same behaviour
 * through a real view; these hold it where a second view could not quietly depend on the first view's wiring.
 *
 * **THE ROW CLASSES ARE THE RULE TABLE'S**, so `style.css`'s `.state-row` height — which must equal `ROW_HEIGHT` —
 * applies here as it does there. The box's height is set inline: no view's flex layout bounds it.
 */

/**
 * The next report of `el`'s size, and a frame after it, so every observer's callback in that delivery has run — the
 * grid's own among them. **NOT A FRAME COUNT**: a delivery comes after the frame's animation callbacks, so an await on
 * a scroll and a frame resolves before the resize reported in that same frame.
 */
const resized = (el: HTMLElement) =>
  new Promise<void>((r) => {
    const o = new ResizeObserver(() => {
      o.disconnect()
      requestAnimationFrame(() => r())
    })
    o.observe(el)
  })

type Made = {
  grid: VirtualGrid
  activate: ReturnType<typeof vi.fn>
  set(next: { count?: number | null; follow?: number | null; frame?: number | null; open?: boolean }): void
}

/** What a case can add to `make`'s grid: the options only some views give, and a fill of its own. */
type Extra = Pick<GridOptions, 'enter' | 'beforeDraw' | 'afterDraw' | 'shrinks'> & { readonly fill?: GridRows['fill'] }

/**
 * A grid of `count` rows, each reading `row N`, in a box `height` pixels tall, attached to the page and drawn
 * once. `frame` starts at `0`, an arbitrary but fixed step — every test that does not change it draws the same
 * frame throughout, and the ones proving the hold's rule (`virtual-grid.ts`'s `GridRows.frame`, Plan 7 part 5
 * spec amendment 21) move it explicitly.
 */
function make(count: number | null, height = 240, extra: Extra = {}): Made {
  const { fill, ...options } = extra
  let state = { count, follow: null as number | null, frame: 0 as number | null, open: true }
  const activate = vi.fn()
  const grid = new VirtualGrid({
    classes: { box: 'state-table', spacer: 'state-spacer', rows: 'state-rows', row: 'state-row' },
    idPrefix: 'g',
    isOpen: () => state.open,
    rows: () => ({
      count: state.count,
      follow: state.follow,
      frame: state.frame,
      fill:
        fill ??
        ((i, _row, cell) => {
          cell.className = 'state-cell'
          cell.textContent = `row ${i}`
        }),
    }),
    activate,
    ...options,
  })
  grid.el.style.height = `${height}px`
  document.body.append(grid.el)
  grid.draw()
  return {
    grid,
    activate,
    set(next) {
      state = { ...state, ...next }
    },
  }
}

const drawn = (g: VirtualGrid) => [...g.el.querySelectorAll<HTMLElement>('[role="row"]')]
const indexOf = (row: HTMLElement) => Number(row.getAttribute('aria-rowindex')) - 1
/** The scrollTop that centres `row` in a box of `height` over `count` rows — `centredScrollTop`'s arithmetic. */
const centred = (row: number, height: number, count: number) =>
  Math.max(0, Math.min(row * ROW_HEIGHT - Math.floor(height / 2) + ROW_HEIGHT / 2, count * ROW_HEIGHT - height))

/**
 * A user's scroll to the top: a real wheel, then the box at rest. **TWO FRAMES FIRST**: the grid's resize observer
 * reports once after the grid is made, and its draw scrolls the box to the row following or a link holds, so a scroll
 * made before that report can be undone by it before its own event arrives, which then reads as the echo of that draw.
 */
async function wheelToTop(el: HTMLElement): Promise<void> {
  await frame()
  await frame()
  await userEvent.wheel(el, { delta: { y: -el.scrollHeight } })
  await steady(() => el.scrollTop, 'the box under the wheel')
}

afterEach(() => {
  document.body.innerHTML = ''
})

describe('a virtual grid', () => {
  it('draws only the rows in view, counts all of them, and names its active row', () => {
    const { grid } = make(1000)
    expect(grid.el.getAttribute('role')).toBe('grid')
    expect(grid.el.getAttribute('aria-rowcount')).toBe('1000')
    const rows = drawn(grid)
    expect(rows.length).toBeLessThanOrEqual(Math.ceil(240 / ROW_HEIGHT) + 1 + 2 * OVERSCAN)
    expect(rows[0]?.getAttribute('aria-rowindex')).toBe('1')
    expect(rows[0]?.querySelector('[role="gridcell"]')?.id).toBe('g-0')
    expect(grid.el.getAttribute('aria-activedescendant')).toBe('g-0')
    expect(rows[0]?.classList.contains('is-active')).toBe(true)
  })

  it('clears itself for no content at all', () => {
    const made = make(10)
    made.set({ count: null })
    made.grid.draw()
    expect(drawn(made.grid)).toHaveLength(0)
    expect(made.grid.el.hasAttribute('aria-rowcount')).toBe(false)
    expect(made.grid.el.hasAttribute('aria-activedescendant')).toBe(false)
  })

  it('moves the active row by index with the keys, past the drawn window, and scrolls so it is drawn', async () => {
    const { grid } = make(1000)
    grid.el.focus()
    await userEvent.keyboard('{End}')
    expect(grid.el.getAttribute('aria-activedescendant')).toBe('g-999')
    expect(document.getElementById('g-999')).not.toBeNull()
    await userEvent.keyboard('{Home}')
    expect(grid.el.getAttribute('aria-activedescendant')).toBe('g-0')
    await userEvent.keyboard('{PageDown}')
    // A page is the whole rows in view less one: 240 / 24 = 10, so 9.
    expect(grid.el.getAttribute('aria-activedescendant')).toBe('g-9')
    await userEvent.keyboard('{ArrowDown}{ArrowDown}{ArrowUp}')
    expect(grid.el.getAttribute('aria-activedescendant')).toBe('g-10')
    await userEvent.keyboard('{PageUp}')
    expect(grid.el.getAttribute('aria-activedescendant')).toBe('g-1')
  })

  it('activates the active row on Enter', async () => {
    const { grid, activate } = make(1000)
    grid.el.focus()
    await userEvent.keyboard('{End}{Enter}')
    expect(activate).toHaveBeenCalledExactlyOnceWith(999)
  })

  it('activates the row a real click lands on, once, from the focus elsewhere, and keeps the focus', async () => {
    const { grid, activate } = make(1000)
    // THE VIEW'S REDRAW ON TAKING THE FOCUS, which every view around a grid has (its `draw()` runs on a focus change):
    // a draw replaces every row, so a row focused on `mousedown` would be gone before `mouseup`.
    grid.el.addEventListener('focus', () => grid.draw())
    const elsewhere = document.createElement('button')
    document.body.prepend(elsewhere)
    elsewhere.focus()
    grid.el.scrollTop = 400 * ROW_HEIGHT
    await until(() => indexOf(drawn(grid)[0] as HTMLElement) > 300, 'the grid to scroll')
    const row = drawn(grid)[OVERSCAN + 2] as HTMLElement
    const at = indexOf(row)
    await userEvent.click(row)
    expect(activate).toHaveBeenCalledExactlyOnceWith(at)
    expect(document.activeElement).toBe(grid.el)
    expect(grid.el.getAttribute('aria-activedescendant')).toBe(`g-${at}`)
  })

  // A SCROLL LANDS ON A PIXEL OF THE SCREEN, which at these scales is not on a row's edge.
  it.for([0.9375, 1.0625])(
    'moves the active row past each edge of the box at a page scale of %d',
    async (scale, ctx) => {
      chromiumOnly(ctx, 'the page’s scale is CDP’s Emulation.setDeviceMetricsOverride, which only Chromium has')
      await inWindow({ height: 600, scale }, async () => {
        const { grid } = make(1000, 241)
        await frames()
        const press = async (key: string) => {
          grid.el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
          await frames()
        }
        for (let i = 1; i <= 30; i += 1) {
          await press('ArrowDown')
          expect(grid.active).toBe(i)
        }
        for (let i = 29; i >= 0; i -= 1) {
          await press('ArrowUp')
          expect(grid.active).toBe(i)
        }
      })
    },
  )

  // THE END OF THE SCROLL RANGE IS ROUNDED TOO, by more than a scroll in its middle, and by how much hangs on the height.
  it('makes the last row active at End whatever the height of its box, at a zoom of 33%', async (ctx) => {
    chromiumOnly(ctx, 'the page’s scale is CDP’s Emulation.setDeviceMetricsOverride, which only Chromium has')
    await inWindow({ height: 600, scale: Math.fround(0.33) }, async () => {
      const { grid } = make(60)
      await frames()
      const missed: number[] = []
      for (let i = 0; i < 240; i += 1) {
        const height = 120 + i * 1.37
        grid.el.style.height = `${height}px`
        grid.el.scrollTop = 0
        grid.draw()
        grid.el.dispatchEvent(new KeyboardEvent('keydown', { key: 'End', bubbles: true, cancelable: true }))
        if (grid.active !== 59) missed.push(height)
      }
      expect(missed).toEqual([])
    })
  })

  it('centres the row it follows, stops at a scroll of the user’s, and follows again on attach', async () => {
    const made = make(1000)
    made.set({ follow: 500 })
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(centred(500, 240, 1000))
    expect(made.grid.following).toBe(true)
    await wheelToTop(made.grid.el)
    await until(() => !made.grid.following, 'a user scroll to detach following')
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(0)
    made.grid.attach()
    expect(made.grid.following).toBe(true)
    expect(made.grid.el.scrollTop).toBe(centred(500, 240, 1000))
  })

  it('stops following on a key that scrolls, before the draw that key causes', async () => {
    const made = make(1000)
    made.set({ follow: 500 })
    made.grid.draw()
    made.grid.el.focus()
    await userEvent.keyboard('{Home}')
    expect(made.grid.following).toBe(false)
    expect(made.grid.el.scrollTop).toBe(0)
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(0)
  })

  /**
   * THE LINK'S ROW STAYS UNTIL THE RUN MOVES — AND "MOVES" MEANS A NEW FRAME, NOT A NEW FOLLOW ROW (Plan 7 part 5
   * spec amendment 21). The scroll's own event redraws the box, and a link that won only the draw that wrote it
   * would lose that redraw to following, a frame later: a link made while the grid followed would never show its
   * rows. The event is awaited, so the assertions after it see what that redraw did.
   *
   * THE SELF-LOOP CASE IS WHY THE HOLD IS KEYED ON THE FRAME. The TM rule table's follow row is the current
   * state's own header, and a step that loops in its state — the ordinary case in a compiled machine — leaves that
   * row exactly where it was. A hold keyed on the row instead of the frame would still be reading `follow: 500`
   * after such a step and never release, which is exactly what `set({ frame: 1 })` below, with `follow` left at
   * 500, reproduces.
   */
  it("holds a link's row over following through the scroll's own event, until the frame it draws changes", async () => {
    const made = make(1000)
    made.set({ follow: 500 })
    made.grid.draw()
    made.grid.scrollToRow(10)
    const echo = scrolled(made.grid.el)
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(centred(10, 240, 1000))
    await echo
    expect(made.grid.el.scrollTop, "the scroll's own redraw keeps the link's row").toBe(centred(10, 240, 1000))
    expect(made.grid.following, 'and following is still on').toBe(true)
    made.grid.draw()
    expect(made.grid.el.scrollTop, 'as does any redraw of the same frame').toBe(centred(10, 240, 1000))
    // A NEW FRAME, THE SAME FOLLOW ROW — the self-loop case a keyed-on-`follow` hold cannot see move.
    made.set({ frame: 1 })
    made.grid.draw()
    expect(
      made.grid.el.scrollTop,
      'a new frame brings following back, even though the row it follows has not moved',
    ).toBe(centred(500, 240, 1000))
  })

  it('follows the new content after reset, though a link held the box against the same frame', () => {
    const made = make(1000)
    made.set({ follow: 500 })
    made.grid.draw()
    made.grid.scrollToRow(10)
    made.grid.draw()
    made.grid.reset()
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(centred(500, 240, 1000))
  })

  it('follows again on attach after a link, though the frame it draws has not changed', async () => {
    const made = make(1000)
    made.set({ follow: 500 })
    made.grid.draw()
    made.grid.scrollToRow(10)
    made.grid.draw()
    await wheelToTop(made.grid.el)
    await until(() => !made.grid.following, 'a user scroll to detach following')
    made.grid.attach()
    expect(made.grid.el.scrollTop).toBe(centred(500, 240, 1000))
  })

  /**
   * A LINK MADE WHILE THE BOX IS OFF THE PAGE — every view Stage is not showing, which each link made in another view
   * reaches. The box reports a height of 0 there, so the link's own draw can neither centre the row nor say which frame
   * the view will show when it comes back; the first draw on the page does both. The frame does not change in between,
   * as it does not for a run at rest, which is the case a hold keyed on the view's last frame would outlive.
   */
  it('centres a link made off the page at the first draw on it, and holds it against the frame that draw shows', async () => {
    const made = make(1000)
    made.set({ follow: 500 })
    made.grid.draw()
    expect(made.grid.el.scrollTop, 'following placed the box before the link').toBe(centred(500, 240, 1000))
    made.grid.el.remove()
    made.grid.scrollToRow(10)
    made.grid.draw()
    document.body.append(made.grid.el)
    const echo = scrolled(made.grid.el)
    made.grid.draw()
    expect(made.grid.el.scrollTop, "the first draw on the page centres the link's row").toBe(centred(10, 240, 1000))
    await echo
    await frame()
    expect(made.grid.el.scrollTop, 'and holds it through its own scroll').toBe(centred(10, 240, 1000))
    const report = resized(made.grid.el)
    made.grid.el.style.height = '200px'
    await report
    expect(made.grid.el.scrollTop, 'and through a resize').toBe(centred(10, 240, 1000))
    expect(made.grid.following).toBe(true)
    made.set({ frame: 1 })
    made.grid.draw()
    expect(made.grid.el.scrollTop, 'the run moving brings following back').toBe(centred(500, 200, 1000))
  })

  it('gives the box back to following when a link is released, and leaves a detached grid where it was', async () => {
    const made = make(1000)
    made.set({ follow: 500 })
    made.grid.draw()
    made.grid.scrollToRow(10)
    made.grid.draw()
    expect(made.grid.el.scrollTop, 'the link holds the box').toBe(centred(10, 240, 1000))
    made.grid.release()
    made.grid.draw()
    expect(made.grid.el.scrollTop, 'released, on the same frame').toBe(centred(500, 240, 1000))
    expect(made.grid.following).toBe(true)

    await wheelToTop(made.grid.el)
    await until(() => !made.grid.following, 'a user scroll to detach following')
    made.grid.scrollToRow(10)
    made.grid.draw()
    made.grid.release()
    made.grid.draw()
    expect(made.grid.el.scrollTop, 'a release is not a re-attach').toBe(centred(10, 240, 1000))
    expect(made.grid.following).toBe(false)
  })

  it('goes back to the top, following, with the first row active, on reset', async () => {
    const made = make(1000)
    made.grid.el.focus()
    await userEvent.keyboard('{End}')
    expect(made.grid.following).toBe(false)
    const echo = scrolled(made.grid.el)
    made.grid.reset()
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(0)
    expect(made.grid.el.getAttribute('aria-activedescendant')).toBe('g-0')
    await echo
    // The reset's own scroll was recorded before it was written, so its echo did not detach following.
    expect(made.grid.following).toBe(true)
  })

  it('goes back to the top on reset, though its rows were laid out again while its panel was closed', () => {
    const made = make(1000)
    made.grid.el.scrollTop = 4800
    made.grid.draw()
    made.set({ open: false })
    made.grid.renumber((row) => row * 2)
    made.grid.reset()
    made.set({ open: true })
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(0)
  })

  it('stays at the top after reset, though its rows are laid out again before its panel opens', () => {
    const made = make(1000)
    made.grid.el.scrollTop = 4800
    made.grid.draw()
    made.set({ open: false })
    made.grid.reset()
    made.grid.renumber((row) => row)
    made.set({ open: true })
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(0)
  })

  it('reads no scroll as the user’s while its panel is closed', async () => {
    const made = make(1000)
    made.set({ follow: 500 })
    made.grid.draw()
    // A SCROLL EVENT ARRIVING WHILE THE PANEL IS CLOSED. In the app it is the late echo of a draw's own write, landing
    // on a box the panel has hidden, where `scrollTop` reads 0. A hidden box here would drop the event, so the box
    // stays shown and only the panel says it is closed; the write below is far from what following expects, and would
    // read as the user's if the grid listened.
    made.set({ open: false })
    const event = scrolled(made.grid.el)
    made.grid.el.scrollTop = 0
    await event
    expect(made.grid.el.scrollTop).toBe(0)
    expect(made.grid.following).toBe(true)
    made.set({ open: true })
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(centred(500, 240, 1000))
  })

  it('keeps following when it grows and its scroll is clamped', async () => {
    const made = make(1000)
    made.set({ follow: 999 })
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(1000 * ROW_HEIGHT - 240)
    const clamp = scrolled(made.grid.el)
    made.grid.el.style.height = '600px'
    await clamp
    await frame()
    await frame()
    expect(made.grid.el.scrollTop).toBe(1000 * ROW_HEIGHT - 600)
    expect(made.grid.following).toBe(true)
  })

  /**
   * HIDDEN AS THE APP HIDES IT: by its panel, closed by its own toggle or by another panel's maximise (`panel.ts`), or
   * with its panel still open, by its view leaving the page. Either way the box is `display: none` for a report of
   * the grid's observer, where it has no height and its `scrollTop` reads 0.
   */
  it.each([
    ['closed', false],
    ['open', true],
  ] as const)('keeps following when its box is hidden with its panel %s and shown again', async (_, open) => {
    const made = make(1000)
    made.set({ follow: 500 })
    made.grid.draw()
    const top = centred(500, 240, 1000)
    await resized(made.grid.el)
    expect(made.grid.el.scrollTop).toBeCloseTo(top, 0)
    expect(made.grid.following).toBe(true)
    made.set({ open })
    const hidden = resized(made.grid.el)
    made.grid.el.hidden = true
    await hidden
    expect(made.grid.el.clientHeight, 'the box is hidden').toBe(0)
    // SHOWN IN A TASK OF ITS OWN, A PRESS'S, AND ITS LAYOUT READ AT ONCE, as the panel's draw on reopening reads it
    // (`followed-grid-panel.ts`): there a browser can give the box its scroll position back and send that `scroll`
    // ahead of the observer's report. Read, not drawn: this box reads its scroll a fraction of a pixel off what was
    // written, so a draw would write it again and expect its echo, where the app's draw finds the box on its target.
    await new Promise((r) => setTimeout(r))
    made.set({ open: true })
    const shown = resized(made.grid.el)
    made.grid.el.hidden = false
    expect(made.grid.el.clientHeight, 'the box is shown').toBe(240)
    await shown
    await frame()
    expect(made.grid.el.scrollTop, 'the box is back where following left it').toBeCloseTo(top, 0)
    expect(made.grid.following, 'and nobody scrolled it').toBe(true)
  })

  it("hands Enter to the view's enter when it gives one, and a click still to activate", async () => {
    const enter = vi.fn()
    const { grid, activate } = make(1000, 240, { enter })
    grid.el.focus()
    await userEvent.keyboard('{End}{Enter}')
    expect(enter).toHaveBeenCalledExactlyOnceWith(999)
    expect(activate).not.toHaveBeenCalled()
    const row = drawn(grid)[OVERSCAN + 2] as HTMLElement
    const at = indexOf(row)
    await userEvent.click(row)
    expect(activate).toHaveBeenCalledExactlyOnceWith(at)
    expect(enter).toHaveBeenCalledOnce()
  })

  it('makes the row the view names the active one, and says which it is', () => {
    const made = make(1000)
    expect(made.grid.active).toBe(0)
    made.grid.setActive(5)
    expect(made.grid.active).toBe(5)
    made.grid.draw()
    expect(made.grid.el.getAttribute('aria-activedescendant')).toBe('g-5')
    expect(
      drawn(made.grid)
        .find((r) => indexOf(r) === 5)
        ?.classList.contains('is-active'),
    ).toBe(true)
  })

  /**
   * A GRID OF NO ROWS HAS AN ACTIVE ROW OF 0, NOT -1: `count - 1` bounds it, and a view that reads `active` as an
   * index — the state diagram's, finding its row again — would read before the first row.
   */
  it('keeps its active row at 0 with no rows to draw', () => {
    const made = make(0)
    expect(made.grid.el.getAttribute('aria-rowcount')).toBe('0')
    expect(made.grid.active).toBe(0)
  })

  it('takes its rows and its active descendant out on clear, though its panel is closed', () => {
    const made = make(1000)
    expect(drawn(made.grid).length, 'rows drawn').toBeGreaterThan(0)
    expect(made.grid.el.hasAttribute('aria-activedescendant')).toBe(true)
    made.set({ open: false, count: 0 })
    made.grid.draw()
    expect(drawn(made.grid).length, 'a closed draw leaves them').toBeGreaterThan(0)
    made.grid.clear()
    expect(drawn(made.grid)).toHaveLength(0)
    expect(made.grid.el.hasAttribute('aria-activedescendant')).toBe(false)
  })

  it("keeps the role a view's fill gives a cell", () => {
    const { grid } = make(10, 240, {
      fill: (i, _row, cell) => {
        cell.textContent = `row ${i}`
        if (i === 0) cell.setAttribute('role', 'rowheader')
      },
    })
    const roles = drawn(grid).map((r) => r.firstElementChild?.getAttribute('role'))
    expect(roles.slice(0, 2)).toEqual(['rowheader', 'gridcell'])
  })

  /**
   * THE HOOK SEES THE ROWS IT IS TOLD OF: it runs once they are in the DOM, so a view drawing beside them — the state
   * diagram's gutter of arcs — draws against the rows on screen, not the last draw's. A draw that lays no rows out,
   * closed or of no content, calls nothing.
   */
  it('tells the view the window each draw laid out, once its rows are in, and nothing for a draw that lays none', () => {
    const calls: { window: VisibleWindow; rows: number[] }[] = []
    const rows = () => [...document.querySelectorAll<HTMLElement>('[role="row"]')].map(indexOf)
    const made = make(1000, 240, { afterDraw: (w) => calls.push({ window: w, rows: rows() }) })
    made.set({ follow: 500 })
    made.grid.draw()
    const last = calls.at(-1)
    expect(last?.rows[0]).toBe(last?.window.firstIndex)
    expect(last?.rows.at(-1)).toBe(last?.window.lastIndex)
    expect(last?.window.firstIndex).toBeGreaterThan(400)
    expect(last?.window.offsetY).toBe((last?.window.firstIndex ?? -1) * ROW_HEIGHT)
    const made1 = calls.length
    made.set({ open: false })
    made.grid.draw()
    made.set({ open: true, count: null })
    made.grid.draw()
    expect(calls).toHaveLength(made1)
  })

  /**
   * A GRID THAT LOSES A ROW UNDER ITS SCROLL: the state diagram's, whose sub-steps row goes as the run steps into a
   * routine with no row, `follow` becoming `null` (`fact(3)`'s `pc20` into `halt`). Here, as there, something beside
   * the rows holds the scroll range up until `afterDraw` resizes it — a gutter the height of the drawn window — so the
   * browser clamps only after the draw has returned, and neither `scrollTop` nor the rows swapped in show it before.
   */
  it('keeps following when it loses a row under the scroll and a gutter holds the range until after the draw', async () => {
    const gutter = document.createElement('div')
    gutter.style.position = 'absolute'
    gutter.style.width = '4px'
    const made = make(1000, 240, {
      shrinks: true,
      afterDraw: (w) => {
        gutter.style.top = `${w.offsetY}px`
        gutter.style.height = `${(w.lastIndex - w.firstIndex + 1) * ROW_HEIGHT}px`
      },
    })
    made.grid.rowsEl.before(gutter)
    made.set({ follow: 999 })
    const echo = scrolled(made.grid.el)
    made.grid.draw()
    await echo
    // The resize observer's first report, for the reason the release case above waits for it.
    await frame()
    await frame()
    expect(made.grid.el.scrollTop).toBe(1000 * ROW_HEIGHT - 240)
    const clamp = scrolled(made.grid.el)
    made.set({ count: 999, follow: null })
    made.grid.draw()
    await clamp
    await frame()
    expect(made.grid.el.scrollTop, 'the browser clamped').toBe(999 * ROW_HEIGHT - 240)
    expect(made.grid.following, 'and that was not the user scrolling').toBe(true)
  })

  /**
   * THE BROWSER'S CLAMP, NOT THE PREDICTED ONE, WHEN THE LAST ROW OVERFLOWS THE SPACER. The grid predicts the clamp
   * from `ROW_HEIGHT`, and a last row taller than that — here by 16 px, past `ECHO_TOLERANCE`'s 12 — makes the
   * browser's position 16 px further down. The old rows hold the range up until they are swapped, so the draw can
   * read the real position there, before the clamp's `scroll` arrives.
   */
  it('keeps following when it loses a row under the scroll and its last row overflows the spacer', async () => {
    let count = 1000
    const made = make(count, 240, {
      shrinks: true,
      fill: (i, row, cell) => {
        cell.textContent = `row ${i}`
        if (i === count - 1) row.style.height = `${ROW_HEIGHT + 16}px`
      },
    })
    made.set({ follow: 999 })
    const echo = scrolled(made.grid.el)
    made.grid.draw()
    await echo
    await frame()
    await frame()
    const clamp = scrolled(made.grid.el)
    count = 999
    made.set({ count, follow: null })
    made.grid.draw()
    // THE BROWSER'S POSITION, read by the draw once the rows are swapped: 16 px past the one predicted from `total`.
    expect(made.grid.el.scrollTop, 'the browser clamped past the prediction').toBe(999 * ROW_HEIGHT + 16 - 240)
    await clamp
    await frame()
    expect(made.grid.following, 'and that was not the user scrolling').toBe(true)
  })

  it('stops following on detach, calls beforeDraw, ignores new follow rows until attach', () => {
    const beforeDraw = vi.fn()
    const made = make(1000, 240, { beforeDraw })
    made.set({ follow: 500 })
    made.grid.draw()
    expect(made.grid.following).toBe(true)
    expect(made.grid.el.scrollTop).toBe(centred(500, 240, 1000))

    beforeDraw.mockClear()
    made.grid.detach()
    expect(made.grid.following).toBe(false)
    expect(beforeDraw).toHaveBeenCalledTimes(1)

    made.set({ follow: 100 })
    made.grid.draw()
    expect(made.grid.el.scrollTop).toBe(centred(500, 240, 1000))

    made.grid.attach()
    expect(made.grid.following).toBe(true)
    expect(made.grid.el.scrollTop).toBe(centred(100, 240, 1000))
  })
})

/**
 * **A GRID WHOSE ROWS PASS WHAT A BROWSER LAYS OUT.** 1,556,239 rows are 37.3 million pixels, where Chrome clamps an
 * element near 33.5 million and Firefox near 17.9 million. A spacer of that height is clamped, so the last rows cannot
 * be scrolled to, and a `scrollTop` written for one lands short and is reported as a scroll nobody asked for, which
 * stops the table following its run.
 */
describe('a virtual grid of more rows than a browser lays out', () => {
  const ROWS = 1_556_239

  const pressKey = (el: HTMLElement, key: string) =>
    el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))

  /** Whether row `i` is drawn, whole, inside the box. */
  const shown = (grid: VirtualGrid, i: number): boolean => {
    const row = document.getElementById(`g-${i}`)?.parentElement
    if (row === null || row === undefined) return false
    const box = grid.el.getBoundingClientRect()
    const r = row.getBoundingClientRect()
    return r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5
  }

  it('lays out a spacer the browser does not clamp', () => {
    const { grid } = make(ROWS)
    const spacer = grid.el.querySelector('.state-spacer') as HTMLElement
    expect(ROWS * ROW_HEIGHT, 'precondition: the rows are past the cap').toBeGreaterThan(MAX_SCROLL_HEIGHT)
    expect(spacer.getBoundingClientRect().height, 'the browser lays out all of it').toBe(MAX_SCROLL_HEIGHT)
    expect(grid.el.scrollHeight).toBe(MAX_SCROLL_HEIGHT)
    expect(grid.el.getAttribute('aria-rowcount')).toBe(String(ROWS))
  })

  it('reaches its last row and its first with the keys, and moves a row at a time between', async () => {
    const { grid } = make(ROWS)
    grid.el.focus()
    await userEvent.keyboard('{End}')
    expect(grid.el.getAttribute('aria-activedescendant')).toBe(`g-${ROWS - 1}`)
    expect(shown(grid, ROWS - 1), 'the last row is in view').toBe(true)
    await userEvent.keyboard('{ArrowUp}')
    expect(grid.el.getAttribute('aria-activedescendant')).toBe(`g-${ROWS - 2}`)
    expect(shown(grid, ROWS - 2)).toBe(true)
    // A PAGE AND A ROW UP, so the box scrolls by less than one of its own pixels stands for, each row still drawn.
    await userEvent.keyboard('{PageUp}{ArrowUp}')
    expect(grid.el.getAttribute('aria-activedescendant')).toBe(`g-${ROWS - 12}`)
    expect(shown(grid, ROWS - 12)).toBe(true)
    await userEvent.keyboard('{Home}')
    expect(grid.el.getAttribute('aria-activedescendant')).toBe('g-0')
    expect(shown(grid, 0)).toBe(true)
    expect(grid.el.scrollTop).toBe(0)
  })

  it('draws the rows a scroll of the user’s lands on, in order, in the box', async () => {
    const { grid } = make(ROWS)
    await frame()
    await frame()
    const moved = scrolled(grid.el)
    grid.el.scrollTop = 4_000_000
    await moved
    await frame()
    const rows = drawn(grid).map(indexOf)
    expect(rows.length).toBeGreaterThan(0)
    expect(rows).toEqual(rows.map((_, k) => (rows[0] as number) + k))
    // HALFWAY DOWN THE SCROLL IS HALFWAY DOWN THE ROWS, within a row or two of rounding.
    const middle = rows[Math.floor(rows.length / 2)] as number
    expect(Math.abs(middle - ROWS * (4_000_000 / (MAX_SCROLL_HEIGHT - 240)))).toBeLessThan(20)
    expect(shown(grid, middle)).toBe(true)
  })

  it('follows a row past where the browser would clamp the box, and goes on following', async () => {
    const made = make(ROWS)
    await frame()
    await frame()
    for (const row of [1_500_000, 1_500_001, 1_556_000, 700_000]) {
      const echo = scrolled(made.grid.el)
      made.set({ follow: row, frame: row })
      made.grid.draw()
      expect(shown(made.grid, row), `row ${row} is in view`).toBe(true)
      // THE WRITE'S OWN `scroll` EVENT, which a box clamped short of the row reports as a scroll of the user's.
      await echo
      await frame()
      expect(made.grid.following, `still following at row ${row}`).toBe(true)
      expect(shown(made.grid, row), `row ${row} is still in view after the scroll’s event`).toBe(true)
    }
  })

  it('centres a link’s row and holds it there', async () => {
    const made = make(ROWS)
    await frame()
    await frame()
    made.set({ follow: 10 })
    const echo = scrolled(made.grid.el)
    made.grid.scrollToRow(1_400_000)
    made.grid.draw()
    expect(shown(made.grid, 1_400_000)).toBe(true)
    await echo
    await frame()
    expect(shown(made.grid, 1_400_000), 'held through the scroll’s own event').toBe(true)
    expect(made.grid.following).toBe(true)
  })

  // THE RULE TABLE'S COMPACT AND SPLIT FORMS, whose counts can lie on either side of the cap.
  it.each([
    { to: 'more rows', from: ROWS, count: ROWS * 2, across: (row: number) => row * 2 },
    { to: 'fewer rows, under the cap', from: ROWS, count: 155_624, across: (row: number) => Math.floor(row / 10) },
    { to: 'more rows, over the cap', from: 155_624, count: ROWS, across: (row: number) => row * 10 },
  ])('keeps its place when its rows are laid out again as $to', async ({ from, count, across }) => {
    const made = make(from)
    await frame()
    await frame()
    const moved = scrolled(made.grid.el)
    made.grid.el.scrollTop = made.grid.el.scrollHeight / 2
    await moved
    await frame()
    const rows = drawn(made.grid).map(indexOf)
    const middle = rows.filter((i) => shown(made.grid, i))[5] as number
    made.grid.renumber(across)
    made.set({ count })
    const echo = scrolled(made.grid.el)
    made.grid.draw()
    expect(shown(made.grid, across(middle)), 'the row in the middle is still in the box').toBe(true)
    await echo
    await frame()
    expect(shown(made.grid, across(middle)), 'and after the scroll’s own event').toBe(true)
  })

  it('holds a link’s row, still following, when its rows are laid out again', async () => {
    const made = make(ROWS)
    await frame()
    await frame()
    const linked = scrolled(made.grid.el)
    made.set({ follow: 10 })
    made.grid.scrollToRow(1_400_000)
    made.grid.draw()
    await linked
    await frame()
    const echo = scrolled(made.grid.el)
    made.grid.renumber((row) => Math.floor(row / 2))
    made.set({ count: Math.ceil(ROWS / 2), follow: 5 })
    made.grid.draw()
    await echo
    await frame()
    expect(shown(made.grid, 700_000)).toBe(true)
    expect(made.grid.following, 'the move was not the user scrolling').toBe(true)
  })

  it('keeps its scroll range at its end, where the rows drawn past the box pass the spacer', async () => {
    const { grid } = make(ROWS)
    await frames()
    const moved = scrolled(grid.el)
    grid.el.scrollTop = MAX_SCROLL_HEIGHT - 240 - 12
    await moved
    await frame()
    expect(grid.el.scrollHeight).toBe(MAX_SCROLL_HEIGHT)
  })

  it('leaves the box where it is for a key to a row already in it', () => {
    const { grid } = make(ROWS)
    pressKey(grid.el, 'End')
    const at = grid.el.scrollTop
    pressKey(grid.el, 'ArrowUp')
    expect(grid.el.getAttribute('aria-activedescendant')).toBe(`g-${ROWS - 2}`)
    expect(grid.el.scrollTop).toBe(at)
  })

  /** The rows' own pixels above the top of the box. */
  const top = (grid: VirtualGrid): number => {
    const row = drawn(grid)[0] as HTMLElement
    const box = grid.el.getBoundingClientRect()
    const zoom = box.height / grid.el.offsetHeight
    return indexOf(row) * ROW_HEIGHT + (box.top - row.getBoundingClientRect().top) / zoom
  }
  const toMiddle = (el: HTMLElement) => {
    el.scrollTop = el.scrollHeight / 2
  }
  /** Nearer the end than a box that grows is taller by, in the box's pixels and not in the rows'. */
  const nearEnd = (el: HTMLElement) => {
    for (const key of ['End', 'PageUp', 'PageUp']) pressKey(el, key)
  }
  /** A drawn grid of `count` rows after the scroll `go` makes. */
  const scrolledTo = async (count: number, go: (el: HTMLElement) => void, height = 240, extra: Extra = {}) => {
    const made = make(count, height, extra)
    await frames()
    const moved = scrolled(made.grid.el)
    go(made.grid.el)
    await moved
    await frame()
    return made
  }

  it.each([
    { place: 'in the middle', go: toMiddle },
    { place: 'near the end', go: nearEnd },
    {
      place: 'at the end',
      go: (el: HTMLElement) => {
        el.scrollTop = el.scrollHeight
      },
    },
  ])('moves no more than a short list does $place when its box changes height', async ({ go }) => {
    const moves = async (count: number) => {
      const { grid } = await scrolledTo(count, go, 480)
      const from = top(grid)
      const by: number[] = []
      for (const height of [600, 300, 480]) {
        grid.el.style.height = `${height}px`
        await resized(grid.el)
        await frame()
        expect(grid.el.clientHeight).toBe(height)
        by.push(top(grid) - from)
      }
      grid.el.remove()
      return by
    }
    expect(await moves(ROWS)).toEqual(await moves(1000))
  })

  it('goes on from the rows it shows when it is scrolled after its box changed height', async () => {
    const { grid } = await scrolledTo(ROWS, toMiddle, 480)
    grid.el.style.height = '300px'
    await resized(grid.el)
    await frame()
    const from = top(grid)
    const moved = scrolled(grid.el)
    grid.el.scrollTop += 1
    await moved
    expect(top(grid)).toBeGreaterThan(from)
    expect(top(grid) - from).toBeLessThan(ROW_HEIGHT)
  })

  it('keeps its rows when rows are added after them', async () => {
    const made = await scrolledTo(ROWS, toMiddle)
    const from = top(made.grid)
    made.set({ count: ROWS + 1000 })
    made.grid.draw()
    expect(top(made.grid)).toBe(from)
  })

  it('takes a scroll of the user’s that comes with a new height for where it was in the old one', async () => {
    const { grid } = await scrolledTo(ROWS, toMiddle, 480)
    const moved = scrolled(grid.el)
    grid.el.scrollTop = 6_000_000
    grid.el.style.height = '300px'
    await moved
    await frame()
    expect(top(grid)).toBe(scrollScale(ROWS * ROW_HEIGHT, 480).contentTop(6_000_000))
  })

  it('comes back to its rows in a box of another height, its scroll put back from outside', async () => {
    const { grid } = await scrolledTo(ROWS, toMiddle, 480)
    const from = top(grid)
    const at = grid.el.scrollTop
    grid.el.remove()
    await frames()
    grid.el.style.height = '300px'
    document.body.append(grid.el)
    restoreScroll(grid.el, at, 0)
    await resized(grid.el)
    await frame()
    expect(top(grid)).toBe(from)
  })

  it('reads the browser’s clamp for a new scale as no scroll of the user’s, when it is told of that first', async () => {
    const made = make(ROWS)
    await frames()
    const echo = scrolled(made.grid.el)
    made.set({ follow: ROWS - 30 })
    made.grid.draw()
    await echo
    await frame()
    vi.stubGlobal('devicePixelRatio', 5)
    try {
      const clamp = scrolled(made.grid.el)
      made.grid.el.scrollTop = scrollCap(5) - 240
      await clamp
      await frame()
      expect(made.grid.following).toBe(true)
      expect(shown(made.grid, ROWS - 30)).toBe(true)
    } finally {
      vi.unstubAllGlobals()
    }
  })

  it('keeps its rows near the end when a new scale and a new height come at once', async () => {
    vi.stubGlobal('devicePixelRatio', 5)
    try {
      const { grid } = await scrolledTo(ROWS, nearEnd)
      const from = top(grid)
      const at = grid.el.scrollTop
      vi.unstubAllGlobals()
      grid.el.style.height = '400px'
      expect(grid.el.scrollTop, 'precondition: the browser clamps it to the old spacer').toBeLessThan(at)
      await resized(grid.el)
      await frame()
      expect(top(grid)).toBe(from)
    } finally {
      vi.unstubAllGlobals()
    }
  })

  // THE BROWSER'S ZOOM PUTS A SCROLL ON A PIXEL OF THE SCREEN, a fraction of the page's off.
  it('keeps its rows through the rounding of its scroll that a new scale brings', async () => {
    const { grid } = await scrolledTo(ROWS, toMiddle)
    const from = top(grid)
    const moved = scrolled(grid.el)
    grid.el.scrollTop += 1
    grid.el.style.height = '300px'
    await moved
    await frame()
    expect(top(grid)).toBe(from)
  })

  // A STUB OBSERVER: the browser's own cannot be made to report a box's size in the screen's pixels alone from a test.
  it('draws for a new scale when only the box’s size in the screen’s pixels tells of it', () => {
    const observers: { readonly tell: () => void; readonly box: string | undefined }[] = []
    vi.stubGlobal(
      'ResizeObserver',
      class {
        readonly #tell: () => void
        constructor(tell: () => void) {
          this.#tell = tell
        }
        observe(_el: Element, options?: ResizeObserverOptions) {
          observers.push({ tell: this.#tell, box: options?.box })
        }
      },
    )
    try {
      const { grid } = make(ROWS)
      const spacer = grid.el.querySelector('.state-spacer') as HTMLElement
      vi.stubGlobal('devicePixelRatio', 5)
      for (const o of observers) if (o.box === 'device-pixel-content-box') o.tell()
      expect(spacer.offsetHeight).toBe(scrollCap(5))
    } finally {
      vi.unstubAllGlobals()
    }
  })

  describe('on a page of another scale', () => {
    const WHY = 'the page’s scale is CDP’s Emulation.setDeviceMetricsOverride, which only Chromium has'
    /** Past the cap at every scale, and past it only where the scale brings it down. */
    const COUNTS = [ROWS, 300_000]
    const spacerOf = (grid: VirtualGrid) => (grid.el.querySelector('.state-spacer') as HTMLElement).offsetHeight

    it.for(COUNTS)('reaches the last of %i rows where the browser’s limit is under the cap', async (rows, ctx) => {
      chromiumOnly(ctx, WHY)
      await inWindow({ height: 600, scale: 5 }, async () => {
        const tall = document.createElement('div')
        tall.style.height = `${MAX_SCROLL_HEIGHT}px`
        document.body.append(tall)
        expect(tall.offsetHeight, 'precondition: the browser clamps it').toBeLessThan(MAX_SCROLL_HEIGHT)
        tall.remove()
        const made = await scrolledTo(rows, (el) => {
          el.scrollTop = MAX_SCROLL_HEIGHT
        })
        expect(shown(made.grid, rows - 1), 'by a scroll').toBe(true)
        pressKey(made.grid.el, 'Home')
        pressKey(made.grid.el, 'End')
        expect(shown(made.grid, rows - 1), 'by a key').toBe(true)
        nearEnd(made.grid.el)
        expect(made.grid.active, 'two pages of nine rows up').toBe(rows - 19)
        expect(shown(made.grid, rows - 19)).toBe(true)
        await frames()
        const echo = scrolled(made.grid.el)
        made.set({ follow: rows - 30 })
        made.grid.attach()
        await echo
        await frame()
        expect(shown(made.grid, rows - 30), 'by following').toBe(true)
        expect(made.grid.following).toBe(true)
      })
    })

    it.for(
      COUNTS.flatMap((rows) => [
        { rows, place: 'the middle', go: toMiddle },
        { rows, place: 'near the end', go: nearEnd },
      ]),
    )('keeps $rows rows where they are, $place, when the page’s scale changes', async ({ rows, go }, ctx) => {
      chromiumOnly(ctx, WHY)
      await inWindow({ height: 600, scale: 1 }, async (set) => {
        let draws = 0
        const { grid } = await scrolledTo(rows, go, 240, { beforeDraw: () => (draws += 1) })
        const from = top(grid)
        for (const scale of [5, 1, 4.5]) {
          const before = draws
          await set({ scale })
          await until(() => spacerOf(grid) === Math.min(rows * ROW_HEIGHT, scrollCap(scale)), 'the spacer to change')
          await frames()
          expect(Math.abs(top(grid) - from), `the rows at a scale of ${scale}`).toBeLessThan(1)
          const settled = draws
          expect(settled - before).toBeLessThan(5)
          for (let i = 0; i < 6; i += 1) await frame()
          expect(draws, 'nothing draws again once it has').toBe(settled)
        }
      })
    })

    it('goes on following near the end when the browser clamps the box to a new scale', async (ctx) => {
      chromiumOnly(ctx, WHY)
      await inWindow({ height: 600, scale: 1 }, async (set) => {
        const made = make(ROWS)
        await frames()
        const echo = scrolled(made.grid.el)
        made.set({ follow: ROWS - 30 })
        made.grid.draw()
        await echo
        await frame()
        for (const scale of [5, 1]) {
          await set({ scale })
          await until(() => spacerOf(made.grid) === scrollCap(scale), 'the spacer to change')
          await frames()
          expect(made.grid.following, `still following at a scale of ${scale}`).toBe(true)
          expect(shown(made.grid, ROWS - 30)).toBe(true)
        }
      })
    })
  })
})

describe('a virtual grid, under a chord', () => {
  it.each(CHORDS)('leaves an arrow, Home, End and Enter with $held held to the browser', ({ init }) => {
    const { grid, activate } = make(1000)
    for (const key of ['ArrowDown', 'ArrowUp', 'PageDown', 'End', 'Home', 'Enter']) {
      const e = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init })
      grid.el.dispatchEvent(e)
      expect(e.defaultPrevented, `${key} is not taken`).toBe(false)
    }
    expect(grid.el.getAttribute('aria-activedescendant')).toBe('g-0')
    expect(grid.el.scrollTop).toBe(0)
    expect(activate).not.toHaveBeenCalled()
  })
})
