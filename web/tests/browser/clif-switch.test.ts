import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { DEBOUNCE_MS } from '../../src/compile'
import { EXAMPLES } from '../../src/examples'
import { defaultClifKey } from '../../src/flag-keys'
import type { Listing } from '../../src/protocol'
import {
  clifChunks,
  clifFilled,
  compileClif,
  hearSessionWorkers,
  LOOP,
  requestsOf,
  sleep,
  viewRequestsOf,
} from './clif-fixture'
import {
  chooseListing,
  examplesButton,
  frames,
  host,
  listingChoice,
  listingShown,
  noticeText,
  PREFIX,
  SHELL,
  stateIdle,
  undoButton,
  until,
} from './harness'

/**
 * **THE LISTING CHOSEN IN A CLIF VIEW'S `⋯`** (CLIF view design §4 and §6, *The switch*): heard between the page and
 * its session worker, a choice re-records the CLIF leg alone from step 0, a view split off starts with it, it is stored
 * with the view, and a switch while the leg records keeps nothing of the listing it leaves. Each listing fact is
 * `fact.rxt`'s as the CLIF probe read it, but for `loop1000000`'s optimized row count.
 */

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''

/** Each choice's title, which says what the listing is. */
const HINTS: { readonly [L in Listing]: string } = {
  'as-built': "redextape's lowering, before Cranelift's passes",
  optimized: "Cranelift's output after its passes, the same for every target",
}

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView

/**
 * Mount the app, its first compile settled. **A RELOAD IS A FRESH `main` ON THE SAME STORE**: a query string gives a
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

beforeAll(async () => {
  ear = hearSessionWorkers()
  await page.viewport(1280, 1600)
  view = await mount()
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: FACT } })
  await until(() => !stateIdle(), 'the compile to start')
  await until(stateIdle, 'the compile to finish')
  await userEvent.keyboard(PREFIX)
  await userEvent.keyboard('5')
  await until(() => host('clif-0') !== null, 'the view keys and 5 to show a CLIF view')
  await until(() => /^step 0 of \d/.test(stepOf(clif())), 'the CLIF view to record its run')
  await until(() => rowAt(clif(), 9) !== null, 'the CLIF listing to draw')
}, 30_000)

afterAll(() => ear.restore())

const clif = (leaf = 'clif-0') => host(leaf) as HTMLElement
const stepOf = (pane: HTMLElement) => pane.querySelector('.step')?.textContent ?? ''
/** The CLIF views on the page, in the order the page holds them. */
const clifViews = () => [...document.querySelectorAll<HTMLElement>('#views [data-kind="clif"]')]
/** Choose `listing` in `clif-0`, for a case that waits for the run by what it hears or sees. */
const choose = (listing: Listing) => chooseListing(listing, { wait: false })
/** The CLIF listing's drawn row `row`, by its 0-based index in the listing. */
const rowAt = (pane: HTMLElement, row: number) =>
  pane.querySelector<HTMLElement>(`.clif-row[aria-rowindex="${row + 1}"]`)
const textOf = (row: HTMLElement | null) => row?.querySelector('.clif-cell')?.textContent ?? ''
const rowCount = (pane: HTMLElement) => pane.querySelector('.clif-listing')?.getAttribute('aria-rowcount')

/** The CLIF leg's `ensure-leg` requests posted since `mark`, an index into what was heard. */
const clifAsked = (mark: number) => viewRequestsOf(ear.heard.slice(mark), 'clif').filter((r) => r.kind === 'ensure-leg')
/** The CLIF leg's next `ensure-leg` posted since `mark`, once there is one. */
async function nextClif(mark: number, what: string) {
  await until(() => clifAsked(mark).length > 0, what)
  return clifAsked(mark)[0] as NonNullable<ReturnType<typeof clifAsked>[number]>
}

/** Split `leaf` into another view of it through its `⋯` menu, pressed as a user presses. */
async function splitSame(leaf: string): Promise<void> {
  const more = clif(leaf).querySelector<HTMLButtonElement>('button.view-more') as HTMLButtonElement
  await userEvent.click(more)
  const menu = document.getElementById(more.getAttribute('aria-controls') ?? '') as HTMLElement
  await userEvent.click(menu.querySelector('button.view-split[data-dir="row"]') as HTMLElement)
  await userEvent.click(menu.querySelector('.view-menu-kinds button[data-same]') as HTMLElement)
}

describe('the listing switch', () => {
  it('switches the listing without a recompile', async () => {
    expect(listingShown(), 'precondition: the view opens as built').toBe('as-built')
    expect(textOf(rowAt(clif(), 9)).endsWith('v1 = iconst.i64 0'), 'precondition: row 9 as built').toBe(true)
    const mark = ear.heard.length
    await choose('optimized')
    await until(
      () => /^step 0 of \d/.test(stepOf(clif())) && textOf(rowAt(clif(), 9)).endsWith('jump block1'),
      'the CLIF view to show the optimized listing at step 0',
    )
    // PAST THE DEBOUNCE A RECOMPILE WOULD POST ITS RUN AFTER.
    await sleep(DEBOUNCE_MS * 2)
    expect(requestsOf(ear.heard.slice(mark), 'compile'), 'the runs posted since the press').toEqual([])
    const asked = clifAsked(mark)
    expect(asked.map((r) => r.listing)).toEqual(['optimized'])
    await until(
      () => clifFilled(ear.heard.slice(mark), asked[0]?.epoch ?? -1, asked[0]?.key),
      "the optimized listing's recording",
    )
    expect(stepOf(clif())).toMatch(/^step 0 of \d/)
    expect(textOf(rowAt(clif(), 9)).endsWith('jump block1')).toBe(true)
    expect(listingShown()).toBe('optimized')
    expect(listingChoice('as-built').title).toBe(HINTS['as-built'])
    expect(listingChoice('optimized').title).toBe(HINTS.optimized)
  })

  it('a CLIF view split off starts with the listing of the one it came from', async () => {
    await splitSame('clif-0')
    await until(() => clifViews().length === 2, 'a second CLIF view')
    const second = clifViews().find((v) => v !== clif()) as HTMLElement
    expect(listingShown(second.dataset.leaf)).toBe('optimized')
    await userEvent.click(second.querySelector('.view-close') as HTMLElement)
    await until(() => clifViews().length === 1, 'the second CLIF view closed')
  })

  it('the choice outlives a reload', async () => {
    const mark = ear.heard.length
    view = await mount()
    await until(() => host('clif-0') !== null, 'the CLIF view the workspace kept')
    expect(listingShown()).toBe('optimized')
    expect(compileClif(requestsOf(ear.heard.slice(mark), 'compile')[0])).toBe('optimized')
  })

  it('a switch while recording keeps nothing of the old listing', async () => {
    await choose('as-built')
    expect(listingShown()).toBe('as-built')
    const typed = ear.heard.length
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: LOOP } })
    await until(() => requestsOf(ear.heard.slice(typed), 'compile').length > 0, "the loop's run")
    expect(
      compileClif(requestsOf(ear.heard.slice(typed), 'compile')[0]),
      'precondition: the run records as built',
    ).toBe('as-built')
    await until(() => clifChunks(ear.heard.slice(typed), 0).length > 0, "the first CLIF chunk of the loop's run")
    const pressed = ear.heard.length
    await choose('optimized')
    const asked = await nextClif(pressed, 'the clif request the press posts')
    expect(asked.listing).toBe('optimized')
    await until(() => rowCount(clif()) === '98', 'the optimized listing to take the view')
    expect(
      clifChunks(ear.heard.slice(pressed), 0, defaultClifKey('as-built')).length,
      'precondition: a chunk of the listing as built came after the press',
    ).toBeGreaterThan(0)
    await frames()
    // THE STEP LINE COUNTS THE FRAMES THE RING HOLDS, SO IT READS `step 0` WHATEVER FRAME CAME FIRST: the row about to
    // run tells the optimized listing's step 0, its `jump block1` at `aria-rowindex` 8, from a frame of the run as
    // built, which stands in the loop's body.
    const next = clif().querySelector<HTMLElement>('.clif-row.is-next')
    expect(next?.getAttribute('aria-rowindex'), 'the row about to run').toBe('8')
    expect(textOf(next).endsWith('jump block1')).toBe(true)
    expect(stepOf(clif())).toMatch(/^step 0\b/)
  }, 60_000)

  /**
   * **A PICK'S UNDO GOES AT A LISTING CHOSEN**, as at a width chosen: it would take away the program the choice is for.
   */
  it('withdraws a picked example’s undo', async () => {
    await userEvent.click(examplesButton())
    await userEvent.click(document.querySelector('#examples-menu button[data-example="fact"]') as HTMLElement)
    expect(undoButton()?.textContent).toBe('undo')
    await until(stateIdle, 'the example’s compile')
    expect(listingShown(), 'precondition: the pick keeps the listing').toBe('optimized')
    await choose('as-built')
    expect(listingShown(), 'precondition: the press chose as built').toBe('as-built')
    expect(undoButton()).toBeNull()
    expect(noticeText()).toBe('')
  })
})
