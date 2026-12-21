# Signed Ints PR 1: Core IR, `Value::Int`, `Ty::Int`, `interp`, and `rxm` IR + Syntax + `WordTag::Signed` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add first-class 64-bit signed integer types, values, Core IR, reference interpreter semantics, `rxm` instructions/syntax/cursor/cleanup, dual `TwosComplement`/`ZigZag` decoding, and `WordTag::Signed` wire/web display across the workspace while keeping `Nat` as the frontend default until PR 5.

**Architecture:** Extend `Ty`, `Value`, `Builtin`, `Core`, `core::BinOp`, `rxm::Instr`, and `WordTag` in four independently compiling, test-gated commits. Share checked arithmetic/conversion helpers (`ArithFault`) between `interp` and `rxm_cursor`, separate `TwosComplement` (`rxm`) from `ZigZag` (TM tape) decoding via `SignedRepr`, and stub PR 2–4 backends (`tm`, `lambda`, `native`) with explicit non-panicking refusal/error paths so `scripts/check-all.sh` stays green at every commit.

**Tech Stack:** Rust (`redextape-core`, `redextape-native`, `redextape-cli`, `ts-rs`, `wasm-pack`, `cargo-nextest`), TypeScript (`web/src/rxm-view.ts`, Vitest, Biome).

**Spec:** [2026-12-17-signed-ints-design.md](../specs/2026-12-17-signed-ints-design.md) (§3.1, §3.2, §3.4, §3.5, §5.1–§5.4, §12 PR 1)

## Global Constraints

- Workspace clippy runs with `-D warnings` and denies `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented` in library code (`todo!`/`unimplemented!` are banned everywhere including tests). Never pass `--no-verify` on commit.
- Source comments explain *why* only; never cite `file:line` (`scripts/check-citations.sh`) or history (`scripts/check-comments.mjs`).
- Do not add dead code before its first caller: defer `zigzag_encode` to PR 2 (`lower_tm.rs`), and add `checked_iadd..=checked_imod` in Task 2 alongside their first callers.
- Exact fault strings across `interp` and `rxm_cursor` (via `ArithFault::Display`): `"division by zero"`, `"remainder by zero"`, `"integer overflow"`, `"cannot convert negative Int to Nat"`.
- Keep `Nat` as the frontend default in PR 1 (no parser/lexer/grammar changes, no shipped example changes).
- `WordTag::Signed` applies to `rxm` (`rxm_cursor`, `viewmodel`, `web/bindings/WordTag.ts`, `web/src/rxm-view.ts`); `clif` intentionally keeps raw unsigned 64-bit display.
- All commands below run inside the worktree `.claude/worktrees/signed-ints` on branch `signed-ints-pr1`.

## Review Focus

1. **`i64::MIN` boundary across every signed layer (`-9223372036854775808`):** `i64::MIN / -1`, `i64::MIN % -1`, `0 - i64::MIN`, `i64::MIN - 1`, `i64::MAX + 1`, `i64::MIN * -1`, `ili r0, #-9223372036854775808` `.rxm` round-trip, and `RxmWord::of(i64::MIN as u64, WordTag::Signed)` returning `"-9223372036854775808"` (pinned in Tasks 2, 3, and 4).
2. **Conversion boundary values (`NatToInt` & `IntToNat`):** `int(i64::MAX as u64)` -> `Int(i64::MAX)`, `int(i64::MAX as u64 + 1)` and `int(u64::MAX)` -> `"integer overflow"`, `nat(0)` -> `Nat(0)`, `nat(-1)` and `nat(i64::MIN)` -> `"cannot convert negative Int to Nat"`, and `Value::Int(0) != Value::Nat(0)` (pinned in Tasks 1 and 3).
3. **Dead-code fault preservation in `tm/cleanup.rs`:** Unused `iadd`, `isub`, `imul`, `idiv`, `imod`, `n2i`, and `i2n` instructions MUST NOT be removed by `cleanup::clean`, while unused `ili` and signed comparisons (`icmpeq..=icmpge`) MUST be removable (pinned in Task 3).
4. **Dynamic type safety and `WordTag::Signed` propagation:** `interp::eval_binop` rejects mixed `(Value::Int, Value::Nat)` or wrong-signedness operands with `RuntimeError`; in `rxm_cursor`, `WordTag::Signed` propagates through `Mov`, `Cons`/`Head`/`Tail`, `Box`/`BoxGet`/`BoxSet`, `Call`/`Ret`, and closure capture decoding, whereas `icmpeq..=icmpge` and `i2n` write `WordTag::Value` (pinned in Tasks 2 and 3).
5. **Dual `SignedRepr` decoding and `.rxm` out-of-range signed immediates:** `decode_word` / `decode_word_ty` decodes `u64::MAX` as `Int(-1)` under `TwosComplement` and `Int(i64::MIN)` under `ZigZag` (and `1` as `Int(1)` vs `Int(-1)`), and `.rxm` parsing rejects `#9223372036854775808` and `#-9223372036854775809` with a diagnostic (pinned in Tasks 1 and 3).

---

### Task 1: `Ty::Int`, `Value::Int`, `Builtin::{NatToInt, IntToNat}`, `SignedRepr` Decoding, and Workspace `Ty` Pass-Throughs

**Files:**
- Modify: `crates/redextape-core/src/ty.rs` (`Ty`, `depth`, `TyIds::id`, `show_parts`, `ground`, `parse_ty_in`, `result_refusal`, `Tok`, `Tokens::next`, `HEADER_TYPE_NAMES`, `names_in`/`collect_used`, `check_defs`, `subst_params`, `holds_function`)
- Modify: `crates/redextape-core/src/value.rs` (`Builtin`, `Value`, `PartialEq`, `Debug`, `fmt_into`)
- Modify: `crates/redextape-core/src/prelude.rs` (`BUILTIN_NAMES`, `ALIASED_BUILTINS`, `type_env`, `runtime_env`, `BUILTIN_TYPES`, `builtin_type`)
- Modify: `crates/redextape-core/src/hover.rs` (`builtin` descriptions for `"int"`, `"nat"`)
- Modify: `crates/redextape-core/src/frontend/c/mod.rs` (`type_text`)
- Modify: `crates/redextape-core/src/frontend/ml/display.rs` (`types_text` / `show_in`)
- Modify: `crates/redextape-core/src/trace/rxm_cursor.rs` & `crates/redextape-core/src/trace.rs` (`ArithFault`, `checked_div`, `checked_mod`, `checked_nat_to_int`, `checked_int_to_nat`)
- Modify: `crates/redextape-core/src/interp.rs` (`apply_builtin` for `NatToInt`, `IntToNat`)
- Modify: `crates/redextape-core/src/tm/rxm.rs` (`SignedRepr`, `zigzag_decode`, `DecodeCx`, `decode_word`, `decode_word_memo`, `decode_word_ty`, `decode_word_ty_at`, `decode_rxm_*`)
- Modify: `crates/redextape-core/src/tm/decode.rs` (pass `SignedRepr::ZigZag` at all 4 calls)
- Modify: `crates/redextape-core/src/tm/defunc.rs` (`BUILTIN_FNS` adds `"int"`, `"nat"`, `"$int"`, `"$nat"`)
- Modify: `crates/redextape-core/src/typeck.rs`, `crates/redextape-core/src/library.rs`, `crates/redextape-core/src/desugar.rs`, `crates/redextape-core/src/lambda/decode.rs`, `crates/redextape-native/src/aot.rs`, `crates/redextape-cli/src/run.rs`, `crates/redextape-core/tests/three_way_oracle.rs` (exhaustive `Ty::Int` / `Value::Int` pass-throughs)

**Interfaces:**
- Produces:
  - `Ty::Int` (depth `0`, `TyIds` kind `(10, 0, "")`, parses/prints `"Int"` in `.rxt`/headers, `"int"` in `.rxc`/`.rxml`, listed in `HEADER_TYPE_NAMES` and `BUILTIN_TYPES`)
  - `Value::Int(i64)` (`PartialEq` distinct from `Value::Nat`, `Debug` `Int(n)`, decimal formatting in all languages)
  - `Builtin::NatToInt`, `Builtin::IntToNat` wired to prelude `"int"` / `"$int"` (`(Nat) -> Int`) and `"nat"` / `"$nat"` (`(Int) -> Nat`)
  - `trace::ArithFault { DivByZero, ModByZero, Overflow, NegativeNat }` (replaces `ZeroDivisor`)
  - `trace::checked_nat_to_int(n: u64) -> Result<i64, ArithFault>` and `trace::checked_int_to_nat(i: i64) -> Result<u64, ArithFault>`
  - `tm::rxm::SignedRepr { TwosComplement, ZigZag }` and `pub(crate) const fn zigzag_decode(u: u64) -> i64`

- [ ] **Step 1: Write failing tests for `Ty::Int`, `Value::Int`, `interp` conversion boundaries, and `SignedRepr` decoding**

Add unit tests in:
- `crates/redextape-core/src/ty.rs`: `int_type_parses_prints_and_is_reserved_in_headers` asserting `parse_ty("Int") == Some(Ty::Int)`, `show(&Ty::Int) == "Int"`, `depth(&Ty::Int) == 0`, `HEADER_TYPE_NAMES.contains(&"Int")`, and distinct `TyIds::id` for `Ty::Int` vs `Ty::Nat`.
- `crates/redextape-core/src/value.rs`: `int_value_equality_and_formatting` asserting `Value::Int(0) != Value::Nat(0)`, `Value::Int(-42) == Value::Int(-42)`, `format!("{:?}", Value::Int(-3)) == "Int(-3)"`, and `format_value_capped` produces `"-9223372036854775808"`, `"0"`, `"42"` for `Language::{Redextape, C, Ml}`.
- `crates/redextape-core/src/interp.rs`: `int_and_nat_builtin_boundaries` asserting `int(0) == Value::Int(0)`, `int(i64::MAX as u64) == Value::Int(i64::MAX)`, `int(i64::MAX as u64 + 1)` -> `Err("integer overflow")`, `int(u64::MAX)` -> `Err("integer overflow")`, `nat(0) == Value::Nat(0)`, `nat(i64::MAX) == Value::Nat(i64::MAX as u64)`, `nat(-1)` -> `Err("cannot convert negative Int to Nat")`, `nat(i64::MIN)` -> `Err("cannot convert negative Int to Nat")`.
- `crates/redextape-core/src/tm/rxm.rs`: `decode_int_distinguishes_twos_complement_and_zigzag` asserting `decode_word_ty(u64::MAX, &[], &Ty::Int, Functions::Refuse, SignedRepr::TwosComplement, &mut b) == Ok(Value::Int(-1))`, `SignedRepr::ZigZag` on `u64::MAX` == `Ok(Value::Int(i64::MIN))`, `SignedRepr::TwosComplement` on `1` == `Ok(Value::Int(1))`, `SignedRepr::ZigZag` on `1` == `Ok(Value::Int(-1))`, `SignedRepr::ZigZag` on `2` == `Ok(Value::Int(1))`, `SignedRepr::ZigZag` on `u64::MAX - 1` == `Ok(Value::Int(i64::MAX))`, and matching checks for `decode_word`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib int_type_parses`
Expected: FAIL to compile (`Ty::Int`, `Value::Int`, `SignedRepr` not defined).

- [ ] **Step 3: Implement `Ty::Int`, `Value::Int`, `Builtin`, `prelude`, `hover`, `ArithFault` conversions, `SignedRepr`, and workspace `Ty` pass-throughs**

Implement across the files listed above:
- `ty.rs`: add `Ty::Int`, `Tok::Int`, `HEADER_TYPE_NAMES` (`[&str; 7]`), `result_refusal` mentioning `Int`, `TyIds::id` discriminant `(10, 0, "")`, and all leaf arms (`depth`, `ground`, `collect_used`, `check_defs`, `subst_params`, `holds_function`).
- `frontend/c/mod.rs` & `frontend/ml/display.rs`: render `Ty::Int` as `"int"`.
- `value.rs`: add `Builtin::{NatToInt, IntToNat}`, `Value::Int(i64)`, `PartialEq`, `Debug`, and `fmt_into` signed decimal formatting.
- `prelude.rs`: add `"int"` / `"nat"` to `BUILTIN_NAMES`, `ALIASED_BUILTINS`, `type_env()`, `runtime_env()`, and `("Int", 0)` to `BUILTIN_TYPES` / `builtin_type`.
- `hover.rs`: add concise descriptions for `"int"` and `"nat"` in `hover::builtin`.
- `trace/rxm_cursor.rs` & `trace.rs`: replace `ZeroDivisor` with `ArithFault { DivByZero, ModByZero, Overflow, NegativeNat }` (`Display`: exact strings from Global Constraints); update `checked_div`/`checked_mod` and add `checked_nat_to_int(n: u64) -> Result<i64, ArithFault>` and `checked_int_to_nat(i: i64) -> Result<u64, ArithFault>`.
- `interp.rs`: wire `Builtin::NatToInt` and `Builtin::IntToNat` in `apply_builtin` via `checked_nat_to_int` and `checked_int_to_nat`.
- `tm/rxm.rs` & `tm/decode.rs`: add `SignedRepr { TwosComplement, ZigZag }` and `pub(crate) const fn zigzag_decode(u: u64) -> i64 { ((u >> 1) as i64) ^ -((u & 1) as i64) }`; thread `SignedRepr` through `DecodeCx`, `decode_word`, `decode_word_memo`, `decode_word_ty`, `decode_word_ty_at`; pass `TwosComplement` from `decode_rxm_*` and `ZigZag` from `tm/decode.rs`.
- `tm/defunc.rs`: add `"int"`, `"nat"`, `"$int"`, `"$nat"` to `BUILTIN_FNS`.
- Workspace `Ty::Int` / `Value::Int` pass-throughs: `typeck.rs` (including `(Ty::Int, Ty::Int)` in `unify` and `trial_unify`, `addable`/`orderable` -> `false` for PR 1, `comparable` -> `Ok(())`), `library.rs`, `desugar.rs` (`how_to_compare` -> `Compare::Nat` placeholder until PR 5), `lambda/decode.rs` (`None` until PR 3), `redextape-native/src/aot.rs` (`Err(AotError::Unsupported(...))` until PR 4), `redextape-cli/src/run.rs` (`mentions_named` -> `false`), `tests/three_way_oracle.rs` (`Ty::Int => "Int"`).

- [ ] **Step 4: Run tests and workspace clippy**

Run:
```bash
cargo nextest run -p redextape-core --lib
cargo nextest run -p redextape-core --test stdlib
cargo clippy --workspace --all-targets -- -D warnings
```
Expected: All pass with 0 warnings.

- [ ] **Step 5: Commit Task 1**

```bash
git add docs/superpowers/specs/2026-12-17-signed-ints-design.md docs/superpowers/plans/2026-12-17-signed-ints-pr1.md crates/
git commit -m "Add Ty::Int, Value::Int, conversion builtins and SignedRepr decoding"
```

---

### Task 2: `Core::Int`, Signed `core::BinOp` (`IAdd..=IGe`), and Reference Interpreter Signed Evaluation

**Files:**
- Modify: `crates/redextape-core/src/core.rs` (`BinOp`, `Core`, `Core::id`, `for_each_child`, `take_core_children`)
- Modify: `crates/redextape-core/src/trace/rxm_cursor.rs` & `crates/redextape-core/src/trace.rs` (`checked_iadd`, `checked_isub`, `checked_imul`, `checked_idiv`, `checked_imod`, temporary `eval_bin` arms)
- Modify: `crates/redextape-core/src/interp.rs` (`eval_inner` for `Core::Int`, `eval_binop` dispatch for unsigned vs signed)
- Modify: `crates/redextape-core/src/desugar.rs`, `crates/redextape-core/src/tm/defunc.rs`, `crates/redextape-core/src/tm/known_closures.rs`, `crates/redextape-core/src/tm/attribute.rs`, `crates/redextape-core/src/tm/lower_rxm.rs`, `crates/redextape-core/src/tm/rxm.rs`, `crates/redextape-core/src/tm/cleanup.rs`, `crates/redextape-core/src/tm/lower_tm.rs`, `crates/redextape-core/src/tm/encoding/binary.rs`, `crates/redextape-core/src/tm/encoding/unary.rs`, `crates/redextape-core/src/lambda/lower.rs`, `crates/redextape-core/src/lambda/encode.rs`, `crates/redextape-core/examples/step_survey.rs`, `crates/redextape-native/src/codegen.rs`, `crates/redextape-native/src/llvm.rs`, `crates/redextape-native/src/ll_text.rs`, `crates/redextape-core/tests/rxm_roundtrip.rs`, `crates/redextape-core/tests/three_way_oracle.rs`

**Interfaces:**
- Consumes: `Value::Int(i64)`, `trace::ArithFault` (Task 1)
- Produces:
  - `Core::Int(NodeId, i64)`
  - `core::BinOp::{IAdd, ISub, IMul, IDiv, IMod, IEq, INe, ILt, ILe, IGt, IGe}`
  - `trace::{checked_iadd, checked_isub, checked_imul, checked_idiv, checked_imod}` each `(i64, i64) -> Result<i64, ArithFault>`

- [ ] **Step 1: Write failing `interp` tests for `Core::Int`, all 11 signed `BinOp`s, truncation, overflow, and dynamic type mismatches**

Add unit tests in `crates/redextape-core/src/interp.rs`:
- `signed_arithmetic_and_comparisons`: evaluates `Core::Int` literals (including `0`, `-1`, `i64::MIN`, `i64::MAX`), `IAdd`/`ISub`/`IMul`, truncation-toward-zero `IDiv`/`IMod` for all 4 sign pairs (`(-7, 2) -> (-3, -1)`, `(7, -2) -> (-3, 1)`, `(-7, -2) -> (3, -1)`, `(7, 2) -> (3, 1)`), and all 6 comparisons `IEq`/`INe`/`ILt`/`ILe`/`IGt`/`IGe` across negative/zero/positive and `i64::MIN < i64::MAX`.
- `signed_overflow_and_zero_divisor_faults`: asserts exact fault strings:
  - `i64::MAX + 1`, `i64::MIN + -1`, `i64::MIN - 1`, `0 - i64::MIN`, `i64::MIN * -1`, `i64::MAX * 2`, `i64::MIN / -1`, `i64::MIN % -1` -> `"integer overflow"`
  - `5 / 0`, `0 / 0`, `-1 / 0` -> `"division by zero"`
  - `5 % 0`, `0 % 0`, `-1 % 0` -> `"remainder by zero"`
- `binop_rejects_mixed_or_wrong_numeric_types`: asserts `Add` on `(Int, Int)`, `IAdd` on `(Nat, Nat)`, `IAdd` on `(Int, Nat)`, and `IEq` on `(Int, Nat)` all return `Err(RuntimeError)` without panicking.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib signed_arithmetic_and_comparisons`
Expected: FAIL to compile (`Core::Int`, `BinOp::IAdd..=IGe` not defined).

- [ ] **Step 3: Implement `Core::Int`, signed `BinOp`s, checked helpers, `interp`, and workspace pass-throughs/stubs**

- `core.rs`: add `Core::Int(NodeId, i64)` and `BinOp::{IAdd, ISub, IMul, IDiv, IMod, IEq, INe, ILt, ILe, IGt, IGe}`; wire `Core::Int` into `id`, `for_each_child`, `take_core_children`.
- `trace/rxm_cursor.rs` & `trace.rs`: add and export `checked_iadd`, `checked_isub`, `checked_imul`, `checked_idiv` (checks `b == 0 -> DivByZero` before `checked_div -> Overflow`), `checked_imod` (checks `b == 0 -> ModByZero` before `checked_rem -> Overflow`). Wire `eval_bin` for all 11 signed ops (converting `a as i64`, `b as i64`, result `as u64` or `u64::from(bool)`).
- `interp.rs`: evaluate `Core::Int(_, n) => Ok(Value::Int(*n))`; split `eval_binop` cleanly between unsigned `Add..=Mod` (requiring `(Value::Nat, Value::Nat)`) and signed `IAdd..=IGe` (requiring `(Value::Int, Value::Int)`).
- Structural pass-throughs for `Core::Int` / signed `BinOp`: `desugar.rs`, `tm/defunc.rs`, `tm/known_closures.rs`, `tm/attribute.rs`, `examples/step_survey.rs`, `tests/three_way_oracle.rs`.
- `tm/lower_rxm.rs`: handle `Core::Int` in `reject_fn_value` / test helpers, and temporarily return `Err(LowerError::Unsupported { node: *id, what: "signed integer literals".into() })` in `lower_into` until Task 3 adds `Instr::LiInt`.
- `tm/rxm.rs` (`bin_mnemonic`) & `tm/cleanup.rs` (`removable`): add the 11 signed `BinOp` arms (`iadd..=icmpge`; `removable` returns `false` for `IAdd..=IMod`, `true` for `IEq..=IGe`).
- Clean non-panicking PR 2–4 backend stubs:
  - `tm/lower_tm.rs`: refuse `Instr::Bin(BinOp::IAdd..=IGe, ..)` via `return refused(b, halt, overflow);`.
  - `tm/encoding/{binary,unary}.rs`: add `BinOp::IAdd..=IGe` to existing `unreachable!` arm in `arith` and `compare`.
  - `lambda/lower.rs`: return `Err(LowerError::Unsupported { .. })` for `Core::Int` and signed `Core::BinOp`; add `Core::Int` to structural walks.
  - `lambda/encode.rs::binop`: return `diverge()` for `IAdd..=IGe` (never panics).
  - `redextape-native/src/{codegen.rs, llvm.rs, ll_text.rs}`: return `Err(LowerFault(...).into())` for `IAdd..=IGe`.
  - `tests/rxm_roundtrip.rs`: add signed `BinOp` arms to the `serde` round-trip match (line 390).

- [ ] **Step 4: Run tests and clippy across feature configurations**

Run:
```bash
cargo nextest run -p redextape-core --lib
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p redextape-native --features ll --all-targets -- -D warnings
```
Expected: All pass with 0 warnings.

- [ ] **Step 5: Commit Task 2**

```bash
git add crates/
git commit -m "Add Core::Int, signed BinOp variants and interpreter semantics"
```

---

### Task 3: `rxm::Instr::{LiInt, NatToInt, IntToNat}`, `.rxm` Syntax/Docs, `lower_rxm`, `cleanup` Fault Preservation, and `rxm_cursor` + `WordTag::Signed`

**Files:**
- Modify: `crates/redextape-core/src/tm/rxm.rs` (`Instr`, `OperandKind::SignedImm`, `Operand::SignedImm`, `operand_str`, `instr_parts`, `instr_reg_over_cap`)
- Modify: `crates/redextape-core/src/tm/rxm_syntax.rs` (`Shape::RSi`, `MNEMONICS` 27 -> 41, `MNEMONIC_DOCS` 41 rows, `bin_op_for`, `parse_signed_imm`, `parse_instr_at`, unit tests)
- Modify: `crates/redextape-core/src/tm/lower_rxm.rs` (`Core::Int -> Instr::LiInt`, `"int"/"$int" -> Instr::NatToInt`, `"nat"/"$nat" -> Instr::IntToNat`)
- Modify: `crates/redextape-core/src/tm/cleanup.rs` (`reads`, `writes`, `reads_mut`, `regs_mut`, `removable`, `arb_instr`, fault-preservation unit tests)
- Modify: `crates/redextape-core/src/trace/rxm_cursor.rs` (`WordTag::Signed`, `Vm::exec` for `LiInt`/`NatToInt`/`IntToNat`/signed `Bin`, `arb_noise`, tagging & parity tests)
- Modify: `crates/redextape-core/src/tm/lower_tm.rs` (`instr_regs`, refuse `LiInt`/`NatToInt`/`IntToNat`)
- Modify: `crates/redextape-native/src/analysis.rs` (`for_each_operand`, `reachable_from`) and `crates/redextape-native/src/lower.rs` (`Walk::instr` refuses `LiInt`/`NatToInt`/`IntToNat` with `LowerFault`)
- Modify: `crates/redextape-core/tests/rxm_roundtrip.rs`, `crates/redextape-core/tests/tm_repeated_registers.rs`, `crates/redextape-core/tests/three_way_oracle.rs`

**Interfaces:**
- Consumes: `Core::Int`, signed `BinOp`, `checked_*`, `ArithFault`, `SignedRepr::TwosComplement` (Tasks 1–2)
- Produces:
  - `rxm::Instr::{LiInt(Reg, i64), NatToInt(Reg, Reg), IntToNat(Reg, Reg)}`
  - `.rxm` mnemonics `ili`, `n2i`, `i2n`, `iadd`, `isub`, `imul`, `idiv`, `imod`, `icmpeq`, `icmpne`, `icmplt`, `icmple`, `icmpgt`, `icmpge` and `OperandKind::SignedImm` (`#{v}`)
  - `WordTag::Signed` (written by `LiInt`, `NatToInt`, `IAdd..=IMod`; `WordTag::Value` written by `IntToNat`, `IEq..=IGe`)

- [ ] **Step 1: Write failing tests for `.rxm` syntax/round-trip, `cleanup` fault preservation, `rxm_cursor` tagging, and `interp == rxm` parity**

Add unit/integration tests in:
- `crates/redextape-core/src/tm/rxm_syntax.rs`:
  - Extend `every_instr()`, `the_table_has_one_row_per_mnemonic_and_no_duplicates` (`41`), `bin_op_for_inverts_bin_mnemonic`, and `every_table_mnemonic_builds_an_instruction`.
  - Add `signed_immediate_roundtrips_extremes_and_rejects_out_of_range`: prints/parses `ili r0, #-9223372036854775808`, `ili r0, #9223372036854775807`, `ili r0, #-1`, `ili r0, #0`, and asserts `parse_program` returns `Err` for `ili r0, #9223372036854775808` and `ili r0, #-9223372036854775809`.
- `crates/redextape-core/src/tm/cleanup.rs`:
  - Add `dead_faulting_signed_ops_and_conversions_are_preserved`: for each of `IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `NatToInt`, `IntToNat` writing an unused register before `li rr, #0; halt`, `clean` keeps the instruction; for dead `LiInt` and each of `IEq..=IGe`, `clean` removes the instruction.
- `crates/redextape-core/src/trace/rxm_cursor.rs`:
  - Extend `every_instruction_tags_its_word_by_the_table` with `LiInt` -> `Signed`, `NatToInt` -> `Signed`, `IntToNat` -> `Value`, `IAdd..=IMod` -> `Signed`, `IEq..=IGe` -> `Value`, plus propagation through `Mov`, `Cons`/`Head`/`Tail`, `Box`/`BoxGet`/`BoxSet`, and `Call`/`Ret`.
- `crates/redextape-core/tests/rxm_roundtrip.rs`:
  - Add `Ty::Int` and `Ty::List(Box::new(Ty::Int))` to `every_admissible_result_type_round_trips`.
  - Add a signed `Program` covering `LiInt`, `NatToInt`, `IntToNat`, and all 11 signed `BinOp`s to print-parse and `serde` round-trip tests.
  - Add `interp_and_rxm_agree_on_signed_core_programs_and_faults`: lowers Core programs directly via `lower_rxm`, runs both `interp::eval` and `RxmCursor` + `decode_rxm_ty_reason`, checking exact value equality, `WordTag::Signed` (including inside lists, boxes, and closures via `decode_closure`), and exact fault strings for all 4 `ArithFault` cases (`i64::MAX + 1`, `0 - i64::MIN`, `i64::MIN / -1`, `i64::MIN % -1`, `5 / 0`, `5 % 0`, `int(i64::MAX + 1)`, `nat(-1)`), both raw and after `cleanup::clean`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib signed_immediate_roundtrips`
Expected: FAIL to compile (`Instr::LiInt`, `WordTag::Signed`, etc. not defined).

- [ ] **Step 3: Implement `rxm` instructions, syntax/docs, `lower_rxm`, `cleanup`, `rxm_cursor`, and PR 2/4 `Instr` stubs**

- `tm/rxm.rs`: add `Instr::{LiInt(Reg, i64), NatToInt(Reg, Reg), IntToNat(Reg, Reg)}`, `OperandKind::SignedImm`, `Operand::SignedImm(i64)` (`TokenClass::Nat`, prints `#{v}`), `instr_parts`, `instr_reg_over_cap`.
- `tm/rxm_syntax.rs`: add `Shape::RSi` (`&[Reg, SignedImm]`), add 14 entries to `MNEMONICS` (total 41) and 14 matching entries to `MNEMONIC_DOCS`, wire `bin_op_for`, `parse_signed_imm`, `parse_instr_at`, and update `OperandKind` match in `every_label_taking_shape_is_covered_by_the_derivation`.
- `tm/lower_rxm.rs`: lower `Core::Int(_, v)` -> `Instr::LiInt(dst, *v)`, `"int" | "$int"` (arity 1) -> `Instr::NatToInt(dst, regs[0])`, `"nat" | "$nat"` (arity 1) -> `Instr::IntToNat(dst, regs[0])`.
- `tm/cleanup.rs`: update `reads`, `writes`, `reads_mut`, `regs_mut`, `removable` (`LiInt` -> `true`; `NatToInt`/`IntToNat` -> `false`; `IAdd..=IMod` -> `false`; `IEq..=IGe` -> `true`), and `arb_instr`.
- `trace/rxm_cursor.rs`: add `WordTag::Signed`, execute `LiInt`/`NatToInt`/`IntToNat` and tag `IAdd..=IMod` with `WordTag::Signed`, `IEq..=IGe` and `IntToNat` with `WordTag::Value`; update `arb_noise`.
- Update `three_way_oracle.rs` (`rxm_result_tags`: `Ty::Int => WordTag::Signed`; `read_by`/`written_by` for `LiInt`/`NatToInt`/`IntToNat`), `tm_repeated_registers.rs` (`regs_of`), `tm/lower_tm.rs` (`instr_regs` + refuse `LiInt`/`NatToInt`/`IntToNat`), `redextape-native/src/analysis.rs` (`for_each_operand`, `reachable_from`), `redextape-native/src/lower.rs` (`Walk::instr` returns `LowerFault`).

- [ ] **Step 4: Run tests and clippy**

Run:
```bash
cargo nextest run -p redextape-core
cargo nextest run -p redextape-core --features serde --test rxm_roundtrip
cargo clippy --workspace --all-targets -- -D warnings
```
Expected: All pass with 0 warnings.

- [ ] **Step 5: Commit Task 3**

```bash
git add crates/
git commit -m "Add signed rxm instructions, syntax, cursor tagging and cleanup preservation"
```

---

### Task 4: `viewmodel.rs` (`RxmWord::of`), `web/bindings/WordTag.ts`, `web/src/rxm-view.ts`, and Full PR 1 Gate

**Files:**
- Modify: `crates/redextape-core/src/viewmodel.rs` (`RxmWord::of` formats `WordTag::Signed` as `(word as i64).to_string()`)
- Regenerate: `web/bindings/WordTag.ts` (git-ignored generated output via `pnpm run build:bindings`) and `pkg/` (`pnpm run build:wasm`)
- Modify: `web/src/rxm-view.ts` (`wordText`, `OPERAND_SHAPES`, `IMM_RE`)
- Modify: `web/tests/node/rxm-fixtures.ts` (`signedWord` helper)
- Modify: `web/tests/node/rxm-view.test.ts` (tests for signed words and signed `.rxm` tokens)

**Interfaces:**
- Consumes: `WordTag::Signed` (Task 3)
- Produces:
  - `RxmWord::of(word, WordTag::Signed)` -> decimal string of `word as i64`
  - `web/bindings/WordTag.ts`: `export type WordTag = "Value" | "Signed" | "List" | "Box";`
  - `rxm-view.ts`: `wordText` returns `w.word` for `'Signed'`, `OPERAND_SHAPES` maps all 14 signed mnemonics, `IMM_RE` accepts negative immediates (`/^#-?\d+$/`)

- [ ] **Step 1: Write failing Rust and TypeScript tests for `RxmWord::of`, `wordText`, and signed `rxmTokens`**

- In `crates/redextape-core/src/viewmodel.rs`: add `rxm_word_formats_signed_words_as_signed_decimal` asserting `RxmWord::of((-3i64) as u64, WordTag::Signed).word == "-3"`, `RxmWord::of(i64::MIN as u64, WordTag::Signed).word == "-9223372036854775808"`, `RxmWord::of(42, WordTag::Signed).word == "42"`, and `RxmWord::of((-1i64) as u64, WordTag::Value).word == "18446744073709551615"`.
- In `web/tests/node/rxm-fixtures.ts`: add `signedWord(word: string): RxmWord` returning `{ word, tag: 'Signed' }`.
- In `web/tests/node/rxm-view.test.ts`: add tests asserting:
  - `wordText(signedWord('-3')) === '-3'` and `wordText(signedWord('-9223372036854775808')) === '-9223372036854775808'`
  - `rxmTokens('ili r0, #-3')` classifies `ili` as `op`, `r0` as `reg`, `#` as `punct`, `-3` as `imm`
  - `rxmTokens('ili r0, #-9223372036854775808')` classifies `-9223372036854775808` as `imm`
  - `rxmTokens` classifies `n2i r0, r1`, `i2n r0, r1`, `iadd r0, r1, r2`, `icmplt r0, r1, r2` with expected `op` and `reg` spans.

- [ ] **Step 2: Run tests to verify failure**

Run:
```bash
cargo test -p redextape-core --lib rxm_word_formats_signed
cd web && pnpm exec vitest run --project node tests/node/rxm-view.test.ts
```
Expected: Both fail (`RxmWord::of` prints `u64`, `wordText` rejects/misses `'Signed'`, `rxmTokens` fails on `ili`/`#-3`).

- [ ] **Step 3: Implement `viewmodel.rs`, regenerate bindings + `pkg/`, and update `web/src/rxm-view.ts`**

- `crates/redextape-core/src/viewmodel.rs`: in `RxmWord::of`, match `tag`: `WordTag::Signed => (word as i64).to_string()`, others `word.to_string()`.
- Regenerate TS bindings and rebuild `pkg/`:
  ```bash
  cd web && pnpm run build:bindings && pnpm run build:wasm
  ```
- `web/src/rxm-view.ts`:
  - `wordText`: add `case 'Signed': return w.word`
  - `OPERAND_SHAPES`: add `ili: RI`, `n2i: RR`, `i2n: RR`, and `iadd`, `isub`, `imul`, `idiv`, `imod`, `icmpeq`, `icmpne`, `icmplt`, `icmple`, `icmpgt`, `icmpge` mapped to `RRR`
  - `IMM_RE`: update to `/^#-?\d+$/`

- [ ] **Step 4: Run targeted tests, web checks, and full PR 1 gate**

Run:
```bash
cargo test -p redextape-core --lib rxm_word_formats_signed
TS_RS_EXPORT_DIR="$PWD/web/bindings" cargo test -p redextape-core --features ts --test ts_bindings
cd web && pnpm run typecheck && pnpm exec biome ci . && pnpm exec vitest run --project node tests/node/rxm-view.test.ts && cd ..
scripts/check-all.sh --no-llvm --no-browser
```
(Also run `scripts/check-all.sh --llvm-only` if LLVM 23 is installed locally; check with `llvm-config --version`.)
Expected: Every leg passes with 0 errors and 0 warnings.

- [ ] **Step 5: Commit Task 4**

```bash
git add crates/redextape-core/src/viewmodel.rs web/src/rxm-view.ts web/tests/node/rxm-fixtures.ts web/tests/node/rxm-view.test.ts
git commit -m "Display WordTag::Signed in viewmodel and web rxm view"
```

---

### Post-PR-1 Note (Deferral per User Instructions)

Do **not** push, open a PR, rebase onto `main`, or merge yet — the signed-ints stack waits to rebase and merge after the duet lanes return and merge. Once PR 1 is green and reviewed on `signed-ints-pr1`, write the PR 2 plan (Binary & Unary TM ZigZag gadgets + TM decoder) and stack PR 2 on top.
