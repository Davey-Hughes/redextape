# Format `asm` listing output and syntax colouring — design

2026-12-01. Follow-on to PR #232 (`remove-clif-mc-panel`). Written against `remove-clif-mc-panel` at `a570df9`.

## Intent and why

The `asm` view currently renders each disassembled instruction as a single flat text node with a single space between
mnemonic and operands, ragged `; u0:N callee` comments placed `2ch` after varying instruction widths, misleading
pre-link direct-call targets (`callq 0x3e` pointing at `offset + 5`), noisy Intel `short` branch qualifiers, mixed
decimal/hex small displacements (`8(%rsp)` beside `0x10(%rsp)`), and unpadded jump offsets (`0x67` vs `0067` in the
offset column).

Aligning mnemonics and comments (matching `rxm` and `objdump`/Godbolt conventions), cleaning up `iced-x86`/`yaxpeax-arm`
output, and applying theme-aware `--tok-*` syntax colouring makes the `asm` listing much easier to scan. The user asked
to see the listing with syntax colouring and decide whether to keep or drop the colouring once they see it.

## Goals, non-goals, anti-goals

**Goals:**
- G1. **Aligned `; callee` comment column:** size `.mc-instr` dynamically per listing (`--mc-instr`, capped sensibly
  e.g. `36ch` so one outlier line doesn't shove comments off-screen) so every `; ...` comment starts at one vertical
  column.
- G2. **Fixed-width bold mnemonic column:** split instruction text into `<b class="mc-mnemonic">` (aligned, e.g.
  `min-width: 8ch` to accommodate `movabsq`/`cmovbq`) and `<span class="mc-operands">` for both x86-64 and arm64,
  matching `rxm`'s visual rhythm.
- G3. **Cleaner x86-64 and arm64 disassembly in `crates/redextape-mc`:**
  - Drop Intel's noisy `short` branch qualifier (`set_show_branch_size(false)`).
  - Format internal branch targets as 4-digit lowercase hex (`0x0067`) matching the 4-digit offset column (`0067`).
  - Resolve direct-call relocation targets (`callq` on x86-64, `bl` on arm64) to the callee symbol name (e.g.
    `callq sum_to.0`, `bl sum_to.0`) instead of misleading pre-link `offset + 5` / `offset + 0`, while keeping
    `row.callee` (`u0:12 sum_to.0`) intact.
  - Format RIP-relative constant-pool reads explicitly (`0x00b0(%rip)` / `[rip+0x00b0]` or resolved RIP-relative) and
    use consistent hex immediates/displacements (`set_small_hex_numbers_in_decimal(false)`).
- G4. **Column spacing polish:** give `.mc-bytes` a `2ch` trailing gap (matching `.mc-offset` and `.mc-callee`),
  size `.rxm-pc` dynamically via `--mc-pc` (always at least 1ch trailing gap, including `pc >= 100`), and add a
  responsive extra gutter gap (`margin-inline-end: 2ch`, stepping down via `@container asm-listing` to `1ch` below
  `34rem` and `0ch` below `26rem`) so the `(offset, pc)` gutter separates cleanly from instructions on normal panes
  without wasting space on compact splits.
- G5. **Theme-aware `--tok-*` syntax colouring:** tokenize operands into registers (`--tok-operator`),
  immediates/offsets (`--tok-nat`), punctuation (`--tok-punct`), and symbols (`--tok-ident`), with mnemonics/directives
  in `--tok-keyword` and comments/offsets/pc/bytes in `--fg-dim`. Confirmed by the user after visual review; matching
  `--tok-*` syntax highlighting for `rxm` is tracked in the roadmap as a follow-up task.
- G6. **Listing-header `AT&T | Intel` switch:** move the `AT&T | Intel` syntax `radioGroup` out of the `⋯` menu onto
  the `LISTING` panel header row (`panel.actions`, below the view-header pickers), disabled with tooltip
  `"arm64 has one syntax"` when `arm64` is selected.

**Non-goals:**
- Changing Cranelift codegen flags, emitted bytes, or `crates/redextape-native/snapshots/*.clif`.
- Adding new colour literals outside `style.css`'s existing `--tok-*` / `--fg-dim` palette tokens.
- Reformatting `rxm` or `clif` listings.

**Anti-goals:**
- Breaking `CalleeLoads` indirect-call callee propagation in `crates/redextape-mc/src/lib.rs` (`movabsq`→`callq *%reg`,
  `ldr`→`.8byte`→`blr xN`).
- Exceeding the 1 MiB gzipped budget on `pkg-mc-x86-64/`.
- Breaking `AsmStepper` / Blink execution oracle agreement or `ts_bindings.rs` contract checks.

## Approaches considered

1. **Rust disassembler cleanup (`iced-x86` options + `SymbolResolver`, `arm64.rs` target formatting) + pure Web
   column/token rendering in `mc-view.ts` / `AsmPane` / `style.css` (chosen).** Keeps `McRow` wire schema unchanged (no
   TS binding churn, zero payload bloat), fixes semantic disassembly warts at the source (`redextape-mc`), and keeps
   column widths, mnemonic splitting, and `--tok-*` tokenisation pure and trivially toggleable on the Web side.
2. **Web-only regex rewriting without touching `redextape-mc`.** Rejected: cannot cleanly distinguish RIP-relative
   constant reads, Intel `short` jumps, or pre-link `callq` relocations from normal instructions without duplicating
   x86-64/arm64 decoding.

## Design summary

- **`crates/redextape-mc`:**
  - `x86.rs`: configure `set_show_branch_size(false)`, `set_small_hex_numbers_in_decimal(false)`,
    `set_rip_relative_addresses(true)` (with a small `SymbolResolver` resolving direct-call relocation sites to the
    callee symbol name, internal near branches to `0x{:04x}`, and RIP-relative constant targets to `0x{:04x}`).
  - `arm64.rs`: pad internal branch targets to `0x{:04x}`, and replace relocated `bl` targets with the callee symbol
    name (matching x86-64).
  - `lib.rs`: pass per-offset direct-call symbol map into `decode`, ensure `CalleeLoads` handles the updated `x86`/`arm64`
    text (e.g. `movabsq $0x0, %reg` and `ldr xN, 0x001c`), and keep `row.callee` unchanged.
- **`web/src/mc-view.ts`, `asm-pane.ts`, `style.css`:**
  - Add pure `splitAsm(text)` → `{ mnemonic, operands }`, `asmTokens(operands, target, syntax)`, and
    `mcListingMetrics(listing, syntax)` → `{ pcCh, bytesCh, mnemonicCh, instrCh }` (`instrCh` capped at `36`).
  - Render `<span class="mc-instr"><b class="mc-mnemonic">...</b><span class="mc-operands">...</span></span>` +
    `<span class="mc-callee">` with CSS custom properties `--mc-pc`, `--mc-bytes` (`margin-inline-end: 2ch`),
    `--mc-mnemonic`, and `--mc-instr`.
  - Style tokens via `--tok-keyword`, `--tok-operator`, `--tok-nat`, `--tok-punct`, `--tok-ident`, and `--fg-dim`.
  - Keep colouring cleanly isolated in a small block of `.mc-tok-*` CSS rules so reverting to monochrome (if the user
    prefers after seeing it) is a one-hunk change.
    *Amended 2026-12-05, the user's decision: the rxm, asm and llvm listings share one set of token classes,
    `.listing-tok-*` (`listing-tokens.ts`), so `.mc-tok-*` is gone and the mnemonic's colour and weight are
    `.listing-tok-mnemonic`'s; `.mc-mnemonic` keeps only its column. The colours are unchanged, and the block is still
    one hunk, now for all three listings.*
    *Amended 2026-12-06, the user's decision: a name (`.listing-tok-sym`), a call's target among them, takes weight
    600, as in the rxm and llvm listings: the default code face, Hack, has regular and bold only and draws 500 as
    regular, so a name at 500 read as plain text.*
