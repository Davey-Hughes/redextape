import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { beforeAll, describe, expect, it } from 'vitest'
import { compile, initSync, type Session } from '../../../pkg/redextape_wasm.js'
import { type Decoded, decodedText, type TmStatus } from '../../src/types'

/**
 * **A FUNCTION RESULT READS AS `<fn>` ON THE λ, rxm AND TM LEGS, THROUGH THE RELEASE `pkg/`**, as the session's native
 * tests have it: what the value rows print is the boundary's answer, so a marshalling change could undo the native
 * result with every Rust test green. One instance, as the session worker has.
 */

const pkg = (file: string) => readFileSync(fileURLToPath(new URL(`../../../pkg/${file}`, import.meta.url)))

beforeAll(() => {
  initSync({ module: pkg('redextape_wasm_bg.wasm') })
})

function compiled(src: string): Session {
  const { session } = compile(src, 'unary') as { session: Session | null }
  if (session === null) throw new Error(`no session for ${src}`)
  return session
}

describe('a function result', () => {
  it('reads as <fn> on the λ, rxm and TM legs', () => {
    const session = compiled('|x| x + 1\n')
    expect(session.runLambda(1_000_000), 'the λ run').toBe('Ended')
    const values = [session.lambdaValue(), session.rxmValue(), session.tmValue()] as Decoded[]
    expect(values.map(decodedText), 'λ, rxm, TM').toEqual(['<fn>', '<fn>', '<fn>'])
    session.free()
  })

  it('reads as <fn> inside nested lists on the three legs', () => {
    const session = compiled('[[|x| x], [], [|y| y + 1, |z| z]]\n')
    expect(session.runLambda(10_000_000), 'the λ run').toBe('Ended')
    const values = [session.lambdaValue(), session.rxmValue(), session.tmValue()] as Decoded[]
    const want = '[[<fn>], [], [<fn>, <fn>]]'
    expect(values.map(decodedText), 'λ, rxm, TM').toEqual([want, want, want])
    session.free()
  })
})

describe('a program the TM lowering refuses', () => {
  it("declines the TM leg in the lowering's own words", () => {
    const session = compiled('head\n')
    const tm = session.tmStatus() as TmStatus
    expect([tm.available, tm.reason]).toEqual([
      false,
      'the program could not be lowered: builtin `head` used as a value',
    ])
    session.free()
  })
})
