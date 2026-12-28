import { History } from '../../src/history'
import type { LegState } from '../../src/sessions'

/**
 * A leg with an empty history of budget `budgetBytes`, nothing recorded, no run length, not playing, shown nor running,
 * whose status says `available`. It is kept out of `session-fixtures.ts` because it needs `History` at run time.
 */
export function legState<T>(available: boolean, budgetBytes: number): LegState<T> {
  return {
    hist: new History<T>(budgetBytes),
    budget: budgetBytes,
    status: { available, reason: '' },
    done: null,
    playing: false,
    shown: false,
    epoch: 0,
    gen: 0,
    running: false,
    pressedAhead: new Map(),
    total: null,
    totalCapped: false,
  }
}
