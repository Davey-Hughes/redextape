# Isolate slow Chromium tests on shared runners

## Evidence and goal

Of the 39 completed `web` jobs examined on 2026-12-15 (last attempts, CI run IDs
5286–5713), all 11 on `450440e2` failed and all 28 on `4360ddec` passed.
The clif stepping case failed in all 11, the worker rewind and asm recursion
cases in 10 each. The four files in `browser-timing` passed throughout.
The logs show a runner difference, but do not separate hardware speed from
competing load.

Reduce false failures while keeping the same behavioural checks and one
coverage gate. A stalled worker or a wrong step must still fail.

## Approaches

- **Targeted isolation and clean retries (chosen).** Run the affected tests
  after the parallel tabs close. This adds serial work, but avoids slowing
  every browser file and gives the expensive cases a quieter run.
- **Lower concurrency for the whole job.** Simpler, but lengthens unrelated
  work and cannot reset a partially stepped clif view. Extra retries alone
  would repeat the same failure: in [run 1406](https://forge.daveynet.xyz/davey/redextape/actions/runs/1406),
  the first attempt hit 60 seconds and both retries waited for step 1.

## Changes and checks

Use `TIMING_FILES` in `web/vite.config.ts` to run the clif stepping, worker
rewind and asm fat-frame cases once each in `browser-timing`. Prefer moving
the cases over serializing unrelated tests where fixtures allow. Keep the
existing two CI retries, zero local retries and coverage thresholds.

1. Start each clif attempt at step 0. Check all 95 advances, the displayed
   state and the jump to the end. Force a first-attempt failure partway
   through stepping to verify the retry.
2. Shorten the worker's TM run only if it still records beyond its first
   fill, resumes at the next step and posts the result that proves the
   decided λ value survived rewind. Keep the per-stage progress checks.
3. Preserve the asm stack-depth comparison and exact stop. Use measured
   timings to decide whether an individual CI timeout needs more headroom.

Check project discovery for omissions and duplicates, run the affected
tests under CPU contention and run the combined coverage command. Compare
first-attempt timings and retries on `450440e2` when CI next assigns it
`web`; a pass on the faster runner alone cannot establish the improvement.
