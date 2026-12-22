# redextape

A small language (`.rxt`), plus rxC (`.rxc`) and rxML (`.rxml`) in the styles of
C and OCaml, compiled to a lambda term, a Turing machine and native code, run
side by side in a web app. Read `docs/architecture.md` first.

## Build and gate

- Run `scripts/setup-dev.sh` once per clone, then the one-time `web/` build in
  `docs/development.md`; nothing in `web/` typechecks or runs before it.
- Before a push, rebase, then run `scripts/check-scoped.sh origin/main..HEAD`
  and the Vitest files for the web code you changed. Add the LLVM tier, the
  browser tier or a Docker image build only for the changes
  `docs/development.md` lists under "Run the checks".
- Leave the rest to CI, whose `gate` job blocks the merge: all of
  `scripts/check-all.sh` (`--list` prints its legs), `scripts/check-slow.sh`,
  and the Rust and web coverage runs. See `docs/development.md`.
- The pre-commit hooks run clippy with `-D warnings` and the `check-*` scans
  `.pre-commit-config.yaml` lists.
  Never pass `--no-verify`: if a commit would add code before its first
  caller, fold it into the commit that adds the caller.

## Pull requests

- `docs/conventions.md` has the rules: linear `main`, squash merges, the
  required checks. Rebase a branch onto `origin/main`; never merge main in.
- Titles are imperative, sentence case, no type prefix ("Add ...", "Fix ...");
  `pr-title.yml` fails one that passes 72 columns with ` (#N)` added.
- The body becomes the squash commit message; write it as `docs/conventions.md`
  says. Review rounds, merge order and rebase notes go in PR comments.
- A substantive PR appends an entry, shaped like the ones before it, to
  `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`. On a rebase
  conflict there, rebuild the file as main's copy plus the branch's entry
  whole: resolving block by block can interleave two entries unnoticed.

## README and docs

- `README.md` is the project page for a person arriving at the repo: what
  redextape is, what it does, how it works, and a `## Docs` list of links.
  Setup, usage and reference material live in `docs/` or a component's
  README, linked from that list.
  Its screenshot is hosted off-repo; don't commit images for it.
- `docs/language.md` is the guide to the three languages. A language change goes
  there, with an example whose `// =>` answer you ran; the README names a
  feature only if a newcomer needs it.
- `docs/architecture.md` is how it is built, `docs/development.md` building,
  CI and checks, `docs/conventions.md` how changes reach `main`. They say how
  things are now; history goes in `docs/superpowers/notes/`.
- A component with its own readers keeps its own README:
  `crates/redextape-cli/README.md`, `grammars/README.md` and one per grammar.
  Prose the grammar READMEs share has one source in `grammars/shared/`; edit
  it there and run `scripts/check-shared-docs.sh --fix`.
- Design specs go in `docs/superpowers/specs/YYYY-MM-DD-<topic>-design.md`,
  plans in `docs/superpowers/plans/YYYY-MM-DD-<topic>.md`, other dated notes
  in `docs/superpowers/notes/`. All are committed, and all are dated
  observations: never update an old figure or line citation to today's tree.
- A figure in a README or a doc directly under `docs/` gets a row in
  `scripts/check-doc-figures.sh` or carries its date.
- A change to behaviour, a command or the layout updates the README or doc
  that describes it in the same PR. A new doc goes where this section says;
  a new file directly in `docs/` gets a line in the README's `## Docs`. Add no
  new Markdown file at the repo root.

## Conventions

- Write "redextape" in lowercase in prose, even at a sentence start (code
  such as `Language::Redextape` keeps its case). The site calls CLIF "clif".
- Doc comments are `///` and `//!` in Rust, `/** */` in TypeScript. A comment
  may point at a doc section or an issue number; `scripts/check-comments.mjs`
  enforces `docs/superpowers/specs/2026-10-29-comment-guard-design.md`.
- Source cites a symbol, never `file:line`; `docs/` may cite lines.
- A new dependency takes the registry's latest release; a bump that breaks
  tests is fixed in the bump PR.
- In the web app, colours come from `web/src/palettes.ts`; no text or control
  touches a pane's or the window's edge; nothing that appears unprompted shifts
  the page; labels use plain words; prefer a cursor change to a drawn handle.

## Traps

- The `docker` job never runs on a PR. A new build output the web app imports
  needs a `Dockerfile` edit: build and run the image locally before merging.
- A dependency or import change fails `scripts/check-licences.sh` until
  `cd web && node scripts/licences.ts` regenerates the JSON; never hand-edit it.
- A Rust test that needs a file in `web/` which `rust_reads_web` in
  `scripts/check-scoped.sh` doesn't list passes locally and fails in CI's `rust` job.
- `pnpm test:node -- <name>` still runs every file; scope with
  `pnpm exec vitest run --project node <path>`. `VITEST_MAX_WORKERS` limits
  browser tabs; `--maxWorkers` does not.
- After switching to a branch with a different `web/package.json`, run
  `pnpm install --frozen-lockfile` in `web/`. A pruned package shows up as
  "Failed to fetch dynamically imported module".
- The toolchain is `stable`, so a new Rust release can fail clippy on code
  nobody changed; run `rustup check` before blaming the branch.
- Several `check-*` scripts walk `git ls-files`: stage a new file before
  running one by hand.
