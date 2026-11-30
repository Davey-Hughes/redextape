import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { hearSessionWorkers } from './clif-fixture'
import { firstFills, SHELL, tmStepText, until } from './harness'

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

    const picker = mustFind<HTMLSelectElement>('#encoding')
    picker.focus()
    // `#encoding` lists two options (`unary`, `binary`), so a different one is always available —
    // select it before dispatching, so the gesture below is a user actually picking a different
    // encoding rather than a bare event standing in for one.
    const originalEncoding = picker.value
    const other = mustFind<HTMLOptionElement>(`#encoding option:not([value="${picker.value}"])`)
    picker.value = other.value
    picker.dispatchEvent(new Event('change'))
    // Defends the focus assertion below: it is only evidence about the hazard if this gesture
    // genuinely opened the withdrawal window, same as the typing sub-case's check above.
    expect(tmStepText()).toContain('— recompiling')
    expect(document.activeElement).toBe(picker)
    // `compile.ts`'s `schedule` reads `picker.value` only when its debounce timer fires, well after
    // this synchronous block, so restoring here — before the next test runs — keeps the encoding
    // switch a genuine gesture for this sub-case without leaking a different encoding into the test
    // that runs after it.
    picker.value = originalEncoding
  }, 90_000)
})
