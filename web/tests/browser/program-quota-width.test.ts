import { expect, it } from 'vitest'
import { PROGRAM_STORAGE_KEY } from '../../src/program-store'
import { enterWidth, lineOf, noticeEl, SHELL, stateIdle, until } from './harness'

/**
 * **A WIDTH ALONE IS NO CHANGE OF THE PROGRAM**: it is the TM view's, stored with it, so it writes no program that
 * storage could refuse (Plan 7 part 6a spec §4.3's rule, which `program-quota.test.ts` holds for an edit). The refusal
 * is armed at module scope, before `main()` runs, so every write of the program is refused. The page opens on the
 * program `setup.ts` stores, at auto. ONE MOUNT FOR THE FILE, for the reason `app.test.ts` gives.
 */

let refused = 0
const passthroughSetItem = localStorage.setItem.bind(localStorage)
localStorage.setItem = (key: string, value: string): void => {
  if (key === PROGRAM_STORAGE_KEY) {
    refused += 1
    throw new DOMException('quota', 'QuotaExceededError')
  }
  passthroughSetItem(key, value)
}

it('writes no program with only the width changed, says nothing, and stores the width', async () => {
  document.body.innerHTML = SHELL
  await (await import('../../src/main')).ready
  await until(() => stateIdle() && refused > 0, 'the first compile’s refused write')
  expect(noticeEl().hidden).toBe(true)
  const before = refused
  await enterWidth('16')
  expect(refused).toBe(before)
  expect(noticeEl().hidden).toBe(true)
  expect(lineOf()).toBe('--encoding unary --field-width 16')
})
