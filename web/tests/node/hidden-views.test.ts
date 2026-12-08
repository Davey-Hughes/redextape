import { describe, expect, it } from 'vitest'
import { type Arrangements, enter, liveLeaves, treeKey } from '../../src/arrangements'
import { arrangementWords, HIDDEN_EMPTY, hiddenViews } from '../../src/hidden-views'
import { closeLeaf, defaultArrangement, type LayoutNode, setLeafKind } from '../../src/layout'
import type { LeafId, PaneKind } from '../../src/panes'

/**
 * WHAT `hidden ▾` LISTS, AS VALUES — `hidden-views.ts`. Which views are parked is `pane-host.ts`'s to say, from the
 * panes it keeps; these cases hand that in as the page would after the gestures each one names, and the browser tier's
 * `hidden-views.test.ts` holds the page to it.
 */

const leaf = (id: LeafId, pane: PaneKind): LayoutNode => ({ kind: 'leaf', id, pane })
const row = (...children: LayoutNode[]): LayoutNode => ({
  kind: 'split',
  dir: 'row',
  children,
  sizes: children.map(() => 1 / children.length),
})
const parked = (...views: [LeafId, PaneKind][]): ReadonlyMap<LeafId, PaneKind> => new Map(views)
const names = (rows: readonly { name: string }[]): string[] => rows.map((r) => r.name)

/** Source, λ and TM, as their default puts them. */
const THREE = defaultArrangement(['source', 'lambda', 'tm'], 'wide')
/** A switch to `next` from `now`, as `main.ts`'s `switchTo` writes it. */
const switched = (now: { tree: LayoutNode; arrangements: Arrangements }, next: LayoutNode) => enter(now, next)

describe('arrangementWords', () => {
  it('names an arrangement by its toggles’ words, in the header’s order, counting a kind held twice', () => {
    expect(arrangementWords(leaf('source', 'source'))).toBe('source')
    expect(arrangementWords(row(leaf('tm-0', 'tm'), leaf('source', 'source')))).toBe('source and TM')
    expect(
      arrangementWords(
        row(leaf('rxm-0', 'rxm'), leaf('tm-0', 'tm'), leaf('lambda-0', 'lambda'), leaf('pane-1', 'lambda')),
      ),
    ).toBe('λ ×2, TM and rxm')
    expect(arrangementWords(THREE)).toBe('source, λ and TM')
  })
})

describe('hiddenViews', () => {
  it('lists the view a toggle hid as parked, and the arrangement it left as remembered', () => {
    const now = switched({ tree: THREE, arrangements: {} }, closeLeaf(THREE, 'tm-0'))
    const listed = hiddenViews(now.tree, now.arrangements, parked(['tm-0', 'tm']))
    expect(listed.parked).toEqual([{ name: 'TM view', where: 'last shown in source, λ and TM' }])
    expect(listed.remembered).toEqual([{ name: 'source, λ and TM', where: null }])
  })

  it('tells two parked views of one kind apart', () => {
    const two = row(leaf('source', 'source'), leaf('lambda-0', 'lambda'), leaf('pane-1', 'lambda'))
    const now = switched({ tree: two, arrangements: {} }, leaf('source', 'source'))
    const listed = hiddenViews(now.tree, now.arrangements, parked(['lambda-0', 'lambda'], ['pane-1', 'lambda']))
    expect(listed.parked).toEqual([
      { name: 'λ view 1 of 2', where: 'last shown in source and λ ×2' },
      { name: 'λ view 2 of 2', where: 'last shown in source and λ ×2' },
    ])
    expect(names(listed.remembered)).toEqual(['source and λ ×2'])
  })

  /**
   * **ONE VIEW, ONE ROW, WHEREVER IT IS REMEMBERED.** The TM view is parked by the switch from source and TM, and the
   * switch to source and λ then remembers source, λ and TM as well, the same `tm-0` in both.
   */
  it('lists a parked view two remembered trees hold once, where it was last shown', () => {
    const sourceTm = row(leaf('source', 'source'), leaf('tm-0', 'tm'))
    let now = switched({ tree: sourceTm, arrangements: {} }, THREE)
    now = switched(now, closeLeaf(THREE, 'tm-0'))
    expect(Object.keys(now.arrangements), 'precondition: tm-0 is in both').toEqual(['source+tm', 'source+lambda+tm'])
    const listed = hiddenViews(now.tree, now.arrangements, parked(['tm-0', 'tm']))
    expect(listed.parked).toEqual([{ name: 'TM view', where: 'last shown in source, λ and TM' }])
    expect(names(listed.remembered)).toEqual(['source and TM', 'source, λ and TM'])
  })

  /**
   * **THE KIND IS THE KEPT VIEW'S** (the view layouts spec §5.4): a pick in a title changes a view's kind and keeps its
   * id, so the tree it was left in names `pane-2` as TM, and the tree left after it still names it as rxm.
   */
  it('names a parked view by the kind it is, where an older tree names its leaf as another', () => {
    const asTm = row(leaf('source', 'source'), leaf('pane-2', 'tm'))
    const asRxm = setLeafKind(asTm, 'pane-2', 'rxm')
    const arrangements: Arrangements = { 'source+tm': asTm, 'source+rxm': asRxm }
    expect(liveLeaves(leaf('source', 'source'), arrangements).get('pane-2'), 'precondition: live as rxm').toBe('rxm')
    const listed = hiddenViews(leaf('source', 'source'), arrangements, parked(['pane-2', 'tm']))
    expect(listed.parked).toEqual([{ name: 'TM view', where: 'last shown in source and TM' }])
  })

  /** A Stage tab that is not selected is a leaf of the tree on screen, and the list says what the tree says. */
  it('does not list a view of the tree on screen as parked, a Stage tab not selected included', () => {
    const listed = hiddenViews(THREE, {}, parked(['tm-0', 'tm']))
    expect(listed).toEqual({ parked: [], remembered: [] })
  })

  /**
   * **A `✕` CLOSES A VIEW, AND A RELOAD BUILDS NO VIEW OFF THE SCREEN** (spec §5.1): both leave a tree remembered with no
   * parked view in it, and `pane-host.ts` hands in none.
   */
  it('lists an arrangement remembered after a ✕ or a reload under remembered arrangements alone', () => {
    const closed = enter({ tree: THREE, arrangements: {} }, closeLeaf(THREE, 'tm-0'))
    expect(hiddenViews(closed.tree, closed.arrangements, parked())).toEqual({
      parked: [],
      remembered: [{ name: 'source, λ and TM', where: null }],
    })
  })

  it('lists the source view as parked where a switch parked it', () => {
    const now = switched({ tree: THREE, arrangements: {} }, closeLeaf(THREE, 'source'))
    const listed = hiddenViews(now.tree, now.arrangements, parked(['source', 'source']))
    expect(listed.parked).toEqual([{ name: 'source view', where: 'last shown in source, λ and TM' }])
  })

  it('lists parked views in the header’s order of kinds, and the remembered ones in the order they were left', () => {
    const all = row(leaf('source', 'source'), leaf('rxm-0', 'rxm'), leaf('tm-0', 'tm'), leaf('lambda-0', 'lambda'))
    let now = switched({ tree: all, arrangements: {} }, leaf('source', 'source'))
    now = switched(now, row(leaf('source', 'source'), leaf('pane-9', 'asm')))
    now = switched(now, leaf('source', 'source'))
    const listed = hiddenViews(
      now.tree,
      now.arrangements,
      parked(['rxm-0', 'rxm'], ['pane-9', 'asm'], ['tm-0', 'tm'], ['lambda-0', 'lambda']),
    )
    expect(names(listed.parked)).toEqual(['λ view', 'TM view', 'rxm view', 'asm view'])
    expect(names(listed.remembered)).toEqual(['source, λ, TM and rxm', 'source and asm'])
  })

  /** `enter` and `parseWorkspace` keep the tree on screen out of the record; the list does not lean on that alone. */
  it('never lists the arrangement on screen as remembered', () => {
    const listed = hiddenViews(THREE, { [treeKey(THREE)]: THREE }, parked())
    expect(listed.remembered).toEqual([])
  })

  it('says each group is empty in words of its own', () => {
    expect(hiddenViews(THREE, {}, parked())).toEqual({ parked: [], remembered: [] })
    expect(HIDDEN_EMPTY.parked).not.toBe(HIDDEN_EMPTY.remembered)
  })
})
