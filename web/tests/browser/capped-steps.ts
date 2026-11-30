import { n } from '../../src/format'

/** The step cap `capped-session-worker.ts` compiles the TM and rxm runs under, where the tests on that worker stop. */
export const STEP_CAP = 2_000

/** The hidden-recording spec's example: under `binary` its TM and rxm runs go far past the capped worker's cap. */
export const EXAMPLE = 'let mut n = 100000; while n > 0 { n = n - 1; } n'

/** A TM or rxm line at its cap stop at `step`, on the capped worker: the run's length is compile's, the cap and more. */
export const capStopLine = (step: number): string => `step ${n(step)} of ${n(STEP_CAP)}+ — stopped at the step cap`
