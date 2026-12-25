/**
 * The `asm` view's emitted machine-code listing as data: its rows as the view's listing panel takes them and what each
 * instruction row and function header says. Pure, as `clif-view.ts` is, so a node test reads every row the panel
 * draws.
 */
import { pcColumn } from './clif-view'
import type { Labels } from './label-rows'
import type { McListing, McRow, McTarget } from './types'

/** An x86-64 syntax: the one Cranelift prints, or Intel's. */
export type McSyntax = 'att' | 'intel'

/** Token categories used to colour machine-code instruction operands with `--tok-*` palette variables. */
export type AsmTokenKind = 'reg' | 'imm' | 'punct' | 'sym' | 'plain'

/** One lossless slice of an instruction's operands string. */
export type AsmToken = {
  readonly kind: AsmTokenKind
  readonly text: string
}

/** Dynamic column widths in `ch` units for an `McListing`. */
export type McMetrics = {
  readonly offsetCh: number
  readonly pcCh: number
  readonly bytesCh: number
  readonly mnemonicCh: number
  readonly instrCh: number
}

const MIN_OFFSET_CH = 6
const MIN_PC_CH = 5
const MIN_MNEMONIC_CH = 8
const MAX_INSTR_CH = 36

const ATT_REG = /^%[a-zA-Z0-9]+/
const INTEL_REG =
  /^(?:[er]?(?:[abcd]x|[sd]i|[bs]p|ip)|[abcd][hl]|(?:si|di|bp|sp)l|r(?:[89]|1[0-5])[dwb]?|[xyz]mm(?:[12]?[0-9]|3[01])|st[0-7]|[cdefgs]s)$/i
const ARM64_REG = /^(?:[xw](?:[12]?[0-9]|30)|sp|wsp|[xw]zr|lr|fp|[vqdsbh](?:[12]?[0-9]|3[01]))$/i
const INTEL_KEYWORD = new Set([
  'dup',
  'byte',
  'word',
  'dword',
  'qword',
  'oword',
  'xmmword',
  'ymmword',
  'zmmword',
  'tbyte',
  'fword',
  'ptr',
  'short',
  'near',
  'far',
  'offset',
  'rel',
])
const ARM64_KEYWORD = new Set([
  'eq',
  'ne',
  'cs',
  'hs',
  'cc',
  'lo',
  'mi',
  'pl',
  'vs',
  'vc',
  'hi',
  'ls',
  'ge',
  'lt',
  'gt',
  'le',
  'al',
  'nv',
  'lsl',
  'lsr',
  'asr',
  'ror',
  'uxtb',
  'uxth',
  'uxtw',
  'uxtx',
  'sxtb',
  'sxth',
  'sxtw',
  'sxtx',
  'msl',
])
const SYM_OR_IDENT = /^(?:\$[A-Za-z_]|[A-Za-z_])[A-Za-z0-9_.$]*/
const UNARY_MINUS_IMM = /^-(?:0x[0-9a-fA-F]+|[0-9]+)/
const HEX_OR_DEC = /^(?:0x[0-9a-fA-F]+|[0-9]+)/
const PUNCT_CHAR = /^[,()[\]+\-*!$#:]/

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
  readonly mnemonic: string
  readonly operands: string
  readonly callee: string
}

function rowText(r: McRow, syntax: McSyntax): string {
  return syntax === 'intel' && r.intel !== null ? r.intel : r.text
}

/** Split an instruction or directive line into its leading mnemonic and trailing operands. */
export function splitAsm(text: string): { readonly mnemonic: string; readonly operands: string } {
  const trimmed = text.trim()
  if (trimmed === '') return { mnemonic: '', operands: '' }
  const space = trimmed.search(/\s/)
  if (space < 0) return { mnemonic: trimmed, operands: '' }
  return { mnemonic: trimmed.slice(0, space), operands: trimmed.slice(space).trimStart() }
}

function classifyWord(word: string, target: McTarget, syntax: McSyntax): AsmTokenKind {
  if (target === 'arm64') {
    if (ARM64_REG.test(word)) return 'reg'
    return ARM64_KEYWORD.has(word.toLowerCase()) ? 'plain' : 'sym'
  }
  if (syntax === 'intel') {
    if (INTEL_REG.test(word)) return 'reg'
    return INTEL_KEYWORD.has(word.toLowerCase()) ? 'plain' : 'sym'
  }
  return 'sym'
}

function nextToken(rest: string, prevNonSpace: string, target: McTarget, syntax: McSyntax): AsmToken {
  if (target === 'x86-64' && syntax === 'att') {
    const reg = ATT_REG.exec(rest)
    if (reg !== null) return { kind: 'reg', text: reg[0] }
  }
  const sym = SYM_OR_IDENT.exec(rest)
  if (sym !== null) return { kind: classifyWord(sym[0], target, syntax), text: sym[0] }
  // Treat `-0x...` as a negative immediate only after delimiters/start, leaving `[rsp-0x8]` as `-` punct.
  if (!/[A-Za-z0-9_)\]]/.test(prevNonSpace)) {
    const neg = UNARY_MINUS_IMM.exec(rest)
    if (neg !== null) return { kind: 'imm', text: neg[0] }
  }
  const imm = HEX_OR_DEC.exec(rest)
  if (imm !== null) return { kind: 'imm', text: imm[0] }
  const punct = PUNCT_CHAR.exec(rest)
  if (punct !== null) return { kind: 'punct', text: punct[0] }
  const space = /^\s+/.exec(rest)
  return { kind: 'plain', text: space !== null ? space[0] : rest.slice(0, 1) }
}

/** Losslessly split `operands` into syntax-highlighting tokens for `target` and `syntax`. */
export function asmTokens(operands: string, target: McTarget, syntax: McSyntax): readonly AsmToken[] {
  const tokens: AsmToken[] = []
  let prevNonSpace = ''
  let i = 0
  while (i < operands.length) {
    const tok = nextToken(operands.slice(i), prevNonSpace, target, syntax)
    const last = tokens.at(-1)
    if (tok.kind === 'plain' && last?.kind === 'plain') {
      tokens[tokens.length - 1] = { kind: 'plain', text: last.text + tok.text }
    } else {
      tokens.push(tok)
    }
    const nonSpace = tok.text.trimEnd()
    if (nonSpace !== '') prevNonSpace = nonSpace.slice(-1)
    i += tok.text.length
  }
  return tokens
}

/** Measure column widths in `ch` units for `listing` in `syntax`, with a trailing gap on offsets, pcs and mnemonics. */
export function mcListingMetrics(listing: McListing, syntax: McSyntax): McMetrics {
  let widestOffset = 0
  let widestPc = 0
  let widestBytes = 0
  let widestMnemonic = 0
  let widestOperands = 0
  for (const r of listing.rows) {
    if (r.kind !== 'Inst') continue
    widestOffset = Math.max(widestOffset, mcOffset(r.offset).length)
    widestPc = Math.max(widestPc, pcColumn(r.pc).length)
    widestBytes = Math.max(widestBytes, r.bytes.length / 2)
    const { mnemonic, operands } = splitAsm(rowText(r, syntax))
    widestMnemonic = Math.max(widestMnemonic, mnemonic.length)
    widestOperands = Math.max(widestOperands, operands.length)
  }
  const pcCh = Math.max(MIN_PC_CH, widestPc + 1)
  const bytesCh = widestBytes === 0 ? 0 : 3 * widestBytes - 1
  const mnemonicCh = Math.max(MIN_MNEMONIC_CH, widestMnemonic + 1)
  const widestInstr = mnemonicCh + (widestOperands === 0 ? 0 : 1 + widestOperands)
  return {
    offsetCh: Math.max(MIN_OFFSET_CH, widestOffset + 1),
    pcCh,
    bytesCh,
    mnemonicCh,
    instrCh: Math.min(MAX_INSTR_CH, widestInstr),
  }
}

/**
 * What an Inst row says in `syntax`: its offset, its pc as the clif listing's column shows it, its bytes in pairs when
 * `bytes` is on, its instruction, and after `; `, an assembler's comment, the function a relocation in it is filled in
 * with. **AN ARM64 ROW HAS ONE SYNTAX**, so `intel` reads its one text.
 */
export function mcLine(r: McRow, syntax: McSyntax, bytes: boolean): McLine {
  const text = rowText(r, syntax)
  const { mnemonic, operands } = splitAsm(text)
  return {
    offset: mcOffset(r.offset),
    pc: pcColumn(r.pc),
    bytes: bytes ? (r.bytes.match(/../g) ?? []).join(' ') : '',
    text,
    mnemonic,
    operands,
    callee: r.callee === null ? '' : `; ${r.callee}`,
  }
}

/** A function's header row: its name and label as the call stack gives them, and its size. */
export function mcFunctionLine(code: McListing, function_: number): string {
  const f = code.functions[function_]
  return f === undefined ? '' : `${f.name} ${f.label}  ${f.size} ${f.size === 1 ? 'byte' : 'bytes'}`
}
