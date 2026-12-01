/**
 * The `asm` view's emitted machine-code listing as data: its rows as the view's listing panel takes them and what each
 * instruction row and function header says. Pure, as `clif-view.ts` is, so a node test reads every row the panel
 * draws.
 */
import { pcColumn } from './clif-view'
import type { Labels } from './label-rows'
import type { McListing, McRow } from './types'

/** An x86-64 syntax: the one Cranelift prints, or Intel's. */
export type McSyntax = 'att' | 'intel'

/** The rows of an `McListing` as `ListingPanel` takes them, and the maps between its rows and the rxm pcs. */
export type McRows = {
  /** `ListingPanel.setSource`'s input: each Inst row an instruction, every other row a label named by its index. */
  readonly source: { readonly listing: readonly string[]; readonly labels: Labels }
  /** The listing row of each instruction ordinal. */
  readonly rowOf: readonly number[]
  /** The ordinals of the machine instructions of the rxm pc `pc`, in listing order. */
  ordinalsOfPc(pc: number): readonly number[]
}

/**
 * `code`'s rows: the Inst rows are the panel's instructions by ordinal, and a function's header and the blank before it
 * are labels, which stand before the Inst row after them, as `clifRows`' do.
 */
export function mcRows(code: McListing): McRows {
  const listing: string[] = []
  const labels: [string, number][] = []
  const rowOf: number[] = []
  const byPc = new Map<number, number[]>()
  for (const [row, r] of code.rows.entries()) {
    if (r.kind !== 'Inst') {
      labels.push([String(row), listing.length])
      continue
    }
    const ordinal = listing.length
    listing.push(r.text)
    rowOf.push(row)
    if (r.pc !== null) byPc.set(r.pc, [...(byPc.get(r.pc) ?? []), ordinal])
  }
  return { source: { listing, labels }, rowOf, ordinalsOfPc: (pc) => byPc.get(pc) ?? [] }
}

/** An instruction's offset in its function, four hex digits as the snapshots' offsets read. */
export function mcOffset(offset: number): string {
  return offset.toString(16).padStart(4, '0')
}

/** The parts of an Inst row, in the order the panel lays them out; `bytes` is `''` unless they are shown. */
export type McLine = {
  readonly offset: string
  readonly pc: string
  readonly bytes: string
  readonly text: string
  readonly callee: string
}

/**
 * What an Inst row says in `syntax`: its offset, its pc as the clif listing's column shows it, its bytes in pairs when
 * `bytes` is on, its instruction, and after `; `, an assembler's comment, the function a relocation in it is filled in
 * with. **AN ARM64 ROW HAS ONE SYNTAX**, so `intel` reads its one text.
 */
export function mcLine(r: McRow, syntax: McSyntax, bytes: boolean): McLine {
  return {
    offset: mcOffset(r.offset),
    pc: pcColumn(r.pc),
    bytes: bytes ? (r.bytes.match(/../g) ?? []).join(' ') : '',
    text: syntax === 'intel' && r.intel !== null ? r.intel : r.text,
    callee: r.callee === null ? '' : `; ${r.callee}`,
  }
}

/** A function's header row: its name and label as the call stack gives them, and its size. */
export function mcFunctionLine(code: McListing, function_: number): string {
  const f = code.functions[function_]
  return f === undefined ? '' : `${f.name} ${f.label}  ${f.size} ${f.size === 1 ? 'byte' : 'bytes'}`
}
