import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it } from 'vitest'
import { compile, initSync as initPkg, type Session } from '../../../pkg/redextape_wasm.js'
import { initSync as initLlvm, LlvmSession, llvmIr } from '../../../pkg-llvm/redextape_llvm_wasm.js'
import type { LlvmProgram } from '../../bindings/LlvmProgram'
import type { LlvmState } from '../../bindings/LlvmState'
import type { LlvmWindow } from '../../bindings/LlvmWindow'

/**
 * **`pkg-llvm/` EXPORTS THE RUN AND NONE OF THE NATIVE RUNTIME'S `rt_*` FUNCTIONS.** The names stay out for the reason
 * `clif-exports.test.ts` gives of `pkg-clif/`: the llvm stepper calls the runtime from Rust too, so the runtime's
 * `link-names` feature must stay off in this build. `redextape-llvm` and `redextape-native`, its two paths to the
 * runtime, each turn it off. The run is held here as `clif-package.test.ts` holds the clif one: the Rust tests build a
 * leg from a `Program` in memory, and `llvm-package.test.ts` reads only the program out of `clifInput()`. Only here
 * are the type, caps and language read out of it too, and `LlvmSession`'s methods called by their exported names.
 */

const ROOT = new URL('../../../', import.meta.url)
const read = (path: string) => readFileSync(fileURLToPath(new URL(path, ROOT)))
const WASM = read('pkg-llvm/redextape_llvm_wasm_bg.wasm')
const FACT = read('web/src/examples/fact.rxt').toString('utf8')
const BIG = '{ let mut x: Nat = 1; let x: Nat = 18446744073709551615; x + 1 }'
const WINDOW: LlvmWindow = { slots: 64, frames: 8, cells: 16, boxes: 16, result: 64 }

describe("pkg-llvm's exports", () => {
  const exports = WebAssembly.Module.exports(new WebAssembly.Module(WASM)).map((e) => e.name)

  it('name no rt_ function', () => {
    expect(exports, 'precondition: the module exports its memory').toContain('memory')
    expect(exports.filter((name) => name.startsWith('rt_'))).toEqual([])
  })
})

function compiled(src: string): Session {
  const { session } = compile(src, 'unary') as { session: Session | null }
  if (session === null) throw new Error(`no session for ${src}`)
  return session
}

/** `session`'s LLVM leg, its end found. */
function ended(session: Session): LlvmSession {
  const llvm = new LlvmSession(session.clifInput())
  for (let chunk = 0; !llvm.findEnd(1_000_000); chunk += 1) {
    if (chunk === 100) throw new Error(`no end after ${chunk} chunks`)
  }
  return llvm
}

/** Steps `llvm`'s cursor until it stops: the steps it then stands at. */
function stepToStop(llvm: LlvmSession): number {
  for (let steps = 0; llvm.step(); steps += 1) {
    if (steps === 10_000) throw new Error(`no stop after ${steps} steps`)
  }
  return (llvm.state(WINDOW) as LlvmState).step
}

/** What `run` threw: the exports throw strings, not `Error`s. */
function thrown(run: () => unknown): unknown {
  try {
    run()
  } catch (e) {
    return e
  }
  throw new Error('nothing was thrown')
}

describe('an LLVM session built from clifInput()', () => {
  beforeAll(() => {
    initPkg({ module: read('pkg/redextape_wasm_bg.wasm') })
    initLlvm({ module: WASM })
  })

  it("finds fact.rxt's end in 388 steps, with the rxm leg's value", () => {
    const session = compiled(FACT)
    expect(new LlvmSession(session.clifInput()).value(), 'no end is known before a step').toBe('Unfinished')
    const llvm = ended(session)
    expect(llvm.status()).toEqual({ run: 'Running', cap: null, total_steps: 388 })
    expect(llvm.value()).toEqual(session.rxmValue())
    expect(llvm.value()).toEqual({ Value: { text: '24' } })
  })

  it("hands out llvmIr's listing with each function's setup", () => {
    const input = compiled(FACT).clifInput()
    const program = new LlvmSession(input).program() as LlvmProgram
    expect(program.listing).toEqual(llvmIr(input))
    expect(program.setups.map(({ first }) => program.listing.lines[first]?.text)).toEqual(['prologue:', 'prologue:'])
    expect(program.temps_room).toBeGreaterThan(0)
  })

  it('pauses at a cap, goes on when it is raised, and rewinds to step 0', () => {
    const session = compiled('let mut i = 0; let mut acc = 0; while i < 10 { acc = acc + i; i = i + 1; } acc')
    const input = session.clifInput()
    const llvm = new LlvmSession({ ...input, caps: { ...input.caps, steps: 5 } })
    const pause = stepToStop(llvm)
    expect(llvm.status()).toEqual({ run: 'Capped', cap: 'Steps', total_steps: pause })
    llvm.raiseCap(1_000)
    const end = stepToStop(llvm)
    expect(end).toBeGreaterThan(pause)
    expect(llvm.status()).toEqual({ run: 'Ended', cap: null, total_steps: end })
    expect(llvm.value()).toEqual({ Value: { text: '45' } })
    llvm.rewind()
    expect((llvm.state(WINDOW) as LlvmState).step).toBe(0)
    expect(llvm.status()).toEqual({ run: 'Running', cap: null, total_steps: pause })
  })

  it('carries a word past 2^53 across both builds, and out of the state', () => {
    const session = compiled(BIG)
    expect(ended(session).value()).toEqual(session.rxmValue())
    expect(session.rxmValue()).toEqual({ Value: { text: '18446744073709551615' } })
    const llvm = new LlvmSession(session.clifInput())
    const words = (): (string | undefined)[] => (llvm.state(WINDOW) as LlvmState).slots.map((slot) => slot.word?.word)
    let held = words()
    while (!held.includes('18446744073709551615') && llvm.step()) held = words()
    expect(held).toContain('18446744073709551615')
  })

  it('hands a list result’s cells out of the state at the run’s end, as numbers', () => {
    const llvm = new LlvmSession(compiled('[[1], [2, 3]]').clifInput())
    stepToStop(llvm)
    expect(llvm.status().run, 'precondition: the run ended').toBe('Ended')
    expect((llvm.state(WINDOW) as LlvmState).result, "the list's five cells, newest first").toEqual({
      shown: [5, 4, 3, 2, 1],
      len: 5,
    })
  })

  it('names the call that faulted, as the rxm leg does', () => {
    const session = compiled('head(nil)')
    expect(ended(session).value()).toEqual(session.rxmValue())
    expect(session.rxmValue()).toEqual({ Fault: { message: 'head of empty list at pc1' } })
  })

  it('refuses a window that is not one', () => {
    const llvm = new LlvmSession(compiled(FACT).clifInput())
    expect(thrown(() => llvm.state({ ...WINDOW, slots: -1 }))).toMatch(/^state: not an LlvmWindow: /)
  })

  it('refuses an input clifInput() did not write', () => {
    expect(thrown(() => new LlvmSession({ program: null }))).toMatch(/^LlvmSession: not a clifInput\(\): /)
  })
})
