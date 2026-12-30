import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it } from 'vitest'
import { compile, initSync as initPkg, type Session } from '../../../pkg/redextape_wasm.js'
import { initSync as initLlvm, LlvmSession } from '../../../pkg-llvm/redextape_llvm_wasm.js'
import { EXAMPLES } from '../../src/examples'
import { History } from '../../src/history'
import { placeLabels } from '../../src/label-rows'
import {
  GROUPS_ROOMS,
  LLVM_COPY,
  llvmHeap,
  llvmRows,
  llvmStack,
  llvmStops,
  llvmTokens,
  llvmValues,
  setupAt,
} from '../../src/llvm-view'
import { LLVM_WINDOW } from '../../src/protocol'
import type {
  LlvmLine,
  LlvmListing,
  LlvmProgram,
  LlvmSlot,
  LlvmState,
  LlvmStatus,
  RxmProgram,
  RxmWord,
  WordTag,
} from '../../src/types'
import { llvmFrame } from './llvm-frames'

/**
 * **THE LLVM VIEW'S ROWS, THE LINES OF A PC AND ITS WORDS, FIRST ON A MODULE WRITTEN HERE AND THEN ON EVERY
 * EXAMPLE'S, AS `pkg-llvm/` WRITES IT FROM `pkg/`'s `clifInput()`.** The examples are where the view meets the lines a
 * run stands on, so each is stepped to its end, and every line it stands on must be a row the view can mark.
 */

const line = (text: string, pc: number | null = null): LlvmLine => ({ text, pc })

/**
 * Two functions, as the writer lays one out: a `prologue` with no pc, an instruction's `i<pc>` block, the `exit`, and
 * after it a `cont` block that the instruction's guard opened, away from its block.
 */
const MODULE: LlvmListing = {
  functions: [
    { name: '"$main"', label: '$main', first_line: 2 },
    { name: 'f.0', label: 'f.0', first_line: 13 },
  ],
  lines: [
    line("; ModuleID = 'redextape'"),
    line(''),
    line('define i64 @"$main"() {'),
    line('prologue:'),
    line('  br label %i0'),
    line('i0:                                               ; preds = %prologue', 0),
    line('  %r0 = call i64 @f.0()', 0),
    line('  br i1 %ovf, label %trap, label %cont', 0),
    line('exit:                                             ; preds = %cont'),
    line('  ret i64 0'),
    line('cont:                                             ; preds = %i0', 0),
    line('  br label %exit', 0),
    line('}'),
    line('define i64 @f.0() {'),
    line('i1:', 1),
    line('  ret i64 7', 1),
    line('}'),
  ],
}

describe('the rows of a module', () => {
  it("makes each line an item but a function's `define`, a label named by its line, before the next item", () => {
    const rows = llvmRows(MODULE)
    expect(rows.source.listing).toEqual(MODULE.lines.filter((l) => !l.text.startsWith('define ')).map((l) => l.text))
    expect(rows.source.labels).toEqual([
      ['2', 2],
      ['13', 12],
    ])
    expect(rows.lineOf).toEqual([0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 15, 16])
  })

  it("gives an item's pc, and none for a line with none or an item it does not have", () => {
    const rows = llvmRows(MODULE)
    expect(rows.source.listing.map((_, o) => rows.pcOf(o))).toEqual([
      null,
      null,
      null,
      null,
      0,
      0,
      0,
      null,
      null,
      0,
      0,
      null,
      1,
      1,
      null,
    ])
    expect(rows.pcOf(-1)).toBeNull()
    expect(rows.pcOf(15)).toBeNull()
    // A MODULE WHOSE LAST ITEM HAS A PC, AS `MODULE`'S HAS NOT: an ordinal before the first that wrapped round to the
    // end would read it.
    const ends = llvmRows({ functions: [], lines: [line('i0:', 0)] })
    expect(ends.pcOf(0), 'precondition: the last item has a pc').toBe(0)
    expect(ends.pcOf(-1)).toBeNull()
    expect(ends.pcOf(1)).toBeNull()
  })

  it("finds a pc's items in listing order, its `cont` block's after `exit` too, and none of a pc it lacks", () => {
    const rows = llvmRows(MODULE)
    expect(rows.ordinalsOfPc(0)).toEqual([4, 5, 6, 9, 10])
    expect(rows.ordinalsOfPc(1)).toEqual([12, 13])
    expect(rows.ordinalsOfPc(9)).toEqual([])
  })

  it("gives a line's item, by which a frame names where its run stands, and none for a `define`", () => {
    const rows = llvmRows(MODULE)
    expect([0, 3, 6, 12, 14].map(rows.ordinalOf)).toEqual([0, 2, 5, 11, 12])
    expect([2, 13, -1, 17].map(rows.ordinalOf)).toEqual([null, null, null, null])
  })

  it("takes a `define` from its function's `first_line`: a line no function names is an item, whatever it says", () => {
    const rows = llvmRows({
      functions: [{ name: 'f', label: 'f', first_line: 1 }],
      lines: [line("; ModuleID = 'redextape'"), line('define i64 @f() {'), line('}'), line('define i64 @g() {')],
    })
    expect(rows.source).toEqual({ listing: ["; ModuleID = 'redextape'", '}', 'define i64 @g() {'], labels: [['1', 1]] })
  })

  it('holds a module with no function as items alone', () => {
    const rows = llvmRows({ functions: [], lines: [line("; ModuleID = 'redextape'"), line('')] })
    expect(rows.source).toEqual({ listing: ["; ModuleID = 'redextape'", ''], labels: [] })
  })
})

describe('a view that goes over setups', () => {
  const inside = llvmFrame({ in_setup: true })

  it('rests on every frame but one inside a setup, and there on the one its run ends at', () => {
    const stops = llvmStops({})
    expect([llvmFrame(), inside, llvmFrame({ in_setup: true, next: null })].map(stops)).toEqual([true, false, true])
    expect(llvmStops({ stepSetup: false })(inside), 'chosen').toBe(false)
  })

  it('rests on every frame once it is to step through them', () => {
    expect([llvmFrame(), inside].map(llvmStops({ stepSetup: true }))).toEqual([true, true])
  })

  it('finds the setup a line is in, its label and its last line too, and none for any other', () => {
    const setup = { first: 3, last: 4 }
    const program: LlvmProgram = { listing: MODULE, setups: [setup, { first: 14, last: 15 }], temps_room: 0 }
    expect([2, 3, 4, 5, null].map((at) => setupAt(program, at))).toEqual([null, setup, setup, null, null])
    expect(setupAt(program, 15)).toEqual({ first: 14, last: 15 })
  })
})

const word = (text: string, tag: WordTag = 'Value'): RxmWord => ({ word: text, tag })
const temp = (name: string, text: string, tag?: WordTag): LlvmState['temps'][number] => ({
  name,
  word: word(text, tag),
})
/** A slot something wrote since the setup, but for what `over` says. */
const slot = (name: string, text: string, tag?: WordTag, over: Partial<LlvmSlot> = {}): LlvmSlot => ({
  name,
  word: word(text, tag),
  written: true,
  ...over,
})
/** What a row says beside its name and its text, as one word a mark. */
const marksOf = (r: { changed: boolean; unwritten: boolean; result: boolean }): string =>
  [r.changed && 'changed', r.unwritten && 'unwritten', r.result && 'result'].filter(Boolean).join(' ')

describe('the values', () => {
  /** A frame in the midst of an instruction: two temporaries set, the last by the last step, and three slots. */
  const MID = llvmFrame({
    temps: [temp('%r0.v', '5', 'Signed'), temp('%subo', '{ -3, false }')],
    slots: [slot('%a0', '5', 'Signed'), slot('%r0', '-3', 'Signed'), slot('%rr', '0', 'Value', { written: false })],
    slots_len: 3,
    wrote: '%subo',
  })

  it('has the temporaries first, in the order they were set, over a room the program sets, then the slots', () => {
    const view = llvmValues(MID, 6, false)
    expect(view.top?.lines).toBe(6)
    expect(view.top?.rows.map((r) => [r.name, r.text])).toEqual([
      ['%r0.v', '5'],
      ['%subo', '{ -3, false }'],
    ])
    expect(view.rows.map((r) => [r.name, r.text])).toEqual([
      ['%a0', '5'],
      ['%r0', '-3'],
      ['%rr', '0'],
    ])
    expect(llvmValues(llvmFrame(), 6, false).top, 'its room with nothing set').toEqual({
      label: 'temporaries',
      rows: [],
      lines: 6,
    })
  })

  it('marks what the last step wrote, a temporary or a slot, and says so', () => {
    const view = llvmValues(MID, 6, false)
    expect(view.top?.rows.map(marksOf)).toEqual(['', 'changed'])
    expect(view.top?.rows[1]?.says).toEqual(['changed by the last instruction'])
    expect(view.rows.map(marksOf)).toEqual(['', '', 'unwritten'])
    const stored = llvmValues({ ...MID, wrote: '%r0' }, 6, false)
    expect(stored.top?.rows.map(marksOf)).toEqual(['', ''])
    expect(stored.rows.map(marksOf)).toEqual(['', 'changed', 'unwritten'])
  })

  it('reads a dash before a slot’s first store, and marks one nothing wrote since the setup, with the legend', () => {
    const made = llvmFrame({
      in_setup: true,
      temps: [temp('%1', '5')],
      slots: [
        slot('%a0', '5'),
        slot('%r0', '0', 'Value', { written: false }),
        { name: '%r1', word: null, written: false },
      ],
      slots_len: 3,
    })
    const view = llvmValues(made, 6, false)
    expect(view.rows.map((r) => [r.name, r.text, marksOf(r), r.says])).toEqual([
      ['%a0', '5', '', []],
      ['%r0', '0', 'unwritten', ['not written yet']],
      ['%r1', '—', 'unwritten', ['not written yet']],
    ])
    expect(view.notes).toEqual([{ text: '· not written yet', legend: true }])
    expect(llvmValues({ ...made, slots: [slot('%a0', '5')], slots_len: 1 }, 6, false).notes, 'none to explain').toEqual(
      [],
    )
  })

  it('says of a slot the last step set to 0 in the setup that the setup did it, not that an instruction wrote it', () => {
    const at = llvmFrame({
      in_setup: true,
      slots: [slot('%r0', '0', 'Value', { written: false })],
      slots_len: 1,
      wrote: '%r0',
    })
    const [r0] = llvmValues(at, 6, false).rows
    expect(r0 && marksOf(r0)).toBe('changed unwritten')
    expect(r0?.says).toEqual(['set to 0 by the setup, not written yet'])
  })

  it('gives a line of its own to the pair a checked sum sets, whatever its sign, and to no other value', () => {
    const wide = (word: string) => {
      const view = llvmValues({ ...MID, temps: [temp('%subo', word)], slots: [slot('%a0', '5')] }, 6, false)
      return [...(view.top?.rows ?? []), ...view.rows].map((r) => r.wide === true)
    }
    expect(wide('{ -3, false }')).toEqual([true, false])
    expect(wide('{ 120, true }')).toEqual([true, false])
    expect(wide('false')).toEqual([false, false])
    expect(wide('18446744073709551615')).toEqual([false, false])
  })

  it('names its two groups', () => {
    const view = llvmValues(MID, 6, false)
    expect([view.top?.label, view.label]).toEqual(['temporaries', 'slots'])
  })

  it('says how many slots the window hides, before the legend', () => {
    const more = (hidden: number) =>
      llvmValues({ ...MID, slots_len: 3 + hidden }, 6, false).notes.map((note) => note.text)
    expect(more(1)).toEqual(['+1 more slot', '· not written yet'])
    expect(more(1200)).toEqual(['+1,200 more slots', '· not written yet'])
  })

  it('marks the result where it stands, on the temporary main returned', () => {
    const end = llvmFrame({
      next: null,
      temps: [temp('%r0.v', '7'), temp('%rr.v', '7')],
      slots: [slot('%r0', '7'), slot('%rr', '7')],
      slots_len: 2,
      returned: '%rr.v',
    })
    const view = llvmValues(end, 6, true)
    expect(view.top?.rows.map((r) => [r.name, marksOf(r)])).toEqual([
      ['%r0.v', ''],
      ['%rr.v', 'result'],
    ])
    expect(view.rows.map(marksOf)).toEqual(['', ''])
    const unmarked = llvmValues(end, 6, false)
    expect(unmarked.top?.rows.map(marksOf), 'a run whose value is not to be marked').toEqual(['', ''])
  })
})

describe('the call stack', () => {
  it('names each frame by its rxm label, top first, with the pc it stands at', () => {
    const view = llvmStack(llvmFrame({ depth: 2, frames: [15, 6] }), MODULE)
    expect(view).toEqual({
      count: '2 frames',
      frames: [
        { callee: 'f.0', ret: 'pc1', saved: '' },
        { callee: '$main', ret: 'pc0', saved: '' },
      ],
      notes: [],
    })
  })

  it('gives a frame in its setup or its exit block no pc', () => {
    const view = llvmStack(llvmFrame({ depth: 2, frames: [4, 9] }), MODULE)
    expect(view.frames.map((f) => [f.callee, f.ret])).toEqual([
      ['$main', ''],
      ['$main', ''],
    ])
  })

  it('says how many frames the window hides', () => {
    const view = llvmStack(llvmFrame({ depth: 1202, frames: [15, 6] }), MODULE)
    expect([view.count, view.notes]).toEqual(['1,202 frames', ['+1,200 more']])
  })
})

describe('the heap', () => {
  /** Two cells and a box, the newest cell held by a slot and a temporary, and the box by a slot. */
  const HELD = llvmFrame({
    temps: [temp('%r0.v', '2', 'List'), temp('%head', '1')],
    slots: [
      slot('%a0', '2'),
      slot('%r0', '2', 'List'),
      slot('%r1', '1', 'Box'),
      { name: '%r2', word: null, written: false },
    ],
    slots_len: 4,
    heap_len: 2,
    cells: [
      { cell: 2, head: word('7'), tail: word('1', 'List') },
      { cell: 1, head: word('6'), tail: word('0', 'List') },
    ],
    box_len: 1,
    boxes: [{ handle: 1, content: word('9') }],
    result: { shown: [2, 1], len: 2 },
  })
  const lines = (result: boolean) => llvmHeap(HELD, result).items.flatMap((i) => (i.kind === 'line' ? [i] : []))

  it('names each cell and box by the slots and then the temporaries whose word is it, by its tag', () => {
    expect(llvmHeap(HELD, false).count).toBe('2 cells · 1 box')
    expect(lines(false).map((l) => [l.lead, l.body, l.refs])).toEqual([
      ['#2', '7 → #1', ['%r0', '%r0.v']],
      ['#1', '6 → nil', []],
      ['box #1', '9', ['%r1']],
    ])
  })

  it("lights the returned list's cells at the run's result, and no box", () => {
    expect(lines(true).map((l) => l.result)).toEqual([true, true, false])
    expect(lines(false).map((l) => l.result)).toEqual([false, false, false])
  })
})

describe("what the view's description says", () => {
  /**
   * The words *runs next* are for a screen reader alone, so the description names the fill a sighted reader sees, and
   * says the underline is of a part of the source, with no word that all of it has run. **IT IS THE SAME WHATEVER THE
   * VIEW'S SETTING IS**, so what it says of a setup is to hold with *step through setup* on and off.
   */
  it('says that a step is one line or a whole setup, what is filled and what is underlined', () => {
    const steps = LLVM_COPY.steps
    expect(steps).toMatch(
      /\ba step runs one instruction, which is one line, or the whole setup of a function, its prologue/i,
    )
    expect(steps).toMatch(/unless step through setup is on in the ⋯ menu/)
    expect(steps).toMatch(/what is about to run is tinted, with its opcode filled, or the label prologue for a whole/i)
    expect(steps).toMatch(/the underlined labels are those of the blocks written for the part of the source/)
    expect(steps).not.toMatch(/runs next|rxm|have run|has run|already/i)
  })
})

/**
 * `text`'s tokens that are not plain, as `kind text`, once they are seen to join back into `text`: with nothing lost,
 * every character not listed is plain.
 */
function coloured(text: string): string[] {
  const tokens = llvmTokens(text)
  expect(tokens.map((t) => t.text).join(''), `${text} loses nothing`).toBe(text)
  return tokens.filter((t) => t.kind !== 'plain').map((t) => `${t.kind} ${t.text}`)
}

describe('the tokens of a line', () => {
  it('loses nothing of any line of a module written here', () => {
    for (const l of MODULE.lines) coloured(l.text)
  })

  it('reads the header and the declarations: names and punctuation, the comments whole, the rest plain', () => {
    expect(coloured("; ModuleID = 'redextape'")).toEqual(["comment ; ModuleID = 'redextape'"])
    expect(coloured('source_filename = "redextape"')).toEqual(['punct ='])
    expect(coloured('target triple = "x86_64-unknown-linux-gnu"')).toEqual(['punct ='])
    expect(coloured('declare void @rt_box_set(ptr, i64, i64)')).toEqual([
      'sym @rt_box_set',
      'punct (',
      'punct ,',
      'punct ,',
      'punct )',
    ])
    expect(coloured('; Function Attrs: nocallback nofree memory(none)')).toEqual([
      'comment ; Function Attrs: nocallback nofree memory(none)',
    ])
    expect(coloured('declare { i64, i1 } @llvm.umul.with.overflow.i64(i64, i64) #0')).toEqual([
      'punct {',
      'punct ,',
      'punct }',
      'sym @llvm.umul.with.overflow.i64',
      'punct (',
      'punct ,',
      'punct )',
    ])
    expect(coloured('attributes #0 = { nocallback nofree memory(none) }')).toEqual([
      'punct =',
      'punct {',
      'punct (',
      'punct )',
      'punct }',
    ])
  })

  it("reads a function's define, its quoted name too, and its closing brace", () => {
    expect(coloured('define i64 @"$main"(ptr %0) {')).toEqual([
      'sym @"$main"',
      'punct (',
      'reg %0',
      'punct )',
      'punct {',
    ])
    expect(coloured('define private i64 @fact.0(ptr %0, i64 %1) {')).toEqual([
      'sym @fact.0',
      'punct (',
      'reg %0',
      'punct ,',
      'reg %1',
      'punct )',
      'punct {',
    ])
    expect(coloured('}')).toEqual(['punct }'])
    expect(coloured('')).toEqual([])
  })

  it("reads a block's label as a name, and its predecessors, or their absence, as a comment", () => {
    expect(coloured('prologue:')).toEqual(['sym prologue', 'punct :'])
    expect(coloured('i0:                                               ; preds = %prologue')).toEqual([
      'sym i0',
      'punct :',
      'comment ; preds = %prologue',
    ])
    expect(coloured('exit:                                             ; No predecessors!')).toEqual([
      'sym exit',
      'punct :',
      'comment ; No predecessors!',
    ])
  })

  it("reads each instruction's opcode, icmp's predicate with it, its values, names and integers", () => {
    expect(coloured('  %a0 = alloca i64, align 8')).toEqual([
      'reg %a0',
      'punct =',
      'mnemonic alloca',
      'punct ,',
      'imm 8',
    ])
    expect(coloured('  store i64 %1, ptr %a0, align 8')).toEqual([
      'mnemonic store',
      'reg %1',
      'punct ,',
      'reg %a0',
      'punct ,',
      'imm 8',
    ])
    expect(coloured('  %r0.v = load i64, ptr %r0, align 8')).toEqual([
      'reg %r0.v',
      'punct =',
      'mnemonic load',
      'punct ,',
      'reg %r0',
      'punct ,',
      'imm 8',
    ])
    expect(coloured('  br label %i0')).toEqual(['mnemonic br', 'sym %i0'])
    expect(coloured('  %guard = call i64 @rt_enter(ptr %0)')).toEqual([
      'reg %guard',
      'punct =',
      'mnemonic call',
      'sym @rt_enter',
      'punct (',
      'reg %0',
      'punct )',
    ])
    expect(coloured('  %trip = icmp ne i64 %guard, 0')).toEqual([
      'reg %trip',
      'punct =',
      'mnemonic icmp',
      'mnemonic ne',
      'reg %guard',
      'punct ,',
      'imm 0',
    ])
    // EVERY PREDICATE THE WRITER PRINTS, not only those the examples reach (the every-example case below).
    for (const predicate of ['eq', 'ne', 'ult', 'ule', 'ugt', 'uge', 'slt', 'sle', 'sgt', 'sge'])
      expect(coloured(`  %c = icmp ${predicate} i64 %a, %b`), predicate).toEqual([
        'reg %c',
        'punct =',
        'mnemonic icmp',
        `mnemonic ${predicate}`,
        'reg %a',
        'punct ,',
        'reg %b',
      ])
    expect(coloured('  br i1 %trip, label %exit, label %cont')).toEqual([
      'mnemonic br',
      'reg %trip',
      'punct ,',
      'sym %exit',
      'punct ,',
      'sym %cont',
    ])
    expect(coloured('  %cmpw = zext i1 %cmp to i64')).toEqual(['reg %cmpw', 'punct =', 'mnemonic zext', 'reg %cmp'])
    expect(coloured('  call void @rt_leave(ptr %0)')).toEqual([
      'mnemonic call',
      'sym @rt_leave',
      'punct (',
      'reg %0',
      'punct )',
    ])
    expect(coloured('  ret i64 0')).toEqual(['mnemonic ret', 'imm 0'])
  })

  it("reads a multiply's overflow call, its extractvalues and its select, whose -1 is one integer", () => {
    expect(coloured('  %mulo = call { i64, i1 } @llvm.umul.with.overflow.i64(i64 %r4.v, i64 %r5.v)')).toEqual([
      'reg %mulo',
      'punct =',
      'mnemonic call',
      'punct {',
      'punct ,',
      'punct }',
      'sym @llvm.umul.with.overflow.i64',
      'punct (',
      'reg %r4.v',
      'punct ,',
      'reg %r5.v',
      'punct )',
    ])
    expect(coloured('  %prod = extractvalue { i64, i1 } %mulo, 0')).toEqual([
      'reg %prod',
      'punct =',
      'mnemonic extractvalue',
      'punct {',
      'punct ,',
      'punct }',
      'reg %mulo',
      'punct ,',
      'imm 0',
    ])
    expect(coloured('  %smul = select i1 %ovf, i64 -1, i64 %prod')).toEqual([
      'reg %smul',
      'punct =',
      'mnemonic select',
      'reg %ovf',
      'punct ,',
      'imm -1',
      'punct ,',
      'reg %prod',
    ])
  })

  it('tells a block named as a type from the type by where it stands, not by its spelling', () => {
    expect(coloured('i64:                                              ; preds = %i1')).toEqual([
      'sym i64',
      'punct :',
      'comment ; preds = %i1',
    ])
    expect(coloured('i1:')).toEqual(['sym i1', 'punct :'])
    expect(coloured('  br i1 %jz, label %i64, label %i1')).toEqual([
      'mnemonic br',
      'reg %jz',
      'punct ,',
      'sym %i64',
      'punct ,',
      'sym %i1',
    ])
    expect(coloured('  store i64 0, ptr %r1, align 8')).toEqual([
      'mnemonic store',
      'imm 0',
      'punct ,',
      'reg %r1',
      'punct ,',
      'imm 8',
    ])
  })
})

const ROOT = new URL('../../../', import.meta.url)
const read = (path: string): Buffer => readFileSync(fileURLToPath(new URL(path, ROOT)))

beforeAll(() => {
  initPkg({ module: read('pkg/redextape_wasm_bg.wasm') })
  initLlvm({ module: read('pkg-llvm/redextape_llvm_wasm_bg.wasm') })
})

function compiled(src: string): Session {
  const { session } = compile(src, 'unary') as { session: Session | null }
  if (session === null) throw new Error(`no session for ${src}`)
  return session
}

/** A bound on the steps of an example's run, far past every example's end, so a run that never ends fails. */
const STEPS = 10_000

/** The opcodes the writer prints at `O0`: the ten the `.ll` snapshots hold. */
const OPCODES = ['alloca', 'store', 'load', 'br', 'call', 'icmp', 'zext', 'extractvalue', 'select', 'ret']

describe.each(EXAMPLES)('example $id', ({ text: src }) => {
  const session = (): Session => compiled(src)
  const stepper = (s: Session): LlvmSession => new LlvmSession(s.clifInput())
  const module = (s: Session): LlvmListing => (stepper(s).program() as LlvmProgram).listing

  it('lays its items and labels out as the text, a label at each `define`, all of which the package names', () => {
    const ir = module(session())
    const rows = llvmRows(ir)
    const drawn: string[] = []
    placeLabels(
      rows.source.listing.length,
      rows.source.labels,
      (name) => drawn.push(ir.lines[Number(name)]?.text ?? `no line ${name}`),
      (i) => drawn.push(rows.source.listing[i] ?? `no item ${i}`),
    )
    expect(drawn).toEqual(ir.lines.map((l) => l.text))
    expect(rows.source.labels.map(([name]) => Number(name))).toEqual(ir.functions.map((f) => f.first_line))
    expect(ir.lines.flatMap((l, n) => (l.text.startsWith('define ') ? [n] : []))).toEqual(
      ir.functions.map((f) => f.first_line),
    )
    expect(rows.lineOf.map((n) => ir.lines[n]?.pc)).toEqual(rows.lineOf.map((_, i) => rows.pcOf(i)))
  })

  it("marks each line with a pc as that pc's, and every rxm instruction has lines, its label first", () => {
    const s = session()
    const ir = module(s)
    const rows = llvmRows(ir)
    const program = s.rxmProgram() as RxmProgram
    expect(program.listing.length, 'precondition: the rxm program has instructions').toBeGreaterThan(0)
    const marked = new Set<number>()
    for (const pc of program.listing.keys()) {
      const ordinals = rows.ordinalsOfPc(pc)
      expect(rows.source.listing[ordinals[0] ?? -1], `pc ${pc}`).toMatch(new RegExp(`^i${pc}:`))
      for (const o of ordinals) {
        expect(rows.pcOf(o), `item ${o} of pc ${pc}`).toBe(pc)
        marked.add(o)
      }
    }
    const withPc = rows.lineOf.flatMap((n, o) => (ir.lines[n]?.pc === null ? [] : [o]))
    expect([...marked].sort((a, b) => a - b)).toEqual(withPc)
  })

  it('stands at each step of its run on an instruction the view can mark, and at its end on the line it stopped on', () => {
    const llvm = stepper(session())
    const ir = (llvm.program() as LlvmProgram).listing
    const rows = llvmRows(ir)
    for (let steps = 0; ; steps += 1) {
      const frame = llvm.state(LLVM_WINDOW) as LlvmState
      const at = `step ${frame.step}`
      const ordinal = rows.ordinalOf(frame.next ?? frame.at)
      expect(ordinal, `${at} stands on an item`).not.toBeNull()
      const text = rows.source.listing[ordinal ?? -1] ?? ''
      expect(
        llvmTokens(text).filter((t) => t.kind === 'mnemonic'),
        `${at}: ${text} is an instruction`,
      ).not.toEqual([])
      expect(rows.pcOf(ordinal ?? -1), `${at}: the frame's pc is its line's`).toBe(frame.pc)
      if (!llvm.step()) break
      expect(steps, 'the run ends').toBeLessThan(STEPS)
    }
    expect((llvm.status() as LlvmStatus).run, 'precondition: the run ended').toBe('Ended')
    expect((llvm.state(LLVM_WINDOW) as LlvmState).next, 'the end reads nothing next').toBeNull()
  })

  /**
   * **THE FIRST GROUP IS AS TALL AS THE PROGRAM'S LARGEST NEED, KNOWN BEFORE IT RUNS**: a step that set one more than
   * its room would move the slots under it.
   */
  it('sets no more temporaries at a step than their room, never shows the runtime pointer, and marks one result', () => {
    const llvm = stepper(session())
    const { listing: ir, temps_room } = llvm.program() as LlvmProgram
    const labels = new Set(ir.functions.map((f) => f.label))
    const most = { temps: 0, last: null as LlvmState | null }
    do {
      const frame = llvm.state(LLVM_WINDOW) as LlvmState
      const view = llvmValues(frame, temps_room, true)
      const names = [...(view.top?.rows ?? []), ...view.rows].map((r) => r.name)
      expect(names, `step ${frame.step}`).not.toContain('%0')
      // THE LAST ROOM HOLDS THE LONGEST: past it the words' ends would move for each character more.
      for (const r of [...(view.top?.rows ?? []), ...view.rows].filter((r) => r.wide !== true))
        expect(r.name.length + 1 + r.text.length, `${r.name} ${r.text}`).toBeLessThanOrEqual(GROUPS_ROOMS.at(-1) ?? 0)
      const wide = [...(view.top?.rows ?? []), ...view.rows].filter((r) => r.wide === true)
      expect(wide.length, `step ${frame.step}: the rows with a line of their own`).toBeLessThanOrEqual(1)
      expect(new Set(names).size, `step ${frame.step}: no name twice`).toBe(names.length)
      for (const f of llvmStack(frame, ir).frames) expect(labels, `step ${frame.step}`).toContain(f.callee)
      most.temps = Math.max(most.temps, view.top?.rows.length ?? 0)
      most.last = frame
      expect(frame.step, 'the run ends').toBeLessThan(STEPS)
    } while (llvm.step())
    expect(most.temps, 'precondition: temporaries set').toBeGreaterThan(0)
    expect(most.temps).toBeLessThanOrEqual(temps_room)
    const end = llvmValues(most.last as LlvmState, temps_room, true)
    expect(end.top?.rows, 'the result stands alone, first, where its mark can take the line').toHaveLength(1)
    expect(end.top?.rows.filter((r) => r.result).map((r) => r.name)).toEqual([most.last?.returned])
  })

  /**
   * **A SETUP TAKEN AS ONE STEP MARKS NO VALUE AS CHANGED**: it made every slot, and the last store of it alone would be
   * a mark on one of them.
   */
  it('is stepped by a view that goes over setups from each one’s first instruction to the block after it, and back', () => {
    const llvm = stepper(session())
    const program = llvm.program() as LlvmProgram
    const ring = new History<LlvmState>(Number.MAX_SAFE_INTEGER)
    const outside: number[] = []
    do {
      const frame = llvm.state(LLVM_WINDOW) as LlvmState
      ring.push(frame, 1)
      if (!frame.in_setup) outside.push(frame.step)
      expect(frame.step, 'the run ends').toBeLessThan(STEPS)
    } while (llvm.step())
    const stops = llvmStops({})
    const rested = [ring.current as LlvmState]
    while (ring.forward(stops)) rested.push(ring.current as LlvmState)
    expect(rested.map((f) => f.step)).toEqual(outside)
    let taken = 0
    for (const [i, after] of rested.entries()) {
      const before = rested[i - 1]
      if (before === undefined || after.step === before.step + 1) continue
      taken += 1
      const setup = setupAt(program, before.next)
      if (setup === null) throw new Error(`step ${before.step} begins no setup`)
      expect(before.next, 'its first instruction, under its label').toBe(setup.first + 1)
      expect(after.step - before.step, 'each of its instructions').toBe(setup.last - setup.first)
      expect(setupAt(program, after.next)).toBeNull()
      const values = llvmValues(after, program.temps_room, false)
      expect(values.rows.length, 'its slots made').toBeGreaterThan(0)
      expect([...(values.top?.rows ?? []), ...values.rows].filter((r) => r.changed)).toEqual([])
    }
    expect(taken, 'a setup for each call').toBeGreaterThan(0)
    const back = [ring.currentStep]
    while (ring.back(stops)) back.push(ring.currentStep)
    expect(back).toEqual(outside.toReversed())
  })

  it("cuts every line into tokens that lose nothing, an instruction's opcode its first word, icmp's its predicate too", () => {
    for (const { text } of module(session()).lines) {
      const tokens = llvmTokens(text)
      expect(tokens.map((t) => t.text).join(''), `${text} loses nothing`).toBe(text)
      const opcodes = tokens.filter((t) => t.kind === 'mnemonic').map((t) => t.text)
      if (!text.startsWith('  ')) {
        expect(opcodes, `${text} is no instruction`).toEqual([])
        continue
      }
      const words = text.match(/(?<![%@#\w."-])[a-z][\w.]*/g) ?? []
      expect(opcodes, text).toEqual(words[0] === 'icmp' ? words.slice(0, 2) : words.slice(0, 1))
      expect(OPCODES, `${text}'s opcode`).toContain(opcodes[0])
    }
  })

  it('reads every value after `label` as a block its own function labels, and no other value as a block', () => {
    // A block's name is its own function's, so a branch is held to that function's blocks: a target only another
    // function names fails. One to another function's `prologue` or `exit` would still pass, since every function
    // has both.
    const groups: ReturnType<typeof llvmTokens>[][] = [[]]
    for (const { text } of module(session()).lines) {
      if (text.startsWith('define ')) groups.push([])
      groups.at(-1)?.push(llvmTokens(text))
    }
    expect(groups.length, 'precondition: the module has a function').toBeGreaterThan(1)
    for (const lines of groups) {
      const labels = new Set(
        lines.filter((t) => t[0]?.kind === 'sym' && t[1]?.text === ':').map((t) => `%${t[0]?.text ?? ''}`),
      )
      if (lines !== groups[0]) expect(labels.size, 'precondition: a function has blocks').toBeGreaterThan(1)
      for (const tokens of lines) {
        tokens.forEach((tok, i) => {
          if (!tok.text.startsWith('%')) return
          const target = tokens[i - 1]?.kind === 'plain' && /\blabel $/.test(tokens[i - 1]?.text ?? '')
          expect(tok.kind, `${tok.text} after ${tokens[i - 1]?.text}`).toBe(target ? 'sym' : 'reg')
          if (target) expect(labels, `${tok.text} names a block of its function`).toContain(tok.text)
        })
      }
    }
  })
})

describe('the tokens of every example', () => {
  /** Every example's lines, as `pkg-llvm/` writes them. */
  const lines = (): string[] =>
    EXAMPLES.flatMap(({ text }) =>
      (new LlvmSession(compiled(text).clifInput()).program() as LlvmProgram).listing.lines.map((l) => l.text),
    )

  it('colours each of the ten opcodes the writer uses, and every icmp predicate the examples reach', () => {
    const opcodes = new Set<string>()
    const predicates = new Set<string>()
    for (const text of lines()) {
      const [opcode, predicate] = llvmTokens(text).filter((t) => t.kind === 'mnemonic')
      if (opcode !== undefined) opcodes.add(opcode.text)
      if (predicate !== undefined) predicates.add(predicate.text)
    }
    expect([...opcodes].sort()).toEqual([...OPCODES].sort())
    expect([...predicates].sort()).toEqual(['eq', 'ne', 'sge', 'sgt', 'sle', 'slt', 'ugt'])
  })

  it('leaves plain only the words this list names, so a form new to the writer shows up here', () => {
    const plain = new Set<string>()
    for (const text of lines()) {
      for (const t of llvmTokens(text))
        if (t.kind === 'plain') for (const w of t.text.split(/\s+/)) if (w !== '') plain.add(w)
    }
    expect([...plain].sort()).toEqual([
      '"e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"',
      '"redextape"',
      '"x86_64-unknown-linux-gnu"',
      '#0',
      'align',
      'attributes',
      'datalayout',
      'declare',
      'define',
      'i1',
      'i64',
      'label',
      'memory',
      'nocallback',
      'nocreateundeforpoison',
      'nofree',
      'none',
      'nosync',
      'nounwind',
      'private',
      'ptr',
      'source_filename',
      'speculatable',
      'target',
      'to',
      'triple',
      'void',
      'willreturn',
    ])
  })
})
