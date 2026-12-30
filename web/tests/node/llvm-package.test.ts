import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, expect, it } from 'vitest'
import { compile, initSync as initPkg, type Session } from '../../../pkg/redextape_wasm.js'
import { initSync as initLlvm, LlvmSession } from '../../../pkg-llvm/redextape_llvm_wasm.js'
import type { LlvmListing } from '../../bindings/LlvmListing'
import type { LlvmProgram } from '../../bindings/LlvmProgram'
import { EXAMPLES } from '../../src/examples'

/**
 * **`pkg-llvm/` LISTS WHAT `pkg/`'s `clifInput()` HANDS IT AS THE SNAPSHOTS' BUILT MODULE, EACH LINE WITH ITS PC,
 * THROUGH THE REAL EXPORTS.**
 * `redextape-native`'s test holds the writer to the snapshots natively; only here is it built for wasm32 and fed across
 * the boundary, where a word of 2^53 or more crosses as a `BigInt`.
 */

const ROOT = new URL('../../../', import.meta.url)
const read = (path: string): Buffer => readFileSync(fileURLToPath(new URL(path, ROOT)))

beforeAll(() => {
  initPkg({ module: read('pkg/redextape_wasm_bg.wasm') })
  initLlvm({ module: read('pkg-llvm/redextape_llvm_wasm_bg.wasm') })
})

function compiled(src: string): Session {
  const { session } = compile(src, 'unary') as { session: Session | null }
  if (session === null) throw new Error(`no session for ${src}`)
  return session
}

/** The module of `input`, as the llvm leg built from it lists it. */
function listingOf(input: unknown): LlvmListing {
  const llvm = new LlvmSession(input)
  try {
    return (llvm.program() as LlvmProgram).listing
  } finally {
    llvm.free()
  }
}

/** Example `id`'s snapshot's module as built, each line ended by a newline. */
function snapshotted(id: string): string {
  const snapshot = read(`crates/redextape-native/snapshots/example-${id}.ll`).toString('utf8')
  const header = '\n;; ==== built: O0 O1 O2 O3 ====\n'
  const at = snapshot.indexOf(header)
  if (at < 0) throw new Error(`no built section for ${id}`)
  const rest = snapshot.slice(at + header.length)
  const end = rest.indexOf('\n;; ==== ')
  return end < 0 ? rest : rest.slice(0, end + 1)
}

const text = (listing: LlvmListing): string => listing.lines.map((line) => `${line.text}\n`).join('')

/**
 * The pc each line should carry, read off the text alone: `N` in an `i<N>:` block, and in a `cont` or `trap` block the
 * pc of the block whose guard branches to it, since the walk appends every `cont` and `trap` after `exit`, away from
 * its instruction; `null` everywhere else. A pane follows a run by these, so a wrong one, or an `undefined` where the
 * type says `number | null`, is a wrong row lit.
 */
function expectedPcs(listing: LlvmListing): (number | null)[] {
  const contPc = new Map<string, number>()
  const labelPc = (label: string): number | null => {
    const instruction = /^i(\d+)$/.exec(label)
    if (instruction) return Number(instruction[1])
    if (!/^(?:cont|trap)\d*$/.test(label)) return null
    const pc = contPc.get(label)
    if (pc === undefined) throw new Error(`no instruction's block branches to ${label} before it`)
    return pc
  }
  let inFunction = false
  let block: number | null = null
  return listing.lines.map(({ text: line }) => {
    if (line.startsWith('define ')) inFunction = true
    else if (line === '}') inFunction = false
    else if (inFunction && line !== '') {
      if (!line.startsWith(' ')) {
        block = labelPc(line.slice(0, line.indexOf(':')))
      } else if (block !== null) {
        for (const [cont] of line.matchAll(/(?<=label %)(?:cont|trap)\d*\b/g)) contPc.set(cont, block)
      }
      return block
    }
    block = null
    return null
  })
}

it.each(EXAMPLES)("writes example $id as the snapshot's built module", ({ id, text: src }) => {
  const listing = listingOf(compiled(src).clifInput())
  expect(text(listing)).toBe(snapshotted(id))
  for (const f of listing.functions) expect(listing.lines[f.first_line]?.text).toMatch(/^define /)
  const want = expectedPcs(listing)
  expect(
    want.some((pc) => pc !== null),
    'precondition: the text has instruction blocks',
  ).toBe(true)
  expect(listing.lines[0]?.pc, "the `; ModuleID` line's pc").toBeNull()
  expect(listing.lines.map((line) => line.pc)).toStrictEqual(want)
})

/** The program `clif-package.test.ts` carries its word in: `pkg/`'s compile aborts the module on a bare literal that size. */
it('writes a word of 2^53 or more whole', () => {
  const input = compiled('{ let mut x: Nat = 1; let x: Nat = 18446744073709551615; x + 1 }').clifInput()
  expect(input.program.code, 'precondition: an li of the word').toContainEqual({
    Li: [{ Loc: 1 }, 18446744073709551615n],
  })
  expect(text(listingOf(input))).toMatch(/^ {2}store i64 -1, ptr %/m)
})

it('writes signed Int negative values and trap blocks with their instruction pcs', () => {
  const listing = listingOf(compiled('let x = -40; x - 2\n').clifInput())
  const ir = text(listing)
  expect(ir).toMatch(/^ {2}store i64 -40, ptr %/m)
  expect(ir).toMatch(/^trap\d*:/m)
  expect(ir).toMatch(/call i64 @rt_trap\(ptr %0, i64 0\)/)
  const want = expectedPcs(listing)
  expect(listing.lines.map((line) => line.pc)).toStrictEqual(want)
  const trapLine = listing.lines.find((line) => /^trap\d*:/.test(line.text))
  expect(trapLine, 'listing contains a trap block').toBeDefined()
  expect(typeof trapLine?.pc, 'trap block carries its instruction pc').toBe('number')
})

/** A call to a label nothing defines, which no program `pkg/` compiles can hold, so the input is built by hand, as the clif package's test builds one. */
it('gives the reason for a program the LLVM backend refuses', () => {
  const program = { code: [{ Call: 'missing' }, 'Halt'], labels: [] }
  const input = { ...compiled('1').clifInput(), program }
  let refusal: unknown = null
  try {
    listingOf(input)
  } catch (e) {
    refusal = e
  }
  expect(refusal, 'a string, not an `Error`').toBe('call to undefined label `missing`')
})

/** `fn llvm`'s label, `llvm.0`, takes the prefix LLVM keeps for its intrinsics, so the backend names it `$llvm.0`. */
it("writes a function whose label takes LLVM's intrinsic prefix under the name the backend gives it", () => {
  const listing = listingOf(compiled('fn llvm(n) { n + 1 }\nllvm(41)\n').clifInput())
  expect(text(listing)).toMatch(/^define private i64 @"\$llvm\.0"\(ptr %0, i64 %1\) \{$/m)
  expect(text(listing)).toMatch(/^ {2}%call = call i64 @"\$llvm\.0"\(ptr %0, /m)
  expect(listing.functions).toContainEqual(expect.objectContaining({ name: '"$llvm.0"', label: 'llvm.0' }))
})
