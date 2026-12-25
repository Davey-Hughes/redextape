# One Highlight for Where a Run Is — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Mark the row a run is at the same way in the TM, rxm, clif, llvm and asm views, with the strong colour on its name alone.

**Architecture:** Each view wraps a row's name in one shared element, `span.row-name`. One block of rules in `style.css` draws the marks from the classes the rows already carry (`is-next`, `is-current`, `is-focus`). No state, wire type or scroll code changes.

**Tech Stack:** TypeScript, CSS, Vitest (node and browser projects).

**Spec:** `docs/superpowers/specs/2026-12-23-current-highlight-design.md`

**2026-12-24:** Davey dropped both bars at Task 4. The tasks below still name them; the design is what holds.

## Global Constraints

- Tint 9% and strong mark 26% of `--accent`, both `color-mix(in oklab, …, var(--bg))`; bar 3 px `--accent`; name text `color-mix(in oklab, var(--fg) 85%, CanvasText)`; green underline 2 px solid `--tok-operator`.
- No colour literal outside `web/src/palettes.ts` (`scripts/check-colours.sh`). No text moves.
- No `overflow-clip-margin`. The λ view, the source editor, `.is-linked`, `.local-node`, `.program-box` and `.program-step` keep their rules.
- Comments say why, never what the code used to do. Never `--no-verify`. No assistant credit in commits.
- Run one heavy command at a time. Browser tests: `cd web && pnpm exec vitest run --project <project> <paths>`, project names from `vite.config.ts`. Send long output to a log in the scratch directory.
- Before Task 1: the one-time `web/` build in `docs/development.md`. Copy no symlinked `node_modules` or `pkg/`.

## Review Focus

1. asm at step 0, a next row with no pc: a bar at the view's edge, never the tint alone (Task 2).
2. A row pinned, in the running construct, or both: the pin's ground and the green underline both show (Task 2).
3. A name three or more digits long (`pc100`), and a pane too narrow for its row: the bar is not clipped and the ellipsis still draws (Task 2).
4. Forced colours: each mark is still visible (Task 2).
5. An llvm block with `cont` lines: one strong label, and every line of the instruction tinted (Tasks 1 and 2).

---

### Task 1: Give every row's name one element

**Files:**
- Modify: `web/src/rxm-pane.ts`, `web/src/clif-pane.ts`, `web/src/asm-pane.ts` (`#fillInstr`), `web/src/llvm-pane.ts` (`#fillInstr`), `web/src/tm-pane.ts` (`#tableRows`), `web/src/state-diagram.ts` (the `'group'` row), `web/src/listing-tokens.ts`
- Test: `web/tests/browser/{rxm-pane,clif-pane,asm-pane,llvm-pane,tm-grid,state-diagram}.test.ts`

**Interfaces:**
- Produces: `export function rowName(text: string): HTMLElement | null` in `listing-tokens.ts`: a `span.row-name` holding `text`, or `null` for `''`.
- Produces: DOM. rxm, clif, asm: `.rxm-pc > .row-name`; program diagram: `.program-name > .row-name`; TM: `.state-row.is-state > .state-cell > .row-name`; llvm: the block label's own token span has the class `row-name` as well as `listing-tok-sym`.

- [ ] **Step 1: Write the failing tests**, one in each file, using its own mount helpers:
  - rxm: the row of pc 2 has one `.row-name`, reading `pc2`, inside `.rxm-pc`; a label row has none.
  - clif and asm: a row with a pc has one, reading that pc; a row whose `pc` is `null` has none, and its `.rxm-pc` is still there and empty.
  - llvm: the `i1:` row's `.row-name` reads `i1` with no colon, and `cont:`'s reads `cont`; the `define` row and `  br i1 %trip` have none.
  - tm-grid: every `.is-state` row has one, whose text is the row's `textContent`; no `.is-rule` row has one.
  - state-diagram: every group row has one, reading the same as its `.program-name`.
- [ ] **Step 2: Run them.** Expected: each fails on a missing `.row-name`.
- [ ] **Step 3: Implement** `rowName` and its callers. In llvm, add the class where the line starts with a block label: `llvm-view.ts`'s `BLOCK_LABEL` decides, exported for it.
- [ ] **Step 4: Run the six files, and `cut-text`, `clif-layout`, `link-hold`, `running-focus` and `tm-view-narrow`.** Expected: PASS, with no row's `textContent` changed.
- [ ] **Step 5: Do not commit yet.** The element has no use before Task 2's rules; both go in one commit.

### Task 2: Draw the marks

**Files:**
- Modify: `web/src/style.css`: the `.is-focus`, `.state-row.is-current`, `.state-row.is-next`, `.program-row.is-current` and `.rxm-row.is-next, .clif-row.is-next, .asm-row.is-next` rules, the cells' clipping, `--row-edge` if nothing sets it any more, and the comments on each
- Modify: `web/src/linked-legs.ts` (`LINKED`'s doc: a pin and the focus now both show)
- Test: `web/tests/browser/marks.test.ts`, `web/tests/browser/running-focus.test.ts` (the comment on the coincidence)

**Interfaces:**
- Consumes: Task 1's `.row-name` DOM.

- [ ] **Step 1: Write the failing tests** in `marks.test.ts`. Replace its four row tests except the dashed one, which stays. For each of `state-row`, `rxm-row`, `clif-row` and `asm-row`, and `program-row is-current` where it says next:
  - *tints a next row and marks its name alone*: the row has `outlineStyle` `none` and no `3px 0px 0px 0px inset`; its background differs from an unmarked row's and from its `.row-name`'s; an unmarked row's name has a transparent background.
  - *keeps a bar at the edge of a next row with no name*: the row's `boxShadow` contains `3px 0px 0px 0px inset`.
  - *marks a current state's name and leaves its row plain*: `state-row is-state is-current`.
  - *tints an llvm line that is current and not next, and marks no name on it*: `clif-row is-current` holding a `.row-name`.
  - *underlines a focused name and fills nothing*: `textDecorationLine` `underline`, style `solid`, thickness `2px`; the row's background is an unmarked row's.
  - *gives a row that runs next the blue mark and not the green*: `is-next is-focus` has `textDecorationLine` `none`.
  - *shows the pin under the focus*: `is-linked is-focus` has an `is-linked` row's background and an underlined name.
  - *does not cut the bar*: the name's left edge is at least 5 px inside its cell's clipping edge, for `pc9` and `pc100`; the name's `left` is the same with and without `is-next`.
  - *keeps every mark in forced colours*, by `cdp()`'s `Emulation.setEmulatedMedia` as `step-controls.test.ts` does it, reset in a `finally`: a next name and a next row with no name are outlined `solid`; a focused name is still underlined.
  - *keeps a marked name at 4.5:1 in every palette*: for each `PALETTE_IDS` entry, light and dark, apply the palette as the app does, paint the name's computed `color` and `backgroundColor` to a 1×1 canvas, read both back as `#rrggbb`, and compare with `contrastRatio`. Collect the failures and expect `[]`.
- [ ] **Step 2: Run the file.** Expected: the new tests fail, the λ and source-span ones pass.
- [ ] **Step 3: Write the rules** from the spec's table. "Has no name" is `:not(:has(.row-name))`.
- [ ] **Step 4: Prove two tests can fail.** Set the name's text to plain `--fg`: the contrast test must name `material light`. Remove the cell's padding: the bar test must fail. Restore from a saved copy and `cmp` it.
- [ ] **Step 5: Run** `marks`, `running-focus`, Task 1's files, `cut-text`, `tm-view-narrow`, `panel-maximise` and `llvm-recompile`, then `pnpm run typecheck` and `scripts/check-colours.sh`. Expected: PASS.
- [ ] **Step 6: Commit** Tasks 1 and 2: `Mark where a run is on the row's name, the same in every view`.

### Task 3: Say what is now drawn

**Files:**
- Modify: `web/src/llvm-view.ts` (`LLVM_COPY.steps` and its doc), `web/help.html` (the llvm paragraph)
- Test: `web/tests/node/llvm-view.test.ts`, `web/tests/node/app-header.test.ts`, `web/tests/browser/llvm-pane.test.ts`

- [ ] **Step 1: Change the tests to the new words.** `LLVM_COPY.steps` is exactly:

```text
A step runs one rxm instruction, not one line: its block, such as i10:, and any cont or trap block. The instruction about to run has its label filled and its lines tinted; the underlined labels are those of the other rxm instructions written for the same part of the source.
```

  The help page's two passages become:

```text
While the run can move, the instruction about to run has its label filled and its lines tinted, and a screen reader reads it as runs next. The underlined labels are those of the other rxm instructions written for the same part of the source, as the rxm view underlines them: some of them may have run already and some not yet.

kept in view with no label filled as runs next, though the labels of its part of the source can stay underlined.
```

  The clauses the page and the description must share are `the instruction about to run has its label filled and its lines tinted` and `the underlined labels are those of the other rxm instructions written for the same part of the source`.
- [ ] **Step 2: Run the three files.** Expected: FAIL on the old words.
- [ ] **Step 3: Change the copy, its doc and the page.** Then `rg -n -i 'outlined label|tinted lines' web --glob '!node_modules' --glob '!dist'` finds nothing.
- [ ] **Step 4: Run the three files and `tests/node/pages.test.ts`.** Expected: PASS.
- [ ] **Step 5: Commit:** `Describe the llvm view's marks as they are now drawn`.

### Task 4: See it in the app, then close out

**Files:**
- Modify: `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` (after the review)

- [ ] **Step 1: Look at the built app**, all five views open, at rest and mid-run, in Material light and dark and Grayscale, in Chrome and once in Firefox, and once with forced colours. Compare it with `green-on-name.png` in the task's state directory. Also check asm at step 0, a pinned row and a narrow pane. Save the pictures there.
- [ ] **Step 2: Serve the branch for Davey to try,** and wait for a yes on the look.
- [ ] **Step 3: Whole-branch review** by a fresh reviewer given the spec and the commit range. Fix every finding.
- [ ] **Step 4: Add the roadmap entry**, shaped like the ones before it.
- [ ] **Step 5: Rebase onto `origin/main`.** If `symbolic-tm-web` has merged, its rows that hold a state's name and a rule need `rowName` too, with a test for the split and compact forms; that is new code, so it gets a fresh review.
- [ ] **Step 6: Run** `scripts/check-scoped.sh origin/main..HEAD` and the Vitest files above, then send the ready report to `rxt-pr-coordinator` (queue row 21) and wait for its go.
