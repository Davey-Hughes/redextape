import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it, onTestFinished } from 'vitest'
import { userEvent } from 'vitest/browser'
import { STORAGE_KEY } from '../../src/appearance'
import factRaw from '../../src/examples/fact.rxt?raw'
import { columnsAt, LANES, LINE_HEIGHT } from '../../src/lambda-body'
import { OVERSCAN, ROW_HEIGHT } from '../../src/tm-pane'
import { hearSessionWorkers, requestsOf } from './clif-fixture'
import {
  encodingChoices,
  encodingGroups,
  encodingShown,
  frames,
  idle,
  LONG_SRC,
  lambdaMark,
  lambdaTerm,
  linkAt,
  linkedSource,
  linkStatus,
  markStart,
  pressable,
  resultsText,
  retype,
  SHELL,
  scrollHeldAt,
  stateIdle,
  tick,
  tmHeard,
  until,
} from './harness'
import { lambdaSettled } from './lambda-text'
import { pressStop, runPast } from './user-event-fixture'

const fact = factRaw.replace('fn fact(n)', 'fn fact(n: Nat) -> Nat')
const LAMBDA_DECLINES = 'let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)'

// Section citations here are the 5a-ii design's unless they name another.
//
// NOT `[1, 2]`. Its 455 rows would render acceptably unvirtualized, so it cannot demonstrate the one
// property this table exists for. `map_fold` is 25,852 rows (design §3.1). Module-scoped, not local to
// `stepping`, because `BIG`'s `fn` definitions are also this file's example of a source construct
// that owns no machine states at all — `fn map(...)`'s own span never gets an instruction; only the
// defunctionalized call sites downstream of it do.
const BIG = `fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }
fn fold(xs, acc, f) { if is_empty(xs) { acc } else { fold(tail(xs), f(acc, head(xs)), f) } }
fn add(a: Nat, b: Nat) -> Nat { a + b }
fn add1(x: Nat) -> Nat { x + 1 }
fold([3, 1, 2].map(add1), 0, add)`

let view: EditorView

/** How many δ-table rows are currently painted `.is-linked`. Zero is a real answer, not an absence. */
const linkedRowCount = () => document.querySelectorAll('[data-leaf="tm-0"] .state-row.is-linked').length

/**
 * The tokens of each node the λ view marks `mark`, in the order the nodes start: a one-row node's run, or a node
 * over several rows from its first token — the last on its first row with the mark's words outside a run, as the
 * node runs to the row's end — to the end of its last row, or to where the next node starts on it. A node's ticks
 * pair like brackets: a row's end tick closes the innermost node opened on an earlier row, as one opened on this
 * row ends on a later one. A bar cut off by the drawn rows fails rather than reading as fewer nodes.
 */
const markedNodes = (mark: 'contractum' | 'linked'): HTMLElement[][] => {
  const words = mark === 'contractum' ? 'just produced' : 'linked'
  const out: HTMLElement[][] = []
  const open: HTMLElement[][] = []
  for (const row of lambdaTerm()?.querySelectorAll<HTMLElement>('.term-line') ?? []) {
    for (const run of row.querySelectorAll(`.term-mark.is-${mark}`)) {
      out.push([...run.querySelectorAll<HTMLElement>('[data-node]')])
    }
    const pieces = row.querySelectorAll(`.term-bar[data-lane="${mark}"]`)
    expect(pieces.length, `the ${mark}'s pieces on row ${row.dataset.line}`).toBeLessThanOrEqual(1)
    const piece = pieces[0]
    if (piece === undefined) {
      expect(open, `a ${mark} bar's every row is drawn`).toEqual([])
      continue
    }
    const tokens = [...row.querySelectorAll<HTMLElement>('[data-node]:not(.term-gutter)')]
    const [starts, ends] = [piece.hasAttribute('data-first'), piece.hasAttribute('data-last')]
    const from = starts
      ? tokens.findLastIndex((t) => t.dataset.marks?.includes(words) && t.closest(`.term-mark.is-${mark}`) === null)
      : tokens.length
    expect(from, `the ${mark}'s first row holds its words`).toBeGreaterThanOrEqual(0)
    // A piece that runs on through its row's top edge, or ends a node, continues one from a row above.
    const fresh = starts && !ends && !piece.matches('[data-tee~="first"]')
    expect(open.length > 0 || fresh, `a ${mark} bar's first row is drawn`).toBe(true)
    for (const [k, node] of open.entries())
      node.push(...tokens.slice(0, ends && k === open.length - 1 ? from : undefined))
    if (ends) open.pop()
    if (starts) {
      open.push(tokens.slice(from))
      out.push(open.at(-1) as HTMLElement[])
    }
  }
  expect(open, `a ${mark} bar's last row is drawn`).toEqual([])
  return out
}

/** About half the steps of `BIG`'s TM first fill. */
const TM_HALF = 39_000

/**
 * `retype`, but waits for the run it triggers to finish before returning.
 *
 * `results.dataset.state` flips to `'idle'` only from `onReply`'s `'no-session'`, `'result'` and `'worker-error'`
 * arms, and `onReply` only runs for the CURRENT generation. `schedule` claims that generation synchronously inside
 * the same `dispatch` this function makes (`SessionClient.supersede`), so every reply belonging to a previous
 * program is already filtered by the time this starts polling.
 *
 * **THREE WAITS: THE TM LEG STARTING TO RECORD, ITS RECORDING HALF WAY, THEN THE RUN'S END.** `BIG`'s run ends only
 * once its TM leg has recorded its first fill, which as one wait can outlast `until`'s bound on a slow runner. The TM
 * leg records last, after λ and rxm, so the first wait ends where its recording begins and the second at `TM_HALF`
 * steps; for a run with fewer TM frames, each ends at the result. **COUNTED OFF THE WORKER'S TM `frames` REPLIES** of
 * the compile this dispatch claims (`framesOfCompile`), since the TM view stands on step 0, whose line does not say how
 * far its leg has recorded. The compile is claimed synchronously at the dispatch (`compile.ts`'s `schedule`), which the
 * first assertion holds, so the result waited on is this run's.
 */
async function settled(v: EditorView, src: string): Promise<void> {
  // WHAT AN EARLIER RUN HEARD IS NEVER READ AGAIN: the run before has its result, so none of its replies is to come.
  hearing.heard.length = 0
  v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: src } })
  expect(document.querySelector<HTMLElement>('#results')?.dataset.state, 'precondition: the compile is claimed').toBe(
    'running',
  )
  await until(() => tmHeard(hearing.heard) >= 0 || idle(), 'the TM leg to start recording, or the run to end')
  await until(
    () => tmHeard(hearing.heard) >= TM_HALF || idle(),
    'the TM leg to be half way through its first fill, or the run to end',
  )
  await until(idle, 'the run to end')
}

/** The program worker's requests and replies, heard from before the mount, which `settled` counts the TM leg by. */
let hearing: ReturnType<typeof hearSessionWorkers>

/**
 * `⏭` on a view's strip, once it is live, and pressed again where it started a run, which stops it: the head on the
 * newest step it kept at the first press (hidden-recording spec §4.1). **A RUN OPENS ON STEP 0** (`History`), and the
 * cases that call this are written against the newest step. **THE WORKER'S REPLIES ARE KEPT FROM THE PAGE ACROSS THE
 * TWO PRESSES**: a frame of the run landing between them would carry the head on to a step no case is written for.
 */
async function toNewest(leg: 'lambda' | 'rxm' | 'tm'): Promise<void> {
  const button = () => document.querySelector<HTMLButtonElement>(`[data-leaf="${leg}-0"] .controls button.to-newest`)
  await until(() => pressable(button()), `${leg}'s ⏭ to be live`)
  const b = button() as HTMLButtonElement
  hearing.hold()
  try {
    await userEvent.click(b)
    if (b.getAttribute('aria-label') === 'stop here') await pressStop(b)
  } finally {
    await hearing.release()
  }
}

describe('the app, end to end', () => {
  // ONE MOUNT FOR THE FILE. ES module imports are cached, so `main()` runs once per page and Vitest
  // gives each test FILE its own page — mounting per test would silently reuse the first app.
  beforeAll(async () => {
    hearing = hearSessionWorkers()
    document.body.innerHTML = SHELL
    view = await (await import('../../src/main')).ready
  })

  /**
   * `tests/browser/colour.test.ts` is where the colouring itself is asserted, for the source editor. What this test
   * keeps is the pairing: the same program that colours is the one that reports its legs, all three, which is the
   * end-to-end claim this test is about.
   */
  it('colours keywords once the grammar lands, and reports all three legs', async () => {
    retype(view, 'let x: Nat = 40; x + 2')

    await until(() => document.querySelector('.tok-keyword') !== null, 'the source editor to colour `let`')
    expect(document.querySelector('.tok-keyword')?.textContent).toBe('let')

    await until(() => resultsText().includes('reductions'))
    expect(resultsText()).toContain('7 reductions')
    expect(resultsText()).toContain('5 instructions')
    expect(resultsText()).toContain('2,870 transitions')
    expect(resultsText()).toContain('42')
  })

  // THE FIRST BINDER TOKEN IS EXACTLY `λ`, NOT `λ` PLUS ITS NAME. The λ pane reads the step's tree, whose
  // layout writes the glyph and the name as two tokens. The flat frame's byte conversion has its own test,
  // in `lambda-body.test.ts`.
  it('renders the λ pane’s first binder span as exactly "λ", not "λ" plus its name', async () => {
    await until(() => resultsText().includes('reductions'))
    // STEP 0, WHERE THE TERM HAS BINDERS TO SHOW: the frontier is a normal form the λ view draws as the
    // chip `42`, which has none.
    ;[...document.querySelectorAll<HTMLButtonElement>('[data-leaf="lambda-0"] .controls button')]
      .find((b) => b.textContent === '↺')
      ?.click()
    await lambdaSettled()
    const first = document.querySelector('[data-leaf="lambda-0"] .tok-binder')
    expect(first?.textContent).toBe('λ')
  })

  it('offers the registry’s encodings in a TM view’s menu', () => {
    const names = encodingChoices()
    expect(names).toContain('unary')
    expect(names).toContain('binary')
  })

  it('lints a broken program and says it did not compile', async () => {
    retype(view, 'let x = ;')
    await until(() => resultsText().includes('not compiled'))
    // **THE WAIT IS THE ASSERTION**: `expect(resultsText()).toContain('not compiled')` directly under a wait
    // for that same substring could not fail on any run.
    //
    // WHAT THE WAIT CANNOT SAY IS THAT THE LAST GOOD RUN'S READOUT IS GONE. `#results` is rebuilt per
    // reply, and a rebuild that ADDED the failure row rather than replacing the rows would satisfy the
    // wait while still reporting the previous program's β-steps beside it — two contradictory answers on
    // one screen, which is the failure this test's name ("says it did not compile") is written to
    // exclude. Of the program's rows only `lambdaRows` (`results.ts`) writes that string, and it needs a
    // compiled `state` to reach the line that emits it, so a non-compiling program cannot honestly show
    // it. The tests above leave those β-steps on screen — 'colours keywords once the grammar lands, and
    // reports all three legs' asserts them — so the string really is there to lose.
    expect(resultsText()).not.toContain('reductions')
    // `lintGutter` renders its marker asynchronously, after the lint source resolves. `cm-lintRange` is the
    // underline mark in the document and `cm-lint-marker` is the gutter dot `lintGutter()` adds.
    await until(() => document.querySelectorAll('.cm-lintRange, .cm-lint-marker').length > 0)
  })

  it('shows the λ refusal, marks where it happened, and still answers for TM', async () => {
    // THROUGH `settled`, FOR ITS THREE WAITS.
    await settled(view, LAMBDA_DECLINES)
    expect(resultsText()).toContain('declined')
    // This closure reads the mutable `n` without assigning it, so the refusal is
    // `LowerError::Unsupported` naming the read, not `LowerError::StatefulClosure`. See
    // `crates/redextape-wasm/src/session.rs`'s `lambda_status`.
    expect(resultsText()).toContain('a closure or local function using the mutable variable `n`')
    // The TM leg still answers — a declined backend is not a failed compile.
    expect(resultsText()).toContain('transitions')
    // `sourceSpan(status.node)`, resolved in the worker and marked here.
    await until(() => document.querySelectorAll('.decline').length > 0)
  })

  it('clears the decline mark once a clean program compiles', async () => {
    // Order matters: the mark must first be shown for a declining program, then cleared by a
    // subsequent clean compile. A test that only checked the clear would pass against a mark that
    // was never set, and one that only checked the appearance would pass against a mark that never
    // clears — the worker sends `declinedSpan: null` for an available λ leg, but nothing here proved
    // `main.ts` ever dispatches it.
    retype(view, LAMBDA_DECLINES)
    await until(() => document.querySelectorAll('.decline').length > 0)

    // NOT A FULL `retype` HERE. `declineMark`'s own `update` maps the decoration through any change via
    // `deco.map(tr.changes)`, and CodeMirror drops a mark range outright once a change deletes its entire
    // span — synchronously, before the debounced worker round trip even starts. Retyping a wholly
    // different program would therefore make `.decline` disappear immediately regardless of whether
    // `main.ts` ever dispatches `setDecline.of(null)`, so the assertion below would pass even against a
    // stale mark that never clears. Instead, edit around the marked `n` (the `x + n` reference the decline
    // names): drop `mut ` from `let mut n` and drop the now-illegal `n = 10;` reassignment, which is what
    // actually makes the closure's capture of `n` unsupported — a closure never threads the enclosing
    // store, so a *mutable* binding it reads resolves to nothing (`assigns_captured`/`lower_region` in
    // `redextape-core`'s lambda lowering; reassigning `n` is not itself the cause). Both edits land before
    // the marked `n`, so the mark's own span is untouched and only shifts; it can only go away through the
    // real dispatch once the worker reports the λ leg available again.
    const src = view.state.doc.toString()
    const mut = 'mut '
    const reassign = 'n = 10; '
    const mutAt = src.indexOf(mut)
    const reassignAt = src.indexOf(reassign)
    expect(mutAt).toBeGreaterThan(-1)
    expect(reassignAt).toBeGreaterThan(mutAt)
    view.dispatch({
      changes: [
        { from: mutAt, to: mutAt + mut.length },
        { from: reassignAt, to: reassignAt + reassign.length },
      ],
    })
    // The mark clears on `compiled`, sent BEFORE recording — `protocol.ts`'s `RunReply` doc names
    // this ordering. The results text updates later, on `result`, once recording finishes — so the
    // mark clearing first is expected and the text assertion below must wait for its own signal
    // rather than piggyback on the mark's.
    await until(() => document.querySelectorAll('.decline').length === 0)
    await until(() => resultsText().includes('reductions'))
    expect(resultsText()).not.toContain('declined')

    // Leave the buffer as the other tests found it, for the tests after this one.
    retype(view, 'let x: Nat = 40; x + 2')
    await until(() => resultsText().includes('reductions'))
  })

  // A `worker-error` must not kill the app.
  //
  // TRIGGERED VIA A TM VIEW'S ENCODING CHOICE, the one reachable path to `compile()` throwing without a second bug
  // to manufacture: `compile` throws for any name `EncodingKind::parse` does not recognise, which is any name outside
  // the registry, and its doc expects no other throw (`redextape-wasm`'s `compile` doc). The group itself only ever
  // offers registered names — this test renames one of its choices to a name it does not, and presses it as a user's
  // own click would, so the choice reaches `main.ts` by the group's real handler, not a synthesized substitute for it.
  it('recovers from a worker-error without killing the editor', async () => {
    await settled(view, 'let x: Nat = 40; x + 2')

    const choice = encodingGroups()[0]?.querySelector<HTMLButtonElement>('[role="radio"][data-value="binary"]')
    expect(choice).toBeDefined()
    if (!choice) return
    choice.dataset.value = 'not-a-real-encoding'
    choice.click()

    await until(() => resultsText().includes('recovered'))
    // THE PAGE MUST STILL BE THE PAGE. A `showBanner(root, ...)` call here would have torn `#editor`
    // (and `[data-leaf="lambda-0"]`, `[data-leaf="tm-0"]`) out of `<main>` along with everything else.
    expect(document.querySelector('#editor .cm-content')).not.toBeNull()
    expect(document.querySelector('[data-leaf="lambda-0"]')).not.toBeNull()
    expect(document.querySelector('[data-leaf="tm-0"]')).not.toBeNull()

    // And the editor must still be LIVE, not merely present: typing after the crash must still reach
    // a compile. Restore a real encoding first — the choice itself is not what this branch is about.
    choice.dataset.value = 'binary'
    encodingGroups()[0]?.querySelector<HTMLButtonElement>('[role="radio"][data-value="unary"]')?.click()
    retype(view, 'let x: Nat = 40; x + 2')
    await until(() => resultsText().includes('reductions'))
    expect(resultsText()).toContain('7 reductions')
  })

  // `onReply`'s `compiled` arm dispatches `setLink.of(null)` alongside `setDecline.of(...)` — without it,
  // a link painted before a recompile survives one that comes with NO document edit, which is exactly what an
  // encoding chosen in a TM view causes: `main.ts`'s `chooseEncoding` calls `schedule` directly against the unchanged
  // buffer, so `docChanged` never fires and `linkMark` never gets its own chance to clear the mark. The
  // stale `.linked` would then be naming a construct resolved against the PREVIOUS compile's index, against
  // a view now showing a different one.
  it('clears the link mark when an encoding chosen recompiles with no document change', async () => {
    await settled(view, 'let x: Nat = 40; x + 2')

    linkAt(view, 'let x: Nat = 40; x + 2'.indexOf('x + 2'))
    const linked = document.querySelector('.cm-editor .linked')
    expect(linked).not.toBeNull()
    expect(linked?.textContent).not.toBe('')

    // Read off the TM view's choices rather than hardcoding a name — `encodings()` is what actually fills them. PRESSED
    // WITHOUT OPENING `⋯`: a pointer on the view's header is not what this case is about.
    const now = encodingShown()
    const other = encodingChoices().find((v) => v !== now)
    expect(other).toBeDefined()
    if (!other) return
    encodingGroups()[0]?.querySelector<HTMLButtonElement>(`[role="radio"][data-value="${other}"]`)?.click()

    // The recompile itself, NOT a document edit — `settled` dispatches a change to the buffer, which
    // would trigger the very `docChanged` clear this test exists to bypass and prove nothing. Wait on
    // the same idle signal `settled` uses instead.
    await until(stateIdle)

    expect(document.querySelector('.cm-editor .linked')).toBeNull()

    // Leave the encoding and buffer as the other tests found them.
    encodingGroups()[0]?.querySelector<HTMLButtonElement>('[role="radio"][data-value="unary"]')?.click()
    await settled(view, 'let x: Nat = 40; x + 2')
  })

  // THE COMMON PATH, NOT AN EDGE CASE. A substantial share of clickable constructs emit no machine states
  // at all (`link-status.ts`'s module doc) — the transparent `let`/`seq` binders, the `Lambda`s, and
  // statically-resolved callee `Var`s. `let x: Nat = 40; x + 2` does not exercise this: every one of ITS
  // constructs owns at least one state. `BIG`'s `fn map(xs, f) { ... }` at offset 0 does — a function
  // definition's own span never gets an instruction, only the defunctionalized call sites downstream of it do.
  it('reports the absence when a construct emits no instructions or machine states', async () => {
    await settled(view, BIG)
    linkAt(view, 0)
    await until(() => linkStatus() !== '')
    // A construct the machine bills no state to is one the rxm lowering bills no instruction to — the machine is built
    // from those instructions — and the line says both in one clause.
    expect(linkStatus()).toContain('no instructions or machine states')
    // No block can light for a construct that owns none.
    expect(linkedRowCount()).toBe(0)

    await settled(view, 'let x: Nat = 40; x + 2')
  })

  it('clicking a state row lights the source construct that produced it', async () => {
    await settled(view, 'let x: Nat = 40; x + 2')
    const table = document.querySelector<HTMLElement>('[data-leaf="tm-0"] .state-table')
    expect(table).not.toBeNull()
    if (!table) return

    // FIND A ROW WHOSE STATE HAS AN OWNER, because most do not. The table is virtualized, so the UNSCROLLED
    // first page alone is not enough here — its first ~24 rendered rows resolve to nothing. This walks the
    // table in slices, clicking every row rendered at each, until one resolves.
    let lit = ''
    let clicked = 0
    const SLICES = 12
    for (let s = 0; lit === '' && s <= SLICES; s += 1) {
      table.scrollTop = (table.scrollHeight * s) / SLICES
      table.dispatchEvent(new Event('scroll'))
      const rows = [...document.querySelectorAll<HTMLElement>('[data-leaf="tm-0"] .state-row')]
      for (const row of rows) {
        row.click()
        await tick()
        clicked += 1
        lit = linkedSource()
        if (lit !== '') break
      }
    }
    expect(lit, `no state row among ${clicked} resolved to a source construct`).not.toBe('')
    // The echo must be real source text, not a stale mark left over from an earlier link in this file.
    expect(view.state.doc.toString()).toContain(lit)
    // And an actual block lit — not merely that some earlier click in the loop left one behind, which
    // the assertion above would not distinguish from this one.
    expect(linkedRowCount()).toBeGreaterThan(0)
  })

  // THE MOST IMPORTANT TEST IN THIS FILE. `TmPane`'s δ table renders only the rows in view and offsets
  // them with `translateY` (`VirtualGrid.draw`), so a clicked row's DOM index is not its row number: the
  // grid reads the row number off the row's `aria-rowindex`. Getting that wrong does not crash — it silently
  // resolves a click against a DIFFERENT, plausible-looking block, and only once the table has been
  // scrolled away from its first page. A click against an UNscrolled table passes whether or not the
  // offset is right, which would make such a test worse than no test at all — so this scrolls the table
  // well past its first page before clicking, and proves IDENTITY: the row that lights must be the one
  // whose name was clicked, not merely that some row lit.
  it('a linked row is the row it claims to be, through the virtualized offset', async () => {
    await settled(view, 'let x: Nat = 40; x + 2')
    const table = document.querySelector<HTMLElement>('[data-leaf="tm-0"] .state-table')
    expect(table).not.toBeNull()
    if (!table) return

    // Dispatched directly rather than assigned-and-awaited, the same idiom the scroll/follow tests
    // below use: a real user scroll delivers its `scroll` event asynchronously, at the next rendering
    // update, and this test needs the redraw to have happened before it reads the DOM below.
    table.scrollTop = table.scrollHeight / 2
    table.dispatchEvent(new Event('scroll'))

    const rows = [...document.querySelectorAll<HTMLElement>('[data-leaf="tm-0"] .state-row.is-state')]
    expect(rows.length, 'the scrolled window must contain at least one state header row').toBeGreaterThan(0)
    const target = rows[Math.floor(rows.length / 2)]
    expect(target).toBeDefined()
    if (!target) return
    // State names are unique (`StateIndex` numbers each state once), so finding the row by NAME after
    // the click identifies the same logical row even though the click's own redraw discarded and
    // recreated every row the grid drew — `target` itself is stale the instant that redraw runs, and
    // a source construct can legitimately own SEVERAL states at once (`linkedRows` marks all of them),
    // so the first `.is-linked` header in DOM order need not be the one that was clicked at all.
    const name = target.textContent ?? ''
    target.click()
    await until(() => linkedRowCount() > 0)

    // The row that lit must be the one clicked, BY NAME — not merely that some row, anywhere in the
    // table, gained `is-linked`. A row's place among the drawn rows read in place of its `aria-rowindex`
    // would resolve this click against a row near the TOP of the whole table instead, which (still
    // scrolled to the middle) would not even be in the rendered window — so a wrong offset fails this
    // either on the name mismatch below or on the `until` above timing out, never by accident matching.
    const relit = [...document.querySelectorAll<HTMLElement>('[data-leaf="tm-0"] .state-row.is-state')].find(
      (r) => r.textContent === name,
    )
    expect(relit, `the clicked row (${JSON.stringify(name)}) is no longer rendered after the click`).toBeDefined()
    expect(relit?.classList.contains('is-linked')).toBe(true)
  })

  // NESTED, NOT A SIBLING `describe` — same reason `stepping` below is nested: the outer `beforeAll`
  // mounted `main.ts` once for the file, and this test needs the REAL `#appearance` button that
  // produced, not a second one from a fresh mount.
  describe('appearance toggle', () => {
    it('cycles data-theme and the visible word through system, light, dark and back, and persists the choice', () => {
      const button = document.querySelector<HTMLButtonElement>('#appearance')
      expect(button).not.toBeNull()
      if (!button) return

      // This file's `Storage` starts empty (`tests/browser/setup.ts` installs a fresh one per file), so
      // the button mounted reading `system` — no `data-theme` attribute, since `system` is its absence,
      // not the literal string `"system"`.
      // THE VISIBLE WORD IS THE NAME (Plan 7 part 2 spec §6); `title` keeps the full label. `◐` is a
      // text glyph Hack draws, so it is part of the text; `☀`/`☾` are drawn icons and add none.
      expect(document.documentElement.hasAttribute('data-theme')).toBe(false)
      expect(button.textContent).toBe('◐system')
      expect(button.title).toBe('appearance: system')
      expect(button.getAttribute('aria-label')).toBeNull()

      button.click()
      expect(document.documentElement.getAttribute('data-theme')).toBe('light')
      expect(button.textContent).toBe('light')
      expect(button.title).toBe('appearance: light')
      expect(localStorage.getItem(STORAGE_KEY)).toBe('light')

      button.click()
      expect(document.documentElement.getAttribute('data-theme')).toBe('dark')
      expect(button.textContent).toBe('dark')
      expect(button.title).toBe('appearance: dark')
      expect(localStorage.getItem(STORAGE_KEY)).toBe('dark')

      // Back to system: the attribute is REMOVED, not set to `"system"` — the same fact
      // `appearance.test.ts`'s node test checks directly, exercised here through the real button.
      button.click()
      expect(document.documentElement.hasAttribute('data-theme')).toBe(false)
      expect(button.textContent).toBe('◐system')
      expect(localStorage.getItem(STORAGE_KEY)).toBe('system')
    })
  })

  // NESTED, NOT A SIBLING `describe`. `beforeAll` above only runs for tests inside the describe it is
  // declared in — a sibling block would run with no shell mounted at all, and a second call to it
  // would blow away the DOM CodeMirror and the panes already mounted into. This block reuses the one
  // `view` the outer `beforeAll` produced rather than re-triggering any of that.
  describe('stepping', () => {
    const paneText = (id: string) => document.querySelector(`[data-leaf="${id}-0"] .term`)?.textContent ?? ''
    const stepText = (id: string) => document.querySelector(`[data-leaf="${id}-0"] .step`)?.textContent ?? ''
    /**
     * Pulls the current-step figure out of a `stepText` reading, e.g. `75,025` from `'step 75,025
     * of 129,300'` or `'step 75,025'`. `NaN` if the text does not contain a step reading at all.
     */
    const stepNumber = (text: string): number => {
      const m = text.match(/^step ([\d,]+)/)
      return Number((m?.[1] ?? '').replaceAll(',', ''))
    }
    const click = (id: string, label: string) => {
      const b = [...document.querySelectorAll<HTMLButtonElement>(`[data-leaf="${id}-0"] .controls button`)].find(
        (x) => x.textContent === label,
      )
      b?.click()
      return b
    }
    const table = () => document.querySelector('[data-leaf="tm-0"] .state-table') as HTMLElement
    const spacer = () => document.querySelector('[data-leaf="tm-0"] .state-spacer') as HTMLElement
    /** `BIG`'s whole table, and the readiness signal for it: unique to this program among the fixtures. */
    const BIG_SPACER = `${25_852 * ROW_HEIGHT}px`
    /**
     * The current state's own name, read off the TM view's status line (`tm-pane.ts`'s `#drawStatus`, which
     * writes `width N · step … · <state name>` on every frame) rather than the rule table's `.is-current` row.
     *
     * **INDEPENDENT OF THE TABLE'S SCROLL, ON PURPOSE.** `.is-current` only exists in the DOM once the
     * virtualized table has actually scrolled to that row — exactly the behaviour the self-loop test below
     * exists to check — so reading it here would make this precondition fail alongside the very assertions
     * it is meant to run ahead of, whenever the hold under test is broken. `null` while there is no frame to
     * name a state in.
     */
    const currentStateName = () => {
      // THE NAME'S OWN BOX'S TOOLTIP, the whole name: the box's text starts with its ` · ` and is cut where the row is
      // short of room.
      return document.querySelector<HTMLElement>('[data-leaf="tm-0"] .tm-status .tm-state')?.title ?? null
    }

    /**
     * `el`'s next `scroll` event: the listener is attached now, since the event can land before the caller is
     * ready to await it, but the wait itself is returned as a thunk — call it to race that event against a
     * bounded timeout, or a rejection after `ms` if none comes.
     *
     * **THE TIMEOUT PROMISE IS MADE ONLY WHEN THE THUNK IS CALLED, NOT HERE.** Built eagerly instead — a
     * `Promise.race` constructed at this call site — its `setTimeout` runs while the caller does other work
     * between here and the `await`, such as `until`'s own default wait of up to 10 s, and a promise that
     * rejects with nothing yet awaiting it is an unhandled rejection: `await`ing it afterwards attaches a
     * handler too late to un-flag what already fired.
     */
    const scrollEcho = (el: HTMLElement) => {
      const event = new Promise<void>((r) => el.addEventListener('scroll', () => r(), { once: true }))
      return (ms = 5_000): Promise<void> =>
        Promise.race([
          event,
          new Promise<never>((_, reject) => setTimeout(() => reject(new Error('the link wrote no scroll')), ms)),
        ])
    }

    it('steps the λ pane back and shows the same text it showed before', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      // Recording finished, and ⏭ puts the head on its newest step, 7.
      await toNewest('lambda')
      expect(stepText('lambda')).toContain('step 7')
      // EVERY READ WAITS FOR THE STEP'S OWN TREE: the view draws the last step's tree, marked stale, for the
      // one worker round trip until this step's arrives (`lambdaSettled`).
      await lambdaSettled()
      const atSeven = paneText('lambda')
      click('lambda', '◀')
      await lambdaSettled()
      const atSix = paneText('lambda')
      expect(atSix).not.toBe(atSeven)
      click('lambda', '▶')
      await lambdaSettled()
      expect(paneText('lambda')).toBe(atSeven)

      // A `forward()` that always jumped to the NEWEST recorded frame, instead of incrementing the
      // head, would pass every assertion above by coincidence — one step back and one step forward
      // both land back at the frontier either way. Going back three steps and walking forward one at
      // a time distinguishes them: a jump-to-newest `forward()` would reproduce `atSeven` on the very
      // first `▶` below instead of `atFive`, and the step readout would jump straight to 7 instead of
      // counting 5, 6, 7.
      click('lambda', '◀')
      await lambdaSettled()
      const atSixAgain = paneText('lambda')
      click('lambda', '◀')
      await lambdaSettled()
      const atFive = paneText('lambda')
      click('lambda', '◀')
      await lambdaSettled()
      const atFour = paneText('lambda')
      expect(atFour).not.toBe(atFive)
      expect(stepText('lambda')).toContain('step 4')

      click('lambda', '▶')
      await lambdaSettled()
      expect(paneText('lambda')).toBe(atFive)
      expect(stepText('lambda')).toContain('step 5')
      click('lambda', '▶')
      await lambdaSettled()
      expect(paneText('lambda')).toBe(atSixAgain)
      expect(stepText('lambda')).toContain('step 6')
      click('lambda', '▶')
      await lambdaSettled()
      expect(paneText('lambda')).toBe(atSeven)
      expect(stepText('lambda')).toContain('step 7')
    })

    // THE CONTRACTUM, MARKED BY NODE. At step 6 of this program the view marks `(λx0. f (f x0))` — the
    // subterm standing at the last redex's path in THIS step's term, parens included. That is an `Abs`,
    // so it is plainly not the redex itself: the path named a redex `App` in the PRE-step term and β
    // replaced it with this, its CONTRACTUM (`viewmodel.rs`'s `redex_span` doc).
    //
    // The tree marks by node and has no span to slice, so the conversion from byte offsets to UTF-16 happens
    // only in the flat text a step shows before its tree arrives, and `lambda-body.test.ts` holds it there.
    it('marks the contractum the step produced, and nothing at step 0', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      await until(() => !stepText('lambda').includes('not run'))
      await toNewest('lambda')
      expect(stepText('lambda')).toContain('step 7')

      // Step 6, one back from the frontier, once the view has that step's tree.
      click('lambda', '◀')
      expect(stepText('lambda')).toContain('step 6')
      await lambdaSettled()

      const marked = markedNodes('contractum')
      expect(marked, 'one node marked').toHaveLength(1)
      const lit = marked[0] ?? []
      // Whitespace squeezed out: the contractum may break across lines at the view's width, and a line
      // break is not a space in the DOM.
      expect(
        lit
          .map((e) => e.textContent)
          .join('')
          .replace(/\s/g, ''),
      ).toBe('(λx0.f(fx0))')
      expect(lit[0]?.textContent).toBe('(')
      expect(lit.some((e) => e.classList.contains('tok-binder'))).toBe(true)

      // Step 0 has no contractum at all, so nothing may be marked.
      click('lambda', '↺')
      expect(stepText('lambda')).toContain('step 0')
      await lambdaSettled()
      expect(lambdaMark('contractum')).toBeNull()
    })

    it('shows five labelled tape rows with the head inside the window', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      const labels = [...document.querySelectorAll('[data-leaf="tm-0"] .tape-label')].map((e) => e.textContent)
      expect(labels).toEqual(['REG', 'WORK', 'STACK', 'HEAP', 'BOX'])
      expect(document.querySelectorAll('[data-leaf="tm-0"] .cell.head').length).toBe(5)
    })

    it('clears both panes when the program stops compiling, and says so rather than reading blank', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      expect(paneText('lambda')).not.toBe('')
      await settled(view, 'let x = ;')
      expect(paneText('lambda')).toBe('')
      expect(document.querySelectorAll('[data-leaf="tm-0"] .tape').length).toBe(0)
      // 5a design §6's error table: "panes read 'not compiled'", the control strip's step readout included.
      expect(stepText('lambda')).toBe('not compiled')
      expect(stepText('tm')).toBe('not compiled')
    })

    it('leaves the TM pane steppable when the λ backend declines', async () => {
      await settled(view, LAMBDA_DECLINES)
      expect(stepText('lambda')).toContain('does not support')
      expect(document.querySelectorAll('[data-leaf="tm-0"] .tape').length).toBe(5)
      expect(pressable(click('tm', '▶'))).toBe(true)
    })

    it('leaves the λ pane steppable when the TM backend declines', async () => {
      await settled(view, 'let x = 200; x + 1')
      expect(document.querySelectorAll('[data-leaf="tm-0"] .tape').length).toBe(0)
      expect(paneText('lambda')).not.toBe('')
      expect(pressable(click('lambda', '▶'))).toBe(true)
    })

    // THE `'declined'` λ LINK STATE, END TO END. `link-status.test.ts` drives `linkStatus` directly with an
    // ALREADY-DECIDED state, and every other link test in this file clicks a construct under a program whose
    // λ leg is available, so this test drives the order `draw.ts`'s `createDraw` asks in (no view, then a
    // declined program, then the view's own answer) end to end. `LAMBDA_DECLINES` is this file's own
    // λ-declining fixture, reused rather than invented — its λ backend refuses the whole PROGRAM, so
    // whatever source construct is clicked must report `'declined'`, not merely "no link" or one of the
    // narrower absences.
    it('reports the declined state when linking a construct under a λ-declining program', async () => {
      await settled(view, LAMBDA_DECLINES)
      linkAt(view, 0)
      await until(() => linkStatus() !== '')
      expect(linkStatus()).toContain('this program has no λ lowering, so no construct has a λ link')

      await settled(view, 'let x: Nat = 40; x + 2')
    })

    // THE `'too-large'` λ LINK STATE IS NOT COVERED END TO END HERE. The attempt at its predecessor, `'truncated'`,
    // is in `docs/superpowers/notes/2026-10-17-code-history-web-tests.md`. The module crash it met is what
    // `MAX_PRINT_DEPTH` guards against: `docs/superpowers/plans/2026-08-09-print-depth-cap.md`, Task 5.

    // An `'ended'` run has nothing more to record (`controls.ts`'s `canRecordFurther` answers false for it), so
    // a continue button here would offer something that cannot work. There must be no button, not a disabled one.
    it('offers no continue affordance once a run has ended', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      const extend = document.querySelector<HTMLButtonElement>('[data-leaf="lambda-0"] .controls .extend')
      expect(extend?.hidden).toBe(true)
    })

    // THE CHEAP HALF OF THE PATH THROUGH `transport.ts`'s `forward`, `controls.ts`'s `canRecordFurther` and
    // `step-controls.ts`'s `stepControls`. `▶` at the frontier of an `'ended'` run must not ask the worker for
    // anything: the step readout must not move and the extend button must stay hidden.
    it('does nothing when ▶ is pressed at the frontier of a run that already ended', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      await toNewest('lambda')
      const before = stepText('lambda')
      expect(before).toContain('step 7')
      const extend = document.querySelector<HTMLButtonElement>('[data-leaf="lambda-0"] .controls .extend')
      expect(extend?.hidden).toBe(true)
      const forward = [...document.querySelectorAll<HTMLButtonElement>('[data-leaf="lambda-0"] .controls button')].find(
        (x) => x.textContent === '▶',
      ) as HTMLButtonElement
      const heard = hearing.heard.length
      // FORCED: ▶ is off here, which the pointer's wait for an enabled target never sees end.
      await userEvent.click(forward, { force: true })
      // `client.extend` and `client.run` post in the press's own handler, so the requests heard once the press resolves
      // are all it asked, where a wait for a reply's effect could end before the reply came.
      const asked = hearing.heard.slice(heard)
      expect([...requestsOf(asked, 'extend'), ...requestsOf(asked, 'run')], 'what ▶ asked the worker for').toEqual([])
      expect(stepText('lambda')).toBe(before)
      expect(extend?.hidden).toBe(true)
    })

    // THE OTHER HALF: on a recording not ended, `⏭` runs it on past its first fill, the view following, and its second
    // press stops the run. **`LONG_SRC`, SO THAT THE RUN GOES ON LONG PAST THAT PRESS**: a shorter list's can end
    // first, leaving nothing to stop.
    it('records further past the TM leg’s first fill, and the step count advances', async () => {
      await settled(view, LONG_SRC)
      const stoppedStep = await runPast(document.querySelector('[data-leaf="tm-0"]') as HTMLElement)
      expect(stoppedStep).toBeGreaterThan(0)
      expect(stepNumber(stepText('tm'))).toBeGreaterThan(stoppedStep)
    }, 60_000)

    // **A REAL `Enter` ON `⏭`**, which disables it: the step-controls case drives the update by hand, and this is the
    // gesture that causes it.
    it('keeps the keyboard on the strip when ⏭ takes the head to the newest step', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      const newest = document.querySelector<HTMLButtonElement>('[data-leaf="lambda-0"] .controls button.to-newest')
      await until(() => pressable(newest), 'the λ view’s ⏭ to be live')
      newest?.focus()
      expect(document.activeElement, 'precondition: ⏭ holds the focus').toBe(newest)
      await userEvent.keyboard('{Enter}')
      expect(stepText('lambda')).toBe('step 7 of 7')
      expect(document.activeElement).toBe(
        document.querySelector('[data-leaf="lambda-0"] .controls [aria-label="one step back"]'),
      )
    })

    it('restart returns to step 0 and forward walks out again', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      // `settled` resolves on the RESULTS pane going idle, which is not the same event as the λ pane
      // holding frames.
      await until(() => !stepText('lambda').includes('not run'))
      click('lambda', '↺')
      expect(stepText('lambda')).toContain('step 0')
      click('lambda', '▶')
      expect(stepText('lambda')).toContain('step 1')
    })

    // LINKING AT EVERY STEP. The tree carries the constructs an `App` still owns at any step, so a later
    // step links what reduction has not yet rewritten away — and says so, per step, for what it has.
    // `drawLink()` runs from `draw()`, so the sentence follows the play head without a click.
    it('links a construct at a later step while the term still carries it, and says when it no longer does', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      click('lambda', '↺')
      click('lambda', '▶')
      expect(stepText('lambda')).toContain('step 1')
      await lambdaSettled()
      linkAt(view, 'let x: Nat = 40; x + 2'.indexOf('+'))
      await until(() => lambdaMark('linked') !== null, 'x + 2 at step 1')
      expect(linkStatus()).not.toContain('no node in the λ term')

      // THE FRONTIER IS THE NORMAL FORM — the chip `42` — and nothing the source wrote survives into it.
      for (let s = 1; s < 7; s += 1) click('lambda', '▶')
      expect(stepText('lambda')).toContain('step 7')
      await lambdaSettled()
      expect(lambdaMark('linked')).toBeNull()
      expect(linkStatus()).toContain('this construct has no node in the λ term at this step')
    })

    // THE PRIMARY-DIRECTION PROOF: 5b design decision 3's "source -> both", the primary direction of the whole
    // feature. A SOURCE-originated link must paint the λ window and the δ table, not only the source echo.
    it('a source-originated link lights both the λ view and the δ table', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      // STEP 0, WHERE EVERY CONSTRUCT HAS A NODE, and where a run opens (`History`): the frontier, the chip `42`,
      // carries none.
      click('lambda', '↺')
      expect(stepText('lambda')).toContain('step 0')
      await lambdaSettled()

      // The second `x` in `x + 2`, a `Var` reference that reads the let-bound value, owns both a λ span and
      // at least one machine state.
      linkAt(view, 'let x: Nat = 40; x + 2'.indexOf('x + 2'))
      await until(() => lambdaMark('linked') !== null)

      // `x` is one token, so its mark is the span round it, holding its text.
      const litToken = lambdaTerm()?.querySelector('.term-mark.is-linked')
      expect(litToken?.textContent ?? '').not.toBe('')
      expect(linkedRowCount()).toBeGreaterThan(0)
    })

    // EVERY NODE THAT CARRIES THE CONSTRUCT, NOT THE FIRST. `double` uses its argument twice and the term
    // reduces in normal order, so the argument is substituted unreduced: at step 7 the application `1 + 2`
    // lowers to is in the term twice, and a source link to it marks both copies — one mark per copy, a run
    // inside one row or a bar down several.
    it('a source link marks every copy of a construct that reduction has duplicated', async () => {
      const src = 'fn double(n: Nat) -> Nat { n + n } double(1 + 2)'
      await settled(view, src)
      click('lambda', '↺')
      for (let s = 0; s < 7; s += 1) click('lambda', '▶')
      expect(stepText('lambda')).toContain('step 7')
      await lambdaSettled()
      linkAt(view, src.indexOf('1 + 2') + 2)
      await until(() => linkedSource() === '1 + 2', '1 + 2 linked')
      await until(() => lambdaMark('linked') !== null, '1 + 2 marked')

      const runs = markedNodes('linked').map((n) => n.map((t) => t.textContent ?? '').join(''))
      expect(runs, 'the marked stretches of the term').toHaveLength(2)
      expect(runs[0], 'two copies of one construct print alike').toBe(runs[1])

      await settled(view, 'let x: Nat = 40; x + 2')
    })

    // A REAL NESTED LINK: at step 27 of `fact(4)`, in the code layout, a link to `fact(n - 1)` marks one copy
    // over many rows and another inside it. The term is sized inline for 80 columns and to draw every row, as a
    // bar cut off by the drawn rows fails `markedNodes`; the first precondition shows the sizing took effect.
    it('reads a linked copy nested inside another as two copies, the inner inside the outer', async () => {
      const term = lambdaTerm() as HTMLElement
      const style = term.getAttribute('style')
      const ctx = document.createElement('canvas').getContext('2d') as CanvasRenderingContext2D
      ctx.font = getComputedStyle(term).font
      const ch = ctx.measureText('0000000000').width / 10
      Object.assign(term.style, { flex: 'none', width: `${LANES + 84.5 * ch}px`, height: '700px' })
      // RESTORED HOWEVER THE TEST ENDS, as every later test in the file shares this term.
      onTestFinished(() => {
        if (style === null) term.removeAttribute('style')
        else term.setAttribute('style', style)
      })
      await settled(view, fact)
      click('lambda', '↺')
      for (let s = 0; s < 27; s += 1) click('lambda', '▶')
      expect(stepText('lambda')).toContain('step 27')
      await lambdaSettled()
      linkAt(view, fact.indexOf('fact(n - 1)') + 'fact'.length)
      await until(() => linkedSource() === 'fact(n - 1)', 'fact(n - 1) linked')
      await until(() => lambdaMark('linked') !== null, 'fact(n - 1) marked')
      const rows = term.querySelectorAll('.term-line')
      expect(columnsAt(term.clientWidth, ch), 'precondition: the inline width took').toBe(80)
      // THE SPACER HOLDS EVERY LAID-OUT ROW'S HEIGHT; a row's `aria-setsize` counts only its siblings.
      const laidOut = Number.parseFloat((term.querySelector('.term-spacer') as HTMLElement).style.height) / LINE_HEIGHT
      expect(rows.length, 'precondition: every row drawn').toBe(laidOut)
      const starts = term.querySelectorAll('.term-bar[data-lane="linked"][data-first]')
      expect(starts, 'precondition: both copies over several rows, so both are bars').toHaveLength(2)

      const copies = markedNodes('linked')
      expect(copies, 'the marked stretches of the term').toHaveLength(2)
      const [outer, inner] = copies as [HTMLElement[], HTMLElement[]]
      expect(inner.length, 'precondition: the inner copy has words').toBeGreaterThan(0)
      expect(
        inner.every((t) => outer.includes(t)),
        'the inner copy’s words are the outer’s',
      ).toBe(true)
      expect(outer.length, 'the outer copy has words of its own').toBeGreaterThan(inner.length)

      await settled(view, 'let x: Nat = 40; x + 2')
    })

    // AN EDIT CLEARS ALL THREE PANES. `linkMark` clears its own decoration on `docChanged`, and `main.ts`'s
    // update listener calls `linkWiring.clearLink()`, which sets `linkable = false` / `link = null`, in the
    // SAME synchronous dispatch, well before any debounced worker round trip could confirm the edit even
    // compiles. All the assertions below are checked with no `await` after the edit: a version that needed
    // one would be proving the wrong thing.
    it('clears all three panes on an edit, not only the source echo, and says linking will resume', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      // Step 0, so this test can prove the λ view was actually painted before the edit, not merely that
      // it stayed unmarked the whole time.
      click('lambda', '↺')
      await lambdaSettled()
      linkAt(view, 'let x: Nat = 40; x + 2'.indexOf('x + 2'))
      await until(() => linkedSource() !== '')
      await until(() => lambdaMark('linked') !== null)
      expect(linkedRowCount()).toBeGreaterThan(0)

      view.dispatch({ changes: { from: view.state.doc.length, insert: ' ' } })
      expect(linkedSource()).toBe('')
      expect(linkStatus()).toContain('resumes')
      expect(lambdaMark('linked')).toBeNull()
      expect(linkedRowCount()).toBe(0)

      // Leave the buffer settled, in case a test added after this one assumes it is.
      await settled(view, 'let x: Nat = 40; x + 2')
    })

    // THE THIRD LINK DIRECTION, λ -> SOURCE: a click on a token links the construct its node belongs to —
    // its own link, or its nearest ancestor's (`Tree.linkedAncestor`, the innermost).
    it('clicking a λ token lights the specific source construct its node belongs to', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      click('lambda', '↺')
      await lambdaSettled()

      linkAt(view, 'let x: Nat = 40; x + 2'.indexOf('x + 2'))
      await until(() => lambdaMark('linked') !== null)
      const first = linkedSource()

      // The first token of the first line — a node the target does not contain, so the assertion is that
      // the click moved the link rather than that it left it alone.
      const token = document.querySelector<HTMLElement>(
        '[data-leaf="lambda-0"] .term-line [data-node]:not(.term-gutter)',
      )
      expect(token, 'the first line has a token').not.toBeNull()
      expect(token?.closest('.term-mark.is-linked') ?? null, 'not in a linked run').toBeNull()
      expect(
        token?.closest('.term-line')?.querySelector('.term-bar[data-lane="linked"]') ?? null,
        'nor a bar',
      ).toBeNull()
      token?.click()
      await until(() => linkedSource() !== first)
      // THE SPECIFIC CONSTRUCT: the first token is the root application's head, the `let`'s own lowering.
      expect(linkedSource()).toBe('let x: Nat = 40;')
      expect(view.state.doc.toString()).toContain(linkedSource())
    })

    // A NEW PIN SCROLLS THE λ VIEW ONCE, TO THE PIN'S FIRST NODE — WHEN THE PIN CAME FROM ANOTHER VIEW. At
    // step 1, with the `40` chip opened, the numeral is a column of `(f` rows taller than the view, and
    // `x + 2`'s node is the root application: its first row is row 0 and its closing parens end the numeral.
    /** Whether row `line` of the λ view is drawn inside the view's visible box. */
    const rowShown = (term: HTMLElement, line: number): boolean => {
      const row = term.querySelector<HTMLElement>(`.term-line[data-line="${line}"]`)
      if (row === null) return false
      const r = row.getBoundingClientRect()
      const box = term.getBoundingClientRect()
      return r.top >= box.top - 1 && r.bottom <= box.bottom + 1
    }
    /** Step 1 of `let x: Nat = 40; x + 2`, the `40` chip opened, the view scrolled to its end: row 0 is off screen. */
    const scrolledToTheNumeral = async (): Promise<HTMLElement> => {
      await settled(view, 'let x: Nat = 40; x + 2')
      click('lambda', '↺')
      click('lambda', '▶')
      expect(stepText('lambda')).toContain('step 1')
      await lambdaSettled()
      const term = document.querySelector<HTMLElement>('[data-leaf="lambda-0"] .term') as HTMLElement
      const chip = [...term.querySelectorAll<HTMLElement>('.term-chip')].find((c) => c.textContent === '40')
      expect(chip, 'no 40 chip to open').toBeDefined()
      chip?.click()
      await frames()
      await until(() => scrollHeldAt(term, term.scrollHeight), 'the λ view scrolled to its end')
      await frames()
      expect(term.scrollTop, 'the view does not scroll, so nothing here can move it').toBeGreaterThan(0)
      expect(rowShown(term, 0), 'row 0 is on screen, so a scroll to it would not be one').toBe(false)
      return term
    }

    it('a source link scrolls the λ view to the construct when its first node is off screen', async () => {
      const term = await scrolledToTheNumeral()
      const before = term.scrollTop
      linkAt(view, 'let x: Nat = 40; x + 2'.indexOf('+'))
      await until(() => linkedSource() === 'x + 2', 'x + 2 linked from source')
      await frames()
      expect(term.scrollTop).toBeLessThan(before)
      expect(rowShown(term, 0), 'the first node’s row is still off screen').toBe(true)
      expect(term.querySelector(markStart('linked'))?.closest<HTMLElement>('.term-line')?.dataset.line).toBe('0')
    })

    // A CLICK IN THE VIEW PINS WHAT IS UNDER THE POINTER, so the view stays where it is — even when the
    // construct the click links starts far above it. Enter on a row with nothing closed on it links through
    // the same path.
    it('a λ click links without scrolling the view it was made in', async () => {
      const term = await scrolledToTheNumeral()
      const before = term.scrollTop
      const box = term.getBoundingClientRect()
      const shown = [...term.querySelectorAll<HTMLElement>('.term-line')].filter((r) => {
        const b = r.getBoundingClientRect()
        return b.top >= box.top - 1 && b.bottom <= box.bottom + 1
      })
      const isToken = (t: HTMLElement) =>
        !['term-gutter', 'term-chip', 'term-fold'].some((c) => t.classList.contains(c))
      // THE LAST TOKEN ON SCREEN, among the numeral's closing parens.
      const row = [...shown].reverse().find((r) => [...r.querySelectorAll<HTMLElement>('[data-node]')].some(isToken))
      const token = [...(row?.querySelectorAll<HTMLElement>('[data-node]') ?? [])].filter(isToken).at(-1)
      expect(token, 'no token on screen to click').toBeDefined()
      const line = Number(row?.dataset.line)
      token?.click()
      await until(() => linkedSource() === 'x + 2', 'x + 2 linked from the λ view')
      await frames()
      expect(term.scrollTop, 'the click scrolled its own view').toBe(before)
      expect(rowShown(term, line), 'the clicked row left the screen').toBe(true)
    })

    // A SOURCE-ORIGINATED LINK SCROLLS THE TABLE EVEN WHILE IT FOLLOWS THE MACHINE. NEITHER SCROLL TEST BELOW
    // EXERCISES THIS: `follows the machine into view with no user scroll at all` only proves the table lands
    // somewhere non-zero on its own, and `stops following once the user scrolls` scrolls the table MANUALLY
    // first, which detaches `Follow` before any link is ever in play. This is the one that links from source
    // while following is still on, which is the default a user hits on every fresh compile.
    it('a source-originated link scrolls the table into view even while it is still following the machine', async () => {
      await settled(view, BIG)
      await toNewest('tm')
      const followedTop = table().scrollTop
      // Sanity: following put the table somewhere real — if this were 0, the assertion below could not
      // tell "the link moved it" from "nothing here ever moves".
      expect(followedTop).toBeGreaterThan(0)
      const reattach = document.querySelector('[data-leaf="tm-0"] .table-reattach') as HTMLButtonElement
      // Nothing has scrolled manually yet, so `Follow` is still attached.
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')

      // `f(head(xs))` — `map`'s higher-order `f` parameter, called through a closure rather than a
      // statically-resolved callee — is the one construct in `BIG` that owns machine states at all.
      // Position `+1` lands on `(`, a byte no narrower child span (`f` alone, or `head(xs)`) covers, so it
      // resolves to the call expression itself rather than the bare callee `Var`.
      // THE SCROLL'S OWN EVENT IS AWAITED BEFORE ANYTHING IS READ. It comes a frame after the link and
      // redraws the table, so a read in the link's own turn cannot see what that redraw does.
      const echo = scrollEcho(table())
      linkAt(view, BIG.indexOf('f(head(xs))') + 1)
      await until(() => linkedRowCount() > 0)
      await echo()

      // A LINKED BLOCK MUST ACTUALLY BE ON SCREEN, which virtualization only renders once the table has
      // actually scrolled there. Were following to overwrite the link's scroll, `scrollTop` would never
      // leave `followedTop` and this would stay null.
      expect(document.querySelector('[data-leaf="tm-0"] .state-row.is-linked')).not.toBeNull()
      expect(table().scrollTop).not.toBe(followedTop)

      // FOLLOWING ITSELF WAS NOT DISTURBED — the other half of 5b design §5.1 and `setLink`'s own doc: a
      // link's scroll holds until the machine moves and is not a reattach/detach decision, so `Follow`'s own
      // flag must read exactly as it did before the link ran.
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')

      // Leave the buffer settled, in case a test added after this one assumes it is.
      await settled(view, 'let x: Nat = 40; x + 2')
    })

    /**
     * THE SELF-LOOP CASE, THROUGH THE REAL TM VIEW (Plan 7 part 5 spec amendment 21). The rule table's follow
     * row is the current state's own header row, and a step that loops in its state — the ordinary case in a
     * compiled machine — leaves that row exactly where it was: a hold keyed on the followed row instead of the
     * frame would outlive such a step, leaving the table parked on the link's block, the current rule off
     * screen, with no reattach offered because following itself was never touched.
     *
     * THE SELF-LOOPING STEP IS FOUND, NOT HARDCODED. `BIG`'s compiled machine self-loops early and often, but
     * pinning a step number to it would make this test pass for the wrong reason the day `BIG` or its
     * compilation changes; scanning for one and asserting the precondition directly (`stateAfter`, below)
     * keeps the test honest about what it needs.
     */
    it("a step that loops in its own state still releases a source-originated link's hold on the table", async () => {
      await settled(view, BIG)
      const reattach = document.querySelector('[data-leaf="tm-0"] .table-reattach') as HTMLButtonElement
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')

      // `↺` TO STEP 0, then walk forward until one step leaves the current state's name unchanged from the
      // step before it. The 500 synchronous `▶` clicks rely on `↺` being a seek, with nothing evicted: a
      // rewind would leave `▶` off until the leg's first frames come.
      click('tm', '↺')
      let prev = currentStateName()
      let loopStep = -1
      for (let i = 0; i < 500 && loopStep < 0; i += 1) {
        click('tm', '▶')
        const cur = currentStateName()
        if (cur !== null && cur === prev) loopStep = i
        prev = cur
      }
      expect(
        loopStep,
        "BIG's compiled machine must contain a step that leaves its state unchanged",
      ).toBeGreaterThanOrEqual(0)

      // BACK UP TO JUST BEFORE IT, so the link below is made at the frame the self-looping step leaves the
      // followed row untouched from.
      click('tm', '◀')
      const stateBefore = currentStateName()
      // Still following: nothing above was a user scroll, so `Follow` was never detached.
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')
      const followedTop = table().scrollTop
      expect(followedTop).toBeGreaterThan(0)

      // LINK FROM THE SOURCE WHILE THE TABLE FOLLOWS, exactly as the test above, awaiting the scroll's own
      // event the same way before reading anything.
      const echo = scrollEcho(table())
      linkAt(view, BIG.indexOf('f(head(xs))') + 1)
      await until(() => linkedRowCount() > 0)
      await echo()
      expect(document.querySelector('[data-leaf="tm-0"] .state-row.is-linked')).not.toBeNull()
      const linkedTop = table().scrollTop
      expect(linkedTop).not.toBe(followedTop)

      // TAKE THE ONE STEP THAT LOOPS IN ITS OWN STATE, and check the precondition the whole test depends on
      // directly, rather than trusting the scan above at a distance.
      click('tm', '▶')
      const stateAfter = currentStateName()
      expect(stateAfter, 'the precondition: this step must leave the current state unchanged').toBe(stateBefore)

      // THE TABLE IS BACK ON THE CURRENT STATE'S ROW, not still parked on the link's block. A hold keyed on
      // the followed row alone could not see this step move anything, because the row it follows did not —
      // only the frame did.
      expect(document.querySelector('[data-leaf="tm-0"] .state-row.is-current')).not.toBeNull()
      expect(table().scrollTop).not.toBe(linkedTop)
      expect(table().scrollTop, 'following recomputes the very same target it had before the link').toBe(followedTop)
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')

      // Leave the buffer settled, in case a test added after this one assumes it is.
      await settled(view, 'let x: Nat = 40; x + 2')
    })

    it('renders only the visible rows, not the whole machine', async () => {
      await settled(view, BIG)
      // `settled` resolves on the RESULTS pane going idle, which is not the same event as THIS
      // program's table being on screen.
      //
      // WAITING FOR `.state-row` TO BE NON-EMPTY IS NOT ENOUGH: the previous test leaves its own rows in
      // the DOM, so the wait is satisfied instantly by a stale table and the geometry below is read
      // against the wrong program. The readiness signal has to be specific to `BIG` — its spacer is
      // exactly 25,852 rows x ROW_HEIGHT.
      await until(() => spacer().style.height === BIG_SPACER)
      const rows = document.querySelectorAll('[data-leaf="tm-0"] .state-row')
      // THE SCROLL CONTAINER MUST ACTUALLY BE BOUNDED, and this asserts it rather than assuming it.
      // The TM view's flex rules (Plan 7 part 4 spec §9.1) are what bound it, and Vitest serves its own
      // tester HTML — `tests/browser/setup.ts` is what gets `style.css` onto that page. If that setup
      // ever breaks, the box lays out at its full content height, nothing bounds the window
      // `VirtualGrid`'s `draw` (through `TmPane`'s `#drawTable`) computes, and every draw during
      // recording renders every row. THERE IS NO CLAMP IN `TmPane` TO FALL BACK ON:
      // untested defence encoding a CSS rule in TypeScript is worse than the gap it papers over. So the
      // failure is not an assertion below reading the wrong number: it is `await settled(view, BIG)` above
      // never resolving, because recording 25,852 rows' worth of frames through a renderer that redraws
      // all of them every step does not finish inside `until`'s budget, and the whole test times out
      // before reaching the expectations that follow.
      // THIS is the bounded-container assertion.
      expect(table().clientHeight).toBeLessThan(window.innerHeight)
      const bound = Math.ceil(table().clientHeight / ROW_HEIGHT) + 1 + 2 * OVERSCAN
      expect(rows.length).toBeLessThanOrEqual(bound)
      // The property, stated as the thing it is: far fewer rows than the machine has. `map_fold` is
      // 25,852, so a renderer that drew them all would fail this by two orders of magnitude.
      expect(rows.length).toBeLessThan(200)
      // `ROW_HEIGHT` and `.state-row`'s CSS `height` are two numbers with nothing tying them together —
      // `bound` above is computed from the same constant this asserts, so a mismatch between the two
      // would self-cancel there. Measure a real row instead of trusting the constant.
      const first = rows[0]
      expect(first).toBeDefined()
      expect(first?.getBoundingClientRect().height).toBe(ROW_HEIGHT)
    })

    it('highlights the current state and outlines the rule about to fire', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      await toNewest('tm')
      // `settled` waits for the run's result, after the TM leg's first fill, inside which this program's TM run ends:
      // `toNewest`'s `⏭` goes to its last step, `halt`, and starts no run to stop. `frame.rule` is `null` there, so
      // `is-next` would be empty at this exact frame. `◀` once steps back to the frame whose rule fires INTO halt,
      // which is where a rule is actually about to fire.
      expect(stepText('tm'), 'precondition: the TM view on its run’s last step').toMatch(
        /^step ([\d,]+) of \1(?![\d,])/,
      )
      click('tm', '◀')
      expect(document.querySelectorAll('[data-leaf="tm-0"] .state-row.is-current').length).toBe(1)
      expect(document.querySelectorAll('[data-leaf="tm-0"] .state-row.is-next').length).toBe(1)
    })

    it('moves the highlight as the machine steps', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      await toNewest('tm')
      // Same frontier fact as above: `▶` is a no-op here (`transport.ts`'s `forward`, mirroring the λ
      // leg's 'does nothing when ▶ is pressed at the frontier of a run that already ended'), so stepping
      // must go backward to move at all.
      const before = document.querySelector('[data-leaf="tm-0"] .state-row.is-current')?.textContent
      // Several steps, not one: a machine can re-enter the same state, so a single ◀ proves nothing.
      for (let i = 0; i < 8; i += 1) click('tm', '◀')
      expect(document.querySelector('[data-leaf="tm-0"] .state-row.is-current')?.textContent).not.toBe(before)
    })

    // NOTHING ELSE IN THIS SUITE EXERCISES THE POSITIVE CASE. `stops following once the user scrolls`
    // below only proves `scrollTop` stays put after a detach — a table that never follows at all would
    // satisfy it just as well. `BIG` is the fixture that can show the difference: `setProgram` parks
    // `scrollTop` at 0, and by the time recording settles the frontier's row is far enough down
    // `map_fold`'s 25,852 rows that only an actual write moves it, and only an actual write keeps
    // `.is-current` inside the rendered window at all.
    it('follows the machine into view with no user scroll at all', async () => {
      await settled(view, BIG)
      await toNewest('tm')
      expect(table().scrollTop).toBeGreaterThan(0)
      expect(document.querySelector('[data-leaf="tm-0"] .state-row.is-current')).not.toBeNull()
    })

    it('stops following once the user scrolls', async () => {
      await settled(view, BIG)
      await toNewest('tm')
      // `▶` at this frontier would be `client.extend()` — an async worker round trip — and asserting
      // right after the click loop with no `await` would pass whether or not detach worked, since no
      // redraw happens before the assertion runs. `◀` moves the head and redraws synchronously
      // (`transport.ts`'s `back` calls `leg.hist.back()` then `draw()` with no worker involved), so it is
      // the one that actually exercises whether a detached table still gets re-centred.
      table().scrollTop = 0
      table().dispatchEvent(new Event('scroll'))
      for (let i = 0; i < 5; i += 1) click('tm', '◀')
      // Literal 0, NOT a `parked` variable read after the dispatch: the scroll handler re-centres
      // synchronously inside that same dispatch when detach fails, so a value captured post-dispatch
      // would already reflect the bug and make this comparison pass vacuously either way.
      expect(table().scrollTop).toBe(0)
    })

    // Permanent follow toggle (design §3.7/§4): stays visible in the header, reflects detached state with
    // aria-pressed="false", and clicking it redraws immediately while keeping focus on the button.
    it('reattaches through its permanent follow toggle, keeping focus on the button', async () => {
      await settled(view, BIG)
      await toNewest('tm')
      const reattach = document.querySelector('[data-leaf="tm-0"] .table-reattach') as HTMLButtonElement
      expect(reattach).not.toBeNull()
      expect(reattach.hidden).toBe(false)
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')
      const followedTop = table().scrollTop

      table().scrollTop = 0
      table().dispatchEvent(new Event('scroll'))
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('false')

      reattach.focus()
      reattach.click()
      // No step happened, so a working reattach recomputes the same target it had before detaching —
      // this asserts the redraw is synchronous with the click, not merely that following resumed.
      expect(table().scrollTop).toBe(followedTop)
      expect(reattach.hidden).toBe(false)
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')
      expect(document.activeElement).toBe(reattach)
    })

    // A SCROLL EVENT ARRIVING WHILE THE TABLE IS HIDDEN MUST NOT DETACH IT.
    //
    // `VirtualGrid`'s `draw` (through `TmPane`'s `#drawTable`) writes `scrollTop`, and the browser
    // delivers that write's `scroll` event at the next rendering update rather than synchronously. Hiding
    // the table in between lands the echo on a `display: none` box, where `scrollTop` reads back 0 —
    // further from the expected position than any tolerance — so without a guard the table would detach
    // with no user gesture at all and the highlighted row would leave the DOM.
    //
    // THE EVENT IS DISPATCHED RATHER THAN AWAITED, deliberately. Whether a real echo is in flight at the
    // moment of the hide depends on whether that step moved the follow target at all, which depends on
    // the program. Dispatching puts the event where the mechanism needs it, so the test fails whenever the
    // guard is removed instead of whenever the timing happens to line up.
    it('ignores a scroll that arrives while the table is hidden', async () => {
      await settled(view, BIG)
      await toNewest('tm')
      const toggle = document.querySelector(
        '[data-leaf="tm-0"] [data-panel="rules"] .panel-toggle',
      ) as HTMLButtonElement
      const reattach = document.querySelector('[data-leaf="tm-0"] .table-reattach') as HTMLButtonElement
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')

      toggle.click()
      table().dispatchEvent(new Event('scroll'))
      toggle.click()

      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')
      expect(document.querySelector('[data-leaf="tm-0"] .state-row.is-current')).not.toBeNull()
    })

    // Disabling the toggle when the table is hidden makes clear following does not apply while collapsed.
    it('disables the follow toggle while the table it belongs to is closed, and restores it on reopen', async () => {
      await settled(view, BIG)
      await toNewest('tm')
      const toggle = document.querySelector(
        '[data-leaf="tm-0"] [data-panel="rules"] .panel-toggle',
      ) as HTMLButtonElement
      const reattach = document.querySelector('[data-leaf="tm-0"] .table-reattach') as HTMLButtonElement

      table().scrollTop = 0
      table().dispatchEvent(new Event('scroll'))
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('false')
      expect(reattach.title).toBe('follow current rule')

      toggle.click()
      expect(reattach.hidden).toBe(false)
      expect(reattach.disabled).toBe(true)
      expect(reattach.getAttribute('aria-pressed')).toBe('false')
      expect(reattach.title).toBe('open the panel to follow')
      toggle.click()
      // Reopening restores it, because hiding the table is not a decision to start following again.
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('false')
      expect(reattach.title).toBe('follow current rule')
    })

    // A HIDE MUST NOT POISON THE ECHO EXPECTATION. A draw while hidden would read `clientHeight` 0, so
    // `targetScrollTop` would return the UNCENTRED position — exactly `floor(viewportHeight / 2)` below the
    // real one — and record it as the scroll `Follow` should expect. The write itself would be a no-op on a
    // non-rendered box, but `#expected` would stick; and on reopen the correct target equals the restored
    // `scrollTop`, so the write would be skipped and `#expected` never corrected. A real user scroll
    // landing within the tolerance of that stale value would then be absorbed as an echo, the table would
    // not detach, and the next frame would yank the view back — the trap design §3.7 already names, reached
    // by a zero-viewport movement rather than a clamped one.
    it('still detaches on a user scroll after the table has been hidden and shown', async () => {
      await settled(view, BIG)
      await toNewest('tm')
      const toggle = document.querySelector(
        '[data-leaf="tm-0"] [data-panel="rules"] .panel-toggle',
      ) as HTMLButtonElement
      const reattach = document.querySelector('[data-leaf="tm-0"] .table-reattach') as HTMLButtonElement
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')

      // The poisoned value, computed the way a draw while hidden would compute it rather than hardcoded.
      const poisoned = table().scrollTop + Math.floor(table().clientHeight / 2)
      toggle.click()
      toggle.click()

      table().scrollTop = poisoned
      table().dispatchEvent(new Event('scroll'))
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('false')
    })

    // THE SCROLL RANGE MUST SURVIVE A COMPILE THAT HAPPENS WHILE THE TABLE IS CLOSED, and this is a
    // plain user sequence: close the rules panel, edit the program, reopen it.
    //
    // A `scrollTop` write CLAMPS to the current scroll height, so a spacer left at the previous program's
    // size would silently truncate the reopen write.
    it('keeps the scroll range honest across a compile with the table hidden', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      const toggle = document.querySelector(
        '[data-leaf="tm-0"] [data-panel="rules"] .panel-toggle',
      ) as HTMLButtonElement
      const reattach = document.querySelector('[data-leaf="tm-0"] .table-reattach') as HTMLButtonElement

      toggle.click()
      await settled(view, BIG)
      await toNewest('tm')
      toggle.click()
      await until(() => spacer().style.height === BIG_SPACER)

      // The echo lands a frame or two after the reopen write, so give it time to do its damage.
      await new Promise((r) => setTimeout(r, 150))
      expect(document.querySelector('[data-leaf="tm-0"] .state-row.is-current')).not.toBeNull()
      expect(reattach.disabled).toBe(false)
      expect(reattach.getAttribute('aria-pressed')).toBe('true')
    })

    it('hides and shows the table without losing the play head', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      await toNewest('tm')
      for (let i = 0; i < 4; i += 1) click('tm', '◀')
      const step = stepText('tm')
      const toggle = document.querySelector(
        '[data-leaf="tm-0"] [data-panel="rules"] .panel-toggle',
      ) as HTMLButtonElement
      toggle.click()
      expect(table().hidden).toBe(true)
      expect(toggle.getAttribute('aria-expanded')).toBe('false')
      toggle.click()
      expect(stepText('tm')).toBe(step)
    })

    it('shows no table for a program that declines the TM leg', async () => {
      // The 5a design's known one-leg program (§11, risk 9): `200` under unary overflows the TM leg and
      // leaves λ steppable.
      await settled(view, 'let x = 200; x + 1')
      expect(document.querySelectorAll('[data-leaf="tm-0"] .state-row').length).toBe(0)
      // A row count of zero alone would also be satisfied by the app failing to render at all, or by
      // `[data-leaf="tm-0"]` not existing. Pin that the page IS alive and the λ leg did compile, so this test
      // fails for a missing table rather than for a missing app.
      expect(document.querySelector('[data-leaf="tm-0"] .state-table')).not.toBeNull()
      expect(paneText('lambda')).not.toBe('')
      for (const sel of ['.table-reattach', '.diagram-reattach']) {
        const follow = document.querySelector(`[data-leaf="tm-0"] ${sel}`) as HTMLButtonElement
        expect(follow.disabled).toBe(true)
        expect(follow.getAttribute('aria-pressed')).toBe('false')
        expect(follow.title).toBe('nothing to follow')
      }
    })

    // The toggle must not disturb the table's own state either — a reopen that lost the highlight
    // would leave the play head intact and still be wrong, which `stepText` alone cannot see.
    it('keeps the highlight across a hide and show', async () => {
      await settled(view, 'let x: Nat = 40; x + 2')
      await toNewest('tm')
      click('tm', '◀')
      const current = document.querySelector('[data-leaf="tm-0"] .state-row.is-current')?.textContent
      expect(current).toBeDefined()
      const toggle = document.querySelector(
        '[data-leaf="tm-0"] [data-panel="rules"] .panel-toggle',
      ) as HTMLButtonElement
      toggle.click()
      toggle.click()
      expect(document.querySelector('[data-leaf="tm-0"] .state-row.is-current')?.textContent).toBe(current)
      expect(document.querySelectorAll('[data-leaf="tm-0"] .state-row.is-next').length).toBe(1)
    })
  })
})
