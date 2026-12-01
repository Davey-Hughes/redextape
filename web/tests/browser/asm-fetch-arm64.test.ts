import { beforeAll, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { ASM_COPY } from '../../src/asm-view'
import { PROGRAM_STORAGE_KEY, serializeProgram } from '../../src/program-store'
import { BLINK_MATCH, MC_ARM64_MATCH, MC_X86_MATCH, waitWatched, watchedUrls } from './asm-fixture'
import { sleep } from './clif-fixture'
import { mountAt, toggle, until } from './harness'

/**
 * Opening `asm` with a stored `arm64` target fetches `pkg-mc-arm64` alone and never warms Blink or `pkg-mc-x86-64`,
 * isolated in its own file because the worker caches loaded modules across the page lifetime.
 */

const asmPane = () => document.querySelector<HTMLElement>('#views [data-kind="asm"]')

beforeAll(async () => {
  localStorage.setItem(
    PROGRAM_STORAGE_KEY,
    serializeProgram({ text: 'let x = 40; x + 2', encoding: 'unary', asmTarget: 'arm64' }),
  )
  await commands.watchRequests('start', '')
  await mountAt(1280, 896)
}, 30_000)

it('fetches arm64 only and zero Blink when opening asm with stored arm64 target', async () => {
  const before = await watchedUrls('')
  expect(
    before.filter((u) => BLINK_MATCH.test(u) || MC_X86_MATCH.test(u) || MC_ARM64_MATCH.test(u)),
    'precondition: nothing fetched before opening asm',
  ).toEqual([])

  await userEvent.click(toggle('asm'))
  await until(() => (asmPane()?.querySelectorAll('.asm-row').length ?? 0) > 0, 'arm64 listing rows')
  await waitWatched(MC_ARM64_MATCH, 'arm64 machine code')
  await sleep(400)

  const pane = asmPane() as HTMLElement
  expect(pane.querySelector('.asm-target [data-value="arm64"]')?.getAttribute('aria-checked')).toBe('true')
  expect(pane.querySelector('.asm-notice')?.textContent).toContain(ASM_COPY.arm64Notice)

  const urls = await watchedUrls('')
  expect(urls.some((u) => MC_ARM64_MATCH.test(u))).toBe(true)
  expect(urls.filter((u) => BLINK_MATCH.test(u))).toEqual([])
  expect(urls.filter((u) => MC_X86_MATCH.test(u))).toEqual([])
})
