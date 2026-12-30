/**
 * The llvm view as data: the module's lines as the view's listing takes them, the maps between those, the lines of the
 * module and the rxm pcs, what its values, call stack and heap say, and the view's words. Pure, as `clif-view.ts` is, so
 * a node test reads every row the view marks and every word it draws, over every example's module.
 */
import { pcColumn } from './clif-view'
import { n } from './format'
import { everyFrame, type Stops } from './history'
import type { Labels } from './label-rows'
import type { ListingToken, ListingTokenKind } from './listing-tokens'
import type { HeapView, StackView, ValueRow, ValuesView } from './machine-panels'
import { packageCopy } from './package-notice'
import { frames, heapView, wordText } from './rxm-view'
import type { LlvmListing, LlvmProgram, LlvmSetup, LlvmState, RxmWord } from './types'
import type { LlvmDisplay } from './workspace'

/** The lines of an `LlvmListing` as `ListingPanel` takes them, and the maps between its items, its lines and the pcs. */
export type LlvmRows = {
  /** `ListingPanel.setSource`'s input: each line an item, but a `define`, a label named by its line's index. */
  readonly source: { readonly listing: readonly string[]; readonly labels: Labels }
  /** The line of each item. */
  readonly lineOf: readonly number[]
  /** The item of line `line`, by which a frame names where its run stands, or `null` for a `define` or no such line. */
  ordinalOf(line: number): number | null
  /** The rxm pc of item `ordinal`: what a click on it links. `null` for a line with no pc, or no such item. */
  pcOf(ordinal: number): number | null
  /**
   * The items of the rxm pc `pc`, in listing order: what a link to it and the running focus mark. **NOT ONE UNBROKEN
   * RUN**: the writer puts each `cont` or `trap` block a guard opens after its function's `exit`.
   */
  ordinalsOfPc(pc: number): readonly number[]
}

/**
 * `ir`'s lines as `LlvmRows`. **A `define` IS A LABEL**, found by the package's `first_line` and not by reading the
 * text, because it heads a function and carries no pc, as a clif view's function row does: drawn as a heading, it is
 * no row a click links or a step marks. **EVERY OTHER LINE IS AN ITEM, ONE WITH NO PC TOO**, so the listing reads line
 * for line as LLVM prints the module.
 */
export function llvmRows(ir: LlvmListing): LlvmRows {
  const listing: string[] = []
  const labels: [string, number][] = []
  const lineOf: number[] = []
  const pcs: (number | null)[] = []
  const byLine = new Map<number, number>()
  const byPc = new Map<number, number[]>()
  const defines = new Set(ir.functions.map((f) => f.first_line))
  for (const [n, l] of ir.lines.entries()) {
    if (defines.has(n)) {
      labels.push([String(n), listing.length])
      continue
    }
    const ordinal = listing.length
    listing.push(l.text)
    lineOf.push(n)
    byLine.set(n, ordinal)
    pcs.push(l.pc)
    if (l.pc !== null) byPc.set(l.pc, [...(byPc.get(l.pc) ?? []), ordinal])
  }
  return {
    source: { listing, labels },
    lineOf,
    ordinalOf: (line) => byLine.get(line) ?? null,
    pcOf: (ordinal) => pcs[ordinal] ?? null,
    ordinalsOfPc: (pc) => byPc.get(pc) ?? [],
  }
}

/**
 * The frames an llvm view's step buttons rest on: every one where it steps through setups, else none inside a setup,
 * past its first instruction. **BUT THE FRAME A RUN ENDS ON**, wherever that is, as `Stops` asks.
 */
export const llvmStops = ({ stepSetup }: LlvmDisplay): Stops<LlvmState> =>
  stepSetup === true ? everyFrame : (frame) => !frame.in_setup || frame.next === null

/** The setup that line `line` is one of the lines of, or `null` for a line of none. */
export const setupAt = ({ setups }: LlvmProgram, line: number | null): LlvmSetup | null =>
  line === null ? null : (setups.find((s) => s.first <= line && line <= s.last) ?? null)

/**
 * The rooms a slot or a temporary can have, in `ch`, its name and its word together (`groupsRoom`): from the first step
 * a runtime check's test with a two-digit number in its name, the longest most programs draw; then the widest that two
 * columns fit in, beside the source in a window 1280 px wide with a scroll bar in the panel; then a 20-digit word's
 * under a name of up to six characters. **PAST THE LAST A ROW HAS ITS OWN LENGTH**, so a 20-digit word under a longer
 * name, such as `%boxget12`, widens the columns once more.
 */
export const GROUPS_ROOMS = ['%trip12 false', '%r10.v 1234567890', '%r10.v 18446744073709551615'].map((s) => s.length)

/** What a slot nothing has stored since its function's setup is, in words: the `·`'s legend, and the row's description. */
const UNWRITTEN = 'not written yet'

/**
 * The values panel at `s`: the temporaries in the order they were set, or in a setup the parameters, over room for
 * `lines` of them, which is `LlvmProgram.temps_room`; then the slots, how many of them the window hides, and the
 * legend, which the panel puts beside the slots' name.
 *
 * **AT THE RUN'S RESULT (`result`) THE TEMPORARY MAIN'S `ret` NAMES IS MARKED WHERE IT STANDS**, not put first as the
 * other views' result is, so that nothing moves at the end.
 */
export function llvmValues(s: LlvmState, lines: number, result: boolean): ValuesView {
  const row = (name: string, word: RxmWord | null, unwritten: boolean, returned: boolean): ValueRow => {
    const changed = s.wrote === name
    // BOTH AT ONCE IS THE SETUP'S ZERO, which counts as no write of the program's.
    const says = changed
      ? [unwritten ? `set to 0 by the setup, ${UNWRITTEN}` : 'changed by the last instruction']
      : unwritten
        ? [UNWRITTEN]
        : []
    const text = word === null ? '—' : wordText(word)
    // THE PAIR A CHECKED SUM GIVES, `{ 5, false }`, TAKES A LINE: in a column's room it would leave none for a second.
    return { name, text, changed, unwritten, result: returned, says, ...(text.startsWith('{') ? { wide: true } : {}) }
  }
  const rows = s.slots.map((v) => row(v.name, v.word, !v.written, false))
  const hidden = s.slots_len - s.slots.length
  const notes: ValuesView['notes'][number][] = []
  if (hidden > 0) notes.push({ text: `+${n(hidden)} more ${hidden === 1 ? 'slot' : 'slots'}`, legend: false })
  if (rows.some((r) => r.unwritten)) notes.push({ text: `· ${UNWRITTEN}`, legend: true })
  return {
    top: {
      label: 'temporaries',
      rows: s.temps.map((t) => row(t.name, t.word, false, result && t.name === s.returned)),
      lines,
    },
    label: 'slots',
    rows,
    notes,
  }
}

/**
 * The call stack panel at `s`, top first: each frame's function by its rxm label, and the rxm pc of the line it stands
 * at, which in a caller is the call it waits on, and none in a setup or an `exit` block. **NO SAVED WORDS**, for
 * `clifStack`'s reason.
 */
export function llvmStack(s: LlvmState, l: LlvmListing): StackView {
  const hidden = s.depth - s.frames.length
  return {
    count: frames(s.depth),
    frames: s.frames.map((line) => ({
      // THE LAST FUNCTION THAT STARTS AT OR ABOVE THE LINE, as the functions are in the text's order.
      callee: l.functions.findLast((f) => f.first_line <= line)?.label ?? '?',
      ret: pcColumn(l.lines[line]?.pc ?? null),
      saved: '',
    })),
    notes: hidden > 0 ? [`+${n(hidden)} more`] : [],
  }
}

/**
 * The heap panel at `s`, as the clif view's: each cell and box named by what holds it, and at the run's result
 * (`result`) the returned list's cells lit. **THE SLOTS BEFORE THE TEMPORARIES**, which come and go at nearly every step
 * and would otherwise move the slots' names along the line.
 */
export function llvmHeap(s: LlvmState, result: boolean): HeapView {
  const held = [...s.slots, ...s.temps]
  return heapView(
    s,
    (at, tag) => {
      const word = String(at)
      return held.flatMap((v) => (v.word?.tag === tag && v.word.word === word ? [v.name] : []))
    },
    result ? s.result : null,
  )
}

/** The view's own copy: what it says while it has no lines, and of its listing. */
export const LLVM_COPY = {
  ...packageCopy('llvm'),
  writing: 'Writing llvm…',
  trapped: {
    writing: 'llvm could not be written: the package stopped with an error.',
    running: 'The llvm run stopped: its package stopped with an error.',
  },
  /** What *step through setup* does, on or off: its tooltip in the `⋯` menu, and its description. */
  setup: "Stop at each instruction of a function's setup, its prologue block. Off, the whole setup is one step.",
  /**
   * What a step and the listing's marks are, said of the listing's disclosure while the view is on the page, whatever
   * the listing holds. **THE UNDERLINE IS THE RUNNING FOCUS**, every rxm instruction of the construct the run is in,
   * which can be several instructions' blocks, some run and some not. The filled opcode is what a sighted reader sees
   * of *runs next*, which is the cell's clipped generated content, so the copy names the fill. **IT HOLDS WITH *STEP
   * THROUGH SETUP* ON OR OFF**, being the same for every view.
   */
  steps:
    'A step runs one instruction, which is one line, or the whole setup of a function, its prologue block, unless' +
    ' step through setup is on in the ⋯ menu. What is about to run is tinted, with its opcode filled, or the label' +
    ' prologue for a whole setup; the underlined labels are those of the blocks written for the part of the source it' +
    ' belongs to.',
} as const

/** An LLVM name after its `@` or `%`, or a block's before its `:`: bare, quoted, or a number. */
const NAME = String.raw`(?:"[^"]*"|[-a-zA-Z$._][-a-zA-Z$._0-9]*|\d+)`
/** A block's label, which opens its line: `llvmTokens`' first token there, and its row's name (`llvm-pane.ts`). */
export const BLOCK_LABEL = new RegExp(`^${NAME}(?=:)`)
/**
 * One token, tried at the scan's place in this order: a comment to the line's end, spaces, an `@` or `%` name, an
 * attribute group's `#0`, a string, an integer, a word, a punctuation mark, and any other character alone.
 */
const TOKEN = new RegExp(
  String.raw`(;.*)|(\s+)|([@%]${NAME})|(#\d+)|("[^"]*")|(-?\d+)|([a-zA-Z_$.][-a-zA-Z$._0-9]*)|([=,(){}:*[\]<>!])|([\s\S])`,
  'y',
)

/**
 * `line` cut into tokens that join back into it, character for character, since the view never rewrites the module's
 * text (LLVM IR view design §1), each of the kind the rxm and asm listings colour alike: an opcode and `icmp`'s
 * predicate a `'mnemonic'`, a value a `'reg'`, a function or block a `'sym'`, an integer an `'imm'`, and a comment
 * whole. Every other word, the types among them, is `'plain'`.
 *
 * **IT READS THE ONE WRITER'S FORMS** (`ll_text.rs`), not LLVM's grammar, and **BY WHERE A WORD STANDS, NOT ITS
 * SPELLING**, since a block may be named `i1` or `i64` as the types are: an instruction is the only indented line, so
 * its first word is its opcode; a line that opens with a name and `:` is a block's label; a `%` name after `label` is a
 * block, any other a value.
 */
export function llvmTokens(line: string): readonly ListingToken[] {
  const out: ListingToken[] = []
  const push = (kind: ListingTokenKind, text: string): void => {
    const last = out.at(-1)
    if (kind === 'plain' && last?.kind === 'plain') out[out.length - 1] = { kind, text: last.text + text }
    else out.push({ kind, text })
  }
  const instruction = line.startsWith(' ')
  let at = 0
  const label = BLOCK_LABEL.exec(line)
  if (label !== null) {
    push('sym', label[0])
    at = label[0].length
  }
  /** The last token that is not spaces, which decides a `%` name's kind and `icmp`'s predicate. */
  let before = ''
  let opcode = false
  while (at < line.length) {
    TOKEN.lastIndex = at
    // TOKEN'S LAST ALTERNATIVE TAKES ANY CHARACTER, so the scan matches wherever the line has one left.
    const m = TOKEN.exec(line) as RegExpExecArray
    const text = m[0]
    at += text.length
    if (m[1] !== undefined) push('comment', text)
    else if (m[2] !== undefined) {
      push('plain', text)
      continue
    } else if (m[3] !== undefined) push(text.startsWith('@') || before === 'label' ? 'sym' : 'reg', text)
    else if (m[6] !== undefined) push('imm', text)
    else if (m[7] !== undefined) {
      const first = instruction && !opcode
      push(first || before === 'icmp' ? 'mnemonic' : 'plain', text)
      if (first) opcode = true
    } else if (m[8] !== undefined) push('punct', text)
    else push('plain', text)
    before = text
  }
  return out
}
