# Hold `clif` and `asm` listings across recompile — design

2026-12-01. Follow-on to PR #232 (`remove-clif-mc-panel`). Written against `remove-clif-mc-panel` at `a570df9`.

## Intent and why

When the user edits source code, `λ`, `rxm`, and `tm` swap atomically from the previous program to step 0 of the new
program in one animation frame because their programs and step-0 frames ride inside the `compiled` reply. `clif` and
`asm` are built asynchronously after `compiled` (`clif-listing` → `frames`, `asm-listing` → `frames`), yet
`replies.ts`'s `compiled` arm unconditionally clears their rings and calls `setProgram(null)` — flashing
`'Loading clif…'` / `'Loading machine code…'`, empty panels, `'not run'`, and (on `arm64`) briefly re-showing the
step controls before the replacement listing lands.

`ClifHold` and `AsmHold` already hold the previous listing and frames cleanly across `as built | optimised` switches.
Reusing that same hold mechanism across `compiled` eliminates the blink for both `clif` and `asm`.

## Goals, non-goals, anti-goals

**Goals:**
- G1. When `compiled` arrives while `clif` or `asm` is already displaying a listing and the new compile will produce a
  replacement (`clif`: `statuses.clif.available`; `asm` x86-64: `statuses.asm.available`; `asm` arm64:
  `statuses.rxm.available` with `arm64` still selected), hold the previous listing and frames on screen until the
  replacement listing + first frame chunk arrive (or `asm-listing(executable: false)` arrives for `arm64`).
- G2. While held across a generation boundary (`isLegHeld(leg) && leg.gen !== client.gen`), keep `— recompiling` on
  the leg's step line (never flashing `'not run'` or applying the new compile's `pending` notice to old frames) and
  suppress cross-generation `runningFocus` against the new `LinkIndex`.
- G3. On declined compiles, `no-session`, `worker-error`, `asm-load` failure, or listing error/decline, drop the hold
  and display the error/decline cleanly without stale listings lingering.
- G4. Pin zero-blink recompile swaps for `clif` and `asm` (`x86-64` and `arm64`) with unit tests (`replies.test.ts`)
  and browser tests (`recompile-swap.test.ts` and updated `clif-switch-frames.test.ts`).

**Non-goals:**
- Changing worker build ordering (`clif` and `asm` still compile asynchronously after `compiled` / `result`).
- Mixing the old program's `clif`/`asm` readout value into the new generation's readout strip.

**Anti-goals:**
- Leaving stale listings visible after a parse error, type error, decline, or worker error.
- Highlighting wrong source constructs via old-generation `pc`s looked up in the new compile's `LinkIndex`.
- Breaking mid-compile listing/target switches (`clif.settled()` / `asm.settled()`).

## Approaches considered

1. **Reuse `ClifHold` / `AsmHold` across `compiled` (chosen).** Minimal change in `sessions.ts`, `replies.ts`, and
   `draw.ts`: reuses the proven hold-and-atomic-swap path already exercised by listing switches, with `epoch = 0` to
   match the worker's new-generation build and explicit cross-generation guards for `legControlState` and `draw.ts`.
2. **Block `compiled` in the worker until `clif` and `asm` finish building.** Rejected: delays `λ`/`rxm`/`tm`
   feedback while Cranelift / Blink initialize and violates the worker's lazy-build design.

## Design summary

- **`web/src/sessions.ts`:** Add a recompile-hold path (or skip-set on `resetLegs` + `holdForRecompile(leg, kind)`)
  that preserves `hist`, `done`, and `status`, resets `epoch = 0`, `playing = false`, `running = false`,
  `runAfterHold`, `total = null`, `totalCapped = false`, and installs a fresh `clifHold = {}` / `asmHold = {}` (no
  `part`, `landing: undefined`). In `legControlState`, treat `isLegHeld(leg) && leg.gen !== client.gen` as awaiting
  compile (`— recompiling`, suppressing `leg.pending`).
- **`web/src/replies.ts`:** In `case 'compiled'`, determine `holdClif` and `holdAsm` (handling both executable x86-64
  and non-executable `arm64`), skip clearing held legs in `resetLegs` and `setLegPrograms`, and leave `clif?.settled()`
  / `asm?.settled()` afterward so any pending user switch supersedes epoch 0 cleanly.
- **`web/src/draw.ts`:** Skip computing/applying `runningFocus` for a leg when `isLegHeld(leg) && leg.gen !== client.gen`
  (pass `[]` to `setFocus`) so stale `pc`s are never resolved against the new `LinkIndex`.
- **Tests:** Add unit coverage in `web/tests/node/replies.test.ts`, update `web/tests/browser/clif-switch-frames.test.ts`
  (removing old `COMPILE_FRAME` blanking expectations), and extend `web/tests/browser/recompile-swap.test.ts` (or a
  dedicated sibling test) to verify zero blank/notice/`not run` frames for `clif`, `asm` x86-64, and `asm` arm64.
