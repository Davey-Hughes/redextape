# Signed Ints PR 3: λ Backend Canonical `(Bool, Church Nat)` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement first-class signed integers in the λ backend using canonical sign-magnitude `(Bool, Church Nat)` pairs, wire `Core::Int`, signed `BinOp`s, and `int`/`nat` builtins in `lambda/lower.rs`, support decoding in `lambda/decode.rs`, and prove cross-backend and foreign-reader parity.

**Architecture:** Represent `Int` as the Scott pair `\s. s sign mag` where `sign` is Scott `false` (`v >= 0`) or `true` (`v < 0`) and `mag` is Church `|v|`, with `mk_int` enforcing canonical zero `(false, 0)`. Every binary signed combinator unpacks `a` and `b` once (`a (\sa.\ma. b (\sb.\mb. ...))`) to avoid normal-order exponential blowup, and `lower.rs` caps `Core::Int` magnitudes at `MAX_LAMBDA_INT_LITERAL = MAX_TERM_DEPTH - 4` (`2,996`) so literal normal forms never exceed `MAX_TERM_DEPTH`.

**Tech Stack:** Rust (`redextape-core`, `cargo-nextest`, `proptest`), existing λ reducer/decoder/oracle/foreign-reader harnesses.

**Spec:** [2026-12-17-signed-ints-design.md](../specs/2026-12-17-signed-ints-design.md) (§7.1–§7.3, §11, §12 PR 3)

## Global Constraints

- Workspace clippy runs with `-D warnings` and denies `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented` in library code (`todo!`/`unimplemented!` banned everywhere). Never pass `--no-verify` on commit.
- Source comments explain *why* only; never cite `file:line` (`scripts/check-citations.sh`) or history (`scripts/check-comments.mjs`).
- Do not add dead code before its first caller; keep every new public/private helper called in the same commit.
- `tests/lambda_foreign_reader.rs` keeps its strict reader independence: never import `LambdaTerm`, `parse_lambda`, `reduce_*`, `decode`, or `decode_lambda_ty` there; derive the foreign `Int` decoder solely from `lambda/encode.rs`'s doc comments.
- All commands below run inside `.claude/worktrees/signed-ints` on branch `signed-ints-pr3` (stacked on `signed-ints-pr2` `674d893d`).

## Review Focus

1. **Canonical zero (`-0` normalization) and `(true, 0)` rejection:** Every signed op (`(-3)+3`, `3+(-3)`, `(-3)-(-3)`, `0-0`, `(-3)*0`, `0*(-3)`, `(-1)/2`, `0/(-2)`, `(-4)%2`, `0%(-2)`, `int(0)`) normalizes to `signed_int(0)` (`\s. s false 0`), never `(true, 0)`, and both `decode` and `decode_lambda_ty` return `None` for a hand-built `(true, 0)` term (pinned in Task 1).
2. **Normal-order non-duplication and fault-as-divergence parity:** `idiv`/`imod` by `0` and `int_to_nat(-1)` hit `Status::HitCap` via `diverge()`, while `int_to_nat(0)` and `int_to_nat(5)` normalize without touching `diverge()`, and recursive / `while`-loop signed programs normalize well within `MAX_REDUCTION_STEPS` (pinned in Tasks 1 and 3).
3. **`MAX_LAMBDA_INT_LITERAL` exact depth boundary and `i64::MIN` safety:** `±2996` lower with exact `depth() == MAX_TERM_DEPTH`; `±2997`, `i64::MAX`, and `i64::MIN` decline as `LowerError::Unsupported` naming the literal's `NodeId` via `v.unsigned_abs()` (never `.abs()` or building `church(1 << 63)`); `decode::signed_int_from_parts` covers `0`, `i64::MAX`, `i64::MIN`, and out-of-range magnitudes cleanly (pinned in Tasks 1 and 2).
4. **Truncating division/remainder across all 4 sign quadrants and full comparison matrix:** `±7 / ±2` (`3, -3, -3, 3`) and `±7 % ±2` (`1, -1, 1, -1`), plus all 6 signed comparisons (`IEq..=IGe`) across negative, zero, and positive operand pairs agree with `i64` (pinned in Tasks 1 and 3).
5. **Compound types, prelude shadowing, and foreign-reader decodability:** `List<Int>`, `(Int, Bool)`, and named sum/record types containing `Int` decode identically under `decode` and `decode_lambda_ty_opaque`; `let mut int` and `let mut nat` rename cleanly without clobbering prelude conversions; `lambda_foreign_reader.rs` independently decodes `Int` and `List<Int>` from printed λ text (pinned in Tasks 1, 2, and 3).

---

### Task 1: Canonical `(Bool, Church Nat)` Encoding, Signed Combinators, and λ Decoder

**Files:**
- Modify: `crates/redextape-core/src/lambda/encode.rs` (module doc, `signed_int`, `mk_int`, `eq_bool`, `xor_bool`, `iadd_sub`, `iadd`, `isub`, `imul`, `idiv`, `imod`, `ieq`, `ine`, `ile`, `ilt`, `igt`, `ige`, `nat_to_int`, `int_to_nat`, `binop` signed arms, unit tests)
- Modify: `crates/redextape-core/src/lambda/reduce.rs` (unit tests for signed arithmetic, comparisons, conversions, canonical zero, and divergence)
- Modify: `crates/redextape-core/src/lambda/decode.rs` (`decode_signed_int`, `signed_int_from_parts`, `Value::Int(_)` arm in `decode`, `Ty::Int` arm in `decode_at`, unit & proptest tests)
- Commit: `docs/superpowers/plans/2026-12-18-signed-ints-pr3.md` alongside this task

**Interfaces:**
- Produces:
  - `lambda::encode::signed_int(v: i64) -> LambdaTerm` — normal form `\s. s sign (church |v|)` (`sign = fls()` for `v >= 0`, `tru()` for `v < 0`)
  - `lambda::encode::nat_to_int() -> LambdaTerm` — `\n.\s. s false n`
  - `lambda::encode::int_to_nat() -> LambdaTerm` — `\x. x (\s.\m. s DIVERGE m)`
  - `lambda::encode::binop(op: BinOp) -> LambdaTerm` — closed combinators for all 11 signed `BinOp` variants (`IAdd..=IGe`)
  - `lambda::decode::decode` and `lambda::decode::decode_lambda_ty` / `decode_lambda_ty_opaque` handling `Value::Int(_)` and `Ty::Int` (bare and inside `List`/`Tuple`/`Named`)

- [ ] **Step 1: Write failing tests for signed encoding, reduction, and decoding**

Add tests in:
- `crates/redextape-core/src/lambda/encode.rs`:
  - `signed_int_has_canonical_sign_magnitude_shape`: verifies `signed_int(0) == \s. s fls 0`, `signed_int(3) == \s. s fls 3`, `signed_int(-3) == \s. s tru 3`, and `depth()` of `signed_int(0)` is `5` while `signed_int(±n)` for `n >= 1` is `n + 4`.
  - Extend `binop_dispatches_arith_and_comparison` to include all 11 signed `BinOp` variants and assert `term.maxfree() == 0` (closed) on every combinator (`binop(op)`, `nat_to_int()`, `int_to_nat()`).
- `crates/redextape-core/src/lambda/reduce.rs`:
  - `signed_add_and_sub_normalize_over_small_operands`: exhaustive sweep for `a, b in -4i64..=4` asserting `nf(iadd a b) == signed_int(a + b)` and `nf(isub a b) == signed_int(a - b)` (checking exact normal form so canonical `(false, 0)` is proved on every zero result).
  - `signed_mul_div_mod_normalize_and_truncate_toward_zero`: sweep `a in -7i64..=7, b in -3i64..=3` for `IMul` and non-zero `b` for `IDiv`/`IMod`, asserting exact `signed_int(a * b)`, `signed_int(a / b)`, `signed_int(a % b)` (explicitly covering `±7 / ±2`, `±7 % ±2`, `(-3) * 0`, `(-1) / 2`, `(-4) % 2`).
  - `signed_comparisons_normalize_to_booleans`: exhaustive sweep for `a, b in -3i64..=3` across `IEq`, `INe`, `ILt`, `ILe`, `IGt`, `IGe`.
  - `signed_conversions_normalize_and_negative_int_to_nat_diverges`: `nat_to_int(0) -> signed_int(0)`, `nat_to_int(5) -> signed_int(5)`, `int_to_nat(signed_int(0)) -> church(0)`, `int_to_nat(signed_int(5)) -> church(5)`, and `int_to_nat(signed_int(-1))`, `idiv(7, 0)`, `imod(-7, 0)` all return `Status::HitCap` at cap `10_000`.
- `crates/redextape-core/src/lambda/decode.rs`:
  - `decodes_signed_ints_and_rejects_non_canonical_negative_zero`: checks `decode` and `decode_lambda_ty` agree on `0`, `5`, `-1`, `-42`; checks hand-built `\s. s true 0` returns `None` from both; checks wrong shapes (`church(0)`, `tru()`, `\s. s`) return `None`.
  - `signed_int_from_parts_handles_i64_boundaries`: unit-tests `signed_int_from_parts` on `(false, 0) => Some(0)`, `(true, 0) => None`, `(false, i64::MAX as u64) => Some(i64::MAX)`, `(false, 1 << 63) => None`, `(true, i64::MAX as u64) => Some(-i64::MAX)`, `(true, 1 << 63) => Some(i64::MIN)`, `(true, (1 << 63) + 1) => None`, `(true, u64::MAX) => None`.
  - `decodes_compound_signed_int_structures`: verifies `List<Int>` (`[-1, 0, 2]`), `(Int, Bool)` (`(-3, true)`), and a named `enum` (`Option<Int>` with `Some(-7)`) decode identically via `decode` and `decode_lambda_ty`.
  - Proptest `signed_int_round_trips(v in -200i64..=200)` checking `decode` and `decode_lambda_ty`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib signed_int_has_canonical`
Expected: FAIL to compile (`signed_int`, `nat_to_int`, `int_to_nat` not defined).

- [ ] **Step 3: Implement signed encoding, combinators, docs, and decoder**

1. **`crates/redextape-core/src/lambda/encode.rs`:**
   - Update the module doc to document the canonical sign-magnitude `Int` encoding (`\s. s sign mag`, `sign = fls()` for `v >= 0`, `tru()` for `v < 0`, canonical zero `\s. s fls 0` so `(true, 0)` is unreachable, and normal form shape) clearly enough for an independent foreign reader.
   - Implement `pub fn signed_int(v: i64) -> LambdaTerm` returning `abs("s", app(app(var(0), sign), church(v.unsigned_abs())))`.
   - Implement private combinators following spec §7.2 (single-unpack `a (\sa.\ma. b (\sb.\mb. ...))`, closed terms with exact de Bruijn indices):
     - `eq_bool = \p.\q. p q (not q)`
     - `xor_bool = \p.\q. p (not q) q`
     - `mk_int = \neg.\mag. is_zero mag (\s. s false 0) (\s. s neg mag)`
     - `iadd_sub(flip_b: bool)` (`iadd = iadd_sub(false)`, `isub = iadd_sub(true)`)
     - `imul`, `idiv`, `imod` (using `div_mod_loop()` and `diverge()` on `is_zero mb`)
     - `ieq`, `ine`, `ile`, `ilt`, `igt`, `ige`
   - Implement `pub fn nat_to_int() -> LambdaTerm` (`\n.\s. s false n`) and `pub fn int_to_nat() -> LambdaTerm` (`\x. x (\s.\m. s DIVERGE m)`).
   - Wire all 11 signed `BinOp` arms in `binop(op)`.
2. **`crates/redextape-core/src/lambda/decode.rs`:**
   - Implement `signed_int_from_parts(neg: bool, mag: u64) -> Option<i64>` and `decode_signed_int(t: &LambdaTerm) -> Option<Value>` matching `Abs(_, App(App(Var(0), sign), mag))`.
   - Wire `Value::Int(_) => decode_signed_int(nf)` in `decode` and `Ty::Int => decode_signed_int(nf)` in `decode_at` (updating stale comments saying `Int` has no λ encoding yet).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p redextape-core --lib lambda::`
Expected: PASS (all `encode`, `reduce`, `decode`, `lower`, `syntax`, `term` lib tests green).

- [ ] **Step 5: Commit**

```bash
git add docs/superpowers/plans/2026-12-18-signed-ints-pr3.md \
        crates/redextape-core/src/lambda/encode.rs \
        crates/redextape-core/src/lambda/reduce.rs \
        crates/redextape-core/src/lambda/decode.rs
git commit -m "Add canonical signed Int combinators and decoder to lambda backend"
```

---

### Task 2: λ Lowering (`Core::Int`, `MAX_LAMBDA_INT_LITERAL`, Signed `BinOp`s, `int`/`nat` Builtins)

**Files:**
- Modify: `crates/redextape-core/src/lambda/lower.rs` (`MAX_LAMBDA_INT_LITERAL`, `resolve`, `lower_expr`, unit tests)
- Modify: `crates/redextape-core/src/lambda.rs` (re-export `MAX_LAMBDA_INT_LITERAL`)

**Interfaces:**
- Consumes: `encode::signed_int`, `encode::nat_to_int`, `encode::int_to_nat`, `encode::binop` (Task 1)
- Produces:
  - `lambda::MAX_LAMBDA_INT_LITERAL: u64 = MAX_TERM_DEPTH as u64 - 4` (`2,996`, re-exported from `lambda`)
  - `lambda::lower` / `lower_mapped` supporting `Core::Int`, signed `Core::BinOp`, and `"int"` / `"$int"` / `"nat"` / `"$nat"` builtins

- [ ] **Step 1: Write failing tests in `crates/redextape-core/src/lambda/lower.rs`**

Add tests:
- `a_signed_literal_above_the_bound_declines_and_the_bound_itself_lowers`:
  - `Core::Int(1, MAX_LAMBDA_INT_LITERAL as i64)` and `Core::Int(2, -(MAX_LAMBDA_INT_LITERAL as i64))` both lower and have exact `depth() == MAX_TERM_DEPTH` and `!reduce::depth_exceeds(&t, MAX_TERM_DEPTH)`.
  - `MAX_LAMBDA_INT_LITERAL as i64 + 1`, `-(MAX_LAMBDA_INT_LITERAL as i64 + 1)`, `i64::MAX`, and `i64::MIN` (inside a `BinOp(IAdd, ...)` so `node` ownership is checked) all return `Err(LowerError::Unsupported { node, what })` with `node` equal to the literal's `NodeId` and `what` naming `2,996` and the literal value.
- `signed_core_ops_and_conversions_lower_and_reduce`:
  - Lowers and reduces `Core::BinOp` (`IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `IEq`, `ILt`), `Core::Apply` of `"int"`/`"$int"` and `"nat"`/`"$nat"`, and first-class `"int"` passed to a higher-order lambda `(|f| f(5))(int)`, checking decoded `Value::Int` / `Value::Nat` / `Value::Bool`.
  - Checks `lower_mapped` resolves the recorded `Path` of a `Core::Int` leaf directly to `encode::signed_int(v)` and tags a signed `Core::BinOp` root `App` with `owner() == Some(binop_id)`.
- Extend `a_let_mut_named_like_a_prelude_function_is_renamed` with `("nat(int(5))", "int")` and `("nat(int(5))", "nat")` so `let mut int` / `let mut nat` shadowing is pinned.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib a_signed_literal_above_the_bound`
Expected: FAIL to compile (`MAX_LAMBDA_INT_LITERAL` not defined) / fail on `Unsupported { what: "signed integer literals" }`.

- [ ] **Step 3: Implement lowering and re-export**

1. **`crates/redextape-core/src/lambda/lower.rs`:**
   - Define `pub const MAX_LAMBDA_INT_LITERAL: u64 = MAX_TERM_DEPTH as u64 - 4;` beside `MAX_LAMBDA_LITERAL` with doc explaining the 4 nodes above `church(|v|)` (`\s. s sign (church |v|)`).
   - In `resolve`: add `"int" => Some(encode::nat_to_int())`, `"nat" => Some(encode::int_to_nat())`, `"$int" => Some(encode::nat_to_int())`, `"$nat" => Some(encode::int_to_nat())`.
   - In `lower_expr`:
     - Replace `Core::Int(id, _) => Err(...)` with the magnitude cap check (`v.unsigned_abs() > MAX_LAMBDA_INT_LITERAL` -> `Err(LowerError::Unsupported { node: *id, what: format!("a signed integer literal with magnitude above {} (this one is {v})", crate::grouped(MAX_LAMBDA_INT_LITERAL)) })`) and `Core::Int(_, v) => Ok(encode::signed_int(*v))`.
     - Remove the `Core::BinOp(id, op, _, _) if op.is_signed()` refusal so signed `BinOp`s flow through the standard `Core::BinOp` arm (`encode::binop(*op)` with provenance paths and `app_owned`).
2. **`crates/redextape-core/src/lambda.rs`:**
   - Re-export `MAX_LAMBDA_INT_LITERAL` in `pub use lower::{...};`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p redextape-core --lib lambda::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/redextape-core/src/lambda/lower.rs crates/redextape-core/src/lambda.rs
git commit -m "Lower Core::Int, signed ops and int/nat builtins in lambda backend"
```

---

### Task 3: Signed Cross-Backend Oracles (`lambda_oracle`, `three_way_oracle`) and Foreign Reader (`lambda_foreign_reader`)

**Files:**
- Modify: `crates/redextape-core/tests/lambda_oracle.rs` (Core-level signed two-way oracle + `.rxt` `int`/`nat` surface cases)
- Modify: `crates/redextape-core/tests/three_way_oracle.rs` (Core-level four-way signed oracle: reference == λ == Unary TM == Binary TM, plus `.rxt` `int`/`nat` surface cases)
- Modify: `crates/redextape-core/tests/lambda_foreign_reader.rs` (`FTy::Int`, `FTy::ListInt`, doc-derived `decode_int` / `decode_list_int`, `Value::Int` in `same_value`, signed Core fixtures and `.rxt` `int`/`nat` rows)

**Interfaces:**
- Consumes: `lambda::{lower, run_lambda, decode, decode_lambda_ty_opaque, print_lambda}` (Tasks 1–2), `interp::eval`, `tm::{run_tm_fitted, decode_tape_reason, decode_tape_ty_opaque}`

- [ ] **Step 1: Add signed tests to `lambda_oracle.rs`, `three_way_oracle.rs`, and `lambda_foreign_reader.rs`**

1. **`crates/redextape-core/tests/lambda_oracle.rs`:**
   - Add `.rxt` `int`/`nat` rows (`"int(5)"`, `"nat(int(5))"`, `"int(3) == int(3)"`, `"int(3) != int(4)"`, `"[int(1), int(2)] == [int(1), int(2)]"`) to the surface oracle.
   - Add `two_way_oracle_on_signed_core_programs` running `interp::eval` vs `run_lambda` + `decode` + `decode_lambda_ty_opaque` over Core-constructed programs covering:
     - Arithmetic (`-3 + 5`, `3 - 5`, `-3 - -5`, `-3 * 4`, `-3 * -4`, `-3 * 0`),
     - Truncating `/` and `%` across all 4 sign quadrants (`7/2`, `-7/2`, `7/-2`, `-7/-2`, `7%2`, `-7%2`, `7%-2`, `-7%-2`, `-1/2`, `-4%2`),
     - All 6 signed comparisons (`IEq..=IGe`) on negative/zero/positive pairs,
     - Conversions (`int(0)`, `int(6)`, `nat(0)`, `nat(6)`, first-class `map` with `int` and `nat`),
     - Compound `List<Int>` (`[-2, 0, 3]`), recursive signed `LetRec` sum (`-3 + -2 + -1 + 0 = -6`), and store-passing `let mut` / `while` accumulating signed `Int`,
     - Fault parity (`RuntimeError` vs `LambdaRun::HitCap`) on `7 / 0`, `-7 % 0`, and `nat(-1)`.
2. **`crates/redextape-core/tests/three_way_oracle.rs`:**
   - Add `four_way_oracle_on_signed_core_programs` asserting `interp::eval == λ == Unary TM == Binary TM` (both witness decode and `_opaque` type decode on every leg) over Core-constructed signed programs (fitting Unary's `-32..=31` range):
     - Signed arithmetic, comparisons, truncating `/` and `%` across all 4 sign quadrants, canonical zero results, `int`/`nat` conversions, `List<Int>` (`[-2, 0, 3]`), `(Int, Bool)` tuple (`(-3, true)`), recursive `LetRec` signed sum, `let mut`/`while` signed accumulator,
     - Fault parity (`RuntimeError`, `LambdaRun::HitCap`, `TmRun::HitCap`, `TmRun::HitCap`) on `7 / 0`, `-7 % 0`, and `nat(-1)`,
     - Surface `.rxt` four-way checks via `assert_three_way` for `"int(5)"`, `"nat(int(5))"`, `"int(2) == int(2)"`, `"int(2) != int(3)"`, `"[int(1), int(2)]"`.
3. **`crates/redextape-core/tests/lambda_foreign_reader.rs`:**
   - Extend `FTy` with `Int` and `ListInt`; add `Value::Int(x) == Value::Int(y)` to `same_value`.
   - Implement `decode_int` and `decode_list_int` derived strictly from `encode.rs`'s doc comments (matching `Abs(App(App(Var(0), sign), mag))`, rejecting non-canonical `(true, 0)`).
   - Add `.rxt` rows `("int(5)", FTy::Int)` and `("nat(int(5))", FTy::Nat)` to `CORPUS`.
   - Add `foreign_reader_agrees_with_the_reference_on_signed_core_fixtures` constructing signed Core programs (`-3 + 5`, `3 - 5`, `-7 / 2`, `-7 % 2`, `(-3) + 3` canonical zero, `[-1, 0, 2]` as `List<Int>`), running `lower` -> `print_lambda` -> `foreign_parse` -> `foreign_reduce` (`steps > 0`) -> `foreign_decode`, and comparing against `interp::eval` via `same_value`.

- [ ] **Step 2: Run the new integration tests**

Run:
```bash
cargo test -p redextape-core --test lambda_oracle --test lambda_foreign_reader
cargo test -p redextape-core --test three_way_oracle signed
```
Expected: PASS (all new oracle and foreign-reader tests green).

- [ ] **Step 3: Run full local gate**

Run: `scripts/check-all.sh --no-llvm --no-browser` (redirecting long output to a scratch log under `~/.local/state/agents/redextape/signed-ints/scratch/` and checking exit status and summary).
Expected: Exit 0 (all workspace tests, clippy `-D warnings`, fmt, wasm32 check, and static `check-*` scripts clean).

- [ ] **Step 4: Commit**

```bash
git add crates/redextape-core/tests/lambda_oracle.rs \
        crates/redextape-core/tests/three_way_oracle.rs \
        crates/redextape-core/tests/lambda_foreign_reader.rs
git commit -m "Add signed Int lambda oracle, four-way oracle and foreign-reader tests"
```
