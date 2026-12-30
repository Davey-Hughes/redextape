import type { EagerLeg, Leg, StepperLeg } from './protocol'

/**
 * THE LEG VOCABULARY — each leg's name as a user reads it, the order the app lists legs in, a table with an
 * entry per leg, and the end of a `switch` over one.
 *
 * **IT EXISTS FOR ONE CLASS OF BUG: A BRANCH THAT READS "NOT λ" AS "TM".** A site that asks one question —
 * `leg === 'lambda' ? … : …` — and puts TM in the else is correct for exactly as long as there are two legs,
 * and cannot say so: given a third leg, it hands it TM's name, TM's request or TM's pane class, with `tsc`
 * green. Part 5's spec §2.3 says an inventory of such branches is not a gate, and its amendment 8 found more
 * than §2.3 counted.
 *
 * **SO THE COMPILER IS THE GATE, AND THIS MODULE IS WHAT IT READS.** A branch on the leg is a `switch` with
 * one arm per leg. One that returns a value is exhaustive already, since a missing arm is TS2366 under
 * `strict`; one that only acts, or that may answer `undefined`, ends in `default: unhandled(leg)`. A per-leg
 * table is a `Record<Leg, …>`, or is built by `perLeg` when every leg's entry follows one rule, and a list of
 * the legs is `LEGS`. Adding a member to `Leg` then makes `tsc` name every site that has not decided what the
 * new leg does, which is the inventory derived rather than trusted.
 */

/**
 * Each leg's name as a user reads it: a view's title and its title's menu (`λ`), the readout's rows and segments, and the notice naming each leg a link's open could not take to its step (`share-positions.ts`).
 *
 * **READ HERE BY EVERY SITE THAT HOLDS A `Leg` AND SAYS IT**, rather than each spelling `leg === 'lambda' ?
 * 'λ' : 'TM'` for itself, which would name a third leg `TM` at every one of them.
 *
 * **AN ANNOTATION, NOT `as const satisfies`**, the form `editor-prefs.ts`'s `KEYMAP_LABEL` takes. Either makes
 * a leg with no name a type error here; `satisfies` would also make it one at every lookup by a `Leg`, since
 * the literal type it keeps has no key for the new leg, so one missing entry would be reported once per site
 * that only reads it.
 */
export const LEG_NAME: Readonly<Record<Leg, string>> = {
  lambda: 'λ',
  rxm: 'rxm',
  tm: 'TM',
  clif: 'clif',
  asm: 'asm',
  llvm: 'llvm',
}

/**
 * Every leg, in the order the app lists them: the linked legs (`linked-legs.ts`) and the readout's segments
 * (`readout.ts`'s `programSegments`). A view's menus are in `panes.ts`'s `MENU_ORDER`.
 *
 * **READ OFF `LEG_NAME`'s KEYS RATHER THAN WRITTEN OUT**, the idiom `editor-prefs.ts`'s `KEYMAP_MODES` already
 * takes. A written list only says that each entry is a leg — `['lambda'] satisfies readonly Leg[]` typechecks —
 * so a leg left out of it would be offered by no menu and given no segment, silently. `LEG_NAME`'s type
 * makes a missing key an error and its literal's excess-property check refuses an extra one, so its keys are
 * exactly `Leg`, which is what the cast restates: `Object.keys` answers `string[]` for every object, because a
 * value may carry keys its type does not name, and this one is a literal that cannot. The order is
 * `LEG_NAME`'s, since an object's string keys enumerate in insertion order.
 */
export const LEGS: readonly Leg[] = Object.keys(LEG_NAME) as Leg[]

/** Each `StepperLeg`, as keys. **A `Record`**, so a leg added to that union is a type error here until it is listed. */
const STEPPER_LEGS: Readonly<Record<StepperLeg, true>> = { clif: true, asm: true, llvm: true }

/** Whether `leg` steps by a stepper of its own, built from a run's rxm program after its `result` (`StepperLeg`). */
export const isStepperLeg = (leg: Leg): leg is StepperLeg => Object.hasOwn(STEPPER_LEGS, leg)

/**
 * `LEGS` without the stepper legs, in `LEGS`' order: the legs a compile records at once (`protocol.ts`'s `EagerLeg`).
 * **THE STEPPER LEGS ARE LAST IN `LEGS`**, so a walk over these is a walk over `LEGS` that stops before them.
 */
export const EAGER_LEGS: readonly EagerLeg[] = LEGS.filter((leg): leg is EagerLeg => !isStepperLeg(leg))

/**
 * A table with one entry per leg, each entry `value(leg)`.
 *
 * **FOR A TABLE WHOSE ENTRIES FOLLOW ONE RULE**, such as a flag every leg starts without: there a new leg has
 * nothing to decide, so a literal that made `tsc` ask anyway would be noise in exactly the list this module
 * exists to keep meaningful. A table whose entries differ by leg is a `Record<Leg, …>` literal instead, where
 * a missing leg is a type error at the table.
 */
export function perLeg<T>(value: (leg: Leg) => T): Record<Leg, T> {
  return Object.fromEntries(LEGS.map((leg) => [leg, value(leg)])) as Record<Leg, T>
}

/**
 * `perLeg` for a table whose entry type differs by leg, `M`, such as `protocol.ts`'s `ResultLegs`. **`value` IS GENERIC
 * IN THE LEG**, so a body that answers one leg's entry for another is a type error at the call. The cast claims `M[K]`
 * at each `K` that `LEGS` lists, not `M`, which may have keys `LEGS` lacks or be a union whose members `value` mixes.
 */
export function mapLegs<M extends { [K in Leg]: unknown }>(
  value: <K extends Leg>(leg: K) => M[K],
): { [K in Leg]: M[K] } {
  return Object.fromEntries(LEGS.map((leg) => [leg, value(leg)])) as { [K in Leg]: M[K] }
}

/**
 * The end of a statement `switch` over a union: `default: unhandled(value)`.
 *
 * **ITS WHOLE JOB IS DONE BY `tsc`.** Once every member has an arm, the value that reaches `default` has type
 * `never`, which is the only type this accepts; a member with no arm reaches it with its own type, and the call
 * is a type error at the `switch` that forgot it. A `switch` that returns a value needs none of this — unless
 * `undefined` is one of the values, since TS2366 polices only a function whose return type excludes it, and a
 * missing arm would then answer `undefined` with `tsc` green — so such a `switch` ends in `unhandled` too.
 *
 * **IT DOES NOTHING WHEN CALLED, AND IT DOES NOT THROW.** The types say no value gets here. If one did — a
 * reply from a worker the page did not expect — the `switch` it ends would do nothing for that value without
 * this either, and several of them sit in handlers where a throw would abandon the rest of the reply.
 */
export function unhandled(_value: never): void {}
