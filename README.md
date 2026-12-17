# redextape

redextape is a small programming language that compiles to both the lambda calculus and Turing
machines. You can run a program both ways at [redextape.com](https://redextape.com) and step through
the λ-term and the machine side by side.

[![One program on redextape.com, open as source, a λ-term and a Turing machine side by side](https://daveyhughes.com/readme/redextape/demo.webp)](https://redextape.com)

Programs are written in `.rxt`, a small typed language. The compiler turns a program into a single
λ-term, and separately into a multi-tape Turing machine by way of a register machine called rxm. A
step in the λ view is one β-reduction of the term, and a step in the Turing machine view is one move
of the machine.

The compiler also reads rxC (`.rxc`) and rxML (`.rxml`), small languages in the style of C and OCaml;
it does not compile C or OCaml files. rxML has `let rec`, `match`, curried functions and `type`
declarations whose constructors build and match values. The site and the command-line tool take all three
languages, and show values and types in each one's own spelling, such as `[4; 3; 2; 1]`, `nat list` and
`Rect (2, 5)` for `.rxml`.

## What it does

- `.rxt` has functions, closures, `let` and `mut` bindings, `if` and `else if` (an `if` with no `else`
  stands as a statement), `while`, `for` loops over a list or a range (`0..n`, or `1..=n` to include `n`),
  `break` and `continue` in a loop, `return` from a function or closure, compound assignment (`+=`, `-=`,
  `*=`, `/=` and `%=`), natural numbers, booleans with `&&`, `||` and `!`, lists, tuples,
  characters and strings. A character `'a'` is its code point and a string `"hi"` a list of characters,
  and `chars`, `string`, `code` and `char` convert between them. `+` and `+=` join strings, and `<`,
  `<=`, `>` and `>=` order two numbers, two characters by code point or two strings character by
  character, a string that starts another coming first. `s.len()` is `chars(s).len()`: one per Unicode
  scalar in Unicode text and one for each non-scalar `Char` constructed with `char(n)`. Strings have
  `parse_nat`, which reads decimal digits and stops with a message on anything else; numbers have
  `to_string`. `t.0` takes a tuple's first part and
  `let (a, b) = t;` takes them all. Types may be written, Rust style, and are checked:
  `let xs: List<Nat> = [];`, `fn id<T>(x: T) -> T { x }` and `|p: (Nat, Nat)| p.0`.
  Top-level enums can be generic and recursive. Declare `enum Option<T> { None, Some(T) }`
  and construct `Option::Some(3)`, which prints `Some(3)`. `match` takes one apart by its variant,
  `Option::Some(x)` or `Option::None`, nested in any pattern, and the checker searches for a
  missing case in variant declaration order. `if let Option::Some(x) = o { … } else { … }` and
  `while let [h, t @ ..] = xs { … }` test one pattern. Parenthesize `&&` and `||` in those
  scrutinees. Equality on enums is not supported yet.
  `match` picks an arm by pattern, with nested tuple and list patterns, list rest `[h, t @ ..]`,
  `|` alternatives and `if` guards. The checker names a value no arm covers and warns about arms
  that can never be taken. The strict backends evaluate the scrutinee of `match`, `if let`, and
  each turn of `while let`. Normal-order λ can skip a fault when the pattern test and the selected
  body do not need the scrutinee, as it can in an unused `let`.
  In value positions, `a..b` and `a..=b` build lists. Lists have `len`, `append`, `reverse`, `map`,
  `filter`, `fold`, `sum` and `zip`, written in the language itself and compiled in only when used.
  `panic("message")` stops with a message, and `assert(condition)` or `assert(condition, "message")`
  stops only when its condition is false.
  `struct P { x: Nat, y: Nat }` declares a struct, which may take type parameters. `P { x: 1, y: 2 }`
  builds one, `P { x, ..p }` copies `p` with `x` changed, `p.x` reads a field and `p.x = 3;` or
  `p.x += 1;` changes one through a writable root, including through nested fields. Locals need
  `let mut`; function and closure parameters are writable as they are for plain assignment. Call a
  function stored in a field with `(p.f)(1)`; `p.f(1)` is a method call. Struct patterns and equality
  are not supported yet.
  The site has a few example programs to start from, in `.rxt`, `.rxc` and `.rxml`.
- A program can be opened as source, as a λ-term drawn as a tree you can fold, as an rxm program, and
  as a Turing machine with its tapes, rules and state diagram. Clicking part of one view marks the
  matching parts of the others.
- The λ, rxm and Turing machine views each step forwards and backwards, play at a speed you pick and
  go back to step 0. A long run pauses when it reaches the step cap or fills the recording, and you
  can tell it to carry on.
- A share link holds the program, the layout of the views and the step shown for each machine. It's
  kept in the URL's fragment, which the browser doesn't send to the server.
- The tests run the same programs through a reference interpreter, the λ reducer, the Turing machine
  with unary and binary tapes, and native code, and fail if any two disagree.
- `redextape-lsp` is a language server for `.rxt`, `.rxc`, `.rxml` and the λ, rxm and Turing machine
  text formats. There are tree-sitter grammars for `.rxt`, `.rxc`, `.rxml` and the three backend text
  formats and a Neovim plugin that sets them up. The site's editor uses the same server and the
  `.rxt`, `.rxc` and `.rxml` grammars.
- `redextape` is the command-line tool. It formats, lints and runs programs, and writes out a
  program's λ-term, rxm program or Turing machine.

## How it works

The compiler is written in Rust. It parses source, infers types with Hindley–Milner and lowers the
program to a small core language. From there it goes two ways.

The λ backend builds one term for the whole program. Numbers are Church numerals, booleans and lists
are Scott-encoded, a character is the numeral of its code point and a string the list of its
characters, recursion goes through the Y combinator, and `mut` and `while` are compiled in
store-passing style. The term has to be reduced in normal order, because under call-by-value the Y
combinator never stops unfolding and an `if` evaluates both of its branches. The answer is read back
from the normal form using the program's type. A few programs that use `mut` have no λ-term, such as
one where a closure changes a variable it captured, and neither does a program with a literal above
2,998, a character such as `'€'` included, whose numeral is deeper than the reducer steps. For
those, the λ view shows the reason in place of a term.

Normal-order λ can skip a fault in a value the answer never uses, such as a division by zero in an
unused assignment or an unread list item. The reference interpreter evaluates these values and faults.

The Turing machine backend first compiles the program to rxm, a register machine with instructions
for arithmetic, jumps, calls, pairs and mutable cells. A function used as a value becomes a tagged
pair on the heap, and calls to it go through a dispatcher. Each rxm instruction then becomes a block
of states on a five-tape machine, with tapes for the registers, scratch work, the call stack, the
heap and mutable cells. Numbers are stored in fixed-width fields, in unary or binary. The finished
machine can be folded onto one-way tapes, merged onto a single tape and cut down to two symbols.

Every node of the core program has an ID, and a source map records which part of the λ-term, which
rxm instructions and which Turing machine states came from it. That's how a click in one view finds
the matching parts of the others. The views step independently of each other.

The site runs all of this in the browser. The Rust code is compiled to WebAssembly, a web worker
runs the machines, and the page keeps the recent steps so that ◀ can go backwards. The editor is
CodeMirror 6.

## Docs

- [Status and architecture](docs/architecture.md): where things stand, the crates and how they fit
  together, the cross-backend oracle, and what isn't built yet.
- [Development](docs/development.md): building and running it locally, CI, and the checks each commit
  goes through.
- [Conventions](docs/conventions.md): how changes get onto `main`, from linear history and branch
  protection to squash messages.
- The [command-line tool](crates/redextape-cli/README.md) has its own README, and so do the
  [tree-sitter grammars](grammars/README.md), with editor setup.
- Design specs, plans and the [roadmap](docs/superpowers/plans/2026-07-19-redextape-roadmap.md) are
  under [`docs/superpowers/`](docs/superpowers/).

## The name

`redex` (a reducible expression, the thing one step of lambda-calculus reduction rewrites) plus
`tape` (a Turing machine's tape). It's pronounced like "red tape". Other candidates were
*Turnstile* and *Betamax*.

## License

GNU General Public License v3.0, version 3 only; see [LICENSE.md](LICENSE.md).
[COPYING](COPYING) is the same licence as plain text, which is what the site's
[licences page](https://redextape.com/licences.html) shows. The libraries and fonts the site bundles
keep their own licences, which are listed on that page.
