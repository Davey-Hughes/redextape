import {
  ASM_COPY,
  ASM_VALUE_ROOM,
  type AsmCompiled,
  type AsmConfig,
  type AsmExecError,
  type AsmState,
  asmConfigEqual,
  asmFlags,
  asmHeap,
  asmNotice,
  asmStack,
  asmValues,
  DEFAULT_ASM_CONFIG,
  formatRtNote,
  formatRtTitle,
} from './asm-view'
import { watchIntent } from './clif-intent'
import { type ControlState, stepsOff } from './controls'
import { handOff } from './focus-handoff'
import type { LinkedPane } from './linked-legs'
import { ListingPanel } from './listing-panel'
import { appendTokens, rowName, tokenClass } from './listing-tokens'
import {
  callStackPanel,
  type HeapView,
  heapPanel,
  type MachinePanel,
  type RoomPanel,
  type StackView,
  type ValuesView,
  valuesPanel,
} from './machine-panels'
import { MachineRow } from './machine-row'
import { MachineViewChrome } from './machine-view-chrome'
import { asmTokens, type McRows, mcFunctionLine, mcLine, mcListingMetrics, mcOffset, mcRows } from './mc-view'
import type { PaneEvents } from './pane-chrome'
import { PanelStack, type Shares } from './panel-stack'
import { type ClifLoad, knownListing, knownTarget, MC_TARGETS } from './protocol'
import type { PaneView } from './sessions'
import type { McListing, McRow } from './types'
import { radioGroup } from './view-header'
import { type AsmDisplay, asmDisplay, DEFAULT_ASM_DISPLAY } from './workspace'

/** Mints unique cell-id prefixes per `AsmPane` listing grid for `aria-activedescendant`. */
let listingsMinted = 0

/** Which panels an asm view stores open state for (`panes.ts`'s `LEG_PANELS.asm`). */
export type AsmPanels = Partial<Record<'listing' | 'registers' | 'stack' | 'heap', boolean>>

/**
 * Emitted machine-code view with emitter/ISA/optimization header pickers, lazy target intent fetching,
 * interactive x86-64 Blink stepping (registers, stack, heap), and read-only arm64 disassembly.
 */
export class AsmPane extends MachineViewChrome implements PaneView<AsmState>, LinkedPane {
  #on: PaneEvents
  #config: AsmConfig
  #display: AsmDisplay
  #load: ClifLoad = 'idle'
  #loadError: string | null = null
  #program: AsmCompiled | null = null
  #rxmReason = ''
  #shown: {
    readonly listing: McListing
    readonly rows: McRows
    readonly ordinalOfRow: ReadonlyMap<number, number>
  } | null = null
  #frame: AsmState | null = null
  #before: AsmState | null = null
  #focusPcs: readonly number[] = []
  #result = false
  #stepsWanted = true
  #body: HTMLElement
  #listing: ListingPanel
  #values: RoomPanel<ValuesView>
  #stack: MachinePanel<StackView>
  #heap: RoomPanel<HeapView>
  #row: MachineRow
  #panelStack: PanelStack
  #emitterGroup: ReturnType<typeof radioGroup>
  #targetGroup: ReturnType<typeof radioGroup>
  #listingGroup: ReturnType<typeof radioGroup>
  #syntaxGroup: ReturnType<typeof radioGroup>
  #notice: HTMLElement
  #said: string | null = null

  constructor(
    host: HTMLElement,
    on: PaneEvents,
    panels: AsmPanels = {},
    sizes: Shares = {},
    display: AsmDisplay = DEFAULT_ASM_DISPLAY,
    config: AsmConfig = DEFAULT_ASM_CONFIG,
  ) {
    super('asm', on)
    this.#on = on
    this.#display = display
    this.#config = config

    this.#notice = document.createElement('p')
    this.#notice.className = 'asm-notice'
    this.#notice.setAttribute('role', 'status')

    this.#emitterGroup = radioGroup(
      {
        label: 'emitter',
        choices: [
          { value: 'clif', label: 'clif' },
          { value: 'llvm', label: 'llvm', disabled: () => ASM_COPY.llvmTooltip },
        ],
        current: () => this.#config.emitter,
        pick: (v) => {
          if (v === 'clif') this.#pickConfig({ emitter: 'clif' })
        },
      },
      'clif-listing-choice',
    )
    this.#emitterGroup.el.className = 'clif-switch asm-emitter'

    this.#targetGroup = radioGroup(
      {
        label: 'target',
        choices: MC_TARGETS.map((target) => ({
          value: target,
          label: target,
          hint: () => (target === 'x86-64' ? ASM_COPY.x86Hint : ASM_COPY.arm64Hint),
        })),
        current: () => this.#config.target,
        pick: (v) => {
          const target = knownTarget(v)
          if (target !== null) this.#pickConfig({ target })
        },
      },
      'clif-listing-choice',
    )
    this.#targetGroup.el.className = 'clif-switch asm-target'

    // Pre-fetch ONLY the hovered/focused target so `arm64` never warms `Blink`.
    for (const target of MC_TARGETS) {
      const radio = this.#targetGroup.el.querySelector<HTMLElement>(`[role="radio"][data-value="${target}"]`)
      if (radio !== null) watchIntent(radio, () => on.asmIntent?.(target))
    }

    this.#listingGroup = radioGroup(
      {
        label: 'listing',
        choices: [
          { value: 'as-built', label: 'as built' },
          { value: 'optimized', label: 'optimized' },
        ],
        current: () => this.#config.listing,
        pick: (v) => {
          const listing = knownListing(v)
          if (listing !== null) this.#pickConfig({ listing })
        },
      },
      'clif-listing-choice',
    )
    this.#listingGroup.el.className = 'clif-switch asm-listing-switch'

    const pickers = document.createElement('div')
    pickers.className = 'asm-pickers'
    pickers.append(this.#emitterGroup.el, this.#targetGroup.el, this.#listingGroup.el)
    this.header.actions.prepend(pickers)

    this.menu.addCheck('asm-bytes', 'machine code bytes', {
      on: () => asmDisplay(this.#display).bytes,
      set: (show) => this.#setDisplay({ bytes: show }),
    })
    this.menu.addCheck('asm-focus', 'highlight current construct', {
      on: () => asmDisplay(this.#display).focus,
      set: (show) => this.#setDisplay({ focus: show }),
    })
    this.menu.addCheck('asm-rip-change', 'highlight rip changes', {
      on: () => asmDisplay(this.#display).ripChange,
      set: (show) => this.#setDisplay({ ripChange: show }),
    })

    this.#listing = new ListingPanel({
      name: 'listing',
      label: 'listing',
      open: panels.listing ?? true,
      reattachText: 'follow current instruction',
      classes: { box: 'asm-listing', spacer: 'asm-spacer', rows: 'asm-rows', row: 'asm-row' },
      cellClass: 'asm-cell',
      idPrefix: `asm-grid-${listingsMinted++}`,
      fillInstr: (ordinal, cell, row) => this.#fillInstr(ordinal, cell, row),
      fillLabel: (name, cell) => this.#fillLabel(name, cell),
      // Only mapped instruction rows carry an rxm pc; unmapped rows must not invoke `on.linkInstr`.
      activate: (ordinal) => {
        const pc = this.#instRow(ordinal)?.pc ?? null
        if (pc !== null) on.linkInstr?.(pc)
      },
      onToggle: (open) => {
        this.#syncNoticeHidden()
        on.panel?.('listing', open)
      },
      onDrawn: () => this.#syncNoticeHidden(),
      followDisabled: () => (this.#nonExecutable() ? 'arm64 disassembly does not step' : null),
    })

    // Syntax choice sits on the listing panel header (matching TM's diagram panel header switches) and disables on
    // arm64 with a reason rather than jumping layout.
    this.#syntaxGroup = radioGroup(
      {
        label: 'syntax',
        choices: [
          { value: 'att', label: 'AT&T', hint: () => 'as Cranelift prints its own code' },
          { value: 'intel', label: 'Intel', hint: () => 'destination first, no sigils' },
        ],
        current: () => asmDisplay(this.#display).syntax,
        pick: (v) => this.#setDisplay({ syntax: v === 'intel' ? 'intel' : 'att' }),
        // Of the listing on screen, which is not the one the pickers name while that is on its way.
        disabled: () => (this.#listed().target !== 'x86-64' ? 'arm64 has one syntax' : null),
      },
      'clif-listing-choice',
    )
    this.#syntaxGroup.el.className = 'clif-switch asm-syntax-switch'
    this.#listing.panel.actions.append(this.#syntaxGroup.el)

    this.#values = valuesPanel(
      {
        name: 'registers',
        label: 'registers',
        open: panels.registers ?? true,
        onToggle: (open) => on.panel?.('registers', open),
      },
      ASM_VALUE_ROOM,
    )
    this.#stack = callStackPanel({
      name: 'stack',
      label: 'call stack',
      open: panels.stack ?? true,
      onToggle: (open) => on.panel?.('stack', open),
    })
    this.#heap = heapPanel({
      name: 'heap',
      label: 'heap',
      open: panels.heap ?? true,
      onToggle: (open) => on.panel?.('heap', open),
    })

    this.#row = new MachineRow({
      values: this.#values.panel,
      stack: this.#stack.panel,
      heap: this.#heap.panel,
      columns: [14.75, 14.75, 14.75],
    })

    const listingPanel = this.#listing.panel
    this.#body = document.createElement('div')
    this.#body.className = 'asm-pane'
    this.#body.append(listingPanel.el, this.#row.el, this.#row.stackRegion, this.#row.heapRegion)
    this.mount(host, this.#body)

    this.#panelStack = new PanelStack(
      [
        {
          name: 'listing',
          label: 'listing',
          el: listingPanel.el,
          share: 2,
          panels: [listingPanel],
          bodies: () => [listingPanel.body],
        },
        ...this.#row.regions,
      ],
      sizes,
      (next) => on.panelSizes?.(next),
    )
    this.#row.follow(host, this.#panelStack)
    this.#syncPickers()
    this.#draw()
  }

  override setStepsShown(shown: boolean): void {
    this.#stepsWanted = shown
    super.setStepsShown(this.#stepsWanted && !this.#nonExecutable())
  }

  setConfig(config: AsmConfig): void {
    if (asmConfigEqual(config, this.#config)) return
    this.#config = config
    this.#syncPickers()
    this.#drawNotice()
  }

  setLoad(state: ClifLoad, error: string | null = null): void {
    this.#load = state
    this.#loadError = error
    this.#drawNotice()
  }

  setProgram(program: AsmCompiled | null, rxmReason = ''): void {
    this.#program = program
    this.#rxmReason = rxmReason
    // A person can be standing on `follow` or the syntax switch, on over an x86-64 listing and off over an arm64 one, or
    // below the listing, where the machine row and the boundaries go. **THE TWO ARE NAMED, NOT THEIR HEADER**: its
    // maximise button works over either.
    if (this.#listed().target !== 'x86-64') {
      const row = this.#nonExecutable() ? [...this.#body.children].filter((el) => el !== this.#listing.panel.el) : []
      handOff([this.#syntaxGroup.el, this.#listing.follow, ...row], [this.#listing.panel.toggle])
    }
    this.#syntaxGroup.sync()
    this.#shown =
      program !== null && program.kind === 'listing'
        ? (() => {
            const rows = mcRows(program.listing)
            const ordinalOfRow = new Map<number, number>()
            for (const [ordinal, row] of rows.rowOf.entries()) ordinalOfRow.set(row, ordinal)
            return { listing: program.listing, rows, ordinalOfRow }
          })()
        : null
    this.#updateListingMetrics()
    this.#stack.panel.body.style.setProperty('--ret-room', this.#shown === null ? '0' : '4ch')
    this.#listing.setSource(this.#shown?.rows.source ?? null)
    this.#heap.forget()
    this.#focusPcs = []
    this.#frame = null
    this.#before = null
    this.#draw()
  }

  setLink(pcs: readonly number[], scrollTo: boolean): void {
    this.#listing.setLink(this.#ordinalsOf(pcs), scrollTo)
  }

  setFocus(pcs: readonly number[]): void {
    this.#focusPcs = pcs
    this.#syncFocus()
  }

  setResult(on: boolean, _littleEndian = false): void {
    this.#result = on
  }

  render(frame: AsmState | null, controls: ControlState, before: AsmState | null = null): void {
    this.#frame = frame
    this.#before = before
    // By the target chosen, not the listing on screen: with an arm64 one on its way, a press could lead nowhere.
    this.steps.update(this.#config.target === 'x86-64' ? controls : stepsOff(controls))
    this.#draw()
  }

  /** What the listing on screen is of, or with none on screen, the one chosen. */
  #listed(): AsmConfig {
    return this.#program?.kind === 'listing' ? this.#program.config : this.#config
  }

  #nonExecutable(): boolean {
    return this.#program !== null && this.#program.kind === 'listing' && !this.#program.executable
  }

  #pickConfig(change: Partial<AsmConfig>): void {
    const next: AsmConfig = { ...this.#config, ...change }
    if (asmConfigEqual(next, this.#config)) return
    this.#config = next
    this.#syncPickers()
    this.#drawNotice()
    this.#on.asmConfig?.(next)
  }

  #syncPickers(): void {
    this.#emitterGroup.sync()
    this.#targetGroup.sync()
    this.#listingGroup.sync()
    this.#syntaxGroup.sync()
  }

  #setDisplay(change: Partial<AsmDisplay>): void {
    this.#display = { ...this.#display, ...change }
    this.#updateListingMetrics()
    this.#syncFocus()
    this.#syntaxGroup.sync()
    this.#on.asmDisplay?.(this.#display)
    this.#draw()
  }

  #syncFocus(): void {
    this.#listing.setFocus(asmDisplay(this.#display).focus ? this.#ordinalsOf(this.#focusPcs) : [])
  }

  #updateListingMetrics(): void {
    const style = this.#listing.panel.body.style
    const shown = this.#shown
    if (shown === null) {
      style.removeProperty('--mc-offset')
      style.removeProperty('--mc-pc')
      style.removeProperty('--mc-bytes')
      style.removeProperty('--mc-mnemonic')
      style.removeProperty('--mc-instr')
      return
    }
    const { syntax, bytes } = asmDisplay(this.#display)
    const metrics = mcListingMetrics(shown.listing, syntax)
    style.setProperty('--mc-offset', `${metrics.offsetCh}ch`)
    style.setProperty('--mc-pc', `${metrics.pcCh}ch`)
    if (bytes && metrics.bytesCh > 0) style.setProperty('--mc-bytes', `${metrics.bytesCh}ch`)
    else style.removeProperty('--mc-bytes')
    style.setProperty('--mc-mnemonic', `${metrics.mnemonicCh}ch`)
    style.setProperty('--mc-instr', `${metrics.instrCh}ch`)
  }

  #draw(): void {
    const nonExec = this.#nonExecutable()
    super.setStepsShown(this.#stepsWanted && !nonExec)
    this.#body.toggleAttribute('data-non-exec', nonExec)
    if (nonExec && this.#panelStack.maximised !== null && this.#panelStack.maximised !== 'listing') {
      this.#panelStack.unmaximise()
    }
    this.#row.setHidden(nonExec)

    this.#drawNotice()
    const frame = this.#frame
    const shown = this.#shown
    const next =
      frame === null || frame.next === null || shown === null ? null : (shown.ordinalOfRow.get(frame.next) ?? null)
    const follow =
      frame === null || frame.followRow === null || shown === null
        ? null
        : (shown.ordinalOfRow.get(frame.followRow) ?? null)
    this.#listing.show(next, frame?.step ?? null, { follow })

    if (nonExec) {
      this.#values.show(null)
      this.#stack.show(null)
      this.#heap.show(null)
      return
    }
    this.#values.show(frame === null ? null : asmValues(frame, this.#result, asmDisplay(this.#display).ripChange))
    if (frame !== null) this.#values.panel.body.append(this.#buildRegFooter(frame))
    this.#stack.show(frame === null || shown === null ? null : asmStack(frame, shown.listing))
    this.#heap.show(frame === null ? null : asmHeap(frame, this.#result))
  }

  #buildRegFooter(frame: AsmState): HTMLElement {
    const footer = document.createElement('div')
    footer.className = 'asm-reg-footer'

    const flagsEl = document.createElement('div')
    flagsEl.className = 'asm-flags'
    flagsEl.setAttribute('role', 'group')
    flagsEl.setAttribute('aria-label', 'CPU flags')

    const label = document.createElement('span')
    label.className = 'asm-flags-label'
    label.textContent = 'flags'
    flagsEl.append(label)

    for (const f of asmFlags(frame.flags, this.#before?.flags ?? null)) {
      const chip = document.createElement('span')
      chip.className = 'asm-flag'
      chip.dataset.flag = f.name
      chip.dataset.set = f.set ? '1' : '0'
      chip.title = f.title
      if (f.set) chip.classList.add('is-set')
      if (f.changed) {
        chip.classList.add('is-changed')
        chip.setAttribute('aria-description', 'changed by the last instruction')
      }
      const name = document.createElement('span')
      name.className = 'asm-flag-name'
      name.textContent = f.name
      const val = document.createElement('span')
      val.className = 'asm-flag-val'
      val.textContent = f.set ? '1' : '0'
      chip.append(name, val)
      flagsEl.append(chip)
    }
    footer.append(flagsEl)

    if (frame.rtNote !== null) {
      const rt = document.createElement('span')
      rt.className = 'asm-rt-note rxm-note'
      rt.textContent = formatRtNote(frame.rtNote)
      const gloss = formatRtTitle(frame.rtNote.symbol)
      rt.title = gloss
      rt.setAttribute('aria-description', gloss)
      footer.append(rt)
    }
    return footer
  }

  #syncNoticeHidden(): void {
    this.#notice.hidden = !this.#listing.panel.isOpen()
  }

  #drawNotice(): void {
    this.#syncNoticeHidden()
    const frameError = this.#frame?.error ?? null
    const reason = this.#rxmReason !== '' ? this.#rxmReason : (this.#on.legReason?.() ?? '')
    const notice = asmNotice(this.#load, this.#program, reason, this.#loadError, frameError)
    const text =
      notice === null
        ? null
        : notice.isError && frameError !== null
          ? formatErrorNotice(frameError, this.#shown?.listing ?? null)
          : notice.text
    const said = notice === null ? null : `${notice.key}\x00${text}`
    if (said === this.#said) return
    this.#said = said
    this.#notice.classList.toggle('is-error', notice?.isError ?? false)
    const focused = this.#notice.contains(document.activeElement)
    if (notice === null) {
      this.#notice.remove()
    } else {
      if (notice.retry) {
        const button = document.createElement('button')
        button.type = 'button'
        button.className = 'asm-retry'
        button.textContent = ASM_COPY.retry
        button.setAttribute('aria-label', ASM_COPY.retryLabel)
        button.title = ASM_COPY.retryLabel
        button.addEventListener('click', () => this.#on.asmRetry?.(this.#config.target))
        this.#notice.replaceChildren(text ?? notice.text, ' ', button)
      } else {
        this.#notice.replaceChildren(text ?? notice.text)
      }
      // Keep the status notice above VirtualGrid so scrolled listings or mid-program errors never scroll it away.
      if (!this.#notice.isConnected) this.#listing.panel.body.before(this.#notice)
    }
    if (focused && !this.#notice.contains(document.activeElement)) this.#listing.panel.toggle.focus()
  }

  #instRow(ordinal: number): McRow | undefined {
    const shown = this.#shown
    const row = shown?.rows.rowOf[ordinal]
    return row === undefined ? undefined : shown?.listing.rows[row]
  }

  #ordinalsOf(pcs: readonly number[]): number[] {
    const rows = this.#shown?.rows
    return rows === undefined ? [] : pcs.flatMap((pc) => rows.ordinalsOfPc(pc))
  }

  #fillInstr(ordinal: number, cell: HTMLElement, row: HTMLElement): void {
    const shown = this.#shown
    const r = this.#instRow(ordinal)
    if (shown === null || r === undefined) return
    const { syntax, bytes } = asmDisplay(this.#display)
    const line = mcLine(r, syntax, bytes)
    const part = (className: string, text: string): HTMLElement => {
      const span = document.createElement('span')
      span.className = className
      span.textContent = text
      return span
    }
    const pc = part('rxm-pc', '')
    pc.append(rowName(line.pc) ?? '')
    cell.append(part('mc-offset', line.offset), pc)
    if (bytes) cell.append(part('mc-bytes', line.bytes))

    const instr = document.createElement('span')
    instr.className = 'mc-instr'
    const mnemonic = document.createElement('b')
    mnemonic.className = `mc-mnemonic ${tokenClass('mnemonic')}`
    mnemonic.textContent = line.mnemonic
    instr.append(mnemonic)
    if (line.operands !== '') {
      const operands = document.createElement('span')
      operands.className = 'mc-operands'
      appendTokens(operands, asmTokens(line.operands, shown.listing.target, syntax))
      instr.append(' ', operands)
    }
    cell.append(instr)

    if (line.callee !== '') cell.append(part('mc-callee', line.callee))
    if (r.pc === null) row.dataset.unmapped = ''
  }

  #fillLabel(name: string, cell: HTMLElement): void {
    const listing = this.#shown?.listing
    const r = listing?.rows[Number(name)]
    if (listing === undefined || r === undefined || r.kind !== 'Function') return
    cell.classList.add('is-function')
    cell.textContent = mcFunctionLine(listing, r.function)
  }
}

/**
 * Ensure emulator errors always display function, hex offset, instruction bytes, and message even when callers
 * construct a compact `AsmExecError`.
 */
function formatErrorNotice(err: AsmExecError, listing: McListing | null): string {
  const parts: string[] = [err.message]
  const fn = err.func !== null ? listing?.functions[err.func] : undefined
  const missingFunc =
    err.func !== null &&
    (fn === undefined
      ? !err.message.includes(`func ${err.func}`)
      : !err.message.includes(fn.label) && !err.message.includes(fn.name))
  if (missingFunc) parts.push(fn !== undefined ? `${fn.name} (${fn.label})` : `func ${err.func}`)
  if (err.offset !== null) {
    const off = mcOffset(err.offset)
    if (!err.message.includes(off)) parts.push(`+0x${off}`)
  }
  if (err.bytesHex !== '' && !err.message.includes(err.bytesHex)) {
    parts.push(`[${err.bytesHex}]`)
  }
  return parts.join(' ')
}
