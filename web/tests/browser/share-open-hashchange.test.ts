import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { DEFAULT_ENCODING } from '../../src/examples'
import { splitLeaf } from '../../src/layout'
import type { LanguageId } from '../../src/lsp-protocol'
import { PRESETS, serializeWorkspace } from '../../src/workspace'
import { type LinkBeforeFlags, linkBeforeFlags } from '../link-before-flags'
import { compileTmEncoding, hearSessionWorkers, requestsOf } from './clif-fixture'
import {
  chooseEncoding,
  encodingShown,
  fourViews,
  fourViewWorkspace,
  lambdaLayout,
  noticeText,
  readout,
  SHELL,
  shows,
  stateIdle,
  undoButton,
  until,
} from './harness'
import { stored, workspaceName } from './share-open-hashchange-fixture'
import { userSplit } from './user-event-fixture'

/**
 * **A LINK PASTED INTO AN OPEN PAGE, AND ITS UNDO** — Plan 7 part 6a spec §5.3 and §5.5, heard as `hashchange`. The
 * page opens on `let x: Nat = 40; x + 2` in Explorer, and a second λ view is split off the λ view first, a view the
 * link's tree lacks. A whole link replaces the program and the workspace and builds every view again on the program —
 * the λ view its tree shares too, so it is drawn as the link says; its `undo` puts back the program, the workspace and
 * the view the split added, and goes at the next edit or encoding chosen. A link whose workspace cannot be read opens
 * the program alone; one that cannot be read at all changes nothing; any other fragment is left alone. ONE MOUNT FOR
 * THE FILE, for the reason `app.test.ts` gives.
 *
 * **THE LINKS CARRY SHORT PROGRAMS, NOT EXAMPLES**: no case here is about a recording, and at a tenth of a core,
 * taking in an example's λ frames would hold the page's main thread past the seconds the open's `undo` is offered for.
 */

const LINKED = 'let y = 10; y + 5'
const OTHER = 'let z = 3; z + 4'
/**
 * The Debugger preset, with each part of the workspace the opener's differs in: its λ view drawn as an outline where
 * the opener's is code, so a view kept by the open would show; the inspector shut and the source outline open, the
 * other way round from the opener's; and a second λ view, `pane-2`, the id the opener's next view would take.
 */
const LINK: LinkBeforeFlags = {
  program: LINKED,
  language: 'redextape',
  encoding: 'binary',
  workspace: serializeWorkspace({
    ...fourViewWorkspace(),
    tree: splitLeaf(fourViews(), 'lambda-0', 'row', 'pane-2', 'lambda'),
    switches: PRESETS.debugger,
    display: { 'lambda-0': { layout: 'outline', vars: 'names', map: 'icicle' } },
    inspector: false,
    panels: { source: { outline: true } },
  }),
  positions: {},
}

/** The views on the page, by leaf. */
const leaves = () => [...document.querySelectorAll<HTMLElement>('.pane[data-leaf]')].map((p) => p.dataset.leaf ?? '')
const panelOpen = (where: string) => document.querySelector<HTMLElement>(`${where} .panel`)?.dataset.open

let view: EditorView
let ear: ReturnType<typeof hearSessionWorkers>
/** The newest compile the page posted: its text, its encoding, and its language, which a redextape one leaves out. */
const posted = () => {
  const request = requestsOf(ear.heard, 'compile').at(-1)
  return (
    request && { src: request.src, encoding: compileTmEncoding(request), language: request.language ?? 'redextape' }
  )
}
/** The leaf of the λ view the split added, which the link's tree lacks. */
let added = ''

/** Paste `fragment` into the address bar, as far as the page can tell: a `hashchange`. */
async function paste(fragment: string, until_: () => boolean, what: string): Promise<void> {
  location.hash = fragment
  await until(until_, what)
}

beforeAll(async () => {
  // WIDE ENOUGH TO SPLIT THE LINK'S λ VIEW: a split halves the view, the app refuses one that leaves a view under
  // `MIN_VIEW_PX` (`layout.ts`), and the link's λ view shares half its row with `pane-2`. The width leaves the halves
  // some room over that floor, so a page that gives the views a little less room still admits the split. The runner's
  // default 896 px height is kept.
  await page.viewport(1700, 896)
  ear = hearSessionWorkers()
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(() => stateIdle() && readout() === 3, 'the first compile')
  // A SECOND λ VIEW, SPLIT OFF THE λ VIEW: one the link's tree lacks.
  added = (await userSplit('lambda-0', 'same')) ?? ''
  expect(noticeText(), 'the split of the λ view was refused').toBe('view added — λ')
})

describe('a whole link pasted into an open page', () => {
  it('replaces the program and its encoding, and clears the fragment', async () => {
    expect(leaves(), 'precondition: the λ view the split added').toContain(added)
    await until(() => lambdaLayout() !== 'flat', 'the λ tree')
    expect(lambdaLayout()).toBe('code')
    await paste(await linkBeforeFlags(LINK), () => noticeText() === 'opened a shared link', 'the open')
    expect(view.state.doc.toString()).toBe(LINKED)
    expect(encodingShown()).toBe('binary')
    expect(location.hash).toBe('')
    expect(undoButton()?.textContent).toBe('undo')
  })

  it("replaces the workspace, building every view again on the program in the link's display", async () => {
    expect(workspaceName()).toBe('Debugger ▾')
    expect(document.querySelector<HTMLElement>('#step-bar')?.hidden).toBe(false)
    expect(leaves()).toEqual(['source', 'lambda-0', 'pane-2', 'rxm-0', 'tm-0'])
    expect(shows('lambda-0')).toBe('lambda')
    // THE λ VIEW'S LEAF AND KIND SURVIVE THE OPEN, AND IT WAS ON THE PROGRAM: only a rebuild shows the link's display.
    // **READ ONCE ITS TREE HAS ARRIVED**: until a step's tree lands, the view is drawn `flat` whatever its display.
    await until(() => lambdaLayout() !== 'flat', 'the λ tree')
    expect(lambdaLayout()).toBe('outline')
    expect(panelOpen('#inspector')).toBe('false')
    expect(panelOpen('[data-leaf="source"]')).toBe('true')
  })

  // **THE UNDO IS USED BEFORE ANY WAIT ON THE LINK'S COMPILE**, which would spend the seconds it is offered for.
  it('puts back the program, the workspace and the view the split added, on undo', async () => {
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe('let x: Nat = 40; x + 2')
    expect(encodingShown()).toBe('unary')
    expect(workspaceName()).toBe('Explorer ▾')
    expect(leaves(), 'the undo put back no view the split added').toContain(added)
    expect(shows(added)).toBe('lambda')
    expect(shows('lambda-0')).toBe('lambda')
    expect(panelOpen('#inspector')).toBe('true')
    expect(panelOpen('[data-leaf="source"]')).toBe('false')
    expect(noticeText()).toBe('put back the program and the workspace')
    expect(document.activeElement).toBe(view.contentDOM)
    await until(() => lambdaLayout() !== 'flat', 'the λ tree')
    expect(lambdaLayout()).toBe('code')
    await until(() => stateIdle() && readout() === 3, 'the program’s compile')
  })

  it('withdraws the undo at the next edit that changes the program', async () => {
    await paste(await linkBeforeFlags(LINK), () => undoButton() !== null, 'the open')
    view.dispatch({ changes: { from: view.state.doc.length, insert: '\n' } })
    expect(undoButton()).toBeNull()
  })

  it('withdraws the undo at the next encoding chosen', async () => {
    await paste(await linkBeforeFlags({ ...LINK, program: OTHER }), () => undoButton() !== null, 'the open')
    await chooseEncoding('unary', { wait: false })
    expect(undoButton()).toBeNull()
    await until(() => stateIdle() && readout() > 0, 'the compile under unary')
  })

  // THE LINK'S TREE HOLDS `pane-2`, THE ID THE OPENER'S NEXT VIEW WOULD HAVE TAKEN: the next is minted past it.
  it("adds a view beside a link's views without taking an id its tree holds", async () => {
    // **THE PAGE IS ON `OTHER`, AS THE CASE ABOVE LEFT IT, SO ONLY THIS OPEN PUTS `LINKED` IN THE EDITOR.** That case's
    // open put `pane-2` on the page already, so a wait on it would let this open land in the middle of the gesture.
    expect(view.state.doc.toString()).toBe(OTHER)
    await paste(await linkBeforeFlags(LINK), () => view.state.doc.toString() === LINKED, 'the open')
    const added = await userSplit('lambda-0', 'lambda')
    expect(noticeText(), 'the split of the link’s λ view was refused').not.toMatch(/^no room to split /)
    expect(added, 'the split added no view under an id of its own').not.toBeNull()
    expect(leaves().filter((l) => l === 'pane-2')).toHaveLength(1)
  })

  /**
   * **ANOTHER OPEN TAKES THE UNDO'S PLACE**: its `undo` puts back what that open replaced, which is the earlier link's
   * program, and not what the earlier one did. **THE PAGE STARTS ON A PROGRAM NEITHER LINK HOLDS**, so the two are told
   * apart, and each paste waits for the program only its own open puts in the editor. Two links whose reads overlap are
   * `share-open-latest.test.ts`'s case, not this one.
   */
  it('offers the later open’s undo when a second link opens', async () => {
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: 'let x: Nat = 40; x + 2' } })
    await paste(await linkBeforeFlags(LINK), () => view.state.doc.toString() === LINKED, 'the first open')
    await paste(
      await linkBeforeFlags({ ...LINK, program: OTHER }),
      () => view.state.doc.toString() === OTHER,
      'the second',
    )
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe(LINKED)
    expect(undoButton()).toBeNull()
  })

  /**
   * **THE ENCODING IS THE LINK'S, NOT ONE EVERY OPEN TAKES.** Every whole link above carries `binary`, so none of them
   * can fail an open that took `binary` whatever its link names. This link carries `unary` onto a page on `binary`. Its
   * `undo` leaves the page as the case above left it, which the cases below start from.
   */
  it('takes a whole link’s encoding where that is neither the page’s nor the one the links above carry', async () => {
    expect(DEFAULT_ENCODING, 'precondition: unary is not the default encoding').not.toBe('unary')
    expect(encodingShown(), 'precondition: the page is on binary').toBe('binary')
    expect(view.state.doc.toString()).toBe(LINKED)
    await paste(
      await linkBeforeFlags({ ...LINK, program: OTHER, encoding: 'unary' }),
      () => noticeText() === 'opened a shared link' && view.state.doc.toString() === OTHER,
      'the open',
    )
    expect(encodingShown()).toBe('unary')
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe(LINKED)
    expect(encodingShown(), 'the page is back where the case above left it').toBe('binary')
  })
})

/**
 * **AN EMPTY PROGRAM OVER AN EMPTY ONE IS NO EDIT**, and in the same language nothing the editor hears at all, but the
 * link's language is the program's all the same, and its encoding the TM view's: a compile is posted in them, and
 * stored, and after the undo one in the page's own.
 */
it.each(['redextape', 'redextape_c'] as const)(
  'compiles a link’s empty %s program over an empty one as the link says, and its undo as the page was',
  async (language) => {
    await chooseEncoding('binary')
    view.dispatch({ changes: { from: 0, to: view.state.doc.length } })
    await until(() => stored()?.text === '', 'the empty program’s compile')
    expect(stored()?.language, 'precondition').toBe('redextape')
    expect(posted()?.encoding, 'precondition').toBe('binary')
    const link: LinkBeforeFlags = { ...LINK, program: '', language, encoding: 'unary' }
    await paste(await linkBeforeFlags(link), () => noticeText() === 'opened a shared link', 'the open')
    await until(() => posted()?.encoding === 'unary', 'the link’s compile')
    expect(stored()).toMatchObject({ text: '', language })
    expect(posted()).toEqual({ src: '', encoding: 'unary', language })
    await userEvent.click(undoButton() as HTMLButtonElement)
    await until(() => posted()?.encoding === 'binary', 'the undo’s compile')
    expect(stored()).toMatchObject({ text: '', language: 'redextape' })
    expect(posted()).toEqual({ src: '', encoding: 'binary', language: 'redextape' })
    // A PROGRAM THAT RUNS, which the cases below wait on.
    view.dispatch({ changes: { from: 0, insert: LINKED } })
  },
)

describe('any other link pasted into an open page', () => {
  it('opens the program alone when the workspace cannot be read, and undo puts back the program alone', async () => {
    await until(() => stateIdle() && readout() > 0, 'the compile')
    const before = view.state.doc.toString()
    const workspace = workspaceName()
    // **THE PAGE IS ON `binary` AND THE LINK IS ON `unary`**, so the encoding on the page after the open is the link's
    // and not the encoding group's own.
    expect(encodingShown()).toBe('binary')
    await paste(
      await linkBeforeFlags({ ...LINK, program: OTHER, encoding: 'unary', workspace: 'not a workspace' }),
      () => noticeText().startsWith("opened a shared link's program"),
      'the open',
    )
    expect(noticeText()).toBe("opened a shared link's program — its workspace and step positions were left out")
    expect(view.state.doc.toString()).toBe(OTHER)
    expect(encodingShown()).toBe('unary')
    expect(workspaceName()).toBe(workspace)
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe(before)
    expect(encodingShown()).toBe('binary')
    expect(noticeText()).toBe('put back the program')
  })

  /** A link from a later build: whole but for a language this one lacks, so nothing is left out for another reason. */
  it('opens the program alone as redextape for a language this build does not know, and says so', async () => {
    const before = view.state.doc.toString()
    const workspace = workspaceName()
    await paste(
      await linkBeforeFlags({ ...LINK, program: OTHER, language: 'redextape_hs' as LanguageId }),
      () => noticeText().startsWith("opened a shared link's program"),
      'the open',
    )
    expect(noticeText()).toBe(
      "opened a shared link's program as redextape — its language is not one this build knows, and its workspace and step positions were left out",
    )
    expect(view.state.doc.toString()).toBe(OTHER)
    expect(workspaceName()).toBe(workspace)
    // BY ITS ENCODING TOO: the case above can have posted the same text, under `unary`.
    await until(() => posted()?.src === OTHER && posted()?.encoding === 'binary', 'the link’s compile')
    expect(posted()).toEqual({ src: OTHER, encoding: 'binary', language: 'redextape' })
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe(before)
    expect(noticeText()).toBe('put back the program')
  })

  // **A BARE `#s=` IS THE LIKELIEST CUT PASTE.** Before the case below, so the notice it waits for is not that case's.
  it('changes nothing for a link with nothing after `#s=`, and says so', async () => {
    const before = view.state.doc.toString()
    expect(noticeText()).toBe('put back the program')
    await paste('#s=', () => noticeText() === 'this link could not be read — nothing was changed', 'it')
    expect(view.state.doc.toString()).toBe(before)
    expect(undoButton()).toBeNull()
    expect(location.hash).toBe('')
  })

  it('changes nothing for a link that cannot be read, and says so', async () => {
    const before = view.state.doc.toString()
    // **THE NOTICE IS THE SAME AS THE CASE ABOVE'S**, so the open is waited for by the fragment it clears as well.
    await paste(
      '#s=not*a*link',
      () => location.hash === '' && noticeText() === 'this link could not be read — nothing was changed',
      'it',
    )
    expect(view.state.doc.toString()).toBe(before)
    expect(undoButton()).toBeNull()
    expect(location.hash).toBe('')
  })

  it('leaves a fragment that is not a link alone', async () => {
    const said = noticeText()
    location.hash = '#section'
    await new Promise<void>((resolve) => addEventListener('hashchange', () => resolve(), { once: true }))
    expect(location.hash).toBe('#section')
    expect(noticeText()).toBe(said)
    history.replaceState(null, '', `${location.pathname}${location.search}`)
  })
})
