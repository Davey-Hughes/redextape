import { describe, expect, it } from 'vitest'
import { type AsmConfig, asmConfigEqual, DEFAULT_ASM_CONFIG } from '../../src/asm-view'
import { defaultAsmKey, defaultClifKey, type LegKey } from '../../src/flag-keys'
import { LegSync } from '../../src/leg-sync'
import type { Listing } from '../../src/protocol'

/** What a page showing `listing`, or no CLIF view, wants. */
const shows = (listing: Listing | null): ReadonlyMap<LegKey, Listing> =>
  new Map(listing === null ? [] : [[defaultClifKey(listing), listing]])
const dropped = (listing: Listing): string => `drop ${defaultClifKey(listing)}`

/** A sync of the one listing a page shows, its posts collected in order: a listing ensured, or a key dropped. */
function sync(): { readonly s: LegSync<Listing>; readonly posts: string[] } {
  const posts: string[] = []
  const s = new LegSync<Listing>({
    ensure: (_, listing) => posts.push(listing),
    drop: (key) => posts.push(`drop ${key}`),
  })
  return { s, posts }
}

describe('LegSync', () => {
  it('posts nothing while a run is awaited, and what is wanted once it settles', () => {
    const { s, posts } = sync()
    s.ran(shows(null))
    s.want(shows('as-built'))
    expect(posts, 'before the run settled').toEqual([])
    s.settled()
    expect(posts).toEqual(['as-built'])
  })

  it('posts a change once, and each change after it', () => {
    const { s, posts } = sync()
    s.ran(shows(null))
    s.settled()
    s.want(shows('as-built'))
    s.want(shows('as-built'))
    s.want(shows(null))
    expect(posts).toEqual(['as-built', dropped('as-built')])
  })

  it('posts nothing when the run carried what is wanted', () => {
    const { s, posts } = sync()
    s.ran(shows('as-built'))
    s.want(shows('as-built'))
    s.settled()
    expect(posts).toEqual([])
  })

  it('posts what is wanted again on a retry, and nothing on one while nothing is wanted', () => {
    const { s, posts } = sync()
    s.ran(shows(null))
    s.settled()
    s.want(shows('as-built'))
    s.retry()
    s.want(shows(null))
    s.retry()
    expect(posts).toEqual(['as-built', 'as-built', dropped('as-built')])
  })

  it('posts nothing from a schedule until its run settles, which then carries what is wanted', () => {
    const { s, posts } = sync()
    s.scheduled()
    s.want(shows('as-built'))
    s.retry()
    expect(posts, 'before the run was posted').toEqual([])
    s.ran(shows('as-built'))
    s.settled()
    expect(posts).toEqual([])
  })

  it('posts what is wanted once a run that carried something else settles', () => {
    const { s, posts } = sync()
    s.ran(shows('as-built'))
    s.want(shows('as-built'))
    s.settled()
    s.scheduled()
    s.ran(shows('as-built'))
    s.want(shows(null))
    expect(posts, 'while the run was in flight').toEqual([])
    s.settled()
    expect(posts).toEqual([dropped('as-built')])
  })

  /**
   * **A PROGRAM PUT IN THE EDITOR BRINGS ITS LISTING WITH IT**, which no view's switch announces: the run that carries
   * it is the first the sync hears of it.
   */
  it('keeps to the listing a run carried, whatever was wanted before it', () => {
    const { s, posts } = sync()
    s.ran(shows('as-built'))
    s.settled()
    s.want(shows('optimized'))
    const switched = [dropped('as-built'), 'optimized']
    expect(posts, 'the key gone dropped before the new one is ensured').toEqual(switched)
    s.scheduled()
    s.ran(shows('as-built'))
    s.settled()
    expect(posts, 'the listing wanted before the run was asked for again').toEqual(switched)
    s.retry()
    expect(posts).toEqual([...switched, 'as-built'])
  })

  it('uses custom equality for AsmConfig instances with identical fields and posts when a field changes', () => {
    const posts: (AsmConfig | string)[] = []
    const s = new LegSync<AsmConfig>({
      ensure: (_, config) => posts.push(config),
      drop: (key) => posts.push(`drop ${key}`),
      equal: asmConfigEqual,
    })
    const wants = (config: AsmConfig) => s.want(new Map([[defaultAsmKey(config), config]]))
    s.ran(new Map())
    s.settled()
    wants({ ...DEFAULT_ASM_CONFIG })
    const asBuilt: AsmConfig = { emitter: 'clif', target: 'x86-64', listing: 'as-built' }
    wants({ ...asBuilt })
    expect(posts).toEqual([asBuilt])

    // THE KEY DOES NOT NAME THE EMITTER, so this change is one of the value under a key already sent.
    const llvm: AsmConfig = { ...asBuilt, emitter: 'llvm' }
    wants(llvm)
    expect(posts).toEqual([asBuilt, llvm])

    const arm64: AsmConfig = { ...asBuilt, target: 'arm64' }
    wants(arm64)
    expect(posts).toEqual([asBuilt, llvm, `drop ${defaultAsmKey(llvm)}`, arm64])
  })

  it('leg_sync_diffs_added_changed_and_dropped_keys_only_when_settled', () => {
    const events: string[] = []
    const s = new LegSync<string>({
      ensure: (key, value) => events.push(`ensure:${key}=${value}`),
      drop: (key) => events.push(`drop:${key}`),
    })

    s.scheduled()
    s.want(new Map([['clif:0:none', 'as-built']]))
    s.retry()
    expect(events, 'nothing fires while scheduled').toEqual([])

    s.ran(new Map([['clif:0:none', 'as-built']]))
    s.want(
      new Map([
        ['clif:0:none', 'as-built'],
        ['clif:1f:speed', 'speed'],
      ]),
    )
    expect(events, 'nothing fires while in flight').toEqual([])

    s.settled()
    expect(events).toEqual(['ensure:clif:1f:speed=speed'])

    events.length = 0
    s.want(
      new Map([
        ['clif:0:none', 'as-built-v2'],
        ['clif:1f:speed', 'speed'],
      ]),
    )
    expect(events).toEqual(['ensure:clif:0:none=as-built-v2'])

    events.length = 0
    s.retry()
    expect(events, 'a retry of both').toEqual(['ensure:clif:0:none=as-built-v2', 'ensure:clif:1f:speed=speed'])

    events.length = 0
    s.want(new Map([['clif:1f:speed', 'speed']]))
    expect(events).toEqual(['drop:clif:0:none'])

    events.length = 0
    s.retry()
    expect(events, 'a retry without the key dropped').toEqual(['ensure:clif:1f:speed=speed'])
  })
})
