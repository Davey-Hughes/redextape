import { describe, expect, it } from 'vitest'
import type { AsmState } from '../../src/asm-view'
import { DEFAULT_RXM_KEY, defaultTmKey } from '../../src/flag-keys'
import type { Link, LinkIndex, Pin } from '../../src/link'
import type { LinkWiring } from '../../src/link-wiring'
import { isLinkedLeg, LINKED, LINKED_LEGS, perLinkedLeg } from '../../src/linked-legs'
import { VIEW_KINDS } from '../../src/panes'
import type { ClifState, RxmState, TmState } from '../../src/types'

const TM_KEY = defaultTmKey('unary', null)

describe('the linked legs', () => {
  it('lists every kind of view but λ, in the app’s order, llvm last', () => {
    expect(LINKED_LEGS).toEqual(['rxm', 'tm', 'clif', 'asm', 'llvm'])
  })

  it('answers for each kind as the list does', () => {
    expect(VIEW_KINDS.filter(isLinkedLeg)).toEqual(LINKED_LEGS)
  })

  it('perLinkedLeg gives each linked kind its own entry, and λ none', () => {
    expect(perLinkedLeg((leg) => `${leg} rows`)).toStrictEqual({
      rxm: 'rxm rows',
      tm: 'tm rows',
      clif: 'clif rows',
      asm: 'asm rows',
      llvm: 'llvm rows',
    })
  })

  it.each<Pin | null>([
    null,
    { node: 1, origin: 'rxm', pc: 2, rxmKey: DEFAULT_RXM_KEY },
    { node: 1, origin: 'clif', pc: 2, rxmKey: DEFAULT_RXM_KEY },
    { node: 1, origin: 'asm', pc: 2, rxmKey: DEFAULT_RXM_KEY },
    { node: 1, origin: 'llvm', pc: 2, rxmKey: DEFAULT_RXM_KEY },
    { node: 1, origin: 'source' },
    { node: 1, origin: 'tm' },
  ])('the TM rows of a link are its states whatever is pinned: %o', (pin) => {
    const l: Link = { source: null, states: [10, 11], instrs: [20, 21] }
    expect(LINKED.tm.rows(l, pin, TM_KEY)).toBe(l.states)
  })
})

describe('the rows of a pin with a pc', () => {
  const l: Link = { source: null, states: [10, 11], instrs: [12, 13, 14] }

  it('the rxm rows of a CLIF, llvm or asm row’s pin are its pc alone, and of any other pin the construct’s instructions', () => {
    expect(LINKED.rxm.rows(l, { node: 13, origin: 'clif', pc: 13, rxmKey: DEFAULT_RXM_KEY }, DEFAULT_RXM_KEY)).toEqual([
      13,
    ])
    expect(LINKED.rxm.rows(l, { node: 13, origin: 'asm', pc: 13, rxmKey: DEFAULT_RXM_KEY }, DEFAULT_RXM_KEY)).toEqual([
      13,
    ])
    expect(LINKED.rxm.rows(l, { node: 13, origin: 'llvm', pc: 13, rxmKey: DEFAULT_RXM_KEY }, DEFAULT_RXM_KEY)).toEqual([
      13,
    ])
    expect(LINKED.rxm.rows(l, { node: 13, origin: 'rxm', pc: 13, rxmKey: DEFAULT_RXM_KEY }, DEFAULT_RXM_KEY)).toBe(
      l.instrs,
    )
    expect(LINKED.rxm.rows(l, { node: 13, origin: 'source' }, DEFAULT_RXM_KEY)).toBe(l.instrs)
    expect(LINKED.rxm.rows(l, null, DEFAULT_RXM_KEY)).toBe(l.instrs)
  })

  it.each<Pin['origin']>(['rxm', 'clif', 'asm', 'llvm'])(
    'the CLIF, llvm and asm rows of a pin from a row of the %s view are its pc alone',
    (origin) => {
      const pin: Pin = { node: 13, origin, pc: 13, rxmKey: DEFAULT_RXM_KEY }
      expect(LINKED.clif.rows(l, pin, DEFAULT_RXM_KEY)).toEqual([13])
      expect(LINKED.asm.rows(l, pin, DEFAULT_RXM_KEY)).toEqual([13])
      expect(LINKED.llvm.rows(l, pin, DEFAULT_RXM_KEY)).toEqual([13])
    },
  )

  it('the CLIF, llvm and asm rows of a construct pinned elsewhere, or of a running focus, are its instructions', () => {
    for (const leg of ['clif', 'asm', 'llvm'] as const) {
      expect(LINKED[leg].rows(l, { node: 13, origin: 'source' }, DEFAULT_RXM_KEY)).toBe(l.instrs)
      expect(LINKED[leg].rows(l, { node: 13, origin: 'tm' }, DEFAULT_RXM_KEY)).toBe(l.instrs)
      expect(LINKED[leg].rows(l, null, DEFAULT_RXM_KEY)).toBe(l.instrs)
    }
  })

  it('pin_pc_never_crosses_between_different_rxm_flags', () => {
    for (const origin of ['rxm', 'clif'] as const) {
      const pin: Pin = { node: 13, origin, pc: 5, rxmKey: 'rxm:0' }
      for (const leg of ['clif', 'asm', 'llvm'] as const) {
        expect(LINKED[leg].rows(l, pin, 'rxm:0')).toEqual([5])
        expect(LINKED[leg].rows(l, pin, 'rxm:1f')).toBe(l.instrs)
      }
      expect(LINKED.rxm.rows(l, pin, 'rxm:1f')).toBe(l.instrs)
    }
    expect(LINKED.rxm.rows(l, { node: 13, origin: 'clif', pc: 5, rxmKey: 'rxm:0' }, 'rxm:0')).toEqual([5])
    expect(LINKED.clif.rows(l, { node: 13, origin: 'clif', pc: 5 }, 'rxm:0')).toBe(l.instrs)
  })
})

describe('the construct a running frame belongs to', () => {
  /** An index whose instruction 13 at `rxm:0` is node 7's, and every other instruction no construct's. */
  const index = {
    nodeForInstr: (rxmKey: string, pc: number) => (rxmKey === 'rxm:0' && pc === 13 ? 7 : null),
  } as unknown as LinkIndex

  it('is the rxm and TM frames’ own source node, and for the llvm view the rxm frame’s', () => {
    expect(LINKED.rxm.focusNode({ source_node: 5 } as RxmState, index, 'rxm:0')).toBe(5)
    expect(LINKED.llvm.focusNode({ source_node: 5 } as RxmState, index, 'rxm:0')).toBe(5)
    expect(LINKED.tm.focusNode({ source_node: 6 } as TmState, index, TM_KEY)).toBe(6)
    expect(LINKED.tm.focusNode({ source_node: null } as TmState, index, TM_KEY)).toBeNull()
  })

  it('is the owner of the rxm instruction a CLIF or asm frame was lowered from, and none for a frame lowered from none', () => {
    expect(LINKED.clif.focusNode({ pc: 13 } as ClifState, index, 'clif:0:none')).toBe(7)
    expect(LINKED.clif.focusNode({ pc: 13 } as ClifState, index, 'clif:1f:speed')).toBeNull()
    expect(LINKED.clif.focusNode({ pc: 4 } as ClifState, index, 'clif:0:none')).toBeNull()
    expect(LINKED.clif.focusNode({ pc: null } as ClifState, index, 'clif:0:none')).toBeNull()
    expect(LINKED.asm.focusNode({ pc: 13 } as AsmState, index, 'asm:0:none:x86-64')).toBe(7)
    expect(LINKED.asm.focusNode({ pc: 13 } as AsmState, index, 'asm:1f:speed:arm64')).toBeNull()
    expect(LINKED.asm.focusNode({ pc: 4 } as AsmState, index, 'asm:0:none:x86-64')).toBeNull()
    expect(LINKED.asm.focusNode({ pc: null } as AsmState, index, 'asm:0:none:x86-64')).toBeNull()
  })
})

describe('the llvm view’s part in a link', () => {
  it('links a row’s pc as an llvm pin, through `linkInstr`', () => {
    const calls: unknown[] = []
    const w = { linkInstr: (...args: unknown[]) => calls.push(args) } as unknown as LinkWiring
    expect(LINKED.llvm.click.event).toBe('linkInstr')
    const clicked = { leaf: 'a', from: DEFAULT_RXM_KEY }
    LINKED.llvm.click.link(w, 4, clicked)
    expect(calls).toEqual([[4, 'llvm', clicked]])
  })

  it('says no clause of its own: rxm’s speaks for it, and its lines are rxm’s instructions', () => {
    expect(LINKED.llvm.here).toBeNull()
    expect(LINKED.llvm.emits).toBeNull()
  })
})
