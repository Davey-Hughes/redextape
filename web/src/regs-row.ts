import { RESULT, type RegCell } from './tape'

/** What a cell is outlined for: the head on it, or the step having written it. */
export type Outline = 'head' | 'written' | null

/** Bring a cell's span to `symbol` and `outline`, each written only where it changes. */
export function drawCell(cell: HTMLElement, symbol: string, outline: Outline): void {
  const className = outline === null ? 'cell' : `cell ${outline}`
  if (cell.className !== className) cell.className = className
  if (cell.textContent !== symbol) cell.textContent = symbol
}

/** The word on a run's result. */
export function resultWord(): HTMLElement {
  const said = document.createElement('span')
  said.className = 'result-word'
  said.textContent = 'result'
  return said
}

/** A cell with its register's name above it, as the `regs` row and a shared tape have: `drawNamedCell` fills it. */
export function namedCell(): HTMLElement {
  const el = document.createElement('span')
  el.className = 'reg'
  const line = document.createElement('span')
  line.className = 'reg-line'
  const name = document.createElement('span')
  name.className = 'reg-name'
  line.append(name)
  el.append(line, document.createElement('span'))
  return el
}

/** The characters of value every register's cell shows whole in a view down to 120 px (`.reg` in `style.css`). */
const ALWAYS_WHOLE = 2

/**
 * `drawCell` for a `namedCell`, whose outline goes round the value alone, with the word `result` beside the name of the
 * run's. A value too long for its cell is cut there. The cell's tooltip is the whole of any that can be, in a cell that
 * shows it whole as well: the value's font is monospaced, so its length says which, and no draw measures.
 */
export function drawNamedCell(
  cell: HTMLElement,
  register: string,
  symbol: string,
  outline: Outline,
  result: boolean,
): void {
  const line = cell.firstElementChild as HTMLElement
  const name = line.firstElementChild as HTMLElement
  if (name.textContent !== register) name.textContent = register
  cell.classList.toggle('is-answer', register === RESULT)
  const said = name.nextElementSibling
  if (!result) said?.remove()
  else if (said === null) line.append(resultWord())
  drawCell(cell.lastElementChild as HTMLElement, symbol, outline)
  if (symbol.length <= ALWAYS_WHOLE) cell.removeAttribute('title')
  else if (cell.title !== symbol) cell.title = symbol
}

/**
 * Bring `drawn`, the `regs` row's cells, to `cells`, with cells added or dropped at the end. Answers which to keep in
 * sight: the result, else the first register the step wrote, else the first count, else `null`.
 */
export function drawRegCells(drawn: HTMLElement[], cells: readonly RegCell[]): number | null {
  while (drawn.length < cells.length) drawn.push(namedCell())
  drawn.length = cells.length
  for (const [i, { name, value, written, result }] of cells.entries()) {
    drawNamedCell(drawn[i] as HTMLElement, name, value, written ? 'written' : null, result)
  }
  const shown = [
    cells.findIndex((c) => c.result),
    cells.findIndex((c) => c.written && !c.count),
    cells.findIndex((c) => c.written),
  ]
  return shown.find((i) => i !== -1) ?? null
}
