import type { EditorView } from '@codemirror/view'
import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { FIRST_LOAD } from '../../src/examples'
import { bodyBackground, inNormalMode, mounted, resultsText, SHELL, stateIdle, text, until } from './harness'

/**
 * **THE APP WHERE THIS SITE'S DATA IS BLOCKED** — Chrome with site data blocked, and the privacy modes that
 * refuse storage the same way.
 *
 * **THERE, READING `window.localStorage` ITSELF THROWS**, before any `getItem` or `setItem` is reached. A
 * `try` around `store.getItem(...)` covers a store whose METHODS throw. It does not cover the getter unless
 * the getter is read inside the same `try`: a store taken as a default parameter,
 * `store: Storage = localStorage`, is evaluated at the call, before the function body and its `try` begin,
 * so `main()` would reject at its first preference read and the page would never start.
 *
 * **THE GETTERS ARE REPLACED AT MODULE SCOPE, BEFORE THE ONE MOUNT.** `setup.ts` installs this file's own
 * `Storage` as a plain value with `configurable: true`, which is what lets a getter take its place here.
 * `sessionStorage` throws too, as it does in the browser this imitates: nothing in the app reads it, and one
 * that did would meet the same refusal.
 *
 * **EVERY SETTING BELOW CHECKS THAT ITS CHOICE REACHED THE GETTER.** A control that stopped writing its
 * choice at all would pass "nothing threw" without ever meeting the refusal, so each of those cases asserts
 * that `reached` grew.
 */
let reached = 0
const refuse = (): never => {
  reached += 1
  throw new DOMException('Access is denied for this document.', 'SecurityError')
}
Object.defineProperty(window, 'localStorage', { get: refuse, configurable: true })
Object.defineProperty(window, 'sessionStorage', { get: refuse, configurable: true })

/**
 * Every exception the page reported, from before the mount on. A throw inside an event listener does not
 * reach the code that dispatched the event; it reaches the window's `error` event, and only there can a
 * test see it. Emptied after each case, so a case fails for its own gesture and not for an earlier one's.
 */
const errors: string[] = []
window.addEventListener('error', (e) => errors.push(String(e.message)))
window.addEventListener('unhandledrejection', (e) => errors.push(String(e.reason)))
afterEach(() => {
  errors.length = 0
})

/**
 * Every sentence the live region has said since the mount, as it stood each time its changes were delivered: a sentence
 * replaced within the same task is not in it. A resting sentence is said once a page load, so a case that waits for one
 * said by an earlier case's gesture has to have been listening since then.
 */
const said: string[] = []

/** The resting line's sentences for a refusal here, whose cause is a getter that throws: `blocked`, not full. */
const PROGRAM_LINE = 'the program is not being saved — this browser’s storage for this site is blocked'

/** The formatter rewrites this, which is how a blur that formatted can be told from one that did not. */
const UNFORMATTED = 'fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } }\nfact(3)\n'

let view: EditorView

const byId = <T extends HTMLElement>(id: string): T => {
  const el = document.getElementById(id)
  if (el === null) throw new Error(`no #${id} in the page`)
  return el as T
}

/** Open the settings menu with the pointer, if it is not open already. */
async function openSettings(): Promise<void> {
  if (byId('settings-menu').matches(':popover-open')) return
  await userEvent.click(byId('settings'))
  await until(() => byId('settings-menu').matches(':popover-open'), 'the settings menu to open')
}

beforeAll(async () => {
  document.body.innerHTML = SHELL
  const live = byId('live')
  new MutationObserver(() => said.push(live.textContent?.trim() ?? '')).observe(live, {
    childList: true,
    characterData: true,
    subtree: true,
  })
  view = await (await import('../../src/main')).ready
  await until(() => stateIdle() && resultsText() !== '', 'the first compile')
})

describe('with site data blocked', () => {
  it('starts, reads storage on the way, and compiles its program', () => {
    expect(reached, 'precondition: start-up never touched storage, so it never met the refusal').toBeGreaterThan(0)
    // `setup.ts` stores four views behind the refusal, so a page that read past it would open on those.
    expect(mounted(), 'a page whose storage cannot be read did not open on the first-load views').toEqual([
      'source',
      'tm-0',
    ])
    expect(text(view), 'a first visit opens on the first-load example').toBe(FIRST_LOAD.text)
    expect(resultsText()).toContain('reductions')
    // Under default signed `Int`, `sum_to(5)` fills the initial `HISTORY_BYTES` λ window before ending.
    expect(resultsText()).toContain(`rxm ${FIRST_LOAD.value} · `)
    expect(resultsText()).toContain(`TM ${FIRST_LOAD.value} · `)
    const strip = byId('results').getBoundingClientRect()
    expect(strip.width, 'the result strip is not on screen').toBeGreaterThan(0)
    expect(strip.height, 'the result strip is not on screen').toBeGreaterThan(0)
    expect(errors).toEqual([])
  })

  it('accepts an edit typed with real keys, and compiles it', async () => {
    // TYPED BEFORE THE TRAILING NEWLINE, SO IT JOINS THE PROGRAM'S LAST EXPRESSION.
    expect(FIRST_LOAD.text.endsWith('\n'), 'precondition: the first load ends on a newline').toBe(true)
    view.focus()
    view.dispatch({ selection: { anchor: view.state.doc.length - 1 } })
    await until(() => view.hasFocus, 'the source editor to take focus')
    await userEvent.keyboard(' + 1')
    expect(text(view)).toBe(`${FIRST_LOAD.text.slice(0, -1)} + 1\n`)
    const value = String(Number(FIRST_LOAD.value) + 1)
    await until(() => stateIdle() && resultsText().includes(`rxm ${value} · `), 'the edited program to compile')
    expect(errors).toEqual([])
  })

  it('lets the keymap be changed, and the source editor follows it', async () => {
    await openSettings()
    const keymap = byId<HTMLSelectElement>('keymap')
    expect(keymap.value, 'precondition: a first visit starts on the default keymap').toBe('default')
    const before = reached
    await userEvent.selectOptions(keymap, 'vim')
    expect(reached, 'the choice never tried to reach storage').toBeGreaterThan(before)
    expect(inNormalMode(view), 'the source editor did not take vim').toBe(true)
    await userEvent.selectOptions(keymap, 'default')
    expect(inNormalMode(view), 'the source editor kept vim').toBe(false)
    expect(errors).toEqual([])
  })

  /**
   * **THE SETTINGS `main.ts` STORES ITSELF**, rather than through `editor-prefs.ts`. Their writers are
   * guarded; this holds them to it, since a gesture is as much the app as its start-up is.
   */
  it('lets the style and the appearance be changed, and the page wears them', async () => {
    await openSettings()
    const root = document.documentElement
    const before = reached
    await userEvent.selectOptions(byId<HTMLSelectElement>('style'), 'paper')
    await userEvent.selectOptions(byId<HTMLSelectElement>('appearance-choice'), 'light')
    await until(() => root.dataset.style === 'paper' && root.dataset.theme === 'light', 'paper, light')
    const light = bodyBackground()
    await userEvent.selectOptions(byId<HTMLSelectElement>('appearance-choice'), 'dark')
    await until(() => root.dataset.theme === 'dark', 'dark')
    expect(bodyBackground(), 'the page did not change colour').not.toBe(light)
    expect(reached, 'the choices never tried to reach storage').toBeGreaterThan(before)
    expect(errors).toEqual([])
  })

  it('lets format on blur be turned on, and formats when the focus leaves', async () => {
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: UNFORMATTED } })
    await openSettings()
    const box = byId<HTMLInputElement>('format-on-blur')
    expect(box.checked, 'precondition: a first visit starts with format on blur off').toBe(false)
    const before = reached
    await userEvent.click(box)
    expect(box.checked).toBe(true)
    expect(reached, 'the choice never tried to reach storage').toBeGreaterThan(before)
    view.focus()
    await until(() => view.hasFocus, 'the source editor to take focus')
    view.contentDOM.blur()
    await until(() => text(view) !== UNFORMATTED, 'the program to format when the focus left')
    expect(text(view)).toContain('fn fact(n) {\n')
    expect(errors).toEqual([])
  })

  /**
   * **THE PROGRAM'S REFUSAL IS SAID, AS BLOCKED.** The cases above edited the program, and each write of it met the
   * getter's throw (Plan 7 part 6a spec §4.3), which is storage the browser withholds, not storage that is full.
   */
  it('says the program is not being saved because the storage is blocked', async () => {
    await until(() => said.includes(PROGRAM_LINE), 'the program’s own refusal')
    expect(errors).toEqual([])
  })
})
