# Signed Ints (`Int` / `int`) Design Specification

**Date:** 2026-12-17  
**Base commit:** `4e4edf055868a5936078771ba5b864c163eb4cb7` (`main`, PR #319)  
**Status:** Design specification (ready for implementation planning)

## 1. Goals, Motivation, and Locked Decisions

redextape currently has a single numeric type, `Nat` (`nat` in rxC and rxML), representing unsigned 64-bit natural numbers with saturating (monus) subtraction (`3 - 5 == 0`) and saturating addition/multiplication. Every frontend rejects unary `-`, and rxC rejects the `int` keyword outright.

This specification adds **64-bit signed integers (`Int` in `.rxt`, `int` in `.rxc` and `.rxml`)** as the default integer type across all three frontends and all backends (reference interpreter, λ-calculus, `rxm`, Unary TM, Binary TM, Cranelift JIT/AOT/`clif`, LLVM JIT/IR, and `mc`/asm), while keeping `Nat` (`nat`) available with its existing unsigned monus semantics.

### Locked Decisions (Davey, 2026-12-17)

1. **Default integer type:** `Int` (`.rxt`) / `int` (`.rxc`, `.rxml`) is the default integer type and should feel natural across Rust-, C-, and OCaml-style code.
2. **Rust-style literal inference & `Nat` coexistence:** Unsuffixed integer literals (`0`, `3`, `42`) infer to `Int` or `Nat` from context (like Rust's `{integer}` type variable) and default to `Int` when unconstrained. Unary `-` produces `Int` (including `-9223372036854775808` / `i64::MIN`). `Nat` remains available with monus subtraction (`3 - 5 == 0`) whenever typed `Nat`.
3. **Rust-style stdlib split:** rxC and rxML standard libraries move to `int` (matching C and OCaml). `.rxt` keeps `Nat` for non-negative sizes, indices, and code points (`len`, `take`, `skip`, `get`, `code`, `char`) and adds explicit conversions between `Int` and `Nat`. Shipped examples are measured on Unary TM and λ before migration; examples where `Nat` is kept for step or width budgets get explicit annotations and comments explaining why.
4. **Division and remainder:** Truncate toward zero (`-7 / 2 == -3`, `-7 % 2 == -1`, `(-7) mod 2 == -1`), matching Rust, C, and OCaml. Division or remainder by zero faults (`"division by zero"`, `"remainder by zero"`).
5. **Checked overflow:** 64-bit signed overflow on `+`, `-`, `*`, unary `-i64::MIN`, `i64::MIN / -1`, `i64::MIN % -1`, and `Nat -> Int` for values `> i64::MAX` faults with `"integer overflow"` in the reference interpreter, `rxm`, and native/clif/llvm/asm backends. Both Turing machines route signed overflow (and values exceeding the fitted field width) to their existing `overflow` state (`TmRun::Overflow`). Optional `wrapping_*` methods are explicitly deferred (non-goal for v1).
6. **Implementation architecture (Approach 2):** First-class unboxed `Int` across every layer: `Core::Int(i64)` + signed `BinOp`s, canonical `(Bool, Church Nat)` on λ, 64-bit two's complement words in `rxm` and native/clif/llvm/asm (using hardware `i64` instructions), and ZigZag encoding on Binary and Unary TM tapes.
7. **Conversion surfaces (`.rxt`, `.rxml`, `.rxc`):**
   - Prelude builtins `int(n: Nat) -> Int` and `nat(i: Int) -> Nat` (matching `char`/`code`/`string`/`chars`), usable in `.rxt` and `.rxml`, plus `.rxt` methods (`to_int`, `to_nat`, `try_to_nat`, `abs`, `unsigned_abs`).
   - In `.rxc`, narrow C-style casts `(int)e` and `(nat)e` represented as `Expr::Cast` and **idempotent** across `int` and `nat` (including `char` and `enum`): same-type casts are a no-op; opposite-type casts lower to `n2i`/`i2n`.
8. **rxC `char` and `enum` alias `int`:** In `.rxc`, `char` and `enum` tags alias `int` (matching C and enabling negative enumerators); character literals remain unsuffixed `{integer}` so `nat c = 'a';` still works.
9. **`rxm` vs `clif` display tagging:** `rxm` carries `WordTag::Signed` across cursor, viewmodel, WASM bindings, and web view so signed registers, stack frames, heap cells, and boxes render in signed decimal (`-3`, `-3 -> nil`). `clif` intentionally keeps raw unsigned 64-bit values (matching Cranelift's untyped `i64` without side-band signedness metadata).

Remaining designer calls settled in this spec are summarized for review in [§13](#13-designer-calls-settled-for-review).

### Non-Goals for v1

- Wrapping, saturating, or unchecked `Int` arithmetic methods (`wrapping_add`, `saturating_sub`, etc.).
- Integer literal type suffixes (`42i64`, `42u64`, `42n`).
- Bitwise operators (`&`, `|`, `^`, `<<`, `>>`, `~`) or non-decimal radix literals (`0x`, `0b`).
- rxML `~-` prefix negation operator (see [§13](#13-designer-calls-settled-for-review)).
- Floating-point numbers or narrower integer widths (`i32`, `u8`, `short`, `long`).

---

## 2. Evaluated Architectural Approaches

Three architectures were evaluated before locking in Approach 2:

| Aspect | Approach 1: Desugared `(Bool, Nat)` pair | **Approach 2: First-class unboxed `Int` [CHOSEN]** | Approach 3 (dropped): ZigZag desugared to existing `Nat` ops |
|---|---|---|---|
| Core & `rxm` IR | No new IR; `desugar` lowers `Int` to heap-allocated `(Bool, Nat)` cons pairs and helper functions. | `Core::Int(i64)`, signed `Core::BinOp` variants, `rxm::Instr::LiInt(Reg, i64)`, `NatToInt`, `IntToNat`. | No new `rxm` ops; `desugar` emits ZigZag math via `% 2` and `/ 2` on `Nat`. |
| Native / `clif` / `llvm` / `asm` | Heap allocations and `rt_cons`/`rt_head` calls on every arithmetic step; unreadable IR/asm. | Real hardware `i64` instructions (`sadd_overflow`, `ssub_overflow`, `smul_overflow`, `sdiv`, `srem`, `icmp slt/sle/sgt/sge`). | Emits slow `rt_div`/`rt_mod` runtime calls for every `+`/`-`/`<`. |
| Binary & Unary TM | Heap pointer churn on every `Int` operation; quickly exhausts heap/step caps. | Unboxed ZigZag in register/heap words; small negatives fit in 4-bit binary / small unary fields; O(1)-state binary `IAdd`/`ISub` ripple. | **Ruled out:** `lower_tm::MAX_DIV_INSTRS = 20` (`crates/redextape-core/src/tm/lower_tm.rs:81`) refuses any program with > 20 divisions, and TM division is O(width²) states and slow. |
| λ backend | Reuses Scott pairs + Church numerals directly. | Canonical sign-magnitude `(Bool, Church Nat)` pair (`-0` normalized to `(false, 0)`). | Slow Church `div_mod_loop` on every operation. |
| Implementation cost | Lowest in backends, worst runtime/visual experience. | Moderate across all backends, clean and idiomatic in every view. | Low in backends, unusable on TM and native. |

**Why Approach 2 won:** redextape's purpose is showing the same program running cleanly across λ, `rxm`, Unary/Binary TM, `clif`, `llvm`, and `asm`. Boxed `(Bool, Nat)` heap pairs would pollute every native listing with `rt_cons` allocations and blow TM step/heap budgets, while desugared ZigZag via `/ 2` and `% 2` hits `MAX_DIV_INSTRS = 20` after just a handful of operations. First-class unboxed `Int` gives every backend its natural representation: two's complement `i64` in `rxm`/native, ZigZag on TM tapes, and canonical sign-magnitude `(Bool, Church Nat)` in λ.

---

## 3. Types, Values, Surface AST, and Core IR

### 3.1 Type Language (`crates/redextape-core/src/ty.rs`, `prelude.rs`, `language.rs`)

- **`Ty`** (`ty.rs:12`): Add `Ty::Int` alongside `Ty::Nat`.
  - `depth` (`ty.rs:101`): `Ty::Int` has depth `0`.
  - `TyIds::id` (`ty.rs:137`): assign distinct kind discriminant `(10, 0, "")` (currently `0..=9` are used).
  - `show_parts` (`ty.rs:228`): `Ty::Int` emits `"Int"` (`TokenClass::Ident`).
  - `parse_ty_in` (`ty.rs:352`): recognize `Tok::Int => Ty::Int`.
  - `HEADER_TYPE_NAMES` (`ty.rs:531`): extend to `["Nat", "Int", "Bool", "Unit", "Char", "String", "List"]` so no user `struct Int` or `enum Int` can shadow it in `.tm`/`.rxm` headers.
- **`BUILTIN_TYPES` / `builtin_type`** (`prelude.rs:82-96`): add `("Int", 0) => Some(Ty::Int)`.
- **Language formatting (`language.rs`)**:
  - `Language::Redextape`: `Ty::Int` prints as `"Int"`.
  - `Language::C` and `Language::Ml`: `Ty::Int` prints as `"int"`.
- **Note:** `{integer}` is **never** added to `Ty`. It is an internal inference constraint inside `typeck::Infer` (§4), so decoders, headers, AOT serialization, and LSP never encounter an unresolved integer-literal variant.

### 3.2 Runtime Values (`crates/redextape-core/src/value.rs`)

- **`Value`** (`value.rs:33`): Add `Value::Int(i64)`.
  - `PartialEq`: `(Value::Int(x), Value::Int(y)) => return x == y` (distinct from `Value::Nat`; `Value::Int(0) != Value::Nat(0)`).
  - `Debug`: `Value::Int(n) => write!(f, "Int({n})")`.
  - `format_value_capped`: formats `Value::Int(n)` as signed decimal (`format!("{n}")`, e.g. `"-42"`, `"0"`, `"-9223372036854775808"`) in all three languages, both typed (`&Ty::Int`) and untyped (`&Ty::Var(0)`).
- **`Builtin`** (`value.rs:20`): Add `Builtin::NatToInt` and `Builtin::IntToNat`.
  - `prelude.rs`: add `"int"` (`(Nat) -> Int`) and `"nat"` (`(Int) -> Nat`) to `BUILTIN_NAMES`, `ALIASED_BUILTINS` (`("int", "$int")`, `("nat", "$nat")`), `type_env()`, and `runtime_env()`.

### 3.3 Surface AST (`crates/redextape-core/src/ast.rs`)

- **`Expr`** (`ast.rs:265`):
  - Keep `Expr::Nat { value: u64, span: Span }` for unsuffixed non-negative integer literals (carrying the raw `u64` magnitude so `0..=u64::MAX` parses cleanly for `Nat` and `9223372036854775808` parses cleanly under unary `-`).
  - Add `Expr::Neg { operand: Box<Expr>, span: Span }` for prefix unary `-` (sibling to `Expr::Not`, included in `ast.rs`'s iterative `Drop` worklist).
  - Add `Expr::Cast { target: CastTarget, operand: Box<Expr>, span: Span }` (where `CastTarget` is `Int | Nat`, emitted by rxC for `(int)e` / `(nat)e`, wired through `ast::Drop`, `binder`, `typeck`, `desugar`, `lints`, `hover`, and `printer`).
  - Widen `Stmt::NatConsts` / `NatConstItem` / `Expr::NatConst` / `PatternKind::NatConst` (`ast.rs:235-252, 425, 512`) to `value: i64` (renaming neutrally to `IntConsts` / `IntConstItem` / `IntConst`) so rxC `enum` constants support signed values.
- **`PatternKind`** (`ast.rs:480`):
  - Keep `PatternKind::Nat(u64)` for unsuffixed non-negative integer literal patterns (inferred as `{integer}`, matching `Int` or `Nat`).
  - Add `PatternKind::Int(i64)` for negated integer literal patterns (`-1`, `-0`, `-9223372036854775808`), always typed `Ty::Int`.

### 3.4 Core IR (`crates/redextape-core/src/core.rs`)

- **`Core`** (`core.rs:24`): Add `Core::Int(NodeId, i64)`.
  - Update `Core::id`, `Core::for_each_child`, `take_core_children`, `desugar::push_children_mut`, `tm::defunc`, `tm::known_closures`, `tm::lower_rxm`, `lambda::lower`, and `interp::eval_inner`.
- **`core::BinOp`** (`core.rs:9`): Extend with 11 signed variants alongside the 11 existing `Nat` variants:
  ```rust
  pub enum BinOp {
      // Unsigned (Nat / Char)
      Add, Sub, Mul, Div, Mod, Eq, Ne, Lt, Le, Gt, Ge,
      // Signed (Int)
      IAdd, ISub, IMul, IDiv, IMod, IEq, INe, ILt, ILe, IGt, IGe,
  }
  ```
  - **Why `IEq` and `INe` are required in `core::BinOp`:** `lambda/lower.rs` lowers `Core` without type information (`encode::binop(op)`). On λ, `Nat` is a Church numeral `\f.\x. f^n x` while `Int` is a Scott pair `\s. s sign mag`, so `Nat == Nat` and `Int == Int` need distinct λ combinators (`eq()` vs `ieq()`). Including `IEq`/`INe` in `core::BinOp` also enforces dynamic type safety in `interp.rs` and keeps `rxm::Instr::Bin` 1:1 with `core::BinOp` (while TM and native share their exact `Eq`/`Ne` implementations for `IEq`/`INe`).
  - **Why no `Core::INeg` / `BinOp::INeg`:**
    - Negated literals `Expr::Neg(Expr::Nat(v))` (for `v <= 1u64 << 63`, including `i64::MIN`) desugar directly to `Core::Int(id, v.wrapping_neg() as i64)` — zero runtime subtraction cost on TM and λ, and exact handling of `i64::MIN`.
    - Non-literal negation `-x` desugars to `Core::BinOp(id, BinOp::ISub, Core::Int(0), x)`. Checking `0 - i64::MIN` overflows identically to `-i64::MIN` (`"integer overflow"` in strict backends, `overflow` state on TM), so no separate unary op is needed in Core, `rxm`, TM, λ, or native.
- **Conversions in Core:** `$int` (`Nat -> Int`) and `$nat` (`Int -> Nat`) remain normal `Core::Apply` calls to prelude builtins (matching `$code`/`$char`/`$head`/`$tail`), so they work both as direct calls and as first-class function values (`xs.map(int)` through `defunc`).

### 3.5 Reference Interpreter Semantics (`crates/redextape-core/src/interp.rs`)

- `Core::Int(_, n)` evaluates to `Value::Int(*n)`.
- `eval_binop` dispatches unsigned ops (`Add..=Mod`) on `(Value::Nat, Value::Nat)` and signed ops (`IAdd..=IGe`) on `(Value::Int, Value::Int)` (returning a dynamic type error on mismatch):
  - `IAdd`: `a.checked_add(b)` -> `Err("integer overflow")`
  - `ISub`: `a.checked_sub(b)` -> `Err("integer overflow")`
  - `IMul`: `a.checked_mul(b)` -> `Err("integer overflow")`
  - `IDiv`: if `b == 0` -> `Err("division by zero")`; else `a.checked_div(b)` -> `Err("integer overflow")` (catches `i64::MIN / -1`)
  - `IMod`: if `b == 0` -> `Err("remainder by zero")`; else `a.checked_rem(b)` -> `Err("integer overflow")` (catches `i64::MIN % -1`)
  - `IEq` / `INe` / `ILt` / `ILe` / `IGt` / `IGe`: standard `i64` comparison -> `Value::Bool`.
- `apply_builtin`:
  - `Builtin::NatToInt` on `[Value::Nat(n)]`: `i64::try_from(*n).map(Value::Int).map_err(|_| RuntimeError::new("integer overflow"))`.
  - `Builtin::IntToNat` on `[Value::Int(i)]`: `u64::try_from(*i).map(Value::Nat).map_err(|_| RuntimeError::new("cannot convert negative Int to Nat"))`.

---

## 4. Type Inference (`{integer}`), Patterns, and Desugaring

### 4.1 Tracking `{integer}` Variables in `typeck::Infer` (`crates/redextape-core/src/typeck.rs`)

Add constraint queues to `Infer<'a>` (`typeck.rs:522`):

```rust
/// Flexible type variables constrained to be either `Ty::Int` or `Ty::Nat`.
/// Never rigid, never quantified in `Scheme::vars`.
int_vars: HashSet<u32>,
/// Pending unsuffixed integer literal sites (expressions and patterns) whose final
/// type (`Int` vs `Nat`) is recorded and range-checked (`<= i64::MAX` for `Int`) on settle.
literal_pending: Vec<LiteralSite>,
/// Pending overloaded numeric/element-typed method calls (`sum`, `sort`, `to_string`) whose
/// receiver (`{integer}`, `Ty::Var`, or `List<{integer}/Ty::Var>`) is still open; settled
/// alongside `operand_pending` and `range_pending`.
method_pending: Vec<MethodSite>,
/// Pending `Expr::Range` and `Stmt::For` range sites whose bound type is still open.
range_pending: Vec<RangeSite>,
```

where `LiteralSite { span: Span, value: u64, ty: Ty }`, `MethodSite { span: Span, name: String, recv: Ty, elem_var: u32 }`, and `RangeSite { span: Span, ty: Ty }`. Add `TypedSite::Literal`, `TypedSite::Range`, and `TypedSite::Cast` to `TypedSite` (`typeck.rs:46`).

#### Literal and Cast Typing Rules

1. **Unsuffixed `Expr::Nat { value, span }`:** Allocate fresh flexible `v = self.fresh_id()`, insert `v` into `self.int_vars`, push `LiteralSite { span, value, ty: Ty::Var(v) }`, return `Ty::Var(v)`.
2. **Unary `Expr::Neg { operand, span }`:**
   - **Literal fast path:** If `operand` is `Expr::Nat { value, .. }`:
     - Validate `value <= (1u64 << 63)` (i.e. `9_223_372_036_854_775_808`). If exceeded, emit `"integer literal `-{value}` is out of range for `Int`"` at `span`.
     - Record `(operand.span(), TypedSite::Literal) -> Ty::Int` (for hover) and return `Ty::Int` directly (no `int_var`, since negated literals are never `Nat`).
   - **General expression `-e`:** Infer `ot = infer_expr(env, operand)`, call `self.expect(&ot, &Ty::Int, operand.span())`, return `Ty::Int`. (Thus `-x` constrains `x` to `Int`, and `-(n: Nat)` fails with `expected Int, found Nat`.)
3. **rxC `Expr::IntConst { value, span }`:** Returns `Ty::Int` directly.
4. **rxC `Expr::Cast { target, operand, span }`:**
   - Infer `ot = infer_expr(env, operand)`. Let `target_ty = match target { CastTarget::Int => Ty::Int, CastTarget::Nat => Ty::Nat }`.
   - If `self.resolve(&ot)` is an `int_var` `v`, bind `v -> target_ty` (so `(nat)5` types `5` directly as `Nat` with no runtime conversion!).
   - Otherwise require `ot` to be `Ty::Int` or `Ty::Nat` (emitting a mismatch diagnostic on `Bool`, `List`, `struct`, etc.); push an operand/cast site recording `(span, TypedSite::Cast) -> resolved_operand_ty` once settled, and return `target_ty`.
5. **Patterns:**
   - `PatternKind::Nat(value)` (at `pat.span`): allocates a fresh `int_var` `v`, pushes `LiteralSite { span: pat.span, value, ty: Ty::Var(v) }`, and unifies with the scrutinee type.
   - `PatternKind::Int(value)` (at `pat.span`): unifies directly with `Ty::Int` (parser already validated `i64` range when building `PatternKind::Int(i64)`).

#### Unification Rules (`Infer::unify`, `typeck.rs:958`)

When resolving `a` and `b`, let `is_int_var(v) = self.int_vars.contains(&v)`:

1. **`(Ty::Var(v), Ty::Var(w))` with `v == w`:** no-op.
2. **Both `int_vars` (`is_int_var(v) && is_int_var(w)`):** `self.bind(v, Ty::Var(w))` (the representative remains in `int_vars`).
3. **One `int_var` `v`, one ordinary flexible var `w` (`!is_rigid(w) && !is_int_var(w)`):** **always bind `w -> Ty::Var(v)`** (the unconstrained variable binds to the constrained `int_var`, never the reverse, so the `{integer}` constraint is preserved!). If `w` was in `unit_tails`, existing `bind` logic promotes it as a value tail.
4. **One `int_var` `v`, one concrete `Ty::Int | Ty::Nat`:** `self.bind(v, concrete)` — succeeds and resolves the literal type!
5. **One `int_var` `v`, anything else** (`Bool`, `Char`, `String`, `Unit`, `List`, `Tuple`, `Fun`, `Named`, or any **rigid** type parameter `T`): **type mismatch error!** Do not bind `v`. Format `v` as `"{integer}"` in diagnostics (e.g., ``type mismatch: expected `Bool`, found `{integer}` `` or ``type mismatch: expected `T`, found `{integer}` ``).
6. **`(Ty::Int, Ty::Int)`:** succeeds. `(Ty::Int, Ty::Nat)` or `(Ty::Nat, Ty::Int)`: standard type mismatch error.

#### Operators (`Infer::operator_type`, `typeck.rs:2180`)

| Operator | Allowed operand types | Behavior when operands are open flexible vars |
|---|---|---|
| `+`, `+=` (`.rxt`, `.rxc`) | `Int`, `Nat`, `String` | Unify `lhs`/`rhs`; push `OperandSite` |
| `+` (`.rxml`) | `Int`, `Nat` (refuses `String` with `` `+` adds numbers: join strings with `^` ``) | Unify `lhs`/`rhs`; promote to `int_var` + push `OperandSite` |
| `-`, `*`, `/`, `%`, `mod`, `-=`, `*=`, `/=`, `%=` | `Int`, `Nat` | Unify `lhs`/`rhs`; promote to `int_var` + push `OperandSite` |
| `<`, `<=`, `>`, `>=` | `Int`, `Nat`, `Char`, `String` | Unify `lhs`/`rhs`; push `OperandSite` |
| `==`, `!=`, `=`, `<>` | Any comparable type (including `Int` and `Nat`) | Unify `lhs`/`rhs`; push `OperandSite` |
| `&&`, `||` | `Bool` | Expect `Bool` |
| `^` (`.rxml`) | `String` | Expect `String` |

Crucial change from `4e4edf05`: `Sub`, `Mul`, `Div`, `Mod` (and their compound assignments) now **always** record `(site, TypedSite::Operands)` in `node_types` (either immediately when ground, or via `operand_pending` when open), so `desugar` knows whether to emit `Sub` vs `ISub`, `Mul` vs `IMul`, `Div` vs `IDiv`, `Mod` vs `IMod`.

For `Sub`/`Mul`/`Div`/`Mod` (and rxML `Add`), if the unified operand type is an ordinary flexible `Ty::Var(v)` (e.g. `fn f(x, y) { x - y }`), inserting `v` into `self.int_vars` immediately prevents `f` from later unifying `x` with `Bool` or `String` and ensures `v` defaults to `Ty::Int` at finalization.

#### Generalization, Deferred Defaulting, and Let-Polymorphism (`Infer::generalize`, `typeck.rs:1079`)

Rename `EqDefault::Nat` -> `EqDefault::Int` (defaulting unresolved constrained variables to `Ty::Int` instead of `Ty::Nat`).

**Critical distinction between `let` bindings and `fn` boundaries:**

1. **`int_vars` are NEVER quantified into `Scheme::vars`** (redextape has no typeclasses/monomorphization; every expression has one Core lowering).
2. **Local `let` / `let mut` bindings (`typeck.rs:2051`):** An `int_var` free in a local `let`'s value is **not** defaulted immediately at the `let` statement — it stays open in `self.subst` / `self.int_vars` until later statements in the enclosing block constrain it or the enclosing `fn` / program finishes.
   - **Why this matters:** In `.rxt`, `xs.len()` returns `Nat`. Writing:
     ```rxt
     let mut i = 0;
     while i < xs.len() {
         i += 1;
     }
     ```
     leaves `i` as `{integer}` across `let mut i = 0;`, then unifies `i` with `Nat` at `i < xs.len()`, resolving `0`, `i`, and `1` to `Nat` with **zero annotations**. Likewise `let x = 5; let y: Nat = x;` succeeds, while `let x = 5; (x: Nat, x: Int)` fails because `x` is monomorphic.
3. **`fn` run finalization (`typeck.rs:1453, 1527`):**
   - During provisional checks of a mutually recursive group (`EqDefault::Defer`), `int_vars` stay open so siblings can constrain each other.
   - At final generalization of the `fn` run (`EqDefault::Int`), any `int_var` (or `operand_pending` var) not free in the outer environment defaults to `Ty::Int`. Thus `fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } }` generalizes to `(Int) -> Int`, while `fn fact(n: Nat) -> Nat { ... }` stays `(Nat) -> Nat`.
4. **Program end (`settle_operand_sites`, `settle_method_sites`, `settle_range_sites`, `settle_literal_sites`):**
   - First, default all remaining flexible `int_vars` and open variables in `operand_pending`, `method_pending`, and `range_pending` to `Ty::Int`.
   - Next, run `settle_operand_sites()`, `settle_method_sites()` (updating `(site.span, TypedSite::Receiver)` with the settled concrete receiver `Int`, `Nat`, `List<Int>`, or `List<Nat>`), and `settle_range_sites()`.
   - Finally, run `settle_literal_sites()`: for every `LiteralSite { span, value, ty }`, resolve `ty` (defaulting any leftover variable to `Ty::Int`), check `if ty == Ty::Int && value > i64::MAX as u64` -> emit `"integer literal `{value}` is out of range for `Int`"` at `span`, and insert `(span, TypedSite::Literal) -> ty` into `node_types`.
5. **Dead-code replay (`SettledDeadCode`):** Preserve `int_vars` and settle `method_pending` / `range_pending` alongside `operand_pending` before replaying dead regions so dead code sees the same concrete `Int`/`Nat` bindings and dispatches as live code.

#### Deferred Method Dispatch for `sum`, `sort`, and `to_string` (`typeck.rs:2458`)

Do **not** eagerly default `Ty::Var` or `List<{integer}>` receivers when resolving methods shared between `Int` and `Nat` (`to_string`, `List::sum`, `List::sort`):

- **Single-owner methods** (defined on only one numeric receiver):
  - `abs`, `unsigned_abs`, `to_nat`, `try_to_nat` (only on `Int`): if receiver is an `int_var` `v`, bind `v -> Ty::Int` and dispatch immediately.
  - `to_int` (only on `Nat`): if receiver is an `int_var` `v`, bind `v -> Ty::Nat` and dispatch immediately.
- **Overloaded numeric methods (`to_string`, `sum`, `sort`) on open receivers:**
  - When `name == "to_string"` and `rt` is `Ty::Var(v)` (with `v` in `int_vars`): keep `v` open, push a `MethodSite` onto `self.method_pending`, and return `Ty::String` (0 extra arguments).
  - When `name` is `"sum"` or `"sort"` and `rt` is either `Ty::Var(r)` (unannotated parameter like `fn f(xs) { xs.sum() }`) or `Ty::List(elem)` with `self.resolve(elem)` a flexible `Ty::Var(e)`:
    - Allocate or reuse an `int_var` `e` (promoting a plain flexible element var into `self.int_vars`, and unifying `rt` with `Ty::List(Box::new(Ty::Var(e)))`), verify 0 extra arguments, push a `MethodSite` onto `self.method_pending`, and return `Ty::Var(e)` (for `sum`) or `Ty::List(Box::new(Ty::Var(e)))` (for `sort`).
  - During `generalize` (at `EqDefault::Int`, never at `EqDefault::Defer` or local `let`) and at program end, any `MethodSite` whose `elem_var` is still open defaults it to `Ty::Int`, then writes the settled receiver (`Int`, `Nat`, `List<Int>`, or `List<Nat>`) to `(site.span, TypedSite::Receiver)` in `self.node_types`. Ground `MethodSite`s settle immediately as soon as context fixes `elem_var`.
  - **Preserved corpus & contextual cases:**
    - `stdlib.rs:201`: `fn total(xss) { xss.map(|xs| xs.sum()).sum() }` — unannotated `xss` and `xs` stay open across the closure and settle to `List<List<Int>> -> Int`.
    - `stdlib.rs:519`: `fn f(xs) { xs.sum() }` — unannotated `xs` settles cleanly to `List<Int> -> Int`.
    - `mini.rs:40`: `xs.len() + (0..(match 0 { _ => 2 })).sum()` — `xs.len()` (`Nat`) constrains `+` and `.sum()`'s return `int_var` to `Nat`, settling the range and `.sum()` to `List<Nat>` without any annotation!
    - Contextual `Nat`: `let n: Nat = [1, 2, 3].sum();` unifies `.sum()`'s return `int_var` with `Nat`, settling `[1, 2, 3]` and `.sum()` to `List<Nat>`!

#### Ranges and `for` Loops (`Expr::Range`, `Stmt::For`)

- `Expr::Range { start, end, inclusive, span }` (`typeck.rs:2512`) and `Stmt::For { var, start, end, inclusive, body, span }`:
  - Unify `start` and `end` types; constrain the unified type to `{Int, Nat}` (promoting an ordinary flexible var to `int_var`, or reporting mismatch if neither `Int` nor `Nat`), and record `(span, TypedSite::Range)` via a pending range site (settled at program/`fn` end alongside `operand_pending`).
  - Result of `Expr::Range` is `Ty::List(Box::new(bound_ty))`; `var` in `Stmt::For` gets `bound_ty`.
  - Thus `0..xs.len()` infers `Nat`, `-3..=3` infers `Int`, and `0..5` defaults to `Int`.

### 4.2 Pattern Exhaustiveness & Reachability (`crates/redextape-core/src/pattern.rs`)

Replace `Ctor::Nat(u64)` (`pattern.rs:120`) with **`Ctor::Num(i128)`**:
- `PatternKind::Nat(n)` -> `Ctor::Num(i128::from(*n))`
- `PatternKind::Int(i)` -> `Ctor::Num(i128::from(*i))`
- `PatternKind::IntConst { value, .. }` -> `Ctor::Num(i128::from(*value))`
- `Ctor::Num(_).signature() == None` (infinite signature, so exhaustiveness requires `_`).

**Why `Ctor::Num(i128)` instead of separate `Ctor::Nat(u64)` and `Ctor::Int(i64)`:** `pattern.rs` is type-blind (`pattern.rs:4`). Unifying all numeric literal patterns into `i128` losslessly represents both `i64::MIN..=i64::MAX` and `0..=u64::MAX` while ensuring `0` (`PatternKind::Nat(0)`) and `-0` (`PatternKind::Int(0)`) compare equal so duplicate/unreachable arms like `0 => ..., -0 => ...` are caught accurately.

### 4.3 Desugaring (`crates/redextape-core/src/desugar.rs`)

- **`Expr::Nat { value, span }`:** Read `types.get(&(span, TypedSite::Literal))`; emit `Core::Nat(id, value)` if `Ty::Nat`, else `Core::Int(id, value as i64)`.
- **`Expr::Neg { operand, span }`:**
  - If `operand` is `Expr::Nat { value, .. }`: emit `Core::Int(id, value.wrapping_neg() as i64)` directly (handling `i64::MIN` without overflow and avoiding a runtime `0 - literal` op).
  - Otherwise: emit `Core::BinOp(id, BinOp::ISub, Box::new(Core::Int(zero_id, 0)), Box::new(lower_expr(operand)))`.
- **`Expr::Cast { target, operand, span }`:** Read `types.get(&(span, TypedSite::Cast))` (the operand's settled type):
  - Same type (`(int)` on `Ty::Int`, or `(nat)` on `Ty::Nat`): lower `operand` directly (no-op, idempotent!).
  - `Ty::Nat` -> `CastTarget::Int`: emit `Core::Apply(id, Core::Var(fn_id, "$int"), vec![lower_expr(operand)])`.
  - `Ty::Int` -> `CastTarget::Nat`: emit `Core::Apply(id, Core::Var(fn_id, "$nat"), vec![lower_expr(operand)])`.
- **`Expr::Binary` and compound `Stmt::Assign`:** Read `types.get(&(site_span, TypedSite::Operands))`:
  - `Ty::Int` -> emit `IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `IEq`, `INe`, `ILt`, `ILe`, `IGt`, `IGe`.
  - `Ty::Nat` / `Ty::Char` -> emit `Add`, `Sub`, `Mul`, `Div`, `Mod`, `Eq`, `Ne`, `Lt`, `Le`, `Gt`, `Ge`.
  - `Ty::String` -> `$cat0` / `$cmp0` as today.
- **`EqLowering::compare` (`desugar.rs:2486`):**
  - For `Ty::Int`: emit `Core::BinOp(id, if op == Eq { BinOp::IEq } else { BinOp::INe }, l, r)`. (This automatically handles `List<Int>`, `(Int, Bool)`, `struct`/`enum` fields of type `Int`, etc. on every backend including λ.)
- **Literal patterns (`desugar.rs:3409`):**
  - `PatternKind::Int(i)` -> compare scrutinee with `BinOp::IEq` against `Core::Int(id, i)`.
  - `PatternKind::Nat(n)` -> check `types.get(&(pat.span, TypedSite::Literal))`: if `Ty::Int`, emit `BinOp::IEq` against `Core::Int(id, n as i64)`; else `BinOp::Eq` against `Core::Nat(id, n)`.
- **Ranges and `Stmt::For` (`desugar.rs:1033, 1095, 2085`):**
  - Read `types.get(&(span, TypedSite::Range))`:
    - `Expr::Range`: call `$range_int` / `$range_inclusive_int` for `Ty::Int`, or `$range` / `$range_inclusive` for `Ty::Nat`.
    - `Stmt::For`: use `ILt`/`ILe`/`IAdd` + `Core::Int(1)` for `Ty::Int`, or `Lt`/`Le`/`Add` + `Core::Nat(1)` for `Ty::Nat`.
    - Note: `lower_inclusive_for_at` (`desugar.rs:1124-1143`) checks `counter < bound` before incrementing, so `for i in 0..=9223372036854775807` terminates without overflowing `i64::MAX`.

---

## 5. `rxm` Register Machine & Text Format

### 5.1 Instruction Set (`crates/redextape-core/src/tm/rxm.rs`)

Add three variants to `rxm::Instr` (`rxm.rs:30`):

```rust
pub enum Instr {
    Li(Reg, u64),           // li rd, #n       (unsigned Nat/Bool/Char/tag word)
    LiInt(Reg, i64),        // ili rd, #v      (signed Int word, e.g. ili r0, #-3)
    NatToInt(Reg, Reg),     // n2i rd, rs      (checked Nat -> Int; faults "integer overflow" if rs > i64::MAX)
    IntToNat(Reg, Reg),     // i2n rd, rs      (checked Int -> Nat; faults "cannot convert negative Int to Nat" if rs < 0)
    // ... existing Mov, Bin(BinOp, ..), Jz, Jmp, Call, Ret, Halt, Nil, Cons, Head, Tail, IsEmpty, Box, BoxGet, BoxSet, Fail
}
```

#### Why `Instr::LiInt(Reg, i64)` Is Load-Bearing (The `rxm` ↔ TM Seam)

In `rxm` and native code, an `Int` register holds a two's complement `i64` bit pattern (`v as u64`). On both Turing machines, an `Int` register holds the **ZigZag** encoding `zz(v) = ((v << 1) ^ (v >> 63)) as u64`.

Crucially, even **positive** `Int` constants differ from `Nat` constants on TM tapes:
- `Nat(5)` on tape is `5` (`11111` unary, `1010...` binary).
- `Int(5)` on tape is `zz(5) = 10` (`1111111111` unary, `0101...` binary).

If `rxm` overloaded `Instr::Li(Reg, u64)` for both `Nat` and `Int`, `lower_tm.rs` could not distinguish loading `Nat(5)` from loading `Int(5)`, nor distinguish `Nat(u64::MAX)` from `Int(-1)`! Giving `rxm` a distinct `Instr::LiInt(Reg, i64)` resolves this seam with zero ambiguity:

| Consumer | `Instr::Li(rd, n)` | `Instr::LiInt(rd, v)` |
|---|---|---|
| `RxmCursor` (`rxm_cursor.rs`) | `write(rd, n)` | `write(rd, v as u64)` |
| Native (`codegen.rs`, `llvm.rs`, `ll_text.rs`) | `iconst.i64 (n as i64)` | `iconst.i64 v` |
| TM (`lower_tm.rs`) | `enc.write_literal(n, rd)` | `enc.write_literal(zigzag_encode(v), rd)` |

Every representation-agnostic instruction (`Mov`, `Cons`, `Head`, `Tail`, `Box`, `BoxGet`, `BoxSet`, `Call`, `Ret`, `Halt`) transfers raw words unchanged. `Jz` tests zero (`zz(0) == 0` and `zz(v) != 0` for `v != 0`). `IEq`/`INe` test bitwise equality (`zz` is a bijection, so `zz(a) == zz(b) <=> a == b`).

### 5.2 `.rxm` Mnemonics & Syntax (`rxm.rs`, `rxm_syntax.rs`)

Extend `bin_mnemonic` (`rxm.rs:206`), `OperandKind` (`rxm.rs:225`), `Operand` (`rxm.rs:235`), and `MNEMONICS` in `rxm_syntax.rs`:

| Instruction | Mnemonic | Operand shape | Example |
|---|---|---|---|
| `Instr::LiInt(rd, v)` | `ili` | `[Reg, SignedImm]` | `ili r0, #-3`, `ili r1, #5` |
| `Instr::NatToInt(rd, rs)` | `n2i` | `[Reg, Reg]` | `n2i r0, r1` |
| `Instr::IntToNat(rd, rs)` | `i2n` | `[Reg, Reg]` | `i2n r0, r1` |
| `BinOp::IAdd` / `ISub` / `IMul` / `IDiv` / `IMod` | `iadd` / `isub` / `imul` / `idiv` / `imod` | `[Reg, Reg, Reg]` | `iadd r0, r1, r2` |
| `BinOp::IEq` / `INe` / `ILt` / `ILe` / `IGt` / `IGe` | `icmpeq` / `icmpne` / `icmplt` / `icmple` / `icmpgt` / `icmpge` | `[Reg, Reg, Reg]` | `icmplt r0, r1, r2` |

`OperandKind::SignedImm` prints `#{v}` (`i64::Display`) and parses via `text.strip_prefix('#')?.parse::<i64>().ok()`, round-tripping all values including `#-9223372036854775808`.

### 5.3 Execution (`trace/rxm_cursor.rs`), Lowering (`lower_rxm.rs`), and Cleanup (`cleanup.rs`)

- **`trace/rxm_cursor.rs` & `WordTag::Signed`:**
  - Generalize `eval_bin`'s error type from `ZeroDivisor` to `ArithFault` (`DivByZero`, `ModByZero`, `Overflow`, `NegativeNat`) with `Display` matching `interp.rs` byte-for-byte (`"division by zero"`, `"remainder by zero"`, `"integer overflow"`, `"cannot convert negative Int to Nat"`). Export shared `checked_iadd`, `checked_isub`, `checked_imul`, `checked_idiv`, `checked_imod`, `checked_nat_to_int`, `checked_int_to_nat` (used by `interp.rs` and `redextape-native-rt` too so fault text cannot drift).
  - Add **`WordTag::Signed`** to `WordTag` (`trace/rxm_cursor.rs:97`: `Value | Signed | List | Box`):
    - `Instr::LiInt`, `Instr::NatToInt`, and signed arithmetic `BinOp::IAdd | ISub | IMul | IDiv | IMod` write `WordTag::Signed`.
    - `Instr::Li`, unsigned ops, signed comparisons (`IEq..=IGe`, returning `0`/`1` `Bool`), and `Instr::IntToNat` write `WordTag::Value`.
    - `Mov`, `Cons`, `Head`, `Tail`, `Box`, `BoxGet`, `BoxSet`, and `Call`/`Ret` frame saves already propagate tags verbatim.
  - **Viewmodel, closure decode, tests, and web `rxm` view:**
    - `viewmodel.rs:773` (`RxmWord::of`): format `WordTag::Signed` as `(word as i64).to_string()` (keeping the wire decimal-string contract so full 64-bit signed values including `"-9223372036854775808"` cross to JS without precision loss).
    - `tm/rxm.rs::decode_closure` (`740`): closure tag cells remain `(WordTag::Value, WordTag::List)`; captured environment cells already ignore value tags (`tm/rxm.rs:1407`), so closures capturing `Int` values (`WordTag::Signed`) decode cleanly.
    - `tests/three_way_oracle.rs` (`1153`): expect `WordTag::Signed` for `Ty::Int` results (and update `tests/ts_bindings.rs` + regenerate `web/bindings/WordTag.ts` to `"Value" | "Signed" | "List" | "Box"`).
    - `web/src/rxm-view.ts` (`wordText`, line 176): handle `case 'Signed': return w.word`, so `rxm` registers, stack frames, heap cells (`-3 -> nil`), and boxes display signed decimal directly.
- **`tm/lower_rxm.rs`:**
  - `Core::Int(_, v)` -> `Instr::LiInt(dst, *v)`.
  - Builtins `"int" | "$int"` (arity 1) -> `Instr::NatToInt(dst, regs[0])`.
  - Builtins `"nat" | "$nat"` (arity 1) -> `Instr::IntToNat(dst, regs[0])`.
- **`tm/cleanup.rs` (CRITICAL FAULT-PRESERVATION INVARIANT):**
  - Update `reads`, `writes`, `reads_mut`, `regs_mut` for `LiInt`, `NatToInt`, `IntToNat`.
  - In `removable` (`cleanup.rs:332`): **return `false`** for `BinOp::IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`, `Instr::NatToInt`, and `Instr::IntToNat`, because all seven can fault! Dropping a dead overflowing `iadd` or negative `i2n` would violate `cleanup`'s contract ("same value and the same first fault"). `Instr::LiInt` and `IEq`/`INe`/`ILt`/`ILe`/`IGt`/`IGe` cannot fault and stay `removable == true`.

### 5.4 Decoders (`tm/rxm.rs` & `tm/decode.rs`)

Currently `tm/decode.rs` delegates tape-word decoding to `tm/rxm.rs::decode_word` and `decode_word_ty` (`tm/decode.rs:143, 179, 191`). Because `rxm`/native store `Int` as two's complement while TM tapes store `Int` as ZigZag:

- Add `pub(crate) enum SignedRepr { TwosComplement, ZigZag }` to `tm/rxm.rs` (carried in `DecodeCx` and passed to `decode_word` / `decode_word_ty`).
- Helper functions (shared by `lower_tm.rs`, `tm/decode.rs`, and `rxm.rs`):
  ```rust
  pub(crate) const fn zigzag_encode(v: i64) -> u64 {
      ((v << 1) ^ (v >> 63)) as u64
  }
  pub(crate) const fn zigzag_decode(u: u64) -> i64 {
      ((u >> 1) as i64) ^ -((u & 1) as i64)
  }
  ```
- In `decode_word_memo` (`Value::Int(_)`) and `decode_word_ty_at` (`Ty::Int`):
  - `SignedRepr::TwosComplement` -> `Value::Int(word as i64)`.
  - `SignedRepr::ZigZag` -> `Value::Int(zigzag_decode(word))`.
- `rxm.rs` public entry points (`decode_rxm_reason`, `decode_rxm_ty_reason`, etc.) pass `SignedRepr::TwosComplement`; `tm/decode.rs` entry points (`decode_tape_reason`, `decode_tape_ty_reason`, etc.) pass `SignedRepr::ZigZag`.

---

## 6. Turing Machine Backend (Binary & Unary ZigZag)

### 6.1 ZigZag Properties on Fixed-Width Fields

Under ZigZag (`0 -> 0, -1 -> 1, 1 -> 2, -2 -> 3, 2 -> 4, ..., i64::MAX -> 2^64 - 2, i64::MIN -> 2^64 - 1`):

- **Binary at width $w \in 1..=64$:** holds $u \in [0, 2^w - 1]$, which represents $v \in [-2^{w-1}, 2^{w-1} - 1]$.
  - `width = 4` (`MIN_FIELD_WIDTH`): $-8..=7$.
  - `width = 8`: $-128..=127$.
  - `width = 64` (`MAX_FIELD_WIDTH`): full `i64::MIN..=i64::MAX`!
- **Unary at width $w \in 1..=64$:** holds $u < w$ marks, representing $v \in [-\lfloor w/2 \rfloor, \lfloor (w-1)/2 \rfloor]$.
  - `width = 4`: $-2..=1$.
  - `width = 64`: $-32..=31$.
- **Magnitude bound theorem:** For every width $w \ge 1$ and every $v$ representable at width $w$, $|v| \le 2^{w-1} < 2^w$ (Binary) and $|v| \le \lfloor w/2 \rfloor < w$ (Unary). Therefore $|v|$ **always** fits in an unsigned $w$-cell field without overflow.
- **Sign bit:** LSB (cell 0 in Binary; mark-count parity in Unary) is `0` for $v \ge 0$ and `1` for $v < 0$.

### 6.2 `SlotMap` Spare Slots (`crates/redextape-core/src/tm/lower_tm.rs`)

Currently `SlotMap` (`lower_tm.rs:98`) allocates `0` or `1` spare slot (`spare: bool`) after the `Arg` bank (outside `Loc`, so never saved across `Call`).

Extend `SlotMap` to `spares: u32` (`0`, `1`, `2`, or `3`), still **encoding-agnostic** so `n_slots` stays identical across Unary and Binary:
- `0`: no instruction needs a spare (unchanged for `Nat`-only programs).
- `1`: only existing `writes_through_spare` triggers (including `IEq`/`INe` with `rd == ra || rd == rb`) — unchanged for `Nat`-only programs.
- `2`: program contains `IAdd` or `ISub` (used by Unary to hold `|a|`, `|b|` without clobbering `ra`/`rb`).
- `3`: program contains `IMul`, `IDiv`, or `IMod` (`spare1 = |a|`, `spare2 = |b|`, `spare3 = s_res ∈ {0, 1}`).

**Why 3 spares for `IMul`/`IDiv`/`IMod`:** Storing the 1-bit result sign `s_res` in `spare3` lets us emit **one** copy of the `O(width²)` unsigned `Mul`/`Div`/`Mod` gadget instead of duplicating it for positive and negative branches. Because `spare1` and `spare2` are distinct from every user register `rd`, the unsigned gadget's distinct-destination precondition holds automatically even when `rd == ra == rb`!

Also update `lower_tm.rs` guards:
- `mul_count_unrepresentable` (`lower_tm.rs:66`): count `BinOp::Mul | BinOp::IMul` against `MAX_MUL_INSTRS` (`32`).
- `div_count_unrepresentable` (`lower_tm.rs:86`): count `BinOp::Div | BinOp::Mod | BinOp::IDiv | BinOp::IMod` against `MAX_DIV_INSTRS` (`20`).

Extend `Encoding` trait (`crates/redextape-core/src/tm/encoding.rs:29`) with:
- `fn nat_to_int(&self, b: &mut Builder, entry: StateId, exit: StateId, rs: Slot, rd: Slot);`
- `fn int_to_nat(&self, b: &mut Builder, entry: StateId, exit: StateId, rs: Slot, rd: Slot);`
- Pass `spares: &[Slot]` to `arith` (or add `signed_arith(&self, b, entry, exit, op, ra, rb, rd, spares)` so existing `arith` callers and tests stay untouched).

### 6.3 Binary TM Signed Gadgets (`crates/redextape-core/src/tm/encoding/binary.rs`)

Binary fields are $w$ bits LSB-first (`ZERO` / `MARK`), with `N_WORK_FIELDS = 1` (`W_ACC`) unchanged!

1. **`IEq`, `INe`:** Dispatch directly to existing `Eq`, `Ne` (ZigZag is a bijection).
2. **`ILt`, `ILe`, `IGt`, `IGe`:**
   - Seek cell 0 of `ra` (sign `s_a`) and cell 0 of `rb` (sign `s_b`) — O(1) states.
   - `(s_a=1, s_b=0)` ($a < 0 \le b$): write `1` for `ILt`/`ILe`, `0` for `IGt`/`IGe`.
   - `(s_a=0, s_b=1)` ($a \ge 0 > b$): write `0` for `ILt`/`ILe`, `1` for `IGt`/`IGe`.
   - `(s_a=0, s_b=0)`: invoke existing unsigned `compare(op_unsigned, ra, rb, rd)`.
   - `(s_a=1, s_b=1)`: order reverses on negative ZigZag (`zz(a) = 2|a|-1`), so invoke existing unsigned `compare(op_reversed, ra, rb, rd)` (`ILt -> Gt`, `ILe -> Ge`, `IGt -> Lt`, `IGe -> Le`).
3. **`IAdd` and `ISub` — Single-Pass On-the-Fly ZigZag ↔ Two's Complement (O(1) states!):**
   - **Key bit identity:** For any $w$-bit ZigZag $u$ and $w$-bit two's complement $t$:
     $$t = (u \gg 1) \oplus (-\text{LSB}(u))$$
     That is, bit $i$ of $t$ ($0 \le i < w-1$) is $u[i+1] \oplus u[0]$, and top bit $t[w-1]$ is $u[0]$!
     Inversely, given $w$-bit two's complement $t$ with sign bit $s = t[w-1]$:
     $$u[0] = s, \qquad u[i+1] = t[i] \oplus s \quad (0 \le i < w-1)$$
     Verified for every $w \ge 1$ (at $w = 1$: $u \in \{0, 1\} \leftrightarrow t \in \{0, -1\}$).
   - **Gadget (`IAdd` / `ISub`):**
     1. **Decode `ra` into `W_ACC`:** Read `ra[0]` into finite-state `neg_a ∈ {0,1}`, copy `ra[1..w]` XOR `neg_a` into `W_ACC[0..w-1]`, write `neg_a` into `W_ACC[w-1]`. Rewind both heads.
     2. **Ripple-add / ripple-sub `twos(rb)` into `W_ACC`:** Read `rb[0]` into `neg_b ∈ {0,1}`. For `ISub`, compute `W_ACC + ~twos(rb) + 1` (initial `carry = 1` and flip `neg_b` XOR polarity!). Track `(carry_in_prev, carry_out)` in finite-state control; at the final bit (`rb` hits `#`, so `twos(rb)[w-1]` is known from `neg_b`), **signed overflow occurs iff `carry_in_msb != carry_out_msb`** -> route straight to `b.overflow()`!
     3. **Encode `W_ACC` into `rd`:** Scan `W_ACC` right to its last cell (`W_ACC[w-1]`) to read `sign`, rewind `W_ACC`, write `sign` to `rd[0]`, copy `W_ACC[0..w-1]` XOR `sign` into `rd[1..w-1]`.
   - Zero extra `WORK` fields, O(1) core states, works for every $w \ge 1$, catches `i64::MAX + 1`, `i64::MIN - 1`, and `0 - i64::MIN` exactly, and safely allows `rd == ra` or `rd == rb`!
4. **`IMul`, `IDiv`, `IMod` (Sign-Magnitude over Existing Unsigned Gadgets):**
   - Helper `zz_to_abs(src -> dst)`: reads `s = src[0]`; computes `(src >> 1) + s` (a 1-bit right shift with initial ripple carry `s`) into `dst`.
   - For `IMod` only: check if `ra` is all `1`s (`zz(-2^{w-1}) = 2^w - 1`) AND `rb == 1` (`zz(-1) = 1`); if both hold, route directly to `b.overflow()`.
     - *Width-fitting note:* At $w < 64$ (e.g. $w = 4$, `(-8) % (-1)`), hitting `overflow` causes `run_tm_fitted` to widen to $w = 8$ where $-8 \ne -128$ and the result is `0`. At $w = 64$, `i64::MIN % -1` overflows at `MAX_FIELD_WIDTH` and reports `TmRun::Overflow`, matching strict backends!
   - Step 1: Peek `ra[0]` and `rb[0]`, write `s_res` (`s_a ^ s_b` for `IMul`/`IDiv`; `s_a` for `IMod`) into `spare3`.
   - Step 2: `zz_to_abs(ra -> spare1)`, `zz_to_abs(rb -> spare2)`.
   - Step 3: Run **one** existing unsigned `Mul`/`Div`/`Mod(spare1, spare2 -> rd)`. (For `IDiv`/`IMod` with `|b| == 0`, existing `div_mod` spins in the fault state.)
   - Step 4: Branch on `jz(spare3)` (`s_res == 0` vs `s_res == 1`), encoding `(s_res, rd)` back to ZigZag in `rd` via `W_ACC`:
     - `s_res == 0` (non-negative): left-shift `rd` by 1 (`zz = rd << 1`); if MSB of `rd` was `1`, route to `b.overflow()` (catches `i64::MIN * -1`, `i64::MIN / -1`, positive `IMul` overflow!).
     - `s_res == 1` (negative): if `rd == 0`, leave `0` (`-0` normalized); else decrement `rd` by 1 (`m1 = rd - 1`), left-shift by 1 with LSB `1` (`zz = (m1 << 1) | 1`); if MSB of `m1` was `1`, route to `b.overflow()`!
5. **`NatToInt(rs -> rd)`:** Copy `rs` to `W_ACC`, run existing `shift_left_acc` (which already routes to `b.overflow()` if MSB is `1`, i.e., `2 * n >= 2^w` — at $w = 64$, literally `n > i64::MAX`!), copy `W_ACC` to `rd`.
6. **`IntToNat(rs -> rd)`:** Peek `rs[0]`: if `MARK` (odd = negative), spin in a fault state (`HitCap`, matching `head` of nil / div by zero); if `ZERO` (even = non-negative), right-shift `rs` by 1 (`W_ACC[i] = rs[i+1]`, `W_ACC[w-1] = ZERO`) and copy to `rd`.

### 6.4 Unary TM Signed Gadgets (`crates/redextape-core/src/tm/encoding/unary.rs`)

Unary fields hold $u < w$ `MARK`s followed by `BLANK`s.

1. **`IEq`, `INe`:** Reuse existing `Eq`, `Ne`.
2. **`ILt`, `ILe`, `IGt`, `IGe`:** Scan `ra` alternating `(even, odd)` states to learn `s_a`, scan `rb` alternating `(even, odd)` states to learn `s_b`, then apply the exact 4-way branch from §6.3 reusing existing unsigned `compare`.
3. **Helpers:**
   - `unary_zz_to_abs(src -> dst)`: scan `src` in pairs of marks, writing 1 mark to WORK per pair; if an odd trailing mark remains, write 1 extra mark to WORK and exit via the `neg` state, else exit via the `nonneg` state; flush WORK to `dst`.
   - `unary_abs_to_zz(sign, work_mag -> rd)`:
     - `sign == 0`: double each mark in `work_mag` (write 2 marks per mark into `rd`, checking `append_work_to_field`'s overflow guard `2m >= w`).
     - `sign == 1`: if `work_mag == 0`, write `0` to `rd`; else double each mark and erase 1 mark (`2m - 1`, checking overflow `2m - 1 >= w`).
4. **`IAdd` and `ISub`:**
   - Decode `(s_a, |a|)` into `spare1`, `(s_b, |b|)` into `spare2` (for `ISub`, flip `s_b` when `|b| != 0`).
   - Same sign: `WORK <- spare1 + spare2`, encode `(s_a, WORK)` -> `rd`.
   - Opposite sign: compare `spare1` vs `spare2` via `monus`:
     - `|a| >= |b|`: `WORK <- spare1 - spare2`, encode `(s_a, WORK)` -> `rd`.
     - `|a| < |b|`: `WORK <- spare2 - spare1`, encode `(s_b, WORK)` -> `rd`.
5. **`IMul`, `IDiv`, `IMod`:** Identical 3-spare sign-magnitude orchestration to Binary TM (§6.3), invoking Unary's existing `Mul`/`Div`/`Mod` once! (Unary caps at $w \le 64$, so `i64::MIN` already overflows `write_literal`.)
6. **`NatToInt(rs -> rd)`:** `WORK <- rs; WORK <- WORK ++ rs; rd <- WORK` (overflows if `2n >= w`).
7. **`IntToNat(rs -> rd)`:** Scan `rs` in pairs of marks writing 1 mark to `WORK` per pair; if an odd trailing mark remains, spin in fault state; else write `WORK` to `rd`.

### 6.5 `.tm` Header & Foreign Reader (`tm/header.rs`, `tests/tm_foreign_reader.rs`)

- **`HEADER_VERSION` stays `1`** (`REDUCED_HEADER_VERSION` stays `2`): adding `Int` to `ty::parse_ty` is strictly additive; all existing `.tm` files parse and decode identically.
- Document ZigZag encoding for `Int` positions in `tm/encoding/unary.rs` and `tm/encoding/binary.rs` module docs so independent readers (`tests/tm_foreign_reader.rs`) can derive `Int` decoding purely from documentation, and add an `Int` fixture to `tests/tm_foreign_reader.rs`.

---

## 7. λ Backend (`crates/redextape-core/src/lambda/`)

### 7.1 Canonical Sign-Magnitude Encoding (`lambda/encode.rs`)

An `Int` is represented as a Scott pair (`pair a b = \s. s a b`) of a Scott `Bool` sign and a Church `Nat` magnitude:
- `sign = fls()` (`\t.\f. f`) for $v \ge 0$, `sign = tru()` (`\t.\f. t`) for $v < 0$.
- **Canonical zero invariant:** Zero is **always** `(false, 0)`. Every combinator routes through:
  ```
  mk_int = \neg.\mag. is_zero mag (pair false 0) (pair neg mag)
  ```
  so `(true, 0)` is unreachable from any lowered term.
- **Literal depth cap (`lambda/lower.rs`):** `signed_int(v)` is `\s. s sign (church |v|)`, which has depth $|v| + 4$ (two nodes above `church(|v|)`'s $|v| + 2$). Define `pub const MAX_LAMBDA_INT_LITERAL: u64 = MAX_TERM_DEPTH as u64 - 4;` (`2996`). Any `Core::Int(id, v)` with `v.unsigned_abs() > MAX_LAMBDA_INT_LITERAL` returns `LowerError::Unsupported { node: id, what: ... }`, mirroring `MAX_LAMBDA_LITERAL` for `Core::Nat`.

### 7.2 Signed Combinators (`lambda/encode.rs`)

To avoid normal-order exponential duplication (see `div_mod_loop` in `encode.rs:91-93`), **every binary combinator unpacks `a` and `b` exactly once** via `a (\sa.\ma. b (\sb.\mb. ...))`:

- `eq_bool = \p.\q. p q (not q)` and `xor_bool = \p.\q. p (not q) q`.
- `iadd_sub(flip_b)`: unpack `a -> (sa, ma)`, `b -> (sb0, mb)`, set `sb = if flip_b { not sb0 } else { sb0 }`:
  - If `eq_bool sa sb`: `mk_int sa (plus ma mb)` (if `flip_b` flipped `sb0` on `mb = 0`, `mk_int` normalizes `(true, 0)` cleanly).
  - Else: `le mb ma (mk_int sa (monus ma mb)) (pair sb (monus mb ma))`.
- `iadd = iadd_sub(false)`, `isub = iadd_sub(true)`.
- `imul`: `\a.\b. a (\sa.\ma. b (\sb.\mb. mk_int (xor_bool sa sb) (mult ma mb)))`.
- `idiv`: `\a.\b. a (\sa.\ma. b (\sb.\mb. is_zero mb DIVERGE (mk_int (xor_bool sa sb) (div_mod_loop ma mb true))))`.
- `imod`: `\a.\b. a (\sa.\ma. b (\sb.\mb. is_zero mb DIVERGE (mk_int sa (div_mod_loop ma mb false))))`.
- `ieq`: `\a.\b. a (\sa.\ma. b (\sb.\mb. and (eq_bool sa sb) (eq ma mb)))` (sound because `-0` is impossible).
- `ine`: `\a.\b. not (ieq a b)`.
- `ile`: `\a.\b. a (\sa.\ma. b (\sb.\mb. sa (sb (le mb ma) true) (sb false (le ma mb))))`.
- `ilt a b = not (ile b a)`, `igt a b = not (ile a b)`, `ige a b = ile b a`.
- `nat_to_int = \n. pair false n` (for `"int" | "$int"` in `lambda/lower.rs:323`).
- `int_to_nat = \x. x (\s.\m. s DIVERGE m)` (for `"nat" | "$nat"`: negative inputs diverge, hitting cap on λ where strict backends fault).

### 7.3 Overflow Semantics & Decoding (`lambda/decode.rs`)

- **Overflow:** Like Church `Nat` (which is unbounded and does not saturate at `u64::MAX`), `(Bool, Church Nat)` is mathematically unbounded on λ. Programs that overflow `i64` in strict backends either fail `MAX_LAMBDA_INT_LITERAL` at lowering or hit `MAX_TERM_DEPTH` / step cap on λ — consistent with existing `three_way_oracle.rs` rules for `Nat` saturation.
- **Decoding (`decode` and `decode_lambda_ty`):**
  - `decode_signed_int(nf)`: match `Abs(_, App(App(Var(0), sign), mag))`, decode `sign = decode_bool(sign)?`, `mag = decode_church(mag)?`.
  - Reject non-canonical `(true, 0)` (`return None`).
  - If `!sign`: `i64::try_from(mag).ok().map(Value::Int)`.
  - If `sign`: if `mag == (1u64 << 63)` -> `Some(Value::Int(i64::MIN))`, else `i64::try_from(mag).ok().map(|m| Value::Int(-m))`.
- Document the encoding in `lambda/encode.rs` and add an `Int` fixture to `tests/lambda_foreign_reader.rs`.

---

## 8. Native Codegen (`redextape-native`, `native-rt`, `clif`, `llvm`, `mc`)

### 8.1 Runtime Trap Helper (`rt_imports.rs`, `redextape-native-rt`, `clif`, `mc`)

Append **one** new import at the **end** of `rt_imports!` (`crates/redextape-native/src/rt_imports.rs:45`, after `Fail => rt_fail`, keeping `u0:0..=u0:13` and `RtFn::Tick as u32 == 7` untouched):

```rust
Trap => rt_trap, // (rt: *mut Runtime, code: u64) -> u64
```

where `code` selects the fault message latched in `Runtime::trap(code)`:
- `0` -> `"integer overflow"`
- `1` -> `"division by zero"`
- `2` -> `"remainder by zero"`
- `3` -> `"cannot convert negative Int to Nat"`

Handle `RtFn::Trap` in:
- `redextape-native-rt/src/lib.rs` (`Runtime::trap` + `pub unsafe extern "C" fn rt_trap`)
- `redextape-clif/src/stepper.rs` (`answer` and `refusal` — `None` since it is a fault, not a cap)
- `redextape-mc/src/runtime.rs` (`call_rt`)

### 8.2 Shared Lowering Walk (`redextape-native/src/lower.rs`)

Extend `LowerSink` (`lower.rs:56`) with:
- `fn signed_checked_bin(&mut self, op: BinOp, x: Self::Value, y: Self::Value) -> Result<Self::Value, Self::Error>;` for `IAdd`, `ISub`, `IMul`, `IDiv`, `IMod`.
- `fn nat_to_int(&mut self, x: Self::Value) -> Result<Self::Value, Self::Error>;`
- `fn int_to_nat(&mut self, x: Self::Value) -> Result<Self::Value, Self::Error>;`

In `Walk::instr`:
- `Instr::LiInt(rd, v)` -> `sink.constant(*v as u64)` -> `sink.write(*rd, v)`.
- `Instr::Bin(op @ (IAdd | ISub | IMul | IDiv | IMod), rd, ra, rb)` -> `sink.signed_checked_bin(*op, x, y)` (which emits inline hardware checks and branches to `exit` via `rt_trap` on fault, never needing an extra `rt_faulted` call on the hot path!).
- `Instr::Bin(op @ (IEq | INe | ILt | ILe | IGt | IGe), rd, ra, rb)` -> `sink.bin(*op, x, y)`.
- `Instr::NatToInt(rd, rs)` / `Instr::IntToNat(rd, rs)` -> `sink.nat_to_int(x)` / `sink.int_to_nat(x)`.

### 8.3 Cranelift (`codegen.rs`)

- **`IEq` / `INe`:** `IntCC::Equal` / `IntCC::NotEqual`.
- **`ILt` / `ILe` / `IGt` / `IGe`:** `IntCC::SignedLessThan` / `SignedLessThanOrEqual` / `SignedGreaterThan` / `SignedGreaterThanOrEqual`.
- **`IAdd` / `ISub` / `IMul`:**
  - Emit `(res, of) = b.ins().sadd_overflow(x, y)` (or `ssub_overflow`, `smul_overflow`).
  - `brif of, ovf_blk, cont_blk`.
  - `ovf_blk`: call `rt_trap(rt_ptr, 0)`, jump to `self.exit`.
  - Continue in `cont_blk` with `res`.
  - *Implementation verification note:* Verify in Phase 4 that the workspace's pinned `cranelift-interpreter` version implements `sadd_overflow`/`ssub_overflow`/`smul_overflow` (its sibling `uadd_overflow`/`umul_overflow` are already used in `codegen.rs:299,304`). If any opcode is missing in `cranelift-interpreter`, replace only that opcode with an equivalent flag-free checked CLIF sequence and note it in the PR.
- **`IDiv` / `IMod`:**
  - `is_zero = icmp eq y, 0` -> `brif is_zero, divzero_blk, check_ovf_blk` (`divzero_blk` calls `rt_trap(rt_ptr, 1 or 2)` -> `self.exit`).
  - `check_ovf_blk`: `is_min = icmp eq x, i64::MIN`, `is_neg1 = icmp eq y, -1`, `is_ovf = band is_min, is_neg1` -> `brif is_ovf, ovf_blk, div_blk` (`ovf_blk` calls `rt_trap(rt_ptr, 0)` -> `self.exit`).
  - `div_blk`: hardware `b.ins().sdiv(x, y)` or `b.ins().srem(x, y)`!
- **`NatToInt` / `IntToNat`:**
  - `is_neg = icmp slt x, 0` -> `brif is_neg, trap_blk, cont_blk` (`trap_blk` calls `rt_trap(rt_ptr, 0)` for `NatToInt` or `rt_trap(rt_ptr, 3)` for `IntToNat`, jumps to `self.exit`). Returns `x` unchanged on `cont_blk`.
- **`clif` stepper display (`redextape-clif`):** `clif` intentionally displays raw unsigned 64-bit register words (`WordTag::Value` / `List` / `Box`, never `WordTag::Signed`), matching Cranelift's untyped `i64` semantics and avoiding side-band signedness metadata on CLIF SSA values.

### 8.4 LLVM JIT & Textual IR (`llvm.rs` & `ll_text.rs`)

Both `llvm.rs` and `ll_text.rs` emit identical IR structure:
- **`IEq..=IGe`:** `icmp eq/ne/slt/sle/sgt/sge i64 %x, %y` + `zext i1 to i64`.
- **`IAdd` / `ISub` / `IMul`:** call `@llvm.sadd.with.overflow.i64` / `@llvm.ssub.with.overflow.i64` / `@llvm.smul.with.overflow.i64`, `extractvalue 0` (result) and `extractvalue 1` (overflow), `br i1 %ovf, label %trap, label %cont`.
- **`IDiv` / `IMod`:** inline `icmp eq i64 %y, 0` and `(icmp eq %x, -9223372036854775808) & (icmp eq %y, -1)` guards before hardware `sdiv i64 %x, %y` / `srem i64 %x, %y`.
- **`NatToInt` / `IntToNat`:** `icmp slt i64 %x, 0` -> branch to cold `rt_trap` block -> `exit`.

### 8.5 AOT Result Type Tag (`aot.rs` & `redextape-native-rt/src/lib.rs`)

Existing AOT type tags (`docs/architecture.md:290-298`, `aot.rs:65-144`, `redextape-native-rt/src/lib.rs:519-560`) occupy `0..=10`.
- **Assign tag byte `11` = `Ty::Int`** (no trailing payload bytes).
- Update `aot.rs::serialize_at`, `redextape-native-rt/src/lib.rs::config::read_at`, and `docs/architecture.md#aot-result-types`.

---

## 9. Frontends, Parsing, and Grammars

### 9.1 redextape (`.rxt`) (`parser.rs`, `printer.rs`, `format.rs`)

- **Type name:** `Int` (alongside `Nat`).
- **Prefix unary `-`:** Extend `parse_prefix` (`parser.rs:936`) to accept `TokenKind::Minus` at the same binding power as `TokenKind::Bang` (tighter than `*`/`/`/`%`, looser than postfix calls/methods/projections), respecting `self.depth_limit`.
  - `-5.abs()` parses as `-(5.abs())` (matching Rust); `(-5).abs()` negates first.
  - `-9223372036854775808` parses as `Expr::Neg(Expr::Nat(9223372036854775808))` -> `Core::Int(i64::MIN)`.
  - `- -3` and `-(-3)` parse as `Expr::Neg(Expr::Neg(Expr::Nat(3)))`.
- **Negative patterns:** In `parse_pattern` (`parser.rs:1664`), accept `TokenKind::Minus` followed by `TokenKind::Nat(v)`: validate `v <= (1u64 << 63)` (else diagnostic `"integer literal `-{v}` is out of range for `Int`"`) and produce `PatternKind::Int(v.wrapping_neg() as i64)`.
- **Formatter/printer:** Print `Expr::Neg` as `-{operand}` (parenthesizing binary operands, matching `Expr::Not`) and `PatternKind::Int(i)` as `{i}`.

### 9.2 rxC (`.rxc`) (`frontend/c/lexer.rs`, `parser.rs`, `mod.rs`)

- **Lexer (`frontend/c/lexer.rs:119-134`):**
  - Map `"int"` -> `Tok::IntTy` and remove `"int"` from `RESERVED` and `NAT_WORDS`.
  - Update `NAT_WORDS` (`long`, `short`, `signed`, `unsigned`) diagnostic to suggest ``use `int` or `nat` ``.
- **Types (`frontend/c/parser.rs`):**
  - `Tok::IntTy` -> `TypeExprKind::Named("Int")`; `Tok::NatTy` -> `TypeExprKind::Named("Nat")`.
  - **`char` alias:** `Tok::CharTy` aliases `Int` (matching C where `char` promotes to `int`, so `head("42") - '0'` and `strcmp(a, b)` work cleanly in `int` functions; `'a'` lowers to unsuffixed `Expr::Nat`, so `nat c = 'a';` still typechecks).
  - **`enum` constants:** `enum` tags alias `Int`, widening `Stmt::NatConsts` / `NatConstItem` / `Expr::NatConst` / `PatternKind::NatConst` to `i64` (renaming neutrally to `IntConsts` / `IntConstItem` / `IntConst`) and allowing optional unary `-` on explicit enumerator values (`enum { ERR = -1, OK = 0 };`, checked within `i64`).
- **Unary `-` (`frontend/c/parser.rs:1541`):**
  - Replace the `Tok::Minus` refusal with prefix `Expr::Neg` (same precedence and depth check as `Tok::Bang`).
  - `--x` / `x--` remain `Tok::MinusMinus` (statement-only); `- -x` / `-(-x)` are nested negation.
- **`switch` / `case`:** Accepts `int` or `nat` (and `enum`/`char`) scrutinees; `case -1:` parses as `PatternKind::Int(-1)`.
- **Idempotent numeric casts `(int)e` / `(nat)e`:**
  - Because `int` and `nat` are keywords (`Tok::IntTy`, `Tok::NatTy`) in rxC, `prefix()` recognizes `(int)e` and `(nat)e` and builds `Expr::Cast { target: CastTarget::Int | CastTarget::Nat, operand, span }` (keeping all other C casts refused).
  - `Expr::Cast` is wired through `ast::Drop`, `binder`, `typeck`, `desugar`, `lints`, `hover`, `printer`, and `tree-sitter-redextape-c`. Casts are **idempotent** across `int` and `nat` (including `char` and `enum`): same-type casts desugar to a no-op, opposite-type casts desugar to `$int` (`n2i`) or `$nat` (`i2n`).

### 9.3 rxML (`.rxml`) (`frontend/ml/parser.rs`, `mod.rs`)

- **Types:** `int` -> `TypeExprKind::Named("Int")`; `nat` -> `TypeExprKind::Named("Nat")`.
- **Unary `-` (`frontend/ml/parser.rs:1006, 1465`):**
  - Remove the refusal at `ml/parser.rs:1006`.
  - Handle `TokenKind::Minus` as a **prefix operator in `binary_bp` with right binding power 15** (tighter than `*`/`/`/`mod` at 14, looser than function application, and **not** in `starts_atom()`):
    - `f - 3` and `f -3` both parse as binary `(f) - 3` (exact OCaml rule!).
    - `f (-3)` parses as application `f` to `(-3)` (exact OCaml rule!).
    - `-f x` parses as `-(f x)` (exact OCaml rule!).
    - `-2 + 3` parses as `(-2) + 3`; `1 + -2` parses as `1 + (-2)`; `-1 :: xs` parses as `(-1) :: xs`.
    - `Some -1` parses as `(Some) - 1`; `Some (-1)` passes `-1` to `Some`.
    - `-9223372036854775808` produces `Expr::Neg(Expr::Nat(9223372036854775808))` -> `Core::Int(i64::MIN)`.
- **Negative patterns (`frontend/ml/parser.rs:1342`):**
  - In `pattern_atom`, accept `TokenKind::Minus` followed by `TokenKind::Nat(v)` -> `PatternKind::Int(...)`.
- **Conversions:** Because `int` and `nat` are not keywords in rxML (`frontend/ml/lexer.rs:56`), prelude functions `int n` and `nat i` work directly (just like `code` and `char`).

### 9.4 Tree-Sitter Grammars & LSP (`grammars/`, `redextape-lsp`, `hover.rs`)

- **Grammars (checked by `redextape-grammar-check`):**
  - `tree-sitter-redextape`: `Int` primitive type, prefix `-` expression, negative integer pattern.
  - `tree-sitter-redextape-c`: move `int` from `RESERVED` to `primitive_type`, prefix `-`, negative `case` label, and `(int)`/`(nat)` `cast_expression`.
  - `tree-sitter-redextape-ml`: `int` primitive type, prefix `-`, negative integer pattern.
  - `tree-sitter-redextape-rxm`: add mnemonics (`ili`, `n2i`, `i2n`, `iadd`, `isub`, `imul`, `idiv`, `imod`, `icmpeq`, `icmpne`, `icmplt`, `icmple`, `icmpgt`, `icmpge`) and negative immediates (`#-?\d+`).
  - `tree-sitter-redextape-tm`: add `'Int'` to `primitive_type`.
  - Rebuild grammar WASMs and refresh `grammars/capture-golden.json` and `grammars/wasm-manifest.json`.
- **Hover (`crates/redextape-core/src/hover.rs:546`):**
  - Currently hardcodes `Ty::Nat` for `Lit::Nat(n)`. Update to query `typeck::node_types` at `(span, TypedSite::Literal)` so hovering an integer literal shows its actual inferred type (`Int` vs `Nat`, or `int` vs `nat`), and handle negated literals (`Expr::Neg(Expr::Nat(..))`) showing `Int` and signed decimal + two's complement hex/binary.

---

## 10. Standard Library & Shipped Examples

### 10.1 Standard Library Split (`crates/redextape-core/src/library/`)

Following Davey's Rust-style split:

1. **Prelude (`prelude.rs`):**
   - `int(n: Nat) -> Int` (checked; faults `"integer overflow"` if `n > i64::MAX`)
   - `nat(i: Int) -> Nat` (checked; faults `"cannot convert negative Int to Nat"` if `i < 0`)
   - Existing `code: (Char) -> Nat`, `char: (Nat) -> Char`, `chars`, `string` stay unchanged.
2. **`.rxt` (`library/`):**
   - `library/nat.rxt` (`Receiver::Nat`):
     - `to_string(n: Nat) -> String` (annotate `let mut m: Nat = n;` so locals stay `Nat`)
     - `to_int(n: Nat) -> Int`: `int(n)`
   - **New `library/int.rxt` (`Receiver::Int`):**
     - `to_string(n: Int) -> String`: handles all `i64` including `i64::MIN` via `n.unsigned_abs().to_string()` with `'-'` prepended when `n < 0`.
     - `to_nat(n: Int) -> Nat`: `nat(n)`.
     - `try_to_nat(n: Int) -> Option<Nat>`: `if n < 0 { Option::None } else { Option::Some(nat(n)) }`.
     - `abs(n: Int) -> Int`: `if n < 0 { -n } else { n }` (checked; faults `"integer overflow"` on `i64::MIN`).
     - `unsigned_abs(n: Int) -> Nat`: `if n < 0 { nat(-(n + 1)) + 1 } else { nat(n) }` (total for all `i64`, including `i64::MIN`).
   - `library/string.rxt` (`Receiver::String`):
     - `len(s: String) -> Nat` and `parse_nat(s: String) -> Nat`: add explicit `Nat` annotations so they keep returning `Nat`.
     - **New `parse_int(s: String) -> Int`:** accepts optional leading `'-'` followed by one or more ASCII digits; faults on empty string, bare `"-"`, non-digit, or `i64` overflow (checking `total > (limit - digit) / 10` before multiplying so overflow faults rather than saturating), and handles `"-9223372036854775808"` (`i64::MIN`) cleanly.
   - `library/list.rxt`:
     - Non-negative size/index methods explicitly annotated to keep `Nat`: `len(xs) -> Nat`, `take(xs, n: Nat)`, `skip(xs, n: Nat)`, `get(xs, i: Nat)`.
     - Element-typed numeric methods `sum` and `sort`: available on **both** `List<Int>` and `List<Nat>` by extending `library::Receiver` to distinguish `ListInt` and `ListNat` (dispatched via `method_pending` in §4.1 so contextual `Nat` uses and unannotated callers both work).
   - `library/range.rxt`:
     - Keep `range` / `range_inclusive` for `Nat` (annotated `Nat`) and add `range_int` / `range_inclusive_int` for `Int`.
3. **rxC (`library/list.rxc`):**
   - Move `length`, `sum`, and `strlen` from `nat` to `int` (`int length(list<T> xs)`, `int sum(list<int> xs)`, `int strlen(list<char> s)`).
   - Unblocks `int strcmp(list<char> a, list<char> b)` (deferred from Lane F5 in `decisions.md`).
4. **rxML (`library/list.rxml`):**
   - `List.length : 'a list -> int` and `List.nth : 'a list -> int -> 'a` automatically infer as `int` once `{integer}` defaults to `Int`.
   - Add an explicit `if n < 0 then head [] else ...` guard in `List.nth` so negative indices fault immediately instead of walking the whole list spine.

### 10.2 Mandatory Measurement Gate & Shipped Examples (`web/src/examples/`)

Before migrating any shipped example in `web/src/examples/*.{rxt,rxc,rxml}` and `web/src/examples.ts`:

1. **Measure every existing example** under `Int` vs `Nat` across:
   - Unary TM: fitted width (`<= 64`, note ZigZag cuts max positive value from `63` to `31`!), state count, step count, pass/overflow/cap status.
   - Binary TM: fitted width (+1 bit expected for positive numbers), state count, step count, pass/cap status.
   - λ backend: reduction step count, max term depth, pass/cap status.
2. **Record the measurement table** in a dated note under `docs/superpowers/notes/2026-12-XX-signed-ints-measurements.md` (not in code comments).
3. **Migration policy per example:**
   - Examples that run cleanly within existing caps on `Int` migrate to `Int` (including `parse-digits.rxc` moving from `nat` to `int`, enabled by `char` aliasing `int`).
   - Examples where `Int` causes Unary TM overflow (e.g. intermediate/final values `>= 32`, such as `sum-to` = 55 where `zz(55) = 110 >= 64`) or exceeds a default step cap on λ/TM keep `Nat` with an explicit type annotation and a concise source comment explaining why (`// Nat keeps values inside unary TM's 0..63 field` / `(* nat keeps ... *)`).
   - Add at least one dedicated signed-arithmetic example (or update `arithmetic`) showcasing negative numbers and subtraction across all views.

---

## 11. Verification Strategy

1. **Typechecker & parser unit tests (`typeck.rs`, `parser.rs`, `frontend/{c,ml}/tests.rs`, `pattern.rs`):**
   - `{integer}` inference: defaulting to `Int`, contextual narrowing to `Nat`, deferred `let mut i = 0; while i < xs.len()`, refusal on `Bool`/`String`/rigid `T`, refusal on mixed `Int` + `Nat`, range errors on `> i64::MAX` as `Int` (while succeeding as `Nat`), `-9223372036854775808` (`i64::MIN`) acceptance, `-9223372036854775809` refusal.
   - rxML unary `-` precedence matrix (`f - 3`, `f -3`, `f (-3)`, `-f x`, `-2 + 3`, `1 + -2`, `-1 :: xs`, `Some (-1)`).
   - Negative literal patterns in `.rxt`, `.rxc` `switch`/`case`, and `.rxml`, including `0` vs `-0` unreachability.
2. **Cross-backend differential & property tests:**
   - **`three_way_oracle.rs`:** Reference == λ == `rxm` == Unary TM == Binary TM on signed arithmetic, comparisons, division/remainder truncation (`-7/2 == -3`, `-7%2 == -1`, `7/-2 == -3`, `7%-2 == 1`, `-7/-2 == 3`, `-7%-2 == -1`), negative lists/tuples/structs/enums equality, `int(n)`/`nat(i)` round-trips, and fault/cap parity (div/rem by zero, negative `nat(i)`).
   - **`tm_binary_gadgets.rs`, `tm_encoding.rs`, `tm_repeated_registers.rs`, `tm_exhaustive_bank_safety.rs`, `tm_width_equivalence.rs`:** Every signed op and conversion verified for all `(rd, ra, rb)` aliasing combinations, delimiter safety, and exact overflow parity across widths `1..=64` (including `i64::MIN`, `i64::MAX`, `i64::MIN / -1`, `i64::MIN % -1`, `0 - i64::MIN`, `NatToInt(i64::MAX + 1)`).
   - **`rxm_roundtrip.rs` & `cleanup.rs`:** Print-parse round-trip for all new mnemonics and `#-9223372036854775808`; `cleanup` fault-preservation tests verifying dead overflowing `iadd`/`isub`/`imul`/`idiv`/`imod`/`n2i`/`i2n` are never dropped.
   - **`native_oracle.rs`, `llvm_oracle.rs`, `aot_oracle.rs`, `redextape-clif/tests/agreement.rs`, `redextape-mc`:** Full parity across Cranelift (`O0..Oz`), LLVM (`O0..Oz`), AOT binaries (tag `11` for `Int`, `List<Int>`, `struct`/`enum` with `Int`), `clif` stepper, and x86-64 Blink stepper, including all 4 `rt_trap` fault messages.
   - **Foreign readers (`tm_foreign_reader.rs`, `lambda_foreign_reader.rs`):** Add signed-int fixtures decoded solely from module docs.
   - **Grammar & web gates:** `redextape-grammar-check`, `web_examples.rs`, `scripts/check-all.sh`, and Docker build check if any build artifact changes.

---

## 12. Sequenced Implementation Plan (PR Breakdown)

Each phase leaves `main` green with full `scripts/check-all.sh` coverage and reviewable diff sizes:

| Phase / PR | Scope | Key Gate |
|---|---|---|
| **PR 1: Core IR, `Value::Int`, `Ty::Int`, `interp`, and `rxm` IR + syntax + `WordTag::Signed`** | Add `Ty::Int`, `Value::Int`, `Core::Int`, signed `core::BinOp`s (`IAdd..=IGe`), `Builtin::{NatToInt, IntToNat}`, `rxm::Instr::{LiInt, NatToInt, IntToNat}`, `.rxm` mnemonics & parser, `SignedRepr`, `cleanup.rs` fault preservation, `rxm_cursor.rs`, and `WordTag::Signed` across `rxm_cursor.rs`, `viewmodel.rs`, `tm/rxm.rs::decode_closure`, `three_way_oracle.rs`, `ts_bindings.rs`, `web/bindings/WordTag.ts`, and `web/src/rxm-view.ts`. No frontend changes yet (`Nat` stays default until PR 5). | `interp` == `rxm` unit/roundtrip tests + `cleanup` fault tests + `ts_bindings` + `rxm-view` unit tests. |
| **PR 2: Binary & Unary TM ZigZag gadgets + TM decoder** | Implement `SlotMap` 2/3 spares, Binary TM single-pass ZigZag `IAdd`/`ISub` and 3-spare `IMul`/`IDiv`/`IMod`, Unary TM ZigZag ops, `NatToInt`/`IntToNat`, `tm/decode.rs` `SignedRepr::ZigZag`, `tm_foreign_reader` doc & fixture. | `tm_binary_gadgets`, `tm_repeated_registers`, `tm_exhaustive_bank_safety`, `tm_width_equivalence`, `tm_foreign_reader`. |
| **PR 3: λ backend canonical `(Bool, Church Nat)`** | Implement signed combinators (`mk_int`, `iadd`, `isub`, `imul`, `idiv`, `imod`, `ieq..=ige`, `nat_to_int`, `int_to_nat`), `MAX_LAMBDA_INT_LITERAL`, `lambda/decode.rs`, `lambda_foreign_reader` doc & fixture. | `lambda_oracle`, `lambda_foreign_reader`, `three_way_oracle` (Core-level signed tests). |
| **PR 4: Native (`clif`, `llvm`, `ll_text`, `aot`, `native-rt`, `mc`)** | Append `RtFn::Trap => rt_trap`, implement `LowerSink` signed checked ops & conversions in Cranelift, LLVM, and `ll_text`, add AOT tag `11`, wire `clif` stepper (keeping raw 64-bit display) and `mc` runtime, refresh codegen snapshots. | `native_oracle`, `llvm_oracle`, `aot_oracle`, `redextape-clif`, `redextape-mc`. |
| **PR 5: Frontends, `{integer}` typeck, deferred methods, `Expr::Cast`, patterns, desugar, stdlib, hover, & grammars** | Enable `Int`/`int` types, unary `-` across `.rxt`/`.rxc`/`.rxml`, idempotent rxC `(int)e`/`(nat)e` via `Expr::Cast`, rxC `char`/`enum` -> `int` (widening `IntConsts` to `i64`), negative patterns + `Ctor::Num(i128)`, `{integer}` inference + `method_pending` deferred dispatch (`sum`, `sort`, `to_string`) + deferred defaulting to `Int`, `library/int.rxt`, stdlib split (`list.rxc`/`list.rxml` to `int`; `.rxt` sizes/indices stay `Nat`), `hover.rs`, all 5 tree-sitter grammars + WASMs + `capture-golden.json`. | Full `scripts/check-all.sh`, `redextape-grammar-check`, updated corpus tests (`stdlib.rs:201,519`, `mini.rs:40`). |
| **PR 6: Measurement gate, shipped examples, & docs** | Run Unary/Binary TM & λ measurement benchmark on all shipped examples, record note in `docs/superpowers/notes/`, migrate examples (including `parse-digits.rxc` -> `int`; keeping annotated + commented `Nat` where budgets require), add negative-number showcase, update `docs/language.md`, `docs/architecture.md`, and roadmap. | Full `scripts/check-all.sh` + browser `examples.test.ts` + `check-doc-figures.sh`. |

---

## 13. Designer Calls Settled (For Review)

All locked decisions from Davey (including bare `int`/`nat` + `.rxt` methods, idempotent rxC `(int)e`/`(nat)e` via `Expr::Cast`, rxC `char`/`enum` -> `int`, and `WordTag::Signed` in `rxm` vs raw 64-bit in `clif`) live in [§1](#1-goals-motivation-and-locked-decisions). The remaining designer calls settled in this spec are listed below for review:

1. **Deferred `sum`/`sort`/`to_string` dispatch (`method_pending`):** Keep overloaded numeric/element-typed methods in a `method_pending` queue settled alongside `operand_pending`/`range_pending` (updating `TypedSite::Receiver` on settle and across dead-code replay), defaulting unconstrained receivers to `Int`/`List<Int>` at `fn`/program end so `stdlib.rs:201`, `stdlib.rs:519`, `mini.rs:40`, and `let n: Nat = [1, 2, 3].sum()` all work unchanged.
2. **`.rxm` mnemonics:** `ili rd, #-3`, `n2i rd, rs`, `i2n rd, rs`, `iadd`/`isub`/`imul`/`idiv`/`imod`, `icmpeq`/`icmpne`/`icmplt`/`icmple`/`icmpgt`/`icmpge`.
3. **`.rxt` `Int` & `String` library set:** `library/int.rxt` provides `to_string`, `abs`, `unsigned_abs`, `to_nat`, `try_to_nat`; `library/string.rxt` adds `parse_int`; `library/list.rxt` supports `sum` and `sort` on both `List<Int>` and `List<Nat>`.
4. **rxML `~-` omitted in v1:** Support unary `-` with exact OCaml precedence (`f (-3)` vs `f - 3`); defer `~-`.
5. **Negative `Int -> Nat` fault text:** `"cannot convert negative Int to Nat"`.
   Changed 2026-12-21 to `"cannot convert a negative integer to a natural number"`: `2026-12-21-signed-ints-followups-design.md`, section 3.
