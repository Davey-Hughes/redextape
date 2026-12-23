import { legOfKey } from '../../src/flag-keys'
import {
  type EagerLeg,
  type FramesReply,
  LEG_FRAME_BYTES,
  type Leg,
  type LegFrame,
  type RecordEnd,
  type RunReply,
  type RunRequest,
} from '../../src/protocol'
import { chargedOf, fillEndIn, paceRuns } from './harness'
import { until } from './until'

/** The step-0 frame of `leg` that the `compiled` reply among `replies` carried, as a list of none or one. */
export function builtFirst<K extends EagerLeg>(replies: readonly RunReply[], leg: K): LegFrame[K][] {
  const built = replies.find((r) => r.kind === 'compiled')
  if (built?.kind !== 'compiled') return []
  const key = Object.keys(built.first).find((k) => legOfKey(k) === leg)
  const first = key === undefined ? null : (built.first[key] as LegFrame[K] | null)
  return first === null ? [] : [first]
}

/** A reply's generation; `null` for a load's, which speaks of a package the worker holds rather than of a run. */
export const genOf = (r: RunReply): number | null => ('gen' in r ? r.gen : null)

export const compile = (src: string, gen = 1, encoding = 'unary'): RunRequest => ({
  kind: 'compile',
  gen,
  src,
  legs: [
    { view: 'rxm', flags: '' },
    { view: 'tm', flags: `--encoding ${encoding}` },
  ],
})

/** A recording is waited on in stages of this many frames, each within `until`'s one bound. */
export const STAGE = 37_000

type ResultReply = Extract<RunReply, { kind: 'result' }>

/** One chunk as `watch` keeps it: its place among the replies, its leg, generation and epoch, steps, charge and end. */
type Chunk = {
  at: number
  leg: Leg
  gen: number
  epoch: number
  steps: number[]
  /** The chunk's charge, and its last frame's, each frame's by its leg's `LEG_FRAME_BYTES`. */
  bytes: number
  tail: number
  done: RecordEnd | null
}

/** The charges of `reply`'s frames, in order. */
const chargesOf = <L extends Leg>(reply: FramesReply<L>): number[] => reply.frames.map(LEG_FRAME_BYTES[reply.leg])

/** The charge of the step-0 frame the `compiled` reply among `replies` carried for `leg`, 0 for none. */
export const firstCharge = <K extends EagerLeg>(replies: readonly RunReply[], leg: K): number =>
  builtFirst(replies, leg).reduce((sum, f) => sum + LEG_FRAME_BYTES[leg](f), 0)

/**
 * A worker and every reply it posts, for cases that post as they go. Each wait uses `until` in stages of `STAGE`
 * frames, so a long recording is waited on as long as it moves and a stage that records nothing fails. With
 * `light`, keep only steps and charges for TM and rxm frames: those legs post too many frames to keep whole.
 */
export function watch({
  light = false,
  capped = false,
  worker: suppliedWorker,
}: {
  light?: boolean
  capped?: boolean
  worker?: Worker
} = {}) {
  const worker =
    suppliedWorker ??
    (capped
      ? new Worker(new URL('./capped-session-worker.ts', import.meta.url), { type: 'module' })
      : new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' }))
  paceRuns(worker)
  const replies: RunReply[] = []
  const recorded: Chunk[] = []
  let frames = 0
  let error: string | null = null
  worker.addEventListener('message', (e: MessageEvent<RunReply>) => {
    const r = e.data
    if (r.kind === 'worker-error') error = r.message
    if (r.kind === 'frames') {
      frames += r.frames.length
      const charges = chargesOf(r)
      recorded.push({
        at: replies.length,
        leg: r.leg,
        gen: r.gen,
        epoch: r.epoch,
        steps: r.frames.map((f) => f.step),
        bytes: charges.reduce((sum, c) => sum + c, 0),
        tail: charges.at(-1) ?? 0,
        done: r.done,
      })
    }
    replies.push(light && r.kind === 'frames' && r.leg !== 'lambda' ? { ...r, frames: [] } : r)
  })
  /** Until `holds`, in stages; a `worker-error` ends the wait and fails it. */
  const settle = async (holds: () => boolean, what: string): Promise<void> => {
    const over = () => holds() || error !== null
    for (let from = frames; !over(); from = frames) await until(() => over() || frames >= from + STAGE, what)
    if (error !== null) throw new Error(`the worker threw: ${error}`)
  }
  /** `leg`'s chunks of generation `gen` under `epoch`, in order. */
  const chunksOf = (leg: Leg, epoch = 0, gen = 1): Chunk[] =>
    recorded.filter((c) => c.leg === leg && c.epoch === epoch && c.gen === gen)
  /** Post `req`, and wait for a reply `answers` says is its: the worker posts it after every chunk it posted before. */
  const roundTrip = async (req: RunRequest, answers: (r: RunReply) => boolean, what: string): Promise<void> => {
    const before = replies.filter(answers).length
    worker.postMessage(req)
    await settle(() => replies.filter(answers).length > before, what)
  }
  return {
    worker,
    replies,
    post: (req: RunRequest) => worker.postMessage(req),
    settle,
    results: () => replies.filter((r): r is ResultReply => r.kind === 'result'),
    chunks: chunksOf,
    /** The newest step `leg` has recorded under `epoch`, -1 before any. */
    newest: (leg: Leg, epoch = 0, gen = 1): number =>
      chunksOf(leg, epoch, gen)
        .findLast((c) => c.steps.length > 0)
        ?.steps.at(-1) ?? -1,
    /**
     * The chunk that ended `leg`'s fill under `epoch` (`fillEndIn`), a build's charged from the step-0 frame its
     * `compiled` reply carried.
     */
    fillEnd: (leg: EagerLeg, epoch = 0, gen = 1): Chunk | undefined => {
      const built = replies.filter((r) => genOf(r) === gen)
      const all = chunksOf(leg, epoch, gen)
      return all[fillEndIn(all, epoch === 0 ? firstCharge(built, leg) : 0)]
    },
    /** A `lambda-tree` round trip at `step` for generation `gen`, whose λ leg must be there to answer. */
    tree: (what: string, gen = 1, step = 0) =>
      roundTrip({ kind: 'lambda-tree', gen, step, budget: 100 }, (r) => r.kind === 'lambda-tree', what),
    /** A `clif-load` round trip, which the worker answers whatever it holds. */
    loaded: (what: string) =>
      roundTrip({ kind: 'clif-load', gen: 1 }, (r) => r.kind === 'clif-load' && r.state !== 'loading', what),
  }
}

/** `leg`'s chunks recorded under `epoch`, in order. */
const chunks = (replies: readonly RunReply[], leg: Leg, epoch: number): FramesReply[] =>
  replies.filter((r): r is FramesReply => r.kind === 'frames' && r.leg === leg && r.epoch === epoch)

/** Whether `leg`'s recording under `epoch` has stopped. */
export const stopped = (replies: readonly RunReply[], leg: Leg, epoch: number): boolean =>
  (chunks(replies, leg, epoch).at(-1)?.done ?? null) !== null

/**
 * `leg`'s frames under `epoch` up to its fill's end, and how that ended: an end of the leg, or `null` at its window.
 * **A BUILD'S FILL STARTS WITH THE STEP-0 FRAME ITS `compiled` REPLY CARRIED**, its chunks recording on from step 1,
 * and is charged from it; a rewind's chunks carry their step 0 themselves.
 */
export const fill = (
  replies: readonly RunReply[],
  leg: EagerLeg,
  epoch: number,
): { frames: unknown[]; done: RecordEnd | null } => {
  const all = chunks(replies, leg, epoch)
  const end = fillEndIn(all.map(chargedOf), epoch === 0 ? firstCharge(replies, leg) : 0)
  const taken = end === -1 ? all : all.slice(0, end + 1)
  const first = epoch === 0 ? builtFirst(replies, leg) : []
  return { frames: [...first, ...taken.flatMap((c): unknown[] => c.frames)], done: taken.at(-1)?.done ?? null }
}
