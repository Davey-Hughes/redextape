# Constant folding and jump threading in the rxm cleanup

## Goal

`tm::cleanup` (`docs/superpowers/specs/2026-12-16-rxm-cleanup-design.md`) forwards copies, removes
dead code, turns self tail calls into jumps and shares registers. It leaves constant expressions
(`1 + 2 * 3`), identities (`x * 1`, `x + 0`, `is_empty(nil)`), branches on a constant
(`false && head(nil) > 0`) and jumps to jumps as they are. Each of those costs a step on rxm and
many on the TMs. Two more rewrites inside the same fixpoint loop remove them and hand the branches
they decide to dead code removal.

Only `RxmForm::Optimized` changes. `RxmForm::AsBuilt`, the source map, the snapshots and every
as-built golden stay the same.

## The promise

The optimized form keeps its promise: the same value, and the same first fault raised at the same
construct (`origins[pc]`). Two rules keep it.

- **A `div` or `mod` folds only by a known divisor other than 0.** `17 / 5`, `x / 1` and `x % 1`
  fold, since none can fault. `1 / 0`, `x / 0`, `0 / x`, `x / x`, `x % 0`, `0 % x` and `x % x` stay.
- **No fold drops or replaces a read of an `Arg`.** Native code sets a function's arity from the
  `Arg`s it reads, so `a0 * 0` stays a `mul`.

An instruction that can fault is now removed in two cases only: a `div` or `mod` folded as above,
and any instruction on a branch that a folded `jz` shows no run reaches. The faulting instructions
that stay keep their order and their origins.

## Folding constants

`fold_constants` walks each block, starting afresh at a function's entry and at every jump or
branch target (the leaders `forward_copies` uses) and after a `jmp`, `ret`, `halt` or `fail`. It
knows three things about a register's word: a number (`li`), `nil` (the word 0) or a `cons` or
`box` handle (never 0). A `mov` copies what is known; a `call` forgets `rr`; any other write
forgets its destination. An `Arg` is never known.

- **`bin` with two known words** becomes an `li` of the value `run_rxm` computes: `+`, `-` and `*`
  saturate, `-` at 0, and comparisons give 0 or 1. A sum past `u64::MAX` folds to `u64::MAX`,
  which is what rxm and native give as built.
- **Identities**: `x + 0`, `0 + x`, `x - 0`, `x * 1`, `1 * x` and `x / 1` become `mov d, x`;
  `0 - x`, `x - x`, `x * 0`, `0 * x` and `x % 1` become `li d, 0`; a comparison of a register with
  itself becomes `li d, 1` (`==`, `<=`, `>=`) or `li d, 0` (`!=`, `<`, `>`); and `x < 0`, `0 > x`
  become `li d, 0` while `x >= 0`, `0 <= x` become `li d, 1`.
- **`is_empty`** of a known word becomes `li d, 1` for 0 and `li d, 0` otherwise.
- **`mov rr, s`** of a known number becomes `li rr, n`, so the `li` it copied can go and a constant
  expression ends as `li rr, #n; halt`. A `mov` into a `Loc` stays a `mov`: register sharing can
  give a copy and its source one register, and an `li` in its place keeps both live. Folded into
  every `Loc`, `let i = 3; let mut s = 0; for i in 0..i { s = s + i; } s + i * 10` took 34 rxm
  steps where the cleanup without folding took 33, and 41,051 unary steps where it took 35,450.
- **`jz r, l`** on a known 0 becomes `jmp l`. On a known nonzero word it is dropped, with its
  label moving to the next instruction, rather than replaced by `mov rr, rr`, which would read
  `rr` where nothing may have written it.

A rewritten instruction keeps its origin, so a folded `bin` is still mapped to its operator.

## Threading jumps

`thread_jumps` sends each `jmp` and `jz` whose target is a `jmp` on to where that chain ends, and
drops a `jmp` or `jz` to the next instruction. A `jz` on an `Arg` stays, for its read. No jump is
retargeted into a cycle of jumps (`l: jmp l`, or jumps that lead back to each other): it keeps its
target, so a loop that never ends still runs through a jump and still caps. A chain never leaves its function,
since a jump into another function would already have made the pass decline the program.

## Where they run

Each round of the fixpoint loop forwards copies, folds constants, threads jumps and removes dead
code, and stops once none of them changed anything. `MAX_ROUNDS` goes from 4 to 8, since folding
feeds threading and both feed dead code removal. After register sharing, which drops the
`mov r, r` it makes, jumps are threaded once more, and dead code removed if that changed anything.

## Checks

`CONST_FOLD_DEMOS` and `CONST_FOLD_FAULT_DEMOS` join `SWEPT` and both native oracles'
`OPTIMIZED`. Since the optimized form inlines small functions first, a parameter in those demos is
usually a known constant by the time the cleanup runs, so each list also holds recursive functions,
which are never inlined, to keep the parameter unknown: between them they hold every identity, each
comparison of a register with itself, and `0 / x`, `x / x`, `0 % x`, `x % x`, `x / 0` and `x % 0`.
`optimized_keeps_faulting_instructions_in_order` now asks that the faulting instructions left are an
ordered subsequence of those as built, and that every swept program that faults on rxm as built
faults cleaned with the same text at an instruction of the same origin. Unit tests cover a constant
expression folding to `li rr, #7; halt`, jump chains, fallthrough jumps and jump cycles, a `mul` by
0 that keeps its `Arg` read, a jump into a self-loop that keeps its target, and, in
`optimized_step_goldens`, the loop whose bound stays a copy.

## Out of scope

Constants carried across blocks (dataflow), common subexpressions, loop-invariant code, inlining,
and a flag to turn the two rewrites off.
