# tree-sitter-redextape-c

A tree-sitter grammar for **rxC**, redextape's small language in the style of C. Its front end,
`crates/redextape-core/src/frontend/c`, does not compile C files.
Scope `source.rxc`, file extension `.rxc`.

This is a sibling of `grammars/tree-sitter-redextape/`, which covers the `.rxt` mini-language.
**Read that README too.** The toolchain pin, the regeneration rule and the clone problem are shared
and their reasoning is written out in full there; this file states the conclusions and says only what
is different. What is different is the authority: `analysis::classify(Language::C, _)`, which reads
the C front end's own lexer.

## What this is for

**The web app's source editor, and external editors.** `web/src/colour.ts` loads this grammar's
committed `.wasm` and `queries/highlights.scm` for an rxC program. `plugin/redextape.lua` installs the
grammar for Neovim and starts its highlighter on `.rxc` buffers.

`redextape-lsp` already serves `.rxc` files with diagnostics, hover, completion, definitions, references,
rename and an outline, and advertises no semantic tokens, for the reason the mini-language grammar's
README gives. So colour in an external editor is this grammar or nothing. Formatting stays unavailable:
there is no `redextape fmt` for this language.

## What it is NOT, and may never become

**This grammar is not authoritative, and it may never lower a CST into Core.** The hand-written C
front end stays the semantic source of truth. Any disagreement this grammar introduces is
**cosmetic by construction**: it can produce a wrong colour and it cannot produce a wrong program.

Deliberately absent, for the reasons the mini-language grammar's README gives
(`docs/superpowers/specs/2026-08-20-tree-sitter-grammars-design.md` §12): no `locals.scm`, no
`injections.scm`, no folds and no indents. Nothing in the Rust tree has an opinion about indentation
here, because no printer writes this language.

## How it is checked

`crates/redextape-grammar-check` compiles the committed parser through `cc` and compares **every
highlight capture against `analysis::classify(Language::C, src)`, span for span**. The classifier is
the authority, so a divergence is always a defect in `grammar.js` or `queries/highlights.scm`.

```
cargo nextest run -p redextape-grammar-check
```

| layer | what it does |
|---|---|
| `tree-sitter test` | `test/corpus/` holds **39** `tree-sitter test` cases, pinning tree shapes the differential cannot see: the dangling `else`, a block against a list, `a == b < c`, left-associative arithmetic, recursive `!`, `-`, `(int)` and `(nat)` casts, negative enumerators and `case` labels, where a comment ends, the struct, enum and `switch` shapes, where `?:` sits and how it groups, `do`, adjacent strings and characters, and each form of `typedef` with declarations and members of several names |
| `c::CORPUS` in `src/c.rs` | eighteen programs: the smallest, the five `C_DEMOS` of `three_way_oracle.rs`, the golden fixture, three more, the four `C_STRUCT_DEMOS`, two with characters, strings, `?:` and `do`, and two with typedefs and declarations of several names, compared span for span; every one must also parse under `Language::C.parse` |
| `tests/c.rs` | every `.rxc` file in `web/src/examples`, chosen by `Language::from_extension`, and every input the `tree-sitter test` corpus holds, each held to the front end's parser and to the classifier |
| `tests/golden.rs` | the fixtures *a commented function and its call*, *typedefs and declarations of several names*, *shapes with structs, enumerators and switch* and *a string of digits read by a do loop*, written to `grammars/capture-golden.json` and compared there with the committed `.wasm` by `web/tests/browser/grammar-differential.test.ts` |

`compare()` refuses a source whose tree holds an ERROR or MISSING node before it compares anything,
for the mini-language README's reason: a classifier that drops garbage and a grammar that parks it in
an ERROR node can agree on every remaining span.

**The whitespace check is not a differential.** The C lexer takes space, tab, LF, FF and CR between
tokens and refuses VT and NBSP. The classifier skips a refused byte and emits no span for it, so the
spans agree whichever way the grammar goes; `tests/c.rs` asks the parser first and then holds the tree
to its answer.

**One gap, stated rather than left to be discovered.** `@function`, `@function.call`, `@variable` and
`@variable.parameter` all project to `Ident`, so the differential asserts *that* a span is a name and
never *which role* it has. The roles rest on `tree-sitter test` and on review.

## Regenerating

`src/parser.c`, `src/grammar.json` and `src/node-types.json` are committed, and
`scripts/check-all.sh` regenerates them and fails if what is committed differs. A `grammar.js` edit is
not finished until the regenerated `src/`, the rebuilt `tree-sitter-redextape-c.wasm`
(`scripts/check-grammar-wasm.sh --rebuild`) and `grammars/wasm-manifest.json` are staged with it.

```bash
scripts/setup-dev.sh                      # installs the pinned CLI to .tools/ (git-ignored)
cd grammars/tree-sitter-redextape-c
../../.tools/tree-sitter generate
../../.tools/tree-sitter test
```

The CLI is pinned to **v0.25.10**, and `tree-sitter.json` must be present or the CLI silently writes
ABI 14; `c::tests::abi_version_is_pinned` asserts 15. The mini-language grammar's README gives the
reasons for both.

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

### The name is `redextape_c`

Every editor below loads the parser by looking up the C symbol `tree_sitter_<name>`, and this grammar
exports `tree_sitter_redextape_c`. The other grammars here export `tree_sitter_redextape`,
`tree_sitter_redextape_ml`, `tree_sitter_redextape_lambda`, `tree_sitter_redextape_tm` and
`tree_sitter_redextape_rxm`, all from the same clone at different subdirectories, so getting the name
wrong loads the wrong language rather than failing to find one.

The snippets below are the mini-language README's, verified there against upstream source, with the
names changed and the indent setting removed. They were not rerun against each editor for this
grammar.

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
    require("nvim-treesitter.parsers").redextape_c = {
      install_info = {
        url = "https://github.com/Davey-Hughes/redextape",
        location = "grammars/tree-sitter-redextape-c",
        queries = "grammars/tree-sitter-redextape-c/queries",
        -- revision = "<commit sha>",   -- optional; pins the grammar
      },
    }
  end,
})

vim.filetype.add({ extension = { rxc = "redextape_c" } })
```

Then `:TSInstall redextape_c`. `queries` is resolved against the repository root, not against
`location`, hence the full path. Naming the filetype `redextape_c`, the same as the parser, is what
lets `vim.filetype.add` stand alone.

**`master` branch:**

```lua
local parser_config = require("nvim-treesitter.parsers").get_parser_configs()
parser_config.redextape_c = {
  install_info = {
    url = "https://github.com/Davey-Hughes/redextape",
    files = { "src/parser.c" },
    location = "grammars/tree-sitter-redextape-c",
    branch = "main",
  },
  filetype = "rxc",
}

vim.filetype.add({ extension = { rxc = "rxc" } })
```

`branch = "main"` is required, for the reason the mini-language README gives. `master` has no
`queries` field, so copy `queries/highlights.scm` to `queries/redextape_c/highlights.scm` somewhere on
your `runtimepath` yourself.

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

In `~/.config/helix/languages.toml`:

```toml
[[grammar]]
name = "redextape_c"
source = { git = "https://github.com/Davey-Hughes/redextape", rev = "<commit sha>", subpath = "grammars/tree-sitter-redextape-c" }

[[language]]
name = "redextape_c"
scope = "source.rxc"
file-types = ["rxc"]
comment-tokens = "//"
block-comment-tokens = { start = "/*", end = "*/" }
```

Then `hx --grammar fetch && hx --grammar build`, and copy `queries/highlights.scm` to
`~/.config/helix/runtime/queries/redextape_c/highlights.scm`. No `indent` is given: nothing in this
repository writes the language, so a setting would be an opinion with nothing to check it against.

### Zed

A small extension repository, as the mini-language README lays out, with these names:

`extension.toml`:

```toml
id = "redextape-c"
name = "redextape rxC"
description = "redextape rxC language support."
version = "0.1.0"
schema_version = 1
authors = ["davey"]
repository = "https://github.com/Davey-Hughes/redextape"

[grammars.redextape_c]
repository = "https://github.com/Davey-Hughes/redextape"
commit = "<full 40-character commit sha>"
path = "grammars/tree-sitter-redextape-c"
```

`languages/redextape_c/config.toml`, beside a copy of `highlights.scm`:

```toml
name = "redextape rxC"
grammar = "redextape_c"
path_suffixes = ["rxc"]
line_comments = ["// "]
```

The mini-language README's three cautions hold here unchanged: `commit` takes a full SHA or a branch,
the queries live in the extension and drift from this file, and Zed's capture vocabulary may need the
copy adapted.

## What the grammar covers

`grammar.js` is **394 lines**. `queries/highlights.scm` holds **15 patterns** over **15 capture
names**, and `CAPTURE_CLASSES` has **15 rows**, one per name, which project onto **8** distinct
`TokenClass` values. Both directions are checked: every capture has a row, and every row is used.

A program is typed top-level functions, `struct` declarations of typed members, `enum`
declarations whose enumerators may take a number (optionally preceded by `-`) or a character, and `typedef`s, each naming one
type: `typedef T name;`, or a `struct` or `enum` declared in place, its tag optional. A member
declaration may name several members of one type, `nat x, y;`. Types are `int`, `nat`, `char`, `bool`,
`list<T>`, `struct s`, `enum e` and a typedef's name, recursively; a nested
`>>` is two `>` tokens, as the lexer reads it. Statements are blocks, the empty statement,
declarations of one or more names, each initialized (`nat a = 1, b = a + 2`), `=` and the five compound assignments to a name or a member path
such as `p.a.x`, prefix and postfix `++` and `--` on either, `switch` with `case` labels (a number,
optionally preceded by `-`, a character or a name), which may stack, and `default`, which can appear before or after `case` sections.
There are also expression statements, `if` with an optional `else` that binds to the nearest
`if`, `while`, `do … while`, `for` with every clause optional (only the first may declare, and a clause may start with a list, where a
statement cannot),
`return` with or without a value, `break` and `continue`. Expressions are, loosest first: `c ? a : b`,
which groups to the right, then `||`, `&&`,
`== !=`, `< <= > >=`, `+ -`, `* / %`, all left-associative, then recursive prefix `!`, `-` and `(int)`/`(nat)` casts, member reads `e.x`, calls on a name,
parentheses, names, naturals, booleans, characters such as `'a'` and `'\n'`, strings, of which
adjacent ones are one value of several `string` tokens, `{…}` lists, `{.x = …}` initializer lists and
`(struct s){…}` or `(name){…}` compound literals, `name` a typedef's. `a == b < c` is `a == (b < c)`, and a `?:` that is an operand of a
binary operator needs parentheses, as `1 + (a ? 2 : 3)`, which the C parser reads the same way.

**A literal takes the escapes the front end takes and no others**: `\n \t \r \a \b \f \v \\ \' \" \?`.
An octal, hex or unicode escape, `\0`, or a byte past ASCII is not a `string` or `char` token, so the
editor shows the error where the front end refuses it. A number is a token at any size, where the front end
refuses one above 18446744073709551615.

**`{` means two things and the grammar keeps them apart where the parser does.** At the start of a
statement it opens a block; inside an expression it opens a list. An expression statement cannot start
with a list, so in `{ list<nat> xs = {1, 2}; } {}` both braces that open a statement are blocks and
`{1, 2}` is a list. `test/corpus/statements.txt` pins it.

**`//` comments run to LF or the end of the file, and `/* */` closes at the first `*/`**, as the lexer
reads them, including NUL bytes inside a comment. Both are `extras`, so they may stand between any
two tokens.

**Top-level recovery.** Unsupported C keywords such as `void` and `short` are reserved everywhere.
A stand-alone word between top-level items is an `unsupported_keyword` node highlighted as a keyword,
so the editor can recover at the next declaration or function. The node does not stand for a declaration, expression
or name. The grammar also accepts a file with no `main`, or a `main` with parameters, so an
unfinished file still highlights. The front end rejects these forms.

**Initializer and label recovery.** The grammar accepts a designated initializer as any list item
and a trailing comma in any list; the front end requires the appropriate initializer context.
The grammar also accepts `default:` immediately followed by `case`; the front end requires a
section of its own for `default`.

`word` is the identifier, so a keyword-prefixed name such as `iffy` or `returned` is one name.

**Three field names are load-bearing for `queries/highlights.scm`**: `function_definition` `name:`,
`call_expression` `function:` and `parameter` `name:`. The grammar defines more, such as
`binary_expression` `left:`/`operator:`/`right:` and `if_statement` `condition:`/`consequence:`/`alternative:`,
and no query reads them today.
