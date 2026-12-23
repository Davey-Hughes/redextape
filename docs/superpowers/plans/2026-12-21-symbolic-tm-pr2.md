# Symbolic Turing machine PR 2: the text form, the grammar and the command line

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `redextape emit --lang tm --encoding symbolic` writes a symbolic machine as a `.tm` file that `run`, `fmt`, the language server, the tree-sitter grammar and a simulator written elsewhere can all read, `run --backend tm` takes `--encoding` and `--reg-tapes`, and the CLI's default encoding becomes binary.

**Architecture:** The symbolic text form is a printer and a parser of its own in `tm::symbolic::syntax`, over the machine type #344 added. One front door, `parse_tm_file`, looks for the header line `encoding symbolic` and picks the parser, so the char form's parser is untouched. The CLI's hand-written `EncodingArg` goes, and every list of encodings outside wasm comes from `MachineKind`. The web still offers unary and binary only; PR 3 brings symbolic there.

**Tech Stack:** Rust (`redextape-core`, `-cli`, `-lsp`, `-grammar-check`), clap, tree-sitter 0.25.10, proptest, cargo-nextest.

**Spec:** [2026-12-18-symbolic-tm-design.md](../specs/2026-12-18-symbolic-tm-design.md) (§Tapes, §Choosing it, §Text form, §Reductions, §Checking, §Docs).

## Global Constraints

- Branch `symbolic-tm-pr2`, cut from `main` at `a4bca3c7` (#344).
- Clippy runs with `-D warnings` and denies `unwrap_used`, `expect_used`, `panic`, `todo` and `unimplemented` in library code. Never pass `--no-verify`; code lands in the commit that adds its first caller.
- Comments say why (`scripts/check-comments.mjs`); source cites symbols, never `file:line`. "redextape" is lowercase in prose.
- A `.tm` file without `encoding symbolic` parses, prints and runs exactly as today. No char machine or char step golden changes.
- `EncodingKind::ALL` still lists exactly unary and binary, and wasm's `encodings()` still returns those two. Nothing under `web/src` changes.
- Arithmetic stays `trace::eval_bin`; the parser and printer never evaluate.
- Every match on `MachineKind`, `TapeRole`, `Expr`, `BinOp` and `SymbolicRun` is exhaustive, with no wildcard arm.
- One heavy run at a time: every build, test and committing hook runs under this machine's lock and a 20G memory cap. The controller's briefs carry the command.

## Review Focus

1. **Hostile text.** A guard with 100,000 open parentheses, a literal past `u64::MAX`, 65 tapes. Expected: one diagnostic on the line, no stack overflow, no panic. Pinned in Task 1.
2. **A half-edited file in an editor.** Char rules under `encoding symbolic`, symbolic rules under `encoding binary`, the `encoding` line half typed. Expected: diagnostics on the lines that are wrong, and go-to-definition still works. Pinned in Task 2.
3. **Comments and CRLF through `fmt`.** Expected: a comment against every symbolic line kind survives, and formatting twice changes nothing. Pinned in Task 2.
4. **A setting in `redextape.toml` meeting a typed flag.** `emit.field-width = 8` with `--encoding symbolic` typed must work (the key is ignored); `emit.encoding = "symbolic"` with `--field-width 8` typed must be refused and say where the encoding came from. Pinned in Task 5.
5. **A hand-written symbolic file whose `rr` cell ends blank.** Expected: exit 1, the tapes contradict the header's type, never a silent `0`. Pinned in Task 6.

## The format

This section is normative: the parser, the printer, the grammar and the module doc of `tm/symbolic/syntax.rs` all follow it. It keeps the spec's approved sketch and fills what the sketch left open; **the additions are marked ✚**.

`1 + 2` as built, printed whole (probed on `a4bca3c7`):

```
version 3
encoding symbolic
reg-tapes 3
arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked
result Int
tapes rr r0 r1 pairs boxes work stack heap box
start pc0

state pc0:
  -> r0 := 1, goto pc1
state pc1:
  -> r1 := 2, goto pc2
state pc2:
  -> rr := r0 +i r1, goto pc3
  -> goto overflow
state pc3:
  -> goto halt
state halt: accept
state overflow:
```

**Header.** Each line appears once, in any order, before the first `state`; all are required. The printer writes them in this order.

| Line | Meaning |
|---|---|
| `version 3` ✚ | `SYMBOLIC_HEADER_VERSION`. A version of its own, as a reduced file's is, because `tapes` and the rules mean something else |
| `encoding symbolic` | what `parse_tm_file` looks for |
| `reg-tapes N` | the number of register tapes, the shared one included; must match the `tapes` line |
| `arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked` ✚ | fixed text, the constant `ARITHMETIC`; any other text is an error |
| `result TYPE` | as in the char form, followed by its `enum` and `struct` lines |
| `tapes NAME…` | every tape in order: `rr`, `r0`, `a0`, `pairs`, `boxes`, `work`, `stack`, `heap`, `box`, and ✚ `shared(r4 r7 a0)`, which lists its registers in cell order |
| `start NAME` ✚ | as in the char form |

**Rules.** `[if COND [and COND]…] -> [ITEM,]… goto NAME`

- `COND` is a test or the guard: `stack == _`, `box == #`, ✚ `stack is number`, or an expression, which holds when it is a nonzero number. Tests print before the guard, and a rule has at most one guard.
- `ITEM` is a write, `r0 := EXPR` or `stack := _`, or a move, `move heap R` (`L` or `R` only). Writes print before moves; the parser takes either order.
- `EXPR` is `OPERAND [OP OPERAND]`. `OPERAND` is a tape name, a number, ✚ `n2i(EXPR)`, ✚ `i2n(EXPR)` or `(EXPR)`. There is no precedence: an operand that is itself an operation is always in parentheses.
- Operators: `+ - * / % == != < <= > >=` on naturals, and ✚ `+i -i *i /i %i <i <=i >i >=i` on signed numbers, as rxm writes `add` and `iadd`. Over the 37 programs probed below, optimized, the signed ones are 41 of 1,805 operators (2026-12-21), so the common ones stay plain.
- Words are separated by whitespace; `(`, `)` and `,` also separate. `;` starts a comment, as in the char form.

**One spelling each** ✚, so that printing then parsing gives back the same machine. The lowering emits only these, and `Machine::validate` refuses the others:

- A literal from 0 up is `Expr::Lit` and prints `3`; `Expr::IntLit` is negative and prints `-3`. `LiInt` of 0 or more lowers to `Lit`.
- Equality of words is the same signed or not, so `IEq` and `INe` lower to `Eq` and `Ne`.

**What a reader must know**, which the module doc of `syntax.rs` states in full, since Task 4's reader is written from it alone:

- A number cell holds a 64-bit word. A plain operator reads words as naturals: `+` and `*` stop at 2⁶⁴−1, `-` stops at 0. A signed operator reads them as two's complement; `/i` and `%i` truncate toward zero. A comparison gives 1 or 0.
- An expression has **no value** when it reads a blank or `#`, divides by 0, leaves the signed 64-bit range, or converts out of range (`n2i` over 2⁶³−1, `i2n` below 0).
- A rule fires when every test holds, its guard is a nonzero number and **every write has a value**. The first such rule in the state wins. It reads every cell, then writes, then moves.
- A state with no rule that fires halts, and so does an accept state. A halt in a non-accept state named `overflow` means a signed result left the range, and there is no answer. A fault spins in place until the reader's step cap.
- Tapes are two-way infinite with heads on cell 0. A register tape, `pairs`, `boxes` and `work` start as one cell `0`; `shared` starts with a `0` for each register; `box` starts with `#` in cell 0; `stack` and `heap` start blank.
- The answer is `rr`'s cell: cell 0 of its tape, or its place in `shared`. HEAP's pair `p` is cells `2(p−1)` and `2(p−1)+1`, head then tail, and 0 is `nil`. The doc says how each `result` type reads: `Nat`, `Int` (two's complement), `Bool`, `Unit`, `Char`, `String`, `List`, tuples and declared types.

## Verified fixtures

Probed on `a4bca3c7`, default caps, as built. A fixture invented instead of taken from here is a finding.

| Source | Symbolic, `auto` / 2 tapes | Unary | Binary |
|---|---|---|---|
| `1 + 2` | word 3, 4 / 6 steps | runs | runs |
| `3 - 5` | word −2, 4 / 6 steps | runs | runs |
| `let a: Nat = 18446744073709551615; a + 1` | 18446744073709551615, 5 / 11 steps | overflows | **overflows** |
| `9223372036854775807 + 1` | `Overflow` | overflows | overflows |
| `10 / 0` | `HitCap` | `HitCap` | `HitCap` |
| `fn add1(x) { x + 1 } [3, 1, 2, 5, 4].map(add1)` | `[4, 2, 3, 6, 5]`, 738 / 2,220 steps | runs | runs |
| `[1, 2].map(\|x\| x - 3)` | `[-2, -1]`, 280 / 860 steps | runs | runs |
| `fn fib(n) { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } } fib(10)` | 55, 6,814 / 22,107 steps | — | — |
| `let mut n = 300; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc` | 300, 4,209 / 20,125 steps | overflows | runs |
| `\|x\| x + 1` | word 1, one pair, 5 / 7 steps | runs | runs |

A throwaway printer in this format and a throwaway grammar parsed all 222 machines of those examples (33 web examples and 4 others, `O0` and `O2`, at `auto`, 1 and 3 register tapes) with no error node. Both are references, not the implementation, and neither is in the repository.

---

### Task 1: The symbolic text form

**Files:**
- Create: `crates/redextape-core/src/tm/symbolic/syntax.rs`, `crates/redextape-core/tests/symbolic_text.rs`, `crates/redextape-core/tests/symbolic_text_proptest.rs`
- Modify: `tm/symbolic.rs` (module, exports), `tm/symbolic/machine.rs` (`validate`), `tm/symbolic/lower.rs` (one spelling each), `tm/comments.rs` (`TmDirective::RegTapes`, `::Arithmetic`), `tm/header.rs` (the `result` and declaration lines, shared), `tm/rxm_syntax.rs` (`parse_reg` becomes `pub(crate)`)
- Add: this plan

**Interfaces:**
- Consumes: `tm::symbolic::{Machine, State, Rule, Expr, Pat, Write, TapeRole}`, `CommentWriter`, `split_trailing`, `push_span`, `NameIndex`.
- Produces, `pub` in `tm::symbolic`:
  - `const SYMBOLIC_HEADER_VERSION: u32 = 3`, `const ARITHMETIC: &str`, `const MAX_EXPR_DEPTH: usize = 64`
  - `struct SymbolicDocument { machine: Option<Machine>, result: Option<Ty>, comments: Vec<AnchoredComment<TmAnchor>>, diagnostics: Vec<Diagnostic> }`, `machine` and `result` both `None` exactly when a diagnostic is an error
  - `fn print_symbolic(m: &Machine, result: &Ty) -> String` and `fn print_symbolic_mapped(m: &Machine, result: &Ty) -> (String, Classified)`
  - `fn print_symbolic_doc(d: &SymbolicDocument) -> Option<String>`
  - `fn parse_symbolic_nav(src: &str) -> (SymbolicDocument, NameIndex)`
  - `fn Machine::reg_tapes(&self) -> usize`

Token classes: keywords (`if and is number move goto n2i i2n`, the header keys, `start state accept`) `Keyword`; tape names `Register`; numbers `Nat`; `_` and `#` `TapeSymbol`; `:=` and every operator, the `==` of a test included, `Operator`; `L`/`R` `Move`; `symbolic` and the arithmetic text (one span) `Ident`; `-> , : ( )` `Punct`; a state's name `Label` where defined and `StateName` where named.

`validate` also reports, each in one message: a tape name used twice, a register on two tapes, a `Shared` with no registers, a state name that is empty, repeated or holds whitespace or `; * : [ ]`, an accept state with rules, a move of `S`, an `IntLit` of 0 or more, `IEq` or `INe`, and an expression nested deeper than `MAX_EXPR_DEPTH`.

The parser keeps the char parser's wording where the mistake is the same (duplicate state, unknown goto target, rule outside any state, rule after an accept state, a directive after the first `state`). Its own:
- `` a symbolic machine's file is `version 3` ``, `` incomplete header: missing … `` (names in print order)
- `` `reg-tapes 4` does not match the `tapes` line, which has 5 register tapes ``, `` `rr` is on no tape ``, `` unknown tape `x` ``
- `` unsupported arithmetic (this build reads `nat 64-bit saturating, …`) ``
- `` `width` has no meaning for a symbolic machine ``, and the same for `slots`, `tape`, `reduced` and `steps`
- `` an expression nests deeper than 64 ``, `` `99999999999999999999` does not fit 64 bits ``

After a parse with no error it runs `validate` and reports anything it finds, so a file can never hold a machine that is not a Turing machine.

- [ ] **Step 1: Write the failing tests.** In `symbolic_text.rs`:
  - `one_plus_two_prints_as_documented`: the listing in §The format, byte for byte, from `1 + 2` as built.
  - `every_example_machine_round_trips`: each `web/src/examples` program that lowers, `O0` and `O2`, at `Auto`, `Count(1)` and `Count(3)`: the parse gives the same `Machine` and `Ty`, no diagnostics, and an empty `validate`. Assert at least 200 machines were compared.
  - `each_refusal_names_its_line`: one file per message above and per new `validate` rule a file can break; one error each, with its span on the offending line.
  - `hostile_text_is_refused`: the three inputs of Review Focus 1.
  - `header_lines_take_any_order`, and `moves_and_writes_take_any_order` (parses equal to the canonical order).
  - `every_non_blank_byte_has_a_class`, on the machine `every_form` below.
- [ ] **Step 2:** In `symbolic_text_proptest.rs`, `print_then_parse_is_the_same_machine`, modelled on `tm_header_proptest.rs`. Generate valid machines: any subset of tape roles holding `rr`, registers split between own tapes and `shared`, 1–4 states, 0–3 rules, 0–2 tests with an optional guard, distinct written and moved tapes, expressions to depth 4 over every operator with one spelling, `Lit` over all of `u64`, `IntLit` over the negative `i64`s. Assert `validate()` is empty first, so the generator cannot drift out of the valid set.
- [ ] **Step 3:** Add `every_form() -> Machine` to `tm/symbolic/syntax.rs` as a `#[doc(hidden)] pub fn`: a hand-built valid machine using every operator, both conversions, all three tests, a rule with two tests and a guard, a nested expression and a shared tape. Task 3's differential uses it too, because the lowering never emits some of these.
- [ ] **Step 4: Run them to see them fail.** `cargo nextest run -p redextape-core --test symbolic_text --test symbolic_text_proptest`. Expected: does not compile.
- [ ] **Step 5: Implement.** The parser is one loop over lines, as `parse_tm_nav` is, with a small word splitter for rule lines; the expression parser counts depth and stops at `MAX_EXPR_DEPTH`. Factor `HeaderParts`' `result`, `enum` and `struct` handling so both parsers call it rather than copying it. Write the module doc from §The format, "What a reader must know" in full.
- [ ] **Step 6: Make the lowering emit one spelling** (`LiInt` ≥ 0 to `Lit`, `IEq`/`INe` to `Eq`/`Ne`). A test that compares a non-negative cell's tag with rxm's is adapted to compare words, with the reason in its comment. Step goldens do not move; if one does, stop and report it.
- [ ] **Step 7: Run the tests to see them pass,** with `--test symbolic_tm --test three_way_oracle --lib symbolic` too. Then sabotage, each restored from a saved copy and checked with `cmp`: print `IAdd` as `+` (red: the round trips); drop the parentheses of a nested operand (red: the proptest); drop the depth check (red: `hostile_text_is_refused`; run it under a small `ulimit -s`); accept a `reg-tapes` that does not match (red: `each_refusal_names_its_line`).
- [ ] **Step 8: Commit** "Add the symbolic machine's text form".

### Task 2: One front door for `.tm` text, hover and formatting

**Files:**
- Create: `crates/redextape-core/src/tm/file.rs`
- Modify: `tm.rs` (exports), `tm/header.rs` (the unknown-encoding message), `crates/redextape-core/src/hover.rs` (`tm`), `crates/redextape-lsp/src/language.rs` (`diagnostics_with`, `format`, `nav`), `crates/redextape-cli/src/fmt.rs`, `crates/redextape-cli/src/form.rs` (`sniff`)
- Test: `tm/file.rs` unit tests, `hover.rs` tests, `crates/redextape-lsp/tests/protocol.rs`, `crates/redextape-cli/tests/cmd/fmt_symbolic.*`

**Interfaces:**
- Consumes: Task 1's `SymbolicDocument`, `parse_symbolic_nav`, `print_symbolic_doc`.
- Produces, `pub` in `tm`:
  - `enum TmFile { Char(TmDocument), Symbolic(SymbolicDocument) }` with `fn diagnostics(&self) -> &[Diagnostic]`, `fn has_machine(&self) -> bool`, `fn print(&self) -> Option<String>`
  - `fn parse_tm_file(src: &str) -> TmFile` and `fn parse_tm_file_nav(src: &str) -> (TmFile, NameIndex)`
  - `symbolic::rule_at(src: &str, offset: usize) -> Option<(Span, SymbolicRuleFacts)>`, `struct SymbolicRuleFacts { when: Vec<String>, writes: Vec<String>, moves: Vec<(String, Move)>, goto: String }`

A file is symbolic when its first `encoding` line before any `state` line says `symbolic`, its comment stripped. Everything else goes to `parse_tm_nav`, unchanged. `parse_tm_full` stays the char form's parser; its message for an unknown name lists `MachineKind`'s names, and handed a symbolic file directly it says `` `encoding symbolic` belongs to a symbolic machine's file: write `encoding symbolic` as the file's only `encoding` line, above the states ``.

Hover on a symbolic rule: title `rule → pc7`, then the lines that apply of `` when `r1 == 0` `` (or `always`), `` writes `rr := r0 + r1` ``, `` moves `stack` left ``, `` then goes to `pc7` ``. Several conditions or writes join with `, `. A state's rule count works on both forms.

- [ ] **Step 1: Write the failing tests.**
  - `tm/file.rs`: `the_encoding_line_picks_the_form` (a commented line, an `encoding symbolic` after the first `state`, a header-less file, and `encoding symbolic ; note`), and `a_mixed_file_reports_the_wrong_lines` with the three inputs of Review Focus 2, asserting the spans and that the `NameIndex` still resolves a `goto`.
  - `hover.rs`: a guarded rule, an unguarded rule with a write and a move, and a state's rule count, on the `sum(3)` text.
  - `protocol.rs`: diagnostics, formatting, hover, definition and outline for one symbolic document.
  - `fmt_symbolic`: a CRLF file with a comment on its own line above, and trailing, every line kind; the output keeps each comment, and formatting it again changes nothing.
- [ ] **Step 2: Run them to see them fail.** `cargo nextest run -p redextape-core --lib -E 'test(file) + test(hover)'` and `cargo nextest run -p redextape-lsp -p redextape-cli`.
- [ ] **Step 3: Implement,** moving each listed caller of `parse_tm_full` and `print_tm_doc` to `TmFile`. `run.rs` moves in Task 6; until then a symbolic file there gets the message above.
- [ ] **Step 4: Run them to see them pass.** Sabotage: look for `encoding symbolic` anywhere in the file (red: `the_encoding_line_picks_the_form`); drop the `Arithmetic` anchor (red: `fmt_symbolic`).
- [ ] **Step 5: Commit** "Read, format and hover symbolic .tm files".

### Task 3: The grammar

**Files:**
- Modify: `grammars/tree-sitter-redextape-tm/` (`grammar.js`, `queries/highlights.scm`, generated `src/`, the `.wasm`, `README.md`), `grammars/wasm-manifest.json`, `grammars/capture-golden.json`
- Create: `grammars/tree-sitter-redextape-tm/test/corpus/symbolic.txt`
- Modify: `crates/redextape-core/src/capture_map.rs`, `crates/redextape-grammar-check/src/tm.rs`, `crates/redextape-grammar-check/tests/{tm,golden}.rs`, `crates/redextape-wasm/src/lib.rs` (the row count), `web/tests/node/colour.test.ts` (`TM_ROWS`), `plugin/redextape.lua` (the content sniff), `scripts/check-doc-figures.sh` if a row's pattern moves

**Interfaces:**
- Consumes: `print_symbolic_mapped`, `every_form`.
- Produces: `HEADERED_CORPUS: &[(&str, MachineKind)]`, `printed_machine_with_header(src: &str, kind: MachineKind)`, and `SHARED_CORPUS: &[(&str, usize)]`, programs printed at a register tape count that forces `shared(…)`.

What the probe settled, so nobody rediscovers it:
- A tape name needs `token(prec(1, …))`, or `identifier` swallows `r1,` whole. `shared` is a token of its own, aliased to `tape_name`, or `shared(` never opens a list.
- `stack == _` and `stack == 1` part after the `==`, so `cell_test` and `_operand` need a declared conflict.
- One existing case changes: "a half-typed function type takes the next line's first word as a declared type's name" gains an `(identifier)` inside its `(ERROR)`. It is error recovery on text the parser refuses; update its tree and say so in the commit.
- `parser.c` grows from 137,825 bytes to about 212,000.

New captures: `@operator` to `Operator` and `@variable.builtin` to `Register` (the name rxm's grammar uses), so the TM table goes from 13 rows to 15. That moves the counts test in `capture_map.rs` and its name, the wasm crate's `("redextape_tm", 13)`, `TM_ROWS`, and the golden witness test that lets only source languages produce `Operator`. The doc line saying TM emits no `Operator` goes.

- [ ] **Step 1: Write the failing tests:** symbolic entries in `HEADERED_CORPUS` for each program it already lists, `SHARED_CORPUS` with the `map(add1)` and `fib(10)` fixtures at 2 tapes, `every_form` through `compare_printed`, and a symbolic golden fixture. The counts in `tests/tm.rs` are re-derived per form, not bumped: the char files keep their 11 generated comments and the symbolic ones have none.
- [ ] **Step 2: Run them to see them fail.** `cargo nextest run -p redextape-grammar-check`. Expected: ERROR nodes on the symbolic files.
- [ ] **Step 3: Implement the grammar and queries.** `symbolic.txt` covers the full header with `shared(…)`, each condition, each item, nested expressions, state names spelled like tapes and keywords (`state r1:`, `goto shared`, `state if:`), and one accept-more case. `scripts/install-treesitter-ci.sh .tools` installs the pinned CLI in the worktree.
- [ ] **Step 4: Regenerate and check.** In the grammar's directory, `../../.tools/tree-sitter generate && ../../.tools/tree-sitter test`; from the root, `scripts/check-grammar-wasm.sh --rebuild` (needs docker) and `REDEXTAPE_WRITE_GOLDEN=1 cargo test -p redextape-grammar-check --test golden`. Then `cargo nextest run -p redextape-grammar-check -p redextape-core --lib`, `pnpm exec vitest run --project node tests/node/colour.test.ts` in `web/`, and `scripts/check-lua.sh`. Read the golden's diff: only TM entries move.
- [ ] **Step 5: Update the grammar README:** the one-page form gains the symbolic lines, the emitted classes, the refusals list ("an encoding name other than…"), the accept-more list and the measured figures. Run `scripts/check-doc-figures.sh` and `scripts/check-shared-docs.sh`.
- [ ] **Step 6: Commit** "Teach the tm grammar the symbolic form". Stage everything under `grammars/` first; the gate fails on an unstaged file there.

### Task 4: A foreign reader for the symbolic form

**This task goes to a fresh implementer who has not seen Tasks 1–3 and does not open them.** Its brief holds the module doc of `tm/symbolic/syntax.rs` as text, the fixtures below and this task, and says not to read anything else under `tm/symbolic/`, `hover.rs` or the grammar. That is what makes the test evidence that the documentation is enough (spec §Checking).

**Files:**
- Create: `crates/redextape-core/tests/tm_symbolic_foreign_reader.rs`

**Interfaces:**
- Consumes: only `analyze_in`, `lower_program_with`, `lower_with`, `resolve_reg_tapes` and `print_symbolic`, in one helper, `fn emitted(src: &str, tapes: RegTapes) -> String`. From there the file works on text.
- Produces: nothing other tasks use.

- [ ] **Step 1: Write the reader:** its own parser, simulator and decoder for `Nat`, `Int`, `Bool` and `List`, with a step cap of 1,000,000. Its module doc says what it was written from.
- [ ] **Step 2: Write the tests,** each at `Auto` and at 2 register tapes: `1 + 2` is 3; `3 - 5` is −2; `2 < 3` is true; the `Nat` maximum plus 1 stays at the maximum; `map(add1)` gives `[4, 2, 3, 6, 5]`; `[1, 2].map(|x| x - 3)` gives `[-2, -1]`; `fib(10)` is 55; `9223372036854775807 + 1` halts in `overflow`; `10 / 0` reaches the cap.
- [ ] **Step 3: Run them.** `cargo nextest run -p redextape-core --test tm_symbolic_foreign_reader`. **A question the documentation did not answer is this task's main finding.** The implementer reports it and stops at that point; the controller has the module doc fixed (Task 1's implementer), and the reader continues from the new text. The report lists every such gap.
- [ ] **Step 4: Sabotage the reader's own simulator:** apply writes before all reads (red: at least `fib(10)`), and let a rule fire when a write has no value (red: the `overflow` case).
- [ ] **Step 5: Commit** "Read symbolic .tm files with a foreign simulator", with any doc fix it caused.

### Task 5: `emit --encoding symbolic` and `--reg-tapes`

**Files:**
- Modify: `crates/redextape-core/src/tm/header.rs` (`MachineKind`), `tm/symbolic.rs`, `tm/symbolic/lower.rs`, `tm/reduction.rs`, `crates/redextape-core/src/flags.rs`
- Modify: `crates/redextape-cli/src/{cli,config,emit,flags_agreement,main}.rs`
- Test: `crates/redextape-cli/tests/cmd/`, `tests/config_cli.rs`, `tests/roundtrip.rs`, `crates/redextape-core/tests/symbolic_tm.rs`

**Interfaces:**
- Produces in core:
  - `MachineKind::NAMES: &'static [&'static str]`, generated with `ALL`; `MachineKind` and `RegTapes` derive `PartialOrd, Ord, Hash`
  - `fn RegTapes::parse(s: &str) -> Option<RegTapes>`: `auto`, or 1 to `MAX_REG_TAPES`
  - `fn resolve_reg_tapes(prog: &Program, config: OptConfig, ask: RegTapes) -> Result<usize, RegTapesError>`: the final review's m5, so a later `auto` heuristic sees the other compile flags (spec §Tapes)
  - `fn symbolic::lower_for(prog: &Program, config: OptConfig, ask: RegTapes) -> Result<Option<Lowering>, RegTapesError>`, which `run_symbolic_program_with` and `emit` both call
  - `fn reduction::check_reducible(kind: MachineKind) -> Result<EncodingKind, NotReducible>`. The reductions, `encode_guest` and the counter compiler take a char `Machine`, so a symbolic one cannot reach them by type; this is where a caller holding only a kind gets the refusal, and where a symbolic one-way or single-tape version would branch.
  - `ViewFlags { encoding: Option<MachineKind>, reg_tapes: Option<RegTapes>, .. }`, a `--reg-tapes` row in `FLAGS` for the tm view, and `FlagError::NotWithEncoding { flag: &'static str, encoding: Option<MachineKind> }`
- Produces in the CLI: `EncodingArg` is gone. `emit::Options` and `Defaults` hold `MachineKind` and `RegTapes`; `emit::DEFAULT_ENCODING: MachineKind` is `Unary` until Task 7. `--encoding` parses through `MachineKind::ALL`, its per-value help from an exhaustive match. `emit.encoding` reads any of `NAMES`; `emit.reg-tapes` is 0 for `auto`, as `emit.field-width` is, or 1 to 58.

`emit --encoding symbolic` lowers and prints. It does not run the machine first: there is no width to fit, and `--lang rxm` does not run its program either. So a program that never halts is written with no note. A type too deep to decode is refused as for the char machines.

Refusals, all exit 2 and before the input is read. A typed flag is checked against the encoding in effect, typed or configured; a configured key that does not apply is ignored:

| Typed | Message |
|---|---|
| `--reg-tapes` with `--lang` other than `tm` | `` error: `--reg-tapes` applies to `--lang tm` only `` |
| `--reg-tapes`, encoding not symbolic | `` error: `--reg-tapes` applies to `--encoding symbolic` only `` |
| `--field-width`, encoding symbolic | `` error: `--field-width` does not apply to the symbolic machine, whose cells hold whole numbers `` |
| `--reduce`, encoding symbolic | `` error: `--reduce` does not apply to the symbolic machine: a reduction needs cells that are single characters `` |

When the encoding came from the config file, each adds the line `` the encoding is the config file's `emit.encoding` ``. Past the state ceiling: `` error: this program lowers to more than 1000000 TM states ``, and with an explicit count, `` fewer register tapes make more states: raise `--reg-tapes`, or drop it ``.

- [ ] **Step 1: Write the failing tests.** `cmd` cases `emit_symbolic` (`1 + 2`, golden equal to §The format), `emit_symbolic_reg_tapes` (`--reg-tapes 2`, whose `tapes` line has `shared(`), one per refusal above, and `emit_reg_tapes_out_of_range` (0 and 59). In `config_cli.rs`, both halves of Review Focus 4, and `reg-tapes = 59` refused naming `emit.reg-tapes`. In `flags_agreement.rs`, `VOCAB` gains `--encoding symbolic`, `--reg-tapes 3`, `--reg-tapes auto`, `--reg-tapes 0` and `--reg-tapes 59`; `Answer` gains the count; the two totals are recounted. In `symbolic_tm.rs`, `lower_for` equals `lower_with` at the resolved count and frame mode.
- [ ] **Step 2: Run them to see them fail.** `cargo nextest run -p redextape-cli -p redextape-core --lib --test cli --test config_cli --test symbolic_tm`.
- [ ] **Step 3: Implement.** `parse_line` refuses `--reg-tapes` unless the same line says `--encoding symbolic`, and `--field-width` when it does. The longest-line test keeps its doubling margin: symbolic with `--reg-tapes auto` is no longer than binary with `--field-width auto`, and no valid line has both. `parse_line` has no caller in wasm, so nothing reaches the web; a caller there must turn a kind with no `encoding()` into a refusal until PR 3.
- [ ] **Step 4: Run them to see them pass.** Regenerate goldens with `SNAPSHOTS=overwrite cargo test -p redextape-cli --test cli`, then read the diff: only `emit_help` and the new cases. Sabotage: check `--field-width` against the typed encoding only (red: Review Focus 4's config half); let `parse_line` take `--reg-tapes` alone (red: `flags_agreement`).
- [ ] **Step 5: Commit** "Add emit --encoding symbolic and --reg-tapes".

### Task 6: Running it: `run --backend tm` and symbolic files

**Files:**
- Modify: `crates/redextape-cli/src/{cli,main,run}.rs`, `crates/redextape-core/src/tm/symbolic.rs`, `tm/rxm.rs` (one decoder entry), `crates/redextape-core/tests/three_way_oracle.rs`
- Test: `crates/redextape-cli/tests/cmd/`, `tests/roundtrip.rs`, `run.rs` unit tests

**Interfaces:**
- Consumes: `TmFile`, `lower_for`, `DEFAULT_ENCODING`, Task 5's flag parsers.
- Produces:
  - `fn symbolic::value_of_run(m: &Machine, result: &Ty, end: &Final) -> Result<Value, RunFailure>`: `HitCap`, then `Overflow`, then rxm's `decode_word_ty` with `Functions::Closure` and no tags, as `decode_tape_ty_file_reason` reads a char tape. A blank or `#` in `rr` is `Decode(Mismatch)`.
  - `struct run::MachineRequest { encoding: Option<MachineKind>, reg_tapes: Option<RegTapes> }`, a parameter of `run::run`

`run` does not read `[emit]`, as today: with no flag it uses `DEFAULT_ENCODING`. Refusals follow `--optimize`'s: `` error: `--encoding` applies to `--backend tm` only ``, `` … does not apply to a `.tm` file, which is already a machine `` and its `.rxm` twin, the same for `--reg-tapes`, and `` error: `--reg-tapes` applies to `--encoding symbolic` only ``.

| Outcome | Exit | Message |
|---|---|---|
| symbolic `Overflow` | 1 | `` error: integer overflow: a signed number left the 64-bit range ``. Exit 1, not 2: every backend faults here, so it is the program's |
| the same, in a `.tm` file | 1 | `` error: `p.tm`'s machine halted in its `overflow` state: a signed number left the 64-bit range `` |
| `HitCap`, `LowerError`, undecodable | as today | as today |
| unary `Overflow` | 2 | today's first line, then `` the program may be fine; `--encoding binary` packs a far larger value into the same field `` |
| binary `Overflow` | 2 | today's first line, then `` the program may be fine; `--encoding symbolic` keeps whole numbers in its cells, so it has no field to outgrow `` |

`emit`'s auto-fit overflow remedy for binary becomes the same symbolic sentence; today's names `redextape run` without `--lang tm`, a flag `run` does not have.

- [ ] **Step 1: Write the failing tests.** `cmd` cases: `run_symbolic` (`fib(10)`), `run_symbolic_reg_tapes`, `run_symbolic_overflow`, `run_symbolic_file` and `run_symbolic_file_overflow`, `run_binary_overflow` (the `Nat` maximum fixture), and one per refusal. Unit tests in `symbolic.rs` for `value_of_run`, including Review Focus 5 and a function result. In `roundtrip.rs`, the loops that name both encodings walk `MachineKind::ALL`; the reductions' stay two-kind, with the reason.
- [ ] **Step 2: Run them to see them fail.** `cargo nextest run -p redextape-cli`.
- [ ] **Step 3: Implement.** `run_tm_backend` branches once, on `MachineKind::encoding()`: `Some` keeps today's path with that kind and its decoder, `None` goes to `run_symbolic_program_with` and `decode_rxm_ty_opaque`. Correct the docs that say this path "lowers under `Unary`".
- [ ] **Step 4: Give rxm's integer overflow its own bucket** in `optimized_agrees_on_every_demo_list`, PR 1's open item: a `Fault` whose reason is `ArithFault::Overflow` is wanted as `Came::Overflow` on symbolic, and every other fault stays `Came::Capped`. No swept program overflows today, so prove the arm with a temporary `9223372036854775807 + 1` in one swept list, then remove it.
- [ ] **Step 5: Run the tests to see them pass.** Sabotage: decode a halt in `overflow` (red: both overflow cases); read a blank `rr` as 0 (red: Review Focus 5).
- [ ] **Step 6: Commit** "Run symbolic machines from the command line".

### Task 7: Binary as the CLI's default

**Files:**
- Modify: `crates/redextape-cli/src/{cli,config,emit,run}.rs`, `crates/redextape-cli/README.md`
- Test: `crates/redextape-cli/tests/`

- [ ] **Step 1: Write the failing tests:** `the_default_encoding_is_binary`, where `emit --lang tm` with no flag and no config equals `--encoding binary` byte for byte and differs from `--encoding unary`, and `run_backend_tm_defaults_to_binary`, where the count to 300 prints `300`.
- [ ] **Step 2: Run them to see them fail.** Expected: unary's text, and unary's overflow.
- [ ] **Step 3: Set `DEFAULT_ENCODING` to `Binary`** and correct the help and doc comments that say unary is the default.
- [ ] **Step 4: Keep every unary test testing unary.** Add `--encoding unary` to `emit_tm` (its golden then does not change), `emit_overflow`, `run_tm_overflow` and `run_ml_currying_overflow_no_hint`; to the unary halves in `roundtrip.rs` that pass a bare `--lang tm`; and to the unit tests in `emit.rs` and `run.rs` that need a unary overflow. `a_configured_encoding_applies_to_a_tm_emit` and the config round-trip test configure `unary`, since `binary` would now equal the default. List every test that changed and why in the report.
- [ ] **Step 5: Run the crate's whole suite, the slow tier included.** `cargo nextest run -p redextape-cli`, then `scripts/check-slow.sh` for the reduced round trips. A test that now passes under a different encoding than its name says is a finding.
- [ ] **Step 6: Update `crates/redextape-cli/README.md`:** `run`'s encoding paragraph, `emit`'s flag table (`unary|binary|symbolic`, `--reg-tapes N|auto`), `emit` not running a symbolic machine, the `[emit]` block, "A value doesn't fit the tape" with a transcript that was run, and "Compiled files" (the symbolic header, exit 1 on its `overflow`).
- [ ] **Step 7: Commit** "Make binary the CLI's default encoding".

### Task 8: Remaining lists, docs, the gate and the review

**Files:**
- Modify: `crates/redextape-wasm/src/session.rs` (reasons only), test comments that say the symbolic machine has no text form (`tests/tm_header.rs`, `tests/records.rs`, `grammar-check/src/tm.rs`), `docs/architecture.md`, `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`

- [ ] **Step 1: Finish spec §Checking's lists.** `tm_header.rs`'s three loops gain a symbolic counterpart or point at `symbolic_text.rs`; `tm_width_equivalence.rs` and `reduced_tm_file.rs` keep their stated reasons. Each two-kind list in `session.rs`'s tests gets one line saying the web takes the symbolic machine in PR 3. Then `rg -n "no text form|unary or binary|both encodings|two encodings" crates docs grammars` and settle every hit outside dated files.
- [ ] **Step 2: Update `docs/architecture.md`:** the text-form paragraph (both forms, `parse_tm_file`), the symbolic section ("Nothing outside the core crate… runs the machine so far"), the flags paragraph, "How the backends are checked" (the new foreign reader has a parser of its own), and "Not built yet", which keeps only the web part.
- [ ] **Step 3: Rebase onto `origin/main`** and settle §Coordination's overlaps. Compare commit messages before and after.
- [ ] **Step 4: Append the roadmap entry,** shaped like #344's: what a person sees, what it measured, decisions (§The format's ✚ items among them), the sabotages, what it did not close.
- [ ] **Step 5: Run the gate** with its output in a log file: `scripts/check-all.sh`, `scripts/check-slow.sh`, and CI's extra scans and coverage floor from `docs/development.md`.
- [ ] **Step 6: Full branch review** of `origin/main..HEAD` by a fresh reviewer; fix its findings before the PR. Tell Davey what it found, then ask to push and open the PR.

## Coordination

- **View compile flags PR 2** (`view-compile-flags-pr2`, ready to push on 2026-12-21) derives `Hash` and `Ord` on the flag types and adds `ViewFlags::leg_key` and `tm_key(…, EncodingKind, …)`. Whichever lands second makes `tm_key` take `MachineKind` and the register tape count, and makes the wasm caller refuse a kind with no `encoding()`.
- **Signed ints PR 6** and the CI coverage PR touch docs, examples and scripts. Expect conflicts only in `architecture.md` and the roadmap.
- **PR 3** takes from this one: `print_symbolic_mapped` and `SymbolicRuleFacts` for rule text, `lower_for`, and `parse_line`'s symbolic answer. When the web's default becomes symbolic, `parse_line`'s rule that `--reg-tapes` needs `--encoding symbolic` on the same line has to follow that default.

## Left to the builder

- How `syntax.rs` splits if it grows past what reads well in one file; the parser and the printer are the natural halves.
- The helper names inside the parser, and whether `every_form` is built by hand or from text.
- Which existing `cmd` cases a new one can extend instead of standing alone.
