import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import init, { compile as compileInPage } from '../../../pkg/redextape_wasm.js'
import { EXAMPLES } from '../../src/examples'
import { DEFAULT_RXM_KEY, defaultTmKey } from '../../src/flag-keys'
import type { LayoutNode } from '../../src/layout'
import { LinkIndex, type LinkIndexWire } from '../../src/link'
import { hearSessionWorkers } from './clif-fixture'
import { compile, host, linkAt, linkStatus, mountAt, scrollHeldAt, sourceLinked, until } from './harness'
import { storeWorkspace } from './llvm-fixture'

type RawLinkIndex = Omit<LinkIndexWire, 'tmOwners' | 'rxmOwners'> & {
  tmOwner: Int32Array
  rxmOwner: Int32Array
}

function toWire(raw: RawLinkIndex): LinkIndexWire {
  return {
    ...raw,
    tmOwners: { [defaultTmKey('unary', null)]: raw.tmOwner },
    rxmOwners: { [DEFAULT_RXM_KEY]: raw.rxmOwner },
  }
}

/**
 * Linking through the llvm view on fact (LLVM IR view design §4, *Links*): a press on a row of an `i<pc>` block pins
 * that pc, which the rxm view marks alone; a pin on an rxm row marks the llvm rows of its pc, and a construct pinned in
 * the source the rows of all its instructions; a row with no pc links nothing. Pc 13 is the call in `fact(n - 1)`,
 * whose construct owns pcs 12, 13 and 14, as `clif-link.test.ts` reads them.
 */

const FACT = EXAMPLES.find((e) => e.id === 'fact')?.text ?? ''
/** `style.css`'s row height, which the listings' virtual grid lays its rows out by. */
const ROW = 24
/** Each long case's own bound, past every wait in it. */
const CASE_MS = 60_000

/** The source, the rxm view and the llvm view side by side. */
const THREE: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.34, 0.33, 0.33],
  children: [
    { kind: 'leaf', id: 'source', pane: 'source' },
    { kind: 'leaf', id: 'rxm-0', pane: 'rxm' },
    { kind: 'leaf', id: 'llvm-0', pane: 'llvm' },
  ],
}

type Kind = 'rxm' | 'llvm'
/** A listing row as it was drawn: its text, the rxm view's pc column, and its link mark. */
type Row = { readonly text: string; readonly pc: string; readonly linked: boolean }

const CLASSES: Record<Kind, { readonly box: string; readonly row: string; readonly cell: string }> = {
  rxm: { box: 'rxm-listing', row: 'rxm-row', cell: 'rxm-cell' },
  llvm: { box: 'llvm-listing', row: 'clif-row', cell: 'clif-cell' },
}
const viewOf = (kind: Kind) => host(`${kind}-0`) as HTMLElement
const boxOf = (kind: Kind) => viewOf(kind).querySelector<HTMLElement>(`.${CLASSES[kind].box}`) as HTMLElement
const rowAt = (kind: Kind, row: number) =>
  viewOf(kind).querySelector<HTMLElement>(`.${CLASSES[kind].row}[aria-rowindex="${row + 1}"]`)

/** Every row of `kind`'s listing, by its index, read by scrolling it through a box at a time. */
async function scan(kind: Kind): Promise<Map<number, Row>> {
  const box = boxOf(kind)
  const count = Number(box.getAttribute('aria-rowcount'))
  const step = Math.max(1, Math.floor(box.clientHeight / ROW) - 1)
  const rows = new Map<number, Row>()
  for (let top = 0; top < count; top += step) {
    const last = Math.min(top + step - 1, count - 1)
    await until(
      () => scrollHeldAt(box, top * ROW) && rowAt(kind, top) !== null && rowAt(kind, last) !== null,
      `the ${kind} listing to draw rows ${top} to ${last}`,
    )
    for (const el of viewOf(kind).querySelectorAll<HTMLElement>(`.${CLASSES[kind].row}`)) {
      rows.set(Number(el.getAttribute('aria-rowindex')) - 1, {
        text: el.querySelector(`.${CLASSES[kind].cell}`)?.textContent ?? '',
        pc: el.querySelector('.rxm-pc')?.textContent ?? '',
        linked: el.classList.contains('is-linked'),
      })
    }
  }
  expect(rows.size, `every row of the ${kind} listing read`).toBe(count)
  return rows
}

/** The indices of `rows` that `keep` keeps, in listing order. */
const where = (rows: ReadonlyMap<number, Row>, keep: (r: Row) => boolean): number[] =>
  [...rows]
    .filter(([, r]) => keep(r))
    .map(([i]) => i)
    .sort((a, b) => a - b)

/** The row of `rows` whose text starts `text`. */
function rowStarting(rows: ReadonlyMap<number, Row>, text: string): number {
  const [row] = where(rows, (r) => r.text.startsWith(text))
  if (row === undefined) throw new Error(`no row starts ${text}`)
  return row
}

/** Press `kind`'s listing row `row` as a user does, scrolled two rows below the listing's top first. */
async function press(kind: Kind, row: number): Promise<void> {
  await until(
    () => scrollHeldAt(boxOf(kind), Math.max(0, (row - 2) * ROW)) && rowAt(kind, row) !== null,
    `the ${kind} listing to draw row ${row}`,
  )
  await userEvent.click(rowAt(kind, row) as HTMLElement)
}

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView
/** The construct that owns pc 13: a position whose innermost construct it is, and its text. */
let construct: { readonly at: number; readonly text: string }

beforeAll(async () => {
  storeWorkspace(THREE)
  ear = hearSessionWorkers()
  await mountAt(1600, 896)
  view = await (await import('../../src/main')).ready
  await compile(view, FACT)
  // NOT A MODULE HELD ACROSS THE COMPILE, which the startup program's may be: its rows link nothing.
  await until(
    () => boxOf('llvm').getAttribute('aria-rowcount') !== null && !boxOf('llvm').hasAttribute('aria-busy'),
    'the llvm view to list fact’s module',
  )

  // WHICH CONSTRUCT OWNS PC 13, AND WHERE A CARET LINKS IT, ARE READ OFF THE SAME LOWERING THE APP RAN, in the page,
  // as `clif-link.test.ts` reads them.
  await init()
  const { session } = compileInPage(FACT, 'unary') as {
    session: { linkIndex(budget: number): RawLinkIndex; free(): void } | null
  }
  const raw = session?.linkIndex(65_536)
  session?.free()
  if (raw === undefined) throw new Error('fact.rxt has no link index')
  const index = new LinkIndex(toWire(raw))
  const node = index.nodeForInstr(DEFAULT_RXM_KEY, 13)
  if (node === null) throw new Error('pc 13 has no owner')
  expect(index.instrsFor(DEFAULT_RXM_KEY, node), 'precondition: the construct owns 12, 13 and 14').toEqual([12, 13, 14])
  const span = index.sourceSpan(node)
  if (span === null) throw new Error('pc 13’s construct has no source')
  let at = span.start
  while (at < span.end && index.nodeAtSource(at) !== node) at += 1
  construct = { at, text: FACT.slice(span.start, span.end) }
  expect(construct.at, 'precondition: a position whose innermost construct owns pc 13').toBeLessThan(span.end)
}, 30_000)

afterAll(() => ear.restore())

describe('linking through the llvm view', () => {
  it(
    'a press on a row of an i<pc> block pins that pc, which the rxm view marks alone',
    async () => {
      const llvm = await scan('llvm')
      await press('llvm', rowStarting(llvm, 'i13:') + 1)
      await until(() => sourceLinked() !== null, 'the source to be linked')
      expect(sourceLinked()).toBe(construct.text)
      const rxm = await scan('rxm')
      expect(where(rxm, (r) => r.linked).map((i) => rxm.get(i)?.pc)).toEqual(['pc13'])
      const marked = await scan('llvm')
      expect(
        where(marked, (r) => r.linked),
        'the i13 row among the llvm rows marked',
      ).toContain(rowStarting(marked, 'i13:'))
      expect(
        where(marked, (r) => r.linked),
        'no row of another pc’s block',
      ).not.toContain(rowStarting(marked, 'i12:'))
    },
    CASE_MS,
  )

  it(
    'a pin on an rxm row marks the llvm rows of its pc, the rows a press on them marks',
    async () => {
      const llvm = await scan('llvm')
      await press('llvm', rowStarting(llvm, 'i13:'))
      await until(() => sourceLinked() === construct.text, 'the llvm press to pin pc 13')
      const fromLlvm = where(await scan('llvm'), (r) => r.linked)
      await press('llvm', rowStarting(llvm, 'i4:'))
      await until(() => sourceLinked() !== construct.text, 'precondition: another pin')
      const rxm = await scan('rxm')
      const [pc13] = where(rxm, (r) => r.pc === 'pc13')
      await press('rxm', pc13 as number)
      await until(() => sourceLinked() === construct.text, 'the rxm press to pin pc 13')
      const fromRxm = await scan('llvm')
      expect(where(fromRxm, (r) => r.linked)).toEqual(fromLlvm)
      expect(where(fromRxm, (r) => r.linked)).toContain(rowStarting(fromRxm, 'i13:'))
    },
    CASE_MS,
  )

  it(
    'a construct pinned in the source marks the rows of all its instructions',
    async () => {
      linkAt(view, construct.at)
      await until(() => sourceLinked() === construct.text, 'the source to be linked')
      const rows = await scan('llvm')
      const marked = where(rows, (r) => r.linked)
      for (const pc of [12, 13, 14]) expect(marked, `the i${pc} row`).toContain(rowStarting(rows, `i${pc}:`))
      expect(marked, 'no row of another construct’s instruction').not.toContain(rowStarting(rows, 'i15:'))
    },
    CASE_MS,
  )

  it(
    'a row with no pc links nothing',
    async () => {
      linkAt(view, construct.at)
      await until(() => sourceLinked() === construct.text, 'precondition: pinned')
      const rows = await scan('llvm')
      await press('llvm', rowStarting(rows, 'prologue:'))
      await until(() => sourceLinked() === null, 'the pin to clear')
      expect(where(await scan('llvm'), (r) => r.linked)).toEqual([])
      expect(where(await scan('rxm'), (r) => r.linked)).toEqual([])
      expect(linkStatus()).toBe('')
    },
    CASE_MS,
  )
})
