import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands, page, userEvent } from 'vitest/browser'
import { ASM_COPY } from '../../src/asm-view'
import { BLINK_JS_WATCH, CASE_MS, FACT, MC_X86_WATCH } from './asm-fixture'
import { hearSessionWorkers, repliesOf } from './clif-fixture'
import { compile, host, resultsText, SHELL, stateIdle, stepOfLine, stepTextOf, until } from './harness'
import { viewKey } from './user-event-fixture'

/**
 * Isolated failure paths for `asm`:
 * 1) Failing the initial `blinkenlib.js` fetch shows `ASM_COPY.failed` + `Retry` while `rxm`/`clif` keep stepping,
 *    and clicking `Retry` loads Blink and steps `asm` cleanly.
 * 2) Triggering an emulator `AsmExecError` renders the error diagnostic naming function, hex offset, bytes, and reason
 *    while omitting `asm` from the readout strip.
 * Kept in a dedicated file because a worker memoizes its initial Blink/mc module load per instance.
 */

const TRAP_STUB = `
const real = await import(new URL('?real', import.meta.url).href)
export default real.default
export const machineCode = real.machineCode
export const machineCodeExecutable = real.machineCodeExecutable
export class NativeRuntime extends real.NativeRuntime {
  call() {
    throw new Error('synthetic guest trap')
  }
}
`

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
const rxm = () => host('rxm-0') as HTMLElement
const clif = () => host('clif-0') as HTMLElement
const notice = () => asm().querySelector<HTMLElement>('p.asm-notice')
const retry = () => asm().querySelector<HTMLButtonElement>('button.asm-retry')
const forward = (pane: HTMLElement) =>
  pane.querySelector<HTMLButtonElement>('.controls button[aria-label="one step forward"]') as HTMLButtonElement
const toEnd = (pane: HTMLElement) =>
  pane.querySelector<HTMLButtonElement>('.controls button.to-newest') as HTMLButtonElement

beforeAll(async () => {
  await commands.failRequests(BLINK_JS_WATCH, 0)
  await commands.stubRequest(MC_X86_WATCH, null)
  ear = hearSessionWorkers()
  await page.viewport(1280, 1400)
  view = await mount()
  await compile(view, FACT)
}, CASE_MS)

afterAll(async () => {
  ear.restore()
  await commands.failRequests(BLINK_JS_WATCH, 0)
  await commands.stubRequest(MC_X86_WATCH, null)
})

it(
  'shows ASM_COPY.failed and Retry when Blink fetch fails while rxm/clif step, then loads and steps on Retry',
  async () => {
    const loadsBefore = ear.heard.filter((h) => ('request' in h ? h.request.kind : h.reply.kind) === 'asm-load')
    expect(loadsBefore, 'precondition: no asm-load before arming Blink failure').toEqual([])

    await commands.failRequests(BLINK_JS_WATCH, 1)
    await viewKey('7')
    await until(
      () => host('asm-0') !== null && notice()?.textContent?.startsWith(ASM_COPY.failed) === true,
      'asm load failure notice',
    )
    expect(retry()?.textContent).toBe(ASM_COPY.retry)
    expect(retry()?.getAttribute('aria-label')).toBe(ASM_COPY.retryLabel)

    // Both rxm and clif keep working independently while asm load is failed.
    await until(() => stepTextOf('rxm-0').startsWith('step 0 of'), 'rxm ready')
    await userEvent.click(forward(rxm()))
    await until(() => stepTextOf('rxm-0').startsWith('step 1 of'), 'rxm stepped while asm failed')

    await viewKey('5')
    await until(() => host('clif-0') !== null && stepTextOf('clif-0').startsWith('step 0 of'), 'clif ready')
    await userEvent.click(forward(clif()))
    await until(() => stepTextOf('clif-0').startsWith('step 1 of'), 'clif stepped while asm failed')

    // Click Retry (the single failRequests=1 failure was spent) -> Blink loads and asm steps cleanly.
    await userEvent.click(retry() as HTMLButtonElement)
    await until(
      () => notice() === null && /^step 0 of \d+$/.test(stepTextOf('asm-0')) && resultsText().includes('asm'),
      'Retry loaded Blink and recorded asm',
    )
    await userEvent.click(forward(asm()))
    await until(() => stepOfLine(stepTextOf('asm-0')) === 1, 'asm stepped after Retry')
  },
  CASE_MS,
)

it(
  'renders AsmExecError diagnostic with function, offset, bytes, and reason while readout omits asm',
  async () => {
    await commands.stubRequest(MC_X86_WATCH, TRAP_STUB)
    const trapMark = ear.heard.length
    view = await mount()
    await until(
      () =>
        host('asm-0') !== null &&
        repliesOf(ear.heard.slice(trapMark), 'frames').some(
          (r) => r.leg === 'asm' && r.frames.some((f) => f.error !== null),
        ) &&
        stateIdle(),
      'emulator error frame recorded',
    )

    // Readout omits asm because asmLegResult maps stop.kind === 'error' to STEPPER_ABSENT.
    expect(resultsText()).not.toContain('asm')

    // Step to the final diagnostic frame and inspect AsmPane's error notice.
    await userEvent.click(toEnd(asm()))
    await until(() => notice()?.classList.contains('is-error') === true, 'AsmPane displays error notice at error frame')
    const errorFrame = repliesOf(ear.heard.slice(trapMark), 'frames')
      .filter((r) => r.leg === 'asm')
      .flatMap((r) => r.frames)
      .find((f) => f.error !== null)
    const err = errorFrame?.error
    expect(err, 'precondition: recorded error payload').toBeDefined()

    const msg = notice()?.textContent ?? ''
    expect(msg).toContain('synthetic guest trap')
    expect(msg).toContain(`+0x${(err?.offset ?? 0).toString(16).padStart(4, '0')}`)
    expect(msg).toContain(err?.bytesHex ?? '')
    expect(msg).toMatch(/\$main|func \d+|fact\.0/)
    expect(resultsText()).not.toContain('asm')
  },
  CASE_MS,
)
