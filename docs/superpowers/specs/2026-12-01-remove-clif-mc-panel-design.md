# Remove CLIF's passive machine code panel — design

2026-12-01. Follow-on to the executable `asm` view (`docs/superpowers/specs/2026-11-29-asm-view-design.md`, G7 & D1;
PRs #224 and #227). Written against `main` at `8ef55fc`.

## Intent and why

Now that the top-level executable `asm` view steps Cranelift's emitted x86-64 machine code and lists `arm64`
disassembly, CLIF's passive `machine code` panel duplicates disassembly UI, worker messages, CSS, and tests. Removing
it leaves `asm` as the single home for machine code and returns `ClifPane` to its 4-panel `MachineRow` layout
(`listing`, `values`, `stack`, `heap`).

In the same PR, fix a missed CSS cue in the `⋯` view menu: `highlight current construct` (`.asm-focus`) and
`highlight rip changes` (`.asm-rip-change`) do not show the checked indicator when selected because `style.css` listed
checkbox classes one by one instead of matching `.view-menu button[role="checkbox"][aria-checked="true"]`.

## Goals, non-goals, anti-goals

**Goals:**
- G1. Remove the passive `'code'` panel, its header controls, and the `machine code bytes` checkbox from `ClifPane`
  and `LEG_PANELS.clif`.
- G2. Remove passive-panel-only web plumbing: `machine-code.ts`, `mc-load` / `mc` protocol messages and
  worker/client/reply/transport handlers, `ClifDisplay.{target,syntax,bytes}` and `mcDisplay()`, passive-panel helpers
  in `mc-view.ts`, passive-panel CSS rules and `CUT_TEXT_SELECTORS` entries, passive-panel-only tests, and `help.html`
  passive-panel prose.
- G3. Keep all `asm`-shared infrastructure intact (`loadMc`, `McTarget`/`MC_TARGETS`/`knownTarget`,
  `mcRows`/`mcLine`/`mcFunctionLine`/`mcOffset`, `.mc-offset`/`.mc-bytes`/`.mc-callee`, `clif-loader.ts`,
  `clif-sync.ts`, `clif-intent.ts`, and `pkg-mc-x86-64`/`pkg-mc-arm64`).
- G4. Replace the enumerated checkbox selector list in `style.css` with
  `.view-menu button[role="checkbox"][aria-checked="true"]` so `.asm-focus`, `.asm-rip-change`, and all current and
  future `⋯` menu checkboxes render the checked cue (`font-weight: 600` + leading `--accent` inset bar).

**Non-goals:**
- Removing `machineCode()` from `pkg-mc-x86-64` (shared with `pkg-mc-arm64`, zero size win, used by `mc-package.test.ts`
  and `asm-pane.test.ts`).
- Special migration logic for historical stored `clifDisplay.{target,syntax,bytes}` or `panels.code` fields (the user
  confirmed backward compatibility is not required; `LEG_DISPLAY.clif.parse` reads `layout` and `storedPanels` ignores
  unknown panel names anyway).
- Reformatting `asm` listing output (tracked as a separate PR).

**Anti-goals:**
- Breaking `asm` view rendering, `arm64` disassembly, or `asm` zero-fetch-without-intent guarantees.
- Breaking `cut-text.test.ts` selector-to-stylesheet parity or dropping below `web/vite.config.ts` coverage thresholds.
- Leaving dead `mc-load` / `mc` branches in `session-worker.ts`, `protocol.ts`, or `replies.ts`.

## Approaches considered

1. **Web-only removal + generic checkbox cue selector (chosen).** Removes all passive-panel UI, worker protocol,
   state, CSS, docs, and tests while keeping the shared `mc-view.ts` row formatters, `loadMc`, and `pkg-mc-*`
   packages untouched. Zero Rust/WASM rebuilds and zero snapshot churn.
2. **Also strip `machineCode()` from `pkg-mc-x86-64`.** Rejected: `pkg-mc-arm64` still calls `machineCode()`,
   `machineCodeExecutable` already compiles and formats the exact same `McListing` (so stripping the export saves
   effectively zero bytes), and `mc-package.test.ts` + `asm-pane.test.ts` rely on it.

## Design summary

- **Menu checkbox cue (`web/src/style.css`):** replace `.expand-all`/`.clif-compact`/`.clif-bytes`/`.asm-bytes`
  `[aria-checked="true"]` lines with `.view-menu button[role="checkbox"][aria-checked="true"]` alongside
  `.view-menu-choice[aria-checked="true"]`, verified in `asm-pane.test.ts` for `.asm-bytes`, `.asm-focus`, and
  `.asm-rip-change`.
- **CLIF pane & layout:** `LEG_PANELS.clif = ['listing', 'values', 'stack', 'heap']`; `ClifPane` keeps `PanelStack` +
  `MachineRow` for those 4 panels, drops `#machine`, `clif-bytes`, `machineShown()`, `mcNoticeContent`, and
  `PaneEvents.machineCode`. `CLIF_COPY.retryName` (`'Retry loading clif'`) stays as-is so CLIF and `asm` retry buttons
  remain distinct when side-by-side.
- **State & shared helpers:** `ClifDisplay` becomes `{ readonly layout: 'compact' | 'exact' }`; `mcDisplay()` is
  deleted; `mc-view.ts` retypes `McSyntax = 'att' | 'intel'` and drops `mcTitle`, `MC_COPY`, `McNotice`, `mcNotice`.
- **Worker & protocol:** delete `machine-code.ts`, `mc-load`/`mc` from `protocol.ts`, `session-client.ts`,
  `session-worker.ts` (retaining `loadMc` for `loadAsmAndSay`), `replies.ts`, `share-positions.ts`, `pane-chrome.ts`,
  `transport.ts`, and `main.ts`.
- **CSS, `cut-text`, docs, tests:** remove passive-panel selectors from `style.css` and `cut-text.ts` (keeping
  `.mc-offset`/`.mc-bytes`/`.mc-callee`), update `web/help.html` and doc comments, delete the 14 passive-panel-only
  test files, and update the 6 shared test files.

## Left to the builder

- Exact wording of updated comments in `clif-view.ts`, `llvm-view.ts`, `style.css`, and `crates/redextape-mc/src/lib.rs`
  (staying within `scripts/comment-budget.json`).
- Whether `clif-pane.test.ts`'s retry-name test asserts `CLIF_COPY.retryName` directly on the single CLIF retry button.
