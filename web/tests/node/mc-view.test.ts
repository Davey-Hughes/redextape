import { describe, expect, it } from 'vitest'
import { mcFunctionLine, mcLine, mcOffset, mcRows } from '../../src/mc-view'
import type { McListing, McRow } from '../../src/types'

const inst = (offset: number, pc: number | null, text: string, more: Partial<McRow> = {}): McRow => ({
  kind: 'Inst',
  function: 0,
  offset,
  bytes: '4889e5',
  pc,
  text,
  intel: null,
  callee: null,
  ...more,
})

const CODE: McListing = {
  target: 'x86-64',
  functions: [
    { name: 'u0:11', label: '$main', size: 8, first_row: 0 },
    { name: 'u0:12', label: 'fact.0', size: 1, first_row: 4 },
  ],
  rows: [
    { ...inst(0, null, ''), kind: 'Function', bytes: '' },
    inst(0, null, 'pushq %rbp', { intel: 'push rbp' }),
    inst(1, 3, 'callq 0x6', { callee: 'u0:12 fact.0', intel: 'call 0x6' }),
    { ...inst(0, null, ''), kind: 'Blank', function: 1, bytes: '' },
    { ...inst(0, null, ''), kind: 'Function', function: 1, bytes: '' },
    inst(0, 3, 'retq', { function: 1, intel: 'ret' }),
  ],
}

describe('the machine code rows', () => {
  it('makes the Inst rows instructions and every other row a label before the next', () => {
    const rows = mcRows(CODE)
    expect(rows.source.listing).toEqual(['pushq %rbp', 'callq 0x6', 'retq'])
    expect(rows.source.labels).toEqual([
      ['0', 0],
      ['3', 2],
      ['4', 2],
    ])
    expect(rows.rowOf).toEqual([1, 2, 5])
  })

  it('finds every machine instruction of a pc, in listing order, and none of a pc it lacks', () => {
    const rows = mcRows(CODE)
    expect(rows.ordinalsOfPc(3)).toEqual([1, 2])
    expect(rows.ordinalsOfPc(9)).toEqual([])
  })

  it('reads an instruction in the syntax asked for, an arm64 one in its one syntax', () => {
    const row = CODE.rows[2] as McRow
    expect(mcLine(row, 'att', false)).toEqual({
      offset: '0001',
      pc: 'pc3',
      bytes: '',
      text: 'callq 0x6',
      callee: '; u0:12 fact.0',
    })
    expect(mcLine(row, 'intel', true)).toMatchObject({ text: 'call 0x6', bytes: '48 89 e5' })
    expect(mcLine(inst(0, null, 'ret'), 'intel', false)).toMatchObject({ text: 'ret', pc: '', callee: '' })
  })

  it('names a function as the call stack does, with its size', () => {
    expect(mcFunctionLine(CODE, 0)).toBe('u0:11 $main  8 bytes')
    expect(mcFunctionLine(CODE, 1)).toBe('u0:12 fact.0  1 byte')
    expect(mcFunctionLine(CODE, 2)).toBe('')
  })

  it('pads an offset to four hex digits', () => {
    expect(mcOffset(0x1a)).toBe('001a')
    expect(mcOffset(0x12345)).toBe('12345')
  })
})
