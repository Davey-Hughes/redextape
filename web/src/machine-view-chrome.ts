import { flagsBox } from './flags-box'
import { flagsMenu } from './flags-menu'
import type { Dir } from './layout'
import { callStackPanel, heapPanel } from './machine-panels'
import { MachineRow, WORD_COLUMNS } from './machine-row'
import type { PaneChoice, PaneEvents, SplitChoices } from './pane-chrome'
import type { Panel } from './panel'
import { PanelStack, type Shares } from './panel-stack'
import type { ViewKind } from './panes'
import { stepControls } from './step-controls'
import { type ViewHeader, type ViewMenu, viewHeader, viewMenu } from './view-header'

/**
 * The chrome the TM, rxm, CLIF, llvm and asm views share: the header, the step strip, the `⋯` menu, and the members
 * that hand off to them. A view builds its panels after `super()`, then hands its body to `mount`, or its listing and
 * values to `mountMachineLayout`, which makes the rest.
 *
 * **THE CONSTRUCTOR CALLS NOTHING A VIEW OVERRIDES.** A subclass's private fields do not exist until `super()` returns,
 * so an override reached from here would throw on its first read of one.
 */
export abstract class MachineViewChrome {
  /** The view's header — `LambdaPane`'s `#header`, the same component. */
  protected readonly header: ViewHeader
  protected readonly steps: ReturnType<typeof stepControls>
  /** The view's `⋯` menu and `✕` — `LambdaPane.#menu`'s twin. */
  protected readonly menu: ViewMenu
  /**
   * What this pane's split menus offer — `LambdaPane.#choices`'s twin, whose doc carries the argument for the starting
   * value and for reading it through a thunk rather than handing it over once.
   */
  #choices: SplitChoices = { sourceAvailable: false }

  /** The view's compile flags, its box's and its `⋯`'s, brought to the line in force; nothing where it has none. */
  protected readonly syncFlags: () => void

  /** `kind` is the view's own, which its title names. */
  constructor(kind: ViewKind, on: PaneEvents) {
    this.header = viewHeader(kind, on.pick)
    this.steps = stepControls(on)
    this.menu = viewMenu(this.header.actions, {
      ...(on.splitRow !== undefined && on.splitColumn !== undefined
        ? { split: (dir: Dir, c: PaneChoice) => (dir === 'row' ? on.splitRow?.(c) : on.splitColumn?.(c)) }
        : {}),
      kind,
      ...(on.close !== undefined ? { close: on.close } : {}),
      ...(on.move !== undefined ? { move: on.move } : {}),
      choices: () => this.#choices,
    })
    if (on.flags === undefined) {
      this.syncFlags = () => {}
      return
    }
    const box = flagsBox(on.flags)
    const settings = flagsMenu(this.menu, on.flags, box, on.asmIntent)
    // THE FIRST OF THE VIEW'S ACTIONS: `viewMenu` puts `⋯` after whatever the view has there.
    this.header.actions.prepend(box.el)
    this.syncFlags = () => {
      box.sync()
      settings.sync()
    }
  }

  /** Put the view on the page: the step strip in the header, then the header and `body` in `host`. */
  protected mount(host: HTMLElement, body: HTMLElement): void {
    this.header.steps.append(this.steps.el)
    host.replaceChildren(this.header.el, body)
  }

  /** Mount a listing and its machine state, then let the row fit the mounted host. */
  protected mountMachineLayout(
    host: HTMLElement,
    kind: 'rxm' | 'clif' | 'llvm' | 'asm',
    listing: Panel,
    values: Panel,
    panels: { readonly stack?: boolean; readonly heap?: boolean },
    sizes: Shares,
    on: PaneEvents,
  ) {
    const stack = callStackPanel({
      name: 'stack',
      label: 'call stack',
      open: panels.stack ?? true,
      onToggle: (open) => on.panel?.('stack', open),
    })
    const heap = heapPanel({
      name: 'heap',
      label: 'heap',
      open: panels.heap ?? true,
      onToggle: (open) => on.panel?.('heap', open),
    })
    // rxm needs extra room for saved locals in frames and lists of registers pointing to heap cells.
    const columns = kind === 'rxm' ? ([18, 18, 18] as const) : WORD_COLUMNS
    const row = new MachineRow({
      values,
      stack: stack.panel,
      heap: heap.panel,
      columns,
      // llvm's row has as much of the height as its listing, where the others' have half: the temporaries' room is over
      // the slots, and in half the listing's height it leaves almost none of them in sight.
      share: kind === 'llvm' ? 2 : 1,
    })

    const body = document.createElement('div')
    body.className = `${kind}-pane`
    body.append(listing.el, row.el, row.stackRegion, row.heapRegion)
    this.mount(host, body)

    const panelStack = new PanelStack(
      [
        {
          name: 'listing',
          label: 'listing',
          el: listing.el,
          share: 2,
          panels: [listing],
          bodies: () => [listing.body],
        },
        ...row.regions,
      ],
      sizes,
      (next) => on.panelSizes?.(next),
    )
    row.follow(host, panelStack)
    return { body, row, stack, heap, panelStack }
  }

  /** The `steps` switch, per `PaneView.setStepsShown` — the view's header owns the slot. */
  setStepsShown(shown: boolean): void {
    this.header.setStepsShown(shown)
  }

  /**
   * Which layout gestures this pane currently offers, and what a split may create. Same shape and same
   * contract as `LambdaPane.setLayoutControls`; that method's doc carries the argument for driving this
   * from the draw pass `draw.ts`'s `createDraw` builds rather than from the pane, and
   * `PaneView.setLayoutControls` carries the argument for `choices` riding this call. Neither is
   * repeated here.
   */
  setLayoutControls(canClose: boolean, tiled: boolean, choices: SplitChoices): void {
    this.#choices = choices
    this.menu.setLayout(canClose, tiled)
  }
}
