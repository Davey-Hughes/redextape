# Hidden recording PR B: the step bar steps, plays and runs, and the worker records ahead on its own — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Recording becomes an implementation detail (spec G1-G6): ⏭ runs to the end and stops on a second press, ⏵
plays past the step cap while a view shows its leg, the step line shows the run's real length, *keep recording* and
"history is full" are gone, and the session worker streams every leg ahead of its play head on its own, with a
memory backstop for λ.

**Architecture:** The page reports each leg's play head once per animation frame (`head-report.ts`, called from
`draw()`), and at once as a run starts, after each frames reply of a run and when a frames reply moves a ring's oldest
step; the worker's new stream engine (`streams.ts`) keeps each leg in one of four modes (`follow`, `play-past-cap`,
`run`, `ended`), pauses a `follow` or `run` leg at a high mark of lookahead and resumes it under a low mark, and serves
legs by a turn rule that keeps a slow λ leg from starving TM and rxm. ⏭ posts `run` and its second press `stop`;
`History` follows the newest frame only during a run. The worker forgets λ checkpoints below the page ring's oldest step
(call 26) and ends a λ leg whose wasm memory passes 512 MiB past its mark (call 27).

**Tech stack:** Rust (`redextape-core`, `redextape-wasm`, wasm-bindgen), TypeScript, Vitest node and browser tiers
(Playwright, Chromium and the opt-in Firefox project), Biome, cargo-nextest.

**Spec:** `docs/superpowers/specs/2026-11-03-hidden-recording-design.md` at `0f77cd2`, approved by the user on 2026-11-04
and, amended, on 2026-11-24; its §9 *PR B* paragraph is this plan's scope. The controller's calls 24 and 26 to 28
(§11) are planned as written: call 24 was in the amended spec the user approved, and calls 26 to 28 were built on his
"1 one pr" (2026-11-25), given after this plan was put to him, with his read of them still to come. Call 26's work is
Tasks 10 and 11 alone. Section and call numbers below are the spec's. PR A (#165) is merged and nothing of it is
planned here. The spec's §13 entry of 2026-11-27 brings it into line with what was built.

**As built.** The steps below are the plan as written. Each task's pre-flight corrections and the rulings made while
building it went to its implementer in the dispatch and are kept in the lane's ledger, `$R/sdd-pr-b/progress.md`,
with `preflight-task-<N>.md` beside it, the record's copy of the worktree's git-ignored
`.superpowers/sdd/2026-11-25-hidden-recording-pr-b/`, not written into the steps: a plan fix per task would have put a
second committing agent in the checkout. The plan calls, the user-facing strings and the task table are corrected in
place, and each task opens with an *As built* note naming its dispatches, the corrections and rulings that changed its
steps, and its commits. The SHAs are the branch's before its first rebase onto `main`: `rebase-map-pr-b.txt` in `$R`
maps them to the branch on `093f149`, and `rebase-map-pr-b-final.txt` maps those to the branch on `2a7408f`.

## Global constraints

The lane's rules are `$R/global-constraints-pr-b.md`, and every task's requirements include them. In short: work only
in `$W` with `CARGO_TARGET_DIR=$HOME/.cache/redextape-hidden-recording-b-target`; heavy runs under `flock
~/temp/redextape-heavy.lock`, browser runs under `flock ~/temp/redextape-browser.lock` (heavy outside); λ on a long
run under `systemd-run --user --scope -q -p MemoryMax=3G -p MemorySwapMax=0 --` and never through `reduce_trace`;
`VITEST_MAX_WORKERS=N`, files named; real gestures (`userEvent`), no numeric `until` timeouts; sabotages only in `$S`
with copied (never symlinked) `node_modules`, `pkg`, `pkg-clif`, `pkg-lsp`, `web/bindings`, restored from a saved copy
and checked with `cmp`; the hook on every commit, no `--no-verify`, no amend, no push; comments say why, with no
history, measurements, `file:line` or attribution; no AI or tool attribution anywhere; zsh (`>|`, no word splitting,
`path` is `PATH`, `"${VAR:?}"`).

## Names used below

- `W=~/temp/redextape-hidden-recording-b`, the worktree (branch `hidden-recording-b`), at `0f77cd2` when this plan
  was written: `origin/main` `db06f2d` (#201) plus the spec's two commits. `R=~/temp/redextape-history-restart-record`.
  `L=$R/logs/pr-b`: every run writes `>| $L/t<N>-<name>.log 2>&1; echo EXIT=$?`, and summaries are read from the log
  with `grep`.
- `S=~/temp/redextape-hidden-recording-b-sab`, the sabotage worktree Task 1 makes, with
  `CARGO_TARGET_DIR=$HOME/.cache/redextape-hidden-recording-b-sab-target`. A later task moves it with `git -C $S
  checkout -q --detach <the task's commit>` once `git -C $S status --porcelain` prints nothing, and copies `pkg` (or
  `pkg-clif`, `web/bindings`) from `$W` again only when `crates/` changed.
- **Browser run:** from `web/`, `VITEST_MAX_WORKERS=<n> flock ~/temp/redextape-browser.lock pnpm exec vitest run
  --project browser <files>`; in Firefox `REDEXTAPE_FIREFOX=1` and `--project firefox`. **Node run:** `pnpm exec
  vitest run --project node <files>`. `<files>` are paths (`tests/browser/app.test.ts`): a bare name is a substring.
- **Whole browser tier:** `VITEST_MAX_WORKERS=6 flock ~/temp/redextape-browser.lock pnpm exec vitest run --project
  browser >| $L/<log> 2>&1`, then `grep -E "Test Files|Tests |FAIL" $L/<log>`. A task that changes what the page shows
  runs it once before its commit; a file that fails there and passes alone in one tab is run again alone, and only a
  failure alone counts.
- `EXAMPLE` is the spec's example, `let mut n = 100000; while n > 0 { n = n - 1; } n` under `binary` (TM capped at
  5,000,000 at compile; rxm 1,000,008 steps to a halt; λ refused for depth, and since #212 declined at compile, its
  literal above 2,998). `LONG_SRC` is `step-focus-recording.test.ts`'s program of that name (λ 2,316 steps, a first fill
  of about 1,334). `FACT12` is `web/src/examples/fact-12.rxt`.
- **Re-check** (each task's Step 0): this PR merges last of six open PRs, and another lane may change `transport.ts`,
  `session-worker.ts` and `harness.ts` and drop "· program" from view titles first. Before anything else, `git -C $W
  fetch -q origin && git -C $W log --oneline HEAD..origin/main`; if main moved, report it and stop for the controller.
  *As built:* main was merged in twice (`962d87f`, `36ec468`); the user's ruling "REBASE onto main, never merge main
  into a PR branch" (2026-11-25, #205) overrides that, so the branch is rebased onto `origin/main` with both merges
  dropped, never merged again. Then find each symbol the task names with `grep -n` in the then-current tree; the line
  numbers below are `0f77cd2`'s and are a guide only. A symbol that is gone or changed meaning is reported, not guessed
  at.

## What the plan rests on

Read at `0f77cd2` (code at `db06f2d`) on 2026-11-25. `git diff --stat 002403b HEAD -- web/src web/tests crates
web/help.html` names 50 files, all #201's. Of those PR B touches `draw.ts` (#201 added the result mark's
`resultMarked` calls inside the per-pane loop, :192-200 and :275-278), `session-client.ts` (`request` now keeps each
generation's encoding, :99-116, and posts the compile request at :104), `tm-pane.ts` (the status line gained a
`little-endian` part after `width`, :497-519, which the step part's reserve sits beside), `help.html` (the step
controls' item, :30-40, gained the result paragraph, which stays), `harness.ts` (`outside`, a λ `result` mark) and,
in tests, `result-stopped.test.ts` (new: 7 lines of the old wording, and `atNewest`/`recorded` read `of N` as the
newest recorded step, :107-109). None of it changes PR B's design: the result mark reads `done === 'ended'` at the
newest frame (`result-mark.ts` `resultMarked`), which a stream that ends still sets, and its doc's "a budget or a
full history" goes with `budget` in Task 9. The facts the tasks lean on, at `0f77cd2`:

- **Worker.** `session-worker.ts`: `RECORDINGS` :342-391; `postResult` :453-464 (`keepDecided`, `keepInFlight` over
  `recording`); `onRun` :466-545 (compile, then `recordBuild` :501, `postResult` :541, `recordClif` :544); `recordClif`
  :563-589; `onClif` :658-669; `onExtend` :671-708 (the allowance grant :689, the `result` :707); `onRewind` :722-725;
  `onLambdaTree` :741-746; the switch :753-790. `record-loop.ts` (280 lines): `RecordLeg` :27-56, `RecordWorker` :65-88,
  `recordLeg` :126-179 (the `budget` stop :158-160), `recordBuild` :191-204 (legs one after another in `COPY_LEGS`'
  order), `extendLeg`, `rewindAndRecord`, `recordFresh`.
- **Protocol.** `protocol.ts`: `HISTORY_BYTES` :111, `RECORD_CHUNK` :163, `EXTEND_STEPS`/`EXTEND_CELLS` :235-236,
  `RecordEnd` :291, `LEG_FRAME_BYTES` :435, `RunRequest` :471-513 (the compile request :481), `keepDecided` :569,
  `keepInFlight` :591, `FramesReply` :602-604, `RunReply` :656-741.
- **Page.** `controls.ts` (190 lines): `LegView` :5-31, `ControlState` :33-69, `doneText` :81-98, `canRecordFurther`
  :122-124, `controlState` :126-190. `step-controls.ts`: the names :61-66, the `buttons` table :115-130, `update`
  :161-217 (`waits` :188). `transport.ts`: `forward` :125-135, `toNewest` :137-141, `play` :151, `restart` :158-169,
  `extend` :170-174. `player.ts` `tick` :69-96. `history.ts`: `#following` :38, `push` :81-87, `seek` :119-123,
  `toStart` :129-132, `back` :134-143, `forward` :145-156. `sessions.ts`: `LegState` :22-60, `resetLegs` :207-224,
  `rewindLeg` :231-236, `holdClifLeg` :245-250, `legControlState` :496-516. `replies.ts`: `pushFrames` :218-228,
  `takeHeld` :255-264. `share-positions.ts`: `MAX_LINK_CONTINUES` :25, `ShortOf` :28, `WHY` :33-36, `#frames` :211-223,
  `#result` :237-254. `readout.ts`: `HISTORY_FULL_ROW` :60-69, `programResultRows` :107-122, `HISTORY_FULL_WORDS`
  :155. `results.ts`: `runNote` :21-31, `machineRows` :108-127. `tm-pane.ts` `#stepAtNewest` :65, :412, :495.
  `main.ts` `clifSync` :864-884.
- **Rust.** `trace.rs` `LambdaCheckpoints` :198-256 (`at` :233, `rewind` :251), tests :558. `session.rs`:
  `LAMBDA_CHECKPOINT_EVERY` :446, `LambdaLeg` :457-512 (`tree` clamps to the live cursor and reports the step it
  answers, :497-511), `RxmLeg` :303 (`end` :313), `run_end` :178, `compile_with_caps` :629 (private: "the boundary
  exposes no way to choose" caps), `rewind_lambda` :827. `lib.rs` `lambdaTree` :467, `rewindLambda` :491.
- **The caps.** `tm::sim::DEFAULT_CAPS` and `tm::rxm::DEFAULT_CAPS` are 5,000,000 steps; no browser test reaches a
  step cap today (`git grep -l "raise the step cap" -- web/tests/browser` is empty), so the cap tests need a lowered
  cap (Task 13).
- **No probe was run.** The wasm methods the plan calls were read with the signatures above, and the message order it
  relies on is one port's, in order. One thing was not read and is checked where it is used: that a test's `Worker`
  proxy can swap `session-worker.ts` for another module Vite serves (Task 13, Step 0).

## Plan calls

Choices the spec leaves to the plan, each with what it rules out. P1 corrects the spec; the rest settle it.

- **P1. Frames carry no `running`; the page holds `LegState.running` (corrects §5.2).** A frames reply posted before
  the worker took a `run` or a `stop` says what was true then, so a page that read `running` off replies would clear
  a run it has just asked for, or set one it has just stopped. Every end of a run the page does not cause reaches it
  anyway: an end, a refusal or the cap as the leg's `done`, and a link's `to` as its frames reaching `to`. So the page
  sets `running` when it posts `run` and clears it when it posts `stop`, at a rewind, a reset or a hold, when the leg's
  `done` is set, and at a `clif-listing` with no listing, which ends a run whose clif stepper threw with no `done` to
  say so; §5.6's "when its frames say `running: false`" reads "when its run has stopped" (Task 8). *As built:* one
  function, `startRun` (`sessions.ts`), starts every run, for ⏭'s press, a ⏭ that waited on a clif hold and a link's
  position: it sets `running` and following and posts the `run`, and does nothing on a held clif ring, while a compile
  is awaited, or for a generation the client has moved past. The link's `#frames` clears `running` when the frames
  reach its step, and its seek ends the following. The alternative, a run id on `run` and on frames, carries a counter
  the page can do without.
- **P2. Turns, in three groups** (§5.3, and the spec-measure report's note for the plan writer). *As built, §5.3
  governs* (Task 7's ruling U2; the plan had put first fills first): first a leg refilling (`follow` or
  `play-past-cap`, not paused) whose head is behind its frontier, round-robin by chunk. Then a leg in its first fill,
  in `LEGS`' order (λ, rxm, TM, clif): during a build no leg refills until its own first fill has ended, so the
  build's first fills keep today's order and time (call 3), and a later first fill, a `clif` request's or a rewind's,
  waits behind the refilling legs rather than holding up a TM that ⏵ plays. Then a leg in `run` and a refilling leg
  whose head waits at its frontier (its lookahead at most its newest reply's charge), round-robin. A leg that cannot
  keep up with ⏵, λ on `fact-12` or clif at 25 % CPU, is in the third group, so a refilling TM is not cut to one chunk
  per λ chunk.
- **P3. "Reaches its end" is a frames reply whose `done` is not `null`** (§5.2, call 25): any `RecordEnd`, the cap
  included, posts a `result`. In `play-past-cap` a cap hit raises the cap and posts no `done`, so no `result`. *As
  built:* so does a cap hit in `follow`, a first fill included, while the leg's latest head plays and is shown, so ⏵
  never holds at a cap with nothing to raise it; `run` never raises the cap. A first fill in which a stepper throws
  posts no `result`, a build's included: it would promise a part for the leg that threw, which has none, and after a
  clif fill it would hand a link on to a stepper that threw.
- **P4. The first fill is a fourth state of `follow`**: a leg in it records until its charge since its start reaches
  `HISTORY_BYTES` (or it ends), whatever its head reports; then it is `follow`, paused while its lookahead is at or
  over the high mark. `keepInFlight`'s third argument is "this leg is in its first fill" (`Streams.filling`), which is
  what PR A's `recording` flag meant there.
- **P5. A tree before the forgotten floor is clamped up to the floor** (call 26's bounded answer). `LambdaLeg::tree`
  already clamps a step past the live cursor down to it and answers the step it built (`TreeAt::step`); a step after
  0 and before the floor is clamped up to the floor's checkpoint the same way, replaying at most
  `LAMBDA_CHECKPOINT_EVERY - 1` steps, and the page, which asks only for steps its ring holds, never meets it. Not
  chosen: a new `TreeAnswer` variant and wire field for a reply the page cannot provoke.
- **P6. `head` carries `oldest`**, the step of the oldest frame the leg's ring keeps (call 26's preferred source), added
  with the forgetting in Task 11 so that Tasks 10 and 11 come out whole.
- **P7. Compile's capped runs reach the page as `compiled.capped`** `{ tm: boolean; rxm: boolean }`, from two new
  `Session` methods (Task 1), for the step line's `of T+` (§4.2). Not chosen: reading it off the first `result`'s
  `Unfinished` value, which comes after the first fills, so the line would change form (and the TM status line its
  width) under a view already showing step 0.
- **P8. ⏭ comes before the stream engine, on today's worker** (Task 4): `run` lifts the leg's allowance and records it
  to its end or cap, and `stop` sets the allowance to what is recorded. Task 8 replaces both arms with the engine's.
  So the tests that press *keep recording* to record further or to drop step 0 move to ⏭ (Task 5) while both workers
  answer it, and the switch (Task 8) deletes only the tests of the removed feature itself.
- **P9. `History` follows only when told** (§5.7, call 22): `follow(on)` is the one setter; `forward()` at the frontier
  and `seek` onto the newest frame set nothing. A ▶ at the frontier owes the leg one step (`awaitStep()`), which the
  next `push` pays by moving the head exactly one frame.
- **P10. `LegState.shown` is written by `draw()`**, for each leg of the live session, before it reports heads: true
  when a view on the page binds the leg. The player (Task 9) and the head reporter read it.
- **P11. The TM status line reserves `ControlState.stepTextWidest`** (call 23), which replaces `stepTextAtNewest`: of
  the step line at the oldest kept step and at the newest, both with the newest step's count, the one with more
  characters.
- **P12. The lowered cap for the browser tier is a test worker over a wasm `compileWithCaps`** (§7, Task 13): one export
  that takes the TM and rxm step caps, a module `web/src/session-compile.ts` through which `session-worker.ts` takes its
  compile function, and `web/tests/browser/capped-session-worker.ts`, which sets it before importing the worker. *As
  built:* the capped worker imports the worker statically and sets the compile after it, since a top-level `await
  import` let the page's first message reach a scope with no listener yet, and the worker reads its compile at each
  compile; `clif-fixture.ts`'s `Worker` proxy takes its URL from a `?worker&url` import. No product module calls
  `compileWithCaps` or the setter. Not chosen: a cap field on the compile request, which would put a test's knob in the
  product's protocol.

## The user-facing strings, in one place

Every string PR B adds or changes. None mentions recording or history (G2). `N`, `C` and `T` are numbers printed by
`format.ts`'s `n` (`5,000,000`).

**The step line** (`controls.ts` `controlState`; Task 6, and Task 7 for the memory limit's, with its `RecordEnd`
member):

| case | text |
| --- | --- |
| TM and rxm | `step C of T`, `T` compile's `total_steps` |
| TM and rxm, compile's run capped, the recording not ended past it | `step C of T+`, as `step 5,100,000 of 5,000,000+` |
| TM and rxm, the recording ended (any end but the cap) | `step C of N`, `N` the newest kept step |
| λ and clif, the recording not ended | `step C` |
| λ and clif, the recording ended (any end but the cap) | `step C of N` |
| a rewind's first frames on their way (call 24) | `step 0 of T …` (TM, rxm, with `+` as above), `step 0 …` (λ, clif) |
| no frames | `not run` (unchanged) |

Tails, at most one, the first that applies: ` — recompiling`; ` — going to step N from the link` (both unchanged);
at the newest kept step, the stop reason, or ` …` while a next step is still to come; at the oldest kept step of a
ring that dropped steps, ` — earlier steps dropped` (call 23). Stop reasons: ` — stopped at the step cap` (replaces
` — spent its step budget`); ` — the term has grown past the memory limit` (new, `memory-limit`); ` — the term is
deeper than the reducer allows`, ` — the call stack is full`, ` — the heap is full`, ` — its saved call frames are
full` (unchanged); an end has none. Removed: ` — history is full`, ` (oldest kept: step N)`. *As built* (Task 6's
ruling U1): ` …` and the link's tail show only once the leg has started, its ring holding more than one step or its end
known, so a leg holding only the step 0 its build's reply carried reads `step 0` or `step 0 of T`, and the line does
not shorten when the first chunk lands.

**The step bar** (`step-controls.ts`): ⏭'s name and tooltip `to the end`, and `stop here` while its run goes on
(Q-b), replacing `to the newest recorded step` (Task 4). The continue button's label `continue`, replacing `continue
— raise the step cap` (§4.1; Task 6). Removed: `keep recording` (Task 9).

**The readout** (`results.ts`, `readout.ts`; Task 9): the λ `run` row of a run not finished reads `still reducing`
(replaces `recording stopped before the run did — the term is not finished reducing`); of a capped run, `stopped at
the step cap` (replaces `spent its step budget`). An rxm or clif `steps` row of a run still going (its `run` is
`Running`) reads `N instructions so far` (where it read `stopped after N instructions at a cap`). *As built* (the
whole-branch review's fix wave): an rxm row says `so far` only for a count past the total compile's own run stopped at
(`LegState.total`), and up to it reads `stopped after N instructions at a cap`, as the TM row does, since compile's run
stopped there at a cap the recording has not yet reached. Removed: the `recording` row `history is full at N` of rxm, TM
and clif.

**A link's notice** (`share-positions.ts` `WHY`; Task 8): `capped: 'past the step cap'` replaces `continues: 'further on
than 10 continues went'`, so one leg reads `the link's TM step 6,000,000 is past the step cap — showing step 5,000,000`.
*As built* (the whole-branch review's fix wave): `'memory-limit': 'past the memory limit'` joins them, so a λ run the
memory limit stopped short of the link's step reads `the link's λ step N is past the memory limit — showing step M`, as
the step line names that stop; a depth refusal and an rxm or clif full cap keep `past the end of this run`, as on
`main`.

**The examples ▾ descriptions** (`examples.ts`; Task 9, *as built*), which spoke of history filling (G2), say what each
leg does, provisional until the user gives his own words: `fact` reads `recursion; every leg ends at 24`, `map-fold`
`functions passed as values over a list; every leg ends at 9`, and `fact-12` `a value too wide for unary: rxm and
the TM end, λ keeps reducing`. `Outcome` gains `'unfinished'` and loses `'history-full'`.

**The help page** (`web/help.html`, the step controls' item; Task 9). Its first two sentences become, as HTML:

> Step it with the step controls: <strong>▶</strong> one step forward, <strong>◀</strong> one step back,
> <strong>↺</strong> back to step 0, <strong>⏭</strong> to the end, and play and pause at the chosen speed. Each view
> keeps its most recent steps and drops earlier ones as a run goes on: <strong>◀</strong> stops at the oldest step
> kept, where the step line says earlier steps dropped, and <strong>↺</strong> runs the view again from step 0.
> Play goes on past the step cap while a view shows the run; <strong>▶</strong> and <strong>⏭</strong> stop at it,
> <strong>continue</strong> takes the run further, and <strong>⏭</strong> pressed again stops where the run has got
> to.

The result paragraph #201 added after them (`At the last step of a run that ends with a number …`) and the clif
item's `Its step cap counts loop iterations, as the compiled program's does, not instructions` stay as they are.

## Review Focus

The five conditions no spec line tests that are likeliest to bite a user, each pinned by a test in the task named:

1. A recompile while ⏭ runs: the new program opens on step 0, not running, and ⏭ reads `to the end` (Task 4, the
   `sessions.test.ts` case "a reset ends a run").
2. ⏭ pressed twice quickly: the run stops where it got to and does not start again from a reply in flight (P1;
   Task 4, "a frames reply posted before the stop does not restart the run").
3. A background tab: no animation frames, so ⏵ moves no head and `draw()` reports none, and the worker stays paused at
   the high mark rather than recording on (Task 7, "no head, no refill"). *As built:* a ⏭ run there still posts heads
   from `replies.ts` as its chunks move the ring's oldest step (Task 11), and, since the whole-branch review's fix wave
   paces a run to the head the page last reported, from `startRun` as it starts and from `replies.ts` after each of its
   frames replies, so it runs on with no frame painted.
4. ↺ during a ⏭ run: the rewind ends the run on both sides, and the view plays from step 0 if it was playing
   (Task 12, case 4).
5. A link to a step past the cap: the leg runs to the cap, stops, and the notice says `past the step cap` (Task 8,
   `share-positions.test.ts` "a position past the cap").

## Tasks and the cut

| # | task | the user sees after it |
| --- | --- | --- |
| 1 | Rust: compile's capped runs, as two `Session` methods | nothing |
| 2 | The compile request becomes `compile`; the page reports each leg's head; the worker keeps it | nothing |
| 3 | `History` follows only when told; ▶ owes one step; ⏵ holds at a frontier still recording; `waiting` | ▶ at the frontier takes one step when it comes |
| 4 | ⏭ runs to the end and stops on a second press, on today's worker | ⏭ `to the end` / `stop here` |
| 5 | The tests that record further or drop step 0 by *keep recording* do it by ⏭ | nothing |
| 6 | The step line's forms, its tails, and the TM line's reserve | `step C of T`, ` — earlier steps dropped` |
| 7 | The stream engine, `streams.ts`, node-tested and not yet wired | nothing |
| 8 | The switch: the worker streams; links run to their step | *keep recording* and "history is full" never show |
| 9 | The page's half: ⏵ past the cap, the clif hide, the readout, the help page, `budget` gone | §4's step bar whole |
| 10 | Call 26, Rust: `forget_before`, the floor's clamp, `forgetLambdaBefore` | nothing |
| 11 | Call 26, the worker forgets below the ring's oldest step | nothing (λ memory stays flat) |
| 12 | Browser: ↺, ⏭, ▶ and ⏵ on the app, in Chromium and Firefox | nothing |
| 13 | Browser: the cap, unseen legs, the clif hide and hold, on a capped test worker | nothing |
| 14 | The whole-branch gate | nothing |
| 15 | The roadmap entry | nothing |

*As built,* the tasks went out as these dispatches, each with its own review: 1, 2, 3; 4a (the worker side) and 4b (the
page side and the sweep of every ⏭ press); 5; 6a (plumbing) and 6b (forms, tails, sweep); 7; 8.0 (test helpers moved to
signals both workers give), 8a1 (the worker on `Streams`), a merge of `origin/main` (`962d87f`), 8a2 (clif-worker,
examples, the record-cost probe), 8b (links) and 8c (the app sweep); 9; 10; a second merge (`36ec468`) and 11; 12a and
12b; 13a, 13b and 13c. After 13c the order is: an end-of-plan fix task in five batches ((a), (b), (c1), (c2a), (c2b)),
this docs task, the rebase onto `origin/main` with both merges dropped, fix (d) (the ring never evicts the frame under
its head, and a forward move evicts behind it past one race's slack, which since the fix wave paces a ⏭ run to the
page's head also covers a run stopped or sought back), 14a (Steps 0-5) and 14b (Steps 6-7), 15, the
whole-branch review and its fix wave, and then Task 14's Step 8, so that the gate and the entry's figures describe the
last code commit.

**Removing call 26** (*built*: a "no" at the user's read now means reverting these, and Task 8a's memory-limit wiring
with them; ledger, Ruling (T10 U1)): drop Tasks 10 and 11, the Task 14 probe line that names them, and P5 and P6, and
their sabotages (R3-R5, F1-F2) from Task 15's list. Nothing else names `forget_before`, `forgetLambdaBefore`,
`head.oldest` or the floor.

**The cut, if one PR is too many tasks** (*moot*: the user ruled one PR, "1 one pr", and accepted P12, "2 yes", both
2026-11-25). Fifteen tasks is more than one reviewable PR. Tasks 1-6 stand alone as a
first PR: main then works on today's worker with ⏭ `to the end` / `stop here`, the new step line (`step C of T`,
`step C` for λ and clif, ` — earlier steps dropped` at the oldest kept step, the stop reason only at the newest), ▶
taking one step at the frontier, and *keep recording* and "history is full" still there, shown only at the newest
kept step. That reads as today's recording UI with a better step line and a ⏭ that runs. Tasks 7-13 are the second
PR. Each PR gets Task 14's gate and Task 15's entry. The controller and the user decide whether to cut.

## File map

| File | Task | What changes |
| --- | --- | --- |
| `crates/redextape-wasm/src/session.rs` | 1, 10, 13 | 1: `tm_compile_capped`, `rxm_compile_capped`. 10: `forget_lambda_before`; `LambdaLeg::tree`'s floor clamp. 13: `compile_with_caps` reached from `lib.rs` |
| `crates/redextape-wasm/src/lib.rs`, `tests/browser.rs` | 1, 10, 13 | the bindings `tmCompileCapped`, `rxmCompileCapped`, `forgetLambdaBefore`, `compileWithCaps`; boundary tests |
| `crates/redextape-core/src/trace.rs` | 10 | `LambdaCheckpoints::forget_before`, `floor`; `rewind` resets the floor |
| `web/src/protocol.ts` | 2, 4, 6, 7, 8, 9, 11 | 2: `compile`, `head`. 4: `run`, `stop`. 6: `compiled.capped`. 7: `LOOKAHEAD_HIGH`, `LOOKAHEAD_LOW`, `LAMBDA_MEMORY_LIMIT`. 8: `'memory-limit'` in `RecordEnd`. 9: `'budget'` out. 11: `head.oldest` |
| `web/src/head-report.ts` | 2, 11 | New: `createHeadReporter` |
| `web/src/session-client.ts` | 2, 4 | `request` posts `compile`; `head`, `run`, `stop` |
| `web/src/session-worker.ts` | 2, 4, 6, 8, 11, 13 | 2: `onCompile`, the `head` arm. 4: `run`/`stop` arms on the old loop. 6: `compiled.capped`. 8: on `Streams`. 11: λ's `forget`. 13: compile through `session-compile.ts` |
| `web/src/streams.ts` | 7, 8, 11 | New: the engine; 8 moves `RecordLeg` here; 11 the forget hook |
| `web/src/record-loop.ts`, `web/tests/node/record-loop.test.ts` | 8 | Deleted, superseded by `streams.ts` and its test |
| `web/src/history.ts` | 3 | `follow`, `awaitStep`; `forward` and `seek` set no following |
| `web/src/player.ts` | 3, 9 | 3: holds at a frontier whose `done` is `null`. 9: and at a `capped` one on a shown leg |
| `web/src/controls.ts` | 3, 4, 6, 9 | 3: `waiting`, `rewinding`. 4: `running`, ⏭'s `can`. 6: the step line, `stepTextWidest`, `continue`. 9: `budget` out, `memory-limit` in |
| `web/src/step-controls.ts` | 3, 4 | 3: who waits on what. 4: ⏭'s names, its press while it waits |
| `web/src/transport.ts` | 3, 4, 8 | 3: ▶ at the frontier. 4: ⏭ `run`/`stop`; ◀ ▶ ⏵ stop a run. 8: ▶ at a cap continues |
| `web/src/sessions.ts` | 2, 4, 6 | `LegState.shown`, `running`, `runAfterHold`, `total`, `totalCapped`; their resets; `legControlState` |
| `web/src/replies.ts` | 4, 6 | 4: a `done` ends a run; a hold's end posts a waiting ⏭'s run. 6: `total` from `compiled` |
| `web/src/draw.ts` | 2 | sets `shown`, calls the head reporter |
| `web/src/main.ts` | 2, 8, 9 | 2: the reporter's `post`. 8: the link positions' `run`. 9: the clif hide clears `playing` |
| `web/src/share-positions.ts` | 8 | `run` with `to`; `MAX_LINK_CONTINUES` and `'continues'` out; `'capped'` in |
| `web/src/tm-pane.ts`, `web/src/step-bar.ts` | 6 | `stepTextWidest` |
| `web/src/readout.ts`, `web/src/results.ts`, `web/src/result-mark.ts` | 9 | the `history is full` row out; the notes; the mark's doc |
| `web/help.html` | 9 | the passage |
| `web/src/session-compile.ts`, `web/tests/browser/capped-session-worker.ts` | 13 | New: the compile seam and the capped worker |
| `web/tests/node/*` | 2-11 | head-report (new), history, player, controls, sessions, replies, share-positions, streams (new), readout, results, protocol, session-client |
| `web/tests/browser/*` | 4-6, 8, 9, 12, 13 | the sweeps (Tasks 4, 5, 6, 8, 9), `step-to-end.test.ts` (4), `hidden-recording.test.ts` (12), `step-cap.test.ts` (13) |
| `scripts/comment-budget.json` | any | only if the comment guard reports `web/tests` over its share |
| `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` | 15 | the entry, last in the file |

---

### Task 1: Compile's capped runs, as two `Session` methods

**As built.** One dispatch, `0d341f5..d90498d`. Corrections (pre-flight M1, M2, L2-L6): Step 3's filter missed the
absent-leg asserts and one assert sat on the wrong program, and its boundary command as worded failed here; the three
hard caps are looped; an absent leg's compile-capped call is checked to throw; each binding has its `# Errors`.
Ruling L1: `RxmEnd::Capped` carries its cap (it was a unit variant), and only `Capped(RxmCap::Steps)` answers true;
TM's `NoHalt` covers the cells cap too. The commit's subject says "stopped at a cap" where rxm answers for its step
cap alone; the PR title words it exactly. The fix task shared the hard-cap cases (`hard_cap_cases()`) and renamed the
absent-leg test (`5678694`).

**Files:**
- Modify: `crates/redextape-wasm/src/session.rs` (`Session`'s TM and rxm method groups, beside `tm_status` and
  `rxm_status`; `mod tests`)
- Modify: `crates/redextape-wasm/src/lib.rs` (the `Session` impl, beside `tmStatus` :526 and `rxmStatus` :636)
- Modify: `crates/redextape-wasm/tests/browser.rs`

**Interfaces:**
- Produces, Rust: `Session::tm_compile_capped(&self) -> Result<bool, SessionError>`, true when compile's TM run
  reached no final configuration (`run_end` is `RunEnd::NoHalt`), `TmAbsent` for an absent leg;
  `Session::rxm_compile_capped(&self) -> Result<bool, SessionError>`, true when compile's rxm run stopped at its step
  cap (the `RxmLeg`'s `end` is the step cap's, not a stack, heap or memory cap, a halt or a fault), `RxmAbsent` for an
  absent leg.
- Produces, JS: `tmCompileCapped(): boolean`, `rxmCompileCapped(): boolean` on `Session`, throwing for an absent leg as
  `stepTm` does. Task 6 calls them.

- [ ] **Step 0: Re-check** (Names). Then the builds `$W`'s packages predate #201 by: under the heavy lock, from `$W/web`,
  `pnpm install --offline --frozen-lockfile`, `pnpm run build:wasm`, `build:clif-wasm`, `build:lsp-wasm`,
  `build:bindings` (`$L/t1-builds.log`), each exit 0.
- [ ] **Step 1: The failing tests,** in `session.rs`'s `mod tests` beside the rewind tests:
  `a_capped_tm_compile_says_so` (`[1, 2, 3]`'s program under `compile_with_caps` with `TmCaps { steps: 10, ..
  }`: `Ok(true)`; under `compile`: `Ok(false)`); `a_step_capped_rxm_compile_says_so_and_no_other_cap_does` (`rxm::Caps {
  steps: 3, .. }`: `Ok(true)`; `DEFAULT_CAPS`: `Ok(false)`; the module's stack-cap fixture, which ends at
  `stack-full`: `Ok(false)`); and in `a_rewind_on_an_absent_leg_is_an_error`'s two programs (renamed
  `a_rewind_or_compile_capped_on_an_absent_leg_is_an_error` by the fix task), `tm_compile_capped` is
  `Err(TmAbsent)` and `rxm_compile_capped` on a program with no rxm leg, if the module has one, `Err(RxmAbsent)`
  (otherwise held by its type, as PR A's `rewind_rxm` was). `F='test(compile_says)'`; `cargo nextest run -p
  redextape-wasm -E "$F"` (`$L/t1-red.log`): they do not compile.
- [ ] **Step 2: The methods and their bindings.** Docs say what "capped" means for each leg and why the step line needs
  it (a capped run's `total_steps` is the cap, not a length). In `tests/browser.rs`, one boundary case beside the
  rewind bindings': both methods answer `false` on a small halting program, run as that file's other cases are run
  (the command `scripts/check-all.sh` uses for it).
- [ ] **Step 3: Green.** `cargo nextest run -p redextape-wasm -E "$F"` (`$L/t1-green.log`): 2 or 3 tests, all pass;
  `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check` exit 0; the boundary case
  passes (`$L/t1-boundary.log`); `pnpm run build:wasm` and `build:bindings` again (`$L/t1-rebuild.log`).
- [ ] **Step 4: Commit:** `A wasm Session says whether compile's TM run and rxm run stopped at their step cap, which the
  step line's "of T+" needs`. Then make `$S`: `git -C $W worktree add --detach $S HEAD`, and copy (`cp -a`, never `ln`)
  `web/node_modules`, `pkg`, `pkg-clif`, `pkg-lsp` and `web/bindings` from `$W`.
- [ ] **Step 5: Sabotages in `$S`**, each with `--no-fail-fast` (`$L/t1-sab.log`): **R1** `rxm_compile_capped` true
  for any cap → the stack-cap assertion fails; **R2** `tm_compile_capped` always `false` → `a_capped_tm_compile_says_so`
  fails. Restore and `cmp` each.

---

### Task 2: The compile request becomes `compile`; the page reports each leg's head

**As built.** One dispatch, `d90498d..ed810df`. Corrections (pre-flight M1-M3): `shown: false` joins
`view-title.test.ts`, `leg-fixture.ts` and node `share-positions.test.ts`, and Step 3 runs the whole node tier; the
browser files are ten, `record-cost.test.ts` being a probe; the rename covers comments too, so `git grep -n -w onRun --
web` prints nothing.

**Files:**
- Modify: `web/src/protocol.ts` (`RunRequest`: the compile request; `head`)
- Modify: `web/src/session-client.ts` (`request` posts `compile`; `head`)
- Modify: `web/src/session-worker.ts` (`onRun` → `onCompile`; the switch's `compile` and `head` arms)
- Create: `web/src/head-report.ts`; Test: `web/tests/node/head-report.test.ts`
- Modify: `web/src/sessions.ts` (`LegState.shown`, `freshLeg`), `web/src/draw.ts` (`createDraw`'s returned draw: set
  `shown`, then report), `web/src/main.ts` (build the reporter beside `SOURCE_SESSION`'s client)
- Test: the 14 test files Step 0's count names (the compile request's kind)

**Interfaces:**
- Produces, protocol (the plan is their first home):
  `{ kind: 'compile'; gen: number; src: string; encoding: string; width?: number; clif: Listing | null }` (was
  `'run'`; call 1) and `{ kind: 'head'; gen: number; leg: Leg; epoch: number; step: number; playing: boolean; shown:
  boolean }`.
- Produces, `head-report.ts`:
  `export type HeadOf = { readonly leg: Leg; readonly epoch: number; readonly step: number; readonly playing: boolean;
  readonly shown: boolean; readonly held: boolean }` and `export function createHeadReporter(deps: { post(head:
  Omit<HeadOf, 'held'>): void; frame?: (cb: () => void) => void }): { report(read: () => readonly HeadOf[]): void }`.
  `report` asks for at most one animation frame however often it is called; at that frame it calls `read` and posts
  each leg whose `epoch`, `step`, `playing` or `shown` differs from the last it posted for that leg (every leg, the first
  time). A `held` leg posts nothing and keeps its last post (call 21).
- Produces: `SessionClient.head(h: Omit<HeadOf, 'held'>): void`, posting under the client's generation and nothing
  while it awaits a run; `LegState.shown: boolean` (false in `freshLeg`), which `draw()` writes for every leg of the
  live session before it reports (P10).
- The worker's `head` arm returns at once: today's recording follows no head; Task 8 gives it to the engine.

- [ ] **Step 0: Re-check.** Every place that names the compile request as `'run'`: `git -C $W grep -c -E "kind: 'run'|kind === 'run'|case 'run'|requestsOf\(.*, 'run'\)|Set\(\[.*'run'|heldOf\('run'\)" -- web`
  is 41 lines in 17 files at `0f77cd2`: `protocol.ts`, `session-client.ts`, `session-worker.ts` and 14 test files (11
  browser test files, `share-open-hashchange-fixture.ts`, `session-client.test.ts`, `session-pool.test.ts`), the most
  in `share-open-clif.test.ts` (8), `session-client.test.ts` (5), `clif-switch.test.ts` and `worker.test.ts` (4 each)
  (`$L/t2-count-before.log`). **EVERY ONE IS RENAMED HERE**, the test ears' filters (`requestsOf(…, 'run')`,
  `heldOf('run')`, `new Set(['run'])`) included: from Task 4 on `'run'` is ⏭'s request, and a filter left on it would
  pass while matching the wrong request.
- [ ] **Step 1: The failing tests.** `head-report.test.ts`, with `frame` driven by hand as `player.test.ts` drives
  its clock: "one head per leg per frame, however many reports" (three `report`s before the frame, one post per leg);
  "none without a change"; "one on a change of `shown` alone"; "a new epoch at the same step posts"; "a held leg
  posts none, and posts on its first frame after the hold". `session-client.test.ts`: `request` posts `kind:
  'compile'`; `head` posts with the client's generation, and nothing while it awaits a run. Node run
  (`$L/t2-red.log`): the new cases fail.
- [ ] **Step 2: The code.** The rename (protocol, client, worker, the tests the count names); `head-report.ts` with a
  module doc saying why one place reports (call 11); `LegState.shown` with its doc; in `draw.ts`, after the panes
  render, set `shown` from the on-page panes' bindings and call the reporter with each live-session leg's `HeadOf`
  (`held` is `leg.clifHold !== undefined`); in `main.ts`, the reporter posts through the source session's
  `client.head`.
- [ ] **Step 3: Green.** Node run of the two files and `protocol.test.ts` (`$L/t2-node.log`); browser run of the 11 browser test files Step 0's count names (`$L/t2-browser.log`); `pnpm run typecheck` and `pnpm exec biome ci
  --error-on-warnings`; Step 0's count prints nothing (exit 1). Commit: `The compile request is
  named compile, and the page reports each leg's play head to the worker once a frame when it moves, plays, or is
  shown or hidden`.
- [ ] **Step 4: Sabotages in `$S`** (`$L/t2-sab.log`): **N1** post every leg at every frame → "none without a
  change" fails; **N2** compare without `shown` → "one on a change of `shown` alone" fails; **N3** post a held leg →
  the held case fails.

---

### Task 3: `History` follows only when told; ▶ owes one step; ⏵ holds at a frontier still recording

**As built.** One dispatch and a fix round, `ed810df..d41bc39`. Ruling M1: ▶ is pressable at the newest step while a
next step is still to come, through an owed-step flag, `stepOwed`, and `canForward ||= waiting && !stepOwed`. M2: ▶
at the frontier calls `follow(false)` then `awaitStep()` in `transport.ts`, and play calls `follow(false)`. M3: H2
aims at "back leaves the owed step", ◀ then ▶ before the chunk. The harness mirror (pre-flight L5) stays, and node
cases through `sessions.test.ts`'s `stepTransport` pin the shipped `transport.ts`, a sabotage per branch (review I2).

**Files:**
- Modify: `web/src/history.ts` (`#following`'s doc, `push`, `seek`, `toStart`, `back`, `forward`, `clear`; new
  `follow`, `awaitStep`)
- Modify: `web/src/transport.ts` (`forward`, `toNewest`), `web/src/player.ts` (`Playable`, `tick`, the module doc's
  rule), `web/src/controls.ts` (`ControlState.recording` → `waiting`, `rewinding`), `web/src/step-controls.ts`
  (`update`'s waits and the `[continue]` hand-off; the table's and `waits`' docs), `web/src/sessions.ts`
  (`legControlState`), `web/src/share-positions.ts` (`#frames`' doc: a seek onto the newest frame no longer follows)
- Test: `web/tests/node/history.test.ts`, `player.test.ts`, `controls.test.ts`; `web/tests/browser/step-controls.test.ts`,
  `step-focus-recording.test.ts`, and what the whole browser tier names

**Interfaces:**
- Produces: `History.follow(on: boolean): void` (on: the head to the newest frame, and every `push` carries it; off:
  the head stays); `History.awaitStep(): void` (one step owed, which the next `push` pays by moving the head one frame
  if the head was on the newest frame before it). `forward()` at the frontier returns `false` and sets nothing;
  `seek` never follows; `back`, `seek`, `toStart`, `clear` and `follow` drop an owed step; `back`, `seek`, `toStart` and
  `clear` stop following (P9).
- Produces: `Playable.done: RecordEnd | null`; `ControlState.waiting` (the head on the newest kept frame of a
  non-empty ring, `done` `null`, not awaiting a run) and `ControlState.rewinding` (`LegView.rewinding`, not awaiting a
  run), replacing `recording`.

- [ ] **Step 0: Re-check.**
- [ ] **Step 1: The failing tests.** `history.test.ts`: "▶ at the frontier owes one step: a chunk of 256 frames
  moves the head one frame"; "forward at the frontier does not follow"; "a head moved back after ▶ is not moved by
  the chunk"; "follow(true) carries the head with every push, follow(false) leaves it where it is"; "a seek onto the
  newest frame does not follow". `player.test.ts`: "holds at a frontier whose `done` is null, still playing, and
  steps on when a frame comes"; "stops at the frontier of an ended leg" (the fake leg gains `done`).
  `controls.test.ts`: `waiting` at the newest kept frame with `done` null, not one frame behind it, not with `done`
  set, not awaiting a run; `rewinding` on an emptied ring at epoch 1. `step-controls.test.ts` (browser): a focused ▶
  turned off with `waiting` true waits (`aria-disabled="true"`, focus kept); a focused ↺ waits on `rewinding` and hands
  the focus on with `waiting` alone. Node run and browser run of the four files (`$L/t3-red*.log`): the new cases
  fail.
- [ ] **Step 2: The code.** `transport.ts`'s `forward`: when `hist.forward()` is `false` on a leg not held, post
  `extend` where `canRecordFurther` says so (as today), and `awaitStep()` where `done` is `null` or the `extend` was
  posted. `toNewest`: `hist.follow(true)` (Task 4 replaces it). `player.ts`: at the frontier a leg whose `done` is
  `null` stays playing with its carry set to 0; any other `done` stops it, as today; the module doc's rule says so.
  `step-controls.ts`: ↺'s row waits on `rewinding`, ▶'s and ⏭'s on `waiting`, and `[continue]` hands to ▶ on
  `waiting`. The step line's count keeps its `…` by today's rule, computed locally, until Task 6.
- [ ] **Step 3: Green, and the tier.** The four files (`$L/t3-green*.log`), then the whole browser tier
  (`$L/t3-tier.log`): fix each test that relied on ▶ or ⏵ being carried to a chunk's end. Typecheck, Biome. Commit:
  `▶ at the newest recorded step takes exactly one step when it comes, play holds there while the run goes on, and a
  view follows the newest step only when told`.
- [ ] **Step 4: Sabotages in `$S`** (`$L/t3-sab.log`): **H1** `forward()` at the frontier sets following → "owes one
  step" fails (the head moves 256); **H2** `push` pays the owed step wherever the head is → "a head moved back"
  fails; **Y1** the player stops at a `null` frontier → the hold case fails; **C1** `waiting` as `recording` was
  (true behind the newest) → the controls case fails; **B1** ↺ waits on `waiting` → the ↺ browser case fails.

---

### Task 4: ⏭ runs to the end and stops on a second press, on today's worker

**As built.** Two dispatches: 4a, the worker side (protocol, client, the worker's `run` and `stop` arms, the stop
case in `worker.test.ts` with T4), `d41bc39..7c6eb0d`; 4b, the page side, `7c6eb0d..a39a02a`. Ruling C8: the
about 30 cases in 9 files that pressed ⏭ were re-read case by case and re-aimed or retired, not renamed. C2: a stop is
proved on the recording side, the leg's newest recorded step no longer rising after the press; T1 aims at the node case
"⏭ again posts a stop", and Task 8's `worker.test.ts` case "a `stop` ends a TM run of `EXAMPLE` short of its cap"
moved here with T4. C5: ↺ during a ⏭ run with step 0 still kept posts `stop`, clears running and following, then
seeks. Pre-flight L1-L11 went in, among them `holdClifLeg` keeping `runAfterHold` (L5) and session-client cases (L7).

**Files:**
- Modify: `web/src/protocol.ts` (`run`, `stop`), `web/src/session-client.ts` (`run`, `stop`), `web/src/session-worker.ts`
  (two arms on today's loop, P8)
- Modify: `web/src/sessions.ts` (`LegState.running`, `runAfterHold`; cleared by `resetLegs`, `rewindLeg`,
  `holdClifLeg`; `legControlState`), `web/src/replies.ts` (`pushFrames`: a `done` ends the run; `takeHeld`: a waiting ⏭
  posts its run), `web/src/controls.ts` (`LegView.running`, `ControlState.running`, `canToNewest`),
  `web/src/step-controls.ts` (⏭'s names; its press while it waits on a run), `web/src/transport.ts` (`toNewest`;
  `back`, `forward`, `play` stop a run first), `web/src/pane-chrome.ts` (⏭'s doc), `web/src/icons.ts` (its comment)
- Create: `web/tests/browser/step-to-end.test.ts`
- Test: `web/tests/node/controls.test.ts`, `sessions.test.ts`, `replies.test.ts`, `session-client.test.ts`; the name
  sweep (Step 0's count)

**Interfaces:**
- Produces, protocol: `{ kind: 'run'; gen: number; leg: Leg; epoch: number; to: number | null }` and `{ kind: 'stop';
  gen: number; leg: Leg; epoch: number }`; `SessionClient.run(leg: Leg, epoch: number, to: number | null): void`,
  `SessionClient.stop(leg: Leg, epoch: number): void`.
- Produces: `LegState.running: boolean` (P1) and `LegState.runAfterHold?: true`; `LegView.running` (`running ||
  runAfterHold`); `ControlState.running`.
- ⏭ (`toNewest`), in order: running → post `stop`, `running = false`, `hist.follow(false)`; a held clif leg →
  `runAfterHold = true`, nothing posted, and a second press clears it; `done` `null` or `budget` (Task 9 removes `budget`), not awaiting, `leg.gen ===
  client.gen` → `running = true`, `hist.follow(true)`, post `run(leg, epoch, null)`; otherwise `hist.seek` onto the
  newest kept frame (an end, a refusal, the cap: ⏭ stops at the cap, Q6). ◀, ▶ and ⏵ on a running leg post `stop`
  and stop following first (call 13). ⏭, ▶ and ◀ also stop ⏵ on a playing leg (§6; today none of them
  does), and ↺ leaves it playing (call 4). `canToNewest`: `head < length - 1`, or running, or `done` `null` or `budget` on a non-empty
  ring not awaiting a run. ⏭ waits (`aria-disabled`) while `LegView.running`, focused or not, and takes its presses.

- [ ] **Step 0: Re-check.** `git -C $W grep -c -F "to the newest recorded step" -- web/tests`: 12 lines in 9 files at
  `0f77cd2` (`$L/t4-count-before.log`).
- [ ] **Step 1: The failing tests.** `sessions.test.ts`, driving `createTransport(...).events(slot)` over a
  `SessionClient` on `fakePort()` as PR A's `restart` cases do: "⏭ posts a run and follows"; "⏭ again posts a stop and
  stops following"; "⏭ at an ended leg seeks and posts nothing"; "⏭ on a held clif leg posts nothing until the hold
  ends"; "◀ during a run posts a stop first"; "◀, ▶ and ⏭ on a playing leg stop it, and ↺ leaves it
  playing"; "a reset ends a run" (Review Focus 1). `replies.test.ts`: "a frames reply
  with a `done` ends the run"; "a frames reply posted before the stop does not restart the run" (Review Focus 2: after
  the stop, a reply with `done: null` leaves `running` false); "the hold's end posts a waiting ⏭'s run".
  `controls.test.ts`: `running`, and ⏭'s `canToNewest` at the newest kept frame with `done` null. Node run
  (`$L/t4-red.log`): they fail.
- [ ] **Step 2: The code.** Today's worker (P8): `run` of a stale generation or epoch answers nothing; else the leg's
  allowance becomes `Number.POSITIVE_INFINITY`, `recordLeg` records it (no cap raised; the clif leg under
  `clifRecorded`), and a `result` follows as after `extend`; `to` is not read until Task 8. `stop` sets the allowance
  to the leg's recorded bytes, so the loop stops before its next step. The page as the Interfaces say; ⏭'s names
  `to the end` and `stop here` (Q-b), with its `title` and `aria-label` updated together. The sweep: the old name →
  `to the end` in the 9 files.
- [ ] **Step 3: The browser test,** `step-to-end.test.ts`, on `EXAMPLE`'s TM view, by real gestures: ⏭ clicked → its
  name is `stop here`, it is `aria-disabled` and holds the focus, and the step line's step passes 100,000 (waited for in
  stages, as `step-focus-recording.test.ts`'s `stoppedPast` does); Enter on it → the name is `to the end`, the focus
  stays on it, and the step shown is the same at two reads a frame apart (Q5). Read the step as the first number in
  the line, so that Task 6's forms leave the test as it is. Chromium (`$L/t4-browser.log`) and Firefox
  (`$L/t4-firefox.log`).
- [ ] **Step 4: Green, and the tier.** Node and browser files; the whole browser tier (`$L/t4-tier.log`);
  `git grep -c -F "to the newest recorded step" -- web` prints nothing. Typecheck, Biome. Commit: `⏭ runs to the end,
  dropping old steps as it goes with the view following, and a second press stops it where it got to; it reads stop
  here while it runs`.
- [ ] **Step 5: Sabotages in `$S`** (`$L/t4-sab.log`): **T1** the second press posts no `stop` → the browser case's
  two reads differ; **T2** ⏭'s name stays `to the end` while running → the name assertion fails; **T3** `pushFrames`
  leaves `running` at a `done` → "a frames reply with a `done` ends the run" fails; **T4** the worker's `stop` arm
  returns at once → the browser case's two reads differ; **T5** ▶ leaves ⏵ playing → the stop-⏵ case fails.

---

### Task 5: The tests that record further or drop step 0 by *keep recording* do it by ⏭

**As built.** One dispatch and two fix rounds, `a39a02a..32fc7ae`. Corrections (pre-flight M1-M3): Step 1 sorts the
left-over lines into five kinds, each tagged with the task that takes it, and Task 8 deletes kind (c) only; after a ⏭
drop the view stands on its newest step, so restart-rewind's case 4 moves the head back with ◀ before ⏵ and case 7
drops its ⏭ press; a clif case waits for `stateIdle` and then for clif in the readout.

**Files:**
- Modify: `web/tests/browser/harness.ts` (`historyFills` :609 and its callers; `recorded`, `newest`,
  `recordingOver` :537-543 where a caller means "the first fills are done")
- Modify: the test files Step 0's count names, case by case as Step 1 says

**Interfaces:** none produced. Consumes Task 4's ⏭.

- [ ] **Step 0: Re-check and count.** `git -C $W grep -c -F -e "keep recording" -e "history is full" -e "oldest kept" --
  web/tests`: 151 lines in 22 test files and `harness.ts` at `0f77cd2` (*keep recording* 64, *history is full* 73,
  *oldest kept* 24, a line with two counted once), the most in `view-strip-narrow.test.ts` (23),
  `restart-rewind.test.ts` (17), `readout-history-held.test.ts` (16) and `readout-history-full.test.ts` (15);
  `result-stopped.test.ts` (7) is #201's. Write the per-file table to `$L/t5-count-before.log`.
- [ ] **Step 1: Sort every line into one of three kinds**, in `$L/t5-sort.log`: (a) **a wait for the first fills to
  end** (a step line ending ` — history is full`, `historyFills`): it becomes a wait for the `result` the worker posts
  after the first fills, which both today's worker and Task 8's post, read off the readout for the current
  generation; (b) **a gesture to record further or to drop step 0** (*keep recording*, a frontier ▶ at a `budget`
  stop): it becomes ⏭, and its second press where the case needs the run to stop; (c) **a case about *keep
  recording*, "history is full" or "(oldest kept)" themselves**: left for Tasks 6, 8 and 9, which remove what it
  tests. Kind (c) is at least `readout-history-full.test.ts`, `readout-history-held.test.ts`, `node/readout.test.ts`'s
  row cases, the *keep recording* layout cases in `view-strip-narrow.test.ts` and `step-bar-narrow.test.ts`, the
  focus cases on `[keep recording]` in `step-controls.test.ts`, `clif-switch-hold.test.ts`'s "asks nothing during the
  hold", `extend-during-recompile.test.ts` and `worker.test.ts`'s `extend` cases.
- [ ] **Step 2: Convert (a) and (b).** A converted case keeps its claim: what it asserted after the fill or the
  eviction it still asserts. Where a case's claim was "↺ after step 0 was dropped" (`restart-rewind.test.ts`), the drop
  is now ⏭ until the step line's first number passes the window, then ⏭ again.
- [ ] **Step 3: Green.** Each converted file in Chromium (`$L/t5-browser.log`) and in Firefox
  (`$L/t5-firefox.log`), then the whole browser tier (`$L/t5-tier.log`). The count again (`$L/t5-count-after.log`):
  every line left is kind (c), listed in `$L/t5-left.log` with its file, line and case. Commit: `The tests that
  recorded further or dropped step 0 with keep recording do it with ⏭, and those that waited for history is full wait
  for the first fills' result`.
- [ ] **Step 4: Sabotage in `$S`** (`$L/t5-sab.log`): **S1** the worker's `run` arm returns at once → the converted
  `restart-rewind.test.ts` case that needs step 0 dropped fails.

---

### Task 6: The step line's forms, its tails, and the TM line's reserve

**As built.** Two dispatches: 6a, the plumbing (`compiled.capped`, `LegState.total` and `totalCapped`, the compiled
arm; nothing on the page changes), `32fc7ae..9c21ff3`; 6b, the forms, the tails, `stepTextWidest`, the TM reserve and
the sweep, `9c21ff3..f928dfa`. Corrections (pre-flight M1-M4): a budget stop's reading (gone with Task 9); Step 0
lists every code line the grep prints; staged waits on the TM frames replies; the node tier, typecheck and Biome before
the commit. Ruling U1: ` …`, like the link's tail, shows only once the leg has started; the rewinding form keeps its
` …` (L5).

**Files:**
- Modify: `web/src/protocol.ts` (`compiled.capped`), `web/src/session-worker.ts` (`onCompile` fills it from Task 1's
  methods, each only for an available leg, `false` otherwise)
- Modify: `web/src/sessions.ts` (`LegState.total`, `totalCapped`; reset; `legControlState`), `web/src/replies.ts` (the
  `compiled` arm sets them: TM and rxm from `statuses[leg].total_steps` and `capped`, λ and clif `null` and `false`)
- Modify: `web/src/controls.ts` (`LegView`, `ControlState.stepTextWidest`, `doneText`'s cap, `controlState`),
  `web/src/tm-pane.ts` (`#stepAtNewest` → the widest, :65, :412, :495), `web/src/step-bar.ts` (:49)
- Test: `web/tests/node/controls.test.ts`, `sessions.test.ts`, `replies.test.ts`; `web/tests/browser/tm-status-line.test.ts`;
  what the whole browser tier names

**Interfaces:**
- Produces: `compiled.capped: { tm: boolean; rxm: boolean }` (P7); `LegState.total: number | null`,
  `LegState.totalCapped: boolean`; `LegView.total`, `LegView.totalCapped`; `ControlState.stepTextWidest` (P11),
  replacing `stepTextAtNewest`.
- The forms and tails are the strings table's (calls 12, 17, 23, 24). `continueLabel` is `continue` for `capped` and
  `keep recording` for `budget` (until Task 9), and `null` unless the head is on the newest kept frame (call 12).

- [ ] **Step 0: Re-check and count.** Uses of the helpers that read `of N` as the newest recorded step:
  `git -C $W grep -c -E "\b(recorded|newest|recordingOver|historyFills)\(" -- web/tests/browser` (35 lines in 13 files
  at `0f77cd2` before Task 5); `git grep -c -F -e "(oldest kept" -e "spent its step budget" -e "raise the step cap" --
  web/src web/tests` (`$L/t6-count-before.log`).
- [ ] **Step 1: The failing tests.** `controls.test.ts`, one case per row of the strings table's step line, each tail,
  and: ` — earlier steps dropped` at the oldest kept step of a ring that dropped steps and at no other; the stop
  reason (`capped`) and `continue` only at the newest kept step; ` …` only with `waiting`; `step 5,100,000 of
  5,000,000+` past a capped compile's cap; `of N` once the recording ends past a raised cap; λ `step 40` and, once
  ended, `step 40 of 2,316`; `step 0 of 100,317 …` and `step 0 …` while rewinding; `stepTextWidest` is the longer of
  the oldest's and the newest's; no form contains `(oldest kept` or `spent its step budget`. `replies.test.ts`: the
  `compiled` arm sets `total` and `totalCapped`. `tm-status-line.test.ts` (browser): a TM pane rendered with
  `controlState` of a leg at its oldest kept step of an evicted ring and then at its newest, both of the same
  `LegView` otherwise, keeps the `.tm-status` height and the step part's width (this is layout, not a user path, so
  it renders the pane as the file's other cases do). Runs (`$L/t6-red*.log`): they fail.
- [ ] **Step 2: The code,** as the Interfaces say. `LegView.total`'s doc says why TM and rxm have one and λ and clif
  have none (compile runs the machines and builds the λ and clif cursors without running them). The TM pane reserves
  `stepTextWidest`.
- [ ] **Step 3: The tier.** The whole browser tier (`$L/t6-tier.log`). Fix every test that reads an old form: a
  count with `…` while recording, `(oldest kept: step N)`, ` — spent its step budget`, `continue — raise the step cap`,
  or `of N` as the newest recorded step (`result-stopped.test.ts`'s `atNewest` and `recorded` are two). A test that
  needs the newest recorded step takes it from what the view shows at it, not from `of N`. Firefox for each file
  changed (`$L/t6-firefox.log`). After: `(oldest kept` and `raise the step cap` on no line of `web/src` or `web/tests`;
  `spent its step budget` only in `results.ts` and `node/results.test.ts` (Task 9). Commit: `The step line reads step C
  of the run's length, step C on λ and clif until their end, says earlier steps dropped at the oldest kept step and a
  stop only where the head meets it, and the TM status line keeps its rows`.
- [ ] **Step 4: Sabotages in `$S`** (`$L/t6-sab.log`): **C2** the stop reason at every step → "only at the newest"
  fails; **C3** ` — earlier steps dropped` at every step of an evicted ring → its case fails; **C4** `T` from the newest
  recorded step → the `of T` case fails; **C5** the rewinding line as P4's `step 0 of 0…` → the rewinding cases fail;
  **B2** the TM pane reserves the newest's form alone → the width case fails.

---

### Task 7: The stream engine, `streams.ts`, node-tested and not yet wired

**As built.** One dispatch and a fix round, `f928dfa..edd994c`. Corrections (pre-flight M1-M4): case (18), that a cap
hit inside a first fill ends that fill, and sabotage E11, which leaves it on (C7); case (7) asserts mode `follow` with
the head at least the high mark behind, so E12 "stop is a no-op" can fire (C2); the generation and epoch checks pinned,
with E13; P2's lookahead rule is "at most the newest reply's charge", and case (12)'s λ head sits one reply behind.
E14-E19 were added. Rulings: P2's order yields to §5.3 (U2; see P2); `'memory-limit'` joins `RecordEnd` with its
step-line string here rather than in Task 8 (C3, C9); `Streams` takes its epochs from one owner, the worker's epoch
record, with a node case that a `clif` request's epoch reaches `fresh` (Task 8's pre-flight M2); a cap hit outside
`run`, a first fill included, raises the cap while the latest head plays and is shown (`b.mode !== 'run' && plays`; see
P3); the engine keeps every reply ending less than one window behind the newest, so it counts the lookahead of a paused
head it has been told of; that no recording evicts the frame under a head is the page's ring's, whose eviction stops at
the head (fix (d), 2026-11-27). The module doc states its reason in place of the pointer to `record-loop.ts`, which
Task 8 deletes.

**Files:**
- Create: `web/src/streams.ts`; Test: `web/tests/node/streams.test.ts` (fake legs, as `record-loop.test.ts` builds them)
- Modify: `web/src/protocol.ts` (`LOOKAHEAD_HIGH`, `LOOKAHEAD_LOW`, `LAMBDA_MEMORY_LIMIT`, beside `HISTORY_BYTES`;
  `'memory-limit'` joins `RecordEnd` in Task 8, so here the engine's end type is `RecordEnd | 'memory-limit'` locally)

**Interfaces** (Task 8 wires them; the plan is their first home):

```ts
export const LOOKAHEAD_HIGH = HISTORY_BYTES / 4 // protocol.ts
export const LOOKAHEAD_LOW = HISTORY_BYTES / 8 // protocol.ts
export const LAMBDA_MEMORY_LIMIT = 512 * 1024 * 1024 // protocol.ts; call 27
export type Mode = 'follow' | 'play-past-cap' | 'run' | 'ended'
export type HeadAt = { readonly step: number; readonly playing: boolean; readonly shown: boolean }
export type StreamHost = {
  owns(gen: number): boolean
  post(reply: RunReply): void
  yieldToEventLoop(): Promise<void>
  /** The wasm memory the λ leg's session lives in, in bytes. */
  memory(): number
  /** A `result` is due for `gen` (P3). */  result(gen: number): void
  /** A chunk of `leg` threw `thrown`: the leg has stopped, and the host says so. */
  failed(leg: Leg, gen: number, thrown: unknown): void
}
export class Streams {
  constructor(host: StreamHost)
  build<H extends { [K in CopyLeg]: unknown }>(gen: number, legs: { readonly [K in CopyLeg]: RecordLeg<K, H[K]> },
    announce: (first: FirstFrames) => void): Promise<void>
  fresh<K extends Leg, H>(gen: number, leg: RecordLeg<K, H>, epoch: number): Promise<void>
  rewind(gen: number, leg: Leg, epoch: number, hold: () => void): Promise<void>
  head(gen: number, leg: Leg, epoch: number, at: HeadAt): void
  run(gen: number, leg: Leg, epoch: number, to: number | null): void
  stop(gen: number, leg: Leg, epoch: number): void
  continue(gen: number, leg: Leg, epoch: number): void
  filling(): Readonly<Record<Leg, boolean>>
  mode(leg: Leg): Mode
}
```

What the engine does, which the tests below pin (§5.1-§5.3, P2-P4):

- **Books per leg:** mode; the cumulative charge since the leg's start and, for each reply posted, its last step and
  the charge at its end (kept from the head's reply on); the newest step posted; the latest head of the leg's epoch;
  whether a `follow` leg is paused; whether it is in its first fill; `to`; the `done` last posted. `ahead` is the
  charge minus the charge at the end of the first reply whose last step is at or past the head's step.
- **One pump**: while some leg is eligible, record one chunk (up to `RECORD_CHUNK` steps) of the leg the turn rule
  (P2) picks, post it, `yieldToEventLoop`, and ask again; idle when none is. A request that makes a leg eligible wakes
  it. Every chunk checks its leg's generation and epoch first, and returns silently when either moved.
- **Eligible:** a leg in its first fill; `follow` or `play-past-cap` not paused (paused when `ahead >= LOOKAHEAD_HIGH`,
  unpaused by a head that brings `ahead < LOOKAHEAD_LOW`); `run`. Never `ended`, nor `follow` with `done: 'capped'`.
- **Cap hit:** in `play-past-cap`, `leg.raise` and record on, posting no `done`; in `follow` or `run`, post `done:
  'capped'` and stay in (or go to) `follow`. **Other ends:** post the `done` and go to `ended`.
- **`head`:** stale generation or epoch → ignored. `playing && shown` moves `follow` to `play-past-cap`, raising a
  `capped` leg's cap and recording on; `!playing || !shown` moves `play-past-cap` to `follow`.
- **`run`:** `run` mode until the end, the cap (never raised), the newest step reaching `to`, or `stop`, then `follow`.
  A `run` on an `ended` or capped leg records nothing.
- **`continue`:** a `capped` leg's cap raised once (`EXTEND_STEPS`, and `EXTEND_CELLS` on TM, through `leg.raise`) and
  back to `follow`; any other leg is left as it is.
- **First fills:** `build` announces every leg's step 0 (charged), then records each leg's first fill in turn as P2's
  first-fill group (its first as planned, its second as built), and calls `host.result` once every built leg has filled
  or ended; `fresh` does the same for one leg (the clif pass). `rewind` raises the leg's epoch, calls `hold`, rewinds
  the cursor, resets its books and records its first fill with step 0 first; no `result` (call 6).
- **A throw**: a chunk whose wasm call throws stops that leg, posting nothing, and calls `host.failed`; the pump
  goes on with the other legs, so a throw ends neither in silence nor in an unhandled rejection.
- **`result` again** at every reply with a `done` (P3), and never for `continue` or `rewind` by themselves.
- **The λ memory limit** (§5.5, calls 15 and 27): the λ leg's mark is `host.memory()` when it starts from step 0 (at
  `build`, before its step-0 frame; at `rewind`, after the cursor goes back). After each λ chunk, memory over
  `LAMBDA_MEMORY_LIMIT` and over the mark ends the leg in that chunk's reply with `done: 'memory-limit'`.

- [ ] **Step 0: Re-check.** Read `record-loop.ts` and `tests/node/record-loop.test.ts` whole: their epoch and
  generation rules carry over, and Task 8 deletes both.
- [ ] **Step 1: The failing tests,** `streams.test.ts`, with fake legs that count steps and charge a fixed size, a
  fake host that keeps posts and `result` calls, and `yieldToEventLoop` resolved by hand: (1) "the first fill records
  one window from step 0 whatever the head says"; (2) "`follow` pauses at the high mark and resumes only once a head
  brings the lookahead under the low mark"; (3) "no head, no refill" (Review Focus 3); (4) "`run` records to the
  end, leaving `ended`"; (5) "`run` stops at the cap without raising it, leaving `follow` with `capped`"; (6) "`run`
  stops at `to`"; (7) "`stop` ends a run between chunks"; (8) "`play-past-cap` raises the cap at each hit while playing
  and shown, posting no `done`"; (9) "a head with `shown: false` returns the leg to `follow`, which stops at the cap";
  (10) "a head of an older epoch is dropped"; (11) "the first frame after a rewind is step 0, and its fill posts no
  `result`"; (12) "a refilling leg behind its frontier is served before a leg waiting at its frontier": a fake λ whose
  head waits at its frontier and a TM refilling from under its low mark, and every TM chunk to its high mark comes
  before λ's next; (13) "a `result` after the first fills and at any `done`, none for `continue` alone"; (14) "memory
  over the limit and past the mark ends λ with `memory-limit` in that chunk's reply"; (15) "memory over the limit at
  the mark records on, so a rewound leg records again"; (16) "`continue` raises a capped leg once and returns it to `follow`"; (17) "a chunk that throws stops its
  leg, tells the host, and the other legs record on". Node run (`$L/t7-red.log`): the file fails to import.
- [ ] **Step 2: `streams.ts`.** A module doc saying why one pump serves every leg (the turns) and why it is a node
  module (the coverage gate cannot see the worker, as `record-loop.ts`'s doc says). The rest as above.
- [ ] **Step 3: Green.** Node run of `streams.test.ts` and `record-loop.test.ts` (`$L/t7-green.log`); typecheck,
  Biome. Commit: `A stream engine for the session worker, not yet used: legs follow the play head between two marks,
  run to an end on request, play past the cap while shown, and take turns so a slow λ leg does not starve the others`.
- [ ] **Step 4: Sabotages in `$S`** (`$L/t7-sab.log`): **E1** resume on any head → (2) fails; **E2** raise the cap in
  `run` → (5) fails; **E3** raise it in `follow` → (9) fails; **E4** ignore `shown` → (9) fails; **E5** no epoch check
  on `head` → (10) fails; **E6** one round-robin over every eligible leg → (12) fails; **E7** a `result` after each
  `continue` → (13) fails; **E8** compare the memory to the limit alone → (15) fails; **E9** the mark only at `build` → (15)'s rewind half fails; **E10** the pump lets a throw escape → (17) fails.

---

### Task 8: The switch: the worker streams, and links run to their step

**As built.** Six pieces: 8.0, the test helpers and their callers moved to signals both workers give,
`edd994c..60f6677`; 8a1, the worker on `Streams` with `record-loop.ts` deleted, `60f6677..62b4d7c`; a merge of
`origin/main`, `962d87f`; 8a2, clif-worker, examples and the record-cost probe, `962d87f..bd03f2f`; 8b, links,
`bd03f2f..6966d7c`; 8c, the app sweep, `6966d7c..be49ea0`. Corrections (pre-flight M1-M5): `claim.ts` and node
`claim.test.ts` join the files, since they imported `record-loop.ts`, and `claimLive` resets the engine's books for
all four legs; the clif leg's `extend` goes through `clifRecorded` and `clifRead`; a link stalls no more once a gesture
or ↺ takes its running leg. Rulings: a link's next leg also runs when the previous leg's frames reach its `to` (C4),
and the clif leg once a `result` finds a frame of its epoch (spec call 20); a first fill whose stepper throws posts no
`result`, a build's included; Step 1's "an `extend` on a capped leg records on" and W2 moved to Task 13, on the capped
worker (L4); `startRun` became the one run start (8b's review).

**Files:**
- Modify: `web/src/session-worker.ts` (the books, `worker`, `RECORDINGS`' type, `postResult`, `onCompile`,
  `recordClif`, `onClif`, `onExtend`, `onRewind`, the `head`, `run` and `stop` arms); `web/src/streams.ts` (takes
  `RecordLeg` from `record-loop.ts`)
- Delete: `web/src/record-loop.ts`, `web/tests/node/record-loop.test.ts`
- Modify: `web/src/protocol.ts` (`'memory-limit'` in `RecordEnd`, with its doc), `web/src/controls.ts` (`doneText`'s
  `memory-limit` string), `web/src/transport.ts` (▶ at a cap stop continues, ▶ at a frontier still recording only
  owes its step)
- Modify: `web/src/share-positions.ts` (`PositionsDeps.extend` → `run(leg: Leg, to: number): void`; `#result`,
  `#frames`, `#continuing` → `#running`; `MAX_LINK_CONTINUES`, `#continues` and `'continues'` out; `ShortOf` =
  `'ended' | 'capped'`), `web/src/main.ts` (the positions' `run`; the doc at :1728)
- Test: `web/tests/node/share-positions.test.ts`, `controls.test.ts`; `web/tests/browser/worker.test.ts`,
  `clif-worker.test.ts`, `examples.test.ts`, `record-cost.test.ts`, `share-positions.test.ts`, `share-open-clif.test.ts`;
  the kind (c) browser cases of `$L/t5-left.log`

**Interfaces:**
- Consumes: Task 7's `Streams`; Task 2's `head`; Task 4's `run` and `stop`.
- The worker: `host.memory()` is `memory.buffer.byteLength` of the `InitOutput` its `init()` resolved to (§5.5);
  `host.result` is `postResult`, whose `keepInFlight` reads `streams.filling()` (P4); `extend` is `streams.continue`
  and grants no allowance; a `head`, `run` or `stop` for the clif leg goes through `clifRecorded`; `host.failed`
  is `clifThrew` for the clif leg, and for the others what the listener's `catch` does (`dropLive`, then a
  `worker-error`).
- Links (§5.6, call 20): on a `result`, the first leg in `LEGS`' order still short of its position, with none running,
  gets `run(leg, position)`, which sets its `running` and following as ⏭'s press does (P1); the clif leg once its
  stepper exists, which is the first `result` after it. It is running until its frames reach the position (seek there
  and clear `running`, P1) or its `done` is set: `capped` short of it → `#stop(leg, wanted, 'capped')`; another end →
  `'ended'`. `WHY.capped` is `past the step cap`. *As built* (the whole-branch review's fix wave): a `memory-limit` end
  short of it stops with `'memory-limit'` too, `WHY['memory-limit']` being `past the memory limit`.

- [ ] **Step 0: Re-check and count.** `git -C $W grep -c -F "'budget'" -- web/src web/tests` (at `0f77cd2`, 88 test
  lines in 14 files, plus `controls.ts`, `readout.ts`, `record-loop.ts` and `protocol.ts`); `git grep -c
  MAX_LINK_CONTINUES -- web` (17 test lines in 3 files at `0f77cd2`); and `$L/t5-left.log` (`$L/t8-count-before.log`).
- [ ] **Step 1: The failing tests.** `share-positions.test.ts` (node): "a position is reached by a run to it";
  "one leg runs at a time, λ, rxm, TM, clif"; "a position past the cap stops at the cap and says `past the step cap`"
  (Review Focus 5); "a clif position runs on the first `result` once the stepper exists"; the `MAX_LINK_CONTINUES` cases
  go. `worker.test.ts` (browser, the real worker): "a compile's first fills each record one window, then a `result`";
  "a head at a leg's frontier brings more frames"; "a `run` records an rxm leg to its end and the last reply's `done`
  is `ended`"; "a `stop` ends a TM run of `EXAMPLE` short of its cap"; "an `extend` on a capped leg records on, and a
  `result` follows only at its next `done`"; PR A's cases kept where they still hold, changed where they assumed an
  `extend` records a window. Runs (`$L/t8-red*.log`): they fail.
- [ ] **Step 2: The worker.** `session-worker.ts` on `Streams` as the Interfaces say; `recordClif` records through
  `streams.fresh` and its `postResult` comes through `host.result`; `onClif`'s drop raises the epoch as today. Delete
  `record-loop.ts` and its test once `streams.test.ts` holds each of its cases' rules (list the mapping in
  `$L/t8-record-loop-map.log`).
- [ ] **Step 3: The page's minimum.** `transport.ts`'s ▶ (call 5): at a `capped` frontier post `extend` and owe the
  step; at a frontier whose `done` is `null` only owe it. Links as the Interfaces say. `doneText` gains ` — the term has
  grown past the memory limit` (no `continue` for it: `canRecordFurther` already offers none).
- [ ] **Step 4: The tests of the removed feature.** Every kind (c) browser case in `$L/t5-left.log` that cannot pass
  now that no stop says `budget` is deleted, or, where its claim outlives the feature (a narrow strip's layout, a
  focus hand-off), moved onto ⏭ where that keeps its claim; a claim about the continue button itself (its layout in a narrow
  strip, its focus hand-off) is listed in `$L/t8-to-t13.log` and made again in Task 13 on the capped worker; delete
  `readout-history-full.test.ts` and `readout-history-held.test.ts`. Node cases feeding `done: 'budget'` stay until Task
  9 removes the type member.
- [ ] **Step 5: Green.** Node tier (`$L/t8-node.log`); the files Step 1 names in Chromium and Firefox
  (`$L/t8-browser.log`, `$L/t8-firefox.log`); the whole browser tier (`$L/t8-tier.log`); typecheck, Biome. `git grep -c
  MAX_LINK_CONTINUES -- web` prints nothing. Commit: `The session worker records every leg ahead of its play head on
  its own, ⏭ and links run to an end or a step, continue raises a cap, and no recording stops on a full history`.
- [ ] **Step 6: Sabotages in `$S`** (`$L/t8-sab.log`): **W1** the worker's `head` arm returns at once → "a head at a
  leg's frontier brings more frames" fails; **W2** `extend` grants an allowance and records as before → the
  `extend` case's `result` assertion fails; **L1** links post `extend` as before → "a position is reached by a run to
  it" fails; **L2** a position past the cap reads `'ended'` → its case fails.

---

### Task 9: The page's half: ⏵ past the cap, the clif hide, the readout, the help page, `budget` gone

**As built.** One dispatch, `be49ea0..5081ec5`. Corrections (pre-flight M1, M2): the help passage's case lives in
node `pages.test.ts`, its forbidden words in `removed-wording.ts`; the budget cases in `sessions.test.ts` were
re-aimed to capped, ended or null, keeping Task 3's pin on ▶'s branch. Ruling U1: the examples ▾ descriptions were
rewritten (see the strings), provisional until the user's words. `RecordEnd`'s doc gains `memory-limit`'s line where
`budget`'s leave.

**Files:**
- Modify: `web/src/player.ts` (`Playable.shown`; `tick`'s frontier rule; the module doc), `web/src/main.ts`
  (`clifSync`'s `null` branch clears `playing`, call 18)
- Modify: `web/src/protocol.ts` (`'budget'` out of `RecordEnd`; the doc over `DROP_HISTORY_ON_UNFOCUS`, :149-152, says
  why there is no control (A1) without the removed words), `web/src/controls.ts` (`canRecordFurther` is `!awaitingRun
  && done === 'capped'`; `doneText` and `continueLabel` lose `budget`), `web/src/readout.ts` (`HISTORY_FULL_ROW`,
  `HISTORY_FULL_WORDS` and the row in `programResultRows` out; `ProgramRecording` out if nothing else reads it),
  `web/src/results.ts` (`runNote`, `machineRows` and their docs), `web/src/result-mark.ts` (the doc's "a budget or a
  full history"), `web/src/draw.ts` (the comment at :339), `web/src/style.css` (the comment at :1223),
  `web/src/step-controls.ts` (the `[continue]` label comment, :95-100), `web/help.html`
- Test: `web/tests/node/player.test.ts`, `controls.test.ts`, `readout.test.ts`, `results.test.ts`, `replies.test.ts`,
  `sessions.test.ts`, `result-mark.test.ts`, `share-positions.test.ts` (every `'budget'` fixture); the help page's
  browser test (`git grep -l help.html -- web/tests/browser`)

**Interfaces:**
- Produces: `Playable.shown: boolean` (`LegState.shown`, P10). At the frontier a playing leg holds, carry dropped,
  while `done` is `null`, or `capped` and `shown`; any other `done`, or `capped` unseen, stops it (§5.7, Q-a).
- The readout and help strings are the strings section's.

- [ ] **Step 0: Re-check and count:** `git -C $W grep -c -F -e "keep recording" -e "history is full" -e "(oldest kept"
  -e "'budget'" -e "spent its step budget" -e "recording stopped before" -- web/src web/tests web/help.html`
  (`$L/t9-count-before.log`).
- [ ] **Step 1: The failing tests.** `player.test.ts`: "holds at a `capped` frontier on a shown leg"; "stops at a
  `capped` frontier no view shows". `results.test.ts`: the λ `run` row reads `still reducing` and `stopped at the step
  cap`; an rxm part still `Running` reads `N instructions so far`. `readout.test.ts`: no leg gets a `recording` row,
  whatever its `done`. The help page's test: the passage's sentences, as the strings section gives them, and none of
  `keep recording` or `budget allows`. Runs (`$L/t9-red*.log`): they fail.
- [ ] **Step 2: The code** as the Files say; the type's removal is led by `tsc`, which names every reader.
- [ ] **Step 3: Green and the count.** Node tier; the help test; the whole browser tier (`$L/t9-tier.log`);
  typecheck, Biome. After: `keep recording`, `history is full`, `(oldest kept`, `'budget'`, `spent its step budget` and
  `recording stopped before` on no line of `web/src`, `web/tests` or `web/help.html` (`$L/t9-count-after.log`).
  Commit: `Play goes on past the step cap while a view shows the run, a clif view hidden while playing comes back
  paused at step 0, and the readout and the help page no longer speak of recording`.
- [ ] **Step 4: Sabotages in `$S`** (`$L/t9-sab.log`): **Y2** the player stops at every `capped` frontier → "holds at
  a `capped` frontier on a shown leg" fails; **Y3** it holds there unseen too → "stops … no view shows" fails;
  **D1** the λ note as before → its `results.test.ts` case fails; **D2** the help passage without its ⏭ sentence → the
  help test fails.

---

### Task 10: Call 26, Rust: `forget_before`, the floor's clamp, `forgetLambdaBefore`

**As built.** One dispatch, `5081ec5..a6f4262` (`e80763f`, and `a6f4262` a doc fix). Corrections (pre-flight M1,
M2): Step 3 also runs `tests/browser.rs`, `scripts/check-all.sh --browser-only`, 38 passed; a case that `rewind`
resets the floor, with sabotage R6. R7-R9 were added. The boundary case sits after
`a_halting_program_crosses_neither_leg_as_capped`, and the session cases in the λ-tree block, clear of remove-copies'
PR 2.

**Files:**
- Modify: `crates/redextape-core/src/trace.rs` (`LambdaCheckpoints`: `floor` field and accessor, `forget_before`;
  `rewind` resets the floor; `at`'s doc; `mod tests`)
- Modify: `crates/redextape-wasm/src/session.rs` (`LambdaLeg::tree`'s clamp, P5; `Session::forget_lambda_before`;
  `mod tests`), `crates/redextape-wasm/src/lib.rs` (`forgetLambdaBefore`), `crates/redextape-wasm/tests/browser.rs`

**Interfaces:**
- Produces, core: `LambdaCheckpoints::forget_before(&mut self, step: u64)`: keeps the step-0 checkpoint and every
  checkpoint from the last one at or before `step`, drops the rest, and raises the floor to that last one's step (a
  lower `step` later drops nothing and lowers nothing); `LambdaCheckpoints::floor(&self) -> u64` (0 until something is
  forgotten; `rewind` puts it back to 0).
- Produces, wasm: `Session::forget_lambda_before(&mut self, step: u64) -> Result<(), SessionError>` (`LambdaAbsent`);
  JS `forgetLambdaBefore(step: number): void` taking a `u32` for `raiseLambdaCap`'s reason. `LambdaLeg::tree` clamps a
  step after 0 and before the floor up to the floor, and `TreeAt::step` says so (P5).

- [ ] **Step 0: Re-check.** Tests here step short runs only; nothing calls `reduce_trace`.
- [ ] **Step 1: The failing tests.** `trace.rs`: `forget_before_keeps_step_zero_and_from_the_last_at_or_before` (a
  cursor over a run of more than 20 β-steps, checkpoints every 2, observed to step 20: `forget_before(7)` leaves
  `saved_steps()` `[0, 6, 8, …, 20]` and `floor()` 6; `forget_before(3)` after it changes neither);
  `a_rewind_after_forgetting_starts_at_step_zero_under_its_cap`. `session.rs`, on `FACT3` with `cap_lambda_at(600)`
  stepped to 600: after `forget_lambda_before(300)`, `saved_steps` is `[0, 256, 512]`;
  `a_tree_from_the_floor_on_is_the_one_built_without_forgetting` (steps 256, 300, 511 and 600, each against a fresh
  build's `lambda_tree`); `a_tree_before_the_floor_is_answered_at_the_floor` (step 100 answers `TreeAt::step` 256; step 0
  answers 0); `a_rewind_after_forgetting_records_what_a_fresh_build_does` (PR A's rewind check after a forget).
  `F='test(forget) | test(the_floor)'`; `cargo nextest run -p redextape-core -p redextape-wasm -E "$F"`
  (`$L/t10-red.log`): they do not compile.
- [ ] **Step 2: The code,** with docs that say the invariant: no checkpoint a step from `step` on needs is dropped,
  and the step-0 checkpoint is kept because ↺'s rewind reads it. The boundary case in `tests/browser.rs`:
  `forgetLambdaBefore` on a session's λ leg returns, and throws on a declined one.
- [ ] **Step 3: Green.** The filter run (`$L/t10-green.log`): the new tests pass; `cargo nextest run -p
  redextape-core -p redextape-wasm` whole (`$L/t10-pkgs.log`); clippy, fmt; `pnpm run build:wasm` and
  `build:bindings`. Commit: `A λ leg can forget the checkpoints before a step, keeping step 0's, and a tree asked for
  before what it forgot is answered at the oldest step it can rebuild`.
- [ ] **Step 4: Sabotages in `$S`**, `--no-fail-fast` (`$L/t10-sab.log`): **R3** drop the last checkpoint at or before
  `step` → `saved_steps` and the floor case fail; **R4** drop the step-0 checkpoint → both rewind tests fail; **R5** no
  clamp (replay from step 0) → `a_tree_before_the_floor_is_answered_at_the_floor` fails.

---

### Task 11: Call 26, the worker forgets below the ring's oldest step

**As built.** One dispatch after a merge of `origin/main` (`36ec468`), `36ec468..841c1f7`. Correction (pre-flight
M1): `session-client.test.ts`'s head case joins Steps 1 and 3. Ruling U1: the page also posts a leg's head when a frames
reply moves its ring's oldest step (`replies.ts`), so a ⏭ run in a hidden tab forgets checkpoints as a visible one does;
a case and a sabotage pin it. The whole-branch review's fix wave gave the reporter two more callers, `startRun`
(`sessions.ts`) as a run starts and `replies.ts` after each frames reply of a run, since the worker now paces a run to
the head the page last reported.

**Files:**
- Modify: `web/src/protocol.ts` (`head.oldest`), `web/src/head-report.ts` (`HeadOf.oldest`, from `hist.oldestStep`; not
  a reason to post by itself), `web/src/session-client.ts`, `web/src/draw.ts`
- Modify: `web/src/streams.ts` (`HeadAt.oldest`; `RecordLeg.forget?(handle: H, step: number): void`, called after each
  chunk of a leg that has it with its latest head's `oldest`), `web/src/session-worker.ts` (`RECORDINGS.lambda.forget`
  is `forgetLambdaBefore`)
- Test: `web/tests/node/streams.test.ts`, `head-report.test.ts`; `web/tests/browser/worker.test.ts`

**Interfaces:** `head` gains `oldest: number` (P6). The worker passes the latest head's `oldest` of the leg's epoch,
0 before any head; a lag is towards an older step, which keeps more (§5.5).

- [ ] **Step 0: Re-check.**
- [ ] **Step 1: The failing tests.** `streams.test.ts`: "after each λ chunk the leg forgets below its head's oldest
  step, not its step"; "a head of an older epoch moves no floor". `head-report.test.ts`: the post carries `oldest`, and
  a change of `oldest` alone posts nothing. `worker.test.ts`: on `LONG_SRC`, after the first fills, `head(lambda, step
  1300, oldest 1000)`, then λ frames, then `lambda-tree` for step 300 answers `step: 768` and for step 1100 answers
  `step: 1100`. Runs (`$L/t11-red*.log`): they fail.
- [ ] **Step 2: The code;** `head.oldest`'s doc says why the ring's own oldest step is the source.
- [ ] **Step 3: Green.** The three files; the whole browser tier (`$L/t11-tier.log`). Commit: `The λ worker forgets
  the checkpoints for steps the page no longer keeps, so a long λ run's memory stays near its term's size`.
- [ ] **Step 4: Sabotages in `$S`** (`$L/t11-sab.log`): **F1** forget below the head's step → the streams case
  fails; **F2** the worker never forgets → `worker.test.ts`'s step-300 case answers 300.

---

### Task 12: Browser: ↺, ⏭, ▶ and ⏵ on the app, in Chromium and Firefox

**As built.** Two dispatches: 12a, cases 1, 2, 4 and B3-B6 in Chromium, `841c1f7..9904c5b`; 12b, cases 3, 5 and 6
with their sabotages in both browsers, `9904c5b..6facf3b`. Corrections (pre-flight M1-M6): B5 aims at `awaitStep()`
setting following; case 4 gains C5's step-0-kept half; a worker-side check that ↺ ends the run, with a sabotage; case
5's λ half runs `LONG_SRC`; the file runs alone under the 3G scope; sabotages for cases 3, 5 and 6. Case 5 pins call
24's line, which the user approved with the amended spec. The fix task added a clif case beside case 5.

**Files:** Create `web/tests/browser/hidden-recording.test.ts` (helpers it shares with Task 13 go in `harness.ts`).

**Interfaces:** none. Real gestures throughout; waits are `until` at its default, a long one in stages.

- [ ] **Step 0: Re-check;** read `restart-rewind.test.ts` and `step-to-end.test.ts` for what they already hold.
- [ ] **Step 1: The cases.** (1) On `EXAMPLE`, ⏭ on the TM view past the window, ⏭ again; ↺ lands the TM view on step
  0, its line `step 0 of 5,000,000+`, while the rxm view, stepped by three ▶ clicks, keeps `step 3 of 1,000,008` (Q1,
  Q2). (2) On `EXAMPLE`'s TM view: ⏭; the worker's replies held (`clif-fixture.ts`'s `hold`); ⏭ again, which stops the
  head on the newest step the page has; ▶ there waits (`aria-disabled`, focused); after `release` the line's step is
  exactly one more than before ▶, not a chunk more (call 22).
  (3) ⏵ at 5,000/s on `FACT12`'s λ view holds at the frontier with ` …` and goes on. (4) ↺ during a ⏭ run on the TM
  view ends the run (⏭ reads `to the end`) and the view is at step 0 (Review Focus 4). (5) ↺ waits, focused and greyed,
  through a rewind's first frames, with the line `step 0 of 5,000,000+ …` on TM and `step 0 …` on λ (call 24): hold
  the worker's replies with `clif-fixture.ts`'s `hold` and `release` to see the state. (6) No step line or button
  anywhere in the app reads `keep recording`, `history is full` or `oldest kept` through cases 1-5.
- [ ] **Step 2: Runs.** Chromium (`$L/t12-browser.log`) and Firefox (`$L/t12-firefox.log`), each case's time
  recorded. Commit: `Browser tests of the hidden recording: ↺ after dropped steps, ⏭ and its stop, ▶ and play at the
  frontier, and ↺'s wait`.
- [ ] **Step 3: Sabotages in `$S`** (`$L/t12-sab.log`): **B3** ↺ as `hist.seek(0)` → (1) fails; **B4** ▶'s row in the `buttons` table with `waits: false` → (2)'s focus assertion fails; **B5** `History` following at the frontier → (2)'s one-step assertion fails; **B6** a
  rewind that leaves `running` set → (4) fails.

---

### Task 13: Browser: the cap, unseen legs, the clif hide and hold, on a capped test worker

**As built.** Three dispatches: 13a, the Rust (`compileWithCaps`), the capped worker and cases 1-3,
`6facf3b..ed74016`; 13b, cases 4-5 and rows 1, 2 and 7 of `$L/t8-to-t13.log`, `ed74016..938a440`; 13c, rows 3-6 and
8-10, `938a440..38c1d80`. Corrections (pre-flight M1-M8): the smoke check runs after Step 1 and asserts `capped.rxm`
or a TM total of 2,000 (C6); static imports (P12); B7 by ⏵ at the cap stop with replies held; case (3) stops at
102,000, with staged waits; case (2) presses ⏭ after `continue`; Step 1 runs `check-all.sh --browser-only`, 39
passed; Step 4 adds W2, L2 and two `draw.ts` sabotages; rows 6, 8, 9 and 10 re-aimed. Files beyond the list:
`capped-steps.ts`, `step-cap-narrow.test.ts` (rows 9-10), `step-boxes.ts`, which `step-bar-narrow.test.ts` and
`view-strip-narrow.test.ts` share, and node `session-compile.test.ts`.

**Files:**
- Modify: `crates/redextape-wasm/src/lib.rs` (`compileWithCaps`), `crates/redextape-wasm/src/session.rs`
  (`compile_with_caps` reachable from `lib.rs`; its doc's "the boundary exposes no way to choose" becomes "no product
  caller chooses"), `crates/redextape-wasm/tests/browser.rs`
- Create: `web/src/session-compile.ts`; modify `web/src/session-worker.ts` (compiles through it)
- Create: `web/tests/browser/capped-session-worker.ts`, `web/tests/browser/step-cap.test.ts`

**Interfaces** (P12):
- JS `compileWithCaps(src: string, encoding: string, width: number | null, steps: number): CompileResult`: `compile`
  with the TM and rxm step caps at `steps` and every other cap at its default.
- `session-compile.ts`: `export let compileSession: typeof compile` (the package's `compile`) and `export function
  useCompile(f: typeof compile): void`, its doc saying that no product module calls it and that the browser tier's
  capped worker lowers the step caps with it.
- `capped-session-worker.ts`: `useCompile((src, enc, w) => compileWithCaps(src, enc, w, 2_000))`, then `await
  import('../../src/session-worker.ts')`, which reads `compileSession` at each compile, not at import. A fixture swaps
  it in for `session-worker` by a `Worker` proxy, as `clif-fixture.ts` wraps it. *As built* (P12): a static import of
  the worker, then `useCompile` with `STEP_CAP` (2,000, `capped-steps.ts`), since a top-level `await` let the first
  message reach a scope with no listener yet; the proxy, in `clif-fixture.ts`, takes the worker's URL from a
  `?worker&url` import.

- [ ] **Step 0: Re-check;** read `clif-fixture.ts` and `clif-switch-hold.test.ts`. Before the cases, one smoke case:
  the fixture's swap loads `capped-session-worker.ts`, and a compile of `EXAMPLE` answers `compiled` with `capped.tm`
  true. If Vite does not serve the swapped module to a worker, stop and report: the plan did not probe it.
- [ ] **Step 1: Rust.** The export and its boundary case (a capped compile's `tmCompileCapped()` is `true`); clippy,
  fmt; `build:wasm`, `build:bindings` (`$L/t13-rust.log`). `git grep -n -e compileWithCaps -e useCompile -- web/src`
  names only `session-compile.ts`.
- [ ] **Step 2: The cases,** on `EXAMPLE` under the capped worker: (1) the TM line reads `step 0 of 2,000+`; ⏵ at
  5,000/s passes the cap and reads past it, `step 2,… of 2,000+` (Q6); (2) ▶ stepping onto the cap stop shows ` —
  stopped at the step cap` and `continue`, and ⏭ stops there; Enter on `continue` records further (§7); (3) ⏵ playing
  the TM leg, its view hidden by its toggle: shown again after the head's step has stopped moving, it reads ` —
  stopped at the step cap` with `continue` (Q-a); (4) a playing clif view hidden and shown again is at step 0, paused
  (call 18); (5) during a clif hold (the fixture holds the listing's reply) no `head`, `run` or `stop` is posted for
  the clif leg, and ⏭ pressed then waits, focused and greyed, and runs once the hold ends (call 21); (6) each case `$L/t8-to-t13.log` lists, made
  again at the capped worker's cap stop, where `continue` shows.
- [ ] **Step 3: Runs.** Chromium (`$L/t13-browser.log`), Firefox (`$L/t13-firefox.log`). Commit: `A capped session
  worker for the browser tier, and tests of play past the step cap, the stops at it, a leg played unseen, and the clif
  view's hide and hold`.
- [ ] **Step 4: Sabotages in `$S`** (`$L/t13-sab.log`): **B7** the player stops at a `capped` frontier on a shown leg
  → (1) fails; **B8** the engine raises the cap in `follow` → (3) fails; **B9** the reporter posts a held leg → (5)
  fails; **B10** the clif hide keeps `playing` → (4) fails.

---

### Task 14: The whole-branch gate

**Before it runs** (rulings T14 U1 and M1-M6, and "the order after Task 13", in the ledger). Steps 0 and 7 rebase,
never merge: the branch is rebased onto `origin/main` before this task, as its own dispatch, with both merges dropped,
a saved ref of the pre-rebase head, an old-to-new SHA map and every commit message compared raw (the user's ruling on
#205). M1: the `fact-12` timing of `examples.test.ts`'s setup under `CPUQuota=50%` joins this task, with leave to
commit a `RUN_MS` change and a `beforeAll` timeout. M2: Step 3 adds `build:mc-x86-wasm` and `build:mc-arm64-wasm`.
M3: Step 1 runs `check-all.sh` with no flag. M4: the `fact-12` λ files run alone under the 3G scope, outside the whole
tier. M5: each Firefox failure that fails alone reruns at `origin/main` in `$S` with `$S`'s own packages. Also
`test:coverage` (13a's note). Two dispatches: 14a, Steps 0-5 and M1; 14b, Steps 6-7. Step 8 waits for the
whole-branch review's fix wave, whose sabotages need `$S`.

**Files:** none, unless a check fails; a fix is its own commit, and the checks it touches run again.

- [ ] **Step 0: Re-check** (Names): main has not moved since the branch was rebased onto it, or the controller has had
  the branch rebased again (never merged).
- [ ] **Step 1: CI's `rust` legs.** Heavy lock (and the browser lock inside it for the first): `scripts/check-all.sh
  --no-llvm` (`$L/t14-check-all.log`), exit 0; `cargo llvm-cov nextest --workspace --fail-under-lines 90`
  (`$L/t14-llvm-cov.log`), exit 0, its line figure recorded; `scripts/check-slow.sh` (`$L/t14-slow.log`), exit 0 with
  "slow tier green".
- [ ] **Step 2: The scans, from `$W`.** `check-text-bytes.sh`, `check-citations.sh`, `check-attributions.sh`,
  `check-doc-figures.sh`, `check-shared-docs.sh`, `check-colours.sh`, `check-grammar-wasm.sh` and `check-lua.sh`, each
  with `--self-test` and then without; `scripts/check-licences.sh --self-test` and without; `node
  scripts/check-comments.mjs --self-test` and `--base origin/main` (`$L/t14-scans.log`). Every one exits 0.
- [ ] **Step 3: CI's `web` job, in order, from `$W/web`.** Heavy lock: `pnpm install --frozen-lockfile`, the
  `build:wasm`, `build:clif-wasm`, `build:lsp-wasm` and `build:bindings` builds; `pnpm exec biome ci
  --error-on-warnings`; `pnpm run typecheck`; `pnpm run test:coverage` under the browser lock too
  (`$L/t14-coverage.log`), exit 0 with its `All files` row against `vite.config.ts`'s thresholds; `pnpm run build:app`.
- [ ] **Step 4: The image, once.** Heavy lock: `docker build -t redextape-pr-b .` from `$W` (`$L/t14-docker.log`);
  `docker run --rm -d -p 8099:80 --name redextape-pr-b redextape-pr-b`; it reports healthy; `/` and `/help.html` answer
  200 and `/help.html` contains `to the end`; `docker rm -f redextape-pr-b`.
- [ ] **Step 5: Firefox, the whole tier once.** `flock ~/temp/redextape-browser.lock pnpm run test:firefox`
  (`$L/t14-firefox.log`). Each failure is run alone in one tab: one that passes alone is contention, recorded; one
  that fails alone in a file this branch touched blocks; one in a file it did not touch is run alone in `$S` at
  `origin/main`, and if it fails there too it is main's, recorded.
- [ ] **Step 6: The spec's probes (§7), outside the gates**, in `$R/probes/pr-b/` beside M1's, under the heavy lock
  and `systemd-run --user --scope -q -p MemoryMax=3G -p MemorySwapMax=0 --`: `lambda-memory.mjs`'s pass 2 with
  `rewindLambda` in place of a fresh compile (does a real rewind reuse the freed memory, §8.1); and, with Tasks 10-11
  in, `FACT12` to step 1,500,000 with `forgetLambdaBefore` called as the worker calls it (does the memory stay near
  `pkg-nockpt`'s 18.8 MiB, §8.2 M1). Logs `$L/t14-probe-*.log`; figures recorded, not asserted.
- [ ] **Step 7: Main.** `git -C $W fetch origin`; `git -C $W merge-tree --write-tree origin/main HEAD` exits 0 with no
  conflict; if main moved, report to the controller, who has the branch rebased onto it (never merged) and Steps 1-5
  run again.
- [ ] **Step 8: Leave `$S`**, after the whole-branch review's fix wave. `git -C $W worktree remove --force $S`; `git -C
  $W worktree list` no longer shows it.

---

### Task 15: The roadmap entry

**Before it runs** (pre-flight M1 and M3-M6, ruled in the ledger). It runs after Task 14 and before the whole-branch
review, and a code change from that review's fix wave runs the entry's figures again. M1: the sabotage list is built
from `$L/t*-sab*.log`, each label qualified by its task since labels repeat, R6-R9 included. M3: the range is the
rebased branch's, from `origin/main` to the tip, naming any merge left. M4: the decisions are "1 one pr", "2 yes", call
24 approved with the amended spec, calls 26-28 and call 16's outcome built on "1 one pr" and not read back, and the
examples ▾ question open. M5: a part names the lane's rulings that changed what shipped (call 18 against Q-a, P2 against
§5.3, `run` never raising the cap, the tails, C1-C9, the clif throw, the head report from `replies.ts`, the merges and
the rebase that dropped them). M6: an "Every count this entry quotes" block with its figures script, since
`check-doc-figures.sh` and `check-citations.sh` skip `docs/`.

**Files:** Modify `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` (the entry, last in the file)

- [ ] **Step 0: Re-check** (Names), as Task 14's.
- [ ] **Step 1: Rebuild the file from main,** after Task 14 and after the last code commit: `git -C $W show
  origin/main:docs/superpowers/plans/2026-07-19-redextape-roadmap.md`, whole, plus this PR's entry appended; never a
  merge of the two files.
- [ ] **Step 2: The entry,** in the shape of the entries above it: a `####` heading saying what PR B does, with the
  date, the branch, the range from `db06f2d` to the last code commit, its commit count "plus this entry"; then
  `#####` sections. **What changed**: one bullet per task's commit with its SHA, the spec's commits (`f2e6b93`,
  `0f77cd2`) and the plan's. **The user's decisions**: Q1-Q8, Q-a to Q-d, his approvals of 2026-11-04 and 2026-11-24,
  and his read of calls 24 and 26-28 as given; the controller's calls 15-28 and this plan's P1-P12, each named as
  such. **WHAT THIS DID NOT CLOSE**: what Task 14 recorded (contention, main's failures, the probes' figures), a clif
  program with deep recursion (§5.5, unmeasured), and anything Tasks 1-13 found and did not fix. **VERIFICATION**:
  every figure names its command and log: each task's runs, the gate, the llvm-cov line figure, the `All files` row,
  the image, the Firefox tally, and each sabotage (R1-R5, N1-N3, H1-H2, Y1-Y3, C1-C5, T1-T5, S1, E1-E10, W1-W2, L1-L2, D1-D2, F1-F2, B1-B10) with what failed. The record is `~/temp/redextape-history-restart-record/` (`logs/pr-b/`).
- [ ] **Step 3: Check and commit.** `scripts/check-doc-figures.sh` and `scripts/check-citations.sh` pass (the hook
  runs both). Commit: `The roadmap's entry for hidden recording PR B: the worker records ahead on its own, ⏭ runs and
  stops, play passes the step cap, and what it measured`.

---

## Spec coverage

| Spec | Where |
| --- | --- |
| G1, Q1, Q2: ↺ to step 0 of its own view | PR A; Task 12 (1), B3 |
| G2: nothing speaks of recording | the strings section; Tasks 6, 8, 9 (the counts); Task 12 (6) |
| G3, Q5, Q6, Q-a, Q-b: ⏭, ⏵ past the cap while shown, ▶ and ⏭ stop at it | Tasks 4, 7, 9, 13 |
| G4, Q7, call 17: the step line's length | Task 6 |
| G5, §5.3, calls 9, 10, 19, 28: marks and turns | Task 7 (2), (3), (12), E1, E6 |
| G6, §5.5, calls 15, 27: the λ memory limit | Task 7 (14), (15), E8, E9; Task 8 wiring; Task 14 probe |
| §4.1, §4.4, call 22: ▶ waits and takes one step, ⏭ waits, ↺ waits | Tasks 3, 4, 12 |
| §4.2, calls 12, 23, 24: the forms, the tails, the TM reserve | Task 6; Task 12 (5) |
| §4.3: the help page | Task 9 |
| §5.1, §5.2, calls 1, 2, 5, 13, 25: modes, requests, results | Tasks 2, 4, 7, 8 (P1, P3, P4) |
| §5.4: the rewind's fill under the engine | Task 7 (11) |
| §5.5, call 26: the forgetting and the bounded answer | Tasks 10, 11 (P5, P6) |
| §5.6, call 20: links | Task 8 |
| §5.7, calls 11, 18, 21: head reporting, the clif hide and hold | Tasks 2, 9, 13 |
| §6: the edge cases; ⏭, ▶ and ◀ stop ⏵, ↺ leaves it | Review Focus; Tasks 4 (T5), 7, 12, 13 |
| §7: Rust, node, browser, probe | Tasks 1, 10; 2-11; 4, 12, 13; 14 Step 6 |
| §9: the sweep | Tasks 4, 5, 6, 8, 9 (counts at Step 0 and after) |
