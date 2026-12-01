import { beforeAll, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { BLINK_MATCH, MC_ARM64_MATCH, MC_X86_MATCH, waitWatched, watchedUrls } from './asm-fixture'
import { sleep } from './clif-fixture'
import { mountAt, mounted, toggle } from './harness'

/**
 * Resting the pointer on the `asm` toggle (>= INTENT_MS) preloads x86-64 machine code and Blink together,
 * isolated in its own file because the worker caches loaded modules across the page lifetime.
 */

beforeAll(async () => {
  await commands.watchRequests('start', '')
  await mountAt(1280, 896)
}, 30_000)

it('fetches x86-64 and Blink once the pointer rests on the asm toggle', async () => {
  expect(mounted().sort(), 'precondition: the four views').toEqual(['lambda-0', 'rxm-0', 'source', 'tm-0'])
  const before = await watchedUrls('')
  expect(
    before.filter((u) => BLINK_MATCH.test(u) || MC_X86_MATCH.test(u) || MC_ARM64_MATCH.test(u)),
    'precondition: nothing fetched before the pointer came',
  ).toEqual([])
  await userEvent.hover(toggle('asm'))
  await waitWatched(MC_X86_MATCH, 'x86-64 machine code')
  await waitWatched(BLINK_MATCH, 'Blink')
  await sleep(400)
  const urls = await watchedUrls('')
  expect(urls.some((u) => MC_X86_MATCH.test(u))).toBe(true)
  expect(urls.some((u) => BLINK_MATCH.test(u))).toBe(true)
  expect(urls.filter((u) => MC_ARM64_MATCH.test(u))).toEqual([])
})
