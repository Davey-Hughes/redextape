import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import init, { compile as compileInPage } from '../../../pkg/redextape_wasm.js'
import { DEFAULT_RXM_KEY, defaultTmKey } from '../../src/flag-keys'
import { LinkIndex, type LinkIndexWire } from '../../src/link'
import { byteIndexAt, byteToIndex } from '../../src/spans'
import { CASE_MS, FACT, SUM_TO } from './asm-fixture'
import { compile, host, linkAt, linkStatus, SHELL, scrollHeldAt, sourceLinked, stateIdle, until } from './harness'
import { viewKey } from './user-event-fixture'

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
 * Bidirectional linking between `asm`, `source`, `rxm`, and `clif`: clicking a mapped `asm` row pins with
 * origin `'asm'` (marking one rxm pc in `rxm`/`clif` and all matching `asm` rows), clicking an unmapped `asm`
 * row leaves any existing link untouched, and pinning from `source`/`rxm`/`clif` marks matching `asm` rows.
 */

type LegKind = 'rxm' | 'clif' | 'asm'
type RowSnap = {
  readonly pc: string
  readonly unmapped: boolean
  readonly linked: boolean
  readonly borderLeftStyle: string
}

const ROW = 24

let view: EditorView
let construct: { readonly at: number; readonly text: string }

const paneOf = (kind: LegKind) => host(`${kind}-0`) as HTMLElement
const listingOf = (pane: HTMLElement, kind: LegKind) =>
  pane.querySelector<HTMLElement>(`.${kind}-listing`) as HTMLElement
const rowAt = (pane: HTMLElement, kind: LegKind, row: number) =>
  pane.querySelector<HTMLElement>(`.${kind}-row[aria-rowindex="${row + 1}"]`)
const stepOf = (pane: HTMLElement) => pane.querySelector('.step')?.textContent ?? ''

async function scrollTo(pane: HTMLElement, kind: LegKind, row: number): Promise<HTMLElement> {
  const box = listingOf(pane, kind)
  await until(
    () => scrollHeldAt(box, Math.max(0, (row - 2) * ROW)) && rowAt(pane, kind, row) !== null,
    `${kind} row ${row} drawn`,
  )
  return rowAt(pane, kind, row) as HTMLElement
}

async function scan(pane: HTMLElement, kind: LegKind): Promise<Map<number, RowSnap>> {
  const box = listingOf(pane, kind)
  const count = Number(box.getAttribute('aria-rowcount'))
  const step = Math.max(1, Math.floor(box.clientHeight / ROW) - 1)
  const rows = new Map<number, RowSnap>()
  for (let top = 0; top < count; top += step) {
    const last = Math.min(top + step - 1, count - 1)
    await until(
      () => scrollHeldAt(box, top * ROW) && rowAt(pane, kind, top) !== null && rowAt(pane, kind, last) !== null,
      `${kind} rows ${top}..${last} drawn`,
    )
    for (const el of pane.querySelectorAll<HTMLElement>(`.${kind}-row`)) {
      rows.set(Number(el.getAttribute('aria-rowindex')) - 1, {
        pc: el.querySelector('.rxm-pc')?.textContent ?? '',
        unmapped: el.hasAttribute('data-unmapped'),
        linked: el.classList.contains('is-linked'),
        borderLeftStyle: getComputedStyle(el).borderLeftStyle,
      })
    }
  }
  expect(rows.size, `all ${count} rows read from ${kind}`).toBe(count)
  return rows
}

const indicesWhere = (rows: ReadonlyMap<number, RowSnap>, keep: (r: RowSnap) => boolean): number[] =>
  [...rows]
    .filter(([, r]) => keep(r))
    .map(([i]) => i)
    .sort((a, b) => a - b)

async function followListing(pane: HTMLElement): Promise<void> {
  const reattach = pane.querySelector<HTMLButtonElement>('.panel[data-panel="listing"] .table-reattach')
  if (reattach !== null && !reattach.disabled && reattach.getAttribute('aria-pressed') === 'false') {
    await userEvent.click(reattach)
  }
}

/** A place in `src` a link to `node` can be made from, and the text it marks: the index's bytes as UTF-16 positions. */
function linkable(index: LinkIndex, node: number, src: string): { readonly at: number; readonly text: string } | null {
  const span = index.sourceSpan(node)
  if (span === null) return null
  const map = byteToIndex(src)
  for (let at = span.start; at < span.end; at += 1) {
    if (index.nodeAtSource(at) === node) {
      return { at: byteIndexAt(map, at), text: src.slice(byteIndexAt(map, span.start), byteIndexAt(map, span.end)) }
    }
  }
  return null
}

beforeAll(async () => {
  await page.viewport(1280, 1400)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(stateIdle, 'initial compile')
  await compile(view, FACT)

  // Keep source + rxm, hide λ and TM, and open clif + asm so all four linked panes sit visible.
  await viewKey('2')
  await viewKey('3')
  await viewKey('5')
  await viewKey('7')
  await until(
    () =>
      host('rxm-0') !== null &&
      host('clif-0') !== null &&
      host('asm-0') !== null &&
      /^step 0 of \d+$/.test(stepOf(paneOf('clif'))) &&
      /^step 0 of \d+$/.test(stepOf(paneOf('asm'))),
    'source, rxm, clif, and asm ready on FACT',
  )

  await init()
  const { session } = compileInPage(FACT, 'unary') as {
    session: { linkIndex(budget: number): RawLinkIndex; free(): void } | null
  }
  const raw = session?.linkIndex(65_536)
  session?.free()
  if (raw === undefined) throw new Error('FACT produced no link index')
  const index = new LinkIndex(toWire(raw))
  const node = index.nodeForInstr(DEFAULT_RXM_KEY, 13)
  if (node === null) throw new Error('pc13 has no owning node')
  expect(index.instrsFor(DEFAULT_RXM_KEY, node)).toEqual([12, 13, 14])
  const resolved = linkable(index, node, FACT)
  if (resolved === null) throw new Error('pc13 owning construct is not linkable')
  construct = resolved
}, CASE_MS)

async function linkedSnapshot() {
  const rxmRows = await scan(paneOf('rxm'), 'rxm')
  const clifRows = await scan(paneOf('clif'), 'clif')
  const asmRows = await scan(paneOf('asm'), 'asm')
  return {
    source: sourceLinked(),
    rxmLinked: indicesWhere(rxmRows, (r) => r.linked),
    clifLinked: indicesWhere(clifRows, (r) => r.linked),
    asmLinked: indicesWhere(asmRows, (r) => r.linked),
    rxmRows,
    clifRows,
    asmRows,
  }
}

describe('linking across asm, source, rxm, and clif', () => {
  it(
    'ignores clicks on unmapped asm rows before and after pinning a mapped asm row',
    async () => {
      const initialAsm = await scan(paneOf('asm'), 'asm')
      const unmappedIdx = indicesWhere(initialAsm, (r) => r.unmapped && r.pc === '')[0]
      const pc13Asm = indicesWhere(initialAsm, (r) => r.pc === 'pc13')
      expect(unmappedIdx, 'precondition: asm has unmapped prologue/epilogue row').toBeDefined()
      expect(pc13Asm.length, 'precondition: asm has multiple rows for pc13').toBeGreaterThan(1)

      // Clicking unmapped row with no active pin leaves nothing pinned.
      await userEvent.click(await scrollTo(paneOf('asm'), 'asm', unmappedIdx as number))
      expect(sourceLinked()).toBeNull()

      // Clicking a mapped pc13 asm row pins with origin 'asm': single pc in rxm/clif, all pc13 rows in asm.
      await userEvent.click(await scrollTo(paneOf('asm'), 'asm', pc13Asm[0] as number))
      await until(() => sourceLinked() === construct.text, 'source linked to fact(n - 1)')

      const snap = await linkedSnapshot()
      expect(snap.source).toBe(construct.text)
      expect(snap.rxmLinked.map((i) => snap.rxmRows.get(i)?.pc)).toEqual(['pc13'])
      expect(snap.clifLinked.map((i) => snap.clifRows.get(i)?.pc)).toEqual(['pc13', 'pc13', 'pc13', 'pc13', 'pc13'])
      expect(snap.asmLinked).toEqual(pc13Asm)
      for (const idx of snap.asmLinked) {
        expect(snap.asmRows.get(idx)?.borderLeftStyle).toBe('dashed')
      }

      // Clicking an unmapped asm row afterwards does not alter or clear the active pin.
      await userEvent.click(await scrollTo(paneOf('asm'), 'asm', unmappedIdx as number))
      const afterUnmapped = await linkedSnapshot()
      expect(afterUnmapped.source).toBe(snap.source)
      expect(afterUnmapped.rxmLinked).toEqual(snap.rxmLinked)
      expect(afterUnmapped.clifLinked).toEqual(snap.clifLinked)
      expect(afterUnmapped.asmLinked).toEqual(snap.asmLinked)
    },
    CASE_MS,
  )

  it(
    'marks construct pcs from source, marks single pc from rxm and clif, and reports coincident run focus',
    async () => {
      // Pin fact(n - 1) from source: marks matching rows in asm and reports coincidence once stepped onto.
      linkAt(view, construct.at)
      await until(() => sourceLinked() === construct.text, 'source link active on fact(n - 1)')

      const fromSource = await scan(paneOf('asm'), 'asm')
      const asmPc13 = indicesWhere(fromSource, (r) => r.pc === 'pc13')
      expect(indicesWhere(fromSource, (r) => r.linked)).toEqual(asmPc13)

      expect(linkStatus()).not.toContain('the asm run is here right now')
      await followListing(paneOf('asm'))
      const forward = paneOf('asm').querySelector<HTMLButtonElement>(
        '.controls button[aria-label="one step forward"]',
      ) as HTMLButtonElement
      let sawHere = false
      for (let step = 1; step <= 80; step += 1) {
        await userEvent.click(forward)
        await until(() => stepOf(paneOf('asm')).startsWith(`step ${step} of`), `asm step ${step}`)
        if (linkStatus().includes('the asm run is here right now')) {
          sawHere = true
          break
        }
      }
      expect(sawHere, 'asm running focus coincides with pinned construct').toBe(true)

      // Rewind to unmapped step 0 and confirm focus and coincidence clause both clear.
      await userEvent.click(
        paneOf('asm').querySelector<HTMLButtonElement>(
          '.controls button[aria-label="back to step 0"]',
        ) as HTMLButtonElement,
      )
      await until(() => stepOf(paneOf('asm')).startsWith('step 0 of'), 'asm back at step 0')
      expect(linkStatus()).not.toContain('the asm run is here right now')
      expect(paneOf('asm').querySelectorAll('.asm-row.is-focus')).toHaveLength(0)

      // Clear pin before pinning from rxm pc13 so rxm's marks are set from unpinned state.
      await userEvent.keyboard('{Escape}')
      await until(() => paneOf('asm').querySelector('.asm-row.is-linked') === null, 'Escape clears pin before rxm')

      // Pin from rxm pc13: rxm highlights its construct [pc12, pc13, pc14], while clif and asm narrow to pc13 alone.
      const rxmRows = await scan(paneOf('rxm'), 'rxm')
      const [rxmPc13] = indicesWhere(rxmRows, (r) => r.pc === 'pc13')
      await userEvent.click(await scrollTo(paneOf('rxm'), 'rxm', rxmPc13 as number))
      await until(
        () => [...paneOf('rxm').querySelectorAll('.rxm-row.is-linked .rxm-pc')].some((el) => el.textContent === 'pc13'),
        'rxm pin settled on pc13',
      )
      expect(indicesWhere(await scan(paneOf('asm'), 'asm'), (r) => r.linked)).toEqual(asmPc13)

      // Unpin cleanly via Escape before pinning from clif pc13 so clif's own marks are distinct from rxm's.
      await userEvent.keyboard('{Escape}')
      await until(() => paneOf('asm').querySelector('.asm-row.is-linked') === null, 'Escape clears pin')

      const clifRows = await scan(paneOf('clif'), 'clif')
      const [clifPc13] = indicesWhere(clifRows, (r) => r.pc === 'pc13')
      await userEvent.click(await scrollTo(paneOf('clif'), 'clif', clifPc13 as number))
      await until(
        () => paneOf('clif').querySelector('.clif-row.is-linked .rxm-pc')?.textContent === 'pc13',
        'clif pin settled on pc13',
      )
      expect(indicesWhere(await scan(paneOf('asm'), 'asm'), (r) => r.linked)).toEqual(asmPc13)

      // On SUM_TO, pinning `while n > 0 { ... }` from source marks multiple emitted pcs (pc6 + pc16), then clicking pc6 narrows.
      await compile(view, SUM_TO)
      await until(
        () => /^step 0 of \d+$/.test(stepOf(paneOf('clif'))) && /^step 0 of \d+$/.test(stepOf(paneOf('asm'))),
        'clif and asm ready on SUM_TO',
      )
      const { session: sumSess } = compileInPage(SUM_TO, 'unary') as {
        session: { linkIndex(budget: number): RawLinkIndex; free(): void } | null
      }
      const sumRaw = sumSess?.linkIndex(65_536)
      sumSess?.free()
      if (sumRaw === undefined) throw new Error('SUM_TO produced no link index')
      const sumWire = toWire(sumRaw)
      const sumIdx = new LinkIndex(sumWire)
      const sumAsm = await scan(paneOf('asm'), 'asm')
      const sumEmitted = new Set([...sumAsm.values()].map((r) => r.pc).filter((pc) => pc !== ''))
      const multi = [...new Set(sumWire.sourceNodeId)]
        .map((n) => ({
          link: linkable(sumIdx, n, SUM_TO),
          emitted: sumIdx.instrsFor(DEFAULT_RXM_KEY, n).filter((pc) => sumEmitted.has(`pc${pc}`)),
        }))
        .find((entry) => entry.link !== null && entry.emitted.length >= 2)
      expect(multi?.link, 'precondition: SUM_TO has multi-pc source construct in asm').toBeDefined()
      const multiLink = multi?.link as NonNullable<typeof multi>['link'] & object
      const multiPcs = new Set(multi?.emitted.map((pc) => `pc${pc}`))
      await userEvent.keyboard('{Escape}')
      await until(() => paneOf('asm').querySelector('.asm-row.is-linked') === null, 'Escape clears pin before multi-pc')
      linkAt(view, multiLink.at)
      // CodeMirror splits multi-line marks at line boundaries, so concatenate `.cm-editor .linked` slices.
      await until(
        () =>
          [...document.querySelectorAll('.cm-editor .linked')].map((el) => el.textContent).join('') ===
          multiLink.text.replaceAll('\n', ''),
        'multi-pc construct linked from source',
      )

      const multiRows = indicesWhere(await scan(paneOf('asm'), 'asm'), (r) => r.linked)
      const firstPc = `pc${multi?.emitted[0]}`
      const firstPcRows = indicesWhere(sumAsm, (r) => r.pc === firstPc)
      expect(multiRows).toEqual(indicesWhere(sumAsm, (r) => multiPcs.has(r.pc)))
      expect(multiRows.length).toBeGreaterThan(firstPcRows.length)

      // Narrow to a single rxm pc via rxm row click.
      const sumRxmRows = await scan(paneOf('rxm'), 'rxm')
      const [rxmFirstPc] = indicesWhere(sumRxmRows, (r) => r.pc === firstPc)
      await userEvent.click(await scrollTo(paneOf('rxm'), 'rxm', rxmFirstPc as number))
      await until(
        () =>
          [...paneOf('rxm').querySelectorAll('.rxm-row.is-linked .rxm-pc')].some((el) => el.textContent === firstPc),
        `rxm narrowed to ${firstPc}`,
      )
      expect(indicesWhere(await scan(paneOf('asm'), 'asm'), (r) => r.linked)).toEqual(firstPcRows)
    },
    CASE_MS,
  )
})
