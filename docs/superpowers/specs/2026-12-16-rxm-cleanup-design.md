# An opt-in cleanup pass over rxm

## Goal

`lower_program` writes rxm that is easy to check against its source and slow to run: every
intermediate value gets its own register, copies stay copies, a value nothing reads is still
computed, and a loop written as a self call grows the stack. On the TM that cost is real. A
`call` saves the widest `Loc` bank, and `map-fold.rxml` does not finish within `TM_DEFAULT_CAPS`.

`RxmForm` lets a caller choose which program it wants. `run --backend tm --optimise` and
`emit --lang rxm|tm --optimise` ask for the optimised one. Without the flag, every byte of output
stays the same.

## Each form's promise

- **`RxmForm::AsBuilt`** is `lower_program`'s program, unchanged. The source map, the trace views,
  the step goldens and every snapshot describe this form, and it is the default.
- **`RxmForm::Optimised`** is `tm::cleanup` over that program. It gives the same value and the same
  first fault, with that fault mapped to the same construct. It never uses more instructions,
  registers or heap, and it usually takes fewer steps. A program that is refused, overflows or
  caps as built may get further. There is no config key, and an emitted file does not say that it
  was optimised: it is an ordinary `.rxm` or `.tm` that `run` reads like any other.
- **`cleanup` on a hand-built `Program`** promises only that it does not panic. A program the pass
  cannot prove it understands comes back unchanged. That covers one that `validate` refuses, one
  whose functions share instructions or run past the end, one with a `halt` outside the first
  function, one that reads anything but an `Arg` before writing it, and one past
  `MAX_CLEANUP_INSTRS` instructions or `MAX_CLEANUP_LIVE` live registers.

## The pass

The pass works on one function at a time, where a function is index 0 or a `call` target:

1. **Copies** are forwarded within a block, and a fact is dropped when either register is
   written. `Arg`s are never forwarded, because native code sets a function's arity from the
   `Arg`s it reads. `rr` facts are dropped at a `call`.
2. **Dead code** is removed: unreachable instructions, `mov r, r`, and any `li`, `mov`, `nil`,
   `cons`, `box`, `is_empty` or non-faulting `bin` whose destination is dead. `head`, `tail`,
   `box_get`, `box_set`, `div`, `mod` and `fail` always stay, so faults keep their order. A `call`
   reads every `Arg` and overwrites every `Arg` and `rr`.
3. **A self call in tail position** becomes a `jmp` to the function's own entry. Only `Arg`s are
   live at an entry, so the saved frame holds nothing the jump can lose.
4. **Registers** are recoloured. The two sides of a `mov` that never interfere are joined. Each
   class then takes, in order of its smallest register, the lowest index that no interfering class
   holds. A kept write interferes with everything live after it, and a destination interferes
   with its own operands except in a `mov`, because the tape gadgets cannot share them.

## Checks

The oracles sweep every demo list through the optimised form: rxm and both TMs in
`three_way_oracle.rs`, and Cranelift and every LLVM level against `run_rxm` in the native oracles.
Further tests check that the pass never takes more steps where the program as built ends, never
reads an unwritten register, and keeps the reachable faulting instructions and their origins in
order. A malformed program comes back unchanged, and random programs never make it panic.
