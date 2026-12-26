# View compile flags, PRs 3 and 4: several runs of a kind, then the flags box — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the rxm, TM, clif, llvm and asm views a compile flags box each, so that two views of one program can show different flags side by side, with the flags kept in the workspace and carried by share links.

**Architecture:** PR 3 (Tasks 1 to 6) makes the page hold any number of legs of a kind, each found by its exact `LegKey`, and moves a view to a new leg only once that leg has something complete to show; today's pickers still drive it, so nothing visible changes. PR 4 (Tasks 7 to 15) stores a flags line per view, adds the box and the `⋯` shortcuts, turns old settings into flags, and removes the program-level settings.

**Tech Stack:** TypeScript (`web/`, Vitest node and browser tiers, Biome), a little of `session-worker.ts`. No Rust change is planned, no new dependency and no new wasm package.

**Spec:** `docs/superpowers/specs/2026-12-18-view-compile-flags-design.md`

**Prerequisites:** PRs 1 and 2 (#342, #354) are on `main`. Symbolic TM PR 3 (`symbolic-tm-web`, the site's third encoding and its new default) edits `main.ts`, `sessions.ts`, `session-worker.ts`, `result-mark.ts`, `flag-keys.ts`, `tm-pane.ts` and `field-width.ts`. PR 3 here can be built beside it, and whichever merges second rebases. PR 4 here starts only once it is on `main`: decision 10 rests on it. Commit this plan to `docs/superpowers/plans/` in Task 1.

## Decisions made against the tree

1. **Two PRs.** `replies.ts` and `main.ts` find a leg by "the first key of its kind" in about a dozen places, and 58 browser test files drive today's pickers. Together they are too much for one review.
2. **A view keeps its old output until the new leg is complete.** A flags change sends `ensure-leg` for the new key alone, and the view's slot moves when the new run is recorded whole, or `SETTLE_MS = 250` after its `leg-ready` or first `frames`. An llvm view showing IR also waits for the new IR. An arm64 view, and a leg that cannot run, move at the listing or the `leg-ready`. Moving earlier showed wrong in-between frames in the prototype: a greyed `▷`, "Writing llvm…", a results line without the entry.
3. **History memory: a shared total, split at build time.** `HISTORY_TOTAL_BYTES = 5 * HISTORY_BYTES` (160 MiB, what five legs may hold today), and a leg gets `min(HISTORY_BYTES, total / legs wanted)` when it is compiled or ensured. A ring never shrinks while it is held; the next edit splits evenly again. There is no cap on flag sets, because a cap would need an answer on every route that opens a view.
4. **A flags line is stored per leaf with the kind it was written for,** as `{ kind, line }`. A view switched to another kind starts from that kind's default, and gets its line back when it is switched back.
5. **A stored or linked line this build refuses costs that view its flags, not the layout.** The view opens on its default. An entry of the wrong shape refuses the workspace, as its sibling fields do.
6. **`LINK_VERSION` and `WORKSPACE_VERSION` do not change.** Pages from before this read only the keys they know, so a new link still opens whole there, at default flags. They refuse a link or a stored program with no `encoding`, so both go on writing `encoding: 'binary'`, and nothing new reads it once `flags` is present. It is the literal and not `DEFAULT_ENCODING`, which becomes `symbolic`: a page from before the symbolic machine refuses that name, and would lose a stored program's text and a link's workspace. The spec says the program store stops writing all five settings: this keeps one, so that a person's text survives a rollback.
7. **A link carries each view's step.** `positions` stays as it is, for the first leg of each kind. A new `steps`, by leaf, holds the others.
8. **`⋯` shortcuts are toggle buttons** (`aria-pressed`, in a `role="group"`), because a radio cannot be unset. The closest pattern in the tree is `.panel-maximise`. The asm emitter has no flag, so it stays a `radiogroup` with `clif` checked.
9. **The box refuses `live-frames` outside the TM view** in TypeScript. The shared parser accepts it, and the spec makes that difference deliberate.
10. **A TM line never holds a flag its encoding refuses.** The parser takes `--field-width` only with unary or binary, and `--reg-tapes` only with symbolic (`FlagError::NotWithEncoding`). So a pick of another encoding in `⋯` takes the other machine's flag out of the line, `⋯` has no width while the machine is symbolic, and a new TM view's box starts as `--encoding symbolic`, the site's default written out, since the command line's default is binary. `--reg-tapes` has no shortcut; the box takes it typed.

**Confirmed by Davey, 2026-12-23:**

- With no TM view on screen, the TM result uses the hidden TM view's flags, and rxm likewise, so hiding a view never changes a result.
- The results line's labels: `rxm (-O2) 15 · 57 instructions` where a kind has several entries, `rxm 15 · …` where it has one.
- Past five distinct runs, each keeps a shorter history (decision 3).
- Picking symbolic in `⋯` drops a pinned width for good (decision 10). Symbolic TM PR 3 keeps the width and brings it back with binary, which a flags line cannot do without a second, hidden setting.
- Two TM views can show different encodings, symbolic beside binary included. The flags spec asks for it; the symbolic spec leaves it out of its own PR.

## Global Constraints

- The flags are the CLI's flags, parsed by `parseFlags(view, line)` from `web/pkg`. No second parser in TypeScript.
- A line is refused past 512 bytes or 64 tokens (`MAX_LINE_BYTES`, `MAX_LINE_TOKENS` in `flags.rs`). The page checks the length before the line reaches wasm.
- Colours come from `web/src/palettes.ts`. No text or control touches a pane's or the window's edge. Nothing that appears unprompted shifts the page. Labels use plain words.
- No view's header is taller than on `main` at 1280, 1440 and 1920 px, tiled in two columns and split again.
- Source cites a symbol, never `file:line`. A comment says why, not what the code used to do.
- Every commit typechecks and passes Biome. Never `--no-verify`.
- Heavy runs go one at a time under the machine's lock and memory cap (the task's handoff has the command).
- A browser test file runs with `pnpm exec vitest run --project browser <path>`; the timing files need `--project browser-timing`.

## Review Focus

1. **A stored or linked line naming a flag this build does not have** (an old pass name, a newer page's link): that view opens on its default, and the layout and every other view's flags stay (Task 8, Task 9).
2. **A second flags change before the first has answered:** the view goes from its old output to the last line's, never showing the middle one, and the middle leg is dropped (Task 3).
3. **Flags changed while the source does not compile:** they are kept and used by the next compile that succeeds (Task 11).
4. **A shortcut picked while the box holds a refused line:** it rewrites the line in force, not the refused text, and the message goes (Task 11).
5. **One of two views sharing a run changes its flags while that run plays:** the other keeps playing from its step (Task 3).

---

# PR 3: the page holds several runs of a kind

### Task 1: Replies find their leg by its exact key

**Files:**
- Modify: `web/src/replies.ts` (`findKeyOfLeg`, `resolveLegKey`, `pushFrames`, the `compiled`, `leg-ready`, `result`, `clif-listing`, `asm-listing`, `asm-load` arms), `web/src/readout.ts` (`ProgramResult`), `web/src/results.ts`, `web/src/link.ts`, `web/src/session-worker.ts` (`onEnsureLeg`, `compile`)
- Test: `web/tests/node/replies.test.ts`, `web/tests/node/results.test.ts`, `web/tests/browser/multi-flags-worker.test.ts`

**Interfaces:**
- Produces:
  - `ProgramResult`'s `rxmCompiled: Readonly<Record<LegKey, number | null>>`, and `resultRows(legs: ResultLegs, rxmCompiled?: Readonly<Record<LegKey, number | null>>): Row[]`
  - `LinkIndex.deleteRxmOwner(rxmKey: LegKey): void` and `deleteTmOwner(tmKey: LegKey): void`
  - `createReplies`'s `asm` dependency loses `target()`, and `clif` and `asm` lose `absent()`
- Rule for every arm: a reply for a key `session.legs` does not have is ignored. No arm renames a leg or falls back to another key. The page therefore calls `session.ensureLeg(key)` for every want before it posts a `compile`.

- [ ] **Step 1: Write the failing node tests** in `replies.test.ts`, with keys `rxm:0`, `rxm:3ff`, `clif:0:none`, `clif:0:speed`, `asm:0:none:x86-64`, `asm:0:none:arm64`:
  - `frames for a dropped leg reach no other leg of its kind`: with only `rxm:0` held, `frames` for `rxm:3ff` leave its history length unchanged.
  - `a leg-ready for a dropped leg does not bring it back`: `session.legs.has('rxm:3ff')` is `false` after it.
  - `compiled fills two rxm legs and two TM legs under their own keys`: each leg's `total` is its own status's `total_steps`.
  - `a result keeps the part of every leg the page holds, and no other`: parts for `rxm:0`, `rxm:3ff` and a dropped `rxm:1` give a program with exactly the first two.
  - `each rxm row ends at its own run's length`: `rxmCompiled` equals `{ 'rxm:0': 84, 'rxm:3ff': 57 }`.
  - `a failed arm64 load clears no x86-64 leg`: the x86-64 leg keeps its program and its part in the result.
- [ ] **Step 2: Run them.** `pnpm exec vitest run --project node tests/node/replies.test.ts`. Expected: the six fail.
- [ ] **Step 3: Implement.** Delete `findKeyOfLeg` and `resolveLegKey`. Bring the two `LinkIndex` deletes back from `0963ad0c`.
- [ ] **Step 4: Replace the tests that pin the old fallback** ("is the first of two, in the order the compile asked for them", "rekeying asm and clif legs when worker key changes", "does not rekey active clif or asm panes or pollute session maps on invalid-flag sentinel errors", and the one that expects `absent()`). Each either states the exact-key rule or goes; list them in the task report.
- [ ] **Step 5: Write the failing worker test** `an ensure-leg whose flags do not parse leaves the session running`, for all five views: post `flags: '--nope'`, then `{ view: 'rxm', flags: '-O1' }`. Expect a `leg-ready` for the `-O1` key and no `worker-error`. Implement it: the worker skips a want whose line it cannot parse, in `ensure-leg` and in `compile`, and the `clif:invalid` and `asm:invalid` keys go.
- [ ] **Step 6: Write the test** `the deepest program the default flags run also answers at -O2`: take the program `depth-cap.test.ts` builds at its limit, ensure rxm and TM legs at `-O1` and `-O2`, and expect a `leg-ready` for each (available or declined) and no `worker-error`. If wasm runs out of stack here, stop and report: the fix is in Rust and outside this plan.
- [ ] **Step 7: Run** both test files and `pnpm run typecheck`. Expected: pass.
- [ ] **Step 8: Commit** with the plan file: `Find each reply's leg by its exact key`.

### Task 2: An edit holds every clif and asm leg

**Files:**
- Modify: `web/src/replies.ts` (`recompileHoldLegs`, the `compiled` and `result` arms, `landing`), `web/src/sessions.ts` (`clifHold`, `asmHold`)
- Test: `web/tests/node/replies.test.ts` (`recompile hold for clif and asm`)

**Interfaces:**
- Consumes: Task 1's exact-key rule.
- Produces: `recompileHoldLegs(legs): readonly LegKey[]`, every clif and asm key with a program. `landing` is per key.

- [ ] **Step 1: Write the failing tests:**
  - `an edit holds both clif legs until each one's own listing lands`: after `compiled`, both programs are still the old ones; the first listing replaces the first alone.
  - `a result that comes during the hold keeps each held leg's own part`: two different held parts stay under their own keys.
  - `an error listing for one asm leg ends that leg's hold alone`.
- [ ] **Step 2: Run, and see them fail. Step 3: Implement. Step 4: Run** the whole file. Expected: pass.
- [ ] **Step 5: Commit:** `Hold every clif and asm run across an edit`.

### Task 3: `view-legs.ts` asks for, moves and drops legs

**Files:**
- Create: `web/src/view-legs.ts`
- Delete: `web/src/leg-sync.ts` and its test, once `main.ts` stops using them
- Modify: `web/src/main.ts` (`clifWantMap`, `asmWantMap`, `legWantsNow`, `syncLeg`, `dropSyncedLeg`, `forgetPart`, `currentLegKey`, `dropUnusedLlvm`), `web/src/transport.ts` (`llvmOf` passes the view's own flags)
- Test: `web/tests/node/view-legs.test.ts`

**Interfaces:**
- Consumes: `Session.ensureLeg`, `dropLeg`, `legs`, `client`; `PaneSlot.setKey`; `LlvmIr.load`, `answer`, `want`; Task 1's `LinkIndex` deletes.
- Produces:

```ts
export const SETTLE_MS = 250
/** One view's wish: `id` is its leaf, or 'rxm' or 'tm' for the run the results line always has. */
export type ViewWant = { readonly id: string; readonly kind: ViewKind; readonly key: LegKey; readonly flags: string }
export type ViewLegs = {
  /** What a compile asks for: each distinct key once, in the results line's order. Creates the page's legs for them. */
  compileWants(): readonly LegWant[]
  /** After the wants, the tree or a compile changed: ask for what is missing, move what is ready, drop what is unused. */
  reconcile(): void
  /** After `replies.ts` stored `reply`. */
  heard(reply: RunReply): void
  /** After a failed package load: ask again for every leg of `kind`, under raised epochs. */
  retry(kind: 'clif' | 'asm'): void
}
export function createViewLegs(deps: {
  readonly session: Session
  readonly wants: () => readonly ViewWant[]
  readonly shown: () => readonly PaneEntry<ViewKind>[]
  readonly llvm: Pick<LlvmIr, 'load' | 'answer' | 'want'>
  readonly links: () => LinkIndex | null
  /** Some view moved: bring panes, llvm asks and the page up to date. */
  readonly moved: () => void
}): ViewLegs
```

- Rules the signature does not show:
  - The move rule is decision 2.
  - A leg is dropped when no want names it and no view on screen shows it. Its owner column goes when no live leg has that rxm or TM key.
  - A view parked in another arrangement keeps no leg.
  - Nothing is asked or dropped while `session.client.awaitingRun`.
  - The prototype's version is `reconcileLegs`, `swapReady`, `collectLegs` and `legsAfter` in its `main.ts`. Use it as a reference, not as a source to copy.

- [ ] **Step 1: Write the failing node tests** with a fake client that records posts, and fake timers:
  - `moves a view when its new run is recorded whole`: not at `leg-ready`, not at `frames` with `done: null`, but at `frames` with `done: 'ended'`.
  - `moves it SETTLE_MS after leg-ready when the run is still recording`: not at 249 ms, moved at 250.
  - `moves at once to a leg that cannot run`.
  - `an llvm view showing IR waits for the new IR, and one showing none does not`.
  - `an arm64 view moves at its listing`.
  - `goes from the first line to the third when two changes come before an answer`: the second key gets one `drop-leg`, and no slot ever held it.
  - `leaves a view sharing the old run where it is`: its key, its head and `playing` are unchanged, and the old key gets no `drop-leg`.
  - `asks once for a key two views want`.
  - `asks nothing while a compile is awaited, and asks after its compiled`.
  - `retry raises the epoch of every leg of the kind`.
- [ ] **Step 2: Run, and see them fail. Step 3: Implement `view-legs.ts`. Step 4: Run.** Expected: pass.
- [ ] **Step 5: Wire `main.ts`**, with wants built from today's settings, one line per kind through `flagsLineForTm`, `flagsLineForClif` and `flagsLineForAsm`, plus the rxm and TM runs that always exist. `syncOpenAsmPanes` gives each pane the config of its own key.
- [ ] **Step 6: Run the switch tests:** `clif-switch`, `clif-switch-frames`, `clif-switch-hold`, `asm-switch`, `asm-fetch-arm64`, `recompile-swap`, `recompile-swap-clif-asm`, `llvm-recompile`, `tm-encoding`, `share-open-clif`. Rewrite a test that pins the replaced mechanism to pin what a person sees, and list each in the report. A changed picture is a bug, not a test to update.
- [ ] **Step 7: Commit:** `Move a view to its new run when it is ready`.

### Task 4: The results line and panel have an entry per run

**Files:**
- Modify: `web/src/readout.ts`, `web/src/results.ts` (`partOf`), `web/src/result-mark.ts`, `web/src/view-legs.ts`, `web/src/main.ts`
- Test: `web/tests/node/readout.test.ts`, `web/tests/node/results.test.ts`

**Interfaces:**
- Produces:
  - `ResultEntry = { readonly key: LegKey; readonly flags: string }` in `readout.ts`
  - `programSegments(r: ProgramResult | null, entries: readonly ResultEntry[]): Segment[]`, `programRows(r, entries): InspectorRow[]`, `createReadout(...).show(program, lines, entries)`
  - `ViewLegs.entries(has: (key: LegKey) => boolean): readonly ResultEntry[]`: in the order rxm and llvm, TM, clif, asm, and by view within a kind. A view whose new key has no result yet keeps its last entry. A key appears once.
  - `partOf(r, key)` answers for the exact key alone.
- Copy: a kind with several entries names each with its flags, `rxm (-O0)`, `rxm (-O2)`, an empty line reading `-O0`. `(pinned)` marks only a unary or binary TM key that does not end in `:auto`: a symbolic key ends in its register tape count, and has no width.

- [ ] **Step 1: Write the failing tests:**
  - `names each run by its flags where a kind has several`: `rxm (-O0) 15 · 84 instructions` and `rxm (-O2) 15 · 57 instructions`.
  - `names a lone run by its kind`: `rxm 15 · 84 instructions`.
  - `marks the pinned TM run alone`: of two TM entries, one ends `width 8 (pinned)` and the other `width 4`; `tm:0:symbolic:3` is never marked.
  - `says one run declined and still shows the other`.
  - `keeps a view's entry until its new flags have a result` and `keeps the views' order when the first one changes`, in `view-legs.test.ts`.
- [ ] **Step 2: Run, and see them fail. Step 3: Implement. Step 4: Run** the node files, then `result-app`, `result-tm`, `result-list`, `strip-pinned-width` and `result-stopped` in the browser. Expected: pass, with the page's text unchanged.
- [ ] **Step 5: Commit:** `Give each run its own entry in the results line`.

### Task 5: Runs share one history budget

**Files:**
- Modify: `web/src/protocol.ts`, `web/src/history.ts` (`clear`), `web/src/sessions.ts` (`ensureLeg`, `freshLeg`), `web/src/session-client.ts` (`request`, `ensureLeg`), `web/src/session-worker.ts`, `web/src/streams.ts`, `web/src/view-legs.ts`
- Test: `web/tests/node/protocol.test.ts`, `history.test.ts`, `streams.test.ts`, `sessions.test.ts`

**Interfaces:**
- Produces:
  - `HISTORY_TOTAL_BYTES = 5 * HISTORY_BYTES` and `legBudget(legs: number): number` in `protocol.ts`; `legs` counts λ
  - `lookahead(budget: number): { readonly high: number; readonly low: number }`, a quarter and an eighth, in place of `LOOKAHEAD_HIGH` and `LOOKAHEAD_LOW`
  - `budget?: number` on the `compile` and `ensure-leg` messages, left out when it is `HISTORY_BYTES`
  - `History.clear(budgetBytes?: number)`, which also takes the matching lookahead
- Rule: the page's ring and the worker's books for one leg always use the same budget. If the worker filled more than the ring holds, the ring would drop step 0 while the view shows it.

- [ ] **Step 1: Write the failing tests:**
  - `legBudget` gives `HISTORY_BYTES` for 1 to 5 legs, half of it for 10, and never more than `HISTORY_TOTAL_BYTES` across the legs.
  - `a leg's first fill stops at its own budget` and `a leg pauses a quarter of its own budget ahead` in `streams.test.ts`.
  - `clear takes a new budget` in `history.test.ts`.
  - `a run recorded to its budget still opens on step 0`, with a ring and a stream at half the budget, beside the existing whole-budget one.
- [ ] **Step 2: Run, and see them fail. Step 3: Implement. Step 4: Run** the node project. Expected: pass.
- [ ] **Step 5: Measure,** because the spec asks for a bound chosen that way. With `test:probe:record`'s set-up and the site's largest example, a symbolic TM among the legs if `main` has it by then, record the page's heap after garbage collection with 5 legs, and with 8 legs of 8 distinct keys. Accept if the second is at most 1.1 times the first; otherwise stop and report the figures. In the same probe, time an edit with one rxm flag set and with four, and confirm the worker compiles Core once in both (`compileCore` or `compileCoreWithCaps`). Put the figures in `docs/superpowers/notes/`, dated.
- [ ] **Step 6: Commit:** `Share one history budget between the runs`.

### Task 6: Close out PR 3

- [ ] **Step 1:** Add the roadmap entry, shaped like the ones before it.
- [ ] **Step 2:** Rebase onto `origin/main`. Run `scripts/check-scoped.sh origin/main..HEAD`, the node project, and every browser file named in Tasks 1 to 5.
- [ ] **Step 3:** A fresh reviewer who did none of the work reviews the whole branch from the spec and the commit range. Fix every finding, minor ones included, or give the reason it stays.
- [ ] **Step 4:** Report to the PR queue's coordinator and wait for the go. Suggested title: `Let the page hold several runs of a kind`.

---

# PR 4: the flags box

### Task 7: `view-flags.ts`, the one module that reads and rewrites a line

**Files:**
- Create: `web/src/view-flags.ts`
- Test: `web/tests/node/view-flags.test.ts` (load `web/pkg` as `session-compile.test.ts` does)

**Interfaces:**
- Produces:

```ts
export type FlagKind = Exclude<ViewKind, 'lambda'>
export const isFlagKind: (kind: string) => kind is FlagKind
export const DEFAULT_LINE: Readonly<Record<FlagKind, string>> // tm: `--encoding ${DEFAULT_ENCODING}`, the others ''
export type ParsedLine = ParsedFlagsOk | ParsedFlagsErr       // parseFlags' two shapes, typed
export const parseLine: (kind: FlagKind, line: string) => ParsedLine
export const wantOf: (kind: FlagKind, line: string) => LegWant // an llvm view wants an rxm leg
export type Family = 'level' | 'encoding' | 'width' | 'cranelift' | 'target'
export const withFlag: (line: string, family: Family, text: string) => string
export const setIn: (line: string, family: Family) => string   // '' where the line leaves the default
export const fallbackOf: (kind: FlagKind, line: string, family: Family) => string
export const refusal: (e: ParsedFlagsErr) => string
export const takes: (kind: FlagKind) => string                 // the box's tooltip
export type OldSettings = Pick<StoredProgram, 'encoding' | 'width' | 'listing' | 'asmTarget' | 'asmListing'>
export const lineFromSettings: (kind: FlagKind, s: OldSettings) => string
```

- `parseLine` answers `TooLong` for a line over 512 bytes without calling wasm. It also answers a new `{ ok: false, kind: 'NoEffect', pass: 'live-frames' }` for `--opt` or `--no-opt live-frames` outside the TM view.
- `withFlag` replaces the family's first flag, removes later ones, appends if there is none, and removes them all for `text: ''`. For `encoding` it then takes out the flag the resulting machine refuses, `--field-width` or `--reg-tapes`; with no `--encoding` left, that machine is the default.
- `fallbackOf` reads the key `parseLine` gives for the line without that family, so no default is written down twice.
- `lineFromSettings` leaves out a stored width where the stored encoding is `symbolic`, as `flagsLineForTm` does. `-O`, `--opt-level` and `--optimize` are one family. Values may be attached (`-O2`), follow `=`, or be the next token.
- Copy for `refusal`, exact:

| Case | Text |
|---|---|
| too long | `This line is too long.` |
| unknown flag, other word | `There is no flag --foo.`, `“fast” is not a flag.` |
| no value | `--opt needs a pass name: copy-prop, const-fold, …` (every pass listed) |
| bad value | `-O can’t be “3”. It takes 0, 1 or 2.` |
| repeated | `--encoding is there twice.` |
| two levels | `--optimize and -O both set the level. Keep one.` |
| another view's flag | `An rxm view doesn’t take --encoding. It is a TM view’s flag.` |
| not with this encoding | `--field-width needs --encoding unary or binary.`, `--reg-tapes needs --encoding symbolic.` |
| CLI only | `An rxm view doesn’t take --reduce. It works only on the command line.` |
| no effect | `live-frames changes only the TM view.` |

- [ ] **Step 1: Write the failing tests:** one per row of the table; `withFlag` on `-O1 --opt dce -O2` with `-O0` gives `-O0 --opt dce`; `withFlag('--encoding=binary -O2', 'encoding', '')` gives `-O2`; `fallbackOf('clif', '-O2', 'cranelift')` is `speed` and for `''` is `none`; `fallbackOf('tm', '--encoding binary', 'encoding')` is `DEFAULT_ENCODING`; `withFlag('--encoding binary --field-width 8 -O1', 'encoding', '--encoding symbolic')` gives `--encoding symbolic -O1`, and with `''` gives `-O1`; `withFlag('--encoding symbolic --reg-tapes 3', 'encoding', '--encoding unary')` gives `--encoding unary`; 513 bytes is `TooLong` and 512 bytes of valid flags is not; `lineFromSettings` for each kind from `{ unary, 16, optimized, arm64, optimized }` gives `--encoding unary --field-width 16`, `--cranelift-opt speed`, `--cranelift-opt speed --target arm64`, and `''` for rxm and llvm; `{ symbolic, 8 }` gives `--encoding symbolic` for a TM.
- [ ] **Step 2: Write the test** `every pass but live-frames changes some example's rxm program`: compare each example at `-O0` against `-O0 --opt <pass>`, and at `-O2` against `-O2 --no-opt <pass>`. If another pass changes none, stop and report it, because the box would accept a flag that does nothing.
- [ ] **Step 3: Run, and see them fail. Step 4: Implement. Step 5: Run.** Expected: pass.
- [ ] **Step 6: Commit:** `Read and rewrite a view's flags line`.

### Task 8: The workspace keeps each view's flags

**Files:**
- Modify: `web/src/workspace.ts`, `web/src/program-store.ts`, `web/src/pane-host.ts` (`split`), `web/src/main.ts` (load, `enterTree`, `normaliseWorkspace`, `writeProgramStorage`)
- Test: `web/tests/node/workspace.test.ts`, `web/tests/node/program-store.test.ts`

**Interfaces:**
- Produces:
  - `ViewFlags = { readonly kind: FlagKind; readonly line: string }`
  - `Workspace.flags: Readonly<Record<LeafId, ViewFlags>> | null`, `null` only for a workspace stored before flags
  - `parseWorkspace(raw: string | null, accepts: (kind: FlagKind, line: string) => boolean): Workspace | null`
  - `withSettingsAsFlags(ws: Workspace, s: OldSettings): Workspace`: where `flags` is `null`, gives every live leaf of the five kinds its `lineFromSettings`, remembered arrangements included
  - `flagsOf(ws: Workspace, leaf: LeafId, kind: FlagKind): string`: the leaf's line if it was written for `kind`, else `DEFAULT_LINE[kind]`
  - `parseProgram` still reads the four optional old settings, for `withSettingsAsFlags`; `serializeProgram` stops writing them and writes `encoding: 'binary'`
- Lifecycle: `✕` drops the leaf's flags; hiding a view with its switch keeps them; a split into the same kind copies them; a kind change keeps the entry (decision 4).

- [ ] **Step 1: Write the failing tests:** a round trip of `flags`; an entry whose line `accepts` refuses is dropped and the rest of the workspace stays; a line over 512 bytes is dropped without `accepts` being called; an entry that is not `{ kind, line }` refuses the workspace; `withSettingsAsFlags` fills parked leaves and leaves a workspace that has `flags` alone; `flagsOf` for a leaf switched from TM to rxm is `''` and back to TM is the old line; a stored program with all five settings still reads, and the next write has `encoding` alone.
- [ ] **Step 2: Run, and see them fail. Step 3: Implement. Step 4: Run.** Expected: pass.
- [ ] **Step 5: Commit:** `Keep each view's flags in the workspace`.

### Task 9: Share links carry flags and every view's step

**Files:**
- Modify: `web/src/share-link.ts`, `web/src/share-positions.ts`, `web/src/main.ts` (`sharePayload`, `openLink`, start-up)
- Test: `web/tests/node/share-link.test.ts`, `web/tests/node/share-positions.test.ts`

**Interfaces:**
- Consumes: Task 8's `withSettingsAsFlags`, `flagsOf`.
- Produces:
  - `SharePayload` loses `width`, `listing`, `asmTarget` and `asmListing`, keeps `encoding` (always `'binary'`, decision 6), and gains `steps?: Readonly<Record<LeafId, number>>`, left out when empty
  - `LinkPositions.hold(gen: number, positions: ReadonlyMap<LegKey, number>)` and `forget(key: LegKey)`; `#postEpoch` is by key
- Rules: `steps` has an entry only for a view whose leg is not the first of its kind. A malformed `steps` is dropped and the link still opens. A link whose workspace has no `flags` is an old one and goes through `withSettingsAsFlags`.

- [ ] **Step 1: Write the failing tests:** `carries two rxm views' flags and steps`; `a page from before flags opens it whole` (the payload has `version: 1`, `encoding: 'binary'`, and `positions` with leg kinds alone); `an old link's settings become flags on every view they applied to`, using the frozen link and one with each of the four optional fields; `a link whose flags this build refuses opens whole, that view at its default`; `a malformed steps opens the link without them`; `gives each run its own step` in `share-positions.test.ts`.
- [ ] **Step 2: Run, and see them fail. Step 3: Implement. Step 4: Run.** The frozen-link test must pass unchanged.
- [ ] **Step 5: Commit:** `Carry each view's flags and step in a link`.

### Task 10: The box

**Files:**
- Create: `web/src/flags-box.ts`
- Modify: `web/src/style.css`
- Test: `web/tests/browser/flags-box.test.ts` (a view header on its own, no app)

**Interfaces:**
- Consumes: `parseLine`, `refusal`, `takes`.
- Produces: `FlagsPort = { readonly kind: FlagKind; current(): string; apply(line: string): void }` and `flagsBox(on: FlagsPort): { readonly el: HTMLElement; sync(): void }`. `sync` leaves an entry being typed alone.
- Look: placeholder `flags`, `aria-label` `compile flags`, the speed select's height and border, the mono font. `.view-actions` with a box is `flex: 1 1 11.5rem; max-width: 26rem`; at 14rem the rxm and llvm headers take a second row at 1280 px. The message is a manual popover under the box in the error colour, tied to the input by `aria-describedby` and `role="alert"`.

- [ ] **Step 1: Write the failing tests:**
  - `applies on Enter` and `applies when the focus leaves`, once each, with runs of spaces made single.
  - `Escape puts the line in force back`, and is prevented only while there is an entry to put back.
  - `a refused line changes nothing and moves nothing`: `apply` is not called, and the rects of the header, its children and the panel below are equal before and after.
  - `the message goes at the next press elsewhere and comes back with the focus`.
  - `the message stays inside the window` for a box at the right edge of a 1280 px window, by `var(--space-1)` or more.
  - `takes the message with it when its view closes`.
- [ ] **Step 2: Run, and see them fail. Step 3: Implement. Step 4: Run,** and again with `pnpm test:firefox tests/browser/flags-box.test.ts`. Expected: pass.
- [ ] **Step 5: Commit** with Task 11, its first caller, if a pre-commit scan reports the module unused.

### Task 11: rxm, TM and llvm views run their own flags

**Files:**
- Modify: `web/src/view-header.ts`, `web/src/machine-view-chrome.ts`, `web/src/pane-chrome.ts` (`PaneEvents`), `web/src/tm-pane.ts`, `web/src/field-width.ts`, `web/src/main.ts`, `web/src/style.css`, `web/tests/browser/harness.ts`
- Create: `web/src/flags-menu.ts`, `web/tests/browser/view-flags.test.ts`

**Interfaces:**
- Consumes: Tasks 3, 7, 8 and 10.
- Produces:
  - `ViewMenu.addToggles(g: ToggleGroup): { readonly sync: () => void }` with `ToggleGroup = { readonly label: string; readonly choices: readonly { readonly value: string; readonly label: string }[]; readonly set: () => string; readonly fallback: () => string; readonly press: (value: string | null) => void }`. Pressing the set choice calls `press(null)`. The choice `fallback` names shows a dim `default` at its end, and its accessible description is `the default`.
  - `flagsMenu(menu: ViewMenu, on: FlagsPort, box: { sync(): void }): void`. After any press every group is synced, because Cranelift's default follows the level.
  - `PaneEvents.flags?: FlagsPort`; `fieldWidth` and `encoding` go.
  - `main.ts`: `ViewLegs`' wants come from `flagsOf` for each view on screen. For rxm or TM with none on screen (an llvm view counts as an rxm one), they come from the first live hidden view of that kind, else from `DEFAULT_LINE`. `programEncoding`, `fieldWidth`, `chooseEncoding` and `chooseFieldWidth` go.
- Look: group names line up with their choices' text, in smaller dim type. All five views have `optimization` with `-O0`, `-O1`, `-O2`; TM adds `encoding`, with `unary`, `binary` and `symbolic`, and `width`, which is gone while the machine is symbolic.
- Harness: `chooseEncoding`, `encodingShown`, `widthBox`, `widthShown` and `enterWidth` keep their names and work through the menu and the box, so most of the files that use them need no edit.

- [ ] **Step 1: Write the failing browser tests** in `view-flags.test.ts`, on the first-load program:
  - `two rxm views show -O0 and -O2 at once`: `step 0 of 84` and `step 0 of 57`, and the first keeps the step it was on.
  - `a click in one marks the same construct in the other`: a click on `pc4` marks `pc3` in the `-O2` view and scrolls it into view. A click scrolls no view of its own kind today (`fanOut` in `link-wiring.ts`, the seeded pin in `draw.ts`). `Pin` gains `from?: LegKey`, the clicked view's own key, and a view stays put only when both its kind and its key are the clicked view's: an llvm view and an rxm view can share a key, and still scroll for each other.
  - `a unary, a binary and a symbolic TM each step on their own`.
  - `picking symbolic takes a pinned width out of the line, and the width out of the menu`. It replaces `brings a pinned width back with binary` in `tm-symbolic.test.ts`.
  - `an llvm view at -O2 needs no rxm view`.
  - `a shortcut rewrites its flag where it stands` and `pressing it again takes the flag out`.
  - `a shortcut picked over a refused line rewrites the line in force`, and the message is gone.
  - `flags changed while the source does not compile are used by the next compile`.
  - `hiding a TM view does not change the TM result`.
  - `another view of this starts with its neighbour's flags`.
  - `flags survive a reload`.
- [ ] **Step 2: Run, and see them fail. Step 3: Implement,** the menu first, then `main.ts`.
- [ ] **Step 4: Run every file that uses the harness helpers above,** plus `view-menu`, `view-keys-popovers` and `tm-status-line`. Tests that say the encoding or width is shared by every TM view now say it is the view's own; list them in the report.
- [ ] **Step 5: Commit:** `Give rxm, TM and llvm views a flags box`.

### Task 12: clif and asm views run their own flags

**Files:**
- Modify: `web/src/clif-pane.ts` (`listingSwitch` goes), `web/src/asm-pane.ts` (the pickers go), `web/src/asm-view.ts`, `web/src/flags-menu.ts`, `web/src/main.ts`, `web/src/style.css`
- Test: `web/tests/browser/view-flags.test.ts`, and the 15 files that drive the clif and asm pickers

**Interfaces:**
- Consumes: Task 11's `addToggles` and `flagsMenu`.
- Produces: `PaneEvents` loses `clifListing` and `asmConfig` and keeps `asmIntent`, sent when `⋯` opens on an asm view and when a target choice is hovered. `clifListing`, `asmConfig`, `chooseClifListing` and `chooseAsmConfig` leave `main.ts`.
- Copy: group `Cranelift` with `as built` (`none`) and `optimized` (`speed`); group `target` with `x86-64` and `arm64`; group `emitter` as today, `llvm` disabled with its reason.
- An asm header with no steps is as tall as one with them on the same row, so `--target` moves nothing.

- [ ] **Step 1: Write the failing tests:** `two clif views step on their own at different flags`; `an arm64 view beside an x86-64 one leaves its result and its steps`; `Cranelift's default follows the level` (`default` moves from `as built` to `optimized` after `-O2`); `an edit keeps both clif views drawn`, sampled every frame; `a failed arm64 load shows Retry in the arm64 view alone`.
- [ ] **Step 2: Run, and see them fail. Step 3: Implement. Step 4: Run** the new tests and the 15 files. Many select `.view-actions [role="radiogroup"]`, which also matches `⋯`: point them at the box or the named group.
- [ ] **Step 5: Measure the headers** of all five kinds at 1280, 1440 and 1920 px, tiled in two columns and split again, against a build of `main`. None may be taller.
- [ ] **Step 6: Commit:** `Give clif and asm views a flags box`.

### Task 13: Example picks keep flags

**Files:**
- Modify: `web/src/examples.ts` (`pickedProgram`), `web/src/main.ts` (`openExample`)
- Test: `web/tests/node/examples.test.ts`, `web/tests/browser/examples-menu.test.ts`, `web/tests/browser/example-language-views.test.ts`

**Interfaces:**
- Produces: `withoutWidths(flags: Workspace['flags']): Workspace['flags']` in `workspace.ts`, which takes `--field-width` out of every line, parked views included. `openExample`'s undo also restores the `flags` the pick replaced. A flags change after a pick ends the undo, as today's choosers do.

- [ ] **Step 1: Write the failing tests:** `a pick keeps every box but its width` (`--encoding binary --field-width 9 -O1` becomes `--encoding binary -O1`, and `--reg-tapes 3` stays, since a count fits any program); `undo puts the width back`; `changing flags after a pick ends its undo`.
- [ ] **Step 2: Run, and see them fail. Step 3: Implement. Step 4: Run. Step 5: Commit:** `Keep flags across an example pick`.

### Task 14: A flags change never shows an in-between frame

**Files:**
- Modify: `web/src/controls.ts` (`stepTextWidest`, `stepCount`)
- Create: `web/tests/browser/view-flags-swap.test.ts`
- Test: `web/tests/node/controls.test.ts`, `web/tests/browser/tm-status-line.test.ts`

**Interfaces:**
- Produces: `stepCount.widest` and `stepTextWidest` are sized by the run's whole length where `total` is known, and leave out the recording's own ` …`, so what follows the TM count does not move as steps arrive or when the recording ends. This changes call 23 of `docs/superpowers/specs/2026-11-03-hidden-recording-design.md`; say so in the roadmap entry.

- [ ] **Step 1: Write the failing browser test.** Wrap `Worker` before the app mounts so that each reply is delivered 120 ms after the last (12 ms for the TM). Press each shortcut in each kind of view, and on every animation frame record: whether `▷` is disabled, whether "Writing llvm…" shows, the results line's text, the header's height, and the x position of the TM state's name. Each recorded value must equal the one before the press or the one after the last frame. Assert first that the delayed replies did arrive during the sampling, so the test cannot pass by missing them.
- [ ] **Step 2: Run.** Expected: the TM position fails; the rest pass from Task 3. Check that the test can fail: set `SETTLE_MS` to 0, see `▷` fail, and put it back.
- [ ] **Step 3: Implement the `controls.ts` change** and update the node expectations that name the newest step. **Step 4: Run. Step 5: Commit:** `Hold the TM step line still while a run records`.

### Task 15: Docs, Davey's try, close out PR 4

**Files:**
- Modify: `web/help.html` (the encoding, as built/optimized, asm target and width passages), `web/privacy.html` (what the stored program and the layout hold), `docs/architecture.md` (its passage on views), `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`
- Test: `web/tests/node/pages.test.ts`, `web/tests/node/app-header.test.ts`

- [ ] **Step 1:** Write the help passage: what the box takes in each view, Enter and Escape, that pressing a marked choice in `⋯` unsets it, and that a copied rxm or TM line works after `redextape emit --lang rxm` or `--lang tm`, where a TM line with no `--encoding` means binary and not symbolic. Update the tests that pin the old text.
- [ ] **Step 2:** Rebase. Run `scripts/check-scoped.sh origin/main..HEAD`, the node project, and every browser file changed or named in Tasks 7 to 14, then the Firefox project for `flags-box`, `view-flags` and `view-flags-swap`.
- [ ] **Step 3:** Serve the branch beside `main`. **Davey tries it in Firefox before the PR opens**, both themes included.
- [ ] **Step 4:** A fresh reviewer reviews the whole branch, as in Task 6. Fix every finding or give the reason it stays.
- [ ] **Step 5:** Report to the PR queue's coordinator and wait for the go. Suggested title: `Give each view a compile flags box`.
