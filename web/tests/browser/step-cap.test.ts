import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { DEFAULT_RXM_KEY, defaultTmKey, LAMBDA_KEY, legOfKey } from '../../src/flag-keys'
import { n } from '../../src/format'
import { EXTEND_STEPS, LEG_FRAME_BYTES } from '../../src/protocol'
import { serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { STEP_CAP as CAP, capStopLine, EXAMPLE } from './capped-steps'
import {
  capSessionWorkers,
  clifFilled,
  type Heard,
  hearSessionWorkers,
  repliesOf,
  requestsOf,
  viewRequestsOf,
} from './clif-fixture'
import {
  alphaOf,
  chooseEncoding,
  chooseListing,
  controlName,
  firstFills,
  fourViewWorkspace,
  frame,
  framesOfCompile,
  HIGH_MARK,
  host,
  listingShown,
  newestIn,
  noticeText,
  pressable,
  pressToggle,
  SHELL,
  stateIdle,
  stepOfLine,
  stepTextOf,
  tmHeard,
  toggle,
  until,
  watch,
} from './harness'

/** `EXAMPLE`'s rxm run to its halt: a cap at or past it would end the run, not stop it. */
const EXAMPLE_RXM_STEPS = 1_000_008

/** Where a leg raised once at `CAP` stops next. */
const RAISED = CAP + EXTEND_STEPS

const TM = 'tm-0'
const RXM = 'rxm-0'
const CLIF = 'clif-0'
/** The clif leg's line at its cap stop: its step, with no length, as its line reads until its end is known. */
const CLIF_CAP_STOP = /^step [\d,]+ — stopped at the step cap$/
const RESTART = 'back to step 0'
const BACK = 'one step back'
const FORWARD = 'one step forward'
const TO_END = 'to the end'
const STOP_HERE = 'stop here'

/** A wait on a head that plays at 5,000/s, or on a run, is staged this many steps at a time, within `until`'s bound. */
const STAGE = 20_000

let view: EditorView
let capped: ReturnType<typeof capSessionWorkers>
let hearing: ReturnType<typeof hearSessionWorkers>

const pane = (leaf = TM) => document.querySelector(`[data-leaf="${leaf}"]`) as HTMLElement
const button = (name: string, leaf = TM) =>
  pane(leaf).querySelector(`.controls button[aria-label="${name}"]`) as HTMLButtonElement
/** ⏭ and ⏵, found by their classes: their names change. */
const toEnd = (leaf = TM) => pane(leaf).querySelector('.controls button.to-newest') as HTMLButtonElement
const play = (leaf = TM) => pane(leaf).querySelector('.controls button.play') as HTMLButtonElement
const speed = () => pane().querySelector('.controls select.speed') as HTMLSelectElement
const extend = (leaf = TM) => pane(leaf).querySelector('.controls button.extend') as HTMLButtonElement
/** A view's line, and the continue button's text where it shows. */
const lineOf = (leaf = TM) => ({
  line: stepTextOf(leaf),
  continue: extend(leaf).hidden ? null : extend(leaf).textContent,
})
/** The TM line and its continue button at a cap stop at `step`. */
const capStop = (step: number) => ({ line: capStopLine(step), continue: 'continue' })
/** Whether a reply carries TM frames, for `hearing`'s `kept` and `release`. */
const tmFrames = (r: { kind: string; leg?: string }) => r.kind === 'frames' && r.leg === 'tm'
/** Choose the listing the clif view does not show. */
const chooseOther = () =>
  chooseListing(listingShown(CLIF) === 'as-built' ? 'optimized' : 'as-built', { leaf: CLIF, wait: false })
/** The `head`, `run` and `stop` requests in `heard` for the clif leg, by kind, in order. */
const clifPosts = (heard: readonly Heard[]): string[] =>
  heard.flatMap((h) =>
    'request' in h &&
    (h.request.kind === 'head' || h.request.kind === 'run' || h.request.kind === 'stop') &&
    legOfKey(h.request.key) === 'clif'
      ? [h.request.kind]
      : [],
  )

/** Tab on from the focus in `leaf`'s strip to its continue button, as a keyboard reaches it. */
const tabToContinue = async (leaf = TM): Promise<void> => {
  while (document.activeElement !== extend(leaf) && pane(leaf).contains(document.activeElement)) await userEvent.tab()
  expect(document.activeElement, `precondition: Tab on to ${leaf}'s continue`).toBe(extend(leaf))
}

/** `src` compiled fresh and its first fills over. */
const compiled = async (src: string): Promise<void> => {
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: src } })
  await firstFills(hearing.heard)
}

/** Show the clif view by its toggle, and wait until the recording its request asked for has filled. */
const showClif = async (): Promise<void> => {
  const mark = hearing.heard.length
  const asked = () => viewRequestsOf(hearing.heard.slice(mark), 'clif').filter((r) => r.kind === 'ensure-leg')
  await pressToggle('clif')
  await until(() => asked().length > 0, 'the clif request the view posts')
  const epoch = asked()[0]?.epoch ?? -1
  await until(() => clifFilled(hearing.heard.slice(mark), epoch), 'the clif recording')
}

/**
 * **THE STEP CAP ON THE APP, ON A WORKER WHOSE TM AND RXM RUNS STOP AT `STEP_CAP` STEPS** (hidden-recording spec §4.2,
 * §6, §7), by real gestures on the TM, rxm and clif views of the spec's example. Each case compiles its own program.
 */
describe('the step cap, on the capped worker', () => {
  beforeAll(async () => {
    capped = capSessionWorkers()
    hearing = hearSessionWorkers()
    // WIDE ENOUGH THAT THE VIEW TOGGLES STAY IN THE HEADER, where cases press the TM and clif ones.
    await page.viewport(1280, 896)
    document.body.innerHTML = SHELL
    view = await (await import('../../src/main')).ready
    // THE FIRST LOAD'S EXAMPLE IS UNARY, WHICH EXAMPLE'S TM LEG DECLINES.
    await chooseEncoding('binary')
    await until(stateIdle, 'the first load’s example run under binary')
  })
  // A NEW PROGRAM FIRST ENDS ANY RECORDING A FAILED CASE LEFT GOING, which the release would otherwise hand on.
  afterEach(async () => {
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: '0' } })
    await hearing.release()
    hearing.heard.length = 0
  })
  afterAll(() => {
    hearing.restore()
    capped.restore()
  })

  it(`compiles through the capped worker: both runs capped at compile, the TM line at step 0 of ${n(CAP)}+`, async () => {
    await compiled(EXAMPLE)
    expect(repliesOf(hearing.heard, 'compiled').at(-1)?.capped, 'the runs compile capped').toEqual({
      [LAMBDA_KEY]: false,
      [defaultTmKey('binary', null)]: true,
      [DEFAULT_RXM_KEY]: true,
    })
    expect(stepTextOf(TM), 'the TM line at step 0').toBe(`step 0 of ${n(CAP)}+`)
  })

  /**
   * **⏵ ON A SHOWN LEG PLAYS PAST THE CAP** (spec §4.2, Q6): at the cap stop, with the worker's replies held, it holds
   * there playing, since no step past the cap has come; once they come it plays past it, the line keeping compile's
   * length.
   */
  it('⏵ at 5,000/s from the TM cap stop holds there playing until the steps past it come, then plays past it', async () => {
    await compiled(EXAMPLE)
    await userEvent.click(toEnd())
    expect(lineOf(), 'precondition: ⏭ at the cap stop').toEqual(capStop(CAP))
    const was = speed().value
    await userEvent.selectOptions(speed(), '5000')
    hearing.hold()
    await userEvent.click(play())
    for (let i = 0; i < 3; i += 1) await frame()
    expect({ play: controlName(play()), step: stepOfLine(stepTextOf(TM)) }, '⏵ three frames on').toEqual({
      play: 'pause',
      step: CAP,
    })

    // THE FIRST FRAMES ALONE: the worker records on for as long as the head plays, so where the page is slow a release of
    // every reply does not catch up with it.
    await until(() => hearing.kept().some(tmFrames), 'the frames past the cap')
    await hearing.release(tmFrames)
    await until(() => stepOfLine(stepTextOf(TM)) > CAP, 'the TM view to play past the cap')
    const past = stepTextOf(TM)
    expect(past, 'the line past the cap').toMatch(new RegExp(`^step [\\d,]+ of ${n(CAP)}\\+`))
    expect(stepOfLine(past), 'the step past the cap').toBeGreaterThan(CAP)
    await userEvent.click(play())
    await userEvent.selectOptions(speed(), was)
  })

  /**
   * **▶ ONTO THE CAP STOP, ⏭ TO IT, AND `continue`** (spec §4.1, §7): ▶ from the step before the stop shows its tail
   * and `continue`; Enter on `continue`, reached by Tab from ▶, records on, and ⏭ then runs to the next cap and stops
   * there.
   */
  it('▶ onto the TM cap stop shows its tail and continue, ⏭ stops there, and after Enter on continue ⏭ runs to the next cap stop', async () => {
    await compiled(EXAMPLE)
    await userEvent.click(toEnd())
    expect(lineOf(), '⏭ at the cap stop').toEqual(capStop(CAP))
    await userEvent.click(button(BACK))
    expect(lineOf(), 'precondition: ◀ off the stop').toEqual({
      line: `step ${n(CAP - 1)} of ${n(CAP)}+`,
      continue: null,
    })
    await userEvent.click(button(FORWARD))
    expect(lineOf(), '▶ onto the cap stop').toEqual(capStop(CAP))

    await tabToContinue()
    await userEvent.keyboard('{Enter}')
    await until(() => tmHeard(hearing.heard) > CAP, 'continue to record past the cap')
    const b = toEnd()
    await userEvent.click(b)
    expect(controlName(b), '⏭ once pressed past the cap').toBe(STOP_HERE)
    for (let from = stepOfLine(stepTextOf(TM)); controlName(b) === STOP_HERE; from = stepOfLine(stepTextOf(TM)))
      await until(
        () => controlName(b) !== STOP_HERE || stepOfLine(stepTextOf(TM)) >= from + STAGE,
        `the run past step ${from}`,
      )
    expect({ ...lineOf(), name: controlName(b) }, '⏭ where its run stopped').toEqual({
      ...capStop(RAISED),
      name: TO_END,
    })
  }, 90_000)

  /**
   * **A LEG PLAYED UNSEEN STOPS AT ITS NEXT CAP, AND ITS VIEW COMES BACK ON THE STOP** (spec §6, Q-a): the raise ⏵ made
   * on the shown view stands once the view is hidden, and the worker raises no cap for a leg no view shows. The heads
   * the page posts say where the hidden head is.
   */
  it('⏵ on the TM view, then hidden by its toggle, plays its leg unseen to the next cap stop, which the view shows with continue when shown again', async () => {
    await compiled(EXAMPLE)
    const was = speed().value
    await userEvent.selectOptions(speed(), '5000')
    const mark = hearing.heard.length
    const heads = () => requestsOf(hearing.heard.slice(mark), 'head').filter((h) => legOfKey(h.key) === 'tm')
    await userEvent.click(play())
    await until(() => heads().some((h) => h.playing && h.shown), 'the head that raises the TM cap')
    await pressToggle('tm')
    expect(host(TM), 'precondition: the TM view hidden').toBeNull()

    const at = () => heads().at(-1)?.step ?? 0
    const over = () => heads().at(-1)?.playing === false || at() > RAISED
    for (let from = at(); !over(); from = at())
      await until(() => over() || at() >= from + STAGE, `the hidden TM head past step ${from}`)
    expect(heads().at(-1), 'the hidden head where it stopped').toMatchObject({
      step: RAISED,
      playing: false,
      shown: false,
    })
    await pressToggle('tm')
    await until(() => host(TM) !== null, 'the TM view shown again')
    expect(lineOf(), 'the TM view shown again').toEqual(capStop(RAISED))
    await userEvent.selectOptions(speed(), was)
  }, 90_000)

  /**
   * **A LINK'S STEP PAST THE CAP STOPS AT IT** (spec §5.6): a link's run never raises a cap, so the leg shows its cap
   * stop, and the open's notice says why it is short of the link's step.
   */
  it("a link's TM step past the cap stops at the cap stop and says it is past the step cap", async () => {
    const wanted = 3 * CAP
    location.hash = await linkBeforeFlags({
      program: EXAMPLE,
      language: 'redextape',
      encoding: 'binary',
      workspace: serializeWorkspace(fourViewWorkspace()),
      positions: { tm: wanted },
    })
    await until(() => noticeText().startsWith("the link's"), 'the open’s notice of the TM step')
    expect(noticeText(), 'the open’s notice').toBe(
      `the link's TM step ${n(wanted)} is past the step cap — showing step ${n(CAP)}`,
    )
    expect(lineOf(), 'the TM view at the cap stop').toEqual(capStop(CAP))
  })

  /** `EXAMPLE` compiled, and `leaf`'s view at its cap stop by ⏭, which seeks there: its first fill stopped at the cap. */
  const toCapStop = async (leaf = TM): Promise<void> => {
    await compiled(EXAMPLE)
    await userEvent.click(toEnd(leaf))
    expect(lineOf(leaf), `precondition: ${leaf} at its cap stop`).toEqual(capStop(CAP))
  }

  /**
   * **A RECOMPILE WITHDRAWS `continue` AND THE FRONTIER ▶ FOR ITS WINDOW** (spec §7): one character typed at the TM cap
   * stop hides the one and turns off the other, and the new run's cap stop has both again. **READ IN THE DISPATCH'S OWN
   * TASK**: CodeMirror runs its update listeners inside `dispatch`, and a wait would hide that nothing is waited for.
   */
  it('a recompile withdraws continue and ▶ at the TM cap stop for its window, and the new run’s cap stop has them back', async () => {
    await toCapStop()
    expect(pressable(button(FORWARD)), 'precondition: ▶ at the cap stop').toBe(true)
    view.dispatch({ changes: { from: view.state.doc.length, insert: ' ' } })
    expect(
      { continue: extend().hidden, line: stepTextOf(TM), forward: pressable(button(FORWARD)) },
      'in the recompile’s window',
    ).toEqual({ continue: true, line: expect.stringContaining(' — recompiling'), forward: false })
    await firstFills(hearing.heard)
    await userEvent.click(toEnd())
    expect({ ...lineOf(), forward: pressable(button(FORWARD)) }, 'the new run’s cap stop').toEqual({
      ...capStop(CAP),
      forward: true,
    })
  })

  /**
   * **A CONTROL HIDDEN WHILE IT HOLDS THE FOCUS STRANDS IT ON `<body>`**, the hazard the next case's handoff answers:
   * the TM cap stop's `continue`, reached by Tab, hidden as a recompile hides it.
   */
  it('hiding the focused continue button at the TM cap stop strands the focus on body', async () => {
    await toCapStop()
    await tabToContinue()
    const b = extend()
    b.hidden = true
    try {
      // FIREFOX MOVES THE FOCUS OFF A HIDDEN CONTROL AT ITS NEXT RENDERING UPDATE, not in the task that hides it.
      await until(() => document.activeElement === document.body, 'the focus to leave the hidden continue for <body>')
    } finally {
      b.hidden = false
    }
  })

  /**
   * **A DISPATCH THAT WITHDRAWS THE FOCUSED `continue` HANDS THE FOCUS ON** (`step-controls.ts`): no gesture types
   * while the focus is on `continue`, but a document change dispatched then withdraws it under the keyboard, and the
   * focus goes to the nearest control of the strip that still works.
   */
  it('a dispatch that withdraws the focused continue button at the TM cap stop hands the focus to a live control of the TM strip', async () => {
    await toCapStop()
    await tabToContinue()
    view.dispatch({ changes: { from: view.state.doc.length, insert: ' ' } })
    const now = document.activeElement
    expect(
      {
        inStrip: now?.closest(`[data-leaf="${TM}"] .controls`) != null,
        live: now instanceof HTMLButtonElement && pressable(now) && !now.hidden,
      },
      `the focus once continue is withdrawn, on ${controlName(now)}`,
    ).toEqual({ inStrip: true, live: true })
  })

  /**
   * **ENTER ON `continue` HANDS THE FOCUS TO ▶, LIVE, WHILE THE LEG RECORDS AND AT ITS HIGH MARK** (spec §5.3, §7): the
   * raised leg follows its head, which stays on the stop, and records to its high mark ahead of it, where the worker
   * pauses it. The high mark is read from the frames: their charge past the stop, by the worker's own measure, reaches
   * `HIGH_MARK` and stays under it and one reply, the worker's measure being to within one reply. A worker that
   * paused late, or recorded on to the next cap, fails that bound.
   */
  it('Enter on continue at the TM cap stop hands the focus to ▶, live while the leg records and once it has recorded to its high mark ahead of the head', async () => {
    await toCapStop()
    await tabToContinue()
    hearing.hold()
    await userEvent.keyboard('{Enter}')
    await until(() => hearing.kept().some(tmFrames), 'the frames continue records')
    await hearing.release(tmFrames)
    await until(() => tmHeard(hearing.heard) > CAP, 'the page to take the first frames past the cap')
    for (let i = 0; i < 3; i += 1) await frame()
    expect(
      { focus: controlName(document.activeElement), live: pressable(button(FORWARD)) },
      'while the leg records',
    ).toEqual({ focus: FORWARD, live: true })

    const focus = watch(() => controlName(document.activeElement))
    await hearing.release()
    const ahead = () =>
      framesOfCompile(hearing.heard, 'tm').reduce(
        (sum, r) => r.frames.reduce((s, f) => (f.step > CAP ? s + LEG_FRAME_BYTES.tm(f) : s), sum),
        0,
      )
    await until(() => ahead() >= HIGH_MARK, 'the leg to record to its high mark ahead of the head')
    for (let i = 0; i < 3; i += 1) await frame()
    const reply = Math.max(
      ...framesOfCompile(hearing.heard, 'tm').map((r) =>
        r.frames.reduce((s, f) => (f.step > CAP ? s + LEG_FRAME_BYTES.tm(f) : s), 0),
      ),
    )
    expect(ahead() - reply, 'the charge past the stop, less its largest reply').toBeLessThan(HIGH_MARK)
    expect(focus(), 'what held the focus while the leg recorded on').toEqual([FORWARD])
    expect({ ...lineOf(), live: pressable(button(FORWARD)) }, 'once the leg reached its high mark').toEqual({
      line: `step ${n(CAP)} of ${n(CAP)}+`,
      continue: null,
      live: true,
    })
  })

  /**
   * **▶ AT THE CAP STOP OF A LEG ↺ REWOUND ASKS FOR MORE UNDER THE REWIND'S EPOCH** (spec §6, §7), which the worker
   * drops a request without. ↺ rewinds only once the ring has dropped step 0, and seeks there before: so the rxm leg is
   * taken on by `continue` and ⏭ until a ↺ rewinds, each ↺ before it read as a seek to step 0 and undone by ⏭.
   */
  it('↺ on the rxm view once step 0 is dropped rewinds it, ⏭ goes to the rewound leg’s cap stop, and ▶ there records on under the rewind’s epoch', async () => {
    await toCapStop(RXM)
    let cap = CAP
    for (;;) {
      const pressed = hearing.heard.length
      await userEvent.click(button(RESTART, RXM))
      if (requestsOf(hearing.heard.slice(pressed), 'rewind').length > 0) break
      expect(lineOf(RXM), `↺ at the cap stop at ${n(cap)}, with step 0 kept`).toEqual({
        line: `step 0 of ${n(CAP)}+`,
        continue: null,
      })
      await userEvent.click(toEnd(RXM))
      expect(lineOf(RXM), `precondition: ⏭ back to the cap stop at ${n(cap)}`).toEqual(capStop(cap))
      await userEvent.click(extend(RXM))
      const past = cap
      await until(() => newestIn(framesOfCompile(hearing.heard, 'rxm')) > past, `continue to record past ${n(past)}`)
      cap += EXTEND_STEPS
      expect(cap, 'precondition: a cap short of the rxm run’s end').toBeLessThan(EXAMPLE_RXM_STEPS)
      const b = toEnd(RXM)
      await userEvent.click(b)
      for (let from = stepOfLine(stepTextOf(RXM)); controlName(b) === STOP_HERE; from = stepOfLine(stepTextOf(RXM)))
        await until(
          () => controlName(b) !== STOP_HERE || stepOfLine(stepTextOf(RXM)) >= from + STAGE,
          `the rxm run past step ${from}`,
        )
      expect(lineOf(RXM), `precondition: ⏭ run to the cap stop at ${n(cap)}`).toEqual(capStop(cap))
    }
    expect(cap, 'precondition: a ↺ seek to the kept step 0 came before the rewind').toBeGreaterThan(CAP)
    const rewound = requestsOf(hearing.heard, 'rewind').findLast((r) => legOfKey(r.key) === 'rxm')?.epoch
    expect(rewound, 'precondition: the rewind of the rxm leg').toBeGreaterThan(0)
    await until(
      () => framesOfCompile(hearing.heard, 'rxm').some((r) => r.epoch === rewound && r.done === 'capped'),
      'the rewound leg’s fill to its cap',
    )

    const sought = hearing.heard.length
    await userEvent.click(toEnd(RXM))
    expect(
      { ...lineOf(RXM), runs: requestsOf(hearing.heard.slice(sought), 'run') },
      '⏭ seeks to the rewound leg’s cap stop',
    ).toEqual({ ...capStop(CAP), runs: [] })

    const pressed = hearing.heard.length
    await userEvent.click(button(FORWARD, RXM))
    expect(
      requestsOf(hearing.heard.slice(pressed), 'extend').map((r) => [legOfKey(r.key), r.epoch]),
      '▶ at the rewound leg’s cap stop',
    ).toEqual([['rxm', rewound]])
    await until(() => stepOfLine(stepTextOf(RXM)) > CAP, 'the step ▶ owes')
    expect(stepOfLine(stepTextOf(RXM)), 'the one step ▶ owed').toBe(CAP + 1)
  })

  describe('the clif view', () => {
    afterEach(async () => {
      if (toggle('clif').getAttribute('aria-pressed') === 'true') await pressToggle('clif')
    })

    /**
     * **HIDING A PLAYING CLIF VIEW STOPS ITS LEG** (spec §11 call 18): the hide drops the leg and its play, so the view
     * comes back at step 0, paused, though the steps its request records again have come.
     */
    it('a playing clif view hidden by its toggle and shown again is at step 0, paused', async () => {
      await compiled(EXAMPLE)
      await showClif()
      await userEvent.click(play(CLIF))
      await until(() => stepOfLine(stepTextOf(CLIF)) > 0, 'the clif view to play')
      await pressToggle('clif')
      expect(host(CLIF), 'precondition: the clif view hidden').toBeNull()
      await showClif()
      for (let i = 0; i < 3; i += 1) await frame()
      expect(
        { play: controlName(play(CLIF)), step: stepOfLine(stepTextOf(CLIF)) },
        'the clif view shown again',
      ).toEqual({ play: 'play', step: 0 })
    })

    /**
     * **A HELD CLIF LEG IS POSTED NOTHING, AND ⏭ WAITS OUT THE HOLD** (spec §6, §11 call 21): from a listing chosen
     * until its first frames the page's ring is the other listing's. The worker's replies are kept from the choice on,
     * so the hold lasts until they are handed on, and the reporter's frames pass before the posts are read.
     */
    it('during a clif hold no head, run or stop goes for the clif leg, and ⏭ pressed waits, focused and greyed, and runs once the hold ends', async () => {
      await compiled(EXAMPLE)
      await showClif()
      hearing.hold()
      const pressed = hearing.heard.length
      await chooseOther()
      await until(
        () => viewRequestsOf(hearing.heard.slice(pressed), 'clif').some((r) => r.kind === 'ensure-leg'),
        'the clif request the choice posts',
      )
      const epoch = viewRequestsOf(hearing.heard.slice(pressed), 'clif').find((r) => r.kind === 'ensure-leg')?.epoch
      const b = toEnd(CLIF)
      await userEvent.click(b)
      for (let i = 0; i < 3; i += 1) await frame()
      expect(clifPosts(hearing.heard.slice(pressed)), 'nothing posted for the held clif leg').toEqual([])
      expect(
        {
          focused: document.activeElement === b,
          ariaDisabled: b.ariaDisabled,
          greyed: alphaOf(getComputedStyle(b).color) < 1,
          name: controlName(b),
        },
        '⏭ waiting',
      ).toEqual({ focused: true, ariaDisabled: 'true', greyed: true, name: STOP_HERE })

      await hearing.release()
      await until(() => controlName(b) === TO_END, '⏭ to run the listing chosen to its cap stop')
      expect(
        requestsOf(hearing.heard.slice(pressed), 'run')
          .filter((r) => legOfKey(r.key) === 'clif')
          .map((r) => r.epoch),
        '⏭ run once the hold ended, on the listing chosen',
      ).toEqual([epoch])
      expect(lineOf(CLIF), '⏭ where its run stopped').toEqual({
        line: expect.stringMatching(CLIF_CAP_STOP),
        continue: 'continue',
      })
    })

    /**
     * **▶ AND `continue` AT THE CLIF CAP STOP ASK FOR NOTHING WHILE A LISTING CHOSEN IS HELD** (spec §6): the ring and
     * its stop are the other listing's, whose recording the worker has dropped.
     */
    it('▶ and continue at the clif cap stop ask for nothing while a listing chosen is held', async () => {
      await compiled(EXAMPLE)
      await showClif()
      await userEvent.click(toEnd(CLIF))
      // THE FILL ENDS AT ITS WINDOW, SHORT OF THE CAP STOP: ⏭ runs the leg on to it, and the run's frames land after
      // the click.
      await until(() => controlName(toEnd(CLIF)) === TO_END, '⏭ to run the clif leg to its cap stop')
      expect(lineOf(CLIF), 'precondition: ⏭ at the clif cap stop').toEqual({
        line: expect.stringMatching(CLIF_CAP_STOP),
        continue: 'continue',
      })
      hearing.hold()
      const pressed = hearing.heard.length
      await chooseOther()
      await until(
        () => viewRequestsOf(hearing.heard.slice(pressed), 'clif').some((r) => r.kind === 'ensure-leg'),
        'the clif request the choice posts',
      )
      await userEvent.click(button(FORWARD, CLIF), { force: true })
      expect(requestsOf(hearing.heard.slice(pressed), 'extend'), '▶ at the cap stop asks for nothing').toEqual([])
      await userEvent.click(extend(CLIF), { force: true })
      expect(requestsOf(hearing.heard.slice(pressed), 'extend'), 'continue asks for nothing').toEqual([])
      await hearing.release()
    })
  })
})
