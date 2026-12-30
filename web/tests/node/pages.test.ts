import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { KeyBinding } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { compile, initSync, type Session } from '../../../pkg/redextape_wasm.js'
import { CYCLE } from '../../src/arrangements'
import { switchKey, tabKeymap } from '../../src/editor-tab'
import { DEFAULT_ENCODING, EXAMPLE_ENCODINGS, FIRST_LOAD } from '../../src/examples'
import { HEADER_ORDER, KIND_WORD, LAYOUT_STORAGE_KEY, MOVE_DIRECTIONS } from '../../src/layout'
import { LINK_KEY } from '../../src/link-wiring'
import { navKeymap } from '../../src/lsp-nav'
import { CURRYING_MODES, CURRYING_NAME, CURRYING_SETTING } from '../../src/lsp-protocol'
import {
  PROGRAM_STORAGE_KEY,
  type ProgramText,
  SETTINGS_IN_FLAGS,
  serializeProgramBesideFlags,
} from '../../src/program-store'
import { TM_RADIUS } from '../../src/protocol'
import { StateIndex } from '../../src/state-table'
import type { SymbolicTapeKind, TmProgram, TmState } from '../../src/types'
import { fallbackOf, isFlagKind, takes } from '../../src/view-flags'
import { HINT_ROWS, PREFIX, PREFIX_LABEL, VIEW_KEYS } from '../../src/view-keys'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import { REMOVED_HELP_WORDS } from '../removed-wording'
import { readRelative } from './read-fixture'

/** The four pages beside the app (about pages design §4), each as the build reads it. */
const PAGES = ['about', 'help', 'licences', 'privacy'] as const
const html = (name: string): string => readRelative(`../../${name}.html`)

/** What the help page has between an element's tags, `<tag id>`. */
const inner = (id: string, tag = 'p'): string =>
  new RegExp(`<${tag} id="${id}">([\\s\\S]*?)</${tag}>`).exec(html('help'))?.[1] ?? ''

/** `markup` as a reader has it: its tags gone, and each run of white space one space. */
const read = (markup: string): string =>
  markup
    .replace(/<[^>]+>/g, '')
    .replace(/\s+/g, ' ')
    .trim()

/** An element of the help page as a reader has it. */
const prose = (id: string, tag = 'p'): string => read(inner(id, tag))

/**
 * The `data-key` of every row in `#id`'s table on `page`.
 *
 * **EVERY ROW OF THE BODY HAS ONE, OR THIS THROWS.** The tests below hold a table to a list by its rows' keys, and a
 * row written with no `data-key` would be a row none of them read: the page could list a key the app does not have.
 */
function tableKeys(page: string, id: string): string[] {
  const table = new RegExp(`<table id="${id}">([\\s\\S]*?)</table>`).exec(html(page))?.[1]
  if (table === undefined) throw new Error(`${page}.html has no table #${id}`)
  const body = /<tbody>([\s\S]*?)<\/tbody>/.exec(table)?.[1]
  if (body === undefined) throw new Error(`${page}.html's table #${id} has no body`)
  const keys = [...body.matchAll(/<tr data-key="([^"]+)">/g)].map((m) => m[1] ?? '')
  const rows = [...body.matchAll(/<tr[\s>]/g)].length
  if (rows !== keys.length)
    throw new Error(`${page}.html's table #${id} has ${rows} rows, and ${keys.length} of them have a data-key`)
  return keys
}

describe('the pages beside the app', () => {
  /** Each page links the other three and itself, in one order, marking its own as the current page. */
  it.each(PAGES)('%s.html carries the shared nav, marking itself', (name) => {
    const nav = /<nav class="page-nav" aria-label="pages">([\s\S]*?)<\/nav>/.exec(html(name))?.[1] ?? ''
    expect([...nav.matchAll(/href="\/([a-z]+)\.html"/g)].map((m) => m[1])).toEqual([...PAGES])
    expect([...nav.matchAll(/href="\/([a-z]+)\.html" aria-current="page"/g)].map((m) => m[1])).toEqual([name])
  })

  /** What `pages.ts`'s `initPage` fills: the copyright line, the build and the source link. */
  it.each(PAGES)('%s.html has the shared footer, with the copyright year as the HTML writes it', (name) => {
    const foot = /<footer class="page-foot">([\s\S]*?)<\/footer>/.exec(html(name))?.[1] ?? ''
    expect(foot).toContain('<span data-copyright>© 2026 Davey Hughes</span>')
    expect(foot).toContain('<span data-build>dev build</span>')
    expect(foot).toContain('<a data-source href="https://github.com/Davey-Hughes/redextape">source</a>')
    expect(html(name)).toMatch(/import \{ initPage \} from '\/src\/pages\.ts'/)
  })
})

describe('the help page', () => {
  /**
   * **THE EDITOR TABLE IS THE SOURCE EDITOR'S OWN BINDINGS, NO MORE AND NO FEWER**: every key `navKeymap` and
   * `tabKeymap` bind, with Shift where a binding has a `shift` command, and `LINK_KEY`. A key added to any of them
   * without a row, or a row left behind by a removed key, fails here.
   */
  it("lists exactly the app's own editor keys", () => {
    const nav = navKeymap({ uri: () => undefined, client: () => undefined, reveal: () => {}, notify: () => {} })
    const keys = (b: KeyBinding) => [b.key, ...(b.shift === undefined ? [] : [`Shift-${b.key}`])]
    const bound = [...nav.flatMap(keys), LINK_KEY, ...tabKeymap({ say: () => {} }).flatMap(keys)]
    expect(tableKeys('help', 'editor-keys').sort()).toEqual(bound.sort())
  })

  /**
   * **EACH ROW SHOWS THE KEY IT IS FILED UNDER.** The test above reads only `data-key`; this reads the keys a reader
   * sees — the row's first cell, before any parenthesised alternative — and spells them as CodeMirror does, with
   * `Mod` shown as `Ctrl` and a letter in capitals, as a keyboard prints it.
   */
  it('shows each row the key it is filed under', () => {
    const table = /<table id="editor-keys">([\s\S]*?)<\/table>/.exec(html('help'))?.[1] ?? ''
    const rows = [...table.matchAll(/<tr data-key="([^"]+)"><td>([\s\S]*?)<\/td>/g)]
    expect(rows.length).toBe(tableKeys('help', 'editor-keys').length)
    for (const [, key, cell] of rows) {
      const before = (cell ?? '').split(' (')[0] ?? ''
      const shown = [...before.matchAll(/<kbd>([^<]+)<\/kbd>/g)].map((m) => m[1]).join('-')
      expect(shown, key).toBe(
        (key ?? '').replace(/^Mod-/, 'Ctrl-').replace(/-([a-z])$/, (_, letter: string) => `-${letter.toUpperCase()}`),
      )
    }
  })

  /**
   * **THE PAGE NAMES THE SWITCH THE EDITOR SAYS**, on either platform, so a reader and a listener press the same
   * keys.
   */
  it('names the way out of the editor as the editor says it', () => {
    const kbd = (keys: string) =>
      keys
        .split('+')
        .map((k) => `<kbd>${k}</kbd>`)
        .join('+')
    const row = /<tr data-key="Ctrl-m"><td>([\s\S]*?)<\/td>/.exec(html('help'))?.[1] ?? ''
    expect(row).toBe(`${kbd(switchKey(false))} (${kbd(switchKey(true))} on a Mac)`)
    const leave = /<p id="editor-leave">([\s\S]*?)<\/p>/.exec(html('help'))?.[1] ?? ''
    expect(leave.replace(/\s+/g, ' ')).toContain(
      `press <kbd>Escape</kbd> and then <kbd>Tab</kbd>, or ${kbd(switchKey(false))} (${kbd(switchKey(true))} on a Mac)`,
    )
  })

  /**
   * **EVERY ROW NAMES THE SOURCE EDITOR AS WHERE ITS KEY WORKS**: it is the one editor the app builds, so a row naming
   * any other place sends a reader looking for an editor that is not there.
   */
  it('names the source editor as where each key works', () => {
    const table = /<table id="editor-keys">([\s\S]*?)<\/table>/.exec(html('help'))?.[1] ?? ''
    const third = /<tr data-key="[^"]+">(?:<td>[\s\S]*?<\/td>){2}<td>([\s\S]*?)<\/td><\/tr>/g
    const where = [...table.matchAll(third)].map((m) => m[1])
    expect(where).toEqual(tableKeys('help', 'editor-keys').map(() => 'the source editor'))
  })

  /**
   * **THE STEP CONTROLS' PASSAGE SAYS WHAT EACH CONTROL DOES TO A RUN** (hidden-recording spec §4.3): the window of kept
   * steps, and ⏵ past the step cap where ▶ and ⏭ stop. The paragraph on the result follows it unchanged.
   */
  it('words the step controls as the strings say, and none of the removed words', () => {
    const passage = [
      'Step it with the step controls: ▶ one step forward, ◀ one step back, ↺ back to step 0, ⏭ to the end, and play and',
      'pause at the chosen speed. Each view keeps its most recent steps and drops earlier ones as a run goes on: ◀ stops at',
      'the oldest step kept, where the step line says earlier steps dropped, and ↺ runs the view again from step 0. Play',
      'goes on past the step cap while a view shows the run; ▶ and ⏭ stop at it, continue takes the run further, and ⏭',
      'pressed again stops where the run has got to.',
    ].join(' ')
    const item = prose('step-controls', 'li')
    expect(item.slice(0, item.indexOf(' At the last step of a run'))).toBe(passage)
    const page = html('help')
      .replace(/<[^>]+>/g, '')
      .replace(/\s+/g, ' ')
    expect(REMOVED_HELP_WORDS.filter((w) => page.includes(w))).toEqual([])
  })

  /**
   * **THE PAGE NAMES THE CHOICE IN THE MENU'S WORDS**, so a reader finds in the settings menu what the page told them
   * to look for. `blur` is the DOM's word for leaving the editor, not a reader's. Whitespace is collapsed, so where
   * the HTML wraps its lines is not a difference.
   */
  it('names the format choice as the settings menu does', () => {
    const words = (s: string) => s.replace(/\s+/g, ' ').trim()
    const label = /<input type="checkbox" id="format-on-blur" \/>([^<]+)<\/label>/.exec(html('index'))?.[1]
    expect(label, 'index.html has the format checkbox’s label').toMatch(/\S/)
    const page = words(html('help'))
    expect(page).toContain(words(label as string))
    expect(page).not.toMatch(/blur/i)
  })

  /**
   * **THE PAGE SAYS WHERE THE ENCODING IS CHOSEN**: the group is in no header, so a reader who is not told finds it only
   * by opening a TM view's `⋯`. The encodings it names are `EXAMPLE_ENCODINGS`, in the menu's order, which the browser
   * tier's `examples.test.ts` holds to the build's and `tm-encoding.test.ts` to the group's.
   */
  it('says a TM view’s ⋯ menu chooses the encoding, and names each one', () => {
    const page = html('help')
      .replace(/<[^>]+>/g, '')
      .replace(/\s+/g, ' ')
    const said = /A TM view's ⋯ menu chooses the encoding, ([^.]+), for that view\./.exec(page)?.[1]
    expect(said, 'the sentence').toBeDefined()
    expect(said?.split(/, | or /)).toEqual([...EXAMPLE_ENCODINGS])
  })

  /**
   * **THE WORDS THE PAGE SETS IN BOLD ARE THE SOURCE VIEW'S MENU'S**: the setting, its choices in the menu's order, and
   * last the one the readout says to try, which `readout.ts` spells from the same names.
   */
  it('names the functions setting and its choices as the source view’s menu does', () => {
    const item = /<li id="functions">([\s\S]*?)<\/li>/.exec(html('help'))?.[1] ?? ''
    expect([...item.matchAll(/<strong>([^<]+)<\/strong>/g)].map((m) => m[1])).toEqual([
      CURRYING_SETTING,
      ...CURRYING_MODES.map((mode) => CURRYING_NAME[mode]),
      CURRYING_NAME['all-at-once'],
    ])
  })

  /**
   * **A LIST OF VIEWS NAMES THEM IN THE HEADER'S ORDER**: every run of the kinds' words, tags gone, joined by commas
   * and a last "and" or "or", reads them in `HEADER_ORDER`'s order, whichever kinds it leaves out. **THE COUNT IS HELD
   * TOO**, so a list reworded out of the pattern is noticed and not passed over unread.
   */
  it('names the views in every list in the order the header’s toggles have them', () => {
    const text = html('help')
      .replace(/<[^>]+>/g, '')
      .replace(/\s+/g, ' ')
    const word = `(?:${HEADER_ORDER.map((k) => KIND_WORD[k]).join('|')})`
    const list = new RegExp(`(?<![\\p{L}\\p{N}_-])${word}(?:, ${word})* (?:and|or) ${word}(?![\\p{L}\\p{N}_-])`, 'gu')
    const lists = [...text.matchAll(list)].map((m) => m[0])
    const place = (w: string): number => HEADER_ORDER.findIndex((k) => KIND_WORD[k] === w)
    const outOfOrder = lists.filter((l) =>
      l
        .split(/, | and | or /)
        .map(place)
        .some((at, i, all) => i > 0 && at < (all[i - 1] ?? -1)),
    )
    expect(outOfOrder).toEqual([])
    expect(lists).toHaveLength(14)
  })

  /** **THE VIEWS ARE DESCRIBED IN THE HEADER'S ORDER**, llvm's description before asm's, as their toggles stand. */
  it('describes the rxm, clif, llvm and asm views in that order', () => {
    const text = html('help')
      .replace(/<[^>]+>/g, '')
      .replace(/\s+/g, ' ')
    expect([...text.matchAll(/The (\S+) view shows/g)].map((m) => m[1])).toEqual(['rxm', 'clif', 'llvm', 'asm'])
  })

  /**
   * **THE CLICK SENTENCE NAMES WHAT A CLICK LINKS FROM IN THE HEADER'S ORDER**: each view's word in the order it first
   * comes, llvm's line before asm's instruction. It names TM as a machine rule, so TM has no word in it.
   */
  it('names what a click links from in the header’s order', () => {
    const text = html('help')
      .replace(/<[^>]+>/g, '')
      .replace(/\s+/g, ' ')
    const sentence = /Click a token in the source, [^.]*\./.exec(text)?.[0] ?? ''
    const words = Object.values(KIND_WORD)
    const named = [...sentence.matchAll(/[^\s,.]+/g)].map((m) => m[0]).filter((w) => words.includes(w))
    expect(named).toEqual(['source', 'λ', 'rxm', 'clif', 'llvm', 'asm'])
  })
})

describe('the help page’s Turing machine section', () => {
  /** The machine a first visit opens on, and its tapes before the first step. */
  let machine: TmProgram
  let start: TmState

  beforeAll(() => {
    initSync({ module: readFileSync(fileURLToPath(new URL('../../../pkg/redextape_wasm_bg.wasm', import.meta.url))) })
    const { session } = compile(FIRST_LOAD.text, DEFAULT_ENCODING) as { session: Session | null }
    if (session === null) throw new Error('no session for the first-load example')
    machine = session.tmProgram() as TmProgram
    start = session.tmState(1) as TmState
    session.free()
  })

  const named = (kind: SymbolicTapeKind) => (machine.symbolic ?? []).filter((t) => t.kind === kind).map((t) => t.name)
  const bold = (id: string) => [...inner(id).matchAll(/<strong>([^<]+)<\/strong>/g)].map((m) => m[1])

  it('says what the regs row is, naming its result as the machine does', () => {
    expect(named('register')).toContain('rr')
    expect(bold('tm-regs')).toEqual(['regs', 'rr'])
    expect(prose('tm-regs')).toContain('each cell in it is a tape of its own, with one cell')
    expect(prose('tm-regs')).toContain('An outlined cell in this row was written by the step that led here.')
    expect(prose('tm-regs')).toContain(
      'A number too long for its cell is cut, and resting the pointer on it shows it whole.',
    )
    expect(prose('tm-regs')).toContain('on as many lines as they need')
    expect(prose('tm-regs')).toContain('Past five lines, the row scrolls up and down.')
  })

  it('names the rows under it in the machine’s order, then the counts of two of them, then the shared one', () => {
    expect(bold('tm-tapes')).toEqual([...named('cells'), ...named('count'), 'shared'])
    expect(prose('tm-tapes')).toContain(`At the start of regs, after rr, ${named('count')[0]} counts`)
    expect(prose('tm-tapes')).toContain(
      `A register more than ${TM_RADIUS} cells from the outline there shows no number`,
    )
  })

  it('shows each sign a tape starts with that is no number', () => {
    const signs = start.window.flatMap((w) => w.split(' ')).filter((c) => !/^-?\d+$/.test(c))
    const shown = ['tm-regs', 'tm-tapes'].flatMap((id) => [...inner(id).matchAll(/<code>([^<]+)<\/code>/g)])
    expect(shown.map((m) => m[1])).toEqual([...new Set(signs)])
  })

  it('quotes rules a first visit has on the screen, column by column', () => {
    const quoted = [...inner('tm-rules').matchAll(/<code>([^<]+)<\/code> <code>([^<]+)<\/code>/g)].map((m) => [
      m[1],
      m[2],
    ])
    expect(quoted.flat(), 'each quoted column stands in such a pair').toEqual(
      [...inner('tm-rules').matchAll(/<code>([^<]+)<\/code>/g)].map((m) => m[1]),
    )
    const index = new StateIndex(machine)
    const rules = Array.from({ length: index.rowCount }, (_, i) => index.row(i)).flatMap((row) => {
      if (row?.kind !== 'line' || row.next === null) return []
      return [[row.condition, row.does, `goto ${machine.states[row.next]?.name}`].filter((column) => column)]
    })
    expect(quoted.length).toBeGreaterThan(0)
    expect(rules).toEqual(expect.arrayContaining(quoted))
  })

  it('explains each sign a unary or binary rule is drawn with that is no character of a tape', () => {
    const { session } = compile(FIRST_LOAD.text, 'binary') as { session: Session | null }
    if (session === null) throw new Error('no session under binary')
    const { states } = session.tmProgram() as TmProgram
    session.free()
    const rules = states.flatMap((s) => s.rules).filter((r) => 'moves' in r)
    for (const part of ['read', 'write'] as const) {
      expect(
        rules.some((r) => r[part].includes(null)),
        `precondition: a \`*\` to ${part}`,
      ).toBe(true)
    }
    const explained = new Set([...inner('tm-strict').matchAll(/<code>([^<]+)<\/code>/g)].map((m) => m[1]))
    expect(explained).toEqual(new Set(['*', ...rules.flatMap((r) => r.moves)]))
    expect(prose('tm-strict')).toContain(
      'A * to find is any character, and a * to write leaves the cell as it is. L, R and S are left, right and stay.',
    )
  })

  /** The symbolic machine has neither, so a reader told of them anywhere else would look for what is not there. */
  it('says little-endian and tape field of the unary and binary machines alone', () => {
    const strict = prose('tm-strict')
    const from = strict.indexOf('Unary and binary are stricter')
    expect(from, 'where the paragraph turns to the two').toBeGreaterThan(-1)
    for (const words of ['little-endian', 'tape field', 'REG']) {
      expect(strict.indexOf(words), words).toBeGreaterThan(from)
      expect(read(html('help').replace(inner('tm-strict'), '')), 'the rest of the page').not.toContain(words)
    }
  })
})

describe('the help page’s compile flags', () => {
  /**
   * **THE TABLE IS WHAT THE BOXES' TOOLTIPS LIST** (`takes`): every flag, the values it takes and the views that take
   * it. The passes are left to the tooltip, which the page sends a reader to.
   */
  it('lists every flag, its values and its views as the boxes do', () => {
    const views = new Map<string, string[]>()
    for (const kind of HEADER_ORDER) {
      if (!isFlagKind(kind)) continue
      for (const line of takes(kind).split('\n').slice(1)) {
        const flag = line.split(':')[0] ?? ''
        views.set(flag, [...(views.get(flag) ?? []), KIND_WORD[kind]])
      }
    }
    const listed = (words: string[]): string =>
      [words.slice(0, -1).join(', '), ...words.slice(-1)].filter(Boolean).join(' and ')
    const rows = [...inner('flags-table', 'table').matchAll(/<tr data-key="([^"]+)">([\s\S]*?)<\/tr>/g)].map(
      ([, key, row]) => {
        const cells = [...(row ?? '').matchAll(/<td>([\s\S]*?)<\/td>/g)].map((m) => read(m[1] ?? ''))
        return [key, cells[0], cells[2]]
      },
    )
    expect(rows).toEqual([...views].map(([flag, words]) => [flag.split(' ')[0], flag, listed(words)]))
    expect(tableKeys('help', 'flags-table')).toHaveLength(rows.length)
  })

  it('names what a view uses with no level, no --cranelift-opt and no --encoding', () => {
    initSync({ module: readFileSync(fileURLToPath(new URL('../../../pkg/redextape_wasm_bg.wasm', import.meta.url))) })
    const table = read(inner('flags-table', 'table'))
    expect(table).toContain(`${fallbackOf('clif', '', 'level')}, the default`)
    const [at0, at1, at2] = ['-O0', '-O1', '-O2'].map((level) => fallbackOf('clif', level, 'cranelift'))
    expect(at2).toBe(at1)
    expect(table).toContain(`Left out, it is ${at0} at level 0 and ${at1} at 1 and 2`)
    expect(prose('flags-cli')).toContain(
      `A TM line with no --encoding means ${fallbackOf('tm', '', 'encoding')} in a view`,
    )
  })
})

describe('the help page’s view keys', () => {
  /**
   * **THE TABLE IS `view-keys.ts`'s OWN**: every key an armed machine answers, with the words the page's hint gives
   * it, in the hint's order. A key added to the machine without a row, a row left behind, or a row whose words have
   * drifted from the hint's, fails here.
   */
  it('lists exactly the keys the machine answers, each with the hint’s words', () => {
    const table = /<table id="view-keys">([\s\S]*?)<\/table>/.exec(html('help'))?.[1] ?? ''
    const rows = [...table.matchAll(/<tr data-key="([^"]+)"><td>(.+?)<\/td><td>([^<]+)<\/td><\/tr>/g)]
    // A ROW'S SECOND KEY IS WRITTEN AS THE HINT SAYS IT: the key, *or*, and the second key.
    const shown = (r: (typeof VIEW_KEYS)[number]): string =>
      r.also === undefined ? `<kbd>${r.key}</kbd>` : `<kbd>${r.key}</kbd> or <kbd>${r.also.shown}</kbd>`
    expect(rows.map(([, key, cell, does]) => [key, cell, does])).toEqual(
      VIEW_KEYS.map((r) => [r.key, shown(r), r.does]),
    )
    // AND NO ROW THE PATTERN ABOVE DOES NOT READ: `tableKeys` throws on one with no `data-key`.
    expect(tableKeys('help', 'view-keys')).toEqual(VIEW_KEYS.map((r) => r.key))
  })

  it('names the prefix as the machine has it', () => {
    const says = /<p id="view-keys-prefix">([\s\S]*?)<\/p>/.exec(html('help'))?.[1] ?? ''
    const shown = [...(says.split(' and then')[0] ?? '').matchAll(/<kbd>([^<]+)<\/kbd>/g)].map((m) => m[1]).join('+')
    expect(shown).toBe(PREFIX_LABEL)
    expect(PREFIX_LABEL).toBe(`${PREFIX.ctrl ? 'Ctrl+' : ''}${PREFIX.key}`)
  })

  /**
   * **BOTH WAYS OUT, AS THE HINT LISTS THEM**: the hint's last row is `Esc`, *or `Ctrl+.` leave*. The machine's own
   * test for them is in `tests/node/view-keys.test.ts`:
   * `leaves on Escape and on the prefix again, consuming both and doing nothing`.
   */
  it('says both ways out of the mode: the hint’s key, and the prefix again', () => {
    expect(HINT_ROWS.at(-1)?.does).toBe(`or ${PREFIX_LABEL} leave`)
    expect(prose('view-keys-prefix')).toMatch(
      new RegExp(
        ` and ${HINT_ROWS.at(-1)?.key}, or ${PREFIX_LABEL.replace(/[+.]/g, '\\$&')} again, leaves without doing anything\\.$`,
      ),
    )
  })

  /**
   * **THE STOPS ARE `arrangements.ts`'s `CYCLE`, IN ITS ORDER**: the source beside each other kind the cycle holds, by
   * the kind's own word, and then its last stop, all of those kinds, by their count.
   */
  it('lists the layouts the cycle keys step through, in the cycle’s order', () => {
    // `help.html` SPELLS THE LAST STOP'S COUNT AS A WORD, AND ONLY THIS COUNT HAS ONE: a last stop of another size
    // fails here until its sentence is rewritten.
    const countWord: Readonly<Record<number, string>> = { 4: 'four' }
    const stops = CYCLE.map((stop) =>
      stop === CYCLE.at(-1) ? `all ${countWord[stop.length]}` : stop.map((kind) => KIND_WORD[kind]).join(' beside '),
    )
    expect(stops.slice(0, -1).every((stop) => stop.startsWith('source beside '))).toBe(true)
    expect(prose('view-keys-cycle')).toBe(
      `The layouts ] and [ step through are ${stops
        .slice(0, -1)
        .map((stop) => `the ${stop}`)
        .join(', ')}, and ${stops.at(-1)}.`,
    )
  })

  /**
   * **THE PARAGRAPH SENDS A READER TO THE `⋯` MENU FOR WHAT A MOVE KEY DOES**, naming no key and no direction, which
   * holds while the table has a move key for each way the menu moves a view.
   */
  it('says the move keys move the focused view as its ⋯ menu’s move items do, and a move straight back undoes one', () => {
    const moves = VIEW_KEYS.flatMap((r) => (r.action.kind === 'move' ? [r.action.direction] : []))
    expect([...moves].sort()).toEqual([...MOVE_DIRECTIONS].sort())
    expect(prose('view-keys-move')).toBe(
      'The move keys move the view that has the focus, as the move items in its ⋯ menu do. Where it cannot go that ' +
        'way, nothing moves and the notice line says why. Moving a view straight back, the other way while the ' +
        'layout is still as the move left it, puts every view back where it was, at its size.',
    )
  })
})

describe('the privacy page', () => {
  /**
   * Every `.ts` file under `src/`, read from disk so a file not yet added to git is read too, with its comments
   * blanked — prose names keys too (`redextape.*`), and a key in a comment is stored nowhere.
   */
  const sources = (): string[] => {
    const src = fileURLToPath(new URL('../../src/', import.meta.url))
    return (readdirSync(src, { recursive: true }) as string[])
      .filter((f) => f.endsWith('.ts'))
      .map((f) =>
        readFileSync(join(src, f), 'utf8')
          .replace(/\/\*[\s\S]*?\*\//g, '')
          .replace(/(^|[^:])\/\/.*$/gm, '$1'),
      )
  }

  /**
   * **EVERY KEY THE APP STORES, AND ONLY THOSE**: the `redextape.*` string literals in `src/`, in any quotes and
   * spelt with any characters a key may hold, so a key declared in a new file is counted too. A key built in a
   * template could hold any name, so there may be none. The page's claim that this is the whole list rests on it.
   */
  it('lists every redextape.* storage key the app declares', () => {
    const code = sources()
    expect(code.join('\n')).not.toMatch(/`redextape\.[^`]*\$\{/)
    const keys = [
      ...new Set(code.flatMap((c) => [...c.matchAll(/['"`](redextape\.[^'"`$\s]+)['"`]/g)].map((m) => m[1] ?? ''))),
    ]
    expect(keys.length).toBeGreaterThan(0)
    expect(tableKeys('privacy', 'storage-keys').sort()).toEqual(keys.sort())
  })

  /** What `privacy.html` says the app keeps under `key`. */
  const kept = (key: string): string => new RegExp(`<tr data-key="${key}">(.*)</tr>`).exec(html('privacy'))?.[1] ?? ''

  /**
   * **EVERY FIELD OF THE STORED PROGRAM**, by the words its row has for it: a field added to it has to be said too. But
   * for the mark that its settings are its views' (`SETTINGS_IN_FLAGS`), which says nothing of the program.
   */
  it('says everything the stored program holds', () => {
    const WORDS: Readonly<Record<keyof ProgramText, string>> = {
      text: "the program's text",
      language: 'language',
      currying: 'how its functions take their arguments',
    }
    // NO FIELD AT ITS DEFAULT, which the payload leaves out.
    const { version, ...stored } = JSON.parse(
      serializeProgramBesideFlags({ text: 'let main = 1', language: 'redextape_ml', currying: 'all-at-once' }),
    ) as Record<string, unknown>
    expect(version, 'the payload’s own, and no part of the program').toBeTypeOf('number')
    expect(Object.keys(stored).sort()).toEqual([...Object.keys(WORDS), ...Object.keys(SETTINGS_IN_FLAGS)].sort())
    for (const words of Object.values(WORDS)) expect(kept(PROGRAM_STORAGE_KEY)).toContain(words)
  })

  it('says that the layout holds each view’s flags, and that the program does not', () => {
    const flags = { 'tm-0': { kind: 'tm', line: '--encoding binary' } } as const
    expect(JSON.parse(serializeWorkspace({ ...defaultWorkspace('wide'), flags }))).toHaveProperty('flags')
    expect(kept(LAYOUT_STORAGE_KEY)).toContain("each view's compile flags")
    expect(kept(PROGRAM_STORAGE_KEY)).not.toMatch(/encoding|width|listing|target/)
  })

  it('names no other store the app could keep things in', () => {
    const all = sources().join('\n')
    for (const api of [
      /sessionStorage/,
      /indexedDB/,
      /document\.cookie/,
      /cookieStore/,
      /\bcaches\./,
      /serviceWorker/,
    ]) {
      expect(all).not.toMatch(api)
    }
  })
})
