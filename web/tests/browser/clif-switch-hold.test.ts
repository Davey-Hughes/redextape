import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, onTestFinished } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { encodings, fieldWidths } from '../../../pkg/redextape_wasm.js'
import { defaultClifKey } from '../../src/flag-keys'
import { type Listing, type RunReply, STEPPER_ABSENT } from '../../src/protocol'
import { decodeLink } from '../../src/share-link'
import { acceptsLine } from '../../src/view-flags'
import { SETTLE_MS } from '../../src/view-legs'
import {
  clifChunks,
  clifFilled,
  clifToEnd,
  hearSessionWorkers,
  LOOP,
  LOOP_SHORT,
  partOf,
  repliesOf,
  requestsOf,
  sleep,
  viewRequestsOf,
} from './clif-fixture'
import {
  barButton,
  barStep,
  barTitle,
  chooseListing,
  compile,
  filled,
  frames,
  holdTimers,
  host,
  listingChoice,
  listingShown,
  PREFIX,
  resultsText,
  SHELL,
  scrollHeldAt,
  shareButton,
  shareLinkField,
  shareMenu,
  splitSame,
  stageTab,
  startDropped,
  stateIdle,
  stepTextOf,
  toggle,
  until,
  watch,
} from './harness'
import { dropStart, userPickWorkspace, userSplit } from './user-event-fixture'

/**
 * **A CLIF VIEW KEEPS THE LISTING LEFT, AND ITS RUN, UNTIL THE ONE CHOSEN HAS SOMETHING TO SHOW**: from the press until
 * then `↺` asks for no rewind, the readout keeps its CLIF rows, and a link made carries no CLIF step. Each
 * gesture is made with the worker's replies kept from the page from just before the press (`hearSessionWorkers`'
 * `hold`), so it lands inside that time however long it takes, and the replies are handed on after it: the chosen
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
/** The listing that is not the one chosen in the CLIF view. */
const other = (): Listing => (listingShown() === 'as-built' ? 'optimized' : 'as-built')
/** How many rows each of `LOOP`'s listings has, which tells the one a view shows. */
const ROWS: { readonly [L in Listing]: string } = { 'as-built': '131', optimized: '98' }
const rows = () => clif().querySelector('.clif-listing')?.getAttribute('aria-rowcount')
const button = (name: string) =>
  clif().querySelector<HTMLButtonElement>(`.controls button[aria-label="${name}"]`) as HTMLButtonElement

/** Wait until the CLIF recording the first `ensure-leg` heard since `mark` asked for has filled and is drawn. */
async function settled(mark: number): Promise<void> {
  const asked = viewRequestsOf(ear.heard.slice(mark), 'clif').find((r) => r.kind === 'ensure-leg')
  await until(() => clifFilled(ear.heard.slice(mark), asked?.epoch ?? -1, asked?.key), 'the CLIF recording')
  await until(() => rows() === ROWS[asked?.listing ?? 'as-built'], 'the CLIF view to show that listing')
  await until(() => /^step 0\b/.test(stepTextOf('clif-0')), 'the CLIF view to draw its step 0')
}

/**
 * Keep the worker's replies from the page and choose `to` in each of `leaves`: those CLIF views stay on the listing
 * left from here until `release`. Gives where in `heard` the presses began.
 */
async function chooseHeld(to: Listing, leaves: readonly string[] = ['clif-0']): Promise<number> {
  ear.hold()
  const pressed = ear.heard.length
  for (const leaf of leaves) await chooseListing(to, { leaf, wait: false })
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
  expect(listingShown(), 'the listing chosen').toBe(to)
  expect(stepTextOf('clif-0'), 'the listing chosen, at its step 0').toMatch(/^step 0(?: of [\d,]+)?$/)
}

/**
 * Hand the kept replies on as far as the first frames of the listing chosen at `pressed`, which take the view: the
 * `result` that names that listing comes after them and stays kept, so the page's stored one names the listing before.
 */
async function landed(pressed: number): Promise<void> {
  const asked = viewRequestsOf(ear.heard.slice(pressed), 'clif').find((r) => r.kind === 'ensure-leg')
  const first = (r: RunReply): boolean => r.kind === 'frames' && r.key === asked?.key && r.epoch === asked?.epoch
  await until(() => ear.kept().some(first), "the chosen listing's first frames")
  await ear.release(first)
  await until(() => rows() === ROWS[asked?.listing ?? 'as-built'], 'the chosen listing to take the view')
  await frames()
  const counted = repliesOf(ear.heard.slice(pressed), 'result').some((r) => r.legs[asked?.key ?? '']?.status.available)
  expect(counted, 'precondition: whether a result has counted the chosen listing').toBe(false)
}

/**
 * Hand the page the `result` the worker sends at another leg's end while a listing chosen is in its first fill: **IT
 * COUNTS NO RUN IN THAT FILL**, so of the CLIF runs it counts `counted` alone, and none once the listing left has been
 * dropped. Made from the last one that counted a CLIF run, since no gesture can time that window.
 */
async function anotherLegsResult(counted: Listing | null): Promise<void> {
  const last = repliesOf(ear.heard, 'result').findLast((r) => partOf(r.legs, 'clif').status.available)
  if (last === undefined) throw new Error('precondition: no result counted a CLIF run')
  const part = (of: Listing) => (of === counted ? partOf(last.legs, 'clif') : STEPPER_ABSENT)
  const runs = { [defaultClifKey('as-built')]: part('as-built'), [defaultClifKey('optimized')]: part('optimized') }
  ear.inject({ ...last, legs: { ...last.legs, ...runs } })
  await frames()
}

/** Open the share menu and read the link it makes, once it is other than `previous`. */
async function shared(previous: string): Promise<{ readonly value: string; readonly clif: number | undefined }> {
  await userEvent.click(shareButton())
  await until(() => shareLinkField().value !== '' && shareLinkField().value !== previous, 'the link')
  const value = shareLinkField().value
  const opened = await decodeLink(
    value.slice(value.indexOf('#')),
    encodings() as string[],
    fieldWidths() as number[],
    acceptsLine,
  )
  shareMenu().hidePopover()
  if (opened.kind !== 'whole') throw new Error(`the share made a ${opened.kind} link`)
  return { value, clif: opened.positions.clif }
}

describe('a gesture while the listing left is still on screen', () => {
  it('↺ on a history that dropped its start asks for no rewind', async () => {
    await dropStart(clif(), () => startDropped(ear.heard, 'clif'))
    const to = other()
    const pressed = await chooseHeld(to)
    await userEvent.click(button('back to step 0'), { force: true })
    expect(requestsOf(ear.heard.slice(pressed), 'rewind'), '↺ asks for no rewind').toEqual([])
    await release(to, pressed)
  }, 30_000)

  /** The readout keeps the CLIF rows of the listing left until the one chosen is counted, so no view moves. */
  it("a result of another request keeps the readout's CLIF rows, before the listing chosen has the view and after", async () => {
    await until(() => resultsText().includes('clif'), "the readout's CLIF rows")
    const seen = watch(() => `${resultsText()}, the CLIF view at ${Math.round(clif().getBoundingClientRect().top)}`)
    const [left, to] = [listingShown(), other()]
    const pressed = await chooseHeld(to)
    await anotherLegsResult(left)
    await anotherLegsResult(null)
    await landed(pressed)
    await anotherLegsResult(null)
    expect(seen(), 'what the frames showed, a run of the same once').toHaveLength(1)
    await release(to, pressed)
  }, 30_000)

  it('a view split off meanwhile starts on the listing left, and goes to the one chosen with it', async () => {
    const rowsOf = (leaf: string) => host(leaf)?.querySelector('.clif-listing')?.getAttribute('aria-rowcount')
    const [left, to] = [listingShown(), other()]
    const pressed = await chooseHeld(to)
    splitSame('clif-0', 'column')
    const leaves = [...document.querySelectorAll<HTMLElement>('#views [data-kind="clif"]')].map((el) => el.dataset.leaf)
    const added = leaves.find((leaf) => leaf !== 'clif-0') as string
    try {
      expect(rowsOf(added)).toBe(ROWS[left])
      expect(stepTextOf(added)).toBe(stepTextOf('clif-0'))
      await release(to, pressed)
      expect(rowsOf(added)).toBe(ROWS[to])
    } finally {
      await userEvent.click(host(added)?.querySelector('.view-close') as HTMLElement)
    }
  }, 30_000)

  it('a link made carries no CLIF step', async () => {
    await userEvent.click(button('one step forward'), { force: true })
    const at = Number(/^step ([\d,]+)/.exec(stepTextOf('clif-0'))?.[1]?.replaceAll(',', '') ?? Number.NaN)
    expect(at, 'precondition: the view is past step 0').toBeGreaterThan(0)
    const first = await shared('')
    expect(first.clif, 'precondition: a link made before the press carries the CLIF step').toBe(at)
    const to = other()
    // THE TIMER TOO, so that the view still waits once the listing chosen has its first frames, at step 0 of them.
    const fire = holdTimers(SETTLE_MS)
    let pressed = 0
    try {
      pressed = await chooseHeld(to)
      const held = await shared(first.value)
      expect(held.clif, 'a link made while the listing chosen is awaited').toBeUndefined()
      const frame = (r: RunReply): boolean => r.kind === 'frames' && r.key === defaultClifKey(to)
      await until(() => ear.kept().some(frame), "the chosen listing's first frames")
      await ear.release(frame)
      await frames()
      expect(rows(), 'precondition: the view waits').not.toBe(ROWS[to])
      // The same link as the last, so the field is emptied to tell when it is made.
      shareLinkField().value = ''
      expect((await shared('')).clif, 'a link made once it has its first frames').toBeUndefined()
    } finally {
      fire()
    }
    await release(to, pressed)
  }, 30_000)

  it("a listing chosen before the last one's result keeps the readout's CLIF rows", async () => {
    await until(() => resultsText().includes('clif'), "the readout's CLIF rows")
    const seen = watch(resultsText)
    const [left, to] = [listingShown(), other()]
    await landed(await chooseHeld(to))
    const pressed = await chooseHeld(left)
    await anotherLegsResult(null)
    await anotherLegsResult(to)
    await anotherLegsResult(null)
    expect(seen(), 'what the frames showed, a run of the same once').toHaveLength(1)
    await release(left, pressed)
  }, 30_000)

  /** **A REWIND EMPTIES THE RING AND KEEPS THE LISTING AND PLAY**, so there is still something here to hold. */
  it('a listing chosen while a rewind has the ring empty keeps the listing it replaces, the readout and play', async () => {
    await dropStart(clif(), () => startDropped(ear.heard, 'clif'))
    const shown = () => ({
      rows: rows(),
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
    const to = other()
    const pressed = await chooseHeld(to)
    await frames()
    expect(shown()).toEqual(before)
    await ear.release()
    await until(() => rows() === ROWS[to] && /^step [1-9]/.test(stepTextOf('clif-0')), 'the listing chosen to play on')
    await userEvent.click(button('pause'))
    await until(() => repliesOf(ear.heard.slice(pressed), 'result').length > 0, "the chosen listing's result")
  }, 30_000)

  it('⏭ under way stops at the choice, and the listing chosen is shown at its step 0', async () => {
    const running = () => clifToEnd().getAttribute('aria-label') === 'stop here'
    await userEvent.click(clifToEnd())
    await until(running, "⏭'s run")
    const [from, to] = [listingShown(), other()]
    const pressed = await chooseHeld(to)
    const seen = watch(() => `${running() ? 'running' : 'not running'} ${stepTextOf('clif-0').split(' of ')[0]}`)
    await frames()
    const [left] = seen()
    expect(left, 'once chosen').toMatch(/^not running step [1-9]/)
    const after = watch(() => `${running() ? 'running' : 'not running'} ${rows()}`)
    await release(to, pressed)
    await frames()
    expect(after()).toEqual([`not running ${ROWS[from]}`, `not running ${ROWS[to]}`])
  }, 30_000)

  /** **THE TIMER THAT ENDS THE WAIT IS KEPT FROM FIRING, AND EVERY REPLY AFTER THE FIRST FRAMES**: only the press can. */
  it.each([
    ['the CLIF view', false],
    ["Stage's step bar", true],
  ])(
    '⏵ pressed in %s once the listing chosen has its first frames plays that listing, and pressed again pauses it',
    async (_, stage) => {
      if (stage) {
        // Not at the case's end: failing before it, it would leave the cases after it on the Stage.
        onTestFinished(async () => {
          await userPickWorkspace('[data-switch="steps"][data-value="view"]')
          await userPickWorkspace('[data-switch="views"][data-value="tiles"]')
          await until(() => stepTextOf('clif-0') !== '', "the CLIF view's own step line")
        })
        await userPickWorkspace('[data-switch="views"][data-value="stage"]')
        await userPickWorkspace('[data-switch="steps"][data-value="bar"]')
        await userEvent.click(stageTab('clif-0'))
        await until(() => barTitle() === 'clif', 'the step bar to drive the CLIF view')
      }
      const press = (name: string) => userEvent.click(stage ? barButton(name) : button(name), { force: true })
      const step = () => /^step [\d,]+/.exec(stage ? barStep() : stepTextOf('clif-0'))?.[0]
      const [left, to] = [listingShown(), other()]
      await press('back to step 0')
      await press('one step forward')
      await press('one step forward')
      expect([rows(), step()], 'precondition').toEqual([ROWS[left], 'step 2'])

      const fire = holdTimers(SETTLE_MS)
      let timers = { held: 0, fired: 0 }
      let pressed = 0
      try {
        pressed = await chooseHeld(to)
        const first = (r: RunReply): boolean => r.kind === 'frames' && r.key === defaultClifKey(to)
        await until(() => ear.kept().some(first), "the chosen listing's first frames")
        await ear.release(first)
        await frames()
        expect([rows(), step()], 'precondition: the view waits').toEqual([ROWS[left], 'step 2'])

        await press('play')
        await until(() => rows() === ROWS[to] && /^step [1-9]/.test(step() ?? ''), 'the listing chosen to play')
        await press('pause')
        await frames()
        const at = step()
        await sleep(300)
        expect(step(), 'paused').toBe(at)
      } finally {
        timers = fire()
      }
      expect(timers, 'the timer, held till the press ended the wait').toEqual({ held: 1, fired: 0 })
      await ear.release()
      const asked = viewRequestsOf(ear.heard.slice(pressed), 'clif').find((r) => r.kind === 'ensure-leg')
      await until(() => clifFilled(ear.heard.slice(pressed), asked?.epoch ?? -1, asked?.key), 'the CLIF recording')
      await frames()
      expect(rows(), 'and there it stays').toBe(ROWS[to])
    },
    60_000,
  )

  it('a press in one of two CLIF views that wait takes that one alone to the listing chosen, and ⏵ in the other lets the play go on', async () => {
    const second = await userSplit('clif-0', 'same')
    if (second === null) throw new Error('precondition: a second CLIF view')
    onTestFinished(() => userEvent.click(host(second)?.querySelector('.view-close') as HTMLElement))
    const leaves = ['clif-0', second]
    const rowsOf = () => leaves.map((leaf) => host(leaf)?.querySelector('.clif-listing')?.getAttribute('aria-rowcount'))
    const playing = () => leaves.map((leaf) => host(leaf)?.querySelector('.controls [aria-label="pause"]') !== null)
    const press = (leaf: string, name: string) =>
      userEvent.click(host(leaf)?.querySelector(`.controls button[aria-label="${name}"]`) as HTMLElement, {
        force: true,
      })
    const [left, to] = [listingShown(), other()]
    await press('clif-0', 'back to step 0')
    const fire = holdTimers(SETTLE_MS)
    let timers = { held: 0, fired: 0 }
    let pressed = 0
    try {
      pressed = await chooseHeld(to, leaves)
      const first = (r: RunReply): boolean => r.kind === 'frames' && r.key === defaultClifKey(to)
      await until(() => ear.kept().some(first), "the chosen listing's first frames")
      await ear.release(first)
      await frames()
      expect(rowsOf(), 'precondition: both views wait').toEqual([ROWS[left], ROWS[left]])

      await press('clif-0', 'play')
      await until(() => rowsOf()[0] === ROWS[to], 'the listing chosen')
      await frames()
      expect([rowsOf(), playing()]).toEqual([
        [ROWS[to], ROWS[left]],
        [true, false],
      ])
      await press(second, 'play')
      await until(() => rowsOf()[1] === ROWS[to], 'the listing chosen in the other view')
      await frames()
      expect(playing()).toEqual([true, true])
      await press(second, 'pause')
      await frames()
      expect(playing()).toEqual([false, false])
    } finally {
      timers = fire()
    }
    expect(timers, 'the timer, held till no view waited').toEqual({ held: 1, fired: 0 })
    await ear.release()
    const asked = viewRequestsOf(ear.heard.slice(pressed), 'clif').find((r) => r.kind === 'ensure-leg')
    await until(() => clifFilled(ear.heard.slice(pressed), asked?.epoch ?? -1, asked?.key), 'the CLIF recording')
    await frames()
  }, 60_000)

  /** The other view shows the run clicked in meanwhile, so that run alone does not say which view was clicked. */
  it('a CLIF view clicked in stays with its run as it goes alone to the listing chosen, and the other goes to the pin', async () => {
    const second = await userSplit('clif-0', 'same')
    if (second === null) throw new Error('precondition: a second CLIF view')
    onTestFinished(() => userEvent.click(host(second)?.querySelector('.view-close') as HTMLElement))
    const listing = (leaf: string) => host(leaf)?.querySelector<HTMLElement>('.clif-listing') as HTMLElement
    const rowsOf = (leaf: string) => listing(leaf).getAttribute('aria-rowcount')
    /** Whether `leaf`'s listing shows whole a row of the pin, and one of the run's step. */
    const inView = (leaf: string) => {
      const box = listing(leaf).getBoundingClientRect()
      const whole = (row: Element): boolean =>
        row.getBoundingClientRect().top >= box.top && row.getBoundingClientRect().bottom <= box.bottom
      const some = (mark: string) => [...listing(leaf).querySelectorAll(`.clif-row.${mark}`)].some(whole)
      return { pin: some('is-linked'), run: some('is-next') }
    }
    const [left, to] = [listingShown(), other()]
    await userEvent.click(button('back to step 0'), { force: true })
    await userEvent.click(button('one step forward'), { force: true })
    await until(() => scrollHeldAt(listing('clif-0'), 1e6), "the listing's end")
    const last = [...listing('clif-0').querySelectorAll<HTMLElement>('.clif-row')]
      .filter((row) => (row.querySelector('.rxm-pc')?.textContent ?? '') !== '')
      .sort((a, b) => Number(a.getAttribute('aria-rowindex')) - Number(b.getAttribute('aria-rowindex')))
      .at(-1)
    await userEvent.click(last as HTMLElement)
    await until(() => inView('clif-0').pin, 'the row clicked to be marked')
    await userEvent.click(clif().querySelector('.panel[data-panel="listing"] .table-reattach') as HTMLElement)
    await until(() => inView('clif-0').run, 'the view back with its run')
    expect(inView('clif-0').pin, 'precondition: the pin is out of view there').toBe(false)

    const fire = holdTimers(SETTLE_MS)
    let pressed = 0
    try {
      pressed = await chooseHeld(to, ['clif-0', second])
      const first = (r: RunReply): boolean => r.kind === 'frames' && r.key === defaultClifKey(to)
      await until(() => ear.kept().some(first), "the chosen listing's first frames")
      await ear.release(first)
      await frames()
      // **`↺`, SINCE A STEP WOULD END THE SCROLL TO A PIN**: the new run is at step 0 and stays there.
      await userEvent.click(button('back to step 0'), { force: true })
      await until(() => rowsOf('clif-0') === ROWS[to], 'the listing chosen')
      await frames()
      expect(rowsOf(second), 'precondition: the other view is on the run clicked in').toBe(ROWS[left])
      expect(inView('clif-0')).toEqual({ pin: false, run: true })
    } finally {
      fire()
    }
    await until(() => rowsOf(second) === ROWS[to], 'the listing chosen in the other view')
    await frames()
    expect(inView(second)).toEqual({ pin: true, run: false })
    await userEvent.keyboard('{Escape}')
    await ear.release()
    const asked = viewRequestsOf(ear.heard.slice(pressed), 'clif').find((r) => r.kind === 'ensure-leg')
    await until(() => clifFilled(ear.heard.slice(pressed), asked?.epoch ?? -1, asked?.key), 'the CLIF recording')
    await frames()
  }, 60_000)

  const toEndOf = (leaf: string) => host(leaf)?.querySelector('.controls button.to-newest') as HTMLButtonElement
  /** Choose the other listing in each of `leaves`, its run held back, and then `⏭` in `leaf`, where it waits. */
  const waitToRun = async (leaf: string, leaves: readonly string[]): Promise<void> => {
    await chooseHeld(other(), leaves)
    await userEvent.click(toEndOf(leaf))
    expect(toEndOf(leaf).getAttribute('aria-label'), 'precondition: ⏭ waits').toBe('stop here')
  }
  /** That `leaf` came back at step 0, with no run asked for since `mark`, as any view shown does. */
  const backAtRest = (leaf: string, mark: number): void => {
    expect(toEndOf(leaf).getAttribute('aria-label')).not.toBe('stop here')
    expect(stepTextOf(leaf)).toMatch(/^step 0\b/)
    expect(requestsOf(ear.heard.slice(mark), 'run'), 'the runs asked for').toEqual([])
  }

  it('⏭ pressed before the listing chosen has the view is dropped when the view is hidden', async () => {
    await waitToRun('clif-0', ['clif-0'])
    await userEvent.click(toggle('clif'))
    await until(() => host('clif-0') === null, 'the CLIF view off the page')
    await ear.release()
    const mark = ear.heard.length
    await userEvent.click(toggle('clif'))
    await settled(mark)
    await frames()
    backAtRest('clif-0', mark)
  }, 30_000)

  /** The other view is on the run chosen by then, which the one that comes back is put on too. */
  it.each([
    ['', false],
    [', and another program is compiled meanwhile', true],
  ])(
    '⏭ pressed so is dropped when another arrangement parks its view and leaves another on the page%s',
    async (_, edited) => {
      const parked = await userSplit('clif-0', 'same')
      if (parked === null) throw new Error('precondition: a second CLIF view')
      onTestFinished(async () => {
        if (host('asm-0') !== null) await userEvent.click(toggle('asm'))
        await until(() => host(parked) !== null, 'the arrangement with both CLIF views')
        await userEvent.click(host(parked)?.querySelector('.view-close') as HTMLElement)
        await until(() => host(parked) === null, 'one CLIF view')
      })
      await waitToRun(parked, ['clif-0', parked])
      await userEvent.click(toggle('asm'))
      await until(() => host('asm-0') !== null && host(parked) === null, 'the arrangement with asm in it')
      expect(host('clif-0'), 'precondition: the other CLIF view').not.toBeNull()
      await ear.release()
      if (edited) await compile(view, `${view.state.doc.toString()}\n`)
      await until(() => stateIdle() && resultsText().includes('asm'), 'that arrangement at rest')
      const mark = ear.heard.length
      await userEvent.click(toggle('asm'))
      await until(() => host(parked) !== null, 'the view back')
      await frames()
      await sleep(300)
      backAtRest(parked, mark)
    },
    60_000,
  )

  /**
   * **ORDER, NOT TIME**: a listing is posted between two chunks of the run left, and its run asked for with it, so the
   * next CLIF frames say which of the two the worker records first. **CHOSEN BY THE PAGE'S OWN CLICK**, at the first
   * frames of the run left: a press through the driver can take as long as that run's fill.
   */
  it('a listing chosen while the run left is still being recorded has the next frames, and keeps a step pressed in it', async () => {
    const typed = ear.heard.length
    const [left, to] = [listingShown(), other()]
    view.dispatch({ changes: { from: view.state.doc.length, insert: '\n' } })
    await until(() => clifChunks(ear.heard.slice(typed), 0, defaultClifKey(left)).length > 0, "the run's first frames")
    const pressed = ear.heard.length
    listingChoice(to).click()
    const isListed = (r: RunReply): boolean => r.kind === 'clif-listing' && r.key === defaultClifKey(to)
    const listed = () => ear.heard.findIndex((h, i) => i >= pressed && 'reply' in h && isListed(h.reply))
    const next = () => repliesOf(ear.heard.slice(listed()), 'frames').find((r) => r.leg === 'clif')
    await until(() => listed() >= 0 && next() !== undefined, 'the CLIF frames after the listing chosen')
    const recorded = clifChunks(ear.heard.slice(typed, listed()), 0, defaultClifKey(left))
    expect(filled(recorded), 'precondition: whether the run left was whole by then').toBe(false)
    expect(next()?.key, 'the run whose frames come next').toBe(defaultClifKey(to))

    await until(() => rows() === ROWS[to], 'the listing chosen to take the view')
    await userEvent.click(button('one step forward'))
    await until(() => /^step 1\b/.test(stepTextOf('clif-0')), 'the step')
    const asked = viewRequestsOf(ear.heard.slice(pressed), 'clif').find((r) => r.kind === 'ensure-leg')
    await until(() => clifFilled(ear.heard.slice(pressed), asked?.epoch ?? -1, asked?.key), 'the CLIF recording')
    await frames()
    expect([rows(), /^step \d+/.exec(stepTextOf('clif-0'))?.[0]], 'once it is whole').toEqual([ROWS[to], 'step 1'])
  }, 30_000)

  it("a CLIF view closed before the chosen listing's result takes its rows off the readout", async () => {
    await until(() => resultsText().includes('clif'), "the readout's CLIF rows")
    await landed(await chooseHeld(other()))
    expect(resultsText(), 'precondition: the CLIF rows of the last result').toContain('clif')
    await userEvent.click(toggle('clif'))
    await until(() => host('clif-0') === null, 'the CLIF view off the page')
    await frames()
    expect(resultsText()).not.toContain('clif')
  }, 30_000)
})

/**
 * **NO REPLY FOLLOWS A RUN THAT THE TIMER OR A CHOICE ALONE LETS GO**, once every first fill is over: only the page is
 * there to drop its count, or that run would have one as soon as it is on screen again, before it is counted. On
 * `LOOP_SHORT`, whose optimized run ends in its first fill and whose as-built one does not, so the two read apart.
 */
describe('a listing chosen again', () => {
  const clifCount = (): string => /clif .*$/.exec(resultsText())?.[0] ?? ''
  const FINISHED = /^clif 179700 · [\d,]+ instructions$/
  const counted = (mark: number, listing: Listing): boolean =>
    repliesOf(ear.heard.slice(mark), 'result').some((r) => r.legs[defaultClifKey(listing)]?.status.available)

  beforeEach(async () => {
    if (host('clif-0') === null) await userEvent.click(toggle('clif'))
    await until(() => host('clif-0') !== null, 'a CLIF view')
    await compile(view, LOOP_SHORT)
    await chooseListing('optimized', { wait: false })
    await until(() => rows() === ROWS.optimized && FINISHED.test(clifCount()), 'the optimized run, whole')
  }, 30_000)

  it.each([
    ['once the timer moved its view to another', true],
    ['once it was left before its view went to it', false],
  ])(
    'has no count until it is counted, %s',
    async (_, moved) => {
      const before = clifCount()
      expect(before, 'precondition: the run on screen is whole').toMatch(FINISHED)
      const mark = ear.heard.length
      const fire = holdTimers(SETTLE_MS)
      let timers = { held: 0, fired: 0 }
      let quiet = 0
      try {
        await chooseListing('as-built', { wait: false })
        await until(() => counted(mark, 'as-built'), "the as-built run's result")
        await frames()
        expect(rows(), 'precondition: the view waits for the time to run out').toBe(ROWS.optimized)
        quiet = ear.heard.length
        if (!moved) await chooseListing('optimized', { wait: false })
      } finally {
        timers = fire()
      }
      expect(timers, 'the timer, held, and taken back by the choice').toEqual({ held: 1, fired: moved ? 1 : 0 })
      await frames()
      expect(rows(), 'precondition: the listing in the view').toBe(ROWS[moved ? 'as-built' : 'optimized'])
      const shown = clifCount()
      expect(shown, 'precondition: the run in the view is counted').toBe(moved ? 'clif not finished' : before)
      expect(
        ear.heard.slice(quiet).flatMap((h) => ('reply' in h ? [h.reply.kind] : [])),
        'precondition: no reply since',
      ).toEqual([])

      const again: Listing = moved ? 'optimized' : 'as-built'
      const pressed = await chooseHeld(again)
      await landed(pressed)
      expect(clifCount(), 'before the run is counted').toBe(shown)
      await release(again, pressed)
      await until(() => clifCount() === (moved ? before : 'clif not finished'), "the run's own count")
    },
    30_000,
  )
})
