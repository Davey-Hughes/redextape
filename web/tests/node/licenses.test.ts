import { statSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { importedPackages } from '../../scripts/licences'
import { readRelative } from './read-fixture'

// Vite copies `public/` into the site as-is, so these are the licence texts a visitor can reach at
// `/licenses/…`. They are committed copies; this holds each to the installed package's own, so a version
// bump that changes a licence fails here instead of shipping the old text. Hack's is served as `.txt`
// although the package ships `LICENSE.md`: the image's nginx maps no type to `.md`, so it would send the
// file as `application/octet-stream`, which a browser downloads rather than shows.
describe('the font licences the site ships', () => {
  it('match the installed Hack package', () => {
    expect(readRelative('../../public/licenses/hack-LICENSE.txt')).toBe(
      readRelative('../../node_modules/hack-font/LICENSE.md'),
    )
  })

  it('match the installed Inter package', () => {
    expect(readRelative('../../public/licenses/inter-LICENSE.txt')).toBe(
      readRelative('../../node_modules/@fontsource/inter/LICENSE'),
    )
  })

  it('match the installed STIX Two Math package', () => {
    expect(readRelative('../../public/licenses/stix-two-math-LICENSE.txt')).toBe(
      readRelative('../../node_modules/@fontsource/stix-two-math/LICENSE'),
    )
  })

  it('attribute the STIX Two Math font to its source package', () => {
    expect(importedPackages()).toContain('@fontsource/stix-two-math')
  })
})

describe('the STIX Two Math font', () => {
  it('ships a separate subset under 10 KiB', () => {
    const css = readRelative('../../src/fonts.css')
    const face = css.match(/@font-face\s*\{[^}]*font-family:\s*"STIX Two Math"[^}]*\}/)?.[0]
    expect(face).toContain('url("./stix-symbols.woff2?no-inline")')
    expect(statSync(new URL('../../src/stix-symbols.woff2', import.meta.url)).size).toBeLessThan(10 * 1024)
  })
})
