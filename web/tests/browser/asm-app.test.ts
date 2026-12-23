import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { DEBOUNCE_MS } from '../../src/compile'
import { legOfKey } from '../../src/flag-keys'
import { n } from '../../src/format'
import { CASE_MS, FACT, LIST_DECLINED, LOOP, SUM_TO } from './asm-fixture'
import { hearSessionWorkers, repliesOf, requestsOf, sleep, viewRequestsOf } from './clif-fixture'
import {
  compile,
  frames,
  host,
  menuOf,
  moreOf,
  SHELL,
  segments,
  startDropped,
  stateIdle,
  stepOfLine,
  toggle,
  until,
} from './harness'
import { dropStart, userPickWorkspace, viewKey } from './user-event-fixture'

/**
 * End-to-end browser verification of the `asm` pane wired into the full app: opening via `Ctrl+. 7`,
 * single-stepping mapped/unmapped x86-64 rows and atomic `rt_tick` calls, running to halt with readout strip &
 * inspector updates, list heap/register result marks, scrubbing/rewinding on `LOOP`, in-place `AT&T | Intel` + bytes
 * toggles, and declined/uncompiled notices.
 */

const LIST_PROGRAM = 'let _dead = [99]; [[1, 2], [3]]'

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView

const asm = () => host('asm-0') as HTMLElement
const rxm = () => host('rxm-0') as HTMLElement
const stepOf = (pane: HTMLElement) => pane.querySelector('.step')?.textContent ?? ''
const control = (pane: HTMLElement, label: string) =>
  [...pane.querySelectorAll<HTMLButtonElement>('.controls button')].find((b) => b.textContent === label)
const button = (pane: HTMLElement, name: string) =>
  pane.querySelector<HTMLButtonElement>(`.controls button[aria-label="${name}"]`) as HTMLButtonElement
const toEnd = (pane: HTMLElement) =>
  pane.querySelector<HTMLButtonElement>('.controls button.to-newest') as HTMLButtonElement
const listingBox = (pane: HTMLElement) => pane.querySelector<HTMLElement>('.asm-listing') as HTMLElement
const rowAt = (pane: HTMLElement, row: number) =>
  pane.querySelector<HTMLElement>(`.asm-row[aria-rowindex="${row + 1}"]`)
const nextRow = (pane: HTMLElement) => pane.querySelector<HTMLElement>('.asm-row.is-next')
const notice = (pane: HTMLElement) => pane.querySelector<HTMLElement>('p.asm-notice')

function rowInView(pane: HTMLElement, row: number): boolean {
  const el = rowAt(pane, row)
  if (el === null) return false
  const r = el.getBoundingClientRect()
  const box = listingBox(pane).getBoundingClientRect()
  return r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5
}

function inspectorRows(): [string, string][] {
  return [...document.querySelectorAll<HTMLElement>('#results .row')].map((row) => [
    row.querySelector('.row-label')?.textContent ?? '',
    row.querySelector('.row-value')?.textContent ?? '',
  ])
}

beforeAll(async () => {
  ear = hearSessionWorkers()
  await page.viewport(1280, 1400)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(stateIdle, 'initial compile to finish')
  await compile(view, SUM_TO)
}, CASE_MS)

afterAll(() => {
  ear.restore()
})

describe('asm view end-to-end in the app', () => {
  it('opens with Ctrl+. 7 and sets toggle aria-pressed', async () => {
    expect(toggle('asm').getAttribute('aria-pressed'), 'precondition: asm closed').toBe('false')
    expect(host('asm-0'), 'precondition: no asm-0 host yet').toBeNull()

    await viewKey('7')
    await until(() => host('asm-0') !== null && /^step 0 of \d+$/.test(stepOf(asm())), 'asm-0 to open and record')

    expect(toggle('asm').getAttribute('aria-pressed')).toBe('true')
    expect(asm().dataset.kind).toBe('asm')
    expect(notice(asm())).toBeNull()
  })

  it(
    'steps x86-64 rows through mapped multi-instruction pcs, unmapped prologue/epilogue, rt_tick calls, and halts at ⏭',
    async () => {
      const editorClaimSelector = '.cm-editor .is-focus-exact, .cm-editor .is-focus-within'
      const editorFocusSelector = `${editorClaimSelector}, .cm-editor .is-focus-coincident`

      // Step λ onto a mapped source span first so the editor focus selector is proven non-vacuous before closing λ.
      const lam = host('lambda-0') as HTMLElement
      expect(lam).not.toBeNull()
      for (let i = 0; i < 10 && document.querySelectorAll(editorClaimSelector).length === 0; i += 1) {
        await userEvent.click(control(lam, '▶') as HTMLButtonElement)
        await frames()
      }
      expect(document.querySelectorAll(editorClaimSelector).length, 'live λ focus matches editor').toBeGreaterThan(0)

      // Close λ so no other pane drives a focus class in the source editor while verifying unmapped rows.
      await viewKey('2')
      expect(host('lambda-0')).toBeNull()

      // Step 0 starts on an unmapped prologue instruction with zero focus marks.
      expect(stepOf(asm())).toMatch(/^step 0 of \d+$/)
      const startRow = nextRow(asm()) as HTMLElement
      expect(startRow.hasAttribute('data-unmapped')).toBe(true)
      expect(startRow.querySelector('.rxm-pc')?.textContent ?? '').toBe('')
      expect(asm().querySelectorAll('.asm-row.is-focus')).toHaveLength(0)
      expect(document.querySelectorAll(editorFocusSelector)).toHaveLength(0)

      const pcSteps = new Map<string, number>()
      let sawSharedPc = false
      let sawRtTick = false
      let sawUnmappedInsideRun = false
      let focusEnabled = false
      let currentStep = 0

      // Walk step by step until we observe multi-instruction pcs, unmapped prologue clearing focus, and an rt_tick call.
      for (let i = 0; i < 80 && (!sawSharedPc || !sawRtTick || !sawUnmappedInsideRun); i += 1) {
        const curNext = nextRow(asm())
        const cellText = curNext?.querySelector('.asm-cell')?.textContent ?? ''
        const callee = curNext?.querySelector('.mc-callee')?.textContent ?? ''
        const isRtTickCall = cellText.includes('callq') && callee.includes('rt_tick')
        const prevRegText = [...asm().querySelectorAll<HTMLElement>('.rxm-register')].map((r) => r.textContent ?? '')

        await userEvent.click(control(asm(), '▶') as HTMLButtonElement)
        currentStep += 1
        await until(() => stepOfLine(stepOf(asm())) === currentStep, `step ${currentStep}`)

        if (isRtTickCall) {
          const rtEl = asm().querySelector<HTMLElement>('.asm-rt-note')
          expect(rtEl?.textContent, 'atomic rt_tick call note shown').toBe('rt_tick() → 0')
          expect(rtEl?.title, 'rt_tick note gloss mentions redextape-native-rt').toContain('redextape-native-rt')
          const nextRegText = [...asm().querySelectorAll<HTMLElement>('.rxm-register')].map((r) => r.textContent ?? '')
          expect(nextRegText).not.toEqual(prevRegText)
          sawRtTick = true
        }

        const nextAfter = nextRow(asm())
        const pc = nextAfter?.querySelector('.rxm-pc')?.textContent ?? ''
        if (pc !== '') {
          if (!focusEnabled) {
            // Construct highlight is off by default; turn it on via the ⋯ menu once on a mapped row to verify live toggle.
            expect(asm().querySelectorAll('.asm-row.is-focus')).toHaveLength(0)
            const more = asm().querySelector<HTMLButtonElement>('.view-more') as HTMLButtonElement
            await userEvent.click(more)
            const menu = document.getElementById(more.getAttribute('aria-controls') ?? '') as HTMLElement
            await userEvent.click(menu.querySelector<HTMLButtonElement>('button.asm-focus') as HTMLButtonElement)
            await userEvent.keyboard('{Escape}')
            focusEnabled = true
          }
          expect(asm().querySelectorAll('.asm-row.is-focus').length, `mapped ${pc} marks focus rows`).toBeGreaterThan(0)
          const count = (pcSteps.get(pc) ?? 0) + 1
          pcSteps.set(pc, count)
          if (count >= 2) sawSharedPc = true
        } else {
          expect(asm().querySelectorAll('.asm-row.is-focus')).toHaveLength(0)
          expect(document.querySelectorAll(editorFocusSelector)).toHaveLength(0)
          sawUnmappedInsideRun = true
        }
      }

      expect(sawSharedPc, 'multiple CPU instructions shared one rxm pc').toBe(true)
      expect(sawRtTick, 'stepped through an atomic rt_tick call').toBe(true)
      expect(sawUnmappedInsideRun, 'unmapped prologue row cleared focus during run').toBe(true)

      // Run to halt via ⏭: clears .is-next and [aria-current], and puts step at N of N.
      await userEvent.click(toEnd(asm()))
      await until(() => /^step (\d+) of \1$/.test(stepOf(asm())), 'asm to reach halt')
      const total = stepOfLine(stepOf(asm()))
      expect(nextRow(asm())).toBeNull()
      expect(asm().querySelector('.asm-row[aria-current]')).toBeNull()

      // Stepping back one frame lands on the final `retq` row; seeking to 0 takes it out of view, then ⏭ scrolls back.
      await userEvent.click(button(asm(), 'one step back'))
      await until(() => stepOfLine(stepOf(asm())) === total - 1, 'step back onto retq')
      const epilogue = nextRow(asm()) as HTMLElement
      expect(epilogue.textContent).toContain('retq')
      const retRow = Number(epilogue.getAttribute('aria-rowindex')) - 1

      await userEvent.click(button(asm(), 'back to step 0'))
      await until(() => stepOfLine(stepOf(asm())) === 0, 'rewind to step 0 while keeping follow active')
      expect(rowInView(asm(), retRow), 'final retq row is off-screen at step 0').toBe(false)
      await userEvent.click(toEnd(asm()))
      await until(() => stepOfLine(stepOf(asm())) === total, 'return to halt')
      await until(() => rowInView(asm(), retRow), 'final retq row scrolled into view at halt')

      // Reopen λ so later tests match the workspace with toggles intact and editor focus marks return.
      await viewKey('2')
      await until(() => host('lambda-0') !== null, 'lambda reopened')
      await until(() => document.querySelectorAll(editorClaimSelector).length > 0, 'editor focus mark restored')

      // Readout strip and inspector both show asm value & instruction count.
      await until(() => segments().some((s) => s.startsWith('asm 15')), 'asm segment in readout strip')
      expect(segments()).toContain(`asm 15 · ${n(total)} instructions`)

      await userPickWorkspace('[data-switch="readout"][data-value="inspector"]')
      await until(() => inspectorRows().some(([label]) => label === 'asm value'), 'inspector rows drawn')
      expect(inspectorRows()).toContainEqual(['asm steps', `${n(total)} instructions`])
      expect(inspectorRows()).toContainEqual(['asm value', '15'])
      await userPickWorkspace('[data-switch="readout"][data-value="strip"]')
      await until(() => document.querySelectorAll('#results .segment').length > 0, 'strip restored')
    },
    CASE_MS,
  )

  it(
    'updates AT&T | Intel and machine code bytes in the ⋯ menu without posting compile or asm requests',
    async () => {
      // Find an instruction in sum-to whose AT&T and Intel spellings differ (e.g. a push/mov/call).
      const before = [...asm().querySelectorAll<HTMLElement>('.asm-row')].find(
        (r) => !r.classList.contains('is-label') && (r.querySelector('.asm-cell')?.textContent?.includes('%') ?? false),
      )
      expect(before, 'precondition: AT&T row with register sigil % visible').toBeDefined()
      const idx = Number(before?.getAttribute('aria-rowindex')) - 1

      const mark = ear.heard.length
      const intel = asm().querySelector<HTMLButtonElement>(
        '.asm-syntax-switch [role="radio"][data-value="intel"]',
      ) as HTMLButtonElement
      const att = asm().querySelector<HTMLButtonElement>(
        '.asm-syntax-switch [role="radio"][data-value="att"]',
      ) as HTMLButtonElement

      await userEvent.click(intel)
      await until(
        () => !(rowAt(asm(), idx)?.querySelector('.asm-cell')?.textContent ?? '').includes('%'),
        'Intel syntax removes % register sigils in place',
      )

      await userEvent.click(moreOf(asm()))
      const menu = menuOf(moreOf(asm()))
      const bytes = menu.querySelector<HTMLButtonElement>('button.asm-bytes') as HTMLButtonElement
      await userEvent.click(bytes)
      await until(() => asm().querySelector('.asm-row .mc-bytes') !== null, 'machine code bytes shown in rows')
      await userEvent.click(bytes)
      await until(() => asm().querySelector('.asm-row .mc-bytes') === null, 'machine code bytes hidden')
      moreOf(asm()).click()

      await userEvent.click(att)
      await frames()

      await sleep(DEBOUNCE_MS + 50)
      expect(requestsOf(ear.heard.slice(mark), 'compile')).toEqual([])
      expect(viewRequestsOf(ear.heard.slice(mark), 'asm')).toEqual([])
    },
    CASE_MS,
  )

  it(
    'marks rax and reachable list heap cells at halt, leaving dead cells unmarked, and clears marks on ◀',
    async () => {
      await compile(view, LIST_PROGRAM)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())), 'list program asm recorded')

      await userEvent.click(toEnd(asm()))
      await until(() => /^step (\d+) of \1$/.test(stepOf(asm())), 'list program at halt')
      await until(() => segments().some((s) => s.startsWith('asm [[1, 2], [3]]')), 'list result in readout')

      const regs = [...asm().querySelectorAll<HTMLElement>('.rxm-register')]
      expect(regs[0]?.querySelector('dt')?.textContent).toBe('rax')
      expect(regs[0]?.classList.contains('is-result')).toBe(true)
      expect(regs[0]?.querySelector('.result-word')?.textContent).toBe('result')

      const heapCells = [...asm().querySelectorAll<HTMLElement>('.rxm-heap .rxm-cell-line')]
      const markedHeap = heapCells.filter((el) => el.classList.contains('is-result'))
      // [[1, 2], [3]] spans 5 cons cells while _dead = [99] stays unreferenced in the heap.
      expect(markedHeap).toHaveLength(5)
      expect(heapCells.length, 'dead cell is also rendered but unmarked').toBeGreaterThan(markedHeap.length)

      await userEvent.click(button(asm(), 'one step back'))
      await until(() => !/^step (\d+) of \1$/.test(stepOf(asm())), 'stepped back off halt')
      expect(asm().querySelectorAll('.is-result')).toHaveLength(0)
      expect(asm().querySelectorAll('.result-word')).toHaveLength(0)
    },
    CASE_MS,
  )

  it(
    'seeks back to step 0 with ↺ when step 0 is kept and posts rewind when LOOP evicts step 0',
    async () => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())), 'fact recorded')
      await userEvent.click(button(asm(), 'one step forward'))
      await userEvent.click(button(asm(), 'one step forward'))
      await until(() => stepOfLine(stepOf(asm())) === 2, 'fact stepped to step 2')

      const beforeSeek = ear.heard.length
      await userEvent.click(button(asm(), 'back to step 0'))
      await until(() => stepOfLine(stepOf(asm())) === 0, '↺ seeks back to step 0')
      expect(requestsOf(ear.heard.slice(beforeSeek), 'rewind')).toEqual([])

      await compile(view, LOOP)
      await until(
        () => /^step 0\b/.test(stepOf(asm())) && segments().some((s) => s.startsWith('asm ')),
        'LOOP first fill',
      )
      await dropStart(asm(), () => startDropped(ear.heard, 'asm'))

      const mark = ear.heard.length
      await userEvent.click(button(asm(), 'back to step 0'))
      await until(
        () => requestsOf(ear.heard.slice(mark), 'rewind').some((r) => legOfKey(r.key) === 'asm'),
        'asm rewind posted',
      )
      await until(
        () =>
          repliesOf(ear.heard.slice(mark), 'frames').some(
            (r) => r.leg === 'asm' && r.frames.some((f) => f.step === 0),
          ) && /^step 0\b/.test(stepOf(asm())),
        'rewound asm leg lands back at step 0',
      )
    },
    CASE_MS,
  )

  it(
    'shows declined reason when rxm declines a program and not compiled on syntax error',
    async () => {
      await compile(view, LIST_DECLINED)
      await until(
        () => (notice(asm())?.textContent ?? '').startsWith('No machine code for this program: '),
        'declined notice',
      )
      const reason = stepOf(rxm())
      expect(reason, 'rxm reports decline reason').not.toMatch(/^step |^$/)
      expect(notice(asm())?.textContent).toBe(`No machine code for this program: ${reason}`)
      expect(asm().querySelectorAll('.asm-row')).toHaveLength(0)

      await compile(view, 'let x = ;')
      await until(() => stepOf(asm()) === 'not compiled', 'not compiled on syntax error')
      expect(notice(asm())).toBeNull()
    },
    CASE_MS,
  )
})
