import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { treeKey } from '../../src/arrangements'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { serializeWorkspace } from '../../src/workspace'
import { hearSessionWorkers, requestsOf } from './clif-fixture'
import { fourViews, fourViewWorkspace, leafOf, mounted, SHELL, stateIdle, until } from './harness'
import { readHidden } from './hidden-views-fixture'

/**
 * **A RELOAD REMEMBERS AN ARRANGEMENT AND RETAINS NONE OF ITS VIEWS**: the views a switch parked are built objects, and
 * a new page builds only the tree it shows. So the four-view tree stored as remembered is listed under remembered
 * arrangements, and its λ, rxm and TM views under parked views not at all. Seeded before `main.ts` is imported, because
 * `main()` reads storage once (`workspace-restore.test.ts`).
 */

let worker: ReturnType<typeof hearSessionWorkers>

beforeAll(async () => {
  worker = hearSessionWorkers()
  localStorage.setItem(
    LAYOUT_STORAGE_KEY,
    serializeWorkspace({
      ...fourViewWorkspace(),
      tree: leafOf('source', 'source'),
      focused: 'source',
      arrangements: { [treeKey(fourViews())]: fourViews() },
    }),
  )
  document.body.innerHTML = SHELL
  await (await import('../../src/main')).ready
  await until(stateIdle, 'the first compile')
})

afterAll(() => worker.restore())

describe('hidden ▾ after a reload', () => {
  it('lists the remembered arrangement, and none of its views as parked', async () => {
    expect(mounted(), 'precondition: the source view alone').toEqual(['source'])
    expect(await readHidden()).toEqual({
      parked: ['none: the toggles keep no view off the screen'],
      remembered: ['source, λ, TM and rxm'],
    })
  })

  it('asks for no lazy view packages while opening, reading and closing the list', async () => {
    expect(requestsOf(worker.heard, 'compile').length, 'precondition: heard a compile request').toBeGreaterThan(0)
    // The session worker loads the packages. Read its requests here, away from the toggles that preload on focus.
    const since = worker.heard.length
    await readHidden()
    const requests = worker.heard.slice(since)
    expect(
      [
        ...requestsOf(requests, 'clif-load'),
        ...requestsOf(requests, 'asm-load'),
        ...requestsOf(requests, 'llvm-load'),
        ...requestsOf(requests, 'clif').filter((request) => request.listing !== null),
        ...requestsOf(requests, 'asm').filter((request) => request.config !== null),
        ...requestsOf(requests, 'llvm'),
        ...requestsOf(requests, 'compile').filter((request) => request.clif !== null || request.asm !== null),
      ],
      'requests that can load a view package',
    ).toEqual([])
  })
})
