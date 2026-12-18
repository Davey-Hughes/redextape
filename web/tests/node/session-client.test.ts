import { describe, expect, it, vi } from 'vitest'
import type { LambdaLeg, LambdaTreeWire, RunReply, RunRequest, TmLeg } from '../../src/protocol'
import type { ClientPort } from '../../src/session-client'
import { SessionClient } from '../../src/session-client'
import type { LambdaStatus, TmStatus } from '../../src/types'
import { noRepaint, noSessionReply } from './session-fixtures'

function fakePort() {
  const sent: RunRequest[] = []
  let handler: ((e: { data: RunReply }) => void) | null = null
  const port: ClientPort = {
    postMessage: (m) => sent.push(m),
    addEventListener: (_t, h) => {
      handler = h
    },
  }
  return { port, sent, deliver: (data: RunReply) => handler?.({ data }) }
}

/** A one-node `LambdaTreeWire` — what a `lambda-tree` reply carries. */
const TREE: LambdaTreeWire = {
  step: 0,
  refused: null,
  kind: new Uint8Array([0]),
  left: new Uint32Array([0]),
  right: new Uint32Array([0]),
  name: new Uint32Array([0]),
  hint: new Uint32Array([0]),
  link: new Uint32Array([0xffff_ffff]),
  names: ['x'],
  nextRedex: null,
  contractum: null,
}

describe('SessionClient', () => {
  it('hands on a CLIF load whatever the generation, and it does not end the wait for a run', () => {
    // What Chromium's worker reported for a load whose module request was aborted, the checkout's own path cut.
    const error =
      'TypeError: Failed to fetch dynamically imported module: ' +
      'http://localhost:63315/@fs/…/pkg-clif/redextape_clif_wasm.js'
    const { port, deliver } = fakePort()
    const heard: RunReply[] = []
    const c = new SessionClient(port, (r) => heard.push(r), noRepaint)
    deliver({ kind: 'clif-load', state: 'ready' })
    c.supersede()
    deliver({ kind: 'clif-load', state: 'failed', error })
    expect(heard).toEqual([
      { kind: 'clif-load', state: 'ready' },
      { kind: 'clif-load', state: 'failed', error },
    ])
    expect(c.awaitingRun).toBe(true)
  })

  it('hands on an asm-load whatever the generation, without clearing awaitingRun', () => {
    const { port, deliver } = fakePort()
    const heard: RunReply[] = []
    const c = new SessionClient(port, (r) => heard.push(r), noRepaint)
    deliver({ kind: 'asm-load', target: 'x86-64', state: 'ready' })
    c.supersede()
    deliver({ kind: 'asm-load', target: 'arm64', state: 'failed', error: 'missing' })
    expect(heard).toEqual([
      { kind: 'asm-load', target: 'x86-64', state: 'ready' },
      { kind: 'asm-load', target: 'arm64', state: 'failed', error: 'missing' },
    ])
    expect(c.awaitingRun).toBe(true)
  })

  it('posts asmLoad unconditionally and gates asm() on a live generation', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    const cfg = { emitter: 'clif', target: 'arm64', listing: 'optimized' } as const
    c.asmLoad('arm64')
    c.asm(cfg, 1)
    expect(sent).toEqual([{ kind: 'asm-load', target: 'arm64' }])

    const gen = c.supersede()
    c.asm(cfg, 2)
    c.asm(null, 3)
    expect(sent).toEqual([
      { kind: 'asm-load', target: 'arm64' },
      { kind: 'asm', gen, epoch: 2, config: cfg },
      { kind: 'asm', gen, epoch: 3, config: null },
    ])
  })

  it('a tree reply does not end the wait for a run', () => {
    const { port, deliver } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    const gen = c.supersede()
    deliver({ kind: 'lambda-tree', gen, tree: TREE })
    expect(c.awaitingRun).toBe(true)
    deliver(noSessionReply(gen))
    expect(c.awaitingRun).toBe(false)
  })

  it('asks for a tree at the live generation, and not before the first build', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.tree(3, 100)
    expect(sent).toEqual([])
    const gen = c.supersede()
    c.tree(3, 100)
    expect(sent).toEqual([{ kind: 'lambda-tree', gen, step: 3, budget: 100 }])
    expect(c.gen).toBe(gen)
  })

  it('asks for a rewind at the live generation, with the epoch it is given, and not before the first build', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.rewind('tm', 1)
    expect(sent).toEqual([])
    const gen = c.supersede()
    c.rewind('tm', 1)
    c.rewind('lambda', 2)
    expect(sent).toEqual([
      { kind: 'rewind', gen, leg: 'tm', epoch: 1 },
      { kind: 'rewind', gen, leg: 'lambda', epoch: 2 },
    ])
  })

  it('asks for a run at the live generation, with the leg, epoch and step it is given, and not before the first build', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.run('tm', 0, null)
    expect(sent).toEqual([])
    c.supersede()
    const gen = c.supersede()
    c.run('tm', 1, null)
    c.run('rxm', 0, 40)
    expect(sent).toStrictEqual([
      { kind: 'run', gen, leg: 'tm', epoch: 1, to: null },
      { kind: 'run', gen, leg: 'rxm', epoch: 0, to: 40 },
    ])
  })

  it('asks for a stop at the live generation, with the leg and epoch it is given, and not before the first build', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.stop('tm', 0)
    expect(sent).toEqual([])
    c.supersede()
    const gen = c.supersede()
    c.stop('tm', 1)
    c.stop('clif', 2)
    expect(sent).toStrictEqual([
      { kind: 'stop', gen, leg: 'tm', epoch: 1 },
      { kind: 'stop', gen, leg: 'clif', epoch: 2 },
    ])
  })

  /**
   * **NOTHING WHILE IT AWAITS A RUN**: the legs hold the frames of the generation before until the new one answers, so
   * a head read off them would name a step of a recording the worker no longer keeps under the generation it carries.
   */
  it('posts a head under the live generation, and none before the first build or while it awaits a run', () => {
    const { port, sent, deliver } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    const at = { leg: 'tm', epoch: 1, step: 7, playing: true, shown: false, oldest: 4 } as const
    const heads = () => sent.filter((m) => m.kind === 'head')
    c.head(at)
    expect(sent).toEqual([])
    const gen = c.supersede()
    c.request(gen, 'a', 'unary')
    c.head(at)
    expect(heads(), 'awaiting the run').toEqual([])
    deliver(noSessionReply(gen))
    c.head(at)
    expect(heads()).toStrictEqual([
      { kind: 'head', gen, leg: 'tm', epoch: 1, step: 7, playing: true, shown: false, oldest: 4 },
    ])
  })

  it('stamps each request with a fresh generation', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.request(c.supersede(), 'a', 'unary')
    c.request(c.supersede(), 'b', 'unary')
    expect(sent.map((m) => ('gen' in m ? m.gen : null))).toEqual([1, 2])
    expect(sent[1]).toEqual({ kind: 'compile', gen: 2, src: 'b', encoding: 'unary', clif: null, asm: null })
  })

  /**
   * **AN AUTO REQUEST HAS NO `width` KEY AT ALL**, so it is the same message whether or not its sender knows about
   * widths: `toStrictEqual`, since `toEqual` passes an explicit `width: undefined`. The worker reads an absent width as auto.
   */
  it('posts a pinned width, and no width key for auto', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.request(c.supersede(), 'a', 'binary', 8)
    c.request(c.supersede(), 'b', 'binary', null)
    c.request(c.supersede(), 'c', 'binary')
    expect(sent).toStrictEqual([
      { kind: 'compile', gen: 1, src: 'a', encoding: 'binary', width: 8, clif: null, asm: null },
      { kind: 'compile', gen: 2, src: 'b', encoding: 'binary', clif: null, asm: null },
      { kind: 'compile', gen: 3, src: 'c', encoding: 'binary', clif: null, asm: null },
    ])
  })

  /** For the width's reason: the worker reads an absent language as redextape. */
  it('posts the language of a program not in redextape, and no language key for one that is', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.request(c.supersede(), 'a', 'binary', null, null, null, 'redextape_c')
    c.request(c.supersede(), 'b', 'binary', null, null, null, 'redextape')
    expect(sent).toStrictEqual([
      { kind: 'compile', gen: 1, src: 'a', encoding: 'binary', language: 'redextape_c', clif: null, asm: null },
      { kind: 'compile', gen: 2, src: 'b', encoding: 'binary', clif: null, asm: null },
    ])
  })

  /** For the width's reason: the worker reads an absent mode as curried. */
  it('posts all at once, and no currying key for curried', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.request(c.supersede(), 'a', 'binary', null, null, null, 'redextape_ml', 'all-at-once')
    c.request(c.supersede(), 'b', 'binary', null, null, null, 'redextape_ml', 'curried')
    c.request(c.supersede(), 'c', 'binary', null, null, null, 'redextape_ml')
    const ml = { kind: 'compile', encoding: 'binary', language: 'redextape_ml', clif: null, asm: null }
    expect(sent).toStrictEqual([
      { ...ml, gen: 1, src: 'a', currying: 'all-at-once' },
      { ...ml, gen: 2, src: 'b' },
      { ...ml, gen: 3, src: 'c' },
    ])
  })

  it('delivers a reply whose generation is current', () => {
    const { port, deliver } = fakePort()
    const onReply = vi.fn()
    const c = new SessionClient(port, onReply, noRepaint)
    c.request(c.supersede(), 'a', 'unary')
    deliver(noSessionReply(1))
    expect(onReply).toHaveBeenCalledTimes(1)
  })

  it('drops a reply from a superseded generation', () => {
    const { port, deliver } = fakePort()
    const onReply = vi.fn()
    const c = new SessionClient(port, onReply, noRepaint)
    c.request(c.supersede(), 'a', 'unary')
    c.request(c.supersede(), 'b', 'unary')
    deliver(noSessionReply(1))
    expect(onReply).not.toHaveBeenCalled()
    deliver(noSessionReply(2))
    expect(onReply).toHaveBeenCalledTimes(1)
  })

  // The worker abandons superseded work at a chunk boundary; a reply already in flight when the next
  // request is posted slips past that check. This is the second guard, and it is why there are two.
  it('drops an out-of-order reply that arrives after a newer one', () => {
    const { port, deliver } = fakePort()
    const onReply = vi.fn()
    const c = new SessionClient(port, onReply, noRepaint)
    c.request(c.supersede(), 'a', 'unary')
    c.request(c.supersede(), 'b', 'unary')
    deliver(noSessionReply(2))
    deliver(noSessionReply(1))
    expect(onReply).toHaveBeenCalledTimes(1)
    expect(onReply.mock.calls[0]?.[0]).toEqual(noSessionReply(2))
  })

  it('ignores a reply that arrives before any request', () => {
    const { port, deliver } = fakePort()
    const onReply = vi.fn()
    new SessionClient(port, onReply, noRepaint)
    deliver(noSessionReply(0))
    expect(onReply).not.toHaveBeenCalled()
  })

  it('is not awaiting a run before anything is dispatched', () => {
    const { port } = fakePort()
    expect(new SessionClient(port, () => {}, noRepaint).awaitingRun).toBe(false)
  })

  it('awaits a run from the instant a generation is claimed, before anything is posted', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.supersede()
    expect(c.awaitingRun).toBe(true)
    expect(sent).toEqual([])
  })

  it('stops awaiting when a reply for the current generation lands', () => {
    const { port, deliver } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.request(c.supersede(), 'a', 'unary')
    deliver(noSessionReply(1))
    expect(c.awaitingRun).toBe(false)
  })

  // THE DEBOUNCE WINDOW ITSELF: generation 2 is claimed and not yet posted while generation 1's run
  // is still answering. Its replies must not clear the flag, or the control comes back for the run
  // that is about to be discarded.
  it('keeps awaiting when a reply for a superseded generation lands', () => {
    const { port, deliver } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.request(c.supersede(), 'a', 'unary')
    c.supersede()
    deliver(noSessionReply(1))
    expect(c.awaitingRun).toBe(true)
  })

  // `replies.ts` drives `draw()` off `onReply`, so a repaint that ran while the flag was still set
  // would paint the withdrawal one frame after the window it describes had already closed.
  it('clears the flag before onReply runs', () => {
    const { port, deliver } = fakePort()
    const seen: boolean[] = []
    const c = new SessionClient(port, () => seen.push(c.awaitingRun), noRepaint)
    c.request(c.supersede(), 'a', 'unary')
    deliver(noSessionReply(1))
    expect(seen).toEqual([false])
  })

  it('notifies on every supersede, with the flag already set', () => {
    const { port } = fakePort()
    const seen: boolean[] = []
    const c = new SessionClient(
      port,
      () => {},
      () => seen.push(c.awaitingRun),
    )
    c.supersede()
    c.supersede()
    expect(seen).toEqual([true, true])
  })
})

describe('SessionClient streaming', () => {
  const LAMBDA_OK: LambdaStatus = { available: true, reason: '', node: null, run: 'Ended' }
  const TM_OK: TmStatus = { available: true, reason: '', width: 4, run: 'Ended', total_steps: 1 }
  const LEG_OK: LambdaLeg = { status: LAMBDA_OK, state: null, value: null, declinedSpan: null }
  const TM_LEG_OK: TmLeg = { status: TM_OK, value: null }

  it('delivers every reply for the current generation, not just the first', () => {
    const seen: string[] = []
    const { port, deliver } = fakePort()
    const client = new SessionClient(port, (r) => seen.push(r.kind), noRepaint)
    client.request(client.supersede(), 'x', 'unary')
    deliver({
      kind: 'compiled',
      gen: 1,
      statuses: {
        lambda: LAMBDA_OK,
        rxm: { available: false, reason: 'no rxm leg', run: null, cap: null, total_steps: null },
        tm: TM_OK,
        clif: { available: false, reason: '', run: null, cap: null, total_steps: null },
        asm: { available: false, reason: '', run: null, cap: null, total_steps: null },
      },
      programs: { rxm: null, tm: null, clif: null, asm: null },
      capped: { tm: false, rxm: false },
      declinedSpan: null,
      linkIndex: null,
      first: { lambda: null, rxm: null, tm: null, clif: null, asm: null },
      lambdaTree: null,
    })
    deliver({ kind: 'frames', leg: 'lambda', gen: 1, epoch: 0, frames: [], done: null })
    deliver({ kind: 'frames', leg: 'lambda', gen: 1, epoch: 0, frames: [], done: 'ended' })
    deliver({
      kind: 'result',
      gen: 1,
      legs: {
        lambda: LEG_OK,
        rxm: {
          status: { available: false, reason: 'no rxm leg', run: null, cap: null, total_steps: null },
          value: null,
        },
        tm: TM_LEG_OK,
        clif: { status: { available: false, reason: '', run: null, cap: null, total_steps: null }, value: null },
        asm: { status: { available: false, reason: '', run: null, cap: null, total_steps: null }, value: null },
      },
      pinned: false,
      curried: false,
    })
    expect(seen).toEqual(['compiled', 'frames', 'frames', 'result'])
  })

  it('drops every reply from a superseded generation', () => {
    const seen: string[] = []
    const { port, deliver } = fakePort()
    const client = new SessionClient(port, (r) => seen.push(r.kind), noRepaint)
    client.request(client.supersede(), 'x', 'unary')
    client.request(client.supersede(), 'y', 'unary')
    deliver({ kind: 'frames', leg: 'lambda', gen: 1, epoch: 0, frames: [], done: null })
    deliver({ kind: 'frames', leg: 'lambda', gen: 2, epoch: 0, frames: [], done: null })
    expect(seen).toEqual(['frames'])
  })

  it('extend addresses the current generation without advancing it', () => {
    const { port, sent } = fakePort()
    const client = new SessionClient(port, () => {}, noRepaint)
    client.request(client.supersede(), 'x', 'unary')
    client.extend('lambda', 0)
    expect(sent.at(-1)).toEqual({ kind: 'extend', gen: 1, leg: 'lambda', epoch: 0 })
    client.extend('tm', 3)
    expect(sent.at(-1)).toEqual({ kind: 'extend', gen: 1, leg: 'tm', epoch: 3 })
  })

  it('ignores extend before any request', () => {
    const { port, sent } = fakePort()
    const client = new SessionClient(port, () => {}, noRepaint)
    client.extend('lambda', 0)
    expect(sent).toEqual([])
  })
})

// `port()` returns a `ClientPort` with `sent`/`deliver` at the top level rather than alongside it
// (contrast `fakePort()` above) because these tests read `p.sent`/`p.deliver` off the same value
// they pass to the constructor — there is no separate `port` to thread through.
function port(): ClientPort & { sent: RunRequest[]; deliver: (r: RunReply) => void } {
  const sent: RunRequest[] = []
  let handler: ((e: { data: RunReply }) => void) | null = null
  return {
    sent,
    postMessage: (m: RunRequest) => sent.push(m),
    addEventListener: (_t: 'message', h: (e: { data: RunReply }) => void) => {
      handler = h
    },
    deliver: (r: RunReply) => handler?.({ data: r }),
  }
}

const compiled = (gen: number): RunReply => ({
  kind: 'compiled',
  gen,
  statuses: {
    lambda: { available: true, reason: '', node: null, run: 'Running' },
    rxm: { available: false, reason: 'no rxm leg', run: null, cap: null, total_steps: null },
    tm: { available: true, reason: '', width: null, run: 'Running', total_steps: null },
    clif: { available: false, reason: '', run: null, cap: null, total_steps: null },
    asm: { available: false, reason: '', run: null, cap: null, total_steps: null },
  },
  programs: { rxm: null, tm: null, clif: null, asm: null },
  capped: { tm: false, rxm: false },
  declinedSpan: null,
  linkIndex: null,
  first: { lambda: null, rxm: null, tm: null, clif: null, asm: null },
  lambdaTree: null,
})

describe('SessionClient generation', () => {
  it('drops the previous generation as soon as supersede is called, before request posts', () => {
    const p = port()
    const seen: number[] = []
    const c = new SessionClient(
      p,
      (r) => {
        if ('gen' in r) seen.push(r.gen)
      },
      noRepaint,
    )

    const g1 = c.supersede()
    c.request(g1, 'a', 'binary')
    p.deliver(compiled(g1))
    expect(seen).toEqual([g1])

    // A new dispatch. The OLD generation's reply is stale even though `request` has not run yet:
    // advancing the generation at `request` would leave the debounce window during which it was
    // still current.
    c.supersede()
    p.deliver(compiled(g1))
    expect(seen).toEqual([g1])
  })

  it('a request whose generation was superseded during the debounce never posts', () => {
    const p = port()
    const c = new SessionClient(p, () => {}, noRepaint)

    const g1 = c.supersede()
    const g2 = c.supersede()
    c.request(g1, 'stale', 'binary')
    expect(p.sent).toEqual([])

    c.request(g2, 'fresh', 'binary')
    expect(p.sent).toEqual([{ kind: 'compile', gen: g2, src: 'fresh', encoding: 'binary', clif: null, asm: null }])
  })

  it('remembers the encoding posted for a generation', () => {
    const p = port()
    const c = new SessionClient(p, () => {}, noRepaint)
    c.supersede()
    const gen = c.supersede()
    c.request(gen, 'a', 'binary')
    expect(c.encodingOf(gen)).toBe('binary')
    expect(c.encodingOf(gen - 1), 'a generation claimed and never posted').toBeNull()
    const next = c.supersede()
    c.request(gen, 'b', 'unary')
    expect(p.sent, 'precondition: the request for the old generation is refused').toHaveLength(1)
    expect(c.encodingOf(gen), 'after the refused request').toBe('binary')
    expect(c.encodingOf(next), 'the new generation, before its request').toBeNull()
  })

  it('extend addresses the current generation and does not advance it', () => {
    const p = port()
    const c = new SessionClient(p, () => {}, noRepaint)
    const g = c.supersede()
    c.request(g, 'a', 'binary')
    c.extend('lambda', 2)
    expect(p.sent[1]).toEqual({ kind: 'extend', gen: g, leg: 'lambda', epoch: 2 })
  })
})
