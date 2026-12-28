import { defaultKeymap, history, historyKeymap } from '@codemirror/commands'
import { lintGutter, setDiagnostics as setCmDiagnostics } from '@codemirror/lint'
import { EditorState } from '@codemirror/state'
import { EditorView, highlightActiveLine, keymap, lineNumbers } from '@codemirror/view'
import init, { captureClasses, encodings, fieldWidths, tokenClasses } from '../../pkg/redextape_wasm.js'
import {
  exampleItems,
  NARROW_WINDOW,
  presetName,
  shownSentence,
  toggleSentence,
  viewToggles,
  wireMenu,
  workspaceItems,
} from './app-header'
import {
  APPEARANCE_LABEL,
  type Appearance,
  applyAppearance,
  nextAppearance,
  readStored,
  STORAGE_KEY,
} from './appearance'
import {
  type Combination,
  combinationOf,
  cycleFrom,
  enter,
  keyOf,
  liveLeaves,
  reidentified,
  shapeOf,
  toggled,
} from './arrangements'
import { showBanner } from './banner'
import { schemeName } from './base16'
import { createBase16Dialog } from './base16-dialog'
import { BUILD } from './build-info'
import { watchIntent } from './clif-intent'
import { type CaptureTable, classMapFrom, createGrammarRegistry, treeSitterColour } from './colour'
import { createCompile } from './compile'
import {
  CUSTOM_PALETTE_KEY,
  type CustomPalette,
  parseCustomPalette,
  serializeCustomPalette,
  withHalf,
  withoutHalf,
} from './custom-palette'
import { watchCutText } from './cut-text'
import { lspLintRanges } from './diagnostics'
import { createDraw } from './draw'
import { KeymapSetting, keymapSlot } from './editor-keymap'
import { curryingChoice, programReplacement, readingOf, readingSetBy, readingSlot } from './editor-language'
import { KEYMAP_LABEL, KEYMAP_MODES, parseKeymapMode, readFormatOnBlur, writeFormatOnBlur } from './editor-prefs'
import { editorTab } from './editor-tab'
import { DEFAULT_ENCODING, EXAMPLE_GROUPS, type Example, FIRST_LOAD, pickedProgram } from './examples'
import {
  asmTargetOfKey,
  DEFAULT_RXM_KEY,
  LAMBDA_KEY,
  type LegKey,
  legOfKey,
  type NamedRun,
  tmEncodingOfKey,
} from './flag-keys'
import { focusHolder, handOff } from './focus-handoff'
import { createHeadReporter, headsOf } from './head-report'
import { declineMark, focusMark, linkMark, retexted } from './highlight'
import { icon } from './icons'
import { LambdaTrees } from './lambda-trees'
import {
  closeLeaf,
  defaultArrangement,
  defaultLayout,
  LAYOUT_STORAGE_KEY,
  type LayoutNode,
  leafNumber,
  leaves,
  MAX_TREE_LEAVES,
  SOURCE_LEAF,
} from './layout'
import { wireLinkClear } from './link-clear'
import { createLinkWiring, LINK_KEY, type LinkWiring } from './link-wiring'
import { LlvmIr } from './llvm-ir'
import { LspClient } from './lsp-client'
import { lspHover } from './lsp-hover'
import { navKeymap } from './lsp-nav'
import type { Currying, LanguageId } from './lsp-protocol'
import {
  CURRYING_MODES,
  CURRYING_NAME,
  CURRYING_SETTING,
  documentUri,
  knownCurrying,
  LANGUAGE_IDS,
  LANGUAGE_LABEL,
  LANGUAGE_NAME,
} from './lsp-protocol'
import { applyEdits, revealRange } from './lsp-text'
import { createNotices, floatInRun, type Notice, type NoticeAction } from './notice'
import { createOutlinePanel } from './outline'
import { paletteDeclarations } from './palettes'
import type { AsmLoadState, PaneChoice } from './pane-chrome'
import { type AddRefused, createPaneHost, type LayoutEvent } from './pane-host'
import { createPanel } from './panel'
import { PanelStack, type Shares } from './panel-stack'
import { type LeafId, PaneCollection, type PaneEntry, type PaneKind, VIEW_NAME, type ViewKind } from './panes'
import {
  DEFAULT_SETTINGS,
  forgetCopies,
  PROGRAM_STORAGE_KEY,
  type ProgramText,
  parseProgram,
  SETTINGS_IN_FLAGS,
  type StoredProgram,
  serializeProgramBesideFlags,
} from './program-store'
import type { ClifLoad, LegProgram, McTarget, RunReply } from './protocol'
import { HISTORY_BYTES } from './protocol'
import { createReadout, type ProgramResult, type ResultEntry, withoutGone } from './readout'
import { createReplies, type UnseenViews } from './replies'
import { isCounted } from './results'
import { SessionClient } from './session-client'
import { createSession, freshLeg, isLegHeld, legControlState, type Session, startRun } from './sessions'
import { decodeLink, isLink, type OpenedLink, openedAlone, type SharePayload } from './share-link'
import { createShare } from './share-popover'
import { LinkPositions, shortNotice, stepsByRun, stepsByView, viewedShorts } from './share-positions'
import {
  applySkin,
  customPaletteLabel,
  DEFAULT_PALETTE,
  PALETTE_CHOICE_LABELS,
  PALETTE_CHOICES,
  PALETTE_CSS_KEY,
  PALETTE_KEY,
  type PaletteChoice,
  readPaletteChoice,
  readStyle,
  resolvePalette,
  STYLE_IDS,
  STYLE_KEY,
  STYLE_LABELS,
} from './skin'
import { type BarTarget, barTarget, createStepBar } from './step-bar'
import { createTransport } from './transport'
import { assertTokenClasses } from './types'
import { createUnsaved, type Refusal, refusalOf } from './unsaved'
import {
  acceptsLine,
  DEFAULT_LINE,
  type FlagKind,
  isFlagKind,
  lineFromSettings,
  type TakenLine,
  takenLine,
} from './view-flags'
import { sourceViewHeader, viewMenu } from './view-header'
import { HINT_ROWS, HINT_SENTENCE, type ViewKeyAction, wireViewKeys } from './view-keys'
import { createViewLegs, isBlank, type ViewWant } from './view-legs'
import {
  type DisplayLeg,
  defaultFocus,
  defaultWorkspace,
  flagsOf,
  kindLine,
  type LegDisplay,
  type LineFor,
  legDisplayOf,
  linesOf,
  linkedWorkspace,
  ownOf,
  PRESETS,
  parseSwitches,
  parseWorkspace,
  presetOf,
  type Speed,
  type Switches,
  serializeWorkspace,
  undoneFlags,
  type ViewFlags,
  viewsOfLeg,
  type Workspace,
  withLegDisplay,
  withLegDisplaysKept,
  withLines,
  without,
  withoutWidths,
  withPanel,
  withPanelSizes,
  withSettingsAsFlags,
} from './workspace'

/**
 * The counter behind every `LeafId` a split mints, shared across every leg — module-level rather than
 * per call to `main()`, though `main()` only ever runs once (`ready` below is computed on import).
 *
 * STARTS AT 1 ONLY FOR THE TREES A DEFAULT ARRANGEMENT BUILDS, whose leaves are `lambda-0`, `rxm-0` and `tm-0`.
 * **REASONING ONLY ABOUT THOSE COSTS THE FIRST SPLIT AFTER EVERY RELOAD**: `main()` restores a
 * tree from `localStorage` when there is one, that tree can already contain `pane-1` from a split in an
 * earlier page load, and `splitLeaf`'s collision guard then refuses the id `nextLeafId` mints — an uncaught
 * throw out of the click handler, no new pane, and nothing on screen to say why. `seedLeafCounter` below is
 * what makes the starting value a fact about the tree actually in hand rather than about the one a fresh page
 * would have had.
 */
let leafCounter = 1

/**
 * Advance `leafCounter` past every numeric suffix in `ids` — called on the views `main()` starts with, whether they
 * came from storage or from `defaultLayout()`, and on those of each workspace an opened link puts in force
 * (`showWorkspace`).
 *
 * **EVERY LIVE VIEW'S ID, NOT THE TREE ON SCREEN'S ALONE** (the view layouts spec §5.1): `arrangements.ts`'s
 * `liveLeaves`, so an id minted in one arrangement cannot be one a remembered arrangement holds for another view.
 *
 * FIX THE CALLER, NOT THE GUARD. `splitLeaf`'s refusal of an id already in the tree is deliberate and correct
 * (its own doc: a duplicate id would not error, it would silently make the second leaf unreachable).
 *
 * MAX-PLUS-ONE OVER ALL LEAVES, NOT PER LEG, because the counter is shared across legs. A leaf id with no number
 * (`'source'`, or a hand-edited `lambda-x`) contributes nothing: `layout.ts`'s `leafNumber` reads `null` for it, so
 * the counter is left where it was. THIS DOES NOT GUARANTEE FREEDOM FROM COLLISION FOR AN ARBITRARY STORED TREE —
 * `lambda-x` is not a number this can step past — but every id `nextLeafId` mints is `pane-${n}`, and `splitLeaf`'s
 * guard is still the backstop for the rest.
 *
 * **EVERY NUMBER IT READS IS ONE IT CAN STEP PAST**: `parseTree` refuses a tree holding a leaf number over a billion,
 * read through the same `leafNumber` (Plan 7 part 6a spec §5.3, amended 2026-10-01). From 2^53 on, `+ 1` no longer
 * moves the counter, so after a link carrying `pane-1e300` the second view added would mint a duplicate.
 */
function seedLeafCounter(ids: Iterable<LeafId>): void {
  for (const id of ids) {
    const n = leafNumber(id)
    if (n !== null && n >= leafCounter) leafCounter = n + 1
  }
}

/**
 * The id minted for a new leaf: by a split, and by a switch for a leaf it enters under a new id
 * (`arrangements.ts`'s `reidentified`).
 *
 * `pane-${n}`, NOT `${leg}-${n}`. A leaf minted as `lambda-3` that later rendered a δ-table would carry a name
 * describing something it is not — in the tree, in `localStorage`, and in `data-leaf`, which browser tests select
 * on. `panes.ts`'s `LeafId` already declares the id opaque ("a leaf's stable identity"), so a prefix would be a
 * convenience rather than a fact, and a pane that can change leg is what falsifies it.
 *
 * `layout.ts`'s `defaultArrangement`'s LITERAL `lambda-0` / `rxm-0` / `tm-0` ARE LEFT ALONE, for three reasons and
 * none of them is inertia: browser tests select on them, a default's re-minting of exactly those ids is what
 * `applyLayout`'s claim-dropping line reasons about, and `seedLeafCounter` reads the digits after the
 * last `-` and does not care which word precedes them. `dataset.kind` is the truthful statement of
 * what a leaf renders.
 */
function nextLeafId(): LeafId {
  return `pane-${leafCounter++}`
}

/** The program a link opens; its settings are its views' flags. */
const textOfLink = (opened: Exclude<OpenedLink, { kind: 'unreadable' }>): ProgramText => ({
  text: opened.program,
  language: opened.language ?? 'redextape',
  currying: opened.currying,
})

/**
 * The lines a link that opened its program alone puts on the views of `ws`. **ONE WHOSE SETTINGS WERE ITS VIEWS' FLAGS
 * LEAVES EACH VIEW ITS OWN**, those flags having gone with its workspace. One from before flags has its settings: all
 * its own but an encoding this build does not have, which is `ws`'s (spec §5.3). **WITH NO WIDTH IT IS AN AUTO RUN**,
 * and never at `ws`'s width, as it was where it was made.
 */
function linesAlone(opened: Extract<OpenedLink, { kind: 'program' }>, ws: Workspace): LineFor {
  if (opened.flags) return (_leaf, _kind, own) => own
  const encoding = opened.encoding ?? tmEncodingOfKey(takenLine('tm', kindLine(ws, 'tm')).key) ?? DEFAULT_ENCODING
  return (_, kind) => lineFromSettings(kind, { ...opened, encoding })
}

/** The run a view of `kind` with `line` is to show. */
const runOf = (kind: FlagKind, line: string): LegKey => takenLine(kind, line).key

/**
 * The view a `✕` on the leaf `id` gives the focus to: the leaf before `id` in `leaves(tree)` order, or the one after
 * it where `id` is the first. `null` where the tree does not hold `id`, or holds no other leaf.
 *
 * `leaves` goes left to right and depth first, the order the views are in the document and so the order `Tab` goes
 * through them: the answer is the view before the closed one there.
 *
 * **IT IS NOT ALWAYS THE VIEW THAT TAKES THE CLOSED ONE'S SPACE.** `layout.ts`'s `closeLeaf` gives the space to what
 * is left of the closed leaf's own split, and the leaf before it in the tree's order is in that split only where the
 * closed leaf is not the split's first. On all four views as a wide window's default arranges them,
 * `row(column(source rxm-0) column(lambda-0 tm-0))`, the leaves are `source`, `rxm-0`, `lambda-0`, `tm-0`: closing the
 * λ view, the first of the second column, names `rxm-0`, the last of the first column and diagonally across from it,
 * while the TM view under the closed one takes the column (`tests/browser/default-views-gestures.test.ts` holds
 * each view's).
 */
function neighbourOf(tree: LayoutNode, id: LeafId): LeafId | null {
  const ids = leaves(tree).map((l) => l.id)
  const i = ids.indexOf(id)
  if (i === -1) return null
  return ids[i - 1] ?? ids[i + 1] ?? null
}

async function main(): Promise<EditorView> {
  const results = document.querySelector<HTMLElement>('#results')
  const editorHost = document.querySelector<HTMLElement>('#editor')
  const stepBarHost = document.querySelector<HTMLElement>('#step-bar')
  const linkStatusHost = document.querySelector<HTMLElement>('#link-status')
  const appearanceButton = document.querySelector<HTMLButtonElement>('#appearance')
  const workspaceButton = document.querySelector<HTMLButtonElement>('#workspace')
  const workspaceMenu = document.querySelector<HTMLElement>('#workspace-menu')
  const resetPresetButton = document.querySelector<HTMLButtonElement>('#reset-preset')
  const settingsButton = document.querySelector<HTMLButtonElement>('#settings')
  const settingsMenu = document.querySelector<HTMLElement>('#settings-menu')
  const appearanceChoice = document.querySelector<HTMLSelectElement>('#appearance-choice')
  const formatOnBlurBox = document.querySelector<HTMLInputElement>('#format-on-blur')
  const keymapChoice = document.querySelector<HTMLSelectElement>('#keymap')
  const styleSelect = document.querySelector<HTMLSelectElement>('#style')
  const paletteSelect = document.querySelector<HTMLSelectElement>('#palette')
  const examplesButton = document.querySelector<HTMLButtonElement>('#examples')
  const examplesMenu = document.querySelector<HTMLElement>('#examples-menu')
  const shareButton = document.querySelector<HTMLButtonElement>('#share')
  const shareMenu = document.querySelector<HTMLElement>('#share-menu')
  const aboutButton = document.querySelector<HTMLButtonElement>('#about')
  const aboutMenu = document.querySelector<HTMLElement>('#about-menu')
  const aboutSource = document.querySelector<HTMLAnchorElement>('#about-source')
  const aboutBuild = document.querySelector<HTMLElement>('#about-build')
  const noticeHost = document.querySelector<HTMLElement>('#notice')
  const headerRun = document.querySelector<HTMLElement>('header.bar .bar-spacer')
  const liveHost = document.querySelector<HTMLElement>('#live')
  const viewsShown = document.querySelector<HTMLElement>('#views-shown')
  const viewKeysHint = document.querySelector<HTMLElement>('#view-keys')
  // **`#views`, NOT `<main>` — spec §9.** `renderLayout` opens with `root.replaceChildren()`, and the inspector
  // column lives in `<main>` beside the layout tree: an inspector directly under the layout's root would be
  // destroyed on the first layout commit.
  const root = document.querySelector<HTMLElement>('#views')
  const inspectorHost = document.querySelector<HTMLElement>('#inspector')
  const strip = document.querySelector<HTMLElement>('footer.strip')
  const stripBar = document.querySelector<HTMLElement>('.strip-bar')
  if (
    !results ||
    !editorHost ||
    !linkStatusHost ||
    !appearanceButton ||
    !workspaceButton ||
    !workspaceMenu ||
    !resetPresetButton ||
    !settingsButton ||
    !settingsMenu ||
    !appearanceChoice ||
    !formatOnBlurBox ||
    !keymapChoice ||
    !styleSelect ||
    !paletteSelect ||
    !examplesButton ||
    !examplesMenu ||
    !shareButton ||
    !shareMenu ||
    !aboutButton ||
    !aboutMenu ||
    !aboutSource ||
    !aboutBuild ||
    !noticeHost ||
    !headerRun ||
    !stepBarHost ||
    !inspectorHost ||
    !strip ||
    !stripBar ||
    !liveHost ||
    !viewsShown ||
    !viewKeysHint ||
    !root
  ) {
    throw new Error('the page is missing a mount point')
  }

  // THE NOTICE LINE AND THE LIVE REGION (Plan 7 part 2 spec §11) — built before `init()`, because it
  // touches nothing but the DOM, so every refusal from here on has somewhere to go.
  // THE FALLBACK IS THE SETTINGS BUTTON, A HEADER CONTROL DRAWN AT EVERY WIDTH: the resting sentence's `hide` names
  // no control of its own, and hidden, the line holds nothing to keep the focus on. An action that does name one keeps
  // it: a palette removal's *undo* the settings button, a picked example's `examples ▾`, an opened link's `share`
  // (`NoticeAction`'s `fallback`).
  const notices = createNotices(noticeHost, liveHost, () => settingsButton)
  floatInRun(noticeHost, headerRun)

  // Wired BEFORE `init()`. The toggle has nothing to do with wasm — it reads and writes `localStorage`
  // and flips an attribute on `<html>` — so it stays live even on the failure paths (`showBanner`
  // below) that replace the views and leave the header bar standing.
  //
  // `localStorage` ACCESS IS GUARDED, same as `prepaint.ts`'s `PREPAINT` and for the same reason:
  // it throws in some privacy modes. Unguarded here it would be worse than in that script, not the
  // same — this runs before the `init()` try/catch below, so an uncaught throw would reject `ready`
  // itself and blank the page before any banner could report why.
  const readAppearanceStorage = (): string | null => {
    try {
      return localStorage.getItem(STORAGE_KEY)
    } catch {
      return null
    }
  }
  const writeAppearanceStorage = (a: string): void => {
    try {
      localStorage.setItem(STORAGE_KEY, a)
    } catch {
      // Nothing to do — the toggle still works for the rest of this page load, it just will not
      // survive a reload. The same tradeoff the pre-paint script (`prepaint.ts`) makes.
    }
  }

  let appearance = readStored(readAppearanceStorage())
  /** The settings menu's *format when leaving the editor*, read at every blur. */
  let formatOnBlur = readFormatOnBlur()
  /**
   * Whether a rebuild that gives the keyboard focus back is under way now, which is when a blur is not the user's:
   * `pane-host.ts`'s `keepingFocus` runs each one through `rebuilding`, below, which sets this for its length.
   *
   * **SUCH A REBUILD TAKES EVERY VIEW OFF THE PAGE AND PUTS BACK THE ONES ITS TREE NAMES, AND AN EDITOR THAT HAD THE
   * FOCUS IS SENT A `blur` ON THE WAY OUT**, though the focus is back in it when the rebuild returns. A switch of views
   * is one (`pane-host.ts`'s `switchViews`). With *format on blur* on, a view key pressed from an editor would format
   * text the user had not left, so an editor asked whether to format at a blur is told no while this is set. The
   * editor is still in the document when that `blur` arrives, so it cannot tell the rebuild's from a user's by asking
   * that, as `layout-view.ts`'s divider does. **A VIEW KEY THAT HIDES THE EDITOR'S OWN VIEW FORMATS NOTHING EITHER**:
   * its text is as it was typed until the editor is next left.
   *
   * **A DIVIDER'S DRAG IS THE OTHER** (`pane-host.ts`'s `resized`): letting it go would format text the user had not
   * left, and the edit, which replaces the whole document, would take the caret to its start.
   * So it is set where the focus is kept, for every rebuild that keeps it, and no gesture sets it for itself.
   */
  let focusKept = false
  // THE TOGGLE SHOWS ITS STATE IN A WORD, BESIDE THE GLYPH (Plan 7 part 2 spec §6) — the word is its
  // accessible name, and `aria-label` is removed so the two cannot disagree. `☀`/`☾` are drawn (Hack lacks
  // them); `◐` stays text, which Inter lacks and `fonts.css`'s STIX Two Math draws.
  const glyphFor = (a: Appearance): Node => {
    if (a === 'light') return icon('sun')
    if (a === 'dark') return icon('moon')
    // **`◐` IS TEXT, SO IT HAS TO BE HIDDEN FROM THE NAME EXPLICITLY.** The two drawn glyphs are `icons.ts`
    // SVGs, which carry `aria-hidden` of their own; a bare text node would join the word and make the
    // button's accessible name `◐system`, which is the word plus a character no reader can say. The
    // controls gate reads the name with `dom-accessibility-api`, which honours this.
    const el = document.createElement('span')
    el.setAttribute('aria-hidden', 'true')
    el.textContent = APPEARANCE_LABEL[a].glyph
    return el
  }
  const relabelAppearance = () => {
    const { word, label } = APPEARANCE_LABEL[appearance]
    appearanceButton.replaceChildren(glyphFor(appearance), document.createTextNode(word))
    appearanceButton.title = label
    appearanceButton.removeAttribute('aria-label')
    appearanceChoice.value = appearance
  }
  for (const a of ['system', 'light', 'dark'] as const) appearanceChoice.append(new Option(APPEARANCE_LABEL[a].word, a))
  const setAppearance = (next: Appearance): void => {
    appearance = next
    applyAppearance(document.documentElement, appearance)
    writeAppearanceStorage(appearance)
    relabelAppearance()
  }
  applyAppearance(document.documentElement, appearance)
  relabelAppearance()
  appearanceButton.addEventListener('click', () => setAppearance(nextAppearance(appearance)))

  formatOnBlurBox.checked = formatOnBlur
  formatOnBlurBox.addEventListener('change', () => {
    formatOnBlur = formatOnBlurBox.checked
    writeFormatOnBlur(formatOnBlur)
  })

  /**
   * **THE KEYMAP SETTING — Plan 7 part 3 spec §9.** Built here, beside the settings that already
   * live in this menu, and before the source editor below, which joins it at construction.
   *
   * **THE OPTIONS ARE WRITTEN IN JavaScript, LIKE `appearanceChoice`'s AND THE TWO SKIN SELECTS',
   * RATHER THAN IN `index.html`.** The words a control offers and the values it stores are the same
   * fact; writing them twice is how the two drift, and `KEYMAP_LABEL` is the one place either can be
   * changed. `<select>` also takes its accessible name from the `<label>` wrapping it in the markup,
   * which is what the controls gate checks it against.
   */
  const keymapSetting = new KeymapSetting()
  for (const m of KEYMAP_MODES) keymapChoice.append(new Option(KEYMAP_LABEL[m], m))
  keymapChoice.value = keymapSetting.mode
  keymapChoice.addEventListener('change', () => {
    keymapSetting.set(parseKeymapMode(keymapChoice.value))
  })

  /**
   * **BUILT HERE, BEFORE ANY VIEW.** The source view's own `symbols` closure reads it, and called before this line had
   * run it would throw out of `main()` before the page finished loading.
   *
   * Only `openDocument` needs `view`, and it stays below where `view` exists.
   */
  const lspClient = new LspClient(
    () => new Worker(new URL('./lsp-worker.ts', import.meta.url), { type: 'module' }),
    (text) => notices.notify(text),
  )
  lspClient.start()
  appearanceChoice.addEventListener('change', () => setAppearance(readStored(appearanceChoice.value)))
  // THE SETTINGS MENU, wired before `init()` with the toggle, for the toggle's own reason.
  wireMenu(settingsButton, settingsMenu)
  settingsButton.replaceChildren(icon('settings'), document.createTextNode('settings'))
  // THE ABOUT MENU (about pages design §5), wired before `init()`: its links need no wasm, so a page whose startup
  // failed still reaches the help, the licences and the source. The build line and the source link are this build's
  // (`build-info.ts`), as on every page's footer.
  wireMenu(aboutButton, aboutMenu)
  // PICKING ONE CLOSES THE MENU, as every header menu's item does (`app-header.ts`'s `exampleItems`): the page opens
  // in a new tab, and the app is left as it was, the menu shut and the focus back on its button.
  aboutMenu.addEventListener('click', (e) => {
    if (e.target instanceof Element && e.target.closest('a[href]') !== null) aboutMenu.hidePopover()
  })
  aboutSource.href = BUILD.source
  aboutBuild.textContent = BUILD.label

  // THE STYLE AND PALETTE (Plan 7 part 1, spec §6), wired before `init()` for the appearance toggle's
  // reason: they touch nothing but storage and `<html>`, so they stay live on the startup-failure path.
  // Storage is guarded for the same reason too.
  const readSkinStorage = (key: string): string | null => {
    try {
      return localStorage.getItem(key)
    } catch {
      return null
    }
  }
  const writeSkinStorage = (key: string, value: string): void => {
    try {
      localStorage.setItem(key, value)
    } catch {
      // The choice still holds for this page load; it just will not survive a reload.
    }
  }
  for (const id of STYLE_IDS) styleSelect.append(new Option(STYLE_LABELS[id], id))
  let style = readStyle(readSkinStorage(STYLE_KEY))
  /** The imported palette (Plan 7 part 6b spec §7), or `null` when nothing is imported. */
  let custom = parseCustomPalette(readSkinStorage(CUSTOM_PALETTE_KEY))
  let paletteChoice = readPaletteChoice(readSkinStorage(PALETTE_KEY), custom)
  // `custom` IS LISTED WHILE THE STORE HOLDS A HALF, after the built-in choices, under its halves' names (spec §7.2).
  const listPalettes = (): void => {
    paletteSelect.replaceChildren(
      ...PALETTE_CHOICES.map((id) => new Option(PALETTE_CHOICE_LABELS[id], id)),
      ...(custom === null ? [] : [new Option(customPaletteLabel(custom), 'custom')]),
    )
    paletteSelect.value = paletteChoice
  }
  styleSelect.value = style
  listPalettes()
  // EVERY APPLY REFRESHES THE PRE-PAINT CACHE — FROM WHAT A RELOAD READS, NOT FROM WHAT THIS LOAD DRAWS. The page is
  // drawn from memory; the cache is the palette storage's choice and imported palette resolve to, read as start-up
  // reads them above, so the next load's first frame is the one it goes on to draw. The two differ where storage
  // refused a write: to the imported palette, which says so and lasts this load (spec §7.1), or, silently, to the
  // palette choice (§2.3).
  const applyChosenSkin = (): void => {
    applySkin(document.documentElement, style, paletteChoice, custom)
    const stored = parseCustomPalette(readSkinStorage(CUSTOM_PALETTE_KEY))
    const reload = resolvePalette(readPaletteChoice(readSkinStorage(PALETTE_KEY), stored), stored)
    writeSkinStorage(PALETTE_CSS_KEY, paletteDeclarations(reload))
  }
  applyChosenSkin()
  styleSelect.addEventListener('change', () => {
    style = readStyle(styleSelect.value)
    writeSkinStorage(STYLE_KEY, style)
    applyChosenSkin()
  })
  /** How many palettes the user has picked from the select: a removal's *undo* leaves a choice picked since alone. */
  let palettePicks = 0
  paletteSelect.addEventListener('change', () => {
    palettePicks++
    paletteChoice = readPaletteChoice(paletteSelect.value, custom)
    writeSkinStorage(PALETTE_KEY, paletteChoice)
    applyChosenSkin()
  })
  /**
   * The imported palette's write, which says whether it held — and `null`, the last half removed, removes the key, so
   * an empty store and no store are one state. **NOT SILENT, UNLIKE THE CHOICES'** (spec §7.1): a failed write here
   * loses a scheme the user pasted in, or brings back one the user deleted, so the caller says so.
   */
  const writeCustom = (next: CustomPalette | null): boolean => {
    try {
      if (next === null) localStorage.removeItem(CUSTOM_PALETTE_KEY)
      else localStorage.setItem(CUSTOM_PALETTE_KEY, serializeCustomPalette(next))
      return true
    } catch {
      return false
    }
  }
  /**
   * Put `next` in force as the imported palette, with `choice` as the palette choice — **THE STORE FIRST, AND THE CHOICE
   * ONLY WHEN IT HELD** (spec §7.1). A reload reads both, so a choice saved over a write that failed would read what
   * the store lost: `custom` over a built-in choice with an older import behind it, or the default palette over a half
   * still stored. The page is drawn from memory either way, and the pre-paint cache, as every apply writes it, from what
   * storage holds — so a refused write lasts this load and the reload finds everything as it was; the caller says so.
   */
  const commitCustom = (next: CustomPalette | null, choice: PaletteChoice): boolean => {
    custom = next
    paletteChoice = choice
    const saved = writeCustom(next)
    if (saved) writeSkinStorage(PALETTE_KEY, paletteChoice)
    applyChosenSkin()
    listPalettes()
    return saved
  }
  /** The notice a palette removal drew, offering its *undo*; an apply ends it while it is still up (spec §8.5). */
  let removal: Notice | null = null

  // THE BASE16 IMPORT (Plan 7 part 6b spec §8): the settings menu's last item opens a modal dialog, appended to
  // `<body>` here, closed. Queried here rather than with the mount points above, which the header's own buttons share.
  const importButton = document.querySelector<HTMLButtonElement>('#import-base16')
  if (importButton === null) throw new Error('the page is missing a mount point')
  const base16 = createBase16Dialog({
    settings: settingsButton,
    stored: () => custom,
    shown: () =>
      appearance === 'system' ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : appearance,
    apply: (variant, half) => {
      removal?.dismiss()
      if (!commitCustom(withHalf(custom, variant, half), 'custom')) {
        notices.notify('the imported palette could not be saved; it applies until the page is reloaded')
      }
    },
    /**
     * A REMOVE (spec §8.5): the half goes, and the choice with it only when it was `custom` and no half is left;
     * the page and the pre-paint cache follow at once. The notice's *undo* puts the half back exactly as it was
     * stored, and the choice as it was unless the user has picked a palette since, until the next change to the
     * store ends the offer. A write storage refuses, the removal's or the undo's, lasts this load and says so (spec
     * §7.1).
     */
    remove: (variant) => {
      const half = custom?.[variant]
      if (custom === null || half === undefined) return
      const before = paletteChoice
      const next = withoutHalf(custom, variant)
      const saved = commitCustom(next, next === null && paletteChoice === 'custom' ? DEFAULT_PALETTE : paletteChoice)
      const picks = palettePicks
      removal = notices.notify(
        saved
          ? `${variant} palette ${schemeName(half.name)} removed`
          : 'the removal could not be saved; the palette comes back when the page is reloaded',
        {
          action: {
            label: 'undo',
            // THE REMOVAL WAS MADE FROM THE SETTINGS, SO THE FOCUS GOES BACK THERE, named here rather than left to the
            // line's own fallback, which answers for no gesture.
            fallback: () => settingsButton,
            run: () => {
              // THE CHOICE COMES BACK ONLY IF NO PALETTE WAS PICKED SINCE, BY THE GESTURE AND NOT BY THE VALUE: one the
              // removal did not change needs nothing, and one the user picked while the offer stood is theirs — the
              // removal's own result, picked back, included.
              const choice = palettePicks === picks ? before : paletteChoice
              // A REFUSED UNDO IS SAID AS A REFUSED IMPORT IS, BUT ONLY OVER A REMOVAL THAT WAS SAVED: over one that
              // was not, the store never lost the half, and a reload already brings back what the undo put back.
              if (!commitCustom(withHalf(custom, variant, half), choice) && saved) {
                notices.notify('the undo could not be saved; the palette goes again when the page is reloaded')
              }
            },
          },
        },
      )
    },
  })
  document.body.append(base16.el)
  importButton.addEventListener('click', () => {
    settingsMenu.hidePopover()
    base16.open()
  })

  // WHERE THE APP FAILS TO START WHEN THE WASM WILL NOT LOAD. `init()` fetches the wasm. The session's worker
  // fails too when its module will not load, but not here: its constructor does not throw, and the listener
  // below hears its `error`. With no surface for either, the failure would be a blank page.
  try {
    await init()
  } catch (e) {
    showBanner(root, e)
    throw e
  }

  // Checked once, here, immediately after the module is live. See `assertTokenClasses`.
  assertTokenClasses(tokenClasses() as string[])

  /**
   * **THE COLOURER'S TWO APP-WIDE VALUES, BUILT BEFORE THE EDITOR THAT TAKES A COLOURER.** These are `const`s
   * above its construction.
   *
   * **AFTER `await init()`, WHICH IS WHY THIS IS NOT BESIDE `lspClient` ITSELF.** `captureClasses()` is
   * a wasm export; called before the module is live it throws. `init()` is the line above the token
   * check, and everything that builds an editor is below this one, so this is the whole of the window
   * both constraints leave.
   *
   * ONE REGISTRY FOR THE PAGE, so a grammar is fetched once and a FAILED fetch is remembered as a failure, which is
   * what keeps one broken `.wasm` to one notice (`createGrammarRegistry`'s own doc, design §10).
   */
  // THE APP'S LANGUAGES' TABLES ALONE: the export holds one for every grammar, and the page colours only these.
  const captureTables = classMapFrom(
    (captureClasses() as CaptureTable[]).filter(([id]) => LANGUAGE_IDS.some((language) => language === id)),
  )
  const grammars = createGrammarRegistry({
    onFailure: (id, reason) => notices.notify(`${LANGUAGE_LABEL[id]} is showing uncoloured: ${reason}`),
    // THE SHARED RUNTIME, SO THE SENTENCE IS NOT A LANGUAGE'S — `createGrammarRegistry`'s own doc has
    // the mechanism. One `web-tree-sitter.wasm` that will not fetch leaves the source view uncoloured, and
    // saying that, in `onFailure`'s words, is what design §10 asks for and what is true; a sentence naming a
    // grammar would blame one that did not fail.
    onRuntimeFailure: (reason) => notices.notify(`source is showing uncoloured: ${reason}`),
  })
  /**
   * The source editor's colourer, over the one registry and the one class map.
   *
   * **THE CEILING NOTICE IS WIRED HERE AND THIS IS THE ONLY PLACE THAT BUILDS A COLOURER.** Plan 7 part 3
   * spec §10 gives a document over `COLOUR_CEILING_UNITS` one notice saying it is uncoloured,
   * and keeps its diagnostics running, since in a worker they lag rather than freeze the page; the notice
   * below says only that. The source editor's call site goes through this function rather than spelling
   * the same fields out, and `onCeiling` is required on the type, so a colourer cannot be built without
   * it.
   *
   * THE WORDS ARE `onFailure`'s ABOVE, one clause changed. Both sentences say the same thing about the
   * same editor and differ only in why, which is the umbrella's rule that every user-visible word is
   * already the app's.
   */
  const colourFor = (languageId: LanguageId) =>
    treeSitterColour({
      languageId,
      registry: grammars,
      classes: () => captureTables,
      onCeiling: (id) =>
        notices.notify(`${LANGUAGE_LABEL[id]} is showing uncoloured: this document is too large to colour`),
    })

  /** The build's encodings: all that the one of a program stored, or of a link made, before views had flags may be. */
  const encodingNames = encodings() as string[]
  /** The widths a run can be pinned to: all that the one of such a program or link may be. */
  const widths = fieldWidths() as number[]

  /** The stored program's raw text, or `null` where storage refuses the read, which reads as a first visit. */
  const readProgramStorage = (): string | null => {
    try {
      return localStorage.getItem(PROGRAM_STORAGE_KEY)
    } catch {
      return null
    }
  }
  forgetCopies()
  /**
   * THE PROGRAM STORAGE OPENS ON — Plan 7 part 6a spec §4.4: the stored one if `parseProgram` takes it, otherwise the
   * first-load example under the default encoding. A refusal is silent, since it cannot be told from a first visit
   * (`program-store.ts`'s own doc).
   */
  const storedProgram: StoredProgram = parseProgram(readProgramStorage(), encodingNames, widths) ?? {
    text: FIRST_LOAD.text,
    language: FIRST_LOAD.language,
    currying: 'curried',
    ...DEFAULT_SETTINGS,
  }
  /**
   * A LINK IN THE PAGE'S FRAGMENT — Plan 7 part 6a spec §5.3, read before either store is taken from, since a link
   * takes precedence over both: what it opens, or `null` on a page with no link.
   */
  const startLink = isLink(location.hash) ? await decodeLink(location.hash, encodingNames, widths, acceptsLine) : null
  /**
   * THE PROGRAM THE PAGE OPENS ON: a link's, whole or alone (spec §5.3), otherwise `storedProgram`. **A LINK'S CURRYING
   * IS ALWAYS ITS OWN**, never storage's: a link without one opens curried, as it ran. What its runs are compiled under
   * is `restored`'s, below.
   */
  const loaded: ProgramText =
    startLink === null || startLink.kind === 'unreadable' ? storedProgram : textOfLink(startLink)
  /**
   * THE LANGUAGE THE PROGRAM IS WRITTEN IN: what a compile, the source editor's colours and the language server read it
   * as. **SET BY THE EDITOR'S UPDATE LISTENER ALONE** (`takeLanguage`), from the transaction that changed it: a pick's or
   * a link's, or the editor's own undo or redo stepping over one.
   */
  let programLanguage: LanguageId = loaded.language
  /**
   * HOW AN rxML PROGRAM'S FUNCTIONS TAKE THEIR ARGUMENTS: the source view's `⋯` chooses it, a pick, a link or an undo
   * replaces it with the program they put in, and a compile reads it as it posts. **SET BY THE EDITOR'S UPDATE LISTENER
   * ALONE** (`takeCurrying`), as the language is, so that the compiles, the language server, the menu and the editor's
   * history have the same one.
   */
  let programCurrying: Currying = loaded.currying
  /**
   * The currying the program in the editor has, which is what is compiled, stored and shared: `programCurrying` for an
   * rxML program, and curried for any other. **A LINK OR A STORED PROGRAM CAN NAME A MODE IN ANOTHER LANGUAGE**, whose
   * view has no group to show it or change it.
   */
  const curryingNow = (): Currying => (programLanguage === 'redextape_ml' ? programCurrying : 'curried')
  /** What the program is now, apart from what its views compile it under. */
  const programNow = (): ProgramText => ({
    text: view.state.doc.toString(),
    language: programLanguage,
    currying: curryingNow(),
  })

  // `localStorage` ACCESS IS GUARDED, same reason and same shape as `readAppearanceStorage`/
  // `writeAppearanceStorage` above: it throws in some privacy modes, and a layout is a preference —
  // design §4.4 says a failure to persist or restore one must stay silent to the user, not blank the
  // page or block the app from starting. The flags in it are not one: `persistWorkspace` speaks for them.
  const readLayoutStorage = (): string | null => {
    try {
      return localStorage.getItem(LAYOUT_STORAGE_KEY)
    } catch {
      return null
    }
  }
  /** Store the layout: `null` where storage took it, or why it did not. */
  const writeLayoutStorage = (raw: string): Refusal | null => {
    try {
      localStorage.setItem(LAYOUT_STORAGE_KEY, raw)
      return null
    } catch (thrown) {
      return refusalOf(thrown)
    }
  }

  /**
   * The views area's shape, which decides how a combination's first two views sit (`layout.ts`'s `defaultArrangement`):
   * measured each time a default is built and never stored, since the tree it gave is.
   */
  const viewsShape = () => shapeOf(root.getBoundingClientRect())
  /**
   * The workspace storage opens on: the stored one if there is a usable value there, the default otherwise. One stored
   * before views had flags takes the settings of the program stored beside it.
   */
  const storedWorkspace = withSettingsAsFlags(
    parseWorkspace(readLayoutStorage(), acceptsLine) ?? defaultWorkspace(viewsShape()),
    storedProgram,
  )
  /**
   * THE WORKSPACE — a link's where one opens whole (Plan 7 part 6a spec §5.3), otherwise restored from `localStorage`
   * if there is a usable value there (a version 1 layout is migrated: `workspace.ts`'s `parseWorkspace`), the default
   * otherwise.
   *
   * **`tree` STAYS ITS OWN `let`, AND `ws` HOLDS THE REST.** `pane-host.ts` reads and writes the tree through
   * `getTree`/`setTree` on every gesture, and its doc argues why the tree has one owner; folding it into `ws`
   * would move that owner without changing anything a reader could see. `persistWorkspace` joins the two at
   * the one moment they are written.
   *
   * **ITS `flags` ARE THE ONE PLACE A COMPILE SETTING IS KEPT.**
   */
  const restored =
    startLink?.kind === 'whole'
      ? withSettingsAsFlags(startLink.workspace, startLink)
      : startLink?.kind === 'program'
        ? { ...storedWorkspace, flags: withLines(storedWorkspace, linesAlone(startLink, storedWorkspace)) }
        : storedWorkspace
  let tree: LayoutNode = restored.tree
  let ws: Omit<Workspace, 'tree'> = {
    switches: restored.switches,
    speed: restored.speed,
    focused: restored.focused,
    panels: restored.panels,
    panelSizes: restored.panelSizes,
    inspector: restored.inspector,
    display: restored.display,
    tmDisplay: restored.tmDisplay,
    clifDisplay: restored.clifDisplay,
    asmDisplay: restored.asmDisplay,
    flags: restored.flags,
    arrangements: restored.arrangements,
  }
  /**
   * The lines in force, by whose each is, read again once the views or their flags are not those they were read from.
   */
  let lines: { readonly of: readonly unknown[]; readonly taken: Map<string, TakenLine> } = { of: [], taken: new Map() }
  const lineHeld = (whose: string, read: () => ViewFlags): TakenLine => {
    const of = [tree, ws.arrangements, ws.flags]
    if (of.some((part, i) => part !== lines.of[i])) lines = { of, taken: new Map() }
    const held = lines.taken.get(whose)
    if (held !== undefined) return held
    const { kind, line } = read()
    const taken = takenLine(kind, line)
    lines.taken.set(whose, taken)
    return taken
  }
  /** The line of the first view of `kind`. */
  const lineNow = (kind: FlagKind): TakenLine => lineHeld(kind, () => ({ kind, line: kindLine({ tree, ...ws }, kind) }))
  /** The line of `leaf`'s view, of `kind`. */
  const viewLine = (leaf: LeafId, kind: FlagKind): TakenLine =>
    lineHeld(`${kind} ${leaf}`, () => ({ kind, line: flagsOf(ws, leaf, kind) }))
  const runAt = ({ key, line }: TakenLine): NamedRun => ({ key, flags: line })
  /** The run that `leaf`'s view, of `kind`, is to show. */
  const viewRun = (leaf: LeafId, kind: ViewKind): NamedRun =>
    kind === 'lambda' ? { key: LAMBDA_KEY, flags: '' } : runAt(viewLine(leaf, kind))
  /**
   * The run of `leg` that the page has whether or not a view shows one, for the results line: the first view's. **WITH
   * NONE ON SCREEN, A HIDDEN ONE'S**, so that hiding every view of a kind keeps its result.
   */
  const pageRun = (leg: 'rxm' | 'tm'): NamedRun =>
    runAt(lineHeld(`page ${leg}`, () => viewsOfLeg({ tree, ...ws }, leg)[0] ?? { kind: leg, line: DEFAULT_LINE[leg] }))
  const pageKeys = (): Record<'rxm' | 'tm', LegKey> => ({ rxm: pageRun('rxm').key, tm: pageRun('tm').key })
  /** The page's own runs, as the last compile posted names them, which the next `compiled` answers. */
  let postedKeys = pageKeys()
  /**
   * Those that last had something to say: of the last compile answered, whether or not the program can run them, or
   * asked for since (`takeAnsweredKeys`).
   */
  let answeredKeys = postedKeys
  /** What the views and the results line are to show, as `view-legs.ts` takes it. */
  const viewWants = (): readonly ViewWant[] => [
    { id: 'rxm', kind: 'rxm', ...pageRun('rxm') },
    { id: 'tm', kind: 'tm', ...pageRun('tm') },
    ...leaves(tree).flatMap(({ id, pane }) => (pane === 'source' ? [] : [{ id, kind: pane, ...viewRun(id, pane) }])),
  ]
  /** The runs that the live views, parked ones too, and the results line are to show. */
  const runsWanted = (): ReadonlySet<LegKey> => {
    const live = [...liveLeaves(tree, ws.arrangements)]
    const ofViews = live.flatMap(([leaf, kind]) => (kind === 'source' ? [] : [viewRun(leaf, kind).key]))
    return new Set([LAMBDA_KEY, ...Object.values(pageKeys()), ...ofViews])
  }
  /**
   * The views of the tree in force: one on a Stage tab not selected counts and one parked by another arrangement does
   * not, since a leg records only for a view the page holds.
   */
  const arrangedViews = (): PaneEntry<ViewKind>[] => panes.all().filter((p) => arranged(p.id))
  /** Where the `pkg-clif` load stands, which a CLIF view says while it has no listing. */
  let clifLoadState: ClifLoad = 'idle'
  /** Per-target package load state (`x86-64` includes Blink; `arm64` never loads Blink). */
  const asmLoadState: Record<McTarget, AsmLoadState> = {
    'x86-64': { state: 'idle', error: null },
    arm64: { state: 'idle', error: null },
  }
  const askedLlvmKeys = new Set<LegKey>()
  const cachedLlvmKeys = new Set<LegKey>()
  const dropUnusedLlvm = (): void => {
    const arrangedKeys = new Set<LegKey>()
    const allPaneKeys = new Set<LegKey>()
    for (const p of panes.of('llvm')) {
      const key = p.slot.rxmKey ?? DEFAULT_RXM_KEY
      allPaneKeys.add(key)
      if (arranged(p.id)) arrangedKeys.add(key)
    }
    // A view that waits to go to another run has asked for its IR already.
    for (const { kind, key } of viewWants()) {
      if (kind !== 'llvm') continue
      allPaneKeys.add(key)
      arrangedKeys.add(key)
    }
    for (const key of [...askedLlvmKeys]) {
      if (arrangedKeys.has(key)) continue
      askedLlvmKeys.delete(key)
      if (session.client.awaitingRun) continue
      session.client.dropLeg(`llvm:${key}`)
      llvmIr.unask(key)
    }
    for (const key of [...cachedLlvmKeys]) {
      if (allPaneKeys.has(key)) continue
      cachedLlvmKeys.delete(key)
      // Keep cached IR while a pane is only parked (`allPaneKeys`) so unparking across a recompile still holds it.
      llvmIr.drop(key)
    }
  }
  /**
   * The program's LLVM IR modules, one per rxm key an llvm view shows: asked of the program's worker.
   * **THUNKS OVER `session`**, which is declared below and read only once a view draws or a toggle shows intent.
   */
  const llvmIr = new LlvmIr({
    gen: () => session.client.gen,
    load: () => session.client.llvmLoad(),
    ask: (rxmKey, flags) => {
      askedLlvmKeys.add(rxmKey)
      cachedLlvmKeys.add(rxmKey)
      session.client.llvmIr(rxmKey, flags)
    },
  })
  /**
   * **THE ONE PLACE THE PAGE SAYS `loading` ITSELF**, and it asks the worker for the load as it does, which the worker
   * always answers with a `clif-load`; the worker says when any other load starts. Only from `idle` or `failed`, since
   * a load asked for or in needs no other.
   *
   * **FROM `failed` IT ASKS WHAT RETRY ASKS TOO**: the pass that failed built no stepper, and a load alone builds none,
   * so a CLIF view shown would say it loads after the load was in, with no Retry left to ask for its listing. **THE
   * LOAD IS POSTED FIRST**, so the request's own load shares it or follows it, and the last `clif-load` heard is the
   * request's: a load that answered `ready` after the request's had failed would leave the view on loading as well.
   */
  const askClifLoad = (): void => {
    if (clifLoadState !== 'idle' && clifLoadState !== 'failed') return
    const failed = clifLoadState === 'failed'
    clifLoadState = 'loading'
    session.client.clifLoad()
    if (failed) viewLegs.retry('clif')
    draw()
  }

  /** Preload `target`'s asm package (never loads Blink when `target === 'arm64'`), or retry after a failed load. */
  const askAsmLoad = (target: McTarget): void => {
    const current = asmLoadState[target]
    if (current.state !== 'idle' && current.state !== 'failed') return
    const failed = current.state === 'failed'
    asmLoadState[target] = { state: 'loading', error: null }
    session.client.asmLoad(target)
    if (failed) viewLegs.retry(target)
    draw()
  }

  let view: EditorView
  /** The source editor's document, under its language's extension. Never fetched, never parsed — see `documentUri`. */
  const sourceUri = (): string => documentUri(SOURCE_LEAF, programLanguage)

  /**
   * BOTH `let`, NOT `const` — DECLARED HERE SO `transport` BELOW CAN CLOSE OVER THEM THROUGH THUNKS BEFORE EITHER IS
   * ASSIGNED. `transport.events(...)` builds the click handlers the panes are CONSTRUCTED with, so `transport` has to
   * exist before any pane does — but `linkWiring` (`link-wiring.ts`) takes `panes` as a value, built below
   * `createTransport`, and `draw` (`draw.ts`) takes `linkWiring` as one, so neither can be built until after those are.
   * `createTransport` therefore sees only thunks for both (`transport.ts`'s own doc has the reason `linkWiring` needs
   * one at all, not only `draw`). Assigned once each, in that order, below.
   */
  let draw: () => void
  let linkWiring: LinkWiring
  /**
   * Whether the page is taking a reply, and whether a draw was asked for meanwhile. **ONE DRAW, ONCE `viewLegs` HAS
   * HEARD IT TOO**: `replies` empties a run the views are about to leave, and drawn then, a step button would be
   * disabled for that draw and lose the focus.
   */
  let taking = false
  let drawOwed = false

  /**
   * THE PROGRAM'S LAST RESULT (Plan 7 part 2 spec §9) — stored by `replies.ts`'s `setProgram`, rendered by
   * `draw()` into the strip's readout.
   */
  let program: ProgramResult | null = null
  const readout = createReadout(results, stripBar)

  /**
   * THE PROGRAM'S WORKER, BUILT ONCE AND NEVER ENDED: `session-worker.ts`, resolved against `import.meta.url` so the
   * bundler rewrites the URL. Built here, where `root` is, because what its load failure looks like needs `root`.
   */
  const worker = new Worker(new URL('./session-worker.ts', import.meta.url), { type: 'module' })
  // THE WORKER HALF OF 5a design §6's LOAD-FAILURE ROW, and it is not the same failure as
  // `init()`'s. A worker whose module fails to load does not throw from the constructor — it fires
  // `error` on the handle, asynchronously, and nothing else in this file would ever hear it. Without
  // this the pane sits on "running…" forever, which is the same blank-page problem one layer in.
  worker.addEventListener('error', (e) => showBanner(root, e instanceof ErrorEvent ? (e.error ?? e.message) : e))

  // THE PROGRAM'S SESSION: its client and the legs its frames land in.
  //
  // ASSEMBLED HERE, BELOW `worker`, because the session owns its client and the client cannot exist before its
  // worker does. The legs are initialised inline because a session's legs and its client are one thing,
  // and splitting them across two hundred lines would let them drift apart into unrelated locals.
  const session: Session = createSession(
    new SessionClient(
      worker,
      (reply: RunReply) => {
        if (reply.kind === 'compiled') answeredKeys = postedKeys
        if (reply.kind === 'compiled' || reply.kind === 'no-session' || reply.kind === 'worker-error') {
          // A view parked by another arrangement has no leg to be told by, so it is seeded anew when it comes back.
          for (const p of panes.all()) if (!arranged(p.id)) unseen.add(p.pane)
        }
        taking = true
        try {
          replies.onReply(reply)
          viewLegs.heard(reply)
        } finally {
          taking = false
        }
        if (drawOwed) draw()
        // A LINK'S POSITIONS HEAR EACH REPLY AFTER THE APP HAS TAKEN IT IN, so a frames reply's frames are in their
        // ring.
        positions.onReply(reply)
      },
      () => draw(),
    ),
    // NOTHING COMPILED YET, so no programs: `compiled` fills each leg's. See `Session.programs` for what reads them.
    {
      bytes: HISTORY_BYTES,
      legs: [
        [LAMBDA_KEY, freshLeg('lambda', HISTORY_BYTES, { available: false, reason: '' })],
        [answeredKeys.rxm, freshLeg('rxm', HISTORY_BYTES, { available: false, reason: '' })],
        [answeredKeys.tm, freshLeg('tm', HISTORY_BYTES, { available: false, reason: '' })],
      ],
    },
  )
  /**
   * The key that `leaf`'s view of `kind`, put on the page now, starts on: its own run's, or, where a view beside it is
   * to leave another run for that one, what that view shows, so that the two go there together. **WHILE A COMPILE IS
   * AWAITED, ELSE ANY RUN OF ITS LEG THE PAGE STILL HOLDS**: every view shows the program before then, and those an
   * opened link builds are not to start empty.
   */
  const keyFor = (leaf: LeafId, kind: ViewKind): LegKey => {
    const { key: own } = viewRun(leaf, kind)
    const has = (key: LegKey): boolean => legOfKey(key) === legOfKey(own) && !isBlank(session, key)
    const beside = arrangedViews().find(({ slot }) => has(slot.key) && viewLegs.nextOf(slot) === own)
    if (beside !== undefined) return beside.slot.key
    if (has(own) || !session.client.awaitingRun) return own
    return [...session.legs.keys()].find(has) ?? own
  }
  /** Where the program's play heads are, which `draw()` reports and its worker hears through its client. */
  const heads = createHeadReporter({ post: (head) => session.client.head(head) })
  /** The program's heads posted at once, not at the draw's frame: what a run's start reports (`startRun`). */
  const headsNow = (): void => heads.now(() => headsOf(session.legs))
  /** The λ trees the views draw (spec §4) — one cache, asked through the program's client. */
  const trees = new LambdaTrees(session.client)
  /** `replies.ts`'s `UnseenViews`: views it adds, and `draw()` seeds and removes. */
  const unseen: UnseenViews = new WeakSet()
  /** The runs the results line has an entry for, as of the last `forgetParts`. */
  let resultEntries: readonly ResultEntry[] = []
  /**
   * Take each run let go of out of the stored result, and hold what it says of each being left (`withoutGone`). **THE
   * ENTRIES IT GOES BY ARE THE READOUT'S TOO**: all that counts no longer after it is a run whose hold ended with no
   * counted part of its own, and the readout has no rows for one of those.
   */
  const forgetParts = (): void => {
    resultEntries = viewLegs.entries((key) => isCounted(program, key))
    program = withoutGone(program, session.legs, resultEntries)
  }
  /** Go on to each of the page's own runs that has something to say. */
  const takeAnsweredKeys = (): void => {
    if (session.client.awaitingRun) return
    const now = pageKeys()
    const answered = (leg: 'rxm' | 'tm'): LegKey => (isBlank(session, now[leg]) ? answeredKeys[leg] : now[leg])
    answeredKeys = { rxm: answered('rxm'), tm: answered('tm') }
  }

  /**
   * TRANSPORT, BEFORE ANY PANE — its `events(...)` is what each pane is constructed with, so it has
   * to exist first. `draw` and `linkWiring` are thunks, for the reason the `let`s above give.
   */
  const transport = createTransport({
    session,
    draw: () => draw(),
    heads: headsNow,
    // A THUNK OVER `ws`, WHICH `main()` DECLARES FURTHER DOWN, and safe because the player reads it only during
    // playback, long after `main()` has run.
    speed: () => ws.speed,
    setSpeed: (s: Speed) => {
      ws = { ...ws, speed: s }
      persistWorkspace()
      draw()
    },
    viewFlags: (leaf, kind) =>
      isFlagKind(kind)
        ? {
            kind,
            current: () => flagsOf(ws, leaf, kind),
            // A THUNK over `applyLine`, declared below with the notices it ends, and called only at a gesture, long
            // after `main()` has run.
            apply: (line) => applyLine(leaf, kind, line),
          }
        : undefined,
    clifLoad: {
      state: () => clifLoadState,
      retry: () => {
        viewLegs.retry('clif')
        draw()
      },
    },
    llvm: llvmIr,
    flagsOf: (key) => viewLegs.flagsOf(key),
    leaving: (slot) => viewLegs.nextOf(slot) !== slot.key,
    pressed: (slot) => viewLegs.pressed(slot),
    asmIntent: (target) => askAsmLoad(target),
    asmLoad: (leaf) => {
      const target = () => viewLine(leaf, 'asm').target
      return { target, state: () => asmLoadState[target()], retry: () => askAsmLoad(target()) }
    },
    linkWiring: () => linkWiring,
  })

  /**
   * THE PANE COLLECTION — built empty, before any pane exists, and handed to every later factory as a
   * reference rather than a value. `pane-host.ts`'s `applyLayout` is the only thing that ever calls
   * `.add`/`.remove` on it; `linkWiring`/`draw`/`compile`/`replies` just hold onto the same object and
   * read it live, which is what makes them tolerant of it being empty at construction time.
   */
  const panes = new PaneCollection()

  /** The program's legs as the views want them: every leg but λ's is asked for, moved to and dropped here. */
  const viewLegs = createViewLegs({
    session,
    wants: viewWants,
    shown: arrangedViews,
    llvm: llvmIr,
    links: () => linkWiring.index,
    linkSteps: () => positions,
    play: transport.toggle,
    heads: headsNow,
    moved: (views) => {
      for (const { pane } of views) unseen.add(pane)
      dropUnusedLlvm()
      draw()
    },
  })

  /**
   * THE SOURCE PANE'S HOST, PRE-SEEDED RATHER THAN LEFT TO `hostFor`'s GENERIC BRANCH. `#editor` is the
   * element `view` is constructed against below — `index.html` ships it as a bare top-level node rather
   * than nested under a `#source` section, because that section is not in the markup at all (the tree
   * builds it). Moving it here, once, before `applyLayout` ever runs, is what lets
   * `hostFor('source', 'source')` find this entry already in `hosts` and return it rather than building
   * an empty section with nothing inside it — the source leaf is chrome around an editor `main.ts`
   * already owns, not a `PaneView` `applyLayout` constructs.
   *
   * **`#link-status` DOES NOT MOVE IN HERE BESIDE IT.** This host ships a close control, and `hostFor`'s
   * detach-not-destroy rule takes the whole subtree out of the document when the source leaf closes;
   * `createLinkWiring` captures the status element once at construction, so every write after that close
   * would land in a node that had left the page. What is pinned is about a construct lit in every view rather than
   * about this one, so the line stays where `index.html` declares it — inside `footer.strip`, after `#results`
   * (spec §9), outside every host `hostFor` can detach.
   */
  const sourceHost = document.createElement('section')
  sourceHost.className = 'pane'
  sourceHost.dataset.leaf = SOURCE_LEAF
  sourceHost.dataset.kind = 'source'
  const sourceHeader = sourceViewHeader()
  sourceHeader.setLanguage(programLanguage)
  /**
   * THE SOURCE VIEW'S OWN `✕` — `splitLeaf`'s doc records why source is refused a SPLIT
   * and not a close: there is one editor, so there is nothing to duplicate into, but closing the source
   * pane is exactly `hostFor`'s detach-not-destroy rule doing its job — the editor and its text wait in
   * `hosts` and come back intact the moment the leaf does. `reset preset` brings it back at the cost of
   * every other pane on the page; a split from any other view's menu (`tests/browser/pane-picker.test.ts`)
   * brings it back at no cost, and the header's `source` toggle brings it back too.
   *
   * A SEPARATE `viewMenu` INSTANCE, NOT ROUTED THROUGH `paneEvents`, BECAUSE THE SOURCE PANE HAS
   * NO `PaneSlot`. `paneEvents` is built for a `(LeafId, PaneSlot<K>)` pair — `applyLayout`'s own `if
   * (l.pane === 'source') continue` is exactly the statement that no such pair exists for this leaf —
   * so the closure here re-states `close`'s two lines directly against `SOURCE_LEAF` rather than
   * manufacturing a slot that would have nothing to resolve. (That constant is `layout.ts`'s, and
   * its own doc has the reason: `pane-host.ts`'s `split` can CREATE a source leaf, so the id this handler
   * closes over and the id that split mints have to be the same id in a way two literals cannot promise.)
   *
   * `format`, `close` AND `move`, NOT SPLIT — a `viewMenu` builds only the items it is given handlers for, so the
   * source view's `⋯` never offers a split (`splitLeaf`'s own refusal). `update`'s second argument says whether the
   * views are tiled, which puts the move items in the menu.
   */
  /**
   * A LAYOUT CHANGE, SAID AS A NOTICE (Plan 7 part 2 spec §11) — `pane-host.ts` reports a split, a close, a
   * switch and a move; the source view's own close, below, reports through this too.
   */
  const layoutChanged = (e: LayoutEvent): void => {
    const say = (c: PaneChoice): string => (c.kind === 'source' ? 'source' : VIEW_NAME[c.kind])
    if (e.kind === 'added') notices.notify(`view added — ${say(e.shows)}`)
    else if (e.kind === 'closed') notices.notify(`view closed — ${say(e.showed)}`)
    else if (e.kind === 'moved') notices.notify(`view moved ${e.direction} — ${viewTitle(e.leaf)}`)
    else notices.notify(`view now shows ${say(e.shows)}`)
  }
  /**
   * Whether the workspace is *custom*: its switches match no preset. **ITS MENU HAS NO *RESET PRESET* THEN**
   * (`app-header.ts`'s `workspaceItems` leaves the item out until a preset is chosen), so a notice that names the
   * reset as the way to make room names that step first, where it would have sent a reader to an item that is not
   * there.
   */
  const customWorkspace = (): boolean => presetOf(ws.switches) === null
  /**
   * AN ADD REFUSED, SAID AS A NOTICE AND NOTHING ELSE (the user's decision, 2026-10-04): what stopped it and what would
   * let it through, naming the view by its title as its selector spells it (`viewTitle`, declared below and read only
   * at a click). The controls stay enabled — a window widened or a view closed is the next try's room.
   *
   * **A FULL WORKSPACE'S NOTICE DOES NOT PROMISE THAT A CLOSE MAKES ROOM.** The bound is on every live view (the view
   * layouts spec §5.6), and a `✕` does not always take one away: on a kind's last view it leaves the tree before it
   * remembered, with the closed view's leaf in it, and a view another arrangement holds stays live too. Told only to
   * "close one to add another", a user whose close made no room would be refused the next add in the same words. So
   * the notice counts the views that are not on screen, and names *reset preset* for a close that makes no room: it
   * forgets every arrangement, and so always makes some.
   *
   * **A CUSTOM WORKSPACE IS TOLD TO CHOOSE A PRESET FIRST**: its menu has no *reset preset* (`customWorkspace`'s
   * doc).
   */
  const refused = (r: AddRefused): void => {
    if (r.why === 'full') {
      const live = liveLeaves(tree, ws.arrangements).size
      const off = live - leaves(tree).length
      const holds = off === 0 ? `${live} views` : `${live} views, ${off} of them not on screen`
      const reset = customWorkspace() ? 'choose a preset and reset preset' : 'reset preset'
      const remedy = `close one to add another, or ${reset} if that makes no room`
      notices.notify(`the workspace holds ${holds}, the most it can keep — ${remedy}`)
      return
    }
    const title = viewTitle(r.leaf)
    // THE REMEDY NAMES THE AXIS THAT RAN OUT, NOT THE ONE THE ADD DIVIDES: a split down of a view under 160 px wide is
    // refused as narrow, and only a wider window lets it through.
    const remedy = r.why === 'short' ? 'make the window taller' : 'widen the window'
    notices.notify(`no room to split ${title} — close a view or ${remedy}`)
  }
  /** Whether the program's language has a formatter: redextape alone does (core's `format_in`). */
  const sourceFormats = (): boolean => programLanguage === 'redextape'
  const sourceMenu = viewMenu(sourceHeader.actions, {
    formats: sourceFormats,
    format: () => {
      const asked = view.state.doc
      lspClient
        .format(sourceUri())
        .then((edits) => applyEdits(view, edits, asked))
        .catch(() => {
          // The client has already said the server is gone, or the document closed before its answer, which has
          // nothing to format; this is one gesture, not a second report.
        })
    },
    close: () => {
      const neighbour = neighbourOf(tree, SOURCE_LEAF)
      enterTree(closeLeaf(tree, SOURCE_LEAF))
      // `focusView`, NOT `applyLayout` THEN `focusPane` — its own doc has why the order matters on the
      // stage. The other order is safe only while the leaf `neighbourOf` names and the view that becomes
      // focused are the same leaf.
      paneHost.focusView(neighbour)
      layoutChanged({ kind: 'closed', leaf: SOURCE_LEAF, showed: { kind: 'source' } })
    },
    // THUNKS OVER `paneHost`, which is built below and reached only from the open menu.
    move: {
      go: (direction) => paneHost.moveOf(SOURCE_LEAF).go(direction),
      refusal: (direction) => paneHost.moveOf(SOURCE_LEAF).refusal(direction),
    },
  })
  // ONLY rxML READS IT, so only an rxML program's view offers it. `pick` IS A THUNK over `chooseCurrying`, declared
  // below with the notices it ends.
  const sourceCurrying = sourceMenu.addGroup(
    {
      label: CURRYING_SETTING,
      description: 'how the program’s functions take their arguments; a choice recompiles the program',
      choices: CURRYING_MODES.map((mode) => ({ value: mode, label: CURRYING_NAME[mode] })),
      current: () => programCurrying,
      pick: (mode) => chooseCurrying(knownCurrying(mode) ?? programCurrying),
    },
    () => programLanguage === 'redextape_ml',
  )
  const sourceLayout = { update: (canClose: boolean, tiled: boolean) => sourceMenu.setLayout(canClose, tiled) }
  sourceHost.append(sourceHeader.el, editorHost)
  // THE SOURCE VIEW CAN HOLD THE FOCUS TOO (spec §3: `focused` is any leaf): the Stage shows the focused view, and
  // a rebuild that takes the focus off the page gives it back there. Not `markActive`: that one is per kind, and the
  // source view is of no view kind (`hostFor`'s own comment in `pane-host.ts` has the argument).
  sourceHost.addEventListener('focusin', () => {
    if (ws.focused === SOURCE_LEAF) return
    ws = { ...ws, focused: SOURCE_LEAF }
    persistWorkspace()
    draw()
  })

  /**
   * The notice line's resting sentence about storage (`unsaved.ts`). **A RESTING STATE, NOT A NOTICE**:
   * every notice is replaced by the next gesture's, and a refused write lasts as long as the storage's condition does.
   */
  const unsaved = createUnsaved((line) => notices.rest(line))

  /**
   * What a reload would open on: the last program a write stored, or the one storage opened on while none has been —
   * the stored one, or the first-load example where nothing was stored or `parseProgram` refused what was. A link's
   * program is not it until a write stores it: its fragment is cleared once it opens (spec §5.3).
   */
  let restorable: ProgramText = storedProgram

  /**
   * Store the program, as each compile posts it (Plan 7 part 6a spec §4.3). What it is compiled under is the views'
   * flags, which `persistWorkspace` stores.
   *
   * **A REFUSED WRITE IS REPORTED ONLY WHILE THE PROGRAM DIFFERS FROM WHAT A RELOAD WOULD RESTORE** (spec row 17). A
   * program a reload would not give back is work not yet saved; the first-load example, or a stored program only looked
   * at, is not — so a visitor on blocked storage who only looks at the example sees no resting line, and one who edits
   * it is told from their first edit's write on. **COMPARED AT EVERY WRITE RATHER THAN LATCHED**, so an edit undone
   * before its write never counts, and a program edited away and back is taken back off the line: a reload would
   * restore exactly what the page shows. That refines row 17's "changed from what was loaded", under which a change
   * once made was reported for the rest of the page load.
   */
  const writeProgramStorage = (program: ProgramText): void => {
    try {
      localStorage.setItem(PROGRAM_STORAGE_KEY, serializeProgramBesideFlags(program))
      restorable = program
      unsaved.saved('program')
    } catch (thrown) {
      const differs =
        program.text !== restorable.text ||
        program.language !== restorable.language ||
        program.currying !== restorable.currying
      if (differs) unsaved.refused('program', refusalOf(thrown))
      else unsaved.saved('program')
    }
  }

  /**
   * Whether the tree on screen holds the view `id` — false for a view kept alive in an arrangement the workspace
   * remembers. The surfaces the views share ask it: the step bar, the link status line and the running focuses each
   * describe what is arranged on screen, in tiles or as Stage's tabs, and never a view no one can reach.
   * `pane-host.ts`'s `laidOut` asks it of the tree `applyLayout` last drew.
   */
  const arranged = (id: LeafId): boolean => leaves(tree).some((l) => l.id === id)
  /**
   * Put the source view's own elements back as they are built: its outline closed, its regions at the heights they
   * start with, no panel maximised. Set once those exist, further down.
   *
   * **THE SOURCE VIEW IS THE ONE VIEW THE PAGE KEEPS.** A `✕` drops what the workspace stores for a view, and any
   * other view is built again for the leaf its toggle shows next. The source view's elements are the page's for its
   * life, so without this they would keep the outline open and the boundary where it was dragged for a workspace that
   * stored neither, and the next drag would write the dropped shares back.
   */
  let sourceClosed: () => void = () => {}
  /**
   * Make `change`, and drop a link's position in each run it has the views come to (`LinkPositions.forget`). One in a
   * run they leave is not gone to any more (`runsWanted`).
   */
  const changingRuns = (change: () => void): void => {
    const was = runsWanted()
    change()
    for (const key of runsWanted()) if (!was.has(key)) positions.forget(key)
  }
  /** Put each live view, parked ones too, on the line `lineFor` gives it. */
  const setLines = (lineFor: LineFor): void => {
    ws = { ...ws, flags: withLines({ tree, ...ws }, lineFor) }
  }
  /**
   * The views closed by a `✕` that a remembered arrangement still holds. **EACH FOLLOWS THE FIRST LIVE VIEW OF ITS
   * KIND** until an arrangement brings it back: on a line of its own, it would give the page that line's result once
   * the others are hidden.
   */
  let closedYetHeld: ReadonlySet<LeafId> = new Set()
  /** Put each of them on the line of the view it follows, where there is one. */
  const syncClosed = (): void => {
    const lineFor = linesOf({ tree, ...ws }, closedYetHeld)
    setLines((leaf, kind, own) => (closedYetHeld.has(leaf) ? lineFor(leaf, kind, own) : own))
  }
  /** Give the new view `to` the line of `from`, a view of its kind that it was split from. */
  const copyLine = (from: LeafId, to: LeafId, kind: ViewKind): void => {
    if (kind === 'lambda') return
    const line = flagsOf(ws, from, kind)
    setLines((leaf, _, own) => (leaf === to ? line : own))
  }
  /**
   * PUT `next` ON SCREEN — the one place a gesture writes the tree (the view layouts spec §4.3): `arrangements.ts`'s
   * `enter`, which remembers the tree left under its own combination where `next` shows another. A divider, a
   * split, a title pick and `✕` reach it through `pane-host.ts`'s `setTree`; the source view's own `✕` and
   * a switch call it here.
   *
   * **NOT *RESET PRESET* AND NOT AN OPENED LINK**: each replaces the workspace whole, what it remembers included, and
   * writes `tree` and `ws` together.
   *
   * **A VIEW AN EDIT TAKES OUT OF THE TREE IS CLOSED, AND ITS PANEL STATE, DISPLAY AND FLAGS GO WITH IT** — unless the
   * write is a switch's (`parks`), whose views are only off the screen. The tree a `✕` left is remembered, so the
   * closed view's id is still a live one by `liveLeaves`' test and `normaliseWorkspace` would keep its state for the
   * view built there next; `tests/browser/workspace-restore.test.ts`'s "does not give a re-minted view the panel
   * state of the one that closed" is that case.
   */
  const enterTree = (next: LayoutNode, parks = false): void =>
    changingRuns(() => {
      const entered = enter({ tree, arrangements: ws.arrangements }, next)
      const kept = new Set(leaves(parks ? tree : next).map((l) => l.id))
      const closed = new Set(
        leaves(tree)
          .map((l) => l.id)
          .filter((id) => !kept.has(id)),
      )
      if (closed.size > 0) {
        ws = withLegDisplaysKept(
          {
            ...ws,
            panels: without(ws.panels, closed),
            panelSizes: without(ws.panelSizes, closed),
            flags: ws.flags && without(ws.flags, closed),
          },
          (leaf) => !closed.has(leaf),
        )
        if (closed.has(SOURCE_LEAF)) sourceClosed()
      }
      // **A VIEW CLOSED THAT A REMEMBERED ARRANGEMENT STILL HOLDS TAKES THE LINE OF THE FIRST VIEW OF ITS KIND**, or
      // its default line would be the kind's once no other view is on screen. **AND SO DOES ANY VIEW A SWITCH BUILDS**,
      // since it can stand for one of its kind that was on screen. The id of a view built by a split is never one that
      // an arrangement holds.
      const lineFor = linesOf({ tree, ...ws }, closed)
      tree = entered.tree
      if (entered.arrangements !== ws.arrangements) ws = { ...ws, arrangements: entered.arrangements }
      setLines((leaf, kind, own) => (closed.has(leaf) || parks ? lineFor(leaf, kind, own) : own))
      const [live, shown] = [liveLeaves(tree, ws.arrangements), new Set(leaves(tree).map((l) => l.id))]
      closedYetHeld = new Set([...closedYetHeld, ...closed].filter((id) => live.has(id) && !shown.has(id)))
      syncClosed()
    })
  /**
   * The focused view, repaired against the tree it names a leaf of.
   *
   * **A CLOSE OR A RESET LEAVES `ws.focused` NAMING A LEAF THAT IS GONE.** The WRITE repairs it too
   * (`serializeWorkspace` falls back to `defaultFocus`), but a repair at the write alone would leave memory
   * and storage disagreeing.
   */
  const focusedLeaf = (): LeafId => (leaves(tree).some((l) => l.id === ws.focused) ? ws.focused : defaultFocus(tree))

  /**
   * Drop what no arrangement holds any longer — the panel state, the display and the flags of a closed view — and a
   * focus on a view that is not on screen. A view a remembered arrangement holds is live and keeps them all (the view
   * layouts spec §5.1).
   *
   * **A DEFAULT ARRANGEMENT RE-MINTS `source`, `lambda-0`, `rxm-0` AND `tm-0` AS LITERALS**, so a leaf id genuinely
   * comes back: close the TM view with its rules panel shut, then *reset preset*, and the new `tm-0`
   * would inherit the closed view's panel state — from memory, since the write had already dropped it.
   * The same clicks would then behave differently depending on whether the page had been reloaded in
   * between. A λ or TM view's display is kept per leaf beside its panels and is dropped here for the same
   * reason.
   */
  const normaliseWorkspace = (): void => {
    const live = liveLeaves(tree, ws.arrangements)
    const panels = Object.fromEntries(Object.entries(ws.panels).filter(([leaf]) => live.has(leaf)))
    const panelSizes = Object.fromEntries(Object.entries(ws.panelSizes).filter(([leaf]) => live.has(leaf)))
    const flags = ws.flags && Object.fromEntries(Object.entries(ws.flags).filter(([leaf]) => live.has(leaf)))
    ws = withLegDisplaysKept({ ...ws, focused: focusedLeaf(), panels, panelSizes, flags }, (leaf) => live.has(leaf))
  }

  /** The flags a reload would open the views at, as `restorable` is the program. */
  let restorableFlags = storedWorkspace.flags
  /** Whether a person's change of a view's flags has been refused since the last write that was taken. */
  let flagsRefused = false
  /**
   * Store the workspace. **A REFUSED WRITE IS SILENT UNTIL ONE OF `flagsChosen` IS REFUSED**: sizes and places are
   * preferences, but a person's change of a view's flags is work, and it is reported while the flags differ from what a
   * reload would restore, as the program is. **WHICHEVER WRITE FINDS THEM DIFFERENT**: an example picked or a switch of
   * kind can take the change out of force, and the undo or the switch back returns it still unsaved.
   */
  const persistWorkspace = (flagsChosen = false): void => {
    normaliseWorkspace()
    const workspace = { tree, ...ws }
    const why = writeLayoutStorage(serializeWorkspace(workspace))
    flagsRefused = why !== null && (flagsRefused || flagsChosen)
    if (why === null) restorableFlags = ws.flags
    const restored = withLines(workspace, (leaf, kind) => flagsOf({ flags: restorableFlags }, leaf, kind))
    if (why === null || restored === ws.flags) unsaved.saved('flags')
    else if (flagsRefused) unsaved.refused('flags', why)
  }
  // IMMEDIATELY, AND ON THE RESTORED TREE RATHER THAN ONLY THE DEFAULT ONE — see `seedLeafCounter`'s
  // own doc. HERE AND IN `showWorkspace`, NOT ON EVERY `applyLayout`: the counter only ever needs to learn about ids
  // it did not mint itself, and the two moments such an id can enter the tree are this restore and an opened link's
  // workspace, which seeds the counter as it writes the tree. (Re-seeding on every layout would be harmless — the
  // function only ever advances — but it would also be a third place to read as though the invariant needed
  // maintaining.)
  seedLeafCounter(liveLeaves(tree, ws.arrangements).keys())

  /**
   * THE PANE LIFECYCLE — `pane-host.ts`'s own doc has the argument for why `hosts`,
   * and the four closures over it (`hostFor`, `paneEvents`, `focusPane`, `applyLayout`), live there
   * rather than as six names in this scope.
   *
   * CONSTRUCTED AFTER `tree`, `sourceLayout` AND `persistWorkspace`, AND BEFORE ANY PANE EXISTS, because
   * those three are its irreducible ties back to this file: the tree it reads and rewrites, the source
   * pane's close control it drives at every structural change, and the writer that persists the
   * workspace. `panes` IS HANDED OVER EMPTY — `applyLayout` is the only thing that ever populates it —
   * and `draw` is a thunk for the same reason `linkWiring`/`compile` below take one: the `let` it names is
   * not assigned until `createDraw` runs.
   *
   * `tree` STAYS A `let` IN THIS SCOPE AND CROSSES AS A GETTER/SETTER PAIR, not as a field over there and
   * not as a mutable export. Three of its writers stay here — the restore just above, the `reset preset`
   * item below and `showWorkspace`, which an opened link's workspace goes through — so a copy in that module would
   * be a second place the current tree lives, and this file would be holding the stale one.
   *
   * `nextLeafId` AND `neighbourOf` CROSS AS FUNCTIONS RATHER THAN MOVING WITH THEIR CALLERS. `leafCounter`
   * is module-level rather than per-`main()` call, and `seedLeafCounter` above is the other reader of it;
   * `neighbourOf`'s other caller is the source view's own close handler above, which has no `PaneSlot` and
   * therefore no `paneEvents` to go through.
   */
  const paneHost = createPaneHost({
    root,
    panes,
    transport,
    sourceLayout,
    nextLeafId,
    neighbourOf,
    getTree: () => tree,
    setTree: enterTree,
    copyLine,
    liveLeaves: () => liveLeaves(tree, ws.arrangements),
    applied: () => {
      viewsToggles.sync(combinationOf(tree), viewsOfKind)
      // A view back from another arrangement can be on a run dropped since: it starts where one built now would. A CLIF
      // view keeps the rows it has until a listing comes, and any other is seeded anew.
      for (const { id, kind, slot, pane } of arrangedViews()) {
        if (!isBlank(session, slot.key)) continue
        slot.setKey(keyFor(id, kind))
        if (slot.leg !== 'clif' || !isBlank(session, slot.key)) unseen.add(pane)
      }
      // **THE LEGS FOLLOW THE TREE**, so views shown or hidden by any route are heard here.
      viewLegs.reconcile()
      dropUnusedLlvm()
    },
    // NO EDITOR FORMATS AT THE BLUR THIS REBUILD SENDS IT (`focusKept`'s doc).
    rebuilding: (rebuild) => {
      focusKept = true
      try {
        rebuild()
      } finally {
        focusKept = false
      }
    },
    stage: () => ws.switches.views === 'stage',
    focusedLeaf,
    // A THUNK WRAPPER, NOT THE REFERENCE — `viewTitle` is declared below this call (it needs the pane
    // collection that the bar's target also reads), and this is the same late-binding
    // `draw: () => draw()` above already takes for the same reason.
    viewTitle: (id) => viewTitle(id),
    persist: persistWorkspace,
    setFocused: (id: LeafId) => {
      if (ws.focused === id) return
      ws = { ...ws, focused: id }
      persistWorkspace()
    },
    panelOpen: (leaf: LeafId, name: string) => ownOf(ws.panels, leaf)?.[name],
    setPanel: (leaf: LeafId, name: string, open: boolean) => {
      ws = { ...ws, panels: withPanel(ws.panels, leaf, name, open) }
    },
    panelSizesOf: (leaf: LeafId) => ownOf(ws.panelSizes, leaf),
    setPanelSizes: (leaf: LeafId, sizes: Shares) => {
      ws = { ...ws, panelSizes: withPanelSizes(ws.panelSizes, leaf, sizes) }
    },
    displayOf: <K extends DisplayLeg>(leg: K, leaf: LeafId) => legDisplayOf(ws, leg, leaf),
    setLegDisplay: <K extends DisplayLeg>(leg: K, leaf: LeafId, d: LegDisplay[K]) => {
      ws = withLegDisplay(ws, leg, leaf, d)
    },
    layoutChanged,
    refused,
    draw: () => draw(),
    // THE SESSION QUESTIONS `pane-host.ts` ASKS, ANSWERED HERE BECAUSE THIS FILE IS WHERE THE SESSION IS.
    programOf: <K extends keyof LegProgram>(key: LegKey) => session.programOf<K>(key),
    keyFor,
    llvmAnswerOf: (rxmKey: LegKey) => llvmIr.shown(rxmKey),
  })

  // `sourceHost`'s own doc above has the argument for why this file builds that host rather than leaving
  // it to `hostFor`'s generic branch, and for why the seeding has to happen before `applyLayout` first
  // runs, with the whole tail of `main()` between this line and that call.
  paneHost.seedHost(SOURCE_LEAF, sourceHost)

  // THE WORKSPACE MENU — the presets, the switches, and `reset preset` (spec §4, §6).

  /**
   * THE WORKSPACE BUTTON'S NAME, AND ITS `▾`.
   *
   * **THE GLYPH IS WRITTEN HERE AS WELL AS IN `index.html`**, because this replaces the button's whole
   * content on every preset change — a span placed only in the markup would survive exactly until the
   * first one. `aria-hidden`, so the accessible name is the preset's name alone: a bare `▾` in a spoken
   * sentence reads as "down-pointing triangle" (spec §12), and `examples ▾` does it the same way.
   */
  const paintWorkspaceButton = (): void => {
    const caret = document.createElement('span')
    caret.setAttribute('aria-hidden', 'true')
    caret.textContent = '▾'
    workspaceButton.replaceChildren(`${presetName(presetOf(ws.switches))} `, caret)
  }
  paintWorkspaceButton()

  /**
   * Fill the workspace menu from the switches in force.
   *
   * **A `const` ARROW AND NOT A HOISTED `function`, AND THAT IS A TYPE FACT RATHER THAN A STYLE ONE.**
   * `workspaceMenu` is a `querySelector` result narrowed to non-null by the shell guard near the top of
   * `main()`; TypeScript keeps that narrowing inside a closure CREATED after the guard, and drops it inside
   * a function DECLARATION, which is hoisted above it — `error TS2345: Argument of type 'HTMLElement |
   * null'`. It is declared before its two callers for the same reason.
   */
  const fillWorkspaceMenu = (): void => {
    workspaceItems(
      workspaceMenu,
      { switches: ws.switches, reset: resetPresetButton, views: viewsShown },
      {
        preset: (p) => setSwitches(PRESETS[p]),
        // THE ONE NARROWING. A `SwitchRow` option's `value` is `string` (`SWITCH_ROWS`' doc); this is where
        // a menu value becomes a `Switches` one, and an unknown one is dropped rather than stored —
        // `parseWorkspace` would refuse the whole envelope on the next load.
        flip: (key, value) => {
          const parsed = parseSwitches({ ...ws.switches, [key]: value })
          if (parsed !== null) setSwitches(parsed)
        },
      },
    )
  }

  /** Put the page in step with the switches. */
  const applySwitches = (): void => {
    paintWorkspaceButton()
    // THE MENU REPAINTS UNDER THE USER'S HAND, because a pick changes which value is marked and may take
    // `reset preset` away — `workspaceItems` is what puts the focus back across that rebuild.
    if (workspaceMenu.matches(':popover-open')) fillWorkspaceMenu()
    // THE BAR IS ON THE PAGE ONLY WHILE IT IS THE STEP CONTROL (spec §8). `hidden` rather than removed
    // because the element is `index.html`'s and the bar it holds is built once; `controls-gate.test.ts`
    // skips anything under a `[hidden]` ancestor, so nothing walks it while it is down.
    stepBarHost.hidden = ws.switches.steps !== 'bar'
    // **THE READOUT'S HOSTS MOVE; THEIR IDS DO NOT** (spec §9). One element renders the rows in both
    // modes, so `#results[data-state]` never stops being written and no test that waits on it can be
    // looking at the wrong copy.
    const intoInspector = ws.switches.readout === 'inspector'
    inspectorHost.hidden = !intoInspector
    strip.hidden = intoInspector
    const home = intoInspector ? inspectorBody : stripBar
    if (results.parentElement !== home) home.append(results, linkStatusHost)
    readout.setMode(ws.switches.readout)
    // **A FULL LAYOUT PASS, NOT A BARE `draw()` — spec §5.** The `views` switch decides which renderer
    // `applyLayout` calls, so nothing on screen changes without it; and it ends in `persist()` and
    // `draw()` of its own, which is what repaints the readout after the mode change above. The `steps`
    // and `readout` switches do not need the pane reconciliation it also performs, and paying for it on
    // all three is cheaper than a second path that has to stay in step with this one.
    paneHost.applyLayout()
  }

  /**
   * THE SWITCHES' WRITER FOR A PICK (spec §4): persist, rename, repaint, and say what changed.
   *
   * A NO-OP PICK IS NOT A CHANGE. Choosing the value already in force is a gesture that changes nothing,
   * and a notice for it would push a real one off the line for eight seconds.
   */
  const setSwitches = (next: Switches): void => {
    if (next.steps === ws.switches.steps && next.views === ws.switches.views && next.readout === ws.switches.readout)
      return
    ws = { ...ws, switches: next }
    persistWorkspace()
    applySwitches()
    notices.notify(
      `${presetName(presetOf(next))} — step controls ${next.steps === 'bar' ? 'in one bar' : 'in each view'}, ${next.views}, ${next.readout}`,
    )
  }

  wireMenu(workspaceButton, workspaceMenu, fillWorkspaceMenu)

  /**
   * A SWITCH TO ANOTHER COMBINATION OF VIEWS — the view layouts spec §4.5. A `views` toggle and a view key both end
   * here: the combination's remembered arrangement, or its default the first time it is visited.
   *
   * **A LEAF WHOSE ID IS LIVE AS A VIEW OF ANOTHER KIND IS ENTERED UNDER A NEW ID** (§5.4; `arrangements.ts`'s
   * `reidentified` has why): the view that holds the id stays parked, and the switch builds a new view beside it.
   * So the focused view is the one that was focused only where the tree entered still holds its id, and whatever the
   * workspace stores under an id stays with the view that holds it.
   *
   * **REFUSED WHERE ITS VIEWS WOULD TAKE THE LIVE ONES PAST THE BOUND** (§5.6): a default arrangement's views are new
   * ones where the workspace has closed its own, and so is each leaf entered under a new id. **THE BOUND IS ASKED OF
   * THE TREE AS IT WOULD BE ENTERED, WITH IDS THAT ARE NOT MINTED**, so a refused switch leaves the leaf counter where
   * it was, as a refused add does.
   *
   * **ITS NOTICE SAYS THE THREE NUMBERS, AND IS NOT AN ADD'S.** A switch can be refused short of the bound: with 63
   * live views, a default that needs two new ones. So it says how many the workspace holds, how many the switch would
   * take it to and how many it can keep, and names *reset preset*, which always makes room, after the preset a custom
   * workspace has to choose to be offered it (`customWorkspace`'s doc).
   *
   * **NOT HELD TO THE 160 PX FLOOR**: it shows a remembered tree, and a stored tree is not held to it either.
   *
   * **`switchViews`, NOT `focusView`**: the keyboard focus stays on the toggle that was pressed, or in the editor a
   * view key was pressed from, unless its view left the page (`pane-host.ts` has the argument).
   */
  const switchTo = (target: Combination): void => {
    const key = keyOf(target)
    if (target.length === 0 || key === keyOf(combinationOf(tree))) return
    const now = { tree, arrangements: ws.arrangements }
    const held = ws.arrangements[key] ?? defaultArrangement(target, viewsShape())
    const live = liveLeaves(tree, ws.arrangements)
    // IDS NO TREE HOLDS, FOR THE COUNT ALONE: `reidentified` asks for one a leaf it gives a new id.
    let unminted = 0
    const trial = (): LeafId => {
      let id = `unminted-${unminted++}`
      while (live.has(id)) id = `unminted-${unminted++}`
      return id
    }
    const entered = enter(now, reidentified(held, live, trial))
    const after = liveLeaves(entered.tree, entered.arrangements).size
    if (after > MAX_TREE_LEAVES) {
      const counts = `from ${live.size} views to ${after}, and it can keep ${MAX_TREE_LEAVES}`
      const reset = customWorkspace() ? 'choose a preset, then reset preset makes room' : 'reset preset makes room'
      notices.notify(`${shownSentence(target)} would take the workspace ${counts} — ${reset}`)
      return
    }
    enterTree(reidentified(held, live, nextLeafId), true)
    paneHost.switchViews(focusedLeaf())
    notices.announce(shownSentence(combinationOf(tree)))
  }

  /**
   * How many views of `kind` its toggle stands for: the ones on screen where the kind is shown, and the ones a press
   * would show where it is not. A press shows the arrangement its combination remembers, which holds as many views
   * of the kind as it was left with, or the combination's default, which holds one of each (`layout.ts`'s
   * `defaultArrangement`).
   */
  const viewsOfKind = (kind: PaneKind): number => {
    const of = (t: LayoutNode): number => leaves(t).filter((l) => l.pane === kind).length
    const shown = combinationOf(tree)
    if (shown.includes(kind)) return of(tree)
    const held = ws.arrangements[keyOf(toggled(shown, kind))]
    return held === undefined ? 1 : of(held)
  }

  /** The targets of the asm views that the asm toggle's press would show, or of the ones on screen. */
  const asmTargetsToShow = (): ReadonlySet<McTarget> => {
    const shown = combinationOf(tree)
    const showing = shown.includes('asm') ? tree : ws.arrangements[keyOf(toggled(shown, 'asm'))]
    const views = showing === undefined ? [] : leaves(showing).filter((l) => l.pane === 'asm')
    return new Set(views.length === 0 ? [lineNow('asm').target] : views.map((l) => viewLine(l.id, 'asm').target))
  }

  /**
   * Show `kind`'s views or hide them: what a `views` toggle's press and a toggle key both ask.
   *
   * **THE ONLY KIND SHOWN STAYS, AND THE NOTICE LINE SAYS WHY**, in the words of its toggle's tooltip
   * (`app-header.ts`'s `toggleSentence`). The toggle is disabled then and still takes a press (`viewToggles`), so the
   * press is answered as the key is.
   */
  const toggleView = (kind: PaneKind): void => {
    const next = toggled(combinationOf(tree), kind)
    if (next.length === 0) notices.notify(toggleSentence(kind, viewsOfKind(kind), 'only'))
    else switchTo(next)
  }

  // THE `views` TOGGLES — spec §6. `pane-host.ts`'s `applied` brings them up to the tree each time one is rendered,
  // so a `✕` and an opened link move them as a press does.
  const viewsToggles = viewToggles(viewsShown, toggleView)
  // **`pkg-clif` IS FETCHED ON INTENT** (CLIF view design §6, *Loading*): a pointer that moved onto the CLIF toggle
  // resting there, a press going down on it, or the focus reaching it, starts the load before the view is shown, and
  // nothing else does until a CLIF view is shown; a toggle drawn under a pointer that has not moved is no intent. Only
  // from `idle` or `failed`, since a load asked for or in needs no other. `viewToggles` has thrown already where the
  // page has no CLIF toggle.
  watchIntent(viewsShown.querySelector('button.view-toggle[data-shows="clif"]') as HTMLElement, askClifLoad)
  // THE TARGETS ARE READ AT THE INTENT, so that a page whose asm views are on `arm64` never preloads Blink.
  watchIntent(viewsShown.querySelector('button.view-toggle[data-shows="asm"]') as HTMLElement, () => {
    for (const target of asmTargetsToShow()) askAsmLoad(target)
  })
  // **`pkg-llvm` THE SAME WAY**, into the program's worker, which an llvm view the toggle adds shows. From `failed`
  // too, as Retry asks, since a view shown after a failed load would say it failed with the load under way.
  watchIntent(viewsShown.querySelector('button.view-toggle[data-shows="llvm"]') as HTMLElement, () => {
    const was = llvmIr.load()
    if (was === 'failed') llvmIr.retry()
    else llvmIr.intent()
    if (llvmIr.load() !== was) draw()
  })
  // **IN A WINDOW 40rem WIDE OR NARROWER THE TOGGLES ARE FIRST IN THE WORKSPACE MENU**, by `app-header.ts`'s
  // `NARROW_WINDOW` (`style.css` has what they would cost the header there). Moved, not hidden, so that a pointer on a
  // phone keeps them, and the same buttons, so that a press, the pressed state and the CLIF intent listener go too.
  //
  // **A TOGGLE WITH THE FOCUS HANDS IT TO THE WORKSPACE MENU'S BUTTON AS THE WINDOW NARROWS**, since the menu it moves
  // into is shut and that button opens it (`focus-handoff.ts`). **ONE WITH THE FOCUS IN THE MENU IS GIVEN IT BACK IN
  // THE HEADER AS THE WINDOW WIDENS**: moving an element takes the focus off it, in Chromium and Firefox both.
  const narrowWindow = matchMedia(NARROW_WINDOW)
  const placeToggles = (): void => {
    if (narrowWindow.matches) {
      handOff(viewsShown, [workspaceButton])
      workspaceMenu.prepend(viewsShown)
    } else {
      const held = focusHolder()
      workspaceMenu.after(viewsShown)
      if (held instanceof HTMLElement && viewsShown.contains(held)) held.focus()
    }
  }
  narrowWindow.addEventListener('change', placeToggles)
  // **A FOCUS THE STYLESHEET TAKES FIRST GOES TO THE SAME BUTTON.** `style.css` keeps a group still in the header off
  // the page in a narrow window, and Firefox applies that rule to a new width, hiding and blurring a toggle, before the
  // width-change event reaches `placeToggles`, which then finds no focus to hand on. A focus lost to nothing in a
  // narrow window while the group is still in the header was lost that way.
  viewsShown.addEventListener('focusout', (e) => {
    if (e.relatedTarget === null && narrowWindow.matches && viewsShown.parentElement !== workspaceMenu)
      workspaceButton.focus()
  })
  placeToggles()

  /**
   * VIEW KEYS — spec §7: the prefix, then one key. The hint is built once from `view-keys.ts`'s own table, so what it
   * lists is what the machine answers, and the live region is told the same rows as one sentence when the mode is
   * armed (`HINT_SENTENCE`). Nothing is said when it is left.
   *
   * **A TOGGLE KEY FOR THE ONLY VIEW SHOWN SAYS WHY NOTHING HAPPENED**, on the notice line, where the header's button
   * for it is disabled with the same words in its tooltip (`toggleView`).
   *
   * **A VIEW KEY CLOSES EVERY OPEN POPOVER BEFORE IT ACTS**, as a pointer press on the page behind one does: the key
   * acts on that page, and a menu left open over it describes the page as it was. `hidePopover` closes each with its
   * events, so its button's `aria-expanded` follows, and hands the focus back to that button where the focus was
   * inside. The other choice was to leave the mode unarmed while a popover is open, as it is under a modal dialog; the
   * keys would then do nothing from inside a menu, with nothing to say so.
   */
  const hintTitle = document.createElement('span')
  hintTitle.className = 'view-keys-title'
  hintTitle.textContent = 'view keys'
  const hintRow = (key: string, does: string): HTMLElement => {
    const row = document.createElement('span')
    const kbd = document.createElement('kbd')
    kbd.textContent = key
    row.append(kbd, ` ${does}`)
    return row
  }
  viewKeysHint.replaceChildren(hintTitle, ...HINT_ROWS.map((row) => hintRow(row.key, row.does)))
  const actOnViewKey = (action: ViewKeyAction): void => {
    for (const open of document.querySelectorAll<HTMLElement>(':popover-open')) open.hidePopover()
    if (action.kind === 'cycle') switchTo(cycleFrom(combinationOf(tree), action.step))
    else if (action.kind === 'toggle') toggleView(action.pane)
    else {
      const why = paneHost.moveByKey(focusedLeaf(), action.direction)
      if (why !== null) notices.notify(why)
    }
  }
  wireViewKeys(window, {
    act: actOnViewKey,
    armed: (now) => {
      viewKeysHint.hidden = !now
      if (now) notices.announce(HINT_SENTENCE)
    },
    blocked: () => document.querySelector('dialog:modal') !== null,
  })
  // THUNKS: `linkWiring` is assigned further down this function.
  wireLinkClear(root, { unpin: () => linkWiring.unpin(), gestures: () => linkWiring.gestures })
  watchCutText(document)

  /**
   * A view's title, as its header spells it — the bar's prefix (spec §8) and a Stage tab's label (§5).
   *
   * **ONE FUNCTION, BECAUSE A VIEW HAS ONE NAME.** The header, the bar and the tab strip all say what a
   * view shows, and three spellings of it would be three places for a change of vocabulary to miss one.
   */
  const viewTitle = (id: LeafId): string => {
    const entry = panes.get(id)
    // THE SOURCE VIEW HAS NO PANE ENTRY (spec §7): its title is `source`, always. The language its header adds is the
    // program's, and no part of the view's name.
    return entry === undefined ? 'source' : VIEW_NAME[entry.kind]
  }

  /**
   * WHICH VIEW THE BAR DRIVES, AND THE MEMORY BEHIND "the last view that could step" (spec §8).
   *
   * **THE MEMORY IS WRITTEN ONLY WHEN A TARGET RESOLVES**, so a focused source view keeps the bar pointed
   * at the view it was driving rather than blanking it — which is the whole of §8's second sentence.
   */
  let lastSteppable: LeafId | null = null
  const barTargetNow = (): BarTarget | null => {
    // By the target of the run an asm view is to show, not by the listing it still shows: passed over while an arm64
    // listing goes, it would no longer be the last that could step, and the bar would stay with another view.
    const steps = ({ kind, slot }: PaneEntry<ViewKind>): boolean =>
      kind !== 'asm' || asmTargetOfKey(viewLegs.nextOf(slot)) === 'x86-64'
    // EVERY PANE IS STEPPABLE: the source LEAF has no `PaneEntry` at all (`draw.ts`'s readout block says
    // so from the other side), so this list is already "every λ, rxm or TM view in the layout" — in Stage,
    // views off the page too. That is Plan 7 part 2 spec §8's rule, not an oversight: with the focused view
    // unable to step, the bar keeps "the last view that could", and in Stage the source tab is that case.
    //
    // **OF THE TREE ON SCREEN** (the view layouts spec §5): a view kept alive in a remembered arrangement has no tab
    // and no place on the page, so the bar never drives one. A Stage tab off the page is in the tree, and still can.
    const id = barTarget(
      focusedLeaf(),
      panes
        .all()
        .filter((p) => arranged(p.id) && steps(p))
        .map((p) => p.id),
      lastSteppable,
    )
    if (id === null) return null
    const entry = panes.get(id)
    if (entry === undefined) return null
    lastSteppable = id
    return {
      id,
      title: viewTitle(id),
      controls: legControlState(session.client, entry.slot.resolve(session), entry.slot),
    }
  }

  const stepBar = createStepBar({
    target: barTargetNow,
    events: (id) => {
      const entry = panes.get(id)
      return entry === undefined ? null : transport.events(entry.slot, id)
    },
    // THE SAME PAIR `createTransport` WAS BUILT WITH, not a second reader of `ws.speed`: one global speed
    // (spec §8), so every step control on the page reflects a change at once.
    speed: () => ws.speed,
    setSpeed: (s: Speed) => {
      ws = { ...ws, speed: s }
      persistWorkspace()
      draw()
    },
  })
  stepBarHost.append(stepBar.el)

  /**
   * THE INSPECTOR (spec §9): the readout as a right-hand column, one fact per line.
   *
   * **ITS BODY HOLDS `#results` AND `#link-status` THEMSELVES**, moved out of the strip rather than
   * copied. `#results[data-state]` is the program's compile state and browser tests wait on it; two
   * elements would be two places for that attribute to be written, and the second one is where it
   * would be forgotten.
   *
   * **ITS OPEN STATE IS THE WORKSPACE's, NOT A VIEW's** (`Workspace.inspector`): there is one inspector,
   * and keying it on the focused view would collapse and re-open it as the focus moved.
   */
  const inspectorBody = document.createElement('div')
  inspectorBody.className = 'inspector-body'
  const inspectorPanel = createPanel({
    name: 'inspector',
    label: 'inspector',
    body: inspectorBody,
    open: ws.inspector,
    onToggle: (open) => {
      ws = { ...ws, inspector: open }
      persistWorkspace()
    },
  })
  inspectorHost.append(inspectorPanel.el)
  resetPresetButton.addEventListener('click', () => {
    workspaceMenu.hidePopover()
    // `presetOf(…) ?? 'explorer'` IS UNREACHABLE AND STAYS AS A BACKSTOP.
    // `workspaceItems` does not put this item in the menu while the workspace is custom (spec §4), so the
    // only preset that can reach this line is a real one — the `??` is what holds if a caller ever gets
    // here another way, which is the same standing `layout.ts`'s refusals take against their own UI.
    const preset = presetOf(ws.switches) ?? 'explorer'
    // **EVERY REMEMBERED ARRANGEMENT GOES WITH IT** (the view layouts spec §4.6): the default views are back, and a
    // toggle pressed next shows that combination's default, not what it was left as.
    changingRuns(() => {
      tree = defaultLayout(viewsShape())
      ws = { ...ws, switches: PRESETS[preset], arrangements: {} }
      closedYetHeld = new Set()
    })
    // **THE FOCUS GOES INTO THE NEW ARRANGEMENT.** `hidePopover()` above hands focus back to whatever held it
    // before the menu opened, which for a user reaching this item is a control inside one of the views.
    // Rebuilding the tree from `defaultLayout()` detaches that host — `renderLayout`'s `root.replaceChildren()` —
    // and focus falls to `<body>` a frame later, which is why a synchronous read at the end of this handler
    // still shows a live element and the gesture looks safe until it is watched across a frame.
    //
    // **IT DEPENDS ON WHERE THE FOCUS WAS, AND THAT IS NOT A REASON TO SKIP IT.** Reached from a header
    // control the gesture is harmless, because the header is outside `<main>` and no rebuild touches it.
    // Reached from inside a view — the ordinary case, since that is where a user works — it would strand
    // the focus every time. `tests/browser/menu-focus.test.ts` drives it from inside a view for exactly
    // that reason.
    //
    // **`focusView`, NOT `applyLayout` THEN `focusPane`.** On the stage the leaf this names may not be the
    // one mounted, and `focusPane` on a detached host does nothing; `focusView` records the focus BEFORE the
    // rebuild so the stage mounts the view this line means. `defaultFocus` rather than `focusedLeaf()`
    // because the leaf the user was in may not exist in `defaultLayout()`'s tree at all.
    paneHost.focusView(defaultFocus(tree))
    notices.notify(`${presetName(preset)} reset — the default views are back`)
  })

  /**
   * Put `program` in the source editor, in one dispatch, whose update listener takes its language and currying from it
   * and schedules the compile as it does for any edit. Where `flags` is given, the views take those first: the compile
   * reads them when it posts, `DEBOUNCE_MS` later. **THE PROGRAM IS STORED AT ONCE, AS THE FLAGS ARE**: a reload before
   * the compile would else open them on the program they replaced.
   *
   * **AN EMPTY PROGRAM OVER AN EMPTY ONE CHANGES NO TEXT, AND THE LISTENER STILL HEARS IT**, by the language and
   * mode the dispatch carries: unheard, the program would not run at the new flags.
   */
  const replaceProgram = (program: ProgramText, flags?: Workspace['flags']): void => {
    if (flags !== undefined) {
      ws = { ...ws, flags }
      syncClosed()
      persistWorkspace()
    }
    view.dispatch(programReplacement(view.state, program))
    writeProgramStorage(programNow())
  }

  /**
   * The last pick's notice, offering its `undo`. The source editor's update listener ends it at every edit that changes
   * the program and at every currying chosen, and `applyLine` at every change of a view's flags, which does nothing
   * once it is off the line.
   */
  let pick: Notice | null = null

  /**
   * Open the source editor's text in the language server, under the program's language. **ONLY ONCE `view` IS BUILT**,
   * which the diagnostics sink dispatches to.
   *
   * **THE SINK IS PART OF OPENING THE DOCUMENT**, so there is no router to keep in step and no way
   * for this editor to receive another document's diagnostics.
   */
  const openSource = (): void =>
    lspClient.openDocument(sourceUri(), programLanguage, view.state.doc.toString(), {
      diagnostics: (ds) => {
        view.dispatch(setCmDiagnostics(view.state, lspLintRanges(ds, view.state.doc)))
        // NO ANSWER THAT NAMES AN EARLIER VERSION COMES HERE (`LspClient` drops it) — so this is the cheapest signal
        // that the server has caught up with the document, and the outline asks only while it is open.
        sourceOutline.refresh()
      },
    })

  /**
   * Read the source editor's text as `language` from here on: the program's language, the language server's document, the
   * source view's title and its menu, whose `format` not every language has. The colours and the editor's name changed
   * with the text (`editor-language.ts`), and the compile follows as it does an edit.
   *
   * **THE OLD DOCUMENT CLOSES BEFORE THE NEW ONE OPENS**, and the text it changed with is never sent under its name: a
   * server would read one language's text as another's, and answer about it.
   */
  const takeLanguage = (language: LanguageId): void => {
    lspClient.closeDocument(sourceUri())
    programLanguage = language
    openSource()
    sourceHeader.setLanguage(language)
    sourceMenu.sync()
  }

  /** Have the program's rxML functions take their arguments as `currying` says, from the next compile on. */
  const takeCurrying = (currying: Currying): void => {
    programCurrying = currying
    lspClient.setCurrying(currying)
    sourceCurrying.sync()
  }

  /**
   * THE LAST LINK'S OPEN, WHILE ITS `undo` IS OFFERED — Plan 7 part 6a spec §5.5: the action, and the notice carrying it
   * now. **HELD APART FROM THE NOTICE, WHICH GOES IN `NOTICE_MS`**, because a later notice about the same open — a
   * clamp, the tenth continue — offers the same `undo` again, however long after the open it comes. It is withdrawn as
   * a pick's is, at the next edit that changes the program and at the next change of a view's flags or of the currying,
   * since it puts back the whole document; and it ends when it is used, or when another link opens.
   */
  let offer: { readonly undo: NoticeAction; notice: Notice } | null = null
  const withdrawOffer = (): void => {
    offer?.notice.dismiss()
    offer = null
  }
  /** Say `text` about the last open, with its `undo` while that is offered, however long after the open (spec §5.5). */
  const sayAboutOpen = (text: string): void => {
    const notice = notices.notify(text, offer === null ? {} : { action: offer.undo })
    if (offer !== null) offer.notice = notice
  }

  /**
   * A LINK'S POSITIONS — `share-positions.ts`'s `LinkPositions`, held from a whole open until the frames reach them
   * (spec §5.4). **A LEG THAT STOPS SHORT IS SAID ABOUT THE OPEN**, with its `undo`: its run stopped short of the step,
   * at whatever end its step line names. Each redraws the one notice, naming every leg stopped short so far (§5.4's
   * note of 2026-10-01).
   *
   * **ONLY OF A RUN THE TREE HAS A VIEW OF.** A link carries a step for every leg with frames, whichever views its page
   * showed, and the notice ends *showing step …*. The leg still goes to its last step, and its view shows that step if
   * a toggle brings it back. **AND A LEG NO VIEW SHOWS DRAWS NOTHING OVER THE LINE**: said again for it, the notice
   * would repeat the legs already named.
   */
  const positions = new LinkPositions({
    wanted: (key) => runsWanted().has(key),
    legs: () => session.legs,
    run: (key, to) => {
      startRun(session.leg(key), key, session.client, to, headsNow)
    },
    awaitingRun: () => session.client.awaitingRun,
    short: (shorts) => {
      const shown = arrangedViews().map(({ id, kind }) => viewRun(id, kind))
      const viewed = viewedShorts(
        shorts,
        shown.map(({ key }) => key),
      )
      // THE LEG THAT STOPPED NOW IS THE LAST OF `shorts`: where no view shows it, there is nothing new to say.
      if (viewed.at(-1) === shorts.at(-1)) sayAboutOpen(shortNotice(viewed, shown))
    },
    draw: () => draw(),
  })

  /**
   * Put `leaf`'s view, of `kind`, on `line`, and no other view on screen. **IT RECOMPILES NOTHING**: no other view's
   * run depends on it, so `viewLegs` asks the session worker for that line's run alone, and the view goes to it once it
   * has something to show (CLIF view design §6, *The switch*). **IT IS CHOSEN FOR THE PROGRAM ON SCREEN**, which an
   * undo would take away, so it ends a pick's and a link's notice. A line already in force, or for a view that has
   * closed, changes nothing.
   */
  const applyLine = (leaf: LeafId, kind: FlagKind, line: string): void => {
    if (closedYetHeld.has(leaf)) return
    const was = ws.flags
    changingRuns(() => {
      setLines((id, of, own) => (id === leaf && of === kind ? line : own))
      syncClosed()
    })
    if (ws.flags === was) return
    persistWorkspace(true)
    pick?.dismiss()
    withdrawOffer()
    viewLegs.reconcile()
    draw()
  }
  /**
   * A CURRYING CHOSEN IN THE SOURCE VIEW'S `⋯` IS THE PROGRAM'S. **IT GOES THROUGH THE EDITOR**, whose
   * history records it at the next program put in, and whose listener takes it as it takes a program's.
   */
  const chooseCurrying = (currying: Currying): void => {
    if (currying !== programCurrying) view.dispatch(curryingChoice(view.state, currying))
  }

  /**
   * PICK AN EXAMPLE — Plan 7 part 6a spec §4.5. It replaces the program at once with `pickedProgram`'s. The workspace
   * stays, **AND EACH VIEW KEEPS ITS FLAGS BUT `--field-width`**, on screen or not: a width that one program fits,
   * another's TM can overflow. The notice's `undo` puts back the program and the widths the pick replaced, and so
   * recompiles.
   *
   * **THE UNDO IS WITHDRAWN AT THE NEXT EDIT THAT CHANGES THE PROGRAM**, typed or otherwise, and by the next pick,
   * whose own replacement is such an edit. It puts back the whole document the pick replaced, so offered past an edit
   * it would throw that edit away with the example. An edit that leaves the document as it was — a format pass on text
   * already formatted — has nothing to lose, and leaves the undo where it is. **AND AT THE NEXT CHANGE OF A VIEW'S
   * FLAGS OR OF THE CURRYING**, a choice made for the example, which the undo would take away.
   *
   * **THE EDITOR'S OWN UNDO STEPS BACK THROUGH A PICK TOO, AND PUTS BACK THE TEXT, ITS LANGUAGE AND ITS CURRYING ALONE**
   * (`editor-language.ts`), which decide whether the program compiles. It leaves the widths at auto, as the pick set
   * them: the editor's history holds no flags — undoing in the editor after choosing another width by hand does not put
   * the earlier one back either — so the widths are the notice's `undo` to put back.
   *
   * **UNDO REMOVES THE CONTROL IT WAS ACTIVATED FROM, SO IT OWES THE FOCUS SOMEWHERE**, as an open's undo does: the
   * source editor, where the program came back — or, where no view shows the source and the editor is off the page,
   * `examples ▾`, where the pick was made. An editor off the page takes no focus, and `examples ▾` takes it then
   * whether or not the focus was on the undo. **AN UNDO THAT GOES UNUSED GIVES THE FOCUS THERE TOO**: one the focus is
   * on when it runs out, or is drawn over by a notice with no action of its own, names `examples ▾` as its `fallback`,
   * and not the line's own, `settings`, which has nothing to do with the program.
   *
   * **AND IT SAYS SO, ONCE THE FOCUS HAS MOVED**, on the notice line and in the live region, as an open's undo says
   * `put back the program`: umbrella §4's rule that a gesture's result is said in the one live region. Said after the
   * focus lands, so the sentence is not spoken over by the editor or the button taking it.
   */
  const openExample = (example: Example): void => {
    const before = programNow()
    const was = ws.flags
    replaceProgram(pickedProgram(example), withoutWidths(was))
    const set = ws.flags
    const named = example.language === 'redextape' ? '' : `${LANGUAGE_NAME[example.language]} `
    pick = notices.notify(`opened the ${named}example ${example.title}`, {
      action: {
        label: 'undo',
        fallback: () => examplesButton,
        run: () => {
          replaceProgram(before, undoneFlags({ was, set, now: ws.flags }))
          view.focus()
          if (!view.hasFocus) examplesButton.focus()
          notices.notify('put back the program')
        },
      },
    })
  }

  // `examples ▾` — spec §4.2: built on each open, from the manifest.
  wireMenu(examplesButton, examplesMenu, () => exampleItems(examplesMenu, EXAMPLE_GROUPS, programLanguage, openExample))

  /**
   * WHAT A LINK CARRIES — Plan 7 part 6a spec §5.1: the source editor's text, the program's language and currying,
   * the workspace as `serializeWorkspace` writes it, with each view's flags, and the step each view stands at.
   *
   * **A POSITION IS TAKEN ONLY WHILE THE PROGRAM SESSION IS NOT AWAITING A RUN** (`SessionClient.awaitingRun`).
   * Positions describe the frames on screen, and while the editor's text is compiling those are the last program's, so
   * a link made then carries none.
   *
   * **BUT A LEG STILL GOING TO ITS LINK'S STEP PASSES THAT STEP ON** — spec §5.1's note of 2026-10-01: in place of the
   * step it shows, whether or not it has frames yet, and while the link's own compile runs, so a link shared while it
   * is being reached is passed on unchanged. Only for the compile the session's generation names now: an edit claims
   * the next generation at once, and a step pending then is the earlier program's (`LinkPositions.pendingFor`).
   */
  const sharePayload = (): SharePayload => {
    const { client } = session
    const pending = positions.pendingFor(client.gen)
    const standing = (key: LegKey): number | undefined => {
      const state = session.legs.get(key)
      // A held ring's frames (`ClifHold` / `AsmHold`) are the last program's.
      if (client.awaitingRun || state === undefined || state.hist.length === 0 || isLegHeld(state)) return undefined
      // ONLY ONCE A VIEW THAT IS TO SHOW THE RUN DOES: until then each shows a step of another, and this one is at step
      // 0.
      const views = arrangedViews().filter(({ slot }) => viewLegs.nextOf(slot) === key)
      return views.length === 0 || views.some(({ slot }) => slot.key === key) ? state.hist.currentStep : undefined
    }
    const workspace = linkedWorkspace({ tree, ...ws })
    return {
      ...SETTINGS_IN_FLAGS,
      program: view.state.doc.toString(),
      language: programLanguage,
      ...(curryingNow() === 'all-at-once' ? { currying: 'all-at-once' } : {}),
      workspace: serializeWorkspace(workspace),
      ...stepsByView(workspace, runOf, (key) => pending.get(key) ?? standing(key)),
    }
  }

  // `share` — spec §5.2: a popover built again on each open, so nothing keeps a link current (row 8).
  wireMenu(
    shareButton,
    shareMenu,
    createShare({
      menu: shareMenu,
      payload: sharePayload,
      base: () => `${location.origin}${location.pathname}`,
      // `undefined` OUTSIDE A SECURE CONTEXT, though the DOM's types say otherwise: the clipboard is exposed only there.
      clipboard: () => navigator.clipboard as Clipboard | undefined,
      notify: (text) => notices.notify(text),
      announce: (text) => notices.announce(text),
    }),
  )

  /**
   * What an open replaced, for its *undo* to put back (spec §5.5): the program, and the workspace, which the undo of a
   * link that did not open `whole` takes the views' flags of and nothing else.
   */
  type Replaced = {
    readonly program: ProgramText
    readonly workspace: Workspace
    /** `closedYetHeld` for `workspace`. */
    readonly closed: ReadonlySet<LeafId>
    readonly whole: boolean
  }

  /**
   * Put `next` in force as the workspace: the tree and the rest of it, its switches applied, the inspector and the
   * source outline open or shut as it says, and every view built again from it on the program
   * (`PaneHost.rebuildViews`). `closed` is `closedYetHeld` for it: none for a link's, which remembers no arrangement.
   */
  const showWorkspace = (next: Workspace, closed: ReadonlySet<LeafId> = new Set()): void => {
    const { tree: nextTree, ...rest } = next
    tree = nextTree
    ws = rest
    closedYetHeld = closed
    seedLeafCounter(liveLeaves(tree, ws.arrangements).keys())
    applySwitches()
    inspectorPanel.setOpen(ws.inspector)
    sourceOutline.panel.setOpen(ws.panels[SOURCE_LEAF]?.outline ?? false)
    sourceRegions.unmaximise()
    sourceRegions.setSizes(ws.panelSizes[SOURCE_LEAF] ?? {})
    paneHost.rebuildViews(focusedLeaf())
  }

  /**
   * Undo an open — spec §5.5: the program as it ran, and where it opened whole the tree and the workspace.
   *
   * **USED, IT IS WITHDRAWN BY THE EDIT IT MAKES**, as any edit that changes the program withdraws it; one that changes
   * nothing leaves nothing a later notice could offer it again for.
   *
   * **UNDO REMOVES THE CONTROL IT WAS ACTIVATED FROM, SO IT OWES THE FOCUS SOMEWHERE**, as a pick's does: the source
   * editor, where the program came back, or `share` where no view shows the source. And it says so, once the focus
   * has moved.
   *
   * **IT CLOSES `share`'S POPOVER**, as an open does (`openLink`): the link in it is to the program the undo replaces.
   * Used from the keyboard, the popover can still be open; a press outside it would have closed it.
   */
  const undoOpen = (before: Replaced, set: Workspace['flags']): void => {
    shareMenu.hidePopover()
    // THE FLAGS A LINK OPENED ALONE CHANGED, to `set`, AND NO OTHER: a view can have been built since.
    const flags = before.whole ? undefined : undoneFlags({ was: before.workspace.flags, set, now: ws.flags })
    replaceProgram(before.program, flags)
    if (before.whole) showWorkspace(before.workspace, before.closed)
    view.focus()
    if (!view.hasFocus) shareButton.focus()
    notices.notify(before.whole ? 'put back the program and the workspace' : 'put back the program')
  }

  /**
   * Say what an open did, and clear the fragment — spec §5.3, §7. **THE FRAGMENT IS CLEARED WHATEVER THE LINK HELD**
   * (row 5), with `history.replaceState`, which fires no `hashchange`: a reload then keeps the edits made since rather
   * than opening the link again, and a link that could not be read is not read again. A link that opened offers its
   * `undo` in place of any earlier open's.
   */
  const announceOpen = (opened: OpenedLink, before: Replaced): void => {
    // `window.history`, SINCE `history` HERE IS CODEMIRROR'S: the editor's undo history, imported above.
    window.history.replaceState(window.history.state, '', `${location.pathname}${location.search}`)
    if (opened.kind === 'unreadable') {
      notices.notify('this link could not be read — nothing was changed')
      return
    }
    // A WHOLE LINK'S POSITIONS ARE HELD FOR THE COMPILE OF ITS PROGRAM, THE GENERATION CLAIMED NOW: a pasted link's
    // `replaceProgram` claimed it, and at start-up `main()`'s own `compile.schedule(loaded.text)` did. **NOTHING MAY BE
    // AWAITED BETWEEN THAT CLAIM AND THIS HOLD**: that compile's `compiled` reply gives each leg its position, and one
    // heard first would leave them held for a reply already gone. An earlier link's go here (`hold`), and these go at
    // any recompile's first reply (`LinkPositions.onReply`).
    if (opened.kind === 'whole') positions.hold(session.client.gen, stepsByRun(opened, runOf))
    const { flags } = ws
    // ANY EARLIER OPEN'S OFFER GOES WITH IT: this notice replaces its notice, and this offer takes its place.
    const undo: NoticeAction = { label: 'undo', fallback: () => shareButton, run: () => undoOpen(before, flags) }
    const text = opened.kind === 'whole' ? 'opened a shared link' : openedAlone(opened)
    offer = { undo, notice: notices.notify(text, { action: undo }) }
  }

  /**
   * OPEN A LINK ON AN OPEN PAGE — spec §5.3: one pasted into the address bar, heard as `hashchange`. Whole, it replaces
   * the program and the workspace and builds every view again on the program; alone, the program, its views on the
   * lines `linesAlone` gives; unreadable, nothing.
   *
   * **THE LATEST LINK WINS.** A call whose read ends after a later call has begun does nothing at all, whatever its
   * link held: it replaces nothing, says nothing, leaves the offer to the open that won and the fragment as that open
   * left it. Otherwise a long link pasted before a short one would be read last and open over it, and the `undo` on
   * the page would put back the short link's program. **IN CHROME THAT CANNOT HAPPEN**: a link's read never spans a
   * task, so it ends in the microtask checkpoint after the `hashchange` listener that began it, before a later
   * `hashchange` can be dispatched (spec §5.3's note has the measurement). The ticket holds the order wherever an engine
   * schedules the stream's work as tasks. **IT ORDERS CALLS, SO IT CANNOT SEE A LINK WHOSE `hashchange` IS STILL
   * QUEUED** when an earlier read ends: that open clears the fragment, and the queued `hashchange` then reads none.
   *
   * **AN OPEN THAT APPLIES CLOSES `share`'S POPOVER**, as its `undo` does: the link in it is to the program the open
   * replaces, and `copy link` would copy that. Pasting into the address bar does not close it, as a click on the page
   * would.
   */
  let linkTicket = 0
  const openLink = async (fragment: string): Promise<void> => {
    const ticket = ++linkTicket
    const opened = await decodeLink(fragment, encodingNames, widths, acceptsLine)
    // COMPARED AFTER THE READ, NOT BEFORE IT: before it, every call's ticket is the latest.
    if (ticket !== linkTicket) return
    if (opened.kind !== 'unreadable') shareMenu.hidePopover()
    const before: Replaced = {
      program: programNow(),
      workspace: { tree, ...ws },
      closed: closedYetHeld,
      whole: opened.kind === 'whole',
    }
    if (opened.kind === 'whole') {
      replaceProgram(textOfLink(opened))
      showWorkspace(withSettingsAsFlags(opened.workspace, opened))
    } else if (opened.kind === 'program') {
      replaceProgram(textOfLink(opened), withLines(before.workspace, linesAlone(opened, before.workspace)))
    }
    announceOpen(opened, before)
  }

  /**
   * THE LINK STATE — `link-wiring.ts`'s own doc has the argument for why `index`/`linkable`/`link`
   * live there rather than as `let`s in this scope. `panes` IS HANDED OVER EMPTY — `PaneCollection` is
   * built above and `applyLayout` (`pane-host.ts`) is the only thing that ever populates it, so every
   * reader here resolves it live rather than at construction time.
   *
   * **A CALL REACHES `draw()` BEFORE `applyLayout()` DOES.** `compile.schedule(loaded.text)` — this
   * file's own start-up compile — is the first `draw()` of the app's life, ahead of the one inside
   * `paneHost.applyLayout()` itself, reached through `client.supersede()`'s `onSupersede` callback.
   * `draw()`'s body (`draw.ts`) reads `panes`, whichever path reached it: `panes.active(…)` for
   * each leg, `panes.all()`, `panes.of('lambda')` and `panes.shown('lambda', …)`.
   *
   * **SAFE, AND FOR A REASON THAT HAS NOTHING TO DO WITH ORDERING.** `applyLayout` is the only thing that ever
   * populates `panes`, so every one of those reads runs against a collection that is genuinely, honestly EMPTY at this
   * point — not stale, not partially built. `panes.active(...)` is optional-chained everywhere it is called, and
   * `panes.all()`/`panes.of('lambda')` iterate zero entries. The invariant is that nothing in this module MISBEHAVES
   * for reading `panes` before `applyLayout`'s first call — every reader here resolves it live and every reader
   * tolerates empty, which is what makes reading it early safe rather than merely unobserved.
   *
   * `view` and `draw` are passed as thunks rather than the values themselves: `view` is not assigned until
   * the `EditorView` construction below, and `draw` (assigned via `createDraw` just below) calls
   * `linkWiring.drawLink` while `linkWiring.setLinkTo` calls `draw`, so one of the two directions has to be
   * late-bound either way.
   */
  linkWiring = createLinkWiring({
    view: () => view,
    statusHost: linkStatusHost,
    panes,
    draw: () => draw(),
    announce: (t: string) => notices.announce(t),
  })

  // ASSIGNED HERE, NOT DECLARED HERE — see the `let draw` comment above for why the split is forced
  // rather than stylistic. `panes` and `linkWiring` both exist as real values by this point (`panes` is
  // still empty until `applyLayout` first runs, near the end of this function — see `linkWiring`'s own
  // comment just above), which is what `createDraw` wants; `view` is still a thunk, for the same reason
  // `linkWiring` above takes it as one.
  //
  // `leaves` IS A THUNK — `leaves: () => leaves(tree).length`, resolved live against the tree
  // rather than a number captured once, because a split or a close changes it and `draw()` runs on
  // every recorded frame during playback. `draw.ts` itself never imports `layout.ts`: `setLayoutControls`
  // needs a leaf count, not a tree, and handing it a thunk over a raw number is what keeps `draw.ts`
  // from holding a second, possibly-stale opinion about the shape `main.ts` already tracks.
  //
  // `sourceAvailable` IS THE SAME ARRANGEMENT — whether a split may be offered the SOURCE pane, which is
  // true exactly while the tree holds no source leaf. It is the same predicate `splitLeaf` refuses on
  // (`kind === 'source' && hasSource(root)`), asked here so the split menu never offers what that call
  // would throw on; `layout.ts` keeps its own copy private because a tree operation must enforce its
  // invariant whatever the UI believes.
  const drawPage = createDraw({
    view: () => view,
    session,
    panes,
    links: linkWiring,
    trees,
    unseen,
    seedPane: (entry) => paneHost.seedPane(entry),
    leaves: () => leaves(tree).length,
    sourceAvailable: () => !leaves(tree).some((l) => l.pane === 'source'),
    arranged,
    // THE READOUT'S INPUTS (spec §9) — the program's stored result, and the runs it is to describe.
    readout,
    program: () => program,
    entries: () => resultEntries,
    resultsKey: (leg) => answeredKeys[leg],
    stepsInView: () => ws.switches.steps === 'view',
    stage: () => ws.switches.views === 'stage',
    stepBar,
    heads,
  })
  draw = () => {
    drawOwed = taking
    if (taking) return
    // HERE, SINCE A DRAW FOLLOWS EVERY WAY THE PAGE LETS A RUN GO: a reply, a choice, a view closed, or the timer that
    // moves a view (`SETTLE_MS`), after which no reply need come. **AND EACH CHOICE BEFORE THE NEXT `result`**, which
    // would else change what the line says of the run being left.
    forgetParts()
    takeAnsweredKeys()
    drawPage()
  }

  /**
   * THE DEBOUNCE PIPELINE — `compile.ts`'s own doc has the case for `schedule`'s dependencies and for
   * the `supersede()`-before-`setTimeout` ordering that must not move; this is only the construction
   * site. A PLAIN `const`, SAME REASON `replies` BELOW IS ONE: `linkWiring` is a real value by this
   * line, so this needs none of the `let` + thunk indirection `draw`/`linkWiring` themselves used two
   * blocks up.
   */
  const compile = createCompile({
    client: session.client,
    results,
    language: () => programLanguage,
    currying: curryingNow,
    legs: () => {
      postedKeys = pageKeys()
      return viewLegs.compileWants()
    },
    persist: (text) => writeProgramStorage({ ...programNow(), text }),
  })

  /**
   * THE REPLY SWITCH — `replies.ts`'s own doc has the case for its dependencies; this is only the
   * construction site. A PLAIN `const` RATHER THAN A `let` + THUNK LIKE `draw`/`linkWiring` ABOVE —
   * nothing calls `createReplies` before everything it needs already exists: `linkWiring` and `draw` are
   * both real values by this line, and both are passed bare below for exactly that reason. `view` is
   * passed as a thunk for the same reason `linkWiring`/`draw` themselves take it as one two blocks up.
   *
   * `session` ABOVE ALREADY BUILT ITS REPLY CALLBACK AGAINST A NAME — `replies` — THAT DID NOT EXIST YET
   * AT THAT POINT IN THE FILE, and that is the same forward reference this file already relies on for
   * `draw`/`linkWiring` themselves: the session's handler, which calls `replies.onReply(reply)`, is an arrow
   * function whose BODY is not evaluated until a reply actually arrives, by which time this assignment has long
   * since run.
   */
  const replies = createReplies({
    session,
    results,
    view: () => view,
    panes,
    links: linkWiring,
    trees,
    unseen,
    draw,
    setProgram: (r: ProgramResult) => {
      program = r
    },
    program: () => program,
    entries: (has) => viewLegs.entries(has),
    clif: {
      loaded: (state) => {
        clifLoadState = state
      },
    },
    asm: {
      loaded: (target, state, error) => {
        asmLoadState[target] = { state, error }
      },
      wanted: () => new Set(viewWants().flatMap(({ kind, key }) => (kind === 'asm' ? [key] : []))),
    },
    llvm: llvmIr,
    heads,
  })

  view = new EditorView({
    parent: editorHost,
    state: EditorState.create({
      doc: loaded.text,
      extensions: [
        lineNumbers(),
        history(),
        highlightActiveLine(),
        // ABOVE BOTH KEYMAPS BELOW, NOT BETWEEN THEM — `editor-keymap.ts`'s `keymapSlot` has the
        // mechanism, and it is about DOM event handlers rather than about key bindings.
        keymapSlot(keymapSetting.mode),
        keymap.of(
          navKeymap({
            uri: sourceUri,
            client: () => lspClient,
            reveal: (range) => revealRange(view, range),
            notify: (text) => notices.notify(text),
          }),
        ),
        // ANNOUNCED, NOT A NOTICE: a notice would end the one up now, and a pick's undo, which a keyboard user may be
        // leaving the editor to reach, goes with it.
        editorTab({ say: (text) => notices.announce(text) }),
        keymap.of([...defaultKeymap, ...historyKeymap]),
        // `colourFor`, NOT A SECOND `treeSitterColour` CALL SPELLING THE SAME FIELDS OUT: see `colourFor`'s doc.
        readingSlot({ language: programLanguage, currying: programCurrying }, colourFor),
        lspHover({ uri: sourceUri, client: () => lspClient }),
        declineMark,
        linkMark,
        focusMark,
        // AN EXPLICIT CLICK, NOT A CARET MOVE. Clicking an editor already means "place the caret", and
        // linking on every arrow key would fire constantly while navigating — and, worse, would have
        // to be airtight about the stale-index rule on every keystroke rather than only on clicks.
        // `mouseup` rather than `mousedown`, so a drag that selects text does not also link.
        EditorView.domEventHandlers({
          // NO FLUSH HERE. This editor posts `changeDocument` on every keystroke rather than on a debounce, so the
          // server's copy is never behind what is on screen.
          blur: () => {
            if (!formatOnBlur || focusKept || !sourceFormats()) return false
            const asked = view.state.doc
            lspClient
              .format(sourceUri())
              .then((edits) => applyEdits(view, edits, asked))
              .catch(() => {
                // The client reports the server; a blur is not the place to repeat it.
              })
            return false
          },
          mouseup: (event, v) => {
            const pos = v.posAtCoords({ x: event.clientX, y: event.clientY })
            if (pos === null) return false
            // CodeMirror positions are UTF-16 indices; the index speaks bytes. `Buffer` is not
            // available in a browser, so the conversion goes through the same `TextEncoder` the
            // byte/UTF-16 split already forces everywhere else in this app.
            linkWiring.linkAtSourceOffset(new TextEncoder().encode(v.state.doc.sliceString(0, pos)).length)
            return false
          },
        }),
        // The keyboard route to the same thing, `LINK_KEY`. Reachability without a mouse is the whole
        // point: a mouse-only primary interaction would have to be retrofitted rather than adjusted.
        keymap.of([
          {
            key: LINK_KEY,
            run: (v) => {
              const pos = v.state.selection.main.head
              linkWiring.linkAtSourceOffset(new TextEncoder().encode(v.state.doc.sliceString(0, pos)).length)
              return true
            },
          },
        ]),
        // `lintGutter()` AND NO `linter` SOURCE. Diagnostics are PUSHED, from the LSP worker through
        // `setCmDiagnostics` below, so there is nothing for a `linter` source to pull. The gutter is
        // the surface.
        lintGutter(),
        // DEFERRED-ACCESSIBILITY ITEM 16. CodeMirror gives its content a `textbox` role and no
        // name, so without this it would be announced as a text box with nothing said of what it holds. **THE LANGUAGE IS
        // READ FROM THE STATE**: CodeMirror asks for this before the listener below has set `programLanguage`, and the
        // name would be the last program's until the next update.
        EditorView.contentAttributes.of(({ state }) => {
          const { language } = readingOf(state)
          const named = language === 'redextape' ? '' : `, ${LANGUAGE_NAME[language]}`
          return { 'aria-label': `source program editor${named}` }
        }),
        EditorView.updateListener.of((u) => {
          const reading = readingSetBy(u)
          if (!u.docChanged && reading === null) return
          // A PICK'S UNDO WOULD THROW THIS EDIT AWAY, so it goes now — `openExample`'s own doc, and `offer`'s. **UNLESS THE
          // EDIT LEFT THE DOCUMENT AND HOW IT IS READ AS THEY WERE**: a format's answer may replace the document by the
          // same text (the language server sends no edit for text already formatted, but nothing here relies on that),
          // and with *format on blur* on it would end the undo on the way to it, for an edit that nothing is lost by.
          if (reading !== null || !u.startState.doc.eq(u.state.doc)) {
            pick?.dismiss()
            // A LINK'S UNDO PUTS BACK THE WHOLE DOCUMENT TOO (spec §5.5), so it goes on the same terms.
            withdrawOffer()
          }
          const src = u.state.doc.toString()
          // BEFORE THE TEXT, so that the language server never checks an rxML program in the mode of the one it replaces.
          if (reading !== null) takeCurrying(reading.currying)
          // NO HIGHLIGHTING DISPATCH HERE. The colourer above is a `ViewPlugin` that reparses from this
          // same update without being told, so there is nothing for this listener to push. See
          // `colour.ts`'s two-clocks paragraph.
          //
          // NOT DEBOUNCED, unlike `compile.schedule` below: the server costs 0.15 ms on a source document
          // of this size, and it is on another thread.
          if (reading !== null && reading.language !== programLanguage) takeLanguage(reading.language)
          else if (u.docChanged) lspClient.changeDocument(sourceUri(), src)
          // **THE SAME TEXT UNDER THE SAME READING IS THE PROGRAM ON SCREEN**: such a format edit clears no link and
          // compiles nothing, where a compile would put every run back at step 0. The server above is still told,
          // since its diagnostics put back the lint marks a whole-document edit drops.
          if (reading === null && !u.transactions.some(retexted)) return
          // STALE FROM THIS KEYSTROKE UNTIL THE NEXT COMPILE. `linkMark` clears its own decoration when an edit
          // is `retexted`; this clears the state behind it and, with the `draw()` it causes, the status line
          // AND EVERY VIEW'S PIN — design §6 case 4 requires every pane cleared, not only the source
          // echo. Without it, the λ window and the δ-table's `.is-linked` rows would stay painted from the
          // PREVIOUS index until the next `compiled` reply landed, while the status line already said "linking
          // resumes when this compiles". A MODE CHOSEN ALONE leaves the text a link stands on, and so the link.
          //
          // **`draw()` RUNS ON THIS KEYSTROKE, AND IT CLEARS MOST OF IT.** `compile.schedule` below claims its
          // generation synchronously, and the session's client repaints through `draw()` before
          // `schedule` returns — not 300 ms from now, when its debounce lands a `compiled`/`no-session`
          // reply. `clearLink` has made `linkable` false by then, so that `draw()` writes "linking resumes
          // when this compiles" to the status line, hands each λ view no pin, and gives each TM view on the
          // page an empty running focus before it renders it; a TM view off the page gets its focus from the
          // `draw()` that shows it. `focusMark` (the CodeMirror decoration) clears itself on the same terms
          // as `linkMark`.
          if (u.docChanged) linkWiring.clearLink()
          compile.schedule(src)
        }),
      ],
    }),
  })

  // JOINED AFTER CONSTRUCTION, because `follow` takes the view the assignment above was still
  // building. The slot above already holds this mode; joining is what carries a LATER change into it.
  keymapSetting.follow(view)

  /**
   * The source view's outline, a consumer of the panel primitive.
   *
   * **CLOSED UNLESS THE WORKSPACE SAYS OTHERWISE**, unlike the TM rules panel which defaults open.
   * A rules table is what a TM view is for; an outline is a way of navigating a file, and a list
   * of every definition taking room above the editor on a first visit is a cost paid by everyone for
   * something few will have asked for yet.
   */
  const sourceOutline = createOutlinePanel({
    open: ws.panels[SOURCE_LEAF]?.outline ?? false,
    onToggle: (open) => {
      ws = { ...ws, panels: withPanel(ws.panels, SOURCE_LEAF, 'outline', open) }
      persistWorkspace()
    },
    symbols: () => lspClient.documentSymbols(sourceUri()),
    reveal: (range) => revealRange(view, range),
  })
  // INSERTED RATHER THAN APPENDED: the panel sits between the view's header and its editor, and
  // it is built here — after `ws`, `persistWorkspace` and `view` all exist — rather than where
  // the rest of the source view is assembled.
  sourceHost.insertBefore(sourceOutline.panel.el, editorHost)
  // THE SOURCE VIEW'S TWO REGIONS (the view layouts spec §11.1): the outline over the editor. The editor takes what
  // the view has spare and scrolls inside it; the outline keeps its own height, what it lists up to a cap, until the
  // boundary between the two is dragged. The editor has no header, so a maximised outline leaves it its floor.
  const sourceRegions = new PanelStack(
    [
      {
        name: 'outline',
        label: 'outline',
        el: sourceOutline.panel.el,
        share: null,
        panels: [sourceOutline.panel],
        bodies: () => [sourceOutline.panel.body],
      },
      { name: 'editor', label: 'editor', el: editorHost, share: 1, panels: [], bodies: () => [editorHost] },
    ],
    ws.panelSizes[SOURCE_LEAF] ?? {},
    (sizes) => {
      ws = { ...ws, panelSizes: withPanelSizes(ws.panelSizes, SOURCE_LEAF, sizes) }
      persistWorkspace()
    },
  )
  sourceClosed = () => {
    sourceRegions.unmaximise()
    sourceOutline.panel.setOpen(false)
    sourceRegions.setSizes({})
  }

  lspClient.setCurrying(programCurrying)
  openSource()

  compile.schedule(loaded.text)

  // THE FIRST RECONCILE. `applyLayout()` builds the panes the tree in force names, attaches every host
  // (including `sourceHost`, built above) into `#views`, persists the tree, and calls `draw()` itself at
  // its own end — near the end of `main()` (`applySwitches()` below runs a second), after everything
  // else is wired (`view` included: `linkWiring`/`draw`/`compile`/`replies` all close over it as a
  // thunk; `draw()`'s own body reads `view()` directly, and has already done so above this line, from
  // `compile.schedule(loaded.text)` through `client.supersede()`). That call reads `panes` too, and
  // `applyLayout` is the only thing that ever populates `panes` (`THE LINK STATE` comment above), so it runs
  // against a collection that is genuinely empty: nothing before this line has BUILT a pane.
  paneHost.applyLayout()
  // **THE SWITCHES ARE APPLIED AFTER THE FIRST LAYOUT, NOT BEFORE IT** (spec §4). A restored workspace can
  // carry any of the eight combinations, and each of the three switches' consumers reads the tree or the
  // panes that `applyLayout()` above is what creates — so this is the earliest moment the page can be put
  // in the state the user left it in.
  applySwitches()

  // THE START-UP LINK'S NOTICE, NOW THAT EVERYTHING IT CAN UNDO EXISTS (spec §5.3): what it replaced is what storage
  // would have opened on — the program, and where it opened whole the workspace.
  if (startLink !== null) {
    // Its views' flags are in storage since `applyLayout` above: `replaceProgram`'s doc.
    if (startLink.kind !== 'unreadable') writeProgramStorage(programNow())
    announceOpen(startLink, {
      program: storedProgram,
      workspace: storedWorkspace,
      closed: closedYetHeld,
      whole: startLink.kind === 'whole',
    })
  }
  // A LINK PASTED INTO AN OPEN PAGE (spec §5.3). Any other fragment is left alone.
  addEventListener('hashchange', () => {
    if (isLink(location.hash)) void openLink(location.hash)
  })
  return view
}

/**
 * The app starts on import — `index.html` loads this module and nothing else.
 *
 * THE VIEW IS EXPORTED AS A PROMISE so the browser tests can drive the editor through CodeMirror's own
 * API rather than synthesizing key events into a contenteditable. Nothing in the product reads it.
 */
export const ready = main()
