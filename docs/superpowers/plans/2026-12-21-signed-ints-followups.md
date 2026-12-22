# Signed Ints Follow-ups Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Close the six loose ends the signed-integer series left: `parse_int` on every backend, rxML's
negative constructor arguments, type names in messages, and three gaps in tests and probes.

**Architecture:** Two PRs. PR 1 (tasks 1 to 4, branch `signed-ints-followups`) changes behaviour: a
deletion in the standard library, one condition in the value printer, and message text. PR 2 (tasks 5
to 8, branch `signed-ints-unary-coverage`, cut from `origin/main` after PR 1 merges) changes only
tests and one developer example.

**Tech Stack:** Rust workspace, `cargo nextest`; the `.rxt` standard library in
`crates/redextape-core/src/library/`.

**Spec:** `docs/superpowers/specs/2026-12-21-signed-ints-followups-design.md`

## Global Constraints

- New run-time text, exactly: `cannot convert a negative integer to a natural number`.
- `parse_int` overflow text, exactly: `integer overflow`. Its other three messages do not change.
- Unary holds an `Int` from -32 to 31 and a `Nat` up to 63; λ refuses an `Int` literal past 2,996.
- `library.rs` forbids `==` and `!=` in library files.
- A comment gives a reason, never history. Never pass `--no-verify`.
- One heavy run (build, test, probe, committing hook) at a time, under a memory cap.
- Titles are imperative, sentence case, at most 65 characters. No assistant credit anywhere.

## Review Focus

1. A `parse_int` answer at the edge of what unary holds, `"-32"` and `"31"`: the value, not an overflow
   from working it out. Task 1.
2. `"-0"` and `"007"`: `0` and `7` on every backend; λ has a sign that must not survive on zero. Task 1.
3. A number too large for an `Int` in a compiled program: it stops with `integer overflow`, never
   wraps. Task 1.
4. An rxML constructor nested around a negative number, `Some (Some (-3))`: what prints parses back to
   the same value. Task 2.
5. A too-large literal under a unary `-` or in a pattern in rxC and rxML: the message says `int`. Task 3.

---

# PR 1: behaviour

### Task 1: `parse_int` without its overflow check

**Files:**
- Modify: `crates/redextape-core/src/library/string.rxt` (`parse_int`)
- Modify: `docs/language.md` (the paragraph on `parse_nat` and `parse_int`, and the bullets under "λ" and "Turing machine")
- Test: `crates/redextape-core/tests/stdlib.rs` (`parse_int_handles_valid_negative_min_overflow_empty_and_bare_minus`)
- Test: `crates/redextape-core/tests/three_way_oracle.rs` (the `String::parse_int` block that calls `symbolic_leg`)
- Test: `fault_cases` in `crates/redextape-native/tests/{native_oracle,llvm_oracle,aot_oracle}.rs`

- [ ] **Step 1: Tighten the message test.** In `stdlib.rs`, compare the whole message instead of
  `contains`. Expected texts: `integer overflow` (twice), `parse_int: empty string`,
  `parse_int: missing digits`, `parse_int: not a digit`. Add `"-0"` → 0 and `"007"` → 7 to the values.
- [ ] **Step 2: Put `parse_int` on every leg.** Replace the special block in `three_way_oracle.rs` and its
  comment with these rows in the `rxt` list above it, which `assert_five_way_in` runs:

```rust
"(\"-12\".parse_int(), \"7\".parse_int())",
"(\"-32\".parse_int(), \"31\".parse_int())",
"(\"-0\".parse_int(), \"007\".parse_int())",
```

- [ ] **Step 3: Pin the compiled backends.** Add `"\"9223372036854775808\".parse_int()"` with
  `integer overflow` to the three `fault_cases` (named `rxt_parse_int_overflow` in `aot_oracle.rs`).
- [ ] **Step 4: Run them and see them fail.**
  `cargo nextest run -p redextape-core --no-fail-fast --test stdlib --test three_way_oracle`.
  Expected: the message test fails on `parse_int: integer overflow`, and the oracle test fails where λ
  refuses the literal -9223372036854775808.
- [ ] **Step 5: Delete both `if total ... { panic(...) }` checks** from `parse_int`, leaving
  `total = total * 10 - digit;` and `total = total * 10 + digit;`. Above the `if neg`, say why the
  number is built on its own side of zero: the smallest `Int` has no positive counterpart.
- [ ] **Step 6: Run step 4's command again, then the native oracles** (`-p redextape-native`, with the
  features `scripts/check-all.sh` gives them). Expected: all pass.
- [ ] **Step 7: Update `docs/language.md`.** Both functions work on every backend for small numbers; keep
  the link to "What each backend can run". Delete the λ bullet about `parse_int`. Replace the
  Turing machine bullet: both run in unary and binary, and in binary a long number can pass the step
  limit. Run `scripts/check-doc-figures.sh`; expected: it passes.
- [ ] **Step 8: Commit** as `Let parse_int run on λ and the unary machine`, with the spec and this plan.

### Task 2: parentheses round a negative argument in rxML

**Files:**
- Modify: `crates/redextape-core/src/value.rs` (`fmt_named`, the `single` branch after `fmt_into`)
- Test: `crates/redextape-core/src/language.rs` (tests module)

- [ ] **Step 1: Write `an_rxml_value_with_a_negative_argument_reads_back`.** For each text below, run
  `let main = <text>` as rxML, print the value with `Language::Ml.value_text` at its result type, and
  assert the print equals the text. The last two need `type t = A of int | B of int * int` in front.

```text
Some (-1)
Some (Some (-3))
Some (-1, 2)
Some [-1]
[Some (-2); None]
A (-1)
B (-1, 2)
```

- [ ] **Step 2: Run it.** Expected: FAIL, `Some -1` against `Some (-1)`.
- [ ] **Step 3: Extend the condition** that wraps a lone field, so that it also wraps one whose text
  starts with `-`. Keep the comment's reason true of both cases.
- [ ] **Step 4: Run `cargo nextest run -p redextape-core --lib`.** Expected: PASS.
- [ ] **Step 5: Commit** as `Print a negative constructor argument in parentheses in rxML`.

### Task 3: messages that spell a type as the language does

**Files:**
- Modify: `crates/redextape-core/src/trace/rxm_cursor.rs` (`ArithFault`'s `Display`, `NegativeNat`)
- Modify: `crates/redextape-core/src/typeck.rs` (the two `is out of range for` messages)
- Modify: `crates/redextape-core/src/frontend/ml/parser.rs` (the negative pattern's message)
- Modify: `crates/redextape-core/src/hover.rs` (`builtin`, the `int` and `nat` descriptions)
- Modify: `docs/superpowers/specs/2026-12-17-signed-ints-design.md` (§13, point 5)
- Test: every file `git grep -l 'cannot convert negative Int to Nat' -- crates` lists, `frontend/ml/tests.rs`, `typeck.rs`

- [ ] **Step 1: Change the tests first.** Replace the old run-time text with the new one in every test the
  grep lists. The sorted message lists in `agreement.rs`, `native_oracle.rs` and `llvm_oracle.rs` keep
  their order. In `frontend/ml/tests.rs`, the pattern message names `int`.
- [ ] **Step 2: Write `a_literal_out_of_range_names_the_type_as_its_language_does`** in `typeck.rs`. Every
  message has the form `integer literal \`N\` is out of range for \`T\``:

| language | program | N | T |
|---|---|---|---|
| rxt | `9223372036854775808` | 9223372036854775808 | Int |
| rxC | `int main() { return 9223372036854775808; }` | 9223372036854775808 | int |
| rxC | `int main() { return -9223372036854775809; }` | -9223372036854775809 | int |
| rxML | `let main = 9223372036854775808` | 9223372036854775808 | int |
| rxML | `let main = -9223372036854775809` | -9223372036854775809 | int |

- [ ] **Step 3: Run the workspace tests.** Expected: the changed assertions fail on the old text.
- [ ] **Step 4: Change the text.** `typeck.rs` spells the type with `self.type_text(&Ty::Int)`; the rxML
  parser writes `int`. The redextape parser's own pattern message stays `Int`. The hover
  descriptions become `Converts a natural number to an integer. Faults on overflow.` and
  `Converts an integer to a natural number. Faults on a negative one.`
- [ ] **Step 5: Add a line under §13, point 5** of the 2026-12-17 spec: `Changed 2026-12-21 to "cannot
  convert a negative integer to a natural number"`, naming the follow-ups design. Change nothing else there.
- [ ] **Step 6: Search for stragglers.** `git grep -n 'negative Int to Nat' -- . ':!docs/superpowers'`.
  Expected: no output.
- [ ] **Step 7: Run the workspace tests.** Expected: PASS. **Commit** as
  `Name number types in messages as each language does`.

### Task 4: PR 1 closeout

- [ ] **Step 1: Append the roadmap entry**, shaped like the ones before it: what changed, the backend
  figures from the spec's table, the gate results.
- [ ] **Step 2: Fetch `origin/main`, rebase if it moved, and run `scripts/check-all.sh`** to a log file.
  Expected: exit 0.
- [ ] **Step 3: Review the whole branch diff** against `origin/main` and report the findings to Davey.
- [ ] **Step 4: Stop, with the branch local.** Do not push it or open the PR: Davey coordinates the merge
  order and says when. Draft the title (`Run parse_int everywhere and tidy signed messages`) and body.

---

# PR 2: tests and the probe

### Task 5: twins that fit unary

**Files:**
- Test: `crates/redextape-core/tests/three_way_oracle.rs` (beside `SWEPT`)

**Interfaces:**
- Consumes: `SWEPT`, `assert_tm_legs_agree_in(language: Language, src: &str)`
- Produces: `const UNARY_TWINS: &[(&str, usize, Language, &str)]`: list, row, the twin's language, the twin

- [ ] **Step 1: Add `UNARY_TWINS`** with the rows below, given as source text to escape for Rust. Its doc
  comment gives the reason: these rows overflow a unary field as `Int`, so without a twin unary's answer
  for them is never checked. It also says why seven rxC twins use low character codes. Names starting
  `C_` are rxC; the rest are redextape.

```text
TAIL_CALL_CSE_DEMOS
  [0] fn f(a: Nat, b: Nat) { (a + b) * (b + a) } f(3, 4)
  [1] fn f(a: Nat, b: Nat) { let x = a - b; let y = b - a; x * 10 + y } f(7, 2)
  [7] fn f(a: Nat) -> Nat { g(a, a + 1) } fn g(x: Nat, y: Nat) -> Nat { x * 10 + y } f(3)
  [8] fn box_pair(x: Nat) { let mut a = x; let mut b = x; a = a + 1; a * 10 + b } box_pair(4)
  [10] fn f(a: Nat, b: Nat) -> Nat { if a > 6 { f(a - 1, b) } else { let x = a - b; let y = b - a; x * 10 + y } } f(7, 2)
  [13] fn f(a: Nat) -> Nat { if a > 3 { f(a - 1) } else { g(a, a + 1) } } fn g(x: Nat, y: Nat) -> Nat { if x > 9 { g(x - 1, y) } else { x * 10 + y } } f(4)
  [16] fn a(n: Nat, x: Nat) -> Nat { if n == 0 { x / 2 + x / 3 + x % 4 + x / 5 + x % 6 + x / 7 } else { b(n - 1, x) } } fn b(n: Nat, x: Nat) -> Nat { if n == 0 { x % 2 + x / 4 + x % 5 + x / 6 + x % 7 } else { a(n - 1, x) } } a(1, 30) + b(1, 30)
  [17] fn a(n: Nat, x: Nat) -> Nat { if n == 0 { x * 2 + x * 3 + x * 4 + x * 5 + x * 6 + x * 7 + x * 8 + x * 9 + x * 10 } else { b(n - 1, x) } } fn b(n: Nat, x: Nat) -> Nat { if n == 0 { x * 2 + x * 3 + x * 4 + x * 5 + x * 6 + x * 7 + x * 8 + x * 9 } else { a(n - 1, x) } } a(1, 1) + b(1, 0)
FOR_RANGE_DEMOS
  [2] let mut n: Nat = 3; let mut c: Nat = 0; for _ in 0..n { n = n + 1; c = c + 1; } c * 10 + n
  [3] let i: Nat = 3; let mut s: Nat = 0; for i in 0..i { s = s + i; } s + i * 10
EXIT_DEMOS
  [6] fn g(n: Nat) -> Nat { let mut r: Nat = 0; if n > 2 { if n == 5 { return 20; } r = 1; } else { r = 2; } r + 10 } g(5) + g(3) + g(1)
  [7] fn m(n: Nat) -> Nat { if n > 1 { if n > 2 { return 3 } else { 1 } } else { 2 }; 9 } m(3) * 10 + m(2) + m(0)
  [8] fn h(n: List<Nat>) -> Nat { let f = |xs: List<Nat>| { while true { if head(xs) > 1 { return head(xs); } xs = tail(xs); } 0 }; f(n) + 1 } h([1, 3]) * 10 + h([2])
LOOP_VALUE_EXIT_DEMOS
  [2] let one: Nat = 1; one + loop { break 41 }
  [6] let mut x: Nat = 0; let r = loop { x += 1; let v = if x == 4 { break x * 10 } else { x }; if v == 2 { continue } }; r
  [9] fn f(x: Nat) -> Nat { let mut i: Nat = 0; while (if i == x { return 50 + i } else { i < 3 }) { i += 1; } i } (f(2), f(9))
LOOP_VALUE_EXIT_LAMBDA_CAPPED_DEMOS
  [1] fn f(x: Nat) -> Nat { let mut i: Nat = 0; while (if i == x { return 50 + i } else { i < 10 }) { i += 1; } i } (f(3), f(20))
LOOP_SUGAR_DEMOS
  [10] let mut n: Nat = 2; let mut c: Nat = 0; for _ in 0..=n { n += 1; c += 1; } c * 10 + n
  [12] let mut x: Nat = 10; x += 5; x -= 3; x *= 4; x /= 6; x %= 5; x
LOOP_SUGAR_TM_ONLY_DEMOS
  [0] let mut n: Nat = 0; let mut s: Nat = 0; for x in { n += 1; [1, 2, 3] } { s += x; } s * 10 + n
LAMBDA_UNREAD_HARMLESS_TWINS
  [30] let mut x = 1; x += head([4]); let r: Nat = 42; r
STDLIB_DEMOS
  [1] let lo: Nat = 1; (lo..6).filter(|x| x > 2).map(|x| x * x).sum() == 50
  [9] fn len(xs) -> Nat { 42 } [1, 2].len() == 42
STRUCT_PATTERN_DEMOS
  [2] struct Empty {} fn f(e: Empty) -> Nat { match e { Empty {} => 42 } } f(Empty {})
C_STRUCT_DEMOS
  [2] enum light { RED, AMBER, GREEN, OFF }; nat main() { nat n = 0; for (int c = RED; c <= OFF; c++) { switch (c) { case OFF: continue; default: n += 1; break; case AMBER: case GREEN: n += 4; break; } n += 10; } return n; }
STRING_OP_STRICT_DEMOS
  [0] let n: Nat = 42; n.to_string()
LIFT_DEMOS
  [10] fn go(k: Nat) -> Nat { k + 50 } fn p(n: Nat) -> Nat { fn go(k) { k + n } go(1) } p(2) + go(0)
KNOWN_CLOSURE_TM_ONLY_DEMOS
  [0] fn adder(k: Nat) { |x: Nat| x + k } fn go(a: Nat, f: fn(Nat) -> Nat, b: Nat) -> Nat { f(a) * 2 + b } let mut n: Nat = 1; go({ n = n + 1; n }, adder({ n = n * 5; n }), { n = n + 3; n })
INLINE_TM_ONLY_DEMOS
  [0] fn sq(x: Nat) { x * x } let mut n: Nat = 1; sq({ n = n + 1; n }) * 10 + n
C_EVERYDAY_DEMOS
  [9] bool main() { char c = '\n'; return c - '\t' == 1; }
  [10] bool main() { return "\t\n" "\r" == {'\t', 10, '\r'}; }
  [11] int kind(char c) { switch (c) { case '\t': case '\n': return 1; case '\r': return 2; default: return 3; } } int main() { return kind('\n') * 10 + kind(1); }
  [13] list<int> main() { return append(reverse({1, 2}), {length({4, 5, 6}), sum({3, 4}), strlen("\t\n")}); }
  [14] int length(list<int> xs) { return 7; } int main() { return strlen("\t\n") * 10 + length({1}); }
C_TYPEDEF_STDLIB_DEMOS
  [1] typedef list<char> string; int main() { string s = "\t\n"; return strlen(s); }
  [10] nat main() { return (nat)min(7, 3) * 10 + (nat)max(7, 3); }
  [17] bool main() { return strcat("\t\n", "\r") == "\t\n\r"; }
```

- [ ] **Step 2: Write `rows_too_wide_for_unary_as_int_have_a_twin_it_runs`.** For each entry: the list is in
  `SWEPT` and has that row; the row overflows unary (`run_tm_fitted` with `Unary` gives
  `TmRun::Overflow`); `assert_tm_legs_agree_in` passes on the twin.
- [ ] **Step 3: Run it.** Expected: PASS. Then check that it can fail: put the `Int` row in place of
  `FOR_RANGE_DEMOS[2]`'s twin, see the unary leg refuse it, and restore the file from a copy.
- [ ] **Step 4: Check nothing was missed.** List every row the file asserts overflows unary. Each is in
  `UNARY_TWINS`, or in `CONST_FOLD_DEMOS`, or has a value past 63 as a `Nat` too. Report any other.
- [ ] **Step 5: Commit** as `Check on unary the demo rows that outgrew it as Int`.

### Task 6: `signed` and `rect-move` on every leg

**Files:**
- Test: `EXAMPLE_DEMOS` in `three_way_oracle.rs`, `native_oracle.rs` and `llvm_oracle.rs`

- [ ] **Step 1: Add `"signed"` and `"rect-move"`** to all three copies, in that order, at the end.
- [ ] **Step 2: Run the three test files.** Expected: PASS, with `example_demos_stay_synced_with_every_copy`
  among them. The lists feed sweeps that count programs, so if a count moves, confirm the new program is
  the cause before changing it.
- [ ] **Step 3: Run the slow tier's `every_pass_alone_and_left_out_agrees_on_the_tms`** by name with
  `--release -- --ignored`. Expected: PASS, or a count that moved for the same reason.
- [ ] **Step 4: Commit** as `Run the signed and rect-move examples on every backend`.

### Task 7: `state_cost_probe` measures what the compiler accepts

**Files:**
- Modify: `crates/redextape-core/examples/state_cost_probe.rs` (`part_e` and its comment)

- [ ] **Step 1: Confirm the cause.** Run the probe in release under a memory cap. Expected: a stack overflow in
  section E on `bin_chain`. Find which call overflows; the design says `desugar_mapped`. If it is another,
  stop and report.
- [ ] **Step 2: Replace the fixed sizes with a search** for the largest `n` that is within `MAX_TOKENS`,
  parses without diagnostics and passes `typeck::result_type`, and desugar only that one. The comment
  says why the type checker decides: it refuses the depth that `desugar` does not guard.
- [ ] **Step 3: Run the probe to its end.** Expected: section E prints three rows, `bin_chain` at n=1498, and
  sections G and F follow. If G's `WORST SHIPPED DEMO` differs from what the module doc says it pins, report it.
- [ ] **Step 4: Commit** as `Stop state_cost_probe at programs the compiler accepts`.

### Task 8: PR 2 closeout

- [ ] **Step 1: Append the roadmap entry**, with the count of twins and section E's three rows.
- [ ] **Step 2: Fetch, rebase if needed, and run `scripts/check-all.sh` and `scripts/check-slow.sh`** to log
  files. Expected: both exit 0.
- [ ] **Step 3: Review the whole branch diff** and report the findings to Davey.
- [ ] **Step 4: Stop, with the branch local,** as in task 4. Title: `Check on unary what Int demos outgrew, and fix a probe`.
