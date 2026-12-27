/**
 * Fixed-row-height windowing: a scroll offset in, a row range out.
 *
 * NO LIBRARY AND NO DOM. Design §9 recorded that this ~40-line piece is the same work under any
 * framework, and keeping it as arithmetic is what lets it be tested without a browser — which matters
 * because it IS arithmetic under a shifting offset.
 *
 * `list60` is 127,881 rows (design §3.1). Nothing here may be linear in `rowCount`.
 */
export type VisibleWindow = {
  firstIndex: number
  /** Inclusive. **`lastIndex < firstIndex` means the range is empty**, which is how an empty list reports. */
  lastIndex: number
  /** The pixel offset of `firstIndex`'s top edge — what the row container is translated by. */
  offsetY: number
  totalHeight: number
}

export function visibleWindow(
  rowCount: number,
  rowHeight: number,
  viewportHeight: number,
  scrollTop: number,
  overscan: number,
): VisibleWindow {
  if (rowCount <= 0) return { firstIndex: 0, lastIndex: -1, offsetY: 0, totalHeight: 0 }

  const totalHeight = rowCount * rowHeight
  // `+ 1` because a viewport that is an exact multiple of `rowHeight` still shows a sliver of the next
  // row the moment it is scrolled by one pixel.
  const spanned = Math.ceil(viewportHeight / rowHeight) + 1
  // Clamped at BOTH ends: a scrollTop past the content must not put `first` past the last row —
  // there is no row 416 in a 20-row list, and an unclamped `first` there would exceed `lastIndex`,
  // which the type's own convention reads as an empty range when that isn't what's happening.
  const first = Math.min(rowCount - 1, Math.max(0, Math.floor(scrollTop / rowHeight) - overscan))
  const last = Math.min(rowCount - 1, first + spanned + 2 * overscan - 1)
  return { firstIndex: first, lastIndex: last, offsetY: first * rowHeight, totalHeight }
}

/**
 * The tallest spacer a grid lays out, in pixels, at a page scale that leaves the browser room for it (`scrollCap`).
 * **A BROWSER CLAMPS A TALLER ELEMENT** — near 33.5 million pixels in Chrome and Safari at a scale of 1, 17.9 million
 * in Firefox — so the rows past its limit could not be scrolled to, and a rule table can pass both. Chrome holds a
 * `scrollTop` past 2^23 to 2 px only.
 */
export const MAX_SCROLL_HEIGHT = 8_000_000

/** Just under Chrome's limit on an element's height, which it counts in the screen's pixels and not the page's. */
const MAX_DEVICE_HEIGHT = 33_000_000

/**
 * The tallest spacer to lay out where a pixel of the page is `ratio` of the screen's (`devicePixelRatio`: the zoom times
 * the screen's own scale). Chrome's limit is divided by it, and past a ratio of 4 comes under `MAX_SCROLL_HEIGHT`.
 */
export const scrollCap = (ratio: number): number => Math.min(MAX_SCROLL_HEIGHT, Math.floor(MAX_DEVICE_HEIGHT / ratio))

/** How a box's `scrollTop` and its content's own pixels correspond: a pixel of scroll is several of content if `capped`. */
export type ScrollScale = {
  readonly capped: boolean
  /** The spacer's height: the content's own, or the cap. */
  readonly height: number
  /** The content position `scrollTop` puts at the top of the box, and the `scrollTop` that puts `contentTop` there. */
  contentTop(scrollTop: number): number
  scrollTop(contentTop: number): number
}

/** The scale for content `totalHeight` tall: exact up to the cap, past it the scroll range over the content's, in whole px. */
export function scrollScale(totalHeight: number, viewportHeight: number, cap = MAX_SCROLL_HEIGHT): ScrollScale {
  const range = cap - viewportHeight
  if (totalHeight <= cap || range <= 0) {
    return { capped: false, height: totalHeight, contentTop: (top) => top, scrollTop: (top) => top }
  }
  const contentRange = totalHeight - viewportHeight
  const clamp = (x: number, most: number) => Math.min(most, Math.max(0, x))
  return {
    capped: true,
    height: cap,
    contentTop: (top) => clamp(Math.round((top * contentRange) / range), contentRange),
    scrollTop: (top) => clamp(Math.round((top * range) / contentRange), range),
  }
}
