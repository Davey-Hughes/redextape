# Status and architecture

## Status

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
What is left is under [Not built yet](#not-built-yet). See [Development](development.md) to build
and run it, or still `cargo run --example` for the raw backends without a browser.

Design spec:
[`docs/superpowers/specs/2026-07-19-tm-lambda-visualizer-design.md`](superpowers/specs/2026-07-19-tm-lambda-visualizer-design.md).
The plan sequence, and the running log of what implementation falsified:
[`docs/superpowers/plans/2026-07-19-redextape-roadmap.md`](superpowers/plans/2026-07-19-redextape-roadmap.md).

## Architecture

Sixteen crates under `crates/`.

**`redextape-core`** — the whole language, with **no dependencies** at default features (`cargo tree
-p redextape-core --edges normal` lists only itself; `serde` and `ts-rs` are optional dependencies,
behind the `serde` and `ts` features), which is what keeps it WASM-clean:

- **Front ends:** redextape (`.rxt`), rxC (`.rxc`) and rxML (`.rxml`) source each have a lexer
  and a hand-written Pratt parser. rxC and rxML are small languages in the style of C and OCaml;
  neither front end compiles C or OCaml files. All three share a surface AST, Hindley–Milner inference
  (Algorithm W), desugaring to the **Core AST**, and a reference tree-walking interpreter. Desugar
  reads the operand type of each `==` and `!=` from inference: a `Bool` operand becomes an `if`
  giving 1 or 0, a `Char` is its code point already, and a comparison of lists, strings or tuples
  calls a helper at the program's root, one per type, so every backend compares only numbers. `+`
  and `+=` on `String`s call a root `$cat0`, which copies the left list in front of the right one in
  loops, and an ordering of `String`s compares a root `$cmp0`'s 0, 1 or 2 (less, equal, greater)
  with 1, so `Nat` and `Char` operators keep their direct `BinOp`s. A `match` is checked
  for missing and unreachable arms (`pattern.rs`, usefulness with a witness) and lowers arm by arm
   to `let` and `if` over `$head`, `$tail` and `$is_empty`, so no backend sees it. Enum constructors
   lower to pairs of a zero-based tag and a list of fields. Structs lower to lists of fields in
   declaration order. The checker records each field access's receiver type for lowering and editor
   navigation. Result types carry the reachable declarations so the decoders can recover variant names,
   field names and field types, including when reading compiled `.tm` and `.rxm` files. A standard library
  written in the language itself (`src/library/*.rxt`, checked by `library.rs`) answers a method call
  no binding in scope answers, such as `xs.map(f)`, and the two functions a range `a..b` or `a..=b`
  calls. Two receivers may share a method name, as lists and strings share `len`; the checker records
  the receiver type of each library call and desugar picks the method by it, and a call of a shared
  name on a value of unknown type is an error asking for an annotation. String `s.len()` counts the
  elements of `chars(s)` in a loop: one per Unicode scalar in text, and one per constructed non-scalar
  `Char`. Desugar binds the functions a program uses, and what they reach, around the program under
  `$` names no user name can capture, so a program that uses none keeps the Core it had, and library
  nodes, which have no source text, carry no span. Every Core node carries
  a stable `NodeId`, and that id is the anchor everything downstream maps back to. Malformed input
  produces spanned `Diagnostic`s rather than a panic, and the rule is mechanical rather than
  documentary: `[workspace.lints.clippy]` warns on `unwrap`/`expect`/`panic`/`todo`/
  `unimplemented`, which CI's `-D warnings` makes fatal.
- **λ backend** (`src/lambda/`) — Core → de Bruijn terms (Church `Nat`, Scott `Bool`/`List`, the
  call-by-name Y for recursion, store-passing for `mut`/`while`), a normal-order reducer that
  reports the redex path at each step, type-directed decode back to a `Value`, and a round-tripping
  λ text form.
- **TM backend** (`src/tm/`) — Core → rxm, a register-machine IR → a genuine multi-tape Turing machine,
  with defunctionalization for higher-order programs, two interchangeable numeric encodings
  (`Unary` and `Binary`), a simulator, and a **self-describing** `.tm` text form whose optional
  header records the initial tapes, so a foreign simulator can run the file knowing nothing about
  this project. Beside them sit reductions of a machine to a one-way tape (`one_way.rs`), to one
  tape (`single_tape.rs`) and to two symbols (`two_symbol.rs`), and a universal machine that runs
  any guest machine (`universal.rs`); `src/counter/` reduces a Turing machine to a counter machine.
- **Shared layers:** `sourcemap` (`NodeId` → λ-subterm path, `NodeId` → rxm instructions, `NodeId` →
  TM state block), `trace`
  (one step-event vocabulary over both backends, stepped lazily — a renderer never holds the whole
  run), and `analysis` (token classification for all six languages; classes only, never colours).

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
same defect [Checks](development.md#checks) documents for test counts: a total and an enumeration that drift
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

### AOT result types

The native executable's runtime configuration stores the whole result type. Type tags are bytes:
`0` Nat, `1` Bool, `2` Unit, `3` List (element type), `4` function (parameter count, parameter types,
result type), `5` Char, `6` String and `7` tuple (part count, part types). Named types use tag `8`
(name, argument count, argument types); tag `9` is a parameter index inside a declaration.

Tag `10` wraps the root type with its declaration table. It stores the declaration count, then each
declaration's name, kind byte (`0` enum, `1` record), parameter count and parameter names. An enum
stores its variant count followed by each variant's name, field count and field types. A record
stores its field count followed by each field's name and type. The root type follows the table.
Counts and indices are little-endian `u64`s; strings store their byte count followed by UTF-8.
For types with declarations, both the AOT writer and reader require the root and each declaration
field type to round-trip through the compiled-header validator. In the 2026-12-14 review, a field
with 64 nested list types was accepted and one with 65 was refused.

### Named result limits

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

`if let` and each turn of `while let` evaluate their scrutinee once on the strict legs. On the
normal-order λ leg a scrutinee that the pattern and selected body do not need can be skipped.
For example, `if let _ = panic("head") { 1 } else { 2 }` returns `1` on λ, while the reference,
rxm and native report `head` and both Turing machines run their fault loop to the cap.

Let conditions use a lower parser depth limit because they introduce extra match and block nodes.
Variant patterns can use up to 127 fields within the 256-node pattern budget. Wider constructors
can still be built and covered by a wildcard. The same node budget applies to the whole missing
case, including surrounding patterns; if it exceeds the budget, the checker reports a coverage limit.

For rxC `for` loops, an absent or literal-`true` test and a body that must leave the function on
the first turn are lowered as one scoped block. The proof follows the taken branch of a literal
`if` and considers both branches of other tests. A reachable `break` or `continue` targeting that
loop rules out the shortcut. A `for` initializer or potentially reached step that may fault or
diverge carries a marker for λ lowering. The strict backends evaluate the clause normally; λ
declines it because normal-order reduction could discard its result or store update.

In rxC source, `struct` uses the shared record representation, with copies and arguments passed
by value. Initializers evaluate in written order and results print in member declaration order.
An `enum` tag names `nat`; its enumerators are compile-time constants. A `switch` on a `nat` lowers
to a match with stacked `case` labels sharing an arm and `default` tried last. A section that is
followed by another must leave on all paths or end in a direct `break;`. A `continue` inside a
switch targets the enclosing loop, including its `for` step. Exit checking and lowering follow
the taken branch of a literal `if` in a switch section. Numeric `case` labels and explicit
enumerator values must fit in a `nat`. Switches and contextual struct initializers use a lower
parser depth limit because they add parser frames and AST levels. Member reads and assignment
targets count each member against the enclosing depth limit, including targets in `for` clauses.

The strict legs evaluate a `switch` scrutinee once, including for empty and default-only switches.
Normal-order λ can discard the scrutinee in those two forms: `switch (head({})) { default: return 19; }`
returns `19` on λ and faults on the strict evaluators (the Turing machines loop to their cap).
A numeric or enumerator case that tests `head({})` makes λ hit its cap too.

C allows `_` as a struct tag or member name. A result that needs such a declaration cannot be
emitted to `.tm` or `.rxm`, whose type headers reserve `_`.

By default, rxML functions take one argument at a time. `let rec` starts a recursive group and
`and` adds to it. `::` lowers to the shared list constructor. Under that default the rxML map-fold
example uses partial application and hits the fitted Turing machines' default step caps; the other
backends return `9`. The all-at-once mode (`Currying::AllAtOnce`, `--ml-currying all-at-once`, the
language server's and the web package's `ml.currying`, *functions* in the app's source view menu)
lowers a function of several parameters as one function and an application as one call. A pass after
parsing gives each call of a known name what that name owes: one call when the counts match, a call
of the rest on the result when there are more arguments, and a closure over fresh `$` parameters
when there are fewer. Under it map-fold returns `9` on every backend. Where the Turing machine of a
program lowered curried stops at the caps, the CLI's message names the other mode, and so does the
app, in the inspector or at the end of the results line, which a narrow window cuts.

In the rxML outline, a declaration's range includes parentheses around its body and the selection
range covers only the name. When an unfinished declaration reads the next `let` as a local binding,
editor recovery can return to an aligned declaration that is still missing its `in`, even if
another item follows it on the same line. A local binding that already has its `in` leaves the
diagnostic at the failing expression.

An rxML `type` item, `type 'a option = None | Some of 'a`, with `and` for a recursive group, is a
`Stmt::SumType`, the enum redextape's `enum` declares. A parameter `'a` is stored as `A` and printed
`'a`. A field list `of t1 * … * tk` gives k fields. The parser keeps a table from each constructor to
its type and field count, so it resolves `Some 3` and `Rect (2, 5)` itself: one `Expr::Call` of an
`Expr::Qualified` with every field, in both currying modes, whose type span is empty at the
constructor's start so navigation sees no type written there. A single payload is an atom, so
`Some x :: r` is `(Some x) :: r`. Patterns take the same forms, and `Rect _` or `Rect (_)` matches
every `Rect` regardless of its fields. A declaration group publishes its constructors only once the
whole group parses and its names have been checked. A known constructor missing its payload still
links to its declaration in the editor.
The token cap also bounds two expansions separately across the program: type arguments repeated
in each constructor's result and extra wildcard fields generated by patterns such as `Rect _`.
Values, types and missed patterns print in ML spelling: `Rect (2, 5)`, `Some (Some 3)`,
`(nat, bool) either`, `Some _ :: _`. Hover shows `type 'a option`, `| None` and `| Some of 'a`.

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

### Not built yet

- **The visualizer's accessibility pass** — `crates/redextape-wasm` (cdylib) and `web/` (Vite +
  CodeMirror 6, no framework) ship the panes the Status section above describes. What is left is
  the accessibility pass, deferred to one pass once the controls stop changing shape and now the
  last part of the roadmap's Plan 7; it has not been run.
- **LSP** — `crates/redextape-lsp` serves diagnostics and formatting for `.rxt`, `.rxlambda`, `.tm`
  and `.rxm`, diagnostics for `.rxc` and `.rxml`, and **go-to-definition, find-references, document symbols and
  hover for `.tm`, `.rxm`, `.rxt`, `.rxc` and `.rxml`** (Architecture, above). Source names resolve against
  `binder` rather than the flat lookup `.tm` and `.rxm` share in `analysis`. Still
  not built: navigation and hover for `.rxlambda`, whose de Bruijn terms carry no source positions
  at all; rename; and semantic tokens — the six tree-sitter
  grammars already highlight all six forms in Neovim, so tokens are not needed for that editor and
  stay deliberately out of this slice.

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

The CLI and the web visualizer are both usable today. The examples below remain the most direct way to
drive the raw backends, with no binary or browser involved:

    cargo run --example lambda_demo -p redextape-core     # compile to λ, reduce it step by step
    cargo run --example tm_demo     -p redextape-core     # compile to a TM, simulate, decode
    cargo run --example tm_emit     -p redextape-core     # write a self-describing .tm, run one back
    cargo run --example native_demo -p redextape-native   # compile to host machine code and run it
