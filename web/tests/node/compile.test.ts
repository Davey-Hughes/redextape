import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createCompile, DEBOUNCE_MS } from '../../src/compile'
import { DEFAULT_RXM_KEY, type LegKey } from '../../src/flag-keys'
import type { LegWant } from '../../src/protocol'
import { SessionClient } from '../../src/session-client'
import { fakePort, noRepaint } from './session-fixtures'

/** `schedule`'s post and what it tells the leg syncs, over a port with no worker behind it. */
describe('a scheduled compile', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  /** **THE KEY IS THE PAGE'S, NOT READ BACK OFF THE FLAGS LINE**: the line below names a level its key does not. */
  it('posts the legs wanted as it posts, and tells the syncs the key each was wanted under', () => {
    const port = fakePort()
    const optimized: LegWant = { view: 'clif', flags: '-O2 --cranelift-opt speed' }
    let wants: ReadonlyMap<LegKey, LegWant> = new Map()
    const heard: unknown[] = []
    const { schedule } = createCompile({
      client: new SessionClient(port, () => undefined, noRepaint),
      results: { dataset: {} } as HTMLElement,
      language: () => 'redextape',
      currying: () => 'curried',
      legs: () => wants,
      syncs: [{ scheduled: () => heard.push('scheduled'), ran: (legs) => heard.push([...legs]) }],
      persist: (text) => heard.push(text),
    })

    schedule('1')
    expect(heard).toEqual(['scheduled'])
    const wanted: [LegKey, LegWant][] = [
      [DEFAULT_RXM_KEY, { view: 'rxm', flags: '' }],
      ['clif:7ff:speed', optimized],
    ]
    wants = new Map(wanted)
    vi.advanceTimersByTime(DEBOUNCE_MS)
    expect(port.sent).toEqual([{ kind: 'compile', gen: 1, src: '1', legs: wanted.map(([, want]) => want) }])
    expect(heard).toEqual(['scheduled', wanted, '1'])
  })
})
