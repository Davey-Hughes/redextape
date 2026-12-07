import { describe, expect, it } from 'vitest'
import { centredScrollLeft } from '../../src/tape-follow'

/**
 * Where a TM tape row scrolls to centre its head: the head's middle, `middle` pixels into the row's content, at the
 * middle of a `viewport` wide box, clamped into content `total` wide. `tests/browser/tm-tape-follow.test.ts` has the
 * real rows.
 */
describe('centredScrollLeft', () => {
  it('puts the head’s middle at the box’s middle', () => {
    expect(centredScrollLeft(506, 300, 1012)).toBe(356)
  })

  it('clamps at the row’s start and at its end rather than scrolling out of its cells', () => {
    expect(centredScrollLeft(6, 300, 1012)).toBe(0)
    expect(centredScrollLeft(1006, 300, 1012)).toBe(712)
  })

  it('stays at the start for a row that fits its box', () => {
    expect(centredScrollLeft(250, 300, 260)).toBe(0)
  })

  it('lands on a whole pixel, as a write does', () => {
    expect(centredScrollLeft(506.4, 300, 1012)).toBe(356)
    expect(centredScrollLeft(506.6, 300, 1012)).toBe(357)
  })
})
