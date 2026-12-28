import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { DEBOUNCE_MS } from '../../src/compile'
import { FIRST_LOAD } from '../../src/examples'
import { LAYOUT_STORAGE_KEY, splitLeaf } from '../../src/layout'
import { PROGRAM_STORAGE_KEY, SETTINGS_IN_FLAGS, serializeProgramBesideFlags } from '../../src/program-store'
import { decodeLink, encodeLink } from '../../src/share-link'
import { acceptsLine } from '../../src/view-flags'
import { serializeWorkspace } from '../../src/workspace'
import { type LinkBeforeFlags, linkBeforeFlags } from '../link-before-flags'
import { mount } from './examples-fixture'
import {
  controlIn,
  encodingShown,
  fourViews,
  fourViewWorkspace,
  holdTimers,
  host,
  lineOf,
  mounted,
  noticeText,
  paneByLeaf,
  pressToggle,
  segments,
  shareButton,
  shareLinkField,
  shareMenu,
  showing,
  sourceBeside,
  stateIdle,
  stepTextOf,
  undoButton,
  until,
} from './harness'

/**
 * **WHAT A LINK DOES TO THE FLAGS OF THE PAGE THAT OPENS IT**, and to the steps it has for runs that the page does not
 * have. The page opens on a link over a stored program and layout, and every other link is pasted into it. ONE MOUNT
 * FOR THE FILE: the page mounted first would go on hearing `hashchange`.
 */

const STORED = 'let x = 2; x + 3'
const PINNED = '--encoding unary --field-width 64'
const FOUR = serializeWorkspace(fourViewWorkspace())

/** A link from before views had flags whose workspace is refused, so that its program opens alone. */
const ALONE: LinkBeforeFlags = {
  program: 'let y = 10; y + 5',
  language: 'redextape',
  encoding: 'binary',
  width: 16,
  workspace: '{}',
  positions: {},
}
const ALONE_LINE = '--encoding binary --field-width 16'

let view: EditorView

/** The program and the TM view's line that a reload now would open on. */
const reload = () => [JSON.parse(localStorage.getItem(PROGRAM_STORAGE_KEY) ?? '').text, lineOf()]

/** Paste `link`, and wait until the page has opened `program`, which it is to. */
async function pasteLink(link: string, program: string): Promise<void> {
  location.hash = link
  await until(() => location.hash === '' && view.state.doc.toString() === program, 'the open')
}
const paste = async (link: LinkBeforeFlags) => pasteLink(await linkBeforeFlags(link), link.program)

/** Run `act` with every compile it schedules held until it ends. */
async function beforeItCompiles(act: () => Promise<void>): Promise<void> {
  const fire = holdTimers(DEBOUNCE_MS)
  let held = 0
  try {
    await act()
  } finally {
    held = fire().held
  }
  expect(held, 'precondition: a compile was held').toBeGreaterThan(0)
}

const undo = () => userEvent.click(undoButton() as HTMLButtonElement)

/** Whether the page has run a program that comes to `value`. */
const runOver = (value: number) => stateIdle() && (segments()[2] ?? '').startsWith(`TM ${value} · `)

/** What storage held of the program and of the flags in the task that opened the start-up link. */
let atStart: unknown[] = []

beforeAll(async () => {
  await page.viewport(1600, 1200)
  localStorage.setItem(PROGRAM_STORAGE_KEY, serializeProgramBesideFlags({ text: STORED }))
  localStorage.setItem(
    LAYOUT_STORAGE_KEY,
    serializeWorkspace({ ...fourViewWorkspace(), flags: { 'tm-0': { kind: 'tm', line: PINNED } } }),
  )
  history.replaceState(null, '', `${location.pathname}${location.search}${await linkBeforeFlags(ALONE)}`)
  await beforeItCompiles(async () => {
    const mounting = mount()
    await until(() => noticeText().startsWith("opened a shared link's program"), 'the open')
    atStart = reload()
    void mounting.then((mounted) => {
      view = mounted
    })
  })
  await until(() => view !== undefined && runOver(15), 'the first compile')
})

describe('the program a link puts in', () => {
  it('is stored with its flags at once, by an open at start-up', () => {
    expect(atStart).toEqual([ALONE.program, ALONE_LINE])
  })

  it('is stored with its flags at once, by an open on the page and by its undo', async () => {
    await beforeItCompiles(async () => {
      const whole: LinkBeforeFlags = { ...ALONE, program: 'let w = 6; w + 1', width: 8, workspace: FOUR }
      await paste(whole)
      expect(reload(), 'a whole link').toEqual([whole.program, '--encoding binary --field-width 8'])
      await undo()
      expect(reload(), 'its undo').toEqual([ALONE.program, ALONE_LINE])
      const alone: LinkBeforeFlags = { ...ALONE, program: 'let z = 3; z + 4', width: 4 }
      await paste(alone)
      expect(reload(), 'a program alone').toEqual([alone.program, '--encoding binary --field-width 4'])
      await undo()
      expect(reload(), 'its undo').toEqual([ALONE.program, ALONE_LINE])
    })
  })
})

describe('a link’s step in a run the page does not have', () => {
  const linked: LinkBeforeFlags = { ...ALONE, encoding: 'unary', width: null, positions: { tm: 3 } }

  /** The TM view brought back, on its kind's default run, stands where a run opens. */
  async function tmStandsAtItsStart(): Promise<void> {
    await until(() => runOver(9), 'the link’s runs')
    await pressToggle('tm')
    await until(() => mounted().includes('tm-0') && stepTextOf('tm-0') !== '', 'the TM view back')
    expect(encodingShown(), 'precondition: not the link’s run').toBe('symbolic')
    expect(stepTextOf('tm-0')).toMatch(/^step 0\b/)
  }

  it('is not given to the run it has in its place', async () => {
    const workspace = serializeWorkspace({
      ...fourViewWorkspace(),
      tree: sourceBeside('rxm-0', 'rxm'),
      focused: 'rxm-0',
    })
    await paste({ ...linked, program: 'let a = 4; a + 5', workspace })
    await tmStandsAtItsStart()
  })

  it('goes with the view whose run it was, closed before that run compiled', async () => {
    await beforeItCompiles(async () => {
      await paste({ ...linked, program: 'let b = 4; b + 5', workspace: FOUR })
      await userEvent.click(host('tm-0')?.querySelector('.view-close') as HTMLElement)
      await until(() => !mounted().includes('tm-0'), 'the TM view closed')
    })
    await tmStandsAtItsStart()
  })
})

describe('a link with its views’ flags', () => {
  const UNARY = '--encoding unary'
  const own = { ...SETTINGS_IN_FLAGS, language: 'redextape' } as const

  it('opens each view at its flags and at its step, and its undo puts back the page’s', async () => {
    const before = reload()
    const workspace = serializeWorkspace({ ...fourViewWorkspace(), flags: { 'tm-0': { kind: 'tm', line: UNARY } } })
    const program = 'let c = 5; c + 6'
    await pasteLink(await encodeLink({ ...own, program, workspace, positions: { tm: 3 } }), program)
    await until(() => runOver(11) && /^step 3\b/.test(stepTextOf('tm-0')), 'the link’s run at its step')
    expect(encodingShown()).toBe('unary')
    expect(reload()).toEqual([program, UNARY])
    await undo()
    expect(reload()).toEqual(before)
  })

  it('has its views show the last program until its own compiles, though it had none of their runs', async () => {
    const line = '--encoding unary --field-width 32'
    const workspace = serializeWorkspace({ ...fourViewWorkspace(), flags: { 'tm-0': { kind: 'tm', line } } })
    await until(() => stateIdle() && showing('tm-0').tapes !== '', 'precondition: a machine on screen')
    const before = showing('tm-0').tapes
    await beforeItCompiles(async () => {
      const program = 'let f = 8; f + 9'
      await pasteLink(await encodeLink({ ...own, program, workspace, positions: {} }), program)
      expect(reload(), 'precondition: the link’s own line').toEqual([program, line])
      expect(showing('tm-0').tapes).toBe(before)
      await undo()
    })
  })

  /** Paste a link to `FIRST_LOAD` with an rxm view at `-O0`, at step 5, and one at `-O2`, at `step`. */
  async function pasteTwoRxm(step: number): Promise<void> {
    const workspace = serializeWorkspace({
      ...fourViewWorkspace(),
      tree: splitLeaf(fourViews(), 'rxm-0', 'row', 'pane-7', 'rxm'),
      flags: { 'pane-7': { kind: 'rxm', line: '-O2' } },
    })
    const program = FIRST_LOAD.text
    const link = await encodeLink({ ...own, program, workspace, positions: { rxm: 5 }, steps: { 'pane-7': step } })
    await pasteLink(link, program)
  }

  it('opens two views of a kind each at its flags and at its step, as a link made of them has them', async () => {
    await pasteTwoRxm(9)
    const at = () => [stepTextOf('rxm-0'), stepTextOf('pane-7')]
    await until(() => at().join() === 'step 5 of 84,step 9 of 57', 'each view at its step')
    controlIn(paneByLeaf('pane-7'), '▶')?.click()
    expect(at()).toEqual(['step 5 of 84', 'step 10 of 57'])

    shareButton().click()
    await until(() => (shareLinkField()?.value ?? '') !== '', 'the link')
    const { value } = shareLinkField()
    shareMenu().hidePopover()
    const made = await decodeLink(value.slice(value.indexOf('#')), [], [], acceptsLine)
    expect(made).toMatchObject({ kind: 'whole', positions: { rxm: 5 }, steps: { 'pane-7': 10 } })
    await undo()
  })

  it('names the run of a second view that ends short of its step', async () => {
    await pasteTwoRxm(500)
    await until(() => noticeText().includes('step 500'), 'the notice')
    expect(noticeText()).toBe("the link's rxm (-O2) step 500 is past the end of this run — showing step 57")
    expect(stepTextOf('pane-7')).toMatch(/^step 57\b/)
    await undo()
  })

  it('leaves the page’s flags as they are where its program opens alone', async () => {
    await paste({ ...ALONE, program: 'let d = 6; d + 7', workspace: FOUR })
    expect(lineOf(), 'precondition: neither the link’s encoding nor the default').toBe(ALONE_LINE)
    const program = 'let e = 7; e + 8'
    await pasteLink(await encodeLink({ ...own, program, workspace: '{}', positions: {} }), program)
    expect(noticeText()).toBe(
      "opened a shared link's program — its workspace, compile flags and step positions were left out",
    )
    expect(reload()).toEqual([program, ALONE_LINE])
    await until(() => runOver(15), 'its run')
    expect(encodingShown()).toBe('binary')
  })
})
