import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest'
import { commands } from 'vitest/browser'
import { INTENT_MS } from '../../src/clif-intent'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { CLIF_MATCH, clifRequests, hearSessionWorkers, requestsOf, sleep } from './clif-fixture'
import { mountAt, pageCentreOf, resetToFirstLoad, stateIdle, toggle, until } from './harness'

/**
 * **NOTHING OF `pkg-clif` IS FETCHED WITHOUT INTENT** (CLIF view design §8, *No fetch without intent*), heard as
 * Playwright hears the page's and its workers' requests (`vite.config.ts`'s `watchRequests`), from before `main()`
 * makes the session worker.
 *
 * **THE CASES THAT FETCH HAVE FILES OF THEIR OWN** (`clif-fetch-rest`, `clif-fetch-focus`, `clif-fetch-stored`):
 * `main()` runs once a page, and a package the worker holds is not asked for again, so a fetch in this file would leave
 * a later case nothing to hear. These two fetch nothing, so their order cannot matter.
 */

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  // THE DEFAULT WORKSPACE AT START, AND NOT `setup.ts`'s FOUR VIEWS: the claim is about the page a first visit opens.
  localStorage.removeItem(LAYOUT_STORAGE_KEY)
  ear = hearSessionWorkers()
  await commands.watchRequests('start', CLIF_MATCH)
  await mountAt(1280, 896)
}, 30_000)

afterAll(() => ear.restore())

describe('the CLIF package', () => {
  it('fetches nothing for the default workspace', async () => {
    await resetToFirstLoad()
    await until(stateIdle, 'the first compile')
    await sleep(1000)
    // **A LOAD THE PAGE ASKED FOR IS AN INTENT IT HEARD**, which this case makes none of: it is the case's
    // precondition, not its claim, so an intent from outside the case fails here by that name, and not as a fetch
    // without intent.
    expect(requestsOf(ear.heard, 'clif-load'), 'precondition: the page asked for no clif load').toEqual([])
    expect(await clifRequests()).toEqual([])
  })

  /**
   * Fake timers keep two Playwright mouse round-trips from looking like a rest on a loaded host, so a pass stays a pass
   * regardless of IPC latency.
   */
  it('fetches nothing for a pointer passing over it', async () => {
    expect(await clifRequests(), 'precondition: nothing fetched before the pointer came').toEqual([])
    const clifToggle = toggle('clif')
    const [over, past] = [pageCentreOf(clifToggle), pageCentreOf(toggle('lambda'))]
    const heard: string[] = []
    for (const type of ['pointermove', 'pointerleave']) clifToggle.addEventListener(type, () => heard.push(type))
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    try {
      await commands.mouse('move', over.x, over.y)
      await commands.mouse('move', past.x, past.y)
      vi.advanceTimersByTime(2 * INTENT_MS)
    } finally {
      vi.useRealTimers()
    }
    expect(heard.slice(0, 1), 'precondition: the pointer moved on the CLIF toggle').toEqual(['pointermove'])
    expect(heard.at(-1), 'precondition: and left it').toBe('pointerleave')
    await sleep(400)
    expect(await clifRequests()).toEqual([])
  })
})
