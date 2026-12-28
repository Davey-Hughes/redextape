import { parseFlags } from '../../pkg/redextape_wasm.js'
import { DEFAULT_ENCODING } from './examples'
import { asmTargetOfKey, flagsLineForTm, type LegKey, SYMBOLIC, tmEncodingOfKey } from './flag-keys'
import { VIEW_LEG, type ViewKind } from './panes'
import type { StoredProgram } from './program-store'
import type { LegWant, McTarget } from './protocol'

/**
 * A view's compile flags line: what it asks for, why it is refused, and how one flag of it is rewritten. The flags are
 * the command line's, and `redextape-core`'s `flags.rs` alone says what a line means. What is read here is where each
 * flag of a line stands, which holds for a line `parseLine` takes.
 */

/** A view with a flags line of its own: every kind but λ, which has nothing to compile. */
export type FlagKind = Exclude<ViewKind, 'lambda'>

/**
 * The line a view of each kind starts with. The TM's names its machine because the command line, where a copied line
 * may go, has another default.
 */
export const DEFAULT_LINE: Readonly<Record<FlagKind, string>> = {
  rxm: '',
  tm: `--encoding ${DEFAULT_ENCODING}`,
  clif: '',
  llvm: '',
  asm: '',
}

export const isFlagKind = (kind: string): kind is FlagKind => Object.hasOwn(DEFAULT_LINE, kind)

type LevelFlag = '-O' | '--opt-level'
type PassFlag = '--opt' | '--no-opt'
/** The flags that only some views take. */
type OwnFlag = '--encoding' | '--field-width' | '--reg-tapes' | '--cranelift-opt' | '--target'
type ValuedFlag = LevelFlag | PassFlag | OwnFlag
type ViewFlag = ValuedFlag | '--optimize'

/** `parseFlags`' answer for a line it takes. */
export type ParsedFlagsOk = {
  readonly ok: true
  readonly key: LegKey
  readonly rxm_key: LegKey
  readonly opt_bits: number
  readonly encoding: string | null
  readonly field_width: number | null
  readonly cranelift: 'none' | 'speed'
  readonly target: McTarget
}

/**
 * Its answer for a line it refuses, and `parseLine`'s own `NoEffect`. The parser's `UnknownView` is left out, since it
 * knows every `FlagKind`.
 */
export type ParsedFlagsErr = { readonly ok: false } & (
  | { readonly kind: 'TooLong' }
  | { readonly kind: 'Unknown'; readonly token: string }
  | { readonly kind: 'MissingValue'; readonly flag: ValuedFlag }
  | { readonly kind: 'BadValue'; readonly flag: ViewFlag; readonly value: string }
  | { readonly kind: 'Repeated'; readonly flag: ViewFlag }
  | { readonly kind: 'Conflict'; readonly first: ViewFlag; readonly second: ViewFlag }
  | { readonly kind: 'NotTaken'; readonly flag: OwnFlag | '--reduce'; readonly view: FlagKind }
  | {
      readonly kind: 'NotWithEncoding'
      readonly flag: '--field-width' | '--reg-tapes'
      readonly encoding: string | null
    }
  | { readonly kind: 'NoEffect'; readonly pass: typeof TM_PASS }
)

export type ParsedLine = ParsedFlagsOk | ParsedFlagsErr

/** `flags.rs`'s `MAX_LINE_BYTES`. */
const MAX_LINE_BYTES = 512

/**
 * The pass the TM view alone takes: it lays out the machine's `Call` frames. Beside `cycle-copies` it can change a rare
 * program's rxm code too (`OptPass::LiveFrames`), and the other views refuse it all the same.
 */
const TM_PASS = 'live-frames'

/** The flags that set one thing, so that setting it again replaces whichever of them a line has. */
export type Family = 'level' | 'encoding' | 'width' | 'cranelift' | 'target'
const FAMILY: Readonly<Record<Family, readonly string[]>> = {
  level: ['-O', '--opt-level', '--optimize'],
  encoding: ['--encoding'],
  width: ['--field-width'],
  cranelift: ['--cranelift-opt'],
  target: ['--target'],
}

/** One flag of a line, with its value, or `null` for none, and both as they were typed. */
type Unit = { readonly flag: string; readonly value: string | null; readonly text: string }

/** `line`'s flags in order, split as `flags.rs`'s `split_token` and `take_value` split them. */
function unitsOf(line: string): Unit[] {
  const tokens = line.split(/\p{White_Space}+/u).filter((token) => token !== '')
  const units: Unit[] = []
  for (let token = tokens.shift(); token !== undefined; token = tokens.shift()) {
    const attached = /^(-O)=?(.+)$/.exec(token) ?? /^([^=]+)=(.*)$/.exec(token)
    if (attached !== null) {
      units.push({ flag: attached[1] as string, value: attached[2] as string, text: token })
      continue
    }
    const value = tokens[0]?.startsWith('-') === false ? (tokens.shift() as string) : null
    units.push({ flag: token, value, text: value === null ? token : `${token} ${value}` })
  }
  return units
}

/** Whether `line` is past the length the parser reads. */
export const isTooLong = (line: string): boolean =>
  // A UTF-16 unit is at least a byte, so a line of any length costs no more to measure than one at the limit.
  line.length > MAX_LINE_BYTES || new TextEncoder().encode(line).length > MAX_LINE_BYTES

/** `line` as a view of `kind` reads it: its leg's key and its settings, or why it is refused. */
export function parseLine(kind: FlagKind, line: string): ParsedLine {
  if (isTooLong(line)) return { ok: false, kind: 'TooLong' }
  const parsed = parseFlags(kind, line) as ParsedLine
  if (parsed.ok && kind !== 'tm' && unitsOf(line).some(({ value }) => value === TM_PASS))
    return { ok: false, kind: 'NoEffect', pass: TM_PASS }
  return parsed
}

/**
 * Whether a view of `kind` takes `line`. A reader of stored lines is handed it, so that its tests need wasm built but
 * not initialised.
 */
export type AcceptsLine = (kind: FlagKind, line: string) => boolean

/** This build's `AcceptsLine`, for use once wasm is initialised. */
export const acceptsLine: AcceptsLine = (kind, line) => parseLine(kind, line).ok

/** The leg a view of `kind` draws at `line`. */
export const wantOf = (kind: FlagKind, line: string): LegWant => ({ view: VIEW_LEG[kind], flags: line })

/**
 * `line` with `family` set by `text`, a flag and its value: in place of the family's first flag, without its later
 * ones, or at the end if it has none. An empty `text` takes the family out.
 *
 * Another encoding also takes out the flag its machine refuses, so that a line the parser takes stays one.
 */
export function withFlag(line: string, family: Family, text: string): string {
  const units = unitsOf(line)
  const first = units.findIndex(({ flag }) => FAMILY[family].includes(flag))
  const kept = units.flatMap((unit, i) => {
    if (i === first) return text === '' ? [] : [text]
    return FAMILY[family].includes(unit.flag) ? [] : [unit.text]
  })
  if (first < 0 && text !== '') kept.push(text)
  const rewritten = kept.join(' ')
  if (family !== 'encoding') return rewritten
  const machine = setIn(rewritten, 'encoding') || DEFAULT_ENCODING
  const misplaced = machine === SYMBOLIC ? '--field-width' : '--reg-tapes'
  return unitsOf(rewritten)
    .filter(({ flag }) => flag !== misplaced)
    .map((unit) => unit.text)
    .join(' ')
}

/** The value `line` itself gives `family`, the last of several as the parser has it, or `''` where it gives none. */
export function setIn(line: string, family: Family): string {
  const last = unitsOf(line).findLast(({ flag }) => FAMILY[family].includes(flag))
  return last?.flag === '--optimize' ? '2' : (last?.value ?? '')
}

/**
 * The value `family` has in a view of `kind` once `line` leaves it out, or `''` for one the view, or the line's
 * machine, does not have. Read from the key the parser gives the rest of the line, since a default can follow another
 * flag: Cranelift's follows the level.
 */
export function fallbackOf(kind: FlagKind, line: string, family: Family): string {
  const keyOf = (rest: string): LegKey => {
    const parsed = parseLine(kind, rest)
    return parsed.ok ? parsed.key : ''
  }
  // A key has the passes that run and no level, so the default is the level that gives an empty line's key.
  if (family === 'level') return ['0', '1', '2'].find((level) => keyOf(`-O${level}`) === keyOf('')) ?? ''
  const key = keyOf(withFlag(line, family, ''))
  const [leg, , setting = '', last = ''] = key.split(':')
  switch (family) {
    case 'encoding':
      return tmEncodingOfKey(key) ?? ''
    case 'width':
      return leg === 'tm' && setting !== SYMBOLIC ? last : ''
    case 'cranelift':
      return leg === 'clif' || leg === 'asm' ? setting : ''
    case 'target':
      return asmTargetOfKey(key) ?? ''
  }
}

const PASSES = [
  'copy-prop',
  'const-fold',
  'cse',
  'jump-thread',
  'dce',
  'reg-share',
  'known-closures',
  'inline',
  'tco',
  'cycle-copies',
  TM_PASS,
] as const

const passesOf = (kind: FlagKind): string => PASSES.filter((pass) => kind === 'tm' || pass !== TM_PASS).join(', ')

const VALUES: Readonly<Record<LevelFlag | OwnFlag, string>> = {
  '-O': '0, 1 or 2',
  '--opt-level': '0, 1 or 2',
  '--encoding': 'unary, binary or symbolic',
  '--field-width': 'auto or a number from 1 to 64',
  '--reg-tapes': 'auto or a number from 1 to 58',
  '--cranelift-opt': 'none or speed',
  '--target': 'x86-64 or arm64',
}

const OWN_FLAGS: Readonly<Record<FlagKind, readonly OwnFlag[]>> = {
  rxm: [],
  tm: ['--encoding', '--field-width', '--reg-tapes'],
  clif: ['--cranelift-opt'],
  llvm: [],
  asm: ['--cranelift-opt', '--target'],
}

const WHERE_TAKEN: Readonly<Record<OwnFlag | '--reduce', string>> = {
  '--encoding': 'It is a TM view’s flag.',
  '--field-width': 'It is a TM view’s flag.',
  '--reg-tapes': 'It is a TM view’s flag.',
  '--cranelift-opt': 'It is a clif or asm view’s flag.',
  '--target': 'It is an asm view’s flag.',
  '--reduce': 'It works only on the command line.',
}

const A_VIEW: Readonly<Record<FlagKind, string>> = {
  rxm: 'An rxm view',
  tm: 'A TM view',
  clif: 'A clif view',
  llvm: 'An llvm view',
  asm: 'An asm view',
}

/** What `flag` takes in a view of `kind`. */
const valuesOf = (kind: FlagKind, flag: ValuedFlag): string =>
  flag === '--opt' || flag === '--no-opt' ? `a pass name: ${passesOf(kind)}` : VALUES[flag]

/** Why a view of `kind` refuses a line, as it says it. */
export function refusal(kind: FlagKind, e: ParsedFlagsErr): string {
  switch (e.kind) {
    case 'TooLong':
      return 'This line is too long.'
    case 'Unknown':
      return e.token.startsWith('-') ? `There is no flag ${e.token}.` : `“${e.token}” is not a flag.`
    case 'MissingValue':
      return `${e.flag} needs ${valuesOf(kind, e.flag)}.`
    case 'BadValue':
      if (e.flag === '--optimize') return `${e.flag} takes no value.`
      return `${e.flag} can’t be “${e.value}”. It takes ${valuesOf(kind, e.flag)}.`
    case 'Repeated':
      return `${e.flag} is there twice.`
    case 'Conflict':
      return `${e.first} and ${e.second} both set the level. Keep one.`
    case 'NotTaken':
      return `${A_VIEW[e.view]} doesn’t take ${e.flag}. ${WHERE_TAKEN[e.flag]}`
    case 'NotWithEncoding':
      return `${e.flag} needs --encoding ${e.flag === '--field-width' ? 'unary or binary' : SYMBOLIC}.`
    case 'NoEffect':
      return `${e.pass} changes only the TM view.`
  }
}

/** What a view of `kind` takes, a flag to a line: its box's tooltip. */
export function takes(kind: FlagKind): string {
  return [
    'Compile flags for this view:',
    `-O ${VALUES['-O']}`,
    `--opt or --no-opt and a pass name: ${passesOf(kind)}`,
    ...OWN_FLAGS[kind].map((flag) => `${flag} ${VALUES[flag]}`),
  ].join('\n')
}

/** A line a view takes, with what the parser gives for it. */
export type TakenLine = ParsedFlagsOk & { readonly line: string }

/** `line` as a view of `kind` runs it, or the kind's default where the view refuses it: no refused line is run. */
export function takenLine(kind: FlagKind, line: string): TakenLine {
  const parsed = parseLine(kind, line)
  return parsed.ok ? { ...parsed, line } : takenLine(kind, DEFAULT_LINE[kind])
}

/** The settings a stored program has for all its views at once. */
export type OldSettings = Pick<StoredProgram, 'encoding' | 'width' | 'listing' | 'asmTarget' | 'asmListing'>

/** The line that gives a view of `kind` what `s` gave it. */
export function lineFromSettings(kind: FlagKind, s: OldSettings): string {
  if (kind === 'tm') return flagsLineForTm(s.encoding, s.width)
  const flags: string[] = []
  if ((kind === 'clif' ? s.listing : kind === 'asm' ? s.asmListing : 'as-built') === 'optimized')
    flags.push('--cranelift-opt speed')
  if (kind === 'asm' && s.asmTarget === 'arm64') flags.push('--target arm64')
  return flags.join(' ')
}
