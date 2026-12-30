import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { compileCore, encodings, initSync, parseFlags, type Session } from '../../../pkg/redextape_wasm.js'
import { DEFAULT_ENCODING, EXAMPLE_GROUPS } from '../../src/examples'
import { legOfKey, rxmKeyOf } from '../../src/flag-keys'
import { LEGS } from '../../src/legs'
import type { RxmProgram } from '../../src/types'
import {
  acceptsLine,
  DEFAULT_LINE,
  type Family,
  type FlagKind,
  fallbackOf,
  isFlagKind,
  lineFromSettings,
  type OldSettings,
  parseLine,
  refusal,
  setIn,
  takenLine,
  takes,
  wantOf,
  withFlag,
} from '../../src/view-flags'

vi.mock('../../../pkg/redextape_wasm.js', async (importOriginal) => {
  const pkg = await importOriginal<typeof import('../../../pkg/redextape_wasm.js')>()
  return { ...pkg, parseFlags: vi.fn(pkg.parseFlags) }
})

beforeAll(() => {
  initSync({ module: readFileSync(fileURLToPath(new URL('../../../pkg/redextape_wasm_bg.wasm', import.meta.url))) })
})
beforeEach(() => {
  vi.mocked(parseFlags).mockClear()
})

const KINDS: readonly FlagKind[] = ['rxm', 'tm', 'clif', 'llvm', 'asm']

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
  'live-frames',
]

/** White space that `flags.rs` separates tokens at. A regular expression's `\s` leaves out the last. */
const SPACES = [
  ['a tab', '\t'],
  ['U+0085', '\x85'],
] as const

/** What `parseLine` answers for a line it takes. */
function taken(kind: FlagKind, line: string) {
  const parsed = parseLine(kind, line)
  if (!parsed.ok) throw new Error(`${kind} refuses ${JSON.stringify(line)}: ${refusal(kind, parsed)}`)
  return parsed
}

/** The message for a line `parseLine` refuses. */
function refused(kind: FlagKind, line: string): string {
  const parsed = parseLine(kind, line)
  if (parsed.ok) throw new Error(`${kind} takes ${JSON.stringify(line)}`)
  return refusal(kind, parsed)
}

describe('the kinds of view with flags', () => {
  it('are all but λ', () => {
    expect(LEGS.filter(isFlagKind).sort()).toEqual([...KINDS].sort())
    for (const other of ['lambda', 'source', 'toString', '']) expect(isFlagKind(other), other).toBe(false)
  })

  it('each have a default line their parser takes, which is the leg an empty one names', () => {
    expect(DEFAULT_LINE).toEqual({ rxm: '', tm: `--encoding ${DEFAULT_ENCODING}`, clif: '', llvm: '', asm: '' })
    for (const kind of KINDS) expect(taken(kind, DEFAULT_LINE[kind]).key, kind).toBe(taken(kind, '').key)
  })

  it('each want their own leg, whose key its leg and rxm run are read off', () => {
    for (const kind of KINDS) {
      expect(wantOf(kind, '-O2'), kind).toEqual({ view: kind, flags: '-O2' })
      const { key, rxm_key } = taken(kind, '-O2')
      expect(legOfKey(key), key).toBe(kind)
      if (kind !== 'tm') expect(rxmKeyOf(key), key).toBe(rxm_key)
    }
  })
})

describe('parseLine', () => {
  it('gives the key and the settings of a line it takes', () => {
    expect(taken('tm', '--encoding binary --field-width 16')).toMatchObject({
      key: 'tm:0:binary:16',
      rxm_key: 'rxm:0',
      encoding: 'binary',
      field_width: 16,
    })
  })

  /** 504 bytes in 48 tokens, so that a line of 512 is one the parser takes. */
  const long = '--opt known-closures '.repeat(24)

  it('refuses a line over 512 bytes without calling wasm', () => {
    const over = `${long}-O2  -O=2`
    expect(over.length).toBe(513)
    expect(parseLine('rxm', over)).toEqual({ ok: false, kind: 'TooLong' })
    expect(parseLine('rxm', '“'.repeat(171)), 'three bytes a character').toEqual({ ok: false, kind: 'TooLong' })
    expect(parseFlags).not.toHaveBeenCalled()
    expect(parseFlags('rxm', over), 'the parser’s own limit').toEqual({ ok: false, kind: 'TooLong' })
  })

  it('is what acceptsLine answers by', () => {
    expect(acceptsLine('tm', '--encoding binary')).toBe(true)
    expect(acceptsLine('rxm', '--encoding binary')).toBe(false)
    expect(acceptsLine('rxm', '--opt live-frames')).toBe(false)
    expect(acceptsLine('rxm', ' '.repeat(513))).toBe(false)
  })

  it('takes a line of 512 bytes', () => {
    const full = `${long}-O2 -O=2`
    expect(full.length).toBe(512)
    expect(taken('rxm', full).key).toBe(taken('rxm', '-O2').key)
  })

  it('separates flags at any white space', () => {
    for (const [name, space] of SPACES)
      expect(taken('rxm', `-O2${space}--no-opt${space}dce`).key, name).toBe(taken('rxm', '-O2 --no-opt dce').key)
  })

  it('refuses live-frames outside the TM view, however it is written', () => {
    const noEffect = { ok: false, kind: 'NoEffect', pass: 'live-frames' }
    for (const kind of KINDS)
      for (const line of ['--opt live-frames', '-O2 --no-opt live-frames', '--no-opt=live-frames -O1']) {
        if (kind === 'tm') expect(parseLine(kind, line).ok, line).toBe(true)
        else expect(parseLine(kind, line), `${kind} ${line}`).toEqual(noEffect)
      }
    expect(taken('rxm', '-O2').ok, 'a level that has the pass').toBe(true)
  })
})

describe('refusal', () => {
  const everyPass = PASSES.join(', ')
  const passNames = PASSES.filter((pass) => pass !== 'live-frames').join(', ')
  it.each<[FlagKind, string, string]>([
    ['rxm', ' '.repeat(513), 'This line is too long.'],
    ['rxm', '-O2 '.repeat(65), 'This line is too long.'],
    ['rxm', '--foo', 'There is no flag --foo.'],
    ['rxm', 'fast', '“fast” is not a flag.'],
    ['rxm', '--opt', `--opt needs a pass name: ${passNames}.`],
    ['rxm', '--no-opt -O2', `--no-opt needs a pass name: ${passNames}.`],
    ['asm', '--opt', `--opt needs a pass name: ${passNames}.`],
    ['tm', '--opt', `--opt needs a pass name: ${everyPass}.`],
    ['tm', '--no-opt fast', `--no-opt can’t be “fast”. It takes a pass name: ${everyPass}.`],
    ['rxm', '-O', '-O needs 0, 1 or 2.'],
    ['tm', '--encoding', '--encoding needs unary, binary or symbolic.'],
    ['rxm', '-O3', '-O can’t be “3”. It takes 0, 1 or 2.'],
    ['rxm', '--opt-level 3', '--opt-level can’t be “3”. It takes 0, 1 or 2.'],
    ['rxm', '--opt fast', `--opt can’t be “fast”. It takes a pass name: ${passNames}.`],
    ['tm', '--encoding ternary', '--encoding can’t be “ternary”. It takes unary, binary or symbolic.'],
    ['tm', '--field-width 65', '--field-width can’t be “65”. It takes auto or a number from 1 to 64.'],
    ['tm', '--reg-tapes 59', '--reg-tapes can’t be “59”. It takes auto or a number from 1 to 58.'],
    ['clif', '--cranelift-opt fast', '--cranelift-opt can’t be “fast”. It takes none or speed.'],
    ['asm', '--target arm', '--target can’t be “arm”. It takes x86-64 or arm64.'],
    ['rxm', '--optimize=2', '--optimize takes no value.'],
    ['tm', '--encoding unary --encoding binary', '--encoding is there twice.'],
    ['rxm', '--optimize -O2', '--optimize and -O both set the level. Keep one.'],
    ['rxm', '--encoding binary', 'An rxm view doesn’t take --encoding. It is a TM view’s flag.'],
    ['llvm', '--field-width 8', 'An llvm view doesn’t take --field-width. It is a TM view’s flag.'],
    ['clif', '--reg-tapes 3', 'A clif view doesn’t take --reg-tapes. It is a TM view’s flag.'],
    ['tm', '--cranelift-opt speed', 'A TM view doesn’t take --cranelift-opt. It is a clif or asm view’s flag.'],
    ['clif', '--target arm64', 'A clif view doesn’t take --target. It is an asm view’s flag.'],
    ['asm', '--encoding binary', 'An asm view doesn’t take --encoding. It is a TM view’s flag.'],
    ['tm', '--field-width 8', '--field-width needs --encoding unary or binary.'],
    ['tm', '--encoding binary --reg-tapes 3', '--reg-tapes needs --encoding symbolic.'],
    ['rxm', '--reduce', 'An rxm view doesn’t take --reduce. It works only on the command line.'],
    ['rxm', '--opt live-frames', 'live-frames changes only the TM view.'],
  ])('of %s for %j is “%s”', (kind, line, text) => {
    expect(refused(kind, line)).toBe(text)
  })

  it('names values the parser takes: every pass, every encoding and the last of each count', () => {
    const bits = PASSES.map((pass) => taken('tm', `--opt ${pass}`).opt_bits)
    expect(new Set(bits).size, 'a bit each').toBe(PASSES.length)
    expect(
      bits.reduce((all, bit) => all | bit, 0),
      'and -O2 has no other',
    ).toBe(taken('tm', '-O2').opt_bits)
    expect(encodings()).toEqual(['unary', 'binary', 'symbolic'])
    for (const line of ['--encoding binary --field-width 64', '--reg-tapes 58']) taken('tm', line)
  })
})

describe('takes', () => {
  it('lists what each view takes, and no flag it refuses', () => {
    const lines = {
      '--encoding': 'binary',
      '--field-width': 'auto --encoding binary',
      '--reg-tapes': 'auto',
      '--cranelift-opt': 'speed',
      '--target': 'arm64',
      '-O': '2',
      '--opt': 'dce',
      '--no-opt': 'dce',
      '--reduce': '',
    }
    for (const kind of KINDS)
      for (const [flag, value] of Object.entries(lines))
        expect(
          takes(kind)
            .split(/[\s,]+/)
            .includes(flag),
          `${kind} ${flag}`,
        ).toBe(parseLine(kind, `${flag} ${value}`).ok)
  })

  it('lists the passes that change the view', () => {
    for (const kind of KINDS)
      for (const pass of PASSES)
        expect(takes(kind).includes(pass), `${kind} ${pass}`).toBe(parseLine(kind, `--opt ${pass}`).ok)
  })
})

describe('withFlag', () => {
  it.each<[string, Family, string, string]>([
    ['-O1 --opt dce -O2', 'level', '-O0', '-O0 --opt dce'],
    ['--opt dce', 'level', '-O2', '--opt dce -O2'],
    ['', 'target', '--target arm64', '--target arm64'],
    ['--optimize --opt dce', 'level', '-O1', '-O1 --opt dce'],
    ['--opt dce --opt-level 2 --no-opt=tco', 'level', '-O1', '--opt dce -O1 --no-opt=tco'],
    ['-O 1  --target=arm64', 'level', '', '--target=arm64'],
    ['--cranelift-opt none -O2 --cranelift-opt=speed', 'cranelift', '', '-O2'],
    ['--encoding=binary -O2', 'encoding', '', '-O2'],
    ['--encoding binary --field-width 8 -O1', 'encoding', '--encoding symbolic', '--encoding symbolic -O1'],
    ['--encoding binary --field-width 8 -O1', 'encoding', '', '-O1'],
    ['--field-width=8 --encoding binary', 'encoding', '--encoding unary', '--field-width=8 --encoding unary'],
    ['--encoding symbolic --reg-tapes 3', 'encoding', '--encoding unary', '--encoding unary'],
    ['--encoding symbolic --reg-tapes 3', 'encoding', '', '--reg-tapes 3'],
    ['--encoding binary --field-width 8', 'width', '--field-width 16', '--encoding binary --field-width 16'],
  ])('of %j sets the %s to %j', (line, family, text, want) => {
    expect(withFlag(line, family, text)).toBe(want)
  })
})

describe('a line read for its flags', () => {
  it.each(SPACES)('separates them where the parser does, at %s', (_, space) => {
    const line = `-O1${space}--opt${space}dce${space}--encoding${space}binary`
    expect(withFlag(line, 'level', '-O2')).toBe('-O2 --opt dce --encoding binary')
    expect(setIn(line, 'encoding')).toBe('binary')
  })
})

describe('setIn', () => {
  it.each<[string, Family, string]>([
    ['', 'level', ''],
    ['--opt dce', 'level', ''],
    ['-O2', 'level', '2'],
    ['-O=2', 'level', '2'],
    ['-O 1', 'level', '1'],
    ['--opt-level=1', 'level', '1'],
    ['--optimize --opt dce', 'level', '2'],
    ['-O1 --opt-level 0', 'level', '0'],
    ['--encoding=binary --field-width 16', 'encoding', 'binary'],
    ['--encoding=binary --field-width 16', 'width', '16'],
    ['--cranelift-opt speed --cranelift-opt none', 'cranelift', 'none'],
    ['--cranelift-opt speed', 'target', ''],
    ['--target arm64', 'target', 'arm64'],
  ])('reads %j’s %s as %j', (line, family, want) => {
    expect(setIn(line, family)).toBe(want)
  })
})

describe('fallbackOf', () => {
  it.each<[FlagKind, string, Family, string]>([
    ['clif', '-O2', 'cranelift', 'speed'],
    ['clif', '', 'cranelift', 'none'],
    ['asm', '--cranelift-opt none -O1', 'cranelift', 'speed'],
    ['tm', '--encoding binary', 'encoding', DEFAULT_ENCODING],
    ['tm', '--encoding binary --field-width 8', 'encoding', DEFAULT_ENCODING],
    ['tm', '--encoding binary --field-width 8', 'width', 'auto'],
    ['asm', '--target arm64', 'target', 'x86-64'],
    ['rxm', '-O2 --opt dce', 'level', '0'],
    ['asm', '-O1 --target arm64', 'level', '0'],
  ])('of a %s view at %j has the %s %j', (kind, line, family, want) => {
    expect(fallbackOf(kind, line, family)).toBe(want)
  })

  it('is empty for a setting the view, or its machine, does not have', () => {
    expect(fallbackOf('rxm', '', 'encoding')).toBe('')
    expect(fallbackOf('clif', '', 'target')).toBe('')
    expect(fallbackOf('tm', '', 'cranelift')).toBe('')
    expect(fallbackOf('tm', '--encoding symbolic --reg-tapes 3', 'width')).toBe('')
  })
})

describe('lineFromSettings', () => {
  const line = (s: OldSettings) => Object.fromEntries(KINDS.map((kind) => [kind, lineFromSettings(kind, s)]))
  const AS_BUILT = { listing: 'as-built', asmTarget: 'x86-64', asmListing: 'as-built' } as const

  it('gives each kind the flags of its own settings', () => {
    expect(
      line({ encoding: 'unary', width: 16, listing: 'optimized', asmTarget: 'arm64', asmListing: 'optimized' }),
    ).toEqual({
      rxm: '',
      tm: '--encoding unary --field-width 16',
      clif: '--cranelift-opt speed',
      llvm: '',
      asm: '--cranelift-opt speed --target arm64',
    })
  })

  it('leaves out what is at its default', () => {
    expect(line({ encoding: 'binary', width: null, ...AS_BUILT })).toEqual({
      rxm: '',
      tm: '--encoding binary',
      clif: '',
      llvm: '',
      asm: '',
    })
  })

  it('leaves out a width stored beside symbolic', () => {
    expect(lineFromSettings('tm', { encoding: 'symbolic', width: 8, ...AS_BUILT })).toBe('--encoding symbolic')
  })
})

describe('takenLine', () => {
  it('is the line as parsed, or the kind’s default for one the view refuses', () => {
    expect(takenLine('tm', '--encoding unary --field-width 8')).toMatchObject({
      line: '--encoding unary --field-width 8',
      key: 'tm:0:unary:8',
    })
    expect(takenLine('tm', '--encoding symbolic --field-width 8')).toMatchObject({
      line: '--encoding symbolic',
      key: 'tm:0:symbolic:auto',
    })
    expect(takenLine('clif', '--target arm64')).toMatchObject({ line: '', key: 'clif:0:none' })
  })
})

/** Programs for `cse` and `cycle-copies`, in that order: no example has a use for either. */
const FOR_TWO_PASSES: readonly string[] = [
  'fn f(a: Nat, b: Nat) { if a > 2 { f(a - 1, b) } else { (a + b) * (b + a) } } f(3, 1)',
  'fn is_even(n) { if n == 0 { true } else { is_odd(n - 1) } } fn is_odd(n) { if n == 0 { false } else { is_even(n - 1) } } is_even(4) && is_odd(5)',
]

describe('the passes', () => {
  /** Whether `a` and `b` lower `session`'s program to different code. */
  function differ(session: Session, a: string, b: string): boolean {
    const [left, right] = [a, b].map((line) => session.rxmProgramFor(session.ensureRxmFor('rxm', line)) as RxmProgram)
    return JSON.stringify(left) !== JSON.stringify(right)
  }

  it('each change the rxm program of an example, or of a program written for them, but for live-frames', () => {
    const programs = [
      ...EXAMPLE_GROUPS.flatMap(({ language, examples }) => examples.map(({ text }) => ({ language, text }))),
      ...FOR_TWO_PASSES.map((text) => ({ language: 'redextape', text })),
    ]
    const changed = new Set<string>()
    for (const { language, text } of programs) {
      const { session } = compileCore(text, language) as { session: Session | null }
      if (session === null) throw new Error(`no session for ${text}`)
      for (const pass of PASSES)
        if (differ(session, '-O0', `-O0 --opt ${pass}`) || differ(session, '-O2', `-O2 --no-opt ${pass}`))
          changed.add(pass)
      session.free()
    }
    expect(PASSES.filter((pass) => !changed.has(pass))).toEqual(['live-frames'])
  })
})
