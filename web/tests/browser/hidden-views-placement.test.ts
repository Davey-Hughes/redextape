import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { NARROW_WINDOW_REM } from '../../src/app-header'
import { mountAt, until } from './harness'
import { HIDDEN_NONE, hiddenButton, hiddenMenu, readHidden } from './hidden-views-fixture'

/**
 * WHERE `hidden ▾` IS, BY THE WINDOW'S WIDTH: beside the `views` toggles in a wide window, and beside the workspace
 * button in one 40rem wide or narrower, where the toggles are inside the workspace menu
 * (`view-toggles-narrow.test.ts`). **THE BUTTON DOES NOT MOVE**: it follows `#views-shown` in the header, so with the
 * group moved into the menu the control before it is `#workspace`. Each width is read at the last that moves the group
 * and the first that does not, and at a phone's, where the list it opens has to fit the window too.
 */

const group = (): HTMLElement => document.querySelector('#views-shown') as HTMLElement
const workspaceButton = (): HTMLElement => document.querySelector('#workspace') as HTMLElement
const header = (): HTMLElement => document.querySelector('header.bar') as HTMLElement

/** `el` is drawn, and its box lies inside the window. */
function expectInWindow(el: HTMLElement, what: string): void {
  const box = el.getBoundingClientRect()
  expect(box.width, `${what}'s width`).toBeGreaterThan(0)
  expect(box.height, `${what}'s height`).toBeGreaterThan(0)
  expect(box.left, `${what}'s left`).toBeGreaterThanOrEqual(0)
  expect(box.right, `${what}'s right`).toBeLessThanOrEqual(window.innerWidth)
  expect(box.top, `${what}'s top`).toBeGreaterThanOrEqual(0)
  expect(box.bottom, `${what}'s bottom`).toBeLessThanOrEqual(window.innerHeight)
}

beforeAll(() => mountAt(1280, 896))

describe('hidden ▾, by the width of the window', () => {
  // A REM IS 16 PX HERE, AS AT A BROWSER'S DEFAULT TEXT SIZE (`view-toggles-narrow.test.ts` holds it).
  const edge = NARROW_WINDOW_REM * 16

  it(`at ${edge + 1} px: in the header right after the toggles, and the last toggle's Tab reaches it`, async () => {
    await page.viewport(edge + 1, 896)
    await until(() => group().parentElement === header(), 'the toggles in the header')
    expect(group().nextElementSibling, 'what follows the toggles').toBe(hiddenButton())
    expectInWindow(hiddenButton(), 'hidden ▾')
    const toggles = [...group().querySelectorAll<HTMLButtonElement>('button.view-toggle')]
    ;(toggles[toggles.length - 1] as HTMLButtonElement).focus()
    await userEvent.tab()
    expect(document.activeElement, 'Tab from the last toggle').toBe(hiddenButton())
  })

  it.each([edge, 390])(
    'at %i px: in the header right after the workspace button, which reaches it by Tab, its list in the window',
    async (width) => {
      await page.viewport(width, 896)
      await until(() => group().parentElement !== header(), 'the toggles into the workspace menu')
      expect(hiddenButton().parentElement, 'hidden ▾ stays in the header').toBe(header())
      await expect.element(page.getByRole('button', { name: 'Hidden views', exact: true })).toBeVisible()
      expectInWindow(hiddenButton(), 'hidden ▾')
      workspaceButton().focus()
      await userEvent.tab()
      expect(document.activeElement, 'Tab from the workspace button').toBe(hiddenButton())
      await userEvent.keyboard('{Enter}')
      await until(() => hiddenMenu().matches(':popover-open'), 'hidden ▾ to open')
      expectInWindow(hiddenMenu(), 'the open list')
      await userEvent.keyboard('{Escape}')
      expect(await readHidden()).toEqual(HIDDEN_NONE)
    },
  )
})
