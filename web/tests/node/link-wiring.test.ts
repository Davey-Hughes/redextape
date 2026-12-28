import type { EditorView } from '@codemirror/view'
import { describe, expect, it } from 'vitest'
import { DEFAULT_RXM_KEY, defaultTmKey, type LegKey, rxmKeyOf } from '../../src/flag-keys'
import { type Clicked, type InstrLeg, LinkIndex } from '../../src/link'
import { createLinkWiring, type LinkWiring } from '../../src/link-wiring'
import { LINKED } from '../../src/linked-legs'
import type { PaneCollection, PaneEntry, ViewKind } from '../../src/panes'
import { defaultLegKey } from '../../src/sessions'

/** What a click on an rxm instruction or a TM state pins, and what the status line then says. */

const NODE = 7
const OWNED_PC = 3
const MINTED_PC = 1
const OWNERLESS = 'this instruction has no source construct'
const STATES = [10, 11]
const INSTRS = [20, 21]
const TM_KEY = defaultTmKey('unary', null)
/** A click in the view 'clicked' while it shows `from`'s run. */
const clickedOn = (from: LegKey): Clicked => ({ leaf: 'clicked', from })
/** An index in which `OWNED_PC` is the one row of each run that has an owner, a state of a TM's. */
const OWNING = {
  sourceSpan: () => null,
  nodeForInstr: (_: LegKey, pc: number) => (pc === OWNED_PC ? NODE : null),
  nodeForState: (_: LegKey, id: number) => (id === OWNED_PC ? NODE : null),
  linkFor: () => ({ source: null, states: STATES, instrs: INSTRS }),
}

/**
 * A link wiring over the views given, none by default, whose index owns one instruction. `steps`, when given, collects
 * a paint's steps in order, and `draw` then writes the status line, so that the paint has a sentence to announce.
 */
function wiring(views: Record<string, unknown[]> = {}, steps?: string[]) {
  const status = { textContent: '' } as HTMLElement
  const links = createLinkWiring({
    view: () => ({ dispatch: () => steps?.push('source mark') }) as unknown as EditorView,
    statusHost: status,
    panes: { of: (leg: string) => views[leg] ?? [] } as unknown as PaneCollection,
    draw: () => {
      steps?.push('draw')
      if (steps !== undefined) status.textContent = 'a new sentence'
    },
    announce: () => steps?.push('announcement'),
  })
  links.setIndex({
    sourceSpan: () => null,
    nodeForInstr: (rxmKey: LegKey, pc: number) => (rxmKey === DEFAULT_RXM_KEY && pc === OWNED_PC ? NODE : null),
    linkFor: () => ({ source: null, states: STATES, instrs: INSTRS }),
  } as never)
  /**
   * The status line as `draw()` would leave it with nothing resolved; the fake `draw` does not write it unless `steps`
   * is given.
   */
  const line = () => {
    const none = { rxm: false, tm: false, clif: false, asm: false, llvm: false }
    links.drawLink(null, none, 'absent', none)
    return status.textContent
  }
  return { links, line }
}

describe('linkInstr', () => {
  it.each<InstrLeg>(['rxm', 'clif', 'asm', 'llvm'])(
    'linkInstr pins the node, the pc, its origin %s, its view, that view’s run and rxmKey, and counts one gesture',
    (origin) => {
      const { links } = wiring()
      const before = links.gestures
      links.linkInstr(OWNED_PC, origin, clickedOn(DEFAULT_RXM_KEY))
      expect(links.link).toStrictEqual({
        node: NODE,
        origin,
        leaf: 'clicked',
        from: DEFAULT_RXM_KEY,
        pc: OWNED_PC,
        rxmKey: DEFAULT_RXM_KEY,
      })
      expect(links.gestures).toBe(before + 1)
    },
  )

  it('a minted pc pins nothing, counts one gesture and says so until unpin', () => {
    const { links, line } = wiring()
    const before = links.gestures
    links.linkInstr(MINTED_PC, 'rxm', clickedOn(DEFAULT_RXM_KEY))
    expect(links.link).toBeNull()
    expect(links.gestures).toBe(before + 1)
    expect(line()).toBe(OWNERLESS)
    links.unpin()
    expect(line()).toBe('')
  })

  it('a row lowered from no instruction clears the pin, says nothing and counts one gesture', () => {
    const { links, line } = wiring()
    links.linkInstr(OWNED_PC, 'rxm', clickedOn(DEFAULT_RXM_KEY))
    expect(links.link?.node, 'precondition: pinned').toBe(NODE)
    const before = links.gestures
    links.linkInstr(null, 'rxm', clickedOn(DEFAULT_RXM_KEY))
    expect(links.link).toBeNull()
    expect(line()).toBe('')
    expect(links.gestures).toBe(before + 1)
  })

  it('does nothing while linking is off, after an edit', () => {
    const { links } = wiring()
    links.clearLink()
    const before = links.gestures
    links.linkInstr(OWNED_PC, 'rxm', clickedOn(DEFAULT_RXM_KEY))
    expect(links.link).toBeNull()
    expect(links.gestures).toBe(before)
  })
})

describe('setLinkTo', () => {
  it('setLinkTo writes no pc', () => {
    const { links } = wiring()
    links.setLinkTo(NODE, 'lambda')
    expect(links.link).toStrictEqual({ node: NODE, origin: 'lambda' })
  })

  it('names the view clicked and its run', () => {
    const { links } = wiring()
    links.setLinkTo(NODE, 'tm', clickedOn(TM_KEY))
    expect(links.link).toStrictEqual({ node: NODE, origin: 'tm', leaf: 'clicked', from: TM_KEY })
  })

  it('takes no click in a TM view that does not name the view', () => {
    const { links } = wiring()
    // @ts-expect-error — the table clicked would scroll from under the pointer: nothing says which one it is.
    links.setLinkTo(NODE, 'tm')
    expect(links.link?.leaf).toBeUndefined()
  })

  it('a TM state with no owner says nothing', () => {
    const { links, line } = wiring()
    links.setLinkTo(null, 'tm', clickedOn(TM_KEY))
    expect(links.link).toBeNull()
    expect(line()).toBe('')
  })
})

/** A wiring over two views on each linked leg, a split; `taken` empties what each view's `setLink` got. */
function wiringOverViews(steps?: string[]) {
  const calls: Record<string, [rows: readonly number[], scrollTo: boolean][]> = {}
  const view = (name: string, kind: ViewKind) => {
    const own: [readonly number[], boolean][] = []
    calls[name] = own
    return {
      id: name,
      kind,
      slot: {
        key: defaultLegKey(kind === 'llvm' ? 'rxm' : kind),
        rxmKey: rxmKeyOf(defaultLegKey(kind === 'llvm' ? 'rxm' : kind)),
      },
      pane: {
        setLink: (rows: readonly number[], scrollTo: boolean) => {
          steps?.push('view')
          own.push([rows, scrollTo])
        },
      },
    }
  }
  const views = {
    rxm: [view('rxm', 'rxm'), view('rxm split', 'rxm')],
    tm: [view('tm', 'tm'), view('tm split', 'tm')],
  }
  const { links } = wiring(views, steps)
  const taken = () => Object.fromEntries(Object.entries(calls).map(([name, got]) => [name, got.splice(0)]))
  return { links, taken }
}

const CLEARED = { rxm: [[[], false]], 'rxm split': [[[], false]], tm: [[[], false]], 'tm split': [[[], false]] }

describe('the fan-out', () => {
  it.each<{ origin: string; click: (links: LinkWiring) => void; rxm: boolean; tm: boolean }>([
    { origin: 'source', click: (links) => links.setLinkTo(NODE, 'source'), rxm: true, tm: true },
    { origin: 'lambda', click: (links) => links.setLinkTo(NODE, 'lambda'), rxm: true, tm: true },
    {
      origin: 'tm',
      click: (links) => links.setLinkTo(NODE, 'tm', clickedOn(defaultLegKey('tm'))),
      rxm: true,
      tm: false,
    },
    {
      origin: 'rxm',
      click: (links) => links.linkInstr(OWNED_PC, 'rxm', clickedOn(DEFAULT_RXM_KEY)),
      rxm: false,
      tm: true,
    },
  ])('gives each view its leg’s rows and scrolls it unless the click came from its leg: $origin', (c) => {
    const { links, taken } = wiringOverViews()
    c.click(links)
    expect(taken()).toStrictEqual({
      rxm: [[INSTRS, c.rxm]],
      'rxm split': [[INSTRS, c.rxm]],
      tm: [[STATES, c.tm]],
      'tm split': [[STATES, c.tm]],
    })
  })

  it('gives the rxm views a CLIF or asm row’s pc alone and the TM views its construct’s states, scrolling both', () => {
    for (const origin of ['clif', 'asm'] as const) {
      const { links, taken } = wiringOverViews()
      links.linkInstr(OWNED_PC, origin, clickedOn(DEFAULT_RXM_KEY))
      expect(taken()).toStrictEqual({
        rxm: [[[OWNED_PC], true]],
        'rxm split': [[[OWNED_PC], true]],
        tm: [[STATES, true]],
        'tm split': [[STATES, true]],
      })
    }
  })

  it.each<{ kind: 'rxm' | 'tm' | 'clif'; own: LegKey; other: LegKey }>([
    { kind: 'rxm', own: 'rxm:0', other: 'rxm:7ff' },
    { kind: 'tm', own: 'tm:0:unary:auto', other: 'tm:0:binary:auto' },
    { kind: 'clif', own: 'clif:0:none', other: 'clif:0:speed' },
  ])('leaves a $kind view where it is only when both its kind and its run are the clicked view’s', (c) => {
    const scrolled: string[] = []
    const mk = (name: string, kind: ViewKind, key: LegKey) => ({
      id: name,
      kind,
      slot: { key, rxmKey: rxmKeyOf(key) },
      pane: { setLink: (_: unknown, scrollTo: boolean) => scrollTo && scrolled.push(name) },
    })
    const views = {
      [c.kind]: [mk('clicked', c.kind, c.own), mk('beside it', c.kind, c.own), mk('other flags', c.kind, c.other)],
      llvm: [mk('llvm', 'llvm', 'rxm:0')],
    }
    const { links } = wiring(views)
    const click = (row: number | null) => LINKED[c.kind].click.link(links, row, clickedOn(c.own))
    links.setIndex(OWNING as never)
    click(OWNED_PC)
    expect(links.link?.node, 'precondition: pinned').toBe(NODE)
    expect(scrolled.splice(0)).toEqual(['other flags', 'llvm'])
    click(null)
    expect(scrolled, 'and at a click that clears the pin').toEqual(['other flags', 'llvm'])
  })

  it('fanOut_maps_two_rxm_panes_at_different_flags_through_their_own_owners', () => {
    const rxmOpt = 'rxm:1f'
    const calls: Record<string, [rows: readonly number[], scrollTo: boolean][]> = {
      paneA: [],
      paneB: [],
      clifA: [],
      clifB: [],
    }
    const mk = (name: string, kind: ViewKind, key: LegKey) =>
      ({
        id: name,
        kind,
        slot: { key, rxmKey: rxmKeyOf(key) },
        pane: {
          setLink: (rows: readonly number[], scrollTo: boolean) => calls[name]?.push([rows, scrollTo]),
        },
      }) as unknown as PaneEntry<ViewKind>
    const views: Record<string, PaneEntry<ViewKind>[]> = {
      rxm: [mk('paneA', 'rxm', 'rxm:0'), mk('paneB', 'rxm', rxmOpt)],
      clif: [mk('clifA', 'clif', 'clif:0:none'), mk('clifB', 'clif', 'clif:1f:speed')],
    }
    const { links } = wiring(views)
    links.setIndex(
      new LinkIndex({
        lambdaText: '',
        lambdaCut: null,
        lambdaSpanStart: new Uint32Array(),
        lambdaSpanEnd: new Uint32Array(),
        lambdaSpanClass: new Uint8Array(),
        lambdaNodeStart: new Uint32Array(),
        lambdaNodeEnd: new Uint32Array(),
        lambdaNodeId: new Uint32Array(),
        sourceNodeStart: new Uint32Array([0]),
        sourceNodeEnd: new Uint32Array([4]),
        sourceNodeId: new Uint32Array([10]),
        tmOwners: { [TM_KEY]: new Int32Array() },
        rxmOwners: {
          'rxm:0': new Int32Array([-1, 10, 10, 20]),
          [rxmOpt]: new Int32Array([10, 20, 20, 10]),
        },
      }),
    )

    links.linkInstr(2, 'rxm', clickedOn('rxm:0'))
    expect(calls.paneA).toStrictEqual([[[1, 2], false]])
    expect(calls.paneB).toStrictEqual([[[0, 3], true]])
    expect(calls.clifA).toStrictEqual([[[2], true]])
    expect(calls.clifB).toStrictEqual([[[0, 3], true]])

    calls.paneA = []
    calls.paneB = []
    calls.clifA = []
    calls.clifB = []
    links.linkInstr(2, 'clif', clickedOn('clif:0:none'))
    expect(calls.paneA).toStrictEqual([[[2], true]])
    expect(calls.paneB).toStrictEqual([[[0, 3], true]])
    expect(calls.clifA).toStrictEqual([[[2], false]])
    expect(calls.clifB).toStrictEqual([[[0, 3], true]])
  })

  it('reaches the views last, after the source mark, the draw and the announcement', () => {
    const steps: string[] = []
    const { links } = wiringOverViews(steps)
    links.setLinkTo(NODE, 'source')
    expect(steps).toStrictEqual(['source mark', 'draw', 'announcement', 'view', 'view', 'view', 'view'])
  })

  it('clears every view without scrolling on an edit', () => {
    const { links, taken } = wiringOverViews()
    links.setLinkTo(NODE, 'source')
    taken()
    links.clearLink()
    expect(taken()).toStrictEqual(CLEARED)
  })

  it('scrolls nothing when a pin is cleared', () => {
    const { links, taken } = wiringOverViews()
    links.setLinkTo(NODE, 'source')
    taken()
    links.unpin()
    expect(taken()).toStrictEqual(CLEARED)
  })
})
