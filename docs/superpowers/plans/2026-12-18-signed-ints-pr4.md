# Signed Ints PR 4: Native (`clif`, `llvm`, `ll_text`, `aot`, `native-rt`, `mc`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement first-class 64-bit signed integers across all native backends (`redextape-native-rt`, `redextape-native` Cranelift/LLVM/`ll_text`/AOT, `redextape-clif`, and `redextape-mc`), append `RtFn::Trap => rt_trap` and AOT result type tag `11`, refresh codegen snapshots, and prove cross-backend parity.

**Architecture:** Append one runtime import `RtFn::Trap => rt_trap(rt, code)` at the end of `rt_imports!` (keeping `u0:0..=u0:13` and `RtFn::Tick as u32 == 7` untouched), sharing trap codes `0..=3` through `ArithFault` so fault text cannot drift from `interp` and `rxm_cursor`. Extend `LowerSink` with `signed_checked_bin`, `nat_to_int`, and `int_to_nat` so Cranelift, LLVM JIT, and the wasm32-safe `ll_text` IR writer emit inline hardware `i64` arithmetic/overflow/division guards branching to cold `rt_trap` blocks into `exit`, keeping the hot path free of extra `rt_faulted` calls while `clif` keeps raw unsigned 64-bit word display.

**Tech Stack:** Rust (`redextape-core`, `redextape-native-rt`, `redextape-native`, `redextape-clif`, `redextape-mc`), Cranelift (`cranelift-interpreter` 0.137.2), LLVM 23.1.7 (`inkwell`), `cargo-nextest`, TypeScript (`web/src/asm-view.ts`).

**Spec:** [2026-12-17-signed-ints-design.md](../specs/2026-12-17-signed-ints-design.md) (§8.1–§8.5, §11, §12 PR 4)

## Global Constraints

- Workspace clippy runs with `-D warnings` and denies `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented` in library code (`todo!`/`unimplemented!` banned everywhere). Never pass `--no-verify` on commit.
- Source comments explain *why* only; never cite `file:line` (`scripts/check-citations.sh`) or history (`scripts/check-comments.mjs`).
- Do not add dead code before its first caller; every new helper or trait method is called in the same commit.
- `RtFn::Trap => rt_trap` MUST be appended at the end of `rt_imports!` (index 14, after `Fail => rt_fail`) so `u0:0..=u0:13` and `RtFn::Tick as u32 == 7` stay untouched.
- Trap codes are pinned by spec §8.1: `0 => "integer overflow"`, `1 => "division by zero"`, `2 => "remainder by zero"`, `3 => "cannot convert negative Int to Nat"`.
- AOT result type tag `11` = `Ty::Int` with no trailing payload bytes (spec §8.5).
- `redextape-clif` intentionally keeps raw unsigned 64-bit display (`WordTag::Value | List | Box`, never `WordTag::Signed`, spec §1 & §8.3).
- `redextape-native` must continue building cleanly on `wasm32-unknown-unknown` under `--no-default-features --features clif` and `--no-default-features --features ll` (neither depends on `redextape-native-rt` or `inkwell`).
- All commands below run inside `.claude/worktrees/signed-ints` on branch `signed-ints-pr4` (stacked on `signed-ints-pr3` `39bdb06d`).

## Review Focus

1. **All 4 `rt_trap` fault paths, latch idempotency, and `clif` `fault_pc` attribution:** Every overflow (`i64::MAX + 1`, `i64::MIN - 1`, `0 - i64::MIN`, `i64::MIN * -1`, `i64::MIN / -1`, `i64::MIN % -1`, `NatToInt(1 << 63)`), div/rem by zero (`7 / 0`, `7 % 0`, `i64::MIN / 0`, `i64::MIN % 0`), and negative conversion (`IntToNat(-1)`, `IntToNat(i64::MIN)`) produces byte-for-byte identical fault text across `rxm`, Cranelift, LLVM (`O0..Oz`), AOT (exit code `2`), `clif` stepper (stepping zero instructions after the trapping call with exact `fault_pc`), and `mc`; a second `rt_trap` never overwrites an earlier latched fault or cap (pinned in Tasks 1, 3, and 4).
2. **Truncating division/remainder quadrants, non-overflowing `i64::MIN`/`i64::MAX` boundaries, and signed vs unsigned comparisons:** `±7 / ±2` (`3, -3, -3, 3`), `±7 % ±2` (`1, -1, 1, -1`), `i64::MIN / 1`, `i64::MIN % 1`, `i64::MIN + i64::MAX`, `i64::MIN - i64::MIN`, `i64::MIN * 0`, `i64::MIN * 1`, `NatToInt(i64::MAX as u64)`, `IntToNat(0)`, `IntToNat(i64::MAX)`, and all 6 signed comparisons (`IEq..=IGe`) where signed order differs from unsigned (`-1 < 0`, `i64::MIN < i64::MAX`, `-5 < -2`) agree across every backend (pinned in Tasks 2 and 4).
3. **Byte-for-byte `ll_text` vs LLVM 23.1.7 IR agreement on signed ops:** `ll_text::tests::parsed_by_llvm` compares `llvm_text(prog)` against LLVM's `print_to_string()` on signed `.rxm` programs covering every signed instruction and extreme immediates (`i64::MIN`, `-1`, `0`, `i64::MAX`), confirming identical block order, `; preds =`, value numbering, and intrinsic attributes (pinned in Task 2).
4. **CLIF opcode census trap-freedom (`cranelift-interpreter` 0.137.2) and x86-64 / arm64 machine-code decoding (`redextape-mc`):** `census.rs` verifies both `AsBuilt` and `Optimised` listings of signed `.rxm` programs (including optimizer-triggering constants `0, 1, -1, 2, -2, i64::MIN, i64::MAX`) emit only verified non-trapping opcodes (`sdiv`/`srem` dominated by zero and `MIN/-1` guards), step cleanly without `ClifEnd::Trap`/`Broken`, and `redextape-mc` decodes every byte on both x86-64 and arm64 with zero `unplaced` rejections (pinned in Tasks 3 and 4).
5. **Register aliasing (`rd == ra`, `rd == rb`, `rd == ra == rb`, `rd == rs`), optimization levels `O0..Oz`, and AOT tag `11` binary execution:** Every signed `BinOp` and conversion tested under all aliasing shapes across `O0..Oz`; real linked AOT binaries decode and print negative `Int` (`-42`, `i64::MIN`), `List<Int>`, `(Int, Bool)`, and fault with exit code `2` on all 4 `rt_trap` codes; `size_baseline` stays within ±10% (pinned in Tasks 1, 3, and 4).

---

### Task 1: `ArithFault` Trap Codes, `RtFn::Trap => rt_trap`, AOT Tag `11`, and Runtime/Stepper Wiring

**Files:**
- Modify: `crates/redextape-core/src/trace/rxm_cursor.rs` (`ArithFault::trap_code`, `ArithFault::from_trap_code`, unit test)
- Modify: `crates/redextape-native-rt/src/lib.rs` (`Runtime::trap`, `rt_trap`, `config::read_at` tag `11 => Some(Ty::Int)`, unit tests)
- Modify: `crates/redextape-native/src/rt_imports.rs` (append `Trap => rt_trap` at end of `rt_imports!`, `word_params`, `value_name`, doc update)
- Modify: `crates/redextape-native/src/aot.rs` (`Ty::Int => out.push(11)` in `serialize_at`, unit tests)
- Modify: `crates/redextape-native/src/module_free.rs` (update hardcoded `u0:14`/`u0:15` expectations in unit tests to `u0:15`/`u0:16`)
- Modify: `crates/redextape-clif/src/stepper.rs` (`RtFn::Trap` arms in `answer` and `refusal`)
- Modify: `crates/redextape-clif/src/listing.rs` (update doc comments mentioning `u0:14`/`u0:15`)
- Modify: `crates/redextape-clif/tests/listing.rs` (update `u0:14`/`u0:15`, `first_row`, `Close` row, and `Decl` count for 15 `RtFn`s)
- Modify: `crates/redextape-clif/tests/caps.rs` (update `callee_index == 16` for `fact` after 15 `RtFn`s)
- Modify: `crates/redextape-mc/src/runtime.rs` (`RtFn::Trap` arm in `NativeRuntime::call`, update `all_fifteen_rt_calls...` test)
- Modify: `crates/redextape-mc/src/lib.rs` (update doc comments and hardcoded `u0:15` test strings to `u0:16`)
- Modify: `crates/redextape-mc/tests/listing.rs` (update hardcoded `15` / `"u0:15 sum_to.0"` expectations to `16` / `"u0:16 sum_to.0"`)
- Modify: `web/src/asm-view.ts` (add `rt_trap` entry to `RT_GLOSS`)
- Modify: `docs/architecture.md` (add tag `11` for `Int` in `## AOT result types`)
- Commit: `docs/superpowers/plans/2026-12-18-signed-ints-pr4.md` alongside this task

**Interfaces:**
- Produces:
  - `redextape_core::trace::ArithFault::trap_code(self) -> u64` (`Overflow => 0, DivByZero => 1, ModByZero => 2, NegativeNat => 3`) and `ArithFault::from_trap_code(code: u64) -> Option<Self>`
  - `redextape_native_rt::Runtime::trap(&mut self, code: u64) -> u64` and `pub unsafe extern "C" fn rt_trap(rt: *mut Runtime, code: u64) -> u64`
  - `redextape_native::RtFn::Trap` at index 14 (`symbol() == "rt_trap"`, `word_params() == 1`, `returns_word() == true`, `value_name() == "trap"`)
  - AOT config tag `11` round-tripping `Ty::Int` between `aot::serialize_config` and `redextape_native_rt::config::read`
  - `redextape_clif::Stepper` and `redextape_mc::NativeRuntime` handling `RtFn::Trap`

- [ ] **Step 1: Write failing tests for trap codes, `rt_trap`, AOT tag `11`, and `mc` runtime dispatch**

Add unit tests in:
- `crates/redextape-core/src/trace/rxm_cursor.rs`:
  - `arith_fault_trap_codes_round_trip`: asserts `(Overflow, 0)`, `(DivByZero, 1)`, `(ModByZero, 2)`, `(NegativeNat, 3)` round-trip through `trap_code()` / `from_trap_code()`, and `from_trap_code(4)` is `None`.
- `crates/redextape-native-rt/src/lib.rs`:
  - `rt_trap_latches_each_code_and_preserves_first_fault`: calls `rt_trap(&mut r, 0..=3)` on fresh runtimes checking `fault` equals `"integer overflow"`, `"division by zero"`, `"remainder by zero"`, `"cannot convert negative Int to Nat"`, returns `0`; checks unknown code `99` latches `"unknown trap code 99"`; checks a second `rt_trap` or a `rt_trap` after `hit_cap` does not overwrite the earlier stop.
  - `config_reads_int_tag_11_bare_and_compound`: parses serialized tag `11` as `Ty::Int`, `[3, 11]` as `Ty::List(Ty::Int)`, and `[7, 2, 11, 1]` as `Ty::Tuple(vec![Ty::Int, Ty::Bool])`.
- `crates/redextape-native/src/aot.rs`:
  - `int_is_tag_11_bare_and_in_compound_types`: asserts `serialize_config` + `redextape_native_rt::config::read` round-trips `Ty::Int` (checking the emitted byte is `11`), `Ty::List(Box::new(Ty::Int))`, `Ty::Tuple(vec![Ty::Int, Ty::Bool])`, and a `Ty::WithDefs` record/enum containing `Ty::Int` fields.
- `crates/redextape-mc/src/runtime.rs`:
  - Update `all_fourteen_rt_calls_execute_real_semantics_and_reject_unknown_index` -> `all_fifteen_rt_calls_execute_real_semantics_and_reject_unknown_index`, adding index `14` (`RtFn::Trap`) asserting `returns_word == true`, `word == 0`, `tripped_kind == None`, and `fault == Some("integer overflow")` (plus checking codes `1`, `2`, `3` on fresh runtimes).

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib arith_fault_trap_codes && cargo test -p redextape-native-rt --lib rt_trap_latches`
Expected: FAIL to compile (`trap_code`, `rt_trap` not defined).

- [ ] **Step 3: Implement `ArithFault` trap codes, `rt_trap`, `RtFn::Trap`, AOT tag `11`, stepper/mc wiring, `RT_GLOSS`, and `u0:15` updates**

1. `crates/redextape-core/src/trace/rxm_cursor.rs`: implement `pub const fn trap_code(self) -> u64` and `pub const fn from_trap_code(code: u64) -> Option<Self>` on `ArithFault`.
2. `crates/redextape-native-rt/src/lib.rs`:
   - Import `ArithFault` alongside `checked_div, checked_mod`.
   - Add `Runtime::trap(&mut self, code: u64) -> u64`: if `self.stopped()` return `0`; match `ArithFault::from_trap_code(code)` -> `Some(f) => self.latch(f)`, `None => self.latch(format!("unknown trap code {code}"))`.
   - Export `#[cfg_attr(feature = "link-names", unsafe(no_mangle))] pub unsafe extern "C" fn rt_trap(rt: *mut Runtime, code: u64) -> u64` delegating to `(*rt).trap(code)`.
   - In `config::read_at`: add `11 => Some(Ty::Int)`.
3. `crates/redextape-native/src/rt_imports.rs`:
   - Append `Trap => rt_trap,` after `Fail => rt_fail,` in `rt_imports!`.
   - Add `Self::Trap` to `word_params` (`1`) and `value_name` (`"trap"`). `returns_word` is already `true` via `!matches!(self, Self::BoxSet | Self::Leave)`.
   - Update module/macro doc comment noting `u0:0..=u0:14` (15 imports).
4. `crates/redextape-native/src/aot.rs`: replace the `Ty::Int` unsupported arm in `serialize_at` with `Ty::Int => out.push(11),`.
5. `crates/redextape-clif/src/stepper.rs`: add `RtFn::Trap => Some((self.rt.trap(words[0].0), WordTag::Value))` in `answer` and `RtFn::Trap => None` in `refusal`.
6. `crates/redextape-mc/src/runtime.rs`: add `RtFn::Trap => (true, self.rt.trap(arg0), None)` in `NativeRuntime::call`.
7. Update hardcoded subroutine indices (`u0:14`/`u0:15` -> `u0:15`/`u0:16`) and docs in `crates/redextape-native/src/module_free.rs`, `crates/redextape-clif/src/listing.rs`, `crates/redextape-clif/tests/listing.rs`, `crates/redextape-clif/tests/caps.rs`, `crates/redextape-mc/src/lib.rs`, and `crates/redextape-mc/tests/listing.rs`.
8. `web/src/asm-view.ts`: add `rt_trap: 'latch runtime fault',` to `RT_GLOSS`.
9. `docs/architecture.md`: add tag `11` (`Int`, no payload) to `## AOT result types`.

- [ ] **Step 4: Run targeted tests to verify they pass**

Run:
```bash
cargo nextest run -p redextape-core --lib arith_fault_trap_codes
cargo nextest run -p redextape-native-rt
cargo nextest run -p redextape-native --lib -E 'not test(codegen_snapshots)'
cargo nextest run -p redextape-clif --test listing --test caps
cargo nextest run -p redextape-mc
```
Expected: PASS (all unit and integration tests above green; `codegen_snapshots` and `clif::agreement` snapshot comparison will be refreshed in Task 3 after Task 2 finishes LLVM intrinsic declarations).

- [ ] **Step 5: Commit**

```bash
git add docs/superpowers/plans/2026-12-18-signed-ints-pr4.md \
        docs/architecture.md \
        crates/redextape-core/src/trace/rxm_cursor.rs \
        crates/redextape-native-rt/src/lib.rs \
        crates/redextape-native/src/rt_imports.rs \
        crates/redextape-native/src/aot.rs \
        crates/redextape-native/src/module_free.rs \
        crates/redextape-clif/src/stepper.rs \
        crates/redextape-clif/src/listing.rs \
        crates/redextape-clif/tests/listing.rs \
        crates/redextape-clif/tests/caps.rs \
        crates/redextape-mc/src/runtime.rs \
        crates/redextape-mc/src/lib.rs \
        crates/redextape-mc/tests/listing.rs \
        web/src/asm-view.ts
git commit -m "Add RtFn::Trap, rt_trap runtime helper and AOT Int tag 11"
```

---

### Task 2: Shared `LowerSink` Signed Ops Across Cranelift (`codegen.rs`), LLVM JIT (`llvm.rs`), and `ll_text.rs`

**Files:**
- Modify: `crates/redextape-native/src/lower.rs` (`LowerSink` methods `signed_checked_bin`, `nat_to_int`, `int_to_nat`; `Walk::instr` arms for `LiInt`, `NatToInt`, `IntToNat`, signed `BinOp`s; replace `signed_op_fault` with `signed_checked_bin_fault`)
- Modify: `crates/redextape-native/src/codegen.rs` (`emit_bin` signed comparisons `IEq..=IGe`, `ClifSink::emit_trap_branch`, `signed_checked_bin`, `nat_to_int`, `int_to_nat`)
- Modify: `crates/redextape-native/src/llvm.rs` (`SatFns` adding `sadd_ovf`/`ssub_ovf`/`smul_ovf`, `emit_bin` signed comparisons `IEq..=IGe`, `LlvmSink::emit_trap_branch`, `emit_signed_checked_ovf`, `signed_checked_bin`, `nat_to_int`, `int_to_nat`, unit tests)
- Modify: `crates/redextape-native/src/ll_text.rs` (`Intrinsic` adding `SaddOverflow`/`SsubOverflow`/`SmulOverflow`, `FnWriter` matching `LlvmSink` line-for-line, signed `.rxm` fixtures in `edge_programs()` tested by `parsed_by_llvm`)
- Modify: `crates/redextape-native/src/jit.rs` (unit tests exercising signed arithmetic, comparisons, conversions, and all 4 trap paths on hand-built rxm `Program`s)

**Interfaces:**
- Consumes: `ArithFault::{Overflow, DivByZero, ModByZero, NegativeNat}::trap_code()` and `RtFn::Trap` (Task 1)
- Produces:
  - `LowerSink::signed_checked_bin(&mut self, op: BinOp, x: Self::Value, y: Self::Value) -> Result<Self::Value, Self::Error>`
  - `LowerSink::nat_to_int(&mut self, x: Self::Value) -> Result<Self::Value, Self::Error>`
  - `LowerSink::int_to_nat(&mut self, x: Self::Value) -> Result<Self::Value, Self::Error>`
  - Full lowering of `Instr::LiInt`, `Instr::NatToInt`, `Instr::IntToNat`, and all 11 signed `BinOp`s in `ClifSink`, `LlvmSink`, and `ll_text::FnWriter`

- [ ] **Step 1: Write failing unit tests in `jit.rs`, `llvm.rs`, and `ll_text.rs`**

Add unit tests:
- `crates/redextape-native/src/jit.rs`:
  - `signed_arith_cmp_and_conversions_match_rxm`: runs hand-built rxm programs covering `LiInt` (`0`, `-42`, `i64::MIN`, `i64::MAX`), `IAdd`/`ISub`/`IMul` (including `i64::MIN + i64::MAX == -1`, `i64::MIN - i64::MIN == 0`, `i64::MIN * 0 == 0`, `i64::MIN * 1 == i64::MIN`), `IDiv`/`IMod` across all 4 sign quadrants (`±7 / ±2`, `±7 % ±2`, `i64::MIN / 1`, `i64::MIN % 1`), all 6 signed comparisons (`IEq..=IGe` on `(-1, 0)`, `(i64::MIN, i64::MAX)`, `(-5, -2)`, equal pairs), `NatToInt(0)`, `NatToInt(i64::MAX as u64)`, `IntToNat(0)`, `IntToNat(i64::MAX)` — asserting exact word agreement with `run_rxm`.
  - `signed_traps_match_rxm_fault_text`: runs hand-built rxm programs triggering each fault (`i64::MAX + 1`, `i64::MIN + (-1)`, `i64::MIN - 1`, `0 - i64::MIN`, `i64::MIN * -1`, `(1 << 32) * (1 << 32)`, `i64::MIN / -1`, `i64::MIN % -1`, `NatToInt(1 << 63)`, `NatToInt(u64::MAX)`, `7 / 0`, `i64::MIN / 0`, `7 % 0`, `i64::MIN % 0`, `IntToNat(-1)`, `IntToNat(i64::MIN)`) and asserts `NativeRun::Fault(msg)` matches `run_rxm`'s exact fault text.
- `crates/redextape-native/src/llvm.rs`:
  - `llvm_signed_ops_and_traps_match_rxm`: runs the same signed value + trap matrix through `llvm::run` at `O0` and `O3`, asserting byte-for-byte agreement with `run_rxm`.
- `crates/redextape-native/src/ll_text.rs`:
  - Extend `edge_programs()` with signed `.rxm` programs exercising `LiInt` (`i64::MIN`, `-1`, `0`, `i64::MAX`), `IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `IEq..=IGe`, `NatToInt`, `IntToNat`, so `parsed_by_llvm` verifies byte-for-byte equality against LLVM 23.1.7's `print_to_string()` and round-trip IR parsing.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-native --features llvm --lib signed_arith_cmp_and_conversions_match_rxm`
Expected: FAIL (`LowerFault("signed instructions are unsupported")`).

- [ ] **Step 3: Implement `LowerSink`, `codegen.rs`, `llvm.rs`, and `ll_text.rs`**

1. **`crates/redextape-native/src/lower.rs`:**
   - Add `signed_checked_bin`, `nat_to_int`, and `int_to_nat` to `LowerSink`.
   - In `Walk::instr`:
     - `Instr::LiInt(rd, v)` -> `sink.constant(v.cast_unsigned())`, `sink.write(*rd, val)`, `sink.jump(next()?)`.
     - `Instr::NatToInt(rd, rs)` -> `sink.read(*rs)`, `sink.nat_to_int(x)`, `sink.write(*rd, v)`, `sink.jump(next()?)`.
     - `Instr::IntToNat(rd, rs)` -> `sink.read(*rs)`, `sink.int_to_nat(x)`, `sink.write(*rd, v)`, `sink.jump(next()?)`.
     - `Instr::Bin(op @ (BinOp::IAdd | BinOp::ISub | BinOp::IMul | BinOp::IDiv | BinOp::IMod), rd, ra, rb)` -> `sink.read(*ra)`, `sink.read(*rb)`, `sink.signed_checked_bin(*op, x, y)`, `sink.write(*rd, v)`, `sink.jump(next()?)`.
     - `Instr::Bin(op @ (BinOp::IEq | BinOp::INe | BinOp::ILt | BinOp::ILe | BinOp::IGt | BinOp::IGe), rd, ra, rb)` -> flows into `sink.bin(*op, x, y)` alongside unsigned ops.
   - Replace `signed_op_fault` with `signed_checked_bin_fault(op: BinOp) -> LowerFault` (used in `bin` for `IAdd..=IMod`, mirroring `div_mod_fault`).
2. **`crates/redextape-native/src/codegen.rs`:**
   - In `emit_bin`: handle `IEq` (`Equal`), `INe` (`NotEqual`), `ILt` (`SignedLessThan`), `ILe` (`SignedLessThanOrEqual`), `IGt` (`SignedGreaterThan`), `IGe` (`SignedGreaterThanOrEqual`); `IAdd..=IMod => Err(signed_checked_bin_fault(op))`.
   - Add `ClifSink::emit_trap_branch(&mut self, cond: Value, fault: ArithFault)`: creates `trap_blk` and `cont_blk`, `brif(cond, trap_blk, &[], cont_blk, &[])`, switches to `trap_blk` (preserving `srcloc`), loads `iconst(types::I64, fault.trap_code().cast_signed())`, calls `self.rt[RtFn::Trap]`, `jump(self.exit, &[])`, switches to `cont_blk`.
   - Implement `signed_checked_bin`:
     - `IAdd`/`ISub`/`IMul`: `sadd_overflow`/`ssub_overflow`/`smul_overflow`, `emit_trap_branch(of, ArithFault::Overflow)`, return `res`.
     - `IDiv`/`IMod`: `is_zero = icmp(Equal, y, 0)` -> `emit_trap_branch(is_zero, DivByZero | ModByZero)`; `is_ovf = band(icmp(Equal, x, i64::MIN), icmp(Equal, y, -1))` -> `emit_trap_branch(is_ovf, Overflow)`; emit `sdiv(x, y)` or `srem(x, y)`.
     - Other ops: `Err(signed_checked_bin_fault(op).into())`.
   - Implement `nat_to_int` / `int_to_nat`: `is_neg = icmp(SignedLessThan, x, 0)` -> `emit_trap_branch(is_neg, Overflow /* or NegativeNat */)`, return `x`.
3. **`crates/redextape-native/src/llvm.rs`:**
   - Extend `SatFns` and `declare_sat` with `sadd_ovf` (`llvm.sadd.with.overflow`), `ssub_ovf` (`llvm.ssub.with.overflow`), `smul_ovf` (`llvm.smul.with.overflow`) at `i64`.
   - In `emit_bin`: handle `IEq` (`EQ`), `INe` (`NE`), `ILt` (`SLT`), `ILe` (`SLE`), `IGt` (`SGT`), `IGe` (`SGE`); `IAdd..=IMod => Err(signed_checked_bin_fault(op).into())`.
   - Add `LlvmSink::emit_trap_branch(&mut self, cond: IntValue<'ctx>, fault: ArithFault) -> Result<(), IrError>`: appends `"trap"` then `"cont"` blocks, `br i1 cond, label %trap, label %cont`, in `"trap"` calls `rt_trap(rt_ptr, fault.trap_code())` named `"trap"` and jumps to `self.exit`, positions at end of `"cont"`.
   - Implement `signed_checked_bin` (calling `sadd_ovf`/`ssub_ovf`/`smul_ovf`, extracting field 0 `"res"` and field 1 `"ovf"`, calling `emit_trap_branch(ovf, Overflow)`; for `IDiv`/`IMod` emitting `icmp eq y, 0` named `"z"` -> trap `DivByZero`/`ModByZero`, `icmp eq x, i64::MIN` `"min"` & `icmp eq y, -1` `"neg1"` -> `and` `"ovf"` -> trap `Overflow`, then `build_int_signed_div` `"div"` / `build_int_signed_rem` `"rem"`), and `nat_to_int` / `int_to_nat` (`icmp slt x, 0` `"neg"` -> trap `Overflow`/`NegativeNat`, return `x`).
4. **`crates/redextape-native/src/ll_text.rs`:**
   - Extend `Intrinsic` and `Intrinsic::ALL` with `SaddOverflow`, `SsubOverflow`, `SmulOverflow` (`llvm.{sadd,ssub,smul}.with.overflow.i64`, return `{ i64, i1 }`, same `#0` attributes) in exact lockstep with `llvm.rs::declare_sat`.
   - Implement `IEq..=IGe` in `FnWriter::bin` (`"eq"`, `"ne"`, `"slt"`, `"sle"`, `"sgt"`, `"sge"`).
   - Mirror `LlvmSink`'s `emit_trap_branch`, `signed_checked_bin`, `nat_to_int`, and `int_to_nat` with identical block names (`"trap"`, `"cont"`, inheriting `self.blocks[self.at].pc`), value names (`"addo"`, `"subo"`, `"mulo"`, `"res"`, `"ovf"`, `"trap"`, `"z"`, `"min"`, `"neg1"`, `"div"`, `"rem"`, `"neg"`), and predecessor order.

- [ ] **Step 4: Run tests including `ll_text` byte-for-byte check and wasm32 compilation**

Run:
```bash
cargo nextest run -p redextape-native --features llvm --lib -E 'not test(codegen_snapshots)'
cargo check --target wasm32-unknown-unknown -p redextape-native --no-default-features --features clif
cargo check --target wasm32-unknown-unknown -p redextape-native --no-default-features --features ll
```
Expected: PASS (`jit`, `llvm`, and `ll_text::tests::parsed_by_llvm` all pass; both wasm32 feature builds compile with zero warnings).

- [ ] **Step 5: Commit**

```bash
git add crates/redextape-native/src/lower.rs \
        crates/redextape-native/src/codegen.rs \
        crates/redextape-native/src/llvm.rs \
        crates/redextape-native/src/ll_text.rs \
        crates/redextape-native/src/jit.rs
git commit -m "Lower signed Int instructions in Cranelift, LLVM and ll_text sinks"
```

---

### Task 3: Codegen Snapshots Refresh, `redextape-clif` Opcode Census & Agreement, and Size Baseline Verification

**Files:**
- Modify: `crates/redextape-native/snapshots/*.{clif,ll,opt.ll}` (regenerated on LLVM 23.1.7 via `REDEXTAPE_WRITE_SNAPSHOTS=1`)
- Modify: `crates/redextape-clif/tests/census.rs` (add signed lowering opcodes `SaddOverflow`, `SsubOverflow`, `SmulOverflow`, `Sdiv`, `Srem`, `Band`, plus any new optimizer opcodes Cranelift introduces on signed ops; document trap-freedom in `cranelift-interpreter` 0.137.2; feed signed `.rxm` programs into `fixed` and `sampled` so every new opcode is observed in both `AsBuilt` and `Optimised` and stepped cleanly)
- Modify: `crates/redextape-clif/tests/agreement.rs` (step signed `.rxm` programs covering all signed ops, conversions, and all 4 trap paths at `AsBuilt` and `Optimised`; extend `nothing_after_a_faulting_call_is_stepped` with signed trapping instructions; assert `fault_pc` attribution and raw unsigned 64-bit display in `clif` state)

**Interfaces:**
- Consumes: `RtFn::Trap` (Task 1) and signed Cranelift/LLVM/`ll_text` lowering (Task 2)
- Produces: Up-to-date snapshot suite on LLVM 23.1.7, verified `redextape-clif` opcode census and stepper agreement for all signed instructions

- [ ] **Step 1: Regenerate codegen snapshots on LLVM 23.1.7 and inspect diff summary**

Run:
```bash
REDEXTAPE_WRITE_SNAPSHOTS=1 cargo nextest run -p redextape-native --features llvm --lib codegen_snapshots
git diff --stat -- crates/redextape-native/snapshots | tail -n 10
```
Inspect a sample `.clif`, `.ll`, and `.opt.ll` diff (e.g. `example-fact`) to verify only the expected `rt_trap` import, `u0:14 -> u0:15` subroutine numbering shift, and 3 signed overflow intrinsic declarations changed (zero unexpected codegen changes on unsigned programs).

- [ ] **Step 2: Write failing signed `clif` census and agreement tests**

1. In `crates/redextape-clif/tests/census.rs`:
   - Add a `SIGNED_RXM` fixture set (using `parse_rxm`) covering `LiInt`, `IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `IEq..=IGe`, `NatToInt`, `IntToNat`, with both runtime-variable operands and optimizer edge constants (`0`, `1`, `-1`, `2`, `-2`, `i64::MIN`, `i64::MAX`), and feed them into `fixed` (and a signed rxm generator or `SIGNED_RXM` into `sampled` so `LOWERED` checks remain strict for both `fixed` and `sampled`).
   - Run `cargo nextest run -p redextape-clif --test census` to discover the exact set of lowered and optimizer-introduced opcodes Cranelift produces for signed ops!
2. In `crates/redextape-clif/tests/agreement.rs`:
   - Extend `nothing_after_a_faulting_call_is_stepped` with `iadd` overflow, `isub` overflow, `imul` overflow, `idiv` by 0, `idiv` `MIN/-1`, `imod` by 0, `imod` `MIN/-1`, `n2i` overflow, and `i2n` negative.
   - Add `signed_rxm_programs_agree_with_rxm_and_keep_unsigned_clif_display`: steps signed `.rxm` programs (arithmetic, truncation quadrants, signed comparisons, conversions, and all 4 trap paths) at `Listing::AsBuilt` and `Listing::Optimised`, checking `ClifEnd::Ran` matches `run_rxm`, `ClifEnd::Fault { pc, why }` matches `run_rxm`'s exact fault message with `pc == Some(faulting_pc)`, and stepping `ili rr, #-3; halt` displays `rr` as raw unsigned `"18446744073709551613"` (`WordTag::Value`) in `redextape_clif::state`.

- [ ] **Step 3: Update `census.rs` allowlists and doc comments**

Update `LOWERED`, `OPTIMISED` (if Cranelift's optimizer introduces any additional non-trapping opcodes on signed ops — verify each in `cranelift-interpreter` 0.137.2's `step.rs` and add an `OPTIMISED` trigger program if needed), and the module doc explaining why every new opcode is trap-free in `cranelift-interpreter` 0.137.2 (specifically noting that every `sdiv`/`srem` is dominated by the `y == 0` and `x == i64::MIN && y == -1` branches to `rt_trap` -> `exit`).

- [ ] **Step 4: Run snapshot, `clif`, and `size_baseline` tests**

Run:
```bash
cargo nextest run -p redextape-native --features llvm --lib codegen_snapshots
cargo nextest run -p redextape-native --features llvm --test size_baseline
cargo nextest run -p redextape-clif
```
Expected: PASS (`codegen_snapshots`, `size_baseline`, and all `redextape-clif` tests green).

- [ ] **Step 5: Commit**

```bash
git add crates/redextape-native/snapshots \
        crates/redextape-clif/tests/census.rs \
        crates/redextape-clif/tests/agreement.rs
git commit -m "Refresh codegen snapshots and add signed Int clif census and agreement tests"
```

---

### Task 4: Cross-Backend Oracle, AOT End-to-End, and `redextape-mc` x86-64/arm64 Decoding Tests

**Files:**
- Modify: `crates/redextape-native/tests/common/mod.rs` (extend `repeated_register_programs` or add `signed_repeated_register_programs` covering all 11 signed `BinOp`s and `NatToInt`/`IntToNat` aliasing shapes)
- Modify: `crates/redextape-native/tests/native_oracle.rs` (add signed `rxm == Cranelift JIT` oracle across `O0..Oz`, repeated-register signed aliasing, and proptest over signed operands)
- Modify: `crates/redextape-native/tests/llvm_oracle.rs` (add signed `rxm == Cranelift JIT == LLVM JIT` differential across all 6 `OptLevel`s `O0..Oz`, values + all 4 trap messages + repeated-register aliasing)
- Modify: `crates/redextape-native/tests/aot_oracle.rs` (add end-to-end compiled & linked AOT binary tests for `Ty::Int` (`-42`, `i64::MIN`), `List<Int>`, `(Int, Bool)`, and all 4 `rt_trap` fault exit-code-2 checks)
- Modify: `crates/redextape-mc/tests/listing.rs` (add x86-64 and arm64 machine-code compilation and byte-complete decoding test for signed `.rxm` programs including `LiInt(i64::MIN)`, `IAdd..=IGe`, `NatToInt`, `IntToNat`)

**Interfaces:**
- Consumes: Task 1 (`RtFn::Trap`, AOT tag `11`), Task 2 (Cranelift/LLVM/`ll_text` signed lowering), Task 3 (verified snapshots & `clif` census)
- Produces: Full cross-backend test coverage required by spec §11 and §12 PR 4

- [ ] **Step 1: Add signed differential tests to `common/mod.rs`, `native_oracle.rs`, `llvm_oracle.rs`, `aot_oracle.rs`, and `redextape-mc/tests/listing.rs`**

1. **`crates/redextape-native/tests/common/mod.rs`:** Add `signed_repeated_register_programs()` covering every signed `BinOp` (`IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `IEq`, `INe`, `ILt`, `ILe`, `IGt`, `IGe`) across all aliasing shapes (`rd == ra`, `rd == rb`, `ra == rb`, `rd == ra == rb`) plus `NatToInt(r, r)` and `IntToNat(r, r)` on representative signed inputs.
2. **`crates/redextape-native/tests/native_oracle.rs`:**
   - `signed_rxm_agrees_across_all_opt_levels`: tests signed arithmetic, truncating div/rem quadrants, `i64::MIN`/`i64::MAX` boundaries, comparisons, conversions, and all 4 trap paths across `OptLevel::ALL` (`O0..Oz`) against `run_rxm`.
   - `signed_repeated_registers_agree`: runs `signed_repeated_register_programs()` at `O0` and `O3` against `run_rxm`.
   - Proptest `signed_ops_match_rxm(a: i64, b: i64)` covering `IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `IEq..=IGe` (checking both normal results and overflow/zero-divisor faults match `run_rxm`).
3. **`crates/redextape-native/tests/llvm_oracle.rs`:**
   - `llvm_signed_rxm_matches_cranelift_and_rxm_at_every_opt_level`: compares `run_rxm`, Cranelift JIT, and LLVM JIT across all 6 `OptLevel`s on signed arithmetic, quadrants, boundaries, comparisons, conversions, all 4 traps, and `signed_repeated_register_programs()`.
4. **`crates/redextape-native/tests/aot_oracle.rs`:**
   - `aot_binary_decodes_signed_int_values_and_reports_traps`: lowers hand-built rxm `Program`s with `emit_object` + `link_executable` and runs the resulting native executables for:
     - `Ty::Int` returning `-42` (exit `0`, stdout `"-42\n"`) and `i64::MIN` (exit `0`, stdout `"-9223372036854775808\n"`)
     - `Ty::List(Box::new(Ty::Int))` returning `[-3, 0, 7]` (exit `0`, stdout `"[-3, 0, 7]\n"`)
     - `Ty::Tuple(vec![Ty::Int, Ty::Bool])` returning `(-1, true)` (exit `0`, stdout `"(-1, true)\n"`)
     - All 4 `rt_trap` faults (`i64::MAX + 1`, `7 / 0`, `7 % 0`, `IntToNat(-1)`), asserting exit code `2` and stderr containing `"integer overflow"`, `"division by zero"`, `"remainder by zero"`, `"cannot convert negative Int to Nat"`.
5. **`crates/redextape-mc/tests/listing.rs`:**
   - `signed_rxm_programs_decode_cleanly_on_x86_64_and_arm64`: compiles signed `.rxm` programs (exercising `LiInt(i64::MIN)`, `LiInt(i64::MAX)`, `IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `IEq..=IGe`, `NatToInt`, `IntToNat`) for both x86-64 and arm64 at `O0` and `O3`, asserting `machine_code` succeeds with every byte decoded and zero `unplaced` rejections, and verifies `rt_trap` appears in the executable's `rt_imports`.

- [ ] **Step 2: Run all new and existing native, LLVM, AOT, CLIF, and MC tests**

Run:
```bash
cargo nextest run -p redextape-native --features llvm
cargo nextest run -p redextape-clif
cargo nextest run -p redextape-mc
cargo nextest run -p redextape-llvm
```
Expected: PASS (every test green across all crates).

- [ ] **Step 3: Commit**

```bash
git add crates/redextape-native/tests/common/mod.rs \
        crates/redextape-native/tests/native_oracle.rs \
        crates/redextape-native/tests/llvm_oracle.rs \
        crates/redextape-native/tests/aot_oracle.rs \
        crates/redextape-mc/tests/listing.rs
git commit -m "Add signed Int native, LLVM, AOT and machine-code oracle tests"
```

---

## Final Gate Verification (After Task 4 & Whole-Branch Review)

Run the full local gate (sending output to logs under `~/.local/state/agents/redextape/signed-ints/scratch/`):
1. `scripts/check-all.sh --no-llvm --no-browser`
2. `scripts/check-all.sh --llvm-only`
3. `cd web && pnpm run typecheck && pnpm exec vitest run --project node src/asm-view.test.ts` (verify `web/src/asm-view.ts` `RT_GLOSS` change)
4. Update `~/.local/state/agents/redextape/signed-ints/handoff.md` with PR 4's commits and verification results (holding push/PR/rebase until the duet lanes merge, per handoff).
