# Symbolic Turing machine PR 3: the web app's TM view

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The site's TM view runs the symbolic machine, chosen in its `⋯` menu beside unary and binary, with its registers drawn as one row of named cells, and a first visit opens on it.

**Architecture:** Core gains a stepping cursor for the symbolic machine and projects it into the view model the char machines already feed: a rule is its printed text, and a tape's window is still one string. The wasm session's TM leg becomes one of two kinds behind one set of methods, so the worker and the recorder don't change shape. The page draws from what the program says about each tape.

**Tech Stack:** Rust (`redextape-core`, `-wasm`), wasm-bindgen, ts-rs, TypeScript, Vite, Vitest.

**Spec:** [2026-12-18-symbolic-tm-design.md](../specs/2026-12-18-symbolic-tm-design.md) (§Web, §Checking, §Docs).

## Global Constraints

- Branch `symbolic-tm-web`, cut from `main` at `d1e3cf61` (#356).
- The unary and binary machines build, step, print and draw exactly as today, and their recordings keep their lengths. No char step golden changes.
- One tape per register by default (`--reg-tapes auto`). The page gets no control for it. Encodings are never shown side by side. The command line's default stays binary.
- Stored programs and share links keep their own encoding.
- Rule text comes from core's printer. TypeScript never puts a rule together.
- Every match on `MachineKind` and `TapeRole` is exhaustive, with no wildcard arm.
- Colours come from `web/src/palettes.ts`; no text or control touches a pane's edge; nothing that appears unprompted shifts the page; labels use plain words.
- Comments say why (`scripts/check-comments.mjs`); source cites symbols, never `file:line`. "redextape" is lowercase in prose. Never pass `--no-verify`.
- One heavy run at a time: every build, test and committing hook runs under this machine's lock and memory cap. The controller's briefs carry the command.

## Decisions this plan makes

The spec leaves these open, or this plan departs from its letter. **The first five change what a person sees.**

1. **The `regs` row scrolls only when the written cell is out of sight,** and then just far enough to show it. Centring it as a tape's head is centred would move the whole row at almost every step.
2. **A step that writes two registers outlines both.** A step that writes none outlines none. At the oldest step the history still holds, nothing is outlined, because the step before it is gone.
3. **A pinned width is kept while symbolic is chosen.** The width box is hidden and the width is ignored; going back to binary brings it back.
4. **An overflow reads "integer overflow: a signed number left the 64-bit range",** and never mentions a tape field. It stays a run that can be stepped, as a pinned width's overflow is.
5. **`work` is an ordinary row,** as in the approved mockup, though its head never moves.
6. **A frame still sends each tape as one string,** its cells joined by single spaces, where the spec says a cell is a string. No cell's text holds a space, so nothing is lost, and a frame stays one string per tape rather than one per cell, up to 81 a tape.
7. **In a view's flags line, no `--encoding` means the site's default,** so it moves from unary to symbolic with it. The site always writes the encoding, so only a typed line can tell. On the command line it still means binary.

## Review Focus

1. **A 20-digit number in a narrow view.** `18446744073709551615` in `rr`, the view 320 px wide. Expected: the `regs` row scrolls inside itself, the page gets no wider, and the marked result is in sight. Pinned in Task 4.
2. **A run long enough that the history has dropped its first steps.** Expected: stepping back to the oldest kept step outlines nothing and throws nothing. Pinned in Task 4.
3. **Faults.** A signed overflow and a division by zero. Expected: the first says what overflowed and names no width; the second stops at the step cap, `[continue]` works, and `rr` is never marked as a result. Pinned in Task 5.
4. **Binary with width 8, then symbolic, a reload, then binary.** Expected: symbolic runs with no width and no error, and binary comes back at width 8. A link holding symbolic and a width opens too. Pinned in Task 6.
5. **A program with more registers than tapes,** which three of the site's examples are (`first-big.rxml`, `map-fold.rxml`, `rect-move.rxml`). Expected: the shared tape is a row of its own whose cells carry the right register names, wherever its window starts. Pinned in Tasks 4 and 6.

## What the reader needs to know

`1 + 2` as built is the smallest whole example, and several tests below use it. It has 9 tapes (`rr r0 r1 pairs boxes work stack heap box`) and halts after 4 steps. A tape that holds a value starts at `0`, STACK and HEAP start blank, and BOX starts as `#`:

```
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

Checked on `d1e3cf61` with the command line: all 36 files in `web/src/examples` end with an answer on the symbolic machine as built, and each program gives the same answer in every language it is written in. They use 4 to 58 register tapes and 6 to 2,501 states. The longest rule is 104 characters.

## File Structure

| File | Responsibility |
|---|---|
| `crates/redextape-core/src/tm/symbolic/cursor.rs` (new) | stepping a symbolic machine: the only stepping loop, which `simulate` drives |
| `crates/redextape-core/src/tm/symbolic/syntax/print.rs` | one rule as text |
| `crates/redextape-core/src/viewmodel.rs` | both machines' projection for a renderer |
| `crates/redextape-core/src/sourcemap.rs` | states back to source, for a symbolic lowering |
| `crates/redextape-wasm/src/tm_leg.rs` (new) | a session's TM leg of either kind, moved out of `session.rs` (4,615 lines) |
| `web/src/tape.ts` | a frame as rows and register cells, with no DOM |
| `web/src/regs-row.ts` (new) | the `regs` row's elements |
| `web/src/tm-pane.ts`, `tape-follow.ts`, `style.css` | putting the rows in the view |
| `web/src/flag-keys.ts`, `examples.ts`, `main.ts`, `session-worker.ts` | choosing the machine |

---

### Task 1: A cursor that steps a symbolic machine

**Files:**
- Create: `crates/redextape-core/src/tm/symbolic/cursor.rs`
- Modify: `crates/redextape-core/src/tm/symbolic/sim.rs`, `crates/redextape-core/src/tm/symbolic.rs`
- Commit with it: this plan

**Interfaces:**
- Produces:

```rust
pub struct SymbolicCursor<M> { /* private */ }
impl<M: Borrow<Machine>> SymbolicCursor<M> {
    pub fn new(m: M, caps: TmCaps) -> SymbolicCursor<M>;   // from initial_tapes(m)
    pub fn tapes(&self) -> &[Tape];
    pub fn into_tapes(self) -> Vec<Tape>;
    pub fn state(&self) -> StateId;
    pub fn machine(&self) -> &Machine;
    pub fn steps_taken(&self) -> u64;
    pub fn status(&self) -> Option<TmStatus>;
    pub fn rule(&self) -> Option<usize>;                    // the rule the next step fires
    pub fn step(&mut self) -> bool;                         // false once the run has ended
    pub fn raise_cap(&mut self, extra_steps: u64, extra_cells: u64);
}
```

- `simulate(m, caps, watch) -> Final` keeps its signature.

- [ ] **Step 1: Write the failing tests** in `cursor.rs`, on `1 + 2` lowered as built:

```rust
fn a_halt_at_exactly_the_step_budget_is_a_halt()
    // steps: 4 → status Some(Halted), steps_taken 4;  steps: 3 → Some(HitCap), steps_taken 3
fn a_raised_cap_carries_on_from_where_the_run_stopped()
    // steps: 3, run out, raise_cap(1, 0) → status None, then Halted at 4 with cell 0 of rr == Cell::Int(3)
fn rule_names_the_rule_the_next_step_fires()
    // [Some(0), Some(0), Some(0), Some(0), None] over the five configurations
fn a_rule_whose_write_has_no_value_is_not_the_one_named()
    // i64::MAX + 1: in pc2 rule() == Some(1), the route to overflow
fn a_halted_cursor_stays_halted()
    // step() == false twice, raise_cap changes neither status nor tapes
```

- [ ] **Step 2:** `cargo nextest run -p redextape-core symbolic::cursor`. Expected: does not compile, `SymbolicCursor` not found.
- [ ] **Step 3: Implement the cursor,** ending a run in `TmCursor::next`'s order, and make `simulate` a loop over it that calls `watch` on the start state and after each step. One stepping loop is left.
- [ ] **Step 4:** `cargo nextest run -p redextape-core symbolic` and `--test three_way_oracle`. Expected: PASS, with no expected value changed.
- [ ] **Step 5: Commit** "Step a symbolic machine with a cursor".

---

### Task 2: A symbolic rule as text, in the listing and the diagram

**Files:**
- Modify: `crates/redextape-core/src/tm/symbolic/syntax/print.rs`, `crates/redextape-core/src/viewmodel.rs`
- Modify: `web/src/state-table.ts`, `web/src/tm-pane.ts` (`#tableRows`), `web/src/local-level.ts` (`ruleLabel`), `web/src/types.ts`
- Test: `print.rs`, `web/tests/node/state-table.test.ts`, `web/tests/node/local-level.test.ts`

**Interfaces:**
- Produces, in core:

```rust
pub struct RuleText { pub text: String, pub parts: Vec<String> }
pub fn rule_text(m: &Machine, rule: &Rule) -> RuleText;     // tm::symbolic

#[serde(untagged)]
pub enum RuleView { Cells(CellRuleView), Symbolic(SymbolicRuleView) }
pub struct CellRuleView { /* today's RuleView: read, write, moves, next */ }
pub struct SymbolicRuleView {
    pub text: String,
    pub parts: Vec<String>,
    /// The tapes it writes, in tape order.
    pub writes: Vec<usize>,
    pub next: StateId,
}
```

- On the page, `RuleView` is `CellRuleView | SymbolicRuleView`, told apart by `'text' in rule`; `rule.next` needs no test. `parts` is the condition, then each write, then each move, without the `goto`: the diagram's edge already says where the rule goes.

- [ ] **Step 1: Write the failing core tests** in `print.rs`:

```rust
fn a_rule_alone_reads_as_its_line_in_the_file()
    // for every rule of every machine lowered from the 36 example programs:
    // rule_text(m, r).text == the rule's line in print_symbolic(m, ty), trimmed
fn a_rules_parts_are_its_condition_then_what_it_does()
    // sum-to.rxt, state ret, rule 1:
    // ["if stack is number", "r12 := stack", "stack := _", "move stack L"]
    // sum-to.rxt, state pc0, rule 0: []
```

- [ ] **Step 2:** Run them. Expected: `rule_text` not found.
- [ ] **Step 3: Implement `rule_text`** on the printer's own `rule`, and the `RuleView` enum. `TmProgram::of` builds `Cells`.
- [ ] **Step 4: Write the failing web tests:**

```ts
// state-table.test.ts: 'gives a symbolic rule as its text'
expect(index.row(1)).toEqual({ kind: 'rule', stateId: 0, ruleIndex: 0, text: '-> r0 := 1, goto pc1', next: 1 })
// local-level.test.ts: 'labels a symbolic edge with the rule’s parts, and a bare goto with *'
expect(ruleLabel(symbolicRule, [])).toEqual(['if r3 == 0', 'r0 := 1'])
expect(ruleLabel(gotoOnly, [])).toEqual(['*'])
```

- [ ] **Step 5: Implement.** The listing's row shows `text` as it is; `ruleLabel` gives `parts`. A char rule's row and label are unchanged.
- [ ] **Step 6:** Run the two node files, `pnpm run typecheck`, `cargo nextest run -p redextape-core viewmodel print`. Expected: PASS.
- [ ] **Step 7: Commit** "Give a symbolic rule to the page as its text".

---

### Task 3: The symbolic machine in the view model and the source map

**Files:**
- Modify: `crates/redextape-core/src/viewmodel.rs`, `sourcemap.rs`, `tm/symbolic/sim.rs` (`Tape`), `tm/symbolic/machine.rs` (`Display` for `Cell`), `tm/symbolic.rs`
- Modify, for the changed field types: `crates/redextape-wasm/src/session.rs`, `crates/redextape-core/examples/frame_cost_probe.rs`, and the web fixtures that build a `TmProgram` by hand
- Test: `crates/redextape-core/tests/viewmodel_contract.rs`, `sourcemap.rs`

**Interfaces:**
- Consumes: `SymbolicCursor`, `rule_text`, `SymbolicRuleView`.
- Produces:

```rust
pub struct TmProgram { /* as today, but: */
    pub width: Option<usize>,                    // None for a symbolic machine; number | null on the page
    pub symbolic: Option<Vec<SymbolicTape>>,     // None for a char machine; a tape each, in tape order
}
pub struct SymbolicTape { pub name: String, pub kind: SymbolicTapeKind, pub registers: Vec<String> }
/// 'register' for Reg, 'count' for Pairs and Boxes, 'shared' for Shared, the one kind with registers, and
/// 'cells' for the rest.
pub enum SymbolicTapeKind { Register, Count, Shared, Cells }

impl TmProgram { pub fn of_symbolic(m: &symbolic::Machine, map: Option<&SourceMap>) -> TmProgram; }
impl TmState {
    pub fn window_symbolic<M: Borrow<symbolic::Machine>>(
        c: &SymbolicCursor<M>, map: Option<&SourceMap>, radius: usize) -> TmState;
}
pub struct TmState { /* as today, but: */ pub window: Vec<String> }   // the wire shape is unchanged

pub fn build_symbolic_tm_map(lowered: &Lowered, lowering: &symbolic::Lowering) -> TmMap;
pub fn result_heap_runs(m: &Machine, tapes: &[Tape], ty: &Ty) -> Vec<(usize, usize)>;   // tm::symbolic
impl symbolic::Tape {
    pub fn head_index(&self) -> usize;                       // both as sim::Tape's: counted from the
    pub fn window(&self, radius: usize) -> (Vec<Cell>, usize); // leftmost cell written or visited
}
```

- A cell prints as `_`, `#` or its number (`-3`). A symbolic window is its cells joined by one space; a char window is its characters, as now. `alphabet` is empty for a symbolic machine.

- [ ] **Step 1: Write the failing tests** in `viewmodel_contract.rs`:

```rust
fn a_symbolic_frame_holds_each_tapes_cells()
    // 1 + 2 after 3 steps: state "pc3", rule Some(0), heads and window_start all 0,
    // window == ["3", "1", "2", "0", "0", "0", "_", "_", "#"]
fn a_symbolic_window_is_cut_to_the_radius_and_says_where_it_starts()
    // sum-to.rxt while ret.pop.* runs, radius 2: STACK's window has at most 5 cells split on ' ',
    // and cells[heads[i] - window_start[i]] is the cell under the head
fn a_symbolic_program_says_what_each_tape_holds()
    // 1 + 2: kinds [Register×3, Count×2, Cells×4], width None;  map-fold.rxml: exactly one Shared, registers[0] == "r52"
fn a_symbolic_list_result_names_the_pairs_it_reaches()
    // let x = [9]; [1, 2]: [(2, 6)], the pairs holding 2 and 1, without cells 0 and 1, which hold 9's
```

  and in `sourcemap.rs`:

```rust
fn a_symbolic_machine_links_the_constructs_a_char_machine_links()
    // over the example programs that build at both: node_to_tm has the same keys for binary and symbolic,
    // every pc{i} state's instruction is i, and ret, halt and overflow have none
```

- [ ] **Step 2:** Run them. Expected: the new names are not found.
- [ ] **Step 3: Implement.** `build_tm_map` and `build_symbolic_tm_map` share the loop over states and origins. `result_heap_runs` takes its pairs from `decode.rs`'s `reached_cells`; pair `i`, from 0, is HEAP's cells `2i` and `2i + 1`. With `window` a `Vec<String>`, the `tape_windows` serde module goes.
- [ ] **Step 4:** `cargo nextest run -p redextape-core -p redextape-wasm` and `pnpm run typecheck`. Expected: PASS.
- [ ] **Step 5: Commit** "Project the symbolic machine for a renderer".

---

### Task 4: Drawing the tapes

**Files:**
- Create: `web/src/regs-row.ts`, `web/tests/browser/tm-regs-row.test.ts`
- Modify: `web/src/tape.ts`, `web/src/tm-pane.ts`, `web/src/tape-follow.ts`, `web/src/style.css`
- Test: `web/tests/node/tape.test.ts`, `web/tests/node/tape-follow.test.ts`

**Interfaces:**
- Consumes: `TmProgram.symbolic`, `SymbolicRuleView.writes`, `TmState.window`; `TmPane.render(frame, controls, before)`, whose `before` is the frame one step earlier or `null`.
- Produces, in `tape.ts`:

```ts
export type RegCell = { tape: number; name: string; value: string; written: boolean; result: boolean; count: boolean }
export type TapeRow = { /* as today, and: */ registers: readonly string[] | null }  // a shared tape's, one per cell shown
/** The tapes the step into this frame wrote: the rule `before` was about to fire. Empty for `null`. */
export function writtenTapes(program: TmProgram, before: TmState | null): ReadonlySet<number>
/** The regs row's cells: every 'register' and 'count' tape in tape order, so pairs and boxes come last. */
export function regCells(state: TmState, program: TmProgram, before: TmState | null, result: boolean): RegCell[]
/** `tapeRows` over the tapes that are rows: all of a char machine's, a symbolic machine's 'shared' and 'cells'. */
export function tapeRows(state: TmState, names: readonly string[], program?: TmProgram): TapeRow[]
```

  and in `tape-follow.ts`: `nearestScrollLeft(from: number, to: number, viewport: number, at: number, total: number): number`, the smallest move that shows `from..to`.

**What it looks like** (mockup B):

- The `regs` row is first. Each cell is the tape's name, small and dim, above its value. `pairs` and `boxes` stand a little apart at the end. A written cell has the outline `.cell.head` has.
- A shared tape comes next, as an ordinary row whose cells carry their register's name the same way, with its head marked.
- `work`, `stack`, `heap` and `box` follow. Their cells are as wide as their numbers, with a small gap.
- The label column fits `shared`. The row's height is the same whatever is written, so stepping moves nothing below it.
- The result's mark goes on the `rr` cell, on its own tape or the shared one, and on HEAP's reached pairs as today.

- [ ] **Step 1: Write the failing node tests** in `tape.test.ts`:

```ts
'splits a symbolic window at its spaces'          // '12 -3 _ #' → ['12', '-3', '_', '#']
'reads what a step wrote off the frame before it' // before in pc2 with rule 0 → Set {0}; before null → empty;
                                                  // before.rule null → empty
'outlines both registers of a step that writes two' // a cons: writes [heap, pairs, rr] → regs cells pairs and rr
'names a shared tape’s cells from where its window starts' // window_start 3 → registers.slice(3, 3 + cells)
'marks rr on the shared tape when that is where it lives'
'says a regs row to a screen reader'
  // 'registers, 5 cells; this step wrote rr: 3'  and  'registers, 5 cells; this step wrote none of them'
```

  and in `tape-follow.test.ts`: `nearestScrollLeft(100, 120, 200, 0, 500) === 0` (in sight), `(300, 320, 200, 0, 500) === 120`, `(50, 70, 200, 100, 500) === 50`.

- [ ] **Step 2:** `pnpm exec vitest run --project node tests/node/tape.test.ts tests/node/tape-follow.test.ts`. Expected: FAIL, the functions are missing.
- [ ] **Step 3: Implement `tape.ts` and `nearestScrollLeft`.** Run again. Expected: PASS, the char cases unchanged.
- [ ] **Step 4: Write the failing browser tests** in `tm-regs-row.test.ts`, with `mountTmFixture` and hand-built programs:

```ts
'draws every one-cell tape in one row, the counts last'   // names in order: rr r0 r1 pairs boxes; rows after: work stack heap box
'outlines the written cell and moves nothing below the row' // two frames: the outline moves r0 → r1; the work row's top is equal
'keeps a 20-digit result inside a 320px view'             // Review Focus 1: the pane's scrollWidth <= clientWidth; the row's
                                                          // scrollWidth > clientWidth; rr's box lies inside the row's
'outlines nothing with no frame before'                   // Review Focus 2
'scrolls the row only when the written cell is out of sight' // 40 registers: scrollLeft 0 while r1 is written, then > 0 for r38
'stops following when the row is scrolled by hand, and follows again from the menu'
'draws a shared tape with its registers’ names and its head'  // Review Focus 5
'shows no width in the status line'
```

  A geometry assertion reads boxes, not text.

- [ ] **Step 5: Implement** the row and the pane. `TapeFollow` takes each row's way of following: centred for a head, nearest for `regs`.
- [ ] **Step 6:** Run the new file and `tm-tape-follow`, `tm-tape-scroll`, `tm-status-line`, `tm-view-narrow`, `result-tm`, `result-list`, `cut-text` and the `state-diagram-local-*` files in the `browser` project. Expected: PASS.
- [ ] **Step 7: Commit** "Draw the symbolic machine's registers as one row".

---

### Task 5: A session runs the symbolic machine

**Files:**
- Create: `crates/redextape-wasm/src/tm_leg.rs`
- Modify: `crates/redextape-wasm/src/session.rs`, `crates/redextape-wasm/src/lib.rs`, `web/src/session-worker.ts` (its words for each flag error)
- Modify: `crates/redextape-core/src/tm/symbolic.rs` and `crates/redextape-cli/src/run.rs` (one `SIGNED_OVERFLOW`, moved to core)
- Test: `session.rs`

**Interfaces:**
- Consumes: everything Tasks 1 and 3 produce; `symbolic::lower_for`, `symbolic::outcome`, `decode_rxm_ty_opaque`, `flags::symbolic_tm_key`.
- Produces:

```rust
pub(crate) enum TmLeg { Char(CharLeg), Symbolic(SymbolicLeg) }
impl TmLeg {
    fn program(&self) -> &TmProgram;
    fn status(&self) -> RunStatus;
    fn steps_taken(&self) -> u64;
    fn step(&mut self) -> bool;
    fn raise_cap(&mut self, extra_steps: u64, extra_cells: u64);
    fn rewind(&mut self);
    fn state(&self, map: &SourceMap, radius: usize, ty: &Ty, language: Language) -> TmState;
    fn value(&self, ty: &Ty, language: Language) -> Decoded;
    fn tape_slice(&self, tape: usize, from: usize, to: usize) -> Result<Vec<String>, SessionError>;
}
FlagErrorKind::NotWithEncoding { flag: &'static str, encoding: Option<&'static str> }
    // "flag --reg-tapes is not accepted with encoding \"binary\""
```

- `Session::compile_at` and `compile_with_caps` take `kind: impl Into<MachineKind>`, so the tests that pass an `EncodingKind` stay as they are. `TmStatus.width` is `None` for a symbolic leg.
- `encodings()` still lists two names until Task 6, so the site doesn't offer the machine yet.

- [ ] **Step 1: Move the char leg** into `tm_leg.rs` behind `TmLeg`, with one variant and no change in behaviour. `cargo nextest run -p redextape-wasm`. Expected: PASS, with only `tape_slice`'s expected type changed. Commit "Move a session's TM leg into its own module".
- [ ] **Step 2: Write the failing tests** in `session.rs`:

```rust
fn a_symbolic_leg_steps_to_its_value()
    // 1 + 2: ensure_tm("--encoding symbolic") == "tm:0:symbolic:auto"; total_steps Some(4); width None; value "3"
fn a_register_tape_count_makes_a_leg_of_its_own()
    // "--encoding symbolic --reg-tapes 2" → "tm:0:symbolic:2", 8 tapes, one of them shared, value "3"
fn a_symbolic_leg_rewinds_and_raises_its_cap()
fn a_signed_overflow_names_the_range_and_no_width()          // Review Focus 3
    // 9223372036854775807 + 1: Fault { message: "integer overflow: a signed number left the 64-bit range" },
    // status available, and the cursor steps to the state named overflow
fn a_division_by_zero_stops_at_the_cap_and_marks_nothing()   // Review Focus 3
    // 1 / 0: Capped, Unfinished; after raise_tm_cap_for, Capped again further on; no frame has a result
fn a_symbolic_run_gives_every_examples_value()
    // the example files, against the rxm leg's value
fn a_symbolic_list_marks_its_pairs_at_the_halt()
fn a_symbolic_line_is_taken_at_both_doors()                  // replaces ..._is_refused_at_both_doors
fn a_flag_the_encoding_does_not_take_names_the_encoding()    // replaces a_register_tape_count_is_refused_...
    // "--encoding binary --reg-tapes 3", "--encoding symbolic --field-width 8"
fn a_width_pinned_beside_symbolic_is_refused_by_compile()
```

- [ ] **Step 3:** Run them. Expected: FAIL, `bad value "symbolic" for --encoding`.
- [ ] **Step 4: Implement** the second variant and open both doors: `not_run` goes, and `parse_leg_line` gives a `MachineKind`. A lowering that answers `None` declines as `TooLarge`.
- [ ] **Step 5:** `cargo nextest run -p redextape-wasm -p redextape-cli`. Expected: PASS.
- [ ] **Step 6: Commit** "Run the symbolic machine in a wasm session".

---

### Task 6: Choosing it on the site

**Files:**
- Modify: `crates/redextape-wasm/src/lib.rs` (`encodings`, `compile`, `compileWithCaps`), `crates/redextape-wasm/tests/browser.rs`
- Modify: `web/src/examples.ts`, `flag-keys.ts`, `main.ts`, `tm-pane.ts`, `field-width.ts`, `session-worker.ts`, `result-mark.ts`, `protocol.ts`
- Create: `web/tests/browser/tm-symbolic.test.ts`
- Test: `web/tests/node/examples.test.ts`, `web/tests/browser/{examples,tm-encoding,field-width,session-memory}.test.ts`

**Interfaces:**
- `encodings()` gives `MachineKind::ALL`'s names: `unary`, `binary`, `symbolic`.
- `flag-keys.ts`: `export const SYMBOLIC = 'symbolic'`; `defaultTmKey('symbolic', 8) === 'tm:0:symbolic:auto'`; `flagsLineForTm('symbolic', 8) === '--encoding symbolic'`.
- `EXAMPLE_ENCODINGS` is `['unary', 'binary', 'symbolic']`, and every example's TM outcome under symbolic is `ended`.
- A symbolic leg's `LegProgram.tapeNames` come from `program.symbolic`; a char leg's from `tapeNames()` as now.

- [ ] **Step 1: Write the failing tests:**

```ts
// tm-symbolic.test.ts, the app mounted, sum-to.rxt chosen
'offers symbolic third in the encoding group'
'runs it, marks 15 on rr, and lists rules as text'        // the listing holds '-> r1 := r8 + r9, goto pc10'
'follows the run in the source and rxm views'             // the state of rxm instruction 9 links to line 9 and back
'hides the width box and the status line’s width'
'brings a pinned width back with binary'                  // Review Focus 4: binary, 8 → symbolic → a reload → binary: 8
'opens a link that holds symbolic and a width'            // Review Focus 4
'draws first-big.rxml’s shared tape'                      // Review Focus 5: every drawn cell's name matches its register
'switches encodings while a run is playing'               // no error on the page; the new run starts at step 0
'does not call its result little-endian'
```

  and `examples.test.ts` in both projects goes red by itself once `encodings()` has three names.

- [ ] **Step 2:** Build the wasm package, run them. Expected: FAIL.
- [ ] **Step 3: Implement.** The width box is hidden through `SYMBOLIC` in one place, `fieldWidthControl`'s caller. `fieldWidth` in `main.ts` is left as it was, which is what brings the width back.
- [ ] **Step 4: Measure what a symbolic frame costs.** Add a symbolic leg (`map-fold.rxml`, the most tapes) to `session-memory.test.ts`, and record retained heap against `tmFrameBytes`'s charge. If the ratio is over 1, charge a symbolic frame the difference per tape; a char frame's charge does not change. Put the ratio in the roadmap entry.
- [ ] **Step 5:** Run the files named above, `result-mark` and `results` in `node`, `worker` and `multi-flags-worker` in `browser`, `session-memory` in the project that holds it, `pnpm run typecheck`, and `scripts/check-all.sh --browser-only`. Expected: PASS.
- [ ] **Step 6: Commit** "Offer the symbolic machine in the TM view's menu".

---

### Task 7: A first visit opens on it

**Files:**
- Modify: `web/src/examples.ts` (`DEFAULT_ENCODING`), `web/src/sessions.ts` (its `defaultTmKey('unary', null)`), `crates/redextape-core/src/flags.rs`, `crates/redextape-wasm/src/session.rs` (`ensure_tm`), `crates/redextape-cli/src/flags_agreement.rs`
- Test: `web/tests/browser/first-load.test.ts`, and the files that start from the default because they clear or remove the stored program (`rg -l "removeItem\(PROGRAM_STORAGE_KEY|localStorage\.clear\(|DEFAULT_ENCODING" web/tests` lists 24)

**Interfaces:**
- `flags::VIEW_ENCODING: MachineKind = MachineKind::Symbolic`, what a view's line with no `--encoding` means in `leg_key`, `parse_line` and `ensure_tm`.

- [ ] **Step 1: Write the failing tests:**

```ts
// first-load.test.ts
'opens on sum_to(5) under symbolic, in Explorer'
'keeps a stored program’s own encoding'            // stored under binary → opens under binary
'agrees with core about a line that names no encoding'
expect(parseViewFlags('tm', '').key).toBe(defaultTmKey(DEFAULT_ENCODING, null))
```

```rust
fn a_view_line_with_no_encoding_is_the_sites_machine()   // flags.rs: "" and "--reg-tapes 3" taken, "--field-width 8" refused
```

  `flags_agreement.rs` compares a TM line that names no encoding as `emit` reads it with `--encoding symbolic` in front, since only there do the two defaults differ.

- [ ] **Step 2:** Run them. Expected: FAIL, `binary`.
- [ ] **Step 3: Change the two defaults.**
- [ ] **Step 4: Go through the 24 files.** One about the default moves to symbolic. One about binary, a width, or a step count written for a char machine says so by storing its program under that encoding before it mounts, as `setup.ts` does with `unary`. No test is dropped, and no expected value is changed only to make it pass.
- [ ] **Step 5:** Run those files and `cargo nextest run -p redextape-core -p redextape-wasm -p redextape-cli flags`. Expected: PASS.
- [ ] **Step 6: Commit** "Open the site on the symbolic Turing machine".

---

### Task 8: Docs, a build to try, and the roadmap entry

**Files:**
- Modify: `web/help.html`, `docs/architecture.md`, `docs/language.md`, `docs/development.md` (its count of wasm browser tests, if Task 6 changed it), `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`
- Test: `web/tests/node/pages.test.ts`

- [ ] **Step 1: Write the failing test.** `pages.test.ts` already holds the help page's list of encodings to `EXAMPLE_ENCODINGS`. Add: the page says what the `regs` row is, and says "little-endian" and "tape field" only about unary and binary.
- [ ] **Step 2: Rewrite the help page's TM section** around the machine a visitor now sees first: the `regs` row, the outline, the rules as text, then unary and binary as the strict machines.
- [ ] **Step 3: Update the docs.** `architecture.md`: the site runs all three machines, the TM row of the view table, and the item under "Not built yet" goes. `language.md`: the symbolic machine is on the site too. Run `scripts/check-doc-figures.sh`.
- [ ] **Step 4: Serve a build beside `main`** and give Davey both addresses, for Firefox. Hold the PR until Davey has tried it.
- [ ] **Step 5: Whole-branch review** by a fresh reviewer, then every finding fixed, nits included.
- [ ] **Step 6: Append the roadmap entry,** after the review: what was built, the checks run, step counts of the 36 examples on the three machines, the frame-cost ratio, and what is left open.
- [ ] **Step 7:** `scripts/check-scoped.sh origin/main..HEAD`, then the tiers `docs/development.md` names for a wasm crate, an exported type and web code. Commit "Document the symbolic machine on the site".

## Not in this PR

- A control for `--reg-tapes`, and a flags box in the view's header, which is the compile-flags lane's next PR. It touches the same files, so whichever lands second rebases.
- One-way and single-tape reductions of a symbolic machine.
- The README's screenshot, which is hosted outside the repo and retaken after the deploy.
