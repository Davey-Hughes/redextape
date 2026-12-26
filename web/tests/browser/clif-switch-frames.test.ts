import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { defaultClifKey } from '../../src/flag-keys'
import { n } from '../../src/format'
import type { LayoutNode } from '../../src/layout'
import type { Listing } from '../../src/protocol'
import { encodeLink, type Positions, type SharePayload } from '../../src/share-link'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import {
  clifChunks,
  clifFilled,
  compileClif,
  hearSessionWorkers,
  LOOP,
  repliesOf,
  requestsOf,
  viewRequestsOf,
} from './clif-fixture'
import {
  everyFrame,
  frames,
  framesOfCompile,
  host,
  newestIn,
  noticeText,
  PREFIX,
  resultsText,
  SHELL,
  startDropped,
  stateIdle,
  stepTextOf,
  until,
} from './harness'
import { dropStart } from './user-event-fixture'

/**
 * **A LISTING SWITCH CHANGES THE CLIF VIEW IN ONE FRAME** (CLIF view design §6, *The switch*): from the press until the
 * new listing's recording has stopped, every frame shows the listing the press left exactly as it was, or the new
 * listing at its step 0 as it settles, and never the first again once the second has appeared. Each frame is read as
 * the user reads it: which listing the rows are, the row at the top of the listing and where it stands, the scroll, the
 * row about to run, the panels, whether a notice shows, and where the view stands on the page.
 */

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView

beforeAll(async () => {
  ear = hearSessionWorkers()
  await page.viewport(1280, 1600)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
  await program(FACT)
  await userEvent.keyboard(PREFIX)
  await userEvent.keyboard('5')
  await until(() => host('clif-0') !== null, 'the view keys and 5 to show a CLIF view')
  await until(
    () => viewRequestsOf(ear.heard, 'clif').some((r) => r.kind === 'ensure-leg'),
    'the clif request the view posts',
  )
  const shown = viewRequestsOf(ear.heard, 'clif').find((r) => r.kind === 'ensure-leg')?.epoch ?? -1
  await until(() => clifFilled(ear.heard, shown), "the CLIF leg's first recording")
}, 30_000)

afterAll(() => ear.restore())
/** A case that fails while it keeps the worker's replies would leave the next one waiting on them. */
afterEach(() => ear.release())

const clif = () => host('clif-0') as HTMLElement
const choice = (listing: Listing) =>
  clif().querySelector<HTMLButtonElement>(`.view-actions [role="radiogroup"] button[data-value="${listing}"]`)

/** Put `text` in the editor and wait for its compile. */
async function program(text: string): Promise<void> {
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } })
  await until(() => !stateIdle(), 'the compile to start')
  await until(stateIdle, 'the compile to finish')
}

/** The text of `pane`'s `selector`, its white space collapsed. */
const textIn = (pane: HTMLElement, selector: string) =>
  (pane.querySelector(selector)?.textContent ?? '').replace(/\s+/g, ' ').trim()

/**
 * What `pane` shows, as one string per fact. **THE STEP LINE GIVES ITS STEP ALONE**: its count grows as frames come,
 * which is the run going on, not the view changing. `placed` adds where the view stands on the page, and `line` the
 * whole step line.
 */
function seen(pane: HTMLElement, placed: boolean, line = false): Record<string, string> {
  const box = pane.querySelector<HTMLElement>('.clif-listing')
  const top = box?.getBoundingClientRect().top ?? 0
  const rows = [...pane.querySelectorAll<HTMLElement>('.clif-row')]
  const first = rows
    .filter((r) => r.getBoundingClientRect().bottom > top + 1)
    .sort((a, b) => Number(a.getAttribute('aria-rowindex')) - Number(b.getAttribute('aria-rowindex')))[0]
  const firstAt = first === undefined ? 0 : Math.round(first.getBoundingClientRect().top - top)
  const next = pane.querySelector<HTMLElement>('.clif-row.is-next')
  const notice = pane.querySelector<HTMLElement>('.clif-notice')
  const shown = notice !== null && getComputedStyle(notice).display !== 'none' && notice.getClientRects().length > 0
  const at = pane.getBoundingClientRect()
  return {
    rows: box?.getAttribute('aria-rowcount') ?? 'none',
    first:
      first === undefined
        ? 'none'
        : `${first.getAttribute('aria-rowindex')} at ${firstAt}: ${textIn(first, '.clif-cell')}`,
    scroll: String(box?.scrollTop ?? 'none'),
    next: next === null ? 'none' : `${next.getAttribute('aria-rowindex')}: ${textIn(next, '.clif-cell')}`,
    notice: shown ? (notice?.textContent ?? '') : 'none',
    step: /^step [\d,]+/.exec(textIn(pane, '.step'))?.[0] ?? textIn(pane, '.step'),
    panels: ['values', 'stack', 'heap'].map((p) => textIn(pane, `[data-panel="${p}"]`)).join(' | '),
    ...(placed
      ? { placed: `${Math.round(at.top)} ${Math.round(at.height)} ${Math.round(box?.clientHeight ?? 0)}` }
      : {}),
    ...(line ? { line: textIn(pane, '.step') } : {}),
  }
}

/**
 * What each frame of `seen` showed, in order, a run of the same once: `the listing left` for a frame exactly as
 * `before`, `the listing chosen` for one as `after`, else the frame itself. **WITH THE WHOLE STEP LINE READ, A FRAME
 * IS THE LISTING CHOSEN FROM ITS ROWS, ITS NEXT ROW, ITS PANELS AND NO NOTICE**: the line's count grows as the new
 * listing records, and in a narrow view its wrap changes with it and moves the rows within the box, as in every
 * recording; the frames before the swap are held to every fact. `byListing` reads both sides that way (`switchTo`).
 */
function runsOf(
  seen: readonly Record<string, string>[],
  before: Record<string, string>,
  after: Record<string, string>,
  byListing = false,
): string[] {
  type Frame = Record<string, string>
  const same = (s: Frame, as: Frame) => JSON.stringify(s) === JSON.stringify(as)
  const listed = (s: Frame, as: Frame) =>
    s.rows === as.rows && s.next === as.next && s.panels === as.panels && s.notice === 'none'
  /** Where the pane stands on the page, where `placed` read it: its top and height, without the listing's own. */
  const stands = (s: Frame) => s.placed?.split(' ').slice(0, 2).join(' ')
  const shows = (s: Frame, as: Frame) => listed(s, as) && stands(s) === stands(as)
  const left = (s: Frame) => (byListing ? shows(s, before) : same(s, before))
  const chosen = (s: Frame) => (byListing ? shows(s, after) : 'line' in after ? listed(s, after) : same(s, after))
  const label = (s: Frame) => (left(s) ? 'the listing left' : chosen(s) ? 'the listing chosen' : JSON.stringify(s))
  return seen.map(label).filter((s, i, all) => s !== all[i - 1])
}

/**
 * Press `to` and read the CLIF view in every frame until the new listing's recording has stopped, then assert that the
 * frames run from what it showed at the press to what it shows at the end, with nothing between. `placed` says
 * whether where the view stands on the page is read too, and `line` whether the whole step line is. **`hold` KEEPS
 * THE WORKER'S REPLIES FROM THE PAGE FROM BEFORE THE PRESS** (`hearSessionWorkers`' `hold`) for a few frames after the
 * request it posts, so the press lands in a state a reply would otherwise end, and the frames it draws are read.
 */
async function switchTo(
  to: Listing,
  placed: boolean,
  opts: {
    readonly line?: boolean
    readonly hold?: boolean
    /**
     * Name a frame of either listing by its rows, its next row, its panels and no notice, and by where the pane stands
     * where `placed` reads it: for a press on a listing whose recording then stops, which changes the chrome above the
     * listing after the press, and with it the box and the scroll of a listing that has height to spare.
     */
    readonly byListing?: boolean
  } = {},
): Promise<{ readonly epoch: number; readonly pressed: number; readonly before: Record<string, string> }> {
  const pane = clif()
  const line = opts.line === true
  if (opts.hold === true) ear.hold()
  const watch = everyFrame(() => (host('clif-0') === pane ? seen(pane, placed, line) : { remounted: 'the CLIF view' }))
  await frames()
  const before = seen(pane, placed, line)
  const pressed = ear.heard.length
  await userEvent.click(choice(to) as HTMLButtonElement)
  await until(
    () => viewRequestsOf(ear.heard.slice(pressed), 'clif').some((r) => r.kind === 'ensure-leg'),
    'the clif request the press posts',
  )
  const asked = viewRequestsOf(ear.heard.slice(pressed), 'clif').find((r) => r.kind === 'ensure-leg')
  expect(asked?.listing, 'precondition: the press asked for the other listing').toBe(to)
  const epoch = asked?.epoch ?? -1
  if (opts.hold === true) {
    for (let i = 0; i < 3; i++) await frames()
    await ear.release()
  }
  await until(() => clifFilled(ear.heard.slice(pressed), epoch, asked?.key), "the new listing's recording")
  // One recorded whole has the view by now; one that goes on recording takes it `view-legs.ts`'s SETTLE_MS after its
  // first frames.
  if (!clifChunks(ear.heard.slice(pressed), epoch, asked?.key).some((c) => c.done !== null))
    await until(() => seen(pane, placed, line).rows !== before.rows, 'the new listing to take the view')
  await frames()
  await frames()
  watch.stop()
  const after = seen(pane, placed, line)
  expect(after.rows, 'precondition: the switch changed the listing').not.toBe(before.rows)
  expect(after.next, "precondition: the new listing's step 0 is drawn").not.toBe('none')
  expect(watch.seen.length, 'precondition: a frame was read for every frame drawn').toBeGreaterThanOrEqual(
    watch.ticks() - 1,
  )
  expect(watch.seen.length, 'precondition: frames were read through the switch').toBeGreaterThan(4)
  expect(
    runsOf(watch.seen, before, after, opts.byListing === true),
    'what each frame showed, in order, a run of the same once',
  ).toEqual(['the listing left', 'the listing chosen'])
  return { epoch, pressed, before }
}

/** The source beside an rxm view over a CLIF view, narrow enough that a long step line wraps. */
const TREE: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.5, 0.5],
  children: [
    { kind: 'leaf', id: 'source', pane: 'source' },
    {
      kind: 'split',
      dir: 'column',
      sizes: [0.5, 0.5],
      children: [
        { kind: 'leaf', id: 'rxm-0', pane: 'rxm' },
        { kind: 'leaf', id: 'clif-0', pane: 'clif' },
      ],
    },
  ],
}

/** A link to `program` in `TREE`, with `positions`, run in `listing`. */
const linkTo = (program: string, positions: Positions, listing: Listing = 'as-built'): SharePayload => ({
  program,
  language: 'redextape',
  encoding: 'binary',
  workspace: serializeWorkspace({ ...defaultWorkspace('wide'), tree: TREE, focused: 'source' }),
  positions,
  ...(listing === 'optimized' ? { listing } : {}),
})

/** Paste `link` into the open page, a `hashchange`, and wait until the open is said. */
async function open(link: SharePayload): Promise<void> {
  location.hash = await encodeLink(link)
  await until(() => location.hash === '' && noticeText() === 'opened a shared link', 'the open')
}

/** Whether `s` shows an empty listing, `Loading clif…`, or `not run`. */
const isLoadingFrame = (s: Record<string, string>) =>
  s.rows === 'none' || s.notice === 'Loading clif…' || s.line === 'not run'

/**
 * Open `link` with the worker's replies kept from the page, choose `to` while its run is `in flight` (no reply yet)
 * or `after compiled` (its `compiled` handed on, nothing after it), hand the rest on, and read the CLIF view in
 * every frame from just before the press until the chosen listing's recording has stopped. Gives what each frame
 * showed, in order, a run of the same once, asserting zero empty/`Loading clif…`/`not run` frames throughout.
 */
async function chooseInCompile(to: Listing, link: SharePayload, press: 'in flight' | 'after compiled') {
  const pane = clif()
  const mark = ear.heard.length
  ear.hold()
  await open(link)
  await until(() => requestsOf(ear.heard.slice(mark), 'compile').length > 0, "the link's compile")
  const request = requestsOf(ear.heard.slice(mark), 'compile')[0]
  expect(compileClif(request), "precondition: the link's compile carries the other listing").not.toBe(to)
  if (press === 'after compiled') {
    await until(() => ear.kept().some((r) => r.kind === 'compiled'), "the link's compiled, kept")
    await ear.release((r) => r.kind === 'compiled')
  }
  const watch = everyFrame(() => (host('clif-0') === pane ? seen(pane, false, true) : { remounted: 'the CLIF view' }))
  await frames()
  const before = seen(pane, false, true)
  if (press === 'after compiled') {
    expect(isLoadingFrame(before), 'precondition: the old listing stays held after compiled').toBe(false)
    expect(before.line, 'precondition: the held step line says recompiling').toContain('— recompiling')
  }
  await userEvent.click(choice(to) as HTMLButtonElement)
  for (let i = 0; i < 3; i++) await frames()
  const heard = ear.heard.slice(mark)
  if (press === 'in flight') expect(repliesOf(heard, 'compiled'), 'precondition: the run is in flight').toEqual([])
  else {
    expect(repliesOf(heard, 'compiled').length, "precondition: the run's compiled came").toBe(1)
    expect(repliesOf(heard, 'clif-listing'), 'precondition: its CLIF listing has not').toEqual([])
  }
  await ear.release()
  // Of the link's program, whether its compile carried the listing chosen, which the page still showed, or the choice
  // asked for it.
  const recorded = () => {
    const since = ear.heard.slice(mark)
    const at = since.findIndex((h) => 'reply' in h && h.reply.kind === 'compiled')
    const run = repliesOf(since.slice(at), 'frames').find((r) => r.key === defaultClifKey(to))
    return at >= 0 && run !== undefined && clifFilled(since.slice(at), run.epoch, run.key)
  }
  await until(recorded, "the chosen listing's recording")
  await frames()
  await frames()
  watch.stop()
  const after = seen(pane, false, true)
  expect(after.next, "precondition: the chosen listing's step 0 is drawn").not.toBe('none')
  expect(watch.seen.length, 'precondition: frames were read through the switch').toBeGreaterThan(4)
  expect(watch.seen.filter(isLoadingFrame), 'no empty, loading, or not-run frames').toEqual([])
  const swapAt = watch.seen.findIndex(
    (s) => s.rows === after.rows && s.next === after.next && s.panels === after.panels && s.notice === 'none',
  )
  expect(swapAt, 'precondition: the chosen listing landed during watch').toBeGreaterThan(0)
  expect(
    watch.seen.slice(0, swapAt).every((s) => s.line?.includes('— recompiling')),
    'every pre-swap frame keeps — recompiling',
  ).toBe(true)
  return runsOf(watch.seen, before, after, true)
}

describe('a listing switch', () => {
  it('goes from as built to optimized in one frame', async () => {
    expect(choice('as-built')?.getAttribute('aria-checked'), 'precondition: the view shows as built').toBe('true')
    await switchTo('optimized', true)
  })

  it('goes from optimized to as built in one frame', async () => {
    await switchTo('as-built', true)
  })

  /**
   * **A SWITCH WHILE THE LEG RECORDS**: the loop's CLIF leg records for a while, so the press comes while a recording
   * of the listing it leaves is in flight. Where the view stands is not read: the run's first CLIF result comes with
   * the new recording's end and adds the readout's CLIF rows, which moves every view, as after any compile.
   */
  it('goes from a listing still recording to the other in one frame', async () => {
    const typed = ear.heard.length
    await program(LOOP)
    await until(() => clifChunks(ear.heard.slice(typed), 0).length > 0, "the first CLIF chunk of the loop's run")
    const { pressed } = await switchTo('optimized', false, { byListing: true })
    expect(
      clifChunks(ear.heard.slice(pressed), 0, defaultClifKey('as-built')).length,
      'precondition: a chunk of the listing as built came after the press',
    ).toBeGreaterThan(0)
  }, 30_000)

  /**
   * **WHERE THE VIEW STANDS HOLDS TOO** while the readout waits for the new run's result: the loop's CLIF rows say how
   * its recording stopped, and taken away at the press they would shorten the readout and move every view until the
   * result put them back.
   */
  it('keeps the view where it stands while the readout waits for the new run', async () => {
    await until(() => resultsText().includes('clif'), "the readout's CLIF rows")
    expect(resultsText(), 'precondition: the readout has CLIF rows at the press').toContain('clif')
    await switchTo('as-built', true, { byListing: true })
  })
})

describe('a listing switch from a link', () => {
  /**
   * **THE STEP LINE GOES ON SAYING WHERE THE LINK WAS TAKING THE CLIF VIEW UNTIL THE SWAP**: the choice ends the run to
   * the link's CLIF step, which never lands on the other listing's run, but the line it is in stays as it was, so in a
   * narrow view it re-wraps and moves nothing before the view changes. The position is past the loop's
   * first fill, so the link runs the leg to it, and the press is made with the worker's replies kept, while it is still
   * pending. **NO DRAW WRITES THE LINE WITHOUT THE LINK STEP BEFORE THE SWAP, NOT EVEN ONE THE NEXT DRAW REPLACES
   * UNPAINTED**: the shorter line re-wraps, the listing's scroll is written for the box that leaves, and a scroll
   * written away and back does not return to the same fraction of a pixel in a browser that keeps one.
   */
  it("keeps the line saying the link's CLIF step, and the rows where they stand, until the swap", async () => {
    const fill = newestIn(framesOfCompile(ear.heard, 'clif'))
    expect(fill, "precondition: the loop's CLIF fill").toBeGreaterThan(0)
    const step = fill + 30_000
    await open(linkTo(LOOP, { clif: step }))
    await until(() => stepTextOf('clif-0').includes('from the link'), 'the step line saying where the link goes')
    const line = clif().querySelector('.step') as HTMLElement
    const written = [line.textContent ?? '']
    const writes = new MutationObserver((records) => {
      for (const r of records) for (const node of r.addedNodes) written.push(node.textContent ?? '')
    })
    writes.observe(line, { childList: true })
    const { before } = await switchTo('optimized', true, { line: true, hold: true }).finally(() => writes.disconnect())
    expect(before.line, 'precondition: the line said the link step at the press').toContain(
      `going to step ${n(step)} from the link`,
    )
    expect(Number(before.scroll), 'precondition: the listing was scrolled at the press').toBeGreaterThan(0)
    expect(
      written.map((s) => s.includes('from the link')).filter((s, i, all) => s !== all[i - 1]),
      'whether each line written said the link step, in order, a run of the same once',
    ).toEqual([true, false])
  }, 60_000)

  /**
   * **A LISTING CHOSEN WHILE A LINK'S RUN IS IN FLIGHT**, here the one the page showed before the link: the views the link
   * opens keep the old listing across its `compiled` until the first frames of the chosen one, with no loading or
   * `not run` frame between them.
   */
  it("goes straight from the held listing to the listing chosen while a link's run is in flight", async () => {
    const runs = await chooseInCompile('optimized', linkTo(FACT, { clif: 95 }), 'in flight')
    expect(runs, 'what each frame showed, in order, a run of the same once').toEqual([
      'the listing left',
      'the listing chosen',
    ])
  }, 60_000)

  /**
   * **A LISTING CHOSEN AFTER THE LINK'S `compiled` AND BEFORE ITS CLIF LISTING** is asked for at once over the held
   * old listing: the view goes straight from that held listing to the chosen listing at step 0 in one change.
   */
  it("goes straight from the held listing to the listing chosen after the link's compiled", async () => {
    const runs = await chooseInCompile('as-built', linkTo(LOOP, {}, 'optimized'), 'after compiled')
    expect(runs, 'what each frame showed, in order, a run of the same once').toEqual([
      'the listing left',
      'the listing chosen',
    ])
  }, 60_000)
})

describe('a listing switch after ↺', () => {
  const button = (name: string) =>
    clif().querySelector<HTMLButtonElement>(`.controls button[aria-label="${name}"]`) as HTMLButtonElement

  /**
   * **A LISTING CHOSEN BEFORE A REWIND'S FIRST FRAMES IS HELD OVER THE RING ↺ EMPTIED**, and the step line goes on
   * saying the leg records from step 0 until the swap. `⏭` first runs the loop on until the view stands past its first
   * fill, and its second press stops the run, so the history has dropped its start and ↺ rewinds; the worker's replies
   * are kept from the page from just before ↺, so the press lands before the rewind's first frames however long it
   * takes.
   */
  it('keeps the line saying the leg records from step 0 until the swap', async () => {
    await dropStart(clif(), () => startDropped(ear.heard, 'clif'))
    ear.hold()
    const rewound = ear.heard.length
    await userEvent.click(button('back to step 0'), { force: true })
    await until(() => requestsOf(ear.heard.slice(rewound), 'rewind').length > 0, 'the rewind ↺ posts')
    const { before } = await switchTo('optimized', true, { line: true, hold: true })
    expect(before.line, 'precondition: at the press the line said the leg records from step 0').toBe('step 0 …')
  }, 60_000)
})
