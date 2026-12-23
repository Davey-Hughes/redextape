# View compile flags, PR 2: one Core and keyed legs per flag set — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Compile a program's front end, Core IR and λ leg once per edit, lower and run rxm, TM, clif, asm and llvm legs lazily per distinct effective flag set, and link across flag sets through each program's own source map, while the page still requests one flag set per kind from today's settings so the UI is unchanged.

**Architecture:** `redextape-core` adds `Hash`/`Ord` and canonical `LegKey` formatting to `OptConfig`, `EncodingKind` and `flags`, changes `Prepared` to hold Core once with a per-`OptConfig` lowering cache, and passes `config.frame_mode()` into `lower_tm_mapped_with` when building TM maps. `redextape-wasm::Session` keeps Core, source spans, the base `SourceMap` and the λ leg once per compile, and creates or drops keyed rxm and TM legs on demand. On the web side, `LinkIndex`, `Pin`, `Streams`, `session-worker.ts` (including a `BlinkRawModule` pool for concurrent x86-64 asm legs), `Session`, `PaneSlot.resolve`, `LlvmIr`, `replies.ts`, `results.ts` and `readout.ts` key legs by `LegKey`; `main.ts` builds today's single flag set per kind, so every existing UI flow behaves identically.

**Tech Stack:** Rust (`redextape-core`, `redextape-wasm`, `wasm-bindgen`, `wasm-pack`), TypeScript (`web/`, Vitest node & Chromium browser tiers, Biome). No new Cargo or npm dependencies; no new wasm package.

**Spec:** `docs/superpowers/specs/2026-12-18-view-compile-flags-design.md`

**Prerequisite:** PR 1 (`docs/superpowers/plans/2026-12-20-view-flags-pr1-parser.md`) merged on `main` (or this branch stacked on PR 1). When PR 2's worktree is created, move this plan to `docs/superpowers/plans/2026-12-21-view-flags-pr2-lowering.md` and commit it in Task 8.

## Decisions made against the tree

1. **Canonical leg keys live once in `redextape_core::flags` and are mirrored as pure string helpers in `web/src/flag-keys.ts`:**
   - `'lambda'` (singleton)
   - `'rxm:<optHex>'` (`opt.bits()` in lowercase hex, e.g. `'rxm:0'`)
   - `'tm:<optHex>:<encoding>:<width|auto>'` (e.g. `'tm:0:binary:auto'`, `'tm:0:unary:8'`)
   - `'clif:<optHex>:<none|speed>'` (e.g. `'clif:0:none'`)
   - `'asm:<optHex>:<none|speed>:<x86-64|arm64>'` (e.g. `'asm:0:none:x86-64'`)
   `redextape_wasm::parseFlags(view, line)` is the authoritative parser for arbitrary flag lines (used by the worker and by PR 3's flags box); `web/src/flag-keys.ts` provides `legOfKey`, `rxmKeyOf`, `tmEncodingOfKey`, and default-opt line builders for PR 2's page settings.
2. **Existing 0-arg `redextape-wasm` exports stay working** (`compile`, `compileWithCaps`, `rxmStatus`, `tmStatus`, `clifInput`, `linkIndex`, etc.) by delegating to the session's default rxm/TM keys, so `crates/redextape-wasm/tests/browser.rs` and existing unit tests stay green while the new keyed API (`compileCore`, `parseFlags`, `ensureRxmFor`, `ensureTm`, `dropRxm`, `dropTm`, `baseLinkIndex`, `*For`) lands alongside them.
3. **Concurrent x86-64 `asm` legs pool `BlinkRawModule` instances** in `session-worker.ts`. Because Blink's C globals hold one signal/exit callback pair per Emscripten module instance (`asm-exec.ts`'s `blinkBridges`), `loadBlink` caches the `BlinkFactory` and `session-worker.ts` keeps a `blinkPool: BlinkRawModule[]`. One open x86-64 asm leg reuses the single pooled module (zero extra instantiation cost); a second concurrent x86-64 asm leg at different flags instantiates a second module and returns it to the pool on drop.
4. **History budget stays `HISTORY_BYTES` (32 MiB) per leg in PR 2.** Bounding total history memory across many simultaneous flag sets (cap on live sets / split budget, measured) belongs to PR 3 alongside the UI that can open multiple flag sets.
5. **Results strip formatting is unchanged in PR 2.** `ResultLegs` becomes keyed by `LegKey` ordered by `LEGS`; because PR 2 requests at most one key per kind, `results.ts` and `readout.ts` render identically to today. PR 3 adds the flags label when a kind has more than one key.
6. **`SessionClient.#encodings` is replaced by `tmEncodingOfKey(slot.key)`** in `draw.ts`, because encoding belongs to each TM leg's flags rather than to a whole compile generation.

## Global Constraints

- `redextape-core` keeps no dependencies at default features (only optional `serde` and `ts-rs`).
- All new wasm exports go through existing `crates/redextape-wasm` (`web/pkg/`); no new wasm package and no `Dockerfile` change. Keep all logic in `session.rs` and only thin `#[wasm_bindgen]` marshalling in `lib.rs` so native `cargo llvm-cov` covers `session.rs`.
- Source cites symbols, never `file:line`; every symbol citation must name the file that declares it (`scripts/check-attributions.sh`). Doc comments are `///` and `//!` in Rust, `/** */` in TypeScript. Comments state why (`scripts/check-comments.mjs`).
- Pre-commit runs `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `biome ci --error-on-warnings`, `pnpm run typecheck`, and all `check-*` scans. **Never pass `--no-verify`.** Every TypeScript commit must leave `web/` typechecking and passing Biome cleanly.
- Every heavy build, test, wasm-pack, and gate command runs under `flock /home/davey/temp/redextape-heavy.lock systemd-run --user --scope -p MemoryMax=20G -p MemorySwapMax=0`.
- Write "redextape" in lowercase in prose. Do not add AI credit lines or trailers.

## Review Focus

1. **A `pc` from one flag set never crosses into another flag set:** Clicking instruction `pc` in an `-O0` `rxm`/`clif`/`asm`/`llvm` pane marks `[pc]` only in panes sharing `rxmKey`, and falls back to `instrsFor(targetRxmKey, node)` in panes with a different `rxmKey` (Task 4, `pin_pc_never_crosses_between_different_rxm_flags`).
2. **`LiveLocs` TM state owners align with the optimized machine:** A TM leg with `live-frames` enabled (`-O2`) builds its map via `lower_tm_mapped_with(..., FrameMode::LiveLocs)` so every state id maps cleanly to its Core `NodeId` and never misaligns with a `FullBank` state table (Task 2, `build_prepared_with_uses_live_locs_frame_mode`; Task 3, `tm_live_frames_owner_matches_live_locs_machine`).
3. **Dropping one leg keeps a shared `OptConfig` lowering alive until the last consumer drops:** Dropping an `-O2` rxm leg while an `-O2` TM or clif leg is live keeps the lowering in `Prepared`; dropping the last consumer removes it (Task 3, `dropping_one_consumer_keeps_shared_lowering_until_last_drops`; Task 7, `drop-leg` worker test).
4. **Two concurrent x86-64 `asm` legs at different flags do not collide on Blink's C callback bridge:** Each concurrent x86-64 stepper owns its own `BlinkRawModule` from the worker's pool and returns it on drop (Task 7, `two_concurrent_x86_asm_legs_step_independently`).
5. **An `llvm` view at `-O2` works with no `rxm` pane open:** Requesting `llvm` at `-O2` lowers `-O2` on demand through `ensureRxmFor('llvm', '-O2')`, serves its IR and `rxmOwner`, and shares that lowering with any later `-O2` pane (Task 3, `ensure_rxm_for_accepts_clif_asm_llvm_flags_and_shares_opt_config`; Task 7, `llvm_at_o2_builds_lowering_on_demand_without_rxm_pane`).

---

### Task 1: Key derives and canonical flag keys in `redextape-core`

**Files:**
- Modify: `crates/redextape-core/src/tm/opt.rs` (`OptConfig`)
- Modify: `crates/redextape-core/src/tm/header.rs` (`EncodingKind`)
- Modify: `crates/redextape-core/src/flags.rs` (`View`, `FieldWidth`, `CraneliftOpt`, `Target`, `ViewFlags`, key formatters, tests)

**Interfaces:**
- Produces:
  - `OptConfig`: derives `Hash, PartialOrd, Ord` (alongside existing `Clone, Copy, Default, PartialEq, Eq`); `pub const fn bits(self) -> u16`
  - `EncodingKind`: derives `Hash, PartialOrd, Ord`
  - `View`, `FieldWidth`, `CraneliftOpt`, `Target`, `ViewFlags`: derive `Hash, PartialOrd, Ord`
  - `View::name(self) -> &'static str` (`"rxm"`, `"tm"`, `"clif"`, `"llvm"`, `"asm"`) and `View::parse(s: &str) -> Option<View>`
  - `CraneliftOpt::name(self) -> &'static str` (`"none"`, `"speed"`)
  - `Target::name(self) -> &'static str` (`"x86-64"`, `"arm64"`)
  - `pub fn rxm_key(opt: OptConfig) -> String` -> `format!("rxm:{:x}", opt.bits())`
  - `pub fn tm_key(opt: OptConfig, encoding: EncodingKind, width: FieldWidth) -> String` -> `format!("tm:{:x}:{}:{}", opt.bits(), encoding.name(), width_str)` where `Auto => "auto"`, `Pinned(n) => n.to_string()`
  - `pub fn clif_key(opt: OptConfig, cranelift: CraneliftOpt) -> String` -> `format!("clif:{:x}:{}", opt.bits(), cranelift.name())`
  - `pub fn asm_key(opt: OptConfig, cranelift: CraneliftOpt, target: Target) -> String` -> `format!("asm:{:x}:{}:{}", opt.bits(), cranelift.name(), target.name())`
  - `ViewFlags::rxm_key(self) -> String` -> `rxm_key(self.opt)`
  - `ViewFlags::leg_key(self, view: View) -> String`: `Rxm | Llvm => rxm_key(self.opt)`, `Tm => tm_key(self.opt, self.encoding.unwrap_or(EncodingKind::Unary), self.field_width.unwrap_or(FieldWidth::Auto))`, `Clif => clif_key(self.opt, self.cranelift)`, `Asm => asm_key(self.opt, self.cranelift, self.target)`

- [ ] **Step 1: Write the failing tests** in `crates/redextape-core/src/flags.rs`'s `tests`:
  - `view_cranelift_and_target_names_round_trip`: every `View::ALL`, `CraneliftOpt`, and `Target` round-trips `name()` <-> `parse()`, and rejects unknown/wrong-case strings (`"Rxm"`, `"Speed"`, `"x86_64"`).
  - `equivalent_flag_lines_produce_identical_leg_keys`:
    - on `View::Rxm`: `"-O2 --no-opt dce"`, `"--no-opt dce -O2"`, `"--optimize --no-opt dce"` all yield the same `leg_key` and `rxm_key`;
    - on `View::Tm`: `""`, `"--encoding unary"`, `"--field-width 0"`, `"--field-width auto"` all yield `"tm:0:unary:auto"`;
    - `View::Llvm` and `View::Rxm` at `"-O2"` yield the same `leg_key` and `rxm_key`.
  - `distinct_effective_flags_produce_distinct_leg_keys`:
    - `-O0` vs `-O2` vs `-O2 --no-opt live-frames` on `Rxm` and `Tm`;
    - `--encoding unary` vs `--encoding binary`, `--field-width auto` vs `--field-width 8` on `Tm`;
    - `--cranelift-opt none` vs `--cranelift-opt speed` on `Clif` and `Asm`;
    - `--target x86-64` vs `--target arm64` on `Asm`.
    Assert all keys in each comparison set are pairwise distinct, and insert `ViewFlags` / `OptConfig` into a `BTreeSet` and `HashSet` to pin the derives.

- [ ] **Step 2: Run them and watch them fail to compile**

Run: `cargo test -p redextape-core --lib flags`
Expected: compile errors naming `bits`, `leg_key`, `rxm_key`, `View::parse`, `CraneliftOpt::name`, `Target::name`.

- [ ] **Step 3: Implement the derives, `bits()`, `name()`/`parse()`, and key formatters in `opt.rs`, `header.rs`, and `flags.rs`.**

- [ ] **Step 4: Run the tests**

Run: `cargo test -p redextape-core --lib flags` and `cargo test -p redextape-core --lib tm::opt`
Expected: PASS, output pristine.

- [ ] **Step 5: Commit** `"Add Hash, Ord and canonical leg keys to core flag types"`.

---

### Task 2: `Prepared` lowers per `OptConfig` and `SourceMap` honours `FrameMode`

**Files:**
- Modify: `crates/redextape-core/src/sourcemap.rs`
- Modify: `crates/redextape-core/src/viewmodel.rs`
- Modify: `crates/redextape-core/tests/sourcemap_coverage.rs`

**Interfaces:**
- Consumes: `OptConfig: Ord` (Task 1), `tm::lower_program_mapped_with`, `tm::lower_tm_mapped_with`, `tm::FrameMode`.
- Produces:
  - In `sourcemap.rs`:
    - `Prepared::from_program(program: &Program) -> Prepared` (desugars once, empty lowering cache)
    - `Prepared::new(program: &Program) -> Prepared` (unchanged behavior for existing callers: `from_program` + eagerly lowers `OptConfig::default()`)
    - `Prepared::spans(&self) -> &[(NodeId, Span)]`
    - `Prepared::lower(&mut self, config: OptConfig) -> Result<&Lowered, &LowerError>` (caches `lower_program_mapped_with(&self.core, config)`)
    - `Prepared::lowered_for(&self, config: OptConfig) -> Option<Result<&Lowered, &LowerError>>`
    - `Prepared::drop_lowering(&mut self, config: OptConfig)`
    - `SourceMap::build_prepared_with(p: &mut Prepared, config: OptConfig, enc: &dyn Encoding) -> SourceMap` (uses `config.frame_mode()` via `lower_tm_mapped_with`)
    - `SourceMap::build_base(core: &Core, spans: &[(NodeId, Span)]) -> SourceMap` (`lambda_half` + `node_to_source` once, empty rxm/tm maps)
    - `pub struct TmMap { pub node_to_tm: BTreeMap<NodeId, Vec<StateId>>, pub tm_name_to_node: BTreeMap<String, NodeId>, pub tm_name_to_instr: BTreeMap<String, usize>, pub tm_listing: Vec<String>, pub tm_labels: Vec<(String, usize)> }`
    - `pub fn build_tm_map(lowered: &Lowered, enc: &dyn Encoding, mode: FrameMode) -> TmMap`
    - `pub fn rxm_owners(lowered: &Lowered) -> Vec<Option<NodeId>>`
  - In `viewmodel.rs`:
    - `pub fn encode_tm_owners(program: &TmProgram, tm_name_to_node: &BTreeMap<String, NodeId>) -> Vec<i32>`
    - `pub fn encode_rxm_owners(owners: &[Option<NodeId>]) -> Vec<i32>`
    - `LinkIndex::build` delegates its two owner loops to `encode_tm_owners` and `encode_rxm_owners`, preserving the `i32::try_from` all-or-nothing refusal invariant.

- [ ] **Step 1: Write the failing tests**
  - In `sourcemap.rs`'s `tests`:
    - `prepared_from_program_lowers_each_config_once_and_drops`: `Prepared::from_program` starts with `lowered_for(O0).is_none()`, lowers `O0` and `O2` over the same `Core` (checking both produce valid `Lowered` whose `origins` are nodes of `prepared.core()`), and `drop_lowering(O2)` clears `O2` while keeping `O0`.
    - `build_prepared_with_uses_live_locs_frame_mode`: on a recursive program (`FACT`), run `tm::run_tm_described_program_with(&lowered.program, OptConfig::for_level(OptLevel::O2), EncodingKind::Binary, ty, caps)` to get the fitted `LiveLocs` machine + width, build `SourceMap::build_prepared_with(&mut prepared, OptConfig::for_level(OptLevel::O2), &*EncodingKind::Binary.at(width))`, and assert that `map.tm_name_to_node` is non-empty and every state name in `map.tm_name_to_node` exists in the run's `machine.states` (and differs from `FullBank` state count or names on `FACT`).
    - `build_base_and_per_lowering_helpers_match_build_prepared_with`: `SourceMap::build_base` + `rxm_owners` + `build_tm_map` produce the exact same `node_to_source`, `node_to_lambda`, `rxm_owner`, `node_to_tm`, `tm_name_to_node`, `tm_name_to_instr`, `tm_listing`, and `tm_labels` as `SourceMap::build_prepared_with`.
  - In `crates/redextape-core/tests/sourcemap_coverage.rs`:
    - `every_opt_level_maps_rxm_instructions_and_tm_states_to_core_nodes` (Spec §Checks *Source map*): across the corpus programs in `sourcemap_coverage.rs` and for every `level` in `OptLevel::ALL`, build `Prepared::from_program`, collect all `NodeId`s in `prepared.core()`, call `SourceMap::build_prepared_with(&mut prepared, OptConfig::for_level(level), &*EncodingKind::Binary.at(width))` (at the width fitted by `run_tm_described_program_with`, or `MIN_FIELD_WIDTH` if declined), and assert:
      - every `Some(node)` in `map.rxm_owner` is in `core_nodes`;
      - every `node` in `map.tm_name_to_node.values()` is in `core_nodes`;
      - whenever `run_tm_described_program_with` succeeds, `map.node_to_tm` is non-empty.

- [ ] **Step 2: Run them and watch them fail to compile**

Run: `cargo test -p redextape-core --lib sourcemap`
Expected: compile errors naming `from_program`, `build_prepared_with`, `build_base`, `build_tm_map`, `rxm_owners`.

- [ ] **Step 3: Implement the changes in `sourcemap.rs` and `viewmodel.rs`.**
  - Update `tm_half(rxm: &Lowered, enc: &dyn Encoding, mode: FrameMode) -> TmMap` to call `lower_tm_mapped_with(prog, enc, mode)` and return `TmMap`.
  - Update `build_over` to take `mode: FrameMode`; `build` and `build_prepared` pass `FrameMode::FullBank`.
  - Keep `Prepared::new`, `Prepared::lowered`, and `Prepared::into_parts` working for all existing callers.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p redextape-core --lib sourcemap`, `cargo test -p redextape-core --lib viewmodel`, `cargo test -p redextape-core --test sourcemap_coverage`, and `cargo test -p redextape-core --test viewmodel_contract`
Expected: PASS, output pristine.

- [ ] **Step 5: Commit** `"Lower Prepared per OptConfig and pass FrameMode into TM source maps"`.

---

### Task 3: `redextape-wasm::Session` keeps Core + λ once and keys rxm and TM legs on demand

**Files:**
- Modify: `crates/redextape-wasm/src/session.rs`
- Modify: `crates/redextape-wasm/src/lib.rs`
- Modify: `crates/redextape-wasm/tests/browser.rs`

**Interfaces:**
- Consumes: `flags::{parse_line, View, ViewFlags, FieldWidth, CraneliftOpt, Target, FlagError, rxm_key, tm_key}` (Task 1), `Prepared`, `SourceMap::build_base`, `sourcemap::{build_tm_map, rxm_owners}`, `viewmodel::{encode_tm_owners, encode_rxm_owners}` (Task 2).
- Produces:
  - In `session.rs`:
    - `pub fn parse_view_flags(view: &str, line: &str) -> ParsedViewFlags` (serializable struct: `ok: true` with `key`, `rxm_key`, `opt_bits: u16`, `encoding: Option<&'static str>`, `field_width: Option<u32>` (`None` for auto), `cranelift: &'static str`, `target: &'static str`; or `ok: false` with structured error kind + fields matching `FlagError`, no `bigint` fields).
    - `Session::compile_core_with_caps(language, options, src, caps, rxm_caps) -> Compiled`: runs parse, typecheck, lints, `result_type`, `Prepared::from_program`, `SourceMap::build_base`, and `lambda::lower` ONCE; starts with empty `rxm_legs` and `tm_legs` maps.
    - `Session::compile_with_caps` delegates to `compile_core_with_caps`, then ensures the default O0 rxm leg and default O0 TM leg (`(OptConfig::default(), kind, width)`), keeping 100% backward compatibility for all existing 0-arg methods and tests.
    - Keyed lifecycle on `Session`:
      - `ensure_rxm_for(&mut self, view: View, flags_line: &str) -> Result<String, FlagError>` (accepts `View::{Rxm, Clif, Llvm, Asm}`; parses `flags_line`, ensures `prepared.lower(opt)` + `RxmLeg` + `encode_rxm_owners`, returns canonical `rxm_key(opt)`).
      - `ensure_tm(&mut self, flags_line: &str) -> Result<String, FlagError>` (parses `flags_line` for `View::Tm`, ensures `prepared.lower(opt)`, runs `run_tm_described_program[_at]_with`, builds `TmMap` via `build_tm_map(..., opt.frame_mode())`, builds `TmLegParts` and `encode_tm_owners`, returns canonical `tm_key`).
      - `drop_rxm(&mut self, key: &str)` / `drop_tm(&mut self, key: &str)`: removes the entry and calls `prepared.drop_lowering(opt)` when no remaining entry in `rxm_legs` or `tm_legs` references `opt`.
    - Keyed leg accessors on `Session`:
      - `rxm_status_for(&self, key: &str)`, `rxm_compile_capped_for(&self, key: &str)`, `rxm_program_for(&self, key: &str)`, `step_rxm_for(&mut self, key: &str)`, `rxm_state_for(&self, key: &str, window)`, `raise_rxm_cap_for(&mut self, key: &str, extra_steps)`, `rewind_rxm_for(&mut self, key: &str)`, `rxm_value_for(&self, key: &str)`, `clif_input_for(&self, key: &str)`, `rxm_owner_for(&self, key: &str) -> &[i32]`.
      - `tm_status_for(&self, key: &str)`, `tm_compile_capped_for(&self, key: &str)`, `tm_program_for(&self, key: &str)`, `step_tm_for(&mut self, key: &str)`, `tm_state_for(&self, key: &str, radius)`, `tape_slice_for(&self, key: &str, tape, from, to)`, `raise_tm_cap_for(&mut self, key: &str, extra_steps, extra_cells)`, `rewind_tm_for(&mut self, key: &str)`, `tm_value_for(&self, key: &str)`, `tm_owner_for(&self, key: &str) -> &[i32]`.
      - `base_link_index(&self, byte_budget: usize) -> LinkIndex` (Core source nodes + λ text/spans/nodes once, empty `tm_owner` and `rxm_owner`).
      - `lowering_count(&self) -> usize` (for tests verifying on-demand build & drop).
  - Thin `#[wasm_bindgen]` exports in `lib.rs`:
    - Free fns: `parseFlags(view, line)`, `compileCore(src, language?, currying?)`, `compileCoreWithCaps(src, steps, stack?, heap?, mem?, language?, currying?)`.
    - `Session` methods: `ensureRxmFor`, `ensureTm`, `dropRxm`, `dropTm`, `baseLinkIndex`, `rxmOwnerFor`, `tmOwnerFor`, `rxmStatusFor`, `rxmCompileCappedFor`, `rxmProgramFor`, `stepRxmFor`, `rxmStateFor`, `raiseRxmCapFor`, `rewindRxmFor`, `rxmValueFor`, `clifInputFor`, `tmStatusFor`, `tmCompileCappedFor`, `tmProgramFor`, `stepTmFor`, `tmStateFor`, `tapeSliceFor`, `raiseTmCapFor`, `rewindTmFor`, `tmValueFor`.

- [ ] **Step 1: Write the failing unit tests** in `crates/redextape-wasm/src/session.rs`:
  - `one_core_serves_four_flag_sets_without_rebuilding_core`: `compile_core_with_caps` on `FACT`, assert `lowering_count() == 0`; call `ensure_rxm_for` for `""`, `"-O1"`, `"-O2"`, `"-O2 --no-opt dce"`; assert 4 distinct keys, `lowering_count() == 4`, `rxm_program_for` differs between `""` and `"-O2"`, and every non-negative `NodeId` in both `rxm_owner_for` slices resolves to `Some(span)` via `source_span(node)` (proving shared Core `NodeId`s).
  - `dropping_one_consumer_keeps_shared_lowering_until_last_drops`: ensure `rxm` `"-O2"` and `tm` `"-O2 --encoding binary"`, assert `lowering_count() == 1`; `drop_rxm(rxm_key)` -> `lowering_count()` stays `1` and TM still steps; `drop_tm(tm_key)` -> `lowering_count() == 0`.
  - `tm_live_frames_owner_matches_live_locs_machine`: ensure `tm` `"-O2 --encoding binary"` on `FACT`, verify `tm_owner_for(key).len() == tm_program_for(key).unwrap().states.len()` and non-negative owners resolve via `source_span`.
  - `ensure_rxm_for_accepts_clif_asm_llvm_flags_and_shares_opt_config`: `ensure_rxm_for(View::Clif, "-O2 --cranelift-opt none")`, `ensure_rxm_for(View::Asm, "-O2 --target arm64")`, and `ensure_rxm_for(View::Llvm, "-O2")` all return the same `rxm_key` with `lowering_count() == 1` and `clif_input_for(&key).is_some()`.
  - `parse_view_flags_returns_canonical_keys_and_structured_errors`: checks valid lines for all 5 views and error kinds (`Unknown`, `NotTaken`, `MissingValue`, `BadValue`, `Repeated`, `Conflict`, `TooLong`).

- [ ] **Step 2: Run them and watch them fail to compile**

Run: `cargo test -p redextape-wasm --lib one_core_serves_four_flag_sets`
Expected: compile errors naming `compile_core_with_caps`, `ensure_rxm_for`, `parse_view_flags`.

- [ ] **Step 3: Implement `session.rs` and thin `lib.rs` exports, plus a wasm-bindgen test in `crates/redextape-wasm/tests/browser.rs` exercising `parseFlags`, `compileCore`, `ensureRxmFor`, `ensureTm`, `rxmOwnerFor`, `tmOwnerFor`, `clifInputFor`, `dropRxm`, `dropTm`.**
  - Note: `build_tm_leg` takes `&TmMap` (or `&BTreeMap<String, usize>` + listing/labels) instead of requiring a full `SourceMap`, avoiding any redundant `lambda_half` run.

- [ ] **Step 4: Run tests and rebuild `web/pkg/`**

Run:
1. `cargo test -p redextape-wasm`
2. `cd web && pnpm run build:wasm`
3. `wasm-pack test --headless --chrome crates/redextape-wasm`
Expected: all unit tests and Chrome wasm-pack tests PASS; `web/pkg/` updated cleanly.

- [ ] **Step 5: Commit** `"Key redextape-wasm Session rxm and TM legs per flag set over one Core"`.

---

### Task 4: Canonical key helpers (`web/src/flag-keys.ts`) and per-program `LinkIndex`, `Pin` and `LINKED`

**Files:**
- Create: `web/src/flag-keys.ts`
- Modify: `web/src/link.ts` (`LinkIndexWire`, `LinkIndex`, `Pin`, `pinAtInstr`)
- Modify: `web/src/linked-legs.ts` (`pinPc`, `LINKED`)
- Modify: `web/src/link-wiring.ts` (`linkInstr`, `linkState`, `fanOut`, `paint`)
- Modify: `web/src/draw.ts` (per-pane `rxmKey`/`tmKey` lookup when setting focus and seeded pin)
- Modify: `web/src/session-worker.ts` (emit `rxmOwners` / `tmOwners` keyed records on `LinkIndexWire` and transfer their buffers)
- Modify: `web/src/replies.ts` (pass `LinkIndexWire` cleanly)
- Test: Create `web/tests/node/flag-keys.test.ts`; Modify `web/tests/node/{link,linked-legs,link-wiring,link-clear,replies,sessions,full-cap-end}.test.ts` and `web/tests/browser/{rxm-link,clif-link,asm-link,llvm-link,record-cost}.test.ts` where `LinkIndexWire` / `LinkIndex` / `pinAtInstr` fixtures are constructed.

**Interfaces:**
- Produces in `web/src/flag-keys.ts`:
  - `export type LegKey = string`
  - `export const LAMBDA_KEY: LegKey = 'lambda'`
  - `export const DEFAULT_RXM_KEY: LegKey = 'rxm:0'`
  - `export function legOfKey(key: LegKey): Leg`
  - `export function rxmKeyOf(key: LegKey): LegKey | null` (`'rxm:<h>'` -> itself; `'clif:<h>:...'` / `'asm:<h>:...'` -> `'rxm:<h>'`; `'lambda'` / `'tm:...'` -> `null`)
  - `export function tmEncodingOfKey(key: LegKey): string | null`
  - `export function defaultTmKey(encoding: string, width: number | null): LegKey` -> `tm:0:${encoding}:${width ?? 'auto'}`
  - `export function defaultClifKey(listing: Listing): LegKey` -> `clif:0:${listing === 'optimized' ? 'speed' : 'none'}`
  - `export function defaultAsmKey(config: AsmConfig): LegKey` -> `asm:0:${config.listing === 'optimized' ? 'speed' : 'none'}:${config.target}`
  - `export function flagsLineForTm(encoding: string, width: number | null): string`
  - `export function flagsLineForClif(listing: Listing): string`
  - `export function flagsLineForAsm(config: AsmConfig): string`
- Produces in `web/src/link.ts`:
  - `LinkIndexWire`: replaces `tmOwner: Int32Array` and `rxmOwner: Int32Array` with `tmOwners: Record<LegKey, Int32Array>` and `rxmOwners: Record<LegKey, Int32Array>`.
  - `LinkIndex`:
    - `setRxmOwner(rxmKey: LegKey, owner: Int32Array): void`, `deleteRxmOwner(rxmKey: LegKey): void`
    - `setTmOwner(tmKey: LegKey, owner: Int32Array): void`, `deleteTmOwner(tmKey: LegKey): void`
    - `sourceSpan(node: number): Span | null`
    - `nodeForState(tmKey: LegKey, stateId: number): number | null`
    - `nodeForInstr(rxmKey: LegKey, pc: number): number | null`
    - `statesFor(tmKey: LegKey, node: number): number[]`
    - `instrsFor(rxmKey: LegKey, node: number): number[]`
    - `linkFor(node: number, keys: { readonly rxmKey?: LegKey; readonly tmKey?: LegKey }): Link`
  - `Pin`: `{ node: number; origin: 'source' | ViewKind; pc?: number; rxmKey?: LegKey }`
  - `pinAtInstr(index: LinkIndex, rxmKey: LegKey, pc: number, origin: Pin['origin']): Pin | null`
- Produces in `web/src/linked-legs.ts`:
  - `pinPc(pin, targetRxmKey, ...origins)` returns `[pin.pc]` ONLY when `pin?.pc !== undefined && pin.rxmKey === targetRxmKey && origins.includes(pin.origin)`.
  - `LINKED[K].rows(l, pin, targetRxmKey)`, `LINKED[K].focusNode(frame, index, slotKey)`, `LINKED[K].click.link(w, row, slotKey)`.
  - During Task 4 (before Task 6 adds per-pane keys on `PaneSlot`), `link-wiring.ts` and `draw.ts` resolve each pane's key via a single callback `keyOf(pane)` defaulting to `DEFAULT_RXM_KEY` / current TM key, which Task 6 switches directly to `pane.slot.key`.

- [ ] **Step 1: Write the failing tests**
  - `web/tests/node/flag-keys.test.ts`: round-trips and key parsing for `legOfKey`, `rxmKeyOf`, `tmEncodingOfKey`, and `flagsLineFor*`.
  - In `web/tests/node/link.test.ts`:
    - `two_rxm_and_two_tm_programs_share_core_nodes_and_isolate_owners`: one `LinkIndex` with `rxm:0` and `rxm:1f`, and `tm:0:unary:auto` and `tm:1f:binary:auto`; verify `nodeForInstr`, `instrsFor`, `nodeForState`, `statesFor` resolve independently per key, and `setRxmOwner`/`deleteRxmOwner` invalidate the inverted cache.
  - In `web/tests/node/linked-legs.test.ts`:
    - `pin_pc_never_crosses_between_different_rxm_flags` (Review Focus 1): a `Pin` from `rxm` or `clif` at `rxmKey = 'rxm:0'` with `pc = 5` returns `[5]` for a `clif`/`asm`/`llvm` pane at `'rxm:0'`, and returns `l.instrs` (never `[5]`) for a `clif`/`asm`/`llvm`/`rxm` pane at `'rxm:1f'`.
  - In `web/tests/node/link-wiring.test.ts`:
    - `fanOut_maps_two_rxm_panes_at_different_flags_through_their_own_owners`: clicking pc 2 in pane A (`rxm:0`) highlights pane A's instructions for node 10 and pane B's (`rxm:1f`) instructions for node 10, never passing pc 2 into pane B.

- [ ] **Step 2: Run them and watch them fail**

Run: `cd web && pnpm exec vitest run --project node tests/node/flag-keys.test.ts tests/node/link.test.ts tests/node/linked-legs.test.ts tests/node/link-wiring.test.ts`
Expected: FAIL (missing `flag-keys.ts` and old single-owner `LinkIndex` signatures).

- [ ] **Step 3: Implement `flag-keys.ts`, keyed `LinkIndex`/`Pin`/`LINKED`/`link-wiring.ts`/`draw.ts`/`session-worker.ts`, and update existing link test fixtures.**

- [ ] **Step 4: Run typecheck, Biome, and link tests**

Run:
1. `cd web && pnpm run typecheck && pnpm exec biome ci --error-on-warnings`
2. `cd web && pnpm exec vitest run --project node tests/node/flag-keys.test.ts tests/node/link.test.ts tests/node/linked-legs.test.ts tests/node/link-wiring.test.ts tests/node/link-clear.test.ts tests/node/replies.test.ts tests/node/sessions.test.ts tests/node/full-cap-end.test.ts`
3. `cd web && VITEST_MAX_WORKERS=2 pnpm exec vitest run --project browser tests/browser/rxm-link.test.ts tests/browser/clif-link.test.ts tests/browser/asm-link.test.ts tests/browser/llvm-link.test.ts`
Expected: PASS, zero warnings.

- [ ] **Step 5: Commit** `"Key LinkIndex owners and Pin pc matching per program flags"`.

---

### Task 5: Keyed `Streams` engine (`web/src/streams.ts`)

**Files:**
- Modify: `web/src/streams.ts`
- Modify: `web/src/protocol.ts` (add `readonly key: LegKey` to `FramesReply`)
- Modify: `web/src/session-worker.ts` (adapt `Streams` call sites to pass `key`, using each leg's current key until Task 7)
- Modify: `web/tests/node/{streams,claim,rxm-fault-end,full-cap-end}.test.ts`

**Interfaces:**
- Consumes: `LegKey`, `legOfKey` (Task 4).
- Produces:
  - `FramesReply<L extends Leg = Leg>` carries `readonly key: LegKey` alongside `readonly leg: K`.
  - `RecordLeg<K extends Leg = Leg, H = unknown>` carries `readonly key: LegKey` alongside `readonly leg: K`.
  - `StreamHost`:
    - `epoch(key: LegKey): number` (replaces `epoch: Record<Leg, number>`)
    - `post(reply: FramesReply): void`
    - `failed(key: LegKey, gen: number, error: unknown): void`
  - `Streams`:
    - `build(gen: number, legs: readonly RecordLeg[], announce: (first: Record<LegKey, LegFrame[Leg] | null>) => void): void`
    - `fresh(gen: number, leg: RecordLeg, epoch: number): void`
    - `drop(key: LegKey): void` (removes books, handle, and any active fill membership for `key`)
    - `rewind(gen, key, epoch, hold)`, `head(gen, key, epoch, at)`, `run(gen, key, epoch, to)`, `stop(gen, key, epoch)`, `continue(gen, key, epoch)`
    - `filling(): Readonly<Record<LegKey, boolean>>`
    - `mode(key: LegKey): Mode`
    - Priority order in `#pick()` orders keys by `LEGS.indexOf(legOfKey(key))`, then insertion order within the same kind.

- [ ] **Step 1: Write the failing tests** in `web/tests/node/streams.test.ts`:
  - `streams_two_legs_of_the_same_kind_independently`: `build` with `rxm:0` and `rxm:1f`, plus `tm:0:unary:auto` and `tm:0:binary:auto`; verify each posts `FramesReply` carrying its own `key` and `leg`, reaches its own `end`, pauses at its own lookahead, and `run`/`stop`/`rewind`/`continue` on `rxm:0` never affects `rxm:1f`.
  - `drop_removes_one_key_and_unblocks_fill_completion`: `drop('rxm:1f')` mid-fill removes it without disturbing `rxm:0` and allows the remaining fill to call `result`.
  - `pick_prioritizes_kinds_in_LEGS_order_across_multiple_keys`: with both `tm:*` and `rxm:*` keys runnable, all runnable `rxm:*` keys step before `tm:*` keys.

- [ ] **Step 2: Run them and watch them fail**

Run: `cd web && pnpm exec vitest run --project node tests/node/streams.test.ts`
Expected: FAIL (old `Record<Leg, ...>` signature).

- [ ] **Step 3: Implement keyed `Streams` in `streams.ts`, add `key` to `FramesReply` in `protocol.ts`, update `session-worker.ts` call sites, and update the 4 node test suites.**

- [ ] **Step 4: Run typecheck, Biome, and tests**

Run:
1. `cd web && pnpm run typecheck && pnpm exec biome ci --error-on-warnings`
2. `cd web && pnpm exec vitest run --project node tests/node/streams.test.ts tests/node/claim.test.ts tests/node/rxm-fault-end.test.ts tests/node/full-cap-end.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit** `"Key Streams recording books and fills by LegKey"`.

---

### Task 6: Keyed page `Session`, `PaneSlot.resolve`, `LlvmIr`, `LegSync`, `HeadReporter`, `results.ts` and `readout.ts`

**Files:**
- Modify: `web/src/sessions.ts` (`Session`, `SessionLegs`, `PaneSlot`, `freshLeg`, `resetLegs`, `rewindLeg`, `startRun`, `holdClifLeg`, `holdAsmLeg`)
- Modify: `web/src/llvm-ir.ts` (`LlvmIr` keyed per `rxmKey: LegKey`)
- Modify: `web/src/clif-sync.ts` (multi-key `LegSync<T>` alongside `ClifSync<T>` or replacing `ClifSync<T>` cleanly)
- Modify: `web/src/head-report.ts` (`HeadOf` carries `key: LegKey`, `last` keyed by `LegKey`)
- Modify: `web/src/result-mark.ts` (`resultMarked` reads `r.legs[key]`)
- Modify: `web/src/results.ts` (`resultRows` over `Record<LegKey, LegResult[Leg]>` ordered by `LEGS`)
- Modify: `web/src/readout.ts` (`ProgramResult`, `programSegments`, `programRows` over keyed `ResultLegs`)
- Modify: `web/src/protocol.ts` (`ResultLegs = Record<LegKey, LegResult[Leg]>`, `HeldLegs = Record<LegKey, LegResult[Leg] | null>`, keyed `keepInFlight` / `keepDecided`)
- Modify: `web/src/pane-host.ts`, `web/src/draw.ts`, `web/src/transport.ts`, `web/src/replies.ts`, `web/src/main.ts` (wire `PaneSlot.key`/`rxmKey` and `Session.leg(key)`; `draw.ts` reads `tmEncodingOfKey(p.slot.key) === BINARY`; `main.ts` still builds 1 key per kind from today's settings)
- Modify: `web/tests/node/{sessions,panes,llvm-ir,clif-sync,head-report,results,readout,result-mark,replies,protocol,session-fixtures}.test.ts`

**Interfaces:**
- Consumes: `LegKey`, `LAMBDA_KEY`, `DEFAULT_RXM_KEY`, `legOfKey`, `rxmKeyOf`, `tmEncodingOfKey`, `defaultTmKey`, `defaultClifKey`, `defaultAsmKey` (Task 4).
- Produces:
  - `SessionLegs = Map<LegKey, LegState<LegFrame[Leg]>>`
  - `Session`:
    - `legs: SessionLegs`, `programs: Map<LegKey, LegProgram[keyof LegProgram] | null>`
    - `leg<K extends Leg>(key: LegKey): LegState<LegFrame[K]>` (asserts/creates or looks up)
    - `ensureLeg(key: LegKey): LegState<LegFrame[Leg]>`, `dropLeg(key: LegKey): void`
    - `programOf<K extends keyof LegProgram>(key: LegKey): LegProgram[K] | null`
  - `PaneSlot<K extends Leg>`:
    - `readonly leg: K`, `readonly kind: ViewKind`, `key: LegKey`, `rxmKey: LegKey | null`
    - `setKey(key: LegKey): void`
    - `resolve(session: Session): LegState<LegFrame[K]>` -> returns `session.leg(this.key)`
  - `LlvmIr`:
    - `want(rxmKey: LegKey, flags: string): void`
    - `answer(rxmKey: LegKey): LlvmAnswer | null`
    - `shown(rxmKey: LegKey): LlvmShown`
    - `compiled(gen: number, rxmRuns: ReadonlyMap<LegKey, boolean>): void`
    - `answered(reply: Extract<RunReply, { kind: 'llvm' }>): void` (keyed by `reply.key`)
    - `drop(rxmKey: LegKey): void`
  - `LegSync<T>`:
    - tracks `Map<LegKey, T>` wanted vs sent; `scheduled()`, `ran(sent: ReadonlyMap<LegKey, T>)`, `settled()`, `want(wanted: ReadonlyMap<LegKey, T>)`, `retry(key?: LegKey)`, firing `ensure(key, value)` / `drop(key)` callbacks only on diff and never while a compile is in flight.
  - `ResultLegs = Readonly<Record<LegKey, LegResult[Leg]>>`, `keepInFlight` and `keepDecided` operate per `LegKey`.

- [ ] **Step 1: Write the failing tests**
  - In `web/tests/node/sessions.test.ts`:
    - `pane_slots_share_a_leg_for_equal_keys_and_separate_for_distinct_keys`: two `rxm` `PaneSlot`s with `'rxm:0'` resolve to the exact same `LegState` reference; a third `rxm` `PaneSlot` with `'rxm:1f'` resolves to a distinct `LegState`; an `llvm` `PaneSlot` with `'rxm:1f'` resolves to the same `LegState` as the `'rxm:1f'` `rxm` slot.
  - In `web/tests/node/llvm-ir.test.ts`:
    - `tracks_answers_and_held_modules_independently_per_rxm_key`: asking for `'rxm:0'` and `'rxm:1f'` asks once per key, holds each key's module across a recompile independently, and clears only keys whose rxm leg cannot run.
  - In `web/tests/node/clif-sync.test.ts`:
    - `leg_sync_diffs_added_changed_and_dropped_keys_only_when_settled`: tests `scheduled` -> `ran` -> `settled`, adding a second key, changing one key, dropping one key, and retrying.
  - In `web/tests/node/head-report.test.ts`:
    - `reports_heads_independently_per_leg_key`: two `tm:*` keys report independent steps/epochs.
  - In `web/tests/node/protocol.test.ts`:
    - `keep_in_flight_and_keep_decided_preserve_results_per_leg_key`: verifies multi-key `ResultLegs` merging.

- [ ] **Step 2: Run them and watch them fail**

Run: `cd web && pnpm exec vitest run --project node tests/node/sessions.test.ts tests/node/llvm-ir.test.ts tests/node/clif-sync.test.ts tests/node/head-report.test.ts tests/node/protocol.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement the keyed page state across `sessions.ts`, `llvm-ir.ts`, `clif-sync.ts`, `head-report.ts`, `result-mark.ts`, `results.ts`, `readout.ts`, `protocol.ts`, `pane-host.ts`, `draw.ts`, `transport.ts`, `replies.ts`, `main.ts` (keeping `session-worker.ts` posting keyed `ResultLegs` and `llvm` replies so everything compiles cleanly), and update the node test suites.**

- [ ] **Step 4: Run typecheck, Biome, and all node tests**

Run:
1. `cd web && pnpm run typecheck && pnpm exec biome ci --error-on-warnings`
2. `cd web && pnpm run test:node`
Expected: PASS, all node tests green.

- [ ] **Step 5: Commit** `"Key page Session, PaneSlot, LlvmIr, LegSync and results by LegKey"`.

---

### Task 7: Keyed worker protocol, `session-worker.ts` on `compileCore` + pooled Blink, `session-client.ts`, `compile.ts`, and multi-flag-set browser worker tests

**Files:**
- Modify: `web/src/protocol.ts` (`LegWant`, keyed `RunRequest`: `compile` with `legs: readonly LegWant[]`, `ensure-leg`, `drop-leg`, `llvm` with `key` + `flags`, engine ops `extend`/`run`/`stop`/`rewind`/`head` with `key: LegKey`; keyed `RunReply`: `compiled` with `Record<LegKey, ...>`, `leg-ready`, `clif-listing`/`asm-listing`/`llvm` with `key` + optional `rxmOwner`)
- Modify: `web/src/session-worker.ts` (switch to `compileCore`, `ensureRxmFor`, `ensureTm`, `dropRxm`, `dropTm`, `baseLinkIndex`, `*For(key)`; `Live` maps `clif` and `asm` by `LegKey`; Blink instance pool `blinkPool: BlinkRawModule[]`; reference-counted `rxm` lowerings across `rxm`/`clif`/`asm`/`llvm`)
- Modify: `web/src/session-client.ts` (remove `#encodings`/`encodingOf`; send keyed `compile`, `ensureLeg`, `dropLeg`, `llvmIr(key, flags)`, keyed engine ops)
- Modify: `web/src/compile.ts` (pass `legs: () => readonly LegWant[]` built by `main.ts` from today's settings)
- Modify: `web/src/replies.ts` (handle keyed `compiled`, `leg-ready`, `clif-listing`, `asm-listing`, `llvm` updating `linkWiring.index.setRxmOwner` / `setTmOwner`)
- Modify: `web/src/main.ts` (build 1 `LegWant` per kind from `programEncoding`, `fieldWidth`, `clifListing`, `asmConfig` and wire `LegSync` -> `ensureLeg`/`dropLeg` and `LlvmIr` -> `llvmIr(rxmKey, flags)`)
- Modify: `web/tests/node/{session-client,replies}.test.ts` and `web/tests/browser/{worker-watch,worker,clif-worker,asm-worker,llvm-worker}.test.ts`
- Create: `web/tests/browser/multi-flags-worker.test.ts`

**Interfaces:**
- Consumes: `redextape-wasm` keyed `Session` exports (Task 3), `flag-keys.ts` & `LinkIndex` mutators (Task 4), keyed `Streams` (Task 5), keyed page `Session` & `LegSync` & `LlvmIr` (Task 6).
- Produces: Complete end-to-end keyed worker + page pipeline; page UI unchanged.

- [ ] **Step 1: Write the failing tests** in `web/tests/browser/multi-flags-worker.test.ts`:
  - `compile_runs_two_rxm_and_two_tm_flag_sets_over_one_core`: posts one `compile` with `rxm` `""`, `rxm` `"-O2"`, `tm` `"--encoding unary"`, `tm` `"-O2 --encoding binary"` on `FACT`; asserts:
    - `compiled.programs['rxm:0']` and `compiled.programs['rxm:...']` (O2) have different instruction listings;
    - `compiled.linkIndex.rxmOwners` has both keys and `tmOwners` has both keys, with lengths matching each program's instructions/states;
    - both rxm keys and both tm keys stream frames independently and settle in `result.legs` with the same returned value (`120`).
  - `ensure_leg_and_drop_leg_add_and_remove_flag_sets_without_recompiling`: compiles with only `rxm` `""`, then sends `ensure-leg` for `rxm` `"-O2"`, verifies `leg-ready` carries the O2 listing + `owner` `Int32Array` + step 0 frame, then sends `drop-leg` for `rxm` `"-O2"` and verifies `rxm:0` keeps stepping unaffected.
  - `two_concurrent_x86_asm_legs_step_independently` (Review Focus 4): compiles `FACT` with two x86-64 `asm` wants (`"-O0"` / `""` and `"-O2 --cranelift-opt speed"`); verifies both post `asm-listing` with `executable: true`, both stream frames concurrently without error, and both reach `result.legs` with value `120`; dropping one and ensuring another reuses the pooled Blink module cleanly.
  - `llvm_at_o2_builds_lowering_on_demand_without_rxm_pane` (Review Focus 5): compiles `FACT` with no `rxm` want at `-O2`, sends `{ kind: 'llvm', gen, key: o2RxmKey, flags: '-O2' }`, verifies `llvm` reply carries a non-null `ir` and `rxmOwner` `Int32Array` matching `-O2`.
  - `four_flag_sets_compile_core_once_on_largest_example` (Spec §Checks *Cost*): compiles the largest shipped example with 4 distinct rxm flag sets (`""`, `"-O1"`, `"-O2"`, `"-O2 --no-opt dce"`) in one `compile` request, verifies all 4 finish with identical values and share Core `sourceNodeId`s (the single `sourceNodeId` table in `compiled.linkIndex` resolves every non-negative owner across all 4 `rxmOwners` arrays).

- [ ] **Step 2: Run it and watch it fail**

Run: `cd web && VITEST_MAX_WORKERS=2 pnpm exec vitest run --project browser tests/browser/multi-flags-worker.test.ts`
Expected: FAIL (worker does not yet accept `legs` / `ensure-leg` / `drop-leg` / keyed `llvm`).

- [ ] **Step 3: Implement the keyed protocol, `session-worker.ts` (on `compileCore` + pooled Blink + ref-counted `rxm` drops), `session-client.ts`, `compile.ts`, `replies.ts`, `main.ts`, and update existing worker/client tests.**
  - Verify `asm` `emitter !== 'clif'` still posts the `ASM_COPY.llvmTooltip` refusal on `asm-listing` (keeps `asm-worker.test.ts` green).
  - Verify `arm64` still loads `pkg-mc-arm64` alone and never calls `loadBlink()`.

- [ ] **Step 4: Run typecheck, Biome, node tests, and browser tests**

Run:
1. `cd web && pnpm run typecheck && pnpm exec biome ci --error-on-warnings`
2. `cd web && pnpm run test:node`
3. `cd web && VITEST_MAX_WORKERS=2 pnpm exec vitest run --project browser tests/browser/multi-flags-worker.test.ts tests/browser/worker.test.ts tests/browser/clif-worker.test.ts tests/browser/asm-worker.test.ts tests/browser/llvm-worker.test.ts`
4. `cd web && VITEST_MAX_WORKERS=2 pnpm run test:browser`
Expected: PASS, every existing UI/page browser test green with zero visible UI changes.

- [ ] **Step 5: Commit** `"Key worker protocol, session-worker legs and Blink pool by LegKey"`.

---

### Task 8: Docs, plan commit, rebase check, full gate, whole-branch review and roadmap entry

**Files:**
- Modify: `docs/architecture.md` (update `### Turing machine backend` / `### Web app` paragraphs to state that `Prepared` holds Core once with per-`OptConfig` lowerings, `SourceMap` honours `FrameMode`, `redextape-wasm::Session` and `session-worker.ts` key legs by `LegKey` with a Blink module pool, and `LinkIndex` keys `rxmOwners`/`tmOwners` per flag set so `pc` never crosses programs)
- Add: `docs/superpowers/plans/2026-12-21-view-flags-pr2-lowering.md` (this plan)
- Modify: `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` (appended after whole-branch review)

- [ ] **Step 1: Update `docs/architecture.md` and commit it with this plan** (`"Document keyed per-flag-set lowerings and commit PR 2 plan"`).

- [ ] **Step 2: Fetch and check against `origin/main`:** run `git fetch origin && git merge-tree --write-tree origin/main HEAD`, and rebase onto `origin/main` if it moved (rebuilding the roadmap file whole on any conflict).

- [ ] **Step 3: Run the full gate and web suites** (under `flock /home/davey/temp/redextape-heavy.lock systemd-run --user --scope -p MemoryMax=20G -p MemorySwapMax=0`, logging to `${XDG_STATE_HOME:-$HOME/.local/state}/agents/redextape/view-compile-flags/scratch/`):
  - `scripts/check-all.sh`
  - `cd web && pnpm run typecheck && pnpm run test:node && VITEST_MAX_WORKERS=2 pnpm run test:browser`
  Expected: exit 0, all tiers green.

- [ ] **Step 4: Whole-branch review:** dispatch a fresh review subagent on the most capable model over `git diff origin/main...HEAD` against the spec and this plan. Fix confirmed findings in a single fix wave, run a scoped re-review, and re-run any affected gate legs. **Report all findings to Davey before opening the PR.**

- [ ] **Step 5: Append the roadmap entry** to `docs/superpowers/plans/2026-07-19-redextape-roadmap.md` after the last code commit (same shape as PR 1's entry, naming what landed and that the page UI stays unchanged until PR 3). Commit it.

- [ ] **Step 6: Open PR 2** on the forge after Davey approves the review report. Suggested title (64 columns, fits 72 with ` (#NNN)`): `"Lower once per flag set and key wasm and worker legs by flags"`.
