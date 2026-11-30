import { describe, expect, it } from 'vitest'
import { compile } from '../../../pkg/redextape_wasm.js'
import { compileSession, useCompile } from '../../src/session-compile'

describe("the session worker's compile", () => {
  it("is the package's compile until `useCompile` sets another", () => {
    expect(compileSession, 'before any is set').toBe(compile)
    const other: typeof compile = () => null
    useCompile(other)
    try {
      expect(compileSession, 'once one is set').toBe(other)
    } finally {
      useCompile(compile)
    }
  })
})
