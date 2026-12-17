import { history, redo, undo } from '@codemirror/commands'
import { EditorState, Facet, type Transaction } from '@codemirror/state'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  curryingChoice,
  programReplacement,
  type Reading,
  readingOf,
  readingSetBy,
  readingSlot,
} from '../../src/editor-language'
import type { Currying, LanguageId } from '../../src/lsp-protocol'

/**
 * The language and the mode in the editor's undo history (`editor-language.ts`), on a state with no view: what each
 * transaction says it set the program to be read as, and whose colours the state is left with.
 * `example-language-undo.test.ts` and `currying.test.ts` in the browser tier hold what the app makes of it.
 */

/** Stands for a colourer, which needs a page: the language whose colours are in force. */
const colours = Facet.define<LanguageId>()
const colourFor = vi.fn((language: LanguageId) => colours.of(language))

const RXT: Reading = { language: 'redextape', currying: 'curried' }
const RXC: Reading = { language: 'redextape_c', currying: 'curried' }
const RXML: Reading = { language: 'redextape_ml', currying: 'curried' }
const AT_ONCE: Reading = { language: 'redextape_ml', currying: 'all-at-once' }

let state: EditorState
/** The last transaction. */
let last: Transaction

const dispatch = (tr: Transaction): void => {
  last = tr
  state = tr.state
}
const type = (text: string): void =>
  dispatch(state.update({ changes: { from: state.doc.length, insert: text }, userEvent: 'input.type' }))
const replace = (text: string, reading: Reading): void =>
  dispatch(state.update(programReplacement(state, { text, ...reading })))
const choose = (currying: Currying): void => dispatch(state.update(curryingChoice(state, currying)))
const undone = (): boolean => undo({ state, dispatch })
const redone = (): boolean => redo({ state, dispatch })
/** The text, the colours in force, and how the last transaction set the program to be read. */
const now = () => ({
  text: state.doc.toString(),
  colours: state.facet(colours),
  set: readingSetBy({ transactions: [last] }),
})

beforeEach(() => {
  // ONE INSTANT FOR THE WHOLE CASE, so every edit is inside the time the history joins edits over.
  vi.useFakeTimers({ now: 1_000_000, toFake: ['Date'] })
  state = EditorState.create({ doc: 'let x = 1;', extensions: [history(), readingSlot(RXT, colourFor)] })
  colourFor.mockClear()
  return () => vi.useRealTimers()
})

describe('a program put in another language', () => {
  it('sets the language and its colours with the text, and undo and redo do each the same', () => {
    replace('nat main() {}', RXC)
    expect(now()).toEqual({ text: 'nat main() {}', colours: ['redextape_c'], set: RXC })
    expect(undone()).toBe(true)
    expect(now()).toEqual({ text: 'let x = 1;', colours: ['redextape'], set: RXT })
    expect(redone()).toBe(true)
    expect(now()).toEqual({ text: 'nat main() {}', colours: ['redextape_c'], set: RXC })
  })

  it('is a step of its own between the edits made with it', () => {
    type(' x')
    replace('nat main() {}', RXC)
    type(' // c')
    undone()
    expect(now()).toEqual({ text: 'nat main() {}', colours: ['redextape_c'], set: null })
    undone()
    expect(now()).toEqual({ text: 'let x = 1; x', colours: ['redextape'], set: RXT })
    undone()
    expect(now()).toEqual({ text: 'let x = 1;', colours: ['redextape'], set: null })
  })

  it('steps back through each of two, one language at a time', () => {
    replace('nat main() {}', RXC)
    replace('let main = 1', RXML)
    undone()
    expect(now()).toEqual({ text: 'nat main() {}', colours: ['redextape_c'], set: RXC })
    undone()
    expect(now()).toEqual({ text: 'let x = 1;', colours: ['redextape'], set: RXT })
  })

  it.each(['', 'same'])('sets the language where the text is the same: %j', (text) => {
    replace(text, RXT)
    replace(text, RXML)
    expect(now()).toEqual({ text, colours: ['redextape_ml'], set: RXML })
    undone()
    expect(now()).toEqual({ text, colours: ['redextape'], set: RXT })
  })
})

/** **NO NEW COLOURER FOR THE LANGUAGE ALREADY IN FORCE**: one starts with nothing parsed, and the text would flash. */
it('keeps the colours of a program put in the same language', () => {
  replace('let y = 2;', RXT)
  expect(now()).toEqual({ text: 'let y = 2;', colours: ['redextape'], set: RXT })
  undone()
  expect(now()).toEqual({ text: 'let x = 1;', colours: ['redextape'], set: RXT })
  expect(colourFor).not.toHaveBeenCalled()
})

/**
 * **A MODE CHOSEN BY HAND IS NO STEP, AND EVERY STEP OVER A PROGRAM PUTS BACK THE ONE IT LAST HAD**: what it had when it
 * was replaced or stepped away from, and not what it was put in with.
 */
describe('the mode', () => {
  it('goes with the program, in one language too, as its text does', () => {
    replace('let main = 1', AT_ONCE)
    replace('let main = 2', RXML)
    expect(now().set).toEqual(RXML)
    undone()
    expect(now()).toEqual({ text: 'let main = 1', colours: ['redextape_ml'], set: AT_ONCE })
    redone()
    expect(now()).toEqual({ text: 'let main = 2', colours: ['redextape_ml'], set: RXML })
  })

  it('chosen, is heard and in force, and is no step back', () => {
    replace('let main = 1', RXML)
    choose('all-at-once')
    expect(now()).toEqual({ text: 'let main = 1', colours: ['redextape_ml'], set: AT_ONCE })
    expect(readingOf(state)).toEqual(AT_ONCE)
    undone()
    expect(now(), 'the step over the program, and not over the choice').toEqual({
      text: 'let x = 1;',
      colours: ['redextape'],
      set: RXT,
    })
  })

  it('chosen since a program was put in, is the one a redo brings back', () => {
    replace('let main = 1', RXML)
    replace('let main = 2', RXML)
    choose('all-at-once')
    undone()
    expect(now().set, 'the program before had not been changed').toEqual(RXML)
    redone()
    expect(now()).toEqual({ text: 'let main = 2', colours: ['redextape_ml'], set: AT_ONCE })
  })

  it('chosen before a replacement, or after the step back over it, is the one the next step back brings', () => {
    replace('let main = 1', RXML)
    choose('all-at-once')
    replace('let main = 2', RXML)
    undone()
    expect(now()).toEqual({ text: 'let main = 1', colours: ['redextape_ml'], set: AT_ONCE })
    choose('curried')
    redone()
    undone()
    expect(now()).toEqual({ text: 'let main = 1', colours: ['redextape_ml'], set: RXML })
  })

  it('stays through an edit and the step back over it', () => {
    replace('let main = 1', RXML)
    choose('all-at-once')
    type('0')
    undone()
    expect(now()).toEqual({ text: 'let main = 1', colours: ['redextape_ml'], set: null })
    expect(readingOf(state)).toEqual(AT_ONCE)
  })
})
