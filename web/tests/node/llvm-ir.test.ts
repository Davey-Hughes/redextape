import { describe, expect, it, vi } from 'vitest'
import { LlvmIr } from '../../src/llvm-ir'
import type { RunReply } from '../../src/protocol'
import type { LlvmListing } from '../../src/types'

/**
 * The page's LLVM IR store: what it says of each session's load, which answer it keeps while a keystroke's compile is
 * under way, and how many asks reach a worker. A fake port stands for each session's `SessionClient`, its generation
 * moved by hand as a keystroke and a `compiled` move it.
 */

const IR: LlvmListing = { functions: [], lines: [{ text: 'define i64 @main() {', pc: null }] }
const OTHER: LlvmListing = { functions: [], lines: [{ text: 'define i64 @other() {', pc: null }] }

/** A port whose generation is `gen[s]`, and the store over it: `source` compiled at generation 1, its package in. */
function store(ready = true) {
  const gen: Record<string, number> = { source: 1, second: 1 }
  const port = { gen: (s: string) => gen[s] ?? 0, load: vi.fn(), ask: vi.fn() }
  const ir = new LlvmIr(port)
  ir.compiled('source', 1, true)
  if (ready) ir.loaded('source', 'ready')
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
    ir.want('source')
    ir.want('source')
    expect(port.ask.mock.calls).toEqual([['source']])
    gen.source = 2
    ir.compiled('source', 2, true)
    ir.want('source')
    ir.want('source')
    expect(port.ask.mock.calls).toEqual([['source'], ['source']])
  })

  it('loads on the first want and asks nothing until the load is in', () => {
    const { port, ir } = store(false)
    ir.want('source')
    ir.want('source')
    expect(port.load.mock.calls).toEqual([['source']])
    expect(ir.load('source')).toBe('loading')
    expect(port.ask).not.toHaveBeenCalled()
    ir.loaded('source', 'ready')
    ir.want('source')
    expect(port.ask.mock.calls).toEqual([['source']])
  })

  it('asks nothing for a generation a keystroke claimed until its compiled comes', () => {
    const { gen, port, ir } = store()
    gen.source = 2
    ir.want('source')
    expect(port.ask).not.toHaveBeenCalled()
    ir.compiled('source', 2, true)
    ir.want('source')
    expect(port.ask.mock.calls).toEqual([['source']])
  })

  it('drops an answer of a generation older than the last compiled', () => {
    const { gen, ir } = store()
    ir.want('source')
    gen.source = 2
    ir.compiled('source', 2, true)
    ir.answered('source', answer({ gen: 1 }))
    expect(ir.answer('source')).toBeNull()
    ir.want('source')
    ir.answered('source', answer({ gen: 2, ir: OTHER }))
    expect(ir.answer('source')).toEqual({ ir: OTHER })
  })

  it('keeps each session’s answer and load apart', () => {
    const { port, ir } = store()
    ir.compiled('second', 1, true)
    ir.want('second')
    expect(port.load.mock.calls).toEqual([['second']])
    expect(port.ask).not.toHaveBeenCalled()
    ir.want('source')
    ir.answered('source', answer())
    expect(ir.answer('source')).toEqual({ ir: IR })
    expect(ir.answer('second')).toBeNull()
  })

  it('tells a refusal from a trap', () => {
    const { ir } = store()
    ir.answered('source', answer({ ir: null, error: 'the writer refuses this', trapped: false }))
    expect(ir.answer('source')).toEqual({ declined: 'the writer refuses this' })
    ir.answered('source', answer({ ir: null, error: 'unreachable', trapped: true }))
    expect(ir.answer('source')).toEqual({ trapped: 'unreachable' })
  })

  it('drops the answer when a program stops compiling, and asks nothing for it', () => {
    const { gen, port, ir } = store()
    ir.want('source')
    ir.answered('source', answer())
    gen.source = 2
    ir.compiled('source', 0, false)
    expect(ir.answer('source')).toBeNull()
    ir.want('source')
    expect(port.ask).toHaveBeenCalledTimes(1)
  })

  it('holds the module across a recompile whose rxm leg can run, until the new generation answers', () => {
    const { gen, port, ir } = store()
    ir.want('source')
    ir.answered('source', answer())
    gen.source = 2
    ir.compiled('source', 2, true)
    expect(ir.answer('source'), 'the new generation has no answer').toBeNull()
    expect(ir.shown('source')).toEqual({ held: IR })
    gen.source = 3
    ir.compiled('source', 3, true)
    expect(ir.shown('source'), 'held across a second recompile with no answer between').toEqual({ held: IR })
    ir.want('source')
    ir.want('source')
    expect(port.ask, 'still one ask per generation').toHaveBeenCalledTimes(2)
    ir.answered('source', answer({ gen: 3, ir: OTHER }))
    expect(ir.shown('source')).toEqual({ ir: OTHER })
  })

  it('holds nothing at generation 0, or for a program whose rxm leg cannot run, and drops what it held', () => {
    for (const [next, runs] of [
      [0, false],
      [0, true],
      [2, false],
    ] as const) {
      const { gen, ir } = store()
      ir.want('source')
      ir.answered('source', answer())
      gen.source = next
      ir.compiled('source', next, runs)
      expect(ir.shown('source'), `generation ${next}, the rxm leg ${runs ? 'running' : 'not'}`).toBeNull()
    }
    const { gen, ir } = store()
    ir.want('source')
    ir.answered('source', answer())
    gen.source = 2
    ir.compiled('source', 2, true)
    gen.source = 3
    ir.compiled('source', 3, false)
    expect(ir.shown('source'), 'a held module dropped when the next leg cannot run').toBeNull()
  })

  it('drops the held module for the new generation’s refusal or trap, and holds neither across a recompile', () => {
    for (const refused of [
      answer({ gen: 2, ir: null, error: 'no main' }),
      answer({ gen: 2, ir: null, trapped: true }),
    ]) {
      const { gen, ir } = store()
      ir.want('source')
      ir.answered('source', answer())
      gen.source = 2
      ir.compiled('source', 2, true)
      ir.want('source')
      ir.answered('source', refused)
      expect(ir.shown('source')).toEqual(refused.trapped ? { trapped: '' } : { declined: 'no main' })
      gen.source = 3
      ir.compiled('source', 3, true)
      expect(ir.shown('source'), 'nothing held for the next generation').toBeNull()
    }
  })

  it('loads again on retry after a failure, and only then', () => {
    const { port, ir } = store(false)
    ir.retry('source')
    expect(port.load).not.toHaveBeenCalled()
    ir.intent('source')
    ir.loaded('source', 'failed')
    ir.intent('source')
    expect(port.load).toHaveBeenCalledTimes(1)
    ir.retry('source')
    expect(port.load).toHaveBeenCalledTimes(2)
    expect(ir.load('source')).toBe('loading')
  })
})
