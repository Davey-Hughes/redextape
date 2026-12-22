# Signed Ints PR 6: Measurement Gate, Shipped Examples & Docs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Record the spec §10.2 `Int`-vs-`Nat` measurement gate across all 33 shipped examples, migrate the examples that fit every backend's budgets to `Int`/`int`, annotate and comment the budget-constrained `Nat`/`nat` examples (including `FIRST_LOAD` `sum-to.rxt` and `first-big.rxml`), add a cross-language negative-number showcase (`signed.{rxt,rxc,rxml}`), and update `docs/language.md`, `docs/architecture.md`, `crates/redextape-cli/README.md`, `scripts/check-doc-figures.sh`, and the roadmap.

**Architecture:** The PR 6 measurement gate was run against base `3182c397` across all 33 shipped examples in both `Int` and `Nat` modes (Unary TM, Binary TM, and λ). Task 1 commits this plan and the dated measurement note. Task 2 updates the shipped examples, adds `signed.{rxt,rxc,rxml}` (value `-5`, `EVERY_LEG_ENDS` under both `unary` and `binary`), updates `web/src/examples.ts`, refreshes Rust oracle/MC/grammar/native tests and snapshots, and commits them together so every commit passes pre-commit hooks. Task 3 updates the web node and browser tests (`examples.test.ts`, `first-load.test.ts`, `storage-blocked.test.ts`, `share-positions.test.ts`, `result-tm.test.ts`, and any `asm` assertions affected by `sum-to.rxt`). Task 4 updates all docs, verifies every new/edited `docs/language.md` example via `redextape run`, extends `scripts/check-doc-figures.sh`, and appends the PR 6 roadmap entry. Task 5 runs the full gate (`scripts/check-all.sh`, `scripts/check-slow.sh`, web tests) and full branch review before PR creation.

**Tech Stack:** Rust (`redextape-core`, `redextape-native` with LLVM 23.1.7, `redextape-mc`, `redextape-cli`, `redextape-grammar-check`), TypeScript/Vitest/Biome (`web/`), bash doc/figure gates (`scripts/check-*.sh`).

**Spec:** [2026-12-17-signed-ints-design.md](../specs/2026-12-17-signed-ints-design.md) (§1, §10.2, §11, §12 PR 6)

## Global Constraints

- All commands run inside `/home/davey/projects/redextape/.claude/worktrees/signed-ints` on branch `signed-ints-pr6` (branched from `origin/main` `3182c397`).
- Never pass `--no-verify` on commit; pre-commit hooks run clippy `-D warnings` and all `check-*` scans. Stage new files before running `check-*` scripts that walk `git ls-files`.
- Source comments explain *why* only; measurements live in `docs/superpowers/notes/2026-12-21-signed-ints-measurements.md`, never in code comments (spec §10.2, `scripts/check-comments.mjs`).
- Write "redextape" in lowercase in prose, even at a sentence start; call CLIF "clif".
- Every `.rxt` file in `web/src/examples/` must be a fixed point of `redextape fmt` (`web_examples_are_formatted_clean_and_match_the_manifest`).
- Every new/edited code example in `docs/language.md` must have its `// =>` / `(* => *)` answer verified by running `redextape run`.
- Every present-tense figure in a README or doc directly under `docs/` must have a matching row in `scripts/check-doc-figures.sh` (and pass `--self-test`).
- No AI/assistant attribution lines in commits, PRs, comments, or docs.

## Review Focus

1. **`web_examples.rs` manifest parser constraints:** `crates/redextape-core/tests/web_examples.rs` parses `web/src/examples.ts` as raw text (`row_body_is_supported` forbids `...`, `\`, `//`, `/*`, `"`, `` ` `` inside `EXAMPLES` object literals, and `FIRST_LOAD` must remain the declaration right after `EXAMPLES`). Any `EXAMPLES` edit must keep single-quoted strings with no slashes/backslashes/spreads (pinned in Task 2).
2. **Formatter fixed-point on commented `.rxt` examples:** Adding leading `//` comments to `arithmetic.rxt`, `closure.rxt`, `sum-to.rxt`, and creating `signed.rxt` must match `redextape fmt` byte-for-byte, including trailing newline (`storage-blocked.test.ts` asserts `FIRST_LOAD.text.endsWith('\n')`) (pinned in Task 2).
3. **Cross-crate example list and golden sync:** Adding `signed.{rxt,rxc,rxml}` and migrating `shapes.{rxc,rxml}` to `int` touches five separate lists/fixtures (`WEB_EXAMPLES` in `codegen_snapshots.rs`, `ML_EXAMPLES` across `three_way_oracle.rs` / `native_oracle.rs` / `llvm_oracle.rs`, `want` in `three_way_oracle_on_the_c_examples`, `FILES` in `web/tests/node/examples.test.ts`, and `grammars/capture-golden.json` for `shapes.{rxc,rxml}`) (pinned in Tasks 2 and 3).
4. **`sum-to.rxt` (`FIRST_LOAD`) ripple across MC and browser tests:** Annotating `sum-to.rxt` as `Nat` restores crisp first-load UX (`λ 15 · 951 reductions` inside `HISTORY_BYTES`), removes the `.replace(...)` hacks in `listing.rs` and `result-tm.test.ts`, and requires updating `machine_executable_matches_machine_listing_and_exposes_raw_bytes_and_relocs` (moving the `rt_trap` relocation `14` check to `signed.rxt` so signed traps stay pinned), `sum_to_arm64_disassembly_uses_clean_symbols_and_padded_targets`, and `asm-pane.test.ts` if `sum-to.rxt`'s widest instruction changes (pinned in Tasks 2 and 3).
5. **Doc figure locator fragility & verified `docs/language.md` answers:** Editing sentences gated by `scripts/check-doc-figures.sh` (`lambda_max_literal`, `tm_field_width`, `tm_unary_max`) silently fails CI unless locators and `--self-test` pass, and every new/modified snippet in `docs/language.md` must actually execute to its printed `// =>` / `(* => *)` answer under `redextape run` (pinned in Task 4).

---

### Task 1: Commit Plan and Measurement Gate Note

**Files:**
- Create: `docs/superpowers/plans/2026-12-21-signed-ints-pr6.md`
- Create: `docs/superpowers/notes/2026-12-21-signed-ints-measurements.md`

**Interfaces:**
- Produces: Dated measurement record backing every per-example `Int` vs `Nat` decision in Task 2.

- [ ] **Step 1: Write `docs/superpowers/notes/2026-12-21-signed-ints-measurements.md`**

Include:
1. Header with date (`2026-12-21`), base commit (`3182c397`), caps (`TM_DEFAULT_CAPS` = 5,000,000 steps; λ cap `10,000` matching `web/tests/browser/examples.test.ts`'s `LAMBDA_STEPS`), and pointer to spec §10.2.
2. Complete 66-row table (all 33 existing shipped examples measured under both `Int` and `Nat` across Unary TM fitted width/states/steps/status, Binary TM fitted width/states/steps/status, and λ steps/max depth/status) plus the 3 rows for the new `signed.{rxt,rxc,rxml}` example.
3. Summary of the five measurement findings driving Task 2's decisions:
   - **rxC `for`-loop step `STRICT_FOR_CLAUSE`:** `countdown.rxc`, `fact.rxc`, and `sum-to.rxc` use `for (nat i = 1; i <= n; i++)`; under `int`, checked `i++` triggers `STRICT_FOR_CLAUSE` and λ declines them -> keep `nat` with source comment.
   - **Unary TM ZigZag `0..31` positive ceiling:** `arithmetic.rxt` (`40 + 2`) and `closure.rxt` (`add_n(40)`) overflow Unary TM (`zz(40) = 80 >= 64`) under `Int` -> keep `Nat` with source comment. `parse-digits.rxt` naturally infers `Nat` from `code(c)` and finishes Unary TM (`w=64`); `parse-digits.rxc` overflows Unary TM under both `int` and `nat` (since `char` aliases `int`, `'0' = 48 -> zz = 96 >= 64`) and stays on `int`.
   - **Unary TM 5M step cap on curried rxML:** `first-big.rxml` hits `5,000,000` steps (`capped`, `w=32`) under `Int` vs `2,623,135` steps (`ok`, `w=16`) under `Nat` -> annotate `nat` with source comment, restoring `EVERY_LEG_ENDS`.
   - **First-load `HISTORY_BYTES` λ window:** `sum-to.rxt` (`FIRST_LOAD`) finishes in 1,501 λ steps under `Int` but fills the initial browser `HISTORY_BYTES` window around step 1,326 before ending; under `Nat`, λ finishes in 951 steps inside the initial window -> annotate `Nat` with source comment for crisp first-load UX.
   - **9 clean migrations to `Int`/`int`:** `box-span.rxt`, `countdown.rxt`, `is-even.rxc`, `map-fold.rxc`, `rect-move.rxt`, `rect-move.rxml`, `shapes.rxt`, `shapes.rxc`, `shapes.rxml` all finish cleanly on every leg under `Int`/`int`.

- [ ] **Step 2: Run doc hygiene checks on the staged files**

Run:
```bash
git add docs/superpowers/plans/2026-12-21-signed-ints-pr6.md docs/superpowers/notes/2026-12-21-signed-ints-measurements.md
scripts/check-doc-figures.sh && scripts/check-citations.sh && scripts/check-comments.mjs
```
Expected: All three exit 0.

- [ ] **Step 3: Commit Task 1**

```bash
git commit -m "Add PR 6 plan and signed-int example measurement note"
```

---

### Task 2: Migrate Shipped Examples, Add `signed.{rxt,rxc,rxml}`, Update Manifest & Rust Tests/Snapshots

**Files:**
- Modify (migrate to `Int`/`int`):
  - `web/src/examples/box-span.rxt`
  - `web/src/examples/countdown.rxt`
  - `web/src/examples/is-even.rxc`
  - `web/src/examples/map-fold.rxc`
  - `web/src/examples/rect-move.rxt`
  - `web/src/examples/rect-move.rxml`
  - `web/src/examples/shapes.rxt`
  - `web/src/examples/shapes.rxc`
  - `web/src/examples/shapes.rxml`
- Modify (annotate/comment budget-kept `Nat`/`nat`):
  - `web/src/examples/arithmetic.rxt`
  - `web/src/examples/closure.rxt`
  - `web/src/examples/sum-to.rxt`
  - `web/src/examples/first-big.rxml`
  - `web/src/examples/countdown.rxc`
  - `web/src/examples/fact.rxc`
  - `web/src/examples/sum-to.rxc`
- Create (dedicated signed-arithmetic / negative-number showcase, value `-5`, `EVERY_LEG_ENDS` under `unary` and `binary`):
  - `web/src/examples/signed.rxt`
  - `web/src/examples/signed.rxc`
  - `web/src/examples/signed.rxml`
- Modify: `web/src/examples.ts`
- Modify: `crates/redextape-core/tests/three_way_oracle.rs`
- Modify: `crates/redextape-native/tests/native_oracle.rs`
- Modify: `crates/redextape-native/tests/llvm_oracle.rs`
- Modify: `crates/redextape-native/src/codegen_snapshots.rs` + regenerated files under `crates/redextape-native/snapshots/`
- Modify: `crates/redextape-mc/tests/listing.rs`
- Modify (if needed by `shapes.{rxc,rxml}`): `grammars/capture-golden.json`

**Interfaces:**
- Produces:
  - 16 `.rxt`, 9 `.rxc`, 11 `.rxml` shipped examples in `web/src/examples/` matching `web/src/examples.ts`
  - `signed.{rxt,rxc,rxml}` evaluating to `-5` (`Value::Int(-5)`) with `EVERY_LEG_ENDS` under both `unary` and `binary`
  - `first-big.rxml` restored to `EVERY_LEG_ENDS` under both `unary` and `binary`
  - `sum-to.rxt` (`FIRST_LOAD`) typed `fn sum_to(n: Nat) -> Nat` with explanatory comment

- [ ] **Step 1: Migrate the 9 `Int`/`int` examples**

Replace `Nat` -> `Int` in `box-span.rxt`, `countdown.rxt`, `rect-move.rxt`, `shapes.rxt`; replace `nat` -> `int` in `is-even.rxc`, `map-fold.rxc`, `shapes.rxc`, `rect-move.rxml`, `shapes.rxml`.

- [ ] **Step 2: Annotate and comment the 7 budget-kept `Nat`/`nat` examples**

- `arithmetic.rxt`:
  ```rust
  // Nat keeps 42 inside unary TM's 0..63 field (ZigZag Int fits -32..31).
  let x: Nat = 40;
  x + 2
  ```
- `closure.rxt`:
  ```rust
  // Nat keeps 42 inside unary TM's 0..63 field (ZigZag Int fits -32..31).
  let n: Nat = 2;
  let add_n = |x| x + n;
  add_n(40)
  ```
- `sum-to.rxt`:
  ```rust
  // Nat keeps the first-load λ trace inside the initial history window.
  fn sum_to(n: Nat) -> Nat {
      let mut acc = 0;
      while n > 0 {
          acc = acc + n;
          n = n - 1;
      }
      acc
  }

  sum_to(5)
  ```
- `first-big.rxml`: add `(* nat keeps unary TM inside its default step cap. *)` at top and annotate `let big (x : nat) = x > 10`.
- `countdown.rxc`, `fact.rxc`, `sum-to.rxc`: add `// nat keeps the for-loop step total so λ can run this example.` at top.

- [ ] **Step 3: Create `web/src/examples/signed.{rxt,rxc,rxml}`**

- `web/src/examples/signed.rxt`:
  ```rust
  fn delta(a: Int, b: Int) -> Int {
      b - a
  }

  let steps = [delta(5, 2), delta(1, -3), delta(-4, -2)];
  steps.sum()
  ```
- `web/src/examples/signed.rxc`:
  ```c
  int delta(int a, int b) {
      return b - a;
  }

  int main() {
      list<int> steps = {delta(5, 2), delta(1, -3), delta(-4, -2)};
      return sum(steps);
  }
  ```
- `web/src/examples/signed.rxml`:
  ```ocaml
  let delta a b = b - a

  let rec sum = function
    | [] -> 0
    | x :: rest -> x + sum rest

  let main = sum [delta 5 2; delta 1 (-3); delta (-4) (-2)]
  ```

Run `cargo run -q -p redextape-cli -- fmt --write web/src/examples/*.rxt` (or check formatting via `web_examples.rs`) to guarantee every `.rxt` is a formatter fixed point with trailing newline.

- [ ] **Step 4: Update `web/src/examples.ts`**

- Import `signed`, `signedC`, `signedMl`.
- Add `signed` to `EXAMPLES` (right after `arithmetic`):
  - `id: 'signed'`, `language: 'redextape'`, `title: 'signed deltas'`, `description: 'subtraction crossing zero and negative numbers; every leg ends at -5'`, `text: signed`, `value: '-5'`, `outcomes: underEveryEncoding(EVERY_LEG_ENDS)` (keep plain single-quoted strings with no slashes/spreads for `web_examples.rs`).
- Add `c('signed', 'signed deltas', 'subtraction crossing zero and negative numbers; every leg ends at -5', signedC, '-5')` as the first entry of `C_EXAMPLES`.
- Add `ml('signed', 'signed deltas', 'subtraction crossing zero and negative arguments; every leg ends at -5', signedMl, '-5')` as the first entry of `ML_EXAMPLES`.
- Update `first-big` in `ML_EXAMPLES` back to default `EVERY_LEG_ENDS` with description `'an as pattern, List.find_opt and Option functions joined by pipes; every leg ends at 15'`.

- [ ] **Step 5: Update Rust tests, snapshots, and grammar golden**

- `crates/redextape-core/tests/three_way_oracle.rs`:
  - Add `("signed", "-5")` in `three_way_oracle_on_the_c_examples`'s `want`.
  - Add `"signed"` to `ML_EXAMPLES`.
  - In `ml_examples_agree_on_every_leg`, call `assert_three_way_with(Language::Ml, Options::default(), &src)` for every stem (removing the `if *stem == "first-big"` special case).
  - Add a brief *why* comment on `same_num_value` noting that language twins may legitimately pick `Int` vs `Nat` for backend step/width/`for`-clause budgets.
- `crates/redextape-native/tests/native_oracle.rs` & `crates/redextape-native/tests/llvm_oracle.rs`:
  - Add `"signed"` to both copies of `ML_EXAMPLES`.
- `crates/redextape-native/src/codegen_snapshots.rs`:
  - Add `("signed", include_str!("../../../web/src/examples/signed.rxt"))` to `WEB_EXAMPLES` (alphabetical, length `16`).
  - Regenerate snapshots:
    ```bash
    REDEXTAPE_WRITE_SNAPSHOTS=1 cargo nextest run -p redextape-native --features llvm --lib codegen_snapshots
    ```
  - Review `git diff --stat -- crates/redextape-native/snapshots` to confirm only the modified/added examples changed.
- `crates/redextape-mc/tests/listing.rs`:
  - Update `machine_executable_matches_machine_listing_and_exposes_raw_bytes_and_relocs` byte sizes/relocs for `Nat` `sum-to.rxt`, and add an assertion on `signed.rxt` checking that signed arithmetic emits `rt_trap` (`callee == 14`, `absolute == true`) relocations so signed traps remain pinned.
  - Remove `.replace("fn sum_to(n)", "fn sum_to(n: Nat) -> Nat")` in `sum_to_x86_disassembly_uses_clean_symbols_hex_and_rip_relative`.
  - Update `sum_to_arm64_disassembly_uses_clean_symbols_and_padded_targets` if any offset shifted under `Nat`.
- Run `cargo nextest run -p redextape-grammar-check`; if `golden.rs` reports capture diffs for `shapes.rxc`/`shapes.rxml`, regenerate `grammars/capture-golden.json` using the test's documented update env var and re-run.

- [ ] **Step 6: Verify Rust crates pass**

Run:
```bash
cargo nextest run -p redextape-core --test web_examples --test three_way_oracle --test tm_width_equivalence
cargo nextest run -p redextape-native --features llvm
cargo nextest run -p redextape-mc -p redextape-grammar-check -p redextape-cli
```
Expected: All pass with 0 failures (also verify `size_baseline` passes cleanly).

- [ ] **Step 7: Commit Task 2**

Stage all modified/created example files, `web/src/examples.ts`, Rust tests, snapshots, and `grammars/capture-golden.json` (if updated), and commit:
```bash
git commit -m "Migrate shipped examples to Int and add signed showcase"
```

---

### Task 3: Align Web Node & Browser Tests

**Files:**
- Modify: `web/tests/node/examples.test.ts`
- Modify: `web/tests/browser/first-load.test.ts`
- Modify: `web/tests/browser/storage-blocked.test.ts`
- Modify: `web/tests/browser/share-positions.test.ts`
- Modify: `web/tests/browser/result-tm.test.ts`
- Modify (if needed for `Nat` `sum-to.rxt`): `web/tests/browser/asm-pane.test.ts`, `web/tests/node/asm-elf.test.ts`, `web/tests/node/asm-session.test.ts`

**Interfaces:**
- Consumes: Task 2's updated `web/src/examples.ts` and `web/src/examples/*.{rxt,rxc,rxml}`.

- [ ] **Step 1: Update `web/tests/node/examples.test.ts`**

Update `FILES` from `{ redextape: 15, redextape_c: 8, redextape_ml: 10 }` to `{ redextape: 16, redextape_c: 9, redextape_ml: 11 }`.

- [ ] **Step 2: Restore first-load browser assertions for `Nat` `sum-to.rxt`**

- `web/tests/browser/first-load.test.ts`:
  - Restore test title `'compiles it, and every view ends at 15'` and assertion `expect(lambda).toBe('λ 15 · 951 reductions')` (or `toMatch(/^λ 15 · 951 reductions$/)`).
- `web/tests/browser/storage-blocked.test.ts`:
  - Restore `expect(resultsText()).toContain(\`λ ${FIRST_LOAD.value} · \`)` and remove the PR 5 comment about filling `HISTORY_BYTES`.
- `web/tests/browser/share-positions.test.ts`:
  - Restore the `sum_to(5)` clamp test to expect step `951` (`step 951 of 951`, notice `'the link\'s λ step 5,000 is past the end of this run — showing step 951'`, `resultsReach(before.results + 1, 'the run')`, `expect(lambdaRuns(before)).toEqual([])`).
- `web/tests/browser/result-tm.test.ts`:
  - Simplify `SUM_TO` back to `EXAMPLES.find((e) => e.id === 'sum-to')?.text ?? ''` (dropping `.replace(...)`).

- [ ] **Step 3: Run web checks and fix any `asm` / `sum-to` fixture assertions**

Run:
```bash
cd web && pnpm run biome:ci && pnpm run typecheck && pnpm run test:node
```
Then run the targeted browser tests:
```bash
cd web && VITEST_MAX_WORKERS=2 pnpm exec vitest run --project browser \
  tests/browser/first-load.test.ts \
  tests/browser/storage-blocked.test.ts \
  tests/browser/share-positions.test.ts \
  tests/browser/result-tm.test.ts \
  tests/browser/asm-pane.test.ts \
  tests/browser/examples.test.ts
```
If `asm-pane.test.ts` (widest instruction on `sum-to.rxt`) or `asm-elf.test.ts`/`asm-session.test.ts` fail due to `sum-to.rxt` switching from `Int` to `Nat`, update their expected instruction text/counts and re-run until green.

- [ ] **Step 4: Commit Task 3**

```bash
git add web/tests/
git commit -m "Restore first-load λ assertions and update example test counts"
```

---

### Task 4: Update Language Guide, Architecture Doc, CLI README, Doc-Figure Gate, and Roadmap

**Files:**
- Modify: `docs/language.md`
- Modify: `docs/architecture.md`
- Modify: `crates/redextape-cli/README.md`
- Modify: `scripts/check-doc-figures.sh`
- Modify: `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`

**Interfaces:**
- Consumes: Shipped signed-int semantics across PRs 1–6 and Task 2's migrated examples.
- Produces: Up-to-date user/architecture docs with verified `// =>` answers and gated doc figures.

- [ ] **Step 1: Update `docs/language.md`**

Update all four sections accurately:
1. **redextape:**
   - **Types:** Add `Int` (`-5`, `0`, `42`) as the default 64-bit signed integer type (checked overflow) alongside `Nat` (64-bit unsigned, saturating monus). Briefly explain unsuffixed literal inference (`Int` or `Nat` from context, defaulting to `Int`).
   - **Operators:** Document unary `-` (for `Int`), signed `+`/`-`/`*`/`/`/`%` (truncating toward zero; overflow and division/remainder by zero stop the program), and `Nat` saturating arithmetic (`3 - 5` is `0` when typed `Nat`). Add a short signed-arithmetic code block with `// =>` output.
   - **Lists, strings and numbers:** Document `Int` methods (`abs`, `unsigned_abs`, `to_nat`, `try_to_nat`, `to_string`), `Nat` method (`to_int`), `String` method (`parse_int`), clarify `xs.sum()`/`xs.sort()` work on both `List<Int>` and `List<Nat>` while `len`/`take`/`skip`/`get` use `Nat`, and add prelude functions `int(n)` and `nat(i)` to the Function table.
   - **Pattern matching:** Note negative integer literal patterns (`-1`) work in `match`.
2. **rxC:**
   - Types include `int` and `nat`; `char` and `enum` alias `int` (supporting negative enumerators); add unary `-`, negative `case` labels, and idempotent `(int)e` / `(nat)e` casts.
   - Migrate the opening `shapes` example and the stdlib examples to `int` (adding a brief `strcmp` / negative example).
   - Under "Where it differs from C": remove `int` from the missing-features list; update `char` and `enum` bullets from `nat` to `int`.
   - Standard library table: add `strcmp(a, b)` and note negative `nth` index faults.
3. **rxML:**
   - Migrate opening `shapes` example to `int`.
   - Document `int` (default) and `nat`, unary `-` with exact OCaml precedence (`f (-3)` vs `f - 3`, `-f x`), negative patterns, prelude `int` / `nat`, and truncating `/` / `mod`.
   - Remove `unary minus` from the "It has no ..." sentence.
   - Note negative index/count behavior for `List.nth` (faults), `List.nth_opt` (`None`), and `String.make` (faults).
   - Add a short signed rxML snippet with `(* => ... *)` output.
4. **What each backend can run:**
   - `### λ`: Keep `A number above 2,998 written in the program` matching `lambda_max_literal` and add that signed `Int` literals above `2,996` in magnitude are also refused (`lambda_max_int_literal`). Note rxC `for` loops whose initializer or step uses checked `int` arithmetic are refused by λ.
   - `### Turing machine`: Keep `In unary that's a number up to 63` matching `tm_unary_max` and add that signed `Int` uses ZigZag, fitting `-32` to `31` in unary (`tm_unary_int_min`, `tm_unary_int_max`).

- [ ] **Step 2: Run EVERY new or edited example in `docs/language.md` via `redextape run`**

Pipe each new/edited snippet through `cargo run -q -p redextape-cli -- run -` (passing `--lang rxc` / `--lang rxml` or temp file with matching extension) and verify every `// =>` / `(* => *)` answer matches byte-for-byte.

- [ ] **Step 3: Update `docs/architecture.md` and `crates/redextape-cli/README.md`**

- `docs/architecture.md`:
  - `### λ backend`: mention canonical `(Bool, Church Nat)` `Int` alongside Church `Nat`.
  - `### rxC`: update `enum` tag (`int`), `switch` (`int` or `nat`; `i64` for signed labels/enumerators), and `char` (`char` names `int`).
  - `### rxML`: update `rxML's + stays on nat` -> `rxML's + stays on numbers (int and nat)`.
- `crates/redextape-cli/README.md`:
  - Update the two limit callouts (`2,998` -> also mention `2,996` for signed `Int`; `63` -> also mention `-32` to `31` for ZigZag `Int` in unary).

- [ ] **Step 4: Extend `scripts/check-doc-figures.sh` and run both scan and `--self-test`**

Add derivation keys:
- `lambda_max_int_literal`: `MAX_TERM_DEPTH - offset` from `MAX_LAMBDA_INT_LITERAL` in `crates/redextape-core/src/lambda/lower.rs` (`2996`)
- `tm_unary_int_min`: `MAX_FIELD_WIDTH / 2` (`32`, matching `-32`)
- `tm_unary_int_max`: `(MAX_FIELD_WIDTH - 1) / 2` (`31`)

Add rows to `claims()` for every new figure in `docs/language.md` and `crates/redextape-cli/README.md`, and include the new keys in `self_test()`'s `derivation reaches the real tree` loop.

Run:
```bash
scripts/check-doc-figures.sh && scripts/check-doc-figures.sh --self-test
```
Expected: Both exit 0.

- [ ] **Step 5: Append PR 6 entry to `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`**

Follow the exact format of the PR 1–5 entries, recording:
- Base commit `3182c397` (#343), branch `signed-ints-pr6`, plan `docs/superpowers/plans/2026-12-21-signed-ints-pr6.md`, measurement note `docs/superpowers/notes/2026-12-21-signed-ints-measurements.md`.
- What landed (measurement gate, 9 migrated examples, 7 annotated/commented budget-kept `Nat` examples including `FIRST_LOAD` `sum-to.rxt` and `first-big.rxml`, `signed.{rxt,rxc,rxml}`, refreshed snapshots/tests, `docs/language.md`, `docs/architecture.md`, `crates/redextape-cli/README.md`, `scripts/check-doc-figures.sh`).
- Closing out the 6-PR signed-ints series.

- [ ] **Step 6: Commit Task 4**

```bash
git add docs/language.md docs/architecture.md crates/redextape-cli/README.md scripts/check-doc-figures.sh docs/superpowers/plans/2026-07-19-redextape-roadmap.md
git commit -m "Document signed Int across guides, CLI README and roadmap"
```

---

### Task 5: Full Gate (`check-all.sh`, `check-slow.sh`), Licence/Doc Checks, and Full Branch Review

**Files:**
- Verify only (no planned code edits; fix anything surfaced by the gate before review).

- [ ] **Step 1: Run `scripts/check-all.sh` and `scripts/check-slow.sh`**

Log full output to `~/.local/state/agents/redextape/signed-ints/scratch/pr6-check-all.log` and `pr6-check-slow.log` (never piping the gate itself through `tail` so exit status is preserved):
```bash
scripts/check-all.sh > ~/.local/state/agents/redextape/signed-ints/scratch/pr6-check-all.log 2>&1
echo "check-all exit: $?"
scripts/check-slow.sh > ~/.local/state/agents/redextape/signed-ints/scratch/pr6-check-slow.log 2>&1
echo "check-slow exit: $?"
```
Expected: Both exit 0.

- [ ] **Step 2: Run full branch review (`origin/main..HEAD`)**

Dispatch a review subagent over `git diff origin/main..HEAD` checking spec §10.2/§12 PR 6 compliance, comment hygiene, doc accuracy, example manifest/test coverage, and any regressions. Address any findings and re-run affected gate legs.

- [ ] **Step 3: Report findings to Davey and open PR 6 on Forgejo**

Present the review summary and open PR 6 (title <= 65 chars, imperative sentence case, one-line-per-paragraph Markdown body matching `docs/conventions.md`). Wait for green CI, show `forge-merge --dry-run <N>`, then merge with `forge-merge --yes <N>` when approved.
