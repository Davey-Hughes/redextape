import { computeAccessibleName } from 'dom-accessibility-api'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { commands } from 'vitest/browser'
import ABOUT from '../../about.html?raw'
import HELP from '../../help.html?raw'
import INDEX from '../../index.html?raw'
import LICENCES from '../../licences.html?raw'
import PRIVACY from '../../privacy.html?raw'
import SVG from '../../public/favicon.svg?raw'
import '../../src/pages.css'
import { STYLE_IDS } from '../../src/skin'
import { mountAt, rem, until } from './harness'

/**
 * The red tape logo before the wordmark, on a page beside the app and on the app. 1280 px wide, a width at which the
 * logo adds no row to the header in any style; at some narrower ones it does (the roadmap's favicon entry).
 */
const WIDTH = 1280

/** The logo's own file: the tester's server answers `/favicon.svg` with Vitest's icon, not this one. */
const LOGO = `data:image/svg+xml,${encodeURIComponent(SVG)}`

const header = (): HTMLElement => document.querySelector('header.bar') as HTMLElement
const wordmark = (): HTMLElement => header().querySelector('.wordmark') as HTMLElement
const logo = (): HTMLImageElement => wordmark().querySelector('img') as HTMLImageElement

/** The box the word's own glyphs take, measured on its text rather than on the wordmark around the logo. */
function word(): DOMRect {
  const text = [...wordmark().childNodes].find((n) => n.nodeType === Node.TEXT_NODE && n.textContent?.trim() !== '')
  const range = document.createRange()
  range.selectNodeContents(text as Node)
  return range.getBoundingClientRect()
}

const middle = (r: DOMRect): number => (r.top + r.bottom) / 2

/** `html`'s header, and its body's class, by which `pages.css` hides a page's logo. */
const headerOf = (html: string): string => /<header class="bar">[\s\S]*?<\/header>/.exec(html)?.[0] ?? ''
const bodyClassOf = (html: string): string => /<body(?: class="([^"]*)")?>/.exec(html)?.[1] ?? ''

/** Put the window at `width`, its height kept, and read the logo's `display` and its drawn box. */
async function logoAt(width: number): Promise<{ display: string; width: number; height: number }> {
  const { page } = await import('vitest/browser')
  await page.viewport(width, window.innerHeight)
  await until(() => window.innerWidth === width, `the window at ${width} px`)
  const box = logo().getBoundingClientRect()
  return { display: getComputedStyle(logo()).display, width: box.width, height: box.height }
}

const PHONE = '(max-width: 30rem)'

/** The header's height with the logo taken out, the logo then put back where it was. */
function heightWithoutLogo(): number {
  const img = logo()
  const [parent, next] = [img.parentNode as Node, img.nextSibling]
  img.remove()
  const height = header().getBoundingClientRect().height
  parent.insertBefore(img, next)
  return height
}

/** Draw the page in `style` and `theme`, its fonts and the logo loaded. */
async function dress(style: string, theme: 'light' | 'dark'): Promise<void> {
  document.documentElement.dataset.style = style
  document.documentElement.dataset.theme = theme
  await document.fonts.ready
  await until(() => logo().complete && logo().naturalWidth > 0, 'the logo to load')
}

/** The cases each header answers, `name` naming it. */
function logoCases(name: string): void {
  it.each(STYLE_IDS)(`in %s, ${name}'s logo sits left of the word and centred on it`, async (style) => {
    await dress(style, 'light')
    const [img, text] = [logo().getBoundingClientRect(), word()]
    expect(text.width, 'precondition: the word is drawn').toBeGreaterThan(0)
    expect(img.right, 'the logo ends before the word starts').toBeLessThanOrEqual(text.left)
    expect(Math.abs(middle(img) - middle(text)), 'the logo centred on the word, in px').toBeLessThanOrEqual(1)
  })

  it.each(STYLE_IDS)(`in %s, ${name}'s header is as tall with the logo as without it`, async (style) => {
    await dress(style, 'light')
    expect(header().getBoundingClientRect().height).toBe(heightWithoutLogo())
  })

  it(`keeps ${name}'s logo its own colours in every style and theme`, async () => {
    for (const style of STYLE_IDS) {
      for (const theme of ['light', 'dark'] as const) {
        await dress(style, theme)
        for (let el: Element | null = logo(); el !== null; el = el.parentElement) {
          const css = getComputedStyle(el)
          expect([css.filter, css.mixBlendMode, css.opacity], `${style}, ${theme}: <${el.localName}>`).toEqual([
            'none',
            'normal',
            '1',
          ])
        }
      }
    }
  })
}

afterAll(() => {
  delete document.documentElement.dataset.style
  delete document.documentElement.dataset.theme
})

describe('the wordmark on a page beside the app', () => {
  beforeAll(async () => {
    const { page } = await import('vitest/browser')
    await page.viewport(WIDTH, 600)
    document.body.className = bodyClassOf(ABOUT)
    document.body.innerHTML = headerOf(ABOUT)
    logo().src = LOGO
  })

  logoCases('about.html')

  it.each([
    ['about', ABOUT],
    ['help', HELP],
    ['licences', LICENCES],
    ['privacy', PRIVACY],
  ])("hides %s.html's logo at a phone's width, 30rem and below, and shows it a pixel wider", async (_, html) => {
    const { page } = await import('vitest/browser')
    const height = window.innerHeight
    try {
      document.body.className = bodyClassOf(html)
      document.body.innerHTML = headerOf(html)
      logo().src = LOGO
      await dress('paper', 'light')
      const phone = 30 * rem()
      for (const width of [320, 390, phone]) {
        const hidden = await logoAt(width)
        expect(matchMedia(PHONE).matches, `precondition: ${width} px is a phone's width`).toBe(true)
        expect(hidden, `at ${width} px`).toEqual({ display: 'none', width: 0, height: 0 })
      }
      const shown = await logoAt(phone + 1)
      expect(matchMedia(PHONE).matches, "precondition: a pixel wider than a phone's width").toBe(false)
      expect(shown, 'a pixel wider than 30rem').toEqual({ display: 'block', width: 22, height: 22 })
    } finally {
      document.body.className = bodyClassOf(ABOUT)
      document.body.innerHTML = headerOf(ABOUT)
      logo().src = LOGO
      await page.viewport(WIDTH, height)
    }
  })

  it("leaves the link's accessible name the word alone", () => {
    expect(computeAccessibleName(wordmark())).toBe('redextape')
  })

  it('takes its place before the logo has loaded, so the load moves nothing', async () => {
    await dress('paper', 'light')
    const [left, height] = [word().left, header().getBoundingClientRect().height]
    const loaded = logo()
    const pending = document.createElement('img')
    for (const { name, value } of loaded.attributes) if (name !== 'src') pending.setAttribute(name, value)
    await commands.holdRequests('favicon.svg?held')
    try {
      pending.src = '/favicon.svg?held'
      loaded.replaceWith(pending)
      expect(pending.complete, 'precondition: the logo has not loaded').toBe(false)
      expect([word().left, header().getBoundingClientRect().height]).toEqual([left, height])
    } finally {
      await commands.releaseRequests()
      pending.replaceWith(loaded)
    }
  })
})

describe('the wordmark on the app', () => {
  beforeAll(async () => {
    document.body.className = bodyClassOf(INDEX)
    await mountAt(WIDTH, 800)
    logo().src = LOGO
  })

  logoCases('the app')

  it.each([320, 390, 480])(
    "shows the app's logo at a phone's width, %i px, left of the word and centred on it",
    async (width) => {
      const { page } = await import('vitest/browser')
      const height = window.innerHeight
      try {
        await dress('instrument', 'light')
        const shown = await logoAt(width)
        expect(matchMedia(PHONE).matches, `precondition: ${width} px is a phone's width`).toBe(true)
        expect(shown).toEqual({ display: 'block', width: 22, height: 22 })
        const [img, text] = [logo().getBoundingClientRect(), word()]
        expect(text.width, 'precondition: the word is drawn').toBeGreaterThan(0)
        expect(img.right, 'the logo ends before the word starts').toBeLessThanOrEqual(text.left)
        expect(Math.abs(middle(img) - middle(text)), 'the logo centred on the word, in px').toBeLessThanOrEqual(1)
      } finally {
        await page.viewport(WIDTH, height)
      }
    },
  )
})
