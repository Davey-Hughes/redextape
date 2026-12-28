import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { n } from '../../src/format'
import type { LayoutNode } from '../../src/layout'
import type { Positions } from '../../src/share-link'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { CASE_MS } from './asm-fixture'
import type { FullCaps } from './full-caps-session-worker'
import FULL_CAPS_WORKER from './full-caps-session-worker.ts?worker&url'
import { noticeText, paneByLeaf, SHELL, sourceBeside, stateIdle, stepOfLine, stepTextOf, until } from './harness'

/**
 * A LINK'S RXM OR CLIF STEP PAST A FULL STACK, HEAP OR FRAMES CAP CLAMPS THERE, **AND THE NOTICE NAMES THE CAP AS THE
 * STEP LINE DOES** (6a spec §5.4). Each case opens its link on a session worker whose rxm caps, which the clif stepper
 * takes too, are a few frames, cells or words, so a small program fills one in a few dozen steps. **THE END MARKS
 * NOTHING NEXT**: the cap refused the instruction there and no step will run it, so the listing shows that row
 * unmarked, as a halt's end does.
 */

const DIVE = 'fn dive(n) { if n == 0 { 0 } else { dive(n - 1) } }\ndive(10)'

/**
 * Each full cap: the caps it is filled under, a program that fills it, the step line's and the notice's words, and the
 * rxm instruction the cap refuses: dive's `call` at pc12, or the list's third `cons` at pc6.
 */
const FULL = [
  {
    cap: 'stack',
    caps: { stack: 3 },
    program: DIVE,
    line: 'the call stack is full',
    why: "past the call stack's cap",
    pc: 12,
  },
  { cap: 'heap', caps: { heap: 2 }, program: '[1, 2, 3]', line: 'the heap is full', why: "past the heap's cap", pc: 6 },
  {
    cap: 'frames',
    caps: { mem: 4 },
    program: DIVE,
    line: 'its saved call frames are full',
    why: "past the saved call frames' cap",
    pc: 12,
  },
] as const

/** Whether `row` is drawn inside `box`, the listing's, where the user sees it. */
function inBox(row: HTMLElement | undefined, box: HTMLElement | null): boolean {
  if (row === undefined || box === null) return false
  const r = row.getBoundingClientRect()
  const b = box.getBoundingClientRect()
  return r.top >= b.top - 0.5 && r.bottom <= b.bottom + 0.5
}

/** Whether rxm instruction `pc`'s row is drawn inside the listing's box. */
function rxmRowInView(pc: number): boolean {
  const pane = paneByLeaf('rxm-0')
  const row = [...pane.querySelectorAll<HTMLElement>('.rxm-row')].find((r) =>
    new RegExp(`^pc${pc}\\D`).test(r.querySelector('.rxm-cell')?.textContent ?? ''),
  )
  return inBox(row, pane.querySelector<HTMLElement>('.rxm-listing'))
}

/** The source, the rxm view and the llvm view, which follows the rxm run's frames. */
const RXM_AND_LLVM: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.34, 0.33, 0.33],
  children: [
    { kind: 'leaf', id: 'source', pane: 'source' },
    { kind: 'leaf', id: 'rxm-0', pane: 'rxm' },
    { kind: 'leaf', id: 'llvm-0', pane: 'llvm' },
  ],
}

const POSITIONS: Readonly<Record<'rxm' | 'clif', Positions>> = { rxm: { rxm: 100000 }, clif: { clif: 100000 } }

let mounts = 0
let restore = () => {}

/**
 * Make every session worker made from now on `full-caps-session-worker.ts` under `caps`, until `restore`. The URL is
 * swapped as `capSessionWorkers` swaps it, and the caps go in the worker's `name`.
 */
function underCaps(caps: FullCaps): () => void {
  const PageWorker = globalThis.Worker
  globalThis.Worker = new Proxy(PageWorker, {
    construct(target, args: ConstructorParameters<typeof Worker>, newTarget) {
      if (!String(args[0]).includes('/session-worker.')) return Reflect.construct(target, args, newTarget)
      const made = [new URL(FULL_CAPS_WORKER, import.meta.url), { ...args[1], name: JSON.stringify(caps) }]
      return Reflect.construct(target, made, newTarget)
    },
  })
  return () => {
    globalThis.Worker = PageWorker
  }
}

/** Mount the app afresh on `fragment`, its first compile settled: a fresh mount reads the link as it starts. */
async function mountOn(fragment: string): Promise<void> {
  history.replaceState(null, '', `${location.pathname}${location.search}${fragment}`)
  const spec = mounts === 0 ? '../../src/main' : `../../src/main?remount=${mounts}`
  mounts += 1
  document.body.innerHTML = SHELL
  await (await import(/* @vite-ignore */ spec)).ready
  await until(stateIdle, 'the first compile')
}

beforeAll(async () => {
  await page.viewport(1280, 900)
})

afterEach(() => restore())

describe.each(['rxm', 'clif'] as const)("a link's %s step past a full cap", (leg) => {
  it.each(FULL)(
    'clamps at the $cap cap, the notice names it as the step line does, and nothing is marked next',
    async ({ caps, program, line, why, pc }) => {
      const fragment = await linkBeforeFlags({
        program,
        language: 'redextape',
        encoding: 'binary',
        workspace: serializeWorkspace({
          ...defaultWorkspace('wide'),
          tree: sourceBeside(`${leg}-0`, leg),
          focused: 'source',
        }),
        positions: POSITIONS[leg],
      })
      restore = underCaps(caps)
      await mountOn(fragment)
      await until(() => noticeText().startsWith(`the link's ${leg} step`), 'the clamp')
      const last = stepOfLine(stepTextOf(`${leg}-0`))
      expect(stepTextOf(`${leg}-0`)).toBe(`step ${n(last)} of ${n(last)} — ${line}`)
      expect(noticeText()).toBe(`the link's ${leg} step 100,000 is ${why} — showing step ${n(last)}`)
      expect(paneByLeaf(`${leg}-0`).querySelector(`.${leg}-row.is-next`), 'nothing marked next').toBeNull()
      if (leg === 'rxm') expect(rxmRowInView(pc), `the refused pc${pc} in view`).toBe(true)
    },
    CASE_MS,
  )
})

/**
 * **THE LLVM LISTING AT A FULL CAP'S END MARKS NOTHING NEXT AND NO ROW CURRENT**, with the refused instruction's block
 * in view: it reads the rxm run's end frame, and `llvmMarks` marks from that frame's `next` on its own, so the rxm
 * view's cases cannot stand for it. The case waits for that block in view, not for a quiet moment: the listing takes
 * its marks and the block it follows from one `show` call, so the block in view means the end's marks are drawn.
 */
describe('the llvm listing at a full cap', () => {
  it.each(FULL)(
    'marks nothing next and no row current at the $cap cap, the refused block in view',
    async ({ caps, program, pc }) => {
      const fragment = await linkBeforeFlags({
        program,
        language: 'redextape',
        encoding: 'binary',
        workspace: serializeWorkspace({ ...defaultWorkspace('wide'), tree: RXM_AND_LLVM, focused: 'source' }),
        positions: POSITIONS.rxm,
      })
      restore = underCaps(caps)
      await mountOn(fragment)
      await until(() => noticeText().startsWith("the link's rxm step"), 'the clamp')
      const llvm = paneByLeaf('llvm-0')
      const box = () => llvm.querySelector<HTMLElement>('.llvm-listing')
      const cell = (r: HTMLElement) => r.querySelector('.clif-cell')?.textContent?.trim() ?? ''
      const refused = () =>
        [...llvm.querySelectorAll<HTMLElement>('.clif-row')].find((r) => new RegExp(`^i${pc}:`).test(cell(r)))
      await until(
        () => stepTextOf('llvm-0') === stepTextOf('rxm-0') && inBox(refused(), box()),
        `the llvm listing at the clamp, i${pc} in view`,
        CASE_MS,
      )
      const next = llvm.querySelector<HTMLElement>('.clif-row.is-next')
      expect(next === null ? null : cell(next), 'nothing marked next').toBeNull()
      expect(llvm.querySelectorAll('.clif-row.is-current').length, 'no row current').toBe(0)
    },
    2 * CASE_MS,
  )
})
