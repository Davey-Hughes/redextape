import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { compile, initSync as initPkg, type Session } from '../../../pkg/redextape_wasm.js'
import { initSync as initMc, machineCodeExecutable, NativeRuntime } from '../../../pkg-mc-x86-64/redextape_mc_wasm.js'
import type { McExecutable } from '../../bindings/McExecutable'
import {
  type AsmFrame,
  AsmStepper,
  type AsmStop,
  type BlinkFactory,
  BlinkPool,
  type BlinkRawModule,
  type NativeRuntimeLike,
  REG_NAMES,
  type RegName,
} from '../../src/asm-exec'
import { AsmSession, asmLegResult, asmRecordEnd, asmStateFrom } from '../../src/asm-session'
import { EXTEND_STEPS, STEPPER_ABSENT } from '../../src/protocol'
import blinkenlibFactory from '../../vendor/blink/blinkenlib.js'

const ROOT = new URL('../../../', import.meta.url)
const read = (path: string): Buffer => readFileSync(fileURLToPath(new URL(path, ROOT)))
const SUM_TO = read('web/src/examples/sum-to.rxt').toString('utf8')
const COUNTDOWN = read('web/src/examples/countdown.rxt').toString('utf8')
const BLINK_WASM = read('web/vendor/blink/blinkenlib.wasm')

type ClifInputShape = {
  program: unknown
  ty: unknown
  caps: Record<string, bigint | number>
}

const nodeBlinkFactory: BlinkFactory = async (moduleArg) => {
  const g = globalThis as { importScripts?: () => void }
  if (typeof g.importScripts !== 'function') g.importScripts = () => {}
  return blinkenlibFactory({
    noInitialRun: true,
    wasmBinary: BLINK_WASM,
    print: () => {},
    printErr: () => {},
    ...moduleArg,
  }) as ReturnType<BlinkFactory>
}

beforeAll(() => {
  initPkg({ module: read('pkg/redextape_wasm_bg.wasm') })
  initMc({ module: read('pkg-mc-x86-64/redextape_mc_wasm_bg.wasm') })
})

function clifInput(src: string): ClifInputShape {
  const { session } = compile(src, 'binary') as { session: Session | null }
  if (session === null) throw new Error(`compile returned null for ${src}`)
  try {
    const input = session.clifInput() as ClifInputShape | null
    if (input === null) throw new Error(`clifInput returned null for ${src}`)
    return input
  } finally {
    session.free()
  }
}

async function openSession(
  input: ClifInputShape,
  options?: { initialStepsCap?: number; mutateExec?: (exec: McExecutable) => void },
): Promise<{ session: AsmSession; exec: McExecutable }> {
  const exec = machineCodeExecutable(input, 'as-built') as McExecutable
  options?.mutateExec?.(exec)
  const makeRuntime = (): NativeRuntimeLike => new NativeRuntime(input, exec.safe_depth)
  const runtime = makeRuntime()
  try {
    const stepper = await AsmStepper.create(
      nodeBlinkFactory,
      exec,
      runtime,
      options?.initialStepsCap === undefined ? undefined : { initialStepsCap: options.initialStepsCap },
    )
    return { session: new AsmSession(stepper, makeRuntime), exec }
  } catch (err) {
    runtime.free?.()
    throw err
  }
}

function zeroRegs(): Record<RegName, bigint> {
  const regs = {} as Record<RegName, bigint>
  for (const name of REG_NAMES) regs[name] = 0n
  return regs
}

function sampleFrame(overrides: Partial<AsmFrame> = {}): AsmFrame {
  return {
    step: 4,
    func: 0,
    offset: 0x10,
    row: 3,
    pc: 1,
    regs: zeroRegs(),
    flags: 0,
    changedRegs: [],
    depth: 0,
    stack: [],
    heap: { heap_len: 0, cells: [], box_len: 0, boxes: [], result: null },
    rtNote: null,
    ...overrides,
  }
}

describe('AsmSession pure mappers', () => {
  it('maps running, capped, fault, halted, and error stops into AsmState, RecordEnd, and RxmLeg', () => {
    const frame = sampleFrame()

    const runningState = asmStateFrom(frame, { kind: 'running' })
    expect(runningState.next).toBe(3)
    expect(runningState.followRow).toBe(3)
    expect(runningState.returned).toBeNull()
    expect(asmRecordEnd({ kind: 'running' })).toBe('ended')
    expect(asmLegResult(frame, { kind: 'running' })).toEqual({
      status: { available: true, reason: '', run: 'Running', cap: null, total_steps: 4 },
      value: 'Unfinished',
    })

    const stepsStop: AsmStop = { kind: 'capped', cap: 'Steps', symbol: 'rt_tick' }
    expect(asmStateFrom(frame, stepsStop).next).toBe(3)
    expect(asmRecordEnd(stepsStop)).toBe('capped')
    expect(asmLegResult(frame, stepsStop)).toEqual({
      status: { available: true, reason: '', run: 'Capped', cap: 'Steps', total_steps: 4 },
      value: 'Unfinished',
    })

    const heapStop: AsmStop = { kind: 'capped', cap: 'Heap', symbol: 'rt_cons' }
    expect(asmStateFrom(frame, heapStop).next).toBeNull()
    expect(asmStateFrom(frame, heapStop).followRow).toBe(3)
    expect(asmRecordEnd(heapStop)).toBe('heap-full')
    expect(asmLegResult(frame, heapStop)).toEqual({
      status: { available: true, reason: '', run: 'Capped', cap: 'Heap', total_steps: 4 },
      value: 'Unfinished',
    })

    const stackStop: AsmStop = { kind: 'capped', cap: 'Stack', symbol: 'rt_enter' }
    expect(asmStateFrom(frame, stackStop).next).toBeNull()
    expect(asmRecordEnd(stackStop)).toBe('stack-full')

    const memStop: AsmStop = { kind: 'capped', cap: 'Mem', symbol: 'call' }
    expect(asmStateFrom(frame, memStop).next).toBeNull()
    expect(asmRecordEnd(memStop)).toBe('memory-full')

    const errStop: AsmStop = {
      kind: 'error',
      message: 'Blink signal SIGILL (code 2) [0f0b]',
      func: 0,
      offset: 0,
      bytesHex: '0f0b',
    }
    const errState = asmStateFrom(frame, errStop)
    expect(errState.next).toBeNull()
    expect(errState.followRow).toBe(3)
    expect(errState.error).toEqual({
      message: 'Blink signal SIGILL (code 2) [0f0b]',
      func: 0,
      offset: 0,
      bytesHex: '0f0b',
    })
    expect(asmRecordEnd(errStop)).toBe('ended')
    // Emulator errors must never masquerade as program faults in the readout strip.
    expect(asmLegResult(frame, errStop)).toEqual(STEPPER_ABSENT)

    const haltedFault: AsmStop = {
      kind: 'halted',
      outcome: {
        kind: 'Fault',
        decoded: null,
        fault: 'head of empty list',
        cap: null,
        heap: { heap_len: 0, cells: [], box_len: 0, boxes: [], result: null },
      },
    }
    expect(asmStateFrom(frame, haltedFault).fault).toBe('head of empty list')
    expect(asmStateFrom(frame, haltedFault).returned).toBeNull()
    expect(asmLegResult(frame, haltedFault)).toEqual({
      status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: 4 },
      value: { Fault: { message: 'head of empty list' } },
    })

    const haltedCap: AsmStop = {
      kind: 'halted',
      outcome: {
        kind: 'HitCap',
        decoded: null,
        fault: null,
        cap: 'Heap',
        heap: { heap_len: 0, cells: [], box_len: 0, boxes: [], result: null },
      },
    }
    expect(asmLegResult(frame, haltedCap)).toEqual({
      status: { available: true, reason: '', run: 'Capped', cap: 'Heap', total_steps: 4 },
      value: 'Unfinished',
    })
  })
})

describe('AsmSession', () => {
  it('steps sum-to (as-built) from step 0 to halt with decoded value 15', async () => {
    const { session, exec } = await openSession(clifInput(SUM_TO))
    try {
      const s0 = session.state()
      expect(s0.step).toBe(0)
      expect(s0.next).not.toBeNull()
      expect(exec.listing.rows[s0.next ?? -1]).toMatchObject({ kind: 'Inst', function: 0, offset: 0 })
      expect(s0.followRow).toBe(s0.next)
      expect(s0.returned).toBeNull()

      while (session.step()) {
        // Drive to halt.
      }
      const endState = session.state()
      expect(endState.next).toBeNull()
      expect(endState.followRow).not.toBeNull()
      expect(endState.returned).toEqual({ Value: { text: '15' } })
      expect(endState.fault).toBeNull()
      expect(endState.error).toBeNull()
      expect(session.end()).toBe('ended')
      expect(session.part()).toEqual({
        status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: endState.step },
        value: { Value: { text: '15' } },
      })
    } finally {
      session.free()
    }
  })

  it('pauses at Steps cap, exposes Capped/Unfinished part, and raises cap to finish', async () => {
    const base = clifInput(SUM_TO)
    const input: ClifInputShape = { ...base, caps: { ...base.caps, steps: 1 } }
    const { session, exec } = await openSession(input, { initialStepsCap: 1 })
    try {
      while (session.step()) {
        // Advance until rt_tick trips initialStepsCap = 1.
      }
      expect(session.end()).toBe('capped')
      const paused = session.state()
      expect(paused.next).not.toBeNull()
      expect(exec.listing.rows[paused.next ?? -1]?.callee).toContain('rt_tick')
      expect(session.part()).toEqual({
        status: { available: true, reason: '', run: 'Capped', cap: 'Steps', total_steps: paused.step },
        value: 'Unfinished',
      })

      session.raise()
      while (session.step()) {
        // EXTEND_STEPS easily clears sum-to's remaining ticks.
      }
      expect(EXTEND_STEPS).toBeGreaterThan(10)
      expect(session.end()).toBe('ended')
      expect(session.state().returned).toEqual({ Value: { text: '15' } })
      expect(session.part().value).toEqual({ Value: { text: '15' } })
    } finally {
      session.free()
    }
  })

  it('surfaces terminal Stack and Heap caps with next: null, sequential steps, and no raise resume', async () => {
    const collectSteps = (session: AsmSession): number[] => {
      const steps = [session.state().step]
      while (session.step()) steps.push(session.state().step)
      return steps
    }

    const baseDeep = clifInput('fn dive(n) { if n == 0 { 0 } else { dive(n - 1) } }\ndive(5000)')
    const stackInput: ClifInputShape = { ...baseDeep, caps: { ...baseDeep.caps, stack: 8 } }
    const { session: stackSession } = await openSession(stackInput)
    try {
      const steps = collectSteps(stackSession)
      expect(steps).toEqual(Array.from({ length: steps.length }, (_, i) => i))
      expect(stackSession.end()).toBe('stack-full')
      expect(stackSession.state().next).toBeNull()
      expect(stackSession.state().followRow).not.toBeNull()
      expect(stackSession.part().status).toMatchObject({
        available: true,
        run: 'Capped',
        cap: 'Stack',
        total_steps: steps.at(-1),
      })
      expect(stackSession.part().value).toBe('Unfinished')
      stackSession.raise()
      expect(stackSession.step()).toBe(false)
    } finally {
      stackSession.free()
    }

    const baseCd = clifInput(COUNTDOWN)
    const heapInput: ClifInputShape = { ...baseCd, caps: { ...baseCd.caps, heap: 2 } }
    const { session: heapSession } = await openSession(heapInput)
    try {
      const steps = collectSteps(heapSession)
      expect(steps).toEqual(Array.from({ length: steps.length }, (_, i) => i))
      expect(heapSession.end()).toBe('heap-full')
      expect(heapSession.state().next).toBeNull()
      expect(heapSession.part().status).toMatchObject({
        available: true,
        run: 'Capped',
        cap: 'Heap',
        total_steps: steps.at(-1),
      })
    } finally {
      heapSession.free()
    }
  }, 30_000)

  it('captures runtime fault on head([]) and isolates CPU-signal error with monotonic steps', async () => {
    const collect = (session: AsmSession) => {
      const frames = [session.state()]
      while (session.step()) frames.push(session.state())
      return frames
    }

    const { session: faultSession } = await openSession(clifInput('head([])'))
    try {
      const frames = collect(faultSession)
      expect(frames.map((f) => f.step)).toEqual(Array.from({ length: frames.length }, (_, i) => i))
      expect(faultSession.end()).toBe('ended')
      const state = faultSession.state()
      expect(state.step).toBe(frames.at(-1)?.step)
      expect(state.next).toBeNull()
      expect(state.fault).toContain('head of empty list')
      expect(faultSession.part()).toEqual({
        status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: state.step },
        value: { Fault: { message: state.fault } },
      })

      // Rewind clears the diagnostic step offset and replays identically.
      faultSession.rewind()
      expect(faultSession.state().step).toBe(0)
      const replayed = collect(faultSession)
      expect(replayed.map((f) => f.step)).toEqual(frames.map((f) => f.step))
    } finally {
      faultSession.free()
    }

    const { session: errSession } = await openSession(clifInput(SUM_TO), {
      mutateExec: (exec) => {
        const main = exec.functions[0]
        if (main !== undefined) {
          main.bytes[0] = 0x0f
          main.bytes[1] = 0x0b
        }
      },
    })
    try {
      const frames = collect(errSession)
      expect(frames.map((f) => f.step)).toEqual([0, 1])
      expect(frames[0]?.error).toBeNull()
      expect(frames[1]?.next).toBeNull()
      expect(errSession.end()).toBe('ended')
      const state = errSession.state()
      expect(state.step).toBe(1)
      expect(state.next).toBeNull()
      expect(state.error).not.toBeNull()
      expect(state.error?.message).toContain('SIGILL')
      expect(state.error?.func).toBe(0)
      expect(state.error?.offset).toBe(0)
      expect(state.error?.bytesHex.startsWith('0f0b')).toBe(true)
      expect(errSession.part()).toEqual(STEPPER_ABSENT)

      errSession.rewind()
      expect(errSession.state().step).toBe(0)
      expect(errSession.state().error).toBeNull()
    } finally {
      errSession.free()
    }
  })

  it('rewinds synchronously back to step 0 and re-runs to the identical result', async () => {
    const { session } = await openSession(clifInput(SUM_TO))
    try {
      while (session.step()) {
        // First run to halt.
      }
      const firstEnd = session.state()
      expect(firstEnd.returned).toEqual({ Value: { text: '15' } })

      session.rewind()
      expect(session.state().step).toBe(0)
      expect(session.state().returned).toBeNull()
      expect(session.state().next).not.toBeNull()

      while (session.step()) {
        // Second run to halt.
      }
      expect(session.state().step).toBe(firstEnd.step)
      expect(session.state().returned).toEqual({ Value: { text: '15' } })
    } finally {
      session.free()
    }
  })

  it('disposes stepper and runtime idempotently on free(), and frees new runtime if rewind fails', async () => {
    const dispose = vi.fn()
    const reset = vi.fn(() => {
      throw new Error('reset failed')
    })
    const fakeStepper = {
      frame: () => sampleFrame(),
      stop: () => ({ kind: 'running' as const }),
      step: () => ({ kind: 'running' as const }),
      raiseStepCapBy: () => ({ kind: 'running' as const }),
      reset,
      dispose,
    } as unknown as AsmStepper
    const freeRuntime = vi.fn()
    const makeRuntime = (): NativeRuntimeLike =>
      ({
        call: vi.fn(),
        raiseStepCap: vi.fn(),
        heapWindow: vi.fn(),
        decodeResult: vi.fn(),
        free: freeRuntime,
      }) as NativeRuntimeLike

    const session = new AsmSession(fakeStepper, makeRuntime)
    expect(() => session.rewind()).toThrow('reset failed')
    expect(freeRuntime).toHaveBeenCalledTimes(1)

    session.free()
    session.free()
    expect(dispose).toHaveBeenCalledTimes(1)
    expect(() => session.step()).toThrow('disposed')
    expect(() => session.rewind()).toThrow('disposed')
    expect(() => session.raise()).toThrow('disposed')
  })
})

describe('BlinkPool', () => {
  /** A pool whose factory makes a new module each time it is called. */
  const poolOf = () => {
    const factory = vi.fn<BlinkFactory>(async () => ({}) as BlinkRawModule)
    const pool = new BlinkPool()
    pool.setFactory(factory)
    return { pool, factory }
  }

  it('gives a returned module to the next taker and makes no other', async () => {
    const { pool, factory } = poolOf()
    const first = await pool.acquire()
    pool.release(first)
    expect(await pool.acquire()).toBe(first)
    expect(factory).toHaveBeenCalledTimes(1)
  })

  it('makes a module for each taker while none is idle', async () => {
    const { pool, factory } = poolOf()
    const [a, b] = await Promise.all([pool.acquire(), pool.acquire()])
    expect(a).not.toBe(b)
    expect(factory).toHaveBeenCalledTimes(2)
  })

  // Two steppers on one module would share its C callback globals.
  it('gives a module returned twice to one taker alone', async () => {
    const { pool } = poolOf()
    const first = await pool.acquire()
    pool.release(first)
    pool.release(first)
    expect(await pool.acquire()).toBe(first)
    expect(await pool.acquire()).not.toBe(first)
  })
})
