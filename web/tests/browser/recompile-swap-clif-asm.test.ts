import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { ASM_COPY } from '../../src/asm-view'
import type { McTarget, RunReply } from '../../src/protocol'
import { CASE_MS, FACT, LIST_DECLINED } from './asm-fixture'
import {
  compile,
  frame,
  frames,
  host,
  paneByLeaf,
  resultsText,
  SHELL,
  stateIdle,
  stepOfLine,
  stepTextOf,
  until,
} from './harness'
import { viewKey } from './user-event-fixture'

/**
 * Browser verification that holding `clif` and `asm` (`x86-64` and `arm64`) across recompile prevents empty,
 * loading, or `not run` flashes and keeps `arm64` step controls hidden while clearing cleanly on errors.
 */

const LIST_A = 'let _dead = [99]; [[1, 2], [3]]'

type Held = { readonly reply: RunReply; readonly hand: () => void }

let held: Held[] | null = null
const handed = new WeakSet<Event>()
const PageWorker = globalThis.Worker

const hold = (worker: Worker, e: MessageEvent): void => {
  if (held === null || handed.has(e)) return
  e.stopImmediatePropagation()
  held.push({
    reply: e.data as RunReply,
    hand: () => {
      const copy = new MessageEvent('message', { data: e.data })
      handed.add(copy)
      worker.dispatchEvent(copy)
    },
  })
}

let view: EditorView

const clif = () => host('clif-0') as HTMLElement
const asm = () => host('asm-0') as HTMLElement
const toEnd = (pane: HTMLElement) => pane.querySelector<HTMLButtonElement>('.controls button.to-newest')
const back = (pane: HTMLElement) =>
  pane.querySelector<HTMLButtonElement>('.controls button[aria-label="one step back"]') as HTMLButtonElement
const forward = (pane: HTMLElement) =>
  pane.querySelector<HTMLButtonElement>('.controls button[aria-label="one step forward"]') as HTMLButtonElement
const targetRadio = (target: McTarget) =>
  asm().querySelector<HTMLButtonElement>(
    `.asm-pickers [role="radiogroup"][aria-label="target"] [data-value="${target}"]`,
  ) as HTMLButtonElement

type ClifSample = {
  readonly rowCount: string
  readonly rows: number
  readonly firstRow: string
  readonly notice: string
  readonly step: string
  readonly values: number
  readonly stack: number
  readonly heap: number
}

type AsmSample = {
  readonly rowCount: string
  readonly rows: number
  readonly firstRow: string
  readonly notice: string
  readonly step: string
  readonly hasSteps: boolean
  readonly nonExec: boolean
  readonly machineHidden: boolean
  readonly regs: number
  readonly stack: number
  readonly stackNote: string
  readonly heap: number
  readonly heapNote: string
}

type FrameSample = { readonly clif: ClifSample; readonly asm: AsmSample }

const readClif = (): ClifSample => {
  const pane = clif()
  return {
    rowCount: pane.querySelector('.clif-listing')?.getAttribute('aria-rowcount') ?? 'none',
    rows: pane.querySelectorAll('.clif-row').length,
    firstRow: pane.querySelector('.clif-row .clif-cell')?.textContent ?? '',
    notice: pane.querySelector('p.clif-notice')?.textContent ?? 'none',
    step: stepTextOf('clif-0'),
    values: pane.querySelector('.rxm-registers')?.childElementCount ?? 0,
    stack: pane.querySelector('.rxm-stack')?.childElementCount ?? 0,
    heap: pane.querySelector('.rxm-heap')?.childElementCount ?? 0,
  }
}

const readAsm = (): AsmSample => {
  const pane = asm()
  return {
    rowCount: pane.querySelector('.asm-listing')?.getAttribute('aria-rowcount') ?? 'none',
    rows: pane.querySelectorAll('.asm-row').length,
    firstRow: pane.querySelector('.asm-row .asm-cell')?.textContent ?? '',
    notice: pane.querySelector('p.asm-notice')?.textContent ?? 'none',
    step: stepTextOf('asm-0'),
    hasSteps: pane.querySelector('.view-steps') !== null,
    nonExec: pane.querySelector('.asm-pane')?.hasAttribute('data-non-exec') ?? false,
    machineHidden: pane.querySelector<HTMLElement>('.rxm-machine')?.hidden === true,
    regs: pane.querySelectorAll('.rxm-register').length,
    stack: pane.querySelector('.rxm-stack')?.childElementCount ?? 0,
    stackNote: pane.querySelector('[data-panel="stack"] .panel-note')?.textContent ?? '',
    heap: pane.querySelector('.rxm-heap')?.childElementCount ?? 0,
    heapNote: pane.querySelector('[data-panel="heap"] .panel-note')?.textContent ?? '',
  }
}

const sampling = (): (() => FrameSample[]) => {
  const samples: FrameSample[] = []
  const probe = document.createElement('div')
  probe.style.cssText = 'position:fixed;left:-50px;top:0;height:1px;width:1px;pointer-events:none'
  document.body.append(probe)
  const observer = new ResizeObserver(() => samples.push({ clif: readClif(), asm: readAsm() }))
  observer.observe(probe)
  let on = true
  let width = 1
  const tick = () => {
    if (!on) return
    width = 3 - width
    probe.style.width = `${width}px`
    requestAnimationFrame(tick)
  }
  requestAnimationFrame(tick)
  return () => {
    on = false
    observer.disconnect()
    probe.remove()
    return samples
  }
}

/** Pump every worker reply one painted frame apart until the build for `target` settles. */
async function recompileOneFrameApart(
  target: McTarget,
  act: () => Promise<void>,
): Promise<{ readonly before: FrameSample; readonly samples: FrameSample[] }> {
  await frames()
  const before: FrameSample = { clif: readClif(), asm: readAsm() }
  const stop = sampling()
  held = []
  await act()
  await until(() => held?.some((r) => r.reply.kind === 'compiled') ?? false, 'new build compiled reply')
  const compiled = held
    ?.map((r) => r.reply)
    .find((r): r is Extract<RunReply, { kind: 'compiled' }> => r.kind === 'compiled')
  const gen = compiled?.gen ?? -1
  let sawCompiled = false
  let sawResult = false
  let clifDone = false
  let asmDone = false
  const settled = () => sawCompiled && sawResult && clifDone && asmDone
  for (let n = 0; !settled() || (held?.length ?? 0) > 0; n += 1) {
    if (n > 5_000) throw new Error('new build replies did not settle')
    const next = held?.shift()
    if (next === undefined) {
      await frame()
      continue
    }
    const r = next.reply
    if ('gen' in r && r.gen === gen) {
      if (r.kind === 'compiled') sawCompiled = true
      if (r.kind === 'result') sawResult = true
      if (r.kind === 'frames' && r.leg === 'clif' && r.done !== null) clifDone = true
      if (r.kind === 'clif-listing' && r.listing === null) clifDone = true
      if (target === 'x86-64' && r.kind === 'frames' && r.leg === 'asm' && r.done !== null) asmDone = true
      if (target === 'x86-64' && r.kind === 'asm-listing' && r.listing === null) asmDone = true
      if (target === 'arm64' && r.kind === 'asm-listing') asmDone = true
    }
    next.hand()
    await frames()
  }
  held = null
  await frames()
  await until(stateIdle, 'state idle after paced recompile')
  return { before, samples: stop() }
}

const settledReady = () =>
  until(
    () =>
      stateIdle() &&
      /^step \d+ of [\d,]+$/.test(stepTextOf('clif-0')) &&
      /^step \d+ of [\d,]+$/.test(stepTextOf('asm-0')) &&
      resultsText().includes('clif') &&
      resultsText().includes('asm'),
    'clif-0 and asm-0 settled',
  )

const transitionLabels = <T>(
  samples: readonly T[],
  matches: (s: T, ref: T) => boolean,
  before: T,
  after: T,
): string[] =>
  samples
    .map((s) => (matches(s, before) ? 'old' : matches(s, after) ? 'new' : JSON.stringify(s)))
    .filter((label, i, all) => label !== all[i - 1])

function assertSwap<T extends { readonly rowCount: string; readonly step: string }>(
  samples: readonly T[],
  before: T,
  after: T,
  bad: readonly T[],
  what: string,
  checkRecompiling: boolean,
): void {
  expect(samples.length, `precondition: sampled frames for ${what}`).toBeGreaterThan(5)
  expect(after.rowCount, `precondition: ${what} listing changed`).not.toBe(before.rowCount)
  expect(bad, `zero invalid frames for ${what}`).toEqual([])
  if (checkRecompiling) {
    const swapAt = samples.findIndex((s) => s.rowCount === after.rowCount)
    expect(swapAt, `precondition: ${what} swapped during sampled frames`).toBeGreaterThan(0)
    const preSwap = samples.slice(0, swapAt)
    const recompStart = preSwap.findIndex((s) => s.step.includes('— recompiling'))
    expect(recompStart, `${what} displays — recompiling during recompile`).toBeGreaterThanOrEqual(0)
    expect(preSwap.slice(recompStart).every((s) => s.step.includes('— recompiling'))).toBe(true)
  }
  expect(transitionLabels(samples, (a, b) => a.rowCount === b.rowCount, before, after)).toEqual(['old', 'new'])
}

describe('recompile-hold browser swaps for clif and asm', () => {
  beforeAll(async () => {
    globalThis.Worker = new Proxy(PageWorker, {
      construct(target, args: ConstructorParameters<typeof Worker>, newTarget) {
        const worker: Worker = Reflect.construct(target, args, newTarget)
        if (String(args[0]).includes('session-worker')) {
          worker.addEventListener('message', (e) => hold(worker, e as MessageEvent))
        }
        return worker
      },
    })
    await page.viewport(1600, 1200)
    document.body.innerHTML = SHELL
    view = await (await import('../../src/main')).ready
    await until(stateIdle, 'initial compile settled')
    await compile(view, LIST_A)
    await viewKey('5')
    await viewKey('6')
    await until(() => host('clif-0') !== null && host('asm-0') !== null, 'clif-0 and asm-0 mounted')
    await settledReady()
    for (const leaf of ['clif-0', 'asm-0']) {
      expect(
        paneByLeaf(leaf).querySelectorAll('button.panel-toggle[aria-expanded="false"]').length,
        `precondition: every panel open in ${leaf}`,
      ).toBe(0)
    }
  }, CASE_MS)

  afterEach(() => {
    const replies = held ?? []
    held = null
    for (const reply of replies) reply.hand()
  })

  afterAll(() => {
    globalThis.Worker = PageWorker
  })

  it(
    'swaps clif listing cleanly on valid edit with zero Loading clif…, empty rows, or not run frames',
    async () => {
      await userEvent.click(toEnd(clif()) as HTMLButtonElement)
      await until(() => /^step (\d+) of \1$/.test(stepTextOf('clif-0')), 'clif stepped to halt')
      expect(readClif().heap).toBeGreaterThan(0)

      const { before, samples } = await recompileOneFrameApart('x86-64', async () => {
        const at = view.state.doc.toString().lastIndexOf(']') - 1
        view.dispatch({ selection: { anchor: at } })
        view.focus()
        await userEvent.keyboard(', 4')
      })

      const after = readClif()
      expect(after.step).toMatch(/^step 0 of [\d,]+$/)
      const bad = samples
        .map((s) => s.clif)
        .filter(
          (c) =>
            c.notice !== 'none' ||
            c.rowCount === 'none' ||
            c.rows < 1 ||
            c.step === 'not run' ||
            c.values < 1 ||
            c.stack < 1 ||
            c.heap < 1,
        )
      assertSwap(
        samples.map((s) => s.clif),
        before.clif,
        after,
        bad,
        'clif',
        true,
      )

      await userEvent.click(forward(clif()))
      await until(() => stepOfLine(stepTextOf('clif-0')) === 1, 'clif steps cleanly after swap')
    },
    CASE_MS,
  )

  it(
    'swaps x86-64 asm listing, registers, stack, and heap cleanly with zero Loading machine code…, empty rows, or not run',
    async () => {
      await userEvent.click(toEnd(asm()) as HTMLButtonElement)
      await until(() => /^step (\d+) of \1$/.test(stepTextOf('asm-0')), 'asm stepped to halt')
      await userEvent.click(back(asm()))
      await until(() => !/^step (\d+) of \1$/.test(stepTextOf('asm-0')), 'asm stepped back onto retq')
      expect(asm().querySelectorAll('.rxm-heap .rxm-cell-line').length).toBeGreaterThan(0)
      expect(asm().querySelectorAll('.rxm-stack .rxm-frame').length).toBeGreaterThan(0)

      const { before, samples } = await recompileOneFrameApart('x86-64', async () => {
        const at = view.state.doc.toString().lastIndexOf(']') - 1
        view.dispatch({ selection: { anchor: at } })
        view.focus()
        await userEvent.keyboard(', 5')
      })

      const after = readAsm()
      expect(after.step).toMatch(/^step 0 of [\d,]+$/)
      expect(after.hasSteps).toBe(true)
      expect(after.regs).toBeGreaterThan(0)
      expect(after.stack).toBeGreaterThan(0)
      expect(after.stackNote).not.toBe('')
      expect(after.heap).toBeGreaterThan(0)
      expect(after.heapNote).not.toBe('')
      await until(() => resultsText().includes('asm'), 'results include asm')

      const bad = samples
        .map((s) => s.asm)
        .filter(
          (a) =>
            a.notice !== 'none' ||
            a.rowCount === 'none' ||
            a.rows < 1 ||
            a.step === 'not run' ||
            !a.hasSteps ||
            a.regs < 1 ||
            a.stack < 1 ||
            a.stackNote === '' ||
            a.heap < 1 ||
            a.heapNote === '',
        )
      assertSwap(
        samples.map((s) => s.asm),
        before.asm,
        after,
        bad,
        'x86-64 asm',
        true,
      )

      await userEvent.click(forward(asm()))
      await until(() => stepOfLine(stepTextOf('asm-0')) === 1, 'x86-64 asm steps cleanly after swap')
    },
    CASE_MS,
  )

  it(
    'swaps arm64 asm listing cleanly with zero Loading machine code…, empty rows, or step controls flashing in',
    async () => {
      await userEvent.click(targetRadio('arm64'))
      await until(
        () =>
          asm().querySelector('p.asm-notice')?.textContent === ASM_COPY.arm64Notice &&
          asm().querySelectorAll('.asm-row').length > 0 &&
          asm().querySelector('.view-steps') === null,
        'arm64 listing active',
      )

      const { before, samples } = await recompileOneFrameApart('arm64', async () => {
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: FACT } })
      })

      const after = readAsm()
      expect(after.notice).toBe(ASM_COPY.arm64Notice)
      expect(after.hasSteps).toBe(false)

      const bad = samples
        .map((s) => s.asm)
        .filter(
          (a) =>
            a.notice !== ASM_COPY.arm64Notice ||
            a.rowCount === 'none' ||
            a.rows < 1 ||
            a.hasSteps ||
            !a.nonExec ||
            !a.machineHidden,
        )
      assertSwap(
        samples.map((s) => s.asm),
        before.asm,
        after,
        bad,
        'arm64 asm',
        false,
      )
    },
    CASE_MS,
  )

  it(
    'clears held clif and asm listings cleanly on syntax-error and declined edits across arm64 and x86-64',
    async () => {
      // Clear held clif and arm64 asm on a syntax error.
      await compile(view, 'let x = ;')
      expect(readClif()).toMatchObject({
        rowCount: 'none',
        rows: 0,
        notice: 'none',
        step: 'not compiled',
        values: 0,
        stack: 0,
        heap: 0,
      })
      expect(readAsm()).toMatchObject({
        rowCount: 'none',
        rows: 0,
        notice: 'none',
        step: 'not compiled',
      })

      // Switch back to x86-64 on valid program, then clear held x86-64 asm and clif on syntax error.
      await userEvent.click(targetRadio('x86-64'))
      await compile(view, FACT)
      await settledReady()
      expect(readClif().rows).toBeGreaterThan(0)
      expect(readAsm().rows).toBeGreaterThan(0)

      await compile(view, 'fn (')
      expect(readClif()).toMatchObject({
        rowCount: 'none',
        rows: 0,
        notice: 'none',
        step: 'not compiled',
        values: 0,
        stack: 0,
        heap: 0,
      })
      expect(readAsm()).toMatchObject({
        rowCount: 'none',
        rows: 0,
        notice: 'none',
        step: 'not compiled',
        regs: 0,
        stack: 0,
        heap: 0,
      })

      // Restore valid program, then verify declined program clears held listings cleanly.
      await compile(view, FACT)
      await settledReady()
      await compile(view, LIST_DECLINED)
      await until(
        () =>
          readClif().notice.startsWith('No clif for this program: ') &&
          readAsm().notice.startsWith('No machine code for this program: '),
        'declined notices shown',
      )
      expect(readClif().rows).toBe(0)
      expect(readClif().rowCount).toBe('none')
      expect(readAsm().rows).toBe(0)
      expect(readAsm().rowCount).toBe('none')
    },
    CASE_MS,
  )
})
