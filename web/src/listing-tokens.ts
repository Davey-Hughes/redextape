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
 * The name of a row a run can be at, in the one element every view's marks are drawn on (`style.css`'s `.row-name`):
 * `pc9`, or a state's. An llvm block's label is a token of its line, so `llvm-pane.ts` gives that token the class.
 *
 * **`null` FOR `''`**, an instruction that belongs to no pc or a line below its state's first: an empty `.row-name`
 * would draw a sliver of ground, and take the forced-colours outline off its row. `append(null)` writes "null", so a
 * caller says `?? ''`.
 */
export function rowName(text: string): HTMLElement | null {
  if (text === '') return null
  const name = document.createElement('span')
  name.className = 'row-name'
  name.textContent = text
  return name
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
