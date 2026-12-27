import type { AsmDecodeOutcome } from '../bindings/AsmDecodeOutcome'
import type { AsmHeapWindow } from '../bindings/AsmHeapWindow'
import type { McCodeRange } from '../bindings/McCodeRange'
import type { McExecutable } from '../bindings/McExecutable'
import type { McRtImport } from '../bindings/McRtImport'
import type { RtCallOutcome } from '../bindings/RtCallOutcome'
import type { RxmCap } from '../bindings/RxmCap'

export const BASE_VADDR = 0x400000n
export const ENTRY_VADDR = 0x400f00n
export const HALT_VADDR = 0x400f05n
export const RUNTIME_HANDLE = 0x0000_0000_0050_0000n

const CODE_OFFSET = 0x1000
const EHDR_SIZE = 64
const PHDR_SIZE = 56
const FUNC_ALIGN = 256
const PAGE_ALIGN = 4096
const TRAMPOLINE_SLOT_SIZE = 16
const ENTRY_OFFSET = Number(ENTRY_VADDR - BASE_VADDR)
const HALT_OFFSET = Number(HALT_VADDR - BASE_VADDR)

const ELF_TYPE_EXEC = 2
const ELF_MACHINE_X86_64 = 62
const PT_LOAD = 1
const PF_R_X = 5

const SIGTRAP = 5
const SIGTRAP_CODE_STEP = 41
const SIGNAL_NAMES: Readonly<Record<number, string>> = {
  4: 'SIGILL',
  5: 'SIGTRAP',
  6: 'SIGABRT',
  7: 'SIGBUS',
  8: 'SIGFPE',
  11: 'SIGSEGV',
  24: 'SIGXCPU',
}

const CLSTRUCT_VERSION = 1
const CLSTRUCT_FIELD_COUNT = 30
const CLSTRUCT_INDEX = {
  version: 0,
  stackmem: 2,
  flags: 7,
  rip: 9,
  rsp: 10,
  rbp: 11,
  rsi: 12,
  rdi: 13,
  r8: 14,
  r9: 15,
  r10: 16,
  r11: 17,
  r12: 18,
  r13: 19,
  r14: 20,
  r15: 21,
  rax: 22,
  rbx: 23,
  rcx: 24,
  rdx: 25,
} as const

export const GPR_NAMES = [
  'rax',
  'rbx',
  'rcx',
  'rdx',
  'rsi',
  'rdi',
  'rbp',
  'rsp',
  'r8',
  'r9',
  'r10',
  'r11',
  'r12',
  'r13',
  'r14',
  'r15',
] as const

export const REG_NAMES = [...GPR_NAMES, 'rip'] as const

export type RegName = (typeof REG_NAMES)[number]

export type AsmWindow = {
  readonly frames: number
  readonly cells: number
  readonly boxes: number
  readonly result: number
}

export const DEFAULT_ASM_WINDOW: AsmWindow = { frames: 8, cells: 16, boxes: 16, result: 64 }
const DEFAULT_MAX_STEPS_PER_RUN = 10_000_000

export type AsmCallNote = {
  readonly symbol: string
  readonly returnsWord: boolean
  readonly retVal: bigint | null
}

export type AsmStackFrame = {
  readonly func: number
  readonly label: string
  readonly returnOffset: number
  /** Caller's `%rbp` observed on entry before the callee prologue executes `pushq %rbp`. */
  readonly callerRbp: bigint
}

export type AsmFrame = {
  readonly step: number
  readonly func: number
  readonly offset: number
  readonly row: number
  readonly pc: number | null
  readonly regs: Record<RegName, bigint>
  readonly flags: number
  readonly changedRegs: readonly RegName[]
  /** Total active call frames before truncation to `window.frames`. */
  readonly depth: number
  readonly stack: readonly AsmStackFrame[]
  readonly heap: AsmHeapWindow
  readonly rtNote: AsmCallNote | null
}

export type AsmStop =
  | { readonly kind: 'running' }
  | { readonly kind: 'halted'; readonly outcome: AsmDecodeOutcome }
  | { readonly kind: 'capped'; readonly cap: RxmCap; readonly symbol: string }
  | { readonly kind: 'fault'; readonly message: string }
  | {
      readonly kind: 'error'
      readonly message: string
      readonly func: number | null
      readonly offset: number | null
      readonly bytesHex: string
    }

export type BuiltElfFunction = {
  readonly index: number
  readonly id: number
  readonly name: string
  readonly label: string
  readonly vaddr: bigint
  readonly fileOffset: number
  readonly size: number
  readonly bytes: Uint8Array
  readonly ranges: readonly McCodeRange[]
  readonly rowByOffset: ReadonlyMap<number, number>
  readonly instLenByOffset: ReadonlyMap<number, number>
  readonly callRowOffsets: ReadonlySet<number>
  readonly retRowOffsets: ReadonlySet<number>
}

export type BuiltElfTrampoline = {
  readonly rt: McRtImport
  readonly vaddr: bigint
  readonly fileOffset: number
}

export type BuiltElf = {
  readonly bytes: Uint8Array
  readonly entry: bigint
  readonly halt: bigint
  readonly functions: readonly BuiltElfFunction[]
  readonly trampolines: readonly BuiltElfTrampoline[]
  readonly trampolineMap: ReadonlyMap<bigint, McRtImport>
}

export type RipLocation =
  | {
      readonly kind: 'func'
      readonly func: number
      readonly offset: number
      readonly row: number
      readonly pc: number | null
    }
  | { readonly kind: 'rt'; readonly rt: McRtImport }
  | { readonly kind: 'halt' }
  | { readonly kind: 'unknown' }

/** Structural interface matching `pkg-mc-x86-64`'s `NativeRuntime` export. */
export type NativeRuntimeLike = {
  call(rtIndex: number, arg0: bigint, arg1: bigint): RtCallOutcome
  raiseStepCap(newSteps: bigint): void
  heapWindow(maxCells: number, maxBoxes: number): AsmHeapWindow
  decodeResult(rawWord: bigint, maxCells: number, maxBoxes: number, maxResult: number): AsmDecodeOutcome
  free?: () => void
}

/**
 * Structural interface for an instantiated Emscripten `blinkenlib` module.
 * Pre-instantiated modules passed directly to `AsmStepper.create` must be created with `{ noInitialRun: true }`.
 */
export type BlinkRawModule = {
  readonly wasmExports: { readonly memory: WebAssembly.Memory }
  readonly FS: {
    writeFile(path: string, data: Uint8Array): void
    chmod(path: string, mode: number): void
    unlink(path: string): void
  }
  addFunction(func: (...args: number[]) => void, sig: string): number
  callMain(args: string[]): number
  _blinkenlib_starti(): void
  _blinkenlib_stepi(): void
  _blinkenlib_get_clstruct(): number
  _blinkenlib_get_argc_string(): number
  _blinkenlib_get_argv_string(): number
  _blinkenlib_get_progname_string(): number
}

export type BlinkFactory = (moduleArg?: Record<string, unknown>) => Promise<BlinkRawModule>
export type BlinkModule = BlinkRawModule | BlinkFactory

/** Instantiate a silent Emscripten Blink module ready for `AsmStepper.create`. */
export function instantiateBlink(factory: BlinkFactory): Promise<BlinkRawModule> {
  return factory({ noInitialRun: true, print: () => {}, printErr: () => {} })
}

/**
 * Pool of instantiated `BlinkRawModule`s so each concurrent x86-64 `AsmStepper` owns its own C callback globals
 * (`blinkBridges`) while single-leg runs and drop/re-ensure cycles reuse idle instances.
 */
export class BlinkPool {
  readonly #idle: BlinkRawModule[] = []
  #factory: BlinkFactory | null = null

  setFactory(factory: BlinkFactory): void {
    this.#factory = factory
  }

  async acquire(factory?: BlinkFactory): Promise<BlinkRawModule> {
    const reused = this.#idle.pop()
    if (reused !== undefined) return reused
    const fn = factory ?? this.#factory
    if (fn === null) throw new Error('BlinkPool has no factory configured')
    return await instantiateBlink(fn)
  }

  release(mod: BlinkRawModule): void {
    if (!this.#idle.includes(mod)) this.#idle.push(mod)
  }
}

export type AsmStepperOptions = {
  readonly maxStepsPerRun?: number
  readonly window?: AsmWindow
  readonly initialStepsCap?: number
}

type FuncLocation = Extract<RipLocation, { readonly kind: 'func' }>

type BlinkBridge = {
  onSignal: ((sig: number, code: number) => void) | null
  onExit: ((code: number) => void) | null
  owner: AsmStepper | null
}

// One callback pair is registered per Emscripten module because Blink's C globals hold a single pair of function pointers.
const blinkBridges = new WeakMap<BlinkRawModule, BlinkBridge>()

function alignUp(value: number, align: number): number {
  return (value + align - 1) & ~(align - 1)
}

/** Encode signed 32-bit PC-relative displacement `target - nextRip`, rejecting 32-bit overflow. */
export function pcRel32(target: bigint, nextRip: bigint): number {
  const disp = target - nextRip
  if (disp < -0x8000_0000n || disp > 0x7fff_ffffn) {
    throw new Error(`PC-relative displacement overflow: ${disp} does not fit in signed 32-bit integer`)
  }
  return Number(disp)
}

type MutableElfFunction = Omit<
  BuiltElfFunction,
  'rowByOffset' | 'instLenByOffset' | 'callRowOffsets' | 'retRowOffsets'
> & {
  readonly rowByOffset: Map<number, number>
  readonly instLenByOffset: Map<number, number>
  readonly callRowOffsets: Set<number>
  readonly retRowOffsets: Set<number>
}

function populateListingIndices(exec: McExecutable, functions: readonly MutableElfFunction[]): void {
  for (const [rowIdx, row] of exec.listing.rows.entries()) {
    if (row.kind !== 'Inst') continue
    const entry = functions[row.function]
    if (entry === undefined) continue
    entry.rowByOffset.set(row.offset, rowIdx)
    entry.instLenByOffset.set(row.offset, Math.floor(row.bytes.length / 2))
    if (row.text.startsWith('call')) entry.callRowOffsets.add(row.offset)
    if (row.text === 'retq') entry.retRowOffsets.add(row.offset)
  }
}

function writeElfHeader(elfBytes: Uint8Array, view: DataView, totalSize: number, mainVaddr: bigint): void {
  elfBytes.set([0x7f, 0x45, 0x4c, 0x46, 2, 1, 1, 0], 0)
  view.setUint16(16, ELF_TYPE_EXEC, true)
  view.setUint16(18, ELF_MACHINE_X86_64, true)
  view.setUint32(20, 1, true)
  view.setBigUint64(24, ENTRY_VADDR, true)
  view.setBigUint64(32, BigInt(EHDR_SIZE), true)
  view.setUint16(52, EHDR_SIZE, true)
  view.setUint16(54, PHDR_SIZE, true)
  view.setUint16(56, 1, true)

  // Single PT_LOAD segment covering the entire ELF image as R|X
  view.setUint32(EHDR_SIZE, PT_LOAD, true)
  view.setUint32(EHDR_SIZE + 4, PF_R_X, true)
  view.setBigUint64(EHDR_SIZE + 8, 0n, true)
  view.setBigUint64(EHDR_SIZE + 16, BASE_VADDR, true)
  view.setBigUint64(EHDR_SIZE + 24, BASE_VADDR, true)
  view.setBigUint64(EHDR_SIZE + 32, BigInt(totalSize), true)
  view.setBigUint64(EHDR_SIZE + 40, BigInt(totalSize), true)
  view.setBigUint64(EHDR_SIZE + 48, BigInt(PAGE_ALIGN), true)

  // Entry stub: `call $main; int3`
  elfBytes[ENTRY_OFFSET] = 0xe8
  view.setInt32(ENTRY_OFFSET + 1, pcRel32(mainVaddr, ENTRY_VADDR + 5n), true)
  elfBytes[HALT_OFFSET] = 0xcc
}

function patchFunctionRelocs(
  builtFn: BuiltElfFunction,
  relocs: McExecutable['functions'][number]['relocs'],
  targetById: ReadonlyMap<number, bigint>,
  view: DataView,
): void {
  for (const reloc of relocs) {
    const targetVaddr = targetById.get(reloc.callee)
    if (targetVaddr === undefined) {
      throw new Error(
        `buildFixtureElf: unknown callee id ${reloc.callee} in ${builtFn.name} at offset 0x${reloc.offset.toString(16)}`,
      )
    }
    if (reloc.absolute) {
      if (!Number.isInteger(reloc.offset) || reloc.offset < 0 || reloc.offset + 8 > builtFn.size) {
        throw new Error(
          `buildFixtureElf: Abs8 relocation out of bounds in ${builtFn.name} at offset ${reloc.offset} (size ${builtFn.size})`,
        )
      }
      view.setBigUint64(builtFn.fileOffset + reloc.offset, targetVaddr, true)
      continue
    }
    if (!Number.isInteger(reloc.offset) || reloc.offset < 1 || reloc.offset + 4 > builtFn.size) {
      throw new Error(
        `buildFixtureElf: PCRel4 relocation out of bounds in ${builtFn.name} at offset ${reloc.offset} (size ${builtFn.size})`,
      )
    }
    const opcode = builtFn.bytes[reloc.offset - 1]
    if (opcode !== 0xe8) {
      throw new Error(
        `buildFixtureElf: non-0xe8 opcode 0x${Number(opcode).toString(16)} before PCRel4 relocation in ${builtFn.name} at offset ${reloc.offset}`,
      )
    }
    const disp = pcRel32(targetVaddr, builtFn.vaddr + BigInt(reloc.offset) + 4n)
    view.setInt32(builtFn.fileOffset + reloc.offset, disp, true)
  }
}

/**
 * Pack `exec` into a static Linux x86-64 ELF64 binary with an entry call stub at `ENTRY_VADDR`,
 * 256-byte-aligned functions starting at `0x401000`, and `retq` runtime trampolines on the next page.
 */
export function buildFixtureElf(exec: McExecutable): BuiltElf {
  if (exec.functions[0] === undefined) {
    throw new Error('buildFixtureElf: McExecutable contains no functions ($main missing)')
  }

  const targetById = new Map<number, bigint>()
  const functions: MutableElfFunction[] = []
  const relocQueue: {
    readonly builtFn: BuiltElfFunction
    readonly relocs: McExecutable['functions'][number]['relocs']
  }[] = []
  let cursor = CODE_OFFSET

  for (const [k, fn] of exec.functions.entries()) {
    if (targetById.has(fn.id)) {
      throw new Error(`buildFixtureElf: duplicate callee id ${fn.id}`)
    }
    const fileOffset = cursor
    const vaddr = BASE_VADDR + BigInt(fileOffset)
    targetById.set(fn.id, vaddr)
    const builtFn: MutableElfFunction = {
      index: k,
      id: fn.id,
      name: fn.name,
      label: fn.label,
      vaddr,
      fileOffset,
      size: fn.bytes.length,
      bytes: Uint8Array.from(fn.bytes),
      ranges: [...fn.ranges].sort((a, b) => a.start - b.start),
      rowByOffset: new Map<number, number>(),
      instLenByOffset: new Map<number, number>(),
      callRowOffsets: new Set<number>(),
      retRowOffsets: new Set<number>(),
    }
    functions.push(builtFn)
    relocQueue.push({ builtFn, relocs: fn.relocs })
    cursor += alignUp(Math.max(1, fn.bytes.length), FUNC_ALIGN)
  }
  populateListingIndices(exec, functions)

  const rtBaseOffset = alignUp(cursor, PAGE_ALIGN)
  const trampolines: BuiltElfTrampoline[] = []
  const trampolineMap = new Map<bigint, McRtImport>()
  for (const [i, rt] of exec.rt_imports.entries()) {
    if (targetById.has(rt.index)) {
      throw new Error(`buildFixtureElf: colliding callee id ${rt.index} for ${rt.symbol}`)
    }
    const fileOffset = rtBaseOffset + i * TRAMPOLINE_SLOT_SIZE
    const vaddr = BASE_VADDR + BigInt(fileOffset)
    targetById.set(rt.index, vaddr)
    trampolines.push({ rt, vaddr, fileOffset })
    trampolineMap.set(vaddr, rt)
  }

  const totalSize = rtBaseOffset + Math.max(1, exec.rt_imports.length) * TRAMPOLINE_SLOT_SIZE
  const elfBytes = new Uint8Array(totalSize)
  const view = new DataView(elfBytes.buffer)
  writeElfHeader(elfBytes, view, totalSize, BASE_VADDR + BigInt(CODE_OFFSET))

  for (const { builtFn, relocs } of relocQueue) {
    elfBytes.set(builtFn.bytes, builtFn.fileOffset)
    patchFunctionRelocs(builtFn, relocs, targetById, view)
  }

  for (const slot of trampolines) {
    elfBytes[slot.fileOffset] = 0xc3
  }

  return {
    bytes: elfBytes,
    entry: ENTRY_VADDR,
    halt: HALT_VADDR,
    functions,
    trampolines,
    trampolineMap,
  }
}

function pcFromRanges(ranges: readonly McCodeRange[], offset: number): number | null {
  let lo = 0
  let hi = ranges.length - 1
  while (lo <= hi) {
    const mid = (lo + hi) >> 1
    const r = ranges[mid] as McCodeRange
    if (offset < r.start) hi = mid - 1
    else if (offset >= r.end) lo = mid + 1
    else return r.pc
  }
  return null
}

/** Resolve guest `rip` via `BuiltElf` tables and `McCodeRange` intervals (never disassembly text). */
export function resolveRip(elf: BuiltElf, rip: bigint): RipLocation {
  if (rip === elf.halt) return { kind: 'halt' }
  const rt = elf.trampolineMap.get(rip)
  if (rt !== undefined) return { kind: 'rt', rt }
  for (const fn of elf.functions) {
    if (rip >= fn.vaddr && rip < fn.vaddr + BigInt(fn.size)) {
      const offset = Number(rip - fn.vaddr)
      return {
        kind: 'func',
        func: fn.index,
        offset,
        row: fn.rowByOffset.get(offset) ?? -1,
        pc: pcFromRanges(fn.ranges, offset),
      }
    }
  }
  return { kind: 'unknown' }
}

/** Typed view over Blink's cross-language `clstruct` pointer table in WASM linear memory. */
export class BlinkMachineView {
  readonly #memory: WebAssembly.Memory
  readonly #structPtr: number
  #memView: DataView
  #structView: DataView

  constructor(memory: WebAssembly.Memory, structPtr: number) {
    this.#memory = memory
    this.#structPtr = structPtr
    this.#memView = new DataView(memory.buffer)
    this.#structView = new DataView(memory.buffer, structPtr, CLSTRUCT_FIELD_COUNT * 4)
    const version = this.#structView.getUint32(CLSTRUCT_INDEX.version * 4, true)
    if (version !== CLSTRUCT_VERSION) {
      throw new Error(`Blink clstruct version mismatch: expected ${CLSTRUCT_VERSION}, got ${version}`)
    }
  }

  #refreshViews(): void {
    // WASM memory growth detaches prior ArrayBuffers, so recreate DataViews whenever the buffer swaps.
    if (this.#memView.buffer !== this.#memory.buffer) {
      this.#memView = new DataView(this.#memory.buffer)
      this.#structView = new DataView(this.#memory.buffer, this.#structPtr, CLSTRUCT_FIELD_COUNT * 4)
    }
  }

  #ptr(index: number): number {
    this.#refreshViews()
    return this.#structView.getUint32(index * 4, true)
  }

  readReg(reg: RegName): bigint {
    const ptr = this.#ptr(CLSTRUCT_INDEX[reg])
    if (ptr === 0) throw new Error(`Blink clstruct pointer for ${reg} is null`)
    return this.#memView.getBigUint64(ptr, true)
  }

  writeReg(reg: RegName, value: bigint): void {
    const ptr = this.#ptr(CLSTRUCT_INDEX[reg])
    if (ptr === 0) throw new Error(`Blink clstruct pointer for ${reg} is null`)
    this.#memView.setBigUint64(ptr, BigInt.asUintN(64, value), true)
  }

  readAllRegs(): Record<RegName, bigint> {
    const regs = {} as Record<RegName, bigint>
    for (const name of REG_NAMES) {
      regs[name] = this.readReg(name)
    }
    return regs
  }

  readFlags(): number {
    const ptr = this.#ptr(CLSTRUCT_INDEX.flags)
    if (ptr === 0) throw new Error('Blink clstruct pointer for flags is null')
    return this.#memView.getUint32(ptr, true)
  }

  readStackTopU64(): bigint | null {
    const ptr = this.#ptr(CLSTRUCT_INDEX.stackmem)
    return ptr === 0 ? null : this.#memView.getBigUint64(ptr, true)
  }

  writeCString(ptr: number, value: string, maxLen = 200): void {
    if (ptr === 0) throw new Error('Blink C string pointer is null')
    if (!Number.isInteger(maxLen) || maxLen < 1) {
      throw new RangeError(`Blink C string maxLen must be >= 1, got ${maxLen}`)
    }
    this.#refreshViews()
    const bytes = new TextEncoder().encode(value)
    const count = Math.min(bytes.length, maxLen - 1)
    new Uint8Array(this.#memView.buffer, ptr, count + 1).set(bytes.subarray(0, count))
    this.#memView.setUint8(ptr + count, 0)
  }
}

/** Whether `ensureBlinkBridge` finished installing callbacks and running `callMain` on `mod`. */
export function hasBlinkBridge(mod: BlinkRawModule): boolean {
  return blinkBridges.has(mod)
}

function ensureBlinkBridge(mod: BlinkRawModule): BlinkBridge {
  const existing = blinkBridges.get(mod)
  if (existing !== undefined) return existing
  const bridge: BlinkBridge = { onSignal: null, onExit: null, owner: null }
  const sigPtr = mod.addFunction((sig, code) => bridge.onSignal?.(sig, code), 'vii')
  const exitPtr = mod.addFunction((code) => bridge.onExit?.(code), 'vi')
  mod.callMain([String(sigPtr), String(exitPtr)])
  blinkBridges.set(mod, bridge)
  return bridge
}

function diffGprRegs(prev: Record<RegName, bigint>, next: Record<RegName, bigint>): RegName[] {
  const changed: RegName[] = []
  for (const name of GPR_NAMES) {
    if (prev[name] !== next[name]) changed.push(name)
  }
  return changed
}

function snapshotStack(callStack: readonly AsmStackFrame[], maxFrames: number): AsmStackFrame[] {
  return maxFrames <= 0 ? [] : callStack.slice(-maxFrames).reverse()
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err)
}

function readBytesHex(exec: McExecutable, func: number, offset: number, widenForFault: boolean): string {
  const fn = exec.functions[func]
  if (fn === undefined || offset < 0 || offset >= fn.bytes.length) return ''
  let len = 8
  if (!widenForFault) {
    const row = exec.listing.rows.find((r) => r.kind === 'Inst' && r.function === func && r.offset === offset)
    if (row !== undefined && row.bytes.length > 0) {
      len = Math.floor(row.bytes.length / 2)
    }
  }
  const end = Math.min(fn.bytes.length, offset + len)
  let hex = ''
  for (let i = offset; i < end; i += 1) {
    hex += Number(fn.bytes[i]).toString(16).padStart(2, '0')
  }
  return hex
}

function formatSignal(sig: number, code: number): string {
  const name = SIGNAL_NAMES[sig] ?? `SIG(${sig})`
  return `Blink signal ${name} (code ${code})`
}

function loadElfAndEnterMain(
  mod: BlinkRawModule,
  bridge: BlinkBridge,
  view: BlinkMachineView,
  elf: BuiltElf,
  runtime: NativeRuntimeLike,
  window: AsmWindow,
): AsmFrame {
  let capturedSignal: { sig: number; code: number } | null = null
  let capturedExit: number | null = null
  bridge.onSignal = (sig, code) => {
    capturedSignal = { sig, code }
  }
  bridge.onExit = (code) => {
    capturedExit = code
  }

  try {
    mod.FS.unlink('/program')
  } catch {
    // Ignore missing `/program` on initial run.
  }

  mod.FS.writeFile('/program', elf.bytes)
  mod.FS.chmod('/program', 0o777)
  view.writeCString(mod._blinkenlib_get_progname_string(), '/program')
  view.writeCString(mod._blinkenlib_get_argc_string(), '/program')
  view.writeCString(mod._blinkenlib_get_argv_string(), '')

  mod._blinkenlib_starti()
  view.writeReg('rdi', RUNTIME_HANDLE)

  const entryRip = view.readReg('rip')
  if (entryRip !== ENTRY_VADDR) {
    throw new Error(`Blink entry RIP mismatch: expected 0x${ENTRY_VADDR.toString(16)}, got 0x${entryRip.toString(16)}`)
  }

  // Step past the synthetic `call $main` stub so step 0 starts at `$main` offset 0.
  capturedSignal = null
  capturedExit = null
  mod._blinkenlib_stepi()
  if (capturedExit !== null) {
    throw new Error(`Blink exited during entry stub with status ${capturedExit}`)
  }
  const sig = capturedSignal as { sig: number; code: number } | null
  if (sig === null || sig.sig !== SIGTRAP || sig.code !== SIGTRAP_CODE_STEP) {
    const desc = sig === null ? 'no signal' : formatSignal(sig.sig, sig.code)
    throw new Error(`Blink failed during entry stub: ${desc}`)
  }

  const startRip = view.readReg('rip')
  const startLoc = resolveRip(elf, startRip)
  if (startLoc.kind !== 'func' || startLoc.func !== 0 || startLoc.offset !== 0) {
    throw new Error(`entry stub landed at unexpected RIP 0x${startRip.toString(16)}`)
  }

  return {
    step: 0,
    func: startLoc.func,
    offset: startLoc.offset,
    row: startLoc.row,
    pc: startLoc.pc,
    regs: view.readAllRegs(),
    flags: view.readFlags(),
    changedRegs: [],
    depth: 0,
    stack: [],
    heap: runtime.heapWindow(window.cells, window.boxes),
    rtNote: null,
  }
}

/**
 * Instruction-level x86-64 stepper driving Blink WASM with atomic `rt_*` execution via `NativeRuntime`.
 */
export class AsmStepper {
  readonly #mod: BlinkRawModule
  readonly #bridge: BlinkBridge
  readonly #view: BlinkMachineView
  readonly #elf: BuiltElf
  readonly #exec: McExecutable
  readonly #maxStepsPerRun: number
  readonly #window: AsmWindow
  readonly #initialStepsCap: number | null
  readonly #callStack: AsmStackFrame[] = []

  #runtime: NativeRuntimeLike
  #stepCount = 0
  #rtTicksCompleted = 0
  #stepsCap: number | null
  #currentFrame: AsmFrame
  #currentStop: AsmStop = { kind: 'running' }
  #pausedCall: { readonly rt: McRtImport; readonly callerLoc: FuncLocation } | null = null
  #capturedSignal: { sig: number; code: number } | null = null
  #capturedExit: number | null = null
  #disposed = false

  private constructor(
    mod: BlinkRawModule,
    bridge: BlinkBridge,
    view: BlinkMachineView,
    elf: BuiltElf,
    exec: McExecutable,
    runtime: NativeRuntimeLike,
    maxStepsPerRun: number,
    window: AsmWindow,
    initialStepsCap: number | null,
    initialFrame: AsmFrame,
  ) {
    this.#mod = mod
    this.#bridge = bridge
    this.#view = view
    this.#elf = elf
    this.#exec = exec
    this.#runtime = runtime
    this.#maxStepsPerRun = maxStepsPerRun
    this.#window = window
    this.#initialStepsCap = initialStepsCap
    this.#stepsCap = initialStepsCap
    this.#currentFrame = initialFrame
    this.#bindBridge()
  }

  #bindBridge(): void {
    this.#bridge.owner = this
    this.#bridge.onSignal = (sig, code) => {
      this.#capturedSignal = { sig, code }
    }
    this.#bridge.onExit = (code) => {
      this.#capturedExit = code
    }
  }

  /**
   * Build the ELF64 image for `exec`, load it into `blinkModule`, step the entry stub into `$main`,
   * and return a stepper poised at step 0 (`$main+0x0000`).
   */
  static async create(
    blinkModule: BlinkModule,
    exec: McExecutable,
    runtime: NativeRuntimeLike,
    options?: AsmStepperOptions,
  ): Promise<AsmStepper> {
    if (options?.initialStepsCap !== undefined) {
      if (!Number.isSafeInteger(options.initialStepsCap) || options.initialStepsCap < 0) {
        throw new RangeError(`AsmStepper.create: invalid initialStepsCap ${options.initialStepsCap}`)
      }
    }
    const elf = buildFixtureElf(exec)
    const mod =
      typeof blinkModule === 'function'
        ? await blinkModule({ noInitialRun: true, print: () => {}, printErr: () => {} })
        : blinkModule
    const bridge = ensureBlinkBridge(mod)
    const view = new BlinkMachineView(mod.wasmExports.memory, mod._blinkenlib_get_clstruct())
    const window = options?.window ?? DEFAULT_ASM_WINDOW
    const maxStepsPerRun = options?.maxStepsPerRun ?? DEFAULT_MAX_STEPS_PER_RUN
    const initialStepsCap = options?.initialStepsCap ?? null

    try {
      const initialFrame = loadElfAndEnterMain(mod, bridge, view, elf, runtime, window)
      return new AsmStepper(
        mod,
        bridge,
        view,
        elf,
        exec,
        runtime,
        maxStepsPerRun,
        window,
        initialStepsCap,
        initialFrame,
      )
    } catch (err) {
      bridge.onSignal = null
      bridge.onExit = null
      bridge.owner = null
      try {
        mod.FS.unlink('/program')
      } catch {
        // Ignore cleanup failures during create rollback.
      }
      throw err
    }
  }

  /** Rewind to step 0 synchronously by reloading the ELF image with a fresh runtime. */
  reset(runtime: NativeRuntimeLike): void {
    if (this.#disposed) throw new Error('AsmStepper has been disposed')
    // `runtime` IS THE CALLER'S TO FREE IF THIS THROWS, and the stepper's, with its old one freed, only once it returns.
    const initialFrame = loadElfAndEnterMain(this.#mod, this.#bridge, this.#view, this.#elf, runtime, this.#window)
    const oldRuntime = this.#runtime
    this.#runtime = runtime
    this.#stepCount = 0
    this.#rtTicksCompleted = 0
    this.#stepsCap = this.#initialStepsCap
    this.#pausedCall = null
    this.#callStack.length = 0
    this.#disposed = false
    this.#capturedSignal = null
    this.#capturedExit = null
    this.#bindBridge()
    this.#currentFrame = initialFrame
    this.#currentStop = { kind: 'running' }
    if (oldRuntime !== runtime) oldRuntime.free?.()
  }

  frame(): AsmFrame {
    return this.#currentFrame
  }

  stop(): AsmStop {
    return this.#currentStop
  }

  get stepsCap(): number {
    return this.#stepsCap ?? this.#rtTicksCompleted
  }

  step(): AsmStop {
    if (this.#disposed) throw new Error('AsmStepper has been disposed')
    if (this.#bridge.owner !== this) throw new Error('Blink module is bound to a newer AsmStepper')
    if (this.#currentStop.kind !== 'running') return this.#currentStop
    if (this.#stepCount >= this.#maxStepsPerRun) {
      return this.#setErrorStop(
        `step safety bound maxStepsPerRun (${this.#maxStepsPerRun}) exceeded`,
        this.#currentFrame.func,
        this.#currentFrame.offset,
        false,
      )
    }

    if (this.#pausedCall !== null) {
      return this.#invokeRuntimeAtTrampoline(this.#pausedCall.rt, this.#pausedCall.callerLoc, this.#currentFrame)
    }

    const prevFrame = this.#currentFrame
    const beforeLoc: FuncLocation = {
      kind: 'func',
      func: prevFrame.func,
      offset: prevFrame.offset,
      row: prevFrame.row,
      pc: prevFrame.pc,
    }
    const beforeRsp = prevFrame.regs.rsp

    const stepErr = this.#stepBlinkOnce()
    if (stepErr !== null) {
      return this.#setErrorStop(stepErr, beforeLoc.func, beforeLoc.offset, true)
    }

    const afterRip = this.#view.readReg('rip')
    const afterLoc = resolveRip(this.#elf, afterRip)

    if (afterLoc.kind === 'rt') {
      return this.#invokeRuntimeAtTrampoline(afterLoc.rt, beforeLoc, prevFrame)
    }

    if (afterLoc.kind === 'halt') {
      const regs = this.#view.readAllRegs()
      const flags = this.#view.readFlags()
      const changedRegs = diffGprRegs(prevFrame.regs, regs)
      const outcome = this.#runtime.decodeResult(regs.rax, this.#window.cells, this.#window.boxes, this.#window.result)
      this.#stepCount += 1
      this.#currentFrame = {
        step: this.#stepCount,
        func: prevFrame.func,
        offset: prevFrame.offset,
        row: prevFrame.row,
        pc: prevFrame.pc,
        regs,
        flags,
        changedRegs,
        depth: this.#callStack.length,
        stack: snapshotStack(this.#callStack, this.#window.frames),
        heap: outcome.heap,
        rtNote: null,
      }
      this.#currentStop = { kind: 'halted', outcome }
      return this.#currentStop
    }

    if (afterLoc.kind === 'unknown') {
      return this.#setErrorStop(
        `unmapped instruction pointer 0x${afterRip.toString(16)}`,
        beforeLoc.func,
        beforeLoc.offset,
        false,
      )
    }

    const regs = this.#view.readAllRegs()
    const flags = this.#view.readFlags()
    this.#trackCallStack(beforeLoc, beforeRsp, afterLoc, regs)
    this.#stepCount += 1
    this.#currentFrame = {
      step: this.#stepCount,
      func: afterLoc.func,
      offset: afterLoc.offset,
      row: afterLoc.row,
      pc: afterLoc.pc,
      regs,
      flags,
      changedRegs: diffGprRegs(prevFrame.regs, regs),
      depth: this.#callStack.length,
      stack: snapshotStack(this.#callStack, this.#window.frames),
      heap: this.#runtime.heapWindow(this.#window.cells, this.#window.boxes),
      rtNote: null,
    }
    this.#currentStop = { kind: 'running' }
    return this.#currentStop
  }

  /** Lift a paused `Steps` cap without advancing the stepper; the next `step()` re-executes the paused call. */
  raiseStepCap(newSteps: number): AsmStop {
    if (this.#disposed) throw new Error('AsmStepper has been disposed')
    if (this.#bridge.owner !== this) throw new Error('Blink module is bound to a newer AsmStepper')
    if (!Number.isSafeInteger(newSteps) || newSteps < 0) {
      throw new RangeError(`AsmStepper.raiseStepCap: invalid step cap ${newSteps}`)
    }
    if (this.#currentStop.kind !== 'capped' || this.#currentStop.cap !== 'Steps' || this.#pausedCall === null) {
      return this.#currentStop
    }
    this.#stepsCap = newSteps
    this.#runtime.raiseStepCap(BigInt(newSteps))
    this.#currentStop = { kind: 'running' }
    return this.#currentStop
  }

  /** Lift a paused `Steps` cap by `extra` ticks above `stepsCap`. */
  raiseStepCapBy(extra: number): AsmStop {
    if (!Number.isSafeInteger(extra) || extra < 0) {
      throw new RangeError(`AsmStepper.raiseStepCapBy: invalid step increment ${extra}`)
    }
    return this.raiseStepCap(this.stepsCap + extra)
  }

  dispose(): void {
    if (this.#disposed) return
    this.#disposed = true
    if (this.#bridge.owner === this) {
      this.#bridge.onSignal = null
      this.#bridge.onExit = null
      this.#bridge.owner = null
      try {
        this.#mod.FS.unlink('/program')
      } catch {
        // Ignore if `/program` was already removed.
      }
    }
    this.#runtime.free?.()
  }

  #stepBlinkOnce(): string | null {
    this.#capturedSignal = null
    this.#capturedExit = null
    try {
      this.#mod._blinkenlib_stepi()
    } catch (err) {
      return `Blink execution error: ${errorMessage(err)}`
    }
    if (this.#capturedExit !== null) {
      return `unexpected guest exit (${this.#capturedExit})`
    }
    const sig = this.#capturedSignal as { sig: number; code: number } | null
    if (sig === null) {
      return 'Blink stepi completed without signal'
    }
    if (sig.sig !== SIGTRAP || sig.code !== SIGTRAP_CODE_STEP) {
      return formatSignal(sig.sig, sig.code)
    }
    return null
  }

  #invokeRuntimeAtTrampoline(rt: McRtImport, callerLoc: FuncLocation, prevFrame: AsmFrame): AsmStop {
    const rdi = this.#view.readReg('rdi')
    if (rdi !== RUNTIME_HANDLE) {
      return this.#setErrorStop(
        `ABI handle mismatch calling ${rt.symbol}: expected 0x${RUNTIME_HANDLE.toString(16)}, got 0x${rdi.toString(16)}`,
        callerLoc.func,
        callerLoc.offset,
        false,
      )
    }
    const rsi = this.#view.readReg('rsi')
    const rdx = this.#view.readReg('rdx')

    let res: RtCallOutcome
    try {
      res = this.#runtime.call(rt.index, rsi, rdx)
    } catch (err) {
      return this.#setErrorStop(
        `runtime call ${rt.symbol} failed: ${errorMessage(err)}`,
        callerLoc.func,
        callerLoc.offset,
        false,
      )
    }

    if (res.tripped !== null) {
      if (res.tripped === 'Steps') {
        this.#stepsCap ??= this.#rtTicksCompleted
      }
      this.#pausedCall = { rt, callerLoc }
      this.#currentFrame = {
        ...prevFrame,
        func: callerLoc.func,
        offset: callerLoc.offset,
        row: callerLoc.row,
        pc: callerLoc.pc,
        depth: this.#callStack.length,
        stack: snapshotStack(this.#callStack, this.#window.frames),
        heap: this.#runtime.heapWindow(this.#window.cells, this.#window.boxes),
        rtNote: null,
      }
      this.#currentStop = { kind: 'capped', cap: res.tripped, symbol: rt.symbol }
      return this.#currentStop
    }

    if (res.fault !== null) {
      this.#pausedCall = null
      this.#currentFrame = {
        ...prevFrame,
        func: callerLoc.func,
        offset: callerLoc.offset,
        row: callerLoc.row,
        pc: callerLoc.pc,
        depth: this.#callStack.length,
        stack: snapshotStack(this.#callStack, this.#window.frames),
        heap: this.#runtime.heapWindow(this.#window.cells, this.#window.boxes),
        rtNote: null,
      }
      this.#currentStop = { kind: 'fault', message: res.fault }
      return this.#currentStop
    }

    if (rt.symbol === 'rt_tick') {
      this.#rtTicksCompleted += 1
    }

    const retVal = res.returns_word ? (BigInt(res.value_hi >>> 0) << 32n) | BigInt(res.value_lo >>> 0) : null
    if (retVal !== null) {
      this.#view.writeReg('rax', retVal)
    }

    const retErr = this.#stepBlinkOnce()
    if (retErr !== null) {
      return this.#setErrorStop(retErr, callerLoc.func, callerLoc.offset, true)
    }

    this.#pausedCall = null

    const afterRetRip = this.#view.readReg('rip')
    const afterRetLoc = resolveRip(this.#elf, afterRetRip)
    if (afterRetLoc.kind !== 'func') {
      return this.#setErrorStop(
        `runtime trampoline for ${rt.symbol} returned to unmapped address 0x${afterRetRip.toString(16)}`,
        callerLoc.func,
        callerLoc.offset,
        false,
      )
    }

    const regs = this.#view.readAllRegs()
    const flags = this.#view.readFlags()
    this.#stepCount += 1
    this.#currentFrame = {
      step: this.#stepCount,
      func: afterRetLoc.func,
      offset: afterRetLoc.offset,
      row: afterRetLoc.row,
      pc: afterRetLoc.pc,
      regs,
      flags,
      changedRegs: diffGprRegs(prevFrame.regs, regs),
      depth: this.#callStack.length,
      stack: snapshotStack(this.#callStack, this.#window.frames),
      heap: this.#runtime.heapWindow(this.#window.cells, this.#window.boxes),
      rtNote: { symbol: rt.symbol, returnsWord: res.returns_word, retVal },
    }
    this.#currentStop = { kind: 'running' }
    return this.#currentStop
  }

  #trackCallStack(
    beforeLoc: FuncLocation,
    beforeRsp: bigint,
    afterLoc: FuncLocation,
    afterRegs: Record<RegName, bigint>,
  ): void {
    const callerFn = this.#elf.functions[beforeLoc.func] as BuiltElfFunction
    const isCall =
      afterLoc.offset === 0 &&
      afterRegs.rsp === beforeRsp - 8n &&
      (callerFn.bytes[beforeLoc.offset] === 0xe8 || callerFn.callRowOffsets.has(beforeLoc.offset))
    if (isCall) {
      const instLen = callerFn.instLenByOffset.get(beforeLoc.offset) ?? 5
      let returnOffset = beforeLoc.offset + instLen
      const retAddr = this.#view.readStackTopU64()
      if (retAddr !== null) {
        const retLoc = resolveRip(this.#elf, retAddr)
        if (retLoc.kind === 'func' && retLoc.func === callerFn.index) {
          returnOffset = retLoc.offset
        }
      }
      const calleeFn = this.#elf.functions[afterLoc.func] as BuiltElfFunction
      this.#callStack.push({
        func: afterLoc.func,
        label: calleeFn.label,
        returnOffset,
        callerRbp: afterRegs.rbp,
      })
      return
    }
    const isRet =
      afterRegs.rsp === beforeRsp + 8n &&
      (callerFn.bytes[beforeLoc.offset] === 0xc3 || callerFn.retRowOffsets.has(beforeLoc.offset))
    if (isRet && this.#callStack.length > 0) {
      this.#callStack.pop()
    }
  }

  #setErrorStop(reason: string, func: number, offset: number, widenForFault: boolean): AsmStop {
    const bytesHex = readBytesHex(this.#exec, func, offset, widenForFault)
    const fn = this.#exec.functions[func]
    const where = fn !== undefined ? ` at ${fn.name} (${fn.label})+0x${offset.toString(16).padStart(4, '0')}` : ''
    const bytesTag = bytesHex !== '' ? ` [${bytesHex}]` : ''
    this.#currentStop = {
      kind: 'error',
      message: `${reason}${where}${bytesTag}`,
      func,
      offset,
      bytesHex,
    }
    return this.#currentStop
  }
}
