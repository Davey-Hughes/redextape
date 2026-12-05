import { commands } from 'vitest/browser'
import { LAYOUT_STORAGE_KEY, type LayoutNode } from '../../src/layout'
import { defaultWorkspace, serializeWorkspace, type Workspace } from '../../src/workspace'
import { sleep } from './clif-fixture'

/** What every request for `pkg-llvm` asks for: its module and its wasm. */
export const LLVM_MATCH = 'redextape_llvm_wasm'

/** The source beside an llvm view. */
export const SOURCE_AND_LLVM: LayoutNode = {
  kind: 'split',
  dir: 'row',
  sizes: [0.5, 0.5],
  children: [
    { kind: 'leaf', id: 'source', pane: 'source' },
    { kind: 'leaf', id: 'llvm-0', pane: 'llvm' },
  ],
}

/** Store a wide workspace whose tree is `tree`, with `more` over it, for the next `mountAt` to open. */
export function storeWorkspace(tree: LayoutNode, more: Partial<Workspace> = {}): void {
  localStorage.setItem(
    LAYOUT_STORAGE_KEY,
    serializeWorkspace({ ...defaultWorkspace('wide'), tree, focused: 'source', ...more }),
  )
}

/** The `pkg-llvm` requests the page reported since this file's watch started, as `clifRequests` reads `pkg-clif`'s. */
export async function llvmRequests(): Promise<string[]> {
  const log = await commands.watchRequests('read', LLVM_MATCH)
  if (log === null) throw new Error('this file started no watch of the pkg-llvm requests')
  return log.page
}

/** `llvmRequests` once it holds one, read every 50 ms, or a throw after 10 s naming what never came. */
export async function llvmFetched(): Promise<string[]> {
  const started = performance.now()
  for (;;) {
    const page = await llvmRequests()
    if (page.length > 0) return page
    if (performance.now() - started > 10_000) throw new Error('timed out after 10000ms waiting for a pkg-llvm request')
    await sleep(50)
  }
}

/**
 * The writer's refusal, as a stubbed package says it. **A STUB, NOT A PROGRAM**: no program `pkg/` compiles is one
 * the writer refuses, and `llvm-package.test.ts` reaches the refusal itself, from an input built by hand.
 */
export const REFUSAL = 'call to undefined label `missing`'

/** A module served for `pkg-llvm`'s: the package itself, loaded under another URL, whose `llvmIr` throws `thrown`. */
export const stub = (thrown: string): string => `
const real = await import(new URL('?real', import.meta.url).href)
export default real.default
export function llvmIr() {
  throw ${thrown}
}
`

/** What a stubbed package that traps throws: the error a wasm `unreachable` raises. */
export const TRAP = `new WebAssembly.RuntimeError('unreachable')`
