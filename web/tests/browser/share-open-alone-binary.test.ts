import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { encodings } from '../../../pkg/redextape_wasm.js'
import { DEFAULT_ENCODING } from '../../src/examples'
import { PROGRAM_STORAGE_KEY } from '../../src/program-store'
import { linkBeforeFlags } from '../link-before-flags'
import { programBeforeFlags } from '../program-before-flags'
import { encodingShown, readout, SHELL, stateIdle, until } from './harness'

/**
 * **A LINK OPENED AT START-UP, THE PROGRAM ALONE, WITH `binary` STORED** — Plan 7 part 6a spec §5.3: a link whose
 * encoding this build does not have opens its program under the encoding storage would have opened on. This is the
 * open `share-open-alone.test.ts` makes, with another encoding stored, and only the encoding is held here: the
 * notice, the workspace and the `undo` are that file's.
 *
 * **STORAGE HOLDS `binary` HERE, WHICH IS NEITHER THE FIRST ENCODING NOR THE DEFAULT, SO A START-UP THAT FELL BACK TO
 * EITHER FAILS THIS FILE.** The first is what the encoding group shows before the page's program has set it, and what
 * `encodings()` lists first. A SECOND FILE, BECAUSE EACH MOUNTS ONCE, for the reason `app.test.ts` gives.
 */

const LINKED = 'let y = 10; y + 5'

let view: EditorView

beforeAll(async () => {
  localStorage.setItem(PROGRAM_STORAGE_KEY, programBeforeFlags({ text: 'let x = 40; x + 2', encoding: 'binary' }))
  const fragment = await linkBeforeFlags({
    program: LINKED,
    language: 'redextape',
    encoding: 'ternary',
    workspace: '{}',
    positions: {},
  })
  history.replaceState(null, '', `${location.pathname}${location.search}${fragment}`)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(() => stateIdle() && readout() > 0, 'the first compile')
})

describe('a link at start-up whose encoding cannot be taken, with binary stored', () => {
  it('opens its program alone, under the encoding storage opened on', () => {
    expect(view.state.doc.toString()).toBe(LINKED)
    // WHAT THE STORED VALUE IS TOLD APART FROM: were `binary` one of these, this file could not fail a fallback to it.
    expect(encodings()[0], 'precondition: binary is not the first encoding').not.toBe('binary')
    expect(DEFAULT_ENCODING, 'precondition: binary is not the default encoding').not.toBe('binary')
    expect(encodingShown()).toBe('binary')
  })
})
