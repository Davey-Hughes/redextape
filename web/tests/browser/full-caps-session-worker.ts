import { compileWithCaps } from '../../../pkg/redextape_wasm.js'
import { useCompile } from '../../src/session-compile'
import '../../src/session-worker'
import { STEP_CAP } from './capped-steps'

/** The rxm run's stack, heap and saved-frame memory caps a worker of this module compiles under, each default if absent. */
export type FullCaps = { readonly stack?: number; readonly heap?: number; readonly mem?: number }

// THE PAGE NAMES THE CAPS IN THE WORKER'S `name`, which is set before the module runs, so this setter still comes before
// the first compile, as in `capped-session-worker.ts`. The clif stepper takes the rxm caps, so both legs stop at them.
const { stack, heap, mem } = JSON.parse(self.name) as FullCaps
useCompile((src, encoding, width, language, currying) =>
  compileWithCaps(src, encoding, width, STEP_CAP, stack, heap, mem, language, currying),
)
