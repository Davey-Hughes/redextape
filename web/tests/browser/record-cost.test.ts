import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import init, { parseFlags } from '../../../pkg/redextape_wasm.js'
import type { AsmState } from '../../src/asm-view'
import { EXAMPLE_GROUPS, EXAMPLES, type Example } from '../../src/examples'
import { defaultTmKey, flagsLineForTm, LAMBDA_KEY, type LegKey, legOfKey, SYMBOLIC } from '../../src/flag-keys'
import { LambdaTrees } from '../../src/lambda-trees'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { EAGER_LEGS } from '../../src/legs'
import type { LinkIndex } from '../../src/link'
import type { LinkWiring } from '../../src/link-wiring'
import { PaneCollection } from '../../src/panes'
import { DEFAULT_SETTINGS } from '../../src/program-store'
import {
  type EagerLeg,
  HISTORY_BYTES,
  type Leg,
  type LegWant,
  legBudget,
  type RecordEnd,
  type RunReply,
  type RunRequest,
} from '../../src/protocol'
import type { ProgramResult } from '../../src/readout'
import { createReplies } from '../../src/replies'
import { SessionClient } from '../../src/session-client'
import { createSession, defaultLegKey, freshLeg, type Session } from '../../src/sessions'
import type { ClifState, LambdaState, RuleView, RxmState, TmProgram, TmState } from '../../src/types'
import { lineFromSettings } from '../../src/view-flags'
import { createViewLegs, type ViewWant } from '../../src/view-legs'
import { legState } from '../node/leg-fixture'
import { fakeClient } from '../node/session-fixtures'
import { hearSessionWorkers, type Heard as Message } from './clif-fixture'
import type { CoreCompiled } from './counted-session-worker'
import {
  chooseEncoding,
  clickWorkspaceItem,
  compile,
  controlIn,
  framesOfCompile,
  median,
  mountAt,
  ms,
  newestIn,
  paneOrThrow,
  results,
  showWideDefault,
  stateIdle,
  stepLineOf,
  stepOfLine,
  until,
} from './harness'
import { heapNow, requireHeapHarness } from './probe-fixture'

/**
 * **A PROBE, NOT A GATE** (`vite.config.ts`'s `PROBE_FILES`): what recording through the real `session-worker.ts`
 * costs, what the app's reply handling costs, what a step costs in the mounted app, and how much heap the page's runs
 * hold together, so that a change to the record loops, the replies, the per-step draw or the history budget is measured
 * against its base. Run by `pnpm run test:probe:record`.
 *
 * **EACH LINE'S TAG IS ITS CLASS**: a timing or a heap figure prints as `RUN`, the median and spread of its samples; a
 * value that must not vary prints as `FIXED`, pinned here and asserted equal to its pin in every sample, so that a
 * broken or drifted run fails rather than prints. A timing under 100 ms at the median is followed by a `SHORT` line.
 */

const RUNS = 5
/** Bounded so that a run that never ends is named here rather than by vitest's timeout. */
const RUN_MS = 120_000
const CASE_MS = 1_800_000

const textOf = (id: string): string => {
  const text = EXAMPLES.find((x) => x.id === id)?.text
  if (text === undefined) throw new Error(`no example ${id}`)
  return text
}
const FACT_12 = textOf('fact-12')

/**
 * **`sum_to(2750)`: THE RXM LEG'S FIRST FILL REACHES ITS WINDOW BEFORE ITS LOOP ENDS**, so (b) times a whole rxm
 * recording where (a)'s rxm leg ends after a few frames. A bound much lower lets the rxm leg end; one much higher makes
 * the λ leg refuse on depth, so it records one frame rather than its budget. Its outcomes below fail if either moves
 * past it.
 */
const SUM_TO_N = 2750
const SUM_TO = textOf('sum-to').replace('sum_to(5)', `sum_to(${SUM_TO_N})`)
if (!SUM_TO.endsWith(`sum_to(${SUM_TO_N})\n`)) throw new Error('sum-to.rxt no longer ends on sum_to(5)')

/**
 * The TM leg's encoding: a machine of characters takes far more steps on fact-12 than the symbolic one the site opens
 * on, so its recording is long enough to time.
 */
const ENCODING = 'binary'

/** The legs a compile of the page asks for with no CLIF or asm view shown, and the key each records under. */
const DEFAULT_LEGS: readonly LegWant[] = [
  { view: 'rxm', flags: '' },
  { view: 'tm', flags: flagsLineForTm(ENCODING, null) },
]
const keyOf = (leg: Leg): LegKey => (leg === 'tm' ? defaultTmKey(ENCODING, null) : defaultLegKey(leg))

type Compiled = Extract<RunReply, { kind: 'compiled' }>
type LegHeard = { ms: number; frames: number; replies: number; done: RecordEnd | null }
type Heard = {
  readonly compiledMs: number
  readonly compiled: Compiled
  readonly legs: Partial<Record<Leg, LegHeard>>
  readonly resultMs: number | null
}

/** What one leg of a case sends and how it stops, pinned, so that a drift on either side of a comparison fails there. */
type LegPin = { readonly frames: number; readonly replies: number; readonly done: RecordEnd | null }
/**
 * fact-12's three legs, as (a) records them and as (h) replays them: the legs a compile records at once, since CLIF
 * records only while a CLIF view is shown.
 */
const FACT_12_LEGS: Readonly<Record<EagerLeg, LegPin>> = {
  lambda: { frames: 1_291, replies: 6, done: null },
  rxm: { frames: 182, replies: 1, done: 'ended' },
  tm: { frames: 75_815, replies: 297, done: null },
}

/** A leg as heard, in `LegPin`'s shape, so that it compares with its pin whole. */
const heardOf = (h: Heard, leg: Leg) => {
  const l = h.legs[leg]
  return l === undefined ? undefined : { frames: l.frames, replies: l.replies, done: l.done }
}

/**
 * One run of `request` in a fresh worker, timed from its posting to `last`: the `result`, or that leg's frames reply
 * with a `done`. **A SMALL RUN GOES FIRST, UNTIMED**, so that the worker's load of the wasm is not in any figure.
 * `kept`, where given, takes every reply to `request`, in the order it came.
 */
function record(name: string, request: RunRequest, last: Leg | 'result', kept?: RunReply[]): Promise<Heard> {
  const worker = new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
  const legs: Partial<Record<Leg, LegHeard>> = {}
  let [t0, compiledMs, warming] = [0, Number.NaN, true]
  let compiled: Compiled | null = null
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      worker.terminate()
      reject(new Error(`${name}: no end after ${RUN_MS} ms`))
    }, RUN_MS)
    const end = (settle: () => void): void => {
      clearTimeout(timer)
      worker.terminate()
      settle()
    }
    const heard = (resultMs: number | null): void => {
      const c = compiled
      end(() =>
        c === null
          ? reject(new Error(`${name}: an end with no compiled`))
          : resolve({ compiledMs, compiled: c, legs, resultMs }),
      )
    }
    worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
      const now = performance.now()
      const r = e.data
      if (!warming) kept?.push(r)
      if (r.kind === 'no-session' || r.kind === 'worker-error') {
        end(() => reject(new Error(`${name}: ${r.kind}: ${JSON.stringify(r).slice(0, 400)}`)))
      } else if (warming) {
        if (r.kind !== 'result') return
        warming = false
        t0 = performance.now()
        worker.postMessage(request)
      } else if (r.kind === 'compiled') {
        compiledMs = now - t0
        compiled = r
        // COUNTED WITH THE LEG'S CHUNKS, which record on from step 1, so that a leg's frames are its whole recording,
        // which is what (h)'s rings hold.
        for (const [key, first] of Object.entries(r.first)) {
          if (first === null) continue
          const leg = legOfKey(key)
          const l = legs[leg] ?? { ms: Number.NaN, frames: 0, replies: 0, done: null }
          legs[leg] = l
          l.frames += 1
        }
      } else if (r.kind === 'frames') {
        const leg = r.leg
        const l = legs[leg] ?? { ms: Number.NaN, frames: 0, replies: 0, done: null }
        legs[leg] = l
        l.frames += r.frames.length
        l.replies += 1
        // THE LEG'S LAST CHUNK SO FAR, which is its fill's end once the `result` is in: a fill that reaches its window
        // says no end.
        l.ms = now - t0
        if (r.done === null) return
        l.done = r.done
        if (last === leg) heard(null)
      } else if (r.kind === 'result' && last === 'result') heard(now - t0)
    })
    worker.addEventListener('error', (e) => {
      e.preventDefault()
      const what = e instanceof ErrorEvent && e.message !== '' ? e.message : 'the worker did not load'
      end(() => reject(new Error(`${name}: ${what}`)))
    })
    worker.postMessage({ kind: 'compile', gen: 1, src: '40 + 2', legs: DEFAULT_LEGS } satisfies RunRequest)
  })
}

/** A timing's line: its median and spread over the samples, tagged `RUN`. */
function figure(name: string, format: (x: number) => string, xs: number[]): string {
  const [mid, lo, hi] = [median(xs), Math.min(...xs), Math.max(...xs)]
  return `RUN  ${name}: median=${format(mid)} spread=${format(lo)}-${format(hi).trim()}`
}
/** A timing in ms, which says so where its median is too short to compare. */
const timed = (name: string, xs: number[]): string =>
  figure(name, ms, xs) + (median(xs) < 100 ? `\nSHORT ${name}: median under 100 ms` : '')
/** A value that must not vary, printed once: its callers assert it equal to its pin in every sample first. */
const fixed = (name: string, value: number | string): string => `FIXED ${name}: ${value}`
/** A leg's pinned counts and stop, as `fixed` lines. */
const fixedLeg = (name: string, pin: LegPin): string[] => [
  fixed(`${name} frames`, pin.frames),
  fixed(`${name} replies`, pin.replies),
  fixed(`${name} done`, String(pin.done)),
]

type Case = {
  readonly id: string
  readonly request: () => Promise<RunRequest>
  readonly last: Leg | 'result'
  /** What each leg the case records sends and how it stops; a leg not named here must record nothing. */
  readonly legs: Partial<Record<Leg, LegPin>>
}

async function measure(c: Case): Promise<void> {
  const runs: Heard[] = []
  for (let r = 0; r < RUNS; r++) runs.push(await record(c.id, await c.request(), c.last))
  const legs = Object.keys(c.legs) as Leg[]
  for (const h of runs) {
    expect(Object.keys(h.legs).sort(), `${c.id}: the legs that recorded`).toEqual([...legs].sort())
    for (const leg of legs) expect(heardOf(h, leg), `${c.id}: ${leg}`).toEqual(c.legs[leg])
  }
  const rows = [
    timed(
      `${c.id} compiled ms`,
      runs.map((h) => h.compiledMs),
    ),
  ]
  for (const leg of legs)
    rows.push(
      timed(
        `${c.id} ${leg} last chunk ms`,
        runs.map((h) => h.legs[leg]?.ms ?? Number.NaN),
      ),
      ...fixedLeg(`${c.id} ${leg}`, c.legs[leg] as LegPin),
    )
  if (c.last === 'result')
    rows.push(
      timed(
        `${c.id} result ms`,
        runs.map((h) => h.resultMs ?? Number.NaN),
      ),
    )
  console.error(`\n${rows.join('\n')}\n`)
}

const compileRequest = (src: string) => async (): Promise<RunRequest> => ({
  kind: 'compile',
  gen: 2,
  src,
  legs: DEFAULT_LEGS,
})

const WORKER_CASES: readonly Case[] = [
  { id: '(a) fact-12', request: compileRequest(FACT_12), last: 'result', legs: FACT_12_LEGS },
  {
    id: `(b) sum_to(${SUM_TO_N})`,
    request: compileRequest(SUM_TO),
    last: 'result',
    legs: {
      lambda: { frames: 1_265, replies: 5, done: null },
      rxm: { frames: 36_922, replies: 145, done: null },
      tm: { frames: 74_803, replies: 293, done: null },
    },
  },
]

describe('recording through the session worker', () => {
  for (const c of WORKER_CASES) it(c.id, () => measure(c), CASE_MS)
})

/** The flag sets (i) opens together, the first of them the one set it compares the four with. */
const FLAG_SETS = ['', '-O1', '-O2', '-O2 --no-opt dce'] as const
/** Timed edits of each shape, after one round untimed. */
const EDITS = 25
const LARGEST = EXAMPLE_GROUPS.flatMap((g): readonly Example[] => g.examples).reduce((best, x) =>
  x.text.length > best.text.length ? x : best,
)

/**
 * **(i) FOUR FLAG SETS AGAINST ONE**: an edit of the largest example with no machine view open, one flag set open and
 * four, in one warm worker. **THE SHAPES TAKE TURNS**, so that a slow spell of the machine falls on each alike, and
 * each timed edit follows an untimed one of its own shape, since an edit also frees the session it replaces. An edit is
 * timed from its posting to its `compiled`, when the views redraw, and to its `result`, when every leg has filled.
 * **THE PROGRAM'S CORE IS COMPILED ONCE AN EDIT**, however many flag sets are open.
 */
describe('an edit with several flag sets open', () => {
  const rxm = (flags: string): LegWant => ({ view: 'rxm', flags })
  const tm = (flags: string): LegWant => ({
    view: 'tm',
    flags: `${flags} ${flagsLineForTm(ENCODING, null)}`.trim(),
  })
  const SHAPES: Readonly<Record<string, readonly LegWant[]>> = {
    'λ alone': [],
    'one rxm': FLAG_SETS.slice(0, 1).map(rxm),
    'four rxm': FLAG_SETS.map(rxm),
    'one rxm, one TM': FLAG_SETS.slice(0, 1).flatMap((f) => [rxm(f), tm(f)]),
    'four rxm, four TM': FLAG_SETS.flatMap((f) => [rxm(f), tm(f)]),
  }

  it(
    `(i) ${LARGEST.id}`,
    async () => {
      const worker = new Worker(new URL('./counted-session-worker.ts', import.meta.url), { type: 'module' })
      let gen = 0
      const edited = (legs: readonly LegWant[]): Promise<{ compiledMs: number; resultMs: number }> =>
        new Promise((resolve, reject) => {
          gen += 1
          let compiledMs = Number.NaN
          let cores = 0
          worker.onerror = () => reject(new Error('(i): the worker did not load'))
          worker.onmessage = (e: MessageEvent<RunReply | CoreCompiled>) => {
            const now = performance.now()
            const r = e.data
            if (r.kind === 'core-compiled') cores += 1
            else if (r.kind === 'no-session' || r.kind === 'worker-error')
              reject(new Error(`(i): ${JSON.stringify(r)}`))
            else if (r.kind === 'compiled') compiledMs = now - t0
            else if (r.kind === 'result') {
              // A THROW FROM HERE REACHES THE WORKER'S EVENT, not the case, which would wait out its bound.
              try {
                const machines = Object.entries(r.legs).filter(([key]) => legOfKey(key) !== 'lambda')
                expect(machines.length, '(i): the machine legs').toBe(legs.length)
                expect(cores, "(i): the compiles of the program's Core").toBe(1)
                for (const [key, leg] of machines) {
                  expect(leg.value, `(i): ${key}`).toEqual({ Value: { text: LARGEST.value } })
                }
                resolve({ compiledMs, resultMs: now - t0 })
              } catch (e) {
                reject(e)
              }
            }
          }
          const { text: src, language } = LARGEST
          const t0 = performance.now()
          const budget = legBudget(1 + legs.length)
          worker.postMessage({ kind: 'compile', gen, src, language, legs, budget } satisfies RunRequest)
        })
      try {
        const names = Object.keys(SHAPES)
        const samples = new Map(names.map((name) => [name, { compiled: [] as number[], result: [] as number[] }]))
        for (let round = 0; round <= EDITS; round++) {
          for (const name of names) {
            const legs = SHAPES[name] as readonly LegWant[]
            await edited(legs)
            const t = await edited(legs)
            if (round === 0) continue
            samples.get(name)?.compiled.push(t.compiledMs)
            samples.get(name)?.result.push(t.resultMs)
          }
        }
        const rows = [...samples].flatMap(([name, { compiled, result }]) => [
          timed(`(i) ${name}: compiled ms`, compiled),
          timed(`(i) ${name}: result ms`, result),
          fixed(`(i) ${name}: Core compiles an edit`, 1),
        ])
        console.error(`\n${rows.join('\n')}\n`)
      } finally {
        worker.terminate()
      }
    },
    CASE_MS,
  )
})

/** What the app's reply handling stores beside the legs, over a session with no view on the page. */
type Said = { program: ProgramResult | null; index: LinkIndex | null; dispatched: number }

/**
 * The app's reply handling over `session`, with no view on the page: the stand-ins are `replies.test.ts`' driver's, so
 * `draw` does nothing and a frame runs at once.
 */
function repliesOver(session: Session): { said: Said; shown: HTMLElement; onReply: (r: RunReply) => void } {
  const said: Said = { program: null, index: null, dispatched: 0 }
  const view = {
    dispatch: () => {
      said.dispatched += 1
    },
  } as unknown as EditorView
  const shown = document.createElement('section')
  const { onReply } = createReplies({
    session,
    results: shown,
    view: () => view,
    panes: new PaneCollection(),
    links: {
      setIndex: (index: LinkIndex | null) => {
        said.index = index
      },
    } as unknown as LinkWiring,
    trees: new LambdaTrees({ gen: 0, awaitingRun: false, tree: () => undefined }),
    draw: () => undefined,
    frame: (cb) => cb(),
    setProgram: (r) => {
      said.program = r
    },
    program: () => said.program,
  })
  return { said, shown, onReply }
}

/** A program each of whose runs records past a whole history, at `-O2` too, and whose λ term stays shallow. */
const LONG = {
  id: 'rounds(2000)',
  language: 'redextape',
  text: `fn sum_to(n: Nat) -> Nat {
    let mut acc = 0;
    while n > 0 {
        acc = acc + n;
        n = n - 1;
    }
    acc
}

fn rounds(m: Nat) -> Nat {
    let mut last = 0;
    while m > 0 {
        last = sum_to(50);
        m = m - 1;
    }
    last
}

rounds(2000)
`,
} as const

/** Today's page with a view of each kind open, its TM of `encoding`, and the runs three more flags lines add to it. */
const heldWith = (encoding: string): Readonly<Record<string, readonly LegWant[]>> => {
  const tm = flagsLineForTm(encoding, null)
  const other = encoding === SYMBOLIC ? ENCODING : SYMBOLIC
  const today: readonly LegWant[] = [
    { view: 'rxm', flags: '' },
    { view: 'tm', flags: tm },
    { view: 'clif', flags: lineFromSettings('clif', DEFAULT_SETTINGS) },
    { view: 'asm', flags: lineFromSettings('asm', DEFAULT_SETTINGS) },
  ]
  const withTm = (flags: string): readonly LegWant[] => [
    ...today,
    { view: 'rxm', flags: '-O2' },
    { view: 'tm', flags },
    { view: 'clif', flags: '-O2' },
  ]
  return {
    five: today,
    'eight, one more rxm, TM and clif': withTm(`-O2 ${tm}`),
    'eight, three more rxm': [...today, ...FLAG_SETS.slice(1).map((flags): LegWant => ({ view: 'rxm', flags }))],
    [`eight, one more rxm and clif, and a ${other} TM`]: withTm(flagsLineForTm(other, null)),
  }
}

/** A leg's recording as (j) finds it: its frames, what its ring was charged for them, and what they hold. */
type RingRead = {
  readonly key: LegKey
  readonly frames: number
  readonly charge: number
  readonly full: boolean
  readonly heap: number
}

/**
 * **(j) WHAT THE PAGE'S RUNS HOLD, FIVE AGAINST EIGHT**: the heap that `HISTORY_TOTAL_BYTES` is to bound, for the largest
 * example and for a program that fills every ring. Today's page wants five runs at most, so `view-legs.ts` is given the
 * wants here, each of a key of its own, with no view on the page: it splits the budget, names it to a real worker and
 * sets each ring's, as for a page that wants them. **ONCE FOR EACH ENCODING OF THE PAGE'S TM**: the site opens on the
 * symbolic one, whose frames hold another share of their charge than a character machine's.
 */
describe('the heap the runs hold together', () => {
  /**
   * `program` compiled in `worker` for λ and `legs`, and recorded until each ring is full or its run is over. A program
   * or a worker that fails ends the wait with its reason.
   */
  async function recorded(
    worker: Worker,
    program: Pick<Example, 'id' | 'text' | 'language'>,
    legs: readonly LegWant[],
  ) {
    let wants = legs.map(({ view, flags }): ViewWant => {
      const { key } = parseFlags(view, flags) as { key: LegKey }
      return { id: key, kind: view, key, flags }
    })
    let failed: string | null = null
    worker.onerror = () => {
      failed = 'the worker did not load'
    }
    const client: SessionClient = new SessionClient(
      worker,
      (r) => {
        if (r.kind === 'no-session' || r.kind === 'worker-error') failed = JSON.stringify(r)
        replies.onReply(r)
        viewLegs.heard(r)
      },
      () => undefined,
    )
    const session = createSession(client, {
      legs: [[LAMBDA_KEY, freshLeg('lambda', HISTORY_BYTES, { available: false, reason: '' })]],
    })
    const replies = repliesOver(session)
    const viewLegs = createViewLegs({
      session,
      wants: () => wants,
      shown: () => [],
      llvm: { shown: () => null, answer: () => null, want: () => undefined, unask: () => undefined },
      links: () => replies.said.index,
      linkSteps: () => ({ keep: () => undefined, take: () => undefined }),
      play: () => undefined,
      heads: () => undefined,
      moved: () => undefined,
    })
    const gen = client.supersede()
    const compile = viewLegs.compileWants()
    const charged = new Map<LegKey, number>()
    for (const [key, { hist }] of session.legs) {
      const push = hist.push.bind(hist)
      hist.push = (frame, bytes) => {
        charged.set(key, (charged.get(key) ?? 0) + bytes)
        push(frame, bytes)
      }
    }
    client.request(gen, program.text, compile.legs, program.language, 'curried', compile.budget)
    const full = (key: LegKey): boolean => (charged.get(key) ?? 0) >= session.leg(key).budget
    await until(
      () => {
        if (failed !== null) throw new Error(`(j) ${program.id}: ${failed}`)
        return [...session.legs].every(([key, leg]) => full(key) || leg.done !== null)
      },
      `(j) ${program.id}: ${legs.length + 1} runs`,
      RUN_MS,
    )
    /** Take `kind`'s runs off the page as it does when no view wants them. */
    const leave = (kind: Leg): void => {
      wants = wants.filter((w) => w.kind !== kind)
      viewLegs.reconcile()
    }
    return { session, said: replies.said, charged, full, leave }
  }

  /**
   * The heap after what is garbage is gone. **TWICE**, since a typed array is counted for one collection after it is
   * let go.
   */
  const collected = async (collect: () => void): Promise<number> => {
    await new Promise((r) => setTimeout(r, 200))
    collect()
    collect()
    return heapNow()
  }

  it.each([ENCODING, SYMBOLIC])(
    '(j) five runs and eight, the TM %s',
    async (encoding) => {
      const held = Object.entries(heldWith(encoding))
      await init()
      const collect = requireHeapHarness()
      const read = async (program: Pick<Example, 'id' | 'text' | 'language'>, legs: readonly LegWant[]) => {
        const base = await collected(collect)
        const worker = new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
        try {
          const { session, charged, full } = await recorded(worker, program, legs)
          expect(session.legs.size, '(j): the runs').toBe(legs.length + 1)
          for (const leg of session.legs.values())
            expect(leg.budget, '(j): a run’s share').toBe(legBudget(legs.length + 1))
          const total = (await collected(collect)) - base
          const rings: RingRead[] = []
          let left = total
          for (const [key, leg] of session.legs) {
            const frames = leg.hist.length
            leg.hist.clear()
            const after = (await collected(collect)) - base
            rings.push({ key, frames, charge: charged.get(key) ?? 0, full: full(key), heap: left - after })
            left = after
          }
          return { total, rest: left, rings }
        } finally {
          worker.terminate()
        }
      }

      const mb = (x: number): string => (x / 1e6).toFixed(2).padStart(7)
      for (const program of [LARGEST, LONG]) {
        const reads = new Map<string, Awaited<ReturnType<typeof read>>[]>(held.map(([name]) => [name, []]))
        for (let round = 0; round <= RUNS; round++) {
          for (const [name, legs] of held) {
            const r = await read(program, legs)
            if (program === LONG)
              expect(
                r.rings.every((ring) => ring.full),
                `(j) ${encoding}, ${name}: every ring full`,
              ).toBe(true)
            if (round > 0) reads.get(name)?.push(r)
          }
        }
        const five = reads.get('five') ?? []
        const rows = [...reads].flatMap(([name, of]) => {
          const tag = `(j) ${encoding}, ${program.id}, ${name}:`
          return [
            figure(
              `${tag} heap MB`,
              mb,
              of.map((r) => r.total),
            ),
            figure(
              `${tag} times five's`,
              (x) => x.toFixed(3),
              of.map((r, i) => r.total / (five[i]?.total ?? Number.NaN)),
            ),
            figure(
              `${tag} beside the rings MB`,
              mb,
              of.map((r) => r.rest),
            ),
            ...(of[0]?.rings ?? []).map(({ key, frames, charge, full }, i) =>
              figure(
                `${tag} ${key}, ${frames} frames charged ${mb(charge).trim()}${full ? ' (full)' : ''}, MB`,
                mb,
                of.map((r) => r.rings[i]?.heap ?? Number.NaN),
              ),
            ),
          ]
        })
        console.error(`\n${rows.join('\n')}\n`)
      }
    },
    CASE_MS,
  )

  const programOf = (id: string, language: string): Example => {
    const found = EXAMPLE_GROUPS.flatMap((g): readonly Example[] => g.examples).find(
      (x) => x.id === id && x.language === language,
    )
    if (found === undefined) throw new Error(`no example ${id} in ${language}`)
    return found
  }
  const listsOf = (rule: RuleView): unknown[][] =>
    'text' in rule ? [rule.parts, rule.writes] : [rule.read, rule.write, rule.moves]
  const setLists = (rule: RuleView, to: (list: unknown[]) => unknown[]): void => {
    const each = rule as unknown as Record<string, unknown[]>
    for (const name of 'text' in rule ? ['parts', 'writes'] : ['read', 'write', 'moves'])
      each[name] = to(each[name] as unknown[])
  }
  const eachRule = ({ states }: TmProgram, does: (rule: RuleView) => void): void => {
    for (const { rules } of states) for (const rule of rules) does(rule)
  }
  /** Have `machine` hold each list its rules have once, however many rules have an equal one. */
  const shareLists = (machine: TmProgram): void => {
    const held = new Map<string, unknown[]>()
    eachRule(machine, (rule) =>
      setLists(rule, (list) => {
        const text = JSON.stringify(list)
        const one = held.get(text) ?? list
        held.set(text, one)
        return one
      }),
    )
  }
  const countsOf = (machine: TmProgram): string => {
    const seen = new Set<string>()
    let [rules, text] = [0, 0]
    eachRule(machine, (rule) => {
      rules += 1
      if ('text' in rule) text += rule.text.length
      for (const list of listsOf(rule)) seen.add(JSON.stringify(list))
    })
    const names = machine.states.reduce((sum, s) => sum + s.name.length, 0)
    return (
      `${machine.states.length} states, ${rules} rules, ${machine.tapes} tapes, ${seen.size} lists that differ, ` +
      `${names} characters of names, ${text} of rules, ${machine.listing.length} lines`
    )
  }

  /**
   * **(k) WHAT IS BESIDE THE RINGS, BY WHAT HOLDS IT**: the heap that no history budget reaches, which comes almost all
   * with a TM of characters. A page's five runs are recorded as in (j), and what the page keeps for them is let go one
   * thing after another, so each figure is what the heap gave back and no estimate of a type's size.
   */
  it.each([ENCODING, 'unary', SYMBOLIC])(
    '(k) what is beside the rings, the TM %s',
    async (encoding) => {
      await init()
      const collect = requireHeapHarness()
      const mb = (x: number): string => (x / 1e6).toFixed(3).padStart(8)

      // THE INSTRUMENT FIRST: eight million bytes on the heap, and as many in a typed array, come and go in full.
      for (const [name, make] of [
        ['a list of a million doubles', () => new Array<number>(1e6).fill(0.5)],
        ['a typed array of two million ints', () => new Int32Array(2e6).fill(1)],
      ] as const) {
        const before = await collected(collect)
        const hold: { it: ArrayLike<number> | null } = { it: make() }
        const with8 = (await collected(collect)) - before
        expect(hold.it?.length, `(k): ${name}`).toBeGreaterThan(0)
        hold.it = null
        const without = (await collected(collect)) - before
        console.error(`(k) ${name}: ${mb(with8).trim()} MB held, ${mb(without).trim()} after`)
        expect(Math.abs(with8 - 8e6), `(k): ${name}, held`).toBeLessThan(5e4)
        expect(Math.abs(without), `(k): ${name}, let go`).toBeLessThan(5e4)
      }

      const tm = flagsLineForTm(encoding, null)
      const legs = heldWith(encoding).five as readonly LegWant[]
      const tmKey = defaultTmKey(encoding, null)
      /**
       * One reading of `program`: its parts let go one after another, or the TM's lists shared first, or the TM's run
       * taken off the page as the page does it.
       */
      const read = async (program: Example, way: 'parts' | 'shared' | 'left') => {
        const base = await collected(collect)
        const worker = new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
        const rows: [string, number][] = []
        let counts = ''
        try {
          const { session, said, leave } = await recorded(worker, program, legs)
          await until(() => said.program !== null, `(k) ${program.id}: the result`, RUN_MS)
          expect(session.legs.size, '(k): the runs').toBe(legs.length + 1)
          const machine = (): TmProgram => {
            const compiled = session.programOf<'tm'>(tmKey)
            if (compiled === null) throw new Error(`(k) ${program.id}: no ${tm} machine`)
            return compiled.program
          }
          counts = countsOf(machine())
          let left = (await collected(collect)) - base
          rows.push(['all', left])
          const gone = async (name: string, letGo: () => void): Promise<void> => {
            letGo()
            const now = (await collected(collect)) - base
            rows.push([name, left - now])
            left = now
          }
          if (way === 'left') {
            await gone('the TM run, taken off the page', () => leave('tm'))
            expect([session.legs.has(tmKey), session.legs.size], '(k): the runs left').toEqual([false, legs.length])
          }
          await gone('the rings', () => {
            for (const leg of session.legs.values()) leg.hist.clear()
          })
          rows.push(['beside the rings', left])
          if (way === 'shared') await gone('equal lists shared', () => shareLists(machine()))
          if (way !== 'left') {
            const none: never[] = []
            await gone('TM: the lists of its rules', () => eachRule(machine(), (rule) => setLists(rule, () => none)))
            await gone('TM: its rules', () => {
              for (const state of machine().states) state.rules = none
            })
            await gone('TM: the names of its states', () => {
              for (const state of machine().states) state.name = ''
            })
            await gone('TM: its states', () => {
              machine().states = none
            })
            await gone('TM: the rest of it', () => session.programs.delete(tmKey))
          }
          for (const key of [...session.programs.keys()])
            await gone(`the program of ${legOfKey(key)}`, () => session.programs.delete(key))
          await gone('the TM owners', () => said.index?.deleteTmOwner(tmKey))
          await gone('the rest of the link index', () => {
            said.index = null
          })
          await gone('the results', () => {
            said.program = null
          })
        } finally {
          worker.terminate()
        }
        const last = (await collected(collect)) - base
        rows.push(['left when all is gone', last])
        return { rows, counts }
      }

      for (const [id, language] of [
        ['map-fold', 'redextape_ml'],
        ['first-big', 'redextape_ml'],
        ['shapes', 'redextape_c'],
        ['sum-to', 'redextape'],
      ] as const) {
        const program = programOf(id, language)
        const reads = { parts: [], shared: [], left: [] } as Record<
          'parts' | 'shared' | 'left',
          Awaited<ReturnType<typeof read>>[]
        >
        for (let round = 0; round <= 3; round++)
          for (const way of ['parts', 'shared', 'left'] as const) {
            const r = await read(program, way)
            if (round > 0) reads[way].push(r)
          }
        const lines = [fixed(`(k) ${encoding}, ${id}.${language}`, reads.parts[0]?.counts ?? '')]
        for (const [way, of] of Object.entries(reads))
          for (const [i, [name]] of (of[0]?.rows ?? []).entries())
            lines.push(
              figure(
                `(k) ${encoding}, ${id}.${language}, ${way}: ${name}, MB`,
                mb,
                of.map((r) => r.rows[i]?.[1] ?? Number.NaN),
              ),
            )
        console.error(`\n${lines.join('\n')}\n`)
      }
    },
    CASE_MS,
  )
})

/** How many replays of the capture make one (h) sample: enough that each sample is a timed loop of at least 100 ms. */
const REPLAYS = 200

/**
 * One replay of `capture` through a fresh `onReply`, timed, then checked: each leg's ring holds the frames the capture
 * carried, and the `compiled` and `result` arms ran. A session with a ring per leg and no view on the page.
 */
function replay(capture: readonly RunReply[]): number {
  const session: Session = createSession(fakeClient(), {
    legs: [
      [defaultLegKey('lambda'), legState<LambdaState>(false, HISTORY_BYTES)],
      [defaultLegKey('rxm'), legState<RxmState>(false, HISTORY_BYTES)],
      [keyOf('tm'), legState<TmState>(false, HISTORY_BYTES)],
      [defaultLegKey('clif'), legState<ClifState>(false, HISTORY_BYTES)],
      [defaultLegKey('asm'), legState<AsmState>(false, HISTORY_BYTES)],
    ],
  })
  const { said, shown, onReply } = repliesOver(session)
  const t0 = performance.now()
  for (const r of capture) onReply(r)
  const t = performance.now() - t0
  for (const leg of EAGER_LEGS) {
    const l = session.leg(keyOf(leg))
    expect({ frames: l.hist.length, done: l.done }, `(h): ${leg}'s ring`).toEqual({
      frames: FACT_12_LEGS[leg].frames,
      done: FACT_12_LEGS[leg].done,
    })
  }
  expect(said.dispatched, "(h): the compiled arm's dispatch").toBe(1)
  expect(
    [session.programOf(keyOf('tm')) === null, session.programOf(keyOf('rxm')) === null],
    '(h): the machines kept',
  ).toEqual([false, false])
  expect([said.program?.kind, shown.dataset.state], '(h): the result arm').toEqual(['result', 'idle'])
  return t
}

/**
 * **(h) THE APP'S REPLY HANDLING, OVER THE REPLIES OF ONE REAL RUN**: fact-12's, as (a) records it, captured once in an
 * untimed run and handed to `onReply` in the order they came. It times what the page does with each reply, the frames
 * pushed and charged and the `compiled` and `result` arms, apart from the worker that sends them, which (a) times.
 */
describe("the app's reply handling", () => {
  it(
    "(h) replays fact-12's replies through onReply",
    async () => {
      const id = "(h) fact-12's replies"
      const capture: RunReply[] = []
      const heard = await record(`${id}: the capture`, await compileRequest(FACT_12)(), 'result', capture)
      for (const leg of EAGER_LEGS) expect(heardOf(heard, leg), `${id}: ${leg}`).toEqual(FACT_12_LEGS[leg])
      const kinds: Record<string, number> = {}
      for (const r of capture) {
        const kind = r.kind === 'frames' ? `${r.leg} frames` : r.kind
        kinds[kind] = (kinds[kind] ?? 0) + 1
      }
      expect(kinds, `${id}: the capture`).toEqual({
        compiled: 1,
        'lambda frames': FACT_12_LEGS.lambda.replies,
        'rxm frames': FACT_12_LEGS.rxm.replies,
        'tm frames': FACT_12_LEGS.tm.replies,
        result: 1,
      })
      const samples: number[] = []
      for (let r = 0; r < RUNS; r++) {
        let t = 0
        for (let i = 0; i < REPLAYS; i++) t += replay(capture)
        samples.push(t)
      }
      const rows = [
        timed(`${id} replay ms`, samples),
        fixed(`${id} replays a sample`, REPLAYS),
        fixed(`${id} replies`, capture.length),
        ...EAGER_LEGS.map((leg) => fixed(`${id} ${leg} frames`, FACT_12_LEGS[leg].frames)),
      ]
      console.error(`\n${rows.join('\n')}\n`)
    },
    CASE_MS,
  )
})

/** A walk's cap on its steps, and the readouts it walks by. */
const K_CAP = 300
const MODES = ['strip', 'inspector'] as const
type Mode = (typeof MODES)[number]
/** Per step to a microsecond, where `ms` would round a step's cost to a tenth of a millisecond. */
const perStep = (x: number): string => x.toFixed(3).padStart(7)

/** The page's requests and the worker's replies, heard from before the mount: the newest step each leg recorded. */
let heard: Message[] = []

/** A view's newest step and its walk's K, pinned: K is the newest step, at most `K_CAP`. */
type WalkPin = { readonly newest: number; readonly k: number }
/** Each view's walk over fact-12. */
const WALKS: Readonly<Record<EagerLeg, WalkPin>> = {
  lambda: { newest: 1_290, k: 300 },
  tm: { newest: 75_814, k: 300 },
  rxm: { newest: 181, k: 181 },
}

/**
 * **THE READOUT IS THE ONE THE WALK NAMES, CHECKED BEFORE IT IS TIMED**: `clickWorkspaceItem` does nothing where its
 * switch is missing, and a walk over the wrong readout would time it without a sign.
 */
function expectReadout(leaf: string, mode: Mode): void {
  const [want, other] = mode === 'inspector' ? ['row', 'segment'] : ['segment', 'row']
  const shown = results()
  expect(shown.querySelectorAll(`:scope > .${want}`).length, `${leaf}: the ${mode}'s lines`).toBeGreaterThan(0)
  expect(shown.querySelectorAll(`:scope > .${other}`).length, `${leaf}: lines not the ${mode}'s`).toBe(0)
  expect(shown.dataset.describes, `${leaf}: what the readout describes`).toBe('program')
}

type Walk = { readonly newest: number; readonly k: number; readonly ms: number }

/**
 * **K SYNCHRONOUS `.click()`S ON THE VIEW'S ▶, FROM STEP 0**, each a `forward` and a `draw()`, timed together. A
 * synthetic click is right here: it times the handler and the draw, and no gesture is under test. The readout must
 * name step K after. **↺ GOES BEFORE THE FOCUS**: at the newest step of a recording that ended, ▶ is off, and a button
 * that is off takes no focus.
 */
function walk(leaf: string, mode: Mode, pin: WalkPin): Walk {
  const pane = paneOrThrow(leaf)
  const [forward, restart] = [controlIn(pane, '▶'), controlIn(pane, '↺')]
  if (forward === undefined || restart === undefined) throw new Error(`${leaf} has no ▶ or ↺`)
  const newest = newestIn(framesOfCompile(heard, leaf.replace(/-\d+$/, '') as Leg))
  const k = Math.min(newest, K_CAP)
  expect({ newest, k }, `${leaf}: its newest step and K`).toEqual(pin)
  restart.click()
  expect(stepOfLine(stepLineOf(leaf)), `${leaf}: the walk's start`).toBe(0)
  forward.focus()
  expect(document.activeElement === forward, `${leaf}: the focus on its ▶`).toBe(true)
  expectReadout(leaf, mode)
  const t0 = performance.now()
  for (let i = 0; i < k; i++) forward.click()
  const t = performance.now() - t0
  expect(stepOfLine(stepLineOf(leaf)), `${leaf}: the step after ${k} presses of ▶`).toBe(k)
  return { newest, k, ms: t }
}

/**
 * **ONE MOUNT FOR THE FILE, AND EACH RUN ON A FRESH COMPILE**: `main()` runs once, at its module's import, so the
 * app cannot be mounted again on this page. Each run compiles another program and then fact-12, so that every leg
 * records from nothing again.
 */
describe('stepping in the mounted app', () => {
  let view: EditorView
  const views = { lambda: 'lambda-0', tm: 'tm-0', rxm: 'rxm-0' } as const

  beforeAll(async () => {
    localStorage.removeItem(LAYOUT_STORAGE_KEY)
    heard = hearSessionWorkers().heard
    await mountAt(1280, 896)
    view = await (await import('../../src/main')).ready
    await showWideDefault()
    await chooseEncoding(ENCODING)
  }, CASE_MS)

  const fresh = async (): Promise<void> => {
    // WHAT AN EARLIER RUN HEARD IS NEVER READ AGAIN, and its frames would stay held beside the ones measured.
    heard.length = 0
    await compile(view, '40 + 2')
    await compile(view, FACT_12)
    await until(stateIdle, 'fact-12’s first fills', RUN_MS)
  }

  /** `RUNS` runs of `body`, each giving a walk per name, printed as figures. */
  const steps = async (id: string, body: () => Promise<Record<string, Walk>>): Promise<void> => {
    const walks: Record<string, Walk>[] = []
    for (let r = 0; r < RUNS; r++) walks.push(await body())
    const rows: string[] = []
    for (const name of Object.keys(walks[0] ?? {})) {
      const of = walks.map((w) => w[name] as Walk)
      rows.push(
        figure(
          `${id} ${name} ms per step`,
          perStep,
          of.map((w) => w.ms / w.k),
        ),
        timed(
          `${id} ${name} walk ms`,
          of.map((w) => w.ms),
        ),
        fixed(`${id} ${name} newest step`, of[0]?.newest ?? Number.NaN),
        fixed(`${id} ${name} steps`, of[0]?.k ?? Number.NaN),
      )
    }
    console.error(`\n${rows.join('\n')}\n`)
  }

  it(
    '(e) steps the program, in each view and each readout',
    async () => {
      await steps('(e) program', async () => {
        await fresh()
        const out: Record<string, Walk> = {}
        for (const mode of MODES) {
          clickWorkspaceItem(`[data-switch="readout"][data-value="${mode}"]`)
          for (const leg of ['lambda', 'tm', 'rxm'] as const) out[`${leg} ${mode}`] = walk(views[leg], mode, WALKS[leg])
        }
        clickWorkspaceItem('[data-switch="readout"][data-value="strip"]')
        return out
      })
    },
    CASE_MS,
  )
})
