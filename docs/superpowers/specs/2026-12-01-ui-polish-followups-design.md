# UI polish follow-ups: header spacing, permanent `follow` toggle, and `rxm` syntax highlighting — design

2026-12-01. Addresses three UI polish follow-ups on `main` (`ff9c0c0`), including the two items tracked in `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` (lines 2016–2022).

## Intent and why

Three visual and ergonomic roughness points remain across the workspace views:

1. **Double vertical gap under `.view-header`:** `.view-header` sets `margin-bottom: var(--space-2)` (8px) and `.panel` sets `margin-block-start: var(--space-2)` (8px). Because every `.pane` and `.{rxm,clif,asm}-pane` wrapper is a flex column, margins do not collapse, leaving 16px of empty vertical space above the first panel in Source (`outline`) and `rxm`/`clif`/`asm` (`listing`), while TM and λ already sit at 8px.
2. **Pop-in `follow` buttons:** Currently six surfaces (`rxm`/`clif`/`asm` listings, TM rules table, TM state diagram, and λ term body) hide their `follow current …` / `follow redex` button while following and pop it into the header when scrolled away. Pop-in shifts header actions on scroll, hides whether following is currently engaged, and gives no way to pause following before stepping.
3. **Monochrome `rxm` listing:** After PR #233 brought `--tok-*` palette syntax colouring to `asm`, `rxm` still renders monochrome bold mnemonics and plain operand text, making registers, immediates, and jump labels harder to scan.

## Goals, non-goals, anti-goals

**Goals:**
- G1. **Uniform 8px (`--space-2`) gap under `.view-header`:** Eliminate the non-collapsing double margin above the first `.panel` in Source, `rxm`, `clif`, and `asm` without shifting TM or λ.
- G2. **Permanent two-way `follow` toggle across all 6 followed surfaces:** Show a compact `follow` toggle (`aria-pressed="true" | "false"`) permanently in `rxm`, `clif`, `asm`, TM rules, TM state diagram, and λ. Highlighted when engaged; clicking while active unfollows (`detach()`); clicking while inactive re-attaches (`attach()`) immediately; manual scrolling/keys continue to auto-detach; disabled with a tooltip reason where following cannot apply.
- G3. **Theme-aware `--tok-*` syntax highlighting in `rxm`:** Tokenise `rxm` instructions and label rows on the web side using the exact same `--tok-*` palette tokens as `asm` (`--tok-keyword`, `--tok-operator`, `--tok-nat`, `--tok-punct`, `--tok-ident`, `--fg-dim`), preserving lossless `textContent` and `cut-text` hover tooltips.

**Non-goals:**
- Changing Rust/WASM wire schemas (`RxmProgram`) or `crates/redextape-core`.
- Highlighting `.program-text` inside TM's state-diagram nodes (separate from `RxmPane`).
- Persisting follow state in URLs or `localStorage`.

**Anti-goals:**
- Colour literals outside `palettes.ts` / `style.css` fallbacks (`scripts/check-colours.sh`).
- Colour-only active state (must include a non-colour cue matching existing toggles, plus `forced-colors` support).
- Breaking `controls-gate.test.ts` (accessible name, tooltip agreement, keyboard reach) or TM's pinned narrow-viewport layout (`tm-view-narrow.test.ts`).

## Constraints

- `web/src/style.css` is checked by Biome's `noDescendingSpecificity` rule and `scripts/check-colours.sh`.
- `web/src/cut-text.ts` (`reads()`) inserts spaces between adjacent direct element children of `.rxm-cell`; operand token spans and label-row spans must each be wrapped in a single container `<span>`.
- `web/tests/browser/controls-gate.test.ts` requires every visible `<button>`'s accessible name to match either its visible label or its `title` (and enabled buttons to accept focus). Keeping visible text `follow` with no `aria-label` makes the accessible name `follow`, leaving `title` free to carry either the active action description or the disabled reason.
- `.panel-maximise` must remain the last child of `.panel-actions` (`panel-maximise.test.ts`).

## Approaches

### 1. Header-to-panel vertical spacing
- **Picked: Zero `margin-block-start` on the first `.panel` under `.view-header`.** Add `.view-header + .panel` (Source `outline`) and `.rxm-pane > .panel:first-child, .clif-pane > .panel:first-child, .asm-pane > .panel:first-child` with `margin-block-start: 0`.
- **Rejected: Remove `.view-header`'s `margin-bottom` and add top margin to `.tm-status` / `.term`.** Touches TM and λ unnecessarily and risks disturbing TM's pinned geometry tests.

### 2. Permanent `follow` toggle
- **Picked: Shared `followToggle` helper + public `detach()` on `VirtualGrid`, `StateDiagram`, and `LambdaBody`.** One small helper (`web/src/follow-toggle.ts`) creates the permanent button and syncs `aria-pressed`, `disabled`, and `title`, wired across `followed-grid-panel.ts`, `tm-pane.ts`, and `lambda-pane.ts`.
- **Rejected: Per-view inline toggle wiring.** Duplicates `aria-pressed`/disabled/tooltip sync across three callers and risks drift in `controls-gate.test.ts` and styling.

### 3. `rxm` `--tok-*` syntax highlighting
- **Picked: Pure web-side positional tokeniser in `web/src/rxm-view.ts`.** Keyed by the 24 mnemonics' operand shapes from `crates/redextape-core/src/tm/rxm.rs`, so labels cannot be misclassified as registers even if named like `r0`.
- **Rejected: Pre-tokenised spans from Rust/WASM.** Unnecessary wire-schema churn for a fixed 24-mnemonic IR; `asm` keeps tokenisation web-side for the same reason.

## Design details

### 1. `.view-header` + `.panel` spacing (`web/src/style.css`)
- Keep `.view-header { margin-bottom: var(--space-2); }` and `.panel { margin-block-start: var(--space-2); }`.
- Zero `margin-block-start` for:
  - `.view-header + .panel` (Source `outline`)
  - `.rxm-pane > .panel:first-child`, `.clif-pane > .panel:first-child`, `.asm-pane > .panel:first-child` (`listing`)
- Result: 8px (`--space-2`) between `.view-header` and the first content block in all six views.

### 2. Permanent `follow` toggle
- **State methods:** Add public `detach()` to `VirtualGrid` (`web/src/virtual-grid.ts`), `StateDiagram` (`web/src/state-diagram.ts`), and `LambdaBody` (`web/src/lambda-body.ts`), each delegating to `Follow.detach()` and triggering the same redraw/notification path as user-initiated detach.
- **Helper (`web/src/follow-toggle.ts`):**
  - `createFollowToggle({ className, description, onToggle })` creates `<button type="button" class="follow-toggle ${className}" aria-pressed="false">follow</button>` (preserving existing `.table-reattach` / `.diagram-reattach` / `.term-reattach` hooks alongside `.follow-toggle`).
  - `sync({ following, disabledReason })`:
    - When `disabledReason !== null`: sets `disabled = true`, `aria-pressed = "false"`, `title = disabledReason`.
    - Otherwise: sets `disabled = false`, `aria-pressed = String(following)`, `title = description` (e.g. `"follow current instruction"`, `"follow current rule"`, `"follow current state"`, `"follow redex"`).
  - Click calls `onToggle()` which calls `detach()` if currently `following`, else `attach()`. Because the button stays visible and enabled, focus stays on the button (no focus handoff on click).
- **Disabled reasons (builder calls, editable if wording feels off):**
  - Grid panels (`followed-grid-panel.ts`): closed panel → `"open the panel to follow"`; empty grid (`!hasContent()`) → `"nothing to follow"`.
  - TM state diagram (`tm-pane.ts`): closed panel → `"open the panel to follow"`; `shown === 'local'` → `"local view centres the current state"`.
  - λ term body (`lambda-pane.ts`): flat-text mode (`tree === null`) → `"follow applies to the tree view"`.
- **Styling (`web/src/style.css`):**
  - Include `.follow-toggle` in the compact action button base rule (so `.term-reattach` in `.view-actions` gets matching mono font, border, padding, and radius).
  - Inactive (`aria-pressed="false"`): muted border (`var(--rule)`) and dim text (`var(--fg-dim)`), matching unpressed `.view-toggle`.
  - Active (`aria-pressed="true":not(:disabled)`): `border-color: var(--accent); color: var(--fg); box-shadow: inset 0 -2px 0 var(--accent);` (matching `.panel-maximise[aria-pressed="true"]` and `.view-toggle[aria-pressed="true"]`), plus `@media (forced-colors: active)` dashed vs `Highlight` rule.
  - Disabled (`:disabled`): `opacity: 0.45; cursor: not-allowed;`.

### 3. `rxm` `--tok-*` syntax highlighting
- **Tokeniser (`web/src/rxm-view.ts`):**
  - Export `RxmTokenKind = 'reg' | 'imm' | 'punct' | 'sym' | 'plain'`, `RxmToken = { readonly kind: RxmTokenKind; readonly text: string }`, and `rxmTokens(mnemonic: string, operands: string): readonly RxmToken[]`.
  - Positional shapes for all 24 mnemonics:
    - Nullary: `ret`, `halt`
    - `R`: `nil`
    - `RR`: `mov`, `head`, `tail`, `isempty`, `box`, `box_get`, `box_set`
    - `RRR`: `add`, `sub`, `mul`, `cmpeq`, `cmpne`, `cmplt`, `cmple`, `cmpgt`, `cmpge`, `cons`
    - `RI`: `li` (`#` → `punct`, digits → `imm`)
    - `RL`: `jz` (`reg`, `,` → `punct`, label → `sym`)
    - `L`: `jmp`, `call` (label → `sym`)
  - Comma separators emit `{ kind: 'punct', text: ',' }` and whitespace emits `{ kind: 'plain', text: ' ' }`; unknown mnemonics fall back to spelling-based classification (`rr`/`r\d+`/`a\d+`, `#\d+`, `,`). Joined token text always equals `operands`.
- **DOM (`web/src/rxm-pane.ts`):**
  - `#fillInstr`: `<span class="rxm-pc">pc{at}</span><b class="rxm-mnemonic">{mnemonic}</b>` plus (when `operands !== ''`) `' '` and `<span class="rxm-operands">` containing plain text nodes for `'plain'` and `<span class="rxm-tok-${tok.kind}">` for classified tokens.
  - `fillLabel` passed to `ListingPanel`: `<span class="rxm-label"><span class="rxm-tok-sym">{name}</span><span class="rxm-tok-punct">:</span></span>`.
- **CSS (`web/src/style.css`):**
  - `.rxm-mnemonic { color: var(--tok-keyword); font-weight: 600; }`
  - `.rxm-tok-reg { color: var(--tok-operator); }`
  - `.rxm-tok-imm { color: var(--tok-nat); }`
  - `.rxm-tok-punct { color: var(--tok-punct); }`
  - `.rxm-tok-sym { color: var(--tok-ident); font-weight: 500; }` (and `.rxm-row.is-label .rxm-tok-sym { font-weight: 600; }`).

*Amended 2026-12-05, the user's decision: the rxm, asm and llvm listings share one set of token classes,
`.listing-tok-*` (`listing-tokens.ts`). The spans above take `listing-tok-${tok.kind}`, the mnemonic's `<b>` takes
`listing-tok-mnemonic` beside `rxm-mnemonic`, which keeps only its column, and the colours are unchanged.*

*Amended 2026-12-06, the user's decision: a name (`.listing-tok-sym`) takes weight 600 in every row, as in the asm and
llvm listings, so the label row needs no rule of its own: the default code face, Hack, has regular and bold only and
draws 500 as regular, so a name at 500 read as plain text.*

## What's left to the builder

- Exact placement of CSS selectors in `web/src/style.css` to satisfy Biome `noDescendingSpecificity`.
- Updating the ~18 browser test files that currently assert `.hidden` / focus-handoff on `.table-reattach`, `.diagram-reattach`, and `.term-reattach`, and adding new tests for:
  - `.view-header` → first `.panel` 8px gap across Source, `rxm`, `clif`, `asm`.
  - Clicking an active `follow` toggle to unfollow and re-clicking to re-follow across views, plus disabled states.
  - `rxmTokens` unit tests and `rxm-pane` browser syntax-colouring + `cut-text` regression checks.
- Marking the two roadmap entries in `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` closed when the work lands.
