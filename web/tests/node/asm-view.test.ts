import { describe, expect, it } from 'vitest'
import type { AsmHeapWindow } from '../../bindings/AsmHeapWindow'
import type { McListing } from '../../bindings/McListing'
import { REG_NAMES, type RegName } from '../../src/asm-exec'
import {
  ASM_COPY,
  ASM_VALUE_ROOM,
  type AsmCompiled,
  type AsmConfig,
  type AsmExecError,
  type AsmState,
  asmConfigEqual,
  asmFlags,
  asmHeap,
  asmNotice,
  asmStack,
  asmValues,
  DEFAULT_ASM_CONFIG,
  formatFlags,
  formatHex64,
  formatRtNote,
  formatRtTitle,
} from '../../src/asm-view'

function zeroRegs(overrides: Partial<Record<RegName, bigint>> = {}): Record<RegName, bigint> {
  const regs = {} as Record<RegName, bigint>
  for (const name of REG_NAMES) regs[name] = overrides[name] ?? 0n
  return regs
}

function sampleHeap(overrides: Partial<AsmHeapWindow> = {}): AsmHeapWindow {
  return {
    heap_len: 3,
    cells: [
      { cell: 3, head: { word: '10', tag: 'Value' }, tail: { word: '2', tag: 'List' } },
      { cell: 2, head: { word: '20', tag: 'Value' }, tail: { word: '1', tag: 'List' } },
      { cell: 1, head: { word: '30', tag: 'Value' }, tail: { word: '0', tag: 'List' } },
    ],
    box_len: 1,
    boxes: [{ handle: 1, content: { word: '99', tag: 'Value' } }],
    result: { shown: [3, 2], len: 2 },
    ...overrides,
  }
}

function sampleState(overrides: Partial<AsmState> = {}): AsmState {
  return {
    step: 5,
    func: 0,
    offset: 0x10,
    next: 2,
    followRow: 2,
    pc: 4,
    regs: zeroRegs({ rax: 15n, rbx: 3n, rsp: 0x7000_0000n, rip: 0x401010n }),
    flags: 0x0040,
    changedRegs: ['rax'],
    depth: 0,
    stack: [],
    heap: sampleHeap(),
    rtNote: null,
    returned: null,
    fault: null,
    error: null,
    ...overrides,
  }
}

const SAMPLE_LISTING: McListing = {
  target: 'x86-64',
  functions: [
    { name: 'u0:11', label: '$main', size: 32, first_row: 0 },
    { name: 'u0:12', label: 'sum_to.0', size: 64, first_row: 3 },
  ],
  rows: [],
}

describe('config and formatting helpers', () => {
  it('checks AsmConfig equality across nulls and fields', () => {
    const base: AsmConfig = { ...DEFAULT_ASM_CONFIG }
    expect(asmConfigEqual(null, null)).toBe(true)
    expect(asmConfigEqual(base, null)).toBe(false)
    expect(asmConfigEqual(null, base)).toBe(false)
    expect(asmConfigEqual(base, { emitter: 'clif', target: 'x86-64', listing: 'as-built' })).toBe(true)
    expect(asmConfigEqual(base, { ...base, emitter: 'llvm' })).toBe(false)
    expect(asmConfigEqual(base, { ...base, target: 'arm64' })).toBe(false)
    expect(asmConfigEqual(base, { ...base, listing: 'optimized' })).toBe(false)
    expect(ASM_VALUE_ROOM).toBe(23)
  })

  it('formats 64-bit unsigned hex values with clamping for negative and >64-bit values', () => {
    expect(formatHex64(0n)).toBe('0x0000000000000000')
    expect(formatHex64(0xffffffffffffffffn)).toBe('0xffffffffffffffff')
    expect(formatHex64(-1n)).toBe('0xffffffffffffffff')
    expect(formatHex64(0x1_0000_0000_0000_002an)).toBe('0x000000000000002a')
  })

  it('formats x86-64 RFLAGS CF, ZF, SF, OF bits', () => {
    expect(formatFlags(0x08c1)).toBe('CF=1 ZF=1 SF=1 OF=1')
    expect(formatFlags(0)).toBe('CF=0 ZF=0 SF=0 OF=0')
    expect(formatFlags(1 << 0)).toBe('CF=1 ZF=0 SF=0 OF=0')
    expect(formatFlags(1 << 6)).toBe('CF=0 ZF=1 SF=0 OF=0')
    expect(formatFlags(1 << 7)).toBe('CF=0 ZF=0 SF=1 OF=0')
    expect(formatFlags(1 << 11)).toBe('CF=0 ZF=0 SF=0 OF=1')
  })

  it('builds structured flag chips with changed detection and tooltips', () => {
    expect(asmFlags(0x0041, 0x0001)).toEqual([
      { name: 'CF', set: true, changed: false, title: 'Carry flag (CF = 1)' },
      { name: 'ZF', set: true, changed: true, title: 'Zero flag (ZF = 1)' },
      { name: 'SF', set: false, changed: false, title: 'Sign flag (SF = 0)' },
      { name: 'OF', set: false, changed: false, title: 'Overflow flag (OF = 0)' },
    ])
    expect(asmFlags(0, null).every((f) => !f.set && !f.changed)).toBe(true)
  })

  it('formats runtime call notes and redextape-native-rt tooltips', () => {
    expect(formatRtNote({ symbol: 'rt_tick', returnsWord: true, retVal: 0n })).toBe('rt_tick() → 0')
    expect(formatRtNote({ symbol: 'rt_leave', returnsWord: false, retVal: null })).toBe('rt_leave()')
    expect(formatRtTitle('rt_enter')).toBe('redextape-native-rt runtime call: enter call frame')
    expect(formatRtTitle('rt_trap')).toBe('redextape-native-rt runtime call: latch runtime fault')
    expect(formatRtTitle('rt_unknown')).toBe('redextape-native-rt runtime call')
  })
})

describe('asmValues', () => {
  it('emits all 17 registers as raw 64-bit hex, excluding rip from changed marks by default', () => {
    const state = sampleState({
      changedRegs: ['rcx', 'rsp', 'rip'],
      flags: 0x08c1,
      rtNote: { symbol: 'rt_tick', returnsWord: true, retVal: 0n },
    })
    const view = asmValues(state, false)

    expect(view.rows.map((r) => r.name)).toEqual([...REG_NAMES])
    expect(view.rows).toHaveLength(17)
    for (const row of view.rows) {
      expect(row.text).toMatch(/^0x[0-9a-f]{16}$/)
      expect(row.unwritten).toBe(false)
      expect(row.result).toBe(false)
      expect(row.regs).toBeUndefined()
    }
    expect(view.rows.filter((r) => r.changed).map((r) => r.name)).toEqual(['rcx', 'rsp'])
    expect(view.rows.find((r) => r.name === 'rcx')?.says).toEqual(['changed by the last instruction'])
    expect(view.rows.find((r) => r.name === 'rip')?.says).toEqual([])
    expect(view.rows.find((r) => r.name === 'rax')?.says).toEqual([])
    expect(view.notes).toEqual([])

    const withRip = asmValues(state, false, true)
    expect(withRip.rows.filter((r) => r.changed).map((r) => r.name)).toEqual(['rcx', 'rsp', 'rip'])
    expect(withRip.rows.find((r) => r.name === 'rip')?.says).toEqual(['changed by the last instruction'])
  })

  it('marks rax as result and moves it first when result is true', () => {
    const state = sampleState({
      regs: zeroRegs({ rax: 15n, rdx: 9n }),
      changedRegs: ['rax'],
    })
    const view = asmValues(state, true)

    expect(view.rows[0]).toEqual({
      name: 'rax',
      text: '0x000000000000000f',
      changed: true,
      unwritten: false,
      result: true,
      says: ['changed by the last instruction'],
    })
    expect(view.rows.filter((r) => r.result)).toHaveLength(1)
    expect(view.notes).toEqual([])
  })
})

describe('asmStack', () => {
  it('includes $main root at bottom when running at depth 0', () => {
    const view = asmStack(sampleState({ depth: 0, stack: [] }), SAMPLE_LISTING)
    expect(view).toEqual({
      count: '1 frame',
      frames: [{ callee: 'u0:11 $main', ret: '', saved: '' }],
      notes: [],
    })
  })

  it('puts nested stack frames newest-first above $main and notes hidden frames', () => {
    const state = sampleState({
      depth: 4,
      stack: [
        { func: 1, label: 'sum_to.0', returnOffset: 0x3a, callerRbp: 0x7000_0100n },
        { func: 9, label: 'helper.0', returnOffset: 0x12, callerRbp: 0x7000_0140n },
      ],
    })
    const view = asmStack(state, SAMPLE_LISTING)
    expect(view).toEqual({
      count: '5 frames',
      frames: [
        { callee: 'u0:12 sum_to.0', ret: '003a', saved: 'rbp 0x0000000070000100' },
        { callee: 'helper.0', ret: '0012', saved: 'rbp 0x0000000070000140' },
        { callee: 'u0:11 $main', ret: '', saved: '' },
      ],
      notes: ['+2 more'],
    })
  })

  it('shows 0 frames when halted with a returned value', () => {
    const view = asmStack(
      sampleState({ next: null, returned: { Value: { text: '15' } }, depth: 0, stack: [] }),
      SAMPLE_LISTING,
    )
    expect(view).toEqual({ count: '0 frames', frames: [], notes: [] })
  })

  it('falls back to $main when listing has no function 0 and keeps frame on fault', () => {
    const emptyListing: McListing = { target: 'x86-64', functions: [], rows: [] }
    const view = asmStack(sampleState({ next: null, fault: 'head of empty list' }), emptyListing)
    expect(view).toEqual({
      count: '1 frame',
      frames: [{ callee: '$main', ret: '', saved: '' }],
      notes: [],
    })
  })
})

describe('asmHeap', () => {
  it('delegates to heapView with empty back-refs and optional result highlight', () => {
    const state = sampleState()
    const running = asmHeap(state, false)
    expect(running.count).toBe('3 cells · 1 box')
    expect(running.items).toEqual([
      { kind: 'line', lead: '#3', body: '10 → #2', refs: [], result: false },
      { kind: 'line', lead: '#2', body: '20 → #1', refs: [], result: false },
      { kind: 'line', lead: '#1', body: '30 → nil', refs: [], result: false },
      { kind: 'line', lead: 'box #1', body: '99', refs: [], result: false },
    ])

    const halted = asmHeap(state, true)
    expect(halted.items.map((item) => (item.kind === 'line' ? item.result : null))).toEqual([true, true, false, false])
  })
})

describe('asmNotice', () => {
  const x86Compiled: AsmCompiled = {
    kind: 'listing',
    listing: SAMPLE_LISTING,
    config: DEFAULT_ASM_CONFIG,
    executable: true,
  }
  const arm64Compiled: AsmCompiled = {
    kind: 'listing',
    listing: { ...SAMPLE_LISTING, target: 'arm64' },
    config: { ...DEFAULT_ASM_CONFIG, target: 'arm64' },
    executable: false,
  }
  const declined: AsmCompiled = {
    kind: 'error',
    error: 'jump tables unsupported',
    config: DEFAULT_ASM_CONFIG,
  }
  const execErr: AsmExecError = {
    message: 'Blink signal SIGILL (code 0) at u0:11 ($main)+0x0000 [0f0b]',
    func: 0,
    offset: 0,
    bytesHex: '0f0b',
  }

  it('handles loading, failed, rxmReason, declined, arm64, frameError, and normal running', () => {
    expect(asmNotice('loading', null, '', null, null)).toEqual({
      key: 'loading',
      text: ASM_COPY.loading,
      retry: false,
      isError: false,
    })

    const failedWithMsg = asmNotice('failed', null, '', 'network timeout', null)
    expect(failedWithMsg?.retry).toBe(true)
    expect(failedWithMsg?.isError).toBe(false)
    expect(failedWithMsg?.text).toContain('network timeout')
    expect(failedWithMsg?.text).toContain(ASM_COPY.failed)

    expect(asmNotice('failed', null, '', null, null)).toMatchObject({
      text: ASM_COPY.failed,
      retry: true,
      isError: false,
    })

    expect(asmNotice('ready', null, 'not compiled', null, null)).toBeNull()

    const decNotice = asmNotice('ready', declined, '', null, null)
    expect(decNotice?.retry).toBe(false)
    expect(decNotice?.isError).toBe(false)
    expect(decNotice?.text).toContain('jump tables unsupported')

    expect(asmNotice('ready', arm64Compiled, '', null, null)).toEqual({
      key: 'arm64',
      text: ASM_COPY.arm64Notice,
      retry: false,
      isError: false,
    })

    const errNotice = asmNotice('ready', x86Compiled, '', null, execErr)
    expect(errNotice?.isError).toBe(true)
    expect(errNotice?.retry).toBe(false)
    expect(errNotice?.text).toContain(execErr.message)

    expect(asmNotice('ready', x86Compiled, '', null, null)).toBeNull()
  })
})
