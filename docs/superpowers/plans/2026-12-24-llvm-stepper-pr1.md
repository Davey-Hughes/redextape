# llvm stepper PR 1: Run the LLVM IR in Rust, Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `redextape-llvm` runs the module the llvm view lists, one LLVM instruction per step, and `pkg-llvm/` offers that run to a page. Nothing on the site changes.

**Architecture:** `ll_text.rs` builds an instruction value for each line and prints the line from it; `LlModule` carries those values. A stepper in `redextape-llvm`, modelled on `redextape-clif`'s, runs them and answers runtime calls with `redextape-native-rt`'s `Runtime`. A leg with a cursor and a scout, and a wasm class over it, have the shape of clif's.

**Tech Stack:** Rust; `cargo nextest`; `proptest`, `ts-rs`, `wasm-bindgen` at the versions the sibling crates use.

**Spec:** `docs/superpowers/specs/2026-12-24-llvm-stepper-design.md`. This plan is its pull request 1. Pull request 2, the view, gets its own plan once the web lanes have merged.

## Global Constraints

- The module's text does not change by a character: no `.ll` or `.opt.ll` snapshot is edited.
- `redextape-native` with `ll` alone, `redextape-llvm` and `redextape-llvm-wasm` build for wasm32 with neither LLVM nor Cranelift.
- No wasm package exports an `rt_*` function: every path from one to `redextape-native-rt` leaves its `link-names` feature off.
- `llvmIr`, `LlvmInput`, `LlvmListing`, `LlvmLine` and `LlvmFunction` keep their shape, since the page uses them until pull request 2. No file under `web/` changes but the one test Task 5 adds.
- No panic on any input: an impossible state ends the run as `Broken` with a message.
- No new third-party dependency beyond ones a sibling crate already has at the same version.
- A comment gives a reason, never history. "redextape", "clif" and "llvm" (the view) are lowercase in prose. No assistant credit. Never pass `--no-verify`.
- One heavy run (build, test, committing hook) at a time.

## Review Focus

1. A list or box handle that is stored to a slot, loaded, passed to a function and returned: it still reads as a list or box, or the heap panel loses its arrows. Task 4, `tags_cross_slots_calls_and_returns`.
2. Recursion 30,000 deep: it finishes where compiled code does, and dropping the stepper does not overflow the stack. Task 3, `the_measure_programs_end_where_the_jit_does_at_default_caps`.
3. `i64::MIN / -1` and a zero divisor: the program's own fault, never a panic in debug or release. Task 3, `every_faulting_instruction_ends_at_its_call`.
4. A loop that runs an rxm instruction a second time: its temporaries hold this pass's values, not the last one's. Task 4, `temporaries_are_the_current_instructions`.
5. A function named so that LLVM must quote or number it: the call reaches the right function, by index and never by name. Task 1, `a_call_names_its_callee_by_index`.

---

### Task 1: The writer builds instruction values

**Files:**
- Create: `crates/redextape-native/src/ll_inst.rs` (the types below and the printing of one instruction)
- Modify: `crates/redextape-native/src/ll_text.rs` (`Block`, `FnWriter`, `write_function`, `Intrinsic` moves out)
- Modify: `crates/redextape-native/src/lib.rs` (`mod ll_inst;` and exports, under `ll`; `RtFn` exported under `ll` too)
- Test: the test module of `ll_text.rs`

**Interfaces — produces**, all `pub` and re-exported from `redextape_native`:

```rust
/// An index into `LlBody::values`: a slot or a temporary.
pub type ValueId = u32;

pub enum LlOperand { Value(ValueId), Param(u32), Const(u64) }

pub enum LlPred { Eq, Ne, Ult, Ule, Ugt, Uge, Slt, Sle, Sgt, Sge }

/// Which half of the pair an overflow intrinsic returns.
pub enum LlPart { Word, Flag }

pub enum LlInst {
    Alloca { slot: ValueId },
    Load { dst: ValueId, slot: ValueId },
    Store { value: LlOperand, slot: ValueId },
    /// Block targets index `LlBody::blocks`.
    Br { to: u32 },
    CondBr { cond: ValueId, then: u32, otherwise: u32 },
    /// `args` leaves out the runtime pointer, which every such call passes first.
    CallRt { dst: Option<ValueId>, f: RtFn, args: Vec<LlOperand> },
    /// `callee` indexes `LlModule::functions`.
    CallSub { dst: ValueId, callee: u32, args: Vec<LlOperand> },
    CallIntrinsic { dst: ValueId, f: Intrinsic, x: LlOperand, y: LlOperand },
    Extract { dst: ValueId, pair: ValueId, part: LlPart },
    Icmp { dst: ValueId, pred: LlPred, x: LlOperand, y: LlOperand },
    Zext { dst: ValueId, bit: ValueId },
    Select { dst: ValueId, cond: ValueId, then: LlOperand, otherwise: LlOperand },
    And { dst: ValueId, x: ValueId, y: ValueId },
    Sdiv { dst: ValueId, x: LlOperand, y: LlOperand },
    Srem { dst: ValueId, x: LlOperand, y: LlOperand },
    Ret { value: LlOperand },
}

pub enum LlBlockKind { Prologue, Body, Exit, Cont, Trap }

pub struct LlBlock {
    pub name: String,
    pub kind: LlBlockKind,
    /// As `LlLine::pc` of the block's lines.
    pub pc: Option<usize>,
    pub insts: Vec<LlInst>,
    /// The index of its label's line in `LlModule::lines`; instruction `i` is line `first_line + 1 + i`.
    pub first_line: usize,
}

pub struct LlBody {
    /// The word parameters, `%1` up; `%0` is the runtime pointer.
    pub params: u32,
    /// Each value's name without its `%`, as it prints.
    pub values: Vec<String>,
    /// The slots, in the order the prologue makes them.
    pub slots: Vec<ValueId>,
    pub blocks: Vec<LlBlock>,
}
```

`LlFunction` gains `pub body: LlBody`. `Intrinsic` becomes `pub` with its variants and `ALL` as they are.

- [ ] **Step 1: Write the failing tests** in `ll_text.rs`, each over every snapshot program and every `edge_programs()` program:
  - `each_instruction_prints_its_line`: for every block and instruction, the line at `first_line + 1 + i` is two spaces and the instruction printed, and carries the block's `pc`; the label's line starts with the block's name; every line of a function between its `define` and its `}` that is not blank is a label or an instruction counted once.
  - `a_call_names_its_callee_by_index`: for each `CallSub`, the line contains `@{functions[callee].name}(`. Assert that `edge_programs()` supplies at least one callee whose name is quoted and one numbered by LLVM.
  - `a_temporary_is_used_only_by_its_own_rxm_instruction`: every value that is not a slot is defined once, in a block whose `pc` is `Some`, and every use of it is in a block of the same `pc`.
  - `every_form_is_written`: the programs together hold each `LlInst` variant, each `LlPred`, each `Intrinsic::ALL` and each `RtFn::ALL`. If `edge_programs()` lacks one (`rt_fail` is likely), add a program for it there.
- [ ] **Step 2: Run them and see them fail to compile.** `cargo nextest run -p redextape-native --no-default-features --features ll`
- [ ] **Step 3: Build values, then print.** `FnWriter` pushes `LlInst`s where it formats strings today, and one function prints an instruction given its `LlBody` and the module's function names. Names are still taken in the same order, since that order decides the numbers LLVM adds. The print `match` has no wildcard arm.
- [ ] **Step 4: Run them again,** with the crate's other `ll` tests. All pass, `every_snapshot_is_the_writers_text` among them, with no snapshot changed (`git status --short crates/redextape-native/snapshots` prints nothing).
- [ ] **Step 5: Prove they can fail.** One at a time from a saved copy: print `Slt` as `ult`; swap `CondBr`'s two labels; set `first_line` one too high. Each turns a named test red. Restore and `cmp`.
- [ ] **Step 6: With LLVM 23,** run `cargo nextest run -p redextape-native --no-default-features --features llvm,ll`. Without it, report it **NOT RUN**.
- [ ] **Step 7: Commit** as `Build the LLVM text from instruction values`.

### Task 2: One copy of the runtime-call rules

**Files:**
- Create: `crates/redextape-native/src/rt_calls.rs`
- Modify: `crates/redextape-native/Cargo.toml`, `crates/redextape-native/src/lib.rs`
- Modify: `crates/redextape-clif/src/stepper.rs`, `crates/redextape-clif/Cargo.toml`

**Interfaces — produces**, re-exported from `redextape_native` under a new feature `step = ["dep:redextape-native-rt"]`:

```rust
/// The word `import`'s `Runtime` method returns, with its tag, or `None` for one that returns nothing.
pub fn answer(rt: &mut Runtime<VecTags<WordTag>>, import: RtFn, args: [(u64, WordTag); 2]) -> Option<(u64, WordTag)>;
/// A cap's refusal of `import`, or `None` for an import no cap refuses.
pub fn refusal(import: RtFn) -> Option<(Tripped, RxmCap)>;
```

These, `stored_tag` and `answered_tag` move out of clif's `stepper.rs` with their doc comments, and the four unit tests of the last two go with them. Clif's behaviour does not change.

- [ ] **Step 1: Add the feature.** In `redextape-native`'s manifest, `redextape-native-rt` becomes `default-features = false`: the JITs bind the runtime by address and `aot.rs` asks for `link-names` by name, so neither needs the default. Say in the manifest's comment why it is off.
- [ ] **Step 2: Move the code and its tests.** `redextape-clif` turns on `step`.
- [ ] **Step 3: Check that nothing moved.** `cargo nextest run -p redextape-clif`, `cargo nextest run -p redextape-native --no-default-features --features step` and `cargo nextest run -p redextape-native` (the AOT oracle links executables, which shows the names are still there). Then `scripts/check-native-rt-symbols.sh`.
- [ ] **Step 4: Check the exports.** `cargo build --release --target wasm32-unknown-unknown -p redextape-clif-wasm`, then read the module's exports as `web/tests/node/clif-exports.test.ts` does. No name starts with `rt_`. As a control, turn the default feature back on, see the names appear, and restore.
- [ ] **Step 5: Add gate rows** in `scripts/check-all.sh` beside the `ll` rows: `base|clippy|-p redextape-native --no-default-features --features ll,step --all-targets` and `base|test|` of the same. Run `scripts/check-all.sh --list`.
- [ ] **Step 6: Commit** as `Share the runtime call rules between steppers`.

### Task 3: The stepper

**Files:**
- Create: `crates/redextape-llvm/src/stepper.rs`
- Modify: `crates/redextape-llvm/src/lib.rs`, `crates/redextape-llvm/Cargo.toml` (`redextape-native` with `ll` and `step`; `redextape-native-rt` with `default-features = false`; as dev-dependencies `redextape-native` with its default features, for the JIT, and `proptest`)
- Create: `crates/redextape-llvm/tests/common/mod.rs` (`corpus()` moves here from `tests/listing.rs`; `TIGHT`, `short`, `program_of` and `agrees` as clif's `tests/common/mod.rs` has them)
- Test: `crates/redextape-llvm/tests/agreement.rs`, `crates/redextape-llvm/tests/caps.rs`

**Interfaces — consumes:** Task 1's types; Task 2's `answer` and `refusal`. **Produces:**

```rust
/// The bytes a frame counts for each slot and each temporary it has room for.
pub const FRAME_BYTES_PER_VALUE: usize = 24;

pub enum LlvmEnd { Ran(RxmOutcome), Fault { pc: Option<u32>, why: String }, Capped(RxmCap), Broken(String) }

pub struct Stepper { /* private */ }
impl Stepper {
    pub fn new(module: Rc<LlModule>, caps: Caps, messages: Vec<String>) -> Stepper;
    pub fn step(&mut self) -> bool;
    pub fn run(&mut self, budget: u64) -> u64;
    pub fn status(&self) -> Option<&LlvmEnd>;
    pub fn steps_taken(&self) -> u64;
    pub fn raise_caps(&mut self, caps: Caps);
    pub fn runtime(&self) -> &Runtime<VecTags<WordTag>>;
}

/// The most temporaries `body` shows at once: the most any one rxm instruction sets, or its parameters if more.
pub fn temporaries_room(body: &LlBody) -> usize;

/// What a temporary holds.
pub(crate) enum Held { Word(u64, WordTag), Bit(bool), Pair(u64, bool) }
```

Each method means what clif's of the same name does; its doc comments are the reference. `messages` is `Program::fail_messages()`.

**Rules the signatures do not fix:**

- A frame keeps its function, block and instruction; its parameters; a word and tag per slot, unset until its first `store`; whether each slot was written outside the prologue; and the temporaries set since it entered the current rxm instruction. Entering a `Body` or `Exit` block clears the temporaries; entering `Cont` or `Trap` does not.
- A frame counts `FRAME_BYTES_PER_VALUE * (slots + temporaries_room)` bytes towards `caps.mem`. A call that would pass the cap is refused before anything is pushed. Main's frame is not counted. A const assertion holds the constant to at least `size_of` of what is stored per slot and per temporary, on wasm32 too.
- `UaddSat` and `UsubSat` saturate unsigned. The overflow intrinsics give the wrapped word and whether it overflowed. `Slt` to `Sge` compare signed. `Sdiv` and `Srem` truncate towards zero; a zero divisor or `i64::MIN / -1` ends the run `Broken`.
- Every arithmetic result is tagged `Value`. `load`, `store`, parameters and returns carry the tag they were given.
- Reading an unset slot or temporary, or any value of the wrong kind, ends the run `Broken` naming the value.
- Main's `ret` completes as a step and keeps its frame, as clif's does.

- [ ] **Step 1: Write `tests/agreement.rs`,** following clif's file of that name, with the one listing:
  - `the_corpus_is_the_snapshot_corpus`: 81 programs, as clif's test has it.
  - `the_stepper_ends_where_the_jit_does_at_tight_caps`: the JIT's ends are `[59, 2, 20]`, and the programs stopped at each cap are the three lists clif's test names.
  - `the_stepper_ends_where_the_jit_does_at_default_caps`: every program but the `measure-` ones, `[74, 2, 0]`.
  - `the_measure_programs_end_where_the_jit_does_at_default_caps`, `#[ignore = "slow tier: ..."]`: all five, `measure-box30000` with them, `[5, 0, 0]`. There is no list of exceptions.
  - `the_stepper_ends_where_the_jit_does_on_random_programs`: clif's proptest.
  - `steps_count_every_instruction`: `example-sum-to` takes 305 steps, `example-fact` 388 and `example-arithmetic` 23, each to `Ran` with 15, 24 and 42; a step after the end is `false` and adds nothing. (Counted on 2026-12-24 by an interpreter written apart from this one.)
  - `a_fault_ends_with_the_pc_of_the_call_that_faulted`: `fault-00` and `fault-01` at pc 1, "head of empty list" and "tail of empty list".
  - `every_faulting_instruction_ends_at_its_call`: the sixteen cases of clif's `nothing_after_a_faulting_call_is_stepped`, each ending `Fault` at the pc of its faulting instruction, with the same steps whether or not an instruction follows it.
  - `signed_programs_agree_with_rxm`: the programs of clif's `signed_rxm_programs_agree_with_rxm_and_keep_unsigned_clif_display` end as `run_rxm` does.
- [ ] **Step 2: Write `tests/caps.rs`,** each test having clif's namesake as its model:
  - `the_frame_memory_cap_stops_a_call_before_it_pushes`, `a_returned_frame_no_longer_counts`, `a_pause_stands_at_the_call_that_tripped`, `continuing_from_a_pause_reaches_where_a_fresh_run_does`, `raising_caps_elsewhere_changes_only_the_caps`.
  - `no_raise_or_rewind_breaks_a_run`, the proptest over random caps and moves, with `the_raise_and_rewind_cases_go_on_from_every_call_a_cap_refuses` proving that it reaches every site: `rt_tick`, `rt_enter`, `rt_cons`, `rt_box` and a subroutine call at the frame-memory cap. A rewind here is a new `Stepper`.
- [ ] **Step 3: Run both and see them fail to compile.** `cargo nextest run -p redextape-llvm`
- [ ] **Step 4: Write the stepper.** The `match` on `LlInst` has no wildcard arm.
- [ ] **Step 5: Run both and see them pass.** Then the slow one: `cargo test --release -p redextape-llvm --test agreement -- --ignored`.
- [ ] **Step 6: Prove they can fail.** One at a time from a saved copy: make `UsubSat` wrap; make `Slt` compare unsigned; skip setting the fault's pc; count a frame after pushing it. Name the test each turns red. An edit that leaves all green is a gap: close it.
- [ ] **Step 7: Commit** as `Step the LLVM IR as compiled code runs it`.

### Task 4: What a view reads

**Files:**
- Create: `crates/redextape-llvm/src/state.rs`
- Modify: `crates/redextape-llvm/src/lib.rs`, `crates/redextape-llvm/Cargo.toml` (`ts` forwards `redextape-core/ts`)
- Test: `crates/redextape-llvm/tests/state.rs`, `crates/redextape-llvm/tests/ts_bindings.rs`

**Interfaces — produces.** A line is an index into `LlvmListing::lines`. Each type derives what its clif sibling in `state.rs` derives, `ts_rs::TS` included.

```rust
pub struct LlvmWindow { pub slots: usize, pub frames: usize, pub cells: usize, pub boxes: usize, pub result: usize }

/// One temporary, or in the setup one parameter: `%r11.v`, `%1`.
pub struct LlvmTemp { pub name: String, pub word: RxmWord }

pub struct LlvmSlot {
    pub name: String,
    /// `None` before its first `store`.
    pub word: Option<RxmWord>,
    /// Whether it holds an argument, or anything stored it since the setup.
    pub written: bool,
}

pub struct LlvmState {
    pub step: u64,
    /// The line about to run, or the one the run ended at.
    pub at: u32,
    /// `at` while the run can go on, a pause at a cap included, and `None` at any other end.
    pub next: Option<u32>,
    pub pc: Option<u32>,
    /// Whether the run stands inside a function's setup, past its first instruction.
    pub in_setup: bool,
    pub temps: Vec<LlvmTemp>,
    pub slots: Vec<LlvmSlot>,
    pub slots_len: usize,
    /// The slot or temporary of the running frame that the last step wrote.
    pub wrote: Option<String>,
    /// At a `Ran` end, the value main's `ret` names.
    pub returned: Option<String>,
    pub depth: usize,
    /// The top frames' lines, top first; in a caller, the call it waits on.
    pub frames: Vec<u32>,
    pub heap_len: usize,
    pub cells: Vec<RxmCell>,
    pub result: Option<ResultCells>,
    pub box_len: usize,
    pub boxes: Vec<RxmBox>,
}

impl Stepper { pub fn state(&self, window: LlvmWindow) -> LlvmState; }

/// A function's setup: the lines of its `prologue` block, its label first.
pub struct LlvmSetup { pub first: u32, pub last: u32 }

/// The listing with what a stepping view needs to know before it runs.
pub struct LlvmProgram {
    pub listing: LlvmListing,
    /// One per function, in `listing.functions`' order.
    pub setups: Vec<LlvmSetup>,
    /// The most `temporaries_room` of any function.
    pub temps_room: usize,
}
```

**Rules:** names keep their `%`. A word reads as `RxmWord::of` writes it. A bit reads `true` or `false` and a pair `{ 120, false }`, both tagged `Value`. In the setup, `temps` is the parameters `%1` up. A slot is listed once its `alloca` has run. The slots window keeps the first `slots` of them; a slot that `returned` names takes the last row when it is past the window, as clif's returned value does. `cells` and `boxes` are chosen as clif chooses them, from the slots and temporaries shown.

- [ ] **Step 1: Write `tests/state.rs`:**
  - `sum_to_reads_as_its_run`: `example-sum-to` after 89 steps stands at the line `  store i64 %ssub, ptr %r0, align 8` in `sum_to.0`, pc 13. `temps` is `%r11.v` 5, `%r12.v` 1, `%ssub` 4, in that order; `wrote` is `%ssub`; depth is 2, and the second frame's line is main's call of `@sum_to.0`. The slots read `%a0` 5, `%r0` 5, `%r1` 5, `%r2` 0, `%r3` 1, `%r4` 5, `%r5` 0, `%r6` 0, `%r7` 0, `%r8` 0, `%r9` 5, `%r10` 0, `%r11` 5, `%r12` 1, `%rr` 0, and only `%r2`, `%r6`, `%r10` and `%rr` are unwritten.
  - `the_setup_shows_its_parameters_and_the_slots_made_so_far`: the same run after 18 steps stands at `sum_to.0`'s first `alloca`, `in_setup` false, no slots, `temps` `%1` 5. After 19, `in_setup` is true and `%a0` has no word. After 20, `%a0` is 5 and written. After 49, at `i1`'s first line, all 15 slots are there, `in_setup` is false, `temps` is empty and `wrote` is `None`.
  - `temporaries_are_the_current_instructions`: at every step of every example, each name in `temps` is set in a block of the running `pc`, there are at most `temps_room` of them, and on the second pass of `sum_to`'s loop `%ssub` reads 3.
  - `tags_cross_slots_calls_and_returns`: in `example-map-fold`, a list handle is tagged `List` in its slot, in the temporary loaded from it, in the callee's `%a0` and in the caller's slot once returned. `lambda-limitation-02`, whose program makes a box, shows `Box` in the temporary `rt_box` sets and in the slot it is stored to.
  - `bits_and_pairs_read_as_llvm_writes_them`: in `example-fact`, the last `%mulo` reads `{ 24, false }`, and every comparison reads `true` or `false`; a program that adds 1 to `i64::MAX` reads `{ 9223372036854775808, true }` before it faults.
  - `a_ran_end_names_the_returned_value_and_its_cells`, `a_window_cuts_each_list_and_keeps_its_length`, `a_cons_after_a_fault_is_a_plain_number`: as clif's tests of those rules.
  - `every_position_is_an_instructions_line`: at every step of every example, `at` and each of `frames` is the line of an instruction, and `pc` is that line's.
  - `setups_are_the_prologue_blocks`: for every corpus program, line `first` is `prologue:` and line `last` starts with `  br label %`.
- [ ] **Step 2: Run and see it fail to compile;** write `state.rs`; run and see it pass.
- [ ] **Step 3: Add the new types to `generated()`** in `tests/ts_bindings.rs` and run `cargo nextest run -p redextape-llvm --features ts`. `step` crosses as a `number`, as `ClifState::step` does.
- [ ] **Step 4: Prove they can fail.** From a saved copy: keep the temporaries on entering a `Body` block; mark every stored slot written, the prologue's stores included. Name the tests that turn red.
- [ ] **Step 5: Commit** as `Read an LLVM run a step at a time`.

### Task 5: The leg and the wasm class

**Files:**
- Create: `crates/redextape-llvm/src/leg.rs`
- Modify: `crates/redextape-llvm/src/lib.rs`, `crates/redextape-llvm/Cargo.toml` (`redextape-wire`), `crates/redextape-llvm-wasm/src/lib.rs`, `crates/redextape-llvm-wasm/Cargo.toml`
- Test: `crates/redextape-llvm/tests/leg.rs`, `tests/ts_bindings.rs`
- Create: `web/tests/node/llvm-exports.test.ts`, `clif-exports.test.ts` for `pkg-llvm/`

**Interfaces — produces:**

```rust
/// As `redextape_clif::ClifInput`, which is the same value on the page. `LlvmInput` stays, for `llvmIr`.
pub struct LlvmRunInput { pub program: Program, pub ty: Ty, pub caps: Caps, pub language: Language }
/// As `redextape_clif::ClifStatus`.
pub struct LlvmStatus { pub run: RunStatus, pub cap: Option<RxmCap>, pub total_steps: Option<u64> }

impl LlvmLeg {
    pub fn new(input: LlvmRunInput) -> Result<LlvmLeg, LowerError>;
    pub fn program(&self) -> &LlvmProgram;
    pub fn find_end(&mut self, budget: u64) -> bool;
    pub fn status(&self) -> LlvmStatus;
    pub fn rewind(&mut self);
    pub fn step(&mut self) -> bool;
    pub fn state(&self, window: LlvmWindow) -> LlvmState;
    pub fn value(&self) -> Decoded;
    pub fn raise_cap(&mut self, extra_steps: u64);
}
```

`LlvmSession` in `redextape-llvm-wasm` has `ClifSession`'s methods and JavaScript names, with `new LlvmSession(input)` and `program()` in place of `listing()`. Its errors read `LlvmSession: not a clifInput(): <error>`, `decline_reason`'s sentence alone, and `state: not an LlvmWindow: <error>`.

- [ ] **Step 1: Write `tests/leg.rs`** from clif's: a run decodes to its value by the program's type; a list of functions, a string and a value too large to print each read as clif's tests say; a fault reads as `rxm_fault` words it; `total_steps` is known once the scout ends and survives a rewind; a raised step cap resumes, and a rewind restores the input's caps; a stack cap is final; a program the writer refuses builds no leg.
- [ ] **Step 2: Add `every_example_reads_the_value_clif_reads`:** over the corpus, `LlvmLeg::value()` at its end equals `ClifLeg::value()` at its own, with `redextape-clif` as a dev-dependency.
- [ ] **Step 3: Run and see it fail; write the leg and the class; run and see it pass.** The leg follows `crates/redextape-clif/src/leg.rs`, whose comments say why each rule holds. It needs no `self_cell`, since a `Stepper` owns its share of the module.
- [ ] **Step 4: Build for wasm32:** `cargo build --target wasm32-unknown-unknown -p redextape-llvm-wasm --lib`, and `-p redextape-llvm --lib --features ts`.
- [ ] **Step 5: Build the package** at the base and at this commit: `pnpm run build:llvm-wasm` in `web/`. Report both `.wasm` sizes, plain and `gzip -9`, and whether `wasm-opt` ran. Then `pnpm exec vitest run --project node tests/node/llvm-exports.test.ts` and `pnpm run typecheck`. Whatever the sandbox cannot run is **NOT RUN**, with its command.
- [ ] **Step 6: Commit** as `Offer the LLVM run from pkg-llvm`.

### Task 6: The LLVM tier, the docs and the whole gate

**Files:**
- Modify: `crates/redextape-llvm/Cargo.toml` (feature `llvm-jit = ["redextape-native/llvm"]`, which only tests use), `scripts/check-all.sh`, `docs/architecture.md`, `docs/development.md`, `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`
- Test: `crates/redextape-llvm/tests/llvm_jit.rs`

- [ ] **Step 1: Write `the_stepper_ends_where_llvms_jit_does`** in `tests/llvm_jit.rs`, behind `#![cfg(feature = "llvm-jit")]`: the corpus at `TIGHT`, and all but the `measure-` programs at `DEFAULT_CAPS`, against `redextape_native::llvm::compile_and_run(&prog, caps, OptLevel::O0)`, compared with `agrees`.
- [ ] **Step 2: Add gate rows** `llvm|clippy|-p redextape-llvm --features llvm-jit --all-targets` and `llvm|test|-p redextape-llvm --features llvm-jit`. In `docs/development.md`'s table of extra checks, the row that calls for `--llvm-only` gains `redextape-llvm`, and `scripts/check-scoped.sh`'s `need_llvm` case for `crates/redextape-native/*` gains `crates/redextape-llvm/*`.
- [ ] **Step 3: Update `docs/architecture.md`:** the crate table's `redextape-llvm` row says it writes a program's LLVM IR as lines and steps it, without LLVM. The site table's llvm row still says *follows rxm*, which stays true until pull request 2.
- [ ] **Step 4: Append the roadmap entry,** shaped like the ones before it: what landed, the gate's results, the package's size before and after, and that the view does not use the stepper yet.
- [ ] **Step 5: Run the gate.** `scripts/check-all.sh --no-llvm --no-browser`, then `--llvm-only` where there is LLVM 23, then `cargo test --release -p redextape-llvm -- --ignored`. Report counts and failures as printed.
- [ ] **Step 6: Commit** as `Hold the LLVM stepper to LLVM's own JIT`.

## Done when

- Every test above passes, no snapshot changed, and each named sabotage turned a test red.
- The pull request's title is `Run the LLVM IR a step at a time in Rust`.
- The whole branch diff has had an independent review, and its findings are fixed or answered.
