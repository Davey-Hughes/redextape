import type { AsmConfig } from './asm-view'
import { LEG_NAME, LEGS } from './legs'
import type { Leg, Listing, McTarget } from './protocol'

/**
 * Canonical cache key identifying one lowered program or view leg, matching `redextape-core`'s `flags.rs`
 * (`rxm_key`, `tm_key`, `clif_key`, `llvm_key`, `asm_key`) plus `'lambda'`.
 */
export type LegKey = string

export const LAMBDA_KEY: LegKey = 'lambda'
export const DEFAULT_RXM_KEY: LegKey = 'rxm:0'
/** The llvm leg's key at `-O0`: its flags set nothing else. */
export const DEFAULT_LLVM_KEY: LegKey = 'llvm:0'

/** The `Leg` named by a canonical `LegKey`. Throws for any string that does not start with a known leg prefix. */
export function legOfKey(key: LegKey): Leg {
  if (key === LAMBDA_KEY) return 'lambda'
  const sep = key.indexOf(':')
  const head = sep < 0 ? '' : key.slice(0, sep)
  // λ's key is its name alone, so `lambda:0` is no key.
  const leg = LEGS.find((l) => l !== 'lambda' && l === head)
  if (leg !== undefined) return leg
  throw new Error(`unknown leg key: ${key}`)
}

/**
 * The backing `rxm:<optHex>` key for an `rxm`, `clif`, `llvm` or `asm` leg key, or `null` for `lambda`, `tm`, or malformed
 * strings.
 */
export function rxmKeyOf(key: LegKey): LegKey | null {
  const parts = key.split(':')
  if (parts.some((p) => p === '')) return null
  switch (parts[0]) {
    case 'rxm':
      return parts.length === 2 ? key : null
    case 'llvm':
      return parts.length === 2 ? `rxm:${parts[1]}` : null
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

/** The width `encoding`'s flags take: none under `SYMBOLIC`, which refuses one. */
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

/** A run as the page names it: its key, and the flags line it was asked for with. */
export type NamedRun = { readonly key: LegKey; readonly flags: string }

/** `run`'s name on a page that shows `runs`: its leg's, with its flags where they have another run of that leg. */
export function runName(run: NamedRun, runs: readonly NamedRun[]): string {
  const leg = legOfKey(run.key)
  const several = runs.some(({ key }) => key !== run.key && legOfKey(key) === leg)
  return several ? `${LEG_NAME[leg]} (${run.flags || '-O0'})` : LEG_NAME[leg]
}
