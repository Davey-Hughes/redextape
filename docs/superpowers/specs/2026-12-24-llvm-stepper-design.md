# Stepping the llvm view's own IR

2026-12-24. The llvm view lists the module the LLVM backend builds, and today it draws the rxm run beside it. This design gives the view a run of its own: an interpreter for that LLVM IR, one instruction per step, with values, a call stack and a heap. Written against `main` at `03fe722b`. Decisions marked **(Davey)** were made in the design session of 2026-12-24; those marked **(my call)** were made by the session that wrote this and can be changed on reading.

It reverses two answers in `2026-11-27-llvm-ir-view-design.md` §3: Q2, the view follows the rxm leg, and Q3, the listing alone. That spec listed a stepper as a later piece.

## Intent

The clif and asm views show their level of the compiler running. The llvm view shows a listing that jumps a whole block at a time, because one step is one rxm instruction. Davey wants to watch the LLVM IR itself run, with its values, call stack and heap **(Davey)**.

The module is unoptimised, so every rxm register is a stack slot of the same name (`%r0`, `%a0`, `%rr`). The slots, the call stack and the heap will therefore mostly match the rxm view. What the stepper adds is what happens inside one rxm instruction: the loads, the stores, the overflow checks, the runtime guards and the branches they take.

## Goals

- **G1.** Each step runs one LLVM instruction of the listed module, and the listing marks the line about to run.
- **G2.** The view shows the running function's values, the call stack and the heap at every step.
- **G3.** A run ends as the compiled program's does: the same value, heap, fault or cap.
- **G4.** The line shown and the instruction run come from one value, so they cannot differ.
- **G5.** A function's slot setup is one step by default, with a setting to step through it.
- **G6.** Links to and from other views work as they do today, by rxm instruction.

## Non-goals

- Optimised IR. Only LLVM can make it, and the site ships no LLVM.
- LLVM machine code, or the asm view's disabled `llvm` emitter.
- Running LLVM IR the user writes. The stepper runs only what the writer makes.
- Keeping the llvm view in step with the rxm view.
- A CLI command for the stepper.

## Anti-goals

It fails even if it works if:

- the module's text changes by a character;
- the page fetches `pkg-llvm/`, or records an llvm run, when no llvm view is shown or intended;
- a step in the llvm view moves the rxm view, or the reverse;
- values shift position in the panel from one step to the next because temporaries came or went.

## Approaches

How the stepper gets its instructions. Davey picked A.

| | Approach | Trade-off |
|---|---|---|
| **A** | **The writer builds an instruction value for each line, prints the line from it, and the stepper runs the same value** | Reworks `ll_text.rs`, which other checks depend on. The `.ll` snapshots and the comparison with LLVM's own print catch any change in the text |
| B | The stepper parses the text back | The writer is untouched, but every instruction form is defined twice |
| C | The writer keeps its text code and also emits an instruction beside each line | A smaller change than A, but nothing stops the two drifting apart |

The smaller product, rxm's registers, stack and heap drawn beside the LLVM listing, was offered and turned down **(Davey)**: a whole block would still be one step, and the panels would repeat the rxm view.

## What a step is

One LLVM instruction, with two exceptions:

- **A runtime call is one step** **(Davey)**. Every `rt_*` call is answered at once by `redextape-native-rt`'s `Runtime`, as in the clif view. A call of one of the program's own functions enters that function.
- **A function's setup is one step by default** **(Davey)**. The setup is the `prologue` block: an `alloca` and a `store` per slot, then a branch.

Why the setup is grouped: counted on 2026-12-24 over the 16 example programs' as-built `.ll` snapshots, by a throwaway interpreter, setup is 12% (`sum-to`, 38 of 305 steps) to 39% (`arithmetic`, 9 of 23) of a run, and 30% or more in 10 of the 16. The largest function, `encode.0` in `run-lengths`, has 50 slots, so 101 setup instructions per call.

### Grouping belongs to the view, not the run

The run always records every instruction. Grouping only changes which recorded frames the view's buttons stop on. **(My call, put to Davey, no objection.)**

- With the setting off, a frame that stands inside a `prologue` block past its first instruction is not a stop. ▶ and ◀ move to the next or previous stop, and ⏵ counts the setup as one step at its speed. All other frames are stops.
- The step number counts instructions in both settings, so it jumps across a setup. Changing the setting keeps the place, and a shared link's step means the same in either setting.
- At the newest recorded frame, ▶ on a setup block lands on the first stop after it once that is recorded. It never comes to rest inside the setup. Today `History.awaitStep` owes one frame, so this needs more than that.
- If the oldest frame still kept is inside a setup, ◀ may stop there.
- Two llvm views can share one run, as two clif views do. A press moves the run by the setting of the view it was pressed in, and ⏵ uses the setting of the view that started it.
- A view with the setting off can still be shown a frame inside a setup, from a link or from another view. It marks the whole block as running next and shows the slots made so far. ▶ goes to the end of the setup.

The setting is a check item, *step through setup*, in the view's `⋯` menu, off by default. It is stored per view in the workspace, as the clif view's *compact* is.

## What the view shows

```
llvm                                                     ⋯  ✕
 i13:                                      ; preds = %i12
   %r11.v = load i64, ptr %r11, align 8
   %r12.v = load i64, ptr %r12, align 8
   %ssub = call i64 @llvm.usub.sat.i64(i64 %r11.v, i64 %r12.v)
 ▶ store i64 %ssub, ptr %r0, align 8                 runs next
   br label %i14

 values               call stack            heap
  %r11.v  5            sum_to.0 pc13         (empty)
  %r12.v  1            $main    pc22
  %ssub   4  changed
  ───────
  %a0     5
  %r0     5
  %r1     5
  · %r2   0
 ↺ ◀ ▶ ⏭ ⏵   step 82 of 305
```

(The step number in the sketch is illustrative.)

### Listing

- The text, colours and notices stay as they are.
- **Across a recompile** the view does what clif and asm do: the old listing stays with its run's marks, values, stack and heap until the new run's first frames arrive, and all of it changes together. This replaces today's dimmed listing with *Writing llvm…* in its header, which exists because the listing and the rxm run it drew came separately. **(My call.)**
- *Runs next* marks the one line about to run. When the setup is one step, every line of the `prologue` block is marked and its label carries *runs next*. The listing keeps the marked line, or the block's start, in view.
- At the end, nothing is marked and the listing keeps the line the run stopped on in view, as the clif view does.
- A click on a line links its rxm instruction, and a pin made elsewhere marks the lines of its rxm instructions. Lines with no rxm instruction, the setup among them, link nothing.

### Values

Temporaries on top, slots below **(Davey)**.

- **Temporaries** are named results such as `%r11.v` and `%cmp`. The panel shows those of the running function set since it entered the current rxm instruction, in the order they were set. Entering an `i<pc>` block or `exit` clears them; entering a `cont` or `trap` block, which belong to the same rxm instruction, does not. In all 16 examples a temporary is read only inside the rxm instruction that set it, and an instruction sets at most 6. A test holds the first of these for every program the census builds.
- **Their area keeps a fixed height**, the most rows any function of the program needs, known from the module before it runs. So the slots never move.
- **Parameters** (`%1`, `%2`) are shown in the temporaries' area while the run stands in the setup, the only place they are read. The fixed height counts them. `%0`, the runtime pointer, is never shown. **(My call.)**
- **Slots** follow in the order the setup makes them. While stepping through a setup, a slot's row appears when its `alloca` runs, and shows `—` until its first `store`. **(My call.)**
- **A slot nothing has written since the setup is dimmed** and marked `·`, as an unwritten rxm register is, with a legend: *not written yet*. An argument's slot holds the caller's value, so it is not dimmed.
- **The value the last step wrote** is marked *changed*, slot or temporary.
- **How a value reads.** A word reads as it does in the rxm and clif views, tagged as a number, a list or a box. An `i1` reads `true` or `false`, as LLVM writes one. The pair an overflow intrinsic returns reads `{ 120, false }`. **(My call.)**
- **The result.** Once the run has returned, the temporary `$main`'s `ret` names is marked as the result, and a returned list's cells are lit in the heap, as in the clif view.

At most 64 slots are shown, with *+N more* past that, as the clif view does with its values.

### Call stack and heap

As the clif view's. A frame names its function by its rxm label and shows the pc of the instruction it stands at, or no pc in the setup. Heap cells and boxes name the slots and temporaries that point at them.

### Steps, caps and sharing

- The view has its own step position, history and step bar **(Davey)**.
- The step cap counts loop iterations, as the clif view's does and as compiled code's does.
- The run is recorded only while an llvm view is shown.
- The readout gives the llvm run rows of its own once it has been built, as it does for clif. **(My call.)**
- A shared link carries the llvm position. A link saved before this change carries only an rxm position, and opens the llvm view at its start **(Davey)**.

## How it is built

### Instruction values (`redextape-native`, feature `ll`)

The writer builds, for each instruction line, a value that says what the instruction is and which slots, temporaries, blocks and functions it names, and prints the line from it. `LlModule` keeps its lines and gains the instructions, each tied to its line.

The forms are the ones `ll_text.rs` prints today: `alloca`, `load`, `store`, `br` (both forms), `call` (the program's functions, `Intrinsic::ALL`, `RtFn::ALL`), `icmp`, `zext`, `select`, `extractvalue`, `and`, `sdiv`, `srem` and `ret`. A `match` over them must be exhaustive, so a new form does not compile until the stepper runs it.

The feature must go on building for wasm32 with neither LLVM nor Cranelift.

### The stepper (`redextape-llvm`)

The model is `redextape-clif`: `stepper.rs`, `state.rs` and `leg.rs`. The same public shape serves the page: step, rewind, find the end, status, state cut to a window, value, raise the cap.

- **Arithmetic** is LLVM's on 64-bit words: `uadd.sat` and `usub.sat` saturate, the `with.overflow` intrinsics wrap and set their flag. The writer guards every `sdiv` and `srem`, so a zero divisor or `i64::MIN / -1` reaching one is a bug, and ends the run as *broken* with a message rather than panicking.
- **Tags** travel with words through `store`, `load`, calls and returns, by the rules clif's `Activation::tags` states.
- **Ends** are clif's: ran, faulted, capped or broken. After a fault the run goes on to main's return, as compiled code does. A call refused at a cap does not complete, and raising the cap runs it again.
- **Frame memory.** `caps.mem` bounds the frames that calls push, as in clif. A frame keeps its slots and the temporaries of one rxm instruction, not every temporary of its function, and counts a fixed number of bytes for each. The number must be the same on wasm32 as natively, as clif's `FRAME_BYTES_PER_VALUE` is. Clif stops `measure-box30000` at this cap where compiled code finishes; the llvm stepper should finish it, since its deepest function needs room for 27 slots and a few temporaries rather than all 96 values. **(My call.)**
- **The runtime call code is shared with clif, not copied.** `answer`, `refusal`, `stored_tag` and `answered_tag` in clif's `stepper.rs` say nothing about Cranelift. The builder picks where the one copy lives.

A position in the run is a line of the listing, since each instruction has exactly one line.

### The package (`redextape-llvm-wasm`, `pkg-llvm/`)

It gains a session class beside `llvmIr`, on the pattern of `ClifSession`. No new package, so no new `Dockerfile` line. The pull request reports the package's size before and after. When the view stops using `llvmIr`, it goes.

### The page (`web/`)

`llvm` becomes a leg of its own instead of a view of the rxm leg, loaded and recorded only while shown, as clif and asm are. Its key carries the rxm flags, as its rxm key does today. The panels come from `machine-panels.ts` and the row that lays them out from `machine-row.ts`. The values panel needs one addition, a first group with a fixed height.

`2026-12-18-view-compile-flags-design.md` says an llvm pane draws the rxm run of its flags. After this change it has its own run of the program those flags lower. That spec leaves a bound on the history memory of all live runs to its builder; whatever bound exists by then has to count the llvm runs too.

## Constraints

- Nothing here may change `pkg/` beyond what a new leg's messages need.
- The rules in `AGENTS.md`: palette colours, nothing touching an edge, nothing that appears unprompted shifts the page, plain labels.
- The web work waits for the lanes in the handoff: PR queue rows 8, 11 and 21, and compile flags PR 4.

## Pull requests

1. **The stepper.** Instruction values, the stepper, its state, its tests and the wasm class. Nothing visible changes. Goes to duet, which has no browser.
2. **The view.** The leg, the panels, the setting, share links, the help page and the docs. Built locally, with Davey's trial in Firefox before the pull request opens.

The plan covers the first in full now. The second gets its own plan once the lanes it waits for have merged, since they change how legs are keyed and recorded and edit `llvm-pane.ts` itself.

## Checks

**Pull request 1**

- The `.ll` snapshots and the comparison with LLVM's own print pass with no snapshot changed.
- *Agreement:* the stepper and the JIT end alike, in value, heap, fault text or cap, over the programs clif's `agreement.rs` uses, with no program left out for frame memory. The LLVM tier checks the same against the LLVM JIT. The JIT reports no pc for a fault, so the pc is checked against written expectations, as clif's `a_fault_ends_with_the_pc_of_the_call_that_faulted` does.
- *Caps:* a run stopped at each cap, at each call a cap can refuse, goes on when the cap is raised, as clif's `caps.rs` checks.
- *Census:* over the snapshot corpus and random programs, no run ends as broken, and no temporary is read outside the rxm instruction that set it.
- *Every form is run.* The test programs together run every instruction form, intrinsic and runtime call. No `.ll` snapshot has `and`, `sdiv`, `srem`, `rt_div`, `rt_mod` or `rt_fail`, so these need programs of their own.
- The crate builds for wasm32.

**Pull request 2**

- Stepping llvm leaves the rxm view's step alone, and the reverse.
- With the setting off, ▶, ◀ and ⏵ never rest inside a setup, at the newest recorded frame too. With it on, every instruction is a stop. Changing it keeps the step number.
- The first slot's row stays at the same height across a run's steps.
- A new link restores the llvm step; an old one opens at the start.
- A page with no llvm view fetches no `pkg-llvm/` and records no llvm run.
- Links by rxm instruction work both ways.
- A frame's memory charge covers what a frame keeps, as `frame-cost.test.ts` holds for clif.

## Docs that change with the view

- `web/help.html`: it says the llvm view has no values, stack or heap of its own and that a step is an rxm instruction.
- `docs/architecture.md`: the llvm row of the site table, which says *follows rxm*, and the crate table's line for `redextape-llvm`.
- The view's own words for what a step is (`LLVM_COPY.steps`).
- A roadmap entry with each pull request.

## Left to the builder

- The shape and module of the instruction values, and where the shared runtime call code lives.
- How the step buttons skip frames that are not stops, and how the page's code for views that are not legs is simplified once there are none.
- How the setup's marks and the fixed temporaries' area are drawn, within the rules above and Davey's trial.
- Task order within each pull request.
