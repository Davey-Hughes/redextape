import { beforeAll, describe, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { PRESETS, serializeWorkspace } from '../../src/workspace'
import { fourViewWorkspace, leafOf, SHELL, stateIdle, tabLeaves, until } from './harness'
import { HIDDEN_NONE, readHidden } from './hidden-views-fixture'

/**
 * **A STAGE OF ONE TAB, ON A PHONE, WITH NOTHING KEPT OFF THE SCREEN**: both groups say they are empty, in words, and
 * not by being left out. Seeded before `main.ts` is imported, because `main()` reads storage once
 * (`workspace-restore.test.ts`).
 */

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

describe('hidden ▾ in a Stage of one tab', () => {
  it('says both groups are empty', async () => {
    expect(tabLeaves(), 'precondition: one Stage tab').toEqual(['source'])
    expect(await readHidden()).toEqual(HIDDEN_NONE)
  })
})
