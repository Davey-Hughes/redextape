# tree-sitter-redextape

A tree-sitter grammar for the redextape mini-language — the `.rxt` source form that
`crates/redextape-core` parses. Scope `source.rxt`, file extension `.rxt`.

## What this is for

**The web app's source editor, and external editors.** `web/src/colour.ts` loads this grammar's
committed `tree-sitter-redextape.wasm` and `queries/highlights.scm` through `web-tree-sitter`, and
the source editor is coloured from them. The Plan 7 part 3 design
(`docs/superpowers/specs/2026-09-20-plan7-part3-editor-intelligence-design.md` §6.1) gives the
reasons. `redextape_core::analysis::classify_source` colours nothing in `web/`; it stays the
authority the differential below holds this grammar to.

Neovim, Helix, Zed and Emacs cannot call into `redextape-core` at all. `redextape-lsp` reaches
Neovim over those same front ends — but with diagnostics, formatting, hover, completion, rename and
navigation, and it advertises **no semantic tokens**, deliberately: these grammars already colour all six
forms there, and a server answering the same question would compete with them rather than complete them. So
colour in an external editor is still a grammar or nothing.

## What it is NOT, and may never become

**This grammar is not authoritative, and it may never lower a CST into Core.** The hand-written front
end in `crates/redextape-core` — lexer, Pratt parser, Hindley–Milner inference — stays the semantic
source of truth, and since 2026-08-19 it owns the canonical printer as well
(`redextape_core::format` and `format_with_width`; `redextape fmt` calls the second). Any
disagreement this grammar introduces is therefore **cosmetic by construction**: it can produce a
wrong colour and it cannot produce a wrong program.

That constraint is the roadmap's, not this file's — *never maintain two authoritative grammars*. The
lane it fixes is highlighting. Deliberately absent, each for a stated reason
(`docs/superpowers/specs/2026-08-20-tree-sitter-grammars-design.md` §12):

- **no `locals.scm`** — a scope resolver is a semantic claim, and this project already has one in
  `typeck`. A second would be the closest thing here to the two authoritative grammars the roadmap
  forbids.
- **no `injections.scm`** — no form embeds another.
- **no folds, no indents** — §12's reason is that nothing in the Rust tree has an opinion about
  either to check one against. That reason does not hold for indents: `redextape fmt` indents a
  block's body four spaces (see the Helix section). No indent query has been written against that
  layout; §12 calls indents addable later if an editor user asks.

"Cosmetic by construction" is a claim rather than a guarantee, which is why the next section exists.

## How it is checked

`crates/redextape-grammar-check` compiles the committed parser through `cc` and compares **every
highlight capture against `classify_source`, span for span**. The direction is fixed: `classify_source`
is the authority and the check has no opinion of its own, so a divergence is always a defect in
`grammar.js` or `queries/highlights.scm`.

```
cargo nextest run -p redextape-grammar-check
```

Three layers, none of which is the same evidence twice: `tree-sitter test`, which
`scripts/check-all.sh` runs, and two in this crate.

| layer | what it does |
|---|---|
| `tree-sitter test` | eighty-one tree-shape cases under `test/corpus/`, for structure the differential cannot see |
| `mini::CORPUS` in `src/mini.rs` | forty-six hand-written programs, including type annotations, early exits, `loop` with `break` values, list loops, ranges, compound assignment, `match`, `panic`, `assert`, variant patterns, `if let`, `while let`, struct patterns, unary `-`, negative integer patterns, type aliases, range patterns, `name @ pattern`, `let … else`, `?`, loop labels and exits in a head — compared span for span |
| `tests/generated.rs` | proptest over `arb_expr_over`, 256 generated programs per run, same comparison |

A fourth runs in a browser, against the artefact `web/` loads. The crate above compiles `parser.c`
through `cc` and has no wasm build, so the two sides meet in a file: `tests/golden.rs` checks this
grammar's fixtures against `classify_source`, and holds `grammars/capture-golden.json` equal to the
captures this crate computes for them (it rewrites the file only under `REDEXTAPE_WRITE_GOLDEN=1`).
`web/tests/browser/grammar-differential.test.ts` loads the committed `tree-sitter-redextape.wasm`
under `web-tree-sitter`, collapses its captures with the app's own `colourSpans`, and compares them
with that file. Of the four layers, it is the only one that reads the `.wasm` itself.

Malformed input is refused before comparison rather than compared leniently: `compare()` fails on any
source whose tree contains an ERROR node. That guard is load-bearing and not tidiness. `classify_source`
recovers from garbage by dropping it, and a grammar that parks the same garbage in an ERROR node drops it
too — so on `let x = @@@;` the two sides agree on all four spans and a comparison without the guard
returns `Ok` on input that does not parse.

**One gap, stated rather than left to be discovered.** `@function.call` and `@variable` both project to
`TokenClass::Ident`, so the check asserts *that* a span is an identifier and never *which kind* — a
grammar capturing every identifier as a call would pass. The finer captures are what make highlighting
good in an editor, and they rest on `tree-sitter test` and on review. Design §6.1 prices the two ways to
close it and says why neither was taken.

## Regenerating

`src/parser.c`, `src/grammar.json` and `src/node-types.json` are **committed**, and
`scripts/check-all.sh` regenerates them on every run and fails if what is committed differs from what
`grammar.js` produces. So a `grammar.js` edit is not finished until the regenerated `src/` is staged
alongside it.

```bash
scripts/setup-dev.sh                      # installs the pinned CLI to .tools/ (git-ignored)
cd grammars/tree-sitter-redextape
../../.tools/tree-sitter generate
../../.tools/tree-sitter test
```

**The CLI version is pinned to v0.25.10 and the pin is load-bearing in three directions.**

- It is deliberately **not** the newest release. Binaries from v0.26.1, the first 0.26 release, on
  need **GLIBC_2.39** and this project's CI runner has **2.35**; every published Linux asset for
  those releases is the same glibc build and no musl variant exists, so none of them can run there.
  Building 0.26 from source is not a way around it either — the CLI vendors QuickJS through
  `bindgen`, which needs libclang, also absent. v0.25.10 needs only GLIBC_2.34 and produces
  byte-identical `grammar.json` and `node-types.json` at ABI 15. **Do not bump this until the runner
  image has glibc 2.39+.**
- It is not read off a locally installed `tree-sitter-cli-git` build, which reports the version it is
  heading toward rather than a released one; CI downloads a released binary, so a version with no
  release yet would fail there.
- **`tree-sitter.json` must be present.** Without it the released CLI prints a warning and *silently*
  generates ABI 14 instead of 15. The `tree-sitter` Rust crate would still load that parser —
  `Cargo.lock` pins it at 0.27.1, which accepts ABI 13 to 15 — so what fails is the unit test
  `mini::tests::abi_version_is_pinned`, which asserts 15 and says ABI 14 means `tree-sitter.json`
  was not picked up. The file is not decoration — it is what makes the pin reproducible.

`scripts/setup-dev.sh` installs the pinned binary into a repository-local `.tools/` rather than trusting
whatever `tree-sitter` is on `$PATH`, and `check-all.sh` prefers it and asserts `--version` reads
`0.25.10`. A different build regenerates different output and would redden the staleness
check while the work was in fact correct.

## Installing it in an editor

<!-- BEGIN shared: mirror-preamble -->
### Read this before any snippet: use the public mirror, not the address in `tree-sitter.json`

`tree-sitter.json` records `https://git.daveynet.xyz/davey/redextape`, which is where this project
actually lives — and **no editor can fetch it.** Re-measured 2026-08-27, unchanged from when this
section was first written on 2026-08-21:

```
$ curl -sS -o /dev/null -w '%{http_code}\n' \
    'https://forge.daveynet.xyz/davey/redextape/info/refs?service=git-upload-pack'
401

$ curl -sS 'https://git.daveynet.xyz/davey/redextape/info/refs?service=git-upload-pack' | wc -c
0
```

`forge.daveynet.xyz` is the HTTP git host and refuses anonymous access outright, which is the honest
failure. `git.daveynet.xyz` is the **SSH** clone host; over HTTPS it answers the ref advertisement with
**HTTP 200 and a zero-byte body**, which git reads as *a repository with no refs* — `git ls-remote` exits
`0` and prints nothing. **That is a silent empty, not an error**, and an editor pointed at the HTTPS
`git.` URL reports something unhelpful rather than "you are not authorized".

**So every snippet below names the public GitHub mirror instead**, which needs no credentials at all:

```
$ curl -sS -L -o /dev/null -w '%{http_code}\n' \
    https://github.com/Davey-Hughes/redextape/archive/main.tar.gz
200
```

**The mirror is a mirror, and `tree-sitter.json` is not wrong to keep pointing past it.** Pull
requests, CI and the roadmap live on the Forgejo instance; GitHub carries a copy of the refs so that
an editor has something to fetch. If you have a key on the instance,
`ssh://git@git.daveynet.xyz/davey/redextape.git` is the same tree and works too.
<!-- END shared: mirror-preamble -->

<!-- BEGIN shared: neovim-intro -->
### Neovim — nvim-treesitter

**If you use lazy.nvim, the whole configuration is one line.** This repository ships its own
`plugin/redextape.lua`, and lazy sources `plugin/**/*.lua` from a plugin's root directory when it
loads that plugin:

```lua
{ "Davey-Hughes/redextape", lazy = false }
```

That registers all six grammars, claims the six extensions, **and starts the highlighter** — which
is a separate thing that nothing else does. Neovim auto-starts treesitter only for its own bundled
filetypes, and nvim-treesitter's `main` branch ships no `FileType` autocmd, so a parser can be
installed and a filetype set and the buffer still open with no colour at all.

It also starts the language server when it finds a `redextape-lsp` binary, in the checkout's
`target/release/` or on `PATH`. When it finds neither, it shows a warning at every startup naming
the commands that build one. Highlighting works either way.

`.rxt`, `.rxc`, `.rxml`, `.rxlambda` and `.rxm` are claimed by extension. `.tm` is claimed by **sniffing the
buffer**, because Neovim already maps it to `tcl`: a `.tm` file becomes `redextape_tm` when its text
looks like a TM machine or its path has a directory named `redextape`, and otherwise keeps the
filetype it had. `lazy = false` is required — filetype registration has to happen at
startup, and a lazy-loaded spec would not register this project's extensions until something had
already loaded it. Then, once:

```vim
:TSInstall redextape redextape_c redextape_ml redextape_rxm redextape_lambda redextape_tm
```

**That one line requires nvim-treesitter's `main` branch**, and the next paragraph explains why that
is a real fork in the road rather than a version number. `plugin/redextape.lua` uses `main`'s
registration API and `main`'s `User TSUpdate` event, neither of which exists on `master`; on `master`
the autocmd never fires, no parser is registered, and the filetype mappings still apply — leaving the
six extensions claimed with nothing to parse them. **If you are on `master`, skip the one-liner and
use the hand-written block below.**

**Everything below is for everyone else** — `master`, a different plugin manager, or nvim-treesitter
driven by hand. It is close to what `plugin/redextape.lua` does but not the same, and the
differences worth knowing before you copy it are these: no block starts the highlighter or the
language server, the `master` blocks use filetype names of their own, and the TM grammar's blocks
claim `.tm` **unconditionally by extension**, which is simpler and takes every such file on your
machine away from `tcl`. If you want colour you need a `FileType` autocmd calling
`vim.treesitter.start()` as well — see the end of this section.

**nvim-treesitter's `main` branch does not clone.** Its installer strips a trailing `.git` from
`url`, builds `<url>/archive/<revision>.tar.gz`, and fetches that with `curl`, then expects the
archive to expand to a directory named `<repo>-<revision>`. GitHub's archive endpoint matches that
shape exactly — including stripping a leading `v` from a tag — which is why the snippets below work.
It also means each of the six grammars downloads the whole repository separately.

nvim-treesitter has **two live branches that are incompatible plugins sharing a name.** `main` is
the current rewrite and needs Neovim 0.12+; `master` is frozen and supports Neovim 0.10 and 0.11.
Pick the one you have installed — the `install_info` field sets are different, and fields from one
are silently ignored by the other.
<!-- END shared: neovim-intro -->

**`main` branch:**

```lua
vim.api.nvim_create_autocmd("User", {
  pattern = "TSUpdate",
  callback = function()
    require("nvim-treesitter.parsers").redextape = {
      install_info = {
        url = "https://github.com/Davey-Hughes/redextape",
        location = "grammars/tree-sitter-redextape",
        queries = "grammars/tree-sitter-redextape/queries",
        -- revision = "<commit sha>",   -- optional; pins the grammar
      },
    }
  end,
})

vim.filetype.add({ extension = { rxt = "redextape" } })
```

Then `:TSInstall redextape`.

**`queries` is resolved against the repository root, not against `location`** — `install.lua` joins it to
the clone directory while `location` is applied separately to the compile directory. Writing
`queries = "queries"` therefore points at a `queries/` that does not exist at the root of this repository,
and the failure is that highlights simply do not get installed. Hence the full path above.

Naming the filetype `redextape`, the same as the parser, is what lets `vim.filetype.add` stand alone; a
different filetype name would need `vim.treesitter.language.register("redextape", "<filetype>")` as well.

**`master` branch:**

```lua
local parser_config = require("nvim-treesitter.parsers").get_parser_configs()
parser_config.redextape = {
  install_info = {
    url = "https://github.com/Davey-Hughes/redextape",
    files = { "src/parser.c" },
    location = "grammars/tree-sitter-redextape",
    branch = "main",
  },
  filetype = "rxt",
}

vim.filetype.add({ extension = { rxt = "rxt" } })
```

**`branch = "main"` is required.** Without it `master` asks GitHub for `archive/master.tar.gz`,
which GitHub redirects to `main`, and the install then fails because the archive has no
`redextape-master` directory to move.

`master` has no `queries` field and `:TSInstall` does not copy query files, so copy
`queries/highlights.scm` to `queries/redextape/highlights.scm` somewhere on your `runtimepath` yourself.

<!-- BEGIN shared: filetype-autocmd -->
**One more step the snippets above do not include.** Installing a parser does not turn highlighting
on. Neovim auto-starts treesitter only for its own bundled filetypes — lua, markdown, help, query —
and nvim-treesitter's `main` branch ships no `FileType` autocmd of its own, so without something
like this the buffer opens with the right filetype, a working parser, and no colour. (`master` has
one, in its `highlight` module, which runs only once you enable that module.) The pattern names the
filetypes of both branches' blocks:

```lua
vim.api.nvim_create_autocmd("FileType", {
  pattern = {
    "redextape", "redextape_c", "redextape_ml", "redextape_rxm", "redextape_lambda", "redextape_tm", -- `main`
    "rxt", "rxc", "rxml", "rxm", "rxlambda", "tm", -- the `master` blocks
  },
  callback = function(args) pcall(vim.treesitter.start, args.buf) end,
})
```

This was measured rather than assumed, by a check that does not supply this autocmd itself: a check
that does is testing the harness.
<!-- END shared: filetype-autocmd -->

### Helix

In `~/.config/helix/languages.toml`, which merges over the shipped one:

```toml
[[grammar]]
name = "redextape"
source = { git = "https://github.com/Davey-Hughes/redextape", rev = "<commit sha>", subpath = "grammars/tree-sitter-redextape" }

[[language]]
name = "redextape"
scope = "source.rxt"
file-types = ["rxt"]
comment-tokens = "//"
indent = { tab-width = 4, unit = "    " }
```

Then:

```bash
hx --grammar fetch && hx --grammar build
```

`grammar` is omitted from `[[language]]` on purpose — it defaults to `name`, and both are `redextape`.
`comment-tokens` is the current key; `comment-token` singular still works as a back-compat alias. The
four-space `indent` is not a preference: it is what `redextape fmt` emits, checked by running it rather
than read off the printer's source, so an editor configured this way and the canonical printer will not
fight each other.

Helix looks for queries in its runtime directory, so copy `queries/highlights.scm` to
`~/.config/helix/runtime/queries/redextape/highlights.scm`. `hx --health redextape` will tell you whether
it found both the grammar and the highlights.

### Zed

**Zed can install a grammar from a subdirectory. The key is `path`, and it is undocumented.** The design
for this slice flagged Zed's subdirectory support as unverified and named a mirror repository as the
fallback; that fallback is **not needed**. Verified 2026-08-21 by reading Zed's own source rather than its
docs, because its docs page for language extensions shows only `repository` and `rev` and does not mention
the key at all:

```rust
// zed-industries/zed, crates/extension/src/extension_manifest.rs
pub struct GrammarManifestEntry {
    pub repository: String,
    #[serde(alias = "commit")]
    pub rev: String,
    #[serde(default)]
    pub path: Option<String>,
}
```

`extension_builder.rs` clones the repository and then joins `path` before looking for `src/parser.c`.
Two shipped extensions rely on it — `zed-extensions/ocaml` uses `path = "grammars/ocaml"` and
`path = "grammars/interface"` from a single repository, and `zed-extensions/php` uses `path = "php"`.

Zed has no equivalent of nvim's `install_info`: a grammar is installed by *an extension*, so this is a
small repository of its own rather than a config block.

```
redextape-zed/
├── extension.toml
└── languages/
    └── redextape/
        ├── config.toml
        └── highlights.scm
```

`extension.toml`:

```toml
id = "redextape"
name = "redextape"
description = "redextape mini-language support."
version = "0.1.0"
schema_version = 1
authors = ["davey"]
repository = "https://github.com/Davey-Hughes/redextape"

[grammars.redextape]
repository = "https://github.com/Davey-Hughes/redextape"
commit = "<full 40-character commit sha>"
path = "grammars/tree-sitter-redextape"
```

`languages/redextape/config.toml`:

```toml
name = "redextape"
grammar = "redextape"
path_suffixes = ["rxt"]
line_comments = ["// "]
```

Install it with `zed: install dev extension` from the command palette, pointed at that directory.

Three things about the Zed route that are worth knowing before you take it:

- **`commit` is an alias for `rev`, which takes a full 40-character commit SHA or a branch name,
  not a tag.** Zed runs `git fetch --depth 1 origin <rev>` and then `git checkout <rev>`; fetching a
  tag by name stores no tag ref, so the checkout fails. Fetching by SHA needs the server to serve an
  unadvertised object. If your host refuses, give a branch name.
- **The queries live in the extension, not in the grammar.** Zed reads
  `languages/redextape/highlights.scm` from the *extension* repository, so
  `grammars/tree-sitter-redextape/queries/highlights.scm` has to be copied across — and it will drift
  from this one unless someone keeps it in step. Nothing in this repository's CI can see that copy.
- **Zed's capture vocabulary is not identical to the standard one.** Expect to adapt the copy rather than
  paste it verbatim, and note that when you do, it is no longer the file
  `crates/redextape-grammar-check` checks.

The grammar table key must be `snake_case`; `redextape` qualifies.

## What the grammar covers

`grammar.js` is 604 lines. Statements: `let` (with `mut` and an optional `: T`, or any pattern but a bare name, and an optional `else` block), `fn` (with
optional `<T, …>` type parameters, parameters that are names or tuple, parenthesized, struct or `name @` patterns, parameter
types and `-> R`),
`struct` declarations (with optional type parameters and `name: T` fields), `while` and `while let`, `for` with a name or a pattern over a list or
a range (`..` or `..=`), each with an optional `'name:` label, assignment (`=` or `+=`, `-=`, `*=`, `/=`, `%=`) to a name or a field path,
expression statements, `assert` with a condition and optional string message, `enum` declarations (with optional type parameters and variants), `type` aliases, `if`, `match` and `loop` statements
with no `;` after them (including grouped `match` statements), and blocks.
Expressions: non-associative ranges (`..` and `..=` below `||`), binary operators (`||`, `&&`,
comparisons, `+`, `-`, `*`) with the front end's precedence,
prefix `!` and `-`, calls, method calls (UFCS chains), `if` and `if let` with or without `else` and `else if` chains,
`loop` blocks with an optional label, `break` and `return` with or without a value, `continue`, a label after `break` or
`continue`, `match` with arms, guards and patterns (literals including negative integers, ranges
of numbers or characters (`0..=9`, `'a'..'f'`), names, `name @ pattern`, tuples, lists with a `..` or `name @ ..` rest, enum variants with their fields, struct patterns
(`P { x, y: p, .. }` and `E {}`), `|` alternatives and parentheses), closures (`|x| …` and
`|| …`), list literals, tuples of
two or more parts, `.0` projections on a number token, `.name` field reads, `?` (`try_expression`), struct literals
(`P { x: e, y, ..base }`, which a name in an `if`, `while`, `for` or `match` head does not start, so a
literal there is grouped unless inside a closure body or another nested expression that resets the head),
parenthesized expressions, `panic` with a string message, `Type::Variant` paths (`scoped_identifier`, called or bare), identifiers, numbers,
booleans, and string and character literals, each one token with its escapes inside it. A closure's
parameters take patterns and optional types as a `fn`'s do. Types: a name (`type_identifier`, `_` included), a
`generic_type` such as `List<Nat>`, a `tuple_type` of two or more parts, a `function_type` `fn(A, …) -> R`
with its result required, and a `parenthesized_type` for grouping. `//` line comments are `extras`, so they
may appear anywhere.

**A `>=` closing a type's arguments differs in captures.** In `let xs: List<Nat>= []` the real
lexer takes `>=` as one token and `closing_angle` splits it; this grammar lexes `>` and `=` separately.
The tree is right, but there are two captures where `classify_source` gives one span, so the corpora
spell it `List<Nat> = []`.

**The editor grammar takes patterns the parser refuses.**

| The grammar takes | The parser wants |
|---|---|
| a range between a number and a character (`0..='a'`), or an empty one (`9..=0`) | two numbers or two characters, with something between them |
| a `_` before an `@` (`_ @ 5`, and `_ @ ..` in a list) | a name before the `@` |
| a name before a struct pattern's rest (`P { n @ .. }`) | `..` alone |
| any pattern in a parameter's parentheses, or under its `@` (`\|(5)\| 1`, `\|n @ 5\| n`) | a name, `_`, a tuple or a struct |
| any pattern as the variable of a range loop (`for n @ m in 0..3 {}`, `for (a, b) in 0..3 {}`) | one name |
| a negative number below every `Int` (`-9223372036854775809`) | one an `Int` can hold |

It also takes a number of any size, in a pattern or anywhere else, where the lexer refuses one above
18446744073709551615.

**The editor grammar also accepts two invalid uses of `_`.** It treats `_` as a `type_identifier`,
so it highlights `fn f<_>() { 1 }` and `let x: _<Nat> = 1;`. The front-end parser rejects both:
`_` is a placeholder type, not a declared parameter or a name that can take type arguments.

**The editor grammar takes these forms of `let … else` and the parser refuses them.** A name with `mut` or
a type before `else`, as in `let mut x = 1 else { return; };`; a value that ends in `}` with no parentheses
around it, as in `let 1 = { 1 } else { return; };`; one joined by a bare `&&` or `||`, as in
`let true = a && b else { return; };`; and, with or without an `else`, a single pattern in parentheses that is
not a `|` one, as in `let (x) = 1;`. Whether the `else` block leaves is the type checker's question, as
whether a `?` stands in a function is.

**It accepts some labels the parser refuses.** `break 'a: loop { }`, where the parser wants the loop in
parentheses, a keyword, `type`, `_` or `static` as a label (`'loop: loop { }`, `'type: loop { }`, `'_: loop { }`,
`'static: loop { }`), and a value after a labelled `continue`, as in `continue 'a (3)`, which reads as a
call. Whether a loop of the name is in reach is no question of syntax, so the grammar takes any label after
`break` or `continue`. A `label` token is a quote and a name with no closing quote: the longer match keeps `'a'` a `char`.

`word: $ => $.identifier` is set, which is what keeps a keyword-prefixed name from lexing as a keyword —
`let iffy = 1; let letter = 2;` parses as two `let_statement`s with `identifier` names, checked with
`tree-sitter parse` rather than assumed.

**`type` is the one word that is a keyword and a name.** The lexer makes it the keyword only before an
identifier, while `word` reads it as one wherever a `type_alias` can stand, `type + 1` included. So the
rules that take a name there take `'type'` too, aliased to `identifier` or `type_identifier`: values,
patterns, parameters, a field pattern, the name before an `@`, a list's rest, a path's type, a struct
literal's and a struct pattern's name, a `let`'s name and an assignment's target.
`test/corpus/type_aliases.txt` has a case for each. The grammar also takes `type _ = Int;` and
`type L = List<_>;`, and an alias inside a block, as the front-end parser does; the type checker refuses all
three.

A **bare block is a legal callee, receiver and while-condition** — `{ f }(1)`, `{ f }.m(1)` and
`while { a } { b }` all parse, because `parse_postfix` in the hand-written parser accepts them.
Excluding blocks from those positions would turn all three into ERROR nodes, and the differential
would not see it, because no program in `mini::CORPUS` puts a block in those positions.
`test/corpus/expressions.txt` pins all three.

**An `if` without `else` can have a different editor tree.** The parser ends
such an `if` at its brace, so `if c { x = 1; } (1, 2)` is two items; the grammar takes the parentheses
as a call on the `if`. Likewise, `if c {} || 1` is followed by a closure in the parser and is one
binary expression in the grammar. The two readings use the same token classes; the capture golden
checks the tuple case. Tree-sitter also accepts invalid exit expressions such as `continue (1)`,
`return + 1`, `return ?` and `break ?`; the hand-written parser supplies the diagnostics.

**An exit in the head of an `if`, `while`, `for` or `match` ends at the `{` of the body in both.** `if break { }`,
`while return { }`, `while return x { }`, `'a: loop { if break 'a { } }` and `while continue { }` need no parentheses.
A `break` whose value ends in a name or in a bare exit does here: `while break x { }` is an error, since the grammar
reads `x { }` as a struct literal, and `redextape fmt` writes `while (break x) { }`. Where such a value starts with `-`
or `(` it is no error but another tree: `if break -x { }` is read as `break - x`, and `while break (a) >= c { }` as a
call of `break`. The grammar can tell the body from a block that is the exit's value only by what follows. Where two
blocks follow, as in `if break { f(); } { g(); }`, it takes the first as the value, and the parser takes it as the
body. The two readings use the same token classes. The grammar also takes `if break { 1 } + 1 { }`, which the parser
refuses, and `redextape fmt` keeps the parentheses in `if (break { 1 } + 1) { }`. Both want them around a closure whose
body ends in a name, as in `match (|| x) { _ => 1 }`.

**Parentheses can hide an `if` or `loop` statement from Tree-sitter.** The hand-written parser discards
grouping around either, so `(if true { 1 } else { 2 }) 3` runs as an `if` statement followed by `3`, and
`(loop { break; }) 3` and `('a: loop { break 'a; }) 3` as a `loop` followed by it. The editor grammar
recognizes such a statement with no `;` only when it starts with its keyword or its label, and marks that
trailing `3` as an error. Add `;` after the parentheses to make the statement boundary
explicit for both parsers. The formatter emits this boundary as a semicolon.

**A grouped braced match arm can have a different editor tree.** In `0 => ({ 1 }) (x) => 2`,
the source parser treats `(x)` as a call on `({ 1 })` and reports the missing comma at `=>`.
The editor grammar parses `(x) => 2` as a second arm without an error. The two differ in the same way over
`0 => ({ 1 }) -1 => 2`, which the parser reads as a subtraction. The formatter keeps the comma before a
pattern that opens with `(` or `-`.

**`|x||y| x` is two closures in both.** The real lexer always takes `||` as one token, as Rust's does,
and the parser splits it where a closure's parameter list closes, as rustc's does: the first `|` closes
`x`'s list and the second opens `|y|`. `classify_source` reads tokens, so it calls that `||` an operator;
the grammar takes it as one token too, so the two colour it alike, and the inner `closure` node starts at
it. `mini::CORPUS` and `test/corpus/expressions.txt` pin it.

**Seven field names are load-bearing for `queries/highlights.scm`**, so renaming one means editing both
files and rerunning the differential: `call_expression` `function:`, `method_call` `method:`,
`function_definition` `name:`, `parameters` `parameter:`, `scoped_identifier` `type:`/`name:` and `variant`
`name:`. The grammar defines more fields than that —
`let_statement` `name:`/`type:`/`pattern:`/`value:`/`alternative:`, `try_expression` `value:`, `tuple_pattern` `name:`, `function_definition`
`type_parameters:`/`return_type:`/`body:`, `parameters` `type:`, `type_parameters` `parameter:`,
`generic_type` `name:`, `function_type` `return_type:`,
`assignment` `target:`/`value:`, `while_statement` `label:`/`condition:`/`body:`, `for_statement`
`label:`/`variable:`/`list:`/`body:`, `loop_expression` `label:`/`body:`, `break_expression` `label:`/`value:`,
`continue_expression` `label:`, `range_expression` `start:`/`end:`, `if_expression`
`condition:`/`consequence:`/`alternative:`, `method_call` `receiver:`, `field_expression`
`value:`/`field:`, `closure` `body:`, `assert_statement` `condition:`/`message:`, `panic_expression`
`message:`, `enum_declaration` `name:`/`type_parameters:`, `type_alias` `name:`/`type:` — and no query reads them today. They exist for a consumer that
walks the tree rather than colours it, which is not one this repository ships.
