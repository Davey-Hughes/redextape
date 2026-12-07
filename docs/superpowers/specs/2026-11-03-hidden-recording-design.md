# Hidden recording — design

The user's request (2026-11-03), after trying the step-focus branch's TM step bar `↺ ◀ ▶ ⏭ ⏵`: a way back to step 0
once early steps were dropped, and a way to let a run go on for ever while old steps are dropped. In the
brainstorm that followed he answered eight questions (Q1-Q8, §2) and approved four design sections, which are §4 to
§7 and §9 here. Reviewing this spec on 2026-11-04 he answered its four open questions (Q-a to Q-d, §2, §12).
Together they make the recording an implementation detail: the step bar steps, plays and runs, and the worker keeps
recording ahead of the play head on its own.

Code facts were read at `a9ee98b` (#162), which `origin/main` was when fetched on 2026-11-03. The step-focus branch, not
merged, was read at `940295c`. Step-focus merged as #163 (`3953d49`), and PR A's plan re-read what PR A touches there:
`git diff --stat a9ee98b 3953d49 -- crates web/src web/help.html` names six files, of which PR A touches
`web/src/controls.ts` and `web/src/step-controls.ts`, and the line references into those two below are `3953d49`'s. "The
record" is `~/temp/redextape-history-restart-record/`: its `progress.md` holds the user's answers and approvals,
`facts.md` the read-only fact-finding, `probes/` the node probes and `logs/` their output. The probes load the wasm
package built from `a9ee98b` (`wasm-pack build ../crates/redextape-wasm --release --target web`, run from `web/`) and
drive its `Session` the way the worker's record loop does (§8.1).

On 2026-11-24, before PR B's plan, the spec was brought up to date with `origin/main` at `002403b` (§13): PR A had
merged as #165, the clif leg had come with #189 and #190, and copies had gone with #196. The line references the
record's `drift-pr-b.md` named were re-read there and corrected, the passages about copies were deleted or rewritten,
and the choices the clif leg and the merged code left open are designer's calls 15 to 25 (§11). §8.1's setup and figures
are still `a9ee98b`'s; §3's cursors' ingredients, §9's PR A paragraph and §10's item 5 keep an older commit's line
references, as each says.

On 2026-11-25 PR B's measurements, taken at `002403b`, were written in as §8.2, and what the controller decided on them
as designer's calls 26 to 28 and call 16's outcome (§11), which were told to the user (§13). PR B built calls 26 to 28
on his "1 one pr" of 2026-11-25, given after the plan carrying them was put to him; his read of them is still to come.
The code references in the passages they changed are `002403b`'s too.

On 2026-11-27, once PR B was built, the passages its build changed were brought into line with the branch's code at
`3f29e98` (`0bfca10` before the branch was rebased onto `main`; the record's `rebase-map-pr-b.txt` maps every SHA the
rebase replaced) (§13): the clif leg on a Stage tab not selected, the step line's tails before a leg has started, the
cap raised outside a run, the head reported from a frames reply, the page's `running`, the turns, the links, and a clif
stepper that throws. Code those passages name for the first time is named by file and function rather than by line; the
line references they keep are `002403b`'s. Fix (d) and the whole-branch review's fix wave changed passages after that,
to agree with the code at `0853233` (§13).

## §1 The goal, in the user's words

> "the confusing thing is the restart button after pressing 'history is full' doesn't go back to step 1, and there
> doesn't seem to be a way to do so. also there should be a way to do 'keep recording' forever and just let it execute
> while ejecting old history from memory"

And, when asked where a "forever" control should live (Q3):

> "I sort of feel like the recording thing is an implementation detail that is not that important to surface to users
> outside of documentation"

**Goals.**

- G1. ↺ always goes to step 0 of its own view, re-recording that view's leg when step 0 was dropped (Q1, Q2).
- G2. Nothing in the step bar or the readout talks about recording. The view steps, plays and runs; the help page
  explains the window of kept steps (Q3, Q4).
- G3. ⏵ plays on past the step cap for as long as a view shows its leg and it is not stopped; ▶ and ⏭ stop at the
  cap, and so does ⏵ on a leg no view shows (Q5, Q6, Q-a).
- G4. The step line shows the run's real length where it is known (Q7).
- G5. The worker records ahead of the play head on its own, so that ⏵ at the top speed of 5,000 steps/s never waits
  on the TM and rxm legs (Q8, §5.3).
- G6. The tab stays safe on a λ run that goes on and on (Q6, Q-d, §5.5).

**Anti-goals.**

- A1. No setting and no memory control. `HISTORY_BYTES` (`web/src/protocol.ts:111`) stays the one per-leg budget.
- A2. No second ring and no snapshots: going back to step 0 drops the window the user was on (facts §2).
- A3. `RECORD_CHUNK` (256, `protocol.ts:163`) is unchanged.

## §2 The user's decisions (2026-11-03 and 2026-11-04)

- Q1. "↺ goes to step 0": ↺ always means the start. If step 0 was dropped it re-records from 0 and drops the current
  window. Its tooltip is "back to step 0". Not chosen: a separate start-over control; ↺ pressed twice.
- Q2. "Only that view": ↺ rewinds only its own view's leg, and the other views keep their place. Not chosen: a
  whole-session rerun.
- Q3. Recording is an implementation detail, documented and not surfaced (his words above). ▶ and ⏵ just keep going.
- Q4. "Quiet hint": at the oldest kept step ◀ greys out and the step line adds a short note, "earlier steps dropped";
  ↺ still goes to step 0. Not chosen: nothing shown.
- Q5. ⏭ "To the end": runs to the program's end or the step cap, dropping old steps; waits greyed with its focus kept
  while it runs; a second press stops it where it got to. Not chosen: removing ⏭; keeping "newest recorded".
- Q6. "⏵ passes it, ⏭ stops": ⏵, which is watched and stoppable, plays on past the step cap, and that is the
  "forever". ⏭ and ▶ stop at the cap with "stopped at the step cap" and `continue`. λ memory may need a limit
  regardless, which this design proposes (§5.5). Not chosen: every control stops at the cap; no cap.
- Q7. "Real length": `step C of TOTAL`, TOTAL from compile's run on TM and rxm, `of 5,000,000+` when that run was
  capped; λ, which is not run ahead, shows `step C` until its end is known. Not chosen: the step alone.
- Q8. "Worker streams ahead": the worker keeps a lookahead recorded ahead of the play head on its own, with
  backpressure, a bounded message rate and its own stop; the page reads frames. Not chosen: the page asking for more
  as it plays.

He then approved the design in four sections, recorded in the record's Log: what the user sees (§4 here), the
worker's streaming (§5), the edge cases (§6), and the tests and the PR split (§7, §9). The Log records it as
"DESIGN APPROVED". Each of those sections names its approved section in its heading.

On 2026-11-04, reviewing this spec, he answered its open questions:

- Q-a. "Only while shown": ⏵ passes the step cap only while some view shows the leg. A leg playing unseen stops at
  the cap, as ▶ does, and its view says so when it comes back. Not chosen: ⏵ passes the cap whether or not the leg is
  shown.
- Q-b. "stop here": ⏭'s name and tooltip read "stop here" while it runs and "to the end" otherwise. Not chosen: "to
  the end" throughout.
- Q-c. "`step C`": a TM copy shows `step C` until its end is known, as λ does, with no run ahead at its build. Not
  chosen: a run ahead at the build, which costs the build time.
  *Note, 2026-11-24:* #196 removed copies, so no TM copy is left for this answer to govern. The clif leg, which has no
  total at compile either, reads the same way by the controller's call 17 (§11), which follows this answer's trade.
- Q-d. "Per tab, shared": one λ memory budget for all the λ workers in the tab, summed by the page, its figure
  measured in PR B. It replaces a limit of 512 MiB per worker. Not chosen: a limit per worker.
  *Note, 2026-11-24:* #196 removed the copies' workers, so a tab holds one worker that carries a λ leg, the program
  session's (`web/src/main.ts:752`, `:810`, `:829`). The page's sum would have one term, and the tab's budget stops
  where that worker's limit would. The controller's call 15 (§11) checks it in the worker; the figure is still
  measured in PR B.
  *Note, 2026-11-25:* the figure is 512 MiB, a backstop once the worker forgets the λ checkpoints the page can no longer
  use (§11, the controller's calls 26 and 27, awaiting his read).
  *Note, 2026-11-27:* PR B built calls 26 and 27 on his "1 one pr" (2026-11-25); his read of them is still to come.

On 2026-11-04 he ruled PR A's plan call P4, "`step 0 of 0…`, ↺ waits": while a rewind's first frames are on their
way, the step line reads `step 0 of 0…` and ↺ waits, greyed with its focus kept (§9). Not chosen: `step 0…`; keeping
the old window shown until the first new frame. *Note, 2026-11-24:* for PR B the controller's call 24 (§11) gives the
line another form while ↺ still waits, and awaits the user's read. *Note, 2026-11-27:* he approved the amended spec,
call 24 in it ("approved", 2026-11-24/25).

## §3 What exists

What existed before PR A, read at `a9ee98b` and `3953d49`. Each bullet but the cursors' ingredients was re-read at
`002403b` on 2026-11-24 and says what changed since.

- **↺** was `restart: () => { taken(slot).hist.seek(0); draw() }` at `3953d49`. `History.seek` clamps to the oldest
  kept frame (`web/src/history.ts:119-123`), so after an eviction ↺ went to the oldest kept step, never to step 0, and
  its name was `back to the oldest kept step`. PR A (#165) named it `back to step 0` (`web/src/step-controls.ts:58-61`):
  `restart` (`web/src/transport.ts:158-169`) seeks with `History.toStart` (`history.ts:125-132`) while step 0 is
  kept, and rewinds the leg where it was dropped.
- **Recording.** `onRun` compiles, then records λ, rxm and TM in that order, each from step 0 to one `HISTORY_BYTES` of
  sizer charge (`recordBuild`, called at `web/src/session-worker.ts:501`, in `COPY_LEGS`' order,
  `web/src/record-loop.ts:191-204`; `recordLeg`, `record-loop.ts:126-179`). The clif leg records only while a clif view
  is shown, after the run's `result`, from step 0 to one `HISTORY_BYTES` of its own (`recordFresh`,
  `record-loop.ts:270-280`, called at `session-worker.ts:585`). The allowance is checked before each step, so the cursor
  stays on the last frame recorded. *Keep recording*, *continue — raise the step cap* and ▶ at the frontier all post
  `{ kind: 'extend', gen, leg, epoch }` (`protocol.ts:486`, its `epoch` PR A's); `onExtend` grants one more
  `HISTORY_BYTES` from where recording stopped (`session-worker.ts:689`) and raises a capped cursor's cap by
  `EXTEND_STEPS` (100,000, `protocol.ts:235`).
- **The ring.** `History` keeps a byte budget, drops oldest-first and never drops the newest frame. A head parked on a
  frame that is dropped moves onto the oldest kept step (`history.ts:103-117`, the drag at `:110`).
- **The player** walks recorded frames in one `requestAnimationFrame` loop and stops at the frontier (`player.ts`'s
  `createPlayer`, `tick`; the rule at `web/src/player.ts:14-16`, the stop at `:82-91`). PR A added that a playing leg
  whose ring is empty holds, still playing (`:15-16`).
- **No stop exists, and the rewind is PR A's.** `RunRequest` (`protocol.ts:471-513`) has `run` (the compile request),
  `extend`, `rewind`, `lambda-tree`, `clif-load` and `clif`; the three copy requests went with #196. A recording stops
  only at its allowance, its end, its cap, a refusal, a newer generation, or a newer epoch of its leg
  (`record-loop.ts:153-154`).
- **Links** continue a leg towards its position on each `result`, one leg at a time, at most
  `MAX_LINK_CONTINUES = 10` times per leg per open (`web/src/share-positions.ts:24-25`, `#result` at `:237-254`).
- **The cursors' ingredients**, as read at `a9ee98b` for §5.4, which PR A built on them (`Session::rewind_lambda`,
  `rewind_tm` and `rewind_rxm`, `crates/redextape-wasm/src/session.rs:827`, `:985`, `:1072`). TM: `tm_leg_at` builds
  `TmCursor::new(machine, init, caps)` from an `Rc<Machine>` (`crates/redextape-wasm/src/session.rs:457-470`), and
  `TmCursor::machine` returns `&Machine`, not the `Rc` (`crates/redextape-core/src/trace.rs:321`). rxm: `RxmLeg::run`
  runs the program to its end, then opens a fresh `RxmCursor::new(program, caps)` (`session.rs:528-542`). λ:
  `LambdaLeg::new` pairs a `LambdaCursor` with `LambdaCheckpoints`, which keeps the step-0 cursor as its first entry
  (`session.rs:636-640`; `trace.rs:200-211`); `LambdaCheckpoints::at` lifts the clone's cap to `u64::MAX`
  (`trace.rs:233-244`).
- **Step-focus** (#163, `3953d49`) added `ControlState.recording`, `v.length > 0 && v.done === null &&
  !v.awaitingRun` (`web/src/controls.ts`, `controlState`), and a waiting rule in `web/src/step-controls.ts`'s
  `update`: a focused ▶ or ⏭ that a recording turns off waits as `aria-disabled` (`const waits = !live && held.waits
  && c.recording`, `step-controls.ts:188`), and `[continue]` going away as its recording starts hands the focus to ▶
  (`if (c.continueLabel === null && c.recording) handOff(extend, [forward])`, `:166`). PR A widened `recording` to
  `(v.length > 0 || v.rewinding) && v.done === null && !v.awaitingRun` (`controls.ts:154`), with `LegView.rewinding`
  (`:26-30`), and made ↺ wait too (`waits: true` in the `buttons` table, `step-controls.ts:115-130`).
- **The example's base figures** (facts §0, node, worker side): `compile` 427 ms; the TM leg's first fill 91,182
  frames in 566 ms, with compile's TM run capped at 5,000,000 steps; the rxm leg's 56,588 frames in 1,153 ms, its run
  1,000,008 steps to a halt; the λ leg refused at step 0 for depth. Since #212 the λ lowering declines a literal above
  `MAX_LAMBDA_LITERAL`, 2,998, at compile, so the example's λ leg, whose literal is 100000, is declined.

## §4 What the user sees (approved §1)

### §4.1 The step bar

| control | name and tooltip | what it does |
| --- | --- | --- |
| ↺ | back to step 0 | Goes to step 0 of this view's leg. With step 0 still kept it is a seek, as today. With step 0 dropped it rewinds this leg alone: its kept steps go, it records again from step 0, and the head lands on step 0. Other views keep their place (Q1, Q2). |
| ◀ | one step back | One step back, as today, and stops ⏵. At the oldest kept step it is greyed and the step line adds ` — earlier steps dropped` (Q4, §11 call 23). |
| ▶ | one step forward | One step forward, and stops ⏵. When the next step is not recorded yet it waits, greyed with its focus kept, and takes exactly that one step when it arrives (§5.7, §11 call 22). At a cap stop it records further, as `continue` does (today's ▶ at the frontier). |
| ⏭ | to the end; stop here while it runs (Q-b) | Runs to the program's end or the step cap, dropping old steps as it goes, with the view following. While it runs it waits greyed with its focus kept, named `stop here`; a second press stops it where it got to (Q5), and its name goes back to `to the end`. Stops ⏵. At the cap: `stopped at the step cap` and `continue`. |
| ⏵ / ⏸ | play / pause | Plays at the chosen speed. At the recorded frontier it holds, with `…` on the step line, until the next step arrives, and then goes on at its own speed (§5.7, §11 call 22). It plays past the step cap while some view shows its leg (Q6, Q-a); a leg playing in no view stops at the cap, as ▶ does, and its view shows `stopped at the step cap` and `continue` when it comes back. A clif view on a Stage tab not selected keeps its leg but does not show it, so a clif leg playing there stops at the cap as any unseen leg does; hiding the last clif view drops the leg and stops it, and the view comes back paused at step 0 (§11 call 18). It stops at the program's end, a depth refusal, an rxm or clif stack, heap or frame cap, or the λ memory limit (§5.5). *Amended 2026-12-05, the user's decision:* it stops at once when the leg's stepper is dropped, as when a clif or asm stepper throws or cannot be built, since no frame is to come; a clif listing chosen after a throw comes in paused (§6, §13). |
| `continue` | continue | Shown only when the step cap stopped ▶, ⏭, the lookahead, or ⏵ on a leg no view showed. Raises the cap by `EXTEND_STEPS` and the view goes on. The only user-facing `extend` left (§5.2). |

The speed select is unchanged (1/s to 5,000/s, default 8, `web/src/workspace.ts:34-37`).

### §4.2 The step line

- **TM and rxm, a program's legs:** `step C of TOTAL`, where TOTAL is compile's `total_steps` (`TmStatus::total_steps`,
  `crates/redextape-wire/src/lib.rs:163`; `RxmStatus::total_steps`, `:223`). When compile's run was capped, TOTAL is the
  cap and the line reads `step C of 5,000,000+`, and keeps that form past the cap while ⏵ plays on (`step 5,100,000 of
  5,000,000+`). Once the leg's recording ends past a raised cap, TOTAL is that end.
- **λ:** `step C` until the leg's end is known, then `step C of N`.
- **clif:** as λ, `step C` until the leg's end is known, then `step C of N` (§11, call 17). Compile carries no clif
  total (`clifCompileStatus`, `web/src/protocol.ts:541-543`, gives `total_steps: null`), and the worker runs nothing
  ahead at the stepper's build (`web/src/clif-loader.ts:10-12`). It has no `of N+` form: a cap stop reads
  ` — stopped at the step cap` and offers `continue`.
- **While a rewind's first frames are on their way**, the leg's ring is empty and the line reads `step 0 of TOTAL …` on
  TM and rxm and `step 0 …` on λ and clif (§11, call 24).
- **Tails**, at most one stop reason: ` …` while the head waits for a step not recorded yet; ` — earlier steps dropped`
  at the oldest kept step once steps were dropped (a dash, as the stop reasons take, §11 call 23); ` — stopped at the
  step cap`; the end reasons that stay (`depth-refused`, `stack-full`, `heap-full`, `memory-full`); the λ memory limit's
  (§5.5); ` — recompiling`; and a link's ` — going to step N from the link`. A stop reason and `continue` show once the
  head is on the newest kept step, where ▶ meets the stop, not while the lookahead holds steps before it (§11, call 12).
  The plan words them. ` …` and the link's tail show only once the leg has started, its ring holding more than one
  step or its end known (`controlState`, `web/src/controls.ts`): a leg holding only the step 0 its build's reply
  carried reads `step 0` or `step 0 of T`, so the line does not shorten when the first chunk lands. The rewinding
  form above is the exception: its ` …` shows with the ring empty.
- **The TM status line**, which carries the step line among parts joined by ` · ` (`state · step · width`,
  `web/src/tm-pane.ts:35`, `:436`, `:458`), reserves the room of the longest form any head position can give, so it
  does not reflow as the head moves. Today it reserves the form at the newest recorded step
  (`ControlState.stepTextAtNewest`, `web/src/controls.ts:62-68`; `tm-pane.ts:48-51`), which the oldest kept step's
  tail outgrows (§11, call 23).
- **Removed:** `keep recording` (`controls.ts:150`), ` — history is full` (`doneText`, `controls.ts:81-98`, the string
  at `:90`), ` (oldest kept: step N)` (`controls.ts:156`), and the readout strip's "history is full at N" rows for rxm,
  TM and clif (`HISTORY_FULL_ROW`, `web/src/readout.ts:60-69`; `programResultRows`, `:107-122`;
  `HISTORY_FULL_WORDS`, `:155`). ` — spent its step budget` (`controls.ts:86`) becomes ` — stopped at the step cap`.

### §4.3 The help page

`web/help.html:30-33` names ↺ "back to step 0", as PR A left it, and offers *keep recording*. It becomes a short
passage on the window: each view keeps its most recent steps, earlier ones are dropped as a run goes
on, ◀ stops at the oldest kept one, ↺ runs the view again from step 0, ⏵ plays past the step cap while a view shows
it, and ▶ and ⏭ stop at it. The clif paragraph's "Its step cap counts loop iterations, as the compiled program's does,
not instructions" (`web/help.html:48`) stays beside it. The plan words it.

### §4.4 The step-focus waiting rule

step-focus's `recording` is true whenever frames are in flight. Under streaming that is almost always, so a waiting ▶
would wait for ever. The rule narrows to the user's "next step not there yet":

- `ControlState.recording` (`web/src/controls.ts:154`) is replaced by `waiting`: the head is on the newest kept frame
  and the leg's stream will record a next step (`done` is `null` and no stop is pending). In step-focus's
  `controlState`.
- ▶ waits when it is focused, not live, and `waiting` holds; it takes the step when the frame arrives. In
  step-focus's `step-controls.ts` `update`, `waits = !live && held.waits && c.waiting` (today's line,
  `step-controls.ts:188`, reads `c.recording`).
- ⏭ waits while its run is in flight, `ControlState.running`, greyed by `aria-disabled` and still taking presses,
  focused or not, since its second press is the stop (Q5). Its name and tooltip read `stop here` while
  `ControlState.running` holds and `to the end` otherwise (Q-b). ⏭ pressed while a clif leg is held waits the same
  way and runs once the hold ends (§6, §11 call 21).
- ↺ waits, greyed with its focus kept, while its rewind's first frames are on their way: on the rewinding state
  (`LegView.rewinding`, `controls.ts:26-30`), not on `waiting`, which needs a newest kept frame that the emptied ring
  does not have (§11, call 24).
- `[continue]` going away hands the focus to the first live control of the strip's fallback list, which names ▶ first
  (`step-controls.ts`'s `update`), so the Enter that continued lands on ▶ while ▶ is live, whether the leg waits or
  not.
- At the run's end a waiting ▶ or ⏭ hands the focus on by its own list, which puts ◀ first for ▶ and first after ▶
  (off at the end) for ⏭ (step-focus's `buttons` table, `step-controls.ts:115-130`). That is §6's "halt → focus to ◀".

## §5 The worker streams ahead (approved §2)

### §5.1 Modes

Each leg of the live session (λ, rxm and TM, and clif while a clif view is shown) is in one mode, held by the worker:

| mode | entered by | records | leaves on |
| --- | --- | --- | --- |
| `follow` | a first fill's end, a `rewind`'s first fill, a `clif` request's first fill (§11 call 19), a `stop`, a run reaching its `to`, a `continue` | while the lookahead is under the high mark; pauses at it; resumes when a `head` brings it under the low mark (§5.3) | `run`, `head` with `playing: true` and `shown: true`, an end |
| `play-past-cap` | `head` with `playing: true` and `shown: true` | as `follow`, and at a cap hit raises the cap by `EXTEND_STEPS` (and `EXTEND_CELLS` on TM, `protocol.ts:236`) and records on | `head` with `playing: false` or `shown: false` → `follow`; `run`; an end |
| `run` | `run` (⏭, or a link with `to`) | as `follow`, pausing at the high mark past the head the page last reported and resuming under the low mark, to the end, the cap (never raised), `to`, or a `stop` | `stop`, `to` reached, the cap → `follow`; an end |
| `ended` | the run's end, a depth refusal, an rxm or clif stack, heap or frame cap (the clif leg's ends map through `rxmRecordEnd`, `session-worker.ts:387`), the λ memory limit (§5.5) | nothing | `rewind` → `follow` |

A cap hit outside `run`, in a first fill too, while the leg's latest `head` says `playing: true` and `shown: true`,
raises the cap and records on; `run` never raises it (`streams.ts`'s `#chunk`). Any other cap stop leaves the leg in
`follow` with `done: 'capped'`, which records nothing until a `continue` or such a `head`, and one inside a first fill
ends that first fill, so the build's `result` does not wait on it. So a leg that ⏵ plays while no view shows it stops
at the cap in `follow`, as ▶ does (Q-a). The clif leg is no exception: a clif view on a Stage tab not selected keeps
the leg but does not show it, and hiding the last clif view drops the leg (§11, call 18). A `rewind` from any mode
ends a run first. A newer generation (a recompile) drops every stream, as today: the engine's chunk returns at its
handle check, which checks the leg's epoch too (`streams.ts`'s `#chunk`), so a `rewind` or a `clif` request drops
that leg's stream alone.

**The first fill** after a compile, a `clif` request or a `rewind` records one `HISTORY_BYTES` from step 0, as today's
does, with the head on step 0. A compile's step 0 goes out in `compiled.first` (`protocol.ts:701`, `FirstFrames`
`:610`), charged as the fill's first frame (`streams.ts`'s `#begin`), and its first `frames` chunk starts at step 1
(#180): the same window, another carrier. Behind plus ahead is then one window, and the stream stays paused until the
head comes within the low mark of the frontier. This keeps the λ leg's value decided by the same recording as today
(`session-worker.ts:343-344` and `:499`: "its recording is what decides its value") and the first fill's time
unchanged (§11, call 3).

### §5.2 Requests and replies

Page to worker (`RunRequest`, `protocol.ts:471-513`):

- `{ kind: 'head'; gen: number; leg: Leg; epoch: number; step: number; playing: boolean; shown: boolean; oldest:
  number }`: where the leg's play head is, as an absolute step, whether ⏵ plays it, whether some view shows it (Q-a),
  and the oldest step the leg's ring keeps, below which the λ worker forgets its checkpoints (§5.5, §11 call 26).
  Posted only when one of `epoch`, `step`, `playing` or `shown` changed: at most one per leg per animation frame from
  `draw()`, and at once when a run starts, after each frames reply of a run, and when a frames reply moves a ring's
  oldest step (§5.7).
- `{ kind: 'run'; gen: number; leg: Leg; epoch: number; to: number | null }`: ⏭ with `to: null`; a link's position
  with `to: N`.
- `{ kind: 'stop'; gen: number; leg: Leg; epoch: number }`: ends a `run`: ⏭'s second press, or ◀, ▶, ⏵ or ↺'s seek
  to a step 0 still kept during a run (the plan's Task 4 note, C5). ↺ with step 0 dropped posts none, since its
  `rewind` ends a run itself.
- `{ kind: 'rewind'; gen: number; leg: Leg; epoch: number }` (`protocol.ts:495`, PR A's): rewinds the leg to step 0;
  `epoch` is the leg's new epoch. PR B changes nothing in it.
- `{ kind: 'extend'; gen: number; leg: Leg; epoch: number }` (`protocol.ts:486`, its `epoch` PR A's) stays, as
  `continue` alone: it raises the cap by `EXTEND_STEPS` and returns the leg to `follow`. Its allowance grant
  (`session-worker.ts:689`) goes.
- The compile request, today `{ kind: 'run'; gen; src; encoding; width?: number; clif: Listing | null }`
  (`protocol.ts:481`; `width` from #184, `clif` from #190), becomes `{ kind: 'compile'; gen; src; encoding; width?:
  number; clif: Listing | null }`, so that `run` is the user's word for ⏭'s request (§11, call 1).

A held clif leg, between a listing switch and the new listing's first frames, is posted no `head`, `run` or `stop`
(§6, §11 call 21).

Worker to page (`RunReply`):

- The `frames` reply, one kind keyed by `leg` since #167 (`FramesReply`, `protocol.ts:602-604`), already carries
  `epoch` (PR A), and carries no `running` (plan P1): a reply posted before the worker took a `run` or a `stop` says
  what was true then. The page holds the leg's `running` (`LegState.running`), set by `startRun` (`sessions.ts`) as it
  posts a `run`, and cleared at a `stop`, a rewind, a reset, a clif hold, an end, a `clif-listing` with no listing,
  and a link's frames reaching its step. The page drops a frames reply whose `epoch` is not its leg's
  (`web/src/replies.ts:220`). Nothing about memory crosses (§5.5, §11 call 15).
- `RecordEnd` (`protocol.ts:291`) loses `budget`, which no longer stops anything the user sees, and gains
  `memory-limit` (§5.5).
- A session's `result` is posted after the first fills, as today (a compile's, `session-worker.ts:541`, and the clif
  pass's, `:588`), and again whenever any leg's recording reaches its end, so the results readout learns the values
  the λ and clif recordings decide (§11, call 25). `continue` posts none by itself, where today every `extend` posts
  one (`session-worker.ts:703-707`). A `rewind` posts none, and the readout keeps the last value. A first fill in
  which a stepper throws posts none, a build's included (`streams.ts`'s `#close`; §11, call 25).

**Epochs.** A leg's epoch is a count on the page (`LegState.epoch`, `web/src/sessions.ts:36`) and in the worker
(`session-worker.ts:216`), both 0 at a compile and raised by one per `rewind`, and on the clif leg by one per `clif`
request too (`sessions.ts:244-249`, `session-worker.ts:658-660`). PR A built them. Frames already posted when the worker
takes a `rewind` are still in the page's queue, and a `head` the page posted before its ↺ is still in the worker's. The
epoch is what lets each side drop the other's stale messages for that leg alone; `gen` cannot, since raising it would
reset every leg.

### §5.3 The lookahead and its marks

`ahead` is the sizer charge of the frames recorded past the head's step, in the units the ring counts
(`lambdaFrameBytes`, `tmFrameBytes`, `rxmFrameBytes` and `clifFrameBytes`, `protocol.ts:303`, `:322`, `:413` and `:425`,
in `LEG_FRAME_BYTES`, `:435`). The worker keeps the cumulative charge at the end of each reply it posts, so `ahead` is
`recorded − charge at the head's step`, to within one reply. It keeps every reply ending less than one window of charge
behind the newest (`streams.ts`'s `Books.replies`), and the page's ring keeps at least the frames within one window of
the same charge before its newest (`History`'s eviction, below), so a head that ◀ moves back inside the window still
finds its reply, to within a frame at the window's oldest end, and the engine counts its lookahead. A head in the part
of the ring older than the window, which only the cases below leave, may stand in a reply the books have dropped; the
engine then counts from the oldest reply kept, which undercounts its lookahead and stays within the bounds below. A leg
in `follow` or `run` stops recording once that lookahead reaches the high mark, a quarter of the window (§5.1). The
ring never evicts the frame under its head (`History`'s eviction stops there), so a head moved far back between two
reports, as ↺'s seek to a step 0 still kept is during a refill, keeps its frame while the chunks recorded before its
`head` arrives land past it; so does a head inside a reply larger than three quarters of the window, as a λ first
fill's 256 steps at 120 KiB a step are.

What the ring drops, oldest first and never the frame under the head (`History`'s `#evict`):

- **A push** drops frames until those before the newest are back within the window.
- **A forward move of the head**, ▶, ⏵'s step, a seek to a later step or following, drops frames only while those
  before the newest pass the window by more than one race's slack, and then down to that slack (`#movedOn`). The
  slack is the high mark and the largest frame pushed since the ring was last emptied (`#largest`), which may be
  larger than any frame the ring still holds; one race lands less than that past the newest frame the ring held
  (below).
- **A move back**, ◀, ↺'s seek or a seek to an earlier step, drops nothing.

So a race after a move back costs no walk, and what it drops depends on where the head was put: its pushes drop the
frames before the head, oldest first, by as many as the race takes the ring past the window. ↺'s seek to the oldest kept
step loses nothing, and ▶ off it then keeps it, the ring over the window by up to a slack; a head sought back to the
k-th kept step loses the oldest of the k steps before it, and all k, with ◀ off until it moves, where the race takes the
ring further past the window than they charge. A node probe of `History` (the record's
`scripts/pr-b/fw2-history-probe.mjs`, logged to `logs/pr-b/fix-wave-2-history-probe.log`: a window of 100 one-byte
frames, a high mark of 25, steps 0 to 100 with the head on the newest, one move back, a race of 25 frames, then ▶)
reads: after ↺, nothing dropped, and after the ▶ step 0 still kept with 125 frames before the newest; after a seek to
step 10, steps 0 to 9 dropped and ◀ off until the ▶; after a seek to step 50 or 90, steps 0 to 24 dropped. A second race
in a row is walked: each forward step drops the oldest frame and leaves the head on the oldest kept, with ◀ off and the
line ending ` — earlier steps dropped`, until the frames before the newest are back within the window and one slack.
After two races that walk is at most one step more than the high mark holds: 22,778 to 22,824 steps on TM, 14,148 to
14,151 on rxm and 2,976 to 2,987 on clif, from the quarter-window counts of §8.1 and §8.2, and about 356 on `fact-12`'s
λ. The frames before the newest stay within the window and two slacks, 50,331,648 bytes and twice that largest frame.
After a move back, the newest lands at most the high mark and a frame past the newest the ring held: until the `head`
arrives the engine records in `follow` to the high mark past the reply the head last reported stands in, which the page
holds whole. A ⏭ run the gesture stops (`transport.ts`'s `endRun` posts the `stop` with it) lands no further: in `run`
too the engine records only to the high mark past the reply of the head the page last reported, which a run's start and
each of its replies report at once (§5.7), so the chunks the page has not yet handled when the worker takes the `stop`,
and the one the worker is in, are within that mark and a frame. Inside a large reply, the ring passes the window by that
reply from the head on, the high mark and a frame, less the window, which for a first fill's reply is within one slack
and walked by no forward move; only a λ term charged about 96 KiB a step or more makes a reply of 256 steps that large.
On the example the high mark and a frame are 8,388,608 bytes and about 368 more on TM, 593 on rxm, 2,820 on clif and
23,600 on `fact-12`'s λ. The marks are fractions of the window, the same for every leg:

- **High mark: `LOOKAHEAD_HIGH = HISTORY_BYTES / 4`** (8 MiB of charge).
- **Low mark: `LOOKAHEAD_LOW = HISTORY_BYTES / 8`** (4 MiB of charge).

On the example those are, from the measured charge per quarter window (§8.1, and the same at `002403b`, §8.2): TM,
22,800 steps high and about 11,400 low, which ⏵ at 5,000 steps/s takes 4.6 s and 2.3 s to play; rxm, 14,150 and about
7,070, or 2.8 s and 1.4 s; λ on `fact-12`, about 355 and 177, or 0.07 s and 0.035 s. clif, at 2,809.6 to 2,820.0 bytes a
step on the example, has 2,975 to 2,986 and about 1,490, or 0.60 s and 0.30 s (§8.2, M3; §11, call 19).

**Why these marks.** ⏵ reaches the frontier only if, once `ahead` falls under the low mark, the worker's new frames
take longer to reach the page than the low mark takes to play. That delay is at most one animation frame for the
`head` (the player clamps a frame to `MAX_FRAME_MS`, 100 ms, `player.ts`), one chunk of whatever leg the worker is
recording, one chunk of this leg, and the reply's transit, which is not measured. From the longest chunks measured
at `a9ee98b` (§8.1), the delay without transit:

| case | longest chunks | delay, at most | steps ⏵ plays meanwhile |
| --- | --- | --- | --- |
| full speed, TM and rxm | 2.7 ms TM, 5.2 ms rxm | 110.4 ms | 552 |
| `CPUQuota=25%`, TM and rxm | 88.4 ms TM, 88.0 ms rxm | 276.8 ms | 1,384 |
| full speed, with a λ chunk of `fact-12` by step 2,835 | 140.6 ms λ | 245.8 ms | 1,229 |
| `CPUQuota=25%`, with that λ chunk | 883.8 ms λ | 1,072.2 ms | 5,361 |

Measured again at `002403b` with the clif leg (§8.2, M4), from the longer of two runs' longest chunks; in brackets,
§8.1's longer λ chunk, or run 2's shorter clif chunk:

| case | longest chunks | delay, at most | steps ⏵ plays meanwhile |
| --- | --- | --- | --- |
| full speed, TM and rxm | 4.1 ms TM, 4.7 ms rxm | 108.8 ms | 544 |
| full speed, clif with TM or rxm | 4.7 ms rxm, 19.9 ms clif | 124.6 ms | 623 |
| full speed, a λ chunk of `fact-12` by step 2,835, and clif | 122.8 ms λ (140.6), 19.9 ms clif | 242.7 ms (260.5) | 1,214 (1,303) |
| `CPUQuota=25%`, TM and rxm | 92.2 ms TM, 93.1 ms rxm | 285.3 ms | 1,427 |
| `CPUQuota=25%`, clif with TM or rxm | 93.1 ms rxm, 298.9 ms clif (192.9) | 492.0 ms (386.0) | 2,460 (1,930) |
| `CPUQuota=25%`, that λ chunk, and clif | 706.8 ms λ (883.8), 298.9 ms clif | 1,105.7 ms (1,282.7) | 5,529 (6,414) |

**The smallest low mark is clif's** (§11, call 28): about 1,490 steps on the example, where rxm's is about 7,070. At
full speed it covers every case measured, the worst needing 1,303 steps, a margin under 200. Under `CPUQuota=25%` it
does not cover a case with a clif chunk, which needs 1,930 to 2,460 steps beside TM or rxm and 5,529 to 6,414 beside a λ
chunk; and there the clif leg recorded 2,464 and 3,061 steps/s in its first quarter, under ⏵'s 5,000, which no mark
changes. There ⏵ on a clif view holds at the frontier with ` …` until steps arrive, as §4.1 says ⏵ does at a frontier.
TM's low marks, 9,420 steps and more, and rxm's 7,070 cover every case in both tables, so G5 (§1) holds on these
figures. On `fact-12` the rxm and clif runs end inside their first fill, and no mark comes into play there.

Once resumed, the worker gains on ⏵: alone, TM records at 236,011 to 324,367 steps/s and rxm at 95,434 to 102,855 at
full speed, and at 28,527 to 45,973 and 11,775 to 23,290 under `CPUQuota=25%` (§8.1); at `002403b`, TM at 189,695 to
384,064 and rxm at 72,717 to 125,252, and at 25,878 to 102,118 and 17,609 to 28,278 (§8.2, M4). Both legs playing at
5,000 steps/s at once take 7.4 % of the worker at full speed and 60 % of it at 25 %, from §8.1's slowest quarters
(5,000/236,011 + 5,000/95,434, and 5,000/28,527 + 5,000/11,775). The gap between the marks sets how often the worker
wakes: at 5,000 steps/s TM refills an eighth of the window every 2.3 s, in 35 to 48 ms at full speed (half a quarter's
70.3 to 96.6 ms). λ can catch up, and so can clif under `CPUQuota=25%`, and the marks do not try to stop either:
`fact-12`'s λ records at 42,665 steps/s at first and at 2,079 by step 2,835, and ⏵ above that rate holds at the frontier
with ` …`.

**Turns.** A λ leg that cannot keep up with its play head never pauses, and its chunks are long: 140.6 ms on `fact-12`
at full speed, against about 1 ms for 256 TM frames. Taking turns chunk by chunk would cut TM to about 256 frames per
141 ms, 1,800 steps/s, and ⏵ at 5,000 would catch it. So the worker serves first a leg refilling from under its low
mark, until it reaches its high mark, round-robin by chunk among such legs; then a leg in its first fill, in λ, rxm,
TM, clif order; and a leg in `run` and a leg whose head waits at its frontier, its lookahead at most its newest reply's
charge, share what is left, one chunk a turn (`streams.ts`'s `#pick`). During a build a leg refills only once its own
first fill has ended, so the build's first fills keep today's order; a later first fill, a `clif` request's or a
rewind's, waits behind the refilling legs, so it does not hold up a TM that ⏵ plays. The rule covers four legs, clif's
included. `RECORD_CHUNK` is unchanged, and every chunk still ends in a yield, so requests are taken between chunks as
today.

**What is not measured.** These are worker-side figures from node. The page's side, the structured clone's
deserialisation, the ring's pushes and the draws, is not measured here. #136's page figure, 145,904 TM frames in 570
replies over 200 to 233 ms (facts §4), puts a refill of 11,400 TM frames at about 16 to 18 ms of the main thread, by
proportion. A browser on a slower machine than `CPUQuota=25%` of this one is not measured either.

### §5.4 The per-leg rewind

PR A built this section (#165). It also gave each copy the same methods, which have had no caller since #196; the
roadmap's #196 entry leaves the scratch exports to remove-copies PR 2
(`docs/superpowers/plans/2026-07-19-redextape-roadmap.md:41706-41712`), and PR B uses none of them. The clif leg's
rewind is the stepper's own, `ClifLeg::rewind` (`crates/redextape-clif/src/leg.rs:143-149`, from #190).

New `Session` methods, one per leg, so the worker's leg table calls one method per leg as it calls `stepTm` and its
siblings (`RECORDINGS`, `session-worker.ts:342-391`, with a `clif` entry):

- `Session::rewind_tm(&mut self) -> Result<(), SessionError>` (`rewindTm`). A fresh `TmCursor::new(machine,
  &header.init(machine.tapes), caps)` with compile's caps. The leg keeps an `Rc<Machine>` and its `TmCaps` beside the
  cursor, since `TmCursor::machine` hands out `&Machine` only. A raised cap goes back to compile's.
- `Session::rewind_rxm(&mut self) -> Result<(), SessionError>` (`rewindRxm`). `RxmLeg` keeps its `Rc<Program>` and caps
  and opens `RxmCursor::new(Rc::clone(&program), caps)`; `total_steps` and `end` are compile's run and do not change.
- `Session::rewind_lambda(&mut self) -> Result<(), SessionError>` (`rewindLambda`). A new
  `LambdaCheckpoints::rewind(&mut self) -> LambdaCursor` in core drops every checkpoint after the first and returns a
  clone of the first at its own cap; `at(0)` cannot serve, because it lifts the cap.

The worker's `rewind` arm sets the leg's epoch, ends its loop (the loop checks the epoch at each chunk and returns as
silently as a superseded generation does), calls the rewind method, resets the leg's `recorded`, charges and mode, and
records the first fill with `emitInitial`. The page's ↺, with step 0 dropped, raises the leg's epoch, clears its ring
and its `done`, and posts `rewind`.

### §5.5 The λ memory limit

**One limit, `LAMBDA_MEMORY_LIMIT`, checked in the session worker against the λ leg's mark (§11, call 15).** A tab holds
one worker that carries a λ leg, the program session's: `SOURCE_SESSION` (`web/src/main.ts:752`), "THE ONE ENTRY THE APP
HOLDS" (`:810`), bound by the one `pool.bind` (`:829`). The tab's other worker, the LSP's (`:413`), carries no λ leg. So
Q-d's one budget for the tab's λ workers stops where a limit on that worker does. The worker's memory is the `memory` of
the `InitOutput` that its `init()` resolves to (`const ready = init()`, `web/src/session-worker.ts:134`), read as
`memory.buffer.byteLength`. The leg's mark is that memory when the leg last started from its first step, at a compile or
a `rewind`. The limit is 512 MiB, 536,870,912 bytes (§11, call 27), a backstop for a λ term whose own size keeps
growing, now that the worker forgets the checkpoints the page can no longer use (below; call 26), which held 99.5 % of
the growth measured. A tab's own memory limit in a browser, which differs by browser and device, is not measured here.

**What the worker does.** After each λ chunk it reads its memory. When the memory is over the limit and past the λ
leg's mark, that chunk's frames reply ends the leg with `done: 'memory-limit'`. Nothing about memory crosses to the
page: no `memory` or `mark` on frames, no `memory-limit` request, and no sum on the page. The memory passes the limit
by at most one chunk's growth, or passes the mark by that much where the mark is the higher.

**Why it reads the memory, against a mark.** Wasm memory never shrinks. A rewind frees the term and the checkpoints
after step 0 into the allocator, but `byteLength` stays where it was, so a limit read from the memory alone would stop
the rewound leg at its first chunk once the memory is over, and ↺ would not recover. Measured at `a9ee98b` (§8.1): after
the λ leg of `fact-12` reached 957.6 MiB at step 2,311,000, a fresh session in the same instance recorded the same
2,311,000 steps again without growing the memory by a byte. So a rewound leg reaches the step it stopped at before its
worker's memory grows again, and its mark lets it: once the memory is over the limit, the λ leg records on only as far
as memory the worker already holds lets it.

**The measured growth, and where it went.** On `fact-12`, the repo's λ-heavy example, recorded as the worker records it,
the λ leg's worker grew at `002403b` from 16.3 MiB at step 0 to 551.6 MiB at step 1,500,000, 374.2 bytes a step, rising
from 282 to 337 bytes a step by 50,000-step stretch before step 500,000 to 410 to 469 after step 1,000,000. It passed
512 MiB at step 1,411,121, after 401.0 s of recording at 3,475 steps/s overall (§8.2, M2); at `a9ee98b` the same growth
went on to 957.6 MiB at step 2,311,000 (§8.1). Of the growth to step 1,500,000, 99.5 % was checkpoint retention (§8.2,
M1): a build whose λ leg keeps only its step-0 checkpoint held 18.8 MiB at step 1,500,000 against 551.6 MiB, 1.8 bytes a
step against 374.2, so the live term's own growth was 2.6 MiB, all of it in the first 50,000 steps. Of the 532.8 MiB the
checkpoints held there, the page's ring could use about 0.8 MB: at `fact-12`'s 23,271 to 24,226 bytes a λ frame the ring
holds about 1,390 to 1,440 steps, which at most 7 checkpoints cover (inferred, assuming frames past step 2,835 charge as
earlier ones do). With call 26 the worker keeps only those and the step-0 checkpoint, so the measured example stays near
the live term's size and does not reach the limit (measured to step 1,500,000 with a modelled page ring, 19.5 MiB
against `pkg-nockpt`'s 18.8, §8.3, and not past it). So a λ leg plays and runs on as the other legs do, and the limit is
a backstop. The reading covers the whole `Session` instance, so the TM and rxm legs count towards it: 21,889,024 bytes
(20.9 MiB) with the instance's baseline on the example, at `a9ee98b` (§8.1) and at `002403b` (§8.2, M4). A compile
counts too: compiling the example's loop with `n = 1000000` left the memory at 130,547,712 bytes at step 0, against
21,889,024 with `n = 100000` (§8.2, M2), which the mark, taken when the leg starts, absorbs.

**The worker forgets λ checkpoints the page can no longer use (§11, call 26).** `LambdaCheckpoints`
(`crates/redextape-core/src/trace.rs:200` at `002403b`) keeps a whole `LambdaCursor` every `LAMBDA_CHECKPOINT_EVERY` =
256 steps (`crates/redextape-wasm/src/session.rs:446`), and each one's term shares nodes with its step's live term, so
it keeps alive the nodes later steps replaced. Two things read them: ↺'s rewind, which reads the step-0 checkpoint
(`LambdaCheckpoints::rewind`, `trace.rs:251`), and `LambdaCheckpoints::at` (`:233`), which serves a `lambda-tree`
request for a step below the live cursor (`onLambdaTree`, `web/src/session-worker.ts:741`). The page sends that request
only for the step its λ view draws (`LambdaTrees.want`, `web/src/lambda-trees.ts:57`, called from
`web/src/draw.ts:268`), a step its ring holds (§8.2, M1). So `LambdaCheckpoints` gains `forget_before(step)`, which
keeps the step-0 checkpoint and every checkpoint from the last one at or before `step`, and drops the rest; the wasm
`Session` exposes it; and the worker calls it after a λ chunk with the oldest step the page's ring still holds. The
invariant the plan keeps and tests: no checkpoint is dropped that a step in the page's ring needs. The preferred source
of that step is the page's own report of its ring's oldest kept step, carried on the `head` request (§5.2), since it is
the ring's truth and only ever lags in the safe direction, towards an older step; the plan settles the mechanism. A
`lambda-tree` request for a step before the forgotten floor is not replayed from step 0, which near step 1,000,000 would
hold the worker for about five minutes at M2's 3,475 steps/s (§8.2, M1): the plan gives it a bounded answer and a test.

**The clif stepper's memory is flat, so PR B adds no clif limit (§11, call 16).** The same worker loads `pkg-clif`, a
second wasm module with a memory of its own (`session-worker.ts:140-144`), which the reading above does not see.
Measured at `002403b` (§8.2, M3), it read 8,519,680 bytes before the compile and 8,585,216 once the stepper was built,
and 8,585,216 at every 50,000-step sample to step 1,000,000 of the example and of its loop with `n = 1000000`, and at
the end of `fact-12`'s whole 493-step run. From reading, a `ClifLeg` keeps no per-step history and grows only with the
program's own stack and heap, which the input's caps bound (inferred). A deeply recursive clif program was not measured.

The stop reads like a refusal: no `continue`, and ↺ recovers. With call 26 the measured example does not reach it
(inferred, above); it is there for a λ term whose own size keeps growing.

### §5.6 Links

A link's position for a leg becomes a `run` with `to` set to the position. From the run's first `result` on, every
reply of the link's compile asks for the next run (`share-positions.ts`'s `#runNext`): the first leg in λ, rxm, TM, clif
order still short of its position and with no `done` gets that `run`, and none does while any leg of the session is
`running` (§5.2), so two recordings still do not interleave, and a leg a gesture or ↺ took from its run does not hold
up the rest; a user's ⏭ run on another leg holds the link until it stops. A run that reaches `to` posts no `result`:
its frames reaching the step spend the position and clear `running`, and that same reply hands the link on. The clif
stepper is built after the run's first `result`, so the clif leg becomes runnable at the first `result` that finds a
frame of its current epoch in its ring, not while it is held, and is then asked on any reply (§11, call 20). A
`clif-listing` with no listing, the listing having no clif leg or the clif stepper having thrown, drops the clif
position with no notice, as a declined leg's position is dropped, since the view says why (`share-positions.ts`'s
`onReply`; §6). A clif listing switch drops a clif position, as today (`positions.forget('clif')` in
`web/src/main.ts`). A run with `to` stops at the cap and never raises it, so the cap bounds what a hand-edited
link can cost, where today's bound is the tenth continue (6a spec row 16). `MAX_LINK_CONTINUES`
(`share-positions.ts:25`) and `ShortOf`'s `'continues'` (`:28`, worded in `WHY`, `:33-36`) go; `ShortOf` gains
`'capped'`, and the notice says the link's step lies past the step cap. *As built, 2026-11-27:* it gains
`'memory-limit'` too, whose notice says the step lies past the memory limit, as the λ step line names that stop; a depth
refusal and an rxm or clif full cap still say past the end of this run, as on `main`. *Amended 2026-11-30, the user's
decision:* `ShortOf` is gone, and a clamp's reason is the leg's own `RecordEnd`, so a depth refusal and an rxm or clif
full cap name their stop too, where they said past the end of this run (6a spec §5.4's amendment of 2026-11-30). A
gesture still drops the pending position (`transport.ts`'s `taken`, `:69-73`). What the cap costs on the example is in
§8.

*Amended 2026-12-02, in branch `link-notice-wording`, on the asm leg `main` gained after the 2026-11-30 decision
(#224, #227):* an asm full cap names its stop through the same table, as an rxm or clif one does (6a spec §5.4's
amendment of 2026-12-02).

### §5.7 The page's play-head reporting

A new module, `web/src/head-report.ts`, `createHeadReporter({ frame, post })`, node-tested as `player.ts` is, with
`frame` injected. `draw()`, the app's one repaint (`createDraw`, `web/src/draw.ts:46`), calls it; on the next animation
frame it posts one `head` for each leg of the live session, shown or not, whose `epoch`, `hist.currentStep`, `playing`
or `shown` changed since its last post, so a view that stops or starts showing a playing leg is reported (Q-a). A held
clif leg is posted none (§6, §11 call 21). The player, the step controls and a link's seek all move the head through
`History` and then draw, so every head move is reported from `draw()`. The reporter has two more callers, which report
at once by the same rule, since a tab in the background paints no frame: `startRun` (`sessions.ts`) as a run starts, the
head now on the newest frame, and `replies.ts` after each frames reply of a run, since the worker paces a run to the
head the page last reported (§5.1), and when a frames reply moves a ring's oldest step, since the λ worker forgets its
checkpoints only below an `oldest` a `head` named (§11, calls 11 and 26). A change of `oldest` alone posts nothing: an
`oldest` that lags keeps more checkpoints, never fewer. A visible tab can then post more than one `head` for a leg in a
frame.

The player's `tick` (`player.ts`, the frontier stop at `web/src/player.ts:82-91`) changes in one place: at the frontier,
a leg whose `done` is `null`, or `capped` while some view shows it, stays playing, with its carry dropped, where today
it clears `playing`. `capped` is held on a shown leg because a `head` with `playing: true` and `shown: true` makes the
worker raise the cap (§5.1). A leg no view shows stops playing at a `capped` frontier, as at the other ends, so its view
shows the cap stop and `continue` when it comes back (Q-a). Hiding the last clif view drops the clif leg
(`web/src/main.ts:864-871`, `web/src/session-worker.ts:662-666`), and the hide clears the leg's `playing`, so the view
comes back paused at step 0 (§11, call 18).

**Following.** `History` follows the newest frame only while the leg is in `run` (⏭, a link's `run`) (§11, call 22).
Today `History.push` carries the head to the newest frame while `#following` is set (`web/src/history.ts:35-38`,
`:85`), and `forward()` at the frontier sets it (`:145-151`), which ▶ and the player both call. Under streaming that
would carry a ▶ waiting at the frontier, or ⏵ holding there, to the end of the next chunk, up to `RECORD_CHUNK` (256)
frames. Instead a ▶ waiting at the frontier takes exactly one step when it arrives, and ⏵ holding there advances at its
own speed. The worker's mode `follow` (§5.1) is not `History`'s following; nothing in code is renamed from the spec.

## §6 Edge cases (approved §3)

- **A recompile** drops every stream; the new generation's first fills start from step 0, as today.
- **↺ during a ⏭ run** stops the run, then rewinds: the worker's `rewind` arm ends a run first, so one request does
  both.
- **⏭ stops ⏵; ▶ and ◀ stop ⏵.** ↺ leaves ⏵ as today's ↺ does, so a playing view plays on from step 0 (§11, call 4).
  ◀, ▶ and ⏵ during a ⏭ run stop the run first (§11, call 13).
- **At the frontier** ▶ waits, ⏵ holds, and the step line ends in ` …`. When the next step arrives ▶ takes that one
  step and ⏵ goes on at its own speed (§5.7).
- **At the run's end** a waiting ▶ or ⏭ hands the focus to ◀ (§4.4).
- **A depth refusal and the rxm stack, heap and frame caps** cannot be continued, as today (`controls.ts`'s
  `continueLabel`, which offers none for them).
- **The λ memory limit** stops a λ leg like a refusal, with no `continue`; ↺ recovers, since a rewind frees the term and
  the checkpoints after step 0, and the mark lets the leg record again in the memory they held (§5.5).
- **`follow` never drops the head's step.** The ring holds behind plus ahead. Ahead is a whole window only after a
  first fill, when nothing more is recorded until it falls under the low mark; after that it stays under the high mark
  plus the head's reply and a frame, past the head the worker last heard of, and the ring's eviction stops at the head's
  frame (§5.3), so the ring drops only frames behind the head. In `run` the head follows the newest frame, which the
  ring never drops.
- **Two legs streaming in one worker** take turns at the chunk yields (`yieldToEventLoop`, `web/src/session-worker.ts`,
  which the engine awaits after each chunk through its host, `streams.ts`'s `#pump`), a refilling leg first (§5.3). A
  λ chunk the worker is already in delays the others by its length (§8 gives the longest measured). A pathological λ
  step, like the 19.0 s β-step 5a cites
  (`docs/superpowers/specs/2026-08-07-plan5a-panes-and-history-design.md:126-128`), blocks the worker for as long as it
  takes, and ⏵ on another leg holds at its frontier with ` …` meanwhile.
- **A playing leg no view shows** passes no cap (Q-a): its `head` says `shown: false`, the worker returns it to
  `follow`, and the cap stops it there. Its head plays on to the cap stop and stops playing, and its view, when it
  comes back, shows `stopped at the step cap` and `continue`. A view that shows it again before its head reaches that
  stop, with ⏵ still playing, makes the worker raise the cap and the leg plays past it again. A raise the worker made
  while the leg was shown stands, so a leg that leaves every view after one plays on to the raised cap and stops there.
  The clif leg is in this case on a Stage tab not selected, whose clif view keeps the leg but does not show it; hiding
  the last clif view instead drops the leg and clears its `playing`, and the view comes back paused at step 0 (§5.7,
  §11 call 18).
- **A held clif leg**, between a listing switch and the new listing's first frames, keeps the old ring, its `done` and
  its listing on the page under the new epoch (`holdClifLeg`, `web/src/sessions.ts:244-249`; ended by `takeHeld`,
  `web/src/replies.ts:254-262`). It is posted no `head`, `run` or `stop`, as ↺, a frontier ▶ and `continue` ask the
  worker for nothing during a hold today (`web/src/transport.ts:130-131`, `:161-166`, `:172-173`). ⏭ pressed during a
  hold waits, greyed with its focus kept, and runs once the hold ends (§11, call 21).
- **A background tab** gets no animation frames, so ⏵ moves no head, no `head` is posted and the worker stays paused
  at the high mark. A ⏭ run there, or a link's, still posts a `head` as it starts and after each of its chunks (§5.7),
  so it runs to its end paced to the page, and the λ worker forgets its checkpoints as in a visible tab.
- **A `clif-listing` with no listing**, as when the clif stepper throws, ends ⏭'s run on the page: `running` and the
  ring's following go, as an end does, since no `done` comes for a run whose stepper threw (`replies.ts`). A link's
  clif position goes there too, with no notice (§5.6). *Amended 2026-12-05, the user's decision:* ⏵ goes too, at once,
  where an end lets it play on to the frontier. Left on, a ring the throw kept played to its frontier with every control
  off, its values and heap stepping on under the notice, and held there; a listing chosen next then played with no
  press, since a switch within one generation keeps ⏵ on (`replies.ts`'s `stepperDropped`).
- **A ⏭ stopped by its second press:** the page stops following at the step shown, and frames already in flight join
  the lookahead ahead of the head.
- **A `head` or frames reply from an older epoch** is dropped by the side that receives it (§5.2).
- **The step line past the cap** reads `step C of 5,000,000+` with C over 5,000,000 (Q7's form, kept).
- **↺ with step 0 still kept** is a seek, as today, and posts a `stop` first while a run of the leg is going, ⏭'s or a
  link's (`transport.ts`'s `restart`, through `endRun`; the plan's Task 4 note, C5).
- **↺ during a recompile** is a seek, as today, even with step 0 dropped. The worker may already have started the new
  generation and would take a `rewind` for it, while the page resets the leg's epoch when that generation's `compiled`
  reply lands and would then drop every frame the rewind recorded. The new generation's first fill starts from step 0
  anyway. This was settled with PR A's plan (2026-11-04) and not asked, since the screen does what it does today. ↺
  rewinds only while the leg's frames are the generation the page last asked for (`leg.gen === client.gen`,
  `web/src/transport.ts:164`), which a recompile in flight fails.

## §7 Tests and sabotages (approved §4)

Each test has a sabotage that must turn it red. Sabotages run in a worktree that no dev server serves, and are undone
from a saved copy, checked with `cmp`.

**Rust** (`crates/redextape-wasm`, beside the session's tests), built by PR A (#165):

- Per leg, on `Session`: step past a cap raise (and, for λ, past several checkpoints), rewind, record M frames; they are
  byte-identical to a fresh build's first M frames, and the status (cap, run) equals the fresh build's. Sabotages: a TM
  rewind that keeps the raised cap; a λ rewind through `at(0)`, which lifts the cap; a λ rewind that keeps the later
  checkpoints (`saved_steps` shows them).
- PR B adds, beside `LambdaCheckpoints`' tests in `crates/redextape-core` and through the wasm `Session` (§5.5,
  §11 call 26): after `forget_before(step)` the step-0 checkpoint and every checkpoint from the last one at or before
  `step` remain and the rest are gone (`saved_steps` shows them); a tree at any step from `step` on is byte-identical to
  one built without the forgetting; and a rewind still lands on step 0 under its cap. Sabotages: drop the last
  checkpoint at or before `step`; drop the step-0 checkpoint.

**Node** (`web/tests/node/`, the engine's cases on fake legs in `streams.test.ts`):

- `follow` pauses at the high mark and resumes only once a `head` brings `ahead` under the low mark. Sabotage: resume
  on any `head`.
- `run` records to the end, to the cap without raising it, to `to`, and stops on `stop`, leaving `follow`; it pauses
  once its lookahead past the last `head` reaches the high mark and records on after a `head` under the low mark, as
  `follow` does (§5.1). Sabotages: raise the cap in `run`; never pause in `run`.
- `play-past-cap` raises the cap by `EXTEND_STEPS` at each hit and only while `playing` and `shown`; a `head` with
  `shown: false` leaves the leg to stop at the cap (Q-a). Sabotages: raise it in `follow`; ignore `shown`.
- `rewind` drops a stale epoch's frames on the page and a stale `head` in the worker, and the first frame after it is
  step 0. Sabotage: drop the epoch check on either side.
- The λ memory limit, in the worker, with the memory reading injected: memory over the limit and past the leg's mark
  ends the λ leg with `done: 'memory-limit'` in that chunk's reply; memory over the limit and at its mark records on,
  so after a rewind the leg records again (§5.5's rule). Sabotages: compare the memory to the limit alone; take the mark
  at a compile and not at a rewind.
- The λ worker's forgetting (§11, call 26): after each λ chunk the worker forgets only checkpoints before the oldest
  step the page's ring holds, so no step in the ring loses the checkpoint it needs, and a `lambda-tree` for a step
  before the forgotten floor gets the plan's bounded answer, not a replay from step 0. Sabotages: forget before the
  newest step the ring holds rather than its oldest; answer a step before the floor by replaying from step 0.
- History's following (§5.7): a ▶ waiting at the frontier moves one step when a chunk of frames arrives, and a head
  that ⏵ holds at the frontier is not carried to the chunk's end; in `run` the head follows the newest frame. Sabotage:
  set `#following` at the frontier as today's `forward()` does.
- `result` posting (§5.2): one after the first fills and one when any leg's recording reaches its end, the clif leg's
  included, and none for a `continue` by itself or a `rewind`. Sabotage: post one after every `continue`, as today's
  `onExtend` does.
- `controls.test.ts`: every step-line form in §4.2, and none of the removed strings; ⏭'s name `stop here` while
  `running` and `to the end` otherwise (Q-b). `player.test.ts`: ⏵ holds at the frontier while `done` is `null`, or
  `capped` on a shown leg, and stops on the other ends and at a `capped` frontier no view shows (Q-a). A `head-report`
  test: at most one `head` per leg per frame from `draw()`'s reports, none without a change, one on a change of
  `shown` alone.
  `share-positions.test.ts`: run to N, one leg at a time, short at the cap.

**Browser** (real gestures, on step-focus's harness, and in Firefox through #162's `pnpm test:firefox`):

- ↺ after steps were dropped lands on step 0 of its view, and another view of the same program keeps its step (Q2).
- ⏭ runs and its second press stops it where it got to, the focus kept on it throughout (Q5), its name `stop here`
  while it runs and `to the end` before and after (Q-b).
- ⏭ on the TM view with its replies held stops the run one high mark past the head the page last reported, and the
  replies' release lets it record on; ⏭ in a tab that paints no frame runs to its end, the page reporting its head as
  the run starts and after each frames reply of it (§5.7). Sabotages: never pause in `run`, which fails the first; pause
  in `run` with no head from the page at a run's start or after its replies, which fails the second.
- ▶ at the frontier waits with its focus kept and takes the step when it arrives; Enter at a cap stop records
  further.
- ⏵ passes the step cap, and ▶ and ⏭ stop at it, on a test worker with a lowered cap, as `depth-cap-worker.ts` is for
  depth. ⏵ on a leg its view stops showing stops at the cap, and the view, shown again, says so (Q-a).
- A playing clif view hidden and shown again comes back paused at step 0 (§5.7). During a clif hold no `head`, `run`
  or `stop` is posted, and ⏭ pressed then waits with its focus kept and runs once the hold ends (§6), beside what
  `web/tests/browser/clif-switch-hold.test.ts` holds today. ↺ waits through a rewind's first frames, the line reading
  `step 0 of TOTAL …` on TM and rxm and `step 0 …` on λ and clif (§4.2, §4.4), in `hidden-recording.test.ts`'s cases
  for TM and rxm together, for λ and for clif. The TM status line keeps its rows as the head moves between the oldest
  kept and the newest step (§4.2).
- The step line's forms, the absence of the removed words, and the help page's passage.
- Each with a sabotage, among them ↺ as today's `seek(0)` and a `waiting` that reads step-focus's `recording`.

**Probe** (PR B, outside the gates, as `probes/lambda-memory.mjs` is): its pass 2 with `rewindLambda` in place of a
fresh compile, to confirm that a real rewind reuses the freed memory as a fresh session did (§8.1), and a run of
`fact-12` with call 26's forgetting, to confirm that the λ worker's memory stays near `pkg-nockpt`'s (§8.2, M1). All
three have run: the clif probe this paragraph asked for (§8.2, M3), and these two (§8.3).

## §8 Measurements

### §8.1 Measurements at `a9ee98b`

**Setup.** Node v26.12.1, and the wasm package built from `a9ee98b` with wasm-pack 0.15.0 (`--release --target
web`). Each command ran under `flock ~/temp/redextape-heavy.lock` on a shared machine, once; each figure is from one
run. The probes import the worker's sizers and frame arguments from `web/src/protocol.ts` (node strips its types) and
step `compile`'s `Session` as `recordLeg` does: the first frame, then chunks of `RECORD_CHUNK` frames, the allowance
(here one quarter window, the high mark) checked before each step, and each chunk's structured clone timed apart, as
the worker's `postMessage` pays it. No page, no draw.

**Commands**, from the record's `probes/`, with `W=~/temp/redextape-hidden-recording`, `EX` the example and `F12`
`@$W/web/src/examples/fact-12.rxt`; `run-all.sh` runs them in this order, each into `logs/`:

- `node lookahead.mjs "$W" "$EX" binary tm,rxm,lambda 8` → `lookahead-example.log`
- `node lookahead.mjs "$W" "$F12" binary lambda,rxm,tm 8` → `lookahead-fact12.log`
- `systemd-run --user --scope -q -p CPUQuota=25% node lookahead.mjs "$W" "$EX" binary tm,rxm 8` →
  `lookahead-example-cpu25.log`
- `systemd-run --user --scope -q -p CPUQuota=25% node lookahead.mjs "$W" "$F12" binary lambda 8` →
  `lookahead-fact12-cpu25.log`
- `node lookahead.mjs "$W" "$EX" binary tm,rxm 100000`, which runs each leg to its end → `run-to-end-example.log`
- `systemd-run --user --scope -q -p MemoryMax=3G -p MemorySwapMax=0 node lambda-memory.mjs "$W" "$F12" binary 6000000
  50000 720` → `lambda-memory-fact12.log`

The example is `let mut n = 100000; while n > 0 { n = n - 1; } n` under `binary`; `fact-12` is the repo's example
`web/src/examples/fact-12.rxt`, the λ-heavy one.

**One quarter window, the high mark, eight in a row from step 0:**

| program, leg | steps a quarter | a quarter, full speed | steps/s | longest chunk | a quarter, `CPUQuota=25%` | steps/s | longest chunk |
| --- | --- | --- | --- | --- | --- | --- | --- |
| example, TM | 22,777 to 22,823 | 70.3 to 96.6 ms | 236,011 to 324,367 | 2.7 ms | 495.4 to 799.2 ms | 28,527 to 45,973 | 88.4 ms |
| example, rxm | 14,147 to 14,150 | 137.5 to 148.3 ms | 95,434 to 102,855 | 5.2 ms | 607.4 to 1,201.4 ms | 11,775 to 23,290 | 88.0 ms |
| example, λ | refused for depth at step 0, as facts §0 found; since #212 declined at compile, its literal above 2,998 (§3) | | | | | | |
| `fact-12`, λ | 347 to 361 | 8.1 to 172.2 ms | 42,665, falling to 2,079 by step 2,835 | 140.6 ms | 19.0 to 1,005.8 ms | 18,304, falling to 356 | 883.8 ms |
| `fact-12`, TM | 18,838 to 19,156 | 106.3 to 147.2 ms | 127,965 to 180,184 | 7.7 ms | not run | | |
| `fact-12`, rxm | its whole run: 182 frames, ended at step 181 | 10.3 ms | | | not run | | |

About half of each TM quarter and more than half of each rxm quarter is the clone: for TM 27.2 to 36.2 ms of a
quarter at full speed, for rxm 75.0 to 80.4 ms.

**To the end, the worker's side of ⏭ on the example, full speed:** TM ran 5,000,000 steps to its cap in 28,862.7 ms
(220 quarters at 60,975 to 329,192 steps/s, median 184,280; longest chunk 13.7 ms). rxm ran 1,000,008 steps to its
halt in 15,125.5 ms (71 quarters at 25,379 to 104,691, median 98,006; longest chunk 17.0 ms). The same 28.9 s is what
a link whose position lies past the example's TM cap costs the worker (§5.6).

**Wasm memory on TM and rxm:** 21,889,024 bytes (20.9 MiB) after two windows of each, and the same after the runs to
the end, so neither leg's memory grew with its steps in these runs.

**The λ leg's wasm memory, `fact-12`**, under `systemd-run --user --scope -p MemoryMax=3G -p MemorySwapMax=0`,
recording every step's frame as the worker does (`lambdaState(FRAME_BYTES)`) and sampling every 50,000 steps. Pass 1
stopped at its 720 s limit at step 2,311,000, with the run still going, at 1,004,142,592 bytes (957.6 MiB); the cap was
not reached.

| steps | wasm memory | seconds |
| --- | --- | --- |
| 0 | 16.3 MiB | 0 |
| 100,000 | 47,906,816 (45.7 MiB) | 30.3 |
| 600,000 | 208,797,696 (199.1 MiB) | 169.4 |
| 1,000,000 | 357,433,344 (340.9 MiB) | 285.8 |
| 1,450,000 | first sample over 512 MiB | 426.9 |
| 2,000,000 | first sample over 768 MiB | 596.2 |
| 2,311,000 | 1,004,142,592 (957.6 MiB) | 720.4 |

Growth by stretch: 311 bytes a step and 3,589 steps/s over steps 50,000 to 500,000; 369 and 3,391 over 550,000 to
1,000,000; 445 and 3,076 over 1,050,000 to 1,500,000; 502 and 3,381 over 1,550,000 to 2,000,000. The figure at 600,000
steps matches the warm-copy cap lane's review session, 208,863,232 bytes at 600,000 steps (facts §3).

Pass 2 freed that session, compiled `fact-12` again in the same instance and recorded the same 2,311,000 steps:
the memory read 1,004,142,592 bytes at every sample and at the end, 763.9 s later. A fresh session frees the whole
old run where a rewind keeps the step-0 cursor, so this stands in for a rewind rather than measuring one; a real
rewind was measured at `240c0e8` (§8.3): the rewound pass grew 0 bytes.

### §8.2 Measurements at `002403b` (2026-11-25)

Taken for PR B's plan between 23:09 and 23:26 PST on 2026-11-24 (2026-11-25 UTC). The record's `measure-pr-b.md` gives
each figure with its reading; the logs named below are in the record's `logs/pr-b/` and the probes in its
`probes/pr-b/`.

**Setup.** Node v26.13.1 and wasm-pack 0.15.0, in a worktree at `b92ea24`, which is `002403b` and the spec commit, so
the code is `002403b`'s. The release packages were built as `web/package.json`'s `build:wasm` and `build:clif-wasm`
build them: `wasm-pack build crates/redextape-wasm --release --target web --out-dir pkg`, and the same for
`crates/redextape-clif-wasm` into `pkg-clif` (`build-wasm.log`, `build-clif-wasm.log`). One scratch build, `pkg-nockpt`
(`build-wasm-nockpt.log`), sets `LAMBDA_CHECKPOINT_EVERY` (`crates/redextape-wasm/src/session.rs:446`) to `u64::MAX` in
place of 256, so the λ leg keeps only its step-0 checkpoint; `session.rs` was restored from a saved copy and checked
with `cmp`. `run-pr-b.sh` ran the probes in order, each into its own log, under `flock ~/temp/redextape-heavy.lock` and
`systemd-run --user --scope -q -p MemoryMax=3G -p MemorySwapMax=0`, with `-p CPUQuota=25%` where a figure says so, as
`node --import ./ts-resolve.mjs <probe> ...`; the resolver hook lets node load `web/src/protocol.ts`, whose types node
strips. The probes drive `Session` and `ClifSession` as the worker does: the first frame, then chunks of `RECORD_CHUNK`
frames, each chunk's structured clone timed apart. The clif stepper uses the `as-built` listing, the page's default. `W`
is the worktree, `EX` the example and `F12` `@W/web/src/examples/fact-12.rxt`, both under `binary`. Every log ends
`exit 0`, and no run reached its memory cap or time limit. The lookahead runs ran twice, given as `run 1 / run 2`; the
memory runs ran once.

**Load.** The machine is shared, 32 CPUs, with another project's browser tests running. Each log carries `uptime` before
and after, and each probe prints the 1-minute load at its start and end: 62.9 to 71.8 at the starts of round 1's
lookahead runs, 51 to 77 over the λ run on `pkg`, 75.0 at the start of the `pkg-nockpt` run and 27.2 at its lowest, and
37.9 to 40.6 at the starts of round 2's lookahead runs.

**M1, why the λ worker's memory grows.** `lambda-memory.mjs W W/pkg F12 binary 1500000 50000 480` →
`lambda-memory-fact12.log`, and the same on `probes/pr-b/pkg-nockpt` → `lambda-memory-fact12-nockpt.log`: every step's
`lambdaState(FRAME_BYTES)` taken as the worker takes it, the memory in bytes read after every step and sampled every
50,000 steps.

| steps | `pkg`, a checkpoint every 256 steps | `pkg-nockpt`, the step-0 checkpoint only |
| --- | --- | --- |
| 0 | 17,039,360 | 17,039,360 |
| 50,000 | 33,816,576 | 19,660,800 |
| 500,000 | 173,735,936 | 19,660,800 |
| 1,000,000 | 357,433,344 | 19,660,800 |
| 1,500,000 | 578,355,200 (551.6 MiB), 431.6 s | 19,726,336 (18.8 MiB), 296.9 s |

Without the checkpoints after step 0 the memory grew 2,686,976 bytes, 1.8 bytes a step: 2,621,440 by step 50,000, one
64 KiB page near step 1,050,000, and nothing else. With them it grew 561,315,840 bytes, 374.2 bytes a step. So 372.4 of
the 374.2 bytes a step, 99.5 %, is checkpoint retention, and at step 1,500,000 the checkpoints held 558,628,864 bytes
(532.8 MiB) in 5,859 checkpoints, from about 72 KB each early to about 120 KB late (inferred from the 50,000-step
stretches). From reading, a checkpoint is a whole `LambdaCursor` whose term shares nodes with its step's live term, so
it keeps alive those later steps replaced; `rewind` reads the step-0 checkpoint, and every other one is read only by
`LambdaCheckpoints::at` for a `lambda-tree` request, which the page sends only for the step its λ view draws, a step its
ring holds. At `fact-12`'s 23,271 to 24,226 bytes a λ frame (M4) the ring holds about 1,390 to 1,440 steps, which at
most 7 checkpoints cover, about 0.8 MB; the rest of the 532.8 MiB is kept for steps the page no longer holds (inferred,
assuming frames past step 2,835 charge as earlier ones do). Replaying such a step from step 0 at M2's 3,475 steps/s
would take about five minutes near step 1,000,000. `pkg`'s samples match §8.1's byte for byte at 100,000, 600,000 and
1,000,000 steps. The two builds' rates by stretch, 2,204 to 4,255 steps/s on `pkg` and 3,749 to 5,730 on `pkg-nockpt`,
are not compared, since their loads differed.

**M2, the λ growth at this build** (`lambda-memory-fact12.log`). From 17,039,360 bytes (16.3 MiB) at step 0 to
578,355,200 (551.6 MiB) at step 1,500,000, the probe's step limit, in 431.6 s, the run still going: 374.2 bytes a step
overall, and by 50,000-step stretch 282 to 337 to step 500,000, 334 to 397 to 1,000,000 and 410 to 469 to 1,500,000. It
first passed 256 MiB at step 766,840 after 204.1 s and 512 MiB (536,936,448 bytes) at step 1,411,121 after 401.0 s, and
did not reach 768 MiB. It recorded 3,475 steps/s overall and 2,204 to 4,255 by stretch, the slowest at the highest load.
No module declares a maximum memory (`wasm-memory-limits.mjs` on the three `.wasm` files → `wasm-memory-limits.log`):
`pkg` and `pkg-nockpt` declare a minimum of 129 pages (8,454,144 bytes) and `pkg-clif` 130 (8,519,680), so the engine's
own limit for a 32-bit memory applies, 4 GiB on 64-bit V8 and SpiderMonkey (from knowledge, not measured). Compiling the
example's loop with `n = 1000000` left `pkg`'s memory at 130,547,712 bytes at step 0, against 21,889,024 with
`n = 100000` (`clif-memory-loop1m.log`, `clif-memory-example.log`).

**M3, the clif leg's memory.** `clif-memory.mjs W EX binary as-built 1000000 50000 240` → `clif-memory-example.log`; the
same on `F12` → `clif-memory-fact12.log`, and on the example's loop with `n = 1000000` → `clif-memory-loop1m.log`.
`pkg-clif`'s memory read 8,519,680 bytes before the compile and 8,585,216 once the stepper was built, and 8,585,216 at
every 50,000-step sample to step 1,000,000 of the example (20.0 s) and of the loop (19.3 s), and at the end of
`fact-12`'s whole 493-step run: 0 bytes a step. From reading (`crates/redextape-clif/src/leg.rs:42-72`,
`stepper.rs:46-72`), a `ClifLeg` holds the functions, a cursor whose call stack and value tags follow the program's live
state, and a scout that keeps only its end and step count once it ends, and no per-step history; so it grows only with
the program's own stack and heap, which the input's caps bound (inferred). The stepper alone, with no clone or chunks,
ran 49,948 steps/s over the example's first 1,000,000 steps, where its run had not ended, and 51,738 on the loop.

**M4, the lookahead with the clif leg.** `lookahead.mjs W EX binary tm,rxm,lambda,clif 8` →
`lookahead-example-run1.log`, `-run2.log`; `lookahead.mjs W F12 binary lambda,rxm,tm,clif 8` →
`lookahead-fact12-run1.log`, `-run2.log`; the same two under `CPUQuota=25%` → `lookahead-example-cpu25-run1.log`,
`-run2.log`, `lookahead-fact12-cpu25-run1.log`, `-run2.log`. Eight quarter windows of each leg from step 0, the
allowance a quarter, as §8.1's probe ran them, with the clif leg built from `session.clifInput()` as
`session-worker.ts`'s `recordClif` builds it. Charges and steps a quarter are the same in both runs, and the same as
§8.1's for TM, rxm and λ. After TM's and rxm's eight quarters on the example, `pkg`'s memory read 21,889,024 bytes, as
at `a9ee98b`.

| program, leg | charge a step | steps a quarter | steps/s, full speed | longest chunk, full speed | steps/s, `CPUQuota=25%` | longest chunk, 25 % |
| --- | --- | --- | --- | --- | --- | --- |
| example, TM | 367.6 to 368.3 | 22,777 to 22,823 | 189,695 to 384,064 / 198,023 to 280,070 | 2.8 / 4.1 ms | 25,878 to 77,019 / 46,571 to 102,118 | 86.3 / 92.2 ms |
| example, rxm | 592.9 to 593.0 | 14,147 to 14,150 | 85,832 to 125,252 / 72,717 to 122,960 | 4.6 / 4.7 ms | 17,609 to 28,019 / 19,927 to 28,278 | 93.1 / 90.0 ms |
| example, λ | refused for depth at step 0 (`DepthRefused`), as in §8.1; since #212 declined at compile (§3) | | | | | |
| example, clif | 2,809.6 to 2,820.0 | 2,975 to 2,986 | 24,986 to 32,247 / 20,933 to 32,759 | 14.0 / 19.9 ms | 2,464 to 5,854 / 3,061 to 9,248 | 298.9 / 192.9 ms |
| `fact-12`, λ | 23,271.1 to 24,225.5 | 347 to 361 | 42,057 falling to 2,379 / 43,459 to 2,382, by step 2,835 | 122.3 / 122.8 ms | 3,280 falling to 399 / 3,561 to 590 | 706.8 / 503.5 ms |
| `fact-12`, TM | 437.9 to 445.3 | 18,838 to 19,156 | 250,388 to 340,527 / 293,366 to 366,325 | 1.9 / 2.6 ms | 31,480 to 49,257 / 49,596 to 91,411 | 75.3 / 86.1 ms |
| `fact-12`, rxm | 2,973.9 | its whole run: 182 frames, ended at step 181 | 18,185 / 17,947 | 10.0 / 10.1 ms (one chunk) | 1,934 / 19,624 | 94.1 / 9.3 ms |
| `fact-12`, clif | 2,186.2 | its whole run: 494 frames, ended at step 493 | 21,739 / 23,087 | 15.2 / 13.0 ms (two chunks) | 1,761 / 2,512 | 179.2 / 105.3 ms |

The low mark, half a quarter, in steps: TM about 11,400 (example) and 9,420 to 9,580 (`fact-12`), rxm about 7,070, clif
about 1,490 (example), λ about 175 (`fact-12`). Under `CPUQuota=25%` the clif leg recorded 2,464 and 3,061 steps/s in
its first quarter, and as little as 4,217 in a later quarter of run 1. On `fact-12` the rxm and clif runs end inside
their first fill, at 541,254 and 1,080,000 bytes of charge, under the 4 MiB low mark. §5.3 sets out the delays these
chunks make, beside §8.1's.

**Not measured.** The page's side (structured-clone deserialisation, ring pushes, draws) and the reply's transit, as in
§8.1. The λ frame charge past step 2,835 in a page, which M1's 0.8 MB figure assumes; §8.3's modelled ring reads about
27,870 bytes a frame from step 250,000. A clif program with deep recursion or a large heap. The λ memory past step
1,500,000. Rates on `pkg-nockpt` against `pkg` at equal load. A real rewind and call 26's forgetting were measured at
`240c0e8` (§8.3), the forgetting against a model of the page's ring.

### §8.3 Measurements at `240c0e8` (2026-11-27)

The two probes §7 asks for, taken as PR B's Task 14b at `240c0e8` with `pkg` built from that tree, Node v26.13.1 and
wasm-pack 0.15.0 as in §8.2, `F12` under `binary` to step 1,500,000, sampled every 50,000 steps, each under `flock
~/temp/redextape-heavy.lock` and `systemd-run --user --scope -q -p MemoryMax=3G -p MemorySwapMax=0`, run by the
record's `scripts/pr-b/t14-probes.sh`; the probes are in its `probes/pr-b/` and the logs in `logs/pr-b/`. The load
was 5.8 to 17.5.

**A real rewind.** `lambda-memory-rewind.mjs W W/pkg F12 binary 1500000 50000 1200` → `t14-probe-rewind.log`. Pass 1,
from a compile, grew from 17,039,360 bytes to 578,355,200 (551.6 MiB) at step 1,500,000, first passing 256 MiB at step
766,840 and 512 MiB at step 1,411,121: the bytes and steps of M1 and M2. `rewindLambda()` on that session took 393.8
ms. Pass 2 ran from the rewind on the same session, with nothing freed between, for the same 1,500,000 steps, and grew
0 bytes. So a rewind reuses the memory the dropped checkpoints held, as §8.1's fresh-session stand-in did.

**Call 26's forgetting.** `lambda-memory-forget.mjs W W/pkg F12 binary 1500000 50000 1200` → `t14-probe-forget.log`.
The probe records in `RECORD_CHUNK` chunks and calls `forgetLambdaBefore` after each with the oldest step of a
modelled page ring: each frame is charged `LEG_FRAME_BYTES.lambda`, and the oldest frames are dropped while those
before the newest pass `HISTORY_BYTES`, as `History` evicts on a push during a run. Over 5,860 forgets it held
20,447,232 bytes (19.5 MiB) at step 1,500,000. That is 720,896 bytes, 3.7 %, above `pkg-nockpt`'s 19,726,336 (M1),
against 578,355,200 without forgetting. It grew 3,211,264 bytes by step 50,000, 196,608 between steps 1,000,000 and
1,050,000, and nothing else. From step 250,000 on, the modelled ring held 1,204 frames, 33,555,480 bytes, about 27,870
bytes a frame, which at most 6 checkpoints past step 0's cover. A `lambdaTree` asked at its oldest step, 1,498,797,
answered that step in 88.4 ms. The ring is a model, not a page: the worker forgets below the oldest step of the page's
last `head`, a chunk or more behind the model's, so a page leaves it a checkpoint or more beyond the model's (not
measured).

## §9 The PR split (approved §4)

Both PRs come after step-focus, since both change `step-controls.ts` and `controls.ts`, which it changed; it merged as
#163 (`3953d49`).

**PR A: ↺ to step 0, with a per-leg rewind, on today's recording UI.** Small. *Merged as #165 (`f18ff35`,
2026-11-04); what follows is its part of the split as approved, with `3953d49`'s line references.*

- The six wasm rewind methods and their Rust tests (§5.4, §7).
- The `rewind` request and the `epoch` on frames replies and on `extend`; the worker's `rewind` arm, whose first fill
  records one `HISTORY_BYTES` and stops at `budget` as today's first fill does.
- ↺ is a seek with step 0 kept and a `rewind` without it, except during a recompile or on a copy whose last edit did
  not parse (§6); its name is
  `back to step 0`; the comment at `step-controls.ts:49-50` and the help sentence change with it.
- While a rewind's first frames are on their way the leg's ring is empty: its step line reads `step 0 of 0…`, and ↺
  waits, greyed with its focus kept, as step-focus's ▶ and ⏭ wait. This is the user's ruling on the plan's call P4
  (2026-11-04, §2).
- PR A's `extend` still posts a `result` after every continue of any leg. A later `result` keeps a λ value the leg
  had decided (§11 call 6). An unfinished λ's `N reductions` reports how far that leg's recording has run, and a λ ↺
  records the leg again from step 0, so the next `result` after it shows the rewound recording's count, which is
  lower. This is the plan's call P3, the controller's call carrying out §11 call 6 (2026-11-04). A `result` posted
  while a rewind records a leg keeps that leg's last part, so the readout never shows a count read mid-fill, and an
  rxm copy keeps a decided value against a later `continue`'s `Unfinished` the same way (P3, on Task 2's review).
  Before the generation's first `result` there is no posted part, so a rewind reads the leg's part before its cursor
  goes back, and a `result` posted while that fill records keeps the part the rewind found (P3, the controller's call
  on the fix rounds' re-read, 2026-11-04).
- Browser tests for ↺, and the node test for the epoch.
- *Keep recording*, "history is full", "(oldest kept: step N)" and the ten-continue cap all stay. PR A reverses only
  the ↺ name (§10).

**PR B: hidden recording.** The rest, on all four legs, clif's included: the modes and `head`, `run` and `stop`
(§5.1-§5.3), the compile request's rename, the λ worker's forgetting of the checkpoints the page can no longer use
(core's `LambdaCheckpoints::forget_before`, its wasm `Session` method and their tests, §5.5, §11 call 26), the λ memory
limit of 512 MiB checked in the worker against the leg's mark as a backstop, with no per-tab budget (§5.5, call 27),
links (§5.6), head reporting and `History`'s following (§5.7), the step bar and step line (§4.1, §4.2), the help page
(§4.3), the step-focus waiting rule (§4.4) and the held clif leg (§6), with their tests (§7), as §11's calls 15 to 28
settle them. The clif stepper's memory was measured flat, so PR B gives the clif leg no limit (§5.5, call 16). The
strings it removes, `keep recording`, `history is full` and `oldest kept`, are on 144 lines in 21 test files and the
helper `web/tests/browser/harness.ts` (`git grep -c -F` at `002403b`), the most in `view-strip-narrow.test.ts` (23),
`restart-rewind.test.ts` (17), `readout-history-held.test.ts` (16) and `readout-history-full.test.ts` (15). ⏭'s old
name, `to the newest recorded step`, is on 12 lines in 9 test files.

## §10 What the design reverses

Each of these was a stated bound or decision. Each is reversed by the user's word, which replaces it, except item 4,
whose premise alone changes.

1. **`web/src/transport.ts:149-150`** (the `play` handler's comment, `:146-150`): "The player stops at the frontier, so
   an unwatched run is bounded rather than forever." Replaced by Q6, Q8 and Q-a: ⏵ holds at the frontier while the
   worker records ahead, and plays past the cap while some view shows its leg. An unwatched run is still bounded, by the
   step cap rather than the frontier: a leg no view shows can still be playing, since playback stays with the leg
   (`transport.ts:146-150`), and it stops at the cap as ▶ does (Q-a). A shown leg's bounds are a press of ⏵, ▶, ◀ or ⏭,
   the program's end, a refusal, an rxm cap and the λ memory limit.
2. **`web/src/player.ts:14-15`** (the comment is `:14-16` since PR A): "Play walks recorded frames, stops at the
   recorded frontier, and never asks the worker for more — `▶` at the frontier and *continue* do that, so play cannot
   run away with a cap raise nobody clicked." Replaced by Q6 ("⏵ passes it") and Q8 ("worker streams ahead"): the press
   of ⏵ is the click, and the worker raises the cap by `EXTEND_STEPS` at each hit while ⏵ plays a leg some view shows
   (Q-a). Play still asks the worker for nothing; its `head` reports are what the worker follows.
3. **The shared link's ten-continue cap**, `MAX_LINK_CONTINUES = 10` (`web/src/share-positions.ts:24-25`), "what stops
   a hand-edited link whose position lies past a run that never ends, which would otherwise keep a tab busy
   indefinitely" (6a spec, `docs/superpowers/specs/2026-09-29-plan7-part6a-examples-and-links-design.md:487-488`, row
   16 at `:169`). Replaced by §2's approved "links run to N bounded by the cap": the step cap, never raised by a link,
   is the bound (§5.6).
4. **5d-i §4.4's "no user-facing control"**, said of the memory policy, one knob and one boolean
   (`docs/superpowers/specs/2026-08-11-plan5d-i-session-model-design.md:295-297`): "**No user-facing config.** Three
   modes would triple the wording of *"recording stopped, history is full at step N"* for a switch nobody has evidence
   anyone wants. If a measurement later shows the policies produce experiences worth choosing between, that is when a
   control is justified." `web/src/protocol.ts:149-152` restates it over `DROP_HISTORY_ON_UNFOCUS`: "AND IT STAYS ONE
   BOOLEAN WITH NO USER-FACING CONTROL". The design adds no setting (A1), so its conclusion, no user-facing control,
   stands and only its premise changes (Q-e). The premise changes under Q3 and Q6: under Q3 the wording it weighs is gone, since the UI says nothing about recording, and under Q6 the cap's two
   policies are the user's to choose by gesture, ⏵ past it and ▶ or ⏭ stopping at it, on his word rather than a
   measurement.
5. **The ↺ naming comment, `web/src/step-controls.ts:49-51` at `3953d49`**, which PR A replaced (`:58-61`): "`restart`
   IS `hist.seek(0)`, WHICH CLAMPS TO THE OLDEST RETAINED FRAME — the name says what it does rather than promising a
   step 0 an evicted history no longer holds." with the name `back to the oldest kept step`, kept by Plan 7 part 2 §8
   (`docs/superpowers/specs/2026-09-19-plan7-part2-workspace-shell-design.md:220`). Replaced by Q1: ↺ is "back to step
   0" and re-records when step 0 was dropped. With it go 5a §6's "◀ stops at the oldest retained frame and names its
   step" (5a spec `:407`) and the `(oldest kept: step N)` that names it: ◀ still stops there, and by Q4 the step line
   says ` — earlier steps dropped` without the number. 5a's "you can only go back where you have been" (5a spec `:136`)
   holds for ◀; ↺ is the explicit re-derivation that 5a's table ruled out only when silent.

## §11 Designer's calls

Choices the approved sections leave to the design, each with what it rules out.

1. **The compile request becomes `compile`**, so that `run` is ⏭'s request as §2's approval names it (Q-f). The
   alternative keeps the compile request's `run` and names ⏭'s something else, such as `run-to`.
2. **A per-leg epoch** on `head`, `run`, `stop`, `rewind`, `extend` and the frames replies (§5.2); PR A built it. A
   `rewound` reply with the page holding its reports until it arrives was the alternative; a `head` posted between the ↺
   and that reply would still need an epoch to be told apart.
3. **The first fill is one window, as today, not the high mark** (§5.1). It keeps the λ value decided by today's
   recording and the first fill's time unchanged. A quarter-window first fill would show TM's first frame sooner, since
   λ's and rxm's fills come first (`session-worker.ts:497-501`), and would leave the λ value undecided for a λ run
   between a quarter and one window long.
4. **↺ leaves ⏵ as it is.** §6's approved list names ⏭, ▶ and ◀ as stopping ⏵ and says nothing of ↺; today's ↺ leaves
   playback alone.
5. **`continue` returns the leg to `follow`**, not to the ⏭ run that hit the cap: the head stays where it is and ▶
   steps on. ▶ at a cap stop is the same operation, as it is today, and `canRecordFurther` stays the one gate for both
   (`controls.ts:122-124`), now `!awaitingRun && done === 'capped'`.
6. **The results readout keeps the λ value across a λ rewind**, since a rewind posts no `result` (§5.2).
7. **⏭'s second press stops following at the step shown**, and frames in flight join the lookahead (§6).
8. **The λ limit reads the worker's wasm memory, against a mark taken at the leg's first step** (§5.5), rather than a
   count the Rust side keeps. The page's sum this call first had is gone by call 15.
9. **The marks are fractions of the window in sizer charge, the same for every leg**, rather than step counts per
   leg, so a leg with larger frames keeps the same share of its ring ahead of the head.
10. **Turns favour a refilling leg** (§5.3), so that a λ leg that cannot keep up does not cut TM and rxm to one chunk
    per λ chunk.
11. **One place reports the head**, `head-report.ts`, called from `draw()` (§5.7), rather than each gesture posting
    its own. *As built, 2026-11-27:* `replies.ts` calls the same reporter at once when a frames reply moves a ring's
    oldest step, so a tab in the background, which paints no frame, still lets the λ worker forget (call 26); and, since
    the whole-branch review's fix wave paces a ⏭ run to the head the page last reported (§5.1), `startRun`
    (`sessions.ts`) calls it as a run starts and `replies.ts` after each frames reply of the run, so a run in a
    background tab is not left paused (§5.7). A visible tab can then post more than one `head` for a leg in a frame.
12. **A stop shows where the head meets it.** The lookahead reaches the cap or a refusal before the head does, and
    today's step line names a stop as soon as `done` is set (`controlState`, `controls.ts:126-190`). Shown then, it
    would say that steps the user has not reached are recorded, which Q3 keeps out of the UI.
13. **◀, ▶ and ⏵ during a ⏭ run stop the run first**, as ↺ does (§6). §6's approved list names ⏭ stopping ⏵ and
    not the reverse; ⏵ pressed during a run plays from the step shown.
14. **Moot since #196 (2026-11-24).** This call chose which λ leg stops when the tab's summed memory passes its budget:
    the one whose recording pushes the sum over, not the one that holds the most. A tab now holds one λ leg, and
    call 15 checks its limit in the worker.

The calls below are the controller's, dated 2026-11-24, made when the spec was brought up to date with `002403b`
(§13). They are not the user's rulings.

15. **The λ memory limit is one limit, checked in the worker, against the leg's mark** (§5.5): no `memory` or `mark` on
    frames, no `memory-limit` request, no sum on the page. A tab holds exactly one worker that carries a λ leg
    (`web/src/main.ts:752`, `:810`, `:829`), so Q-d's shared per-tab budget and a limit on that worker stop at the same
    point, and the mark keeps ↺'s recovery. Its figure, left to PR B's measurements, is call 27's. Q-d's answer stands
    as given (§2); this call carries it out with one λ worker. The alternative, kept here for a later reader, was the
    page's sum over one report, ready should a second λ worker come back.
16. **The clif stepper's memory is measured, and limited if it grows without bound** (§5.5). `pkg-clif` is a second wasm
    module in the same worker (`session-worker.ts:140-144`), which the λ limit's reading does not see. PR B's plan
    measures its growth per step and, if it grows without bound, gives the clif leg the same kind of limit. *Outcome,
    2026-11-25*, the controller's, awaiting the user's read: `pkg-clif`'s memory read 8,585,216 bytes at every sample to
    step 1,000,000 of the example and of its loop with `n = 1000000`, and at the end of `fact-12`'s whole run (§8.2,
    M3), so PR B adds no clif limit. A deeply recursive clif program was not measured.
17. **The clif leg's step line reads as λ's**: `step C` until its end is known, then `step C of N` (§4.2), the trade
    Q-c settled against a run ahead at the build. Compile gives it no total (`protocol.ts:541-543`), and a scout with
    `findEnd` (`crates/redextape-clif-wasm/src/lib.rs:49-52`), at the build or in the worker's turns, is unmeasured
    for clif. It has no `of N+` form, since its cap counts loop iterations (`session-worker.ts:378-379`) while its
    steps count instructions; a cap stop reads ` — stopped at the step cap` with `continue`.
18. **Hiding the last clif view stops its leg** (§5.7, §6). The hide drops the leg (`web/src/main.ts:864-871`) and
    clears its `playing`, so the view comes back paused at step 0. Treating the clif leg as always shown was the
    alternative. *As built, 2026-11-27:* this call first said that Q-a's "playing in no view" could not happen to the
    clif leg. It can: a clif view on a Stage tab not selected keeps its leg but does not show it, so a clif leg playing
    there stops at the cap as any unseen leg does. Q-a, the user's answer, outranks this call.
19. **The clif leg streams in the same modes and marks as the others** (§5.1, §5.3). A `clif` request's first fill
    enters `follow`. Its charge per step, refill rate and longest chunk were measured with the other legs' (§8.2, M3,
    M4): 2,809.6 to 2,820.0 bytes a step on the example, 20,933 to 32,759 steps/s and a longest chunk of 19.9 ms at full
    speed; call 28 says what they make of the low mark. The turns rule covers four legs.
20. **A link's clif position gets its `run` on the first `result` that arrives once the stepper exists** (§5.6),
    today's trigger: the stepper is built after the run's first `result` (`session-worker.ts:541-544`). The clif
    pass's own `result`, or the clif epoch's first frames, were the alternatives. *As built, 2026-11-27:* the clif leg
    becomes runnable at the first `result` that finds a frame of its current epoch in its ring, and is then asked on
    any reply, as the other legs are, since a trigger on `result` alone would stall when an earlier leg's run reaches
    its `to` after the clif pass's `result`. "None running" reads every leg's `running`, so a user's ⏭ run on another
    leg holds the link until it stops.
21. **A held clif leg posts no `head`, `run` or `stop`** (§5.2, §6). During the hold the page's ring is the replaced
    recording's under the new recording's epoch (`web/src/sessions.ts:244-249`), so a `head` read from it would name
    a step of the other listing. ⏭ pressed during a hold waits, greyed with its focus kept, and runs once the hold ends
    (§4.4). Reporting a held leg's head as step 0, or letting ⏭ seek within the held ring, were the alternatives.
22. **`History` follows the newest frame only while the leg is in `run`** (⏭, a link's `run`) (§5.7). ▶ waiting at the
    frontier takes exactly one step when it arrives, and ⏵ holding at the frontier advances at its own speed, as §4.1
    says, where today's following (`web/src/history.ts:85`, `:145-151`) would carry either to the end of the next
    chunk. Nothing in code is renamed from the spec; the spec's `follow` mode is not `History`'s following. Keeping
    today's following and rewording §4.1 was the alternative.
23. **The tail is ` — earlier steps dropped` everywhere** (§4.1, §4.2, §10 item 5), with a dash as the stop reasons
    have, since on the TM status line ` · ` would read as a fourth part beside `state · step · width`
    (`web/src/tm-pane.ts:35`). The TM status line reserves the longest form any head position can give, so it does not
    reflow. Letting the line reflow at the oldest kept step was the alternative.
24. **A rewind's line and ↺'s wait** (§4.2, §4.4). While a rewind's first frames are on their way the line reads
    `step 0 of TOTAL …` on TM and rxm and `step 0 …` on λ and clif, and ↺ waits on the rewinding state, greyed with
    its focus kept. For PR B this replaces P4's `step 0 of 0…` (§2), because §4.2's line no longer shows the newest
    recorded step, which P4's `of 0` is (`web/src/controls.ts:155`, `:172`). The user approved the amended spec with
    this call in it ("approved", 2026-11-24/25).
25. **A `result` is posted after the first fills and whenever any leg's recording reaches its end; `continue` posts none
    by itself** (§5.2). The clif leg's value and total reach the page only in a `result` (`PART.clif`,
    `session-worker.ts:236`), as λ's value does. While a leg still records, the readout's λ note and machine rows do not
    mention recording (G2): today they read `recording stopped before the run did — the term is not finished reducing`
    (`web/src/results.ts:24`) and `stopped after N at a cap` (`results.ts:120`). The plan words them. *As built,
    2026-11-27:* a first fill in which a stepper throws posts no `result`, a build's included: one there would promise a
    part for the leg that threw, which has none, and after a clif fill it would hand a link on to a stepper that threw.

The calls below are the controller's, dated 2026-11-25, made on PR B's measurements (§8.2) when they were written into
this spec (§13). They were told to the user, and PR B built them on his "1 one pr" (2026-11-25), given after the plan
carrying them was put to him; his read of them is still to come.

26. **The worker forgets λ checkpoints the page can no longer use** (§5.5). `LambdaCheckpoints` gains
    `forget_before(step)`, which keeps the step-0 checkpoint, since ↺'s rewind reads it, and every checkpoint from the
    last one at or before `step`; the wasm `Session` exposes it; the worker calls it after a λ chunk with the oldest
    step the page's ring still holds. The invariant the plan must keep and test: no checkpoint is dropped that a step in
    the page's ring needs. The page's own report of its ring's oldest kept step, carried on the `head` request (§5.2),
    is the preferred source, since it is the ring's truth and only ever lags in the safe direction; the plan settles the
    mechanism. A `lambda-tree` request for a step before the forgotten floor is not replayed from step 0, which near
    step 1,000,000 would take about five minutes (§8.2, M1); the plan gives it a bounded answer and a test. The reason:
    99.5 % of the λ worker's growth is checkpoint retention, and on `fact-12` the worker held 18.8 MiB at step 1,500,000
    keeping only the step-0 checkpoint, against 551.6 MiB keeping them all (§8.2, M1). So a λ leg plays and runs on as
    the other legs do, and the memory limit is a backstop (call 27). Keeping every checkpoint, which lets the limit stop
    `fact-12`'s λ leg at step 1,411,121 (§8.2, M2), was the alternative.
27. **`LAMBDA_MEMORY_LIMIT` is 512 MiB (536,870,912 bytes)**, a backstop for a λ term whose own size keeps growing
    (§5.5); the mark rule stays as calls 8 and 15 have it. Without call 26's forgetting, `fact-12`'s λ worker passed
    512 MiB at step 1,411,121 after 401.0 s of recording (§8.2, M2): that is what the figure would mean had every
    checkpoint stayed. With the forgetting, the measured example does not reach the limit (measured to step 1,500,000,
    §8.3). No wasm module declares a maximum memory, so the only limit above this one is the engine's own for a 32-bit
    memory, 4 GiB (from knowledge, §8.2).
28. **The low mark's smallest figure is clif's, and where it falls short ⏵ holds** (§5.3). It is about 1,490 steps on
    the example (§8.2, M4), where §5.3 had said that rxm's 7,070 steps was the smallest and covered all four cases. At
    full speed it covers every case measured, the worst needing 1,303 steps. Under `CPUQuota=25%` a case with a clif
    chunk is not covered, needing 1,930 to 6,414 steps, and clif's first quarter recorded 2,464 and 3,061 steps/s, under
    ⏵'s 5,000; there ⏵ on a clif view holds with ` …` until steps arrive, as §4.1 says it does at a frontier. TM's and
    rxm's low marks cover every case measured, so G5 (§1), which names those two legs, holds on these figures. A larger
    mark for clif alone was the alternative; call 9 keeps one fraction for every leg, and no mark keeps ahead a leg that
    records slower than ⏵ plays.

## §12 The user's answers (2026-11-04)

Q-a to Q-d are his answers; Q-e and Q-f were settled in the spec's review, not asked. §2 records Q-a to Q-d with what
was not chosen.

- **Q-a.** "Only while shown": ⏵ passes the cap only while some view shows the leg (§4.1, §5.1, §5.7, §6, §10 item 1).
- **Q-b.** "stop here": ⏭ reads "stop here" while it runs and "to the end" otherwise (§4.1, §4.4).
- **Q-c.** "`step C`": a TM copy shows `step C` until its end is known, with no run ahead at its build (§4.2).
  *Note, 2026-11-24:* no copy is left since #196; see §2.
- **Q-d.** "Per tab, shared": one λ memory budget for the tab's λ workers, its figure measured in PR B (§5.5).
  *Note, 2026-11-24:* one λ worker is left in a tab since #196; see §2.
  *Note, 2026-11-25:* the figure is 512 MiB (§11, call 27); see §2.
- **Q-e.** The design adds no setting, so 5d-i's conclusion stands and only its premise changes (§10, item 4).
- **Q-f.** The compile request is renamed `compile` (§5.2, §11 call 1).

## §13 Amendments, 2026-11-24, 2026-11-25, 2026-11-27, 2026-11-29, 2026-11-30, 2026-12-02 and 2026-12-05

**Why.** PR B was never planned or built, and is planned from this spec. Since its code facts were read, `main` gained
a fourth leg, clif (#189, #190), and lost copies (#196), and PR A merged (#165). The record's
`~/temp/redextape-history-restart-record/drift-pr-b.md` named what had moved, what was moot and what the spec left open;
each reference here was re-read at `002403b` before it changed.

**What changed.**

- Code references in §1 to §7 and §9 to §11 point at `002403b`, except those marked as `a9ee98b`'s or `3953d49`'s (§3's
  cursors' ingredients, §9's PR A paragraph, §10's item 5); §3 says what PR A and #196 changed in what it describes.
- Copies are gone from §1 (A3's `MAX_WARM_BUFFERS`), §3, §4.2, §5.1, §5.4, §5.5, §6 and §7; Q-c and Q-d (§2, §12) carry
  dated notes on what #196 made moot, and §11's call 14 is marked moot.
- §5.5's λ limit is checked in the worker against the leg's mark, with no page-side sum and no `memory-limit` request
  (call 15), and the clif stepper's memory is measured in PR B's plan (call 16).
- The clif leg is named throughout: its step line (call 17), its hide (call 18), its modes, marks and turns (call 19),
  its link position (call 20), its hold (call 21) and its `result` (call 25).
- `History` follows only in `run` (call 22); the tail is ` — earlier steps dropped` and the TM line reserves its
  longest form (call 23); a rewind's line and ↺'s wait (call 24) were put to the user, who approved the amended spec
  with them (2026-11-24/25).
- §9 marks PR A merged and gives PR B's list and the size of its test sweep.

**The goal, in the user's words of 2026-11-24:**

> "I don't like having to press "keep recording" when the history is full. how can we smooth this out? it's ok if we
> overwrite history, history is just to make it so we can go back and forth in the browser faster. wouldn't it be
> better to have a moving window?"

**2026-11-25.** PR B's measurements, taken at `002403b`, were written in as §8.2, and what the controller decided on
them as calls 26 to 28 and call 16's outcome (§11), all told to the user. PR B built calls 26 to 28 on his "1 one pr"
(2026-11-25); his read of them and of call 16's outcome is still to come. Each change, and why:

- §8's earlier figures are §8.1, labelled `a9ee98b`'s. §8.2 gives the new setup and load, M1 to M4's figures with their
  commands and logs, and what was not measured, marking what is inferred.
- §5.5: the worker forgets the λ checkpoints the page can no longer use (call 26), since checkpoint retention was 99.5 %
  of the λ worker's growth on `fact-12`; `LAMBDA_MEMORY_LIMIT` is 512 MiB, a backstop (call 27). Its measured growth and
  its stop are rewritten, since with call 26 the measured example does not reach the limit. Gone with them: the 30 to
  48 MiB per 100,000 steps and the 7 minutes to 512 MiB, which described the growth call 26 removes, and the 428 bytes a
  step overall, which `a9ee98b`'s log bears out from step 50,000 to step 2,300,000 (from step 0 it is 426).
- §5.5 and call 16: `pkg-clif`'s memory stayed at 8,585,216 bytes to step 1,000,000, so PR B adds no clif limit, and §9
  drops the clause that would have added one.
- §5.3: clif's charge and marks replace the sentence that said they were not measured (call 19); §8.2's delays stand
  beside §8.1's; and the smallest low mark is clif's, about 1,490 steps, not rxm's 7,070, with ⏵ holding where it falls
  short (call 28). §1's G5 was checked against §8.2's TM and rxm rows, at full speed and under `CPUQuota=25%`, and
  stands as written.
- To agree with these: the opening paragraphs, the notes on Q-d (§2, §12), §5.2's `head`, §6's λ memory limit, §7's Rust
  and node tests and its probe, §9's PR B paragraph, and §11's calls 15, 16 and 19.

**2026-11-27, as built.** PR B was built, Tasks 1 to 13, a fix task, fix (d) and the whole-branch review's fix wave, to
`0853233`, and what its building settled was written in wherever a passage said otherwise. The SHAs from before the
branch's rebase onto `main`, `0bfca10` (the fix task's last, now `3f29e98`) among them, map through the record's
`rebase-map-pr-b.txt`. Code the changed passages name for the first time is named by file
and function rather than by line, since the branch is rebased onto `main` after this; the line references they keep
are `002403b`'s. Each change, and why:

- §4.1's ⏵ row, §5.1, §5.7, §6 and call 18: "shown" is a view of the leg on the page, so a clif view on a Stage tab
  not selected keeps its leg without showing it, and a clif leg playing there stops at the cap as any unseen leg does.
  Call 18 had said Q-a's case could not happen to the clif leg; Q-a, the user's answer, outranks a designer's call.
- §4.2's tails: ` …` and the link's tail wait until the leg has started, so a leg holding only its build's step 0
  reads no longer than the line its first chunk turns it into, and the line does not shift the page by itself.
- §5.1: a cap hit outside `run`, a first fill included, raises the cap while the leg's latest `head` plays and is
  shown, so ⏵ never holds at a cap with nothing to raise it; `run` never raises it (Q6). Any other cap hit in a first
  fill ends that fill with `done: 'capped'`.
- §5.1, §6 and §7: `record-loop.ts` and its allowance are gone, and the stream engine, `streams.ts`, records every
  leg. §3 and §8 still describe the code they were read from.
- §5.2: frames carry no `running`, which the page holds (plan call P1), and a `clif-listing` with no listing clears it;
  `head` carries `oldest` (plan call P6).
- §5.2, §5.7, §6 and call 11: `replies.ts` reports the head too when a frames reply moves a ring's oldest step, so a
  long λ ⏭ run in a background tab forgets checkpoints as a visible one does, rather than stopping at the memory limit
  with a message that blames the term.
- §5.2 and call 25: a first fill in which a stepper throws posts no `result`.
- §5.3: the turns name the first fills, which come after the refilling legs, since §5.3 serves a refilling leg first;
  the plan's call P2 had put first fills first. And the engine keeps every reply within one window of the newest, so it
  counts the lookahead of a paused head it has been told of. The page's ring never evicts the frame under its head, so a
  head sought far back between two reports, or one inside a reply larger than three quarters of the window, keeps its
  frame. A push evicts behind the head to the window, a forward move only past the window and one race's slack, the high
  mark and the largest frame pushed since the ring was last emptied: one race costs no walk with ◀ off, a second in a
  row is walked back to one slack, and the frames before the newest stay within the window and two slacks; §6's
  "`follow` never drops the head's step" bounds ahead by the high mark plus the head's reply and a frame, where it said
  a quarter of the window.
- §5.1, §5.2, §5.3, §5.7, §6, §7 and call 11: a ⏭ run, a link's too, is paced as `follow` is, pausing at the high mark
  past the head the page last reported and resuming under the low mark, and the page reports its head as a run starts
  and after each frames reply of the run, in a background tab too (the ruling on the whole-branch review's I1). A run
  had recorded without pausing: a page about four times slower than the worker then held a backlog that grew with the
  run, and a stop left it in the ring past a parked head, walked with ◀ off. A stop or a seek back during a run now
  lands within one race's slack. §7 names the cases that pin it.
- §5.6 and the plan's strings, by the same fix wave: a link's notice for a λ run the memory limit stopped short of the
  link's step says the step is past the memory limit, as the step line names that stop, where it said past the end of
  this run; a depth refusal and an rxm or clif full cap still say the latter, as on `main` (the ruling on the fix wave's
  item 13(b)). The results readout's rxm `steps` row, which the plan words, reads `N instructions so far` only for a
  count past the total compile's own run stopped at, so a run compile stopped at a cap reads `stopped after N
  instructions at a cap`, as the TM row does, naming a stack, heap or frames cap once the recording reaches it, where it
  read `so far` beside a count the recording had not reached.
- §4.4: `[continue]` going away hands the focus through the strip's fallback list, ▶ first; the build removed the
  hand-off on `c.waiting` this section named.
- §5.2 and §6: ↺'s seek to a step 0 still kept posts a `stop` during a run (the plan's Task 4 note, C5), where they said
  it posted nothing.
- §5.3: what the ring drops is set out for a push, a forward move and a move back, with a probe of `History`: a
  forward move leaves frames older than the window behind the head, so ↺ during a race then ▶ keeps step 0, and a
  race after a seek back near the oldest step drops the steps before the head, where §5.3 had said the ring keeps
  older frames only from its head on and one race drops no earlier step. The slack's frame is the largest pushed since
  the ring was last emptied. The two-race walk on TM is the range §8.1 and §8.2 measured, 22,778 to 22,824 steps,
  where it said at most 22,801.
- §5.5, §7, §8.1, §8.2 and call 27: Task 14b's probes at `240c0e8`, a real rewind and call 26's forgetting, are §8.3,
  and the passages that said they were not yet measured point at it.
- The opening paragraphs and this entry name the code at `0853233`, and pre-rebase SHAs through the record's map.
- §5.6 and call 20: after the run's first `result` every reply hands a link on, once no leg is `running`; the clif leg
  runs from the first `result` that finds a frame of its epoch; a `clif-listing` with no listing drops the clif
  position with no notice, and §6 gains that `clif-listing`'s bullet.
- §7: the browser cases that read ↺'s wait, clif's included.
- Call 24 was approved with the amended spec. Calls 26 to 28 were built on "1 one pr" and still await the user's read;
  the opening paragraphs, §2's notes and §11's introduction to those calls say so.

**2026-11-29, after the branch's rebase onto `2a7408f`.** Since #212 the λ lowering declines a literal above 2,998 at
compile, so the example's λ leg is declined, where §3's base figures, §8.1 and §8.2 measured it refused for depth at
step 0; each now says both. The branch's SHAs this spec gives from before that rebase, `0853233`, `3f29e98` and
`240c0e8`, map through the record's `rebase-map-pr-b-final.txt`.

**2026-11-30, the user's decision.** A link's notice names a depth refusal and an rxm or clif full cap as the leg's
step line does, where the 2026-11-27 bullet on §5.6 above says they still read past the end of this run: `ShortOf` is
gone, and a clamp's reason is the leg's own `RecordEnd` (§5.6, and the 6a spec's §5.4 amendment of 2026-11-30).

**2026-12-02, in branch `link-notice-wording`, on the asm leg `main` gained after the 2026-11-30 decision
(#224, #227).** An asm full cap names its stop through the same table (§5.6, and the 6a spec's §5.4 amendment of
2026-12-02).

**2026-12-05, the user's decision, in branch `clif-throw-stops-play`.** A dropped stepper stops ⏵ at once: a
`clif-listing` with no listing and an `asm-listing` that cannot run each clear the leg's `playing` with its `running`
and following, where ⏵ had stayed on (§4.1's ⏵ row, §6), and so does a failed `asm-load` for the active target while
the leg holds or has a program, under the same rule. A clif leg that threw played on with every control off, and a
listing chosen next played with no press; an asm leg whose stepper threw kept the player waking on every frame and
reported a playing head. No playing leg is known to meet a failed `asm-load`: the worker keeps a package it has loaded,
and a switch of target stops play as it rewinds the leg.
