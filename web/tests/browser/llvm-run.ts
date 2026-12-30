import init, { compile } from '../../../pkg/redextape_wasm.js'
import initLlvm, { LlvmSession } from '../../../pkg-llvm/redextape_llvm_wasm.js'
import { DEFAULT_ENCODING } from '../../src/examples'
import { LLVM_WINDOW } from '../../src/protocol'
import type { LlvmProgram, LlvmState } from '../../src/types'

/**
 * An llvm run made in the page itself, for what a case holds a view to. **NOT IN `llvm-fixture.ts`**: importing this
 * loads `pkg-llvm`, whose requests the files over that fixture count.
 */
export type LlvmRun = { readonly program: LlvmProgram; readonly frames: readonly LlvmState[] }

/** A run of `src` to its end, a frame at every step. */
export async function recordLlvm(src: string): Promise<LlvmRun> {
  await init()
  await initLlvm()
  const { session } = compile(src, DEFAULT_ENCODING) as { session: { clifInput(): unknown; free(): void } | null }
  if (session === null) throw new Error('the program compiled to no session')
  const llvm = new LlvmSession(session.clifInput())
  const program = llvm.program() as LlvmProgram
  const frames: LlvmState[] = []
  do frames.push(llvm.state(LLVM_WINDOW) as LlvmState)
  while (llvm.step())
  llvm.free()
  session.free()
  return { program, frames }
}
