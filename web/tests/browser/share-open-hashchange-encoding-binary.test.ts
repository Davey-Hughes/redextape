import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { encodings } from '../../../pkg/redextape_wasm.js'
import { DEFAULT_ENCODING } from '../../src/examples'
import { PROGRAM_STORAGE_KEY } from '../../src/program-store'
import { decodeLink, encodeLink } from '../../src/share-link'
import { chooseEncoding, encodingShown, noticeText, undoButton } from './harness'
import {
  LEFT_OUT,
  LINK,
  LINKED,
  mountOn,
  OTHER,
  PAGE,
  postedSince,
  runs,
  stored,
  unwrapPost,
  workspaceName,
} from './share-open-hashchange-fixture'

/**
 * **A LINK PASTED INTO AN OPEN PAGE, WHOSE ENCODING THIS BUILD DOES NOT HAVE, WITH THE PAGE STARTED ON `binary`** —
 * Plan 7 part 6a spec §5.3 and §5.5: its program opens alone under the encoding the page is on. These are the pastes of
 * `ternary` links `share-open-hashchange-encoding.test.ts` makes, with the two encodings the other way round, and this
 * file holds the same of them: the program, the encoding and the compile that follows, the notice and its `undo`, the
 * fragment cleared, a later paste once the encoding group is set to `unary`, and one more once it is set back to
 * `binary` while storage refuses the program's write.
 *
 * **EACH PASTE OF A `ternary` LINK FAILS A FALLBACK TO A DIFFERENT WRONG ENCODING.** The first, onto the page as it
 * started on `binary`, fails the first encoding, which is what `encodings()` lists first, and the default. The second,
 * once `unary` is chosen, fails the default too, and fails the program storage opened on, `binary` still. The third,
 * once `binary` is chosen again with the program's write refused, fails the encoding group's first choice, and fails
 * the last program stored, `unary` still. Each such case asserts the value it must differ from. The other half says
 * what the two values storage holds are, and why the write is refused. A SECOND FILE, BECAUSE EACH MOUNTS ONCE, for the
 * reason `app.test.ts` gives.
 *
 * **THE OTHER HALF ALSO PASTES A LINK WHOSE ENCODING THIS BUILD HAS**, `binary`, onto its page on `unary`. A page on
 * `binary` cannot hold that one, and `share-open-hashchange.test.ts` holds the `unary` link on a page on `binary`.
 *
 * **THE `undo` OF A LINK WHOSE ENCODING THIS BUILD LACKS PUTS BACK AN ENCODING THE OPEN NEVER MOVED**, and no open in
 * this file moves it, so an `undo` that leaves the encoding where it is passes this file; the other half's link with
 * its own encoding fails it. An `undo` that puts back the first encoding or the default fails this file's third case.
 *
 * **WHAT A COMPILE POSTS IS READ WHERE IT LEAVES, AT `Worker.prototype.postMessage`**, for the reason the other half
 * gives, and the links carry short programs, for the reason `share-open-hashchange.test.ts` gives.
 */

let view: EditorView

beforeAll(async () => {
  view = await mountOn('binary')
})

afterAll(unwrapPost)

describe('a link pasted into a page that started on binary, whose encoding this build does not have', () => {
  it('opens its program alone under the page’s encoding, compiles it under that, and clears the fragment', async () => {
    // WHAT THE PAGE'S ENCODING IS TOLD APART FROM: were `binary` one of these, a fallback to it would pass here.
    expect(encodings()[0], 'precondition: binary is not the first encoding').not.toBe('binary')
    expect(DEFAULT_ENCODING, 'precondition: binary is not the default encoding').not.toBe('binary')
    expect(encodingShown(), 'precondition: the page is on binary').toBe('binary')
    expect(workspaceName(), 'precondition: the page is in Explorer').toBe('Explorer ▾')
    expect(runs, 'precondition: the start-up compile is heard').toEqual([{ src: PAGE, encoding: 'binary' }])
    // THE ENCODING ALONE KEEPS IT FROM OPENING WHOLE: the same link under an encoding this build has opens whole.
    const known = encodings() as string[]
    const asKnown = await decodeLink(await encodeLink({ ...LINK, encoding: 'binary' }), known, [])
    expect(asKnown.kind, 'precondition: the link is whole but for its encoding').toBe('whole')
    const from = runs.length
    location.hash = await encodeLink(LINK)
    const posted = await postedSince(from, LINKED, 'the link’s compile')
    expect(view.state.doc.toString()).toBe(LINKED)
    // SOFT, SO AN ENCODING THAT IS NOT THE PAGE'S IS REPORTED IN EACH PLACE IT SHOWS, the encoding group and the post.
    expect.soft(encodingShown()).toBe('binary')
    expect.soft(posted).toEqual([{ src: LINKED, encoding: 'binary' }])
    expect(workspaceName()).toBe('Explorer ▾')
    expect(location.hash).toBe('')
  })

  it('names what was left out, with an undo', () => {
    expect(noticeText()).toBe(LEFT_OUT)
    expect(undoButton()?.textContent).toBe('undo')
  })

  it('puts back the program and its encoding on undo, and compiles them', async () => {
    const from = runs.length
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe(PAGE)
    // SOFT, SO AN UNDO THAT LEFT ANOTHER ENCODING IS REPORTED IN THE ENCODING GROUP AND IN THE POST BELOW.
    expect.soft(encodingShown()).toBe('binary')
    expect(workspaceName()).toBe('Explorer ▾')
    expect(noticeText()).toBe('put back the program')
    expect(document.activeElement).toBe(view.contentDOM)
    expect(await postedSince(from, PAGE, 'the program’s compile')).toEqual([{ src: PAGE, encoding: 'binary' }])
  })

  /**
   * **THE PAGE'S ENCODING IS THE ONE IN FORCE, NOT THE ONE STORAGE OPENED ON.** `unary` is chosen in the encoding
   * group, and its compile waited for; storage opened on `binary`, which the start-up compile posted and an open
   * falling back as the start-up open does would take.
   */
  it('opens a later link under the encoding chosen since start-up, not the one storage opened on', async () => {
    expect(DEFAULT_ENCODING, 'precondition: unary is not the default encoding').not.toBe('unary')
    expect(runs[0]?.encoding, 'precondition: storage opened on another encoding than the one chosen').not.toBe('unary')
    expect(encodingShown(), 'precondition: the page is on binary').toBe('binary')
    expect(view.state.doc.toString(), 'precondition: the page is on its program').toBe(PAGE)
    let from = runs.length
    await chooseEncoding('unary')
    expect(await postedSince(from, PAGE, 'the compile under unary')).toEqual([{ src: PAGE, encoding: 'unary' }])
    from = runs.length
    location.hash = await encodeLink(LINK)
    const posted = await postedSince(from, LINKED, 'the link’s compile')
    expect(view.state.doc.toString()).toBe(LINKED)
    // SOFT, FOR THE REASON THE FIRST CASE GIVES.
    expect.soft(encodingShown()).toBe('unary')
    expect.soft(posted).toEqual([{ src: LINKED, encoding: 'unary' }])
    expect(noticeText()).toBe(LEFT_OUT)
  })

  /**
   * **NOR THE LAST PROGRAM STORED**, which the case above left under `unary`. `binary` is chosen while storage refuses
   * the program's write, through the storage shim's own `setItem` as the other half does it, so the last program stored
   * stays under `unary` while the encoding group holds `binary`.
   */
  it('opens a link under the encoding chosen while the program’s write is refused, not the last one stored', async () => {
    expect(encodings()[0], 'precondition: binary is not the first encoding').not.toBe('binary')
    expect(encodingShown(), 'precondition: the page is on unary').toBe('unary')
    expect(stored(), 'precondition: the last program stored is under unary').toEqual({
      text: LINKED,
      language: 'redextape',
      currying: 'curried',
      encoding: 'unary',
      width: null,
      listing: 'as-built',
      asmTarget: 'x86-64',
      asmListing: 'as-built',
    })
    let refused = 0
    const setItem = localStorage.setItem
    localStorage.setItem = (key: string, value: string) => {
      if (key !== PROGRAM_STORAGE_KEY) return setItem.call(localStorage, key, value)
      refused += 1
      throw new DOMException('full', 'QuotaExceededError')
    }
    try {
      let from = runs.length
      await chooseEncoding('binary')
      expect(await postedSince(from, LINKED, 'the compile under binary')).toEqual([{ src: LINKED, encoding: 'binary' }])
      expect(refused, 'precondition: the write of that compile is refused').toBe(1)
      expect(stored(), 'precondition: the last program stored is still under unary').toEqual({
        text: LINKED,
        language: 'redextape',
        currying: 'curried',
        encoding: 'unary',
        width: null,
        listing: 'as-built',
        asmTarget: 'x86-64',
        asmListing: 'as-built',
      })
      from = runs.length
      location.hash = await encodeLink({ ...LINK, program: OTHER })
      const posted = await postedSince(from, OTHER, 'the link’s compile')
      expect(view.state.doc.toString()).toBe(OTHER)
      // SOFT, FOR THE REASON THE FIRST CASE GIVES.
      expect.soft(encodingShown()).toBe('binary')
      expect.soft(posted).toEqual([{ src: OTHER, encoding: 'binary' }])
      expect(noticeText()).toBe(LEFT_OUT)
    } finally {
      localStorage.setItem = setItem
    }
  })
})
