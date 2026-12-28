import { beforeEach, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { FIRST_LOAD } from '../../src/examples'
import { type LayoutNode, splitLeaf } from '../../src/layout'
import { PRESETS } from '../../src/workspace'
import {
  centreOf,
  chooseListing,
  chooseStyle,
  chooseTarget,
  controlIn,
  frames,
  paneByLeaf,
  retype,
  stateIdle,
  stepTextOf,
  until,
  watch,
} from './harness'
import {
  AT_REST,
  asmSegments,
  hearMount,
  noticeOf,
  onArm64,
  open,
  playOf,
  rowCountOf,
  steps,
  TWO_ASM,
  toEndOf,
} from './own-flags-fixture'

/**
 * **AN ASM VIEW THAT GOES TO ARM64 MOVES NOTHING BUT ITSELF**: not the x86-64 view beside it, nor what stands under its
 * own header. **A FILE OF ITS OWN**, since a tab runs out of Wasm memory with the pages of these cases and of
 * `own-flags-asm.test.ts`'s together.
 */

beforeEach(async () => {
  await page.viewport(1600, 1200)
})

/** `goes` is given the arm64 target, and `stays` keeps x86-64: the first of the two on the page, and the second. */
const orders = [
  ['asm-0', 'pane-7'],
  ['pane-7', 'asm-0'],
] as const
/** The step `leaf`'s view shows, of how many. */
const stepOf = (leaf: string): number[] => (stepTextOf(leaf).match(/\d+/g) ?? []).map(Number)

describe.each(orders)('an arm64 view (%s) beside an x86-64 one (%s)', (goes, stays) => {
  it('leaves its result and its steps, at the choice, over an edit and on the way back', async () => {
    const view = await open({}, { tree: TWO_ASM, focused: stays })
    await until(() => steps(goes, stays).every((s) => AT_REST.test(s)), 'precondition: the run')
    await until(() => asmSegments().length === 1, 'precondition: its result')
    for (let i = 0; i < 3; i++) controlIn(paneByLeaf(stays), '▶')?.click()
    const [at, result] = [stepTextOf(stays), asmSegments()]
    expect(at, 'precondition').toMatch(/^step 3 of /)
    const seen = watch(() => JSON.stringify([stepTextOf(stays), rowCountOf(stays), noticeOf(stays), asmSegments()]))
    await chooseTarget('arm64', { leaf: goes, wait: false })
    await until(() => onArm64(goes), 'the arm64 listing')
    await frames()
    expect(seen()).toHaveLength(1)
    controlIn(paneByLeaf(stays), '▶')?.click()
    expect(stepTextOf(stays)).toBe(at.replace('step 3', 'step 4'))

    retype(view, FIRST_LOAD.text.replace('5', '4'))
    await until(() => stateIdle() && asmSegments().join() !== result.join(), 'the edit’s result')
    await until(() => AT_REST.test(stepTextOf(stays)), 'the edit’s run')
    expect([asmSegments().length, onArm64(goes), noticeOf(stays)]).toEqual([1, true, null])
    controlIn(paneByLeaf(stays), '▶')?.click()
    const now = stepTextOf(stays)
    expect(now).toMatch(/^step 1 of /)
    await chooseTarget('x86-64', { leaf: goes, wait: false })
    await until(() => stepTextOf(goes) === now, 'the run both show')
    expect([stepTextOf(stays), asmSegments().length]).toEqual([now, 1])
  })

  it('leaves it playing', async () => {
    await open({}, { tree: TWO_ASM, focused: stays })
    await until(() => steps(goes, stays).every((s) => AT_REST.test(s)), 'precondition: the run')
    await userEvent.click(playOf(stays))
    expect(playOf(stays), 'precondition').toHaveAccessibleName('pause')
    const seen = watch(() => playOf(stays).title)
    await chooseTarget('arm64', { leaf: goes, wait: false })
    await until(() => onArm64(goes), 'the arm64 listing')
    const [from = 0] = stepOf(stays)
    await until(() => (stepOf(stays)[0] ?? 0) > from + 1, 'the play to go on')
    expect(seen()).toEqual(['pause'])
  })

  /** Both leave one run: `stays` for another at x86-64, whose replies are held as it is pressed. */
  it.each([
    ['⏵', playOf],
    ['⏭', toEndOf],
  ] as const)('leaves a %s pressed there as it waits for a run of its own', async (button, of) => {
    const own = hearMount()
    await open({}, { tree: TWO_ASM, focused: stays })
    await until(() => steps(goes, stays).every((s) => AT_REST.test(s)), 'precondition: the run')
    const [, built] = stepOf(stays)
    own.hold()
    await chooseListing('optimized', { leaf: stays, wait: false })
    await userEvent.click(of(stays))
    await chooseTarget('arm64', { leaf: goes, wait: false })
    await until(() => own.kept().some((r) => r.kind === 'asm-listing' && !r.executable), 'the arm64 listing sent')
    expect([onArm64(goes), stepOf(stays)[1]], 'precondition: both wait').toEqual([false, built])
    await own.release()
    await until(() => onArm64(goes) && stepOf(stays)[1] !== built, 'the two new runs')
    if (button === '⏵') {
      await until(() => (stepOf(stays)[0] ?? 0) > 1, 'the new run to play')
      expect(playOf(stays)).toHaveAccessibleName('pause')
    } else {
      await until(() => stepOf(stays)[0] === stepOf(stays)[1], 'the end of the new run')
    }
  })
})

/**
 * **WHERE THE STEPS STAND ON THE TITLE'S ROW**, which they do at both widths here. In a narrower view they have rows of
 * their own, which go with them.
 */
describe('the header of an asm view', () => {
  const tree: LayoutNode = {
    kind: 'split',
    dir: 'row',
    sizes: [0.4, 0.6],
    children: [
      { kind: 'leaf', id: 'source', pane: 'source' },
      splitLeaf({ kind: 'leaf', id: 'asm-0', pane: 'asm' }, 'asm-0', 'column', 'clif-0', 'clif'),
    ],
  }
  const part = (leaf: string, selector: string) => paneByLeaf(leaf).querySelector(selector) as HTMLElement
  /** The top and the bottom of the header and of what stays in it, of the panels under it, and of the view below. */
  const placed = (): string =>
    JSON.stringify(
      [
        ...['.view-header', '.view-title', '.flags-box', '.view-more', '.view-close', '.asm-pane'].map((s) =>
          part('asm-0', s),
        ),
        ...['.view-header', '.clif-pane'].map((s) => part('clif-0', s)),
      ].map((el) => {
        const { top, bottom } = el.getBoundingClientRect()
        return [top, bottom].map((y) => y.toFixed(2))
      }),
    )

  it.each([
    ['paper', 1280],
    ['paper', 1920],
    ['instrument', 1280],
    ['instrument', 1920],
  ] as const)('is as tall with its steps as without, in %s at %i px, as its target is picked', async (style, width) => {
    await page.viewport(width, 1000)
    await open({}, { tree, focused: 'asm-0' })
    await chooseStyle(style)
    await until(() => ['asm-0', 'clif-0'].every((leaf) => AT_REST.test(stepTextOf(leaf))), 'the two runs')
    await frames()
    const off = centreOf(part('asm-0', '.view-steps .play')) - centreOf(part('asm-0', '.view-title'))
    expect(Math.abs(off), 'precondition: the steps on the title’s row').toBeLessThan(1)
    const seen = watch(placed)
    await chooseTarget('arm64', { wait: false })
    await until(() => onArm64('asm-0'), 'the arm64 listing')
    await frames()
    expect(part('asm-0', '.view-steps'), 'precondition: no steps').toBeNull()
    await chooseTarget('x86-64', { wait: false })
    await until(() => AT_REST.test(stepTextOf('asm-0')), 'the run again')
    await frames()
    expect(seen()).toHaveLength(1)
  })

  it('is no taller at arm64 where the steps are on the step bar', async () => {
    await open({}, { tree, focused: 'asm-0', switches: { ...PRESETS.explorer, steps: 'bar' } })
    await until(() => asmSegments().length === 1, 'the run')
    expect(part('asm-0', '.view-steps'), 'precondition: no steps in the view').toBeNull()
    const seen = watch(placed)
    await chooseTarget('arm64', { wait: false })
    await until(() => onArm64('asm-0'), 'the arm64 listing')
    await frames()
    expect(seen()).toHaveLength(1)
  })
})
