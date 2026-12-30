import { listedWidth } from './field-width'
import { leaves } from './layout'
import { LEGS } from './legs'
import { type Currying, knownCurrying, knownLanguage, type LanguageId } from './lsp-protocol'
import type { LeafId } from './panes'
import { DEFAULT_SETTINGS, type SETTINGS_IN_FLAGS, settingsInFlags } from './program-store'
import { knownListing, knownTarget, type Leg } from './protocol'
import type { AcceptsLine, FlagKind, OldSettings } from './view-flags'
import { parseWorkspace, serializeWorkspace, type ViewLine, viewsOfLeg, type Workspace, without } from './workspace'

/**
 * SHARE LINKS — Plan 7 part 6a spec §5.1 and §5.3: the program, its language and currying, the workspace with each
 * view's flags, and where each stands, carried in the page's fragment, so a link is never sent to a server. Section
 * citations here are the Plan 7 part 6a spec's unless they name another.
 *
 *     #s= base64url, unpadded (deflate-raw (UTF-8 (JSON
 *       { version: 1, program, language?, currying?, encoding, flags, workspace, positions, steps? })))
 *
 * **`workspace` IS `serializeWorkspace`'s STRING, NOT ITS OBJECT**, so a link's workspace reaches `parseWorkspace`
 * exactly as a stored one does, and is held to the same checks; the object would be a second path (spec §5.1).
 *
 * **NO TEST MAY PIN AN ENCODER'S BYTES.** `CompressionStream` takes no level, and node's encoders and Chrome's write
 * different bytes for one payload, so what is pinned is the decoding of a link Chrome wrote (spec §5.1, §8).
 */

/** What a link's fragment starts with; the payload's base64url follows it. */
export const LINK_PREFIX = '#s='

/**
 * The payload's version. A link of any other opens the program alone (spec §5.3). **A FIELD A PAGE CAN DO WITHOUT NEEDS
 * NO BUMP**, which would open every link there is as its program alone: `language` and `currying` are left out at their
 * defaults, and a page that does not know `flags` or `steps` opens the link whole, each view at its default flags.
 */
export const LINK_VERSION = 1

/**
 * The most bytes a link's payload may inflate to; a link that inflates past it cannot be read (spec §5.3, §7).
 *
 * **THE PAGE PUTS NO BOUND ON A FRAGMENT, SO THIS IS THE ONE.** Chrome keeps a very long fragment set by
 * `history.replaceState` and by assigning `location.hash`, and `hashchange` reports it whole; and deflate inflates
 * zeros a thousandfold or more, so a link far shorter than its payload can inflate past any size.
 *
 * **8 MiB, WHICH IS CHEAP TO READ AND TO REFUSE, AND FAR PAST ANY PROGRAM.** `share-link.test.ts` holds the boundary
 * itself (a payload of exactly the cap is read, one byte over is refused) and `share-link-inflate.test.ts` holds that
 * a link inflating far past it is refused having read little of its input.
 */
export const MAX_LINK_BYTES = 8 * 1024 * 1024

/**
 * **THE INPUT GOES TO THE INFLATE A KILOBYTE AT A TIME**, and only as its output is read, so a link that inflates far
 * past `MAX_LINK_BYTES` is refused having handed the decompressor a few kilobytes of itself and not the whole, which
 * handing it as one blob stream would. `share-link-inflate.test.ts` counts what it is handed.
 */
const INFLATE_PIECE = 1024

/** A leg's step, per leg, as a link carries it; a leg with no step to share is left out (spec §5.1). */
export type Positions = { readonly [L in Leg]?: number }

/** The steps of the views whose run is not the first of its leg (`viewsOfLeg`), by leaf. */
export type Steps = Readonly<Record<LeafId, number>>

/**
 * What `encodeLink` writes. **`SETTINGS_IN_FLAGS` SAYS THAT EACH VIEW'S FLAGS ARE IN `workspace`**, a
 * `serializeWorkspace` string, and has the encoding without which a page from before flags would not open it whole.
 * **THE `language` IS ALWAYS GIVEN**, though `'redextape'` writes none: one left out would open another language's
 * program as redextape. **A `currying` IS GIVEN ONLY WHEN ALL AT ONCE**: left out, it is curried.
 */
export type SharePayload = typeof SETTINGS_IN_FLAGS & {
  readonly program: string
  readonly language: LanguageId
  readonly currying?: 'all-at-once'
  readonly workspace: string
  readonly positions: Positions
  readonly steps?: Steps
}

/** A link's settings, `encoding` being `null` for one this build does not have. */
type LinkSettings = Omit<OldSettings, 'encoding'> & { readonly encoding: string | null }

/**
 * What a link opens (spec §5.3): the whole of it; the program alone, in its language where that is one of this build's
 * (`null` where it is not); or nothing, where no program can be read from it.
 *
 * **WITHOUT `flags`, ITS SETTINGS ARE WHAT A LINK FROM BEFORE FLAGS RAN ALL ITS VIEWS UNDER.** With it they are the
 * defaults and say nothing: the views' flags are in `workspace`, and a program alone leaves the reader's as they are.
 *
 * **WITH `llvmOnRxm`, ITS LLVM VIEWS SHOWED RXM RUNS**, so every step it has for one is an rxm run's: it shows an llvm
 * view and has no `llvm` position, which a page whose llvm views have runs of their own always gives
 * (`share-positions.ts`'s `stepsByView`).
 */
export type OpenedLink =
  | ({
      readonly kind: 'whole'
      readonly program: string
      readonly language: LanguageId
      readonly currying: Currying
      readonly flags?: true
      readonly workspace: Workspace
      readonly positions: Positions
      readonly steps?: Steps
      readonly llvmOnRxm?: true
    } & OldSettings)
  | ({
      readonly kind: 'program'
      readonly program: string
      readonly language: LanguageId | null
      readonly currying: Currying
      readonly flags?: true
    } & LinkSettings)
  | { readonly kind: 'unreadable' }

/**
 * What the page says of a link that opened its program alone: what of it was left out, and where its language is none of
 * this build's, that the program is read as redextape for want of it.
 */
export function openedAlone(opened: Extract<OpenedLink, { kind: 'program' }>): string {
  const encoding = opened.encoding === null ? 'encoding, ' : ''
  const leftOut = `its ${encoding}workspace${opened.flags ? ', compile flags' : ''} and step positions were left out`
  return opened.language === null
    ? `opened a shared link's program as redextape — its language is not one this build knows, and ${leftOut}`
    : `opened a shared link's program — ${leftOut}`
}

/** Whether `fragment` — `location.hash` — is a share link rather than any other fragment. */
export const isLink = (fragment: string): boolean => fragment.startsWith(LINK_PREFIX)

function toBase64url(bytes: Uint8Array): string {
  let binary = ''
  // IN PIECES, since a spread of a large array exceeds the engine's argument limit.
  for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(binary).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '')
}

/** The bytes of unpadded base64url `text`, or `null` for anything else. */
function fromBase64url(text: string): Uint8Array | null {
  if (!/^[A-Za-z0-9_-]*$/.test(text)) return null
  let binary: string
  try {
    binary = atob(text.replaceAll('-', '+').replaceAll('_', '/'))
  } catch {
    return null
  }
  return Uint8Array.from(binary, (c) => c.charCodeAt(0))
}

async function deflate(text: string): Promise<Uint8Array> {
  const stream = new Blob([new TextEncoder().encode(text)]).stream().pipeThrough(new CompressionStream('deflate-raw'))
  return new Uint8Array(await new Response(stream).arrayBuffer())
}

/** `bytes` inflated, or `null` where they are not a whole deflate-raw stream or inflate past `MAX_LINK_BYTES`. */
async function inflate(bytes: Uint8Array): Promise<Uint8Array | null> {
  let at = 0
  const source = new ReadableStream<Uint8Array<ArrayBuffer>>(
    {
      pull(controller) {
        if (at >= bytes.length) {
          controller.close()
          return
        }
        controller.enqueue(bytes.slice(at, at + INFLATE_PIECE))
        at += INFLATE_PIECE
      },
    },
    { highWaterMark: 0 },
  )
  const reader = source.pipeThrough(new DecompressionStream('deflate-raw')).getReader()
  const pieces: Uint8Array[] = []
  let total = 0
  try {
    for (;;) {
      const { done, value } = await reader.read()
      if (done) break
      total += value.byteLength
      if (total > MAX_LINK_BYTES) {
        reader.cancel().catch(() => {})
        return null
      }
      pieces.push(value)
    }
  } catch {
    // A STREAM THAT IS NOT DEFLATE, OR IS CUT SHORT, OR HAS BYTES AFTER ITS END: the decompressor errors on each.
    return null
  }
  const out = new Uint8Array(total)
  let into = 0
  for (const piece of pieces) {
    out.set(piece, into)
    into += piece.byteLength
  }
  return out
}

/**
 * The fragment carrying `payload`: `#s=` and the payload, deflated and in base64url. **A `language` ONLY WHEN IT IS NOT
 * redextape**, so a redextape link reads the same to every build at this version. **A `currying` ONLY WHEN ALL AT
 * ONCE**, for the same reason; it is carried because every position is a step of the run of one mode.
 */
export async function encodeLink(payload: SharePayload): Promise<string> {
  const json = JSON.stringify({
    version: LINK_VERSION,
    program: payload.program,
    ...(payload.language === 'redextape' ? {} : { language: payload.language }),
    ...(payload.currying === undefined ? {} : { currying: payload.currying }),
    encoding: payload.encoding,
    flags: payload.flags,
    workspace: payload.workspace,
    positions: payload.positions,
    ...(payload.steps === undefined ? {} : { steps: payload.steps }),
  })
  return `${LINK_PREFIX}${toBase64url(await deflate(json))}`
}

/**
 * `v` as steps: an object whose keys are all among `keys` and whose values are safe integers of 0 or more, or `null`.
 */
function parseSteps(v: unknown, keys: readonly string[]): Steps | null {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) return null
  const steps = Object.entries(v)
  const isStep = (step: unknown): boolean => Number.isSafeInteger(step) && (step as number) >= 0
  return steps.every(([key, step]) => keys.includes(key) && isStep(step)) ? Object.fromEntries(steps) : null
}

/**
 * What the link `fragment` opens, given this build's `encodings`, `widths` and the flags it `accepts` (spec §5.3).
 *
 * **WHOLE ONLY WHEN EVERY FIELD BUT `steps` HOLDS**: version 1, a string program, a language and an encoding this build
 * has, a workspace `parseWorkspace` takes, and positions whose keys are legs and whose values are safe integers of 0
 * or more. With anything else, a string program opens alone, in its language and under its encoding where this build
 * has them. Without a string program — base64url that is not, a stream that does not inflate or
 * inflates past `MAX_LINK_BYTES`, bytes that are not UTF-8 JSON, JSON that is not an object — nothing opens.
 *
 * **IT CANNOT THROW, AND WHAT IT RETURNS CANNOT REJECT** (spec §5.3, amended 2026-10-01): a throw while the workspace is
 * read refuses the workspace, so the program opens alone, and any other throw makes the link unreadable. So `main.ts`
 * always clears the fragment and says what became of the link, and its two calls carry no `.catch`, which nothing
 * could reach. Uncaught, a throw out of `parseWorkspace` would make `main()` reject at start-up with the fragment
 * still on the page. The bound on a tree in `layout.ts`'s `parseTree` stops a deep tree's throw; the two `try`s hold
 * for any other, such as a decompressor without `deflate-raw`.
 */
export async function decodeLink(
  fragment: string,
  encodings: readonly string[],
  widths: readonly number[],
  accepts: AcceptsLine,
): Promise<OpenedLink> {
  try {
    return await readLink(fragment, encodings, widths, accepts)
  } catch {
    return { kind: 'unreadable' }
  }
}

/**
 * A link's workspace, and its views whose line this build refuses. Each opens on its default, so a step the link has
 * for it is one of another run.
 */
type LinkWorkspace = { readonly workspace: Workspace; readonly refused: ReadonlySet<LeafId> }

/**
 * `raw` as `parseWorkspace` reads it, with a throw read as a refusal: `decodeLink`'s doc has why.
 *
 * **A LINK CARRIES THE ARRANGEMENT ON SCREEN AND NO OTHER** (the view layouts spec §4.7), and that is held where one is
 * read as well as where one is made. `parseWorkspace` takes a workspace's `arrangements`, so a link written by hand,
 * or by a build that sent them, would open with them: they would go into force and into the reader's storage, with
 * what the link stored for the views only they held. So what is read is written again without them, as `main.ts`
 * writes a link's workspace, and read back: `serializeWorkspace` drops what is stored for a view no tree holds.
 */
function readWorkspace(raw: string, accepts: AcceptsLine): LinkWorkspace | null {
  try {
    const kinds = new Map<LeafId, FlagKind>()
    const read = parseWorkspace(raw, accepts, (leaf, kind) => kinds.set(leaf, kind))
    const workspace = read && parseWorkspace(serializeWorkspace({ ...read, arrangements: {} }), accepts)
    if (workspace === null) return null
    // A line of a kind its view is not now has no part in the run the view shows.
    const refused = LEGS.flatMap((leg) => viewsOfLeg(workspace, leg)).filter(
      ({ leaf, kind }) => kinds.get(leaf) === kind,
    )
    return { workspace, refused: new Set(refused.map(({ leaf }) => leaf)) }
  } catch {
    return null
  }
}

/**
 * The settings of `e`, a link from before views had flags, and the legs whose position in it is a step of a run this
 * build cannot make. People keep such links, and they are to go on opening. **A WIDTH, A LISTING OR A TARGET IT DOES
 * NOT KNOW READS AS THE DEFAULT, AND DEMOTES NOTHING** (the TM width design, decision 15): a link demoted over it would
 * drop its workspace for a field that only says how one leg runs. That leg's position is what goes, since the run at
 * the default is another. An arm64 listing has no steps at all.
 */
function readSettings(
  e: Readonly<Record<string, unknown>>,
  encodings: readonly string[],
  widths: readonly number[],
): { readonly settings: LinkSettings; readonly lost: ReadonlySet<Leg> } {
  const width = listedWidth(e.width, widths)
  const listing = knownListing(e.listing)
  const asmTarget = knownTarget(e.asmTarget)
  const asmListing = knownListing(e.asmListing)
  const lost = new Set<Leg>()
  if (e.width !== undefined && width === null) lost.add('tm')
  if (e.listing !== undefined && listing === null) lost.add('clif')
  if (e.asmTarget !== undefined && asmTarget !== 'x86-64') lost.add('asm')
  if (e.asmListing !== undefined && asmListing === null) lost.add('asm')
  const settings = {
    encoding: typeof e.encoding === 'string' && encodings.includes(e.encoding) ? e.encoding : null,
    width,
    listing: listing ?? 'as-built',
    asmTarget: asmTarget ?? 'x86-64',
    asmListing: asmListing ?? 'as-built',
  }
  return { settings, lost }
}

/** The view of `ws` whose run a link's `positions` has `leg`'s step of (`OpenedLink`'s `llvmOnRxm`). */
export const firstViewOf = (ws: Workspace, leg: Leg, llvmOnRxm?: boolean): ViewLine | undefined =>
  viewsOfLeg(ws, leg, ...(llvmOnRxm && leg === 'rxm' ? (['llvm'] as const) : []))[0]

/** What `decodeLink` returns, where nothing throws. */
async function readLink(
  fragment: string,
  encodings: readonly string[],
  widths: readonly number[],
  accepts: AcceptsLine,
): Promise<OpenedLink> {
  const unreadable: OpenedLink = { kind: 'unreadable' }
  if (!isLink(fragment)) return unreadable
  const bytes = fromBase64url(fragment.slice(LINK_PREFIX.length))
  if (bytes === null) return unreadable
  const inflated = await inflate(bytes)
  if (inflated === null) return unreadable
  let parsed: unknown
  try {
    parsed = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(inflated))
  } catch {
    return unreadable
  }
  if (typeof parsed !== 'object' || parsed === null) return unreadable
  const e = parsed as Record<string, unknown>
  if (typeof e.program !== 'string') return unreadable
  // A LANGUAGE IT DOES NOT KNOW OPENS THE PROGRAM ALONE: every position is a step of a run this build cannot make.
  const language = e.language === undefined ? 'redextape' : knownLanguage(e.language)
  // A MODE IT DOES NOT KNOW READS AS CURRIED, AND DEMOTES NOTHING, for the width's reason (`readSettings`). EVERY STEP
  // IS DROPPED: the mode is how the whole program is lowered, so each is one of a run this build cannot make.
  const knownMode = knownCurrying(e.currying)
  const ranInAnotherMode = e.currying !== undefined && knownMode === null
  const read = {
    program: e.program,
    currying: knownMode ?? 'curried',
    ...(settingsInFlags(e) ? { flags: true as const } : {}),
  }
  const { settings, lost } = settingsInFlags(e)
    ? { settings: DEFAULT_SETTINGS, lost: new Set<Leg>() }
    : readSettings(e, encodings, widths)
  const { encoding } = settings
  const opened = typeof e.workspace === 'string' ? readWorkspace(e.workspace, accepts) : null
  const positions = parseSteps(e.positions, LEGS)
  if (e.version !== LINK_VERSION || language === null || encoding === null || opened === null || positions === null) {
    return { kind: 'program', ...read, language, ...settings }
  }
  const { workspace, refused } = opened
  const llvmOnRxm = positions.llvm === undefined && viewsOfLeg(workspace, 'llvm').length > 0
  const whole = {
    kind: 'whole',
    ...read,
    language,
    ...settings,
    encoding,
    workspace,
    ...(llvmOnRxm ? { llvmOnRxm: true as const } : {}),
  } as const
  if (ranInAnotherMode) return { ...whole, positions: {} }
  const ofRefused = LEGS.filter((leg) => {
    const first = firstViewOf(workspace, leg, llvmOnRxm)
    return first !== undefined && refused.has(first.leaf)
  })
  const ids = leaves(workspace.tree).map(({ id }) => id)
  // WHATEVER IS WRONG WITH `steps` COSTS THE LINK NOTHING ELSE: the views it speaks for open at their first step.
  const steps = without(parseSteps(e.steps, ids) ?? {}, refused)
  return {
    ...whole,
    positions: without(positions, new Set([...lost, ...ofRefused])),
    ...(Object.keys(steps).length === 0 ? {} : { steps }),
  }
}
