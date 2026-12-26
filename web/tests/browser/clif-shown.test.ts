import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { legOfKey } from '../../src/flag-keys'
import type { RunReply } from '../../src/protocol'
import {
  clifFilled,
  clifSteps,
  compileClif,
  hearSessionWorkers,
  partOf,
  repliesOf,
  requestsOf,
  viewRequestsOf,
} from './clif-fixture'
import {
  compile,
  focusProgram,
  frames,
  host,
  mountAt,
  PREFIX,
  resultsText,
  stateIdle,
  stepTextOf,
  toggle,
  until,
  watch,
} from './harness'
import { userSplit } from './user-event-fixture'

/**
 * **THE CLIF LEG RECORDS ONLY WHILE A CLIF VIEW IS SHOWN** (CLIF view design §6, *Recording while shown*), heard
 * between the page and its session worker: a view shown after the run asks for a record from step 0 under a raised
 * epoch, a hidden one is dropped under a higher one, and a view shown while a run is in flight waits for that run.
 */

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  ear = hearSessionWorkers()
  await mountAt(1280, 896)
}, 30_000)

afterEach(() => ear.release())

afterAll(() => ear.restore())

/** The requests about the CLIF leg posted since `mark`, an index into what was heard. */
const clifAsked = (mark: number) => viewRequestsOf(ear.heard.slice(mark), 'clif')

/**
 * The key of each CLIF leg dropped since `mark`: **THE WORKER LETS GO OF THE LEG THE KEY NAMES**, and does nothing for a
 * key it holds no leg under.
 */
const clifDropped = (mark: number) =>
  requestsOf(ear.heard.slice(mark), 'drop-leg')
    .map((r) => r.key)
    .filter((key) => legOfKey(key) === 'clif')

/** The view keys, then `5`. */
async function pressFive(): Promise<void> {
  await userEvent.keyboard(PREFIX)
  await userEvent.keyboard('5')
}

/** Whether a CLIF view is on the page. */
const clifShown = (): boolean => document.querySelector('#views [data-kind="clif"]') !== null

/** No CLIF view, the program's run settled: where each case starts. */
async function start(): Promise<void> {
  if (toggle('clif').getAttribute('aria-pressed') === 'true') await userEvent.click(toggle('clif'))
  await until(() => !clifShown() && stateIdle(), 'no CLIF view, and the run settled')
}

/** The next request about the CLIF leg posted since `mark`, once there is one. */
async function nextClif(mark: number, what: string) {
  await until(() => clifAsked(mark).length > 0, what)
  return clifAsked(mark)[0] as NonNullable<ReturnType<typeof clifAsked>[number]>
}

/** Every step from 0 to the last of `steps`, in order: a recording from step 0 with no gap. */
const fromZero = (steps: readonly number[]): number[] => Array.from({ length: steps.length }, (_, i) => i)

/**
 * That the CLIF frames recorded under `epoch` since `mark` start at step 0 and have no gap. **SINCE `mark`**: a later
 * run's epochs start from 0 again, so an earlier run's frames can carry the same epoch.
 */
function fromStepZero(epoch: number, mark: number): void {
  const steps = clifSteps(ear.heard.slice(mark), epoch)
  expect(steps[0], `the first CLIF frame of epoch ${epoch}`).toBe(0)
  expect(steps, `the CLIF frames of epoch ${epoch}`).toEqual(fromZero(steps))
}

/**
 * That the CLIF view's own step controls are live once its frames are in: its play button is enabled, and its step line
 * counts steps rather than giving the reason an unavailable leg has. **READ ONCE THE RECORDING HAS SAID IT STOPPED**:
 * the page's listener takes that chunk in the same dispatch as this file's, and a chunk that ends a recording draws at
 * once.
 */
function controlsLive(): void {
  const view = document.querySelector<HTMLElement>('#views [data-kind="clif"]')
  expect(view?.querySelector<HTMLButtonElement>('.controls button.play')?.disabled, "the CLIF view's play button").toBe(
    false,
  )
  expect(view?.querySelector('.step')?.textContent ?? '', "the CLIF view's step line").toMatch(/^step \d/)
}

describe('a CLIF view shown and hidden', () => {
  it('key 5 records the CLIF leg from step 0, and hiding it drops its history', async () => {
    await start()
    let mark = ear.heard.length
    await pressFive()
    expect(clifShown(), 'precondition: 5 showed a CLIF view').toBe(true)
    const shown = await nextClif(mark, 'the clif request 5 posts')
    expect(shown.listing).toBe('as-built')
    await until(() => clifFilled(ear.heard.slice(mark), shown.epoch), "the CLIF leg's recording under its epoch")
    fromStepZero(shown.epoch, mark)
    controlsLive()
    await until(() => resultsText().includes('clif'), "the CLIF pass's result in the readout")
    const listed = repliesOf(ear.heard.slice(mark), 'clif-listing').find((r) => r.epoch === shown.epoch)

    mark = ear.heard.length
    await userEvent.click(host('clif-0')?.querySelector('.view-close') as HTMLElement)
    expect(clifShown(), 'precondition: ✕ hid the CLIF view').toBe(false)
    expect(resultsText(), 'the readout once the CLIF view is hidden').not.toContain('clif')
    const hidden = await nextClif(mark, 'the clif request ✕ posts')
    expect(hidden.kind).toBe('drop-leg')
    expect(hidden.listing).toBeNull()
    expect(clifDropped(mark), 'the leg the view showed').toEqual([listed?.key])

    mark = ear.heard.length
    await pressFive()
    const again = await nextClif(mark, 'the clif request 5 posts again')
    expect(again.listing).toBe('as-built')
    expect(again.epoch, 'its epoch, above the shown one').toBeGreaterThan(shown.epoch)
    await until(() => clifFilled(ear.heard.slice(mark), again.epoch), "the CLIF leg's recording under the third epoch")
    fromStepZero(again.epoch, mark)
    controlsLive()
  })

  it('a CLIF view shown while a run is in flight records for that run', async () => {
    await start()
    focusProgram()
    const mark = ear.heard.length
    // THE RUN STAYS IN FLIGHT FOR THE PAGE UNTIL THE VIEW IS SHOWN, however long the presses take.
    ear.hold()
    await userEvent.keyboard(' ')
    await pressFive()
    expect(clifShown(), 'precondition: 5 showed a CLIF view').toBe(true)
    expect(repliesOf(ear.heard.slice(mark), 'compiled'), 'precondition: the run has not answered').toEqual([])
    await ear.release()
    await until(() => repliesOf(ear.heard.slice(mark), 'compiled').length > 0, "the keystroke's compiled")
    const at = ear.heard.findIndex((h, i) => i >= mark && 'reply' in h && h.reply.kind === 'compiled')
    expect(viewRequestsOf(ear.heard.slice(mark, at), 'clif'), 'the clif requests before the compiled').toEqual([])
    const { gen } = repliesOf(ear.heard.slice(at), 'compiled')[0] as { gen: number }
    await until(
      () => repliesOf(ear.heard.slice(at), 'frames').some((c) => c.leg === 'clif' && c.gen === gen),
      "the CLIF leg's frames for the run",
    )
  })

  /** **THE RUN CARRIED THE LISTING**, so no request since has told the worker, or the page's sync, of its key. */
  it("a CLIF view hidden after an edit drops the leg the edit's run built", async () => {
    await start()
    await pressFive()
    expect(clifShown(), 'precondition: 5 showed a CLIF view').toBe(true)
    focusProgram()
    const typed = ear.heard.length
    await userEvent.keyboard(' ')
    await until(() => repliesOf(ear.heard.slice(typed), 'compiled').length > 0 && stateIdle(), "the keystroke's run")
    expect(
      compileClif(requestsOf(ear.heard.slice(typed), 'compile')[0]),
      'precondition: the run carried the listing',
    ).toBe('as-built')
    expect(clifAsked(typed), 'precondition: no request about the leg but the run').toEqual([])
    const built = repliesOf(ear.heard.slice(typed), 'compiled').flatMap((r) =>
      Object.keys(r.statuses).filter((key) => legOfKey(key) === 'clif'),
    )
    expect(built, 'precondition: the run built one CLIF leg').toHaveLength(1)

    const mark = ear.heard.length
    await userEvent.click(document.querySelector('#views [data-kind="clif"] .view-close') as HTMLElement)
    expect(clifShown(), 'precondition: ✕ hid the CLIF view').toBe(false)
    const hidden = await nextClif(mark, 'the request ✕ posts')
    expect(hidden.kind).toBe('drop-leg')
    expect(clifDropped(mark), "the run's leg").toEqual(built)
  })

  /**
   * **THE WORKER POSTS A `result` BEFORE IT HEARS OF THE CLOSE**, here the one that ends its CLIF pass, kept back until
   * the view has gone. No later `result` need come to correct it. **A VIEW SHOWN AGAIN HAS A STEPPER OF ITS OWN TO COME**,
   * so the rows of the one before are not its either.
   */
  it.each([
    ['hides the CLIF view', false],
    ['hides the CLIF view and 5 shows it again', true],
  ])('a result on its way when ✕ %s leaves its rows out of the readout', async (_, again) => {
    await start()
    const counted = (r: RunReply): boolean => r.kind === 'result' && partOf(r.legs, 'clif').status.available
    ear.hold()
    await pressFive()
    await until(() => ear.kept().some(counted), "the CLIF pass's result")
    let ahead = ear.kept().findIndex(counted)
    await ear.release(() => {
      ahead -= 1
      return ahead === 0
    })
    expect(ear.kept().some(counted), 'precondition: the result is still on its way').toBe(true)
    const view = document.querySelector<HTMLElement>('#views [data-kind="clif"]')
    expect(view?.querySelector('.step')?.textContent, 'precondition: the recording is on the page').toMatch(/^step \d/)
    await userEvent.click(view?.querySelector('.view-close') as HTMLElement)
    expect(clifShown(), 'precondition: ✕ hid the CLIF view').toBe(false)
    if (again) await pressFive()
    expect(clifShown(), 'precondition: whether 5 showed it again').toBe(again)
    const mark = ear.heard.length
    await ear.release(counted)
    await frames()
    expect(repliesOf(ear.heard.slice(mark), 'result').some(counted), 'precondition: the page heard it').toBe(true)
    expect(resultsText(), 'the readout').not.toContain('clif')
    await ear.release()
    await frames()
    if (again) await until(() => resultsText().includes('clif'), "the new stepper's rows")
    else expect(resultsText(), 'the readout once every reply is in').not.toContain('clif')
  })

  it('a CLIF view shown again while an edit compiles says that its run is recorded anew', async () => {
    await start()
    await pressFive()
    await until(() => clifShown() && stateIdle() && /^step 0 of/.test(stepTextOf('clif-0')), 'the CLIF view at rest')
    await userEvent.click(host('clif-0')?.querySelector('.view-close') as HTMLElement)
    expect(clifShown(), 'precondition: ✕ hid the CLIF view').toBe(false)
    focusProgram()
    ear.hold()
    await userEvent.keyboard(' ')
    await until(() => !stateIdle(), 'the edit to compile')
    await pressFive()
    await frames()
    expect(stepTextOf('clif-0')).toBe('step 0 — recompiling')
    await ear.release()
    await until(() => stateIdle() && /^step 0 of/.test(stepTextOf('clif-0')), 'the new run')
  })

  /** The leg goes once the compile is answered, and its rows with it: taken away at the press, they would move the views. */
  it('a CLIF view hidden and shown again while an edit compiles leaves its rows in the readout until the answer', async () => {
    await start()
    await pressFive()
    await until(() => resultsText().includes('clif') && stateIdle(), "the CLIF pass's result in the readout")
    focusProgram()
    ear.hold()
    await userEvent.keyboard(' ')
    await until(() => !stateIdle(), 'the edit to compile')
    const seen = watch(resultsText)
    await userEvent.click(host('clif-0')?.querySelector('.view-close') as HTMLElement)
    await frames()
    await pressFive()
    await frames()
    expect(seen(), 'what the frames showed, a run of the same once').toHaveLength(1)
    await ear.release()
    await until(() => stateIdle() && resultsText().includes('clif'), "the new run's rows")
  })

  it('a CLIF view shown again says at once why its program has no CLIF', async () => {
    await start()
    const view = await (await import('../../src/main')).ready
    const fact = view.state.doc.toString()
    const notice = () => host('clif-0')?.querySelector('.clif-notice')?.textContent ?? ''
    // The rxm leg declines a nested function used as a value where a later `let` rebinds what it reads.
    await compile(view, 'fn ap(f, v) { f(v) } fn p(n) { fn g(x) { x + n } let n = 100; ap(g, 1) } p(5)')
    await pressFive()
    await until(() => notice().startsWith('No clif for this program'), 'the CLIF view to say why')
    const why = stepTextOf('clif-0')
    await userEvent.click(host('clif-0')?.querySelector('.view-close') as HTMLElement)
    ear.hold()
    await pressFive()
    await frames()
    const back = [stepTextOf('clif-0'), notice()]
    await ear.release()
    await until(() => notice().startsWith('No clif for this program'), 'the answer')
    await compile(view, fact)

    expect(why, 'precondition: a reason, not a step').not.toMatch(/^step |^$/)
    expect(back).toEqual([why, ''])
  })

  it("a split's clif item shows and records it", async () => {
    await start()
    // A RUN WITH NO CLIF VIEW FIRST, so that the leg this view shows is the one such a run leaves, and not one an
    // earlier case's run left available.
    focusProgram()
    const typed = ear.heard.length
    await userEvent.keyboard(' ')
    await until(() => repliesOf(ear.heard.slice(typed), 'compiled').length > 0 && stateIdle(), "the keystroke's run")
    expect(
      compileClif(requestsOf(ear.heard.slice(typed), 'compile')[0]),
      'precondition: the run carried no listing',
    ).toBeNull()
    const mark = ear.heard.length
    await userSplit('lambda-0', 'clif')
    expect(clifShown(), 'precondition: the item showed a CLIF view').toBe(true)
    const shown = await nextClif(mark, 'the clif request the item posts')
    expect(shown.listing).toBe('as-built')
    await until(() => clifFilled(ear.heard.slice(mark), shown.epoch), "the CLIF leg's recording under its epoch")
    fromStepZero(shown.epoch, mark)
    controlsLive()
  })
})
