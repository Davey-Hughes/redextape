import { beforeAll, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import { LAYOUT_STORAGE_KEY, type LayoutNode } from '../../src/layout'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import { BLINK_MATCH, MC_ARM64_MATCH, MC_X86_MATCH, waitWatched, watchedUrls } from './asm-fixture'
import { sleep } from './clif-fixture'
import { host, mountAt, mounted, until } from './harness'

/**
 * A stored workspace containing an `asm` leaf (default `x86-64`) fetches `pkg-mc-x86-64` and Blink at startup
 * and renders the stepped `asm` view, isolated in its own file because the worker caches loaded modules.
 */

const SOURCE_AND_ASM: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.5, 0.5],
  children: [
    { kind: 'leaf', id: 'source', pane: 'source' },
    { kind: 'leaf', id: 'asm-0', pane: 'asm' },
  ],
}

const asmPane = () => host('asm-0') as HTMLElement

beforeAll(async () => {
  localStorage.setItem(
    LAYOUT_STORAGE_KEY,
    serializeWorkspace({ ...defaultWorkspace('wide'), tree: SOURCE_AND_ASM, focused: 'source' }),
  )
  await commands.watchRequests('start', '')
  await mountAt(1280, 896)
}, 30_000)

it('fetches x86-64 and Blink at start for a stored workspace showing asm and renders steps', async () => {
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'asm-0'])
  await waitWatched(MC_X86_MATCH, 'x86-64 machine code')
  await waitWatched(BLINK_MATCH, 'Blink')
  await until(() => asmPane().querySelector('.asm-row.is-next') !== null, 'asm view at step 0')
  await until(
    () => (asmPane().querySelector('.rxm-registers .rxm-register') ?? null) !== null,
    'asm registers populated',
  )
  await sleep(400)

  expect(asmPane().querySelector('.step')?.textContent ?? '').toMatch(/^step 0 of \d+/)
  const urls = await watchedUrls('')
  expect(urls.some((u) => MC_X86_MATCH.test(u))).toBe(true)
  expect(urls.some((u) => BLINK_MATCH.test(u))).toBe(true)
  expect(urls.filter((u) => MC_ARM64_MATCH.test(u))).toEqual([])
})
