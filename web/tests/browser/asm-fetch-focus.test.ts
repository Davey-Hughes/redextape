import { beforeAll, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { BLINK_MATCH, MC_ARM64_MATCH, MC_X86_MATCH, waitWatched, watchedUrls } from './asm-fixture'
import { sleep } from './clif-fixture'
import { mountAt, toggle } from './harness'

/**
 * Keyboard focus reaching the `asm` toggle preloads x86-64 machine code and Blink at once, isolated in its own
 * file because the worker caches loaded modules across the page lifetime.
 */

const MOST_TABS = 8

beforeAll(async () => {
  await commands.watchRequests('start', '')
  await mountAt(1280, 896)
}, 30_000)

it('fetches x86-64 and Blink when the asm toggle takes focus', async () => {
  const before = await watchedUrls('')
  expect(
    before.filter((u) => BLINK_MATCH.test(u) || MC_X86_MATCH.test(u) || MC_ARM64_MATCH.test(u)),
    'precondition: nothing fetched before focus came',
  ).toEqual([])
  toggle('clif').focus()
  for (let tabs = 0; tabs < MOST_TABS && document.activeElement !== toggle('asm'); tabs += 1) await userEvent.tab()
  expect(document.activeElement, 'precondition: Tab reached the asm toggle').toBe(toggle('asm'))
  await waitWatched(MC_X86_MATCH, 'x86-64 machine code')
  await waitWatched(BLINK_MATCH, 'Blink')
  await sleep(400)
  const urls = await watchedUrls('')
  expect(urls.some((u) => MC_X86_MATCH.test(u))).toBe(true)
  expect(urls.some((u) => BLINK_MATCH.test(u))).toBe(true)
  expect(urls.filter((u) => MC_ARM64_MATCH.test(u))).toEqual([])
})
