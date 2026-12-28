import { PROGRAM_VERSION, type StoredProgram } from '../src/program-store'

/**
 * `program` as the page stored it before views had flags, which it still reads: its settings beside its text, and each
 * field at its default left out.
 */
export function programBeforeFlags(program: Pick<StoredProgram, 'text' | 'encoding'> & Partial<StoredProgram>): string {
  const { text, language, currying, encoding, width, listing, asmTarget, asmListing } = program
  return JSON.stringify({
    version: PROGRAM_VERSION,
    text,
    encoding,
    ...(language === undefined || language === 'redextape' ? {} : { language }),
    ...(currying === 'all-at-once' ? { currying } : {}),
    ...(typeof width === 'number' ? { width } : {}),
    ...(listing === 'optimized' ? { listing } : {}),
    ...(asmTarget === 'arm64' ? { asmTarget } : {}),
    ...(asmListing === 'optimized' ? { asmListing } : {}),
  })
}
