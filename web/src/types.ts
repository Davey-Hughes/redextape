// The wasm boundary's wire shapes, as TypeScript — a barrel, not a file of declarations.
//
// THE GENERATED SHAPES ARE RE-EXPORTED, from `../bindings/`, which `pnpm run build:bindings` writes
// from each type's Rust declaration; the directory is gitignored, so there is no committed copy to go
// stale. `crates/redextape-wasm/tests/browser.rs` is what measures each of `pkg/`'s generated shapes
// against a real browser and pins it — not this file, which declares none of them. The CLIF shapes,
// which cross `pkg-clif/`'s boundary instead, are not among them, nor the machine code shapes, which cross
// the two machine code packages' (`tests/node/mc-package.test.ts`), nor the LLVM IR shapes, which cross
// `pkg-llvm/`'s (`tests/node/llvm-package.test.ts`).
//
// TWO FACTS ABOUT HOW THE BOUNDARY ENCODES THINGS LIVE HERE, because they are facts about the
// boundary as a whole rather than about any one type, and moving them into one generated type's Rust
// doc would strand them there. Both look like bugs and are not. `total_steps` is snake_case because
// serde does not rename. A fieldless enum variant crosses as the bare variant NAME, and a struct
// variant as a one-key object — so `Decoded` is a union of three strings and two objects rather than
// a discriminated union with a `kind` field.
//
// WHAT IS DECLARED BELOW IS WHAT HAS NO RUST DECLARATION TO GENERATE FROM. `Classified`
// is a structural alias over two generated types, with no derive site to attach a `#[derive(TS)]` to; since
// a λ frame's spans cross as bytes, only the tests that build a frame use it, to write them (`span-bytes.ts`).
// `TOKEN_CLASSES` is a runtime array, which a generated *type* cannot supply; the pin below it is what
// holds the two together. `ownerNode`, `decodedText` and `assertTokenClasses` are consumers, not
// shapes.
//
// `LinkIndexWire` IS A WIRE TYPE THIS FILE DOES NOT COVER, and it is hand-written and unwatched — it is
// declared in `link.ts`, `lib.rs`'s `link_index_to_js` assembles its columns by hand at the boundary rather
// than serializing a struct, and the worker adds the owner columns. Generation cannot reach it. It is named
// here so this header is not read as claiming the whole boundary is generated.

import type { Decoded } from '../bindings/Decoded'
import type { Owner } from '../bindings/Owner'
import type { Span } from '../bindings/Span'
import type { TokenClass } from '../bindings/TokenClass'

export type { CellRuleView } from '../bindings/CellRuleView'
export type { ClifAt } from '../bindings/ClifAt'
export type { ClifFunction } from '../bindings/ClifFunction'
export type { ClifListing } from '../bindings/ClifListing'
export type { ClifRow } from '../bindings/ClifRow'
export type { ClifRowKind } from '../bindings/ClifRowKind'
export type { ClifState } from '../bindings/ClifState'
export type { ClifStatus } from '../bindings/ClifStatus'
export type { ClifValue } from '../bindings/ClifValue'
export type { ClifWindow } from '../bindings/ClifWindow'
export type { Cut } from '../bindings/Cut'
export type { Diagnostic } from '../bindings/Diagnostic'
export type { LambdaState } from '../bindings/LambdaState'
export type { LambdaStatus } from '../bindings/LambdaStatus'
export type { LlvmFunction } from '../bindings/LlvmFunction'
export type { LlvmLine } from '../bindings/LlvmLine'
export type { LlvmListing } from '../bindings/LlvmListing'
export type { LlvmProgram } from '../bindings/LlvmProgram'
export type { LlvmSetup } from '../bindings/LlvmSetup'
export type { LlvmSlot } from '../bindings/LlvmSlot'
export type { LlvmState } from '../bindings/LlvmState'
export type { LlvmStatus } from '../bindings/LlvmStatus'
export type { LlvmWindow } from '../bindings/LlvmWindow'
export type { McListing } from '../bindings/McListing'
export type { McRow } from '../bindings/McRow'
export type { McTarget } from '../bindings/McTarget'
export type { Move } from '../bindings/Move'
export type { ResultCells } from '../bindings/ResultCells'
export type { RuleView } from '../bindings/RuleView'
export type { RunStatus } from '../bindings/RunStatus'
export type { RxmBox } from '../bindings/RxmBox'
export type { RxmCallFrame } from '../bindings/RxmCallFrame'
export type { RxmCap } from '../bindings/RxmCap'
export type { RxmCell } from '../bindings/RxmCell'
export type { RxmProgram } from '../bindings/RxmProgram'
export type { RxmState } from '../bindings/RxmState'
export type { RxmStatus } from '../bindings/RxmStatus'
export type { RxmWindow } from '../bindings/RxmWindow'
export type { RxmWord } from '../bindings/RxmWord'
export type { Severity } from '../bindings/Severity'
export type { StateView } from '../bindings/StateView'
export type { SymbolicRuleView } from '../bindings/SymbolicRuleView'
export type { SymbolicTape } from '../bindings/SymbolicTape'
export type { SymbolicTapeKind } from '../bindings/SymbolicTapeKind'
export type { TapeRun } from '../bindings/TapeRun'
export type { TmProgram } from '../bindings/TmProgram'
export type { TmState } from '../bindings/TmState'
export type { TmStatus } from '../bindings/TmStatus'
export type { WordTag } from '../bindings/WordTag'
export type { Decoded, Owner, Span, TokenClass }

/**
 * Every `TokenClass` variant, in the Rust enum's declaration order.
 *
 * THE UNION DOES NOT DERIVE FROM THIS ARRAY. `TokenClass` is generated from the Rust enum (`../bindings/TokenClass`),
 * and this array is an independent runtime value: a generated *type* cannot supply an array. A λ frame's spans
 * cross as bytes, and `spans.ts`'s `decorationRanges` reads a span's class as an index into it. Written as a
 * standalone array with a separately-sourced union beside it, the two drift the moment a variant is added on the
 * Rust side and not here — which is exactly the shape the pin below exists to close, since neither derives from
 * the other.
 *
 * THE PIN BELOW FIRES AT `pnpm typecheck` AND AT CI'S `web` JOB, in both directions: a name this array
 * is missing, and a name this array has that the union does not. See the pin's own comment for the
 * error each direction produces. IT DOES NOT RELIABLY FIRE AT THE PRE-COMMIT HOOK: `web-typecheck` is
 * scoped `files: ^web/.*\.(ts|tsx)$`, so a commit that adds a variant on the Rust side and touches no
 * `.ts`/`.tsx` file — the exact drift this pin exists to catch — never runs that hook locally; CI's
 * `web` job still catches it once the commit is pushed.
 *
 * THE PIN IS EARLIER THAN `assertTokenClasses` BELOW, NOT STRONGER, AND NEITHER SUBSUMES THE OTHER.
 * The pin compares this array against `../bindings/TokenClass.ts`, a FILE ON DISK — a tree where
 * `build:bindings` has not been re-run since a Rust edit satisfies the pin while still being wrong.
 * `assertTokenClasses` compares this array against the LOADED WASM MODULE at startup, via
 * `tokenClasses()`, and is the only one of the two that can see that class of staleness. THE PIN IS
 * ALSO SET-BASED AND BLIND TO ORDER: `Missing`/`Extra` below are `Exclude<...>` over the two SETS of
 * names, so swapping two entries in this array still typechecks — see `assertTokenClasses`'s own
 * comment for the check that does see a reorder, and why that matters. Keep both; each catches a
 * disagreement the other cannot.
 */
export const TOKEN_CLASSES = [
  'Ident',
  'Nat',
  'Bool',
  'Keyword',
  'Operator',
  'Punct',
  'Comment',
  'Binder',
  'Mnemonic',
  'Register',
  'Label',
  'StateName',
  'TapeSymbol',
  'Move',
  'Str',
] as const

// Pins `TOKEN_CLASSES` to the generated `TokenClass` union in both directions (see the doc comment
// above `TOKEN_CLASSES`). `Missing` is non-empty when the array lacks a name the union has; `Extra` is
// non-empty when the array has a name the union does not. `Assert` only accepts `never`, so either
// one being non-empty fails `pnpm typecheck` and names the offending member in the error.
type Missing = Exclude<TokenClass, (typeof TOKEN_CLASSES)[number]>
type Extra = Exclude<(typeof TOKEN_CLASSES)[number], TokenClass>
type Assert<T extends never> = T
type _NoneMissing = Assert<Missing>
type _NoneExtra = Assert<Extra>

export type Classified = [Span, TokenClass][]

/** The `NodeId` under either claim, or `null`. A consumer that renders the two claims differently must match on the variant instead of calling this. */
export function ownerNode(o: Owner): number | null {
  if (o === 'None') return null
  return 'Exact' in o ? o.Exact : o.Within
}

/**
 * A decoded answer as one line of display text.
 *
 * `Undecodable` AND `Fault` ARE ANSWERS, not empty states: a value too large or nested too deep to decode, or one
 * whose named types nest too deep or cost too much to expand, is a fact about this program a blank field would hide.
 *
 * `TooLargeToPrint` IS A THIRD ANSWER, AND IT IS NOT `Undecodable`. The decode SUCCEEDED; what failed
 * is rendering it. A decoded value is an `Rc` DAG whose PRINTED size is its LOGICAL size, so an
 * ordinary `tails`-shaped result is small in memory and astronomically large as text — the Rust side
 * refuses past `MAX_PRINT_NODES` rather than walking it. Saying it could not be decoded would hide that
 * there is a value.
 *
 * **THE ORDER OF THE STRING CHECKS IS LOAD-BEARING.** Every bare-string variant must be tested before
 * the `'Value' in d` line: `in` throws a `TypeError` on a string primitive, so an unhandled string
 * variant crashes this function rather than falling through to the `Fault` arm.
 */
export function decodedText(d: Decoded): string {
  if (d === 'Unfinished') return 'not finished'
  if (d === 'Undecodable') return 'value or its type too large or too deep to decode'
  if (d === 'TooLargeToPrint') return 'value too large to print'
  if ('Value' in d) return d.Value.text
  return `fault: ${d.Fault.message}`
}

/**
 * Fail loudly if the hand-written `TOKEN_CLASSES` has drifted from the Rust enum.
 *
 * AT STARTUP, NOT IN A TEST ONLY. A test can be skipped, a CI job can be scoped out, and the failure
 * this guards is silent mis-colouring rather than a crash. Called once from `main.ts` after `init()`.
 *
 * THIS IS THE CHECK THAT CATCHES A REORDER, NOT THE PIN ABOVE. It joins both arrays into strings and
 * compares them (`ours !== theirs`, below), so it is sensitive to ORDER — unlike the compile-time pin
 * above `TOKEN_CLASSES`, which is set-based (`Exclude<...>`) and typechecks clean if two names swap
 * places. **A REORDER WOULD MIS-COLOUR λ TEXT SILENTLY**: a λ frame's spans carry their classes as
 * indices into this array (`spans.ts`'s `decorationRanges`).
 */
export function assertTokenClasses(fromWasm: string[]): void {
  const ours = TOKEN_CLASSES.join(',')
  const theirs = fromWasm.join(',')
  if (ours !== theirs) {
    throw new Error(`TOKEN_CLASSES has drifted from the Rust enum:\n  ts:   ${ours}\n  rust: ${theirs}`)
  }
}
