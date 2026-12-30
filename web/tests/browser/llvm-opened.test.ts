import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { DEFAULT_LLVM_KEY } from '../../src/flag-keys'
import { LLVM_COPY } from '../../src/llvm-view'
import type { RunReply } from '../../src/protocol'
import { hearSessionWorkers, repliesOf, requestsOf, sleep } from './clif-fixture'
import { compile, frames, mountAt, mounted, segments, sourceBeside, stepTextOf, toggle, until } from './harness'
import {
  LLVM_MATCH,
  llvmDrawn,
  llvmNotice,
  llvmRequests,
  llvmSaid,
  llvmStepLine,
  llvmView,
  storeWorkspace,
} from './llvm-fixture'

/**
 * **THE LLVM RUN IS RECORDED ONLY WHILE AN LLVM VIEW IS SHOWN** (LLVM stepper design, *Steps, caps and sharing*), heard
 * between the page and its session worker as `clif-shown.test.ts` hears the CLIF leg: a page that opens on the source
 * beside an rxm view, which has none; the view opened later, hidden, and shown again. **THE CASES RUN IN ORDER ON ONE
 * PAGE**, since only the first can see that nothing was fetched.
 */

const example = (id: string): string => EXAMPLES.find((e) => e.id === id)?.text ?? ''
/** Its llvm run takes 388 steps and its value is 24. */
const FACT = example('fact')

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView

const marked = (): number => llvmView().querySelectorAll('.clif-row.is-next').length
const llvmResults = (): string[] => segments().filter((s) => s.startsWith('llvm'))

/** The llvm run asked for since `from`, alone. */
const askedSince = (from: number) =>
  requestsOf(ear.heard.slice(from), 'ensure-leg').filter(({ want }) => want.view === 'llvm')
/** The steps of the llvm frames heard since `from` under `epoch`, in the order they came. */
const stepsSince = (from: number, epoch: number | undefined): number[] =>
  repliesOf(ear.heard.slice(from), 'frames').flatMap((r) =>
    r.leg === 'llvm' && r.epoch === epoch ? r.frames.map((f) => f.step) : [],
  )
const UP_TO_388 = Array.from({ length: 389 }, (_, i) => i)

beforeAll(async () => {
  storeWorkspace(sourceBeside('rxm-0', 'rxm'))
  ear = hearSessionWorkers()
  await commands.watchRequests('start', LLVM_MATCH)
  await mountAt(1600, 896)
  view = await (await import('../../src/main')).ready
}, 30_000)

afterEach(() => ear.release())

afterAll(() => ear.restore())

describe('an llvm view opened later', () => {
  it('fetches, asks for and records nothing until then, over a recompile and a run to the end', async () => {
    expect(mounted(), 'precondition: no llvm view').toEqual(['source', 'rxm-0'])
    await compile(view, FACT)
    await until(() => stepTextOf('rxm-0') === 'step 0 of 69', 'fact’s rxm run')
    await userEvent.click(document.querySelector('[data-leaf="rxm-0"] .controls button.to-newest') as HTMLElement)
    await until(() => stepTextOf('rxm-0') === 'step 69 of 69', 'the rxm run at its end')
    await sleep(1000)
    expect(llvmSaid(ear.heard)).toEqual([])
    expect(await llvmRequests()).toEqual([])
    expect(llvmResults()).toEqual([])
  })

  it('says that it loads, then that it writes, then lists the program and records it from step 0, compiling nothing', async () => {
    const mark = ear.heard.length
    // THE WORKER'S REPLIES ARE HELD, so that each of the view's words is certainly drawn, not raced.
    ear.hold()
    await userEvent.click(toggle('llvm'))
    await until(() => llvmNotice() === LLVM_COPY.loading, 'the view to say it is loading')
    const isIn = (r: RunReply): boolean => r.kind === 'llvm-load' && r.state === 'ready'
    await until(() => ear.kept().some(isIn), 'the package to load')
    await ear.release(isIn)
    await until(() => llvmNotice() === LLVM_COPY.writing, 'the view to say the module is being written')
    expect(llvmDrawn(), 'no rows yet').toBe('none')
    expect(llvmResults(), 'nor an entry').toEqual([])
    await ear.release()
    await until(() => llvmStepLine() === 'step 0 of 388', 'fact’s llvm run')
    expect(llvmNotice(), 'a notice beside the rows').toBeNull()
    expect(marked(), 'the line about to run').toBe(1)
    await until(() => llvmResults().length > 0, 'the run’s entry')
    expect(llvmResults()).toEqual([expect.stringMatching(/^llvm 24 · 388 /)])

    const asked = askedSince(mark)
    expect(asked, 'one run asked for').toHaveLength(1)
    expect(stepsSince(mark, asked[0]?.epoch ?? 0), 'recorded from step 0 with no gap').toEqual(UP_TO_388)
    expect(requestsOf(ear.heard.slice(mark), 'compile')).toEqual([])
    expect(stepTextOf('rxm-0'), 'the rxm view where it was').toBe('step 69 of 69')
  }, 30_000)

  it('drops its run and its entry when hidden, and shown again keeps its rows until the run it asks for comes', async () => {
    const fact = llvmDrawn()
    const [before] = repliesOf(ear.heard, 'llvm-listing').slice(-1)
    let mark = ear.heard.length
    await userEvent.click(toggle('llvm'))
    await until(() => llvmView() === null, 'the llvm view off the page')
    await until(() => llvmResults().length === 0, 'its entry gone')
    expect(requestsOf(ear.heard.slice(mark), 'drop-leg').map(({ key }) => key)).toEqual([DEFAULT_LLVM_KEY])

    mark = ear.heard.length
    ear.hold()
    await userEvent.click(toggle('llvm'))
    await until(() => llvmView() !== null, 'the llvm view back')
    await frames()
    expect(llvmDrawn(), 'fact’s rows').toBe(fact)
    expect([llvmStepLine(), marked()], 'no run to mark them with').toEqual(['step 0 …', 0])
    await ear.release()
    await until(() => llvmStepLine() === 'step 0 of 388', 'the run anew')
    expect([llvmDrawn(), marked()]).toEqual([fact, 1])
    const [again] = askedSince(mark)
    expect(again?.epoch ?? 0, 'its epoch, above the one before').toBeGreaterThan(before?.epoch ?? 0)
    expect(stepsSince(mark, again?.epoch)).toEqual(UP_TO_388)
  }, 30_000)

  it('has no run of a program compiled while it is hidden, and lists that program once shown', async () => {
    const fact = llvmDrawn()
    await userEvent.click(toggle('llvm'))
    await until(() => llvmView() === null && llvmResults().length === 0, 'the llvm view off the page')
    // THE RUN DROPPED IS HEARD OF NO MORE once the worker has answered a compile posted after the drop.
    await compile(view, `${FACT} `)
    const mark = ear.heard.length
    await compile(view, example('map-fold'))
    await sleep(1000)
    expect(llvmSaid(ear.heard.slice(mark))).toEqual([])
    await userEvent.click(toggle('llvm'))
    await until(() => /^step 0 of [\d,]+$/.test(llvmStepLine()), 'map-fold’s llvm run')
    expect(llvmDrawn()).not.toBe(fact)
    await until(() => llvmResults().length > 0, 'its entry')
    expect(llvmResults()).toEqual([expect.stringMatching(/^llvm 9 · /)])
  }, 30_000)
})
