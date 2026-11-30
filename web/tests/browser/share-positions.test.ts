import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { EXAMPLES } from '../../src/examples'
import { n } from '../../src/format'
import { encodeLink, type Positions } from '../../src/share-link'
import { serializeWorkspace } from '../../src/workspace'
import {
  fourViewWorkspace,
  noticeText,
  pressable,
  SHELL,
  stateIdle,
  stepOfLine,
  stepTextOf,
  undoButton,
  until,
} from './harness'
import { userSplit } from './user-event-fixture'

/**
 * **A LINK'S POSITIONS, IN THE APP** — Plan 7 part 6a spec §5.4 and §8's positions row, hidden-recording spec §5.6, on
 * the real session worker: `fact(4)`'s λ at 3,000 reached by one run to it; `sum_to(5)`'s λ at 5,000 clamped to 951,
 * where its first fill ends; `fact(4)`'s λ at 9,000 run to its end and clamped there, with the open's `undo` on the
 * notice that says so though another gesture's notice took the open's off the line; and a step gesture taking a leg
 * from its link before its run. Each link is pasted into the open page, a `hashchange`, **UNDER `binary`**: λ records
 * the same steps under both encodings, a link's run waits for the run's `result`, which comes after TM's first fill,
 * and `fact(4)`'s TM records fewer steps under `binary` (spec §2.7).
 *
 * **EVERY REQUEST AND EVERY REPLY IS COUNTED**, by wrapping `Worker`'s own `postMessage` and `addEventListener` before
 * the app mounts: a link's run is a `run` posted with `to`, and a reply is counted after the app's listener has taken
 * it in, so once a `result` is counted, whatever run it asked for has been posted; and a case can hold a `result` back
 * from the app until it lets it go. ONE MOUNT FOR THE FILE, for the reason `app.test.ts` gives.
 */

const posted: { readonly kind?: unknown; readonly leg?: unknown; readonly to?: unknown }[] = []
const heard: { readonly kind?: unknown }[] = []
const post = Worker.prototype.postMessage
Worker.prototype.postMessage = function (this: Worker, message: unknown, ...rest: unknown[]): void {
  posted.push(message as (typeof posted)[number])
  ;(post as (...args: unknown[]) => void).apply(this, [message, ...rest])
}
/** Whether a `result` is held back from the app, and the replies held. */
let holdingResults = false
const heldResults: (() => void)[] = []
const listen = Worker.prototype.addEventListener
Worker.prototype.addEventListener = function (
  this: Worker,
  type: string,
  listener: EventListenerOrEventListenerObject,
  options?: boolean | AddEventListenerOptions,
): void {
  const counted =
    type === 'message' && typeof listener === 'function'
      ? (e: Event) => {
          const take = () => {
            listener.call(this, e)
            heard.push((e as MessageEvent).data)
          }
          if (holdingResults && (e as MessageEvent).data?.kind === 'result') heldResults.push(take)
          else take()
        }
      : listener
  listen.call(this, type, counted, options)
}
/** Give the app each `result` held, and hold no more. */
const letResultsGo = (): void => {
  holdingResults = false
  for (const take of heldResults.splice(0)) take()
}

const text = (id: string) => EXAMPLES.find((e) => e.id === id)?.text ?? ''
const FACT = text('fact')
const SUM_TO = text('sum-to')

/** The `to` of each λ `run` posted since `before`. */
const lambdaRuns = (before: { runs: number }) =>
  posted
    .filter((m) => m.kind === 'run' && m.leg === 'lambda')
    .slice(before.runs)
    .map((m) => m.to)
/** How many λ `extend`s were posted since `before`. */
const lambdaExtends = (before: { extends: number }) =>
  posted.filter((m) => m.kind === 'extend' && m.leg === 'lambda').length - before.extends
const results = () => heard.filter((m) => m.kind === 'result').length
/**
 * **WAIT FOR `>=`, THEN ASSERT `===`**: a wait for the exact count would, past an overshoot, time out saying the run
 * never came. Here an overshoot fails on its own assertion, naming the count.
 */
async function resultsReach(n: number, what: string): Promise<void> {
  await until(() => results() >= n, what)
  expect(results(), what).toBe(n)
}

let view: EditorView

/** What was counted before an open, so that a case counts its own. */
type Before = { results: number; runs: number; extends: number }

/**
 * Paste a link to `program` under `binary` in Explorer, with `positions`, and wait until the open is said. Answers the
 * `result`s, λ runs and λ extends counted before it.
 */
async function open(program: string, positions: Positions): Promise<Before> {
  const before = {
    results: results(),
    runs: posted.filter((m) => m.kind === 'run' && m.leg === 'lambda').length,
    extends: posted.filter((m) => m.kind === 'extend' && m.leg === 'lambda').length,
  }
  const fragment = await encodeLink({
    program,
    encoding: 'binary',
    workspace: serializeWorkspace(fourViewWorkspace()),
    positions,
  })
  location.hash = fragment
  await until(() => location.hash === '' && noticeText() === 'opened a shared link', 'the open')
  return before
}

beforeAll(async () => {
  // WIDE ENOUGH FOR ITS SPLIT: at the runner's default 414 px a view is 201 px wide, and the app refuses a split that
  // leaves a view under `MIN_VIEW_PX` (`layout.ts`). The default's 896 px height is kept.
  await page.viewport(1280, 896)
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  await until(() => stateIdle() && results() > 0, 'the first compile')
})

describe("a link's positions", () => {
  it("reaches fact(4)'s λ step 3,000 by one run to it, saying where it is going meanwhile", async () => {
    const before = await open(FACT, { lambda: 3000 })
    await until(() => stepTextOf('lambda-0').includes('— going to step 3,000 from the link'), 'the pending position')
    await resultsReach(before.results + 1, 'the run')
    await until(() => !stepTextOf('lambda-0').includes('going to'), "the run to the link's step")
    expect(stepOfLine(stepTextOf('lambda-0'))).toBe(3000)
    expect(lambdaRuns(before)).toEqual([3000])
    expect(lambdaExtends(before)).toBe(0)
    // THE LEG RECORDS ON PAST ITS STEP, AND THE HEAD STAYS THERE: the link's run no longer follows the frames.
    await until(() => !stepTextOf('lambda-0').endsWith('…'), 'the frames past the step')
    expect(stepTextOf('lambda-0')).toBe('step 3,000')
  })

  it("clamps sum_to(5)'s λ step 5,000 to its last, 951, and says so with the open's undo", async () => {
    const before = await open(SUM_TO, { lambda: 5000 })
    await until(() => noticeText().startsWith("the link's λ step"), 'the clamp')
    expect(noticeText()).toBe("the link's λ step 5,000 is past the end of this run — showing step 951")
    expect(undoButton()?.textContent).toBe('undo')
    expect(stepTextOf('lambda-0')).toBe('step 951 of 951')
    await resultsReach(before.results + 1, 'the run')
    expect(lambdaRuns(before)).toEqual([])
  })
})

/**
 * **`fact(4)`'s λ AT 9,000, PAST ITS END** (spec §5.4, §5.5): the link runs the leg to 9,000, and the run ends short of
 * it, where the leg stops and the open's notice says so. The run's `result` is held back until another gesture's notice
 * has taken the open's off the line, which withdraws nothing, so the clamp's notice offers the open's `undo` all the
 * same; that `undo` puts back `sum_to(5)`, the program the case before left.
 */
describe("fact(4)'s λ at 9,000, past its end", () => {
  let before: Before

  it("opens with λ going to step 9,000 from the link, and another gesture's notice takes the open's", async () => {
    holdingResults = true
    before = await open(FACT, { lambda: 9000 })
    await until(() => stepTextOf('lambda-0').includes('— going to step 9,000 from the link'), 'the pending position')
    await userSplit('rxm-0', 'same')
    await until(() => noticeText().startsWith('view added'), 'the view')
    expect(undoButton()).toBeNull()
  })

  it("runs λ to its end once the run has recorded, and says so with the open's undo", async () => {
    letResultsGo()
    await until(() => noticeText().startsWith("the link's λ step"), 'the clamp')
    const last = stepOfLine(stepTextOf('lambda-0'))
    expect(noticeText()).toBe(`the link's λ step 9,000 is past the end of this run — showing step ${n(last)}`)
    expect(stepTextOf('lambda-0')).toBe(`step ${n(last)} of ${n(last)}`)
    expect(lambdaRuns(before)).toEqual([9000])
    expect(undoButton()?.textContent).toBe('undo')
  })

  it('puts back the program the link replaced, on that undo', async () => {
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(view.state.doc.toString()).toBe(SUM_TO)
    expect(noticeText()).toBe('put back the program and the workspace')
  })
})

const forwardButton = () =>
  document.querySelector<HTMLButtonElement>(
    '[data-leaf="lambda-0"] button[aria-label="one step forward"]',
  ) as HTMLButtonElement

/**
 * **A STEP GESTURE TAKES A LEG FROM ITS LINK** (spec §5.4) before its run, which the run's `result` would have posted.
 * **THE `result` IS HELD BACK UNTIL THE GESTURE HAS LANDED**: at a quarter of a core the real click can take long
 * enough for the run to answer first, and the leg's run would then be posted before the gesture took the leg. ONE WAIT
 * A RESULT: the run waits in a case of its own, since there a real click while the frames arrive and the rest of the
 * recording would outlast vitest's bound for one case.
 */
describe("a step gesture before the link's run", () => {
  let before: Before

  it('takes the leg from its link', async () => {
    holdingResults = true
    before = await open(FACT, { lambda: 3000 })
    // FORWARD: the head waits on step 0, where a run opens (`History`), until the frames reach the link's step.
    await until(
      () => stepTextOf('lambda-0').includes('— going to step 3,000 from the link') && pressable(forwardButton()),
      'the pending position, with a step to take',
    )
    await userEvent.click(forwardButton())
    expect(stepTextOf('lambda-0')).not.toContain('going to')
  })

  it('runs it no further once the run has recorded', async () => {
    letResultsGo()
    await resultsReach(before.results + 1, 'the run')
    expect(lambdaRuns(before)).toEqual([])
  })
})
