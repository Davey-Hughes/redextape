import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { compile, encodingGroups, host, mountAt, mounted, toggle, until } from './harness'
import { SOURCE_AND_LLVM, storeWorkspace } from './llvm-fixture'

/**
 * **WHAT A RECOMPILE TELLS AN LLVM VIEW** (LLVM IR view design §4, *With no rows*): each program compiled is listed as
 * its own module; a program the rxm leg cannot run, for which no module comes, one that does not compile and one whose
 * compile throws in the worker list none. **EACH CASE STARTS WITH A MODULE LISTED**, so a view the recompile told
 * nothing would go on listing it.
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

let view: EditorView
const llvm = () => host('llvm-0') as HTMLElement
const lists = (): boolean => llvm().querySelector('.clif-row') !== null
/** The listing as drawn: its row count and the text of the rows on screen. */
const drawn = (): string =>
  [
    llvm().querySelector('[aria-rowcount]')?.getAttribute('aria-rowcount') ?? 'none',
    ...[...llvm().querySelectorAll('.clif-row')].map((r) => r.textContent ?? ''),
  ].join('\n')

/** Compile `src` and wait for the llvm view to list a module. */
async function listed(src: string): Promise<string> {
  await compile(view, src)
  await until(lists, 'the llvm view to list the module', MODULE_MS)
  return drawn()
}

beforeAll(async () => {
  storeWorkspace(SOURCE_AND_LLVM)
  await mountAt(1280, 896)
  view = await (await import('../../src/main')).ready
}, 30_000)

describe('an llvm view across a recompile', () => {
  it(
    'lists the module of each program compiled in turn',
    async () => {
      expect(mounted(), 'precondition: the stored workspace').toEqual(['source', 'llvm-0'])
      const fact = await listed(FACT)
      await compile(view, MAP_FOLD)
      await until(() => lists() && drawn() !== fact, 'the llvm view to list map-fold’s module', MODULE_MS)
      await compile(view, FACT)
      await until(() => drawn() === fact, 'the llvm view to list fact’s module again', MODULE_MS)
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
      // AN ENCODING NO TM VIEW OFFERS, chosen as `app.test.ts` chooses one: the worker's `compile` throws for it and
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
