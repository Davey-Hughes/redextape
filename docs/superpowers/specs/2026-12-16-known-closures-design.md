# Call known closures directly in optimised rxm

## Evidence and goal

`defunc` turns every function value into a tagged heap cell and every call of one into a dispatch through
`$applyN`. The roadmap's step survey put closure dispatch at 25.6% of the TM steps in its corpus, first in build
order because nothing can be inlined through `$apply1`. Most of those callees are known where they are called: a
lambda written as the argument, a `fn` passed by name, an immutable `let` bound to one, or the lambda that a
curried function's body returns.

Give `RxmForm::Optimised` a pass over Core, in front of `defunc`, that calls each known closure's function
directly. The optimised program gives the same value and the same first fault as the as-built one. `RxmForm::AsBuilt`,
the default, does not change.

## Approaches

- **A Core-to-Core rewrite before `defunc` (chosen).** It copies each function once for each pattern of known
  closures that it is called with, so the call inside the copy names its callee. Whatever stays unknown goes to
  `defunc` as before, in the same program, so no lowering has to learn a new case.
- **Teaching `defunc` to skip the dispatch where the tag is known.** `defunc` sees one function at a time, while
  knowing a parameter's closure needs every caller of that function. It would still build the heap cell.
- **An rxm-to-rxm pass.** By then a closure is a heap cell and a tag compare, and its captures are loads; recovering
  which lambda reaches which call is the analysis above, done on a lower level.

## Design

New `tm/known_closures.rs`. `rewrite(core)` gives the rewritten Core and a map from each of its node ids to the
source node it copies, or `None`. `lower(core)` is the `Optimised` arm of `lower_program_mapped_as`:

1. If `lower_rxm` takes `core` directly, its program, since there is nothing to dispatch.
2. If `rewrite` gives `None` (nothing known, the input is too deep, or the bounds were not met), the as-built
   program.
3. Otherwise the rewrite through `lower_program_mapped`, with each origin mapped back to the source. If that fails,
   the as-built program, or the as-built error.

### What is known

A known closure is a lambda plus a value for each variable that it reads from outside, its captures; a capture's
value may itself be a known closure. These are known: a lambda or function name written where it is used; a call
of a function whose body is a lambda (`adder(2)`, `add 1`, and a curried call written out in full, which becomes one
call); an immutable `let` bound to one; and a parameter, in the copy made for it.

Only names that are only called take one. A parameter or immutable `let` holds a known closure if every use calls
it or hands it to another such name, found as a greatest fixpoint. Any other name is a run-time value, and a known
closure that reaches it is written out as a `Lambda` there, for `defunc`, so no closure is built twice. A lambda
that reads a `let mut` or an assigned variable stays where it stands, as do the functions that do.

### Names, copies and captures

Every binder is spelled apart before anything moves (`name`, then `name$r1`, …), and no output binder takes a
builtin's name. A capture then keeps its meaning outside its scope, and a copy keeps its own at the root, where
`defunc`'s `name$1` spellings cannot meet it.

Copies are keyed on the callee's shape and its parameters' shapes, found in a table so recursion meets its own copy,
and made from a work list. Only what the main expression reaches is emitted, callees outermost, and a
`LetRecGroup` only for a cycle. A function that is both called and stored gets a copy for each.

A copy takes a closure's run-time values in at most that parameter's place: none, the one value, or one `$cons`
list of them. A closure is packed once, where it is made: at its `let` when the name is handed on or read inside
another lambda.

### Order

Arguments run once, left to right. A partial application `adder(e)` as an argument binds `e` to a `let` before the
call, even when the closure never reads it, so the earlier arguments that are not constants or immutable variables
are bound before it too.

### Ids

Every output node takes a fresh id past the input's largest, mapped to the node that it copies. `Lowered::origins`
are mapped back through that, so `synthetic` holds only what `defunc` minted, and no minted id is a source id.

### Bounds

Input that `defunc` refuses as too deep is not rewritten. A closure bound to a name may nest closures 4 deep, and the
output may have 4 times the input's nodes. Past either, the name at fault becomes a run-time value (for size, a
closure parameter of the function copied most), and the rewrite starts again, at most 8 times, then gives up. There
is no flat allowance, since a small program can copy without end.

### Refusals

A program refused as built may run optimised: `[1, 2].map(|x| [3, 4].map(|y| x * y).sum()).sum()` has no as-built
lowering (a cyclic higher-order call graph through `$list_map`) and gives 21 optimised. The rewrite can also be
refused where the source is not, since copies nest `main` deeper and a direct call can close a cycle through
`$applyN`. Then the as-built program is used. When both fail, the error is the as-built one.

## Out of scope

λ, which dispatches nothing; inlining the direct call; constants; fusing `map` into `fold`; tail calls; the CLI and
web switches.

## Checks

- Every demo list in the three oracles, optimised: rxm and both TMs against the reference in `redextape-core`,
  Cranelift against rxm in `native_oracle`, and LLVM at every level in `llvm_oracle`. A program refused as built must
  agree optimised or be refused alike.
- Generated programs, including a generator that nests `ap`, `map`, `compose` and `adder`.
- Optimised never takes more unary or binary TM steps than as built.
- Unit tests for the five examples ending first order, the capture bound, origins, the bounds, a rewrite that
  does not lower, and a program refused as built.
- Each test fails when the behaviour that it holds is broken by hand, as the return README records.
