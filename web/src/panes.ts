import { LEG_NAME } from './legs'
import type { Leg, LegFrame } from './protocol'
import type { PaneSlot, PaneView } from './sessions'

/** A leaf's stable identity — the key shared by the layout tree, the DOM and persistence. */
export type LeafId = string

/**
 * What a leaf renders: the source, or one of the views.
 *
 * NOT JUST A `Leg`, BECAUSE `'source'` IS NOT ONE. The source pane renders an editor rather than a leg's
 * frames, so a `Leg`-typed field could not name it. **EVERY LEG IS A KIND**, so a new leg asks each table keyed
 * by kind for its entry. A pane kind that is not a leg extends this union, and `Leg` stays as it is.
 */
export type PaneKind = 'source' | ViewKind

/**
 * What a view renders: a leg, or `llvm`, which lists the module the LLVM backend builds and draws the rxm leg's frames
 * (the LLVM IR view design §3.1). **A KIND IS NOT ITS LEG**: an `llvm` view binds the rxm leg, so its steps, history
 * and position are rxm's, yet it is no rxm view, and a reader that asks for rxm views must never be handed one.
 */
export type ViewKind = Leg | 'llvm'

/** The leg a view of kind `K` binds: its own for a leg, rxm for `llvm`. */
export type LegOf<K extends ViewKind> = K extends 'llvm' ? 'rxm' : K

/**
 * The leg each kind of view binds, `LegOf` as a value. **A MAPPED TYPE**, so a kind with no leg is a type error here.
 */
export const VIEW_LEG: { readonly [K in ViewKind]: LegOf<K> } = {
  lambda: 'lambda',
  rxm: 'rxm',
  tm: 'tm',
  clif: 'clif',
  asm: 'asm',
  llvm: 'rxm',
}

/**
 * Every kind of view: `LEGS`' order, then `llvm`. Read off `VIEW_LEG`'s keys, `LEGS`' idiom, so the list cannot lack
 * a kind. The linked legs are listed in this order (`linked-legs.ts`); a view's menus are in `MENU_ORDER`'s.
 */
export const VIEW_KINDS: readonly ViewKind[] = Object.keys(VIEW_LEG) as ViewKind[]

/**
 * The kinds of view in the order a view's title menu and its split's choices present them (`view-header.ts`): λ, rxm
 * and TM in `LEGS`' order, then CLIF, llvm and asm in the order the header's toggles give them (`layout.ts`'s
 * `HEADER_ORDER`).
 *
 * **ITS OWN LIST, AND NOT `VIEW_KINDS`**, as the header's order is not `KIND_ORDER`: moving what a reader is shown must
 * not move the linked legs, which are listed in `VIEW_KINDS`' order.
 *
 * **KEYED BY `ViewKind` AND THEN LISTED**, as `HEADER_ORDER` is: a kind left out is a type error here.
 */
export const MENU_ORDER: readonly ViewKind[] = Object.keys({
  lambda: 0,
  rxm: 0,
  tm: 0,
  clif: 0,
  llvm: 0,
  asm: 0,
} satisfies Record<ViewKind, 0>) as ViewKind[]

/**
 * Each kind of view's name as a user reads it, in its title and its title's menu: its leg's `LEG_NAME`, and for `llvm`
 * the toggle's word, lowercase as `clif` is.
 */
export const VIEW_NAME: Readonly<Record<ViewKind, string>> = { ...LEG_NAME, llvm: 'llvm' }

/** One item of a view's title menu: a kind, its name, and whether it is the view's own. */
export type TitleChoice = { readonly kind: ViewKind; readonly name: string; readonly current: boolean }

/**
 * A view of `kind`'s title menu: every kind in `MENU_ORDER`, each by its `VIEW_NAME`, `kind`'s marked current. Every
 * view offers every kind, because the page's one session records every leg.
 */
export const titleChoices = (kind: ViewKind): readonly TitleChoice[] =>
  MENU_ORDER.map((k) => ({ kind: k, name: VIEW_NAME[k], current: k === kind }))

/**
 * The kinds a split of a view of `kind` offers: `kind` first, as another view of this, then the rest in `MENU_ORDER`.
 * **THE VIEW'S OWN KIND STAYS FIRST WHEREVER `MENU_ORDER` PUTS IT**, and the menu focuses it when it opens.
 */
export const splitKinds = (kind: ViewKind): readonly ViewKind[] => [kind, ...MENU_ORDER.filter((k) => k !== kind)]

/**
 * The panels a view of each kind reads back from a stored workspace, by the name `data-panel` and `Panels` know them
 * by.
 */
export const LEG_PANELS = {
  lambda: ['map'],
  rxm: ['listing', 'registers', 'stack', 'heap'],
  tm: ['rules', 'diagram'],
  clif: ['listing', 'values', 'stack', 'heap'],
  asm: ['listing', 'registers', 'stack', 'heap'],
  llvm: ['listing'],
} as const satisfies { readonly [K in ViewKind]: readonly string[] }

/**
 * What `open` has stored for each of `names`. **A NAME WITH NOTHING STORED IS LEFT OUT, NOT PASSED AS `undefined`**, so
 * the view's own default for that panel stands.
 */
export function storedPanels<N extends string>(
  names: readonly N[],
  open: (name: N) => boolean | undefined,
): Partial<Record<N, boolean>> {
  const stored: Partial<Record<N, boolean>> = {}
  for (const name of names) {
    const isOpen = open(name)
    if (isOpen !== undefined) stored[name] = isOpen
  }
  return stored
}

/**
 * One live pane: its leaf identity, what it renders, the slot that resolves its leg, the view
 * itself and the element it is mounted in.
 *
 * PARAMETERISED BY THE KIND, so `of('lambda')` yields entries whose `kind` is `'lambda'`, whose `pane` is a
 * `PaneView<LambdaState>` and whose `slot` is a `PaneSlot<'lambda'>` — the property `PaneSlot<K>` exists to protect
 * (its own doc in `sessions.ts`), carried through the collection rather than lost at its boundary. **THE SLOT IS ON
 * THE KIND'S LEG**, so an `llvm` entry holds a `PaneSlot<'rxm'>` and a view of `RxmState` frames.
 */
export type PaneEntry<K extends ViewKind> = {
  readonly id: LeafId
  readonly kind: K
  readonly slot: PaneSlot<LegOf<K>>
  readonly pane: PaneView<LegFrame[LegOf<K>]>
  readonly host: HTMLElement
}

/**
 * THE PANE COLLECTION.
 *
 * The question a reply handler asks of it is "which panes should this reply repaint", and the answer is the kind of
 * view it repaints: `of`. The cost is a linear scan of a collection whose size is the number of panes on screen.
 *
 * INSERTION ORDER IS ITERATION ORDER: it falls out without a comparator that would have to invent a rank.
 */
export class PaneCollection {
  #entries = new Map<LeafId, PaneEntry<ViewKind>>()
  /**
   * The panes the user has focused, most recent first, each once — `markActive`'s record.
   *
   * **AN ORDER, NOT THE LAST PANE PER KIND**, because a reader may refuse the last one: the running focuses take the
   * most recently focused view the tree on screen holds, and when the view focused last is kept only in a remembered
   * arrangement the answer is the one focused before it. A last-per-kind map could only fall back to insertion order
   * there.
   */
  #recent: LeafId[] = []

  get size(): number {
    return this.#entries.size
  }

  /**
   * Register a pane.
   *
   * THROWS ON AN ID ALREADY HELD. A pane owns
   * a mounted DOM subtree, so replacing one silently would strand an element nothing can reach.
   *
   * **ONE KIND'S ENTRY, NOT `PaneEntry<ViewKind>`**, so a kind that is not its pane's is a type error here: a generic
   * `K` would be inferred as both kinds. `pane-host.ts`'s `seedPane` picks a view's seed by its entry's kind.
   */
  add(entry: { [K in ViewKind]: PaneEntry<K> }[ViewKind]): void {
    if (this.#entries.has(entry.id)) throw new Error(`pane is already in the collection: ${entry.id}`)
    this.#entries.set(entry.id, entry as PaneEntry<ViewKind>)
  }

  /**
   * Forget `id`. Idempotent: a second call asks for a state already true.
   *
   * Its place in the focus order goes with it, so the order holds only panes that exist: a pane rebuilt under the
   * same id — a kind change, a reset — is focused afresh before it is anyone's answer.
   */
  remove(id: LeafId): void {
    this.#entries.delete(id)
    this.#recent = this.#recent.filter((r) => r !== id)
  }

  get(id: LeafId): PaneEntry<ViewKind> | undefined {
    return this.#entries.get(id)
  }

  /**
   * Every view of `kind`, in insertion order. **BY THE ENTRY'S KIND, NOT ITS SLOT'S LEG**: an `llvm` view binds the
   * rxm leg, and a reader of `of('rxm')` takes each entry as an rxm view, its pane an `RxmPane`.
   */
  of<K extends ViewKind>(kind: K): PaneEntry<K>[] {
    const out: PaneEntry<K>[] = []
    for (const e of this.#entries.values()) {
      if (e.kind === kind) out.push(e as PaneEntry<K>)
    }
    return out
  }

  /**
   * Record that `id`'s pane is the one the user is working in.
   *
   * IT TAKES A `LeafId` AND NO KIND, WHICH IS WHAT KEEPS THIS MODULE FREE OF THE DOM. The caller is a
   * `focusin` listener in `pane-host.ts` and knows only which host fired; the collection already holds the
   * entry that says which kind that is, and `active` reads it when it is asked, so asking the caller would be
   * asking it to carry a fact this class owns.
   *
   * AN UNKNOWN ID IS IGNORED RATHER THAN THROWN ON. Focus can land in a host whose entry has already
   * been removed — a close repaints and moves focus in the same tick — and that is a race, not a
   * wiring bug.
   */
  markActive(id: LeafId): void {
    if (!this.#entries.has(id)) return
    this.#recent = [id, ...this.#recent.filter((r) => r !== id)]
  }

  /**
   * The view of `kind` whose state the app's shared surfaces should describe: of the views of `kind` that
   * `accept` admits, the one the user focused most recently, else the first in insertion order, else `undefined`.
   *
   * It answers which pane's state should win once several disagree. Its consumer is `draw.ts`, whose running
   * focuses drive the ONE source editor's focus mark and each machine view's, so with several views of a kind it
   * needs a pane the user can CHOOSE, and clicking into one is that choice.
   *
   * PER KIND RATHER THAN ONE GLOBAL ACTIVE PANE. Clicking into the source editor must not blank out
   * which λ pane is being described; the source editor is of no view kind.
   *
   * THE KIND IS RE-CHECKED RATHER THAN TRUSTED, AND THAT IS THE KIND CHANGE RATHER THAN DEFENSIVE
   * STYLE. `markActive` may have recorded `pane-3` while it was a λ pane, and `pane-3` may be a TM pane now;
   * it answers for the kind it has.
   *
   * **`accept` IS WHAT A READER REFUSES, AND THE RUNNING FOCUSES REFUSE A VIEW THE TREE ON SCREEN DOES NOT HOLD.** A
   * view kept alive in an arrangement the workspace remembers is no one's to watch (the view layouts spec §5), so
   * `draw.ts` asks for the most recently focused view on screen or on a Stage tab, and passes over one focused last
   * before its arrangement was put away. With no `accept`, every view of the kind is admitted.
   *
   * A KIND WITH NO ADMITTED VIEW ANSWERS `undefined` RATHER THAN A THROW: a kind with none is a state, not a
   * wiring bug.
   */
  active<K extends ViewKind>(kind: K, accept: (e: PaneEntry<K>) => boolean = () => true): PaneEntry<K> | undefined {
    const admitted = (e: PaneEntry<ViewKind> | undefined): PaneEntry<K> | undefined =>
      e !== undefined && e.kind === kind && accept(e as PaneEntry<K>) ? (e as PaneEntry<K>) : undefined
    for (const id of this.#recent) {
      const e = admitted(this.#entries.get(id))
      if (e !== undefined) return e
    }
    for (const e of this.#entries.values()) {
      const hit = admitted(e)
      if (hit !== undefined) return hit
    }
    return undefined
  }

  /**
   * `active(kind)` among the panes `onPage` says are on the page: the one focused most recently, else the first of
   * them, else `undefined`.
   *
   * **A READER OF A VIEW'S OWN STATE ASKS THIS, NOT `active`.** In Stage one host is on the page and the
   * rest are off it, and selecting a tab records the focused leaf without marking a pane active, so
   * `active(kind)` can name a hidden pane. `draw()` hands a pin and a tree only to views on the page, so a
   * hidden λ view's `linkState` would answer for an earlier pin: the λ link clause asks this. `undefined` is the
   * link clause's honest absence: no λ view on screen, so no term to explain.
   *
   * **A READER OF A LEG'S LIVE HISTORY ASKS `active`.** The running focuses read the leg a pane is
   * bound to, which is current whether or not the pane is drawn, and part 2's spec §8 keeps the step bar
   * on "the last view that could" step — in Stage, a view off the page — so that leg can still move.
   *
   * `onPage` IS THE CALLER'S, which keeps the collection free of the DOM: the app passes the `onPage`
   * below, and a node test passes its own.
   */
  shown<K extends ViewKind>(kind: K, onPage: (e: PaneEntry<K>) => boolean): PaneEntry<K> | undefined {
    return this.active(kind, onPage)
  }

  all(): PaneEntry<ViewKind>[] {
    return [...this.#entries.values()]
  }
}

/**
 * Whether a pane is on the page — `PaneCollection.shown`'s test as the app runs it. In Stage every host but
 * the shown one is kept off the page (`pane-host.ts`). A free function rather than a method, so the
 * collection itself never reads the DOM.
 */
export function onPage(e: { readonly host: HTMLElement }): boolean {
  return e.host.isConnected
}
