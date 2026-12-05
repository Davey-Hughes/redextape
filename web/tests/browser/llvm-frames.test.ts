import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import type { LayoutNode } from '../../src/layout'
import { hearSessionWorkers } from './clif-fixture'
import { compile, host, mountAt, mounted, stepOfLine, stepTextOf, until } from './harness'
import { storeWorkspace } from './llvm-fixture'

/**
 * The llvm view in the app on fact (LLVM IR view design §4, *Following the run* and *The step bar*): it draws the rxm
 * leg's frames, so its step bar reads the rxm view's step, a step from either moves both, and every row of the
 * instruction about to run is current, the `i<pc>` row reading *runs next*. **IT MARKS THE RXM RUN'S FOCUS**, the rows
 * of the construct the run is working on, as the rxm view marks its instructions.
 */

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''

/** The source, the rxm view and the llvm view side by side. */
const THREE: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.34, 0.33, 0.33],
  children: [
    { kind: 'leaf', id: 'source', pane: 'source' },
    { kind: 'leaf', id: 'rxm-0', pane: 'rxm' },
    { kind: 'leaf', id: 'llvm-0', pane: 'llvm' },
  ],
}

const llvm = (): HTMLElement => host('llvm-0') as HTMLElement
const forward = (leaf: string) =>
  host(leaf)?.querySelector('.controls button[aria-label="one step forward"]') as HTMLButtonElement
const nextRow = () => llvm().querySelector<HTMLElement>('.clif-row.is-next')
const textOf = (row: HTMLElement | null) => row?.querySelector('.clif-cell')?.textContent ?? ''

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(THREE)
  ear = hearSessionWorkers()
  await mountAt(1600, 896)
  await compile(await (await import('../../src/main')).ready, FACT)
}, 30_000)

afterAll(() => ear.restore())

describe('the llvm view in the app', () => {
  it('lists the module and steps with the rxm view, from either view’s step bar', async () => {
    expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'rxm-0', 'llvm-0'])
    await until(() => nextRow() !== null, 'the llvm listing at step 0')
    expect(stepTextOf('llvm-0')).toBe(stepTextOf('rxm-0'))
    const at = stepOfLine(stepTextOf('llvm-0'))
    for (let i = 0; i < 5; i += 1) await userEvent.click(forward('llvm-0'))
    await until(() => stepOfLine(stepTextOf('llvm-0')) === at + 5, 'five steps on the llvm view')
    expect(stepTextOf('rxm-0'), 'the rxm view at the llvm view’s step').toBe(stepTextOf('llvm-0'))
    await userEvent.click(forward('rxm-0'))
    await until(() => stepOfLine(stepTextOf('rxm-0')) === at + 6, 'one step on the rxm view')
    expect(stepTextOf('llvm-0'), 'the llvm view at the rxm view’s step').toBe(stepTextOf('rxm-0'))
    const runsNext = host('rxm-0')?.querySelector('.rxm-row.is-next .rxm-pc')?.textContent ?? ''
    expect(textOf(nextRow()), 'the i<pc> row of the rxm view’s instruction').toMatch(
      new RegExp(`^i${runsNext.replace(/^pc/, '')}:`),
    )
    expect(nextRow()?.classList.contains('is-current'), 'the i<pc> row current too').toBe(true)
  })

  it('marks the rows of the construct the rxm run is working on', async () => {
    const rxmNext = () => host('rxm-0')?.querySelector('.rxm-row.is-next')
    await until(
      () => rxmNext()?.classList.contains('is-focus') === true,
      'precondition: the rxm view’s focus on the instruction about to run',
    )
    await until(() => nextRow()?.classList.contains('is-focus') === true, 'the llvm view’s focus on the i<pc> row')
  })
})
