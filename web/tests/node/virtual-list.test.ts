import { describe, expect, it } from 'vitest'
import { MAX_SCROLL_HEIGHT, scrollCap, scrollScale, visibleWindow } from '../../src/virtual-list'

// 20 rows of 24px in a 120px viewport: five rows fit exactly.
const w = (scrollTop: number, overscan = 0) => visibleWindow(20, 24, 120, scrollTop, overscan)

describe('visibleWindow', () => {
  it('starts at row 0 at the top, and reports the full scrollable height', () => {
    expect(w(0)).toEqual({ firstIndex: 0, lastIndex: 5, offsetY: 0, totalHeight: 480 })
  })

  it('advances one row per rowHeight of scroll, and offsetY tracks firstIndex', () => {
    expect(w(24)).toEqual({ firstIndex: 1, lastIndex: 6, offsetY: 24, totalHeight: 480 })
    expect(w(48)).toEqual({ firstIndex: 2, lastIndex: 7, offsetY: 48, totalHeight: 480 })
  })

  // A partial scroll must not skip the row it is halfway through.
  it('floors a partial scroll rather than rounding it', () => {
    expect(w(23).firstIndex).toBe(0)
    expect(w(25).firstIndex).toBe(1)
  })

  it('clamps lastIndex at the final row rather than running past the end', () => {
    const end = w(9_999)
    expect(end.lastIndex).toBe(19)
    expect(end.firstIndex).toBeLessThanOrEqual(19)
  })

  it('widens the range by overscan on both sides, clamped at both ends', () => {
    expect(w(0, 3).firstIndex).toBe(0)
    // Baseline window at scrollTop=240 is rows [10, 15] (5 rows exactly fill the 120px viewport,
    // plus the +1 sliver row). Widened by 3 on each side: [7, 18] — 12 rows, matching spanned + 2*overscan.
    expect(w(240, 3)).toMatchObject({ firstIndex: 7, lastIndex: 18 })
  })

  // offsetY must be the top of firstIndex, INCLUDING the overscan rows — a translate computed from
  // the un-overscanned index shifts every row up by overscan * rowHeight.
  it('offsetY is the top of firstIndex after overscan is applied', () => {
    const o = w(240, 3)
    expect(o.offsetY).toBe(o.firstIndex * 24)
  })

  it('reports an empty range for an empty list rather than row 0', () => {
    expect(visibleWindow(0, 24, 120, 0, 0)).toEqual({ firstIndex: 0, lastIndex: -1, offsetY: 0, totalHeight: 0 })
  })

  it('reports exactly one row for a one-row list', () => {
    expect(visibleWindow(1, 24, 120, 0, 4)).toMatchObject({ firstIndex: 0, lastIndex: 0, totalHeight: 24 })
  })

  it('holds at 127,881 rows, which is list60 and the reason this file exists', () => {
    const big = visibleWindow(127_881, 24, 600, 1_000_000, 2)
    expect(big.totalHeight).toBe(3_069_144)
    expect(big.firstIndex).toBe(41_664)
    // EXACT, not `< 40`. A loose bound here would survive an off-by-one in `spanned` — including
    // dropping the `+ 1` sliver row — and pass while describing a different window than the one the
    // formula produces. 26 spanned + 2*2 overscan = 30 rows, so the last index is 29 beyond the first.
    expect(big.lastIndex - big.firstIndex).toBe(29)
  })
})

/**
 * A browser clamps an element taller than its own limit (`MAX_SCROLL_HEIGHT`'s doc), so a grid whose rows pass the
 * cap lays out a spacer of the cap and maps the box's scroll over the rows. 1,556,239 rows are taller than any browser
 * lays out.
 */
describe('scrollScale', () => {
  const ROW = 24
  const VIEW = 600
  const ROWS = 1_556_239
  const TOTAL = ROWS * ROW

  it('is exact up to the cap: the spacer is the content, and each position is itself', () => {
    for (const total of [0, 480, 127_881 * ROW, MAX_SCROLL_HEIGHT]) {
      const s = scrollScale(total, VIEW)
      expect(s.capped).toBe(false)
      expect(s.height).toBe(total)
      for (const top of [0, 1, 23.5, 1_000_000.25, total - VIEW]) {
        expect(s.contentTop(top)).toBe(top)
        expect(s.scrollTop(top)).toBe(top)
      }
    }
  })

  it('lays out no more than the cap for content past it', () => {
    const s = scrollScale(TOTAL, VIEW)
    expect(TOTAL, 'precondition: the content is past what a browser lays out').toBeGreaterThan(33_554_428)
    expect(s.capped).toBe(true)
    expect(s.height).toBe(MAX_SCROLL_HEIGHT)
  })

  it('reaches the first row at the top of the scroll range and the last row at its end', () => {
    const s = scrollScale(TOTAL, VIEW)
    const end = s.height - VIEW
    expect(s.contentTop(0)).toBe(0)
    expect(visibleWindow(ROWS, ROW, VIEW, s.contentTop(0), 0).firstIndex).toBe(0)
    expect(s.contentTop(end)).toBe(TOTAL - VIEW)
    expect(visibleWindow(ROWS, ROW, VIEW, s.contentTop(end), 0).lastIndex).toBe(ROWS - 1)
    expect(s.scrollTop(0)).toBe(0)
    expect(s.scrollTop(TOTAL - VIEW)).toBe(end)
  })

  it('never goes back a row as the scroll goes forward, and stays inside the content, on a whole pixel', () => {
    const s = scrollScale(TOTAL, VIEW)
    let last = -1
    for (let top = -50; top <= s.height + 50; top += 9_973) {
      const at = s.contentTop(top)
      expect(Number.isInteger(at), 'rows drawn a fraction of a pixel off the box would blur').toBe(true)
      expect(at).toBeGreaterThanOrEqual(last)
      expect(at).toBeGreaterThanOrEqual(0)
      expect(at).toBeLessThanOrEqual(TOTAL - VIEW)
      last = at
    }
  })

  it('sends a row to a whole pixel the browser can hold, from which that row is in view', () => {
    const s = scrollScale(TOTAL, VIEW)
    for (const row of [0, 1, 333_334, 745_655, 1_398_102, ROWS - 2, ROWS - 1]) {
      const wanted = Math.min(row * ROW, TOTAL - VIEW)
      const scroll = s.scrollTop(wanted)
      expect(Number.isInteger(scroll)).toBe(true)
      expect(scroll).toBeLessThanOrEqual(s.height - VIEW)
      const w = visibleWindow(ROWS, ROW, VIEW, s.contentTop(scroll), 0)
      expect(w.firstIndex).toBeLessThanOrEqual(row)
      expect(w.lastIndex).toBeGreaterThanOrEqual(row)
    }
  })

  // CHROME HOLDS A `scrollTop` PAST 2^23 TO 2 px ONLY: one written there reads back a pixel off.
  it('caps the spacer where a browser still holds every whole pixel of scroll', () => {
    expect(MAX_SCROLL_HEIGHT).toBeLessThanOrEqual(2 ** 23)
  })

  // CHROME'S LIMIT IS 2^25 - 4 OF THE SCREEN'S PIXELS, so at a high zoom it is under the cap in the page's.
  it('caps the spacer under the browser’s limit at every page scale, and no lower than it has to', () => {
    for (const ratio of [0.25, 1, 1.25, 2, 4]) expect(scrollCap(ratio)).toBe(MAX_SCROLL_HEIGHT)
    for (const ratio of [4.5, 5, 7.5, 15]) {
      expect(scrollCap(ratio) * ratio).toBeLessThan(33_554_428)
      expect(scrollCap(ratio) * ratio).toBeGreaterThan(32_000_000)
      expect(Number.isInteger(scrollCap(ratio))).toBe(true)
    }
  })

  it('leaves content that fits a viewport taller than the cap as it is', () => {
    expect(scrollScale(2_000, 1_000, 500).capped).toBe(false)
  })
})
