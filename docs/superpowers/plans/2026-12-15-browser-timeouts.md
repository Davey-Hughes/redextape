# Browser timeouts implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make three slow Chromium tests reliable on a shared runner without hiding failures.

**Architecture:** Vitest schedules files, so keep the small clif and asm suites with their shared page and Blink fixtures. Split just the expensive rewind case out of the 36-test worker file. Use the existing `browser-timing` project and combined coverage run.

**Tech Stack:** Vitest, Playwright, TypeScript, wasm, Forgejo.

**Spec:** [Browser timeouts](../specs/2026-12-15-browser-timeouts-design.md)

## Global Constraints

- Keep two retries in CI, zero locally, and the existing coverage thresholds.
- Keep the other Chromium files parallel, Firefox discovery intact and all production limits unchanged.
- Run `pnpm` commands from `web/`. Put logs and temporary failure probes in session scratch.

## Review Focus

1. An interrupted clif attempt must not leave the next attempt partway through the run.
2. A short TM cap must not end the first fill or bypass cursor continuity.
3. The third result must come after the TM stop and preserve the entire decided λ leg.
4. The asm stop must be the exact stack cap, not any early exit.
5. Moving a file must neither omit nor double-run any test.

---

### Task 1: Reset clif attempts and isolate the two shared-fixture suites

**Files:** `web/tests/browser/clif-app.test.ts` (step 95 case), `web/tests/browser/asm-oracle.test.ts` (fat-frame case), `web/vite.config.ts` (`TIMING_FILES`).

**Interfaces:** Use `control`, `stepOf`, `until` and the existing serial project. No new app interface.

- [ ] Save `pnpm exec vitest list --filesOnly` before the split. Confirm both files currently run in `browser`.
- [ ] Temporarily throw after step 47 on attempt zero. Run `CI=true pnpm exec vitest run --project browser clif-app.test.ts -t 'steps to step 95'`. Expect the retry to time out waiting for step 1.
- [ ] Reset a partially advanced view with its rewind control and wait for step 0 before stepping. Add both files to `TIMING_FILES`.
- [ ] Repeat the probe in `browser-timing`. Require a passing retry through all 95 steps and the jump to 189. Remove the probe and run the full files with retries off.
- [ ] Measure `taskset -c 0 pnpm exec vitest run --project browser-timing clif-app.test.ts asm-oracle.test.ts --reporter=verbose` on a shared CPU. Verify the safe-depth comparison and `{ kind: 'capped', cap: 'Stack', symbol: 'rt_enter' }`. Only widen an individual CI deadline if measured timings require it. Commit the routing and retry fix.

### Task 2: Bound the rewind case without shortening its first fill

**Files:** `web/tests/browser/{worker.test.ts,worker-watch.ts,worker-rewind-value.test.ts,rewind-session-worker.ts}`, `web/vite.config.ts`.

**Interfaces:** Share the existing `watch`, `compile`, `fill` and their dependencies in `worker-watch.ts`. Allow `watch` to accept a test worker; preserve the default and `capped` paths. Use `compileWithCaps` as in `capped-session-worker.ts`, with a separate 250,000-step cap.

- [ ] In the decided-value case assert `expect(w.fillEnd('tm')?.done).toBeNull()` and, after result three, `expect(w.newest('tm')).toBe(250_000)` with a capped final chunk before that result. Run `pnpm exec vitest run --project browser worker.test.ts -t 'keeps a decided'` and confirm the default run exceeds the new bound.
- [ ] Move only this case to `worker-rewind-value.test.ts`, select its dedicated worker and add the file to `TIMING_FILES`. Keep `LONG_SRC`, staged progress waits, worker teardown, λ fill and value checks and `tmLast + 1`.
- [ ] Run `taskset -c 0 pnpm exec vitest run --project browser --project browser-timing worker.test.ts worker-rewind-value.test.ts --reporter=verbose`. Expect 35 parallel-project cases and one serial case. Verify a 2,000-step cap fails the first-fill precondition, then restore 250,000. Commit the split.

### Task 3: Check the combined gate and document the split

**Files:** `docs/development.md` (web tests), `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` (append).

**Interfaces:** `pnpm test:browser` and `pnpm run test:coverage` retain their current commands.

- [ ] Compare `pnpm exec vitest list --filesOnly` with the baseline. Only the three serial assignments and the new file should differ. Check Firefox with `REDEXTAPE_FIREFOX=1 pnpm exec vitest list --filesOnly --project firefox --project firefox-capture`.
- [ ] Run `pnpm run typecheck`, `pnpm exec biome ci --error-on-warnings` and `CI=true VITEST_MAX_WORKERS=10 pnpm run test:coverage`. Require zero failures, unchanged test count and all thresholds met.
- [ ] Document routing, timings and remaining CI verification. Stage new files before hygiene checks, commit the docs and review the branch diff. Compare attempts and timings with [run 1406](https://forge.daveynet.xyz/davey/redextape/actions/runs/1406) when `450440e2` next runs the branch.
