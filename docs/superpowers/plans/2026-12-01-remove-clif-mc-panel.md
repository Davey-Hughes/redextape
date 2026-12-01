# Remove CLIF's Passive Machine Code Panel Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remove CLIF's passive `machine code` panel and its dead web/worker/test plumbing now that the executable `asm` view has shipped, and fix the missing `⋯` menu checked indicator on `.asm-focus` and `.asm-rip-change`.

**Architecture:** Perform a clean web-only removal in three compiling, independently testable slices: (1) generalize the `⋯` menu checkbox checked-cue selector in `style.css` with a browser regression test; (2) remove the passive `'code'` panel from `ClifPane`, `LEG_PANELS.clif`, `ClifDisplay`, `style.css`, `cut-text.ts`, `main.ts`, `help.html`, and passive-panel UI tests; (3) delete `machine-code.ts`, the `mc-load`/`mc` protocol/worker/client/reply handlers, passive helpers in `mc-view.ts`, and remaining passive-panel worker/unit tests while preserving every piece shared with `asm`.

**Tech Stack:** TypeScript 7, Vite 8, Vitest 4 (Node + Playwright Chromium & Firefox), Biome.

**Spec:** `docs/superpowers/specs/2026-12-01-remove-clif-mc-panel-design.md`

## Global Constraints

- Keep all `asm`-shared pieces untouched: `loadMc` in `session-worker.ts`, `McTarget`/`MC_TARGETS`/`knownTarget` in `protocol.ts`, `mcRows`/`mcLine`/`mcFunctionLine`/`mcOffset` in `mc-view.ts`, `.mc-offset`/`.mc-bytes`/`.mc-callee` in `style.css`, `clif-loader.ts`, `clif-sync.ts`, `clif-intent.ts`, and `pkg-mc-x86-64`/`pkg-mc-arm64`.
- Do not modify `crates/redextape-mc-wasm` or rebuild WASM packages; only update the one stale crate doc sentence in `crates/redextape-mc/src/lib.rs:1` if desired (keeps Rust tests unaffected).
- Maintain `web/vite.config.ts` coverage thresholds (`lines: 97, functions: 97, branches: 89, statements: 95`) and `web/tests/node/cut-text.test.ts` 1:1 selector-to-stylesheet parity.
- Code comments say *why* (never history or measurements; pass `node scripts/check-comments.mjs` and pre-commit hooks).

## Review Focus

1. **Checked cue on all `⋯` menu checkboxes:** `.asm-bytes`, `.asm-focus`, and `.asm-rip-change` (plus `.clif-compact` / `.expand-all`) must all render both heavier `fontWeight` and a leading inset `boxShadow` when `aria-checked="true"`, and clear them when unchecked. *(Pinned in Task 1.)*
2. **`cut-text.ts` ↔ `style.css` ellipsis parity:** Deleting `.panel[data-panel="code"] .panel-name` and `.mc-title` CSS rules without removing them from `CUT_TEXT_SELECTORS` (or vice versa) breaks `cut-text.test.ts`. *(Pinned in Task 2.)*
3. **`AsmPane` CSS classes preserved:** Sweeping `.mc-*` rules in `style.css` must NOT remove `.mc-offset`, `.mc-bytes`, or `.mc-callee`, which `AsmPane` renders. *(Pinned in Task 2 via `asm-pane.test.ts` + `asm-app.test.ts`.)*
4. **`asm` `arm64` & `x86-64` worker loading preserved:** Removing `mc-load`/`mc` handlers from `session-worker.ts` must keep `loadMc` intact for `loadAsmAndSay` and must not regress `asm-fetch*.test.ts` zero-fetch-without-intent guarantees. *(Pinned in Task 3 via `asm-worker.test.ts` + `asm-fetch*.test.ts`.)*
5. **No stale `machine-code` / `mc-load` / `mcDisplay` references left in `web/`:** Exhaustive switches (`replies.ts`, `session-worker.ts`, `share-positions.ts`) and `help.html` gloss assertions (`app-header.test.ts`) must all be clean under `tsc --noEmit`, `biome ci`, and full Vitest coverage. *(Pinned in Task 3.)*

---

### Task 1: Fix `⋯` menu checkbox checked-cue CSS for `.asm-focus` and `.asm-rip-change`

**Files:**
- Modify: `web/src/style.css:1464-1476`
- Test: `web/tests/browser/asm-pane.test.ts:204-237`

**Interfaces:**
- Consumes: `DisplayMenu.addCheck` in `web/src/view-header.ts:402-416` (creates `<button role="checkbox" aria-checked="true|false">`).
- Produces: Generic `.view-menu button[role="checkbox"][aria-checked="true"]` rule in `web/src/style.css` covering every `⋯` menu checkbox (`.expand-all`, `.clif-compact`, `.asm-bytes`, `.asm-focus`, `.asm-rip-change`, and any future checkbox).

- [ ] **Step 1: Add computed-style checked-cue assertions to `web/tests/browser/asm-pane.test.ts`**

In the `⋯` menu toggle test (`web/tests/browser/asm-pane.test.ts:204-237`), capture `weightOff` and verify `boxShadow === 'none'` before clicking `bytes`, `focus`, and `ripChange`. After clicking each toggle to `aria-checked="true"`, assert for all three (`bytes`, `focus`, `ripChange`):
- `Number(getComputedStyle(el).fontWeight)` is greater than `weightOff`
- `getComputedStyle(el).boxShadow` contains `'inset'`

- [ ] **Step 2: Run the test to verify it fails on `.asm-focus` / `.asm-rip-change`**

Run: `pnpm --dir web exec vitest run --project browser tests/browser/asm-pane.test.ts`
Expected: FAIL on `focus` (`fontWeight` not greater than `weightOff` / `boxShadow` does not contain `'inset'`).

- [ ] **Step 3: Generalize the checkbox checked-cue selector in `web/src/style.css:1464-1476`**

Replace lines 1469-1473:
```css
.view-menu-choice[aria-checked="true"],
.view-menu button[role="checkbox"][aria-checked="true"] {
  font-weight: 600;
  box-shadow: inset 2px 0 0 var(--accent);
}
```
Update the comment at lines 1464-1468 to describe menu choices and menu checkboxes generically (removing the stale enumeration of `.expand-all` / `.clif-compact` / `.clif-bytes`).

- [ ] **Step 4: Run `asm-pane.test.ts`, `lambda-display.test.ts`, and `clif-pane.test.ts` to verify pass**

Run: `pnpm --dir web exec vitest run --project browser tests/browser/asm-pane.test.ts tests/browser/lambda-display.test.ts tests/browser/clif-pane.test.ts`
Expected: PASS (all tests green).

- [ ] **Step 5: Commit**

```bash
git add web/src/style.css web/tests/browser/asm-pane.test.ts
git commit -m "Style all view-menu checkboxes when checked"
```

---

### Task 2: Remove passive `machine code` panel from `ClifPane`, layout, CSS, `main.ts`, `help.html`, and UI tests

**Files:**
- Modify: `web/src/clif-pane.ts` (remove `TARGET_WORDS`, `'code'` panel, `clif-bytes` check, `#machine` listing/header/intent/tail/drawing/notice/retry, `machineShown`, `#target`, `mcNoticeContent`, and unused imports; keep `PanelStack` + `MachineRow` for `listing | values | stack | heap`)
- Modify: `web/src/panes.ts:25` (`LEG_PANELS.clif = ['listing', 'values', 'stack', 'heap']`)
- Modify: `web/src/workspace.ts:90-106,179-197` (drop `target?`/`syntax?`/`bytes?` from `ClifDisplay`, delete `mcDisplay()`, simplify `LEG_DISPLAY.clif.parse` to validate and return `{ layout }`, drop unused `knownTarget`/`McTarget` imports if no longer used there)
- Modify: `web/src/mc-view.ts:11,14` (retype `McSyntax` to `'att' | 'intel'` and remove unused `ClifDisplay` import so `tsc` stays green)
- Modify: `web/src/pane-chrome.ts:3,91` and `web/src/transport.ts:50,155` (remove `PaneEvents.machineCode` and forwarding)
- Modify: `web/src/main.ts:42,86,750-754,997,1916-1919,2350` (remove `MachineCode` instantiation, `machineCode` transport/reply wiring, and `machineCode.switching(...)`)
- Modify: `web/src/style.css:2933,2950,3099,3110-3195` (remove passive-panel rules `.clif-pane > .panel[data-panel="code"]...`, `.mc-title`/`.mc-head`/`.mc-tail`, `.clif-row.is-current`, `.mc-notice`; **keep** `.mc-offset`, `.mc-bytes`, `.mc-callee` at 3094-3109 and update line 3099's comment to reference `asm-pane.ts`)
- Modify: `web/src/cut-text.ts:17-18` (remove `'.panel[data-panel="code"] .panel-name'` and `'.mc-title'`)
- Modify: `web/help.html:64-68` (remove passive machine-code panel sentences in the `clif` gloss and end-of-run note)
- Delete (11 UI/app passive-panel browser tests):
  - `web/tests/browser/mc-app-failed.test.ts`
  - `web/tests/browser/mc-fetch.test.ts`
  - `web/tests/browser/mc-fetch-focus.test.ts`
  - `web/tests/browser/mc-fetch-rest.test.ts`
  - `web/tests/browser/mc-fetch-stored.test.ts`
  - `web/tests/browser/mc-fetch-toggle.test.ts`
  - `web/tests/browser/mc-frames.test.ts`
  - `web/tests/browser/mc-layout-stored.test.ts`
  - `web/tests/browser/mc-link.test.ts`
  - `web/tests/browser/mc-pane.test.ts`
  - `web/tests/browser/mc-panel-layout.test.ts`
- Modify tests:
  - `web/tests/browser/asm-fetch.test.ts:8,11-12,111-132` (remove `mc-fixture` import and the passive-panel test case; keep tests 1-3)
  - `web/tests/browser/clif-pane.test.ts:107-138` (simplify to verify `button.clif-retry` has `computeAccessibleName === 'Retry loading clif'` and matching `title`, with no `machineCode` mock)
  - `web/tests/browser/result-list.test.ts:30,38,503-544` (remove `mc-fixture` import and passive-panel test case)
  - `web/tests/browser/machine-views.ts:272,284-297` (remove `codeUnder` helper and update `underBoundaries` comment)
  - `web/tests/node/app-header.test.ts:64-72,106-107` (update expected `help.html` gloss check to match updated `help.html`)
  - `web/tests/node/mc-view.test.ts:110-141` (remove `mcDisplay` and `LEG_DISPLAY.clif` mc-field cases; keep `mcRows`/`mcLine`/`mcFunctionLine`/`mcOffset` tests)

**Interfaces:**
- Consumes: `LEG_PANELS` (`web/src/panes.ts`), `ClifDisplay` (`web/src/workspace.ts`), `PaneEvents` (`web/src/pane-chrome.ts`), `McSyntax` (`web/src/mc-view.ts`).
- Produces: `ClifPane` with 4 panels (`listing`, `values`, `stack`, `heap`) and zero references to `MachineCode` or `mc-view.ts`; `ClifDisplay = { readonly layout: 'compact' | 'exact' }`; `McSyntax = 'att' | 'intel'`.

- [ ] **Step 1: Remove `'code'` panel and machine-code state from `clif-pane.ts`, `panes.ts`, `workspace.ts`, `mc-view.ts`, `pane-chrome.ts`, `transport.ts`, and `main.ts`**

Edit each file per the **Files** list above. In `clif-pane.ts`, keep `PanelStack` + `MachineRow` (`listing`, `values`, `stack`, `heap`), `clif-compact` menu toggle, `CLIF_COPY.retryName`, and `ListingPanel` highlighting/linking untouched. In `workspace.ts`, `LEG_DISPLAY.clif.parse` validates `layout === 'compact' || layout === 'exact'` and returns `{ layout }`.

- [ ] **Step 2: Clean passive-panel rules from `style.css`, `cut-text.ts`, and `help.html`**

Remove only the passive-panel CSS rules (`style.css:2933,2950,3110-3195`) while keeping `.mc-offset`, `.mc-bytes`, `.mc-callee` (`3094-3109`), remove the two passive-panel selectors from `CUT_TEXT_SELECTORS` in `cut-text.ts`, and update `web/help.html:64-68`.

- [ ] **Step 3: Delete the 11 UI/app `mc-*.test.ts` files and update the 6 shared test files**

Delete the 11 files listed above (`git rm`) and update `asm-fetch.test.ts`, `clif-pane.test.ts`, `result-list.test.ts`, `machine-views.ts`, `app-header.test.ts`, and `mc-view.test.ts`.

- [ ] **Step 4: Run typecheck, biome, node tests, and affected browser tests**

Run:
```bash
pnpm --dir web run typecheck
pnpm --dir web exec biome ci --error-on-warnings
pnpm --dir web run test:node
pnpm --dir web exec vitest run --project browser tests/browser/clif-pane.test.ts tests/browser/asm-pane.test.ts tests/browser/asm-fetch.test.ts tests/browser/asm-app.test.ts tests/browser/result-list.test.ts tests/browser/stored-panels-restore.test.ts
```
Expected: All commands exit 0 with 0 failures (including `cut-text.test.ts`, `app-header.test.ts`, `mc-view.test.ts`, and `asm-pane.test.ts`).

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "Remove passive machine code panel from ClifPane and app UI"
```

---

### Task 3: Remove dead `machine-code.ts`, `mc-load`/`mc` worker/protocol plumbing, passive `mc-view.ts` helpers, and verify full gate

**Files:**
- Delete: `web/src/machine-code.ts`
- Delete: `web/tests/node/machine-code.test.ts`
- Delete: `web/tests/browser/mc-worker.test.ts`
- Delete: `web/tests/browser/mc-fixture.ts`
- Modify: `web/src/mc-view.ts` (update file doc to describe `asm` listing rows; remove `McAnswer` import, `mcTitle`, `MC_COPY`, `McNotice`, `mcNotice`, and unused imports `ClifCompiled`/`ClifLoad`/`Listing`/`McTarget`; keep `McSyntax`, `McRows`, `mcRows`, `mcOffset`, `McLine`, `mcLine`, `mcFunctionLine`)
- Modify: `web/src/protocol.ts:602,608,868,874-882` (remove `mc-load` and `mc` variants from `RunRequest` and `RunReply`; keep `McTarget`, `MC_TARGETS`, `knownTarget`)
- Modify: `web/src/session-client.ts:31,194-205` (remove `mc-load` check and `mcLoad()` / `machineCode()`)
- Modify: `web/src/session-worker.ts:179-194,240-286,822,824,1081-1086` (remove `mcIn`, `loadMcAndSay`, `mcTaken`, `onMc`, `nothing`, `answerMc`, `mcBefore` wait in `onClif`, and `'mc-load'`/`'mc'` switch cases; **keep** `loadMc` at 165-176)
- Modify: `web/src/replies.ts:116-120,144,417,500-508` (remove `deps.mc`, `mc?.compiled(reply.gen)`, and `'mc-load'`/`'mc'` cases)
- Modify: `web/src/share-positions.ts:163` (remove `reply.kind === 'mc-load'`)
- Modify: `web/tests/node/mc-view.test.ts` (remove `mcTitle`, `mcNotice`, `MC_COPY` cases and unused imports; keep `mcRows`/`mcLine`/`mcFunctionLine`/`mcOffset` cases)
- Modify doc comments: `web/src/clif-view.ts:225`, `web/src/llvm-view.ts:3`, `crates/redextape-mc/src/lib.rs:1`, `docs/architecture.md:138-140`

**Interfaces:**
- Consumes: `loadMc` in `web/src/session-worker.ts` (still called by `loadAsmAndSay`), `mcRows`/`mcLine`/`mcFunctionLine`/`mcOffset` in `web/src/mc-view.ts` (still called by `asm-pane.ts` and `asm-view.ts`).
- Produces: Clean `RunRequest`/`RunReply` with no `mc-load`/`mc` variants; lean `mc-view.ts` serving `asm` alone.

- [ ] **Step 1: Delete `machine-code.ts` and the 3 remaining passive-panel test/fixture files, and strip `mc-load`/`mc` plumbing**

Delete `web/src/machine-code.ts`, `web/tests/node/machine-code.test.ts`, `web/tests/browser/mc-worker.test.ts`, and `web/tests/browser/mc-fixture.ts`. Edit `mc-view.ts`, `protocol.ts`, `session-client.ts`, `session-worker.ts`, `replies.ts`, `share-positions.ts`, `mc-view.test.ts`, and the minor doc comments listed in **Files**.

- [ ] **Step 2: Verify zero stray references remain**

Run:
```bash
git grep -n "mc-load\|mcDisplay\|mcNotice\|mcTitle\|MC_COPY\|machine-code\.ts\|mc-fixture" web/
```
Expected: No output (exit 1).

- [ ] **Step 3: Run static checks, comment guard, build, and full web test + coverage gate**

Run:
```bash
pnpm --dir web run typecheck
pnpm --dir web exec biome ci --error-on-warnings
node scripts/check-comments.mjs --base origin/main
pnpm --dir web run build:app
pnpm --dir web run test:coverage
```
Expected: All exit 0; coverage meets or exceeds thresholds (`lines: 97, functions: 97, branches: 89, statements: 95`).

- [ ] **Step 4: Run Firefox verification on `asm-*` and `clif-*` browser suites**

Run:
```bash
REDEXTAPE_FIREFOX=1 pnpm --dir web exec vitest run --project firefox tests/browser/asm-pane.test.ts tests/browser/asm-fetch.test.ts tests/browser/asm-worker.test.ts tests/browser/asm-app.test.ts tests/browser/clif-pane.test.ts tests/browser/clif-app.test.ts
```
Expected: All tests pass in Firefox.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "Remove unused mc worker protocol and passive mc-view helpers"
```
