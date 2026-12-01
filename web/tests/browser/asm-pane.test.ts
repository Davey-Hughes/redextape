import { computeAccessibleName } from 'dom-accessibility-api'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import init, { compile } from '../../../pkg/redextape_wasm.js'
import initArm64, { machineCode as arm64Code } from '../../../pkg-mc-arm64/redextape_mc_wasm.js'
import initX86, { machineCode as x86Code } from '../../../pkg-mc-x86-64/redextape_mc_wasm.js'
import { REG_NAMES, type RegName } from '../../src/asm-exec'
import { AsmPane, type AsmPanels } from '../../src/asm-pane'
import { ASM_COPY, type AsmCompiled, type AsmConfig, type AsmState, DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import { INTENT_MS } from '../../src/clif-intent'
import { EXAMPLE_ENCODING, EXAMPLES } from '../../src/examples'
import type { ClifLoad } from '../../src/protocol'
import type { McListing, McTarget } from '../../src/types'
import { type AsmDisplay, DEFAULT_ASM_DISPLAY } from '../../src/workspace'
import { controlState, frames, hearLoops, menuOf, moreOf, paneEvents } from './harness'

/**
 * Browser unit tests for `AsmPane` on its own: three header pickers, `⋯` syntax/bytes menu items, `watchIntent` on the
 * ISA radios, row link clicks (mapped vs unmapped), register/stack/heap panels, result marks, end-of-run follow, arm64
 * disassembly mode, load-failure Retry focus handoff, and frame emulator error notices.
 */

const CONTROLS = controlState(true, 'step 2 of 10')

const listings = {} as Record<McTarget, McListing>

beforeAll(async () => {
  await page.viewport(1280, 1000)
  await init()
  await initX86()
  await initArm64()
  const fact = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''
  const { session } = compile(fact, EXAMPLE_ENCODING) as { session: { clifInput(): unknown; free(): void } | null }
  if (session === null) throw new Error('fact.rxt compiled to no session')
  listings['x86-64'] = x86Code(session.clifInput(), 'as-built') as McListing
  listings.arm64 = arm64Code(session.clifInput(), 'as-built') as McListing
  session.free()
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
    config?: AsmConfig
    width?: number
  } = {},
) {
  const host = document.createElement('section')
  host.className = 'pane'
  host.dataset.kind = 'asm'
  host.style.width = `${opts.width ?? 1000}px`
  host.style.height = '900px'
  document.body.append(host)

  const onAsmConfig = vi.fn()
  const onAsmDisplay = vi.fn()
  const onAsmRetry = vi.fn()
  const onAsmIntent = vi.fn()
  const linkInstr = vi.fn()
  const pane = new AsmPane(
    host,
    {
      ...paneEvents(),
      asmConfig: onAsmConfig,
      asmDisplay: onAsmDisplay,
      asmRetry: onAsmRetry,
      asmIntent: onAsmIntent,
      linkInstr,
    },
    opts.panels ?? {},
    {},
    opts.display ?? DEFAULT_ASM_DISPLAY,
    opts.config ?? DEFAULT_ASM_CONFIG,
  )
  pane.setLoad(opts.load ?? 'ready', opts.loadError ?? null)
  pane.setProgram(
    opts.program === undefined
      ? { kind: 'listing', listing: listings['x86-64'], config: DEFAULT_ASM_CONFIG, executable: true }
      : opts.program,
    opts.rxmReason,
  )
  pane.render(null, CONTROLS)
  return { host, pane, onAsmConfig, onAsmDisplay, onAsmRetry, onAsmIntent, linkInstr }
}

const notice = (host: HTMLElement) => host.querySelector<HTMLElement>('p.asm-notice')
const listingPanel = (host: HTMLElement) =>
  host.querySelector<HTMLElement>('.panel[data-panel="listing"]') as HTMLElement
const listingBox = (host: HTMLElement) => listingPanel(host).querySelector<HTMLElement>('.asm-listing') as HTMLElement
const radio = (host: HTMLElement, label: string, value: string) =>
  host.querySelector<HTMLButtonElement>(
    `[role="radiogroup"][aria-label="${label}"] [data-value="${value}"]`,
  ) as HTMLButtonElement

function rowInView(host: HTMLElement, row: number): boolean {
  const el = host.querySelector<HTMLElement>(`.asm-row[aria-rowindex="${row + 1}"]`)
  if (el === null) return false
  const r = el.getBoundingClientRect()
  const box = listingBox(host).getBoundingClientRect()
  return r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5
}

describe('AsmPane header pickers and menu', () => {
  it('renders emitter, ISA, and optimisation radio groups and dispatches config changes only for enabled choices', async () => {
    const { host, onAsmConfig } = mount()

    const groups = [...host.querySelectorAll<HTMLElement>('.asm-pickers [role="radiogroup"]')]
    expect(groups.map((g) => g.getAttribute('aria-label'))).toEqual(['emitter', 'target', 'listing'])

    const clif = radio(host, 'emitter', 'clif')
    const llvm = radio(host, 'emitter', 'llvm')
    expect(clif.getAttribute('aria-checked')).toBe('true')
    expect(llvm.disabled).toBe(true)
    expect(llvm.title).toBe(ASM_COPY.llvmTooltip)
    expect(llvm.getAttribute('aria-description')).toBe(ASM_COPY.llvmTooltip)

    const x86 = radio(host, 'target', 'x86-64')
    const arm64 = radio(host, 'target', 'arm64')
    expect(x86.getAttribute('aria-checked')).toBe('true')
    expect(x86.title).toBe(ASM_COPY.x86Hint)
    expect(arm64.title).toBe(ASM_COPY.arm64Hint)

    const asBuilt = radio(host, 'listing', 'as-built')
    const optimised = radio(host, 'listing', 'optimised')
    expect(asBuilt.getAttribute('aria-checked')).toBe('true')
    expect(optimised.getAttribute('aria-checked')).toBe('false')

    llvm.click()
    expect(onAsmConfig).not.toHaveBeenCalled()

    await userEvent.click(optimised)
    expect(onAsmConfig).toHaveBeenCalledWith({ emitter: 'clif', target: 'x86-64', listing: 'optimised' })

    await userEvent.click(arm64)
    expect(onAsmConfig).toHaveBeenCalledWith({ emitter: 'clif', target: 'arm64', listing: 'optimised' })
  })

  it('triggers onAsmIntent on ISA radio hover intent without switching config', async () => {
    const { host, onAsmIntent, onAsmConfig } = mount()
    const arm64 = radio(host, 'target', 'arm64')
    arm64.focus()
    await new Promise((r) => setTimeout(r, INTENT_MS + 40))
    expect(onAsmIntent).toHaveBeenCalledWith('arm64')
    expect(onAsmConfig).not.toHaveBeenCalled()
  })

  it('shows AT&T / Intel syntax and machine code bytes in the ⋯ menu, hides syntax on arm64, and updates rows in place', async () => {
    const { host, pane, onAsmConfig, onAsmDisplay } = mount()
    const instWithIntel = listings['x86-64'].rows.find(
      (r, idx) => r.kind === 'Inst' && r.intel !== null && r.intel !== r.text && idx < 15,
    )
    expect(instWithIntel, 'fixture has an x86-64 row whose intel and AT&T text differ').toBeDefined()
    const rowIdx = listings['x86-64'].rows.indexOf(instWithIntel as NonNullable<typeof instWithIntel>)
    const rowText = () => host.querySelector(`.asm-row[aria-rowindex="${rowIdx + 1}"] .asm-cell`)?.textContent ?? ''

    expect(rowText()).toContain(instWithIntel?.text)
    expect(host.querySelector('.mc-bytes')).toBeNull()

    await userEvent.click(moreOf(host))
    const menu = menuOf(moreOf(host))
    const intel = menu.querySelector<HTMLButtonElement>('[role="radio"][data-value="intel"]') as HTMLButtonElement
    const att = menu.querySelector<HTMLButtonElement>('[role="radio"][data-value="att"]') as HTMLButtonElement
    const bytes = menu.querySelector<HTMLButtonElement>('button.asm-bytes') as HTMLButtonElement
    const focus = menu.querySelector<HTMLButtonElement>('button.asm-focus') as HTMLButtonElement
    const ripChange = menu.querySelector<HTMLButtonElement>('button.asm-rip-change') as HTMLButtonElement

    expect(att.getAttribute('aria-checked')).toBe('true')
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

    await userEvent.click(intel)
    expect(intel.getAttribute('aria-checked')).toBe('true')
    expect(rowText()).toContain(instWithIntel?.intel)
    expect(onAsmDisplay).toHaveBeenCalledWith({ syntax: 'intel' })
    expect(onAsmConfig).not.toHaveBeenCalled()

    await userEvent.click(bytes)
    expect(bytes.getAttribute('aria-checked')).toBe('true')
    expect(cueOf(bytes).weight).toBeGreaterThan(offWeights.get(bytes) as number)
    expect(cueOf(bytes).shadow).toContain('inset')
    expect(host.querySelector('.asm-row .mc-bytes')).not.toBeNull()
    expect(onAsmDisplay).toHaveBeenLastCalledWith({ syntax: 'intel', bytes: true })
    expect(onAsmConfig).not.toHaveBeenCalled()

    await userEvent.click(focus)
    expect(focus.getAttribute('aria-checked')).toBe('true')
    expect(cueOf(focus).weight).toBeGreaterThan(offWeights.get(focus) as number)
    expect(cueOf(focus).shadow).toContain('inset')
    expect(onAsmDisplay).toHaveBeenLastCalledWith({ syntax: 'intel', bytes: true, focus: true })
    expect(onAsmConfig).not.toHaveBeenCalled()

    await userEvent.click(ripChange)
    expect(ripChange.getAttribute('aria-checked')).toBe('true')
    expect(cueOf(ripChange).weight).toBeGreaterThan(offWeights.get(ripChange) as number)
    expect(cueOf(ripChange).shadow).toContain('inset')
    expect(onAsmDisplay).toHaveBeenLastCalledWith({ syntax: 'intel', bytes: true, focus: true, ripChange: true })
    expect(onAsmConfig).not.toHaveBeenCalled()

    pane.setConfig({ emitter: 'clif', target: 'arm64', listing: 'as-built' })
    expect(menu.querySelector('[role="radio"][data-value="intel"]')).toBeNull()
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
})

describe('AsmPane listing, panels, linking, and marks', () => {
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

    // Terminal cap stops keep followRow visible while clearing .is-next even if the recorded snapshot carried `next`.
    pane.render(
      sampleState({ next: lastRow, followRow: lastRow, step: 11 }),
      controlState(true, 'step 11 of 11 — the call stack is full', false, false, false),
    )
    expect(rowInView(host, lastRow)).toBe(true)
    expect(host.querySelector('.asm-row.is-next')).toBeNull()
    expect(host.querySelector('.asm-row[aria-current]')).toBeNull()

    // While `recompiling` is true, .is-next stays painted regardless of stepText formatting.
    pane.render(
      sampleState({ next: firstRow, followRow: firstRow, step: 0 }),
      controlState(true, 'step 0', false, false, false, true),
    )
    expect(host.querySelector('.asm-row.is-next')?.getAttribute('aria-rowindex')).toBe(String(firstRow + 1))
  })
})

describe('AsmPane non-executable arm64 mode and notices', () => {
  it('renders arm64 disassembly with notice and hides machine row and step controls', () => {
    const { host, pane } = mount({
      config: { ...DEFAULT_ASM_CONFIG, target: 'arm64' },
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

    // Calling `setStepsShown(true)` per frame while arm64 stays active does not bring step controls back.
    pane.setStepsShown(true)
    expect(host.querySelector('.view-steps')).toBeNull()

    // Switching back to executable x86-64 brings step controls and machine row back.
    pane.setConfig(DEFAULT_ASM_CONFIG)
    pane.setProgram({ kind: 'listing', listing: listings['x86-64'], config: DEFAULT_ASM_CONFIG, executable: true })
    expect(notice(host)).toBeNull()
    expect(host.querySelector('.view-steps')).not.toBeNull()
    expect((host.querySelector('.rxm-machine') as HTMLElement).hidden).toBe(false)
  })

  it('keeps 0 .panel-boundary elements when resizing arm64 across MachineRow breakpoints and restores x86-64 boundaries', async () => {
    const { host, pane } = mount({
      width: 1000,
      config: { ...DEFAULT_ASM_CONFIG, target: 'arm64' },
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
    pane.setConfig(DEFAULT_ASM_CONFIG)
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
    const { host, pane, onAsmRetry } = mount({ load: 'failed', loadError: 'network down', program: null })
    const btn = host.querySelector<HTMLButtonElement>('button.asm-retry')
    expect(btn).not.toBeNull()
    expect(btn?.textContent).toBe(ASM_COPY.retry)
    expect(computeAccessibleName(btn as HTMLButtonElement)).toBe(ASM_COPY.retryLabel)
    expect(btn?.title).toBe(ASM_COPY.retryLabel)

    await userEvent.click(btn as HTMLButtonElement)
    expect(onAsmRetry).toHaveBeenCalledExactlyOnceWith('x86-64')
    expect(document.activeElement).toBe(btn)

    pane.setLoad('loading', null)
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
    const { host, pane } = mount({
      config: { ...DEFAULT_ASM_CONFIG, target: 'arm64' },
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
    pane.setConfig(DEFAULT_ASM_CONFIG)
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
