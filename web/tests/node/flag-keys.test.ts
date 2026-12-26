import { describe, expect, it } from 'vitest'
import {
  asmTargetOfKey,
  DEFAULT_RXM_KEY,
  defaultAsmKey,
  defaultClifKey,
  defaultTmKey,
  flagsLineForAsm,
  flagsLineForClif,
  flagsLineForTm,
  isWidthPinned,
  LAMBDA_KEY,
  legOfKey,
  rxmKeyOf,
  SYMBOLIC,
  tmEncodingOfKey,
} from '../../src/flag-keys'

describe('flag-keys', () => {
  it('exposes canonical default keys for lambda and rxm', () => {
    expect(LAMBDA_KEY).toBe('lambda')
    expect(DEFAULT_RXM_KEY).toBe('rxm:0')
  })

  it('builds default TM, CLIF, and asm keys matching redextape-core::flags', () => {
    expect(defaultTmKey('unary', null)).toBe('tm:0:unary:auto')
    expect(defaultTmKey('binary', null)).toBe('tm:0:binary:auto')
    expect(defaultTmKey('binary', 8)).toBe('tm:0:binary:8')
    for (const width of [null, 8]) expect(defaultTmKey(SYMBOLIC, width), `width ${width}`).toBe('tm:0:symbolic:auto')
    expect(defaultClifKey('as-built')).toBe('clif:0:none')
    expect(defaultClifKey('optimized')).toBe('clif:0:speed')
    expect(defaultAsmKey({ emitter: 'clif', target: 'x86-64', listing: 'as-built' })).toBe('asm:0:none:x86-64')
    expect(defaultAsmKey({ emitter: 'clif', target: 'arm64', listing: 'optimized' })).toBe('asm:0:speed:arm64')
  })

  it('maps every canonical leg key back to its Leg', () => {
    expect(legOfKey('lambda')).toBe('lambda')
    expect(legOfKey('rxm:0')).toBe('rxm')
    expect(legOfKey('rxm:1f')).toBe('rxm')
    expect(legOfKey('tm:0:unary:auto')).toBe('tm')
    expect(legOfKey('tm:1f:binary:8')).toBe('tm')
    expect(legOfKey('clif:0:none')).toBe('clif')
    expect(legOfKey('clif:1f:speed')).toBe('clif')
    expect(legOfKey('asm:0:none:x86-64')).toBe('asm')
    expect(legOfKey('asm:1f:speed:arm64')).toBe('asm')
    expect(() => legOfKey('bogus:0')).toThrow(/unknown leg key/)
    expect(() => legOfKey('rxm')).toThrow(/unknown leg key/)
  })

  it('derives the backing rxm key only for rxm, clif, and asm keys', () => {
    expect(rxmKeyOf('rxm:0')).toBe('rxm:0')
    expect(rxmKeyOf('rxm:1f')).toBe('rxm:1f')
    expect(rxmKeyOf('clif:0:none')).toBe('rxm:0')
    expect(rxmKeyOf('clif:1f:speed')).toBe('rxm:1f')
    expect(rxmKeyOf('asm:0:none:x86-64')).toBe('rxm:0')
    expect(rxmKeyOf('asm:a:speed:arm64')).toBe('rxm:a')
    expect(rxmKeyOf('lambda')).toBeNull()
    expect(rxmKeyOf('tm:0:unary:auto')).toBeNull()
    expect(rxmKeyOf('tm:1f:binary:8')).toBeNull()
    expect(rxmKeyOf('rxm:')).toBeNull()
    expect(rxmKeyOf('clif::speed')).toBeNull()
    expect(rxmKeyOf('rxm:0:extra')).toBeNull()
    expect(rxmKeyOf('clif:0')).toBeNull()
    expect(rxmKeyOf('clif:0:')).toBeNull()
    expect(rxmKeyOf('clif:0:none:extra')).toBeNull()
    expect(rxmKeyOf('asm:0')).toBeNull()
    expect(rxmKeyOf('asm:0:none')).toBeNull()
    expect(rxmKeyOf('asm:0:none:')).toBeNull()
    expect(rxmKeyOf('asm:0:none:x86-64:extra')).toBeNull()
  })

  it('reads TM encoding only from TM keys', () => {
    expect(tmEncodingOfKey('tm:0:unary:auto')).toBe('unary')
    expect(tmEncodingOfKey('tm:1f:binary:8')).toBe('binary')
    expect(tmEncodingOfKey('tm:0:symbolic:3')).toBe('symbolic')
    expect(tmEncodingOfKey('lambda')).toBeNull()
    expect(tmEncodingOfKey('rxm:0')).toBeNull()
    expect(tmEncodingOfKey('clif:0:none')).toBeNull()
    expect(tmEncodingOfKey('asm:0:speed:x86-64')).toBeNull()
    expect(tmEncodingOfKey('tm:0::auto')).toBeNull()
    expect(tmEncodingOfKey('tm:0:unary')).toBeNull()
    expect(tmEncodingOfKey('tm::unary:auto')).toBeNull()
    expect(tmEncodingOfKey('tm:0:unary:')).toBeNull()
    expect(tmEncodingOfKey('tm:0:unary:auto:extra')).toBeNull()
  })

  it('reads a chosen width only from the keys that can have one', () => {
    for (const key of ['tm:0:unary:8', 'tm:3ff:binary:4']) expect(isWidthPinned(key), key).toBe(true)
    // A symbolic key ends in its tape count or `auto`.
    const unpinned = ['tm:0:unary:auto', 'tm:0:binary:auto', 'tm:0:symbolic:3', 'tm:0:symbolic:auto']
    for (const key of [...unpinned, 'rxm:8', 'asm:0:none:arm64', 'lambda']) expect(isWidthPinned(key), key).toBe(false)
  })

  it('reads an asm target only from asm keys', () => {
    expect(asmTargetOfKey('asm:0:none:x86-64')).toBe('x86-64')
    expect(asmTargetOfKey('asm:1f:speed:arm64')).toBe('arm64')
    expect(asmTargetOfKey('lambda')).toBeNull()
    expect(asmTargetOfKey('tm:0:unary:auto')).toBeNull()
    expect(asmTargetOfKey('clif:0:none')).toBeNull()
    expect(asmTargetOfKey('asm:0:none')).toBeNull()
    expect(asmTargetOfKey('asm:0:none:')).toBeNull()
    expect(asmTargetOfKey('asm:0:none:arm64:extra')).toBeNull()
  })

  it('formats CLI-compatible default flags lines for TM, CLIF, and asm', () => {
    expect(flagsLineForTm('unary', null)).toBe('--encoding unary')
    expect(flagsLineForTm('binary', null)).toBe('--encoding binary')
    expect(flagsLineForTm('binary', 8)).toBe('--encoding binary --field-width 8')
    for (const width of [null, 8]) expect(flagsLineForTm(SYMBOLIC, width), `width ${width}`).toBe('--encoding symbolic')
    expect(flagsLineForClif('as-built')).toBe('--cranelift-opt none')
    expect(flagsLineForClif('optimized')).toBe('--cranelift-opt speed')
    expect(flagsLineForAsm({ emitter: 'clif', target: 'x86-64', listing: 'as-built' })).toBe(
      '--cranelift-opt none --target x86-64',
    )
    expect(flagsLineForAsm({ emitter: 'clif', target: 'arm64', listing: 'optimized' })).toBe(
      '--cranelift-opt speed --target arm64',
    )
  })
})
