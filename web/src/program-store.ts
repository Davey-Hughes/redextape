/**
 * THE PROGRAM, KEPT ACROSS RELOADS — Plan 7 part 6a spec §4.3: the source editor's text, its language and its currying,
 * stored as the workspace is, under a key of its own. What its runs are compiled under is each view's flags, in the
 * workspace; a program stored before views had flags has those settings itself.
 *
 * **VERSIONED AND VALIDATED AS THE OTHER STORES ARE, AND A REFUSAL IS SILENT.** `parseProgram` answers `null` for
 * anything it will not take, and `null` reads exactly as a first visit does: the app opens on the first-load example.
 * A stored program cannot be told from a hand-edited one or one a later version wrote, and a banner on every load
 * after a format change would be worse than what it reports.
 *
 * **THE ENCODINGS AND WIDTHS ARE PARAMETERS** rather than read from the wasm module, so the node tests of this file
 * need it built but not initialised. `main.ts` hands in `encodings()` and `fieldWidths()`.
 */

import { DEFAULT_ENCODING } from './examples'
import { listedWidth } from './field-width'
import { type Currying, knownCurrying, knownLanguage, type LanguageId } from './lsp-protocol'
import { knownListing, knownTarget, type Listing, type McTarget } from './protocol'
import type { OldSettings } from './view-flags'

/** The `localStorage` key, namespaced for the reason `appearance.ts`'s `STORAGE_KEY` gives. */
export const PROGRAM_STORAGE_KEY = 'redextape.program'

/**
 * Bumped when the stored shape changes. A mismatch falls back to the first-load example rather than migrating.
 *
 * **`width` NEEDS NO BUMP** (the TM width design, decision 14): it is written only when pinned, and a payload without
 * it means auto, so an auto program's payload has no `width` and every version-1 payload reads as the program it
 * stored. A bump would send every version-1 program back to the first-load example. **NOR DO `listing`, `language` AND
 * `currying`**, for the same reason: each is written only when it is not the default, and a payload without them is as
 * built, redextape, and curried.
 */
export const PROGRAM_VERSION = 1

/**
 * A program with the settings it had for all its views at once, before each had flags: its text and language, how its
 * functions take their arguments, which only rxML's can do all at once, the encoding it compiles under, its width,
 * `null` for auto, the listing its CLIF views show, and its asm views' target and listing.
 */
export type StoredProgram = {
  readonly text: string
  readonly language: LanguageId
  readonly currying: Currying
  readonly encoding: string
  readonly width: number | null
  readonly listing: Listing
  readonly asmTarget: McTarget
  readonly asmListing: Listing
}

/** The language and currying as stored, each left out at its default. */
const writtenModes = (language: LanguageId | undefined, currying: Currying | undefined) => ({
  ...(language === undefined || language === 'redextape' ? {} : { language }),
  ...(currying === 'all-at-once' ? { currying } : {}),
})

/**
 * What a program or a link says in place of its settings where the flags of the workspace beside it have them: `flags`
 * is the mark, and `encoding` is no setting. A page that does not know the mark refuses a program with no encoding, or
 * with one it lacks, so it is `binary`, which every page has, and not `DEFAULT_ENCODING`.
 */
export const SETTINGS_IN_FLAGS = { encoding: 'binary', flags: true } as const

/** Whether a stored or linked program has `SETTINGS_IN_FLAGS`' mark. */
export const settingsInFlags = (stored: Readonly<Record<string, unknown>>): boolean =>
  stored.flags === SETTINGS_IN_FLAGS.flags

/** `program` as stored beside a workspace that has each view's flags. */
export function serializeProgramBesideFlags(program: {
  readonly text: string
  readonly language?: LanguageId | undefined
  readonly currying?: Currying | undefined
}): string {
  return JSON.stringify({
    version: PROGRAM_VERSION,
    text: program.text,
    ...SETTINGS_IN_FLAGS,
    ...writtenModes(program.language, program.currying),
  })
}

/** A program apart from its settings: what it is stored as beside a workspace that has each view's flags. */
export type ProgramText = Pick<StoredProgram, 'text' | 'language' | 'currying'>

/** The settings that give every view its default line, which a page with nothing stored opens at. */
export const DEFAULT_SETTINGS: OldSettings = {
  encoding: DEFAULT_ENCODING,
  width: null,
  listing: 'as-built',
  asmTarget: 'x86-64',
  asmListing: 'as-built',
}

/**
 * The stored program, or `null` for a missing key, text that is not JSON, another version, a `text` that is not a
 * string, or an `encoding` that is not one of `encodings` where it is a setting (`SETTINGS_IN_FLAGS`).
 *
 * **A `width` THAT IS NOT ONE OF `widths` READS AS AUTO, AND REFUSES NOTHING** (decision 15): refusing the program
 * would lose its text over a field that only says how its TM runs. **A `listing` IT DOES NOT KNOW READS AS BUILT**, for
 * the same reason: it only says which listing the program's CLIF views show. Unrecognized `asmTarget`/`asmListing`
 * values fall back to `'x86-64'`/`'as-built'` for the same reason. **A `language` IT DOES NOT KNOW READS AS
 * redextape**: the text may not compile as that, but it is kept. **A `currying` IT DOES NOT KNOW READS AS CURRIED**,
 * for the width's reason.
 */
export function parseProgram(
  raw: string | null,
  encodings: readonly string[],
  widths: readonly number[],
): StoredProgram | null {
  if (raw === null) return null
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    return null
  }
  if (typeof parsed !== 'object' || parsed === null) return null
  const stored = parsed as Record<string, unknown>
  if (stored.version !== PROGRAM_VERSION) return null
  if (typeof stored.text !== 'string') return null
  const program = {
    text: stored.text,
    language: knownLanguage(stored.language) ?? 'redextape',
    currying: knownCurrying(stored.currying) ?? 'curried',
  }
  // THE DEFAULTS, so that a view the workspace has no line for opens on its own, not on the encoding other pages read.
  if (settingsInFlags(stored)) return { ...program, ...DEFAULT_SETTINGS }
  if (typeof stored.encoding !== 'string' || !encodings.includes(stored.encoding)) return null
  return {
    ...program,
    encoding: stored.encoding,
    width: listedWidth(stored.width, widths),
    listing: knownListing(stored.listing) ?? 'as-built',
    asmTarget: knownTarget(stored.asmTarget) ?? 'x86-64',
    asmListing: knownListing(stored.asmListing) ?? 'as-built',
  }
}

/**
 * **THE KEY NO PART OF THE APP READS, REMOVED AT EVERY START-UP.** A tab still running an older build can write it
 * again, so a removal made once behind a flag would leave it. Silent when the storage refuses, as a failed read of the
 * program is: a key left behind costs its bytes and nothing else.
 *
 * **IT READS `localStorage` INSIDE ITS `try`**, for the reason `editor-prefs.ts`'s `readFormatOnBlur` gives: where site
 * data is blocked the getter itself throws, and a default parameter would read it before the `try` begins.
 */
export function forgetCopies(store?: Storage): void {
  try {
    ;(store ?? localStorage).removeItem('redextape.buffers')
  } catch {
    // Nothing reads the key, so a storage that refuses leaves nothing to put right.
  }
}
