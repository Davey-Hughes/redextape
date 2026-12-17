import { invertedEffects, isolateHistory } from '@codemirror/commands'
import {
  Compartment,
  EditorState,
  type Extension,
  StateEffect,
  StateField,
  Transaction,
  type TransactionSpec,
} from '@codemirror/state'
import type { ViewUpdate } from '@codemirror/view'
import type { Currying, LanguageId } from './lsp-protocol'

/**
 * HOW THE SOURCE EDITOR'S PROGRAM IS READ, CARRIED BY ITS UNDO HISTORY: its language, and the mode its functions take
 * their arguments in. Text means nothing without its language, and an rxML program can compile in one mode alone, so the
 * editor's own undo, stepping back over a program put in place of another, has to put back all three. The history keeps
 * effects beside the changes they came with: undo, redo and vim's `u` each dispatch one of these with the text.
 *
 * **WHAT FOLLOWS A CHANGE FOLLOWS THE EFFECT, NOT THE GESTURE**: the colours here, and the rest from `readingSetBy`,
 * which `main.ts`'s update listener asks of every update. So no way of changing either has steps of its own to forget.
 */
export type Reading = { readonly language: LanguageId; readonly currying: Currying }

const setReading = StateEffect.define<Reading>()

/** What `tr` sets, or `undefined`: one at most, since each transaction that sets one is made here on its own. */
const setIn = (tr: Transaction): Reading | undefined => tr.effects.find((e) => e.is(setReading))?.value

/**
 * The reading in force. **IN THE STATE, SO THAT AN INVERSE IS MADE FROM WHAT THE CHANGE FOUND**: a mode chosen since the
 * program was put in is no step of its own, and the step over the program still has to put it back.
 */
const inForce = StateField.define<Reading>({
  create: () => ({ language: 'redextape', currying: 'curried' }),
  update: (now, tr) => setIn(tr) ?? now,
})

/** How `state`'s program is read. */
export const readingOf = (state: EditorState): Reading => state.field(inForce)

/** One for the module, for the reasons `editor-keymap.ts`'s has: it names a slot, and holds no editor's contents. */
const colours = new Compartment()

/**
 * What an editor being built on a program read as `reading` puts in its extension list: the reading, its inverse in the
 * history, and `colourFor`'s colours, which follow the language.
 */
export const readingSlot = (reading: Reading, colourFor: (language: LanguageId) => Extension): Extension => [
  inForce.init(() => reading),
  colours.of(colourFor(reading.language)),
  invertedEffects.of((tr) => (setIn(tr) === undefined ? [] : [setReading.of(readingOf(tr.startState))])),
  EditorState.transactionExtender.of((tr) => {
    const language = setIn(tr)?.language
    // NO NEW COLOURER FOR THE LANGUAGE ALREADY IN FORCE: one starts with nothing parsed, and the text would flash.
    if (language === undefined || language === readingOf(tr.startState).language) return null
    return { effects: colours.reconfigure(colourFor(language)) }
  }),
]

/**
 * `state`'s whole document replaced by `program`'s text, read as `program` says.
 *
 * **A STEP OF ITS OWN IN THE HISTORY**, which otherwise joins edits made close together: an undo would take back what
 * was typed just before the replacement along with it.
 *
 * **IT CARRIES THE READING WHERE THAT DOES NOT CHANGE TOO**, since the mode can be changed by hand before the step back.
 */
export const programReplacement = (
  state: EditorState,
  { text, language, currying }: Reading & { readonly text: string },
): TransactionSpec => ({
  changes: { from: 0, to: state.doc.length, insert: text },
  effects: setReading.of({ language, currying }),
  annotations: isolateHistory.of('full'),
})

/**
 * `state`'s program read in the mode `currying`, chosen by hand. **NO STEP IN THE HISTORY**, as no encoding or width
 * chosen is: the next undo takes back an edit, and not the choice.
 */
export const curryingChoice = (state: EditorState, currying: Currying): TransactionSpec => ({
  effects: setReading.of({ language: readingOf(state).language, currying }),
  annotations: Transaction.addToHistory.of(false),
})

/** How `update` set the program to be read, or `null` where it set nothing. */
export const readingSetBy = (update: Pick<ViewUpdate, 'transactions'>): Reading | null =>
  update.transactions.map(setIn).findLast((reading) => reading !== undefined) ?? null
