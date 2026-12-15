# `redextape` — the command line front end

    redextape fmt foo.rxt            rewrite in place
    redextape fmt foo.tm             rewrite in place, comments preserved
    redextape fmt foo.rxm            rewrite in place, comments preserved
    redextape fmt --check src/*.rxt  diff what would change; rewrite nothing
    redextape fmt -                  stdin to stdout
    redextape lint foo.rxt           parse, type and lint diagnostics
    redextape run foo.rxt            evaluate the program, print the value
    redextape run foo.rxc            evaluate a C-like program
    redextape run foo.rxml           evaluate an ML-like program
    redextape run foo.tm             simulate the machine, decode its tapes
    redextape run foo.rxm            execute the listing, decode its result
    redextape emit foo.rxt --lang tm compile to a backend text form
    redextape --version              print the version
    redextape.toml                   repo-level defaults for four settings (see below)

Exit codes: `0` success, `1` the check failed (`fmt --check` found a file it would rewrite, or
`lint` found an error-severity diagnostic), `2` the work could not be done (an unreadable or missing
file, a file of a kind the command does not take, bad arguments). `fmt` also exits `2` on a file it
cannot parse — a formatter that cannot parse its input has not done its job — where `lint` reports
that same parse failure as a diagnostic and exits `1`. Diagnostics go to stderr, so
`redextape fmt - > out.rxt` and `redextape lint f.rxt | …` both stay clean, and they are coloured
only when stderr is a terminal and `NO_COLOR` is not set.

A file's kind comes from its extension, matched in any letter case, so `M.TM` is a machine and
`P.RXC` is C-like source. `lint`, `emit` and `run` accept `.rxt`, `.rxc` and `.rxml` source; stdin and
unknown file extensions use redextape syntax. Running C-like source prints values such as
`{4, 3, 2, 1}` and running ML-like source prints `[4; 3; 2; 1]`. Running either emitted `.tm` or
`.rxm` prints `[4, 3, 2, 1]`. `fmt` accepts
`.rxt`, `.tm` and `.rxm`, and `run` also accepts those two compiled forms. A `.rxlambda` file given
to any of the four commands, or a `.tm` or `.rxm` file given to `lint` or `emit`, is refused by its
extension before it is read, at exit `2`, unless `fmt`'s `--form` names a form for it.

For C-like source, a `for` initializer runs even when the test is false. A step runs after the body
or `continue`; `break` and `return` skip it. The λ backend refuses a potentially reached initializer
or step that calls a function or uses division or remainder with a possibly zero divisor, including
in declarations and assignments. Normal-order reduction could otherwise skip the fault or
divergence. The reference and Turing machine backends evaluate these clauses as written.

`run` and `emit` use those same two codes under one rule: **`1` means the program is at fault, `2`
means this tool could not answer.** A parse error, a type error, `head(nil)`, and a computation that
runs past its step budget are all `1` — the input is what went wrong. A backend that cannot lower the
program, a lowering that exceeds `MAX_MACHINE_STATES`, a result type with no encoding, a value that
does not fit the widest tape field its encoding has, and an unreadable file are all `2`: the program
may be perfectly good and the tool still has nothing to say about it. Collapsing the two would tell a
script the program failed when it did not. The `2`s a user is most likely to meet on a program that is
fine are written out at the end of this file, because each reads as a bug in the flag until you know
the rule.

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

`lint` reports errors and two warnings: a `let mut` that is never assigned, and a `let` binding that
is never read (parameters are not reported). Name a binding `_x` to say you meant it. A warning does
not fail the run by default — `lint` exits `0` and prints it — but `--deny-warnings` (or
`lint.deny-warnings = true` in `redextape.toml`) makes it exit `1` instead, with the warning still
on stderr either way. `--no-deny-warnings` overrides a config `true` back off for one invocation.

## `redextape.toml`

`redextape` reads at most one config file per invocation, and every key it can set has a matching
flag, so precedence is the same everywhere: **flag > config file > built-in default.**

    [lint]
    deny-warnings = false     # default

    [fmt]
    width = 120               # default; the value printer::MAX_WIDTH still holds

    [emit]
    encoding = "unary"        # unary | binary; applies to --lang tm only
    field-width = 0           # 0 = auto-fit (the default); otherwise 1..=64

    [ml]
    currying = "curried"      # curried | all-at-once; applies to .rxml source only

`--deny-warnings` / `--no-deny-warnings` on `lint`, `--width` on `fmt`, and `--encoding` and
`--field-width` on `emit` each override the matching key for one invocation. `emit`'s two keys
apply only to `--lang tm`; a config file setting them does not make `--encoding`'s or `--field-width`'s
rule — an error, not a silent no-op, on any other target — start firing on a command line that works
without the file, because the guard tests whether the *flag* was typed, not what value is in effect. A
config file must never be able to trip *that guard* on an invocation that works without it. It is not
an absolute about config files as a whole: `field-width` pins a width, and a pinned
width can refuse a program auto-fitting accepts, so `field-width = 4` really can turn a working
`emit --lang tm` into an exit `2` — the refusal names the key, so the cause is visible.

**`--ml-currying MODE` on `run`, `emit` and `lint`, and `ml.currying`, choose how an ML-like (`.rxml`)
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
file, `--backend lambda`, any other failure, and an ML-like program with nothing to split get no such line.

All-at-once partial applications can generate up to 100,000 syntax nodes per file. If expanding one
would exceed that total, the compiler reports an error at that application.

The flag is refused with exit `2` — ``error: `--ml-currying` applies to ML-like source (`.rxml`) only`` —
when no input is ML-like, standard input included, since standard input is read as redextape. `lint`
given a mix of inputs takes the flag when one of them is `.rxml` and applies it to those alone. The config
key never refuses anything: a non-ML input simply ignores it.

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

## `run` — one verb, three input kinds

`run` dispatches on the file extension, and the arms are different pipelines:

    redextape run p.rxt                    a program: parse, typecheck, evaluate, print
    redextape run p.rxt --backend lambda   the same program through the λ-calculus lowering
    redextape run p.rxt --backend tm       …and through the Turing machine
    redextape run p.tm                     a machine: parse, simulate, decode the tapes
    redextape run p.rxm                    a register-machine listing: parse, validate, require a header, execute, decode
    redextape run -                        stdin, always read as a program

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

## `emit` — three targets, and every one reads back

    redextape emit p.rxt --lang tm                    the machine, to stdout
    redextape emit p.rxt --lang tm -o p.tm            …to a file
    redextape emit p.rxt --lang tm --encoding binary  packed tapes instead of unary
    redextape emit p.rxt --lang lambda -o p.rxlambda
    redextape emit p.rxt --lang rxm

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

## The `2`s that are not bugs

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

**A program that nests too deep has no lowering**, at exit `2`, for `run --backend tm`,
`run --backend lambda` and each `emit --lang`. The rxm lowering, which the TM is built through, takes
580 levels of nesting (`MAX_LOWER_DEPTH`) and the λ lowering 700 (`MAX_LAMBDA_LOWER_DEPTH`):

    $ redextape emit p.rxt --lang rxm    # p.rxt is a list literal of 580 `0`s
    error: this program has no rxm lowering: the program nests deeper than the rxm lowering's 580 levels
    # exit 2

The levels are counted in the program once its sugar is taken out, so source that reads flat can nest.
Each element of a list literal and each statement of a block sits one level inside the one before it,
the list's or block's end is one level more, and whatever an element or a statement nests comes on top:
a list literal of 579 `0`s lowers to rxm, and one of 579 `[0]`s does not. Each operand of a chain of
`+`, each call in a chain of method calls and each top-level `fn` is a level too. These are examples,
not the whole list.

**`--lang tm` refuses a program whose values do not fit the tape**, and refusing is the whole point:

    $ redextape emit p.rxt --lang tm -o p.tm    # p.rxt counts to 300
    error: no machine was written: a number the machine stores (a value, an address or a call's return tag) does not fit this encoding's widest tape field (64 cells, `MAX_FIELD_WIDTH`)
      the program is fine — but the machine would halt in its `overflow` state, and `redextape run` would find no value on its tapes and exit 2
      `--encoding binary` holds a far larger value in the same field and may succeed where unary did not
    # exit 2

    $ redextape emit p.rxt --lang tm --encoding binary -o p.tm && redextape run p.tm
    300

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
