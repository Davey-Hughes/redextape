import { describe, expect, it, vi } from 'vitest'
import { DEFAULT_RXM_KEY } from '../../src/flag-keys'
import { LlvmIr } from '../../src/llvm-ir'
import type { RunReply } from '../../src/protocol'
import type { LlvmListing } from '../../src/types'

/**
 * The page's LLVM IR store: what it says of the load, which answer it keeps while a keystroke's compile is under way,
 * and how many asks reach the worker. A fake port stands for the program's `SessionClient`, its generation moved by
 * hand as a keystroke and a `compiled` move it.
 */

const IR: LlvmListing = { functions: [], lines: [{ text: 'define i64 @main() {', pc: null }] }
const OTHER: LlvmListing = { functions: [], lines: [{ text: 'define i64 @other() {', pc: null }] }

const RUNS = new Map([[DEFAULT_RXM_KEY, true]])
const NO_RUNS = new Map([[DEFAULT_RXM_KEY, false]])

/** A port whose generation is `gen.now`, and the store over it: compiled at generation 1, its package in. */
function store(ready = true) {
  const gen = { now: 1 }
  const port = { gen: () => gen.now, load: vi.fn(), ask: vi.fn() }
  const ir = new LlvmIr(port)
  ir.compiled(1, RUNS)
  if (ready) ir.loaded('ready')
  return { gen, port, ir }
}

const answer = (o: Partial<Extract<RunReply, { kind: 'llvm' }>> = {}): Extract<RunReply, { kind: 'llvm' }> => ({
  kind: 'llvm',
  key: DEFAULT_RXM_KEY,
  gen: 1,
  ir: IR,
  error: null,
  trapped: false,
  ...o,
})

describe('the page’s LLVM IR', () => {
  it('asks once per compiled generation, and again for a new one', () => {
    const { gen, port, ir } = store()
    ir.want(DEFAULT_RXM_KEY, '')
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.ask.mock.calls).toEqual([[DEFAULT_RXM_KEY, '']])
    gen.now = 2
    ir.compiled(2, RUNS)
    ir.want(DEFAULT_RXM_KEY, '')
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.ask.mock.calls).toEqual([
      [DEFAULT_RXM_KEY, ''],
      [DEFAULT_RXM_KEY, ''],
    ])
  })

  it('loads on the first want and asks nothing until the load is in', () => {
    const { port, ir } = store(false)
    ir.want(DEFAULT_RXM_KEY, '')
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.load.mock.calls).toEqual([[]])
    expect(ir.load()).toBe('loading')
    expect(port.ask).not.toHaveBeenCalled()
    ir.loaded('ready')
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.ask.mock.calls).toEqual([[DEFAULT_RXM_KEY, '']])
  })

  it('asks nothing for a generation a keystroke claimed until its compiled comes', () => {
    const { gen, port, ir } = store()
    gen.now = 2
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.ask).not.toHaveBeenCalled()
    ir.compiled(2, RUNS)
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.ask.mock.calls).toEqual([[DEFAULT_RXM_KEY, '']])
  })

  it('drops an answer of a generation older than the last compiled', () => {
    const { gen, ir } = store()
    ir.want(DEFAULT_RXM_KEY, '')
    gen.now = 2
    ir.compiled(2, RUNS)
    ir.answered(answer({ gen: 1 }))
    expect(ir.answer(DEFAULT_RXM_KEY)).toBeNull()
    ir.want(DEFAULT_RXM_KEY, '')
    ir.answered(answer({ gen: 2, ir: OTHER }))
    expect(ir.answer(DEFAULT_RXM_KEY)).toEqual({ ir: OTHER })
  })

  it('tells a refusal from a trap', () => {
    const { ir } = store()
    ir.answered(answer({ ir: null, error: 'the writer refuses this', trapped: false }))
    expect(ir.answer(DEFAULT_RXM_KEY)).toEqual({ declined: 'the writer refuses this' })
    ir.answered(answer({ ir: null, error: 'unreachable', trapped: true }))
    expect(ir.answer(DEFAULT_RXM_KEY)).toEqual({ trapped: 'unreachable' })
  })

  it('drops the answer when a program stops compiling, and asks nothing for it', () => {
    const { gen, port, ir } = store()
    ir.want(DEFAULT_RXM_KEY, '')
    ir.answered(answer())
    gen.now = 2
    ir.compiled(0, new Map())
    expect(ir.answer(DEFAULT_RXM_KEY)).toBeNull()
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.ask).toHaveBeenCalledTimes(1)
  })

  it('holds the module across a recompile whose rxm leg can run, until the new generation answers', () => {
    const { gen, port, ir } = store()
    ir.want(DEFAULT_RXM_KEY, '')
    ir.answered(answer())
    gen.now = 2
    ir.compiled(2, RUNS)
    expect(ir.answer(DEFAULT_RXM_KEY), 'the new generation has no answer').toBeNull()
    expect(ir.shown(DEFAULT_RXM_KEY)).toEqual({ held: IR })
    gen.now = 3
    ir.compiled(3, RUNS)
    expect(ir.shown(DEFAULT_RXM_KEY), 'held across a second recompile with no answer between').toEqual({ held: IR })
    ir.want(DEFAULT_RXM_KEY, '')
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.ask, 'still one ask per generation').toHaveBeenCalledTimes(2)
    ir.answered(answer({ gen: 3, ir: OTHER }))
    expect(ir.shown(DEFAULT_RXM_KEY)).toEqual({ ir: OTHER })
  })

  it('holds nothing at generation 0, or for a program whose rxm leg cannot run, and drops what it held', () => {
    for (const [next, runs] of [
      [0, NO_RUNS],
      [0, RUNS],
      [2, NO_RUNS],
    ] as const) {
      const { gen, ir } = store()
      ir.want(DEFAULT_RXM_KEY, '')
      ir.answered(answer())
      gen.now = next
      ir.compiled(next, runs)
      expect(
        ir.shown(DEFAULT_RXM_KEY),
        `generation ${next}, the rxm leg ${runs.get(DEFAULT_RXM_KEY) ? 'running' : 'not'}`,
      ).toBeNull()
    }
    const { gen, ir } = store()
    ir.want(DEFAULT_RXM_KEY, '')
    ir.answered(answer())
    gen.now = 2
    ir.compiled(2, RUNS)
    gen.now = 3
    ir.compiled(3, NO_RUNS)
    expect(ir.shown(DEFAULT_RXM_KEY), 'a held module dropped when the next leg cannot run').toBeNull()
  })

  it('drops the held module for the new generation’s refusal or trap, and holds neither across a recompile', () => {
    for (const refused of [
      answer({ gen: 2, ir: null, error: 'no main' }),
      answer({ gen: 2, ir: null, trapped: true }),
    ]) {
      const { gen, ir } = store()
      ir.want(DEFAULT_RXM_KEY, '')
      ir.answered(answer())
      gen.now = 2
      ir.compiled(2, RUNS)
      ir.want(DEFAULT_RXM_KEY, '')
      ir.answered(refused)
      expect(ir.shown(DEFAULT_RXM_KEY)).toEqual(refused.trapped ? { trapped: '' } : { declined: 'no main' })
      gen.now = 3
      ir.compiled(3, RUNS)
      expect(ir.shown(DEFAULT_RXM_KEY), 'nothing held for the next generation').toBeNull()
    }
  })

  it('asks again for a key whose ask was dropped before its answer, the held module kept meanwhile', () => {
    const { gen, port, ir } = store()
    ir.want(DEFAULT_RXM_KEY, '')
    ir.answered(answer())
    gen.now = 2
    ir.compiled(2, RUNS)
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.ask, 'precondition: asked for the new generation').toHaveBeenCalledTimes(2)
    ir.unask(DEFAULT_RXM_KEY)
    expect(ir.shown(DEFAULT_RXM_KEY)).toEqual({ held: IR })
    ir.want(DEFAULT_RXM_KEY, '')
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.ask, 'asked again, once').toHaveBeenCalledTimes(3)
    expect(ir.shown(DEFAULT_RXM_KEY)).toEqual({ held: IR })
    ir.answered(answer({ gen: 2, ir: OTHER }))
    expect(ir.shown(DEFAULT_RXM_KEY)).toEqual({ ir: OTHER })
  })

  /** **THE WORKER CAN HAVE ANSWERED BEFORE IT TAKES THE DROP**, so an answer comes for an ask the page gave up. */
  it('takes an answer already on its way when its ask was dropped, whether or not it asked again', () => {
    for (const again of [false, true]) {
      const { port, ir } = store()
      ir.want(DEFAULT_RXM_KEY, '')
      ir.unask(DEFAULT_RXM_KEY)
      if (again) ir.want(DEFAULT_RXM_KEY, '')
      ir.answered(answer())
      expect(ir.shown(DEFAULT_RXM_KEY)).toEqual({ ir: IR })
      ir.want(DEFAULT_RXM_KEY, '')
      expect(port.ask, 'no ask once answered').toHaveBeenCalledTimes(again ? 2 : 1)
      if (again) ir.answered(answer())
      expect(ir.shown(DEFAULT_RXM_KEY)).toEqual({ ir: IR })
    }
  })

  it('keeps an answer that came when its ask is dropped, and does nothing for a key never asked', () => {
    const { port, ir } = store()
    ir.unask(DEFAULT_RXM_KEY)
    expect(ir.shown(DEFAULT_RXM_KEY)).toBeNull()
    ir.want(DEFAULT_RXM_KEY, '')
    ir.answered(answer())
    ir.unask(DEFAULT_RXM_KEY)
    expect(ir.shown(DEFAULT_RXM_KEY)).toEqual({ ir: IR })
    ir.want(DEFAULT_RXM_KEY, '')
    expect(port.ask).toHaveBeenCalledTimes(1)
  })

  it('loads again on retry after a failure, and only then', () => {
    const { port, ir } = store(false)
    ir.retry()
    expect(port.load).not.toHaveBeenCalled()
    ir.intent()
    ir.loaded('failed')
    ir.intent()
    expect(port.load).toHaveBeenCalledTimes(1)
    ir.retry()
    expect(port.load).toHaveBeenCalledTimes(2)
    expect(ir.load()).toBe('loading')
  })

  it('tracks_answers_and_held_modules_independently_per_rxm_key', () => {
    const gen = { now: 1 }
    const asks: [string, string][] = []
    const port = {
      gen: () => gen.now,
      load: vi.fn(),
      ask: (rxmKey: string, flags: string) => asks.push([rxmKey, flags]),
    }
    const ir = new LlvmIr(port)
    ir.loaded('ready')
    ir.compiled(
      1,
      new Map([
        ['rxm:0', true],
        ['rxm:7ff', true],
      ]),
    )

    ir.want('rxm:0', '')
    ir.want('rxm:0', '')
    ir.want('rxm:7ff', '-O2')
    ir.want('rxm:7ff', '-O2')
    expect(asks).toEqual([
      ['rxm:0', ''],
      ['rxm:7ff', '-O2'],
    ])

    ir.answered({ kind: 'llvm', key: 'rxm:0', gen: 1, ir: IR, error: null, trapped: false })
    ir.answered({ kind: 'llvm', key: 'rxm:7ff', gen: 1, ir: OTHER, error: null, trapped: false })
    expect(ir.answer('rxm:0')).toEqual({ ir: IR })
    expect(ir.answer('rxm:7ff')).toEqual({ ir: OTHER })

    gen.now = 2
    ir.compiled(
      2,
      new Map([
        ['rxm:0', true],
        ['rxm:7ff', false],
      ]),
    )
    expect(ir.answer('rxm:0')).toBeNull()
    expect(ir.shown('rxm:0')).toEqual({ held: IR })
    expect(ir.answer('rxm:7ff')).toBeNull()
    expect(ir.shown('rxm:7ff')).toBeNull()

    ir.drop('rxm:0')
    expect(ir.shown('rxm:0')).toBeNull()
  })
})
