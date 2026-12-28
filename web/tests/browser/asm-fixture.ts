import { commands } from 'vitest/browser'
import type { AsmConfig } from '../../src/asm-view'
import { DEFAULT_ENCODING, EXAMPLES } from '../../src/examples'
import { defaultAsmKey, flagsLineForTm, type LegKey } from '../../src/flag-keys'
import { DEFAULT_SETTINGS } from '../../src/program-store'
import type { FramesReply, Leg, LegWant, Listing, RecordEnd, RunReply, RunRequest } from '../../src/protocol'
import { lineFromSettings } from '../../src/view-flags'
import { chargedOf, cuedWorker, fillEndIn, paceRuns } from './harness'
import type { Cues } from './heard-drops-session-worker'

/** Request URL matchers for Blink and machine-code WASM assets. */
export const BLINK_MATCH = /blinkenlib\.(js|wasm)/
export const MC_X86_MATCH = /pkg-mc-x86-64/
export const MC_ARM64_MATCH = /pkg-mc-arm64/

export const BLINK_WATCH = 'blinkenlib'
export const BLINK_JS_WATCH = 'blinkenlib.js'
export const MC_X86_WATCH = 'pkg-mc-x86-64/redextape_mc_wasm'
export const MC_ARM64_WATCH = 'pkg-mc-arm64/redextape_mc_wasm'

export const SUM_TO = EXAMPLES.find((e) => e.id === 'sum-to')?.text ?? ''
export const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''
export const LOOP = 'let mut i = 0; let mut acc = 0; while i < 1000000 { acc = acc + i; i = i + 1; } acc'
export const LIST_DECLINED = `[${Array.from({ length: 2048 }, (_, i) => i).join(', ')}]`

export const WAIT_MS = 45_000
export const CASE_MS = 60_000

export type Reply<K extends RunReply['kind']> = Extract<RunReply, { kind: K }>

export const ofKind = <K extends RunReply['kind']>(replies: readonly RunReply[], kind: K): Reply<K>[] =>
  replies.filter((r): r is Reply<K> => r.kind === kind)

export const chunksOf = <L extends Leg>(replies: readonly RunReply[], leg: L, gen = 1): FramesReply<L>[] =>
  replies.filter((r) => r.kind === 'frames' && r.leg === leg && r.gen === gen) as FramesReply<L>[]

/** The asm chunks recorded under `epoch`: of `key`'s run alone where given, since two runs count their epochs apart. */
export const asmChunks = (replies: readonly RunReply[], epoch: number, gen = 1, key?: LegKey): FramesReply<'asm'>[] =>
  chunksOf(replies, 'asm', gen).filter((c) => c.epoch === epoch && (key === undefined || c.key === key))

export const asmFillEnd = (replies: readonly RunReply[], epoch: number, gen = 1, key?: LegKey): number => {
  const fill = asmChunks(replies, epoch, gen, key)
  const end = fill[fillEndIn(fill.map(chargedOf))]
  return end === undefined ? -1 : replies.indexOf(end)
}

export const doneOf = (replies: readonly RunReply[], leg: Leg, gen = 1): RecordEnd | undefined =>
  chunksOf(replies, leg, gen).find((c) => c.done !== null)?.done ?? undefined

export const settled = (replies: readonly RunReply[], gen = 1): boolean =>
  replies.some((r) => r.kind === 'result' && r.gen === gen)

/** The line that asks for `config`. */
const asmLine = ({ target, listing }: AsmConfig): string =>
  lineFromSettings('asm', { ...DEFAULT_SETTINGS, asmTarget: target, asmListing: listing })

export const compileReq = (src: string, asm: AsmConfig | null, gen = 1, clif: Listing | null = null): RunRequest => {
  const legs: LegWant[] = [
    { view: 'rxm', flags: '' },
    { view: 'tm', flags: flagsLineForTm(DEFAULT_ENCODING, null) },
  ]
  if (clif !== null)
    legs.push({ view: 'clif', flags: lineFromSettings('clif', { ...DEFAULT_SETTINGS, listing: clif }) })
  if (asm !== null) {
    legs.push({ view: 'asm', flags: asmLine(asm) })
  }
  return { kind: 'compile', gen, src, legs }
}

export const asmReq = (epoch: number, config: AsmConfig | null, gen = 1, prevKey?: string): RunRequest[] => {
  const out: RunRequest[] = []
  if (prevKey !== undefined) out.push({ kind: 'drop-leg', gen, key: prevKey })
  if (config !== null) {
    out.push({ kind: 'ensure-leg', gen, epoch, want: { view: 'asm', flags: asmLine(config) } })
  }
  return out
}

export const asmKeyOf = (config: AsmConfig): string => defaultAsmKey(config)

export type AsmWorkerHandle = {
  readonly worker: Worker
  readonly replies: RunReply[]
  wait(what: string, heard: (replies: readonly RunReply[]) => boolean): Promise<void>
  flush(gen?: number): Promise<void>
}

/**
 * Spawn a real `session-worker` (or `capped-session-worker`, or one that takes `cues`) with paced runs and a
 * failure-aware waiter.
 */
export function listenAsmWorker(options: { capped?: boolean; cues?: Cues } = {}): AsmWorkerHandle {
  const { capped = false, cues } = options
  const worker = capped
    ? new Worker(new URL('./capped-session-worker.ts', import.meta.url), { type: 'module' })
    : cues !== undefined
      ? cuedWorker(cues)
      : new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
  paceRuns(worker)
  const replies: RunReply[] = []
  const checks = new Set<() => void>()
  worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
    replies.push(e.data)
    for (const check of [...checks]) check()
  })
  const wait = (what: string, heard: (replies: readonly RunReply[]) => boolean): Promise<void> =>
    new Promise((resolve, reject) => {
      const settle = (error: Error | null): void => {
        checks.delete(check)
        clearTimeout(timer)
        if (error === null) resolve()
        else reject(error)
      }
      const check = (): void => {
        const failed = replies.find((r) => r.kind === 'worker-error')
        if (failed !== undefined) settle(new Error(`${what}: worker-error: ${JSON.stringify(failed)}`))
        else if (heard(replies)) settle(null)
      }
      const timer = setTimeout(() => {
        const kinds = replies
          .map((r) =>
            r.kind === 'frames'
              ? `frames:${r.leg}@${r.epoch}`
              : r.kind === 'asm-load'
                ? `asm-load:${r.target}:${r.state}:${r.error ?? ''}`
                : r.kind,
          )
          .join(', ')
        settle(new Error(`${what}: timed out after ${WAIT_MS} ms; heard [${kinds}]`))
      }, WAIT_MS)
      checks.add(check)
      check()
    })
  const flush = async (gen = 1): Promise<void> => {
    const before = replies.length
    worker.postMessage({ kind: 'lambda-tree', gen, step: 0, budget: 1 } satisfies RunRequest)
    await wait('flush lambda-tree', (rs) => rs.slice(before).some((r) => r.kind === 'lambda-tree'))
  }
  return { worker, replies, wait, flush }
}

/** Read watched URLs reported on either Playwright's page or context listener. */
export async function watchedUrls(match = ''): Promise<string[]> {
  const log = await commands.watchRequests('read', match)
  if (log === null) throw new Error(`watchRequests was not started for ${JSON.stringify(match)}`)
  return [...new Set([...log.page, ...log.context])]
}

/**
 * Poll `watchedUrls` until `match` matches a request (including `.wasm` when `wasm` is true), or fail inside
 * Vitest's browser test timeout naming the missing asset.
 */
export async function waitWatched(match: RegExp, what: string, wasm = true): Promise<string[]> {
  const started = performance.now()
  for (;;) {
    const seen = (await watchedUrls('')).filter((u) => match.test(u))
    if (seen.some((u) => !wasm || u.includes('.wasm'))) return seen
    if (performance.now() - started > 10_000) throw new Error(`timed out after 10000ms waiting for ${what}`)
    await new Promise((r) => setTimeout(r, 50))
  }
}
