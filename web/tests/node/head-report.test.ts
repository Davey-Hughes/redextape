import { describe, expect, it } from 'vitest'
import { createHeadReporter, type HeadOf } from '../../src/head-report'
import type { Leg } from '../../src/protocol'
import { defaultLegKey } from '../../src/sessions'

/** A frame scheduler the test drives by hand, as `frame-clock.ts`'s is: `run()` fires every queued callback. */
const clock = () => {
  let queued: (() => void)[] = []
  return {
    frame: (cb: () => void) => {
      queued.push(cb)
    },
    run() {
      const now = queued
      queued = []
      for (const cb of now) cb()
    },
    get pending() {
      return queued.length
    },
  }
}

/** `leg`'s head at step 0 of epoch 0, paused, shown, not held and keeping step 0, with `over` laid on it. */
const head = (leg: Leg, over: Partial<HeadOf> = {}): HeadOf => ({
  key: defaultLegKey(leg),
  leg,
  epoch: 0,
  step: 0,
  playing: false,
  shown: true,
  held: false,
  oldest: 0,
  ...over,
})

/** What a post of `h` carries: every field but `held`. */
const posted = (h: HeadOf): Omit<HeadOf, 'held'> => ({
  key: h.key,
  leg: h.leg,
  epoch: h.epoch,
  step: h.step,
  playing: h.playing,
  shown: h.shown,
  oldest: h.oldest,
})

/** A reporter over a hand clock, the heads `read` answers, and what it has posted. */
const reporter = (first: HeadOf[]) => {
  const c = clock()
  const sent: Omit<HeadOf, 'held'>[] = []
  const r = createHeadReporter({ post: (h) => sent.push(h), frame: c.frame })
  const state = { heads: first }
  const report = (): void => r.report(() => state.heads)
  const now = (): void => r.now(() => state.heads)
  return { c, sent, state, report, now }
}

describe('createHeadReporter', () => {
  it('one head per leg per frame, however many reports', () => {
    const { c, sent, state, report } = reporter([head('lambda'), head('tm')])
    report()
    state.heads = [head('lambda', { step: 1 }), head('tm')]
    report()
    report()
    expect(c.pending, 'one frame asked for three reports').toBe(1)
    expect(sent).toEqual([])
    c.run()
    // Every leg the first time, as `read` answers at the frame.
    expect(sent).toStrictEqual([posted(head('lambda', { step: 1 })), posted(head('tm'))])
  })

  it('none without a change', () => {
    const { c, sent, report } = reporter([head('lambda', { step: 4, playing: true }), head('rxm', { shown: false })])
    report()
    c.run()
    const mark = sent.length
    report()
    report()
    expect(c.pending, 'precondition: the reports asked for a frame').toBe(1)
    c.run()
    expect(sent.slice(mark)).toEqual([])
  })

  it('one on a change of `shown` alone', () => {
    const { c, sent, state, report } = reporter([head('lambda', { step: 9, playing: true }), head('tm')])
    report()
    c.run()
    const mark = sent.length
    state.heads = [head('lambda', { step: 9, playing: true, shown: false }), head('tm')]
    report()
    c.run()
    expect(sent.slice(mark)).toStrictEqual([posted(head('lambda', { step: 9, playing: true, shown: false }))])
  })

  it('one on a change of `playing` alone', () => {
    const { c, sent, state, report } = reporter([head('tm', { step: 9 }), head('lambda')])
    report()
    c.run()
    const mark = sent.length
    state.heads = [head('tm', { step: 9, playing: true }), head('lambda')]
    report()
    c.run()
    expect(sent.slice(mark)).toStrictEqual([posted(head('tm', { step: 9, playing: true }))])
  })

  it('a new epoch at the same step posts', () => {
    const { c, sent, state, report } = reporter([head('rxm')])
    report()
    c.run()
    const mark = sent.length
    state.heads = [head('rxm', { epoch: 1 })]
    report()
    c.run()
    expect(sent.slice(mark)).toStrictEqual([posted(head('rxm', { epoch: 1 }))])
  })

  /**
   * A HELD LEG HAS A HEAD UNDER THE EPOCH OF A RECORDING THAT HAS NOT COME (`ClifHold`), so it is at a state no post
   * has said; once the hold ends that state is a change from the last post, which the frame after it posts.
   */
  it('a held leg posts none, and posts on its first frame after the hold', () => {
    const { c, sent, state, report } = reporter([head('clif', { step: 3 }), head('tm')])
    report()
    c.run()
    const mark = sent.length
    state.heads = [head('clif', { step: 3, epoch: 1, held: true }), head('tm', { step: 1 })]
    report()
    c.run()
    expect(sent.slice(mark), 'the frame posts the other leg alone').toStrictEqual([posted(head('tm', { step: 1 }))])
    const after = sent.length
    state.heads = [head('clif', { step: 3, epoch: 1 }), head('tm', { step: 1 })]
    report()
    c.run()
    expect(sent.slice(after)).toStrictEqual([posted(head('clif', { step: 3, epoch: 1 }))])
  })

  it('a post carries the oldest step the ring keeps', () => {
    const { c, sent, report } = reporter([head('lambda', { step: 5, oldest: 3 })])
    report()
    c.run()
    expect(sent).toStrictEqual([
      { key: 'lambda', leg: 'lambda', epoch: 0, step: 5, playing: false, shown: true, oldest: 3 },
    ])
  })

  /** A LAGGING `oldest` KEEPS MORE, NEVER LESS (spec §5.5), so it waits for the next post a head's own change makes. */
  it('none on a change of `oldest` alone, and the next post carries it', () => {
    const { c, sent, state, report } = reporter([head('lambda', { step: 5 })])
    report()
    c.run()
    const mark = sent.length
    state.heads = [head('lambda', { step: 5, oldest: 2 })]
    report()
    expect(c.pending, 'precondition: the report asked for a frame').toBe(1)
    c.run()
    expect(sent.slice(mark)).toEqual([])
    state.heads = [head('lambda', { step: 6, oldest: 2 })]
    report()
    c.run()
    expect(sent.slice(mark)).toStrictEqual([posted(head('lambda', { step: 6, oldest: 2 }))])
  })

  /** A LEG THAT COMES BACK UNDER A KEY IS ANOTHER LEG, as a TM is after two changes of the encoding. */
  it('forgets a leg that has gone, and posts the next one under its key the first time it reads it', () => {
    const { sent, state, now } = reporter([head('tm'), head('lambda')])
    now()
    const mark = sent.length
    state.heads = [head('lambda')]
    now()
    expect(sent.slice(mark), 'the leg that stayed, without a change').toEqual([])
    state.heads = [head('tm'), head('lambda')]
    now()
    expect(sent.slice(mark)).toStrictEqual([posted(head('tm'))])
  })

  /** `now` IS THE REPORT A FRAMES REPLY MAKES (`replies.ts`): a background tab paints no frame to post at. */
  it('`now` posts at once by the same rule, and asks for no frame', () => {
    const { c, sent, state, now } = reporter([head('lambda', { step: 5 })])
    now()
    expect(sent).toStrictEqual([posted(head('lambda', { step: 5 }))])
    now()
    expect(sent, 'none without a change').toHaveLength(1)
    state.heads = [head('lambda', { step: 9, oldest: 4 })]
    now()
    expect(sent.slice(1)).toStrictEqual([posted(head('lambda', { step: 9, oldest: 4 }))])
    expect(c.pending).toBe(0)
  })

  it('reports_heads_independently_per_leg_key', () => {
    const c = clock()
    const sent: Omit<HeadOf, 'held'>[] = []
    const r = createHeadReporter({ post: (h) => sent.push(h), frame: c.frame })
    const tmA: HeadOf = {
      key: 'tm:0:unary:auto',
      leg: 'tm',
      epoch: 0,
      step: 1,
      playing: false,
      shown: true,
      held: false,
      oldest: 0,
    }
    const tmB: HeadOf = {
      key: 'tm:0:binary:8',
      leg: 'tm',
      epoch: 2,
      step: 5,
      playing: true,
      shown: true,
      held: false,
      oldest: 1,
    }
    let heads = [tmA, tmB]
    r.report(() => heads)
    c.run()
    expect(sent).toStrictEqual([
      { key: 'tm:0:unary:auto', leg: 'tm', epoch: 0, step: 1, playing: false, shown: true, oldest: 0 },
      { key: 'tm:0:binary:8', leg: 'tm', epoch: 2, step: 5, playing: true, shown: true, oldest: 1 },
    ])

    const mark = sent.length
    heads = [{ ...tmA, step: 2 }, tmB]
    r.report(() => heads)
    c.run()
    expect(sent.slice(mark)).toStrictEqual([
      { key: 'tm:0:unary:auto', leg: 'tm', epoch: 0, step: 2, playing: false, shown: true, oldest: 0 },
    ])

    const mark2 = sent.length
    heads = [
      { ...tmA, step: 2 },
      { ...tmB, epoch: 3 },
    ]
    r.report(() => heads)
    c.run()
    expect(sent.slice(mark2)).toStrictEqual([
      { key: 'tm:0:binary:8', leg: 'tm', epoch: 3, step: 5, playing: true, shown: true, oldest: 1 },
    ])
  })
})
