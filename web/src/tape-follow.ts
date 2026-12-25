import { Follow, ownScroll } from './state-table'

/**
 * Where to scroll a box sideways so a point `middle` pixels into its content stands at the middle of its `viewport`,
 * clamped into its content, `total` wide: `centredScrollTop`'s centring, across. Whole pixels, as a write lands.
 */
export function centredScrollLeft(middle: number, viewport: number, total: number): number {
  return Math.max(0, Math.min(Math.round(middle - viewport / 2), Math.max(0, total - viewport)))
}

/**
 * Where to scroll a box down to show its content from `from` to `to`, moving from `at` as little as does it: nowhere
 * where it is in sight. Its start, where it is higher than the `viewport`. Clamped and whole as above.
 */
export function nearestScrollTop(from: number, to: number, viewport: number, at: number, total: number): number {
  const top = from < at || to - from > viewport ? Math.floor(from) : Math.max(at, Math.ceil(to - viewport))
  return Math.max(0, Math.min(top, Math.max(0, total - viewport)))
}

/** A tape row as following reads it: the box that scrolls, its cells, and which of them to show, and how. */
export type FollowedRow = {
  readonly cells: HTMLElement
  readonly drawn: readonly HTMLElement[]
  /** The followed cell's place in `drawn`: a tape's head, or `null` where there is none in the row. */
  readonly followed: number | null
  /**
   * A tape's head stands at the middle of its row, which scrolls sideways; a row of named cells, on lines, scrolls up
   * and down, and only to show the cell.
   */
  readonly place: 'centre' | 'nearest'
}

/** The scroll position each kind of row moves by, which is what its `Follow` is told of. */
const POSITION = { centre: 'scrollLeft', nearest: 'scrollTop' } as const
const scrolledTo = (row: FollowedRow): number => row.cells[POSITION[row.place]]

/** Where to scroll `row` to show what it follows; `null` where there is nothing to, or the row is not on the page. */
function target(row: FollowedRow): number | null {
  const followed = row.followed === null ? undefined : row.drawn[row.followed]
  const box = row.cells
  if (followed === undefined || box.clientWidth === 0) return null
  const [cell, view] = [followed.getBoundingClientRect(), box.getBoundingClientRect()]
  if (row.place === 'centre') {
    const from = cell.left - view.left - box.clientLeft + box.scrollLeft
    return centredScrollLeft(from + cell.width / 2, box.clientWidth, box.scrollWidth)
  }
  const from = cell.top - view.top - box.clientTop + box.scrollTop
  return nearestScrollTop(from, from + cell.height, box.clientHeight, box.scrollTop, box.scrollHeight)
}

/** A row followed, with its `Follow` and its box's width when last drawn or resized. */
type Followed = { readonly row: FollowedRow; readonly follow: Follow; width: number }

/**
 * Whether a TM view's tape rows keep to what they follow. **ONE SWITCH FOR EVERY ROW, WHICH A SCROLL OF ANY ROW BY
 * THE USER TURNS OFF**: the rows are read together, and the heads of those that scroll sideways, centred in rows as
 * wide as each other, stand in one column down the view, which one row left where the user scrolled it would break.
 *
 * **EACH ROW'S ECHOES ARE `state-table.ts`'s `Follow`, ONE A ROW**, for the reason its doc gives: following writes
 * the row's scroll, whose `scroll` comes a frame later and must not read as the user's. The rows write to different
 * positions, so each holds its own. Its tolerance, half a table row, is about one cell across, and less than a
 * line of named cells.
 */
export class TapeFollow {
  #following = true
  #rows: Followed[] = []
  /** Told when following turns on or off, so the view's `⋯` check shows it. */
  readonly #changed: () => void
  /**
   * **A ROW'S WIDTH CHANGES WITH NOTHING THE VIEW DRAWS**: it takes the width its view has, so a window or a split
   * resized, or a view put back on the page, resizes it. A row scrolled near its end then has its scroll clamped, and
   * the clamp's `scroll` must not read as the user's; and a row following has its cell to show in the new width.
   */
  readonly #sizes = new ResizeObserver(() => {
    for (const kept of this.#rows) {
      // A ROW WITH NO WIDTH HAS NO SCROLL POSITION TO REPORT, for `VirtualGrid`'s resize observer's reason.
      if (kept.row.cells.clientWidth === 0) continue
      kept.follow.onResize(scrolledTo(kept.row))
      kept.width = kept.row.cells.clientWidth
    }
    this.#toFollowed()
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
      ownScroll(row.cells, follow, row.place === 'centre' ? 'left' : 'top')
      const kept: Followed = { row, follow, width: row.cells.clientWidth }
      row.cells.addEventListener('scroll', () => this.#scrolled(kept))
      this.#sizes.observe(row.cells)
      return kept
    })
  }

  /** Follow again, and scroll now to what is followed. */
  attach(): void {
    if (this.#following) return
    this.#following = true
    for (const { follow } of this.#rows) follow.attach()
    this.#toFollowed()
    this.#changed()
  }

  /** Stop following, leaving every row where it stands. */
  detach(): void {
    if (!this.#following) return
    this.#following = false
    for (const { follow } of this.#rows) follow.detach()
    this.#changed()
  }

  /**
   * Bring the rows to a new frame with `draw`, then scroll each to what it follows, where following.
   *
   * **A ROW WHOSE CELLS TAKE LESS ROOM HAS ITS SCROLL CLAMPED BY THE BROWSER, AND THE CLAMP IS REPORTED AS A SCROLL.** A
   * tape's window shortens as its head steps back toward the start. Where the clamp leaves the followed cell in its
   * place nothing below writes, so nothing announces it, and its `scroll` would read as the user's. Reading the
   * position back forces the layout that applies the clamp.
   */
  update(draw: () => void): void {
    const before = this.#rows.map(({ row }) => scrolledTo(row))
    draw()
    for (const [i, kept] of this.#rows.entries()) {
      const now = scrolledTo(kept.row)
      if (now !== before[i]) kept.follow.onProgrammaticScroll(now)
      kept.width = kept.row.cells.clientWidth
    }
    this.#toFollowed()
  }

  /** Scroll each row to its followed cell, as its `place` says, where following and the row is on the page. */
  #toFollowed(): void {
    if (!this.#following) return
    // EVERY POSITION READ BEFORE ANY IS WRITTEN, so the rows cost one layout between them, not one each.
    const targets = this.#rows.map(({ row }) => target(row))
    for (const [i, { row, follow }] of this.#rows.entries()) {
      const to = targets[i]
      if (to === null || to === undefined || to === scrolledTo(row)) continue
      follow.onProgrammaticScroll(to)
      row.cells[POSITION[row.place]] = to
      // A WRITE THE BROWSER LANDS SHORT IS ANNOUNCED WHERE IT LANDED, for `restoreScroll`'s reason.
      if (scrolledTo(row) !== to) follow.onProgrammaticScroll(scrolledTo(row))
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
      kept.follow.onResize(scrolledTo(kept.row))
      kept.width = box.clientWidth
    }
    kept.follow.onScroll(scrolledTo(kept.row))
    if (!kept.follow.following) this.detach()
  }
}
