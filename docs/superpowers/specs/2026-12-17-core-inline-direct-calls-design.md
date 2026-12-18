# Inline small direct calls in optimized rxm

## Goal

On the TMs every rxm `call` saves the whole `Loc` bank, and every `ret` restores it. rxm also moves
each argument into an `Arg` on the way in. After `known_closures`, most calls in an optimized program
are direct calls of small functions: `sq` in `sum_sq`, `add` in the lambda that `map` takes, an rxC
`main`. Copying such a body into its call removes the frame, and leaves the body where `tm::cleanup`
can forward copies through it.

`tm/inline.rs` does this on Core. `RxmForm::Optimized` runs it after `known_closures::rewrite` and
before `defunc` and `lower_rxm`, and on first-order programs, where `known_closures` has nothing to
do. `RxmForm::AsBuilt`, λ and the source map's as-built views are unchanged.

## The promise

The optimized program gives the same value and the same first fault as the program as built, with
each fault mapped to the same source construct. A rewrite that does not lower is dropped, so the pass
never turns a program that lowers into one that is refused.

## What is copied

A callee is a `fn` (`LetRec`) or an immutable `let` bound to a lambda whose body does not read the
function's own name and holds no lambda, `fn`, binding group or `while`. Every binder is spelled apart
first, with `known_closures`' renamer tagged `i`, so a read of the name inside the body can only be a
recursive call. A member of a `LetRecGroup` is never a callee. Only a direct call at the callee's own
arity is copied. A function also used as a value stays bound for that use, and a definition that no
read is left of is dropped.

The rewrite walks the tree once, bottom up. A definition's value is rewritten before the calls in its
scope, so `dbl(inc(dbl(3)))` copies the already rewritten bodies, and a body copied into a call is
not walked again.

## Strict order

An argument takes its parameter's place only when that cannot be told apart from evaluating it first:

- an immutable variable that names no built-in, read any number of times;
- a `Nat`, `Bool` or `()` literal read at most once.

Every other argument is bound by a fresh `let` in argument order, mutable when the body assigns the
parameter. So an argument is evaluated once, left to right, before the body, even when the parameter
is never read: `k(1, 1 / 0)` still faults, `second(head(nil), 1 / 0)` faults on `head`, and
`swap_sub(n, { n = n + 5; n })` reads `n` before the block writes it. A mutable variable is never put
in place, because a later argument may write it.

## Names and ids

Each copy takes fresh names for the `let`s inside it (`y$i1`, `y$i2`, …), so
two copies of `fn f(x) { let y = x + 1; y * y }` in one expression do not share `y`.

Every node a copy makes takes a fresh id past the input's largest. `Rewrite::origin` maps it to the
source node it copies, and a parameter's `let` to the call it came from. The root takes the last id
issued: a definition dropped after its calls are copied can take the largest ids out of the output,
and `defunc`, which mints ids past its input's largest, would then mint ids that spell source nodes
or copies. Every other node keeps its id and maps to itself. `lower_optimized_core` maps each instruction's origin back through the inlining
and then through `known_closures`, so `Lowered::synthetic` holds only what `defunc` minted.

## Bounds

A call stays a call when copying it would pass any of these:

- **Body size:** 16 nodes for a function copied into more than one call (`MAX_MULTI_USE_NODES`), 48
  for one moved into its only call (`MAX_SINGLE_USE_NODES`).
- **Growth:** the output has at most twice the input's nodes. A chain of nine functions that each call
  the next twice would otherwise grow to 2^8 copies.
- **Multiplications and divisions:** a copy into more than one call may not take the program past
  `lower_tm::MAX_MUL_INSTRS` (32) multiplications or `lower_tm::MAX_DIV_INSTRS` (20) divisions and
  remainders, where `lower_tm` would refuse the machine. A body moved into its only call adds none.
- **Depth:** no copy, with its parameters' `let`s, reaches deeper than `MAX_LOWER_DEPTH - 32`, which
  leaves `lower_rxm` room for the frames it adds. A chain of 575 calls, as deep as `lower_rxm` takes,
  keeps its deepest calls as calls.
- **Ids:** no copy takes the ids past `MAX_NODE_ID`.

An input deeper than `defunc` takes is not rewritten.

## Where it runs

`tm::lower_optimized_core` is the optimized lowering before `cleanup`, and `sourcemap.rs` uses it as
its baseline too:

1. A program that lowers first order is inlined, and the result is kept only if it still lowers first
   order. Otherwise the first-order program is kept as it was.
2. A higher-order program has its known closures called directly, then is inlined. A rewrite that does
   not lower is dropped in turn, down to the program as built.

`known_closures::lower` is unchanged, so its own tests still see `known_closures` alone.

## Checks

- The inline demo lists run on λ, rxm and both TMs, and as built and optimized on rxm, the TMs,
  Cranelift and every LLVM level in the native oracles.
- Unit tests in `tm/inline.rs` pin the step counts of the inlined `sum_sq`, `dbl(inc(dbl(3)))` and
  `map-fold.rxt`, check strict order, faults and an assigned rxC parameter, that recursive and mutually
  recursive functions are not copied, each bound, and that every instruction's origin is a source or a
  synthetic node, that `defunc` mints no source id, and that every `bin` `defunc` did not mint maps to
  a source `BinOp` of the same operator.
- `optimized_never_takes_more_steps` and `known_closures_never_take_more_steps` still hold with the
  pass in place.
