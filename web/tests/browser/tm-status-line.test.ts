import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { controlState as legControls } from '../../src/controls'
import { EXAMPLES } from '../../src/examples'
import type { TmProgram } from '../../src/types'
import { hearSessionWorkers } from './clif-fixture'
import {
  buttonOf,
  centreOf,
  chooseEncoding,
  chooseStyle,
  controlState,
  encodingShown,
  everyFrame,
  filledHeard,
  frames,
  isShown,
  leafEl,
  legView,
  linesOf,
  menuOfId,
  presetOf,
  pressed,
  SHELL,
  settled,
  startDropped,
  stateIdle,
  until,
} from './harness'
import { mountTmFixture } from './tm-fixture'

/**
 * **THE TM VIEW'S BAR KEEPS ONE ROW, AND ITS STEP COUNT IS ON THE LINE UNDER IT** (the TM width design, decisions 25
 * to 28): the bar one row at 1280px in Explorer in each style at any count; the λ and rxm views' step text on their
 * bars; the line without it while the steps are on the one bar; in Explorer's two columns on a phone, the line's
 * height held while a run plays; in a view as wide as a phone, the line one row under a state name too long for
 * it, only the name cut; the step text alone before a frame cut to one line, its title whole (decision 34); and the
 * width, the step and the state's name each in one place as the state and the step change, the count in its box
 * only beside a state (decision 35). ONE MOUNT FOR THE FILE, for the reason `app.test.ts` gives.
 */

const bar = (leaf: string) => leafEl(leaf).querySelector(':scope > .view-header') as HTMLElement
const titleOf = (leaf: string) => bar(leaf).querySelector(':scope > .view-title-heading') as HTMLElement
const statusOf = () => leafEl('tm-0').querySelector('.tm-status') as HTMLElement
/** Every box the bar draws that holds a control or text, as `view-strip-narrow.test.ts` reads a header. */
const boxesOf = (leaf: string) =>
  [...bar(leaf).querySelectorAll<HTMLElement>('.view-title, label, button, select, .step')].filter(isShown)
const nameOf = (el: HTMLElement) =>
  el.classList.contains('step') ? 'the step text' : (el.getAttribute('aria-label') ?? el.className)

/** A state name wider than what a phone's line leaves it beside the step text and the width. */
const LONG = 'scan_right_until_the_first_blank_cell'
/**
 * A machine of five tapes at width 4 that accepts after one step, its first state named `LONG`; each state is an
 * instruction of its own, listed by its name.
 */
const MACHINE: TmProgram = {
  states: [
    {
      name: LONG,
      accept: false,
      rules: [
        {
          read: [null, null, null, null, null],
          write: [null, null, null, null, null],
          moves: ['S', 'S', 'S', 'S', 'S'],
          next: 1,
        },
      ],
      instr: 0,
    },
    { name: 'done', accept: true, rules: [], instr: 1 },
  ],
  alphabet: ['_', '#', '1'],
  tapes: 5,
  width: 4,
  start: 0,
  listing: [LONG, 'done'],
  labels: [],
  symbolic: null,
}

/** `sum_to(5)`, whose TM run under binary is five digits long. */
const SUM_TO = EXAMPLES.find((e) => e.id === 'sum-to')?.text ?? ''

/** A loop whose TM run under binary is longer than its history and ends short of the step cap. */
const LONGER = 'let mut n = 100; while n > 0 { n = n - 1; } n'

let view: EditorView
/** What the page posts and gets, heard from before it makes its worker. */
let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  await page.viewport(1280, 800)
  document.body.innerHTML = SHELL
  ear = hearSessionWorkers()
  view = await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
})
afterAll(() => ear.restore())

/** Put the `steps` switch on `value` with the pointer, through the workspace menu, as a user does. */
async function stepsOn(value: 'view' | 'bar'): Promise<void> {
  await userEvent.click(buttonOf('workspace'))
  await until(() => menuOfId('workspace').matches(':popover-open'), 'the workspace menu to open')
  await userEvent.click(
    menuOfId('workspace').querySelector<HTMLElement>(`[data-switch="steps"][data-value="${value}"]`) as HTMLElement,
  )
  if (menuOfId('workspace').matches(':popover-open')) menuOfId('workspace').hidePopover()
}

describe('the TM view’s bar at 1280 px, in Explorer', () => {
  /**
   * **EVERY BOX OF THE BAR ON THE TITLE'S ROW, AT EACH COUNT.** The step text's box, which the view draws on its status
   * line, is given each count and put back in the same task, so no frame the run draws in between can replace it.
   * `continue` is not drawn: its wrap is another change's.
   */
  it.each(['instrument', 'paper', 'terminal'])(
    'in %s, is one row with the step text at 1, 3, 5 and 7 digits',
    async (style) => {
      presetOf('explorer')
      await chooseStyle(style)
      await document.fonts.ready
      expect(document.querySelector<HTMLSelectElement>('#style')?.value, 'precondition: the style').toBe(style)
      expect(leafEl('tm-0').getBoundingClientRect().width, 'precondition: the TM view’s width').toBeCloseTo(634, 0)
      const extend = leafEl('tm-0').querySelector('.controls .extend') as HTMLElement
      expect(isShown(extend), 'precondition: no continue button').toBe(false)
      expect(isShown(bar('tm-0').querySelector('.flags-box') as Element), 'precondition: the flags box').toBe(true)
      const step = leafEl('tm-0').querySelector<HTMLElement>('.step') as HTMLElement
      const was = step.textContent
      try {
        for (const n of ['9', '999', '99,999', '9,999,999']) {
          step.textContent = `step ${n} of ${n}`
          const digits = n.replaceAll(',', '').length
          for (const el of [...boxesOf('tm-0'), bar('tm-0').querySelector(':scope > .view-actions') as HTMLElement]) {
            expect
              .soft(
                Math.abs(centreOf(el) - centreOf(titleOf('tm-0'))),
                `${digits} digits: ${nameOf(el)} on the title’s row`,
              )
              .toBeLessThan(1)
          }
        }
      } finally {
        step.textContent = was
      }
    },
  )

  /**
   * **ONLY THE TM VIEW'S STEP TEXT MOVES.** The λ and rxm views' bars hold theirs, on the title's row; the TM view's
   * bar holds none, and its status line does.
   */
  it('a λ and an rxm view keep their step text on their bar, and the TM view’s is on its status line', () => {
    presetOf('explorer')
    for (const leaf of ['lambda-0', 'rxm-0']) {
      const step = bar(leaf).querySelector<HTMLElement>('.view-steps .step')
      expect(step, `${leaf}’s bar holds its step text`).not.toBeNull()
      expect(isShown(step as HTMLElement), `${leaf}’s step text is drawn`).toBe(true)
      expect(step?.textContent).toMatch(/^step [\d,]+ of [\d,]+/)
      expect(
        Math.abs(centreOf(step as HTMLElement) - centreOf(titleOf(leaf))),
        `on ${leaf}’s title’s row`,
      ).toBeLessThan(1)
    }
    expect(bar('tm-0').querySelector('.step'), 'the TM view’s bar holds no step text').toBeNull()
    const line = statusOf().querySelector<HTMLElement>('.step')
    expect(isShown(line as HTMLElement), 'the TM view’s status line draws it').toBe(true)
    expect(line?.textContent).toMatch(/^step [\d,]+ of [\d,]+/)
  })

  /**
   * **AT THE `steps` SWITCH'S `bar` THE LINE DROPS THE STEP TEXT** (decision 25), as the bar drops its strip, so the
   * one step bar is the only place it shows; back at `view` the line holds it again, between the width and the state.
   */
  it('drops the step text from the status line while the steps are on the one bar, and takes it back', async () => {
    presetOf('explorer')
    const parts = () => [...(statusOf().querySelector('.tm-line') as HTMLElement).children] as HTMLElement[]
    expect(statusOf().querySelector('.step'), 'precondition: the line holds the step text').not.toBeNull()
    await stepsOn('bar')
    try {
      expect(bar('tm-0').querySelector('.view-steps'), 'precondition: the bar dropped its strip').toBeNull()
      const barStep = document.querySelector<HTMLElement>('.step-bar .step')
      expect(isShown(barStep as HTMLElement), 'the one step bar shows the step text').toBe(true)
      expect(statusOf().querySelector('.step'), 'the line drops it').toBeNull()
      expect(statusOf().textContent).toMatch(/^width \d+ · \S+$/)
    } finally {
      await stepsOn('view')
    }
    const [width, step, name] = parts()
    expect(width?.textContent, 'the width first').toMatch(/^width \d+$/)
    expect(step?.querySelector('.step'), 'the step text back, second').not.toBeNull()
    expect(isShown(step?.querySelector('.step') as HTMLElement), 'and drawn').toBe(true)
    expect(name?.classList.contains('tm-state'), 'the state third').toBe(true)
  })
})

describe('the TM view’s status line while a run plays, in Explorer’s two columns at a phone’s width', () => {
  /**
   * `sum_to(5)` under binary, its run five digits long, in Explorer's four views, which a phone's width puts in two
   * columns: a TM view under 200px wide, where the status line takes more than one row.
   */
  beforeAll(async () => {
    await page.viewport(1280, 800)
    presetOf('explorer')
    if (encodingShown() !== 'binary') await chooseEncoding('binary')
    await settled(view, SUM_TO)
  })
  afterAll(async () => {
    await page.viewport(1280, 800)
  })

  /**
   * **THE LINE'S ROWS ARE SETTLED BY THE RUN'S TOTAL, NOT BY THE STEP** (decision 28): played at 1000 steps a second
   * from step 0 past step 1,000, through a count of one, two, three and four digits, the line keeps one height and the
   * tapes under it one place. Every frame is sampled, so a row gained for one digit and lost for the next still fails.
   */
  it.each([
    [375, 812],
    [390, 844],
  ])('at %i px, keeps its height, and the tapes their place, from step 0 past step 1,000', async (w, h) => {
    await page.viewport(w, h)
    const leaf = leafEl('tm-0')
    await until(() => leaf.getBoundingClientRect().width < 200, 'the TM view in one of two columns')
    for (const kind of ['lambda', 'rxm', 'tm']) expect(pressed(), 'precondition: the views shown').toContain(kind)
    const controls = leaf.querySelector('.view-steps .controls') as HTMLElement
    const named = (label: string) => controls.querySelector<HTMLElement>(`button[aria-label="${label}"]`)
    const stepText = () => statusOf().querySelector('.step')?.textContent ?? ''
    const stepNumber = () => Number((/^step ([\d,]+) of/.exec(stepText())?.[1] ?? '-1').replaceAll(',', ''))
    if (stepNumber() !== 0) await userEvent.click(named('back to step 0') as HTMLElement)
    // THE RUN'S RESULT, WHICH COMES ONCE EVERY LEG HAS RECORDED: the play then waits for no step, whose ` …` the line
    // keeps no room for.
    await until(
      () => stateIdle() && /^step 0 of \d{1,3}(,\d{3})+$/.test(stepText()),
      'the whole run recorded, on step 0',
    )
    await userEvent.selectOptions(controls.querySelector('select.speed') as HTMLSelectElement, '1000')
    const tapes = leaf.querySelector('.tapes') as HTMLElement
    const place = () =>
      `line ${statusOf().getBoundingClientRect().height}px, tapes at ` +
      `${tapes.getBoundingClientRect().top - leaf.getBoundingClientRect().top}px`
    const seen = new Map([[place(), stepText()]])
    await userEvent.click(named('play') as HTMLElement)
    try {
      await new Promise<void>((resolve, reject) => {
        const t0 = performance.now()
        const sample = () => {
          if (!seen.has(place())) seen.set(place(), stepText())
          if (stepNumber() > 1000) resolve()
          else if (performance.now() - t0 > 20_000) reject(new Error(`the run stopped at ${stepText()}`))
          else requestAnimationFrame(sample)
        }
        requestAnimationFrame(sample)
      })
    } finally {
      const pause = named('pause')
      if (pause !== null) await userEvent.click(pause)
    }
    const changes = [...seen].map(([at, step]) => `${at} from ${step}`)
    expect(changes.length, changes.join('; ')).toBe(1)
  })
})

describe('the TM view’s status line while ⏭ runs past what its history holds', () => {
  /**
   * **NO STEP THAT COMES IN MOVES WHAT FOLLOWS THE COUNT**, the first that drops another among them, and nor does the
   * run's end: read in every frame from before the press. The run is longer than its history and short of the step cap,
   * past which the line has the room of the cap's words.
   */
  it('keeps the state’s name where it starts, from the press to the run’s end', async () => {
    await page.viewport(1280, 800)
    presetOf('explorer')
    if (encodingShown() !== 'binary') await chooseEncoding('binary')
    ear.heard.length = 0
    await settled(view, LONGER)
    await until(() => filledHeard(ear.heard, 'tm'), 'the first fill')
    const leaf = leafEl('tm-0')
    const stepText = () => statusOf().querySelector('.step')?.textContent ?? ''
    expect(stepText(), 'precondition: at step 0 of a run whose length is known').toMatch(/^step 0 of [\d,]+$/)
    const ended = () => /^step ([\d,]+) of \1$/.test(stepText())
    const watch = everyFrame(() => ({
      step: stepText(),
      name: statusOf().querySelector('.tm-state')?.getBoundingClientRect().left ?? Number.NaN,
      tapes: (leaf.querySelector('.tapes') as HTMLElement).getBoundingClientRect().top,
    }))
    try {
      await userEvent.click(leaf.querySelector('.controls button[aria-label="to the end"]') as HTMLElement)
      for (let from = stepText(); !ended(); from = stepText())
        await until(() => stepText() !== from, `the run past "${from}"`)
      await frames()
    } finally {
      watch.stop()
    }
    expect(startDropped(ear.heard, 'tm'), 'precondition: the run dropped steps').toBe(true)
    expect(
      watch.seen.some(({ step }) => step.endsWith(' …')),
      'precondition: the head waited',
    ).toBe(true)
    // WITHIN HALF A PIXEL: the shown line and its unseen room lay the same words out a fraction of a pixel apart.
    for (const part of ['name', 'tapes'] as const) {
      const start = watch.seen[0]?.[part] ?? Number.NaN
      const moved = watch.seen.filter(
        (s, i, all) => !(Math.abs(s[part] - start) < 0.5) && s[part] !== all[i - 1]?.[part],
      )
      expect.soft(moved, `the ${part}, from ${start}px`).toEqual([])
    }
  }, 60_000)
})

describe('the TM view’s status line at a phone’s width, in a view as wide as the page', () => {
  /** A TM view of its own, over the app and as wide as the page, on `MACHINE` at step 0 in `LONG`. */
  let host: HTMLElement
  beforeAll(() => {
    const fixture = mountTmFixture(MACHINE, ['0', '1', '2', '3', '4'], { width: innerWidth, height: 400 })
    host = fixture.host
    host.style.position = 'fixed'
    host.style.inset = '0 auto auto 0'
    host.style.width = '100%'
    fixture.pane.render(
      {
        state: 0,
        step: 0,
        heads: [0, 0, 0, 0, 0],
        window_start: [0, 0, 0, 0, 0],
        window: ['_', '_', '_', '_', '_'],
        source_node: null,
        rule: 0,
        result: null,
      },
      controlState(false, 'step 0 of 1'),
    )
  })

  it.each([
    [375, 812],
    [320, 568],
  ])('at %i px, holds the width, the step and the state in that order on one row, only the name cut', async (w, h) => {
    await page.viewport(w, h)
    const view = host.getBoundingClientRect()
    expect(view.width, 'precondition: the TM view is as wide as the page').toBeCloseTo(innerWidth, 0)
    const status = host.querySelector('.tm-status') as HTMLElement
    expect(status.textContent, 'the width, the step, the state').toMatch(
      new RegExp(`^width 4 · step 0 of 1 · ${LONG}$`),
    )
    const name = status.querySelector<HTMLElement>('.tm-state') as HTMLElement
    const step = status.querySelector<HTMLElement>('.step') as HTMLElement
    const parts = [...status.querySelectorAll<HTMLElement>('.tm-line > *')]
    const [widthPart, stepPart, last] = parts
    expect(widthPart?.textContent, 'the width first').toBe('width 4')
    expect(stepPart?.contains(step), 'the step text second').toBe(true)
    expect(last, 'the name third').toBe(name)

    // ONE ROW: the line no taller than the name's box. Not `linesOf`, which counts the tops of the row's boxes and of its
    // text, a half-leading apart, so that in some positions they round to two values for one row.
    const tall = status.getBoundingClientRect().height
    expect(Math.abs(tall - name.getBoundingClientRect().height), `one row, ${tall}px tall`).toBeLessThan(1)
    for (const part of parts) {
      expect.soft(Math.abs(centreOf(part) - centreOf(name)), `${part.textContent} on the name’s row`).toBeLessThan(1)
    }
    expect
      .soft((widthPart as HTMLElement).getBoundingClientRect().right, 'the width before the step')
      .toBeLessThanOrEqual((stepPart as HTMLElement).getBoundingClientRect().left + 0.5)
    expect
      .soft((stepPart as HTMLElement).getBoundingClientRect().right, 'the step before the name')
      .toBeLessThanOrEqual(name.getBoundingClientRect().left + 0.5)
    // THE STEP AND THE WIDTH WHOLE: neither box cuts its text, and both lie inside the view.
    for (const part of [stepPart, widthPart] as HTMLElement[]) {
      expect.soft(part.scrollWidth, `${part.textContent} is whole`).toBeLessThanOrEqual(part.clientWidth)
      expect
        .soft(part.getBoundingClientRect().right, `${part.textContent} inside the view`)
        .toBeLessThanOrEqual(view.right)
    }
    // THE NAME CUT, WITH AN ELLIPSIS, AND WHOLE IN ITS TOOLTIP.
    expect.soft(name.scrollWidth, 'the name is cut').toBeGreaterThan(name.clientWidth)
    expect.soft(name.clientWidth, 'and still drawn').toBeGreaterThan(0)
    expect.soft(getComputedStyle(name).textOverflow, 'with an ellipsis').toBe('ellipsis')
    expect.soft(name.title, 'its tooltip').toBe(LONG)
  })
})

describe('the TM view’s status line at each head of a run that dropped steps', () => {
  /**
   * A TM view of its own on `MACHINE`, as wide as a phone, whose step line is rendered from `controls.ts`'s
   * `controlState` of one ring that dropped steps: layout, which no user path reaches at both ends of one ring without
   * the run moving on under it.
   */
  let host: HTMLElement
  let render: (head: number, done: 'ended' | null) => void
  beforeAll(async () => {
    await page.viewport(1280, 800)
    const fixture = mountTmFixture(MACHINE, ['0', '1', '2', '3', '4'], { width: 375, height: 400 })
    host = fixture.host
    const ring = legView({ evicted: true, length: 100, oldestStep: 1_000, newestStep: 1_099, total: 1_099 })
    render = (head, done) =>
      fixture.pane.render(
        {
          state: 0,
          step: 1_000 + head,
          heads: [0, 0, 0, 0, 0],
          window_start: [0, 0, 0, 0, 0],
          window: ['_', '_', '_', '_', '_'],
          source_node: null,
          rule: 0,
          result: null,
        },
        legControls({ ...ring, done, head, currentStep: 1_000 + head }),
      )
  })

  /**
   * **ONE ROOM FROM A STEP BETWEEN TO THE NEWEST, WAITING THERE OR AT THE END** (hidden-recording spec §11 call 23):
   * the ` …` of a head that waits is in the room of every other. The oldest kept step's words are not, so the line
   * may grow at it.
   */
  it('keeps its height and the step part’s width off the oldest kept step, whose words take more', () => {
    const status = host.querySelector('.tm-status') as HTMLElement
    const at = (head: number, done: 'ended' | null) => {
      render(head, done)
      const part = status.querySelector('.tm-reserved') as HTMLElement
      return {
        text: status.querySelector('.step')?.textContent,
        height: status.getBoundingClientRect().height,
        width: part.getBoundingClientRect().width,
      }
    }
    const [oldest, between, waiting, end] = [at(0, null), at(50, null), at(99, null), at(99, 'ended')]
    expect(
      [oldest, between, waiting, end].map((l) => l.text),
      'precondition: the four forms',
    ).toEqual([
      'step 1,000 of 1,099 — earlier steps dropped',
      'step 1,050 of 1,099',
      'step 1,099 of 1,099 …',
      'step 1,099 of 1,099',
    ])
    // WITHIN HALF A PIXEL: the shown line and its unseen room lay the same words out a fraction of a pixel apart.
    for (const [what, line] of Object.entries({ 'as the head waits': waiting, 'at the end': end })) {
      expect.soft(line.height, `the height ${what}`).toBe(between.height)
      expect.soft(Math.abs(line.width - between.width), `the width ${what}`).toBeLessThan(0.5)
    }
    expect(oldest.width, 'the oldest kept step’s words, in no other’s room').toBeGreaterThan(between.width + 1)
  })
})

describe('the TM view’s step text alone on its line, before a frame', () => {
  /**
   * A TM view of its own on `MACHINE`, 320px wide, a phone's narrowest, rendered by hand: with no frame, as a leg that
   * is not available is drawn, and then at step 0.
   */
  const SENTENCE = "the program nests deeper than the rxm lowering's 580 levels"
  const FRAME = {
    state: 0,
    step: 0,
    heads: [0, 0, 0, 0, 0],
    window_start: [0, 0, 0, 0, 0],
    window: ['_', '_', '_', '_', '_'],
    source_node: null,
    rule: 0,
    result: null,
  }
  let host: HTMLElement
  let pane: ReturnType<typeof mountTmFixture>['pane']
  const status = () => host.querySelector('.tm-status') as HTMLElement
  const step = () => status().querySelector<HTMLElement>('.step') as HTMLElement
  beforeAll(async () => {
    await page.viewport(1280, 800)
    const fixture = mountTmFixture(MACHINE, ['0', '1', '2', '3', '4'], { width: 320, height: 400 })
    host = fixture.host
    pane = fixture.pane
  })

  /**
   * **THE READOUT ALONE IS ONE LINE, CUT WITH AN ELLIPSIS, ITS TITLE THE WHOLE SENTENCE** (the TM width design,
   * decision 34), as the λ, rxm, clif, llvm and asm views' step lines are: a decline's sentence, whose text is far
   * wider than the view.
   */
  it('sets a sentence too long for the view on one line, cut with an ellipsis, its title the sentence', () => {
    pane.render(null, controlState(false, SENTENCE))
    const shown = status().querySelector<HTMLElement>('.tm-alone > .tm-shown') as HTMLElement
    expect(step().textContent, 'precondition: the sentence').toBe(SENTENCE)
    expect(shown, 'the line’s part alone, cut').not.toBeNull()
    expect(shown.contains(step()), 'the step text, in that part').toBe(true)
    expect(linesOf(step()), 'precondition: the step text is drawn').toBeGreaterThan(0)
    expect.soft(linesOf(step()), 'the step text, in lines').toBe(1)
    expect.soft(shown.scrollWidth, 'the step text is cut').toBeGreaterThan(shown.clientWidth)
    expect.soft(shown.clientWidth, 'and still drawn').toBeGreaterThan(0)
    expect
      .soft(shown.getBoundingClientRect().right, 'inside the view')
      .toBeLessThanOrEqual(host.getBoundingClientRect().right + 0.5)
    expect.soft(getComputedStyle(shown).textOverflow, 'with an ellipsis').toBe('ellipsis')
    expect.soft(step().title, 'its title').toBe(SENTENCE)
  })

  /**
   * **BESIDE A STATE THE STEP TEXT IS NEVER CUT, AND HAS NO TITLE** (decision 25): a frame takes the readout out of the
   * alone form, and the title with it; a draw with no frame again gives both back.
   */
  it('drops the cut and the title at a frame, and gives both back without one', () => {
    pane.render(null, controlState(false, SENTENCE))
    expect(step().title, 'precondition: titled alone').toBe(SENTENCE)
    pane.render(FRAME, controlState(false, 'step 0 of 1'))
    expect(status().textContent, 'precondition: the width, the step, the state').toBe(`width 4 · step 0 of 1 · ${LONG}`)
    expect.soft(status().querySelector('.tm-alone'), 'the step text beside the state is not cut').toBeNull()
    expect.soft(step().hasAttribute('title'), 'and has no title').toBe(false)
    pane.render(null, controlState(false, 'not run'))
    expect.soft(status().querySelector('.tm-alone')?.contains(step()), 'alone again').toBe(true)
    expect.soft(step().title, 'titled again').toBe('not run')
  })

  /**
   * **THE `steps` SWITCH DRAWS THE LINE WITHOUT `stepControls`' `update`**, so the line itself takes the title off the
   * readout it drops and gives it back with the cut (decision 34).
   */
  it('takes the title off when the steps go to one bar, and gives back the cut and the title on their return', () => {
    pane.render(null, controlState(false, SENTENCE))
    const el = step()
    expect(el.title, 'precondition: titled alone').toBe(SENTENCE)
    pane.setStepsShown(false)
    expect(status().querySelector('.step'), 'precondition: no step text on the line').toBeNull()
    expect.soft(el.hasAttribute('title'), 'the dropped readout has no title').toBe(false)
    pane.setStepsShown(true)
    expect.soft(status().querySelector('.tm-alone')?.contains(step()), 'alone again').toBe(true)
    expect.soft(step().title, 'titled again').toBe(SENTENCE)
  })

  /**
   * **THE COUNT'S BOX ONLY BESIDE A STATE** (decision 35): a new program leaves no frame, and the `steps` switch's
   * draw, which no `update` precedes, takes out the box the frame's draw built rather than show it alone.
   */
  it('takes the count out of its box when the step text is alone again', () => {
    const counted = {
      ...controlState(false, 'step 5 of 1,234'),
      stepTextWidest: 'step 1,234 of 1,234',
      stepCount: { shown: '5', widest: '1,234' },
    }
    pane.render(FRAME, counted)
    expect(status().querySelector('.tm-count'), 'precondition: the count in its box').not.toBeNull()
    pane.setProgram(MACHINE, ['0', '1', '2', '3', '4'])
    pane.setStepsShown(false)
    pane.setStepsShown(true)
    expect(status().querySelector('.tm-alone')?.contains(step()), 'precondition: alone').toBe(true)
    expect.soft(status().querySelector('.tm-count'), 'no box').toBeNull()
    expect.soft(step().textContent, 'the text whole').toBe('step 5 of 1,234')
  })
})

describe('the TM view’s status line as the state and the step change', () => {
  /**
   * A TM view of its own on `MACHINE`, wide enough that nothing on its line is cut, rendered by hand in either state
   * at two steps of one ring that dropped steps, whose two forms of the step text differ in length.
   */
  let host: HTMLElement
  let render: (state: number, head: number) => void
  beforeAll(async () => {
    await page.viewport(1280, 800)
    const fixture = mountTmFixture(MACHINE, ['0', '1', '2', '3', '4'], { width: 900, height: 400 })
    host = fixture.host
    const ring = legView({ evicted: true, length: 100, oldestStep: 1_000, newestStep: 1_099, total: 5_000_000 })
    render = (state, head) =>
      fixture.pane.render(
        {
          state,
          step: 1_000 + head,
          heads: [0, 0, 0, 0, 0],
          window_start: [0, 0, 0, 0, 0],
          window: ['_', '_', '_', '_', '_'],
          source_node: null,
          rule: state === 0 ? 0 : null,
          result: null,
        },
        legControls({ ...ring, head, currentStep: 1_000 + head }),
      )
  })

  /**
   * **ONLY THE NAME'S OWN TEXT MOVES** (decision 35): the width is the run's, and the step takes the room of its
   * longest form (decision 28), so with the name after both, a step into a state of a longer or shorter name, or to a
   * step text of another length, leaves every part where it starts. The oldest kept step, whose words are not in that
   * room, is not one of the two.
   */
  it('keeps the width, the step and the name where they start, from a long name to a short one', () => {
    const status = host.querySelector('.tm-status') as HTMLElement
    const at = (state: number, head: number) => {
      render(state, head)
      const width = [...status.querySelectorAll<HTMLElement>('.tm-line > .tm-part')].find((el) =>
        /width \d+$/.test(el.textContent ?? ''),
      )
      const step = status.querySelector<HTMLElement>('.tm-reserved')
      const name = status.querySelector<HTMLElement>('.tm-state')
      return {
        name: name?.title,
        step: status.querySelector('.step')?.textContent,
        left: Object.fromEntries(
          Object.entries({ width, step, name }).map(([part, el]) => [part, el?.getBoundingClientRect().left]),
        ),
      }
    }
    const before = at(0, 1)
    const after = at(1, 99)
    expect([before.name, after.name], 'precondition: a long name, then a short one').toEqual([LONG, 'done'])
    expect([before.step, after.step], 'precondition: two lengths of step text').toEqual([
      'step 1,001 of 5,000,000',
      'step 1,099 of 5,000,000 …',
    ])
    // WITHIN HALF A PIXEL: the step part's cell is as wide as its widest text, the shown readout or the unseen reserve,
    // and the two lay the same words out a fraction of a pixel apart.
    for (const part of ['width', 'step', 'name'] as const) {
      const moved = Math.abs((after.left[part] ?? Number.NaN) - (before.left[part] ?? Number.NaN))
      expect.soft(moved, `the ${part}, at ${before.left[part]}px then ${after.left[part]}px`).toBeLessThan(0.5)
    }
  })
})

describe('the TM view’s step count beside a state', () => {
  /** A TM view of its own on `MACHINE`, 900px wide, at steps of one ring of 2,000 whose counts differ in length. */
  let host: HTMLElement
  let render: (head: number) => void
  beforeAll(async () => {
    await page.viewport(1280, 800)
    const fixture = mountTmFixture(MACHINE, ['0', '1', '2', '3', '4'], { width: 900, height: 400 })
    host = fixture.host
    const ring = legView({ length: 2_000, newestStep: 1_999, total: 1_999 })
    render = (head) =>
      fixture.pane.render(
        {
          state: 0,
          step: head,
          heads: [0, 0, 0, 0, 0],
          window_start: [0, 0, 0, 0, 0],
          window: ['_', '_', '_', '_', '_'],
          source_node: null,
          rule: 0,
          result: null,
        },
        legControls({ ...ring, head, currentStep: head }),
      )
  })

  /**
   * **THE ROOM A SMALLER COUNT LEAVES IS BETWEEN `step` AND ITS DIGITS** (decision 35): the count's box is as wide as
   * the run's length, `1,999`, and its digits end where the box does, so the words after them start at one
   * place; the readout's text is the one `controls.ts` wrote.
   */
  it('sets the count at the end of the room the widest count takes, its text unchanged', () => {
    const status = host.querySelector('.tm-status') as HTMLElement
    const at = (head: number) => {
      render(head)
      const box = status.querySelector<HTMLElement>('.tm-count')
      return {
        text: status.querySelector('.step')?.textContent,
        box: box?.getBoundingClientRect(),
        digits: (box?.firstElementChild as HTMLElement | null | undefined)?.getBoundingClientRect(),
      }
    }
    const one = at(5)
    const four = at(1_234)
    expect([one.text, four.text], 'the readout’s text').toEqual(['step 5 of 1,999', 'step 1,234 of 1,999'])
    expect([one.box, four.box, one.digits, four.digits].includes(undefined), 'the count in a box of its own').toBe(
      false,
    )
    const [a, b, d1, d4] = [one.box, four.box, one.digits, four.digits] as [DOMRect, DOMRect, DOMRect, DOMRect]
    expect
      .soft(Math.abs(a.right - b.right), `the box ends at one place, ${a.right}px then ${b.right}px`)
      .toBeLessThan(0.5)
    expect.soft(Math.abs(d1.right - a.right), 'a one-digit count ends where its box does').toBeLessThan(0.5)
    expect.soft(Math.abs(d4.right - b.right), 'a four-digit count ends where its box does').toBeLessThan(0.5)
    expect
      .soft(Math.abs(d1.left - a.left - (d4.width - d1.width)), 'the room the one digit leaves, before it')
      .toBeLessThan(0.5)
  })
})
