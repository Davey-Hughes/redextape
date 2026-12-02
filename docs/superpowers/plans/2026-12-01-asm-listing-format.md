# Format `asm` Listing Output and Syntax Colouring Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Upgrade `asm` x86-64 and arm64 listing formatting with clean `redextape-mc` disassembly, fixed-width bold mnemonics, aligned `; callee` comments, consistent column spacing, and theme-aware `--tok-*` syntax colouring (with screenshots for visual review).

**Architecture:** Clean up disassembly output in `crates/redextape-mc` (`x86.rs`, `arm64.rs`, `lib.rs`) without changing the `McRow` wire schema or native snapshots, rebuild `pkg-mc-x86-64` and `pkg-mc-arm64`, then add pure mnemonic-splitting, column-sizing, and operand tokenisation in `web/src/mc-view.ts` rendered by `web/src/asm-pane.ts` and styled exclusively with existing `--tok-*` / `--fg-dim` palette tokens in `web/src/style.css`.

**Tech Stack:** Rust (`iced-x86 1.22.0`, `yaxpeax-arm 0.5.0`, `wasm-pack`), TypeScript 7, Vitest 4 (Node + Playwright Chromium & Firefox), Biome.

**Spec:** `docs/superpowers/specs/2026-12-01-asm-listing-format-design.md`

## Global Constraints

- Never change Cranelift codegen flags, emitted bytes, `crates/redextape-native/snapshots/*.clif`, or `McRow` wire fields.
- Keep `pkg-mc-x86-64/redextape_mc_wasm_bg.wasm` under the 1 MiB gzip-9 budget; keep `pkg/`, `pkg-clif/`, `pkg-lsp/`, and `pkg-llvm/` untouched.
- Use ONLY existing `--tok-*` and `--fg-dim` palette tokens in `web/src/style.css` (zero literal colours; must pass `scripts/check-palette.sh` / pre-commit).
- Isolate syntax-colour rules cleanly in `.mc-tok-*` CSS selectors so the user can visually evaluate and toggle/drop colouring trivially if desired.
- Maintain `web/vite.config.ts` coverage thresholds (`lines: 97, functions: 97, branches: 89, statements: 95`), `cut-text.test.ts` parity, and `scripts/check-comments.mjs` budgets.

## Review Focus

1. **Indirect-call callee propagation (`CalleeLoads`) stays intact across the corpus:** Switching `small_hex_numbers_in_decimal(false)` (`movabsq $0x0, %rcx`) and 4-digit hex branch/literal targets (`ldr x11, 0x001c`) must not break `CalleeLoads` on either x86-64 or arm64 (`tests/listing.rs` + `mc-package.test.ts`). *(Pinned in Task 1.)*
2. **Direct calls resolve cleanly without losing `row.callee`:** `callq sum_to.0` / `call sum_to.0` (x86-64) and `bl sum_to.0` (arm64) replace misleading `callq 0x3e` / `bl 0x38` while still preserving `row.callee = Some("u0:12 sum_to.0")`. *(Pinned in Task 1.)*
3. **Comment alignment holds across short & long instructions (and caps outliers):** `; u0:8 rt_enter` aligns vertically across `movabsq $0x0, %rcx` and `callq *%rcx` in rendered DOM (`getBoundingClientRect().left` matches), while unusually long instructions don't push comments off-screen (`instrCh` capped at `36`). *(Pinned in Task 2.)*
4. **Syntax tokens handle both AT&T, Intel, arm64, and directives without corrupting textContent:** Concatenating token texts equals the exact `operands` string; directives (`.quad`, `.zero`, `.8byte`, `.byte`, `.inst`, `dq`, `db`) render cleanly without broken register/immediate matching. *(Pinned in Task 2.)*
5. **Visual verification screenshot for user decision on syntax colouring:** Capture a clear screenshot of the live `asm` view (`sum-to.rxt`, x86-64 AT&T & Intel) so the user can inspect the syntax colouring directly. *(Pinned in Task 3.)*

---

### Task 1: Clean up x86-64 & arm64 disassembly in `crates/redextape-mc` and rebuild `pkg-mc-*`

**Files:**
- Modify: `crates/redextape-mc/src/x86.rs`
- Modify: `crates/redextape-mc/src/arm64.rs`
- Modify: `crates/redextape-mc/src/lib.rs` (`decode`, `list`, `CalleeLoads`)
- Modify: `crates/redextape-mc/tests/listing.rs` (if any exact string assertion updates are needed)

**Interfaces:**
- Consumes: `MachineFunction` (`bytes`, `relocs`, `ranges`) and `callee` symbol names in `crates/redextape-mc/src/lib.rs`.
- Produces: Cleaned `McListing` instruction texts in `pkg-mc-x86-64` and `pkg-mc-arm64` with unchanged `McRow` schema (`offset`, `bytes`, `pc`, `text`, `intel`, `callee`).

- [ ] **Step 1: Update `crates/redextape-mc/src/x86.rs` formatting options and `SymbolResolver`**

1. Accept a per-instruction direct-call symbol resolver (e.g. a map/slice of `(reloc_offset_range, symbol_name)` or `call_target: impl Fn(u32) -> Option<&str>`) passed from `lib.rs`.
2. Configure both `GasFormatter` and `IntelFormatter`:
   - `set_show_branch_size(false)` (drops Intel `short` prefix).
   - `set_small_hex_numbers_in_decimal(false)` (consistent `0x`-prefixed hex for immediates and displacements).
   - `set_rip_relative_addresses(true)` (explicit `(%rip)` / `[rip+...]` on PC-relative constant reads).
3. Attach a lightweight `iced_x86::SymbolResolver` implementation (`struct McSymbols<'a>`) to both `GasFormatter::with_options(Some(Box::new(...)), None)` and `IntelFormatter::with_options(Some(Box::new(...)), None)` that:
   - On a direct `Call` instruction whose byte span covers a relocation, returns `SymbolResult::with_str(address, symbol_name)` (so `callq sum_to.0` / `call sum_to.0` prints the callee symbol instead of `offset + 5`).
   - On an internal branch (`NearBranch*`) without a relocation, formats `0x{:04x}` (4-digit lowercase hex matching `mcOffset`).
   - On a RIP-relative constant read (`inst.is_ip_rel_memory_operand()`), formats `0x{:04x}` (producing clear `0x00b0(%rip)` / `[0x00b0]` or `rip`-relative symbol form — verify in unit test that AT&T shows `0x00b0(%rip)` or similar unambiguous PC-relative form and Intel shows `[rip+...]` / `[0x00b0]`).
4. Update unit tests in `crates/redextape-mc/src/x86.rs` to pin the new AT&T and Intel outputs (4-digit hex branch target, no Intel `short`, hex small displacement, direct call symbol resolution, RIP-relative constant read).

- [ ] **Step 2: Update `crates/redextape-mc/src/arm64.rs` and `crates/redextape-mc/src/lib.rs`**

1. In `crates/redextape-mc/src/arm64.rs`:
   - In `absolute_branches`, format targets as `0x{target:04x}` (4-digit lowercase hex matching `mcOffset`).
   - On a direct `bl` instruction whose 4-byte span covers a non-data relocation, replace the `0x...` target with the callee symbol name (`bl sum_to.0`).
   - Update unit tests in `arm64.rs`.
2. In `crates/redextape-mc/src/lib.rs`:
   - Pass each function's relocation symbol resolver (just the short symbol name, e.g. `rt_enter` or `sum_to.0`, while `row.callee` keeps the full `u0:N <name>` format) into `decode`.
   - Verify `CalleeLoads::row` continues matching `movabsq $0x0, %reg`, `callq *%reg`, `ldr xN, 0x001c`, and `blr xN` (since `u32::from_str_radix("001c", 16)` already parses padded hex, and `movabsq ` + `rsplit_once(", %")` still matches `movabsq $0x0, %rcx`). Add/verify a test confirming `CalleeLoads` attaches `callee` on both x86-64 and arm64 indirect calls across the corpus.

- [ ] **Step 3: Run Rust checks and rebuild `pkg-mc-x86-64` & `pkg-mc-arm64`**

Run (with `CARGO_TARGET_DIR=/home/davey/projects/redextape/target`):
```bash
cargo fmt --all --check
cargo clippy -p redextape-mc --features x86,arm64,ts --all-targets -- -D warnings
cargo clippy -p redextape-mc --features arm64 --all-targets -- -D warnings
cargo clippy -p redextape-mc-wasm --all-targets -- -D warnings
cargo nextest run -p redextape-mc --features x86,arm64,ts
pnpm --dir web run build:mc-x86-wasm
pnpm --dir web run build:mc-arm64-wasm
gzip -9 -c pkg-mc-x86-64/redextape_mc_wasm_bg.wasm | wc -c
pnpm --dir web exec vitest run --project node tests/node/mc-package.test.ts tests/node/asm-exec.test.ts tests/node/asm-oracle.test.ts
```
Expected: All exit 0; `pkg-mc-x86-64` gzip-9 size < 1,000,000 B; all 146 corpus oracle tests pass.

- [ ] **Step 4: Commit**

```bash
git add crates/redextape-mc/
git commit -m "Clean up x86-64 and arm64 disassembly formatting in redextape-mc"
```

---

### Task 2: Add aligned mnemonics, aligned comments, column metrics, and `--tok-*` syntax colouring in `mc-view.ts`, `asm-pane.ts`, and `style.css`

**Files:**
- Modify: `web/src/mc-view.ts`
- Modify: `web/src/asm-pane.ts`
- Modify: `web/src/style.css`
- Modify: `web/tests/node/mc-view.test.ts`
- Modify: `web/tests/browser/asm-pane.test.ts`

**Interfaces:**
- Consumes: `McListing`, `McRow` from Task 1 (`pkg-mc-x86-64`, `pkg-mc-arm64`).
- Produces:
  - `splitAsm(text: string): { readonly mnemonic: string; readonly operands: string }`
  - `AsmTokenKind = 'reg' | 'imm' | 'punct' | 'sym' | 'plain'` and `asmTokens(operands: string, target: McTarget, syntax: McSyntax): readonly AsmToken[]`
  - `McMetrics = { readonly pcCh: number; readonly bytesCh: number; readonly mnemonicCh: number; readonly instrCh: number }` and `mcListingMetrics(listing: McListing, syntax: McSyntax): McMetrics`
  - Updated `McLine` (retaining `offset`, `pc`, `bytes`, `text`, `callee` plus `mnemonic`, `operands`) so `AsmPane` renders `<b class="mc-mnemonic">`, tokenized `<span class="mc-operands">`, aligned `<span class="mc-instr">`, and aligned `<span class="mc-callee">`.

- [ ] **Step 1: Write failing unit tests in `web/tests/node/mc-view.test.ts`**

Add unit tests covering:
- `splitAsm`: splits `"movabsq $0x0, %rcx"` → `{ mnemonic: 'movabsq', operands: '$0x0, %rcx' }`, `"retq"` → `{ mnemonic: 'retq', operands: '' }`, `".quad 0x0"` → `{ mnemonic: '.quad', operands: '0x0' }`.
- `asmTokens`:
  - x86-64 AT&T: registers (`%rax`, `%r12d`, `%rip`), immediates (`$0x0`, `0x10`, `0x0067`), punctuation (`,`, `(`, `)`, `*`, `$`), symbols (`sum_to.0`).
  - x86-64 Intel: registers (`rax`, `r12d`, `rsp`, `rip`, `rcx`, `al`, etc.), hex/decimal immediates (`0x20`, `0x0067`, `0x0`), punctuation (`[`, `]`, `+`, `-`, `,`), symbols (`sum_to.0`), directives (`5 dup (0)`).
  - arm64: registers (`x0`..`x30`, `w0`..`w30`, `sp`, `xzr`, `wzr`, `lr`, `fp`), immediates (`#0x5`, `#-0x10`, `0x0024`), punctuation (`[`, `]`, `,`, `!`, `#`), symbols (`sum_to.0`).
  - Lossless invariant: `asmTokens(operands, target, syntax).map((t) => t.text).join('') === operands` on every case.
- `mcListingMetrics`: computes `pcCh` (min 5, grows for `pc1000+`), `bytesCh`, `mnemonicCh` (min 8, grows to widest mnemonic + 1ch), and `instrCh` (widest aligned `mnemonicCh + operands.length`, capped at `36`).

- [ ] **Step 2: Run `mc-view.test.ts` to verify RED**

Run: `pnpm --dir web exec vitest run --project node tests/node/mc-view.test.ts`
Expected: FAIL (new exports missing).

- [ ] **Step 3: Implement `splitAsm`, `asmTokens`, `mcListingMetrics` in `web/src/mc-view.ts`, wire `web/src/asm-pane.ts`, and style in `web/src/style.css`**

1. In `web/src/mc-view.ts`: implement `splitAsm`, `asmTokens`, `mcListingMetrics`, and add `mnemonic` + `operands` to `McLine`.
2. In `web/src/asm-pane.ts`:
   - In `#renderListing` / syntax toggle refresh, set `--mc-pc`, `--mc-bytes`, `--mc-mnemonic`, and `--mc-instr` on the listing element via `mcListingMetrics(listing, syntax)`.
   - In `#fillInstr`, render:
     - `<span class="mc-offset">`
     - `<span class="rxm-pc">`
     - optional `<span class="mc-bytes">`
     - `<span class="mc-instr"><b class="mc-mnemonic">...</b>` + (when `operands !== ''`) `<span class="mc-operands">` containing `<span class="mc-tok-{kind}">` spans (plain text for `'plain'`)
     - optional `<span class="mc-callee">`
   - Keep `cell.textContent` readable so existing `asm-pane.test.ts` / `asm-app.test.ts` assertions work (update `asm-pane.test.ts:201,219` if `textContent` now puts `mnemonic` + `operands` without the collapsed single space when `mnemonic` is a block/inline-block `<b>` — note: in DOM `textContent`, `<b>movl</b><span>$0x5, %r12d</span>` concatenates without a space unless a `' '` text node sits between them! Include a single `' '` separator text node or keep the space inside `.mc-mnemonic` / between `<b>` and `.mc-operands` so copy-paste and `textContent` produce valid `"movl $0x5, %r12d"`!).
3. In `web/src/style.css`:
   - `.asm-listing .rxm-pc { min-width: var(--mc-pc, 5ch); }`
   - `.mc-bytes { margin-inline-end: 2ch; }` (was `1ch`).
   - `.mc-instr { display: inline-block; min-width: var(--mc-instr, 0); }`
   - `.mc-mnemonic { display: inline-block; min-width: var(--mc-mnemonic, 8ch); font-weight: 600; }`
   - Isolated syntax-colouring block using ONLY existing palette tokens (`--tok-keyword`, `--tok-operator`, `--tok-nat`, `--tok-punct`, `--tok-ident`), clearly marked so it can be toggled or removed in one hunk:
     - `.mc-mnemonic { color: var(--tok-keyword); }`
     - `.mc-tok-reg { color: var(--tok-operator); }`
     - `.mc-tok-imm { color: var(--tok-nat); }`
     - `.mc-tok-punct { color: var(--tok-punct); }`
     - `.mc-tok-sym { color: var(--tok-ident); font-weight: 500; }`
   - Make sure no literal hex/rgb colours appear anywhere (passes `no colour literals outside the palette`).

- [ ] **Step 4: Add browser layout & alignment tests in `web/tests/browser/asm-pane.test.ts`**

Add tests verifying:
1. On `sum-to.rxt` (x86-64 AT&T and Intel), `.mc-operands` left edges align vertically across instructions with different mnemonic lengths (`movl`, `movabsq`, `movq`, `callq`).
2. `.mc-callee` left edges align vertically across `movabsq $0x0, %rcx` and `callq *%rcx` (both carry `; u0:8 rt_enter`).
3. Syntax token spans (`.mc-mnemonic`, `.mc-tok-reg`, `.mc-tok-imm`, `.mc-tok-punct`, `.mc-tok-sym`) render with computed colours distinct from plain foreground, and `textContent` preserves clean whitespace between mnemonic and operands.

- [ ] **Step 5: Run tests & checks to verify GREEN**

Run:
```bash
pnpm --dir web run typecheck
pnpm --dir web exec biome ci --error-on-warnings
pnpm --dir web run test:node
pnpm --dir web exec vitest run --project browser tests/browser/asm-pane.test.ts tests/browser/asm-app.test.ts tests/browser/asm-link.test.ts tests/browser/asm-switch.test.ts tests/browser/asm-cap.test.ts
```
Expected: All exit 0, 0 failures.

- [ ] **Step 6: Commit**

```bash
git add web/src/mc-view.ts web/src/asm-pane.ts web/src/style.css web/tests/node/mc-view.test.ts web/tests/browser/asm-pane.test.ts
git commit -m "Align asm mnemonics and comments and add palette syntax colouring"
```

---

### Task 3: Full verification gate and visual screenshot capture

**Files:**
- Artifact (outside git repo): `/home/davey/.config/.gemini/antigravity-cli/brain/29e091f4-2686-4d20-8416-5efe5e5ef2d6/asm-format-preview-light.png` and `asm-format-preview-dark.png`

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces: Verified green build, coverage, Firefox, and Rust gates + visual screenshots for the user's syntax-colouring decision.

- [ ] **Step 1: Run full static, Rust, build, coverage, and Firefox gates**

Run (with `CARGO_TARGET_DIR=/home/davey/projects/redextape/target`):
```bash
cargo fmt --all --check
cargo clippy -p redextape-mc --features x86,arm64,ts --all-targets -- -D warnings
cargo nextest run -p redextape-mc --features x86,arm64,ts
pnpm --dir web run typecheck
pnpm --dir web exec biome ci --error-on-warnings
node scripts/check-comments.mjs --base remove-clif-mc-panel
scripts/check-palette.sh
pnpm --dir web run build:app
pnpm --dir web run test:coverage
REDEXTAPE_FIREFOX=1 pnpm --dir web exec vitest run --project firefox tests/browser/asm-pane.test.ts tests/browser/asm-app.test.ts tests/browser/asm-link.test.ts tests/browser/asm-switch.test.ts tests/browser/asm-cap.test.ts tests/browser/asm-fetch.test.ts
```
Expected: All exit 0; coverage meets or exceeds thresholds (`lines: 97, functions: 97, branches: 89, statements: 95`).

- [ ] **Step 2: Capture light & dark preview screenshots of `asm` view on `sum-to.rxt`**

Start `vite preview` briefly (or Playwright against `vite preview` on an ephemeral port), open `sum-to.rxt` with the `asm` pane open (showing `x86-64` AT&T with `movabsq`, `callq`, `jne`, `cmovbq`, `.quad`, and `; u0:8 rt_enter` comments), capture screenshots in light and dark mode to the artifact directory above, and stop the preview server cleanly.
