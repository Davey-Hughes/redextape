import { beforeAll, describe, expect, it } from 'vitest'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { drawn, mountAt, storedLayout } from './harness'
import { clickToggle } from './user-event-fixture'

/**
 * **A REMEMBERED ARRANGEMENT WITH ASM AND LLVM COMES BACK AS IT WAS STORED, AND ONLY A FRESH GRID PUTS LLVM FIRST**: a
 * combination with nothing remembered is laid out in `layout.ts`'s grid order, and a remembered one is a stored tree.
 *
 * **ITS OWN FILE, BESIDE `workspace-stored-views-order.test.ts`**: `main()` reads storage once a page, and that file's
 * record is held to its own two keys. The record is written out for that file's reason, and the cases are a sequence
 * on one page, each starting by asserting what the one before left.
 */

type Stored = { arrangements?: Record<string, unknown> }

const leaf = (id: string, pane: string): unknown => ({ kind: 'leaf', id, pane })
const split = (dir: string, sizes: number[], children: unknown[]): unknown => ({ kind: 'split', dir, sizes, children })

/** The asm view alone on screen, and the asm and llvm views remembered with asm on the left. */
const STORED = JSON.stringify({
  version: 2,
  tree: leaf('asm-0', 'asm'),
  switches: { steps: 'view', views: 'tiles', readout: 'strip' },
  speed: 8,
  focused: 'asm-0',
  panels: {},
  inspector: true,
  display: {},
  tmDisplay: {},
  arrangements: {
    'asm+llvm': split('row', [0.4, 0.6], [leaf('asm-0', 'asm'), leaf('llvm-0', 'llvm')]),
  },
})

describe('a workspace stored with asm left of llvm remembered', () => {
  beforeAll(async () => {
    localStorage.setItem(LAYOUT_STORAGE_KEY, STORED)
    await mountAt(1280, 896)
  })

  it('opens on the asm view alone, and remembers asm+llvm', () => {
    expect(drawn()).toBe('asm-0')
    expect(Object.keys(storedLayout<Stored>().arrangements ?? {})).toEqual(['asm+llvm'])
  })

  it('brings the asm and llvm views back as they were left, asm first', async () => {
    expect(drawn(), 'precondition: the asm view alone').toBe('asm-0')
    await clickToggle('llvm')
    expect(drawn()).toBe('row[40](asm-0 llvm-0)')
  })

  it('lays clif, llvm and asm out fresh with llvm before asm, and keeps asm+llvm as it was left', async () => {
    expect(drawn(), 'precondition: the remembered asm and llvm views').toBe('row[40](asm-0 llvm-0)')
    await clickToggle('clif')
    expect(drawn()).toBe('row[50](clif-0 column[50](llvm-0 asm-0))')
    // THE TWO TREES LEFT, IN THE ORDER THEY WERE LEFT: the asm view alone, then asm and llvm as they were stored.
    const stored = storedLayout<Stored>().arrangements ?? {}
    expect(Object.keys(stored)).toEqual(['asm', 'asm+llvm'])
    expect(stored['asm+llvm']).toEqual(split('row', [0.4, 0.6], [leaf('asm-0', 'asm'), leaf('llvm-0', 'llvm')]))
  })
})
