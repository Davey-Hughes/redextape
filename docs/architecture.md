# Architecture

How the compiler and the site are put together, how the backends are checked against each other, and
what isn't built yet. For building and running it, see [Development](development.md). For the
languages themselves, see the [language guide](language.md).

## Overview

```
.rxt   .rxc   .rxml
   \     |     /
    surface AST ── type inference ── Core ─┬─ λ-term ── normal-order reducer
                                           │
                                           └─ rxm ─┬─ Turing machine ── simulator
                                                   └─ Cranelift or LLVM IR ── native code
```

Three front ends share one surface AST, one type checker and one core language, Core. The λ backend
lowers Core to a single term. The other backends go through rxm, a register machine, and from there to
a Turing machine or to native code. A tree-walking interpreter runs Core directly and is the reference
the backends are compared with.

Every Core node has a stable `NodeId`, and everything downstream maps back to it. That is how a click
in one view of the site marks the matching parts of the others.

The compiler, the command-line tool, the language server and the site all work today.
[Not built yet](#not-built-yet) lists what is left. The [roadmap](superpowers/plans/2026-07-19-redextape-roadmap.md)
is the running log of what was built and what each part found, and the
[original design](superpowers/specs/2026-07-19-tm-lambda-visualizer-design.md) is the spec it started
from.

## Every compilation pathway

The sketch above in full. Blue boxes are forms of the program, yellow ones are files, grey ones are steps, and
green ones run something. A step with a dashed border is skipped unless its flag is on. Defunctionalization
has no flag: it runs where the program, after any step before it, still uses a function as a value or has a
function that captures a variable. A name in brackets is the site's view of that stage. Only tests go down a
dotted arrow. A … is where one diagram goes on in another.

From source to a λ term, or to rxm, which the Turing machines and native code start from:

```mermaid
flowchart TD
    rxt[/".rxt"/] & rxc[/".rxc"/] & rxml[/".rxml"/] --> ast["surface AST"]
    ast --> infer("type inference") --> desugar("desugaring") --> core["Core"]

    core --> interp(["reference interpreter"])
    core --> term["de Bruijn term<br/>(λ view)"]
    term --> reducer(["normal-order reducer"])
    term --> rxlambda[/".rxlambda"/]

    core --> corepasses("known closures, inlining<br/>-O2")
    corepasses --> defunc("defunctionalization")
    defunc --> lower("lowering to rxm") --> cleanup("cleanup<br/>-O1, -O2") --> rxm["rxm program<br/>(rxm view)"]
    rxm <--> rxmfile[/".rxm"/]
    rxm --> rxmrun(["rxm interpreter"])
    rxm --> machines["Turing machines"] --> moreMachines(("…"))
    rxm --> native["native code"] --> moreNative(("…"))

    classDef file fill:#fdecc8,stroke:#b7791f,color:#3b2a08
    class rxt,rxc,rxml,rxlambda,rxmfile file
    classDef form fill:#dfe6fb,stroke:#4c5fb0,color:#1b2347
    class ast,core,term,rxm,machines,native form
    classDef opt fill:#eeeef1,stroke:#7a7a88,color:#2a2a33,stroke-dasharray:5 3
    class corepasses,defunc,cleanup opt
    classDef step fill:#eeeef1,stroke:#7a7a88,color:#2a2a33
    class infer,desugar,lower step
    classDef runs fill:#d5efdf,stroke:#2f855a,color:#12341f
    class interp,reducer,rxmrun runs
    classDef more fill:none,stroke:none,font-size:24px
    class moreMachines,moreNative more
```

From rxm to the Turing machines:

```mermaid
flowchart LR
    before(("…")) --> rxm["rxm program"] --> tm["unary or binary machine<br/>(TM view)"]
    rxm --> sym["symbolic machine<br/>(TM view)"]
    tm --> sim(["simulator"])
    tm <--> tmfile[/".tm"/]
    tm --> reductions("reductions<br/>--reduce") --> tmfile
    tm -.-> utm(["universal machine"])
    tm -.-> counter(["counter machine"])
    sym --> symsim(["symbolic simulator"])
    sym <--> symfile[/".tm"/]

    classDef file fill:#fdecc8,stroke:#b7791f,color:#3b2a08
    class tmfile,symfile file
    classDef form fill:#dfe6fb,stroke:#4c5fb0,color:#1b2347
    class rxm,tm,sym form
    classDef opt fill:#eeeef1,stroke:#7a7a88,color:#2a2a33,stroke-dasharray:5 3
    class reductions opt
    classDef runs fill:#d5efdf,stroke:#2f855a,color:#12341f
    class sim,utm,counter,symsim runs
    classDef more fill:none,stroke:none,font-size:24px
    class before more
```

From rxm to native code:

```mermaid
flowchart LR
    before(("…")) --> rxm["rxm program"] --> clif["Cranelift IR<br/>(clif view)"]
    clif --> cropt("Cranelift's<br/>optimizer<br/>--cranelift-opt<br/>speed")
    cropt --> clifinterp(["Cranelift's interpreter"])
    cropt --> jit(["Cranelift JIT"])
    cropt --> exe[/"executable"/]
    cropt --> mc["machine code<br/>(asm view)"] --> blink(["Blink, x86-64 only"])

    rxm --> llvm["LLVM IR, built<br/>through LLVM"]
    llvm --> llvmopt("LLVM's passes<br/>-O1, -O2") --> llvmjit(["LLVM JIT"])
    rxm --> lltext["LLVM IR text<br/>(llvm view)"] --> llstep(["LLVM IR stepper"])

    classDef file fill:#fdecc8,stroke:#b7791f,color:#3b2a08
    class exe file
    classDef form fill:#dfe6fb,stroke:#4c5fb0,color:#1b2347
    class rxm,clif,mc,llvm,lltext form
    classDef opt fill:#eeeef1,stroke:#7a7a88,color:#2a2a33,stroke-dasharray:5 3
    class cropt,llvmopt opt
    classDef runs fill:#d5efdf,stroke:#2f855a,color:#12341f
    class clifinterp,jit,blink,llvmjit,llstep runs
    classDef more fill:none,stroke:none,font-size:24px
    class before more
```

- **Flags.** The command line takes the flags shown. So does a view's flags line, except `--reduce`, and there
  `-O` doesn't run LLVM's passes. `--opt` and `--no-opt` switch single passes of rxm's optimizer, and `-O`
  sets Cranelift's optimizer too unless `--cranelift-opt` is given. `-O2` also lays the machines out with
  smaller call frames ([Turing machine backend](#turing-machine-backend)).
- **Files.** `emit` writes all but the source files, and the Cranelift IR, the LLVM IR text and the machine
  code as listings. `run` takes source, a `.rxm` file, which goes to the rxm interpreter alone, and a `.tm`
  file, which goes to its simulator alone.
- **Reductions.** `emit --lang tm --reduce` rewrites the machine to one-way tapes, one tape or two symbols, or to
  several of these in that order.
- **Native code.** The clif view lists the Cranelift IR before or after the optimizer. The machine code is for
  x86-64 or arm64. An executable is linked with `redextape-native-rt`. The LLVM JIT needs a build with the
  `llvm` feature; the LLVM IR text is written without LLVM.

## Crates

Sixteen crates under `crates/`.

| Crate | What it is |
|---|---|
| `redextape-core` | the languages, the type checker, the interpreter, and the λ and Turing machine backends |
| `redextape-native` | native code: a Cranelift JIT, standalone executables, and an LLVM JIT behind the `llvm` feature |
| `redextape-native-rt` | the runtime native code calls (heap, boxes, caps), split out so an executable can link it without Cranelift |
| `redextape-cli` | the `redextape` command, over `redextape-core`, `redextape-native` and `redextape-mc`; see [its README](../crates/redextape-cli/README.md) |
| `redextape-lsp` | the language server |
| `redextape-grammar-check` | compares each tree-sitter grammar with the Rust front end, span for span |
| `redextape-test-support` | shared proptest generators |
| `redextape-wire` | the statuses and values the WASM modules answer with, and the TypeScript generated from them |
| `redextape-clif` | the clif view's stepper, over Cranelift's interpreter |
| `redextape-mc` | a program's machine code as rows, for x86-64 and arm64 |
| `redextape-llvm` | the llvm view's listing and stepper: a program's LLVM IR as lines, run one instruction at a time without LLVM |

The other five are the `#[wasm_bindgen]` surfaces the site loads, each built into a package of its own
so the page downloads only what a view needs:

| Crate | Package | What it gives the page |
|---|---|---|
| `redextape-wasm` | `pkg/` | the compiler and the λ, rxm and Turing machine runs |
| `redextape-lsp-wasm` | `pkg-lsp/` | the language server, in a worker |
| `redextape-clif-wasm` | `pkg-clif/` | the clif view |
| `redextape-mc-wasm` | `pkg-mc-x86-64/`, `pkg-mc-arm64/` | the asm view, built once per target |
| `redextape-llvm-wasm` | `pkg-llvm/` | the llvm view |

`redextape-wasm` compiles to WASM through **eleven exported functions** — the eighth, `tapeNames()`,
labels the five tapes of a unary or binary machine from the lowering's own constants, so it speaks only
for machines this compiler produced; a symbolic machine's program names its own. `compileCore` keeps
Core, the base `SourceMap` and the λ leg once in `redextape-wasm`'s `Session`, while `parseFlags`
resolves a view's flags line and `ensureRxmFor`, `ensureTm`, `dropRxm` and `dropTm` create or drop
keyed rxm and TM legs per effective flag set on demand. `TmLeg`, in `tm_leg.rs`, is a TM leg of either
kind, a unary or binary machine's or a symbolic one's. `compileWithCaps` and `compileCoreWithCaps` are
`compile` and `compileCore` with run caps the caller sets, and are for tests alone. So are `compile`
itself and each `Session` method that answers for the default rxm or TM leg beside one that takes a key,
as `tmStatus` does beside `tmStatusFor`: the site calls `compileCore` and the keyed methods.

## The core crate

`redextape-core` has no dependencies at default features, which keeps it clean for WASM. `serde` and
`ts-rs` are optional, behind the `serde` and `ts` features.

### Front ends

redextape, rxC and rxML each have a lexer and a hand-written Pratt parser, and all three front ends give
the same surface AST. redextape's and rxML's parsers build it directly. rxC's builds a tree of its own,
closer to the source, which a separate lowering turns into the surface AST ([rxC](#rxc) has more). The
surface AST goes through Hindley–Milner inference (Algorithm W) and is then desugared to Core.
An integer literal starts as an `{integer}` variable, which unifies with `Int` or `Nat` alone and
becomes `Int` when nothing decides it. Malformed input gives `Diagnostic`s with spans, never a panic:
the workspace lints warn on `unwrap`, `expect`, `panic`, `todo` and `unimplemented`, and CI makes
warnings fatal.

Desugaring leaves the backends little to know about:

- **Equality.** Desugar reads the operand type of each `==` and `!=` from inference. A `Bool` operand
  becomes an `if` giving 1 or 0, a `Char` is its code point already, and a comparison of lists, strings,
  tuples, enums or structs calls a helper at the program's root, one per type, so every backend compares
  only numbers. An enum's helper compares the tags, then the fields of the shared variant; helpers that
  call each other, as a struct holding a list of itself needs, share one root group. The checker follows
  a declared type's fields at its arguments and refuses one that could hold a function or `Unit`, or
  whose fields grow past the [named result limits](#named-result-limits).
- **Strings.** `+` and `+=` on `String`s call a root `$cat0`, and an ordering of `String`s compares a
  root `$cmp0`'s 0, 1 or 2 (less, equal, greater) with 1.
- **`match`.** Arms are checked for missing and unreachable cases (`pattern.rs`), then lowered to `let`
  and `if`. A `let`, `for` or parameter pattern must cover its type and lowers the same way, with no
  test. A `let … else` (`Stmt::LetElse`) is one arm's test with the rest of the block under its names, and
  its `else` block, which must have Rust's type `!` (`never::fault`), as the other branch, so the rest needs
  no flag. `e?` is parsed as the `match` it means, `MatchForm::Question`, which
  lowers as any other; the checker, the printer, the binder and the lints read its operand and not the arms
  the parser made.
  The coverage check reads no types. It cuts a column of literals and ranges into intervals whose values
  all match the same rows and asks about each one, and it takes a number column as covered when its
  intervals hold every `Int` or every `Nat`. A range lowers to at most two comparisons, without one its
  type already answers, such as `0 <=` on a `Nat`: λ refuses the largest literals and unary overflows on
  them, and a match that covers a number type has them at its outer ends. `name @ p` is the
  `PatternKind::As` rxML's `p as name` is, told apart by which span comes first, so each binds its names
  in its own source order.
- **Exits in values.** A `return`, `break` or `continue` inside an operand, argument, branch, guard,
  loop head or `loop` value is lifted onto the statement spine: the children to its left run first, each
  kept in a temporary unless reading it again must give the same value (a called name is read in place
  only when no assignment in the program stores into it), and the rest is guarded by the exit's flag.
  A `?` holds the `return Option::None` of its second arm, so it is one of these exits. A `loop`'s
  `break value` sets a per-loop result slot. A labelled exit carries the number of loop
  bodies it crosses, which the parser counts, and each loop it crosses tests its flag before another
  turn. A `while` condition that can exit runs at the top of each turn of a `while true`. λ keeps its
  store only along the spine, so this hoisting is what lets it run these programs at all. A statement
  whose value always exits or faults ends its block, and nothing after it is lowered.
- **Enums and structs.** A constructor lowers to a pair of a zero-based tag and a list of fields, and a
  struct to a list of fields in declaration order, so a struct pattern reads each field it names with
  `$tail`s and a `$head` and tests no tag. Result types carry the reachable declarations, so
  decoders can recover names when reading compiled `.tm` and `.rxm` files.
- **The library.** List, `Option`, string and number methods and ranges are written in redextape
  (`src/library/*.rxt`). `library/option.rxt` also declares `enum Option<T>` (`library::types`),
  which `Sums::of` and `typeck::declare` add to any redextape program that doesn't declare a
  top-level type of that name, so it prints, matches and lowers as a declared enum; a program's own
  `Option` of another shape shadows it and refuses library methods whose type mentions `Option`. A
  method call that nothing in scope answers goes to the library, and desugar picks between methods
  of one name by the receiver's type. Only the functions a program uses are bound around it, under
  `$` names no user name can capture, and library nodes carry no span. rxML's library is three modules,
  `List`, `Option` and `String`, written in rxML (`src/library/{list,option,string}.rxml`) and named as
  `List.map`: after a constructor the parser reads `.` as naming a library module, so `List.map` is the
  variable `List.map`, and the checker, the arity pass and desugar ask `Library::named` for it only when
  no binding answers the name, so a user's own `map` and the constructor `List` stay as they were. The
  library is built once per currying mode and a program takes the one in its own mode, so
  `List.fold_left f acc xs` is three calls curried and one call all at once; desugar binds it under
  `$list_fold_left` (`$option_map`, `$string_length`). `option.rxml` declares `type 'a option`, which
  `library::types(Language::Ml)` reads with its doc comment. The parser seeds tables of its own with
  `option`, `None` and `Some`, which a test pins to that file, so every rxML program has the type. A
  program's own `option` of the same shape is the same type; one of another shape shadows it and refuses
  the library functions whose type mentions it. rxC's library is
  `src/library/list.rxc`, parsed in a library mode that needs no `main` and reads `T` as a function's
  type parameter (a user program cannot write `T`). Its functions are plain (`Kind::Functions`, Core
  names `$c_length` and the rest): `typeck` and desugar ask `Library::named` only when no local or
  program function answers, so a program's own function or local of the same name wins.

### λ backend

`src/lambda/` lowers Core to de Bruijn terms: Church `Nat`, `Int` as a Scott pair of a sign (a `Bool`,
true below zero) and a Church numeral, Scott `Bool` and `List`, the call-by-name Y for recursion, and
store-passing for `mut` and `while`. The normal-order reducer reports the redex path at each step, and
the answer is decoded by type. The λ text form round-trips: the parser and the printer keep what they have
open in a list, not on the call stack, and the parser reads back any term the printer writes whole, which is
one nested no deeper than `MAX_TERM_DEPTH`. It refuses a deeper term, so nothing it reads prints cut short.

Normal order skips a fault that nothing reads, which every strict backend reaches. So `desugar` wraps each
value that may fault and may go unread in `Core::Demand`, with the shape `typeck` gives its type: a
statement's value, a `for` loop's list or bounds, a `match`'s scrutinee, a record literal's base, and each
part or branch value that an exit after it may leave unread. A value that can't fault, such as a literal or
`cons(i, xs)`, gets none. `lambda/force.rs` lowers the shape to a term that walks the value, down to each
number, flag and list cell, before the rest of the program gets it, so a fault inside it happens there. An
argument, a function, a value whose type the function leaves open, and what lies past the first
`MAX_SHAPE_NODES` nodes of a type are not walked; [the guide](language.md#λ) lists every error λ can skip.

`let mut` and the statements around it share a store, a tuple of the variables' values. The reducer shares
nothing, so a store passed on as a term runs the statements that built it again at each read. Where a
block holds a `Demand`, a `panic` or an `assert`, `lower.rs` works each statement's store out to its slots
before the next statement, or the next turn of a loop, gets it: each statement then runs, and runs once. So a
loop's test that may fault is in a `Demand` too, though λ reads it on every turn anyway: without one, nothing
would run the loop. An `if` statement that cannot leave its block gets a `Demand` whether or not it can fault,
so a block holding one is worked out too.

A block with none of them runs what is read and no more, since λ answers a program whose endless loop nothing
reads. `lambda/stores.rs` reads Core for three places where a store in it is worked out all the same:

- **After a turn of a loop,** where the loop's next test is certain to read a slot, and a test in the body that
  every turn reaches reads a variable the loop carries from turn to turn. Left unworked, each such test
  would run the turns before it again, and the cost would multiply by the turn.
- **Within such a turn,** the store that each statement leaves, and the one that each `let mut` and assignment
  changes, where a read of it is certain. Left to the end of the turn, every statement would put each slot one
  projection deeper, and the more a turn did, the fewer turns λ could step.
- **After an `if` or a loop** outside any loop, or a block that holds one, where what follows is certain to read a
  slot, and may read the store more than once or calls a `fn` or closure.

Where a read of a store is certain, whatever built it runs anyway, so working the store out runs nothing new,
whether or not a loop in it ends. The rest of the block is an argument of this walk, so it nests no deeper for it;
in a block that may fault, it stands inside the walk. Every other store is passed on unworked: a plain loop gains
little from the walk, and would nest past the depth λ can step. So is the value that a `let mut` or an assignment
gives its slot, since it may be that nothing reads it.

A `Demand` changes nothing for the strict backends. The interpreter runs the value inside it, and the rxm
lowerings start from `Core::without_demands`, so inlining, known closures, defunctionalization and tail
calls match the same shapes they would without it.

`term.rs` keeps each node's depth and highest free index, so `shift` and `subst` return their
argument's own allocation when it can't be affected. That sharing is what keeps nested mutually
recursive functions from blowing up. [The history note](superpowers/notes/2026-12-17-doc-history.md#the-λ-sharing-hazard)
has the four designs that were dropped.

### Turing machine backend

`src/tm/` lowers Core to rxm and rxm to a multi-tape Turing machine. Functions used as values are
defunctionalized. Numbers are stored in fixed-width fields in one of two encodings, `Unary` or
`Binary`, except on the symbolic machine below. Both encodings ZigZag-code an `Int` first, 0, -1, 1,
-2, 2 … as 0, 1, 2, 3, 4 …, so their machines still store only naturals. The opt-in optimized form
that `RxmForm::Optimized`, `-O2` and `--optimize` ask for first turns each call of a known closure
into a direct call (`known_closures.rs`) and copies small non-recursive functions into their calls
(`inline.rs`) before defunctionalization, then runs a cleanup pass (`cleanup.rs`) over rxm: copies
forwarded, constants, identities and branches on known values folded and repeated pure computations
reused within a block, jumps threaded, dead code removed, tail calls turned into jumps and registers
shared, keeping the same value and the same first fault. A tail call becomes a jump to the caller's
own entry, or to a callee whose every way in is a tail call reached from one externally called
function. In every other cycle of tail calls the tail calls between its functions become jumps, and
each function a call still enters gets its own copy of the whole cycle. A cycle is copied only when
its bodies hold no other call, since a copied call would be a new call site and the TMs pay for each
site, and a cycle whose copies would pass `MAX_CLEANUP_INSTRS` keeps its calls. If the copies take
the program past `MAX_CLEANUP_LIVE`, or past what `lower_tm` builds (its `*`, `/` and `%` counts, or
its state ceiling, in the frames the machine will be laid out with, at a width the program without
copies builds at), no cycle in the program is copied.

`OptConfig::from_flags` is where a level and its `--opt` and `--no-opt` flags resolve, for `run` and
`emit` alike. `flags.rs` reads the same flags, with `--encoding`, `--field-width`, `--reg-tapes`,
`--cranelift-opt` and `--target`, as one view's flags line (`parse_line`), and a CLI test holds it to
what `emit` accepts, but for a TM line that names no encoding, where each has its own default, and a clif,
llvm or asm line that names `live-frames`, which `emit` and the site's `view-flags.ts` refuse and
`parse_line` takes. `view-flags.ts` refuses that pass in an rxm view too, where `emit --lang rxm` takes it.

The optimized form's machines, the symbolic one below among them, also use live-`Loc` frames
(`FrameMode::LiveLocs` in `lower_tm.rs`). As built, a `Call` pushes its return tag and then every
local, and `Ret` restores them all before it reads the tag; a live-`Loc` frame holds only the locals
the caller reads after the call, with the tag on top, so `Ret` reads the tag first and restores just
that call site's locals. A program the liveness analysis declines keeps full-bank frames, and so does
a machine whose per-site restores pass the state ceiling, whatever the program's other machines do.

Each of those rewrites, the cycle copies apart from the tail calls they serve, and the live-`Loc`
frames, is an `OptPass` (`tm/opt.rs`), which an `OptConfig` turns on or off.
`lower_program_mapped_with` runs the Core passes a config turns on and then `cleanup::cleanup_with`,
which runs its rxm ones in the order above; `OptConfig::frame_mode` picks the frames. `OptLevel::O0`
runs none and is the program as built, `O1` runs the cleanup passes that stay within a function and
never add an instruction, and `O2`, which is `RxmForm::Optimized`, runs every pass. A pass turned off
stays off: what a tail call's jump leaves unreachable is removed only under `dce`, and `tco` renames
each function's locals apart only for `reg-share`.

A `.tm` file has one of two forms, one for a unary or binary machine and one for a symbolic machine.
`parse_tm_file` (`tm/file.rs`) reads either, and the header's `encoding` line says which one a file
has. A file describes itself, so a foreign simulator can run it knowing nothing about this project. A
unary or binary header records the initial tapes. In a symbolic file they follow from the header's list
of tapes, and the module doc of `tm/symbolic/syntax.rs` is the whole format.

Three reductions rewrite a finished unary or binary machine, to one-way tapes (`one_way.rs`), to one
tape (`single_tape.rs`) and to two symbols (`two_symbol.rs`). `universal.rs` is a universal machine that
runs any such machine, and `src/counter/` reduces one to a counter machine. Each of them takes a machine
whose cells are characters, so none takes a symbolic machine.

`src/tm/symbolic/` is a third machine, the symbolic one, with its own machine type, rules and simulator.
A cell holds the blank, the mark `#`, a `u64` or an `i64`, and a rule has a guard, writes and a move
for each tape, so `add rr, r0, r1` is the one rule `rr := r0 + r1`. Signed arithmetic, `n2i` and a
negative literal write an `i64`, so `-3` is `-3` on the tape, with no ZigZag code. A signed literal
from 0 up is a `u64`, whose word is the same. The machine is lowered from the rxm `Program`, as built
or optimized, and never reads Core. Its final tapes become an `RxmOutcome` for rxm's decoders, so it
has no decoder of its own. Its arithmetic is `eval_bin`, the function `run_rxm` uses, so `add` and
`mul` saturate at `u64::MAX` where the unary and binary machines overflow. As on those two, a fault
spins until the step cap, here in its instruction's `pc{i}.fault` state, and a signed result no `i64`
holds halts in the state `overflow`. `MachineKind` lists all three machines; `EncodingKind` still lists
the two whose cells are characters.

By default each register has a tape of its own whose head never moves, so an instruction that touches
only registers takes one step; `pairs`, `boxes`, `work`, `stack`, `heap` and `box` follow. The number
of register tapes is a compile parameter, `RegTapes`, and `resolve_reg_tapes` is the one place `Auto`
is decided: a tape per register, capped at `MAX_REG_TAPES` so the machine stays within `MAX_TAPES`.
Below a tape per register, the registers the code names most keep their own tapes and the rest share
one, whose head the lowering tracks and walks back to its first cell at every label and every call.
`redextape emit` and `redextape run` take the machine as `--encoding symbolic`, with `--reg-tapes` for the
number of register tapes, and build a binary one by default. The web app runs all three machines, each
TM view the one its flags line asks for, with the register tapes on `Auto` unless the line has
`--reg-tapes`. Both of its defaults are the symbolic machine: `DEFAULT_ENCODING` in
`web/src/examples.ts`, which a first visit opens on, and `VIEW_ENCODING` in `flags.rs`, which a TM
view's flags line means when it names no encoding.

### Shared layers

- `sourcemap` maps a `NodeId` to its λ-subterm path, rxm instructions and Turing machine states.
  `Prepared` holds Core once with per-`OptConfig` lowerings, and `SourceMap` honours `FrameMode`:
  `build_base` records the λ and source maps once, while `build_prepared_with`, `build_tm_map`,
  `build_symbolic_tm_map` and `rxm_owners` build per-lowering maps matching that config's lowering and
  frame layout.
- `trace` gives both backends one vocabulary of step events, stepped lazily, so a renderer never holds
  the whole run. The symbolic machine has a cursor of its own, `SymbolicCursor`
  (`src/tm/symbolic/cursor.rs`).
- `analysis` classifies tokens for all six text formats. It gives classes, never colours.

## The site

`web/` is TypeScript with Vite and CodeMirror 6, and no framework. It has seven kinds of view:

| View | What it shows | Steps |
|---|---|---|
| source | the editor, with diagnostics, hover and tree-sitter highlighting | |
| λ | the term, as a tree you can fold | one β-reduction |
| TM | a unary, binary or symbolic machine: its tapes, its rules and a state diagram | one move |
| rxm | the register machine's listing | one instruction |
| clif | Cranelift IR, as built or optimized | one instruction, in Cranelift's interpreter |
| llvm | the module the LLVM backend builds, before any pass | one instruction, in redextape's own stepper; a function's setup is one step unless the view steps through it |
| asm | machine code for x86-64 or arm64 | x86-64 one instruction, in Blink; arm64 is a listing only |

Each TM, rxm, clif, llvm and asm view has a flags line of its own. The box in the view's header
(`flags-box.ts`) and the settings in its `⋯` menu (`flags-menu.ts`) both write that line, through
`applyLine` in `main.ts`. The lines are the workspace's (`Workspace.flags`), by view, so they are stored
with the layout. A share link carries those of the views on screen, for the kinds they are now, and the
step of each run they show.
`view-flags.ts` asks `parse_line` in `flags.rs`, by `parseFlags`, what a line means. It adds two rules:
it refuses a line past the parser's length before it reaches wasm, and it refuses `live-frames` outside
the TM view, where that pass has next to nothing to change. A view with no line stored for it is at
`DEFAULT_LINE`.

The page can hold several runs of a kind, each under its own key. Views whose lines come to one key share
its run, with its step and its play. `view-legs.ts` asks for the runs the views want, moves a view once
its new run is ready, and drops a run that nothing wants or shows. A change of one view's line starts
no compile: the worker is asked for that view's run alone. The page wants an rxm and a TM run even with no
such view on screen (`pageRun` in `main.ts`): that of the first view in `viewsOfLeg`, which has the views on
screen first and then those hidden last, or the default's where there is none.

Each run is recorded into a history with a byte budget, which drops its oldest steps as the run goes
on. The runs, λ's among them, share five whole histories: up to five runs have a whole one each, and
more than five, as when every kind of view is open, have an even share, set as each is asked for. A run
that reaches its step cap stops, and `[continue]` raises the cap and records on.

The clif, llvm and asm packages are fetched only when their view is to be shown. The x86-64 stepper
also loads ISC Blink, built for WASM and committed under `web/vendor/blink/`.

`session-worker.ts` and the page key legs by `LegKey`: rxm lowerings are reference-counted across
`rxm`, `clif`, `asm` and `llvm` consumers so shared `OptConfig` lowerings stay until the last
consumer drops, and a `BlinkPool` of `BlinkRawModule` instances gives each concurrent x86-64 `asm`
leg its own callback bridge. `LinkIndex` keys `rxmOwners` and `tmOwners` per flag set so a clicked
`pc` marks a matching instruction only in views sharing its `rxmKey` and never crosses between
programs.

## The language server

`redextape-lsp` speaks LSP over stdio and calls the same front ends as the command-line tool.

| | `.rxt` | `.rxc`, `.rxml` | `.rxm`, `.tm` | `.rxlambda` |
|---|---|---|---|---|
| diagnostics | yes | yes | yes | yes |
| formatting | yes | no | yes | yes |
| hover, definition, references, symbols | yes | yes | yes | no |
| rename | yes | yes | yes | no |
| completion | yes | yes | no | no |

Formatting answers one edit that replaces the whole document, an empty list for a document that is
already formatted, and `null` for one that does not parse or whose form has no printer. The λ printer
writes no final newline, so a `.rxlambda` document keeps the one it has, or has none.

`lsp-server`, the transport, is used only in `main.rs`. Every other file is a pure function from one
client message to the messages that go back, which is what lets `redextape-lsp-wasm` run the same
server in the browser. It sends no semantic tokens, because the grammars do the highlighting.

Each open document keeps what requests read of it for as long as its text stands: its line index and
name index from the moment it changes, and a source form's parse and inferred types from the first
hover that needs them.

`main.rs` reads the frames itself. A frame whose body is no JSON-RPC message is answered with a
JSON-RPC error, `-32700` for a body that is not JSON and `-32600` for the rest, and so is a request
whose id is not a string or a 32-bit integer; the session and its open documents go on. A malformed
response is dropped, since nothing answers a response. A notification the server acts on is obeyed with
`"id": null` too, as JSON-RPC 1.0 writes one. A header it cannot read ends the server, since nothing then
says where the next frame starts.

A `didChange` with another message already waiting behind it is taken without being published. Its
diagnostics go out before the next message that is not a `didChange` is handled, or when nothing is
waiting, so a run of queued edits is analysed once, as its newest text. A `$/` notification, such as a
cancel, and a response read no document and don't end a run. `redextape-lsp-wasm` is handed one message
at a time and publishes at every change.

A rename never changes what the file means, and `rename.rs` in the core checks that on a copy: it makes
the edits, reads the copy back, and answers only if every name still refers to what it did and no error is
new. Otherwise the editor shows the reason, before it asks for a name where every name would be refused.
A new name may match a library function the file doesn't use. A record field written as its name alone
(`Point { x }`, `{ x; y }`) is a label and a variable at one place, so a rename of either writes it out
(`x: w`, `{ x = w; y }`). The tag of an rxC `typedef struct point { … } point;` can't be renamed, because
the shared tree names are read from holds no second `point`. Nor can the state `overflow` of a `.tm` file
of either form, because the tools tell an overflowed run by that name.

A file with a parse error renames nothing. Any other error can hide what the checker would say of a
rename, so while a file has one, a rename is refused where that could matter:

- The new name is one the file already writes, or one of the language's own that could clash, as `None`
  could.
- The file also writes the old name, outside comments and literals, anywhere that is not a known use of the one being
  renamed. A mistake can hide that the two are one, as in a `let fact` that calls itself without its `rec`, or
  `Dot` in a pattern that should say `Shape::Dot`. The mistakes that can do so have no end, so no place is left out:
  `x` in `let x = p.x` waits too, as does a parameter while another function's has its name.
- The old name is that of a library type or one of its variants, such as `Option` or `None`, since `?` and library
  methods use that type without naming it.

A rename goes by the file as it stands. Where a mistake makes a name mean something else, as `f = a` for
`let f = a` does, it follows what is written.

Completion (`complete.rs` in the core crate) can't read the tree of a half-written program, since the
parser drops what is unfinished. It puts a name the file doesn't hold in place of the word at the cursor and
parses the file again. If the parser drops the name, it closes what is open at the cursor (`complete/unfinished.rs`),
such as a bracket, an `if` with no body or an rxML `let` with no `in`, one level more at each try, from the
innermost out. The number of tries has a limit. Once the name is in the tree, the binder's scope there gives the names.
The checker gives a field's or method's receiver its type, a later use of the receiver included.

The answer is `null` where nothing is offered: in a written type, at the start of a pattern, at a field's label in
a struct literal or an rxC initializer, at an enumerator after `case`, at a loop's label, where a name is being
declared, after a whole expression, and in comments and literals. The site sends no completion request.

[Grammars](../grammars/README.md) covers editor setup.

## Front-end details

### Conditions with `let`

`if let` and each turn of `while let` evaluate their scrutinee once on the strict backends. λ walks one that
may fault before the test, even when the pattern reads nothing of it, as it does any `match`'s. So
`if let _ = panic("head") { 1 } else { 2 }` faults on every backend: the reference, rxm and native report
`head`, and λ and every Turing machine run to their caps.

Let conditions use a lower parser depth limit because they introduce extra match and block nodes. A `?`
costs five of the ordinary limit's levels, since checking one takes more of the stack than a level of nesting
allows for, and one of the lower limit's.
Variant patterns can use up to 127 fields within the 256-node pattern budget. Wider constructors can
still be built and covered by a wildcard. The same node budget applies to the whole missing case,
including surrounding patterns; if it exceeds the budget, the checker reports a coverage limit.

### Type aliases in redextape

`type Pair = (Int, Int);` is a `Stmt::TypeAlias`, the node an rxC `typedef` and an rxML abbreviation give.
The lexer makes `type` a keyword only where an identifier follows it, so it stays a name everywhere else.
`typeck::declare` notes every alias with the program's other type names, then resolves each after the
aliases its target names, so they may stand in any order. A set of aliases that reach one another is
refused once, at its first; a cycle through an `enum`'s or a `struct`'s fields is none, because those are
not followed. An rxC or rxML target names only the aliases above it, so theirs are read as they come, and
one declared further down is an unknown type.

A path, struct literal or struct pattern through an alias is refused, and the binder still points its name
at the alias, so the editor leads from the error to the declaration.

An alias's type is copied where it is used, so each copy is priced first. The copies one target makes share
`MAX_INSTANTIATION_WORK` nodes, every copy in the program, its discarded code included, draws on
`MAX_FIELD_TYPE_WORK` more, and none may nest deeper than `MAX_PARSE_DEPTH`, which a written type may reach.
The price is redextape's alone: an rxC target is checked only for its depth, and rxML's parser has already
priced its own. An alias whose type was refused gives each use a fresh type, so it is one error. One that
names an alias refused for its size is refused with it and has no error of its own, and the budget that
every use shares is reported once, at the use that ran past it.

The lexer refuses a number larger than any `Nat` and gives its token no value, so no later step can take
another number for it: the parser reads `_` for it in a pattern and an error node in an expression.

### rxC

**Its own tree.** The parser builds the nodes in `src/frontend/c/tree.rs`, which keep forms the surface
AST has no node for, such as `x++`, `c ? a : b`, a `switch`'s sections and a declaration of several
names. `lower.rs`, beside it, then turns the whole program into the surface AST. Lowering can't fail and
reports nothing: every error the front end gives comes from the lexer or the parser. What the parser's
tables resolved and the tree leaves out, such as the struct a `{.x = 1}` builds, lowering reads from
`Facts`. The parser also lowers a `switch`'s sections once it has read the whole `switch`, to check how
control leaves each one, because `exits.rs` reads the surface AST.

**`for` loops.** An absent or literal-`true` test with a body that must leave the function on the
first turn is desugared to one scoped block. The proof follows the taken branch of a literal `if` and
considers both branches of other tests. A reachable `break` or `continue` targeting that loop rules
out the shortcut. An initializer or potentially reached step that may fault or diverge carries a marker
for λ lowering. The strict backends evaluate the clause normally; λ declines it, because normal-order
reduction could discard its result or store update.

**Structs and enums.** `struct` uses the shared record representation, with copies and arguments
passed by value. Initializers evaluate in written order and results print in member declaration order.
An `enum` tag names `int`, and its enumerators are compile-time constants, which can be negative. C
allows `_` as a struct tag or member name, but a result that needs such a declaration can't be emitted
to `.tm` or `.rxm`, whose type headers reserve `_`.

**`typedef` and declarations of several names.** `typedef T name;` lowers to the `Stmt::TypeAlias`
redextape's `type` builds, which the type checker resolves to `T` wherever `name` stands, before any
struct's members are read; it binds `name` as a `DefKind::TypeAlias` in the type namespace and adds
nothing to Core. An untagged `typedef struct { … } name;` or `typedef enum { … } name;` declares the struct
or enum under `name` itself, so `struct name` stays undeclared. A tagged one declares the tag and the alias
side by side, or the tag alone when `name` repeats it. The parser reads every top-level declaration before
any function and keeps the names in a table, so a typedef's name is a type wherever a type can start, also
in a function above its declaration, and a compound literal or initializer reaches a struct through one.
Hover keeps the name as written, and type errors name the type it stands for. `T a = e, b = f;` and
`T x, y;` lower to one `Stmt::Let` or member per name in the enclosing block, in order, each later name
with an unwritten copy of `T` so navigation finds `T` once; a `for` holds its declarations in
`StepLoop.init`, scoped to the loop.

**`switch`.** A `switch` on an `int` or a `nat` lowers to a match, with stacked `case` labels sharing
an arm and `default` tried last. A section that is followed by another must leave on all paths or end
in a direct `break;`. A `continue` inside a switch targets the enclosing loop, including its `for`
step. Exit checking and desugaring follow the taken branch of a literal `if` in a section. A numeric
`case` label must fit the type switched on, and an enumerator's value must fit in an `int`.

Every backend evaluates a `switch` scrutinee once, including for empty and default-only switches:
`switch (head({})) { default: return 19; }` faults on every one, with λ and the Turing machines stopping
at their caps. λ walks the scrutinee before the cases, as it does any statement's value.

**Characters and strings.** A character literal lowers to its ASCII code (`Expr::Nat` at its source
span) and a string literal to an `Expr::List` of codes, with adjacent literals joined into one list
and no terminating zero. Only C's simple escapes are read (`escape::scan_in` with `Language::C`);
`\0`, octal, hex and universal escapes, and characters past ASCII are refused. `char` names `int`
wherever a type stands (values and diagnostics say `int`; hover keeps the written word), and a
`case` label or enumerator value may be a character.

**`?:` and `do` loops.** `c ? a : b` lowers to an `Expr::If` whose blocks hold only a tail, so only
the chosen arm runs, the condition must be `bool`, and it counts two levels against the parser's
depth cap. `do body while (c);` lowers to a body-first `StepLoop`, which desugars to
`let mut $more{n} = true; while $more{n} { body; $more{n} = c }`, handing the recheck to `loop_at`
as a guarded step at the test's span so `continue` reaches it and `break` and `return` skip it; the
test doesn't see the body's names, and exit checking ignores it when the body leaves on the first
turn.

**Depth limits.** Switches and contextual struct initializers use a lower parser depth limit because
they add parser frames and AST levels. Member reads and assignment targets count each member against
the enclosing depth limit, including targets in `for` clauses; a read's members count on top of the
deepest level its receiver reached, so chains under parentheses add up. A typedef's name counts the
levels its type would written out, so a chain of typedefs that name each other can't nest a type deeper
than `list<…>` can. A type named by its tag is charged none where it is written, so a chain through tags
that nothing declares gets past the parser, which reports the tags. The type checker holds that chain to the
same limit: it leaves a use that would nest deeper to inference, without a message of its own.

### rxML

**Currying.** By default, functions take one argument at a time. The all-at-once mode
(`Currying::AllAtOnce`, `--ml-currying all-at-once`, the language server's and the web package's
`ml.currying`, *functions* in the app's source view menu) lowers a function of several parameters as
one function and an application as one call. A pass after parsing gives each call of a known name what
that name owes: one call when the counts match, a call of the rest on the result when there are more
arguments, and a closure over fresh `$` parameters when there are fewer. The map-fold example hits the
fitted Turing machines' default step caps when curried, and returns `9` on every backend under
all-at-once. Where a curried program's Turing machine stops at the caps, the command-line tool and the
app both name the other mode.

**`type` declarations.** `type 'a option = None | Some of 'a`, with `and` for a recursive group, is a
`Stmt::SumType`, the enum redextape's `enum` declares. A parameter `'a` is stored as `A` and printed
`'a`. The parser keeps a table from each constructor to its type and field count, so it resolves
`Some 3` and `Rect (2, 5)` itself: one `Expr::Call` of an `Expr::Qualified` with every field, in both
currying modes, whose type span is empty at the constructor's start so navigation sees no type written
there. A single payload is an atom, so `Some x :: r` is `(Some x) :: r`. Patterns take the same forms,
and `Rect _` or `Rect (_)` matches every `Rect` regardless of its fields. A declaration group publishes
its constructors only once the whole group parses and its names have been checked. A known constructor
missing its payload still links to its declaration in the editor.

The token cap also bounds two expansions separately across the program: type arguments repeated in
each constructor's result, and extra wildcard fields generated by patterns such as `Rect _`.

**Records.** `type point = { x : nat; y : nat }` is a `Stmt::RecordType`, the struct redextape's
`struct` declares, and the parser checks that no field name is declared twice in a program. It keeps a
table from each field to its type, so `{ x = 1; y }` becomes an `Expr::RecordLit` named after the type
of its first field, with an empty type span at `{`, and `{ p with x = 3 }` one with `p` as its base.
`p.x` is an `Expr::Field`, read after an atom and tighter than application. Where the receiver's type
is not yet known, as in `fun p -> p.x`, the checker takes the record type that declares `x` and unifies
the receiver with it. An rxML update runs its base before the fields written, so desugar binds the base
first for rxML and last for redextape. Values print as `{ x = 1; y = 2 }`, with lists and tuples
inside in ML's own spelling.

A record pattern, `{ x; y = p; _ }`, is redextape's `PatternKind::Record`, its type found from the first
known field as a literal's is and its type span empty at `{`, so navigation reads no type there. The
parser always sets `rest`, which is how the checker knows that fields may be missing: a written `_` or,
at no width, the place before `}`.

**Abbreviations.** `type pair = int * int` parses to the `Stmt::TypeAlias` rxC's `typedef` lowers to,
and the checker reads it through the same way. The checker takes rxML's abbreviations as they come and
copies a target at every use without pricing it, so the order of a group, a cycle in it and the size of
each target are the parser's to settle first (`frontend/ml/abbreviations.rs`). A group's
abbreviations are emitted each after those it mentions, ahead of the group's variants and records. The
components of that graph are its cycles, each one error at its first name; a variant or a record is no
step of one, as a constructor or a field stands between the type and itself. Then every type the group
writes is priced as if written out: a name costs the levels of what it stands for against the parser's
depth limit, a target holds at most `MAX_INSTANTIATION_WORK` nodes, and all of a program's uses copy at
most 16 times that. A refused abbreviation keeps its name, so a use of it still parses, and a program
with one is not checked, so no use is reported for what the type would have been. The editor shows what
was written (`TypeExprKind::Refused`), and its inference reads the type as `_`. All at once, an
abbreviated arrow counts as one in parentheses, since only an arrow written bare to the right of
another joins it.

**Annotated expressions.** `(e : t)` is `Expr::Annotated`, which the checker treats as a `let`'s written
type and desugar lowers to `e` alone, minting no id, so an annotation that changes no type changes no
Core. Desugar and the arity pass look through it where they ask for a bare literal or name:
`-(3 : int)` is the literal -3, and `(add : t)` owes the arguments `add` does. In `(a, b : t)` the tuple
spans its parts alone.

**Pipes and `as`.** `x |> f` parses to `let $argN = x in f $argN`, so `x` runs first, with the call's
span starting at `f` as if `f $argN` were written, and `f @@ x` is the call `f x`. All at once, while a
known `h` still owes arguments after `a`, the arity pass merges `x |> h a` into the one call `h a $argN`
and `h a @@ x` into `h a x`, so no closure holds `h a` between the two calls. `p as x` is
`PatternKind::As`, read as OCaml reads it: below `|`, and in parentheses below `,`, so `(p, q as x)`
names the tuple, while an `as` goes on as the first part or alternative of a later `,` or `|`. Coverage
reads it as `p`, the checker gives `x` the type of the value `p` matches, desugar binds `x` to that
value beside `p`'s own names, and the binder records `x` as a pattern binding, so go-to-definition and
references reach it. Both count toward the parser's depth limit where their lowered trees end: an `as`,
or parts joined by `,`, costs a level on top of the height of what it holds, and a `|>` chain is refused
once its deepest operand, plus two levels a `|>`, passes the limit. `@@`'s operand costs the level a
parenthesis around it would, as a partial application lowers `h @@ x` and `h (x)` alike.

**Tuples, patterns, strings and `function`.** rxML's tuples are the shared `Expr::Tuple`,
`PatternKind::Tuple` and `TypeExprKind::Tuple`, of 2 to 64 parts, always in parentheses. A constructor's
field list and a tuple are spelled alike, so the parser reads `P (a, b)` as fields only when `P`
declares several, and `P of (nat * bool)` is one tuple field. A parameter written as a pattern,
`(a, b)`, `{ x; y }`, `_` or `((a, b) : t)`, or one of those named whole by `as`, `(a, b as p)`,
becomes a fresh `$argN` parameter and a one-arm `match` on it around the body (`lower::patterned`), so
it is checked for exhaustiveness as a `match` is; a later plain parameter that reuses a name a pattern
bound is renamed and rebound inside that `match`, so the later one wins. `function arms` is a `fun` of
one such parameter matched at once, and `let rec f = function …` gives `f` that parameter.
`let (a, b) = e` is a `Stmt::LetPat` holding a tuple or record pattern, or one of those, a name or `_`
that an `as` names whole. The binder records no `$` name, so navigation sees only what the source
writes.

`fst` and `snd` are not prelude names: where nothing binds them, typeck gives each the type
`'a * 'b -> 'a` (or `'b`) and records a `TypedSite::PairPart`, which desugar lowers to a lambda over
`project_at`. Characters and strings read through `escape::scan_in` with `Language::Ml`, which refuses
`\0` and prints NUL as `\u{0}`; `^` is `BinOp::Concat`, typed `string` on both sides and lowered to
the string `Add`, while rxML's `+` stays on numbers, `int` or `nat`. `/` and `mod` are the shared
`Div` and `Mod`.

**Editor recovery.** In the outline, a declaration's range includes parentheses around its body and the
selection range covers only the name. When an unfinished declaration reads the next `let` as a local
binding, recovery can return to an aligned declaration that is still missing its `in`, even if another
item follows it on the same line. A local binding that already has its `in` leaves the diagnostic at
the failing expression.

## Linking an executable

`link_executable`, in `redextape-native`'s `aot.rs`, links an emitted object with the staticlib of
`redextape-native-rt` through the C compiler. It first builds the staticlib, with a `cargo build --release` in the
checkout `redextape-native` was compiled from, whatever directory the caller is in, and takes the file
cargo names in its messages. The build is for the target `redextape-native` was compiled for, whatever
target the environment or a cargo config sets. A build that fails is an error: a staticlib already on disk
is never used in its place. So linking needs the compiler `CC` names or `cc`, the checkout, and the
`cargo` that `CARGO` names or the one on the `PATH`. They are checked in that order, and each has an error
of its own. `CC` may carry arguments after the compiler's name; `CARGO` names one program.

The C compiler is asked for a linker with `-fuse-ld`: the one the environment variable `REDEXTAPE_LINKER` names,
or, without that variable, the first of mold, wild and lld on the `PATH`. No linker is asked for if none of them
is there, if the variable is `default` or empty, and on macOS without the variable. The same goes, without the
variable, for an argument of `CC` that starts with `-fuse-ld` or `--ld-path`: that is a choice already, and it is
kept. If the variable names a linker too, both are passed, and gcc and clang take the last `-fuse-ld`, but clang
puts `--ld-path` first. A link that fails is tried again without the `-fuse-ld` added here, and nothing says so: a
name the compiler doesn't know is ignored.

On Linux the link asks for `--gc-sections`. The staticlib holds all of `redextape-core`, with much that no
program calls, and GNU ld and lld keep that unless told not to. macOS has `-dead_strip` for the same, which is
not passed because it has not been tried.

The object and the staticlib have to come from the same source: they share the functions the object calls
and the layout of the configuration described below. The runtime's entry, `rt_run`, holds them to it. Its
linker symbol is `rt_run_` and 16 hex digits, a hash that the runtime's `build.rs` takes over the path and
bytes of every file in the `src/` of `redextape-native-rt` and of `redextape-core`, which the runtime
decodes and prints through. Files and directories whose names start with `.`, end with `~` or stand between two
`#` are left out, since an editor's swap, backup and auto-save files are not source. The paths are relative to
the checkout, so features, profile and the checkout's own place leave the hash alone.

The object calls the entry by the name it had when `redextape-native` was compiled. If a file has changed
since, the staticlib defines another name and the link fails. After a failed link, `link_executable` looks
for the name the object calls in the staticlib's bytes. If it is not there, the error says that the
checkout has changed; otherwise the error is the linker's own output.

`redextape emit --lang exe` reaches this through `redextape-cli`'s `exe.rs`. The link leaves its object beside
its output, so the command links in a temporary directory of its own and then writes the executable to the
`-o` path as it writes any other output: whole, in one step, with execute permission added. A build that fails
leaves that path as it was.

## AOT result types

The native executable's runtime configuration names the program's language, so that its value prints as
that language writes it, and stores the whole result type. The language is one byte, just before the
type: `0` redextape, `1` rxC, `2` rxML.

Type tags are bytes: `0` Nat, `1` Bool, `2` Unit, `3` List (element type), `4` function (parameter
count, parameter types, result type), `5` Char, `6` String and `7` tuple (part count, part types). Named
types use tag `8` (name, argument count, argument types); tag `9` is a parameter index inside a
declaration.

Tag `10` wraps the root type with its declaration table. It stores the declaration count, then each
declaration's name, kind byte (`0` enum, `1` record), parameter count and parameter names. An enum
stores its variant count followed by each variant's name, field count and field types. A record
stores its field count followed by each field's name and type. The root type follows the table.
Tag `11` is `Int` (no payload). Counts and indices are little-endian `u64`s; strings store their
byte count followed by UTF-8.
For types with declarations, both the AOT writer and reader require the root and each declaration
field type to round-trip through the compiled-header validator. In the 2026-12-14 review, a field
with 64 nested list types was accepted and one with 65 was refused.

## Named result limits

The type checker checks the size and depth of struct field types before expanding type arguments.
It uses the same per-type work and depth limits as compiled results, with a separate total budget
for field types within an inference run. This keeps a chain of reads from repeatedly doubling a
generic type in memory.

Typed λ, rxm and Turing machine decoders, the value printer and the heap views use the same
container depth and named-type instantiation limits. As of 2026-12-14, a path fits up to 512
containers, counting each named value, list or tuple as one. Following a list spine adds no depth.
An enum's tag selects the only variant whose field types are instantiated. A struct uses its
declared fields. Each walk can spend
16,384 units on new field layouts, charging one per type node (including the layout tuple) and
one per byte of a copied type name before substituting arguments. An instantiated field type
must fit the compiled-header type depth limit. Cached layouts can be reused without another charge.
When the result type itself bounds container depth, rxm and TM decoding and heap highlighting
reuse shared cells even when the cells are reached at different nesting depths.

## How the backends are checked

Every backend is checked against every other on a shared corpus of programs:

- `redextape-core`'s `tests/three_way_oracle.rs` holds the reference, λ and the three Turing machines,
  unary, binary and symbolic, to the same answer. All three are built from the same rxm program.
- Beside it, `tests/symbolic_tm.rs` holds the symbolic machine to `run_rxm` alone: every instruction,
  its faults, the pointers 0, newest and one past newest for pairs and boxes, and on a sample of
  programs every register tape count up to a tape per register, with full-bank and live-`Loc` frames.
- `redextape-native`'s `tests/native_oracle.rs` adds native code. `tests/llvm_oracle.rs` holds
  Cranelift and LLVM to the same answer at every optimization level, and `tests/aot_oracle.rs` links a
  standalone binary and runs it as a subprocess.
- `redextape-cli`'s `tests/native.rs` holds `run --backend native` to `--backend reference` through the
  command itself: the same output, fault text and exit code, on the site's example programs and at every level.
- `redextape-cli`'s `tests/exe.rs` builds executables with `emit --lang exe` and runs them: the printed
  answer against `--backend reference` in the three languages, the exit codes, and what a build that fails
  leaves behind.
- `tests/generated_programs.rs`, one in each of `redextape-core` and `redextape-native`, holds λ, rxm, the
  Turing machines and Cranelift to the reference on random programs that type-check, which
  `redextape-test-support`'s `programs.rs` writes in redextape. It cannot see a bug in the parser, the
  checker or desugar, since every leg and the reference run the same Core, and it leaves out LLVM, strings,
  rxC and rxML. The constructs and the kinds of fault take turns, so a program with each runs on every leg at
  any seed. As built, the unary and binary machines run small programs of their own. A program that faults
  comes with others: a twin with a harmless value in the fault's place, and that twin with other values there
  or for the block around the fault. They tell whether λ had to meet the fault, as it may answer past one
  only where [the guide](language.md#λ) says it can. λ is also known to miss a fault in six shapes the guide
  does not name; there its wrong answers are pinned by tests of their own, and the generator does not write
  the shapes.
- `redextape-llvm`'s `tests/agreement.rs` holds its LLVM IR stepper to the Cranelift JIT, in value, heap,
  fault and cap, and `tests/llvm_jit.rs` holds it to LLVM's. `redextape-clif`'s `tests/agreement.rs` does
  the first for the clif view's stepper. A deep run can still end apart, since each side has a bound the
  other lacks. A stepper stops at a call whose frame would take the frames past the frame-memory cap, so
  a deep run of a wide function can stop in the stepper and finish in the JIT. Compiled code stops at the
  depth its native stack has room for, reckoned from the program's widest function
  (`native_depth_cap`). Where that is below the stack cap, a run can stop in the JIT and finish in the
  stepper: under a raised frame-memory cap, or when the function that recurses is much narrower than the
  widest.
- The λ text form and both `.tm` forms have a foreign reader (`tests/lambda_foreign_reader.rs`,
  `tests/tm_foreign_reader.rs`, `tests/tm_symbolic_foreign_reader.rs`): an independent reducer or
  simulator, and decoder, written from the doc comments alone. The λ and symbolic ones have a parser of
  their own too, and the unary and binary one uses `parse_tm_full`. They are the only check that the
  printed formats are documented well enough to reimplement.

The oracles' sweeps walk `MachineKind::ALL`, so a new machine joins them. A test that needs a field
width or an `Encoding`, which only unary and binary have, walks `EncodingKind::ALL` instead or names the
two char machines.

You can run the raw backends without the command-line tool or a browser:

    cargo run --example lambda_demo -p redextape-core     # compile to λ, reduce it step by step
    cargo run --example tm_demo     -p redextape-core     # compile to a TM, simulate, decode
    cargo run --example tm_emit     -p redextape-core     # write a self-describing .tm, run one back
    cargo run --example native_demo -p redextape-native   # compile to host machine code and run it

## What the λ backend declines

The λ backend declines a few kinds of program the others run, and answers a `LowerError` rather than
risk a silent miscompile:

- an immutable `let` shadowing a mutable one
- a `fn` inside a mutation region
- a closure or local function using a mutable variable of the body it stands in
- a mutable variable used in a nested block, a parameter assigned in one included
- a value nested past `MAX_TERM_DEPTH` that has a free variable and goes into a `let mut`: a block of a few
  dozen `let mut`s that may fault is that deep, and putting it in a store means walking all of it. A value
  under `Core::Demand` is worked out first and not walked, so there the reducer declines the term

`LAMBDA_LIMITATION_DEMOS` and `MUTABLE_TM_ONLY_DEMOS` hold programs the Turing machine runs and λ
declines. `MUTABLE_LAMBDA_REFUSALS` holds those the Turing machine refuses too.

A program that never ends stops at a cap. For nested mutually recursive functions with no base case
that cap is `MAX_TERM_DEPTH` and not `MAX_REDUCTION_STEPS`, because the term grows deep as it diverges.

## Not built yet

- **The site's accessibility pass.** It waits until the controls stop changing shape, and is the last
  part of the roadmap's Plan 7.
- **In the language server:** navigation, hover and rename for `.rxlambda`, whose de Bruijn terms carry no
  source positions.
