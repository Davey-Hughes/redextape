import type { CellRuleView, RuleView, StateView, TmProgram, TmState } from './types'
import type { TmDisplay } from './workspace'

/** One table row: a unary or binary machine's state or rule, or a line of a symbolic machine's list. */
export type Row =
  | { kind: 'state'; id: number; name: string; accept: boolean }
  | ({ kind: 'rule'; stateId: number; ruleIndex: number } & CellRuleView)
  | LineRow

/**
 * A line of a symbolic machine's list: `name` on its state's first alone, `text`, the rule as the core prints it, on
 * its rule's first, and `next` on its rule's last. A state with no rule is one line, its `ruleIndex` `null`.
 */
export type LineRow = {
  kind: 'line'
  stateId: number
  name: string | null
  accept: boolean
  ruleIndex: number | null
  text: string | null
  /** Whether the rule has a condition, on every line of it; `condition` is on the line that shows it. */
  conditioned: boolean
  condition: string | null
  /** What the line shows of the rule's writes and moves, `''` for none. */
  does: string
  next: number | null
}

/** How a symbolic machine's rules are laid out: a line for each rule, or a line for each part of one. */
export type RuleForm = NonNullable<TmDisplay['rules']>

/** The rows from `first` to `last`, both in it. */
export type RowSpan = { readonly first: number; readonly last: number }

/**
 * A prefix-sum index over `TmProgram`, and the resolution of a row number across it.
 *
 * NOT A FLATTENED ARRAY, AND THE MEASUREMENT IS WHY. `list60` is 33,699 states and 94,182 rules —
 * 127,881 rows (design §3.1) — so materializing one object per row is 12-25 MB to hold a list of which
 * ~40 are on screen, duplicating fields the `TmProgram` is already holding. `rowStart` is one `Int32Array`
 * of 33,699 entries instead: 135 KB, and a row resolves by binary search and a walk of its one state's rules.
 *
 * BUILT ONCE PER COMPILE AND FORM, never per step. Only the highlight moves.
 */
export class StateIndex {
  #program: TmProgram
  /** `null` for a unary or binary machine, whose rows are a state's name and then its rules. */
  #form: RuleForm | null
  /** `#rowStart[s]` is the first row of state `s`. */
  #rowStart: Int32Array
  #rowCount: number

  constructor(program: TmProgram, form: RuleForm = 'compact') {
    this.#program = program
    this.#form = program.symbolic === null ? null : form
    this.#rowStart = new Int32Array(program.states.length)
    let acc = 0
    for (const [s, { rules }] of program.states.entries()) {
      this.#rowStart[s] = acc
      const lines = rules.reduce((sum, rule) => sum + this.#linesOf(rule), 0)
      acc += this.#form === null ? 1 + lines : Math.max(1, lines)
    }
    this.#rowCount = acc
  }

  get rowCount(): number {
    return this.#rowCount
  }

  rowOfState(s: number): number {
    return this.#rowStart[s] ?? 0
  }

  /** Every row of state `s`, or `null` for an id past the end, which a clamp would answer with the first state's. */
  rowsOfState(s: number): RowSpan | null {
    const first = this.#rowStart[s]
    return first === undefined ? null : { first, last: (this.#rowStart[s + 1] ?? this.#rowCount) - 1 }
  }

  /** Every row of rule `r` of state `s`, or `null` where there is no such rule. */
  rowsOfRule(s: number, r: number): RowSpan | null {
    const rules = this.#program.states[s]?.rules ?? []
    const rule = rules[r]
    if (rule === undefined) return null
    const before = rules.slice(0, r).reduce((sum, each) => sum + this.#linesOf(each), this.#form === null ? 1 : 0)
    const first = this.rowOfState(s) + before
    return { first, last: first + this.#linesOf(rule) - 1 }
  }

  /** The first row here of what `row`, from an index over the same program in the other form, belongs to. */
  rowLike(row: Row): number {
    if (row.kind === 'state') return this.rowOfState(row.id)
    const rule = row.ruleIndex === null ? null : this.rowsOfRule(row.stateId, row.ruleIndex)
    return rule?.first ?? this.rowOfState(row.stateId)
  }

  /** The row at `i`, or `null` when `i` is outside the table. Never clamps — a clamp would draw a real row for a bad index. */
  row(i: number): Row | null {
    if (i < 0 || i >= this.#rowCount) return null
    const s = this.#stateAt(i)
    const at = i - this.rowOfState(s)
    const state = this.#program.states[s]
    if (state === undefined) return null
    if (this.#form !== null) return this.#line(s, state, at)
    if (at === 0) return { kind: 'state', id: s, name: state.name, accept: state.accept }
    const r = state.rules[at - 1]
    return r === undefined || 'text' in r ? null : { kind: 'rule', stateId: s, ruleIndex: at - 1, ...r }
  }

  /** Line `at` of the state `s`. */
  #line(s: number, state: StateView, at: number): LineRow {
    const line = { kind: 'line', stateId: s, name: at === 0 ? state.name : null, accept: state.accept } as const
    let first = 0
    for (const [ruleIndex, rule] of state.rules.entries()) {
      const own = at - first
      const lines = this.#linesOf(rule)
      first += lines
      if (own >= lines || !('text' in rule)) continue
      const { parts, text, next } = rule
      // THE CORE PUTS A RULE'S CONDITION FIRST, and no write or move starts with its keyword.
      const conditioned = parts[0]?.startsWith('if ') ?? false
      const condition = conditioned && own === 0 ? (parts[0] ?? null) : null
      const shown = this.#form === 'split' ? parts.slice(own, own + 1) : parts
      return {
        ...line,
        ruleIndex,
        text: own === 0 ? text : null,
        conditioned,
        condition,
        does: shown.slice(condition === null ? 0 : 1).join(', '),
        next: own === lines - 1 ? next : null,
      }
    }
    return { ...line, ruleIndex: null, text: null, conditioned: false, condition: null, does: '', next: null }
  }

  /** How many rows `rule` takes. */
  #linesOf(rule: RuleView): number {
    return this.#form === 'split' && 'text' in rule ? Math.max(1, rule.parts.length) : 1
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
 * Which rows the current frame highlights: the current state's first, and every row of the next rule.
 *
 * `rule` is `null` when `frame.rule` is — at an accept state, at `halt`, or stuck. That is a real answer about the
 * run rather than a missing one.
 */
export function highlight(index: StateIndex, frame: TmState | null): { stateRow: number; rule: RowSpan | null } | null {
  if (frame === null) return null
  const rule = frame.rule === null ? null : index.rowsOfRule(frame.state, frame.rule)
  return { stateRow: index.rowOfState(frame.state), rule }
}

/**
 * Every row a link highlights: all of each linked state's.
 *
 * A SET RATHER THAN A RANGE, because a node's state block is not contiguous — `node_to_tm` collects
 * whichever states a lowering emitted for one construct, and a lowering interleaves constructs. The
 * set is built once per link, not per draw: a per-row scan over the block would be O(visible x block)
 * on every scroll.
 */
export function linkedRows(index: StateIndex, states: number[]): Set<number> {
  const out = new Set<number>()
  for (const s of states) {
    const rows = index.rowsOfState(s)
    if (rows === null) continue
    for (let i = rows.first; i <= rows.last; i += 1) out.add(i)
  }
  return out
}

/** The first of a link's `rows`, in no order of theirs, or `null` for none: what a scroll to the link shows. */
export function firstRow(rows: Iterable<number>): number | null {
  let first: number | null = null
  for (const row of rows) if (first === null || row < first) first = row
  return first
}

/**
 * Which rows the RUNNING FOCUS marks: the first row of each state in `states`, the one with its name, and no other.
 *
 * ONE ROW, UNLIKE `linkedRows`'S FULL BLOCK — this is the one place the two diverge. The pin is a
 * click, a deliberate "look here" that earns the full block, rules included, because a user asked to
 * inspect it. The running focus moves every δ-step instead — `player.ts`'s `createPlayer` repaints on
 * every animation frame while a leg plays — and repainting dozens of rule rows on every frame is a
 * flicker nobody asked for.
 *
 * EMPTY IS THE COMMON CASE, NOT AN EDGE ONE. A construct with no TM block is routine, not rare
 * (`link-status.ts`'s doc gives the share across the demo corpus).
 */
export function focusedRows(index: StateIndex, states: number[]): Set<number> {
  return new Set(states.flatMap((s) => index.rowsOfState(s)?.first ?? []))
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
 * How far, in the page's pixels, a `scrollTop` can land from the one written: the browser puts it on the nearest pixel
 * of the screen, which at the least zoom is 4 of the page's, and rounds the end of the scroll range as well. **A ROW CUT
 * BY NO MORE THAN THIS IS WHOLE** where the active row is kept to the rows in view: a key scrolls the next row in, and a
 * draw that found it cut would put the active row back, so the key would go no further.
 */
export const SCROLL_SLACK = 4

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
 * `scrollLeft` for a box that follows sideways (`axis` `left`, a tape row whose cells have no names).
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
