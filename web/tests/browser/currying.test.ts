import type { EditorView } from '@codemirror/view'
import { afterAll, beforeAll, describe, expect, it, onTestFinished } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { n } from '../../src/format'
import { PROGRAM_STORAGE_KEY } from '../../src/program-store'
import { EXTEND_STEPS } from '../../src/protocol'
import { serializeWorkspace } from '../../src/workspace'
import { linkBeforeFlags } from '../link-before-flags'
import { STEP_CAP } from './capped-steps'
import { capSessionWorkers, compiledAs, hearSessionWorkers, requestsOf } from './clif-fixture'
import { CAPPED_MS, example, messagesIn, mount, pickExample, redo, runsTo, undo } from './examples-fixture'
import {
  chooseEncoding,
  chooseOption,
  clickWorkspaceItem,
  controlName,
  fourViewWorkspace,
  frames,
  host,
  inNormalMode,
  linkAt,
  linkStatus,
  menuOf,
  moreOf,
  noticeText,
  rect,
  results,
  retype,
  segments,
  shareButton,
  shareLinkField,
  shareMenu,
  sourceLinked,
  sourcePane,
  stateIdle,
  stepOfLine,
  stepTextOf,
  storeFourViews,
  text,
  undoButton,
  until,
} from './harness'
import { hearLsp, SOURCE_URIS } from './lsp-ear'
import { stored } from './share-open-hashchange-fixture'

/**
 * **HOW AN rxML PROGRAM'S FUNCTIONS TAKE THEIR ARGUMENTS, CHOSEN IN THE SOURCE VIEW'S `⋯`**: what it changes, what
 * keeps it, and that the menu, the compiles, storage and the language server never differ on it. rxML's `map and fold`
 * tells the modes apart by its TM, which stops at a cap curried and ends at 9 all at once. ONE MOUNT FOR THE FILE BUT
 * FOR THE RELOADS, for the reason `app.test.ts` gives.
 */

/** `add` passed as a function of one argument and called with two: it runs curried, and is refused all at once. */
const R1 = 'let apply1 g = g 1\nlet add a b = a + b\nlet main = apply1 add 2'
const R1_REFUSED = ['this function takes 1 argument(s) but 2 were supplied']

let view: EditorView
let lsp: ReturnType<typeof hearLsp>
let session: ReturnType<typeof hearSessionWorkers>

/** The `functions` group in the source view's `⋯`, or `null` where the menu holds none. */
const group = () => menuOf(moreOf(sourcePane())).querySelector<HTMLElement>('.view-menu-group[aria-label="functions"]')
const shown = () => group()?.querySelector<HTMLElement>('[role="radio"][aria-checked="true"]')?.dataset.value
const lastCompile = () => requestsOf(session.heard, 'compile').at(-1)
const messages = () => messagesIn(view)
/** The diagnostics of the rxML document since `from` was `lsp.published.length`, an entry for each answer. */
const answers = (from: number) =>
  lsp.published.slice(from).flatMap((p) => (p.uri === SOURCE_URIS.redextape_ml ? [p.messages] : []))

/** Choose `mode` as a user does, leaving the menu shut. */
async function choose(mode: string): Promise<void> {
  const more = moreOf(sourcePane())
  await userEvent.click(more)
  await until(() => menuOf(more).matches(':popover-open'), 'the source view’s menu to open')
  await userEvent.click(group()?.querySelector(`[role="radio"][data-value="${mode}"]`) as HTMLButtonElement)
  await userEvent.keyboard('{Escape}')
  await until(() => !menuOf(more).matches(':popover-open'), 'the source view’s menu to shut')
}

/** The mode as each of its readers has it: what is shown, compiled and stored, and what the server was last told. */
const modes = () => ({
  shown: shown(),
  compiled: lastCompile()?.currying ?? 'curried',
  stored: stored()?.currying,
  server: lsp.told.at(-1)?.currying,
})
const everywhere = (mode: string) => ({ shown: mode, compiled: mode, stored: mode, server: mode })

/** The strip's segments by their tooltips, which say whole what the strip cuts or says shorter. */
const line = () => [...document.querySelectorAll<HTMLElement>('#results .segment')].map((s) => s.title)
const tm = () => line()[2] ?? ''
/** What the strip says of the TM to do about a cap, for a curried program alone: in its line, and whole. */
const DRAWN = 'curried — try “all at once”'
const HINT = `${DRAWN} in the source view’s ⋯`
/** The strip's TM segment for a curried program whose TM stopped at a cap after `steps` transitions. */
const curriedAt = (steps: number) =>
  new RegExp(`^TM not finished · stopped after ${n(steps)} transitions at a cap · width \\d+ · ${HINT}$`)
/**
 * Wait for `map and fold`'s TM to end at its value, as it does all at once alone. **LONG ENOUGH FOR THE CURRIED COMPILE
 * TOO**, which a choice made slowly after the pick leaves to finish first.
 */
const tmEnds = () => until(() => stateIdle() && tm().startsWith('TM 9'), 'the TM to come to 9', CAPPED_MS)

/** rxML's `map and fold`, all at once. */
async function mapFoldAllAtOnce(): Promise<void> {
  await pickExample('map-fold', 'redextape_ml')
  await choose('all-at-once')
  await tmEnds()
}
/** The fragment of the link `share` makes of `map and fold` all at once, with `fact` put in its place since. */
async function mapFoldLink(): Promise<string> {
  await mapFoldAllAtOnce()
  await userEvent.click(shareButton())
  await until(() => shareLinkField()?.value.includes('#s='), 'the link')
  const { hash } = new URL(shareLinkField().value)
  shareMenu().hidePopover()
  await pickExample('fact')
  await runsTo('24')
  return hash
}

beforeAll(async () => {
  lsp = hearLsp()
  session = hearSessionWorkers()
  await page.viewport(1280, 800)
  view = await mount()
}, 30_000)

afterAll(() => session.restore())

describe('the source view’s functions setting', () => {
  it('opens an rxML example curried, and runs it again all at once, whose TM ends', async () => {
    await pickExample('map-fold', 'redextape_ml')
    await runsTo('9', CAPPED_MS)
    expect(modes()).toEqual(everywhere('curried'))
    expect(lastCompile(), 'a curried compile carries no mode').not.toHaveProperty('currying')
    expect(tm()).toMatch(curriedAt(5_000_000))
    expect(segments()[2]).toMatch(new RegExp(`^TM not finished · .* · ${DRAWN}$`))
    const strip = rect(document.querySelector('.strip')).height
    const from = requestsOf(session.heard, 'compile').length

    await choose('all-at-once')
    await tmEnds()
    expect(segments()[2]).not.toContain('curried')
    expect(strip, 'the longer line on one row too').toBe(rect(document.querySelector('.strip')).height)
    expect(modes()).toEqual(everywhere('all-at-once'))
    expect(requestsOf(session.heard, 'compile').slice(from), 'one choice, one compile').toHaveLength(1)
    expect(text(view)).toBe(example('map-fold', 'redextape_ml').text)
  }, 60_000)

  it('is named and described in the menu, beside its two choices', async () => {
    await pickExample('fact', 'redextape_ml')
    const more = moreOf(sourcePane())
    // OPEN, as a reader meets it: a hidden element has no accessible name.
    await userEvent.click(more)
    await until(() => menuOf(more).matches(':popover-open'), 'the source view’s menu to open')
    expect(group()).toHaveAccessibleName('functions')
    expect(group()).toHaveAccessibleDescription(
      'how the program’s functions take their arguments; a choice recompiles the program',
    )
    expect([...(group() as HTMLElement).querySelectorAll('[role="radio"]')].map((r) => r.textContent)).toEqual([
      'curried',
      'all at once',
    ])
    await userEvent.keyboard('{Escape}')
  })

  it('is offered for rxML alone', async () => {
    for (const [language, offered] of [
      ['redextape_c', false],
      ['redextape_ml', true],
      ['redextape', false],
    ] as const) {
      await pickExample('fact', language)
      expect(group() !== null, language).toBe(offered)
    }
  })

  it('does nothing when the mode in force is chosen', async () => {
    await pickExample('fact', 'redextape_ml')
    await runsTo('24')
    const told = lsp.told.length
    const asked = requestsOf(session.heard, 'compile').length
    await choose('curried')
    // A COMPILE SCHEDULED LEAVES `idle` AT ONCE, so none is on its way.
    expect(stateIdle()).toBe(true)
    expect(requestsOf(session.heard, 'compile')).toHaveLength(asked)
    expect(lsp.told).toHaveLength(told)
  })

  /**
   * The text stays as it is, and what the construct was known by in the program before means nothing in the new one.
   */
  it('clears the link mark, though the text it is on is the same', async () => {
    await pickExample('fact', 'redextape_ml')
    await runsTo('24')
    linkAt(view, text(view).indexOf('*'))
    expect(sourceLinked(), 'precondition: a construct is pinned').toMatch(/^n \* fact/)
    const compiled = lastCompile()
    await choose('all-at-once')
    await until(() => lastCompile() !== compiled && stateIdle(), 'the compile the choice asks for')
    expect(text(view)).toBe(example('fact', 'redextape_ml').text)
    expect([sourceLinked(), linkStatus()]).toEqual([null, ''])
  })

  it('withdraws a pick’s undo, which would put back the program as it ran', async () => {
    await pickExample('fact', 'redextape_ml')
    expect(undoButton(), 'precondition: the pick offers its undo').not.toBeNull()
    await choose('all-at-once')
    expect(undoButton()).toBeNull()
    expect(noticeText()).toBe('')
  })

  it('withdraws a link’s undo too', async () => {
    location.hash = await linkBeforeFlags({
      program: R1,
      language: 'redextape_ml',
      encoding: 'unary',
      workspace: serializeWorkspace(fourViewWorkspace()),
      positions: {},
    })
    await until(() => noticeText() === 'opened a shared link', 'the link to open')
    expect(undoButton(), 'precondition: the link offers its undo').not.toBeNull()
    await choose('all-at-once')
    expect(undoButton()).toBeNull()
    expect(noticeText()).toBe('')
  })
})

/** **THE SERVER CHECKS A PROGRAM AS IT WILL RUN**, so it has to be told the mode, and told again when it restarts. */
describe('the diagnostics of an rxML program', () => {
  it('refuse R1 all at once and pass it curried, on a restarted server too', async () => {
    await pickExample('fact', 'redextape_ml')
    await runsTo('24')
    retype(view, R1)
    await runsTo('3')
    expect(messages()).toEqual([])

    await choose('all-at-once')
    await until(() => messages().length > 0, 'R1’s diagnostics')
    expect(messages()).toEqual(R1_REFUSED)

    const from = lsp.published.length
    const told = lsp.told.length
    lsp.crash()
    await until(() => lsp.published.length > from, 'the new server’s diagnostics')
    expect(lsp.told.slice(told)).toEqual([{ method: 'initialize', currying: 'all-at-once' }])
    expect(lsp.published.slice(from)).toEqual([{ uri: SOURCE_URIS.redextape_ml, messages: R1_REFUSED }])

    await choose('curried')
    await until(() => messages().length === 0, 'no diagnostics')
    await runsTo('3')
  })

  /**
   * **THE MODE REACHES THE SERVER BEFORE THE TEXT IT GOES WITH**, or a program put in place of another in a different
   * mode would first be checked in that one, and be flagged for what is no error in its own.
   */
  it('never refuse a curried R1 that a link puts in place of a program run all at once', async () => {
    const before = lsp.published.length
    await pickExample('fact', 'redextape_ml')
    await choose('all-at-once')
    await runsTo('24')
    // OR ONE STILL ON ITS WAY WOULD BE TAKEN FOR AN ANSWER TO THE LINK.
    await until(() => answers(before).length >= 2, 'the server’s answers to the pick and to the mode')
    const from = lsp.published.length
    location.hash = await linkBeforeFlags({
      program: R1,
      language: 'redextape_ml',
      encoding: 'unary',
      workspace: serializeWorkspace(fourViewWorkspace()),
      positions: {},
    })
    await runsTo('3')
    // TWO, SINCE THE SERVER ANSWERS A CHANGE OF MODE AND A CHANGE OF TEXT EACH WITH THE DIAGNOSTICS OF WHAT IT HOLDS.
    await until(() => answers(from).length >= 2, 'the server’s answers')
    expect(answers(from)).toEqual([[], []])
  })
})

describe('the program’s mode', () => {
  it('is put back by a pick’s undo', async () => {
    await mapFoldAllAtOnce()
    await pickExample('fact', 'redextape_ml')
    expect(shown(), 'the pick opens curried').toBe('curried')
    // BEFORE ANY WAIT ON THE PICK'S COMPILE, which could spend the seconds its undo is offered for.
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(text(view)).toBe(example('map-fold', 'redextape_ml').text)
    await tmEnds()
    expect(modes()).toEqual(everywhere('all-at-once'))
  }, 60_000)

  it('is kept by a link that opens its program alone', async () => {
    await pickExample('fact')
    await runsTo('24')
    location.hash = await linkBeforeFlags({
      program: example('map-fold', 'redextape_ml').text,
      language: 'redextape_ml',
      currying: 'all-at-once',
      encoding: 'unary',
      workspace: 'not a workspace',
      positions: {},
    })
    await until(() => noticeText().startsWith("opened a shared link's program"), 'the link to open')
    await tmEnds()
    expect(modes()).toEqual(everywhere('all-at-once'))
  }, 60_000)

  it('is kept by a share link that is pasted, with the language', async () => {
    location.hash = await mapFoldLink()
    await until(() => noticeText() === 'opened a shared link', 'the link to open')
    await tmEnds()
    expect(compiledAs(session.heard)).toBe('redextape_ml')
    expect(modes()).toEqual(everywhere('all-at-once'))
  }, 90_000)

  /** **ONE THAT NO VIEW COULD SHOW OR CHANGE WOULD STAY WITH THE PROGRAM**, in storage and in every link made of it. */
  it('is not taken from a link to a program in another language', async () => {
    await pickExample('sum-to')
    await runsTo('15')
    location.hash = await linkBeforeFlags({
      program: example('fact').text,
      language: 'redextape',
      currying: 'all-at-once',
      encoding: 'unary',
      workspace: serializeWorkspace(fourViewWorkspace()),
      positions: {},
    })
    await until(() => noticeText() === 'opened a shared link', 'the link to open')
    await runsTo('24')
    expect(group()).toBeNull()
    expect(lastCompile()).not.toHaveProperty('currying')
    expect(localStorage.getItem(PROGRAM_STORAGE_KEY)).not.toContain('currying')
  })

  /** AFTER EVERY CASE THAT PASTES A LINK, for what `mount` says of one pasted once a second app is mounted. */
  it('is kept by a share link that a load opens, with the language', async () => {
    const link = await mapFoldLink()
    history.replaceState(null, '', `${location.pathname}${location.search}${link}`)
    view = await mount()
    expect(noticeText()).toBe('opened a shared link')
    await tmEnds()
    expect(compiledAs(session.heard)).toBe('redextape_ml')
    expect(modes()).toEqual(everywhere('all-at-once'))
  }, 90_000)

  /** A mode a reload would not give back is work not saved, as an encoding is. */
  it('is reported as not saved while storage refuses it, and no longer once it is put back', async () => {
    await pickExample('fact', 'redextape_ml')
    await runsTo('24')
    const setItem = localStorage.setItem
    localStorage.setItem = (key: string, value: string) => {
      if (key !== PROGRAM_STORAGE_KEY) return setItem.call(localStorage, key, value)
      throw new DOMException('full', 'QuotaExceededError')
    }
    try {
      await choose('all-at-once')
      await runsTo('24')
      expect(noticeText()).toMatch(/^the program is not being saved/)
      await choose('curried')
      await runsTo('24')
      expect(noticeText()).toBe('')
    } finally {
      localStorage.setItem = setItem
    }
  })

  it('is kept by a reload, with the language', async () => {
    await mapFoldAllAtOnce()
    view = await mount()
    await tmEnds()
    expect(compiledAs(session.heard)).toBe('redextape_ml')
    expect(modes()).toEqual(everywhere('all-at-once'))
  }, 60_000)
})

/**
 * **THE EDITOR'S HISTORY HOLDS THE MODE WITH THE LANGUAGE**, as the two decide whether the text compiles: a step over a
 * pick brings a program back in the mode it had there, and what is shown, compiled, stored and told to the server is
 * that one.
 */
describe('Mod-z back over a pick', () => {
  it.each([
    ['rxML', 'redextape_ml', '24'],
    ['redextape', 'redextape', '24'],
  ] as const)(
    'of an example in %s, brings the rxML program back all at once everywhere',
    async (_, language, value) => {
      await pickExample('sum-to', 'redextape_ml')
      await choose('all-at-once')
      await runsTo('15')
      await until(() => stored()?.currying === 'all-at-once', 'the mode, stored')
      await pickExample('fact', language)
      await runsTo(value)
      view.focus()
      await undo()
      expect(text(view)).toBe(example('sum-to', 'redextape_ml').text)
      await runsTo('15')
      expect(compiledAs(session.heard)).toBe('redextape_ml')
      expect(modes()).toEqual(everywhere('all-at-once'))
    },
  )

  /**
   * **R1 COMPILES CURRIED ALONE**, and the readout's own words lead to choosing the other mode on the example picked over
   * it. The choice withdraws the pick's `undo`, so the editor's is the way back there is.
   */
  it('brings back a program that only its own mode compiles, and redo the example in the mode chosen for it', async () => {
    const r1IsBack = async (step: () => Promise<void>): Promise<void> => {
      const from = lsp.published.length
      view.focus()
      await step()
      expect(text(view)).toBe(R1)
      await runsTo('3')
      expect(modes()).toEqual(everywhere('curried'))
      await until(() => answers(from).length >= 2, 'the server’s answers to the mode and to the text')
      expect(answers(from), 'R1 never checked all at once').toEqual([[], []])
      expect(messages()).toEqual([])
    }
    await pickExample('fact', 'redextape_ml')
    await runsTo('24')
    retype(view, R1)
    await runsTo('3')
    await mapFoldAllAtOnce()
    expect(undoButton(), 'precondition: no undo but the editor’s').toBeNull()

    await r1IsBack(undo)
    await redo()
    expect(text(view)).toBe(example('map-fold', 'redextape_ml').text)
    await tmEnds()
    expect(modes()).toEqual(everywhere('all-at-once'))

    chooseOption('#keymap', 'vim')
    try {
      await until(() => inNormalMode(view), 'vim’s normal mode')
      await r1IsBack(() => userEvent.keyboard('u'))
    } finally {
      chooseOption('#keymap', 'default')
    }
  }, 90_000)

  /**
   * **WHAT IS CHOSEN FOR THE rxML PROGRAM STAYS ITS OWN**: the redextape program the step reaches is compiled, stored
   * and linked as though no mode had been chosen, and the step forward finds the rxML one as it was.
   */
  it('reaches a redextape program that carries no mode, and redo one that still has it', async () => {
    await pickExample('fact')
    await runsTo('24')
    const before = localStorage.getItem(PROGRAM_STORAGE_KEY)
    await pickExample('sum-to', 'redextape_ml')
    await choose('all-at-once')
    await runsTo('15')
    view.focus()
    await undo()
    await runsTo('24')
    expect(group()).toBeNull()
    expect(lastCompile()).not.toHaveProperty('currying')
    expect(localStorage.getItem(PROGRAM_STORAGE_KEY)).toBe(before)
    await redo()
    await runsTo('15')
    expect(modes()).toEqual(everywhere('all-at-once'))
  })
})

/**
 * **WHAT THE STRIP SAYS TO DO ABOUT A CURRIED TM AT A CAP STANDS AS LONG AS ITS LINE SAYS THE TM STOPPED AT ONE**, so
 * nothing in the strip or the inspector moves by itself as a `continue` takes the run on. On a worker whose TM stops
 * early enough for a run to be followed past its cap. LAST IN THE FILE, since its mount is the page's from here on.
 */
describe('the hint on a curried TM stopped at a cap', () => {
  let capped: ReturnType<typeof capSessionWorkers>
  const control = (sel: string) => host('tm-0')?.querySelector(`.controls button${sel}`) as HTMLButtonElement
  const step = () => stepOfLine(stepTextOf('tm-0'))

  /** Take the TM, stopped at the worker's cap, on past it, by the one step that shows it has gone on. */
  async function goOn(): Promise<void> {
    await userEvent.click(control('.to-newest'))
    expect(step(), 'precondition: the TM at its cap').toBe(STEP_CAP)
    await userEvent.click(control('.extend'))
    const forward = control('[aria-label="one step forward"]')
    await until(() => !forward.disabled && forward.ariaDisabled !== 'true', 'a step past the cap to take')
    await userEvent.click(forward)
    await until(() => step() === STEP_CAP + 1, 'the step past the cap')
  }
  /** Run the TM to where it stops next. **WAITED ON IN STAGES**, each within `until`'s bound. */
  async function toNextStop(): Promise<void> {
    await userEvent.click(control('.to-newest'))
    const running = () => controlName(control('.to-newest')) === 'stop here'
    for (let from = step(); running(); from = step())
      await until(() => !running() || step() >= from + 20_000, `the run past step ${from}`)
  }

  /** Every line the strip is given from now until the returned function is called, which answers them. */
  function linesGiven(): () => string[][] {
    const given: string[][] = []
    const watch = new MutationObserver(() => given.push(line()))
    watch.observe(results(), { childList: true })
    onTestFinished(() => watch.disconnect())
    return () => {
      watch.disconnect()
      return given
    }
  }

  /**
   * What each readout shows: the strip's line; its height where the line takes one row, where it takes two, and at a
   * phone's width, where the TM's segment is cut; and the inspector's rows, each with where it is.
   */
  async function readouts() {
    const heights: number[] = []
    for (const [width, height] of [
      [1280, 800],
      [1024, 768],
      [360, 640],
    ] as const) {
      await page.viewport(width, height)
      await frames()
      heights.push(rect(document.querySelector('.strip')).height)
    }
    await page.viewport(1280, 800)
    const strip = line()
    clickWorkspaceItem('[data-switch="readout"][data-value="inspector"]')
    const rows = [...results().querySelectorAll('.row')].map((r) => `${rect(r).top} ${r.textContent}`)
    clickWorkspaceItem('[data-switch="readout"][data-value="strip"]')
    return { strip, heights, rows }
  }

  beforeAll(async () => {
    capped = capSessionWorkers()
    storeFourViews()
    view = await mount()
    await chooseEncoding('binary')
  }, 30_000)
  afterAll(() => capped.restore())

  it('stays as a continue takes the run on to the next cap, and nothing in either readout moves', async () => {
    await pickExample('map-fold', 'redextape_ml')
    await runsTo('9')
    expect(tm()).toMatch(curriedAt(STEP_CAP))
    const stopped = await readouts()
    expect(stopped.rows.at(-1)).toContain(`TM functions${HINT}`)

    await goOn()
    expect(await readouts(), 'the run going on').toEqual(stopped)
    const given = linesGiven()
    await toNextStop()
    await until(() => curriedAt(STEP_CAP + EXTEND_STEPS).test(tm()), 'the line of the next cap')
    expect(given().filter((l) => !l[2]?.includes(HINT))).toEqual([])
    // THE COUNT ALONE IS ANOTHER, which `results.ts` words.
    const again = JSON.stringify(await readouts()).replaceAll(n(STEP_CAP + EXTEND_STEPS), n(STEP_CAP))
    expect(JSON.parse(again), 'stopped at the next cap').toEqual(stopped)
  }, 60_000)

  /**
   * **THE OLD LINE KEEPS IT UNTIL THE NEW ONE COMES**, though the new program's TM is in place before its result: taken
   * away sooner it would leave the old line without it, and any later the new one would say to choose what was chosen.
   */
  it('goes with the line of the old mode, at the result of the new', async () => {
    await pickExample('map-fold', 'redextape_ml')
    await runsTo('9')
    await goOn()
    const [lambda] = line()
    const given = linesGiven()
    await choose('all-at-once')
    await until(() => stateIdle() && line()[0] !== lambda, 'the line of the run all at once')
    expect(tm(), 'stopped at the worker’s cap too').toMatch(/ at a cap · width \d+$/)
    for (const l of given()) expect(l[2]?.includes(HINT), l.join(' | ')).toBe(l[0] === lambda)
  }, 60_000)

  it('goes when a continue takes the run to its end', async () => {
    await pickExample('fact', 'redextape_ml')
    retype(view, R1)
    await runsTo('3')
    expect(tm()).toMatch(curriedAt(STEP_CAP))
    await goOn()
    const given = linesGiven()
    await toNextStop()
    await until(() => tm().startsWith('TM 3 · '), 'the TM’s value')
    for (const [, , said = ''] of given()) expect(said.includes(HINT), said).toBe(said.startsWith('TM not finished'))
  }, 60_000)
})
