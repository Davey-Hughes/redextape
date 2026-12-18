import { describe, expect, it } from 'vitest'
import { type AsmConfig, asmConfigEqual, DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import { ClifSync } from '../../src/clif-sync'
import type { Listing } from '../../src/protocol'

/** A sync whose posts are collected, in order. */
function sync(): { readonly s: ClifSync; readonly posts: (Listing | null)[] } {
  const posts: (Listing | null)[] = []
  return { s: new ClifSync((listing) => posts.push(listing)), posts }
}

describe('ClifSync', () => {
  it('posts nothing while a run is awaited, and what is wanted once it settles', () => {
    const { s, posts } = sync()
    s.ran(null)
    s.want('as-built')
    expect(posts, 'before the run settled').toEqual([])
    s.settled()
    expect(posts).toEqual(['as-built'])
  })

  it('posts a change once, and each change after it', () => {
    const { s, posts } = sync()
    s.ran(null)
    s.settled()
    s.want('as-built')
    s.want('as-built')
    s.want(null)
    expect(posts).toEqual(['as-built', null])
  })

  it('posts nothing when the run carried what is wanted', () => {
    const { s, posts } = sync()
    s.ran('as-built')
    s.want('as-built')
    s.settled()
    expect(posts).toEqual([])
  })

  it('posts what is wanted again on a retry, and nothing on one while nothing is wanted', () => {
    const { s, posts } = sync()
    s.ran(null)
    s.settled()
    s.want('as-built')
    s.retry()
    s.want(null)
    s.retry()
    expect(posts).toEqual(['as-built', 'as-built', null])
  })

  it('posts nothing from a schedule until its run settles, which then carries what is wanted', () => {
    const { s, posts } = sync()
    s.scheduled()
    s.want('as-built')
    s.retry()
    expect(posts, 'before the run was posted').toEqual([])
    s.ran('as-built')
    s.settled()
    expect(posts).toEqual([])
  })

  it('posts what is wanted once a run that carried something else settles', () => {
    const { s, posts } = sync()
    s.ran('as-built')
    s.want('as-built')
    s.settled()
    s.scheduled()
    s.ran('as-built')
    s.want(null)
    expect(posts, 'while the run was in flight').toEqual([])
    s.settled()
    expect(posts).toEqual([null])
  })

  /**
   * **A PROGRAM PUT IN THE EDITOR BRINGS ITS LISTING WITH IT**, which no view's switch announces: the run that carries
   * it is the first the sync hears of it.
   */
  it('keeps to the listing a run carried, whatever was wanted before it', () => {
    const { s, posts } = sync()
    s.ran('as-built')
    s.settled()
    s.want('optimized')
    s.scheduled()
    s.ran('as-built')
    s.settled()
    expect(posts, 'the listing wanted before the run was asked for again').toEqual(['optimized'])
    s.retry()
    expect(posts).toEqual(['optimized', 'as-built'])
  })

  it('uses custom equality for AsmConfig instances with identical fields and posts when target or listing changes', () => {
    const posts: (AsmConfig | null)[] = []
    const s = new ClifSync<AsmConfig>((c) => posts.push(c), asmConfigEqual)
    s.ran(null)
    s.settled()
    s.want({ ...DEFAULT_ASM_CONFIG })
    s.want({ emitter: 'clif', target: 'x86-64', listing: 'as-built' })
    expect(posts).toEqual([{ emitter: 'clif', target: 'x86-64', listing: 'as-built' }])

    s.want({ emitter: 'clif', target: 'x86-64', listing: 'optimized' })
    s.want({ emitter: 'clif', target: 'arm64', listing: 'optimized' })
    expect(posts).toEqual([
      { emitter: 'clif', target: 'x86-64', listing: 'as-built' },
      { emitter: 'clif', target: 'x86-64', listing: 'optimized' },
      { emitter: 'clif', target: 'arm64', listing: 'optimized' },
    ])
  })
})
