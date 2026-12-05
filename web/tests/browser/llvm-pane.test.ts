import { describe, expect, it, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { LlvmPane } from '../../src/llvm-pane'
import { LLVM_COPY } from '../../src/llvm-view'
import type { PaneEvents } from '../../src/pane-chrome'
import type { LlvmLine, LlvmListing } from '../../src/types'
import { frameOf } from '../node/rxm-fixtures'
import { controlState, inertEvents, scrollHeldAt, until } from './harness'

/**
 * The llvm view on its own (LLVM IR view design §4, *The listing* and *Following the run*), built as
 * `rxm-pane.test.ts` builds an rxm view: a host sized by hand, the pane's events stubbed, a module written here and
 * frames written by hand in `RxmState`'s shape.
 */

const CONTROLS = controlState(true, 'step 3 of 55')

const line = (text: string, pc: number | null = null): LlvmLine => ({ text, pc })

/** `n` lines of a block of `pc`'s, each a store, so a block is tall enough to scroll the listing. */
const body = (pc: number, n: number): LlvmLine[] =>
  Array.from({ length: n }, (_, i) => line(`  store i64 ${i}, ptr %r${pc}, align 8`, pc))

/**
 * One function as the writer lays one out, long enough that no two of its parts fit the box together: a `prologue`,
 * three instructions' `i<pc>` blocks, the `exit`, and after it a `cont` block that pc 1's guard opened, far from its
 * block, and the halt's `i3` block last.
 */
const MODULE: LlvmListing = {
  functions: [{ name: '"$main"', label: '$main', first_line: 1 }],
  lines: [
    line("; ModuleID = 'redextape'"),
    line('define i64 @"$main"(ptr %0) {'),
    line('prologue:'),
    line('  br label %i0'),
    line('i0:                                               ; preds = %prologue', 0),
    ...body(0, 40),
    line('i1:                                               ; preds = %i0', 1),
    ...body(1, 4),
    line('  br i1 %trip, label %exit, label %cont', 1),
    line('i2:                                               ; preds = %cont', 2),
    ...body(2, 40),
    line('exit:                                             ; preds = %i1'),
    line('  ret i64 0'),
    line('cont:                                             ; preds = %i1', 1),
    line('  br label %i2', 1),
    ...Array.from({ length: 40 }, () => line('')),
    line('i3:                                               ; preds = %i2', 3),
    line('  ret i64 1', 3),
    line('}'),
  ],
}

/** A view in a host 400 pixels tall, attached to the page, shown `MODULE`. */
function mount(on: PaneEvents = inertEvents()) {
  const host = document.createElement('section')
  host.className = 'pane'
  host.dataset.kind = 'llvm'
  host.style.height = '400px'
  host.style.width = '800px'
  document.body.append(host)
  const pane = new LlvmPane(host, on)
  pane.setAnswer({ ir: MODULE })
  return { host, pane }
}

const listing = (host: HTMLElement) => host.querySelector('.llvm-listing') as HTMLElement
const rows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.clif-row')]
const cellOf = (r: HTMLElement) => r.querySelector('.clif-cell') as HTMLElement
/** The drawn row whose text starts `text`, found by its text since rows are rebuilt on every draw. */
const rowStarting = (host: HTMLElement, text: string) =>
  rows(host).find((r) => cellOf(r).textContent?.startsWith(text) === true)
/**
 * Scroll the listing to the line that starts `text`, `above` pixels under the box's top, and wait until it is drawn.
 * **WAITED FOR, NOT READ AT ONCE**: the listing follows the run until the scroll's own event reaches it, and a draw
 * before that puts it back on the block it follows. Each line is one row of the grid, its `define` too, so a line's
 * row stands at its index.
 */
async function scrollToLine(host: HTMLElement, text: string, above = 100): Promise<void> {
  const height = (rows(host)[0] as HTMLElement).getBoundingClientRect().height
  const top = Math.max(0, height * MODULE.lines.findIndex((l) => l.text.startsWith(text)) - above)
  await until(
    () => scrollHeldAt(listing(host), top) && rowStarting(host, text) !== undefined,
    `the listing to draw the line that starts ${text}`,
  )
}

/** Whether `row` is drawn inside the listing's box, where the user sees it. */
function inView(host: HTMLElement, row: HTMLElement | undefined): boolean {
  if (row === undefined) return false
  const r = row.getBoundingClientRect()
  const box = listing(host).getBoundingClientRect()
  return r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5
}

describe('the llvm listing', () => {
  it('draws a define as a label, as the clif view draws its function row, and every other line as a row', () => {
    const { host } = mount()
    const define = rowStarting(host, 'define i64') as HTMLElement
    expect(define.classList.contains('is-label')).toBe(true)
    expect(cellOf(define).classList.contains('is-function')).toBe(true)
    const style = getComputedStyle(cellOf(define))
    expect(Number(style.fontWeight), 'bold').toBeGreaterThanOrEqual(600)
    expect(rowStarting(host, '; ModuleID')?.classList.contains('is-label'), 'a line with no pc is a row').toBe(false)
  })

  it('marks every row of the pc about to run, its cont rows too, and reads runs next on its i<pc> row alone', async () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    const head = rowStarting(host, 'i1:') as HTMLElement
    expect(head.classList.contains('is-next')).toBe(true)
    expect(head.getAttribute('aria-current')).toBe('step')
    expect(getComputedStyle(cellOf(head), '::before').content).toBe('"runs next"')
    expect(host.querySelectorAll('.clif-row.is-next')).toHaveLength(1)
    expect(head.classList.contains('is-current')).toBe(true)
    expect(inView(host, head), 'the i<pc> block in view').toBe(true)
    expect(inView(host, rowStarting(host, '  br i1 %trip')), 'the whole i<pc> block in view').toBe(true)
    expect(rowStarting(host, 'cont:'), 'precondition: the cont block out of view').toBeUndefined()
    await scrollToLine(host, 'cont:')
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    const cont = rowStarting(host, 'cont:') as HTMLElement
    expect(cont.classList.contains('is-current'), 'the cont row marked current').toBe(true)
    expect(cont.classList.contains('is-next'), 'the cont row reads nothing next').toBe(false)
  })

  it('keeps the i<pc> block in view, not the span to its cont block', () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    expect(inView(host, rowStarting(host, 'i1:')), 'the block’s head in view').toBe(true)
    expect(rowStarting(host, 'i3:'), 'the end of the listing not drawn').toBeUndefined()
  })

  it('once the run has ended marks nothing and keeps the block it stopped on in view', () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(inView(host, rowStarting(host, 'i3:')), 'precondition: the halt out of view at step 0').toBe(false)
    pane.render(frameOf({ step: 9, pc: 3, next: null }), CONTROLS)
    expect(inView(host, rowStarting(host, 'i3:')), 'the halt in view at the end').toBe(true)
    expect(host.querySelector('.clif-row.is-next')).toBeNull()
    expect(host.querySelector('.clif-row.is-current')).toBeNull()
    expect(host.querySelector('.clif-row[aria-current]')).toBeNull()
    expect(host.querySelector('.clif-cell[data-marks]')).toBeNull()
  })

  it('takes a new module’s rows at the frame it last drew, and says nothing over them', () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    pane.setAnswer(null)
    expect(rows(host)).toEqual([])
    pane.setAnswer({ ir: MODULE })
    expect(rowStarting(host, 'i1:')?.classList.contains('is-next')).toBe(true)
    expect(host.querySelector('p.clif-notice')).toBeNull()
  })

  it('stops following on a press of its follow toggle or a scroll away, follows again on a second press, and has nothing to follow with no module', async () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    const toggle = host.querySelector<HTMLButtonElement>(
      '.panel[data-panel="listing"] .table-reattach',
    ) as HTMLButtonElement
    expect(toggle, 'the toggle in the listing panel’s header').not.toBeNull()
    expect(toggle.textContent).toBe('follow')
    expect(toggle.getAttribute('aria-pressed'), 'following at first').toBe('true')
    expect(toggle.disabled).toBe(false)
    expect(toggle.title).toBe('follow current instruction')
    await userEvent.click(toggle)
    expect(toggle.getAttribute('aria-pressed'), 'unfollowed by a press').toBe('false')
    pane.render(frameOf({ step: 2, pc: 1, next: 3 }), CONTROLS)
    expect(rowStarting(host, 'i3:'), 'held: the step does not scroll to i3').toBeUndefined()
    await userEvent.click(toggle)
    expect(toggle.getAttribute('aria-pressed'), 'followed again').toBe('true')
    await until(() => inView(host, rowStarting(host, 'i3:')), 'i3 in view once followed again')
    listing(host).scrollTop = 0
    await until(() => toggle.getAttribute('aria-pressed') === 'false', 'a scroll away to stop following')
    pane.render(frameOf({ step: 3, pc: 3, next: 3 }), CONTROLS)
    expect(rowStarting(host, 'i3:'), 'held after a scroll away').toBeUndefined()
    pane.setAnswer(null)
    expect(toggle.disabled, 'no module: nothing to follow').toBe(true)
    expect(toggle.title).toBe('nothing to follow')
  })
})

/**
 * The view's half of a link (LLVM IR view design §4, *Links*): it is told rxm pcs, which `draw.ts` and `link-wiring.ts`
 * resolve, and marks every row of each; a press on a row hands its pc to `linkInstr`, `null` for a row with none.
 */
describe('the llvm listing’s links', () => {
  it('marks every row of a pinned pc, its cont rows too', async () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    pane.setLink([1], false)
    expect(rowStarting(host, 'i1:')?.classList.contains('is-linked')).toBe(true)
    expect(rowStarting(host, '  store i64 0, ptr %r1')?.classList.contains('is-linked')).toBe(true)
    expect(rowStarting(host, '  br i1 %trip')?.classList.contains('is-linked')).toBe(true)
    expect(rowStarting(host, 'i2:')?.classList.contains('is-linked'), 'another pc’s row').toBe(false)
    await scrollToLine(host, 'cont:')
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    expect(rowStarting(host, 'cont:')?.classList.contains('is-linked'), 'the cont row').toBe(true)
    expect(rowStarting(host, 'exit:')?.classList.contains('is-linked'), 'a row with no pc').toBe(false)
  })

  it('scrolls to a pin made elsewhere', () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(rowStarting(host, 'i3:'), 'precondition: the halt not drawn').toBeUndefined()
    pane.setLink([3], true)
    expect(inView(host, rowStarting(host, 'i3:'))).toBe(true)
  })

  it('marks the running focus’s rows', () => {
    const { host, pane } = mount()
    pane.setFocus([0])
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    pane.setFocus([1])
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    expect(rowStarting(host, 'i1:')?.classList.contains('is-focus')).toBe(true)
  })

  it('keeps a pin made before its module and marks it once the module comes', () => {
    const { host, pane } = mount()
    pane.setAnswer(null)
    pane.setLink([1], true)
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    pane.setAnswer({ ir: MODULE })
    expect(rowStarting(host, 'i1:')?.classList.contains('is-linked')).toBe(true)
  })

  it('drops a pin when its program goes, so the next module is not marked with it', () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    pane.setLink([1], false)
    expect(rowStarting(host, 'i1:')?.classList.contains('is-linked'), 'precondition: pinned').toBe(true)
    pane.setAnswer(null)
    pane.setAnswer({ ir: MODULE })
    expect(host.querySelector('.clif-row.is-linked')).toBeNull()
  })

  it('hands a pressed row’s pc to linkInstr, and null for a row with no pc', async () => {
    const linkInstr = vi.fn()
    const { host, pane } = mount(inertEvents({ linkInstr }))
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    await userEvent.click(rowStarting(host, 'i1:') as HTMLElement)
    expect(linkInstr).toHaveBeenLastCalledWith(1)
    await userEvent.click(rowStarting(host, '  br i1 %trip') as HTMLElement)
    expect(linkInstr).toHaveBeenLastCalledWith(1)
    await scrollToLine(host, 'prologue:')
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    await userEvent.click(rowStarting(host, 'prologue:') as HTMLElement)
    expect(linkInstr).toHaveBeenLastCalledWith(null)
    expect(linkInstr).toHaveBeenCalledTimes(3)
  })
})

/**
 * What the view says instead of its lines (LLVM IR view design §4, *With no rows*), with the store's answers stubbed:
 * each of `LLVM_COPY`'s words, and an answer already received said over the rxm leg's reason, which says nothing.
 */
describe('the llvm notices', () => {
  const notice = (host: HTMLElement) => host.querySelector<HTMLElement>('p.clif-notice')
  const retry = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('button.llvm-retry')

  /** A view whose store's load is `load()`, the rxm leg's reason `reason()`, and its answer as `setAnswer` gives. */
  function stubbed(load: () => 'loading' | 'ready' | 'failed', reason: () => string = () => '') {
    const retried = vi.fn()
    const on = inertEvents({ llvm: { load, want: () => {}, retry: retried }, legReason: reason })
    const { host, pane } = mount(on)
    pane.setAnswer(null)
    return { host, pane, retried }
  }

  it('says it loads, then that it writes', () => {
    let load: 'loading' | 'ready' = 'loading'
    const { host, pane } = stubbed(() => load)
    expect(notice(host)?.textContent).toBe(LLVM_COPY.loading)
    load = 'ready'
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(notice(host)?.textContent).toBe(LLVM_COPY.writing)
    expect(notice(host)?.getAttribute('role'), 'read out as it changes').toBe('status')
  })

  it('says a failed load with a Retry named for what it loads, which asks for the package again', async () => {
    const { host, retried } = stubbed(() => 'failed')
    expect(notice(host)?.firstChild?.textContent).toBe(LLVM_COPY.failed)
    const button = retry(host) as HTMLButtonElement
    expect(button.textContent).toBe(LLVM_COPY.retry)
    expect(button.getAttribute('aria-label')).toBe(LLVM_COPY.retryName)
    expect(button.title).toBe(LLVM_COPY.retryName)
    await userEvent.click(button)
    expect(retried).toHaveBeenCalledOnce()
  })

  it('hands the focus to the listing’s toggle when the Retry that holds it goes', () => {
    let load: 'loading' | 'failed' = 'failed'
    const { host, pane } = stubbed(() => load)
    ;(retry(host) as HTMLButtonElement).focus()
    load = 'loading'
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(retry(host)).toBeNull()
    expect(document.activeElement).toBe(host.querySelector('.panel[data-panel="listing"] .panel-toggle'))
  })

  it('says the writer’s refusal and a trap, each over the rxm leg’s reason', () => {
    const { host, pane } = stubbed(
      () => 'ready',
      () => 'the rxm leg cannot run',
    )
    expect(notice(host), 'the leg’s reason alone says nothing').toBeNull()
    pane.setAnswer({ declined: 'call to undefined label `missing`' })
    expect(notice(host)?.textContent).toBe(LLVM_COPY.declined('call to undefined label `missing`'))
    pane.setAnswer({ trapped: 'RuntimeError: unreachable' })
    expect(notice(host)?.textContent).toBe(LLVM_COPY.trapped)
    pane.setAnswer({ ir: MODULE })
    expect(notice(host), 'a module says nothing').toBeNull()
    expect(rows(host).length).toBeGreaterThan(0)
  })
})
