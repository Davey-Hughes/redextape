import { listedWidth } from './field-width'
import { LEGS } from './legs'
import { type Currying, knownCurrying, knownLanguage, type LanguageId } from './lsp-protocol'
import { knownListing, knownTarget, type Leg, type Listing, type McTarget } from './protocol'
import { parseWorkspace, serializeWorkspace, type Workspace } from './workspace'

/**
 * SHARE LINKS — Plan 7 part 6a spec §5.1 and §5.3: the program, its language, currying, encoding, width and listing,
 * the workspace and where each leg stands, carried in the page's fragment, so a link is never sent to a server. Section
 * citations here are the Plan 7 part 6a spec's unless they name another.
 *
 *     #s= base64url, unpadded (deflate-raw (UTF-8 (JSON
 *       { version: 1, program, language?, currying?, encoding, width?, listing?, workspace, positions })))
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
 * The payload's version. A link of any other opens the program alone (spec §5.3). **`width` NEEDS NO BUMP**, for
 * `PROGRAM_VERSION`'s reason: an auto link carries no `width`, and a bump would open every version-1 link as its
 * program alone. **NOR DO `listing`, `language` AND `currying`**: a link as built carries no listing, a redextape
 * program's no language, and a curried program's no currying.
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

/**
 * What `encodeLink` writes: the program, its language, currying, encoding, width and listing, the workspace as
 * `serializeWorkspace` wrote it, and positions. A `width` left out is auto, as `null` is, and neither writes one. **A
 * `listing` IS GIVEN ONLY WHEN OPTIMISED**: left out, it is as built. **THE `language` IS ALWAYS GIVEN**, though
 * `'redextape'` writes none: one left out would open another language's program as redextape. **A `currying` IS GIVEN
 * ONLY WHEN ALL AT ONCE**: left out, it is curried.
 */
export type SharePayload = {
  readonly program: string
  readonly language: LanguageId
  readonly currying?: 'all-at-once'
  readonly encoding: string
  readonly width?: number | null | undefined
  readonly listing?: 'optimised'
  readonly asmTarget?: 'arm64'
  readonly asmListing?: 'optimised'
  readonly workspace: string
  readonly positions: Positions
}

/**
 * What a link opens (spec §5.3): the whole of it; the program alone, in its language and under its encoding where each
 * is one of this build's (`null` where it is not); or nothing, where no program can be read from it. Either of the first
 * two carries its currying, its width, `null` for auto, its listing, and its asm target/listing.
 */
export type OpenedLink =
  | {
      readonly kind: 'whole'
      readonly program: string
      readonly language: LanguageId
      readonly currying: Currying
      readonly encoding: string
      readonly width: number | null
      readonly listing: Listing
      readonly asmTarget: McTarget
      readonly asmListing: Listing
      readonly workspace: Workspace
      readonly positions: Positions
    }
  | {
      readonly kind: 'program'
      readonly program: string
      readonly language: LanguageId | null
      readonly currying: Currying
      readonly encoding: string | null
      readonly width: number | null
      readonly listing: Listing
      readonly asmTarget: McTarget
      readonly asmListing: Listing
    }
  | { readonly kind: 'unreadable' }

/**
 * What the page says of a link that opened its program alone: what of it was left out, and where its language is none of
 * this build's, that the program is read as redextape for want of it.
 */
export function openedAlone(opened: Extract<OpenedLink, { kind: 'program' }>): string {
  const leftOut = `its ${opened.encoding === null ? 'encoding, ' : ''}workspace and step positions were left out`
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
 * The fragment carrying `payload`: `#s=` and the payload, deflated and in base64url. **A `width` ONLY WHEN PINNED**
 * (the TM width design, decisions 14 and 16): a link without one means auto, so an auto link has no `width` and reads
 * the same to every build at this version. It is carried because a TM position is a step of one run, and the program at another width is another run.
 * **A `listing` ONLY WHEN OPTIMISED**, for the same reasons: a CLIF position is a step of the run of one listing. **A
 * `language` ONLY WHEN IT IS NOT redextape**, so a redextape link reads the same to every build at this version. **A
 * `currying` ONLY WHEN ALL AT ONCE**, for the width's reasons: every leg's position is a step of the run of one mode.
 */
export async function encodeLink(payload: SharePayload): Promise<string> {
  const json = JSON.stringify({
    version: LINK_VERSION,
    program: payload.program,
    ...(payload.language === 'redextape' ? {} : { language: payload.language }),
    ...(payload.currying === undefined ? {} : { currying: payload.currying }),
    encoding: payload.encoding,
    ...(typeof payload.width === 'number' ? { width: payload.width } : {}),
    ...(payload.listing === undefined ? {} : { listing: payload.listing }),
    ...(payload.asmTarget === undefined ? {} : { asmTarget: payload.asmTarget }),
    ...(payload.asmListing === undefined ? {} : { asmListing: payload.asmListing }),
    workspace: payload.workspace,
    positions: payload.positions,
  })
  return `${LINK_PREFIX}${toBase64url(await deflate(json))}`
}

/** `v` as positions: an object whose keys are legs and whose values are safe integers of 0 or more, or `null`. */
function parsePositions(v: unknown): Positions | null {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) return null
  const out: { [L in Leg]?: number } = {}
  for (const [key, step] of Object.entries(v)) {
    const leg = LEGS.find((l) => l === key)
    if (leg === undefined || !Number.isSafeInteger(step) || (step as number) < 0) return null
    out[leg] = step as number
  }
  return out
}

/**
 * What the link `fragment` opens, given this build's `encodings` and `widths` (spec §5.3).
 *
 * **WHOLE ONLY WHEN EVERY FIELD HOLDS**: version 1, a string program, a language and an encoding this build has, a
 * workspace `parseWorkspace` takes, and positions whose keys are legs and whose values are safe integers of 0 or more.
 * With anything else, a string program opens alone, in its language and under its encoding where this build has them.
 * Without a string program — base64url that is not, a stream that does not inflate or inflates past `MAX_LINK_BYTES`,
 * bytes that are not UTF-8 JSON, JSON that is not an object — nothing opens.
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
): Promise<OpenedLink> {
  try {
    return await readLink(fragment, encodings, widths)
  } catch {
    return { kind: 'unreadable' }
  }
}

/**
 * `raw` as `parseWorkspace` reads it, with a throw read as a refusal: `decodeLink`'s doc has why.
 *
 * **A LINK CARRIES THE ARRANGEMENT ON SCREEN AND NO OTHER** (the view layouts spec §4.7), and that is held where one is
 * read as well as where one is made. `parseWorkspace` takes a workspace's `arrangements`, so a link written by hand,
 * or by a build that sent them, would open with them: they would go into force and into the reader's storage, with
 * what the link stored for the views only they held. So what is read is written again without them, as `main.ts`
 * writes a link's workspace, and read back: `serializeWorkspace` drops what is stored for a view no tree holds.
 */
function readWorkspace(raw: string): Workspace | null {
  try {
    const read = parseWorkspace(raw)
    return read === null ? null : parseWorkspace(serializeWorkspace({ ...read, arrangements: {} }))
  } catch {
    return null
  }
}

/** What `decodeLink` returns, where nothing throws. */
async function readLink(
  fragment: string,
  encodings: readonly string[],
  widths: readonly number[],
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
  const encoding = typeof e.encoding === 'string' && encodings.includes(e.encoding) ? e.encoding : null
  // A MODE IT DOES NOT KNOW READS AS CURRIED, AND DEMOTES NOTHING, for the width's reason below. EVERY POSITION IS
  // DROPPED: the mode is how the whole program is lowered, so each leg's is a step of a run this build cannot make.
  const knownMode = knownCurrying(e.currying)
  const currying = knownMode ?? 'curried'
  // A WIDTH IT DOES NOT LIST READS AS AUTO, AND DEMOTES NOTHING (the TM width design, decision 15): a link demoted over
  // it would drop its workspace for a field that only says how its TM runs. ITS TM POSITION IS DROPPED: it is a step
  // of the run at the width the link names, and the auto run here is another run.
  const width = listedWidth(e.width, widths)
  // A LISTING IT DOES NOT KNOW READS AS BUILT, AND DEMOTES NOTHING, for the width's reason. ITS CLIF POSITION IS
  // DROPPED: it is a step of the run of the listing the link names, and the run as built here is another run.
  const known = knownListing(e.listing)
  const listing = known ?? 'as-built'
  const knownAsmTarget = knownTarget(e.asmTarget)
  const asmTarget: McTarget = knownAsmTarget ?? 'x86-64'
  const knownAsmListing = knownListing(e.asmListing)
  const asmListing: Listing = knownAsmListing ?? 'as-built'
  const workspace = typeof e.workspace === 'string' ? readWorkspace(e.workspace) : null
  const positions = parsePositions(e.positions)
  if (
    e.version !== LINK_VERSION ||
    language === null ||
    encoding === null ||
    workspace === null ||
    positions === null
  ) {
    return { kind: 'program', program: e.program, language, currying, encoding, width, listing, asmTarget, asmListing }
  }
  const ranInAnotherMode = e.currying !== undefined && knownMode === null
  const ranAtAnotherWidth = e.width !== undefined && width === null
  const ranInAnotherListing = e.listing !== undefined && known === null
  // Unrecognized asm settings fall back cleanly; non-executable arm64 has no step position either.
  const badAsm =
    (e.asmTarget !== undefined && knownAsmTarget === null) ||
    (e.asmListing !== undefined && knownAsmListing === null) ||
    asmTarget === 'arm64'
  const { tm, clif, asm, ...rest }: Positions = ranInAnotherMode ? {} : positions
  return {
    kind: 'whole',
    program: e.program,
    language,
    currying,
    encoding,
    width,
    listing,
    asmTarget,
    asmListing,
    workspace,
    positions: {
      ...rest,
      ...(tm === undefined || ranAtAnotherWidth ? {} : { tm }),
      ...(clif === undefined || ranInAnotherListing ? {} : { clif }),
      ...(asm === undefined || badAsm ? {} : { asm }),
    },
  }
}
