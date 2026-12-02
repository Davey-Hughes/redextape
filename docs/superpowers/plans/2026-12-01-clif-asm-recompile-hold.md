# Hold `clif` and `asm` Listings Across Recompile Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eliminate the recompile blank/loading flash in `clif` and `asm` panes by holding their previous listing and frames across `compiled` until the new listing and first frame land, matching `rxm`'s one-frame swap.

**Architecture:** Reuse the existing `ClifHold` / `AsmHold` mechanism in `sessions.ts` and `replies.ts` when `compiled` arrives for a generation that will send a replacement `clif-listing` or `asm-listing`, keeping `epoch = 0` to match the worker's new build, preserving `— recompiling` in `legControlState`, and suppressing cross-generation `runningFocus` in `draw.ts`.

**Tech Stack:** TypeScript 7, Vitest 4 (Node + Playwright Chromium & Firefox), Biome.

**Spec:** `docs/superpowers/specs/2026-12-01-clif-asm-recompile-hold-design.md`

## Global Constraints

- Never leave stale `clif` or `asm` listings visible on parse/type error (`no-session`), declined compile (`!statuses.rxm.available` / `!statuses.clif.available` / `!statuses.asm.available`), `worker-error`, `asm-load` failure, or listing error.
- Never leak the previous generation's `clif`/`asm` readout value into the new generation's readout strip (`hold.part` stays `undefined` on recompile holds).
- Preserve `clif?.settled()` / `asm?.settled()` semantics so listing/target switches made while a compile was in flight still bump `epoch` from `0` to `1` and supersede the worker's epoch-0 build.
- Maintain `web/vite.config.ts` coverage thresholds (`lines: 97, functions: 97, branches: 89, statements: 95`) and `scripts/check-comments.mjs` rules.

## Review Focus

1. **`arm64` recompile does not flash step controls or `Loading machine code…`:** When `asm` is showing an `arm64` listing (`executable: false`, `hist.length === 0`) and the user edits source, `compiled` holds the old `arm64` listing until `asm-listing(executable: false)` swaps it directly in one frame. *(Pinned in Task 1 & Task 2.)*
2. **Stale `pc` never highlights wrong lines in the new source:** While `isLegHeld(leg) && leg.gen !== client.gen`, `draw.ts` passes `[]` to `setFocus` rather than looking up the old frame's `pc` in the new `LinkIndex`. *(Pinned in Task 1 & Task 2.)*
3. **Step bar shows `— recompiling`, never `not run` or stale `pending`:** While held across generations, `legControlState` treats the leg as awaiting compile. *(Pinned in Task 1 & Task 2.)*
4. **Declined / broken recompile clears the hold immediately:** Editing source to a syntax error or unlowerable program clears held `clif`/`asm` panes cleanly with no stale listing remaining. *(Pinned in Task 1 & Task 2.)*
5. **Mid-compile listing/target switch still supersedes cleanly:** Switching `as built | optimised` or `x86-64 | arm64` while a recompile is in flight settles after `compiled` and lands on the chosen listing with zero blank frames. *(Pinned in Task 2 via `clif-switch-frames.test.ts`.)*

---

### Task 1: Reuse `ClifHold` / `AsmHold` across `compiled` in `sessions.ts`, `replies.ts`, and `draw.ts` (TDD)

**Files:**
- Modify: `web/src/sessions.ts` (`resetLegs`, `holdClifForRecompile` / `holdAsmForRecompile` or unified helper, `legControlState`)
- Modify: `web/src/replies.ts` (`case 'compiled'`, `setLegPrograms`)
- Modify: `web/src/draw.ts` (`runningFocus` guard for cross-generation held legs)
- Test: `web/tests/node/replies.test.ts` (and `web/tests/node/sessions.test.ts` if `legControlState` is unit-tested there)

**Interfaces:**
- Consumes: `ClifHold`, `AsmHold`, `isLegHeld`, `dropHeld`, `takeHeld`, `popHeld`, `clif?.settled()`, `asm?.settled()`.
- Produces: Recompile-hold support in `resetLegs` / `setLegPrograms` / `legControlState` / `draw.ts` such that `compiled` holds active `clif` and `asm` (`x86-64` and `arm64`) listings until replacement `*-listing` + first `frames` (or `arm64` `asm-listing`) arrive.

- [ ] **Step 1: Write failing unit tests in `web/tests/node/replies.test.ts`**

Add focused cases covering:
1. `compiled` with `statuses.clif.available: true` while `clif` has a listing and frames keeps `entry.programs.clif` and `legs.clif.hist` intact (does not call `setProgram(null)`), sets `legs.clif.epoch = 0` and `legs.clif.clifHold = {}`, stashes incoming `clif-listing` in `clifHold.landing`, and swaps atomically on the first `frames(clif)` chunk.
2. `compiled` with `statuses.asm.available: true` while `asm` has an executable listing and frames keeps `entry.programs.asm` and `legs.asm.hist` intact (`epoch = 0`, `asmHold = {}`), stashes `asm-listing`, and swaps atomically on the first `frames(asm)` chunk.
3. `compiled` with `statuses.rxm.available: true` while `asm` has an `arm64` non-executable listing (and `asm.target() === 'arm64'`) keeps `entry.programs.asm` intact until the new `asm-listing(executable: false)` replaces it directly without calling `setProgram(null)`.
4. `compiled` with `!statuses.clif.available` or `!statuses.asm.available` (or `no-session` / `worker-error`) clears the held program and ring as before.
5. `legControlState` for a leg held across generations (`isLegHeld(leg) && leg.gen !== client.gen`) keeps `— recompiling` and does not surface `not run` or stale `pending`.

- [ ] **Step 2: Run the unit tests to verify RED**

Run: `pnpm --dir web exec vitest run --project node tests/node/replies.test.ts`
Expected: FAIL on the new recompile-hold cases.

- [ ] **Step 3: Implement recompile-hold in `web/src/sessions.ts`, `web/src/replies.ts`, and `web/src/draw.ts`**

1. In `web/src/sessions.ts`:
   - Add an optional `hold?: ReadonlySet<Leg>` parameter to `resetLegs` (or a small `holdLegForRecompile` helper called per held leg): for held legs, preserve `hist`, `done`, and `status`, reset `epoch = 0`, `playing = false`, `running = false`, `delete leg.runAfterHold`, `total = null`, `totalCapped = false`, and set `leg.clifHold = {}` (for `'clif'`) or `leg.asmHold = {}` (for `'asm'`).
   - In `legControlState`, treat `client.awaitingRun || (isLegHeld(leg) && leg.gen !== client.gen)` as awaiting recompile so the step line shows `— recompiling` and suppresses `pending`.
2. In `web/src/replies.ts`:
   - In `case 'compiled'`, compute which legs to hold (`clif` when `reply.statuses.clif.available` and `entry.programs.clif` has `'listing'` and `legs.clif.hist.length > 0`; `asm` when either executable with `reply.statuses.asm.available && legs.asm.hist.length > 0` or non-executable `arm64` with `reply.statuses.rxm.available && asm?.target() === entry.programs.asm.config.target`).
   - Pass the held set to `resetLegs` and skip overwriting/nulling held legs in `setLegPrograms`.
   - Keep `clif?.settled()` and `asm?.settled()` right after `draw()`.
3. In `web/src/draw.ts`:
   - When computing `runningFocus` for a leg, if `isLegHeld(leg) && leg.gen !== client.gen`, treat its focus as empty (`[]` / `null`) so old-generation `pc`s are never resolved in the new `LinkIndex`.

- [ ] **Step 4: Run node tests and typecheck to verify GREEN**

Run:
```bash
pnpm --dir web run typecheck
pnpm --dir web exec biome ci --error-on-warnings
pnpm --dir web run test:node
```
Expected: All exit 0, 0 failures.

- [ ] **Step 5: Commit**

```bash
git add web/src/sessions.ts web/src/replies.ts web/src/draw.ts web/tests/node/
git commit -m "Hold clif and asm listings and frames across recompile"
```

---

### Task 2: Update `clif-switch-frames.test.ts`, add `clif`/`asm` recompile-swap browser tests, and verify full gate

**Files:**
- Modify: `web/tests/browser/clif-switch-frames.test.ts:220-260,345-380`
- Modify: `web/tests/browser/recompile-swap.test.ts` (or create `web/tests/browser/recompile-swap-clif-asm.test.ts` if `recompile-swap.test.ts` is sized for default views; check existing structure first)

**Interfaces:**
- Consumes: Recompile hold from Task 1.
- Produces: End-to-end Chromium & Firefox verification that `clif`, `asm` (`x86-64`), and `asm` (`arm64`) never flash empty/loading/`not run` frames during source edits, while declining/syntax-error edits still clear cleanly.

- [ ] **Step 1: Update `web/tests/browser/clif-switch-frames.test.ts`**

Inspect lines 220–260 and 345–380 of `web/tests/browser/clif-switch-frames.test.ts`. Update the expectations that previously asserted `COMPILE_FRAME` (`rows === 'none' && notice === 'Loading clif…' && line === 'not run'`) after `compiled` so they now assert that the old listing remains held with zero `'Loading clif…'` / `'not run'` frames through `compiled` and mid-compile listing switches until the chosen listing lands.

- [ ] **Step 2: Add browser recompile-swap tests for `clif`, `asm` (`x86-64`), and `asm` (`arm64`)**

Following `web/tests/browser/recompile-swap.test.ts`'s frame-sampling pattern (`requestAnimationFrame` / mutation observer sampling every frame across a source edit), verify:
1. `clif` view: editing a valid program to another valid program produces **zero** frames with `Loading clif…`, empty rows, or `not run`, and swaps cleanly to the new listing.
2. `asm` view (`x86-64`): editing a valid program produces **zero** frames with `Loading machine code…`, empty rows, or `not run`, and swaps cleanly to the new executable listing + registers/stack/heap.
3. `asm` view (`arm64`): editing a valid program produces **zero** frames with `Loading machine code…`, empty rows, or visible step controls flashing back in, and swaps cleanly to the new `arm64` listing.
4. Editing to a syntax error clears the held `clif`/`asm` listings cleanly (no stale listing left behind).

- [ ] **Step 3: Run full static checks, coverage suite, and Firefox verification**

Run:
```bash
pnpm --dir web run typecheck
pnpm --dir web exec biome ci --error-on-warnings
node scripts/check-comments.mjs --base remove-clif-mc-panel
pnpm --dir web run test:coverage
REDEXTAPE_FIREFOX=1 pnpm --dir web exec vitest run --project firefox tests/browser/clif-switch-frames.test.ts tests/browser/clif-switch-hold.test.ts tests/browser/recompile-swap.test.ts tests/browser/asm-app.test.ts tests/browser/asm-switch.test.ts
```
(Add the new browser test file to the Firefox run if created separately.)
Expected: All exit 0; coverage meets or exceeds thresholds (`lines: 97, functions: 97, branches: 89, statements: 95`).

- [ ] **Step 4: Commit**

```bash
git add web/tests/browser/
git commit -m "Verify zero-blink recompile swaps for clif and asm in browser tests"
```
