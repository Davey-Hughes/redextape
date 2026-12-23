import { compileCore } from '../../pkg/redextape_wasm.js'

/** The core compile the session worker builds each program with, read at each compile: the package's own unless set. */
export let compileSession: typeof compileCore = compileCore

/**
 * Make `f` the session worker's core compile. **NO PRODUCT MODULE CALLS IT.** The browser tier's capped worker lowers
 * the step caps with it, so that its tests reach a cap stop in a few thousand steps.
 */
export function useCompile(f: typeof compileCore): void {
  compileSession = f
}
