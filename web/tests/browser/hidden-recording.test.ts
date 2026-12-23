import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { legOfKey } from '../../src/flag-keys'
import { n } from '../../src/format'
import { type FramesReply, LEG_FRAME_BYTES, type Leg, LOOKAHEAD_HIGH } from '../../src/protocol'
import { REMOVED_STEP_WORDS } from '../removed-wording'
import { clifFilled, clifLoads, hearSessionWorkers, LOOP, repliesOf, requestsOf, viewRequestsOf } from './clif-fixture'
import {
  alphaOf,
  chooseEncoding,
  compileGen,
  controlName,
  filled,
  firstFills,
  frames,
  framesOfCompile,
  LONG_SRC,
  newestIn,
  pressable,
  SHELL,
  showWideDefault,
  startDropped,
  stateIdle,
  stepOfLine,
  stepTextOf,
  until,
} from './harness'
import { dropStart, pressStop, pressToEnd, viewKey } from './user-event-fixture'

/**
 * The hidden-recording spec's example: under `binary` its TM run is capped at 5,000,000 steps at compile, and its rxm
 * run halts at 1,000,008.
 */
const EXAMPLE = 'let mut n = 100000; while n > 0 { n = n - 1; } n'

/** The `fact-12` example, whose λ leg records slower than ⏵ plays at its top speed. */
const FACT12 = (EXAMPLES.find((e) => e.id === 'fact-12')?.text ?? '').replace('fn fact(n)', 'fn fact(n: Nat) -> Nat')

const RESTART = 'back to step 0'
const FORWARD = 'one step forward'
const BACK = 'one step back'
const TO_END = 'to the end'
const STOP_HERE = 'stop here'

/** `step-focus-recording.test.ts`'s stage: a recording is waited on this many TM steps at a time, within `until`. */
const STAGE = 37_000

/** `restart-rewind.test.ts`'s λ stage: a λ run followed by its view is waited on this many steps at a time. */
const LAMBDA_STAGE = 250

let view: EditorView

let hearing: ReturnType<typeof hearSessionWorkers>

const pane = (leaf: string) => document.querySelector(`[data-leaf="${leaf}"]`) as HTMLElement
const button = (leaf: string, name: string) =>
  pane(leaf).querySelector(`.controls button[aria-label="${name}"]`) as HTMLButtonElement
/** ⏭, found by its class: its name changes with its run. */
const toEnd = (leaf: string) => pane(leaf).querySelector('.controls button.to-newest') as HTMLButtonElement

/**
 * What says ↺ waits on its rewind: the focus kept on it, `aria-disabled` and its glyph drawn faint; whether a press
 * reaches it, which an unfocused ↺ that cannot be pressed says by `disabled` alone; and `leaf`'s line.
 */
const restartWait = (leaf: string) => {
  const restart = button(leaf, RESTART)
  return {
    focused: document.activeElement === restart,
    ariaDisabled: restart.ariaDisabled,
    faint: alphaOf(getComputedStyle(restart).color) < 1,
    live: pressable(restart),
    line: stepTextOf(leaf),
  }
}

/**
 * Every text a step line or a button has read since `beforeAll`, with each button's name and tooltip: what the absence
 * case reads. **READ AFTER EVERY TASK THAT CHANGED THE PAGE**, so that no state a draw left on screen goes unread.
 */
const shown = new Set<string>()
const watcher = new MutationObserver(() => {
  for (const el of document.querySelectorAll('.step')) shown.add(el.textContent ?? '')
  for (const b of document.querySelectorAll('button'))
    for (const text of [b.textContent, b.getAttribute('aria-label'), b.title]) shown.add(text ?? '')
})

/**
 * The `frames` replies the page was handed for `leg` in its recording now: the newest rewind's epoch, or the first
 * fill's.
 */
const framesNow = (leg: Leg): FramesReply[] => {
  const gen = compileGen(hearing.heard)
  const epoch =
    requestsOf(hearing.heard, 'rewind').findLast((r) => legOfKey(r.key) === leg && r.gen === gen)?.epoch ?? 0
  return framesOfCompile(hearing.heard, leg).filter((r) => r.epoch === epoch)
}

/** The first TM frame of the recording now, whose charge stands for a step's. */
const firstTm = () =>
  (framesNow('tm')[0] as FramesReply<'tm'>).frames[0] as Parameters<(typeof LEG_FRAME_BYTES)['tm']>[0]

/** The newest step of the reply that ended the fill `replies` open with (`filled`), -1 while it goes on. */
const fillEnd = (replies: readonly FramesReply[]): number => {
  const end = replies.findIndex((_, i) => filled(replies.slice(0, i + 1)))
  return end < 0 ? -1 : newestIn(replies.slice(0, end + 1))
}

/**
 * Hand the page the replies held through the first `frames` reply of each of `legs`' newest rewinds, once all are
 * held, and draw. **THE REST STAY HELD**: a rewound leg left recording on past its fill would keep a release of
 * everything from ending, and the next case's compile ends it.
 */
const releaseFirstFrames = async (legs: readonly Leg[]): Promise<void> => {
  const gen = compileGen(hearing.heard)
  const firsts = () =>
    legs.map((leg) => {
      const epoch = requestsOf(hearing.heard, 'rewind').findLast((r) => legOfKey(r.key) === leg && r.gen === gen)?.epoch
      return hearing.kept().findIndex((r) => r.kind === 'frames' && r.leg === leg && r.epoch === epoch)
    })
  await until(() => firsts().every((i) => i >= 0), `the first frames of the ${legs.join(' and ')} rewinds to be held`)
  const last = hearing.kept()[Math.max(...firsts())]
  await hearing.release((r) => r === last)
  await frames()
}

/** `src` compiled fresh and its first fills over. */
const compiled = async (src: string): Promise<void> => {
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: src } })
  await firstFills(hearing.heard)
}

/** The fill of `leg`'s recording now, waited on in stages to its end; answers `fillEnd`. */
const refilled = async (leg: Leg): Promise<number> => {
  for (let from = 0; fillEnd(framesNow(leg)) < 0; from = newestIn(framesNow(leg)))
    await until(
      () => fillEnd(framesNow(leg)) >= 0 || newestIn(framesNow(leg)) >= from + STAGE,
      `${leg}'s fill past step ${from} to its end`,
    )
  return fillEnd(framesNow(leg))
}

/**
 * **↺, ⏭, ▶ AND ⏵ ON THE APP WHILE THE WORKER RECORDS AHEAD** (hidden-recording spec §4.1, §4.2, §6, §7), by real
 * gestures with all four views. Each case compiles its own program, so that what it reads is its own run.
 */
describe('the hidden recording, in the app', () => {
  beforeAll(async () => {
    hearing = hearSessionWorkers()
    await page.viewport(1280, 896)
    document.body.innerHTML = SHELL
    view = await (await import('../../src/main')).ready
    await showWideDefault()
    // THE FIRST LOAD'S EXAMPLE IS UNARY, WHICH EXAMPLE'S TM LEG DECLINES.
    await chooseEncoding('binary')
    await until(stateIdle, 'the first load’s example run under binary')
    // `caughtUp` IS A ROUND TRIP ONLY ONCE pkg-clif IS IN: before, it is answered by the load's `loading`, before the
    // load is done. The pointer's rest on the clif toggle is the gesture that fetches it.
    expect(clifLoads(hearing.heard), 'precondition: nothing has loaded pkg-clif').toEqual([])
    await userEvent.hover(document.querySelector('#views-shown button[data-shows="clif"]') as HTMLElement)
    await until(
      () => repliesOf(hearing.heard, 'clif-load').some((r) => r.state === 'ready'),
      'pkg-clif in the session worker',
    )
    watcher.observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
      attributeFilter: ['aria-label', 'title'],
    })
  })
  // A CASE THAT FAILS WHILE IT HOLDS THE REPLIES WOULD LEAVE THE NEXT ONE'S RUN NEVER ARRIVING. A NEW PROGRAM FIRST
  // ENDS ANY RECORDING IT LEFT GOING, which the release would otherwise hand on for as long as the worker records.
  afterEach(async () => {
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: '0' } })
    await hearing.release()
    hearing.heard.length = 0
  })
  afterAll(() => {
    watcher.disconnect()
    hearing.restore()
  })

  it('↺ on the TM view whose step 0 ⏭ dropped lands on step 0 of 5,000,000+, and the rxm view stepped by ▶ keeps step 3 of 1,000,008', async () => {
    await compiled(EXAMPLE)
    expect(stepTextOf('tm-0'), 'precondition: the TM view at step 0 of its capped run').toBe('step 0 of 5,000,000+')
    await dropStart(pane('tm-0'), () => startDropped(hearing.heard, 'tm'))
    for (let i = 0; i < 3; i += 1) await userEvent.click(button('rxm-0', FORWARD))
    expect(stepTextOf('rxm-0'), 'precondition: three ▶ clicks stepped the rxm view').toBe('step 3 of 1,000,008')

    await userEvent.click(button('tm-0', RESTART))
    await refilled('tm')
    expect(
      { tm: stepTextOf('tm-0'), rxm: stepTextOf('rxm-0') },
      'the views once the TM leg has recorded its fill again',
    ).toEqual({
      tm: 'step 0 of 5,000,000+',
      rxm: 'step 3 of 1,000,008',
    })
  }, 90_000)

  /**
   * **THE HOLD KEEPS THE RUN'S FRAMES IN FLIGHT AT THE SECOND ⏭**, so that ▶ meets a frontier with more to come, and
   * their release brings more than one step past it: a ▶ that let the frames carry the head would show more than one.
   */
  it('⏭ again with the replies held stops the TM view on the newest step the page has; ▶ there waits, focused, and steps once when they come', async () => {
    await compiled(EXAMPLE)
    const first = newestIn(framesNow('tm'))
    const b = toEnd('tm-0')
    await userEvent.click(b)
    await until(() => stepOfLine(stepTextOf('tm-0')) > first, 'the TM view to follow the run past its first fill')
    hearing.hold()
    const heldTm = () => newestIn(hearing.kept().filter((r): r is FramesReply => r.kind === 'frames' && r.leg === 'tm'))
    await until(() => heldTm() > newestIn(framesNow('tm')) + 1, 'more than one step of the run to be held')
    expect(controlName(b), 'precondition: the run still going at the second press').toBe(STOP_HERE)
    await pressStop(b)
    const before = stepOfLine(stepTextOf('tm-0'))
    expect({ name: controlName(b), step: before }, '⏭ and the TM view after the second press').toEqual({
      name: TO_END,
      step: newestIn(framesNow('tm')),
    })

    const forward = button('tm-0', FORWARD)
    await userEvent.click(forward)
    // ONE ASSERTION, FOCUS FIRST: a ▶ that does not wait hands the focus on and goes off, and the focus is what says so.
    expect(
      { focused: document.activeElement === forward, ariaDisabled: forward.ariaDisabled },
      '▶ at the newest step the page has, the replies held',
    ).toEqual({ focused: true, ariaDisabled: 'true' })
    expect(stepOfLine(stepTextOf('tm-0')), 'the TM view while ▶ waits').toBe(before)

    // ONLY THE REPLIES HELD SO FAR: a head that followed would keep the worker recording ahead of it, and a release of
    // everything would not end.
    const last = hearing.kept().at(-1)
    await hearing.release((r) => r === last)
    expect(
      newestIn(framesNow('tm')),
      'precondition: the held frames reach more than one step past the view’s',
    ).toBeGreaterThan(before + 1)
    await frames()
    expect(stepOfLine(stepTextOf('tm-0')), 'the TM view once the held frames have come').toBe(before + 1)
  }, 90_000)

  /**
   * **A ⏭ RUN IS PACED TO THE HEAD THE PAGE REPORTED** (spec §5.1, §5.7): with the replies held, the page's head stands
   * on the newest step it took and reports nothing more, so the worker stops one high mark past the reply that step
   * ends, within a frame, and round trips bring nothing more. The release hands the page the held frames, whose reports
   * let the run record on.
   */
  it('⏭ with the replies held stops the TM run one high mark past the head the page last reported, and the release lets it record on', async () => {
    await compiled(EXAMPLE)
    const first = newestIn(framesNow('tm'))
    const b = toEnd('tm-0')
    await userEvent.click(b)
    await until(() => stepOfLine(stepTextOf('tm-0')) > first, 'the TM view to follow the run past its first fill')
    hearing.hold()
    const held = () =>
      hearing
        .kept()
        .filter((r): r is FramesReply<'tm'> => r.kind === 'frames' && r.leg === 'tm')
        .flatMap((r) => r.frames)
    const charge = () => held().reduce((sum, f) => sum + LEG_FRAME_BYTES.tm(f), 0)
    await until(() => charge() >= LOOKAHEAD_HIGH, 'the run to record its high mark past the head held')
    await hearing.caughtUp()
    const count = held().length
    await hearing.caughtUp()
    const largest = Math.max(...held().map((f) => LEG_FRAME_BYTES.tm(f)))
    expect(
      { more: held().length - count, past: charge() - LOOKAHEAD_HIGH < largest, run: controlName(b) },
      'the held frames past the head after two round trips, and ⏭',
    ).toEqual({ more: 0, past: true, run: STOP_HERE })

    // ONLY THE REPLIES HELD SO FAR: the run they let on is held again at its next high mark, where the next case's
    // compile ends it.
    const newest = held().at(-1)?.step ?? Number.NaN
    const last = hearing.kept().at(-1)
    await hearing.release((r) => r === last)
    await until(() => (held().at(-1)?.step ?? -1) > newest, 'the run to record on past the frames released')
  }, 90_000)

  /**
   * **A ⏭ RUN IN A TAB THAT PAINTS NO FRAME RUNS TO ITS END** (spec §5.7, §6): a tab in the background runs no
   * animation frame, so the draw reports no head, and the run goes on by the heads its start and each of its replies
   * report at once. Every animation frame is held from before the press until the run has ended.
   */
  it('⏭ on the TM view in a tab that paints no frame runs to its end, which the view shows once its frames come back', async () => {
    // `LONG_SRC`'S TM RUN ENDS FAR SHORT OF `EXAMPLE`'S CAP, so that the ear, which keeps every frame, stays within the
    // scope's memory.
    await compiled(LONG_SRC)
    const first = newestIn(framesNow('tm'))
    const b = toEnd('tm-0')
    const paint = window.requestAnimationFrame
    const unpainted: FrameRequestCallback[] = []
    window.requestAnimationFrame = (cb) => unpainted.push(cb)
    try {
      await userEvent.click(b)
      const ended = () => framesNow('tm').some((r) => r.done !== null)
      for (let from = newestIn(framesNow('tm')); !ended(); from = newestIn(framesNow('tm')))
        await until(() => ended() || newestIn(framesNow('tm')) >= from + STAGE, `the run past step ${from} to its end`)
    } finally {
      window.requestAnimationFrame = paint
      for (const cb of unpainted.splice(0)) paint(cb)
    }
    await frames()
    const end = newestIn(framesNow('tm'))
    expect(
      { done: framesNow('tm').at(-1)?.done, pastFill: end - first > LOOKAHEAD_HIGH / LEG_FRAME_BYTES.tm(firstTm()) },
      'precondition: the run ended more than a high mark past its first fill',
    ).toEqual({ done: 'ended', pastFill: true })
    expect({ line: stepTextOf('tm-0'), run: controlName(b) }, 'the TM view once its frames come back').toEqual({
      line: `step ${n(end)} of ${n(end)}`,
      run: TO_END,
    })
  }, 90_000)

  /**
   * **⏵ HOLDS AT THE FRONTIER OF A LEG THAT RECORDS SLOWER THAN IT PLAYS** (spec §4.1, §5.7). Paused before the case
   * ends, so that the λ leg goes back to following and stops at its high mark.
   */
  it('⏵ at 5,000/s on the fact-12 λ view holds at the newest recorded step with … and plays on once the next one comes', async () => {
    await compiled(FACT12)
    const speed = pane('lambda-0').querySelector('.controls select.speed') as HTMLSelectElement
    const was = speed.value
    await userEvent.selectOptions(speed, '5000')
    const play = pane('lambda-0').querySelector('.controls button.play') as HTMLButtonElement
    await userEvent.click(play)
    // THE LINE AND ⏵'S NAME IN ONE READ: a frame that comes between two reads takes the head off the frontier.
    let held = { line: '', play: '' }
    await until(() => {
      held = { line: stepTextOf('lambda-0'), play: controlName(play) }
      return held.line.endsWith(' …')
    }, 'the λ view to play to the newest step recorded')
    expect(held.play, '⏵ at the newest step recorded, the line ending …').toBe('pause')
    await until(
      () => stepOfLine(stepTextOf('lambda-0')) > stepOfLine(held.line),
      'the λ view to play on past the step it held at',
    )
    expect(controlName(play), '⏵ once the next step has come').toBe('pause')
    await userEvent.click(play)
    await userEvent.selectOptions(speed, was)
  }, 90_000)

  /**
   * **↺ ENDS A ⏭ RUN ON BOTH SIDES** (plan Review Focus 4): the page's ⏭ and step, and the worker's recording, whose
   * rewound fill stops at its window with the head on step 0 a window behind; a leg the rewind left in its run would
   * record on towards its cap. A round trip after the fill's end gives the worker its turns.
   */
  it('↺ during a ⏭ run on the TM view whose step 0 it dropped ends the run: ⏭ reads to the end, the view is at step 0, and the rewound fill records nothing past its window', async () => {
    await compiled(EXAMPLE)
    const b = toEnd('tm-0')
    await userEvent.click(b)
    await until(() => startDropped(hearing.heard, 'tm'), 'the run to drop step 0')
    expect(controlName(b), 'precondition: the run still going at the ↺').toBe(STOP_HERE)

    await userEvent.click(button('tm-0', RESTART))
    expect({ name: controlName(b), step: stepOfLine(stepTextOf('tm-0')) }, '⏭ and the TM view after ↺').toEqual({
      name: TO_END,
      step: 0,
    })
    const end = await refilled('tm')
    await hearing.caughtUp()
    expect(newestIn(framesNow('tm')), 'the newest step the rewound recording has after a round trip').toBe(end)
  }, 90_000)

  /**
   * **↺ WITH STEP 0 KEPT SEEKS, AND POSTS A STOP FIRST** (spec §5.1, §6): the replies held from before ⏭, so that the
   * run's frames are still on their way at the ↺, and their release shows the ring no longer following. The hold keeps
   * the chunks the run posted before the worker took the stop, which end within a frame of the high mark past the reply
   * of the head its start reported (spec §5.3); the λ case below reads ▶ after such a race.
   */
  it('↺ during a ⏭ run on the TM view that keeps its step 0 posts a stop and seeks to step 0: ⏭ reads to the end, and the view stays on step 0 of 5,000,000+ as the run’s frames land', async () => {
    await compiled(EXAMPLE)
    const b = toEnd('tm-0')
    hearing.hold()
    await userEvent.click(b)
    const ran = requestsOf(hearing.heard, 'run').at(-1)
    const run = [ran ? legOfKey(ran.key) : undefined, ran?.epoch]
    expect(
      { name: controlName(b), run, offStart: stepOfLine(stepTextOf('tm-0')) > 0 },
      'precondition: ⏭ ran the TM leg of the first fill, the view off step 0',
    ).toEqual({ name: STOP_HERE, run: ['tm', 0], offStart: true })
    await until(
      () => hearing.kept().some((r) => r.kind === 'frames' && r.leg === 'tm'),
      'a frames reply of the run to be held',
    )

    const asked = hearing.heard.length
    await userEvent.click(button('tm-0', RESTART))
    const posted = hearing.heard.slice(asked)
    expect(
      {
        stops: requestsOf(posted, 'stop').map((r) => [legOfKey(r.key), r.epoch]),
        rewinds: requestsOf(posted, 'rewind').length,
        name: controlName(b),
        step: stepOfLine(stepTextOf('tm-0')),
      },
      'what ↺ posted, ⏭ and the TM view, the replies held',
    ).toEqual({ stops: [['tm', 0]], rewinds: 0, name: TO_END, step: 0 })

    await hearing.release()
    await frames()
    expect(newestIn(framesNow('tm')), 'precondition: the held frames reach past the first fill').toBeGreaterThan(
      fillEnd(framesNow('tm')),
    )
    expect(stepTextOf('tm-0'), 'the TM view once the held frames have come').toBe('step 0 of 5,000,000+')
  }, 90_000)

  /**
   * **↺ WITH STEP 0 KEPT, PRESSED WHILE A REFILL IS ON ITS WAY** (spec §6): ⏵ plays the λ view to its frontier with the
   * replies held, so the worker records ahead of a head it was told of, and ↺ seeks to the ring's oldest frame before
   * the worker hears of the seek. The refill lands past the head, in a ring its first fill left full, and is within one
   * race's slack, so ▶ off step 0 then drops nothing and ◀ stays live (spec §5.3).
   */
  it('↺ on the λ view that keeps its step 0, pressed while a refill ⏵ asked for is held, stays on step 0 as the refill lands, and ▶ then keeps ◀ live', async () => {
    await compiled(LONG_SRC)
    const fill = newestIn(framesNow('lambda'))
    expect(framesNow('lambda').at(-1)?.done, 'precondition: the λ first fill stopped at its window').toBeNull()
    const speed = pane('lambda-0').querySelector('.controls select.speed') as HTMLSelectElement
    const was = speed.value
    await userEvent.selectOptions(speed, '5000')
    const play = pane('lambda-0').querySelector('.controls button.play') as HTMLButtonElement
    hearing.hold()
    await userEvent.click(play)
    const heldLambda = () =>
      newestIn(hearing.kept().filter((r): r is FramesReply => r.kind === 'frames' && r.leg === 'lambda'))
    await until(() => heldLambda() > fill, 'a frames reply of the λ refill to be held')
    await userEvent.click(play)

    const asked = hearing.heard.length
    await userEvent.click(button('lambda-0', RESTART))
    expect(
      { rewinds: requestsOf(hearing.heard.slice(asked), 'rewind').length, line: stepTextOf('lambda-0') },
      'precondition: ↺ sought step 0, which the ring keeps, the replies held',
    ).toEqual({ rewinds: 0, line: 'step 0' })
    await hearing.release()
    await frames()
    expect(newestIn(framesNow('lambda')), 'precondition: the held frames reach past the first fill').toBeGreaterThan(
      fill,
    )
    expect(stepTextOf('lambda-0'), 'the λ view once the refill has come').toBe('step 0')
    await userEvent.click(button('lambda-0', FORWARD))
    expect(
      { line: stepTextOf('lambda-0'), back: pressable(button('lambda-0', BACK)) },
      'the λ view after one ▶ off step 0',
    ).toEqual({ line: 'step 1', back: true })
    await userEvent.selectOptions(speed, was)
  }, 90_000)

  /**
   * **↺ WAITS ON THE REWIND IT STARTS** (spec §4.2, §4.4, §11 call 24): the replies held from before the presses, so
   * that each rewind's first frames are on their way for as long as the case reads, then handed on to show ↺ live.
   */
  it('↺ on the TM and rxm views whose step 0 ⏭ dropped waits, focused and faint, through its rewind’s first frames, the lines reading step 0 of 5,000,000+ … and step 0 of 1,000,008 …', async () => {
    await compiled(EXAMPLE)
    await dropStart(pane('tm-0'), () => startDropped(hearing.heard, 'tm'))
    await dropStart(pane('rxm-0'), () => startDropped(hearing.heard, 'rxm'))
    hearing.hold()
    for (const [leaf, rewinding] of [
      ['tm-0', 'step 0 of 5,000,000+ …'],
      ['rxm-0', 'step 0 of 1,000,008 …'],
    ] as const) {
      await userEvent.click(button(leaf, RESTART))
      expect(restartWait(leaf), `↺ and the ${leaf} line, the rewind’s first frames held`).toEqual({
        focused: true,
        ariaDisabled: 'true',
        faint: true,
        live: false,
        line: rewinding,
      })
    }

    await releaseFirstFrames(['tm', 'rxm'])
    expect(
      { tm: restartWait('tm-0'), rxm: restartWait('rxm-0') },
      '↺ and the lines on the TM and rxm views at the rewinds’ first frames',
    ).toEqual({
      tm: { focused: false, ariaDisabled: null, faint: false, live: true, line: 'step 0 of 5,000,000+' },
      rxm: { focused: true, ariaDisabled: null, faint: false, live: true, line: 'step 0 of 1,000,008' },
    })
  }, 90_000)

  it('↺ on the λ view whose ⏭ run ended past its dropped step 0 waits, focused and faint, through its rewind’s first frames, the line reading step 0 …', async () => {
    await compiled(LONG_SRC)
    expect(framesNow('lambda').at(-1)?.done, 'precondition: the λ first fill stopped at its window').toBeNull()
    await pressToEnd(pane('lambda-0'))
    const ended = () => /^step ([\d,]+) of \1$/.test(stepTextOf('lambda-0'))
    for (let from = 0; !ended(); from = stepOfLine(stepTextOf('lambda-0')))
      await until(
        () => ended() || stepOfLine(stepTextOf('lambda-0')) >= from + LAMBDA_STAGE,
        `the λ view’s ⏭ run past step ${from} to its end`,
      )
    expect(startDropped(hearing.heard, 'lambda'), 'precondition: the λ run dropped step 0').toBe(true)

    hearing.hold()
    await userEvent.click(button('lambda-0', RESTART))
    expect(restartWait('lambda-0'), '↺ and the λ line, the rewind’s first frames held').toEqual({
      focused: true,
      ariaDisabled: 'true',
      faint: true,
      live: false,
      line: 'step 0 …',
    })
    await releaseFirstFrames(['lambda'])
    expect(restartWait('lambda-0'), '↺ and the λ line at the rewind’s first frames').toEqual({
      focused: true,
      ariaDisabled: null,
      faint: false,
      live: true,
      line: 'step 0',
    })
  }, 90_000)

  /**
   * **THE CLIF VIEW'S ↺ WAITS ON ITS REWIND AS THE OTHERS DO** (spec §7's clif line): a CLIF view shown by its view key
   * on `LOOP`, whose CLIF leg's first fill reaches its window, run on by `dropStart` until its ring drops step 0.
   */
  it('↺ on the clif view whose step 0 ⏭ dropped waits, focused and faint, through its rewind’s first frames, the line reading step 0 …', async () => {
    await compiled(LOOP)
    const shown = hearing.heard.length
    await viewKey('5')
    await until(() => pane('clif-0') !== null, 'the view key 5 to show a clif view')
    await until(
      () => viewRequestsOf(hearing.heard.slice(shown), 'clif').some((r) => r.kind === 'ensure-leg'),
      'the clif request the view posts',
    )
    const epoch = viewRequestsOf(hearing.heard.slice(shown), 'clif').find((r) => r.kind === 'ensure-leg')?.epoch ?? -1
    await until(() => clifFilled(hearing.heard.slice(shown), epoch), 'the clif leg’s first fill')
    await dropStart(pane('clif-0'), () => startDropped(hearing.heard, 'clif'))

    hearing.hold()
    await userEvent.click(button('clif-0', RESTART))
    expect(restartWait('clif-0'), '↺ and the clif line, the rewind’s first frames held').toEqual({
      focused: true,
      ariaDisabled: 'true',
      faint: true,
      live: false,
      line: 'step 0 …',
    })
    await releaseFirstFrames(['clif'])
    expect(restartWait('clif-0'), '↺ and the clif line at the rewind’s first frames').toEqual({
      focused: true,
      ariaDisabled: null,
      faint: false,
      live: true,
      line: 'step 0',
    })
  }, 90_000)

  /**
   * **LAST, AND READS WHAT THE CASES ABOVE SHOWED** (spec §4.2, §7): its precondition names lines and names they
   * showed, so that run alone, or with the page unread, it fails rather than passing on nothing.
   */
  it('no step line or button the cases above showed reads a removed word', () => {
    expect(
      ['step 0 of 5,000,000+ …', 'step 0 of 1,000,008 …', 'step 0 …', STOP_HERE, 'pause'].filter((x) => !shown.has(x)),
      'precondition: the lines and names the cases above showed, among those read',
    ).toEqual([])
    expect(
      [...shown].filter((x) => REMOVED_STEP_WORDS.some((w) => x.includes(w))),
      'the step lines and the buttons’ texts, names and tooltips that read a removed word',
    ).toEqual([])
  })
})
