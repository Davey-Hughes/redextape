import { computeAccessibleName } from 'dom-accessibility-api'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import init, { compile } from '../../../pkg/redextape_wasm.js'
import initArm64, { machineCode as arm64Code } from '../../../pkg-mc-arm64/redextape_mc_wasm.js'
import initX86, { machineCode as x86Code } from '../../../pkg-mc-x86-64/redextape_mc_wasm.js'
import { REG_NAMES, type RegName } from '../../src/asm-exec'
import { AsmPane, type AsmPanels } from '../../src/asm-pane'
import { ASM_COPY, type AsmCompiled, type AsmState, DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import { DEFAULT_ENCODING, EXAMPLES } from '../../src/examples'
import { mcListingMetrics, splitAsm } from '../../src/mc-view'
import { PanelStack } from '../../src/panel-stack'
import type { ClifLoad } from '../../src/protocol'
import type { McListing, McTarget } from '../../src/types'
import { type AsmDisplay, DEFAULT_ASM_DISPLAY } from '../../src/workspace'
import { controlState, frames, hearLoops, menuOf, moreOf, paneEvents, until } from './harness'

/**
 * Browser unit tests for `AsmPane` on its own: `⋯` syntax/bytes menu items, the target whose load it says, row link
 * clicks (mapped vs unmapped), register/stack/heap panels, result marks, end-of-run follow, arm64 disassembly mode,
 * load-failure Retry focus handoff, and frame emulator error notices.
 */

const CONTROLS = controlState(true, 'step 2 of 10')

const listings = {} as Record<McTarget, McListing>
let sumToX86: McListing
let sumToArm64: McListing

beforeAll(async () => {
  await page.viewport(1280, 1000)
  await init()
  await initX86()
  await initArm64()
  const compileMc = (id: string) => {
    const text = EXAMPLES.find((e) => e.id === id)?.text ?? ''
    const { session } = compile(text, DEFAULT_ENCODING) as { session: { clifInput(): unknown; free(): void } | null }
    if (session === null) throw new Error(`${id}.rxt compiled to no session`)
    const x86 = x86Code(session.clifInput(), 'as-built') as McListing
    const arm64 = arm64Code(session.clifInput(), 'as-built') as McListing
    session.free()
    return { x86, arm64 }
  }
  const fact = compileMc('fact')
  listings['x86-64'] = fact.x86
  listings.arm64 = fact.arm64
  const sumTo = compileMc('sum-to')
  sumToX86 = sumTo.x86
  sumToArm64 = sumTo.arm64
})

hearLoops(() => {
  document.body.innerHTML = ''
})

function zeroRegs(overrides: Partial<Record<RegName, bigint>> = {}): Record<RegName, bigint> {
  const regs = {} as Record<RegName, bigint>
  for (const name of REG_NAMES) regs[name] = overrides[name] ?? 0n
  return regs
}

function sampleState(overrides: Partial<AsmState> = {}): AsmState {
  return {
    step: 2,
    func: 0,
    offset: 4,
    next: 1,
    followRow: 1,
    pc: 0,
    regs: zeroRegs({ rax: 6n, rbx: 2n, rdi: 3n, rsp: 0x7000_0000n, rip: 0x401004n }),
    flags: 0x0041,
    changedRegs: ['rax', 'rip'],
    depth: 1,
    stack: [{ func: 0, label: '$main', returnOffset: 0x0024, callerRbp: 0x7000_0080n }],
    heap: {
      heap_len: 2,
      cells: [
        { cell: 2, head: { word: '10', tag: 'Value' }, tail: { word: '1', tag: 'List' } },
        { cell: 1, head: { word: '20', tag: 'Value' }, tail: { word: '0', tag: 'List' } },
      ],
      box_len: 0,
      boxes: [],
      result: { shown: [2, 1], len: 2 },
    },
    rtNote: { symbol: 'rt_tick', returnsWord: true, retVal: 0n },
    returned: null,
    fault: null,
    error: null,
    ...overrides,
  }
}

function mount(
  opts: {
    load?: ClifLoad
    loadError?: string | null
    program?: AsmCompiled | null
    rxmReason?: string
    panels?: AsmPanels
    display?: AsmDisplay
    target?: McTarget
    width?: number
  } = {},
) {
  const host = document.createElement('section')
  host.className = 'pane'
  host.dataset.kind = 'asm'
  host.style.width = `${opts.width ?? 1000}px`
  host.style.height = '900px'
  document.body.append(host)

  const onAsmDisplay = vi.fn()
  const onAsmRetry = vi.fn()
  const onAsmIntent = vi.fn()
  const linkInstr = vi.fn()
  // What the page has for the view, which it reads at each render: the target of its flags, and that one's load.
  const flags = { target: opts.target ?? 'x86-64' }
  const load: { state: ClifLoad; error: string | null } = { state: opts.load ?? 'ready', error: opts.loadError ?? null }
  const pane = new AsmPane(
    host,
    {
      ...paneEvents(),
      asmDisplay: onAsmDisplay,
      asmIntent: onAsmIntent,
      asmLoad: { target: () => flags.target, state: () => load, retry: onAsmRetry },
      linkInstr,
    },
    opts.panels ?? {},
    {},
    opts.display ?? DEFAULT_ASM_DISPLAY,
  )
  pane.setProgram(
    opts.program === undefined
      ? { kind: 'listing', listing: listings['x86-64'], config: DEFAULT_ASM_CONFIG, executable: true }
      : opts.program,
    opts.rxmReason,
  )
  pane.render(null, CONTROLS)
  /** Change what the page has for the view, and render it. */
  const change = (to: { target?: McTarget; load?: ClifLoad }): void => {
    flags.target = to.target ?? flags.target
    if (to.load !== undefined) Object.assign(load, { state: to.load, error: null })
    pane.render(null, CONTROLS)
  }
  return { host, pane, change, onAsmDisplay, onAsmRetry, onAsmIntent, linkInstr }
}

const notice = (host: HTMLElement) => host.querySelector<HTMLElement>('p.asm-notice')
const listingPanel = (host: HTMLElement) =>
  host.querySelector<HTMLElement>('.panel[data-panel="listing"]') as HTMLElement
const listingBox = (host: HTMLElement) => listingPanel(host).querySelector<HTMLElement>('.asm-listing') as HTMLElement

function rowInView(host: HTMLElement, row: number): boolean {
  const el = host.querySelector<HTMLElement>(`.asm-row[aria-rowindex="${row + 1}"]`)
  if (el === null) return false
  const r = el.getBoundingClientRect()
  const box = listingBox(host).getBoundingClientRect()
  return r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5
}

describe('the AsmPane menu', () => {
  it('asks for the package of its own target as ⋯ opens, and at no other time', async () => {
    for (const target of ['arm64', 'x86-64'] as const) {
      const { host, onAsmIntent } = mount({ target })
      expect(onAsmIntent).not.toHaveBeenCalled()
      await userEvent.click(moreOf(host))
      await until(() => onAsmIntent.mock.calls.length > 0, 'the intent')
      expect(onAsmIntent.mock.calls).toEqual([[target]])
      await userEvent.keyboard('{Escape}')
      await frames()
      expect(onAsmIntent.mock.calls, 'nor as it shuts').toHaveLength(1)
      host.remove()
    }
  })

  it('has the syntaxes of the target of its flags on while it has no listing', () => {
    const { host, change } = mount({ program: null })
    const off = () =>
      [...host.querySelectorAll<HTMLButtonElement>('.asm-syntax-switch [role="radio"]')].map((b) => b.disabled)
    expect(off()).toEqual([false, false])
    change({ target: 'arm64' })
    expect(off()).toEqual([true, true])
    change({ target: 'x86-64' })
    expect(off()).toEqual([false, false])
  })

  it('has no pickers on its header', () => {
    const { host } = mount()
    expect(host.querySelectorAll('.view-header [role="radiogroup"]:not(.view-menu *)')).toHaveLength(0)
  })

  it('shows AT&T / Intel syntax on the listing header, disables it on arm64, and toggles ⋯ checks in place', async () => {
    const { host, pane, change, onAsmDisplay } = mount()
    const instWithIntel = listings['x86-64'].rows.find(
      (r, idx) => r.kind === 'Inst' && r.intel !== null && r.intel !== r.text && idx < 15,
    )
    expect(instWithIntel, 'fixture has an x86-64 row whose intel and AT&T text differ').toBeDefined()
    const rowIdx = listings['x86-64'].rows.indexOf(instWithIntel as NonNullable<typeof instWithIntel>)
    const rowText = () => host.querySelector(`.asm-row[aria-rowindex="${rowIdx + 1}"] .asm-cell`)?.textContent ?? ''

    expect(rowText()).toContain(instWithIntel?.text)
    expect(host.querySelector('.mc-bytes')).toBeNull()

    const listingHeader = host.querySelector<HTMLElement>('.panel[data-panel="listing"] > .panel-header') as HTMLElement
    const intel = listingHeader.querySelector<HTMLButtonElement>(
      '.asm-syntax-switch [role="radio"][data-value="intel"]',
    ) as HTMLButtonElement
    const att = listingHeader.querySelector<HTMLButtonElement>(
      '.asm-syntax-switch [role="radio"][data-value="att"]',
    ) as HTMLButtonElement

    expect(att.getAttribute('aria-checked')).toBe('true')
    expect(att.disabled).toBe(false)
    expect(intel.disabled).toBe(false)

    await userEvent.click(intel)
    expect(intel.getAttribute('aria-checked')).toBe('true')
    expect(rowText()).toContain(instWithIntel?.intel)
    expect(onAsmDisplay).toHaveBeenCalledWith({ syntax: 'intel' })

    await userEvent.click(moreOf(host))
    const menu = menuOf(moreOf(host))
    expect(menu.querySelector('[role="radio"][data-value="intel"]')).toBeNull()
    const bytes = menu.querySelector<HTMLButtonElement>('button.asm-bytes') as HTMLButtonElement
    const focus = menu.querySelector<HTMLButtonElement>('button.asm-focus') as HTMLButtonElement
    const ripChange = menu.querySelector<HTMLButtonElement>('button.asm-rip-change') as HTMLButtonElement

    expect(bytes.getAttribute('aria-checked')).toBe('false')
    expect(focus.getAttribute('aria-checked')).toBe('false')
    expect(ripChange.getAttribute('aria-checked')).toBe('false')

    const cueOf = (el: HTMLElement) => {
      const s = getComputedStyle(el)
      return { weight: Number(s.fontWeight), shadow: s.boxShadow }
    }
    const offWeights = new Map<HTMLElement, number>()
    for (const toggle of [bytes, focus, ripChange]) {
      const { weight, shadow } = cueOf(toggle)
      expect(shadow).toBe('none')
      offWeights.set(toggle, weight)
    }

    await userEvent.click(bytes)
    expect(bytes.getAttribute('aria-checked')).toBe('true')
    expect(cueOf(bytes).weight).toBeGreaterThan(offWeights.get(bytes) as number)
    expect(cueOf(bytes).shadow).toContain('inset')
    expect(host.querySelector('.asm-row .mc-bytes')).not.toBeNull()
    expect(onAsmDisplay).toHaveBeenLastCalledWith({ syntax: 'intel', bytes: true })

    await userEvent.click(focus)
    expect(focus.getAttribute('aria-checked')).toBe('true')
    expect(cueOf(focus).weight).toBeGreaterThan(offWeights.get(focus) as number)
    expect(cueOf(focus).shadow).toContain('inset')
    expect(onAsmDisplay).toHaveBeenLastCalledWith({ syntax: 'intel', bytes: true, focus: true })

    await userEvent.click(ripChange)
    expect(ripChange.getAttribute('aria-checked')).toBe('true')
    expect(cueOf(ripChange).weight).toBeGreaterThan(offWeights.get(ripChange) as number)
    expect(cueOf(ripChange).shadow).toContain('inset')
    expect(onAsmDisplay).toHaveBeenLastCalledWith({ syntax: 'intel', bytes: true, focus: true, ripChange: true })

    change({ target: 'arm64' })
    expect([att.disabled, intel.disabled], 'while the listing on screen is the x86-64 one').toEqual([false, false])
    pane.setProgram({
      kind: 'listing',
      listing: listings.arm64,
      config: { ...DEFAULT_ASM_CONFIG, target: 'arm64' },
      executable: false,
    })
    expect(att.disabled).toBe(true)
    expect(intel.disabled).toBe(true)
    expect(att.title).toBe('arm64 has one syntax')
    expect(intel.title).toBe('arm64 has one syntax')
    expect(menu.querySelector('button.asm-bytes')).not.toBeNull()
    expect(menu.querySelector('button.asm-focus')).not.toBeNull()
    expect(menu.querySelector('button.asm-rip-change')).not.toBeNull()

    for (const toggle of [bytes, focus, ripChange]) {
      await userEvent.click(toggle)
      expect(toggle.getAttribute('aria-checked')).toBe('false')
      expect(cueOf(toggle).weight).toBe(offWeights.get(toggle))
      expect(cueOf(toggle).shadow).toBe('none')
    }
  })

  it('keeps the ⋯ menu width and left edge steady when toggling "highlight current construct"', async () => {
    const prevStyle = document.documentElement.getAttribute('data-style')
    try {
      for (const style of ['instrument', 'paper'] as const) {
        document.documentElement.setAttribute('data-style', style)
        document.body.innerHTML = ''
        const { host } = mount()
        await userEvent.click(moreOf(host))
        const menu = menuOf(moreOf(host))
        const focus = menu.querySelector<HTMLButtonElement>('button.asm-focus') as HTMLButtonElement
        expect(focus.textContent).toBe('highlight current construct')
        expect(focus.getAttribute('aria-checked')).toBe('false')

        const before = menu.getBoundingClientRect()
        await userEvent.click(focus)
        expect(focus.getAttribute('aria-checked')).toBe('true')
        const afterOn = menu.getBoundingClientRect()
        expect(afterOn.width, `${style}: menu width shifted when checked`).toBeCloseTo(before.width, 2)
        expect(afterOn.left, `${style}: menu left shifted when checked`).toBeCloseTo(before.left, 2)

        await userEvent.click(focus)
        expect(focus.getAttribute('aria-checked')).toBe('false')
        const afterOff = menu.getBoundingClientRect()
        expect(afterOff.width, `${style}: menu width shifted when unchecked`).toBeCloseTo(before.width, 2)
        expect(afterOff.left, `${style}: menu left shifted when unchecked`).toBeCloseTo(before.left, 2)
      }
    } finally {
      if (prevStyle === null) document.documentElement.removeAttribute('data-style')
      else document.documentElement.setAttribute('data-style', prevStyle)
    }
  })
})

describe('AsmPane listing, panels, linking, and marks', () => {
  it('holds an instruction’s pc in the one element its marks are drawn on, and none where it has no pc', () => {
    const { host } = mount()
    const drawn = [...host.querySelectorAll<HTMLElement>('.asm-row:not(.is-label)')]
    const mapped = drawn.filter((r) => !r.hasAttribute('data-unmapped'))
    const unmapped = drawn.filter((r) => r.hasAttribute('data-unmapped'))
    expect(mapped.length, 'precondition: a row with a pc').toBeGreaterThan(0)
    expect(unmapped.length, 'precondition: a row with none').toBeGreaterThan(0)
    for (const row of mapped) {
      const pc = listings['x86-64'].rows[Number(row.getAttribute('aria-rowindex')) - 1]?.pc
      const names = [...row.querySelectorAll('.rxm-pc > .row-name')]
      expect(names.map((n) => n.textContent)).toEqual([`pc${pc}`])
    }
    for (const row of unmapped) {
      expect(row.querySelector('.row-name')).toBeNull()
      expect(row.querySelector('.rxm-pc')?.textContent).toBe('')
    }
  })

  it('links mapped rows, ignores unmapped rows, and paints link/focus marks', async () => {
    const { host, pane, linkInstr } = mount()
    const mappedIdx = listings['x86-64'].rows.findIndex((r, i) => r.kind === 'Inst' && r.pc !== null && i < 15)
    const unmappedIdx = listings['x86-64'].rows.findIndex((r, i) => r.kind === 'Inst' && r.pc === null && i < 15)
    const mappedRow = listings['x86-64'].rows[mappedIdx]
    expect(mappedRow?.pc).not.toBeNull()
    expect(unmappedIdx).toBeGreaterThanOrEqual(0)

    const rowEl = (idx: number) =>
      host.querySelector<HTMLElement>(`.asm-row[aria-rowindex="${idx + 1}"]`) as HTMLElement
    expect(rowEl(unmappedIdx).hasAttribute('data-unmapped')).toBe(true)

    await userEvent.click(rowEl(mappedIdx))
    expect(linkInstr).toHaveBeenCalledExactlyOnceWith(mappedRow?.pc)

    await userEvent.click(rowEl(unmappedIdx))
    expect(linkInstr).toHaveBeenCalledTimes(1)

    pane.setFocus([mappedRow?.pc as number])
    pane.render(null, CONTROLS)
    expect(rowEl(mappedIdx).classList.contains('is-focus')).toBe(false)

    await userEvent.click(moreOf(host))
    const focusToggle = menuOf(moreOf(host)).querySelector<HTMLButtonElement>('button.asm-focus') as HTMLButtonElement
    await userEvent.click(focusToggle)
    expect(rowEl(mappedIdx).classList.contains('is-focus')).toBe(true)

    await userEvent.click(focusToggle)
    expect(rowEl(mappedIdx).classList.contains('is-focus')).toBe(false)

    pane.setLink([mappedRow?.pc as number], true)
    expect(rowEl(mappedIdx).classList.contains('is-linked')).toBe(true)
  })

  it('populates registers, flags, rtNote, call stack, and heap, and marks rax + heap result cells', async () => {
    const { host, pane } = mount()
    const before = sampleState({ flags: 0x0001 })
    const frame = sampleState()
    pane.render(frame, CONTROLS, before)

    const regRows = [...host.querySelectorAll<HTMLElement>('.rxm-registers .rxm-register')]
    expect(regRows).toHaveLength(17)
    expect(regRows.map((r) => r.querySelector('dt')?.textContent)).toEqual([...REG_NAMES])
    expect(host.querySelector('.value-groups, .value-group-label'), 'one group, with no name over it').toBeNull()
    expect(
      regRows.filter((r) => r.classList.contains('is-changed')).map((r) => r.querySelector('dt')?.textContent),
    ).toEqual(['rax'])

    await userEvent.click(moreOf(host))
    const ripToggle = menuOf(moreOf(host)).querySelector<HTMLButtonElement>(
      'button.asm-rip-change',
    ) as HTMLButtonElement
    await userEvent.click(ripToggle)
    expect(
      [...host.querySelectorAll<HTMLElement>('.rxm-registers .rxm-register')]
        .filter((r) => r.classList.contains('is-changed'))
        .map((r) => r.querySelector('dt')?.textContent),
    ).toEqual(['rax', 'rip'])
    await userEvent.click(ripToggle)

    const flagChips = [...host.querySelectorAll<HTMLElement>('.rxm-registers .asm-flag')]
    expect(flagChips.map((el) => `${el.dataset.flag}=${el.dataset.set}`)).toEqual(['CF=1', 'ZF=1', 'SF=0', 'OF=0'])
    expect(flagChips.filter((el) => el.classList.contains('is-set')).map((el) => el.dataset.flag)).toEqual(['CF', 'ZF'])
    expect(flagChips.filter((el) => el.classList.contains('is-changed')).map((el) => el.dataset.flag)).toEqual(['ZF'])

    const rtNote = host.querySelector<HTMLElement>('.rxm-registers .asm-rt-note')
    expect(rtNote?.textContent).toBe('rt_tick() → 0')
    expect(rtNote?.title).toContain('redextape-native-rt')
    expect(rtNote?.getAttribute('aria-description')).toContain('redextape-native-rt')

    const stackItems = [...host.querySelectorAll<HTMLElement>('.rxm-stack .rxm-frame')]
    expect(stackItems).toHaveLength(2)
    expect(stackItems[0]?.textContent).toContain('0024')
    expect(stackItems[1]?.textContent).toContain('$main')

    const heapLines = [...host.querySelectorAll<HTMLElement>('.rxm-heap .rxm-cell-line')]
    expect(heapLines).toHaveLength(2)
    expect(heapLines[0]?.textContent).not.toContain('←')

    pane.setResult(true)
    pane.render(frame, CONTROLS)
    const markedRegs = [...host.querySelectorAll<HTMLElement>('.rxm-registers .rxm-register')]
    expect(markedRegs[0]?.querySelector('dt')?.textContent).toBe('rax')
    expect(markedRegs[0]?.classList.contains('is-result')).toBe(true)
    expect(markedRegs.filter((r) => r.classList.contains('is-result'))).toHaveLength(1)
    expect(host.querySelectorAll('.rxm-heap .rxm-cell-line.is-result')).toHaveLength(2)
  })

  it('clears .is-next while scrolling followRow into view on end-of-run frames', () => {
    const { host, pane } = mount()
    const insts = listings['x86-64'].rows.flatMap((r, i) => (r.kind === 'Inst' ? [i] : []))
    const firstRow = insts[0] as number
    const lastRow = insts.at(-1) as number

    pane.render(sampleState({ next: firstRow, followRow: firstRow, step: 0 }), CONTROLS)
    expect(rowInView(host, firstRow)).toBe(true)
    expect(rowInView(host, lastRow)).toBe(false)

    pane.render(sampleState({ next: null, followRow: lastRow, step: 10 }), CONTROLS)
    expect(rowInView(host, lastRow)).toBe(true)
    expect(host.querySelector('.asm-row.is-next')).toBeNull()
    expect(host.querySelector('.asm-row[aria-current]')).toBeNull()

    // The mark comes from the frame's `next` alone, under terminal controls too: set, it is marked; null, it is not.
    const terminal = controlState(true, 'step 11 of 11 — the call stack is full', false, false, false)
    pane.render(sampleState({ next: lastRow, followRow: lastRow, step: 11 }), terminal)
    expect(host.querySelector('.asm-row.is-next')?.getAttribute('aria-rowindex')).toBe(String(lastRow + 1))
    pane.render(sampleState({ next: null, followRow: lastRow, step: 11 }), terminal)
    expect(rowInView(host, lastRow)).toBe(true)
    expect(host.querySelector('.asm-row.is-next')).toBeNull()
    expect(host.querySelector('.asm-row[aria-current]')).toBeNull()

    // Held while the edit recompiles, a frame with `next` set is still marked.
    pane.render(
      sampleState({ next: firstRow, followRow: firstRow, step: 0 }),
      controlState(true, 'step 0', false, false, false, true),
    )
    expect(host.querySelector('.asm-row.is-next')?.getAttribute('aria-rowindex')).toBe(String(firstRow + 1))
  })
})

describe('AsmPane layout', () => {
  // ITS OWN CASE, since the cases over `MACHINE_VIEWS` leave this view out: `mountMachineLayout` picks each view's
  // columns and share by its kind.
  it('switches arrangement where two and three machine-word columns fit, and gives its row half the listing’s height', async () => {
    const { host, pane } = mount({ width: 600 })
    pane.render(sampleState(), CONTROLS)
    const machine = host.querySelector('.rxm-machine') as HTMLElement
    for (const [w, want] of [
      [479, 'narrow'],
      [480, 'medium'],
      [723, 'medium'],
      [724, 'wide'],
    ] as const) {
      host.style.width = `${w}px`
      await frames()
      expect(machine.dataset.arrangement, `at ${w} px`).toBe(want)
    }
    // TALL ENOUGH THAT EVERY REGION IS OVER ITS FLOOR, so each is drawn at its share.
    host.style.height = '1600px'
    await frames()
    const listing = listingPanel(host).getBoundingClientRect().height
    expect(listing, 'precondition: the listing drawn').toBeGreaterThan(0)
    expect(machine.getBoundingClientRect().height / listing).toBeCloseTo(0.5, 2)
  })
})

describe('AsmPane, drawing a frame', () => {
  // THE ROW IS TOLD AT EVERY DRAW WHETHER IT IS HIDDEN (`MachineRow.setHidden`), and a row that fits itself and
  // syncs its panel stack each time reads the layout in the middle of every frame of a run.
  it('asks nothing of its panel stack when the frame hides and shows nothing', async () => {
    const { pane } = mount()
    pane.render(sampleState(), CONTROLS)
    await frames()
    const sync = vi.spyOn(PanelStack.prototype, 'sync')
    try {
      for (let step = 3; step < 8; step += 1) pane.render(sampleState({ step }), CONTROLS)
      // A FRAME ON, so a `hidden` written again would have reached the stack's observer by now.
      await frames()
      expect(sync).not.toHaveBeenCalled()
    } finally {
      sync.mockRestore()
    }
  })
})

describe('AsmPane non-executable arm64 mode and notices', () => {
  it('renders arm64 disassembly with notice and hides machine row and step controls', () => {
    const { host, pane, change } = mount({
      target: 'arm64',
      program: {
        kind: 'listing',
        listing: listings.arm64,
        config: { ...DEFAULT_ASM_CONFIG, target: 'arm64' },
        executable: false,
      },
    })
    expect(notice(host)?.textContent).toBe(ASM_COPY.arm64Notice)
    expect(host.querySelector('.view-steps')).toBeNull()
    expect((host.querySelector('.rxm-machine') as HTMLElement).hidden).toBe(true)
    expect(host.querySelectorAll('.asm-row').length).toBeGreaterThan(0)
    const follow = host.querySelector<HTMLButtonElement>('.table-reattach') as HTMLButtonElement
    expect(follow).not.toBeNull()
    expect(follow.hidden).toBe(false)
    expect(follow.disabled).toBe(true)
    expect(follow.getAttribute('aria-pressed')).toBe('false')
    expect(follow.title).toBe('arm64 disassembly does not step')

    // Calling `setStepsShown(true)` per frame while arm64 stays active does not bring step controls back.
    pane.setStepsShown(true)
    expect(host.querySelector('.view-steps')).toBeNull()

    // Switching back to executable x86-64 brings step controls and machine row back.
    change({ target: 'x86-64' })
    pane.setProgram({ kind: 'listing', listing: listings['x86-64'], config: DEFAULT_ASM_CONFIG, executable: true })
    expect(notice(host)).toBeNull()
    expect(host.querySelector('.view-steps')).not.toBeNull()
    expect((host.querySelector('.rxm-machine') as HTMLElement).hidden).toBe(false)
    expect(follow.hidden).toBe(false)
    expect(follow.disabled).toBe(false)
    expect(follow.getAttribute('aria-pressed')).toBe('true')
    expect(follow.title).toBe('follow current instruction')
  })

  it('has its step buttons off from the choice of arm64, and those of another view on the same listing on', () => {
    const [left, stays] = [mount(), mount()]
    left.change({ target: 'arm64' })
    const on = ({ host, pane }: ReturnType<typeof mount>) => {
      pane.render(null, CONTROLS)
      return [...host.querySelectorAll<HTMLButtonElement>('.controls button')].filter((b) => !b.disabled && !b.hidden)
    }
    expect(on(left)).toEqual([])
    expect(on(stays).length).toBeGreaterThan(0)
    expect(left.host.querySelector('.step')?.textContent, 'the step the listing is at').toBe('step 2 of 10')
    left.change({ target: 'x86-64' })
    expect(on(left), 'and back').toHaveLength(on(stays).length)
  })

  it('keeps 0 .panel-boundary elements when resizing arm64 across MachineRow breakpoints and restores x86-64 boundaries', async () => {
    const { host, pane, change } = mount({
      width: 1000,
      target: 'arm64',
      program: {
        kind: 'listing',
        listing: listings.arm64,
        config: { ...DEFAULT_ASM_CONFIG, target: 'arm64' },
        executable: false,
      },
    })
    const machine = host.querySelector('.rxm-machine') as HTMLElement
    const stackRegion = host.querySelector('.machine-stack') as HTMLElement
    const heapRegion = host.querySelector('.machine-heap') as HTMLElement
    const boundaries = () =>
      [...host.querySelectorAll<HTMLElement>('.panel-boundary')].map((b) => `${b.dataset.above}|${b.dataset.below}`)

    for (const w of [1000, 600, 360, 1000, 600]) {
      host.style.width = `${w}px`
      await frames()
      expect(boundaries(), `arm64 at ${w}px has no boundaries`).toEqual([])
      expect(machine.hidden).toBe(true)
      expect(stackRegion.hidden).toBe(true)
      expect(heapRegion.hidden).toBe(true)
    }

    // Switching back to executable x86-64 at medium (600px) restores regions and boundaries cleanly.
    change({ target: 'x86-64' })
    pane.setProgram({ kind: 'listing', listing: listings['x86-64'], config: DEFAULT_ASM_CONFIG, executable: true })
    await frames()
    expect(machine.hidden).toBe(false)
    expect(machine.dataset.arrangement).toBe('medium')
    expect(stackRegion.hidden).toBe(true)
    expect(heapRegion.hidden).toBe(false)
    expect(boundaries()).toEqual(['listing|machine', 'machine|heap'])

    host.style.width = '360px'
    await frames()
    expect(machine.dataset.arrangement).toBe('narrow')
    expect(stackRegion.hidden).toBe(false)
    expect(heapRegion.hidden).toBe(false)
    expect(boundaries()).toEqual(['listing|machine', 'machine|stack', 'stack|heap'])

    host.style.width = '1000px'
    await frames()
    expect(machine.dataset.arrangement).toBe('wide')
    expect(stackRegion.hidden).toBe(true)
    expect(heapRegion.hidden).toBe(true)
    expect(boundaries()).toEqual(['listing|machine'])
  })

  it('shows load failure Retry button and hands focus to listing toggle when notice leaves', async () => {
    const { host, change, onAsmRetry } = mount({ load: 'failed', loadError: 'network down', program: null })
    const btn = host.querySelector<HTMLButtonElement>('button.asm-retry')
    expect(btn).not.toBeNull()
    expect(btn?.textContent).toBe(ASM_COPY.retry)
    expect(computeAccessibleName(btn as HTMLButtonElement)).toBe(ASM_COPY.retryLabel)
    expect(btn?.title).toBe(ASM_COPY.retryLabel)

    await userEvent.click(btn as HTMLButtonElement)
    expect(onAsmRetry).toHaveBeenCalledOnce()
    expect(document.activeElement).toBe(btn)

    change({ load: 'loading' })
    expect(host.querySelector('button.asm-retry')).toBeNull()
    expect(notice(host)?.textContent).toBe(ASM_COPY.loading)
    expect(document.activeElement).toBe(listingPanel(host).querySelector('.panel-toggle'))
  })

  it('renders frame emulator error in .asm-notice.is-error with function, offset, bytes, and message', () => {
    const { host, pane } = mount()
    pane.render(
      sampleState({
        next: null,
        error: { message: 'illegal opcode', func: 0, offset: 0x001c, bytesHex: '0f0b' },
      }),
      CONTROLS,
    )
    const err = notice(host)
    expect(err?.classList.contains('is-error')).toBe(true)
    const text = err?.textContent ?? ''
    expect(text).toContain('illegal opcode')
    expect(text).toContain('$main')
    expect(text).toContain('001c')
    expect(text).toContain('0f0b')
  })

  it('mounts .asm-notice outside role="grid", keeps it visible on scrolled/mid-program frames, and hides it when collapsed or drawn over', async () => {
    const { host, pane, change } = mount({
      target: 'arm64',
      program: {
        kind: 'listing',
        listing: listings.arm64,
        config: { ...DEFAULT_ASM_CONFIG, target: 'arm64' },
        executable: false,
      },
    })
    const armNotice = notice(host) as HTMLElement
    expect(armNotice.closest('[role="grid"]')).toBeNull()
    expect(armNotice.parentElement).toBe(listingPanel(host))
    expect(armNotice.nextElementSibling).toBe(listingBox(host))

    const staysPinnedAboveGrid = (el: HTMLElement) => {
      const panelRect = listingPanel(host).getBoundingClientRect()
      const noticeRect = el.getBoundingClientRect()
      const gridRect = listingBox(host).getBoundingClientRect()
      expect(noticeRect.height).toBeGreaterThan(0)
      expect(noticeRect.top).toBeGreaterThanOrEqual(panelRect.top - 0.5)
      expect(noticeRect.bottom).toBeLessThanOrEqual(gridRect.top + 0.5)
    }

    staysPinnedAboveGrid(armNotice)
    listingBox(host).scrollTop = listingBox(host).scrollHeight
    listingBox(host).dispatchEvent(new Event('scroll'))
    staysPinnedAboveGrid(armNotice)

    // Mid-program emulator error on x86-64 stays pinned above the scrolled listing when followRow jumps near the end.
    const insts = listings['x86-64'].rows.flatMap((r, i) => (r.kind === 'Inst' ? [i] : []))
    const firstRow = insts[0] as number
    const lastRow = insts.at(-1) as number
    change({ target: 'x86-64' })
    pane.setProgram({ kind: 'listing', listing: listings['x86-64'], config: DEFAULT_ASM_CONFIG, executable: true })
    pane.render(
      sampleState({
        next: null,
        followRow: lastRow,
        error: { message: 'illegal opcode', func: 0, offset: 0x001c, bytesHex: '0f0b' },
      }),
      CONTROLS,
    )
    expect(rowInView(host, firstRow)).toBe(false)
    expect(rowInView(host, lastRow)).toBe(true)
    const errNotice = notice(host) as HTMLElement
    expect(errNotice.classList.contains('is-error')).toBe(true)
    staysPinnedAboveGrid(errNotice)

    // Collapsing the listing panel hides the notice cleanly without breaking `[hidden]`.
    const toggle = listingPanel(host).querySelector<HTMLButtonElement>('.panel-toggle') as HTMLButtonElement
    await userEvent.click(toggle)
    expect(errNotice.hidden).toBe(true)
    expect(getComputedStyle(errNotice).display).toBe('none')

    await userEvent.click(toggle)
    expect(errNotice.hidden).toBe(false)
    expect(getComputedStyle(errNotice).display).not.toBe('none')

    // Maximising another panel triggers `Panel.drawOver(false)` on the listing panel and must hide the notice too.
    const regMax = host.querySelector<HTMLButtonElement>(
      '.panel[data-panel="registers"] button.panel-maximise',
    ) as HTMLButtonElement
    await userEvent.click(regMax)
    expect(listingPanel(host).dataset.open).toBe('false')
    expect(errNotice.hidden).toBe(true)
    expect(getComputedStyle(errNotice).display).toBe('none')

    await userEvent.click(regMax)
    expect(listingPanel(host).dataset.open).toBe('true')
    expect(errNotice.hidden).toBe(false)
    expect(getComputedStyle(errNotice).display).not.toBe('none')
  })
})

describe('AsmPane column alignment and syntax colouring', () => {
  const instRows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.asm-row:not(.is-label)')]

  const operandLeftOf = (rows: readonly HTMLElement[], mnemonic: string): number => {
    const row = rows.find((r) => r.querySelector('.mc-mnemonic')?.textContent === mnemonic)
    expect(row, `drawn row for mnemonic ${mnemonic}`).toBeDefined()
    const ops = row?.querySelector<HTMLElement>('.mc-operands')
    expect(ops, `operands element for ${mnemonic}`).not.toBeNull()
    return (ops as HTMLElement).getBoundingClientRect().left
  }

  const calleeLeftOf = (rows: readonly HTMLElement[], instrText: string): number => {
    const row = rows.find((r) => r.querySelector('.mc-instr')?.textContent === instrText)
    expect(row, `drawn row for ${instrText}`).toBeDefined()
    const callee = row?.querySelector<HTMLElement>('.mc-callee')
    expect(callee, `callee comment for ${instrText}`).not.toBeNull()
    return (callee as HTMLElement).getBoundingClientRect().left
  }

  it('aligns .mc-operands and .mc-callee columns vertically on sum-to.rxt across AT&T, Intel, and bytes toggle', async () => {
    const { host } = mount({
      program: { kind: 'listing', listing: sumToX86, config: DEFAULT_ASM_CONFIG, executable: true },
    })
    await frames()

    const attRows = instRows(host)
    const attOperandLefts = ['movl', 'movabsq', 'movq', 'callq'].map((m) => operandLeftOf(attRows, m))
    for (const left of attOperandLefts) expect(Math.abs(left - (attOperandLefts[0] as number))).toBeLessThanOrEqual(0.5)

    const attCalleeLefts = ['movabsq $0x0, %rcx', 'callq *%rcx', 'callq sum_to.0'].map((t) => calleeLeftOf(attRows, t))
    for (const left of attCalleeLefts) expect(Math.abs(left - (attCalleeLefts[0] as number))).toBeLessThanOrEqual(0.5)

    // Widest instruction in sum-to.rxt (`cmovbq 0x00a8(%rip), %rax`, 27ch including `' '` separator) shares the exact
    // `.mc-instr` right edge as shorter instructions (`movabsq $0x0, %rcx`).
    const movabsInstr = attRows
      .find((r) => r.querySelector('.mc-instr')?.textContent === 'movabsq $0x0, %rcx')
      ?.querySelector<HTMLElement>('.mc-instr')
    expect(movabsInstr).toBeDefined()
    const movabsRight = (movabsInstr as HTMLElement).getBoundingClientRect().right
    const cmovRowIdx = sumToX86.rows.findIndex(
      (r) => r.kind === 'Inst' && /^cmovbq 0x[0-9a-f]{4}\(%rip\), %rax$/.test(r.text),
    )
    expect(cmovRowIdx).toBeGreaterThanOrEqual(0)
    const { mnemonicCh, instrCh } = mcListingMetrics(sumToX86, 'att')
    const { operands } = splitAsm(sumToX86.rows[cmovRowIdx]?.text ?? '')
    expect(mnemonicCh + 1 + operands.length, 'precondition: the row picked is the widest').toBe(instrCh)
    listingBox(host).scrollTop = cmovRowIdx * 24
    listingBox(host).dispatchEvent(new Event('scroll'))
    await frames()
    const cmovInstr = host.querySelector<HTMLElement>(`.asm-row[aria-rowindex="${cmovRowIdx + 1}"] .mc-instr`)
    expect(cmovInstr).not.toBeNull()
    expect(Math.abs((cmovInstr as HTMLElement).getBoundingClientRect().right - movabsRight)).toBeLessThanOrEqual(0.5)
    listingBox(host).scrollTop = 0
    listingBox(host).dispatchEvent(new Event('scroll'))
    await frames()

    await userEvent.click(
      host.querySelector<HTMLButtonElement>(
        '.asm-syntax-switch [role="radio"][data-value="intel"]',
      ) as HTMLButtonElement,
    )
    await userEvent.click(moreOf(host))
    const menu = menuOf(moreOf(host))
    await userEvent.click(menu.querySelector<HTMLButtonElement>('button.asm-bytes') as HTMLButtonElement)
    await frames()

    const intelRows = instRows(host)
    const intelOperandLefts = ['mov', 'sub', 'test', 'call'].map((m) => operandLeftOf(intelRows, m))
    for (const left of intelOperandLefts) {
      expect(Math.abs(left - (intelOperandLefts[0] as number))).toBeLessThanOrEqual(0.5)
    }

    const intelCalleeLefts = ['mov rcx, 0x0', 'call rcx', 'call sum_to.0'].map((t) => calleeLeftOf(intelRows, t))
    for (const left of intelCalleeLefts) {
      expect(Math.abs(left - (intelCalleeLefts[0] as number))).toBeLessThanOrEqual(0.5)
    }
  })

  it('colours syntax tokens with palette variables and preserves clean instruction textContent', async () => {
    const { host, pane, change } = mount({
      program: { kind: 'listing', listing: sumToX86, config: DEFAULT_ASM_CONFIG, executable: true },
    })
    await frames()

    const box = listingBox(host)
    // EVERY COLOUR APART, so no check passes because two palette colours agree: in every built-in palette the name
    // colour is the text colour, and in the default one the punctuation grey is the dim text's.
    const apart = ['--fg-dim', '--tok-ident', '--tok-punct', '--tok-operator', '--tok-nat', '--tok-keyword']
    for (const [i, name] of apart.entries()) host.style.setProperty(name, `rgb(${i + 1}, ${i + 1}, ${i + 1})`)
    /** The colour `var(name)` draws in the listing, read off a probe there. */
    const colour = (name: string) => {
      const probe = document.createElement('span')
      probe.style.color = `var(${name})`
      box.append(probe)
      const c = getComputedStyle(probe).color
      probe.remove()
      return c
    }
    expect(new Set(apart.map(colour)).size, 'precondition: the colours apart').toBe(apart.length)
    const movlRow = instRows(host).find((r) => r.querySelector('.mc-instr')?.textContent === 'movl $0x5, %r12d')
    expect(movlRow).toBeDefined()
    expect(movlRow?.querySelector('.asm-cell')?.textContent).toContain('movl $0x5, %r12d')

    const callSymRow = instRows(host).find((r) => r.querySelector('.mc-instr')?.textContent === 'callq sum_to.0')
    expect(callSymRow).toBeDefined()
    expect(callSymRow?.querySelector('.asm-cell')?.textContent).toContain('callq sum_to.0')

    const mnem = movlRow?.querySelector<HTMLElement>('.mc-mnemonic.listing-tok-mnemonic') as HTMLElement
    const reg = movlRow?.querySelector<HTMLElement>('.mc-operands .listing-tok-reg') as HTMLElement
    const imm = movlRow?.querySelector<HTMLElement>('.mc-operands .listing-tok-imm') as HTMLElement
    const punct = movlRow?.querySelector<HTMLElement>('.mc-operands .listing-tok-punct') as HTMLElement
    const sym = callSymRow?.querySelector<HTMLElement>('.mc-operands .listing-tok-sym') as HTMLElement

    expect(mnem).not.toBeNull()
    expect(reg).not.toBeNull()
    expect(imm).not.toBeNull()
    expect(punct).not.toBeNull()
    expect(sym).not.toBeNull()

    expect(getComputedStyle(mnem).color).toBe(colour('--tok-keyword'))
    expect(Number(getComputedStyle(mnem).fontWeight)).toBeGreaterThanOrEqual(600)
    expect(getComputedStyle(reg).color).toBe(colour('--tok-operator'))
    expect(getComputedStyle(imm).color).toBe(colour('--tok-nat'))
    expect(getComputedStyle(punct).color).toBe(colour('--tok-punct'))
    expect(getComputedStyle(sym).color).toBe(colour('--tok-ident'))
    expect(getComputedStyle(sym).fontWeight).toBe('600')

    // Verify arm64 renders aligned operands and syntax token classes too.
    change({ target: 'arm64' })
    pane.setProgram({
      kind: 'listing',
      listing: sumToArm64,
      config: { ...DEFAULT_ASM_CONFIG, target: 'arm64' },
      executable: false,
    })
    await frames()

    const armRows = instRows(host)
    const armOperandLefts = ['stp', 'mov', 'bl'].map((m) => operandLeftOf(armRows, m))
    for (const left of armOperandLefts) expect(Math.abs(left - (armOperandLefts[0] as number))).toBeLessThanOrEqual(0.5)
    expect(host.querySelector('.asm-row .mc-operands .listing-tok-reg')).not.toBeNull()
    expect(host.querySelector('.asm-row .mc-operands .listing-tok-imm')).not.toBeNull()
    expect(host.querySelector('.asm-row .mc-operands .listing-tok-punct')).not.toBeNull()
    expect(host.querySelector('.asm-row .mc-operands .listing-tok-sym')?.textContent).toBe('sum_to.0')
  })

  it('keeps a trailing gap after .rxm-pc when pc >= 100 with bytes off and on', async () => {
    const listingForPc = (pc: number): McListing => ({
      target: 'x86-64',
      functions: [{ name: 'u0:0', label: '$main', size: 1, first_row: 0 }],
      rows: [
        { kind: 'Function', function: 0, offset: 0, bytes: '', pc: null, text: '', intel: null, callee: null },
        { kind: 'Inst', function: 0, offset: 0, bytes: 'c3', pc, text: 'retq', intel: 'ret', callee: null },
      ],
    })
    const assertPcGap = (host: HTMLElement, nextSelector: '.mc-instr' | '.mc-bytes', expectedPc: string) => {
      const row = instRows(host)[0] as HTMLElement
      const pcEl = row.querySelector<HTMLElement>('.rxm-pc') as HTMLElement
      const nextEl = row.querySelector<HTMLElement>(nextSelector) as HTMLElement
      expect(pcEl.textContent).toBe(expectedPc)
      const textRange = document.createRange()
      textRange.selectNodeContents(pcEl)
      const textEnd = textRange.getBoundingClientRect().right
      const pcRect = pcEl.getBoundingClientRect()
      const nextRect = nextEl.getBoundingClientRect()
      expect(pcRect.right).toBeGreaterThan(textEnd + 1)
      expect(nextRect.left).toBeGreaterThanOrEqual(pcRect.right - 0.5)
      expect(nextRect.left).toBeGreaterThan(textEnd + 1)
    }

    const { host, pane } = mount({
      program: { kind: 'listing', listing: listingForPc(100), config: DEFAULT_ASM_CONFIG, executable: true },
    })
    await frames()
    assertPcGap(host, '.mc-instr', 'pc100')

    await userEvent.click(moreOf(host))
    await userEvent.click(
      menuOf(moreOf(host)).querySelector<HTMLButtonElement>('button.asm-bytes') as HTMLButtonElement,
    )
    await frames()
    assertPcGap(host, '.mc-bytes', 'pc100')

    pane.setProgram({ kind: 'listing', listing: listingForPc(1000), config: DEFAULT_ASM_CONFIG, executable: true })
    await frames()
    assertPcGap(host, '.mc-bytes', 'pc1000')
  })

  it('keeps names in line, and a marked name’s ground clear of the offset before it, at every width and offset', async () => {
    const listingAt = (offsets: readonly string[]): McListing => ({
      target: 'x86-64',
      functions: [{ name: 'u0:0', label: '$main', size: 1, first_row: 0 }],
      rows: [
        { kind: 'Function', function: 0, offset: 0, bytes: '', pc: null, text: '', intel: null, callee: null },
        ...offsets.map((digits) => ({
          kind: 'Inst' as const,
          function: 0,
          offset: Number.parseInt(digits, 16),
          bytes: 'c3',
          pc: 100,
          text: 'retq',
          intel: 'ret',
          callee: null,
        })),
      ],
    })
    const { host, pane } = mount()
    for (const width of [640, 480, 360]) {
      host.style.width = `${width}px`
      for (const [offsets, columns] of [
        [['0029'], 6],
        [['0029', '12345'], 6],
        [['0029', '12345', '123456'], 7],
        [['0029', '12345', '1234567'], 8],
      ] as const) {
        const program = listingAt(offsets)
        pane.setProgram({ kind: 'listing', listing: program, config: DEFAULT_ASM_CONFIG, executable: true })
        // THE LONGEST OFFSET'S ROW RUNS NEXT, the one whose name's ground has the least room.
        pane.render(sampleState({ next: offsets.length, followRow: offsets.length }), CONTROLS)
        await frames()
        const at = `to ${offsets.at(-1)} at ${width}px`
        const rows = instRows(host)
        expect(rows.length, `${at}, precondition: every row drawn`).toBe(offsets.length)
        expect(rows.at(-1)?.classList.contains('is-next'), `${at}, precondition: the last row runs next`).toBe(true)
        for (const [i, row] of rows.entries()) {
          const text = document.createRange()
          text.selectNodeContents(row.querySelector('.mc-offset') as HTMLElement)
          const digits = text.toString()
          expect(digits, 'precondition: the offset').toBe(offsets[i])
          const offset = text.getBoundingClientRect()
          const name = (row.querySelector('.row-name') as HTMLElement).getBoundingClientRect().left
          // THE GROUND REACHES 2PX ROUND THE NAME, which `marks.test.ts` holds.
          expect(name - 2, `${at}: a gap after ${digits}`).toBeGreaterThan(offset.right + 1)
          const ch = offset.width / digits.length
          expect((name - offset.left) / ch, `${at}: ${digits}’s column`).toBeCloseTo(columns, 1)
        }
      }
    }
  })

  it('adds extra gutter spacing after .rxm-pc on wide panes and collapses it on compact panes', async () => {
    const { host } = mount({
      program: { kind: 'listing', listing: sumToX86, config: DEFAULT_ASM_CONFIG, executable: true },
    })
    const gapAt = async (widthPx: number): Promise<number> => {
      host.style.width = `${widthPx}px`
      await frames()
      const pcEl = instRows(host)[0]?.querySelector<HTMLElement>('.rxm-pc') as HTMLElement
      return Number.parseFloat(getComputedStyle(pcEl).marginRight)
    }

    const wideGap = await gapAt(640)
    const midGap = await gapAt(480)
    const compactGap = await gapAt(360)

    expect(wideGap).toBeGreaterThan(midGap)
    expect(midGap).toBeGreaterThan(0)
    expect(compactGap).toBe(0)
  })
})
