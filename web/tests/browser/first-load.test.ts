import type { EditorView } from '@codemirror/view'
import { describe, expect, it } from 'vitest'
import { fieldWidths, parseFlags } from '../../../pkg/redextape_wasm.js'
import { DEFAULT_ENCODING, FIRST_LOAD } from '../../src/examples'
import { defaultTmKey } from '../../src/flag-keys'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { PROGRAM_STORAGE_KEY, parseProgram } from '../../src/program-store'
import { defaultLegKey } from '../../src/sessions'
import { programBeforeFlags } from '../program-before-flags'
import { mount } from './examples-fixture'
import { encodingShown, lineOf, segments, stateIdle, until } from './harness'

/**
 * **A FIRST VISIT OPENS ON `sum_to(5)`, UNDER THE DEFAULT ENCODING, IN EXPLORER** — Plan 7 part 6a spec §4.4 and
 * row 3. `setup.ts` stores `let x: Nat = 40; x + 2` for every file, so this one removes it at module scope, before
 * `main()` runs: nothing stored is what a first visit has. The last case stores a program and loads the page again.
 *
 * **AND ON THE SOURCE AND THE TM VIEW** (the view layouts spec §8). `setup.ts` stores a four-view workspace for every
 * file too, so that goes with the program; `first-load-views.test.ts` has what the two views look like.
 */

localStorage.removeItem(PROGRAM_STORAGE_KEY)
localStorage.removeItem(LAYOUT_STORAGE_KEY)

let view: EditorView

describe('a first visit', () => {
  it('has no program and no workspace stored', () => {
    expect(localStorage.getItem(PROGRAM_STORAGE_KEY)).toBeNull()
    expect(localStorage.getItem(LAYOUT_STORAGE_KEY)).toBeNull()
  })

  it('opens on sum_to(5) under symbolic, in Explorer', async () => {
    view = await mount()
    expect(view.state.doc.toString()).toBe(FIRST_LOAD.text)
    expect(encodingShown()).toBe('symbolic')
    expect(document.querySelector('#workspace')?.textContent?.trim()).toBe('Explorer ▾')
    expect([...document.querySelectorAll<HTMLElement>('main [data-leaf]')].map((el) => el.dataset.leaf)).toEqual([
      'source',
      'tm-0',
    ])
  })

  it('compiles it, and every view ends at 15', async () => {
    await until(() => stateIdle() && segments().length > 0, 'the first compile')
    const [lambda, rxm, tm] = segments()
    expect(lambda).toBe('λ 15 · 951 reductions')
    expect(rxm).toMatch(/^rxm 15 · /)
    expect(tm).toMatch(/^TM 15 · /)
  })

  it('stores it as its compile posts it, and its settings with the view', () => {
    expect(parseProgram(localStorage.getItem(PROGRAM_STORAGE_KEY), ['symbolic'], fieldWidths() as number[])).toEqual({
      text: FIRST_LOAD.text,
      language: 'redextape',
      currying: 'curried',
      encoding: 'symbolic',
      width: null,
      listing: 'as-built',
      asmTarget: 'x86-64',
      asmListing: 'as-built',
    })
    expect(lineOf()).toBe('--encoding symbolic')
  })

  /** Every line the page writes names one, so nothing else shows the two defaults, or a view's first key, apart. */
  it('agrees with core about a line that names no encoding', () => {
    const { key } = parseFlags('tm', '') as { key?: string }
    expect(key).toBe(defaultTmKey(DEFAULT_ENCODING, null))
    expect(defaultLegKey('tm')).toBe(key)
  })
})

describe('a visit with a program stored', () => {
  it('keeps a stored program’s own encoding', async () => {
    // A PROGRAM WITH AN ENCODING HAS NO FLAGS BESIDE IT, and the visit above has stored some.
    localStorage.removeItem(LAYOUT_STORAGE_KEY)
    localStorage.setItem(PROGRAM_STORAGE_KEY, programBeforeFlags({ text: FIRST_LOAD.text, encoding: 'binary' }))
    view = await mount()
    expect(encodingShown()).toBe('binary')
    await until(() => stateIdle() && segments().length > 0, 'the compile')
    expect(segments()[2], 'a machine with a width').toMatch(/^TM 15 · [\d,]+ transitions · width \d+$/)
  })
})
