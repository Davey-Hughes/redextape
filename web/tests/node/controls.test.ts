import { describe, expect, it } from 'vitest'
import { canRecordFurther, controlState, stepsOff } from '../../src/controls'
import type { RecordEnd } from '../../src/protocol'
import { legView as view } from '../browser/harness'
import { REMOVED_STEP_WORDS } from '../removed-wording'

describe('controlState', () => {
  it('disables everything for a declined leg and shows the reason', () => {
    const c = controlState(view({ available: false, reason: 'the λ backend does not support unbound `n`', length: 0 }))
    expect(c.canBack).toBe(false)
    expect(c.canForward).toBe(false)
    expect(c.canToNewest).toBe(false)
    expect(c.canPlay).toBe(false)
    expect(c.continueLabel).toBeNull()
    expect(c.stepText).toBe('the λ backend does not support unbound `n`')
  })

  it('offers back only once there is somewhere to go back to', () => {
    expect(controlState(view()).canBack).toBe(false)
    expect(controlState(view({ length: 3, head: 1 })).canBack).toBe(true)
    // {length:3, head:2} is where the two formulas disagree: `head > 0` is true, `head < length-1`
    // is false. Without it, canBack and canForward could be swapped and no test would notice.
    expect(controlState(view({ length: 3, head: 2 })).canBack).toBe(true)
  })

  it('offers forward while frames remain ahead of the head', () => {
    expect(controlState(view({ length: 3, head: 1, done: 'ended' })).canForward).toBe(true)
    expect(controlState(view({ length: 3, head: 2, done: 'ended' })).canForward).toBe(false)
  })

  // **▶ IS PRESSABLE AT THE NEWEST STEP WHILE A NEXT STEP IS STILL TO COME**: the press owes the leg that step, and ▶
  // then waits for it, off, until the step is paid.
  it('keeps forward live at the newest step of a run still recording until it owes the next step', () => {
    expect(controlState(view({ length: 3, head: 2 })).canForward).toBe(true)
    expect(controlState(view({ length: 3, head: 2, stepOwed: true })).canForward).toBe(false)
    expect(controlState(view({ length: 3, head: 2, awaitingRun: true })).canForward).toBe(false)
  })

  /**
   * **`⏭` RUNS A RECORDING NOT ENDED** (hidden-recording spec §4.1), so it is live at the newest kept frame while `done`
   * is `null` and no compile is awaited, and while its run goes on, which its press stops.
   */
  it('offers ⏭ ahead of the newest kept frame, at the newest of a recording not ended, and while it runs', () => {
    expect(controlState(view({ length: 3, head: 0, done: 'ended' })).canToNewest).toBe(true)
    expect(controlState(view({ length: 3, head: 1, done: 'ended' })).canToNewest).toBe(true)
    expect(controlState(view({ length: 3, head: 2, done: 'ended' })).canToNewest).toBe(false)
    expect(controlState(view({ length: 3, head: 2 })).canToNewest, 'done null').toBe(true)
    expect(controlState(view({ length: 3, head: 2, done: 'capped' })).canToNewest).toBe(false)
    expect(controlState(view({ length: 3, head: 2, awaitingRun: true })).canToNewest, 'recompiling').toBe(false)
    expect(controlState(view({ length: 3, head: 2, done: 'ended', running: true })).canToNewest, 'running').toBe(true)
    expect(controlState(view({ length: 0, head: 0 })).canToNewest).toBe(false)
  })

  it('keeps forward live at the frontier when there is more to record', () => {
    expect(controlState(view({ length: 3, head: 2, done: 'capped' })).canForward).toBe(true)
    expect(controlState(view({ length: 3, head: 2, done: 'ended' })).canForward).toBe(false)
    expect(controlState(view({ length: 3, head: 2, done: 'depth-refused' })).canForward).toBe(false)
    expect(controlState(view({ available: false, length: 0, head: 0, done: 'capped' })).canForward).toBe(false)
  })

  it('labels the continue button continue at a cap stop', () => {
    const c = controlState(view({ done: 'capped', length: 500, head: 499, newestStep: 499 }))
    expect(c.continueLabel).toBe('continue')
  })

  // THE TRAP. `LambdaCursor::raise_cap` refuses to clear `depth_capped` (its own doc in `trace.rs`,
  // and `RunStatus::DepthRefused`'s in `redextape-wire`), so raising the cap provably cannot help. An
  // affordance here would be a lie the UI tells on the backend's behalf — so there is no affordance
  // at all, not a disabled one.
  it('offers NO continue affordance for a depth refusal', () => {
    const c = controlState(view({ done: 'depth-refused', length: 9, head: 8, newestStep: 8 }))
    expect(c.continueLabel).toBeNull()
    expect(c.stepText).toContain('deeper than')
  })

  // THE RXM LEG'S FULL CAPS ARE THE DEPTH REFUSAL'S KIND (Plan 7 part 5 spec amendment 10): raising the step cap
  // leaves the stack, the heap or the saved frames exactly as full, so there is no continue — and the line says which.
  it.each([
    ['stack-full', 'the call stack is full'],
    ['heap-full', 'the heap is full'],
    ['memory-full', 'its saved call frames are full'],
    ['memory-limit', 'the term has grown past the memory limit'],
  ] as const)('offers NO continue for %s, and names the cap', (done, words) => {
    const c = controlState(view({ done, length: 9, head: 8, currentStep: 8, newestStep: 8 }))
    expect(c.continueLabel).toBeNull()
    expect(c.canForward).toBe(false)
    expect(c.stepText).toBe(`step 8 of 8 — ${words}`)
  })

  it('offers nothing to continue once the run ended', () => {
    const c = controlState(view({ done: 'ended', length: 8, head: 7, newestStep: 7 }))
    expect(c.continueLabel).toBeNull()
  })

  /** **TM AND RXM READ THE RUN'S LENGTH COMPILE FOUND**, not the newest step recorded so far (spec §4.2). */
  it("reads a TM or rxm line as step C of the run's length while its recording goes on", () => {
    const tm = view({ total: 1_000_008, length: 5, head: 2, currentStep: 2, newestStep: 4 })
    expect(controlState(tm).stepText).toBe('step 2 of 1,000,008')
  })

  it("reads of T+ past a capped compile's cap until the recording ends, and of N once it ends", () => {
    const past = { total: 5_000_000, totalCapped: true, evicted: true, length: 100, head: 50, oldestStep: 5_099_950 }
    expect(controlState(view({ ...past, currentStep: 5_100_000, newestStep: 5_100_049 })).stepText).toBe(
      'step 5,100,000 of 5,000,000+',
    )
    const ended = view({ ...past, done: 'ended', currentStep: 5_200_000, newestStep: 5_200_049 })
    expect(controlState(ended).stepText).toBe('step 5,200,000 of 5,200,049')
  })

  /** **λ AND CLIF HAVE NO LENGTH FROM COMPILE**, so their line says how far the run goes only once it has ended. */
  it('reads a λ or clif line as step C until its recording ends, then step C of N', () => {
    const lambda = { length: 100, head: 40, currentStep: 40, newestStep: 99 }
    expect(controlState(view(lambda)).stepText).toBe('step 40')
    expect(controlState(view({ ...lambda, newestStep: 2316, done: 'ended' })).stepText).toBe('step 40 of 2,316')
  })

  it('reads not run for a leg with no frames and no rewind', () => {
    expect(controlState(view({ length: 0, total: 1_000_008 })).stepText).toBe('not run')
  })

  /**
   * **A STOP SHOWS WHERE THE HEAD MEETS IT** (spec §11 call 12): the lookahead reaches the cap before the head does, and
   * the line and the continue button say nothing of it until the head is on the newest kept step.
   */
  it('shows the stop reason and continue only at the newest kept step', () => {
    const capped = { done: 'capped', total: 5_000_000, totalCapped: true, length: 5, newestStep: 5_000_000 } as const
    const behind = controlState(view({ ...capped, head: 3, currentStep: 4_999_999 }))
    expect({ stepText: behind.stepText, continueLabel: behind.continueLabel }).toEqual({
      stepText: 'step 4,999,999 of 5,000,000+',
      continueLabel: null,
    })
    const at = controlState(view({ ...capped, head: 4, currentStep: 5_000_000 }))
    expect({ stepText: at.stepText, continueLabel: at.continueLabel }).toEqual({
      stepText: 'step 5,000,000 of 5,000,000+ — stopped at the step cap',
      continueLabel: 'continue',
    })
  })

  /** **` …` SAYS A NEXT STEP IS TO COME**, so it shows only where the head waits for one. */
  it('ends the line in … only while waiting, on a ring past its first chunk', () => {
    const views = [
      view({ length: 5, head: 4, currentStep: 4, newestStep: 4 }),
      view({ length: 5, head: 4, currentStep: 4, newestStep: 4, total: 1_000_008 }),
      view({ length: 5, head: 3, currentStep: 3, newestStep: 4 }),
      view({ length: 5, head: 0, currentStep: 0, newestStep: 4 }),
      view({ length: 5, head: 4, currentStep: 4, newestStep: 4, done: 'ended' }),
      view({ length: 5, head: 4, currentStep: 4, newestStep: 4, done: 'capped' }),
      view({ length: 5, head: 4, currentStep: 4, newestStep: 4, awaitingRun: true }),
    ]
    const read = views.map((v) => {
      const c = controlState(v)
      return { stepText: c.stepText, waiting: c.waiting }
    })
    expect(read.filter((c) => c.stepText.endsWith(' …') !== c.waiting)).toEqual([])
    expect(read.map((c) => c.stepText)).toEqual([
      'step 4 …',
      'step 4 of 1,000,008 …',
      'step 3',
      'step 0',
      'step 4 of 4',
      'step 4 — stopped at the step cap',
      'step 4 — recompiling',
    ])
  })

  /**
   * **THE COMPILE REPLY'S LONE STEP 0 HAS NO ` …`**, as it has no link tail: the line then reads no longer than the one
   * the first chunk turns it into, where a tail could wrap the view's header and move its panels.
   */
  it('leaves … off the lone step 0 of the compile reply, so the first chunk does not shorten the line', () => {
    const lone = controlState(view({ length: 1, head: 0, total: 1_000_008 }))
    expect({ stepText: lone.stepText, waiting: lone.waiting }).toEqual({
      stepText: 'step 0 of 1,000,008',
      waiting: true,
    })
    expect(controlState(view({ length: 1, head: 0 })).stepText).toBe('step 0')
    const chunk = controlState(view({ length: 2, head: 0, newestStep: 1, total: 1_000_008 }))
    expect(chunk.stepText).toBe('step 0 of 1,000,008')
  })

  /** **THE OLDEST KEPT STEP OF A RING THAT DROPPED STEPS SAYS SO** (spec §11 call 23), and no other step does. */
  it('says earlier steps dropped at the oldest kept step of a ring that dropped steps, and at no other', () => {
    const ring = { done: 'ended', length: 100, oldestStep: 412, newestStep: 511, total: 511 } as const
    const at = (head: number, evicted: boolean) =>
      controlState(view({ ...ring, evicted, head, currentStep: 412 + head })).stepText
    expect(at(0, true)).toBe('step 412 of 511 — earlier steps dropped')
    expect(at(0, false), 'a ring that dropped none').toBe('step 412 of 511')
    expect(at(7, true), 'a step after the oldest').toBe('step 419 of 511')
    expect(at(99, true), 'the newest of an ended run').toBe('step 511 of 511')
  })

  it('is waiting at the newest kept frame of a run still recording, and nowhere else', () => {
    expect(controlState(view({ length: 5, head: 4 })).waiting).toBe(true)
    expect(controlState(view({ length: 5, head: 4, stepOwed: true })).waiting, 'with a step owed').toBe(true)
    expect(controlState(view({ length: 5, head: 3 })).waiting, 'one frame behind the newest').toBe(false)
    expect(controlState(view({ length: 5, head: 4, done: 'capped' })).waiting).toBe(false)
    expect(controlState(view({ length: 5, head: 4, done: 'ended' })).waiting).toBe(false)
    expect(controlState(view({ length: 5, head: 4, awaitingRun: true })).waiting).toBe(false)
    expect(controlState(view({ length: 0 })).waiting).toBe(false)
    expect(controlState(view({ length: 0, rewinding: true })).waiting).toBe(false)
    expect(controlState(view({ available: false, length: 5, head: 4 })).waiting).toBe(false)
  })

  /**
   * **WITH NO STOP AHEAD, THE FRAMES RECORDED AHEAD ARE NONE TO GO TO**: `▶` waits, `⏭` and `continue` say what they
   * say at the newest frame, though the head is not on it.
   */
  it('is at the frontier where the frames ahead of the head are no stops', () => {
    const inside = { length: 5, head: 2, currentStep: 2, newestStep: 4, hasNext: false }
    const read = (over: Parameters<typeof view>[0]) => {
      const c = controlState(view({ ...inside, ...over }))
      return [c.canForward, c.canToNewest, c.waiting, c.continueLabel, c.stepText]
    }
    expect(read({})).toEqual([true, true, true, null, 'step 2 …'])
    expect(read({ stepOwed: true }), 'the step owed').toEqual([false, true, true, null, 'step 2 …'])
    expect(read({ done: 'capped' })).toEqual([true, false, false, 'continue', 'step 2 — stopped at the step cap'])
    expect(read({ awaitingRun: true })).toEqual([false, false, false, null, 'step 2 — recompiling'])
    expect(read({ hasNext: true }), 'a stop ahead').toEqual([true, true, false, null, 'step 2'])
  })

  /**
   * A view that must not reflow as steps come in sizes its line by this (spec §11 call 23): the longest count, and the
   * words of a stop at the cap or a waiting head's ` …`, whatever the head is on. The oldest kept step's words are not
   * in it, on that step either.
   */
  it('reads the widest line as the longest count and the cap’s words or a waiting head’s …', () => {
    const ring = { evicted: true, length: 100, head: 7, oldestStep: 412, currentStep: 419, newestStep: 12_511 }
    const recording = controlState(view({ ...ring, total: 1_103_464 }))
    expect(recording.stepText).toBe('step 419 of 1,103,464')
    expect(recording.stepTextWidest, 'a waiting head’s').toBe('step 1,103,464 of 1,103,464 …')
    const capped = controlState(view({ ...ring, total: 5_000_000, totalCapped: true }))
    expect(capped.stepTextWidest, 'the cap’s').toBe('step 5,000,000 of 5,000,000+ — stopped at the step cap')
    const oldest = controlState(view({ ...ring, head: 0, currentStep: 412 }))
    expect(oldest.stepText).toBe('step 412 — earlier steps dropped')
    expect(oldest.stepTextWidest, 'on the oldest kept step').toBe('step 12,511 …')
    expect(controlState(view({ length: 0 })).stepTextWidest).toBe('not run')
    expect(controlState(view({ available: false, reason: 'no TM leg', length: 0 })).stepTextWidest).toBe('no TM leg')
  })

  /**
   * **A RUN'S LENGTH IS KNOWN BEFORE ITS STEPS ARE**, so the line has one room from its first step: no step that comes,
   * the first that drops another among them, moves what follows it, and nor does the recording's end. A link's pending
   * position and a recompile are the exceptions, whose words the line has at every step.
   */
  it.each([
    ['to its end', { total: 1_103_464 }, 'ended', 'step 1,103,464 of 1,103,464 …'],
    [
      'to the step cap',
      { total: 5_000_000, totalCapped: true },
      'capped',
      'step 5,000,000 of 5,000,000+ — stopped at the step cap',
    ],
  ] as const)('gives a run %s one room from its first step to its last', (_, of, done, widest) => {
    const DROPPED = { evicted: true, length: 100, oldestStep: 412 }
    const at = [
      view({ ...of, length: 0, rewinding: true }),
      view({ ...of, length: 1 }),
      view({ ...of, length: 256, newestStep: 255 }),
      view({ ...of, length: 256, head: 255, currentStep: 255, newestStep: 255 }),
      view({ ...of, ...DROPPED, head: 99, currentStep: 511, newestStep: 511 }),
      view({ ...of, ...DROPPED, head: 7, currentStep: 419, newestStep: 511 }),
      view({ ...of, ...DROPPED, head: 7, currentStep: of.total - 92, newestStep: of.total, done }),
      view({ ...of, ...DROPPED, head: 99, currentStep: of.total, newestStep: of.total, done }),
      view({ ...of, length: 256, newestStep: of.total, done }),
    ].map(controlState)
    expect(at.map((c) => c.stepTextWidest)).toEqual(at.map(() => widest))
    expect(at.map((c) => c.stepCount?.widest)).toEqual(at.map(() => widest.split(' ')[1]))
    expect(
      at.map((c) => c.stepText).filter((text) => text.length > widest.length),
      'the lines longer than the room',
    ).toEqual([])
  })

  it('gives a run past the step cap the room of its newest step', () => {
    const past = { total: 5_000_000, totalCapped: true, length: 100, newestStep: 10_000_050 }
    const c = controlState(view(past))
    expect(c.stepTextWidest).toBe('step 10,000,050 of 5,000,000+ — stopped at the step cap')
    expect(c.stepCount?.widest).toBe('10,000,050')
  })

  /**
   * A view that holds the count's room sizes it by the run's length, or where that is not known by the newest step's
   * count (the TM width design, decision 35), which no head position outgrows; a line that names no step has no count.
   */
  it('names the count the line shows, and the longest the line can come to show', () => {
    const ring = { evicted: true, length: 100, head: 7, oldestStep: 412, currentStep: 419, newestStep: 12_511 }
    expect(controlState(view({ ...ring, total: 5_000_000 })).stepCount).toEqual({ shown: '419', widest: '5,000,000' })
    expect(controlState(view(ring)).stepCount).toEqual({ shown: '419', widest: '12,511' })
    expect(controlState(view({ length: 0, rewinding: true })).stepCount).toEqual({ shown: '0', widest: '0' })
    expect(controlState(view({ length: 0 })).stepCount).toBeNull()
    expect(controlState(view({ available: false, reason: 'no TM leg', length: 0 })).stepCount).toBeNull()
  })

  it('names no removed wording in any form the line or the continue button takes', () => {
    const ends: (RecordEnd | null)[] = [
      null,
      'ended',
      'capped',
      'depth-refused',
      'stack-full',
      'heap-full',
      'memory-full',
      'memory-limit',
    ]
    const read = ends.flatMap((done) =>
      [0, 50, 99].flatMap((head) =>
        [null, 5_000_000].map((total) => {
          const c = controlState(
            view({ done, head, total, totalCapped: total !== null, evicted: true, length: 100, newestStep: 99 }),
          )
          return [c.stepText, c.stepTextWidest, c.continueLabel ?? ''].join('|')
        }),
      ),
    )
    expect(read.filter((text) => REMOVED_STEP_WORDS.some((w) => text.includes(w)))).toEqual([])
  })

  it('allows play whenever more than one frame exists', () => {
    expect(controlState(view({ length: 1 })).canPlay).toBe(false)
    expect(controlState(view({ length: 2 })).canPlay).toBe(true)
  })

  it('allows restart whenever any frame exists', () => {
    expect(controlState(view({ length: 0 })).canRestart).toBe(false)
    expect(controlState(view({ length: 1 })).canRestart).toBe(true)
  })

  it('withdraws the continue button while the session awaits a claimed run', () => {
    const capped = view({ done: 'capped', length: 500, head: 499, awaitingRun: true })
    expect(controlState(capped).continueLabel).toBeNull()
  })

  // The frontier arm dies and the recorded-history arm does not: walking frames that already exist
  // is unaffected by a generation the worker has not seen.
  it('kills a frontier ▶ while awaiting a run but keeps recorded frames walkable', () => {
    expect(controlState(view({ length: 3, head: 2, done: 'capped', awaitingRun: true })).canForward).toBe(false)
    expect(controlState(view({ length: 3, head: 1, done: 'capped', awaitingRun: true })).canForward).toBe(true)
  })

  it('says recompiling in place of the stop reason while awaiting a run', () => {
    const c = controlState(
      view({ done: 'capped', length: 500, head: 499, currentStep: 499, newestStep: 499, awaitingRun: true }),
    )
    expect(c.stepText).toBe('step 499 — recompiling')
  })

  // A superseded run records nothing more whatever the new one does, so no next step is to come and ` …` goes.
  it('drops the … while awaiting a run', () => {
    const running = view({ done: null, length: 12, head: 11, currentStep: 11, newestStep: 11 })
    expect(controlState(running).stepText).toBe('step 11 …')
    expect(controlState({ ...running, awaitingRun: true }).stepText).toBe('step 11 — recompiling')
  })

  // PLAN 7 PART 6a spec §5.4: while a link's position runs the leg, where it is going is said in place of the line's
  // tail; a recompile drops the position, and says so first.
  it("says where a shared link's position is taking the leg, in place of how its recording stopped", () => {
    const recording = view({ done: null, length: 12, head: 11, currentStep: 11, newestStep: 11, pending: 3000 })
    expect(controlState(recording).stepText).toBe('step 11 — going to step 3,000 from the link')
    expect(controlState({ ...recording, awaitingRun: true }).stepText).toBe('step 11 — recompiling')
  })

  // RECOMPILE-FLASH DESIGN, review 1's I2: the step 0 `compiled` carried, waiting on the leg's first chunk, reads no
  // longer than the line it turns into.
  it("leaves the link's tail off while the leg holds only the step 0 its build reply carried", () => {
    const waiting = view({ done: null, length: 1, head: 0, currentStep: 0, newestStep: 0, pending: 3 })
    expect(controlState(waiting).stepText).toBe('step 0')
    const capped = view({ done: 'capped', length: 1, head: 0, currentStep: 0, newestStep: 0, pending: 3 })
    expect(controlState(capped).stepText).toBe('step 0 — going to step 3 from the link')
  })

  it('leaves back, ⏭, play and restart alone while awaiting a run', () => {
    const c = controlState(view({ length: 3, head: 1, done: 'capped', awaitingRun: true }))
    expect(c.canBack).toBe(true)
    expect(c.canToNewest).toBe(true)
    expect(c.canPlay).toBe(true)
    expect(c.canRestart).toBe(true)
  })

  // The app's own first compile supersedes from generation 0 with no history, and takes the
  // unavailable early return — so it never reaches the `awaitingRun` arms and needs no special case
  // in them.
  it('keeps an unavailable leg on its reason rather than on recompiling', () => {
    const c = controlState(view({ available: false, reason: 'not run', length: 0, awaitingRun: true }))
    expect(c.stepText).toBe('not run')
    expect(c.recompiling).toBe(false)
    expect(c.continueLabel).toBeNull()
    expect(c.canForward).toBe(false)
  })

  it('exposes recompiling as a boolean matching active awaitingRun, false on unrun and terminal caps', () => {
    expect(controlState(view({ length: 5, head: 4, awaitingRun: true })).recompiling).toBe(true)
    expect(controlState(view({ length: 0, rewinding: true, awaitingRun: true })).recompiling).toBe(true)
    expect(controlState(view({ length: 0, rewinding: false, awaitingRun: true })).recompiling).toBe(false)
    for (const done of ['stack-full', 'heap-full', 'memory-full', 'memory-limit', 'ended', 'capped'] as const) {
      expect(controlState(view({ done, length: 9, head: 8, currentStep: 8, newestStep: 8 })).recompiling).toBe(false)
    }
  })

  /**
   * **A REWIND'S EMPTY RING IS A RECORDING FROM STEP 0, NOT A LEG NOTHING HAS RUN**: `↺` waits for the first frames
   * on the ` …`, rather than reading `not run` with every step button off (spec §11 call 24).
   */
  it('reads a rewinding leg as recording from step 0, with ↺ off until its first frame', () => {
    const c = controlState(view({ length: 0, rewinding: true }))
    expect({ rewinding: c.rewinding, canRestart: c.canRestart, stepText: c.stepText }).toEqual({
      rewinding: true,
      canRestart: false,
      stepText: 'step 0 …',
    })
    expect(controlState(view({ length: 0, rewinding: true, total: 100_317 })).stepText).toBe('step 0 of 100,317 …')
    const capped = view({ length: 0, rewinding: true, total: 5_000_000, totalCapped: true })
    expect(controlState(capped).stepText).toBe('step 0 of 5,000,000+ …')
    const unrun = controlState(view({ length: 0 }))
    expect({ rewinding: unrun.rewinding, stepText: unrun.stepText }).toEqual({ rewinding: false, stepText: 'not run' })
  })

  // ↺ FIRST AND THEN AN EDIT, which `restart`'s test cannot see, the edit coming after it: the recompile supersedes the
  // rewind's recording.
  it('reads a rewinding leg during a recompile as recompiling, and not as recording', () => {
    const c = controlState(view({ length: 0, rewinding: true, awaitingRun: true }))
    expect({ rewinding: c.rewinding, stepText: c.stepText }).toEqual({
      rewinding: false,
      stepText: 'step 0 — recompiling',
    })
  })
})

describe('stepsOff', () => {
  it('turns every control off, and leaves what the run is at', () => {
    for (const over of [{ done: 'capped' }, { playing: true }, { running: true }, { rewinding: true }] as const) {
      const c = controlState(view({ length: 3, head: 1, ...over }))
      const off = stepsOff(c)
      const { canRestart, canBack, canForward, canToNewest, canPlay, waiting, running, rewinding, continueLabel } = off
      expect([canRestart, canBack, canForward, canToNewest, canPlay, waiting, running, rewinding]).not.toContain(true)
      expect(continueLabel).toBeNull()
      expect([off.stepText, off.playing, off.recompiling]).toEqual([c.stepText, c.playing, c.recompiling])
    }
  })
})

// THE ONE PLACE THIS IS DECIDED — see `canRecordFurther`'s doc comment. `controlState` (via
// `continueLabel`) and `transport.ts`'s `▶`-at-frontier path call this same function; a second copy
// of the list would be how one of them ends up offering `depth-refused` a continue anyway.
describe('canRecordFurther', () => {
  it('is true only for capped, false for every other end and for null', () => {
    expect(canRecordFurther('capped', false)).toBe(true)
    expect(canRecordFurther('ended', false)).toBe(false)
    expect(canRecordFurther('depth-refused', false)).toBe(false)
    expect(canRecordFurther('stack-full', false)).toBe(false)
    expect(canRecordFurther('heap-full', false)).toBe(false)
    expect(canRecordFurther('memory-full', false)).toBe(false)
    expect(canRecordFurther('memory-limit', false)).toBe(false)
    expect(canRecordFurther(null, false)).toBe(false)
  })

  // The worker drops an extend addressed to a generation it has never seen, so during the debounce
  // there is no stop reason for which recording further could achieve anything.
  it('is false for every stop reason while a claimed run is awaited', () => {
    expect(canRecordFurther('capped', true)).toBe(false)
    expect(canRecordFurther('ended', true)).toBe(false)
    expect(canRecordFurther('depth-refused', true)).toBe(false)
    expect(canRecordFurther(null, true)).toBe(false)
  })
})

describe('running', () => {
  it('is what the leg says while the leg is available and no compile is awaited, and false otherwise', () => {
    expect(controlState(view({ length: 3, running: true })).running).toBe(true)
    expect(controlState(view({ length: 3, running: false })).running).toBe(false)
    expect(controlState(view({ length: 3, running: true, awaitingRun: true })).running, 'recompiling').toBe(false)
    expect(controlState(view({ available: false, running: true })).running).toBe(false)
  })
})

describe('playing', () => {
  it('is what the leg says while the leg is available, and false when it is not', () => {
    expect(controlState(view({ length: 3, playing: true })).playing).toBe(true)
    expect(controlState(view({ length: 3, playing: false })).playing).toBe(false)
    expect(controlState(view({ available: false, playing: true })).playing).toBe(false)
  })
})
