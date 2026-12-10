/** The rxm, clif, llvm and asm listings share these kinds so equivalent tokens read alike. */
export const LISTING_TOKEN_KINDS = ['mnemonic', 'reg', 'imm', 'sym', 'punct', 'comment', 'plain'] as const

export type ListingTokenKind = (typeof LISTING_TOKEN_KINDS)[number]

/** One slice of a listing's line. */
export type ListingToken = { readonly kind: ListingTokenKind; readonly text: string }

/** The class that colours a token of `kind`. */
export function tokenClass(kind: Exclude<ListingTokenKind, 'plain'>): string {
  return `listing-tok-${kind}`
}

/**
 * Append `tokens` to `parent` in order: a plain token as text, any other as a span of its kind's class. **ONE PARENT
 * FOR A LINE'S TOKENS**, a span its caller makes, since the cut-text tooltip puts a space where an element meets
 * another part of the cell with none between them (`cut-text.ts`'s `reads`), and the tokens of one line often meet
 * so.
 */
export function appendTokens(parent: HTMLElement, tokens: readonly ListingToken[]): void {
  for (const tok of tokens) {
    if (tok.kind === 'plain') {
      parent.append(tok.text)
      continue
    }
    const span = document.createElement('span')
    span.className = tokenClass(tok.kind)
    span.textContent = tok.text
    parent.append(span)
  }
}
