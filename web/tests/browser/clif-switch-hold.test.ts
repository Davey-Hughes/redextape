import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { encodings, fieldWidths } from '../../../pkg/redextape_wasm.js'
import { CLIF_ABSENT, type Listing, type RunReply } from '../../src/protocol'
import { decodeLink } from '../../src/share-link'
import { clifFilled, hearSessionWorkers, LOOP, repliesOf, requestsOf, viewRequestsOf } from './clif-fixture'
import {
  frames,
  host,
  PREFIX,
  resultsText,
  SHELL,
  shareButton,
  shareLinkField,
  shareMenu,
  startDropped,
  stateIdle,
  stepTextOf,
  toggle,
  until,
} from './harness'
import { dropStart } from './user-event-fixture'

/**
 * **NOTHING ACTS ON THE RECORDING A LISTING CHOSEN IS REPLACING** while the CLIF view still shows it (`ClifHold`):
 * from the press until the chosen listing's first frames, `↺` asks for no rewind, and a link made carries no CLIF step.
 * Each gesture is made with the worker's replies kept from the page from just before the press (`hearSessionWorkers`'
 * `hold`), so it lands inside the hold however long it takes, and the replies are handed on after it: the chosen
 * listing then lands as it would.
 */

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView

beforeAll(async () => {
  ear = hearSessionWorkers()
  await page.viewport(1280, 1600)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: LOOP } })
  await until(() => !stateIdle(), 'the compile to start')
  await until(stateIdle, 'the compile to finish')
  const shown = ear.heard.length
  await userEvent.keyboard(PREFIX)
  await userEvent.keyboard('5')
  await until(() => host('clif-0') !== null, 'the view keys and 5 to show a CLIF view')
  await until(
    () => viewRequestsOf(ear.heard.slice(shown), 'clif').some((r) => r.kind === 'ensure-leg'),
    'the clif request the view posts',
  )
  await settled(shown)
}, 30_000)

afterAll(() => ear.restore())
/** A case that fails while it keeps the worker's replies would leave the next one waiting on them. */
afterEach(() => ear.release())

const clif = () => host('clif-0') as HTMLElement
const choice = (listing: Listing) =>
  clif().querySelector<HTMLButtonElement>(`.view-actions [role="radiogroup"] button[data-value="${listing}"]`)
const button = (name: string) =>
  clif().querySelector<HTMLButtonElement>(`.controls button[aria-label="${name}"]`) as HTMLButtonElement

/** Wait until the CLIF recording the first `ensure-leg` heard since `mark` asked for has filled and is drawn. */
async function settled(mark: number): Promise<void> {
  const epoch = viewRequestsOf(ear.heard.slice(mark), 'clif').find((r) => r.kind === 'ensure-leg')?.epoch ?? -1
  await until(() => clifFilled(ear.heard.slice(mark), epoch), 'the CLIF recording')
  await until(() => /^step 0\b/.test(stepTextOf('clif-0')), 'the CLIF view to draw its step 0')
}

/**
 * Keep the worker's replies from the page and choose `to`: the CLIF leg is held from here until `release`. Gives
 * where in `heard` the press began.
 */
async function chooseHeld(to: Listing): Promise<number> {
  ear.hold()
  const pressed = ear.heard.length
  await userEvent.click(choice(to) as HTMLButtonElement)
  await until(
    () => viewRequestsOf(ear.heard.slice(pressed), 'clif').some((r) => r.kind === 'ensure-leg'),
    'the clif request the press posts',
  )
  expect(
    viewRequestsOf(ear.heard.slice(pressed), 'clif').find((r) => r.kind === 'ensure-leg')?.listing,
    'precondition: the other listing',
  ).toBe(to)
  return pressed
}

/** Hand the kept replies on, and wait until the chosen listing is drawn at its step 0 once its first fill is over. */
async function release(to: Listing, pressed: number): Promise<void> {
  await ear.release()
  await settled(pressed)
  expect(choice(to)?.getAttribute('aria-checked'), 'the listing chosen').toBe('true')
  expect(stepTextOf('clif-0'), 'the listing chosen, at its step 0').toMatch(/^step 0(?: of [\d,]+)?$/)
}

/**
 * Hand the kept replies on as far as the first frames of the listing chosen at `pressed`, which take the view: the
 * `result` that names that listing comes after them and stays kept, so the page's stored one names the listing before.
 */
async function landed(pressed: number): Promise<void> {
  const epoch = viewRequestsOf(ear.heard.slice(pressed), 'clif').find((r) => r.kind === 'ensure-leg')?.epoch ?? -1
  const first = (r: RunReply): boolean => r.kind === 'frames' && r.leg === 'clif' && r.epoch === epoch
  await until(() => ear.kept().some(first), "the chosen listing's first frames")
  await ear.release(first)
  await frames()
  expect(repliesOf(ear.heard.slice(pressed), 'result'), 'precondition: no result since the press').toEqual([])
}

/** Open the share menu and read the link it makes, once it is other than `previous`. */
async function shared(previous: string): Promise<{ readonly value: string; readonly clif: number | undefined }> {
  await userEvent.click(shareButton())
  await until(() => shareLinkField().value !== '' && shareLinkField().value !== previous, 'the link')
  const value = shareLinkField().value
  const opened = await decodeLink(value.slice(value.indexOf('#')), encodings() as string[], fieldWidths() as number[])
  shareMenu().hidePopover()
  if (opened.kind !== 'whole') throw new Error(`the share made a ${opened.kind} link`)
  return { value, clif: opened.positions.clif }
}

describe('a gesture while a listing chosen is held', () => {
  it('↺ on a history that dropped its start asks for no rewind', async () => {
    await dropStart(clif(), () => startDropped(ear.heard, 'clif'))
    const pressed = await chooseHeld('optimized')
    await userEvent.click(button('back to step 0'), { force: true })
    expect(requestsOf(ear.heard.slice(pressed), 'rewind'), '↺ asks for no rewind').toEqual([])
    await release('optimized', pressed)
  }, 30_000)

  /**
   * **A RESULT WITH NO CLIF PART** is what the worker sends for another request once it has dropped the stepper the
   * choice replaces and before the new one's first frames: made here from the last result the page heard, since no
   * gesture can time that window. The readout keeps its CLIF rows, and so every view stays where it stands.
   */
  it("a result of another request keeps the readout's CLIF rows", async () => {
    await until(() => resultsText().includes('clif'), "the readout's CLIF rows")
    const last = repliesOf(ear.heard, 'result').at(-1)
    if (last === undefined) throw new Error('precondition: no result was heard')
    const readout = resultsText()
    const top = () => Math.round(clif().getBoundingClientRect().top)
    const at = top()
    const pressed = await chooseHeld('as-built')
    const lastClifKey = Object.keys(last.legs).find((k) => k.startsWith('clif:')) as string
    ear.inject({ ...last, legs: { ...last.legs, [lastClifKey]: CLIF_ABSENT } })
    await frames()
    expect(resultsText(), 'the readout as it was').toBe(readout)
    expect(top(), 'the CLIF view where it stood').toBe(at)
    await release('as-built', pressed)
  }, 30_000)

  it('a link made carries no CLIF step', async () => {
    await userEvent.click(button('one step forward'), { force: true })
    const at = Number(/^step ([\d,]+)/.exec(stepTextOf('clif-0'))?.[1]?.replaceAll(',', '') ?? Number.NaN)
    expect(at, 'precondition: the view is past step 0').toBeGreaterThan(0)
    const first = await shared('')
    expect(first.clif, 'precondition: a link made before the press carries the CLIF step').toBe(at)
    const pressed = await chooseHeld('optimized')
    const held = await shared(first.value)
    expect(held.clif, 'a link made while the listing chosen is held').toBeUndefined()
    await release('optimized', pressed)
  }, 30_000)

  it("a listing chosen before the last one's result keeps the readout's CLIF rows", async () => {
    await until(() => resultsText().includes('clif'), "the readout's CLIF rows")
    const last = repliesOf(ear.heard, 'result').at(-1)
    if (last === undefined) throw new Error('precondition: no result was heard')
    const readout = resultsText()
    await landed(await chooseHeld('as-built'))
    const pressed = await chooseHeld('optimized')
    const lastClifKey = Object.keys(last.legs).find((k) => k.startsWith('clif:')) as string
    ear.inject({ ...last, legs: { ...last.legs, [lastClifKey]: CLIF_ABSENT } })
    await frames()
    expect(resultsText(), 'the readout as it was').toBe(readout)
    await release('optimized', pressed)
  }, 30_000)

  /** **A REWIND EMPTIES THE RING AND KEEPS THE LISTING AND PLAY**, so there is still something here to hold. */
  it('a listing chosen while a rewind has the ring empty keeps the listing it replaces, the readout and play', async () => {
    await dropStart(clif(), () => startDropped(ear.heard, 'clif'))
    const shown = () => ({
      rows: clif().querySelector('.clif-listing')?.getAttribute('aria-rowcount'),
      readout: resultsText(),
      playing: button('pause') !== null,
    })
    ear.hold()
    const mark = ear.heard.length
    await userEvent.click(button('play'), { force: true })
    await userEvent.click(button('back to step 0'), { force: true })
    await frames()
    expect(requestsOf(ear.heard.slice(mark), 'rewind').length, 'precondition: ↺ emptied the ring').toBe(1)
    const before = shown()
    expect(before.playing, 'precondition: the view plays').toBe(true)
    expect(before.readout, 'precondition: the readout has CLIF rows').toContain('clif')
    const pressed = await chooseHeld('as-built')
    await frames()
    expect(shown()).toEqual(before)
    await ear.release()
    await until(() => /^step [1-9]/.test(stepTextOf('clif-0')), 'the listing chosen to play on')
    await userEvent.click(button('pause'))
    await until(() => repliesOf(ear.heard.slice(pressed), 'result').length > 0, "the chosen listing's result")
  }, 30_000)

  it("a CLIF view closed before the chosen listing's result takes its rows off the readout", async () => {
    await until(() => resultsText().includes('clif'), "the readout's CLIF rows")
    await landed(await chooseHeld('optimized'))
    expect(resultsText(), 'precondition: the CLIF rows of the last result').toContain('clif')
    await userEvent.click(toggle('clif'))
    await until(() => host('clif-0') === null, 'the CLIF view off the page')
    await frames()
    expect(resultsText()).not.toContain('clif')
  }, 30_000)
})
