# One highlight for where a run is, in every interpreter — design

2026-12-23. Written against `main` at `99f56fc5` (#360). Prototyped in the page by the symbolic TM session.

## Intent and why

Davey, 2026-12-23: "the instruction highlight is wider than the name of the instruction like "pc9" and it looks messy".
Asked about a faint tint across the line with the strong colour on the name alone: "would we be able to make that
consistent across the other interpreters?"

Today the row that runs next is filled at 24% of `--accent` and outlined across the whole view. Every other row of the
construct being run (`.is-focus`) is filled green and underlined across the whole view, which is louder still. In
clif the green rows hide the one row that matters; in llvm every line of the current block has a green line under it.

## Goals

- G1. In the TM view's rules and program diagram, rxm, clif, llvm and asm, the row that runs next has a faint tint and no
  outline, and the strong colour covers only its name.
- G2. The running construct's other rows are marked on their names alone, by a green underline with no fill.
- G3. No mark is colour alone, but for one exception: a next row with no name has only the tint ("The marks" has why).
  The tint on an llvm instruction's lines other than its label supports the marked label and is not a mark of its own.
  Forced colours keep every mark on a name and every next row marked; only the tint is lost.
- G4. A marked name, and all the text in a marked box, meets 4.5:1 in every built-in palette, light and dark.
- G5. The words that describe the marks say what is now drawn.

**Not changed:** the λ view, which marks a piece of a term and not a row; the source editor's marks; the pinned
selection (`.is-linked`: its ground and dashed edge); the step chips, whose mark is already the size of a name; the
spoken "runs next" and "fires next"; following and scrolling.

## Approaches

The look of the row that runs next was settled by the prototype. The green marks had two candidates:

1. **On the name (picked by Davey, 2026-12-23).** A green underline under `pc22`, no fill. The blue row is the run's only
   full-width mark. It costs seeing the construct as a block.
2. **Fainter, full width.** A 7% fill and a 1 px line. The construct still reads as a block, but its stripes compete with
   the blue row in clif.

## The marks

A row's **name** is `pc9` in rxm, clif and asm, the state's name in the TM view's rules, the instruction's or runtime
part's name in the program diagram, and a block's label (`i5`, without its colon) in llvm.

| Row | Row's ground | Its name |
|---|---|---|
| runs next, with a name: rxm, clif, asm, the program diagram's current row, a symbolic machine's line with its state's name on it | 9% `--accent` in `--bg`, no outline | strong mark |
| llvm: every line of the instruction about to run, its `cont` and `trap` blocks too | the same 9% | strong mark on its `i<pc>` label only |
| runs next, with no name: a TM view rule, or a line of one, on a row apart from its state's name, an asm or clif instruction of no rxm one | the same 9% | none |
| the TM view's current state, on a row that does not run next | none | strong mark |
| another row of the running construct | none | green underline, bold, in the strong mark's text colour |
| the state diagram's current runtime box and current local node | none | strong mark over the whole box, without the 2 px |

- **Strong mark:** 26% `--accent` in `--bg` behind the name and 2 px round it, bold.
- **Its text** is 85% `--fg` and 15% `CanvasText`. With `--fg` alone, Material light, the default palette, reads 3.63:1
  on that ground; the mix reads 5.10:1, and every other built-in variant reads higher. Today's marked `pc` reads 3.74:1.
  An underlined name takes the same mix, pinned or not: on a pinned row's ground Material light reads 3.88:1 with `--fg`
  and 5.46:1 with the mix, and again every other variant reads higher.
- **Green underline:** 2 px solid `--tok-operator`, drawn with `text-decoration` as the source editor's is, so forced
  colours keep it. A row the run is at, next or current, takes the blue marks alone.

**A row that runs next and has no name has the tint alone.** That is a rule of the TM view on a row apart from its state's
name, and an asm or clif instruction that belongs to no rxm instruction, such as asm's first. Davey chose this on
2026-12-24, after trying the marks with a 3 px `--accent` bar, at a marked name's left and at the view's edge on such a
row, and with none. It is the exception to "no mark is colour alone" (G3): what else says it is the words a screen reader
reads, "runs next" or "fires next", and the outline round the whole row in forced colours.

**The state diagram's current runtime box and local node take the strong mark whole:** its ground, text and weight, and
no 2 px round it, since the box is the shape. They had a 3 px `--accent` bar and a 14% ground. Davey chose this on
2026-12-24, after trying it. Their borders and sizes do not change; one that is pinned too shows the strong mark's ground
in the pin's dashed border. A runtime box's count and overflow warning take the mark's text colour with it: on 26%,
`--fg-dim` reads under 4.5:1 in every palette, and `--warn` in half of them.

**In forced colours,** which drop grounds and shadows, the strong mark is a 1 px `Highlight` outline round the name, and
a next row with no name is outlined whole. The exception is an llvm instruction's lines other than its label, its `cont`
and `trap` blocks too: they have only the tint and lose it there, and its outlined label still says where the run is.
The state diagram's two boxes have a `Highlight` border instead, which leaves their outline to the keyboard's focus.

**A row both pinned and in the running construct now shows both marks.** The green fill used to hide the pin's ground.

## Words

The llvm listing's description (`LLVM_COPY.steps`) and the help page call the next label "outlined" and the construct's
lines "tinted". Both become wrong, so both change, and keep saying the same thing as each other.

## Constraints

- Colours come from the palette's tokens; no literal. No text moves: the marks take no room.
- The ground reaches 2 px left of the name, and so does the outline in forced colours (1 px wide, 1 px off), inside a
  cell that clips its text for the ellipsis. Make room with 2 px of padding on the cell and an equal negative margin,
  not `overflow-clip-margin`: Davey uses Firefox, and the layout must not depend on that property.
- The rxm view's pc column is as wide as the listing's longest pc plus a gap, and at least 5 characters; the asm view's
  offset column takes its longest offset plus a gap, and at least 6. So a name's ground never touches its neighbour. The
  program diagram's names are not covered by this.
- A name is one element, `.row-name`, in every view, so there is one set of rules.
- A symbolic machine's list (#362) puts a state's name and its first rule on one line, the name in a column of its own
  that clips (`.rule-part.rule-name`). The name is in `rowName`'s element inside the column, so the line takes the
  marks from the same rules. A line below a state's first has no name, and so no such element: an empty one would
  take away the row's outline in forced colours. The column has the cells' 2 px of padding and negative margin, at both
  sides, since a name can be as wide as it. On a rule's line in a narrow compact list, the name's part is as wide as its
  text where that fits, and at least five characters, so the 2 px at its end is its own: what follows the name starts
  2 px further right than it did, whether the name is marked or not.

## Left to the builder

The selectors, and where the comments that explain the old layering go. They must say why the new rules are as they are.
