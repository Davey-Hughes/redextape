import { computeAccessibleDescription } from 'dom-accessibility-api'
import { describe, expect, it, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { LlvmPane } from '../../src/llvm-pane'
import { LLVM_COPY } from '../../src/llvm-view'
import type { PaneEvents } from '../../src/pane-chrome'
import type { LlvmCompiled } from '../../src/protocol'
import type { LlvmLine, LlvmListing, LlvmState } from '../../src/types'
import type { LlvmDisplay } from '../../src/workspace'
import { LLVM_PROGRAM, llvmFrame } from '../node/llvm-frames'
import { controlState, inertEvents, menuOf, moreOf, pick, scrollHeldAt, until } from './harness'

/**
 * The llvm view on its own, built as `rxm-pane.test.ts` builds an rxm view: a host sized by hand, the pane's events
 * stubbed, a module written here and frames written by hand in `LlvmState`'s shape.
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

const COMPILED: LlvmCompiled = {
  program: { ...LLVM_PROGRAM, listing: MODULE, setups: [{ first: 2, last: 3 }] },
}

/** The module's line that starts `text`. */
const lineAt = (text: string): number => MODULE.lines.findIndex((l) => l.text.startsWith(text))
/** The frame at which the line that starts `text` is about to run. */
const about = (text: string, step = 1): LlvmState => {
  const at = lineAt(text)
  return llvmFrame({ step, at, next: at, pc: MODULE.lines[at]?.pc ?? null })
}

/**
 * A view in a host 400 pixels tall, attached to the page, shown `program`: `MODULE` unless a case says otherwise, and
 * as `display` stored it.
 */
function mount(on: PaneEvents = inertEvents(), program: LlvmCompiled | null = COMPILED, display?: LlvmDisplay) {
  const host = document.createElement('section')
  host.className = 'pane'
  host.dataset.kind = 'llvm'
  host.style.height = '400px'
  host.style.width = '800px'
  document.body.append(host)
  const pane = new LlvmPane(host, on, {}, {}, display)
  pane.setProgram(program)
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
  const top = Math.max(0, height * lineAt(text) - above)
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

  it('names a block’s row by its label without its colon, and an instruction’s by its opcode only while it is next', async () => {
    const { host, pane } = mount()
    const named = (text: string) =>
      [...(rowStarting(host, text) as HTMLElement).querySelectorAll('.row-name')].map((n) => n.textContent)
    expect(named('define i64')).toEqual([])
    pane.render(about('  br i1 %trip'), CONTROLS)
    expect(named('i1:')).toEqual(['i1'])
    expect(named('  br i1 %trip')).toEqual(['br'])
    expect(named('  store i64 3, ptr %r1'), 'an instruction not about to run').toEqual([])
    pane.render(about('  store i64 3, ptr %r1', 2), CONTROLS)
    expect(named('  br i1 %trip'), 'once the run moves off it').toEqual([])
    await scrollToLine(host, 'cont:')
    expect(named('cont:')).toEqual(['cont'])
  })

  it('marks the one line about to run, fills its opcode and keeps it in view', () => {
    const { host, pane } = mount()
    expect(rowStarting(host, '  br i1 %trip'), 'precondition: the line out of view').toBeUndefined()
    pane.render(about('  br i1 %trip'), CONTROLS)
    const row = rowStarting(host, '  br i1 %trip') as HTMLElement
    expect([...host.querySelectorAll('.clif-row.is-next')]).toEqual([row])
    expect([...host.querySelectorAll('.clif-row[aria-current]')]).toEqual([row])
    expect(row.getAttribute('aria-current')).toBe('step')
    expect(getComputedStyle(cellOf(row), '::before').content).toBe('"runs next"')
    const plain = getComputedStyle(rowStarting(host, 'i1:') as HTMLElement).backgroundColor
    expect(getComputedStyle(row).backgroundColor, 'tinted').not.toBe(plain)
    const opcode = row.querySelector('.row-name') as HTMLElement
    expect(getComputedStyle(opcode).backgroundColor, 'the opcode filled').not.toBe('rgba(0, 0, 0, 0)')
    expect(inView(host, row)).toBe(true)
  })

  it('once the run has ended marks nothing and keeps the line it stopped on in view', () => {
    const { host, pane } = mount()
    pane.render(about('i0:', 0), CONTROLS)
    expect(inView(host, rowStarting(host, '  ret i64 1')), 'precondition: the halt out of view at step 0').toBe(false)
    pane.render({ ...about('  ret i64 1', 9), next: null }, CONTROLS)
    expect(inView(host, rowStarting(host, '  ret i64 1')), 'the halt in view at the end').toBe(true)
    expect(host.querySelector('.clif-row.is-next')).toBeNull()
    expect(host.querySelector('.clif-row[aria-current]')).toBeNull()
    expect(host.querySelector('.clif-cell[data-marks]')).toBeNull()
  })

  it('marks a new module’s rows at the first frame after it, and says nothing over them', () => {
    const { host, pane } = mount()
    pane.render(about('i1:'), CONTROLS)
    pane.setProgram(null)
    expect(rows(host)).toEqual([])
    pane.setProgram(COMPILED)
    expect(host.querySelector('.clif-row.is-next'), 'the old run’s line is not the new module’s').toBeNull()
    pane.render(about('i1:'), CONTROLS)
    expect(rowStarting(host, 'i1:')?.classList.contains('is-next')).toBe(true)
    expect(host.querySelector('p.clif-notice')).toBeNull()
  })

  it('stops following on a press of its follow toggle or a scroll away, follows again on a second press, and has nothing to follow with no module', async () => {
    const { host, pane } = mount()
    pane.render(about('i1:'), CONTROLS)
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
    pane.render(about('i3:', 2), CONTROLS)
    expect(rowStarting(host, 'i3:'), 'held: the step does not scroll to i3').toBeUndefined()
    await userEvent.click(toggle)
    expect(toggle.getAttribute('aria-pressed'), 'followed again').toBe('true')
    await until(() => inView(host, rowStarting(host, 'i3:')), 'i3 in view once followed again')
    listing(host).scrollTop = 0
    await until(() => toggle.getAttribute('aria-pressed') === 'false', 'a scroll away to stop following')
    pane.render(about('i3:', 3), CONTROLS)
    expect(rowStarting(host, 'i3:'), 'held after a scroll away').toBeUndefined()
    pane.setProgram(null)
    expect(toggle.disabled, 'no module: nothing to follow').toBe(true)
    expect(toggle.title).toBe('nothing to follow')
  })
})

/**
 * A function whose setup is taller than the listing's box, stepped as one step or an instruction at a time: the view's
 * own setting, *step through setup* in its `⋯`.
 */
describe('the llvm view’s setup', () => {
  const SLOTS = Array.from({ length: 30 }, (_, i) => `%r${i}`)
  const lines = [
    line('define i64 @"$main"(ptr %0) {'),
    line('prologue:'),
    ...SLOTS.flatMap((r) => [line(`  ${r} = alloca i64, align 8`), line(`  store i64 0, ptr ${r}, align 8`)]),
    line('  br label %i0'),
    line(''),
    line('i0:                                               ; preds = %prologue', 0),
    ...body(0, 40),
    line('}'),
  ]
  const at = (text: string) => lines.findIndex((l) => l.text.startsWith(text))
  const setup = { first: at('prologue:'), last: at('  br label %i0') }
  const program: LlvmCompiled = {
    program: {
      listing: { functions: [{ name: '"$main"', label: '$main', first_line: 0 }], lines },
      setups: [setup],
      temps_room: 0,
    },
  }
  /** The frame `steps` instructions into the setup. */
  const into = (steps: number, over: Partial<LlvmState> = {}): LlvmState => {
    const next = setup.first + 1 + steps
    return llvmFrame({ step: steps, at: next, next, pc: null, in_setup: steps > 0, ...over })
  }
  const text = (r: HTMLElement) => cellOf(r).textContent ?? ''
  const groundOf = (r: HTMLElement) => getComputedStyle(r).backgroundColor
  /** Whether each row drawn is a line of the setup, and its ground. */
  const grounds = (host: HTMLElement) =>
    rows(host).map((r) => {
      const n = Number(r.getAttribute('aria-rowindex')) - 1
      return { inside: setup.first <= n && n <= setup.last, ground: groundOf(r) }
    })
  const next = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.clif-row.is-next')]

  it.each([
    ['at its first instruction', 0],
    ['inside it, where a link or another view put the run', 45],
  ])('taken as one step is marked whole %s, its label the row that runs next', (_, steps) => {
    const { host, pane } = mount(inertEvents(), program)
    pane.render(into(steps), CONTROLS)
    expect(next(host).map(text)).toEqual(['prologue:'])
    const [label] = next(host) as [HTMLElement]
    expect([...host.querySelectorAll('.clif-row[aria-current]')]).toEqual([label])
    expect(label.getAttribute('aria-current')).toBe('step')
    expect(getComputedStyle(cellOf(label), '::before').content).toBe('"runs next"')
    const name = label.querySelector('.row-name') as HTMLElement
    expect(name.textContent).toBe('prologue')
    expect(getComputedStyle(name).backgroundColor, 'the name filled').not.toBe('rgba(0, 0, 0, 0)')
    const drawn = grounds(host)
    expect(drawn.filter((r) => r.inside).length, 'precondition: many of its lines drawn').toBeGreaterThan(5)
    expect(drawn.filter((r) => !r.inside).length, 'precondition: and one that is not').toBeGreaterThan(0)
    for (const { inside, ground } of drawn) expect(ground === groundOf(label), `tinted, in it: ${inside}`).toBe(inside)
    const marked = rows(host).filter((r) => r !== label && r.querySelector('.row-name') !== null)
    expect(marked.map(text), 'no opcode marked').toEqual([])
    expect(inView(host, label), 'its start in view').toBe(true)
  })

  it('taken an instruction at a time marks the one line, inside it too', () => {
    const { host, pane } = mount(inertEvents(), program, { stepSetup: true })
    for (const [steps, line, opcode] of [
      [0, '  %r0 = alloca i64, align 8', 'alloca'],
      [45, '  store i64 0, ptr %r22, align 8', 'store'],
    ] as const) {
      pane.render(into(steps), CONTROLS)
      expect(next(host).map(text)).toEqual([line])
      const [row] = next(host) as [HTMLElement]
      expect(row.querySelector('.row-name')?.textContent).toBe(opcode)
      expect(rows(host).filter((r) => groundOf(r) === groundOf(row))).toEqual([row])
      expect(inView(host, row)).toBe(true)
    }
  })

  it('marks one line once the run is past it, and nothing at a run that ends in it', () => {
    const { host, pane } = mount(inertEvents(), program)
    const line = at('  store i64 3, ptr %r0,')
    pane.render(llvmFrame({ step: 65, at: line, next: line }), CONTROLS)
    expect(next(host).map(text)).toEqual(['  store i64 3, ptr %r0, align 8'])
    const [row] = next(host) as [HTMLElement]
    expect(rows(host).filter((r) => groundOf(r) === groundOf(row))).toEqual([row])
    pane.render(into(45, { next: null }), CONTROLS)
    expect(next(host)).toEqual([])
    expect(new Set(rows(host).map(groundOf)).size, 'no row tinted').toBe(1)
    expect(inView(host, rowStarting(host, '  store i64 0, ptr %r22,'))).toBe(true)
  })

  it('is taken as one step until its menu item is checked, which marks the frame shown anew and is reported', async () => {
    const llvmDisplay = vi.fn()
    const { host, pane } = mount(inertEvents({ llvmDisplay }), program)
    pane.render(into(45), CONTROLS)
    const item = () => menuOf(moreOf(host)).querySelector('button.llvm-step-setup') as HTMLElement
    expect(item().querySelector('.view-menu-label')?.textContent).toBe('step through setup')
    expect(item().getAttribute('aria-checked')).toBe('false')
    expect(next(host).map(text)).toEqual(['prologue:'])
    await pick(host, 'llvm-step-setup')
    expect(item().getAttribute('aria-checked')).toBe('true')
    expect(llvmDisplay.mock.calls).toEqual([[{ stepSetup: true }]])
    expect(next(host).map(text)).toEqual(['  store i64 0, ptr %r22, align 8'])
    await userEvent.click(item())
    expect(llvmDisplay).toHaveBeenLastCalledWith({ stepSetup: false })
    expect(next(host).map(text)).toEqual(['prologue:'])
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

  it('says that a step is one instruction, as the listing toggle’s description and tooltip', () => {
    const { host } = mount()
    const toggle = toggleOf(host)
    toggle.focus()
    expect(document.activeElement, 'precondition: the toggle takes the focus').toBe(toggle)
    expect(toggle.tabIndex, 'precondition: the toggle is on the Tab path').toBe(0)
    expect(said(host)).toBe(LLVM_COPY.steps)
    expect(toggle.title, 'read by the pointer too').toBe(LLVM_COPY.steps)
    const note = document.getElementById(toggle.getAttribute('aria-describedby') ?? '') as HTMLElement
    expect(note.hidden, 'not drawn, and so no stop in the Tab order').toBe(true)
    expect(note.querySelector('a, button, input, select, textarea, [tabindex]'), 'nothing in it to focus').toBeNull()
  })

  it('says it with no module, a module, a refusal and the listing closed', async () => {
    const { host, pane } = mount(inertEvents({ llvmLoad: { state: () => 'loading', retry: () => {} } }))
    pane.render(about('i1:'), CONTROLS)
    expect(said(host), 'a module').toBe(LLVM_COPY.steps)
    pane.setProgram(null)
    expect(host.querySelector('p.clif-notice')?.textContent, 'precondition: a notice instead of lines').toBe(
      LLVM_COPY.loading,
    )
    expect(said(host), 'no module').toBe(LLVM_COPY.steps)
    pane.setProgram({ error: 'no reason', trapped: null })
    expect(said(host), 'a refusal').toBe(LLVM_COPY.steps)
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
    pane.render(about('i1:'), CONTROLS)
    pane.setLink([1], false)
    expect(rowStarting(host, 'i1:')?.classList.contains('is-linked')).toBe(true)
    expect(rowStarting(host, '  store i64 0, ptr %r1')?.classList.contains('is-linked')).toBe(true)
    expect(rowStarting(host, '  br i1 %trip')?.classList.contains('is-linked')).toBe(true)
    expect(rowStarting(host, 'i2:')?.classList.contains('is-linked'), 'another pc’s row').toBe(false)
    await scrollToLine(host, 'cont:')
    pane.render(about('i1:'), CONTROLS)
    expect(rowStarting(host, 'cont:')?.classList.contains('is-linked'), 'the cont row').toBe(true)
    expect(rowStarting(host, 'exit:')?.classList.contains('is-linked'), 'a row with no pc').toBe(false)
  })

  it('scrolls to a pin made elsewhere', () => {
    const { host, pane } = mount()
    pane.render(about('i0:', 0), CONTROLS)
    expect(rowStarting(host, 'i3:'), 'precondition: the halt not drawn').toBeUndefined()
    pane.setLink([3], true)
    expect(inView(host, rowStarting(host, 'i3:'))).toBe(true)
  })

  it('marks the running focus’s rows', () => {
    const { host, pane } = mount()
    pane.setFocus([0])
    pane.render(about('i1:'), CONTROLS)
    pane.setFocus([1])
    pane.render(about('i1:'), CONTROLS)
    expect(rowStarting(host, 'i1:')?.classList.contains('is-focus')).toBe(true)
  })

  it('drops a pin when its program goes, so the next module is not marked with it', () => {
    const { host, pane } = mount()
    pane.render(about('i1:'), CONTROLS)
    pane.setLink([1], false)
    expect(rowStarting(host, 'i1:')?.classList.contains('is-linked'), 'precondition: pinned').toBe(true)
    pane.setProgram(null)
    pane.setProgram(COMPILED)
    expect(host.querySelector('.clif-row.is-linked')).toBeNull()
  })

  it('hands a pressed row’s pc to linkInstr, and null for a row with no pc', async () => {
    const linkInstr = vi.fn()
    const { host, pane } = mount(inertEvents({ linkInstr }))
    pane.render(about('i1:'), CONTROLS)
    await userEvent.click(rowStarting(host, 'i1:') as HTMLElement)
    expect(linkInstr).toHaveBeenLastCalledWith(1)
    await userEvent.click(rowStarting(host, '  br i1 %trip') as HTMLElement)
    expect(linkInstr).toHaveBeenLastCalledWith(1)
    await scrollToLine(host, 'prologue:')
    pane.render(about('i1:'), CONTROLS)
    await userEvent.click(rowStarting(host, 'prologue:') as HTMLElement)
    expect(linkInstr).toHaveBeenLastCalledWith(null)
    expect(linkInstr).toHaveBeenCalledTimes(3)
  })
})

/** What the view says instead of its lines, with the package's load stubbed. */
describe('the llvm notices', () => {
  const notice = (host: HTMLElement) => host.querySelector<HTMLElement>('p.clif-notice')
  const retry = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('button.llvm-retry')

  /** A view with no module whose package's load is `load()` and the leg's reason `reason()`. */
  function stubbed(load: () => 'loading' | 'ready' | 'failed', reason: () => string = () => '') {
    const retried = vi.fn()
    const on = inertEvents({ llvmLoad: { state: load, retry: retried }, legReason: reason })
    return { ...mount(on, null), retried }
  }

  it('says it loads, then that it writes, until its module comes', () => {
    let load: 'loading' | 'ready' = 'loading'
    const { host, pane } = stubbed(() => load)
    expect(notice(host)?.textContent).toBe(LLVM_COPY.loading)
    expect(notice(host)?.getAttribute('role'), 'read out as it changes').toBe('status')
    load = 'ready'
    pane.render(null, CONTROLS)
    expect(notice(host)?.textContent).toBe('Writing llvm…')
    pane.setProgram(COMPILED)
    expect(notice(host), 'a module says nothing').toBeNull()
    expect(rows(host).length).toBeGreaterThan(0)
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
    pane.render(null, CONTROLS)
    expect(retry(host)).toBeNull()
    expect(document.activeElement).toBe(host.querySelector('.panel[data-panel="listing"] .panel-toggle'))
  })

  it('says the writer’s refusal, a trap as it writes and one as it runs, each over the leg’s reason', () => {
    const { host, pane } = stubbed(
      () => 'ready',
      () => 'the leg cannot run',
    )
    expect(notice(host), 'the leg’s reason alone says nothing').toBeNull()
    pane.setProgram({ error: 'call to undefined label `missing`', trapped: null })
    expect(notice(host)?.textContent).toBe(LLVM_COPY.declined('call to undefined label `missing`'))
    pane.setProgram({ error: 'RuntimeError: unreachable', trapped: 'writing' })
    expect(notice(host)?.textContent).toBe('llvm could not be written: the package stopped with an error.')
    pane.setProgram(COMPILED)
    pane.setProgram({ error: 'unreachable', trapped: 'running' })
    expect(notice(host)?.textContent).toBe('The llvm run stopped: its package stopped with an error.')
    expect(rows(host), 'rows of a run that is gone').toHaveLength(0)
  })
})
