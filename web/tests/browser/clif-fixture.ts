import { commands } from 'vitest/browser'
import type { AsmConfig } from '../../src/asm-view'
import type { ClifHandle } from '../../src/clif-loader'
import { defaultAsmKey, defaultClifKey, type LegKey, legOfKey } from '../../src/flag-keys'
import type { LanguageId } from '../../src/lsp-protocol'
import {
  ASM_ABSENT,
  CLIF_ABSENT,
  type FramesReply,
  type LegWant,
  type Listing,
  type ResultLegs,
  type RunReply,
  type RunRequest,
  type RxmLeg,
} from '../../src/protocol'
import CAPPED_WORKER from './capped-session-worker.ts?worker&url'
import { chargedOf, fillEndIn, host } from './harness'

/** What every request for `pkg-clif` asks for: its module and its wasm. */
export const CLIF_MATCH = 'redextape_clif_wasm'

/** What a stepper of `throwing`'s throws. */
export const THROWN = 'the stepper threw'

/**
 * `measure::CORPUS`'s `loop1000000`, whose rxm and CLIF legs' first fills reach their windows long before its end, so
 * each can be recorded on, chunk after chunk.
 */
export const LOOP = 'let mut i = 0; let mut acc = 0; while i < 1000000 { acc = acc + i; i = i + 1; } acc'

/**
 * `LOOP` at 600 iterations, whose CLIF leg's first fill as built records far past a stepper's third step and stops at
 * its window short of its end, so `⏭` runs it on.
 */
export const LOOP_SHORT = 'let mut i = 0; let mut acc = 0; while i < 600 { acc = acc + i; i = i + 1; } acc'

/** The CLIF view's `⏭`, found by its class: its name changes with its run. */
export const clifToEnd = (): HTMLButtonElement =>
  host('clif-0')?.querySelector<HTMLButtonElement>('.controls button.to-newest') as HTMLButtonElement

/** The sentence of the CLIF view's notice, without the label of any button after it. */
export const clifNotice = (): string =>
  host('clif-0')?.querySelector<HTMLElement>('p.clif-notice')?.firstChild?.textContent ?? ''

/**
 * A module to answer the request for `pkg-clif`'s with (`vite.config.ts`'s `stubRequest`): the package itself, loaded
 * under another URL, whose `ClifSession` is the real stepper until its `method` has answered `after` calls, and throws
 * `THROWN` from then on. **THE REAL STEPPER'S ANSWERS LEAD UP TO THE THROW**, since no program is known to make a
 * stepper throw. **EACH STEPPER COUNTS ITS OWN CALLS**, so one built for another listing or run starts again. Given
 * `only`, it throws from that listing's steppers alone and builds every other listing's as the package does.
 */
export const throwing = (method: keyof ClifHandle, after: number, only?: Listing): string => `
const real = await import(new URL('?real', import.meta.url).href)
export default real.default
export class ClifSession {
  constructor(input, listing) {
    const stepper = new real.ClifSession(input, listing)
    const only = ${JSON.stringify(only ?? null)}
    if (only !== null && listing !== only) return stepper
    let left = ${after}
    return new Proxy(stepper, {
      get: (target, key) => (...args) => {
        if (key === '${method}' && left-- <= 0) throw new Error('${THROWN}')
        return target[key](...args)
      },
    })
  }
}
`

/** Resolves after `ms`. */
export const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms))

/**
 * The `pkg-clif` requests the page reported since this file's watch started (`vite.config.ts`'s `watchRequests`). **THE
 * PAGE'S LIST**, which reports a dedicated worker's requests as the context's does.
 */
export async function clifRequests(): Promise<string[]> {
  const log = await commands.watchRequests('read', CLIF_MATCH)
  if (log === null) throw new Error('this file started no watch of the pkg-clif requests')
  return log.page
}

/**
 * `clifRequests` once it holds one, read every 50 ms, or a throw after 10 s, `until`'s bound, naming what never came.
 */
export async function clifFetched(): Promise<string[]> {
  const started = performance.now()
  for (;;) {
    const page = await clifRequests()
    if (page.length > 0) return page
    if (performance.now() - started > 10_000) throw new Error('timed out after 10000ms waiting for a pkg-clif request')
    await sleep(50)
  }
}

/** One message between the page and a session worker: a request the page posted, or a reply the worker sent. */
export type Heard = { readonly request: RunRequest } | { readonly reply: RunReply }

/**
 * Hear every session worker made from now on: each request posted to it and each reply it sends, in one list, in the
 * order they happened, and `restore` to put `Worker` back. **INSTALLED BEFORE `main()`**, which makes the program's
 * worker as it starts. A reply is heard before the page's own listener takes it, since this one is added first.
 */
export function hearSessionWorkers(): {
  readonly heard: Heard[]
  restore(): void
  caughtUp(): Promise<void>
  hold(): void
  kept(): readonly RunReply[]
  release(through?: (reply: RunReply) => boolean): Promise<void>
  inject(reply: RunReply): void
  failNextCompile(): void
} {
  const PageWorker = globalThis.Worker
  const heard: Heard[] = []
  /** The program worker's replies kept from the page since `hold`, oldest first, until `release` hands them on. */
  const kept: RunReply[] = []
  let holding = false
  /** Set while `release` hands a kept reply on, which the ear hears then and lets through. */
  let passing = false
  let program: { readonly worker: Worker; readonly post: (request: RunRequest) => void } | null = null
  /** Whether a worker has been made after the program's, which is then another page's. */
  let later = false
  let failing = false
  // The newest request's, as `protocol.ts` asks of a `clif-load`.
  let gen = 0
  let answered: (() => void) | null = null
  globalThis.Worker = new Proxy(PageWorker, {
    construct(target, args: ConstructorParameters<typeof Worker>, newTarget) {
      const worker: Worker = Reflect.construct(target, args, newTarget)
      if (String(args[0]).includes('session-worker')) {
        const post = worker.postMessage.bind(worker)
        later = program !== null
        program ??= { worker, post }
        worker.postMessage = (request: RunRequest) => {
          heard.push({ request })
          if ('gen' in request) gen = request.gen
          if (failing && request.kind === 'compile') {
            failing = false
            post({ ...request, language: 'nonsense' as never })
          } else post(request)
        }
        worker.addEventListener('message', (e) => {
          const reply = (e as MessageEvent<RunReply>).data
          if (answered !== null && worker === program?.worker && reply.kind === 'clif-load') {
            e.stopImmediatePropagation()
            answered()
            answered = null
            return
          }
          // **ONCE ONE IS KEPT, EVERY LATER ONE IS**, until `release` has handed them all on: the page gets them in the
          // order the worker sent them.
          if (!passing && worker === program?.worker && (holding || kept.length > 0)) {
            e.stopImmediatePropagation()
            kept.push(reply)
            return
          }
          heard.push({ reply })
        })
      }
      return worker
    },
  })
  return {
    heard,
    restore: () => {
      globalThis.Worker = PageWorker
    },
    /**
     * Post a `clif-load` to the program's worker, the first one made, and resolve once the worker answers it. **EVERY
     * REPLY POSTED IN THE TASK THAT POSTED ONE ALREADY HEARD IS IN `heard` BY THEN**: the worker takes the request
     * only once that task has ended, and the page gets its replies in the order they were posted. **THE ANSWER IS THE
     * EAR'S**, kept out of `heard` and from the page's listener, so the page sees no load it did not ask for. **ONLY
     * ONCE `pkg-clif` IS IN, AND WHILE THE PAGE ASKS FOR NO LOAD OF ITS OWN**: the first `clif-load` is the answer.
     */
    caughtUp: () =>
      new Promise((resolve, reject) => {
        if (program === null) throw new Error('no session worker was made after hearSessionWorkers')
        const bound = setTimeout(
          () => reject(new Error('timed out after 10000ms waiting for the session worker to answer a clif-load')),
          10_000,
        )
        answered = () => {
          clearTimeout(bound)
          resolve()
        }
        program.post({ kind: 'clif-load', gen })
      }),
    /**
     * Keep every reply of the program's worker from the page from now on, until `release`. **WHAT THE PAGE SHOWS
     * STANDS STILL**: no frame, listing or result reaches it, so a press can be made inside a window a reply would
     * otherwise close, however long the press takes. Requests still go, and are heard as they are posted. **NOT ONCE
     * THE PAGE HAS BEEN MOUNTED AGAIN**, whose worker it would not hold: that mount needs an ear of its own.
     */
    hold: () => {
      if (later) throw new Error('hold keeps the replies of the first session worker made, and there is one since')
      holding = true
    },
    /** The replies `hold` has kept so far, oldest first. */
    kept: () => kept,
    /**
     * Hand every kept reply on to the page, oldest first, **EACH IN A TASK OF ITS OWN**, as the worker's own replies
     * come, so a draw a reply schedules for its frame is not folded into the next reply's; those that come meanwhile
     * are kept behind them. Each is heard as it is handed on. **WITH `through`, ONLY AS FAR AS THE FIRST REPLY IT
     * MATCHES**, and the rest stay kept, with every later one, until the next release.
     */
    release: async (through?: (reply: RunReply) => boolean) => {
      if (through === undefined) holding = false
      while (kept.length > 0) {
        const data = kept.shift() as RunReply
        passing = true
        try {
          program?.worker.dispatchEvent(new MessageEvent('message', { data }))
        } finally {
          passing = false
        }
        await sleep(0)
        if (through?.(data) === true) return
      }
    },
    /**
     * Post the next compile in a language the worker does not know, for which its core compile throws, so the page gets
     * a `worker-error` of the worker's own: **NO CONTROL ON THE PAGE HAS A VALUE THAT MAKES A COMPILE THROW**.
     */
    failNextCompile: () => {
      failing = true
    },
    /**
     * Hand `reply` to the page as a reply of the program's worker, heard as one: **A REPLY THE WORKER SENDS IN A WINDOW
     * NO GESTURE CAN TIME**, made from one it sent.
     */
    inject: (reply: RunReply) => {
      passing = true
      try {
        program?.worker.dispatchEvent(new MessageEvent('message', { data: reply }))
      } finally {
        passing = false
      }
    },
  }
}

/**
 * Make every session worker made from now on `capped-session-worker.ts`, whose TM and rxm runs stop at a step cap of
 * 2,000, and `restore` to put `Worker` back. **INSTALLED BEFORE `main()`**, and before or after `hearSessionWorkers`:
 * the worker is made through the `Worker` this replaced, and its URL still names `session-worker`.
 */
export function capSessionWorkers(): { restore(): void } {
  const PageWorker = globalThis.Worker
  globalThis.Worker = new Proxy(PageWorker, {
    construct(target, args: ConstructorParameters<typeof Worker>, newTarget) {
      const capped = String(args[0]).includes('/session-worker.')
      return Reflect.construct(target, capped ? [new URL(CAPPED_WORKER, import.meta.url), args[1]] : args, newTarget)
    },
  })
  return {
    restore: () => {
      globalThis.Worker = PageWorker
    },
  }
}

export const clifListingOf = (want: LegWant | undefined): Listing | null =>
  want === undefined ? null : want.flags.includes('speed') ? 'optimized' : 'as-built'

export const asmConfigOf = (want: LegWant | undefined): AsmConfig | null =>
  want === undefined
    ? null
    : {
        emitter: 'clif',
        target: want.flags.includes('arm64') ? 'arm64' : 'x86-64',
        listing: want.flags.includes('speed') ? 'optimized' : 'as-built',
      }

export const compileClif = (req: Extract<RunRequest, { kind: 'compile' }> | undefined): Listing | null =>
  clifListingOf(req?.legs.find((w) => w.view === 'clif'))

export const compileAsm = (req: Extract<RunRequest, { kind: 'compile' }> | undefined): AsmConfig | null =>
  asmConfigOf(req?.legs.find((w) => w.view === 'asm'))

export const compileTmEncoding = (req: Extract<RunRequest, { kind: 'compile' }> | undefined): string => {
  const flags = req?.legs.find((w) => w.view === 'tm')?.flags ?? ''
  return /--encoding\s+(\S+)/.exec(flags)?.[1] ?? ''
}

type ViewRequestEntry = {
  readonly kind: 'ensure-leg' | 'drop-leg'
  readonly key: LegKey
  readonly gen: number
  readonly epoch: number
  readonly listing: Listing | null
  readonly config: AsmConfig | null
}

export const viewRequestsOf = (heard: readonly Heard[], view: 'clif' | 'asm'): ViewRequestEntry[] =>
  heard.flatMap((h): ViewRequestEntry[] => {
    if (!('request' in h)) return []
    const r = h.request
    if (r.kind === 'ensure-leg' && r.want.view === view) {
      const listing = view === 'clif' ? clifListingOf(r.want) : null
      const config = view === 'asm' ? asmConfigOf(r.want) : null
      const key = listing !== null ? defaultClifKey(listing) : defaultAsmKey(config as AsmConfig)
      return [{ kind: 'ensure-leg', key, gen: r.gen, epoch: r.epoch ?? 0, listing, config }]
    }
    if (r.kind === 'drop-leg' && legOfKey(r.key) === view) {
      return [{ kind: 'drop-leg', key: r.key, gen: r.gen, epoch: -1, listing: null, config: null }]
    }
    return []
  })

/** The requests of `kind` in `heard`, in order. */
export const requestsOf = <K extends RunRequest['kind']>(
  heard: readonly Heard[],
  kind: K,
): Extract<RunRequest, { kind: K }>[] =>
  heard.flatMap((h) =>
    'request' in h && h.request.kind === kind ? [h.request as Extract<RunRequest, { kind: K }>] : [],
  )

/** The language of the newest compile in `heard`: none is written for redextape. */
export const compiledAs = (heard: readonly Heard[]): LanguageId =>
  requestsOf(heard, 'compile').at(-1)?.language ?? 'redextape'

/** The replies of `kind` in `heard`, in order. */
export const repliesOf = <K extends RunReply['kind']>(
  heard: readonly Heard[],
  kind: K,
): Extract<RunReply, { kind: K }>[] =>
  heard.flatMap((h) => ('reply' in h && h.reply.kind === kind ? [h.reply as Extract<RunReply, { kind: K }>] : []))

/** The first part `legs`, a `result`'s, has for a run of `kind`, or the absent one: which run it is is not asked. */
export function partOf(legs: ResultLegs, kind: 'clif' | 'asm'): RxmLeg {
  const key = Object.keys(legs).find((k) => legOfKey(k) === kind)
  return key === undefined ? { clif: CLIF_ABSENT, asm: ASM_ABSENT }[kind] : (legs[key] as RxmLeg)
}

/**
 * Every `clif-load` in `heard`, asked for by the page or answered by the worker, so empty until something has asked for
 * `pkg-clif` or the worker has started loading it, whatever started it. **A FILE WHOSE ARMED FAILURE OR STUB MUST MEET
 * THE PAGE'S FIRST LOAD ASSERTS THIS EMPTY BEFORE ARMING IT**: the worker keeps a load that succeeds, so after one the
 * armed request is never made, and the file would wait out its bound for a notice that cannot come.
 */
export const clifLoads = (heard: readonly Heard[]): Heard[] =>
  heard.filter((h) => ('request' in h ? h.request.kind : h.reply.kind) === 'clif-load')

/**
 * The CLIF chunks in `heard` recorded under `epoch`, in order: those of `key`'s run alone where it is given, as it must
 * be over a listing switch, whose two runs count their epochs apart.
 */
export const clifChunks = (heard: readonly Heard[], epoch: number, key?: LegKey): FramesReply<'clif'>[] =>
  repliesOf(heard, 'frames').filter(
    (c): c is FramesReply<'clif'> => c.leg === 'clif' && c.epoch === epoch && (key === undefined || c.key === key),
  )

/** The steps of the CLIF frames in `heard` recorded under `epoch`, in the order they came. */
export const clifSteps = (heard: readonly Heard[], epoch: number): number[] =>
  clifChunks(heard, epoch).flatMap((c) => c.frames.map((f) => f.step))

/**
 * Whether the CLIF pass under `epoch` has posted its `result`, which follows the leg's first fill: a `result` after
 * that fill's end (`fillEndIn`). **NOT ANY `result` AFTER THE FILL BEGAN**: another leg's end can post one mid-fill.
 * `key` is `clifChunks`'s.
 */
export const clifFilled = (heard: readonly Heard[], epoch: number, key?: LegKey): boolean => {
  const fill = clifChunks(heard, epoch, key)
  const end = fill[fillEndIn(fill.map(chargedOf))]
  const at = heard.findIndex((h) => 'reply' in h && h.reply === end)
  return at >= 0 && repliesOf(heard.slice(at), 'result').length > 0
}

/**
 * Where the text of the CLIF listing's row `row` starts, in columns right of `pc`, the pc column's right edge, a column
 * being `ch` wide. **READ WITH A `Range` OVER ITS FIRST CHARACTER**, the first of the span that holds its line's
 * tokens, after the spaces its layout puts before that span.
 */
export function textColumn(row: HTMLElement, pc: number, ch: number): number {
  const line = row.querySelector('.clif-cell > .clif-line') as HTMLElement
  const texts = document.createTreeWalker(line, NodeFilter.SHOW_TEXT)
  let text = texts.nextNode() as Text | null
  while (text !== null && text.data === '') text = texts.nextNode() as Text | null
  if (text === null) throw new Error('a row with no text to read')
  const range = document.createRange()
  range.setStart(text, 0)
  range.setEnd(text, 1)
  return Math.round((range.getBoundingClientRect().left - pc) / ch)
}
