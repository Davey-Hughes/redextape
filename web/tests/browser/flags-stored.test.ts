import { afterAll, beforeEach, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { DEBOUNCE_MS } from '../../src/compile'
import { defaultArrangement, LAYOUT_STORAGE_KEY, splitLeaf } from '../../src/layout'
import { PROGRAM_STORAGE_KEY, serializeProgramBesideFlags } from '../../src/program-store'
import { defaultWorkspace, serializeWorkspace, type ViewFlags, type Workspace } from '../../src/workspace'
import { programBeforeFlags } from '../program-before-flags'
import { compileAsm, compileClif, compileTmEncoding, hearSessionWorkers, requestsOf } from './clif-fixture'
import { example, mount, pickExample } from './examples-fixture'
import {
  chooseEncoding,
  encodingShown,
  enterWidth,
  fourViews,
  fourViewWorkspace,
  frames,
  holdTimers,
  host,
  lineOf,
  mounted,
  paneOrThrow,
  pickBinding,
  pressToggle,
  segments,
  sourceBeside,
  splitSame,
  splitVia,
  stateIdle,
  storedLayout,
  tmLeaves,
  undoButton,
  until,
  viewMenu,
  widthShown,
} from './harness'
import { tmAsked } from './own-flags-fixture'

/**
 * **EACH VIEW'S FLAGS LINE, FROM STORAGE TO THE COMPILE AND BACK**: what `✕`, a hidden view, a split, a kind picked in
 * a title and a reload do to it, and what a program stored before there were any becomes. Each case mounts the page on
 * what it stores first.
 */

const SRC = 'let x = 2; x + 3'
const MARKED = serializeProgramBesideFlags({ text: SRC })
const UNARY = '--encoding unary --field-width 64'

/** The page loaded on `program` beside `workspace`, or beside none. */
async function open(program: string, workspace: Workspace | null): Promise<void> {
  localStorage.setItem(PROGRAM_STORAGE_KEY, program)
  if (workspace === null) localStorage.removeItem(LAYOUT_STORAGE_KEY)
  else localStorage.setItem(LAYOUT_STORAGE_KEY, serializeWorkspace(workspace))
  await mount()
  await until(() => segments().length > 0, 'the results')
}

const onTm = (...lines: [leaf: string, line: string][]): Readonly<Record<string, ViewFlags>> =>
  Object.fromEntries(lines.map(([leaf, line]): [string, ViewFlags] => [leaf, { kind: 'tm', line }]))
const flags = () => storedLayout<{ flags?: Record<string, ViewFlags> }>().flags ?? {}
const tmSegment = () => segments()[2] ?? ''
const SYMBOLIC_RUN = /^TM 5 · [\d,]+ transitions$/
const UNARY_RUN = /^TM 5 · [\d,]+ transitions · width 64 \(pinned\)$/
/** The results line's TM run, once the page has gone to one that reads as `run`. */
const tmRuns = (run: RegExp, what: string) => until(() => stateIdle() && run.test(tmSegment()), what)
const close = (leaf: string) => userEvent.click(host(leaf)?.querySelector('.view-close') as HTMLElement)

const ear = hearSessionWorkers()
afterAll(() => ear.restore())
beforeEach(async () => {
  await page.viewport(1600, 1200)
})

describe('a view’s flags', () => {
  it('are what its menu writes, on that view alone, and a reload keeps them', async () => {
    await open(MARKED, { ...fourViewWorkspace(), flags: {} })
    expect(encodingShown(), 'precondition: the default').toBe('symbolic')
    splitSame('tm-0', 'row')
    await until(() => tmLeaves().length === 2, 'a second TM view')
    const [, second] = tmLeaves() as [string, string]
    await chooseEncoding('unary')
    await enterWidth('64')
    const runs = () =>
      segments()
        .filter((s) => s.startsWith('TM'))
        .map((s) => s.replace(/ \(--.*?\)/, ''))
    const both = [expect.stringMatching(UNARY_RUN), expect.stringMatching(SYMBOLIC_RUN)]
    expect(runs()).toEqual(both)
    expect(flags()).toEqual(onTm(['tm-0', UNARY]))
    expect(JSON.parse(localStorage.getItem(PROGRAM_STORAGE_KEY) ?? '')).toEqual(JSON.parse(MARKED))

    await mount()
    await until(() => stateIdle() && runs().length === 2, 'both runs again')
    expect(runs()).toEqual(both)
    expect([widthShown(), widthShown(second)]).toEqual(['64', 'none'])
  })

  it('go with the view ✕ closes, and the kind’s run is then its default’s', async () => {
    await open(MARKED, { ...fourViewWorkspace(), flags: onTm(['tm-0', UNARY]) })
    await tmRuns(UNARY_RUN, 'precondition: the stored flags’ run')
    await close('tm-0')
    await tmRuns(SYMBOLIC_RUN, 'the default run')
    expect(lineOf('tm-0')).toBeUndefined()
    await pressToggle('tm')
    await until(() => mounted().includes('tm-0'), 'the TM view back')
    expect(encodingShown()).toBe('symbolic')
  })

  it('stay with the other views of the kind when one is closed', async () => {
    const tree = splitLeaf(fourViews(), 'tm-0', 'row', 'pane-7', 'tm')
    await open(MARKED, { ...fourViewWorkspace(), tree, flags: onTm(['tm-0', UNARY], ['pane-7', UNARY]) })
    const from = ear.heard.length
    await close('tm-0')
    await until(() => tmLeaves().length === 1, 'one TM view')
    await frames()
    expect(flags()).toEqual(onTm(['pane-7', UNARY]))
    expect(widthShown('pane-7')).toBe('64')
    expect([tmAsked(ear, from), tmSegment()]).toEqual([[], expect.stringMatching(UNARY_RUN)])
  })

  it('are kept while the view is hidden, and its kind goes on running at them', async () => {
    await open(MARKED, { ...fourViewWorkspace(), flags: onTm(['tm-0', UNARY]) })
    const from = ear.heard.length
    await pressToggle('tm')
    await until(() => !mounted().includes('tm-0'), 'the TM view hidden')
    await frames()
    expect(lineOf('tm-0')).toBe(UNARY)
    expect([tmAsked(ear, from), tmSegment()]).toEqual([[], expect.stringMatching(UNARY_RUN)])
    await mount()
    await tmRuns(UNARY_RUN, 'the hidden view’s run after a reload')
    await pressToggle('tm')
    await until(() => mounted().includes('tm-0'), 'the TM view back')
    expect([encodingShown(), widthShown()]).toEqual(['unary', '64'])
  })

  it('are copied from the view a split is made of, and are its kind’s default where that is of another kind', async () => {
    const tree = splitLeaf(fourViews(), 'tm-0', 'column', 'pane-7', 'tm')
    const lines = onTm(['tm-0', UNARY], ['pane-7', '--encoding binary'])
    await open(MARKED, { ...fourViewWorkspace(), tree, flags: lines })
    splitSame('pane-7', 'row')
    await until(() => tmLeaves().length === 3, 'another view of the second')
    const copy = tmLeaves().find((leaf) => leaf !== 'tm-0' && leaf !== 'pane-7') as string
    expect(lineOf(copy)).toBe('--encoding binary')
    splitVia('rxm-0', 'row', 'tm')
    await until(() => tmLeaves().length === 4, 'a TM view beside the rxm view')
    const added = tmLeaves().find((leaf) => !['tm-0', 'pane-7', copy].includes(leaf)) as string
    expect(lineOf(added)).toBeUndefined()
  })

  it('are put back, each view its own, by the undo of an example picked', async () => {
    const tree = splitLeaf(fourViews(), 'tm-0', 'column', 'pane-7', 'tm')
    const lines = onTm(['tm-0', UNARY], ['pane-7', '--encoding binary'])
    await open(MARKED, { ...fourViewWorkspace(), tree, flags: lines })
    await pickExample('sum-to')
    expect(flags(), 'a pick keeps each view’s encoding and no width').toMatchObject(
      onTm(['tm-0', '--encoding unary'], ['pane-7', '--encoding binary']),
    )
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(flags()).toMatchObject(lines)
    const runs = () => segments().filter((s) => s.startsWith('TM ('))
    await until(() => stateIdle() && runs().length === 2, 'the program’s two runs back')
    expect(runs()).toEqual([
      expect.stringMatching(/^TM \(--encoding unary --field-width 64\) 5 · .* · width 64 \(pinned\)$/),
      expect.stringMatching(/^TM \(--encoding binary\) 5 · /),
    ])
  })

  it('are stored with the program they are for, by a pick and by its undo, before either compiles', async () => {
    await open(MARKED, { ...fourViewWorkspace(), flags: onTm(['tm-0', UNARY]) })
    const reload = () => [JSON.parse(localStorage.getItem(PROGRAM_STORAGE_KEY) ?? '').text, lineOf('tm-0')]
    const fire = holdTimers(DEBOUNCE_MS)
    let held = 0
    try {
      await pickExample('sum-to')
      expect(reload()).toEqual([example('sum-to').text, '--encoding unary'])
      await userEvent.click(undoButton() as HTMLButtonElement)
      expect(reload()).toEqual([SRC, UNARY])
    } finally {
      held = fire().held
    }
    expect(held, 'precondition: no compile was posted').toBeGreaterThan(0)
  })

  it('go with a view that reset preset takes away, and the default view of the kind has none', async () => {
    await open(MARKED, {
      ...fourViewWorkspace(),
      tree: sourceBeside('pane-7', 'tm'),
      focused: 'pane-7',
      flags: onTm(['pane-7', UNARY]),
    })
    await tmRuns(UNARY_RUN, 'precondition: the stored flags’ run')
    document.querySelector<HTMLButtonElement>('#reset-preset')?.click()
    await until(() => mounted().includes('tm-0'), 'the default views')
    expect(flags()).toEqual({})
    await tmRuns(SYMBOLIC_RUN, 'the default run')
  })

  it('come back with a view switched to another kind and back', async () => {
    await open(MARKED, { ...fourViewWorkspace(), flags: onTm(['tm-0', UNARY]) })
    pickBinding('tm-0', 'rxm')
    await tmRuns(SYMBOLIC_RUN, 'the default run, with no TM view')
    pickBinding('tm-0', 'tm')
    await tmRuns(UNARY_RUN, 'the run it had')
    expect([encodingShown(), widthShown()]).toEqual(['unary', '64'])
  })

  it('lose a width to the symbolic machine for good', async () => {
    await open(MARKED, { ...fourViewWorkspace(), flags: onTm(['tm-0', UNARY]) })
    await chooseEncoding('symbolic')
    await tmRuns(SYMBOLIC_RUN, 'the symbolic run')
    await chooseEncoding('unary')
    await tmRuns(/ · width \d+$/, 'the unary run at auto')
    expect(widthShown()).toBe('auto')
    expect(lineOf('tm-0')).toBe('--encoding unary')
  })
})

describe('a program stored before views had flags', () => {
  /** Every kind of view but llvm, whose settings such a program has none of. */
  const workspace = (): Workspace => ({
    ...defaultWorkspace('wide'),
    tree: defaultArrangement(['source', 'tm', 'clif', 'asm'], 'wide'),
  })
  const old = programBeforeFlags({
    text: SRC,
    encoding: 'unary',
    width: 64,
    listing: 'optimized',
    asmTarget: 'arm64',
    asmListing: 'optimized',
  })

  it('opens as it ran, and its settings are its views’ flags from then on', async () => {
    const from = ear.heard.length
    await open(old, workspace())
    const compile = requestsOf(ear.heard.slice(from), 'compile').at(-1)
    expect(compile?.legs.find(({ view }) => view === 'tm')?.flags).toBe(UNARY)
    expect(compileClif(compile)).toBe('optimized')
    expect(compileAsm(compile)).toEqual({ emitter: 'clif', target: 'arm64', listing: 'optimized' })
    expect([encodingShown(), widthShown()]).toEqual(['unary', '64'])
    expect(viewMenu(paneOrThrow('clif-0')), 'precondition: the clif view').not.toBeNull()
    expect(flags()).toEqual({
      'tm-0': { kind: 'tm', line: UNARY },
      'clif-0': { kind: 'clif', line: '--cranelift-opt speed' },
      'asm-0': { kind: 'asm', line: '--cranelift-opt speed --target arm64' },
    })
    expect(JSON.parse(localStorage.getItem(PROGRAM_STORAGE_KEY) ?? '')).toEqual(JSON.parse(MARKED))
  })

  it('gives nothing to a workspace that has flags', async () => {
    await open(old, { ...fourViewWorkspace(), flags: {} })
    expect(encodingShown()).toBe('symbolic')
    expect(tmSegment()).toMatch(SYMBOLIC_RUN)
  })
})

it('a program stored beside flags opens on the defaults where its layout is lost', async () => {
  const from = ear.heard.length
  await open(MARKED, null)
  expect(compileTmEncoding(requestsOf(ear.heard.slice(from), 'compile').at(-1))).toBe('symbolic')
  expect(encodingShown()).toBe('symbolic')
  expect(tmSegment()).toMatch(SYMBOLIC_RUN)
})
