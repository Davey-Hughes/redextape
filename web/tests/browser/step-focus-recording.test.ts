import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { hearSessionWorkers } from './clif-fixture'
import {
  controlName,
  filledHeard,
  firstFills,
  frames,
  framesOfCompile,
  LONG_SRC,
  pressable,
  resetToFirstLoad,
  SHELL,
  settledFocus,
  stepOfLine,
  tmHeard,
  tmStepText,
  until,
  watch,
} from './harness'
import { pressToEnd, viewKey } from './user-event-fixture'

const BACK = 'one step back'
const FORWARD = 'one step forward'
const NEWEST = 'to the end'
const STOP_HERE = 'stop here'

let view: EditorView

/**
 * The session workers' replies the page has not been handed yet, or `null` while they reach it as they come. **SO THAT
 * A STATE THE PAGE PASSES THROUGH WHILE IT RECORDS HOLDS STILL** for a gesture or a read, where the worker can fill the
 * history faster than a gesture lands. The worker records on; the page sees a slower one. **THE LANGUAGE SERVER'S
 * REPLIES ARE NOT HELD**: one landing first would meet a wait for the recording's first batch and be all `release` hands
 * over.
 */
let held: (() => void)[] | null = null

/** The page's own `Worker`: `beforeAll` wraps it so that the session replies can be held, and `afterAll` puts it back. */
const PageWorker = globalThis.Worker

/** The requests and the replies the page was handed, which `beforeAll` hears from outside the hold. */
let hearing: ReturnType<typeof hearSessionWorkers>

/** The copies of held replies that `release` hands the page, which the hold lets through. */
const handed = new WeakSet<Event>()

/**
 * Holds a session worker's reply while `held` is a list. **ONE LISTENER, THE WORKER'S FIRST**, which stops a reply
 * before the app's and later dispatches a copy, so the app's own listeners are added and removed untouched.
 */
const hold = (worker: Worker, e: MessageEvent): void => {
  if (held === null || handed.has(e)) return
  e.stopImmediatePropagation()
  held.push(() => {
    const copy = new MessageEvent('message', { data: e.data })
    handed.add(copy)
    worker.dispatchEvent(copy)
  })
}

/** Hand the page the replies held so far; `then` is whether to go on holding the ones after them. */
const release = (then: 'hold' | 'let through') => {
  const replies = held ?? []
  held = then === 'hold' ? [] : null
  for (const reply of replies) reply()
}

const strip = () => document.querySelector('[data-leaf="tm-0"] .controls') as HTMLElement
const button = (name: string) => strip().querySelector(`button[aria-label="${name}"]`) as HTMLButtonElement

/**
 * Whether the TM leg's first chunk is in and its first fill records on: **THE REPLIES THE PAGE WAS HANDED, NOT THE
 * LINE**, which reads the same from the build's `compiled` reply, which carries step 0, to the end of the fill. **THE
 * FILL'S END BY `filledHeard`**, not by a chunk's `done`, which a fill that reaches its window need not post.
 */
const firstChunkIn = (): boolean =>
  framesOfCompile(hearing.heard, 'tm').some((r) => r.frames.length > 0) && !filledHeard(hearing.heard, 'tm')

/** The readout's step, and the newest step the page holds, from the replies it was handed. */
const at = (): { step: number; of: number } => {
  const step = stepOfLine(tmStepText())
  if (Number.isNaN(step)) throw new Error(`no step in "${tmStepText()}"`)
  return { step, of: tmHeard(hearing.heard) }
}

/**
 * **A RECORDING IS WAITED ON IN STAGES OF THIS MANY STEPS**, each within `until`'s one bound: a stage that records
 * nothing fails where a single long wait would not.
 */
const STAGE = 37_000

/**
 * **A `⏭` WAITS WITH THE FOCUS WHILE ITS RUN GOES ON** (`step-controls.ts`), in the app with the worker recording, and
 * its next press stops the run; `▶` at the newest step of a run still recording waits and takes the one step its press
 * owes when it comes.
 */
describe('a step button a recording turns off under the focus, in the app', () => {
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
    document.body.innerHTML = SHELL
    view = await (await import('../../src/main')).ready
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

  it('▶ by Enter at the newest step of a run still recording waits with the focus, and takes one step when it comes, live', async () => {
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: LONG_SRC } })
    await firstFills(hearing.heard)
    // `⏭` PUTS THE HEAD ON THE NEWEST STEP THE PAGE HOLDS AND ITS NEXT PRESS STOPS THE RUN THERE, the replies held from
    // before the first press, so that no frame of the run carries the newest step past the head.
    held = []
    await pressToEnd(strip().closest('[data-leaf]') as HTMLElement)
    expect(await settledFocus(), 'precondition: ⏭ holds the focus while it runs').toBe(STOP_HERE)
    await userEvent.keyboard('{Enter}')
    expect(pressable(button(NEWEST)), 'precondition: the run stopped, ⏭ live').toBe(true)
    button(FORWARD).focus()
    const first = at()
    expect(first.step, 'precondition: the head at the frontier').toBe(first.of)
    expect(tmStepText(), 'precondition: a run still recording').toMatch(/ …$/)

    await userEvent.keyboard('{Enter}')
    expect(button(FORWARD).ariaDisabled, '▶ waits for the step its press owes').toBe('true')
    expect(await settledFocus(), 'where the focus settles while it waits').toBe(FORWARD)
    await until(() => (held?.length ?? 0) > 0, 'the frames the worker records ahead of the head')
    release('let through')
    await until(() => at().step > first.of, 'the page to take the frames and the step owed')
    const chunk = at()
    expect(chunk.of, 'precondition: the frames brought more than one step').toBeGreaterThan(first.of + 1)
    expect(chunk.step, 'the one step the Enter owed').toBe(first.of + 1)
    expect(await settledFocus(), 'where the focus settles once its step has come').toBe(FORWARD)
    expect(pressable(button(FORWARD)), '▶ once its step has come').toBe(true)
  }, 90_000)

  it('⏭ clicked while it records runs, waiting with the focus, and Enter on it stops the run where it got to', async () => {
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: `${LONG_SRC} ` } })
    await until(firstChunkIn, 'the first recording’s first chunk')
    held = []
    const newest = button(NEWEST)
    await userEvent.click(newest)
    expect(tmStepText(), 'precondition: the click landed while the page knew it to be recording').toContain('…')
    expect(await settledFocus(), 'where the focus settles while it runs').toBe(STOP_HERE)
    expect(newest.ariaDisabled, '⏭ waits while it runs').toBe('true')
    await stopsOnEnter(
      newest,
      watch(() => controlName(document.activeElement)),
    )
  }, 90_000)

  /**
   * **A REBUILD THAT GIVES THE FOCUS BACK KEEPS A RUNNING `⏭` FOCUSED AND WAITING** (`pane-host.ts`'s `keepingFocus`):
   * a divider's drag and a view key. Each starts from the source and TM views side by side, and `⏭` clicked while the
   * page shows a recording, its replies held. Its next press stops the run, as where nothing was rebuilt.
   */
  const runningNewest = async (src: string): Promise<HTMLButtonElement> => {
    await page.viewport(1280, 896)
    await resetToFirstLoad()
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: src } })
    await until(firstChunkIn, 'the first recording’s first chunk')
    held = []
    const newest = button(NEWEST)
    await userEvent.click(newest)
    expect(tmStepText(), 'precondition: the click landed while the page knew it to be recording').toContain('…')
    expect(await settledFocus(), 'precondition: where the focus settles while it runs').toBe(STOP_HERE)
    expect(newest.ariaDisabled, 'precondition: ⏭ waits while it runs').toBe('true')
    return newest
  }

  /**
   * The replies let through, the run past the first fill, and Enter on `newest`, which stops it: named `to the end` and
   * live with the focus, the head where the stop found it. `focus` is the watch begun with the run.
   */
  const stopsOnEnter = async (newest: HTMLButtonElement, focus: () => string[]): Promise<void> => {
    release('let through')
    await until(() => at().of > STAGE, 'the run to record a stage')
    await userEvent.keyboard('{Enter}')
    const stopped = at().step
    expect(pressable(newest), '⏭ once stopped').toBe(true)
    expect(await settledFocus(), 'where the focus settles once stopped').toBe(NEWEST)
    expect(focus(), 'what held the focus from the run until it settled').toEqual([STOP_HERE, NEWEST])
    await frames()
    expect(at().step, 'the step shown two frames after the stop').toBe(stopped)
  }

  /** The layout's one divider, dragged 80 px along its split by the driver's pointer. */
  const dragDivider = async (): Promise<void> => {
    const divider = document.querySelector('#views .layout-divider') as HTMLElement
    const views = document.querySelector('#views') as HTMLElement
    const [at, area] = [divider.getBoundingClientRect(), views.getBoundingClientRect()]
    const before = divider.getAttribute('aria-valuenow')
    await userEvent.dragAndDrop(divider, views, {
      targetPosition: { x: at.left - area.left + 80, y: at.top - area.top + at.height / 2 },
    })
    const after = document.querySelector('#views .layout-divider')?.getAttribute('aria-valuenow')
    expect(after, 'precondition: the drag moved the divider').not.toBe(before)
  }

  it('⏭ running through a divider’s drag keeps the focus and waits on; Enter on it then stops the run', async () => {
    const newest = await runningNewest(`${LONG_SRC}   `)
    const focus = watch(() => controlName(document.activeElement))
    await dragDivider()
    expect(await settledFocus(), 'where the focus settles after the drag').toBe(STOP_HERE)
    expect(newest.ariaDisabled, '⏭ waits on after the drag').toBe('true')
    expect(newest.disabled, '⏭ is not disabled after the drag').toBe(false)
    await stopsOnEnter(newest, focus)

    // THE REPLIES ARE HELD, so that the frames still on their way move nothing under the tabs and the drag.
    held = []
    await userEvent.tab({ shift: true })
    await userEvent.tab({ shift: true })
    expect(await settledFocus(), 'precondition: Shift+Tab twice from ⏭ reaches a live ◀').toBe(BACK)
    await dragDivider()
    expect(await settledFocus(), 'where the focus on ◀ settles after the drag').toBe(BACK)
  }, 90_000)

  it('⏭ running through a view key keeps the focus and waits on; Enter on it then stops the run', async () => {
    const newest = await runningNewest(`${LONG_SRC}    `)
    const focus = watch(() => controlName(document.activeElement))
    await viewKey('2')
    expect(newest.isConnected, 'precondition: showing the λ view keeps the TM view').toBe(true)
    expect(await settledFocus(), 'where the focus settles after the view key').toBe(STOP_HERE)
    expect(newest.ariaDisabled, '⏭ waits on after the view key').toBe('true')
    expect(newest.disabled, '⏭ is not disabled after the view key').toBe(false)
    await stopsOnEnter(newest, focus)
  }, 90_000)

  /**
   * **A WAITING `▶` IS THE BUTTON THE REBUILD'S `blur` WOULD DISABLE** (`step-controls.ts`'s `stop`), had the rebuild not
   * named it as the focus's holder while it ran (`focus-handoff.ts`'s `keepFocusOn`): disabled, it could not take the
   * focus back.
   */
  it('▶ waiting at the newest step through a view key keeps the focus and waits on, and takes its step when it comes', async () => {
    await page.viewport(1280, 896)
    await resetToFirstLoad()
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: `${LONG_SRC}      ` } })
    await firstFills(hearing.heard)
    held = []
    await pressToEnd(strip().closest('[data-leaf]') as HTMLElement)
    expect(await settledFocus(), 'precondition: ⏭ holds the focus while it runs').toBe(STOP_HERE)
    await userEvent.keyboard('{Enter}')
    button(FORWARD).focus()
    const first = at()
    expect(first.step, 'precondition: the head at the frontier').toBe(first.of)
    expect(tmStepText(), 'precondition: a run still recording').toMatch(/ …$/)
    await userEvent.keyboard('{Enter}')
    const forward = button(FORWARD)
    expect(forward.ariaDisabled, 'precondition: ▶ waits for the step its press owes').toBe('true')

    await viewKey('2')
    expect(button(FORWARD), 'precondition: showing the λ view keeps the TM view').toBe(forward)
    expect(await settledFocus(), 'where the focus settles after the view key').toBe(FORWARD)
    expect({ waiting: forward.ariaDisabled, disabled: forward.disabled }, '▶ after the view key').toEqual({
      waiting: 'true',
      disabled: false,
    })
    await until(() => (held?.length ?? 0) > 0, 'the frames the worker records ahead of the head')
    release('let through')
    await until(() => at().step > first.of, 'the page to take the frames and the step owed')
    expect(at().step, 'the one step the Enter owed').toBe(first.of + 1)
    expect(await settledFocus(), 'where the focus settles once its step has come').toBe(FORWARD)
  }, 90_000)

  /**
   * **A RUNNING `⏭` TAKEN OFF THE PAGE GOES ON WAITING**, whatever `blur` the rebuild sends: its run goes on, and its
   * next press, once its view is back, is the stop.
   */
  it('⏭ running when a view key hides its view waits on, and is a Tab stop whose Enter stops the run when it is back', async () => {
    const newest = await runningNewest(`${LONG_SRC}     `)
    await viewKey('3')
    expect(newest.isConnected, 'precondition: the key took the TM view off the page').toBe(false)
    await frames()
    expect({ waiting: newest.ariaDisabled, disabled: newest.disabled }, '⏭ off the page').toEqual({
      waiting: 'true',
      disabled: false,
    })
    await viewKey('3')
    expect(button(STOP_HERE), 'precondition: the key put the same TM view back').toBe(newest)
    button(FORWARD).focus()
    await userEvent.tab()
    expect(await settledFocus(), 'where Tab from ▶ goes').toBe(STOP_HERE)
    await stopsOnEnter(
      newest,
      watch(() => controlName(document.activeElement)),
    )
  }, 90_000)
})

describe('the hold on the session workers, once the cases above are done', () => {
  it('has given the page its own `Worker` back, its prototype untouched', () => {
    expect(globalThis.Worker, 'the constructor').toBe(PageWorker)
    expect(Worker.prototype.addEventListener, 'what adds a listener').toBe(EventTarget.prototype.addEventListener)
  })
})
