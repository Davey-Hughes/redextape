import { describe, expect, it } from 'vitest'
import { compileCore } from '../../../pkg/redextape_wasm.js'
import { compileSession, useCompile } from '../../src/session-compile'

describe("the session worker's compile", () => {
  it("is the package's compileCore until `useCompile` sets another", () => {
    expect(compileSession, 'before any is set').toBe(compileCore)
    const other: typeof compileCore = () => null
    useCompile(other)
    try {
      expect(compileSession, 'once one is set').toBe(other)
    } finally {
      useCompile(compileCore)
    }
  })
})
