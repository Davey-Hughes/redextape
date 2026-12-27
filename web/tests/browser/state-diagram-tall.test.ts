import { afterEach, expect, it } from 'vitest'
import { ROW_HEIGHT } from '../../src/state-table'
import type { TmProgram } from '../../src/types'
import { MAX_SCROLL_HEIGHT } from '../../src/virtual-list'
import { state, tmFrame } from '../node/tm-machines'
import { controlState, frames } from './harness'
import { mountTmFixture } from './tm-fixture'

/**
 * The state diagram's program level over more instructions than a browser lays out rows for: its spacer is capped, so a
 * row is drawn off its own height (`VirtualGrid`), and what the diagram draws beside the rows has to follow them.
 */

const INSTRUCTIONS = 340_000
/** The one instruction with an edge into a runtime routine. */
const CALLER = 300_000

afterEach(() => {
  document.body.innerHTML = ''
})

it('draws a runtime connector from its row in a list past the cap', async () => {
  const program: TmProgram = {
    states: [
      ...Array.from({ length: INSTRUCTIONS }, (_, i) => state(`pc${i}`, i, ...(i === CALLER ? [INSTRUCTIONS] : []))),
      state('ret', null),
    ],
    alphabet: [],
    tapes: 1,
    width: 4,
    start: 0,
    listing: new Array<string>(INSTRUCTIONS).fill('halt'),
    labels: [],
    symbolic: null,
  }
  expect(INSTRUCTIONS * ROW_HEIGHT, 'precondition: the rows are past the cap').toBeGreaterThan(MAX_SCROLL_HEIGHT)
  const { host, pane } = mountTmFixture(program, ['r0'], { width: 900, height: 900 })
  pane.render(tmFrame(CALLER, 1, '_'), controlState(true, 'step 1'))
  await frames()
  const box = host.querySelector('.program-scroll') as HTMLElement
  const row = [...host.querySelectorAll('.program-row')].find(
    (r) => r.querySelector('.program-name')?.textContent === `pc${CALLER}`,
  )
  expect(row, 'the row following keeps in view is drawn').toBeDefined()
  const middle = (row as Element).getBoundingClientRect().top + ROW_HEIGHT / 2 - box.getBoundingClientRect().top
  const from = [...host.querySelectorAll('.program-link')].map((p) =>
    Number(/^M0 (-?[\d.]+) /.exec(p.getAttribute('d') ?? '')?.[1]),
  )
  expect(from).toHaveLength(1)
  expect(from[0]).toBeCloseTo(middle, 0)
})
