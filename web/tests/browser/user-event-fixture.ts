import { expect } from 'vitest'
import { userEvent } from 'vitest/browser'
import { armed, controlledMenu, mounted, PREFIX, pressable, stepOfLine, toggle, until, workspaceMenu } from './harness'

/**
 * Browser-tier helpers that act through `vitest/browser`'s `userEvent` and are imported at the top of the file. They
 * are kept out of `harness.ts`, which imports `vitest/browser` only when a helper is called, for the reason its
 * `chooseSetting` gives.
 *
 * This file is not collected as a test — the browser project's `include` covers only files whose names end in
 * `.test.ts`, and this one does not.
 */

/**
 * The prefix and then `key`, with the mode asserted armed between them; `unarmed` is the message where the prefix did
 * not arm it.
 */
export async function viewKey(key: string, unarmed = 'the prefix did not arm the mode'): Promise<void> {
  await userEvent.keyboard(PREFIX)
  expect(armed(), unarmed).toBe(true)
  await userEvent.keyboard(key)
  expect(armed()).toBe(false)
}

/** The step line of `el`, a view or the step bar, and the step it says. */
const lineOf = (el: HTMLElement): string => el.querySelector('.step')?.textContent ?? ''
const stepOf = (el: HTMLElement): number => stepOfLine(lineOf(el))
const stepButton = (el: HTMLElement, name: string) =>
  el.querySelector(`.controls button[aria-label="${name}"]`) as HTMLButtonElement

/**
 * Press `⏭` on the leg `el` steps, a view or the step bar, and answer the step the press put the view on: the newest
 * kept step, before any frame of a run the press starts. **READ IN THE PRESS'S OWN TASK**, by a listener on the window,
 * which hears the click after `⏭`'s own: a frame of the run can land before the click's promise resolves.
 */
export async function pressToEnd(el: HTMLElement): Promise<number> {
  return (await pressRead(el)).step
}

/** `pressToEnd`, answering the line read at the press with its step. */
async function pressRead(el: HTMLElement): Promise<{ step: number; line: string }> {
  let step = Number.NaN
  let line = 'no click reached the window'
  const read = () => {
    step = stepOf(el)
    line = lineOf(el)
  }
  window.addEventListener('click', read)
  try {
    await userEvent.click(stepButton(el, 'to the end'))
  } finally {
    window.removeEventListener('click', read)
  }
  expect(step, `precondition: a step read at the press, from "${line}"`).not.toBeNaN()
  return { step, line }
}

/**
 * The leg `el` steps run on past the newest step it keeps and stopped short of its end: `⏭` runs it, the view
 * following, until the view stands past the newest step the press put it on, and its second press stops the run.
 * Answers that newest step. **`⏭` LIVE AT THE STOP SAYS THE PRESS STOPPED THE RUN**: at the end of a run that ended
 * on its own, the view following, it has nowhere to go. **IT CANNOT TELL `⏭`'S RUN FROM THE WORKER'S LOOKAHEAD**, which
 * the press's head on the newest step also starts: a case that claims the worker took the run reads its request.
 */
export async function runPast(el: HTMLElement): Promise<number> {
  return (await runPastRead(el)).step
}

/**
 * Press `toEnd`, a running `⏭`, again, which stops its run. **FORCED**: a running `⏭` is `aria-disabled`, which the
 * pointer's wait for an enabled target never sees end.
 */
export const pressStop = (toEnd: HTMLButtonElement): Promise<void> => userEvent.click(toEnd, { force: true })

/** `runPast`, answering the line read at the press with the newest step. */
async function runPastRead(el: HTMLElement): Promise<{ step: number; line: string }> {
  const at = await pressRead(el)
  const newest = at.step
  await until(() => stepOf(el) > newest, `the run past step ${newest}`)
  const toEnd = el.querySelector('.controls button.to-newest') as HTMLButtonElement
  expect(toEnd.getAttribute('aria-label'), 'precondition: the run still going at the second press, not ended').toBe(
    'stop here',
  )
  await pressStop(toEnd)
  await until(() => toEnd.getAttribute('aria-label') === 'to the end' && !lineOf(el).includes('…'), 'the run to stop')
  expect(pressable(toEnd), 'the run stopped short of its end, ⏭ live').toBe(true)
  return at
}

/**
 * `runPast` from the end of a leg's first fill, which drops its step 0. **CALLED ONCE THE FILL IS OVER**, which the
 * caller reads by its charge: the line at the press then says the fill stopped short of an end, ` …` at a step not the
 * run's last. **`dropped` SAYS STEP 0 IS GONE**, read from the page's report of its ring (`startDropped`), since
 * ` …` holds mid-fill too.
 */
export async function dropStart(el: HTMLElement, dropped: () => boolean): Promise<void> {
  const { line } = await runPastRead(el)
  expect(line, 'precondition: the first fill stopped short of an end').toMatch(/ …$/)
  await until(dropped, 'the ring to drop step 0')
}

/** Choose the item `sel` from the workspace menu with the pointer, and close the menu where it is still open. */
export const userPickWorkspace = async (sel: string): Promise<void> => {
  await userEvent.click(document.querySelector('#workspace') as HTMLElement)
  await userEvent.click(document.querySelector(`#workspace-menu ${sel}`) as HTMLElement)
  const menu = document.querySelector<HTMLElement>('#workspace-menu')
  if (menu?.matches(':popover-open')) menu.hidePopover()
}

/**
 * Split `leaf` through its `⋯` menu with the pointer: `dir` is the direction, and `pick` the pair, `'same'` (another
 * view of this), `'source'`, or a `bindingKey(kind, session)`. It answers the id of the view the split made, or `null`
 * where it made none, a split refused.
 *
 * **IT THROWS WHERE THE MENU OFFERS NO `pick`, NAMING THE PAIRS IT OFFERS**: a click on an item that is not there is
 * no gesture, and every assertion after it would describe a page nothing happened on (`splitVia`'s doc).
 */
export async function userSplit(leaf: string, pick: string, dir: 'row' | 'column' = 'row'): Promise<string | null> {
  const more = document.querySelector<HTMLButtonElement>(`[data-leaf="${leaf}"] button.view-more`)
  if (more === null) throw new Error(`no view menu on [data-leaf="${leaf}"]`)
  const before = new Set(mounted())
  await userEvent.click(more)
  const menu = document.getElementById(more.getAttribute('aria-controls') ?? '') as HTMLElement
  await until(() => menu.matches(':popover-open'), `${leaf}'s view menu`)
  await userEvent.click(menu.querySelector(`button.view-split[data-dir="${dir}"]`) as HTMLButtonElement)
  const pairs = () => [...menu.querySelectorAll<HTMLButtonElement>('.view-menu-pairs button')]
  await until(() => pairs().length > 0, `${leaf}'s split pairs`)
  const which = pick === 'same' ? '[data-same]' : pick === 'source' ? '[data-source]' : `[data-binding="${pick}"]`
  const item = menu.querySelector<HTMLButtonElement>(`.view-menu-pairs button${which}`)
  if (item === null) {
    const offered = pairs().map((b) => b.textContent)
    throw new Error(`[data-leaf="${leaf}"] offers no ${pick} to split into — offered: ${offered.join(' | ')}`)
  }
  await userEvent.click(item)
  // THE PICK SHUTS THE MENU BEFORE IT SPLITS, so a shut menu says the click reached the item.
  await until(() => !menu.matches(':popover-open'), `${leaf}'s split of ${pick}`)
  return mounted().find((id) => !before.has(id)) ?? null
}

/** A click with the pointer on the toggle that shows and hides the `kind` views. */
export const clickToggle = (kind: string): Promise<void> => userEvent.click(toggle(kind))

/** Open the workspace menu with the pointer and press its item `sel`; a preset or a switch leaves the menu open. */
export const userPickInWorkspaceMenu = async (sel: string): Promise<void> => {
  await userEvent.click(document.querySelector('#workspace') as HTMLElement)
  await userEvent.click(workspaceMenu().querySelector(sel) as HTMLElement)
  if (workspaceMenu().matches(':popover-open')) workspaceMenu().hidePopover()
}

/** Whether the workspace menu, opened, holds *reset preset*. */
export const resetOffered = async (): Promise<boolean> => {
  await userEvent.click(document.querySelector('#workspace') as HTMLElement)
  const offered = workspaceMenu().matches(':popover-open') && workspaceMenu().querySelector('#reset-preset') !== null
  workspaceMenu().hidePopover()
  return offered
}

/** Pick from the workspace menu with the pointer, and close it if the pick left it open. */
export async function chooseFromWorkspace(selector: string): Promise<void> {
  const button = document.querySelector<HTMLButtonElement>('#workspace') as HTMLButtonElement
  await userEvent.click(button)
  await userEvent.click(document.querySelector<HTMLElement>(`#workspace-menu ${selector}`) as HTMLElement)
  if (controlledMenu(button).matches(':popover-open')) await userEvent.keyboard('{Escape}')
}
