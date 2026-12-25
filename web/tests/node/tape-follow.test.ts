import { describe, expect, it } from 'vitest'
import { centredScrollLeft, nearestScrollTop } from '../../src/tape-follow'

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

/** Where a row of named cells scrolls to show the one from `from` to `to`, in a `viewport` high box scrolled to `at`. */
describe('nearestScrollTop', () => {
  it('moves as little as shows the cell, and not at all where it is in sight', () => {
    expect(nearestScrollTop(100, 120, 200, 0, 500), 'in sight').toBe(0)
    expect(nearestScrollTop(300, 320, 200, 0, 500), 'off the foot').toBe(120)
    expect(nearestScrollTop(50, 70, 200, 100, 500), 'off the top').toBe(50)
  })

  it('shows the start of a cell higher than its box', () => {
    expect(nearestScrollTop(300, 520, 200, 0, 800)).toBe(300)
    expect(nearestScrollTop(300, 520, 200, 400, 800)).toBe(300)
  })

  it('lands on a whole pixel that leaves no part of the cell out, inside the row', () => {
    expect(nearestScrollTop(300, 320.4, 200, 0, 500)).toBe(121)
    expect(nearestScrollTop(50.6, 70, 200, 100, 500)).toBe(50)
    expect(nearestScrollTop(480, 500.4, 200, 0, 500), 'its end').toBe(300)
  })
})
