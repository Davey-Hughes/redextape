import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it } from 'vitest'
import { compile, initSync as initPkg, type Session } from '../../../pkg/redextape_wasm.js'
import { initSync as initLlvm, llvmIr } from '../../../pkg-llvm/redextape_llvm_wasm.js'
import { EXAMPLES } from '../../src/examples'
import { placeLabels } from '../../src/label-rows'
import {
  LLVM_COPY,
  type LlvmAnswer,
  llvmHeldRows,
  llvmMarks,
  llvmNotice,
  llvmRows,
  llvmTokens,
} from '../../src/llvm-view'
import { RXM_WINDOW } from '../../src/protocol'
import type { LlvmLine, LlvmListing, RxmProgram, RxmState } from '../../src/types'

/**
 * **THE LLVM VIEW'S ROWS, THE LINES OF A PC AND THE BLOCK IT FOLLOWS, AND ITS WORDS, FIRST ON A MODULE WRITTEN HERE
 * AND THEN ON EVERY EXAMPLE'S, AS `pkg-llvm/` WRITES IT FROM `pkg/`'s `clifInput()`.** The examples are where the view
 * meets the pcs a run stands on, so each is stepped through `pkg/`'s rxm leg and every pc it stands on must have its
 * lines.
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

  it("follows a pc's own block, from its first item to the last before another line, and not its `cont` block", () => {
    const rows = llvmRows(MODULE)
    expect(rows.followOf(0)).toEqual({ first: 4, last: 6 })
    expect(rows.followOf(1)).toEqual({ first: 12, last: 13 })
    expect(rows.followOf(9)).toBeNull()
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
    expect(rows.followOf(0)).toBeNull()
  })
})

describe('what the listing marks at a frame', () => {
  it('marks every item of the pc about to run current, `cont` items too, and follows its `i<pc>` block alone', () => {
    const rows = llvmRows(MODULE)
    expect(llvmMarks(rows, 0, 1)).toEqual({ next: 4, follow: 4, last: 6, current: [4, 5, 6, 9, 10] })
  })

  it('marks nothing once the run has ended, and follows the block of the pc it stopped on', () => {
    const rows = llvmRows(MODULE)
    expect(llvmMarks(rows, null, 1)).toEqual({ next: null, follow: 12, last: 13, current: [] })
  })

  it('follows nothing for a pc with no line, and marks nothing for a next with none', () => {
    const rows = llvmRows(MODULE)
    expect(llvmMarks(rows, null, 9)).toEqual({ next: null, follow: null, last: null, current: [] })
    expect(llvmMarks(rows, 9, 0)).toEqual({ next: null, follow: null, last: null, current: [] })
  })
})

/**
 * A module held across a recompile (LLVM IR view design §4, *Across a recompile*): its rows are listed, dimmed, while
 * the rxm leg's frames, a pin and the running focus are the new program's, whose pcs name lines of another module.
 */
describe('what a module held across a recompile marks', () => {
  it('lists the same items and labels, and marks, follows and links nothing at any frame', () => {
    const rows = llvmRows(MODULE)
    const held = llvmHeldRows(rows)
    expect(held.source).toBe(rows.source)
    expect(held.lineOf).toBe(rows.lineOf)
    const frames = [
      [0, 1],
      [null, 1],
      [1, 0],
    ] as const
    for (const [next, pc] of frames) {
      expect(llvmMarks(rows, next, pc).follow, `precondition: the module itself marks pc ${pc}`).not.toBeNull()
      expect(llvmMarks(held, next, pc)).toEqual({ next: null, follow: null, last: null, current: [] })
    }
    expect(rows.ordinalsOfPc(0), 'precondition: pc 0 has items').not.toEqual([])
    expect(
      [0, 1].map((pc) => held.ordinalsOfPc(pc)),
      'a pin or the focus marks no item',
    ).toEqual([[], []])
    const items = rows.source.listing.map((_, ordinal) => ordinal)
    expect(
      items.map((o) => rows.pcOf(o)).filter((pc) => pc !== null),
      'precondition: the module itself has items of pcs',
    ).not.toEqual([])
    expect(
      items.map((o) => held.pcOf(o)).filter((pc) => pc !== null),
      'a press on an item pins no pc, and so clears the pin',
    ).toEqual([])
  })
})

describe('what the view says while it has no rows', () => {
  const ir: LlvmAnswer = { ir: MODULE }

  it('says nothing over the rows, or while the leg cannot run', () => {
    expect(llvmNotice('ready', ir, '')).toBeNull()
    expect(
      llvmNotice('ready', { held: MODULE }, ''),
      'nor over a held module, whose view lays its own words over its lines',
    ).toBeNull()
    expect(llvmNotice('loading', null, 'not compiled')).toBeNull()
    expect(llvmNotice('failed', null, 'not compiled')).toBeNull()
  })

  it("gives the writer's refusal in its words, and a trap as the package's", () => {
    expect(llvmNotice('ready', { declined: 'it has no main' }, '')).toEqual({
      kind: 'declined',
      text: 'it has no main',
    })
    expect(llvmNotice('ready', { trapped: 'unreachable' }, '')).toEqual({ kind: 'trapped' })
  })

  it('gives an answer already received before the leg says it cannot run', () => {
    expect(llvmNotice('ready', { declined: 'it has no main' }, 'not compiled')).toEqual({
      kind: 'declined',
      text: 'it has no main',
    })
  })

  it('says the package loads, failed to, or is in and writing, while there is no answer', () => {
    expect(llvmNotice('idle', null, '')).toEqual({ kind: 'loading' })
    expect(llvmNotice('loading', null, '')).toEqual({ kind: 'loading' })
    expect(llvmNotice('failed', null, '')).toEqual({ kind: 'failed' })
    expect(llvmNotice('ready', null, '')).toEqual({ kind: 'writing' })
  })

  it('names itself llvm, as its toggle does, and puts the reason after a colon', () => {
    expect(LLVM_COPY).toEqual({
      loading: 'Loading llvm…',
      writing: 'Writing llvm…',
      failed: 'llvm could not be loaded.',
      retry: 'Retry',
      retryName: 'Retry loading llvm',
      declined: expect.any(Function),
      trapped: 'llvm could not be written: the package stopped with an error.',
      steps: expect.any(String),
    })
    expect(LLVM_COPY.declined('the reason')).toBe('No llvm for this program: the reason')
  })

  /**
   * **A STEP IS ONE RXM INSTRUCTION, ITS BLOCK AND ITS `cont` OR `trap` BLOCKS** (`llvmMarks`): the description says
   * so, ties the filled label to the instruction about to run, since the words *runs next* are for a screen reader
   * alone, and says the underline is a part of the source's other instructions, with no word that every one of them has
   * run or that a line is a step of its own.
   */
  it('says that a step is one rxm instruction, what is filled and what is underlined', () => {
    const steps = LLVM_COPY.steps
    expect(steps).toMatch(/\ba step runs one rxm instruction, not one line\b/i)
    expect(steps).toMatch(/\bcont or trap block/)
    expect(steps).toMatch(/the instruction about to run has its label filled and its lines tinted/i)
    expect(steps).toMatch(
      /the underlined labels are those of the other rxm instructions written for the same part of the source/,
    )
    expect(steps, 'a sighted reader sees no words runs next').not.toMatch(/reads runs next/i)
    expect(steps).not.toMatch(/each line|every line is|have run|has run|already|register|heap|stack/i)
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

/** A bound on the steps of an example's rxm run, far past every example's end, so a run that never ends fails. */
const STEPS = 10_000

/** The opcodes the writer prints at `O0`: the ten the `.ll` snapshots hold. */
const OPCODES = ['alloca', 'store', 'load', 'br', 'call', 'icmp', 'zext', 'extractvalue', 'select', 'ret']

describe.each(EXAMPLES)('example $id', ({ text: src }) => {
  const session = (): Session => compiled(src)
  const module = (s: Session): LlvmListing => llvmIr(s.clifInput()) as LlvmListing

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

  it("marks each line with a pc as that pc's, and follows each instruction's own `i<pc>` block whole", () => {
    const s = session()
    const ir = module(s)
    const rows = llvmRows(ir)
    const program = s.rxmProgram() as RxmProgram
    expect(program.listing.length, 'precondition: the rxm program has instructions').toBeGreaterThan(0)
    const marked = new Set<number>()
    for (const pc of program.listing.keys()) {
      const ordinals = rows.ordinalsOfPc(pc)
      for (const o of ordinals) {
        expect(rows.pcOf(o), `item ${o} of pc ${pc}`).toBe(pc)
        marked.add(o)
      }
      const follow = rows.followOf(pc)
      expect(follow, `pc ${pc} has a block`).not.toBeNull()
      if (follow === null) continue
      expect(ir.lines[rows.lineOf[follow.first] ?? -1]?.text).toMatch(new RegExp(`^i${pc}:`))
      for (let o = follow.first; o <= follow.last; o += 1) expect(rows.pcOf(o)).toBe(pc)
      expect(rows.pcOf(follow.last + 1), `the item after pc ${pc}'s block`).not.toBe(pc)
      expect(ordinals.slice(0, follow.last - follow.first + 1)).toEqual(
        Array.from({ length: follow.last - follow.first + 1 }, (_, i) => follow.first + i),
      )
    }
    const withPc = rows.lineOf.flatMap((n, o) => (ir.lines[n]?.pc === null ? [] : [o]))
    expect([...marked].sort((a, b) => a - b)).toEqual(withPc)
  })

  it('marks and follows each step of its run as the view draws it, and its end unmarked at its halt', () => {
    const s = session()
    const rows = llvmRows(module(s))
    let split = 0
    for (let steps = 0; ; steps += 1) {
      const frame = s.rxmState(RXM_WINDOW) as RxmState
      const marks = llvmMarks(rows, frame.next, frame.pc)
      const at = `step ${frame.step}`
      expect(marks.follow, `${at} follows a block`).not.toBeNull()
      const { follow, last } = marks as { follow: number; last: number }
      if (frame.next === null) {
        expect(marks.next, `${at}: the end reads nothing next`).toBeNull()
        expect(marks.current, `${at}: the end marks nothing`).toEqual([])
        expect(rows.pcOf(follow), `${at}: the end follows the pc it stopped on`).toBe(frame.pc)
      } else {
        expect(marks.next, `${at}: the i<pc> item reads runs next`).toBe(follow)
        expect(marks.current, `${at}: every item of next`).toEqual(rows.ordinalsOfPc(frame.next))
        expect(rows.pcOf(follow), `${at}: follows next`).toBe(frame.next)
        if (marks.current.some((o) => o > last)) split += 1
      }
      if (!s.stepRxm()) break
      expect(steps, 'the run ends').toBeLessThan(STEPS)
    }
    expect((s.rxmState(RXM_WINDOW) as RxmState).next, 'precondition: the last frame is the end').toBeNull()
    // EVERY EXAMPLE BUT ARITHMETIC, WHOSE MODULE HAS NO `cont` BLOCK, STANDS ON ONE, so the marks reach past a block.
    const splitPcs = [...new Set(rows.lineOf.map((_, o) => rows.pcOf(o)))].filter((p) => {
      const block = p === null ? null : rows.followOf(p)
      return p !== null && block !== null && rows.ordinalsOfPc(p).some((o) => o > block.last)
    })
    if (splitPcs.length > 0) expect(split, 'precondition: a step marks items past its block').toBeGreaterThan(0)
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

  it('has lines for every pc its rxm run stands on to its halt, and a block for each instruction about to run', () => {
    const s = session()
    const rows = llvmRows(module(s))
    const status = s.rxmStatus() as { available: boolean }
    expect(status.available, 'precondition: the rxm leg runs').toBe(true)
    let steps = 0
    for (;;) {
      const frame = s.rxmState(RXM_WINDOW) as RxmState
      expect(rows.ordinalsOfPc(frame.pc), `step ${frame.step} at pc ${frame.pc}`).not.toEqual([])
      if (frame.next !== null) expect(rows.followOf(frame.next), `step ${frame.step}`).not.toBeNull()
      if (!s.stepRxm()) break
      steps += 1
      expect(steps, 'the run ends').toBeLessThan(STEPS)
    }
    expect(steps, 'precondition: the run stepped').toBeGreaterThan(0)
    expect((s.rxmStatus() as { run: unknown }).run, 'precondition: the run ended').toBe('Ended')
  })
})

describe('the tokens of every example', () => {
  /** Every example's lines, as `pkg-llvm/` writes them. */
  const lines = (): string[] =>
    EXAMPLES.flatMap(({ text }) => (llvmIr(compiled(text).clifInput()) as LlvmListing).lines.map((l) => l.text))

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
