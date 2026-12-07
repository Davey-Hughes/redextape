import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { LISTING_TOKEN_KINDS, tokenClass } from '../../src/listing-tokens'

/**
 * THE STYLESHEET COLOURS EVERY LISTING TOKEN KIND, AND ONLY THOSE (`listing-tokens.ts`): a kind a tokenizer emits with no
 * rule would draw as plain text in all three listings, and a rule for a kind no tokenizer emits colours nothing.
 */

const css = readFileSync(fileURLToPath(new URL('../../src/style.css', import.meta.url)), 'utf8').replace(
  /\/\*[\s\S]*?\*\//g,
  '',
)

/** Each rule's selectors, each run of whitespace one space, with its body. */
function rules(text: string): { selectors: string[]; body: string }[] {
  return [...text.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, before = '', body = '']) => ({
    selectors: before
      .slice(before.lastIndexOf(';') + 1)
      .split(',')
      .map((s) => s.trim().replace(/\s+/g, ' ')),
    body,
  }))
}

const all = rules(css)
const coloured = LISTING_TOKEN_KINDS.filter((k) => k !== 'plain')

describe('the listing token colours', () => {
  it.each(coloured)('gives %s a colour of its own rule, from the palette', (kind) => {
    const own = all.filter((r) => r.selectors.includes(`.${tokenClass(kind)}`))
    expect(own.length, `a rule for .${tokenClass(kind)} alone`).toBe(1)
    expect(own[0]?.body).toMatch(/(?:^|[;\s])color\s*:\s*var\(--[a-z-]+\)/)
  })

  it('names no listing token class but the kinds, nor an rxm or asm token class of its own', () => {
    const named = new Set([...css.matchAll(/\.((?:listing|rxm|mc)-tok-[a-z]+)/g)].map(([, c]) => c))
    expect([...named].sort()).toEqual(coloured.map((k) => tokenClass(k)).sort())
  })
})
