import { type Line, lineOf, lineText, type Token, type TreePlaces, treePlaces } from './lambda-layout'
import type { Tree } from './lambda-tree'
import { byteIndexAt, byteToIndex, decorationRanges } from './spans'
import { Follow, ownScroll, SCROLL_SLACK } from './state-table'
import { tokenClassName } from './theme'
import type { LambdaState } from './types'
import { visibleWindow } from './virtual-list'

/** One laid-out line's height, in CSS pixels — `.term-line`'s `height` in `style.css` says the same. */
export const LINE_HEIGHT = 20
/** Rows drawn past each edge of the viewport, so a short scroll never shows an empty band. */
const OVERSCAN = 6
/**
 * The wide strip at every row's start that a mark on a node of more than one row, the result's block aside, is drawn
 * in, in CSS pixels. `style.css` draws its `.term-bar` lanes in strokes of a ninth of the strip, so this and
 * `NARROW_LANES` stay multiples of 9, for whole-pixel strokes. It stays at the view's left edge when the term scrolls
 * sideways, as a bar scrolled out of view would leave its node unmarked.
 *
 * **A STRIP OF ITS OWN, NOT THE ROW'S `2ch` MARGIN.** That margin is the `▸`/`▾` glyph's, and it moves with
 * the indent: at indent 0 — the root's row, the one a mark on the root starts on — the glyph fills it. Every
 * row keeps the strip whether or not a mark is showing, so no mark that comes or goes moves the text.
 */
export const LANES = 18
/**
 * The strip's width in a body too narrow for `LANES` (`lanesFor`): nine strokes of 1px, the thinnest. Nine is the
 * least that holds the three lines and the gaps between them, the bracket's tick past its line, and the focus
 * ring's 2px before the first line, touching it but not over it, so the lanes still differ by shape, not only by
 * colour.
 */
export const NARROW_LANES = 9
/** The fewest characters a line is laid out to, however narrow the body. */
const FLOOR = 24

/** Characters that fit a body `width` px wide past a strip `lanes` px wide, keeping the gutter and 2ch clear. */
const room = (width: number, lanes: number, ch: number) => Math.floor((width - lanes) / ch) - 4

/**
 * The strip's width in a body `width` px wide, for characters `ch` px wide: `NARROW_LANES` where `LANES` would leave
 * the layout at its floor, so a body at the floor gives less of its width to the strip.
 *
 * **DECIDED WITH `LANES` WHATEVER STRIP IS DRAWN.** The narrow strip raises `columns()`, and a choice made from
 * the columns it gave would turn the strip wide again.
 */
const lanesFor = (width: number, ch: number) => (room(width, LANES, ch) <= FLOOR ? NARROW_LANES : LANES)

/**
 * The characters a body `width` px wide lays a line out to, for characters `ch` px wide: what `columns()` answers.
 * Exported for a caller that holds the body's element but not the body, so it reads the layout's width rather than
 * working it out again.
 */
export const columnsAt = (width: number, ch: number) => Math.max(FLOOR, room(width, lanesFor(width, ch), ch))

/**
 * The columns the word `result` takes after a row, counted as the layout counts a row's: its six letters at 0.75em and
 * 0.5ch either side of them (`style.css`'s `.term .is-result::after`) come to five and a quarter, and the layout
 * counts whole columns.
 */
const WORD_COLUMNS = 6

/**
 * Whether the word `result` has room after `line` in a body that shows `width` columns without scrolling sideways:
 * the row's text and the word within them, so the word takes none of the room the layout leaves clear and never
 * scrolls the term sideways. **DROPPED, NEVER WRAPPED** (the list results design), as the TM's `little-endian` is:
 * wrapped, the word would take a row of its own and push the rows after it down, at the one step it is said.
 */
const wordFits = (line: Line, width: number) => line.indent + lineText(line).length + WORD_COLUMNS <= width

/** What the λ view asks of its owner when a row is used. */
export type BodyEvents = {
  /** Open or fold `node` — a gutter `▸`/`▾`, a chip, or a `… N nodes` fold was clicked or keyed. */
  readonly toggle: (node: number) => void
  /** Link from `node` — any other token was clicked, or Enter was pressed on a row with nothing closed on it. */
  readonly link: (node: number) => void
  /**
   * The lines the body shows changed — it scrolled, or its box was resized — and the term map's viewport box moves
   * with them. Only while the body is on the page: a box of no height shows nothing to outline.
   */
  readonly scrolled?: () => void
}

/**
 * The class a mark adds, and the words described to a screen reader where its node starts — once, on its first row.
 *
 * **THE WORDS ARE CSS GENERATED CONTENT, NOT TEXT NODES** (`[data-marks]::before { content: attr(…) }`,
 * visually hidden). Generated content is part of what a screen reader reads, and it is not part of
 * `textContent` — which every reader of `.term` reads. In hidden spans, every comparison of the λ view's
 * text would depend on which marks were showing at that moment.
 */
const MARKS = {
  'is-next-redex': 'next redex:',
  'is-contractum': 'just produced:',
  'is-linked': 'linked:',
  'is-result': 'result:',
} as const
type Mark = keyof typeof MARKS

/** A mark on one node, and the rows the node's tokens are on. */
type MarkSpan = {
  readonly mark: Mark
  readonly node: number
  /** The first row holding one of the node's tokens. */
  readonly first: number
  /** That token's place in its row: where the mark's words are read. */
  readonly at: number
  /** The last row holding one of the node's tokens. */
  readonly last: number
}

/**
 * Where each mark on `tree` falls in `lines`: the next redex, the contractum, every node `linked` names, and the root
 * when `result` says it is the run's result, whatever it is. A mark whose node no line shows — folded away inside
 * another node — is left out, as no token of it is drawn.
 *
 * **ONE PASS OVER EVERY TOKEN, NOT ONE PER ROW DRAWN.** A row outside the virtual window is not in the DOM, so a
 * mark that spans rows is drawn by each of its rows from the line indices kept here, not measured from elements.
 * **AND NOT ONE PER MARK**: every node's rows are found at once, as a link to a construct reduction has copied
 * hundreds of times would otherwise pay the whole pass once per copy.
 */
function markSpans(tree: Tree, lines: readonly Line[], linked: readonly number[], result: boolean): MarkSpan[] {
  const marks: [Mark, number][] = []
  const add = (mark: Mark, node: number | null) => {
    if (node !== null) marks.push([mark, node])
  }
  add('is-next-redex', tree.wire.nextRedex)
  add('is-contractum', tree.wire.contractum)
  for (const l of linked) add('is-linked', l)
  if (result) add('is-result', 0)
  if (marks.length === 0) return []
  // Each node's first token, as its row and its place in that row, and its last row; -1 where none is drawn.
  const first = new Int32Array(tree.count).fill(-1)
  const at = new Int32Array(tree.count)
  const last = new Int32Array(tree.count).fill(-1)
  for (const [i, line] of lines.entries()) {
    for (const [k, tok] of line.tokens.entries()) {
      if ((first[tok.node] as number) < 0) {
        first[tok.node] = i
        at[tok.node] = k
      }
      last[tok.node] = i
    }
  }
  // A CHILD COMES AFTER ITS PARENT IN PRE-ORDER, so walking back reaches each node with its subtree folded in.
  for (let c = tree.count - 1; c > 0; c -= 1) {
    const f = first[c] as number
    if (f < 0) continue
    const p = tree.parent[c] as number
    const fp = first[p] as number
    if (fp < 0 || f < fp || (f === fp && (at[c] as number) < (at[p] as number))) {
      first[p] = f
      at[p] = at[c] as number
    }
    if ((last[c] as number) > (last[p] as number)) last[p] = last[c] as number
  }
  const out: MarkSpan[] = []
  for (const [mark, node] of marks) {
    const f = first[node] as number
    const l = last[node] as number
    if (f >= 0) out.push({ mark, node, first: f, at: at[node] as number, last: l })
  }
  return out
}

/**
 * Row `i`'s one piece of `mark`'s bar, for `spans`, the nodes of more than one row it marks that hold row `i`.
 * **ONE PIECE HOWEVER MANY NODES**: a link's copies of one construct nest or meet on a row, and two pieces in
 * one lane draw over each other. Each node's first and last rows get a tick; where the line runs on through
 * that edge, for a node round it or one that meets it on that row, the tick is a tee (`data-tee`), so a corner
 * is where the line stops.
 */
function bar(mark: Mark, spans: readonly MarkSpan[], i: number): HTMLElement {
  const el = document.createElement('span')
  el.className = 'term-bar'
  el.dataset.lane = mark.slice('is-'.length)
  const tee: string[] = []
  if (spans.some((s) => s.first === i)) {
    el.dataset.first = ''
    if (spans.some((s) => s.first < i)) tee.push('first')
  }
  if (spans.some((s) => s.last === i)) {
    el.dataset.last = ''
    if (spans.some((s) => s.last > i)) tee.push('last')
  }
  if (tee.length > 0) el.dataset.tee = tee.join(' ')
  el.setAttribute('aria-hidden', 'true')
  return el
}

function tokenClass(tok: Token): string {
  switch (tok.kind) {
    case 'binder':
      return tokenClassName('Binder')
    case 'ident':
      return tokenClassName('Ident')
    case 'keyword':
      return tokenClassName('Keyword')
    case 'chip':
      return `term-chip ${tokenClassName(/^\d+$/.test(tok.text) ? 'Nat' : 'Bool')}`
    case 'fold':
      return 'term-fold'
    default:
      return tokenClassName('Punct')
  }
}

/**
 * The node a row's `▸`/`▾` opens or folds and whether it is open, or `null` for a row that discloses nothing.
 *
 * **OPEN IS THE DISCLOSED NODE'S STATE, NOT THE ROW'S.** An application whose head is too wide writes that
 * head's first line as its own (`codeLines`), so a folded head's `… N nodes` sits on the row of an open
 * application. Read as "any fold on the row", the application would show `▸`, with ←/→ inverted on it.
 *
 * **A ROW THE LAYOUT GIVES NO NODE DISCLOSES ITS CHIPS.** A chip is a fold with a label (Plan 7 part 4 spec
 * §5.2), and one line either way: closed it is its chip, and opened, a small numeral still fits the row it was
 * on. So such a row discloses the first chip on it that is open, or else the first that is closed — wherever
 * it stands, since numerals and booleans are mostly arguments (`g 2`). Open first, so that with two chips on
 * a row, opening both and folding one never strands the other open.
 *
 * **A ROW THE LAYOUT GIVES A NODE DISCLOSES THAT NODE,** and the head its application took the row from is
 * not it — a chip, or a λ that broke or is folded (`Line.inner`): the `▸`/`▾` stays the application's.
 * `#key`'s ← folds such a head, once opened, before the application; a pointer cannot, short of "reset folds".
 */
function disclosure(tree: Tree, line: Line): { node: number; open: boolean } | null {
  const node = line.disclose
  if (node >= 0) {
    return { node, open: !line.tokens.some((t) => t.node === node && (t.kind === 'fold' || t.kind === 'chip')) }
  }
  const chips = chipsOn(tree, line)
  return chips.find((c) => c.open) ?? chips[0] ?? null
}

/** The first thing closed on `line` — a `… N nodes` or a chip — which → and Enter open. */
function firstClosed(line: Line | undefined): Token | undefined {
  return line?.tokens.find((t) => t.kind === 'fold' || t.kind === 'chip')
}

/**
 * The chip-shaped nodes that start on `line`, in order, other than the node the row discloses: closed, a node
 * is its chip token; open, its `λ` or its `(`.
 *
 * **A `)` IS NOT A START.** `codeLines` closes a broken node's parenthesis on that node's last row, the one
 * place a node's token lands on a later row than its first; read as a chip there, a leaf row ending a broken
 * chip would show `▾`, say `aria-expanded`, and fold the chip from its closing line.
 */
function chipsOn(tree: Tree, line: Line): { node: number; open: boolean }[] {
  const out: { node: number; open: boolean }[] = []
  for (const t of line.tokens) {
    if (t.text === ')' || t.node === line.disclose || out.some((c) => c.node === t.node)) continue
    if (tree.chip(t.node) === null) continue
    out.push({ node: t.node, open: t.kind !== 'chip' })
  }
  return out
}

/**
 * A frame's recorded text, flat: token spans, the contractum marked, and the cut.
 * What the body shows before a step's tree arrives, and when the tree was refused.
 */
export function flatText(frame: LambdaState | null, note: string | null): Node[] {
  if (frame === null) return note === null ? [] : [document.createTextNode(note)]
  const ranges = decorationRanges(frame.spans, frame.text)
  let from = -1
  let to = -1
  if (frame.redex_span !== null) {
    const map = byteToIndex(frame.text)
    from = byteIndexAt(map, frame.redex_span.start)
    to = byteIndexAt(map, frame.redex_span.end)
  }
  const out: Node[] = []
  // THE CONTRACTUM IS ONE SPAN ROUND ITS RUN, the text between its tokens included, so it is drawn as one wash
  // and one underline rather than one round each word.
  let mark: HTMLElement | null = null
  let at = 0
  for (const r of ranges) {
    if (r.from < at) continue
    const inside = to > from && r.from >= from && r.to <= to
    if (!inside) mark = null
    // A GAP GOES INSIDE ONLY BETWEEN TWO OF THE CONTRACTUM'S TOKENS: the one before its first is not its text.
    if (r.from > at) {
      const gap = document.createTextNode(frame.text.slice(at, r.from))
      if (mark === null) out.push(gap)
      else mark.append(gap)
    }
    if (inside && mark === null) {
      mark = document.createElement('span')
      mark.className = 'term-mark is-contractum'
      out.push(mark)
    }
    const el = document.createElement('span')
    el.className = r.className
    el.textContent = frame.text.slice(r.from, r.to)
    if (mark === null) out.push(el)
    else mark.append(el)
    at = r.to
  }
  if (at < frame.text.length) out.push(document.createTextNode(frame.text.slice(at)))
  if (frame.cut !== null) {
    const more = document.createElement('span')
    more.className = 'truncated'
    more.textContent = frame.cut === 'Depth' ? ' … too deep' : ' … truncated'
    out.push(more)
  }
  if (note !== null) {
    const n = document.createElement('p')
    n.className = 'term-note'
    n.textContent = note
    out.push(n)
  }
  return out
}

let seq = 0

let canvas: CanvasRenderingContext2D | null | undefined
/** One 2D context for every body's width measurement, made on first use. */
function measurer(): CanvasRenderingContext2D | null {
  if (canvas === undefined) canvas = document.createElement('canvas').getContext('2d')
  return canvas
}

/**
 * The λ view's body: a laid-out term, virtualized by line, or a frame's flat text (Plan 7 part 4 spec §5).
 *
 * **ONE ELEMENT, `.term`, IN BOTH MODES.** Every test and every stylesheet rule that reads the λ term
 * reads `.term`; what changes between modes is what is inside it and which role it carries — `tree` for
 * either layout, `region` for flat text. `data-layout` says which is showing: `code`, `outline` or `flat`.
 *
 * **THE CODE LAYOUT IS A TREE TOO, NOT A LIST.** A roving cursor (`aria-activedescendant`) and
 * `aria-expanded` are not valid on a list's items, and its lines nest as the outline's rows do.
 *
 * **ONE TAB STOP.** The body is focusable and holds a roving active row (`aria-activedescendant`), so a
 * term of three thousand lines is not three thousand tab stops.
 *
 * **FOLLOWING IS `state-table.ts`'s `Follow`, REUSED.** The body keeps the next redex in view until a user
 * scroll detaches it; its own writes to `scrollTop` are recorded so their echoes are not read as intent.
 */
export class LambdaBody {
  readonly el: HTMLElement
  /** Told whenever tree availability or following changes. */
  onFollowChange?: (state: { readonly available: boolean; readonly following: boolean }) => void
  /** Last `(available, following)` reported to `onFollowChange`. */
  #toldFollow: { readonly available: boolean; readonly following: boolean } | null = null
  #spacer: HTMLElement
  #rows: HTMLElement
  #flat: HTMLElement
  #follow = new Follow()
  #on: BodyEvents
  #id = seq++
  #tree: Tree | null = null
  #lines: readonly Line[] = []
  /** Each of `#lines`' places among its siblings, counted with them (`treePlaces`). */
  #places: TreePlaces = treePlaces([])
  #linked: readonly number[] = []
  #result = false
  /** Where the marks on `#tree` fall in `#lines`, kept until either changes. */
  #spans: readonly MarkSpan[] = []
  /**
   * Whether the result's word has room after the text of the root's first row (`wordFits`); where it has not, the
   * result's marks are `is-wordless`.
   */
  #word = true
  #outline = false
  #active = 0
  #painted = ''
  /** The first line showing the next redex (`lineOf`), kept while the tree and its lines are: every scroll paints. */
  #redexLine: number | undefined
  /** The strip's width the drawn rows have, from `lanesFor` at the last paint. */
  #lanes = LANES
  /** The body's height at its last paint: how its `scroll` handler tells a clamp from a user's scroll. */
  #drawnHeight = 0

  constructor(on: BodyEvents) {
    this.#on = on
    this.el = document.createElement('div')
    this.el.className = 'term'
    this.el.tabIndex = 0
    this.el.setAttribute('aria-label', 'λ term')
    // A WRITE TO THE BODY'S SCROLL FROM OUTSIDE THIS CLASS REACHES `Follow` THROUGH THIS — `state-table.ts`'s
    // `restoreScroll`.
    ownScroll(this.el, this.#follow)
    this.#flat = document.createElement('div')
    this.#flat.className = 'term-flat'
    this.#spacer = document.createElement('div')
    this.#spacer.className = 'term-spacer'
    this.#rows = document.createElement('div')
    this.#rows.className = 'term-rows'
    this.#spacer.append(this.#rows)
    this.el.append(this.#flat, this.#spacer)
    this.el.addEventListener('scroll', () => {
      // A SCROLL EVENT ON A BOX WITH NO HEIGHT IS NEVER USER INTENT (`VirtualGrid`'s scroll handler has the rule
      // table's case). A paint's write is reported at the next rendering update, not at once, and a view Stage takes
      // off the page between the two is sent it where its `scrollTop` reads 0: read as the user's, it would detach a
      // view nobody had touched, which would come back at the top with "follow redex" offered. Nobody can scroll a body
      // that is not on the page, so there is nothing here to honour.
      if (this.el.clientHeight === 0) return
      // A BOX THAT CHANGED HEIGHT SINCE ITS LAST PAINT MAY HAVE HAD ITS SCROLL CLAMPED, and a window resize reports
      // that clamp's `scroll` BEFORE the resize observer below runs; read as the user's scroll, the clamp would detach
      // a body following a redex at its term's end. The observer's own `onResize` cannot record a clamp it runs after.
      if (this.el.clientHeight !== this.#drawnHeight) this.#follow.onResize(this.el.scrollTop)
      this.#follow.onScroll(this.el.scrollTop)
      this.#paint()
      this.#on.scrolled?.()
    })
    this.el.addEventListener('click', (e) => this.#click(e))
    this.el.addEventListener('keydown', (e) => this.#key(e))
    // THE BODY'S HEIGHT CHANGES WITH NOTHING THE VIEW DRAWS: `.term` takes the height its λ view has spare, so resizing
    // the window resizes it, and a view put back on the page comes back from 0. A body following near the term's end
    // then has its scroll clamped, and the clamp's `scroll` must not read as the user's: when it comes after this
    // callback, `Follow.onResize` here records it, and when it comes before — a window resize — the scroll handler's
    // height check does. One following mid-term has rows to draw that the old window did not reach, and a redex to
    // centre in the new height. The term map is told too: a box that grew or shrank shows other lines with no `scroll`
    // to say so.
    new ResizeObserver(() => {
      this.#follow.onResize(this.el.scrollTop)
      this.#paint()
      if (this.el.clientHeight > 0) this.#on.scrolled?.()
    }).observe(this.el)
  }

  /**
   * Characters that fit one line at the body's current width — the layout's `width`.
   *
   * **MEASURED ON A CANVAS, NOT WITH A SPAN IN THE BODY.** A measuring span is text inside `.term`, and
   * every reader of the λ view reads `.term`'s text; such a span would put `0000000000` at the head of
   * every term it drew.
   */
  columns(): number {
    const ch = this.#ch()
    if (ch === null) return 80
    return columnsAt(this.el.clientWidth, ch)
  }

  /**
   * Characters that fit one line at the body's current width without scrolling it sideways: `columns()` without its
   * floor, which lays a line out wider than a narrow body.
   */
  #shownColumns(): number {
    const ch = this.#ch()
    if (ch === null) return this.columns()
    return room(this.el.clientWidth, lanesFor(this.el.clientWidth, ch), ch)
  }

  /** The width of one character of the body's font, or `null` where there is none to measure. */
  #ch(): number | null {
    const ctx = measurer()
    if (ctx === null || this.el.clientWidth === 0) return null
    ctx.font = getComputedStyle(this.el).font
    const ch = ctx.measureText('0000000000').width / 10
    return ch > 0 ? ch : null
  }

  /** The strip's width at the body's width now: the one `columns()` takes off the layout's. */
  #lanesNow(): number {
    const ch = this.#ch()
    return ch === null ? LANES : lanesFor(this.el.clientWidth, ch)
  }

  get following(): boolean {
    return this.#follow.following
  }

  /** The lines on screen, first and last — what the term map outlines. */
  get visible(): { first: number; last: number } {
    const w = visibleWindow(this.#lines.length, LINE_HEIGHT, this.el.clientHeight, this.el.scrollTop, 0)
    return { first: w.firstIndex, last: w.lastIndex }
  }

  /** Follow the next redex again, and scroll to it now. */
  attach(): void {
    this.#follow.attach()
    this.#painted = ''
    this.#paint()
  }

  /** Stop following the next redex and repaint so follow state notifies listeners. */
  detach(): void {
    this.#follow.detach()
    this.#paint()
  }

  /**
   * Scroll so `line` is centred, as a user would — which detaches following, here and not on the scroll's own
   * event: that comes a frame later, and a tree drawn before it, still following, would put the view straight back
   * on the redex — the keyboard's trap, met by a term map pick and by a pin's first scroll.
   */
  reveal(line: number): void {
    this.#follow.detach()
    this.el.scrollTop = Math.max(0, line * LINE_HEIGHT - this.el.clientHeight / 2)
    this.#paint()
  }

  /**
   * Show `lines` of `tree`. `stale` says the tree belongs to a step other than the one on display; `result`, that its
   * root is the run's result, marked round its run on one row or as a block over several.
   */
  showTree(
    tree: Tree,
    lines: readonly Line[],
    outline: boolean,
    linked: readonly number[],
    stale: boolean,
    result = false,
  ): void {
    const same =
      tree === this.#tree &&
      lines === this.#lines &&
      outline === this.#outline &&
      sameList(linked, this.#linked) &&
      result === this.#result
    this.#flat.hidden = true
    this.#spacer.hidden = false
    if (!same) {
      this.#flat.replaceChildren()
      this.#tree = tree
      this.#lines = lines
      this.#places = treePlaces(lines)
      this.#linked = linked
      this.#result = result
      this.#spans = markSpans(tree, lines, linked, result)
      // WEIGHED AT THE COLUMNS THE BODY SHOWS, NOT THE ONES THE LINES WERE LAID OUT TO: the pane lays them out at
      // `columns()` in the draw that shows them, which below the layout's floor is wider than the body, and a word that
      // fits the layout there would scroll the term sideways. A resize alone lays nothing out, so the word keeps what
      // was weighed here until the next layout.
      const root = this.#spans.find((s) => s.mark === 'is-result')
      this.#word = root === undefined || wordFits(lines[root.first] as Line, this.#shownColumns())
      this.#outline = outline
      this.#active = Math.min(this.#active, Math.max(0, lines.length - 1))
      this.#painted = ''
      this.#redexLine = undefined
    }
    this.el.setAttribute('role', 'tree')
    this.el.dataset.layout = outline ? 'outline' : 'code'
    this.el.dataset.step = String(tree.wire.step)
    if (stale) {
      this.el.dataset.stale = 'true'
      this.el.setAttribute('aria-busy', 'true')
    } else {
      delete this.el.dataset.stale
      this.el.removeAttribute('aria-busy')
    }
    this.#paint()
  }

  /** Show a frame's recorded text — before a step's tree arrives, or with `note` when it was refused. */
  showText(frame: LambdaState | null, note: string | null): void {
    this.showFlat(flatText(frame, note))
  }

  /** Show `nodes` as flat text in place of any tree. */
  showFlat(nodes: readonly Node[]): void {
    const mine = this.el.scrollTop
    this.#tree = null
    this.#lines = []
    this.#places = treePlaces([])
    this.#painted = ''
    this.#redexLine = undefined
    this.#rows.replaceChildren()
    this.#spacer.style.height = '0px'
    this.#spacer.hidden = true
    this.#flat.hidden = false
    this.el.setAttribute('role', 'region')
    this.el.dataset.layout = 'flat'
    this.el.removeAttribute('aria-activedescendant')
    delete this.el.dataset.step
    delete this.el.dataset.stale
    this.el.removeAttribute('aria-busy')
    this.#flat.replaceChildren(...nodes)
    this.#tell()
    // THE SPACER GOES, THE BROWSER CLAMPS `scrollTop` AND REPORTS THE CLAMP AS A SCROLL — `#paint`'s trap,
    // met on the way out of a tree. Unrecorded, every flat interlude (a recompile, a refused step, a new build
    // with no tree yet) would read as the user scrolling away, and the next tree would not be followed.
    // Recorded rather than ignoring every scroll while no tree is shown, so a user who scrolls a long flat
    // text still takes control as they would of a tree. Reading `scrollTop` forces the layout that clamps.
    if (this.el.scrollTop !== mine) this.#follow.onProgrammaticScroll(this.el.scrollTop)
  }

  #rowId(i: number): string {
    return `term-${this.#id}-row-${i}`
  }

  /**
   * Where row `i` ends in the view's scroll: at the next row's top, and the last row at the spacer's end, past the pixel
   * `.term-spacer` keeps below the rows. Following and the keys both scroll to it, so a view either one takes to the last
   * row reaches that pixel, which a view's clip can take in place of a result block's bottom edge on the row's foot.
   */
  #foot(i: number): number {
    return i < this.#lines.length - 1 ? (i + 1) * LINE_HEIGHT : this.#spacer.offsetHeight
  }

  /**
   * Tell the view when tree availability or following changes. Every change ends in a paint — a user's
   * scroll, `attach`, a key that scrolls, a tree shown — or in a flat render, where there is no tree to
   * follow.
   */
  #tell(): void {
    const available = this.#tree !== null
    const following = this.#follow.following
    if (available !== this.#toldFollow?.available || following !== this.#toldFollow?.following) {
      this.#toldFollow = { available, following }
      this.onFollowChange?.({ available, following })
    }
  }

  #paint(): void {
    this.#tell()
    const tree = this.#tree
    if (tree === null) {
      // FLAT TEXT'S HEIGHT IS RECORDED AS IT STANDS: the browser lays it out, not this paint. Left at the last
      // tree's, every scroll of flat text of another height would read as a clamp, and the user could not take
      // control of it as they can of a tree. A paint reaches here after any change of the flat text's height,
      // from the resize observer.
      this.#drawnHeight = this.el.clientHeight
      return
    }
    const total = this.#lines.length * LINE_HEIGHT
    const height = `${total}px`
    const resized = this.#spacer.style.height !== height
    this.#spacer.style.height = height
    // READ AFTER THE RESIZE: `.term`'s height follows its content up to its cap.
    const viewport = this.el.clientHeight
    this.#drawnHeight = viewport
    // **A SPACER THAT SHRINKS UNDER THE SCROLL CLAMPS IT HERE WHEN NO ROW HOLDS THE RANGE UP**, and not at the
    // replacement below, which records the clamp it sees. The rows of a body that was off the page were last drawn at
    // its top, by the resize observer's paint; `pane-host.ts` then puts the body's scroll back where it was, and a
    // term laid out shorter for the width it returns at clamps that position on the read above. Where the clamp lands
    // on the redex's own position nothing below writes, so nothing announces it, and the body's `scroll` would read as
    // the user's. Recorded as a resize's clamp is, and only when the spacer's height changed, so a scroll of the user's
    // that no paint resized is still theirs.
    if (resized) this.#follow.onResize(this.el.scrollTop)
    const redex = tree.wire.nextRedex
    if (redex !== null) {
      this.#redexLine ??= lineOf(tree, this.#lines, redex)
      const at = this.#redexLine
      // CLAMPED TO THE LAST ROW'S FOOT (`#foot`), which binds for any redex within half a view of the term's end.
      const end = this.#foot(this.#lines.length - 1)
      const top = at < 0 ? null : this.#follow.targetScrollTop(at, LINE_HEIGHT, viewport, end)
      if (top !== null && top !== this.el.scrollTop) {
        this.#follow.onProgrammaticScroll(top)
        this.el.scrollTop = top
      }
    }
    // THE ACTIVE ROW COMES WITH THE VIEW, so `aria-activedescendant` always names a drawn row. Following, or
    // a user's scroll, can carry the view off it — on a tall term the first draw does — and a row outside the
    // drawn window is not in the DOM to be named. Kept to whole rows on screen, not the overscan.
    if (viewport > 0) {
      const top = Math.ceil((this.el.scrollTop - SCROLL_SLACK) / LINE_HEIGHT)
      const bottom = Math.max(top, Math.floor((this.el.scrollTop + viewport + SCROLL_SLACK) / LINE_HEIGHT) - 1)
      this.#active = Math.min(Math.max(this.#active, top), bottom, this.#lines.length - 1)
    }
    const w = visibleWindow(this.#lines.length, LINE_HEIGHT, viewport, this.el.scrollTop, OVERSCAN)
    // THE STRIP'S WIDTH IS IN THE KEY: a resize across `lanesFor`'s threshold changes no drawn row's index.
    this.#lanes = this.#lanesNow()
    const key = `${w.firstIndex}:${w.lastIndex}:${this.#active}:${this.#lanes}`
    if (key === this.#painted) return
    this.#painted = key
    const mine = this.el.scrollTop
    this.#rows.style.transform = `translateY(${w.offsetY}px)`
    // THE STRIP'S WIDTH HAS ONE SOURCE, the one `columns()` takes off the layout's width.
    this.#rows.style.setProperty('--lanes', `${this.#lanes}px`)
    const rows: HTMLElement[] = []
    for (let i = w.firstIndex; i <= w.lastIndex; i += 1) rows.push(this.#row(tree, i))
    this.#rows.replaceChildren(...rows)
    // A SHRINKING TERM CLAMPS `scrollTop` ONLY ONCE ITS OLD ROWS ARE GONE — they sit absolutely positioned
    // far down and hold the scroll height up until this replacement — AND THE BROWSER REPORTS THE CLAMP AS A
    // SCROLL. Unrecorded, `Follow` would read it as the user scrolling away and stop following: a run's last
    // step, a one-line chip, would detach the view, and stepping back would then leave the redex below the
    // drawn window. Reading `scrollTop` here forces the layout that applies the clamp.
    if (this.el.scrollTop !== mine) this.#follow.onProgrammaticScroll(this.el.scrollTop)
    if (this.#active >= w.firstIndex && this.#active <= w.lastIndex) {
      this.el.setAttribute('aria-activedescendant', this.#rowId(this.#active))
    } else {
      this.el.removeAttribute('aria-activedescendant')
    }
  }

  #row(tree: Tree, i: number): HTMLElement {
    const line = this.#lines[i] as Line
    const el = document.createElement('div')
    el.className = i === this.#active ? 'term-line is-active' : 'term-line'
    el.id = this.#rowId(i)
    el.dataset.line = String(i)
    el.setAttribute('role', 'treeitem')
    el.setAttribute('aria-setsize', String(this.#places.setsize[i]))
    el.setAttribute('aria-posinset', String(this.#places.posinset[i]))
    el.setAttribute('aria-level', String(line.level))
    const lanes = document.createElement('span')
    lanes.className = 'term-lanes'
    lanes.setAttribute('aria-hidden', 'true')
    const gutter = document.createElement('span')
    gutter.className = 'term-gutter'
    gutter.setAttribute('aria-hidden', 'true')
    // THE GLYPH IS CSS (`.term-gutter[data-open]::before`), NOT TEXT, and so is the indentation — the gutter's
    // margin — so a reader of `.term`'s text reads the term, not the chrome drawn around it.
    const d = disclosure(tree, line)
    if (d !== null) {
      gutter.dataset.open = String(d.open)
      gutter.dataset.node = String(d.node)
      // A GLYPH-ONLY CONTROL SAYS WHAT IT WILL DO IN ITS TOOLTIP (the umbrella's rule 1). It has no accessible
      // name to agree with: it is hidden from assistive tech, where the row's `aria-expanded` and ←/→ do its job.
      gutter.title = d.open ? 'fold' : 'open'
      el.setAttribute('aria-expanded', String(d.open))
    }
    gutter.style.marginInlineStart = `${line.indent}ch`
    el.append(lanes, gutter)
    // A MARK IS DRAWN ONCE PER NODE, NEVER ONCE PER TOKEN: drawn round every word, a mark on the root boxes the
    // whole term and the term cannot be read. A node of more than one row is marked by a bar in its mark's lane,
    // one piece per row, so a bar never covers text; a node inside one row by one span round its run of tokens.
    const here = this.#spans.filter((s) => s.first <= i && i <= s.last).sort((a, b) => a.node - b.node)
    for (const mark of Object.keys(MARKS) as Mark[]) {
      const tall = here.filter((s) => s.mark === mark && s.first < s.last)
      if (tall.length === 0) continue
      // THE RESULT OVER MORE THAN ONE ROW IS A BLOCK, NOT A BAR (the list results design): each of its rows is
      // `is-result-row`, and `style.css` tints them and draws one edge round them, the word after the first row's text
      // where it has room.
      if (mark !== 'is-result') lanes.append(bar(mark, tall, i))
      else {
        el.classList.add('is-result-row')
        el.classList.toggle('is-wordless', !this.#word)
        el.classList.toggle(
          'is-result-first',
          tall.some((s) => s.first === i),
        )
        el.classList.toggle(
          'is-result-last',
          tall.some((s) => s.last === i),
        )
      }
    }
    // ONE SPAN PER NODE, ITS MARKS ITS CLASSES, so two marks on one node both show (`style.css` draws each pair).
    // Nodes nest and a node's tokens are one unbroken run, so the runs on a row nest too; ascending order is
    // outermost first, and each run opens inside the innermost one still open.
    const runs = new Map<number, Mark[]>()
    for (const s of here) if (s.first === s.last) runs.set(s.node, [...(runs.get(s.node) ?? []), s.mark])
    const open: { node: number; el: HTMLElement }[] = []
    for (const [k, tok] of line.tokens.entries()) {
      const closed = open.findIndex((o) => !tree.contains(o.node, tok.node))
      if (closed >= 0) open.length = closed
      for (const [node, marks] of runs) {
        if (!tree.contains(node, tok.node) || open.some((o) => o.node === node)) continue
        const run = document.createElement('span')
        const wordless = marks.includes('is-result') && !this.#word
        run.className = ['term-mark', ...marks, ...(wordless ? ['is-wordless'] : [])].join(' ')
        ;(open.at(-1)?.el ?? el).append(run)
        open.push({ node, el: run })
      }
      const starting = (Object.keys(MARKS) as Mark[]).filter((m) =>
        here.some((s) => s.mark === m && s.first === i && s.at === k),
      )
      const span = document.createElement('span')
      span.className = tokenClass(tok)
      span.dataset.node = String(tok.node)
      if (starting.length > 0) span.dataset.marks = `${starting.map((m) => MARKS[m]).join(' ')} `
      span.textContent = tok.text
      ;(open.at(-1)?.el ?? el).append(span)
    }
    return el
  }

  #click(e: MouseEvent): void {
    const target = e.target
    if (!(target instanceof HTMLElement)) return
    const row = target.closest<HTMLElement>('.term-line')
    if (row !== null) this.#active = Number(row.dataset.line)
    const node = Number.parseInt(target.dataset.node ?? '', 10)
    if (!Number.isNaN(node)) {
      const opens = ['term-gutter', 'term-chip', 'term-fold'].some((c) => target.classList.contains(c))
      if (opens) this.#on.toggle(node)
      else this.#on.link(node)
    }
    // THE CLICKED ROW IS PAINTED ACTIVE HERE, not left to the redraw the event brings: a click that links
    // nothing brings none. A no-op when that redraw already painted it — the paint is keyed by the active row.
    this.#paint()
  }

  #key(e: KeyboardEvent): void {
    // A CHORD IS THE BROWSER'S, as Alt+ArrowLeft is its Back.
    if (e.altKey || e.ctrlKey || e.metaKey) return
    const tree = this.#tree
    if (tree === null || this.#lines.length === 0) return
    const line = this.#lines[this.#active]
    const page = Math.max(1, Math.floor(this.el.clientHeight / LINE_HEIGHT) - 1)
    let next = this.#active
    switch (e.key) {
      case 'ArrowDown':
        next += 1
        break
      case 'ArrowUp':
        next -= 1
        break
      case 'PageDown':
        next += page
        break
      case 'PageUp':
        next -= page
        break
      case 'Home':
        next = 0
        break
      case 'End':
        next = this.#lines.length - 1
        break
      case 'ArrowLeft': {
        // ← FOLDS THE INNERMOST OPEN THING ON THE ROW FIRST, undoing → in reverse: an open chip, then the head
        // the application took the row from, then the row's own node. On a row the layout gives no node, the
        // chip is also the row's disclosure. On the first ← of a broken head the row's `aria-expanded`, which is the
        // application's, stays: folding the head removes its rows without collapsing the application.
        if (line === undefined) return
        const d = disclosure(tree, line)
        const head = line.inner
        const headOpen = head !== undefined && !line.tokens.some((t) => t.node === head && t.kind === 'fold')
        const node =
          chipsOn(tree, line).find((c) => c.open)?.node ??
          (headOpen ? head : undefined) ??
          (d?.open ? d.node : undefined)
        if (node === undefined) return
        e.preventDefault()
        this.#on.toggle(node)
        return
      }
      case 'ArrowRight': {
        // → OPENS WHAT IS CLOSED ON THE ROW: the node it discloses when that is folded, and otherwise the
        // first fold or chip inside it — which is how the keyboard reaches a folded head on its application's row.
        const closed = firstClosed(line)
        if (closed === undefined) return
        e.preventDefault()
        this.#on.toggle(closed.node)
        return
      }
      case 'Enter': {
        const first = line?.tokens[0]
        if (first === undefined) return
        e.preventDefault()
        // ENTER OPENS WHAT → OPENS — "a chip opens on click or Enter, like any fold" (Plan 7 part 4 spec
        // §5.2) — and links from a row with nothing closed on it. Were it to open only a chip, a folded row
        // would link instead.
        const closed = firstClosed(line)
        if (closed !== undefined) this.#on.toggle(closed.node)
        else this.#on.link(first.node)
        return
      }
      default:
        return
    }
    e.preventDefault()
    this.#active = Math.min(Math.max(next, 0), this.#lines.length - 1)
    const top = this.#active * LINE_HEIGHT
    const to =
      top < this.el.scrollTop ? top : Math.max(this.el.scrollTop, this.#foot(this.#active) - this.el.clientHeight)
    // A KEY THAT SCROLLS IS THE USER TAKING CONTROL, and `Follow` must hear so before the paint below: its
    // `scroll` event comes a frame later, and a paint still following would put the view back on the redex.
    if (to !== this.el.scrollTop) {
      this.#follow.detach()
      this.el.scrollTop = to
    }
    this.#painted = ''
    this.#paint()
  }
}

function sameList(a: readonly number[], b: readonly number[]): boolean {
  return a.length === b.length && a.every((x, i) => x === b[i])
}
