import { type Arrangements, treeKey } from './arrangements'
import { HEADER_ORDER, KIND_WORD, type LayoutNode, leaves } from './layout'
import type { LeafId, PaneKind } from './panes'

/**
 * WHAT THE `views` TOGGLES KEEP OFF THE SCREEN, AS THE HEADER'S `hidden ▾` LISTS IT: the views a switch parked and the
 * arrangements the workspace remembers (the view layouts spec §4.2 and §5.1). **READ-ONLY**: a row is text, and
 * nothing here or in the list it fills selects, restores or moves anything.
 *
 * A value in and a value out, as `arrangements.ts` is, so the node tier holds what the list says. Which views are
 * parked is not a fact about the trees, and is handed in: `pane-host.ts`'s `parked` answers it from the panes it keeps.
 */

/** One line of the list: what it names, and where that is, or `null` where the name says it all. */
export type HiddenRow = { readonly name: string; readonly where: string | null }

/** The two groups of `hidden ▾`, each in the order its rows are listed. */
export type HiddenViews = { readonly parked: readonly HiddenRow[]; readonly remembered: readonly HiddenRow[] }

/**
 * An arrangement as the list names it: its kinds in the header's order, each by its toggle's word, with how many views
 * it holds of a kind where that is more than one — `source and TM`, `source, λ ×2 and TM`.
 *
 * **THE TOGGLES' WORDS AND ORDER**, `shownSentence`'s, since a row says which toggles would bring that arrangement
 * back.
 */
export function arrangementWords(tree: LayoutNode): string {
  const kinds = leaves(tree).map((l) => l.pane)
  const words = HEADER_ORDER.filter((k) => kinds.includes(k)).map((k) => {
    const n = kinds.filter((kind) => kind === k).length
    return n > 1 ? `${KIND_WORD[k]} ×${n}` : KIND_WORD[k]
  })
  const last = words.pop()
  return words.length === 0 ? (last ?? '') : `${words.join(', ')} and ${last}`
}

/**
 * What `hidden ▾` lists for the tree on screen, the arrangements remembered beside it, and `parked`, each view a switch
 * took off the screen that is still kept, by its leaf and kind.
 *
 * **ONE ROW A PARKED VIEW, BY ITS LEAF**, so a view two remembered trees hold is listed once, numbered where two are of
 * one kind, and placed in the last remembered tree that holds the leaf AS THAT KIND (§5.4). A leaf of the tree on
 * screen, a Stage tab included, is never parked. **REMEMBERED ARRANGEMENTS KEEP THE RECORD'S ORDER AND NEVER THE ONE
 * ON SCREEN**; after a `✕` or a reload one can hold no parked view, and is listed alone.
 */
export function hiddenViews(
  tree: LayoutNode,
  arrangements: Arrangements,
  parked: ReadonlyMap<LeafId, PaneKind>,
): HiddenViews {
  const onScreen = new Set(leaves(tree).map((l) => l.id))
  const kept = [...parked].filter(([id]) => !onScreen.has(id))
  const remembered = Object.entries(arrangements).filter(([key]) => key !== treeKey(tree))
  const lastIn = (id: LeafId, kind: PaneKind): string | null => {
    const holds = remembered.filter(([, t]) => leaves(t).some((l) => l.id === id && l.pane === kind))
    const last = holds[holds.length - 1]
    return last === undefined ? null : `last shown in ${arrangementWords(last[1])}`
  }
  const rows = HEADER_ORDER.flatMap((kind) => {
    const ofKind = kept.filter(([, k]) => k === kind)
    return ofKind.map(([id], i) => ({
      name: ofKind.length > 1 ? `${KIND_WORD[kind]} view ${i + 1} of ${ofKind.length}` : `${KIND_WORD[kind]} view`,
      where: lastIn(id, kind),
    }))
  })
  return {
    parked: rows,
    remembered: remembered.map(([, t]) => ({ name: arrangementWords(t), where: null })),
  }
}

/** What each group says when it has no row. */
export const HIDDEN_EMPTY = {
  parked: 'none: the toggles keep no view off the screen',
  remembered: 'none: a toggle remembers the arrangement it leaves',
} as const
