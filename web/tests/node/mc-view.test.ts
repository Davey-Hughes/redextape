import { describe, expect, it } from 'vitest'
import {
  type AsmToken,
  asmTokens,
  mcFunctionLine,
  mcLine,
  mcListingMetrics,
  mcOffset,
  mcRows,
  splitAsm,
} from '../../src/mc-view'
import type { McListing, McRow, McTarget } from '../../src/types'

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
      mnemonic: 'callq',
      operands: '0x6',
      callee: '; u0:12 fact.0',
    })
    expect(mcLine(row, 'intel', true)).toMatchObject({
      text: 'call 0x6',
      mnemonic: 'call',
      operands: '0x6',
      bytes: '48 89 e5',
    })
    expect(mcLine(inst(0, null, 'ret'), 'intel', false)).toMatchObject({
      text: 'ret',
      mnemonic: 'ret',
      operands: '',
      pc: '',
      callee: '',
    })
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

  it('splits an instruction or directive into mnemonic and operands', () => {
    expect(splitAsm('movabsq $0x0, %rcx')).toEqual({ mnemonic: 'movabsq', operands: '$0x0, %rcx' })
    expect(splitAsm('retq')).toEqual({ mnemonic: 'retq', operands: '' })
    expect(splitAsm('.quad 0x0')).toEqual({ mnemonic: '.quad', operands: '0x0' })
    expect(splitAsm('db 5 dup (0)')).toEqual({ mnemonic: 'db', operands: '5 dup (0)' })
    expect(splitAsm('  movq   %rsp, %rbp')).toEqual({ mnemonic: 'movq', operands: '%rsp, %rbp' })
    expect(splitAsm('')).toEqual({ mnemonic: '', operands: '' })
  })

  it('tokenises x86-64 AT&T, x86-64 Intel, and arm64 operands losslessly', () => {
    const cases: {
      readonly target: McTarget
      readonly syntax: 'att' | 'intel'
      readonly operands: string
      readonly expected: readonly AsmToken[]
    }[] = [
      {
        target: 'x86-64',
        syntax: 'att',
        operands: '$0x0, %rcx',
        expected: [
          { kind: 'punct', text: '$' },
          { kind: 'imm', text: '0x0' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: '%rcx' },
        ],
      },
      {
        target: 'x86-64',
        syntax: 'att',
        operands: '0x10(%rsp), %r12d',
        expected: [
          { kind: 'imm', text: '0x10' },
          { kind: 'punct', text: '(' },
          { kind: 'reg', text: '%rsp' },
          { kind: 'punct', text: ')' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: '%r12d' },
        ],
      },
      {
        target: 'x86-64',
        syntax: 'att',
        operands: '0x00a8(%rip), %rax',
        expected: [
          { kind: 'imm', text: '0x00a8' },
          { kind: 'punct', text: '(' },
          { kind: 'reg', text: '%rip' },
          { kind: 'punct', text: ')' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: '%rax' },
        ],
      },
      {
        target: 'x86-64',
        syntax: 'att',
        operands: '*%rcx',
        expected: [
          { kind: 'punct', text: '*' },
          { kind: 'reg', text: '%rcx' },
        ],
      },
      {
        target: 'x86-64',
        syntax: 'att',
        operands: '0x0067',
        expected: [{ kind: 'imm', text: '0x0067' }],
      },
      {
        target: 'x86-64',
        syntax: 'att',
        operands: 'sum_to.0',
        expected: [{ kind: 'sym', text: 'sum_to.0' }],
      },
      {
        target: 'x86-64',
        syntax: 'att',
        operands: '$apply1.0',
        expected: [{ kind: 'sym', text: '$apply1.0' }],
      },
      {
        target: 'x86-64',
        syntax: 'att',
        operands: '-0x8(%rbp), %rax',
        expected: [
          { kind: 'imm', text: '-0x8' },
          { kind: 'punct', text: '(' },
          { kind: 'reg', text: '%rbp' },
          { kind: 'punct', text: ')' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: '%rax' },
        ],
      },
      {
        target: 'x86-64',
        syntax: 'intel',
        operands: 'rax, [rip+0x00a8]',
        expected: [
          { kind: 'reg', text: 'rax' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'punct', text: '[' },
          { kind: 'reg', text: 'rip' },
          { kind: 'punct', text: '+' },
          { kind: 'imm', text: '0x00a8' },
          { kind: 'punct', text: ']' },
        ],
      },
      {
        target: 'x86-64',
        syntax: 'intel',
        operands: '[rsp-0x8], r12d',
        expected: [
          { kind: 'punct', text: '[' },
          { kind: 'reg', text: 'rsp' },
          { kind: 'punct', text: '-' },
          { kind: 'imm', text: '0x8' },
          { kind: 'punct', text: ']' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: 'r12d' },
        ],
      },
      {
        target: 'x86-64',
        syntax: 'intel',
        operands: 'rcx, 0x20',
        expected: [
          { kind: 'reg', text: 'rcx' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'imm', text: '0x20' },
        ],
      },
      {
        target: 'x86-64',
        syntax: 'intel',
        operands: 'al, 0x0',
        expected: [
          { kind: 'reg', text: 'al' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'imm', text: '0x0' },
        ],
      },
      {
        target: 'x86-64',
        syntax: 'intel',
        operands: '0x0067',
        expected: [{ kind: 'imm', text: '0x0067' }],
      },
      {
        target: 'x86-64',
        syntax: 'intel',
        operands: 'sum_to.0',
        expected: [{ kind: 'sym', text: 'sum_to.0' }],
      },
      {
        target: 'x86-64',
        syntax: 'intel',
        operands: '5 dup (0)',
        expected: [
          { kind: 'imm', text: '5' },
          { kind: 'plain', text: ' dup ' },
          { kind: 'punct', text: '(' },
          { kind: 'imm', text: '0' },
          { kind: 'punct', text: ')' },
        ],
      },
      {
        target: 'arm64',
        syntax: 'att',
        operands: 'x0, #0x5',
        expected: [
          { kind: 'reg', text: 'x0' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'punct', text: '#' },
          { kind: 'imm', text: '0x5' },
        ],
      },
      {
        target: 'arm64',
        syntax: 'intel',
        operands: 'x19, x20, [sp, #-0x10]!',
        expected: [
          { kind: 'reg', text: 'x19' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: 'x20' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'punct', text: '[' },
          { kind: 'reg', text: 'sp' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'punct', text: '#' },
          { kind: 'imm', text: '-0x10' },
          { kind: 'punct', text: ']' },
          { kind: 'punct', text: '!' },
        ],
      },
      {
        target: 'arm64',
        syntax: 'att',
        operands: 'w0, x30, w30, xzr, wzr, lr, fp',
        expected: [
          { kind: 'reg', text: 'w0' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: 'x30' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: 'w30' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: 'xzr' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: 'wzr' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: 'lr' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: 'fp' },
        ],
      },
      {
        target: 'arm64',
        syntax: 'att',
        operands: 'x11, 0x0024',
        expected: [
          { kind: 'reg', text: 'x11' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'imm', text: '0x0024' },
        ],
      },
      {
        target: 'arm64',
        syntax: 'att',
        operands: 'sum_to.0',
        expected: [{ kind: 'sym', text: 'sum_to.0' }],
      },
      {
        target: 'arm64',
        syntax: 'att',
        operands: 'x0, x0, x1, hs',
        expected: [
          { kind: 'reg', text: 'x0' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: 'x0' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' ' },
          { kind: 'reg', text: 'x1' },
          { kind: 'punct', text: ',' },
          { kind: 'plain', text: ' hs' },
        ],
      },
      {
        target: 'x86-64',
        syntax: 'att',
        operands: '',
        expected: [],
      },
      {
        target: 'x86-64',
        syntax: 'intel',
        operands: '? - @',
        expected: [
          { kind: 'plain', text: '? ' },
          { kind: 'punct', text: '-' },
          { kind: 'plain', text: ' @' },
        ],
      },
    ]

    for (const c of cases) {
      const tokens = asmTokens(c.operands, c.target, c.syntax)
      expect(tokens, `${c.target} ${c.syntax}: ${c.operands}`).toEqual(c.expected)
      expect(tokens.map((t) => t.text).join('')).toBe(c.operands)
    }
  })

  it('computes column metrics with offset and pc growth, mnemonic minimum, separator width, and 36ch instr cap', () => {
    expect(mcListingMetrics(CODE, 'att')).toEqual({ offsetCh: 6, pcCh: 5, bytesCh: 8, mnemonicCh: 8, instrCh: 13 })
    expect(mcListingMetrics(CODE, 'intel')).toEqual({ offsetCh: 6, pcCh: 5, bytesCh: 8, mnemonicCh: 8, instrCh: 12 })

    const widePcAndMnem: McListing = {
      target: 'x86-64',
      functions: [{ name: 'u0:11', label: '$main', size: 1, first_row: 0 }],
      rows: [
        inst(0, 999, 'movq %rax, %rbx', { bytes: '4889c3' }),
        inst(3, 1000, 'prefetchw 0x0(%rax)', { bytes: '0f0d08' }),
      ],
    }
    expect(mcListingMetrics(widePcAndMnem, 'att')).toEqual({
      offsetCh: 6,
      pcCh: 7,
      bytesCh: 8,
      mnemonicCh: 10,
      instrCh: 21,
    })

    const pc99: McListing = {
      target: 'x86-64',
      functions: [{ name: 'u0:11', label: '$main', size: 1, first_row: 0 }],
      rows: [inst(0, 99, 'retq')],
    }
    expect(mcListingMetrics(pc99, 'att').pcCh).toBe(5)

    const pc100: McListing = {
      target: 'x86-64',
      functions: [{ name: 'u0:11', label: '$main', size: 1, first_row: 0 }],
      rows: [inst(0, 100, 'retq')],
    }
    expect(mcListingMetrics(pc100, 'att').pcCh).toBe(6)

    for (const [offset, offsetCh] of [
      [0x29, 6],
      [0x1_2345, 6],
      [0x12_3456, 7],
    ] as const) {
      const rows = [inst(0, 0, 'nop'), inst(offset, 1, 'retq')]
      expect(mcListingMetrics({ ...pc99, rows }, 'att').offsetCh, `to ${offset.toString(16)}`).toBe(offsetCh)
    }

    const capped: McListing = {
      target: 'x86-64',
      functions: [{ name: 'u0:11', label: '$main', size: 1, first_row: 0 }],
      rows: [inst(0, 1, 'movq 0x12345678(%rax,%rbx,8), %r12', { bytes: '488904d8' })],
    }
    expect(mcListingMetrics(capped, 'att')).toEqual({
      offsetCh: 6,
      pcCh: 5,
      bytesCh: 11,
      mnemonicCh: 8,
      instrCh: 36,
    })

    const empty: McListing = { target: 'x86-64', functions: [], rows: [] }
    expect(mcListingMetrics(empty, 'att')).toEqual({
      offsetCh: 6,
      pcCh: 5,
      bytesCh: 0,
      mnemonicCh: 8,
      instrCh: 8,
    })
  })
})
