# A native path in the CLI

Date: 2026-12-18. Status: approved by Davey, 2026-12-18.

Builds on O6 (`-O` levels and pass flags) and R0 (the optimize rename) from the 2026-12-17 duet packet, and on [compile flags for each view](2026-12-18-view-compile-flags-design.md), whose shared flag parser defines `--cranelift-opt` and `--target`. Not urgent: build it after the per-view flags. Names below use R0's spelling. Line numbers are at `main` @4e4edf05.

## Intent

Completeness. The CLI should reach every pathway the project has. Today it reaches three of the four backends: the [CLI spec](2026-08-22-cli-emit-and-run-design.md) left native out only because `redextape-native` was not a CLI dependency (its §1.10), not for a design reason. The library already runs, lists and links native code, but only tests and examples reach any of it.

## Goals

- `redextape run --backend native` runs a program natively and prints its value, as the other backends do.
- `redextape emit --lang clif`, `--lang llvm` and `--lang asm` write the text the site's clif, llvm and asm views show.
- `redextape emit --lang exe -o PATH` writes a standalone executable for the machine it runs on.
- The flags are the ones the per-view flags spec names, so a line from a clif, llvm or asm box works after `emit --lang clif`, `llvm` or `asm`.
- The CLI's README, `docs/architecture.md` and the held architecture diagram describe the new paths.

## Non-goals

- **LLVM executables.** `llvm::object_bytes` exists only to measure object size: it emits no entry point and no run configuration, and nothing links it. LLVM gets the JIT run only.
- **Executables outside the checkout.** The runtime library an executable links against is built inside the checkout the CLI was built from. Bundling it into the CLI binary can come later.
- **Cross-linking.** An executable is for the host. `--target` stays an asm-text flag.
- **LLVM's `O3`, `Os` and `Oz` from the CLI.** `-O` stops at `2`, as O6 decided. The `opt_report` example keeps reaching the rest.
- **`--backend native` on a `.rxm` or `.tm` file.** Those keep refusing `--backend`, as today.
- **A `build` command, or an alias for one.** See Approaches.
- **`redextape.toml` keys** for any of these flags.

## Anti-goals

- A default CLI build that needs LLVM installed.
- A native answer that disagrees with the reference and no test notices.
- A flag that is silently ignored. For example, `--cranelift-opt` with `--codegen llvm` is refused, not dropped.

## Approaches

- **How it is built: one sensible way.** The CLI takes `redextape-native` and `redextape-mc` as dependencies and mostly calls functions that already exist. Only the executable's runtime changes: it gains the program's language and a stamp (below). A separate native binary would split the CLI for no gain and let its flags and errors drift. Bundling the runtime library into the CLI, so executables work anywhere, needs a second cargo build inside the CLI's own build, competing for the same build directory; that is more than completeness asks for.
- **Executables: in.** Davey chose to include them (2026-12-18), knowing they need `cc` and the checkout.
- **`emit --lang exe`, not `build`.** An executable is one more output form, which is what `emit` writes. rustc's `--emit` lists `asm`, `llvm-ir` and `link` (an executable) side by side. `build` suggests a project build, with files and a manifest, which redextape does not have, and an alias is two names for one action. This is the controller's recommendation, given when Davey asked; his approval of this spec settles it.

## The commands

### `run --backend native`

- **Input.** Source only (`.rxt`, `.rxc`, `.rxml`), like `--backend lambda` and `--backend tm`.
- **Lowering.** The program is lowered with the `OptConfig` that `-O`, `--opt` and `--no-opt` give (O6's `lower_program_with`). `run_native_with` always lowers as built, so the CLI lowers first and then calls the code generator itself.
- **`--codegen cranelift|llvm`.** The default is `cranelift`, which runs `jit::compile_and_run`. `llvm` runs `llvm::compile_and_run`, and only in a CLI built with its `llvm` feature. Without that feature, `--codegen llvm` is refused at run time with a message naming the feature. `--codegen` is refused anywhere else.
- **The code generator's level.** `-O0` gives the native `OptLevel::O0`; `-O1` and `-O2` give `O1` and `O2`. Cranelift collapses these through `codegen::cranelift_opt_level`: `O0` is `none`, and `O1` and `O2` are `speed`. `--cranelift-opt none|speed` sets Cranelift's level alone, with the level as the base wherever `-O` sits, as the flags spec says. It is refused with `--codegen llvm`.
- **The answer.** `NativeRun::Ran` is decoded by type (`decode_rxm_ty_reason`) and printed as the other backends print. `HitCap`, `Fault` and `LowerError` map onto the CLI's existing exit codes and wording for a step limit, a run-time fault and a program a backend can't run (`crates/redextape-cli/README.md`, *Exit codes*). The caps are `DEFAULT_CAPS`, as for rxm runs.

### `emit --lang clif`, `--lang llvm`, `--lang asm`

- **`clif`** writes the CLIF of every function, from `build_listing`. As built for Cranelift `none`; after Cranelift's optimizer for `speed`. It is the same IR the clif view lists.
- **`llvm`** writes `llvm_text`'s module, before any LLVM pass, as the llvm view shows it. It needs no LLVM. `-O` sets only the rxm level here, and `--cranelift-opt` is refused.
- **`asm`** writes `redextape_mc::machine_listing`'s rows for `--target x86-64|arm64`, default `x86-64` to match the site's asm box. `--syntax att|intel` picks the x86-64 syntax, default `att` as on the site, and is refused for arm64. Rows are written as the site's listing draws them by default.
- **`--syntax` is an output flag, like `-o`,** not a compile flag. The site's asm box doesn't take it, because on the site the syntax is a pane's display setting. The flags spec's agreement between the box and the CLI covers compile flags only. `--syntax` and `-o` are CLI-only by design.
- **Output.** All three write to standard output or `-o`, like the other text forms. `-O`, `--opt` and `--no-opt` apply to all three, and `--cranelift-opt` to `clif` and `asm`.

### `emit --lang exe -o PATH`

- **What it does.** Lowers as for `run --backend native`, then calls `aot::emit_object` (Cranelift only) and `aot::link_executable`. The executable prints the program's value when run.
- **It prints in the program's language,** as `run` does through `Language::value_text`: rxC writes `{1, 2}` and rxML writes `[1; 2]`. Today `rt_run` prints with `format_value_capped`, which is redextape's style, and `serialize_config` records no language. So the configuration gains the language, and the runtime's printer uses that language's spelling (`format_value_spelled`). Its own exit codes are `rt_run`'s: 2 for a fault, 3 for the depth cap, 4 for a malformed configuration (`redextape_native_rt::rt_run`). The README records them beside the CLI's.
- **`-o` is required,** because an executable cannot go to standard output. Without it, the command is refused.
- **`--target` and `--codegen` are refused,** since the executable is always for the host and always built with Cranelift.
- **What it needs.** `cc` on the `PATH`, and the runtime staticlib that `aot::locate_staticlib` builds with `cargo build -p redextape-native-rt --features link-names`. Today that `cargo` call runs in the current directory (`aot.rs:404` sets no `current_dir`), so it fails when the CLI is started outside the checkout. The build must run in the checkout the CLI was built from, whatever the working directory. When `cc`, `cargo` or the checkout is missing, the CLI says which, in plain words, and exits 2.
- **No stale runtime.** A failed runtime build is an error, never a fallback to a staticlib already on disk. The object and the staticlib also carry a matching stamp, for example a symbol named after a hash of the runtime's interface. A runtime built from a checkout that has changed since the CLI was built then fails to link, with a message to rebuild the CLI. The stamp's mechanism is the builder's call.

### Refusals

The native targets read their compile flags through the shared parser with the matching view's rules. So `run --backend native` and `emit --lang clif`, `llvm`, `asm` and `exe` refuse an explicit `--opt` or `--no-opt` for a pass that cannot change their output, such as O3's `live-frames`, as the clif, llvm and asm boxes do. `emit --lang rxm` keeps O6's acceptance.

Each new flag is refused off its target, in the CLI's existing form (`error: \`--syntax\` applies to \`--lang asm\` only`):

| Flag | Applies to |
|---|---|
| `--codegen` | `run --backend native` |
| `--cranelift-opt` | `run --backend native` with Cranelift, `emit --lang clif`, `asm`, `exe` |
| `--target` | `emit --lang asm` |
| `--syntax` | `emit --lang asm` for x86-64 |
| `-O`, `--opt`, `--no-opt` | everything O6 allows, plus `run --backend native` and `emit --lang clif`, `llvm`, `asm`, `exe` |

## Build and dependencies

- `redextape-cli` depends on `redextape-native` (default features, so Cranelift and the runtime) and on `redextape-mc` with both `x86` and `arm64`. A new CLI feature `llvm` turns on `redextape-native/llvm`. The default build has no LLVM.
- The CLI build gets heavier with Cranelift; record its clean-build time before and after in the PR.
- A dependency change runs `scripts/check-licences.sh` and regenerates what it asks for.
- New CLI code counts toward CI's 90% line-coverage floor, so the executable tests run in the `rust` job, which already runs `aot_oracle` with `cc`. The `llvm` feature's tests run in the `rust-llvm` leg.

## Checks

- **Agreement.** `run --backend native` gives the same value as `--backend reference` across the CLI's example corpus at `-O0`, `-O1` and `-O2`, with Cranelift. The same runs with `--codegen llvm` in the `rust-llvm` leg.
- **Text forms.** Transcript goldens for `emit --lang clif`, `llvm` and `asm` (both targets, both syntaxes) on a small program, at `-O0` and `-O2`.
- **Executables.** Build one, run it, and compare its output and exit code with `run --backend reference`, for `.rxt`, `.rxc` and `.rxml` programs whose values print differently in each language. A runtime build that fails is an error, and a staticlib with a different stamp fails to link. Started from outside the checkout, it still builds. Without `-o` it is refused, and `--target` is refused. With `cc` missing from the `PATH`, the message says so and the exit is 2.
- **Refusals.** A transcript per row of the refusals table.
- **Shared parser.** The flags spec's agreement test covers the new flags for every view that takes them.

## Docs

- `crates/redextape-cli/README.md`: `run`'s backends, `emit`'s forms, the executable's needs and exit codes, and the new flags.
- `docs/architecture.md`: the crates table (the CLI's dependencies) and *How the backends are checked*.
- The held architecture diagram (`architecture-diagram/handoff.md` in the agents' state directory): the CLI's arrows into native code become solid.

## Left to the builder

- How `-O` reaches the native `OptLevel` when `--cranelift-opt` overrides it, given that `jit::compile_and_run` takes the native level.
- How `locate_staticlib` finds the checkout, for example from the compile-time manifest directory.
- The exact wording of the new messages, in the CLI's style.
- Whether the text forms share one writer with the site's packages or only their functions.
- The task order and the PR split. Executables could be a second PR after `run` and the text forms.
