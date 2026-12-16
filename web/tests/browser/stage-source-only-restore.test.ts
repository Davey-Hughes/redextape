import { beforeAll, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { PRESETS, serializeWorkspace } from '../../src/workspace'
import { fourViewWorkspace, leafOf, SHELL, stateIdle, tabLeaves, until } from './harness'

beforeAll(async () => {
  await page.viewport(390, 844)
  localStorage.setItem(
    LAYOUT_STORAGE_KEY,
    serializeWorkspace({
      ...fourViewWorkspace(),
      switches: PRESETS.stage,
      tree: leafOf('source', 'source'),
      focused: 'source',
    }),
  )
  document.body.innerHTML = SHELL
  await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
})

it('restores a saved source-only Stage as exactly one source tab on a phone', () => {
  expect(tabLeaves()).toEqual(['source'])
})
