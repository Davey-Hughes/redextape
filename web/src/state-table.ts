import type { Move, TmProgram, TmState } from './types'

/** One table row. A state and a rule are both rows because `virtual-list.ts` needs a fixed row height. */
export type Row =
  | { kind: 'state'; id: number; name: string; accept: boolean }
  | {
      kind: 'rule'
      stateId: number
      ruleIndex: number
      read: (string | null)[]
      write: (string | null)[]
      moves: Move[]
      next: number
    }

/**
 * A prefix-sum index over `TmProgram`, and the resolution of a row number across it.
 *
 * NOT A FLATTENED ARRAY, AND THE MEASUREMENT IS WHY. `list60` is 33,699 states and 94,182 rules —
 * 127,881 rows (design §3.1) — so materializing one object per row is 12-25 MB to hold a list of which
 * ~40 are on screen, duplicating fields the `TmProgram` is already holding. `rowStart` is one `Int32Array`
 * of 33,699 entries instead: 135 KB, and a row resolves by binary search.
 *
 * BUILT ONCE PER COMPILE, never per step, which is the property `programs.tm` already has and for the
 * same reason (`protocol.ts`'s `compiled` reply: "`programs` IS SENT ONCE, HERE"). Only the highlight  check-attributions: allow
 * moves.
 */
export class StateIndex {
  #program: TmProgram
  /** `#rowStart[s]` is the row index of state `s`'s HEADER row. Its rules follow it. */
  #rowStart: Int32Array
  #rowCount: number

  constructor(program: TmProgram) {
    this.#program = program
    this.#rowStart = new Int32Array(program.states.length)
    let acc = 0
    for (let s = 0; s < program.states.length; s += 1) {
      this.#rowStart[s] = acc
      acc += 1 + (program.states[s]?.rules.length ?? 0)
    }
    this.#rowCount = acc
  }

  get rowCount(): number {
    return this.#rowCount
  }

  rowOfState(s: number): number {
    return this.#rowStart[s] ?? 0
  }

  /** The row at `i`, or `null` when `i` is outside the table. Never clamps — a clamp would draw a real row for a bad index. */
  row(i: number): Row | null {
    if (i < 0 || i >= this.#rowCount) return null
    const s = this.#stateAt(i)
    const start = this.#rowStart[s] ?? 0
    const state = this.#program.states[s]
    if (state === undefined) return null
    if (i === start) return { kind: 'state', id: s, name: state.name, accept: state.accept }
    const ruleIndex = i - start - 1
    const r = state.rules[ruleIndex]
    if (r === undefined) return null
    return { kind: 'rule', stateId: s, ruleIndex, read: r.read, write: r.write, moves: r.moves, next: r.next }
  }

  /** The largest `s` with `rowStart[s] <= i`. `rowStart` is non-decreasing by construction, so this is a binary search. */
  #stateAt(i: number): number {
    let lo = 0
    let hi = this.#rowStart.length - 1
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1
      if ((this.#rowStart[mid] ?? 0) <= i) lo = mid
      else hi = mid - 1
    }
    return lo
  }
}

/**
 * Which rows the current frame highlights.
 *
 * `ruleRow` is `-1` when `frame.rule` is null — at an accept state, at `halt`, or stuck. That is a real
 * answer about the run rather than a missing one, so it is a distinguishable value rather than an
 * absent field.
 */
export function highlight(index: StateIndex, frame: TmState | null): { stateRow: number; ruleRow: number } | null {
  if (frame === null) return null
  const stateRow = index.rowOfState(frame.state)
  return { stateRow, ruleRow: frame.rule === null ? -1 : stateRow + 1 + frame.rule }
}

/**
 * Every row a link highlights: each linked state's header row and all of its rule rows.
 *
 * A SET RATHER THAN A RANGE, because a node's state block is not contiguous — `node_to_tm` collects
 * whichever states a lowering emitted for one construct, and a lowering interleaves constructs. The
 * set is built once per link, not per draw: a per-row scan over the block would be O(visible x block)
 * on every scroll.
 *
 * A STATE ID PAST THE END CONTRIBUTES NOTHING rather than a clamped row. `StateIndex.rowOfState`
 * clamps to 0, which would silently light the first state — the same no-fallback rule `tm_owner`
 * follows one layer in.
 */
export function linkedRows(index: StateIndex, states: number[]): Set<number> {
  const out = new Set<number>()
  for (const s of states) {
    const start = index.rowOfState(s)
    const header = index.row(start)
    if (header === null || header.kind !== 'state' || header.id !== s) continue
    out.add(start)
    for (let i = start + 1; ; i += 1) {
      const row = index.row(i)
      if (row === null || row.kind !== 'rule' || row.stateId !== s) break
      out.add(i)
    }
  }
  return out
}

/**
 * Which rows the RUNNING FOCUS marks: the state HEADER of each state in `states`, and none of
 * its rules.
 *
 * HEADERS ONLY, UNLIKE `linkedRows`'S FULL BLOCK — this is the one place the two diverge. The pin is a
 * click, a deliberate "look here" that earns the full block, rules included, because a user asked to
 * inspect it. The running focus moves every δ-step instead — `player.ts`'s `createPlayer` repaints on
 * every animation frame while a leg plays — and repainting dozens of rule rows on every frame is a
 * flicker nobody asked for. The header alone answers "which construct is the machine working on right
 * now" without competing for attention with `highlight()`'s `is-current`/`is-next`, which already
 * marks the single row the machine is literally sitting on.
 *
 * EMPTY IS THE COMMON CASE, NOT AN EDGE ONE. A construct with no TM block is routine, not rare
 * (`link-status.ts`'s doc gives the share across the demo corpus), so a focus naming a node with no TM
 * block arrives here as `states: []`, and an empty `Set` is the unremarkable, correct answer for it,
 * exactly as `linkedRows` already gives the pin.
 */
export function focusedRows(index: StateIndex, states: number[]): Set<number> {
  const out = new Set<number>()
  for (const s of states) {
    const row = index.rowOfState(s)
    const header = index.row(row)
    if (header !== null && header.kind === 'state' && header.id === s) out.add(row)
  }
  return out
}

/** The table's row height in pixels. Must match `.state-row`'s height in `style.css`, and `.program-row`'s. */
export const ROW_HEIGHT = 24

/**
 * Where to scroll so `row`'s MIDDLE sits at the viewport's middle, clamped into the document.
 *
 * PURE ARITHMETIC, DELIBERATELY PULLED OUT OF `Follow`. `TmPane.setLink`'s link-driven scroll wants the
 * exact same centring `Follow.targetScrollTop` computes for its own following-driven scroll, and two
 * copies of the formula can drift: one written without the `+ Math.floor(rowHeight / 2)` term this has
 * centres a row's TOP edge where this centres its MIDDLE. Sharing the formula is what keeps a link
 * scroll and a follow scroll agreeing on what "centred" means.
 *
 * NOT `Follow.targetScrollTop` ITSELF, because that also asks whether the table is following, and
 * `setLink`'s scroll must NOT consult that — see its own doc for why a link click scrolls regardless of
 * `Follow`'s state. `targetScrollTop` below is a thin following-gated wrapper around this.
 */
export function centredScrollTop(
  row: number,
  rowHeight: number,
  viewportHeight: number,
  totalHeight: number,
  last: number = row,
): number {
  // A BLOCK FROM `row` TO `last` IS CENTRED AS A WHOLE, and one taller than the viewport has `row` at the top. Centred
  // on one of its rows, a block of an even count sits half a row off its middle, and one as tall as the viewport loses
  // its end row out of view.
  const centred =
    last > row && (last - row + 1) * rowHeight > viewportHeight
      ? row * rowHeight
      : Math.floor(((row + last + 1) * rowHeight) / 2) - Math.floor(viewportHeight / 2)
  return Math.max(0, Math.min(centred, Math.max(0, totalHeight - viewportHeight)))
}

/**
 * How far an echoed `scroll` event may land from the position this code requested and still count as
 * that echo rather than user intent. Half a row: a browser may land a fractional pixel off when it
 * services the write, and rounding across the write and the readback can accumulate that far without
 * the movement having been a real, intentional scroll.
 */
export const ECHO_TOLERANCE = ROW_HEIGHT / 2

/**
 * Whether the table tracks the machine, and where it should scroll to when it does.
 *
 * THE MODEL IS `history.ts`'s `#following`, deliberately — the table and the play head are the same
 * idea about the same run, and a second idiom for it would be a second set of bugs.
 *
 * THE TRAP HERE IS DIFFERENT AND IS THIS FILE'S OWN. Following writes `scrollTop`, the browser fires a
 * `scroll` event for that write, and a handler that treats every event as user intent detaches on the
 * first frame it ever follows. `#expected` is what distinguishes the echo of our own write from a
 * user's scroll; `ECHO_TOLERANCE` is half a row because a browser may land a fractional pixel off.
 *
 * `#expected` is NOT CONSUMED BY A MATCH. A single programmatic write can produce more than one
 * `scroll` event — smooth scrolling, a layout reflow, a browser that does not coalesce — and if the
 * first echo cleared `#expected`, the second would fall into the detach branch: the exact failure this
 * class exists to prevent, reintroduced one layer down. Instead `#expected` is superseded only by the
 * next `onProgrammaticScroll` (a new write in flight) or by a scroll outside the tolerance (a real
 * detach). The deliberate consequence: a user scroll landing within the tolerance of the last
 * requested position does not detach either, while still following. That is a sub-half-row
 * movement — indistinguishable in size from an echo — and treating it as "they barely moved" rather
 * than "they took control" is the considered trade-off, not an oversight.
 */
export class Follow {
  #following = true
  #expected: number | null = null
  /** Where the last `scroll` event or programmatic write left the box — what `onResize` compares against. */
  #seen: number | null = null

  get following(): boolean {
    return this.#following
  }

  attach(): void {
    this.#following = true
  }

  /**
   * Stop following now, for a move the user made whose own `scroll` event arrives too late — a frame after
   * a redraw that, still following, would scroll straight back. The same as `onScroll`'s detach.
   */
  detach(): void {
    this.#expected = null
    this.#following = false
  }

  /** Record a scrollTop this code is about to write, so its echo is not read as user intent. */
  onProgrammaticScroll(top: number): void {
    this.#expected = top
    this.#seen = top
  }

  onScroll(top: number): void {
    this.#seen = top
    if (this.#expected !== null && Math.abs(top - this.#expected) <= ECHO_TOLERANCE) {
      return
    }
    this.#expected = null
    this.#following = false
  }

  /**
   * The box was resized, and `top` is where its scroll stands now. **A POSITION THAT MOVED SINCE THE LAST EVENT OR
   * WRITE WAS THE BROWSER CLAMPING IT** — a box that grew past its content can no longer scroll as far — and the
   * clamp's `scroll` event, which comes later, must not read as the user taking control. A position that did not
   * move leaves everything as it was.
   */
  onResize(top: number): void {
    if (this.#seen !== null && top !== this.#seen) this.#expected = top
    this.#seen = top
  }

  /**
   * Where to scroll so `stateRow` is centred, or the block from it to `last` (`centredScrollTop`), or `null` when not
   * following. Clamped into the document.
   */
  targetScrollTop(
    stateRow: number,
    rowHeight: number,
    viewportHeight: number,
    totalHeight: number,
    last: number = stateRow,
  ): number | null {
    if (!this.#following) return null
    return centredScrollTop(stateRow, rowHeight, viewportHeight, totalHeight, last)
  }
}

/**
 * The `Follow` that owns each box's scroll — a `VirtualGrid`'s box, the λ view's body, a TM tape row — and which way
 * it follows, for a write made from outside the box's own class. Held weakly, so a box that is dropped takes its entry
 * with it.
 */
const owners = new WeakMap<Element, { readonly follow: Follow; readonly axis: 'top' | 'left' }>()

/**
 * Record that `follow` owns `box`'s scroll, so `restoreScroll` tells it of a write there: its `scrollTop`, or its
 * `scrollLeft` for a box that follows sideways (`axis` `left`, a tape row).
 */
export function ownScroll(box: Element, follow: Follow, axis: 'top' | 'left' = 'top'): void {
  owners.set(box, { follow, axis })
}

/**
 * Put `box` back at a scroll position it held before, telling the `Follow` that owns it first — what `pane-host.ts`
 * does for every scroller in a view after a rebuild of the layout. A box no `Follow` owns is only written.
 *
 * **A WRITE FROM OUTSIDE IS A PROGRAMMATIC SCROLL LIKE THE BOX'S OWN, AND `Follow` MUST HEAR OF IT BEFORE ITS EVENT.**
 * The write is reported as a `scroll` at the next rendering update. Unannounced, it would read as the user taking
 * control: a following box whose view left the page and came back — a Stage tab left and selected again, a view
 * toggled off and on — would stop following, with its control to follow again offered and nobody having scrolled.
 *
 * **TOLD HERE, NOT LEFT TO THE DRAW THAT FOLLOWS THE REBUILD.** That draw writes, and so announces, only when
 * following has a row to centre and the box is not on it. A box following a run with no row this frame is written
 * by nothing but this: the state diagram on a run's last step, in `halt`, would come back with its control offered
 * if only the draw announced.
 *
 * **AND TOLD AGAIN WHERE THE BROWSER CLAMPED THE WRITE.** A view can come back at another size, in another
 * combination of views, and a box that grew cannot scroll as far as it had: it lands short of what `Follow` was
 * told, and its `scroll` would read as the user's. Reading the position back forces the layout that clamps.
 *
 * `Follow`'s flag is not touched: a box the user scrolled comes back where they left it, still not following.
 */
export function restoreScroll(box: Element, top: number, left: number): void {
  const owner = owners.get(box)
  const at = owner?.axis === 'left' ? left : top
  owner?.follow.onProgrammaticScroll(at)
  box.scrollTop = top
  box.scrollLeft = left
  if (owner === undefined) return
  const landed = owner.axis === 'left' ? box.scrollLeft : box.scrollTop
  if (landed !== at) owner.follow.onProgrammaticScroll(landed)
}
