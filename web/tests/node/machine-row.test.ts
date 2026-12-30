import { describe, expect, it } from 'vitest'
import { arrangementFor, WORD_COLUMNS } from '../../src/machine-row'

/**
 * The least widths of the values, call stack and heap the machine panels row design §5.1 gives each view, CLIF's values
 * as the squeezed values design widens them, in px under a 16px root, and the gap between two columns the after-the-try
 * design's G2 gives: CLIF, llvm and asm are wide from 724px and medium from 480px, rxm from 880px and 584px.
 */
const [values, stack, heap] = WORD_COLUMNS
const CLIF = [16 * values, 16 * stack, 16 * heap] as const
const RXM = [288, 288, 288] as const
const GAP = 8

describe('arrangementFor', () => {
  it.each([
    { view: 'CLIF', columns: CLIF, width: 900, is: 'wide' },
    { view: 'CLIF', columns: CLIF, width: 724, is: 'wide' },
    { view: 'CLIF', columns: CLIF, width: 723.99, is: 'medium' },
    { view: 'CLIF', columns: CLIF, width: 480, is: 'medium' },
    { view: 'CLIF', columns: CLIF, width: 479.99, is: 'narrow' },
    { view: 'CLIF', columns: CLIF, width: 0, is: 'narrow' },
    { view: 'rxm', columns: RXM, width: 880, is: 'wide' },
    { view: 'rxm', columns: RXM, width: 879, is: 'medium' },
    { view: 'rxm', columns: RXM, width: 584, is: 'medium' },
    { view: 'rxm', columns: RXM, width: 583, is: 'narrow' },
  ] as const)('is $is for the $view columns in $width px', ({ columns, width, is }) => {
    expect(arrangementFor(width, columns, GAP)).toBe(is)
  })
})
