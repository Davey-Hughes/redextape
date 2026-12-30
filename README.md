# redextape

redextape is a small programming language that compiles to both the lambda calculus and Turing
machines. You can run a program both ways at [redextape.com](https://redextape.com) and step through
the λ-term and the machine side by side.

[![One program on redextape.com, open as source, a λ-term and a Turing machine side by side](https://daveyhughes.com/readme/redextape/demo.webp)](https://redextape.com)

One step in the λ view is one β-reduction of the term, and one step in the Turing machine view is one
move of the machine. Click part of the source and the matching part of each view is marked.

## The language

```rust
enum Shape { Square(Int), Rect(Int, Int) }

fn area(s: Shape) -> Int {
    match s {
        Shape::Square(n) => n * n,
        Shape::Rect(w, h) => w * h,
    }
}

[Shape::Square(3), Shape::Rect(2, 5)].map(area).sum()
```

This program's answer is `19`. Programs look like a small Rust, with closures, loops, lists, tuples,
strings, structs, enums and pattern matching. Types are checked, and you can leave most of them out.

The compiler also reads rxC and rxML, two small languages in the style of C and OCaml. They aren't
C or OCaml, and won't compile existing C or OCaml files. The [language guide](docs/language.md)
covers all three.

## What it does

- The site shows a program as source, as a λ-term drawn as a tree you can fold, and as a Turing
  machine with its tapes, rules and state diagram. There are also views of rxm (the register machine
  the Turing machine is built from), Cranelift IR, LLVM IR and assembly.
- You can step a run forwards and backwards, play it at a speed you pick, or go back to the start. The
  λ-term and the machine step independently. A long run pauses at a limit, and you can tell it to
  carry on.
- A share link holds the program, and the views on screen with the flags and step of each. It's
  kept in the URL's fragment, which the browser doesn't send to the server.
- `redextape` is a command-line tool that formats, lints and runs programs, and writes one out as a
  λ-term, rxm, a Turing machine, Cranelift IR, LLVM IR, assembly or an executable.
- `redextape-lsp` is a language server. With the tree-sitter grammars and the Neovim plugin, it gives
  an editor highlighting, diagnostics, hover, completion, rename and go to definition.
- The tests run the same programs through a reference interpreter, the λ reducer, the Turing machine
  and native code, and fail if any two disagree.

## How it works

The compiler is written in Rust. It parses a program, infers its types with Hindley–Milner and lowers
it to a small core language. From there it goes two ways.

The λ backend builds one term for the whole program. Numbers are Church numerals (an `Int` is a sign
and a numeral), booleans and lists are Scott-encoded, recursion goes through the Y combinator, and
`mut` and `while` are compiled in store-passing style. The term is reduced in normal order, because
under call-by-value the Y combinator never stops unfolding. The answer is read back from the normal
form using the program's type.

The Turing machine backend first compiles the program to rxm, a register machine with instructions
for arithmetic, jumps, calls, pairs and mutable cells. Each rxm instruction then becomes a block of
states on a machine with tapes for the registers, scratch work, the call stack, the heap and mutable
cells. On the machine the site opens with, a cell holds a whole number. Two stricter machines spell
numbers out in unary or binary, one character a cell, and those can be merged onto a single tape and
cut down to two symbols. Native code, through Cranelift or LLVM, is compiled from rxm too.

Every node of the core program has an ID, and a source map records which part of the λ-term, which
rxm instructions and which machine states came from it. That's how a click in one view finds the
matching parts of the others.

The site runs all of this in the browser, with the Rust code compiled to WebAssembly.

## Docs

- [Language guide](docs/language.md): writing programs in redextape, rxC and rxML, and what each
  backend can run.
- [Command-line tool](crates/redextape-cli/README.md): its commands, settings and exit codes.
- [Editor setup](grammars/README.md): the grammars, for Neovim, Helix and Zed.
- [Development](docs/development.md): building and running it locally, the checks and CI.
- [Architecture](docs/architecture.md): the crates, how the backends are checked against each other,
  and what isn't built yet.
- [Conventions](docs/conventions.md): how changes get onto `main`.
- The [roadmap](docs/superpowers/plans/2026-07-19-redextape-roadmap.md), design specs and plans are
  under [`docs/superpowers/`](docs/superpowers/).

## The name

`redex` (a reducible expression, the thing one step of lambda-calculus reduction rewrites) plus
`tape` (a Turing machine's tape). It's pronounced like "red tape". Other candidates were
*Turnstile* and *Betamax*.

## License

GNU General Public License v3.0, version 3 only; see [LICENSE.md](LICENSE.md), or
[COPYING](COPYING) for the same licence as plain text. The libraries and fonts the site bundles keep
their own licences, which are listed on its [licences page](https://redextape.com/licences.html).
