import { n } from './format'
import type { Labels } from './label-rows'
import type { ListingToken, ListingTokenKind } from './listing-tokens'
import type { HeapView, StackView, ValuesView } from './machine-panels'
import type { ClifCompiled, ClifLoad } from './protocol'
import { frames, heapView, resultFirst, wordText } from './rxm-view'
import type { ClifAt, ClifListing, ClifRow, ClifRowKind, ClifState } from './types'
import type { ClifDisplay } from './workspace'

/**
 * The CLIF view as data: its listing's rows, what its values, call stack and heap panels say, and what its listing
 * area says while it has no listing. Pure, as `rxm-view.ts` is for the rxm view, so a node test reads every word the
 * view draws.
 */

/** A CLIF listing as the view's listing panel takes it, and the maps between its rows and the run's instructions. */
export type ClifRows = {
  /** `ListingPanel.setSource`'s input: each Inst row's text, and every other row as a label named by its row index. */
  readonly source: { readonly listing: readonly string[]; readonly labels: Labels }
  /** The listing row of each instruction ordinal. */
  readonly rowOf: readonly number[]
  /** The ordinal of the instruction `at`, or `null` for one the listing does not show. */
  ordinalOf(at: ClifAt): number | null
  /** The ordinals of the instructions lowered from the rxm pc `pc`, in listing order. */
  ordinalsOfPc(pc: number): readonly number[]
}

/**
 * `l`'s rows, built once per listing: the Inst rows are the panel's instructions, by ordinal, and every other row
 * (a function's header and close, a declaration, a block header, an alias, a blank) a label.
 *
 * **A LABEL STANDS BEFORE THE INST ROW AFTER IT**, so `placeLabels` draws every row where Cranelift prints it; the rows
 * after a listing's last Inst row stand at the count, which `placeLabels` draws after it.
 *
 * **AN INSTRUCTION IS ITS FUNCTION AND ITS `inst` TOGETHER**: every function numbers its instructions from 0.
 */
export function clifRows(l: ClifListing): ClifRows {
  const listing: string[] = []
  const labels: [string, number][] = []
  const rowOf: number[] = []
  const ordinals = new Map<string, number>()
  const byPc = new Map<number, number[]>()
  for (const [row, r] of l.rows.entries()) {
    if (!hasPcColumn(r)) {
      labels.push([String(row), listing.length])
      continue
    }
    const ordinal = listing.length
    listing.push(r.text)
    rowOf.push(row)
    ordinals.set(atKey(r.at), ordinal)
    if (r.pc !== null) byPc.set(r.pc, [...(byPc.get(r.pc) ?? []), ordinal])
  }
  return {
    source: { listing, labels },
    rowOf,
    ordinalOf: (at) => ordinals.get(atKey(at)) ?? null,
    ordinalsOfPc: (pc) => byPc.get(pc) ?? [],
  }
}

function atKey(at: ClifAt): string {
  return `${at.function}:${at.inst}`
}

/** A row's rxm pc as the listing's column shows it, `pc13`; `''` for a row with no srcloc. */
export function pcColumn(pc: number | null): string {
  return pc === null ? '' : `pc${pc}`
}

/**
 * The columns `l`'s widest pc label takes, `0` where no row has one: the room the call stack keeps for a frame's pc
 * (`clif-pane.ts`'s `--ret-room`), and the compact layout's gutter where it is wider than `PC_COLUMNS`.
 */
export function widestPc(l: ClifListing): number {
  let widest = 0
  for (const r of l.rows) widest = Math.max(widest, pcColumn(r.pc).length)
  return widest
}

/** Whether the view draws `r` with a pc column: an Inst row, which the panel takes as an instruction. */
function hasPcColumn(r: ClifRow): r is ClifRow & { readonly at: ClifAt } {
  return r.kind === 'Inst' && r.at !== null
}

/**
 * The columns an Inst row's pc column takes at least, `.rxm-pc`'s `min-width` in `style.css`, and the least the rxm
 * view's takes (`rxm-pane.ts`'s `--rxm-pc`); a longer label widens it. **IN EXACT, AN INST ROW'S INDENT COUNTS THE PC
 * COLUMN'S WIDTH**, as Cranelift's counts the srcloc it prints there and pads to the indent, so its text starts in the
 * column Cranelift's does whatever the label's width, four to the right of its block's header.
 */
export const PC_COLUMNS = 5

/** The columns `r`'s pc column takes: `PC_COLUMNS`, or its label's where that is wider. */
function pcWidth(r: ClifRow): number {
  return Math.max(PC_COLUMNS, pcColumn(r.pc).length)
}

/** The columns Cranelift indents a function's instructions by when the function has no source locations. */
const BARE_INSTRUCTION_INDENT = 4

/**
 * The rows Cranelift places by their function's instruction indent: a block header 4 columns left of it, an
 * instruction and an alias at it. The function line, the preamble and the brace have columns of their own, which do
 * not move with it, and a blank line has none.
 */
const AT_INSTRUCTION_INDENT: ReadonlySet<ClifRowKind> = new Set(['Block', 'Inst', 'Alias'])

/**
 * How a CLIF view lays out its listing (`ClifDisplay`): `exact`, each row at the columns Cranelift prints it at, or
 * `compact`, each function as Cranelift prints one with no source locations, right of a gutter that holds the pc
 * column.
 */
export type ClifLayout = ClifDisplay['layout']

/**
 * The spaces before each of `l`'s rows' text in `layout`, after the pc column on a row that has one. **A ROW'S TEXT
 * IS THE SAME IN BOTH**, and so is its index, so a layout changes nothing a link, a mark or a step names.
 *
 * **EXACT**: each row's `indent`, less the pc column's width on a row that has one.
 *
 * **COMPACT**: Cranelift indents a function's instructions 4 columns when the function has no source locations, and
 * further when it has them, to leave room for the srcloc the pc column stands in for. So each row placed by the
 * instruction indent moves left by its function's own instruction indent, which every Inst row of it is printed at,
 * less 4. The gutter every row then moves right by is the pc column, as wide as the listing's widest label, and the
 * one column Cranelift leaves after a srcloc, so no label meets the text after it.
 */
export function clifLeads(l: ClifListing, layout: ClifLayout): number[] {
  if (layout === 'exact') return l.rows.map((r) => (hasPcColumn(r) ? Math.max(0, r.indent - pcWidth(r)) : r.indent))
  const gutter = Math.max(PC_COLUMNS, widestPc(l)) + 1
  const left = new Array<number>(l.rows.length).fill(0)
  for (const [k, f] of l.functions.entries()) {
    const end = l.functions[k + 1]?.first_row ?? l.rows.length
    const inst = l.rows.slice(f.first_row, end).find((r) => r.kind === 'Inst')?.indent ?? BARE_INSTRUCTION_INDENT
    left.fill(inst - BARE_INSTRUCTION_INDENT, f.first_row, end)
  }
  return l.rows.map((r, i) => {
    // A BLANK LINE HAS NO LEAD: it has no text to place, and a selection copies no spaces where Cranelift prints none.
    if (r.kind === 'Blank') return 0
    const column = gutter + (AT_INSTRUCTION_INDENT.has(r.kind) ? r.indent - (left[i] ?? 0) : r.indent)
    return hasPcColumn(r) ? column - pcWidth(r) : column
  })
}

/** The results an Inst row's text opens with, `v8, v9 = `, before its opcode. */
const RESULTS = /^v\d+(?:, v\d+)* = /
/** A value, which Cranelift's writer names `v` and its number. */
const VALUE = /^v\d+$/
/** A block, a function reference or a signature, each named by its prefix and its number. */
const ENTITY = /^(?:block|fn|sig)\d+$/
/**
 * One token, tried at the scan's place in this order: a comment to the line's end, spaces, `->`, a function's name
 * (`u0:11`) whole, an integer in decimal or in Cranelift's hex (`0x0001_86a0`), a word with any type suffix
 * (`iconst.i64`), a punctuation mark, and any other character alone.
 */
const CLIF_TOKEN =
  /(;.*)|(\s+)|(->)|(u\d+:\d+)|(-?(?:0x[0-9a-f_]+|\d+))|([a-zA-Z_][a-zA-Z0-9_.]*)|([=,(){}:])|([\s\S])/y

/**
 * The text of a row of `kind` cut into tokens that join back into it, character for character, since the view never
 * rewrites a row (CLIF view design §4, *Listing*), each of the kind the other listings colour alike: an Inst row's
 * opcode, its type suffix with it, and `icmp`'s condition a `'mnemonic'`, a value a `'reg'`, a block, function,
 * function reference or signature a `'sym'`, an integer an `'imm'`, and a comment whole. Every other word, the types
 * among them, is `'plain'`.
 *
 * **THE OPCODE IS FOUND BY WHERE IT STANDS**: an Inst row's first word after its results, and on no other kind of row,
 * whose text has no indent to tell an instruction by. Every other name is told by its spelling, as the writer spells
 * each kind of entity with a prefix of its own.
 */
export function clifTokens(text: string, kind: ClifRowKind): readonly ListingToken[] {
  const out: ListingToken[] = []
  const push = (k: ListingTokenKind, t: string): void => {
    const last = out.at(-1)
    if (k === 'plain' && last?.kind === 'plain') out[out.length - 1] = { kind: k, text: last.text + t }
    else out.push({ kind: k, text: t })
  }
  const opcodeAt = kind === 'Inst' ? (RESULTS.exec(text)?.[0].length ?? 0) : -1
  /** Whether the token before, spaces aside, was `icmp`'s opcode, so that this one is its condition. */
  let condition = false
  let at = 0
  while (at < text.length) {
    CLIF_TOKEN.lastIndex = at
    // CLIF_TOKEN'S LAST ALTERNATIVE TAKES ANY CHARACTER, so the scan matches wherever the text has one left.
    const m = CLIF_TOKEN.exec(text) as RegExpExecArray
    const t = m[0]
    const start = at
    at += t.length
    if (m[2] !== undefined) {
      push('plain', t)
      continue
    }
    const after = condition
    condition = false
    if (m[1] !== undefined) push('comment', t)
    else if (m[3] !== undefined || m[7] !== undefined) push('punct', t)
    else if (m[4] !== undefined) push('sym', t)
    else if (m[5] !== undefined) push('imm', t)
    else if (m[6] === undefined) push('plain', t)
    else if (start === opcodeAt) {
      push('mnemonic', t)
      condition = t.split('.')[0] === 'icmp'
    } else if (after) push('mnemonic', t)
    else push(VALUE.test(t) ? 'reg' : ENTITY.test(t) ? 'sym' : 'plain', t)
  }
  return out
}

/**
 * The values panel at `s`: each value the running frame has set, with the rxm registers it stands for, then how many
 * the window hides.
 *
 * **NONE IS UNWRITTEN**: the state lists only the values the running frame has set.
 *
 * At the run's result (`result`) the row of `s.returned` is marked and put first. **FOUND BY ITS NUMBER, NEVER BY AN
 * `rr` LABEL**: a listing can leave several values standing for `rr`, and only one is returned.
 */
export function clifValues(s: ClifState, result: boolean): ValuesView {
  const hidden = s.values_len - s.values.length
  return {
    rows: resultFirst(
      s.values.map((v) => ({
        name: `v${v.value}`,
        text: wordText(v.word),
        regs: v.regs,
        changed: false,
        unwritten: false,
        result: result && v.value === s.returned,
        says: [],
      })),
    ),
    notes: hidden > 0 ? [{ text: `+${n(hidden)} more ${hidden === 1 ? 'value' : 'values'}`, legend: false }] : [],
  }
}

/**
 * The call stack panel at `s`, top first: each frame's function by its name and the rxm label it was built from, and
 * the rxm pc of the instruction it stands at, which in a caller is the call it waits on.
 *
 * **NO SAVED WORDS**: each CLIF frame holds values of its own rather than registers a call saves, so a frame carries
 * only its instruction.
 */
export function clifStack(s: ClifState, l: ClifListing): StackView {
  const hidden = s.depth - s.frames.length
  return {
    count: frames(s.depth),
    frames: s.frames.map((at) => {
      const f = l.functions[at.function]
      return {
        callee: f === undefined ? '?' : `${f.name} ${f.label}`,
        ret: pcColumn(rowAt(l, at)?.pc ?? null),
        saved: '',
      }
    }),
    notes: hidden > 0 ? [`+${n(hidden)} more`] : [],
  }
}

/** The Inst row of `at`, sought among its own function's rows, which run from its `first_row` to the next one's. */
function rowAt(l: ClifListing, at: ClifAt): ClifRow | undefined {
  const start = l.functions[at.function]?.first_row
  if (start === undefined) return undefined
  const end = l.functions[at.function + 1]?.first_row ?? l.rows.length
  for (let row = start; row < end; row += 1) if (l.rows[row]?.at?.inst === at.inst) return l.rows[row]
  return undefined
}

/**
 * The heap panel at `s`, as the rxm view's: each cell and box named by the values whose word is it, a list word for a
 * cell and a box handle for a box, and at the run's result (`result`) the returned list's cells lit. A value past the
 * frame's window is not here to name.
 */
export function clifHeap(s: ClifState, result: boolean): HeapView {
  return heapView(
    s,
    (at, tag) => {
      const word = String(at)
      return s.values.flatMap((v) => (v.word.tag === tag && v.word.word === word ? [`v${v.value}`] : []))
    },
    result ? s.result : null,
  )
}

/** The CLIF view's own copy: what its listing area says while it has no listing. */
export const CLIF_COPY = {
  loading: 'Loading clif…',
  failed: 'clif could not be loaded.',
  retry: 'Retry',
  /**
   * The Retry's name and tooltip. **NAMED FOR WHAT IT LOADS**, so a reader's list of buttons tells it from another
   * view's Retry on the page; **STARTING WITH THE WORD IT SHOWS**, so a spoken "click Retry" still finds it.
   */
  retryName: 'Retry loading clif',
  declined: (why: string): string => `No clif for this program: ${why}`,
} as const

export type ClifNotice =
  | { readonly kind: 'loading' }
  | { readonly kind: 'failed' }
  | { readonly kind: 'declined'; readonly text: string }

/**
 * What the listing area says instead of the listing, or `null` when it shows the listing.
 *
 * **THE PROGRAM'S ANSWER COMES FIRST**: a listing or a reason already received is what the view shows, so the load's
 * state speaks only while the view has neither. **NOR WHILE THE LEG CANNOT RUN**: `reason`, the leg's, is `''` while
 * nothing stops it, and otherwise says why no listing is coming, as the view's step bar does, every view's way.
 */
export function clifNotice(load: ClifLoad, program: ClifCompiled | null, reason: string): ClifNotice | null {
  if (program !== null && 'listing' in program) return null
  if (program !== null) return { kind: 'declined', text: program.error }
  if (reason !== '') return null
  return load === 'failed' ? { kind: 'failed' } : { kind: 'loading' }
}
