# Native CLI: run, list and link native code from `redextape` — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `redextape run --backend native`, `emit --lang clif|llvm|asm` and `emit --lang exe` reach the native code the library already makes.

**Architecture:** The CLI depends on `redextape-native` and `redextape-mc` and calls functions that exist. PR A (Tasks 1 to 4) adds the native run and the three text forms and changes nothing below the CLI. PR B (Tasks 5 to 7) gives an executable its program's language, ties it to the runtime it was built for, and adds `--lang exe`.

**Tech Stack:** Rust; Cranelift 0.137.2; inkwell on LLVM 23 behind a CLI feature `llvm`; clap; snapbox transcripts in `crates/redextape-cli/tests/cmd/`.

**Spec:** `docs/superpowers/specs/2026-12-18-native-cli-design.md`. It was written at `4e4edf05`; this plan was checked against `85a1adce`.

**Prerequisites:** The compile flags PRs (#342, #354, #371, #381) are on `main`. PR queue row 19 (`rxm-cse`) edits the CLI's help text, so whichever merges second rebases `cli.rs` and the two help goldens.

## Where this plan departs from the spec

Each was found by reading or running `85a1adce` on 2026-12-28.

1. **A function result prints `<fn>` (`<fun>` in rxML), as `reference` and `tm` print it.** The spec names `decode_rxm_ty_reason`, which refuses a function. The plan uses `decode_rxm_ty_opaque`, as the TM backend and the executable's runtime do.
2. **The CLI holds the `live-frames` refusal itself.** The shared parser accepts every pass for every view; the site refuses this one in `web/src/view-flags.ts` (`TM_PASS`). `emit --lang rxm` keeps accepting it.
3. **`redextape-native` needs its `ll` feature too,** which `llvm_text` is behind. It needs no LLVM.
4. **`--lang clif` writes Cranelift's own text,** with a `; <label>` comment line above each function. The site moves each source location into a `pc14` column; Cranelift prints it as `@000e`. Its own text is CLIF that `cranelift-reader` parses back (run on a two-function program at both levels), which the site's columns would not be.
5. **The stamp is the runtime entry's name.** The staticlib exports `rt_run_<hash>` and the object imports it, so a mismatch is an undefined symbol and needs no second one. Checked: `export_name = concat!("rt_run_", env!(...))` compiles, and the staticlib defines it.
6. **The executable is linked in a temporary directory, then written as every other `-o` is.** `link_executable` leaves `PATH.o` beside its output, and would overwrite a user's file of that name.

Agreement was sampled first: all 36 programs in `web/src/examples` and a few more, at `-O0`, `-O1` and `-O2`, 123 runs. Native and `reference` gave the same value or fault text except on a recursion 5,000 deep, which native answers and `reference` stops at its limit of 700.

## Global Constraints

- The default CLI build needs no LLVM installed.
- No flag is silently ignored: each is refused off its target, before the program is compiled, with exit `2`. (`emit` refuses before it reads the input; `run` has to read it first today, and keeps to that.)
- Exit codes keep their meaning: `1` the program's fault, `2` the tool could not answer. Caps are `DEFAULT_CAPS`.
- No `redextape.toml` key for any new flag. No `build` command or alias.
- `--codegen` defaults to `cranelift`, `--target` to `x86-64`, `--syntax` to `att`.
- A new dependency takes the registry's latest release. Comments say why, never history. Prose writes "redextape", "rxC", "rxML" and "clif" so.
- Goldens: `SNAPSHOTS=overwrite cargo test -p redextape-cli --test cli`, then read the diff. A case is its files in `tests/cmd/`.
- Heavy runs go one at a time under the machine's lock and a 20 GB cap; the handoff has the command. `cargo` output goes to a log file.
- A case that answers differently with the `llvm` feature is a Rust test behind `cfg`, never a transcript: `check-all.sh --llvm-only` runs the same transcripts.

## Review Focus

1. A program whose value is a function, or has an open type (`[]`, `|x| x`): prints what `reference` prints, from `run` and from an executable. (Tasks 1, 7)
2. An endless loop: `run --backend native` stops at the cap with exit `1`, and an executable with exit `3`. (Tasks 1, 7)
3. A failed `emit --lang exe` over an existing file leaves that file as it was, and nothing beside it. (Task 7)
4. `-o` naming an existing file without execute permission: the result can still be run. (Task 7)
5. The CLI started outside the checkout, with a relative `-o`: the file lands in the caller's directory. (Task 7)

## Files

| File | Responsibility |
|---|---|
| `crates/redextape-cli/src/native.rs` (new) | `Codegen`, `NativeRequest`, the `--cranelift-opt` value parser, the level mappings, `run_native_backend` |
| `crates/redextape-cli/src/listing.rs` (new) | `Syntax`, the `--target` value parser, the clif, llvm and asm texts |
| `crates/redextape-cli/src/exe.rs` (new, PR B) | `emit --lang exe` from a lowered program to bytes |
| `cli.rs`, `opt.rs`, `run.rs`, `emit.rs`, `main.rs`, `flags_agreement.rs` | the clap surface, refusals and dispatch |
| `crates/redextape-cli/tests/native.rs` (new) | agreement with `reference` through the binary |
| `crates/redextape-cli/tests/exe.rs` (new, PR B) | executables, built and run |
| `crates/redextape-native-rt/build.rs` (new, PR B) | the runtime's hash |

---

# PR A: run and list native code (branch `native-cli-run`)

### Task 1: `run --backend native` with Cranelift

**Files:**
- Create: `crates/redextape-cli/src/native.rs`, `crates/redextape-cli/tests/native.rs`
- Modify: `Cargo.toml` (CLI), `cli.rs`, `opt.rs`, `run.rs`, `main.rs`, `crates/redextape-cli/README.md`
- Test: `tests/native.rs`, `tests/cmd/run_*`, unit tests in `opt.rs` and `run.rs`

**Interfaces:**
- Consumes: `redextape_native::{jit::compile_and_run, NativeRun, OptLevel}`, `redextape_core::flags::CraneliftOpt`, `redextape_core::tm::{lower_program_with, decode_rxm_ty_opaque}`.
- Produces:
  - `native::Codegen { Cranelift, Llvm }`, a `ValueEnum`, `Default` = `Cranelift`
  - `native::NativeRequest { pub codegen: Option<Codegen>, pub cranelift_opt: Option<CraneliftOpt> }`, `Copy + Default`
  - `native::cranelift_opt_arg() -> impl TypedValueParser<Value = CraneliftOpt>`, built as `machine::encoding_arg` is
  - `native::cranelift_level(CraneliftOpt) -> redextape_native::OptLevel`: `None` is `O0`, `Speed` is `O2`
  - `OptRequest` gains `pub level: OptLevel` and `pub machine_only: Option<&'static str>` (`"--opt"` or `"--no-opt"`, whichever first named `live-frames`), and `fn cranelift(self, typed: Option<CraneliftOpt>) -> CraneliftOpt`, which is `typed` or `CraneliftOpt::for_level(self.level)`

- [ ] **Step 1: Commit the spec and this plan** to `docs/superpowers/` on the branch.

- [ ] **Step 2: Record the CLI's clean build time before the change:** `cargo build -p redextape-cli` in a fresh `CARGO_TARGET_DIR` under the task's `scratch/`. Step 8 records it again; both go in the PR body.

- [ ] **Step 3: Write the failing tests.** In `tests/native.rs`, through the binary, with stdout, stderr and exit code compared:
  - `native_agrees_with_reference_on_the_examples_at_every_level`: every file in `web/src/examples`, at `-O0`, `-O1`, `-O2`.
  - `native_agrees_with_reference_on_values_faults_and_functions`: the same three levels over `[]`, `|x| x`, `[|x| x]`, `(1, "a", 'b')`, `3 - 5`, `head([])`, `1 / 0`, `1 % 0`, `9223372036854775807 + 1`, `panic("p")`, and an rxML program whose value is a function.
  - `an_endless_program_stops_at_the_cap`: `let mut i = 0; while i < 1 { i = 0; } i` exits `1` and stderr holds `did not halt within the default step, stack or heap budget`.
  - `native_answers_a_recursion_deeper_than_the_references_limit`: `fn d(n: Nat) -> Nat { if n == 0 { 0 } else { 1 + d(n - 1) } } d(5000)` prints `5000`, and `reference` exits `1`.
  - `cranelift_opt_changes_no_answer`: `map-fold.rxml` at `-O2 --cranelift-opt none` and `-O0 --cranelift-opt speed`.

  In `opt.rs`: `-O2 --cranelift-opt none` and `--cranelift-opt none -O2` both give `None`; `-O2` alone gives `Speed`, `-O0` gives `None`; `-O2 --no-opt live-frames` gives `machine_only == Some("--no-opt")`, and `-O2` alone `None`.

  Transcripts, each exit `2`:

  | Case | Line after `run` | stderr |
  |---|---|---|
  | `run_codegen_no_backend` | `p.rxt --codegen cranelift` | `error: `--codegen` applies to `--backend native` only` |
  | `run_cranelift_opt_backend_tm` | `p.rxt --backend tm --cranelift-opt speed` | `error: `--cranelift-opt` applies to `--backend native` only` |
  | `run_cranelift_opt_codegen_llvm` | `p.rxt --backend native --codegen llvm --cranelift-opt speed` | `error: `--cranelift-opt` applies to `--codegen cranelift` only` |
  | `run_codegen_on_rxm` | `p.rxm --codegen cranelift` | `error: `--codegen` does not apply to a `.rxm` file, which is already a program` |
  | `run_encoding_backend_native` | `p.rxt --backend native --encoding binary` | `error: `--encoding` applies to `--backend tm` only` |
  | `run_live_frames_backend_native` | `p.rxt --backend native --opt live-frames` | `error: `--opt live-frames` changes only the Turing machine, so `--backend native` does not take it` |

- [ ] **Step 4: Run them.** `cargo nextest run -p redextape-cli --test native`: FAIL, `native` is no value of `--backend`.

- [ ] **Step 5: Add the dependency and the flags.** `redextape-native = { path = "../redextape-native", features = ["ll"] }`; `ll` gets its caller in Task 3, and naming it now saves a second lockfile change. `Backend` gains `Native`. `Run` gains `--codegen` and `--cranelift-opt`; the second has `overrides_with` itself, because the shared parser lets it repeat and the last one wins.

- [ ] **Step 6: Implement `native::run_native_backend`,** which lowers with `lower_program_with(&core, opt.config)` and reports as `run_tm_backend` does:

  | `NativeRun` | Output | Outcome |
  |---|---|---|
  | `Ran`, decoded | `language.value_text` | `Ran` |
  | `Ran`, decoder gives `None` | `error: `--backend native` cannot decode a result of type `T``, then `limits("Decoding", "program")` | `ToolFailed` |
  | `Fault(m)` | `error: m` | `ProgramFailed` |
  | `HitCap` | `error: `LABEL` did not halt within the default step, stack or heap budget` | `ProgramFailed` |
  | `LowerError(e)`, or the lowering's own | `error: this program has no native lowering: e` | `ToolFailed` |

  Give `print_tm_value` a `backend: &str` and rename it `print_decoded_value`, so both backends share it. `run::run` takes `NativeRequest` beside `MachineRequest`. `--codegen llvm` is refused here with the words Task 2 pins, until Task 2 gives it a backend.

- [ ] **Step 7: Reword the refusal for the pass flags.** In `run::run`, `opt.first_flag` off target now says `applies to `--backend tm` and `--backend native` only`; `--encoding` and `--reg-tapes` keep theirs. Eight goldens change: `run_no_opt_no_backend`, `run_opt_no_backend`, `run_opt_level_no_backend`, `run_opt_level_backend_lambda`, `run_optimize_no_backend`, `run_optimize_backend_lambda`, `run_optimize_backend_reference` and the `run` help.

- [ ] **Step 8: Run** `cargo nextest run -p redextape-cli` and `cargo clippy -p redextape-cli --all-targets -- -D warnings`. Expected: PASS, no warning.

- [ ] **Step 9: Update the README's `run` section:** `native` among the backends, `--codegen` and `--cranelift-opt`, where `-O` applies, and that native can answer a recursion `reference` stops. Every example shown is one you ran. Commit: `Run programs natively from the command line`.

### Task 2: `--codegen llvm` behind a feature

**Files:** `crates/redextape-cli/Cargo.toml`, `native.rs`, `tests/native.rs`, `scripts/check-all.sh`, `scripts/check-scoped.sh`, `docs/development.md`, `crates/redextape-cli/README.md`

**Interfaces:**
- Consumes: Task 1's `Codegen` and `run_native_backend`; `redextape_native::llvm::compile_and_run(&Program, Caps, OptLevel) -> NativeRun`.
- Produces: the CLI feature `llvm = ["redextape-native/llvm"]`; `native::llvm_level(redextape_core::tm::OptLevel) -> redextape_native::OptLevel`, `O0`, `O1` and `O2` to their namesakes.

- [ ] **Step 1: Write the failing tests** in `tests/native.rs`. Behind `#[cfg(feature = "llvm")]`, `llvm_agrees_with_reference` runs both of Task 1's lists with `--codegen llvm` (share the lists). Behind `#[cfg(not(feature = "llvm"))]`, `codegen_llvm_without_the_feature_names_it` expects exit `2`, over a program with a type error so that the flag is seen to be refused first, and:

      error: this `redextape` was built without LLVM, which `--codegen llvm` needs
        build it with `cargo build -p redextape-cli --features llvm`, or leave `--codegen` out

- [ ] **Step 2: Implement** the feature and the arm. Run `cargo nextest run -p redextape-cli --test native`, then the same with `--features llvm` and `LLVM_SYS_231_PREFIX` set. Expected: PASS both times.

- [ ] **Step 3: Add the legs** to `check-all.sh`'s `llvm` tier: `clippy -p redextape-cli --features llvm --all-targets` and `test -p redextape-cli --features llvm`. `scripts/check-all.sh --list` prints both, and `--llvm-only` passes.

- [ ] **Step 4: Tell `check-scoped.sh`** that `crates/redextape-cli/src/native.rs`, `crates/redextape-cli/tests/native.rs` and `crates/redextape-cli/Cargo.toml` set `need_llvm`, in the first `case`, since the second one skips the CLI. Add them to that row of the table in `docs/development.md`, and the feature to its build section and the README. Commit: `Run programs through LLVM from a CLI built with it`.

### Task 3: `emit --lang clif` and `--lang llvm`

**Files:** create `crates/redextape-cli/src/listing.rs`; modify `emit.rs`, `cli.rs`, `main.rs`, `flags_agreement.rs`, CLI `Cargo.toml` (dev-dependency `cranelift-reader`, the version of `cranelift-codegen`), `README.md`; transcripts in `tests/cmd/`.

**Interfaces:**
- Consumes: `redextape_native::{build_listing, llvm_text, Listing}`, `redextape_native::analysis::partition`, `OptRequest::cranelift`, `native::cranelift_opt_arg`.
- Produces: `listing::clif_text(&Program, CraneliftOpt) -> Result<String, LowerError>`, `listing::llvm_listing_text(&Program) -> Result<String, LowerError>`, `listing::listing_of(CraneliftOpt) -> Listing` (`None` is `AsBuilt`, `Speed` is `Optimized`); `emit::Lang::{Clif, Llvm}`; `emit::Options::cranelift_opt: Option<CraneliftOpt>`.

- [ ] **Step 1: Write the failing tests.**
  - Unit, in `listing.rs`: `cranelift_reader::parse_functions(&clif_text(..))` gives one function per `partition` subroutine at both levels, for a program with two functions. The text starts `; $main`, and each function after the first follows one blank line. `llvm_listing_text` equals `llvm_text(&prog).unwrap().text()`.
  - Transcripts over `fn f(n: Nat) -> Nat { if n == 0 { 1 } else { n * f(n - 1) } } f(4)`: `emit_clif_o0`, `emit_clif_o2`, `emit_clif_o2_cranelift_none`, `emit_llvm_o0`, `emit_llvm_o2`.
  - Refusals, exit `2`: `--lang llvm --cranelift-opt speed` and `--lang rxm --cranelift-opt speed` give `error: `--cranelift-opt` applies to `--lang clif` only` (Tasks 4 and 7 extend the list); `--lang clif --no-opt live-frames` gives `error: `--no-opt live-frames` changes only the Turing machine, so `--lang clif` does not take it`; `--lang clif --encoding binary` gives the existing `--encoding` refusal.
  - `flags_agreement.rs`: add `("clif", View::Clif)` and `("llvm", View::Llvm)`; add to `VOCAB` `--cranelift-opt none`, `--cranelift-opt=speed`, `--cranelift-opt fast`, `--cranelift-opt`, and to `FIXED` `--cranelift-opt none -O2` and `--cranelift-opt speed --cranelift-opt none`. `Answer` gains the resolved `CraneliftOpt`. For the two native views, `site_answer` refuses a line that names `live-frames`, with a comment that `web/src/view-flags.ts` holds that rule and the parser does not.

- [ ] **Step 2: Run them.** Expected: FAIL, `clif` is no value of `--lang`.

- [ ] **Step 3: Implement.** `clif_text` is, per function, `; <label>\n` and `func.display()`, joined by a newline. A lowering error is `this program has no native lowering: e`, exit `2`. The refusals go in `off_target`, so the agreement test sees them.

- [ ] **Step 4: Reword** the `--lang lambda` refusal to `error: `--opt` does not apply to `--lang lambda``; it listed the targets that take the flag, and there are now four. Goldens: `emit_opt_lambda`, `emit_opt_level_lambda`, `emit_optimize_lambda`, `emit_help`.

- [ ] **Step 5: Run** `cargo nextest run -p redextape-cli`. The agreement test's two totals change: check that the new accepted lines are the ones you expect, then pin them. Expected: PASS.

- [ ] **Step 6: Update the README's `emit` table and flags, and commit:** `Write the clif and LLVM IR of a program`.

### Task 4: `emit --lang asm`

**Files:** `listing.rs`, `emit.rs`, `cli.rs`, `main.rs`, `flags_agreement.rs`, CLI `Cargo.toml`, `.forgejo/workflows/ci.yml`, `README.md`, `docs/architecture.md`, the roadmap; transcripts.

**Interfaces:**
- Consumes: `redextape_mc::{machine_listing, McListing, McRow, McRowKind, Target}`, `redextape_core::flags::Target`, Task 3's `listing_of`.
- Produces: `listing::Syntax { Att, Intel }` (a `ValueEnum`), `listing::target_arg()` over `flags::Target`, `listing::asm_text(&Program, CraneliftOpt, flags::Target, Syntax) -> Result<String, LowerError>`; `emit::Lang::Asm`; `emit::Options::{target, syntax}`, both `Option`.

- [ ] **Step 1: Write the failing tests.** The text is the site's default listing (`mcLine` and `mcFunctionLine` in `web/src/mc-view.ts`, bytes off):

      u0:15 $main  <size> bytes
      0000      pushq   %rbp
      0014 pc16 movabsq $0x0, %rax  ; u0:8 rt_enter

  A function's header is its name, its label, two spaces, and its size. A row is the offset in four hex digits, `pcN` padded to the listing's widest, the mnemonic padded to the listing's widest, the operands, and after two spaces `; ` and the callee. No line ends in a space. One blank line stands between functions.
  - Unit: a hand-built `McListing` gives exactly those columns, covering a row with no pc, one with no operands, one with a callee, and an Intel row; arm64 reads `text`.
  - Transcripts over Task 3's program: `emit_asm_x86_o0`, `emit_asm_x86_o2`, `emit_asm_x86_intel_o0`, `emit_asm_x86_intel_o2`, `emit_asm_arm64_o0`, `emit_asm_arm64_o2`.
  - Refusals, exit `2`: `--lang clif --target arm64` gives `error: `--target` applies to `--lang asm` only`; `--lang clif --syntax intel` gives `error: `--syntax` applies to `--lang asm` only`; `--lang asm --target arm64 --syntax att` gives `error: `--syntax` applies to `--target x86-64` only`. The `--cranelift-opt` refusal becomes `applies to `--lang clif` and `--lang asm` only`.
  - `flags_agreement.rs`: add `("asm", View::Asm)`, the resolved `Target` in `Answer`, and `--target x86-64`, `--target=arm64`, `--target riscv`, `--target` in `VOCAB`. `--target` twice is refused on both sides. `--syntax` joins the module doc's list of excluded flags: it is no compile flag.

- [ ] **Step 2: Run them.** Expected: FAIL, `asm` is no value of `--lang`.

- [ ] **Step 3: Implement,** with `redextape-mc = { path = "../redextape-mc", features = ["x86", "arm64"] }`. Run `cargo nextest run -p redextape-cli`. Expected: PASS.

- [ ] **Step 4: Fix what the new dependency makes untrue.** The workspace build now turns on `redextape-mc/arm64`, so `ci.yml`'s coverage step no longer needs it in `--features`: drop it and its comment, then check with `cargo tree --workspace -e features -i redextape-mc` that `arm64` is still on. `git grep` for other text that says the workspace builds `x86` alone. Run `scripts/check-licences.sh`; regenerate the JSON only if it fails.

- [ ] **Step 5: Docs.** README `emit`: the row, `--target`, `--syntax`. `docs/architecture.md`: the CLI's dependencies in the crates table, `tests/native.rs` under *How the backends are checked*, and the sentence on the shared parser. Append the roadmap entry. Commit: `Write a program's x86-64 and arm64 assembly`.

### PR A close-out

- [ ] A fresh reviewer reads `origin/main..HEAD` against the spec and this plan. Fix every finding, minors included; new commits get a fresh reviewer.
- [ ] Rebase, then run `scripts/check-scoped.sh origin/main..HEAD` and `scripts/check-all.sh --llvm-only`.
- [ ] Report to the PR queue's coordinator and wait for its go. The PR body gives the clean build time before and after.

---

# PR B: executables (branch `native-cli-exe`, from `main` after PR A)

### Task 5: An executable prints in its program's language

**Files:** `crates/redextape-native-rt/src/lib.rs`, `crates/redextape-native/src/aot.rs`, `lib.rs` and `measure.rs`, `examples/aot_demo.rs`, `tests/aot_oracle.rs`, `docs/architecture.md` (*AOT result types*)

**Interfaces:**
- Produces: `emit_object(prog: &Program, caps: Caps, ty: &Ty, language: Language, opt: OptLevel) -> Result<Vec<u8>, AotError>`, in the stub too; `redextape_native_rt::language_tag(Language) -> u8`, public at the crate root because the `config` module is private, `0` redextape, `1` rxC, `2` rxML; `config::deserialize` reads it back and gives the language as well.

- [ ] **Step 1: Write the failing tests.** Runtime unit tests: each language survives the round trip; tag `3` makes `deserialize` give `None`; `print_outcome` of the list 1, 2 prints `[1, 2]`, `{1, 2}` and `[1; 2]`, and of a function `<fn>`, `<fn>` and `<fun>`. In `aot_oracle.rs`: `map-fold.rxt`, `.rxc` and `.rxml` from `web/src/examples` print what `Language::value_text` gives for the reference's value.
- [ ] **Step 2: Run** `cargo nextest run -p redextape-native-rt -p redextape-native`. Expected: FAIL to compile, `emit_object` takes four arguments.
- [ ] **Step 3: Implement.** The tag is the byte at offset `32` and the type starts at `33`; the runtime prints through `language.value_text(v, ty, MAX_PRINT_NODES)`. Update the layout comment on `serialize_config`, the tests that slice at `32`, and the architecture section. `measure.rs` and the size baseline pass `Language::Redextape`; if the baseline moves by the added byte, rewrite it with the command in `docs/development.md`.
- [ ] **Step 4: Run** Step 2's command again: PASS. Commit: `Print an executable's value in its program's language`.

### Task 6: Build the runtime where it belongs, and refuse a stale one

**Files:** create `crates/redextape-native-rt/build.rs`; modify its `src/lib.rs`, `crates/redextape-native/src/{aot,codegen,lib}.rs` and `Cargo.toml`, `tests/aot_oracle.rs`, `scripts/check-native-rt-symbols.sh`

**Interfaces:**
- Produces: `redextape_native_rt::ENTRY_SYMBOL: &str`, `rt_run_` and 16 hex digits, which `codegen::AOT_RT_RUN` becomes. `AotError` loses `NoStaticlib`; `NoLinker` takes the compiler's name; new are `NoCargo`, `NoCheckout(PathBuf)`, `RuntimeBuild { checkout: PathBuf, output: String }` and `RuntimeChanged(PathBuf)`. `link_executable`'s signature is unchanged.

- [ ] **Step 1: Write the failing tests.** In `aot.rs`: an object emitted by a private `emit_object_calling(entry: &str, ..)` with `rt_run_0000000000000000` links to `Err(RuntimeChanged(_))`; `runtime_staticlib(checkout: &Path)` on a missing directory gives `NoCheckout`. The variants' `Display` text, which the CLI prints after `error: `:

  | Variant | Text |
  |---|---|
  | `NoLinker("cc")` | `no C compiler: `cc` is not on the `PATH`` / `  linking an executable needs one; install it, or name another with `CC`` |
  | `NoCargo` | ``cargo` is not on the `PATH`` / `  it builds the runtime an executable is linked with` |
  | `NoCheckout(d)` | `the checkout this `redextape` was built from is gone: `d`` / `  the runtime an executable is linked with is built there` |
  | `RuntimeBuild` | `the runtime an executable is linked with did not build in `d`:` / cargo's output |
  | `RuntimeChanged(d)` | `the checkout `d` has changed since this `redextape` was built, so its runtime no longer matches` / `  build `redextape` again` |

- [ ] **Step 2: Implement the hash.** `build.rs` hashes, in sorted path order, each path and its bytes under `crates/redextape-native-rt/src` and `crates/redextape-core/src` (the runtime decodes and prints through core), sets `rustc-env`, and prints `rerun-if-changed` for both directories. Use FNV-1a, 64 bits, written out in the script: std's hasher may differ between toolchains, and the two builds may use two. `rt_run` gets `export_name = concat!("rt_run_", env!(..))` under `link-names`.

- [ ] **Step 3: Implement the build.** Run `cargo build -p redextape-native-rt --features link-names --message-format=json-render-diagnostics` with `current_dir` the checkout (`CARGO_MANIFEST_DIR/../..`), and take the `.a` path from the `compiler-artifact` message for `redextape-native-rt`. That is the file this build made or found fresh, wherever the target directory is; the search through `debug` and `release` goes, and with it any fallback. `serde_json` joins the `cranelift` feature as an optional dependency. Check in this order: compiler, checkout, cargo, build. A link failure whose output names `rt_run_` is `RuntimeChanged`.

- [ ] **Step 4: Teach `check-native-rt-symbols.sh`** to read `rt_run_` and 16 hex digits as `rt_run`, and nothing looser; add self-test rows for a wrong length and for the plain name, both refused. In `aot_oracle.rs`, add `ENTRY_SYMBOL` to the labels a program may use without clashing (`main`, `rt_run`, `redextape_config`, ...).

- [ ] **Step 5: Run** `cargo nextest run -p redextape-native-rt -p redextape-native`, `scripts/check-native-rt-symbols.sh --self-test`, then the script. Expected: PASS. By hand once: add a comment line to `redextape-core/src/heap.rs` between building `aot_demo` and running it, see `RuntimeChanged`, and restore the file from a copy. Commit: `Refuse to link an executable with a runtime that has changed`.

### Task 7: `emit --lang exe`

**Files:** create `crates/redextape-cli/src/exe.rs`, `crates/redextape-cli/tests/exe.rs`; modify `emit.rs`, `cli.rs`, `input.rs`, `fmt.rs` (the caller of `write_atomic`), CLI `Cargo.toml` (`tempfile`), README, `docs/architecture.md`, the roadmap

**Interfaces:**
- Consumes: Tasks 5 and 6; `native::cranelift_level`; `LinkOptions::default()`.
- Produces: `exe::build(&Program, &Ty, Language, CraneliftOpt) -> Result<Vec<u8>, String>`; `input::write_output(path, contents: &[u8], executable: bool, out)` and `input::write_atomic(path, contents: &[u8], executable: bool)`, where `executable` adds execute permission wherever the file has read permission; `emit::Lang::Exe`.

- [ ] **Step 1: Write the failing tests** in `tests/exe.rs`, through the binary, skipping with a printed line where there is no `cc`, as `aot_oracle.rs` does:
  - `an_executable_prints_what_reference_prints`: `map-fold` in all three languages, `[]`, `|x| x` and a string list; stdout equal, exit `0`, at `-O0` and `-O2`.
  - `an_executable_reports_a_fault_and_a_cap_by_its_own_codes`: `head([])` exits `2` with `fault: head of empty list`; Task 1's endless program exits `3` with `hit cap`.
  - `it_builds_from_outside_the_checkout_to_a_relative_path`: working directory a scratch directory, input `-`, `-o prog`; the directory then holds `prog` and nothing else.
  - `a_failed_build_leaves_the_old_file_and_nothing_beside_it`: `CARGO` names a script that exits `1`; exit `2`, stderr names the runtime build, `prog` keeps its bytes, and no `prog.o` appears. A good runtime is already built, so a fallback to it would fail this.
  - `an_existing_file_becomes_executable`: over a file of mode `0644` the result is `0755`; over `0600`, `0700`.
  - `a_missing_compiler_or_cargo_is_named`: with an empty `PATH` and no `CC`, stderr has `no C compiler: `cc``; with a `PATH` holding only `cc` and no `CARGO`, it has ``cargo` is not on the`. Exit `2` both times.

  Transcripts, exit `2`: no `-o` gives `error: `--lang exe` needs `-o PATH`: an executable is not written to standard output`; `--target arm64` gives Task 4's `--target` refusal; `--opt live-frames` Task 3's, naming `--lang exe`; `--codegen llvm` clap's unknown argument. The `--cranelift-opt` refusal becomes `applies to `--lang clif`, `--lang asm` and `--lang exe` only`.

- [ ] **Step 2: Run** `cargo nextest run -p redextape-cli --test exe`. Expected: FAIL, `exe` is no value of `--lang`.

- [ ] **Step 3: Implement.** The missing `-o` is refused before the input is read. Ground the type first (`ty::ground`), as `--lang rxm` does, and refuse one `is_decodable_ground` does not take through `write_undecodable_result`, with `an executable's` as its `file`. Its depth line speaks of a `result` line, which an executable has none of, so for `exe` that line is `an executable's runtime takes a result type that nests types at most {MAX_TY_DEPTH} deep; this type nests them {depth} deep`. Link to `program` inside a `tempfile::TempDir`, read the bytes, and hand them to `write_output`; the directory goes with its guard on every path.

- [ ] **Step 4: Run** `cargo nextest run -p redextape-cli`. Expected: PASS, `emit_out`'s tests included.

- [ ] **Step 5: Docs.** README: the `exe` row, what it needs (`cc`, `cargo`, the checkout the CLI was built from), its exit codes `0`, `2`, `3` and `4` beside the CLI's, and that the file runs only on this kind of machine. `docs/architecture.md`: the CLI reaches executables; `tests/exe.rs`. Roadmap entry. Update `architecture-diagram/handoff.md` in the agents' state directory: the CLI's arrows into native code are solid. Commit: `Build a standalone executable from the command line`.

### PR B close-out

- [ ] As PR A's, with `scripts/check-all.sh --llvm-only`, since `redextape-native` and its runtime changed.
- [ ] Build the Docker image and start it: `redextape-native-rt` gains a build script that reads `crates/redextape-core/src`, the wasm packages compile that crate, and CI's `docker` job never runs on a PR.
