import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { legOfKey } from '../../src/flag-keys'
import type { Leg } from '../../src/protocol'
import { hearSessionWorkers, requestsOf } from './clif-fixture'
import {
  alphaOf,
  compileGen,
  filled,
  filledHeard,
  firstFills,
  frames,
  framesOfCompile,
  LONG_SRC,
  newestIn,
  pressable,
  SHELL,
  segments,
  settledFocus,
  showWideDefault,
  startDropped,
  stepOfLine,
  stepTextOf,
  until,
  watch,
} from './harness'
import { dropStart, pressToEnd, runPast } from './user-event-fixture'

/** The `fact` example, which the CLIF leg builds. */
const FACT = (EXAMPLES.find((e) => e.id === 'fact')?.text ?? '').replace('fn fact(n)', 'fn fact(n: Nat) -> Nat')

/** The hidden-recording spec's example, whose rxm run is longer than its first fill. */
const EXAMPLE = 'let mut n = 100000; while n > 0 { n = n - 1; } n'

const RESTART = 'back to step 0'
const FORWARD = 'one step forward'
const BACK = 'one step back'

/** The speed, in steps a second, the TM view plays at across a rewind. */
const PLAY_SPEED = 15

/** How many `◀` take the TM view back from its newest step: two seconds of play at `PLAY_SPEED`. */
const PLAY_ROOM = 2 * PLAY_SPEED

let view: EditorView

/** A session worker's reply not yet handed to the page, with its kind and leg, so a wait can name what it holds. */
type Held = { readonly kind: string; readonly leg: unknown; readonly epoch: unknown; readonly hand: () => void }

/**
 * The session workers' replies the page has not been handed yet, or `null` while they reach it as they come, **SO THAT
 * A STATE THE PAGE PASSES THROUGH WHILE A LEG RECORDS HOLDS STILL** for a gesture or a read. The worker records on; the
 * page sees a slower one. **THE LANGUAGE SERVER'S REPLIES ARE NOT HELD**: they move no step line, button or readout,
 * the states held still here.
 */
let held: Held[] | null = null

/**
 * The `result` replies the page has been handed. **THE READOUT'S λ SEGMENT COMES FROM A `result` ALONE**, a message of
 * its own after the frames whose end the step line shows, and `until` polls on a timer that can run between the two.
 */
let resultsIn = 0

/** The page's own `Worker`: `beforeAll` wraps it so that the session replies can be held, and `afterAll` puts it back. */
const PageWorker = globalThis.Worker

/** The requests and the replies the page was handed, which `beforeAll` hears from outside the hold. */
let hearing: ReturnType<typeof hearSessionWorkers>

/** The copies of held replies that `release` hands the page, which the hold lets through. */
const handed = new WeakSet<Event>()

/**
 * Holds a session worker's reply while `held` is a list, and counts the `result`s it lets reach the page. **ONE
 * LISTENER, THE WORKER'S FIRST**, which stops a reply before the app's and later dispatches a copy, so the app's own
 * listeners are added and removed untouched.
 */
const hold = (worker: Worker, e: MessageEvent): void => {
  if (held === null || handed.has(e)) {
    if (e.data?.kind === 'result') resultsIn += 1
    return
  }
  e.stopImmediatePropagation()
  held.push({
    kind: String(e.data?.kind),
    leg: e.data?.leg,
    epoch: e.data?.epoch,
    hand: () => {
      const copy = new MessageEvent('message', { data: e.data })
      handed.add(copy)
      worker.dispatchEvent(copy)
    },
  })
}

/** Hand the page the replies held so far; `then` is whether to go on holding the ones after them. */
const release = (then: 'hold' | 'let through') => {
  const replies = held ?? []
  held = then === 'hold' ? [] : null
  for (const reply of replies) reply.hand()
}

/** Hand the page the held replies up to the first of `kind` on `leg`, that one included, and go on holding the rest. */
const releaseThrough = (kind: string, leg: string, epoch?: number) => {
  const replies = held ?? []
  const upTo =
    replies.findIndex((r) => r.kind === kind && r.leg === leg && (epoch === undefined || r.epoch === epoch)) + 1
  held = replies.slice(upTo)
  for (const reply of replies.slice(0, upTo)) reply.hand()
}

const line = (leaf: string) => stepTextOf(leaf)
const button = (leaf: string, name: string) =>
  document.querySelector(`[data-leaf="${leaf}"] .controls button[aria-label="${name}"]`) as HTMLButtonElement
const lambdaSegment = () => segments().find((s) => s.startsWith('λ')) ?? ''
/** `leaf`'s view. */
const pane = (leaf: string) => document.querySelector(`[data-leaf="${leaf}"]`) as HTMLElement

/**
 * The `frames` replies the page was handed for `leaf`'s leg in its recording now: the program just dispatched, in the
 * epoch of the leg's newest rewind, or of its first fill.
 */
const framesNow = (leaf: string) => {
  const leg = leaf.replace(/-\d+$/, '') as Leg
  const all = framesOfCompile(hearing.heard, leg)
  const gen = compileGen(hearing.heard)
  const rewind = requestsOf(hearing.heard, 'rewind').findLast((r) => legOfKey(r.key) === leg && r.gen === gen)
  const epoch = rewind?.epoch ?? all[0]?.epoch
  return all.filter((r) => r.epoch === epoch)
}

/** Whether the page was last handed a reply that stops `leaf`'s recording now. */
const stoppedNow = (leaf: string): boolean => (framesNow(leaf).at(-1)?.done ?? null) !== null

/**
 * Whether the page holds the end of `leaf`'s fill now: a rewind's (`filled`), whose first chunk carries its step 0, or
 * the program's first fill (`filledHeard`), whose step 0 the build's `compiled` reply carries.
 */
const fillOver = (leaf: string): boolean => {
  const now = framesNow(leaf)
  return now[0]?.epoch === 0 ? filledHeard(hearing.heard, leaf.replace(/-\d+$/, '') as Leg) : filled(now)
}

/**
 * A view's step, and the newest step it holds, from the replies the page was handed: **ITS LINE NO LONGER SAYS IT**,
 * reading the run's length or no length at all.
 */
const at = (leaf: string): { step: number; of: number } => {
  const step = stepOfLine(line(leaf))
  if (Number.isNaN(step)) throw new Error(`no step in ${leaf}'s "${line(leaf)}"`)
  return { step, of: newestIn(framesNow(leaf)) }
}

/**
 * The TM view's reserve, its line's widest form, which reads the newest step the view holds: `data-reserve` without
 * the ` · ` it starts with after the state's name, which a view drawing a frame shows first.
 */
const tmReserve = () =>
  (document.querySelector('[data-leaf="tm-0"] .tm-reserved')?.getAttribute('data-reserve') ?? '').replace(/^ · /, '')

/**
 * **A RECORDING IS WAITED ON IN STAGES OF THIS MANY STEPS**, each within `until`'s one bound: a stage that records
 * nothing fails where a single long wait would not.
 */
const STAGE = 37_000

/** `STAGE` for the λ leg, whose steps each cost far more than a TM step. */
const LAMBDA_STAGE = 250

/**
 * The fill a rewind of `leaf` records over, waited on in stages, and its line back on `first`, its first fill's: **THE
 * LINE ALONE CANNOT SAY THE FILL IS OVER**, reading the same from the fill's first frames to its stop. **READ AT THE
 * FILL'S END WITH NO BARRIER**: the head stays on step 0, in the fill's first reply, and what the leg recorded past
 * that reply pauses it at the fill's end while the reply is under three quarters of the window, as every caller's
 * is; so nothing records after the end, and the line at step 0 reads the same however far the leg has recorded.
 */
const refills = async (leaf: string, first: string): Promise<void> => {
  for (let from = 0; !fillOver(leaf); from = at(leaf).of)
    await until(() => fillOver(leaf) || at(leaf).of >= from + STAGE, `${leaf}'s fill again past step ${from} to end`)
  expect(line(leaf), `${leaf} back on its first-fill line`).toBe(first)
}

/**
 * `src` compiled fresh and its first fills over (`firstFills`): each view's first-fill line. **THE COMPILE'S `result`
 * IS WAITED ON HERE** because the worker posts it after the first fills' frames, so a case's count of `result`s
 * started before it lands would rise on it rather than on the case's own.
 */
const compiled = async (src: string): Promise<First> => {
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: src } })
  await firstFills(hearing.heard)
  const first = { tm: line('tm-0'), rxm: line('rxm-0'), lambda: line('lambda-0') }
  for (const [leg, l] of Object.entries(first)) {
    expect(l, `precondition: the ${leg} view at step 0`).toMatch(/^step 0\b/)
    expect(filledHeard(hearing.heard, leg as Leg), `precondition: the ${leg} view's first fill is over`).toBe(true)
  }
  return { ...first, newest: { tm: at('tm-0').of, rxm: at('rxm-0').of, lambda: at('lambda-0').of } }
}

/** Each view's first-fill line, by leg, and the newest step each fill recorded. */
type First = Record<'tm' | 'rxm' | 'lambda', string> & { readonly newest: Record<'tm' | 'rxm' | 'lambda', number> }

/** Each of `leaves`' lines, by leaf. */
const linesOf = (leaves: readonly string[]) => Object.fromEntries(leaves.map((l) => [l, line(l)]))

/**
 * Each of `leaves` stepped to step 3 by three clicks on its ▶, and their lines. **OFF STEP 0, A VIEW SHOWS WHETHER A
 * REWIND OF ANOTHER MOVED IT**: on its first-fill line at step 0, a rewind of it would land on that line again.
 */
const stepped = async (leaves: readonly string[]): Promise<Record<string, string>> => {
  for (const leaf of leaves) for (let i = 0; i < 3; i += 1) await userEvent.click(button(leaf, FORWARD))
  expect(
    leaves.map((l) => at(l).step),
    `precondition: three clicks stepped ${leaves.join(' and ')}`,
  ).toEqual(leaves.map(() => 3))
  return linesOf(leaves)
}

/** `compiled`, then the TM view's step 0 dropped by `dropStart`. */
const dropsStepZero = async (src: string): Promise<First> => {
  const first = await compiled(src)
  await dropStart(pane('tm-0'), () => startDropped(hearing.heard, 'tm'))
  return first
}

/**
 * **↺ GOES TO STEP 0 OF ITS OWN VIEW**, in the app with all four views and the worker recording: where the view's step
 * 0 was dropped it records the leg's first fill again, and every other view keeps its place (hidden-recording spec
 * §4.1). Each case compiles its own program, so that its first fills are its own, and reads each view's first-fill line
 * before it acts, so that the rewound fill is held to the line the leg showed rather than to a count written here.
 */
describe('↺ back to step 0, in the app', () => {
  beforeAll(async () => {
    globalThis.Worker = new Proxy(PageWorker, {
      construct(target, args: ConstructorParameters<typeof Worker>, newTarget) {
        const worker: Worker = Reflect.construct(target, args, newTarget)
        if (String(args[0]).includes('session-worker'))
          worker.addEventListener('message', (e) => hold(worker, e as MessageEvent))
        return worker
      },
    })
    hearing = hearSessionWorkers()
    await page.viewport(1280, 896)
    document.body.innerHTML = SHELL
    view = await (await import('../../src/main')).ready
    await showWideDefault()
  })
  // A TEST THAT FAILS WHILE IT HOLDS THE REPLIES WOULD LEAVE THE NEXT ONE'S RUN NEVER ARRIVING.
  afterEach(() => {
    release('let through')
    // EACH CASE COMPILES ITS OWN PROGRAM, so what an earlier one heard is never read and need not be kept.
    hearing.heard.length = 0
  })
  afterAll(() => {
    hearing.restore()
    globalThis.Worker = PageWorker
  })

  it('↺ on the TM view whose step 0 was dropped records its first fill again; the rxm and λ views keep their steps, and ↺ on the rxm view, its step 0 kept, seeks', async () => {
    const first = await dropsStepZero(LONG_SRC)
    const others = await stepped(['rxm-0', 'lambda-0'])

    await userEvent.click(button('tm-0', RESTART))
    await refills('tm-0', first.tm)
    expect(linesOf(['rxm-0', 'lambda-0']), 'the other views after the TM rewind').toEqual(others)

    held = []
    await userEvent.click(button('rxm-0', RESTART))
    expect(line('rxm-0'), 'the rxm view at once after its ↺, with the replies held').toBe(first.rxm)
  }, 90_000)

  it('↺ on the λ view whose run ended past a dropped step 0 records its first fill again, and the readout keeps the λ value', async () => {
    const first = await compiled(`${LONG_SRC} `)
    expect(framesNow('lambda-0').at(-1)?.done, 'precondition: the λ first fill stopped at its window').toBeNull()
    const ran = resultsIn
    await pressToEnd(pane('lambda-0'))
    for (let from = at('lambda-0').step; resultsIn <= ran; from = at('lambda-0').step)
      await until(
        () => resultsIn > ran || at('lambda-0').step >= from + LAMBDA_STAGE,
        `the λ view’s ⏭ run past step ${from} to its end and its result`,
      )
    expect(line('lambda-0'), 'precondition: the λ run ended, the view on its end').toMatch(/^step ([\d,]+) of \1$/)
    expect(at('lambda-0').step, 'precondition: past the first fill, so the run past it dropped step 0').toBeGreaterThan(
      first.newest.lambda,
    )
    await until(() => lambdaSegment().startsWith('λ ['), 'the readout to name the λ value')
    const value = lambdaSegment()
    const others = await stepped(['tm-0', 'rxm-0'])

    await userEvent.click(button('lambda-0', RESTART))
    await refills('lambda-0', first.lambda)
    expect(linesOf(['tm-0', 'rxm-0']), 'the other views after the λ rewind').toEqual(others)
    // **A CLIF PASS POSTS A `result` AFTER ITS FIRST FILL**, which a rewind's fill does not: the CLIF view, shown, asks
    // for one. Hidden again after, as the later cases expect.
    const before = resultsIn
    const clifToggle = document.querySelector('#views-shown button[data-shows="clif"]') as HTMLButtonElement
    await userEvent.click(clifToggle)
    try {
      await until(() => resultsIn > before, 'the result after the CLIF pass’s first fill')
      expect(lambdaSegment(), 'the readout’s λ segment after the λ rewind and a CLIF result').toBe(value)
    } finally {
      await userEvent.click(clifToggle)
    }
  }, 90_000)

  it('↺ on the rxm view whose step 0 was dropped records its first fill again, and ⏭ runs the rewound leg on', async () => {
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: EXAMPLE } })
    await firstFills(hearing.heard, 'rxm-0')
    const first = line('rxm-0')
    expect(at('rxm-0').step, 'precondition: the rxm view at step 0').toBe(0)

    await dropStart(pane('rxm-0'), () => startDropped(hearing.heard, 'rxm'))

    await userEvent.click(button('rxm-0', RESTART))
    await refills('rxm-0', first)

    // **`⏭`'S RUN OF THE REWOUND LEG CARRIES ITS NEW EPOCH**, which the worker drops a run without: read from the
    // request, since the lookahead the press starts brings frames either way (`runPast`).
    const pressed = hearing.heard.length
    await runPast(pane('rxm-0'))
    const rewound = requestsOf(hearing.heard, 'rewind').findLast((r) => legOfKey(r.key) === 'rxm')?.epoch
    expect(rewound, 'precondition: the rewind of the rxm leg').toBeGreaterThan(0)
    expect(
      requestsOf(hearing.heard.slice(pressed), 'run').map((r) => [legOfKey(r.key), r.epoch]),
      'the run ⏭ posts',
    ).toEqual([['rxm', rewound]])
  }, 90_000)

  it('⏵ plays on from step 0 across a rewind, ⏸ off until the first frames come', async () => {
    const first = await dropsStepZero(`${LONG_SRC}  `)
    // **`PLAY_ROOM` STEPS BEHIND THE STOP**, so that `⏵` is stepping through frames the ring holds when `↺` is pressed,
    // wherever the frames in flight at the stop left the newest step.
    const stopped = at('tm-0').step
    for (let i = 0; i < PLAY_ROOM; i += 1) await userEvent.click(button('tm-0', BACK))
    expect(at('tm-0').step, 'precondition: the TM view stepped back').toBe(stopped - PLAY_ROOM)
    const speed = document.querySelector('[data-leaf="tm-0"] .controls select.speed') as HTMLSelectElement
    const was = speed.value
    await userEvent.selectOptions(speed, String(PLAY_SPEED))
    expect(speed.value, `precondition: the TM view plays at ${PLAY_SPEED}/s`).toBe(String(PLAY_SPEED))
    await userEvent.click(button('tm-0', 'play'))
    expect(button('tm-0', 'pause'), 'precondition: the TM leg plays').not.toBe(null)

    held = []
    await userEvent.click(button('tm-0', RESTART))
    await frames()
    await frames()
    expect(line('tm-0'), 'the TM line while the first frames are held').toBe(`${first.tm} …`)
    expect(button('tm-0', 'pause')?.disabled, '⏸ while the first frames are held').toBe(true)

    release('let through')
    await until(() => at('tm-0').step >= 1, 'the TM view to play on from step 0')
    expect(fillOver('tm-0'), 'the TM view playing on while the rewound fill records').toBe(false)
    // THE VIEW'S OWN NEWEST STEP, which an old run's frame kept after the ↺ would carry past the first fill's.
    const viewNewest = stepOfLine(tmReserve())
    expect(viewNewest, `the newest step the view holds, of the rewound fill: "${tmReserve()}"`).toBeLessThanOrEqual(
      first.newest.tm,
    )
    expect(button('tm-0', 'pause')?.disabled, '⏸ live, the leg still playing').toBe(false)
    await userEvent.click(button('tm-0', 'pause'))
    await userEvent.selectOptions(speed, was)
  }, 90_000)

  it('↺ by Enter waits greyed with the focus while the first frames come, and is live with it once they have', async () => {
    const first = await dropsStepZero(`${LONG_SRC}   `)
    const restart = button('tm-0', RESTART)
    restart.focus()
    expect(document.activeElement, 'precondition: ↺ took the focus').toBe(restart)
    held = []
    await userEvent.keyboard('{Enter}')
    expect(await settledFocus(), 'where the focus settles while the first frames are held').toBe(RESTART)
    expect(document.activeElement, 'what holds the focus while the first frames are held').toBe(restart)
    expect(restart.ariaDisabled, '↺ waits while the first frames are held').toBe('true')
    const faint = Number(getComputedStyle(button('tm-0', FORWARD)).opacity)
    expect(faint, 'precondition: ▶, disabled while the first frames are held, is drawn faint').toBeLessThan(1)
    expect(alphaOf(getComputedStyle(restart).color), '↺ greyed: its glyph as faint as ▶’s').toBeCloseTo(faint, 2)
    expect(line('tm-0'), 'the TM line while the first frames are held').toBe(`${first.tm} …`)

    // OF THE REWIND'S EPOCH: a frame of the run the ↺ stopped can still be on its way, and the page drops it.
    const epoch = requestsOf(hearing.heard, 'rewind').findLast((r) => legOfKey(r.key) === 'tm')?.epoch
    await until(
      () => held?.some((r) => r.kind === 'frames' && r.leg === 'tm' && r.epoch === epoch) ?? false,
      'the rewind’s first frames to be held',
    )
    releaseThrough('frames', 'tm', epoch)
    await until(() => at('tm-0').of > 0, 'the rewind’s first frames on the TM line')
    expect(fillOver('tm-0'), 'precondition: the rewind records on').toBe(false)
    expect(await settledFocus(), 'where the focus settles at the rewind’s first frames').toBe(RESTART)
    expect(document.activeElement, 'what holds the focus at the rewind’s first frames').toBe(restart)
    expect(
      { disabled: restart.disabled, ariaDisabled: restart.ariaDisabled },
      '↺ at the rewind’s first frames',
    ).toEqual({ disabled: false, ariaDisabled: null })

    release('let through')
    await refills('tm-0', first.tm)
    expect(await settledFocus(), 'where the focus settles once the fill is in').toBe(RESTART)
    expect(document.activeElement, 'what holds the focus once the fill is in').toBe(restart)
    expect(restart.ariaDisabled, '↺ is live').toBe(null)
    expect(restart.disabled, '↺ is not disabled').toBe(false)
  }, 90_000)

  it('↺ while the recording that dropped step 0 still brings frames keeps none of them', async () => {
    const first = await compiled(`${LONG_SRC}    `)
    const newest = await pressToEnd(pane('tm-0'))
    await until(
      () => at('tm-0').step > newest && line('tm-0').includes('…'),
      'the TM view to follow the run past its first fill while it records',
    )
    held = []
    await until(
      () => held?.some((r) => r.kind === 'frames' && r.leg === 'tm') ?? false,
      'a frames reply of that recording to be held',
    )
    await userEvent.click(button('tm-0', RESTART))
    const seen = watch(tmReserve)

    release('let through')
    await refills('tm-0', first.tm)
    // THE WATCH SAMPLES ONCE A FRAME, so it is read once the view has drawn the refill's last frames.
    await until(() => stepOfLine(tmReserve()) === first.newest.tm, 'the view to draw the refill’s newest step')
    await frames()
    const reserves = seen()
    // EVERY RESERVE READ A STEP, AND THE LAST THE REFILL'S NEWEST: a watch that parsed nothing would pass on anything.
    expect(
      reserves.filter((r) => Number.isNaN(stepOfLine(r))),
      'the reserves that read no step',
    ).toEqual([])
    expect(stepOfLine(reserves.at(-1) ?? ''), 'the last reserve, at the refill’s newest step').toBe(first.newest.tm)
    const past = reserves.filter((r) => stepOfLine(r) > first.newest.tm)
    expect(past, 'the reserves from the ↺ on with a newest step past the first fill’s').toEqual([])
  }, 90_000)

  /**
   * **↺ DURING A RECOMPILE IS A SEEK**, even with step 0 dropped (hidden-recording spec §6): the program's keystroke
   * claims the new generation at once, and the frames the view holds are the old one's. The replies are held from
   * before the key, so the recompile is still in flight at the click.
   */
  it('↺ during a recompile, on the TM view whose step 0 was dropped, seeks, and the recompile records from step 0', async () => {
    const first = await dropsStepZero(`${LONG_SRC}      `)
    expect(pressable(button('tm-0', BACK)), 'precondition: the view stands past the oldest kept step').toBe(true)
    view.dispatch({ selection: { anchor: view.state.doc.length } })
    view.focus()
    await until(() => view.hasFocus, 'the program’s editor to take the focus')
    held = []
    await userEvent.keyboard(' ')
    expect(line('tm-0'), 'precondition: the keystroke started a recompile').toContain('— recompiling')

    await userEvent.click(button('tm-0', RESTART))
    // ◀ OFF ON A STEP AFTER 0 IS THE OLDEST KEPT STEP, where a rewind would have emptied the ring and read step 0.
    expect(
      {
        pastZero: at('tm-0').step > 0,
        back: pressable(button('tm-0', BACK)),
        recompiling: line('tm-0').includes('— recompiling'),
      },
      'the view at once after ↺, the replies held',
    ).toEqual({ pastZero: true, back: false, recompiling: true })
    release('let through')
    await until(
      () => line('tm-0').startsWith('step ') && !line('tm-0').includes('— recompiling'),
      'the recompile’s first TM frames',
    )
    await refills('tm-0', first.tm)
  }, 90_000)

  /**
   * **↺ ON A MACHINE VIEW OF THE PROGRAM RESTARTS IT AND THROWS NOTHING.** Each view is stepped off step 0 before
   * its ↺, so a ↺ that did nothing would leave it there; what the presses threw is read before where they left the
   * views, since a ↺ that throws before it seeks leaves its view where it was.
   */
  it('↺ on the program’s TM, rxm and clif views restarts each at step 0 and throws nothing', async () => {
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: FACT } })
    const toggle = document.querySelector('#views-shown button[data-shows="clif"]') as HTMLButtonElement
    await userEvent.click(toggle)
    const leaves = ['tm-0', 'rxm-0', 'clif-0']
    const ready = (l: string) => stoppedNow(l) && /^step 0\b/.test(line(l)) && !line(l).includes('recompiling')
    await until(() => leaves.every(ready), 'each machine view at step 0, its first fill over')
    const thrown: string[] = []
    const onError = (e: ErrorEvent) => thrown.push(String(e.error ?? e.message))
    const onRejection = (e: PromiseRejectionEvent) => thrown.push(String(e.reason))
    addEventListener('error', onError)
    addEventListener('unhandledrejection', onRejection)
    const after: Record<string, number> = {}
    try {
      for (const leaf of leaves) {
        await userEvent.click(button(leaf, FORWARD))
        expect(at(leaf).step, `precondition: ▶ stepped ${leaf}`).toBe(1)
        await userEvent.click(button(leaf, RESTART))
        after[leaf] = at(leaf).step
      }
    } finally {
      removeEventListener('error', onError)
      removeEventListener('unhandledrejection', onRejection)
    }
    expect(thrown, 'what the presses threw').toEqual([])
    expect(after, 'each view after its ↺').toEqual({ 'tm-0': 0, 'rxm-0': 0, 'clif-0': 0 })
    await userEvent.click(toggle)
  }, 90_000)

  it('lets the app take back a listener it gave a session worker, while replies are held and after', async () => {
    const worker = new Worker(new URL('../../src/session-worker.ts', import.meta.url), { type: 'module' })
    try {
      let heard = 0
      const listener = () => {
        heard += 1
      }
      worker.addEventListener('message', listener)
      worker.removeEventListener('message', listener)
      held = []
      worker.dispatchEvent(new MessageEvent('message', { data: null }))
      release('let through')
      worker.dispatchEvent(new MessageEvent('message', { data: null }))
      expect(heard, 'what the listener taken back heard').toBe(0)
    } finally {
      worker.terminate()
    }
  })
})

describe('the hold on the session workers, once the cases above are done', () => {
  it('has given the page its own `Worker` back, its prototype untouched', () => {
    expect(globalThis.Worker, 'the constructor').toBe(PageWorker)
    expect(Worker.prototype.addEventListener, 'what adds a listener').toBe(EventTarget.prototype.addEventListener)
  })
})
