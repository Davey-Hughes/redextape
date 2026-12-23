import { compileCoreWithCaps } from '../../../pkg/redextape_wasm.js'
import { useCompile } from '../../src/session-compile'
import '../../src/session-worker'

/** A cap beyond the first TM history window so the rewind case can check where TM recording resumes. */
const REWIND_STEP_CAP = 250_000

useCompile((src, language, currying) =>
  compileCoreWithCaps(src, REWIND_STEP_CAP, undefined, undefined, undefined, language, currying),
)
