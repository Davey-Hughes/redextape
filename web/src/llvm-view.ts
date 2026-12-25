/**
 * The LLVM view as data (LLVM IR view design §5): the module's lines as the view's listing takes them, the lines of an
 * rxm pc and the block following keeps in view, and what the view says while it has no lines. Pure, as `clif-view.ts`
 * is, so a node test reads every row the view marks and every word it draws, over every example's module.
 */
import type { Labels } from './label-rows'
import type { ListingToken, ListingTokenKind } from './listing-tokens'
import type { ClifLoad } from './protocol'
import type { LlvmListing } from './types'

/**
 * The module's lines, or why there are none: the writer's refusal in its own words, or a package that trapped on the
 * program, which says nothing of the program.
 */
export type LlvmAnswer = { readonly ir: LlvmListing } | { readonly declined: string } | { readonly trapped: string }

/**
 * A module of an earlier generation, kept on the view until its session's last compiled generation answers (LLVM IR
 * view design §4, *Across a recompile*), as the clif and asm views keep their listings.
 */
export type LlvmHeld = { readonly held: LlvmListing }

/** What an llvm view is given: its session's answer, a module held across a recompile, or `null` for neither. */
export type LlvmShown = LlvmAnswer | LlvmHeld | null

/** The first and last item of the block following keeps in view. */
export type LlvmFollow = { readonly first: number; readonly last: number }

/** The lines of an `LlvmListing` as `ListingPanel` takes them, and the maps between its items and the rxm pcs. */
export type LlvmRows = {
  /** `ListingPanel.setSource`'s input: each line an item, but a `define`, a label named by its line's index. */
  readonly source: { readonly listing: readonly string[]; readonly labels: Labels }
  /** The line of each item. */
  readonly lineOf: readonly number[]
  /** The rxm pc of item `ordinal`: what a click on it links. `null` for a line with no pc, or no such item. */
  pcOf(ordinal: number): number | null
  /** The items of the rxm pc `pc`, in listing order: what the run's instruction and a link to it mark. */
  ordinalsOfPc(pc: number): readonly number[]
  /**
   * The block following keeps in view while `pc` is about to run or once the run has ended on it, or `null` for a pc
   * with no line: **THE PC'S FIRST UNBROKEN RUN OF ITEMS, ITS `i<pc>` BLOCK, NOT ALL OF THEM.** The writer puts each
   * `cont` or `trap` block a guard opens after its function's `exit`, so a block from a pc's first item to its last
   * could take the whole function in; its `cont` and `trap` items are marked all the same.
   */
  followOf(pc: number): LlvmFollow | null
}

/**
 * `ir`'s lines as `LlvmRows`. **A `define` IS A LABEL**, found by the package's `first_line` and not by reading the
 * text, because it heads a function and carries no pc, as a clif view's function row does: drawn as a heading, it is
 * no row a click links or a step marks. **EVERY OTHER LINE IS AN ITEM, ONE WITH NO PC TOO**, so the listing reads line
 * for line as LLVM prints the module, and a line no instruction wrote is one nothing marks.
 */
export function llvmRows(ir: LlvmListing): LlvmRows {
  const listing: string[] = []
  const labels: [string, number][] = []
  const lineOf: number[] = []
  const pcs: (number | null)[] = []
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
    pcs.push(l.pc)
    if (l.pc !== null) byPc.set(l.pc, [...(byPc.get(l.pc) ?? []), ordinal])
  }
  return {
    source: { listing, labels },
    lineOf,
    pcOf: (ordinal) => pcs[ordinal] ?? null,
    ordinalsOfPc: (pc) => byPc.get(pc) ?? [],
    followOf: (pc) => {
      const ordinals = byPc.get(pc)
      const first = ordinals?.[0]
      if (ordinals === undefined || first === undefined) return null
      let last = first
      while (ordinals[last - first + 1] === last + 1) last += 1
      return { first, last }
    },
  }
}

/**
 * `rows` held across a recompile: the same items, **NONE OF THEM ANY PC'S**. From the `compiled` on, the rxm leg's
 * frames, a pin and the running focus are the new program's, whose pcs name other lines of another module, so
 * `llvmMarks` marks and follows nothing on these, a pin or the focus marks no item, and a press on one clears the pin
 * as a press on a line of no pc does.
 */
export function llvmHeldRows(rows: LlvmRows): LlvmRows {
  return { source: rows.source, lineOf: rows.lineOf, pcOf: () => null, ordinalsOfPc: () => [], followOf: () => null }
}

/**
 * What the listing draws at a frame: `next`, the item that reads *runs next*, `follow` to `last`, the block kept in
 * view, and `current`, the items marked current.
 */
export type LlvmMarks = {
  readonly next: number | null
  readonly follow: number | null
  readonly last: number | null
  readonly current: readonly number[]
}

/**
 * The marks at a frame whose instruction about to run is `next` and whose last is `pc` (`RxmState`'s). Mid-run,
 * `next`'s `i<pc>` item reads *runs next*, every item of its pc is current, its `cont` and `trap` items too, and its
 * `i<pc>` block
 * is kept in view. **ONCE THE RUN HAS ENDED `next` IS `null`**: nothing is marked, and `pc`'s block, where it stopped,
 * is kept in view, as the rxm listing follows `pc` unmarked. A pc with no line follows nothing.
 */
export function llvmMarks(rows: LlvmRows, next: number | null, pc: number): LlvmMarks {
  const block = rows.followOf(next ?? pc)
  const follow = block?.first ?? null
  return {
    next: next === null ? null : follow,
    follow,
    last: block?.last ?? null,
    current: next === null ? [] : rows.ordinalsOfPc(next),
  }
}

/** The view's own copy: what it says while it has no lines. */
export const LLVM_COPY = {
  loading: 'Loading llvm…',
  writing: 'Writing llvm…',
  failed: 'llvm could not be loaded.',
  retry: 'Retry',
  /**
   * The Retry's name and tooltip. **NAMED FOR WHAT IT LOADS**, so a reader's list of buttons tells it from another
   * view's Retry on the page; **STARTING WITH THE WORD IT SHOWS**, so a spoken "click Retry" still finds it.
   */
  retryName: 'Retry loading llvm',
  declined: (why: string): string => `No llvm for this program: ${why}`,
  trapped: 'llvm could not be written: the package stopped with an error.',
  /**
   * What a step and the listing's marks are, said of the listing's disclosure while the view is on the page, whatever
   * the listing holds. **A STEP IS ONE RXM INSTRUCTION, NOT ONE LINE**: the view draws the rxm leg's frames, and an
   * instruction is its `i<pc>` block and every `cont` or `trap` block its guards open (`llvmRows`). **THE
   * UNDERLINE IS THE RUNNING FOCUS**, every other rxm instruction of the construct the run is in, which can be several
   * instructions' blocks, some run and some not; the tint is on the rows `llvmMarks` marks current. The next row's
   * filled label is what a sighted reader sees of *runs next*, which is the cell's clipped generated content, so the
   * copy names the fill. The help page says the same at length.
   */
  steps:
    'A step runs one rxm instruction, not one line: its block, such as i10:, and any cont or trap block. The' +
    ' instruction about to run has its label filled and its lines tinted; the underlined labels are those of the other' +
    ' rxm instructions written for the same part of the source.',
} as const

export type LlvmNotice =
  | { readonly kind: 'loading' }
  | { readonly kind: 'writing' }
  | { readonly kind: 'failed' }
  | { readonly kind: 'declined'; readonly text: string }
  | { readonly kind: 'trapped' }

/**
 * What the view says instead of its lines, or `null` when it shows them or says nothing.
 *
 * **THE ANSWER COMES FIRST**, as the clif view's listing does: lines or a refusal already received are what the view
 * shows. **NONE OVER A HELD MODULE**, whose view puts its own words in its header: a notice above the lines would
 * push them down at every compile and back up at every answer. **NOTHING WHILE THE RXM LEG CANNOT RUN**: `reason`, the
 * leg's, is `''` while nothing stops it, and otherwise says why no module is coming, as the view's step bar does,
 * every view's way. Until an answer comes, a failed load says so, a package not yet in says it loads, and one in says
 * the module is being written.
 */
export function llvmNotice(load: ClifLoad, answer: LlvmShown, reason: string): LlvmNotice | null {
  if (answer !== null) {
    if ('ir' in answer || 'held' in answer) return null
    return 'declined' in answer ? { kind: 'declined', text: answer.declined } : { kind: 'trapped' }
  }
  if (reason !== '') return null
  if (load === 'failed') return { kind: 'failed' }
  return load === 'ready' ? { kind: 'writing' } : { kind: 'loading' }
}

/** An LLVM name after its `@` or `%`, or a block's before its `:`: bare, quoted, or a number. */
const NAME = String.raw`(?:"[^"]*"|[-a-zA-Z$._][-a-zA-Z$._0-9]*|\d+)`
/** A block's label, which opens its line: `llvmTokens`' first token there, and the name `llvm-pane.ts` marks. */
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
