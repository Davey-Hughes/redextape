import { beforeAll, describe, expect, it } from 'vitest'
import initPkg, { compile, type Session } from '../../../pkg/redextape_wasm.js'
import initMc, { machineCodeExecutable, NativeRuntime } from '../../../pkg-mc-x86-64/redextape_mc_wasm.js'
import type { Decoded } from '../../bindings/Decoded'
import type { McExecutable } from '../../bindings/McExecutable'
import { AsmStepper, type AsmWindow, type BlinkRawModule } from '../../src/asm-exec'
import { DEFAULT_ENCODING, EXAMPLES } from '../../src/examples'
import blinkenlibFactory from '../../vendor/blink/blinkenlib.js'

const LISTINGS = ['as-built', 'optimized'] as const

type ClifInputShape = {
  program: unknown
  ty: unknown
  caps: Record<string, bigint | number>
}

let sharedBlink: BlinkRawModule

beforeAll(async () => {
  await initPkg()
  await initMc()
  sharedBlink = (await blinkenlibFactory({
    noInitialRun: true,
    print: () => {},
    printErr: () => {},
  })) as BlinkRawModule
})

function compileProgram(src: string): { readonly input: ClifInputShape; readonly rxmValue: Decoded } {
  const { diagnostics, session } = compile(src, DEFAULT_ENCODING) as {
    diagnostics: unknown[]
    session: Session | null
  }
  if (session === null) {
    throw new Error(`compile failed for ${src}: ${JSON.stringify(diagnostics)}`)
  }
  try {
    const input = session.clifInput() as ClifInputShape | null
    if (input === null) throw new Error(`clifInput returned null for ${src}`)
    const rxmValue = session.rxmValue() as Decoded
    return { input, rxmValue }
  } finally {
    session.free()
  }
}

async function runStepperToStop(
  input: ClifInputShape,
  listing: (typeof LISTINGS)[number],
  options?: { maxStepsPerRun?: number; window?: AsmWindow; mutateExec?: (exec: McExecutable) => void },
) {
  const exec = machineCodeExecutable(input, listing) as McExecutable
  options?.mutateExec?.(exec)
  const runtime = new NativeRuntime(input, exec.safe_depth)
  let stepper: AsmStepper | null = null
  try {
    stepper = await AsmStepper.create(sharedBlink, exec, runtime, {
      ...(options?.maxStepsPerRun === undefined ? {} : { maxStepsPerRun: options.maxStepsPerRun }),
      ...(options?.window === undefined ? {} : { window: options.window }),
    })
    let stop = stepper.stop()
    while (stop.kind === 'running') {
      stop = stepper.step()
    }
    return { exec, stop, frame: stepper.frame() }
  } finally {
    if (stepper !== null) stepper.dispose()
    else runtime.free()
  }
}

describe('AsmStepper browser oracle (Chromium & Firefox)', () => {
  it('covers all 16 web examples at both as-built and optimized matching Session', async () => {
    expect(EXAMPLES).toHaveLength(16)
    for (const example of EXAMPLES) {
      const { input, rxmValue } = compileProgram(example.text)
      expect(rxmValue).toEqual({ Value: { text: example.value } })
      for (const listing of LISTINGS) {
        const { stop } = await runStepperToStop(input, listing)
        expect(stop.kind, `${example.id} (${listing})`).toBe('halted')
        if (stop.kind === 'halted') {
          expect(stop.outcome.kind, `${example.id} (${listing})`).toBe('Value')
          expect(stop.outcome.decoded, `${example.id} (${listing})`).toEqual(rxmValue)
          if (example.id === 'countdown') {
            expect(stop.outcome.heap.result, listing).toEqual({ shown: [4, 3, 2, 1], len: 4 })
          }
        }
      }
    }
  })

  it('tracks unmapped prologue, multi-instruction pc spans, and atomic rt_tick on sum-to (as-built)', async () => {
    const sumTo = EXAMPLES.find((e) => e.id === 'sum-to')
    expect(sumTo).toBeDefined()
    if (sumTo === undefined) return

    const { input } = compileProgram(sumTo.text)
    const exec = machineCodeExecutable(input, 'as-built') as McExecutable
    const runtime = new NativeRuntime(input, exec.safe_depth)
    let stepper: AsmStepper | null = null

    try {
      stepper = await AsmStepper.create(sharedBlink, exec, runtime)
      const step0 = stepper.frame()
      expect(step0.func).toBe(0)
      expect(step0.offset).toBe(0)
      expect(step0.pc).toBeNull()

      let sawUnmapped = step0.pc === null
      let sawMultiInstPcSpan = false
      let sawRtTick = false
      let tickNextOffset = -1
      let stop = stepper.stop()

      while (stop.kind === 'running') {
        const before = stepper.frame()
        stop = stepper.step()
        const after = stepper.frame()

        if (after.pc === null) sawUnmapped = true
        if (
          before.func === after.func &&
          before.pc !== null &&
          before.pc === after.pc &&
          after.offset > before.offset &&
          after.step === before.step + 1
        ) {
          sawMultiInstPcSpan = true
        }
        if (after.rtNote?.symbol === 'rt_tick') {
          sawRtTick = true
          tickNextOffset = after.offset
          expect(after.func).toBe(before.func)
          expect(exec.listing.rows[after.row]?.offset).toBe(0x0077)
        }
      }

      expect(sawUnmapped).toBe(true)
      expect(sawMultiInstPcSpan).toBe(true)
      expect(sawRtTick).toBe(true)
      expect(tickNextOffset).toBe(0x0077)
      expect(stop.kind).toBe('halted')
      if (stop.kind === 'halted') {
        expect(stop.outcome.decoded).toEqual({ Value: { text: '15' } })
      }
    } finally {
      if (stepper !== null) stepper.dispose()
      else runtime.free()
    }
  })

  it('Review Focus #1: decodes nested list [[1, 2], [3]] and marks all inner and outer cells', async () => {
    const { input, rxmValue } = compileProgram('[[1, 2], [3]]')
    expect(rxmValue).toEqual({ Value: { text: '[[1, 2], [3]]' } })

    for (const listing of LISTINGS) {
      const { stop } = await runStepperToStop(input, listing)
      expect(stop.kind, listing).toBe('halted')
      if (stop.kind === 'halted') {
        expect(stop.outcome.kind, listing).toBe('Value')
        expect(stop.outcome.decoded, listing).toEqual({ Value: { text: '[[1, 2], [3]]' } })
        expect(stop.outcome.heap.heap_len, listing).toBe(5)
        expect(stop.outcome.heap.result, listing).toEqual({ shown: [5, 4, 3, 2, 1], len: 5 })
      }
    }
  })

  it('Review Focus #2a: deep recursion trips RxmCap::Stack cleanly instead of Blink SIGSEGV', async () => {
    const deepSrc = 'fn dive(n) { if n == 0 { 0 } else { dive(n - 1) } }\ndive(5000)'
    const { input: deepInput } = compileProgram(deepSrc)
    const zeroWin: AsmWindow = { frames: 0, cells: 0, boxes: 0, result: 0 }
    const deepRes = await runStepperToStop(deepInput, 'as-built', { window: zeroWin })
    expect(deepRes.exec.safe_depth).toBeLessThan(deepInput.caps.stack ?? Number.MAX_SAFE_INTEGER)
    expect(deepRes.stop).toEqual({ kind: 'capped', cap: 'Stack', symbol: 'rt_enter' })
  })

  it('Review Focus #2b: fat-frame recursion shrinks safe_depth and trips RxmCap::Stack without SIGSEGV', async () => {
    const deepSrc = 'fn dive(n) { if n == 0 { 0 } else { dive(n - 1) } }\ndive(5000)'
    const { input: deepInput } = compileProgram(deepSrc)
    const deepSafeDepth = (machineCodeExecutable(deepInput, 'optimized') as McExecutable).safe_depth

    // 24 live locals exceeds x86-64 GPR count, forcing real stack-frame spills across the self-call.
    const count = 24
    const lets = Array.from({ length: count }, (_, i) => `let v${i} = n + ${i + 1};`).join(' ')
    const sum = Array.from({ length: count }, (_, i) => `v${i}`).join(' + ')
    const fatSrc = `fn fat(n) { if n == 0 { 0 } else { ${lets} fat(n - 1) + ${sum} } }\nfat(4000)`
    const { input: fatInput } = compileProgram(fatSrc)
    const zeroWin: AsmWindow = { frames: 0, cells: 0, boxes: 0, result: 0 }
    const fatRes = await runStepperToStop(fatInput, 'optimized', { window: zeroWin })
    expect(fatRes.exec.safe_depth).toBeLessThan(deepSafeDepth)
    expect(fatRes.stop).toEqual({ kind: 'capped', cap: 'Stack', symbol: 'rt_enter' })
  }, 60_000)

  it('Review Focus #3: pauses on rt_tick step cap and [continue]s via raiseStepCap to result 15', async () => {
    const sumTo = EXAMPLES.find((e) => e.id === 'sum-to')
    expect(sumTo).toBeDefined()
    if (sumTo === undefined) return

    const { input } = compileProgram(sumTo.text)
    const cappedInput: ClifInputShape = { ...input, caps: { ...input.caps, steps: 2 } }
    const exec = machineCodeExecutable(cappedInput, 'as-built') as McExecutable
    const runtime = new NativeRuntime(cappedInput, exec.safe_depth)
    let stepper: AsmStepper | null = null

    try {
      stepper = await AsmStepper.create(sharedBlink, exec, runtime)
      let stop = stepper.stop()
      while (stop.kind === 'running') {
        stop = stepper.step()
      }
      expect(stop).toEqual({ kind: 'capped', cap: 'Steps', symbol: 'rt_tick' })
      const paused = stepper.frame()
      expect(stepper.stepsCap).toBe(2)

      const resumed = stepper.raiseStepCap(100)
      expect(resumed).toEqual({ kind: 'running' })
      expect(stepper.stepsCap).toBe(100)
      expect(stepper.frame().step).toBe(paused.step)
      expect(stepper.frame().rtNote).toBeNull()

      const resumedStep = stepper.step()
      expect(resumedStep).toEqual({ kind: 'running' })
      expect(stepper.frame().step).toBe(paused.step + 1)
      expect(stepper.frame().offset).toBe(0x0077)
      expect(stepper.frame().rtNote).toEqual({ symbol: 'rt_tick', returnsWord: true, retVal: 0n })

      stop = resumedStep
      while (stop.kind === 'running') {
        stop = stepper.step()
      }
      expect(stop.kind).toBe('halted')
      if (stop.kind === 'halted') {
        expect(stop.outcome.decoded).toEqual({ Value: { text: '15' } })
      }
    } finally {
      if (stepper !== null) stepper.dispose()
      else runtime.free()
    }
  })

  it('Review Focus #4: surfaces head(nil) fault and countdown(4) Heap cap', async () => {
    const { input: faultInput } = compileProgram('head(nil)')
    for (const listing of LISTINGS) {
      const { stop } = await runStepperToStop(faultInput, listing)
      expect(stop, listing).toEqual({ kind: 'fault', message: 'head of empty list' })
    }

    const countdown = EXAMPLES.find((e) => e.id === 'countdown')
    expect(countdown).toBeDefined()
    if (countdown === undefined) return

    const { input: cdInput } = compileProgram(countdown.text)
    const heapCappedInput: ClifInputShape = { ...cdInput, caps: { ...cdInput.caps, heap: 2 } }
    const { stop: heapStop } = await runStepperToStop(heapCappedInput, 'as-built')
    expect(heapStop).toEqual({ kind: 'capped', cap: 'Heap', symbol: 'rt_cons' })
  })

  it('Review Focus #5: reports SIGILL with 0f0b on ud2 and error stop on maxStepsPerRun bound', async () => {
    const sumTo = EXAMPLES.find((e) => e.id === 'sum-to')
    expect(sumTo).toBeDefined()
    if (sumTo === undefined) return

    const { input } = compileProgram(sumTo.text)
    const { stop: illStop } = await runStepperToStop(input, 'as-built', {
      mutateExec: (exec) => {
        const main = exec.functions[0]
        if (main !== undefined) {
          main.bytes[0] = 0x0f
          main.bytes[1] = 0x0b
        }
      },
    })
    expect(illStop.kind).toBe('error')
    if (illStop.kind === 'error') {
      expect(illStop.message).toContain('SIGILL')
      expect(illStop.message).toContain('0f0b')
      expect(illStop.bytesHex.startsWith('0f0b')).toBe(true)
    }

    const exec = machineCodeExecutable(input, 'as-built') as McExecutable
    const runtime = new NativeRuntime(input, exec.safe_depth)
    let stepper: AsmStepper | null = null
    try {
      stepper = await AsmStepper.create(sharedBlink, exec, runtime, { maxStepsPerRun: 5 })
      for (let i = 0; i < 5; i += 1) {
        expect(stepper.step().kind).toBe('running')
      }
      const boundStop = stepper.step()
      expect(boundStop.kind).toBe('error')
      expect(stepper.stop().kind).toBe('error')
      if (boundStop.kind === 'error') {
        expect(boundStop.message).toMatch(/maxStepsPerRun|bound/i)
      }
    } finally {
      if (stepper !== null) stepper.dispose()
      else runtime.free()
    }
  })
})
