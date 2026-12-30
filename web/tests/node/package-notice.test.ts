import { describe, expect, it } from 'vitest'
import { CLIF_COPY } from '../../src/clif-view'
import { LLVM_COPY } from '../../src/llvm-view'
import { packageNotice } from '../../src/package-notice'
import type { ClifCompiled } from '../../src/protocol'
import { LLVM_PROGRAM } from './llvm-frames'

const VIEWS = [
  ['clif', CLIF_COPY],
  ['llvm', LLVM_COPY],
] as const

/** What a clif or llvm view's listing says while it has no lines. */
describe.each(VIEWS)("%s's notice", (name, copy) => {
  const listed: ClifCompiled = { listing: { functions: [], rows: [] }, level: 'as-built' }

  it('gives way to a listing, whatever the load says', () => {
    for (const program of [listed, { program: LLVM_PROGRAM }]) {
      expect(packageNotice(copy, 'ready', program, '')).toBeNull()
      expect(packageNotice(copy, 'failed', program, '')).toBeNull()
    }
  })

  it('says why a program has none, over a leg that cannot run too', () => {
    for (const reason of ['', 'not compiled'])
      for (const program of [{ error: 'x' }, { error: 'x', trapped: null }])
        expect(packageNotice(copy, 'ready', program, reason)).toEqual({ kind: 'declined', text: 'x' })
  })

  it('says a failed load failed', () => {
    expect(packageNotice(copy, 'failed', null, '')).toEqual({ kind: 'failed' })
  })

  it('says nothing of the load while the leg cannot run, its step bar saying why', () => {
    expect(packageNotice(copy, 'ready', null, 'not compiled')).toBeNull()
    expect(packageNotice(copy, 'failed', null, 'not compiled')).toBeNull()
  })

  it('says it is loading until the package is in', () => {
    for (const load of ['idle', 'loading'] as const)
      expect(packageNotice(copy, load, null, ''), load).toEqual({ kind: 'loading' })
  })

  it('names the view as its toggle does, and puts the reason after a colon', () => {
    expect(copy).toMatchObject({
      loading: `Loading ${name}…`,
      failed: `${name} could not be loaded.`,
      retry: 'Retry',
      retryName: `Retry loading ${name}`,
    })
    expect(copy.declined('the reason')).toBe(`No ${name} for this program: the reason`)
  })
})

describe('a package that is in, with no listing yet', () => {
  it('is said to write an llvm module, and still to load clif', () => {
    expect(packageNotice(LLVM_COPY, 'ready', null, '')).toEqual({ kind: 'writing', text: 'Writing llvm…' })
    expect(packageNotice(CLIF_COPY, 'ready', null, '')).toEqual({ kind: 'loading' })
  })
})

/** **A TRAP IS THE PACKAGE'S FAULT AND NOT THE PROGRAM'S**, so its words blame no program and leave out what it threw. */
it.each([
  ['writing', 'llvm could not be written: the package stopped with an error.'],
  ['running', 'The llvm run stopped: its package stopped with an error.'],
] as const)('says an llvm trap while %s as the package’s, over a leg that cannot run too', (trapped, text) => {
  for (const reason of ['', 'unreachable'])
    expect(packageNotice(LLVM_COPY, 'ready', { error: 'unreachable', trapped }, reason)).toEqual({
      kind: 'trapped',
      text,
    })
})
