# tree-sitter-redextape-ml

A tree-sitter grammar for **rxML**, redextape's small language in the style of OCaml. Its front end,
`crates/redextape-core/src/frontend/ml`, does not compile OCaml files.
Scope `source.rxml`, file extension `.rxml`.

This is a sibling of `grammars/tree-sitter-redextape/`, which covers the `.rxt` mini-language.
**Read that README too.** The toolchain pin, the regeneration rule and the clone problem are shared
and their reasoning is written out in full there; this file states the conclusions and says only what
is different. What is different is the authority: `analysis::classify(Language::Ml, _)`, which reads
the ML front end's own lexer.

## What this is for

**The web app's source editor, and external editors.** `web/src/colour.ts` loads this grammar's
committed `.wasm` and `queries/highlights.scm` for an rxML program. `plugin/redextape.lua` installs the
grammar for Neovim and starts its highlighter on `.rxml` buffers.

`redextape-lsp` already serves `.rxml` files with diagnostics, hover, completion, definitions, references,
rename and an outline, and advertises no semantic tokens, for the reason the mini-language grammar's
README gives. So colour in an external editor is this grammar or nothing. Formatting stays unavailable:
there is no `redextape fmt` for this language.

## What it is NOT, and may never become

**This grammar is not authoritative, and it may never lower a CST into Core.** The hand-written ML
front end stays the semantic source of truth. Any disagreement this grammar introduces is
**cosmetic by construction**: it can produce a wrong colour and it cannot produce a wrong program.

Deliberately absent, for the reasons the mini-language grammar's README gives
(`docs/superpowers/specs/2026-08-20-tree-sitter-grammars-design.md` §12): no `locals.scm`, no
`injections.scm`, no folds and no indents. Nothing in the Rust tree has an opinion about indentation
here, because no printer writes this language.

## How it is checked

`crates/redextape-grammar-check` compiles the committed parser through `cc` and compares **every
highlight capture against `analysis::classify(Language::Ml, src)`, span for span**. The classifier is
the authority, so a divergence is always a defect in `grammar.js` or `queries/highlights.scm`.

```
cargo nextest run -p redextape-grammar-check
```

| layer | what it does |
|---|---|
| `tree-sitter test` | `test/corpus/` holds **49** `tree-sitter test` cases, pinning tree shapes the differential cannot see: `::` to the right, comparisons and `|>` to the left, `^` and `@@` to the right, unary `-` between multiplication and application, negative integer patterns, application over atoms, `not` taking one atom, how far `let`, `fun`, `function`, `if` and `match` reach, where a comment ends, how a constructor takes its payload, how a tuple and a tuple type group, where `List.map` stands, how a record, an update, a record pattern and a field read group, what an annotated expression holds, how an abbreviation reads, and how far an `as` pattern reaches, a tuple's parts, a parameter, a `let` and parentheses around either included |
| `ml::CORPUS` in `src/ml.rs` | thirty-three programs: the smallest, the six `ML_DEMOS` of `three_way_oracle.rs`, the golden fixture, two more, the six `ML_VARIANT_DEMOS`, one with a two-parameter type, an `and` group and an arrow field, the eleven `ML_EVERYDAY_DEMOS`, one with annotated tuple and text types and escapes, one naming the `List` module, one with a record type, one naming `Option` and `String` with `|>`, `@@` and `as` and one with record patterns, an abbreviation and annotated expressions, compared span for span; every one must also parse under `Language::Ml.parse` |
| `tests/ml.rs` | every `.rxml` file in `web/src/examples`, chosen by `Language::from_extension`, and every input the `tree-sitter test` corpus holds but one, each held to the front end's parser and to the classifier |
| `tests/golden.rs` | the fixtures *a commented function and its call*, *tuples, strings and characters*, *a library function and its arguments*, *a record type, an update and a field read*, *the Option and String modules, pipes and an as pattern*, *record patterns, an abbreviation and annotated expressions* and `shapes.rxml`, written to `grammars/capture-golden.json` and compared there with the committed `.wasm` by `web/tests/browser/grammar-differential.test.ts` |

The one corpus input `tests/ml.rs` leaves out is *a comment is one token up to the first closer*,
which the front end refuses; the test asserts that it does, so the case cannot quietly become valid.

`compare()` refuses a source whose tree holds an ERROR or MISSING node before it compares anything,
for the mini-language README's reason: a classifier that drops garbage and a grammar that parks it in
an ERROR node can agree on every remaining span.

**The whitespace check is not a differential.** The ML lexer takes space, tab, LF, FF and CR between
tokens and refuses VT and NBSP. The classifier skips a refused byte and emits no span for it, so the
spans agree whichever way the grammar goes; `tests/ml.rs` asks the parser first and then holds the tree
to its answer.

**One gap, stated rather than left to be discovered.** `@function`, `@function.call`, `@variable`,
`@variable.parameter`, `@type.builtin`, `@type`, `@constructor` and `@module` all project to `Ident`, so the differential asserts *that* a
span is a name and never *which role* it has. The roles rest on `tree-sitter test` and on review.
`@type.builtin` is `Ident` here and `Keyword` in the C table because the two lexers disagree: the ML
lexer reads `int`, `nat`, `bool`, `char`, `string` and `list` as names, and they are names everywhere but a type.

## Regenerating

`src/parser.c`, `src/grammar.json` and `src/node-types.json` are committed, and
`scripts/check-all.sh` regenerates them and fails if what is committed differs. A `grammar.js` edit is
not finished until the regenerated `src/`, the rebuilt `tree-sitter-redextape-ml.wasm`
(`scripts/check-grammar-wasm.sh --rebuild`) and `grammars/wasm-manifest.json` are staged with it.

```bash
scripts/setup-dev.sh                      # installs the pinned CLI to .tools/ (git-ignored)
cd grammars/tree-sitter-redextape-ml
../../.tools/tree-sitter generate
../../.tools/tree-sitter test
```

The CLI is pinned to **v0.25.10**, and `tree-sitter.json` must be present or the CLI silently writes
ABI 14; `ml::tests::abi_version_is_pinned` asserts 15. The mini-language grammar's README gives the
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

### The name is `redextape_ml`

Every editor below loads the parser by looking up the C symbol `tree_sitter_<name>`, and this grammar
exports `tree_sitter_redextape_ml`. The other grammars here export `tree_sitter_redextape`,
`tree_sitter_redextape_c`, `tree_sitter_redextape_lambda`, `tree_sitter_redextape_tm` and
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
    require("nvim-treesitter.parsers").redextape_ml = {
      install_info = {
        url = "https://github.com/Davey-Hughes/redextape",
        location = "grammars/tree-sitter-redextape-ml",
        queries = "grammars/tree-sitter-redextape-ml/queries",
        -- revision = "<commit sha>",   -- optional; pins the grammar
      },
    }
  end,
})

vim.filetype.add({ extension = { rxml = "redextape_ml" } })
```

Then `:TSInstall redextape_ml`. `queries` is resolved against the repository root, not against
`location`, hence the full path. Naming the filetype `redextape_ml`, the same as the parser, is what
lets `vim.filetype.add` stand alone.

**`master` branch:**

```lua
local parser_config = require("nvim-treesitter.parsers").get_parser_configs()
parser_config.redextape_ml = {
  install_info = {
    url = "https://github.com/Davey-Hughes/redextape",
    files = { "src/parser.c" },
    location = "grammars/tree-sitter-redextape-ml",
    branch = "main",
  },
  filetype = "rxml",
}

vim.filetype.add({ extension = { rxml = "rxml" } })
```

`branch = "main"` is required, for the reason the mini-language README gives. `master` has no
`queries` field, so copy `queries/highlights.scm` to `queries/redextape_ml/highlights.scm` somewhere
on your `runtimepath` yourself.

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
name = "redextape_ml"
source = { git = "https://github.com/Davey-Hughes/redextape", rev = "<commit sha>", subpath = "grammars/tree-sitter-redextape-ml" }

[[language]]
name = "redextape_ml"
scope = "source.rxml"
file-types = ["rxml"]
block-comment-tokens = { start = "(*", end = "*)" }
```

Then `hx --grammar fetch && hx --grammar build`, and copy `queries/highlights.scm` to
`~/.config/helix/runtime/queries/redextape_ml/highlights.scm`. The language has no line comment, so
`comment-tokens` is left out, and no `indent` is given: nothing in this repository writes the
language, so a setting would be an opinion with nothing to check it against.

### Zed

A small extension repository, as the mini-language README lays out, with these names:

`extension.toml`:

```toml
id = "redextape-ml"
name = "redextape rxML"
description = "redextape rxML language support."
version = "0.1.0"
schema_version = 1
authors = ["davey"]
repository = "https://github.com/Davey-Hughes/redextape"

[grammars.redextape_ml]
repository = "https://github.com/Davey-Hughes/redextape"
commit = "<full 40-character commit sha>"
path = "grammars/tree-sitter-redextape-ml"
```

`languages/redextape_ml/config.toml`, beside a copy of `highlights.scm`:

```toml
name = "redextape rxML"
grammar = "redextape_ml"
path_suffixes = ["rxml"]
```

The language has no line comment, so `line_comments` is left out. The mini-language README's three
cautions hold here unchanged: `commit` takes a full SHA or a branch, the queries live in the extension
and drift from this file, and Zed's capture vocabulary may need the copy adapted.

## What the grammar covers

`grammar.js` is **585 lines**. `queries/highlights.scm` holds **20 patterns** over **17 capture
names** (`@variable` is captured twice, on a name and on `_`, and `@type` twice, on a declared type's
name and on a type variable), and `CAPTURE_CLASSES` has **17 rows**, one per name, which project onto
**8** distinct `TokenClass` values. Both directions are checked:
every capture has a row, and every row is used.

A program is top-level `let` and `type` items, with `;;` allowed between or after any of them. A `let`
item is `let x = e`, `let f p … = e`, `let (a, (b, _)) = e`, `let { x; y } = e` or one of `(x as y)`,
`((a, b) as p)` and `(a, b as p)` in its place, or `let rec f p … = e and g p … = e …`, where `and`
follows `rec` only and a recursive binding takes at least one parameter or is `let rec f = function …`.
A parameter is a name, `_`, a tuple of patterns or a record pattern, bare or in parentheses with an
optional annotation: `x`, `_`, `(a, b)`, `{ x; y }`, `(x)`, `(x : t)`, `((a, b) : t)`, and in
parentheses any of those named whole by `as`: `(x as y)`, `((a, b) as p)`, `(a, b as p)`. More
parentheses may go around each, inside an annotation, `((x))`, `((x) : t)` and `let ((a, b)) = e`,
though a `let` takes no name or `_` alone in parentheses. Types are `int`, `nat`, `bool`, `char`,
`string`, `_`, a declared type's name and a type variable `'a`, grouping, postfix `list` and declared
types, `(t, u) name` for a type of several arguments, `*` between a tuple's parts, looser than a
suffix, and `->` to the right, looser than `*`.

A `type` item is `type ['a | ('a, 'b)] name = [|] C [of t * …] | …`, and more declarations may follow
it joined by `and`. A constructor is a capitalized word, `@constructor`; a declared type's name and a
type variable are `@type`. A bare `*` in a declaration always separates fields, so `Q of nat * bool`
has two and `P of (nat * bool)` one, a tuple. The grammar reads an arrow of postfix types in a field
and leaves to the front end which names are bound, which variables a declaration has, and that only
one field may be an unparenthesized arrow. So `natlist` in a type is a declared type's name to the grammar, read whole, and an unbound one
to the front end. A declaration may instead be a record, `type ['a] name = { x : t; y : u }`, one field
or more separated by `;`, a final `;` allowed; a field's type is a whole type, so `pair : nat * bool` is
one tuple field. The grammar leaves to the front end that each field name is declared once in the
program. Or it may be an abbreviation, `type name = t`, with no parameters and a whole type, so
`type pair = int * int` is a tuple.

Expressions are, loosest first: `let … in`, `fun`, `function`, `if … then … else` and `match`, each
reaching as far right as it can; `||` and `&&`, to the right; `= <> < <= > >=` and `|>`, to the left;
`^` and `@@`, to the right; `::`, to the right; `+ -` and `* / mod`, to the left; unary `-` (not an atom, so `f -3` stays binary subtraction while `-f x` is `-(f x)`); then application, an atom applied to
atoms, left to right. `not` takes one atom, so `not (f x)` is written with the parentheses. Atoms are
names, naturals, booleans, strings `"…"`, characters `'a'`, groups, tuples `(a, b, …)`, constructors,
library functions, `[a; b; …]` lists, a final `;` allowed, records, field reads and annotated
expressions, `(e : t)` and `(a, b : t)`, always in parentheses. A record is `{ x = e; y }`, a field
written alone standing for `y = y`, or `{ base with x = e; … }`, `{` and `}` being
`@punctuation.bracket`; a name followed by `=`, `;` or `}` starts a field, so `{ x = 1 }` is never a
comparison. A field read `p.x` binds tighter than application, to the left, so `o.f o.inner.a` applies
`o.f` to `(o.inner).a`; its `.` is `@punctuation.delimiter` and the field an `@variable`. A library function is a module, a
function name and the `.` between, `List.map`: `@module`, a name, and `@punctuation.delimiter`; it is a
value like a name, so it may be an application's function, an argument or a payload. A `.` after a
constructor names a library module, after a number it is a refused float (`1.5`), and after anything
else it reads a field; whether `xs.map` names a field of `xs`'s type, the front end decides. A `function` takes its arms as
a `match` does. A
constructor's parenthesized fields are spelled as a tuple is and the grammar reads them as fields,
`constructor_arguments`; whether `P (1, 2)` passes one tuple or two fields, the declaration alone
decides, and both colour the same. A constructor applied to its payload, `Some x`
or `Rect (w, h)`, binds tighter than any operator, so `Some x :: r` is `(Some x) :: r`; as an argument
a constructor takes no payload, so `f Some x` passes `Some` and `x`, which the front end refuses. A
constructor is never the function of an application. A `match` takes an optional leading `|`; an arm is
a pattern, optionally named whole with `as x` (loosest, so `1 | 2 as n` names the alternative, and
`p as a as b` names it twice), of `|` alternatives over `::` chains of names, `_`, literals (strings
and characters included), lists, groups, tuples, records, constructors and constructors applied to a
pattern or to `(p, q, …)`, with an optional `when` guard. In parentheses `,` is looser than `|` and
tighter than `as`, as in OCaml: `(p, q as x)` names the tuple, and what an `as` names goes on as a
first part or alternative, `(p as x, q)` and `1 as n | n`. A record pattern is `{ x; y = p }`, one
field or more in any order, separated by `;`. A final `;` may follow, and after that `;` a `_`, with or
without a `;` of its own. A bare inner `match` takes every arm after it, and parentheses give them back
to the outer one, as the parser reads it. A `::` tail can be a name, `_`, a list pattern or another
`::` pattern; grouping does not make a literal or an alternative into a valid tail.

**What the grammar takes and the front end refuses**, among record patterns, abbreviations and
annotations: a pattern with a field that no type declares, that another type declares, or that is given
twice, `{ x; x }`; an abbreviation of `_` or `'a`, `type t = _ list`, one of an unbound name, of a name
declared already or of a built-in type's name, `type int = nat`, one that stands for itself,
`type a = a`, or is too large; a type variable in an annotation, `(1 : 'a)`; and one annotated group as
the payload of a constructor of several fields, `Rect (2, 5 : int * int)`.

The grammar also takes a unary `-` right before `let`, `fun`, `function`, `if` or `match`. The front end
refuses one there: parentheses make an operand of an `if`, `-(if b then 1 else 2)`.

It also takes a number of any size, where the lexer refuses one above 18446744073709551615.

**`int`, `nat`, `bool`, `char`, `string` and `list` are names, not keywords**, because the lexer reads them
that way. They are `@type.builtin` in a type and names everywhere else, so `let list = 1` is a binding.
`nat list` is a type; `natlist` is a single name.

**A quote is a character or a type variable by what follows it**, as the lexer decides: an escape, or
one character and a closing quote, makes a character, `'a'` or `'\u{e9}'`, and anything else starts a
type variable, `'a`. A string or a character is one token, `@string` or `@character`; the lexer, not
the grammar, judges whether an escape is known, so `"\0"` reads here and the front end refuses it.

**A comment is `(*` to the first `*)`, including NUL bytes in between.** The lexer refuses a nested
`(*`, and this one token cannot see it, so `(* a (* b *) *)` reads as a comment followed by `*)`.
A valid file has none.

**Top-level recovery.** Unsupported OCaml keywords such as `module`, `while` and `lazy` are
reserved everywhere, and so are `type`, `of`, `function`, `mod` and `as`, which are keywords. A stand-alone word at the start of
a file or after `;;` is an `unsupported_keyword` node highlighted as a keyword. A newline alone is not
a recovery boundary: `let main = f` followed by `while` would otherwise hide an invalid argument to
`f`. The node does not stand for a declaration, expression or name. The front end also wants `let main
= …` present and last, with no parameters, no annotation and no `rec`; the grammar leaves those checks
to it.

`word` is the identifier, so a keyword-prefixed name such as `letter` or `infix` is one name.

**Three field names are load-bearing for `queries/highlights.scm`**: `binding` `name:` with
`parameters:`, `application_expression` `function:` and `parameter` `name:`. The grammar defines more,
such as `binary_expression` `left:`/`operator:`/`right:` and `cons_expression` `head:`/`tail:`, and no
query reads them today.
