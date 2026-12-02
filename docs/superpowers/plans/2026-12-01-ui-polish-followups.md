# UI Polish Follow-Ups Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tighten the double vertical gap under `.view-header`, replace pop-in follow buttons across all six followed views with a permanent two-way `follow` toggle, and add `--tok-*` syntax highlighting to the `rxm` listing.

**Architecture:** Three cohesive web-only UI changes sharing existing tokens and primitives: (1) zeroing `margin-block-start` on the first `.panel` below `.view-header` in `web/src/style.css`; (2) a pure web-side positional tokeniser in `web/src/rxm-view.ts` rendered inside `<span class="rxm-operands">` / `<span class="rxm-label">` wrappers in `web/src/rxm-pane.ts`; (3) public `detach()` methods on `VirtualGrid`, `StateDiagram`, and `LambdaBody` paired with a shared `web/src/follow-toggle.ts` helper wired into `followed-grid-panel.ts`, `tm-pane.ts`, and `lambda-pane.ts`.

**Tech Stack:** TypeScript, CSS custom properties (`--tok-*`, `--space-*`, `--accent`), Vitest (Node + Playwright Chromium browser projects), Biome (`@biomejs/biome`).

**Spec:** `docs/superpowers/specs/2026-12-01-ui-polish-followups-design.md`

## Global Constraints

- Zero colour literals outside `web/src/palettes.ts` and the fallback block in `web/src/style.css` (`scripts/check-colours.sh`).
- `web/src/style.css` must pass Biome lint including `noDescendingSpecificity`.
- Active toggle styling must not rely on colour alone: `--accent` border + `box-shadow: inset 0 -2px 0 var(--accent)` plus `@media (forced-colors: active)` cue.
- Every visible `<button>` must pass `web/tests/browser/controls-gate.test.ts`: accessible name matches either visible label (`follow`) or `title`, no bare glyphs, enabled controls accept keyboard focus.
- `.panel-maximise` remains the last child of `.panel-actions` (`web/tests/browser/panel-maximise.test.ts`).
- `web/src/cut-text.ts` inserts spaces between adjacent direct element children of `.rxm-cell`, so token spans must sit inside a single container `<span>` (`.rxm-operands` / `.rxm-label`) and `cell.textContent` stays lossless.
- Keep `.view-header { margin-bottom: var(--space-2); }` intact so TM and λ geometry (`tm-view-narrow.test.ts`) stays unchanged.
- No Rust/WASM wire schema changes (`RxmProgram` unchanged).

## Review Focus

- **Label named like a register or mnemonic in `rxm` (e.g. `jmp r0`, `jz a0, halt`, `r0:`):** must colour the jump target as `--tok-ident` (`sym`), not register/keyword. Pinned in Task 2 (`rxm-view.test.ts`).
- **Truncated `rxm` cell hover tooltips (`cut-text.ts`):** must not gain stray spaces around punctuation (`r0 , #40` or `fact.0 :`). Pinned in Task 2 (`rxm-pane.test.ts` + `cut-text.test.ts`).
- **Clicking an active `follow` toggle then stepping:** must detach following and stop subsequent steps from snapping scroll back; clicking again must re-attach and scroll immediately without waiting for a step. Pinned in Tasks 4 and 5.
- **TM narrow viewport (320px/390px) and 1280px pinned rects with permanent `follow` button:** must keep panels aligned and avoid overflow/regression. Pinned in Tasks 1 and 4 (`tm-view-narrow.test.ts`, `edge-spacing.test.ts`).
- **Disabled `follow` state transitions (panel close/open, empty/error compile, TM `local` ↔ `program`, λ flat ↔ tree):** must disable with tooltip reason when inapplicable, restore enabled `aria-pressed` state when returning, and pass `controls-gate.test.ts`. Pinned in Tasks 4 and 5.

---

### Task 1: Tighten vertical space under `.view-header`

**Files:**
- Modify: `web/src/style.css:1496-1505` (or after `.rxm-pane, .clif-pane, .asm-pane` around `:2915` to obey `noDescendingSpecificity`)
- Test: `web/tests/browser/panel-boundaries.test.ts`

**Interfaces:**
- Consumes: `--space-2` token, `.view-header`, `.panel`, `.rxm-pane`, `.clif-pane`, `.asm-pane`
- Produces: Uniform 8px (`--space-2`) gap between `.view-header` bottom and first `.panel` top across Source (`outline`), `rxm`, `clif`, and `asm` (`listing`).

- [ ] **Step 1: Write the failing browser test**

In `web/tests/browser/panel-boundaries.test.ts`, add a test verifying that in Source (`[data-kind="source"]`), `rxm`, `clif`, and `asm`, the vertical distance `firstPanel.getBoundingClientRect().top - header.getBoundingClientRect().bottom` equals `8` (±0.5px, i.e. `--space-2`, not `16`), and that TM's `.tm-status` / λ's `.term` still sit at `8` (±0.5px).

- [ ] **Step 2: Run the test to verify it fails**

Run: `pnpm --dir web exec vitest run --project browser tests/browser/panel-boundaries.test.ts`
Expected: FAIL on Source/`rxm`/`clif`/`asm` showing ~16px instead of 8px.

- [ ] **Step 3: Zero `margin-block-start` on the first `.panel` under `.view-header` in `web/src/style.css`**

Add a rule (placed cleanly with respect to Biome's `noDescendingSpecificity`, e.g. beside existing `.panel` top-margin resets around lines 2974–2986 or 3402–3408):
- `.view-header + .panel`
- `.rxm-pane > .panel:first-child`
- `.clif-pane > .panel:first-child`
- `.asm-pane > .panel:first-child`
setting `margin-block-start: 0;`. Leave `.view-header { margin-bottom: var(--space-2); }` untouched.

- [ ] **Step 4: Run layout tests and Biome check**

Run:
- `pnpm --dir web exec vitest run --project browser tests/browser/panel-boundaries.test.ts tests/browser/edge-spacing.test.ts tests/browser/tm-view-narrow.test.ts tests/browser/machine-row.test.ts tests/browser/panel-maximise.test.ts`
- `pnpm --dir web exec biome check src/style.css tests/browser/panel-boundaries.test.ts`
Expected: All tests PASS and Biome reports 0 diagnostics.

- [ ] **Step 5: Commit**

```bash
git add web/src/style.css web/tests/browser/panel-boundaries.test.ts
git commit -m "Tighten stacked vertical margin under .view-header"
```

---

### Task 2: Add `--tok-*` syntax highlighting to the `rxm` listing

**Files:**
- Modify: `web/src/rxm-view.ts`
- Modify: `web/src/rxm-pane.ts:69-85, 190-205`
- Modify: `web/src/style.css:3063-3080`
- Test: `web/tests/node/rxm-view.test.ts`
- Test: `web/tests/browser/rxm-pane.test.ts`

**Interfaces:**
- Produces (`web/src/rxm-view.ts`):
  - `export type RxmTokenKind = 'reg' | 'imm' | 'punct' | 'sym' | 'plain'`
  - `export type RxmToken = { readonly kind: RxmTokenKind; readonly text: string }`
  - `export function rxmTokens(mnemonic: string, operands: string): readonly RxmToken[]`
- Produces (`web/src/rxm-pane.ts` + `web/src/style.css`):
  - Instruction operands rendered inside `<span class="rxm-operands">` with `.rxm-tok-{reg,imm,punct,sym}` spans and plain text nodes for `'plain'`.
  - Label rows rendered via `ListingPanel`'s `fillLabel` as `<span class="rxm-label"><span class="rxm-tok-sym">{name}</span><span class="rxm-tok-punct">:</span></span>`.

- [ ] **Step 1: Write failing unit tests for `rxmTokens` in `web/tests/node/rxm-view.test.ts`**

Add tests asserting exact `RxmToken[]` outputs and lossless round-trip (`tokens.map(t => t.text).join('') === operands`) for:
- Nullary (`halt`, `ret` with `""`) → `[]`
- `R` (`nil` with `"r0"`) → `[{ kind: 'reg', text: 'r0' }]`
- `RR` (`mov` with `"r1, a0"`) → reg, punct `,`, plain ` `, reg
- `RRR` (`add` with `"rr, r1, r2"`) → reg, punct, plain, reg, punct, plain, reg
- `RI` (`li` with `"r0, #40"`) → reg `r0`, punct `,`, plain ` `, punct `#`, imm `40`
- `RL` (`jz` with `"r0, else2"`) → reg `r0`, punct `,`, plain ` `, sym `else2`
- `L` (`jmp` with `"skip1"`, `call` with `"fact.0"`) → `[{ kind: 'sym', text: '...' }]`
- **Review Focus:** label named like a register or mnemonic (`jmp` with `"r0"`, `jz` with `"a0, halt"`) → label operand classified as `'sym'`, NOT `'reg'`/`'plain'`.
- Unknown mnemonic fallback (`"future_op"` with `"r0, #7"`) → reg, punct, plain, punct `#`, imm `7`.

- [ ] **Step 2: Run Node test to verify it fails**

Run: `pnpm --dir web exec vitest run --project node tests/node/rxm-view.test.ts`
Expected: FAIL (`rxmTokens` is not exported).

- [ ] **Step 3: Implement `RxmTokenKind`, `RxmToken`, and `rxmTokens` in `web/src/rxm-view.ts`**

Map the 24 mnemonics from `crates/redextape-core/src/tm/rxm.rs` to positional operand shapes (`nullary`, `R`, `RR`, `RRR`, `RI`, `RL`, `L`):
- `R`: `nil`
- `RR`: `mov`, `head`, `tail`, `isempty`, `box`, `box_get`, `box_set`
- `RRR`: `add`, `sub`, `mul`, `cmpeq`, `cmpne`, `cmplt`, `cmple`, `cmpgt`, `cmpge`, `cons`
- `RI`: `li` (split `#` as `punct` + remaining digits as `imm`)
- `RL`: `jz`
- `L`: `jmp`, `call`
- Split operands on `,` preserving exact whitespace as `'plain'` and `,` as `'punct'`. Unknown mnemonics fall back to spelling (`^(?:rr|[ra]\d+)$` → `reg`, `^#\d+$` → `punct` `#` + `imm` digits, else `plain`).

- [ ] **Step 4: Run Node test to verify it passes**

Run: `pnpm --dir web exec vitest run --project node tests/node/rxm-view.test.ts`
Expected: PASS.

- [ ] **Step 5: Write failing browser tests in `web/tests/browser/rxm-pane.test.ts`**

Add tests modeled on `web/tests/browser/asm-pane.test.ts:681-743` asserting:
- `.rxm-mnemonic` has computed color matching `--tok-keyword` and `fontWeight >= 600`.
- `.rxm-tok-reg`, `.rxm-tok-imm`, `.rxm-tok-punct`, `.rxm-tok-sym` spans appear inside `.rxm-operands` (and `.rxm-label` for label rows `fact.0:`), each with computed color matching `--tok-operator`, `--tok-nat`, `--tok-punct`, `--tok-ident` (and `.rxm-tok-sym` `fontWeight === '500'` in operands, `'600'` in `.rxm-row.is-label`).
- Full `rowText` remains lossless (`pc0jmp skip1`, `fact.0:`, `pc1mov r0, a0`, `pc0li r0, #40`) and `cut-text` `reads(cell)` produces no stray spaces around `,`, `#`, or `:`.

- [ ] **Step 6: Run browser test to verify it fails**

Run: `pnpm --dir web exec vitest run --project browser tests/browser/rxm-pane.test.ts`
Expected: FAIL (no `.rxm-operands` / `.rxm-tok-*` spans or `--tok-keyword` colour).

- [ ] **Step 7: Render token spans in `web/src/rxm-pane.ts` and add `--tok-*` rules in `web/src/style.css`**

- In `web/src/rxm-pane.ts`:
  - Update `#fillInstr` to append `<span class="rxm-operands">` (only when `operands !== ''`, preceded by `' '`) filled using `rxmTokens(mnemonic, operands)` (plain text node for `'plain'`, `<span class="rxm-tok-${tok.kind}">` otherwise).
  - Pass `fillLabel` to `ListingPanel` rendering `<span class="rxm-label"><span class="rxm-tok-sym">{name}</span><span class="rxm-tok-punct">:</span></span>`.
- In `web/src/style.css` (near `.rxm-mnemonic` at `:3063-3075`):
  - `.rxm-mnemonic { color: var(--tok-keyword); font-weight: 600; }`
  - `.rxm-tok-reg { color: var(--tok-operator); }`
  - `.rxm-tok-imm { color: var(--tok-nat); }`
  - `.rxm-tok-punct { color: var(--tok-punct); }`
  - `.rxm-tok-sym { color: var(--tok-ident); font-weight: 500; }`
  - `.rxm-row.is-label .rxm-tok-sym { font-weight: 600; }`

- [ ] **Step 8: Run browser tests, colour check, and Biome**

Run:
- `pnpm --dir web exec vitest run --project browser tests/browser/rxm-pane.test.ts tests/browser/rxm-app.test.ts tests/browser/cut-text.test.ts`
- `bash scripts/check-colours.sh`
- `pnpm --dir web exec biome check src/rxm-view.ts src/rxm-pane.ts src/style.css tests/node/rxm-view.test.ts tests/browser/rxm-pane.test.ts`
Expected: All PASS, zero colour literals, zero Biome diagnostics.

- [ ] **Step 9: Commit**

```bash
git add web/src/rxm-view.ts web/src/rxm-pane.ts web/src/style.css web/tests/node/rxm-view.test.ts web/tests/browser/rxm-pane.test.ts
git commit -m "Add --tok-* syntax highlighting to rxm listing"
```

---

### Task 3: Add `detach()` APIs, shared `follow-toggle.ts` helper, and toggle CSS

**Files:**
- Create: `web/src/follow-toggle.ts`
- Modify: `web/src/virtual-grid.ts:245-257`
- Modify: `web/src/state-diagram.ts:341-356, 442-446`
- Modify: `web/src/lambda-body.ts:458-474, 582-594` (and property declaration of `onDetached` / `onFollowChange`)
- Modify: `web/src/style.css` (shared button base `:608-620`, `.follow-toggle` pressed/unpressed/disabled/forced-colors rules)
- Test: `web/tests/browser/virtual-grid.test.ts`
- Test: `web/tests/browser/lambda-body.test.ts`

**Interfaces:**
- Produces (`web/src/follow-toggle.ts`):
  - `export type FollowToggleState = { readonly following: boolean; readonly disabledReason: string | null }`
  - `export type FollowToggle = { readonly el: HTMLButtonElement; sync(state: FollowToggleState): void }`
  - `export function createFollowToggle(o: { readonly className: string; readonly description: string; readonly onToggle: () => void }): FollowToggle`
- Produces (`web/src/virtual-grid.ts`): `detach(): void` (calls `this.#follow.detach()` then `this.draw()`).
- Produces (`web/src/state-diagram.ts`): `get hasContent(): boolean` (`return this.#program !== null`), `detach(): void` (calls `this.#grid.detach()`).
- Produces (`web/src/lambda-body.ts`): `detach(): void` (calls `this.#follow.detach()` then `this.#paint()`), `onFollowChange?: (state: { readonly available: boolean; readonly following: boolean }) => void` (keep `onDetached` working alongside until Task 5 removes it so Task 3 stays 100% green!).

- [ ] **Step 1: Write failing component tests for `detach()` and `onFollowChange`**

- In `web/tests/browser/virtual-grid.test.ts`: test that calling `grid.detach()` sets `grid.following === false`, triggers `beforeDraw`, and prevents subsequent `draw()` with a new `follow` row from snapping `scrollTop`; calling `grid.attach()` restores `grid.following === true` and scrolls immediately.
- In `web/tests/browser/lambda-body.test.ts`: test that calling `body.detach()` sets `body.following === false` and invokes `onFollowChange({ available: true, following: false })`, `showFlat(...)` invokes `onFollowChange({ available: false, following: ... })`, and `body.attach()` invokes `onFollowChange({ available: true, following: true })`.

- [ ] **Step 2: Run component tests to verify they fail**

Run: `pnpm --dir web exec vitest run --project browser tests/browser/virtual-grid.test.ts tests/browser/lambda-body.test.ts`
Expected: FAIL (`detach` / `onFollowChange` not defined).

- [ ] **Step 3: Implement `detach()` on `VirtualGrid`, `StateDiagram`, `LambdaBody`, and create `web/src/follow-toggle.ts` + CSS**

- `web/src/virtual-grid.ts`: add `detach(): void` calling `this.#follow.detach(); this.draw()`.
- `web/src/state-diagram.ts`: add `get hasContent(): boolean { return this.#program !== null }` and `detach(): void { this.#grid.detach() }`.
- `web/src/lambda-body.ts`: add `detach(): void { this.#follow.detach(); this.#paint() }` and `onFollowChange` notified from `#tell()` whenever `(available, following)` changes (keeping `onDetached` firing as before until Task 5 removes it).
- `web/src/follow-toggle.ts`: implement `createFollowToggle`:
  - Creates `<button type="button" class="follow-toggle ${o.className}" aria-pressed="false">follow</button>`, sets initial `title = o.description`.
  - Click listener calls `o.onToggle()`.
  - `sync({ following, disabledReason })`: if `disabledReason !== null`, sets `el.disabled = true`, `el.setAttribute('aria-pressed', 'false')`, `el.title = disabledReason`; else sets `el.disabled = false`, `el.setAttribute('aria-pressed', String(following))`, `el.title = o.description`.
- `web/src/style.css`:
  - Add `.follow-toggle` to the shared compact button base rule (`:608-620`) so λ's button in `.view-actions` matches panel action buttons.
  - Add `.follow-toggle` rules:
    - `[aria-pressed="false"]`: `border-color: var(--rule); color: var(--fg-dim);`
    - `[aria-pressed="true"]:not(:disabled)`: `border-color: var(--accent); color: var(--fg); box-shadow: inset 0 -2px 0 var(--accent);`
    - `:disabled`: `opacity: 0.45; cursor: not-allowed;`
    - `@media (forced-colors: active)`: dashed border for `aria-pressed="false"`, `border-color: Highlight` for `aria-pressed="true":not(:disabled)`.

- [ ] **Step 4: Run component tests, typecheck, colour check, and Biome**

Run:
- `pnpm --dir web exec vitest run --project browser tests/browser/virtual-grid.test.ts tests/browser/lambda-body.test.ts`
- `pnpm --dir web run typecheck`
- `bash scripts/check-colours.sh`
- `pnpm --dir web exec biome check src/follow-toggle.ts src/virtual-grid.ts src/state-diagram.ts src/lambda-body.ts src/style.css tests/browser/virtual-grid.test.ts tests/browser/lambda-body.test.ts`
Expected: All PASS.

- [ ] **Step 5: Commit**

```bash
git add web/src/follow-toggle.ts web/src/virtual-grid.ts web/src/state-diagram.ts web/src/lambda-body.ts web/src/style.css web/tests/browser/virtual-grid.test.ts web/tests/browser/lambda-body.test.ts
git commit -m "Add detach() APIs and shared follow-toggle component"
```

---

### Task 4: Switch `followedGridPanel` (`rxm`, `clif`, `asm`, TM rules) and `TmPane` (TM diagram) to permanent `follow` toggle

**Files:**
- Modify: `web/src/followed-grid-panel.ts`
- Modify: `web/src/tm-pane.ts:202-266, 334-341`
- Modify tests referencing `.table-reattach` / `.diagram-reattach`:
  - `web/tests/browser/app.test.ts`
  - `web/tests/browser/rxm-pane.test.ts`
  - `web/tests/browser/clif-app.test.ts`
  - `web/tests/browser/clif-link.test.ts`
  - `web/tests/browser/asm-link.test.ts`
  - `web/tests/browser/rxm-link.test.ts`
  - `web/tests/browser/link-hold.test.ts`
  - `web/tests/browser/tm-grid.test.ts`
  - `web/tests/browser/state-diagram.test.ts`
  - `web/tests/browser/state-diagram-no-machine.test.ts`
  - `web/tests/browser/tm-follow-clamp.test.ts`
  - `web/tests/browser/tm-view-narrow.test.ts`
  - `web/tests/browser/panel-sizes-stored.test.ts`
  - `web/tests/browser/follow-kept.test.ts`

**Interfaces:**
- Consumes: `createFollowToggle` (`web/src/follow-toggle.ts`), `VirtualGrid.detach()`, `StateDiagram.detach()`, `StateDiagram.hasContent`
- Produces: Permanent `follow` toggle buttons (`.follow-toggle.table-reattach` and `.follow-toggle.diagram-reattach`) with two-way click toggle (`attach()` / `detach()`) and disabled reasons (`"open the panel to follow"`, `"nothing to follow"`, `"local view centres the current state"`).

- [ ] **Step 1: Wire `createFollowToggle` into `web/src/followed-grid-panel.ts` and `web/src/tm-pane.ts`**

- In `web/src/followed-grid-panel.ts`:
  - Replace inline `reattach` `<button>` with `createFollowToggle({ className: 'table-reattach', description: o.reattachText, onToggle: () => { if (grid.following) grid.detach(); else grid.attach() } })`.
  - In `grid`'s `beforeDraw` (and once right after constructing `panel` + `grid` so initial state is synced before first draw):
    ```ts
    const disabledReason = !panel.isOpen()
      ? 'open the panel to follow'
      : !o.hasContent()
        ? 'nothing to follow'
        : null
    follow.sync({ following: grid.following, disabledReason })
    ```
  - Remove the hide-on-click focus handoff (`if (had && reattach.hidden) panel.toggle.focus()`): focus remains on the permanent button.
- In `web/src/tm-pane.ts`:
  - Replace `#diagramReattach` `<button>` with `createFollowToggle({ className: 'diagram-reattach', description: 'follow current state', onToggle: () => { if (this.#diagram.following) this.#diagram.detach(); else this.#diagram.attach(); this.#syncDiagramReattach() } })`.
  - Update `#syncDiagramReattach()`:
    ```ts
    const disabledReason = !this.#diagramPanel.isOpen()
      ? 'open the panel to follow'
      : this.#diagram.shown === 'local'
        ? 'local view centres the current state'
        : !this.#diagram.hasContent
          ? 'nothing to follow'
          : null
    this.#diagramFollow.sync({ following: this.#diagram.following, disabledReason })
    ```
  - Call `this.#syncDiagramReattach()` right after `#diagramPanel` is built so initial state is synced immediately.

- [ ] **Step 2: Update browser tests for `.table-reattach` and `.diagram-reattach`, and add two-way unfollow & disabled-state tests**

- Across the 14 test files listed above:
  - Replace assertions checking `.hidden === true` (following) / `.hidden === false` (detached) with `aria-pressed === 'true'` / `aria-pressed === 'false'` and `disabled` checks (e.g. closed panel → `disabled === true`, `title === 'open the panel to follow'`; no machine → `disabled === true`, `title === 'nothing to follow'`; TM `local` → `disabled === true`, `title === 'local view centres the current state'`).
  - Update cleanup/re-attach helpers (`clif-app`, `clif-link`, `asm-link`, `rxm-link`) to click `.table-reattach` when `!btn.disabled && btn.getAttribute('aria-pressed') === 'false'`.
  - In `rxm-pane.test.ts`: update the focus-handoff test to assert focus stays on `.table-reattach` on click, AND add a test clicking an active `follow` button to unfollow (`aria-pressed="false"`), stepping without snapping scroll back, then clicking again to re-attach (`aria-pressed="true"`, scrolling immediately).
  - In `state-diagram.test.ts`: add a test clicking an active `.diagram-reattach` button to unfollow, stepping without snapping scroll back, and re-clicking to re-follow; verify `local` disables it with `"local view centres the current state"` and switching back to `program` re-enables it.
  - In `tm-view-narrow.test.ts`: update preconditions so both permanent `follow` buttons are always shown (`!hidden`), verifying narrow 320px/390px layout and 1280px geometry stay clean.
  - In `follow-kept.test.ts`: update `offered(b)` so `.follow-toggle` buttons report detached via `!b.disabled && b.getAttribute('aria-pressed') === 'false'` (handling `.term-reattach` seamlessly until Task 5 converts it too).

- [ ] **Step 3: Run all affected browser tests + `controls-gate.test.ts` + Biome**

Run:
- `pnpm --dir web exec vitest run --project browser tests/browser/app.test.ts tests/browser/rxm-pane.test.ts tests/browser/clif-app.test.ts tests/browser/clif-link.test.ts tests/browser/asm-link.test.ts tests/browser/rxm-link.test.ts tests/browser/link-hold.test.ts tests/browser/tm-grid.test.ts tests/browser/state-diagram.test.ts tests/browser/state-diagram-no-machine.test.ts tests/browser/tm-follow-clamp.test.ts tests/browser/tm-view-narrow.test.ts tests/browser/panel-sizes-stored.test.ts tests/browser/follow-kept.test.ts tests/browser/controls-gate.test.ts tests/browser/panel-maximise.test.ts`
- `pnpm --dir web exec biome check src/followed-grid-panel.ts src/tm-pane.ts`
Expected: All PASS.

- [ ] **Step 4: Commit**

```bash
git add web/src/followed-grid-panel.ts web/src/tm-pane.ts web/tests/browser/
git commit -m "Switch rxm, clif, asm, and TM views to permanent follow toggle"
```

---

### Task 5: Switch `LambdaPane` (`λ`) to permanent `follow` toggle, close roadmap entries, and run full verification

**Files:**
- Modify: `web/src/lambda-pane.ts:37-38, 213-240`
- Modify: `web/src/lambda-body.ts` (remove obsolete `onDetached` callback now that `onFollowChange` replaces it)
- Modify tests:
  - `web/tests/browser/lambda-follow.test.ts`
  - `web/tests/browser/lambda-display.test.ts`
  - `web/tests/browser/lambda-tree-app.test.ts`
  - `web/tests/browser/term-map.test.ts`
  - `web/tests/browser/follow-kept.test.ts` (simplify `offered(b)` now that all 6 buttons are `.follow-toggle`)
- Modify: `docs/superpowers/plans/2026-07-19-redextape-roadmap.md:2016-2022`

**Interfaces:**
- Consumes: `createFollowToggle` (`web/src/follow-toggle.ts`), `LambdaBody.detach()`, `LambdaBody.onFollowChange`
- Produces: Permanent `follow` toggle (`.follow-toggle.term-reattach`) in λ's `.view-actions`, closing the last pop-in follow button across the app.

- [ ] **Step 1: Wire `createFollowToggle` into `web/src/lambda-pane.ts` and clean up `onDetached` in `web/src/lambda-body.ts`**

- In `web/src/lambda-pane.ts`:
  - Replace `#reattach` `<button>` with `createFollowToggle({ className: 'term-reattach', description: 'follow redex', onToggle: () => { if (this.#body.following) this.#body.detach(); else this.#body.attach() } })`.
  - Prepend `follow.el` to `this.#header.actions` and sync initial state as disabled (`{ following: false, disabledReason: 'follow applies to the tree view' }`).
  - Wire `this.#body.onFollowChange = ({ available, following }) => follow.sync({ following, disabledReason: available ? null : 'follow applies to the tree view' })`.
- In `web/src/lambda-body.ts`:
  - Remove the superseded `onDetached` callback and `#told` boolean (keeping `#toldState` for `onFollowChange`).

- [ ] **Step 2: Update λ browser tests and `follow-kept.test.ts`, and add two-way unfollow test for λ**

- In `web/tests/browser/lambda-follow.test.ts`:
  - Find the button by `.term-reattach` (text `follow`, `title` `"follow redex"` when enabled).
  - Assert permanent visibility, `aria-pressed="true"` when following, `aria-pressed="false"` when scrolled away or clicked while active (stopping follow on next step), clicking again re-attaches (`aria-pressed="true"`, scrolls to redex, focus remains on button), and disabled with `title === 'follow applies to the tree view'` over flat text.
- In `web/tests/browser/lambda-display.test.ts`: update `.view-actions` class-list assertion if it checks `className` verbatim (to match `follow-toggle term-reattach` or `classList.contains('term-reattach')`).
- In `web/tests/browser/lambda-tree-app.test.ts`: update `onTestFinished` cleanup to click `.term-reattach` only when `!btn.disabled && btn.getAttribute('aria-pressed') === 'false'`.
- In `web/tests/browser/term-map.test.ts`: assert `.term-reattach` is enabled and `aria-pressed === 'false'` after picking from term map.
- In `web/tests/browser/follow-kept.test.ts`: simplify `offered(b)` to `!b.disabled && b.getAttribute('aria-pressed') === 'false'`.

- [ ] **Step 3: Mark the two roadmap entries closed in `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`**

Update lines 2016–2022 (`rxm` listing syntax highlighting and permanent `follow` toggle) using the roadmap's strikethrough `CLOSED 2026-12-01` style (matching line 2023).

- [ ] **Step 4: Run full verification suite**

Run into log files and inspect summary lines:
- `pnpm --dir web run typecheck`
- `pnpm --dir web run test:node`
- `pnpm --dir web run test:browser`
- `pnpm --dir web exec biome check src tests`
- `bash scripts/check-colours.sh`
- `node scripts/check-comments.mjs`
- `bash scripts/check-scoped.sh` (if applicable to changed files)
Expected: All typechecks, Node tests, Browser tests (including `controls-gate.test.ts`, `edge-spacing.test.ts`, `tm-view-narrow.test.ts`, `cut-text.test.ts`), Biome, colour check, and comment check PASS with 0 errors.

- [ ] **Step 5: Commit**

```bash
git add web/src/lambda-pane.ts web/src/lambda-body.ts web/tests/browser/ docs/superpowers/plans/2026-07-19-redextape-roadmap.md
git commit -m "Switch lambda view to permanent follow toggle and close roadmap items"
```
