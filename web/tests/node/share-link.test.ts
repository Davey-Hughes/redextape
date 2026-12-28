import { deflateRawSync } from 'node:zlib'
import { beforeAll, describe, expect, it } from 'vitest'
import { defaultArrangement, type LayoutNode } from '../../src/layout'
import { LEGS } from '../../src/legs'
import { CURRYING_MODES, LANGUAGE_IDS } from '../../src/lsp-protocol'
import { DEFAULT_SETTINGS, SETTINGS_IN_FLAGS } from '../../src/program-store'
import {
  decodeLink as decode,
  encodeLink,
  isLink,
  LINK_PREFIX,
  LINK_VERSION,
  MAX_LINK_BYTES,
  type OpenedLink,
  openedAlone,
  type Positions,
  type SharePayload,
} from '../../src/share-link'
import {
  defaultWorkspace,
  PRESETS,
  type Preset,
  parseWorkspace as parseStored,
  SPEEDS,
  serializeWorkspace,
  type Workspace,
  withSettingsAsFlags,
} from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { seededRandom } from './seeded-random'

/**
 * The share link's codec (Plan 7 part 6a spec §5.1, §5.3, §8's node row): what `encodeLink` writes `decodeLink` reads
 * back whole; every way a link can fail to be read, and every way it opens the program alone; and the frozen link from
 * the format's first version, which must go on opening. `CompressionStream` and `DecompressionStream` are node globals,
 * and node reads Chrome's links (spec §A.3).
 */

/** The encodings `main.ts` hands in, as `encodings()` lists them. */
const ENCODINGS = ['unary', 'binary', 'symbolic']

/** The widths `main.ts` hands in, as `fieldWidths()` lists them. */
const WIDTHS = Array.from({ length: 64 }, (_, i) => i + 1)

/** `decodeLink` and `parseWorkspace` where every flags line is one the build takes. */
const decodeLink = (fragment: string, encodings: readonly string[], widths: readonly number[]) =>
  decode(fragment, encodings, widths, () => true)
const parseWorkspace = (raw: string | null) => parseStored(raw, () => true)

const WORKSPACE = serializeWorkspace(defaultWorkspace('wide'))

/** A link carrying `text` as its payload's JSON, deflated by node's own encoder: any payload, valid or not. */
const linkOf = (text: string | Uint8Array): string =>
  `${LINK_PREFIX}${deflateRawSync(typeof text === 'string' ? Buffer.from(text) : text).toString('base64url')}`

/** A redextape program in a workspace no build takes: what a case about the JSON written starts from. */
const FORTY_TWO: SharePayload = {
  ...SETTINGS_IN_FLAGS,
  program: 'let x = 40; x + 2',
  language: 'redextape',
  workspace: '{}',
  positions: {},
}

/** The JSON `fragment` carries, inflated: what `encodeLink` wrote before it compressed it. */
const inflatedOf = (fragment: string): Promise<string> =>
  new Response(
    new Blob([Buffer.from(fragment.slice(LINK_PREFIX.length), 'base64url')])
      .stream()
      .pipeThrough(new DecompressionStream('deflate-raw')),
  ).text()

/** A link whose payload is a valid one with `fields` merged over it — the shape a hand-edit or a later version makes. */
const payloadLink = (fields: Record<string, unknown>): string =>
  linkOf(
    JSON.stringify({
      version: 1,
      program: 'let x = 40; x + 2',
      encoding: 'binary',
      workspace: WORKSPACE,
      positions: { lambda: 7 },
      ...fields,
    }),
  )

describe('encodeLink and decodeLink', () => {
  /** What a program's text can hold that JSON or UTF-8 treats specially: quotes, escapes, λ, a surrogate pair, U+2028. */
  const PIECES = ['let x = 40;', '\n', '\t', '"', '\\', 'λx. x', '🦀', ' ', ' ', '{}', 'fn f(n) {', '}', '0']

  const generated = (seed: number): SharePayload => {
    const next = seededRandom(seed)
    const pick = <T>(xs: readonly T[]): T => xs[Math.floor(next() * xs.length)] as T
    const program = Array.from({ length: Math.floor(next() * 400) }, () => pick(PIECES)).join('')
    const preset = pick(Object.keys(PRESETS) as Preset[])
    const workspace = serializeWorkspace({
      ...defaultWorkspace('wide'),
      switches: PRESETS[preset],
      speed: pick(SPEEDS),
      flags: { 'tm-0': { kind: 'tm', line: `--encoding ${pick(ENCODINGS)}` } },
    })
    const positions: { [L in (typeof LEGS)[number]]?: number } = {}
    for (const leg of LEGS) {
      if (next() < 0.5) continue
      positions[leg] = pick([0, 1, Math.floor(next() * 100_000), Number.MAX_SAFE_INTEGER])
    }
    const steps = next() < 0.5 ? { steps: { 'tm-0': Math.floor(next() * 100_000) } } : {}
    const language = pick(LANGUAGE_IDS)
    const currying = next() < 0.5 ? { currying: 'all-at-once' as const } : {}
    return { ...SETTINGS_IN_FLAGS, program, language, ...currying, workspace, positions, ...steps }
  }

  it.each([1, 2, 3, 4, 5, 6, 7, 8])('reads back whole what it wrote, generated from seed %i', async (seed) => {
    const payload = generated(seed)
    const fragment = await encodeLink(payload)
    expect(await decodeLink(fragment, ENCODINGS, WIDTHS)).toEqual({
      kind: 'whole',
      program: payload.program,
      language: payload.language,
      currying: payload.currying ?? 'curried',
      ...DEFAULT_SETTINGS,
      flags: true,
      workspace: parseWorkspace(payload.workspace),
      positions: payload.positions,
      ...(payload.steps === undefined ? {} : { steps: payload.steps }),
    })
  })

  /** Over every seed, since one payload's deflated length needs no padding in two of three cases. */
  it('writes `#s=` and unpadded base64url, and nothing else', async () => {
    for (const seed of [1, 2, 3, 4, 5, 6, 7, 8]) {
      const fragment = await encodeLink(generated(seed))
      expect(fragment, `seed ${seed}`).toMatch(/^#s=[A-Za-z0-9_-]+$/)
      expect(isLink(fragment)).toBe(true)
    }
  })

  it('writes version 1 and each field it is given, a view’s own step after the positions', async () => {
    expect(LINK_VERSION).toBe(1)
    const payload: SharePayload = { ...generated(10), language: 'redextape_c', steps: { 'tm-0': 3 } }
    expect(JSON.parse(await inflatedOf(await encodeLink(payload)))).toEqual({ version: 1, ...payload })
    expect(await inflatedOf(await encodeLink({ ...FORTY_TWO, positions: { rxm: 3 }, steps: { 'rxm-1': 9 } }))).toBe(
      '{"version":1,"program":"let x = 40; x + 2","encoding":"binary","flags":true,"workspace":"{}",' +
        '"positions":{"rxm":3},"steps":{"rxm-1":9}}',
    )
  })

  /**
   * **A redextape LINK'S PAYLOAD HAS NO `language` KEY**, so it is the version-1 payload every build at this version
   * reads alike. Another language sits after the program.
   */
  it('writes redextape with no language key, and another language after the program', async () => {
    const payload: SharePayload = { ...FORTY_TWO, program: 'fact', positions: { tm: 3 } }
    const written =
      '{"version":1,"program":"fact","encoding":"binary","flags":true,"workspace":"{}","positions":{"tm":3}}'
    expect(await inflatedOf(await encodeLink(payload))).toBe(written)
    expect(await inflatedOf(await encodeLink({ ...payload, language: 'redextape_c' }))).toBe(
      '{"version":1,"program":"fact","language":"redextape_c","encoding":"binary","flags":true,' +
        '"workspace":"{}","positions":{"tm":3}}',
    )
  })

  /**
   * **A CURRIED LINK'S PAYLOAD HAS NO `currying` KEY**, so it is the version-1 payload every build at this version
   * reads alike. All at once sits after the language.
   */
  it('writes curried with no currying key, and all at once after the language', async () => {
    const payload: SharePayload = { ...FORTY_TWO, program: 'f', language: 'redextape_ml', positions: { tm: 3 } }
    expect(await inflatedOf(await encodeLink(payload))).toBe(
      '{"version":1,"program":"f","language":"redextape_ml","encoding":"binary","flags":true,"workspace":"{}",' +
        '"positions":{"tm":3}}',
    )
    expect(await inflatedOf(await encodeLink({ ...payload, currying: 'all-at-once' }))).toBe(
      '{"version":1,"program":"f","language":"redextape_ml","currying":"all-at-once","encoding":"binary",' +
        '"flags":true,"workspace":"{}","positions":{"tm":3}}',
    )
  })
})

/**
 * **THE FROZEN LINK: THE FORMAT'S FIRST VERSION, WHICH MUST GO ON OPENING** (umbrella §8.4, Plan 7 part 6a spec §5.1).
 * **WHAT IS FROZEN IS THE FORMAT**: the payload's fields and their nesting in version 1, from `sum_to(5)` under
 * `binary`, the Debugger preset's workspace and a position on each leg. A view's name is a value in it, so the fixture
 * names the views as `KIND_ORDER` does: a link naming a view the page lacks opens the program alone. Node's raw
 * deflate wrote these bytes, not `encodeLink`, and the test pins the reading, never an encoder's bytes: node and Chrome
 * deflate one payload differently. Its workspace is `version: 2`, so it pins `parseWorkspace`'s reading of version 2
 * for good too: a later workspace version migrates version 2 rather than refusing it.
 */
const FROZEN =
  '#s=tZLRTsIwFIZfpemVxGGKkURH9Mq3oMSU7oAN6-nSdkwke3dPO4igEeOFS7aefDv_378n3fMt-GAc8nJS8Ma7tVeWl3yFLLT2JborHLG9REZPDZHZNjKlNXtkYjbQ7tXUwJA9MXFsTM_QlL7XDGefHIkiG7PJgfXDQo0SqT5sOh1J5AUH1K4yuKZAS4PK74h1zm9CozQQ3MtjfMnL20Ly6AGoJL4xWFEleWhqEyWnn5XxmWhXtxYzCuYdAsG5uJkW9C6IaTpQ5SFZzi8bedf92aUGtcoic3B1rdeQSaMQzlhfXFLWyi4rNRbn2oGSdnGu_p_0_s1-DUDot-TxmyjanJgyU57ORP2aI5FJiNCE3LNUPou2BrqBRLp5ITMPqnJtzNRgaEBH51OMdHCAtO091Sun2wA_jK_OOybJiUMZfQt5aDRAtTt2RPt8Anq6lo0LJtJFDAQO3rycClGkgfDyjopI64MQou8_AA'

describe('the frozen format of a version 1 link', () => {
  it('opens whole, as the program, the encoding, the workspace and the positions it was written with', async () => {
    expect(await decodeLink(FROZEN, ENCODINGS, WIDTHS)).toEqual({
      kind: 'whole',
      program:
        'fn sum_to(n) {\n    let mut acc = 0;\n    while n > 0 {\n        acc = acc + n;\n        n = n - 1;\n    }\n    acc\n}\nsum_to(5)\n',
      language: 'redextape',
      currying: 'curried',
      encoding: 'binary',
      width: null,
      // WRITTEN BEFORE A LINK COULD CARRY A LISTING, SO IT CARRIES NONE, AND OPENS AS BUILT.
      listing: 'as-built',
      asmTarget: 'x86-64',
      asmListing: 'as-built',
      workspace: {
        tree: {
          kind: 'split',
          dir: 'column',
          sizes: [0.5, 0.5],
          children: [
            {
              kind: 'split',
              dir: 'row',
              sizes: [0.5, 0.5],
              children: [
                { kind: 'leaf', id: 'source', pane: 'source' },
                { kind: 'leaf', id: 'lambda-0', pane: 'lambda' },
              ],
            },
            {
              kind: 'split',
              dir: 'row',
              sizes: [0.5, 0.5],
              children: [
                { kind: 'leaf', id: 'rxm-0', pane: 'rxm' },
                { kind: 'leaf', id: 'tm-0', pane: 'tm' },
              ],
            },
          ],
        },
        switches: { steps: 'bar', views: 'tiles', readout: 'inspector' },
        speed: 8,
        focused: 'lambda-0',
        panels: {},
        panelSizes: {},
        inspector: true,
        display: {},
        tmDisplay: {},
        // WRITTEN BEFORE A CLIF VIEW HAD A LAYOUT TO STORE, SO IT CARRIES NONE, AND READS AS NONE STORED.
        clifDisplay: {},
        asmDisplay: {},
        // WRITTEN BEFORE A VIEW HAD FLAGS, SO IT CARRIES NONE.
        flags: null,
        // WRITTEN BEFORE THE VIEW LAYOUTS, SO IT CARRIES NONE, AND READS AS REMEMBERING NOTHING: its four views are
        // the arrangement on screen, as they were.
        arrangements: {},
      },
      positions: { lambda: 500, rxm: 40, tm: 9000 },
    })
  })
})

/** A valid payload's JSON, and its deflate stream: cut short below, and followed by bytes in the describe after. */
const STREAM_JSON = JSON.stringify({ version: 1, program: 'let x = 40; x + 2' })
const STREAM = deflateRawSync(Buffer.from(STREAM_JSON))
/** A link carrying `bytes` as they are. */
const fragmentOf = (bytes: Buffer): string => `${LINK_PREFIX}${bytes.toString('base64url')}`

describe('a link nothing can be read from', () => {
  it.each([
    ['a character base64url does not have', '#s=ab*d'],
    ['padding', '#s=YWJj='],
    ['a length base64 cannot end on', '#s=YWJjZ'],
    ['nothing after the prefix, as a paste cut short leaves it', '#s='],
  ])('refuses %s', async (_, fragment) => {
    expect(await decodeLink(fragment, ENCODINGS, WIDTHS)).toEqual({ kind: 'unreadable' })
  })

  it('refuses bytes that are not a deflate stream', async () => {
    const plain = Buffer.from(JSON.stringify({ version: 1, program: 'x' })).toString('base64url')
    expect(await decodeLink(`${LINK_PREFIX}${plain}`, ENCODINGS, WIDTHS)).toEqual({ kind: 'unreadable' })
  })

  /**
   * **ONE BYTE CUT, SO THE WHOLE JSON COMES OUT** and only the decompressor's error refuses the link: a longer cut
   * stops inside the JSON, which `JSON.parse` refuses whatever `inflate` does.
   */
  it('refuses a stream cut short', async () => {
    expect(await decodeLink(fragmentOf(STREAM.subarray(0, STREAM.length - 1)), ENCODINGS, WIDTHS)).toEqual({
      kind: 'unreadable',
    })
  })

  /**
   * **NOT UTF-8 INSIDE A STRING THAT IS OTHERWISE A PROGRAM**, so what refuses it is the decoding and not the JSON: read
   * leniently, `0xff` would become U+FFFD and the program would open. A JSON array is refused by having no `program`.
   */
  it('refuses a payload that is not UTF-8, or not JSON, or JSON that is not an object', async () => {
    const bytes = new TextEncoder().encode('{"program":"let x = 40; x + 2"}')
    bytes[13] = 0xff
    expect(await decodeLink(linkOf(bytes), ENCODINGS, WIDTHS)).toEqual({ kind: 'unreadable' })
    for (const text of ['{"version": 1, "program"', 'null', '[]', '"let x = 1"', '42'])
      expect(await decodeLink(linkOf(text), ENCODINGS, WIDTHS), text).toEqual({ kind: 'unreadable' })
  })

  it('refuses a payload whose program is missing or not a string', async () => {
    for (const program of [undefined, 42, null, ['let x = 1']])
      expect(await decodeLink(payloadLink({ program }), ENCODINGS, WIDTHS), String(program)).toEqual({
        kind: 'unreadable',
      })
  })

  /**
   * **THE CAP IS THE ONE BOUND ON WHAT A LINK INFLATES TO** (`MAX_LINK_BYTES`' own doc): a payload of exactly the cap
   * is read, and one byte more is refused. Both are a program of `a`s, which deflate to a few kilobytes.
   */
  it('reads a payload of exactly MAX_LINK_BYTES, and refuses one a byte longer', async () => {
    const around = (bytes: number): string => {
      const shell = JSON.stringify({ program: '' })
      return linkOf(JSON.stringify({ program: 'a'.repeat(bytes - shell.length) }))
    }
    expect(await decodeLink(around(MAX_LINK_BYTES), ENCODINGS, WIDTHS)).toMatchObject({ kind: 'program' })
    expect(await decodeLink(around(MAX_LINK_BYTES + 1), ENCODINGS, WIDTHS)).toEqual({ kind: 'unreadable' })
  })
})

/**
 * **`share-link.ts` LEAVES THE REFUSAL OF BYTES AFTER A STREAM'S END TO THE RUNTIME'S DECOMPRESSOR**, and not every
 * runtime makes it, so what such a link opens turns on a probe of the runtime. The probe is this describe's
 * `beforeAll`, so a probe that throws skips these cases and none of the refusals above.
 */
describe("a link with bytes after its stream's end", () => {
  /** `STREAM` with three bytes after its end. */
  const withTail = Buffer.concat([STREAM, Buffer.from([0, 1, 2])])

  /**
   * **WHETHER THIS RUNTIME'S DECOMPRESSOR REFUSES THEM**. `STREAM` must first inflate to its JSON, so a probe that fails
   * for another reason cannot read as a refusal.
   */
  let refusesTrailing = false
  beforeAll(async () => {
    const inflated = await inflatedOf(fragmentOf(STREAM))
    if (inflated !== STREAM_JSON)
      throw new Error(`the stream alone inflated to ${JSON.stringify(inflated)}, not its JSON`)
    refusesTrailing = await inflatedOf(fragmentOf(withTail)).then(
      () => false,
      () => true,
    )
  })

  /** Where the runtime does not refuse them, the link opens as `STREAM` alone does: its program, under no encoding. */
  it('is refused where the runtime refuses them, and otherwise opens the program alone', async () => {
    const opened = await decodeLink(fragmentOf(withTail), ENCODINGS, WIDTHS)
    if (refusesTrailing) expect(opened).toEqual({ kind: 'unreadable' })
    else
      expect(opened).toEqual({
        kind: 'program',
        program: 'let x = 40; x + 2',
        language: 'redextape',
        currying: 'curried',
        encoding: null,
        width: null,
        listing: 'as-built',
        asmTarget: 'x86-64',
        asmListing: 'as-built',
      })
  })

  /**
   * **CI'S RUNTIME REFUSES THEM**, so if a later Node stops refusing, this fails, rather than the case above passing on
   * its other arm.
   */
  it.runIf(Number(process.versions.node.split('.')[0]) >= 26)(
    "from Node 26 on, the decompressor refuses bytes after a stream's end",
    () => {
      expect(refusesTrailing).toBe(true)
    },
  )
})

describe('a link that opens the program alone', () => {
  const alone = (encoding: string | null) => ({
    kind: 'program',
    program: 'let x = 40; x + 2',
    language: 'redextape',
    currying: 'curried',
    encoding,
    width: null,
    listing: 'as-built',
    asmTarget: 'x86-64',
    asmListing: 'as-built',
  })

  it('opens the program alone, under its encoding, for a version other than 1', async () => {
    for (const version of [2, '1', undefined])
      expect(await decodeLink(payloadLink({ version }), ENCODINGS, WIDTHS), String(version)).toEqual(alone('binary'))
  })

  it('opens the program alone, with no encoding, for an encoding this build does not have', async () => {
    for (const encoding of ['ternary', 3, undefined])
      expect(await decodeLink(payloadLink({ encoding }), ENCODINGS, WIDTHS), String(encoding)).toEqual(alone(null))
  })

  it("opens the program alone for a workspace that is not `serializeWorkspace`'s string, or that it refuses", async () => {
    for (const workspace of [JSON.parse(WORKSPACE), undefined, '{}', 'not json'])
      expect(await decodeLink(payloadLink({ workspace }), ENCODINGS, WIDTHS), String(workspace)).toEqual(
        alone('binary'),
      )
  })

  it.each([
    ['missing', undefined],
    ['an array, even an empty one', []],
    ['a key that is not a leg', { lamda: 7 }],
    ['a negative step', { lambda: -1 }],
    ['a step that is not an integer', { rxm: 1.5 }],
    ['a step past the safe integers', { tm: 2 ** 53 }],
    ['a step written as a string', { lambda: '7' }],
    ['an object whose only key is `__proto__`', JSON.parse('{"__proto__":1}')],
    ['an object whose only key is `constructor`', { constructor: 1 }],
  ])('opens the program alone for positions that are %s', async (_, positions) => {
    expect(await decodeLink(payloadLink({ positions }), ENCODINGS, WIDTHS)).toEqual(alone('binary'))
  })

  it('opens the program alone at its width, where it carries one this build lists', async () => {
    const alone8 = { ...alone('binary'), width: 8 }
    expect(await decodeLink(payloadLink({ version: 2, width: 8 }), ENCODINGS, WIDTHS)).toEqual(alone8)
    expect(await decodeLink(payloadLink({ positions: [], width: 8 }), ENCODINGS, WIDTHS)).toEqual(alone8)
  })

  it('opens whole with no positions at all, and with a step of 0', async () => {
    for (const positions of [{}, { tm: 0 }] as Positions[])
      expect(await decodeLink(payloadLink({ positions }), ENCODINGS, WIDTHS)).toMatchObject({
        kind: 'whole',
        positions,
      })
  })
})

/**
 * **A WIDTH THE BUILD DOES NOT LIST READS AS AUTO, AND THE LINK STAYS WHOLE, LESS ITS TM POSITION** (the TM width
 * design, decision 15): demoting it to the program alone would drop its workspace for a field a hand-edit or another
 * build wrote, but its TM position is a step of the run at the width it names, and auto is another run. Only an
 * integer `widths` lists is a width: wasm-bindgen's `u32` glue would turn `16.7`, `2 ** 32 + 16` and `"8"` into widths
 * before Rust's own check could refuse them. `toEqual` on the positions, since `toMatchObject` passes extra keys.
 */
describe('a link carrying a width', () => {
  const whole = { kind: 'whole', program: 'let x = 40; x + 2', encoding: 'binary' }
  const positions = { lambda: 7, rxm: 3, tm: 12 }
  const opened = (fields: Record<string, unknown>, widths = WIDTHS) =>
    decodeLink(payloadLink({ positions, ...fields }), ENCODINGS, widths)
  const positionsOf = (link: OpenedLink) => (link.kind === 'whole' ? link.positions : null)

  it('opens whole at a width this build lists, and at auto with none, with every position', async () => {
    const pinned = await opened({ width: 4 })
    expect(pinned).toMatchObject({ ...whole, width: 4 })
    expect(positionsOf(pinned)).toEqual(positions)
    const auto = await opened({})
    expect(auto).toMatchObject({ ...whole, width: null })
    expect(positionsOf(auto)).toEqual(positions)
  })

  it.each([65, 0, -8, 16.7, 2 ** 32 + 16, '8', null, true, [8], { width: 8 }])(
    'opens whole at auto for a width of %j, with its workspace and every position but the TM’s',
    async (width) => {
      const link = await opened({ width })
      expect(link).toMatchObject({ ...whole, width: null })
      expect(link.kind === 'whole' && link.workspace).toEqual(parseWorkspace(WORKSPACE))
      expect(positionsOf(link)).toEqual({ lambda: 7, rxm: 3 })
    },
  )

  it('opens whole at auto, less its TM position, for a width the list handed in does not hold', async () => {
    const link = await opened({ width: 8 }, [4, 16])
    expect(link).toMatchObject({ ...whole, width: null })
    expect(positionsOf(link)).toEqual({ lambda: 7, rxm: 3 })
  })

  it('opens the program alone at auto for a width it does not list', async () => {
    expect(await decodeLink(payloadLink({ version: 2, width: '8' }), ENCODINGS, WIDTHS)).toEqual({
      kind: 'program',
      program: 'let x = 40; x + 2',
      language: 'redextape',
      currying: 'curried',
      encoding: 'binary',
      width: null,
      listing: 'as-built',
      asmTarget: 'x86-64',
      asmListing: 'as-built',
    })
  })
})

/**
 * **A LANGUAGE THE BUILD DOES NOT KNOW OPENS THE PROGRAM ALONE, AND IS SAID TO BE UNKNOWN**, where an unlisted width
 * keeps the link less one position: the language decides every leg's run, so no position the link carries is a step
 * this build can show.
 */
describe('a link carrying a language', () => {
  const positions = { lambda: 7, rxm: 3, tm: 12, clif: 9, asm: 4 }
  const opened = (fields: Record<string, unknown>) =>
    decodeLink(payloadLink({ positions, ...fields }), ENCODINGS, WIDTHS)

  it('opens whole in each language this build has, and as redextape with none, with every position', async () => {
    for (const language of LANGUAGE_IDS)
      expect(await opened({ language }), language).toMatchObject({ kind: 'whole', language, positions })
    expect(await opened({})).toMatchObject({ kind: 'whole', language: 'redextape', positions })
  })

  it('reads back whole an rxC link it wrote', async () => {
    const written = { program: 'nat main() { return 1; }', language: 'redextape_c', positions } as const
    const link = await encodeLink({ ...SETTINGS_IN_FLAGS, ...written, workspace: WORKSPACE })
    expect(await decodeLink(link, ENCODINGS, WIDTHS)).toMatchObject({
      kind: 'whole',
      ...written,
      workspace: parseWorkspace(WORKSPACE),
    })
  })

  it.each(['redextape_hs', 'rxC', '', null, true, 1, ['redextape_c']])(
    'opens the program alone, its language unknown, for a language of %j',
    async (language) => {
      expect(await opened({ language, width: 8 })).toEqual({
        kind: 'program',
        program: 'let x = 40; x + 2',
        language: null,
        currying: 'curried',
        encoding: 'binary',
        width: 8,
        listing: 'as-built',
        asmTarget: 'x86-64',
        asmListing: 'as-built',
      })
    },
  )

  it('opens the program alone in its language, where another field is refused', async () => {
    expect(await opened({ language: 'redextape_ml', version: 2 })).toMatchObject({
      kind: 'program',
      language: 'redextape_ml',
    })
  })
})

/** What the page says of a program opened alone (`openedAlone`), by what of the link this build could not take. */
it.each([
  [{ version: 2 }, "opened a shared link's program — its workspace and step positions were left out"],
  [
    { version: 2, flags: true },
    "opened a shared link's program — its workspace, compile flags and step positions were left out",
  ],
  [
    { encoding: 'ternary' },
    "opened a shared link's program — its encoding, workspace and step positions were left out",
  ],
  [
    { language: 'redextape_hs' },
    "opened a shared link's program as redextape — its language is not one this build knows, and its workspace and step positions were left out",
  ],
  [
    { language: 'redextape_hs', encoding: 'ternary' },
    "opened a shared link's program as redextape — its language is not one this build knows, and its encoding, workspace and step positions were left out",
  ],
])('says what a link with %j left out', async (fields, said) => {
  const opened = await decodeLink(payloadLink(fields), ENCODINGS, WIDTHS)
  if (opened.kind !== 'program') throw new Error(`the link opened as ${opened.kind}`)
  expect(openedAlone(opened)).toBe(said)
})

/**
 * **A MODE THE BUILD DOES NOT KNOW READS AS CURRIED, AND THE LINK STAYS WHOLE, LESS EVERY POSITION**: an unlisted width
 * keeps the link less its TM position, and the mode is how the whole program is lowered, so each leg's position is a
 * step of a run this build cannot make. `toEqual` on the positions, for the width's reason.
 */
describe('a link carrying a currying', () => {
  const whole = { kind: 'whole', program: 'let x = 40; x + 2', language: 'redextape_ml', encoding: 'binary' }
  const positions = { lambda: 7, rxm: 3, tm: 12, clif: 9, asm: 4 }
  const opened = (fields: Record<string, unknown>) =>
    decodeLink(payloadLink({ language: 'redextape_ml', positions, ...fields }), ENCODINGS, WIDTHS)
  const positionsOf = (link: OpenedLink) => (link.kind === 'whole' ? link.positions : null)

  it('opens whole in each mode, and curried with none, with every position', async () => {
    for (const currying of CURRYING_MODES)
      expect(await opened({ currying }), currying).toMatchObject({ ...whole, currying, positions })
    expect(await opened({})).toMatchObject({ ...whole, currying: 'curried', positions })
  })

  it.each(['sideways', 'all at once', 'Curried', '', null, true, 1, ['all-at-once']])(
    'opens whole and curried for a mode of %j, with its workspace and its width, and no position',
    async (currying) => {
      const link = await opened({ currying, width: 8 })
      expect(link).toMatchObject({ ...whole, currying: 'curried', width: 8 })
      expect(link.kind === 'whole' && link.workspace).toEqual(parseWorkspace(WORKSPACE))
      expect(positionsOf(link)).toEqual({})
    },
  )

  it('opens the program alone in its mode, or curried for one it does not know', async () => {
    expect(await opened({ version: 2, currying: 'all-at-once' })).toMatchObject({
      kind: 'program',
      currying: 'all-at-once',
    })
    expect(await opened({ version: 2, currying: 'sideways' })).toMatchObject({ kind: 'program', currying: 'curried' })
  })
})

/**
 * **A LISTING THE BUILD DOES NOT KNOW READS AS BUILT, AND THE LINK STAYS WHOLE, LESS ITS CLIF POSITION**, as an
 * unlisted width keeps the link less its TM position: the CLIF position is a step of the run of the listing the link
 * names, and the listing as built is another run. A link with no listing is as built, and keeps it.
 */
describe('a link carrying a listing', () => {
  const whole = { kind: 'whole', program: 'let x = 40; x + 2', encoding: 'binary', width: null }
  const positions = { clif: 9, rxm: 4 }
  const opened = (fields: Record<string, unknown>) =>
    decodeLink(payloadLink({ positions, ...fields }), ENCODINGS, WIDTHS)
  const positionsOf = (link: OpenedLink) => (link.kind === 'whole' ? link.positions : null)

  it('opens whole, optimized, with every position', async () => {
    const link = await opened({ listing: 'optimized' })
    expect(link).toMatchObject({ ...whole, listing: 'optimized' })
    expect(positionsOf(link)).toEqual(positions)
  })

  it('opens whole as built, with every position, for no listing and for as built', async () => {
    for (const fields of [{}, { listing: 'as-built' }]) {
      const link = await opened(fields)
      expect(link, JSON.stringify(fields)).toMatchObject({ ...whole, listing: 'as-built' })
      expect(positionsOf(link), JSON.stringify(fields)).toEqual(positions)
    }
  })

  it.each([
    'sideways',
    'as built',
    'Optimized',
    'Optimised',
    null,
    true,
    1,
    ['optimized'],
    ['optimised'],
    { listing: 'optimized' },
    { listing: 'optimised' },
  ])(
    'opens whole as built for a listing of %j, with its workspace and every position but the CLIF’s',
    async (listing) => {
      const link = await opened({ listing })
      expect(link).toMatchObject({ ...whole, listing: 'as-built' })
      expect(link.kind === 'whole' && link.workspace).toEqual(parseWorkspace(WORKSPACE))
      expect(positionsOf(link)).toEqual({ rxm: 4 })
    },
  )

  it('drops the TM and CLIF positions both, for a width it does not list and a listing it does not know', async () => {
    const link = await opened({ width: 65, listing: 'sideways', positions: { clif: 9, rxm: 4, tm: 12 } })
    expect(link).toMatchObject({ ...whole, listing: 'as-built' })
    expect(positionsOf(link)).toEqual({ rxm: 4 })
  })

  it('opens the program alone in its listing, or as built for one it does not know', async () => {
    const alone = {
      kind: 'program',
      program: 'let x = 40; x + 2',
      language: 'redextape',
      currying: 'curried',
      encoding: 'binary',
      width: null,
      asmTarget: 'x86-64',
      asmListing: 'as-built',
    }
    expect(await opened({ version: 2, listing: 'optimized' })).toEqual({ ...alone, listing: 'optimized' })
    expect(await opened({ version: 2, listing: 'sideways' })).toEqual({ ...alone, listing: 'as-built' })
  })
})

/**
 * **A LINK SHARED UNDER THE UK SPELLING STILL OPENS OPTIMIZED, WITH ITS CLIF AND ASM POSITIONS**: builds before the
 * listing took US spelling wrote `'optimised'`, and a link already shared must open the run its positions are steps
 * of.
 */
describe('a link carrying a listing under the UK spelling', () => {
  const whole = { kind: 'whole', program: 'let x = 40; x + 2', encoding: 'binary', width: null }
  const positions = { clif: 9, asm: 12, rxm: 4 }
  const opened = (fields: Record<string, unknown>) =>
    decodeLink(payloadLink({ positions, ...fields }), ENCODINGS, WIDTHS)
  const positionsOf = (link: OpenedLink) => (link.kind === 'whole' ? link.positions : null)

  it('opens whole and optimized with every position, for a listing or an asm listing of optimised', async () => {
    const both = await opened({ listing: 'optimised', asmListing: 'optimised' })
    expect(both).toMatchObject({ ...whole, listing: 'optimized', asmTarget: 'x86-64', asmListing: 'optimized' })
    expect(positionsOf(both)).toEqual(positions)
    const clif = await opened({ listing: 'optimised' })
    expect(clif).toMatchObject({ ...whole, listing: 'optimized', asmListing: 'as-built' })
    expect(positionsOf(clif)).toEqual(positions)
    const asm = await opened({ asmListing: 'optimised' })
    expect(asm).toMatchObject({ ...whole, listing: 'as-built', asmListing: 'optimized' })
    expect(positionsOf(asm)).toEqual(positions)
  })
})

describe('a link carrying asm target and listing', () => {
  const whole = { kind: 'whole', program: 'let x = 40; x + 2', encoding: 'binary', width: null }
  const positions = { asm: 12, rxm: 4 }
  const opened = (fields: Record<string, unknown>) =>
    decodeLink(payloadLink({ positions, ...fields }), ENCODINGS, WIDTHS)
  const positionsOf = (link: OpenedLink) => (link.kind === 'whole' ? link.positions : null)

  it('round-trips x86-64 optimized and defaults with positions.asm kept', async () => {
    const opt = await opened({ asmListing: 'optimized' })
    expect(opt).toMatchObject({ ...whole, asmTarget: 'x86-64', asmListing: 'optimized' })
    expect(positionsOf(opt)).toEqual(positions)
    const def = await opened({})
    expect(def).toMatchObject({ ...whole, asmTarget: 'x86-64', asmListing: 'as-built' })
    expect(positionsOf(def)).toEqual(positions)
  })

  it('strips positions.asm on arm64 and keeps arm64 and other positions whole', async () => {
    const link = await opened({ asmTarget: 'arm64', asmListing: 'optimized' })
    expect(link).toMatchObject({ ...whole, asmTarget: 'arm64', asmListing: 'optimized' })
    expect(positionsOf(link)).toEqual({ rxm: 4 })
  })

  it('strips positions.asm when asmTarget or asmListing is unrecognized and falls back cleanly', async () => {
    const badTarget = await opened({ asmTarget: 'riscv64', asmListing: 'optimized' })
    expect(badTarget).toMatchObject({ ...whole, asmTarget: 'x86-64', asmListing: 'optimized' })
    expect(positionsOf(badTarget)).toEqual({ rxm: 4 })

    const badListing = await opened({ asmListing: 'sideways' })
    expect(badListing).toMatchObject({ ...whole, asmTarget: 'x86-64', asmListing: 'as-built' })
    expect(positionsOf(badListing)).toEqual({ rxm: 4 })
  })
})

/**
 * **A LINK KEEPS AN LLVM VIEW, AND NO POSITION OF ITS OWN** (LLVM IR view design §4, *Workspaces and links*): the view
 * is a leaf of the link's workspace, and it draws the rxm leg's frames, so the rxm position is its step. A position
 * keyed `llvm` names no leg, so a link carrying one is not whole.
 */
describe('a link that shows an llvm view', () => {
  const tree: LayoutNode = {
    kind: 'split',
    dir: 'row',
    sizes: [0.5, 0.5],
    children: [
      { kind: 'leaf', id: 'source', pane: 'source' },
      { kind: 'leaf', id: 'llvm-0', pane: 'llvm' },
    ],
  }
  const workspace = serializeWorkspace({ ...defaultWorkspace('wide'), tree, focused: 'llvm-0' })

  it('opens whole with the view, at the rxm position', async () => {
    const payload: SharePayload = { ...FORTY_TWO, workspace, positions: { rxm: 4 } }
    const opened = await decodeLink(await encodeLink(payload), ENCODINGS, WIDTHS)
    if (opened.kind !== 'whole') throw new Error(`the link opened as ${opened.kind}`)
    expect(opened.workspace.tree).toEqual(tree)
    expect(opened.workspace.focused).toBe('llvm-0')
    expect(opened.positions).toEqual({ rxm: 4 })
  })

  it('opens the program alone for a position keyed llvm', async () => {
    expect(await decodeLink(payloadLink({ workspace, positions: { llvm: 4 } }), ENCODINGS, WIDTHS)).toMatchObject({
      kind: 'program',
    })
  })
})

/**
 * **A LINK CARRIES THE ARRANGEMENT ON SCREEN AND NO OTHER** (the view layouts spec §4.7). `main.ts` writes one from a
 * workspace it has emptied of them, and `decodeLink` drops them from one that carries them all the same: a link
 * written by hand, or by a build that sent them. Were they not dropped, such a link opened in the page would put its
 * arrangements into force and into the reader's storage.
 */
describe('a link whose workspace carries remembered arrangements', () => {
  const FOUR = defaultArrangement(['source', 'lambda', 'rxm', 'tm'], 'wide')
  const carried = {
    ...defaultWorkspace('wide'),
    arrangements: { 'source+lambda+rxm+tm': FOUR },
    // A VIEW ON SCREEN AND A VIEW ONLY THE REMEMBERED ARRANGEMENT HOLDS, each with something stored for it.
    panels: { 'tm-0': { rules: false }, 'lambda-0': { map: true } },
    display: { 'lambda-0': { layout: 'outline', vars: 'names', map: 'icicle' } },
    tmDisplay: { 'tm-0': { level: 'local', edges: 'chips' } },
  } as const

  it('opens whole, with none of them and nothing stored for the views only they held', async () => {
    const workspace = serializeWorkspace(carried)
    expect(parseWorkspace(workspace)?.arrangements, 'precondition: the workspace parses, and carries one').toEqual(
      carried.arrangements,
    )
    expect(parseWorkspace(workspace)?.panels, 'precondition: and the panel state of a view only it holds').toEqual(
      carried.panels,
    )
    const opened = await decodeLink(payloadLink({ workspace }), ENCODINGS, WIDTHS)
    if (opened.kind !== 'whole') throw new Error(`the link opened as ${opened.kind}`)
    expect(opened.workspace.arrangements, 'the link’s arrangements were read').toEqual({})
    expect(opened.workspace.panels, 'the state of a view only they held was read').toEqual({ 'tm-0': { rules: false } })
    expect(opened.workspace.display).toEqual({})
    expect(opened.workspace.tmDisplay, 'the state of a view on screen was dropped').toEqual(carried.tmDisplay)
    expect(opened.workspace).toEqual({
      ...carried,
      arrangements: {},
      panels: { 'tm-0': { rules: false } },
      display: {},
    })
  })
})

describe('a link whose workspace carries flags', () => {
  const FOUR = defaultArrangement(['source', 'lambda', 'rxm', 'tm'], 'wide')
  const TM = { kind: 'tm', line: '--encoding binary' } as const
  const RXM = { kind: 'rxm', line: '-O2' } as const
  const workspace = serializeWorkspace({
    ...defaultWorkspace('wide'),
    tree: FOUR,
    focused: 'tm-0',
    flags: { 'tm-0': TM, 'rxm-0': RXM },
  })
  const flagsIn = async (accepts: (kind: string) => boolean) => {
    const opened = await decode(payloadLink({ workspace }), ENCODINGS, WIDTHS, accepts)
    return opened.kind === 'whole' ? opened.workspace.flags : opened.kind
  }

  it('opens whole with them, less a line the build refuses', async () => {
    expect(await flagsIn(() => true)).toEqual({ 'tm-0': TM, 'rxm-0': RXM })
    expect(await flagsIn((kind) => kind !== 'tm')).toEqual({ 'rxm-0': RXM })
    expect(await flagsIn(() => false)).toEqual({})
  })
})

/** A link this build makes, whose settings are its views' flags. */
describe('a link with the mark that its settings are in its flags', () => {
  const rxm = (id: string): LayoutNode => ({ kind: 'leaf', id, pane: 'rxm' })
  const TWO_RXM = serializeWorkspace({
    ...defaultWorkspace('wide'),
    tree: { kind: 'split', dir: 'row', sizes: [0.4, 0.3, 0.3], children: [rxm('rxm-0'), rxm('rxm-1'), rxm('rxm-2')] },
    focused: 'rxm-0',
    flags: {
      'rxm-0': { kind: 'rxm', line: '-O2' },
      'rxm-1': { kind: 'rxm', line: '-O1' },
      'rxm-2': { kind: 'rxm', line: '-O3' },
    },
  })
  const TWO: SharePayload = {
    ...FORTY_TWO,
    workspace: TWO_RXM,
    positions: { lambda: 7, rxm: 4 },
    steps: { 'rxm-1': 9, 'rxm-2': 5 },
  }
  const open = async (payload: SharePayload, refused = '') => {
    const opened = await decode(await encodeLink(payload), ENCODINGS, WIDTHS, (_, line) => line !== refused)
    if (opened.kind !== 'whole') throw new Error(`the link opened as ${opened.kind}`)
    return opened
  }

  it("carries two rxm views' flags and steps", async () => {
    const opened = await open(TWO)
    expect(opened.workspace).toEqual(parseWorkspace(TWO_RXM))
    expect(opened.positions).toEqual(TWO.positions)
    expect(opened.steps).toEqual(TWO.steps)
  })

  it('opens whole at the default settings, whatever encoding it has for a page from before flags', async () => {
    for (const encoding of ['binary', 'ternary'])
      expect(await decodeLink(payloadLink({ flags: true, encoding }), ENCODINGS, WIDTHS), encoding).toMatchObject({
        kind: 'whole',
        flags: true,
        ...DEFAULT_SETTINGS,
      })
    const unmarked = await decodeLink(payloadLink({ flags: 1 }), ENCODINGS, WIDTHS)
    expect(unmarked).toMatchObject({ kind: 'whole', encoding: 'binary' })
    expect(unmarked).not.toHaveProperty('flags')
  })

  /** What a page from before views had flags, and from before the symbolic machine, opens `fragment` as. */
  const readBeforeFlags = async (fragment: string) => {
    const { version, program, encoding, positions, ...rest } = JSON.parse(await inflatedOf(fragment))
    if (version !== 1 || typeof program !== 'string' || !['unary', 'binary'].includes(encoding)) return null
    const { version: of, tree } = JSON.parse(rest.workspace)
    if (of !== 2 || Object.keys(positions).some((key) => !LEGS.some((leg) => leg === key))) return null
    const { language = 'redextape', currying = 'curried', width = null, listing = 'as-built' } = rest
    const { asmTarget = 'x86-64', asmListing = 'as-built' } = rest
    return { program, language, currying, encoding, width, listing, asmTarget, asmListing, tree, positions }
  }

  it('the old rules, as written here, open it whole', async () => {
    expect(await readBeforeFlags(await encodeLink(TWO))).toEqual({
      program: TWO.program,
      language: 'redextape',
      currying: 'curried',
      encoding: 'binary',
      width: null,
      listing: 'as-built',
      asmTarget: 'x86-64',
      asmListing: 'as-built',
      tree: parseWorkspace(TWO_RXM)?.tree,
      positions: TWO.positions,
    })
  })

  it('a link whose flags this build refuses opens whole, that view at its default', async () => {
    const own = await open(TWO, '-O1')
    expect(own.workspace.flags).toEqual({
      'rxm-0': { kind: 'rxm', line: '-O2' },
      'rxm-2': { kind: 'rxm', line: '-O3' },
    })
    expect([own.positions, own.steps], 'less the step of the run refused').toEqual([TWO.positions, { 'rxm-2': 5 }])
    const first = await open(TWO, '-O2')
    expect(Object.keys(first.workspace.flags ?? {})).toEqual(['rxm-1', 'rxm-2'])
    expect([first.positions, first.steps], 'where that is the first view').toEqual([{ lambda: 7 }, TWO.steps])
  })

  it('a line refused for its length costs its view its step too', async () => {
    const long = { kind: 'rxm', line: `-O2${' '.repeat(600)}` } as const
    const { flags, ...rest } = parseWorkspace(TWO_RXM) as Workspace
    const withLong = (leaf: string) => serializeWorkspace({ ...rest, flags: { ...flags, [leaf]: long } })
    const first = await open({ ...TWO, workspace: withLong('rxm-0') })
    expect(first.workspace.flags, 'precondition: the line is refused').not.toHaveProperty('rxm-0')
    expect([first.positions, first.steps]).toEqual([{ lambda: 7 }, TWO.steps])
    const second = await open({ ...TWO, workspace: withLong('rxm-1') })
    expect([second.positions, second.steps]).toEqual([TWO.positions, { 'rxm-2': 5 }])
  })

  it('a line refused of a kind its view is not now costs the view nothing', async () => {
    const { flags, ...rest } = parseWorkspace(TWO_RXM) as Workspace
    const workspace = serializeWorkspace({ ...rest, flags: { ...flags, 'rxm-1': { kind: 'tm', line: 'refused' } } })
    expect((await open({ ...TWO, workspace }, 'refused')).steps).toEqual(TWO.steps)
  })

  it.each(['toString', 'constructor', '__proto__'])('a line refused costs a view named %s its step', async (id) => {
    const leaf = (of: string): LayoutNode => ({ kind: 'leaf', id: of, pane: 'rxm' })
    const workspace = serializeWorkspace({
      ...defaultWorkspace('wide'),
      tree: { kind: 'split', dir: 'row', sizes: [0.5, 0.5], children: [leaf('rxm-0'), leaf(id)] },
      focused: 'rxm-0',
      flags: Object.fromEntries([[id, { kind: 'rxm', line: '-O1' }]]),
    })
    const payload = { ...TWO, workspace, steps: Object.fromEntries([[id, 9]]) }
    expect((await open(payload)).steps, 'where the line is taken').toEqual(payload.steps)
    expect(await open(payload, '-O1')).not.toHaveProperty('steps')
  })

  it.each([
    ['an array', []],
    ['null', null],
    ['a number', 4],
    ['a leaf the workspace has not', { 'rxm-1': 9, 'rxm-7': 1 }],
    ['a leg', { rxm: 1 }],
    ['a negative step', { 'rxm-1': -1 }],
    ['a step that is not an integer', { 'rxm-1': 1.5 }],
    ['a step past the safe integers', { 'rxm-1': 2 ** 53 }],
    ['a step written as a string', { 'rxm-1': '7' }],
    ['an object whose only key is `__proto__`', JSON.parse('{"__proto__":1}')],
  ])('a malformed steps opens the link without them: %s', async (_, steps) => {
    const opened = await decodeLink(payloadLink({ flags: true, workspace: TWO_RXM, steps }), ENCODINGS, WIDTHS)
    expect(opened).toMatchObject({ kind: 'whole', positions: { lambda: 7 } })
    expect(opened).not.toHaveProperty('steps')
  })

  it('opens whole with no step at all for a mode this build does not know', async () => {
    const link = payloadLink({ flags: true, workspace: TWO_RXM, steps: TWO.steps, currying: 'sideways' })
    const opened = await decodeLink(link, ENCODINGS, WIDTHS)
    expect(opened).toMatchObject({ kind: 'whole', positions: {} })
    expect(opened).not.toHaveProperty('steps')
  })

  it('opens the program alone with the mark, and none of its settings', async () => {
    expect(await decodeLink(payloadLink({ flags: true, workspace: '{}', width: 8 }), ENCODINGS, WIDTHS)).toEqual({
      kind: 'program',
      program: 'let x = 40; x + 2',
      language: 'redextape',
      currying: 'curried',
      ...DEFAULT_SETTINGS,
      flags: true,
    })
  })
})

describe('a link from before views had flags', () => {
  const flagsFrom = async (link: string) => {
    const opened = await decodeLink(link, ENCODINGS, WIDTHS)
    if (opened.kind !== 'whole') throw new Error(`the link opened as ${opened.kind}`)
    return withSettingsAsFlags(opened.workspace, opened).flags
  }
  const KINDS = ['tm', 'clif', 'asm'] as const
  const workspace = serializeWorkspace({
    ...defaultWorkspace('wide'),
    tree: {
      kind: 'split',
      dir: 'row',
      sizes: Array.from({ length: 6 }, () => 1 / 6),
      children: [0, 1].flatMap((n) => KINDS.map((pane) => ({ kind: 'leaf' as const, id: `${pane}-${n}`, pane }))),
    },
    focused: 'tm-0',
  })

  it.each([
    [{ width: 4 }, { tm: '--encoding binary --field-width 4' }],
    [{ listing: 'optimized' }, { clif: '--cranelift-opt speed' }],
    [{ asmTarget: 'arm64' }, { asm: '--target arm64' }],
    [{ asmListing: 'optimized' }, { asm: '--cranelift-opt speed' }],
  ] as const)("an old link's settings become flags on every view they applied to: %j", async (settings, given) => {
    const link = await linkBeforeFlags({
      program: 'x',
      language: 'redextape',
      encoding: 'binary',
      positions: {},
      workspace,
      ...settings,
    })
    const lines = { tm: '--encoding binary', clif: '', asm: '', ...given }
    expect(await flagsFrom(link)).toEqual(
      Object.fromEntries([0, 1].flatMap((n) => KINDS.map((kind) => [`${kind}-${n}`, { kind, line: lines[kind] }]))),
    )
  })

  it('the frozen link’s too', async () => {
    expect(await flagsFrom(FROZEN)).toEqual({
      'rxm-0': { kind: 'rxm', line: '' },
      'tm-0': { kind: 'tm', line: '--encoding binary' },
    })
  })
})

/**
 * **A LINK'S TREE IS HELD TO THE BOUND A STORED ONE IS** (spec §5.3, amended 2026-10-01): at most 64 splits deep and 64
 * leaves, and leaf ids whose numbers the leaf counter can step past. A workspace past it opens the program alone.
 */
describe("a link whose workspace's tree is past the bound", () => {
  const alone = {
    kind: 'program',
    program: 'let x = 40; x + 2',
    language: 'redextape',
    currying: 'curried',
    encoding: 'binary',
    width: null,
    listing: 'as-built',
    asmTarget: 'x86-64',
    asmListing: 'as-built',
  }
  /** The default workspace's string with `tree` in place of its tree, and `pane-1` focused. */
  const holding = (tree: unknown): string => JSON.stringify({ ...JSON.parse(WORKSPACE), tree, focused: 'pane-1' })
  const lambda = (n: number) => ({ kind: 'leaf', id: `pane-${n}`, pane: 'lambda' })
  /** One split of `n` λ leaves. */
  const flat = (n: number): unknown => ({
    kind: 'split',
    dir: 'row',
    sizes: Array.from({ length: n }, () => 1 / n),
    children: Array.from({ length: n }, (_, i) => lambda(i + 1)),
  })
  /** `depth` splits deep down each split's first child, whose second child is a leaf. */
  const spine = (depth: number): unknown => {
    let node: unknown = lambda(0)
    for (let i = 1; i <= depth; i++)
      node = { kind: 'split', dir: 'row', sizes: [0.5, 0.5], children: [node, lambda(i)] }
    return node
  }
  /** `depth` splits deep down each split's second child, whose first child is a leaf. */
  const trailing = (depth: number): unknown => {
    let node: unknown = lambda(depth)
    for (let i = depth - 1; i >= 0; i--)
      node = { kind: 'split', dir: 'row', sizes: [0.5, 0.5], children: [lambda(i), node] }
    return node
  }

  /**
   * **THE DEEP TREES ARE WRITTEN AS TEXT**, since `JSON.stringify` recurses and a runtime's stack can run out on 10,000
   * splits, while the app reads a link's tree with `JSON.parse` and a walk that stops at the bound. Each text builder
   * writes what `JSON.stringify` writes of its object builder, which the case after the two deep ones holds.
   */
  const lambdaText = (n: number): string => JSON.stringify(lambda(n))
  const spineText = (depth: number): string => {
    let node = lambdaText(0)
    for (let i = 1; i <= depth; i++)
      node = `{"kind":"split","dir":"row","sizes":[0.5,0.5],"children":[${node},${lambdaText(i)}]}`
    return node
  }
  const trailingText = (depth: number): string => {
    let node = lambdaText(depth)
    for (let i = depth - 1; i >= 0; i--)
      node = `{"kind":"split","dir":"row","sizes":[0.5,0.5],"children":[${lambdaText(i)},${node}]}`
    return node
  }
  /** What `holding` writes, with `text`, a tree's JSON, in place of the tree. */
  const holdingText = (text: string): string => {
    const mark = 'the tree goes here'
    return holding(mark).replace(JSON.stringify(mark), () => text)
  }

  it.each([
    ['first', spineText],
    ['second', trailingText],
  ])(
    'opens the program alone, and does not throw, for a tree 10,000 splits deep down its %s children',
    async (_, deep) => {
      await expect(
        decodeLink(payloadLink({ workspace: holdingText(deep(10_000)) }), ENCODINGS, WIDTHS),
      ).resolves.toEqual(alone)
    },
  )

  /** A text builder that wrote a malformed tree would still open the program alone at 10,000 splits. */
  it('writes the deep trees as `JSON.stringify` writes them, and puts them where `holding` does', () => {
    expect(spineText(63)).toBe(JSON.stringify(spine(63)))
    expect(trailingText(63)).toBe(JSON.stringify(trailing(63)))
    expect(holdingText(spineText(63))).toBe(holding(spine(63)))
  })

  it('opens whole with 64 leaves, and the program alone with 65', async () => {
    expect(await decodeLink(payloadLink({ workspace: holding(flat(64)) }), ENCODINGS, WIDTHS)).toMatchObject({
      kind: 'whole',
      workspace: { tree: flat(64) },
    })
    expect(await decodeLink(payloadLink({ workspace: holding(flat(65)) }), ENCODINGS, WIDTHS)).toEqual(alone)
  })

  /** A tree 64 splits deep has at least 65 leaves, so 63 is the deepest that opens whole. */
  it('opens whole 63 splits deep, and the program alone 64 and 65 deep', async () => {
    expect(await decodeLink(payloadLink({ workspace: holding(spine(63)) }), ENCODINGS, WIDTHS)).toMatchObject({
      kind: 'whole',
      workspace: { tree: spine(63) },
    })
    for (const depth of [64, 65])
      expect(
        await decodeLink(payloadLink({ workspace: holding(spine(depth)) }), ENCODINGS, WIDTHS),
        `${depth}`,
      ).toEqual(alone)
  })

  it('opens the program alone for a leaf id whose number the leaf counter cannot step past', async () => {
    const tree = {
      kind: 'split',
      dir: 'row',
      sizes: [0.5, 0.5],
      children: [lambda(1), { ...lambda(2), id: 'pane-1e300' }],
    }
    expect(await decodeLink(payloadLink({ workspace: holding(tree) }), ENCODINGS, WIDTHS)).toEqual(alone)
    tree.children[1] = lambda(2)
    expect(await decodeLink(payloadLink({ workspace: holding(tree) }), ENCODINGS, WIDTHS)).toMatchObject({
      kind: 'whole',
    })
  })
})

describe('isLink', () => {
  it('is a fragment starting `#s=`, and no other', () => {
    expect(isLink('#s=abc')).toBe(true)
    for (const fragment of ['', '#', '#s', '#S=abc', '#section', 's=abc'])
      expect(isLink(fragment), fragment).toBe(false)
  })

  it('reads a fragment that is not a link as nothing to open', async () => {
    expect(await decodeLink('#section', ENCODINGS, WIDTHS)).toEqual({ kind: 'unreadable' })
  })
})
