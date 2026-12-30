import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { hearSessionWorkers } from './clif-fixture'
import { compile, host, mountAt, mounted, stepTextOf, until } from './harness'
import { SOURCE_RXM_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * The llvm view in the app on fact beside an rxm view (LLVM stepper design, *What the view shows*): **IT STEPS A RUN OF
 * ITS OWN**, one line of the module a step where it steps through setups, so neither view's step moves the other. It
 * marks the one line about to run, and the rows of the construct its own run is working on, whatever the rxm run is at.
 */

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''

/** Each view's step line at `step` of fact. */
const RXM = (step: number): string => `step ${step} of 69`
const LLVM = (step: number): string => `step ${step} of 388`

const forward = (leaf: string) =>
  host(leaf)?.querySelector('.controls button[aria-label="one step forward"]') as HTMLButtonElement
/** Press `leaf`'s `▶` until its step line reads `line`, `times` presses on. */
async function step(leaf: string, times: number, line: string): Promise<void> {
  for (let i = 0; i < times; i += 1) await userEvent.click(forward(leaf))
  await until(() => stepTextOf(leaf) === line, `${leaf} at ${line}`)
}
const rows = (selector: string): HTMLElement[] => [
  ...(host('llvm-0') as HTMLElement).querySelectorAll<HTMLElement>(selector),
]
const indexOf = (row: HTMLElement | undefined): number => Number(row?.getAttribute('aria-rowindex'))
const textOf = (row: HTMLElement): string => row.querySelector('.clif-cell')?.textContent?.trim() ?? ''
/** The labels among the llvm rows of the running focus, and the pcs of the rxm view's. */
const llvmFocus = (): string[] =>
  rows('.clif-row.is-focus')
    .map(textOf)
    .flatMap((text) => /^i\d+(?=:)/.exec(text) ?? [])
const rxmFocus = (): string[] =>
  [...(host('rxm-0') as HTMLElement).querySelectorAll('.rxm-row.is-focus .rxm-pc')].map((pc) => pc.textContent ?? '')

let ear: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  storeWorkspace(SOURCE_RXM_AND_LLVM, { llvmDisplay: { 'llvm-0': { stepSetup: true } } })
  ear = hearSessionWorkers()
  await mountAt(1600, 896)
  await compile(await (await import('../../src/main')).ready, FACT)
  // THE STARTUP PROGRAM'S RUN STAYS ON VIEW PAST THE COMPILE, until the first frames of fact's.
  await until(() => stepTextOf('llvm-0') === LLVM(0) && stepTextOf('rxm-0') === RXM(0), 'both of fact’s runs')
}, 30_000)

afterAll(() => ear.restore())

describe('the llvm view in the app', () => {
  it('steps one line of its module at a time, and neither its step nor the rxm view’s moves the other', async () => {
    expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'rxm-0', 'llvm-0'])
    const [first] = rows('.clif-row.is-next')
    expect(first === undefined ? '' : textOf(first)).toMatch(/^%\S+ = alloca i64/)
    await step('llvm-0', 5, LLVM(5))
    expect(stepTextOf('rxm-0'), 'the rxm view where it was').toBe(RXM(0))
    const next = rows('.clif-row.is-next')
    expect(next.map(textOf), 'the one line about to run').toEqual([expect.stringMatching(/^store i64 0, ptr %/)])
    expect(indexOf(next[0]), 'five lines on').toBe(indexOf(first) + 5)
    expect(
      rows('.is-next .row-name').map((name) => name.textContent),
      'its opcode marked',
    ).toEqual(['store'])
    await step('rxm-0', 1, RXM(1))
    expect(stepTextOf('llvm-0'), 'the llvm view where it was').toBe(LLVM(5))
  })

  it('marks the rows of the construct its own run is working on', async () => {
    expect(stepTextOf('llvm-0'), 'precondition: in the setup, which belongs to no construct').toBe(LLVM(5))
    expect(llvmFocus()).toEqual([])
    const ofRxm = rxmFocus()
    expect(ofRxm, 'precondition: the rxm run is in a construct').not.toEqual([])
    await step('llvm-0', 5, LLVM(10))
    await until(() => rows('.clif-row.is-next.is-focus').length === 1, 'the line about to run among the focus’s rows')
    const ofLlvm = llvmFocus()
    expect(ofLlvm, 'the block it is in').toContain('i18')
    expect(rxmFocus(), 'the rxm view’s focus where it was').toEqual(ofRxm)
    // INTO fact'S BODY, another construct than the call the llvm run is at.
    await step('rxm-0', 4, RXM(5))
    await until(() => rxmFocus().join() !== ofRxm.join(), 'the rxm view’s focus to move')
    expect(llvmFocus(), 'the llvm view’s focus where it was').toEqual(ofLlvm)
  })
})
