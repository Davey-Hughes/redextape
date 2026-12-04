import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { hearSessionWorkers } from './clif-fixture'
import { encodingShown, firstFills, moreOf, SHELL, tmStepText, until, viewMenu } from './harness'

/** A program whose legs all record, so that a recompile of it withdraws each view's step controls for its window. */
const SRC =
  'fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } fn add1(x) { x + 1 } [3, 1, 2, 4].map(add1)'

let view: EditorView
let hearing: ReturnType<typeof hearSessionWorkers>

const mustFind = <T extends Element>(selector: string): T => {
  const el = document.querySelector<T>(selector)
  if (el === null) throw new Error(`no element for ${selector}`)
  return el
}

describe('focus when a frontier control is withdrawn', () => {
  beforeAll(async () => {
    hearing = hearSessionWorkers()
    document.body.innerHTML = SHELL
    view = await (await import('../../src/main')).ready
  })

  // A CONTROL DISABLED UNDER THE FOCUS STRANDS IT ON `<body>` (item 1 of the umbrella's §9 accessibility list). The
  // button is the test's own, disabled under its own click, so the case after this one is a statement about
  // reachability rather than about whether the hazard exists at all.
  it('disabling a focused button strands focus on body', async () => {
    // CHROMIUM MOVES THE FOCUS OFF A DISABLED CONTROL AT ITS NEXT RENDERING UPDATE (the HTML spec's focus fixup rule),
    // not in the task that disables it, so this waits for `<body>`. Fixed at the corner, the button scrolls nothing
    // into view; it is the test's own, so the app's step buttons stay free to hand the focus on.
    const button = document.createElement('button')
    button.type = 'button'
    button.textContent = 'disable me'
    button.style.cssText = 'position: fixed; left: 0; top: 0; z-index: 2147483647'
    button.addEventListener('click', () => {
      button.disabled = true
    })
    let held = false
    button.addEventListener('focus', () => (held = true), { once: true })
    document.body.append(button)
    try {
      await userEvent.click(button)
      expect(held, 'the click focused the button').toBe(true)
      expect(button.disabled).toBe(true)
      await until(() => document.activeElement === document.body, 'the focus to leave the disabled button for <body>')
    } finally {
      await userEvent.unhover(button)
      button.remove()
    }
  })

  // NO USER GESTURE REACHES A WITHDRAWN CONTROL THAT HOLDS THE FOCUS. Every gesture that opens the window is itself a
  // focus-bearing interaction somewhere else, so at the instant the controls are withdrawn, focus is on the thing the
  // user was touching and not on what was withdrawn.
  it('leaves focus on the gesture that opened the window, not on a withdrawn control', async () => {
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: SRC } })
    await firstFills(hearing.heard)

    view.contentDOM.focus()
    view.dispatch({ changes: { from: view.state.doc.length, insert: ' ' } })
    expect(tmStepText()).toContain('— recompiling')
    expect(document.activeElement).toBe(view.contentDOM)
    await firstFills(hearing.heard)

    // AN ENCODING CHOSEN IN THE TM VIEW'S `⋯` MENU: the choice keeps the menu open and the focus on itself
    // (`viewMenu`'s doc), so the focus is on the control the user touched as the window opens.
    const pane = mustFind<HTMLElement>('[data-leaf="tm-0"]')
    moreOf(pane).click()
    await until(() => viewMenu(pane).matches(':popover-open'), 'the TM view’s menu to open')
    // Two encodings (`unary`, `binary`), so a different one is always offered — pressed, so the gesture below is a
    // user actually choosing a different encoding rather than a bare event standing in for one.
    const originalEncoding = encodingShown()
    const other = mustFind<HTMLButtonElement>(
      `[data-leaf="tm-0"] .view-menu-group[aria-label="encoding"] [role="radio"]:not([data-value="${originalEncoding}"])`,
    )
    other.focus()
    other.click()
    // Defends the focus assertion below: it is only evidence about the hazard if this gesture
    // genuinely opened the withdrawal window, same as the typing sub-case's check above.
    expect(tmStepText()).toContain('— recompiling')
    expect(document.activeElement).toBe(other)
    // `compile.ts`'s `schedule` reads the encoding only when its debounce timer fires, well after this synchronous
    // block, so choosing the first one back here — before the next test runs — supersedes the compile the gesture
    // scheduled, and leaks no different encoding into the test that runs after it.
    mustFind<HTMLButtonElement>(
      `[data-leaf="tm-0"] .view-menu-group[aria-label="encoding"] [role="radio"][data-value="${originalEncoding}"]`,
    ).click()
    viewMenu(pane).hidePopover()
  }, 90_000)
})
