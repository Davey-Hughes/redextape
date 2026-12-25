import { describe, expect, it } from 'vitest'
import type {
  CellRuleView,
  ClifRow,
  ClifState,
  ClifStatus,
  LambdaState,
  LambdaStatus,
  RxmState,
  RxmStatus,
  StateView,
  TmProgram,
  TmState,
  TmStatus,
} from '../../src/types'

/**
 * Every place the generated bindings carry a null, pinned against those GENERATED types rather than
 * against a hand-written declaration.
 *
 * WHAT THIS IS FOR. `pnpm run typecheck` runs `build:bindings` and then `tsc --noEmit`, so the
 * annotations below are checked against the file each Rust declaration actually produces. A ts-rs
 * override that dropped a `| null` — the defect the sibling gate in
 * `redextape_test_support::ts_derive_scan` refuses at the derive site — reddens `tsc` here.
 *
 * **`pnpm run test` DOES NOT ENFORCE THEM.**
 * `web/vite.config.ts` sets no `test.typecheck`, so vitest transpiles the annotations away and every
 * assertion below becomes `expect(null).toBeNull()` — true whatever the generated types say. The
 * `expect` calls are here so this reads as a test rather than as a file of unused bindings somebody
 * deletes; `tsc` is what actually holds the pin, via `pnpm run typecheck` locally and the `web` job
 * in CI. Sabotaging a binding and running only `pnpm run test` proves nothing about this file.
 *
 * WHY IT IS NOT ENOUGH TO LEAVE THIS TO THE FIXTURES. Without this file, the whole check would be
 * that a few tests happen to construct objects with a literal `null` in them. None of them exists
 * to check nullability, so a refactor that stopped building fixtures that way would remove the
 * last thing watching this class with nothing firing to say so.
 *
 * WHAT THIS DOES NOT COVER. The list is written by hand, so a nullable field added later is not in it
 * until someone adds it, and nothing here says so — the derive-site rule is what watches an override
 * that would drop a `| null`, and neither watches an `Option` field that never had an override at all.
 *
 * The imports come from the barrel rather than from `../../bindings/` directly, deliberately: the
 * barrel's import is the condition that puts the generated files into the TypeScript program at all,
 * and a test that reached around it would be checking a different statement.
 */
describe('the generated bindings keep the nullability the wire carries', () => {
  it('admits null at every nullable site', () => {
    const lambdaStatusNode: LambdaStatus['node'] = null
    const lambdaStatusRun: LambdaStatus['run'] = null
    const lambdaStateCut: LambdaState['cut'] = null
    const lambdaStateRedexSpan: LambdaState['redex_span'] = null
    const tmProgramWidth: TmProgram['width'] = null
    const tmProgramSymbolic: TmProgram['symbolic'] = null
    const tmStateSourceNode: TmState['source_node'] = null
    const tmStateRule: TmState['rule'] = null
    const tmStateResult: TmState['result'] = null
    const tmStatusWidth: TmStatus['width'] = null
    const tmStatusRun: TmStatus['run'] = null
    const tmStatusTotalSteps: TmStatus['total_steps'] = null
    const stateViewInstr: StateView['instr'] = null
    const cellRuleViewRead: CellRuleView['read'][number] = null
    const cellRuleViewWrite: CellRuleView['write'][number] = null
    const rxmStateNext: RxmState['next'] = null
    const rxmStateWrote: RxmState['wrote'] = null
    const rxmStateSourceNode: RxmState['source_node'] = null
    const rxmStateResult: RxmState['result'] = null
    const rxmStatusRun: RxmStatus['run'] = null
    const rxmStatusCap: RxmStatus['cap'] = null
    const rxmStatusTotalSteps: RxmStatus['total_steps'] = null
    const clifStateNext: ClifState['next'] = null
    const clifStatePc: ClifState['pc'] = null
    const clifStateReturned: ClifState['returned'] = null
    const clifStateResult: ClifState['result'] = null
    const clifRowPc: ClifRow['pc'] = null
    const clifRowAt: ClifRow['at'] = null
    const clifStatusCap: ClifStatus['cap'] = null
    const clifStatusTotalSteps: ClifStatus['total_steps'] = null

    expect(lambdaStatusNode).toBeNull()
    expect(lambdaStatusRun).toBeNull()
    expect(lambdaStateCut).toBeNull()
    expect(lambdaStateRedexSpan).toBeNull()
    expect(tmProgramWidth).toBeNull()
    expect(tmProgramSymbolic).toBeNull()
    expect(tmStateSourceNode).toBeNull()
    expect(tmStateRule).toBeNull()
    expect(tmStateResult).toBeNull()
    expect(tmStatusWidth).toBeNull()
    expect(tmStatusRun).toBeNull()
    expect(tmStatusTotalSteps).toBeNull()
    expect(stateViewInstr).toBeNull()
    expect(cellRuleViewRead).toBeNull()
    expect(cellRuleViewWrite).toBeNull()
    expect(rxmStateNext).toBeNull()
    expect(rxmStateWrote).toBeNull()
    expect(rxmStateSourceNode).toBeNull()
    expect(rxmStateResult).toBeNull()
    expect(rxmStatusRun).toBeNull()
    expect(rxmStatusCap).toBeNull()
    expect(rxmStatusTotalSteps).toBeNull()
    expect(clifStateNext).toBeNull()
    expect(clifStatePc).toBeNull()
    expect(clifStateReturned).toBeNull()
    expect(clifStateResult).toBeNull()
    expect(clifRowPc).toBeNull()
    expect(clifRowAt).toBeNull()
    expect(clifStatusCap).toBeNull()
    expect(clifStatusTotalSteps).toBeNull()
  })
})
