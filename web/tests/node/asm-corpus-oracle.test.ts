import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { gzipSync } from 'node:zlib'
import { beforeAll, describe, expect, it } from 'vitest'
import { compile, initSync as initPkg, type Session } from '../../../pkg/redextape_wasm.js'
import { ClifSession, initSync as initClif } from '../../../pkg-clif/redextape_clif_wasm.js'
import { initSync as initMc, machineCodeExecutable, NativeRuntime } from '../../../pkg-mc-x86-64/redextape_mc_wasm.js'
import type { ClifStatus } from '../../bindings/ClifStatus'
import type { Decoded } from '../../bindings/Decoded'
import type { McExecutable } from '../../bindings/McExecutable'
import { AsmStepper, type BlinkFactory, type BlinkRawModule } from '../../src/asm-exec'
// @ts-expect-error — vendored Emscripten JS module ships without a .d.ts
import blinkenlibFactory from '../../vendor/blink/blinkenlib.js'

const ROOT = new URL('../../../', import.meta.url)
const SNAPSHOT_DIR = fileURLToPath(new URL('crates/redextape-native/snapshots/', ROOT))
const read = (path: string): Buffer => readFileSync(fileURLToPath(new URL(path, ROOT)))
const BLINK_WASM = read('web/vendor/blink/blinkenlib.wasm')

const LISTINGS = ['as-built', 'optimised'] as const
const MEASURE_CAPS = { steps: 500, heap: 128, stack: 512 } as const

type ClifInputShape = {
  program: unknown
  ty: unknown
  caps: Record<string, bigint | number>
}

type CorpusEntry = {
  readonly key: string
  readonly src: string
}

/** Parse snapshot header (`;; <key>\n;; source:\n...`), skipping raw `rxm-*` snapshots. */
function loadSnapshotCorpus(): { readonly entries: readonly CorpusEntry[]; readonly skippedRxm: number } {
  const files = readdirSync(SNAPSHOT_DIR)
    .filter((name) => name.endsWith('.clif'))
    .sort()
  const entries: CorpusEntry[] = []
  let skippedRxm = 0

  for (const name of files) {
    const lines = readFileSync(`${SNAPSHOT_DIR}${name}`, 'utf8').split(/\r?\n/)
    const header = lines[0] ?? ''
    if (!header.startsWith(';; ')) {
      throw new Error(`${name}: expected ";; <key>" header, got ${JSON.stringify(header)}`)
    }
    const key = header.slice(3)
    if (lines[1] !== ';; source:') {
      throw new Error(`${key}: missing ";; source:" marker`)
    }
    const srcLines: string[] = []
    for (let i = 2; i < lines.length; i += 1) {
      const line = lines[i] ?? ''
      if (line.startsWith(';; ==== ')) break
      if (line === ';;') {
        srcLines.push('')
      } else if (line.startsWith(';;   ')) {
        srcLines.push(line.slice(5))
      } else {
        throw new Error(`${key}: unexpected header line ${JSON.stringify(line)}`)
      }
    }
    if (key.startsWith('rxm-')) {
      skippedRxm += 1
      continue
    }
    entries.push({ key, src: `${srcLines.join('\n')}\n` })
  }

  return { entries, skippedRxm }
}

const { entries: CORPUS, skippedRxm: SKIPPED_RXM } = loadSnapshotCorpus()

const nodeBlinkFactory: BlinkFactory = async (moduleArg) => {
  const g = globalThis as { importScripts?: () => void }
  if (typeof g.importScripts !== 'function') g.importScripts = () => {}
  return blinkenlibFactory({
    ...moduleArg,
    noInitialRun: true,
    wasmBinary: BLINK_WASM,
    print: () => {},
    printErr: () => {},
  }) as ReturnType<BlinkFactory>
}

let sharedBlink: BlinkRawModule

beforeAll(async () => {
  initPkg({ module: read('pkg/redextape_wasm_bg.wasm') })
  initClif({ module: read('pkg-clif/redextape_clif_wasm_bg.wasm') })
  initMc({ module: read('pkg-mc-x86-64/redextape_mc_wasm_bg.wasm') })
  sharedBlink = await nodeBlinkFactory()
})

function compileClifInput(key: string, src: string): ClifInputShape {
  const { diagnostics, session } = compile(src, 'binary') as {
    diagnostics: unknown[]
    session: Session | null
  }
  if (session === null) {
    throw new Error(`${key}: compile returned null session (${JSON.stringify(diagnostics)})`)
  }
  try {
    const input = session.clifInput() as ClifInputShape | null
    if (input === null) throw new Error(`${key}: clifInput() returned null`)
    return input
  } finally {
    session.free()
  }
}

function runClifOracle(
  key: string,
  input: ClifInputShape,
  listing: (typeof LISTINGS)[number],
): { readonly status: ClifStatus; readonly value: Decoded } {
  const clif = new ClifSession(input, listing)
  try {
    if (!clif.findEnd(1_000_000)) {
      throw new Error(`${key} (${listing}): ClifSession scout did not settle within 1,000,000 steps`)
    }
    const value = clif.value() as Decoded
    if (value === 'Unfinished') {
      while (clif.step()) {
        // Advance the cursor to populate `status().cap` when `findEnd` paused at a cap.
      }
    }
    const status = clif.status() as ClifStatus
    return { status, value }
  } finally {
    clif.free()
  }
}

describe('full snapshot corpus oracle (Node + Blink x86-64 vs ClifSession)', () => {
  it('loads all non-rxm snapshot fixtures and keeps pkg-mc-x86-64 under 1 MiB gzipped', () => {
    expect(SKIPPED_RXM).toBe(1)
    expect(CORPUS.length).toBeGreaterThanOrEqual(70)
    const mcWasm = read('pkg-mc-x86-64/redextape_mc_wasm_bg.wasm')
    const gzBytes = gzipSync(mcWasm, { level: 9 }).byteLength
    expect(gzBytes).toBeLessThan(1_048_576)
  })

  it.each(CORPUS.flatMap(({ key, src }) => LISTINGS.map((listing) => ({ key, src, listing }))))(
    '$key ($listing) agrees with ClifSession',
    async ({ key, src, listing }) => {
      const baseInput = compileClifInput(key, src)
      // Bound 30k-alloc and 1M-loop stress snapshots identically across both engines so the sweep finishes fast.
      const runInput: ClifInputShape = key.startsWith('measure-')
        ? { ...baseInput, caps: { ...baseInput.caps, ...MEASURE_CAPS } }
        : baseInput

      const oracle = runClifOracle(key, runInput, listing)
      const exec = machineCodeExecutable(runInput, listing) as McExecutable
      const runtime = new NativeRuntime(runInput, exec.safe_depth)
      let stepper: AsmStepper | null = null

      try {
        stepper = await AsmStepper.create(sharedBlink, exec, runtime)
        let stop = stepper.stop()
        while (stop.kind === 'running') {
          stop = stepper.step()
        }

        if (typeof oracle.value === 'object' && 'Fault' in oracle.value) {
          expect(stop.kind).toBe('fault')
          if (stop.kind === 'fault') {
            const parsed = /^(.*?)(?: at pc(\d+))?$/.exec(oracle.value.Fault.message)
            expect(stop.message).toBe(parsed?.[1] ?? oracle.value.Fault.message)
            if (parsed?.[2] !== undefined) {
              expect(stepper.frame().pc).toBe(Number(parsed[2]))
            }
          }
          return
        }

        if (oracle.value === 'Unfinished') {
          expect(oracle.status.run).toBe('Capped')
          expect(stop.kind).toBe('capped')
          if (stop.kind === 'capped') {
            expect(stop.cap).toBe(oracle.status.cap)
          }
          return
        }

        expect(stop.kind).toBe('halted')
        if (stop.kind === 'halted') {
          expect(stop.outcome.kind).toBe('Value')
          expect(stop.outcome.decoded).toEqual(oracle.value)
        }
      } finally {
        if (stepper !== null) stepper.dispose()
        else runtime.free()
      }
    },
  )

  it('trips RxmCap::Stack at safe_depth before Blink overflows on 30k-deep recursion under default caps', async () => {
    const sum30k = CORPUS.find((e) => e.key === 'measure-sum30000')
    expect(sum30k).toBeDefined()
    if (sum30k === undefined) return

    const input = compileClifInput(sum30k.key, sum30k.src)
    const exec = machineCodeExecutable(input, 'as-built') as McExecutable
    expect(exec.safe_depth).toBeLessThan(input.caps.stack ?? Number.MAX_SAFE_INTEGER)

    const runtime = new NativeRuntime(input, exec.safe_depth)
    let stepper: AsmStepper | null = null
    try {
      stepper = await AsmStepper.create(sharedBlink, exec, runtime)
      let stop = stepper.stop()
      while (stop.kind === 'running') {
        stop = stepper.step()
      }
      expect(stop).toEqual({ kind: 'capped', cap: 'Stack', symbol: 'rt_enter' })
    } finally {
      if (stepper !== null) stepper.dispose()
      else runtime.free()
    }
  }, 60_000)
})
