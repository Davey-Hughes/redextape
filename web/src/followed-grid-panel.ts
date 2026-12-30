import { createFollowToggle } from './follow-toggle'
import { createPanel, type Panel } from './panel'
import { type GridOptions, type GridRows, VirtualGrid } from './virtual-grid'

/**
 * A `VirtualGrid` as a panel's body, with the permanent `follow` toggle in the panel's header: the TM view's
 * rule table and the rxm, clif, llvm and asm views' listings.
 *
 * **`idPrefix` IS THE CALLER'S**, minted per view class: `aria-activedescendant` names a cell by that id, across the
 * whole page, so no two grids on a page may share a prefix.
 */
export function followedGridPanel(o: {
  readonly name: string
  readonly label: string
  readonly open: boolean
  readonly reattachText: string
  readonly classes: GridOptions['classes']
  readonly idPrefix: string
  /** Whether the grid has anything to follow: with nothing, following means nothing. */
  hasContent(): boolean
  /** Caller-specific reason the follow toggle cannot act right now, or `null` when enabled. */
  followDisabled?(): string | null
  rows(): GridRows
  activate(i: number): void
  /** A gesture on the panel's disclosure, after the grid has redrawn for it. */
  onToggle(open: boolean): void
  /** The panel was drawn open or closed without a disclosure gesture (`Panel.drawOver`). */
  onDrawn?(): void
}): { readonly panel: Panel; readonly grid: VirtualGrid; readonly follow: HTMLButtonElement } {
  // Permanent toggle in the header: clicking while active detaches immediately; clicking while inactive attaches
  // and redraws rather than waiting for the next step.
  const follow = createFollowToggle({
    className: 'table-reattach',
    description: o.reattachText,
    onToggle: () => {
      if (grid.following) grid.detach()
      else grid.attach()
      syncFollow()
    },
  })

  const syncFollow = (): void => {
    const disabledReason = !panel.isOpen()
      ? 'open the panel to follow'
      : !o.hasContent()
        ? 'nothing to follow'
        : (o.followDisabled?.() ?? null)
    follow.sync({ following: grid.following, disabledReason })
  }

  const grid = new VirtualGrid({
    classes: o.classes,
    idPrefix: o.idPrefix,
    isOpen: () => panel.isOpen(),
    rows: () => o.rows(),
    activate: (i) => o.activate(i),
    // Kept in sync here, not only in click handlers, because a draw runs on every frame AND every scroll —
    // the two ways following can change.
    beforeDraw: syncFollow,
  })

  // THE GRID IS A PANEL. `panel.ts` hides the grid's box itself and carries the state in
  // `aria-expanded` rather than relabelling — accessibility item 2 — and keeps the box's `grid` role, labelled
  // by the panel's own toggle. The follow toggle rides in the panel's header, beside the thing it acts on.
  //
  // REDRAW IN BOTH DIRECTIONS: closing must run `beforeDraw` so the permanent toggle disables when the table
  // is closed, and reopening must redraw against the restored viewport height rather than leaving the followed
  // row parked off centre from a zero-height draw.
  const panel = createPanel({
    name: o.name,
    label: o.label,
    body: grid.el,
    open: o.open,
    onToggle: (open) => {
      grid.draw()
      o.onToggle(open)
    },
    onDrawn: () => {
      grid.draw()
      o.onDrawn?.()
    },
  })
  panel.actions.append(follow.el)
  syncFollow()
  return { panel, grid, follow: follow.el }
}
