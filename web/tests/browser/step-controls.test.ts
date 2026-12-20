import { afterEach, describe, expect, it } from 'vitest'
import { cdp, userEvent } from 'vitest/browser'
import { canRecordFurther, controlState as legControls } from '../../src/controls'
import { keepFocusOn } from '../../src/focus-handoff'
import { History } from '../../src/history'
import type { RecordEnd } from '../../src/protocol'
import { createStepBar } from '../../src/step-bar'
import { stepControls } from '../../src/step-controls'
import type { Speed } from '../../src/workspace'
import { chromiumOnly } from './engine'
import { alphaOf, controlName, controlState, legView, pressable, settledFocus, tick } from './harness'

const STATE = controlState(true, 'step 3 of 12')

afterEach(() => {
  document.body.replaceChildren()
})

const build = () => {
  const log: string[] = []
  let speed: Speed = 8
  const s = stepControls({
    back: () => log.push('back'),
    forward: () => log.push('forward'),
    toNewest: () => log.push('toNewest'),
    play: () => log.push('play'),
    restart: () => log.push('restart'),
    extend: () => log.push('extend'),
    speed: () => speed,
    setSpeed: (v) => {
      speed = v
      log.push(`speed ${v}`)
    },
  })
  document.body.append(s.el)
  return { s, log }
}

const byName = (el: HTMLElement, name: string) => el.querySelector<HTMLElement>(`[aria-label="${name}"]`)

describe('the step controls', () => {
  it('names every button in words, and shows the step', () => {
    const { s } = build()
    s.update(STATE)
    for (const name of ['back to step 0', 'one step back', 'one step forward', 'to the end', 'play', 'playback speed'])
      expect(byName(s.el, name)).not.toBeNull()
    expect(s.el.querySelector('.step')?.textContent).toBe('step 3 of 12')
  })

  it('titles the step readout in place, clears when empty, and leaves a moved readout untitled', () => {
    const { s } = build()
    s.update(STATE)
    expect(s.step.title).toBe('step 3 of 12')
    s.update({ ...STATE, stepText: 'step 1,000 of 1,000 — stopped at the step cap' })
    expect(s.step.title).toBe('step 1,000 of 1,000 — stopped at the step cap')
    s.update({ ...STATE, stepText: '' })
    expect(s.step.title).toBe('')
    expect(s.step.hasAttribute('title')).toBe(false)

    // A TM view moves `step` out of `.controls` onto its status line, where it never ellipsises.
    s.update(STATE)
    expect(s.step.title, 'precondition: titled while in .controls').toBe('step 3 of 12')
    const elsewhere = document.createElement('div')
    elsewhere.append(s.step)
    document.body.append(elsewhere)
    s.update({ ...STATE, stepText: 'step 4 of 12' })
    expect(s.step.textContent).toBe('step 4 of 12')
    expect(s.step.hasAttribute('title')).toBe(false)

    // Detached before any update stays untitled too.
    const { s: detached } = build()
    detached.step.remove()
    detached.update(STATE)
    expect(detached.step.textContent).toBe('step 3 of 12')
    expect(detached.step.hasAttribute('title')).toBe(false)
  })

  /** Hidden-recording spec Q-b: its tooltip and its name, together. */
  it('names ⏭ stop here while its run goes on, and to the end otherwise', () => {
    const { s } = build()
    s.update(STATE)
    const b = s.el.querySelector<HTMLButtonElement>('button.to-newest')
    const named = () => ({ name: b?.getAttribute('aria-label'), title: b?.title })
    expect(named()).toEqual({ name: 'to the end', title: 'to the end' })
    s.update({ ...STATE, running: true })
    expect(named()).toEqual({ name: 'stop here', title: 'stop here' })
    s.update(STATE)
    expect(named()).toEqual({ name: 'to the end', title: 'to the end' })
  })

  it('shows ⏸ and is named pause while playing, and ⏵ and play when not', () => {
    const { s } = build()
    s.update({ ...STATE, playing: true })
    const play = s.el.querySelector<HTMLButtonElement>('button.play')
    expect(play?.getAttribute('aria-label')).toBe('pause')
    expect(play?.title).toBe('pause')
    expect(play?.querySelector('svg')?.dataset.icon).toBe('pause')
    s.update({ ...STATE, playing: false })
    expect(play?.getAttribute('aria-label')).toBe('play')
    expect(play?.querySelector('svg')?.dataset.icon).toBe('play')
  })

  it('offers the speed ladder, shows the one in force, and reports a change', () => {
    const { s, log } = build()
    s.update(STATE)
    const select = s.el.querySelector<HTMLSelectElement>('select.speed')
    expect([...(select?.options ?? [])].map((o) => o.textContent)).toEqual([
      '1/s',
      '2/s',
      '4/s',
      '8/s',
      '15/s',
      '30/s',
      '60/s',
      '250/s',
      '1,000/s',
      '5,000/s',
    ])
    expect(select?.value).toBe('8')
    if (select === null) throw new Error('no speed select')
    select.value = '5000'
    select.dispatchEvent(new Event('change'))
    expect(log).toEqual(['speed 5000'])
  })

  it('shows the continue button only while there is more to record, never disabled', () => {
    const { s } = build()
    s.update(STATE)
    expect(s.el.querySelector<HTMLButtonElement>('button.extend')?.hidden).toBe(true)
    s.update({ ...STATE, continueLabel: 'continue' })
    expect(s.el.querySelector<HTMLButtonElement>('button.extend')?.hidden).toBe(false)
    expect(s.el.querySelector('button.extend')?.textContent).toBe('continue')
  })

  /**
   * **THE CHAIN'S END, WHICH IS THE STATE A LEG THAT DID NOT COMPILE PRODUCES.** `controls.ts`'s
   * unavailable branch disables every transport button and offers no continue label at once, so the
   * neighbour chain has nothing in it; the speed select is what is left, and it is never disabled.
   */
  it('still hands the focus on when nothing in the strip is live', () => {
    const { s } = build()
    s.update({ ...STATE, continueLabel: 'continue' })
    s.el.querySelector<HTMLButtonElement>('button.extend')?.focus()
    s.update({
      canBack: false,
      canForward: false,
      canToNewest: false,
      canPlay: false,
      canRestart: false,
      waiting: false,
      running: false,
      rewinding: false,
      playing: false,
      recompiling: false,
      continueLabel: null,
      stepText: 'not compiled',
      stepTextWidest: 'not compiled',
      stepCount: null,
    })
    expect(document.activeElement).not.toBe(document.body)
    expect(document.activeElement).toBe(s.el.querySelector('select.speed'))
  })

  it('moves focus to a neighbour when the continue button it sits on goes away', () => {
    const { s } = build()
    s.update({ ...STATE, continueLabel: 'continue' })
    s.el.querySelector<HTMLButtonElement>('button.extend')?.focus()
    s.update({ ...STATE, continueLabel: null })
    expect(document.activeElement).toBe(s.el.querySelector('[aria-label="one step forward"]'))
  })
})

/**
 * A strip whose handlers move a `History` as `transport.ts`'s do and repaint at once, with `controls.ts`'s own rules
 * deciding what is live. Its `restart` is the seek alone, which `transport.ts`'s `↺` is while step 0 is kept. A frame
 * costs one byte and the budget holds `length` frames, so the history starts full and each frame `record` pushes evicts
 * the oldest while it is before the head, as `replies.ts` pushes a batch and sets `done`. `done` is how the recording
 * stopped, `null` while it records; `ended` offers no more. `tick` is one step of `player.ts`'s loop. `log` names each
 * handler a press reached; `asked` counts the presses that would ask the worker for more.
 */
const driven = (head: number, length: number, done: RecordEnd | null = 'ended') => {
  const hist = new History<number>(length - 1)
  for (let i = 0; i < length; i += 1) hist.push(i, 1)
  hist.seek(head)
  const leg = { hist, done, playing: false, running: false, asked: 0, log: [] as string[] }
  const draw = () =>
    s.update(
      legControls(
        legView({
          head: hist.head,
          length: hist.length,
          oldestStep: hist.oldestStep,
          currentStep: hist.currentStep,
          newestStep: hist.newestStep,
          evicted: hist.evicted,
          done: leg.done,
          playing: leg.playing,
          stepOwed: hist.stepOwed,
          running: leg.running,
        }),
      ),
    )
  const s = stepControls({
    back: () => {
      leg.log.push('back')
      hist.back()
      draw()
    },
    forward: () => {
      leg.log.push('forward')
      if (!hist.forward()) {
        const asks = canRecordFurther(leg.done, false)
        if (asks) leg.asked += 1
        if (leg.done === null || asks) {
          hist.follow(false)
          hist.awaitStep()
        }
      }
      draw()
    },
    toNewest: () => {
      leg.log.push('toNewest')
      if (leg.running) hist.follow(false)
      else if (leg.done === null) hist.follow(true)
      else hist.seek(hist.length - 1)
      leg.running = !leg.running && leg.done === null
      draw()
    },
    restart: () => {
      leg.log.push('restart')
      hist.seek(0)
      draw()
    },
    play: () => {
      leg.log.push('play')
      if (!leg.playing) hist.follow(false)
      leg.playing = !leg.playing
      draw()
    },
    extend: () => {
      leg.log.push('extend')
      leg.asked += 1
    },
    speed: () => 8,
    setSpeed: () => {},
  })
  document.body.append(s.el)
  draw()
  const tick = () => {
    if (!hist.forward() && leg.done !== null) leg.playing = false
    draw()
  }
  const record = (frames: number, now: RecordEnd | null) => {
    for (let i = 0; i < frames; i += 1) hist.push(hist.newestStep + 1, 1)
    leg.done = now
    if (now !== null) {
      leg.running = false
      hist.follow(false)
    }
    draw()
  }
  return { s, leg, draw, tick, record }
}

/** The `⏭` of a strip of its own, at the newest step of a run that ended, where it is disabled. */
const endedNewest = (): HTMLButtonElement => {
  const b = mustName(driven(11, 12, 'ended').s.el, NEWEST)
  if (!b.disabled) throw new Error('precondition: ⏭ at the newest step of a run that ended is disabled')
  return b
}

const mustName = (el: HTMLElement, name: string): HTMLButtonElement => {
  const b = el.querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`)
  if (b === null) throw new Error(`no button named ${name}`)
  return b
}

/**
 * What held the focus each time `b` went from enabled to disabled, by name, read inside the `disabled` setter, before the
 * button changes. **THIS IS THE CALL ORDER, WHATEVER THE BROWSER'S BLUR TIMING**: a hand-off made after the disable
 * still lands on the neighbour wherever the blur is deferred, so only this read can tell the two orders apart. A
 * disable made some other way (`setAttribute`) records nothing and fails the comparison rather than passing it.
 */
const focusAtDisable = (b: HTMLButtonElement): string[] => {
  const seen: string[] = []
  const { get, set } = Object.getOwnPropertyDescriptor(HTMLButtonElement.prototype, 'disabled') ?? {}
  if (get === undefined || set === undefined) throw new Error('no `disabled` accessor on HTMLButtonElement')
  Object.defineProperty(b, 'disabled', {
    configurable: true,
    get: () => get.call(b),
    set: (v: boolean) => {
      if (v && !get.call(b)) seen.push(controlName(document.activeElement))
      set.call(b, v)
    },
  })
  return seen
}

const BACK = 'one step back'
const FORWARD = 'one step forward'
const NEWEST = 'to the end'
const STOP_HERE = 'stop here'

/**
 * Each press that turns its own button off on a run stopped `done`, and where the focus belongs then (`step-controls.ts`'s
 * `buttons`). `⏭` hands to `▶` where the run can record further, so that the next Enter does: at the cap, where it
 * stops (hidden-recording spec Q6).
 */
const PRESSES = [
  { what: '◀ at step 1', press: BACK, head: 1, length: 12, done: 'ended', to: FORWARD },
  // ▶ AND ⏭ ARE OFF AT A TWO-STEP RUN'S LAST STEP, AND THIS PRESS TURNS THEM ON: the hand-off must read the new state.
  { what: '◀ at step 1 of two', press: BACK, head: 1, length: 2, done: 'ended', to: FORWARD },
  { what: '▶ at the last step but one', press: FORWARD, head: 10, length: 12, done: 'ended', to: BACK },
  { what: '⏭', press: NEWEST, head: 3, length: 12, done: 'ended', to: BACK },
  { what: '⏭ at a `capped` stop', press: NEWEST, head: 3, length: 12, done: 'capped', to: FORWARD },
] as const

const GESTURES = {
  click: async (b: HTMLButtonElement) => {
    expect(document.activeElement, 'precondition: the focus starts on <body>').toBe(document.body)
    let focused = false
    b.addEventListener('focus', () => (focused = true), { once: true })
    await userEvent.click(b)
    expect(focused, 'precondition: the click focused the button').toBe(true)
  },
  Enter: async (b: HTMLButtonElement) => {
    b.focus()
    expect(document.activeElement, 'precondition: the button holds the focus').toBe(b)
    await userEvent.keyboard('{Enter}')
  },
}

describe('a step button that turns itself off hands the focus on', () => {
  for (const { what, press, head, length, done, to } of PRESSES) {
    for (const [gesture, perform] of Object.entries(GESTURES)) {
      it(`${what}, by ${gesture}`, async () => {
        const { s } = driven(head, length, done)
        const button = mustName(s.el, press)
        await perform(button)
        expect(button.disabled, 'precondition: the press turned the button off').toBe(true)
        expect(await settledFocus()).toBe(to)
      })
    }

    it(`${what}, before the button is disabled`, async () => {
      const { s } = driven(head, length, done)
      const button = mustName(s.el, press)
      const seen = focusAtDisable(button)
      button.focus()
      expect(document.activeElement, 'precondition: the button holds the focus').toBe(button)
      button.click()
      expect(seen, 'the focus when the button was disabled').toEqual([to])
    })
  }
})

/**
 * **A STATE CHANGE, NOT THE BUTTON'S OWN PRESS, TURNS IT OFF UNDER THE FOCUS**: playback reaching the end (`▶`, `⏭`), a
 * recording's evictions dropping every frame before the head (`◀`), a new run (`⏵`), an unavailable leg (`↺`). A
 * real gesture puts the focus there; the change is the test's, as it is a timer's or a worker's in the app. `⏵` never
 * turns itself off: its press leaves the history's length alone, which is all its `can*` reads.
 */
describe('a step button a state change turns off hands the focus on', () => {
  for (const [what, name, shiftTabs] of [
    ['▶', FORWARD, 2],
    ['⏭', NEWEST, 1],
  ] as const) {
    it(`${what}, when playback reaches the end`, async () => {
      const { s, tick } = driven(9, 12)
      const button = mustName(s.el, name)
      const seen = focusAtDisable(button)
      await userEvent.click(mustName(s.el, 'play'))
      for (let i = 0; i < shiftTabs; i += 1) await userEvent.tab({ shift: true })
      expect(document.activeElement, `precondition: Shift+Tab from ⏵ reaches ${what}`).toBe(button)
      tick()
      expect(button.disabled, `precondition: ${what} is live a step before the end`).toBe(false)
      tick()
      expect(button.disabled, `precondition: playback reaching the end turned ${what} off`).toBe(true)
      expect.soft(seen, `the focus when ${what} was disabled`).toEqual([BACK])
      expect.soft(await settledFocus(), 'where the focus settles').toBe(BACK)
    })
  }

  it('◀, when a recording evicts the frames before the head', async () => {
    const { s, leg, record } = driven(2, 12, null)
    const back = mustName(s.el, BACK)
    const seen = focusAtDisable(back)
    await userEvent.click(back)
    expect(back.disabled, 'precondition: ◀ is live a step after the oldest').toBe(false)
    record(3, null)
    expect(leg.hist.oldestStep, 'precondition: the history evicted the one frame before the head').toBe(1)
    expect(back.disabled, 'precondition: the evictions turned ◀ off').toBe(true)
    expect.soft(seen, 'the focus when ◀ was disabled').toEqual([FORWARD])
    expect.soft(await settledFocus(), 'where the focus settles').toBe(FORWARD)
  })

  it('⏵, when a new run holds one step and only ↺ is left', async () => {
    const { s, leg, draw } = driven(0, 12)
    const play = s.el.querySelector<HTMLButtonElement>('button.play')
    if (play === null) throw new Error('no play button')
    const seen = focusAtDisable(play)
    play.focus()
    expect(document.activeElement, 'precondition: ⏵ holds the focus').toBe(play)
    leg.hist.clear()
    leg.hist.push(0, 1)
    draw()
    const restart = mustName(s.el, 'back to step 0')
    expect.soft(seen, 'the focus when ⏵ was disabled').toEqual([controlName(restart)])
    expect.soft(await settledFocus(), 'where the focus settles').toBe(controlName(restart))
  })

  it('↺, when the leg becomes unavailable and only the speed select is left', async () => {
    const { s } = driven(3, 12)
    const restart = mustName(s.el, 'back to step 0')
    const seen = focusAtDisable(restart)
    restart.focus()
    expect(document.activeElement, 'precondition: ↺ holds the focus').toBe(restart)
    s.update({
      canBack: false,
      canForward: false,
      canToNewest: false,
      canPlay: false,
      canRestart: false,
      waiting: false,
      running: false,
      rewinding: false,
      playing: false,
      recompiling: false,
      continueLabel: null,
      stepText: 'not compiled',
      stepTextWidest: 'not compiled',
      stepCount: null,
    })
    expect.soft(seen, 'the focus when ↺ was disabled').toEqual(['playback speed'])
    expect.soft(await settledFocus(), 'where the focus settles').toBe('playback speed')
  })
})

/**
 * **↺ ON A LEG WHOSE STEP 0 WAS DROPPED TURNS ITSELF OFF UNDER ITS OWN PRESS, AND WAITS**: its rewind empties the ring
 * and records the leg again, and `controlState` gives that leg every `can*` off and `rewinding` on. `↺` keeps the
 * focus, off by `aria-disabled`, until the first frames turn it on again. The gesture is a real one, and the state the
 * rewind gives is the test's, as it is the worker's in the app. Found by its text, whatever ↺ is named.
 */
describe('↺ that its own rewind turns off waits with the focus', () => {
  for (const [gesture, perform] of Object.entries(GESTURES)) {
    it(`↺ pressed by ${gesture}, when its rewind empties the ring, waits with the focus until the first frames come`, async () => {
      const { s } = driven(3, 12)
      const restart = [...s.el.querySelectorAll('button')].find((b) => b.textContent === '↺')
      if (restart === undefined) throw new Error('no ↺ button')
      const seen = focusAtDisable(restart)
      await perform(restart)
      expect(document.activeElement, 'precondition: ↺ holds the focus').toBe(restart)
      s.update({
        canBack: false,
        canForward: false,
        canToNewest: false,
        canPlay: false,
        canRestart: false,
        waiting: false,
        running: false,
        rewinding: true,
        playing: false,
        recompiling: false,
        continueLabel: null,
        stepText: 'step 0 …',
        stepTextWidest: 'step 0 …',
        stepCount: { shown: '0', widest: '0' },
      })
      expect.soft(await settledFocus(), 'where the focus settles while the rewind records').toBe(controlName(restart))
      expect.soft({ waiting: waiting(restart), disabledEver: seen }).toEqual({ waiting: true, disabledEver: [] })

      s.update(STATE)
      expect({ ariaDisabled: restart.getAttribute('aria-disabled'), disabled: restart.disabled }).toEqual({
        ariaDisabled: null,
        disabled: false,
      })
      expect(document.activeElement, 'the focus once the first frames come').toBe(restart)
    })
  }
})

/** Whether `b` is waiting on a recording: off by `aria-disabled` alone, so that it keeps the focus. */
const waiting = (b: HTMLButtonElement): boolean => b.getAttribute('aria-disabled') === 'true' && !b.disabled

/** A button off in the ordinary way: disabled, and not saying it waits. */
const off = (b: HTMLButtonElement): boolean => b.disabled && b.getAttribute('aria-disabled') === null

/**
 * **WHAT A FOCUSED BUTTON TURNED OFF WAITS ON**: `▶` on `waiting`, the head on the newest step of a run still
 * recording; `↺` on `rewinding`, its rewind's empty ring, which has no newest step. With the other alone it hands the
 * focus on, here to the speed select, every other button being off.
 */
describe('a focused step button turned off waits on its own state', () => {
  const OFF = { ...STATE, canBack: false, canForward: false, canToNewest: false, canPlay: false, canRestart: false }
  for (const [what, name, own, other] of [
    ['▶', FORWARD, 'waiting', 'rewinding'],
    ['↺', 'back to step 0', 'rewinding', 'waiting'],
  ] as const) {
    it(`${what} waits on \`${own}\`, keeping the focus, and hands it on with \`${other}\` alone`, async () => {
      const { s } = build()
      s.update(STATE)
      const b = mustName(s.el, name)
      b.focus()
      s.update({ ...OFF, [own]: true, [other]: false })
      expect.soft({ waiting: waiting(b), focus: await settledFocus() }, `on ${own}`).toEqual({
        waiting: true,
        focus: name,
      })
      s.update(STATE)
      expect.soft(document.activeElement, 'live again, it keeps the focus').toBe(b)
      // THE SECOND HALF STARTS FROM THE FOCUS ON THE BUTTON WHATEVER THE FIRST LEFT, so that it is judged on its own.
      b.focus()
      s.update({ ...OFF, [own]: false, [other]: true })
      expect({ off: off(b), focus: await settledFocus() }, `on ${other}`).toEqual({
        off: true,
        focus: 'playback speed',
      })
    })
  }
})

/**
 * **A `▶` OFF UNDER THE FOCUS WHILE THE NEXT STEP IS STILL TO COME WAITS FOR IT** (`step-controls.ts`'s `update`), for
 * the one step its press owes. Focused, off by `aria-disabled`, a press on it doing nothing; live again when the step
 * comes or the recording stops with it live, and disabled with its hand-off only once the run can record no further.
 */
describe('a ▶ off under the focus while the next step is still to come waits for it', () => {
  for (const [gesture, perform] of Object.entries(GESTURES)) {
    it(`▶ pressed by ${gesture} at the newest step of a run still recording waits with the focus, and takes the one step when it comes`, async () => {
      const { s, leg, record } = driven(11, 12, null)
      const forward = mustName(s.el, FORWARD)
      const seen = focusAtDisable(forward)
      expect(pressable(forward), 'precondition: ▶ at the newest step of a run still recording').toBe(true)
      await perform(forward)
      expect(await settledFocus(), 'where the focus settles while it waits').toBe(FORWARD)
      expect(waiting(forward), '▶ waits for the step its press owes').toBe(true)
      expect(leg.asked, 'a press on a run still recording asks for nothing').toBe(0)
      record(3, null)
      expect(leg.hist.currentStep, 'the one step owed, of the three that came').toBe(12)
      expect(pressable(forward), '▶ once its step has come').toBe(true)
      expect(await settledFocus(), 'where the focus settles once its step has come').toBe(FORWARD)
      expect(seen, 'the focus when ▶ was disabled').toEqual([])
    })

    it(`▶ pressed by ${gesture} at a \`capped\` frontier asks for more, waits with the focus for a step owed, and records further at the stop`, async () => {
      const { s, leg, record } = driven(11, 12, 'capped')
      const forward = mustName(s.el, FORWARD)
      await perform(forward)
      expect(leg.asked, 'precondition: the press asked for more').toBe(1)
      record(1, null)
      expect(leg.hist.currentStep, 'the step the press owed, taken when it came').toBe(12)
      expect(await settledFocus(), 'where the focus settles while it records').toBe(FORWARD)
      expect(pressable(forward), '▶ at the newest step while it records').toBe(true)
      await userEvent.keyboard('{Enter}')
      expect(waiting(forward), '▶ waits for the step its press owes').toBe(true)
      await userEvent.keyboard('[Space]')
      expect(leg.log, 'what Enter and Space on the waiting ▶ reached').toEqual(['forward', 'forward'])
      record(1, 'capped')
      expect(leg.hist.currentStep, 'the step owed, taken at the stop').toBe(13)
      expect(pressable(forward), '▶ is live at the stop').toBe(true)
      expect(await settledFocus(), 'where the focus settles at the stop').toBe(FORWARD)
      await userEvent.keyboard('{Enter}')
      expect(leg.asked, 'the Enter at the stop asks for more').toBe(2)
    })
  }

  it('▶ waiting when the recording runs the program to its end is disabled and hands the focus to ◀', async () => {
    const { s, leg, record } = driven(11, 12, null)
    const forward = mustName(s.el, FORWARD)
    const seen = focusAtDisable(forward)
    await GESTURES.Enter(forward)
    expect(waiting(forward), 'precondition: ▶ waits for the step its press owes').toBe(true)
    record(1, 'ended')
    expect(leg.hist.currentStep, 'precondition: the step owed, taken onto the last').toBe(12)
    expect(off(forward), '▶ is off once the run has ended').toBe(true)
    expect.soft(seen, 'the focus when ▶ was disabled').toEqual([BACK])
    expect.soft(await settledFocus(), 'where the focus settles').toBe(BACK)
  })

  for (const [gesture, perform] of Object.entries(GESTURES)) {
    it(`[continue] pressed by ${gesture} hands the focus to ▶, live while it records, so Enter at the next stop records further`, async () => {
      const { s, leg, record } = driven(11, 12, 'capped')
      // FOLLOWING, so that the recording carries the head on the newest step, where Enter records further.
      leg.hist.follow(true)
      const extend = s.el.querySelector<HTMLButtonElement>('button.extend')
      if (extend === null) throw new Error('no continue button')
      expect(extend.textContent, 'precondition: the continue button at a `capped` stop').toBe('continue')
      const forward = mustName(s.el, FORWARD)
      await perform(extend)
      expect(leg.log, 'precondition: the press asked for more').toEqual(['extend'])
      record(3, null)
      expect(await settledFocus(), 'where the focus settles while it records').toBe(FORWARD)
      expect(pressable(forward), '▶ at the newest step while it records').toBe(true)
      record(3, 'capped')
      expect(await settledFocus(), 'where the focus settles at the stop').toBe(FORWARD)
      await userEvent.keyboard('{Enter}')
      expect(leg.log, 'what the Enter at the stop reached').toEqual(['extend', 'forward'])
      expect(leg.asked, 'the Enter at the stop asks for more').toBe(2)
    })
  }

  // **ONLY THE BUTTON HOLDING THE FOCUS WAITS.** `[continue]` going away under a hidden ancestor as its recording starts
  // hands the focus to nothing, the strip holding no control that can take it; a `▶` off then and left waiting would be
  // a Tab stop whose press is dropped once the strip is shown again.
  for (const [how, hide] of [
    ['`hidden`', (el: HTMLElement, on: boolean) => el.toggleAttribute('hidden', on)],
    ['`display: none`', (el: HTMLElement, on: boolean) => (el.style.display = on ? 'none' : '')],
  ] as const) {
    it(`[continue] whose recording starts under a ${how} ancestor leaves ▶ disabled, so Tab passes it once shown`, async () => {
      const { s, leg, record } = driven(11, 12, 'capped')
      const host = document.createElement('div')
      document.body.append(host)
      host.append(s.el)
      const extend = s.el.querySelector<HTMLButtonElement>('button.extend')
      if (extend === null) throw new Error('no continue button')
      await GESTURES.Enter(extend)
      expect(leg.log, 'precondition: the press asked for more').toEqual(['extend'])
      hide(host, true)
      // ▶ OWING THE NEXT STEP AS THE RECORDING STARTS, so that it is off where a focused ▶ would wait.
      leg.hist.awaitStep()
      record(0, null)
      expect(await settledFocus(), 'precondition: the hidden strip holds no focus').toBe('BODY')
      hide(host, false)
      expect(off(mustName(s.el, FORWARD)), '▶, which the focus did not reach, once the strip is shown').toBe(true)
      mustName(s.el, BACK).focus()
      await userEvent.tab()
      expect(await settledFocus(), 'where Tab from ◀ goes, ⏭ live where the recording has not ended').toBe(NEWEST)
    })
  }

  it('▶ stays live with the focus when playback reaches the newest step of a run still recording', async () => {
    const { s, leg, tick } = driven(9, 12, null)
    const forward = mustName(s.el, FORWARD)
    await userEvent.click(mustName(s.el, 'play'))
    await userEvent.tab({ shift: true })
    await userEvent.tab({ shift: true })
    expect(document.activeElement, 'precondition: Shift+Tab from ⏵ reaches ▶').toBe(forward)
    tick()
    tick()
    expect(leg.hist.currentStep, 'precondition: playback on the newest step').toBe(11)
    expect(pressable(forward), '▶ on the newest step, where its press owes the next').toBe(true)
    expect(await settledFocus(), 'where the focus settles').toBe(FORWARD)
  })

  it('looks off as a disabled step button does, and keeps its focus ring whole', async () => {
    const { s } = driven(11, 12, null)
    const forward = mustName(s.el, FORWARD)
    await GESTURES.Enter(forward)
    expect(waiting(forward), 'precondition: ▶ waits').toBe(true)
    const disabled = Number(getComputedStyle(endedNewest()).opacity)
    expect(disabled, 'precondition: a disabled step button is drawn faint').toBeLessThan(1)
    const look = getComputedStyle(forward)
    expect(look.opacity, 'the waiting ▶ is not faded, which would fade its ring too').toBe('1')
    expect(alphaOf(look.color), 'its glyph is as faint as a disabled one').toBeCloseTo(disabled, 2)
    expect(alphaOf(look.borderTopColor), 'its border is as faint as a disabled one').toBeCloseTo(disabled, 2)
    expect(look.outlineStyle, 'its focus ring').toBe('solid')
    expect(alphaOf(look.outlineColor), 'its focus ring is opaque').toBe(1)
    expect(look.cursor).toBe('default')
  })

  // **FORCED COLOURS REPLACE THE FAINT COLOURS ABOVE WITH THE LIVE BUTTON'S**, so the waiting button needs a system
  // colour of its own: the one the browser draws a disabled button in.
  it('looks off in forced colours as a disabled step button does, and keeps its focus ring', async (ctx) => {
    chromiumOnly(ctx, 'forced colours are CDP’s Emulation.setEmulatedMedia, which only Chromium has')
    const { s } = driven(11, 12, null)
    const forward = mustName(s.el, FORWARD)
    await GESTURES.Enter(forward)
    expect(waiting(forward), 'precondition: ▶ waits').toBe(true)
    await cdp().send('Emulation.setEmulatedMedia', { features: [{ name: 'forced-colors', value: 'active' }] })
    try {
      expect(matchMedia('(forced-colors: active)').matches, 'precondition: forced colours').toBe(true)
      const disabled = getComputedStyle(endedNewest())
      const live = getComputedStyle(mustName(s.el, BACK)).color
      expect(disabled.color, 'precondition: a disabled step button is drawn in a colour a live one is not').not.toBe(
        live,
      )
      const look = getComputedStyle(forward)
      expect(look.color, 'the waiting ▶ glyph').toBe(disabled.color)
      expect(look.borderTopColor, 'its border').toBe(disabled.borderTopColor)
      expect(look.outlineStyle, 'its focus ring').toBe('solid')
    } finally {
      await cdp().send('Emulation.setEmulatedMedia', { features: [] })
    }
  })

  it('is no button a press acts on to the test helpers, which ask `pressable`', async () => {
    const { s, leg } = driven(11, 12, null)
    const forward = mustName(s.el, FORWARD)
    await GESTURES.Enter(forward)
    expect(waiting(forward), 'precondition: ▶ waits').toBe(true)
    await userEvent.keyboard('{Enter}')
    expect(leg.log, 'precondition: the Enter on the waiting ▶ was dropped').toEqual(['forward'])
    expect(pressable(forward), 'the waiting ▶').toBe(false)
    expect(pressable(endedNewest()), 'the disabled ⏭').toBe(false)
    expect(pressable(mustName(s.el, BACK)), 'the live ◀').toBe(true)
  })
})

/**
 * **`⏭` RUNS A RECORDING NOT ENDED AND WAITS WHILE IT RUNS, FOCUSED OR NOT** (hidden-recording spec §4.4, Q5, Q-b):
 * named `stop here`, off by `aria-disabled` and still taking its presses, whose next one stops the run, and a Tab stop
 * however the focus leaves it or the strip is rebuilt. At the run's end it is off and hands the focus on by its list.
 */
describe("⏭'s run", () => {
  for (const [gesture, perform] of Object.entries(GESTURES)) {
    it(`⏭ pressed by ${gesture} where the recording has not ended runs, waits named stop here with the focus, and the next press stops it`, async () => {
      const { s, leg, record } = driven(3, 12, null)
      const newest = mustName(s.el, NEWEST)
      const seen = focusAtDisable(newest)
      await perform(newest)
      expect(await settledFocus(), 'where the focus settles while it runs').toBe(STOP_HERE)
      expect(waiting(newest), '⏭ waits while it runs').toBe(true)
      record(3, null)
      expect(leg.hist.currentStep, 'the run carries the head on').toBe(14)
      await userEvent.keyboard('{Enter}')
      expect(leg.log, 'what the two presses reached').toEqual(['toNewest', 'toNewest'])
      expect({ live: pressable(newest), name: controlName(newest) }, '⏭ once stopped').toEqual({
        live: true,
        name: NEWEST,
      })
      record(3, null)
      expect(leg.hist.currentStep, 'the head where the stop found it').toBe(14)
      expect(await settledFocus(), 'where the focus settles once stopped').toBe(NEWEST)
      expect(seen, 'the focus when ⏭ was disabled').toEqual([])
    })
  }

  it('⏭ whose run ends is disabled and hands the focus to ◀', async () => {
    const { s, record } = driven(3, 12, null)
    const newest = mustName(s.el, NEWEST)
    const seen = focusAtDisable(newest)
    await GESTURES.Enter(newest)
    expect(waiting(newest), 'precondition: ⏭ waits while it runs').toBe(true)
    record(2, 'ended')
    expect(off(newest), '⏭ is off once the run has ended').toBe(true)
    expect.soft(seen, 'the focus when ⏭ was disabled').toEqual([BACK])
    expect.soft(await settledFocus(), 'where the focus settles').toBe(BACK)
  })

  it('a running ⏭ the focus leaves goes on waiting, a Tab stop that a click stops', async () => {
    const { s, leg, record } = driven(3, 12, null)
    const newest = mustName(s.el, NEWEST)
    await GESTURES.Enter(newest)
    record(2, null)
    await userEvent.tab({ shift: true })
    expect(await settledFocus(), 'precondition: Shift+Tab from ⏭ reaches ▶').toBe(FORWARD)
    record(2, null)
    expect(waiting(newest), '⏭ once the focus has left it, and a frame later').toBe(true)
    await userEvent.tab()
    expect(await settledFocus(), 'where Tab from ▶ goes').toBe(STOP_HERE)
    await userEvent.tab({ shift: true })
    // FORCED: the driver clicks no `aria-disabled` element of its own accord, where a pointer does.
    await userEvent.click(newest, { force: true })
    expect({ log: leg.log, running: leg.running }, 'what the click on the unfocused ⏭ reached').toEqual({
      log: ['toNewest', 'toNewest'],
      running: false,
    })
  })

  it('a running ⏭ taken off the page with the focus goes on waiting, and is a Tab stop when it is back', async () => {
    const { s, record } = driven(3, 12, null)
    const newest = mustName(s.el, NEWEST)
    await GESTURES.Enter(newest)
    record(2, null)
    s.el.remove()
    await tick()
    document.body.append(s.el)
    record(1, null)
    expect(waiting(newest), '⏭ once it is back on the page').toBe(true)
    mustName(s.el, FORWARD).focus()
    await userEvent.tab()
    expect(await settledFocus(), 'where Tab from ▶ goes').toBe(STOP_HERE)
  })

  // **A REBUILD THAT GIVES THE FOCUS BACK** (`focus-handoff.ts`'s `keepFocusOn`, as `pane-host.ts`'s `keepingFocus` runs
  // one) takes the strip off the page, puts it back, runs `draw`, and then focuses the button it took the focus from.
  const rebuilt = (b: HTMLButtonElement, el: HTMLElement, draw: () => void): void => {
    keepFocusOn(b, () => {
      el.remove()
      document.body.append(el)
      draw()
    })
    b.focus()
  }

  for (const [how, draws] of [
    ['that draws the strip', true],
    ['that does not draw the strip', false],
  ] as const) {
    it(`a running ⏭ a rebuild ${how} gives the focus back to waits on, and its next press stops the run`, async () => {
      const { s, leg, record } = driven(3, 12, null)
      const newest = mustName(s.el, NEWEST)
      await GESTURES.Enter(newest)
      record(2, null)
      rebuilt(newest, s.el, () => {
        if (draws) record(1, null)
      })
      expect(await settledFocus(), 'where the focus settles after the rebuild').toBe(STOP_HERE)
      expect(waiting(newest), '⏭ after the rebuild').toBe(true)
      await userEvent.keyboard('{Enter}')
      expect({ log: leg.log, running: leg.running }).toEqual({ log: ['toNewest', 'toNewest'], running: false })
    })
  }

  it('a running ⏭ whose run ends in a rebuild that gives the focus back hands the focus to ◀', async () => {
    const { s, record } = driven(3, 12, null)
    const newest = mustName(s.el, NEWEST)
    await GESTURES.Enter(newest)
    record(2, null)
    rebuilt(newest, s.el, () => record(2, 'ended'))
    expect(off(newest), '⏭ once the run has ended').toBe(true)
    expect(await settledFocus(), 'where the focus settles').toBe(BACK)
  })
})

/**
 * **THE STEP BAR IS ONE STRIP OVER WHICHEVER LEG IT TARGETS** (`step-bar.ts`), so the strip's wait must come from the
 * state it is handed now: a `⏭` running on one leg is not still running once the bar shows another.
 */
describe('a running ⏭ on the step bar', () => {
  it('reads to the end and is live when the bar moves to a leg not running, where Enter runs that leg', async () => {
    const view = (head: number, length: number, done: RecordEnd | null, running = false) =>
      legView({ head, length, currentStep: head, newestStep: length - 1, done, running })
    const legs = { 'tm-0': view(3, 12, null), 'lambda-0': view(20, 21, null) }
    let on: keyof typeof legs = 'tm-0'
    const log: string[] = []
    const bar = createStepBar({
      target: () => ({ id: on, title: on, controls: legControls(legs[on]) }),
      events: (id) => ({
        back: () => log.push(`back ${id}`),
        forward: () => log.push(`forward ${id}`),
        toNewest: () => {
          log.push(`toNewest ${id}`)
          legs['tm-0'] = view(11, 12, null, true)
          bar.update()
        },
        play: () => log.push(`play ${id}`),
        restart: () => log.push(`restart ${id}`),
        extend: () => log.push(`extend ${id}`),
      }),
      speed: () => 8,
      setSpeed: () => {},
    })
    document.body.append(bar.el)
    bar.update()
    const newest = mustName(bar.el, NEWEST)
    await GESTURES.Enter(newest)
    expect(await settledFocus(), 'precondition: ⏭ keeps the focus while tm-0 runs').toBe(STOP_HERE)
    expect(waiting(newest), 'precondition: ⏭ waits on tm-0').toBe(true)
    on = 'lambda-0'
    bar.update()
    expect(await settledFocus(), 'where the focus settles on lambda-0').toBe(NEWEST)
    expect(pressable(newest), '⏭ on lambda-0').toBe(true)
    await userEvent.keyboard('{Enter}')
    expect(log, 'what the two Enters reached').toEqual(['toNewest tm-0', 'toNewest lambda-0'])
  })
})
