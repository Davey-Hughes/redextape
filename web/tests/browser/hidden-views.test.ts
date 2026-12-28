import type { EditorView } from '@codemirror/view'
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { LambdaTrees } from '../../src/lambda-trees'
import { StateDiagram } from '../../src/state-diagram'
import { TmPane } from '../../src/tm-pane'
import type { TmProgram } from '../../src/types'
import { clickWorkspaceItem, compile, linkAt, SHELL, stageTab, tick, until } from './harness'

/**
 * A view off the page costs nothing: a hidden TM view is not handed each compile's machine, and a hidden λ view asks
 * the worker for no tree. In the Stage preset every view but the shown one is off the page.
 */
let view: EditorView
/** The size of the machine `beforeAll`'s own compile seeded a TM view with, before any view was hidden. */
let baselineSize = -1

/** A machine's states and rules, counted together: enough to tell the machines of two different programs apart. */
const sizeOf = (p: TmProgram): number => p.states.reduce((n, s) => n + 1 + s.rules.length, 0)

/** The machines `spy` was handed. A view off the page is told `null` at a compile, which has it let its old one go. */
const machinesOf = (spy: { mock: { calls: (readonly [TmProgram | null, ...unknown[]])[] } }): TmProgram[] =>
  spy.mock.calls.flatMap(([p]) => (p === null ? [] : [p]))

/** Walk the whole virtualized δ table and report whether any row is painted linked. */
async function anyLinkedRow(): Promise<boolean> {
  const table = document.querySelector<HTMLElement>('[data-leaf="tm-0"] .state-table')
  if (table === null) throw new Error('no table')
  let found = false
  for (let s = 0; s <= 60 && !found; s += 1) {
    table.scrollTop = (table.scrollHeight * s) / 60
    table.dispatchEvent(new Event('scroll'))
    await tick()
    found = document.querySelector('[data-leaf="tm-0"] .is-linked') !== null
  }
  return found
}

/** Walk the whole virtualized δ table and collect every row painted linked, by its own text. */
async function linkedSet(): Promise<Set<string>> {
  const table = document.querySelector<HTMLElement>('[data-leaf="tm-0"] .state-table')
  if (table === null) throw new Error('no table')
  const out = new Set<string>()
  for (let s = 0; s <= 60; s += 1) {
    table.scrollTop = (table.scrollHeight * s) / 60
    table.dispatchEvent(new Event('scroll'))
    await tick()
    for (const r of document.querySelectorAll('[data-leaf="tm-0"] .is-linked')) out.add(r.textContent ?? '')
  }
  return out
}

describe('views off the page', () => {
  beforeAll(async () => {
    document.body.innerHTML = SHELL
    view = await (await import('../../src/main')).ready
    const setProgram = vi.spyOn(TmPane.prototype, 'setProgram')
    await compile(view, 'let x: Nat = 40; x + 2')
    const seeded = setProgram.mock.calls.at(-1)?.[0] ?? null
    baselineSize = seeded === null ? -1 : sizeOf(seeded)
    setProgram.mockRestore()
    clickWorkspaceItem('[data-preset="stage"]')
    stageTab('lambda-0')?.click()
  })

  afterEach(() => vi.restoreAllMocks())

  it('does not hand a hidden TM view each compile, and seeds it when it is shown', async () => {
    stageTab('lambda-0')?.click()
    await tick()
    const setProgram = vi.spyOn(TmPane.prototype, 'setProgram')
    await compile(view, 'let y = 1; y + 1')
    expect(machinesOf(setProgram), 'the TM view is off the page').toEqual([])
    stageTab('tm-0')?.click()
    await until(() => machinesOf(setProgram).length > 0, 'the shown TM view to be seeded')
    expect(document.querySelector('[data-leaf="tm-0"] .state-row')).not.toBeNull()
    const seeded = setProgram.mock.calls.at(-1)?.[0] ?? null
    expect(seeded, 'the seeded program is not null').not.toBeNull()
    expect(seeded === null ? -1 : sizeOf(seeded), "the seeded program is this compile's, not the stale one").not.toBe(
      baselineSize,
    )
  })

  // THE STATE DIAGRAM (Plan 7 part 4 spec §8) RIDES THE SAME SEED: its states are grouped when its view is handed a
  // machine and drawn when its view is painted, and a view off the page is neither — so it costs nothing either, per
  // compile or per frame, until its tab is shown.
  it('groups and draws no state diagram for a hidden TM view, and does both once it is shown', async () => {
    stageTab('lambda-0')?.click()
    await tick()
    const group = vi.spyOn(StateDiagram.prototype, 'setProgram')
    const paint = vi.spyOn(StateDiagram.prototype, 'render')
    await compile(view, 'let z = 2; z + 3')
    expect(machinesOf(group), 'no grouping off the page').toEqual([])
    expect(paint, 'no drawing off the page').not.toHaveBeenCalled()
    stageTab('tm-0')?.click()
    await until(() => machinesOf(group).length > 0, 'the shown view to group its states')
    await until(() => document.querySelector('[data-leaf="tm-0"] .program-row') !== null, 'the diagram to draw')
    expect(paint).toHaveBeenCalled()
  })

  it('asks for no λ tree for a hidden λ view', async () => {
    stageTab('tm-0')?.click()
    const want = vi.spyOn(LambdaTrees.prototype, 'want')
    await compile(view, 'let z = 2; z + 2')
    expect(want, 'the λ view is off the page').not.toHaveBeenCalled()
    stageTab('lambda-0')?.click()
    await until(() => want.mock.calls.length > 0, 'the shown λ view to ask for its tree')
  })

  it('reapplies a link made while it was hidden across the compile, once it is shown', async () => {
    stageTab('lambda-0')?.click()
    await tick()
    await compile(view, 'let w = 3; w + 2')
    linkAt(view, 'let w = 3; w + 2'.indexOf('w + 2'))
    await tick()
    stageTab('tm-0')?.click()
    await until(
      () => document.querySelector('[data-leaf="tm-0"] .state-row') !== null,
      'the shown TM view to draw rows',
    )
    expect(await anyLinkedRow(), 'linked rows present in the shown TM view').toBe(true)
  })

  it('reapplies a link made while it was hidden only for the gesture, once it is shown', async () => {
    // Unlike the previous case, the view IS on the page for the compile — only the link gesture
    // itself, right after, finds it hidden. It is not in `unseen`, so `draw()`'s seed block never
    // runs for it; the fan-out in `setLinkTo` is what has to reach it, same as a view that was never
    // hidden at all.
    stageTab('tm-0')?.click()
    await tick()
    await compile(view, 'let v: Nat = 41; v + 2')
    stageTab('lambda-0')?.click()
    await tick()
    linkAt(view, 'let v: Nat = 41; v + 2'.indexOf('v + 2'))
    await tick()
    stageTab('tm-0')?.click()
    await tick()
    expect(await anyLinkedRow(), 'linked rows present in the shown TM view').toBe(true)
  })

  it('shows the current pin, not one left over from before it was hidden, once shown', async () => {
    const src = 'let u: Nat = 43; u + 2'
    const p1 = src.indexOf('43')
    const p2 = src.indexOf('u + 2')
    stageTab('tm-0')?.click()
    await tick()
    await compile(view, src)
    // Pin `43` while the view is on the page, then hide it and move the pin to `u + 2` while it
    // cannot see the change — the view saw the compile, so it is not in `unseen` and `draw()`'s seed
    // block does not run for it either; only the fan-out reaches it, on both links.
    linkAt(view, p1)
    await tick()
    const before = await linkedSet()
    stageTab('lambda-0')?.click()
    await tick()
    linkAt(view, p2)
    await tick()
    stageTab('tm-0')?.click()
    await tick()
    const shown = await linkedSet()
    linkAt(view, p2)
    await tick()
    const expected = await linkedSet()
    // NOT VACUOUS: two empty sets are equal, and so are two pins that mark the same rows.
    expect(expected.size, 'the current pin marks rows').toBeGreaterThan(0)
    expect([...before].sort(), 'the two pins mark different rows').not.toEqual([...expected].sort())
    expect([...shown].sort(), 'the shown view paints the CURRENT pin, not the one it had when hidden').toEqual(
      [...expected].sort(),
    )
  })
})
