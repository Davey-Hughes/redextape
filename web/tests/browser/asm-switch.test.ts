import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, describe, expect, it, onTestFinished } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { encodings, fieldWidths } from '../../../pkg/redextape_wasm.js'
import { ASM_COPY } from '../../src/asm-view'
import { INTENT_MS } from '../../src/clif-intent'
import { DEBOUNCE_MS } from '../../src/compile'
import { defaultAsmKey, type LegKey } from '../../src/flag-keys'
import { ASM_ABSENT, type Listing, type McTarget, type RunReply } from '../../src/protocol'
import { decodeLink } from '../../src/share-link'
import { asmChunks, asmFillEnd, CASE_MS, FACT, LOOP, ofKind } from './asm-fixture'
import {
  compileAsm,
  compileClif,
  hearSessionWorkers,
  partOf,
  repliesOf,
  requestsOf,
  sleep,
  viewRequestsOf,
} from './clif-fixture'
import {
  barButton,
  barStep,
  barTitle,
  compile,
  everyFrame,
  frames,
  host,
  hosts,
  menuOf,
  moreOf,
  noticeText,
  resultsText,
  retype,
  SHELL,
  shareButton,
  shareLinkField,
  shareMenu,
  sourceLinked,
  stateIdle,
  stepBar,
  stepOfLine,
  toggle,
  until,
  watch,
} from './harness'
import { userPickWorkspace, userSplit, viewKey } from './user-event-fixture'

/**
 * End-to-end tests for `asm` header pickers (`clif | llvm`, `x86-64 | arm64`, `as built | optimized`),
 * D7 independence from `clif`, split-pane sync, hold-during-switch without flashing, `arm64` non-executable
 * disassembly mode, share-link round-trips, and persistence across remount.
 */

let ear: ReturnType<typeof hearSessionWorkers>
let view: EditorView
let mounts = 0

async function mount(): Promise<EditorView> {
  const spec = mounts === 0 ? '../../src/main' : `../../src/main?remount=${mounts}`
  mounts += 1
  document.body.innerHTML = SHELL
  const ready: EditorView = await (await import(/* @vite-ignore */ spec)).ready
  await until(stateIdle, 'initial compile settled')
  return ready
}

const asm = (leaf = 'asm-0') => host(leaf) as HTMLElement
const asmPanes = () => hosts().filter((el) => el.dataset.kind === 'asm')
const clif = () => host('clif-0') as HTMLElement
const stepOf = (pane: HTMLElement) => pane.querySelector('.step')?.textContent ?? ''
const notice = (pane: HTMLElement) => pane.querySelector<HTMLElement>('p.asm-notice')

const radio = (pane: HTMLElement, group: 'emitter' | 'target' | 'listing', value: string) =>
  pane.querySelector<HTMLButtonElement>(
    `.asm-pickers [role="radiogroup"][aria-label="${group}"] [data-value="${value}"]`,
  )

const checked = (pane: HTMLElement, group: 'emitter' | 'target' | 'listing', value: string) =>
  radio(pane, group, value)?.getAttribute('aria-checked')

const asReplies = (heard: typeof ear.heard) => heard.flatMap((h) => ('reply' in h ? [h.reply] : []))

const clifChoice = (listing: Listing) =>
  clif().querySelector<HTMLButtonElement>(`.view-actions [role="radiogroup"] button[data-value="${listing}"]`)

const keyOf = (listing: Listing) => defaultAsmKey({ emitter: 'clif', target: 'x86-64', listing })
const [AS_BUILT, OPTIMIZED] = [keyOf('as-built'), keyOf('optimized')]

/** The syntax switch's choice of `syntax`, on the listing's header. */
const syntaxChoice = (syntax: 'att' | 'intel') =>
  asm().querySelector<HTMLButtonElement>(
    `.asm-syntax-switch [role="radio"][data-value="${syntax}"]`,
  ) as HTMLButtonElement

/**
 * Hand the page the `result` the worker sends at another leg's end while a listing chosen is in its first fill: **IT
 * COUNTS NO RUN IN THAT FILL**, so of the asm runs it counts `on`'s alone, and none once the listing left has been
 * dropped. Made from the last one that counted an asm run, since no gesture can time that window.
 */
async function anotherLegsResult(on: Listing | null): Promise<void> {
  const last = repliesOf(ear.heard, 'result').findLast(counted)
  if (last === undefined) throw new Error('precondition: no result counted an asm run')
  const part = (of: Listing) => (of === on ? partOf(last.legs, 'asm') : ASM_ABSENT)
  ear.inject({ ...last, legs: { ...last.legs, [AS_BUILT]: part('as-built'), [OPTIMIZED]: part('optimized') } })
  await frames()
}

/** Whether `r` is a `result` that counts the asm stepper's steps. */
const counted = (r: RunReply): boolean => r.kind === 'result' && partOf(r.legs, 'asm').status.available

/**
 * Wait until the asm listing last asked for since `mark`, an index into what was heard, has recorded its first fill and a
 * `result` has counted it, then check that the view lists it. **HEARD, SINCE THE VIEW DOES NOT TELL**: from the choice
 * until the listing's first frames, the picker names it over the rows, step line and readout of the listing before.
 */
async function recorded(mark: number, what: string): Promise<void> {
  const replies = () => asReplies(ear.heard.slice(mark))
  const asked = () =>
    viewRequestsOf(ear.heard.slice(mark), 'asm')
      .filter((r) => r.kind === 'ensure-leg')
      .at(-1)
  const gen = requestsOf(ear.heard, 'compile').at(-1)?.gen
  await until(() => {
    const filled = asmFillEnd(replies(), asked()?.epoch ?? -1, gen, asked()?.key)
    return filled >= 0 && replies().slice(filled).some(counted)
  }, what)
  await frames()
  const listed = ofKind(replies(), 'asm-listing').find((r) => r.key === asked()?.key && r.epoch === asked()?.epoch)
  expect(asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount'), `${what}: its rows`).toBe(
    String(listed?.listing?.rows.length),
  )
  expect(stepOf(asm()), `${what}: its step line`).toMatch(/^step 0 of \d+$/)
}

async function shareDecoded(previous: string) {
  await userEvent.click(shareButton())
  await until(() => shareLinkField().value !== '' && shareLinkField().value !== previous, 'share link generated')
  const value = shareLinkField().value
  const decoded = await decodeLink(value.slice(value.indexOf('#')), encodings() as string[], fieldWidths() as number[])
  shareMenu().hidePopover()
  if (decoded.kind !== 'whole') throw new Error(`expected whole share link, got ${decoded.kind}`)
  return { value, fragment: value.slice(value.indexOf('#')), decoded }
}

beforeAll(async () => {
  ear = hearSessionWorkers()
  await page.viewport(1280, 1400)
  view = await mount()
  await compile(view, FACT)
  await viewKey('5')
  await viewKey('7')
  await until(
    () =>
      host('clif-0') !== null &&
      host('asm-0') !== null &&
      /^step 0 of \d+$/.test(stepOf(clif())) &&
      /^step 0 of \d+$/.test(stepOf(asm())),
    'clif-0 and asm-0 ready on FACT',
  )
}, CASE_MS)

/** **EVERY CASE ENDS ON X86-64 AS BUILT**, so one that fails over another listing does not fail the cases after it. */
afterEach(async () => {
  await ear.release()
  for (const pane of asmPanes()) {
    for (const [group, value] of [
      ['target', 'x86-64'],
      ['listing', 'as-built'],
    ] as const) {
      if (checked(pane, group, value) !== 'true') {
        await userEvent.click(radio(pane, group, value) as HTMLButtonElement)
      }
    }
  }
})

afterAll(() => {
  ear.restore()
})

describe('asm header pickers and target/listing switches', () => {
  it('disables llvm emitter choice with ASM_COPY.llvmTooltip', async () => {
    const llvm = radio(asm(), 'emitter', 'llvm') as HTMLButtonElement
    expect(llvm.disabled).toBe(true)
    expect(llvm.title).toBe(ASM_COPY.llvmTooltip)
    expect(llvm.getAttribute('aria-description')).toBe(ASM_COPY.llvmTooltip)
    expect(checked(asm(), 'emitter', 'clif')).toBe('true')

    const mark = ear.heard.length
    llvm.click()
    await frames()
    expect(
      ear.heard.slice(mark).filter((h) => 'request' in h),
      'clicking disabled llvm posts no request',
    ).toEqual([])
    expect(checked(asm(), 'emitter', 'clif')).toBe('true')
  })

  it(
    'switches as built | optimized in asm without changing clif or recompiling (D7 independence), and syncs split asm panes',
    async () => {
      const clifRowsBefore = clif().querySelector('.clif-listing')?.getAttribute('aria-rowcount')
      const clifNextBefore = clif().querySelector('.clif-row.is-next .clif-cell')?.textContent
      expect(clifNextBefore, 'precondition: clif next row rendered').toBeDefined()
      const asmRowsBuilt = asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')

      expect(clifChoice('as-built')?.getAttribute('aria-checked')).toBe('true')
      expect(checked(asm(), 'listing', 'as-built')).toBe('true')

      const mark = ear.heard.length
      await userEvent.click(radio(asm(), 'listing', 'optimized') as HTMLButtonElement)
      await until(
        () =>
          checked(asm(), 'listing', 'optimized') === 'true' &&
          /^step 0 of \d+$/.test(stepOf(asm())) &&
          asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount') !== asmRowsBuilt,
        'asm switched to optimized at step 0',
      )

      await sleep(DEBOUNCE_MS * 2)
      expect(requestsOf(ear.heard.slice(mark), 'compile')).toEqual([])
      expect(viewRequestsOf(ear.heard.slice(mark), 'clif')).toEqual([])
      const askedAsm = viewRequestsOf(ear.heard.slice(mark), 'asm').filter((r) => r.kind === 'ensure-leg')
      expect(askedAsm.map((r) => r.config)).toEqual([{ emitter: 'clif', target: 'x86-64', listing: 'optimized' }])
      expect(clifChoice('as-built')?.getAttribute('aria-checked')).toBe('true')
      expect(clif().querySelector('.clif-listing')?.getAttribute('aria-rowcount')).toBe(clifRowsBefore)
      expect(clif().querySelector('.clif-row.is-next .clif-cell')?.textContent).toBe(clifNextBefore)

      // Split asm-0 and confirm both panes mirror the active config and sync when clicked from either pane.
      const splitId = await userSplit('asm-0', 'same')
      expect(splitId).not.toBeNull()
      await until(() => asmPanes().length === 2, 'second asm pane mounted')
      const second = asm(splitId as string)
      expect(checked(second, 'listing', 'optimized')).toBe('true')
      expect(checked(second, 'target', 'x86-64')).toBe('true')

      const synced = ear.heard.length
      await userEvent.click(radio(second, 'listing', 'as-built') as HTMLButtonElement)
      await recorded(synced, 'both split asm panes synced back to as-built')
      expect(checked(asm(), 'listing', 'as-built')).toBe('true')
      expect(checked(second, 'listing', 'as-built')).toBe('true')

      await userEvent.click(second.querySelector('button.view-close') as HTMLButtonElement)
      await until(() => asmPanes().length === 1, 'extra split asm pane closed')
    },
    CASE_MS,
  )

  it(
    'holds previous asm listing and readout without flashing during switch, and handles mid-recording switch cleanly',
    async () => {
      const factMark = ear.heard.length
      await compile(view, FACT)
      const asmAvailable = (legs: Record<string, { status: { available: boolean } }> | undefined) =>
        legs !== undefined && Object.entries(legs).some(([k, v]) => k.startsWith('asm:') && v.status.available)
      await until(
        () =>
          repliesOf(ear.heard.slice(factMark), 'result').some((r) => asmAvailable(r.legs)) &&
          resultsText().includes('asm') &&
          /^step 0 of \d+$/.test(stepOf(asm())),
        'FACT asm settled before held switch',
      )

      const lastResult = repliesOf(ear.heard.slice(factMark), 'result').at(-1)
      expect(asmAvailable(lastResult?.legs), 'precondition: result includes asm before hold').toBe(true)
      const countBefore = asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')
      const firstRowBefore = asm().querySelector('.asm-row')?.textContent ?? ''
      expect(firstRowBefore).not.toBe('')

      ear.hold()
      const readouts = watch(resultsText)
      const heldMark = ear.heard.length
      await userEvent.click(radio(asm(), 'listing', 'optimized') as HTMLButtonElement)
      await until(
        () => viewRequestsOf(ear.heard.slice(heldMark), 'asm').some((r) => r.kind === 'ensure-leg'),
        'held switch posted asm request',
      )

      // Until then the old listing and readout remain rendered, the readout until the new run is counted.
      expect(notice(asm())).toBeNull()
      expect(asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')).toBe(countBefore)
      expect(asm().querySelector('.asm-row')?.textContent).toBe(firstRowBefore)
      expect(stepOf(asm())).toMatch(/^step 0 of \d+$/)

      await anotherLegsResult('as-built')
      await anotherLegsResult(null)
      const first = (r: RunReply): boolean => r.kind === 'frames' && r.key === OPTIMIZED
      await until(() => ear.kept().some(first), "the optimized listing's first frames")
      await ear.release(first)
      await until(
        () => asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount') !== countBefore,
        'the optimized listing to take the view',
      )
      await anotherLegsResult(null)
      expect(readouts(), 'what the frames showed, a run of the same once').toHaveLength(1)

      await ear.release()
      await until(
        () =>
          checked(asm(), 'listing', 'optimized') === 'true' &&
          asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount') !== countBefore &&
          repliesOf(ear.heard.slice(heldMark), 'asm-listing').some((l) => l.key === OPTIMIZED),
        'optimized listing landed after release',
      )

      // A switch while LOOP records does not wait for either listing's full 32 MiB fill.
      const builtMark = ear.heard.length
      await userEvent.click(radio(asm(), 'listing', 'as-built') as HTMLButtonElement)
      await recorded(builtMark, 'as-built back on FACT')
      expect(checked(asm(), 'listing', 'as-built')).toBe('true')

      const loopMark = ear.heard.length
      await compile(view, LOOP)
      await until(() => requestsOf(ear.heard.slice(loopMark), 'compile').length > 0, 'LOOP compile posted')
      const loopGen = requestsOf(ear.heard.slice(loopMark), 'compile')[0]?.gen ?? -1
      await until(
        () => asmChunks(asReplies(ear.heard.slice(loopMark)), 0, loopGen).length > 0,
        'first as-built asm chunk arrived on LOOP',
      )
      await frames()
      const builtCount = asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')

      const switchMark = ear.heard.length
      await userEvent.click(radio(asm(), 'listing', 'optimized') as HTMLButtonElement)
      await until(
        () => viewRequestsOf(ear.heard.slice(switchMark), 'asm').some((r) => r.kind === 'ensure-leg'),
        'mid-recording optimized request',
      )
      await until(
        () => asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount') !== builtCount,
        'the optimized listing to take the view',
      )
      const listed = repliesOf(ear.heard.slice(switchMark), 'asm-listing').find((l) => l.key === OPTIMIZED)
      expect(asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')).toBe(
        String(listed?.listing?.rows.length),
      )
      expect(checked(asm(), 'listing', 'optimized')).toBe('true')
      expect(stepOf(asm())).toMatch(/^step 0\b/)
      const dropped = viewRequestsOf(ear.heard.slice(switchMark), 'asm').filter((r) => r.kind === 'drop-leg')
      expect(
        dropped.map((r) => r.key),
        'the run left, recorded no more',
      ).toEqual([AS_BUILT])
      expect(ofKind(asReplies(ear.heard), 'worker-error')).toEqual([])
    },
    CASE_MS,
  )

  /**
   * **THE FIRST FRAMES OF A LISTING CHOSEN TAKE THE VIEW BEFORE THE `result` THAT NAMES IT**, which is kept back here:
   * until it comes, the page's stored result names the listing before.
   */
  it(
    'keeps the readout’s asm rows over a second switch, and until arm64 takes the view, before the first switch’s result',
    async () => {
      const mark = ear.heard.length
      await compile(view, FACT)
      const rested = () => resultsText().includes('asm') && /^step 0 of \d+$/.test(stepOf(asm()))
      const results = () => repliesOf(ear.heard.slice(mark), 'result')
      await until(() => results().length > 0 && rested(), 'FACT asm settled')
      const optimized = ear.heard.length
      await userEvent.click(radio(asm(), 'listing', 'optimized') as HTMLButtonElement)
      await recorded(optimized, 'optimized on FACT')
      const readouts = watch(resultsText)

      const rowsShown = () => asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')
      const chooseHeld = async (listing: Listing): Promise<LegKey> => {
        ear.hold()
        const at = ear.heard.length
        await userEvent.click(radio(asm(), 'listing', listing) as HTMLButtonElement)
        const asked = () => viewRequestsOf(ear.heard.slice(at), 'asm').find((r) => r.kind === 'ensure-leg')
        await until(() => asked() !== undefined, `the asm request for ${listing}`)
        expect(asked()?.key, 'precondition: the run asked for').toBe(keyOf(listing))
        return keyOf(listing)
      }
      const landed = async (key: LegKey): Promise<void> => {
        const first = (r: RunReply): boolean => r.kind === 'frames' && r.key === key
        await until(() => ear.kept().some(first), "the chosen listing's first frames")
        const stored = results().length
        const left = rowsShown()
        await ear.release(first)
        await until(() => rowsShown() !== left, 'the chosen listing to take the view')
        await frames()
        expect(results().length, 'precondition: no result since the press').toBe(stored)
      }

      await landed(await chooseHeld('as-built'))
      const chosen = ear.heard.length
      await chooseHeld('optimized')
      await anotherLegsResult(null)
      await anotherLegsResult('as-built')
      await anotherLegsResult(null)
      expect(readouts(), 'what the frames showed, a run of the same once').toHaveLength(1)
      await ear.release()
      await recorded(chosen, 'optimized landed')
      expect(checked(asm(), 'listing', 'optimized')).toBe('true')

      await landed(await chooseHeld('as-built'))
      expect(resultsText(), 'precondition: the asm rows of the last result').toContain('asm')
      await until(() => ear.kept().some(counted), "the as-built listing's result, on its way")
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      const pressed = ear.heard.length
      await ear.release(counted)
      await frames()
      expect(asReplies(ear.heard.slice(pressed)).some(counted), 'precondition: the page heard the result').toBe(true)
      expect([notice(asm()), resultsText()], 'the x86-64 listing and its rows, until arm64’s comes').toEqual([
        null,
        expect.stringContaining('asm'),
      ])
      const atArm64 = watch(() => `${notice(asm()) === null ? 'x86-64' : 'arm64'}, ${resultsText().includes('asm')}`)
      await ear.release()
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'the arm64 listing')
      expect(resultsText(), 'no asm rows on arm64').not.toContain('asm')
      await until(() => stateIdle(), 'arm64 at rest')
      await sleep(300)
      expect(atArm64(), 'the asm rows go in the frame arm64 takes the view').toEqual(['x86-64, true', 'arm64, false'])
      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      await until(() => checked(asm(), 'target', 'x86-64') === 'true' && rested(), 'x86-64 again')
    },
    CASE_MS,
  )

  it(
    'switches x86-64 <-> arm64: arm64 links disassembly cleanly, removes steps and readout, and hides syntax options',
    async () => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')

      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'arm64 notice rendered')

      // Step controls removed from DOM, machine panels hidden, and readout omits asm.
      expect(asm().querySelector('.view-steps')).toBeNull()
      expect(asm().querySelector('.asm-pane')?.hasAttribute('data-non-exec')).toBe(true)
      expect(asm().querySelector<HTMLElement>('.rxm-machine')?.hidden).toBe(true)
      await until(() => !resultsText().includes('asm'), 'readout omits asm on arm64')

      // Listing header disables x86 AT&T | Intel syntax switch on arm64 while ⋯ menu retains bytes check.
      const syntaxIntel = asm().querySelector<HTMLButtonElement>(
        '.asm-syntax-switch [role="radio"][data-value="intel"]',
      )
      expect(syntaxIntel?.disabled).toBe(true)
      expect(syntaxIntel?.title).toBe('arm64 has one syntax')
      await userEvent.click(moreOf(asm()))
      const menu = menuOf(moreOf(asm()))
      expect(menu.querySelector('[role="radio"][data-value="intel"]')).toBeNull()
      expect(menu.querySelector('button.asm-bytes')).not.toBeNull()
      moreOf(asm()).click()

      // Step bar ignores non-executable arm64 even when focused.
      await userPickWorkspace('[data-switch="steps"][data-value="bar"]')
      await until(() => !stepBar().hidden, 'step bar shown')
      asm().click()
      await frames()
      expect(barTitle()).not.toContain('asm')
      await userPickWorkspace('[data-switch="steps"][data-value="view"]')

      // Linked arm64 rows still pin source construct when clicked.
      const mappedArm = asm().querySelector<HTMLElement>('.asm-row:not(.is-label):not([data-unmapped])')
      expect(mappedArm, 'mapped arm64 row visible').not.toBeNull()
      await userEvent.click(mappedArm as HTMLElement)
      await until(() => sourceLinked() !== null, 'arm64 row click pins source construct')

      // Switching back to x86-64 restores stepping, syntax menu, machine panels, and readout.
      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      await until(
        () =>
          asm().querySelector('.view-steps') !== null &&
          notice(asm()) === null &&
          /^step 0 of \d+$/.test(stepOf(asm())) &&
          resultsText().includes('asm'),
        'x86-64 restored cleanly',
      )
      expect(asm().querySelector('.asm-pane')?.hasAttribute('data-non-exec')).toBe(false)
      expect(
        asm().querySelector<HTMLButtonElement>('.asm-syntax-switch [role="radio"][data-value="intel"]')?.disabled,
      ).toBe(false)
    },
    CASE_MS,
  )

  /**
   * **A LOAD IS TOLD TO THE VIEWS OF THE TARGET CHOSEN**, which is asked for once a compile under way is answered: a load
   * that failed before is tried again then, so the view keeps its listing until the page hears how that one went.
   */
  it(
    'says on arm64 that its load failed, over the x86-64 listing kept until then, when a compile was awaited at the press',
    async () => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')

      ear.hold()
      const mark = ear.heard.length
      retype(view, `${FACT}\n`)
      await until(() => requestsOf(ear.heard.slice(mark), 'compile').length > 0, 'the compile posted')
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      // THE PRESS LEFT THE POINTER RESTING ON THE PICKER, which asks a failed load again once: here before either fails.
      await sleep(INTENT_MS * 2)
      ear.inject({ kind: 'asm-load', target: 'arm64', state: 'failed', error: 'offline' })
      await frames()
      expect(viewRequestsOf(ear.heard.slice(mark), 'asm'), 'precondition: the switch waits').toEqual([])

      await ear.release((r) => r.kind === 'compiled')
      await frames()
      const asked = viewRequestsOf(ear.heard.slice(mark), 'asm').filter((r) => r.kind === 'ensure-leg')
      expect(asked.map((r) => r.config?.target)).toEqual(['arm64'])
      expect(notice(asm()), 'the x86-64 listing until arm64 has an answer').toBeNull()
      ear.inject({ kind: 'asm-load', target: 'arm64', state: 'failed', error: 'offline' })
      await frames()
      expect(notice(asm())?.textContent).toContain(`${ASM_COPY.failed} (offline)`)
      expect(asm().querySelector('button.asm-retry')).not.toBeNull()
      expect(resultsText(), 'the rows of the x86-64 run left').not.toContain('asm')

      await ear.release()
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'the arm64 listing')
      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      await until(() => notice(asm()) === null && /^step 0 of \d+$/.test(stepOf(asm())), 'x86-64 again')
    },
    CASE_MS,
  )

  it(
    'keeps the x86-64 listing, and says nothing of its load, when that fails once arm64 is chosen',
    async () => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')
      const shown = () => ({
        rows: asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount'),
        notice: notice(asm())?.textContent ?? null,
        retry: asm().querySelector('button.asm-retry') !== null,
      })
      const before = shown()
      expect([before.notice, before.retry], 'precondition: a listing alone').toEqual([null, false])

      ear.hold()
      const mark = ear.heard.length
      retype(view, `${FACT}\n`)
      await until(() => requestsOf(ear.heard.slice(mark), 'compile').length > 0, 'the compile posted')
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      ear.inject({ kind: 'asm-load', target: 'x86-64', state: 'failed', error: 'offline' })
      await frames()
      expect(checked(asm(), 'target', 'arm64')).toBe('true')
      expect(shown(), 'while the pickers say arm64').toEqual(before)

      ear.inject({ kind: 'asm-load', target: 'x86-64', state: 'ready' })
      await ear.release()
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'the arm64 listing')
      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      await until(() => notice(asm()) === null && /^step 0 of \d+$/.test(stepOf(asm())), 'x86-64 again')
    },
    CASE_MS,
  )

  it(
    '⏭ pressed before the listing chosen takes the view runs that one to its end',
    async () => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')
      const rowsShown = () => asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')
      const left = rowsShown()
      const line = stepOf(asm())
      const toEnd = () => asm().querySelector<HTMLButtonElement>('.controls button.to-newest') as HTMLButtonElement

      ear.hold()
      await userEvent.click(radio(asm(), 'listing', 'optimized') as HTMLButtonElement)
      await userEvent.click(toEnd())
      await frames()
      expect([rowsShown(), stepOf(asm())], 'the listing left, as it was').toEqual([left, line])
      await ear.release()
      await until(() => rowsShown() !== left, 'the optimized listing')
      await until(() => /^step (\d+) of \1\b/.test(stepOf(asm())), 'its last step')

      const mark = ear.heard.length
      await userEvent.click(radio(asm(), 'listing', 'as-built') as HTMLButtonElement)
      await recorded(mark, 'as-built again')
    },
    CASE_MS,
  )

  it(
    'has its syntax switch follow the listing on screen, not the target chosen, while that one is awaited',
    async () => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')
      const text = () => asm().querySelector('.asm-listing')?.textContent
      const state = () => [syntaxChoice('att'), syntaxChoice('intel')].map((b) => [b.disabled, b.title])
      const [on, att] = [state(), text()]
      expect(
        on.map(([off]) => off),
        'precondition: on over an x86-64 listing',
      ).toEqual([false, false])

      ear.hold()
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      await frames()
      expect(checked(asm(), 'target', 'arm64')).toBe('true')
      expect(state(), 'over the x86-64 listing').toEqual(on)
      await userEvent.click(syntaxChoice('intel'))
      await frames()
      expect(text(), 'the x86-64 listing in Intel syntax').not.toBe(att)
      await userEvent.click(syntaxChoice('att'))
      await frames()
      expect(text()).toBe(att)

      await ear.release()
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'the arm64 listing')
      const off = state()
      expect(off).toEqual([
        [true, 'arm64 has one syntax'],
        [true, 'arm64 has one syntax'],
      ])
      ear.hold()
      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      await frames()
      expect(state(), 'over the arm64 listing').toEqual(off)
      await ear.release()
      await until(() => notice(asm()) === null && /^step 0 of \d+$/.test(stepOf(asm())), 'x86-64 again')
      expect(state()).toEqual(on)
    },
    CASE_MS,
  )

  /** The one chosen has no steps, so that a press would lead nowhere: `⏭` would take the focus and go with it. */
  it(
    'has no step button on from the press on arm64, over the x86-64 listing too, and leaves the focus on arm64',
    async () => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')
      const buttons = () => [...asm().querySelectorAll<HTMLButtonElement>('.view-steps .controls button')]
      const on = () => buttons().flatMap((b) => (b.disabled || b.hidden ? [] : [b.getAttribute('aria-label')]))
      expect(on(), 'precondition').toContain('to the end')
      const play = () => asm().querySelector('.controls button.play')?.getAttribute('aria-label')
      await userEvent.click(asm().querySelector('.controls button.play') as HTMLButtonElement)
      await until(() => !stepOf(asm()).startsWith('step 0 '), 'the listing to play')
      expect(play(), 'precondition').toBe('pause')

      ear.hold()
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      await frames()
      const line = stepOf(asm())
      expect([notice(asm()), on(), play()], 'over the x86-64 listing').toEqual([null, [], 'play'])
      await sleep(300)
      expect(stepOf(asm()), 'paused').toBe(line)
      buttons()
        .find((b) => b.classList.contains('to-newest'))
        ?.focus()
      expect(document.activeElement).toBe(radio(asm(), 'target', 'arm64'))
      await ear.release()
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'the arm64 listing')
      expect(document.activeElement).toBe(radio(asm(), 'target', 'arm64'))

      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      await until(() => notice(asm()) === null && /^step 0 of \d+$/.test(stepOf(asm())), 'x86-64 again')
      expect(on()).toContain('to the end')
    },
    CASE_MS,
  )

  /** The bar keeps the last view that could step, which the asm view is from the press on x86-64 on. */
  it(
    'has the step bar drive the asm view once x86-64 is back, though the source view has the focus by then',
    async () => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'the arm64 listing')
      onTestFinished(() => userPickWorkspace('[data-switch="steps"][data-value="view"]'))
      await userPickWorkspace('[data-switch="steps"][data-value="bar"]')
      await until(() => !stepBar().hidden, 'the step bar')
      expect(barTitle(), 'precondition: arm64 has no steps').not.toBe('asm')

      ear.hold()
      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      await frames()
      view.focus()
      await frames()
      expect(notice(asm())?.textContent, 'precondition: arm64 still on screen').toBe(ASM_COPY.arm64Notice)
      await ear.release()
      await until(() => notice(asm()) === null, 'x86-64 again')
      await until(() => /^step 0 of \d+$/.test(barStep()), 'its steps in the bar')
      expect(barTitle()).toBe('asm')
      barButton('one step forward').click()
      await frames()
      expect(barStep()).toMatch(/^step 1 of \d+$/)

      await userPickWorkspace('[data-switch="steps"][data-value="view"]')
      await until(() => /^step 1 of \d+$/.test(stepOf(asm())), 'the asm view, which the bar stepped')
    },
    CASE_MS,
  )

  /** **ALL ARE ON WHILE THE X86-64 LISTING STAYS**, so a person can be standing on one as arm64 takes it away. */
  it.each([
    ['syntax switch', () => syntaxChoice('att')],
    ['follow switch', () => asm().querySelector('[data-panel="listing"] .follow-toggle') as HTMLButtonElement],
    ...['registers', 'stack', 'heap'].map(
      (name) =>
        [
          `${name} panel’s toggle`,
          () => asm().querySelector(`[data-panel="${name}"] .panel-toggle`) as HTMLButtonElement,
        ] as const,
    ),
    ['boundary under the listing', () => asm().querySelector('.panel-boundary') as HTMLElement],
  ] as const)(
    'hands the focus from the %s to the listing’s disclosure as the arm64 listing takes it away',
    async (_, control) => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')

      ear.hold()
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      const on: HTMLElement = control()
      on.focus()
      await frames()
      const waiting = document.activeElement === on
      await ear.release()
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'the arm64 listing')
      await frames()
      const off = !on.isConnected || on.matches(':disabled') || on.closest('[hidden]') !== null
      const at = document.activeElement?.closest('button')
      const disclosure = asm().querySelector('[data-panel="listing"] .panel-toggle')

      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      await until(() => notice(asm()) === null && /^step 0 of \d+$/.test(stepOf(asm())), 'x86-64 again')
      expect([waiting, off], 'precondition: on it while arm64 is awaited, and off after').toEqual([true, true])
      expect(at?.outerHTML ?? 'none').toBe(disclosure?.outerHTML)
    },
    CASE_MS,
  )

  it(
    'leaves the focus on the listing’s maximise button, which works over the arm64 listing too',
    async () => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')
      const maximise = asm().querySelector('[data-panel="listing"] .panel-maximise') as HTMLButtonElement
      const now = () => [document.activeElement === maximise, maximise.getAttribute('aria-pressed')]

      ear.hold()
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      await userEvent.click(maximise)
      await frames()
      const waiting = now()
      await ear.release()
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'the arm64 listing')
      await frames()
      const after = now()

      await userEvent.click(maximise)
      const restored = now()
      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      await until(() => notice(asm()) === null && /^step 0 of \d+$/.test(stepOf(asm())), 'x86-64 again')
      expect(waiting, 'precondition: pressed while arm64 is awaited').toEqual([true, 'true'])
      expect(after).toEqual([true, 'true'])
      expect(restored, 'pressed again over arm64').toEqual([true, 'false'])
    },
    CASE_MS,
  )

  /** **THE LISTING IT HAD WENT WITH ITS RUN**, which is recorded anew: over that, its rows would be of no run held. */
  it.each([
    ['at rest', false, /^step 0 …$/],
    ['while an edit compiles', true, /^step 0 — recompiling$/],
  ])(
    'loads its listing anew when it is shown again %s',
    async (_, edited, line) => {
      const rested = () =>
        asmPanes().length === 1 && /^step 0 of \d+$/.test(stepOf(asmPanes()[0] as HTMLElement)) && stateIdle()
      await until(() => rested() && resultsText().includes('asm'), 'an asm view at rest')
      await userEvent.click(toggle('asm'))
      await until(() => asmPanes().length === 0, 'no asm view')
      ear.hold()
      if (edited) {
        retype(view, `${view.state.doc.toString()} `)
        await until(() => !stateIdle(), 'the compile to start')
      }
      await userEvent.click(toggle('asm'))
      await frames()
      const shown = asmPanes()[0] as HTMLElement
      expect(notice(shown)?.textContent).toBe(ASM_COPY.loading)
      expect(shown.querySelectorAll('.asm-row'), 'its rows').toHaveLength(0)
      expect(stepOf(shown)).toMatch(line)
      await ear.release()
      await until(() => rested() && resultsText().includes('asm'), 'its listing and run')
      expect(notice(shown)).toBeNull()
    },
    CASE_MS,
  )

  /** The view keeps the run it shows until the one chosen can take its place, so no frame has neither. */
  it.each([
    ['listing', 'optimized', 'as-built'],
    ['target', 'arm64', 'x86-64'],
  ] as const)(
    'goes from one %s to the other and back in one frame each',
    async (group, there, back) => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')
      const shown = () =>
        `${asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')} ${notice(asm())?.textContent ?? ''}`
      for (const to of [there, back]) {
        const left = shown()
        const watch = everyFrame(shown)
        await frames()
        await userEvent.click(radio(asm(), group, to) as HTMLButtonElement)
        await until(() => shown() !== left, `${to} to take the view`)
        await until(() => to === 'arm64' || /^step 0 of \d+$/.test(stepOf(asm())), `${to} at rest`)
        await sleep(300)
        watch.stop()
        const runs = watch.seen.filter((s, i) => s !== watch.seen[i - 1])
        expect(runs, `what each frame showed, to ${to}`).toEqual([left, shown()])
        expect(shown(), `precondition: ${to} is another listing`).not.toContain('Loading')
      }
    },
    CASE_MS,
  )

  /**
   * **THE PAGE WANTS FIVE RUNS AT MOST, SO EACH KEEPS A WHOLE HISTORY**, and a request says nothing of one: a run
   * chosen takes the place of the one its view is to leave, though an edit has both recorded.
   */
  it(
    'names no budget for a run, at a switch of listing or at an edit in the middle of one',
    async () => {
      const mark = ear.heard.length
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')
      /** Choose the listing that is not on in both views, so that a second call puts them back. */
      const switchBoth = async (): Promise<void> => {
        for (const choice of [(l: Listing) => radio(asm(), 'listing', l), clifChoice]) {
          const other = choice('optimized')?.ariaChecked === 'true' ? 'as-built' : 'optimized'
          await userEvent.click(choice(other) as HTMLButtonElement)
        }
      }
      ear.hold()
      await switchBoth()
      retype(view, `${FACT}\n`)
      await until(() => requestsOf(ear.heard.slice(mark), 'compile').length === 2, 'the edit posted')
      const heard = ear.heard.slice(mark)
      const [first, second] = requestsOf(heard, 'compile')
      const asked = requestsOf(heard, 'ensure-leg')
      expect(asked.map((r) => r.want.view).toSorted(), 'precondition: two switches').toEqual(['asm', 'clif'])
      expect(
        [first, second].map((r) => r?.legs.length),
        'precondition: with λ, five runs and seven',
      ).toEqual([4, 6])
      expect([first, second, ...asked].filter((r) => r !== undefined && 'budget' in r)).toEqual([])

      await ear.release()
      await switchBoth()
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && stateIdle(), 'the listings before')
    },
    CASE_MS,
  )

  /** The arm64 listing has no run, and the x86-64 run before it left the page with its rows. */
  it(
    'keeps the asm rows off the readout after arm64 until the new x86-64 run is counted',
    async () => {
      await compile(view, FACT)
      await until(() => /^step 0 of \d+$/.test(stepOf(asm())) && resultsText().includes('asm'), 'FACT x86-64 ready')
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'the arm64 listing')
      await frames()
      expect(resultsText(), 'over the arm64 listing').not.toContain('asm')

      ear.hold()
      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      const first = (r: RunReply): boolean => r.kind === 'frames' && r.key === AS_BUILT
      await until(() => ear.kept().some(first), "the x86-64 run's first frames")
      await ear.release(first)
      await until(() => notice(asm()) === null && /^step 0\b/.test(stepOf(asm())), 'x86-64 to take the view')
      await frames()
      expect(resultsText(), 'before the new run is counted').not.toContain('asm')

      await ear.release()
      await until(() => resultsText().includes('asm'), "the new run's rows")
    },
    CASE_MS,
  )

  /** **A VIEW SHOWN AGAIN HAS A STEPPER OF ITS OWN TO COME**, so the rows of the one before are not its either. */
  it.each([
    ['closes', false],
    ['closes and is shown again', true],
  ])(
    'leaves the asm rows out of a result already on its way when the view %s',
    async (_, again) => {
      const rested = () =>
        asmPanes().length === 1 && /^step 0 of \d+$/.test(stepOf(asmPanes()[0] as HTMLElement)) && stateIdle()
      if (asmPanes().length === 0) await userEvent.click(toggle('asm'))
      await until(() => rested() && resultsText().includes('asm'), 'an asm view at rest')
      await userEvent.click(toggle('asm'))
      await until(() => asmPanes().length === 0 && !resultsText().includes('asm'), 'no asm view')

      ear.hold()
      await userEvent.click(toggle('asm'))
      await until(() => ear.kept().some(counted), "the asm pass's result")
      let ahead = ear.kept().findIndex(counted)
      await ear.release(() => {
        ahead -= 1
        return ahead === 0
      })
      await until(rested, 'the recording on the page')
      expect(resultsText(), 'precondition: its result is still on its way').not.toContain('asm')
      await userEvent.click(toggle('asm'))
      if (again) await userEvent.click(toggle('asm'))
      expect(asmPanes().length, 'precondition: the asm views on the page').toBe(again ? 1 : 0)
      const mark = ear.heard.length
      await ear.release(counted)
      await frames()
      expect(
        ear.heard.slice(mark).some((h) => 'reply' in h && counted(h.reply)),
        'precondition: heard',
      ).toBe(true)
      expect(resultsText(), 'the readout').not.toContain('asm')
      await ear.release()
      if (again) await until(() => rested() && resultsText().includes('asm'), 'the new stepper’s rows')
    },
    CASE_MS,
  )

  it(
    'round-trips optimized x86-64 step position and omits asm position cleanly on arm64 share links, then persists across remount',
    async () => {
      await compile(view, FACT)
      const chosen = ear.heard.length
      await userEvent.click(radio(asm(), 'listing', 'optimized') as HTMLButtonElement)
      await recorded(chosen, 'FACT optimized ready')
      expect(checked(asm(), 'listing', 'optimized')).toBe('true')

      const forward = asm().querySelector<HTMLButtonElement>(
        '.controls button[aria-label="one step forward"]',
      ) as HTMLButtonElement
      await userEvent.click(forward)
      await userEvent.click(forward)
      await until(() => stepOfLine(stepOf(asm())) === 2, 'asm stepped to 2')

      const x86Share = await shareDecoded('')
      expect(x86Share.decoded).toMatchObject({
        asmTarget: 'x86-64' satisfies McTarget,
        asmListing: 'optimized' satisfies Listing,
      })
      expect(x86Share.decoded.positions.asm).toBe(2)

      // Open the shared x86-64 link from a blank state and verify target, listing, and step 2 restore.
      await compile(view, '1')
      await userEvent.click(radio(asm(), 'listing', 'as-built') as HTMLButtonElement)
      location.hash = x86Share.fragment
      await until(() => location.hash === '' && noticeText() === 'opened a shared link', 'x86 share link opened')
      await until(
        () => checked(asm(), 'listing', 'optimized') === 'true' && stepOfLine(stepOf(asm())) === 2,
        'x86 share restored optimized at step 2',
      )

      // Verify arm64 share omits positions.asm and restores arm64 mode.
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'arm64 active before share')
      const armShare = await shareDecoded(x86Share.value)
      expect(armShare.decoded.asmTarget).toBe('arm64')
      expect(armShare.decoded.positions.asm).toBeUndefined()

      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      location.hash = armShare.fragment
      await until(() => location.hash === '' && noticeText() === 'opened a shared link', 'arm64 share link opened')
      await until(() => notice(asm())?.textContent === ASM_COPY.arm64Notice, 'arm64 share restored')

      // Switch back to x86-64 optimized while clif remains as-built, then remount and verify persistence.
      await userEvent.click(radio(asm(), 'target', 'x86-64') as HTMLButtonElement)
      await userEvent.click(radio(asm(), 'listing', 'optimized') as HTMLButtonElement)
      await until(
        () =>
          checked(asm(), 'target', 'x86-64') === 'true' &&
          checked(asm(), 'listing', 'optimized') === 'true' &&
          /^step 0 of \d+$/.test(stepOf(asm())),
        'x86-64 optimized saved before remount',
      )
      expect(clifChoice('as-built')?.getAttribute('aria-checked')).toBe('true')

      const remountMark = ear.heard.length
      view = await mount()
      await until(
        () =>
          host('clif-0') !== null &&
          host('asm-0') !== null &&
          checked(asm(), 'listing', 'optimized') === 'true' &&
          checked(asm(), 'target', 'x86-64') === 'true' &&
          clifChoice('as-built')?.getAttribute('aria-checked') === 'true' &&
          /^step 0 of \d+$/.test(stepOf(asm())),
        'remount restored asm optimized independently of clif as-built',
      )
      const remountCompile = requestsOf(ear.heard.slice(remountMark), 'compile')[0]
      expect(compileAsm(remountCompile)).toEqual({ emitter: 'clif', target: 'x86-64', listing: 'optimized' })
      expect(compileClif(remountCompile)).toBe('as-built')
    },
    CASE_MS,
  )
})
