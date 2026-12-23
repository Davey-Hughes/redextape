# Formatters PR 1: rxC's Own Tree and Lowering, Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** rxC's parser builds a tree that records what was written, and a separate lowering turns it into the shared `Program`, with no visible change.

**Architecture:** `frontend/c/parser.rs` keeps its control flow, its tables and every diagnostic, and builds `frontend/c/tree.rs`'s nodes instead of `ast.rs`'s. `frontend/c/lower.rs` turns those into the shared tree and cannot fail. The change goes bottom up (expressions, then statements, then items), and at every step a test compares the front end with a frozen copy of today's on thousands of inputs.

**Tech Stack:** Rust, `redextape-core` only; `cargo nextest`; `proptest` (already a dev-dependency).

**Spec:** `docs/superpowers/specs/2026-12-19-rxc-rxml-formatters-design.md`, its Amendments section first. **Catalogue:** `docs/superpowers/notes/2026-12-22-rxc-front-end-catalogue.md`, cited below as "catalogue §N".

This is the first of the spec's four PRs. PR 2 adds the layout module, *Layout* mode, rxC's printer and its wiring; PRs 3 and 4 do the same for rxML. Each gets its own plan.

## Global Constraints

- For every input, the same `Program`, spans included, and the same diagnostics (messages, spans, order) as at `25a8e5aa`.
- `MAX_TOKENS`, `MAX_PARSE_DEPTH`, `MAX_EXPANDED_DEPTH` and the `descend`/`height` accounting do not change. No input overflows the stack that today's parser refuses or accepts.
- `redextape-core` gains no dependency. The new modules are private to `frontend::c`.
- `frontend::c::parse` and `frontend::c::parse_library` keep their signatures. The tests inside `parser.rs`, `lexer.rs` and `mod.rs` pass unedited.
- No node or field without a reader in this PR. One that only the printer will read (`List.parens`, `Enumerator.written`) waits for PR 2. If clippy reports another as never read, leave it out and name it in the task's report.
- A comment gives a reason, never history. Never pass `--no-verify`. Titles are imperative, sentence case, at most 65 characters. No assistant credit anywhere.
- One heavy run (build, test, probe, committing hook) at a time, under a memory cap.

## Review Focus

1. A file being typed (an unclosed brace, a missing `;`, half a `case`): the same recovered tree and messages, so outline, hover and navigation stay put. Tasks 1 to 4, the token mutations.
2. A deep nest of mixed operators, which no test covers today: refused or run, never a stack overflow, in debug and in release. Tasks 1 and 2.
3. More than 100 errors in one file: the same hundred, and the same "further parse errors" count. Task 1's fixed inputs.
4. A `switch` nested in a `switch`: the fall-through check now lowers each section as it is read, so parse time must not blow up. Task 3.
5. `list.rxc` through the library entry: `T`, the missing `main` and every doc line as before. Tasks 1 and 4.

---

### Task 1: Freeze today's parser and compare against it

**Files:**
- Create: `crates/redextape-core/src/frontend/c/reference.rs`, `parser.rs` as it stands, without its test module and its comments
- Create: `crates/redextape-core/src/frontend/c/same_tree.rs`
- Modify: `crates/redextape-core/src/frontend/c/mod.rs` (`#[cfg(test)] mod reference;` and `#[cfg(test)] mod same_tree;`)

Both files are test-only and leave in Task 5.

**Interfaces:**
- Produces: `fn assert_same(src: &str)` in `same_tree.rs`. It runs `parser::parse` against `reference::parse` and `parser::parse_library` against `reference::parse_library`, asserts equal `program` and `diags`, and on failure prints the source and the first diagnostic or statement that differs.
- Produces: `fn arb_c_program() -> impl Strategy<Value = String>` in `same_tree.rs`.

- [ ] **Step 1: Commit the spec, this plan and the catalogue** as `Plan rxC's own tree and lowering`. Then copy the parser and declare both modules.
- [ ] **Step 2: Write the inputs and one test for each.**
  - `every_rxc_file_and_test_string_reads_the_same`: every `.rxc` file under the workspace root, skipping `target`, `node_modules` and dot-directories, and every string literal in the `.rs` files under `crates/` that contain `Language::C` or `.rxc` or lie in `frontend/c/`. Read a literal raw and escaped, and with `{{` and `}}` halved too. Assert at least 20 files, and at least 200 strings the reference reads with no diagnostic; if the second floor is wrong, set it just under the count found and report the count.
  - `mutated_programs_read_the_same`: for each input above that the reference reads cleanly and that has at most 400 tokens, at each token index: delete the token, duplicate it, swap it with the next, and replace it with each of `; { } ( ) , : = . - ++ ? case default break else struct enum typedef T int nat main 1 'a' "s"`. The default test takes every seventh mutation; an `#[ignore]`d `every_mutation_reads_the_same` takes all.
  - `generated_programs_read_the_same`: 2,000 cases of `arb_c_program`. It covers every row of catalogue §1's tables, both `typedef` kinds, nested `switch`es and initializers, stacked and negative labels, stray `;`, braceless bodies and trailing commas. Names come from a small pool that enumerators, typedefs, tags and locals share, so table errors occur.
  - `the_generator_writes_programs`: of 500 programs from a fixed seed, the reference reads at least half with no diagnostic and at least 25 with one.
  - `limits_and_recovery_read_the_same`: 150 bad statements in one function; 101 bad items; an unclosed block inside an unclosed `switch` inside an unclosed function; two `main`s; `main` with a parameter; an empty file; a file of comments; a program past `MAX_TOKENS`; and the sources that `deep_nesting_is_refused_rather_than_overflowing` and `chains_under_parentheses_count_their_receivers_height` build.
- [ ] **Step 3: Run them.** `cargo nextest run -p redextape-core --no-fail-fast -E 'test(same_tree)'`. Expected: all pass, since both sides are the same code.
- [ ] **Step 4: Prove they can fail.** In `parser.rs`, one at a time from a saved copy: give `step_by_one`'s `Nat` the target's span instead of the operator's; drop the `diags.last()` test in `switch_inner`; raise `MAX_RECOVERED_DIAGNOSTICS` to 101. Expected: each turns at least one test red. Report which. An edit that leaves everything green is a gap in the inputs: close it. Restore from the copy and `cmp`.
- [ ] **Step 5: Measure the stack today's parser needs.** `nest(n)` is `1 || 1 && 1 == 1 < 1 + 1 * (` repeated `n` times round a `1`, inside `nat main() { return …; }`. Find the largest `n` the reference accepts. Then, one process per size, because an overflow aborts, find the smallest thread stack in whole MiB on which `reference::parse` reads it and drops the result, in debug and in release. Report the three numbers.
- [ ] **Step 6: Pin it.** Add `the_deepest_operator_nest_stays_on_the_stack`: on a thread with Step 5's debug size, `parser::parse` reads the largest accepted nest with no diagnostic and drops it, and the nest one deeper gives `expression nested too deeply`. Set the thread's size explicitly: `.cargo/config.toml` gives test threads 32 MiB, which would hide an overflow.
- [ ] **Step 7: Commit** as `Freeze the rxC parser to compare a new one against`.

### Task 2: Types and expressions build the rxC tree

**Files:**
- Create: `crates/redextape-core/src/frontend/c/tree.rs`, `crates/redextape-core/src/frontend/c/lower.rs`
- Modify: `crates/redextape-core/src/frontend/c/parser.rs` (`ty` to `ty_inner`, `expr` to `primary`, `init` to `compound_literal`, `literal_expr`)
- Test: `same_tree.rs`; the tests in `parser.rs`

**Interfaces:**
- Consumes: `assert_same` and the Task 1 tests.
- Produces, in `tree.rs`: `Type`, `TypeKind`, `Expr`, `StrPart`, `RecordTy`, `Designator`, `Link`, `UnaryOp` and `Facts`, as catalogue §5 defines them, less the fields Global Constraints leaves out. `Facts` has `library`, `consts` and `records` for now.
- Produces, in `lower.rs`:

```rust
/// Lowering reads the tree and never fails: what the parser refused is already an error node.
pub(super) struct Lower<'a> { pub src: &'a str, pub facts: &'a Facts }
impl Lower<'_> {
    pub fn ty(&self, ty: &tree::Type) -> ast::TypeExpr;
    pub fn expr(&self, e: &tree::Expr) -> ast::Expr;
}
```

- [ ] **Step 1: Write the size guard** in `tree.rs`, where the build checks it: `const _: () = assert!(size_of::<Expr>() <= size_of::<crate::ast::Expr>());`. The parser's frames hold an `Expr` by value, so a larger one costs stack at every level.
- [ ] **Step 2: Move the types.** `ty` returns `tree::Type`, and each caller lowers it where it builds a shared node. `unwritten` moves to `lower.rs`. Where the parser asks what a type is (`holds_struct`, `typedef_target`, `string_hint`, the `typedefs` and `members` tables), use whichever form is shorter, as long as no diagnostic changes. Run the Task 1 tests. Expected: pass.
- [ ] **Step 3: Move the expressions.** `expr`, `init` and what they call return `tree::Expr`, and each statement function lowers the expression where it builds its shared node. The parser fills `Facts` as it goes: an enumerator's value where `consts` gets it, and a record's struct at the offset of its `{`. Spans are those in catalogue §6. These are the ones easy to get wrong:
  - `!(a)` ends before the `)`, while `-(a)` and `(int)(a)` end after it.
  - A `Binary` lowers to one shared node per link, each spanning from the first operand's span to its own operand's.
  - A run joins only operators of one level, and a parenthesised run on the left joins too.
  - A `Fields` never holds another `Fields`: `(p.a).b` is one chain.
- [ ] **Step 4: Keep the recursion shallow.** `Lower::expr` is one `match` that calls a helper for each variant, so no variant's temporaries sit in the recursive frame. Run `the_deepest_operator_nest_stays_on_the_stack`. If dropping the tree overflows, give `tree::Expr` one iterative `Drop`, as `ast.rs` gives `Expr`, and leave the rest derived.
- [ ] **Step 5: Run** `cargo nextest run -p redextape-core --no-fail-fast`. Expected: all pass, `same_tree` and the unedited tests in `parser.rs` among them.
- [ ] **Step 6: Commit** as `Parse rxC types and expressions into their own tree`.

### Task 3: Statements and `switch` build the rxC tree

**Files:**
- Modify: `tree.rs`, `lower.rs` and `parser.rs` in `crates/redextape-core/src/frontend/c/` (`block` to `case_label`)
- Test: `same_tree.rs`

**Interfaces:**
- Consumes: `Lower::{ty, expr}`, `Facts`.
- Produces, in `tree.rs`: `Block`, `Stmt`, `StmtKind`, `Body`, `ForInit`, `Decl`, `Declarator`, `Simple`, `Section`, `Label`, `LabelKind`, `Constant` and `ConstantKind`, as in catalogue §5.
- Produces, on `Lower`: `pub fn block(&self, b: &tree::Block) -> ast::Block`, `pub fn stmts(&self, stmts: &[tree::Stmt]) -> Vec<ast::Stmt>`, where an `Empty` gives nothing, and `pub fn section(&self, s: &tree::Section) -> Vec<ast::Stmt>`, where an `Empty` gives an empty block.

- [ ] **Step 1: Move the statements.** One written statement is one `tree::Stmt`. The one-to-many step (several declarators) and the none-at-all step (`;`) move to `Lower::stmts`. `item` lowers the function's body where it builds `Stmt::Fn`. Spans: catalogue §6, from "`Expr::If` statement" to "string".
- [ ] **Step 2: Split `switch_arms`.** Building the arms, dropping a section's last `break;`, moving `default` last and adding the empty wildcard move to `lower.rs`. The two checks stay where they run today, when the `switch` closes: the parser lowers each section with `Lower::section` and runs today's code on the result, `exits::falls_through` and `switch_breaks` both. Do not write a second copy of either on the new tree. Moving the checks later would change which errors the cap keeps, and the `diags.last()` test that drops a repeated missing `}`.
- [ ] **Step 3: Read shared spans from lowered nodes.** The refusal of a statement before the first label spans the *shared* nodes, which for `if (c) f();` end before the `;`. Lower the statement and take its spans there.
- [ ] **Step 4: Run** `cargo nextest run -p redextape-core --no-fail-fast`. Expected: all pass.
- [ ] **Step 5: Bound the nested `switch`.** Take the deepest nest of `switch`es the parser accepts, with the innermost section padded to just under `MAX_TOKENS` with `x = 1;`. Time `parser::parse` and `reference::parse` on it in release, five runs each, and report both medians. If the new one takes more than three times as long, keep each closed `switch`'s two answers (whether it falls through, and its loose `break`s) rather than lowering it again, and measure again.
- [ ] **Step 6: Commit** as `Parse rxC statements into their own tree`.

### Task 4: Items, and a parse that ends in a lowering

**Files:**
- Modify: `tree.rs`, `lower.rs`, `parser.rs` and `mod.rs` in `crates/redextape-core/src/frontend/c/` (`parse_as` to `item`, `params`)
- Test: `same_tree.rs`

**Interfaces:**
- Consumes: everything on `Lower`.
- Produces, in `tree.rs`: `Unit`, `Item`, `EnumDecl`, `EnumBody`, `Enumerator`, `StructDecl`, `StructBody`, `Member`, `Typedef`, `TypedefTarget`, `Function`, `Param` and `TypedefFate`, as in catalogue §5, and `Facts.typedefs`.
- Produces, on `Lower`: `pub fn unit(&self, unit: &tree::Unit) -> ast::Program`.
- Produces, in `parser.rs`:

```rust
/// What the parser read, before lowering. `unit` is `None` only above `MAX_TOKENS`.
pub(super) struct Read { pub unit: Option<Unit>, pub facts: Facts, pub comments: Vec<Span>, pub diags: Vec<Diagnostic> }
fn read(src: &str, library: bool) -> Read;
pub(crate) struct Parsed { pub program: Option<Program>, pub diags: Vec<Diagnostic>, pub comments: Vec<Span> }
```

  `parse` and `parse_library` are `read`, then `Lower::unit`, and both return `Parsed`.

- [ ] **Step 1: Move the items.** `program` pushes each item as its loop meets it, so `Unit.items` is in source order. A declaration read ahead is pushed when the loop reaches its token, and one inside a broken item goes to `Unit.skipped`.
- [ ] **Step 2: Keep every check in the parser,** the missing `main` and "`main` takes no parameters" included, recorded where they are today. The sorting and the synthetic `main()` call move to `Lower::unit`. The parser still notes the first `T` a library function writes, now in `Function.type_param: Option<Span>`, a field catalogue §5 lacks.
- [ ] **Step 3: Match the shared order:** declarations in a stable sort by start, then functions, then errors in loop order, then the errors among `skipped` by start. A tagged `typedef` gives a record and an alias, and the sort puts the alias first.
- [ ] **Step 4: Take the comments from the parse.** `frontend::c::parse_library` returns `Parsed.comments` and no longer lexes the source a second time.
- [ ] **Step 5: Run** `cargo nextest run -p redextape-core --no-fail-fast`, then `cargo nextest run -p redextape-grammar-check -p redextape-lsp -p redextape-cli`. Expected: all pass, with no expected output edited.
- [ ] **Step 6: Bring `parser.rs`'s module doc up to date.** It describes the tree the parser builds, and `lower.rs`'s describes each rewrite. A statement about a rewrite stands in one of them only.
- [ ] **Step 7: Commit** as `Lower rxC's own tree to the shared one`.

### Task 5: Closeout

**Files:**
- Delete: `reference.rs`, `same_tree.rs` and their two lines in `mod.rs`
- Modify: `crates/redextape-core/src/frontend/c/parser.rs` (its tests), `crates/redextape-core/src/frontend/mod.rs`, `docs/architecture.md`, the roadmap, and `scripts/comment-budget.json` if the guard asks

- [ ] **Step 1: Rebase onto `origin/main`.** If `frontend/c/parser.rs` changed there since `25a8e5aa`, make the same change to `reference.rs` and to the new front end.
- [ ] **Step 2: Run every mutation once.** `cargo nextest run -p redextape-core --release --run-ignored all -E 'test(same_tree)'`. Expected: all pass. Record how many inputs were compared, for the roadmap entry.
- [ ] **Step 3: Keep what stays useful.** Move `the_deepest_operator_nest_stays_on_the_stack` into `parser.rs`'s tests. Save `same_tree.rs` and `reference.rs` outside the repo with the task's evidence: PR 2's property tests start from `arb_c_program`, and PR 3 needs the same harness for rxML.
- [ ] **Step 4: Delete both files,** then run `cargo nextest run -p redextape-core --no-fail-fast` and clippy. Expected: clean, with no `dead_code` allowance added.
- [ ] **Step 5: Docs.** In `docs/architecture.md`, "Front ends" says rxC is parsed into a tree of its own and lowered to the surface AST, while redextape and rxML parse straight to it. Under "### rxC", what the text credits to the parser but lowering now does (`Stmt::TypeAlias`, literals, `?:`, `do`) says so. `frontend/mod.rs`'s module doc matches.
- [ ] **Step 6: Comment guard.** `node scripts/check-comments.mjs`. If it calls the core budget stale, write the measured share into `scripts/comment-budget.json`.
- [ ] **Step 7: Roadmap entry,** shaped like the last ones: what landed; the gate's counts at a SHA; Step 2's input count; Task 1's and Task 3's measurements; and what it leaves out (Layout mode, the fields only the printer reads, the printer).
- [ ] **Step 8: Gate.** `scripts/check-all.sh`, output to a log, exit code checked. Then commit as `Drop the frozen rxC parser and document the lowering`.
- [ ] **Step 9: Review the whole branch** against its merge base and report the findings to Davey, with a drafted title (`Parse rxC into its own tree and lower it`) and body. Stop there: no push and no PR until Davey says so.
