# Signed Ints PR 2: Binary & Unary TM ZigZag Gadgets + TM Decoder Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement ZigZag-encoded 64-bit signed integer lowering and execution on both Binary and Unary Turing machines, extend `SlotMap` to 0–3 spare slots, document the ZigZag tape representation for independent readers, and verify full parity across gadget, aliasing, delimiter-safety, width-fitting, compound-decode, and foreign-reader tests.

**Architecture:** Add `zigzag_encode` beside `zigzag_decode` in `tm/rxm.rs`, extend `Encoding` with `signed_arith`, `nat_to_int`, and `int_to_nat` (while reusing `Encoding::compare` for `IEq..=IGe`), and grow `SlotMap` to allocate 0, 1, 2 (`IAdd`/`ISub`), or 3 (`IMul`/`IDiv`/`IMod`) encoding-agnostic spare slots. Binary implements O(1)-state single-pass ZigZag ↔ two's-complement `IAdd`/`ISub` over `W_ACC` and 3-spare sign-magnitude `IMul`/`IDiv`/`IMod` over its existing unsigned gadgets; Unary mirrors the 2/3-spare sign-magnitude design over its existing mark/monus/mul/div gadgets with first-rule overflow guards.

**Tech Stack:** Rust (`redextape-core`, `cargo-nextest`, `proptest`), existing TM builder/simulator/decoder/header harness.

**Spec:** [2026-12-17-signed-ints-design.md](../specs/2026-12-17-signed-ints-design.md) (§5.1, §5.4, §6.1–§6.5, §11, §12 PR 2)

## Global Constraints

- Workspace clippy runs with `-D warnings` and denies `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented` in library code (`todo!`/`unimplemented!` are banned everywhere including tests). Never pass `--no-verify` on commit.
- Source comments explain *why* only; never cite `file:line` (`scripts/check-citations.sh`) or history (`scripts/check-comments.mjs`).
- Do not add dead code before its first caller (`zigzag_encode` lands in Task 1 alongside its first caller in `lower_tm.rs`).
- `SlotMap` remains encoding-agnostic (`n_slots` is identical across `Unary` and `Binary`) and byte-for-byte unchanged for every `Nat`-only program (`0` or `1` spare).
- `HEADER_VERSION` stays `1` and `REDUCED_HEADER_VERSION` stays `2`; existing `.tm` fixtures (`list_1_2.tm`, `list_1_2_binary.tm`) must remain byte-for-byte unchanged.
- Every rule that writes a non-`#` symbol to `REG`, `BOX`, or fixed-width `WORK` must read an explicit field symbol (never a wildcard), so `tests/common/mod.rs::unsafe_rules` passes statically. Every Unary state routing to `b.overflow()` must put that rule FIRST (`assert_guards_are_first`).
- All commands below run inside `.claude/worktrees/signed-ints` on branch `signed-ints-pr2` (stacked on `signed-ints-pr1` `a9f4f279`).

## Review Focus

1. **Degenerate and 1-bit widths (`width == 0` and `width == 1`):** Every signed Binary and Unary gadget must stay total at `width == 0` (routing cleanly to `b.overflow()`) and exact at `width == 1` (`Binary`: `v ∈ {-1, 0}`, including `(-1)+(-1)`, `0-(-1)`, `(-1)*(-1)`, `(-1)/(-1)`, `(-1)%(-1)`, `NatToInt(1)` all overflowing, `(-1)-(-1) == 0`, `(-1)*0 == 0`, `IntToNat(-1)` spinning; `Unary`: only `0` fits) (pinned in Tasks 1, 2, and 3).
2. **`i64::MIN` and `-2^{w-1}` overflow boundaries:** `(-8)+(-1)`, `7+1`, `0-(-8)`, `(-8)*(-1)`, `(-8)/(-1)`, `(-8)%(-1)` overflow at Binary `width == 4` (with `(-8)%(-1)` auto-fitting to `width == 8` -> `0` under `run_tm_fitted`), and `i64::MAX+1`, `i64::MIN-1`, `0-i64::MIN`, `i64::MIN*-1`, `i64::MIN/-1`, `i64::MIN%-1`, `NatToInt(i64::MAX as u64 + 1)` overflow at Binary `width == 64` (pinned in Tasks 1 and 3).
3. **Canonical zero (`-0` normalization) and fault-spin vs overflow separation:** `(-3)*0`, `0*(-3)`, `(-1)/2`, `(-4)%2`, `(-3)-(-3)`, and `(-3)+3` produce canonical ZigZag `0` (never `1`); `IDiv`/`IMod` by `0` and `IntToNat(v < 0)` spin to `HitCap` and never route to `b.overflow()` (pinned in Tasks 1, 2, and 3).
4. **Register aliasing (`rd == ra`, `rd == rb`, `rd == ra == rb`) and `Nat`-only slot preservation:** All signed ops and conversions match `run_rxm` for every `(rd, ra, rb)` aliasing triple across both encodings; `IEq`/`INe` with `rd == ra || rd == rb` route through `writes_through_spare`; `Nat`-only programs keep their exact prior `n_slots` (pinned in Tasks 1, 2, and 3).
5. **Delimiter safety, guard-rule ordering, and non-pointer `Int` heads in `List<Int>`:** Static `unsafe_rules` and per-step `reg_bank_is_well_formed` pass across all signed instructions in `tm_exhaustive_bank_safety`, Unary's `every_guard_rule_is_first_in_its_state` covers `signed_arith` and `nat_to_int`, and `result_heap_runs` on `List<Int>` containing `-1` (`zz(-1) = 1`) does not follow the element word as a heap pointer (pinned in Tasks 2 and 3).

---

### Task 1: `zigzag_encode`, `Encoding` Signed Seam, `SlotMap` 0–3 Spares, `lower_tm` Wiring, and `Binary` ZigZag Gadgets

**Files:**
- Modify: `crates/redextape-core/src/tm/rxm.rs` (`zigzag_encode` beside `zigzag_decode`)
- Modify: `crates/redextape-core/src/tm/encoding.rs` (`Encoding` trait: `signed_arith`, `nat_to_int`, `int_to_nat`, `compare` doc)
- Modify: `crates/redextape-core/src/tm/lower_tm.rs` (`mul_count_unrepresentable`, `div_count_unrepresentable`, `SlotMap`, `writes_through_spare`, `is_signed_arith`, `lower_tm_all` dispatch, unit tests)
- Modify: `crates/redextape-core/src/tm/encoding/binary.rs` (module doc + Binary ZigZag gadgets for `IEq..=IGe`, `IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `NatToInt`, `IntToNat`)
- Modify: `crates/redextape-core/src/tm/encoding/unary.rs` (temporary compiling overflow-guard arms for `signed_arith`, `nat_to_int`, `int_to_nat`, and `compare(IEq..=IGe)`, replaced in Task 2)
- Modify: `crates/redextape-core/tests/tm_encoding.rs` (`impl Encoding for Unbounded` delegations)
- Modify: `crates/redextape-core/tests/tm_binary_gadgets.rs` (Binary signed gadget tests)

**Interfaces:**
- Produces:
  - `tm::rxm::zigzag_encode(v: i64) -> u64` (`((v << 1) ^ (v >> 63)).cast_unsigned()`, inverse of `zigzag_decode`)
  - `Encoding::signed_arith(&self, b: &mut Builder, entry: StateId, exit: StateId, op: BinOp, ra: Slot, rb: Slot, rd: Slot, spares: &[Slot])` (precondition: `spares.len() >= 2` for `IAdd`/`ISub`, `>= 3` for `IMul`/`IDiv`/`IMod`, each spare distinct from `ra`, `rb`, `rd`)
  - `Encoding::nat_to_int(&self, b: &mut Builder, entry: StateId, exit: StateId, rs: Slot, rd: Slot)` (safe when `rd == rs`)
  - `Encoding::int_to_nat(&self, b: &mut Builder, entry: StateId, exit: StateId, rs: Slot, rd: Slot)` (safe when `rd == rs`)
  - `Encoding::compare` accepting `IEq | INe | ILt | ILe | IGt | IGe` (same precondition: `IEq`/`INe` require `rd` distinct from `ra`/`rb`; `ILt..=IGe` allow any aliasing)
  - `SlotMap` with `spares: u32` (`0..=3`), `spare(&self) -> Option<Slot>`, and `spare_slots(&self) -> Vec<Slot>`

- [ ] **Step 1: Write failing tests for `zigzag_encode`, `SlotMap` 0–3 spares, `lower_tm` guards, and Binary signed gadgets**

Add unit/integration tests in:
- `crates/redextape-core/src/tm/rxm.rs`: `zigzag_encode_decode_roundtrip_boundaries` checking `[0, -1, 1, -2, 2, -8, 7, i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX]` with exact values (`0 -> 0`, `-1 -> 1`, `1 -> 2`, `-2 -> 3`, `i64::MAX -> u64::MAX - 1`, `i64::MIN -> u64::MAX`) and `zigzag_decode(zigzag_encode(v)) == v`.
- `crates/redextape-core/src/tm/lower_tm.rs`:
  - `slot_map_allocates_zero_to_three_spares` verifying `Nat`-only without aliasing -> 0 spares, `IEq` with `rd == ra` -> 1 spare, `IAdd`/`ISub` -> 2 spares, `IMul`/`IDiv`/`IMod` -> 3 spares, and `IAdd` + `IMul` -> 3 spares.
  - `signed_mul_and_div_count_toward_refusal_caps` verifying `MAX_MUL_INSTRS + 1` `IMul`s and `MAX_DIV_INSTRS + 1` mixed `IDiv`/`IMod`s return `None` from `lower_tm_guarded`.
  - `binary_signed_rxm_end_to_end` lowering and running an RXM program with `LiInt`, `IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `ILt`, `NatToInt`, `IntToNat` on `Binary::at(8)` and decoding `Value::Int` via `decode_tape_ty`.
- `crates/redextape-core/tests/tm_binary_gadgets.rs`:
  - `signed_comparisons_match_i64_at_width_4`: exhaustive 256-pair sweep (`a, b ∈ -8..=7`) for `IEq`, `INe`, `ILt`, `ILe`, `IGt`, `IGe`, plus aliasing `rd == ra` / `rd == rb` on `ILt..=IGe`.
  - `signed_add_and_sub_match_i64_at_width_4_and_boundaries`: exhaustive 256-pair sweep at width 4 (exact value or `Overflow` when outside `-8..=7`), aliasing `rd == ra`, `rd == rb`, `rd == ra == rb`, width-1 exhaustive 4-pair sweep (`-1, 0`), width-0 overflow totality, and width-64 boundaries (`i64::MAX + 1`, `i64::MIN - 1`, `0 - i64::MIN` -> `Overflow`; `i64::MIN + i64::MAX == -1`; `i64::MIN + 0 == i64::MIN`).
  - `signed_mul_div_mod_match_i64_at_width_4_and_boundaries`: exhaustive 256-pair sweep at width 4 (with 3 spares) checking exact truncating division/remainder, `-0` normalization (`(-3)*0 == 0`, `(-1)/2 == 0`, `(-4)%2 == 0`), `(-8)*1 == -8`, `1*(-8) == -8`, `(-8)*(-1)`, `(-8)/(-1)`, `(-8)%(-1)` -> `Overflow`, div/mod by `0` -> `HitCap` (not `Overflow`), width-1 4-pair sweep, width-0 overflow totality, and width-64 `i64::MIN * -1`, `i64::MIN / -1`, `i64::MIN % -1` -> `Overflow`.
  - `nat_to_int_and_int_to_nat_boundaries`: width-4 full sweep (`NatToInt` 0..=7 -> `2n`, 8..=15 -> `Overflow`; `IntToNat` even `2n` -> `n`, odd `-8..=-1` -> `HitCap`), `rd == rs` aliasing, width-1 and width-0 totality, and width-64 `NatToInt(i64::MAX as u64)` -> `u64::MAX - 1`, `NatToInt(i64::MAX as u64 + 1)` -> `Overflow`, `IntToNat(zz(-1))` -> `HitCap`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib zigzag_encode_decode`
Expected: FAIL to compile (`zigzag_encode`, `signed_arith`, `nat_to_int`, `int_to_nat` not defined).

- [ ] **Step 3: Implement `zigzag_encode`, `Encoding` seam, `SlotMap`/`lower_tm`, `Unbounded` delegations, and `Binary` ZigZag gadgets**

1. **`tm/rxm.rs`:** Add `pub(crate) const fn zigzag_encode(v: i64) -> u64 { ((v << 1) ^ (v >> 63)).cast_unsigned() }` beside `zigzag_decode`.
2. **`tm/encoding.rs`:** Add `signed_arith`, `nat_to_int`, and `int_to_nat` to `Encoding`, and document `IEq..=IGe` on `compare`.
3. **`tm/lower_tm.rs`:**
   - Extend `mul_count_unrepresentable` to `BinOp::Mul | BinOp::IMul` and `div_count_unrepresentable` to `BinOp::Div | BinOp::Mod | BinOp::IDiv | BinOp::IMod`.
   - Update `writes_through_spare` to include `BinOp::IEq | BinOp::INe` alongside `Eq | Ne`.
   - Replace `SlotMap.spare: bool` with `spares: u32`: `0` default, `.max(1)` when `writes_through_spare`, `.max(2)` on `IAdd | ISub`, `.max(3)` on `IMul | IDiv | IMod`. Expose `spare(&self) -> Option<Slot>` and `spare_slots(&self) -> Vec<Slot>` (`base..base+spares`).
   - Add `is_signed_arith(op: BinOp) -> bool` for `IAdd | ISub | IMul | IDiv | IMod`.
   - In `lower_tm_all`: replace the PR 1 refusal arms for `LiInt`, `NatToInt`, `IntToNat`, and signed `BinOp`s with `enc.write_literal(..., zigzag_encode(*v), ...)`, `enc.nat_to_int(...)`, `enc.int_to_nat(...)`, `enc.signed_arith(..., &spares)` (for `IAdd..=IMod`), and `enc.compare(...)` (for `IEq..=IGe`, using `dst_of(*rd)`).
4. **`tm/encoding/binary.rs`:**
   - Update module doc to document ZigZag representation for `Int` (`zz(v) = (v << 1) ^ (v >> 63)`, range `-2^{w-1}..=2^{w-1} - 1`, LSB = sign bit).
   - Guard `self.width == 0` -> `b.overflow()` at the top of signed `compare` (`ILt..=IGe`), `signed_arith`, `nat_to_int`, and `int_to_nat`.
   - **`compare` (`IEq..=IGe`):** Route `IEq`/`INe` to `Eq`/`Ne`. For `ILt..=IGe`, peek `ra[0]` and `rb[0]` (read-only, rewinding home on every branch): `(1, 0)` writes `1` for `ILt`/`ILe` else `0`; `(0, 1)` writes `0` for `ILt`/`ILe` else `1`; `(0, 0)` delegates to `self.compare(unsigned_op, ra, rb, rd)`; `(1, 1)` delegates to `self.compare(reversed_op, ra, rb, rd)`.
   - **`IAdd` / `ISub` (single-pass O(1)-state ZigZag ↔ two's complement):**
     - Pass 1 (`zz_to_twos_acc`): read `ra[0]` into `neg_a ∈ {0, 1}`, step `REG` right onto `ra[1]` (or `SEP` at `w == 1`), loop over `BITS` writing `ra[i+1] ^ neg_a` to `W_ACC[i]`, then on `REG == SEP` write `neg_a` to `W_ACC[w-1]` (explicit `BITS` read on `WORK`), step `REG` `L`, rewind both.
     - Pass 2 (`ripple_signed_acc`): read `rb[0]` into `neg_b`, set `xor_b = neg_b ^ is_sub` and initial `carry = is_sub` (4 states `(xor_b, carry)`). Loop over `BITS` adding `W_ACC[i] + (rb[i+1] ^ xor_b) + carry`. On `REG == SEP` (at MSB `W_ACC[w-1]`), add `W_ACC[w-1] + xor_b + carry`: if `carry_in != carry_out` route to `b.overflow()`, else write sum bit to `W_ACC[w-1]`, step `REG` `L`, rewind both.
     - Pass 3 (`twos_acc_to_zz`): scan `W_ACC` right to `SEP`, step `L` to read `sign = W_ACC[w-1]`, rewind `WORK`. Seek `W_ACC[0]` and `rd[0]`, write `sign` to `rd[0]`, advance `REG` `R`, loop over `BITS` writing `W_ACC[i] ^ sign` to `rd[i+1]`, stop on `REG == SEP`, step `REG` `L`, rewind both.
   - **`IMul` / `IDiv` / `IMod` (3-spare sign-magnitude):**
     - Helper `zz_to_abs(ra -> dst)`: read `s = ra[0]`, advance `REG` `R`, ripple `(ra >> 1) + s` into `W_ACC` (`c0`/`c1`, writing `carry` at MSB on `REG == SEP`), rewind, copy `W_ACC -> dst`.
     - For `IMod` only, before Step 1: check `branch_on_all_ones(REG, ra)` AND `branch_on_equals_one(REG, rb)` (both O(1) states, total for `w >= 1`) -> route to `b.overflow()`.
     - Step 1: Peek `ra[0]` and `rb[0]`, write `s_res` (`s_a ^ s_b` for `IMul`/`IDiv`, `s_a` for `IMod`) into `spares[2]`.
     - Step 2: `zz_to_abs(ra -> spares[0])`, `zz_to_abs(rb -> spares[1])`.
     - Step 3: Run one `self.arith(b, ..., unsigned_op, spares[0], spares[1], rd)`.
     - Step 4: `branch_on_zero(REG, spares[2])`:
       - `s_res == 0`: `copy_field(rd -> W_ACC)`, `shift_left_acc`, `copy_field(W_ACC -> rd)`.
       - `s_res == 1`: `branch_on_zero(REG, rd, exit, neg_nz)` (normalizes `-0`); `neg_nz`: `copy_field(rd -> W_ACC)`, `dec_acc`, `shift_left_acc`, `set_digit(WORK, W_ACC, 0, MARK)`, `copy_field(W_ACC -> rd)`.
   - **`nat_to_int`:** `copy_field(rs -> W_ACC)`, `shift_left_acc`, `copy_field(W_ACC -> rd)`.
   - **`int_to_nat`:** Seek `rs[0]`: on `MARK` -> self-looping `fault` state; on `ZERO` -> advance `REG` `R`, copy `rs[1..w]` to `W_ACC[0..w-1]`, write `ZERO` to `W_ACC[w-1]` on `REG == SEP`, rewind both, `copy_field(W_ACC -> rd)`.
5. **`tm/encoding/unary.rs`:** Add temporary `b.add_rule(entry, RuleSpec::new(), b.overflow())` arms for `signed_arith`, `nat_to_int`, `int_to_nat`, and `compare(IEq..=IGe)` so the workspace compiles cleanly (replaced in Task 2).
6. **`tests/tm_encoding.rs`:** Delegate `signed_arith`, `nat_to_int`, and `int_to_nat` to `self.0` in `impl Encoding for Unbounded`.

- [ ] **Step 4: Run tests and clippy**

Run:
```bash
cargo nextest run -p redextape-core --lib
cargo nextest run -p redextape-core --test tm_binary_gadgets --test tm_encoding
cargo clippy --workspace --all-targets -- -D warnings
```
Expected: All pass with 0 warnings.

- [ ] **Step 5: Commit Task 1**

```bash
git add docs/superpowers/plans/2026-12-17-signed-ints-pr2.md crates/
git commit -m "Add Binary TM ZigZag gadgets, SlotMap spares and Encoding signed seam"
```

---

### Task 2: `Unary` TM ZigZag Signed Gadgets and Guard-Order Verification

**Files:**
- Modify: `crates/redextape-core/src/tm/encoding/unary.rs` (module doc, `branch_on_parity`, `unary_zz_to_abs`, `unary_abs_to_zz`, `compare(IEq..=IGe)`, `signed_arith`, `nat_to_int`, `int_to_nat`, unit tests)

**Interfaces:**
- Consumes: `Encoding::{signed_arith, nat_to_int, int_to_nat, compare}` trait definitions from Task 1, `tm::rxm::{zigzag_encode, zigzag_decode}` in tests.
- Produces: Complete `Unary` implementations of `compare(IEq..=IGe)`, `signed_arith(IAdd..=IMod)`, `nat_to_int`, and `int_to_nat`, plus documented ZigZag representation for `Int` in `unary.rs`'s module doc.

- [ ] **Step 1: Write failing unit tests for Unary signed gadgets and guard ordering**

Add unit tests in `crates/redextape-core/src/tm/encoding/unary.rs`:
- `signed_comparisons_match_i64`: exhaustive sweep over all representable values at `Unary::at(8)` (`-4..=3`) for `IEq`, `INe`, `ILt`, `ILe`, `IGt`, `IGe`, plus aliasing `rd == ra` / `rd == rb` on `ILt..=IGe`.
- `signed_add_and_sub_match_i64_and_overflow`: exhaustive sweep at `Unary::at(8)` (`-4..=3`, with 2 spares) verifying exact values or `Overflow` when `zz(res) >= 8`, `-0` normalization (`(-3)+3 == 0`, `(-2)-(-2) == 0`), `rd == ra`/`rd == rb`/`rd == ra == rb`, and `width == 0`/`width == 1` totality.
- `signed_mul_div_mod_match_i64_and_faults`: exhaustive sweep at `Unary::at(8)` (`-4..=3`, with 3 spares) verifying exact `IMul`/`IDiv`/`IMod`, overflow when `zz(res) >= 8` (including `(-3)*2` where `|a|*|b| = 6 < 8` but `zz(-6) = 11 >= 8`), `-0` normalization (`(-3)*0`, `0*(-3)`, `(-1)/2`, `(-4)%2`), and div/mod by `0` spinning (`HitCap`, not `Overflow`).
- `nat_to_int_and_int_to_nat_unary`: full sweep at `Unary::at(8)` (`NatToInt` `0..=3` -> `2n`, `4..=7` -> `Overflow`; `IntToNat` `0, 2, 4, 6` -> `0..=3`, `1, 3, 5, 7` -> `HitCap`), plus `rd == rs` aliasing and `width == 0` overflow.
- Extend existing `every_guard_rule_is_first_in_its_state` to also check `enc.signed_arith(..., BinOp::IAdd, 0, 1, 2, &[3, 4])`, `enc.signed_arith(..., BinOp::IMul, 0, 1, 2, &[3, 4, 5])`, and `enc.nat_to_int(..., 0, 1)`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib tm::encoding::unary::tests::signed_`
Expected: FAIL (Task 1's temporary overflow stubs route every signed call to `overflow`).

- [ ] **Step 3: Implement Unary ZigZag gadgets and module doc in `tm/encoding/unary.rs`**

1. **Module doc:** Document ZigZag encoding for `Int` in both REG fields (`zz(v) < width`, range `-(width/2)..=(width-1)/2`) and HEAP words (variable-length `zz(v)` `MARK` runs), stating the formula `zz(v) = 2v` for `v >= 0` and `-2v - 1` for `v < 0` (and inverse `v = u/2` for even `u`, `-((u+1)/2)` for odd `u`).
2. **Guard `self.width == 0` -> `b.overflow()`** at the top of signed `compare` (`ILt..=IGe`), `signed_arith`, `nat_to_int`, and `int_to_nat`.
3. **`branch_on_parity(b, entry, slot, if_even, if_odd, label)`:** Seek `slot`, alternate `even`/`odd` states on `MARK`, exit on `BLANK` (rewinding `REG` home on both exits).
4. **`compare` (`IEq..=IGe`):** Route `IEq`/`INe` to `Eq`/`Ne`. For `ILt..=IGe`, branch on parity of `ra` and `rb` and apply the 4-way dispatch reusing `self.write_literal` (cross-sign) and `self.compare` (same-sign, reversed for negative-negative).
5. **`unary_zz_to_abs(b, from, src, dst, if_nonneg, if_neg, label)`:** Clear `WORK`, scan `src` in pairs (`even`/`odd`), write 1 `WORK` mark per pair plus 1 trailing mark on odd `BLANK`, rewind `REG` and `WORK`, flush `WORK` into `dst` via `append_work_to_field`, and route to `if_nonneg` or `if_neg`.
6. **`unary_abs_to_zz(b, from, neg: bool, rd, label) -> StateId`:** Seek and blank `rd`'s window back to `rd[0]`, then write `2m` (`!neg`) or `0` / `2m - 1` (`neg`) marks directly from `WORK` into `rd` using `wr1`/`wr2` (and `first` for `neg` to normalize `m == 0` and emit 1 mark for the first unit). Every writing state puts `on(REG, Some(SEP), None, Move::S) -> overflow` as its FIRST rule and reads explicit `REG == BLANK` when writing `MARK`. Rewind `REG` and `WORK` home.
7. **`signed_arith`:**
   - `IAdd` / `ISub` (uses `spares[0]`, `spares[1]`): decode `ra -> sp1`, `rb -> sp2` into the 4 sign combinations; swap `(pos, neg)` on `b` for `ISub` (no special case needed for `b == 0`). Same sign: `WORK <- sp1 + sp2` -> `unary_abs_to_zz(s_a, rd)`. Opposite sign: compute `WORK <- monus(sp2, sp1)`; if `WORK == MARK`, `WORK` already holds `|b| - |a|` -> `unary_abs_to_zz(s_b_eff, rd)`; if `WORK == BLANK`, compute `WORK <- monus(sp1, sp2)` -> `unary_abs_to_zz(s_a, rd)`.
   - `IMul` / `IDiv` / `IMod` (uses `spares[0..3]`): decode `ra -> sp1`, `rb -> sp2`, write `s_res` (`s_a ^ s_b` for `IMul`/`IDiv`; `s_a` for `IMod`) to `sp3`; run one `self.arith(unsigned_op, sp1, sp2, rd)`; branch on `self.jz(sp3)` -> `copy_field_to_work(rd)` -> `unary_abs_to_zz(false/true, rd)`.
8. **`nat_to_int`:** `copy_field_to_work(rs)` -> `append_field_to_work(rs)` -> `append_work_to_field(rd)`.
9. **`int_to_nat`:** Clear `WORK`, scan `rs` in pairs writing 1 `WORK` mark per pair; odd trailing `BLANK` -> self-looping `fault` state (`HitCap`); even `BLANK` -> rewind `REG`/`WORK` -> `append_work_to_field(rd)`.

- [ ] **Step 4: Run tests and clippy**

Run:
```bash
cargo nextest run -p redextape-core --lib
cargo clippy --workspace --all-targets -- -D warnings
```
Expected: All pass with 0 warnings.

- [ ] **Step 5: Commit Task 2**

```bash
git add crates/redextape-core/src/tm/encoding/unary.rs
git commit -m "Add Unary TM ZigZag signed arithmetic, comparison and conversion gadgets"
```

---

### Task 3: Cross-Encoding Decode, Header, Repeated-Register, Bank-Safety, and Width-Equivalence Verification

**Files:**
- Modify: `crates/redextape-core/src/tm/decode.rs` (compound `List<Int>` ZigZag decode + `result_heap_runs` tests)
- Modify: `crates/redextape-core/src/tm/header.rs` (`result Int` and `result List<Int>` round-trip & token-class tests)
- Modify: `crates/redextape-core/tests/tm_repeated_registers.rs` (`spares_needed` 0–3 in `only_the_listed_shapes_add_a_field`, signed repeated-register agreement tests across Unary & Binary)
- Modify: `crates/redextape-core/tests/tm_exhaustive_bank_safety.rs` (add signed ops, `LiInt`, `NatToInt`, `IntToNat` to `BIN_OPS`, `alphabet`, and seeded 2-instruction sweep)
- Modify: `crates/redextape-core/tests/tm_width_equivalence.rs` (Core-level signed auto-fit == pinned-64, width-0/1 totality, and `(-8) % (-1)` / `i64::MIN % -1` width-fitting tests)

**Interfaces:**
- Consumes: Both `Unary` and `Binary` signed gadgets from Tasks 1–2, `SlotMap` 0–3 spares, `decode_tape_*` (`SignedRepr::ZigZag`), `result_heap_runs`, `run_tm_fitted`.
- Produces: Complete cross-encoding verification coverage listed in spec §11 and §12 PR 2.

- [ ] **Step 1: Add compound `List<Int>` decode tests (`tm/decode.rs`) and `Int` header tests (`tm/header.rs`)**

- In `crates/redextape-core/src/tm/decode.rs`:
  - `compound_list_of_ints_decodes_zigzag_under_both_encodings`: run an RXM program building `[-1, 0, 1, -2]` via `LiInt` + `Cons` under both `Unary::at(16)` and `Binary::at(8)` (and `[i64::MIN, i64::MAX]` under `Binary::default()`), asserting `decode_tape_reason`, `decode_tape_ty`, `decode_tape_ty_opaque`, and `decode_tape_ty_file_reason` all return the exact `Value::Cons(Value::Int(..), ..)` list.
  - `result_heap_runs_treats_int_list_elements_as_leaves`: verify `result_heap_runs` on `[-1, 2]` (`zz(-1) = 1`, which numerically equals cell pointer 1) highlights only the 2 spine cells without treating the `Int` head as a pointer.
- In `crates/redextape-core/src/tm/header.rs`:
  - `int_and_list_int_headers_round_trip_at_version_1`: assert `HEADER_VERSION == 1`, `REDUCED_HEADER_VERSION == 2`, and `TmHeader` with `Ty::Int` and `Ty::List(Box::new(Ty::Int))` prints (`result Int`, `result List<Int>`), classifies `Int` as `TokenClass::Ident`, and parses back identically.

- [ ] **Step 2: Update `tests/tm_repeated_registers.rs` for 0–3 spares and signed aliasing agreement**

- Update `needs_the_spare` -> `spares_needed(i: &Instr) -> u32` (`3` for `IMul`/`IDiv`/`IMod`, `2` for `IAdd`/`ISub`, `1` for `Div`/`Eq`/`Ne`/`IEq`/`INe` with `d == a || d == b`, `Mod` with `d == b`, `Mul` with `d == a && d == b`, `Box`/`BoxGet` with `d == s`, `0` otherwise), include all 22 `BinOp`s plus `LiInt`/`NatToInt`/`IntToNat` in `only_the_listed_shapes_add_a_field`, and keep exact count assertions.
- Add signed repeated-register tests (`signed_iadd_matches_rxm`, `signed_isub_matches_rxm`, `signed_imul_matches_rxm`, `signed_idiv_matches_rxm`, `signed_imod_matches_rxm`, `signed_comparisons_match_rxm`, `signed_conversions_match_rxm`) running every `(rd, ra, rb)` triple (or `(rd, rs)` pair) over representative signed values (including negative, zero, positive, and overflow/fault cases) on both `Unary` and `Binary`, comparing all 4 registers (converting signed register values through `zigzag_encode`) against `run_rxm`!
- Add a billing check extending `the_copy_belongs_to_its_instruction` to `IEq` with `rd == ra` and `IAdd`/`IMul` so all signed states belong to their instruction (only `halt` and `overflow` unbilled).

- [ ] **Step 3: Extend `tests/tm_exhaustive_bank_safety.rs` and `tests/tm_width_equivalence.rs`**

- In `tests/tm_exhaustive_bank_safety.rs`:
  - Add `BinOp::IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `ILt` to `BIN_OPS` (keeping `Eq`/`Ne`/`IEq`/`INe` represented; add `IEq` if not already covered by `Eq`).
  - Add `Instr::LiInt(d, v)` (small boundary signed literals relative to encoding capacity: `0`, `-1`, `1`, fit-edge, overflow-edge), `Instr::NatToInt(d, s)`, and `Instr::IntToNat(d, s)` to `alphabet`, and include `Instr::LiInt(..)` in `every_seeded_two_instruction_program_keeps_the_bank_well_formed`'s seed predicate (keeping both loops in sync for `expected`). Keep runtime fast (verify `every_single_instruction_*` and `every_seeded_two_instruction_*` complete in a few seconds).
- In `tests/tm_width_equivalence.rs`:
  - Add `signed_core_auto_fit_agrees_with_pinned_64_and_is_total_at_degenerate_widths`: construct Core programs covering signed add/sub/mul/div/mod/cmp, `(-8) % (-1)` (auto-fits Binary from width 4 -> 8 and decodes `Value::Int(0)`), `i64::MIN % -1` (returns `TmRun::Overflow` on Binary and Unary), `int(7)` / `nat(3)` / `nat(-1)` (`HitCap`), and assert:
    - `run_tm_fitted` agrees with pinned `MAX_FIELD_WIDTH` under both `Unary` and `Binary` whenever values fit.
    - Pinning `ODD_WIDTHS` (including `0` and `1`) never panics or corrupts banks.

- [ ] **Step 4: Run all TM integration and lib tests**

Run:
```bash
cargo nextest run -p redextape-core --lib
cargo nextest run -p redextape-core --test tm_repeated_registers --test tm_exhaustive_bank_safety --test tm_width_equivalence --test tm_static_delimiter_safety --test tm_bank_invariant
cargo clippy --workspace --all-targets -- -D warnings
```
Expected: All pass with 0 warnings.

- [ ] **Step 5: Commit Task 3**

```bash
git add crates/redextape-core/src/tm/decode.rs crates/redextape-core/src/tm/header.rs crates/redextape-core/tests/tm_repeated_registers.rs crates/redextape-core/tests/tm_exhaustive_bank_safety.rs crates/redextape-core/tests/tm_width_equivalence.rs
git commit -m "Test TM signed decoding, aliasing, bank safety and width fitting"
```

---

### Task 4: Signed `.tm` Fixture, `regen_fixtures`, `tm_header` Drift Pin, `tm_foreign_reader` Test, and Full PR 2 Gate

**Files:**
- Modify: `crates/redextape-core/examples/regen_fixtures.rs` (generate `tests/fixtures/list_neg1_2.tm` from Core `cons(1 - 2, cons(2, nil))` with `Ty::List(Box::new(Ty::Int))`)
- Create: `crates/redextape-core/tests/fixtures/list_neg1_2.tm` (generated via `cargo run --example regen_fixtures -p redextape-core`)
- Modify: `crates/redextape-core/tests/tm_header.rs` (add `a_signed_tm_file_becomes_a_value_with_nothing_but_the_file` and `the_signed_fixture_is_what_the_compiler_emits`)
- Modify: `crates/redextape-core/tests/tm_foreign_reader.rs` (add doc-derived `decode_zigzag` and `foreign_reader_decodes_signed_list_neg1_2`)

**Interfaces:**
- Consumes: `tm/encoding/unary.rs` and `tm/encoding/binary.rs` module docs (Tasks 1–2), `run_tm_described`, `print_tm_with`, `decode_tape_ty`.
- Produces: Checked-in signed `.tm` fixture, drift test, and independent doc-only foreign-reader proof (§6.5).

- [ ] **Step 1: Add signed fixture generation to `examples/regen_fixtures.rs` and generate `list_neg1_2.tm`**

In `crates/redextape-core/examples/regen_fixtures.rs`, add a helper `write_core_fixture(core: &Core, ty: Ty, kind: EncodingKind, relative_path: &str)` and emit `tests/fixtures/list_neg1_2.tm` (Unary) for `Core::Cons(Core::BinOp(BinOp::ISub, Core::Int(1), Core::Int(2)), Core::Cons(Core::Int(2), Core::Nil))` with `Ty::List(Box::new(Ty::Int))` (result `[-1, 2]`). Run `cargo run --example regen_fixtures -p redextape-core` and verify `git diff` shows `list_1_2.tm` and `list_1_2_binary.tm` are completely untouched.

- [ ] **Step 2: Add drift/decode tests in `tests/tm_header.rs` and independent ZigZag reader test in `tests/tm_foreign_reader.rs`**

- In `crates/redextape-core/tests/tm_header.rs`:
  - `a_signed_tm_file_becomes_a_value_with_nothing_but_the_file`: loads `fixtures/list_neg1_2.tm`, simulates from `h.init(m.tapes)`, decodes with `decode_tape_ty(&tapes, &h.result, &*h.encoding())`, asserts `Some(Value::Cons(Box::new(Value::Int(-1)), Box::new(Value::Cons(Box::new(Value::Int(2)), Box::new(Value::Nil)))))`.
  - `the_signed_fixture_is_what_the_compiler_emits`: rebuilds the same Core `cons(1 - 2, cons(2, nil))` under `EncodingKind::Unary` and asserts `print_tm_with(&d.machine, &d.header) == include_str!("fixtures/list_neg1_2.tm")`.
- In `crates/redextape-core/tests/tm_foreign_reader.rs`:
  - Add `decode_zigzag(u: u64) -> i64` derived strictly from `tm/encoding/unary.rs`'s module doc (even `u -> (u / 2) as i64`, odd `u -> -(((u + 1) / 2) as i64)`).
  - Add `foreign_reader_decodes_signed_list_neg1_2` reading `fixtures/list_neg1_2.tm`, simulating with the foreign `run`, decoding the heap list with `decode_unary_nat` / `decode_unary_heap` / `decode_list`, applying `decode_zigzag`, and asserting `vec![-1i64, 2i64]`.

- [ ] **Step 3: Stage new fixture and run full PR 2 verification gate**

Run (staging `list_neg1_2.tm` first because static `check-*` scripts walk `git ls-files`):
```bash
git add crates/redextape-core/tests/fixtures/list_neg1_2.tm
cargo nextest run -p redextape-core --test tm_header --test tm_foreign_reader
scripts/check-all.sh --no-llvm --no-browser
```
Expected: All Rust workspace tests, clippy, and static repo checks (`check-comments.mjs`, `check-citations.sh`, `check-doc-figures.sh`, etc.) pass with exit code 0.

- [ ] **Step 4: Commit Task 4 and update handoff**

```bash
git add crates/redextape-core/examples/regen_fixtures.rs crates/redextape-core/tests/fixtures/list_neg1_2.tm crates/redextape-core/tests/tm_header.rs crates/redextape-core/tests/tm_foreign_reader.rs
git commit -m "Add signed TM fixture and foreign-reader ZigZag verification"
```
Then update `~/.local/state/agents/redextape/signed-ints/handoff.md` with PR 2's completed status, commit list, verification summary, and PR 3 next action.
