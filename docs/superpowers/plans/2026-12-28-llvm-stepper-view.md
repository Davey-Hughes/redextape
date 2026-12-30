# llvm view: step its own IR (LLVM stepper PR 2)

**Goal:** the llvm view gets its own run, one LLVM instruction per step, with values, call stack and heap.
**Spec:** `docs/superpowers/specs/2026-12-24-llvm-stepper-design.md`, "Pull request 2". Written against `85a1adce` (#383). Branch `llvm-stepper-view`, queue row 39.
**Approach:** `llvm` becomes a leg beside `clif`, copied from clif's path through the worker and page, and fed by `LlvmSession`, which is already in `pkg-llvm`. One PR, seven tasks.

## Please check these calls

The spec left these open, or the code has changed since. Each is my recommendation.

1. **The mark on the line about to run.** Since #364 the strong mark goes on a row's name, and an instruction line has none. I'd put it on the opcode (`store`, `br`) of that one line, with the pale tint across the line. A setup run as one step gets the tint on every line and the strong mark on `prologue`.
2. **Temporaries are one per line, slots stay in the grid below.** The temporaries' area is always as tall as the program's largest need. That is up to 8 lines when a call passes 8 arguments, so look at it in the trial.
3. **⏭ then "stop here" inside a setup** goes on to the setup's end, so the view never rests inside one.
4. **Changing *step through setup* while ⏵ plays** takes effect at once, for the view that started it.
5. **History memory stays at 160 MiB in total.** With all six kinds of view open, each run keeps about 27 MiB instead of 32.
6. **Old links.** A new link always carries an llvm step, 0 included. So an llvm view with no llvm step means an old link: it opens at the start, and its rxm step still goes to the rxm run it came from.
7. **The results line** no longer takes its rxm flags from an llvm view. With no rxm view open it uses the default ones.

## Rules for every task

- The module's text does not change by a character: no `.ll` snapshot changes.
- No `pkg-llvm/` fetch and no llvm run unless an llvm view is shown or intended.
- llvm and rxm steps never move each other. Links between views stay by rxm instruction.
- Colours from `palettes.ts`, plain labels, nothing touching an edge, nothing unprompted shifting the page.
- Test first, and one commit or more per task. Heavy runs take the shared lock and the 20 GB cap.

## Task 1: negative `Int`s read signed (Rust)

- **Files:** `redextape-native/src/{ll_inst,ll_text,lower}.rs`, `redextape-llvm/src/{stepper,state}.rs`, `redextape-llvm/tests/state.rs`.
- An `Int` literal and a large `Nat` print alike in LLVM, so the writer has to say which it wrote. Add `LlOperand::Int(i64)`, printed as `Const` is. Add `LowerSink::int_constant(&mut self, v: i64)`, which defaults to `constant`; only the text writer overrides it.
- The stepper tags `Int`, `sdiv`, `srem` and the signed overflow pairs `WordTag::Signed`. `Held::Pair` carries the tag, so a pair reads `{ -3, false }`.
- **Tests:** at each rxm instruction's start, every slot reads as the rxm cursor's register does, over the signed and unsigned programs. `-3` keeps its sign through a call, a list and a box; `u64::MAX` as a `Nat` stays unsigned. Then `scripts/check-all.sh --llvm-only`.

## Task 2: step buttons that can skip frames (no visible change)

- **Files:** `web/src/{history,controls,player,transport,sessions,view-legs,streams}.ts`.
- `type Stops<T> = (frame: T) => boolean`, defaulting to every frame. `forward`, `back`, `awaitStep` and the new `hasNext` take one. An owed step stays owed until a stop arrives, by `push` or `replaceNewest`.
- `PaneSlot` holds its view's setting. `LegState.playedBy` is the slot that started ⏵.
- **The worker must not pause inside a setup.** Today it can pause before a very long setup is fully recorded, and ▶ would wait for ever. `RecordLeg.inside?(frame)` holds off both the pause in `#eligible` and the high-mark break in `#chunk`.
- **Tests (node):** `history`, `controls`, `player`, `sessions`, `streams`, `view-legs`. Cases: a debt kept across chunks, a run that ends while one is owed, ◀ at an oldest frame inside a setup, a setup larger than the high mark.

## Task 3: `llvm` becomes a leg

- **Rust:** `llvm_key` in `redextape-core/src/flags.rs` gives `llvm:<optHex>`. Update the key tests there and in `redextape-wasm/src/session.rs`.
- **Worker and messages:** `protocol.ts` (`Leg`, `LLVM_WINDOW`, `llvmFrameBytes`, an `llvm-listing` reply with an epoch), `clif-loader.ts`, `session-worker.ts`. The `llvm:` early return in `onDropLeg` goes, or dropped runs would leak.
- **Page:** `legs`, `flag-keys`, `panes`, `view-flags`, `view-legs`, `sessions`, `replies`, `session-client`, `transport`, `pane-chrome`, `draw`, `linked-legs`, `link-status`, `result-mark`, `results`, `pane-host`, `main`, `types`, `examples`.
- `tsc` will not flag these: `EAGER_LEGS`, `legOfKey`, `rxmKeyOf`, `resetLegs`, `AT_A_FULL_CAP`, `takeHeld`, `recompileHoldLegs`, `isCounted`, `builtWith`, `isPostResult`, and the worker's `failed`, `onEngine` and `onRewind`. Each gets a test.
- The pane draws only the listing and the line about to run for now.
- Delete what nothing uses any more: `llvm-ir.ts`, `LegOf`, `VIEW_LEG`, the held-module code, the worker's `answerLlvm`, and Rust's `llvmIr`.
- **Tests (node):** every file that asserts the old behaviour, plus `llvm-package` and `llvm-exports`, moved to `LlvmSession`. Then `pnpm run typecheck` and `check-all.sh --browser-only`.

## Task 4: the run's life in the browser

- **Files:** the `web/tests/browser/llvm-*.test.ts` files, `multi-flags-worker`, `own-flags*`, `view-flags-swap`, `share-open-full-caps`, `example-language-views`, `frame-cost`. Models: the matching `clif-*` files.
- **Tests:** llvm and rxm step apart. A page with no llvm view fetches and records nothing. During a recompile the old listing and its marks stay until the new frames arrive, then all change together. A declined program, a failed load and a stepper that throws each say why, and the other views go on. The frame charge covers what a frame keeps.

## Task 5: values, call stack and heap

- **Files:** `llvm-view.ts` (`llvmValues`, `llvmStack`, `llvmHeap`), `llvm-pane.ts`, `machine-panels.ts` (`ValuesView` gains a first group with a fixed number of rows), `panes.ts`, `style.css`.
- Temporaries or parameters on top, then slots; `—` before a slot's first store; `·` and *not written yet*; *changed*; the result marked in place, so it moves nothing; `+N more` past 64 slots.
- **Tests:** node `llvm-view`, `machine-room`; browser `llvm-pane`, `panel-boundaries`. The first slot's row keeps its height at every step of a run, the last one too.

## Task 6: the *step through setup* setting

- **Files:** `workspace.ts` (`llvmDisplay`, off by default, no version bump), `pane-host.ts`, `llvm-pane.ts`, `llvm-view.ts`.
- **Tests:** with it off, ▶, ◀ and ⏵ never rest in a setup, at the newest recorded frame too. With it on, every instruction is a stop. Changing it keeps the step number. Two views of one run each step by their own setting. A workspace stored before this change still opens.

## Task 7: links, docs, and the closing checks

- **Links:** `share-positions.ts`, `share-link.ts`, by call 6. Tests: a new link restores the llvm step, inside a setup too; an old one opens at the start, also with rxm and llvm views at different flags.
- **Docs:** `web/help.html`, `docs/architecture.md`, `LLVM_COPY.steps`, the roadmap entry. The PR text gives `pkg-llvm`'s size before and after.
- **Checks:** `scripts/check-scoped.sh origin/main..HEAD`, the touched Vitest files, typecheck, and the LLVM and browser tiers.
- **Then, in order:** a fresh reviewer on the whole branch, every finding fixed, your trial in Firefox, the coordinator's go, the PR.

## Most likely to go wrong

1. ▶ waiting for ever at a very long setup (task 2).
2. Old marks drawn on a new listing after an edit (task 4).
3. Two views of one run with different settings (task 6).
4. A `Nat` past `i64::MAX` shown as negative (task 1).
5. An old link giving the llvm view an rxm step (task 7).

## How it gets built

I recommend a fresh subagent per task with a review after each, because task 3 touches about 25 files and tasks 4 to 7 rest on it. On your yes, this plan is committed as `docs/superpowers/plans/2026-12-28-llvm-stepper-view.md` and task 1 starts.
