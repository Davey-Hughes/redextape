# Signed Ints PR 5: Frontends, `{integer}` Typeck, Casts, Patterns, Desugar, Stdlib, Hover & 5 Grammars Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Enable first-class 64-bit signed integers (`Int` in `.rxt`, `int` in `.rxc`/`.rxml`) across all three frontends, `{integer}` type inference with deferred defaulting to `Int`, deferred numeric method dispatch (`sum`, `sort`, `to_string`), idempotent rxC `(int)`/`(nat)` casts, rxC `char`/`enum` aliasing `int`, negative literal patterns, signed desugaring (including `#337` `Core::Demand` compound-assign parity), the Rust-style stdlib split, literal hover, all 5 tree-sitter grammars, and web/CLI/LSP/native gates.

**Architecture:** Build bottom-up so every commit compiles and passes `cargo clippy --workspace --all-targets -- -D warnings` with no dead code before its first caller. Tasks 1–2 extend the AST (`Expr::Neg`, `Expr::Cast`, `PatternKind::Int`, signed `IntConsts`), `pattern.rs` (`Ctor::Num(i128)`), all AST walkers, signed desugaring, and all 3 parsers while keeping `{integer}` defaulting on `Nat` so existing tests stay green. Task 3 atomically flips `{integer}` inference + `Int` defaulting + rxC `char`/`enum` -> `Int` + stdlib split + hover in `redextape-core`. Tasks 4–7 update core integration tests, downstream crates/snapshots/baselines, all 5 tree-sitter grammars + `.wasm`s + golden/README figures, and the web `pkg*` + carry-over fixes before running the full gate.

**Tech Stack:** Rust (`redextape-core`, `redextape-native`, `redextape-clif`, `redextape-mc`, `redextape-cli`, `redextape-lsp`, `redextape-wasm`, `redextape-grammar-check`), Tree-sitter (`0.25.10` via `.tools/tree-sitter`, Docker for `.wasm` rebuilds), TypeScript/Vitest/Biome (`web/`), `wasm-pack`, `cargo-nextest`.

**Spec:** [2026-12-17-signed-ints-design.md](../specs/2026-12-17-signed-ints-design.md) (§1, §3.3, §4, §9, §10.1, §11, §12 PR 5, §13)

## Global Constraints

- Workspace clippy runs with `-D warnings` and denies `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented` in library code (`todo!`/`unimplemented!` banned everywhere). Never pass `--no-verify` on commit.
- Source comments explain *why* only; never cite `file:line` (`scripts/check-citations.sh`) or history (`scripts/check-comments.mjs`), and keep symbol citations accurate (`scripts/check-attributions.sh`).
- Do not add dead code before its first caller; every new helper, enum variant, or trait method is used in the same commit.
- `{integer}` is NEVER added to `Ty` (spec §3.1): it lives solely in `typeck::Infer::int_vars` and is never quantified in `Scheme::vars`.
- Default integer type is `Int` (`int` in rxC/rxML); unsuffixed literals infer to `Int` or `Nat` from context and default to `Int` at `fn` run finalization and program end, staying open across local `let`/`let mut` bindings (spec §4.1).
- Negated literals `-v` with `v <= 1 << 63` (including `i64::MIN = -9223372036854775808`) desugar directly to `Core::Int(id, v.wrapping_neg() as i64)`; non-literal `-x` desugars to `Core::BinOp(BinOp::ISub, Core::Int(0), x)` (spec §3.4, §4.3).
- Bare builtin names (`int`, `nat`, `code`, `char`, `head`, etc.) remain direct-call builtins in `tm/defunc.rs` (refused as bare first-class values with `"builtin \`<name>\` used as a value"` to preserve pinned CLI/WASM/core contracts; `|x| int(x)` works everywhere and bare `int` works on `interp` and λ).
- rxC `char` and `enum` alias `int`; `(int)e` and `(nat)e` casts are idempotent (`Expr::Cast`), while all other C casts (e.g. `(u64)1`, `(bool)1`) stay refused.
- rxML unary `-` has exact OCaml precedence (tighter than `*`/`/`/`mod`, looser than application, not in `starts_atom`: `f - 3` and `f -3` are subtraction; `f (-3)` applies `f` to `-3`; `-f x` is `-(f x)`). `~-` is out of scope for v1.
- PR 6 owns the full shipped-example measurement gate and final example migration; PR 5 makes only minimal compatibility edits to shipped examples that otherwise fail typecheck (`parse-digits.rxc`, `box-span.rxc`) or Unary TM overflow (`arithmetic.rxt`, `closure.rxt` temporarily annotated `Nat` until PR 6 measures all examples).
- All commands run inside `/home/davey/projects/redextape/.claude/worktrees/signed-ints` on branch `signed-ints-pr5` (branched from `origin/main` `defcab61`).

## Review Focus

1. **Silent AST walker gaps on wildcard matches (`exits.rs`, `desugar.rs::parts_of`/`rebuild`, `printer.rs::bp_of`):** Control-flow exits (`break`/`return`/`continue`) nested inside unary `-` or rxC casts (`-(return 1)`, `(int)(break 2)`) and precedence printing of nested negation (`-(-x)` vs `--x`, `-(a + b)`) fail silently if wildcard arms are missed (pinned in Tasks 1 and 2).
2. **`i64::MIN` boundary and `0` vs `-0` pattern reachability across all three frontends:** `-9223372036854775808` must parse, typecheck, match, and round-trip without overflow in `.rxt`, `.rxc`, and `.rxml`, while `9223372036854775808` (positive as `Int`) and `-9223372036854775809` are rejected with exact range errors, and `0` followed by `-0` in `match`/`switch` is caught as unreachable via `Ctor::Num(i128)` (pinned in Tasks 1, 2, and 3).
3. **`#337` unread-fault parity on signed compound assignments and field-path compound assignments (`x += e`, `p.x += e`, `-x`, `(nat)x`):** Both `lower_compound_at` and `rebuild_at` in `desugar.rs` must wrap faulting `Int` compound ops in `Core::Demand(Shape::Int)` so an unread overflowing `x += 1` or `p.x *= 2` faults on λ just like `interp`/`rxm`/native (pinned in Tasks 1 and 4).
4. **Deferred `{integer}` inference across `let mut`, `method_pending` (`sum`/`sort`/`to_string`), `range_pending`, `SettledDeadCode`, and rxML `{integer}` formatting:** `let mut i = 0; while i < xs.len() { i += 1; }`, `xs.len() + (0..(match 0 { _ => 2 })).sum()` (`mini.rs`), `fn total(xss) { xss.map(|xs| xs.sum()).sum() }` (`stdlib.rs`), `let n: Nat = [1, 2, 3].sum()`, and dead-code replay must resolve without annotations, and rxML diagnostics must print `{integer}` (never `'{integer}`) (pinned in Tasks 3 and 4).
5. **Negative index/count guards on `#335`/`#336` stdlib functions and `parse_int` overflow:** `list.rxc`'s `nth(xs, -1)`, `list.rxml`'s `List.nth xs (-1)` and `List.nth_opt xs (-1)`, and `string.rxml`'s `String.make (-1) 'a'` must handle negative inputs cleanly (fault or `None`, never infinite recursion or silently returning `head(xs)`), and `String::parse_int` must accept `"-9223372036854775808"` and fault on `"9223372036854775808"` / `"-9223372036854775809"` / `""` / `"-"` (pinned in Tasks 3 and 4).

---

### Task 1: AST Extensions, `Ctor::Num(i128)`, All AST Walkers, and Signed Desugaring

**Files:**
- Modify: `crates/redextape-core/src/ast.rs` (`CastTarget`, `Expr::Neg`, `Expr::Cast`, `PatternKind::Int`, rename/widen `Stmt::NatConsts`/`NatConstItem`/`Expr::NatConst`/`PatternKind::NatConst` -> `IntConsts`/`IntConstItem`/`IntConst` with `value: i64`, `Drop` worklist `take_expr_children`/`take_stmt_children`, `span`, `collect_bindings`)
- Modify: `crates/redextape-core/src/nav.rs` & `crates/redextape-lsp/src/language.rs` (rename `DefKind::{NatConsts, NatConst}` -> `IntConsts`, `IntConst` if renamed, plus unit test in `language.rs`)
- Modify: `crates/redextape-core/src/pattern.rs` (replace `Ctor::Nat(u64)` with `Ctor::Num(i128)`, handle `PatternKind::Int`/`IntConst`, update `nodes`, `lower`, `missed`, `show`/`write`)
- Modify: `crates/redextape-core/src/frontend/ml/display.rs` (update `write_pattern` for `Ctor::Num(i128)`, parenthesizing negative values inside `Ctor::Variant` payload such as `Some (-1)`)
- Modify: `crates/redextape-core/src/frontend/ml/arity.rs` (add `Expr::Neg` and `Expr::Cast` arms in `Resolver::expr`; update `Expr::IntConst`)
- Modify: `crates/redextape-core/src/frontend/c/{mod.rs,parser.rs}` (rename `NatConsts`/`NatConstItem`/`NatConst` -> `IntConsts`/`IntConstItem`/`IntConst` keeping `value` widened to `i64` in AST; keep existing unsigned parsing until Task 2)
- Modify: `crates/redextape-core/src/binder.rs` (`pattern_paths`, `pattern_nat_consts` -> `pattern_int_consts`, `expr`, `block`)
- Modify: `crates/redextape-core/src/exits.rs` (exhaustive `stmt`/`expr` AND wildcard `always_exits`/`breaks_loop`/`has_exit` for `Expr::Neg`/`Expr::Cast`)
- Modify: `crates/redextape-core/src/lints.rs` (`stmt`, `expr`)
- Modify: `crates/redextape-core/src/mutability.rs` (`stmt`, `expr`)
- Modify: `crates/redextape-core/src/library.rs` (`Body::bind_pattern`, `Body::expr`, `Body::check_body`)
- Modify: `crates/redextape-core/src/hover.rs` (`walk`, `pattern_literal` arms for `Neg`/`Cast`/`PatternKind::Int`/`IntConsts`)
- Modify: `crates/redextape-core/src/printer.rs` (`bp_of`, `expr_prec`, `stmt`, `pattern`, handling `Expr::Neg` with unambiguous `-(-x)` parenthesizing, `Expr::Cast`, `PatternKind::Int`, `Stmt::IntConsts`)
- Modify: `crates/redextape-core/src/typeck.rs` (minimal arms for `Expr::Neg`, `Expr::Cast`, `PatternKind::Int`, `IntConsts`/`IntConst`, `TypedSite::Cast`; extend `addable`/`orderable` for `Ty::Int`; allow `Ty::Int` in `operator_type` and record `TypedSite::Operands` for `Sub`/`Mul`/`Div`/`Mod` when `Ty::Int`)
- Modify: `crates/redextape-core/src/desugar.rs` (`lower_expr_at` for `Expr::Neg`/`Expr::Cast`/`IntConst`, `parts_of`/`rebuild` for `Neg`/`Cast`, `assigned_names`/`children`/`free_member_refs`/`lower_items_at`, `Check::Int(i64)` + `Plan::{test,binds}` + `Emit::tests` for `PatternKind::Int`, `lower_typed_eq` rewriting `Add..=Mod` & `Lt..=Ge` for `Ty::Int`, and fixing `lower_compound_at` + `rebuild_at` to wrap faulting `Int` compound assignments in `Core::Demand(Shape::Int)` and `Nat` div/mod in `rebuild_at`)
- Commit: `docs/superpowers/plans/2026-12-21-signed-ints-pr5.md` alongside this task

**Interfaces:**
- Produces:
  - `ast::CastTarget { Int, Nat }`, `Expr::Neg { operand: Box<Expr>, span: Span }`, `Expr::Cast { target: CastTarget, operand: Box<Expr>, span: Span }`, `PatternKind::Int(i64)`
  - `Stmt::IntConsts`, `IntConstItem { ..., value: i64, ... }`, `Expr::IntConst { name, value: i64, span }`, `PatternKind::IntConst { name, value: i64 }`
  - `pattern::Ctor::Num(i128)`
  - `typeck::TypedSite::Cast`
  - `desugar` lowering `Expr::Neg`, `Expr::Cast`, `PatternKind::Int`, signed `BinOp`s (`IAdd..=IGe`), and `Core::Demand(Shape::Int)` on `lower_compound_at` and `rebuild_at`

- [ ] **Step 1: Write failing unit tests for `Ctor::Num(i128)`, `exits.rs` inside `Neg`/`Cast`, `ast::Drop` deep `Neg`, and `desugar` signed ops + compound-assign `Core::Demand`**

Add unit tests in:
- `crates/redextape-core/src/pattern.rs`:
  - `zero_and_negative_zero_patterns_collide`: checks `PatternKind::Nat(0)` followed by `PatternKind::Int(0)` reports arm 1 as unreachable, and `PatternKind::Int(i64::MIN)` + `PatternKind::Nat(u64::MAX)` are distinct in `Ctor::Num(i128)`.
- `crates/redextape-core/src/exits.rs`:
  - `exit_inside_neg_and_cast_is_detected`: constructs `Expr::Neg(Expr::Break { .. })` and `Expr::Cast(CastTarget::Int, Expr::Return { .. })` and asserts `always_exits`, `breaks_loop`, and `has_exit` all detect them.
- `crates/redextape-core/src/desugar.rs`:
  - `neg_min_literal_desugars_to_core_int_min`: verifies `Expr::Neg(Expr::Nat(1u64 << 63))` desugars directly to `Core::Int(_, i64::MIN)` (no `BinOp::ISub`).
  - `signed_compound_and_path_assign_emit_shape_int_demand`: verifies `x += y` and `p.x *= y` with `TypedSite::Operands == Ty::Int` emit `Core::BinOp(_, BinOp::IAdd | BinOp::IMul, ..)` wrapped in `Core::Demand(_, Shape::Int, ..)`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib zero_and_negative_zero_patterns_collide`
Expected: FAIL to compile (`PatternKind::Int`, `Expr::Neg`, `Expr::Cast` not defined).

- [ ] **Step 3: Implement AST extensions, `Ctor::Num(i128)`, all walker updates, minimal `typeck` arms, and signed desugaring**

1. `crates/redextape-core/src/ast.rs`: add `pub enum CastTarget { Int, Nat }`, `Expr::Neg`, `Expr::Cast`, `PatternKind::Int(i64)`; rename `NatConsts`/`NatConstItem`/`NatConst` -> `IntConsts`/`IntConstItem`/`IntConst` with `value: i64`; wire `take_expr_children`, `take_stmt_children`, `span`, `collect_bindings`.
2. `crates/redextape-core/src/pattern.rs` & `frontend/ml/display.rs`: replace `Ctor::Nat(u64)` with `Ctor::Num(i128)`; in `ml::display::write_pattern`, parenthesize `Ctor::Num(n)` when `n < 0` inside `Ctor::Variant` payload (`Some (-1)`).
3. Update all exhaustive and wildcard walkers listed in **Files** (`binder.rs`, `exits.rs`, `lints.rs`, `mutability.rs`, `library.rs`, `hover.rs`, `printer.rs`, `frontend/ml/arity.rs`, `frontend/c/{mod.rs,parser.rs}`, `nav.rs`, `redextape-lsp/src/language.rs`). In `printer.rs::expr_prec`, parenthesize `Expr::Neg` whose operand is `Expr::Neg` (`-(-x)`) so it never prints `--x`, and give `Expr::Neg` & `Expr::Cast` `NOT_BP` (`6`) in `bp_of`.
4. `crates/redextape-core/src/typeck.rs`: add `TypedSite::Cast`; handle `Expr::Neg` (literal fast-path `<= 1 << 63` -> `Ty::Int`, else expect `Ty::Int`), `Expr::Cast` (allow `Int | Nat`, record `(span, TypedSite::Cast) -> operand_ty`, return target), `PatternKind::Int` (unify `Ty::Int`), `Stmt::IntConsts` / `Expr::IntConst` / `PatternKind::IntConst`; allow `Ty::Int` in `addable`, `orderable`, and `operator_type` (recording `TypedSite::Operands` for all `Int` arithmetic/comparison ops including `Sub`/`Mul`/`Div`/`Mod`).
5. `crates/redextape-core/src/desugar.rs`:
   - Lower `Expr::Neg`: literal `Expr::Nat { value, .. }` -> `Core::Int(id, value.wrapping_neg() as i64)`, else `Core::BinOp(id, BinOp::ISub, Core::Int(0), lowered)`.
   - Lower `Expr::Cast`: look up `(span, TypedSite::Cast)`: same type -> `lowered`; `Nat -> Int` -> `$int(lowered)`; `Int -> Nat` -> `$nat(lowered)`.
   - Add `Check::Int(i64)` in pattern lowering (`PatternKind::Int(i)` -> `BinOp::IEq` against `Core::Int(i)`).
   - Add `Expr::Neg` & `Expr::Cast` to `parts_of` and `rebuild` (early-exit hoisting).
   - Extend `lower_typed_eq` to rewrite `Add`/`Sub`/`Mul`/`Div`/`Mod`/`Lt`/`Le`/`Gt`/`Ge` to `IAdd..=IGe` when `types.get(&(span, TypedSite::Operands)) == Some(&Ty::Int)`.
   - Fix `lower_compound_at` and `rebuild_at`: check `g.types.get(&(span, TypedSite::Operands)) == Some(&Ty::Int)` and wrap the compound `Core::BinOp` in `Core::Demand(UNNUMBERED, Shape::Int, ..)` (or `Shape::Nat` for `Nat` `Div`/`Mod`), matching `value_may_fault`, `expr_may_fault`, and `lower_for_clause_at`.

- [ ] **Step 4: Run tests and clippy to verify pass with zero regressions**

Run:
```bash
cargo nextest run -p redextape-core --lib
cargo nextest run -p redextape-lsp --lib outline_kind
cargo clippy --workspace --all-targets -- -D warnings
```
Expected: PASS (all existing `redextape-core` lib tests and new Task 1 tests green; clippy clean).

- [ ] **Step 5: Commit**

```bash
git add docs/superpowers/plans/2026-12-21-signed-ints-pr5.md \
        crates/redextape-core/src/ \
        crates/redextape-lsp/src/language.rs
git commit -m "Add signed Int AST nodes, Ctor::Num, walkers and signed desugaring"
```

---

### Task 2: Frontends (`.rxt`, `.rxc`, `.rxml`) — `Int`/`int`, Unary `-`, Negative Patterns, rxC Casts & Signed `enum`

**Files:**
- Modify: `crates/redextape-core/src/parser.rs` (`parse_prefix` unary `-` at BP 6 with depth check; `parse_pattern_leaf` negative literal `-v` validating `v <= 1 << 63` -> `PatternKind::Int`; `starts_pattern` adding `TokenKind::Minus`; leave `TokenKind::Minus` out of `starts_value` so `continue - 1` stays binary while `break -1` / `return -1` parse via `ends`)
- Modify: `crates/redextape-core/src/frontend/c/lexer.rs` (`"int" => Tok::IntTy`, remove `"int"` from `RESERVED`)
- Modify: `crates/redextape-core/src/frontend/c/mod.rs` (`class_of` `Tok::IntTy => TokenClass::Keyword`, `type_expr` `("Int", []) => "int"`)
- Modify: `crates/redextape-core/src/frontend/c/parser.rs` (remove `"int"` from `TYPE_WORDS` and `NAT_WORDS`, update `NAT_WORDS` hint to ``use `int` or `nat` ``; map `Tok::IntTy => TypeExprKind::Named("Int")`; update `at_type`, `at_function_start`, `primary` type refusal; replace `Tok::Minus` refusal in `prefix()` with `Expr::Neg` respecting `depth_limit`; recognize `(int)e` / `(nat)e` in `prefix()` -> `Expr::Cast` while keeping all other C casts refused; widen `enumerators` / `Enumerator` to `i64` with optional leading `-` on enumerator literals; update `case_label` & `switch_inner` `seen: HashSet<i128>` to accept `-<nat>` -> `PatternKind::Int`)
- Modify: `crates/redextape-core/src/frontend/ml/lexer.rs` (update `.` float error to neutral `"floats are not supported"` instead of `"numbers are naturals"`)
- Modify: `crates/redextape-core/src/frontend/ml/lower.rs` (`builtin_type_name`: add `"int" => "Int"`)
- Modify: `crates/redextape-core/src/frontend/ml/display.rs` (`write_type_expr`: add `"Int" => "int"`)
- Modify: `crates/redextape-core/src/frontend/ml/parser.rs` (remove unary `-` refusal in `application`; add OCaml-precedence prefix `-` with right BP 15 — tighter than `*`/`/`/`mod` at `(14, 15)` and looser than application, NOT in `starts_atom`; accept `-<nat>` in `atom_pattern` validating `<= 1 << 63` -> `PatternKind::Int` and add `TokenKind::Minus` to `starts_atom_pattern`)
- Modify: `crates/redextape-core/src/frontend/ml/tests.rs` & `currying_tests.rs` (update test shape helpers for `Expr::Neg` and `PatternKind::Int`)

**Interfaces:**
- Consumes: `Expr::Neg`, `Expr::Cast`, `CastTarget`, `PatternKind::Int`, `Stmt::IntConsts`, `Expr::IntConst`, `PatternKind::IntConst` from Task 1.
- Produces:
  - `.rxt` parses `Int`, unary `-e` (including `-9223372036854775808`, `break -1`, `return -1`, `-5.abs()` = `-(5.abs())`), and negative patterns `-1` / `-9223372036854775808`.
  - `.rxc` parses `int`, unary `-e`, idempotent `(int)e`/`(nat)e` casts, signed `enum { ERR = -1, OK = 0 }`, and `case -1:`.
  - `.rxml` parses `int`, OCaml-precedence unary `-e` (`f - 3`, `f -3`, `f (-3)`, `-f x`, `-2 + 3`, `1 + -2`, `-1 :: xs`, `Some (-1)`), and negative patterns `-1`.

- [ ] **Step 1: Write failing parser, precedence, range, and round-trip tests for all 3 frontends**

Add unit tests in:
- `crates/redextape-core/src/parser.rs`:
  - `parse_unary_neg_precedence_and_min`: `-5.abs()` -> `Neg(Method(Nat(5), "abs"))`, `(-5).abs()` -> `Method(Neg(Nat(5)), "abs")`, `- -3` -> `Neg(Neg(Nat(3)))`, `break -1` / `return -1` take `Neg(Nat(1))`, `-9223372036854775808` parses cleanly, pattern `-9223372036854775808` -> `PatternKind::Int(i64::MIN)`, pattern `-9223372036854775809` produces out-of-range diagnostic, printer round-trips `-(-x)` without forming `--x`.
- `crates/redextape-core/src/frontend/c/parser.rs` (or `c/mod.rs` tests):
  - `parse_c_int_neg_cast_enum_and_negative_case`: `int f(int x) { return -x; }`, `(int)x`, `(nat)x`, `(int)(nat)x` parse as `Expr::Cast`, `(bool)x` and `(u64)1` still refuse with `"a cast is not supported in rxC"`, `enum { ERR = -1, ZERO, ONE };` assigns `-1, 0, 1`, `case -1:` parses `PatternKind::Int(-1)`, duplicate `case -0:` after `case 0:` is rejected, `short x;` suggests ``use `int` or `nat` ``.
- `crates/redextape-core/src/frontend/ml/tests.rs`:
  - `ml_unary_minus_ocaml_precedence_and_patterns`: asserts AST shapes for `f - 3`, `f -3` (both `Binary(Sub, f, 3)`), `f (-3)` (`Call(f, [Neg(3)])`), `-f x` (`Neg(Call(f, [x]))`), `-2 + 3` (`Binary(Add, Neg(2), 3)`), `1 + -2` (`Binary(Add, 1, Neg(2))`), `-1 :: xs` (`Cons(Neg(1), xs)`), `Some (-1)` (`Call(Some, [Neg(1)])`), `match x with -1 -> 0 | -9223372036854775808 -> 1 | _ -> 2`, and `int` type annotation.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib parse_unary_neg_precedence_and_min`
Expected: FAIL (parser rejects unary `-` and negative patterns).

- [ ] **Step 3: Implement `.rxt`, `.rxc`, and `.rxml` parser and lexer updates**

1. `.rxt` (`parser.rs`): handle `TokenKind::Minus` in `parse_prefix` (mirroring `parse_not`, incrementing/checking `self.depth > self.depth_limit`); handle `TokenKind::Minus` + `TokenKind::Nat(v)` in `parse_pattern_leaf` (validate `v <= 1u64 << 63`, emit `"integer literal \`-{v}\` is out of range for \`Int\`"` on overflow); add `TokenKind::Minus` to `starts_pattern`.
2. `.rxc` (`frontend/c/{lexer,mod,parser}.rs`):
   - Add `Tok::IntTy`, remove `"int"` from `RESERVED`, `TYPE_WORDS`, and `NAT_WORDS`; update `NAT_WORDS` hint to ``use `int` or `nat` ``; map `"Int"` -> `"int"` in `c::type_expr`.
   - In `prefix()`: handle `Tok::Minus` -> `Expr::Neg` (depth-checked); handle `(int)e` and `(nat)e` (when `LParen` is followed by `Tok::IntTy | Tok::NatTy` then `RParen`, NOT followed by `{` for compound literals) -> `Expr::Cast`, keeping all other `(T)e` refused in `primary()`.
   - In `enumerators()`: track `next: Option<i64> = Some(0)` with optional leading `Tok::Minus` + `Tok::Nat` checked within `i64::MIN..=i64::MAX` (`i64::checked_add(1)`). (Keep `char` -> `"char"` mapping to `Nat` until Task 3 flips `{integer}` + `char`/`enum` together so existing C tests stay green in Task 2!)
   - In `case_label()` & `switch_inner()`: widen `seen` to `HashSet<i128>` and allow 2-token `-<nat>` -> `PatternKind::Int` (checking `<= 1 << 63`).
3. `.rxml` (`frontend/ml/{lexer,lower,display,parser}.rs`):
   - Add `"int" => "Int"` in `lower::builtin_type_name` and `display::write_type_expr`.
   - In `parser.rs`: remove the `TokenKind::Minus` refusal in `application()`; parse prefix `-` inside `operand()` / `infix_chain()` with right binding power `15` (since `*`/`/`/`mod` has `(14, 15)` and `application()` binds tighter than `infix_chain(15)`, `-a * b` parses as `(-a) * b`, `-f x` parses as `-(f x)`, `1 + -2` parses as `1 + (-2)`, and `f - 3` / `f -3` parse as `Binary(Sub, f, 3)` because `Minus` is NOT in `starts_atom()`). Respect `depth_limit` on nested `- -x`.
   - In `atom_pattern()`: accept `TokenKind::Minus` followed by `TokenKind::Nat(v)` (`<= 1 << 63` -> `PatternKind::Int`) and add `TokenKind::Minus` to `starts_atom_pattern()`.

- [ ] **Step 4: Run targeted tests and update any C test explicitly asserting `int` is reserved/unsupported**

Run:
```bash
cargo nextest run -p redextape-core --lib
cargo nextest run -p redextape-core --test c_structs --test c_everyday --test ml_frontend
```
Update any test in `c_everyday.rs` / `c_structs.rs` that specifically asserted `"int"` was rejected as an unsupported keyword (change that test input to `"short"` or `"long"`, and keep the `"int"` acceptance test).
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/redextape-core/src/ crates/redextape-core/tests/
git commit -m "Parse Int/int, unary minus, negative patterns, rxC casts and signed enums"
```

---

### Task 3: `{integer}` Inference, `method_pending`, `Range`/`For`, rxC `char`/`enum` -> `Int`, Stdlib Split, and Hover

**Files:**
- Modify: `crates/redextape-core/src/typeck.rs` (`TypedSite::{Literal, Range}`, `LiteralSite`, `MethodSite`, `RangeSite`, `Infer::{int_vars, literal_pending, method_pending, range_pending}`, `unify`/`bind` `{integer}` rules, `EqDefault::Nat` -> `EqDefault::Int`, deferred local `let` bindings, `generalize` & `settle_*` ordering, `SettledDeadCode` preservation, `operator_type` recording `TypedSite::Operands` for all numeric ops & promoting flexible vars to `int_vars`, `method_pending` dispatch for `to_string`/`sum`/`sort` & single-owner `Int`/`Nat` methods, polymorphic `{Int, Nat}` `Expr::Range`/`Stmt::For`, rxC `"char"` & `IntConst` -> `Ty::Int`, rxC `switch` accepting `Int | Nat`, `{integer}` diagnostic formatting)
- Modify: `crates/redextape-core/src/frontend/ml/display.rs` (`quoted` / `types_text`: do not prepend `'` to `"{integer}"`)
- Modify: `crates/redextape-core/src/desugar.rs` (`Expr::Nat` & `PatternKind::Nat` read `TypedSite::Literal`; `Expr::Range` reads `TypedSite::Range` -> `$range_int`/`$range_inclusive_int` vs `$range`/`$range_inclusive`; `Stmt::For` reads `TypedSite::Range` -> `ILt`/`ILe`/`IAdd` + `Core::Int(1)` vs `Lt`/`Le`/`Add` + `Core::Nat(1)`)
- Create: `crates/redextape-core/src/library/int.rxt` (`to_string`, `to_nat`, `try_to_nat`, `abs`, `unsigned_abs`)
- Create: `crates/redextape-core/src/library/list_int.rxt` (`sum`, `sort` for `List<Int>`)
- Create: `crates/redextape-core/src/library/list_nat.rxt` (`sum`, `sort` for `List<Nat>`)
- Modify: `crates/redextape-core/src/library.rs` (`Receiver::{Int, ListInt, ListNat}`, `sources()`, `Kind::alias` for `range_int`/`range_inclusive_int`, load `int.rxt`/`list_int.rxt`/`list_nat.rxt`)
- Modify: `crates/redextape-core/src/library/nat.rxt` (annotate `to_string` locals `Nat`; add `to_int(n: Nat) -> Int`)
- Modify: `crates/redextape-core/src/library/string.rxt` (annotate `len -> Nat`, `parse_nat -> Nat`; add `parse_int(s: String) -> Int` with overflow guard and `i64::MIN` support)
- Modify: `crates/redextape-core/src/library/list.rxt` (annotate `len -> Nat`, `take/skip/get` `Nat`; move `sum`/`sort` to `list_int.rxt` + `list_nat.rxt`)
- Modify: `crates/redextape-core/src/library/range.rxt` (annotate `range`/`range_inclusive` `Nat`; add `range_int`/`range_inclusive_int` `Int`)
- Modify: `crates/redextape-core/src/library/list.rxc` (move `length`, `sum`, `strlen`, `min`, `max`, `take`, `skip`, `nth` to `int` with `if (i < 0) return head({});` in `nth`; add `int strcmp(list<char> a, list<char> b)`)
- Modify: `crates/redextape-core/src/library/list.rxml` (add negative guards in `nth` (`if n < 0 then head []`) and `nth_opt` (`if n < 0 then None`))
- Modify: `crates/redextape-core/src/library/string.rxml` (add negative guard in `make` (`if n < 0 then string (head [])`))
- Modify: `crates/redextape-core/src/hover.rs` (query `typeck` `TypedSite::Literal` for `Lit::Nat`; add `Lit::Int(i64)` for negated literals `Expr::Neg(Expr::Nat(..))` and `PatternKind::Int(i64)` displaying `Int`/`int` + signed decimal and two's complement hex/binary)

**Interfaces:**
- Consumes: Task 1–2 AST, frontends, and signed desugaring.
- Produces:
  - `typeck::TypedSite::{Literal, Range}` populated for every integer literal, literal pattern, `Expr::Range`, and `Stmt::For`.
  - `library::Receiver::{Int, ListInt, ListNat}` and all shipped library functions/methods cleanly compiling under `{integer}` -> `Int`.
  - `hover::source` showing inferred `Int`/`Nat` (`int`/`nat`) for every unsuffixed and negated integer literal.

- [ ] **Step 1: Write failing unit tests for `{integer}` inference, `method_pending`, `range_pending`, `SettledDeadCode`, `parse_int`, negative guards, and literal hover**

Add unit tests in:
- `crates/redextape-core/src/typeck.rs`:
  - `integer_literal_inference_and_defaulting`: `let x = 5; x` -> `Ty::Int`; `let x: Nat = 5; x` -> `Ty::Nat`; `let mut i = 0; while i < xs.len() { i += 1; } i` -> `Ty::Nat` (zero annotations); `let x = 5; (x: Nat, x: Int)` -> type error (monomorphic); `let b: Bool = 5;` -> diagnostic contains ``found `{integer}` ``; `fn id<T>(x: T) -> T { 1 }` -> diagnostic contains ``found `{integer}` ``; `let x = 9223372036854775808;` -> out-of-range diagnostic for `Int`, while `let x: Nat = 9223372036854775808;` succeeds; `let x = -9223372036854775808;` -> `Ty::Int`.
  - `deferred_methods_and_ranges`: `let n: Nat = [1, 2, 3].sum();`, `fn f(xs) { xs.sum() }` -> `(List<Int>) -> Int`, `fn total(xss) { xss.map(|xs| xs.sum()).sum() }` -> `(List<List<Int>>) -> Int`, `xs.len() + (0..(match 0 { _ => 2 })).sum()` -> `Ty::Nat`, `-3..=3` -> `List<Int>`, `0..xs.len()` -> `List<Nat>`.
  - `ml_integer_mismatch_does_not_quote_integer`: rxML `let f (x : bool) = x = 1` prints `{integer}` (never `'{integer}`).
- `crates/redextape-core/src/hover.rs`:
  - `hover_shows_inferred_int_or_nat_and_negated_literal`: hovering `5` in `let x = 5; x` shows `Int`, hovering `5` in `let x: Nat = 5; x` shows `Nat`, hovering `-5` shows `Int` with `-5` and two's complement hex/binary (`0xfffffffffffffffb`).

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p redextape-core --lib integer_literal_inference_and_defaulting`
Expected: FAIL (`let x = 5; x` currently infers `Ty::Nat`).

- [ ] **Step 3: Implement `{integer}` inference, deferred methods/ranges, desugar literal/range lookup, stdlib split, and hover**

1. `crates/redextape-core/src/typeck.rs` & `frontend/ml/display.rs`:
   - Implement `int_vars`, `literal_pending`, `method_pending`, `range_pending`, and `TypedSite::{Literal, Range}` per spec §4.1.
   - Unification rules: two `int_vars` bind `v -> Var(w)`; one `int_var` `v` + one ordinary flexible var `w` ALWAYS binds `w -> Var(v)` (preserving the constraint); `int_var` + `Ty::Int | Ty::Nat` binds to concrete; `int_var` + anything else (including rigid vars) emits mismatch formatting `v` as `"{integer}"` (update `ml::display::quoted` to pass `"{integer}"` through unquoted).
   - Local `let` / `let mut` leaves `int_vars` open (never quantifies them into `Scheme::vars`). `fn` run finalization (`EqDefault::Int`) and program end settle `int_vars` / `operand_pending` / `method_pending` / `range_pending` to `Ty::Int`, then run `settle_literal_sites()` checking `ty == Ty::Int && value > i64::MAX as u64` and recording `(span, TypedSite::Literal) -> ty`. Preserve `int_vars` and settled queues across `SettledDeadCode`.
   - `operator_type`: record `TypedSite::Operands` for all numeric ops (`+`, `-`, `*`, `/`, `%`, `<`, `<=`, `>`, `>=`, compound assigns); promote flexible operand vars to `int_vars` for `-`/`*`/`/`/`%` and rxML `+`.
   - Method dispatch: single-owner `Int` methods (`abs`, `unsigned_abs`, `to_nat`, `try_to_nat`) bind `int_var -> Int`; `to_int` binds `int_var -> Nat`; `to_string`/`sum`/`sort` on open `int_var` or `List<Var>` push `MethodSite` to `method_pending` and record settled receiver in `(site.span, TypedSite::Receiver)` on settle.
   - `Expr::Range` & `Stmt::For`: unify bounds, constrain to `{Int, Nat}`, push `RangeSite`, record `(span, TypedSite::Range)`.
   - rxC: map `"char"` -> `Ty::Int`, `Expr::IntConst` -> `Ty::Int`, `PatternKind::IntConst` -> `Ty::Int`, and allow `Ty::Int | Ty::Nat` in `infer_match` for `Language::C`.
2. `crates/redextape-core/src/desugar.rs`:
   - `Expr::Nat`: check `types.get(&(span, TypedSite::Literal))` -> `Core::Nat` if `Ty::Nat`, else `Core::Int(id, value as i64)`.
   - `PatternKind::Nat`: check `types.get(&(pat.span, TypedSite::Literal))` -> `Check::Int(n as i64)` if `Ty::Int`, else `Check::Nat(n)`.
   - `Expr::Range` & `Stmt::For`: check `types.get(&(span, TypedSite::Range))` -> `$range_int`/`$range_inclusive_int` and `ILt`/`ILe`/`IAdd` + `Core::Int(1)` for `Ty::Int`, existing `Nat` lowering for `Ty::Nat`.
3. `crates/redextape-core/src/library.rs` & `library/*`:
   - Add `Receiver::Int`, `Receiver::ListInt` (`matches!(ty, Ty::List(e) if **e == Ty::Int)`), `Receiver::ListNat` (`matches!(ty, Ty::List(e) if **e == Ty::Nat)`).
   - Add `"range_int" | "range_inclusive_int"` to `Kind::alias`.
   - Create `library/int.rxt` (`to_string`, `to_nat`, `try_to_nat`, `abs`, `unsigned_abs`), `library/list_int.rxt` (`sum`, `sort`), `library/list_nat.rxt` (`sum`, `sort`).
   - Update `nat.rxt`, `string.rxt` (`parse_int` using `total > (limit - digit) / 10` overflow check and exact `i64::MIN` handling), `list.rxt`, `range.rxt`, `list.rxc` (all numeric fns on `int`, `nth` negative guard, `strcmp`), `list.rxml` (`nth` & `nth_opt` negative guards), `string.rxml` (`make` negative guard).
4. `crates/redextape-core/src/hover.rs`:
   - In `walk()`, recognize `Expr::Neg(Expr::Nat { value, .. })` (when `value <= 1 << 63`) and `PatternKind::Int(i)` as `Lit::Int(i64)` spanning the whole negated literal.
   - In `source()`, for `Lit::Nat(n)`, run `typeck` (same lazy pattern as `library_methods`) and read `(span, TypedSite::Literal)` (defaulting to `Ty::Int` if absent) for `title`; for `Lit::Int(i)`, show `language.type_text(&Ty::Int)` and `format!("{i}  ·  {:#x}  ·  {:#b}", i as u64)` (or clean signed+twos-complement line).

- [ ] **Step 4: Run `redextape-core` unit tests and update existing unit-test assertions that relied on `Nat` defaulting**

Run: `cargo nextest run -p redextape-core --lib`
Expected: PASS (every unit test in `redextape-core --lib`, including all library-build-clean checks, `{integer}`, deferred methods, and hover tests, passes).

- [ ] **Step 5: Commit**

```bash
git add crates/redextape-core/src/
git commit -m "Add {integer} inference, deferred methods, stdlib split and literal hover"
```

---

### Task 4: `redextape-core` Integration Tests, Minimal Example Compatibility & Cross-Backend Signed Parity

**Files:**
- Modify: `web/src/examples/parse-digits.rxc` (move to `int`, unblocked by `char` aliasing `int`)
- Modify: `web/src/examples/box-span.rxc` (`typedef int coord;` matching `list.rxc` `min`/`max` on `int`)
- Modify: `web/src/examples/arithmetic.rxt` & `web/src/examples/closure.rxt` (add `Nat` annotation on `40` so Unary TM stays within 0..63 until PR 6 runs the full measurement gate)
- Modify: `crates/redextape-core/tests/stdlib.rs`, `option_library.rs`, `c_everyday.rs`, `c_structs.rs`, `c_typedef_decls_stdlib.rs`, `ml_library.rs`, `ml_option_pipes_as.rs`, `ml_frontend.rs`, `ml_variants.rs`, `ml_records.rs` (update pinned library schemes/aliases, rxC `int`/`char`/`enum` tests, rxML `int` type strings, and add tests for `Int` methods, `parse_int`, `strcmp`, and negative guards in `nth`/`nth_opt`/`String.make`)
- Modify: `crates/redextape-core/tests/loop_sugar.rs`, `for_range.rs`, `tm_width_equivalence.rs`, `sourcemap_coverage.rs`, `lambda_loop_cost.rs`, `match.rs`, `tuples.rs`, `records.rs`, `type_annotations.rs`, `panic_assert.rs`, `early_exits.rs`, `loop_value_exits.rs`, `loop_exit_integration.rs`, `web_examples.rs` (annotate monus/saturation/exact-step-pin tests as `Nat` where they specifically test `Nat` behavior, and update `Value::Nat` -> `Value::Int` where default `Int` is intended)
- Modify: `crates/redextape-core/tests/three_way_oracle.rs`, `crates/redextape-core/examples/step_survey.rs`, `crates/redextape-core/examples/common/demos.rs` (keep `FIRST_ORDER_DEMOS` synced across its 4 copies, annotate unary-42 demos as `Nat` where Unary TM cap applies, bound `arithmetic_laws` within Unary TM ZigZag range or test both `Nat` and `Int`, add `"Int"` to `the_result_register_is_tagged_by_the_result_type`, and add comprehensive frontend signed parity tests)

**Interfaces:**
- Consumes: Task 3 `{integer}` inference, stdlib split, and all 3 frontends.
- Produces: Green `cargo nextest run -p redextape-core` covering reference == λ == `rxm` == Unary TM == Binary TM on `.rxt`, `.rxc`, and `.rxml` signed programs.

- [ ] **Step 1: Add end-to-end signed parity tests in `three_way_oracle.rs`, `stdlib.rs`, `c_everyday.rs`, and `ml_library.rs`**

Tests to add:
- `three_way_oracle.rs`:
  - `signed_frontends_five_way_parity`: runs `.rxt`, `.rxc`, and `.rxml` programs through reference, λ, `rxm`, Unary TM, and Binary TM covering: negative arithmetic, all 4 truncating `/` and `%` quadrants (`±7 / ±2`, `±7 % ±2`), negative comparisons, negative patterns (`match`/`switch`), `int(n)`/`nat(i)` round-trips, `.rxt` `Int::{abs, unsigned_abs, to_string, to_nat, try_to_nat}` and `String::parse_int`, rxC `(int)`/`(nat)` idempotent casts + signed `enum` + `strcmp`, rxML unary `-` precedence (`f - 3`, `f (-3)`, `-f x`) + `List.nth_opt xs (-1)`.
  - `signed_unread_faults_agree_on_lambda`: verifies unread overflowing `x += 1` (`i64::MAX`), unread overflowing `p.x *= 2`, unread `-i64::MIN`, and unread `nat(-1)` fault/cap on λ as well as `interp`/`rxm` (#337 carry-over verification!).
- `stdlib.rs`: `parse_int` valid/negative/`i64::MIN`/overflow/empty/bare-minus tests; `i64::MIN.unsigned_abs()` == `9223372036854775808` (`Nat`); `i64::MIN.to_string()` == `"-9223372036854775808"`; `i64::MIN.abs()` faults `"integer overflow"`; `List<Int>::sum`/`sort` and `List<Nat>::sum`/`sort`.
- `c_everyday.rs`: `strcmp("abc", "abd") < 0`, `strcmp("a", "a") == 0`, `strcmp("b", "a") > 0`, `nth({1, 2}, -1)` faults, `(int)(nat)5 == 5`, `(nat)(-1)` faults.
- `ml_library.rs`: `List.nth [1; 2] (-1)` faults, `List.nth_opt [1; 2] (-1) == None`, `String.make (-1) 'a'` faults.

- [ ] **Step 2: Update affected existing tests and minimal shipped example compatibility edits**

Update the affected files listed in **Files**:
- Preserve `stdlib.rs:201` (`xss.map(|xs| xs.sum()).sum()`) and `stdlib.rs:519` (`fn f(xs) { xs.sum() }`) without adding annotations (updating only expected types from `Nat` to `Int`).
- Keep all 4 copies of `FIRST_ORDER_DEMOS` identical (including `crates/redextape-native/tests/common/corpus.rs` in the same commit or synced right away in Task 5 — note `three_way_oracle.rs:934` checks the 4 copies against each other on disk, so sync `crates/redextape-native/tests/common/corpus.rs`'s `FIRST_ORDER_DEMOS` here too!).

- [ ] **Step 3: Run the entire `redextape-core` test suite**

Run: `cargo nextest run -p redextape-core`
Expected: PASS (0 failures across all unit + integration tests in `redextape-core`).

- [ ] **Step 4: Commit**

```bash
git add crates/redextape-core/ crates/redextape-native/tests/common/corpus.rs web/src/examples/
git commit -m "Update core tests and add cross-backend signed frontend parity suite"
```

---

### Task 5: Downstream Crates (`native`, `clif`, `mc`, `cli`, `lsp`, `wasm`) — Tests, Snapshots, Baselines & Carry-Over Fixes

**Files:**
- Modify: `crates/redextape-cli/src/run.rs` (add `Int` to `Backend::Lambda`, `Backend::Tm`, and `run_lambda_backend` decode-failure message)
- Modify: `crates/redextape-cli/tests/cmd/run_help.stdout` (mirror `Backend::{Lambda,Tm}` help lines) and `emit_program_error.stderr` / `run_program_error.stderr` if affected
- Modify: `crates/redextape-lsp/src/lib.rs` (or relevant test module in `crates/redextape-lsp/src/`): update hover & diagnostic expectations (`Int`/`int`, `Int::to_string`)
- Modify: `crates/redextape-native/tests/common/corpus.rs` (annotate `SATURATION_DEMOS` as `Nat`), `crates/redextape-native/tests/{native_oracle,llvm_oracle,aot_oracle}.rs` (annotate `u64::MAX` saturation tests as `Nat` + add frontend signed `.rxt`/`.rxc`/`.rxml` tests), `crates/redextape-native/src/{lib,llvm}.rs` (`3 - 5` monus -> annotated `Nat` + signed `3 - 5 == Value::Int(-2)` test)
- Regenerate: `crates/redextape-native/snapshots/*.{clif,ll,opt.ll}` and `crates/redextape-native/baselines/*.txt` (`size_baseline`)
- Modify: `crates/redextape-clif/tests/census.rs` (annotate `flip` as `Nat` for `Bnot` census + add signed frontend programs) and `crates/redextape-clif/tests/leg.rs` (annotate `18446744073709551615 + 1` as `Nat`)
- Modify: `crates/redextape-wasm/src/session.rs` & `crates/redextape-wasm/tests/browser.rs` (annotate unary-42 / `SATURATES` fixtures as `Nat` where testing unary 42 / `Nat` saturation, plus add signed `Int` session tests)

**Interfaces:**
- Consumes: Task 3–4 core language & stdlib semantics.
- Produces: Green Rust workspace tests (excluding `redextape-grammar-check`, handled in Task 6) + refreshed native snapshots/baselines + updated CLI help text.

- [ ] **Step 1: Update CLI help text & snapshots, LSP tests, `clif` tests, `wasm` tests, and `native` oracle tests**

1. Update `crates/redextape-cli/src/run.rs` (`Backend::Lambda`, `Backend::Tm`, decode failure message) and `crates/redextape-cli/tests/cmd/run_help.stdout`.
2. Update `crates/redextape-lsp/src/` tests for `Int` hover and diagnostics.
3. Update `crates/redextape-native/` (`SATURATION_DEMOS`, `native_oracle`, `llvm_oracle`, `src/{lib,llvm}.rs`), `crates/redextape-clif/tests/{census,leg}.rs`, and `crates/redextape-wasm/{src/session.rs,tests/browser.rs}`.
4. Add frontend-level signed tests in `native_oracle.rs`, `llvm_oracle.rs`, and `aot_oracle.rs` (`.rxt`, `.rxc`, `.rxml` with negative results, `i64::MIN`, and all 4 fault messages).

- [ ] **Step 2: Regenerate `crates/redextape-native` codegen snapshots and size baseline**

Run:
```bash
UPDATE_SNAPSHOTS=1 cargo nextest run -p redextape-native --lib codegen_snapshots
UPDATE_BASELINE=1 cargo nextest run -p redextape-native --test size_baseline
```
(Check exact env var names in `codegen_snapshots.rs` and `size_baseline.rs` if different before running.) Inspect `git diff crates/redextape-native/snapshots/ crates/redextape-native/baselines/` to confirm every diff is the expected unsigned->signed lowering shift.

- [ ] **Step 3: Run full workspace Rust tests (excluding `redextape-grammar-check`) and doctests**

Run:
```bash
cargo nextest run --workspace --exclude redextape-grammar-check
cargo test --workspace --doc
```
Expected: PASS (0 failures across `redextape-core`, `redextape-native`, `redextape-native-rt`, `redextape-clif`, `redextape-mc`, `redextape-cli`, `redextape-lsp`, `redextape-wasm`, `redextape-wire`, etc.).

- [ ] **Step 4: Commit**

```bash
git add crates/
git commit -m "Update downstream crates, native snapshots, baselines and CLI help for Int"
```

---

### Task 6: Five Tree-Sitter Grammars, `.wasm` Artifacts, `capture-golden.json`, and Grammar Docs

**Files:**
- Modify: `grammars/tree-sitter-redextape/{grammar.js,queries/highlights.scm,test/corpus/*,src/*,tree-sitter-redextape.wasm,README.md}` (prefix `-` at prec 6, negative pattern, corpus cases)
- Modify: `grammars/tree-sitter-redextape-c/{grammar.js,queries/highlights.scm,test/corpus/*,src/*,tree-sitter-redextape-c.wasm,README.md}` (move `'int'` from `UNSUPPORTED` to `primitive_type` & `@type.builtin`, prefix `-`, `(int)`/`(nat)` `cast_expression`, negative `enumerator` & `case_label`, corpus cases)
- Modify: `grammars/tree-sitter-redextape-ml/{grammar.js,queries/highlights.scm,test/corpus/*,src/*,tree-sitter-redextape-ml.wasm,README.md}` (`'int'` in `primitive_type` & `@type.builtin`, OCaml-precedence unary `-`, negative pattern, corpus cases)
- Modify: `grammars/tree-sitter-redextape-rxm/{grammar.js,queries/highlights.scm,test/corpus/*,src/*,tree-sitter-redextape-rxm.wasm,README.md}` (`'Int'` in `primitive_type`, 14 signed mnemonics `ili`/`n2i`/`i2n`/`iadd..imod`/`icmpeq..icmpge`, negative immediates `#-?[0-9]+`, `highlights.scm`, corpus cases)
- Modify: `grammars/tree-sitter-redextape-tm/{grammar.js,test/corpus/*,src/*,tree-sitter-redextape-tm.wasm,README.md}` (`'Int'` in `primitive_type`, corpus cases)
- Modify: `grammars/tree-sitter-redextape-lambda/README.md` (only if cross-referenced line-count figures in `scripts/check-doc-figures.sh` moved)
- Regenerate: `grammars/wasm-manifest.json`, `grammars/capture-golden.json`
- Modify: `crates/redextape-grammar-check/src/{mini,c,ml,rxm,tm}.rs` & `crates/redextape-grammar-check/tests/{c,ml,rxm,tm}.rs` (update `c.rs` unsupported-keyword test from `int` to `short`/`long`, add `"Int"`/`"int"` to type lists, expand `rxm.rs` `ALL` to all 41 mnemonics + `FIXED_CORPUS`, update hardcoded corpus case counts, keep `mini.rs:40` passing)

**Interfaces:**
- Consumes: Task 2–3 frontend & `.rxm`/`.tm` syntax and `crates/redextape-core/src/tm/rxm_syntax.rs` (41 mnemonics).
- Produces: Synchronized `grammar.js`, `parser.c`, `.wasm`, `wasm-manifest.json`, `capture-golden.json`, grammar README figures, and green `redextape-grammar-check`.

- [ ] **Step 1: Edit the 5 `grammar.js`, `queries/highlights.scm`, and `test/corpus/` files**

1. `tree-sitter-redextape`: extend `unary_expression` with `'-'` at prec 6; add negative integer pattern to `_pattern_atom` (highlighting only leaf `"-"` and `(number)` tokens); add corpus tests for `-x`, `-5.abs()`, `-9223372036854775808`, `match x { -1 => ... }`.
2. `tree-sitter-redextape-c`: move `'int'` from `UNSUPPORTED` to `primitive_type` (keeping `'int'` in `reserved.global`) and add `"int"` to `queries/highlights.scm` `@type.builtin`; add prefix `-` and `(int)`/`(nat)` `cast_expression` at prefix prec 7 (verify zero unresolved LR conflicts with `parenthesized_expression`/`compound_literal`); allow `-<number>` in `enumerator` and `case_label`; add corpus tests.
3. `tree-sitter-redextape-ml`: add `'int'` to `primitive_type` and `queries/highlights.scm` `@type.builtin`; add unary `-` to `_expression` tighter than `multiply` and looser than `apply` (NOT in `_atom`); add `-<number>` to `_pattern_atom`; add corpus tests for `f - 3`, `f (-3)`, `-f x`, `-1 :: xs`, `match x with -1 -> 0`.
4. `tree-sitter-redextape-rxm`: add `'Int'` to `primitive_type`, 14 signed mnemonics to `RR`/`RRR`/`RSi` (or `RI`) and `queries/highlights.scm` `@function`, accept negative immediates `#-?[0-9]+` (captured as `@number`); add corpus tests covering `ili`, `n2i`, `i2n`, `iadd..=imod`, `icmpeq..=icmpge`, and `result Int`.
5. `tree-sitter-redextape-tm`: add `'Int'` to `primitive_type`; add `result Int` corpus test.

- [ ] **Step 2: Regenerate `parser.c`, run `tree-sitter test`, and rebuild `.wasm`s + `wasm-manifest.json`**

Run:
```bash
for g in grammars/tree-sitter-redextape grammars/tree-sitter-redextape-c grammars/tree-sitter-redextape-ml grammars/tree-sitter-redextape-rxm grammars/tree-sitter-redextape-tm; do
  (cd "$g" && ../../.tools/tree-sitter generate && ../../.tools/tree-sitter test)
done
scripts/check-grammar-wasm.sh --rebuild
scripts/check-grammar-wasm.sh --self-test && scripts/check-grammar-wasm.sh
```
Expected: PASS (every grammar generates cleanly with 0 conflicts, passes all corpus tests, and `check-grammar-wasm.sh` passes).

- [ ] **Step 3: Update `redextape-grammar-check`, regenerate `capture-golden.json`, and update grammar README figures**

1. Update `crates/redextape-grammar-check/src/{mini,c,ml,rxm,tm}.rs` and `tests/{c,ml,rxm,tm}.rs` (verify `mini.rs:40` still passes untouched; reach all 41 rxm mnemonics in `FIXED_CORPUS`).
2. Regenerate golden and run checks:
```bash
REDEXTAPE_WRITE_GOLDEN=1 cargo test -p redextape-grammar-check --test golden
cargo nextest run -p redextape-grammar-check
scripts/check-doc-figures.sh --self-test && scripts/check-doc-figures.sh
scripts/check-shared-docs.sh --self-test && scripts/check-shared-docs.sh
scripts/check-lua.sh --self-test && scripts/check-lua.sh
```
Update any moved `grammar_js_lines`, `query_patterns`, `parser_c_bytes`, or `corpus_cases` figures in `grammars/*/README.md` until `scripts/check-doc-figures.sh` passes.
Expected: PASS.

- [ ] **Step 4: Commit**

```bash
git add grammars/ crates/redextape-grammar-check/
git commit -m "Update all five tree-sitter grammars, WASMs and capture goldens for Int"
```

---

### Task 7: Rebuild `pkg*` WASM Packages, Web Carry-Over Fixes, Roadmap Entry, and Full Gate

**Files:**
- Modify: `web/tests/node/llvm-package.test.ts` (update `expectedPcs` to accept `trap\d*` block labels beside `cont\d*`: `/^(?:cont|trap)\d*$/` and `/(?<=label %)(?:cont|trap)\d*\b/g`)
- Modify: `web/src/llvm-view.ts` & `web/tests/node/llvm-view.test.ts` (mention `trap` blocks beside `cont` blocks in `LLVM_COPY.steps`/comments if helpful, keeping `llvm-view.test.ts` green)
- Modify: `web/tests/node/{big-literals,clif-package,llvm-package}.test.ts` (annotate `18446744073709551615` `Nat` saturation cases as `Nat`, and add signed `Int` tests exercising LLVM `trap` blocks and negative values)
- Modify: `web/tests/browser/setup.ts` and any browser test seeding `"let x = 40; x + 2"` under unary encoding (annotate as `let x: Nat = 40; x + 2` so unary-42 browser tests remain valid until PR 6's example pass; add/verify signed `Int` rendering in browser tests)
- Modify: `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` (append PR 5 entry matching PRs 1–4 shape)

**Interfaces:**
- Consumes: Task 1–6 Rust crates and grammar `.wasm`s.
- Produces: Rebuilt `pkg*` WASM bundles + `web/bindings/`, green `scripts/check-all.sh`, green web biome/typecheck/node/browser tests, and updated roadmap.

- [ ] **Step 1: Apply web carry-over fixes and rebuild all 6 `pkg*` WASM packages + TS bindings**

1. Update `web/tests/node/llvm-package.test.ts` (`expectedPcs` handling `trap\d*` beside `cont\d*`), `web/src/llvm-view.ts` (if copy/comments mention only `cont` blocks), `web/tests/node/{big-literals,clif-package}.test.ts`, and `web/tests/browser/setup.ts` (+ any affected unary-42 browser test).
2. Rebuild all 6 `pkg*` packages, bindings, and Vite bundle:
```bash
cd web && pnpm run build
```
Expected: PASS (all 6 `pkg*` packages, `web/bindings/`, and `dist/` build cleanly).

- [ ] **Step 2: Run web lint, typecheck, node tests, and browser tests**

Run (logging long outputs to `~/.local/state/agents/redextape/signed-ints/scratch/`):
```bash
cd web && pnpm exec biome ci --error-on-warnings && pnpm run typecheck && pnpm run test:node && VITEST_MAX_WORKERS=4 pnpm run test:browser
```
Expected: PASS (0 failures, including `tests/node/llvm-package.test.ts`, `tests/browser/grammar-differential.test.ts`, and `tests/browser/examples.test.ts`).

- [ ] **Step 3: Append PR 5 roadmap entry and run full `scripts/check-all.sh` + pre-commit checks**

1. Append the PR 5 entry to `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`.
2. Run the full gate (sending output to `~/.local/state/agents/redextape/signed-ints/scratch/pr5-check-all.log` and checking exit status directly without piping):
```bash
scripts/check-all.sh > ~/.local/state/agents/redextape/signed-ints/scratch/pr5-check-all.log 2>&1
echo "check-all exit: $?"
```
3. Verify `scripts/check-licences.sh --self-test && scripts/check-licences.sh`, `scripts/check-comments.mjs --self-test && node scripts/check-comments.mjs`, `scripts/check-citations.sh`, `scripts/check-attributions.sh`, and `scripts/check-doc-figures.sh`.
Expected: PASS (`check-all exit: 0`, all web checks and pre-commit scripts green).

- [ ] **Step 4: Commit**

```bash
git add web/ docs/superpowers/plans/2026-07-19-redextape-roadmap.md
git commit -m "Update web tests for LLVM trap blocks and record PR 5 in roadmap"
```

---

## Self-Review

1. **Spec coverage:**
   - §3.3 Surface AST (`Expr::Neg`, `Expr::Cast`, `PatternKind::Int`, signed `IntConsts`): Task 1.
   - §4.1 `{integer}` inference, unification, deferred `let`, `EqDefault::Int`, `method_pending` (`sum`/`sort`/`to_string`), `range_pending`, `SettledDeadCode`: Task 3.
   - §4.2 `Ctor::Num(i128)` exhaustiveness & `0`/`-0` collision: Task 1.
   - §4.3 Desugaring (`Expr::Nat`, `Expr::Neg` incl. `i64::MIN`, idempotent `Expr::Cast`, signed binary/compound ops, `PatternKind::Int`/`Nat`, ranges & `for` loops, `#337` `Core::Demand` compound-assign fix): Tasks 1 & 3.
   - §9.1–9.3 `.rxt`, `.rxc` (`int`, `-`, `(int)`/`(nat)` casts, `char`/`enum` -> `int`, negative `case`), `.rxml` (`int`, OCaml unary `-` precedence, negative patterns): Tasks 2 & 3.
   - §9.4 All 5 tree-sitter grammars + `.wasm`s + `capture-golden.json` + `wasm-manifest.json` + hover: Tasks 3 & 6.
   - §10.1 Stdlib split (`library/int.rxt`, `nat.rxt`, `string.rxt` + `parse_int`, `list.rxt` + `list_int`/`list_nat`, `range.rxt` + `range_int`, `list.rxc` incl. `#336` fns + `strcmp`, `list.rxml` + `string.rxml` negative guards): Task 3.
   - Carry-over items (`lower_compound_at`/`rebuild_at` `Shape::Int` demand, `defunc` bare-builtin contract pinned, CLI `Backend::{Lambda,Tm}` help + `run_help.stdout`, `web/tests/node/llvm-package.test.ts` `trap\d*` labels + `llvm-view.ts`, `pkg*` rebuild + full gate): Tasks 1, 5, 7.
2. **Step scan:** Every step names exact files, symbols, signatures, values, and runnable verification commands with no placeholders or redundant implementation transcripts.
3. **Type consistency:** `CastTarget`, `Expr::Neg`, `Expr::Cast`, `PatternKind::Int`, `IntConsts`/`IntConstItem`/`IntConst`, `Ctor::Num(i128)`, `TypedSite::{Literal, Range, Cast}`, `Receiver::{Int, ListInt, ListNat}`, and `$range_int`/`$range_inclusive_int` match across all 7 tasks.
4. **Review Focus:** All 5 failure modes are pinned to explicit tests in Tasks 1–4.
5. **Proportion:** Concise plan (~270 lines) vs 732-line spec; zero copied function bodies.
