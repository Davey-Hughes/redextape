import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { commands, page, userEvent } from 'vitest/browser'
import { legOfKey } from '../../src/flag-keys'
import { n } from '../../src/format'
import { EXTEND_STEPS } from '../../src/protocol'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { CASE_MS, MC_X86_WATCH } from './asm-fixture'
import { capSessionWorkers, hearSessionWorkers, repliesOf, requestsOf } from './clif-fixture'
import {
  chooseEncoding,
  compile,
  host,
  noticeText,
  resultsText,
  SHELL,
  sourceBeside,
  stateIdle,
  stepOfLine,
  stepTextOf,
  until,
} from './harness'
import { viewKey } from './user-event-fixture'

/**
 * End-to-end cap behavior for `asm`: recoverable `Steps` cap pauses at the tripping `rt_tick` `callq` row with
 * `continue` (`button.extend`) visible and resumes cleanly via `raiseStepCapBy(EXTEND_STEPS)`; terminal `Stack` and
 * `Heap` caps stop cleanly without offering `continue`; and a share link's asm step past a `Stack` cap clamps there,
 * its notice naming the cap as the step line does (6a spec §5.4).
 */

const CAPPED_LOOP = 'let mut n = 2200; while n > 0 { n = n - 1; } n'
const DEEP_RECURSION = 'fn dive(n) { if n == 0 { 0 } else { dive(n - 1) } }\ndive(10)'
const HEAP_ALLOC = '[1, 2, 3]'

const TERMINAL_CAPS_STUB = `
const real = await import(new URL('?real', import.meta.url).href)
export default real.default
export const machineCode = real.machineCode
export const machineCodeExecutable = real.machineCodeExecutable
export class NativeRuntime extends real.NativeRuntime {
  constructor(input, safeDepth) {
    super({ ...input, caps: { ...input.caps, heap: 2, stack: 3 } }, Math.min(safeDepth, 3))
  }
}
`

let capped: ReturnType<typeof capSessionWorkers>
let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView
let mounts = 0

async function mount(): Promise<EditorView> {
  const spec = mounts === 0 ? '../../src/main' : `../../src/main?remount=${mounts}`
  mounts += 1
  document.body.innerHTML = SHELL
  const ready: EditorView = await (await import(/* @vite-ignore */ spec)).ready
  await until(stateIdle, 'initial compile settled')
  return ready
}

const asm = () => host('asm-0') as HTMLElement
const toEnd = () => asm().querySelector<HTMLButtonElement>('.controls button.to-newest') as HTMLButtonElement
const extend = () => asm().querySelector<HTMLButtonElement>('.controls button.extend') as HTMLButtonElement
const nextRow = () => asm().querySelector<HTMLElement>('.asm-row.is-next')

beforeAll(async () => {
  await commands.stubRequest(MC_X86_WATCH, null)
  // Install hearSessionWorkers before capSessionWorkers so capped.restore() preserves ear's Worker proxy for remounts.
  ear = hearSessionWorkers()
  capped = capSessionWorkers()
  await page.viewport(1280, 1400)
  view = await mount()
  await chooseEncoding('binary')
  await until(stateIdle, 'the TM run under binary')
}, CASE_MS)

afterAll(async () => {
  await commands.stubRequest(MC_X86_WATCH, null)
  capped.restore()
  ear.restore()
})

describe('asm step cap and terminal stack/heap caps', () => {
  it(
    'stops at the tripping rt_tick callq row with continue visible, raises via EXTEND_STEPS, and resumes to halt',
    async () => {
      const compiledMark = ear.heard.length
      await compile(view, CAPPED_LOOP)
      await viewKey('7')
      await until(
        () =>
          host('asm-0') !== null &&
          repliesOf(ear.heard.slice(compiledMark), 'frames').some((r) => r.leg === 'asm' && r.done === 'capped') &&
          /^step 0\b/.test(stepTextOf('asm-0')),
        'asm capped fill settled',
      )

      await userEvent.click(toEnd())
      await until(() => /^step [\d,]+ — stopped at the step cap$/.test(stepTextOf('asm-0')), 'asm at step cap stop')
      const capStep = stepOfLine(stepTextOf('asm-0'))
      expect(capStep).toBeGreaterThan(0)
      expect(extend().hidden).toBe(false)
      expect(extend().textContent).toBe('continue')

      const pausedRow = nextRow()
      expect(pausedRow).not.toBeNull()
      expect(pausedRow?.querySelector('.asm-cell')?.textContent ?? '').toContain('callq')
      expect(pausedRow?.querySelector('.mc-callee')?.textContent ?? '').toContain('rt_tick')

      // Ensure EXTEND_STEPS easily covers the remaining iterations of CAPPED_LOOP.
      expect(EXTEND_STEPS).toBeGreaterThan(2200)

      const extendMark = ear.heard.length
      await userEvent.click(extend())
      await until(
        () =>
          requestsOf(ear.heard.slice(extendMark), 'extend').some((r) => legOfKey(r.key) === 'asm') &&
          repliesOf(ear.heard.slice(extendMark), 'frames').some((r) => r.leg === 'asm' && r.done === 'ended') &&
          extend().hidden === true,
        'asm resumed past step cap to ended',
      )

      await userEvent.click(toEnd())
      await until(() => /^step ([\d,]+) of \1$/.test(stepTextOf('asm-0')), 'asm reached halt after extend')
      await until(() => resultsText().includes('asm 0'), 'readout settled with final asm value')
      expect(extend().hidden).toBe(true)
    },
    CASE_MS,
  )

  it(
    'surfaces terminal Stack and Heap caps without offering continue',
    async () => {
      // Remount a fresh worker with constrained Blink/NativeRuntime caps so Stack and Heap caps trigger rapidly.
      capped.restore()
      await commands.stubRequest(MC_X86_WATCH, TERMINAL_CAPS_STUB)
      view = await mount()
      await until(() => host('asm-0') !== null && stateIdle(), 'remounted app ready with asm-0 open')

      const stackMark = ear.heard.length
      await compile(view, DEEP_RECURSION)
      await until(
        () =>
          repliesOf(ear.heard.slice(stackMark), 'frames').some((r) => r.leg === 'asm' && r.done === 'stack-full') &&
          /^step 0\b/.test(stepTextOf('asm-0')),
        'Stack cap fill completed',
      )
      await userEvent.click(toEnd())
      await until(
        () => /^step [\d,]+ of [\d,]+ — the call stack is full$/.test(stepTextOf('asm-0')),
        'asm stopped on Stack cap',
      )
      expect(extend().hidden).toBe(true)
      expect(nextRow()).toBeNull()
      expect(resultsText()).toContain('the call stack is full')

      const heapMark = ear.heard.length
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: HEAP_ALLOC } })
      await until(() => stepTextOf('asm-0').includes('— recompiling'), 'asm-0 held while the edit recompiles')
      expect(nextRow(), 'the Stack-capped frame marks nothing next while held').toBeNull()
      await until(stateIdle, 'the Heap compile to finish')
      await until(
        () =>
          repliesOf(ear.heard.slice(heapMark), 'frames').some((r) => r.leg === 'asm' && r.done === 'heap-full') &&
          /^step 0\b/.test(stepTextOf('asm-0')),
        'Heap cap fill completed',
      )
      await userEvent.click(toEnd())
      await until(
        () => /^step [\d,]+ of [\d,]+ — the heap is full$/.test(stepTextOf('asm-0')),
        'asm stopped on Heap cap',
      )
      expect(extend().hidden).toBe(true)
      expect(nextRow()).toBeNull()
      expect(resultsText()).toContain('the heap is full')
    },
    CASE_MS,
  )

  it(
    "clamps a link's asm step past a Stack cap, and the notice names the cap as the step line does",
    async () => {
      // A mount of its own reads the link as it starts: a `hashchange` would reach the earlier mounts too.
      await commands.stubRequest(MC_X86_WATCH, TERMINAL_CAPS_STUB)
      const fragment = await linkBeforeFlags({
        program: DEEP_RECURSION,
        language: 'redextape',
        encoding: 'binary',
        workspace: serializeWorkspace({
          ...defaultWorkspace('wide'),
          tree: sourceBeside('asm-0', 'asm'),
          focused: 'source',
        }),
        positions: { asm: 100000 },
      })
      history.replaceState(null, '', `${location.pathname}${location.search}${fragment}`)
      view = await mount()
      await until(() => noticeText().startsWith("the link's asm step"), 'the clamp')
      const last = stepOfLine(stepTextOf('asm-0'))
      expect(stepTextOf('asm-0')).toBe(`step ${n(last)} of ${n(last)} — the call stack is full`)
      expect(noticeText()).toBe(`the link's asm step 100,000 is past the call stack's cap — showing step ${n(last)}`)
    },
    CASE_MS,
  )
})
