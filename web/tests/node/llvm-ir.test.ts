import { describe, expect, it, vi } from 'vitest'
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

/** A port whose generation is `gen.now`, and the store over it: compiled at generation 1, its package in. */
function store(ready = true) {
  const gen = { now: 1 }
  const port = { gen: () => gen.now, load: vi.fn(), ask: vi.fn() }
  const ir = new LlvmIr(port)
  ir.compiled(1, true)
  if (ready) ir.loaded('ready')
  return { gen, port, ir }
}

const answer = (o: Partial<Extract<RunReply, { kind: 'llvm' }>> = {}): Extract<RunReply, { kind: 'llvm' }> => ({
  kind: 'llvm',
  gen: 1,
  ir: IR,
  error: null,
  trapped: false,
  ...o,
})

describe('the page’s LLVM IR', () => {
  it('asks once per compiled generation, and again for a new one', () => {
    const { gen, port, ir } = store()
    ir.want()
    ir.want()
    expect(port.ask.mock.calls).toEqual([[]])
    gen.now = 2
    ir.compiled(2, true)
    ir.want()
    ir.want()
    expect(port.ask.mock.calls).toEqual([[], []])
  })

  it('loads on the first want and asks nothing until the load is in', () => {
    const { port, ir } = store(false)
    ir.want()
    ir.want()
    expect(port.load.mock.calls).toEqual([[]])
    expect(ir.load()).toBe('loading')
    expect(port.ask).not.toHaveBeenCalled()
    ir.loaded('ready')
    ir.want()
    expect(port.ask.mock.calls).toEqual([[]])
  })

  it('asks nothing for a generation a keystroke claimed until its compiled comes', () => {
    const { gen, port, ir } = store()
    gen.now = 2
    ir.want()
    expect(port.ask).not.toHaveBeenCalled()
    ir.compiled(2, true)
    ir.want()
    expect(port.ask.mock.calls).toEqual([[]])
  })

  it('drops an answer of a generation older than the last compiled', () => {
    const { gen, ir } = store()
    ir.want()
    gen.now = 2
    ir.compiled(2, true)
    ir.answered(answer({ gen: 1 }))
    expect(ir.answer()).toBeNull()
    ir.want()
    ir.answered(answer({ gen: 2, ir: OTHER }))
    expect(ir.answer()).toEqual({ ir: OTHER })
  })

  it('tells a refusal from a trap', () => {
    const { ir } = store()
    ir.answered(answer({ ir: null, error: 'the writer refuses this', trapped: false }))
    expect(ir.answer()).toEqual({ declined: 'the writer refuses this' })
    ir.answered(answer({ ir: null, error: 'unreachable', trapped: true }))
    expect(ir.answer()).toEqual({ trapped: 'unreachable' })
  })

  it('drops the answer when a program stops compiling, and asks nothing for it', () => {
    const { gen, port, ir } = store()
    ir.want()
    ir.answered(answer())
    gen.now = 2
    ir.compiled(0, false)
    expect(ir.answer()).toBeNull()
    ir.want()
    expect(port.ask).toHaveBeenCalledTimes(1)
  })

  it('holds the module across a recompile whose rxm leg can run, until the new generation answers', () => {
    const { gen, port, ir } = store()
    ir.want()
    ir.answered(answer())
    gen.now = 2
    ir.compiled(2, true)
    expect(ir.answer(), 'the new generation has no answer').toBeNull()
    expect(ir.shown()).toEqual({ held: IR })
    gen.now = 3
    ir.compiled(3, true)
    expect(ir.shown(), 'held across a second recompile with no answer between').toEqual({ held: IR })
    ir.want()
    ir.want()
    expect(port.ask, 'still one ask per generation').toHaveBeenCalledTimes(2)
    ir.answered(answer({ gen: 3, ir: OTHER }))
    expect(ir.shown()).toEqual({ ir: OTHER })
  })

  it('holds nothing at generation 0, or for a program whose rxm leg cannot run, and drops what it held', () => {
    for (const [next, runs] of [
      [0, false],
      [0, true],
      [2, false],
    ] as const) {
      const { gen, ir } = store()
      ir.want()
      ir.answered(answer())
      gen.now = next
      ir.compiled(next, runs)
      expect(ir.shown(), `generation ${next}, the rxm leg ${runs ? 'running' : 'not'}`).toBeNull()
    }
    const { gen, ir } = store()
    ir.want()
    ir.answered(answer())
    gen.now = 2
    ir.compiled(2, true)
    gen.now = 3
    ir.compiled(3, false)
    expect(ir.shown(), 'a held module dropped when the next leg cannot run').toBeNull()
  })

  it('drops the held module for the new generation’s refusal or trap, and holds neither across a recompile', () => {
    for (const refused of [
      answer({ gen: 2, ir: null, error: 'no main' }),
      answer({ gen: 2, ir: null, trapped: true }),
    ]) {
      const { gen, ir } = store()
      ir.want()
      ir.answered(answer())
      gen.now = 2
      ir.compiled(2, true)
      ir.want()
      ir.answered(refused)
      expect(ir.shown()).toEqual(refused.trapped ? { trapped: '' } : { declined: 'no main' })
      gen.now = 3
      ir.compiled(3, true)
      expect(ir.shown(), 'nothing held for the next generation').toBeNull()
    }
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
})
