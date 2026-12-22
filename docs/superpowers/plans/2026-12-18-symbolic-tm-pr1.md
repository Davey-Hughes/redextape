# Symbolic Turing machine PR 1: the machine, its lowering from rxm and the oracles

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A third Turing machine in `redextape-core`, whose cells hold whole numbers and whose rules carry guards and expressions, lowered from the rxm `Program`, decoded through `RxmOutcome`, and held equal to rxm by the oracles that check unary and binary.

**Architecture:** A machine type of its own in `tm::symbolic` (spec §Code structure, option 1): cells, rules, a real-TM check and a simulator in `machine.rs` and `sim.rs`, the lowering in `lower.rs`. Arithmetic goes through rxm's own `eval_bin`, so it is rxm's by construction. Nothing user-facing changes in this PR: the CLI, the `.tm` text form, wasm and the web still offer unary and binary only. PR 2 (text form, grammar, CLI) and PR 3 (view model, web) follow.

**Tech Stack:** Rust (`redextape-core`, `redextape-native` tests), `cargo-nextest`.

**Spec:** [2026-12-18-symbolic-tm-design.md](../specs/2026-12-18-symbolic-tm-design.md) (§The machine, §Tapes, §Lowering and decoding, §Choosing it's one list, §Checking, §Coordination).

## Global Constraints

- Branch `symbolic-tm-pr1`, cut from `main` at `4e4edf05` (#319). Tasks 1–5 build on that base; Tasks 6–8 run after the rebase described in each.
- Clippy runs with `-D warnings` and denies `unwrap_used`, `expect_used`, `panic`, `todo` and `unimplemented` in library code. Never pass `--no-verify`; code lands in the commit that adds its first caller.
- Comments say why (`scripts/check-comments.mjs`); source cites symbols, never `file:line`. Doc comments are `///` and `//!`. "redextape" is lowercase in prose.
- The lowering matches `Instr` exhaustively with no wildcard arm (spec §Lowering and decoding).
- Arithmetic is exactly rxm's (spec §The machine): every `BinOp` is evaluated by the function `RxmCursor` uses, never a copy of it.
- Nothing unary or binary builds moves: no char machine, step golden or snapshot changes, and `EncodingKind::ALL` still lists exactly unary and binary.
- Names: tapes `rr`, `r{k}`, `a{k}` (as `reg_str` spells them), `shared`, `pairs`, `boxes`, `work`, `stack`, `heap`, `box`; states `pc{i}` for instruction `i`'s entry and `pc{i}.fault` for its fault spin.
- The design prototype (not committed; the controller's brief gives its path) is the reference for the HEAP and BOX walks, the shared-tape head tracking (its `sym.rs` `Lazy` mode) and the folded steps (its `split.rs`). Where this plan and the prototype differ, the plan wins: the prototype halts on a fault, has no shared tape beside own tapes and puts the fixed tapes first.

## Review Focus

1. **More registers than the tape cap.** `web/src/examples/map-fold.rxml` as built names more registers than `MAX_REG_TAPES`, so `auto` puts the rest on the shared tape, and its calls save shared `Loc`s by walking. Expected: rxm's exact outcome. Pinned in Task 3.
2. **Aliased operands on the shared tape** (`add r5, r5, r5`, `mov r5, r5`, `cons r5, r5, r5`, `head r5, r5`, `box_set r5, r5`), the class #312 fixed on the char machines. Expected: rxm's outcome at every tape count. Pinned in Task 3; `tm_repeated_registers.rs` joins in Task 4.
3. **A fault inside a callee**, with frames on STACK, and a step cap reached mid-walk. Expected: `HitCap`, never `Ran` with a partial `rr`. Pinned in Task 2.
4. **Pointers at the edges:** 0, the count itself (valid) and the count plus one (dangling), for `head`, `tail`, `box_get` and `box_set`. Expected: the count reads its cell; 0 and count + 1 spin. Pinned in Task 2.
5. **Saturation at `u64::MAX`:** `add` and `mul` saturate and `sub` is monus, as rxm does, where the char machines overflow. Expected: the symbolic leg reports rxm's value, and the oracle buckets accept it. Pinned in Tasks 1, 2 and 4.

## Verified fixtures

From the prototype, run on `4e4edf05`; a fixture invented instead of taken from here is a finding.

| Fixture | Source | Measured |
|---|---|---|
| `sum(10)` | `fn sum(n) { if n == 0 { 0 } else { n + sum(n - 1) } } sum(10)` | rxm's value, both forms |
| `fib(10)` | `fn fib(n) { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } } fib(10)` | rxm's value, both forms |
| loop to 50 | `let mut n = 50; let mut acc = 0; while n > 0 { acc = acc + 1; n = n - 1; } acc` | rxm's value, both forms |
| map add1 ×5 | `fn add1(x) { x + 1 } [3, 1, 2, 5, 4].map(add1)` | rxm's value and heap, both forms |
| `fact(5)` | `fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } } fact(5)` | rxm's value, both forms |
| `1000 + 2000` | `1000 + 2000` | rxm's value, both forms |
| `sum(3)`, optimised | as `sum(10)` with `sum(3)` | **73 steps**, a tape per register (5 register tapes: `rr r0 r1 r2 a0`) |
| three boxes; box into itself; set then get same reg | the prototype's `boxcheck` programs, built from `Instr` values | rxm's value |
| box_get of nil; box_set of a dangling box | `[BoxGet(Rr, Loc(0)), Halt]`; `[Li(Loc(0), 3), BoxSet(Loc(0), Loc(0)), Halt]` | rxm faults |

Build Core from source with `redextape_core::analyze_in(Language::Redextape, src).core` and rxm with `lower_program_as(&core, form)`; build a hand-written program as `Program { code, labels }` from `Instr` values, never from rxm text.

---

### Task 1: The machine, its check and its simulator

**Files:**
- Create: `crates/redextape-core/src/tm/symbolic.rs` (module doc: what the machine is and why it is a real Turing machine; `mod machine; mod sim;` with `pub use`s)
- Create: `crates/redextape-core/src/tm/symbolic/machine.rs`, `crates/redextape-core/src/tm/symbolic/sim.rs`
- Modify: `crates/redextape-core/src/tm.rs` (`pub mod symbolic;` only)
- Modify: `crates/redextape-core/src/trace/rxm_cursor.rs`, `crates/redextape-core/src/trace.rs` (`eval_bin` becomes `pub(crate)` and is re-exported as `crate::trace::eval_bin`)
- Add: `docs/superpowers/specs/2026-12-18-symbolic-tm-design.md` and this plan

**Interfaces:**
- Consumes: `tm::{Move, StateId, Reg, TmCaps, TmStatus, MAX_TAPES, MAX_MACHINE_STATES}`, `core::BinOp`, `trace::eval_bin(op: BinOp, a: u64, b: u64) -> Result<u64, ZeroDivisor>`.
- Produces, all `pub` in `tm::symbolic`:
  - `enum Cell { Blank, Mark, Nat(u64) }`
  - `enum Pat { Blank, Mark, Number, NotBlank }`
  - `enum Expr { Lit(u64), At(usize), Bin(BinOp, Box<Expr>, Box<Expr>) }` (`At` is a tape index)
  - `enum Write { Blank, Value(Expr) }`
  - `struct Rule { tests: Vec<(usize, Pat)>, guard: Option<Expr>, writes: Vec<(usize, Write)>, moves: Vec<(usize, Move)>, next: StateId }`
  - `struct State { name: String, accept: bool, rules: Vec<Rule> }`
  - `enum TapeRole { Reg(Reg), Shared(Vec<Reg>), Pairs, Boxes, Work, Stack, Heap, Box }` with `fn name(&self) -> String` and `fn moves(&self) -> bool` (true for `Shared`, `Stack`, `Heap`, `Box`)
  - `struct Machine { tapes: Vec<TapeRole>, states: Vec<State>, start: StateId }` with `fn validate(&self) -> Vec<String>` (empty means valid, as `tm::Machine::validate`)
  - `struct Tape` (two-way, blank beyond what is written) with `fn cell(&self, i: i64) -> Cell`, `fn head(&self) -> i64` and `fn cells(&self) -> usize`
  - `fn initial_tapes(m: &Machine) -> Vec<Tape>`: `Reg`, `Pairs`, `Boxes` and `Work` hold `[Nat(0)]`; `Shared(regs)` holds one `Nat(0)` per register; `Stack` and `Heap` are blank; `Box` holds `[Mark]`; every head on cell 0
  - `struct Final { tapes: Vec<Tape>, state: StateId, status: TmStatus, steps: u64 }`
  - `fn simulate(m: &Machine, caps: TmCaps, watch: &mut dyn FnMut(StateId)) -> Final` (`watch` sees the start state, then every state a step enters)

The semantics the tests pin (they are also what PR 2 documents for a foreign reader):
- A step reads every cell under the heads, then tries the state's rules in order. A rule matches when every test holds, its guard evaluates to a nonzero `Nat`, and every write's expression evaluates. The first match writes, then moves, then goes to `next`.
- `At` of a cell that is not a number does not evaluate; `Bin` evaluates through `eval_bin`, and an `Err` does not evaluate. So a fault can be routed by the rule after the one that computes.
- The order of checks per step mirrors `TmCursor::next`: an accept state halts (`Halted`); then `steps >= caps.steps` or the sum of `cells()` above `caps.cells` is `HitCap`; then a state with no matching rule halts (`Halted`).
- `validate` reports: more than `MAX_TAPES` tapes; more than `MAX_MACHINE_STATES` states; a `start` or `next` out of range; a tape index out of range in a test, guard, write or move; a tape written twice or moved twice by one rule; an `L` or `R` move on a tape whose role does not move.

- [ ] **Step 1: Write the failing unit tests** in `sim.rs` and `machine.rs`, building machines by hand:
  - `a_rule_reads_every_cell_before_it_writes`: two `Reg` tapes holding 3 and 5; one rule `t0 := At(1), t1 := At(0)` to an accept state; after the run tape 0 holds `Nat(5)` and tape 1 `Nat(3)`.
  - `the_first_matching_rule_wins` and `a_write_that_cannot_evaluate_skips_its_rule` (rule 1 writes `Bin(Div, At(0), Lit(0))`, rule 2 goes elsewhere; the run takes rule 2).
  - `a_state_with_no_matching_rule_halts` (`status == Halted`, `state` is that state).
  - `arithmetic_is_rxms`: for every `BinOp` and every pair from `[0, 1, 2, 7, u64::MAX - 1, u64::MAX]`, a one-rule machine writing `Bin(op, At(0), At(1))` leaves `eval_bin(op, a, b)`'s value, or takes the fallback rule exactly when it is `Err`.
  - `the_step_cap_stops_a_spin` (a self-loop, `caps.steps = 100`: `HitCap` with `steps == 100`) and `the_cell_cap_stops_a_growing_tape` (a loop writing STACK and moving R: `HitCap` once the cells pass `caps.cells`).
  - `validate_names_each_violation`: one machine per violation in the list above, each giving exactly one message; a well-formed machine gives none.
- [ ] **Step 2: Run them to see them fail.** `cargo nextest run -p redextape-core --lib symbolic` — expected: does not compile (`tm::symbolic` missing).
- [ ] **Step 3: Implement the types, `validate`, `initial_tapes` and `simulate`.** `Tape` stores two `Vec<Cell>` halves as the prototype's does; `cells()` counts cells written or visited, as `sim::Tape::cells` does for the char tapes.
- [ ] **Step 4: Run them to see them pass,** then one sabotage per property, each restored from a saved copy and compared with `cmp`: apply each write as it is evaluated (red: `a_rule_reads_every_cell_before_it_writes`); swap `Bin`'s operands in the simulator's evaluator (red: `arithmetic_is_rxms`); drop the moved-twice check (red: `validate_names_each_violation`).
- [ ] **Step 5: Commit** "Add the symbolic machine, its check and its simulator" (the spec and this plan go in the same commit).

### Task 2: Lowering from rxm, a tape per register

**Files:**
- Create: `crates/redextape-core/src/tm/symbolic/lower.rs`
- Modify: `crates/redextape-core/src/tm/symbolic.rs` (run entry points and `outcome`)
- Create: `crates/redextape-core/tests/symbolic_tm.rs`

**Interfaces:**
- Consumes: Task 1's types; `tm::{Program, Instr, Reg, RxmOutcome, RxmForm, LowerError, lower_program_as}`.
- Produces:
  - `struct Lowering { machine: Machine, entries: Vec<StateId>, origins: Vec<Option<usize>> }`: `entries[i]` is `pc{i}`; `origins` parallels `machine.states` as `lower_tm_mapped`'s does (the shared `ret` routine and `halt` bill `None`)
  - `fn lower(prog: &Program) -> Option<Lowering>`, `None` past `MAX_MACHINE_STATES`
  - `fn outcome(m: &Machine, tapes: &[Tape]) -> RxmOutcome`: `result` is `rr`'s cell; `heap` is HEAP's cells `(2j, 2j + 1)` from cell 0 while both are numbers
  - `enum SymbolicRun { Ran { outcome: RxmOutcome, steps: u64 }, HitCap, TooLarge, LowerError(LowerError) }`
  - `fn run_symbolic_program(prog: &Program, caps: TmCaps) -> SymbolicRun` and `fn run_symbolic(core: &Core, form: RxmForm, caps: TmCaps) -> SymbolicRun`

What the lowering builds:
- Tapes in this order: one `Reg` tape per register the program names, plus `rr` always, in slot order (`rr`, then `Loc`s, then `Arg`s, each ascending); then `pairs`, `boxes`, `work`, `stack`, `heap`, `box`. Counting only named registers keeps a program that names `Loc(900_000)` at one tape.
- `pc{i}` is entered exactly once each time instruction `i` runs, and no `pc{i}` loops to itself (Box's walk loops in a state of its own).
- `li`, `nil`, `mov`, `is_empty`, every `Bin`, `jz` and `jmp` take one step from `pc{i}`. `div` and `mod` test the divisor for 0 first, in the same state.
- An undefined label and running off the end go to `halt`, as `lower_tm_all`'s do. `halt` is the one accept state.
- `call` pushes its call-site ordinal and then every `Loc` register (full-bank frames); `ret` funnels into one shared routine that halts on an empty STACK, pops, and dispatches on the ordinal. Task 7 replaces this with live-`Loc` frames where O3 uses them.
- HEAP and BOX are laid out as spec §Tapes says; `cons`, `head`, `tail`, `box`, `box_get` and `box_set` walk as the prototype's `split.rs` does, with its folded steps.
- Every fault spins in `pc{i}.fault`, a state whose one rule loops to itself: division and remainder by zero, a nil or dangling pointer, and `fail`.

- [ ] **Step 1: Write the failing tests** in `tests/symbolic_tm.rs`:
  - `each_instruction_matches_rxm`: one small hand-built program per `Instr` variant that runs (with a `call`/`ret` pair and a `jz` both ways), plus the three box programs; `run_symbolic_program` gives `Ran` with `run_rxm`'s `RxmOutcome`, result and heap.
  - `six_programs_match_rxm`: the six source fixtures, as built and optimised; `decode_rxm_reason(&outcome, &reference)` equals the reference value.
  - `saturation_matches_rxm`: `add` and `mul` of `u64::MAX` and 2, and `sub` of 2 and 5; the outcome equals `run_rxm`'s.
  - `faults_spin_until_the_step_cap`: division by zero, remainder by zero, head of nil, tail of a dangling pointer, the two box fault fixtures, `fail`, and a `head` of nil inside a callee two calls deep. Each gives `HitCap` under `TmCaps { steps: 10_000, cells: 10_000 }`, and `simulate` over `lower` ends in the state named `pc{i}.fault` for the faulting `i`.
  - `pointers_at_the_count_read_and_one_past_fault`: two `cons`es, then `head` of pointer 2 matches rxm, while `head` of 3 and of 0 spin; the same for two boxes and `box_get`/`box_set`.
  - `every_cap_below_the_run_is_hit_cap`: map add1 ×5 under every step cap from 1 to one below its full run gives `HitCap`, so caps that land inside HEAP walks, frames and the `ret` routine are all covered.
  - `sum_3_optimised_takes_73_steps`. A different count is reported with its cause before this golden is written.
  - `pc_entries_follow_rxm`: for the six fixtures in both forms, the entered states that are in `entries`, mapped to their index, equal the pcs `RxmCursor` executes (modelled on `three_way_oracle.rs`'s `rxm_steps_are_the_instructions_the_tm_enters`).
  - `every_lowered_machine_is_a_turing_machine`: `validate()` is empty for every machine the tests above lower.
- [ ] **Step 2: Run them to see them fail.** `cargo nextest run -p redextape-core --test symbolic_tm` — expected: does not compile (`lower`, `run_symbolic_program` missing).
- [ ] **Step 3: Implement `lower`, `outcome`, `run_symbolic_program` and `run_symbolic`.** `run_symbolic` lowers with `lower_program_as` and maps its `Err` to `LowerError`; a halt in `halt` or a no-rule halt is `Ran`.
- [ ] **Step 4: Run them to see them pass,** then sabotage each property: make Box's walk loop on `pc{i}` (red: `pc_entries_follow_rxm`); test `l >= pairs` for dangling instead of `l > pairs` (red: `pointers_at_the_count_read_and_one_past_fault`); make a fault state halt (red: `faults_spin_until_the_step_cap`); restore each from a saved copy and `cmp` it.
- [ ] **Step 5: Commit** "Lower rxm to the symbolic machine with a tape per register".

### Task 3: Fewer register tapes than registers

**Files:**
- Modify: `crates/redextape-core/src/tm/symbolic/lower.rs`, `crates/redextape-core/src/tm/symbolic.rs`, `crates/redextape-core/tests/symbolic_tm.rs`

**Interfaces:**
- Consumes: Task 2's `lower` and run entry points.
- Produces:
  - `#[derive(Default)] enum RegTapes { #[default] Auto, Count(usize) }`
  - `const MAX_REG_TAPES: usize = MAX_TAPES - 6` (58: the six fixed tapes leave that many under `.tm`'s 64)
  - `enum RegTapesError { OutOfRange { asked: usize } }`, `Display` "the register tape count must be between 1 and 58, not {asked}"
  - `fn resolve_reg_tapes(prog: &Program, ask: RegTapes) -> Result<usize, RegTapesError>`: the one place `auto` is decided (spec §Tapes); `Auto` gives `min(registers, MAX_REG_TAPES)`; `Count(n)` with `1 <= n <= MAX_REG_TAPES` gives `min(n, registers)`
  - `lower(prog: &Program, reg_tapes: usize) -> Option<Lowering>`
  - `run_symbolic_program(prog, reg_tapes: RegTapes, caps) -> Result<SymbolicRun, RegTapesError>`, and `run_symbolic(core, form, reg_tapes, caps)` likewise

What changes:
- With `reg_tapes` below the number of registers, the `reg_tapes - 1` registers the code names most often (operand occurrences; a tie goes to the earlier slot) get their own tapes, in slot order, and the rest share one `Shared` tape after them, in slot order. At 1, every register is on the shared tape.
- The shared head is home (cell 0) at `pc0`, at every label target and at every return point; elsewhere it is where the previous instruction left it, which the lowering tracks. An instruction whose successor is a label target walks home before entering it.
- An operand on the shared tape is read where it lies after a walk; when both operands are there, the first goes through WORK. A shared destination is written after a walk to it.
- `call` saves shared `Loc`s by walking the shared tape and `ret` restores them walking back.

- [ ] **Step 1: Write the failing tests:**
  - `resolve_reg_tapes_bounds`: a 5-register program gives 5 under `Auto`, 3 under `Count(3)` and 5 under `Count(58)`; a hand-built program naming `Loc(0..=97)` gives 58 under `Auto`; `Count(0)` and `Count(59)` give `OutOfRange`.
  - `busiest_registers_get_their_own_tapes`: a program naming `r3` five times, `rr` twice and `r0`, `r1` once each, lowered at 3: `machine.tapes` starts `[Reg(Rr), Reg(Loc(3)), Shared([Loc(0), Loc(1)])]`.
  - `every_tape_count_gives_the_same_outcome`: the six fixtures in both forms and the box programs, at every count from 1 to the number of registers plus one; each equals `run_rxm`'s outcome and `validate()` is empty.
  - `aliased_operands_on_the_shared_tape`: the five aliased forms in Review Focus 2, on `r5` at counts 1 and 2; each equals `run_rxm`.
  - `map_fold_as_built_shares_a_tape`: `web/src/examples/map-fold.rxml` (read as `web_examples.rs` reads the examples) as built under `Auto`. Assert first that it names more than `MAX_REG_TAPES` registers, so the test cannot pass without a shared tape; then its value equals the reference.
- [ ] **Step 2: Run them to see them fail** (`cargo nextest run -p redextape-core --test symbolic_tm`: `RegTapes` missing).
- [ ] **Step 3: Implement `RegTapes`, `resolve_reg_tapes`, the ranking and the shared-tape lowering,** following the prototype's `sym.rs` `Lazy` mode for the head tracking.
- [ ] **Step 4: Run them to see them pass,** then sabotage: rank ties to the later slot (red: `busiest_registers_get_their_own_tapes`); skip the walk home before a label target (red: `every_tape_count_gives_the_same_outcome`); read the second operand of a two-shared-operand `Bin` from WORK as well (red: `aliased_operands_on_the_shared_tape`). Restore from saved copies and `cmp`.
- [ ] **Step 5: Measure** steps at every count for the six fixtures in both forms and map-fold as built, with a scratch binary outside the tree, and keep the table for Task 5. Nothing asserts that steps fall as tapes rise.
- [ ] **Step 6: Commit** "Share a register tape when the machine has fewer tapes than registers".

### Task 4: One list of machine kinds, and the oracles

**Files:**
- Modify: `crates/redextape-core/src/tm/header.rs` (`encoding_kinds!` and its unit tests), `crates/redextape-core/src/tm.rs` (export `MachineKind`)
- Modify: `crates/redextape-core/tests/three_way_oracle.rs`, `crates/redextape-core/tests/tm_repeated_registers.rs`, `crates/redextape-native/tests/native_oracle.rs`
- Modify (a one-line reason only): `crates/redextape-core/tests/tm_width_equivalence.rs`, `crates/redextape-core/tests/tm_exhaustive_bank_safety.rs`, the pinned-width tests in `crates/redextape-core/src/tm.rs`

**Interfaces:**
- Produces: `enum MachineKind { Unary, Binary, Symbolic }` with `const ALL: &[MachineKind]`, `fn name(self) -> &'static str` (`"unary"`, `"binary"`, `"symbolic"`), `fn parse(s: &str) -> Option<MachineKind>`, `fn encoding(self) -> Option<EncodingKind>` (`None` for `Symbolic`) and `From<EncodingKind>`. Generated by the same `encoding_kinds!` invocation as `EncodingKind`, whose rows gain a second section for kinds with no `Encoding`, so the two lists cannot drift (spec §Choosing it). `EncodingKind` and its `ALL` are unchanged, and everything user-facing stays on it until PRs 2 and 3.

The oracle sites (from a survey of `4e4edf05`):
- `three_way_oracle.rs`:
  - `assert_three_way_with` gains a symbolic leg (`run_symbolic(&core, RxmForm::AsBuilt, RegTapes::Auto, TM_DEFAULT_CAPS)`), read by `decode_rxm_reason` and `decode_rxm_ty_opaque`, with its machine validated. `assert_three_way_diverges_with` expects `HitCap` from it at 20,000 steps and cells.
  - `optimised_legs`: `LEGS` gains `"symbolic"`, and the kind loop walks `MachineKind::ALL` with an exhaustive match.
  - `rxm_steps_are_the_instructions_the_tm_enters` walks `MachineKind::ALL`; its symbolic arm uses `Lowering::entries` and `simulate`'s `watch`.
  - `optimised_never_takes_more_steps` and `known_closures_never_take_more_steps` take the symbolic kind if it holds on every swept program. If it does not, the report names the programs and their steps, and the kind stays out with a one-line reason.
  - The `fail` state check (the test expecting `fl*.fault`) gets a symbolic arm expecting `pc{i}.fault`.
- `native_oracle.rs`: `encodings()` walks `MachineKind::ALL`; `tm_leg` returns what `assert_four_way_with` compares (a decoded value or the run's end), so no `Encoding` crosses it; `four_way_tests!` gains its symbolic row, which `every_encoding_has_a_four_way_test` then demands.
- `tm_repeated_registers.rs`: `fits` gains a symbolic arm (no field, so it always fits); `tm_of` reads the symbolic registers off their cells and the heap off `outcome`; the kind lists that are not pinned to a width walk `MachineKind::ALL`.
- Left on `EncodingKind`, each with a one-line reason at the site: `tm_width_equivalence.rs` and the pinned-width tests in `tm.rs` (the symbolic machine has no field width); `tm_exhaustive_bank_safety.rs` (no bank); the law proptest that maps `EncodingKind::ALL` through `at`. `tm_header.rs`, `tm_header_proptest.rs`, `HEADERED_CORPUS`, the wasm tests and the reductions' lists need no line: PR 2 and PR 3 bring the symbolic text form and session, and the reductions refuse it (spec §Reductions).

- [ ] **Step 1: Write the failing test** `machine_kinds_list_every_kind` in `header.rs`: `MachineKind::ALL`'s names are `["unary", "binary", "symbolic"]`; `parse(name)` round-trips each; `encoding()` of every kind but `Symbolic` is the `EncodingKind` of the same name; `EncodingKind::ALL` is unchanged.
- [ ] **Step 2: Run it to see it fail** (`cargo nextest run -p redextape-core --lib machine_kinds`).
- [ ] **Step 3: Widen `encoding_kinds!` and join the oracle sites above.**
- [ ] **Step 4: Run** `cargo nextest run -p redextape-core --lib machine_kinds`, `cargo nextest run -p redextape-core --test three_way_oracle --test tm_repeated_registers --test symbolic_tm` and `cargo nextest run -p redextape-native --test native_oracle`. Expected: all pass.
- [ ] **Step 5: Sabotage** the symbolic `sub` to read its operands swapped in `lower.rs` (red: `assert_three_way` callers, `optimised_agrees_on_every_demo_list`, the native four-way symbolic row); drop `Symbolic` from the macro's rows (red: `machine_kinds_list_every_kind`). Restore and `cmp`.
- [ ] **Step 6: Commit** "Check the symbolic machine in the oracles with the other machines".

### Task 5: Docs and the roadmap

**Files:**
- Modify: `docs/architecture.md` (`### Turing machine backend` and `## How the backends are checked`)
- Create: `docs/superpowers/notes/<date>-symbolic-reg-tape-counts.md` (Task 3's table, dated, with the commit it was measured on)
- Modify: `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` (an entry shaped like the ones before it)

- [ ] **Step 1: Write the architecture paragraphs:** what the symbolic machine is, that it is built from rxm and read through rxm's decoders, how `auto` chooses the register tapes, and that the CLI and web reach it from PRs 2 and 3. Any figure carries its date or gets a row in `scripts/check-doc-figures.sh`.
- [ ] **Step 2: Write the note and the roadmap entry,** the entry's sabotages listing those Tasks 1–4 ran.
- [ ] **Step 3: Run** `scripts/check-doc-figures.sh`, `scripts/check-citations.sh` and `scripts/check-attributions.sh` (stage the new note first: they read `git ls-files`). Expected: exit 0.
- [ ] **Step 4: Commit** "Describe the symbolic machine in the architecture doc".

### Task 6: Signed instructions (after signed-ints PRs 1 and 2 merge)

Rebase onto `origin/main`; the exhaustive `Instr` match then fails to compile on `LiInt`, `NatToInt` and `IntToNat`, and `arithmetic_is_rxms` meets the `I*` `BinOp`s. Spec §The machine: a signed cell holds and shows `-3`; signed overflow and a `Nat` over `i64::MAX` turned into an `Int` go to the overflow state.

**Files:** `tm/symbolic/machine.rs`, `sim.rs`, `lower.rs`, `symbolic.rs`, `tests/symbolic_tm.rs`, `tests/three_way_oracle.rs`

**Interfaces:**
- Consumes: signed-ints PR 1's `Instr::{LiInt, NatToInt, IntToNat}`, `BinOp::{IAdd..IGe}`, `trace::{checked_nat_to_int, checked_int_to_nat}` and `eval_bin`'s `ArithFault` error; `build::OVERFLOW_STATE`.
- Produces: `Cell::Int(i64)`; `Expr::IntLit(i64)`, `Expr::NatToInt(Box<Expr>)`, `Expr::IntToNat(Box<Expr>)`; `SymbolicRun::Overflow`.

What changes:
- A cell's word is `n` for `Nat(n)` and `i.cast_unsigned()` for `Int(i)`; `Bin` passes words to `eval_bin`. The result is an `Int` cell exactly where `RxmCursor` tags it `WordTag::Signed`: `LiInt`, `NatToInt` and `IAdd` to `IMod`. `outcome` hands rxm the word, which its decoders read as two's complement.
- `ili` is one step. `n2i`, `iadd`, `isub`, `imul`, `idiv` and `imod` compute in one rule, with a following rule to `overflow` taken when the write does not evaluate. `idiv` and `imod` test for 0 first and spin, as `div` does. `i2n`'s following rule spins in `pc{i}.fault`, as the char machines' `i2n` fault does.
- `overflow` is one state with no rules that does not accept; halting in it is `SymbolicRun::Overflow`, which `optimised_legs` buckets as `Came::Overflow`.

- [ ] **Step 1: Write the failing tests:** `arithmetic_is_rxms` over every signed `BinOp` and the pairs from `[i64::MIN, -1, 0, 1, i64::MAX]`; `signed_edges_end_as_rxm_does` in `symbolic_tm.rs` (`i64::MAX + 1`, `i64::MIN / -1` and `i64::MIN % -1` give `Overflow` where rxm faults "integer overflow"; `int(i64::MAX as u64 + 1)` gives `Overflow`; `nat(-1)` and `idiv` by 0 give `HitCap`); `a_signed_result_is_a_signed_cell` (`ili rr, #-3` leaves `Cell::Int(-3)` on `rr` and decodes to `Value::Int(-3)`).
- [ ] **Step 2: Run them to see them fail,** implement, run them to see them pass, and run the signed demos the signed-ints series added through `assert_three_way` and `optimised_legs`.
- [ ] **Step 3: Sabotage** the cell tag (make `ISub` write `Nat`; red: `a_signed_result_is_a_signed_cell` or the three-way signed rows) and the overflow route (send it to `pc{i}.fault`; red: `signed_edges_end_as_rxm_does`). Restore and `cmp`.
- [ ] **Step 4: Commit** "Run the signed instructions on the symbolic machine".

### Task 7: R0, O3 and the cleanup goldens (at the same rebase)

By then R0 has renamed `RxmForm::Optimised` to `Optimized`, O3 has added `FrameMode::LiveLocs` and `cleanup::live_locs_at_calls`, and O6 may have added `OptConfig`. Read their merged code before this task; it is not described here.

**Files:** `tm/symbolic/lower.rs`, `symbolic.rs`, `tm/cleanup.rs` (its step goldens), the tests O3 added that walk the kinds

- [ ] **Step 1: Apply R0's spelling** wherever the rebase left the old one, in code and in this branch's docs (not in the dated spec or this plan).
- [ ] **Step 2: Use live-`Loc` frames** wherever `lower_tm` chooses `FrameMode::LiveLocs`, laid out as O3 lays them out, with the same fallback to full-bank frames when the liveness analysis declines. Test: `live_frames_keep_the_outcome` over the swept programs in the optimised form (live frames give the full-bank outcome in no more steps); O3's kind-walking tests take `MachineKind::ALL`. If O6 has merged, the symbolic machine follows its live-frames pass flag as the char machines do.
- [ ] **Step 3: Give `cleanup.rs`'s `steps()` its symbolic column,** measured, so the goldens are written once, after the optimiser lanes have moved them.
- [ ] **Step 4: Sabotage** the live-frame restore (restore one `Loc` fewer; red: `live_frames_keep_the_outcome`); restore and `cmp`. Commit "Save only live Loc registers on the symbolic machine".

### Task 8: Verify and open the PR

- [ ] **Step 1:** `scripts/check-all.sh`, output to a log in the scratch directory, never piped through `tail`; then the CI-only checks `docs/development.md` lists (the line-coverage floor, `scripts/check-slow.sh`). Expected: every leg passes.
- [ ] **Step 2:** A whole-branch review of `origin/main...HEAD`; fix what it finds before the PR, and tell Davey what it found.
- [ ] **Step 3:** Open the PR "Add a symbolic Turing machine built from rxm" with a short body as `docs/conventions.md` says. It merges after signed-ints PRs 1 and 2.
