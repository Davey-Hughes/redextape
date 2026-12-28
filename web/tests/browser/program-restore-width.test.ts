import { describe, expect, it } from 'vitest'
import { PROGRAM_STORAGE_KEY } from '../../src/program-store'
import { programBeforeFlags } from '../program-before-flags'
import { enterWidth, lineOf, SHELL, segments, stateIdle, until, widthShown } from './harness'

/**
 * **A WIDTH STORED WITH ITS PROGRAM, BEFORE VIEWS HAD FLAGS, COMES BACK, AND IS STORED WITH ITS VIEW FROM THEN ON**
 * (the TM width design, decision 6), with no width flag for auto. The program is stored at module scope, before
 * `main()` runs, as a previous page load would have stored it, over the one `setup.ts` stores for every file. `2 + 3`
 * under binary fits a 4-cell field, so auto runs it at 4, and only the stored width puts it at 8. ONE MOUNT FOR THE
 * FILE, for the reason `app.test.ts` gives.
 */

const STORED = { text: 'let x = 2; x + 3', encoding: 'binary', width: 8 }
localStorage.setItem(PROGRAM_STORAGE_KEY, programBeforeFlags(STORED))

/** The TM leg's segment of the results strip. */
const tmSegment = () => segments()[2] ?? ''
/** What storage holds for the program, as its JSON: the payload itself, not `parseProgram`'s reading of it. */
const storedPayload = (): Record<string, unknown> => JSON.parse(localStorage.getItem(PROGRAM_STORAGE_KEY) ?? 'null')

describe('a program stored at a width', () => {
  it('opens at that width: the TM view’s box shows it, and the TM runs at it', async () => {
    document.body.innerHTML = SHELL
    await (await import('../../src/main')).ready
    await until(() => stateIdle() && segments().length > 0, 'the first compile')
    expect(widthShown()).toBe('8')
    expect(tmSegment()).toMatch(/^TM 5 · [\d,]+ transitions · width 8 \(pinned\)$/)
  })

  it('has no width stored with its view once auto is chosen, and runs at the width auto fits', async () => {
    expect(lineOf(), 'precondition: the width, stored with its view').toBe('--encoding binary --field-width 8')
    expect(Object.keys(storedPayload())).toEqual(['version', 'text', 'encoding', 'flags'])
    await enterWidth('auto')
    await until(() => stateIdle() && !tmSegment().endsWith('(pinned)'), 'the run at auto')
    expect(lineOf()).toBe('--encoding binary')
    expect(tmSegment()).toMatch(/^TM 5 · [\d,]+ transitions · width 4$/)
  })
})
