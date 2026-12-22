# Symbolic Turing machine

Date: 2026-12-18. Figures were measured on `main` at `4e4edf05` (#319) with a throwaway prototype
that is not committed; this document carries its results.

## Intent

The unary and binary machines prove the Turing machine lowering works, but most of their steps walk
the tape, so watching one says little about what the program is doing. The symbolic machine is a third
Turing machine, chosen the way unary and binary are, whose cells hold whole numbers and whose rules
carry guards and expressions. A step mostly does something a reader can follow: `add rr, r0, r1` is
the one rule `rr := r0 + r1`. It runs in far fewer steps, and the three machines stay side by side as
choices so one program can be compared across them.

Unary and binary stay as the strict machines. The symbolic machine does a whole addition in one step,
so it shows how data moves and where it lives, and leaves what arithmetic costs a Turing machine to
them.

## Goals

- It is a real Turing machine: a fixed number of tapes per machine, finite control, and every head
  moves at most one cell per step.
- Its rules read close to the rxm listing, and most of its steps write something.
- It is chosen like unary and binary: `--encoding symbolic` in the CLI, and a third entry in the web
  TM view's `⋯` encoding choice.
- It covers every rxm instruction, including those the pending lanes and signed ints add.
- The oracles that check unary and binary check it too.

## Non-goals

- The reductions (one-way, single-tape, two-symbol), the universal machine and the counter machine.
  In this series they refuse a symbolic machine (§Reductions).
- A web control for the number of register tapes. The web uses the default until a later change.
- Heuristics for `auto` beyond the rule in §Tapes.
- TM views showing different encodings side by side. The encoding stays one per program, as today.

## Anti-goals

- A head that jumps to an address. That would make it a register machine with tapes, which the rxm
  view already shows.
- A change to what the unary and binary machines build or how their machines are typed. The CLI's
  default encoding (§Choosing it) is the one deliberate change to them.
- A hand-written list of encodings that a later kind can be left out of.

## Approaches

### Tape layout

Both layouts below were built in the prototype and run on 79 programs (the 6 in §Measurements, the 27
web examples, the 46 `FIRST_ORDER_DEMOS`), as built and optimised. Every run gave rxm's exact result
and heap.

1. **One register tape**, every register a slot on it, as unary and binary lay them out: 5 tapes.
   Most of its steps only walk: the median share of steps that write nothing is 73% as built and 60%
   optimised.
2. **One tape per register** (chosen as the default). A register tape's head never moves, and a rule
   reads every head at once, so an instruction that only touches registers is one step. The median
   share of steps that write nothing falls to 13% as built and 21% optimised; what walking is left is
   on STACK, HEAP and BOX. The tape count varies by program.
3. **Heads that jump** to a slot or address. Rejected: it is no longer a Turing machine.
4. **Only the busiest registers on their own tapes.** Dropped as a fixed layout. It survives as what the
   tape-count parameter does below its maximum.

Davey chose 2 as the default and asked for the register tape count to be a compile parameter, so 1 is
the same lowering at a count of 1.

### Code structure (my call)

Nothing in the Turing machine layers is generic over what a cell holds: `Symbol` is `char` in
`Machine`, the simulator, the `.tm` parser and its tree-sitter grammar, the trace cursor, the view
model (`TmState.window` sends a tape as one string, a character per cell) and the web tape view.

1. **A machine type of its own** in core, with its own rules, simulator and text form, feeding the same
   view model the char machines feed (chosen). `Machine`, the unary and binary encodings and the
   reductions are left alone.
2. **`Machine` generic over its cell.** One simulator and one text form, but it touches every layer
   and the strict machines' tests for a machine that shares none of their gadgets.

### Reductions

1. **Refuse** a symbolic machine with an error that names it (chosen for this series).
2. **Extend one-way and single-tape** to it. Both only rearrange cells, so they could carry numbers;
   two-symbol, the universal machine and the counter machine need a finite list of symbols and stay
   refused either way.

Davey chose 1 now with 2 possible later, so each reduction chooses by machine type (§Reductions).

## Design

### The machine

- **Cells** are blank (`_`), the mark `#` (BOX's origin) or a whole number: a `u64`, as rxm's word holds
  it today. Once signed ints land, a cell a signed instruction writes holds the signed value, so `-3`
  is written, printed and shown as `-3`, with no ZigZag. The cell itself says it is signed, since rxm's
  side-band word tag has no place on a tape (my call: a raw two's-complement word would show
  `18446744073709551613`, which defeats the point of the machine).
- **A rule** has a guard, writes and moves, and names the state it goes to. The guard is a condition
  over the cells under the heads, and may test a cell against `_` or `#`. A write puts the value of an
  expression of those cells on a tape. A move is L, R or S for each tape, one cell at most. A rule
  reads every cell before it writes any, so `rd := ra + rd` is one step.
- **Rules are tried in order** and the first that matches wins. A state with no matching rule halts,
  and accept states are as today.
- **Arithmetic is exactly rxm's**, whatever `run_rxm` does on overflow, on subtraction below zero and
  on division by zero. The oracle (§Checking) holds the two equal.
- **A fault ends as it does on unary and binary**, fault by fault, so the oracle puts every run in the
  same bucket (my call). Division by zero and a nil or dangling pointer spin in a named state until
  the step cap, which matches λ and the reference. Signed overflow, and a `Nat` over `i64::MAX` turned
  into an `Int`, go to the overflow state (`TmRun::Overflow`), where the signed-ints design sends
  them on the char machines. The prototype halted on every fault, which reads better, but nothing
  else treats a Turing machine's fault that way.
- **Caps** are the step and cell caps the char machines have, plus a state-count guard like
  `MAX_MACHINE_STATES`.

### Tapes

The tapes are the register tapes, two arena-count tapes (`pairs` and `boxes`, the HEAP and BOX cell
counts), WORK, STACK, HEAP and BOX. Each tape is named after what it holds, and a register tape after
its rxm register (`rr`, `r0`, `a0`).

**The register tape count** is `--reg-tapes <N|auto>`, `auto` by default.

- `auto` is resolved in one function that sees the program and the other compile flags, so a later
  heuristic plugs in there. For now it gives one tape per register, capped so the machine has at most
  `MAX_TAPES` (64) tapes in all (my call: the `.tm` parser refuses more). The measured worst case
  is 98 register tapes, for `web/src/examples/map-fold.rxml` as built, so the cap applies there;
  optimised, the most any program measured needs is 16.
- An explicit `N` must be between 1 and that cap. Above the number of registers it gives one tape per
  register.
- The `.tm` header records the number `auto` chose, so a file reruns the same.

**Registers on tapes.** With a tape for every register, each register sits in cell 0 of its own tape
and that head never moves. With fewer tapes than registers, the registers the listing names most often
get their own tapes and the rest share the last tape, in slot order. How smoothly steps trade against
tapes across the counts has not been measured; the builder measures it (§Checking).

**Walks on a shared tape.** The lowering tracks where each shared tape's head is. A head stays where an
instruction left it and goes back to a known slot only at jump targets and calls (the prototype's
`Lazy` mode; going home after every instruction instead took a median 1.48 times as many steps as
built and 1.19 times optimised). Heads on different tapes walk in the same step, and two operands on one tape go
through WORK.

**Frames** save every `Loc`, as the char machines do today. Once O3 merges, the symbolic machine uses
its `FrameMode::LiveLocs` and `cleanup::live_locs_at_calls` wherever the char machines do.

**HEAP and BOX** follow the prototype:

- HEAP's pair `p` (1-based; `nil` is 0) is cells `2(p-1)` and `2(p-1)+1`, head then tail. Between
  instructions the HEAP head rests on the blank after the last pair. `cons` writes the two cells there
  and writes `pairs + 1` to both the destination and `pairs`, so a pointer is rxm's pair index.
  `head` and `tail` walk left from the top, counting the pairs to cross in WORK, read the word, and walk back
  to the first blank.
- BOX's cell 0 is the mark `#`, and box `k` (1-based) is cell `k`. Between instructions the BOX head
  rests on the `#`. `box` walks right to the first blank, writes the value, walks back, and writes
  `boxes + 1` to the destination and to `boxes`. Get and set walk right `k` cells, counting in WORK, and
  walk back to the `#`.
- `head`, `tail`, get and set on pointer 0, or on one beyond the count, are faults (§The machine).

**Folded steps.** Where the layout allows, a step does two things at once, as in the prototype: a
register write on the same step as a STACK write, ret's empty-stack test on the same step as its first
pop, a box write reading its register directly.

### Lowering and decoding

The symbolic machine is lowered from the rxm `Program`, as built or optimised (and at O6's levels once
it merges), so it never reads Core. The lowering matches `Instr` exhaustively with no wildcard, so an
instruction another series adds is a compile error here rather than something to remember.

Decoding turns the final tapes into an `RxmOutcome` (the `rr` cell and HEAP's pairs) and hands it
to rxm's decoders: `decode_rxm_ty_reason` and its siblings by type, as an rxm run is read, and
`decode_rxm_reason` against a reference value in the oracles. The symbolic machine has no decoder of its own, so a new value type needs no
symbolic work.

### Choosing it

- **One list of machine kinds** (unary, binary, symbolic) feeds the web's choice (wasm `encodings()`),
  the CLI's `--encoding`, `redextape.toml`'s `emit.encoding`, the header's `encoding` line and
  the oracle sweeps. Today `encoding_kinds!` in `tm/header.rs` generates `EncodingKind` and maps
  each row to an `Encoding` that builds a char `Machine`; the symbolic kind has no such `Encoding`,
  so that list has to widen while staying one list. The CLI's `EncodingArg` is a separate hand-written
  enum today and joins it.
- **`--reg-tapes`** applies to the symbolic machine only. Passing it with another encoding is an error,
  as `--encoding` with a target other than `--lang tm` is. `redextape.toml` gets `emit.reg-tapes`.
- **`--field-width`** does not apply to the symbolic machine, and passing both is an error.
- **`run --backend tm`** takes the same `--encoding` and `--reg-tapes` flags `emit` does (Davey), so
  `run --backend tm --encoding symbolic prog.rxt` compares machines straight from the CLI.
- **The CLI's default encoding becomes binary** (Davey: nobody relies on the unary default yet).
  `EncodingArg`'s `#[default]`, its doc comment and `--help`'s "defaulting to unary" change with it, and so
  does `run --backend tm`, whose `run_tm_backend` hard-codes `Unary` today, along with the messages there
  that assume unary.
- The flags sit beside the ones O6 adds (`-O0` to `-O2`, `--opt`, `--no-opt`).

### Text form

The `.tm` form gains a symbolic variant (approved from this sketch):

```
encoding symbolic
reg-tapes 5
tapes rr r0 r1 r2 a0 pairs boxes work stack heap box

state pc4:
  if r1 == 0 -> goto pc7
  -> goto pc5
state pc12:
  -> rr := r0 + r1, goto pc13
state ret:
  if stack == _ -> goto halt
  -> r2 := stack, stack := _, move stack L, goto ret.pop22
```

- The header names every tape, and a rule mentions only the tapes it tests, writes or moves. Today's
  bracketed list, one entry per tape, does not scale to 64 tapes.
- `if` gives the guard, `:=` a write, and `move <tape> <L|R>` a move. A tape not moved stays.
- Literals are whole numbers, and negative ones (`-3`) once signed ints land.
- The header states the arithmetic: the range of a word, what overflow and subtraction below zero
  give, and that division by zero faults. The `.tm` form promises that a simulator written elsewhere
  can run a file knowing nothing about this project, and the symbolic form keeps that promise. The
  exact spelling of that line is the builder's.
- Printing then parsing gives back the same machine, as for the char form.
- A file without `encoding symbolic` parses exactly as today.
- `grammars/tree-sitter-redextape-tm` reads both forms; the grammar-check corpus
  (`HEADERED_CORPUS`) gains symbolic files; `analysis` classifies the guard and expression tokens,
  and hover works on a symbolic rule as on a char one.

### Reductions

`--reduce` on a symbolic machine is an error that names the machine kind, and so is running it on
the universal machine or reducing it to a counter machine. Each reduction's entry point chooses by
machine type, so a symbolic one-way or single-tape version can be added later without changing its
callers.

### Web

- **Choice.** `symbolic` appears in the TM view's `⋯` encoding group, named from `encodings()`.
  Stored programs and share links already take any name `encodings()` lists.
- **Default.** Once the symbolic machine ships, a first visit opens on it: `DEFAULT_ENCODING` in
  `web/src/examples.ts` becomes `symbolic`. Stored programs and links keep their own encoding.
- **Register row** (option B of the mockups). Every one-cell register tape and both arena counts are
  drawn as one row labelled `regs`: a cell per tape with its name above it, the arena counts at the
  end, and the cell the current step wrote outlined as the head is today. A long row scrolls sideways
  as a tape does. A shared register tape (a count below the number of registers, which `auto` gives
  `map-fold.rxml` as built) is drawn as an ordinary tape row whose cells carry their register names
  the same way, with its head marked (my call).
- **Other tapes** look as they do today, with a small gap between cells, each cell as wide as its
  number. When a value gains a digit, the cells after it move over; stepping already scrolls the tapes
  to follow the head (my call).
- **Result.** The result mark goes on the `rr` cell, and HEAP's list result is marked as today.
- **Rules.** The rules listing and the state diagram show rules in the symbolic text form.
- **Width.** The width box and the status line's `width` do not apply, and are hidden for this
  machine.
- **Data path.** The view model sends a cell as a string, not a character, and a rule as its text.
  The places that assume one character per cell change with it: `tape.ts` (`tapeRows`,
  `resultField`, `tapeLabel`), `tm-pane.ts`'s `drawRow` and rules listing, `local-level.ts`'s
  `ruleLabel`, and `protocol.ts`'s `tmFrameBytes`, which charges two bytes a cell.
- **Source link.** The source map takes each rxm instruction to the symbolic machine's states, so the
  source and rxm views follow a symbolic run as they follow a char one.
- **Lists.** `EXAMPLE_ENCODINGS` and `underEveryEncoding` in `examples.ts`, and `result-mark.ts`'s
  `BINARY`, are written out for two kinds today and take the third.

### Checking

- **Oracles.** The symbolic kind runs everywhere the list of kinds is iterated: `SWEPT` in
  `three_way_oracle.rs`, `tm_header.rs`, `tm_header_proptest.rs`, `tm_width_equivalence.rs`
  where a width applies, `native_oracle.rs`, the wasm browser tests. The exhaustive matches in
  `tm_exhaustive_bank_safety.rs`, `tm_repeated_registers.rs` and `native_oracle.rs`'s `tm_leg`
  get a symbolic arm or a stated reason it does not apply.
- **Hand-written two-kind lists** (in `tm.rs`, `cleanup.rs`, the wasm `session.rs` tests and
  `HEADERED_CORPUS`) each either take the symbolic kind or say why not; the reductions' lists stay
  two-kind.
- **A real Turing machine.** A check over every machine the lowering builds: each head moves at most
  one cell per step, a register tape's head never moves when it has a tape to itself, and no rule
  writes a tape twice.
- **Box instructions.** None of the 79 measured programs uses one, so hand-written programs cover box,
  get and set, including the nil and dangling-box faults.
- **Tape count.** For a sample of programs, every count from 1 to the cap gives the same outcome. The
  builder measures steps across the counts and reports them; nothing asserts that steps fall as tapes
  rise.
- **Text form.** A round-trip property test, as `tm_header_proptest.rs` does for the char form.
- **Foreign reader.** `tests/tm_foreign_reader.rs` gains a reader for the symbolic form: its own parser,
  simulator and decoder, written from the format's documentation alone, run against files this
  compiler emits. It is what keeps the promise that a simulator written elsewhere can run a file, so
  that documentation has to say everything such a reader needs: the guard and expression operators,
  the arithmetic, each header line, and where the result and HEAP's pairs sit on the final tapes.
- A figure quoted in a README or a doc directly under `docs/` gets a row in
  `scripts/check-doc-figures.sh` or carries its date.

### Docs

`docs/architecture.md`'s Turing machine section, `crates/redextape-cli/README.md` (the flags on `emit` and
`run`, and the new default), the tm grammar's README, and `docs/development.md` if a check changes. Each
substantive PR appends its entry to `docs/superpowers/plans/2026-07-19-redextape-roadmap.md`.

## Coordination

- **Wait for R0, O3 and O6.** Implementation PRs start after these three 2026-12-17 lanes merge: R0
  renames `RxmForm::Optimised` to `Optimized`, O3 adds `FrameMode::LiveLocs`, and O6 adds
  `OptConfig` and `-O0` to `-O2`. None had merged on 2026-12-18. The other lanes of that batch
  reach the symbolic machine as rxm and need nothing from it.
- **Signed ints.** PR 1 of that series adds `LiInt`, `NatToInt`, `IntToNat` and the `I*` `BinOp`s
  to rxm. Whichever series lands second handles the other's instructions; the exhaustive `Instr`
  match makes that a compile error.

## Measurements

The prototype, on `4e4edf05`, over the 79 programs: the 6 hand-picked (`sum(10)`, `fib(10)`, a
loop to 50, `map` of `add1` over five items, `fact(5)`, `1000 + 2000`), the 27 files in
`web/src/examples` and the 46 `FIRST_ORDER_DEMOS`. Every run of both layouts, in both forms, gave
rxm's exact result and heap and decoded to the reference value.

| | As built | Optimised |
|---|---|---|
| Binary steps / one-register-tape steps (median) | 24.5 | 19.0 |
| One register tape: steps that write nothing (median) | 73% | 60% |
| One tape per register: steps that write nothing (median) | 13% | 21% |
| One-register-tape steps / one-tape-per-register steps (median, range) | 4.03 (1.67–8.93) | 2.98 (1.67–5.24) |
| One tape per register: steps per rxm instruction (median) | 2.38 | 1.70 |
| One tape per register: tapes (median, most) | 19, 98 | 11, 16 |
| One-register-tape states / one-tape-per-register states (median) | 4.29 | 2.77 |

`sum(3)`, optimised, takes 222 steps on one register tape and 73 with a tape per register.

## Left to the builder

- How the types are arranged: the list of kinds, the symbolic machine type and where its modules live.
- The spelling of the header's arithmetic line, and of the `pairs` and `boxes` tapes' names.
- Step folding beyond what the prototype does.
- Which hand-written test lists take the symbolic kind.
- How the work splits into PRs. One split that keeps each PR whole: the machine, its lowering and the
  oracle; then the text form, grammar and CLI; then the view model and the web.
