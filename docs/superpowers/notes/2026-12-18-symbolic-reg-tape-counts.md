# Steps and states at each register tape count

Measured on 2026-12-18 on the branch `symbolic-tm-pr1` at `fa1e8928` ("Share a register tape when the
machine has fewer tapes than registers"), which builds on `main` at `4e4edf05` (#319). The spec's
[§Tapes](../specs/2026-12-18-symbolic-tm-design.md#tapes) left how steps trade against register tapes
unmeasured and asked the builder to measure it; this note is that measurement. No test asserts these
figures.

The probe was a test appended to a copy of `crates/redextape-core/tests/symbolic_tm.rs` and never
committed. For each program it took every register tape count `n` from 1 up to what `RegTapes::Auto`
resolves to, counted the states of `lower(prog, n)`, and ran `run_symbolic_program(prog,
RegTapes::Count(n), caps)` under caps of 100,000,000 steps and cells. Every run equalled
`run_rxm`'s outcome.

## The six fixtures

The programs are the verified fixtures of
[the plan](../plans/2026-12-18-symbolic-tm-pr1.md): `sum(10)`, `fib(10)`, a loop to 50, `map` of
`add1` over five items, `fact(5)` and `1000 + 2000`, each lowered with `lower_program_as` as
built and optimised. "Registers" counts `rr` and every `Loc` and `Arg` the program names, so a
row's last cell is a tape per register.

Steps:

| Fixture | Instrs | Registers | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| sum(10) as built | 21 | 11 | 1314 | 1093 | 1018 | 790 | 685 | 590 | 538 | 476 | 444 | 392 | 362 |  |  |  |  |  |  |
| sum(10) optimised | 18 | 5 | 595 | 350 | 255 | 222 | 199 |  |  |  |  |  |  |  |  |  |  |  |  |
| fib(10) as built | 26 | 14 | 24934 | 22107 | 21046 | 15726 | 14137 | 12724 | 11842 | 10432 | 9550 | 8668 | 8138 | 7696 | 7078 | 6814 |  |  |  |
| fib(10) optimised | 23 | 6 | 10789 | 7078 | 5664 | 4603 | 3983 | 3629 |  |  |  |  |  |  |  |  |  |  |  |
| loop to 50 as built | 19 | 14 | 5181 | 3375 | 2470 | 2168 | 1964 | 1861 | 1561 | 1361 | 1161 | 1061 | 959 | 909 | 759 | 709 |  |  |  |
| loop to 50 optimised | 14 | 5 | 1877 | 1273 | 665 | 560 | 507 |  |  |  |  |  |  |  |  |  |  |  |  |
| map add1 ×5 as built | 58 | 17 | 2735 | 2220 | 1939 | 1869 | 1751 | 1629 | 1496 | 1385 | 1202 | 1123 | 1062 | 988 | 915 | 797 | 763 | 740 | 738 |
| map add1 ×5 optimised | 35 | 9 | 955 | 815 | 737 | 660 | 574 | 478 | 451 | 424 | 422 |  |  |  |  |  |  |  |  |
| fact(5) as built | 21 | 11 | 704 | 588 | 548 | 420 | 365 | 315 | 288 | 256 | 239 | 212 | 197 |  |  |  |  |  |  |
| fact(5) optimised | 18 | 5 | 320 | 190 | 140 | 122 | 109 |  |  |  |  |  |  |  |  |  |  |  |  |
| 1000 + 2000 as built | 4 | 3 | 10 | 6 | 4 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| 1000 + 2000 optimised | 4 | 3 | 10 | 6 | 4 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |

States:

| Fixture | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| sum(10) as built | 167 | 141 | 131 | 97 | 86 | 76 | 70 | 63 | 59 | 53 | 50 |  |  |  |  |  |  |
| sum(10) optimised | 76 | 48 | 37 | 33 | 29 |  |  |  |  |  |  |  |  |  |  |  |  |
| fib(10) as built | 273 | 243 | 231 | 171 | 156 | 143 | 133 | 117 | 107 | 97 | 91 | 86 | 79 | 76 |  |  |  |
| fib(10) optimised | 114 | 78 | 62 | 52 | 45 | 41 |  |  |  |  |  |  |  |  |  |  |  |
| loop to 50 as built | 121 | 80 | 58 | 53 | 48 | 45 | 39 | 35 | 31 | 29 | 25 | 24 | 21 | 20 |  |  |  |
| loop to 50 optimised | 51 | 39 | 25 | 19 | 15 |  |  |  |  |  |  |  |  |  |  |  |  |
| map add1 ×5 as built | 650 | 540 | 438 | 420 | 392 | 369 | 336 | 313 | 269 | 245 | 228 | 207 | 190 | 161 | 152 | 146 | 144 |
| map add1 ×5 optimised | 225 | 185 | 171 | 148 | 128 | 104 | 94 | 84 | 82 |  |  |  |  |  |  |  |  |
| fact(5) as built | 167 | 141 | 131 | 97 | 86 | 76 | 70 | 63 | 59 | 53 | 50 |  |  |  |  |  |  |
| fact(5) optimised | 76 | 48 | 37 | 33 | 29 |  |  |  |  |  |  |  |  |  |  |  |  |
| 1000 + 2000 as built | 11 | 7 | 5 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |
| 1000 + 2000 optimised | 11 | 7 | 5 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |

Steps at a count of 1 against a tape per register:

| Fixture | Steps at 1 | Steps with a tape per register | Ratio |
|---|---|---|---|
| sum(10) as built | 1314 | 362 | 3.63 |
| sum(10) optimised | 595 | 199 | 2.99 |
| fib(10) as built | 24934 | 6814 | 3.66 |
| fib(10) optimised | 10789 | 3629 | 2.97 |
| loop to 50 as built | 5181 | 709 | 7.31 |
| loop to 50 optimised | 1877 | 507 | 3.70 |
| map add1 ×5 as built | 2735 | 738 | 3.71 |
| map add1 ×5 optimised | 955 | 422 | 2.26 |
| fact(5) as built | 704 | 197 | 3.57 |
| fact(5) optimised | 320 | 109 | 2.94 |
| 1000 + 2000 as built | 10 | 4 | 2.50 |
| 1000 + 2000 optimised | 10 | 4 | 2.50 |

## `map-fold.rxml` as built

`web/src/examples/map-fold.rxml` as built has 186 instructions and names 92 registers, more than
`MAX_REG_TAPES` (58), so `Auto` resolves to 58: 57 registers on tapes of their own and 35 on the
shared tape. Count 58 is therefore where its table stops. Steps at 1 are 3.23 times those at 58.

The spec gives this program 98 register tapes. That figure came from the design prototype, which
counted every register slot up to the highest index named. This lowering counts only the registers the
program names, plus `rr`, and finds 92. Both are above the cap.

| Count | Steps | States |
|---|---|---|
| 1 | 38126 | 9307 |
| 2 | 37839 | 9237 |
| 3 | 32413 | 8675 |
| 4 | 28487 | 6843 |
| 5 | 26646 | 6403 |
| 6 | 21195 | 5230 |
| 7 | 20834 | 5141 |
| 8 | 20440 | 5058 |
| 9 | 20186 | 4989 |
| 10 | 19948 | 4920 |
| 11 | 19708 | 4854 |
| 12 | 19475 | 4790 |
| 13 | 19210 | 4719 |
| 14 | 18972 | 4650 |
| 15 | 18728 | 4585 |
| 16 | 18488 | 4519 |
| 17 | 18281 | 4460 |
| 18 | 18025 | 4395 |
| 19 | 17724 | 4328 |
| 20 | 17516 | 4268 |
| 21 | 17319 | 4207 |
| 22 | 17115 | 4145 |
| 23 | 16921 | 4087 |
| 24 | 16745 | 4030 |
| 25 | 16603 | 3983 |
| 26 | 16360 | 3904 |
| 27 | 16234 | 3864 |
| 28 | 16010 | 3790 |
| 29 | 15780 | 3714 |
| 30 | 15588 | 3657 |
| 31 | 15409 | 3604 |
| 32 | 15249 | 3555 |
| 33 | 15049 | 3501 |
| 34 | 14821 | 3446 |
| 35 | 14661 | 3397 |
| 36 | 14509 | 3348 |
| 37 | 14353 | 3298 |
| 38 | 14186 | 3244 |
| 39 | 14037 | 3196 |
| 40 | 13892 | 3150 |
| 41 | 13761 | 3109 |
| 42 | 13644 | 3072 |
| 43 | 13497 | 3025 |
| 44 | 13383 | 2989 |
| 45 | 13230 | 2940 |
| 46 | 13116 | 2904 |
| 47 | 12987 | 2863 |
| 48 | 12867 | 2825 |
| 49 | 12759 | 2791 |
| 50 | 12654 | 2758 |
| 51 | 12543 | 2723 |
| 52 | 12441 | 2691 |
| 53 | 12346 | 2661 |
| 54 | 12219 | 2626 |
| 55 | 12080 | 2590 |
| 56 | 11985 | 2560 |
| 57 | 11894 | 2530 |
| 58 | 11803 | 2500 |

## What the tables show

- In every row, steps and states both fall with each register tape added.
- The last cell of each row, a tape per register, has the same steps and states that `0b5f9758`
  ("Lower rxm to the symbolic machine with a tape per register") measured before the shared tape existed.
- States grow quickly as the count falls, because each instruction builds its own walk states:
  `map-fold.rxml` has 9,307 states at a count of 1 against 2,500 at 58.
