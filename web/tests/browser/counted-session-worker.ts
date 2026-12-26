import { compileCore } from '../../../pkg/redextape_wasm.js'
import { useCompile } from '../../src/session-compile'
import '../../src/session-worker'

/** What this worker posts as it compiles a program's Core, which no reply of the product's shows. */
export type CoreCompiled = { readonly kind: 'core-compiled' }

useCompile((...program) => {
  self.postMessage({ kind: 'core-compiled' } satisfies CoreCompiled)
  return compileCore(...program)
})
