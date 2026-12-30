import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { encodings } from '../../../pkg/redextape_wasm.js'
import { DEFAULT_ENCODING } from '../../src/examples'
import { History } from '../../src/history'
import type { RunReply } from '../../src/protocol'
import { SessionClient } from '../../src/session-client'
import { setIn } from '../../src/view-flags'
import { hearSessionWorkers } from './clif-fixture'
import {
  chooseEncoding,
  compile,
  controlName,
  encodingChoices,
  encodingGroups,
  encodingShown,
  enterWidth,
  everyFrame,
  frames,
  framesOfCompile,
  lineOf,
  menuChoice,
  menuGroups,
  moreOf,
  paneOrThrow,
  pickPreset,
  pressTab,
  SHELL,
  segments,
  settled,
  settledFocus,
  splitSame,
  stateIdle,
  stepTextOf,
  storedLayout,
  tmLeaves,
  until,
  viewMenu,
} from './harness'

/**
 * **A TM VIEW'S ENCODING, IN ITS `⋯`**. Each TM view's menu carries a group of choices, which sets the encoding on that
 * view's flags line: a choice runs that view alone again, and is stored for a reload. Driven by real gestures, because
 * a synthetic event is not one. The page opens on the program `setup.ts` stores, under `unary`. ONE MOUNT FOR THE
 * FILE, for the reason `app.test.ts` gives.
 */

/** `9 + 9`: a TM run whose length differs under each encoding. */
const SUM = 'let a = 9; let b = 9; a + b'

/**
 * A short loop on values near the most unary's widest field holds. Under `unary`, whose steps grow with the values, its
 * TM run is far longer than its first fill, so the run replaced has not ended. Under `binary` it ends within one, so the
 * replies its case leaves kept are few, which the `release` after the case hands on a task at a time.
 */
const LOOP = 'let mut i = 20; while i < 30 { i = i + 1; } i'

/** The TM leg's segment of the results strip. */
const tmSegment = () => segments()[2] ?? ''
/** The encoding a reload would restore. */
const storedEncoding = (): string => setIn(lineOf() ?? '', 'encoding')

let view: EditorView
let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  await page.viewport(1280, 800)
  document.body.innerHTML = SHELL
  ear = hearSessionWorkers()
  view = await (await import('../../src/main')).ready
  await until(() => stateIdle() && segments().length > 0, 'the first compile')
  await settled(view, SUM)
})

afterAll(() => ear.restore())

/** The leaf's own pane, and not its tab: on the Stage the tab strip, which carries the leaf too, comes first. */
const drawn = (leaf: string) => document.querySelector<HTMLElement>(`.pane[data-leaf="${leaf}"]`)

/**
 * **EVERY CASE STARTS IN EXPLORER, WITH ONE TM VIEW, UNDER `unary`**, so one that failed before it put those back fails
 * alone, and the case after it does not fail for what it was left on.
 */
beforeEach(async () => {
  if (document.querySelector('#views [role="tab"]') !== null) pickPreset('explorer')
  await until(() => encodingGroups().length > 0, 'a TM view on the page')
  for (const leaf of tmLeaves().slice(1))
    await userEvent.click(drawn(leaf)?.querySelector('.view-close') as HTMLElement)
  await until(() => tmLeaves().length === 1, 'one TM view')
  await chooseEncoding('unary')
})

/**
 * **EVERY CASE ENDS WITH ITS `⋯` MENU SHUT**, so a case that fails with a menu open fails alone, and the case after it
 * does not time out waiting for a menu to open. **NOR WITH THE WORKER'S REPLIES KEPT FROM THE PAGE**, which it would wait
 * for.
 */
afterEach(async () => {
  await ear.release()
  vi.restoreAllMocks()
  for (const menu of document.querySelectorAll<HTMLElement>('.view-menu:popover-open')) menu.hidePopover()
})

/** The choice `name` of the encoding group in `pane`'s `⋯` menu. */
const choiceIn = (pane: HTMLElement, name: string): HTMLButtonElement => {
  const choice = menuChoice('encoding', name, viewMenu(pane))
  if (choice === null) throw new Error(`no ${name} choice in ${pane.dataset.leaf}'s ⋯`)
  return choice
}

describe('the TM view’s encoding group', () => {
  it('offers the encodings the wasm module lists, with the view’s pressed', () => {
    expect(encodingChoices()).toEqual(encodings())
    expect(encodingShown()).toBe('unary')
  })

  it('runs its view at a choice, stores it for a reload, and leaves another TM view as it is', async () => {
    const before = tmSegment()
    splitSame('tm-0', 'row')
    await until(() => tmLeaves().length === 2, 'a second TM view')
    const second = tmLeaves().find((leaf) => leaf !== 'tm-0') as string
    expect(encodingShown(), 'a new view starts at the encoding it was split at').toBe('unary')
    await chooseEncoding('binary', { leaf: second })
    const pressed = (leaf: string) => choiceIn(paneOrThrow(leaf), 'binary').getAttribute('aria-pressed')
    expect(['tm-0', second].map(pressed)).toEqual(['false', 'true'])
    const runs = segments().filter((s) => s.startsWith('TM'))
    expect(runs).toHaveLength(2)
    expect(runs[0]?.replace(' (--encoding unary)', '')).toBe(before)
    const lines = storedLayout<{ flags: Record<string, { line: string }> }>().flags
    expect(['tm-0', second].map((leaf) => setIn(lines[leaf]?.line ?? '', 'encoding'))).toEqual(['unary', 'binary'])
  })

  /** The window is one whose room below `⋯` is less than the menu, which scrolls to the choice. */
  it('keeps the menu open where it was scrolled to, with focus on the choice', async () => {
    const pane = paneOrThrow(tmLeaves()[0] as string)
    const menu = viewMenu(pane)
    await userEvent.click(moreOf(pane))
    await until(() => menu.matches(':popover-open'), 'the menu to open')
    const binary = choiceIn(pane, 'binary')
    expect(menu.scrollHeight, 'precondition: the menu scrolls').toBeGreaterThan(menu.clientHeight)
    const box = menu.getBoundingClientRect()
    await userEvent.click(binary)
    await frames()
    expect(menu.scrollTop, 'still scrolled').toBeGreaterThan(0)
    expect(menu.getBoundingClientRect()).toEqual(box)
    expect(menu.matches(':popover-open'), 'the menu stays open').toBe(true)
    expect(document.activeElement).toBe(binary)
    expect(binary.getAttribute('aria-pressed')).toBe('true')
  })

  /**
   * A width is one more row, which a symbolic machine does not have. ON THE STAGE, where the menu has no room above it.
   * The worker's replies are kept, as the settings of the machine drawn leave the menu with it and make it shorter.
   */
  it('keeps the menu where it was scrolled to once a choice has made it too tall for the window', async () => {
    onTestFinished(() => page.viewport(1280, 800))
    await chooseEncoding('symbolic')
    pickPreset('stage')
    await pressTab('tm-0')
    await until(() => drawn('tm-0') !== null, 'the TM view on the Stage')
    const pane = drawn('tm-0') as HTMLElement
    const menu = viewMenu(pane)
    await userEvent.click(moreOf(pane))
    await until(() => menu.matches(':popover-open'), 'the menu to open')
    await page.viewport(1280, Math.ceil(menu.getBoundingClientRect().bottom) + 12)
    await frames()
    expect(menu.scrollHeight, 'precondition: the menu fits').toBe(menu.clientHeight)
    ear.hold()
    await userEvent.click(choiceIn(pane, 'binary'))
    await frames()
    expect(menu.scrollHeight, 'precondition: the menu scrolls').toBeGreaterThan(menu.clientHeight)
    menu.scrollTop = menu.scrollHeight
    const at = menu.scrollTop
    await userEvent.click(choiceIn(pane, 'unary'))
    await frames()
    expect([at > 0, menu.scrollTop]).toEqual([true, at])
    expect(choiceIn(pane, 'unary').getAttribute('aria-pressed')).toBe('true')
  })

  /**
   * **A CHOICE GIVES THE TM LEG ANOTHER KEY, AND THE LEG UNDER THE OLD ONE LEAVES THE PAGE**, where a player that still
   * held it would step it, and wait at the end of its recording, for good.
   */
  it('stops the run it replaces while that plays, and plays the new one', async () => {
    const pane = paneOrThrow('tm-0')
    const play = pane.querySelector<HTMLButtonElement>('.controls button.play') as HTMLButtonElement
    const speed = pane.querySelector<HTMLSelectElement>('.controls select.speed') as HTMLSelectElement
    const was = speed.value
    await compile(view, LOOP)
    const recorded = framesOfCompile(ear.heard, 'tm').map((r) => r.done)
    expect(recorded.length, 'precondition: the TM leg recorded').toBeGreaterThan(0)
    expect(new Set(recorded), 'precondition: a run that has not ended').toEqual(new Set([null]))
    onTestFinished(async () => {
      await userEvent.selectOptions(speed, was)
    })
    await userEvent.selectOptions(speed, '250')

    const stepped = vi.spyOn(History.prototype, 'forward')
    await userEvent.click(play)
    await until(() => stepped.mock.contexts.length > 0, 'the run to play')
    const [old] = stepped.mock.contexts
    const answer = () => ear.kept().find((r) => r.kind === 'leg-ready')
    // KEPT FROM THE PAGE, so that the old run's play can be read before the view leaves it.
    ear.hold()
    await chooseEncoding('binary', { wait: false })
    await until(() => answer() !== undefined, 'the worker to answer the choice')
    expect(controlName(play), 'precondition: the run still plays while the choice is run').toBe('pause')
    // THE NEW RUN'S FIRST FRAMES ALONE: the case needs no more of its recording, which a slow page takes seconds to be
    // handed. By its key, so that no other run's frames can end the release.
    const chosen = answer()?.key
    const itsFrames = (r: RunReply) => r.kind === 'frames' && r.key === chosen
    await until(() => ear.kept().some(itsFrames), 'the new run’s first frames')
    await ear.release(itsFrames)
    await until(() => !stepped.mock.contexts.slice(-1).includes(old), 'the new run to play')
    stepped.mockClear()
    for (let i = 0; i < 5; i += 1) await frames()
    expect(stepped.mock.contexts.includes(old), 'the run replaced, stepped on').toBe(false)
    expect(stepped.mock.contexts.length, 'the new run’s steps').toBeGreaterThan(0)
    expect(controlName(play)).toBe('pause')
    await userEvent.click(play)
  })

  /** The run replaced stays as it is until the one chosen has a step to show. */
  it.each([
    ['encoding', () => chooseEncoding('binary'), () => chooseEncoding('unary')],
    ['width', () => enterWidth('64'), () => enterWidth('auto')],
  ] as const)('goes from one %s to the other and back with nothing between the two runs', async (_, there, back) => {
    await settled(view, SUM)
    for (const choose of [there, back]) {
      const was = stepTextOf('tm-0')
      const watch = everyFrame(() => stepTextOf('tm-0'))
      await frames()
      await choose()
      await frames()
      watch.stop()
      const texts = watch.seen.filter((s, i) => s !== watch.seen[i - 1])
      expect(texts).toEqual([...new Set([was, stepTextOf('tm-0')])])
    }
  })

  /**
   * **NOTHING IS DRAWN BETWEEN THE RUN REPLACED AND THE ONE CHOSEN**: with no step to come, `▶` would hand the focus
   * on.
   */
  it('leaves the focus on ▶ as the run chosen takes the view', async () => {
    await settled(view, SUM)
    const forward = paneOrThrow('tm-0').querySelector(
      '.controls button[aria-label="one step forward"]',
    ) as HTMLButtonElement
    const was = tmSegment()
    ear.hold()
    await chooseEncoding('binary', { wait: false })
    await until(() => ear.kept().some((r) => r.kind === 'leg-ready'), 'the worker to answer the choice')
    forward.focus()
    expect(await settledFocus(), 'precondition: ▶ on in the run replaced').toBe('one step forward')
    await ear.release()
    await until(() => tmSegment() !== was && / of [\d,]+$/.test(stepTextOf('tm-0')), 'the run under binary')
    expect(await settledFocus()).toBe('one step forward')
  })

  it('goes to the default’s run at a second press of the choice, and runs nothing where the default is then pressed', async () => {
    const pane = paneOrThrow('tm-0')
    await userEvent.click(moreOf(pane))
    await userEvent.click(choiceIn(pane, 'unary'))
    expect([encodingShown(), storedEncoding()]).toEqual([DEFAULT_ENCODING, ''])
    await until(() => /^TM 18 · [\d,]+ transitions$/.test(tmSegment()), 'the run under the default')
    const [supersede, ensure] = [
      vi.spyOn(SessionClient.prototype, 'supersede'),
      vi.spyOn(SessionClient.prototype, 'ensureLeg'),
    ]
    await userEvent.click(choiceIn(pane, DEFAULT_ENCODING))
    expect(storedEncoding()).toBe(DEFAULT_ENCODING)
    await frames()
    expect([supersede.mock.calls.length, ensure.mock.calls.length]).toEqual([0, 0])
  })

  it('is in the ⋯ of a TM view on the Stage', async () => {
    pickPreset('stage')
    await pressTab('tm-0')
    await until(() => drawn('tm-0') !== null, 'the TM view on the Stage')
    const pane = drawn('tm-0') as HTMLElement
    expect(moreOf(pane), 'the Stage view has ⋯').not.toBeNull()
    expect(menuGroups('encoding', viewMenu(pane))).toHaveLength(1)
    expect(encodingShown()).toBe('unary')
    pickPreset('explorer')
  })

  it('is one view’s alone on the Stage too, where the other TM view is behind another tab', async () => {
    splitSame('tm-0', 'row')
    await until(() => tmLeaves().length === 2, 'two TM views')
    const second = tmLeaves().find((leaf) => leaf !== 'tm-0') as string
    pickPreset('stage')
    await pressTab(second)
    await until(() => drawn(second) !== null, 'the second TM view on the Stage')
    expect(drawn('tm-0')?.getClientRects().length ?? 0, 'precondition: the first TM view is not drawn').toBe(0)
    const pane = drawn(second) as HTMLElement
    await userEvent.click(moreOf(pane))
    await until(() => viewMenu(pane).matches(':popover-open'), 'the menu to open')
    await userEvent.click(choiceIn(pane, 'binary'))
    expect(choiceIn(pane, 'binary').getAttribute('aria-pressed')).toBe('true')
    await userEvent.keyboard('{Escape}')
    await pressTab('tm-0')
    await until(() => (drawn('tm-0')?.getClientRects().length ?? 0) > 0, 'the first TM view on the Stage')
    expect(choiceIn(drawn('tm-0') as HTMLElement, 'unary').getAttribute('aria-pressed')).toBe('true')
    expect(choiceIn(drawn('tm-0') as HTMLElement, 'binary').getAttribute('aria-pressed')).toBe('false')
  })
})
