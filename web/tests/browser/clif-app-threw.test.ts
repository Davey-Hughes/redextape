import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { commands, page, userEvent } from 'vitest/browser'
import { legOfKey } from '../../src/flag-keys'
import type { LayoutNode } from '../../src/layout'
import { encodeLink } from '../../src/share-link'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import {
  CLIF_MATCH,
  clifFilled,
  clifLoads,
  clifNotice,
  clifSteps,
  clifToEnd,
  hearSessionWorkers,
  LOOP_SHORT,
  repliesOf,
  requestsOf,
  THROWN,
  throwing,
  viewRequestsOf,
} from './clif-fixture'
import { compile, controlName, frame, host, noticeText, PREFIX, resultsText, SHELL, stepTextOf, until } from './harness'

/**
 * A CLIF stepper that throws once its run is in the readout: the CLIF view says why, and the readout says nothing more
 * of the CLIF leg, though no `result` follows the throw. **A FILE ALONE**, for `clif-app-failed.test.ts`'s reason: the
 * session worker keeps the package it loads, so the stub must answer this page's first load.
 */

/** The source beside a CLIF view. */
const TREE: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.5, 0.5],
  children: [
    { kind: 'leaf', id: 'source', pane: 'source' },
    { kind: 'leaf', id: 'clif-0', pane: 'clif' },
  ],
}

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView
/**
 * The steps the stepper takes before it throws: past `LOOP_SHORT`'s CLIF first fill and short of its run's end, so the
 * fill and its `result` come whole, and a run on past the fill meets the throw.
 */
const THROW_AT = 9_000

beforeAll(async () => {
  ear = hearSessionWorkers()
  await page.viewport(1280, 1600)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await compile(view, LOOP_SHORT)
}, 30_000)

afterAll(async () => {
  ear.restore()
  await commands.stubRequest(CLIF_MATCH, null)
})

it('takes the CLIF leg out of the readout when its stepper throws as ⏭ runs it on', async () => {
  expect(clifLoads(ear.heard), 'precondition: no clif load was asked for or started before the stub was set').toEqual(
    [],
  )
  await commands.stubRequest(CLIF_MATCH, throwing('step', THROW_AT, 'as-built'))
  const mark = ear.heard.length
  await userEvent.keyboard(PREFIX)
  await userEvent.keyboard('5')
  await until(() => host('clif-0') !== null, 'the view keys and 5 to show a CLIF view')
  await until(
    () => viewRequestsOf(ear.heard.slice(mark), 'clif').some((r) => r.kind === 'ensure-leg'),
    'the clif request 5 posts',
  )
  const epoch = viewRequestsOf(ear.heard.slice(mark), 'clif').find((r) => r.kind === 'ensure-leg')?.epoch ?? -1
  await until(() => clifFilled(ear.heard.slice(mark), epoch), "the CLIF leg's first fill")
  expect(
    Math.max(...clifSteps(ear.heard.slice(mark), epoch)),
    'precondition: the first fill ends short of the throw',
  ).toBeLessThan(THROW_AT)
  await until(() => resultsText().includes('clif'), "the CLIF pass's result in the readout")

  const pressed = ear.heard.length
  await userEvent.click(clifToEnd())
  // `⏭` RUNS ON ONLY A RECORDING NOT ENDED, which the first fill's is.
  await until(() => requestsOf(ear.heard.slice(pressed), 'run').length > 0, 'the run ⏭ posts at the first fill’s stop')
  await until(
    () => clifNotice() === `No clif for this program: ${THROWN}`,
    'the CLIF view to say what the stepper threw',
  )
  // THE CASE'S PRECONDITION: the throw was the run's, which posts no `result` of its own. The throw's `clif-listing`
  // and anything the run posts after it go out in one task, so `caughtUp` is answered after them.
  const refused = ear.heard.findIndex(
    (h) => 'reply' in h && h.reply.kind === 'clif-listing' && h.reply.listing === null,
  )
  expect(refused, "precondition: the throw's clif-listing was heard").toBeGreaterThanOrEqual(0)
  await ear.caughtUp()
  expect(repliesOf(ear.heard.slice(refused), 'result'), 'precondition: no result follows the throw').toEqual([])
  expect(resultsText(), 'the readout once the stepper is dropped').not.toContain('clif')
}, 30_000)

/**
 * **A LINK'S CLIF POSITION GOES WHEN THE STEPPER THROWS ON THE RUN TO IT** (hidden-recording spec §5.6): the link's
 * first fill and its `result` come, the run to the position past the throw meets it, and nothing runs the leg there
 * again. **READ FROM THE REQUESTS, NOT THE VIEW**: the throw marks the leg unavailable, so its view shows the reason
 * and no run whether the position is kept or not. **AFTER THE CASE ABOVE**, whose stub the worker keeps: the link's new
 * stepper, as built, throws at the same step.
 */
it("runs a link's CLIF position no more once the stepper throws on the run to it", async () => {
  const past = THROW_AT + 1000
  const mark = ear.heard.length
  const workspace = serializeWorkspace({ ...defaultWorkspace('wide'), tree: TREE, focused: 'source' })
  location.hash = await encodeLink({
    program: LOOP_SHORT,
    language: 'redextape',
    encoding: 'binary',
    workspace,
    positions: { clif: past },
  })
  await until(() => location.hash === '' && noticeText() === 'opened a shared link', 'the open')
  const isRefusal = (h: (typeof ear.heard)[number]) =>
    'reply' in h && h.reply.kind === 'clif-listing' && h.reply.listing === null
  await until(() => ear.heard.slice(mark).some(isRefusal), "the throw's clif-listing")
  const refused = mark + ear.heard.slice(mark).findIndex(isRefusal)
  expect(
    requestsOf(ear.heard.slice(mark, refused), 'run').map((r) => [legOfKey(r.key), r.to]),
    "precondition: the link's run to its CLIF position, before the throw",
  ).toEqual([['clif', past]])
  // THE RUN A KEPT POSITION WOULD ASK FOR IS POSTED IN THE TASK TAKING THE THROW'S REPLY, before `caughtUp`'s answer.
  await ear.caughtUp()
  expect(requestsOf(ear.heard.slice(refused), 'run'), 'the runs posted from the throw on').toEqual([])
}, 30_000)

/**
 * **A THROW ENDS ⏵ AS IT ENDS ⏭** (hidden-recording spec, the ⏵ row): a CLIF view playing when its stepper throws plays
 * no more, so its head stands, reported once as not playing, and a listing chosen after the throw comes in at step 0
 * with ⏵ off. Left playing, the leg would step on under the notice through the frames the throw kept, and step the new
 * listing's frames on with no press, the listing switch keeping play within one generation. **AT 5,000/s**, so that the
 * play reaches the first fill's frontier and its head reports record the leg on to the throw. **THE FILE'S STUB THROWS
 * AS-BUILT STEPPERS ALONE**, so the optimized listing's is the real one and its first fill runs to the program's end,
 * which gives the step line its total.
 */
it('stops ⏵ on a CLIF view when its stepper throws, so the listing chosen next waits at step 0', async () => {
  const clif = () => host('clif-0') as HTMLElement
  const mark = ear.heard.length
  await compile(view, LOOP_SHORT)
  await until(() => clifFilled(ear.heard.slice(mark), 0), "the CLIF leg's first fill")
  await userEvent.selectOptions(clif().querySelector('.controls select.speed') as HTMLSelectElement, '5000')
  await userEvent.click(clif().querySelector('.controls button.play') as HTMLButtonElement)
  await until(() => clifNotice() === `No clif for this program: ${THROWN}`, 'the play to meet the throw')
  const thrown =
    mark +
    ear.heard.slice(mark).findIndex((h) => 'reply' in h && h.reply.kind === 'clif-listing' && h.reply.listing === null)
  expect(thrown, "precondition: the throw's clif-listing was heard").toBeGreaterThanOrEqual(mark)
  // FRAMES FOR THE PLAYER TO TAKE: a leg still playing steps, and its head is posted, on each.
  for (let i = 0; i < 3; i++) await frame()
  expect(
    requestsOf(ear.heard.slice(thrown), 'head')
      .filter((h) => legOfKey(h.key) === 'clif')
      .map((h) => h.playing),
    "the CLIF leg's head reports from the throw on",
  ).toEqual([false])

  const picked = ear.heard.length
  await userEvent.click(
    clif().querySelector('.view-actions [role="radiogroup"] button[data-value="optimized"]') as HTMLButtonElement,
  )
  await until(
    () => viewRequestsOf(ear.heard.slice(picked), 'clif').some((r) => r.kind === 'ensure-leg'),
    'the clif request the pick posts',
  )
  const epoch = viewRequestsOf(ear.heard.slice(picked), 'clif').find((r) => r.kind === 'ensure-leg')?.epoch ?? -1
  await until(() => clifFilled(ear.heard.slice(picked), epoch), "the optimized listing's first fill")
  // FRAMES FOR THE PLAYER TO TAKE: at 5,000/s each is worth many steps to a leg still playing.
  for (let i = 0; i < 10; i++) await frame()
  expect(stepTextOf('clif-0'), "the new listing's step line").toMatch(/^step 0 of /)
  expect(controlName(clif().querySelector('.controls button.play')), '⏵, off').toBe('play')
}, 30_000)
