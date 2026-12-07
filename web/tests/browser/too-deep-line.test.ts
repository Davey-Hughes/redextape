import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { CASE_MS, LIST_DECLINED } from './asm-fixture'
import { compile, frames, host, SHELL, segments, stateIdle, until } from './harness'
import { viewKey } from './user-event-fixture'

/**
 * **A PROGRAM TOO DEEP TO LOWER, IN THE VIEWS THAT SAY SO.** The λ, TM, rxm, clif and asm views each show the
 * lowering's own sentence as their step line, with no words of the page's before it, and the results line shows it
 * after the leg's name alone, so the sentence names its own subject. All five keep their step line to one line, cut
 * where it runs past its room, so that no sentence makes a header, or the TM view's status line under its bar, taller
 * (the TM width design, decision 34); its title holds the whole. Explorer with clif and asm open is the workspace
 * measured, so all five are on the page. ONE MOUNT FOR THE FILE, for the reason `app.test.ts` gives.
 */

const RXM = "the program nests deeper than the rxm lowering's 580 levels"
const LAMBDA = "the program nests deeper than the λ lowering's 700 levels"

/** Each view whose step line is a lowering's sentence cut to one line, with the sentence. */
const LINES = [
  ['lambda-0', LAMBDA],
  ['tm-0', RXM],
  ['rxm-0', RXM],
  ['clif-0', RXM],
  ['asm-0', RXM],
] as const

const stepOf = (leaf: string) => (host(leaf) as HTMLElement).querySelector<HTMLElement>('.step') as HTMLElement
/** The box that cuts `leaf`'s step line: the TM view's shown part on its status line, or the step text in a strip. */
const cutOf = (leaf: string) => stepOf(leaf).closest<HTMLElement>('.tm-shown') ?? stepOf(leaf)
const noticeOf = (leaf: string, cls: string) => host(leaf)?.querySelector(`p.${cls}`)?.textContent ?? ''

/** How many lines `el`'s text is set on: the distinct tops of the boxes its glyphs are drawn in. */
const linesOf = (el: HTMLElement): number => {
  const range = document.createRange()
  range.selectNodeContents(el)
  return new Set([...range.getClientRects()].map((box) => Math.round(box.top))).size
}

beforeAll(async () => {
  await page.viewport(1280, 1400)
  document.body.innerHTML = SHELL
  const view: EditorView = await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
  await viewKey('5')
  await viewKey('6')
  await until(() => host('clif-0') !== null && host('asm-0') !== null, 'the clif and asm views to open')
  await compile(view, LIST_DECLINED)
  await until(
    () =>
      noticeOf('clif-0', 'clif-notice').startsWith('No clif for this program: ') &&
      noticeOf('asm-0', 'asm-notice').startsWith('No machine code for this program: '),
    'the clif and asm views to say the program was declined',
  )
  await frames()
}, CASE_MS)

describe('a program too deep to lower', () => {
  it('names the program and the lowering’s limit wherever the sentence is shown', () => {
    for (const [leaf, line] of LINES) expect.soft(stepOf(leaf).textContent, `${leaf}’s step line`).toBe(line)
    expect.soft(noticeOf('clif-0', 'clif-notice')).toBe(`No clif for this program: ${RXM}`)
    expect.soft(noticeOf('asm-0', 'asm-notice')).toBe(`No machine code for this program: ${RXM}`)
    expect.soft(segments()).toContain(`λ declined — ${LAMBDA}`)
    expect.soft(segments()).toContain(`TM declined — ${RXM}`)
    expect.soft(segments()).toContain(`rxm declined — ${RXM}`)
  })

  /**
   * **THE STEP LINE IS ONE LINE AT A DESKTOP'S WIDTH AND A PHONE'S**, cut inside its view, with the whole sentence in
   * its title for a reader to hover: a line set on one row that runs past the view is not cut. A precondition first,
   * since a view that is not drawn has no lines to count.
   */
  it.each([
    [1280, 1400],
    [390, 844],
  ])('at %i px, sets each view’s step line on one line, its title the whole sentence', async (width, height) => {
    try {
      await page.viewport(width, height)
      await frames()
      expect(innerWidth, 'precondition: the page’s width').toBe(width)
      for (const [leaf, line] of LINES) {
        const lines = linesOf(stepOf(leaf))
        expect(lines, `precondition: ${leaf}’s step line is drawn`).toBeGreaterThan(0)
        expect.soft(lines, `${leaf}’s step line, in lines`).toBe(1)
        expect.soft(stepOf(leaf).title, `${leaf}’s step line’s title`).toBe(line)
        expect
          .soft(cutOf(leaf).getBoundingClientRect().right, `${leaf}’s step line ends inside its view`)
          .toBeLessThanOrEqual((host(leaf) as HTMLElement).getBoundingClientRect().right + 0.5)
      }
    } finally {
      await page.viewport(1280, 1400)
    }
  })

  /** A segment of the results line is one line, cut with an ellipsis where its text runs past its room. */
  it('at 1280 px, shows each declined leg’s sentence whole in the results line', () => {
    expect(innerWidth, 'precondition: the page’s width').toBe(1280)
    const declined = [...document.querySelectorAll<HTMLElement>('#results .segment')].filter((s) =>
      /^(λ|TM|rxm) declined — /.test(s.textContent ?? ''),
    )
    expect(declined, 'precondition: the λ, TM and rxm segments').toHaveLength(3)
    for (const s of declined) expect.soft(s.scrollWidth, s.textContent ?? '').toBeLessThanOrEqual(s.clientWidth)
  })
})
