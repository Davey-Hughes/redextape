import { afterEach, beforeAll, beforeEach, describe, expect, it, onTestFinished } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import init, { compile as compileInPage } from '../../../pkg/redextape_wasm.js'
import { PROGRAM_STORAGE_KEY } from '../../src/program-store'
import { TM_RADIUS } from '../../src/protocol'
import type { TmProgram, TmState } from '../../src/types'
import { serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { programBeforeFlags } from '../program-before-flags'
import { example, mount, pickExample, runsTo } from './examples-fixture'
import {
  chooseEncoding,
  compile,
  control,
  controlName,
  encodingChoices,
  encodingShown,
  enterWidth,
  fourViewWorkspace,
  linkAt,
  linkStatus,
  menuOf,
  moreOf,
  noticeText,
  pick,
  rxmPane,
  scrollHeldAt,
  segments,
  sourceLinked,
  stateIdle,
  stateTable,
  stepOfLine,
  stepTextOf,
  storedLayout,
  tmPane,
  tmState,
  tmStatus,
  tmStepText,
  until,
  widthBox,
  widthShown,
} from './harness'

/**
 * **THE SYMBOLIC MACHINE, CHOSEN IN A TM VIEW'S `⋯` MENU** (`docs/superpowers/specs/2026-12-18-symbolic-tm-design.md`,
 * *Web*). The page opens on sum_to(5) under `binary`, as storage holds it, and each case chooses the machine it is
 * about. **THE CASE THAT LOADS THE PAGE AGAIN COMES LAST**, since the app mounted first goes on hearing `hashchange`.
 */

const SUM_TO = example('sum-to').text
const FIRST_BIG = example('first-big', 'redextape_ml').text
/** Two loops, one in the other: a run far longer than a case that plays it lasts. */
const LOOPS = 'let mut i: Nat = 0; let mut j: Nat = 0; while i < 30 { j = 0; while j < 30 { j = j + 1; } i = i + 1; } i'
/** Each long case's own bound, past every wait in it. */
const CASE_MS = 60_000

localStorage.setItem(PROGRAM_STORAGE_KEY, programBeforeFlags({ text: SUM_TO, encoding: 'binary' }))

/** Errors and rejections nothing handled since the page opened. */
const pageErrors: string[] = []
window.addEventListener('error', (e) => pageErrors.push(e.message))
window.addEventListener('unhandledrejection', (e) => pageErrors.push(String(e.reason)))

let view: Awaited<ReturnType<typeof mount>>

/** The TM leg's segment of the results strip. */
const tmSegment = () => segments()[2] ?? ''
const rows = () => [...tmPane().querySelectorAll<HTMLElement>('.tapes > .tape')]
const labels = () => rows().map((row) => row.querySelector('.tape-label')?.textContent)
const rowOf = (label: string) => rows()[labels().indexOf(label)] as HTMLElement
/** The named cells of the row `label`, as `[register, value]`. */
const named = (label: string) =>
  [...rowOf(label).querySelectorAll('.reg')].map((cell) => [
    cell.querySelector('.reg-name')?.textContent ?? '',
    cell.querySelector('.cell')?.textContent ?? '',
  ])
const ruleRows = (mark = '') => [...stateTable().querySelectorAll<HTMLElement>(`.state-row${mark}`)]
/** What each row of the rules reads, its columns a space apart. */
const texts = (els: readonly HTMLElement[]) =>
  els.map((el) => [...el.querySelectorAll('.rule-part')].map((part) => part.textContent).join(' '))
const states = (els: readonly HTMLElement[]) => els.map((el) => el.querySelector('.rule-name')?.textContent)
/** The view's *compact* check, `null` where its menu has none. */
const compactItem = () => menuOf(moreOf(tmPane())).querySelector<HTMLButtonElement>('button.tm-compact')
const instruction = (pc: number) =>
  [...rxmPane().querySelectorAll<HTMLElement>('.rxm-row')].find(
    (row) => row.querySelector('.rxm-pc')?.textContent === `pc${pc}`,
  ) as HTMLElement
const linkedPcs = () => [...rxmPane().querySelectorAll('.rxm-row.is-linked .rxm-pc')].map((pc) => pc.textContent)

/** The TM view at `encoding`, chosen as a user chooses it, with its run. */
async function under(encoding: string): Promise<void> {
  if (encodingShown() !== encoding) await chooseEncoding(encoding)
  await until(() => stateIdle() && tmSegment() !== '', `the run under ${encoding}`)
}

const atEnd = () => /^step ([\d,]+) of \1$/.test(tmStepText())
async function toEnd(): Promise<void> {
  if (!atEnd()) await userEvent.click(tmPane().querySelector('.controls .to-newest') as HTMLButtonElement)
  await until(atEnd, "the TM view to reach its run's end")
}

/**
 * Where in `src`'s symbolic run the shared tape holds the most different values as an instruction starts: that step,
 * the rxm step about to run the same instruction, which is how many started before it, and each register of the tape
 * with its value there.
 */
async function fullestStart(src: string, language: string) {
  await init()
  const { session } = compileInPage(src, 'symbolic', null, language) as {
    session: { tmProgram(): TmProgram; tmState(radius: number): TmState; stepTm(): boolean; free(): void }
  }
  const { states, symbolic } = session.tmProgram()
  const shared = symbolic?.findIndex((tape) => tape.kind === 'shared') ?? -1
  const registers = symbolic?.[shared]?.registers ?? []
  let [most, started] = [0, -1]
  let at: { tm: number; rxm: number; held: string[][] } = { tm: 0, rxm: 0, held: [] }
  do {
    const state = session.tmState(TM_RADIUS)
    if (!/^pc\d+$/.test(states[state.state]?.name ?? '')) continue
    started += 1
    const values = state.window[shared]?.split(' ') ?? []
    if (new Set(values).size <= most) continue
    most = new Set(values).size
    at = { tm: state.step, rxm: started, held: registers.map((name, i) => [name, values[i] ?? '']) }
  } while (session.stepTm())
  session.free()
  return at
}

beforeAll(async () => {
  await page.viewport(1280, 1600)
  view = await mount()
})

afterEach(() => {
  expect(pageErrors, 'errors on the page').toEqual([])
})

describe('the symbolic machine on the page', () => {
  beforeEach(async () => {
    if (view.state.doc.toString() !== SUM_TO) await compile(view, SUM_TO)
  })

  it('offers symbolic third in the encoding group', () => {
    expect(encodingChoices()).toEqual(['unary', 'binary', 'symbolic'])
  })

  it('runs it, marks 15 on rr, and lists each rule on its state’s line', async () => {
    await under('symbolic')
    expect(tmSegment()).toMatch(/^TM 15 · [\d,]+ transitions$/)
    expect(labels()).toEqual(['regs', 'work', 'stack', 'heap', 'box'])
    await toEnd()
    const marked = [...tmPane().querySelectorAll('.tm-result')]
    expect(marked.map((el) => el.textContent)).toEqual(['rrresult15'])
    await until(() => scrollHeldAt(stateTable(), 0), 'the rules at their top')
    expect(texts(ruleRows())).toContain('pc9 r1 := r8 + r9 goto pc10')
  })

  it('follows the run in the source and rxm views', async () => {
    await under('symbolic')
    if (!tmStepText().startsWith('step 0 ')) await userEvent.click(control('↺') as HTMLButtonElement)
    for (let i = 0; i < 60 && tmState() !== 'pc9'; i += 1) await userEvent.click(control('▶') as HTMLButtonElement)
    expect(tmState(), 'precondition: about to run instruction 9').toBe('pc9')
    const current = ruleRows('.is-current')
    expect(states(current)).toEqual(['pc9'])
    expect(states(ruleRows('.is-focus')), 'the state of the construct the run is on').toContain('pc9')

    await userEvent.click(current[0] as HTMLElement)
    await until(() => sourceLinked() !== null, 'the source to be linked')
    expect(sourceLinked()).toBe('acc + n')
    expect(linkedPcs()).toEqual(['pc9'])
    expect(linkStatus()).toContain('the machine is here right now')

    linkAt(view, SUM_TO.indexOf('n - 1') + 2)
    await until(() => linkedPcs().includes('pc13'), 'the rxm view to mark the source’s pin')
    expect(states(ruleRows('.is-linked')), 'and the TM view').toContain('pc13')
    await userEvent.click(instruction(9))
    await until(() => sourceLinked() === 'acc + n', 'the instruction’s source')
    expect(states(ruleRows('.is-linked')), 'the state instruction 9 was built into').toContain('pc9')
  })

  it('has a check between compact and split rules, stored for the view, and none under binary', async () => {
    const stored = () => storedLayout<{ tmDisplay: Record<string, unknown> }>().tmDisplay['tm-0']
    await under('symbolic')
    expect(compactItem()?.getAttribute('aria-checked')).toBe('true')
    expect(stateTable().getAttribute('aria-rowcount')).toBe('54')
    await pick(tmPane(), 'tm-compact')
    await userEvent.keyboard('{Escape}')
    expect(stateTable().getAttribute('aria-rowcount')).toBe('108')
    expect(stored()).toMatchObject({ rules: 'split' })

    await under('binary')
    expect(compactItem(), 'a unary or binary machine has one list').toBeNull()
    expect(ruleRows('.is-state').length, 'and two kinds of row').toBeGreaterThan(0)
    expect(ruleRows('.is-rule')[0]?.textContent).toMatch(/^\[.*\] → \[.*\] .* → /)
    await under('symbolic')
    expect(compactItem()?.getAttribute('aria-checked'), 'the view’s choice is kept').toBe('false')
    expect(stateTable().getAttribute('aria-rowcount')).toBe('108')
    await pick(tmPane(), 'tm-compact')
    await userEvent.keyboard('{Escape}')
    expect(stored()).toMatchObject({ rules: 'compact' })
  })

  it('has no width box, and no width on the status line', async () => {
    await under('binary')
    expect(widthBox(), 'precondition: the box under binary').not.toBeNull()
    expect(tmStatus(), 'precondition: the width under binary').toMatch(/^width \d+ · /)
    await under('symbolic')
    expect(widthBox()).toBeNull()
    expect(tmStatus()).toMatch(/^step \d+ of \d+ · /)
    await under('binary')
    expect(widthBox(), 'and back with binary').not.toBeNull()
  })

  it('does not call its result little-endian', async () => {
    const endian = () => tmPane().querySelector('.tm-endian')?.textContent ?? null
    await under('binary')
    await toEnd()
    expect(endian(), 'precondition: said under binary').toBe(' · little-endian')
    await under('symbolic')
    await toEnd()
    expect(tmPane().querySelector('.tm-result'), 'precondition: the result marked').not.toBeNull()
    expect(endian()).toBeNull()
  })

  it(
    'switches encodings while a run is playing',
    async () => {
      const play = tmPane().querySelector('.controls button.play') as HTMLButtonElement
      const speed = tmPane().querySelector('.controls select.speed') as HTMLSelectElement
      const was = speed.value
      onTestFinished(async () => {
        await userEvent.selectOptions(speed, was)
      })
      await under('binary')
      await compile(view, LOOPS)
      await userEvent.selectOptions(speed, '250')
      for (const next of ['symbolic', 'binary']) {
        const from = encodingShown()
        await userEvent.click(play)
        await until(() => stepOfLine(tmStepText()) > 3, `the ${from} run to play`)
        expect(controlName(play), `precondition: ${from} still plays`).toBe('pause')
        const steps = /of ([\d,]+)/.exec(tmStepText())?.[1]
        await chooseEncoding(next)
        await until(() => !tmStepText().includes(` of ${steps}`), `the view on the run under ${next}`)
        await until(() => stepOfLine(tmStepText()) > 3, `the ${next} run to play`)
        expect(controlName(play), `${next} plays on`).toBe('pause')
        expect(tmSegment(), next).toMatch(/^TM 30 · /)
        await userEvent.click(play)
      }
    },
    CASE_MS,
  )
})

describe('a link at a step of first-big.rxml’s symbolic run', () => {
  let at: Awaited<ReturnType<typeof fullestStart>>

  beforeAll(async () => {
    at = await fullestStart(FIRST_BIG, 'redextape_ml')
    location.hash = await linkBeforeFlags({
      program: FIRST_BIG,
      language: 'redextape_ml',
      encoding: 'symbolic',
      width: 8,
      workspace: serializeWorkspace(fourViewWorkspace()),
      positions: { tm: at.tm, rxm: at.rxm },
    })
    await until(() => location.hash === '' && noticeText() === 'opened a shared link', 'the open')
    await until(
      () => stateIdle() && stepOfLine(tmStepText()) === at.tm && stepOfLine(stepTextOf('rxm-0')) === at.rxm,
      'both machines at the link’s steps',
    )
  }, CASE_MS)

  it('opens a link that holds symbolic and a width', () => {
    expect(encodingShown()).toBe('symbolic')
    expect(widthShown(), 'the symbolic machine has none').toBe('none')
    expect(tmSegment()).toMatch(/^TM 15 · [\d,]+ transitions$/)
  })

  it('draws first-big.rxml’s shared tape', () => {
    const shared = named('shared')
    expect(shared.length, 'precondition: a tape many registers share').toBeGreaterThan(20)
    expect(new Set(shared.map(([, value]) => value)).size, 'precondition: values apart').toBeGreaterThan(5)
    expect(shared).toEqual(at.held)

    // AND THE RXM VIEW SAYS THE SAME OF THOSE IT SHOWS, the running function's: `·` marks one not yet written, `#` an
    // address.
    const pc = rxmPane().querySelector('.rxm-row.is-next .rxm-pc')?.textContent
    expect(pc, 'precondition: both views are about to run one instruction').toBe(tmState())
    const drawn = new Map(shared.map(([name, value]) => [name, value]))
    const both = [...rxmPane().querySelectorAll('.rxm-register')]
      .map((r) => [
        (r.querySelector('dt')?.textContent ?? '').replace('· ', ''),
        (r.querySelector('dd')?.textContent ?? '').replace('#', ''),
      ])
      .filter(([name]) => drawn.has(name as string))
    expect(new Set(both.map(([, value]) => value)).size, 'precondition: values apart there too').toBeGreaterThan(3)
    expect(both).toEqual(both.map(([name]) => [name, drawn.get(name as string)]))
  })
})

describe('a page loaded again', () => {
  it('has no pinned width to bring back with binary, once symbolic was chosen', async () => {
    await pickExample('sum-to')
    await runsTo('15')
    await under('binary')
    await enterWidth('8')
    await until(() => stateIdle() && tmSegment().endsWith('· width 8 (pinned)'), 'the run at 8')
    await under('symbolic')
    view = await mount()
    expect(encodingShown(), 'the encoding stored').toBe('symbolic')
    expect(widthBox()).toBeNull()
    await under('binary')
    expect(widthShown()).toBe('auto')
    expect(tmSegment()).toMatch(/· width \d+$/)
  })
})
