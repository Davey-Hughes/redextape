import { describe, expect, it, vi } from 'vitest'
import {
  HISTORY_BYTES,
  type LambdaLeg,
  type LambdaTreeWire,
  type LegWant,
  type RunReply,
  type RunRequest,
  type TmLeg,
} from '../../src/protocol'
import type { ClientPort } from '../../src/session-client'
import { SessionClient } from '../../src/session-client'
import type { LambdaStatus, TmStatus } from '../../src/types'
import { noRepaint, noSessionReply } from './session-fixtures'

const UNARY: readonly LegWant[] = [{ view: 'tm', flags: '--encoding unary' }]
const BINARY: readonly LegWant[] = [{ view: 'tm', flags: '--encoding binary' }]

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

  it('posts asmLoad unconditionally and gates ensureLeg/dropLeg/llvmIr on a live generation', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    const want: LegWant = { view: 'asm', flags: '--cranelift-opt speed --target arm64' }
    c.asmLoad('arm64')
    c.ensureLeg(want, 1)
    c.dropLeg('rxm:7ff')
    c.llvmIr('rxm:7ff', '-O2')
    expect(sent).toEqual([{ kind: 'asm-load', target: 'arm64' }])

    const gen = c.supersede()
    c.ensureLeg(want, 2)
    c.ensureLeg({ view: 'rxm', flags: '-O2' })
    c.dropLeg('rxm:7ff')
    c.llvmIr('rxm:7ff', '-O2')
    expect(sent).toStrictEqual([
      { kind: 'asm-load', target: 'arm64' },
      { kind: 'ensure-leg', gen, want, epoch: 2 },
      { kind: 'ensure-leg', gen, want: { view: 'rxm', flags: '-O2' } },
      { kind: 'drop-leg', gen, key: 'rxm:7ff' },
      { kind: 'llvm', gen, key: 'rxm:7ff', flags: '-O2' },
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

  it('asks for a rewind at the live generation, with the key and epoch it is given, and not before the first build', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.rewind('tm:0:unary:auto', 1)
    expect(sent).toEqual([])
    const gen = c.supersede()
    c.rewind('tm:0:unary:auto', 1)
    c.rewind('lambda', 2)
    expect(sent).toEqual([
      { kind: 'rewind', gen, key: 'tm:0:unary:auto', epoch: 1 },
      { kind: 'rewind', gen, key: 'lambda', epoch: 2 },
    ])
  })

  it('asks for a run at the live generation, with the key, epoch and step it is given, and not before the first build', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.run('tm:0:unary:auto', 0, null)
    expect(sent).toEqual([])
    c.supersede()
    const gen = c.supersede()
    c.run('tm:0:unary:auto', 1, null)
    c.run('rxm:0', 0, 40)
    expect(sent).toStrictEqual([
      { kind: 'run', gen, key: 'tm:0:unary:auto', epoch: 1, to: null },
      { kind: 'run', gen, key: 'rxm:0', epoch: 0, to: 40 },
    ])
  })

  it('asks for a stop at the live generation, with the key and epoch it is given, and not before the first build', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.stop('tm:0:unary:auto', 0)
    expect(sent).toEqual([])
    c.supersede()
    const gen = c.supersede()
    c.stop('tm:0:unary:auto', 1)
    c.stop('clif:0:none', 2)
    expect(sent).toStrictEqual([
      { kind: 'stop', gen, key: 'tm:0:unary:auto', epoch: 1 },
      { kind: 'stop', gen, key: 'clif:0:none', epoch: 2 },
    ])
  })

  /**
   * **NOTHING WHILE IT AWAITS A RUN**: the legs hold the frames of the generation before until the new one answers, so
   * a head read off them would name a step of a recording the worker no longer keeps under the generation it carries.
   */
  it('posts a head under the live generation, and none before the first build or while it awaits a run', () => {
    const { port, sent, deliver } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    const at = { key: 'tm:0:unary:auto', leg: 'tm', epoch: 1, step: 7, playing: true, shown: false, oldest: 4 } as const
    const heads = () => sent.filter((m) => m.kind === 'head')
    c.head(at)
    expect(sent).toEqual([])
    const gen = c.supersede()
    c.request(gen, 'a', UNARY)
    c.head(at)
    expect(heads(), 'awaiting the run').toEqual([])
    deliver(noSessionReply(gen))
    c.head(at)
    expect(heads()).toStrictEqual([
      { kind: 'head', gen, key: 'tm:0:unary:auto', epoch: 1, step: 7, playing: true, shown: false, oldest: 4 },
    ])
  })

  it('stamps each request with a fresh generation', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.request(c.supersede(), 'a', UNARY)
    c.request(c.supersede(), 'b', UNARY)
    expect(sent.map((m) => ('gen' in m ? m.gen : null))).toEqual([1, 2])
    expect(sent[1]).toStrictEqual({ kind: 'compile', gen: 2, src: 'b', legs: UNARY })
  })

  /**
   * **A REDEXTAPE REQUEST HAS NO `language` KEY AT ALL**, so it is the same message whether or not its sender knows
   * about languages: `toStrictEqual`, since `toEqual` passes an explicit `language: undefined`. The worker reads an
   * absent language as redextape.
   */
  it('posts the language of a program not in redextape, and no language key for one that is', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.request(c.supersede(), 'a', BINARY, 'redextape_c')
    c.request(c.supersede(), 'b', BINARY, 'redextape')
    expect(sent).toStrictEqual([
      { kind: 'compile', gen: 1, src: 'a', legs: BINARY, language: 'redextape_c' },
      { kind: 'compile', gen: 2, src: 'b', legs: BINARY },
    ])
  })

  /** For the language's reason: the worker reads an absent mode as curried. */
  it('posts all at once, and no currying key for curried', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.request(c.supersede(), 'a', BINARY, 'redextape_ml', 'all-at-once')
    c.request(c.supersede(), 'b', BINARY, 'redextape_ml', 'curried')
    c.request(c.supersede(), 'c', BINARY, 'redextape_ml')
    const ml = { kind: 'compile', legs: BINARY, language: 'redextape_ml' }
    expect(sent).toStrictEqual([
      { ...ml, gen: 1, src: 'a', currying: 'all-at-once' },
      { ...ml, gen: 2, src: 'b' },
      { ...ml, gen: 3, src: 'c' },
    ])
  })

  /** For the language's reason: the worker reads an absent budget as a whole history. */
  it('posts the budget of a run with less than a whole history, and no budget key for a whole one', () => {
    const { port, sent } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    const want: LegWant = { view: 'rxm', flags: '-O2' }
    const less = HISTORY_BYTES / 2
    const gen = c.supersede()
    c.request(gen, 'a', UNARY, 'redextape', 'curried', less)
    c.request(gen, 'a', UNARY, 'redextape', 'curried', HISTORY_BYTES)
    c.ensureLeg(want, 1, less)
    c.ensureLeg(want, 1, HISTORY_BYTES)
    expect(sent).toStrictEqual([
      { kind: 'compile', gen, src: 'a', legs: UNARY, budget: less },
      { kind: 'compile', gen, src: 'a', legs: UNARY },
      { kind: 'ensure-leg', gen, want, epoch: 1, budget: less },
      { kind: 'ensure-leg', gen, want, epoch: 1 },
    ])
  })

  it('delivers a reply whose generation is current', () => {
    const { port, deliver } = fakePort()
    const onReply = vi.fn()
    const c = new SessionClient(port, onReply, noRepaint)
    c.request(c.supersede(), 'a', UNARY)
    deliver(noSessionReply(1))
    expect(onReply).toHaveBeenCalledTimes(1)
  })

  it('drops a reply from a superseded generation', () => {
    const { port, deliver } = fakePort()
    const onReply = vi.fn()
    const c = new SessionClient(port, onReply, noRepaint)
    c.request(c.supersede(), 'a', UNARY)
    c.request(c.supersede(), 'b', UNARY)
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
    c.request(c.supersede(), 'a', UNARY)
    c.request(c.supersede(), 'b', UNARY)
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
    c.request(c.supersede(), 'a', UNARY)
    deliver(noSessionReply(1))
    expect(c.awaitingRun).toBe(false)
  })

  // THE DEBOUNCE WINDOW ITSELF: generation 2 is claimed and not yet posted while generation 1's run
  // is still answering. Its replies must not clear the flag, or the control comes back for the run
  // that is about to be discarded.
  it('keeps awaiting when a reply for a superseded generation lands', () => {
    const { port, deliver } = fakePort()
    const c = new SessionClient(port, () => {}, noRepaint)
    c.request(c.supersede(), 'a', UNARY)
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
    c.request(c.supersede(), 'a', UNARY)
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
    client.request(client.supersede(), 'x', UNARY)
    deliver({
      kind: 'compiled',
      gen: 1,
      statuses: {
        lambda: LAMBDA_OK,
        'rxm:0': { available: false, reason: 'no rxm leg', run: null, cap: null, total_steps: null },
        'tm:0:unary:auto': TM_OK,
      },
      programs: { 'rxm:0': null, 'tm:0:unary:auto': null },
      capped: { lambda: false, 'rxm:0': false, 'tm:0:unary:auto': false },
      declinedSpan: null,
      linkIndex: null,
      first: { lambda: null, 'rxm:0': null, 'tm:0:unary:auto': null },
      lambdaTree: null,
    })
    deliver({ kind: 'frames', key: 'lambda', leg: 'lambda', gen: 1, epoch: 0, frames: [], done: null })
    deliver({ kind: 'frames', key: 'lambda', leg: 'lambda', gen: 1, epoch: 0, frames: [], done: 'ended' })
    deliver({
      kind: 'result',
      gen: 1,
      legs: {
        lambda: LEG_OK,
        'rxm:0': {
          status: { available: false, reason: 'no rxm leg', run: null, cap: null, total_steps: null },
          value: null,
        },
        'tm:0:unary:auto': TM_LEG_OK,
      },
      curried: false,
    })
    expect(seen).toEqual(['compiled', 'frames', 'frames', 'result'])
  })

  it('drops every reply from a superseded generation', () => {
    const seen: string[] = []
    const { port, deliver } = fakePort()
    const client = new SessionClient(port, (r) => seen.push(r.kind), noRepaint)
    client.request(client.supersede(), 'x', UNARY)
    client.request(client.supersede(), 'y', UNARY)
    deliver({ kind: 'frames', key: 'lambda', leg: 'lambda', gen: 1, epoch: 0, frames: [], done: null })
    deliver({ kind: 'frames', key: 'lambda', leg: 'lambda', gen: 2, epoch: 0, frames: [], done: null })
    expect(seen).toEqual(['frames'])
  })

  it('extend addresses the current generation without advancing it', () => {
    const { port, sent } = fakePort()
    const client = new SessionClient(port, () => {}, noRepaint)
    client.request(client.supersede(), 'x', UNARY)
    client.extend('lambda', 0)
    expect(sent.at(-1)).toEqual({ kind: 'extend', gen: 1, key: 'lambda', epoch: 0 })
    client.extend('tm:0:unary:auto', 3)
    expect(sent.at(-1)).toEqual({ kind: 'extend', gen: 1, key: 'tm:0:unary:auto', epoch: 3 })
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
    'tm:0:binary:auto': { available: true, reason: '', width: null, run: 'Running', total_steps: null },
  },
  programs: { 'tm:0:binary:auto': null },
  capped: { lambda: false, 'tm:0:binary:auto': false },
  declinedSpan: null,
  linkIndex: null,
  first: { lambda: null, 'tm:0:binary:auto': null },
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
    c.request(g1, 'a', BINARY)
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
    c.request(g1, 'stale', BINARY)
    expect(p.sent).toEqual([])

    c.request(g2, 'fresh', BINARY)
    expect(p.sent).toStrictEqual([{ kind: 'compile', gen: g2, src: 'fresh', legs: BINARY }])
  })

  it('extend addresses the current generation and does not advance it', () => {
    const p = port()
    const c = new SessionClient(p, () => {}, noRepaint)
    const g = c.supersede()
    c.request(g, 'a', BINARY)
    c.extend('lambda', 2)
    expect(p.sent[1]).toEqual({ kind: 'extend', gen: g, key: 'lambda', epoch: 2 })
  })
})
