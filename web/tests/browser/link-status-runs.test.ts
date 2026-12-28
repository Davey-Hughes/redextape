import { beforeEach, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { FIRST_LOAD } from '../../src/examples'
import { splitLeaf } from '../../src/layout'
import {
  compile,
  fourViews,
  frames,
  lineOf,
  linkAt,
  linkStatus,
  mounted,
  paneByLeaf,
  pressToggle,
  sourceBeside,
  sourceLinked,
  stateIdle,
  stepTextOf,
  until,
} from './harness'
import { hearMount, open } from './own-flags-fixture'

/**
 * **THE LINK LINE SAYS THAT A CONSTRUCT EMITS NOTHING WHERE THAT IS KNOWN, AND ONLY THERE**: by what the link index
 * holds of the run in question, whichever kind of view it came with, and not before the run has answered.
 */

/** A definition, whose own span no instruction and no state belongs to. */
const BARE = FIRST_LOAD.text.indexOf('fn sum_to')
/** What the line says of it, once each run has answered. */
const NOTHING = 'this construct emits no instructions or machine states'
/** The program's last call, which has both, at its bracket: the name alone has neither. */
const CALL = FIRST_LOAD.text.lastIndexOf('(5)')

beforeEach(async () => {
  await page.viewport(1600, 1200)
})

it.each(['clif', 'asm'] as const)(
  'a %s view at -O2 is enough to say it, with no rxm view on the page',
  async (kind) => {
    const leaf = `${kind}-0`
    const view = await open({ [leaf]: [kind, '-O2'] }, { tree: sourceBeside(leaf, kind), focused: leaf })
    linkAt(view, CALL)
    const linked = () => paneByLeaf(leaf).querySelectorAll('.is-linked').length
    await until(() => stateIdle() && linked() > 0, 'precondition: rows of the call, so its instructions are known')
    expect(linkStatus()).toBe('')
    linkAt(view, BARE)
    expect(sourceLinked(), 'precondition: the definition is pinned').toMatch(/^fn /)
    await until(() => linkStatus() !== '', 'the line to say something')
    expect(linkStatus()).toBe(NOTHING)
  },
)

/** A nested function used as a value where a later `let` rebinds what it reads: rxm and the TM decline it. */
const DECLINED = 'fn ap(f, v) { f(v) } fn p(n) { fn g(x) { x + n } let n = 100; ap(g, 1) } p(5)'

/** What is refused emits nothing, and that is known as soon as the refusal is. */
it('a run refused is said to emit nothing, with its view on the page and off it', async () => {
  const view = await open({})
  await compile(view, DECLINED)
  expect(stepTextOf('rxm-0'), 'precondition: refused').toMatch(/^the rxm backend does not support /)
  linkAt(view, DECLINED.indexOf('(5)'))
  expect(sourceLinked(), 'precondition: the call is pinned').not.toBeNull()
  const said = expect.stringContaining(NOTHING)
  expect(linkStatus()).toEqual(said)
  for (const kind of ['rxm', 'tm']) {
    await pressToggle(kind)
    await until(() => !mounted().includes(`${kind}-0`), `the ${kind} view hidden`)
    await frames()
    expect(linkStatus(), `with no ${kind} view`).toEqual(said)
  }
})

/**
 * The compile told of the runs of the views then on the page. **AT `-O1`**: at `-O2` the call is inlined, and taken.
 */
it.each(['clif', 'asm'] as const)('a %s view shown since at -O1 says so too, once it is refused', async (kind) => {
  const leaf = `${kind}-0`
  const tree = sourceBeside('lambda-0', 'lambda')
  const view = await open(
    { [leaf]: [kind, '-O1'] },
    { tree, arrangements: { [`source+lambda+${kind}`]: splitLeaf(tree, 'lambda-0', 'row', leaf, kind) } },
  )
  await compile(view, DECLINED)
  await pressToggle(kind)
  await until(() => mounted().includes(leaf), `the ${kind} view`)
  expect(lineOf(leaf), 'precondition: at -O1').toBe('-O1')
  const said = () => paneByLeaf(leaf).querySelector(`.${kind}-notice`)?.textContent ?? ''
  await until(() => said().includes('does not support'), 'precondition: refused')
  linkAt(view, DECLINED.indexOf('(5)'))
  expect(sourceLinked(), 'precondition: the call is pinned').not.toBeNull()
  expect(linkStatus()).toEqual(expect.stringContaining(NOTHING))
})

describe('two views put back on the page', () => {
  it.each([
    ['rxm', 'rxm-0', '-O2'],
    ['tm', 'tm-0', '--encoding binary'],
  ] as const)(
    'leave a pinned construct’s %s unspoken of until the run of the one used last answers',
    async (kind, first, line) => {
      const ear = hearMount()
      const view = await open(
        { 'pane-7': [kind, line] },
        { tree: splitLeaf(fourViews(), first, 'row', 'pane-7', kind) },
      )
      linkAt(view, CALL)
      await until(
        () => paneByLeaf('pane-7').querySelector('.is-linked') !== null,
        'precondition: the second view’s rows',
      )
      await userEvent.click(paneByLeaf('pane-7').querySelector('.flags-box input') as HTMLElement)
      await pressToggle(kind)
      await until(() => !mounted().includes('pane-7'), 'the two hidden')
      ear.hold()
      try {
        await pressToggle(kind)
        await until(() => mounted().includes('pane-7'), 'the two back')
        await until(() => ear.kept().some((r) => r.kind === 'leg-ready'), 'the worker to answer the second’s run')
        await frames()
        expect(sourceLinked(), 'precondition: the pin outlives the switch').toMatch(/^sum_to\(/)
        expect(linkStatus()).toBe('')
      } finally {
        await ear.release()
      }
      await until(() => stepTextOf('pane-7').startsWith('step 0 of '), 'the second view’s run')
      expect(linkStatus()).toBe('')
      linkAt(view, BARE)
      expect(linkStatus(), 'and it speaks of the run once it has').toBe(NOTHING)
    },
  )
})
