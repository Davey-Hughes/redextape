# Frontend size implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reduce cold transfers and duplicate pane setup with the same user-visible behaviour.

**Architecture:** Share the three machine layouts and keep the font and tree-sitter runtime separately cacheable. Let the image build produce compressed representations alongside Vite's outputs.

**Tech Stack:** TypeScript, Vite, FontTools, Node zlib, nginx, Vitest and Playwright.

**Spec:** [Smaller downloads for redextape](../specs/2026-12-29-frontend-size-design.md)

## Global Constraints

Keep wasm binaries, exports, stack settings, compilation flags and the inlining test unchanged.
Keep editor imports synchronous, all three source languages available and optional backends on demand.
Run web commands from `web/`. Use the same release packages for the before and after comparison.

## Review Focus

- Resizing a restored layout retains closed panels, sizes and focus.
- Switching asm targets keeps the listing usable.
- Narrow headers and the warning sign retain their glyph advances.
- A client declining gzip receives the original bytes and a cache can distinguish both representations.
- A failed tree-sitter runtime load produces one notice and leaves editing available.

---

### Task 1: Machine panes

**Files and interfaces:** `web/src/machine-view-chrome.ts` supplies a protected layout helper for `rxm-pane.ts`, `clif-pane.ts` and `asm-pane.ts` in the same directory. It takes the host, kind, listing and values panels, saved open flags and shares, and `PaneEvents`. It returns the body, row, stack and heap panels and `PanelStack`.

- [ ] Run `pnpm exec vitest run --project browser tests/browser/{machine-row-app,machine-panel-headers,asm-pane,clif-pane}.test.ts` as a characterization check, including resize and target changes.
- [ ] Extract the setup, retaining mount before follow, 18 rem for rxm, 14.75 rem for clif and asm, and two listing shares.
- [ ] Rerun the same tests and typecheck. Commit the refactor if green.

### Task 2: STIX glyphs

**Files and interfaces:** `web/scripts/subset-stix.py` produces `web/src/stix-symbols.woff2` from the installed font. `web/src/fonts.css` references it with `?no-inline`. `web/scripts/licences.ts` retains the source package in `importedPackages(): string[]`.

- [ ] In `web/tests/node/licenses.test.ts` check that the CSS selects a separate subset under 10 KiB and `expect(importedPackages()).toContain('@fontsource/stix-two-math')`. Run `pnpm exec vitest run --project node tests/node/licenses.test.ts` and confirm the subset check fails.
- [ ] Generate just `→↗▾◐⚠` with hinting, preserving `size-adjust: 83%`. Keep the licence text and generation instructions in `docs/development.md` or the generator's usage notes.
- [ ] Repeat the Node check, run `scripts/check-licences.sh` at the root and run browser `fonts`, `edge-spacing`, `view-toggles-first-paint` and `tm-view-narrow` cases. Compare the two fonts in Chromium and Firefox and commit.

### Task 3: Gzip

**Files and interfaces:** `web/scripts/precompress.ts` takes the output directory and writes `.gz` siblings. `Dockerfile` calls it after `build:app`; `deploy/nginx.conf` negotiates representations. Describe the image in `docs/development.md`.

- [ ] In `web/tests/node/precompress.test.ts` test nested wasm, JS, CSS, HTML, JSON and SVG files with `expect(gunzipSync(compressed)).toEqual(original)`, unmodified originals, skipped WOFF2 and a repeat run without `.gz.gz`. Confirm the test fails before implementing.
- [ ] Use Node zlib level 9; enable `gzip_static` and `gzip_vary` and keep the current fallback. Rerun `pnpm exec vitest run --project node tests/node/precompress.test.ts` and commit.
- [ ] Build and start the image. Check gzip, identity, MIME, `Vary`, cache headers, missing asset 404 and the health check.

### Task 4: JavaScript and combined checks

**Files and interfaces:** `web/vite.config.ts` groups the `web-tree-sitter` JS runtime in `build.rolldownOptions.output.codeSplitting.groups`. Keep the original static imports and wasm URLs.

- [ ] Record the unsplit `pnpm run build:app` entry and all JS sizes. Check that the direct eval calls are in the main entry.
- [ ] Add the group, rebuild and confirm the calls are confined to the separate runtime, with smaller combined JS. Run `colour` under both Vitest projects and `grammar-differential` under browser. Test the production page with all three grammars and a blocked runtime request.
- [ ] Run `pnpm run typecheck`, Biome and the scoped checks. Count nginx response bodies for a fresh default page, verify the wasm files against the baseline, and report optional assets separately. Record the result in `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`. Commit and review the whole branch.
