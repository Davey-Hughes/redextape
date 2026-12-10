import { describe, expect, it } from 'vitest'
import type { ControlState } from '../../src/controls'
import {
  MENU_ORDER,
  PaneCollection,
  type PaneEntry,
  splitKinds,
  storedPanels,
  titleChoices,
  VIEW_KINDS,
} from '../../src/panes'
import type { Leg } from '../../src/protocol'
import type { PaneView } from '../../src/sessions'
import { PaneSlot } from '../../src/sessions'
import type { LambdaState, RxmState, TmState } from '../../src/types'

/**
 * THE COLLECTION, DRIVEN WITHOUT A DOM.
 *
 * The claim under test is that `of` selects by kind, because that is what lets a reply's `setProgram` loop
 * reach every TM pane and no others. A collection that returned everything would silently repaint a pane of
 * another kind.
 */

function fakePane<T>(): PaneView<T> & { frames: (T | null)[] } {
  const frames: (T | null)[] = []
  return {
    frames,
    render(frame: T | null, _c: ControlState) {
      frames.push(frame)
    },
    setLayoutControls() {},
    setStepsShown(_shown: boolean) {},
  }
}

/** A host with no document behind it — the collection stores the reference and never touches it. */
const fakeHost = () => ({}) as HTMLElement

function lambdaEntry(id: string): PaneEntry<'lambda'> {
  return { id, kind: 'lambda', slot: new PaneSlot('lambda'), pane: fakePane<LambdaState>(), host: fakeHost() }
}

function tmEntry(id: string): PaneEntry<'tm'> {
  return { id, kind: 'tm', slot: new PaneSlot('tm'), pane: fakePane<TmState>(), host: fakeHost() }
}

function rxmEntry(id: string): PaneEntry<'rxm'> {
  return { id, kind: 'rxm', slot: new PaneSlot('rxm'), pane: fakePane<RxmState>(), host: fakeHost() }
}

/** An llvm view's entry: a kind of its own, on the rxm leg. */
function llvmEntry(id: string): PaneEntry<'llvm'> {
  return { id, kind: 'llvm', slot: new PaneSlot('rxm', 'llvm'), pane: fakePane<RxmState>(), host: fakeHost() }
}

describe('PaneCollection', () => {
  it('selects by kind', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    panes.add(tmEntry('c'))

    expect(panes.of('lambda').map((p) => p.id)).toEqual(['a', 'b'])
    expect(panes.of('tm').map((p) => p.id)).toEqual(['c'])
  })

  // For a leg with no pane, the answer `active` has to give is `undefined` rather than a throw — see
  // the method's own doc.
  it('answers undefined for a leg with no pane rather than throwing', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    expect(panes.active('tm')).toBeUndefined()
    panes.remove('a')
    expect(panes.active('lambda')).toBeUndefined()
  })

  it('answers first-in-insertion-order for a leg holding several', () => {
    const panes = new PaneCollection()
    panes.add(tmEntry('c'))
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    expect(panes.active('lambda')?.id).toBe('a')
    expect(panes.active('tm')?.id).toBe('c')
  })

  it('throws on a duplicate id', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    expect(() => panes.add(lambdaEntry('a'))).toThrow(/already/)
  })

  it('is idempotent on remove', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.remove('a')
    expect(() => panes.remove('a')).not.toThrow()
    expect(panes.size).toBe(0)
  })

  it('iterates in insertion order', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('c'))
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    expect(panes.all().map((p) => p.id)).toEqual(['c', 'a', 'b'])
  })

  it('returns a registered pane by its id', () => {
    const panes = new PaneCollection()
    const entry = lambdaEntry('a')
    panes.add(entry)
    expect(panes.get('a')).toBe(entry)
  })

  it('returns undefined for an unknown id', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    expect(panes.get('unknown')).toBeUndefined()
  })

  it('stops returning a pane after remove', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    expect(panes.get('a')).toBeDefined()
    panes.remove('a')
    expect(panes.get('a')).toBeUndefined()
  })
})

describe('active', () => {
  it('falls back to insertion order when nothing is marked', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    expect(panes.active('lambda')?.id).toBe('a')
  })

  it('returns the marked pane', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    panes.markActive('b')
    expect(panes.active('lambda')?.id).toBe('b')
  })

  it('falls back when the marked pane was removed', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    panes.markActive('b')
    panes.remove('b')
    expect(panes.active('lambda')?.id).toBe('a')
  })

  it('falls back when the marked leaf changed leg', () => {
    // THE KIND CHANGE. `markActive` recorded lambda -> 'b'; 'b' is now a TM pane under the same id,
    // so it is no longer an answer to "which lambda pane is active". Design §4.2c.
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    panes.markActive('b')
    panes.remove('b')
    panes.add(tmEntry('b'))
    expect(panes.active('lambda')?.id).toBe('a')
    expect(panes.active('tm')?.id).toBe('b')
  })

  it('is undefined for a leg with no pane', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    expect(panes.active('tm')).toBeUndefined()
  })

  it('ignores a mark for an id it does not hold', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.markActive('ghost')
    expect(panes.active('lambda')?.id).toBe('a')
  })

  /**
   * **A READER MAY REFUSE THE PANE FOCUSED LAST, AND THEN THE ONE FOCUSED BEFORE IT ANSWERS** — `draw.ts`'s running
   * focuses refuse a view the tree on screen does not hold. `b` is the pane focused before the refused `c`, and `a`
   * is first in insertion order: a collection that kept only the last mark per leg could fall back to `a` and nothing
   * better.
   */
  it('answers the most recently focused pane the reader accepts, passing over one it refuses', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    panes.add(lambdaEntry('c'))
    const arranged = (e: PaneEntry<'lambda'>) => e.id !== 'c'
    panes.markActive('b')
    panes.markActive('c')
    expect(panes.active('lambda')?.id).toBe('c')
    expect(panes.active('lambda', arranged)?.id).toBe('b')
  })

  it('falls back to insertion order among the panes the reader accepts', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    panes.markActive('a')
    expect(panes.active('lambda', (e) => e.id !== 'a')?.id).toBe('b')
    expect(panes.active('lambda', () => false)).toBeUndefined()
  })

  it('forgets a removed pane’s place in the focus order', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    panes.markActive('b')
    panes.remove('b')
    panes.add(lambdaEntry('b'))
    expect(panes.active('lambda')?.id).toBe('a')
  })
})

/**
 * `shown`: `active`, among the panes on the page. The collection is told which those are rather than
 * reading the DOM, so the test names them by id.
 */
/**
 * **AN LLVM VIEW IS ITS KIND'S, NOT ITS LEG'S.** It binds the rxm leg, and a reader of the rxm views takes each one as
 * an rxm view, its pane an `RxmPane`, so `of` and `active` answer by the entry's kind.
 */
describe('an llvm view, which binds the rxm leg', () => {
  it('is of llvm, and not of rxm', () => {
    const panes = new PaneCollection()
    panes.add(llvmEntry('l'))
    panes.add(rxmEntry('r'))
    expect(panes.of('rxm').map((p) => p.id)).toEqual(['r'])
    expect(panes.of('llvm').map((p) => p.id)).toEqual(['l'])
  })

  it('is the active llvm view, and never the active rxm one, focused last or not', () => {
    const panes = new PaneCollection()
    panes.add(llvmEntry('l'))
    panes.add(rxmEntry('r'))
    expect(panes.active('llvm')?.id).toBe('l')
    expect(panes.active('rxm')?.id).toBe('r')
    panes.markActive('l')
    expect(panes.active('llvm')?.id).toBe('l')
    expect(panes.active('rxm')?.id).toBe('r')
  })
})

describe('shown', () => {
  const onPage =
    (...ids: string[]) =>
    (e: PaneEntry<Leg>) =>
      ids.includes(e.id)

  it('is the active pane while it is on the page', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    panes.markActive('b')
    expect(panes.shown('lambda', onPage('a', 'b'))?.id).toBe('b')
  })

  it('is the first pane on the page when the active one is not', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(lambdaEntry('b'))
    panes.add(lambdaEntry('c'))
    panes.markActive('a')
    expect(panes.shown('lambda', onPage('c'))?.id).toBe('c')
  })

  it('is undefined when no pane on the leg is on the page', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a'))
    panes.add(tmEntry('b'))
    expect(panes.shown('lambda', onPage('b'))).toBeUndefined()
    expect(panes.shown('tm', onPage('a'))).toBeUndefined()
  })
})

describe('storedPanels', () => {
  it('storedPanels passes the stored names and leaves the rest out', () => {
    const stored = new Map([
      ['listing', false],
      ['heap', true],
    ])
    expect(storedPanels(['listing', 'registers', 'heap'], (name) => stored.get(name))).toStrictEqual({
      listing: false,
      heap: true,
    })
  })
})

/**
 * **EVERY VIEW OFFERS EVERY KIND, BY ITS NAME ALONE**: the page's one session records every leg, so a title's menu lists
 * the six kinds in `MENU_ORDER`, which is the header's order: λ, TM, rxm, then llvm between CLIF and asm. A split
 * offers them all, the view's own first. Written out rather than read off `MENU_ORDER` and `VIEW_NAME`, so that a kind
 * left out of either, a kind out of its place, or a name with more than the kind in it, fails.
 */
describe('what a view offers', () => {
  it('lists every kind in its title menu, by name, in the header’s order, its own marked current', () => {
    expect(titleChoices('tm')).toEqual([
      { kind: 'lambda', name: 'λ', current: false },
      { kind: 'tm', name: 'TM', current: true },
      { kind: 'rxm', name: 'rxm', current: false },
      { kind: 'clif', name: 'clif', current: false },
      { kind: 'llvm', name: 'llvm', current: false },
      { kind: 'asm', name: 'asm', current: false },
    ])
    expect(
      titleChoices('llvm')
        .filter((c) => c.current)
        .map((c) => c.kind),
    ).toEqual(['llvm'])
  })

  it('offers every kind to split into, its own first and the rest in the header’s order', () => {
    expect(splitKinds('lambda')).toEqual(['lambda', 'tm', 'rxm', 'clif', 'llvm', 'asm'])
    expect(splitKinds('llvm')).toEqual(['llvm', 'lambda', 'tm', 'rxm', 'clif', 'asm'])
    expect(splitKinds('asm')).toEqual(['asm', 'lambda', 'tm', 'rxm', 'clif', 'llvm'])
    expect(splitKinds('clif')).toEqual(['clif', 'lambda', 'tm', 'rxm', 'llvm', 'asm'])
    expect(splitKinds('rxm')).toEqual(['rxm', 'lambda', 'tm', 'clif', 'llvm', 'asm'])
  })

  /** **THE ORDER IS THE MENUS' OWN**: the kinds of view, which the linked legs are listed in, keep theirs. */
  it('leaves VIEW_KINDS in LEGS’ order, then llvm', () => {
    expect(VIEW_KINDS).toEqual(['lambda', 'rxm', 'tm', 'clif', 'asm', 'llvm'])
    expect([...MENU_ORDER].sort()).toEqual([...VIEW_KINDS].sort())
  })
})
