import { type Arrangements, liveLeaves, parseKey, treeKey } from './arrangements'
import { defaultLayout, type LayoutNode, leaves, MAX_TREE_LEAVES, parseTree, type Shape, SOURCE_LEAF } from './layout'
import type { LeafId } from './panes'
import type { Leg } from './protocol'
import {
  type AcceptsLine,
  DEFAULT_LINE,
  type FlagKind,
  isFlagKind,
  isTooLong,
  lineFromSettings,
  type OldSettings,
  setIn,
  withFlag,
} from './view-flags'

/**
 * THE WORKSPACE — everything persisted about how the page is arranged: the layout tree, the three
 * switches, the playback speed, which view has focus, and each view's panel state (Plan 7 part 2 spec §3).
 *
 * **ONE ENVELOPE UNDER THE KEY `redextape.layout`, AT VERSION 2.** `parseWorkspace` also reads version 1,
 * `{ version: 1, tree }` — the tree shape is the same, so a stored layout is migrated rather than reset. Any
 * other version is `null`, and the caller uses `defaultWorkspace()`.
 *
 * **`arrangements` IS A FIELD THAT MAY BE ABSENT** (the view layouts spec §4.2): the tree each
 * combination of views was last seen in, except the one on screen, which is `tree`. The version is 2 either way.
 *
 * **THE PRESET IS NOT STORED.** `presetOf` derives it from the switches, because a stored preset would be
 * a second copy of three values that could disagree with them.
 */

/** Where the step controls live: in each view's header, or once in a bar along the bottom. */
export type StepsSwitch = 'view' | 'bar'
/** How the views are drawn: tiled, or as one tabbed stage. */
export type ViewsSwitch = 'tiles' | 'stage'
/** How value and steps are shown: a one-line strip, or an inspector panel. */
export type ReadoutSwitch = 'strip' | 'inspector'

/** The three independent switches (spec §2 decision 2 of the umbrella). */
export type Switches = { readonly steps: StepsSwitch; readonly views: ViewsSwitch; readonly readout: ReadoutSwitch }

/**
 * The playback speed ladder, in steps a second (spec §8). Up to 60 the player takes at most one step per
 * animation frame; above it, several — `player.ts`'s `advance` is the arithmetic.
 */
export const SPEEDS = [1, 2, 4, 8, 15, 30, 60, 250, 1000, 5000] as const
export type Speed = (typeof SPEEDS)[number]
/** 8 steps a second. */
export const DEFAULT_SPEED: Speed = 8

export function isSpeed(v: unknown): v is Speed {
  return typeof v === 'number' && (SPEEDS as readonly number[]).includes(v)
}

export type Preset = 'explorer' | 'debugger' | 'stage'

/** Each preset is one corner of the switch cube (spec §4). */
export const PRESETS: Readonly<Record<Preset, Switches>> = {
  explorer: { steps: 'view', views: 'tiles', readout: 'strip' },
  debugger: { steps: 'bar', views: 'tiles', readout: 'inspector' },
  stage: { steps: 'bar', views: 'stage', readout: 'inspector' },
}

/** Which preset these switches are, or `null` for *custom*. */
export function presetOf(s: Switches): Preset | null {
  for (const name of Object.keys(PRESETS) as Preset[]) {
    const p = PRESETS[name]
    if (p.steps === s.steps && p.views === s.views && p.readout === s.readout) return name
  }
  return null
}

/** Per view, per panel name, whether the panel is open. Only a view's own panels live here — spec §3. */
export type Panels = Readonly<Record<LeafId, Readonly<Record<string, boolean>>>>

/** How a λ view draws its term (Plan 7 part 4, spec §5.1 and §6): its layout, its variables, its term map. */
export type LambdaDisplay = {
  readonly layout: 'code' | 'outline'
  readonly vars: 'names' | 'debruijn'
  readonly map: 'icicle' | 'minimap'
}

export const DEFAULT_DISPLAY: LambdaDisplay = { layout: 'code', vars: 'names', map: 'icicle' }

/** Each λ view's display settings, by leaf — a view with none stored draws with `DEFAULT_DISPLAY`. */
export type Displays = Readonly<Record<LeafId, LambdaDisplay>>

/**
 * How a TM view draws its state diagram (Plan 7 part 4, spec §8 and amendment 11), its level and the edges, and a
 * symbolic machine's rules (`state-table.ts`'s `RuleForm`), stored only once chosen and compact until then.
 */
export type TmDisplay = {
  readonly level: 'program' | 'local'
  readonly edges: 'arcs' | 'chips'
  readonly rules?: 'compact' | 'split'
}

export const DEFAULT_TM_DISPLAY: TmDisplay = { level: 'program', edges: 'arcs' }

/** Each TM view's display settings, by leaf — a view with none stored draws with `DEFAULT_TM_DISPLAY`. */
export type TmDisplays = Readonly<Record<LeafId, TmDisplay>>

/** How a CLIF view lays out its listing (`clif-view.ts`'s `clifLeads`): compact, or as Cranelift prints it. */
export type ClifDisplay = {
  readonly layout: 'compact' | 'exact'
}

export const DEFAULT_CLIF_DISPLAY: ClifDisplay = { layout: 'compact' }

/** Each CLIF view's display settings, by leaf — a view with none stored draws with `DEFAULT_CLIF_DISPLAY`. */
export type ClifDisplays = Readonly<Record<LeafId, ClifDisplay>>

/** Per-leaf assembly presentation settings, stored only once chosen. */
export type AsmDisplay = {
  readonly syntax?: 'att' | 'intel'
  readonly bytes?: boolean
  readonly focus?: boolean
  readonly ripChange?: boolean
}

export const DEFAULT_ASM_DISPLAY: AsmDisplay = {}

/** An asm view's display settings, each read from `d` or its default. */
export function asmDisplay(d: AsmDisplay): Required<AsmDisplay> {
  return {
    syntax: d.syntax ?? 'att',
    bytes: d.bytes ?? false,
    focus: d.focus ?? false,
    ripChange: d.ripChange ?? false,
  }
}

/** Each asm view's display settings, by leaf — a view with none stored draws with `DEFAULT_ASM_DISPLAY`. */
export type AsmDisplays = Readonly<Record<LeafId, AsmDisplay>>

/**
 * Whether an llvm view steps through a function's setup an instruction at a time (`llvm-view.ts`'s `llvmStops`), stored
 * only once chosen; until then a setup is one step.
 */
export type LlvmDisplay = {
  readonly stepSetup?: boolean
}

export const DEFAULT_LLVM_DISPLAY: LlvmDisplay = {}

/** Each llvm view's display settings, by leaf — a view with none stored draws with `DEFAULT_LLVM_DISPLAY`. */
export type LlvmDisplays = Readonly<Record<LeafId, LlvmDisplay>>

/** The settings of each leg whose views have any. */
export type LegDisplay = {
  lambda: LambdaDisplay
  tm: TmDisplay
  clif: ClifDisplay
  asm: AsmDisplay
  llvm: LlvmDisplay
}

export type DisplayLeg = keyof LegDisplay

/** The `Workspace` field each such leg's settings are stored in, `LEG_DISPLAY`'s `field`. */
type DisplayField = 'display' | 'tmDisplay' | 'clifDisplay' | 'asmDisplay' | 'llvmDisplay'

/**
 * Each such leg's settings: `field` names both the `Workspace` field and the key they are stored under, `fallback`
 * draws a view with none stored, and `parse` reads one stored entry, `null` for a malformed one.
 *
 * **A MAPPED TYPE, SO A LEG ADDED TO `LegDisplay` WITH NO ENTRY IS A TYPE ERROR HERE.**
 */
export const LEG_DISPLAY: {
  readonly [K in DisplayLeg]: {
    readonly field: DisplayField
    readonly fallback: LegDisplay[K]
    parse(entry: unknown): LegDisplay[K] | null
  }
} = {
  lambda: {
    field: 'display',
    fallback: DEFAULT_DISPLAY,
    parse(entry) {
      if (typeof entry !== 'object' || entry === null) return null
      const { layout, vars, map } = entry as Record<string, unknown>
      if (layout !== 'code' && layout !== 'outline') return null
      if (vars !== 'names' && vars !== 'debruijn') return null
      if (map !== 'icicle' && map !== 'minimap') return null
      return { layout, vars, map }
    },
  },
  tm: {
    field: 'tmDisplay',
    fallback: DEFAULT_TM_DISPLAY,
    parse(entry) {
      if (typeof entry !== 'object' || entry === null) return null
      const { level, edges, rules } = entry as Record<string, unknown>
      if (level !== 'program' && level !== 'local') return null
      if (edges !== 'arcs' && edges !== 'chips') return null
      if (rules !== undefined && rules !== 'compact' && rules !== 'split') return null
      return { level, edges, ...(rules === undefined ? {} : { rules }) }
    },
  },
  clif: {
    field: 'clifDisplay',
    fallback: DEFAULT_CLIF_DISPLAY,
    parse(entry) {
      if (typeof entry !== 'object' || entry === null) return null
      const { layout } = entry as Record<string, unknown>
      if (layout !== 'compact' && layout !== 'exact') return null
      return { layout }
    },
  },
  asm: {
    field: 'asmDisplay',
    fallback: DEFAULT_ASM_DISPLAY,
    parse(entry) {
      if (typeof entry !== 'object' || entry === null || Array.isArray(entry)) return null
      const { syntax, bytes, focus, ripChange } = entry as Record<string, unknown>
      if (syntax !== undefined && syntax !== 'att' && syntax !== 'intel') return null
      if (bytes !== undefined && typeof bytes !== 'boolean') return null
      if (focus !== undefined && typeof focus !== 'boolean') return null
      if (ripChange !== undefined && typeof ripChange !== 'boolean') return null
      return {
        ...(syntax === undefined ? {} : { syntax }),
        ...(bytes === undefined ? {} : { bytes }),
        ...(focus === undefined ? {} : { focus }),
        ...(ripChange === undefined ? {} : { ripChange }),
      }
    },
  },
  llvm: {
    field: 'llvmDisplay',
    fallback: DEFAULT_LLVM_DISPLAY,
    parse(entry) {
      if (typeof entry !== 'object' || entry === null || Array.isArray(entry)) return null
      const { stepSetup } = entry as Record<string, unknown>
      if (stepSetup !== undefined && typeof stepSetup !== 'boolean') return null
      return stepSetup === undefined ? {} : { stepSetup }
    },
  },
}

/**
 * Per view, per region name, the share of the view's height the region takes (the view layouts spec §11.4). A region
 * with no entry has the share it is built with.
 */
export type PanelSizes = Readonly<Record<LeafId, Readonly<Record<string, number>>>>

/** A view's compile flags line, and the kind of view it was written for: a view switched to another kind keeps it. */
export type ViewFlags = { readonly kind: FlagKind; readonly line: string }

export type Workspace = {
  readonly tree: LayoutNode
  readonly switches: Switches
  readonly speed: Speed
  /**
   * The view the user is in — any leaf, the source view included (spec §3). The Stage shows it, and a rebuild that
   * takes the focus off the page gives it back there.
   */
  readonly focused: LeafId
  readonly panels: Panels
  /** Beside `panels`, and kept and dropped with it: a parked view keeps its sizes, a closed view's are dropped. */
  readonly panelSizes: PanelSizes
  /**
   * Whether the inspector is open — spec §9, and the one field that is NOT a view's panel.
   *
   * **NOT IN `panels`.** `panels` is keyed by `LeafId` and `parseWorkspace` refuses an entry naming a leaf
   * the tree does not hold; there is one inspector, it belongs to the workspace rather than to a view, and
   * keying it on the FOCUSED view would collapse and re-open it as the focus moved between views.
   */
  readonly inspector: boolean
  /** Each λ view's display settings — absent in a workspace stored before the field existed. */
  readonly display: Displays
  /**
   * Each TM view's display settings — absent in a workspace stored before the field existed. A field of its
   * own rather than a second shape in `display`, so neither leg's parser has to tell the other's entries apart.
   */
  readonly tmDisplay: TmDisplays
  /**
   * Each CLIF view's display settings — absent in a workspace stored before the field existed. A field of its own, for
   * `tmDisplay`'s reason.
   */
  readonly clifDisplay: ClifDisplays
  /** Each asm view's display settings — absent in workspaces stored before the asm view existed. */
  readonly asmDisplay: AsmDisplays
  /** Each llvm view's display settings — absent in a workspace stored before the field existed. */
  readonly llvmDisplay: LlvmDisplays
  /**
   * Each view's flags line; a view with none has its kind's default (`flagsOf`). `null` in a workspace
   * stored before the field existed, whose views run at the settings of the program beside it (`withSettingsAsFlags`),
   * and in a default one, which can stand beside such a program.
   */
  readonly flags: Readonly<Record<LeafId, ViewFlags>> | null
  /**
   * The arrangement each combination of views remembers, by `arrangements.ts`'s key — every combination visited but
   * the one `tree` shows (the view layouts spec §4.2). Absent in a workspace stored before it, and not written
   * while it is empty, so a workspace that has remembered nothing is stored without it, as one stored before the
   * field existed is.
   */
  readonly arrangements: Arrangements
}

export const WORKSPACE_VERSION = 2

/**
 * The view a workspace focuses when nothing says otherwise: the first leaf in `leaves()` order that is not the
 * source, or the source leaf when the tree holds nothing else. On a fresh page that is the TM view.
 */
export function defaultFocus(tree: LayoutNode): LeafId {
  const all = leaves(tree)
  return (all.find((l) => l.pane !== 'source') ?? all[0])?.id ?? SOURCE_LEAF
}

/**
 * The workspace a fresh page opens on. `shape` is the views area's, which decides whether the first load's two views
 * sit side by side or one above the other (`layout.ts`'s `defaultArrangement`); a caller with no area to measure
 * says `wide`, which is what an area of no size reads as (`arrangements.ts`'s `shapeOf`).
 */
export function defaultWorkspace(shape: Shape): Workspace {
  const tree = defaultLayout(shape)
  return {
    tree,
    switches: PRESETS.explorer,
    speed: DEFAULT_SPEED,
    focused: defaultFocus(tree),
    panels: {},
    panelSizes: {},
    inspector: true,
    display: {},
    tmDisplay: {},
    clifDisplay: {},
    asmDisplay: {},
    llvmDisplay: {},
    flags: null,
    arrangements: {},
  }
}

/**
 * What `by` has for `leaf`, or `undefined`. **ITS OWN ENTRY ALONE**: a stored or linked view can be named as a member
 * that every object has, such as `constructor`.
 */
export const ownOf = <T>(by: Readonly<Record<LeafId, T>>, leaf: LeafId): T | undefined =>
  Object.hasOwn(by, leaf) ? by[leaf] : undefined

/** `by` less the entries of `gone`. */
export const without = <T>(by: Readonly<Record<LeafId, T>>, gone: ReadonlySet<LeafId>): Record<LeafId, T> =>
  Object.fromEntries(Object.entries(by).filter(([leaf]) => !gone.has(leaf)))

/** One view's stored settings. The cast holds because `LEG_DISPLAY` names each leg's own field. */
export function legDisplayOf<K extends DisplayLeg>(
  ws: Pick<Workspace, DisplayField>,
  leg: K,
  leaf: LeafId,
): LegDisplay[K] | undefined {
  return ownOf<unknown>(ws[LEG_DISPLAY[leg].field], leaf) as LegDisplay[K] | undefined
}

/** `ws` with one view's settings recorded — a new object, as `withPanel` returns. */
export function withLegDisplay<W extends Pick<Workspace, DisplayField>, K extends DisplayLeg>(
  ws: W,
  leg: K,
  leaf: LeafId,
  d: LegDisplay[K],
): W {
  const { field } = LEG_DISPLAY[leg]
  return { ...ws, [field]: { ...ws[field], [leaf]: d } }
}

/**
 * Every `LEG_DISPLAY` entry's field, holding only the views `keep` accepts.
 *
 * **WALKS THE TABLE RATHER THAN NAMING THE FIELDS**: nothing in the type system asks a store or a prune to learn of a
 * new entry, so a field named by hand would lose that leg's settings on reload.
 */
function keptLegDisplays(
  ws: Pick<Workspace, DisplayField>,
  keep: (leaf: LeafId) => boolean,
): Record<string, Readonly<Record<LeafId, unknown>>> {
  return Object.fromEntries(
    (Object.keys(LEG_DISPLAY) as DisplayLeg[]).map((leg) => {
      const { field } = LEG_DISPLAY[leg]
      return [field, Object.fromEntries(Object.entries(ws[field]).filter(([leaf]) => keep(leaf)))]
    }),
  )
}

/** `ws` with every leg's settings dropped for the views `keep` refuses — a new object, as `withLegDisplay` returns. */
export function withLegDisplaysKept<W extends Pick<Workspace, DisplayField>>(
  ws: W,
  keep: (leaf: LeafId) => boolean,
): W {
  return { ...ws, ...keptLegDisplays(ws, keep) }
}

/**
 * The line in force for `leaf`, a view of `kind`: its own if it was written for that kind, the kind's default if not.
 */
export function flagsOf(ws: Pick<Workspace, 'flags'>, leaf: LeafId, kind: FlagKind): string {
  const own = ownOf(ws.flags ?? {}, leaf)
  return own?.kind === kind ? own.line : DEFAULT_LINE[kind]
}

/**
 * `ws` with the line `s` gives each live view, the settings of the program stored or linked beside it, or `ws` itself
 * where it has flags of its own.
 */
export function withSettingsAsFlags(ws: Workspace, s: OldSettings): Workspace {
  if (ws.flags !== null) return ws
  const lines = [...liveLeaves(ws.tree, ws.arrangements)].flatMap(([leaf, kind]) =>
    isFlagKind(kind) ? [[leaf, { kind, line: lineFromSettings(kind, s) }] as const] : [],
  )
  return { ...ws, flags: Object.fromEntries(lines) }
}

/**
 * `ws` as a share link carries it. **THE ARRANGEMENT ON SCREEN AND NO OTHER** (the view layouts spec §4.7), **AND THE
 * LINES OF THE KINDS ITS VIEWS ARE NOW**: a reader needs what the sender saw, and a link has a size to keep down. The
 * line a view had as another kind stays in storage alone, where the view takes it up again once it is switched back.
 */
export function linkedWorkspace(ws: Workspace): Workspace {
  const kinds = liveLeaves(ws.tree, {})
  const shown = Object.entries(ws.flags ?? {}).filter(([leaf, { kind }]) => kinds.get(leaf) === kind)
  return { ...ws, arrangements: {}, flags: ws.flags === null ? null : Object.fromEntries(shown) }
}

type Flagged = Pick<Workspace, 'tree' | 'arrangements' | 'flags'>

/**
 * The live views that have a flags line, those on screen first. **THEN THOSE LEFT LAST**, so that the first view of a
 * kind is the same one as the kind is hidden, and its run the same.
 */
const flagViews = (ws: Flagged): [LeafId, FlagKind][] => {
  const live = liveLeaves(ws.tree, ws.arrangements)
  // `enter` puts the tree it leaves after the others.
  const trees = [ws.tree, ...Object.values(ws.arrangements).reverse()]
  return [...new Set(trees.flatMap((tree) => leaves(tree).map(({ id }) => id)))].flatMap((leaf) => {
    const kind = live.get(leaf)
    return kind !== undefined && isFlagKind(kind) ? [[leaf, kind]] : []
  })
}

/** The line of the first live view of `kind`, or the kind's default where there is none. */
export function kindLine(ws: Flagged, kind: FlagKind): string {
  const first = flagViews(ws).find(([, of]) => of === kind)
  return first === undefined ? DEFAULT_LINE[kind] : flagsOf(ws, first[0], kind)
}

/** A live view and the line it is at. */
export type ViewLine = { readonly leaf: LeafId; readonly kind: FlagKind; readonly line: string }

/**
 * The live views that show a run of one of `legs`, those on screen first. **THE FIRST OF A LEG IS THE ONE WHOSE STEP A
 * LINK HAS UNDER THE LEG'S NAME** (`share-positions.ts`), so whoever makes a link or opens one is to ask here.
 */
export const viewsOfLeg = (ws: Flagged, ...legs: readonly Leg[]): ViewLine[] =>
  flagViews(ws).flatMap(([leaf, kind]) => (legs.includes(kind) ? [{ leaf, kind, line: flagsOf(ws, leaf, kind) }] : []))

/** What line a live view is to have, by its leaf, its kind and the line it has now. */
export type LineFor = (leaf: LeafId, kind: FlagKind, own: string) => string

/**
 * `ws`'s flags with each live view, parked ones too, on the line `lineFor` gives it. A view whose line does not change
 * keeps what is stored for it, which may be the line of another kind it was.
 */
export function withLines(ws: Flagged, lineFor: LineFor): Workspace['flags'] {
  const moved = flagViews(ws).flatMap(([leaf, kind]): [LeafId, ViewFlags][] => {
    const own = flagsOf(ws, leaf, kind)
    const line = lineFor(leaf, kind, own)
    return line === own ? [] : [[leaf, { kind, line }]]
  })
  return moved.length === 0 ? ws.flags : Object.fromEntries([...Object.entries(ws.flags ?? {}), ...moved])
}

/**
 * The lines `ws` had, for the views of the workspace that follows it: a view's own, and for one that was not a live
 * view of its kind, or is among `closed`, that of the kind's first live view. Where there was none, the view keeps what
 * is stored for it, so that one switched to another kind and back is as it was.
 */
export function linesOf(ws: Flagged, closed: ReadonlySet<LeafId> = new Set()): LineFor {
  const live = flagViews(ws).filter(([leaf]) => !closed.has(leaf))
  return (leaf, kind) => {
    const peers = live.filter(([, of]) => of === kind).map(([id]) => id)
    return flagsOf(ws, peers.includes(leaf) ? leaf : (peers[0] ?? leaf), kind)
  }
}

/** `flags` with `--field-width` out of every line, those kept for a kind that a view is not at now included. */
export function withoutWidths(flags: Workspace['flags']): Workspace['flags'] {
  if (flags === null) return null
  const without = (own: ViewFlags): ViewFlags =>
    setIn(own.line, 'width') === '' ? own : { ...own, line: withFlag(own.line, 'width', '') }
  return Object.fromEntries(Object.entries(flags).map(([leaf, own]) => [leaf, without(own)]))
}

const byLeaf = (flags: Workspace['flags']): Map<LeafId, ViewFlags> => new Map(Object.entries(flags ?? {}))

/**
 * The flags `now` with the change from `was` to `set` undone. **ONLY WHERE A VIEW IS STILL AS THE CHANGE LEFT IT**: one
 * built since, or closed and on its peer's line now, has a line that the change did not give it.
 */
export function undoneFlags({
  was,
  set,
  now,
}: Readonly<Record<'was' | 'set' | 'now', Workspace['flags']>>): Workspace['flags'] {
  const [before, after, undone] = [byLeaf(was), byLeaf(set), byLeaf(now)]
  for (const leaf of new Set([...before.keys(), ...after.keys()])) {
    const [own, left] = [undone.get(leaf), after.get(leaf)]
    if (own?.kind !== left?.kind || own?.line !== left?.line) continue
    const line = before.get(leaf)
    if (line === undefined) undone.delete(leaf)
    else undone.set(leaf, line)
  }
  return Object.fromEntries(undone)
}

/** `panelSizes` with one view's shares recorded, or with the view left out where it holds none. */
export function withPanelSizes(sizes: PanelSizes, leaf: LeafId, own: Readonly<Record<string, number>>): PanelSizes {
  const { [leaf]: _, ...rest } = sizes
  return Object.keys(own).length === 0 ? rest : { ...rest, [leaf]: own }
}

/** `panels` with one panel of one view recorded — a new object, as every operation in `layout.ts` returns. */
export function withPanel(panels: Panels, leaf: LeafId, name: string, open: boolean): Panels {
  return { ...panels, [leaf]: { ...ownOf(panels, leaf), [name]: open } }
}

/**
 * The stored form.
 *
 * **A VIEW NO ARRANGEMENT HOLDS LEAVES NO TRACE.** Its panel state and its display are left out of what is written:
 * `parseWorkspace` refuses both, so writing them would make the next load fall back to the default workspace
 * entirely. A view a remembered arrangement holds is live (`arrangements.ts`'s `liveLeaves`) and keeps both, so it
 * comes back as it was left.
 *
 * **A CLOSE DROPS THEM TOO, BEFORE THIS IS ASKED** (`main.ts`'s `enterTree`), and has to: the tree a `✕` left is
 * remembered, so the closed view's id is still live by the test here, and its state would be kept for the view
 * built under that id next.
 *
 * **THE FOCUS IS HELD TO THE TREE ON SCREEN ALONE**: a focus on a view off the page falls back to `defaultFocus`.
 *
 * **`arrangements` IS WRITTEN ONLY WHILE IT HOLDS ONE**, last, so a workspace that remembers nothing is stored without
 * it, as one stored before the field existed is. A share link is written from `linkedWorkspace`'s, and so carries none.
 */
export function serializeWorkspace(ws: Workspace): string {
  const live = liveLeaves(ws.tree, ws.arrangements)
  const onScreen = new Set(leaves(ws.tree).map((l) => l.id))
  const ofLive = <T>(by: Readonly<Record<LeafId, T>>): Record<LeafId, T> =>
    Object.fromEntries(Object.entries(by).filter(([leaf]) => live.has(leaf)))
  const panelSizes = ofLive(ws.panelSizes)
  return JSON.stringify({
    version: WORKSPACE_VERSION,
    tree: ws.tree,
    switches: ws.switches,
    speed: ws.speed,
    focused: onScreen.has(ws.focused) ? ws.focused : defaultFocus(ws.tree),
    panels: ofLive(ws.panels),
    inspector: ws.inspector,
    // `parseDisplays` assigns each entry to a plain object, so a `__proto__` key would read back as its prototype.
    ...keptLegDisplays(ws, (leaf) => leaf !== '__proto__' && live.has(leaf)),
    ...(Object.keys(panelSizes).length === 0 ? {} : { panelSizes }),
    ...(ws.flags === null ? {} : { flags: ofLive(ws.flags) }),
    ...(Object.keys(ws.arrangements).length === 0 ? {} : { arrangements: ws.arrangements }),
  })
}

/**
 * The switch triple, validated.
 *
 * **EXPORTED BECAUSE THE WORKSPACE MENU IS WHERE A VALUE BECOMES ONE** (spec §4). `app-header.ts`'s
 * `SwitchRow` carries its values as `string` — a table of three two-way choices cannot be typed per row
 * without a discriminated union of three row types — so the one narrowing happens at the write, here.
 */
export function parseSwitches(v: unknown): Switches | null {
  if (typeof v !== 'object' || v === null) return null
  const s = v as Record<string, unknown>
  if (s.steps !== 'view' && s.steps !== 'bar') return null
  if (s.views !== 'tiles' && s.views !== 'stage') return null
  if (s.readout !== 'strip' && s.readout !== 'inspector') return null
  return { steps: s.steps, views: s.views, readout: s.readout }
}

/**
 * A leg's stored settings, or `null` for malformed ones. **ABSENT IS NOT MALFORMED**: a workspace stored
 * before the field existed has none, and refusing it would reset the upgrading user's layout.
 */
function parseDisplays<K extends DisplayLeg>(
  leg: K,
  stored: Readonly<Record<string, unknown>>,
  ids: ReadonlySet<string>,
): Readonly<Record<LeafId, LegDisplay[K]>> | null {
  const { field, parse } = LEG_DISPLAY[leg]
  const v = stored[field]
  if (v === undefined) return {}
  if (typeof v !== 'object' || v === null || Array.isArray(v)) return null
  const out: Record<LeafId, LegDisplay[K]> = {}
  for (const [leaf, entry] of Object.entries(v as Record<string, unknown>)) {
    if (!ids.has(leaf)) return null
    const d = parse(entry)
    if (d === null) return null
    out[leaf] = d
  }
  return out
}

/**
 * A stored `arrangements`, or `null` for a malformed one — the view layouts spec §4.2, each rule something a person
 * could type: a key `arrangements.ts`'s `keyOf` would not write, a tree `parseTree` refuses, a tree filed under
 * another combination's key, an entry under the key of the tree on screen, and more ids between them all than one
 * tree may hold.
 *
 * **THE BOUND IS ON EVERY LIVE VIEW** (§5.6): `MAX_TREE_LEAVES` bounds what a link or a stored layout can make the
 * app build, and a view a remembered arrangement holds is built when it is entered.
 */
function parseArrangements(v: unknown, tree: LayoutNode): Arrangements | null {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) return null
  const onScreen = treeKey(tree)
  const out: Record<string, LayoutNode> = {}
  for (const [key, stored] of Object.entries(v as Record<string, unknown>)) {
    if (parseKey(key) === null || key === onScreen) return null
    const remembered = parseTree(stored)
    if (remembered === null || treeKey(remembered) !== key) return null
    out[key] = remembered
  }
  return liveLeaves(tree, out).size > MAX_TREE_LEAVES ? null : out
}

function parsePanels(v: unknown, ids: ReadonlySet<string>): Panels | null {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) return null
  const out: [LeafId, Record<string, boolean>][] = []
  for (const [leaf, states] of Object.entries(v as Record<string, unknown>)) {
    if (!ids.has(leaf)) return null
    if (typeof states !== 'object' || states === null || Array.isArray(states)) return null
    const own: Record<string, boolean> = {}
    for (const [name, open] of Object.entries(states as Record<string, unknown>)) {
      if (typeof open !== 'boolean') return null
      own[name] = open
    }
    out.push([leaf, own])
  }
  return Object.fromEntries(out)
}

/** `parsePanels`' rules, for shares: an entry names a live view, and a share is a finite number above 0. */
function parsePanelSizes(v: unknown, ids: ReadonlySet<string>): PanelSizes | null {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) return null
  const out: [LeafId, Record<string, number>][] = []
  for (const [leaf, sizes] of Object.entries(v as Record<string, unknown>)) {
    if (!ids.has(leaf)) return null
    if (typeof sizes !== 'object' || sizes === null || Array.isArray(sizes)) return null
    const own: Record<string, number> = {}
    for (const [name, share] of Object.entries(sizes as Record<string, unknown>)) {
      if (typeof share !== 'number' || !Number.isFinite(share) || share <= 0) return null
      own[name] = share
    }
    out.push([leaf, own])
  }
  return Object.fromEntries(out)
}

/** Told of each view whose stored line is not taken, and the kind that line was written for. */
export type OnRefused = (leaf: LeafId, kind: FlagKind) => void

/**
 * A stored `flags`, or `null` for a malformed one, by `parsePanels`' rules. **A LINE `accepts` REFUSES COSTS ITS VIEW
 * THE LINE AND NOTHING ELSE**: the layout and the other lines are as good without it, and another build's flag is not a
 * mistake in what was stored.
 */
function parseViewFlags(
  v: unknown,
  ids: ReadonlySet<string>,
  accepts: AcceptsLine,
  refused: OnRefused,
): Readonly<Record<LeafId, ViewFlags>> | null {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) return null
  const taken: [LeafId, ViewFlags][] = []
  for (const [leaf, entry] of Object.entries(v as Record<string, unknown>)) {
    if (!ids.has(leaf)) return null
    if (typeof entry !== 'object' || entry === null) return null
    const { kind, line } = entry as Record<string, unknown>
    if (typeof kind !== 'string' || !isFlagKind(kind) || typeof line !== 'string') return null
    if (isTooLong(line) || !accepts(kind, line)) refused(leaf, kind)
    else taken.push([leaf, { kind, line }])
  }
  return Object.fromEntries(taken)
}

/**
 * The stored workspace, or `null` if there is nothing usable there. `accepts` says whether this build takes a view's
 * flags line, and `refused` hears of each that is not taken, for its length or by `accepts`.
 *
 * **EVERY FIELD IS HELD TO `parseLayout`'s STANDARD**: a value a person could plausibly type that would
 * parse and then misbehave — a switch value no renderer knows, a speed off the ladder, a focus or a panel
 * entry naming a view that is not in the tree — makes the whole envelope `null`, and the caller falls back
 * to the default. A layout is a preference, so the failure stays silent (spec §13).
 */
export function parseWorkspace(
  raw: string | null,
  accepts: AcceptsLine,
  refused: OnRefused = () => {},
): Workspace | null {
  if (raw === null) return null
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    return null
  }
  if (typeof parsed !== 'object' || parsed === null) return null
  const e = parsed as Record<string, unknown>

  if (e.version === 1) {
    const tree = parseTree(e.tree)
    if (tree === null) return null
    return {
      tree,
      switches: PRESETS.explorer,
      speed: DEFAULT_SPEED,
      focused: defaultFocus(tree),
      panels: {},
      panelSizes: {},
      inspector: true,
      display: {},
      tmDisplay: {},
      clifDisplay: {},
      asmDisplay: {},
      llvmDisplay: {},
      flags: null,
      arrangements: {},
    }
  }
  if (e.version !== WORKSPACE_VERSION) return null

  const tree = parseTree(e.tree)
  if (tree === null) return null
  const switches = parseSwitches(e.switches)
  if (switches === null) return null
  if (!isSpeed(e.speed)) return null
  // **A MISSING `arrangements` IS NOT AN INVALID ONE**, for `inspector`'s reason below: every workspace stored before
  // the view layouts has none. It is read before the per-view fields, which may name any live view (spec §4.2).
  const arrangements = e.arrangements === undefined ? {} : parseArrangements(e.arrangements, tree)
  if (arrangements === null) return null
  const onScreen = new Set(leaves(tree).map((l) => l.id))
  if (typeof e.focused !== 'string' || !onScreen.has(e.focused)) return null
  const ids = new Set(liveLeaves(tree, arrangements).keys())
  const panels = parsePanels(e.panels, ids)
  if (panels === null) return null
  // A MISSING `panelSizes` IS NOT AN INVALID ONE, for `inspector`'s reason below.
  const panelSizes = e.panelSizes === undefined ? {} : parsePanelSizes(e.panelSizes, ids)
  if (panelSizes === null) return null
  // **A MISSING `inspector` IS NOT AN INVALID ONE.** A version 2 workspace stored before the field existed has
  // none — refusing one would reset the layout of exactly the users the version 2 envelope was built to carry
  // across. A field that IS there and is not a boolean is held to the standard above like every other
  // (Plan 7 part 2 spec §3).
  if (e.inspector !== undefined && typeof e.inspector !== 'boolean') return null
  const display = parseDisplays('lambda', e, ids)
  if (display === null) return null
  const tmDisplay = parseDisplays('tm', e, ids)
  if (tmDisplay === null) return null
  const clifDisplay = parseDisplays('clif', e, ids)
  if (clifDisplay === null) return null
  const asmDisplay = parseDisplays('asm', e, ids)
  if (asmDisplay === null) return null
  const llvmDisplay = parseDisplays('llvm', e, ids)
  if (llvmDisplay === null) return null
  // A MISSING `flags` IS NOT AN INVALID ONE, and is told from one with no line in it: `Workspace.flags`.
  const flags = e.flags === undefined ? null : parseViewFlags(e.flags, ids, accepts, refused)
  if (flags === null && e.flags !== undefined) return null
  return {
    tree,
    switches,
    speed: e.speed,
    focused: e.focused,
    panels,
    panelSizes,
    inspector: e.inspector ?? true,
    display,
    tmDisplay,
    clifDisplay,
    asmDisplay,
    llvmDisplay,
    flags,
    arrangements,
  }
}
