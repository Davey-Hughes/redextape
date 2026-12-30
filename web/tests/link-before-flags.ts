import type { LanguageId } from '../src/lsp-protocol'
import { LINK_PREFIX, type Positions } from '../src/share-link'

/**
 * What a link had before views had flags: the settings of all its views at once, each but the encoding left out at its
 * default.
 */
export type LinkBeforeFlags = {
  readonly program: string
  readonly language: LanguageId
  readonly currying?: 'all-at-once'
  readonly encoding: string
  readonly width?: number | null
  readonly listing?: 'optimized'
  readonly asmTarget?: 'arm64'
  readonly asmListing?: 'optimized'
  readonly workspace: string
  readonly positions: Positions
}

/** A link as a page wrote one before views had flags. Such links are kept and shared, and are to go on opening. */
export async function linkBeforeFlags(link: LinkBeforeFlags): Promise<string> {
  const { language, width, ...rest } = link
  const json = JSON.stringify({
    version: 1,
    ...(language === 'redextape' ? {} : { language }),
    ...(typeof width === 'number' ? { width } : {}),
    ...rest,
  })
  return linkOfJson(json)
}

/** A link whose payload is `json`, as every page has deflated and written one. */
export async function linkOfJson(json: string): Promise<string> {
  const deflated = new Blob([json]).stream().pipeThrough(new CompressionStream('deflate-raw'))
  const bytes = new Uint8Array(await new Response(deflated).arrayBuffer())
  const binary = Array.from(bytes, (byte) => String.fromCharCode(byte)).join('')
  return `${LINK_PREFIX}${btoa(binary).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '')}`
}
