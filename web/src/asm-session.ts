/**
 * Adapter from `AsmStepper` to `Streams`' synchronous leg handle, kept outside `session-worker.ts` so the Node tier
 * covers every stop/result mapping and error-isolation branch directly.
 */
import type { AsmFrame, AsmStepper, AsmStop, NativeRuntimeLike } from './asm-exec'
import type { AsmState } from './asm-view'
import { EXTEND_STEPS, type RecordEnd, type RxmLeg, STEPPER_ABSENT } from './protocol'
import type { Decoded } from './types'

export type AsmHandle = {
  state(): AsmState
  step(): boolean
  end(): RecordEnd
  raise(): void
  rewind(): void
  part(): RxmLeg
  free(): void
}

/** Map `AsmStepper`'s current frame and stop into the UI frame snapshot `AsmState`. */
export function asmStateFrom(frame: AsmFrame, stop: AsmStop): AsmState {
  const canContinue = stop.kind === 'running' || (stop.kind === 'capped' && stop.cap === 'Steps')
  const halted = stop.kind === 'halted'
  return {
    step: frame.step,
    func: frame.func,
    offset: frame.offset,
    next: canContinue ? frame.row : null,
    followRow: frame.row,
    pc: frame.pc,
    regs: frame.regs,
    flags: frame.flags,
    changedRegs: frame.changedRegs,
    depth: frame.depth,
    stack: frame.stack,
    heap: halted ? stop.outcome.heap : frame.heap,
    rtNote: frame.rtNote,
    returned: halted && stop.outcome.kind === 'Value' ? stop.outcome.decoded : null,
    fault: stop.kind === 'fault' ? stop.message : halted && stop.outcome.kind === 'Fault' ? stop.outcome.fault : null,
    error:
      stop.kind === 'error'
        ? { message: stop.message, func: stop.func, offset: stop.offset, bytesHex: stop.bytesHex }
        : null,
  }
}

/** Map `AsmStop` to `RecordEnd`; only `Steps` maps to `'capped'` so `[continue]` never appears on hard caps. */
export function asmRecordEnd(stop: AsmStop): RecordEnd {
  if (stop.kind !== 'capped') return 'ended'
  switch (stop.cap) {
    case 'Stack':
      return 'stack-full'
    case 'Heap':
      return 'heap-full'
    case 'Mem':
      return 'memory-full'
    case 'Steps':
      return 'capped'
  }
}

/**
 * Readout leg summary for `frame` and `stop`. Emulator errors return `STEPPER_ABSENT` so guest/CPU failures stay in
 * `AsmPane` rather than appearing as program faults in the readout strip.
 */
export function asmLegResult(frame: AsmFrame, stop: AsmStop): RxmLeg {
  if (stop.kind === 'error') return STEPPER_ABSENT
  if (stop.kind === 'running') {
    return {
      status: { available: true, reason: '', run: 'Running', cap: null, total_steps: frame.step },
      value: 'Unfinished',
    }
  }
  if (stop.kind === 'capped') {
    return {
      status: { available: true, reason: '', run: 'Capped', cap: stop.cap, total_steps: frame.step },
      value: 'Unfinished',
    }
  }
  if (stop.kind === 'fault') {
    return {
      status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: frame.step },
      value: { Fault: { message: stop.message } },
    }
  }
  const { outcome } = stop
  if (outcome.kind === 'HitCap') {
    return {
      status: { available: true, reason: '', run: 'Capped', cap: outcome.cap, total_steps: frame.step },
      value: 'Unfinished',
    }
  }
  const value: Decoded =
    outcome.kind === 'Fault' ? { Fault: { message: outcome.fault ?? 'fault' } } : (outcome.decoded ?? 'Undecodable')
  return {
    status: { available: true, reason: '', run: 'Ended', cap: null, total_steps: frame.step },
    value,
  }
}

/** Synchronous `Streams` handle wrapping one `AsmStepper` and its `NativeRuntime` factory for rewind. */
export class AsmSession implements AsmHandle {
  readonly #stepper: AsmStepper
  readonly #makeRuntime: () => NativeRuntimeLike
  #freed = false
  #terminalOffset = 0

  constructor(stepper: AsmStepper, makeRuntime: () => NativeRuntimeLike) {
    this.#stepper = stepper
    this.#makeRuntime = makeRuntime
  }

  #frame(): AsmFrame {
    const frame = this.#stepper.frame()
    return this.#terminalOffset === 0 ? frame : { ...frame, step: frame.step + this.#terminalOffset }
  }

  state(): AsmState {
    return asmStateFrom(this.#frame(), this.#stepper.stop())
  }

  step(): boolean {
    if (this.#freed) throw new Error('AsmSession has been disposed')
    if (this.#stepper.stop().kind !== 'running') return false
    const next = this.#stepper.step()
    if (next.kind === 'capped') return false
    // `AsmStepper` leaves `#stepCount` unchanged on fault/error, so advance by 1 for the emitted diagnostic frame.
    if (next.kind === 'fault' || next.kind === 'error') this.#terminalOffset = 1
    return true
  }

  end(): RecordEnd {
    return asmRecordEnd(this.#stepper.stop())
  }

  raise(): void {
    if (this.#freed) throw new Error('AsmSession has been disposed')
    this.#stepper.raiseStepCapBy(EXTEND_STEPS)
  }

  rewind(): void {
    if (this.#freed) throw new Error('AsmSession has been disposed')
    const runtime = this.#makeRuntime()
    try {
      this.#stepper.reset(runtime)
      this.#terminalOffset = 0
    } catch (err) {
      // Free the freshly constructed runtime if reset failed before taking ownership (e.g. disposed stepper).
      try {
        runtime.free?.()
      } catch {
        /* Ignore cleanup errors after a failed rewind. */
      }
      throw err
    }
  }

  part(): RxmLeg {
    return asmLegResult(this.#frame(), this.#stepper.stop())
  }

  free(): void {
    if (this.#freed) return
    this.#freed = true
    this.#stepper.dispose()
  }
}
