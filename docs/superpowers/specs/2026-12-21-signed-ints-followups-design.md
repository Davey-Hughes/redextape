# Signed ints follow-ups: design

**Status:** approved by Davey, 2026-12-21. Follows `2026-12-17-signed-ints-design.md`, whose last PR
merged as #346 (`76ef40fe`).

## Intent

Six loose ends were left when the signed-integer series merged. Three are things a user meets:
`parse_int` runs on neither λ nor unary, rxML prints a negative constructor argument it cannot read
back, and some messages name `Int` and `Nat` in languages that write `int` and `nat`. Three are gaps
in the tests and probes. This closes all six.

**Goals**

- `parse_int` runs on every backend for the numbers that backend can hold.
- An rxML value prints in a form rxML reads back.
- No message shown to an rxC or rxML user spells a type `Int` or `Nat`.
- Unary checks the values it stopped checking when unsuffixed literals became `Int`.

**Non-goals**

- Raising what a backend can hold. Unary still stops outside -32 to 31, λ still refuses a literal
  above 2,996 in magnitude, and a 19-digit `parse_int` still passes binary's step limit.
- A depth guard inside `desugar`. The compiler already refuses the programs that would need one.

## PR 1: behaviour

### 1. `parse_int`

Delete both overflow checks from `library/string.rxt`. `Int` arithmetic already faults with
`integer overflow`, and `total` is built on the side of zero the number is on, so the smallest `Int`
is reached without passing it. The two checks hold the only extreme literals in the function, and
those are what λ and unary refuse.

The message for a number that does not fit changes from `parse_int: integer overflow` to
`integer overflow`. The other three `parse_int` messages stay.

Measured on 2026-12-21 with the function written out in a program, on a debug CLI at `0cf582bb`
(based on `a4bca3c7`):

| input | interpreter | λ | unary | binary, `-O0` |
|---|---|---|---|---|
| `"-12"` | -12 | -12 | -12 | -12 |
| `"-123"` | not run | -123 | field overflow | -123 |
| smallest and largest `Int` | both parse | not run | not run | step limit |
| one past either | `integer overflow` | not run | not run | step limit (largest + 1) |

λ has no overflow, as `2026-12-17-signed-ints-design.md` §7.3 says of all its `Int` arithmetic.
`docs/language.md` says in three places that `parse_int` does not run on λ or unary; all three change.

### 2. A negative constructor argument in rxML

A constructor's only argument prints in parentheses when it is a negative number: `Some (-1)`,
`A (-1)`. Arguments in a tuple, list or record need none and get none: `B (-1, 2)`, `[-1; 2]`.
redextape and rxC already print `Some(-1)`.

### 3. Type names in messages

- **Run time.** `cannot convert negative Int to Nat` becomes
  `cannot convert a negative integer to a natural number`. One `Display` arm holds the text and every
  backend reads it. The earlier spec fixed the old wording in §13, point 5, so that point gains a
  dated note.
- **Compile time.** The `is out of range for` message on a literal spells the type as the source
  language does, as type errors already do.
- **Hover.** The one-line descriptions of `int` and `nat` say "integer" and "natural number", since
  rxML shows the same text beside `nat -> int`.

## PR 2: tests and the probe

### 4. `Nat` twins for unary

Outside `CONST_FOLD_DEMOS`, which already has `Nat` rows, 37 rows of the curated lists in
`three_way_oracle.rs` overflow unary only because they became `Int`. Each gets a twin that fits, in one
table in that file, compared with the interpreter on the unary, binary and symbolic machines. Rows
whose value passes 63 stay as they are, since unary cannot hold them as a `Nat` either. The twins are
not copied into the native oracles, which run the `Int` rows already.

Thirty twins are the row written on `Nat`. The other seven are rxC rows about characters, and rxC's
`char` is an `int`, so `'1'` (49) passes 31 whatever type the rest of the row has. Those keep `int`
and use characters with low codes, `'\t'`, `'\n'` and `'\r'`. All 37 gave the interpreter's value on
unary on 2026-12-21, with the CLI the table above used.

### 5. `state_cost_probe`, section E

The section desugars chains the compiler refuses with `expression nested too deeply`, and overflows
its stack. It searches for the longest program the compiler accepts, which is also the bound it claims
to measure: for `bin_chain`, 1,498 additions on 2026-12-21.

### 6. The `signed` and `rect-move` examples

Both join `EXAMPLE_DEMOS` in `three_way_oracle.rs`, `native_oracle.rs` and `llvm_oracle.rs`. The core
list runs every leg, the symbolic machine included.

## Approaches

- **`parse_int`:** rewriting the check without extreme literals was the other way. It keeps the prefix
  on one message and costs a division per digit, for a test the arithmetic already makes.
- **The run-time message:** passing the source language to every place that prints a fault, compiled
  binaries included, would allow each language its own words. Neutral wording is one line. Davey chose
  the neutral wording.
- **Unary coverage:** shrinking the rows' numbers to fit an `Int` would touch every copy of each list
  and weaken the other legs' cases. A table of twins touches one file.
- **One PR or two:** two, so that the behaviour change is reviewed apart from the test changes.

## Left to the builder

How section E detects a refusal, and the twin table's shape, provided each twin names the row it stands
for.
