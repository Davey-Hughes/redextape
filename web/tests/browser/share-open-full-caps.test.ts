import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { n } from '../../src/format'
import { encodeLink, type Positions } from '../../src/share-link'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import { CASE_MS } from './asm-fixture'
import type { FullCaps } from './full-caps-session-worker'
import FULL_CAPS_WORKER from './full-caps-session-worker.ts?worker&url'
import { noticeText, SHELL, sourceBeside, stateIdle, stepOfLine, stepTextOf, until } from './harness'

/**
 * A LINK'S RXM OR CLIF STEP PAST A FULL STACK, HEAP OR FRAMES CAP CLAMPS THERE, **AND THE NOTICE NAMES THE CAP AS THE
 * STEP LINE DOES** (6a spec §5.4). Each case opens its link on a session worker whose rxm caps, which the clif stepper
 * takes too, are a few frames, cells or words, so a small program fills one in a few dozen steps.
 */

const DIVE = 'fn dive(n) { if n == 0 { 0 } else { dive(n - 1) } }\ndive(10)'

/** Each full cap: the caps it is filled under, a program that fills it, and the step line's and the notice's words. */
const FULL = [
  { cap: 'stack', caps: { stack: 3 }, program: DIVE, line: 'the call stack is full', why: "past the call stack's cap" },
  { cap: 'heap', caps: { heap: 2 }, program: '[1, 2, 3]', line: 'the heap is full', why: "past the heap's cap" },
  {
    cap: 'frames',
    caps: { mem: 4 },
    program: DIVE,
    line: 'its saved call frames are full',
    why: "past the saved call frames' cap",
  },
] as const

const POSITIONS: Readonly<Record<'rxm' | 'clif', Positions>> = { rxm: { rxm: 100000 }, clif: { clif: 100000 } }

let mounts = 0
let restore = () => {}

/**
 * Make every session worker made from now on `full-caps-session-worker.ts` under `caps`, until `restore`. The URL is
 * swapped as `capSessionWorkers` swaps it, and the caps go in the worker's `name`.
 */
function underCaps(caps: FullCaps): () => void {
  const PageWorker = globalThis.Worker
  globalThis.Worker = new Proxy(PageWorker, {
    construct(target, args: ConstructorParameters<typeof Worker>, newTarget) {
      if (!String(args[0]).includes('/session-worker.')) return Reflect.construct(target, args, newTarget)
      const made = [new URL(FULL_CAPS_WORKER, import.meta.url), { ...args[1], name: JSON.stringify(caps) }]
      return Reflect.construct(target, made, newTarget)
    },
  })
  return () => {
    globalThis.Worker = PageWorker
  }
}

/** Mount the app afresh on `fragment`, its first compile settled: a fresh mount reads the link as it starts. */
async function mountOn(fragment: string): Promise<void> {
  history.replaceState(null, '', `${location.pathname}${location.search}${fragment}`)
  const spec = mounts === 0 ? '../../src/main' : `../../src/main?remount=${mounts}`
  mounts += 1
  document.body.innerHTML = SHELL
  await (await import(/* @vite-ignore */ spec)).ready
  await until(stateIdle, 'the first compile')
}

beforeAll(async () => {
  await page.viewport(1280, 900)
})

afterEach(() => restore())

describe.each(['rxm', 'clif'] as const)("a link's %s step past a full cap", (leg) => {
  it.each(FULL)(
    'clamps at the $cap cap and the notice names it as the step line does',
    async ({ caps, program, line, why }) => {
      const fragment = await encodeLink({
        program,
        encoding: 'binary',
        workspace: serializeWorkspace({
          ...defaultWorkspace('wide'),
          tree: sourceBeside(`${leg}-0`, leg),
          focused: 'source',
        }),
        positions: POSITIONS[leg],
      })
      restore = underCaps(caps)
      await mountOn(fragment)
      await until(() => noticeText().startsWith(`the link's ${leg} step`), 'the clamp')
      const last = stepOfLine(stepTextOf(`${leg}-0`))
      expect(stepTextOf(`${leg}-0`)).toBe(`step ${n(last)} of ${n(last)} — ${line}`)
      expect(noticeText()).toBe(`the link's ${leg} step 100,000 is ${why} — showing step ${n(last)}`)
    },
    CASE_MS,
  )
})
