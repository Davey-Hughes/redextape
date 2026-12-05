import type { ControlState } from './controls'
import { ListingPanel } from './listing-panel'
import {
  LLVM_COPY,
  type LlvmAnswer,
  type LlvmNotice,
  type LlvmRows,
  llvmMarks,
  llvmNotice,
  llvmRows,
} from './llvm-view'
import { MachineViewChrome } from './machine-view-chrome'
import type { PaneEvents } from './pane-chrome'
import type { LlvmListing, RxmState } from './types'

/** Mints each view's listing a prefix for its cells' ids, which `aria-activedescendant` names. */
let listingsMinted = 0

/** Which panels a view has, by the name each is stored under in the workspace (`workspace.ts`'s `Panels`). */
export type LlvmPanels = { readonly listing?: boolean }

/**
 * The llvm view (LLVM IR view design §4): the module the LLVM backend builds from the program, one listing, drawn over
 * the rxm leg's frames. **A VIEW OF THE RXM LEG**, so its step bar is rxm's and it has no history of its own.
 *
 * `LlvmPane` SATISFIES `PaneView<RxmState>`, as the rxm view does, with no `implements PaneView` clause:
 * `sessions.ts`'s `PaneView` doc says why the parameterisation is the check.
 */
export class LlvmPane extends MachineViewChrome {
  #on: PaneEvents
  #listing: ListingPanel
  /** What the listing says instead of its lines: a `status` region, so a change of what it says is read out. */
  #notice: HTMLElement
  /** What the notice says now, so a draw that says the same leaves it, and a reader hears it once. */
  #said: string | null = null
  /** The module of the session this view shows, or why it has none, as the page's store last told it: `setAnswer`. */
  #answer: LlvmAnswer | null = null
  /** The module drawn, and its rows, or `null` while the view has none. */
  #shown: { readonly ir: LlvmListing; readonly rows: LlvmRows } | null = null
  /** The items of the instruction about to run, every one of its pc's, marked current. */
  #current: ReadonlySet<number> = new Set()
  #frame: RxmState | null = null
  /**
   * The rxm pcs a link pinned and the running focus names, kept as pcs: `ListingPanel` marks items, and a new module is
   * new items, so each is mapped through the rows again when one comes.
   */
  #linked: readonly number[] = []
  #focused: readonly number[] = []

  /** `panels` is the view's stored panel state, read once here; a later toggle is reported through `on.panel`. */
  constructor(host: HTMLElement, on: PaneEvents, panels: LlvmPanels = {}) {
    super(on)
    this.#on = on
    this.#notice = document.createElement('p')
    this.#notice.className = 'clif-notice'
    this.#notice.setAttribute('role', 'status')
    this.#listing = new ListingPanel({
      name: 'listing',
      label: 'listing',
      open: panels.listing ?? true,
      reattachText: 'follow current instruction',
      classes: { box: 'clif-listing llvm-listing', spacer: 'clif-spacer', rows: 'clif-rows', row: 'clif-row' },
      cellClass: 'clif-cell',
      idPrefix: `llvm-grid-${listingsMinted++}`,
      fillInstr: (ordinal, cell, row) => this.#fillInstr(ordinal, cell, row),
      fillLabel: (name, cell) => this.#fillLabel(name, cell),
      // A ROW WITH NO PC LINKS NOTHING (LLVM IR view design §4, *Links*): it clears the pin and says nothing, as a CLIF
      // row with no srcloc does (`link-wiring.ts`'s `linkInstr`).
      activate: (ordinal) => on.linkInstr?.(this.#shown?.rows.pcOf(ordinal) ?? null),
      onToggle: (open) => on.panel?.('listing', open),
    })
    const body = document.createElement('div')
    body.className = 'llvm-pane'
    body.append(this.#listing.panel.el)
    this.mount(host, body)
    this.#drawNotice()
  }

  /**
   * The module of the session this view shows, or why it has none, or `null` while it has no answer. **A NEW MODULE
   * IS NEW ROWS**, drawn at the frame the view last drew; the same module again changes nothing. `null` drops the
   * pin, each time it comes, as a new program does.
   */
  setAnswer(answer: LlvmAnswer | null): void {
    this.#answer = answer
    // **NO ANSWER IS A NEW PROGRAM**, which a pin on the old one does not outlive: a recompile with no edit, a width
    // picked, drops the pin without telling the views. A pin made after it, before the module comes, is kept.
    if (answer === null) this.#linked = []
    const ir = answer !== null && 'ir' in answer ? answer.ir : null
    if (ir !== (this.#shown?.ir ?? null)) {
      this.#shown = ir === null ? null : { ir, rows: llvmRows(ir) }
      this.#listing.setSource(this.#shown?.rows.source ?? null)
      // `setSource` DROPS THE MARKS, WHICH NAMED THE OLD ITEMS: the pin's are given back unscrolled, since the run, not
      // the pin, is what a module arriving should show; the focus is a setter `#draw`'s `show` draws.
      this.#listing.setFocus(this.#ordinals(this.#focused))
      this.#listing.setLink(this.#ordinals(this.#linked), false)
    }
    this.#draw()
  }

  /** Mark the items of the rxm pcs a link pinned: `ListingPanel.setLink`, through the rows. */
  setLink(pcs: readonly number[], scrollTo: boolean): void {
    this.#linked = pcs
    this.#listing.setLink(this.#ordinals(pcs), scrollTo)
  }

  /** Mark the items of the rxm pcs the running focus names, for the next `render` to draw: `ListingPanel.setFocus`. */
  setFocus(pcs: readonly number[]): void {
    this.#focused = pcs
    this.#listing.setFocus(this.#ordinals(pcs))
  }

  /** **MARKS NOTHING**: the view has no values, stack or heap to show a result in (LLVM IR view design §3, Q3). */
  setResult(_on: boolean): void {}

  /** Every item of each of `pcs`, none while the view has no module. */
  #ordinals(pcs: readonly number[]): number[] {
    const rows = this.#shown?.rows
    return rows === undefined ? [] : pcs.flatMap((pc) => rows.ordinalsOfPc(pc))
  }

  /** What `setAnswer` last gave the view. */
  get answer(): LlvmAnswer | null {
    return this.#answer
  }

  render(frame: RxmState | null, controls: ControlState): void {
    // **A VIEW ON THE PAGE IS THE INTENT**, whatever put it there: the toggle, the menu, a stored workspace or a link.
    this.#on.llvm?.want()
    this.#frame = frame
    this.steps.update(controls)
    this.#draw()
  }

  /** The listing at the frame the view last drew, marked as `llvmMarks` says. */
  #draw(): void {
    this.#drawNotice()
    const frame = this.#frame
    const rows = this.#shown?.rows
    if (frame === null || rows === undefined) {
      this.#current = new Set()
      this.#listing.show(null, frame?.step ?? null, { follow: null })
      return
    }
    const marks = llvmMarks(rows, frame.next, frame.pc)
    this.#current = new Set(marks.current)
    this.#listing.show(marks.next, frame.step, { follow: marks.follow, last: marks.last })
  }

  /** A line of the module, as LLVM prints it, marked current while its pc is about to run. */
  #fillInstr(ordinal: number, cell: HTMLElement, row: HTMLElement): void {
    const shown = this.#shown
    const line = shown === null ? undefined : shown.ir.lines[shown.rows.lineOf[ordinal] ?? -1]
    cell.textContent = line?.text ?? ''
    if (this.#current.has(ordinal)) row.classList.add('is-current')
  }

  /** A function's `define`, named by its line's index, drawn as the clif view's function row is. */
  #fillLabel(name: string, cell: HTMLElement): void {
    const line = this.#shown?.ir.lines[Number(name)]
    if (line === undefined) return
    cell.classList.add('is-function')
    cell.textContent = line.text
  }

  /**
   * Put `llvmNotice`'s words at the top of the listing's body, or take them away. **A RETRY WITH THE FOCUS HANDS IT TO
   * THE LISTING'S TOGGLE** as it goes, as the clif view's does: removed, it would leave the focus nowhere.
   */
  #drawNotice(): void {
    const notice = llvmNotice(this.#on.llvm?.load() ?? 'idle', this.#answer, this.#on.legReason?.() ?? '')
    const said = notice === null ? null : noticeKey(notice)
    if (said === this.#said) return
    this.#said = said
    const focused = this.#notice.contains(document.activeElement)
    if (notice === null) this.#notice.remove()
    else {
      this.#notice.replaceChildren(...noticeContent(notice, () => this.#on.llvm?.retry()))
      if (!this.#notice.isConnected) this.#listing.panel.body.prepend(this.#notice)
    }
    if (focused && !this.#notice.contains(document.activeElement)) this.#listing.panel.toggle.focus()
  }
}

/** What tells one notice's words from another's. */
function noticeKey(n: LlvmNotice): string {
  return n.kind === 'declined' ? `declined ${n.text}` : n.kind
}

/** A notice's words, and after a failed load's, the Retry that asks for the package again. */
function noticeContent(n: LlvmNotice, retry: () => void): (string | HTMLElement)[] {
  switch (n.kind) {
    case 'loading':
      return [LLVM_COPY.loading]
    case 'writing':
      return [LLVM_COPY.writing]
    case 'failed': {
      const button = document.createElement('button')
      button.type = 'button'
      button.className = 'llvm-retry'
      button.textContent = LLVM_COPY.retry
      // THE TOOLTIP IS THE NAME, so the name a reader hears is one a sighted user can find on the button too.
      button.setAttribute('aria-label', LLVM_COPY.retryName)
      button.title = LLVM_COPY.retryName
      button.addEventListener('click', retry)
      return [LLVM_COPY.failed, ' ', button]
    }
    case 'declined':
      return [LLVM_COPY.declined(n.text)]
    case 'trapped':
      return [LLVM_COPY.trapped]
  }
}
