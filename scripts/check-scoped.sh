#!/usr/bin/env bash
# Scope a check to what a diff range actually touched.
#
#   scripts/check-scoped.sh main..HEAD
#   scripts/check-scoped.sh "$BEFORE..$SHA"
#   scripts/check-scoped.sh --list-unread-web   # the web/ files no Rust test reads, NUL-delimited, for CI
#
# THIS IS NOT THE MERGE GATE. scripts/check-all.sh is. This is the check to run before a push, so one that
# only touched a test does not pay for the whole feature matrix, and CI runs it on DRAFT pull requests only
# (.forgejo/workflows/ci.yml, the `rust-scoped` job; `rust` calls only `--list-unread-web`). Once a PR is
# out of draft, every push runs the full-tier jobs. See docs/superpowers/specs/2026-08-04-ci-scope-filters-design.md §4.2.
#
# WHY THIS IS NOT A PATH FILTER IN ci.yml: on a `pull_request` event, Actions evaluates `paths`
# against the whole base...head diff, so a branch whose first commit touched a src file runs
# everything for every later test-only push. Scoping on the PUSH increment is what would help, and
# that is only sound for a check nobody merges on.
#
# BUT CI CANNOT GIVE THIS SCRIPT A PUSH INCREMENT: `github.event.before` is EMPTY on Forgejo's
# synchronize event, and `base.sha` is the target's tip when the event fired, not the head before
# the push. So the `rust-scoped` job always passes an unresolvable range and this script always
# takes the whole-branch fallback below. Run it by hand with a real range (`main..HEAD`, or any two
# resolvable commits) and the narrow paths do work — they are exercised by the local case, not the
# CI one. See the `rust-scoped` job's header for what that leaves the job buying.
#
# THE DEFAULT IS ALWAYS TO RUN MORE. A path this script has not been taught escalates to
# `check-all.sh --no-llvm --no-browser`; it never becomes a skip. Permissive scoping — skipping
# instead of escalating — is how a gate ends up covering less than its name claims.
#
# WHY binary() AND NOT rdeps() FOR TESTS: Cargo test and example targets are LEAVES — nothing in the
# build graph depends on them — so a change confined to them can alter another target's result only if
# that target reads or includes the file, and the loop below adds those. The `ts_bindings` tests, which
# scan their whole crate, are left to CI: their feature is off in the build this script tests.
# rdeps() is the crate-graph answer and it buys almost nothing here: redextape-core is the
# crate nearly every other workspace crate builds on, so rdeps(redextape-core) is nearly the
# whole workspace.
#
# A DELETED TEST FILE GETS NO binary() TERM: nextest rejects a filterset that names a binary it can't find.
# Its removal still runs clippy and the tests that read it.
set -euo pipefail

run() { echo; echo "==> $*"; "$@"; }
usage() {
  echo "usage: scripts/check-scoped.sh <git-range>        # e.g. main..HEAD" >&2
  echo "       scripts/check-scoped.sh --list-unread-web" >&2
  exit 2
}

# Whether a Rust test in the base tier reads `$1`, a path under web/. The examples are test data in several
# crates, `web_examples.rs` checks `examples.ts` against them, and `redextape-lsp`'s outline test walks the
# repo for `.rxt` files.
#
# CI HOLDS THIS LIST TO THE TRUTH: the `rust` job deletes every tracked web/ file it leaves out, then runs
# that tier, so a test there that needs another one fails until the file is listed here.
rust_reads_web() {
  case "$1" in
    web/src/examples/*|web/src/examples.ts|web/*.rxt) return 0 ;;
  esac
  return 1
}

[ "$#" -eq 1 ] || usage
range="$1"

cd "$(git rev-parse --show-toplevel)"

case "$range" in
  --list-unread-web)
    git ls-files -z -- web | while IFS= read -r -d '' f; do
      rust_reads_web "$f" || printf '%s\0' "$f"
    done
    exit 0 ;;
  -*) usage ;;
esac

if ! cargo nextest --version >/dev/null 2>&1; then
  echo "error: cargo-nextest not found (the test runner this check uses)." >&2
  echo "  install: cargo install cargo-nextest --locked   # or: brew install cargo-nextest" >&2
  echo "  scripts/setup-dev.sh installs it too." >&2
  exit 1
fi

# A range whose endpoints do not both resolve describes nothing — CI always passes one (see above), and
# a force-push destroys a `before` SHA — so fall back to the branch's whole diff rather than scoping on a
# range git cannot read. Falling back means checking MORE, which is the safe direction; silently scoping
# to an unreadable range would mean checking nothing.
base="${range%%..*}"
head="${range##*..}"
# `a..` ends at HEAD, as git reads it. An empty base stays unresolvable: it is an empty `$BEFORE`.
head="${head:-HEAD}"
fell_back=0
if [ "$base" = "$range" ] \
   || ! git cat-file -e "${base}^{commit}" 2>/dev/null \
   || ! git cat-file -e "${head}^{commit}" 2>/dev/null; then
  echo "==> range '$range' does not resolve — falling back to the whole branch diff"
  base="$(git merge-base origin/main HEAD 2>/dev/null || git merge-base main HEAD)"
  head=HEAD
  fell_back=1
fi
# NOTE ON `...`: the split above reduces `a...b` to the same base/head as `a..b`, and the `git diff`
# below is then a DIRECT two-tree diff — not the merge-base diff `...` normally means. On a divergent
# `main` that shows extra files rather than missing ones, so it errs toward checking more, which is
# this script's whole disposition. CI passes a two-dot range (`${BEFORE:-none}..${SHA}`), so the
# case only arises when someone types `...` by hand on a dev box.
echo "==> scoping to ${base}..${head}"

# `--no-renames`, because a rename otherwise lists only its destination, and a file moved to docs/ or web/
# would hide that it left a crate, scripts/ or the examples. `-z`, because git quotes an unusual path otherwise.
# A diff that fails adds a path no arm below knows, which escalates.
files=()
while IFS= read -r -d '' f; do files+=("$f"); done \
  < <(git diff --name-only --no-renames -z "$base" "$head" -- || printf '(git diff failed)\0')
if [ "${#files[@]}" -eq 0 ]; then
  if [ "$fell_back" -eq 1 ] && [ "$(git rev-parse HEAD)" = "$base" ]; then
    echo "error: '$range' does not resolve, and there is no branch to check instead: HEAD is on main" >&2
    exit 1
  fi
  echo "==> no files changed — nothing to check"
  exit 0
fi
printf '    %s\n' "${files[@]}"

# Whether the changed file `$1` has a line matching `$2`. A deleted file has none.
has_line() { git --literal-pathspecs grep -qE "$2" "$head" -- "$1"; }
slow_test='#\[ignore = "slow tier'
llvm_test='^ *#!?\[cfg.*"llvm"'
browser_test='wasm_bindgen_test'

# What the change calls for that this script never runs. All of it is settled here, before a path can escalate.
need_web=0 need_package=0 need_types=0 need_llvm=0 need_browser=0 need_image=0 packaged=0
for f in "${files[@]}"; do
  case "$f" in
    web/src/examples/*) need_web=1 need_types=1 need_llvm=1 ;;
    web/*) need_web=1 need_types=1 ;;
    *.md) ;;
    crates/redextape-native/*|crates/redextape-native-rt/*|crates/redextape-llvm/*) need_llvm=1 ;;
    # The CLI's `llvm` feature and what it changes. The second `case` skips the CLI, its `cfg`s included.
    crates/redextape-cli/src/native.rs|crates/redextape-cli/tests/native.rs|crates/redextape-cli/Cargo.toml) need_llvm=1 ;;
    # The program and the operators the LLVM backend compiles.
    crates/redextape-core/src/tm/rxm.rs|crates/redextape-core/src/core.rs) need_llvm=1 ;;
    crates/redextape-wasm/*|crates/redextape-wire/*) need_browser=1 ;;
    Dockerfile|.dockerignore|deploy/nginx.conf|scripts/install-wasm-pack-ci.sh) need_image=1 ;;
  esac
  case "$f" in
    # In no wasm package. `redextape-test-support` also searches for the text below, and exports no type.
    crates/redextape-cli/*|crates/redextape-grammar-check/*|crates/redextape-test-support/*) continue ;;
    crates/redextape-native/src/codegen_snapshots.rs) continue ;;   # a test, with a row for each site example
    crates/*/src/*) packaged=1 ;;
  esac
  case "$f" in
    crates/redextape-*wasm/src/*) need_package=1 need_types=1 ;;
    # Both ends of the range, because a type that is no longer exported matters as much as a new one.
    crates/*/src/*.rs) if git --literal-pathspecs grep -q 'ts_rs::TS' "$base" "$head" -- "$f"; then need_types=1; fi ;;
    crates/*/tests/*.rs)
      if has_line "$f" "$llvm_test"; then need_llvm=1; fi
      if has_line "$f" "$browser_test"; then need_browser=1; fi ;;
  esac
done
# Vitest loads the packages, so a change to both sides needs them built from the crates as they are now.
if [ "$need_web" -eq 1 ] && [ "$packaged" -eq 1 ]; then need_package=1; fi

# Printed after every green outcome. These come from the table in docs/development.md, and a diff can't show
# every case of it.
still_to_run() {
  local todo=()
  if [ "$need_package" -eq 1 ]; then
    todo+=("in web/, first, a new build of each package the changed crates go into: pnpm run build:wasm and the like")
  fi
  if [ "$need_web" -eq 1 ]; then
    todo+=("in web/, the Vitest files that cover the change: pnpm exec vitest run --project <project> <path>")
  fi
  if [ "$need_types" -eq 1 ]; then todo+=("in web/, the types: pnpm run typecheck"); fi
  if [ "$need_llvm" -eq 1 ]; then todo+=("scripts/check-all.sh --llvm-only, which needs LLVM"); fi
  if [ "$need_browser" -eq 1 ]; then todo+=("scripts/check-all.sh --browser-only, which needs Chrome"); fi
  if [ "$need_image" -eq 1 ]; then todo+=("build the Docker image and start it"); fi
  [ "${#todo[@]}" -gt 0 ] || return 0
  echo
  echo "==> STILL TO RUN (docs/development.md, \"Run the checks\"):"
  printf '    %s\n' "${todo[@]}"
}

# Hand the whole change to the base tier and stop.
#
# --no-browser TOO, and dropping it here would be a silent escalation in cost rather than in
# coverage. This is the CHEAP draft-PR path; the browser tier needs Chrome and wasm-pack, which
# this script does not require, so selecting it would make the fail-safe fail outright on a
# machine where the narrow check was fine. `rust-browser` in CI covers that tier.
escalate() {
  echo
  echo "==> CANNOT SCOPE: '$1' is not a path this script knows how to bound."
  echo "    Escalating to the fast full tier. This is the fail-safe, not a failure."
  run ./scripts/check-all.sh --no-llvm --no-browser
  still_to_run
  echo
  echo "==> LEFT TO CI, unless named above: the slow, LLVM and browser tiers"
  exit 0
}

need_lint=0
need_rtsymbols=0
declare -a filterset=()
declare -a doc_pkgs=()
declare -a test_files=()
expect_tests=0

add_term() {
  local t
  case "$1" in rdeps*) ;; *) expect_tests=1 ;; esac
  for t in ${filterset[@]+"${filterset[@]}"}; do [ "$t" = "$1" ] && return 0; done
  filterset+=("$1")
}
# Only a library has doctests, and `cargo test --doc` fails on a package without one it can link.
add_doc_pkg() {
  local p
  git cat-file -e "${head}:crates/$1/src/lib.rs" 2>/dev/null || return 0
  ! git grep -q '^crate-type = \["cdylib"\]' "$head" -- "crates/$1/Cargo.toml" || return 0
  for p in ${doc_pkgs[@]+"${doc_pkgs[@]}"}; do [ "$p" = "$1" ] && return 0; done
  doc_pkgs+=("$1")
}

# `case` globs match `/`, so `crates/*/tests/*` also matches crates/x/src/tests/mod.rs. The crate arm below
# takes the crate's name off first and matches what is left from its start.
#
# `pkg` below is the crate's DIRECTORY name under `crates/`, used directly as its cargo package name
# for `package(=$pkg)` / `rdeps(=$pkg)`. Holds for every crate in the workspace (each
# `[package].name` in Cargo.toml matches its directory) but is not something Cargo enforces.
for f in "${files[@]}"; do
  # Tests in another target that read `$f`, on top of what the arms below choose. `redextape-lsp`'s outline
  # test walks the repo, docs/ aside, for `.rxt` files.
  case "$f" in
    docs/*) ;;
    *.rxt) need_lint=1; add_term "package(=redextape-lsp)" ;;
  esac
  # `redextape-cli`'s unit tests include a core fixture, and `redextape-wasm`'s the core tests' list of examples.
  # `three_way_oracle` holds the demo lists that other tests and examples copy, and its `stay_synced` tests compare
  # them: they run for any test or example source, so a new copy needs no edit here. nextest rejects a binary name it
  # can't find, so renaming `three_way_oracle` or `option_library` fails here until this list follows.
  case "$f" in
    crates/redextape-core/tests/fixtures/*) add_term "package(=redextape-cli)" ;;
    crates/redextape-core/tests/common/site_examples.rs) add_term "package(=redextape-wasm)" ;;
    crates/redextape-core/tests/three_way_oracle.rs) add_term "binary(=option_library)" ;;
    crates/redextape-core/tests/option_library.rs)
      add_term "binary(=option_library)"; add_term "(binary(=three_way_oracle) & test(stay_synced))" ;;
    crates/*/tests/*.rs|crates/*/examples/*.rs) add_term "(binary(=three_way_oracle) & test(stay_synced))" ;;
  esac
  # Markdown comes last: what a crate or the examples hold is test data whatever its extension.
  case "$f" in
    docs/*|LICENSE*|COPYING) ;;
    crates/*/*)
      rest="${f#crates/}"; pkg="${rest%%/*}"; rest="${rest#*/}"
      case "$rest" in
        src/*|build.rs|Cargo.toml)
          need_lint=1; add_term "rdeps(=$pkg)"; add_doc_pkg "$pkg"
          # A crate with no test and no dependent selects nothing, which is no failure.
          if git grep -q '#\[test\]' "$head" -- "crates/$pkg"; then expect_tests=1; fi
          # The runtime's staticlib and `rt_imports.rs`'s table are the two sides the rt symbol check compares.
          if [ "$pkg" = redextape-native-rt ] || [ "$f" = crates/redextape-native/src/rt_imports.rs ]; then
            need_rtsymbols=1
          fi ;;
        # A helper module (tests/common/mod.rs) is included by an unknown set of binaries in that
        # crate, so it escalates to the package. Only a direct child of tests/ IS one binary.
        tests/*/*) need_lint=1; add_term "package(=$pkg)" ;;
        tests/*.rs)
          need_lint=1
          if git cat-file -e "${head}:${f}" 2>/dev/null; then
            stem="${rest#tests/}"; add_term "binary(=${stem%.rs})"; test_files+=("$f")
          fi ;;
        tests/*) need_lint=1; add_term "package(=$pkg)" ;;
        # Nothing runs the tests in them: `clippy --workspace --all-targets` below checks that they build.
        examples/*|benches/*) need_lint=1 ;;
        *.md) ;;
        *) escalate "$f" ;;
      esac ;;
    web/*)
      # No Rust test reads the rest of web/, and CI's `web` job runs its own on a draft too.
      if rust_reads_web "$f"; then escalate "$f"; fi ;;
    *.md) ;;
    # Workspace root manifests, rust-toolchain.toml, clippy.toml, rustfmt.toml, scripts/, .forgejo/,
    # Dockerfile, deploy/, .cargo/ — and anything nobody has classified yet. Default-deny.
    *) escalate "$f" ;;
  esac
done

if [ "$need_lint" -eq 0 ]; then
  echo
  echo "==> no changed path needs a Rust check"
  still_to_run
  exit 0
fi

run cargo fmt --all --check
run cargo clippy --workspace --all-targets -- -D warnings

# nextest fails a run that selects nothing, but not one where only a changed file's part of the filter is empty.
# So each changed test file must list a test this build runs, or have a mark for a tier the closing lines name. One
# with neither gets the base tier.
if [ "${#test_files[@]}" -gt 0 ]; then
  expr=""
  for f in "${test_files[@]}"; do stem="${f##*/}"; expr="${expr:+$expr + }binary(=${stem%.rs})"; done
  echo; echo "==> cargo nextest list -E $expr"
  listed="$(cargo nextest list --color never -E "$expr")"
  for f in "${test_files[@]}"; do
    pkg="${f#crates/}"; pkg="${pkg%%/*}"; stem="${f##*/}"
    if grep -q "^$pkg::${stem%.rs}[: ]" <<< "$listed"; then continue; fi
    echo "    $f has no test in this build"
    has_line "$f" "$browser_test|$llvm_test|$slow_test" || escalate "$f"
  done
fi

# `${#filterset[@]}` is a length expansion, not a value expansion — it is safe under `set -u` on
# any bash, and it is what guards the `"${filterset[@]}"` value expansion in the branch below.
if [ "${#filterset[@]}" -eq 0 ]; then
  echo
  echo "==> no test target affected — clippy --all-targets checked every target"
else
  expr="$(printf '%s + ' "${filterset[@]}")"; expr="${expr% + }"
  if [ "$expect_tests" -eq 1 ]; then no_tests=fail; else no_tests=warn; fi
  run cargo nextest run --no-tests="$no_tests" -E "$expr"
fi

# Doctests are not something nextest can run at all, so a src change pairs its filterset with an
# explicit `cargo test --doc` for the same package — the pairing check-all.sh's test_cfg makes.
for p in ${doc_pkgs[@]+"${doc_pkgs[@]}"}; do
  run cargo test -p "$p" --doc
done

# check-all.sh's `rtsymbols` leg, self-test first: no test the filterset selects reads the names the staticlib exports.
if [ "$need_rtsymbols" -eq 1 ]; then
  run scripts/check-native-rt-symbols.sh --self-test
  run scripts/check-native-rt-symbols.sh
fi

still_to_run
echo
# Fixed, not worked out from the diff: a feature gate can be in another file, or another crate, than the change.
echo "==> LEFT TO CI, unless named above: the slow, LLVM and browser tiers, the wasm32 builds,"
echo "    and every feature set but the workspace default"
echo
echo "scoped check green for ${base}..${head}"
echo "NOT THE MERGE GATE — scripts/check-all.sh is. CI runs it once the PR is out of draft and is pushed to, or closed and reopened."
