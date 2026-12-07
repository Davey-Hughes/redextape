import { Follow, ownScroll } from './state-table'

/**
 * Where to scroll a box sideways so a point `middle` pixels into its content stands at the middle of its `viewport`,
 * clamped into its content, `total` wide: `centredScrollTop`'s centring, across. Whole pixels, as a write lands.
 */
export function centredScrollLeft(middle: number, viewport: number, total: number): number {
  return Math.max(0, Math.min(Math.round(middle - viewport / 2), Math.max(0, total - viewport)))
}

/** A tape row as following reads it: the box that scrolls sideways, its cell spans, and which of them is the head. */
export type FollowedRow = {
  readonly cells: HTMLElement
  readonly drawn: readonly HTMLElement[]
  /** The head's place in `drawn`, or `null` where the head is outside the window the row draws. */
  readonly head: number | null
}

/** A row followed, with its `Follow` and its box's width when last drawn or resized. */
type Followed = { readonly row: FollowedRow; readonly follow: Follow; width: number }

/**
 * Whether a TM view's tape rows keep their heads centred. **ONE SWITCH FOR EVERY ROW, WHICH A SCROLL OF ANY ROW BY THE
 * USER TURNS OFF**: the rows are read together, and their heads, centred in rows as wide as each other, stand in one
 * column down the view, which one row left where the user scrolled it would break.
 *
 * **EACH ROW'S ECHOES ARE `state-table.ts`'s `Follow`, ONE A ROW**, for the reason its doc gives: centring writes
 * `scrollLeft`, whose `scroll` comes a frame later and must not read as the user's. The rows write to different
 * positions, so each holds its own. Its tolerance, half a table row, is about one cell across.
 */
export class TapeFollow {
  #following = true
  #rows: Followed[] = []
  /** Told when following turns on or off, so the view's `⋯` check shows it. */
  readonly #changed: () => void
  /**
   * **A ROW'S WIDTH CHANGES WITH NOTHING THE VIEW DRAWS**: it takes the width its view has, so a window or a split
   * resized, or a view put back on the page, resizes it. A row scrolled near its end then has its scroll clamped, and
   * the clamp's `scroll` must not read as the user's; and a row following has its head to centre in the new width.
   */
  readonly #sizes = new ResizeObserver(() => {
    for (const kept of this.#rows) {
      // A ROW WITH NO WIDTH HAS NO SCROLL POSITION TO REPORT, for `VirtualGrid`'s resize observer's reason.
      if (kept.row.cells.clientWidth === 0) continue
      kept.follow.onResize(kept.row.cells.scrollLeft)
      kept.width = kept.row.cells.clientWidth
    }
    this.#centre()
  })

  constructor(changed: () => void) {
    this.#changed = changed
  }

  get following(): boolean {
    return this.#following
  }

  /**
   * Follow `rows` from now on, in place of those followed before: a view draws its rows anew for a new program and
   * where the frame's tapes are not as many. Each starts as following stands.
   */
  setRows(rows: readonly FollowedRow[]): void {
    this.#sizes.disconnect()
    this.#rows = rows.map((row) => {
      const follow = new Follow()
      if (!this.#following) follow.detach()
      // A WRITE TO THE ROW'S SCROLL FROM OUTSIDE THIS CLASS REACHES ITS `Follow` THROUGH THIS — `state-table.ts`'s
      // `restoreScroll`, which puts a view's scroll back after a rebuild of the layout.
      ownScroll(row.cells, follow, 'left')
      const kept: Followed = { row, follow, width: row.cells.clientWidth }
      row.cells.addEventListener('scroll', () => this.#scrolled(kept))
      this.#sizes.observe(row.cells)
      return kept
    })
  }

  /** Follow the heads again, and centre them now. */
  attach(): void {
    if (this.#following) return
    this.#following = true
    for (const { follow } of this.#rows) follow.attach()
    this.#centre()
    this.#changed()
  }

  /** Stop following the heads, leaving every row where it stands. */
  detach(): void {
    if (!this.#following) return
    this.#following = false
    for (const { follow } of this.#rows) follow.detach()
    this.#changed()
  }

  /**
   * Bring the rows to a new frame with `draw`, then centre each head where following.
   *
   * **A ROW WHOSE CELLS GREW FEWER HAS ITS SCROLL CLAMPED BY THE BROWSER, AND THE CLAMP IS REPORTED AS A SCROLL.** A
   * row's window shortens when the head steps back toward its start, and a row scrolled to its end then can no longer
   * scroll as far. Where the clamp lands on the head's centring nothing below writes, so nothing announces it, and its
   * `scroll` would read as the user's. Reading `scrollLeft` back forces the layout that applies the clamp.
   */
  update(draw: () => void): void {
    const before = this.#rows.map(({ row }) => row.cells.scrollLeft)
    draw()
    for (const [i, kept] of this.#rows.entries()) {
      const now = kept.row.cells.scrollLeft
      if (now !== before[i]) kept.follow.onProgrammaticScroll(now)
      kept.width = kept.row.cells.clientWidth
    }
    this.#centre()
  }

  /** Scroll each row so its head stands at its middle, where following and the row is on the page. */
  #centre(): void {
    if (!this.#following) return
    // EVERY POSITION READ BEFORE ANY IS WRITTEN, so the rows cost one layout between them, not one each.
    const targets = this.#rows.map(({ row }) => {
      const head = row.head === null ? undefined : row.drawn[row.head]
      const box = row.cells
      if (head === undefined || box.clientWidth === 0) return null
      const cell = head.getBoundingClientRect()
      const middle = cell.left + cell.width / 2 - box.getBoundingClientRect().left - box.clientLeft + box.scrollLeft
      return centredScrollLeft(middle, box.clientWidth, box.scrollWidth)
    })
    for (const [i, { row, follow }] of this.#rows.entries()) {
      const left = targets[i]
      const box = row.cells
      if (left === null || left === undefined || left === box.scrollLeft) continue
      follow.onProgrammaticScroll(left)
      box.scrollLeft = left
      // A WRITE THE BROWSER LANDS SHORT IS ANNOUNCED WHERE IT LANDED, for `restoreScroll`'s reason.
      if (box.scrollLeft !== left) follow.onProgrammaticScroll(box.scrollLeft)
    }
  }

  #scrolled(kept: Followed): void {
    // A ROW NO LONGER FOLLOWED SAYS NOTHING: its view drew new rows and this one is on its way out.
    if (!this.#rows.includes(kept)) return
    const box = kept.row.cells
    // A SCROLL EVENT ON A ROW WITH NO WIDTH IS NEVER THE USER'S (`LambdaBody`'s scroll handler has the case): a write's
    // event comes at the next rendering update, and a view taken off the page in between gets it where `scrollLeft`
    // reads 0. Nobody can scroll a row that is not on the page.
    if (box.clientWidth === 0) return
    // A ROW THAT CHANGED WIDTH SINCE IT WAS LAST MEASURED MAY HAVE HAD ITS SCROLL CLAMPED, and a window resize reports
    // the clamp's `scroll` before the resize observer runs.
    if (box.clientWidth !== kept.width) {
      kept.follow.onResize(box.scrollLeft)
      kept.width = box.clientWidth
    }
    kept.follow.onScroll(box.scrollLeft)
    if (!kept.follow.following) this.detach()
  }
}
