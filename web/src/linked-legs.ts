import type { AsmPane } from './asm-pane'
import type { ClifPane } from './clif-pane'
import { type LegKey, rxmKeyOf } from './flag-keys'
import type { Link, LinkIndex, Pin } from './link'
import type { LinkWiring } from './link-wiring'
import type { LlvmPane } from './llvm-pane'
import type { LegOf, PaneEntry, ViewKind } from './panes'
import type { Leg, LegFrame } from './protocol'
import type { RxmPane } from './rxm-pane'
import type { TmPane } from './tm-pane'

/**
 * A kind of view a link reaches through its rows. **λ IS NOT ONE**: a `Link` has no λ column, because the λ view finds
 * a construct's nodes in the tree it draws, at whatever step is on screen. **`llvm` IS ONE THOUGH IT IS NO LEG**: its
 * rows name rxm pcs as the clif view's do, and its view binds the rxm leg.
 */
export type LinkedLeg = Exclude<Leg, 'lambda'> | 'llvm'

/** What a link asks of a linked leg's view. `LINKED` returns each view class as this, so `tsc` checks the class. */
export type LinkedPane = {
  setLink(rows: number[], scrollTo: boolean): void
  setFocus(rows: number[]): void
  /**
   * Whether the frame the next `render` draws is the run's result, which the view marks: `result-mark.ts`'s decision,
   * made by `draw.ts` before that `render`. `littleEndian` says the run's fields read least significant digit first
   * (`result-mark.ts`'s `BINARY`), which the TM view says beside its mark; the rxm and clif views take `on` alone.
   */
  setResult(on: boolean, littleEndian: boolean): void
}

/**
 * Each linked leg's part in a link: its rows of the `Link`, its view, what a click on one of its rows does, the
 * construct its running frame belongs to, and its words on the status line. `rows` is given the pin too, `null` for a
 * running focus, which has none. `click.event` names the `PaneEvents` member its view calls with a row; `link` is that
 * row's gesture, a row that names no instruction being `null`. `emits` names what a construct can emit none of, and
 * `here` says the leg's running focus is on the pinned construct; `null` for a leg each never names.
 *
 * **THE ENTRIES' ORDER IS THE STATUS LINE'S CLAUSE ORDER** (`link-status.ts`'s `linkStatus`), so swapping two changes
 * what a user reads.
 *
 * `pane` CASTS BECAUSE `PaneEntry` TYPES A VIEW ONLY BY ITS FRAMES. The caller passes an entry of this kind.
 */
const pinPc = (pin: Pin | null, targetRxmKey: LegKey, ...origins: readonly Pin['origin'][]): number[] | null =>
  pin?.pc !== undefined && pin.rxmKey === targetRxmKey && origins.includes(pin.origin) ? [pin.pc] : null

const instrFocusNode = (f: { readonly pc: number | null }, index: LinkIndex, slotKey: LegKey): number | null => {
  const rxmKey = rxmKeyOf(slotKey)
  return f.pc === null || rxmKey === null ? null : index.nodeForInstr(rxmKey, f.pc)
}

export const LINKED: {
  readonly [K in LinkedLeg]: {
    rows(l: Link, pin: Pin | null, targetRxmKey: LegKey): number[]
    pane(p: PaneEntry<ViewKind>): LinkedPane
    click: { readonly event: 'linkInstr' | 'linkState'; link(w: LinkWiring, row: number | null, slotKey: LegKey): void }
    /** The construct the leg's running frame belongs to, `null` for a frame no construct owns. */
    focusNode(frame: LegFrame[LegOf<K>], index: LinkIndex, slotKey: LegKey): number | null
    emits: string | null
    here: string | null
  }
} = {
  rxm: {
    // A pin from a lowered row of the same rxm lowering names one instruction; any other pin names the whole construct.
    rows: (l, pin, targetRxmKey) => pinPc(pin, targetRxmKey, 'clif', 'asm', 'llvm') ?? l.instrs,
    pane: (p) => p.pane as unknown as RxmPane,
    click: {
      event: 'linkInstr',
      link: (w, pc, slotKey) => {
        const rxmKey = rxmKeyOf(slotKey)
        if (rxmKey !== null) w.linkInstr(pc, 'rxm', rxmKey)
      },
    },
    focusNode: (f) => f.source_node,
    emits: 'instructions',
    /**
     * The clause said while the rxm leg's running focus — the construct its CURRENT instruction belongs to,
     * `RxmState.source_node` — names this same pinned construct right now: TM's `here` one leg over (spec §6.6). The
     * rxm view marks its focus rows beside its linked ones, so unlike the TM table's this is not the leg's only signal,
     * but it is the only one a user watching another view hears of.
     */
    here: 'the rxm run is here right now',
  },
  tm: {
    rows: (l) => l.states,
    pane: (p) => p.pane as unknown as TmPane,
    click: {
      event: 'linkState',
      link: (w, id, slotKey) => {
        if (!w.linkable || w.index === null) return
        w.setLinkTo(id === null ? null : w.index.nodeForState(slotKey, id), 'tm')
      },
    },
    focusNode: (f) => f.source_node,
    emits: 'machine states',
    /**
     * The clause said while the TM leg's running focus — the construct its CURRENT δ-step belongs to,
     * `TmState.source_node` — names this SAME pinned construct right now (`link.ts`'s
     * `isCoincident`). "The moment the app exists to show" (`2026-08-10-plan5c-dual-focus-design.md`
     * §4.3), and worth a word here because THE δ-TABLE HAS NO MARK OF ITS OWN FOR IT.
     * A `.state-row` both `.is-linked` and `.is-focus` shows the two marks at once, the pin's ground and
     * dashed edge and the focus's line under the state's name, or the strong mark on the current state's,
     * but not a third that says they are one construct, as the source pane's `.is-focus-coincident` does.
     * `TmPane.setFocus` never scrolls either, so the row can be off-screen entirely. THIS LINE IS THEREFORE
     * THE TM LEG'S ONE SIGNAL THAT NAMES THE COINCIDENCE — which is more weight than a status line usually
     * carries, and the reason to think twice before dropping it.
     *
     * `#link-status` IS A PLAIN `<div>` THAT ANNOUNCES NOTHING TO A SCREEN READER. This is its
     * SECOND live-updating job (its first is the pin's own answer, in `link-status.ts`'s `linkStatus`) — both are
     * deferred to this project's accessibility pass rather than fixed here; see the roadmap's deferred-a11y list.
     */
    here: 'the machine is here right now',
  },
  clif: {
    /**
     * RXM PCS, WHICH THE CLIF VIEW MAPS TO THE ROWS WHOSE SRCLOC EACH IS. A pin from an instruction row of the same
     * rxm lowering names one instruction, so the view marks that instruction's rows and not the rows of its construct's
     * other instructions; a construct pinned elsewhere, from another rxm lowering, or as a running focus marks all of them.
     */
    rows: (l, pin, targetRxmKey) => pinPc(pin, targetRxmKey, 'rxm', 'clif', 'asm', 'llvm') ?? l.instrs,
    pane: (p) => p.pane as unknown as ClifPane,
    click: {
      event: 'linkInstr',
      link: (w, pc, slotKey) => {
        const rxmKey = rxmKeyOf(slotKey)
        if (rxmKey !== null) w.linkInstr(pc, 'clif', rxmKey)
      },
    },
    focusNode: instrFocusNode,
    /**
     * NEVER NAMED: an optimizer's merge leaves some rxm instructions no CLIF row, which is expected and needs no
     * message (CLIF view design §4, *Links*), and a construct with no instruction is already said to emit none.
     */
    emits: null,
    /** The rxm leg's `here`, one lowering further on: the clause a user watching another view hears of the CLIF run. */
    here: 'the clif run is here right now',
  },
  asm: {
    rows: (l, pin, targetRxmKey) => pinPc(pin, targetRxmKey, 'rxm', 'clif', 'asm', 'llvm') ?? l.instrs,
    pane: (p) => p.pane as unknown as AsmPane,
    click: {
      event: 'linkInstr',
      link: (w, pc, slotKey) => {
        const rxmKey = rxmKeyOf(slotKey)
        if (rxmKey !== null) w.linkInstr(pc, 'asm', rxmKey)
      },
    },
    focusNode: instrFocusNode,
    emits: null,
    here: 'the asm run is here right now',
  },
  llvm: {
    /**
     * RXM PCS, WHICH THE LLVM VIEW MAPS TO THE ROWS OF EACH (LLVM IR view design §4, *Links*), as the clif view's
     * entry does: a pin from an instruction row of the same rxm lowering names one instruction, and any other pin, or a
     * running focus, names a construct's.
     */
    rows: (l, pin, targetRxmKey) => pinPc(pin, targetRxmKey, 'rxm', 'clif', 'asm', 'llvm') ?? l.instrs,
    pane: (p) => p.pane as unknown as LlvmPane,
    click: {
      event: 'linkInstr',
      link: (w, pc, slotKey) => {
        const rxmKey = rxmKeyOf(slotKey)
        if (rxmKey !== null) w.linkInstr(pc, 'llvm', rxmKey)
      },
    },
    /** The rxm leg's, whose frames the view draws. */
    focusNode: (f) => f.source_node,
    /** NEVER NAMED: a construct has llvm lines exactly when it has rxm instructions, which rxm's clause says. */
    emits: null,
    /**
     * **RXM'S CLAUSE SPEAKS FOR THIS VIEW**: the view draws the rxm run, so its running focus is rxm's, and a clause of
     * its own would say rxm's again; `link-status.ts` says rxm's while either focus is on the pin.
     */
    here: null,
  },
}

/** The linked legs in `LINKED`'s order, read off its keys so that the list cannot lack a leg the table has. */
export const LINKED_LEGS: readonly LinkedLeg[] = Object.keys(LINKED) as LinkedLeg[]

/** A table with one entry per linked leg, each entry `value(leg)`: `legs.ts`'s `perLeg`, over `LINKED_LEGS`. */
export function perLinkedLeg<T>(value: (leg: LinkedLeg) => T): Record<LinkedLeg, T> {
  return Object.fromEntries(LINKED_LEGS.map((leg) => [leg, value(leg)])) as Record<LinkedLeg, T>
}

/** Whether a view of `kind` is one a link reaches through its rows. **ASKED OF THE KIND**, not of the leg it binds. */
export function isLinkedLeg(kind: ViewKind): kind is LinkedLeg {
  return kind in LINKED
}
