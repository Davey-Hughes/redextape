import type { AsmConfig } from './asm-view'
import type { Leg, Listing, McTarget } from './protocol'

/**
 * Canonical cache key identifying one lowered program or view leg, matching `redextape-core`'s `flags.rs`
 * (`rxm_key`, `tm_key`, `clif_key`, `asm_key`) plus `'lambda'`.
 */
export type LegKey = string

export const LAMBDA_KEY: LegKey = 'lambda'
export const DEFAULT_RXM_KEY: LegKey = 'rxm:0'

/** The `Leg` named by a canonical `LegKey`. Throws for any string that does not start with a known leg prefix. */
export function legOfKey(key: LegKey): Leg {
  if (key === LAMBDA_KEY) return 'lambda'
  const sep = key.indexOf(':')
  const head = sep < 0 ? '' : key.slice(0, sep)
  if (head === 'rxm' || head === 'tm' || head === 'clif' || head === 'asm') return head
  throw new Error(`unknown leg key: ${key}`)
}

/**
 * The backing `rxm:<optHex>` key for an `rxm`, `clif`, or `asm` leg key, or `null` for `lambda`, `tm`, or malformed
 * strings. `llvm` views bind the `rxm` leg directly, so their slot key is already `rxm:<optHex>`.
 */
export function rxmKeyOf(key: LegKey): LegKey | null {
  const parts = key.split(':')
  if (parts.some((p) => p === '')) return null
  switch (parts[0]) {
    case 'rxm':
      return parts.length === 2 ? key : null
    case 'clif':
      return parts.length === 3 ? `rxm:${parts[1]}` : null
    case 'asm':
      return parts.length === 4 ? `rxm:${parts[1]}` : null
    default:
      return null
  }
}

/** The TM encoding segment of a `tm:<optHex>:<encoding>:<width|regTapes|auto>` key, or `null` for any other key. */
export function tmEncodingOfKey(key: LegKey): string | null {
  const parts = key.split(':')
  return parts[0] === 'tm' && parts.length === 4 && parts.every((p) => p !== '') ? (parts[2] as string) : null
}

/** The machine whose cells hold whole numbers. */
export const SYMBOLIC = 'symbolic'

/** The width `encoding`'s flags take: none under `SYMBOLIC`, which refuses one, though the program keeps its own. */
const widthUnder = (encoding: string, width: number | null): number | null => (encoding === SYMBOLIC ? null : width)

/**
 * Whether `key` is a TM run's at a field width chosen for it: a symbolic one has none, and ends in its tape count or
 * `auto`.
 */
export function isWidthPinned(key: LegKey): boolean {
  const encoding = tmEncodingOfKey(key)
  return (encoding === 'unary' || encoding === 'binary') && !key.endsWith(':auto')
}

/** The target segment of an `asm:<optHex>:<cranelift>:<target>` key, or `null` for any other key. */
export function asmTargetOfKey(key: LegKey): McTarget | null {
  const parts = key.split(':')
  return parts[0] === 'asm' && parts.length === 4 && parts.every((p) => p !== '') ? (parts[3] as McTarget) : null
}

/** Canonical TM leg key at `-O0` for `encoding` and optional pinned `width` (`null` means `auto`). */
export function defaultTmKey(encoding: string, width: number | null): LegKey {
  return `tm:0:${encoding}:${widthUnder(encoding, width) ?? 'auto'}`
}

/** Canonical CLIF leg key at `-O0` for `listing`. */
export function defaultClifKey(listing: Listing): LegKey {
  return `clif:0:${listing === 'optimized' ? 'speed' : 'none'}`
}

/** Canonical asm leg key at `-O0` for `config`. */
export function defaultAsmKey(config: AsmConfig): LegKey {
  return `asm:0:${config.listing === 'optimized' ? 'speed' : 'none'}:${config.target}`
}

/** CLI-compatible flags line representing TM `encoding` and optional pinned `width`. */
export function flagsLineForTm(encoding: string, width: number | null): string {
  const pinned = widthUnder(encoding, width)
  return pinned === null ? `--encoding ${encoding}` : `--encoding ${encoding} --field-width ${pinned}`
}

/** CLI-compatible flags line representing CLIF `listing`. */
export function flagsLineForClif(listing: Listing): string {
  return `--cranelift-opt ${listing === 'optimized' ? 'speed' : 'none'}`
}

/** CLI-compatible flags line representing asm `config`. */
export function flagsLineForAsm(config: AsmConfig): string {
  return `--cranelift-opt ${config.listing === 'optimized' ? 'speed' : 'none'} --target ${config.target}`
}
