import { commands, userEvent } from 'vitest/browser'
import type { LlvmHandle } from '../../src/clif-loader'
import { type LegKey, legOfKey } from '../../src/flag-keys'
import { LAYOUT_STORAGE_KEY, type LayoutNode } from '../../src/layout'
import type { RunReply, RunRequest } from '../../src/protocol'
import { defaultWorkspace, serializeWorkspace, type Workspace } from '../../src/workspace'
import { type Heard, sleep, THROWN } from './clif-fixture'
import { host, stepOfLine, stepTextOf, until } from './harness'
import { pressLevel } from './own-flags-fixture'

/**
 * What every request for `pkg-llvm` asks for: its module, asked for first, and its wasm. **THE ONE MATCH ANY FILE PLANS A
 * REQUEST UNDER**: a tab's files share a context, whose route for another match would let the request go without asking
 * this one's (`vite.config.ts`'s `planFor`).
 */
export const LLVM_MATCH = 'pkg-llvm/redextape_llvm_wasm'

/** The source beside an llvm view. */
export const SOURCE_AND_LLVM: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.5, 0.5],
  children: [
    { kind: 'leaf', id: 'source', pane: 'source' },
    { kind: 'leaf', id: 'llvm-0', pane: 'llvm' },
  ],
}

/** The source, an rxm view and an llvm view side by side: the page's other runs beside the llvm one. */
export const SOURCE_RXM_AND_LLVM: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.34, 0.33, 0.33],
  children: [
    { kind: 'leaf', id: 'source', pane: 'source' },
    { kind: 'leaf', id: 'rxm-0', pane: 'rxm' },
    { kind: 'leaf', id: 'llvm-0', pane: 'llvm' },
  ],
}

/**
 * The llvm view's host, **FOUND BY ITS KIND**: shown again after it was hidden, the view is under a new leaf id. **THE
 * CAST HIDES THE `null` OF A HIDDEN VIEW**, which a case that hides one asks for by `=== null`.
 */
export const llvmView = (): HTMLElement =>
  document.querySelector<HTMLElement>('#views section.pane[data-kind="llvm"]') as HTMLElement

/** What the llvm view says instead of its lines, without the label of any button after it; `null` for no notice. */
export const llvmNotice = (): string | null =>
  llvmView()?.querySelector<HTMLElement>('p.clif-notice')?.firstChild?.textContent ?? null

/** The llvm view's step line, and its listing as drawn: how many rows it has and the text of those on screen. */
export const llvmStepLine = (): string => llvmView()?.querySelector('.step')?.textContent ?? ''
export const llvmDrawn = (): string =>
  [
    llvmView()?.querySelector('[aria-rowcount]')?.getAttribute('aria-rowcount') ?? 'none',
    ...[...(llvmView()?.querySelectorAll('.clif-row') ?? [])].map((r) => r.textContent ?? ''),
  ].join('\n')

/**
 * Step the rxm view on by one, then give it a run at `-O2`, which starts at step 0: what shows that the page's other
 * runs go on beside an llvm view that has none. **THE NEW RUN IS THE WORKER'S**, where a step can be one the page has.
 */
export async function rxmGoesOn(): Promise<void> {
  await until(() => stepOfLine(stepTextOf('rxm-0')) >= 0, 'the rxm view to show its run')
  const at = stepOfLine(stepTextOf('rxm-0'))
  await userEvent.click(host('rxm-0')?.querySelector('.controls button[aria-label="one step forward"]') as HTMLElement)
  await until(() => stepOfLine(stepTextOf('rxm-0')) === at + 1, 'the rxm view to step')
  await pressLevel('rxm-0', '-O2')
  await until(() => stepOfLine(stepTextOf('rxm-0')) === 0, 'the worker to give the rxm view its run at -O2')
}

const isOfLlvm = (m: RunRequest | RunReply): boolean => {
  switch (m.kind) {
    case 'llvm-load':
    case 'llvm-listing':
      return true
    case 'compile':
      return m.legs.some((want) => want.view === 'llvm')
    case 'ensure-leg':
      return m.want.view === 'llvm'
    case 'result':
      return Object.keys(m.legs).some((key) => legOfKey(key as LegKey) === 'llvm')
    default:
      return 'key' in m && legOfKey(m.key) === 'llvm'
  }
}

/** Everything in `heard` that asks the worker for the llvm package or a run of it, or that the worker says of one. */
export const llvmSaid = (heard: readonly Heard[]): string[] =>
  heard.map((h) => ('request' in h ? h.request : h.reply)).flatMap((m) => (isOfLlvm(m) ? [m.kind] : []))

/** Store a wide workspace whose tree is `tree`, with `more` over it, for the next `mountAt` to open. */
export function storeWorkspace(tree: LayoutNode, more: Partial<Workspace> = {}): void {
  localStorage.setItem(
    LAYOUT_STORAGE_KEY,
    serializeWorkspace({ ...defaultWorkspace('wide'), tree, focused: 'source', ...more }),
  )
}

/** The `pkg-llvm` requests the page reported since this file's watch started, as `clifRequests` reads `pkg-clif`'s. */
export async function llvmRequests(): Promise<string[]> {
  const log = await commands.watchRequests('read', LLVM_MATCH)
  if (log === null) throw new Error('this file started no watch of the pkg-llvm requests')
  return log.page
}

/** `llvmRequests` once it holds one, read every 50 ms, or a throw after 10 s naming what never came. */
export async function llvmFetched(): Promise<string[]> {
  const started = performance.now()
  for (;;) {
    const page = await llvmRequests()
    if (page.length > 0) return page
    if (performance.now() - started > 10_000) throw new Error('timed out after 10000ms waiting for a pkg-llvm request')
    await sleep(50)
  }
}

/**
 * The writer's refusal, as a stubbed package says it. **A STUB, NOT A PROGRAM**: no program `pkg/` compiles is one
 * the writer refuses, and `llvm-package.test.ts` reaches the refusal itself, from an input built by hand.
 */
export const REFUSAL = 'call to undefined label `missing`'

/**
 * A module for `pkg-llvm`'s, or for `pkg-clif`'s given `ClifSession`: the package itself, loaded under another URL,
 * whose stepper throws `thrown` when built.
 */
export const stub = (thrown: string, session: 'LlvmSession' | 'ClifSession' = 'LlvmSession'): string => `
const real = await import(new URL('?real', import.meta.url).href)
export default real.default
export class ${session} {
  constructor() {
    throw ${thrown}
  }
}
`

/** What the worker posts as a stepper of `stepping`'s is built and at each `free` of it, numbered as they are built. */
export type StepperSaid = { readonly kind: 'stepper-built' | 'stepper-freed'; readonly id: number }

/**
 * A module for `pkg-llvm`'s whose `LlvmSession` is the real stepper, which says when it is built and freed. Given
 * `throws`, its method throws `THROWN` once it has answered that many calls, as `throwing`'s does; given `cap`, its run
 * pauses at that many steps; given `setup`, every frame before that step says it is inside a setup, for no program is
 * known whose setup outlasts a leg's marks.
 */
export const stepping = (how: {
  readonly throws?: readonly [method: keyof LlvmHandle, after: number]
  readonly cap?: number
  readonly setup?: number
}): string => `
const real = await import(new URL('?real', import.meta.url).href)
export default real.default
const { throws, cap, setup } = ${JSON.stringify(how)}
let built = 0
export class LlvmSession {
  constructor(input) {
    const stepper = new real.LlvmSession(cap === undefined ? input : { ...input, caps: { ...input.caps, steps: cap } })
    const id = built++
    let left = throws?.[1]
    self.postMessage({ kind: 'stepper-built', id })
    return new Proxy(stepper, {
      get: (target, key) => (...args) => {
        if (key === 'free') self.postMessage({ kind: 'stepper-freed', id })
        if (key === throws?.[0] && left-- <= 0) throw new Error('${THROWN}')
        const said = target[key](...args)
        return key === 'state' && setup !== undefined ? { ...said, in_setup: said.step < setup } : said
      },
    })
  }
}
`

/** What a stubbed package that traps throws: the error a wasm `unreachable` raises. */
export const TRAP = `new WebAssembly.RuntimeError('unreachable')`
