import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createCompile, DEBOUNCE_MS } from '../../src/compile'
import { HISTORY_BYTES, type LegWant } from '../../src/protocol'
import { SessionClient } from '../../src/session-client'
import { fakePort, noRepaint } from './session-fixtures'

/** `schedule`'s post, over a port with no worker behind it. */
describe('a scheduled compile', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('posts the legs wanted as it posts, with their budget, then stores the program', () => {
    const port = fakePort()
    const optimized: LegWant = { view: 'clif', flags: '-O2 --cranelift-opt speed' }
    let wants: { legs: readonly LegWant[]; budget: number } = { legs: [], budget: HISTORY_BYTES }
    const heard: unknown[] = []
    const { schedule } = createCompile({
      client: new SessionClient(port, () => undefined, noRepaint),
      results: { dataset: {} } as HTMLElement,
      language: () => 'redextape',
      currying: () => 'curried',
      legs: () => wants,
      persist: (text) => heard.push(text),
    })

    schedule('1')
    expect(heard).toEqual([])
    const legs: LegWant[] = [{ view: 'rxm', flags: '' }, optimized]
    wants = { legs, budget: HISTORY_BYTES / 2 }
    vi.advanceTimersByTime(DEBOUNCE_MS)
    expect(port.sent).toEqual([{ kind: 'compile', gen: 1, src: '1', legs, budget: HISTORY_BYTES / 2 }])
    expect(heard).toEqual(['1'])
  })
})
