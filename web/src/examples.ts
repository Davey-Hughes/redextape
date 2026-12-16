import arithmetic from './examples/arithmetic.rxt?raw'
import closure from './examples/closure.rxt?raw'
import countdown from './examples/countdown.rxt?raw'
import fact from './examples/fact.rxt?raw'
import fact12 from './examples/fact-12.rxt?raw'
import isEven from './examples/is-even.rxt?raw'
import mapFold from './examples/map-fold.rxt?raw'
import shapes from './examples/shapes.rxt?raw'
import sumTo from './examples/sum-to.rxt?raw'
import type { StoredProgram } from './program-store'
import type { Leg } from './protocol'

/**
 * THE EXAMPLES — Plan 7 part 6a spec §4.1: the programs `examples ▾` offers, in its order, and what each one's legs
 * do when it is picked.
 *
 * **EACH TEXT IS A FILE, IMPORTED WITH `?raw` AS `colour.ts` IMPORTS ITS QUERIES**, so a missing file fails the build
 * rather than the menu. Each is written as `redextape fmt` leaves it.
 *
 * **A PICK KEEPS THE PROGRAM'S ENCODING, SO THE OUTCOMES ARE DECLARED UNDER EVERY ENCODING** (spec §4.5's note of
 * 2026-11-30), and each description is one line true under all of them. Only the TM leg takes an encoding, so only its
 * outcome can differ. `examples.test.ts` in the browser tier holds every outcome and value declared here.
 */

/**
 * How a leg's run, taken on by `⏭`, comes out: at its end; still going, for a λ run that has not reached its normal
 * form by `examples.test.ts`'s step; or not at all, because the leg declined the program.
 */
export type Outcome = 'ended' | 'unfinished' | 'declined'

/** What `encodings()` lists, held equal by the browser `examples.test.ts`; written out so node tests need no wasm. */
export const EXAMPLE_ENCODINGS = ['unary', 'binary'] as const
export type ExampleEncoding = (typeof EXAMPLE_ENCODINGS)[number]

/** Each leg's outcome, under one encoding. */
export type Outcomes = Readonly<Record<Leg, Outcome>>

export type Example = {
  /** The file's name without `.rxt`, and the menu item's `data-example`. */
  readonly id: string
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
 * first: the TM view's encoding choices follow that order, and only the default is this one.
 */
export const DEFAULT_ENCODING: ExampleEncoding = 'binary'

/** Every leg ends, the same under every encoding. */
const EVERY_LEG_ENDS: Outcomes = { lambda: 'ended', rxm: 'ended', tm: 'ended', clif: 'ended', asm: 'ended' }
const underEveryEncoding = (outcomes: Outcomes): Readonly<Record<ExampleEncoding, Outcomes>> => ({
  unary: outcomes,
  binary: outcomes,
})

const SUM_TO: Example = {
  id: 'sum-to',
  title: 'sum_to(5)',
  description: 'a while loop adding 5 down to 1; every leg ends at 15',
  text: sumTo,
  value: '15',
  outcomes: underEveryEncoding(EVERY_LEG_ENDS),
}

export const EXAMPLES: readonly Example[] = [
  {
    id: 'arithmetic',
    title: 'let x = 40; x + 2',
    description: 'a binding and a sum; every leg ends at 42',
    text: arithmetic,
    value: '42',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'closure',
    title: 'a closure',
    description: 'a function that captures n; every leg ends at 42',
    text: closure,
    value: '42',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'is-even',
    title: 'is_even(6)',
    description: 'two functions calling each other; every leg ends at true',
    text: isEven,
    value: 'true',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'fact',
    title: 'fact(4)',
    description: 'recursion; every leg ends at 24',
    text: fact,
    value: '24',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'fact-12',
    title: 'fact(12)',
    description: 'a value too wide for unary: rxm, clif and asm end, the TM under binary only, λ keeps reducing',
    text: fact12,
    value: '479001600',
    outcomes: {
      unary: { lambda: 'unfinished', rxm: 'ended', tm: 'declined', clif: 'ended', asm: 'ended' },
      binary: { lambda: 'unfinished', rxm: 'ended', tm: 'ended', clif: 'ended', asm: 'ended' },
    },
  },
  {
    id: 'map-fold',
    title: 'map and fold',
    description: 'library methods chained over a list, each given a function; every leg ends at 9',
    text: mapFold,
    value: '9',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'shapes',
    title: 'match on an enum',
    description: 'matches on an enum and sums the areas; every leg ends at 19',
    text: shapes,
    value: '19',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  {
    id: 'countdown',
    title: 'countdown(4)',
    description: 'a for loop that builds a list; every leg ends, and the λ, TM, rxm, clif and asm views mark the list',
    text: countdown,
    value: '[4, 3, 2, 1]',
    outcomes: underEveryEncoding(EVERY_LEG_ENDS),
  },
  SUM_TO,
]

/** The example a first visit opens on (spec row 3): every one of its legs ends, under every encoding. */
export const FIRST_LOAD: Example = SUM_TO

/**
 * The program a pick of `example` puts in place of `now` (spec §4.5 and its note of 2026-11-30): the example's text
 * **UNDER `now`'S ENCODING**, the user's choice, which a pick has no reason to change; at auto, since a width pinned
 * for one program can overflow another's TM and the outcomes hold at auto (the TM width design, decision 7); and as
 * built for x86-64, the clif listing and the asm view's target and listing the outcomes were measured on.
 */
export const pickedProgram = (example: Example, now: StoredProgram): StoredProgram => ({
  text: example.text,
  encoding: now.encoding,
  width: null,
  listing: 'as-built',
  asmTarget: 'x86-64',
  asmListing: 'as-built',
})
