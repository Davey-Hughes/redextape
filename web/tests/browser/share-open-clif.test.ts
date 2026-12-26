import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { encodings, fieldWidths } from '../../../pkg/redextape_wasm.js'
import { DEBOUNCE_MS } from '../../src/compile'
import { EXAMPLES } from '../../src/examples'
import { legOfKey } from '../../src/flag-keys'
import type { LayoutNode } from '../../src/layout'
import type { Leg, Listing } from '../../src/protocol'
import { decodeLink, encodeLink, type Positions, type SharePayload } from '../../src/share-link'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import {
  clifChunks,
  clifFilled,
  compileClif,
  hearSessionWorkers,
  LOOP,
  requestsOf,
  viewRequestsOf,
} from './clif-fixture'
import {
  compile,
  framesOfCompile,
  holdTimers,
  host,
  newestIn,
  noticeText,
  resultsText,
  SHELL,
  shareButton,
  shareLinkField,
  shareMenu,
  shareMenuOpen,
  stateIdle,
  stepOfLine,
  stepTextOf,
  toggle,
  until,
} from './harness'

/**
 * **A SHARE LINK OR A STORED WORKSPACE SHOWING A CLIF VIEW OPENS IT AT ITS STEP AND LISTING** (CLIF view design §4
 * *Header*, §6 *The switch*): a link's CLIF position is a step of the run of the listing it names, so the link's first
 * run records that listing and the view lands on the step; a CLIF position and an rxm position past their legs' first
 * fills are run to in turn until both land; the page's own link carries the CLIF view's step and listing; and a stored
 * workspace showing a CLIF view lists and records with no gesture. Heard between the page and its session worker.
 *
 * ONE MOUNT FOR THE LINKS, for the reason `app.test.ts` gives. The stored workspace is a second mount on the store the
 * first wrote, as `clif-switch.test.ts` reloads, and comes last: the first mount still hears `hashchange`.
 */

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''

/** The source beside an rxm view over a CLIF view, or over an asm view. */
const treeWith = (kind: 'clif' | 'asm'): LayoutNode => ({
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
        { kind: 'leaf', id: `${kind}-0`, pane: kind },
      ],
    },
  ],
})

/** A link to `program` in `treeWith(kind)`, with `positions`, run in `listing`. */
const linkTo = (
  program: string,
  positions: Positions,
  listing: Listing = 'as-built',
  kind: 'clif' | 'asm' = 'clif',
): SharePayload => ({
  program,
  language: 'redextape',
  encoding: 'binary',
  workspace: serializeWorkspace({ ...defaultWorkspace('wide'), tree: treeWith(kind), focused: 'source' }),
  positions,
  ...(listing === 'optimized' ? { listing } : {}),
})

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView

/**
 * Mount the app, its first compile settled. **A REMOUNT IS A FRESH `main` ON THE SAME STORE**: a query string gives a
 * new module instance, and `localStorage` is left as the first instance wrote it.
 */
let mounts = 0
async function mount(): Promise<EditorView> {
  const spec = mounts === 0 ? '../../src/main' : `../../src/main?remount=${mounts}`
  mounts += 1
  document.body.innerHTML = SHELL
  const ready: EditorView = await (await import(/* @vite-ignore */ spec)).ready
  await until(stateIdle, 'the first compile')
  return ready
}

/** Paste `link` into the open page, a `hashchange`, and wait until the open is said. */
async function open(link: SharePayload): Promise<void> {
  location.hash = await encodeLink(link)
  await until(() => location.hash === '' && noticeText() === 'opened a shared link', 'the open')
}

beforeAll(async () => {
  ear = hearSessionWorkers()
  await page.viewport(1280, 1600)
  const fragment = await encodeLink(linkTo(FACT, { clif: 95 }, 'optimized'))
  history.replaceState(null, '', `${location.pathname}${location.search}${fragment}`)
  view = await mount()
}, 30_000)

afterAll(() => ear.restore())

const clif = () => host('clif-0') as HTMLElement
/** `pane`'s choice of `listing` on its bar. */
const choice = (pane: HTMLElement, listing: Listing) =>
  pane.querySelector<HTMLButtonElement>(`.view-actions [role="radiogroup"] button[data-value="${listing}"]`)
const checked = (pane: HTMLElement, listing: Listing) => choice(pane, listing)?.getAttribute('aria-checked')
/** The CLIF listing's row about to run, once it is drawn. */
const nextRow = () => clif().querySelector<HTMLElement>('.clif-row.is-next')
/**
 * The newest step of `leaf`'s leg in the frames heard of the newest program, in the epoch of the last of them: its
 * line reads the run's length or no length, not this.
 */
const newestOf = (leaf: string) => {
  const frames = framesOfCompile(ear.heard, leaf.replace(/-\d+$/, '') as Leg)
  const epoch = frames.at(-1)?.epoch
  return newestIn(frames.filter((r) => r.epoch === epoch))
}
/** Whether `leaf`'s step line shows `step`. */
const shows = (leaf: string, step: number) => stepOfLine(stepTextOf(leaf)) === step
/** The `to` of each `run` of `leg` posted since `mark`, an index into what was heard: a link's runs. */
const runsTo = (mark: number, leg: string) =>
  requestsOf(ear.heard.slice(mark), 'run')
    .filter((r) => legOfKey(r.key) === leg)
    .map((r) => r.to)

/**
 * Each `run` posted since `mark` while a run of the link's was still recording, from its `run` to the frames that
 * reach its `to` or say how it stopped, named with the leg running then.
 */
function overlapping(mark: number): string[] {
  const heard = ear.heard.slice(mark)
  const gen = requestsOf(heard, 'compile')[0]?.gen
  const found: string[] = []
  let running: { leg: string; to: number } | null = null
  for (const h of heard) {
    if ('request' in h && h.request.kind === 'run' && h.request.gen === gen && h.request.to !== null) {
      const leg = legOfKey(h.request.key)
      if (running !== null) found.push(`${leg} while ${running.leg} runs`)
      running = { leg, to: h.request.to }
    } else if ('reply' in h && h.reply.kind === 'frames' && h.reply.gen === gen && h.reply.leg === running?.leg) {
      if (h.reply.done !== null || (h.reply.frames.at(-1)?.step ?? -1) >= running.to) running = null
    }
  }
  return found
}

describe('a CLIF view in a link or a stored workspace', () => {
  it('opens a link on a CLIF view at its step and listing', async () => {
    expect(view.state.doc.toString(), "precondition: the link's program").toBe(FACT)
    expect(compileClif(requestsOf(ear.heard, 'compile')[0]), 'the listing the first run carries').toBe('optimized')
    await until(() => shows('clif-0', 95), 'the CLIF view to land on step 95')
    expect(checked(clif(), 'optimized')).toBe('true')
    expect(checked(clif(), 'as-built')).toBe('false')
  })

  /**
   * **A LISTING CHOSEN BEFORE THE LINK'S RUN IS POSTED IS THE ONE THAT RUN RECORDS**, and the link's CLIF step is a
   * step of the run of the listing the link names, so it goes with the choice: the view opens on step 0, where a
   * choice of a listing opens it, and the rxm view still takes its step. The rxm step is read off the run the case
   * before left, and the as-built run's length off this case's own. **THE DEBOUNCE IS HELD UNTIL THE LISTING IS
   * CHOSEN** (`holdTimers`).
   */
  it("a listing chosen before a link's run is posted drops the link's CLIF step and no other", async () => {
    const rxmStep = Math.floor(newestOf('rxm-0') / 2)
    expect(rxmStep, 'precondition: an rxm step past 0').toBeGreaterThan(0)
    const mark = ear.heard.length
    const fire = holdTimers(DEBOUNCE_MS)
    try {
      await open(linkTo(FACT, { rxm: rxmStep, clif: 95 }, 'optimized'))
      await userEvent.click(choice(clif(), 'as-built') as HTMLButtonElement)
      expect(requestsOf(ear.heard.slice(mark), 'compile'), 'precondition: no run is posted before the choice').toEqual(
        [],
      )
    } finally {
      fire()
    }
    // Not by a count of timers: CodeMirror's hover has one of the same delay.
    const request = requestsOf(ear.heard.slice(mark), 'compile')[0]
    expect(request, 'precondition: the debounce was held till here').toBeDefined()
    expect(compileClif(request), 'precondition: the listing was chosen before the compile was posted').toBe('as-built')
    const chunks = () => clifChunks(ear.heard.slice(mark), 0).filter((c) => c.gen === request?.gen)
    await until(() => chunks().some((c) => c.done !== null), "the CLIF leg's recording to stop")
    const last =
      chunks()
        .flatMap((c) => c.frames)
        .at(-1)?.step ?? Number.NaN
    expect(last, "precondition: the as-built run goes past the link's step").toBeGreaterThan(95)
    await until(() => shows('rxm-0', rxmStep), 'the rxm view to land on its step')
    await until(() => newestOf('clif-0') === last, 'the CLIF view to draw its whole run')
    expect(stepTextOf('clif-0')).toMatch(/^step 0\b/)
    expect(stepTextOf('clif-0')).not.toContain('from the link')
    expect(checked(clif(), 'as-built')).toBe('true')
  }, 30_000)

  /** **HELD FROM THE LINK'S `compiled` ON**, so that the view goes before a frame of its run is in. */
  it.each([
    ['CLIF', 'clif', 'optimized'],
    ['asm', 'asm', 'as-built'],
  ] as const)(
    "the %s view hidden on the way to a link's step goes there once it is back, and a link made meanwhile has the step",
    async (_, kind, listing) => {
      const line = () => document.querySelector(`#views [data-kind="${kind}"] .step`)?.textContent ?? ''
      ear.hold()
      await open(linkTo(FACT, { [kind]: 95 }, listing, kind))
      await until(() => ear.kept().some((r) => r.kind === 'compiled'), "the link's compiled")
      await ear.release((r) => r.kind === 'compiled')
      expect(host(`${kind}-0`), 'precondition: the view').not.toBeNull()
      await userEvent.click(toggle(kind))
      expect(host(`${kind}-0`), 'precondition: no view').toBeNull()
      await userEvent.click(shareButton())
      await until(() => shareLinkField().value !== '', 'the link')
      const { value } = shareLinkField()
      shareMenu().hidePopover()
      await userEvent.click(toggle(kind))
      await ear.release()
      await until(() => stepOfLine(line()) === 95, 'the view to land on step 95')
      const made = await decodeLink(value.slice(value.indexOf('#')), encodings() as string[], fieldWidths() as number[])
      expect(made.kind === 'whole' && made.positions).toMatchObject({ [kind]: 95 })
    },
    30_000,
  )

  /**
   * **ONE RUN AT A TIME**: none is posted while another records, from its `run` to the frames that reach its `to` or
   * say how it stopped. The CLIF pass is the run's own recording, which starts at the run's `result`, so the rxm run
   * that `result` asks for records beside it, and the CLIF leg runs once that pass's `result` has come and the rxm run
   * has reached its step. The fills are read off a first open of the same link, with no positions.
   */
  it('a CLIF position and an rxm position past their first fills both land', async () => {
    await open(linkTo(LOOP, {}))
    // THE FIRST FILLS' `result`, THEN THE CLIF PASS'S, which comes after the CLIF leg's own first fill.
    await until(stateIdle, 'the first fills’ result')
    await until(() => resultsText().includes('clif'), "the CLIF pass's result in the readout")
    const fill = { rxm: newestOf('rxm-0'), clif: newestOf('clif-0') }
    const mark = ear.heard.length
    await open(linkTo(LOOP, { rxm: fill.rxm + 1000, clif: fill.clif + 1000 }))
    await until(() => shows('rxm-0', fill.rxm + 1000), 'the rxm view to land')
    await until(() => shows('clif-0', fill.clif + 1000), 'the CLIF view to land')
    expect(runsTo(mark, 'rxm')).toEqual([fill.rxm + 1000])
    expect(runsTo(mark, 'clif')).toEqual([fill.clif + 1000])
    expect(overlapping(mark), 'the runs posted while another recorded').toEqual([])
  }, 60_000)

  /**
   * **WITH NO OTHER LEG RUN, NO `result` BUT THE CLIF PASS'S FOLLOWS THE CLIF LEG'S FRAMES**, so this position lands
   * only if that `result` runs the leg (call 20): the run's own `result` comes before the CLIF stepper exists. The fill
   * is the newest CLIF step of the first open's own run at its CLIF pass's `result`, since the step line holds the
   * case before's history until that run's frames come.
   */
  it("a CLIF position past its first fill lands at the CLIF pass's result", async () => {
    const before = ear.heard.length
    await open(linkTo(LOOP, {}))
    await until(() => requestsOf(ear.heard.slice(before), 'compile').length > 0, "the first open's run")
    const gen = requestsOf(ear.heard.slice(before), 'compile')[0]?.gen
    const ofRun = () => ear.heard.slice(before).filter((h) => 'reply' in h && 'gen' in h.reply && h.reply.gen === gen)
    await until(() => clifFilled(ofRun(), 0), "the CLIF leg's first fill")
    const chunks = clifChunks(ofRun(), 0)
    expect(
      chunks.map((c) => c.done),
      'precondition: the CLIF fill reached its window',
    ).toEqual(chunks.map(() => null))
    const fill = newestIn(chunks)
    const mark = ear.heard.length
    await open(linkTo(LOOP, { clif: fill + 1000 }))
    await until(() => shows('clif-0', fill + 1000), 'the CLIF view to land')
    expect(runsTo(mark, 'rxm'), 'precondition: no other leg ran').toEqual([])
    expect(runsTo(mark, 'clif')).toEqual([fill + 1000])
  }, 60_000)

  it('a link made with a CLIF view open carries its step and listing', async () => {
    expect(checked(clif(), 'as-built'), "precondition: the link's listing").toBe('true')
    // HEARD, SINCE THE VIEW DOES NOT TELL: it names the listing chosen over the steps of the one before until this one's
    // first frames come.
    const chosen = ear.heard.length
    await userEvent.click(choice(clif(), 'optimized') as HTMLButtonElement)
    const asked = () => viewRequestsOf(ear.heard.slice(chosen), 'clif').find((r) => r.kind === 'ensure-leg')
    await until(() => clifFilled(ear.heard.slice(chosen), asked()?.epoch ?? -1), "the optimized listing's first fill")
    expect(checked(clif(), 'optimized')).toBe('true')
    expect(newestOf('clif-0'), 'precondition: 40 steps to take').toBeGreaterThanOrEqual(40)
    const forward = clif().querySelector<HTMLButtonElement>('.controls button[aria-label="one step forward"]')
    for (let step = 0; step < 40; step++) await userEvent.click(forward as HTMLButtonElement)
    expect(stepTextOf('clif-0')).toMatch(/^step 40\b/)
    await userEvent.click(shareButton())
    expect(shareMenuOpen()).toBe(true)
    await until(() => shareLinkField().value !== '', 'the link')
    const value = shareLinkField().value
    const opened = await decodeLink(value.slice(value.indexOf('#')), encodings() as string[], fieldWidths() as number[])
    shareMenu().hidePopover()
    expect(opened.kind === 'whole' && opened.positions.clif).toBe(40)
    expect(opened.kind === 'whole' && opened.listing).toBe('optimized')
  }, 30_000)

  /**
   * **`fact.rxt` STORED**, which records in a moment, so the CLIF pass that follows the run's `result` is soon reached.
   */
  it('a stored workspace with a CLIF view lists and records at start', async () => {
    await compile(view, FACT)
    const mark = ear.heard.length
    view = await mount()
    expect(compileClif(requestsOf(ear.heard.slice(mark), 'compile')[0]), 'precondition: the stored listing').toBe(
      'optimized',
    )
    await until(() => nextRow() !== null, 'the CLIF listing to draw the row about to run')
    const row = (nextRow() as HTMLElement).getBoundingClientRect()
    const box = clif().getBoundingClientRect()
    expect(row.height).toBeGreaterThan(0)
    expect(row.top >= box.top && row.bottom <= box.bottom, 'the row about to run inside the view').toBe(true)
    // It would be inside a listing left at its top too, so its place alone does not tell that the listing went to it.
    expect(clif().querySelector('.clif-listing')?.scrollTop, 'the listing scrolled to it').toBeGreaterThan(0)
    await until(() => /^step 0 of [1-9]/.test(stepTextOf('clif-0')), 'the CLIF view to record')
  }, 30_000)
})
