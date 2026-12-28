import type { ControlState } from './controls'
import { ListingPanel } from './listing-panel'
import { appendTokens } from './listing-tokens'
import {
  BLOCK_LABEL,
  LLVM_COPY,
  type LlvmNotice,
  type LlvmRows,
  type LlvmShown,
  llvmHeldRows,
  llvmMarks,
  llvmNotice,
  llvmRows,
  llvmTokens,
} from './llvm-view'
import { MachineViewChrome } from './machine-view-chrome'
import type { PaneEvents } from './pane-chrome'
import type { LlvmListing, RxmState } from './types'

/**
 * Mints each view a number for its ids: its listing's prefix for its cells' ids, which `aria-activedescendant` names,
 * and its description's id, which `aria-describedby` names.
 */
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
  /** What the notice says now, so a draw with the same words leaves the `status` region as it is. */
  #said: string | null = null
  /**
   * The words said while a module is held (LLVM IR view design §4, *Across a recompile*), in the listing's header
   * beside `follow`, where they cover no line. **HIDDEN FROM A READER**, since they would be read again at every
   * compile; the listing is marked busy (`aria-busy`) instead.
   */
  #heldNote: HTMLElement
  /** What the view shows of its session's module, as the page's store last told it: `setAnswer`. */
  #answer: LlvmShown = null
  /** The module drawn, its rows, and whether it is held across a recompile, or `null` while the view has none. */
  #shown: { readonly ir: LlvmListing; readonly rows: LlvmRows; readonly held: boolean } | null = null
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
    super('llvm', on)
    this.#on = on
    const minted = listingsMinted++
    this.#notice = document.createElement('p')
    this.#notice.className = 'clif-notice'
    this.#notice.setAttribute('role', 'status')
    this.#heldNote = document.createElement('span')
    this.#heldNote.className = 'llvm-held-note'
    this.#heldNote.setAttribute('aria-hidden', 'true')
    this.#heldNote.textContent = LLVM_COPY.writing
    this.#heldNote.title = LLVM_COPY.writing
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
      // A ROW WITH NO PC LINKS NOTHING (LLVM IR view design §4, *Links*): it clears the pin and says nothing, as a CLIF
      // row with no srcloc does (`link-wiring.ts`'s `linkInstr`). **NOR DOES A HELD ROW** (*Across a recompile*): a
      // line of a program the page no longer runs, held with no pc (`llvmHeldRows`).
      activate: (ordinal) => on.linkInstr?.(this.#shown?.rows.pcOf(ordinal) ?? null),
      onToggle: (open) => on.panel?.('listing', open),
    })
    // **WHAT A STEP IS, A DESCRIPTION OF THE LISTING'S DISCLOSURE**, on its keyboard path and in its tooltip, so the
    // view says it whatever its listing holds and adds no stop to the Tab order. HIDDEN, NOT VISUALLY HIDDEN, for
    // `editor-tab.ts`'s reason: `aria-describedby` reads a hidden element all the same. NOT THE NOTICE OR THE HELD
    // NOTE, which come and go with the module, nor `follow`'s tooltip, which is about following.
    const steps = document.createElement('p')
    steps.id = `llvm-steps-${minted}`
    steps.className = 'llvm-steps'
    steps.hidden = true
    steps.textContent = LLVM_COPY.steps
    const toggle = this.#listing.panel.toggle
    toggle.after(steps)
    toggle.setAttribute('aria-describedby', steps.id)
    toggle.title = LLVM_COPY.steps
    const body = document.createElement('div')
    body.className = 'llvm-pane'
    body.append(this.#listing.panel.el)
    this.mount(host, body)
    this.#drawNotice()
  }

  /**
   * The module of the session this view shows, or why it has none, or a module held across a recompile, or `null` for
   * none of them. **A NEW MODULE IS NEW ROWS**, drawn at the frame the view last drew; the same module again changes
   * nothing. **THE MODULE DRAWN, HELD, KEEPS ITS ROWS AND ITS SCROLL**, dimmed, and none of its rows is any pc's
   * (`llvmHeldRows`), so nothing marks or follows them until the new module comes. `null` and a held module drop the
   * pin, each time either comes, as a new program does.
   */
  setAnswer(answer: LlvmShown): void {
    this.#answer = answer
    const held = answer !== null && 'held' in answer
    // **NO ANSWER IS A NEW PROGRAM**, and so is a held one: a pin on the old program does not outlive it, and a
    // recompile with no edit, a width picked, drops the pin without telling the views. A pin made after it, before the
    // module comes, is kept as its pcs, which name the new module's rows.
    if (answer === null || held) this.#linked = []
    const ir = answer === null ? null : 'ir' in answer ? answer.ir : 'held' in answer ? answer.held : null
    const shown = this.#shown
    if (shown !== null && ir === shown.ir && held && !shown.held) {
      // ITS MARKS NAMED ITEMS OF THE RUN'S PCS, which are now another program's, and so does a pin's scroll still
      // waiting for a draw, which an empty pin releases. **THE OLD RUN'S BLOCK GOES FIRST**: with the hold a pin's
      // scroll left released, following would scroll the listing back to that block, away from where it stood.
      this.#shown = { ir, rows: llvmHeldRows(shown.rows), held }
      this.#listing.setFocus([])
      this.#listing.show(null, this.#frame?.step ?? null, { follow: null })
      this.#listing.setLink([], true)
    } else if (ir !== (shown?.ir ?? null) || held !== (shown?.held ?? false)) {
      this.#shown = ir === null ? null : { ir, rows: held ? llvmHeldRows(llvmRows(ir)) : llvmRows(ir), held }
      this.#listing.setSource(this.#shown?.rows.source ?? null)
      // `setSource` DROPS THE MARKS, WHICH NAMED THE OLD ITEMS: the pin's are given back unscrolled, since the run, not
      // the pin, is what a module arriving should show; the focus is a setter `#draw`'s `show` draws.
      this.#listing.setFocus(this.#ordinals(this.#focused))
      this.#listing.setLink(this.#ordinals(this.#linked), false)
    }
    this.#drawHeld()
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
  get answer(): LlvmShown {
    return this.#answer
  }

  render(frame: RxmState | null, controls: ControlState): void {
    // **A VIEW ON THE PAGE IS THE INTENT**, whatever put it there: the toggle, the menu, a stored workspace or a link.
    this.#on.llvm?.want()
    this.#frame = frame
    this.steps.update(controls)
    this.syncFlags()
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

  /**
   * Dim a held module's lines and mark the listing busy, and put `#heldNote`'s words in the listing's header before
   * `follow`, or undo all three. **IN THE HEADER, NOT ABOVE THE LINES OR OVER THEM**: words above the listing would push
   * its rows down at every compile and back up as the module comes, and words over the lines cover a long line's end.
   */
  #drawHeld(): void {
    const box = this.#listing.panel.body
    if (this.#shown?.held === true) {
      box.dataset.held = 'true'
      box.setAttribute('aria-busy', 'true')
      if (!this.#heldNote.isConnected) this.#listing.panel.actions.before(this.#heldNote)
    } else {
      delete box.dataset.held
      box.removeAttribute('aria-busy')
      this.#heldNote.remove()
    }
  }

  /**
   * A line of the module, as LLVM prints it, coloured as the rxm and asm listings are (`llvmTokens`), and marked
   * current while its pc is about to run.
   */
  #fillInstr(ordinal: number, cell: HTMLElement, row: HTMLElement): void {
    const shown = this.#shown
    const line = shown === null ? undefined : shown.ir.lines[shown.rows.lineOf[ordinal] ?? -1]
    cell.append(llvmLine(line?.text ?? ''))
    if (this.#current.has(ordinal)) row.classList.add('is-current')
  }

  /** A function's `define`, named by its line's index, drawn as the clif view's function row is, and coloured. */
  #fillLabel(name: string, cell: HTMLElement): void {
    const line = this.#shown?.ir.lines[Number(name)]
    if (line === undefined) return
    cell.classList.add('is-function')
    cell.append(llvmLine(line.text))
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
      // THE NAME IS ALSO THE TOOLTIP, so hovering shows what a screen reader says; it starts with the button's text.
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

/**
 * A line of the module as one span of its coloured tokens. **ONE SPAN, NOT THE TOKENS LAID IN THE CELL**: the cut-text
 * tooltip reads a cell's parts and puts a space where an element meets another part with none between them
 * (`cut-text.ts`'s `reads`), so a cell of bare token spans would read `store i64 0, ptr %r1` as
 * `store i64 0 , ptr %r1`.
 */
function llvmLine(text: string): HTMLElement {
  const span = document.createElement('span')
  span.className = 'llvm-line'
  appendTokens(span, llvmTokens(text))
  // THE LABEL'S OWN TOKEN IS THE ROW'S NAME, as `rowName`'s element is in the other views, so its colon is not marked.
  if (BLOCK_LABEL.test(text)) span.firstElementChild?.classList.add('row-name')
  return span
}
