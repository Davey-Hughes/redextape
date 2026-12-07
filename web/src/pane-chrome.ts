import type { AsmConfig } from './asm-view'
import type { FieldWidth } from './field-width'
import type { Shares } from './panel-stack'
import type { ViewKind } from './panes'
import type { ClifLoad, Listing, McTarget } from './protocol'
import type { ViewMove } from './view-header'
import type { AsmDisplay, ClifDisplay, LambdaDisplay, Speed, TmDisplay } from './workspace'

export type PaneEvents = {
  back(): void
  forward(): void
  /** `⏭`: runs the leg to its end or its step cap, the view following, and pressed again stops it where it got to. */
  toNewest(): void
  play(): void
  restart(): void
  extend(): void
  /**
   * The workspace's one playback speed, in steps a second — Plan 7 part 2 spec §8. REQUIRED, like `rebind`:
   * every view that steps shows it, and one global setting has no view that could lack it.
   */
  speed(): Speed
  /** Set the one speed; every step control on the page shows the change on the next draw. */
  setSpeed(s: Speed): void
  /**
   * The title's menu picked a kind for this view.
   *
   * REQUIRED, UNLIKE `linkState` AND `linkLambda` BELOW, and the difference is not stylistic. Those two
   * are absent on a pane that genuinely lacks the affordance — the λ pane has no δ-table to click, the
   * TM pane has no λ term — whereas every view has a title, and a pick of another kind that went nowhere would lie.
   *
   * WHAT A PICK DOES IS `pane-host.ts`'s TO SAY: a pick of the view's own kind changes nothing, and any other replaces
   * the view in place — `PaneSlot<K>`'s leg has no writer anywhere in the app, so following a pick across legs is the
   * replacement of a whole `PaneEntry` rather than a field write.
   */
  rebind(kind: ViewKind): void
  /**
   * One of this view's own panels was opened or closed — Plan 7 part 2 spec §3. `pane-host.ts` records it
   * per view in the workspace. OPTIONAL: a test builds a pane with only the handlers it drives, and `pane-host.ts`
   * gives every view this one.
   */
  panel?: (name: string, open: boolean) => void
  /** A boundary between this view's regions was moved, or put back: every share the view now holds (spec §11.4). */
  panelSizes?: (sizes: Shares) => void
  /** A λ view's display settings changed — recorded per view, as `panel` is. */
  display?: (d: LambdaDisplay) => void
  /** A TM view's display settings changed — `display`'s twin. */
  tmDisplay?: (d: TmDisplay) => void
  /** A CLIF view's display settings changed — `display`'s twin. */
  clifDisplay?: (d: ClifDisplay) => void
  /** An asm view's display settings changed — `clifDisplay`'s twin. */
  asmDisplay?: (d: AsmDisplay) => void
  /** Leg-wide asm configuration changed (`emitter`, `target`, `listing`). */
  asmConfig?: (c: AsmConfig) => void
  /** User showed hover/focus intent on an asm target radio in `AsmPane`. */
  asmIntent?: (target: McTarget) => void
  /** User clicked Retry on a failed `AsmPane` package load for `target`. */
  asmRetry?: (target: McTarget) => void
  /**
   * The program's one encoding, for a TM view's `⋯` to show and choose. **ONE FOR THE PROGRAM, AS THE WIDTH IS**, so a
   * choice in one TM view is every TM view's. OPTIONAL for `panel`'s reason: a TM view built without it offers none.
   */
  encoding?: ProgramEncoding
  /**
   * The program's one field width, which a TM view shows and sets in its header (`field-width.ts`).
   * OPTIONAL for `panel`'s reason: a TM view built without it has no width box.
   */
  fieldWidth?: FieldWidth
  /**
   * Where the page's `pkg-clif` load stands, for a CLIF view to say while it has no listing, and `retry`, which asks
   * for the shown listing again after a load that failed. OPTIONAL for `panel`'s reason.
   */
  clifLoad?: { state(): ClifLoad; retry(): void }
  /**
   * The program's LLVM IR module (`llvm-ir.ts`'s `LlvmIr`): where its worker's load stands, `want`, which fetches the
   * package and asks for the module, and `retry` after a failed load. OPTIONAL for `panel`'s reason: an llvm view
   * built without it says it is loading.
   */
  llvm?: { load(): ClifLoad; want(): void; retry(): void }
  /**
   * Why this view's leg cannot run, as its step bar says it, or `''` while nothing stops it. OPTIONAL for `panel`'s
   * reason.
   */
  legReason?: () => string
  /**
   * The program's one listing, which every CLIF view shows and switches on its bar, as a TM view does the width: the
   * listing now, and `choose`, which `main.ts` records and re-records the CLIF leg for. OPTIONAL for `panel`'s
   * reason: a CLIF view built without it has no switch.
   */
  clifListing?: { current(): Listing; choose(l: Listing): void }
  /** A state row was clicked. Absent on panes that have no table. */
  linkState?: (stateId: number) => void
  /**
   * An instruction row in the rxm or CLIF view's listing was clicked, or Enter pressed on it; `pc` is the rxm
   * instruction it names, `null` for a row that names none.
   */
  linkInstr?: (pc: number | null) => void
  /** A token in the λ view was clicked; `node` is the construct its node belongs to. */
  linkLambda?: (node: number) => void
  /**
   * This pane's split and close gestures.
   *
   * OPTIONAL, LIKE `linkState` AND UNLIKE `rebind`, and the same test applies: a pane has these handlers
   * when it has the affordance. A pane rendered outside a layout tree — which is every pane in
   * `view-title.test.ts` and in `tests/node/sessions.test.ts` — has no tree to split.
   *
   * `close` CARRIES NOTHING. A pane knows it was asked to close; it does not know its own `LeafId`, its
   * path in the tree, or whether it is the last leaf. `pane-host.ts` holds the tree and answers all
   * three, which keeps the pane classes free of the layout entirely.
   *
   * **THE TWO SPLITS CARRY A `PaneChoice`.** A split asks WHAT to create (`view-header.ts`'s `viewMenu`),
   * and the answer is a kind of view or the source pane, which is a fact about the pick rather
   * than about the tree. A handler learns nothing here about where in the tree it is, because the pane
   * does not know — what crosses is exactly what the pane's own menu produced.
   *
   * **THE `PaneChoice` IS REQUIRED.** `viewMenu` builds NO split control without `choices`, so a split
   * gesture and a pick are the same event. Left optional, every handler here and downstream would branch
   * forever on an `undefined` nothing can produce.
   */
  splitRow?: (choice: PaneChoice) => void
  splitColumn?: (choice: PaneChoice) => void
  close?: () => void
  /** This pane's move items, which carry no `LeafId` for `close`'s reason. */
  move?: ViewMove
}

/**
 * What a split is asked to create: a view of a kind, or the source pane when the tree has none.
 *
 * **`'source'` IS NOT A VIEW KIND**: the source pane is chrome around the one editor `main.ts` owns —
 * `pane-host.ts`'s `applyLayout` says so directly with `if (l.pane === 'source') continue` — so it has no `PaneSlot`.
 *
 * IT IS OFFERED ONLY WHILE NO SOURCE LEAF IS IN THE TREE (`viewMenu`'s `sourceAvailable`), because a
 * second source pane would be a second view of one editor rather than a second editor — and that is the
 * design's own reason source is refused a SPLIT (`layout.ts`'s `splitLeaf`). What this makes possible
 * is the way back: a closed source pane returns through any other pane's split menu, with the layout
 * the user built still standing, rather than only through `reset preset`.
 */
export type PaneChoice = { readonly kind: ViewKind | 'source' }

/**
 * What a split may be asked to create beyond the kinds, which are always on offer: whether the tree is currently
 * without a source leaf.
 *
 * NAMED, RATHER THAN INLINED AT EVERY SIGNATURE THAT CARRIES IT — `view-header.ts`'s `viewMenu` and
 * `PaneView.setLayoutControls` (`sessions.ts`), which is the per-frame push that fills it in: a shape crossing a
 * module boundary is worth a single spelling.
 */
export type SplitChoices = {
  readonly sourceAvailable: boolean
}

/** `PaneEvents.encoding`: the names in Rust's order, the one in force, and `choose`, which `main.ts` recompiles for. */
export type ProgramEncoding = { readonly names: readonly string[]; current(): string; choose(name: string): void }
