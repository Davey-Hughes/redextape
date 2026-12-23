import type { EditorView } from '@codemirror/view'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { encodings, fieldWidths } from '../../../pkg/redextape_wasm.js'
import { ASM_COPY } from '../../src/asm-view'
import { DEBOUNCE_MS } from '../../src/compile'
import { ASM_ABSENT, type Listing, type McTarget, type RunReply } from '../../src/protocol'
import { partOf } from '../../src/results'
import { decodeLink } from '../../src/share-link'
import { asmChunks, asmFillEnd, CASE_MS, FACT, LOOP, ofKind } from './asm-fixture'
import {
  compileAsm,
  compileClif,
  hearSessionWorkers,
  repliesOf,
  requestsOf,
  sleep,
  viewRequestsOf,
} from './clif-fixture'
import {
  barTitle,
  compile,
  frames,
  host,
  hosts,
  menuOf,
  moreOf,
  noticeText,
  resultsText,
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
      .at(-1)?.epoch ?? -1
  const gen = requestsOf(ear.heard, 'compile').at(-1)?.gen
  await until(() => {
    const filled = asmFillEnd(replies(), asked(), gen)
    return filled >= 0 && replies().slice(filled).some(counted)
  }, what)
  await frames()
  const listed = ofKind(replies(), 'asm-listing').find((r) => r.epoch === asked())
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

afterEach(async () => {
  await ear.release()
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
      const readoutBefore = resultsText()
      const countBefore = asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')
      const firstRowBefore = asm().querySelector('.asm-row')?.textContent ?? ''
      expect(firstRowBefore).not.toBe('')

      ear.hold()
      const heldMark = ear.heard.length
      await userEvent.click(radio(asm(), 'listing', 'optimized') as HTMLButtonElement)
      await until(
        () => viewRequestsOf(ear.heard.slice(heldMark), 'asm').some((r) => r.kind === 'ensure-leg'),
        'held switch posted asm request',
      )

      // While held, the old listing and readout remain rendered (even across an injected ASM_ABSENT result).
      expect(notice(asm())).toBeNull()
      expect(asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')).toBe(countBefore)
      expect(asm().querySelector('.asm-row')?.textContent).toBe(firstRowBefore)
      expect(stepOf(asm())).toMatch(/^step 0 of \d+$/)

      const lastAsmKey = Object.keys((lastResult as NonNullable<typeof lastResult>).legs).find((k) =>
        k.startsWith('asm:'),
      ) as string
      ear.inject({
        ...(lastResult as NonNullable<typeof lastResult>),
        legs: { ...(lastResult as NonNullable<typeof lastResult>).legs, [lastAsmKey]: ASM_ABSENT },
      })
      await frames()
      expect(resultsText()).toBe(readoutBefore)

      await ear.release()
      const optEpoch =
        viewRequestsOf(ear.heard.slice(heldMark), 'asm').find((r) => r.kind === 'ensure-leg')?.epoch ?? -1
      await until(
        () =>
          checked(asm(), 'listing', 'optimized') === 'true' &&
          asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount') !== countBefore &&
          repliesOf(ear.heard.slice(heldMark), 'asm-listing').some((l) => l.epoch === optEpoch),
        'optimized listing landed after release',
      )

      // Mid-recording switch on LOOP drops old epoch chunks cleanly without waiting for full 32 MiB fill.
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
      const builtCount = asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')

      const switchMark = ear.heard.length
      await userEvent.click(radio(asm(), 'listing', 'optimized') as HTMLButtonElement)
      await until(
        () => viewRequestsOf(ear.heard.slice(switchMark), 'asm').some((r) => r.kind === 'ensure-leg'),
        'mid-recording optimized request',
      )
      const midEpoch =
        viewRequestsOf(ear.heard.slice(switchMark), 'asm').find((r) => r.kind === 'ensure-leg')?.epoch ?? -1
      await until(
        () =>
          checked(asm(), 'listing', 'optimized') === 'true' &&
          repliesOf(ear.heard.slice(switchMark), 'asm-listing').some((l) => l.epoch === midEpoch) &&
          asmChunks(asReplies(ear.heard.slice(switchMark)), midEpoch, loopGen).length > 0,
        'optimized frames landed after mid-recording switch',
      )
      await frames()
      expect(asm().querySelector('.asm-listing')?.getAttribute('aria-rowcount')).not.toBe(builtCount)
      expect(stepOf(asm())).toMatch(/^step 0\b/)
      const listingAt = ear.heard.findIndex(
        (h, i) => i >= switchMark && 'reply' in h && h.reply.kind === 'asm-listing' && h.reply.epoch === midEpoch,
      )
      expect(asmChunks(asReplies(ear.heard.slice(listingAt)), 0, loopGen)).toEqual([])
      expect(ofKind(asReplies(ear.heard), 'worker-error')).toEqual([])
    },
    CASE_MS,
  )

  /**
   * **THE FIRST FRAMES OF A LISTING CHOSEN TAKE THE VIEW BEFORE THE `result` THAT NAMES IT**, which is kept back here:
   * until it comes, the page's stored result names the listing before.
   */
  it(
    'keeps the readout’s asm rows over a second switch, and drops them on arm64, before the first switch’s result',
    async () => {
      const mark = ear.heard.length
      await compile(view, FACT)
      const rested = () => resultsText().includes('asm') && /^step 0 of \d+$/.test(stepOf(asm()))
      const results = () => repliesOf(ear.heard.slice(mark), 'result')
      await until(() => results().length > 0 && rested(), 'FACT asm settled')
      const readout = resultsText()

      const chooseHeld = async (listing: Listing): Promise<number> => {
        ear.hold()
        const at = ear.heard.length
        await userEvent.click(radio(asm(), 'listing', listing) as HTMLButtonElement)
        const asked = () => viewRequestsOf(ear.heard.slice(at), 'asm').find((r) => r.kind === 'ensure-leg')
        await until(() => asked() !== undefined, `the asm request for ${listing}`)
        return asked()?.epoch ?? -1
      }
      const landed = async (epoch: number): Promise<void> => {
        const first = (r: RunReply): boolean => r.kind === 'frames' && r.leg === 'asm' && r.epoch === epoch
        await until(() => ear.kept().some(first), "the chosen listing's first frames")
        const stored = results().length
        await ear.release(first)
        await frames()
        expect(results().length, 'precondition: no result since the press').toBe(stored)
      }

      await landed(await chooseHeld('as-built'))
      const chosen = ear.heard.length
      await chooseHeld('optimized')
      const last = results().at(-1) as NonNullable<ReturnType<typeof results>[number]>
      const lastAsmKey = Object.keys(last.legs).find((k) => k.startsWith('asm:')) as string
      ear.inject({ ...last, legs: { ...last.legs, [lastAsmKey]: ASM_ABSENT } })
      await frames()
      expect(resultsText(), 'the readout as it was').toBe(readout)
      await ear.release()
      await recorded(chosen, 'optimized landed')
      expect(checked(asm(), 'listing', 'optimized')).toBe('true')

      await landed(await chooseHeld('as-built'))
      expect(resultsText(), 'precondition: the asm rows of the last result').toContain('asm')
      await until(() => ear.kept().some(counted), "the as-built listing's result, on its way")
      await userEvent.click(radio(asm(), 'target', 'arm64') as HTMLButtonElement)
      await frames()
      expect(resultsText(), 'no asm rows on arm64').not.toContain('asm')
      const pressed = ear.heard.length
      await ear.release(counted)
      await frames()
      expect(asReplies(ear.heard.slice(pressed)).some(counted), 'precondition: the page heard the result').toBe(true)
      expect(resultsText(), 'no asm rows from a result posted before the press').not.toContain('asm')
      await ear.release()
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
