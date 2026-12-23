import { expect, it } from 'vitest'
import { defaultTmKey, LAMBDA_KEY } from '../../src/flag-keys'
import type { LambdaLeg } from '../../src/protocol'
import { LONG_SRC } from './harness'
import { compile, fill, watch } from './worker-watch'

/** A λ run decides the value, and the TM run posts the result read after the λ rewind. */
it('keeps a decided λ value in the next result after a λ rewind', async () => {
  const worker = new Worker(new URL('./rewind-session-worker.ts', import.meta.url), { type: 'module' })
  const w = watch({ light: true, worker })
  try {
    w.post(compile(LONG_SRC))
    await w.settle(() => w.results().length === 1, 'the run’s result')
    expect(w.fillEnd('tm')?.done).toBeNull()
    const firstFill = fill(w.replies, 'lambda', 0)
    expect(firstFill.done, 'precondition: the λ fill ends at its window').toBeNull()
    w.post({ kind: 'run', gen: 1, key: LAMBDA_KEY, epoch: 0, to: null })
    await w.settle(() => w.results().length === 2, 'the result the λ run’s end posts')
    expect(w.chunks('lambda').at(-1)?.done).toBe('ended')
    const decided = w.results().at(-1)?.legs[LAMBDA_KEY] as LambdaLeg | undefined
    expect(decided?.value).toEqual({ Value: { text: '[4, 2, 3, 5, 4, 2, 3, 5, 4, 2, 3, 5, 4, 2, 3, 5]' } })

    w.post({ kind: 'rewind', gen: 1, key: LAMBDA_KEY, epoch: 1 })
    await w.settle(() => w.fillEnd('lambda', 1) !== undefined, 'the λ leg’s rewound fill to end')
    expect(fill(w.replies, 'lambda', 1)).toEqual(firstFill)
    const tmAt = w.chunks('tm').length
    const tmLast = w.newest('tm')
    w.post({ kind: 'run', gen: 1, key: defaultTmKey('unary', null), epoch: 0, to: null })
    await w.settle(() => w.results().length === 3, 'the result the TM run’s end posts')
    expect(w.newest('tm')).toBe(250_000)
    const tmEnd = w.chunks('tm').at(-1)
    expect(tmEnd?.done).toBe('capped')
    expect(tmEnd?.at).toBeLessThan(w.replies.findLastIndex((r) => r.kind === 'result'))
    expect(w.results().at(-1)?.legs[LAMBDA_KEY]).toEqual(decided)
    // The λ rewind leaves the TM cursor where it stood.
    expect(
      w
        .chunks('tm')
        .slice(tmAt)
        .flatMap((c) => c.steps)[0],
    ).toBe(tmLast + 1)
  } finally {
    worker.terminate()
  }
}, 90_000)
