import { compileWithCaps } from '../../../pkg/redextape_wasm.js'
import { useCompile } from '../../src/session-compile'
import '../../src/session-worker'

/** A cap beyond the first TM history window so the rewind case can check where TM recording resumes. */
const REWIND_STEP_CAP = 250_000

useCompile((src, encoding, width, language, currying) =>
  compileWithCaps(src, encoding, width, REWIND_STEP_CAP, undefined, undefined, undefined, language, currying),
)
