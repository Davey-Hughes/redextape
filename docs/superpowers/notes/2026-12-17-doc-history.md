# Passages moved out of the docs

Text moved verbatim on 2026-12-17 out of `docs/architecture.md`, `docs/development.md`,
`docs/conventions.md` and `crates/redextape-cli/README.md`, when they were rewritten to say how things
are now. It holds the reasoning, the dated measurements and the record of what went wrong. Only the
links were changed, to work from here. Each figure is as old as the passage it stands in.

## `docs/architecture.md`

### The status section

**The compiler is built, and the thing you watch it run in has seven kinds of pane: source, λ, rxm,
Turing machine, clif, llvm and asm.** The front end and three backends — λ, Turing machine, and native — all work,
and each is checked against the others on every commit. `crates/redextape-wasm` compiles the
compiler to WASM through **eight exported functions** — the eighth, `tapeNames()`, labels the five
Turing-machine tape rows from the lowering's own constants (`build.rs`) rather than a hand-copied
list, so it can only speak for machines this compiler produced. The module's `start` function,
`init`, runs when the module loads and is not among the eight. One of the eight,
`compileWithCaps`, lowers the step caps for tests, and no product module calls it: the web app's
browser-tier tests and `redextape-wasm`'s own browser tests do, to reach a cap stop in a few
thousand steps. `web/` is a real app: a source pane that takes redextape, rxC and rxML programs, with
lint diagnostics and syntax highlighting driven by each language's committed tree-sitter grammar — a
grammar loads asynchronously, so only the first paint in its language waits on it, and every reparse
and rebuild after that runs inside the same `ViewUpdate` as the keystroke that triggered it — a λ
pane that draws the term as a tree you can fold, an rxm pane, and a Turing-machine pane showing all
five tapes, a status line, a state diagram and a virtualized δ-table: current state and the rule
about to fire highlighted, following the machine by default and a control to reattach it after a
manual scroll detaches it, toggleable, and tested rendering only a viewport's worth of rows. **All
three legs — λ, Turing machine and rxm — are steppable forward and backward** through a recorded,
byte-budgeted history that drops its oldest steps as a run goes on (◀ ▶ ⏭ ⏵ ↺), with a caps
affordance (`[continue]`) for a run stopped at its step cap, which raises the cap and records on.
Clicking a construct in one pane marks the same construct in the others, and a running step
underlines the source construct it came from. A top-level **clif** view steps Cranelift IR via `pkg-clif/`
(`ClifSession`), and a top-level **asm** view adds compiled machine code: under `clif` + `x86-64`, it steps
real instructions forward and backward via lazy-loaded ISC Blink WASM (`web/vendor/blink/`) paired with
`NativeRuntime` and `machineCodeExecutable` in `pkg-mc-x86-64/`, linking rows bidirectionally through rxm `pc`;
under `arm64`, it loads `pkg-mc-arm64/` alone for linked disassembly without fetching Blink.
A top-level **llvm** view lists the program's LLVM IR module, written in the browser without LLVM by `llvmIr` in
`pkg-llvm/`, which is fetched only once the page means to show the view; it follows the rxm leg on rxm's step bar
and links a line to the rxm instruction that wrote it through its `pc`.
What is left is under [Not built yet](../../architecture.md#not-built-yet). See [Development](../../development.md) to build
and run it, or still `cargo run --example` for the raw backends without a browser.

### The crates, as each was added

**`redextape-native`** — a third backend, and the oracle leg that is neither model: a **Cranelift**
JIT, **AOT object emission** with a linker driver that produces a real standalone executable, and an
**LLVM** JIT (inkwell, behind the `llvm` feature) as a second codegen behind the same `Codegen`
seam. **`redextape-native-rt`** is its runtime — the `rt_*` heap/box/cap host functions — split out
as `rlib` + `staticlib` so an AOT binary can link them without dragging Cranelift along.
**`redextape-test-support`** holds the shared proptest generators.

**`redextape-cli`** is the `redextape` command — `fmt`, `lint`, `run` and `emit`.
**`redextape-wasm`** is the browser boundary the visualizer loads. **`redextape-grammar-check`**
holds the tree-sitter differential that checks each editor grammar against the front end span for
span. **These three went undescribed here while the count above still read "Four"**, which is the
same defect [Checks](../../development.md#run-the-checks) documents for test counts: a total and an enumeration that drift
apart, where either alone looks right.

**`redextape-lsp`** is the eighth, and the count above already included it before this paragraph
did — the same drift named just above, one crate later. It is a stdio language server — diagnostics
and formatting for `.rxt`, `.rxlambda`, `.tm` and `.rxm`, with navigation and hover for `.tm`,
`.rxm` and `.rxt`. rxC (`redextape_c`) and rxML (`redextape_ml`) documents get diagnostics,
navigation and hover. The server calls the same `redextape-core` front ends as the CLI and web UI.
`lsp-server` (the transport) is confined to its `main.rs`; every other file in the crate is a
pure function of one client message to the messages that go back, which is what holds the crate to
the workspace's coverage floor and is checked mechanically —
`git grep -l lsp_server crates/redextape-lsp/src` names exactly that one file. Build it with
`cargo build --release -p redextape-lsp`; `plugin/redextape.lua` finds the binary there (or on
`PATH`) and registers it with `vim.lsp.enable` automatically, so a lazy.nvim spec of
`{ "Davey-Hughes/redextape", lazy = false }` needs no change to pick it up — no binary just means no
diagnostics, formatting, navigation or hover, with a warning naming both remedies, and highlighting
is unaffected
either way. For `conform.nvim` users who route formatting through it rather than
`vim.lsp.buf.format()` directly, `formatters_by_ft` is keyed by FILETYPE and this server serves four
of them, so opting in takes four entries rather than one — `redextape`, `redextape_rxm`,
`redextape_lambda` and `redextape_tm`, each `{ lsp_format = "fallback" }`, or conform's `["_"]`
catch-all. Not required either way.

**`redextape-lsp-wasm`** is the ninth, and it is named here in the same commit that moved the count
above — the drift this section documents twice already, not repeated a third time. It is the
`#[wasm_bindgen]` surface that lets the browser run the same server Neovim talks to: one exported
type, `LspServer`, whose `handle` takes one JSON-RPC message and returns the messages that go back as
a JSON array. It adds no behaviour to `redextape-lsp` at all — the split that crate's module doc
argues for is what made this possible, and the whole crate is marshalling. Unlike `redextape-wire` it
generates no TypeScript: LSP's types come from Microsoft's `MetaModel` via `gen-lsp-types`, so a
generated copy would describe a shape this project does not own, and the web client hand-writes the
handful of messages it actually sends instead.

**`redextape-wire`** is the tenth: the statuses and values `redextape-wasm` answers with beyond core's
types, with the TypeScript generated from them, the helpers that build them and the serializer
they cross by, which every serialized answer but `clifInput`'s uses, in a crate of their own so that
a second wasm module shares them rather than copying them. `clifInput` carries an rxm program, whose
words can reach 2^53 and more, past what that serializer writes, so it writes 64-bit integers as
`BigInt`s.

**`redextape-clif`** is the eleventh: the CLIF view's stepper, with no `#[wasm_bindgen]` of its own. It builds a
program's CLIF with no ISA through `redextape-native`'s `clif` feature, as built or optimised, and steps it one
instruction at a time with Cranelift's interpreter, answering the runtime's imports with `redextape-native-rt`'s
`Runtime`, so that a run ends where the JIT's does. It serves the listing's rows and a leg shaped like the rxm leg's:
the end found in chunks, the status, the steps, the frame and the value.

**`redextape-clif-wasm`** is the twelfth: that crate's `#[wasm_bindgen]` surface, built into `pkg-clif/` as
`redextape-lsp-wasm` is into `pkg-lsp/`, a module of its own so that `pkg/` carries no Cranelift. Its one exported
type, `ClifSession`, is built from what `Session::clifInput` writes and a listing's name, and answers through
`redextape-wire`'s serializer.

**`redextape-mc`** is the thirteenth: a program's machine code as rows, with no `#[wasm_bindgen]` of its own. It
compiles the same CLIF for one target through `redextape-native`'s `machine_code`, with the flags the JIT and the
codegen snapshots use, so its bytes are the snapshots' bytes, and disassembles them into rows that carry each
instruction's offset, bytes, text and the rxm pc of its source range: x86-64 by `iced-x86`, in AT&T and Intel syntax,
and arm64 by `yaxpeax-arm`. Each target is a feature.

**`redextape-mc-wasm`** is the fourteenth: that crate's `#[wasm_bindgen]` surface, built twice, into `pkg-mc-x86-64/`
and `pkg-mc-arm64/`, so that each target is a download of its own. Both export `machineCode` (taking what
`Session::clifInput` writes and a listing's name to return the rows, which the `asm` view uses for `arm64` linked
disassembly) and `target`; `pkg-mc-x86-64/` also exports `machineCodeExecutable` and `NativeRuntime` for the `asm`
view's Blink-backed x86-64 stepper.

**`redextape-llvm`** is the fifteenth: a program's LLVM IR as lines, with no `#[wasm_bindgen]` of its own. The lines are
what `redextape-native`'s `llvm_text` writes under its `ll` feature: the module the LLVM backend builds before any pass,
as LLVM prints it, written without LLVM by a third sink of the lowering walk, each line with the rxm pc whose
instruction wrote it. With both `llvm` and `ll`, a test requires that text to be LLVM's print of inkwell's module,
comments included, and has LLVM parse it back into a module that prints the same.

**`redextape-llvm-wasm`** is the sixteenth: that crate's `#[wasm_bindgen]` surface, built into `pkg-llvm/`. It exports
`llvmIr`, which takes what `Session::clifInput` writes and returns the lines.

### The oracle

Every backend is checked against every other on a shared 46-program corpus, which is what makes
"the same program" a property rather than a claim:

- `redextape-core`'s `tests/three_way_oracle.rs` — **`reference == λ == unary-TM == binary-TM`**.
  The two TM legs are *different machines* compiled from the same Core, not one machine read twice.
- `redextape-native`'s `tests/native_oracle.rs` adds native as a fifth leg; `tests/llvm_oracle.rs`
  pins `cranelift == llvm` at every optimization level; `tests/aot_oracle.rs` links a standalone
  binary and runs it as a subprocess.
- Both text forms have a **foreign reader** (`tests/lambda_foreign_reader.rs`,
  `tests/tm_foreign_reader.rs`) — an independent parser / reducer / simulator / decoder written from
  the doc comments alone. It is the only check that the printed formats are documented well enough
   to reimplement.

### The λ sharing hazard

Two known limits, recorded rather than hidden. **The first is a refusal and stands; the second was a
hang and is closed — the difference between them is the whole point, and the history is kept because
four designs died against the second.** The λ backend **declines** a few kinds of program the other legs
run — an immutable `let` shadowing a mutable one, a `fn` inside a mutation region, a closure or local
function using a mutable variable of the body it stands in, and a mutable variable used in a nested
block, a parameter assigned in one included — and answers a `LowerError` rather than risk a silent
miscompile; they live in `LAMBDA_LIMITATION_DEMOS` and `MUTABLE_TM_ONLY_DEMOS`, asserted TM-only, and in
`MUTABLE_LAMBDA_REFUSALS`, which the TM refuses too. Separately, **nested mutually recursive `fn`
groups** blow the λ term up exponentially through structural sharing, because `lower_group` clones the
whole group term once per member and the factor nests. 512 bytes of ordinary source used to reach a
β-step that did not finish. **CLOSED 2026-08-01, at the root rather than by refusing anything** — that
program then reduced in 7.48 s, and the two-list counterexample below went from 19.0 s in its first
β-step to under a millisecond.

**Nothing guards it, and nothing needs to.** `term.rs`'s `shift` rebuilt every node it visited
unconditionally, so it was Θ(*logical*) *and* it destroyed sharing on every β-step; `reduce.rs`'s
`depth_exceeds` walked the logical expansion once per step and was 96% of what remained after that was
fixed. Both now read `u32`s the three constructors maintain in O(1) — `maxfree` (highest free index + 1;
`0` means closed) and `depth` — so `shift` and `subst` return their argument's *allocation* when it
cannot be affected, and the depth guard is a comparison.

**Four designs aimed at this hazard are dead, and the record keeps all four on purpose.** Two guards
were falsified by counterexample: a total-size bound refused a working 699-element list literal, and
`MAX_SHARED_LOGICAL_NODES` = 10,000 on the largest *shared* subterm landed and was reverted after a
trivially-written program — `let xs = [0..500); let ys = [0..500); head(xs) + head(ys)`, 4,821 bytes,
no recursion — measured **4** against it while spending 19.0 s in one step. A third, a per-redex work
budget, was never built: not falsified, made unnecessary. The fourth was a performance rewrite carrying
`subst`'s per-binder re-shift down as one `shift(d, 0, ·)`; **falsified 2026-08-02**, and on the family
it was most likely to help it is a 0.99x regression.

**The cost model those first three were argued from is also gone, and it is the interesting part.**
`|body| + Abs(body) × |arg|` was true of a `subst` whose `Abs` arm copied the argument once per binder
*whether or not the variable occurred below it*. The `maxfree` short-circuit means it no longer does —
`subst` descends only along paths to an occurrence, and `shift(1, 0, arg)` is a refcount bump for the
88.4% of the corpus's β-steps whose argument was closed when measured on 2026-08-02. Measured, the
model over-reports the cost it names by ~1,584x. The probe that carried it could not detect this on
its own, because its counters *modelled* the functions instead of measuring them; that is repaired,
and it is the lesson the record is built around.

`examples/shift_cost_probe.rs` is the instrument (it carries its own memory-cap rules — read them
first), with `examples/lambda_sharing_probe.rs`, `examples/blowup_probe.rs`,
`examples/list_reduction_probe.rs` and `examples/guard_hole_probe.rs` alongside; the falsified
counterexamples run in CI as `tests/guard_counterexamples.rs`. Start from the λ section of
`docs/superpowers/plans/2026-07-19-redextape-roadmap.md` rather than the specs, two of which are
withdrawn designs retained deliberately.

**Divergence is a separate matter and is untouched** — the family has no base case, so "terminates"
means it reaches a cap in bounded time. The cap it reaches is **`MAX_TERM_DEPTH`, not
`MAX_REDUCTION_STEPS`** (105,607 steps at the close, against a step cap of 5,000,000), because the
family grows deep as it diverges. Both are reachable only because control now returns from each
β-step.

### What had been built

`crates/redextape-cli` is no longer on this list. All four subcommands work — `redextape fmt` /
`redextape lint` (Roadmap Plan 6's first half, 2026-08-19), `redextape run` / `emit` (Plan 6's second
half, 2026-08-23), and a reader for the register-machine listing (2026-08-25; `parse_rxm` since the IR
was renamed rxm) rounding out `emit`'s three text forms so all of them round-trip — and a
`redextape.toml` for four settings plus `--deny-warnings` close Plan 6's remaining two knobs; see that
crate's own README for the schema, discovery and precedence. `.rxlambda` is the one emitted form
`redextape run` still does not take — a bare λ term carries no result type to decode against.
`redextape fmt` has since grown the same two forms `run` already read — `.tm` and `.rxm` alongside
`.rxt` (Roadmap `cli-fmt-tm-asm`, 2026-09-05, from when rxm was called asm) — chosen by extension, by
`--form` where a caller needs to override it, or for stdin by asking the parsers themselves rather
than a pattern. `--width` stays a line budget the `.rxt` printer alone reads; an explicit `--width` on
a `.tm` or `.rxm` input is refused rather than silently ignored.

## `docs/development.md`

### Test counts

That gate covered **1,156 tests** at default features **when counted on 2026-08-24**
(`redextape-core` 890, `redextape-cli` 78, `redextape-wasm` 67, `redextape-native` 66,
`redextape-grammar-check` 44, `redextape-native-rt` 11; `redextape-test-support` carries none of its
own) — 8 are skipped, so 1,148 run — and `--features llvm` takes `redextape-native` higher, 104 when
last measured.

**These are dated observations rather than current facts, and the tense is deliberate.** Recovering
them costs `cargo nextest list --workspace`, which builds every test binary in the workspace, so no
gate holds them. The figures above read 841/716/48 until 2026-08-24, having drifted by 315 tests and
lost three crates from the breakdown entirely. Recount rather than trust them.

### Why there is no count of the web tests

This section gives no count of the web tests because one went badly stale: it read **48** from PR 3c
while the suite grew fivefold underneath it. A test count in prose has no mechanism keeping it
honest unless `scripts/check-doc-figures.sh` holds it, as it holds the 34 above, so treat every
other figure here as a claim with a date rather than a fact.

### nextest against `cargo test`

The test runner is [`cargo-nextest`](https://nexte.st), not `cargo test`: `cargo test` runs the test
binaries one at a time and only shares threads within a binary, which on this suite left 12 cores
running at 1.39x. Same tests, same pass set, 231.7s → 135.2s. `scripts/check-all.sh` fails loudly if
nextest is missing rather than falling back, so the gate behaves the same everywhere;
`scripts/setup-dev.sh` installs it. Because nextest does not run doctests, the script pairs every
config with an explicit `cargo test --doc` at the same feature flags.

### The pre-commit hooks and what they cost

There are **sixteen** pre-commit hooks. A Rust change runs `cargo fmt` and `cargo clippy` and nothing
heavier; a `web/` change runs `biome ci` and `tsc --noEmit`; a Lua or `parser.c` change runs
`check-lua`, which parses the tracked Lua and asserts `plugin/redextape.lua`'s parser names still
equal the `tree_sitter_*` symbols the committed parsers export — a mismatch there loads the wrong
language in an editor rather than failing, so nothing else in this tree could see it. A change to
`LICENSE.md`, `COPYING` or the script itself runs `check-licence-editions`, which holds the
repository's two copies of the GPLv3 to the same words: `LICENSE.md` is GNU's Markdown edition and
`COPYING` its plain-text one, and with the Markdown's heading marks, list markers and backslash
escapes out, the whitespace-separated words of the first must be the second's, in the same order. A
failure names the first word that differs and its line in each file. Then each file's SHA-256 must be
the one pinned in the script, GNU's edition byte for byte, so the same edit made to both files, or a
Markdown mark added or taken out, fails too; only a new edition from GNU changes a hash. It took
0.268-0.303 s with its self-test over five runs (2026-11-26, at a 1-minute load average of 21.07 on
32 cores). `.gitattributes` checks these two files out with no line-ending conversion and every
other text file with LF, whatever `core.autocrlf` says, so a checkout made with it set to `true`
still holds the hashes and runs this check and `check-licences`. A change to
`scripts/forge-commit-message.mjs` or its tests runs `forge-commit-message`, the script's tests,
which drive it against a stand-in forge on localhost and reach no network; it took 1.68-1.80 s over
five runs (2026-12-01, at a 1-minute load average of 14.47 on 32 cores).
The other nine — `check-text-bytes`, `check-citations`, `check-attributions`, `check-doc-figures`,
`check-shared-docs`, `check-colours`, `check-grammar-wasm`, `check-licences` and `check-comments` — are
unscoped and run on every commit whatever is staged: the first eight because they catch things that
arrive in a path nobody thought to list, the ninth because it reads the whole branch rather than the
staged set. The first three walk `git ls-files`, the fourth reads the files its table names, the
fifth holds every marked region in a document to the single copy under `grammars/shared/`, the
sixth scans tracked
`.css` and `.ts` files under `web/src/` for colour literals outside the palette, skipping
`palettes.ts` itself and the marked fallback block in `style.css`, and the seventh hashes each
grammar's `src/parser.c` and its `.wasm` against `grammars/wasm-manifest.json` — unscoped because the
file that goes stale is the `.wasm`, and the file being committed is `grammar.js` or `src/parser.c`,
on the other side of the same input set `check-lua`'s own scoping already names. The eighth
regenerates `web/src/third-party-licences.json`, the list the site's licences page draws, from the
installed npm packages, `cargo tree`, the repository's `COPYING` and the toolchain and
colour-scheme texts under `web/scripts/toolchain-licences/` and `web/scripts/palette-licences/`,
and compares it with the committed copy — unscoped because what makes it stale is a lockfile, an
import or a dependency's own licence file, not the file being committed; it needs `web/node_modules`
in step with `web/pnpm-lock.yaml`, and `cargo`, and took 0.51-0.78 s with its self-test over five
runs (2026-10-08). The ninth, `check-comments`, fails a branch that adds history to a comment, grows
a comment block past 8 lines of text or raises an area's comment share above its budget; its three
rules are in `docs/superpowers/specs/2026-10-29-comment-guard-design.md`. The first two judge what
the branch adds since its merge base with `origin/main`, and the third each area's share across the
whole tree, which also fails as stale when a branch that removed comment lines leaves it more than
0.0050 below its budget. Its `--self-test` took 0.091-0.102 s and its scan 0.463-0.503 s over five
runs each (bash's `time` around `node scripts/check-comments.mjs --self-test`, then without the
flag; 2026-10-30, at a 1-minute load average of 13.92 on 32 cores). `check-comments` is the newest
of the nine and `check-attributions` the slowest, at ~3.2 s against the next slowest's ~1.25 s (each
hook's `--self-test` and scan, measured 2026-09-18), because it strips comments and string literals
out of every cited file rather than matching patterns line by line — the price of being able to tell
a file that OWNS a symbol from one that merely talks about it. All **sixteen** are fast enough for
every commit: measured interleaved in one session (2026-09-21, five rounds, alternating which set
went first, after one untimed warm-up of each), the unscoped six ran 5.867-5.955 s and the same six
plus `check-grammar-wasm` ran 6.042-6.084 s — the ranges do not overlap, so the ~0.09-0.22 s gap is
the seventh hook's own cost and not run-to-run noise. Run `scripts/check-all.sh` before merging.

## `docs/conventions.md`

### What replaced `land.sh`

What a web-UI merge does **not** do by itself, the way the retired `scripts/land.sh` did, is check the
merged tree. `land.sh` ran the gate **on the merged tree, before the commit existed**, and refused to
commit on failure — that ordering is what made "every commit on `main` builds and passes CI by itself"
a *property*, not a hope. A squash-merge inverts it: the commit is built from the PR head, and merging
is a decision a person makes by reading CI's result, not a check the merge itself re-runs.

### Squash messages

A plain `git merge --squash` discards every commit message on the branch. `land.sh` used to work
around that by prefilling the squash message with every branch commit verbatim under a
`--- Squashed from N commits ---` marker; a PR's written body does that job now, and does it better as
prose. Measured on this repository: `0626c50`, landed by `land.sh`, carries 789 lines and 31,925 bytes
of concatenated commit messages; `ba86340`, a squash-merged PR, carries 91 lines and
5,491 bytes of written body. The squash figure moved slightly on 2026-08-05, when
`main`'s history was rewritten to drop Forgejo's `Reviewed-on:` trailer. It read 93 lines and
5,556 bytes before. The `land.sh` example (`0626c50`) predates that August rewrite. Its count
rose from 521 to 789 lines in the later reflow, with its wording intact. A merge-message
template now keeps the trailer off future commits.
What moves is *where* the intermediate messages live: they are no longer inside the
commit object that lands on `main`. They still exist, on the PR page and under `refs/pull/N/head`, but
only on `forge.daveynet.xyz` — a dependency the git history alone did not previously have. Losing the
reasoning is still not the price of a tidy graph; keeping it now depends on the forge as well as on
git.

### The squash template

`SQUASH_TEMPLATE.md` deliberately stops at its first line, and the blank line after it is
load-bearing. Forgejo prefills the squash merge box with `GetSquashMergeCommitMessages()` **plus** the
template's body, and with `PopulateSquashCommentWithCommitMessages` off — the default — the first of
those already *is* the PR description. A body of `${PullRequestDescription}` therefore wrote it twice,
which is what `#13`–`#16` carried until their messages were rewritten on 2026-08-07. Deleting the
trailing blank line does not merely undo that: `expandDefaultMergeMessage` splits the template on its
first newline and falls back to the *default* body when there is no second part, so a one-line file
brings the `Reviewed-on:` trailer back. `MERGE_TEMPLATE.md` keeps `${PullRequestDescription}` because
the non-squash prefill does not prepend the description — it is unreachable while the remote has merge
commits disabled, and correct if they are ever re-enabled.

## The command-line tool's README

### Exit codes

`run` and `emit` use those same two codes under one rule: **`1` means the program is at fault, `2`
means this tool could not answer.** A parse error, a type error, `head(nil)`, and a computation that
runs past its step budget are all `1` — the input is what went wrong. A backend that cannot lower the
program, a lowering that exceeds `MAX_MACHINE_STATES`, a result type with no encoding, a value that
does not fit the widest tape field its encoding has, and an unreadable file are all `2`: the program
may be perfectly good and the tool still has nothing to say about it. Collapsing the two would tell a
script the program failed when it did not. The `2`s a user is most likely to meet on a program that is
fine are written out at the end of this file, because each reads as a bug in the flag until you know
the rule.

### `fmt`

`fmt` is exactly `print ∘ parse` for all three forms, each through its own parser and printer:
`.rxt` through `redextape_core::format_with_width`, which is `format` with the line budget passed in
rather than read off `printer::MAX_WIDTH`; `.tm` through `parse_tm_full` and `print_tm_doc`; `.rxm`
through `parse_rxm_full` and `print_rxm_doc`. Formatting `.tm` and `.rxm` preserves their comments,
which is the whole reason formatting is offered for those two forms at all — `print_tm_with` and
`print_rxm_with`, the printers `emit` writes through, drop every one. **What survives is each
comment's text and the line it sits on — not its column, and not the blank lines around it**, which
is worth knowing before running a command whose headline mode rewrites files in place. A comment
body is trimmed and reprinted as `; body`, so `;x` and `;    x` come back alike; and the printer
decides where blank lines go. Both are choices rather than limitations waiting to
be fixed — they are what make the round trip a fixed point rather than a best effort.

**The formatter writes LF, and normalises a CRLF file to it**, in all three forms; the content is
untouched, and a CRLF file comes back byte-identical to the same file authored with LF. **The
consequence worth knowing is about `--check` rather than about a rewrite**: `redextape fmt --check`
reports a CRLF file as needing a change, and one `redextape fmt` converts it, so the check keeps
failing only while something writes CRLF back, such as a git checkout with `core.autocrlf` or an
editor. Stop that, or keep the file out of the check. `--width` is a line budget only the `.rxt`
printer reads; an explicit `--width` on a `.tm` or `.rxm` input is refused rather than
silently ignored, because those two printers lay out from their own content and have no width to
apply it to. `--form {rxt,tm,rxm}` names the form outright, overriding both the file's extension
and, for standard input, the content sniffing that otherwise identifies it; standard input given no
`--form` is identified by what parses — `parse_tm_full`, then `parse_rxm_full`, falling back to
`.rxt` when neither accepts it. A file that does not parse is reported and left untouched. Every
other file named on the same command line is still processed, and the worst outcome across them is
what sets the exit code.

### Settings

`--deny-warnings` / `--no-deny-warnings` on `lint`, `--width` on `fmt`, and `--encoding` and
`--field-width` on `emit` each override the matching key for one invocation. `emit`'s two keys
apply only to `--lang tm`; a config file setting them does not make `--encoding`'s or `--field-width`'s
rule — an error, not a silent no-op, on any other target — start firing on a command line that works
without the file, because the guard tests whether the *flag* was typed, not what value is in effect. A
config file must never be able to trip *that guard* on an invocation that works without it. It is not
an absolute about config files as a whole: `field-width` pins a width, and a pinned
width can refuse a program auto-fitting accepts, so `field-width = 4` really can turn a working
`emit --lang tm` into an exit `2` — the refusal names the key, so the cause is visible.

**`--ml-currying MODE` on `run`, `emit` and `lint`, and `ml.currying`, choose how an rxML (`.rxml`)
program lowers a function of several parameters.** `curried`, the default, reads `let add a b = a + b`
the way OCaml does: one function per parameter, and `add 1 2` is two calls of one argument each.
`all-at-once` makes `add` one function of two parameters and `add 1 2` one call. A bare name with a
known arity can take fewer arguments (`add 1` returns a function) or pass extra arguments to the
result. A parenthesized name, function parameter or call result gets all the written arguments in
one call: `(add) 1` therefore gives an arity error. Likewise, passing `add` where a one-argument
function is expected can give the diagnostic
`this function takes 1 argument(s) but 2 were supplied`. Both modes give the same value wherever both
typecheck; what differs is the machine. `web/src/examples/map-fold.rxml` gives `9` on every backend
`all-at-once`, where curried its unary and binary TMs stop at `TM_DEFAULT_CAPS`. A source TM that stops at
the cap for a program lowered curried adds one line naming the option: after `run --backend tm`'s error
(exit `1`), `emit --lang tm`'s note (exit `0`), and `--reduce`'s refusal (exit `2`). A `.tm` or `.rxm`
file, `--backend lambda`, any other failure, and an rxML program with nothing to split get no such line.

All-at-once partial applications can generate up to 100,000 syntax nodes per file. If expanding one
would exceed that total, the compiler reports an error at that application.

The flag is refused with exit `2` — ``error: `--ml-currying` applies to rxML source (`.rxml`) only`` —
when no input is rxML, standard input included, since standard input is read as redextape. `lint`
given a mix of inputs takes the flag when one of them is `.rxml` and applies it to those alone. The config
key never refuses anything: an input that is not rxML simply ignores it.

**Discovery walks up from the current directory, checking for the file before checking for `.git` in
each directory, and stops at the first `.git` it crosses.** A repository root normally holds both, so
checking `.git` first would stop one directory short of the file the walk exists to find. `.git` is
tested with `exists()`, not `is_dir()`, because a worktree or a submodule writes it as a *file* — this
repository uses worktrees, so the wrong predicate would fail exactly where it is most likely to be
exercised. Finding no file during discovery is the normal case and is silent. `--config PATH` names a
file explicitly instead of searching, and *that* file being missing is an error, exit `2` — naming a
file that is not there is a mistake, where finding none during discovery is not. `--no-config` skips
discovery and uses built-in defaults. Both flags are global and so appear under every subcommand's
`--help`.

**A config file that cannot be understood stops the run before any work, exit `2`, naming the file,
and the key when the error is about one** — deliberately strict rather than forward-compatible,
because the config's most important key is a CI gate and a typo that silently disarms one is worse
than no config file at all:

    $ redextape lint a.rxt
    error: /repo/redextape.toml: unknown field `deny_warnings`, expected `deny-warnings`
    # exit 2

    $ redextape fmt a.rxt
    error: /repo/redextape.toml: `fmt.width` must be in 20..=1000, got 4
    # exit 2

**`fmt.width` is a budget, not a bound, whether it comes from the flag or the file.** Three constructs
already exceed it, and `redextape-core`'s own property tests assert that they do: a binary chain never
breaks across lines; a parameter list is printed with `join(", ")` and has no width handling at all;
and indentation costs 4 columns per nesting level with no fill rule, so deep enough nesting can
overrun on whitespace alone with nothing else on the line. A narrower width makes all three
bite more often — setting `width = 40` and then seeing a 60-column line is meeting a documented
property, not hitting a bug.

**`--width` is the one flag whose value is not range-checked, and that is deliberate.** `fmt.width`
outside `20..=1000` in `redextape.toml` is refused at exit `2`; the identical value passed as
`--width` is accepted and used exactly as given. Who is affected is the reason: a config value
silently governs every future invocation for everyone who inherits the file, so a bad one is caught
once, strictly, before it can do that, where a `--width` someone types misfires once, visibly, for
the person who typed it, and refusing it would protect nobody who was not already looking at the
mistake. `--width 0`, `--width 1` and `--width 18446744073709551615` all exit `0` and print
degenerate but valid output — every construct over budget, or none of them.

**`--field-width` is range-checked, at the same `0` or `1..=64` its config key uses and the same
exit `2`, and the difference is what a bad value would be told.** A bad `--width` prints degenerate
output once, and what it did is plain to see. Without the check a bad `--field-width` would still be
refused, with no file written, but by core's own range check, as a program too large for the state
ceiling: a message that names neither the flag nor the range, and sends the person who typed it to
look at their program. The check runs before any input is read and names both.

### `run` and compiled files

`--backend {reference,lambda,tm}` chooses the evaluator for a `.rxt` program and is `reference` when
omitted, the tree-walker that `redextape_core::run` already is. The other two lower first — `lambda`
through `lower` and `run_lambda`, `tm` through `run_tm_fitted`, which lowers with `lower_program` —
and then decode the result back to a value. On a program all three can answer for, all three print
the same line, and that agreement is the property the whole project is built on. `--backend tm`
always uses the unary encoding at an auto-fitted width; a program whose values fit only in binary
runs as `emit --lang tm --encoding binary -o p.tm` followed by `run p.tm`.

**`--backend` on a `.tm` or `.rxm` file is an error whatever its value, `reference` included, not a
silent ignore.** The artifact already *is* a
Turing machine or a register-machine program, so there is nothing left to choose, and accepting the
flag would imply otherwise.

**A `.tm` file is runnable because it is self-describing.** Its header carries the encoding, the field
width, the slot count and the result type — exactly what `TmHeader::init` needs to build the initial
tapes and what `run`'s decode needs to read the final ones. A header-less `.tm` still parses, and
`run` still refuses it, with a message saying to re-emit through `redextape emit --lang tm`, which
always writes a header. A machine that does not halt inside `TM_DEFAULT_CAPS` exits `1` and prints
no value: a partial tape that happens to decode is not an answer. One that halts in its `overflow`
state exits `2`, also with no value: a number it stores (a value, an address or a call's return
tag) outgrew the field width its header records, so the tapes hold truncated fields, and the
message says to re-emit it with `redextape emit --lang tm`, which widens the field until everything
fits or writes no file.

**A reduced `.tm` file runs from its own header too.** `emit --reduce` writes one as `version 2`, and
`run` simulates it under the `steps` its header records rather than `TM_DEFAULT_CAPS`'s step count,
which a reduced machine far exceeds, keeping that cap's cell count. A reduced machine that does not
halt within those steps, or that halts in a state that is not an accept state, exits `1`. One that
halts in an accept state has every reduction on its `reduced` line undone, last first, and its tapes
decode as any other file's do. A file whose final tapes fail to
decode as the `result` its own header declares is not one failure but two, with opposite fault
attributions (`DecodeFailure::Mismatch` and `DecodeFailure::BudgetExhausted`). Tapes that contradict
the header's own declared type — a `Bool` slot holding neither `0` nor `1`, a heap pointer out of
range — are a `Mismatch`: a header is a promise about the tapes, and a file that breaks its own promise
is the file's fault, exit `1`. A cyclic heap is caught the same way, but only against its OWN cost: a
cycle reached before the decode's shared budget is exhausted by anything else is a `Mismatch`, exit
`1`, same as above — but a cycle sitting behind an expensive sibling elsewhere in the type is never
even reached once that sibling alone exhausts the budget, and the failure reported is
`BudgetExhausted` like any other, exit `2`. Two files carrying the identical cyclic heap can exit
differently depending only on where in the type the cyclic element sits relative to an expensive one.
Tapes that are consistent with the header but too large to finish decoding within `MAX_DECODE_NODES`
are `BudgetExhausted`: the header may be entirely truthful, and it is this tool's limit that stops the
decode, exit `2`. The same decode refusal under `--backend tm` is always a `2`, for an unrelated
reason: there the type comes from the program's own static inference rather than a file's `result`
header, so there is nothing the file could have lied about.

**A `.rxm` file needs its header for the opposite reason a `.tm` file does.** A `.tm` header carries
the *initial* tapes, so a header-less machine has nothing to run at all. A register-machine listing
runs perfectly well with no header — it is a complete program — the header only names the type its
result register should decode as. So a header-less `.rxm` file parses, validates and would execute
fine; `run` refuses it anyway, before running it, because it would otherwise spend up to
`DEFAULT_CAPS.steps` (five million) reaching an answer it then has no declared type to print. The
refusal points at `redextape emit --lang rxm`, which always writes a `result` header: it writes a
function's type in the form `ty::show` prints, refuses at exit `2` only a result type nested deeper
than `MAX_TY_DEPTH` (64), and writes a free type variable as `Nat`, so `[]` is headered
`result List<Nat>` (a closed list of `t` holds no `t`) and `|x| x` `result (Nat) -> Nat`. A run
that hits one of `DEFAULT_CAPS`'s caps — steps, stack, heap, or the words held in saved call
frames — or that faults, is the program's fault (`1`). A run that finishes decodes its result
against the header's declared type, and that decode has the same `DecodeFailure::Mismatch` /
`DecodeFailure::BudgetExhausted` split `.tm` has, above: a result that contradicts the header's
declared type is a `Mismatch` — the header lied about what the program computes — the program's
fault (`1`), the same attribution `.tm` gives a lying header. A result that is consistent with the
header but whose decode exhausts `MAX_DECODE_NODES` before finishing is `BudgetExhausted` — the
header may be entirely truthful — this tool's limit (`2`).

Both compiled-file readers also stop with exit `2` if a result has more than 512 containers on
a path through its elements and fields, or if instantiating its named types hits the type-work
limit. An enum, tuple or list each adds one level; the length of a flat list adds none. Only the
chosen enum variant's fields are instantiated, so an unused variant cannot consume that budget.

**A header that names a function is checked against how a compiled program lays a closure out.**
Where the type puts a function, the word must address a heap cell whose tail is `nil` or a chain of
cells inside the heap that reaches `nil` without a cycle: the cell holds the closure's tag, the chain
the values it captured. On a `.rxm` file the run's own record of which instruction made each word is
checked too: the word was made by `cons`, the cell's tag by `li` or arithmetic, and each tail by `nil`
or `cons`. So a `.rxm` header that calls a `Nat` or `Bool` result a function, or a list of lists or
of functions, is a `Mismatch`, exit `1`. Neither tag nor captured value is read, and some lies pass,
printed as `<fn>`: a list of `Nat`s or `Bool`s, whose cells are laid out and made as a closure's are
(`[1]` is a closure with tag 1 that captured nothing); on a `.tm` file, any word that addresses such a
cell, since a tape keeps no record of what made a word; and on either, a function's arity, which no
cell holds.

**`.rxlambda` is deliberately not a `run` input.** A bare λ term carries no result type, and both
non-reference decoders are type-directed, so there would be nothing to decode against; `run`
refuses one at exit `2` before reading it. `emit --lang lambda` writes those files for
`parse_lambda` and for an editor's grammar to read, not for this command.

### `emit`

Output goes to stdout unless `-o` names a file, so `emit` composes with a pipe. `--encoding
{unary,binary}` selects the tape encoding and applies to `--lang tm` only; passing it anywhere else
exits `2` rather than being a silent no-op. `--field-width CELLS` pins the TM tape field width instead
of auto-fitting; it is `--lang tm`-only under the same rule, for the same reason — a config file or a
flag must not be able to change what a non-`tm` invocation does. Omitting it auto-fits, which is
today's behaviour and starts narrow and widens on overflow; a pinned width skips that search entirely
and can therefore refuse a program auto-fitting would have accepted, at the same exit `2` the encoding
section below shows — but with a *different message*, because on a pinned run `MAX_FIELD_WIDTH` was
never attempted and `--encoding binary` is not the remedy. The pinned refusal names the width it
actually tried and the setting that chose it; the two are written out at the end of this file.

`--reduce STAGES` writes the machine after the reductions it lists — `fold`, `single-tape` and
`two-symbol`, comma-separated, in that order and each at most once — and is `--lang tm`-only under the
same rule:

    redextape emit p.rxt --lang tm --reduce fold,single-tape,two-symbol -o p.tm

The reduced machine is run before anything is written: it must halt in an accept state within
1,000,000,000 steps, and its tapes, with every reduction undone, must decode to the value the fitting
run computed. Otherwise `emit` exits `2` and writes no file, and it does the same when the fitting run
itself hit `TM_DEFAULT_CAPS`, since there is then no value to check against. The file it writes is a
`version 2` `.tm`, whose `tape` lines are the reduced machine's own initial tapes, with a `reduced`
line recording what undoing each reduction needs and a `steps` line recording how many steps that
check took. `redextape run` takes it like any other `.tm` file; see `run` above.

| target | what it writes | can `redextape` read it back? |
|---|---|---|
| `tm` | a complete self-describing machine, header included | yes — `parse_tm_full`, and `redextape run` |
| `lambda` | the λ-calculus lowering of the program | yes — `parse_lambda` |
| `rxm` | the register-machine lowering, with a `result` header, a type variable as `Nat` | yes — `parse_rxm`, and `redextape run` |

**All three emitted forms read back, and two of the three are also runnable from the command line.**
The `.rxm` listing opens with a comment naming its parser, `parse_rxm`. `run` dispatches on
extension among a `.tm` machine, a `.rxm` listing, and `.rxt` (or stdin) source, so

    $ redextape emit p.rxt --lang rxm -o p.rxm && redextape run p.rxm

is the second of the two artifact forms `run` executes — `.tm`'s pair, below, is the first: compiled
to the register machine, written to disk, read back by a parser that shares no code with the
compiler, executed, and decoded — the same value the tree-walker gives. `.rxlambda` remains the one
form `run` does not take; see above.

`--lang tm` goes through `run_tm_described` — or through `run_tm_described_at` when a width is pinned,
which is the same single attempt with the search skipped — rather than a bare lowering, because those
are what produce a `TmHeader`. It costs a bounded simulation, and it is what makes the emitted file
runnable:

    $ redextape emit p.rxt --lang tm -o p.tm && redextape run p.tm

**A machine is written only when the fitting run's values fit.** If they do not, `emit` refuses and
writes no file (see below). If the fitting run instead hits `TM_DEFAULT_CAPS`, the file IS written and
`emit` exits `0` with a note on stderr: a header records the initial tapes and the decoding recipe,
never the answer, so the file describes exactly the machine that was built — it will simply meet the
same cap when `run` simulates it.

Those two commands are the project's oracle written out in a shell. The program is compiled all the
way down to a Turing machine, written to disk, read back by a parser that shares no code with the
compiler, simulated, and decoded — and the value that comes out is the one the tree-walker gives.

### The `2`s that are not bugs

**A function-typed result is a value on every backend, and only `--backend lambda` can show it.**
`--backend reference` and `--backend tm` print `<fn>`: the interpreter holds a closure and the tape
holds the closure's heap cell, and neither holds anything another backend could name the function by.
`--backend lambda` prints the function's normal form, since a function is a value in the
λ-calculus. `emit --lang tm` and `emit --lang rxm` write the function's type on the file's `result`
line (`result (Nat) -> Nat` for `g` below), and `run` on that file prints `<fn>` as `--backend tm`
does. A one-line program shows all four:

    $ redextape run g.rxt                    # g.rxt is `let g = |x| x; g`
    <fn>

    $ redextape run g.rxt --backend lambda
    λx. x

    $ redextape run g.rxt --backend tm
    <fn>

    $ redextape emit g.rxt --lang rxm -o g.rxm && redextape run g.rxm
    <fn>

The `2`s around a function are this tool's limits, not the program's fault. `--backend lambda`
prints a normal form whole or not at all: past `MAX_NORMAL_FORM_BYTES` (65,536 bytes) it exits `2`,
and a function whose body recurses, returned unapplied, can have no normal form and then stops at a
reduction cap with exit `1`, usually `MAX_TERM_DEPTH`, since each unfolding nests the term deeper;
the message names the cap that fired. A builtin named on its own, as in `head`, is a function to the
reference backend, but `--backend tm` has no lowering for a builtin used as a value and exits `2`.

**`--lang lambda` refuses a program that has no λ lowering**, at exit `2` and with no file, as
`run --backend lambda` does. One such program has a closure that changes a variable it captured;
another has a literal above 2,998, whose Church numeral is deeper than the λ reducer will step:

    $ redextape emit p.rxt --lang lambda    # p.rxt is `2999`
    error: this program has no lambda lowering: the λ backend does not support a literal above 2,998 (this one is 2999)
    # exit 2

### A pinned field width

Auto-fitting widens the field and retries; `MAX_FIELD_WIDTH` is where it stops, and unary at that
width holds values up to 63. A machine built past that point halts in its `overflow` state with
truncated fields on its tapes, which `run` refuses, so `emit` writes no file rather than one with no
answer in it. The binary line above is the proof it is the encoding rather than the program that
could not express the answer.

`run --backend tm` meets the same wall at the same exit `2`. It always runs unary, so its message
points at the binary emit:

    $ redextape run p.rxt --backend tm
    error: a number the machine stores (a value, an address or a call's return tag) exceeded the widest tape field this encoding has (64 cells, `MAX_FIELD_WIDTH`)
      the program is fine; `--backend tm` runs it under unary
      `redextape emit --lang tm --encoding binary` packs a far larger value into the same field, and `redextape run` runs the file it writes
    # exit 2

**A PINNED width refuses with a different message, because a different thing went wrong.** Above, the
search really did reach 64 cells and the encoding is what ran out. Pinned, 64 was never tried at all —
so the message names the width that *was*, and the setting that chose it:

    $ redextape --no-config emit q.rxt --lang tm --field-width 4    # q.rxt is `40 + 2`
    error: no machine was written: a number the machine stores (a value, an address or a call's return tag) does not fit a 4-cell tape field, which is where `--field-width 4` pinned it
      the program is fine — but the machine would halt in its `overflow` state, and `redextape run` would find no value on its tapes and exit 2
      raise `--field-width`, or drop it and let the search fit one: auto-fit starts at 4 cells and doubles to at most 64 (`MAX_FIELD_WIDTH`)
    # exit 2

With `field-width = 4` in `redextape.toml` and no flag typed, the same program hits the same wall — and
the remedy is in a file the user may not have written, so the message says which key:

    $ redextape emit q.rxt --lang tm
    error: no machine was written: a number the machine stores (a value, an address or a call's return tag) does not fit a 4-cell tape field, which is where the config file's `emit.field-width = 4` pinned it
      …
      raise `emit.field-width`, set it to 0 to auto-fit, or override it for this run with `--field-width`: auto-fit starts at 4 cells and doubles to at most 64 (`MAX_FIELD_WIDTH`)
    # exit 2

`--encoding binary` is deliberately *not* offered on either: it does not lift a pin. Measured on this
same program, `--encoding binary --field-width 4` refuses exactly as unary does, and
`--encoding binary --field-width 8` emits — the width is what had to move.
