# Development

Building and running redextape locally, the tests, the checks each commit goes through, and CI.

## Set up

You need Rust (through rustup), Node.js, pnpm and [pre-commit](https://pre-commit.com).

1. Set up the clone. This installs cargo-nextest, the wasm32 target, `wasm-pack`, the pinned
   tree-sitter CLI and the pre-commit hooks, and sets the git config the [conventions](conventions.md)
   depend on:

       scripts/setup-dev.sh

2. Build the WASM packages the web app imports. Nothing in `web/` runs or typechecks until they exist:

       cd web && pnpm install && pnpm run build:wasm && pnpm run build:lsp-wasm && pnpm run build:clif-wasm \
         && pnpm run build:mc-x86-wasm && pnpm run build:mc-arm64-wasm && pnpm run build:llvm-wasm

3. Start the site:

       pnpm run dev

The packages go to git-ignored `pkg*/` directories at the repository root. After changing a Rust crate,
rebuild the package it belongs to; [Architecture](architecture.md#crates) says which is which.

The command-line tool and the language server need only Rust:

    cargo build --release -p redextape-cli
    cargo build --release -p redextape-lsp

The tool's `--codegen llvm` is behind a feature, which needs LLVM 23. The build uses the `llvm-config` on your
`PATH`, or the one in the `bin/` of the directory `LLVM_SYS_231_PREFIX` names:

    cargo build --release -p redextape-cli --features llvm

## Run the checks

Before you push, commit, rebase onto the latest `origin/main`, and check what the branch changed:

    scripts/check-scoped.sh origin/main..HEAD

Rebase first because the script compares the two trees: on a branch behind `main`, it counts what `main`
added as the branch's own change. It runs `cargo fmt`, clippy on the workspace, and the tests each changed
path calls for:

| Changed path | Tests it runs |
|---|---|
| a crate's `src/`, `build.rs` or `Cargo.toml` | that crate's, and those of every crate that depends on it |
| a Rust file directly in a crate's `tests/` | that test binary |
| anything else in a crate's `tests/`, such as a shared helper or a fixture | that crate's |
| a Rust file in a crate's `tests/` or `examples/` | also `three_way_oracle`'s `stay_synced` tests, which compare the demo lists such files copy, and `option_library` for `three_way_oracle.rs` |
| a `.rxt` file outside `docs/`, or a fixture in `redextape-core` | also those of `redextape-lsp` or `redextape-cli`, which read them |
| a crate's `examples/` or `benches/` | none of its own |
| `docs/`, the licence files, other Markdown, and `web/` except the files below | none, and with nothing else changed it skips `cargo fmt` and clippy too |
| what Rust tests read in `web/`: `src/examples/`, `src/examples.ts` and any `.rxt` file | the whole gate below, except the LLVM and browser tiers |
| anything else, such as `grammars/`, `scripts/` or `Cargo.lock` | the same |

A changed test file can have no test in the default build, because it needs a feature, a browser or the slow
tier. The script then says that the file has no test in this build, or runs the whole gate as in the last row.
After Rust checks, its closing lines say what is still to run and what is left to CI.

A Rust test that needs another file in `web/` passes locally and fails in CI's `rust` job, which first deletes
every `web/` file the script says no Rust test reads. Add the file to `rust_reads_web` in
`scripts/check-scoped.sh`. The LLVM and slow tests run in other jobs, which keep the whole tree.

Then add what the change calls for. The script ends by naming what it can tell from the diff:

| If the branch changes | Also run |
|---|---|
| web code | the Vitest files that cover it: `pnpm exec vitest run --project <project> <path>` in `web/`, then `pnpm run typecheck`. If code that goes into the wasm packages changed too, build them again first |
| a Rust type exported to TypeScript, or the source of a wasm crate | `pnpm run typecheck` in `web/`, which regenerates the bindings first. For a wasm crate, build its package again before it |
| `redextape-native`, `redextape-native-rt`, `redextape-llvm`, `redextape-cli`'s `src/native.rs`, `tests/native.rs` or `Cargo.toml`, the rxm or `BinOp` that `redextape-native` compiles, `inkwell`, or a program in `web/src/examples/` | `scripts/check-all.sh --llvm-only`, which needs LLVM 23 |
| `redextape-wasm`, `redextape-wire`, `wasm-bindgen` or `serde-wasm-bindgen` | `scripts/check-all.sh --browser-only`, which needs Chrome |
| `Dockerfile`, `.dockerignore`, `deploy/nginx.conf`, `scripts/install-wasm-pack-ci.sh`, or which build outputs the web app imports | build the Docker image and start it, because CI's `docker` job never runs on a PR |

Leave the rest to CI, the slow tier included. Its `gate` job blocks the merge until every job the change needs has
passed.

### The gate

The gate is one script, which CI runs as `rust`, `rust-llvm` and `rust-browser`. You don't need to run
all of it before a push:

    scripts/check-all.sh

| Flag | What it does |
|---|---|
| `--list` | prints every leg |
| `--no-llvm` | skips the LLVM configurations, for a machine without LLVM 23 |
| `--no-browser` | skips the browser leg |
| `--llvm-only` | runs `cargo fmt` and the LLVM configurations |
| `--browser-only` | runs `cargo fmt` and the browser leg |

It runs `cargo fmt`, then clippy and tests for each feature configuration (the workspace tests are
core's `serde` tests too), the wasm32 builds, the grammars, the native runtime's exported names
(`scripts/check-native-rt-symbols.sh`) and the browser leg. The grammar leg needs Node.js with any
flag, because `tree-sitter generate` loads each `grammar.js` with `node`, or with the runtime
`TREE_SITTER_JS_RUNTIME` names.

CI also runs a line-coverage floor, the slow tier and the web tests, so a green gate here isn't all of
CI.

## Tests

### Rust

The runner is [`cargo-nextest`](https://nexte.st), which runs test binaries side by side where
`cargo test` runs them one at a time. The gate fails if it's missing. nextest doesn't run doctests, so
the gate pairs each configuration with `cargo test --doc`, except for a package with no library, such as
the CLI, which has no doctests.

`scripts/check-slow.sh` runs the slow tier: exhaustive sweeps and other long tests marked
`#[ignore = "slow tier: ..."]`. `cargo test` prints the ignored count, so a skipped sweep stays
visible.

The wasm boundary has **30** browser tests, outside nextest. They need Chrome:

    wasm-pack test --headless --chrome crates/redextape-wasm

### Web

Run these in `web/`. The browser tests use Playwright's own Chromium, so install it once with
`pnpm exec playwright install chromium`.

| Command | What it runs |
|---|---|
| `pnpm test` | everything: Node tests for the pure modules, Chromium tests for the workers and the app |
| `pnpm test:node` | the Node tests |
| `pnpm test:browser` | the Chromium tests |
| `pnpm test:firefox` | the browser tests in Firefox |
| `pnpm run test:coverage` | what CI's `web` job runs |

The Chromium tests are three Vitest projects. `browser` and `browser-scrollbars` run in parallel. Then
`browser-timing` runs the files in `vite.config.ts`'s `TIMING_FILES` one at a time. The asm oracle and
clif app files keep their shared fixtures in `browser-timing`. The decided λ value rewind case runs
there in its own file, while `worker.test.ts` stays in `browser`.

In CI each project gets one worker or tab fewer than the CPUs the container may use, and at most ten.
Chromium tests get two retries in CI and none locally.

### Firefox

Install Firefox once with `pnpm exec playwright install firefox`. The run still has known failures, and
nothing else runs it, CI included. Each Chromium-only test is skipped with its reason, and
`--reporter=verbose` prints them all.

There are two Firefox projects, each in a Firefox of its own:

- `firefox-capture` runs the files on `vite.config.ts`'s `CAPTURE_FILES` one at a time. Each takes a
  pointer capture through real input, and in one Firefox a capture takes the clicks of every other tab.
- `firefox` runs the rest at 6 tabs. One parent process synthesises every tab's input, so with more
  tabs on a loaded machine its clicks come late enough to time cases out. `VITEST_MAX_WORKERS` sets
  another count.

A file outside the list that takes a capture fails in `firefox` with a message naming the list: add it
to `CAPTURE_FILES`.

## Pre-commit hooks

There are **sixteen** pre-commit hooks. All **sixteen** are fast enough to run on every commit, and
`.pre-commit-config.yaml` says why each is scoped the way it is.

Seven run when a matching file is staged:

| Hook | Runs on | What it checks |
|---|---|---|
| `cargo-fmt`, `cargo-clippy` | Rust | formatting, and clippy with warnings fatal |
| `biome-ci`, `web-typecheck` | `web/` | Biome, and `tsc --noEmit` |
| `check-lua` | Lua, `parser.c` | the Lua parses, and the Neovim plugin's parser names match the symbols the parsers export |
| `check-licence-editions` | `LICENSE.md`, `COPYING` | both are GNU's own editions of the GPLv3, word for word and by hash |
| `forge-commit-message` | its script | the script's tests, against a stand-in forge on localhost |

Nine run on every commit, because what makes them fail is often in a file nobody staged:

| Hook | What it checks |
|---|---|
| `check-text-bytes` | no control bytes in tracked text, which would hide a file from search |
| `check-citations` | source cites a symbol, never `file:line` |
| `check-attributions` | a cited symbol is declared in the file the citation names |
| `check-doc-figures` | figures in the docs match the tree |
| `check-shared-docs` | passages shared between grammar READMEs match their one source |
| `check-colours` | no colour literals in `web/src/` outside the palette |
| `check-grammar-wasm` | each grammar's `.wasm` was built from its `parser.c` |
| `check-licences` | the site's list of third-party licences is up to date |
| `check-comments` | comments stay within their budget and carry no history; [the rules](superpowers/specs/2026-10-29-comment-guard-design.md) |

`check-licences` needs `cargo`, and `web/node_modules` in step with `web/pnpm-lock.yaml`.

`check-comments` judges what the branch adds since its merge base with `origin/main`, and each area's
share of comments across the whole tree. A branch that removes many comment lines can fail it as stale,
which means the budget should come down.

`.gitattributes` checks out `LICENSE.md` and `COPYING` with no line-ending conversion and every other
text file with LF, so the hashes hold whatever `core.autocrlf` says.

## Object-size baselines

`crates/redextape-native/baselines/<target-triple>.txt` gates the `size_baseline` test with a 10% band.
After an intentional codegen change, regenerate it:

    cargo run --release --example opt_report -p redextape-native --features llvm -- --write-baseline

## Blink

The asm view's x86-64 stepper uses ISC Blink, built for WASM and committed with its licence texts under
`web/vendor/blink/`. To check the files against their pinned SHA-256 digests, offline:

    scripts/update-blink.sh --verify

## CI

CI is Forgejo Actions. The jobs in `.forgejo/workflows/ci.yml`:

| Job | What it does |
|---|---|
| `detect` | works out which of the others a change needs |
| `linear-history` | the repository scans, except the licence checks, and on `main` rejects a merge commit |
| `rust` | `check-all.sh --no-llvm --no-browser`, without the `web/` files no Rust test should read |
| `rust-coverage` | the workspace tests again under `cargo llvm-cov nextest`, against a 90% line floor |
| `rust-llvm` | `check-all.sh --llvm-only` with LLVM 23, then an informational optimization report |
| `rust-browser` | the wasm boundary under headless Chrome |
| `rust-slow` | `check-slow.sh` |
| `rust-scoped` | a cheaper check for a draft PR, in place of the full Rust jobs above |
| `web` | Biome, typecheck, the licence checks, the Node and Chromium tests under a coverage gate, and the build |
| `gate` | the required check, red unless every job the change needs passed |
| `docker` | builds and pushes the site's image |

[Conventions](conventions.md#ci-on-a-pr) says how these apply to a PR.

Three smaller workflows run outside `gate`. `pr-title.yml` and `merge-message.yml` guard
[commit messages](conventions.md#the-commit-message). `advisories.yml` runs
`cargo deny check advisories` on pushes to `main`, a dispatch, Mondays at 15:00 UTC, and PRs that touch
`Cargo.lock`, a manifest or its config. A newly published advisory blocks no merge and no image; the
workflow's header says how to accept a finding.

## The image

The `Dockerfile` builds the WASM packages, then the web app, then an nginx image that serves the static
files. `docker-compose.yml` and `deploy/nginx.conf` run it.

After Vite builds the app, the image build writes level-9 gzip siblings for WASM, JavaScript, CSS,
HTML, JSON and SVG. nginx negotiates gzip at the original URLs and sends `Vary: Accept-Encoding`
for these representations. Clients that decline gzip receive the original files. If a sibling is
missing, nginx can still compress the response on the fly.

Every push to `main` that changes anything outside `docs/` builds an image and pushes it to
`forge.daveynet.xyz`, once `gate` passes. A push that changes only `docs/` starts no run.

The build also runs every Sunday and on a manual dispatch:

- on `main`, it pushes `:latest` and main's `sha-` tag again
- on a branch, a dispatch pushes a new `sha-` tag for that commit
- on a `v*` tag, a dispatch pushes that tag's `sha-` and version tags again
