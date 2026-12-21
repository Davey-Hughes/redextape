import type { AsmHeapWindow } from '../bindings/AsmHeapWindow'
import type { Decoded } from '../bindings/Decoded'
import type { McListing } from '../bindings/McListing'
import { type AsmCallNote, type AsmStackFrame, REG_NAMES, type RegName } from './asm-exec'
import { n } from './format'
import { type HeapView, NAME_CH, type StackView, type ValuesView } from './machine-panels'
import { mcOffset } from './mc-view'
import type { ClifLoad, Listing, McTarget } from './protocol'
import { frames, heapView, resultFirst } from './rxm-view'

/**
 * Pure view-model builders and types for the `asm` machine-code stepping view, kept outside DOM and worker
 * modules so Node tests cover every register, stack, heap, and notice state directly.
 */

export type AsmEmitter = 'clif' | 'llvm'

export type AsmConfig = {
  readonly emitter: AsmEmitter
  readonly target: McTarget
  readonly listing: Listing
}

export const DEFAULT_ASM_CONFIG: AsmConfig = {
  emitter: 'clif',
  target: 'x86-64',
  listing: 'as-built',
}

export function asmConfigEqual(a: AsmConfig | null, b: AsmConfig | null): boolean {
  if (a === b) return true
  if (a === null || b === null) return false
  return a.emitter === b.emitter && a.target === b.target && a.listing === b.listing
}

export type AsmExecError = {
  readonly message: string
  readonly func: number | null
  readonly offset: number | null
  readonly bytesHex: string
}

export type AsmState = {
  readonly step: number
  readonly func: number
  readonly offset: number
  readonly next: number | null
  readonly followRow: number | null
  readonly pc: number | null
  readonly regs: Record<RegName, bigint>
  readonly flags: number
  readonly changedRegs: readonly RegName[]
  readonly depth: number
  readonly stack: readonly AsmStackFrame[]
  readonly heap: AsmHeapWindow
  readonly rtNote: AsmCallNote | null
  readonly returned: Decoded | null
  readonly fault: string | null
  readonly error: AsmExecError | null
}

export type AsmCompiled =
  | { readonly kind: 'listing'; readonly listing: McListing; readonly config: AsmConfig; readonly executable: boolean }
  | { readonly kind: 'error'; readonly error: string; readonly config: AsmConfig }

export type AsmNotice = {
  readonly key: string
  readonly text: string
  readonly retry: boolean
  readonly isError: boolean
}

export const ASM_COPY = {
  loading: 'Loading machine code…',
  failed: 'machine code could not be loaded.',
  retry: 'Retry',
  retryLabel: 'Retry loading machine code',
  arm64Notice: 'arm64 disassembly only — browser execution is x86-64 only for now.',
  llvmTooltip: 'LLVM machine code is not emitted in the browser yet.',
  x86Hint: 'Linux System V x86-64',
  arm64Hint: 'Linux ARM64',
} as const

/** Fixed `ch` width for register rows: `NAME_CH` (`4`) + 1 space + `0x` + 16 hex digits (`23`). */
export const ASM_VALUE_ROOM = NAME_CH + 1 + '0x0000000000000000'.length

export function formatHex64(value: bigint): string {
  return `0x${BigInt.asUintN(64, value).toString(16).padStart(16, '0')}`
}

export type AsmFlagChip = {
  readonly name: 'CF' | 'ZF' | 'SF' | 'OF'
  readonly set: boolean
  readonly changed: boolean
  readonly title: string
}

const FLAG_BITS: readonly { readonly name: AsmFlagChip['name']; readonly shift: number; readonly label: string }[] = [
  { name: 'CF', shift: 0, label: 'Carry flag' },
  { name: 'ZF', shift: 6, label: 'Zero flag' },
  { name: 'SF', shift: 7, label: 'Sign flag' },
  { name: 'OF', shift: 11, label: 'Overflow flag' },
]

const RT_GLOSS: Readonly<Record<string, string>> = {
  rt_enter: 'enter call frame',
  rt_leave: 'leave call frame',
  rt_tick: 'step count & cap check',
  rt_cons: 'allocate list cell',
  rt_head: 'read list head',
  rt_tail: 'read list tail',
  rt_is_empty: 'test empty list',
  rt_box: 'allocate box',
  rt_box_get: 'read box',
  rt_box_set: 'write box',
  rt_faulted: 'check latched fault',
  rt_div: 'divide, faulting on 0',
  rt_mod: 'remainder, faulting on 0',
  rt_fail: 'fault with a message',
  rt_trap: 'latch runtime fault',
}

export function formatFlags(flags: number): string {
  const bit = (shift: number) => ((flags & (1 << shift)) !== 0 ? 1 : 0)
  return `CF=${bit(0)} ZF=${bit(6)} SF=${bit(7)} OF=${bit(11)}`
}

export function asmFlags(flags: number, prevFlags: number | null = null): readonly AsmFlagChip[] {
  return FLAG_BITS.map(({ name, shift, label }) => {
    const set = (flags & (1 << shift)) !== 0
    const changed = prevFlags !== null && set !== ((prevFlags & (1 << shift)) !== 0)
    return { name, set, changed, title: `${label} (${name} = ${set ? 1 : 0})` }
  })
}

export function formatRtNote(note: AsmCallNote): string {
  return note.returnsWord && note.retVal !== null ? `${note.symbol}() → ${note.retVal}` : `${note.symbol}()`
}

export function formatRtTitle(symbol: string): string {
  const gloss = RT_GLOSS[symbol]
  return gloss === undefined ? 'redextape-native-rt runtime call' : `redextape-native-rt runtime call: ${gloss}`
}

export function asmValues(s: AsmState, result: boolean, showRipChange = false): ValuesView {
  const changed = new Set(s.changedRegs)
  const rows = resultFirst(
    REG_NAMES.map((reg) => {
      const isChanged = changed.has(reg) && (showRipChange || reg !== 'rip')
      return {
        name: reg,
        text: formatHex64(s.regs[reg]),
        changed: isChanged,
        unwritten: false,
        result: result && reg === 'rax',
        says: isChanged ? ['changed by the last instruction'] : [],
      }
    }),
  )
  return { rows, notes: [] }
}

export function asmStack(s: AsmState, l: McListing): StackView {
  if (s.next === null && s.returned !== null) {
    return { count: frames(0), frames: [], notes: [] }
  }
  const nested = s.stack.map((f) => {
    const fn = l.functions[f.func]
    return {
      callee: fn !== undefined ? `${fn.name} ${fn.label}` : f.label,
      ret: mcOffset(f.returnOffset),
      saved: `rbp ${formatHex64(f.callerRbp)}`,
    }
  })
  const mainFn = l.functions[0]
  const mainFrame = {
    callee: mainFn !== undefined ? `${mainFn.name} ${mainFn.label}` : '$main',
    ret: '',
    saved: '',
  }
  const hidden = s.depth - s.stack.length
  return {
    count: frames(s.depth + 1),
    frames: [...nested, mainFrame],
    notes: hidden > 0 ? [`+${n(hidden)} more`] : [],
  }
}

export function asmHeap(s: AsmState, result: boolean): HeapView {
  return heapView(s.heap, () => [], result ? s.heap.result : null)
}

/**
 * Notice shown instead of (or above) the listing, with frame execution errors taking precedence and
 * `rxmReason` yielding to the step bar when no compiled listing/error has arrived yet.
 */
export function asmNotice(
  load: ClifLoad,
  program: AsmCompiled | null,
  rxmReason: string,
  loadError: string | null,
  frameError: AsmExecError | null,
): AsmNotice | null {
  if (frameError !== null) {
    return { key: `error:${frameError.message}`, text: frameError.message, retry: false, isError: true }
  }
  if (program !== null && program.kind === 'error') {
    const text = `No machine code for this program: ${program.error}`
    return { key: `declined:${program.error}`, text, retry: false, isError: false }
  }
  if (program !== null && program.kind === 'listing') {
    return program.executable ? null : { key: 'arm64', text: ASM_COPY.arm64Notice, retry: false, isError: false }
  }
  if (rxmReason !== '') return null
  if (load === 'failed') {
    const text = loadError !== null && loadError !== '' ? `${ASM_COPY.failed} (${loadError})` : ASM_COPY.failed
    return { key: `failed:${text}`, text, retry: true, isError: false }
  }
  return { key: 'loading', text: ASM_COPY.loading, retry: false, isError: false }
}
