import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { LANGUAGE_IDS } from '../../src/lsp-protocol'
import { exampleList, languageChoice, mount } from './examples-fixture'
import { examplesButton, frames, rect } from './harness'

/**
 * THE EXAMPLES MENU UNDER CLASSIC SCROLL BARS, which take their width out of the box they scroll: `SCROLLBAR_FILES` in
 * vite.config.ts runs this file in a Chromium that draws them. `examples-menu.test.ts` holds the menu's width under
 * bars that take none.
 */

const menu = () => document.querySelector<HTMLElement>('#examples-menu') as HTMLElement

beforeAll(async () => {
  await page.viewport(1280, 800)
  await mount()
}, 30_000)

describe('examples ▾ under classic scroll bars', () => {
  it.each([1280, 360])(
    'keeps every choice of language where it is, whichever lists scroll, %i px wide',
    async (width) => {
      let mixed = 0
      for (let height = 300; height <= 900; height += 50) {
        await page.viewport(width, height)
        await userEvent.click(examplesButton())
        const placed: string[] = []
        const scrolls = new Set<boolean>()
        for (const language of LANGUAGE_IDS) {
          languageChoice(language).click()
          await frames()
          scrolls.add(menu().scrollHeight > menu().clientHeight)
          const sides = LANGUAGE_IDS.map((l) => `${rect(languageChoice(l)).left} to ${rect(languageChoice(l)).right}`)
          placed.push(`${rect(menu()).left} to ${rect(menu()).right}: ${sides.join(', ')}`)
          expect(menu().scrollWidth, `${language} at ${height} px, sideways`).toBeLessThanOrEqual(menu().clientWidth)
          const about = document.createRange()
          about.selectNodeContents(exampleList(language).querySelector('.example-about') as HTMLElement)
          if (width === 1280) expect(about.getClientRects(), `${language}’s line, on one row`).toHaveLength(1)
        }
        menu().hidePopover()
        if (scrolls.size === 2) mixed += 1
        expect(placed, `at ${height} px`).toEqual(LANGUAGE_IDS.map(() => placed[0]))
      }
      expect(mixed, 'precondition: a height at which one list scrolls and another does not').toBeGreaterThan(0)
    },
  )
})
