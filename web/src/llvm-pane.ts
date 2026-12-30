import { widestPc } from './clif-view'
import type { ControlState } from './controls'
import { ListingPanel } from './listing-panel'
import { appendTokens, tokenClass } from './listing-tokens'
import {
  BLOCK_LABEL,
  GROUPS_ROOMS,
  LLVM_COPY,
  type LlvmRows,
  llvmHeap,
  llvmRows,
  llvmStack,
  llvmTokens,
  llvmValues,
  setupAt,
} from './llvm-view'
import {
  type HeapView,
  type MachinePanel,
  type RoomPanel,
  type StackView,
  type ValuesView,
  valuesPanel,
} from './machine-panels'
import { MachineViewChrome } from './machine-view-chrome'
import { NoticeLine, packageNotice } from './package-notice'
import type { PaneEvents } from './pane-chrome'
import type { Shares } from './panel-stack'
import type { LlvmCompiled } from './protocol'
import type { PaneView } from './sessions'
import type { LlvmProgram, LlvmSetup, LlvmState } from './types'
import { DEFAULT_LLVM_DISPLAY, type LlvmDisplay } from './workspace'

/**
 * Mints each view a number for its ids: its listing's prefix for its cells' ids, which `aria-activedescendant` names,
 * and its description's id, which `aria-describedby` names.
 */
let listingsMinted = 0

/** Which panels a view has, by the name each is stored under in the workspace (`panes.ts`'s `LEG_PANELS`). */
export type LlvmPanels = Partial<Record<'listing' | 'values' | 'stack' | 'heap', boolean>>

/**
 * The llvm view: the module the LLVM backend builds from the rxm program, and the frame of its run at the displayed
 * step. **THE CLIF VIEW'S SHAPE, WITH ITS OWN ROWS** (`llvm-view.ts`), and a first group in its values.
 */
export class LlvmPane extends MachineViewChrome implements PaneView<LlvmState> {
  #on: PaneEvents
  #program: LlvmCompiled | null = null
  /** The program `#program` carries and its module's rows, or `null` for none. */
  #shown: { readonly program: LlvmProgram; readonly rows: LlvmRows } | null = null
  /** The view's own settings, as a clif view's layout is its own. */
  #display: LlvmDisplay
  /** The item of the row that runs next, or `null` for none: where it is an instruction's, its opcode is its name. */
  #next: number | null = null
  /** The setup about to run as one step, whose lines are all tinted, or `null` for none. */
  #setup: LlvmSetup | null = null
  #frame: LlvmState | null = null
  /** Whether `#frame` is the run's result, which the values and the heap mark: `setResult`. */
  #result = false
  #listing: ListingPanel
  #values: RoomPanel<ValuesView>
  #stack: MachinePanel<StackView>
  #heap: RoomPanel<HeapView>
  /** What the listing says instead of its lines. */
  #notice: NoticeLine

  /**
   * `panels`, `sizes` and `display` are the view's stored panel state, shares and display settings, read once here; a
   * later change of any is reported through `on.panel`, `on.panelSizes` and `on.llvmDisplay`.
   */
  constructor(
    host: HTMLElement,
    on: PaneEvents,
    panels: LlvmPanels = {},
    sizes: Shares = {},
    display: LlvmDisplay = DEFAULT_LLVM_DISPLAY,
  ) {
    super('llvm', on)
    this.#on = on
    this.#display = display
    this.menu.addCheck('llvm-step-setup', 'step through setup', {
      on: () => this.#display.stepSetup === true,
      set: (stepSetup) => this.#setDisplay({ stepSetup }),
      hint: LLVM_COPY.setup,
      apart: true,
    })
    const minted = listingsMinted++
    this.#listing = new ListingPanel({
      name: 'listing',
      label: 'listing',
      open: panels.listing ?? true,
      reattachText: 'follow current instruction',
      classes: { box: 'clif-listing llvm-listing', spacer: 'clif-spacer', rows: 'clif-rows', row: 'clif-row' },
      cellClass: 'clif-cell',
      idPrefix: `llvm-grid-${minted}`,
      fillInstr: (ordinal, cell, row) => this.#fillInstr(ordinal, cell, row),
      fillLabel: (name, cell) => this.#fillLabel(name, cell),
      // A ROW WITH NO PC LINKS NOTHING: it clears the pin and says nothing, as a CLIF row with no srcloc does
      // (`link-wiring.ts`'s `linkInstr`).
      activate: (ordinal) => on.linkInstr?.(this.#shown?.rows.pcOf(ordinal) ?? null),
      onToggle: (open) => on.panel?.('listing', open),
    })
    const { panel } = this.#listing
    this.#notice = new NoticeLine(panel, LLVM_COPY, 'llvm-retry', () => on.llvmLoad?.retry())
    // **WHAT A STEP IS, A DESCRIPTION OF THE LISTING'S DISCLOSURE**, on its keyboard path and in its tooltip, so the
    // view says it whatever its listing holds and adds no stop to the Tab order. HIDDEN, NOT VISUALLY HIDDEN, for
    // `editor-tab.ts`'s reason: `aria-describedby` reads a hidden element all the same. NOT THE NOTICE, which comes and
    // goes with the module, nor `follow`'s tooltip, which is about following.
    const steps = document.createElement('p')
    steps.id = `llvm-steps-${minted}`
    steps.className = 'llvm-steps'
    steps.hidden = true
    steps.textContent = LLVM_COPY.steps
    panel.toggle.after(steps)
    panel.toggle.setAttribute('aria-describedby', steps.id)
    panel.toggle.title = LLVM_COPY.steps

    this.#values = valuesPanel(
      {
        name: 'values',
        label: 'values',
        open: panels.values ?? true,
        onToggle: (open) => on.panel?.('values', open),
      },
      { groups: GROUPS_ROOMS },
    )

    const { stack, heap } = this.mountMachineLayout(host, 'llvm', panel, this.#values.panel, panels, sizes, on)
    this.#stack = stack
    this.#heap = heap
    this.#draw()
  }

  /**
   * The program's module, or why it has none; `null` while none has come, which the view says is loading. Its rows do
   * not change as the run moves. The values and the heap forget the room they needed, which was another module's run.
   */
  setProgram(p: LlvmCompiled | null): void {
    this.#program = p
    this.#shown = p !== null && 'program' in p ? { program: p.program, rows: llvmRows(p.program.listing) } : null
    this.#listing.setSource(this.#shown?.rows.source ?? null)
    // EVERY FRAME'S PC AS WIDE AS THE MODULE'S WIDEST LABEL, for `ClifPane`'s reason: the running frame's changes at a
    // step that neither calls nor returns.
    this.#stack.panel.body.style.setProperty(
      '--ret-room',
      `${this.#shown === null ? 0 : widestPc(this.#shown.program.listing.lines)}ch`,
    )
    this.#values.forget()
    this.#heap.forget()
    this.#frame = null
    this.#draw()
  }

  /** Mark every line of the rxm `pcs` a link pinned: `ListingPanel.setLink`. */
  setLink(pcs: readonly number[], scrollTo: boolean): void {
    this.#listing.setLink(this.#ordinalsOf(pcs), scrollTo)
  }

  /** Mark every line of the rxm `pcs` the running focus names: `ListingPanel.setFocus`. */
  setFocus(pcs: readonly number[]): void {
    this.#listing.setFocus(this.#ordinalsOf(pcs))
  }

  /** Whether the frame the next `render` draws is the run's result: `ClifPane.setResult`. */
  setResult(on: boolean): void {
    this.#result = on
  }

  render(frame: LlvmState | null, controls: ControlState): void {
    this.#frame = frame
    this.steps.update(controls)
    this.syncFlags()
    this.#draw()
  }

  /** Mark the frame shown as `display` has it, and report it: the step shown is the same, whichever frames are stops. */
  #setDisplay(display: LlvmDisplay): void {
    this.#display = display
    this.#draw()
    this.#on.llvmDisplay?.(display)
  }

  #draw(): void {
    this.#notice.draw(
      packageNotice(LLVM_COPY, this.#on.llvmLoad?.state() ?? 'idle', this.#program, this.#on.legReason?.() ?? ''),
    )
    const frame = this.#frame
    const ordinal = (line: number | null) => (line === null ? null : (this.#shown?.rows.ordinalOf(line) ?? null))
    const program = this.#shown?.program
    const next = frame?.next ?? null
    // A SETUP TAKEN AS ONE STEP IS WHAT RUNS NEXT, WHOLE, at a frame inside it too, which a link or another view can
    // show: its label is the row marked and followed, so the block's start stays in view.
    this.#setup = program === undefined || this.#display.stepSetup === true ? null : setupAt(program, next)
    this.#next = ordinal(this.#setup?.first ?? next)
    // ONCE THE RUN HAS ENDED `next` IS NULL AND `at` IS THE LINE IT ENDED AT, which the listing follows unmarked, as the
    // clif view's does.
    const stood = this.#next ?? ordinal(frame?.at ?? null)
    this.#listing.show(this.#next, frame?.step ?? null, { follow: stood })
    const drawn = frame !== null && program !== undefined
    this.#values.show(drawn ? llvmValues(frame, program.temps_room, this.#result) : null)
    this.#stack.show(drawn ? llvmStack(frame, program.listing) : null)
    this.#heap.show(drawn ? llvmHeap(frame, this.#result) : null)
  }

  /** Every line of each of `pcs`, none while the view has no module. */
  #ordinalsOf(pcs: readonly number[]): number[] {
    const rows = this.#shown?.rows
    return rows === undefined ? [] : pcs.flatMap((pc) => rows.ordinalsOfPc(pc))
  }

  /** A line of the module, as LLVM prints it, coloured as the other listings are (`llvmTokens`). */
  #fillInstr(ordinal: number, cell: HTMLElement, row: HTMLElement): void {
    const shown = this.#shown
    const at = shown?.rows.lineOf[ordinal] ?? -1
    const setup = this.#setup
    if (setup !== null && setup.first <= at && at <= setup.last) row.classList.add('is-setup')
    cell.append(llvmLine(shown?.program.listing.lines[at]?.text ?? '', ordinal === this.#next))
  }

  /** A function's `define`, named by its line's index, drawn as the clif view's function row is, and coloured. */
  #fillLabel(name: string, cell: HTMLElement): void {
    const line = this.#shown?.program.listing.lines[Number(name)]
    if (line === undefined) return
    cell.classList.add('is-function')
    cell.append(llvmLine(line.text, false))
  }
}

/**
 * A line of the module as one span of its coloured tokens. **ONE SPAN, NOT THE TOKENS LAID IN THE CELL**: the cut-text
 * tooltip reads a cell's parts and puts a space where an element meets another part with none between them
 * (`cut-text.ts`'s `reads`), so a cell of bare token spans would read `store i64 0, ptr %r1` as
 * `store i64 0 , ptr %r1`.
 *
 * **THE ROW'S NAME** (`rowName`'s in the other views) is a block's label, so its colon is not marked, and the opcode of
 * the line about to run, `next`. **OF NO OTHER INSTRUCTION**: the running focus underlines the name of every row of its
 * construct, and would underline the opcode of each line of a block beside the block's label.
 */
function llvmLine(text: string, next: boolean): HTMLElement {
  const span = document.createElement('span')
  span.className = 'llvm-line'
  appendTokens(span, llvmTokens(text))
  const name = BLOCK_LABEL.test(text)
    ? span.firstElementChild
    : next
      ? span.querySelector(`.${tokenClass('mnemonic')}`)
      : null
  name?.classList.add('row-name')
  return span
}
