// `WITHIN` RENDERS AS A HIGHLIGHT, same as `Exact`, just visibly weaker (see `reduce.rs`'s `Owner` doc for what
// `Within` claims). The design's M2 threshold, fixed before any number existed, would have made it a status line
// instead if the median `Within` span exceeded 60% of program length on MORE THAN ONE corpus program; it did not
// trip (the `PLAN 5c CLOSES` entry of `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` has the tables).
// See `draw.ts`'s `createDraw` for the wiring and `style.css`'s `.is-focus-within` for the weaker treatment.
import { type LegKey, rxmKeyOf } from './flag-keys'
import type { LeafId, ViewKind } from './panes'
import type { Cut, Owner, Span } from './types'
import { ownerNode } from './types'

/**
 * The link index as `compiled` carries it: one string, one nullable cut and nine core/λ typed arrays, which are
 * `baseLinkIndex(byteBudget)`'s, and one owner column per key for TM states and rxm instructions, which the worker adds.
 *
 * COLUMNAR BECAUSE THE OBJECT FORM DOES NOT FIT. `prog200` is 1.9 MB as arrays of objects against
 * ~689 KB this way, and the app rebuilds this on every 300 ms typing pause. See `lib.rs`'s `linkIndex`,
 * which crosses in the same columns, and design §4.1.
 */
export type LinkIndexWire = {
  lambdaText: string
  lambdaCut: Cut | null
  lambdaSpanStart: Uint32Array
  lambdaSpanEnd: Uint32Array
  lambdaSpanClass: Uint8Array
  lambdaNodeStart: Uint32Array
  lambdaNodeEnd: Uint32Array
  lambdaNodeId: Uint32Array
  sourceNodeStart: Uint32Array
  sourceNodeEnd: Uint32Array
  sourceNodeId: Uint32Array
  /** Per-`LegKey` TM state owners, `-1` for scaffolding states — `LinkIndex::tm_owner`. */
  tmOwners: Record<LegKey, Int32Array>
  /** Per-`LegKey` rxm instruction owners, `-1` for an instruction `defunc` minted — `LinkIndex::rxm_owner`. */
  rxmOwners: Record<LegKey, Int32Array>
}

/**
 * Where one Core node shows up: its source span, its machine states and its rxm instructions. Any may be absent,
 * each for its own reason. **NO λ LEG** (Plan 7 part 4 spec §5.4): the λ view finds a construct's nodes in the tree
 * it draws (`Tree.nodesLinkedTo`), at whatever step is on screen, where this index knows only step 0's text.
 */
export type Link = { source: Span | null; states: number[]; instrs: number[] }

/**
 * The smallest span containing `byteOffset`, as an index into the three parallel arrays, or `-1`.
 *
 * A LINEAR SCAN, DELIBERATELY, and the contrast with `state-table.ts` is the point. That file binary-
 * searches because it faces 127,881 rows; this faces at most a few hundred intervals, and they are
 * NESTED rather than disjoint, which makes a correct binary search subtler than the scan while buying
 * nothing measurable.
 *
 * Half-open, matching `Span`: `start` is inside and `end` is not. Ties on width cannot happen for
 * distinct nodes at distinct paths, and if two spans are identical the FIRST wins, matching the
 * "keep the first" rule `sourcemap::lambda_half` and `print_lambda_linked` both already apply.
 */
function innermost(start: Uint32Array, end: Uint32Array, byteOffset: number): number {
  if (byteOffset < 0) return -1
  let best = -1
  let bestWidth = Number.POSITIVE_INFINITY
  for (let i = 0; i < start.length; i += 1) {
    const s = start[i] as number
    const e = end[i] as number
    if (byteOffset < s || byteOffset >= e) continue
    const width = e - s
    if (width < bestWidth) {
      best = i
      bestWidth = width
    }
  }
  return best
}

/**
 * One compile's link index, and the three questions a click asks of it.
 *
 * EVERYTHING HERE IS SYNCHRONOUS AND ALLOCATION-LIGHT, which is the reason the index is shipped whole
 * rather than queried across the worker. The worker is measurably starved for seconds while recording
 * frames, and recording begins the instant a compile lands, which is exactly when a user reads the
 * result and clicks.
 *
 * **NOTHING HERE LINKS INTO THE λ VIEW (Plan 7 part 4 spec §5.4).** The view finds a construct's nodes in the tree
 * it draws, at whatever step it shows, so no caller gates a λ highlight on the play head. What this keeps of the λ
 * leg is step 0's text: `lambdaText`, the INITIAL term, which is `''` when the λ backend declined the program.
 */
export class LinkIndex {
  readonly lambdaText: string
  /**
   * Which limit cut `lambdaText`, or `null`. **NO READER IN THE APP** (Plan 7 part 4a, spec §5.4). It and
   * the wire field behind it are left in place, an open item rather than a decision.
   */
  readonly lambdaCut: Cut | null

  #w: Omit<LinkIndexWire, 'tmOwners' | 'rxmOwners'>
  /** Per-`LegKey` owner columns copied into maps so mutations never alter the wire object or hit `Object.prototype`. */
  #tmOwners: Map<LegKey, Int32Array>
  #rxmOwners: Map<LegKey, Int32Array>
  /** Per-`LegKey` `node -> ascending state ids`, derived on first ask and invalidated when that key's owner changes. */
  #states = new Map<LegKey, Map<number, number[]>>()
  /** Per-`LegKey` `node -> ascending instruction indices`, derived on first ask and invalidated per key as `#states`. */
  #instrs = new Map<LegKey, Map<number, number[]>>()

  constructor(wire: LinkIndexWire) {
    const { tmOwners, rxmOwners, ...base } = wire
    this.#w = base
    this.#tmOwners = new Map(Object.entries(tmOwners))
    this.#rxmOwners = new Map(Object.entries(rxmOwners))
    this.lambdaText = wire.lambdaText
    this.lambdaCut = wire.lambdaCut
  }

  /** Whether the run of `key`, an rxm or a TM run, has told what it owns, which is nothing where it was refused. */
  knows(key: LegKey): boolean {
    return this.#rxmOwners.has(key) || this.#tmOwners.has(key)
  }

  /** Replace or add the rxm instruction owner column for `rxmKey` and drop its cached inverted map. */
  setRxmOwner(rxmKey: LegKey, owner: Int32Array): void {
    this.#rxmOwners.set(rxmKey, owner)
    this.#instrs.delete(rxmKey)
  }

  /** Remove the rxm instruction owner column for `rxmKey` and drop its cached inverted map. */
  deleteRxmOwner(rxmKey: LegKey): void {
    this.#rxmOwners.delete(rxmKey)
    this.#instrs.delete(rxmKey)
  }

  /** Replace or add the TM state owner column for `tmKey` and drop its cached inverted map. */
  setTmOwner(tmKey: LegKey, owner: Int32Array): void {
    this.#tmOwners.set(tmKey, owner)
    this.#states.delete(tmKey)
  }

  /** Remove the TM state owner column for `tmKey` and drop its cached inverted map. */
  deleteTmOwner(tmKey: LegKey): void {
    this.#tmOwners.delete(tmKey)
    this.#states.delete(tmKey)
  }

  /** The source span of Core node `node`, or `null` when the index does not carry it. */
  sourceSpan(node: number): Span | null {
    return this.#spanOf(node)
  }

  /** The innermost source construct containing `byteOffset`, or `null`. No outward walk — see `linkFor`. */
  nodeAtSource(byteOffset: number): number | null {
    const i = innermost(this.#w.sourceNodeStart, this.#w.sourceNodeEnd, byteOffset)
    return i < 0 ? null : (this.#w.sourceNodeId[i] as number)
  }

  /** The Core node that produced state `stateId` under `tmKey`, or `null` for scaffolding, missing keys, or out-of-range ids. */
  nodeForState(tmKey: LegKey, stateId: number): number | null {
    const ownerCol = this.#tmOwners.get(tmKey)
    if (ownerCol === undefined || stateId < 0 || stateId >= ownerCol.length) return null
    const owner = ownerCol[stateId] as number
    return owner < 0 ? null : owner
  }

  /**
   * The Core node whose lowering under `rxmKey` emitted rxm instruction `pc`, or `null` for an instruction `defunc`
   * minted, a missing key, or an index past the program (Plan 7 part 5 spec §6.6) — `nodeForState`'s rule, over `#rxmOwners`.
   */
  nodeForInstr(rxmKey: LegKey, pc: number): number | null {
    const ownerCol = this.#rxmOwners.get(rxmKey)
    if (ownerCol === undefined || pc < 0 || pc >= ownerCol.length) return null
    const owner = ownerCol[pc] as number
    return owner < 0 ? null : owner
  }

  /** The ascending state ids billed to `node` under `tmKey`, or `[]` when `tmKey` has no owner column. */
  statesFor(tmKey: LegKey, node: number): number[] {
    const owner = this.#tmOwners.get(tmKey)
    return owner === undefined ? [] : this.#ownedBy(tmKey, node, owner, this.#states)
  }

  /** The ascending instruction indices billed to `node` under `rxmKey`, or `[]` when `rxmKey` has no owner column. */
  instrsFor(rxmKey: LegKey, node: number): number[] {
    const owner = this.#rxmOwners.get(rxmKey)
    return owner === undefined ? [] : this.#ownedBy(rxmKey, node, owner, this.#instrs)
  }

  /**
   * Where `node` shows up: its source span, its machine states under `keys.tmKey`, and its rxm instructions under
   * `keys.rxmKey`.
   *
   * NO OUTWARD WALK WHEN A LEG IS ABSENT. `sourcemap.rs` refuses to fall back to a surrounding block
   * and so does this: the walk from a transparent `let` goes Let -> Seq -> root, so "nearest enclosing
   * linkable node" would frequently mean highlighting the whole program. The TM leg is absent for a
   * substantial share of clickable nodes (`LambdaLinkState`'s doc in `link-status.ts` names which), so
   * reporting the absence is the common path and the caller must say so rather than show nothing.
   */
  linkFor(node: number, keys: { readonly rxmKey?: LegKey; readonly tmKey?: LegKey }): Link {
    return {
      source: this.#spanOf(node),
      states: keys.tmKey === undefined ? [] : this.statesFor(keys.tmKey, node),
      instrs: keys.rxmKey === undefined ? [] : this.instrsFor(keys.rxmKey, node),
    }
  }

  #spanOf(node: number): Span | null {
    const ids = this.#w.sourceNodeId
    const start = this.#w.sourceNodeStart
    const end = this.#w.sourceNodeEnd
    for (let i = 0; i < ids.length; i += 1) {
      if (ids[i] === node) return { start: start[i] as number, end: end[i] as number }
    }
    return null
  }

  /**
   * The ascending indices `owner` bills to `node` under `key` — a construct's states from `#tmOwners`, its
   * instructions from `#rxmOwners` — derived on first ask and kept in `byKey`.
   *
   * DERIVED, NOT SHIPPED. Shipping node -> states alongside state -> node would be a second
   * representation of one association with nothing checking the two came from one lowering — the
   * object `sourcemap.rs`'s module doc refuses to create, reintroduced at the boundary. The rxm column is the same
   * association one lowering earlier, and gets the same treatment rather than a second copy of the loop.
   */
  #ownedBy(key: LegKey, node: number, owner: Int32Array, byKey: Map<LegKey, Map<number, number[]>>): number[] {
    let cache = byKey.get(key)
    if (cache === undefined) {
      cache = new Map()
      byKey.set(key, cache)
    }
    const cached = cache.get(node)
    if (cached !== undefined) return cached
    const out: number[] = []
    for (let i = 0; i < owner.length; i += 1) {
      if (owner[i] === node) out.push(i)
    }
    cache.set(node, out)
    return out
  }
}

/** `runningFocus`'s return shape, named so `isCoincident` and callers can share it rather than re-typing it. */
export type Focus = { node: number; claim: 'exact' | 'within' }

/**
 * The construct a click set — `link-wiring.ts`'s `link` state, named so `isCoincident` can share the shape.
 *
 * `origin` IS THE SOURCE VIEW OR A KIND OF VIEW, AND IS TYPED FROM `ViewKind` RATHER THAN SPELLED OUT, so a new kind
 * can pin without this union being found and widened by hand — and `link-wiring.ts`'s `setLinkTo` takes
 * `Pin['origin']` less `InstrLeg` rather than spelling it a second time, so a pin from an instruction view cannot be
 * made without its `pc`. **A KIND, NOT A LEG**: an `llvm` view's pin is its own, though the view binds the rxm leg.
 *
 * `leaf` AND `from` ARE THE VIEW'S WHOSE ROW WAS CLICKED (`Clicked`), absent on a click in the source or a λ view.
 *
 * `pc` AND `rxmKey` ARE THE INSTRUCTION AND RXM PROGRAM A CLICK ON AN INSTRUCTION VIEW'S ROW NAMED. `pinAtInstr` is the
 * only code that writes them, so a `pc` is never matched against a view lowered under different flags.
 */
export type Pin = { node: number; origin: 'source' | ViewKind; pc?: number; rxmKey?: LegKey } & Partial<Clicked>

/** The view a row was clicked in: its leaf, which still names it on another run, and the run it showed then. */
export type Clicked = { readonly leaf: LeafId; readonly from: LegKey }

/** Where a click was made: what a `Pin` says of its view, which a click that pins nothing has too. */
export type Click = Pick<Pin, 'origin' | keyof Clicked>

/**
 * Whether `click` is not to scroll `view`: it shows the rows clicked in, which are not to move under the pointer, or it
 * is the view clicked in, which its new flags are to show where its run stands. **BY THE KIND TOO**: an `llvm` view and
 * an rxm one can be on one run, and each lists it in rows of its own.
 */
export const staysPut = (
  click: Click,
  view: { readonly id: LeafId; readonly kind: ViewKind; readonly slot: { readonly key: LegKey } },
): boolean => click.origin === view.kind && (click.from === view.slot.key || click.leaf === view.id)

/** The kinds of view whose rows are rxm instructions or name one, so whose pins carry its pc. */
export type InstrLeg = Extract<ViewKind, 'rxm' | 'clif' | 'asm' | 'llvm'>

/**
 * The pin a click on instruction `pc` in the view `clicked` makes, or `null` for an instruction with no owner: one
 * `defunc` minted, a run of no rxm program the index has, or a `pc` outside the program.
 */
export function pinAtInstr(index: LinkIndex, clicked: Clicked, pc: number, origin: InstrLeg): Pin | null {
  const rxmKey = rxmKeyOf(clicked.from)
  if (rxmKey === null) return null
  const node = index.nodeForInstr(rxmKey, pc)
  return node === null ? null : { node, origin, ...clicked, pc, rxmKey }
}

/**
 * The source construct the CURRENT β-step belongs to — the source pane's running focus — as a node
 * id and which claim it is, or `null` when `owner` names nothing or the index does not carry it.
 *
 * A MARKER, NOT A PIN. `owner` moves every β-step; `link` (the pin a click sets, `link-wiring.ts`'s
 * state) only moves on a click. They are different objects and this function knows nothing about
 * `link` at all — `draw.ts`'s `createDraw` is where the two are compared, for the one coincidence worth
 * its own treatment. See `reduce.rs`'s `Owner` doc for why `Exact` and `Within` stay two claims rather
 * than collapsing to one.
 *
 * NULL AGAINST A STALE `index`, exactly as a click is — `index` is `null` between a keystroke and the
 * next compile's `LinkIndex`, and resolving `owner`'s node id against spans from a program that no
 * longer exists is the silently-wrong answer this project refuses everywhere else. `index` can also be
 * non-null and still stale (the first keystroke after a compile shifts every span it holds without
 * clearing it) — `link-wiring.ts`'s `linkable` flag is what catches THAT case, and the caller must consult it
 * before calling in, the same way `linkAtSourceOffset` already does for clicks.
 */
export function runningFocus(index: LinkIndex | null, owner: Owner): Focus | null {
  if (index === null || owner === 'None') return null
  const node = ownerNode(owner)
  if (node === null) return null
  // The existence check IS a `sourceSpan` call — `#w`'s columnar arrays are private to the class, so a
  // free function outside it has no cheaper way to ask "does this index carry this node" than the
  // same walk `sourceSpan` already does. `draw.ts` calls `sourceSpan` again for the resolved span; see its
  // `createDraw` for why that second call is accepted rather than folded in here — this function's return
  // shape is fixed to `{ node, claim }`, with no span, so a caller that only wants to KNOW the claim
  // (not paint it) never pays for a span it does not need.
  if (index.sourceSpan(node) === null) return null
  return { node, claim: 'Exact' in owner ? 'exact' : 'within' }
}

/**
 * A machine leg's construct as an `Owner`, for feeding `runningFocus` — always `Exact`, never `Within`: a TM frame's
 * `source_node`, or the construct a CLIF frame's rxm instruction was emitted for (`linked-legs.ts`'s `focusNode`).
 *
 * NEITHER LEG HAS A `Within` CONCEPT. `Owner`'s three states describe what the λ leg's descent inherits — "the deepest
 * tagged node passed so far" (design §3.4) — and these are not that kind of answer at all: each is a fact the lowering
 * resolved once about the state or instruction the run is at, not one accumulated over a walk. A TM state or an
 * instruction either was emitted for a construct or it was not; there is no "somewhere inside it" for a machine to
 * report, so the ambiguity `Within` exists to carry never arises.
 */
export function sourceNodeOwner(sourceNode: number | null): Owner {
  return sourceNode === null ? 'None' : { Exact: sourceNode }
}

/**
 * Whether the pin (a click, `link-wiring.ts`'s `link`) and the running focus name the same construct —
 * "the moment the app exists to show" (`2026-08-10-plan5c-dual-focus-design.md` §4.3), given its own
 * treatment rather than left as two independently-coloured highlights landing on one span by accident.
 *
 * TRUE FOR A `Within` FOCUS TOO, DELIBERATELY. A weaker claim is still a true one about the pinned
 * construct: `Within` says the current step is happening SOMEWHERE INSIDE the pinned node, which is
 * still "the run is inside what you pinned" — not nothing. The renderer is the one place that reads
 * `claim` to draw `Exact` and `Within` differently (`draw.ts`'s `createDraw`, `style.css`'s
 * `.is-focus-exact`/`.is-focus-within`); coincidence itself asks a narrower question — do the two name
 * ONE node — and answering that does not require knowing which claim got there.
 */
export function isCoincident(pin: Pin | null, focus: Focus | null): boolean {
  return pin !== null && focus !== null && pin.node === focus.node
}
