# redextape, the command-line tool

`redextape` formats, checks, runs and compiles programs.

    redextape run shapes.rxt                   evaluate a program and print its answer
    redextape run shapes.rxt --backend tm      run it on a Turing machine
    redextape emit shapes.rxt --lang tm        write it out as a Turing machine
    redextape emit shapes.rxt --lang exe -o p  make an executable of it
    redextape lint shapes.rxt                  report errors and warnings
    redextape fmt shapes.rxt                   format it in place

Build it from the repository, then put `target/release/redextape` on your `PATH`:

    cargo build --release -p redextape-cli

That needs no LLVM. With LLVM 23 installed, this builds a `redextape` that also takes
[`--codegen llvm`](#run):

    cargo build --release -p redextape-cli --features llvm

The [language guide](../../docs/language.md) covers writing programs. Every command has `--help`.

## Files it takes

A file's kind comes from its extension, in any letter case.

| Extension | What it holds | `run` | `emit` | `lint` | `fmt` |
|---|---|---|---|---|---|
| `.rxt` | redextape source | yes | yes | yes | yes |
| `.rxc` | rxC source | yes | yes | yes | no |
| `.rxml` | rxML source | yes | yes | yes | no |
| `.tm` | a Turing machine | yes | no | no | yes |
| `.rxm` | an rxm listing | yes | no | no | yes |
| `.rxlambda` | a λ-term | no | no | no | no |
| `.clif` | a clif listing | no | no | no | no |
| `.ll` | an LLVM IR listing | no | no | no | no |
| `.s` | an assembly listing | no | no | no | no |

`-` reads standard input. `run`, `emit` and `lint` read it, and any unknown extension, as redextape
source. A file a command doesn't take is refused before it's read.

Answers print in the spelling of the language they came from: `[4, 3, 2, 1]` for `.rxt`,
`{4, 3, 2, 1}` for `.rxc` and `[4; 3; 2; 1]` for `.rxml`. A `.tm` or `.rxm` file prints as redextape,
whatever it was compiled from.

## `run`

    redextape run p.rxt                    evaluate the program
    redextape run p.rxt --backend lambda   through the λ-calculus
    redextape run p.rxt --backend tm       through a Turing machine
    redextape run p.rxt --backend native   as machine code, for the computer it runs on
    redextape run p.tm                     simulate a machine and decode its tapes
    redextape run p.rxm                    execute an rxm listing and decode its result
    redextape run -                        a program from standard input

`--backend` is `reference` (the interpreter) when omitted. All four print the same line on a program
they can all answer for, unless the answer holds a function, which `lambda` can print as a λ-term.
[When a good program exits 2](#when-a-good-program-exits-2) covers the ones they can't.

`--encoding` chooses how `--backend tm` stores numbers on its tapes:

| `--encoding` | How a number is stored |
|---|---|
| `binary` (the default) | as digits, in a field of up to 64 cells |
| `unary` | as one cell per unit, in a field of up to 64 cells, so only small numbers fit |
| `symbolic` | whole, in one cell. One step can add or compare two numbers |

[A value doesn't fit the tape](#a-value-doesnt-fit-the-tape) covers a number that outgrows its field.
`--reg-tapes` sets how many register tapes a symbolic machine has, as it does for [`emit`](#emit):

    redextape run p.rxt --backend tm --encoding symbolic --reg-tapes 2

`--encoding` needs `--backend tm`, and `--reg-tapes` needs `--encoding symbolic`. All of `--backend`,
`--encoding` and `--reg-tapes` are errors on a `.tm` or `.rxm` file, which is already compiled.

`--backend native` compiles the program to machine code and runs it at once. Its calls can nest far deeper than
the interpreter's, so it can answer a recursion that `reference` stops:

    $ redextape run p.rxt    # p.rxt is `fn d(n: Nat) -> Nat { if n == 0 { 0 } else { 1 + d(n - 1) } } d(5000)`
    error: evaluation exceeded maximum depth of 700 (deeply recursive or deeply nested)

    $ redextape run p.rxt --backend native
    5000

Native code counts only the turns of loops as steps, and limits how deep calls nest, not how many there are. A
program that never ends stops at one of those limits or at the one on memory, with exit `1`. A program that makes
a great many calls that return, such as a function that calls itself twice at each level, can run for as long as
they take, where the other backends stop at a step limit.

Two flags say how the code is made:

| Flag | What it does |
|---|---|
| `--codegen cranelift\|llvm` | chooses the code generator, `cranelift` when omitted. `-O` sets LLVM's own optimizer to the same level, and the answer is the same as Cranelift's. A command [built without LLVM](#redextape-the-command-line-tool) says so and exits `2` |
| `--cranelift-opt none\|speed` | says whether Cranelift optimizes the machine code. Omitted, it is `none` at `-O 0` and `speed` at `-O 1` and `-O 2`. The answer is the same either way. An error with `--codegen llvm` |

Both need `--backend native`, and are errors on a `.tm` or `.rxm` file.

`-O 0|1|2`, also written `-O0` or `--opt-level 0`, chooses how much of the optimizer runs before the
machine or the native code is built. Every level gives the same answer and the same first fault; a higher one
usually takes far fewer steps, so a program that hits the step limit or is refused as built may finish.

| Level | Passes |
|---|---|
| `-O 0` (the default) | none: the program as built |
| `-O 1` | `copy-prop`, `const-fold`, `cse`, `jump-thread`, `dce` and `reg-share`, which rewrite within a function and never add an instruction |
| `-O 2` | those of `-O 1`, and `known-closures`, `inline`, `tco`, `cycle-copies` and `live-frames` |

| Pass | What it does |
|---|---|
| `copy-prop` | forwards copies within a block |
| `const-fold` | folds constants and identities, and drops a branch never taken |
| `cse` | reuses a pure computation already made in the block. As built, each operand has a register of its own, so it finds nothing without `copy-prop` |
| `jump-thread` | sends a jump on to where its chain of jumps ends, and drops a jump to the next instruction |
| `dce` | removes unreachable instructions and writes nothing reads |
| `reg-share` | shares a function's registers where their values never meet |
| `known-closures` | calls a known closure directly |
| `inline` | copies small non-recursive functions into their calls |
| `tco` | turns calls in tail position into jumps. What a jump leaves unreachable stays unless `dce` runs too |
| `cycle-copies` | gives each function a call enters in a cycle of tail calls its own copy of the cycle, so `tco` turns the cycle's calls into jumps. It finds nothing without `tco`, and makes no copy the machine could not build |
| `live-frames` | makes the machine's calls save only the registers read after they return, or every one where that machine would be too large. The rxm program changes only where `cycle-copies` makes copies one layout of frames builds and the other does not |

`--opt PASS` turns one pass on and `--no-opt PASS` turns one off, on top of the level, or of `-O 0` without
one. Both repeat and apply left to right, so the last one naming a pass wins: `-O2 --no-opt tco --opt tco`
runs `tco`, and `-O2 --opt tco --no-opt tco` does not. `-O` repeats too, and the last one is the level:
`--opt` and `--no-opt` apply on top of it wherever they come, so `-O2 --no-opt dce -O1` is `-O1` without
`dce`. `--optimize` is `-O 2` and exits `2` with `-O`; `--opt` and `--no-opt` go with either.

These flags, `-O 0` included, apply to `--backend tm` and `--backend native` only, and exit `2` without
either, with any other backend, or on a `.tm` or `.rxm` file (where `--backend` is refused first). The error
names `--optimize` or `--opt-level` when one was typed, and otherwise the first `--opt` or `--no-opt`. There
is no config key. `--backend native` also refuses `--opt live-frames` and `--no-opt live-frames`, since that pass
is for the Turing machine alone.

## `emit`

    redextape emit p.rxt --lang tm -o p.tm
    redextape emit p.rxt --lang lambda -o p.rxlambda
    redextape emit p.rxt --lang rxm
    redextape emit p.rxt --lang clif
    redextape emit p.rxt --lang asm --target arm64
    redextape emit p.rxt --lang exe -o p

Output goes to standard output unless `-o PATH` names a file, which [`exe`](#executables) needs:

- A regular file is replaced whole, in one step, so a run that fails never leaves part of one. That takes
  permission to create a file in its directory, whatever the file's own permissions are.
- A symlink is followed and stays a link: the file it names is replaced, or created if there is none.
- A named pipe or a device, such as `/dev/null`, is written to as it is. As with `>`, writing to a named pipe
  waits until something opens it to read.
- `/dev/stdout` means standard output, so `-o /dev/stdout >> out.txt` adds to `out.txt`. The file's own path
  doesn't: `-o out.txt >> out.txt` replaces it.
- A path to any other open file by its descriptor, such as `/dev/fd/3`, is refused and the file left alone.
  Redirect standard output to it instead. A pipe is still written to, so `-o >(command)` works.

If `PATH` can't be written, `emit` says ``cannot write `PATH` `` with the reason and exits `2`.

| `--lang` | What it writes | Can `redextape run` take it? |
|---|---|---|
| `tm` | a complete machine, with a header that says how to run and decode it | yes |
| `rxm` | the register machine listing, with a `result` header | yes |
| `lambda` | the λ-term | no: a bare term carries no type to decode its answer by |
| `clif` | Cranelift's IR, with each function under a comment that names it | no |
| `llvm` | the LLVM IR, before any of LLVM's own passes. It needs no LLVM | no |
| `asm` | the machine code Cranelift makes, as x86-64 or arm64 assembly | no |
| `exe` | [an executable](#executables) that prints the program's answer | no: it runs by itself |

`clif` and `llvm` are what native code is made from, written for x86-64 Linux whatever computer you are on, as
`asm` is without `--target`. To run the program that way, use [`run --backend native`](#run), or make
[an executable](#executables). In `clif`, the `@0010` before an instruction is the number of the rxm instruction
it comes from, in hex: the one `asm` shows as `pc16`.

`-O`, `--opt`, `--no-opt` and `--optimize` choose the passes as they do for `run`, for every target but
`--lang lambda`, alongside any of the flags below. The program gives the same answer and the same first fault,
usually in far fewer steps, and one refused as built can sometimes lower at `-O 2`.
The file doesn't say how it was optimized, and `run` reads a `.tm` or `.rxm` one like any other. Uppercase
`-O` is the level and lowercase `-o` the output file. With `--lang lambda` these flags, `-O 0` included, exit
`2`. `--lang clif`, `--lang llvm`, `--lang asm` and `--lang exe` refuse `--opt live-frames` and
`--no-opt live-frames`, since that pass is for the Turing machine alone.

`--cranelift-opt none|speed` applies to `--lang clif`, `--lang asm` and `--lang exe` only. `none` writes each
function as it is built, and `speed` as Cranelift's optimizer leaves it. Omitted, it follows the level, as it does
for [`run`](#run).

Two flags apply to `--lang asm` only, and are an error with any other target:

| Flag | What it does |
|---|---|
| `--target x86-64\|arm64` | chooses the processor, `x86-64` when omitted |
| `--syntax att\|intel` | chooses how x86-64 assembly is written, `att` when omitted. An error with `--target arm64`, which has one syntax |

Each function starts with its number in the clif text, its name and its size. A line then gives an instruction's
offset, the rxm instruction it comes from, and the instruction itself. The `N` of `pcN` counts the instructions
of the `--lang rxm` listing written with the same passes, from 0 and without its header and labels. The column is
blank for an instruction that comes from no rxm instruction, as the ones that set up a function's stack frame do.
After the `;` is the function it calls or loads the address of. Constants that a function carries are lines too, such
as `.quad` on x86-64 (`dq` with `--syntax intel`) and `.8byte` on arm64:

    $ redextape emit p.rxt --lang asm -O2 | head -n 11    # p.rxt is `fn f(n: Nat) -> Nat { if n == 0 { 1 } else { n * f(n - 1) } } f(4)`
    u0:15 $main  117 bytes
    0000      pushq   %rbp
    0001      movq    %rsp, %rbp
    0004      subq    $0x10, %rsp
    0008      movq    %r12, (%rsp)
    000c      movq    %r13, 0x8(%rsp)
    0011      movq    %rdi, %r12
    0014 pc16 movabsq $0x0, %rax  ; u0:8 rt_enter
    001e pc16 movq    %r12, %rdi
    0021 pc16 callq   *%rax  ; u0:8 rt_enter
    0023 pc16 testq   %rax, %rax

These flags apply to `--lang tm` only, and are an error with any other target:

| Flag | What it does |
|---|---|
| `--encoding unary\|binary\|symbolic` | how tapes store numbers, [as for `run`](#run). Binary is the default |
| `--field-width N\|auto` | sets the width of a number on the tape, from 1 to 64 cells. `auto` (or `0`), or no flag, tries 4 and doubles up to 64 until the values fit. An error with `symbolic`, which has no fields |
| `--reg-tapes N\|auto` | sets how many register tapes a symbolic machine has, from 1 to 58. `auto`, or no flag, gives each register a tape, up to that limit. With fewer, the registers the program names least share one, which takes more steps and more states. An error with any other encoding |
| `--reduce STAGES` | reduces the machine first, by `fold` (one-way tapes), `single-tape` and `two-symbol`, separated by commas, in that order. An error with `symbolic`, whose cells aren't single characters |

    redextape emit p.rxt --lang tm --reduce fold,single-tape,two-symbol -o p.tm

`emit` simulates a unary or binary machine before it writes it:

- If a value doesn't fit the tape, it writes no file and exits `2`.
- If the run reaches its step limit, it still writes the file, prints a note and exits `0`. `run` will meet
  the same limit.
- With `--reduce`, that run has to finish, and the reduced machine has to halt within 1,000,000,000
  steps and give the same answer. Otherwise `emit` writes no file and exits `2`.

It doesn't simulate a symbolic machine, which has no width to find. One that overflows or never halts is
written with no note, and `run` reports it.

### Executables

    $ redextape emit p.rxt --lang exe -o p && ./p    # p.rxt is `[1, 2, 3].map(|x| x * x)`
    [1, 4, 9]

Cranelift compiles the program, and a C compiler links it with a small runtime. That takes three things. If one
is missing, `emit` says which and exits `2`:

- **A C compiler:** `cc`, or the one the `CC` environment variable names, with any arguments, such as `ccache gcc`.
- **`cargo`,** which builds the runtime: the one on the `PATH`, or the one `CARGO` names.
- **The checkout `redextape` was built from,** which the runtime is built in. If the runtime's source has changed
  since, `emit` says so. Build `redextape` again.

The first executable takes longer to make than the ones after it, since `cargo` builds the runtime for it. `emit` shows
nothing while it does.

The executable needs none of them to run, but it runs only on this kind of computer: the same operating system,
and a processor with every instruction this one has. On Linux it also needs `libgcc_s` and the C library it was
linked with, no older than here, so one linked with glibc doesn't run on a system that has musl instead.

The file gets execute permission for whoever may read it, and a file that was already there otherwise keeps its
permissions. With `-o /dev/stdout > p` the shell makes the file, so its permissions are the shell's and you add
execute permission yourself.

On Linux most of the file is names and line numbers for a debugger. `strip p` takes them out, and the program runs the
same.

It prints the same answer as [`run --backend native`](#run) and has the same limits, but its exit codes are its own:

| Code | What happened | Standard error |
|---|---|---|
| `0` | the program's answer is on standard output | nothing |
| `2` | the program stopped with an error | `fault:` and the error, such as `fault: head of empty list` |
| `3` | the run reached a limit | `hit cap` |
| `4` | the executable could not run the program or give its answer | one line that says why: see below |

Code `4` covers these cases:

- The answer or its type is [too large or too deep](#the-answer-or-its-type-is-too-large-or-too-deep).
- The answer could not be written, for example because the disk is full or standard output is closed.
- The thread that runs the program could not start or did not finish.
- The executable is damaged: what it says of its program, such as the type of the answer, cannot be read.

An executable that writes to a pipe nobody reads any more, as `./p | true` can, is ended by the signal `SIGPIPE`, as most
programs are. It says nothing, and a shell gives its code as `141`.

`run --backend native` exits `1` where an executable exits `2` or `3`, and `2` where it exits `4`. Like a compiled
file, an executable can't have a result type that [nests too deep](#compiled-files): `emit` refuses it.

## `fmt`

    redextape fmt p.rxt              format in place
    redextape fmt --check src/*.rxt  print what would change, and change nothing
    redextape fmt -                  standard input to standard output

- `--width N` sets the line width for `.rxt`, 120 by default. It's a target, not a limit: a chain of
  operators or a long parameter list never breaks, and deep indentation can pass it. It's an error on a
  `.tm` or `.rxm` file.
- `--form rxt|tm|rxm` names the form, whatever the extension. Standard input with no `--form` is read
  as `.tm` if it parses as one, then `.rxm`, then `.rxt`.
- In `.tm` and `.rxm` files a comment keeps its text and its line, but not its column or the blank lines
  around it.
- Line endings are written as LF. A file with CRLF endings fails `--check`, and keeps failing if an
  editor or git's `core.autocrlf` puts them back.

A file that doesn't parse is reported and left alone, and the other files named are still formatted. A
path that isn't a regular file, such as a named pipe, is refused the same way, since it can't be formatted in
place. `--check` still reads one.

## `lint`

`lint` reports parse and type errors, and warnings: a `let mut` that is never assigned, a `let` that is
never read (name it `_x` if you mean it), a `match` arm that can never be taken, and code that can
never run.

Warnings don't fail the run. `--deny-warnings` makes them exit `1`.

## Settings

`redextape.toml` sets defaults for a repository. A flag beats the file, and the file beats the built-in
default, shown here:

    [lint]
    deny-warnings = false

    [fmt]
    width = 120               # 20 to 1000; the formatter's .rxt line width

    [emit]                    # for --lang tm; run doesn't read it
    encoding = "binary"       # or "unary" or "symbolic"
    field-width = 0           # 0 finds a width that fits, or 1 to 64; symbolic ignores it
    reg-tapes = 0             # 0 is auto, or 1 to 58; only symbolic reads it

    [ml]
    currying = "curried"      # or "all-at-once"; for .rxml source

The tool looks in the current directory and then upwards, and stops at the first directory with a
`.git`. `--config PATH` names a file instead, and `--no-config` ignores any file.

A file with an unknown key or a bad value stops the run with exit `2`, so a typo can't quietly turn a
check off:

    $ redextape lint a.rxt
    error: /repo/redextape.toml: unknown field `deny_warnings`, expected `deny-warnings`

`--no-deny-warnings` turns `deny-warnings` back off for one run. `--width` takes any number, where
`fmt.width` has a range.

### Currying

`--ml-currying`, on `run`, `emit` and `lint`, or `ml.currying` in the file, sets how an rxML program
passes several arguments.

- `curried`, the default, makes `add 1 2` two calls of one argument each, as OCaml reads it.
- `all-at-once` makes it one call, which can cost a Turing machine far fewer steps. `add 1` still
  returns a function.

The `List` module's functions follow the same mode: `List.fold_left` takes three arguments one at a
time in `curried` and all three in one call in `all-at-once`, and a program that names a library
function counts as lowered curried for the Turing machine cap hint.

Both give the same answer wherever both typecheck. In all-at-once mode, only a function called by its
name can take fewer arguments than it has: `(add) 1`, or passing `add` where a one-argument function is
expected, is a type error. Partial applications can generate up to 100,000 syntax nodes per file, and
one that passes the total is an error.

The flag is an error when no input is `.rxml`. The setting is ignored on other files.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | it worked |
| `1` | the program or the check failed: a syntax or type error, `head([])`, a run past its step limit, a file `fmt --check` would change |
| `2` | the tool couldn't answer: a missing file, bad arguments, a program a backend can't run, an answer that is too large or too deep to print, or whose type is, or a file `fmt` can't parse |

These are `redextape`'s own. An executable that `emit` made has [others](#executables).

Diagnostics go to standard error, so output is safe to pipe. They're coloured only on a terminal, and
never when `NO_COLOR` is set.

## When a good program exits 2

### The answer is a function

`reference`, `tm` and `native` print `<fn>`, or `<fun>` for an rxML program. `run` on a compiled file prints `<fn>`,
whatever it was compiled from. `lambda` prints the function itself:

    $ redextape run g.rxt                    # g.rxt is `let g = |x| x; g`
    <fn>

    $ redextape run g.rxt --backend lambda
    λx. x

`lambda` exits `2` when that text would pass 65,536 bytes. A recursive function returned unapplied may
have no normal form, and then stops at a limit with exit `1`. `tm` and `native` have no lowering for a
builtin used as a value, such as `head` on its own.

A result whose type names a declared type outside any function type, such as an enum that holds a
function, prints under `lambda` as it does under `reference`, for example `Inc(<fn>)`. If a limit on its
depth or its types stops the decode, `lambda` exits `2`.

### The program has no λ-term

Some programs that use `let mut`, and any with a `Nat` literal above 2,998 or an `Int` literal more than
2,996 from zero:

    $ redextape emit p.rxt --lang lambda    # p.rxt is `2999`
    error: this program has no lambda lowering: the λ backend does not support a signed integer literal with magnitude above 2,996 (this one is 2999)

`emit --lang lambda` also exits `2`, and writes nothing, when the term it would print nests past 3,000
levels, which is as deep as the λ text form goes:

    $ redextape emit p.rxt --lang lambda    # p.rxt is `let a: Nat = 2998; a + 1`
    error: this program's λ-term nests past 3000 levels (`MAX_TERM_DEPTH`), deeper than `--lang lambda` writes

The λ backend also refuses an rxC `for` whose initializer or step may be reached and could stop the
program: one that calls a function, divides by something that could be zero, casts between `int` and
`nat`, or does arithmetic on an `int`, which can overflow. Reducing in normal order could skip the error.

### A program that nests too deep has no lowering

The rxm lowering, which the Turing machine and native code are built through, takes 580 levels of nesting
(`MAX_LOWER_DEPTH`) and the λ lowering 700 (`MAX_LAMBDA_LOWER_DEPTH`):

    $ redextape emit p.rxt --lang rxm    # p.rxt is a list literal of 580 `0`s
    error: this program has no rxm lowering: the program nests deeper than the rxm lowering's 580 levels

Levels are counted after desugaring, so source that reads flat can nest. Each element of a list literal
and each statement of a block sits one level inside the one before it, the end of the list or block is
one more, and whatever an element or a statement nests comes on top: a list literal of 579 `0`s lowers
to rxm, and one of 579 `[0]`s does not. Each operand of a chain of `+`, each call in a chain of method
calls, each character of a string literal and each top-level `fn` is a level too.

### A value doesn't fit the tape

    $ redextape run p.rxt --backend tm --encoding unary    # p.rxt counts to 300
    error: a number the machine stores (a value, an address or a call's return tag) exceeded the widest tape field this encoding has (64 cells, `MAX_FIELD_WIDTH`)
      the program may be fine; `--encoding binary` packs a far larger value into the same field

    $ redextape run p.rxt --backend tm
    300

Unary at 64 cells holds a `Nat` up to 63, and an `Int` from -32 to 31. Binary holds every `Nat` and
`Int`, but a `Nat` sum or product can pass the largest `Nat`. `reference` stays at that largest value and
answers 18446744073709551615. The binary machine has no answer:

    $ redextape run p.rxt --backend tm    # p.rxt is `let a: Nat = 18446744073709551615; a + 1`
    error: a number the machine stores (a value, an address or a call's return tag) exceeded the widest tape field this encoding has (64 cells, `MAX_FIELD_WIDTH`)
      the program may be fine; `--encoding symbolic` keeps whole numbers in its cells, so it has no field to outgrow

    $ redextape run p.rxt --backend tm --encoding symbolic
    18446744073709551615

Sometimes the program isn't fine. An `Int` result past 64 bits, such as `9223372036854775807 + 1`, is an
error in the language, and it stops a unary or binary machine the same way, with exit `2`. `reference`, `native`
and `--encoding symbolic` report it as an integer overflow, with exit `1`.

`emit --lang tm` refuses all of these with exit `2` too, except with `--encoding symbolic`.

If you set a width with `--field-width` or `emit.field-width`, that width is the limit, and the message
names the setting. Raise it, or drop it and let the tool find one. `--encoding binary` doesn't lift a
width you set.

### The answer or its type is too large or too deep

    $ redextape run p.rxt    # p.rxt is `enum N { Z, S(N) } let mut n = N::Z; for _ in 0..512 { n = N::S(n); } n`
    error: `p.rxt` ran and computed a value, but it or its type is too large or too deep to print
      Printing limits how large and how deep a result and its types can get; the value may be entirely valid — this is the tool's limit, not the program's

Every backend limits how many parts an answer has and how deep it nests. It limits the types inside the
answer too, since they can outgrow it: in `enum P<T> { Z(List<T>), S(P<(T, T)>) }`, the type doubles with
each `S`. `lambda`, `tm`, `native` and `run` on a compiled file decode the answer before they print it, and can
stop at either step. The decode checks depth and types, so an answer that decodes is refused only for its
size, and the message says so. Any other message doesn't say which of the limits it was.

## Compiled files

This section is for writing `.tm` and `.rxm` files by hand, or with another tool.

Both need their header to run. A unary or binary `.tm` header carries the initial tapes' encoding, width
and slot count, and the result's type. An `.rxm` header needs only the type. `emit` always writes one, and
a type variable in it as `Nat`. It refuses a result type nested deeper than 64 (`MAX_TY_DEPTH`).

A symbolic machine's header is these seven lines, and one more for each `enum` or `struct` in the result:

    $ redextape emit p.rxt --lang tm --encoding symbolic -o p.tm && head -n 7 p.tm    # p.rxt is `1 + 2`
    version 3
    encoding symbolic
    reg-tapes 3
    arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked
    result Int
    tapes rr r0 r1 pairs boxes work stack heap box
    start pc0

The comment at the top of [`syntax.rs`](../redextape-core/src/tm/symbolic/syntax.rs) describes the whole
format, with what each tape holds at the start and how the rules read.

A machine stops at `TM_DEFAULT_CAPS` and a listing at `DEFAULT_CAPS`, with exit `1`. A machine made with
`--reduce` records its own step count in its header and runs to that. A unary or binary machine that halts
in its `overflow` state exits `2`, since the number may only have been too wide for the tape. A symbolic one
exits `1`: the format keeps that state for a signed number out of range, and that's the program's error.

When the run ends, its result is decoded as the header's type:

| What happened | Exit |
|---|---|
| the result contradicts the type, such as a `Bool` that is neither `0` nor `1`, an address outside the heap, or a list that loops | `1` |
| the result is too large to decode (`MAX_DECODE_NODES`) or to print (`MAX_PRINT_NODES`) | `2` |
| it nests more than 512 containers deep | `2` |
| a type inside it nests deeper than `MAX_TY_DEPTH`, or its types get too large | `2` |

A list that loops is found only if the decoder reaches it. Behind a sibling that is past one of the limits,
the exit is `2` and not `1`.

A header that says the result is a function is checked against how a compiled closure is laid out: a heap
cell with a tag, whose tail is `nil` or a chain of cells that reaches `nil`. In an `.rxm` file, the
instruction that made each word is checked too: the closure by `cons`, its tag by `li` or arithmetic, and
each tail by `nil` or `cons`. Some wrong headers still pass, and print `<fn>`:

- a list of `Nat`s or `Bool`s, which is laid out and made the way a closure is
- in a `.tm` file, any word that addresses such a cell, since a tape keeps no record of what made it
- a function with the wrong number of parameters, which no cell holds
