import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { DEFAULT_RXM_KEY } from '../../src/flag-keys'
import { LLVM_COPY } from '../../src/llvm-view'
import type { RunReply } from '../../src/protocol'
import { hearSessionWorkers, requestsOf } from './clif-fixture'
import {
  compile,
  encodingGroups,
  frames,
  linkAt,
  linkStatus,
  mountAt,
  mounted,
  sourceLinked,
  toggle,
  until,
  watch,
} from './harness'
import { SOURCE_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * **WHAT A RECOMPILE TELLS AN LLVM VIEW** (LLVM IR view design §4, *With no rows* and *Across a recompile*): each
 * program compiled is listed as its own module, the last one held, dimmed, until it comes; a program the rxm leg cannot
 * run, for which no module comes, one that does not compile and one whose compile throws in the worker list none. A view
 * shown during the hold, off the page at the compile, lists the held module the same way.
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

/** The `llvm` replies held back from the page, while a case holds them: each one's reply, and what hands it on. */
let held: { readonly reply: RunReply; readonly hand: () => void }[] | null = null
const handed = new WeakSet<Event>()
const PageWorker = globalThis.Worker

/**
 * Hold `e` back from the page if it is an `llvm` reply and a case is holding them, as `recompile-swap-clif-asm.test.ts`
 * holds its replies. **THE `llvm` REPLY ALONE**: the run goes on, so the page settles with the old module held.
 */
const hold = (worker: Worker, e: MessageEvent): void => {
  if (held === null || handed.has(e) || (e.data as RunReply).kind !== 'llvm') return
  e.stopImmediatePropagation()
  held.push({
    reply: e.data as RunReply,
    hand: () => {
      const copy = new MessageEvent('message', { data: e.data })
      handed.add(copy)
      worker.dispatchEvent(copy)
    },
  })
}

let view: EditorView
let hearing: ReturnType<typeof hearSessionWorkers>
/** The llvm view's host, **FOUND BY ITS KIND**: shown again after it was hidden, the view is under a new leaf id. */
const llvm = () => document.querySelector<HTMLElement>('#views section.pane[data-kind="llvm"]') as HTMLElement
const lists = (): boolean => llvm().querySelector('.clif-row') !== null
/** Whether the listing holds a module across a recompile: busy until the new one comes. */
const busy = (): boolean => llvm().querySelector('.llvm-listing')?.getAttribute('aria-busy') === 'true'
/** The words said in the listing's header while a module is held, or `none`. */
const said = (): string => llvm().querySelector('.llvm-held-note')?.textContent ?? 'none'
/** The listing as drawn: its row count and the text of the rows on screen. */
const drawn = (): string =>
  [
    llvm().querySelector('[aria-rowcount]')?.getAttribute('aria-rowcount') ?? 'none',
    ...[...llvm().querySelectorAll('.clif-row')].map((r) => r.textContent ?? ''),
  ].join('\n')

/** Compile `src` and wait for the llvm view to list its module, **NOT ONE HELD ACROSS THE COMPILE**. */
async function listed(src: string): Promise<string> {
  await compile(view, src)
  await until(() => lists() && !busy(), 'the llvm view to list the module', MODULE_MS)
  return drawn()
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
      await compile(view, MAP_FOLD)
      await until(() => lists() && !busy() && drawn() !== fact, 'the llvm view to list map-fold’s module', MODULE_MS)
      await compile(view, FACT)
      await until(() => !busy() && drawn() === fact, 'the llvm view to list fact’s module again', MODULE_MS)
    },
    CASE_MS,
  )

  it(
    'holds the module listed until the next program’s comes: its rows where they were, dimmed, busy, unmarked, words in its header',
    async () => {
      const fact = await listed(FACT)
      const shown = watch(() => `${lists()} ${busy()} ${said()}`)
      held = []
      try {
        await compile(view, MAP_FOLD)
        await until(() => (held?.length ?? 0) > 0, 'precondition: map-fold’s module written and held back')
        expect(drawn(), 'fact’s rows, where they were').toBe(fact)
        expect(busy()).toBe(true)
        const rows = llvm().querySelector('.clif-rows') as HTMLElement
        expect(getComputedStyle(rows).opacity, 'dimmed').toBe('0.95')
        expect(llvm().querySelector('p.clif-notice'), 'no notice above its lines').toBeNull()
        expect(said()).toBe(LLVM_COPY.writing)
        const marks = '.is-next, .is-current, .is-linked, .is-focus, [aria-current]'
        expect(
          llvm().querySelector('.clif-rows')?.querySelector(marks),
          'map-fold’s run marks none of fact’s rows',
        ).toBeNull()
        // A PIN MADE DURING THE HOLD, on map-fold's `acc + x`: it marks none of fact's rows, and a press on one clears
        // it, as a press on a row with no pc does, rather than pinning that row's pc in map-fold's run.
        const fold = MAP_FOLD.indexOf('acc + x')
        expect(fold, 'precondition: map-fold has a fold addition').toBeGreaterThanOrEqual(0)
        linkAt(view, fold + 'acc '.length)
        expect(sourceLinked(), 'the fold addition is pinned in the source').toBe('acc + x')
        expect(llvm().querySelector('.clif-rows')?.querySelector(marks), 'the pin marks none of fact’s rows').toBeNull()
        // A ROW OF ONE OF FACT'S INSTRUCTIONS: a press that linked would pin its pc in map-fold's run, or say that pc
        // has no owner.
        const row = [...llvm().querySelectorAll<HTMLElement>('.clif-row')].find((r) =>
          /^i\d+:/.test(r.querySelector('.clif-cell')?.textContent ?? ''),
        )
        expect(row, 'precondition: an i<pc> row of fact’s drawn').toBeDefined()
        await userEvent.click(row as HTMLElement)
        await until(() => sourceLinked() === null, 'a press on a held row to clear the pin')
        expect(linkStatus(), 'and to say nothing').toBe('')
        expect(llvm().querySelector('.clif-rows')?.querySelector(marks)).toBeNull()
        for (const h of held ?? []) h.hand()
        held = null
        await until(() => lists() && !busy() && drawn() !== fact, 'the llvm view to list map-fold’s module', MODULE_MS)
        expect(getComputedStyle(llvm().querySelector('.clif-rows') as HTMLElement).opacity).toBe('1')
        // TWO FRAMES: `until` polls on a timer, so it can see the new module before any frame has drawn it, and the watch
        // samples in a frame's observer callback, which runs after that frame's `requestAnimationFrame` resolves.
        await frames()
        expect(shown(), 'rows on every frame, held between the two modules').toEqual([
          'true false none',
          `true true ${LLVM_COPY.writing}`,
          'true false none',
        ])
      } finally {
        for (const h of held ?? []) h.hand()
        held = null
      }
    },
    CASE_MS,
  )

  it(
    'lists the held module in a view shown during the hold, one off the page at the compile',
    async () => {
      await listed(FACT)
      const rowCount = () => llvm().querySelector('[aria-rowcount]')?.getAttribute('aria-rowcount') ?? 'none'
      const fact = rowCount()
      // OFF THE PAGE AT THE COMPILE, so the compile tells the view nothing: shown during the hold, it has only what the
      // page seeds a new view with to show.
      await userEvent.click(toggle('llvm'))
      await until(() => llvm() === null, 'precondition: the llvm view off the page')
      held = []
      try {
        await compile(view, MAP_FOLD)
        await userEvent.click(toggle('llvm'))
        const notice = () => llvm()?.querySelector('p.clif-notice')?.textContent ?? 'none'
        await until(
          () => llvm() !== null && (lists() || notice() !== 'none'),
          'the llvm view shown, drawing what it has',
        )
        expect({ rows: rowCount(), busy: busy(), notice: notice(), words: said() }, 'fact’s module, held').toEqual({
          rows: fact,
          busy: true,
          notice: 'none',
          words: LLVM_COPY.writing,
        })
      } finally {
        for (const h of held ?? []) h.hand()
        held = null
      }
      await until(() => lists() && !busy() && rowCount() !== fact, 'the llvm view to list map-fold’s module', MODULE_MS)
    },
    CASE_MS,
  )

  /**
   * **A VIEW TOGGLED OFF HAS THE PAGE TELL THE WORKER TO DROP ITS ASK**, which then answers nothing for it
   * (`llvm-worker.test.ts`), so the view back on the page has to ask again. The replies are held until it has, since
   * the worker can write the module before the press comes.
   */
  it(
    'lists the module of a view toggled off while it was asked for, once the view is back',
    async () => {
      const fact = await listed(FACT)
      held = []
      try {
        await compile(view, MAP_FOLD)
        const gen = requestsOf(hearing.heard, 'compile').at(-1)?.gen
        const asks = () => requestsOf(hearing.heard, 'llvm').filter((r) => r.gen === gen).length
        const drops = requestsOf(hearing.heard, 'drop-leg').length
        await until(() => asks() === 1, 'the module asked for')
        await userEvent.click(toggle('llvm'))
        await until(() => llvm() === null, 'the llvm view off the page')
        expect(requestsOf(hearing.heard, 'drop-leg').slice(drops), 'the worker told to drop the ask').toEqual([
          { kind: 'drop-leg', gen, key: `llvm:${DEFAULT_RXM_KEY}` },
        ])
        await userEvent.click(toggle('llvm'))
        await until(() => asks() === 2, 'the view, back on the page, to ask again')
        await until(() => (held?.length ?? 0) > 0, 'the module written and held back')
      } finally {
        for (const h of held ?? []) h.hand()
        held = null
      }
      await until(() => lists() && !busy() && drawn() !== fact, 'the llvm view to list map-fold’s module', MODULE_MS)
    },
    CASE_MS,
  )

  it(
    'lists no module once the program is one the rxm leg cannot run',
    async () => {
      await listed(FACT)
      await compile(view, LIST)
      await until(() => !lists(), 'the llvm view to drop the module')
    },
    CASE_MS,
  )

  it(
    'lists no module once the program does not compile',
    async () => {
      await listed(FACT)
      await compile(view, BROKEN)
      await until(() => !lists(), 'the llvm view to drop the module')
    },
    CASE_MS,
  )

  it(
    'lists no module once the worker throws on the compile',
    async () => {
      await listed(FACT)
      // AN ENCODING NO TM VIEW OFFERS, chosen as `app.test.ts` chooses one: the worker's `ensureTm` throws for it and
      // answers `worker-error`. The encoding is chosen in a TM view's `⋯` menu, so the case shows one.
      await userEvent.click(toggle('tm'))
      await until(() => encodingGroups().length > 0, 'precondition: a TM view’s encoding group')
      const choice = encodingGroups()[0]?.querySelector<HTMLButtonElement>('[role="radio"][aria-checked="false"]')
      expect(choice, 'precondition: a choice that is not the encoding in force').toBeInstanceOf(HTMLButtonElement)
      if (!choice) return
      const was = choice.dataset.value
      choice.dataset.value = 'not-a-real-encoding'
      try {
        choice.click()
        await until(
          () => (document.querySelector('#results')?.textContent ?? '').includes('recovered'),
          'precondition: the worker-error said in the results',
        )
        await until(() => !lists(), 'the llvm view to drop the module')
      } finally {
        if (was !== undefined) choice.dataset.value = was
      }
    },
    CASE_MS,
  )
})
