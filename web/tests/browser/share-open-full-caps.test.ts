import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page } from 'vitest/browser'
import { n } from '../../src/format'
import type { Positions } from '../../src/share-link'
import { defaultWorkspace, serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { CASE_MS } from './asm-fixture'
import type { FullCaps } from './full-caps-session-worker'
import FULL_CAPS_WORKER from './full-caps-session-worker.ts?worker&url'
import { noticeText, paneByLeaf, SHELL, sourceBeside, stateIdle, stepOfLine, stepTextOf, until } from './harness'

/**
 * A LINK'S RXM, CLIF OR LLVM STEP PAST A FULL STACK, HEAP OR FRAMES CAP CLAMPS THERE, **AND THE NOTICE NAMES THE CAP AS
 * THE STEP LINE DOES** (6a spec §5.4). Each case opens its link on a session worker whose rxm caps, which the clif and
 * llvm steppers take too, are a few frames, cells or words, so a small program fills one in a few hundred steps. **THE
 * END MARKS NOTHING NEXT**: the cap refused the instruction there and no step will run it, so the listing shows that
 * row unmarked, as a halt's end does.
 */

const DIVE = 'fn dive(n) { if n == 0 { 0 } else { dive(n - 1) } }\ndive(10)'

/**
 * Each full cap: the caps it is filled under, a program that fills it, the step line's and the notice's words, the rxm
 * instruction the cap refuses, dive's `call` at pc12 or the list's third `cons` at pc6, and the llvm call it refuses,
 * by its block and what it calls. **THE RUNS COUNT THE FRAMES CAP IN DIFFERENT UNITS**, rxm in saved words and llvm in
 * bytes, so a cap of 4 refuses the llvm run its first call of a function with a slot, main's own call of dive.
 */
const FULL = [
  {
    cap: 'stack',
    caps: { stack: 3 },
    program: DIVE,
    line: 'the call stack is full',
    why: "past the call stack's cap",
    pc: 12,
    llvm: ['i12', '@rt_enter'],
  },
  {
    cap: 'heap',
    caps: { heap: 2 },
    program: '[1, 2, 3]',
    line: 'the heap is full',
    why: "past the heap's cap",
    pc: 6,
    llvm: ['i6', '@rt_cons'],
  },
  {
    cap: 'frames',
    caps: { mem: 4 },
    program: DIVE,
    line: 'its saved call frames are full',
    why: "past the saved call frames' cap",
    pc: 12,
    llvm: ['cont', '@dive.0'],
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

/** Whether the first line of the llvm block `label` that calls `callee` is drawn inside the listing's box. */
function llvmRowInView([label, callee]: readonly [label: string, callee: string]): boolean {
  const pane = paneByLeaf('llvm-0')
  const rows = [...pane.querySelectorAll<HTMLElement>('.clif-row')]
    .sort((a, b) => Number(a.getAttribute('aria-rowindex')) - Number(b.getAttribute('aria-rowindex')))
    .map((row) => ({ row, text: row.querySelector('.clif-cell')?.textContent ?? '' }))
  const at = rows.findIndex(({ text }) => text.startsWith(`${label}:`))
  if (at < 0) return false
  const after = rows.slice(at + 1)
  // AN INSTRUCTION IS THE ONLY INDENTED LINE, so the block ends at the next one that is not.
  const end = after.findIndex(({ text }) => !text.startsWith(' '))
  const call = after.slice(0, end < 0 ? undefined : end).find(({ text }) => text.includes(` ${callee}(`))
  return inBox(call?.row, pane.querySelector<HTMLElement>('.llvm-listing'))
}

const POSITIONS: Readonly<Record<'rxm' | 'clif' | 'llvm', Positions>> = {
  rxm: { rxm: 100000 },
  clif: { clif: 100000 },
  llvm: { llvm: 100000 },
}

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

describe.each(['rxm', 'clif', 'llvm'] as const)("a link's %s step past a full cap", (leg) => {
  it.each(FULL)(
    'clamps at the $cap cap, the notice names it as the step line does, and nothing is marked next',
    async ({ caps, program, line, why, pc, llvm }) => {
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
      // THE REFUSED ROW FIRST: its being in view shows that the end's marks are the ones drawn.
      if (leg === 'rxm') expect(rxmRowInView(pc), `the refused pc${pc} in view`).toBe(true)
      if (leg === 'llvm') await until(() => llvmRowInView(llvm), `the refused call of ${llvm.join(' ')} in view`)
      expect(paneByLeaf(`${leg}-0`).querySelector('.is-next'), 'nothing marked next').toBeNull()
    },
    CASE_MS,
  )
})
