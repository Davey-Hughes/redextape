import { compileWithCaps } from '../../../pkg/redextape_wasm.js'
import { useCompile } from '../../src/session-compile'
import '../../src/session-worker'
import { STEP_CAP } from './capped-steps'

// STATIC IMPORTS ONLY, SO THE WHOLE GRAPH HAS RUN BEFORE ANY MESSAGE IS DISPATCHED: a top-level `await` would let the
// page's first request reach a scope with no listener yet. The worker reads its compile at each compile, so this
// setter, run after it, still comes first.
useCompile((src, encoding, width, language, currying) =>
  compileWithCaps(src, encoding, width, STEP_CAP, undefined, undefined, undefined, language, currying),
)
