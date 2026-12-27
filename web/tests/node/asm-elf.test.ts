import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { compile, initSync as initPkg, type Session } from '../../../pkg/redextape_wasm.js'
import { initSync as initMc, machineCodeExecutable, NativeRuntime } from '../../../pkg-mc-x86-64/redextape_mc_wasm.js'
import type { McExecutable } from '../../bindings/McExecutable'
import type { McRtImport } from '../../bindings/McRtImport'
import {
  AsmStepper,
  BASE_VADDR,
  type BlinkFactory,
  BlinkMachineView,
  type BlinkRawModule,
  buildFixtureElf,
  ENTRY_VADDR,
  HALT_VADDR,
  type NativeRuntimeLike,
  pcRel32,
  RUNTIME_HANDLE,
  resolveRip,
} from '../../src/asm-exec'
import { AsmSession } from '../../src/asm-session'
import blinkenlibFactory from '../../vendor/blink/blinkenlib.js'

const ROOT = new URL('../../../', import.meta.url)
const read = (path: string): Buffer => readFileSync(fileURLToPath(new URL(path, ROOT)))
const SUM_TO = read('web/src/examples/sum-to.rxt').toString('utf8')
const BLINK_WASM = read('web/vendor/blink/blinkenlib.wasm')

beforeAll(() => {
  initPkg({ module: read('pkg/redextape_wasm_bg.wasm') })
  initMc({ module: read('pkg-mc-x86-64/redextape_mc_wasm_bg.wasm') })
})

/** Instantiate Blink in Node using the vendored WASM bytes without fetching over HTTP. */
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

function compiled(src: string): Session {
  const { session } = compile(src, 'unary') as { session: Session | null }
  if (session === null) throw new Error(`failed to compile ${src}`)
  return session
}

function sampleRtImports(): McRtImport[] {
  return [
    { index: 0, name: 'u0:0', symbol: 'rt_cons', word_params: 2, returns_word: true },
    { index: 1, name: 'u0:1', symbol: 'rt_head', word_params: 1, returns_word: true },
  ]
}

function syntheticExec(overrides?: Partial<McExecutable>): McExecutable {
  const rt_imports = overrides?.rt_imports ?? sampleRtImports()
  const base: McExecutable = {
    listing: {
      target: 'x86-64',
      functions: [
        { name: 'u0:2', label: '$main', size: 18, first_row: 0 },
        { name: 'u0:3', label: 'helper.0', size: 6, first_row: 4 },
      ],
      rows: [
        { kind: 'Function', function: 0, offset: 0, bytes: '', pc: null, text: '', intel: null, callee: null },
        {
          kind: 'Inst',
          function: 0,
          offset: 0,
          bytes: '48b80000000000000000',
          pc: 1,
          text: 'movabsq $0, %rax',
          intel: 'mov rax, 0',
          callee: 'u0:1 rt_head',
        },
        {
          kind: 'Inst',
          function: 0,
          offset: 10,
          bytes: 'e800000000',
          pc: 99,
          text: 'callq helper.0',
          intel: 'call helper.0',
          callee: 'u0:3 helper.0',
        },
        { kind: 'Inst', function: 0, offset: 15, bytes: 'c3', pc: null, text: 'retq', intel: 'ret', callee: null },
        { kind: 'Blank', function: 1, offset: 0, bytes: '', pc: null, text: '', intel: null, callee: null },
        { kind: 'Function', function: 1, offset: 0, bytes: '', pc: null, text: '', intel: null, callee: null },
        {
          kind: 'Inst',
          function: 1,
          offset: 0,
          bytes: 'e800000000',
          pc: 3,
          text: 'callq $main',
          intel: 'call $main',
          callee: 'u0:2 $main',
        },
        { kind: 'Inst', function: 1, offset: 5, bytes: 'c3', pc: null, text: 'retq', intel: 'ret', callee: null },
      ],
    },
    functions: [
      {
        index: 0,
        id: 2,
        name: 'u0:2',
        label: '$main',
        // movabsq $0, %rax (10B) + call rel32 (5B) + retq (1B) + 2B nop pad = 18B
        bytes: [0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xe8, 0, 0, 0, 0, 0xc3, 0x90, 0x90],
        ranges: [
          { start: 0, end: 10, pc: 1 },
          { start: 10, end: 16, pc: 2 },
        ],
        relocs: [
          { offset: 2, callee: 1, absolute: true },
          { offset: 11, callee: 3, absolute: false },
        ],
      },
      {
        index: 1,
        id: 3,
        name: 'u0:3',
        label: 'helper.0',
        bytes: [0xe8, 0, 0, 0, 0, 0xc3],
        ranges: [{ start: 0, end: 5, pc: 3 }],
        relocs: [{ offset: 1, callee: 2, absolute: false }],
      },
    ],
    rt_imports,
    safe_depth: 64,
    ...overrides,
  }
  return base
}

const CLSTRUCT_OFFSETS = {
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

const ALL_REG_SLOTS = [
  CLSTRUCT_OFFSETS.rax,
  CLSTRUCT_OFFSETS.rbx,
  CLSTRUCT_OFFSETS.rcx,
  CLSTRUCT_OFFSETS.rdx,
  CLSTRUCT_OFFSETS.rsi,
  CLSTRUCT_OFFSETS.rdi,
  CLSTRUCT_OFFSETS.rbp,
  CLSTRUCT_OFFSETS.rsp,
  CLSTRUCT_OFFSETS.r8,
  CLSTRUCT_OFFSETS.r9,
  CLSTRUCT_OFFSETS.r10,
  CLSTRUCT_OFFSETS.r11,
  CLSTRUCT_OFFSETS.r12,
  CLSTRUCT_OFFSETS.r13,
  CLSTRUCT_OFFSETS.r14,
  CLSTRUCT_OFFSETS.r15,
  CLSTRUCT_OFFSETS.rip,
] as const

function setupClstructMemory(options?: { version?: number; nullSlots?: readonly number[]; stackmemPtr?: number }): {
  memory: WebAssembly.Memory
  structPtr: number
  regAddr: (slot: number) => number
  stringBufPtr: number
} {
  const memory = new WebAssembly.Memory({ initial: 1, maximum: 4 })
  const structPtr = 64
  const dataBase = 256
  const view = new DataView(memory.buffer)
  view.setUint32(structPtr + CLSTRUCT_OFFSETS.version * 4, options?.version ?? 1, true)
  const nulls = new Set(options?.nullSlots ?? [])

  for (const [idx, slot] of ALL_REG_SLOTS.entries()) {
    view.setUint32(structPtr + slot * 4, nulls.has(slot) ? 0 : dataBase + idx * 8, true)
  }
  const flagsPtr = dataBase + ALL_REG_SLOTS.length * 8
  view.setUint32(structPtr + CLSTRUCT_OFFSETS.flags * 4, nulls.has(CLSTRUCT_OFFSETS.flags) ? 0 : flagsPtr, true)
  const stackmemPtr = options?.stackmemPtr ?? flagsPtr + 8
  view.setUint32(structPtr + CLSTRUCT_OFFSETS.stackmem * 4, stackmemPtr, true)

  return {
    memory,
    structPtr,
    regAddr: (slot) => dataBase + ALL_REG_SLOTS.indexOf(slot as (typeof ALL_REG_SLOTS)[number]) * 8,
    stringBufPtr: flagsPtr + 64,
  }
}

type MockBlinkHooks = {
  onStarti?: (view: BlinkMachineView, mem: WebAssembly.Memory) => void
  onStepi?: (
    stepCall: number,
    view: BlinkMachineView,
    emitSignal: (sig: number, code: number) => void,
    emitExit: (code: number) => void,
  ) => void
  onUnlink?: (path: string, callCount: number) => void
}

function createMockBlink(hooks: MockBlinkHooks): {
  mod: BlinkRawModule
  files: Map<string, Uint8Array>
  unlinkCalls: number
} {
  const { memory, structPtr, stringBufPtr } = setupClstructMemory()
  const view = new BlinkMachineView(memory, structPtr)
  const files = new Map<string, Uint8Array>()
  const callbacks = new Map<number, (...args: number[]) => void>()
  let nextFnPtr = 1
  let signalPtr = 0
  let exitPtr = 0
  let stepCount = 0
  let unlinkCalls = 0

  const mod: BlinkRawModule = {
    wasmExports: { memory },
    FS: {
      writeFile(path, data) {
        files.set(path, data)
      },
      chmod() {},
      unlink(path) {
        unlinkCalls += 1
        hooks.onUnlink?.(path, unlinkCalls)
        files.delete(path)
      },
    },
    addFunction(func) {
      const ptr = nextFnPtr
      nextFnPtr += 1
      callbacks.set(ptr, func)
      return ptr
    },
    callMain(args) {
      signalPtr = Number(args[0])
      exitPtr = Number(args[1])
      return 0
    },
    _blinkenlib_starti() {
      view.writeReg('rip', ENTRY_VADDR)
      view.writeReg('rsp', 0x7000_0000n)
      view.writeReg('rbp', 0x7000_0080n)
      hooks.onStarti?.(view, memory)
    },
    _blinkenlib_stepi() {
      stepCount += 1
      const emitSignal = (sig: number, code: number) => callbacks.get(signalPtr)?.(sig, code)
      const emitExit = (code: number) => callbacks.get(exitPtr)?.(code)
      if (hooks.onStepi) {
        hooks.onStepi(stepCount, view, emitSignal, emitExit)
        return
      }
      view.writeReg('rip', BASE_VADDR + 0x1000n)
      emitSignal(5, 41)
    },
    _blinkenlib_get_clstruct: () => structPtr,
    _blinkenlib_get_progname_string: () => stringBufPtr,
    _blinkenlib_get_argc_string: () => stringBufPtr + 64,
    _blinkenlib_get_argv_string: () => stringBufPtr + 128,
  }

  return {
    mod,
    files,
    get unlinkCalls() {
      return unlinkCalls
    },
  }
}

function noopRuntime(): NativeRuntimeLike {
  return {
    call: () => ({ returns_word: true, value_lo: 0, value_hi: 0, tripped: null, fault: null }),
    raiseStepCap: () => {},
    heapWindow: () => ({ heap_len: 0, cells: [], box_len: 0, boxes: [], result: null }),
    decodeResult: () => ({
      kind: 'Value',
      decoded: { Value: { text: '0' } },
      fault: null,
      cap: null,
      heap: { heap_len: 0, cells: [], box_len: 0, boxes: [], result: null },
    }),
  }
}

describe('buildFixtureElf and resolveRip', () => {
  it('emits valid ELF64 header, PT_LOAD PF_R|PF_X, entry stub, and retq trampolines', () => {
    const exec = syntheticExec()
    const elf = buildFixtureElf(exec)
    const view = new DataView(elf.bytes.buffer, elf.bytes.byteOffset, elf.bytes.byteLength)

    expect(BASE_VADDR).toBe(0x400000n)
    expect(ENTRY_VADDR).toBe(0x400f00n)
    expect(HALT_VADDR).toBe(0x400f05n)
    expect(RUNTIME_HANDLE).toBe(0x0000_0000_0050_0000n)

    // ELF64 magic + identification
    expect(Array.from(elf.bytes.slice(0, 7))).toEqual([0x7f, 0x45, 0x4c, 0x46, 2, 1, 1])
    expect(view.getUint16(16, true)).toBe(2) // ET_EXEC
    expect(view.getUint16(18, true)).toBe(62) // EM_X86_64
    expect(view.getBigUint64(24, true)).toBe(ENTRY_VADDR)
    expect(view.getBigUint64(32, true)).toBe(64n) // e_phoff
    expect(view.getUint16(54, true)).toBe(56) // e_phentsize
    expect(view.getUint16(56, true)).toBe(1) // e_phnum

    // PT_LOAD header
    expect(view.getUint32(64, true)).toBe(1) // PT_LOAD
    expect(view.getUint32(68, true)).toBe(5) // PF_R | PF_X
    expect(view.getBigUint64(72, true)).toBe(0n) // p_offset
    expect(view.getBigUint64(80, true)).toBe(BASE_VADDR) // p_vaddr
    expect(view.getBigUint64(96, true)).toBe(BigInt(elf.bytes.length)) // p_filesz
    expect(view.getBigUint64(104, true)).toBe(BigInt(elf.bytes.length)) // p_memsz

    // Entry stub: call $main; int3
    const entryOff = Number(ENTRY_VADDR - BASE_VADDR)
    expect(elf.bytes[entryOff]).toBe(0xe8)
    const mainTarget = elf.functions[0]?.vaddr ?? 0n
    expect(view.getInt32(entryOff + 1, true)).toBe(Number(mainTarget - HALT_VADDR))
    expect(elf.bytes[Number(HALT_VADDR - BASE_VADDR)]).toBe(0xcc)

    // Every runtime trampoline slot starts with retq (0xc3)
    expect(elf.trampolines).toHaveLength(2)
    for (const slot of elf.trampolines) {
      expect(elf.bytes[slot.fileOffset]).toBe(0xc3)
      expect(slot.vaddr).toBe(BASE_VADDR + BigInt(slot.fileOffset))
    }
  })

  it('patches Abs8 to trampoline address and X86CallPCRel4 forward & backward', () => {
    const exec = syntheticExec()
    const elf = buildFixtureElf(exec)
    const view = new DataView(elf.bytes.buffer, elf.bytes.byteOffset, elf.bytes.byteLength)

    const f0 = elf.functions[0]
    const f1 = elf.functions[1]
    const rt1 = elf.trampolines[1]
    expect(f0).toBeDefined()
    expect(f1).toBeDefined()
    expect(rt1).toBeDefined()
    if (!f0 || !f1 || !rt1) return

    const f0FileOff = Number(f0.vaddr - BASE_VADDR)
    const f1FileOff = Number(f1.vaddr - BASE_VADDR)

    // Abs8 at offset 2 -> rt_head trampoline address
    expect(view.getBigUint64(f0FileOff + 2, true)).toBe(rt1.vaddr)

    // Forward X86CallPCRel4 at offset 11 in f0 -> f1
    const wantFwd = Number(f1.vaddr - (f0.vaddr + 11n + 4n))
    expect(view.getInt32(f0FileOff + 11, true)).toBe(wantFwd)

    // Backward X86CallPCRel4 at offset 1 in f1 -> f0
    const wantBack = Number(f0.vaddr - (f1.vaddr + 1n + 4n))
    expect(wantBack).toBeLessThan(0)
    expect(view.getInt32(f1FileOff + 1, true)).toBe(wantBack)
  })

  it('rejects empty functions, duplicate/colliding callee ids, invalid relocations, and skips stray listing rows', () => {
    // Empty functions array
    expect(() => buildFixtureElf(syntheticExec({ functions: [] }))).toThrow(/no functions/i)

    // Duplicate function callee id
    const dupFn = syntheticExec()
    const secondFn = dupFn.functions[1]
    if (secondFn) secondFn.id = 2
    expect(() => buildFixtureElf(dupFn)).toThrow(/duplicate callee id 2/i)

    // Runtime import colliding with function id
    const collideFnRt = syntheticExec({
      rt_imports: [{ index: 2, name: 'u0:2', symbol: 'rt_tick', word_params: 0, returns_word: true }],
    })
    expect(() => buildFixtureElf(collideFnRt)).toThrow(/colliding callee id 2/i)

    // Duplicate runtime import indices
    const dupRt = syntheticExec({
      rt_imports: [
        { index: 0, name: 'u0:0', symbol: 'rt_cons', word_params: 2, returns_word: true },
        { index: 0, name: 'u0:0', symbol: 'rt_head', word_params: 1, returns_word: true },
      ],
    })
    expect(() => buildFixtureElf(dupRt)).toThrow(/colliding callee id 0/i)

    // Unknown callee id
    const badCallee = syntheticExec()
    badCallee.functions[0]?.relocs.push({ offset: 2, callee: 999, absolute: true })
    expect(() => buildFixtureElf(badCallee)).toThrow(/callee/i)

    // Non-0xe8 opcode before non-absolute relocation
    const badOpcode = syntheticExec()
    const f0 = badOpcode.functions[0]
    if (f0) f0.bytes[10] = 0x90
    expect(() => buildFixtureElf(badOpcode)).toThrow(/0xe8/)

    // Non-integer and negative Abs8 offsets + out-of-bounds tail
    for (const badOffset of [1.5, -1, 2]) {
      const oobAbs = syntheticExec({
        functions: [
          {
            index: 0,
            id: 2,
            name: 'u0:2',
            label: '$main',
            bytes: [0x48, 0xb8, 0, 0, 0, 0],
            ranges: [],
            relocs: [{ offset: badOffset, callee: 0, absolute: true }],
          },
        ],
      })
      expect(() => buildFixtureElf(oobAbs)).toThrow(/out of bounds/i)
    }

    // Non-integer, 0, and truncated PCRel4 offsets
    for (const badOffset of [1.5, 0]) {
      const oobRel = syntheticExec({
        functions: [
          {
            index: 0,
            id: 2,
            name: 'u0:2',
            label: '$main',
            bytes: [0xe8, 0, 0, 0, 0],
            ranges: [],
            relocs: [{ offset: badOffset, callee: 2, absolute: false }],
          },
        ],
      })
      expect(() => buildFixtureElf(oobRel)).toThrow(/out of bounds/i)
    }

    const oobRelEnd = syntheticExec({
      functions: [
        {
          index: 0,
          id: 2,
          name: 'u0:2',
          label: '$main',
          bytes: [0xe8, 0, 0, 0],
          ranges: [],
          relocs: [{ offset: 1, callee: 2, absolute: false }],
        },
      ],
    })
    expect(() => buildFixtureElf(oobRelEnd)).toThrow(/out of bounds/i)

    // Out-of-range listing row function index is ignored safely
    const strayRowExec = syntheticExec()
    strayRowExec.listing.rows.push({
      kind: 'Inst',
      function: 99,
      offset: 0,
      bytes: '90',
      pc: null,
      text: 'nop',
      intel: 'nop',
      callee: null,
    })
    expect(buildFixtureElf(strayRowExec).functions).toHaveLength(2)

    // Signed 32-bit displacement bounds
    expect(pcRel32(0x7fff_ffffn, 0n)).toBe(0x7fff_ffff)
    expect(pcRel32(-0x8000_0000n, 0n)).toBe(-0x8000_0000)
    expect(() => pcRel32(0x8000_0000n, 0n)).toThrow(/overflow|32-bit/i)
    expect(() => pcRel32(-0x8000_0001n, 0n)).toThrow(/overflow|32-bit/i)
  })

  it('resolves RIP via ranges (not row strings), trampolines, HALT_VADDR, and unknown regions', () => {
    const exec = syntheticExec()
    const elf = buildFixtureElf(exec)
    const f0 = elf.functions[0]
    const rt0 = elf.trampolines[0]
    expect(f0 && rt0).toBeTruthy()
    if (!f0 || !rt0) return

    // Row at offset 10 intentionally says pc: 99, while ranges says pc: 2 for [10, 16)
    expect(resolveRip(elf, f0.vaddr + 10n)).toEqual({
      kind: 'func',
      func: 0,
      offset: 10,
      row: 2,
      pc: 2,
    })
    // Mid-range byte resolves pc via ranges even without its own Inst row
    expect(resolveRip(elf, f0.vaddr + 12n)).toEqual({
      kind: 'func',
      func: 0,
      offset: 12,
      row: -1,
      pc: 2,
    })
    // Unmapped tail bytes inside function have pc: null
    expect(resolveRip(elf, f0.vaddr + 16n)).toEqual({
      kind: 'func',
      func: 0,
      offset: 16,
      row: -1,
      pc: null,
    })
    // Runtime trampoline exact start vs mid-slot
    expect(resolveRip(elf, rt0.vaddr)).toEqual({ kind: 'rt', rt: rt0.rt })
    expect(resolveRip(elf, rt0.vaddr + 1n)).toEqual({ kind: 'unknown' })
    // Halt address and unmapped padding
    expect(resolveRip(elf, HALT_VADDR)).toEqual({ kind: 'halt' })
    expect(resolveRip(elf, ENTRY_VADDR)).toEqual({ kind: 'unknown' })
    expect(resolveRip(elf, f0.vaddr + 100n)).toEqual({ kind: 'unknown' })
    expect(resolveRip(elf, 0n)).toEqual({ kind: 'unknown' })
  })
})

describe('BlinkMachineView', () => {
  it('enforces clstruct version, null pointers, C-string bounds, and WASM memory.grow buffer refresh', () => {
    const badVer = setupClstructMemory({ version: 2 })
    expect(() => new BlinkMachineView(badVer.memory, badVer.structPtr)).toThrow(/version mismatch/i)

    const nullRax = setupClstructMemory({ nullSlots: [CLSTRUCT_OFFSETS.rax] })
    const nullRaxView = new BlinkMachineView(nullRax.memory, nullRax.structPtr)
    expect(() => nullRaxView.readReg('rax')).toThrow(/rax is null/)
    expect(() => nullRaxView.writeReg('rax', 1n)).toThrow(/rax is null/)

    const nullFlags = setupClstructMemory({ nullSlots: [CLSTRUCT_OFFSETS.flags], stackmemPtr: 0 })
    const nullFlagsView = new BlinkMachineView(nullFlags.memory, nullFlags.structPtr)
    expect(() => nullFlagsView.readFlags()).toThrow(/flags is null/)
    expect(nullFlagsView.readStackTopU64()).toBeNull()

    const { memory, structPtr, stringBufPtr } = setupClstructMemory()
    const view = new BlinkMachineView(memory, structPtr)
    expect(() => view.writeCString(0, 'abc')).toThrow(/pointer is null/)
    for (const badLen of [0, -5, 1.5, Number.NaN]) {
      expect(() => view.writeCString(stringBufPtr, 'abc', badLen)).toThrow(RangeError)
    }

    // Truncation leaves room for NUL byte
    view.writeCString(stringBufPtr, 'abcdef', 4)
    expect(Array.from(new Uint8Array(memory.buffer, stringBufPtr, 4))).toEqual([0x61, 0x62, 0x63, 0])

    // Growing WASM linear memory detaches the previous ArrayBuffer; #refreshViews must rebind DataViews
    view.writeReg('rdi', 0x1234_5678_9abc_def0n)
    memory.grow(1)
    expect(view.readReg('rdi')).toBe(0x1234_5678_9abc_def0n)
    view.writeReg('rsi', 42n)
    expect(view.readReg('rsi')).toBe(42n)
  })
})

describe('AsmStepper with real Blink and NativeRuntime', () => {
  it('executes sum-to atomically with stack tracking (callerRbp & depth), rtNote, and decoded result 15', async () => {
    const input = compiled(SUM_TO).clifInput()
    const exec = machineCodeExecutable(input, 'as-built') as McExecutable
    const runtime = new NativeRuntime(input, exec.safe_depth)
    const stepper = await AsmStepper.create(nodeBlinkFactory, exec, runtime)

    try {
      const f0 = stepper.frame()
      expect(f0.step).toBe(0)
      expect(f0.func).toBe(0)
      expect(f0.offset).toBe(0)
      expect(f0.pc).toBeNull()
      expect(f0.regs.rdi).toBe(RUNTIME_HANDLE)
      expect(f0.depth).toBe(0)
      expect(f0.stack).toEqual([])
      expect(f0.changedRegs).toEqual([])

      let sawSumToFrame = false
      let sawRtTickNote = false
      let sawTestqZeroFlag = false
      let tickNextOffset = -1
      let stop = stepper.stop()
      while (stop.kind === 'running') {
        const before = stepper.frame()
        stop = stepper.step()
        const after = stepper.frame()
        expect(after.changedRegs).not.toContain('rip')
        expect(after.depth).toBeGreaterThanOrEqual(after.stack.length)
        const sumFrame = after.stack.find((frame) => frame.func === 1 && frame.label === 'sum_to.0')
        if (sumFrame !== undefined) {
          if (!sawSumToFrame) {
            expect(sumFrame.callerRbp).toBe(before.regs.rbp)
          }
          sawSumToFrame = true
        }
        if (before.rtNote?.symbol === 'rt_tick' && before.offset === 0x0077) {
          sawTestqZeroFlag = (after.flags & 0x40) === 0x40
        }
        if (after.rtNote?.symbol === 'rt_tick') {
          sawRtTickNote = true
          tickNextOffset = after.offset
          expect(after.rtNote.returnsWord).toBe(true)
          expect(after.rtNote.retVal).toBe(0n)
          expect(after.func).toBe(before.func)
          expect(after.offset).toBeGreaterThan(before.offset)
        }
      }

      expect(sawSumToFrame).toBe(true)
      expect(sawRtTickNote).toBe(true)
      expect(sawTestqZeroFlag).toBe(true)
      expect(tickNextOffset).toBe(0x0077)
      expect(stop.kind).toBe('halted')
      if (stop.kind === 'halted') {
        expect(stop.outcome.kind).toBe('Value')
        expect(stop.outcome.decoded).toEqual({ Value: { text: '15' } })
      }
      expect(stepper.frame().depth).toBe(0)
      expect(stepper.frame().stack).toEqual([])
    } finally {
      stepper.dispose()
    }
  })

  it('tracks full depth when stack snapshot is truncated by window.frames', async () => {
    const nestedInput = compiled('fn leaf(x) { x + 1 } fn mid(x) { leaf(x) } mid(4)').clifInput()
    const exec = machineCodeExecutable(nestedInput, 'as-built') as McExecutable
    const stepper = await AsmStepper.create(nodeBlinkFactory, exec, new NativeRuntime(nestedInput, exec.safe_depth), {
      window: { frames: 1, cells: 8, boxes: 8, result: 8 },
    })

    try {
      let maxDepth = 0
      let sawTruncated = false
      let stop = stepper.stop()
      while (stop.kind === 'running') {
        stop = stepper.step()
        const frame = stepper.frame()
        if (frame.depth > maxDepth) maxDepth = frame.depth
        if (frame.depth >= 2) {
          expect(frame.stack).toHaveLength(1)
          sawTruncated = true
        }
      }
      expect(maxDepth).toBeGreaterThanOrEqual(2)
      expect(sawTruncated).toBe(true)
      expect(stop.kind).toBe('halted')
    } finally {
      stepper.dispose()
    }
  })

  it('pauses at tripping rt_tick callq, lifts cap without advancing, and resumes on next step()', async () => {
    const input = compiled(SUM_TO).clifInput() as {
      program: unknown
      ty: unknown
      caps: Record<string, bigint | number>
    }
    const cappedInput = { ...input, caps: { ...input.caps, steps: 1 } }
    const exec = machineCodeExecutable(cappedInput, 'as-built') as McExecutable
    const runtime = new NativeRuntime(cappedInput, exec.safe_depth)
    const stepper = await AsmStepper.create(nodeBlinkFactory, exec, runtime, { initialStepsCap: 1 })

    try {
      expect(stepper.stepsCap).toBe(1)
      let stop = stepper.stop()
      while (stop.kind === 'running') stop = stepper.step()

      expect(stop).toEqual({ kind: 'capped', cap: 'Steps', symbol: 'rt_tick' })
      const paused = stepper.frame()
      expect(paused.func).toBe(1) // inside sum_to.0 at the callq *%rcx row
      const pausedRow = exec.listing.rows[paused.row]
      expect(pausedRow?.callee).toContain('rt_tick')
      expect(stepper.stepsCap).toBe(1)

      // Raising with 0 extra keeps the cap at 1; raiseStepCap returns running, and the next step() re-trips
      expect(stepper.raiseStepCapBy(0)).toEqual({ kind: 'running' })
      expect(stepper.frame().step).toBe(paused.step)
      expect(stepper.step()).toEqual({ kind: 'capped', cap: 'Steps', symbol: 'rt_tick' })

      // Raising by 1 advances past tick 2 and stops at tick 3
      expect(stepper.raiseStepCapBy(1)).toEqual({ kind: 'running' })
      expect(stepper.stepsCap).toBe(2)
      expect(stepper.frame().step).toBe(paused.step)
      expect(stepper.frame().rtNote).toBeNull()

      const resumedStep = stepper.step()
      expect(resumedStep).toEqual({ kind: 'running' })
      const afterResume = stepper.frame()
      expect(afterResume.step).toBe(paused.step + 1)
      expect(afterResume.offset).toBe(0x0077)
      expect(afterResume.rtNote).toEqual({ symbol: 'rt_tick', returnsWord: true, retVal: 0n })

      // Advance until the 2-tick cap trips again, then raiseStepCap(100) to finish
      stop = resumedStep
      while (stop.kind === 'running') stop = stepper.step()
      expect(stop).toEqual({ kind: 'capped', cap: 'Steps', symbol: 'rt_tick' })

      const lifted = stepper.raiseStepCap(100)
      expect(lifted).toEqual({ kind: 'running' })
      expect(stepper.stepsCap).toBe(100)
      expect(stepper.step()).toEqual({ kind: 'running' })

      // Calling raiseStepCap while already running is a no-op returning 'running'
      expect(stepper.raiseStepCap(200)).toEqual({ kind: 'running' })

      let end = stepper.stop()
      while (end.kind === 'running') end = stepper.step()
      expect(end.kind).toBe('halted')
      if (end.kind === 'halted') {
        expect(end.outcome.decoded).toEqual({ Value: { text: '15' } })
      }
      // Post-halt step() and raiseStepCap() return the halted stop idempotently
      expect(stepper.step()).toBe(end)
      expect(stepper.raiseStepCap(300)).toBe(end)
    } finally {
      stepper.dispose()
    }
  })

  it('surfaces runtime faults, SIGILL on ud2, maxStepsPerRun bound, and idempotent dispose', async () => {
    // Runtime fault on head(tail([1]))
    const faultInput = compiled('head(tail([1]))').clifInput()
    const faultExec = machineCodeExecutable(faultInput, 'as-built') as McExecutable
    const faultRt = new NativeRuntime(faultInput, faultExec.safe_depth)
    const faultStepper = await AsmStepper.create(nodeBlinkFactory, faultExec, faultRt)
    let faultStop = faultStepper.stop()
    while (faultStop.kind === 'running') faultStop = faultStepper.step()
    expect(faultStop).toEqual({ kind: 'fault', message: 'head of empty list' })
    faultStepper.dispose()

    // Illegal opcode (ud2 = 0f 0b)
    const input = compiled(SUM_TO).clifInput()
    const illExec = machineCodeExecutable(input, 'as-built') as McExecutable
    const mainFn = illExec.functions[0]
    if (mainFn) {
      mainFn.bytes[0] = 0x0f
      mainFn.bytes[1] = 0x0b
    }
    const illStepper = await AsmStepper.create(nodeBlinkFactory, illExec, new NativeRuntime(input, illExec.safe_depth))
    const illStop = illStepper.step()
    expect(illStop.kind).toBe('error')
    if (illStop.kind === 'error') {
      expect(illStop.func).toBe(0)
      expect(illStop.offset).toBe(0)
      expect(illStop.bytesHex.startsWith('0f0b')).toBe(true)
      expect(illStop.message).toContain('SIGILL')
      expect(illStop.message).toContain('0f0b')
    }
    illStepper.dispose()

    // maxStepsPerRun safety bound + idempotent dispose
    const exec = machineCodeExecutable(input, 'as-built') as McExecutable
    const freeSpy = vi.fn()
    const rt = new NativeRuntime(input, exec.safe_depth)
    const wrappedRt: NativeRuntimeLike = {
      call: (idx: number, a0: bigint, a1: bigint) => rt.call(idx, a0, a1),
      raiseStepCap: (n: bigint) => rt.raiseStepCap(n),
      heapWindow: (c: number, b: number) => rt.heapWindow(c, b),
      decodeResult: (w: bigint, c: number, b: number, r: number) => rt.decodeResult(w, c, b, r),
      free: () => {
        freeSpy()
        rt.free()
      },
    }
    const bounded = await AsmStepper.create(nodeBlinkFactory, exec, wrappedRt, { maxStepsPerRun: 5 })
    for (let i = 0; i < 5; i += 1) {
      expect(bounded.step().kind).toBe('running')
    }
    const boundStop = bounded.step()
    expect(boundStop.kind).toBe('error')
    if (boundStop.kind === 'error') {
      expect(boundStop.func).toBe(0)
      expect(boundStop.message).toMatch(/step|bound|limit/i)
    }
    bounded.dispose()
    bounded.dispose()
    expect(freeSpy).toHaveBeenCalledTimes(1)
  })

  it('reuses one instantiated Blink module across runs and keeps Stack/Heap caps terminal', async () => {
    const sharedBlink = await nodeBlinkFactory()

    // Reuse sharedBlink on optimized sum-to
    const sumInput = compiled(SUM_TO).clifInput()
    const optExec = machineCodeExecutable(sumInput, 'optimized') as McExecutable
    const optStepper = await AsmStepper.create(sharedBlink, optExec, new NativeRuntime(sumInput, optExec.safe_depth))
    let optStop = optStepper.stop()
    while (optStop.kind === 'running') optStop = optStepper.step()
    expect(optStop.kind).toBe('halted')
    if (optStop.kind === 'halted') expect(optStop.outcome.decoded).toEqual({ Value: { text: '15' } })
    optStepper.dispose()

    // Terminal Heap cap on cons (raiseStepCap stays capped)
    const listInput = compiled('[1, 2, 3]').clifInput() as {
      program: unknown
      ty: unknown
      caps: Record<string, bigint | number>
    }
    const heapInput = { ...listInput, caps: { ...listInput.caps, heap: 1 } }
    const heapExec = machineCodeExecutable(heapInput, 'as-built') as McExecutable
    const heapStepper = await AsmStepper.create(
      sharedBlink,
      heapExec,
      new NativeRuntime(heapInput, heapExec.safe_depth),
    )
    let heapStop = heapStepper.stop()
    while (heapStop.kind === 'running') heapStop = heapStepper.step()
    expect(heapStop).toEqual({ kind: 'capped', cap: 'Heap', symbol: 'rt_cons' })
    expect(heapStepper.raiseStepCap(1000)).toEqual({ kind: 'capped', cap: 'Heap', symbol: 'rt_cons' })
    heapStepper.dispose()

    // Terminal Stack cap on recursion (raiseStepCap stays capped)
    const recInput = compiled('fn down(n) { if n == 0 { 0 } else { down(n - 1) } } down(10)').clifInput() as {
      program: unknown
      ty: unknown
      caps: Record<string, bigint | number>
    }
    const stackInput = { ...recInput, caps: { ...recInput.caps, stack: 2 } }
    const stackExec = machineCodeExecutable(stackInput, 'as-built') as McExecutable
    const stackStepper = await AsmStepper.create(
      sharedBlink,
      stackExec,
      new NativeRuntime(stackInput, stackExec.safe_depth),
    )
    let stackStop = stackStepper.stop()
    while (stackStop.kind === 'running') stackStop = stackStepper.step()
    expect(stackStop).toEqual({ kind: 'capped', cap: 'Stack', symbol: 'rt_enter' })
    expect(stackStepper.raiseStepCap(1000)).toEqual({ kind: 'capped', cap: 'Stack', symbol: 'rt_enter' })
    stackStepper.dispose()
  })

  it('rejects ABI handle mismatch, runtime call errors, and jumps to unmapped RIP', async () => {
    const sharedBlink = await nodeBlinkFactory()
    const input = compiled('1').clifInput()
    const baseRt = new NativeRuntime(input, 16)

    // 1. Clobber %rdi = 0 before calling rt_tick (index 7): movabsq $0, %rax; xor %edi, %edi; callq *%rax; retq
    const abiExec = syntheticExec({
      rt_imports: [{ index: 7, name: 'u0:7', symbol: 'rt_tick', word_params: 0, returns_word: true }],
      functions: [
        {
          index: 0,
          id: 11,
          name: 'u0:11',
          label: '$main',
          bytes: [0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0x31, 0xff, 0xff, 0xd0, 0xc3],
          ranges: [],
          relocs: [{ offset: 2, callee: 7, absolute: true }],
        },
      ],
    })
    const abiStepper = await AsmStepper.create(sharedBlink, abiExec, baseRt)
    expect(abiStepper.step().kind).toBe('running') // movabsq
    expect(abiStepper.step().kind).toBe('running') // xor %edi, %edi
    const abiStop = abiStepper.step() // callq *%rax -> ABI mismatch
    expect(abiStop.kind).toBe('error')
    if (abiStop.kind === 'error') {
      expect(abiStop.message).toContain('ABI handle mismatch')
      expect(abiStop.func).toBe(0)
      expect(abiStop.offset).toBe(12)
    }
    abiStepper.dispose()

    // 2. Unknown runtime import error thrown by runtime.call
    const rtErrExec = syntheticExec({
      rt_imports: [{ index: 99, name: 'u0:99', symbol: 'rt_bogus', word_params: 0, returns_word: false }],
      functions: [
        {
          index: 0,
          id: 11,
          name: 'u0:11',
          label: '$main',
          bytes: [0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xd0, 0xc3],
          ranges: [],
          relocs: [{ offset: 2, callee: 99, absolute: true }],
        },
      ],
    })
    const rtErrStepper = await AsmStepper.create(sharedBlink, rtErrExec, new NativeRuntime(input, 16))
    expect(rtErrStepper.step().kind).toBe('running') // movabsq
    const rtErrStop = rtErrStepper.step() // callq *%rax -> unknown index 99
    expect(rtErrStop.kind).toBe('error')
    if (rtErrStop.kind === 'error') {
      expect(rtErrStop.message).toContain('rt_bogus')
    }
    rtErrStepper.dispose()

    // 3. Jump to unmapped RIP 0x405000: mov $0x405000, %eax; jmpq *%rax
    const unmappedExec = syntheticExec({
      rt_imports: [],
      functions: [
        {
          index: 0,
          id: 11,
          name: 'u0:11',
          label: '$main',
          bytes: [0xb8, 0x00, 0x50, 0x40, 0x00, 0xff, 0xe0],
          ranges: [],
          relocs: [],
        },
      ],
    })
    const unmappedStepper = await AsmStepper.create(sharedBlink, unmappedExec, new NativeRuntime(input, 16))
    expect(unmappedStepper.step().kind).toBe('running') // mov $0x405000, %eax
    const unmappedStop = unmappedStepper.step() // jmpq *%rax
    expect(unmappedStop.kind).toBe('error')
    if (unmappedStop.kind === 'error') {
      expect(unmappedStop.message).toContain('0x405000')
    }
    unmappedStepper.dispose()
  })
})

describe('AsmStepper defensive guards and Blink error paths', () => {
  it('validates create() entry stub checks and rolls back /program on failure', async () => {
    const exec = syntheticExec()

    // Invalid initialStepsCap
    for (const badCap of [-1, 1.5, Number.NaN]) {
      await expect(
        AsmStepper.create(createMockBlink({}).mod, exec, noopRuntime(), { initialStepsCap: badCap }),
      ).rejects.toThrow(RangeError)
    }

    // Factory invocation passes print/printErr callbacks
    const factoryMod = createMockBlink({})
    const factoryStepper = await AsmStepper.create(
      async (arg) => {
        ;(arg?.print as ((s: string) => void) | undefined)?.('out')
        ;(arg?.printErr as ((s: string) => void) | undefined)?.('err')
        return factoryMod.mod
      },
      exec,
      noopRuntime(),
    )
    factoryStepper.dispose()

    // 1. Entry RIP mismatch after _blinkenlib_starti()
    const badEntry = createMockBlink({
      onStarti(view) {
        view.writeReg('rip', 0x1234n)
      },
    })
    await expect(AsmStepper.create(badEntry.mod, exec, noopRuntime())).rejects.toThrow(/entry RIP mismatch/i)
    expect(badEntry.files.has('/program')).toBe(false)

    // 2. Guest exit during entry stub
    const exitEntry = createMockBlink({
      onStepi(_step, _view, _sig, emitExit) {
        emitExit(42)
      },
    })
    await expect(AsmStepper.create(exitEntry.mod, exec, noopRuntime())).rejects.toThrow(/exited during entry stub.*42/i)

    // 3. No signal during entry stub
    const noSigEntry = createMockBlink({
      onStepi() {},
    })
    await expect(AsmStepper.create(noSigEntry.mod, exec, noopRuntime())).rejects.toThrow(/no signal/i)

    // 4. Non-SIGTRAP signal during entry stub
    const badSigEntry = createMockBlink({
      onStepi(_step, _view, emitSignal) {
        emitSignal(4, 0)
      },
    })
    await expect(AsmStepper.create(badSigEntry.mod, exec, noopRuntime())).rejects.toThrow(/SIGILL/i)

    // 5. Unexpected landing RIP after entry stub + failing rollback unlink
    const badLand = createMockBlink({
      onStepi(_step, view, emitSignal) {
        view.writeReg('rip', 0x405000n)
        emitSignal(5, 41)
      },
      onUnlink(_path, callCount) {
        if (callCount === 2) throw new Error('unlink failed')
      },
    })
    await expect(AsmStepper.create(badLand.mod, exec, noopRuntime())).rejects.toThrow(/unexpected RIP 0x405000/i)
  })

  it('enforces disposed, owner-handoff, and RangeError guards across step(), raiseStepCap(), and dispose()', async () => {
    const exec = syntheticExec()
    const mock = createMockBlink({})
    const s1 = await AsmStepper.create(mock.mod, exec, noopRuntime())
    const s2 = await AsmStepper.create(mock.mod, exec, noopRuntime())

    // s1 lost ownership to s2; s1.step/raiseStepCap throw, and s1.dispose leaves s2's /program intact
    expect(() => s1.step()).toThrow(/newer AsmStepper/)
    expect(() => s1.raiseStepCap(10)).toThrow(/newer AsmStepper/)
    s1.dispose()
    expect(mock.files.has('/program')).toBe(true)

    // RangeError validation on s2
    for (const bad of [-1, 1.5, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(() => s2.raiseStepCap(bad)).toThrow(RangeError)
      expect(() => s2.raiseStepCapBy(bad)).toThrow(RangeError)
    }

    // s2 disposed throws on step() and raiseStepCap(), even when /program unlink fails
    mock.mod.FS.unlink = () => {
      throw new Error('unlink error')
    }
    s2.dispose()
    expect(() => s2.step()).toThrow(/disposed/)
    expect(() => s2.raiseStepCap(10)).toThrow(/disposed/)
  })

  /**
   * A rewind hands the stepper a new runtime, and `AsmSession.rewind` frees that one when the reset throws. A stepper
   * that had taken it by then, and freed its own, would have `dispose` free it a second time.
   */
  it('frees each runtime once when a rewind fails as it loads the program again', async () => {
    const exec = syntheticExec()
    // THE ENTRY STUB'S STEP RAISES NO SIGNAL THE SECOND TIME THE PROGRAM IS LOADED, which is the rewind's.
    const mock = createMockBlink({
      onStepi(step, view, emitSignal) {
        if (step > 1) return
        view.writeReg('rip', BASE_VADDR + 0x1000n)
        emitSignal(5, 41)
      },
    })
    const freed: number[] = []
    const made: NativeRuntimeLike[] = []
    const makeRuntime = (): NativeRuntimeLike => {
      const id = made.length
      const runtime = { ...noopRuntime(), free: () => freed.push(id) }
      made.push(runtime)
      return runtime
    }
    const session = new AsmSession(await AsmStepper.create(mock.mod, exec, makeRuntime()), makeRuntime)

    expect(() => session.rewind()).toThrow(/no signal/i)
    expect(made).toHaveLength(2)
    expect(freed, 'the runtime the failed rewind made, and not the one the stepper keeps').toEqual([1])

    session.free()
    expect(freed.sort()).toEqual([0, 1])
  })

  it('handles #stepBlinkOnce, #invokeRuntimeAtTrampoline, #trackCallStack, and readBytesHex edge paths', async () => {
    const exec = syntheticExec({
      listing: {
        target: 'x86-64',
        functions: [
          { name: 'u0:2', label: '$main', size: 18, first_row: 0 },
          { name: 'u0:3', label: 'helper.0', size: 6, first_row: 1 },
        ],
        rows: [
          // Call row at offset 10 with empty bytes and indirect call opcode (non-0xe8 test)
          {
            kind: 'Inst',
            function: 0,
            offset: 10,
            bytes: '',
            pc: 1,
            text: 'callq *%rax',
            intel: 'call rax',
            callee: null,
          },
        ],
      },
      functions: [
        {
          index: 0,
          id: 2,
          name: 'u0:2',
          label: '$main',
          bytes: [0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0xff, 0xd0, 0xc3],
          ranges: [],
          relocs: [],
        },
        {
          index: 1,
          id: 3,
          name: 'u0:3',
          label: 'helper.0',
          bytes: [0xc3],
          ranges: [],
          relocs: [],
        },
      ],
    })
    const elf = buildFixtureElf(exec)
    const f0Vaddr = elf.functions[0]?.vaddr ?? BASE_VADDR
    const f1Vaddr = elf.functions[1]?.vaddr ?? BASE_VADDR
    const rt0Vaddr = elf.trampolines[0]?.vaddr ?? BASE_VADDR

    // 1. _blinkenlib_stepi throws Error vs non-Error, guest exit, missing signal, wrong SIGTRAP code, unknown signal
    const stepFailureCases: Array<{
      label: string
      stepiImpl: NonNullable<MockBlinkHooks['onStepi']>
      match: RegExp
    }> = [
      {
        label: 'throws Error',
        stepiImpl: (n, view, sig) => {
          if (n === 1) {
            view.writeReg('rip', f0Vaddr)
            sig(5, 41)
            return
          }
          throw new Error('trap boom')
        },
        match: /Blink execution error: trap boom/,
      },
      {
        label: 'throws string',
        stepiImpl: (n, view, sig) => {
          if (n === 1) {
            view.writeReg('rip', f0Vaddr)
            sig(5, 41)
            return
          }
          throw 'string trap'
        },
        match: /Blink execution error: string trap/,
      },
      {
        label: 'guest exit',
        stepiImpl: (n, view, sig, exit) => {
          if (n === 1) {
            view.writeReg('rip', f0Vaddr)
            sig(5, 41)
            return
          }
          exit(9)
        },
        match: /unexpected guest exit \(9\)/,
      },
      {
        label: 'no signal',
        stepiImpl: (n, view, sig) => {
          if (n === 1) {
            view.writeReg('rip', f0Vaddr)
            sig(5, 41)
          }
        },
        match: /completed without signal/,
      },
      {
        label: 'SIGTRAP wrong code',
        stepiImpl: (n, view, sig) => {
          if (n === 1) {
            view.writeReg('rip', f0Vaddr)
            sig(5, 41)
            return
          }
          sig(5, 99)
        },
        match: /SIGTRAP \(code 99\)/,
      },
      {
        label: 'unknown signal number',
        stepiImpl: (n, view, sig) => {
          if (n === 1) {
            view.writeReg('rip', f0Vaddr)
            sig(5, 41)
            return
          }
          sig(99, 3)
        },
        match: /SIG\(99\) \(code 3\)/,
      },
    ]

    for (const c of stepFailureCases) {
      const m = createMockBlink({ onStepi: c.stepiImpl })
      const st = await AsmStepper.create(m.mod, exec, noopRuntime())
      const stop = st.step()
      expect(stop.kind, c.label).toBe('error')
      if (stop.kind === 'error') {
        expect(stop.message, c.label).toMatch(c.match)
      }
      st.dispose()
    }

    // 2. Trampoline error paths: runtime.call throws Error, retq fails, retq returns to unmapped address
    const trampErrRt: NativeRuntimeLike = {
      ...noopRuntime(),
      call() {
        throw new Error('runtime exploded')
      },
    }
    const trampErrBlink = createMockBlink({
      onStepi(n, view, sig) {
        view.writeReg('rip', n === 1 ? f0Vaddr : rt0Vaddr)
        sig(5, 41)
      },
    })
    const trampErrStepper = await AsmStepper.create(trampErrBlink.mod, exec, trampErrRt)
    const trampErrStop = trampErrStepper.step()
    expect(trampErrStop.kind).toBe('error')
    if (trampErrStop.kind === 'error') expect(trampErrStop.message).toContain('runtime exploded')
    trampErrStepper.dispose()

    const retFailBlink = createMockBlink({
      onStepi(n, view, sig) {
        if (n === 1) {
          view.writeReg('rip', f0Vaddr)
          sig(5, 41)
        } else if (n === 2) {
          view.writeReg('rip', rt0Vaddr)
          sig(5, 41)
        } else {
          sig(11, 1) // SIGSEGV on trampoline retq
        }
      },
    })
    const retFailStepper = await AsmStepper.create(retFailBlink.mod, exec, noopRuntime())
    const retFailStop = retFailStepper.step()
    expect(retFailStop.kind).toBe('error')
    if (retFailStop.kind === 'error') expect(retFailStop.message).toContain('SIGSEGV')
    retFailStepper.dispose()

    const unmappedRetBlink = createMockBlink({
      onStepi(n, view, sig) {
        if (n === 1) {
          view.writeReg('rip', f0Vaddr)
          sig(5, 41)
        } else if (n === 2) {
          view.writeReg('rip', rt0Vaddr)
          sig(5, 41)
        } else {
          view.writeReg('rip', 0x409000n)
          sig(5, 41)
        }
      },
    })
    const unmappedRetStepper = await AsmStepper.create(unmappedRetBlink.mod, exec, noopRuntime())
    const unmappedRetStop = unmappedRetStepper.step()
    expect(unmappedRetStop.kind).toBe('error')
    if (unmappedRetStop.kind === 'error') expect(unmappedRetStop.message).toContain('0x409000')
    unmappedRetStepper.dispose()

    // 3. Call stack tracking edge paths: indirect call via callRowOffsets with stackmem=0 and non-func retAddr,
    // plus void runtime return (returns_word: false) and empty bytesHex when func bytes truncated
    const structViewRef = { mem: null as WebAssembly.Memory | null, structPtr: 0 }
    const stackTestBlink = createMockBlink({
      onStarti(_view, mem) {
        structViewRef.mem = mem
        structViewRef.structPtr = 64
      },
      onStepi(n, view, sig) {
        if (n === 1) {
          view.writeReg('rip', f0Vaddr)
          sig(5, 41)
        } else if (n === 2) {
          view.writeReg('rip', f0Vaddr + 10n) // indirect call row at offset 10
          sig(5, 41)
        } else if (n === 3) {
          // Simulate call into helper.0 with stackmem = 0 (readStackTopU64 returns null)
          if (structViewRef.mem) {
            new DataView(structViewRef.mem.buffer).setUint32(
              structViewRef.structPtr + CLSTRUCT_OFFSETS.stackmem * 4,
              0,
              true,
            )
          }
          view.writeReg('rsp', view.readReg('rsp') - 8n)
          view.writeReg('rip', f1Vaddr)
          sig(5, 41)
        } else if (n === 4) {
          // Return from helper.0
          view.writeReg('rsp', view.readReg('rsp') + 8n)
          view.writeReg('rip', f0Vaddr + 12n)
          sig(5, 41)
        } else if (n === 5) {
          // Jump to trampoline with returns_word = false
          view.writeReg('rip', rt0Vaddr)
          sig(5, 41)
        } else {
          view.writeReg('rip', f0Vaddr + 12n)
          sig(5, 41)
        }
      },
    })
    const voidRt: NativeRuntimeLike = {
      ...noopRuntime(),
      call: () => ({ returns_word: false, value_lo: 0, value_hi: 0, tripped: null, fault: null }),
    }
    const stackStepper = await AsmStepper.create(stackTestBlink.mod, exec, voidRt)
    expect(stackStepper.step().kind).toBe('running') // reaches offset 10
    expect(stackStepper.step().kind).toBe('running') // enters helper.0 via callRowOffsets with stackmem=0
    expect(stackStepper.frame().depth).toBe(1)
    expect(stackStepper.step().kind).toBe('running') // ret back to $main
    expect(stackStepper.frame().depth).toBe(0)
    expect(stackStepper.step().kind).toBe('running') // void runtime call
    expect(stackStepper.frame().rtNote).toEqual({ symbol: 'rt_cons', returnsWord: false, retVal: null })

    // Mutate exec.functions[0].bytes to empty to cover readBytesHex empty-bytes path
    stackTestBlink.mod._blinkenlib_stepi = () => {
      throw new Error('late fault')
    }
    const fn0 = exec.functions[0]
    if (fn0) fn0.bytes.length = 0
    const lateErr = stackStepper.step()
    expect(lateErr.kind).toBe('error')
    if (lateErr.kind === 'error') {
      expect(lateErr.bytesHex).toBe('')
    }
    stackStepper.dispose()

    // Non-matching retAddr on stack + call without listing row (instLen ?? 5 fallback) + row.bytes === '' on non-widened error
    const noRowExec = syntheticExec({
      listing: {
        target: 'x86-64',
        functions: [
          { name: 'u0:2', label: '$main', size: 6, first_row: 0 },
          { name: 'u0:3', label: 'helper.0', size: 2, first_row: 1 },
        ],
        rows: [{ kind: 'Inst', function: 0, offset: 5, bytes: '', pc: null, text: 'retq', intel: 'ret', callee: null }],
      },
      functions: [
        { index: 0, id: 2, name: 'u0:2', label: '$main', bytes: [0xe8, 0, 0, 0, 0, 0xc3], ranges: [], relocs: [] },
        { index: 1, id: 3, name: 'u0:3', label: 'helper.0', bytes: [0x90, 0xc3], ranges: [], relocs: [] },
      ],
      rt_imports: [],
    })
    const noRowElf = buildFixtureElf(noRowExec)
    const noRowF0 = noRowElf.functions[0]?.vaddr ?? BASE_VADDR
    const noRowF1 = noRowElf.functions[1]?.vaddr ?? BASE_VADDR
    const noRowBlink = createMockBlink({
      onStepi(n, view, sig) {
        if (n === 1) {
          view.writeReg('rip', noRowF0) // offset 0 is 0xe8 call with no listing row
          sig(5, 41)
        } else if (n === 2) {
          // Push out-of-function retAddr into stackmem slot, move rsp down by 8, enter helper.0
          new DataView(noRowBlink.mod.wasmExports.memory.buffer).setBigUint64(
            256 + ALL_REG_SLOTS.length * 8 + 8,
            0x409000n,
            true,
          )
          view.writeReg('rsp', view.readReg('rsp') - 8n)
          view.writeReg('rip', noRowF1)
          sig(5, 41)
        } else if (n === 3) {
          view.writeReg('rsp', view.readReg('rsp') + 8n)
          view.writeReg('rip', noRowF0 + 5n) // return to offset 5 (has listing row with bytes: '')
          sig(5, 41)
        } else {
          view.writeReg('rip', 0x409000n) // unmapped jump -> widenForFault=false with row.bytes===''
          sig(5, 41)
        }
      },
    })
    const noRowStepper = await AsmStepper.create(noRowBlink.mod, noRowExec, noopRuntime())
    expect(noRowStepper.step().kind).toBe('running')
    expect(noRowStepper.frame().stack[0]?.returnOffset).toBe(5)
    expect(noRowStepper.step().kind).toBe('running')
    const noRowErr = noRowStepper.step()
    expect(noRowErr.kind).toBe('error')
    noRowStepper.dispose()
  })
})

describe('AsmStepper.reset', () => {
  function spyRuntime(inner: NativeRuntimeLike): { runtime: NativeRuntimeLike; freeSpy: ReturnType<typeof vi.fn> } {
    const freeSpy = vi.fn()
    return {
      freeSpy,
      runtime: {
        call: (idx, a0, a1) => inner.call(idx, a0, a1),
        raiseStepCap: (n) => inner.raiseStepCap(n),
        heapWindow: (c, b) => inner.heapWindow(c, b),
        decodeResult: (w, c, b, r) => inner.decodeResult(w, c, b, r),
        free: () => {
          freeSpy()
          inner.free?.()
        },
      },
    }
  }

  it('rewinds from mid-run and post-halt to step 0 and produces identical halt value and step count', async () => {
    const input = compiled(SUM_TO).clifInput()
    const exec = machineCodeExecutable(input, 'as-built') as McExecutable
    const sharedBlink = await nodeBlinkFactory()
    const first = spyRuntime(new NativeRuntime(input, exec.safe_depth))
    const stepper = await AsmStepper.create(sharedBlink, exec, first.runtime)

    try {
      // Advance mid-run
      for (let i = 0; i < 10; i += 1) {
        expect(stepper.step().kind).toBe('running')
      }
      expect(stepper.frame().step).toBe(10)

      // Reset from mid-run
      const second = spyRuntime(new NativeRuntime(input, exec.safe_depth))
      stepper.reset(second.runtime)
      expect(first.freeSpy).toHaveBeenCalledTimes(1)
      expect(stepper.frame().step).toBe(0)
      expect(stepper.frame().offset).toBe(0)
      expect(stepper.stop()).toEqual({ kind: 'running' })

      // Step to halt
      let stop = stepper.stop()
      while (stop.kind === 'running') stop = stepper.step()
      expect(stop.kind).toBe('halted')
      if (stop.kind === 'halted') {
        expect(stop.outcome.decoded).toEqual({ Value: { text: '15' } })
      }
      const haltSteps = stepper.frame().step
      expect(haltSteps).toBeGreaterThan(0)

      // Reset after halt and re-run to identical halt value and step count
      const third = spyRuntime(new NativeRuntime(input, exec.safe_depth))
      stepper.reset(third.runtime)
      expect(second.freeSpy).toHaveBeenCalledTimes(1)
      expect(stepper.frame().step).toBe(0)
      expect(stepper.frame().offset).toBe(0)
      expect(stepper.stop()).toEqual({ kind: 'running' })

      let rerunStop = stepper.stop()
      while (rerunStop.kind === 'running') rerunStop = stepper.step()
      expect(rerunStop.kind).toBe('halted')
      if (rerunStop.kind === 'halted') {
        expect(rerunStop.outcome.decoded).toEqual({ Value: { text: '15' } })
      }
      expect(stepper.frame().step).toBe(haltSteps)
    } finally {
      stepper.dispose()
    }
  })

  it('rewinds from a Steps cap trip and throws if already disposed', async () => {
    const rawInput = compiled(SUM_TO).clifInput() as {
      program: unknown
      ty: unknown
      caps: Record<string, bigint | number>
    }
    const cappedInput = { ...rawInput, caps: { ...rawInput.caps, steps: 1 } }
    const exec = machineCodeExecutable(cappedInput, 'as-built') as McExecutable
    const first = spyRuntime(new NativeRuntime(cappedInput, exec.safe_depth))
    const stepper = await AsmStepper.create(nodeBlinkFactory, exec, first.runtime, { initialStepsCap: 1 })

    try {
      let stop = stepper.stop()
      while (stop.kind === 'running') stop = stepper.step()
      expect(stop).toEqual({ kind: 'capped', cap: 'Steps', symbol: 'rt_tick' })

      const second = spyRuntime(new NativeRuntime(cappedInput, exec.safe_depth))
      stepper.reset(second.runtime)
      expect(first.freeSpy).toHaveBeenCalledTimes(1)
      expect(stepper.frame().step).toBe(0)
      expect(stepper.frame().offset).toBe(0)
      expect(stepper.stop()).toEqual({ kind: 'running' })
      expect(stepper.stepsCap).toBe(1)

      // Re-trips at cap 1, then raising cap reaches halt with 15
      let secondStop = stepper.stop()
      while (secondStop.kind === 'running') secondStop = stepper.step()
      expect(secondStop).toEqual({ kind: 'capped', cap: 'Steps', symbol: 'rt_tick' })

      expect(stepper.raiseStepCap(100)).toEqual({ kind: 'running' })
      let endStop = stepper.stop()
      while (endStop.kind === 'running') endStop = stepper.step()
      expect(endStop.kind).toBe('halted')
      if (endStop.kind === 'halted') {
        expect(endStop.outcome.decoded).toEqual({ Value: { text: '15' } })
      }
    } finally {
      stepper.dispose()
    }

    expect(() => stepper.reset(noopRuntime())).toThrow(/disposed/)
  })

  // THE RUNTIME A RESET IS HANDED IS ITS CALLER'S UNTIL THE RESET RETURNS: `AsmSession.rewind` frees it when the reset
  // throws, so a stepper that had taken it by then, and freed its own, would free it again at `dispose`.
  it('keeps its own runtime, and frees neither, when the reload fails during reset', async () => {
    const exec = syntheticExec()
    let failStarti = false
    const mock = createMockBlink({
      onStarti(view) {
        if (failStarti) view.writeReg('rip', 0x1234n)
      },
    })
    const first = spyRuntime(noopRuntime())
    const second = spyRuntime(noopRuntime())
    const stepper = await AsmStepper.create(mock.mod, exec, first.runtime)
    failStarti = true
    expect(() => stepper.reset(second.runtime)).toThrow(/entry RIP mismatch/i)
    expect(first.freeSpy).not.toHaveBeenCalled()
    expect(second.freeSpy).not.toHaveBeenCalled()
    stepper.dispose()
    expect(first.freeSpy).toHaveBeenCalledTimes(1)
    expect(second.freeSpy, 'the stepper never took the runtime the failed reset was handed').not.toHaveBeenCalled()
  })
})
