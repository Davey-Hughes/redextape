import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import IS_EVEN from '../../src/examples/is-even.rxt?raw'
import {
  chooseEncoding,
  diagram,
  diagramChoice,
  frames,
  SHELL,
  stateIdle,
  tmPane,
  tmState,
  tmStatus,
  tmWalk,
  until,
  walkInParts,
} from './harness'

/**
 * Fans of sloping edges on the state diagram's local level (`docs/superpowers/specs/2026-11-16-state-diagram-tidy-design.md`,
 * "Placing labels"): the level of `is_even(6)` under the binary encoding at step 11,827, the first step in
 * `bdt35.q1.s.sk0`, in the 844 px panel of the user's screenshot. Four edges come into `bdt35.n0`, three of them
 * rising to it, and two fall from `bdt35.q1.e0` while one rises across them. A reader takes a label to belong to the
 * line nearest it, so each label must be nearer its own edge's line than any other's, as the browser draws them.
 *
 * The run is walked there from step 0 by `▶`, in parts, each a hook of its own with a timeout that fits its share of
 * the clicks, so no one hook runs long under a loaded suite.
 */

const STATE = 'bdt35.q1.s.sk0'
const level = () => diagram().querySelector('.local-level') as HTMLElement
const nodes = () => [...diagram().querySelectorAll<HTMLElement>('.local-node')]

type Box = { readonly left: number; readonly top: number; readonly right: number; readonly bottom: number }
/** How far the point `(x, y)` is from the box `b`: 0 inside it. */
const toBox = (x: number, y: number, b: Box) =>
  Math.hypot(Math.max(b.left - x, 0, x - b.right), Math.max(b.top - y, 0, y - b.bottom))

beforeAll(async () => {
  await page.viewport(1280, 2400)
  document.body.innerHTML = SHELL
  const view = await (await import('../../src/main')).ready
  // THE TM VIEW ALONE IN ITS ROW, as the other local-level files have it.
  document.querySelector<HTMLButtonElement>('[data-leaf="rxm-0"] button.view-close')?.click()
  await until(() => document.querySelector('[data-leaf="rxm-0"]') === null, 'the rxm view to close')
  // UNDER BINARY, WHOSE STATE NAMES THESE ARE: chosen first, since a pick keeps the encoding in force (the 6a spec,
  // §4.5's note of 2026-11-30), and the page opens under `unary`, as `setup.ts` stores its program.
  await chooseEncoding('binary')
  await until(stateIdle, 'the compile under binary')
  // PICKED FROM THE MENU.
  await userEvent.click(document.querySelector('#examples') as HTMLElement)
  await userEvent.click(document.querySelector('#examples-menu [data-example="is-even"]') as HTMLElement)
  await until(() => view.state.doc.toString() === IS_EVEN && stateIdle() && tmStatus() !== '', 'is_even(6) to compile')
  tmPane().querySelector<HTMLButtonElement>('[data-panel="rules"] .panel-toggle')?.click()
})
/** 11,827 steps from step 0, the first in `STATE`: five parts of 2,000 clicks and the 1,827 left. */
for (const part of walkInParts(
  tmWalk(tmPane, / · bdt35\.q1\.s\.sk0$/, `in ${STATE}`, true),
  Array.from({ length: 5 }, () => 2000),
)) {
  beforeAll(part, 60_000)
}
beforeAll(async () => {
  expect(tmState()).toBe(STATE)
  expect(tmStatus()).toMatch(/ · step 11,827 of /)
  await userEvent.click(diagramChoice('local') as HTMLButtonElement)
  await until(() => nodes().length === 11, `the local level around ${STATE}`)
  // THE SCREENSHOT'S PANEL: the level is 844 px wide, scroll bar room included.
  const chrome = window.innerWidth - level().offsetWidth
  await page.viewport(844 + chrome, 2400)
  await until(() => level().offsetWidth === 844, 'the level to be 844 px wide')
  await frames()
})

describe('fans of sloping edges', () => {
  it('lays the level out at two rules each way, a box a state', () => {
    expect(nodes().map((n) => Number(n.dataset.column))).toEqual([-2, -2, -2, -2, -1, 0, 1, 1, 2, 2, 2])
    expect(nodes().find((n) => n.dataset.column === '0')?.title).toBe(STATE)
  })

  it("sets each edge's label nearer its own line than any other edge's line", () => {
    const edges = [...diagram().querySelectorAll<SVGPathElement>('.local-edges path.local-edge')].map((path) => {
      const length = path.getTotalLength()
      const points = Array.from({ length: Math.ceil(length * 2) + 1 }, (_, i) =>
        path.getPointAtLength(Math.min(length, i / 2)),
      )
      return { at: `${path.dataset.from}->${path.dataset.to}`, points }
    })
    const texts = [...diagram().querySelectorAll<SVGTextElement>('.local-edges text.local-label')]
    expect([edges.length, texts.length]).toEqual([12, 12])
    const misread: string[] = []
    for (const text of texts) {
      const at = `${text.dataset.from}->${text.dataset.to}`
      // THE SVG's OWN UNITS, AS THE PATHS' POINTS ARE: `getBBox` has no sides of its own, only a corner and a size.
      const { x, y, width, height } = text.getBBox()
      const box = { left: x, top: y, right: x + width, bottom: y + height }
      const gaps = edges.map((e) => ({ at: e.at, gap: Math.min(...e.points.map((p) => toBox(p.x, p.y, box))) }))
      const own = gaps.find((g) => g.at === at)?.gap ?? Number.POSITIVE_INFINITY
      expect(Number.isFinite(own), `${at}'s distance from its own line`).toBe(true)
      for (const g of gaps) {
        if (g.at !== at && g.gap <= own)
          misread.push(`${at} is ${g.gap.toFixed(1)} px from ${g.at}, ${own.toFixed(1)} from its own`)
      }
    }
    expect(misread).toEqual([])
  })
})
