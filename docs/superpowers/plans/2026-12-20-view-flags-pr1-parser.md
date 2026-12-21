# View compile flags, PR 1: one flags parser in core — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A view's flags line parses in `redextape-core` exactly as `redextape emit` reads the same flags, and the CLI takes `--field-width auto`.

**Architecture:** A new module, `redextape_core::flags`, parses one whitespace-split line for one `View` into `ViewFlags` or a structured `FlagError`. The rule "the level is the base, and `--opt`/`--no-opt` apply on top left to right" moves into `OptConfig::from_flags`, which the CLI's `OptRequest` and the parser both call. `FieldWidth::parse` becomes the value parser for the CLI's `--field-width`. A CLI test runs about 2,500 lines through clap plus `emit`'s off-target guard, and through `parse_line`, and requires the same answer from each. The site doesn't change in this PR.

**Tech Stack:** Rust. `redextape-core` gains no dependency; the CLI keeps clap 4.6.7.

**Spec:** `docs/superpowers/specs/2026-12-18-view-compile-flags-design.md`

## The PRs

| PR | What it builds | Its plan |
|---|---|---|
| 1 | The parser in core and `--field-width auto` in the CLI | this file |
| 2 | One Core and a lowering per flag set: `Prepared` and the source map per `OptConfig`, with the TM half at the config's frame mode (`lower_tm_mapped_with`). The wasm `Session` and the worker key the rxm, TM, clif, asm and llvm legs by kind and flags, and links match through each program's own map. The page still asks for one flag set per kind, built from today's settings, so nothing looks different. | written while PR 1 is in review |
| 3 | The box: flags for each pane in the workspace, the header box, the pickers moved into `⋯`, migration of stored programs and share links, result rows labelled by flags, and the bound on history memory | written after Davey tries a prototype of the box on a test server |

## Where this plan departs from the spec

These are the builder's calls, made at `a9ae5bbc` against O6 as it landed (#333):

1. **No box refuses any pass.** The spec refuses "an explicit `--opt` or `--no-opt` for a pass that cannot change what the view shows", with O3's `live-frames` as its example. As landed, `live-frames` is an O2 pass, and it changes the rxm program when `tco` and `cycle-copies` are on. `cleanup::cleanup_with` keeps cycle copies only if the machine still builds at the config's frame mode; the test is `copies_are_held_to_the_frames_the_config_picks`. So under the spec's own rule no pass qualifies, and every view takes every pass, as `emit --lang rxm` does.
2. **`0` stays a synonym of `auto` in the shared parser,** because the CLI now reads `--field-width` through it and keeps accepting `0`. `redextape.toml`'s `emit.field-width` keeps its number, with `0` meaning auto (no key changes, per the spec's non-goals).
3. **The bound is 512 bytes and 64 tokens, not 256 and 32.** The longest meaningful line, which names every flag a view takes once and every pass once, is 252 bytes and 27 tokens for asm (measured). 256/32 would leave no room for a redundant flag. A test holds every view's longest line inside half the bound.
4. **Repeats of the two new flags.** `--cranelift-opt` may repeat and the last one wins, like `-O`, because the spec applies it left to right. `--target` refuses a repeat, like `--encoding`. Neither is a CLI flag yet; the native CLI plan gives them these clap rules.
5. **Lines the CLI accepts that the boxes refuse:**
   - `--reduce`, a non-goal on the site, which every view refuses by name;
   - `--` and `-o`, which aren't compile flags.

   The agreement test leaves these three out and says why.

## The CLI's rules, as the parser must copy them

Measured with the CLI built at `a9ae5bbc` (`redextape --no-config emit p.rxt --lang rxm|tm …`):

| Line | clap |
|---|---|
| `-O2`, `-O 2`, `-O=2`, `--opt-level 2`, `--opt-level=2` | accepted |
| `-O2 -O1`, `-O2 --opt-level=0` | accepted; the last level wins |
| `-O02`, `-O3` | invalid value |
| `-O`, `--opt`, `--encoding`, `--opt -O2`, `-O 2 -O` | a value is required (a token starting with `-` is never a value) |
| `--optimize --optimize` | cannot be used multiple times |
| `--optimize -O2`, `-O0 --optimize` | cannot be used with (either order) |
| `--opt tco --opt tco`, `--opt=tco`, `--no-opt=live-frames`, `--opt live-frames` | accepted |
| `--opt TCO` | invalid value |
| `--encoding binary --encoding unary`, `--field-width 8 --field-width 8` | cannot be used multiple times |
| `--field-width 08`, `--field-width +8` | accepted (`usize::from_str`) |
| `--field-width -1` | unexpected argument `-1` |
| `word`, `--bogus`, `--opt-lev 2`, `-- -O2` | unexpected argument |
| `--encoding binary` on `--lang rxm` | `emit`'s own refusal: applies to `--lang tm` only |

## Global Constraints

- `redextape-core` keeps no dependencies at default features (only optional `serde` and `ts-rs`), so the parser is hand-written.
- Source cites symbols, never `file:line`. Doc comments are `///` and `//!`. A comment says why. `scripts/check-comments.mjs` enforces this.
- Pre-commit runs clippy with `-D warnings` and the `check-*` scans. Never pass `--no-verify`.
- The CLI keeps its own wording for every refusal it makes today, and clap keeps its own for unknown flags and bad values. No golden in `crates/redextape-cli/tests/cmd/` changes except `emit_help.stdout`.
- Write "redextape" in lowercase in prose.

## Review Focus

1. **A pasted line with tabs or newlines** splits like spaces: `"-O2\t--opt\ttco\n"` equals `"-O2 --opt tco"` (Task 2, `whitespace_of_any_kind_separates_tokens`).
2. **Empty glued values:** `--opt=`, `-O=` and `--optimize=1` are refused, as clap refuses them (Task 2, `missing_and_bad_values_are_refused`; Task 4's vocabulary).
3. **A value starting with `-`:** `--field-width -1` and `--opt -O2` are a missing value, never a value of `-1` (Task 2; Task 4).
4. **Case and near misses:** `--Opt`, `-o2`, `--opt-lev`, `O2` and `TCO` are refused, never matched loosely (Task 2, `unknown_tokens_are_refused_first_problem_first`).
5. **A line past the bound** is refused before it is tokenised, even when it is all whitespace or would otherwise fail on an unknown token (Task 2, `the_line_is_bounded_before_it_is_read`).

---

### Task 1: A level and its overrides resolve in core

**Files:**
- Modify: `crates/redextape-core/src/tm/opt.rs` (`impl OptLevel`, `impl OptConfig`, tests)
- Modify: `crates/redextape-cli/src/opt.rs` (`OptRequest::from_flags`, tests)

**Interfaces:**
- Produces:
  - `OptLevel::ALL: [OptLevel; 3]`
  - `OptLevel::name(self) -> &'static str`, giving `"0"`, `"1"`, `"2"`
  - `OptLevel::parse(s: &str) -> Option<OptLevel>`, exact match
  - `OptConfig::from_flags(level: OptLevel, overrides: impl IntoIterator<Item = (OptPass, bool)>) -> OptConfig`, where `true` is `--opt`, applied in order

- [ ] **Step 1: Write the failing tests** in `opt.rs`'s `tests`:

```rust
#[test]
fn level_names_round_trip() {
    assert_eq!(OptLevel::ALL.map(OptLevel::name), ["0", "1", "2"]);
    for level in OptLevel::ALL {
        assert_eq!(OptLevel::parse(level.name()), Some(level));
    }
    for bad in ["3", "02", "O2", "-1", "", " 2"] {
        assert_eq!(OptLevel::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn from_flags_applies_overrides_over_the_level_in_order() {
    assert_eq!(OptConfig::from_flags(OptLevel::O0, []), OptConfig::default());
    assert!(OptConfig::from_flags(OptLevel::O2, [(OptPass::Tco, false), (OptPass::Tco, true)]).is_enabled(OptPass::Tco));
    assert!(!OptConfig::from_flags(OptLevel::O2, [(OptPass::Tco, true), (OptPass::Tco, false)]).is_enabled(OptPass::Tco));
    let mut want = OptConfig::for_level(OptLevel::O1);
    want.disable(OptPass::Dce);
    assert_eq!(OptConfig::from_flags(OptLevel::O1, [(OptPass::Dce, false)]), want);
}
```

In `crates/redextape-cli/src/opt.rs`, add `level_values_are_the_core_level_names`, shaped like `pass_values_are_the_core_pass_names`: `OptLevelArg`'s clap names equal `OptLevel::ALL.map(OptLevel::name)`, and each variant's `OptLevel::from(v).name()` is its clap name.

- [ ] **Step 2: Run them and watch them fail to compile**

Run: `cargo test -p redextape-core --lib tm::opt`
Expected: errors naming `ALL`, `name`, `parse` and `from_flags`.

- [ ] **Step 3: Implement the four items in `opt.rs`, then make `OptRequest::from_flags` call `OptConfig::from_flags(level, overrides.0.iter().map(|&(pass, on)| (pass.into(), on)))`.** Its level choice (`--optimize` is O2, else `-O`, else O0) and its `first_flag` stay in the CLI.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p redextape-core --lib tm::opt` and `cargo test -p redextape-cli --bin redextape opt::`
Expected: PASS, including the six existing CLI `opt` tests, unchanged.

- [ ] **Step 5: Commit** "Resolve a level and its pass flags in OptConfig::from_flags".

### Task 2: The flags-line parser

**Files:**
- Create: `crates/redextape-core/src/flags.rs`
- Modify: `crates/redextape-core/src/lib.rs` (`pub mod flags;` between `exits` and `frontend`)

**Interfaces:**
- Consumes: `OptLevel::parse` and `OptConfig::from_flags` (Task 1), `OptPass::parse`, `crate::tm::EncodingKind::parse`, `crate::tm::PINNED_FIELD_WIDTHS`.
- Produces (every type derives `Clone, Copy, Debug, PartialEq, Eq`, except `FlagError`, which drops `Copy`):
  - `pub enum View { Rxm, Tm, Clif, Llvm, Asm }` with `pub const ALL: [View; 5]` in that order
  - `pub enum FieldWidth { Auto, Pinned(usize) }` with `pub fn parse(s: &str) -> Option<FieldWidth>`: `"auto"` and `"0"` give `Auto`, and a `usize::from_str` value in `PINNED_FIELD_WIDTHS` gives `Pinned`
  - `pub enum CraneliftOpt { #[default] None, Speed }` with `pub fn parse` (`"none"`, `"speed"`) and `pub const fn for_level(level: OptLevel) -> CraneliftOpt` (O0 gives `None`; O1 and O2 give `Speed`)
  - `pub enum Target { #[default] X86_64, Arm64 }` with `pub fn parse` (`"x86-64"`, `"arm64"`)
  - `#[derive(Default)] pub struct ViewFlags { pub opt: OptConfig, pub encoding: Option<EncodingKind>, pub field_width: Option<FieldWidth>, pub cranelift: CraneliftOpt, pub target: Target }`. The two `Option`s are `None` when the flag wasn't typed, so the CLI can fall back on `redextape.toml`.
  - `pub enum FlagError { TooLong, Unknown(String), MissingValue(&'static str), BadValue { flag: &'static str, value: String }, Repeated(&'static str), Conflict { first: &'static str, second: &'static str }, NotTaken { flag: &'static str, view: View } }`. Each `&'static str` is the flag as typed: `"-O"` or `"--opt-level"`, not one standing for both. It has no `Display`, because each side words its own message.
  - `pub const MAX_LINE_BYTES: usize = 512;` and `pub const MAX_LINE_TOKENS: usize = 64;`
  - `pub fn parse_line(view: View, line: &str) -> Result<ViewFlags, FlagError>`

The parser's vocabulary, all in one table in `flags.rs`:

| Flag | Spellings | Value | Views | Repeated |
|---|---|---|---|---|
| level | `-O`, `--opt-level` | `OptLevel::parse`; `-O2` and `-O=2` attach it | all | the last wins |
| optimize | `--optimize` | none; `--optimize=x` is `BadValue` | all | `Repeated`; `Conflict` with a level, in either order |
| `--opt`, `--no-opt` | | `OptPass::parse` | all | applied in order |
| `--encoding` | | `EncodingKind::parse` | tm | `Repeated` |
| `--field-width` | | `FieldWidth::parse` | tm | `Repeated` |
| `--cranelift-opt` | | `CraneliftOpt::parse` | clif, asm | the last wins |
| `--target` | | `Target::parse` | asm | `Repeated` |
| `--reduce` | | not read | none | — |

How it reads a line:
1. Refuse the line with `TooLong` if it is past either bound: `line.len()` is checked before anything else, then the token count.
2. Split on `str::split_whitespace`.
3. For each token in order, the first problem is the answer:
   - it names no spelling: `Unknown(token)`;
   - the view doesn't take the flag: `NotTaken`;
   - its value is missing or bad: `MissingValue` or `BadValue`;
   - it repeats or conflicts: `Repeated` or `Conflict`.
4. A value is taken from the first of these that applies:
   - the text after the first `=` in the token;
   - for `-O`, the rest of the token;
   - the next token, unless that token starts with `-`, which gives `MissingValue`.
5. Resolve the settings:
   - **level:** the last level typed, or O2 under `--optimize`, else O0;
   - **`opt`:** `OptConfig::from_flags(level, the --opt and --no-opt flags in order)`;
   - **`cranelift`:** the last `--cranelift-opt`, else `CraneliftOpt::for_level(level)`;
   - **`target`:** as typed, else `X86_64`.

- [ ] **Step 1: Write the failing tests** in `flags.rs`'s `tests`. Helpers:

```rust
fn ok(view: View, line: &str) -> ViewFlags {
    parse_line(view, line).unwrap_or_else(|e| panic!("{view:?} {line:?}: {e:?}"))
}
fn err(view: View, line: &str) -> FlagError {
    parse_line(view, line).expect_err(line)
}
fn bad(flag: &'static str, value: &str) -> FlagError {
    FlagError::BadValue { flag, value: value.to_owned() }
}
fn level(l: OptLevel) -> OptConfig {
    OptConfig::for_level(l)
}
```

Tests and their assertions:

- `an_empty_line_is_the_program_as_built`:
  - for every view, `""`, `"  "` and `"\t\n"` give `ViewFlags::default()`;
  - `ViewFlags::default()` equals `{ opt: OptConfig::default(), encoding: None, field_width: None, cranelift: CraneliftOpt::None, target: Target::X86_64 }`.
- `every_level_spelling_parses_alike`:
  - on `View::Clif`, each of `-O2`, `-O 2`, `-O=2`, `--opt-level 2`, `--opt-level=2` and `--optimize` gives `(opt, cranelift) == (level(O2), Speed)`;
  - `-O1` gives `Speed` and `-O0` gives `None`;
  - on `View::Rxm`, `-O2 -O1` gives `level(O1)`.
- `the_level_is_the_base_wherever_it_sits`:
  - `-O1 --no-opt dce`, `--no-opt dce -O1` and `-O2 --no-opt dce -O1` all give `OptConfig::from_flags(O1, [(Dce, false)])`;
  - on `View::Asm`, `-O2 --cranelift-opt none` and `--cranelift-opt none -O2` both give `(level(O2), CraneliftOpt::None)`.
- `overrides_apply_left_to_right`:
  - `-O2 --no-opt tco --opt tco` has `tco`;
  - `-O2 --opt tco --no-opt tco` does not;
  - on `View::Clif`, `--cranelift-opt speed --cranelift-opt none` gives `None`.
- `every_view_takes_every_pass`: for every view, every `OptPass::ALL` and both `--opt` and `--no-opt`, the line `-O1 <flag> <pass.name()>` is accepted. This pins departure 1.
- `each_view_takes_its_own_flags`:
  - **Accepted:**
    - `(Tm, "--encoding binary --field-width 8")`, whose `(encoding, field_width)` is `(Some(EncodingKind::Binary), Some(FieldWidth::Pinned(8)))`;
    - `(Clif, "--cranelift-opt speed")`;
    - `(Asm, "--cranelift-opt none --target arm64")`, whose `target` is `Arm64`.
  - **`NotTaken { flag, view }`** for:
    - `(Rxm, "--encoding binary", "--encoding")`
    - `(Rxm, "--field-width auto", "--field-width")`
    - `(Rxm, "--cranelift-opt speed", "--cranelift-opt")`
    - `(Tm, "--cranelift-opt speed", "--cranelift-opt")`
    - `(Clif, "--target arm64", "--target")`
    - `(Llvm, "--cranelift-opt speed", "--cranelift-opt")`
    - `(Asm, "--encoding binary", "--encoding")`
    - `(Rxm, "--encoding ternary", "--encoding")`: a flag the view doesn't take is refused before its value is read.
  - `--reduce fold` is `NotTaken { flag: "--reduce", view }` in every view.
- `missing_and_bad_values_are_refused`: lines with `--encoding` or `--field-width` go to `View::Tm`, and the rest to `View::Asm`.
  - **`MissingValue`:**
    - `"-O"` gives `("-O")`, and `"--opt-level"` gives `("--opt-level")`;
    - `"--opt"` and `"--opt -O2"` give `("--opt")`;
    - `"--field-width -1"` gives `("--field-width")`.
  - **`bad(flag, value)`:**
    - level: `"-O3"` gives `bad("-O","3")`, `"-O02"` gives `bad("-O","02")`, `"-O="` gives `bad("-O","")`, and `"-Ofoo"` gives `bad("-O","foo")`;
    - `--opt` and `--optimize`: `"--opt TCO"` gives `bad("--opt","TCO")`, `"--opt="` gives `bad("--opt","")`, and `"--optimize=1"` gives `bad("--optimize","1")`;
    - TM values: `"--encoding ternary"`, `"--field-width 65"` and `"--field-width Auto"` give `bad` with that flag and value;
    - Cranelift and target: `"--cranelift-opt fast"` gives `bad("--cranelift-opt","fast")`, and `"--target x86_64"` gives `bad("--target","x86_64")`.
- `repeats_and_conflicts_follow_the_cli`:
  - **Refused:**
    - `--optimize --optimize` gives `Repeated("--optimize")`;
    - `--optimize -O1` gives `Conflict { first: "--optimize", second: "-O" }`;
    - `--opt-level=0 --optimize` gives `Conflict { first: "--opt-level", second: "--optimize" }`;
    - on `Tm`, `--encoding binary --encoding=binary` gives `Repeated("--encoding")` and `--field-width 8 --field-width 8` gives `Repeated("--field-width")`;
    - on `Asm`, `--target arm64 --target arm64` gives `Repeated("--target")`.
  - **Accepted:** `-O1 -O2`, `--opt tco --opt tco`, and `--cranelift-opt none --cranelift-opt none` (asm).
- `unknown_tokens_are_refused_first_problem_first`:
  - on `Rxm`, each of `word`, `--bogus`, `--Opt`, `--opt-lev`, `-o2`, `--`, `-x` and `O2` gives `Unknown(token)`;
  - `word --bogus` gives `Unknown("word")`;
  - `--encoding binary word` gives `NotTaken { flag: "--encoding", view: Rxm }`.
- `whitespace_of_any_kind_separates_tokens`: `ok(Rxm, "-O2\t--opt\ttco\n") == ok(Rxm, "-O2 --opt tco")`.
- `field_width_takes_auto_zero_and_the_pinned_range`:
  - `FieldWidth::parse` gives:
    - `Auto` for `"auto"` and `"0"`;
    - `Pinned(1)` for `"1"` and `Pinned(64)` for `"64"`;
    - `Pinned(8)` for `"08"` and `"+8"`.
  - `None` for `"65"`, `"-1"`, `""`, `"Auto"`, `"x"` and `"18446744073709551616"`.
- `the_line_is_bounded_before_it_is_read`:
  - `" ".repeat(MAX_LINE_BYTES + 1)` gives `TooLong`;
  - `MAX_LINE_TOKENS` copies of `-O0` are accepted, and one more gives `TooLong`;
  - `format!("{} word", " ".repeat(MAX_LINE_BYTES))` gives `TooLong`, not `Unknown`.
- `the_longest_meaningful_line_fits_twice_over`:
  - for each view, build `--opt-level 2`, then `--no-opt <name>` for every pass, then:
    - for `Tm`, `--encoding binary --field-width auto`;
    - for `Clif`, `--cranelift-opt speed`;
    - for `Asm`, `--cranelift-opt speed --target x86-64`.
  - the line is accepted, and `2 * len <= MAX_LINE_BYTES` and `2 * tokens <= MAX_LINE_TOKENS`. For asm today that is 252 bytes and 28 tokens.

- [ ] **Step 2: Run them and watch them fail**

Run: `cargo test -p redextape-core --lib flags`
Expected: compile errors (`parse_line` and the types don't exist yet).

- [ ] **Step 3: Implement `flags.rs`** from the table and the reading rules above. The module doc says that a line is the CLI's flags for one view, and points at the spec's "One flag parser" section.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p redextape-core --lib flags`
Expected: PASS, all twelve.

- [ ] **Step 5: Commit** "Parse a view's flags line in core".

### Task 3: `--field-width` takes `auto`

**Files:**
- Modify: `crates/redextape-cli/src/emit.rs`:
  - add `pub fn field_width_arg`;
  - make `Options.field_width: Option<FieldWidth>`;
  - make `Width::resolve(flag: Option<FieldWidth>, configured: usize)`;
  - update the tests that build `Options`;
  - add a test pinning the encoding names.
- Modify: `crates/redextape-cli/src/cli.rs`: `Emit::field_width` becomes `Option<FieldWidth>` with `value_parser = crate::emit::field_width_arg`, and its doc names `auto`.
- Modify: `crates/redextape-cli/src/main.rs`: in the `Emit` arm, remove the range check and its comment; clap's value parser now refuses those values.
- Modify: `crates/redextape-cli/tests/config_cli.rs` (one new test).
- Modify: `crates/redextape-cli/tests/cmd/emit_help.stdout` (regenerated).
- Modify: `crates/redextape-cli/README.md`, the `--field-width` row of the `--lang tm` flags table.

**Interfaces:**
- Consumes: `redextape_core::flags::FieldWidth::parse` (Task 2).
- Produces:
  - `emit::field_width_arg(s: &str) -> Result<FieldWidth, String>`, whose error is `format!("must be auto or 0 (auto-fit), or in {lo}..={hi}")` with `(lo, hi)` from `PINNED_FIELD_WIDTHS`;
  - `emit::Options.field_width: Option<FieldWidth>`.

- [ ] **Step 1: Write the failing tests**
  - **`emit.rs`, `encoding_values_are_the_core_encoding_names`:** `EncodingArg`'s clap names equal `EncodingKind::ALL`'s `name()`s, and each `EncodingKind::from(v).name()` is its clap name.
  - **`config_cli.rs`, `auto_is_the_search_and_overrides_a_pinned_config_width`:** in a tree whose `redextape.toml` holds `[emit]\nfield-width = 2\n`, with `p.rxt` = `1 + 2\n`:
    - `emit p.rxt --lang tm` exits 2, because the pinned width 2 cannot hold 3;
    - `emit p.rxt --lang tm --field-width auto` and `… --field-width 0` both exit 0 with the same stdout;
    - that stdout equals the stdout of `--no-config emit p.rxt --lang tm`.
  - The existing `an_out_of_range_field_width_flag_is_refused_and_writes_nothing` stays as it is. It must still pass on clap's message, which now reads `invalid value '65' for '--field-width <CELLS>': must be auto or 0 (auto-fit), or in 1..=64`.

- [ ] **Step 2: Run them and watch them fail**

Run: `cargo test -p redextape-cli --test config_cli auto_is_the_search`
Expected: FAIL, because clap refuses `auto` ("invalid digit found in string").

- [ ] **Step 3: Implement the changes listed under Files.** `Width::resolve` maps `(Some(Auto), _) | (None, 0)` to `AutoFit`, `(Some(Pinned(n)), _)` to `Flag(n)`, and `(None, n)` to `Config(n)`. The README row becomes: `--field-width N\|auto` — "sets the width of a number on the tape, from 1 to 64 cells. `auto` (or `0`), or no flag, tries 4 and doubles up to 64 until the values fit".

- [ ] **Step 4: Regenerate the help golden and run the CLI tests**

Run: `SNAPSHOTS=overwrite cargo test -p redextape-cli --test cli`, then `git diff --stat crates/redextape-cli/tests/cmd/`
Expected: only `emit_help.stdout` changed, and only in `--field-width`'s help.
Run: `cargo test -p redextape-cli`
Expected: PASS.

- [ ] **Step 5: Commit** "Take --field-width auto through core's parser".

### Task 4: The CLI and the parser agree on every line

**Files:**
- Modify: `crates/redextape-cli/src/emit.rs`: extract `pub fn off_target(lang: Lang, opts: &Options<'_>) -> Option<String>` from `run`'s guard. It returns the refusal `run` writes today, word for word (`--encoding`, `--field-width` or `--reduce` off `--lang tm`, and an optimization flag on `--lang lambda`). `run` writes it and returns `ToolFailed`.
- Create: `crates/redextape-cli/src/flags_agreement.rs`
- Modify: `crates/redextape-cli/src/main.rs`: add `#[cfg(test)] mod flags_agreement;`

**Interfaces:**
- Consumes:
  - `flags::{parse_line, View, FieldWidth}` (Task 2);
  - `emit::Options` and `emit::off_target`;
  - `opt::OptRequest::from_flags`;
  - `cli::{Cli, Command}`.

- [ ] **Step 1: Write the test.** The helpers, as code:

```rust
type Answer = (OptConfig, Option<EncodingKind>, Option<FieldWidth>);

/// `emit p.rxt --lang <lang> <line>`'s settings, or `None` when clap or `emit::off_target` refuses
/// the line. Nothing is read: both refusals come before the input is.
fn cli_answer(lang: &str, line: &str) -> Option<Answer> {
    let argv = ["redextape", "emit", "p.rxt", "--lang", lang].into_iter().chain(line.split_whitespace());
    let cli = Cli::try_parse_from(argv).ok()?;
    let Command::Emit { lang, encoding, field_width, reduce, optimize, opt_level, pass_overrides, .. } = cli.command
    else {
        unreachable!("argv names emit")
    };
    let opts = emit::Options {
        encoding,
        field_width,
        reduce: reduce.as_deref(),
        opt: OptRequest::from_flags(optimize, opt_level, &pass_overrides),
        ..emit::Options::default()
    };
    if emit::off_target(lang, &opts).is_some() {
        return None;
    }
    Some((opts.opt.config, opts.encoding.map(EncodingKind::from), opts.field_width))
}

fn site_answer(view: View, line: &str) -> Option<Answer> {
    flags::parse_line(view, line).ok().map(|f| (f.opt, f.encoding, f.field_width))
}
```

The lines:
- **`VOCAB` (35 entries):**
  - levels: `-O0`, `-O2`, `-O 1`, `-O=2`, `--opt-level 2`, `--opt-level=0`, `-O3`, `-O02`, `-O`, `-O=`;
  - `--optimize`, `--optimize=1`;
  - passes: `--opt tco`, `--opt=dce`, `--opt live-frames`, `--no-opt known-closures`, `--no-opt=tco`, `--opt TCO`, `--opt`, `--opt=`;
  - encodings: `--encoding binary`, `--encoding=unary`, `--encoding ternary`, `--encoding`;
  - field widths: `--field-width 8`, `--field-width=64`, `--field-width 0`, `--field-width auto`, `--field-width 65`, `--field-width -1`, `--field-width`;
  - unknown: `word`, `--bogus`, `--Opt tco`, `-x`.
- **`FIXED`:**
  - `-O2 --no-opt dce -O1`
  - `--no-opt dce -O1`
  - `-O2 --no-opt tco --opt tco`
  - `-O2 --opt tco --no-opt tco`
  - `-O0 --opt=dce --no-opt=dce --opt dce`
  - `--optimize --no-opt known-closures`
  - `--no-opt tco --optimize`
  - `-O2 --encoding binary --field-width 16`
  - `--encoding binary -O1 --field-width auto --no-opt cse`
- **The lines checked:** the empty line, each `VOCAB` entry, each ordered pair `format!("{a} {b}")` (including `a == b`), and `FIXED`.

The test is `the_cli_and_the_flags_box_answer_every_line_alike`:
- for `(lang, view)` in `[("rxm", View::Rxm), ("tm", View::Tm)]` and each line, it asserts `cli_answer(lang, line) == site_answer(view, line)`, with `"{lang}: {line:?}"` in the message;
- it counts accepted and refused answers and asserts both counts with `assert_eq!`. Set the expected numbers from the first passing run's printout, so a later change to the vocabulary has to update them knowingly.

Its doc comment names the three lines it leaves out and why: `--reduce` (not taken on the site), `--` and `-o` (not compile flags).

- [ ] **Step 2: Run it**

Run: `cargo test -p redextape-cli --bin redextape flags_agreement -- --nocapture`
Expected: PASS once Step 1's counts are filled in. If a line disagrees, the parser is wrong unless the line is one of the three exclusions. Fix `flags.rs`, add the line to Task 2's tests, and rerun.

- [ ] **Step 3: Sabotage it**

Copy `crates/redextape-core/src/flags.rs` to the scratch directory. In the copy left in the tree, make a repeated `--encoding` accepted (skip its `Repeated` return), then run Step 2's command.
Expected: FAIL, naming a `tm` line with two `--encoding` flags.
Restore the file from the saved copy and `cmp` it against that copy (never `git checkout`), then rerun: PASS.

- [ ] **Step 4: Run the CLI goldens**, since `run`'s refusal text now comes from `off_target`

Run: `cargo test -p redextape-cli --test cli`
Expected: PASS with no golden rewritten, which pins `emit_encoding_off_target`, `emit_opt_lambda` and the rest word for word.

- [ ] **Step 5: Commit** "Check that emit and the flags parser agree on every line".

### Task 5: Docs, the roadmap entry, the gate and the review

**Files:**
- Modify: `docs/architecture.md`. In `### Turing machine backend`, after the paragraph that names `RxmForm::Optimized`, `-O 2` and `--optimize`, add: "`OptConfig::from_flags` is where a level and its `--opt` and `--no-opt` flags resolve, for `run` and `emit` alike. `flags.rs` reads the same flags, with `--encoding`, `--field-width`, `--cranelift-opt` and `--target`, as one view's flags line (`parse_line`), and a CLI test holds it to what `emit` accepts."
- Add: `docs/superpowers/specs/2026-12-18-view-compile-flags-design.md` (the approved spec, unchanged) and this plan.
- Modify: `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`: one entry, appended.

- [ ] **Step 1: Write the docs edit and commit it with the spec and this plan** ("Add the view compile flags spec and the PR 1 plan").

- [ ] **Step 2: Fetch, then rebase onto `origin/main`** if it moved; on a roadmap conflict, rebuild that file as main's copy plus this branch's entry. Run `git merge-tree --write-tree origin/main HEAD` first to see whether anything conflicts.

- [ ] **Step 3: Run the full gate.** Send its log to the scratch directory and read the summary lines.

Run: `scripts/check-all.sh`
Expected: exit 0. It includes the wasm build and browser tiers, because the site's wasm compiles `redextape-core`.

- [ ] **Step 4: Review the whole branch.** A review subagent reads `git diff origin/main...HEAD`, every commit, against the spec and this plan. Fix what it confirms, then review the fixes. Report the findings to Davey before the PR opens.

- [ ] **Step 5: Append the roadmap entry** after the last code commit. Shape it like #333's: a `####` heading in capitals with the date, lane `view-compile-flags` and `main`'s commit, then what landed, the departures above, and what it didn't do (no site change; PR 2 and PR 3). Commit it.

- [ ] **Step 6: Open the PR** on the forge. Title, 63 columns: "Parse a view's flags line in core and accept --field-width auto". Write a short body as `docs/conventions.md` describes.
