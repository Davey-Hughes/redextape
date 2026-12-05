import { describe, expect, it } from 'vitest'
import type { ControlState } from '../../src/controls'
import { PaneCollection, type PaneEntry, storedPanels } from '../../src/panes'
import type { Leg } from '../../src/protocol'
import type { SessionId } from '../../src/session-client'
import type { PaneOption, PaneView, ViewBinding } from '../../src/sessions'
import { PaneSlot } from '../../src/sessions'
import type { LambdaState, RxmState, TmState } from '../../src/types'

/**
 * THE COLLECTION, DRIVEN WITHOUT A DOM.
 *
 * The claim under test is that `of` and `ofSession` select by kind AND by binding, because that is
 * what lets a reply's `setProgram` loop reach every TM pane on the session whose worker sent the
 * reply and no others. A collection that returned everything would silently repaint the wrong
 * session's pane.
 */

function fakePane<T>(): PaneView<T> & { frames: (T | null)[] } {
  const frames: (T | null)[] = []
  return {
    frames,
    render(frame: T | null, _c: ControlState) {
      frames.push(frame)
    },
    setBindings(_o: PaneOption[], _c: ViewBinding) {},
    setLayoutControls(_canClose: boolean, _canSplit: boolean) {},
    setStepsShown(_shown: boolean) {},
  }
}

/** A host with no document behind it — the collection stores the reference and never touches it. */
const fakeHost = () => ({}) as HTMLElement

function lambdaEntry(id: string, session: SessionId): PaneEntry<'lambda'> {
  return { id, kind: 'lambda', slot: new PaneSlot('lambda', session), pane: fakePane<LambdaState>(), host: fakeHost() }
}

function tmEntry(id: string, session: SessionId): PaneEntry<'tm'> {
  return { id, kind: 'tm', slot: new PaneSlot('tm', session), pane: fakePane<TmState>(), host: fakeHost() }
}

function rxmEntry(id: string, session: SessionId): PaneEntry<'rxm'> {
  return { id, kind: 'rxm', slot: new PaneSlot('rxm', session), pane: fakePane<RxmState>(), host: fakeHost() }
}

/** An llvm view's entry: a kind of its own, on the rxm leg. */
function llvmEntry(id: string, session: SessionId): PaneEntry<'llvm'> {
  return { id, kind: 'llvm', slot: new PaneSlot('rxm', session, 'llvm'), pane: fakePane<RxmState>(), host: fakeHost() }
}

describe('PaneCollection', () => {
  it('selects by kind', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    panes.add(tmEntry('c', 'source'))

    expect(panes.of('lambda').map((p) => p.id)).toEqual(['a', 'b'])
    expect(panes.of('tm').map((p) => p.id)).toEqual(['c'])
  })

  it('selects by kind AND session, which is what stops one session repainting another', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'second'))

    expect(panes.ofSession('lambda', 'source').map((p) => p.id)).toEqual(['a'])
    expect(panes.ofSession('lambda', 'second').map((p) => p.id)).toEqual(['b'])
  })

  it('follows a rebind rather than caching the binding it was added with', () => {
    const panes = new PaneCollection()
    const entry = lambdaEntry('a', 'source')
    panes.add(entry)
    expect(panes.ofSession('lambda', 'second')).toEqual([])

    entry.slot.rebind('second')

    expect(panes.ofSession('lambda', 'source')).toEqual([])
    expect(panes.ofSession('lambda', 'second').map((p) => p.id)).toEqual(['a'])
  })

  // For a leg with no pane, the answer `active` has to give is `undefined` rather than a throw — see
  // the method's own doc.
  it('answers undefined for a leg with no pane rather than throwing', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    expect(panes.active('tm')).toBeUndefined()
    panes.remove('a')
    expect(panes.active('lambda')).toBeUndefined()
  })

  it('answers first-in-insertion-order for a leg holding several', () => {
    const panes = new PaneCollection()
    panes.add(tmEntry('c', 'source'))
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    expect(panes.active('lambda')?.id).toBe('a')
    expect(panes.active('tm')?.id).toBe('c')
  })

  it('throws on a duplicate id, mirroring SessionRegistry.add', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    expect(() => panes.add(lambdaEntry('a', 'source'))).toThrow(/already/)
  })

  it('is idempotent on remove', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.remove('a')
    expect(() => panes.remove('a')).not.toThrow()
    expect(panes.size).toBe(0)
  })

  it('iterates in insertion order', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('c', 'source'))
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    expect(panes.all().map((p) => p.id)).toEqual(['c', 'a', 'b'])
  })

  it('returns a registered pane by its id', () => {
    const panes = new PaneCollection()
    const entry = lambdaEntry('a', 'source')
    panes.add(entry)
    expect(panes.get('a')).toBe(entry)
  })

  it('returns undefined for an unknown id', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    expect(panes.get('unknown')).toBeUndefined()
  })

  it('stops returning a pane after remove', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    expect(panes.get('a')).toBeDefined()
    panes.remove('a')
    expect(panes.get('a')).toBeUndefined()
  })
})

describe('active', () => {
  it('falls back to insertion order when nothing is marked', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    expect(panes.active('lambda')?.id).toBe('a')
  })

  it('returns the marked pane', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    panes.markActive('b')
    expect(panes.active('lambda')?.id).toBe('b')
  })

  it('falls back when the marked pane was removed', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    panes.markActive('b')
    panes.remove('b')
    expect(panes.active('lambda')?.id).toBe('a')
  })

  it('falls back when the marked leaf changed leg', () => {
    // THE KIND CHANGE. `markActive` recorded lambda -> 'b'; 'b' is now a TM pane under the same id,
    // so it is no longer an answer to "which lambda pane is active". Design §4.2c.
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    panes.markActive('b')
    panes.remove('b')
    panes.add(tmEntry('b', 'source'))
    expect(panes.active('lambda')?.id).toBe('a')
    expect(panes.active('tm')?.id).toBe('b')
  })

  it('is undefined for a leg with no pane', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    expect(panes.active('tm')).toBeUndefined()
  })

  it('ignores a mark for an id it does not hold', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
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
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    panes.add(lambdaEntry('c', 'source'))
    const arranged = (e: PaneEntry<'lambda'>) => e.id !== 'c'
    panes.markActive('b')
    panes.markActive('c')
    expect(panes.active('lambda')?.id).toBe('c')
    expect(panes.active('lambda', arranged)?.id).toBe('b')
  })

  it('falls back to insertion order among the panes the reader accepts', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    panes.markActive('a')
    expect(panes.active('lambda', (e) => e.id !== 'a')?.id).toBe('b')
    expect(panes.active('lambda', () => false)).toBeUndefined()
  })

  it('forgets a removed pane’s place in the focus order', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    panes.markActive('b')
    panes.remove('b')
    panes.add(lambdaEntry('b', 'source'))
    expect(panes.active('lambda')?.id).toBe('a')
  })
})

/**
 * `shown`: `active`, among the panes on the page. The collection is told which those are rather than
 * reading the DOM, so the test names them by id.
 */
/**
 * **AN LLVM VIEW IS ITS KIND'S, NOT ITS LEG'S.** It binds the rxm leg, and a reader of the rxm views takes each one as
 * an rxm view, its pane an `RxmPane`, so `of`, `ofSession` and `active` answer by the entry's kind.
 */
describe('an llvm view, which binds the rxm leg', () => {
  it('is of llvm, and not of rxm', () => {
    const panes = new PaneCollection()
    panes.add(llvmEntry('l', 'source'))
    panes.add(rxmEntry('r', 'source'))
    expect(panes.of('rxm').map((p) => p.id)).toEqual(['r'])
    expect(panes.of('llvm').map((p) => p.id)).toEqual(['l'])
  })

  it('is of llvm on its own session, and not of rxm there', () => {
    const panes = new PaneCollection()
    panes.add(llvmEntry('l', 'source'))
    panes.add(rxmEntry('r', 'source'))
    panes.add(llvmEntry('m', 'second'))
    expect(panes.ofSession('rxm', 'source').map((p) => p.id)).toEqual(['r'])
    expect(panes.ofSession('llvm', 'source').map((p) => p.id)).toEqual(['l'])
    expect(panes.ofSession('llvm', 'second').map((p) => p.id)).toEqual(['m'])
  })

  it('is the active llvm view, and never the active rxm one, focused last or not', () => {
    const panes = new PaneCollection()
    panes.add(llvmEntry('l', 'source'))
    panes.add(rxmEntry('r', 'source'))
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
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    panes.markActive('b')
    expect(panes.shown('lambda', onPage('a', 'b'))?.id).toBe('b')
  })

  it('is the first pane on the page when the active one is not', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.add(lambdaEntry('b', 'source'))
    panes.add(lambdaEntry('c', 'source'))
    panes.markActive('a')
    expect(panes.shown('lambda', onPage('c'))?.id).toBe('c')
  })

  it('is undefined when no pane on the leg is on the page', () => {
    const panes = new PaneCollection()
    panes.add(lambdaEntry('a', 'source'))
    panes.add(tmEntry('b', 'source'))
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
