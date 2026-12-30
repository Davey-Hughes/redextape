import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import type { RunReply } from '../../src/protocol'
import { hearSessionWorkers, requestsOf } from './clif-fixture'
import {
  compile,
  frames,
  mountAt,
  mounted,
  resultsText,
  retype,
  segments,
  stateIdle,
  stepOfLine,
  toggle,
  until,
  watch,
} from './harness'
import {
  llvmDrawn as drawn,
  llvmView as llvm,
  llvmNotice,
  SOURCE_AND_LLVM,
  llvmStepLine as stepLine,
  storeWorkspace,
} from './llvm-fixture'

/**
 * **WHAT A RECOMPILE TELLS AN LLVM VIEW**: each program compiled is listed as its own module, the last one kept with
 * its run's marks until the new run's first frames come, then both changed at once; a program the rxm run declines, one
 * that does not compile and one whose compile throws in the worker list none. A view shown or hidden while the compile
 * runs keeps what it had until the compile's answer, then lists the new program's module.
 * **EACH CASE STARTS WITH A MODULE LISTED**, so a view the recompile told nothing would go on listing it.
 */

const example = (id: string): string => EXAMPLES.find((e) => e.id === id)?.text ?? ''
const FACT = example('fact')
const MAP_FOLD = example('map-fold')
/** `llvm-worker.test.ts`'s list, which the rxm leg declines, so no module comes for it. */
const LIST = `[${Array.from({ length: 2048 }, (_, i) => i).join(', ')}]`
/** Not a program: its compile answers `no-session`. */
const BROKEN = 'fn main( {'

/** Each case's own bound, past every wait in it. */
const CASE_MS = 60_000
/** A wait for a module, which may load `pkg-llvm` and waits for the run's `result`. */
const MODULE_MS = 20_000

/** The llvm leg's frames held back from the page, while a case holds them: what hands each on. */
let held: (() => void)[] | null = null
const handed = new WeakSet<Event>()
const PageWorker = globalThis.Worker

/**
 * Hold `e` back from the page if it is a chunk of the llvm run's and a case is holding them, as
 * `recompile-swap-clif-asm.test.ts` holds its replies. The module's own reply is let by: it waits for the frames.
 */
const hold = (worker: Worker, e: MessageEvent): void => {
  const reply = e.data as RunReply
  if (held === null || handed.has(e) || reply.kind !== 'frames' || reply.leg !== 'llvm') return
  e.stopImmediatePropagation()
  held.push(() => {
    const copy = new MessageEvent('message', { data: e.data })
    handed.add(copy)
    worker.dispatchEvent(copy)
  })
}
/** Hand on every reply held, in order, and hold no more. */
const release = (): void => {
  const all = held ?? []
  held = null
  for (const hand of all) hand()
}

let view: EditorView
let hearing: ReturnType<typeof hearSessionWorkers>
const lists = (): boolean => llvm().querySelector('.clif-row') !== null
/** The text of the row about to run, or `none`. */
const nextRow = (): string => llvm().querySelector('.clif-row.is-next')?.textContent ?? 'none'
/** The rows on screen that the running focus underlines. */
const underlined = (): number => llvm().querySelectorAll('.clif-row.is-focus').length
/** Whether the view shows a run of the program compiled last: the one before stays past the compile's own `result`. */
const runsAnew = (): boolean => /^step 0 of [\d,]+$/.test(stepLine())

/** Compile `src` and wait for the llvm view to list its module, at step 0 of its run. */
async function listed(src: string): Promise<string> {
  await compile(view, src)
  await until(() => runsAnew() && lists() && nextRow() !== 'none', 'the llvm view to list the module', MODULE_MS)
  return drawn()
}

/** Type `src` over the program and wait for its compile to be posted: the kinds of the runs it asks for. */
async function posted(src: string): Promise<readonly string[]> {
  const from = hearing.heard.length
  retype(view, src)
  await until(() => requestsOf(hearing.heard.slice(from), 'compile').length > 0, 'the compile to be posted')
  return requestsOf(hearing.heard.slice(from), 'compile').flatMap(({ legs }) => legs.map((want) => want.view))
}

beforeAll(async () => {
  // BEFORE THE PAGE BUILDS ITS SESSION WORKER, which `hold` hears; it hands every reply on while no case holds them.
  globalThis.Worker = new Proxy(PageWorker, {
    construct(target, args: ConstructorParameters<typeof Worker>, newTarget) {
      const worker: Worker = Reflect.construct(target, args, newTarget)
      if (String(args[0]).includes('session-worker')) {
        worker.addEventListener('message', (e) => hold(worker, e as MessageEvent))
      }
      return worker
    },
  })
  hearing = hearSessionWorkers()
  storeWorkspace(SOURCE_AND_LLVM)
  await mountAt(1280, 896)
  view = await (await import('../../src/main')).ready
}, 30_000)

afterAll(() => {
  hearing.restore()
  globalThis.Worker = PageWorker
})

describe('an llvm view across a recompile', () => {
  it(
    'lists the module of each program compiled in turn',
    async () => {
      expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'llvm-0'])
      const fact = await listed(FACT)
      const fold = await listed(MAP_FOLD)
      expect(fold, 'map-fold’s module').not.toBe(fact)
      expect(await listed(FACT), 'fact’s module again').toBe(fact)
    },
    CASE_MS,
  )

  it(
    'keeps the module and its run’s mark until the next run’s first frames, then changes both at once',
    async () => {
      await listed(FACT)
      expect(underlined(), 'precondition: no construct of the source is running in the setup').toBe(0)
      // PAST THE SETUP, where the run is in a construct and the view underlines its blocks.
      for (let presses = 0; underlined() === 0; presses += 1) {
        expect(presses, 'precondition: the setup is over').toBeLessThan(100)
        ;(llvm().querySelector('.controls button[aria-label="one step forward"]') as HTMLElement).click()
        await frames()
      }
      const fact = drawn()
      const at = stepOfLine(stepLine())
      expect(at, 'precondition: past step 0, where the next run starts').toBeGreaterThan(0)
      const [rowCount, next] = [fact.split('\n')[0], nextRow()]
      const shown = watch(() => `${drawn().split('\n')[0]} ${stepOfLine(stepLine())} ${nextRow() !== 'none'}`)
      held = []
      try {
        await compile(view, MAP_FOLD)
        await until(() => (held?.length ?? 0) > 0, 'precondition: map-fold’s first frames recorded and held back')
        await frames()
        expect(drawn(), 'fact’s rows, where they were').toBe(fact)
        expect(nextRow(), 'and the line its run stands on').toBe(next)
        // THE UNDERLINE NAMES A PART OF THE SOURCE, which is another program's by now, so it goes at once.
        expect(underlined(), 'and nothing underlined').toBe(0)
        expect(llvm().querySelector('p.clif-notice'), 'no notice above its lines').toBeNull()
        release()
        await until(() => lists() && drawn() !== fact, 'the llvm view to list map-fold’s module', MODULE_MS)
        // TWO FRAMES: `until` polls on a timer, so it can see the new module before any frame has drawn it, and the watch
        // samples in a frame's observer callback, which runs after that frame's `requestAnimationFrame` resolves.
        await frames()
        expect(shown(), 'one change, each module with its own run’s step and mark').toEqual([
          `${rowCount} ${at} true`,
          `${drawn().split('\n')[0]} 0 true`,
        ])
      } finally {
        release()
      }
    },
    CASE_MS,
  )

  /**
   * **OFF THE PAGE AS THE COMPILE STARTS**, the view has no run, so that compile builds none and the view asks for one
   * of its own. Until the answer the view keeps the module it listed, no line of it marked.
   */
  it(
    'keeps the module in a view shown while a compile runs, off the page at its start, then lists the new one',
    async () => {
      const fact = await listed(FACT)
      await userEvent.click(toggle('llvm'))
      await until(() => llvm() === null, 'precondition: the llvm view off the page')
      hearing.hold()
      try {
        expect(await posted(MAP_FOLD), 'precondition: no llvm run asked for').not.toContain('llvm')
        await userEvent.click(toggle('llvm'))
        await until(() => llvm() !== null, 'the llvm view back')
        await frames()
        expect([stepLine(), nextRow()], 'its run recorded anew').toEqual(['step 0 — recompiling', 'none'])
        expect(drawn(), 'fact’s rows, where they were').toBe(fact)
      } finally {
        await hearing.release()
      }
      await until(() => runsAnew() && drawn() !== fact, 'the llvm view to list map-fold’s module', MODULE_MS)
      expect(nextRow(), 'marked with its own run').not.toBe('none')
    },
    CASE_MS,
  )

  /** The run and its entry go once the compile is answered: an entry taken away at the press would move the views. */
  it(
    'keeps the run, and its entry in the readout, in a view hidden and shown again while the compile runs',
    async () => {
      const fact = await listed(FACT)
      await until(() => stateIdle() && resultsText().includes('llvm'), 'precondition: the llvm run’s result')
      const next = nextRow()
      hearing.hold()
      try {
        expect(await posted(MAP_FOLD), 'precondition: an llvm run asked for').toContain('llvm')
        const seen = watch(resultsText)
        await userEvent.click(toggle('llvm'))
        await until(() => llvm() === null, 'the llvm view off the page')
        await frames()
        await userEvent.click(toggle('llvm'))
        await until(() => llvm() !== null, 'the llvm view back')
        await frames()
        expect(seen(), 'what the frames showed, a run of the same once').toHaveLength(1)
        expect([stepLine(), nextRow()]).toEqual(['step 0 of 388 — recompiling', next])
        expect(drawn(), 'fact’s rows, where they were').toBe(fact)
      } finally {
        await hearing.release()
      }
      await until(() => runsAnew() && drawn() !== fact, 'the llvm view to list map-fold’s module', MODULE_MS)
      await until(() => segments().some((s) => /^llvm 9 /.test(s)), 'the new run’s entry, map-fold’s value')
    },
    CASE_MS,
  )

  /**
   * **THE MODULE THE COMPILE'S OWN RUN BRINGS IS NOT THE VIEW'S ANY MORE**: hiding the view drops that run, and the view
   * back asks for one of its own. It keeps the last program's rows, unmarked, until that one's first frames.
   */
  it(
    'lists the module of its own run in a view hidden and shown again once the compile is answered, not the one on its way',
    async () => {
      const fact = await listed(FACT)
      const ofLlvm = (r: RunReply): boolean => r.kind === 'frames' && r.leg === 'llvm'
      hearing.hold()
      try {
        expect(await posted(MAP_FOLD), 'precondition: an llvm run asked for').toContain('llvm')
        await until(() => hearing.kept().some(ofLlvm), 'map-fold’s module and its first frames, held back')
        await hearing.release((r) => r.kind === 'compiled')
        await frames()
        const coming = hearing.kept().map((r) => r.kind)
        expect(coming, 'precondition: the module still to come').toContain('llvm-listing')
        expect(drawn(), 'precondition: fact’s rows until it does').toBe(fact)
        await userEvent.click(toggle('llvm'))
        await until(() => llvm() === null, 'the llvm view off the page')
        await userEvent.click(toggle('llvm'))
        await until(() => llvm() !== null, 'the llvm view back')
        await hearing.release(ofLlvm)
        await frames()
        expect([stepLine(), nextRow()], 'its run recorded anew').toEqual(['step 0 — recompiling', 'none'])
        expect(drawn(), 'fact’s rows, and not those of the run the page let go').toBe(fact)
      } finally {
        await hearing.release()
      }
      await until(() => runsAnew() && drawn() !== fact, 'the llvm view to list map-fold’s module', MODULE_MS)
      expect(nextRow(), 'marked with its own run').not.toBe('none')
      await until(() => segments().some((s) => /^llvm 9 /.test(s)), 'the new run’s entry, map-fold’s value')
    },
    CASE_MS,
  )

  it(
    'lists no module once the program is one the rxm leg cannot run',
    async () => {
      await listed(FACT)
      await compile(view, LIST)
      await until(() => !lists(), 'the llvm view to drop the module')
      await until(() => llvmNotice()?.startsWith('No llvm for this program') === true, 'the llvm view to say why')
      expect(llvmNotice()).toBe("No llvm for this program: the program nests deeper than the rxm lowering's 580 levels")
    },
    CASE_MS,
  )

  it(
    'lists no module once the program does not compile',
    async () => {
      await listed(FACT)
      await compile(view, BROKEN)
      await until(() => !lists(), 'the llvm view to drop the module')
      expect([stepLine(), llvmNotice()], 'its step bar says why, and nothing is loading').toEqual([
        'not compiled',
        null,
      ])
    },
    CASE_MS,
  )

  it(
    'lists no module once the worker throws on the compile',
    async () => {
      await listed(FACT)
      hearing.failNextCompile()
      await compile(view, MAP_FOLD)
      await until(
        () => (document.querySelector('#results')?.textContent ?? '').includes('recovered'),
        'precondition: the worker-error said in the results',
      )
      await until(() => !lists(), 'the llvm view to drop the module')
    },
    CASE_MS,
  )
})
