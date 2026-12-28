#!/usr/bin/env bash
# The full feature-matrix gate: every config the crate supports, in one command.
#
# CI invokes this same script (.forgejo/workflows/ci.yml), so the local and CI gates run the same legs. Its
# `rust` job first deletes the web/ files that `scripts/check-scoped.sh --list-unread-web` prints.
# The pre-commit hooks deliberately do NOT run it — they stay fast: fmt and clippy on a Rust change, biome
# and tsc on a web/ one, the Lua/parser check on a grammar one, the word check on a change to either
# edition of the licence, plus the `always_run` tree-wide gates
# (control bytes, `file:line` citations, symbol-citation attributions, documented figures, shared doc
# regions, colour literals, grammar `.wasm`, third-party licences, comment history, block size and
# share) on every commit; count them in `.pre-commit-config.yaml`'s `always_run: true` entries, not in
# this comment. This script is the merge gate, and CI's `gate` job holds a merge to it. Before a push, run
# scripts/check-scoped.sh and the tiers the diff touches: docs/development.md lists them.
#
#   scripts/check-all.sh                  # everything: base, LLVM and browser configs
#   scripts/check-all.sh --no-llvm        # skip LLVM (no toolchain installed)
#   scripts/check-all.sh --no-browser     # skip the browser leg (no Chrome, or no time for it)
#   scripts/check-all.sh --llvm-only      # ONLY the LLVM configs — NOT a full gate on its own
#   scripts/check-all.sh --browser-only   # ONLY the browser leg — NOT a full gate on its own
#   scripts/check-all.sh --list           # print the legs the mode selects; run nothing
#
# --llvm-only exists because no flag is `--no-llvm` PLUS the LLVM configs by construction, so CI's
# `rust-llvm` job, invoked with no flag, would recompile every non-LLVM config the `rust` job has already
# run, from a different cache key. See docs/superpowers/specs/2026-08-04-ci-scope-filters-design.md §2.2.
#
# THE BROWSER TIER IS THE SAME SHAPE OF ANSWER TO THE SAME SHAPE OF PROBLEM, and it is worth saying
# why it is a TIER rather than a separate script. `wasm-pack test` needs a browser, which not every
# machine running this gate has — exactly LLVM's position, and LLVM is not excluded for it;
# it has a tier and an opt-out. A separate `check-browser.sh` would sit OUTSIDE the union
# invariant below, so "full gate" would quietly stop meaning full, and it would be a script nobody
# runs. The browser leg covers what nothing else can: the wasm32 rows below check that the crates
# BUILD for wasm32, while `#[wasm_bindgen]`'s generated glue and `serde-wasm-bindgen`'s marshalling
# only execute in a browser. `session.rs` and `tm_leg.rs` are natively tested precisely so logic lives outside
# that shell — which means a wasm-bindgen or serde-wasm-bindgen bump can break the boundary with every
# other leg green.
#
# This gate runs the FAST test tier only. The slow tier (exhaustive sweeps, marked
# `#[ignore = "slow tier: ..."]`) has its own script and its own CI job: scripts/check-slow.sh.
# Kept separate deliberately, so CI can run the two side by side.
set -euo pipefail
cd "$(dirname "$0")/.."

# ts-rs writes its generated TypeScript during `cargo test`, and resolves this variable relative to
# each crate's MANIFEST directory rather than the workspace root — so leaving it unset makes the
# `--features ts` test leg scatter a `bindings/` directory into whichever crate ran it,
# `crates/redextape-core/`, `crates/redextape-wire/` and `crates/redextape-clif/` alike. `.gitignore`'s
# `crates/*/bindings/` entry (beside `/web/bindings/`) keeps that scatter from ever showing up as an
# untracked file, but it is still the wrong copy: not what the web build consumes, and silently stale
# the moment `web/bindings/` and a crate-relative `bindings/` disagree. Absolute, and set once for every leg, so
# the gate writes the same bindings the web build consumes instead of a stray copy nobody reads.
export TS_RS_EXPORT_DIR="$PWD/web/bindings"
# ts-rs also reads these three, and each changes the text it writes rather than where it goes.
unset TS_RS_IMPORT_EXTENSION TS_RS_LARGE_INT TS_RS_USE_V11_HASHMAP

# THE SCRIPT ASSUMES CWD == REPO ROOT IN SEVERAL PLACES, AND THE `cd` ABOVE ENFORCES IT.
# `check_grammars` walks `grammars/` for `tree-sitter.json`, the browser leg passes the relative
# `crates/redextape-wasm` straight to `wasm-pack test`, and `ensure_treesitter`'s probe list checks the
# relative `.tools/tree-sitter`: without the `cd`, every one of those breaks, silently or with a raw
# `cd: ...: No such file or directory`, when run from a subdirectory. Nothing else in this file depends
# on the CALLER's directory — every other leg is a `cargo` invocation, and cargo finds the workspace
# manifest by searching upward regardless of cwd, so the `cd` (matching scripts/setup-dev.sh's own `cd`)
# can only fix cases that break without it, not change a working one.

run() { echo; echo "==> $*"; "$@"; }
usage() {
  echo "usage: scripts/check-all.sh [--no-llvm] [--no-browser] [--llvm-only | --browser-only] [--list]" >&2
  exit 2
}

# Parsed up front so a typo (`--no-llvmm`) fails immediately rather than silently falling through to
# a full run — a flag that quietly does the opposite of what was asked is the same class of bug as a
# gate that quietly covers less than it claims.
#
# THREE INDEPENDENT WANTS, NOT ONE `mode`, because a third tier forces it. With two tiers
# a single `mode` variable could name every reachable state; with three it cannot, because "skip LLVM
# but keep the browser" and "skip both" are different runs and CI needs to ask for each. The `--no-*`
# flags subtract, the `--x-only` flags select exactly one tier, and the conflicts below are rejected
# rather than silently resolved.
list_only=0
only=""
no_llvm=0
no_browser=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --no-llvm)    no_llvm=1; shift ;;
    --no-browser) no_browser=1; shift ;;
    --llvm-only)
      [ -z "$only" ] || [ "$only" = llvm ] \
        || { echo "error: --llvm-only and --browser-only are exclusive" >&2; usage; }
      only=llvm; shift ;;
    --browser-only)
      [ -z "$only" ] || [ "$only" = browser ] \
        || { echo "error: --llvm-only and --browser-only are exclusive" >&2; usage; }
      only=browser; shift ;;
    --list)
      list_only=1; shift ;;
    *)
      echo "error: unknown argument: $1" >&2; usage ;;
  esac
done

# `--llvm-only --no-llvm` asks for a run whose only tier is one it also excludes: it would cover
# nothing but the `both` rows and still exit 0, which is the "green run that covered nothing" defect
# check_legs guards against one level down. Rejected rather than resolved in either direction.
#
# WRITTEN AS `if`, NOT `[ ... ] && { ... }`, and that is not a style preference. Under `set -e` a
# bare `A && B` statement whose A is false makes the LIST's status 1 and aborts the script — so the
# guard would kill every ordinary run, the one case it is supposed to wave through.
if [ "$only" = llvm ] && [ "$no_llvm" -eq 1 ]; then
  echo "error: --llvm-only and --no-llvm contradict each other" >&2; usage
fi
if [ "$only" = browser ] && [ "$no_browser" -eq 1 ]; then
  echo "error: --browser-only and --no-browser contradict each other" >&2; usage
fi

case "$only" in
  llvm)    want_base=0; want_llvm=1; want_browser=0 ;;
  browser) want_base=0; want_llvm=0; want_browser=1 ;;
  *)       want_base=1
           want_llvm=1
           want_browser=1
           if [ "$no_llvm" -eq 1 ]; then want_llvm=0; fi
           if [ "$no_browser" -eq 1 ]; then want_browser=0; fi ;;
esac

# THE LEG TABLE — the single source of truth for what this gate covers.
#
# Each row is `tier|kind|cargo args`. `both` rows run in every mode, `base` rows are exactly what
# --no-llvm runs, `llvm` rows are exactly what --llvm-only runs. So
#
#     --no-llvm  ∪  --llvm-only  ≡  full
#
# holds BY CONSTRUCTION — the modes select {both,base} and {both,llvm}, whose union is the whole
# table — rather than by anyone remembering to keep three lists in step. Three hand-maintained lists
# drift, and a mode that quietly covers less than its name claims is the exact defect this gate
# exists to catch. `--list` makes the property checkable from outside the script; check_legs() below
# catches the two things --list cannot: a row tagged with a tier no mode selects, and a row tagged
# with a kind do_leg does not dispatch on.
#
# ROW ORDER IS RUN ORDER. Cheap always-first legs (fmt, clippy) stay at the top of their tier so a
# formatting slip fails in seconds rather than after a feature matrix.
#
# Every config gets clippy AND tests; a config that is built but never tested is a blind spot. The
# default (`cranelift`) config is covered by the --workspace pair, and core's `serde` tests by its test row.
#
# `--features llvm` is additive to the default `cranelift`, so it is NOT a distinct build from
# `--features "cranelift llvm"`; the genuinely LLVM-only config is --no-default-features --features llvm.
LEGS=(
  "both|fmt|"
  "base|grammar|"
  "base|grammarwasm|"
  "base|wasmprobe|"
  "base|clippy|--workspace --all-targets"
  # THIS ROW IS CORE'S `serde` TEST ROW TOO: other members turn the feature on in any workspace build, so a
  # `-p redextape-core --features serde` test row would run the same tests with the same core features. Only
  # shared dependencies' features would differ, `serde_json`'s `preserve_order` among them, and the core `ts`
  # test row, whose `ts` turns `serde` on, already builds `serde_json` as core alone does. The flag asks for the
  # feature by name, so those members' manifests cannot drop core's serde tests from the gate.
  "base|test|--workspace --features redextape-core/serde"
  "base|clippy|-p redextape-core --features serde --all-targets"
  "base|wasm|-p redextape-core --lib"
  "base|wasm|-p redextape-core --lib --features serde"
  "base|clippy|-p redextape-core --features ts --all-targets"
  "base|test|-p redextape-core --features ts"
  "base|wasm|-p redextape-core --lib --features ts"
  "base|wasm|-p redextape-wasm --lib"
  "base|clippy|-p redextape-wire --features ts --all-targets"
  "base|test|-p redextape-wire --features ts"
  "base|wasm|-p redextape-wire --lib"
  "base|wasm|-p redextape-wire --lib --features ts"
  "base|clippy|-p redextape-clif --features ts --all-targets"
  "base|test|-p redextape-clif --features ts"
  "base|wasm|-p redextape-clif --lib --features ts"
  # Each target of `redextape-mc` is a feature, and each package holds one target, so each builds alone for
  # wasm32; `--workspace` turns on both, through `redextape-cli`, but not `ts`, so the row that tests all three
  # is the one that runs the `ts` tests. arm64 alone and `ts` alone, which no other row builds natively, are
  # clippied alone with no test row: no code in the crate is built only when a target is absent, so their tests
  # are the arm64 and `ts` parts of that row, and a row would run them again.
  "base|clippy|-p redextape-mc --features x86,arm64,ts --all-targets"
  "base|test|-p redextape-mc --features x86,arm64,ts"
  "base|clippy|-p redextape-mc --features arm64 --all-targets"
  "base|clippy|-p redextape-mc --features ts --all-targets"
  "base|wasm|-p redextape-mc --lib --features x86"
  "base|wasm|-p redextape-mc --lib --features arm64"
  "base|clippy|-p redextape-llvm --features ts --all-targets"
  "base|test|-p redextape-llvm --features ts"
  "base|wasm|-p redextape-llvm --lib --features ts"
  # `redextape-lsp-wasm` is a `cdylib` the browser loads, so "does it build for wasm32" is a
  # different question from the one the `--workspace` rows above answer, which build natively.
  #
  # IT IS NOT CEREMONY, AND THE REASON IS THIS CRATE'S DEPENDENCY GRAPH RATHER THAN ITS CODE. It
  # pulls in `redextape-lsp`, which carries `lsp-server` in `[dependencies]` for `main.rs`'s sake —
  # a transport crate with threads and channels that no browser build has any use for. It happens to
  # compile for wasm32 today, so this row is not what stops it being linked in; what this row stops
  # is the NEXT dependency added to either crate that does not.
  "base|wasm|-p redextape-lsp-wasm --lib"
  "base|build|-p redextape-native --no-default-features"
  "base|clippy|-p redextape-native --no-default-features --all-targets"
  "base|test|-p redextape-native --no-default-features"
  # `clif` alone builds CLIF with no ISA and no `Module`, for the browser, so it must build for wasm32.
  "base|clippy|-p redextape-native --no-default-features --features clif --all-targets"
  "base|test|-p redextape-native --no-default-features --features clif"
  "base|wasm|-p redextape-native --lib --no-default-features --features clif"
  # `ll` alone writes LLVM's text with neither Cranelift nor LLVM linked in, for the browser, so it must
  # build for wasm32 as `clif` alone does.
  "base|clippy|-p redextape-native --no-default-features --features ll --all-targets"
  "base|test|-p redextape-native --no-default-features --features ll"
  "base|wasm|-p redextape-native --lib --no-default-features --features ll"
  # The pair the llvm stepper is built from: `step` answers the runtime calls its steps make.
  "base|clippy|-p redextape-native --no-default-features --features ll,step --all-targets"
  "base|test|-p redextape-native --no-default-features --features ll,step"
  "base|wasm|-p redextape-native-rt --lib"
  # The runtime as the browser builds link it, without `link-names`, which `--workspace` turns on.
  "base|clippy|-p redextape-native-rt --no-default-features --all-targets"
  "base|rtsymbols|"
  "base|wasm|-p redextape-clif --lib"
  "base|wasm|-p redextape-clif-wasm --lib"
  "base|wasm|-p redextape-mc-wasm --lib"
  "base|wasm|-p redextape-mc-wasm --lib --no-default-features --features arm64"
  "base|wasm|-p redextape-llvm-wasm --lib"
  "llvm|probe|"
  "llvm|clippy|-p redextape-native --features llvm --all-targets"
  "llvm|test|-p redextape-native --features llvm"
  "llvm|clippy|-p redextape-native --no-default-features --features llvm --all-targets"
  "llvm|test|-p redextape-native --no-default-features --features llvm"
  # With both, the text `ll` writes must be LLVM's print of the module inkwell builds, and LLVM must parse
  # it back into a module that prints the same.
  "llvm|clippy|-p redextape-native --no-default-features --features llvm,ll --all-targets"
  "llvm|test|-p redextape-native --no-default-features --features llvm,ll"
  # The llvm view's stepper, held to LLVM's own JIT.
  "llvm|clippy|-p redextape-llvm --features llvm-jit --all-targets"
  "llvm|test|-p redextape-llvm --features llvm-jit"
  # `run --codegen llvm`, and the same transcripts as the default build, which `llvm` must not change.
  "llvm|clippy|-p redextape-cli --features llvm --all-targets"
  "llvm|test|-p redextape-cli --features llvm"
  # The browser tier is one leg, and the probe leads it for the same reason `llvm|probe|` leads the
  # LLVM tier: a missing browser should fail in seconds, not after wasm-pack has built a module.
  "browser|browserprobe|"
  "browser|browser|crates/redextape-wasm"
)

# A row tagged with a tier no mode selects would vanish from every run while still LOOKING covered.
# Empty tiers are the same defect one step earlier: --llvm-only that runs nothing still exits 0.
#
# A row tagged with a kind do_leg does not dispatch on passes --list and lets whichever mode does
# NOT include that row finish green; the typo only fails when the other mode reaches the row, after
# everything before it has already run. Validated against the same set do_leg dispatches on.
check_legs() {
  local row tier kind n_base=0 n_llvm=0 n_browser=0
  for row in "${LEGS[@]}"; do
    tier="${row%%|*}"; kind="${row#*|}"; kind="${kind%%|*}"
    case "$tier" in
      both) ;;
      base) n_base=$((n_base + 1)) ;;
      llvm) n_llvm=$((n_llvm + 1)) ;;
      browser) n_browser=$((n_browser + 1)) ;;
      *) echo "error: leg tagged with unknown tier '$tier': $row" >&2; exit 1 ;;
    esac
    case "$kind" in
      fmt|clippy|build|test|probe|wasmprobe|wasm|browserprobe|browser|grammar|grammarwasm|rtsymbols) ;;
      *) echo "error: leg tagged with unknown kind '$kind': $row" >&2; exit 1 ;;
    esac
  done
  [ "$n_base" -gt 0 ] || { echo "error: no base-tier legs — --no-llvm would cover nothing" >&2; exit 1; }
  [ "$n_llvm" -gt 0 ] || { echo "error: no llvm-tier legs — --llvm-only would cover nothing" >&2; exit 1; }
  [ "$n_browser" -gt 0 ] || { echo "error: no browser-tier legs — --browser-only would cover nothing" >&2; exit 1; }
}
check_legs

selects() {
  case "$1" in
    both)    return 0 ;;
    base)    [ "$want_base" -eq 1 ] ;;
    llvm)    [ "$want_llvm" -eq 1 ] ;;
    browser) [ "$want_browser" -eq 1 ] ;;
    *)       echo "error: leg tagged with unknown tier '$1'" >&2; exit 1 ;;
  esac
}

if [ "$list_only" -eq 1 ]; then
  for row in "${LEGS[@]}"; do
    tier="${row%%|*}"; rest="${row#*|}"; kind="${rest%%|*}"; argstr="${rest#*|}"
    selects "$tier" || continue
    printf '%s\t%s\t%s\n' "$tier" "$kind" "$argstr"
  done
  exit 0
fi

# THE RUNNER IS cargo-nextest, not `cargo test`. `cargo test` runs the test binaries ONE AT A TIME and
# shares threads only WITHIN a binary; nextest schedules every test from every binary in one parallel pool.
#
# A hard failure, not a fallback to `cargo test`. A gate that silently runs a different runner
# depending on what happens to be installed is a gate whose behaviour nobody can predict — and the
# fallback would be the SLOW path, so the machine least likely to notice is the one that needed the
# speed most.
#
# DEMANDED ONLY WHEN A `test` LEG IS ACTUALLY SELECTED, which matters for `--browser-only`: its two
# legs run `wasm-pack`, never `cargo nextest`. An unconditional guard would refuse a browser run on a
# machine that has Chrome and wasm-pack but no nextest — a precondition demanded for work the run does
# not do, which is the same defect as `ensure_browser`'s Chrome-name problem wearing different clothes.
# `--llvm-only` still needs it and still gets it: that tier has `test` rows.
needs_nextest=0
for row in "${LEGS[@]}"; do
  tier="${row%%|*}"; rest="${row#*|}"; kind="${rest%%|*}"
  if selects "$tier" && [ "$kind" = test ]; then needs_nextest=1; break; fi
done
if [ "$needs_nextest" -eq 1 ] && ! cargo nextest --version >/dev/null 2>&1; then
  echo "error: cargo-nextest not found (the test runner this gate uses)." >&2
  echo "  install: cargo install cargo-nextest --locked   # or: brew install cargo-nextest" >&2
  echo "  scripts/setup-dev.sh installs it too." >&2
  exit 1
fi

# NEXTEST DOES NOT RUN DOCTESTS. `cargo test` runs them as a side effect, so nextest alone silently
# drops them — a gate covering less than its name claims. Every `test` leg therefore pairs nextest
# with an explicit `cargo test --doc` AT THE SAME FEATURE FLAGS, but for a leg of one package with no
# library: only a library has doctests, and `cargo test --doc` fails without one. Keep the pairing if a
# leg is ever added.
test_cfg() {
  run cargo nextest run "$@"
  if [ "$1" = -p ] && [ ! -e "crates/$2/src/lib.rs" ]; then return 0; fi
  run cargo test "$@" --doc
}

# The wasm32 target is what makes `redextape-core`'s WASM-cleanliness a CHECK rather than a claim.
#
# A HARD FAILURE, not a skip. A rule of "keep [dependencies] empty" would be checkable in one line but is a
# PROXY: it is sufficient for WASM-clean and not necessary (serde compiles to wasm32; a proc-macro
# dependency cannot break a wasm32 build at all). Only building for wasm32 checks the real property, and a
# gate that silently skips when the target is missing would leave it unchecked.
#
# TWO FAILURE MODES, not one. `rustup target list --installed 2>/dev/null` swallows stderr, so a
# missing or broken `rustup` would report exactly the same "target is not installed" message as a
# present rustup missing the target — and point at `rustup target add`, a command that does not exist
# on a box without rustup. Distro-packaged Rust without rustup is a real configuration, so rustup's
# presence is checked first and reported honestly before the target is checked at all.
#
# CALLED FROM `base|wasmprobe|` AND AGAIN FROM EVERY `wasm` ROW, and the redundancy is the cheaper mistake.
# NO COUNT IS GIVEN, deliberately: a count of the `wasm` rows here would go stale. `base|wasmprobe|` runs it
# FIRST in its tier so a missing target fails in seconds rather than after the workspace clippy and test
# legs have already run — the same reason `llvm|probe|` leads the LLVM tier. Each `wasm` row then calls it
# again so every leg is correct on its own: a future edit that drops or reorders the probe row degrades the
# error message, where removing this call would let a leg run without its precondition and fail inside cargo
# instead. It is a `grep` against a list rustup already has in memory, so repeating it per row costs nothing
# worth saving. `ensure_llvm_prefix` is NOT called this way for a different reason: its own guard
# (`if [ -z "${LLVM_SYS_231_PREFIX:-}" ]`) memoizes the probe, so the exported variable persists for the
# rest of the process and a repeat call would add nothing but a duplicate log line. One call suffices — that
# is why one row calls it, not that a second call would cost something.
ensure_wasm_target() {
  if ! command -v rustup >/dev/null 2>&1; then
    echo "error: rustup not found, so this gate cannot check the wasm32 build." >&2
    echo "  this project's toolchain is managed by rustup (rust-toolchain.toml); install it from https://rustup.rs" >&2
    exit 1
  fi
  if ! rustup target list --installed | grep -qx wasm32-unknown-unknown; then
    echo "error: the wasm32-unknown-unknown target is not installed (this gate checks against it)." >&2
    echo "  install: rustup target add wasm32-unknown-unknown" >&2
    echo "  scripts/setup-dev.sh installs it too." >&2
    exit 1
  fi
}

# llvm-sys locates LLVM via a version-specific variable. Honor an existing setting; otherwise probe
# the usual locations. If broadening the supported LLVM range later, derive the variable NAME from
# the selected inkwell feature rather than hardcoding 231.
#
# `/usr` is in the list because that is where most Linux distributions put LLVM (Arch, Fedora, and
# openSUSE all ship `/usr/bin/llvm-config`); without it this gate could not run its LLVM configs on
# those systems at all, and would report "no LLVM 23 found" on a machine with LLVM 23 installed.
#
# THE VERSION CHECK IS THE POINT, not decoration. Three of the four entries are UNVERSIONED
# (`/opt/homebrew/opt/llvm`, `/usr/local/opt/llvm`, `/usr`) — only `/usr/lib/llvm-23` names 23 in the
# path. Accepting an unversioned prefix on the strength of `llvm-config` merely EXISTING is how a box
# with, say, LLVM 18 at `/usr` gets handed to llvm-sys as if it were 23: the failure then surfaces as
# an llvm-sys build error naming a version nobody asked for, far from the line that chose it. Probing
# for the right LLVM and probing for any LLVM are different questions, and this asks the first.
ensure_llvm_prefix() {
  local llvm_probe_paths="/opt/homebrew/opt/llvm /usr/lib/llvm-23 /usr/local/opt/llvm /usr"
  # An explicit LLVM_SYS_231_PREFIX is deliberately NOT version-checked: setting it is a statement of
  # intent, and a wrong one already fails loudly in llvm-sys. The guard below is for the GUESS.
  if [ -z "${LLVM_SYS_231_PREFIX:-}" ]; then
    local p
    for p in $llvm_probe_paths; do
      [ -x "$p/bin/llvm-config" ] || continue
      [ "$("$p/bin/llvm-config" --version 2>/dev/null | cut -d. -f1)" = 23 ] || continue
      export LLVM_SYS_231_PREFIX="$p"; break
    done
  fi
  if [ -z "${LLVM_SYS_231_PREFIX:-}" ]; then
    echo "error: no LLVM 23 found; set LLVM_SYS_231_PREFIX or pass --no-llvm" >&2
    echo "  probed (needs bin/llvm-config reporting major version 23): $llvm_probe_paths" >&2
    exit 1
  fi
  echo "==> using LLVM at $LLVM_SYS_231_PREFIX"
}

# `tree-sitter generate` loads each `grammar.js` with node, or with the runtime `TREE_SITTER_JS_RUNTIME`
# names. Checked up front because without one the CLI fails in the first grammar with "Failed to run `node`",
# which does not say that this leg needs it, and `scripts/setup-dev.sh` installs no JavaScript runtime.
ensure_js_runtime() {
  local runtime="${TREE_SITTER_JS_RUNTIME:-node}"
  command -v "$runtime" >/dev/null 2>&1 && return 0
  echo "error: $runtime not found; the grammar leg's 'tree-sitter generate' loads each grammar.js with it." >&2
  echo "  install Node.js so that node is on \$PATH, or name another runtime in TREE_SITTER_JS_RUNTIME" >&2
  exit 1
}

# The tree-sitter CLI, which regenerates the committed parsers. PINNED to v0.25.10 — NOT the newest
# NUMBERED release, and NOT the version a locally installed CLI built off `master` may report. See
# scripts/install-treesitter-ci.sh for why the pin sits below the newest release: 0.26+'s prebuilt
# Linux asset needs GLIBC_2.39, which the CI runner does not have, and building 0.26 from source needs
# `libclang`, which the runner also does not have. The grammars are generated at language ABI 15,
# which the released CLI reaches only with `grammars/tree-sitter-redextape/tree-sitter.json` present
# (see that file, and docs/superpowers/specs/2026-08-20-tree-sitter-grammars-design.md §8.1), and
# `redextape-grammar-check` asserts that ABI on load, so a mismatched CLI produces a diff here AND a
# failing test there.
#
# THE PINNED BINARY IS PREFERRED OVER `$PATH`, not merely probed alongside it, and the order below is
# load-bearing rather than cosmetic. This developer's machine keeps Arch's `tree-sitter-cli-git` — a
# build off `master`, well past v0.25.10 — at /usr/sbin, which `command -v tree-sitter` finds
# once it is on `$PATH`. Regenerating with that build is CORRECT work that nonetheless emits
# generated files that differ from the committed ones (design doc §8.1), so probing `$PATH`
# before the pinned install would redden the very leg meant to catch a STALE parser, on
# exactly the machine most likely to be regenerating one. Probe order: an explicit override, then the
# repo-local install `scripts/setup-dev.sh` places (via `scripts/install-treesitter-ci.sh .tools`),
# then `$HOME/.cargo/bin` — where CI installs it (`scripts/install-treesitter-ci.sh` defaults there,
# matching scripts/install-nextest-ci.sh), then `$PATH`, then `/usr/local/bin` and `/usr/sbin`.
ensure_treesitter() {
  local c
  if [ -z "${TREE_SITTER:-}" ]; then
    # Resolved to an ABSOLUTE path here, not just found: `check_grammars` runs `"$TREE_SITTER"
    # generate` from inside `( cd "$g" && ... )`, so a relative `.tools/tree-sitter` would stop
    # resolving the moment that subshell changes directory.
    for c in .tools/tree-sitter "$HOME/.cargo/bin/tree-sitter"; do
      if [ -x "$c" ]; then TREE_SITTER="$(cd "$(dirname "$c")" && pwd)/$(basename "$c")"; break; fi
    done
  fi
  if [ -z "${TREE_SITTER:-}" ] && command -v tree-sitter >/dev/null 2>&1; then
    TREE_SITTER="$(command -v tree-sitter)"
  fi
  if [ -z "${TREE_SITTER:-}" ]; then
    for c in /usr/local/bin/tree-sitter /usr/sbin/tree-sitter; do
      if [ -x "$c" ]; then TREE_SITTER="$c"; break; fi
    done
  fi
  if [ -z "${TREE_SITTER:-}" ]; then
    echo "error: tree-sitter CLI not found, so the grammars cannot be checked against their source." >&2
    echo "  install the pinned build: scripts/install-treesitter-ci.sh .tools" >&2
    echo "  (scripts/setup-dev.sh does this for you on a fresh clone)" >&2
    echo "  set it explicitly: TREE_SITTER=/path/to/tree-sitter scripts/check-all.sh" >&2
    exit 1
  fi
  # A DIFF IN GENERATED C IS A TERRIBLE WAY TO LEARN YOUR CLI IS THE WRONG BUILD. This asserts the
  # version up front instead, so the failure names the mismatch rather than presenting as a spurious
  # `check_grammars` diff in the generated files.
  #
  # THE CAPTURE ITSELF MUST NOT BE ALLOWED TO KILL THE SCRIPT UNDER `set -e`/`pipefail`. A binary that
  # exists, is executable-bit-set, and still cannot run — the wrong OS/architecture, a corrupt partial
  # install — makes `"$TREE_SITTER" --version` exit 126 ("cannot execute binary file"), and under
  # `pipefail` a plain `version="$("$TREE_SITTER" --version | awk ...)"` propagates that 126 straight
  # through `set -e`: the script dies on THIS line, with the kernel's own error text, before the
  # actionable message below ever prints. `raw=... && rc=0 || rc=$?` is the standard shape that keeps
  # a failing command substitution from being the last thing in its statement, which is what `set -e`
  # exempts from aborting — see bash's documented `&&`/`||` list exemption.
  local raw rc version
  raw="$("$TREE_SITTER" --version 2>&1)" && rc=0 || rc=$?
  if [ "$rc" -ne 0 ]; then
    echo "error: tree-sitter at $TREE_SITTER did not run (exit $rc): $raw" >&2
    echo "  a binary that exists but will not execute is usually the wrong OS/architecture build, or" >&2
    echo "  a partial install left behind by an interrupted download." >&2
    echo "  reinstall the pinned build: scripts/install-treesitter-ci.sh .tools" >&2
    echo "  set it explicitly: TREE_SITTER=/path/to/tree-sitter scripts/check-all.sh" >&2
    exit 1
  fi
  version="$(echo "$raw" | awk '{print $2}')"
  if [ "$version" != "0.25.10" ]; then
    echo "error: tree-sitter at $TREE_SITTER reports $version, not the pinned 0.25.10." >&2
    echo "  a different build (e.g. Arch's tree-sitter-cli-git off master) regenerates files that differ" >&2
    echo "  from the committed ones and reddens this leg for no real reason — see" >&2
    echo "  docs/superpowers/specs/2026-08-20-tree-sitter-grammars-design.md §8.1." >&2
    echo "  install the pinned build: scripts/install-treesitter-ci.sh .tools" >&2
    echo "  set it explicitly: TREE_SITTER=/path/to/tree-sitter scripts/check-all.sh" >&2
    exit 1
  fi
  export TREE_SITTER
  echo "==> using tree-sitter $version at $TREE_SITTER"
}

# The browser leg runs `wasm-pack test --headless --chrome`, which needs two things this gate cannot
# assume: wasm-pack, and a Chrome that wasm-pack can find.
#
# A HARD FAILURE, not a skip — the same rule `ensure_wasm_target` follows, and for a sharper reason
# here. A browser leg that silently skips when Chrome is absent would report green on exactly the
# machines where it covered nothing, and the boundary it guards (`#[wasm_bindgen]`'s generated glue,
# `serde-wasm-bindgen`'s marshalling) is invisible to every other leg in this file. `--no-browser`
# is how a machine without Chrome asks to skip it, and asking is the point: the flag leaves a record
# in the invocation, an auto-skip leaves none.
#
# CHROME IS PROBED BY PATH BECAUSE THE NAME IS THE ACTUAL PROBLEM. wasm-pack looks for `google-chrome` (or
# `$CHROME_PATH`); the Debian and Arch packages both install the binary as `google-chrome-stable`, so a
# machine with Chrome fully installed reports it as missing. Setting CHROME_PATH from the first binary that
# actually exists is the fix, and doing it here rather than in a README is what stops the next person
# rediscovering it.
#
# CHROMEDRIVER IS MATCHED TO CHROME BY `ensure_chromedriver` BELOW: wasm-pack does not download a matching
# chromedriver, it downloads the LATEST one, which is the same thing only while the machine's Chrome is also
# the latest. When they differ the failure is unusually hard to read: chromedriver starts, announces
# success, and the run dies with `http status: 404` and `driver status: signal: 9 (SIGKILL)`. See that
# function for why the major version is enough.
#
# `crates/redextape-wasm/webdriver.json` CARRIES THE TWO FLAGS THIS LEG NEEDS IN A CONTAINER, and it
# lives there because that is where wasm-bindgen-test looks (crate root, `goog:chromeOptions.args`).
# `--no-sandbox` because CI containers run as root and Chrome refuses to sandbox as root;
# `--disable-dev-shm-usage` because a container's default /dev/shm is too small and Chrome crashes
# partway through instead of failing at startup. Both are no-ops for correctness locally, which is
# why one file serves both. `headless` is NOT in that list: wasm-bindgen-test enables it by default,
# and `--headless` on the wasm-pack command line is the separate switch that keeps it on.
ensure_browser() {
  if ! command -v wasm-pack >/dev/null 2>&1; then
    echo "error: wasm-pack not found (the browser leg drives the wasm boundary through it)." >&2
    echo "  install: cargo install wasm-pack --locked" >&2
    echo "  or skip this tier: scripts/check-all.sh --no-browser" >&2
    exit 1
  fi
  ensure_wasm_target
  if [ -z "${CHROME_PATH:-}" ] && ! command -v google-chrome >/dev/null 2>&1; then
    local c
    for c in /usr/bin/google-chrome-stable /opt/google/chrome/google-chrome \
             /usr/bin/chromium /usr/bin/chromium-browser \
             "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"; do
      if [ -x "$c" ]; then export CHROME_PATH="$c"; break; fi
    done
  fi
  if [ -z "${CHROME_PATH:-}" ] && ! command -v google-chrome >/dev/null 2>&1; then
    echo "error: no Chrome found, so the browser leg cannot run." >&2
    echo "  wasm-pack looks for \`google-chrome\` or \$CHROME_PATH; the common packages install the" >&2
    echo "  binary as \`google-chrome-stable\`, which is why this gate probes by path as well." >&2
    echo "  set it explicitly: CHROME_PATH=/path/to/chrome scripts/check-all.sh" >&2
    echo "  or skip this tier:  scripts/check-all.sh --no-browser" >&2
    exit 1
  fi
  if [ -n "${CHROME_PATH:-}" ]; then echo "==> using Chrome at $CHROME_PATH"; fi
  ensure_chromedriver
}

# A chromedriver whose MAJOR VERSION MATCHES THE INSTALLED CHROME, placed on `$PATH` so wasm-pack
# uses it instead of fetching its own.
#
# THIS EXISTS BECAUSE WASM-PACK DOWNLOADS THE LATEST chromedriver, NOT A MATCHING ONE. The two agree only
# while the machine's Chrome is also the latest, which is a coincidence that expires on every Chrome
# release. The failure does not say "version mismatch"; chromedriver starts fine, reports
# `ChromeDriver was started successfully`, and then the runner gets `http status: 404` and reports
# `driver status: signal: 9 (SIGKILL)`, which reads like a crash or an OOM. Major-matching is enough:
# driver 151.0.7922.138 runs green against Chrome 151.0.7922.137.
#
# ON `$PATH` RATHER THAN VIA `--chromedriver`, because `$PATH` is the hook wasm-pack documents for
# exactly this ("if the chromedriver WebDriver client is not on the `$PATH`, and not specified with
# `--chromedriver`, then wasm-pack will download a local copy"). Taking the `$PATH` branch means the
# `wasm-pack test` invocation in `do_leg` needs no argument and cannot drift out of step with this.
#
# AN ALREADY-MATCHING DRIVER IS LEFT ALONE, so a machine that manages its own chromedriver — a distro
# package, a pinned CI image — is not second-guessed and nothing is downloaded.
ensure_chromedriver() {
  local chrome="${CHROME_PATH:-google-chrome}" major have cache url
  major="$("$chrome" --version 2>/dev/null | grep -oE '[0-9]+' | head -1 || true)"
  if [ -z "$major" ]; then
    echo "warning: could not read Chrome's version, so chromedriver cannot be matched to it." >&2
    echo "  letting wasm-pack choose; if it fetches a different major you will see a 404 and a SIGKILL." >&2
    return 0
  fi

  if command -v chromedriver >/dev/null 2>&1; then
    have="$(chromedriver --version 2>/dev/null | grep -oE '[0-9]+' | head -1 || true)"
    if [ "$have" = "$major" ]; then
      echo "==> chromedriver $have already matches Chrome $major"
      return 0
    fi
  fi

  cache="${XDG_CACHE_HOME:-$HOME/.cache}/redextape/chromedriver-$major"
  if [ ! -x "$cache/chromedriver" ]; then
    if ! command -v unzip >/dev/null 2>&1; then
      echo "error: unzip not found, and Chrome for Testing ships chromedriver only as a .zip." >&2
      echo "  install unzip, or put a chromedriver for Chrome $major on \$PATH yourself." >&2
      echo "  or skip this tier: scripts/check-all.sh --no-browser" >&2
      exit 1
    fi
    # ONE ENDPOINT, KEYED BY MILESTONE, so this asks the question it actually has ("a driver for Chrome
    # $major") rather than "the newest driver", which need not match it. `latest-patch` within the
    # milestone is fine: the major version is what must match (above).
    url="$(curl -fsSL --retry 3 --retry-delay 2 --retry-all-errors https://googlechromelabs.github.io/chrome-for-testing/latest-versions-per-milestone-with-downloads.json 2>/dev/null \
      | tr ',' '\n' | grep -F "/$major." | grep -F 'chromedriver-linux64.zip' | grep -oE 'https://[^"]+' | head -1 || true)"
    if [ -z "$url" ]; then
      echo "error: no chromedriver published for Chrome $major." >&2
      echo "  Chrome for Testing lists drivers per milestone; $major is not among them." >&2
      echo "  put one on \$PATH yourself, or skip this tier: scripts/check-all.sh --no-browser" >&2
      exit 1
    fi
    echo "==> fetching chromedriver for Chrome $major"
    mkdir -p "$cache"
    curl -fsSL --retry 3 --retry-delay 2 --retry-all-errors -o "$cache/cd.zip" "$url"
    unzip -qo "$cache/cd.zip" -d "$cache"
    # The archive nests the binary one directory down; move it up so `$PATH` needs one entry.
    find "$cache" -name chromedriver -type f -exec mv -f {} "$cache/chromedriver" \; 2>/dev/null || true
    chmod +x "$cache/chromedriver"
    rm -f "$cache/cd.zip"
  fi
  export PATH="$cache:$PATH"
  echo "==> using chromedriver $("$cache/chromedriver" --version 2>&1 | grep -oE '[0-9.]+' | head -1) for Chrome $major"
}

check_grammars() {
  local g status=0 untracked
  # SELECTED BY `tree-sitter.json`, NOT BY BEING A DIRECTORY: `grammars/shared/` holds prose and no
  # `grammar.js`, and a loop over every `grammars/*/` directory dies on it with `Failed to load grammar.js
  # -- No such file or directory`. The glob below names `tree-sitter.json`, so it selects only grammars; a
  # glob, since BSD `find` has no printf action. `scripts/check-doc-figures.sh`'s `grammar_count` keys on the
  # same file. A directory under `grammars/` is a grammar when it says so, which is also what makes
  # `tree-sitter.json` load-bearing everywhere else: without it the CLI silently generates the wrong ABI.
  for g in $(for f in grammars/*/tree-sitter.json; do
    [ -e "$f" ] || continue
    printf '%s/\n' "${f%/*}"
  done | sort); do
    echo "==> regenerating and testing ${g}"
    # SAME SUBSHELL AS THE REGENERATE STEP, and `test` runs only if `generate` succeeded — a stale or broken
    # `parser.c` is not a corpus the tests below should even attempt to read. Neither command is guarded by an
    # `if`/`&&`/`||` at the STATEMENT level that reaches this function's caller, so a failure here is traced
    # the same way `generate`'s already was: `set -e` (in effect for this whole script) kills the run on the
    # spot, with the tree-sitter CLI's own output as the last thing printed. This is "layer 1" of the testing
    # story the design and the grammar README both describe, and the design's own disclosed gap — that the
    # differential checks captured spans, never tree SHAPE — names this corpus as the thing that covers it. A
    # gate that regenerates but never runs it would leave that disclosed gap enforced nowhere: a tree-shape
    # regression regenerates clean (parser.c still matches grammar.js) and only the corpus notices.
    ( cd "$g" && "$TREE_SITTER" generate && "$TREE_SITTER" test )
  done
  # TWO SEPARATE CHECKS, not one, because they catch DIFFERENT failures needing DIFFERENT responses from the
  # reader. `git diff --exit-code` sees only TRACKED modifications — a regenerated file that was never
  # `git add`ed reports clean, since diff has nothing to compare it against. So ANY grammar added later
  # whose `src/` was never staged would regenerate green FOREVER, silently, which is exactly the gap this
  # leg exists to close. `git ls-files --others --exclude-standard` is what actually lists it. Restricted to
  # `grammars/` so an unrelated dirty or untracked file elsewhere in the tree does not fail this leg.
  if ! git diff --quiet --exit-code -- grammars/; then
    echo "error: the committed generated parsers differ from what grammar.js produces." >&2
    # NOT "run tree-sitter generate" — this leg already did, above, and the diff below is that
    # regenerated output sitting in the working tree right now. Telling the reader to do again what
    # already happened is the wrong instruction; the right one is to look at what is already there.
    echo "  a grammar.js was edited without regenerating. this leg already regenerated src/ for you —" >&2
    echo "  the diff below IS that output. review it, then:" >&2
    echo "    git add grammars/ && git commit" >&2
    git --no-pager diff --stat -- grammars/ >&2
    status=1
  fi
  # `--exclude-standard` HONOURS .gitignore, WHICH IS THIS CHECK'S OWN BLIND SPOT. No grammar
  # directory carries a .gitignore, and no pattern in the top-level one matches a file that
  # `tree-sitter generate` writes, so the check is sound as written — but some tree-sitter project
  # templates DO ship one, and a generated file it happened to match would become invisible here. That
  # is the same defect this arm exists to close, one level up. If a grammar ever gains a .gitignore,
  # re-check what this can still see.
  untracked="$(git ls-files --others --exclude-standard -- grammars/)"
  if [ -n "$untracked" ]; then
    echo "error: regenerating left untracked file(s) under grammars/ — a DIFFERENT problem from a" >&2
    echo "  stale parser.c above. git diff cannot see a file that was never \`git add\`ed, so a new" >&2
    echo "  grammar (or a new generated output) whose src/ was never staged would regenerate green" >&2
    echo "  forever. \`git add\` the file(s) below, then commit them:" >&2
    echo "$untracked" | sed 's/^/    /' >&2
    status=1
  fi
  return "$status"
}

do_leg() {
  local kind="$1"; shift
  case "$kind" in
    fmt)    run cargo fmt --all --check ;;
    clippy) run cargo clippy "$@" -- -D warnings ;;
    build)  run cargo build "$@" ;;
    test)   test_cfg "$@" ;;
    probe)  ensure_llvm_prefix ;;
    wasmprobe) ensure_wasm_target ;;
    # Parameterized on cargo args, not a second kind: a `wasm` row is `cargo check --target
    # wasm32-unknown-unknown` plus whatever the row supplies, so `--features serde` builds exactly the
    # wasm32+serde configuration `Cargo.toml`'s `serde` dependency comment cites — a config a
    # default-features-only wasm leg would never build.
    #
    # EACH ROW NAMES ITS OWN PACKAGE, which costs one repeated fragment per row and buys a leg per crate. A
    # hardcoded `-p redextape-core --lib` cannot express a second crate: appending `-p redextape-wasm` to
    # that would check both packages in one invocation and report them as one leg, so a crate whose ONLY
    # real target is wasm32 would fail under the other crate's name.
    wasm)   ensure_wasm_target; run cargo check --target wasm32-unknown-unknown "$@" ;;
    # NOT a `cargo` leg. Regenerates each grammar and fails if the committed output differs, because
    # `src/parser.c` is a build artifact checked into git and nothing else can tell whether it was
    # built from the `grammar.js` beside it.
    grammar) ensure_treesitter; ensure_js_runtime; check_grammars ;;
    # NOT a `cargo` leg, and unlike `grammar)` above it needs no tree-sitter CLI: it hashes each
    # grammar's `parser.c` and `.wasm` and compares them to a manifest. Cheap enough to sit beside the
    # other grammar leg at the top of the tier.
    grammarwasm) run scripts/check-grammar-wasm.sh --self-test && run scripts/check-grammar-wasm.sh ;;
    # NOT a `cargo` leg of its own: the script builds the runtime twice, each in a scratch target directory,
    # and reads which bare `rt_*` names each staticlib defines.
    rtsymbols) run scripts/check-native-rt-symbols.sh --self-test && run scripts/check-native-rt-symbols.sh ;;
    browserprobe) ensure_browser ;;
    # NOT a `cargo` leg, and the only `LEGS` row whose arguments are not cargo's: `wasm-pack test` takes
    # a crate DIRECTORY, so the row supplies `crates/redextape-wasm` rather than a `-p` flag.
    # `--headless` keeps it CI-shaped; `--chrome` picks the engine the boundary was measured
    # against — Firefox and Safari would be different measurements, not the same one twice.
    browser) ensure_browser; run wasm-pack test --headless --chrome "$@" ;;
    *)      echo "error: unknown leg kind: $kind" >&2; exit 1 ;;
  esac
}

for row in "${LEGS[@]}"; do
  tier="${row%%|*}"; rest="${row#*|}"; kind="${rest%%|*}"; argstr="${rest#*|}"
  selects "$tier" || continue
  read -r -a leg_args <<< "$argstr"
  # Guarded expansion: with `set -u`, "${leg_args[@]}" on an empty array aborts as an unbound
  # variable on bash < 4.4 (bash's changelog). The LLVM probe's /opt/homebrew/opt/llvm entry above
  # suggests a macOS/Homebrew, bash-3.2-vintage target; whether this script actually runs under bash
  # that old is untested.
  do_leg "$kind" ${leg_args[@]+"${leg_args[@]}"}
done

# NAMES WHAT WAS SKIPPED, NOT JUST WHAT PASSED. A partial run that signs off with an unqualified
# "green" is how a tier gets dropped from CI and nobody notices for weeks — the same defect the union
# invariant exists to make structurally impossible.
echo
skipped=""
[ "$want_base" -eq 1 ]    || skipped="$skipped base"
[ "$want_llvm" -eq 1 ]    || skipped="$skipped LLVM"
[ "$want_browser" -eq 1 ] || skipped="$skipped browser"
if [ -z "$skipped" ]; then
  echo "all configs green — base, LLVM and browser"
else
  echo "green, but PARTIAL — these tiers were SKIPPED:$skipped. This is NOT a full gate on its own."
fi
