import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import type { AsmConfig } from '../../src/asm-view'
import { defaultAsmKey, defaultClifKey } from '../../src/flag-keys'
import type { LayoutNode } from '../../src/layout'
import type { Listing } from '../../src/protocol'
import {
  asmConfigOf,
  clifListingOf,
  compileAsm,
  compileClif,
  compiledAs,
  hearSessionWorkers,
  requestsOf,
} from './clif-fixture'
import { colourOf, example, languageChoice, mount, pickExample, runsTo } from './examples-fixture'
import {
  chooseListing,
  chooseTarget,
  controlIn,
  encodingShown,
  enterWidth,
  examplesButton,
  host,
  lambdaLayout,
  lineOf,
  listingShown,
  mounted,
  noticeText,
  shareButton,
  shareLinkField,
  shareMenu,
  stepOfLine,
  stepTextOf,
  targetShown,
  text,
  undoButton,
  until,
  widthShown,
} from './harness'
import { storeWorkspace } from './llvm-fixture'
import { hearLsp, SOURCE_URIS } from './lsp-ear'
import { onArm64, rowCountOf } from './own-flags-fixture'
import { stored } from './share-open-hashchange-fixture'
import { viewKey } from './user-event-fixture'

/**
 * **WHAT OPENING AN EXAMPLE OF ANOTHER LANGUAGE DOES TO THE VIEWS, AND WHAT A RELOAD AND A LINK KEEP.** The page opens
 * on one view of every kind, its λ view an outline, which is no view's default, so a view built again at its defaults
 * shows. `example-language.test.ts` holds what the editor and the language server make of the same gesture.
 */

const row = (...kinds: Extract<LayoutNode, { kind: 'leaf' }>['pane'][]): LayoutNode => ({
  kind: 'split',
  dir: 'row',
  sizes: kinds.map(() => 1 / kinds.length),
  children: kinds.map((pane) => ({ kind: 'leaf', id: pane === 'source' ? pane : `${pane}-0`, pane })),
})
const EVERY_KIND: LayoutNode = {
  kind: 'split',
  dir: 'column',
  sizes: [0.5, 0.5],
  children: [row('source', 'lambda', 'rxm'), row('tm', 'clif', 'asm', 'llvm')],
}
const VIEWS = ['lambda-0', 'rxm-0', 'tm-0', 'clif-0', 'asm-0', 'llvm-0']

let view: EditorView
let lsp: ReturnType<typeof hearLsp>
let session: ReturnType<typeof hearSessionWorkers>

/** The compiles posted since `from` was `session.heard.length`. */
const compiles = (from = 0) => requestsOf(session.heard.slice(from), 'compile')
/**
 * What the session worker was last told to record for the clif and asm views, by a compile or by a request for the one
 * leg: what their listings are of, whatever their headers say. A leg dropped counts only where it is the one last told,
 * since the leg a view leaves is dropped after the one it goes to is asked for.
 */
function told(): { clif: Listing | null; asm: AsmConfig | null } {
  const last: ReturnType<typeof told> = { clif: null, asm: null }
  for (const h of session.heard) {
    if (!('request' in h)) continue
    const { request } = h
    if (request.kind === 'compile') Object.assign(last, { clif: compileClif(request), asm: compileAsm(request) })
    else if (request.kind === 'ensure-leg' && request.want.view === 'clif') last.clif = clifListingOf(request.want)
    else if (request.kind === 'ensure-leg' && request.want.view === 'asm') last.asm = asmConfigOf(request.want)
    else if (request.kind === 'drop-leg' && last.clif !== null && request.key === defaultClifKey(last.clif))
      last.clif = null
    else if (request.kind === 'drop-leg' && last.asm !== null && request.key === defaultAsmKey(last.asm))
      last.asm = null
  }
  return last
}
const OPTIMIZED = { clif: 'optimized', asm: { emitter: 'clif', target: 'x86-64', listing: 'optimized' } }

/** The choice of `value` in the group of `leaf`'s header that has one. */
const radio = (leaf: string, value: string) =>
  host(leaf)?.querySelector<HTMLButtonElement>(`[role="radio"][data-value="${value}"]`) as HTMLButtonElement
const chosen = (leaf: string, value: string) => radio(leaf, value).getAttribute('aria-checked') === 'true'
const forward = (leaf: string) => userEvent.click(controlIn(host(leaf) as HTMLElement, '▶') as HTMLButtonElement)
const step = (leaf: string) => stepOfLine(stepTextOf(leaf))
/** Whether every view stands on a step of the program as it was last compiled. */
const standing = () => VIEWS.every((leaf) => /^step [\d,]+( of [\d,]+)?$/.test(stepTextOf(leaf)))
/** How long each view's run is, as its step line has it: what tells one program's steps from another's. */
const lengths = () => VIEWS.map((leaf) => stepTextOf(leaf).replace(/^step [\d,]+/, ''))

/**
 * The page on rxC's `fact(4)` with a width pinned and both listings off their defaults, and each view a step into its
 * run or more.
 */
async function onRxcFact(): Promise<void> {
  await pickExample('fact', 'redextape_c')
  await enterWidth('40')
  await chooseListing('optimized', { wait: false })
  await chooseListing('optimized', { leaf: 'asm-0', wait: false })
  await runsTo('24')
  await until(standing, 'every view to show the example')
  for (const leaf of VIEWS) await forward(leaf)
  await until(() => VIEWS.every((leaf) => step(leaf) > 0), 'every view a step on')
}

beforeAll(async () => {
  storeWorkspace(EVERY_KIND, { display: { 'lambda-0': { layout: 'outline', vars: 'names', map: 'icicle' } } })
  lsp = hearLsp()
  session = hearSessionWorkers()
  await page.viewport(1800, 1200)
  view = await mount()
}, 30_000)

afterAll(() => session.restore())

describe('opening an rxML example over an rxC one', () => {
  it('keeps the views and their settings but the width, and puts each view at step 0 of the new program', async () => {
    await onRxcFact()
    if (!chosen('asm-0', 'intel')) await userEvent.click(radio('asm-0', 'intel'))
    const views = mounted()
    await until(() => lengths().every((length) => length !== ''), 'the length of each run')
    const before = lengths()
    expect(encodingShown(), 'precondition: not the default encoding').toBe('unary')

    await pickExample('fact', 'redextape_ml')
    expect(noticeText()).toBe('opened the rxML example fact 4')
    expect(text(view)).toBe(example('fact', 'redextape_ml').text)
    expect(widthShown()).toBe('auto')
    expect(listingShown()).toBe('optimized')
    expect(listingShown('asm-0')).toBe('optimized')
    await runsTo('24')
    await until(standing, 'every view to show the new example')
    expect(VIEWS.map(step)).toEqual(VIEWS.map(() => 0))
    expect(told()).toEqual(OPTIMIZED)
    for (const [i, length] of lengths().entries()) expect(length, VIEWS[i]).not.toBe(before[i])
    expect(mounted()).toEqual(views)
    expect(encodingShown()).toBe('unary')
    expect(chosen('asm-0', 'intel')).toBe(true)
    await until(() => lambdaLayout() !== 'flat', 'the λ tree')
    expect(lambdaLayout()).toBe('outline')
  }, 60_000)

  // **THE UNDO IS USED BEFORE ANY WAIT ON THE PICK'S COMPILE**, which could spend the seconds it is offered for.
  it('puts back the rxC program, its language and its width, on undo, and leaves the listings', async () => {
    await onRxcFact()
    const lines = () => ['tm-0', 'clif-0', 'asm-0'].map(lineOf)
    const [before, linesBefore] = [stored(), lines()]
    expect(before?.language, 'precondition').toBe('redextape_c')
    expect(linesBefore, 'precondition').toEqual([
      '--encoding unary --field-width 40',
      '--cranelift-opt speed',
      '--cranelift-opt speed',
    ])
    await pickExample('fact', 'redextape_ml')
    const from = session.heard.length
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(noticeText()).toBe('put back the program')
    expect(text(view)).toBe(example('fact', 'redextape_c').text)
    expect(widthShown()).toBe('40')
    expect(listingShown()).toBe('optimized')
    expect(listingShown('asm-0')).toBe('optimized')
    await until(() => colourOf('nat') === 'tok-keyword', 'rxC’s colours')
    await until(() => compiles(from).length > 0, 'the program’s compile')
    expect(compiledAs(session.heard)).toBe('redextape_c')
    expect(stored()).toEqual(before)
    expect(lines()).toEqual(linesBefore)
    await runsTo('24')
    expect(told()).toEqual(OPTIMIZED)
  }, 60_000)

  it('keeps an asm view at arm64, optimized, on the new program, which it steps once at x86-64', async () => {
    await pickExample('is-even', 'redextape_c')
    await runsTo('true')
    await chooseTarget('arm64', { wait: false })
    await chooseListing('optimized', { leaf: 'asm-0', wait: false })
    expect([targetShown(), listingShown('asm-0')], 'precondition: not the defaults').toEqual(['arm64', 'optimized'])
    await until(() => rowCountOf('asm-0') !== null, 'the arm64 listing')
    const rows = rowCountOf('asm-0')

    await pickExample('sum-to', 'redextape_ml')
    await runsTo('15')
    expect([targetShown(), listingShown('asm-0')]).toEqual(['arm64', 'optimized'])
    await until(
      () => onArm64('asm-0') && ![null, rows].includes(rowCountOf('asm-0')),
      'the arm64 listing of the new program',
    )
    await chooseTarget('x86-64', { wait: false })
    await until(() => /^step 0 of [\d,]+$/.test(stepTextOf('asm-0')), 'the asm view to record the new program')
    const next = () => host('asm-0')?.querySelector('.asm-row.is-next')?.getAttribute('aria-rowindex')
    const first = next()
    await forward('asm-0')
    await until(() => step('asm-0') === 1, 'the asm view a step on')
    expect(next()).not.toBe(first)
  }, 60_000)

  it('lists the new program in an llvm view', async () => {
    /** How many rows the module listed has, or `null` while none is, or the last program's is held. */
    const rows = (): string | null => {
      const llvm = host('llvm-0') as HTMLElement
      const held = llvm.querySelector('.llvm-listing')?.getAttribute('aria-busy') === 'true'
      if (held || llvm.querySelector('.clif-row') === null) return null
      return llvm.querySelector('[aria-rowcount]')?.getAttribute('aria-rowcount') ?? null
    }
    await pickExample('is-even', 'redextape_c')
    await runsTo('true')
    await until(() => rows() !== null, 'the rxC module')
    const before = rows()
    await pickExample('sum-to', 'redextape_ml')
    await runsTo('15')
    await until(() => rows() !== null, 'the rxML module')
    expect(rows()).not.toBe(before)
  }, 60_000)

  it('does the same with no view on the source, which shows the new program once it is back', async () => {
    await pickExample('fact', 'redextape_c')
    await userEvent.click(document.querySelector('[data-leaf="source"] button.view-close') as HTMLElement)
    await until(() => host('source') === null, 'the source view to close')
    await pickExample('sum-to', 'redextape_ml')
    expect(noticeText()).toBe('opened the rxML example sum_to 0 5')
    await runsTo('15')
    expect(compiledAs(session.heard)).toBe('redextape_ml')
    await viewKey('1')
    await until(() => host('source') !== null, 'the source view again')
    expect(text(view)).toBe(example('sum-to', 'redextape_ml').text)
    await until(() => colourOf('rec') === 'tok-keyword', 'rxML’s colours')
  }, 60_000)
})

describe('a load of the page', () => {
  /** What says the page reads its program as rxC: its compile, its colours, its document and the examples it offers. */
  async function expectRxc(): Promise<void> {
    expect(compiledAs(session.heard)).toBe('redextape_c')
    expect(stored()?.language).toBe('redextape_c')
    expect(lsp.sent.findLast((m) => m.method === 'didOpen')).toEqual({
      method: 'didOpen',
      uri: SOURCE_URIS.redextape_c,
      languageId: 'redextape_c',
      text: text(view),
    })
    await until(() => colourOf('nat') === 'tok-keyword', 'rxC’s colours')
    await userEvent.click(examplesButton())
    expect(languageChoice('redextape_c').getAttribute('aria-checked')).toBe('true')
    await userEvent.keyboard('{Escape}')
  }

  it('keeps an edited rxC program as rxC', async () => {
    await pickExample('fact', 'redextape_c')
    const edited = example('fact', 'redextape_c').text.replace('fact(4)', 'fact(3)')
    const at = text(view).indexOf('4')
    view.dispatch({ changes: { from: at, to: at + 1, insert: '3' } })
    await until(() => stored()?.text === edited, 'the edit, stored')
    view = await mount()
    expect(text(view)).toBe(edited)
    await runsTo('6')
    await expectRxc()
  }, 60_000)

  it('opens a whole link to an rxC program as rxC, with its views', async () => {
    await pickExample('sum-to', 'redextape_c')
    await userEvent.click(document.querySelector('[data-leaf="asm-0"] button.view-close') as HTMLElement)
    await until(() => host('asm-0') === null, 'the asm view to close')
    const views = mounted()
    await runsTo('15')
    await userEvent.click(shareButton())
    await until(() => shareLinkField()?.value.includes('#s='), 'the link')
    const link = new URL(shareLinkField().value).hash
    shareMenu().hidePopover()

    await pickExample('fact')
    await viewKey('7')
    await until(() => stored()?.language === 'redextape' && mounted().length > views.length, 'the page elsewhere')
    history.replaceState(null, '', `${location.pathname}${location.search}${link}`)
    view = await mount()
    expect(noticeText()).toBe('opened a shared link')
    expect(text(view)).toBe(example('sum-to', 'redextape_c').text)
    expect(mounted()).toEqual(views)
    await runsTo('15')
    await expectRxc()
  }, 60_000)
})
