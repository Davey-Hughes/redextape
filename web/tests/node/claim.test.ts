import { describe, expect, it } from 'vitest'
import { DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import { type Claim, claimLive, liveHandle, type Occupant } from '../../src/claim'
import {
  DEFAULT_LLVM_KEY,
  DEFAULT_RXM_KEY,
  defaultAsmKey,
  defaultClifKey,
  defaultTmKey,
  LAMBDA_KEY,
  type LegKey,
} from '../../src/flag-keys'
import { EAGER_LEGS, LEGS } from '../../src/legs'
import { HISTORY_BYTES, type Leg, type LegFrame } from '../../src/protocol'
import { type RecordLeg, Streams } from '../../src/streams'

const KEY_OF: Record<Leg, LegKey> = {
  lambda: LAMBDA_KEY,
  rxm: DEFAULT_RXM_KEY,
  tm: defaultTmKey('unary', null),
  clif: defaultClifKey('as-built'),
  asm: defaultAsmKey(DEFAULT_ASM_CONFIG),
  llvm: DEFAULT_LLVM_KEY,
}

/**
 * `claimLive`'s and `liveHandle`'s contracts, against fakes that note every call in one log, in the order made. The
 * books are a stream engine's over a fake host, set by a build still filling and every leg's epoch raised, so a claim
 * that skipped the reset would leave them set, and the build's wait unsettled.
 */

/** A leg that never ends, one byte a frame: a build of it is still in its first fill. */
const endless = <K extends Leg>(leg: K): RecordLeg<K, object> => ({
  key: KEY_OF[leg],
  leg,
  budget: HISTORY_BYTES,
  handle: () => ({}),
  available: () => true,
  frame: () => ({ step: 0 }) as unknown as LegFrame[K],
  bytes: () => 1,
  step: () => true,
  end: () => 'ended',
  raise: () => {},
  rewind: () => {},
})

/**
 * An engine whose eager legs are in a first fill that waits on a yield never let go, and every leg's epoch is 2; its
 * `results` and whether its build's wait has settled.
 */
function setStreams() {
  const epoch = new Map<LegKey, number>()
  const results: number[] = []
  const streams = new Streams({
    epoch: (key) => epoch.get(key) ?? 0,
    owns: () => true,
    post: () => {},
    yieldToEventLoop: () => new Promise<void>(() => {}),
    memory: () => 0,
    result: (gen) => results.push(gen),
    failed: () => {},
  })
  const build = { settled: false }
  void streams
    .build(1, [endless('lambda'), endless('rxm'), endless('tm')], () => {})
    .then(() => {
      build.settled = true
    })
  for (const leg of LEGS) epoch.set(KEY_OF[leg], 2)
  /** One leg's books: its epoch, mode and whether it is in a first fill. */
  const booksOf = (leg: Leg) => {
    const key = KEY_OF[leg]
    return { epoch: epoch.get(key) ?? 0, mode: streams.mode(key), filling: streams.filling()[key] ?? false }
  }
  const resetBooks = () => {
    epoch.clear()
    streams.reset()
  }
  return { streams, booksOf, resetBooks, results, build }
}

/** Which of set and reset every leg's books are, or `mixed`. */
function booksState(booksOf: (leg: Leg) => unknown): string {
  const isEager = (leg: Leg) => (EAGER_LEGS as readonly Leg[]).includes(leg)
  const set = (leg: Leg) => ({
    epoch: 2,
    mode: isEager(leg) ? 'follow' : 'ended',
    filling: isEager(leg),
  })
  const reset = { epoch: 0, mode: 'ended', filling: false }
  const all = (books: (leg: Leg) => unknown) =>
    LEGS.every((leg) => JSON.stringify(booksOf(leg)) === JSON.stringify(books(leg)))
  return all(set) ? 'set' : all(() => reset) ? 'reset' : 'mixed'
}

describe('claimLive', () => {
  it("waits for the module, then drops the occupant, resets every leg's books and forgets the result", async () => {
    const log: string[] = []
    const { booksOf, resetBooks, results, build } = setStreams()
    let open = (): void => {}
    const claim: Claim = {
      ready: new Promise<void>((resolve) => {
        open = resolve
      }),
      dropLive: () => log.push(`drop, books ${booksState(booksOf)}`),
      resetBooks,
      forgetResult: () => log.push(`forget, books ${booksState(booksOf)}`),
    }

    const claimed = claimLive(claim)
    await Promise.resolve()
    expect(log).toEqual([])
    expect(build.settled, 'precondition: the build waits on its fills').toBe(false)
    open()
    await claimed
    await new Promise((resolve) => setTimeout(resolve, 0))

    expect(log).toEqual(['drop, books set', 'forget, books reset'])
    expect(build.settled, "the build's wait, let go by the reset").toBe(true)
    expect(results, 'a reset posts no result').toEqual([])
  })
})

describe('liveHandle', () => {
  it("answers the session the generation asked for built, and null for another generation's or for none", () => {
    const occupants: [string, Occupant<string> | null][] = [
      ['session', { gen: 1, session: 'session' }],
      ['older session', { gen: 0, session: 'session' }],
      ['nothing', null],
    ]

    const answers = occupants.map(([name, live]) => [name, liveHandle(live, 1)])

    expect(answers).toEqual([
      ['session', 'session'],
      ['older session', null],
      ['nothing', null],
    ])
  })
})
