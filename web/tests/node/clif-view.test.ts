import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it } from 'vitest'
import { compile, initSync as initPkg, type Session } from '../../../pkg/redextape_wasm.js'
import { ClifSession, initSync as initClif } from '../../../pkg-clif/redextape_clif_wasm.js'
import {
  CLIF_COPY,
  clifHeap,
  clifLeads,
  clifNotice,
  clifRows,
  clifStack,
  clifTokens,
  clifValues,
  PC_COLUMNS,
  pcColumn,
  widestPc,
} from '../../src/clif-view'
import { EXAMPLES } from '../../src/examples'
import { CLIF_WINDOW } from '../../src/protocol'
import { frames } from '../../src/rxm-view'
import type { ClifListing, ClifRow, ClifRowKind, ClifState } from '../../src/types'
import { FACT_95 } from './clif-frames'

const ROOT = new URL('../../../', import.meta.url)
const read = (path: string): Buffer => readFileSync(fileURLToPath(new URL(path, ROOT)))
const FACT = read('web/src/examples/fact.rxt').toString('utf8')
/** A program whose listing has rows of pc 1,000 and more, whose pc column is wider than `PC_COLUMNS`. */
const LONG = `let mut a = 0; ${Array.from({ length: 400 }, (_, i) => `a = a + ${(i % 7) + 1}; `).join('')}a`
/** A program whose frame holds list cells and a box at once. */
const CELLS_AND_BOX = 'let xs = cons(1, cons(2, nil)); let mut v = 2; let get = |x| v + x; get(head(xs))'

/** `CELLS_AND_BOX` as built at step 64: 4 cells, a box, and a value that names cell 4. */
const CELLS_AND_BOX_64: ClifState = {
  step: 64,
  at: { function: 1, inst: 0 },
  next: { function: 1, inst: 0 },
  pc: null,
  values: [
    { value: 0, word: { word: '0', tag: 'Value' }, regs: [] },
    { value: 1, word: { word: '4', tag: 'List' }, regs: ['a0'] },
    { value: 2, word: { word: '1', tag: 'Value' }, regs: ['a1'] },
  ],
  values_len: 3,
  returned: null,
  depth: 2,
  frames: [
    { function: 1, inst: 0 },
    { function: 0, inst: 63 },
  ],
  heap_len: 4,
  result: null,
  cells: [
    { cell: 4, head: { word: '0', tag: 'Value' }, tail: { word: '3', tag: 'List' } },
    { cell: 3, head: { word: '1', tag: 'Box' }, tail: { word: '0', tag: 'Value' } },
    { cell: 2, head: { word: '1', tag: 'Value' }, tail: { word: '1', tag: 'List' } },
    { cell: 1, head: { word: '2', tag: 'Value' }, tail: { word: '0', tag: 'Value' } },
  ],
  box_len: 1,
  boxes: [{ handle: 1, content: { word: '2', tag: 'Value' } }],
}

beforeAll(() => {
  initPkg({ module: read('pkg/redextape_wasm_bg.wasm') })
  initClif({ module: read('pkg-clif/redextape_clif_wasm_bg.wasm') })
})

/** `src`'s CLIF session as `listing`, through the real exports of both builds. */
function clif(src: string, listing: string): ClifSession {
  const { session } = compile(src, 'binary') as { session: Session | null }
  if (session === null) throw new Error(`no session for ${src}`)
  return new ClifSession(session.clifInput(), listing)
}

function listingOf(src: string, listing: string): ClifListing {
  return clif(src, listing).listing() as ClifListing
}

/** `src`'s as-built frame after `steps` steps, cut to the window the session worker asks for. */
function frameAt(src: string, steps: number): ClifState {
  const session = clif(src, 'as-built')
  for (let i = 0; i < steps; i += 1) if (!session.step()) throw new Error(`${src} ended before step ${steps}`)
  return session.state(CLIF_WINDOW) as ClifState
}

describe('the fixtures', () => {
  it('are the frames the real builds give', () => {
    expect(frameAt(FACT, 95)).toEqual(FACT_95)
    expect(frameAt(CELLS_AND_BOX, 64)).toEqual(CELLS_AND_BOX_64)
  })
})

describe('the listing', () => {
  it('lists each Inst row and makes every other row a label', () => {
    const { source } = clifRows(listingOf(FACT, 'as-built'))
    expect(source.listing).toHaveLength(64)
    expect(source.labels).toHaveLength(152)
  })

  it('puts a label before the Inst row after it, and the rows after the last one at the count', () => {
    const l = listingOf(FACT, 'as-built')
    const { labels } = clifRows(l).source
    expect(l.rows[0]?.kind, 'precondition: row 0 heads a function').toBe('Function')
    expect(labels[0]).toEqual(['0', 0])
    expect(l.rows.at(-1)?.kind, 'precondition: the last row closes a function').toBe('Close')
    expect(labels.at(-1)).toEqual([String(l.rows.length - 1), 64])
  })

  it.each(['as-built', 'optimized'])(
    "finds each ordinal's Inst row and the ordinal back from its instruction, %s",
    (listing) => {
      const l = listingOf(FACT, listing)
      const rows = clifRows(l)
      expect(rows.rowOf).toHaveLength(rows.source.listing.length)
      for (const [i, row] of rows.rowOf.entries()) {
        const r = l.rows[row]
        expect(r?.kind).toBe('Inst')
        expect(rows.source.listing[i]).toBe(r?.text)
        expect(r?.at).not.toBeNull()
        if (r?.at) expect(rows.ordinalOf(r.at)).toBe(i)
      }
    },
  )

  it('has no ordinal for an instruction of no function', () => {
    const l = listingOf(FACT, 'as-built')
    expect(clifRows(l).ordinalOf({ function: l.functions.length, inst: 0 })).toBeNull()
  })

  it.each([
    ['as-built', 5, 3],
    ['optimized', 5, 2],
  ])('finds the instructions an rxm pc was lowered to, %s', (listing, call, cmpeq) => {
    const rows = clifRows(listingOf(FACT, listing))
    expect(rows.ordinalsOfPc(13)).toHaveLength(call)
    expect(rows.ordinalsOfPc(4)).toHaveLength(cmpeq)
  })

  it("names a row's rxm pc, and nothing for a row with no srcloc", () => {
    expect(pcColumn(13)).toBe('pc13')
    expect(pcColumn(null)).toBe('')
  })
})

describe('the layouts', () => {
  /**
   * The columns each kind of `l`'s rows starts its text at under `leads`, each list sorted: an Inst row's pc column
   * is `PC_COLUMNS` wide, or as wide as its label where that is wider (`.rxm-pc`'s `min-width`), and its lead follows.
   */
  function columnsByKind(l: ClifListing, leads: readonly number[]): Record<string, number[]> {
    const by: Record<string, Set<number>> = {}
    for (const [i, r] of l.rows.entries()) {
      const pc = r.kind === 'Inst' ? Math.max(PC_COLUMNS, pcColumn(r.pc).length) : 0
      by[r.kind] = (by[r.kind] ?? new Set()).add(pc + (leads[i] ?? 0))
    }
    return Object.fromEntries(Object.entries(by).map(([kind, at]) => [kind, [...at].sort((a, b) => a - b)]))
  }

  it.each(['as-built', 'optimized'])('lays %s out exactly as Cranelift prints it in exact', (listing) => {
    const l = listingOf(FACT, listing)
    const leads = clifLeads(l, 'exact')
    // CRANELIFT'S COLUMNS: an Inst row's indent counts its pc column, which stands where Cranelift prints the srcloc
    // it pads to that indent.
    const pc = (r: ClifRow) => Math.max(PC_COLUMNS, pcColumn(r.pc).length)
    expect(leads).toEqual(l.rows.map((r) => (r.kind === 'Inst' ? Math.max(0, r.indent - pc(r)) : r.indent)))
    expect(columnsByKind(l, leads)).toEqual({
      Function: [0],
      Decl: [4],
      Blank: [0],
      Block: [32],
      Inst: [36],
      ...(listing === 'as-built' ? { Alias: [36] } : {}),
      Close: [0],
    })
  })

  it.each(['as-built', 'optimized'])(
    'lays %s out compactly: each function as Cranelift prints one with no source locations, beside the pc column',
    (listing) => {
      const l = listingOf(FACT, listing)
      expect(l.functions, 'precondition: two functions').toHaveLength(2)
      // THE GUTTER IS THE PC COLUMN AND THE SPACE AFTER IT, 6; the function line, a block header and the brace start
      // there, and the preamble, an instruction and an alias 4 further in. A blank line has no text to place, so it has
      // no lead either, and a selection copies no spaces from it.
      expect(columnsByKind(l, clifLeads(l, 'compact'))).toEqual({
        Function: [6],
        Decl: [10],
        Blank: [0],
        Block: [6],
        Inst: [10],
        ...(listing === 'as-built' ? { Alias: [10] } : {}),
        Close: [6],
      })
    },
  )

  it.each(['as-built', 'optimized'])(
    'widens the compact gutter to the widest pc, and keeps the exact columns, for a listing of pc 1,000 and more, %s',
    (listing) => {
      const l = listingOf(LONG, listing)
      const widest = Math.max(...l.rows.map((r) => pcColumn(r.pc).length))
      expect(widest, 'precondition: a label of six characters, pc1000 and more').toBe(6)
      expect(columnsByKind(l, clifLeads(l, 'compact'))).toEqual({
        Function: [7],
        Decl: [11],
        Blank: [0],
        Block: [7],
        Inst: [11],
        ...(listing === 'as-built' ? { Alias: [11] } : {}),
        Close: [7],
      })
      // CRANELIFT PADS A SRCLOC TO THE INDENT, so in exact every instruction's text starts in one column whatever its
      // label's width.
      expect(columnsByKind(l, clifLeads(l, 'exact')).Inst).toEqual([36])
    },
  )
})

describe('the values', () => {
  it('has a row per value, with its registers and no marks', () => {
    const view = clifValues(FACT_95, false)
    expect(view.rows).toHaveLength(18)
    expect(view.rows[1]).toEqual({
      name: 'v1',
      text: '2',
      regs: ['a0'],
      changed: false,
      unwritten: false,
      result: false,
      says: [],
    })
    expect(view.rows[0]?.regs).toEqual([])
    expect(view.notes).toEqual([])
  })

  it('says how many values the window hides, as the rxm registers do', () => {
    const cut = (shown: number) => clifValues({ ...FACT_95, values: FACT_95.values.slice(0, shown) }, false).notes
    expect(cut(16)).toEqual([{ text: '+2 more values', legend: false }])
    expect(cut(15)).toEqual([{ text: '+3 more values', legend: false }])
  })

  it('puts the returned value first by its number', () => {
    // TWO VALUES STAND FOR rr, as sum_to(5)'s v3 and v8 do as built: the returned one is found by its number, so v11
    // stays where it was, unmarked.
    const values = FACT_95.values.map((v) => (v.value === 23 ? { ...v, regs: ['rr'] } : v))
    const s: ClifState = { ...FACT_95, next: null, values, returned: 23 }
    const rows = clifValues(s, true).rows
    expect(rows.map((r) => r.name)).toEqual([
      'v23',
      ...FACT_95.values.filter((v) => v.value !== 23).map((v) => `v${v.value}`),
    ])
    expect(rows.filter((r) => r.result).map((r) => r.name)).toEqual(['v23'])
    expect(rows.find((r) => r.name === 'v11')?.regs).toEqual(['rr'])
    expect(
      clifValues(s, false).rows.map((r) => r.name),
      'the step before',
    ).toEqual(FACT_95.values.map((v) => `v${v.value}`))
  })
})

describe('the call stack', () => {
  it('names each frame by its function and label, top first', () => {
    const view = clifStack(FACT_95, listingOf(FACT, 'as-built'))
    expect(view.frames.map((f) => f.callee)).toEqual(['u0:16 fact.0', 'u0:16 fact.0', 'u0:16 fact.0', 'u0:15 $main'])
    expect(view.count).toBe(frames(4))
  })

  it("gives each frame its instruction's rxm pc: the running one's, and each caller's call", () => {
    const view = clifStack(FACT_95, listingOf(FACT, 'as-built'))
    expect(view.frames.map((f) => f.ret)).toEqual([pcColumn(FACT_95.pc), 'pc13', 'pc13', 'pc19'])
    expect(view.frames.map((f) => f.saved)).toEqual(['', '', '', ''])
    expect(view.notes).toEqual([])
  })

  it("keeps room for the listing's widest pc label, which every frame's pc fits", () => {
    const l = listingOf(FACT, 'as-built')
    expect(widestPc(l)).toBe('pc13'.length)
    for (const f of clifStack(FACT_95, l).frames) expect(f.ret.length, f.ret).toBeLessThanOrEqual(widestPc(l))
    expect(widestPc(listingOf(LONG, 'as-built')), 'pc 1,000 and more').toBe('pc1000'.length)
    expect(widestPc({ ...l, rows: l.rows.map((r) => ({ ...r, pc: null })) }), 'no pc').toBe(0)
  })

  it('says how many frames the window hides', () => {
    const view = clifStack({ ...FACT_95, frames: FACT_95.frames.slice(0, 2) }, listingOf(FACT, 'as-built'))
    expect(view.count).toBe(frames(4))
    expect(view.notes).toEqual(['+2 more'])
  })
})

describe('the heap', () => {
  it("lists the frame's cells then its boxes, in the frame's order", () => {
    const view = clifHeap(CELLS_AND_BOX_64, false)
    expect(view.count).toBe('4 cells · 1 box')
    expect(view.items.map((item) => (item.kind === 'line' ? [item.lead, item.body] : item.text))).toEqual([
      ['#4', '0 → #3'],
      ['#3', 'box #1 → 0'],
      ['#2', '1 → #1'],
      ['#1', '2 → 0'],
      ['box #1', '2'],
    ])
  })

  it('names the values whose list or box word is the cell or box', () => {
    const view = clifHeap(CELLS_AND_BOX_64, false)
    expect(view.items.map((item) => (item.kind === 'line' ? item.refs : null))).toEqual([['v1'], [], [], [], []])
  })

  it("lights the returned list's cells at the run's result, and no box", () => {
    const frame = { ...CELLS_AND_BOX_64, result: { shown: [4, 3], len: 2 } }
    const lit = (on: boolean) => clifHeap(frame, on).items.map((item) => item.kind === 'line' && item.result)
    expect(lit(true)).toEqual([true, true, false, false, false])
    expect(lit(false)).toEqual([false, false, false, false, false])
  })
})

describe('the notice', () => {
  const listing: ClifListing = { functions: [], rows: [] }

  it('gives way to a listing', () => {
    expect(clifNotice('ready', { listing, level: 'as-built' }, '')).toBeNull()
  })

  it('shows a listing it holds whatever the load says', () => {
    expect(clifNotice('failed', { listing, level: 'as-built' }, '')).toBeNull()
  })

  it('says why a program has no CLIF', () => {
    expect(clifNotice('ready', { error: 'x' }, '')).toEqual({ kind: 'declined', text: 'x' })
    expect(CLIF_COPY.declined('x')).toBe('No clif for this program: x')
  })

  it('says a failed load failed', () => {
    expect(clifNotice('failed', null, '')).toEqual({ kind: 'failed' })
  })

  it('says nothing of the load while the leg cannot run, its step bar saying why', () => {
    expect(clifNotice('ready', null, 'not compiled')).toBeNull()
  })

  it('says it is loading until it has a listing or a reason', () => {
    expect(clifNotice('loading', null, '')).toEqual({ kind: 'loading' })
    expect(clifNotice('ready', null, '')).toEqual({ kind: 'loading' })
  })
})

/**
 * `text`'s tokens as a row of `kind`, each but a plain one as its kind and its text, once they are held to join back
 * into it: every character not listed is plain.
 */
function coloured(text: string, kind: ClifRowKind): string[] {
  const tokens = clifTokens(text, kind)
  expect(tokens.map((t) => t.text).join(''), `${text} loses nothing`).toBe(text)
  return tokens.filter((t) => t.kind !== 'plain').map((t) => `${t.kind} ${t.text}`)
}

/** A program with a positive integer above Cranelift's decimal display range. */
const HEX = 'let a = 100000; a'

/** The rows the cases below read, each as the writer prints it, which the first case checks. */
const FORMS: readonly (readonly [ClifRowKind, string])[] = [
  ['Function', 'function u0:15(i64) -> i64 system_v {'],
  ['Decl', 'sig0 = (i64, i64, i64) -> i64 system_v'],
  ['Decl', 'sig6 = (i64, i64, i64) system_v'],
  ['Decl', 'fn0 = u0:0 sig0'],
  ['Decl', 'fn15 = colocated u0:15 sig15'],
  ['Blank', ''],
  ['Block', 'block0(v0: i64):'],
  ['Block', 'block1:'],
  ['Block', 'block3(v18: i64, v48: i64):'],
  ['Alias', 'v5 -> v4'],
  ['Close', '}'],
  ['Inst', 'v4 = iconst.i64 4'],
  ['Inst', 'v12 = iconst.i64 -1'],
  ['Inst', 'v13 = select v11, v12, v10  ; v12 = -1'],
  ['Inst', 'v40, v41 = umul_overflow.i64 v38, v39  ; v39 = 10'],
  ['Inst', 'v37, v38 = smul_overflow.i64 v35, v36'],
  ['Inst', 'v10, v11 = uadd_overflow v5, v7  ; v5 = 40, v7 = 2'],
  ['Inst', 'v17 = icmp.i64 eq v15, v16  ; v16 = 0'],
  ['Inst', 'brif v6, block6, block7'],
  ['Inst', 'brif.i64 v17, block6, block8'],
  ['Inst', 'jump block3(v16, v17)  ; v17 = 0'],
  ['Inst', 'v8 = call fn16(v0, v7)  ; v7 = 4'],
  ['Inst', 'call fn9(v0)'],
  ['Inst', 'return v10  ; v10 = 0'],
]

/** Every example's two listings, as `pkg-clif/` writes them, built once. */
let everyListing: { readonly name: string; readonly listing: ClifListing }[] | null = null
function listings(): { readonly name: string; readonly listing: ClifListing }[] {
  everyListing ??= EXAMPLES.flatMap(({ id, text }) =>
    ['as-built', 'optimized'].map((level) => ({ name: `${id} ${level}`, listing: listingOf(text, level) })),
  )
  return everyListing
}

describe('the tokens of a row', () => {
  it("reads only rows the writer prints: each form below is a row of an example's listing, of its kind", () => {
    const rows = listings().flatMap(({ listing }) => listing.rows.map((r) => `${r.kind} ${r.text}`))
    for (const [kind, text] of FORMS) expect(rows, `${kind} ${text}`).toContain(`${kind} ${text}`)
    const hex = listingOf(HEX, 'as-built').rows.map((r) => `${r.kind} ${r.text}`)
    expect(hex, 'an integer of 10,000 or more is in hex').toContain('Inst v3 = iconst.i64 0x0001_86a0')
  })

  it('reads the function line, the declarations and the brace: names and punctuation, the rest plain', () => {
    expect(coloured('function u0:15(i64) -> i64 system_v {', 'Function')).toEqual([
      'sym u0:15',
      'punct (',
      'punct )',
      'punct ->',
      'punct {',
    ])
    expect(coloured('sig0 = (i64, i64, i64) -> i64 system_v', 'Decl')).toEqual([
      'sym sig0',
      'punct =',
      'punct (',
      'punct ,',
      'punct ,',
      'punct )',
      'punct ->',
    ])
    expect(coloured('sig6 = (i64, i64, i64) system_v', 'Decl')).toEqual([
      'sym sig6',
      'punct =',
      'punct (',
      'punct ,',
      'punct ,',
      'punct )',
    ])
    expect(coloured('fn0 = u0:0 sig0', 'Decl'), 'a declaration has no opcode').toEqual([
      'sym fn0',
      'punct =',
      'sym u0:0',
      'sym sig0',
    ])
    expect(coloured('fn15 = colocated u0:15 sig15', 'Decl')).toEqual(['sym fn15', 'punct =', 'sym u0:15', 'sym sig15'])
    expect(coloured('}', 'Close')).toEqual(['punct }'])
    expect(coloured('', 'Blank')).toEqual([])
  })

  it("reads a block's header, its parameters values, and an alias's two values", () => {
    expect(coloured('block1:', 'Block')).toEqual(['sym block1', 'punct :'])
    expect(coloured('block0(v0: i64):', 'Block')).toEqual([
      'sym block0',
      'punct (',
      'reg v0',
      'punct :',
      'punct )',
      'punct :',
    ])
    expect(coloured('block3(v18: i64, v48: i64):', 'Block')).toEqual([
      'sym block3',
      'punct (',
      'reg v18',
      'punct :',
      'punct ,',
      'reg v48',
      'punct :',
      'punct )',
      'punct :',
    ])
    expect(coloured('v5 -> v4', 'Alias'), 'an alias has no opcode').toEqual(['reg v5', 'punct ->', 'reg v4'])
  })

  it('reads an opcode whole with its type, after one result or two, its integers, -1 and hex among them', () => {
    expect(coloured('v4 = iconst.i64 4', 'Inst')).toEqual(['reg v4', 'punct =', 'mnemonic iconst.i64', 'imm 4'])
    expect(coloured('v12 = iconst.i64 -1', 'Inst')).toEqual(['reg v12', 'punct =', 'mnemonic iconst.i64', 'imm -1'])
    expect(coloured('v3 = iconst.i64 0x0001_86a0', 'Inst')).toEqual([
      'reg v3',
      'punct =',
      'mnemonic iconst.i64',
      'imm 0x0001_86a0',
    ])
    expect(coloured('v40, v41 = umul_overflow.i64 v38, v39  ; v39 = 10', 'Inst')).toEqual([
      'reg v40',
      'punct ,',
      'reg v41',
      'punct =',
      'mnemonic umul_overflow.i64',
      'reg v38',
      'punct ,',
      'reg v39',
      'comment ; v39 = 10',
    ])
    expect(coloured('v37, v38 = smul_overflow.i64 v35, v36', 'Inst')).toEqual([
      'reg v37',
      'punct ,',
      'reg v38',
      'punct =',
      'mnemonic smul_overflow.i64',
      'reg v35',
      'punct ,',
      'reg v36',
    ])
    expect(coloured('v10, v11 = uadd_overflow v5, v7  ; v5 = 40, v7 = 2', 'Inst')).toEqual([
      'reg v10',
      'punct ,',
      'reg v11',
      'punct =',
      'mnemonic uadd_overflow',
      'reg v5',
      'punct ,',
      'reg v7',
      'comment ; v5 = 40, v7 = 2',
    ])
    expect(coloured('v13 = select v11, v12, v10  ; v12 = -1', 'Inst'), 'the comment whole').toEqual([
      'reg v13',
      'punct =',
      'mnemonic select',
      'reg v11',
      'punct ,',
      'reg v12',
      'punct ,',
      'reg v10',
      'comment ; v12 = -1',
    ])
  })

  it("reads icmp's condition as part of its opcode, every condition the lowering writes", () => {
    expect(coloured('v17 = icmp.i64 eq v15, v16  ; v16 = 0', 'Inst')).toEqual([
      'reg v17',
      'punct =',
      'mnemonic icmp.i64',
      'mnemonic eq',
      'reg v15',
      'punct ,',
      'reg v16',
      'comment ; v16 = 0',
    ])
    // EVERY CONDITION `codegen.rs` WRITES, not only those the examples reach (the every-example case below).
    for (const condition of ['eq', 'ne', 'ult', 'ule', 'ugt', 'uge', 'slt', 'sle', 'sgt', 'sge'])
      expect(coloured(`v3 = icmp.i64 ${condition} v1, v2`, 'Inst'), condition).toEqual([
        'reg v3',
        'punct =',
        'mnemonic icmp.i64',
        `mnemonic ${condition}`,
        'reg v1',
        'punct ,',
        'reg v2',
      ])
  })

  it("reads a branch's targets as blocks, a call's callee as a name, and their arguments as values", () => {
    expect(coloured('brif v6, block6, block7', 'Inst')).toEqual([
      'mnemonic brif',
      'reg v6',
      'punct ,',
      'sym block6',
      'punct ,',
      'sym block7',
    ])
    expect(coloured('brif.i64 v17, block6, block8', 'Inst')).toEqual([
      'mnemonic brif.i64',
      'reg v17',
      'punct ,',
      'sym block6',
      'punct ,',
      'sym block8',
    ])
    expect(coloured('jump block3(v16, v17)  ; v17 = 0', 'Inst')).toEqual([
      'mnemonic jump',
      'sym block3',
      'punct (',
      'reg v16',
      'punct ,',
      'reg v17',
      'punct )',
      'comment ; v17 = 0',
    ])
    expect(coloured('v8 = call fn16(v0, v7)  ; v7 = 4', 'Inst')).toEqual([
      'reg v8',
      'punct =',
      'mnemonic call',
      'sym fn16',
      'punct (',
      'reg v0',
      'punct ,',
      'reg v7',
      'punct )',
      'comment ; v7 = 4',
    ])
    expect(coloured('call fn9(v0)', 'Inst')).toEqual(['mnemonic call', 'sym fn9', 'punct (', 'reg v0', 'punct )'])
    expect(coloured('return v10  ; v10 = 0', 'Inst')).toEqual(['mnemonic return', 'reg v10', 'comment ; v10 = 0'])
  })
})

describe('the tokens of every example', () => {
  /** Every row of every listing, with the listing's name. */
  const rows = (): { readonly name: string; readonly row: ClifRow }[] =>
    listings().flatMap(({ name, listing }) => listing.rows.map((row) => ({ name, row })))

  it('has each example as built and optimized, and loses nothing of any row', () => {
    expect(listings().length, 'precondition: every example, both listings').toBe(32)
    for (const { name, listing } of listings())
      expect(listing.rows.length, `precondition: ${name} has rows`).toBeGreaterThan(0)
    for (const { name, row } of rows()) {
      const joined = clifTokens(row.text, row.kind)
        .map((t) => t.text)
        .join('')
      expect(joined, `${name}: ${row.text}`).toBe(row.text)
    }
  })

  it('colours an opcode on each Inst row and on no other, and each opcode and condition the examples reach', () => {
    const opcodes = new Set<string>()
    const conditions = new Set<string>()
    for (const { name, row } of rows()) {
      const [opcode, condition, ...more] = clifTokens(row.text, row.kind).filter((t) => t.kind === 'mnemonic')
      if (row.kind !== 'Inst') {
        expect(opcode, `${name}: ${row.kind} ${row.text} has no opcode`).toBeUndefined()
        continue
      }
      expect(opcode, `${name}: ${row.text} has an opcode`).toBeDefined()
      expect(more, `${name}: ${row.text}`).toEqual([])
      if (opcode !== undefined) opcodes.add(opcode.text)
      if (condition !== undefined) conditions.add(condition.text)
    }
    expect([...opcodes].sort()).toEqual([
      'brif',
      'brif.i64',
      'call',
      'icmp.i64',
      'iconst.i64',
      'isub.i64',
      'jump',
      'return',
      'sadd_overflow.i64',
      'select',
      'smul_overflow.i64',
      'ssub_overflow.i64',
      'uadd_overflow',
      'uadd_overflow.i64',
      'uextend.i64',
      'umin.i64',
      'umul_overflow.i64',
    ])
    expect([...conditions].sort()).toEqual(['eq', 'sge', 'sgt', 'sle', 'slt', 'ugt'])
  })

  it('reads every value, every name and every integer by its spelling, and nothing else as one', () => {
    const spelt: Partial<Record<string, RegExp>> = {
      reg: /^v\d+$/,
      sym: /^(?:block\d+|fn\d+|sig\d+|u0:\d+)$/,
      imm: /^-?\d+$/,
      punct: /^(?:[=,():{}]|->)$/,
      comment: /^; v\d+ = -?\d+(?:, v\d+ = -?\d+)*$/,
    }
    for (const { name, row } of rows())
      for (const t of clifTokens(row.text, row.kind)) {
        const pattern = spelt[t.kind]
        if (pattern !== undefined) expect(t.text, `${name}: ${row.text}: ${t.kind}`).toMatch(pattern)
      }
  })

  it('leaves plain only the words this list names, so a form new to the writer shows up here', () => {
    const plain = new Set<string>()
    for (const { row } of rows())
      for (const t of clifTokens(row.text, row.kind))
        if (t.kind === 'plain') for (const w of t.text.split(/\s+/)) if (w !== '') plain.add(w)
    expect([...plain].sort()).toEqual(['colocated', 'function', 'i64', 'system_v'])
  })
})
