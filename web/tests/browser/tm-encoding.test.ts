import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { encodings, fieldWidths } from '../../../pkg/redextape_wasm.js'
import { History } from '../../src/history'
import { PROGRAM_STORAGE_KEY, parseProgram } from '../../src/program-store'
import { SessionClient } from '../../src/session-client'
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
  tmLeaves,
  until,
  viewMenu,
} from './harness'

/**
 * **THE PROGRAM'S ENCODING, IN EVERY TM VIEW'S `⋯`** (Plan 7 part 6a spec §4.5's note of 2026-11-30). Each TM view's
 * `⋯` menu carries a group of choices, the program's one encoding, which a choice recompiles, stores for a reload, and
 * shows in every TM view at once. Driven by real gestures, because a synthetic event is not one. The page opens on the
 * program `setup.ts` stores, under `unary`. ONE MOUNT FOR THE FILE, for the reason `app.test.ts` gives.
 */

/** `9 + 9`: a TM run whose length differs under each encoding. */
const SUM = 'let a = 9; let b = 9; a + b'

/** Two loops, one in the other: a TM run far longer than its first fill, whose values unary's widest field holds. */
const LOOPS = 'let mut i = 0; let mut j = 0; while i < 30 { j = 0; while j < 30 { j = j + 1; } i = i + 1; } i'

/** The TM leg's segment of the results strip. */
const tmSegment = () => segments()[2] ?? ''
/** The encoding a reload would restore. */
const storedEncoding = (): string | undefined => {
  const stored = localStorage.getItem(PROGRAM_STORAGE_KEY)
  return parseProgram(stored, encodings() as string[], fieldWidths() as number[])?.encoding
}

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

/**
 * **EVERY CASE STARTS IN EXPLORER, UNDER `unary`**, so one that failed before it chose back fails alone, and the case
 * after it does not fail for the encoding it was left on.
 */
beforeEach(async () => {
  if (document.querySelector('#views [role="tab"]') !== null) pickPreset('explorer')
  await until(() => encodingGroups().length > 0, 'a TM view on the page')
  if (encodingShown() !== 'unary') {
    await chooseEncoding('unary')
    await until(() => stateIdle() && encodingShown() === 'unary', 'the compile under unary')
  }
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
  const choice = viewMenu(pane).querySelector<HTMLButtonElement>(
    `.view-menu-group[aria-label="encoding"] [role="radio"][data-value="${name}"]`,
  )
  if (choice === null) throw new Error(`no ${name} choice in ${pane.dataset.leaf}'s ⋯`)
  return choice
}

describe('the TM view’s encoding group', () => {
  it('offers the encodings the wasm module lists, with the program’s checked', () => {
    expect(encodingChoices()).toEqual(encodings())
    expect(encodingShown()).toBe('unary')
  })

  /**
   * **THE VISIBLE WORD IS THE NAME; WHAT THE GROUP SETS, THAT EVERY TM VIEW SHARES IT AND THAT A CHOICE RECOMPILES, IS
   * DESCRIBED ONLY TO A SCREEN READER** (spec §4.5's note of 2026-12-05), as the width box says what it sets. No
   * encoding is named in it: the choices come from the wasm module.
   */
  it('names the group encoding and describes what a choice in it sets', async () => {
    // OPEN, as a reader meets it: a group in a closed popover is hidden, and a hidden element has no accessible name.
    const pane = paneOrThrow(tmLeaves()[0] as string)
    const menu = viewMenu(pane)
    await userEvent.click(moreOf(pane))
    await until(() => menu.matches(':popover-open'), 'the menu to open')
    const group = menu.querySelector<HTMLElement>('.view-menu-group[aria-label="encoding"]')
    expect(group, 'precondition: the TM view’s encoding group').not.toBeNull()
    expect(group).toHaveAccessibleName('encoding')
    expect(group).toHaveAccessibleDescription(
      'number encoding for the program’s TM, shared by every TM view; a choice recompiles the program',
    )
    await userEvent.keyboard('{Escape}')
  })

  it('recompiles at a choice, stores it for a reload, and every TM view shows it', async () => {
    const before = tmSegment()
    await chooseEncoding('binary')
    await until(stateIdle, 'the compile under binary')
    expect(encodingShown()).toBe('binary')
    expect(tmSegment(), 'the TM ran again, under binary').not.toBe(before)
    expect(storedEncoding()).toBe('binary')
    splitSame(tmLeaves()[0] as string, 'row')
    await until(() => tmLeaves().length === 2, 'a second TM view')
    expect(encodingGroups()).toHaveLength(2)
    expect(encodingShown(), 'the new view shows the program’s encoding').toBe('binary')
    await chooseEncoding('unary')
    await until(stateIdle, 'the compile under unary')
    expect(encodingShown(), 'both views moved to unary').toBe('unary')
    expect(tmSegment()).toBe(before)
    expect(storedEncoding()).toBe('unary')
  })

  it('keeps the menu open with focus on the choice', async () => {
    const pane = paneOrThrow(tmLeaves()[0] as string)
    const menu = viewMenu(pane)
    await userEvent.click(moreOf(pane))
    await until(() => menu.matches(':popover-open'), 'the menu to open')
    const binary = menu.querySelector<HTMLButtonElement>(
      '.view-menu-group[aria-label="encoding"] [role="radio"][data-value="binary"]',
    )
    if (binary === null) throw new Error('no binary choice')
    await userEvent.click(binary)
    expect(menu.matches(':popover-open'), 'the menu stays open').toBe(true)
    expect(document.activeElement).toBe(binary)
    expect(binary.getAttribute('aria-checked')).toBe('true')
    await userEvent.keyboard('{Escape}')
    await until(stateIdle, 'the compile under binary')
    await chooseEncoding('unary')
    await until(stateIdle, 'the compile under unary')
  })

  /**
   * **A CHOICE GIVES THE TM LEG ANOTHER KEY, AND THE LEG UNDER THE OLD ONE LEAVES THE PAGE**, where a player that still
   * held it would step it, and wait at the end of its recording, for good. The run the choice makes opens paused.
   */
  it('stops the run it replaces while that plays, and opens the new one paused at step 0', async () => {
    const pane = paneOrThrow('tm-0')
    const play = pane.querySelector<HTMLButtonElement>('.controls button.play') as HTMLButtonElement
    const speed = pane.querySelector<HTMLSelectElement>('.controls select.speed') as HTMLSelectElement
    const was = speed.value
    await compile(view, LOOPS)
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
    // THE NEW RUN'S `compiled` STOPS THE OLD ONE'S PLAY, so it is kept from the page until that play has been read.
    ear.hold()
    await chooseEncoding('binary')
    await until(() => ear.kept().some((r) => r.kind === 'compiled'), 'the worker to answer the choice')
    expect(controlName(play), 'precondition: the run still plays while the choice compiles').toBe('pause')
    await ear.release()
    await until(stateIdle, 'the compile under binary')
    stepped.mockClear()
    for (let i = 0; i < 5; i += 1) await frames()
    expect(stepped.mock.contexts.includes(old), 'the run replaced, stepped on').toBe(false)
    expect({ play: controlName(play), step: stepTextOf('tm-0') }, 'the new run').toEqual({
      play: 'play',
      step: expect.stringMatching(/^step 0 of /),
    })
  })

  /** The run replaced stays, saying that it is recompiling, until the one chosen has a step to show. */
  it.each([
    ['encoding', () => chooseEncoding('binary'), () => chooseEncoding('unary')],
    ['width', () => enterWidth('64'), () => enterWidth('auto')],
  ] as const)('goes from one %s to the other and back with nothing between the two runs', async (_, there, back) => {
    await settled(view, SUM)
    for (const choose of [there, back]) {
      const [was, counted] = [stepTextOf('tm-0'), tmSegment()]
      const watch = everyFrame(() => stepTextOf('tm-0'))
      await frames()
      await choose()
      await until(() => stateIdle() && tmSegment() !== counted, 'the run chosen')
      await frames()
      watch.stop()
      const texts = watch.seen.filter((s, i) => s !== watch.seen[i - 1])
      expect(texts).toEqual([was, `${was} — recompiling`, stepTextOf('tm-0')])
    }
  })

  /**
   * The answer to the choice empties the run replaced before the view goes to the one chosen. **NOTHING IS DRAWN BETWEEN
   * THE TWO**: with no step to come, `▶` would hand the focus on.
   */
  it('leaves the focus on ▶ as the run chosen takes the view', async () => {
    await settled(view, SUM)
    const forward = paneOrThrow('tm-0').querySelector(
      '.controls button[aria-label="one step forward"]',
    ) as HTMLButtonElement
    ear.hold()
    await chooseEncoding('binary')
    await until(() => ear.kept().some((r) => r.kind === 'compiled'), 'the worker to answer the choice')
    forward.focus()
    expect(await settledFocus(), 'precondition: ▶ on in the run replaced').toBe('one step forward')
    await ear.release()
    await until(() => stateIdle() && / of [\d,]+$/.test(stepTextOf('tm-0')), 'the run under binary')
    expect(await settledFocus()).toBe('one step forward')
  })

  it('does nothing at the encoding already in force', async () => {
    const supersede = vi.spyOn(SessionClient.prototype, 'supersede')
    await chooseEncoding(encodingShown())
    expect(supersede).not.toHaveBeenCalled()
    expect(stateIdle()).toBe(true)
  })

  it('is in the ⋯ of a TM view on the Stage', async () => {
    pickPreset('stage')
    await pressTab('tm-0')
    await until(() => document.querySelector('.pane[data-leaf="tm-0"]') !== null, 'the TM view on the Stage')
    // THE VIEW'S OWN PANE, NOT ITS TAB: on the Stage the tab strip, which carries the leaf too, comes first.
    const pane = document.querySelector<HTMLElement>('.pane[data-leaf="tm-0"]') as HTMLElement
    expect(moreOf(pane), 'the Stage view has ⋯').not.toBeNull()
    expect(viewMenu(pane).querySelector('.view-menu-group[aria-label="encoding"]')).not.toBeNull()
    expect(encodingShown()).toBe('unary')
    pickPreset('explorer')
  })

  /**
   * **AN ARROW KEY CHOOSES AS IT MOVES**, the radio pattern (`view-header.ts`'s `radioGroup`): the choice the focus
   * lands on is the program's encoding at once, compiled and stored, and the menu stays open.
   */
  it('chooses with an arrow key, which recompiles and keeps the menu open', async () => {
    const before = tmSegment()
    const pane = paneOrThrow(tmLeaves()[0] as string)
    const menu = viewMenu(pane)
    await userEvent.click(moreOf(pane))
    await until(() => menu.matches(':popover-open'), 'the menu to open')
    choiceIn(pane, 'unary').focus()
    await userEvent.keyboard('{ArrowRight}')
    expect(document.activeElement, 'the focus moved to the next choice').toBe(choiceIn(pane, 'binary'))
    expect(choiceIn(pane, 'binary').getAttribute('aria-checked')).toBe('true')
    expect(menu.matches(':popover-open'), 'the menu stays open').toBe(true)
    await until(() => stateIdle() && tmSegment() !== before, 'the compile under binary')
    expect(storedEncoding()).toBe('binary')
    await userEvent.keyboard('{ArrowLeft}')
    expect(document.activeElement, 'the focus moved back').toBe(choiceIn(pane, 'unary'))
    await until(() => stateIdle() && tmSegment() === before, 'the compile under unary')
    expect(storedEncoding()).toBe('unary')
    await userEvent.keyboard('{Escape}')
    await until(() => !menu.matches(':popover-open'), 'the menu to shut')
  })

  /**
   * **A TM VIEW THAT WAS OFF THE PAGE AT THE CHOICE SHOWS IT WHEN IT COMES BACK**: the Stage draws one view at a time,
   * so a choice in one TM view's `⋯` is made while the other's is not drawn.
   */
  it('shows a choice made on the Stage in the TM view that was behind another tab', async () => {
    if (tmLeaves().length < 2) splitSame(tmLeaves()[0] as string, 'row')
    await until(() => tmLeaves().length === 2, 'two TM views')
    const [first, second] = tmLeaves() as [string, string]
    const drawn = (leaf: string) => document.querySelector<HTMLElement>(`.pane[data-leaf="${leaf}"]`)
    pickPreset('stage')
    await pressTab(second)
    await until(() => drawn(second) !== null, 'the second TM view on the Stage')
    expect(drawn(first)?.getClientRects().length ?? 0, 'precondition: the first TM view is not drawn').toBe(0)
    const pane = drawn(second) as HTMLElement
    await userEvent.click(moreOf(pane))
    await until(() => viewMenu(pane).matches(':popover-open'), 'the menu to open')
    await userEvent.click(choiceIn(pane, 'binary'))
    await userEvent.keyboard('{Escape}')
    await until(() => stateIdle() && storedEncoding() === 'binary', 'the compile under binary')
    await pressTab(first)
    await until(() => (drawn(first)?.getClientRects().length ?? 0) > 0, 'the first TM view on the Stage')
    expect(choiceIn(drawn(first) as HTMLElement, 'binary').getAttribute('aria-checked'), 'the view that was away').toBe(
      'true',
    )
    expect(choiceIn(drawn(first) as HTMLElement, 'unary').getAttribute('aria-checked')).toBe('false')
  })
})
