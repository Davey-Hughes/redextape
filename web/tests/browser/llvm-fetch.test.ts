import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { INTENT_MS } from '../../src/clif-intent'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { hearSessionWorkers, requestsOf, sleep } from './clif-fixture'
import { host, mountAt, pageCentreOf, resetToFirstLoad, stateIdle, toggle, until } from './harness'
import { LLVM_MATCH, llvmRequests } from './llvm-fixture'

/**
 * **NOTHING OF `pkg-llvm` IS FETCHED WITHOUT INTENT** (LLVM IR view design §1, its anti-goals), heard as
 * `clif-fetch.test.ts` hears `pkg-clif`'s: not on load, not for a pointer passing over the toggle, and not on opening,
 * stepping or linking any other view. **THE CASES THAT FETCH HAVE FILES OF THEIR OWN**, for `clif-fetch`'s reason.
 */

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  // THE DEFAULT WORKSPACE AT START, AND NOT `setup.ts`'s FOUR VIEWS: the claim is about the page a first visit opens.
  localStorage.removeItem(LAYOUT_STORAGE_KEY)
  ear = hearSessionWorkers()
  await commands.watchRequests('start', LLVM_MATCH)
  await mountAt(1280, 896)
}, 30_000)

afterAll(() => ear.restore())

const asked = (): unknown[] => [...requestsOf(ear.heard, 'llvm-load'), ...requestsOf(ear.heard, 'llvm')]

describe('the llvm package', () => {
  it('fetches nothing for the default workspace', async () => {
    await resetToFirstLoad()
    await until(stateIdle, 'the first compile')
    await sleep(1000)
    expect(asked(), 'no llvm request posted').toEqual([])
    expect(await llvmRequests()).toEqual([])
  })

  /**
   * Fake timers, as `clif-fetch.test.ts` has, keep two Playwright mouse round-trips on a loaded host from reading as a
   * rest.
   */
  it('fetches nothing for a pointer passing over its toggle', async () => {
    const llvmToggle = toggle('llvm')
    const [over, past] = [pageCentreOf(llvmToggle), pageCentreOf(toggle('lambda'))]
    const heard: string[] = []
    for (const type of ['pointermove', 'pointerleave']) llvmToggle.addEventListener(type, () => heard.push(type))
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    try {
      await commands.mouse('move', over.x, over.y)
      await commands.mouse('move', past.x, past.y)
      vi.advanceTimersByTime(2 * INTENT_MS)
    } finally {
      vi.useRealTimers()
    }
    expect(heard.slice(0, 1), 'precondition: the pointer moved on the llvm toggle').toEqual(['pointermove'])
    expect(heard.at(-1), 'precondition: and left it').toBe('pointerleave')
    await sleep(400)
    expect(await llvmRequests()).toEqual([])
  })

  it('fetches nothing on opening, stepping or linking any other view', async () => {
    for (const kind of ['rxm', 'tm'] as const) {
      if (toggle(kind).getAttribute('aria-pressed') !== 'true') await userEvent.click(toggle(kind))
    }
    const rxm = (): HTMLElement => host('rxm-0') as HTMLElement
    await until(() => rxm()?.querySelector('.rxm-row:has(.rxm-pc)') !== null, 'the rxm listing')
    await userEvent.click(rxm().querySelector('.controls button[aria-label="one step forward"]') as HTMLElement)
    await userEvent.click(rxm().querySelector('.rxm-row:has(.rxm-pc)') as HTMLElement)
    await sleep(1000)
    expect(asked(), 'no llvm request posted').toEqual([])
    expect(await llvmRequests()).toEqual([])
  })
})
