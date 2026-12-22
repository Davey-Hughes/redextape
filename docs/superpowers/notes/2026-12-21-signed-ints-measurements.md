# Signed Ints Example Measurement Gate (PR 6)

- **Date:** 2026-12-21
- **Base commit:** `3182c397`
- **Caps:** `TM_DEFAULT_CAPS` = `5,000,000` steps (fitted width `<= 64`); λ cap = `10,000` reductions (matching `LAMBDA_STEPS` in `web/tests/browser/examples.test.ts`)
- **Spec:** [2026-12-17-signed-ints-design.md](../specs/2026-12-17-signed-ints-design.md) (§10.2)

## Measurement Findings & Task 2 Decisions

Measuring all 33 existing shipped examples in both `Int` and `Nat` modes across Unary TM, Binary TM, and λ yielded five concrete outcomes that drive Task 2's per-example dispositions:

1. **rxC `for`-loop step `STRICT_FOR_CLAUSE`:** `countdown.rxc`, `fact.rxc`, and `sum-to.rxc` use `for (nat i = 1; i <= n; i++)`; under `int`, checked `i++` triggers `STRICT_FOR_CLAUSE` (`"an rxC `for` initializer or step that may fault or diverge"`) and the λ backend declines them. All three keep `nat` with an explanatory source comment.
2. **Unary TM ZigZag `0..31` positive ceiling:** ZigZag encoding halves Unary TM's positive capacity in the `0..63` field (`-32..31`). `arithmetic.rxt` (`40 + 2`) and `closure.rxt` (`add_n(40)`) overflow Unary TM (`zz(40) = 80 >= 64`) under `Int`, so both keep `Nat` with a source comment. `parse-digits.rxt` naturally infers `Nat` from `code(c)` and finishes Unary TM (`w=64`, `262,991` steps). `parse-digits.rxc` overflows Unary TM under both `int` and `nat` (since `char` aliases `int`, `'0' = 48 -> zz(48) = 96 >= 64`) and stays on `int`.
3. **Unary TM 5M step cap on curried rxML:** `first-big.rxml` hits the `5,000,000`-step cap (`capped`, `w=32`) under `Int`, whereas under `Nat` it finishes in `2,623,135` steps (`ok`, `w=16`). Annotating `nat` with a source comment restores `EVERY_LEG_ENDS` for `first-big.rxml`.
4. **First-load `HISTORY_BYTES` λ window:** `sum-to.rxt` (`FIRST_LOAD`) completes in `1,501` λ steps under `Int`, which fills the initial browser `HISTORY_BYTES` window around step `1,326` before ending; under `Nat`, λ completes in `951` steps inside the initial window. Annotating `sum_to(n: Nat) -> Nat` with a source comment preserves crisp first-load UX.
5. **Nine clean migrations to `Int`/`int`:** `box-span.rxt`, `countdown.rxt`, `is-even.rxc`, `map-fold.rxc`, `rect-move.rxt`, `rect-move.rxml`, `shapes.rxt`, `shapes.rxc`, and `shapes.rxml` all finish cleanly on every leg under `Int`/`int` and migrate from `Nat`/`nat` to `Int`/`int`.

## Existing Shipped Examples (`Int` vs `Nat`, 66 Rows)

`Cur` records each example's typing on base `3182c397` before Task 2; `Mode` records the measurement configuration (`Int` vs `Nat`).

| Example | Cur | Mode | Type | Unary TM | Binary TM | Lambda |
|---|---|---|---|---|---|---|
| arithmetic.rxt | Nat | Int | `Int` | w=64 st=492 steps=1 (overflow) | w=8 st=115 steps=426 (ok) | steps=36 maxd=52 (ok) |
| arithmetic.rxt | Nat | Nat | `Nat` | w=64 st=123 steps=2870 (ok) | w=8 st=112 steps=405 (ok) | steps=7 maxd=48 (ok) |
| box-span.rxt | Nat | Int | `Int` | w=32 st=12250 steps=358505 (ok) | w=8 st=13989 steps=106686 (ok) | steps=1377 maxd=99 (ok) |
| box-span.rxt | Nat | Nat | `Nat` | w=16 st=9605 steps=175957 (ok) | w=4 st=10989 steps=58621 (ok) | steps=1120 maxd=86 (ok) |
| box-span.rxc | Int | Int | `int` | w=32 st=21040 steps=882789 (ok) | w=8 st=23635 steps=260513 (ok) | steps=1710 maxd=106 (ok) |
| box-span.rxc | Int | Nat | type error (`min`/`max` take `int`) | - | - | - |
| closure.rxt | Nat | Int | `Int` | w=64 st=3021 steps=7552 (overflow) | w=8 st=3163 steps=13315 (ok) | steps=38 maxd=52 (ok) |
| closure.rxt | Nat | Nat | `Nat` | w=64 st=2148 steps=79307 (ok) | w=8 st=3160 steps=13294 (ok) | steps=9 maxd=48 (ok) |
| count-passing.rxt | Int | Int | `Nat` | w=16 st=7142 steps=245441 (ok) | w=4 st=8360 steps=82433 (ok) | steps=1074 maxd=61 (ok) |
| count-passing.rxt | Int | Nat | `Nat` | w=8 st=6942 steps=136334 (ok) | w=4 st=8175 steps=81709 (ok) | steps=966 maxd=61 (ok) |
| count-passing.rxml | Int | Int | `int` | w=32 st=27450 steps=2279104 (ok) | w=8 st=32726 steps=683795 (ok) | steps=1165 maxd=64 (ok) |
| count-passing.rxml | Int | Nat | `int` | w=32 st=27250 steps=2267665 (ok) | w=8 st=32521 steps=682527 (ok) | steps=1057 maxd=57 (ok) |
| countdown.rxt | Nat | Int | `List<Int>` | w=16 st=4757 steps=91900 (ok) | w=4 st=3903 steps=25955 (ok) | steps=5958 maxd=92 (ok) |
| countdown.rxt | Nat | Nat | `List<Nat>` | w=8 st=2991 steps=41397 (ok) | w=4 st=3314 steps=24310 (ok) | steps=4641 maxd=79 (ok) |
| countdown.rxc | Nat | Int | `list<int>` | w=16 st=3778 steps=79805 (ok) | w=4 st=3101 steps=22464 (ok) | declined (`STRICT_FOR_CLAUSE`: rxC `for` initializer/step may fault or diverge) |
| countdown.rxc | Nat | Nat | `list<nat>` | w=8 st=2336 steps=33194 (ok) | w=4 st=2676 steps=20046 (ok) | steps=580 maxd=61 (ok) |
| countdown.rxml | Int | Int | `int list` | w=16 st=1968 steps=52797 (ok) | w=4 st=1436 steps=15396 (ok) | steps=1885 maxd=62 (ok) |
| countdown.rxml | Int | Nat | `nat list` | w=8 st=1198 steps=23821 (ok) | w=4 st=1412 steps=15336 (ok) | steps=409 maxd=52 (ok) |
| fact.rxt | Int | Int | `Int` | w=64 st=2438 steps=235033 (ok) | w=8 st=2872 steps=41086 (ok) | steps=3966 maxd=72 (ok) |
| fact.rxt | Int | Nat | `Nat` | w=32 st=1200 steps=79047 (ok) | w=8 st=2220 steps=30846 (ok) | steps=7398 maxd=83 (ok) |
| fact.rxc | Nat | Int | `int` | w=64 st=4793 steps=413751 (ok) | w=8 st=5645 steps=67972 (ok) | declined (`STRICT_FOR_CLAUSE`: rxC `for` initializer/step may fault or diverge) |
| fact.rxc | Nat | Nat | `nat` | w=32 st=2576 steps=134826 (ok) | w=8 st=4240 steps=47170 (ok) | steps=931 maxd=74 (ok) |
| fact.rxml | Int | Int | `int` | w=64 st=2438 steps=235033 (ok) | w=8 st=2872 steps=41086 (ok) | steps=3966 maxd=72 (ok) |
| fact.rxml | Int | Nat | `nat` | w=32 st=1200 steps=79047 (ok) | w=8 st=2220 steps=30846 (ok) | steps=7398 maxd=83 (ok) |
| fact-12.rxt | Int | Int | `Int` | w=64 st=2454 steps=541516 (overflow) | w=32 st=8740 steps=721916 (ok) | steps=10000 maxd=85 (unfinished(>10k)) |
| fact-12.rxt | Int | Nat | `Nat` | w=64 st=1208 steps=349923 (overflow) | w=32 st=7176 steps=481964 (ok) | steps=10000 maxd=252 (unfinished(>10k)) |
| first-big.rxt | Int | Int | `Int` | w=32 st=27696 steps=865189 (ok) | w=8 st=33385 steps=256731 (ok) | steps=988 maxd=80 (ok) |
| first-big.rxt | Int | Nat | `Nat` | w=16 st=25673 steps=447466 (ok) | w=4 st=28697 steps=144392 (ok) | steps=962 maxd=86 (ok) |
| first-big.rxml | Int | Int | `int` | w=32 st=138284 steps=5000000 (capped) | w=8 st=153754 steps=1446434 (ok) | steps=665 maxd=75 (ok) |
| first-big.rxml | Int | Nat | `nat` | w=16 st=134502 steps=2623135 (ok) | w=4 st=142310 steps=808755 (ok) | steps=619 maxd=81 (ok) |
| is-even.rxt | Int | Int | `Bool` | w=16 st=2697 steps=55731 (ok) | w=4 st=1629 steps=15054 (ok) | steps=3311 maxd=68 (ok) |
| is-even.rxt | Int | Nat | `Bool` | w=8 st=1363 steps=23940 (ok) | w=4 st=1589 steps=14964 (ok) | steps=654 maxd=57 (ok) |
| is-even.rxc | Nat | Int | `bool` | w=16 st=5233 steps=93187 (ok) | w=4 st=4631 steps=25326 (ok) | steps=816 maxd=65 (ok) |
| is-even.rxc | Nat | Nat | `bool` | w=8 st=3853 steps=41274 (ok) | w=4 st=4415 steps=24635 (ok) | steps=1854 maxd=64 (ok) |
| is-even.rxml | Int | Int | `bool` | w=16 st=3385 steps=79033 (ok) | w=4 st=2169 steps=21461 (ok) | steps=3324 maxd=74 (ok) |
| is-even.rxml | Int | Nat | `bool` | w=8 st=1847 steps=35214 (ok) | w=4 st=2121 steps=21371 (ok) | steps=667 maxd=63 (ok) |
| map-fold.rxt | Int | Int | `Int` | w=32 st=9338 steps=528930 (ok) | w=8 st=10580 steps=161487 (ok) | steps=739 maxd=52 (ok) |
| map-fold.rxt | Int | Nat | `Nat` | w=16 st=7353 steps=266863 (ok) | w=4 st=8610 steps=91785 (ok) | steps=535 maxd=41 (ok) |
| map-fold.rxc | Nat | Int | `int` | w=32 st=6108 steps=267229 (ok) | w=8 st=5272 steps=71116 (ok) | steps=816 maxd=68 (ok) |
| map-fold.rxc | Nat | Nat | `nat` | w=16 st=3745 steps=120067 (ok) | w=4 st=4322 steps=40034 (ok) | steps=417 maxd=59 (ok) |
| map-fold.rxml | Int | Int | `int` | w=32 st=166800 steps=5000000 (capped) | w=8 st=185248 steps=5000000 (capped) | steps=799 maxd=59 (ok) |
| map-fold.rxml | Int | Nat | `nat` | w=32 st=163161 steps=5000000 (capped) | w=8 st=185245 steps=5000000 (capped) | steps=595 maxd=51 (ok) |
| parse-digits.rxt | Nat | Int | `Bool` | w=64 st=5323 steps=272520 (overflow) | w=8 st=6092 steps=44914 (ok) | steps=10000 maxd=261 (unfinished(>10k)) |
| parse-digits.rxt | Nat | Nat | `Bool` | w=64 st=3111 steps=262991 (ok) | w=8 st=4725 steps=32620 (ok) | steps=10000 maxd=306 (unfinished(>10k)) |
| parse-digits.rxc | Int | Int | `bool` | w=64 st=6495 steps=24935 (overflow) | w=8 st=6622 steps=49248 (ok) | steps=10000 maxd=322 (unfinished(>10k)) |
| parse-digits.rxc | Int | Nat | `bool` | w=64 st=4974 steps=27547 (overflow) | w=8 st=5815 steps=42556 (ok) | steps=10000 maxd=369 (unfinished(>10k)) |
| rect-move.rxt | Nat | Int | `(List<Int>, Bool)` | w=32 st=26490 steps=1220381 (ok) | w=8 st=32374 steps=379438 (ok) | steps=897 maxd=88 (ok) |
| rect-move.rxt | Nat | Nat | `(List<Nat>, Bool)` | w=32 st=24737 steps=1194601 (ok) | w=8 st=32367 steps=379396 (ok) | steps=868 maxd=77 (ok) |
| rect-move.rxml | Nat | Int | `int list * bool` | w=32 st=60487 steps=3722681 (ok) | w=8 st=70009 steps=1103506 (ok) | steps=898 maxd=88 (ok) |
| rect-move.rxml | Nat | Nat | `nat list * bool` | w=32 st=57813 steps=3684503 (ok) | w=8 st=69980 steps=1103464 (ok) | steps=869 maxd=77 (ok) |
| run-lengths.rxt | Int | Int | `List<(Int, Int)>` | w=32 st=18852 steps=1897515 (ok) | w=8 st=20410 steps=571333 (ok) | steps=2715 maxd=93 (ok) |
| run-lengths.rxt | Int | Nat | `List<(Nat, Nat)>` | w=32 st=16197 steps=1845269 (ok) | w=8 st=20333 steps=571266 (ok) | steps=2430 maxd=82 (ok) |
| run-lengths.rxml | Int | Int | `(int * int) list` | w=32 st=18852 steps=1897515 (ok) | w=8 st=20410 steps=571333 (ok) | steps=2715 maxd=93 (ok) |
| run-lengths.rxml | Int | Nat | `(nat * nat) list` | w=32 st=16197 steps=1845269 (ok) | w=8 st=20333 steps=571266 (ok) | steps=2430 maxd=82 (ok) |
| shapes.rxt | Nat | Int | `Int` | w=64 st=15431 steps=1308754 (ok) | w=8 st=20910 steps=214786 (ok) | steps=597 maxd=53 (ok) |
| shapes.rxt | Nat | Nat | `Nat` | w=32 st=12094 steps=630767 (ok) | w=8 st=18534 steps=203280 (ok) | steps=548 maxd=72 (ok) |
| shapes.rxc | Nat | Int | `int` | w=64 st=14409 steps=986127 (ok) | w=8 st=18720 steps=156090 (ok) | steps=1287 maxd=85 (ok) |
| shapes.rxc | Nat | Nat | `nat` | w=32 st=10332 steps=450902 (ok) | w=8 st=15477 steps=141380 (ok) | steps=1030 maxd=81 (ok) |
| shapes.rxml | Nat | Int | `int` | w=64 st=8560 steps=560614 (ok) | w=8 st=12011 steps=96086 (ok) | steps=423 maxd=62 (ok) |
| shapes.rxml | Nat | Nat | `nat` | w=32 st=5914 steps=256562 (ok) | w=8 st=10127 steps=87316 (ok) | steps=374 maxd=81 (ok) |
| sum-to.rxt | Int | Int | `Int` | w=32 st=3282 steps=134635 (ok) | w=8 st=2158 steps=24440 (ok) | steps=1501 maxd=64 (ok) |
| sum-to.rxt | Int | Nat | `Nat` | w=16 st=1379 steps=40261 (ok) | w=4 st=1561 steps=12976 (ok) | steps=951 maxd=72 (ok) |
| sum-to.rxc | Nat | Int | `int` | w=32 st=5100 steps=222336 (ok) | w=8 st=4011 steps=49688 (ok) | declined (`STRICT_FOR_CLAUSE`: rxC `for` initializer/step may fault or diverge) |
| sum-to.rxc | Nat | Nat | `nat` | w=16 st=2548 steps=77498 (ok) | w=4 st=2879 steps=25046 (ok) | steps=893 maxd=80 (ok) |
| sum-to.rxml | Int | Int | `int` | w=32 st=9305 steps=831775 (ok) | w=8 st=8929 steps=232193 (ok) | steps=3505 maxd=53 (ok) |
| sum-to.rxml | Int | Nat | `nat` | w=16 st=6460 steps=394768 (ok) | w=4 st=7382 steps=131493 (ok) | steps=632 maxd=51 (ok) |

## New Signed Showcase (`signed.{rxt,rxc,rxml}`, 3 Rows)

Measured against base `3182c397` under the same `TM_DEFAULT_CAPS` (`5,000,000`) and λ (`10,000`) caps; all three evaluate to `-5` and finish on every leg.

| Example | Type | Value | Unary TM | Binary TM | Lambda |
|---|---|---|---|---|---|
| signed.rxt | `Int` | `-5` | w=16 st=5754 steps=109704 (ok) | w=4 st=4676 steps=32199 (ok) | steps=708 maxd=61 (ok) |
| signed.rxc | `int` | `-5` | w=16 st=6078 steps=101365 (ok) | w=4 st=4974 steps=28922 (ok) | steps=923 maxd=78 (ok) |
| signed.rxml | `int` | `-5` | w=16 st=14920 steps=378701 (ok) | w=4 st=14166 steps=118323 (ok) | steps=651 maxd=60 (ok) |
