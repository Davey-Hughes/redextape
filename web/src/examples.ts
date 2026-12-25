import arithmetic from './examples/arithmetic.rxt?raw'
import boxSpanC from './examples/box-span.rxc?raw'
import boxSpan from './examples/box-span.rxt?raw'
import closure from './examples/closure.rxt?raw'
import countPassingMl from './examples/count-passing.rxml?raw'
import countPassing from './examples/count-passing.rxt?raw'
import countdownC from './examples/countdown.rxc?raw'
import countdownMl from './examples/countdown.rxml?raw'
import countdown from './examples/countdown.rxt?raw'
import factC from './examples/fact.rxc?raw'
import factMl from './examples/fact.rxml?raw'
import fact from './examples/fact.rxt?raw'
import fact12 from './examples/fact-12.rxt?raw'
import firstBigMl from './examples/first-big.rxml?raw'
import firstBig from './examples/first-big.rxt?raw'
import isEvenC from './examples/is-even.rxc?raw'
import isEvenMl from './examples/is-even.rxml?raw'
import isEven from './examples/is-even.rxt?raw'
import mapFoldC from './examples/map-fold.rxc?raw'
import mapFoldMl from './examples/map-fold.rxml?raw'
import mapFold from './examples/map-fold.rxt?raw'
import parseDigitsC from './examples/parse-digits.rxc?raw'
import parseDigits from './examples/parse-digits.rxt?raw'
import rectMoveMl from './examples/rect-move.rxml?raw'
import rectMove from './examples/rect-move.rxt?raw'
import runLengthsMl from './examples/run-lengths.rxml?raw'
import runLengths from './examples/run-lengths.rxt?raw'
import shapesC from './examples/shapes.rxc?raw'
import shapesMl from './examples/shapes.rxml?raw'
import shapes from './examples/shapes.rxt?raw'
import signedC from './examples/signed.rxc?raw'
import signedMl from './examples/signed.rxml?raw'
import signed from './examples/signed.rxt?raw'
import sumToC from './examples/sum-to.rxc?raw'
import sumToMl from './examples/sum-to.rxml?raw'
import sumTo from './examples/sum-to.rxt?raw'
import type { LanguageId } from './lsp-protocol'
import type { StoredProgram } from './program-store'
import type { Leg } from './protocol'

/**
 * THE EXAMPLES — Plan 7 part 6a spec §4.1: the programs `examples ▾` offers, in its order, and what each one's legs
 * do when it is picked.
 *
 * **EACH TEXT IS A FILE, IMPORTED WITH `?raw` AS `colour.ts` IMPORTS ITS QUERIES**, so a missing file fails the build
 * rather than the menu. Each `.rxt` is written as `redextape fmt` leaves it.
 *
 * **A PICK KEEPS THE PROGRAM'S ENCODING, SO THE OUTCOMES ARE DECLARED UNDER EVERY ENCODING** (spec §4.5's note of
 * 2026-11-30), and each description is one line true under all of them. Only the TM leg takes an encoding, so only its
 * outcome can differ. `examples.test.ts` in the browser tier holds every outcome and value declared here.
 */

/**
 * How a leg's run, taken on by `⏭`, comes out: at its end; still going, for a λ run that has not reached its normal
 * form by `examples.test.ts`'s step; stopped at a cap, which offers `continue`; or not at all, because the leg
 * declined the program.
 */
export type Outcome = 'ended' | 'unfinished' | 'capped' | 'declined'

/** What `encodings()` lists, held equal by the browser `examples.test.ts`; written out so node tests need no wasm. */
export const EXAMPLE_ENCODINGS = ['unary', 'binary', 'symbolic'] as const
export type ExampleEncoding = (typeof EXAMPLE_ENCODINGS)[number]

/** Each leg's outcome, under one encoding. */
export type Outcomes = Readonly<Record<Leg, Outcome>>

export type Example = {
  /**
   * The file's name without its extension, and the menu item's `data-example`: the task, so the same one in each
   * language that has it.
   */
  readonly id: string
  readonly language: LanguageId
  readonly title: string
  /** One line under the title: what it shows and how its legs end or which runs on, true under every encoding. */
  readonly description: string
  readonly text: string
  /** The value every leg that ends agrees on, as the readout prints it. */
  readonly value: string
  /** How each leg comes out under each encoding: the TM's may differ, since it is the one leg that takes one. */
  readonly outcomes: Readonly<Record<ExampleEncoding, Outcomes>>
}

/**
 * The encoding a first visit opens under, and a refused stored program falls back to: there is no choice of the
 * user's yet to keep. **NOT THE FIRST OF `encodings()`**, which lists them in the order Rust declares them, `unary`
 * first: the TM view's encoding choices follow that order, and only the default is symbolic. Core's `VIEW_ENCODING` is
 * the same.
 */
export const DEFAULT_ENCODING: ExampleEncoding = 'symbolic'

/** Every leg ends, the same under every encoding. */
const EVERY_LEG_ENDS: Outcomes = { lambda: 'ended', rxm: 'ended', tm: 'ended', clif: 'ended', asm: 'ended' }
const underEveryEncoding = (outcomes: Outcomes): Readonly<Record<ExampleEncoding, Outcomes>> => ({
  unary: outcomes,
  binary: outcomes,
  symbolic: outcomes,
})

const SUM_TO: Example = {
  id: 'sum-to',
  language: 'redextape',
  title: 'sum_to(5)',
  description: 'a while loop adding 5 down to 1; every leg ends at 15',
  text: sumTo,
  value: '15',
  outcomes: underEveryEncoding(EVERY_LEG_ENDS),
}

export const EXAMPLES: readonly Example[] = [
  {
    id: 'arithmetic',
    language: 'redextape',
    title: 'let x: Nat = 40; x + 2',
    description: 'a binding and a sum; every leg ends at 42',
    text: arithmetic,
    value: '42',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'signed',
    language: 'redextape',
    title: 'signed deltas',
    description: 'subtraction crossing zero and negative numbers; every leg ends at -5',
    text: signed,
    value: '-5',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'closure',
    language: 'redextape',
    title: 'a closure',
    description: 'a function that captures n; every leg ends at 42',
    text: closure,
    value: '42',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'is-even',
    language: 'redextape',
    title: 'is_even(6)',
    description: 'two functions calling each other; every leg ends at true',
    text: isEven,
    value: 'true',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'fact',
    language: 'redextape',
    title: 'fact(4)',
    description: 'recursion; every leg ends at 24',
    text: fact,
    value: '24',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'fact-12',
    language: 'redextape',
    title: 'fact(12)',
    description: 'a value too wide for unary: rxm, clif and asm end, the TM under all but unary, λ keeps reducing',
    text: fact12,
    value: '479001600',
    outcomes: {
      unary: { lambda: 'unfinished', rxm: 'ended', tm: 'declined', clif: 'ended', asm: 'ended' },
      binary: { lambda: 'unfinished', rxm: 'ended', tm: 'ended', clif: 'ended', asm: 'ended' },
      symbolic: { lambda: 'unfinished', rxm: 'ended', tm: 'ended', clif: 'ended', asm: 'ended' },
    },
  },
  {
    id: 'map-fold',
    language: 'redextape',
    title: 'map and fold',
    description: 'library methods chained over a list, each given a function; every leg ends at 9',
    text: mapFold,
    value: '9',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'shapes',
    language: 'redextape',
    title: 'match on an enum',
    description: 'matches on an enum and sums the areas; every leg ends at 19',
    text: shapes,
    value: '19',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'countdown',
    language: 'redextape',
    title: 'countdown(4)',
    description: 'a for loop that builds a list; every leg ends, and the λ, TM, rxm, clif and asm views mark the list',
    text: countdown,
    value: '[4, 3, 2, 1]',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'run-lengths',
    language: 'redextape',
    title: 'run lengths',
    description: 'a match on the recursive result counts each run of equal numbers; every leg ends with three runs',
    text: runLengths,
    value: '[(7, 3), (2, 1), (5, 2)]',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'count-passing',
    language: 'redextape',
    title: 'filter and count',
    description: 'library methods given a named closure, keeping the scores of 5 or more; every leg ends at 2',
    text: countPassing,
    value: '2',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'parse-digits',
    language: 'redextape',
    title: 'parse("42") == 42',
    description: 'a string of digits read as a number: rxm, the TM, clif and asm end at true, λ keeps reducing',
    text: parseDigits,
    value: 'true',
    outcomes: underEveryEncoding({ lambda: 'unfinished', rxm: 'ended', tm: 'ended', clif: 'ended', asm: 'ended' }),
  },
  {
    id: 'rect-move',
    language: 'redextape',
    title: 'move a rectangle',
    description: 'a struct copied with one field changed, then read and compared; every leg ends at ([2, 4], true)',
    text: rectMove,
    value: '([2, 4], true)',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'first-big',
    language: 'redextape',
    title: 'the first big one',
    description: 'a match on the list, find and an option chained to a default; every leg ends at 15',
    text: firstBig,
    value: '15',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'box-span',
    language: 'redextape',
    title: 'box span',
    description: 'the distance between the smallest and largest x of three points; every leg ends at 7',
    text: boxSpan,
    value: '7',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  SUM_TO,
]

/**
 * The example a first visit opens on (spec row 3): every one of its legs ends, under every encoding. **IT STAYS THE
 * DECLARATION AFTER `EXAMPLES`**: core's `web_examples` test reads this file as text, and takes that list to end here.
 */
export const FIRST_LOAD: Example = SUM_TO

/** An rxC or rxML example of the task `id`. */
const inLanguage =
  (language: LanguageId) =>
  (
    id: string,
    title: string,
    description: string,
    text: string,
    value: string,
    outcomes: Outcomes | Readonly<Record<ExampleEncoding, Outcomes>> = EVERY_LEG_ENDS,
  ): Example => ({
    id,
    language,
    title,
    description,
    text,
    value,
    outcomes: 'unary' in outcomes ? outcomes : underEveryEncoding(outcomes),
  })

const c = inLanguage('redextape_c')
/** The rxC examples: tasks redextape has too, in its order. */
export const C_EXAMPLES: readonly Example[] = [
  c('signed', 'signed deltas', 'subtraction crossing zero and negative numbers; every leg ends at -5', signedC, '-5'),
  c('is-even', 'is_even(6)', 'a while loop with an early return; every leg ends at true', isEvenC, 'true'),
  c('fact', 'fact(4)', 'a for loop multiplying a running product; every leg ends at 24', factC, '24'),
  c('map-fold', 'map and fold', 'one loop that does the work of both; every leg ends at 9', mapFoldC, '9'),
  c(
    'shapes',
    'switch on an enum',
    'sums the areas of a square and a rectangle, each a struct; every leg ends at 19',
    shapesC,
    '19',
  ),
  c(
    'countdown',
    'countdown(4)',
    'a for loop that builds a list; every leg ends at {4, 3, 2, 1}',
    countdownC,
    '{4, 3, 2, 1}',
  ),
  c(
    'parse-digits',
    'parse("42") == 42',
    'a do loop reads a string of digits as a number: rxm, clif and asm end at true, the TM under all but unary, λ keeps reducing',
    parseDigitsC,
    'true',
    {
      unary: { ...EVERY_LEG_ENDS, lambda: 'unfinished', tm: 'declined' },
      binary: { ...EVERY_LEG_ENDS, lambda: 'unfinished' },
      symbolic: { ...EVERY_LEG_ENDS, lambda: 'unfinished' },
    },
  ),
  c(
    'box-span',
    'box span',
    'a typedef names a struct of points, and min and max find their width; every leg ends at 7',
    boxSpanC,
    '7',
  ),
  c('sum-to', 'sum_to(5)', 'a for loop adding 1 up to 5; every leg ends at 15', sumToC, '15'),
]

const ml = inLanguage('redextape_ml')
/** The rxML examples, as `C_EXAMPLES`. */
export const ML_EXAMPLES: readonly Example[] = [
  ml(
    'signed',
    'signed deltas',
    'subtraction crossing zero and negative arguments; every leg ends at -5',
    signedMl,
    '-5',
  ),
  ml(
    'is-even',
    'is_even 6',
    'two functions calling each other, by pattern matching; every leg ends at true',
    isEvenMl,
    'true',
  ),
  ml('fact', 'fact 4', 'recursion; every leg ends at 24', factMl, '24'),
  ml(
    'map-fold',
    'map and fold',
    'functions passed to functions, one argument at a time; every leg ends at 9, the TM under symbolic only',
    mapFoldMl,
    '9',
    {
      unary: { ...EVERY_LEG_ENDS, tm: 'capped' },
      binary: { ...EVERY_LEG_ENDS, tm: 'capped' },
      symbolic: EVERY_LEG_ENDS,
    },
  ),
  ml(
    'shapes',
    'match on a type',
    'a type with two constructors, told apart by match; every leg ends at 19',
    shapesMl,
    '19',
  ),
  ml(
    'countdown',
    'countdown 4',
    'recursion that builds a list; every leg ends at [4; 3; 2; 1]',
    countdownMl,
    '[4; 3; 2; 1]',
  ),
  ml(
    'run-lengths',
    'run lengths',
    'a match on the recursive result counts each run of equal numbers; every leg ends with three runs',
    runLengthsMl,
    '[(7, 3); (2, 1); (5, 2)]',
  ),
  ml(
    'count-passing',
    'filter and count',
    'List functions given a named function, keeping the scores of 5 or more; every leg ends at 2',
    countPassingMl,
    '2',
  ),
  ml(
    'rect-move',
    'move a rectangle',
    'a record copied with one field changed, then read and compared; every leg ends at ([2; 4], true)',
    rectMoveMl,
    '([2; 4], true)',
  ),
  ml(
    'first-big',
    'the first big one',
    'an as pattern, List.find_opt and Option functions joined by pipes; every leg ends at 15',
    firstBigMl,
    '15',
  ),
  ml('sum-to', 'sum_to 0 5', 'recursion carrying the total along; every leg ends at 15', sumToMl, '15'),
]

/** `examples ▾`'s lists, one a language, in `LANGUAGE_IDS`' order, each with a line on how its examples are written. */
export const EXAMPLE_GROUPS: readonly {
  readonly language: LanguageId
  readonly about: string
  readonly examples: readonly Example[]
}[] = [
  { language: 'redextape', about: 'this project’s own language: closures, methods and enums', examples: EXAMPLES },
  { language: 'redextape_c', about: 'in the style of C: loops, and variables that change', examples: C_EXAMPLES },
  {
    language: 'redextape_ml',
    about: 'in the style of OCaml: recursion, pattern matching, and functions as values',
    examples: ML_EXAMPLES,
  },
]

/**
 * The program a pick of `example` puts in place of `now` (spec §4.5 and its note of 2026-11-30): the example's text, in
 * its language, **UNDER `now`'S ENCODING**, the user's choice, which a pick has no reason to change; curried, the mode
 * the outcomes hold in; at auto, since a width pinned for one program can overflow another's TM and the outcomes hold
 * at auto (the TM width design, decision 7); and as built for x86-64, the clif listing and the asm view's target and
 * listing the outcomes were measured on.
 */
export const pickedProgram = (example: Example, now: StoredProgram): StoredProgram => ({
  text: example.text,
  language: example.language,
  currying: 'curried',
  encoding: now.encoding,
  width: null,
  listing: 'as-built',
  asmTarget: 'x86-64',
  asmListing: 'as-built',
})
