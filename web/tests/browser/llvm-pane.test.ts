import { computeAccessibleDescription } from 'dom-accessibility-api'
import { describe, expect, it, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { LlvmPane } from '../../src/llvm-pane'
import { LLVM_COPY, type LlvmShown } from '../../src/llvm-view'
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

/** A view in a host 400 pixels tall, attached to the page, shown `answer`: `MODULE` unless a case says otherwise. */
function mount(on: PaneEvents = inertEvents(), answer: LlvmShown = { ir: MODULE }) {
  const host = document.createElement('section')
  host.className = 'pane'
  host.dataset.kind = 'llvm'
  host.style.height = '400px'
  host.style.width = '800px'
  document.body.append(host)
  const pane = new LlvmPane(host, on)
  pane.setAnswer(answer)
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

  it('colours every line as the rxm and asm listings, its define row too, one span to a line that loses nothing', () => {
    const { host } = mount()
    // EVERY COLOUR APART, so no check passes because two palette colours agree: in every built-in palette the name
    // colour is the text colour, and in the default one the punctuation grey is the dim text's.
    const apart = ['--fg-dim', '--tok-ident', '--tok-punct', '--tok-operator', '--tok-nat', '--tok-keyword']
    for (const [i, name] of apart.entries()) host.style.setProperty(name, `rgb(${i + 1}, ${i + 1}, ${i + 1})`)
    const box = listing(host)
    /** The colour `var(name)` draws in the listing, read off a probe there. */
    const colour = (name: string) => {
      const probe = document.createElement('span')
      probe.style.color = `var(${name})`
      box.append(probe)
      const c = getComputedStyle(probe).color
      probe.remove()
      return c
    }
    /** The token of `kind` in `r` that reads `text`. */
    const token = (r: HTMLElement, kind: string, text: string) =>
      [...r.querySelectorAll<HTMLElement>(`.listing-tok-${kind}`)].find((t) => t.textContent === text) as HTMLElement
    expect(new Set(apart.map(colour)).size, 'precondition: the colours apart').toBe(apart.length)
    const drawn = rows(host)
    expect(drawn.length, 'precondition: rows drawn').toBeGreaterThan(5)
    for (const r of drawn) {
      const cell = cellOf(r)
      expect(cell.children.length, 'one span to a line').toBe(1)
      expect(cell.firstElementChild?.classList.contains('llvm-line')).toBe(true)
      expect(MODULE.lines.some((l) => l.text === cell.textContent)).toBe(true)
    }

    const define = rowStarting(host, 'define i64') as HTMLElement
    const fn = token(define, 'sym', '@"$main"')
    expect(getComputedStyle(fn).color).toBe(colour('--tok-ident'))
    expect(getComputedStyle(fn).fontWeight).toBe('600')
    expect(getComputedStyle(token(define, 'reg', '%0')).color).toBe(colour('--tok-operator'))
    expect(getComputedStyle(token(define, 'punct', '(')).color).toBe(colour('--tok-punct'))
    expect(getComputedStyle(cellOf(define)).color, 'the rest of the define row dim').toBe(colour('--fg-dim'))

    const head = rowStarting(host, 'i0:') as HTMLElement
    const block = token(head, 'sym', 'i0')
    expect(getComputedStyle(block).color).toBe(colour('--tok-ident'))
    expect(getComputedStyle(block).fontWeight, 'a block bold, as a function').toBe('600')
    expect(getComputedStyle(token(head, 'comment', '; preds = %prologue')).color).toBe(colour('--fg-dim'))

    const store = rowStarting(host, '  store i64 0,') as HTMLElement
    const opcode = token(store, 'mnemonic', 'store')
    expect(getComputedStyle(opcode).color).toBe(colour('--tok-keyword'))
    expect(Number(getComputedStyle(opcode).fontWeight)).toBeGreaterThanOrEqual(600)
    expect(getComputedStyle(token(store, 'imm', '0')).color).toBe(colour('--tok-nat'))
    expect(getComputedStyle(token(store, 'reg', '%r0')).color).toBe(colour('--tok-operator'))
    expect(getComputedStyle(token(store, 'punct', ',')).color).toBe(colour('--tok-punct'))
    const tokens = [...store.querySelectorAll('[class^="listing-tok-"]')].map((t) => t.textContent)
    expect(tokens, 'the types and `align` plain').toEqual(['store', '0', ',', '%r0', ',', '8'])

    const br = rowStarting(host, '  br label %i0') as HTMLElement
    const target = token(br, 'sym', '%i0')
    expect(getComputedStyle(target).color, 'a branch target a block, not a value').toBe(colour('--tok-ident'))
    expect(getComputedStyle(target).fontWeight).toBe('600')
  })

  it('gives a block’s label the class its marks are drawn on, without its colon, and no other line one', async () => {
    const { host, pane } = mount()
    const named = (text: string) =>
      [...(rowStarting(host, text) as HTMLElement).querySelectorAll('.row-name')].map((n) => n.textContent)
    expect(named('define i64')).toEqual([])
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    expect(named('i1:')).toEqual(['i1'])
    expect(named('  br i1 %trip')).toEqual([])
    await scrollToLine(host, 'cont:')
    expect(named('cont:')).toEqual(['cont'])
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
 * **WHAT A STEP IS, SAID OF THE LISTING'S DISCLOSURE**: a description its button carries on the keyboard path it
 * already has, and its tooltip, the same whatever the listing holds, with no stop of its own in the Tab order.
 */
describe('the llvm listing’s description', () => {
  const toggleOf = (host: HTMLElement) =>
    host.querySelector<HTMLButtonElement>('.panel[data-panel="listing"] .panel-toggle') as HTMLButtonElement
  /**
   * The toggle's description WITHOUT ITS TOOLTIP: `computeAccessibleDescription` falls back to `title` when
   * `aria-describedby` names nothing on the page, so with the title the measure could not tell a lost note from one
   * that is there.
   */
  const said = (host: HTMLElement) => {
    const toggle = toggleOf(host)
    const title = toggle.getAttribute('title')
    toggle.removeAttribute('title')
    try {
      return computeAccessibleDescription(toggle)
    } finally {
      if (title !== null) toggle.setAttribute('title', title)
    }
  }

  it('says that a step is one rxm instruction, not one line, as the listing toggle’s description and tooltip', () => {
    const { host } = mount()
    const toggle = toggleOf(host)
    toggle.focus()
    expect(document.activeElement, 'precondition: the toggle takes the focus').toBe(toggle)
    expect(toggle.tabIndex, 'precondition: the toggle is on the Tab path').toBe(0)
    expect(said(host)).toBe(LLVM_COPY.steps)
    expect(said(host)).toMatch(/one rxm instruction, not one line/)
    expect(said(host), 'the filled label is the one about to run').toMatch(
      /the instruction about to run has its label filled and its lines tinted/i,
    )
    expect(toggle.title, 'read by the pointer too').toBe(LLVM_COPY.steps)
    const note = document.getElementById(toggle.getAttribute('aria-describedby') ?? '') as HTMLElement
    expect(note.hidden, 'not drawn, and so no stop in the Tab order').toBe(true)
    expect(note.querySelector('a, button, input, select, textarea, [tabindex]'), 'nothing in it to focus').toBeNull()
  })

  it('says it with no module, a module, a refusal, a held module and the listing closed', async () => {
    const { host, pane } = mount(inertEvents({ llvm: { load: () => 'loading', want: () => {}, retry: () => {} } }))
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    expect(said(host), 'a module').toBe(LLVM_COPY.steps)
    pane.setAnswer(null)
    expect(host.querySelector('p.clif-notice')?.textContent, 'precondition: a notice instead of lines').toBe(
      LLVM_COPY.loading,
    )
    expect(said(host), 'no module').toBe(LLVM_COPY.steps)
    pane.setAnswer({ declined: 'no reason' })
    expect(said(host), 'a refusal').toBe(LLVM_COPY.steps)
    pane.setAnswer({ ir: MODULE })
    pane.setAnswer({ held: MODULE })
    expect(said(host), 'a held module').toBe(LLVM_COPY.steps)
    await userEvent.click(toggleOf(host))
    expect(toggleOf(host).getAttribute('aria-expanded'), 'precondition: closed').toBe('false')
    expect(said(host), 'the listing closed').toBe(LLVM_COPY.steps)
  })

  it('gives each view its own description', () => {
    const a = mount().host
    const b = mount().host
    const id = (host: HTMLElement) => toggleOf(host).getAttribute('aria-describedby')
    expect(id(a)).not.toBe(id(b))
    expect(document.querySelectorAll(`[id="${id(a)}"]`)).toHaveLength(1)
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

/**
 * A module held across a recompile (LLVM IR view design §4, *Across a recompile*): its rows and its scroll stay, dimmed
 * and busy, with `Writing llvm…` in its header, until the new program's module comes. None of its rows is any
 * pc's, so the new program's run, a pin and the focus mark nothing on them, and a press on one clears the pin. `NEXT`
 * stands for the new program's module: a module of its own, with the same lines.
 */
describe('the llvm listing across a recompile', () => {
  const NEXT: LlvmListing = { ...MODULE }
  const MARKS = [
    '.clif-row.is-next',
    '.clif-row.is-current',
    '.clif-row[aria-current]',
    '.clif-row.is-linked',
    '.clif-row.is-focus',
  ].join(', ')
  const held = (host: HTMLElement) =>
    listing(host).getAttribute('aria-busy') === 'true' && listing(host).dataset.held === 'true'
  const opacity = (host: HTMLElement) =>
    getComputedStyle(listing(host).querySelector('.clif-rows') as HTMLElement).opacity
  const words = (host: HTMLElement) => host.querySelector<HTMLElement>('.llvm-held-note')

  it('keeps a held module’s rows and scroll, dimmed and busy, marks none of them, and says its words in its header', () => {
    const { host, pane } = mount(inertEvents({ llvm: { load: () => 'ready', want: () => {}, retry: () => {} } }))
    pane.render(frameOf({ step: 3, pc: 2, next: 3 }), CONTROLS)
    expect(inView(host, rowStarting(host, 'i3:')), 'precondition: following the halt').toBe(true)
    expect(words(host), 'precondition: no words over a module not held').toBeNull()
    const top = listing(host).scrollTop
    const rowTop = rowStarting(host, 'i3:')?.getBoundingClientRect().top
    pane.setAnswer({ held: MODULE })
    expect(held(host)).toBe(true)
    expect(opacity(host), 'dimmed').toBe('0.95')
    expect(rowStarting(host, 'i3:')?.getBoundingClientRect().top, 'its rows where they were').toBe(rowTop)
    expect(host.querySelector(MARKS)).toBeNull()
    expect(host.querySelector('p.clif-notice'), 'no notice above its lines').toBeNull()
    expect(words(host)?.textContent).toBe(LLVM_COPY.writing)
    expect(words(host)?.getAttribute('aria-hidden'), 'not said again at every compile').toBe('true')
    // THE NEW PROGRAM'S STEP 0, which the page seeds at the compile: its pc 0 is another module's.
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(listing(host).scrollTop, 'the scroll stays').toBe(top)
    expect(host.querySelector(MARKS)).toBeNull()
    pane.setAnswer({ ir: NEXT })
    expect(held(host)).toBe(false)
    expect(listing(host).hasAttribute('aria-busy')).toBe(false)
    expect(opacity(host)).toBe('1')
    expect(words(host), 'the words gone with the hold').toBeNull()
    expect(inView(host, rowStarting(host, 'i0:')), 'the new module follows the run').toBe(true)
    expect(rowStarting(host, 'i0:')?.classList.contains('is-next')).toBe(true)
  })

  it('says its words in the listing’s header before follow, over no row, and wraps that header at no width', () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    const box = listing(host)
    const header = box.parentElement?.querySelector<HTMLElement>(':scope > .panel-header') as HTMLElement
    const toggle = header.querySelector<HTMLElement>('.panel-toggle') as HTMLElement
    const actions = header.querySelector<HTMLElement>('.panel-actions') as HTMLElement
    expect(actions.querySelector('.follow-toggle'), 'precondition: follow in that header').not.toBeNull()
    const at = () => ({ header: header.getBoundingClientRect().height, rows: box.getBoundingClientRect().top })
    /** The room left on the header's line once a gap parts its toggle from its actions. */
    const spare = () =>
      actions.getBoundingClientRect().left -
      toggle.getBoundingClientRect().right -
      Number.parseFloat(getComputedStyle(header).columnGap)
    const wide = at()
    pane.setAnswer({ held: MODULE })
    const note = words(host) as HTMLElement
    expect(note.parentElement, 'in the listing’s header').toBe(header)
    expect(note.nextElementSibling, 'just before follow').toBe(actions)
    expect(note.getBoundingClientRect().bottom, 'over no row').toBeLessThanOrEqual(box.getBoundingClientRect().top)
    expect(note.scrollWidth, 'said whole where the header has room').toBeLessThanOrEqual(note.clientWidth)
    expect(at(), 'no row moves').toEqual(wide)
    // ONE PIXEL TO SPARE on the header's line: no room for the words, nor for a gap before them.
    pane.setAnswer({ ir: NEXT })
    host.style.width = `${host.getBoundingClientRect().width - spare() + 1}px`
    expect(spare(), 'precondition: a pixel to spare').toBeGreaterThan(0)
    expect(spare(), 'precondition: a pixel to spare').toBeLessThan(2)
    const narrow = at()
    expect(narrow.header, 'precondition: the header still one line').toBe(wide.header)
    pane.setAnswer({ held: MODULE })
    expect(words(host)?.parentElement, 'precondition: held').toBe(header)
    expect(at(), 'no row moves, as the header does not wrap').toEqual(narrow)
    // ROOM FOR A FEW LETTERS: the words cut short, a gap clear of the panel's label.
    host.style.width = `${host.getBoundingClientRect().width + 40}px`
    expect(note.scrollWidth, 'precondition: cut short').toBeGreaterThan(note.clientWidth)
    expect(note.title, 'read whole in its title').toBe(LLVM_COPY.writing)
    const text = document.createRange()
    text.selectNodeContents(note)
    expect(
      text.getBoundingClientRect().left - toggle.getBoundingClientRect().right,
      'clear of the label',
    ).toBeGreaterThanOrEqual(Number.parseFloat(getComputedStyle(header).columnGap) - 0.5)
  })

  it('drops the pin and the focus as its module is held, and marks those told in the hold on the new module alone', () => {
    const { host, pane } = mount()
    pane.setFocus([1])
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    pane.setLink([1], false)
    expect(rowStarting(host, 'i1:')?.classList.contains('is-linked'), 'precondition: pinned').toBe(true)
    expect(rowStarting(host, 'i1:')?.classList.contains('is-focus'), 'precondition: the focus marked').toBe(true)
    pane.setAnswer({ held: MODULE })
    expect(held(host)).toBe(true)
    expect(rowStarting(host, 'i1:'), 'precondition: the held rows drawn').toBeDefined()
    expect(host.querySelector(MARKS), 'the pin and the focus named the old program’s pcs').toBeNull()
    pane.setFocus([2])
    pane.setLink([2], false)
    pane.render(frameOf({ step: 2, pc: 1, next: 2 }), CONTROLS)
    expect(rowStarting(host, 'i2:'), 'precondition: the rows those pcs name on the module drawn').toBeDefined()
    expect(host.querySelector(MARKS), 'the new program’s pcs name none of the held rows').toBeNull()
    pane.setAnswer({ ir: NEXT })
    pane.render(frameOf({ step: 2, pc: 1, next: 2 }), CONTROLS)
    expect(rowStarting(host, 'i2:')?.classList.contains('is-linked')).toBe(true)
    expect(rowStarting(host, 'i2:')?.classList.contains('is-focus')).toBe(true)
    const pinned = [...host.querySelectorAll<HTMLElement>('.clif-row.is-linked')].map(
      (r) => cellOf(r).textContent ?? '',
    )
    expect(
      pinned.every((t) => t.startsWith('i2:') || t.includes('%r2,')),
      'pc 2’s rows alone',
    ).toBe(true)
  })

  it('drops the pin as its module is held, so the new module is not marked with it', () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    pane.setLink([1], false)
    expect(rowStarting(host, 'i1:')?.classList.contains('is-linked'), 'precondition: pinned').toBe(true)
    pane.setAnswer({ held: MODULE })
    pane.setAnswer({ ir: NEXT })
    expect(rowStarting(host, 'i1:'), 'precondition: pc 1’s block drawn').toBeDefined()
    expect(host.querySelector('.clif-row.is-linked')).toBeNull()
  })

  it('does not scroll a held module to a pin made while its view was off the page', () => {
    // THE MECHANISM, on a view that holds nothing: a pin's scroll waits for the view to be drawn on the page.
    const control = mount()
    control.pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    control.host.remove()
    control.pane.setLink([3], true)
    document.body.append(control.host)
    control.pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(inView(control.host, rowStarting(control.host, 'i3:')), 'precondition: scrolled to the pin once shown').toBe(
      true,
    )
    const { host, pane } = mount()
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    host.remove()
    pane.setLink([3], true)
    pane.setAnswer({ held: MODULE })
    document.body.append(host)
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(held(host)).toBe(true)
    expect(rowStarting(host, 'i0:'), 'precondition: the held rows drawn').toBeDefined()
    expect(rowStarting(host, 'i3:'), 'the old pin’s block not scrolled to').toBeUndefined()
  })

  it('stays where a pin scrolled it as its module is held, rather than following the old run back', () => {
    const { host, pane } = mount()
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(rowStarting(host, 'i3:'), 'precondition: pc 3’s block off the page').toBeUndefined()
    pane.setLink([3], true)
    const top = listing(host).scrollTop
    expect(inView(host, rowStarting(host, 'i3:')), 'precondition: scrolled to the pin').toBe(true)
    // AN EDIT CLEARS THE PIN, NOT ITS SCROLL, which holds until the run moves.
    pane.setLink([], false)
    expect(listing(host).scrollTop, 'precondition: the scroll held').toBe(top)
    pane.setAnswer({ held: MODULE })
    expect(listing(host).scrollTop, 'not followed back to the old run’s block').toBe(top)
    expect(inView(host, rowStarting(host, 'i3:'))).toBe(true)
  })

  it('clears the pin on a press of a held row, as on a row with no pc: a pc’s row pins nothing', async () => {
    const linkInstr = vi.fn()
    const { host, pane } = mount(inertEvents({ linkInstr }))
    pane.render(frameOf({ step: 1, pc: 0, next: 1 }), CONTROLS)
    pane.setAnswer({ held: MODULE })
    await userEvent.click(rowStarting(host, 'i1:') as HTMLElement)
    expect(linkInstr, 'pc 1 names another line of the new program').toHaveBeenLastCalledWith(null)
    await userEvent.click(rowStarting(host, '  br i1 %trip') as HTMLElement)
    expect(linkInstr).toHaveBeenLastCalledWith(null)
    expect(linkInstr).toHaveBeenCalledTimes(2)
    pane.setAnswer({ ir: NEXT })
    await userEvent.click(rowStarting(host, 'i1:') as HTMLElement)
    expect(linkInstr, 'precondition: the new module’s row pins its pc').toHaveBeenLastCalledWith(1)
  })

  it('lists a held module in a view built during the hold, dimmed and busy, and marks nothing on it', () => {
    const { host, pane } = mount(inertEvents(), { held: MODULE })
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(held(host)).toBe(true)
    expect(opacity(host)).toBe('0.95')
    expect(words(host)?.textContent).toBe(LLVM_COPY.writing)
    expect(inView(host, rowStarting(host, '; ModuleID')), 'its first line, unscrolled').toBe(true)
    expect(rowStarting(host, 'i0:'), 'precondition: a row step 0 would mark on the module unheld').toBeDefined()
    expect(host.querySelector(MARKS)).toBeNull()
  })

  it('lets a held module go for no module, as a program that does not compile leaves none', () => {
    const { host, pane } = mount(inertEvents(), { held: MODULE })
    pane.render(frameOf({ step: 0, pc: 0, next: 0 }), CONTROLS)
    expect(rows(host).length, 'precondition: held rows drawn').toBeGreaterThan(0)
    pane.setAnswer(null)
    expect(rows(host)).toEqual([])
    expect(listing(host).hasAttribute('aria-busy')).toBe(false)
    expect(listing(host).dataset.held).toBeUndefined()
    expect(words(host)).toBeNull()
  })
})
