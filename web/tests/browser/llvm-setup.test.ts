import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, beforeEach, describe, expect, it, onTestFinished } from 'vitest'
import { userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import type { LayoutNode } from '../../src/layout'
import type { RunReply } from '../../src/protocol'
import type { Workspace } from '../../src/workspace'
import {
  compile,
  controlName,
  frames,
  host,
  leafOf,
  menuOf,
  moreOf,
  mountAt,
  mounted,
  noticeText,
  pick,
  pickBinding,
  pressable,
  splitSame,
  stepOfLine,
  stepTextOf,
  storedLayout,
  toggle,
  until,
  watch,
} from './harness'
import { storeWorkspace } from './llvm-fixture'
import { type LlvmRun, recordLlvm } from './llvm-run'
import { fragmentMade } from './own-flags-fixture'

/**
 * **A FUNCTION'S SETUP IS ONE STEP IN A VIEW WHOSE *STEP THROUGH SETUP* IS OFF** (LLVM stepper design, *Grouping belongs
 * to the view, not the run*), on two views of one run of fact, `OVER` with the setting off and `THROUGH` with it on as
 * stored: each view's buttons go by its own setting, whichever moved the run last.
 */

const OVER = 'llvm-0'
const THROUGH = 'llvm-1'
const example = (id: string): string => EXAMPLES.find((e) => e.id === id)?.text ?? ''
const FACT = example('fact')
const MAP_FOLD = example('map-fold')
const TREE: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.3, 0.35, 0.35],
  children: [leafOf('source', 'source'), leafOf(OVER, 'llvm'), leafOf(THROUGH, 'llvm')],
}
const CASE_MS = 60_000

/** How many of the run's first frames the page is given while `held` keeps the rest: too few to end main's setup. */
const CUT = 4
/** The run's frames kept from the page, while a case cuts it short: what hands each on. */
let held: (() => void)[] | null = null
const handed = new WeakSet<Event>()
const PageWorker = globalThis.Worker

/** Cut the llvm run's recording short inside main's setup, where a case asks for it, whatever its chunks are. */
const hold = (worker: Worker, e: MessageEvent): void => {
  const reply = e.data as RunReply
  if (held === null || handed.has(e) || reply.kind !== 'frames' || reply.leg !== 'llvm') return
  e.stopImmediatePropagation()
  const hand = (data: RunReply): void => {
    const copy = new MessageEvent('message', { data })
    handed.add(copy)
    worker.dispatchEvent(copy)
  }
  const [first, rest] = [reply.frames.slice(0, CUT), reply.frames.slice(CUT)]
  if (held.length > 0) held.push(() => hand(reply))
  else {
    held.push(() => hand({ ...reply, frames: rest }))
    const { endFrame, ...cut } = reply
    hand({ ...cut, frames: first, done: null })
  }
}
/** Hand on every frame held, in order, and hold no more. */
const release = (): void => {
  const all = held ?? []
  held = null
  for (const send of all) send()
}

let view: EditorView
let run: LlvmRun
/** The steps a view that goes over setups rests on. */
let stops: number[]
/** Main's setup, by the step at its first instruction and the step at its end. */
const START = 0
let end: number

const at = (leaf: string): number => stepOfLine(stepTextOf(leaf))
const button = (leaf: string, selector: string) =>
  host(leaf)?.querySelector<HTMLButtonElement>(`.controls ${selector}`) as HTMLButtonElement
const named = (leaf: string, name: string) => button(leaf, `button[aria-label="${name}"]`)
const forward = (leaf: string) => named(leaf, 'one step forward')
const back = (leaf: string) => named(leaf, 'one step back')
const item = (leaf: string) =>
  menuOf(moreOf(host(leaf) as HTMLElement)).querySelector('button.llvm-step-setup') as HTMLButtonElement
/** Whether `leaf`'s menu says it steps through setups, as it is said with the menu open. */
const steps = (leaf: string): boolean => {
  const menu = menuOf(moreOf(host(leaf) as HTMLElement))
  moreOf(host(leaf) as HTMLElement).click()
  const said = item(leaf).getAttribute('aria-checked') === 'true'
  menu.hidePopover()
  return said
}
/** Press `leaf`'s menu item, as a user does, and close its menu. */
const change = async (leaf: string): Promise<void> => {
  await pick(host(leaf) as HTMLElement, 'llvm-step-setup')
  menuOf(moreOf(host(leaf) as HTMLElement)).hidePopover()
}
const cells = (leaf: string, selector: string): string[] =>
  [...(host(leaf) as HTMLElement).querySelectorAll(`${selector} .clif-cell`)].map((c) => c.textContent?.trim() ?? '')
/** The row `leaf` marks as running next, and the name marked in it. */
const next = (leaf: string) => ({
  rows: cells(leaf, '.clif-row.is-next'),
  name: [...(host(leaf) as HTMLElement).querySelectorAll('.is-next .row-name')].map((n) => n.textContent),
})
/** The names of the slots `leaf` shows, without the mark of one not written. */
const slots = (leaf: string): string[] =>
  [...(host(leaf) as HTMLElement).querySelectorAll('.rxm-register-list dt')].map((dt) =>
    (dt.textContent ?? '').replace('· ', ''),
  )
/** Watch the steps `leaf` shows from now on, until the function answered is called, which answers them. */
const stepsOf = (leaf: string): (() => number[]) => {
  const shown = watch(() => String(at(leaf)))
  return () => shown().map(Number)
}
const speed = (value: string) => userEvent.selectOptions(button(OVER, 'select.speed'), value)
/** Press `press` until it is off, and answer every step `leaf` rested on, the one it starts from first. */
const walk = (leaf: string, press: () => HTMLButtonElement): number[] => {
  const rested = [at(leaf)]
  for (; pressable(press()); rested.push(at(leaf))) {
    if (rested.length > run.frames.length) throw new Error('a button that never goes off')
    press().click()
  }
  return rested
}
/** Turn `THROUGH`'s setting off until the case ends. */
const turnOff = async (): Promise<void> => {
  onTestFinished(() => change(THROUGH))
  await change(THROUGH)
}
/** Compile fact again, its recording cut short inside main's setup. */
const cutShort = async (): Promise<void> => {
  held = []
  await compile(view, FACT)
  await until(() => (held?.length ?? 0) > 0, 'the run’s first frames, and the rest held')
  // NO LENGTH IN THE LINE UNTIL THE RECORDING ENDS, so it is the new run's. And the view that goes over setups has its
  // next step to come, where the other's is recorded.
  await until(
    () => stepTextOf(OVER) === 'step 0 …' && stepTextOf(THROUGH) === 'step 0',
    'both views at the new run’s first step',
  )
}

/** Hand on the frames held, and wait until the run is recorded with its views at `step`. */
const recorded = async (step: number): Promise<void> => {
  release()
  await until(
    () => stepTextOf(OVER) === `step ${step} of ${run.frames.length - 1}`,
    `the rest recorded, at step ${step}`,
  )
}
/**
 * Play `THROUGH` into main's setup, on a recording cut short there, and answer the steps it shows from its start: **THE
 * PLAY WAITS AT THE LAST FRAME GIVEN**, so a case has as long as it needs before the play's next step.
 */
const playInside = async (): Promise<() => number[]> => {
  onTestFinished(release)
  await cutShort()
  await speed('8')
  const shown = stepsOf(THROUGH)
  button(THROUGH, 'button.play').click()
  await until(() => at(THROUGH) === CUT - 1, 'the play to wait inside the setup')
  return shown
}

const display = (leaf: string) => storedLayout<Pick<Workspace, 'llvmDisplay'>>().llvmDisplay?.[leaf]

beforeAll(async () => {
  globalThis.Worker = new Proxy(PageWorker, {
    construct(target, args: ConstructorParameters<typeof Worker>, newTarget) {
      const worker: Worker = Reflect.construct(target, args, newTarget)
      if (String(args[0]).includes('session-worker'))
        worker.addEventListener('message', (e) => hold(worker, e as MessageEvent))
      return worker
    },
  })
  storeWorkspace(TREE, { llvmDisplay: { [THROUGH]: { stepSetup: true } } })
  await mountAt(1600, 896)
  view = await (await import('../../src/main')).ready
  await compile(view, FACT)
  run = await recordLlvm(FACT)
  const last = run.frames.length - 1
  await until(
    () => [OVER, THROUGH].every((l) => stepTextOf(l) === `step 0 of ${last}`),
    'both views to show fact’s run',
  )
  stops = run.frames.filter((f) => !f.in_setup).map((f) => f.step)
  end = stops[1] ?? 0
  expect(mounted(), 'precondition: the stored workspace').toEqual(['source', OVER, THROUGH])
  expect(end, 'precondition: a setup longer than the cut').toBeGreaterThan(CUT)
}, 30_000)

afterAll(() => {
  globalThis.Worker = PageWorker
})

beforeEach(async () => {
  await userEvent.click(named(OVER, 'back to step 0'))
  expect([at(OVER), at(THROUGH)], 'precondition: at main’s setup').toEqual([START, START])
  expect([steps(OVER), steps(THROUGH)], 'precondition: one setting each').toEqual([false, true])
})

describe('▶ and ◀', () => {
  it('rest at no step inside a setup with the setting off, whatever way the run is walked', () => {
    expect(stops.length, 'precondition: setups to go over').toBeLessThan(run.frames.length - 2 * end)
    expect(walk(OVER, () => forward(OVER))).toEqual(stops)
    expect(walk(OVER, () => back(OVER))).toEqual(stops.toReversed())
  })

  it('rest at every step with it on', () => {
    const all = run.frames.map((f) => f.step)
    expect(walk(THROUGH, () => forward(THROUGH))).toEqual(all)
    expect(walk(THROUGH, () => back(THROUGH))).toEqual(all.toReversed())
  })

  it('go by the view they are pressed in, from wherever the other put the run', () => {
    for (let i = 0; i < 3; i += 1) forward(THROUGH).click()
    expect([at(OVER), at(THROUGH)], 'inside the setup, in both').toEqual([3, 3])
    forward(OVER).click()
    expect([at(OVER), at(THROUGH)], 'on to its end').toEqual([end, end])
    back(THROUGH).click()
    expect(at(OVER), 'back by one').toBe(end - 1)
    back(OVER).click()
    expect(at(THROUGH), 'back to its start').toBe(START)
  })
})

describe('a setup', () => {
  it('is marked whole in the view that goes over it, at its start and inside it, and by its line in the other', () => {
    const text = (step: number) => run.program.listing.lines[run.frames[step]?.next ?? -1]?.text.trim()
    const whole = { rows: ['prologue:'], name: ['prologue'] }
    for (const step of [START, 1, 2, 3, end - 1]) {
      while (at(THROUGH) < step) forward(THROUGH).click()
      expect(next(OVER), `step ${step}`).toEqual(whole)
      expect(next(THROUGH).rows, `step ${step}`).toEqual([text(step)])
      const made = run.frames[step]?.slots.map((s) => s.name)
      expect([slots(OVER), slots(THROUGH)], `step ${step}: the slots made so far`).toEqual([made, made])
    }
    forward(THROUGH).click()
    expect(next(OVER), 'past it').toEqual(next(THROUGH))
    expect(next(OVER).rows).toEqual([text(end)])
    const changed = host(OVER)?.querySelectorAll('.rxm-register.is-changed').length
    expect(changed, 'no slot called changed by the setup as a whole').toBe(0)
  })
})

describe('⏵', () => {
  it(
    'goes by the setting of the view it was pressed in, a setup one step',
    async () => {
      await speed('8')
      for (const [leaf, want] of [
        [OVER, stops],
        [THROUGH, run.frames.map((f) => f.step)],
      ] as const) {
        const shown = stepsOf(OVER)
        button(leaf, 'button.play').click()
        await until(() => at(OVER) >= (want[4] ?? 0), 'the play to take four steps')
        button(leaf, 'button.play').click()
        const seen = shown()
        expect(seen, leaf).toEqual(want.slice(0, seen.length))
        await userEvent.click(named(OVER, 'back to step 0'))
      }
    },
    CASE_MS,
  )

  it(
    'goes by a setting changed while it plays from its next step on',
    async () => {
      const shown = await playInside()
      await turnOff()
      expect(at(THROUGH), 'precondition: changed inside the setup').toBe(CUT - 1)
      release()
      await until(() => at(THROUGH) !== CUT - 1, 'the play’s next step')
      button(THROUGH, 'button.play').click()
      expect(shown().slice(0, CUT + 1)).toEqual([...Array.from({ length: CUT }, (_, i) => i), end])
    },
    CASE_MS,
  )

  it.each([
    ['its setting turned off while the play was inside', THROUGH],
    ['the play started by a view that steps through setups', OVER],
  ])(
    'stopped inside a setup by a view that goes over it, %s, goes on to its end',
    async (_, leaf) => {
      await playInside()
      if (leaf === THROUGH) await turnOff()
      expect(controlName(button(leaf, 'button.play')), 'precondition: still playing').toBe('pause')
      button(leaf, 'button.play').click()
      expect(controlName(button(leaf, 'button.play')), 'stopped').toBe('play')
      await recorded(end)
      expect(at(THROUGH)).toBe(end)
    },
    CASE_MS,
  )

  it(
    'left inside a setup by hiding the run’s last view, plays nothing once the view is shown at the start again',
    async () => {
      await playInside()
      await userEvent.click(toggle('llvm'))
      await until(() => !mounted().includes(OVER), 'the llvm views off the page')
      release()
      await userEvent.click(toggle('llvm'))
      await recorded(START)
      expect([OVER, THROUGH].map((leaf) => controlName(button(leaf, 'button.play')))).toEqual(['play', 'play'])
    },
    CASE_MS,
  )
})

describe('a link made inside a setup', () => {
  it.each([
    ['main’s', 'each its own way', true],
    ['main’s', 'over setups alone', false],
    ['a later', 'each its own way', true],
    ['a later', 'over setups alone', false],
  ])(
    'opens at its very step: %s, its views going %s',
    async (which, _, through) => {
      const inside = which === 'main’s' ? CUT - 1 : (run.frames.findLast((f) => f.in_setup)?.step ?? 0)
      expect(stops, 'precondition: inside').not.toContain(inside)
      while (at(THROUGH) < inside) forward(THROUGH).click()
      if (!through) await turnOff()
      const fragment = await fragmentMade()
      await userEvent.click(named(OVER, 'back to step 0'))
      expect(at(OVER), 'precondition: elsewhere').toBe(START)
      location.hash = fragment
      await until(() => location.hash === '' && noticeText() === 'opened a shared link', 'the open')
      await until(() => stepTextOf(OVER) === `step ${inside} of ${run.frames.length - 1}`, 'the link’s step')
      expect([at(THROUGH), steps(OVER), steps(THROUGH)]).toEqual([inside, false, through])
      forward(OVER).click()
      expect(at(OVER), 'and ▶ goes on to the setup’s end').toBe(stops.find((step) => step > inside))
    },
    CASE_MS,
  )
})

describe('a recompile', () => {
  it(
    'keeps each view’s setting, and its marks until the new run’s first frames, then marks those by it',
    async () => {
      const after = await recordLlvm(MAP_FOLD)
      const lineOf = ({ program, frames }: LlvmRun, step: number) =>
        program.listing.lines[frames[step]?.next ?? -1]?.text.trim()
      for (let i = 0; i < 3; i += 1) forward(THROUGH).click()
      const shown = watch(() => JSON.stringify([at(THROUGH), next(OVER).rows, next(THROUGH).rows]))
      try {
        await compile(view, MAP_FOLD)
        await until(() => /^step 0 of [\d,]+$/.test(stepTextOf(THROUGH)), 'the new run, recorded')
        await frames()
        expect(shown().map((s) => JSON.parse(s))).toEqual([
          [3, ['prologue:'], [lineOf(run, 3)]],
          [0, ['prologue:'], [lineOf(after, 0)]],
        ])
        expect([steps(OVER), steps(THROUGH)]).toEqual([false, true])
        forward(THROUGH).click()
        expect(at(THROUGH), 'an instruction').toBe(1)
        forward(OVER).click()
        expect(at(OVER), 'the rest of the setup').toBe(after.frames.filter((f) => !f.in_setup)[1]?.step)
      } finally {
        await compile(view, FACT)
        await until(() => stepTextOf(OVER) === `step 0 of ${run.frames.length - 1}`, 'fact’s run again')
      }
    },
    CASE_MS,
  )
})

describe('a change of the setting', () => {
  it('keeps the step, inside a setup too, and is stored for that view alone', async () => {
    for (let i = 0; i < 3; i += 1) forward(THROUGH).click()
    const line = next(THROUGH)
    await change(THROUGH)
    expect([at(OVER), at(THROUGH)], 'where it was').toEqual([3, 3])
    expect(next(THROUGH), 'marked as one step').toEqual({ rows: ['prologue:'], name: ['prologue'] })
    expect([display(OVER), display(THROUGH)]).toEqual([undefined, { stepSetup: false }])
    forward(THROUGH).click()
    expect(at(THROUGH), 'and gone over from the next press').toBe(end)
    back(THROUGH).click()
    await change(THROUGH)
    expect(at(THROUGH)).toBe(START)
    expect(display(THROUGH)).toEqual({ stepSetup: true })
    for (let i = 0; i < 3; i += 1) forward(THROUGH).click()
    expect([at(THROUGH), next(THROUGH)]).toEqual([3, line])
  })

  it(
    'stays with its view as it is moved, hidden and shown, and shown as another kind and back',
    async () => {
      const both = () => [steps(OVER), steps(THROUGH)]
      const goesOver = () => {
        forward(OVER).click()
        const over = at(OVER)
        back(OVER).click()
        forward(THROUGH).click()
        const through = at(THROUGH)
        back(THROUGH).click()
        return [over, through]
      }
      host(THROUGH)?.querySelector<HTMLButtonElement>('button.view-move[data-direction="left"]')?.click()
      expect(mounted(), 'moved').toEqual(['source', THROUGH, OVER])
      expect([both(), goesOver()]).toEqual([
        [false, true],
        [end, 1],
      ])
      host(THROUGH)?.querySelector<HTMLButtonElement>('button.view-move[data-direction="right"]')?.click()

      await userEvent.click(toggle('llvm'))
      await until(() => !mounted().includes(OVER), 'the llvm views off the page')
      await userEvent.click(toggle('llvm'))
      await until(() => at(OVER) === START && pressable(forward(OVER)), 'the llvm views back, their run recorded anew')
      expect(mounted(), 'shown again').toEqual(['source', OVER, THROUGH])
      expect([both(), goesOver()]).toEqual([
        [false, true],
        [end, 1],
      ])

      pickBinding(THROUGH, 'rxm')
      await until(() => host(THROUGH)?.dataset.kind === 'rxm', 'another kind there')
      pickBinding(THROUGH, 'llvm')
      await until(() => at(THROUGH) === START && pressable(forward(THROUGH)), 'and an llvm view again')
      expect([both(), goesOver()]).toEqual([
        [false, true],
        [end, 1],
      ])
    },
    CASE_MS,
  )

  it('is no other view’s: one split off a view that steps through setups goes over them', async () => {
    splitSame(THROUGH, 'column')
    const made = mounted().find((leaf) => !['source', OVER, THROUGH].includes(leaf)) ?? ''
    await until(() => at(made) === START, 'the new view to show the run')
    expect([steps(THROUGH), steps(made)]).toEqual([true, false])
    forward(made).click()
    expect(at(made)).toBe(end)
    host(made)?.querySelector<HTMLButtonElement>('button.view-close')?.click()
    await until(() => !mounted().includes(made), 'the new view closed')
  })
})

/** The newest frame recorded is inside main's setup, and the end of it comes only after the press. */
describe('at the newest recorded frame, inside a setup', () => {
  it(
    'a step line says at once, as the setting changes, whether the view’s next step is recorded',
    async () => {
      await cutShort()
      // WITH THE MENU STILL OPEN: closing it moves the focus, which draws every view.
      await pick(host(OVER) as HTMLElement, 'llvm-step-setup')
      expect(stepTextOf(OVER), 'on: the next instruction is').toBe('step 0')
      await userEvent.click(item(OVER))
      expect(stepTextOf(OVER), 'off: the setup’s end is not').toBe('step 0 …')
      menuOf(moreOf(host(OVER) as HTMLElement)).hidePopover()
      await recorded(START)
    },
    CASE_MS,
  )

  it(
    '▶ waits at the setup’s start and goes to its end',
    async () => {
      await cutShort()
      forward(OVER).click()
      await frames()
      expect(at(OVER), 'not inside').toBe(START)
      expect(pressable(forward(OVER)), 'and owed one step').toBe(false)
      await recorded(end)
    },
    CASE_MS,
  )

  it(
    '⏵ waits there too and goes on from its end',
    async () => {
      await cutShort()
      await speed('8')
      const shown = stepsOf(OVER)
      button(OVER, 'button.play').click()
      await new Promise((r) => setTimeout(r, 400))
      expect(at(OVER), 'not inside').toBe(START)
      release()
      await until(() => at(OVER) !== START, 'the play to go on')
      button(OVER, 'button.play').click()
      expect(shown().slice(0, 2)).toEqual([START, end])
    },
    CASE_MS,
  )

  it(
    '⏭, then “stop here”, goes on to the setup’s end',
    async () => {
      await cutShort()
      const toEnd = button(OVER, 'button.to-newest')
      toEnd.click()
      await until(() => at(OVER) > START, 'the view to follow the recording into the setup')
      expect(at(OVER), 'precondition: inside it').toBeLessThan(end)
      expect(toEnd.getAttribute('aria-label'), 'precondition: the run goes on').toBe('stop here')
      toEnd.click()
      await recorded(end)
    },
    CASE_MS,
  )
})
