import { describe, expect, it } from 'vitest'
import { DEFAULT_RXM_KEY, defaultClifKey, defaultTmKey, type LegKey } from '../../src/flag-keys'
import {
  type Click,
  isCoincident,
  LinkIndex,
  type LinkIndexWire,
  pinAtInstr,
  runningFocus,
  sourceNodeOwner,
  staysPut,
} from '../../src/link'
import type { ViewKind } from '../../src/panes'

const TM_KEY = defaultTmKey('unary', null)
const CLIF_KEY = defaultClifKey('as-built')

/**
 * A hand-built index. Source spans are deliberately NESTED — `[0,17)` contains `[4,5)` and `[12,17)` —
 * because "innermost wins" is the rule under test and disjoint spans would not exercise it.
 */
function wire(over: Partial<LinkIndexWire> = {}): LinkIndexWire {
  return {
    lambdaText: '(λx. x) y',
    lambdaCut: null,
    lambdaSpanStart: new Uint32Array([0, 1, 3, 5, 7, 9]),
    lambdaSpanEnd: new Uint32Array([1, 3, 4, 6, 8, 10]),
    lambdaSpanClass: new Uint8Array([5, 7, 7, 0, 5, 0]),
    lambdaNodeStart: new Uint32Array([0, 1, 6]),
    lambdaNodeEnd: new Uint32Array([10, 8, 7]),
    lambdaNodeId: new Uint32Array([100, 101, 102]),
    sourceNodeStart: new Uint32Array([0, 4, 12]),
    sourceNodeEnd: new Uint32Array([17, 5, 17]),
    sourceNodeId: new Uint32Array([100, 101, 102]),
    tmOwners: { [TM_KEY]: new Int32Array([-1, 100, 101, 100, -1]) },
    rxmOwners: { [DEFAULT_RXM_KEY]: new Int32Array([100, -1, 101, 100]) },
    ...over,
  }
}

describe('LinkIndex.nodeAtSource', () => {
  it('the innermost containing span wins, never an ancestor', () => {
    const ix = new LinkIndex(wire())
    expect(ix.nodeAtSource(4)).toBe(101)
    expect(ix.nodeAtSource(13)).toBe(102)
    // Inside the outermost only.
    expect(ix.nodeAtSource(2)).toBe(100)
  })

  it('a span is half-open: start is inside, end is not', () => {
    const ix = new LinkIndex(wire())
    expect(ix.nodeAtSource(12)).toBe(102)
    // `[4,5)` ends at 5, so offset 5 falls back to the enclosing `[0,17)`.
    expect(ix.nodeAtSource(5)).toBe(100)
    // 17 is past every span's end.
    expect(ix.nodeAtSource(17)).toBeNull()
  })

  it('an offset in no span, a negative offset, and an empty index all answer null', () => {
    const ix = new LinkIndex(wire())
    expect(ix.nodeAtSource(999)).toBeNull()
    expect(ix.nodeAtSource(-1)).toBeNull()
    const empty = new LinkIndex(
      wire({ sourceNodeStart: new Uint32Array(), sourceNodeEnd: new Uint32Array(), sourceNodeId: new Uint32Array() }),
    )
    expect(empty.nodeAtSource(0)).toBeNull()
  })

  it('breaks a tie between byte-identical spans in favour of the first', () => {
    // THE RULE IS `<`, NOT `<=`, and nothing else in this file pins it. Two spans of equal width
    // containing the same offset: the earlier entry must win. Changing the comparison to `<=` makes
    // the later one win and fails only this test.
    const ix = new LinkIndex(
      wire({
        sourceNodeStart: new Uint32Array([0, 4, 4]),
        sourceNodeEnd: new Uint32Array([17, 9, 9]),
        sourceNodeId: new Uint32Array([100, 101, 102]),
      }),
    )
    expect(ix.nodeAtSource(5)).toBe(101)
  })
})

describe('LinkIndex.nodeForState', () => {
  it('resolves an owner and reports -1 as null', () => {
    const ix = new LinkIndex(wire())
    expect(ix.nodeForState(TM_KEY, 1)).toBe(100)
    expect(ix.nodeForState(TM_KEY, 2)).toBe(101)
    expect(ix.nodeForState(TM_KEY, 0)).toBeNull()
  })

  it('a state id outside the array is null, never a wrap or a throw', () => {
    const ix = new LinkIndex(wire())
    expect(ix.nodeForState(TM_KEY, 5)).toBeNull()
    expect(ix.nodeForState(TM_KEY, -1)).toBeNull()
  })
})

describe('LinkIndex.nodeForInstr', () => {
  it('resolves an instruction to the construct that emitted it, and one defunc minted to null', () => {
    const ix = new LinkIndex(wire())
    expect(ix.nodeForInstr(DEFAULT_RXM_KEY, 0)).toBe(100)
    expect(ix.nodeForInstr(DEFAULT_RXM_KEY, 2)).toBe(101)
    expect(ix.nodeForInstr(DEFAULT_RXM_KEY, 1)).toBeNull()
  })

  it('an index outside the program is null, never a wrap or a throw', () => {
    const ix = new LinkIndex(wire())
    expect(ix.nodeForInstr(DEFAULT_RXM_KEY, 4)).toBeNull()
    expect(ix.nodeForInstr(DEFAULT_RXM_KEY, -1)).toBeNull()
  })
})

describe('pinAtInstr', () => {
  it('pins an owned instruction by its node, its pc, the view, its own run and the rxm one behind it', () => {
    expect(pinAtInstr(new LinkIndex(wire()), { leaf: 'a', from: CLIF_KEY }, 2, 'clif')).toStrictEqual({
      node: 101,
      origin: 'clif',
      leaf: 'a',
      from: CLIF_KEY,
      pc: 2,
      rxmKey: DEFAULT_RXM_KEY,
    })
  })

  it('pins nothing for a minted, past-the-end or negative pc', () => {
    const ix = new LinkIndex(wire())
    const clicked = { leaf: 'a', from: DEFAULT_RXM_KEY }
    expect(pinAtInstr(ix, clicked, 1, 'rxm')).toBeNull()
    expect(pinAtInstr(ix, clicked, 4, 'rxm')).toBeNull()
    expect(pinAtInstr(ix, clicked, -1, 'rxm')).toBeNull()
  })
})

describe('staysPut', () => {
  const OTHER_CLIF = defaultClifKey('optimized')
  const click: Click = { origin: 'clif', leaf: 'a', from: CLIF_KEY }

  it.each<[what: string, id: string, kind: ViewKind, key: LegKey, stays: boolean]>([
    ['the view clicked', 'a', 'clif', CLIF_KEY, true],
    ['the view clicked, at other flags since', 'a', 'clif', OTHER_CLIF, true],
    ['another view on the run clicked in', 'b', 'clif', CLIF_KEY, true],
    ['another view at other flags', 'b', 'clif', OTHER_CLIF, false],
    ['a view of another kind in the place of the one clicked', 'a', 'rxm', DEFAULT_RXM_KEY, false],
  ])('leaves %s: %s, a %s view on %s: %s', (_, id, kind, key, stays) => {
    expect(staysPut(click, { id, kind, slot: { key } })).toBe(stays)
  })

  it('leaves no view for a click in the source', () => {
    expect(staysPut({ origin: 'source' }, { id: 'a', kind: 'clif', slot: { key: CLIF_KEY } })).toBe(false)
  })
})

describe('LinkIndex.linkFor', () => {
  it('gathers every leg, states and instructions ascending', () => {
    const ix = new LinkIndex(wire())
    expect(ix.linkFor(100, { rxmKey: DEFAULT_RXM_KEY, tmKey: TM_KEY })).toEqual({
      source: { start: 0, end: 17 },
      states: [1, 3],
      instrs: [0, 3],
    })
  })

  it('reports each leg absent independently', () => {
    const ix = new LinkIndex(wire())
    const keys = { rxmKey: DEFAULT_RXM_KEY, tmKey: TM_KEY }
    // 102 owns no state.
    expect(ix.linkFor(102, keys).states).toEqual([])
    expect(ix.linkFor(102, keys).instrs).toEqual([])
    expect(ix.linkFor(102, keys).source).toEqual({ start: 12, end: 17 })
    // 101 owns a state and an instruction of its own, and no other construct's.
    expect(ix.linkFor(101, keys)).toEqual({ source: { start: 4, end: 5 }, states: [2], instrs: [2] })
    // A node nobody has heard of.
    expect(ix.linkFor(999, keys)).toEqual({ source: null, states: [], instrs: [] })
  })

  it('two_rxm_and_two_tm_programs_share_core_nodes_and_isolate_owners', () => {
    const tmOpt = 'tm:1f:binary:auto'
    const rxmOpt = 'rxm:1f'
    const ix = new LinkIndex(
      wire({
        tmOwners: {
          [TM_KEY]: new Int32Array([-1, 100, 101, 100]),
          [tmOpt]: new Int32Array([101, 101, -1, 100]),
        },
        rxmOwners: {
          [DEFAULT_RXM_KEY]: new Int32Array([100, -1, 101, 100]),
          [rxmOpt]: new Int32Array([101, 100]),
        },
      }),
    )

    expect(ix.sourceSpan(100)).toEqual({ start: 0, end: 17 })
    expect(ix.sourceSpan(999)).toBeNull()

    expect(ix.nodeForInstr(DEFAULT_RXM_KEY, 0)).toBe(100)
    expect(ix.nodeForInstr(rxmOpt, 0)).toBe(101)
    expect(ix.nodeForInstr('rxm:99', 0)).toBeNull()
    expect(ix.instrsFor(DEFAULT_RXM_KEY, 100)).toEqual([0, 3])
    expect(ix.instrsFor(rxmOpt, 100)).toEqual([1])
    expect(ix.instrsFor('rxm:99', 100)).toEqual([])
    expect([rxmOpt, tmOpt, 'rxm:99', 'tm:99:unary:auto'].map((key) => ix.knows(key))).toEqual([
      true,
      true,
      false,
      false,
    ])

    expect(ix.nodeForState(TM_KEY, 1)).toBe(100)
    expect(ix.nodeForState(tmOpt, 1)).toBe(101)
    expect(ix.nodeForState('tm:99:unary:auto', 1)).toBeNull()
    expect(ix.statesFor(TM_KEY, 101)).toEqual([2])
    expect(ix.statesFor(tmOpt, 101)).toEqual([0, 1])
    expect(ix.statesFor('tm:99:unary:auto', 101)).toEqual([])

    expect(ix.linkFor(100, { rxmKey: rxmOpt, tmKey: tmOpt })).toEqual({
      source: { start: 0, end: 17 },
      states: [3],
      instrs: [1],
    })

    // Replacing or deleting owners must invalidate the cached inverted lists for that key alone.
    ix.setRxmOwner(rxmOpt, new Int32Array([100, 100, 101]))
    expect(ix.instrsFor(rxmOpt, 100)).toEqual([0, 1])
    expect(ix.instrsFor(rxmOpt, 101)).toEqual([2])
    expect(ix.instrsFor(DEFAULT_RXM_KEY, 100)).toEqual([0, 3])
    ix.deleteRxmOwner(rxmOpt)
    expect(ix.nodeForInstr(rxmOpt, 0)).toBeNull()
    expect(ix.instrsFor(rxmOpt, 100)).toEqual([])
    expect(ix.knows(rxmOpt)).toBe(false)
    expect(ix.instrsFor(DEFAULT_RXM_KEY, 100)).toEqual([0, 3])

    ix.setTmOwner(tmOpt, new Int32Array([100, -1, 100]))
    expect(ix.statesFor(tmOpt, 100)).toEqual([0, 2])
    expect(ix.statesFor(tmOpt, 101)).toEqual([])
    ix.deleteTmOwner(tmOpt)
    expect(ix.nodeForState(tmOpt, 0)).toBeNull()
    expect(ix.statesFor(tmOpt, 100)).toEqual([])
    expect(ix.statesFor(TM_KEY, 100)).toEqual([1, 3])
  })
})

describe('runningFocus', () => {
  it('resolves an Exact owner to its node, tagged as an exact claim', () => {
    const ix = new LinkIndex(wire())
    expect(runningFocus(ix, { Exact: 100 })).toEqual({ node: 100, claim: 'exact' })
  })

  it('resolves a Within owner to the same node under a WEAKER claim', () => {
    const ix = new LinkIndex(wire())
    expect(runningFocus(ix, { Within: 101 })).toEqual({ node: 101, claim: 'within' })
  })

  it('is null for None', () => {
    const ix = new LinkIndex(wire())
    expect(runningFocus(ix, 'None')).toBeNull()
  })

  it('is null when the index is stale, exactly as a click would be', () => {
    // Same rule `link-wiring.ts` applies to `linkable`: an index from the last compile has stale
    // spans, and resolving against it is the silently-wrong answer this project refuses elsewhere.
    expect(runningFocus(null, { Exact: 100 })).toBeNull()
  })

  it('is null when the owner names a node the index does not carry', () => {
    const ix = new LinkIndex(wire())
    expect(runningFocus(ix, { Exact: 999999 })).toBeNull()
  })
})

describe('isCoincident', () => {
  it('reports coincidence when the pin and the focus name one node', () => {
    expect(isCoincident({ node: 3, origin: 'source' }, { node: 3, claim: 'exact' })).toBe(true)
  })

  it('does not report coincidence when they name different nodes', () => {
    expect(isCoincident({ node: 3, origin: 'source' }, { node: 4, claim: 'exact' })).toBe(false)
  })

  it('does not report coincidence when only the pin is set', () => {
    expect(isCoincident({ node: 3, origin: 'source' }, null)).toBe(false)
  })

  it('does not report coincidence when only the focus is set', () => {
    expect(isCoincident(null, { node: 3, claim: 'exact' })).toBe(false)
  })

  // A NAIVE `pin?.node === focus?.node` REWRITE PASSES EVERY TEST ABOVE AND FAILS THIS ONE: both sides
  // read `undefined` when both are null, and `undefined === undefined` is `true` — reporting
  // coincidence between nothing and nothing. The explicit `!== null` guards on both sides are what this
  // test pins.
  it('does not report coincidence when neither is set', () => {
    expect(isCoincident(null, null)).toBe(false)
  })

  it('reports coincidence for a Within claim too, since the pin IS inside it', () => {
    // A weaker claim is still a true one about the pinned construct. The renderer draws the pair
    // differently by reading `claim`; coincidence itself does not depend on which claim it is.
    expect(isCoincident({ node: 3, origin: 'source' }, { node: 3, claim: 'within' })).toBe(true)
  })
})

describe('sourceNodeOwner', () => {
  it('wraps a resolved node as an Exact owner', () => {
    expect(sourceNodeOwner(7)).toEqual({ Exact: 7 })
  })

  it('is None for a state the lowering did not tag', () => {
    expect(sourceNodeOwner(null)).toBe('None')
  })

  // THE ONE THING `sourceNodeOwner` MUST NEVER PRODUCE: `Within`. 'wraps a resolved node as an Exact
  // owner' reads the key itself; this test holds the same property where the owner is consumed, by
  // round-tripping through `runningFocus`, which switches on `'Exact' in owner`: an owner keyed under
  // `Within` would report `claim: 'within'` here and fail.
  it('feeds runningFocus as an Exact claim, never Within', () => {
    const ix = new LinkIndex(wire())
    expect(runningFocus(ix, sourceNodeOwner(100))).toEqual({ node: 100, claim: 'exact' })
  })
})
