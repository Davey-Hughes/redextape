import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { encodings } from '../../../pkg/redextape_wasm.js'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { encodeLink } from '../../src/share-link'
import { bindingKey } from '../../src/view-header'
import { PRESETS, parseWorkspace, serializeWorkspace } from '../../src/workspace'
import {
  encodingShown,
  fourViewWorkspace,
  lambdaLayout,
  noticeText,
  SHELL,
  segments,
  stateIdle,
  undoButton,
  until,
} from './harness'

/**
 * **A LINK OPENED AT START-UP, WHOLE, AND ITS UNDO** — Plan 7 part 6a spec §5.3 and §5.5. The page is a returning
 * visitor's: `let x = 40; x + 2` under `unary` (`setup.ts`), and Explorer. The link carries `let y = 10; y + 5` under
 * `binary` and the Debugger preset's workspace, whose λ view is drawn as an outline. A link takes precedence over both
 * stores: the page opens on it and clears the fragment; its `undo` puts back the stored program and workspace. ONE
 * MOUNT FOR THE FILE, for the reason `app.test.ts` gives.
 *
 * **THE LINK CARRIES `binary` OVER A PROGRAM STORED UNDER `unary`, SO A START-UP THAT TOOK STORAGE'S ENCODING, OR THE
 * FIRST ENCODING, IN PLACE OF THE LINK'S FAILS HERE.** `unary` is both of those. It cannot fail a start-up that took
 * the default encoding, which is `binary` too. `share-open-deep.test.ts` is the other half, a link carrying `unary`
 * over a program stored under `binary`, which fails that one and cannot fail the encoding group's first choice.
 *
 * **THE LINK CARRIES A SHORT PROGRAM, NOT AN EXAMPLE**: no case here is about a recording, and at a tenth of a core an
 * example's first compile would outlast the start-up notice, and the `undo` on it.
 */

const LINKED = 'let y = 10; y + 5'
const LINK_WORKSPACE = {
  ...fourViewWorkspace(),
  switches: PRESETS.debugger,
  display: { 'lambda-0': { layout: 'outline', vars: 'names', map: 'icicle' } },
} as const

/** The readout's lines in either mode: the strip's segments, or the inspector's rows, each its label and value. */
const readout = () =>
  [...document.querySelectorAll('#results .segment, #results .row')].map((el) =>
    el.matches('.row')
      ? `${el.querySelector('.row-label')?.textContent ?? ''} = ${el.querySelector('.row-value')?.textContent ?? ''}`
      : (el.textContent ?? ''),
  )
const lambdaShows = () =>
  document.querySelector<HTMLElement>('[data-leaf="lambda-0"] .view-title')?.dataset.binding ?? ''

let view: EditorView

beforeAll(async () => {
  localStorage.setItem(LAYOUT_STORAGE_KEY, serializeWorkspace(fourViewWorkspace()))
  const fragment = await encodeLink({
    program: LINKED,
    encoding: 'binary',
    workspace: serializeWorkspace(LINK_WORKSPACE),
    positions: {},
  })
  history.replaceState(null, '', `${location.pathname}${location.search}${fragment}`)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(() => stateIdle() && readout().length > 0, 'the first compile')
})

describe('a link at start-up', () => {
  it('clears the fragment', () => {
    expect(location.hash).toBe('')
  })

  it("opens the link's program under its encoding", async () => {
    expect(view.state.doc.toString()).toBe(LINKED)
    // WHAT THE LINK'S ENCODING IS TOLD APART FROM: were `binary` the first encoding, this case could not fail a
    // start-up that left the encoding there.
    expect(encodings()[0], 'precondition: binary is not the first encoding').not.toBe('binary')
    expect(encodingShown()).toBe('binary')
    expect(readout()).toContain('λ value = 15')
    expect(readout()).toContain('TM value = 15')
  })

  it("opens the link's workspace, with every view on the program", async () => {
    expect(document.querySelector('#workspace')?.textContent).toBe('Debugger ▾')
    expect(document.querySelector<HTMLElement>('#step-bar')?.hidden).toBe(false)
    expect(lambdaShows()).toBe(bindingKey('lambda', 'source'))
    // **READ ONCE ITS TREE HAS ARRIVED**: until a step's tree lands, the view is drawn `flat` whatever its display.
    await until(() => lambdaLayout() !== 'flat', 'the λ tree')
    expect(lambdaLayout()).toBe('outline')
    expect(parseWorkspace(localStorage.getItem(LAYOUT_STORAGE_KEY))?.switches).toEqual(PRESETS.debugger)
  })

  it('says so, with an undo', () => {
    expect(noticeText()).toBe('opened a shared link')
    expect(undoButton()?.textContent).toBe('undo')
  })

  it('puts back the stored program, its encoding and the workspace on undo', async () => {
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe('let x = 40; x + 2')
    expect(encodingShown()).toBe('unary')
    expect(document.querySelector('#workspace')?.textContent).toBe('Explorer ▾')
    expect(document.querySelector<HTMLElement>('#step-bar')?.hidden).toBe(true)
    expect(lambdaShows()).toBe(bindingKey('lambda', 'source'))
    expect(noticeText()).toBe('put back the program and the workspace')
    expect(document.activeElement).toBe(view.contentDOM)
    await until(() => stateIdle() && (segments()[0] ?? '').startsWith('λ 42'), 'the program’s compile')
  })
})
