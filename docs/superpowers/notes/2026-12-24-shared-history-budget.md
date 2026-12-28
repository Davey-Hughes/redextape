# What five runs hold, and eight, under one history budget

Measured on 2026-12-24 on the branch `view-flags-legs` at "Keep both runs' entries when a view changes its
kind", before the branch was rebased onto `653eca81` (#362); since the rebase that commit is `e9328b2f`. `main` had
no symbolic TM then, so the TMs are binary. The site now opens on the symbolic one, which was measured after the
rebase, on 2026-12-25: see [With a symbolic TM](#with-a-symbolic-tm).

The spec left the bound on history memory to be
[chosen by measuring](../specs/2026-12-18-view-compile-flags-design.md), and decision 3 of
[the plan](../plans/2026-12-23-view-flags-pr3-pr4-box.md) chose a shared total: `HISTORY_TOTAL_BYTES`, five
whole histories of 32 MiB, split evenly among the runs the page wants. Its Task 5 accepts that if, on the
site's largest example, eight runs hold at most 1.1 times the heap of five.

**On that example they hold 1.06 times as much. Other programs go past 1.1, the site's own examples among them:**

- `rounds(2000)`, a loop long enough to fill all eight histories, holds 1.20 or 1.35 times as much, depending on
  which runs are added.
- With one more rxm, TM and clif, 13 of the site's 36 examples pass 1.1, each read once. The highest is
  `rect-move.rxt`, at 1.23.
- `sum_to(2750)`, which fills all but one of its eight histories, does not: 1.065, read once.

These figures are for the page's whole heap, and part of that is outside the histories, where no history budget
reaches. No constant was changed.

**With a symbolic TM, the one the site opens on, the same ratios hold while every TM is symbolic, and not beside a
binary one:**

- Symbolic TMs only: `rounds(2000)` holds 1.22 or 1.35 times as much with eight runs, and 4 of the 36 examples pass
  1.1, with 2.1 MB more at most.
- Eight runs with a symbolic TM and a binary one hold 1.5 to 14 times what five with the symbolic one do, on all 36
  examples. Three of them hold more than 51 MB more, `map-fold.rxml` the most: 70.02 MB with five and 184.58 with
  eight. On no example is that more than 0.6 MB above what five runs with a binary TM hold.

Two more questions were measured beside it: what an edit costs with one rxm flag set open and with four, and
what `forgetParts` in `main.ts` adds to each draw.

## How it was measured

Headless Chromium 156.0.8078.4 on a Ryzen 9 9950X3D (32 threads), which other builds shared. The load average
stands beside each timing; it does not move the heap figures. MB is 10^6 bytes. No test asserts these figures.

The heap and the edits are cases (j) and (i) of `web/tests/browser/record-cost.test.ts`, run by
`pnpm run test:probe:record`. Today's page wants at most five runs, so (j) gives `view-legs.ts` its wants
itself, with no view on the page. From there everything is the page's own: the split, the budget named to a real
session worker, the rings and the replies. Each reading is the growth of `usedJSHeapSize` from before the
page's session is made to after every run has filled its ring or ended, with two forced collections before each
of the two. It covers the page, not the worker. Every ring is then emptied in
turn, and what is left counts as outside the rings.

Five runs are those of a page with a view of each kind open and a binary TM: λ, and rxm, TM (auto width), clif and
x86-64 asm as built. Eight are those and either one more rxm, TM and clif at `-O2`, or three more rxm (`-O1`,
`-O2`, `-O2 --no-opt dce`), eight distinct keys each time. No symbolic TM is among them, since `main` had none then.

## The heap

The three sets of runs took turns, five rounds after one that was not counted, and the whole case was run twice.
Each figure is a median, and no reading was more than 0.04 MB from it.

| Program | Runs | Heap, MB | Times five's | In the rings, MB | Outside them, MB | Rings full |
|---|---|---|---|---|---|---|
| `shapes.rxc`, 497 characters, the largest example | five | 49.83 | 1 | 39.39 | 10.44 | TM |
| | eight, one more rxm, TM and clif | 52.66 | 1.057 | 39.14 | 13.52 | λ, TM as built |
| | eight, three more rxm | 37.61 | 0.755 | 26.99 | 10.62 | λ, TM |
| `rounds(2000)`, a loop of 2,000 calls of `sum_to(50)` | five | 145.11 | 1 | 141.86 | 3.25 | all |
| | eight, one more rxm, TM and clif | 173.47 | 1.195 | 169.38 | 4.09 | all |
| | eight, three more rxm | 196.22 | 1.352 | 192.92 | 3.30 | all |

**The 1.057 of `shapes.rxc` is not growth of the histories.** With one more rxm, TM and clif the rings hold 0.25
MB less than five's do: the three added hold 12.67 MB, and the others 12.92 less than before, nearly all of it λ's
and the TM's. The part outside the rings grows by 3.08 MB. What that part is made of was not measured.

It can be most of the heap. The most any example held was `map-fold.rxml`, read once: 188.22 MB with five runs,
82.77 in the rings and 105.45 outside them, and 176.61 MB with eight, 70.01 and 106.60.

**The bound is kept in the units it is written in.** Eight full rings of `rounds(2000)` are charged 20.97 MB each,
167.8 MB together, as five of 33.55 MB are. What a ring holds for its charge differs by run:

| Run of `rounds(2000)` | Frames | Charged, MB | Heap, MB | Heap / charge |
|---|---|---|---|---|
| λ, of five | 1,265 | 33.57 | 6.37 | 0.19 |
| asm as built, of five | 40,517 | 33.55 | 23.03 | 0.69 |
| TM as built, of five | 81,617 | 33.55 | 30.87 | 0.92 |
| clif as built, of five | 8,472 | 33.56 | 36.15 | 1.08 |
| rxm as built, of five | 22,184 | 33.55 | 45.45 | 1.35 |
| TM `-O2`, of eight | 53,266 | 20.97 | 19.66 | 0.94 |
| clif `-O2`, of eight | 13,065 | 20.97 | 26.20 | 1.25 |
| rxm `-O2`, of eight | 33,025 | 20.97 | 34.77 | 1.66 |

λ holds a fifth of its charge, so a smaller share for λ gives back little of what the added runs take: if every
other ring held exactly its charge, the rings of eight would hold 1.07 times what those of five do. The rxm and
clif rings hold more than their charge, but that is not the whole of the rise either. With both at their charge
and everything else as read, five runs would hold 130.6 MB, and eight 145.4 or 145.9: 1.11 with one more rxm, TM
and clif, and 1.12 with three more rxm.

**Why rxm and clif rings hold more than their charge was not found.** It is not confined to small frames, and not
every small frame has it:

- rxm: an `-O2` frame of `rounds(2000)` is charged 635 bytes and holds 1,053. But the as-built rings of the
  examples that were charged at least 0.3 MB, 17 of them, hold 1.08 to 1.24 times their charge at 2,800 to 9,900
  bytes a frame.
- clif: an `-O2` frame of `rounds(2000)` is charged 1,605 bytes, and the ring holds 1.25 times its charge. At
  `-O2` `fact-12.rxt` is charged less for a frame, 1,240 bytes, and its ring holds 0.92.

An earlier draft of the probe read each of the site's 36 examples once, with five runs and with one more rxm, TM and
clif. The ratio went from 0.73 to 1.23 and passed 1.1 on 13 of them:

| Example | Five, MB | Eight, MB | Times five's | Five's rings give up, MB | The added rings hold, MB | Rings full, of eight |
|---|---|---|---|---|---|---|
| `rect-move.rxt` | 58.29 | 71.45 | 1.226 | 10.85 | 20.61 | λ, both TM |
| `fact-12.rxt` | 42.93 | 51.12 | 1.191 | 13.49 | 19.25 | λ, both TM |
| `run-lengths.rxt` | 58.58 | 67.70 | 1.156 | 13.59 | 20.82 | λ, both TM |
| `run-lengths.rxml` | 58.59 | 67.69 | 1.155 | 13.59 | 20.82 | λ, both TM |
| `rect-move.rxml` | 89.04 | 101.90 | 1.144 | 11.16 | 20.62 | λ, both TM |
| eight more | 10.59 to 24.78 | 11.95 to 28.65 | 1.105 to 1.175 | 0 to 2.42 | 1.35 to 5.92 | λ or none |

In the first five the TM at `-O2` fills a ring of its own, which holds 18.3 to 19.0 MB, while the TM as built
gives up 10.7 to 11.2 and λ 0.1 to 2.4. The total does not stop that: five's rings are charged 62 to 78 MB of its
167.8, and eight's 66 to 79. In the other eight no ring but λ's is full, so the added runs bring what they record
and the split takes little back. Outside the rings the heap grows on all 13, by 0.2 to 3.4 MB.

The draft read `sum_to(2750)` too: 151.38 MB with five runs, every ring full, and 161.29 MB with eight, every ring
full but that of the rxm at `-O2`.

## With a symbolic TM

Measured on 2026-12-25 at `521c74fd`, with the packages built after the rebase. (j) now runs once with a binary TM on
the page and once with a symbolic one, and has a fourth set: a symbolic and a binary TM, both as built, with one more
rxm and clif at `-O2`. The symbolic case was run twice. The two medians differ by 0.01 MB at most, and no reading
was more than 0.05 MB from its median. The binary one gives the figures of the table above again, to 0.05 MB.

| Program | Runs, on a page with a symbolic TM | Heap, MB | Times five's | More than five, MB | In the rings, MB | Outside them, MB | Rings full |
|---|---|---|---|---|---|---|---|
| `shapes.rxc` | five | 10.50 | 1 | | 10.14 | 0.36 | none |
| | eight, one more rxm, TM and clif | 9.80 | 0.933 | -0.70 | 9.16 | 0.64 | λ |
| | eight, three more rxm | 9.12 | 0.868 | -1.38 | 8.58 | 0.54 | λ |
| | eight, one more rxm and clif, and a binary TM | 38.67 | 3.683 | 28.17 | 27.91 | 10.76 | λ, binary TM |
| `rounds(2000)` | five | 144.71 | 1 | | 143.88 | 0.83 | all |
| | eight, one more rxm, TM and clif | 177.24 | 1.225 | 32.53 | 176.32 | 0.92 | all |
| | eight, three more rxm | 195.03 | 1.348 | 50.32 | 194.15 | 0.88 | all |
| | eight, one more rxm and clif, and a binary TM | 173.65 | 1.200 | 28.94 | 170.30 | 3.35 | all |

**With every history full, eight runs hold what they did with a binary TM:** 1.20 to 1.35 times five's, and at most 50
MB more, where it was 51. A full ring of the symbolic TM holds 0.98 times its charge as built and 1.21 times at `-O2`,
against 0.92 and 0.94 for the binary one.

**On `shapes.rxc` the symbolic TM ends after 646 frames, which hold 0.50 MB,** where the binary one fills its ring with
29.74. So five runs hold 10.50 MB in place of 49.83, and the ring of a second symbolic TM, at `-O2`, holds 0.17. With a
binary TM among the eight, its ring holds 18.91 MB, and 10.76 are outside the rings.

**What lies outside the rings comes almost all with the binary TM.** On `shapes.rxc` five runs leave 10.45 MB outside
them with a binary TM and 0.36 with a symbolic one, and the other four runs are the same. No example leaves more than
1.08 MB outside with five runs and a symbolic TM. No history budget reaches this part. What it is made of was not
measured.

Each of the 36 examples was read once on a page with a symbolic TM. With one more rxm, TM and clif, the TM symbolic
too, the ratio goes from 0.71 to 1.18. It passes 1.1 on four: `arithmetic.rxt` (1.18, from 0.10 MB to 0.12),
`rect-move.rxt` (1.16), `shapes.rxml` (1.15) and `shapes.rxt` (1.13). Only `rect-move.rxt` is among the 13 that pass it
with a binary TM. The most any of the 36 gains is 2.12 MB.

With one more rxm and clif, and a binary TM, all 36 pass 1.35, and three gain more than 51 MB:

| Example | Five, MB | Eight with both TMs, MB | Times five's | More than five, MB | Outside the rings, five and eight, MB | Five with a binary TM, MB |
|---|---|---|---|---|---|---|
| `map-fold.rxml` | 70.02 | 184.58 | 2.64 | 114.56 | 1.08 and 106.23 | 188.22 |
| `first-big.rxml` | 17.59 | 117.57 | 6.68 | 99.98 | 1.06 and 81.60 | 123.65 |
| `rect-move.rxml` | 25.16 | 84.50 | 3.36 | 59.34 | 0.73 and 39.80 | 89.04 |
| the other 33 | 0.10 to 19.47 | 0.28 to 55.01 | 1.53 to 14.04 | 0.18 to 37.65 | 0.05 to 0.71 and 0.11 to 18.90 | 0.44 to 64.57 |

The last column is from the pass of 2026-12-24. **On every example eight runs with both TMs hold at most 0.6 MB more
than five with a binary one did.** The high ratios come from how little five hold with a symbolic TM.

**More TMs of characters add more.** Three beside the symbolic one, binary and unary as built and binary at `-O1`, were
read once on two examples. `map-fold.rxml` held 321.62 MB, 204.34 of it outside the rings, and `first-big.rxml` 229.57,
160.12 of it outside.

## An edit with one rxm flag set, and with four

`shapes.rxc` again, in one warm worker, 25 timed edits of each kind in turn. The case was run five times. The table
gives the range of the medians and, in brackets, of all the edits. The load average fell from 58 to 34 in
the first run and from 54 to 31 in the second, and was 9 to 12 in the other three.

| Open | To `compiled`, ms | To `result`, ms |
|---|---|---|
| λ and one rxm | 1.7 to 1.8 (1.4 to 6.0) | 19.9 to 20.7 (18.4 to 58.8) |
| λ and four rxm | 3.0 to 3.4 (2.6 to 11.2) | 25.9 to 27.8 (22.6 to 47.4) |
| λ, one rxm and one TM | 134 to 144 (125 to 227) | 370 to 388 (335 to 559) |
| λ, four rxm and four TM | 260 to 284 (242 to 398) | 653 to 684 (600 to 891) |

Three more rxm flag sets add about 1.5 ms before the views redraw, and 6 to 7 ms until every run is recorded.
**Three more rxm sets and three more TM ones together add 125 to 140 ms and 280 to 300 ms.** The worker compiled
the program's Core once in every edit, whatever was open. (i) counts the calls and fails on a second one.

(i) now names a budget with each edit, the share `legBudget` gives, as the page does. Only the nine runs of the
last row get less by it than a whole history, so that row does not compare with figures taken before this note.
The first of the five runs was made before the change. Its nine runs recorded whole histories, and its median to
`result`, 711.5 ms (679.7 to 1,011.9), is left out of the row.

## `forgetParts` in a draw

`draw` in `main.ts` now calls `forgetParts` each time, during play too, and its work grows with the views. For
this a copy of `main.ts` with timers around it and around the rest of the draw stood in for the file, and is not
in the repo. `rounds(2000)` was played at 60 steps a second for 5 s in one view after another, four rounds after
one that was not counted, in two layouts that took turns, each run twice: the wide default of four views at
1280×896, and 64 views, the most the app allows, eight by eight at 2560×1440, with every kind among them.

The page's clock ticks in steps of 0.1 ms. So every second draw made the one call the app makes, whose mean over
the draws is the first figure, and the others made 51 in a row, whose median is the second. Shares are of the
whole draw, by the means.

| Layout | Playing | Draws | One call, µs | One of 51, µs | Rest of the draw, median ms | Share |
|---|---|---|---|---|---|---|
| four views | λ | 2,341 and 2,317 | 9 and 14 | 2 and 4 | 4.2 and 5.0 | 0.19% and 0.25% |
| | rxm | 1,142 and 1,159 | 18 and 29 | 4 and 4 | 5.0 and 6.6 | 0.35% and 0.40% |
| | TM | 1,135 and 1,168 | 17 and 26 | 4 and 4 | 4.9 and 6.7 | 0.34% and 0.35% |
| 64 views | λ | 158 and 140 | 156 and 176 | 112 and 129 | 98.9 and 113.0 | 0.16% and 0.16% |
| | rxm | 117 and 116 | 140 and 182 | 129 and 129 | 107.9 and 114.2 | 0.12% and 0.15% |
| | TM | 115 and 111 | 174 and 213 | 133 and 128 | 112.2 and 124.3 | 0.14% and 0.16% |

The highest share in any single round was 0.48%, with four views, against the 2% above which it was to be looked at
again. The load average was 7 to 12 in the first run of each layout and 10 to 22 in the second.

## What is outside the histories

Measured on 2026-12-26 at `d1f3766d`, in headless Chromium 156.0.8078.4 on the machine above. Other builds shared it:
the load average was 2 to 158, which does not move a heap figure. MB is 10^6 bytes. Each figure is the median of three
readings, which were within 0.02 MB of each other unless the text says otherwise.

**It is the TM's program: the table of its states and rules that the page is sent once a compile.** A binary TM of
`map-fold.rxml` has 185,248 states and 538,376 rules, and the page holds them as 104.4 MB of small objects. The
symbolic one has 2,501 and 2,601, in 0.7 MB. The size follows the program's rules, not its steps, its tape or the
drawing.

Two more parts came with it on the page itself:

- **Each TM view adds 19.4 MB of its own on that example,** almost all of it a list of the states that lead to each
  state, which only the state diagram's local level reads.
- **A TM view that is off the page kept the machine of the program before,** with nothing to read it: 122.7 MB, that
  machine and the view's own part together.

### How it was read

- **By owner:** case (k) of `record-cost.test.ts`. It records five runs as (j) does, with no view on the page, then
  lets go of one thing after another and reads the heap after two forced collections each time. A figure is what the
  heap gave back. The case first holds a list and a typed array of 8,000,000 bytes each: it read 8.000 MB for both, and
  0.002 and 0.000 after they were let go.
- **On the page:** the app from Vite's dev server, with its source and TM views. The heap was read there, and a heap
  snapshot was taken and what each object alone keeps alive was worked out from it. The script is not in the repo.

The case was run twice, the second time with a unary TM too, and the parts of the TM's program came out the same to 0.01
MB. The tables give the first run. In it the heap after everything was let go was up to 2.5 MB from where it began on
`map-fold.rxml`, either way, 1.5 on `first-big.rxml` and 0.25 on `shapes.rxc`. There the total and the rings moved by as
much between rounds, in one lump. What the lump is was not found. The second run did not have it: it ended within 0.11
MB of where it began every time.

### By owner

| MB, with five runs | `map-fold.rxml` | `first-big.rxml` | `shapes.rxc` | `sum-to.rxt` |
|---|---|---|---|---|
| **Binary TM:** states | 185,248 | 142,310 | 18,720 | 1,561 |
| rules | 538,376 | 411,771 | 51,854 | 4,234 |
| outside the rings | 105.44 | 80.73 | 10.38 | 0.88 |
| the rules' lists: read, write and move, one entry a tape | 71.07 | 54.35 | 6.84 | 0.56 |
| the rules themselves | 21.67 | 16.59 | 2.11 | 0.17 |
| the states | 5.93 | 4.56 | 0.60 | 0.05 |
| the states' names | 5.71 | 4.41 | 0.54 | 0.04 |
| **the TM's program, all of it** | **104.38** | **79.92** | **10.10** | **0.83** |
| the TM's owner column in the link index | 0.74 | 0.57 | 0.08 | 0.01 |
| the rxm, clif and asm programs, the rest of the index, the results | 0.29 | 0.35 | 0.20 | 0.05 |
| **Symbolic TM:** states | 2,501 | 2,194 | 267 | 52 |
| rules | 2,601 | 2,305 | 327 | 53 |
| outside the rings | 1.06 | 1.05 | 0.30 | 0.09 |
| the TM's program | 0.73 | 0.64 | 0.09 | 0.02 |

**It grows with the rules:** 194 to 195 bytes a rule on all four, from 4,234 rules to 538,376. The runs differ far more
in steps, from 12,976 to a stop at the cap of 5,000,000. By the code, a rule's lists have an entry for each tape, so a
machine with more tapes would hold more a rule. Every unary or binary machine here has
five.

**A unary TM is held the same way:** 193 to 199 bytes a rule. Its program is 92.44 MB on `map-fold.rxml`, for 166,800
states and 478,022 rules, 74.39 on `first-big.rxml`, 7.65 on `shapes.rxc` and 0.67 on `sum-to.rxt`.

**Once a run, not once a view.** The snapshot has one program object, held by the session, the TM view, its table and
its diagram alike, with one view and with two. A second run has a machine of its own.

**It goes when the run is dropped.** With the TM's run taken off the page as `view-legs.ts` does it, and no view there,
what is left outside the rings is what the other four runs hold. Four edits from the program to one that does not
compile and back left 0.6 MB more on `map-fold.rxml` and on `shapes.rxc` alike, so no machine stays behind.

### What is held twice, or for no reader

**Equal lists, over and over.** The 538,376 rules of `map-fold.rxml` have 1.6 million lists, and 54 that differ.
Holding each once gave back 71.06 MB there, 54.35 on `first-big.rxml`, 6.84 on `shapes.rxc` and 0.56 on `sum-to.rxt`.

**Each view's list of the states before each state.** `state-diagram.ts` builds it for every TM view at every compile,
though only the local level reads it and a view opens on the program level.

| The page's heap, MB | One TM view | Two of the same run | Three |
|---|---|---|---|
| `map-fold.rxml`, binary | 189.66 | 209.08 | 228.51 |
| `first-big.rxml`, binary | 150.74 | 165.71 | 180.69 |
| `shapes.rxc`, binary | 70.06 | 72.16 | 74.22 |
| `sum-to.rxt`, binary | 31.33 | 31.59 | 31.92 |
| `map-fold.rxml`, symbolic | 52.60 | 53.02 | 53.45 |

Of the 19.4 MB, the snapshot gives the list 17.78, and two columns of a number a state 0.74 each.

**The old machine of a view off the page.** A view whose toggle is off, or whose Stage tab is not the one shown, was
not told of a compile. It is told the new program before it is drawn again, so nothing reads the machine it had.
With `map-fold.rxml` and a binary TM, the view taken off the page and the program replaced by `sum-to.rxml`, the heap
was 188.23 MB. With the view shown and hidden again it was 65.55. On the Stage it was 188.29 and 65.68, and on
`shapes.rxc` 49.02 and 37.36. It is one machine for each such view and does not grow with the edits.

**The branch now lets that machine go at the compile.** Read again with that change, the heap at the same moment was
64.49 MB on `map-fold.rxml` and 64.55 on the Stage, and 36.91 on `shapes.rxc` both ways. One case is left: a view moved
to another run while it is off the page keeps the machine of the run it was on until the next compile. That is read from
the code, not tried.

### What could make it smaller

Cheapest first, with the gain on `map-fold.rxml`:

1. **Build the list of states before each state when the local level is first shown.** The list is 17.8 MB for each TM
   view, measured in the snapshot. That a view which never shows that level would save all of it is inferred, not tried.
   A few lines in `state-diagram.ts`.
2. **Send equal lists once.** 71.1 MB for each run of a binary TM and 63.1 for a unary one, both measured by sharing the
   lists on the page. That doing it in the worker saves the same is inferred: a structured clone keeps a list shared
   that was shared when it was sent, so the worker can do it before it posts, and no reader changes. What it adds to a
   compile was not measured.
3. **Hold the rules in number columns:** a rule's next state, and which of the few sets of lists it has. About 93 MB
   for each run of a binary TM, an estimate from 8 bytes a rule, 8 a state and the names as they are. None of it was
   tried. Every reader of a rule changes with it.

The third takes the place of the second. The worker has a machine of its own beside the page's, which these readings do
not cover.

## What follows

- The plan's check passes on the example it names, and the total stays at five histories.
- **1.1 does not hold for every program, nor for every example of the site.** One more rxm, TM and clif take 13 of
  the 36 examples past it, up to 1.23 times and by up to 13 MB. With full rings, eight runs held up to 51 MB more
  than five. Today's page cannot get there, having five runs at most. The flags box can. Davey accepted these
  figures on 2026-12-24: 1.2 to 1.35 times, and at most 51 MB more with every history full.
- **That still describes a page whose TMs are all symbolic. It does not describe one with a symbolic and a binary TM,**
  which the flags box also allows: up to 14 times five's on a small example, and up to 115 MB more. On the examples, a
  person can already reach the same heap to within 0.6 MB with five runs, by choosing binary for the TM. Davey accepted
  this too, as measured, on 2026-12-25.
- **What the memory outside the histories is that comes with a binary or unary TM is to be found before the flags box
  ships,** in the PR that adds the box. No history budget reaches it, and more such TMs bring more of it:
  `map-fold.rxml` held 321.62 MB with three of them beside a symbolic one, 204.34 of it outside. It was found on
  2026-12-26: see [What is outside the histories](#what-is-outside-the-histories).
- If fewer histories are wanted, there are two places to look before the total. Neither was measured, and neither
  changes what lies outside the rings.
  - The charges: `rxmFrameBytes` and `clifFrameBytes` could charge a frame what it holds. By the figures above
    that alone would leave `rounds(2000)` at 1.11 and 1.12, and a larger charge shortens the full histories of
    those runs, today's too.
  - The split: `legBudget` could give each run less than an even share once there are more than five, which leaves
    today's histories as they are.
- `forgetParts` can stay in every draw.
