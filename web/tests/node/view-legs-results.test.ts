import { describe, expect, it, vi } from 'vitest'
import type { LegKey } from '../../src/flag-keys'
import { isStepperLeg } from '../../src/legs'
import type { ResultEntry } from '../../src/readout'
import { SETTLE_MS } from '../../src/view-legs'
import {
  ARM64,
  CLIF,
  CLIF_2,
  CLIF_SPEED,
  fakeTimers,
  LLVM,
  LLVM_2,
  lineOf,
  type Page,
  page,
  RXM,
  RXM_2,
  TM_BINARY,
  TM_SYMBOLIC,
  TM_UNARY,
  X86,
  X86_2,
} from './view-legs-fixture'

fakeTimers()

describe('the results line over a switch', () => {
  const OLD = ['clif 42 · 185 instructions']
  const NEW = ['clif 42 · 127 instructions']
  /** A clif view that went from the run of 185 steps, which the worker counted, to one it has not counted yet. */
  const switched = () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.result({ [CLIF]: 185 })
    expect(p.entries(), 'precondition').toEqual(OLD)
    p.choose('a', CLIF_SPEED)
    p.result({ [CLIF]: 185, [CLIF_SPEED]: null })
    expect(p.entries(), 'while the view waits').toEqual(OLD)
    p.settle(CLIF_SPEED)
    expect(p.keyOfView('a')).toBe(CLIF_SPEED)
    return p
  }

  it('keeps the entry of the run left through a result of another leg, until the new run is counted', () => {
    const p = switched()
    p.result({ [CLIF_SPEED]: null })
    expect(p.entries()).toEqual(OLD)
    p.result({ [CLIF_SPEED]: null })
    expect(p.entries(), 'and through a second one').toEqual(OLD)
    p.result({ [CLIF_SPEED]: 127 })
    expect(p.entries()).toEqual(NEW)
  })

  it('keeps it when another run is chosen before the first one is counted', () => {
    const p = switched()
    p.choose('a', CLIF)
    p.result({ [CLIF_SPEED]: null, [CLIF]: null })
    expect(p.entries()).toEqual(OLD)
    p.settle(CLIF)
    p.result({ [CLIF]: null })
    expect(p.entries()).toEqual(OLD)
  })

  it('has no entry for a run on screen that cannot be stepped', () => {
    const p = switched()
    p.listing(CLIF_SPEED, 'the stepper threw')
    p.result({ [CLIF_SPEED]: null })
    expect(p.entries()).toEqual([])
  })

  /** Its llvm run counted, then a switch to one whose stepper throws: nothing would count that one. */
  it('has no entry for an llvm run on screen that cannot be stepped', () => {
    const p = page([['a', 'llvm', LLVM]])
    p.run()
    p.result({ [LLVM]: 211 })
    expect(
      p.line().map((entry) => entry.key),
      'precondition',
    ).toEqual([LLVM])
    p.choose('a', LLVM_2)
    p.settle(LLVM_2)
    p.listing(LLVM_2, 'the stepper threw')
    p.result({ [LLVM_2]: null })
    expect(p.line()).toEqual([])
  })

  it('takes nothing from the program before', () => {
    const p = switched()
    p.start()
    p.recording(CLIF_SPEED)
    p.result({ [CLIF_SPEED]: null })
    expect(p.entries()).toEqual([])
  })

  it('has no entry once the view is closed', () => {
    const p = switched()
    p.close('a')
    p.result({})
    expect(p.entries()).toEqual([])
  })

  /** A run let go is recorded anew for whoever asks for it again. */
  it('has no entry for a run let go with its view and asked for again, until it is counted', () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.result({ [CLIF]: 185 })
    p.close('a')
    p.open('a', 'clif', CLIF)
    expect(p.entries()).toEqual([])
    p.recording(CLIF)
    p.result({ [CLIF]: 185 })
    expect(p.entries()).toEqual(OLD)
  })

  it('keeps the entry of the run left for one let go before, until that is counted again', () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.result({ [CLIF]: 185 })
    p.choose('a', CLIF_SPEED)
    p.recording(CLIF_SPEED)
    p.result({ [CLIF]: 185, [CLIF_SPEED]: 127 })
    p.frames(CLIF_SPEED, 'ended', 3)
    expect([p.keyOfView('a'), p.entries()], 'precondition: gone').toEqual([CLIF_SPEED, NEW])
    p.choose('a', CLIF)
    p.settle(CLIF)
    expect(p.keyOfView('a'), 'precondition: back').toBe(CLIF)
    expect(p.entries()).toEqual(NEW)
    p.result({ [CLIF]: 185 })
    expect(p.entries()).toEqual(OLD)
  })

  /** The clif cases above are of a run the worker counts late; an rxm or TM run is one a `result` can come before. */
  it.each([
    ['rxm', RXM, RXM_2, 'rxm 42 · 84 instructions', 'rxm 42 · 57 instructions'],
    ['tm', TM_SYMBOLIC, TM_BINARY, 'TM 42 · 84 transitions', 'TM 42 · 57 transitions · width 8'],
  ] as const)("keeps a view's entry until its new flags have a result: %s", (kind, from, to, before, after) => {
    const p = page([['a', kind, from]])
    p.run()
    p.result({ [from]: 84 })
    expect(p.entries(), 'precondition').toEqual([before])
    p.choose('a', to)
    const kept = [{ key: from, flags: lineOf(from), left: true }]
    expect(p.line(), 'as it was asked for').toEqual(kept)
    p.recording(to)
    p.result({ [from]: 84 })
    vi.advanceTimersByTime(SETTLE_MS)
    expect(p.keyOfView('a')).toBe(to)
    expect(p.line(), 'gone to a run not counted').toEqual(kept)
    p.result({})
    expect(p.entries(), 'nor named by the next result').toEqual([before])
    p.result({ [to]: 57 })
    expect(p.entries()).toEqual([after])
    expect(p.line()).toEqual([{ key: to, flags: lineOf(to) }])
  })

  describe('for a run counted on after its views were to leave it', () => {
    const AT_CHOICE = ['clif 42 · 101 instructions']
    /** Clif views on a run at 101 steps, `a` then to go to another and the old one counted to its end. */
    const countedOn = (...others: string[]): Page => {
      const p = page(['a', ...others].map((id) => [id, 'clif', CLIF] as const))
      p.start()
      p.recording(CLIF)
      p.result({ [CLIF]: 101 })
      expect(p.entries(), 'precondition').toEqual(AT_CHOICE)
      p.choose('a', CLIF_SPEED)
      p.result({ [CLIF]: 185, [CLIF_SPEED]: null })
      return p
    }

    it('says what it said at the choice, until the new run is counted', () => {
      const p = countedOn()
      expect(p.entries(), 'the view on it still').toEqual(AT_CHOICE)
      p.settle(CLIF_SPEED)
      expect([p.keyOfView('a'), p.entries()], 'the view gone').toEqual([CLIF_SPEED, AT_CHOICE])
      p.result({ [CLIF_SPEED]: null })
      expect(p.entries()).toEqual(AT_CHOICE)
      p.result({ [CLIF_SPEED]: 127 })
      expect(p.entries()).toEqual(NEW)
    })

    it('says what the new run is at as soon as that is counted, though its view waits', () => {
      const p = countedOn()
      p.recording(CLIF_SPEED)
      p.result({ [CLIF]: 185, [CLIF_SPEED]: 127 })
      expect([p.keyOfView('a'), p.entries()]).toEqual([CLIF, NEW])
    })

    it('says what it said at the choice though its stepper threw since', () => {
      const p = countedOn()
      p.listing(CLIF, 'the stepper threw')
      expect(p.entries(), 'the view on it still').toEqual(AT_CHOICE)
      p.recording(CLIF_SPEED)
      expect([p.keyOfView('a'), p.entries()], 'the view gone').toEqual([CLIF_SPEED, AT_CHOICE])
      p.result({ [CLIF_SPEED]: 127 })
      expect(p.entries()).toEqual(NEW)

      const q = countedOn('b')
      q.listing(CLIF, 'the stepper threw')
      expect(q.entries(), 'not where a view stays on it').toEqual([])

      const back = countedOn()
      back.listing(CLIF, 'the stepper threw')
      back.set('a', CLIF)
      back.legs.reconcile()
      expect(back.entries(), 'nor in the first draw since its view is to stay after all').toEqual([])
    })

    it('goes on with it where another view stays', () => {
      expect(countedOn('b').entries()).toEqual(OLD)
    })

    it('says what it is at where its view stays after all', () => {
      const p = countedOn()
      p.choose('a', CLIF)
      expect(p.entries()).toEqual(OLD)
    })

    it('says the same of it chosen again once it was let go, until it is counted again', () => {
      const p = countedOn()
      p.whole(CLIF_SPEED)
      expect(p.session.legs.has(CLIF), 'precondition').toBe(false)
      p.choose('a', CLIF)
      expect(p.entries()).toEqual(AT_CHOICE)
      p.recording(CLIF)
      p.result({ [CLIF_SPEED]: null, [CLIF]: 185 })
      expect(p.entries()).toEqual(OLD)
    })

    it('has no entry for one that had none at the choice, nor across an edit', () => {
      const p = page([['a', 'clif', CLIF]])
      p.start()
      p.recording(CLIF)
      p.choose('a', CLIF_SPEED)
      p.result({ [CLIF]: 185, [CLIF_SPEED]: null })
      expect(p.entries()).toEqual([])

      const q = countedOn()
      q.start()
      expect(q.entries(), 'till the new results').toEqual(AT_CHOICE)
      q.result({ [CLIF]: 99, [CLIF_SPEED]: null })
      expect(q.entries()).toEqual([])
    })
  })

  it("keeps the views' order when the first one changes", () => {
    const p = page([
      ['a', 'clif', CLIF],
      ['b', 'clif', CLIF_SPEED],
      ['c', 'rxm', RXM],
    ])
    p.run()
    p.result({ [CLIF_SPEED]: 127, [CLIF]: 185, [RXM]: 84 })
    const keys = () => p.line().map((entry) => entry.key)
    expect(keys(), 'by leg, then by view').toEqual([RXM, CLIF, CLIF_SPEED])
    p.choose('a', CLIF_2)
    p.whole(CLIF_2)
    expect(p.keyOfView('a')).toBe(CLIF_2)
    expect(keys(), 'not counted yet').toEqual([RXM, CLIF, CLIF_SPEED])
    p.result({ [CLIF_SPEED]: 127, [RXM]: 84, [CLIF_2]: 99 })
    expect(keys()).toEqual([RXM, CLIF_2, CLIF_SPEED])
    expect(p.entries().slice(1)).toEqual([
      'clif (-O2) 42 · 99 instructions',
      'clif (--cranelift-opt speed) 42 · 127 instructions',
    ])
    p.choose('b', CLIF_2)
    p.result({ [CLIF_SPEED]: 127, [RXM]: 84, [CLIF_2]: 99 })
    expect(keys(), 'two views of one run').toEqual([RXM, CLIF_2])
  })

  it('names each of two TM runs by its flags', () => {
    const p = page([
      ['a', 'tm', TM_SYMBOLIC],
      ['b', 'tm', TM_UNARY],
    ])
    p.run()
    p.result({ [TM_SYMBOLIC]: 84, [TM_UNARY]: 57 })
    expect(p.entries()).toEqual([
      'TM (--encoding symbolic) 42 · 84 transitions',
      'TM (--encoding unary) 42 · 57 transitions · width 8',
    ])
  })

  it('has the entries of its own two wants only where no view wants a run of that kind', () => {
    const p = page(
      [
        ['a', 'rxm', RXM_2],
        ['b', 'llvm', LLVM],
      ],
      [RXM, TM_UNARY],
    )
    p.run()
    p.result({ [RXM]: 84, [RXM_2]: 57, [TM_UNARY]: 2870, [LLVM]: 211 })
    expect(p.line().map((entry) => entry.key)).toEqual([RXM_2, TM_UNARY, LLVM])
    p.close('a')
    expect(
      p.line().map((entry) => entry.key),
      'an llvm view is none of an rxm run',
    ).toEqual([RXM, TM_UNARY, LLVM])
    p.close('b')
    expect(p.line().map((entry) => entry.key)).toEqual([RXM, TM_UNARY])
  })

  it('keeps the entry of a TM view closed before its new run is counted, for its own want of that run', () => {
    const p = page([['a', 'tm', TM_UNARY]], [TM_UNARY])
    p.run()
    p.result({ [TM_UNARY]: 84 })
    expect(p.entries()).toEqual(['TM 42 · 84 transitions · width 8'])
    p.set('tm', TM_BINARY)
    p.choose('a', TM_BINARY)
    p.close('a')
    expect(p.line()).toEqual([{ key: TM_UNARY, flags: lineOf(TM_UNARY), left: true }])
    p.result({ [TM_BINARY]: 57 })
    expect(p.entries()).toEqual(['TM 42 · 57 transitions · width 8'])
  })

  it('keeps the entry of a view closed while a compile is awaited, until the result', () => {
    const p = page([['a', 'clif', CLIF]], [RXM])
    p.run()
    p.result({ [CLIF]: 185, [RXM]: 84 })
    const before = p.entries()
    expect(before).toHaveLength(2)
    p.edit()
    p.close('a')
    expect(p.entries()).toEqual(before)
    p.post()
    p.compiled()
    expect(p.session.legs.has(CLIF), 'precondition: the run it had is let go').toBe(false)
    expect(p.entries()).toEqual(before)
    p.result({ [RXM]: 84 })
    expect(p.entries()).toEqual(before.slice(0, 1))
  })

  it('has no entry for a view closed between the answer and the result', () => {
    const p = page([['a', 'clif', CLIF]], [RXM])
    p.run()
    p.result({ [CLIF]: 185, [RXM]: 84 })
    const before = p.entries()
    p.start()
    expect(p.entries(), 'precondition').toEqual(before)
    p.close('a')
    expect(p.entries()).toEqual(before.slice(0, 1))
  })

  it('keeps every entry till the result where a view changes its kind while a compile is awaited', () => {
    const KEY = { rxm: RXM, llvm: LLVM, tm: TM_UNARY, clif: CLIF, asm: X86 } as const
    const KINDS = Object.keys(KEY) as (keyof typeof KEY)[]
    const wrong = KINDS.flatMap((from) => KINDS.map((to) => [from, to] as const)).filter(([from, to]) => {
      const p = page([['a', from, KEY[from]]], [RXM, TM_UNARY])
      p.run()
      p.result({ [RXM]: 84, [TM_UNARY]: 2870, [KEY[from]]: 211 })
      const before = p.entries()
      p.edit()
      p.turn('a', to, KEY[to])
      const seen = [p.entries()]
      p.post()
      seen.push(p.entries())
      p.compiled()
      seen.push(p.entries())
      for (const key of new Set([RXM, TM_UNARY, KEY[to]])) p.whole(key)
      seen.push(p.entries())
      p.result({ [RXM]: 84, [TM_UNARY]: 2870, [KEY[to]]: 57 })
      expect(p.entries(), `the new results, ${from} to ${to}`).toHaveLength(isStepperLeg(to) ? 3 : 2)
      return seen.some((entries) => JSON.stringify(entries) !== JSON.stringify(before))
    })
    expect(wrong).toEqual([])
  })

  describe('through any three kinds of one view while a compile is awaited', () => {
    const KEY = { rxm: RXM, llvm: LLVM, tm: TM_UNARY, clif: CLIF, asm: X86 } as const
    const KINDS = Object.keys(KEY) as (keyof typeof KEY)[]
    /** The ways one view beside a clif one can go where `check` does not hold after a change of kind. */
    const wrong = (check: (p: ReturnType<typeof page>, first: readonly ResultEntry[], counted: LegKey[]) => boolean) =>
      KINDS.flatMap((from) => KINDS.flatMap((over) => KINDS.map((to) => [from, over, to] as const))).filter((way) => {
        const p = page(
          [
            ['a', way[0], KEY[way[0]]],
            ['b', 'clif', CLIF_SPEED],
          ],
          [RXM, TM_UNARY],
        )
        const counted = [...new Set<LegKey>([RXM, TM_UNARY, CLIF_SPEED, KEY[way[0]]])]
        p.run()
        p.result(Object.fromEntries(counted.map((key) => [key, 84])))
        expect(
          p.line().map((entry) => entry.key),
          'precondition: the views’ runs are counted',
        ).toEqual(expect.arrayContaining([KEY[way[0]], CLIF_SPEED]))
        p.edit()
        return way.slice(1).some((kind) => !check(p, p.turn('a', kind, KEY[kind]), counted))
      })

    it('no counted run that a view shows is without its entry', () => {
      expect(
        wrong((p, _, counted) => {
          const line = p.line().map((entry) => entry.key)
          return ['a', 'b'].every((id) => {
            const key = p.keyOfView(id) as LegKey
            return !counted.includes(key) || line.includes(key)
          })
        }),
      ).toEqual([])
    })

    it('a second call gives what the first gave', () => {
      expect(wrong((p, first) => JSON.stringify(p.line()) === JSON.stringify(first))).toEqual([])
    })
  })

  it('gives a view put in place of another the entry that one had', () => {
    const p = switched()
    p.open('b', 'clif', CLIF_SPEED)
    p.close('a')
    expect(p.entries()).toEqual(OLD)
    p.result({ [CLIF_SPEED]: 127 })
    expect(p.entries()).toEqual(NEW)
  })

  /** Nothing is recorded of it, so the worker names it in a `result` as soon as it has said so. */
  it.each([
    ['rxm', RXM, RXM_2, 'rxm declined — too wide'],
    ['tm', TM_SYMBOLIC, TM_BINARY, 'TM declined — too wide'],
  ] as const)('the results line says that the %s run a view went to was declined', (kind, from, to, said) => {
    const p = page([
      ['a', kind, from],
      ['b', 'clif', CLIF],
    ])
    p.run()
    p.result({ [from]: 84, [CLIF]: 185 })
    expect(p.line()[0]?.key, 'precondition').toBe(from)
    p.choose('a', to)
    p.legReady(to, 'too wide')
    expect(p.keyOfView('a'), 'precondition').toBe(to)
    expect(p.line()[0], 'before the `result`').toEqual({ key: from, flags: lineOf(from), left: true })
    p.result({ [from]: 84, [to]: 'too wide', [CLIF]: 185 })
    expect(p.entries()).toEqual([said, 'clif 42 · 185 instructions'])
  })

  /** Its reply says that nothing will be counted, so the entry of the run left waits for no `result`. */
  it.each([
    ['a clif listing refused', 'clif', CLIF, CLIF_SPEED, 'no listing'],
    ['an asm listing refused', 'asm', X86, X86_2, 'no listing'],
    ['an arm64 listing', 'asm', X86, ARM64, null],
  ] as const)('the results line has no entry for %s, nor for the run left', (_, kind, from, to, error) => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', kind, from],
    ])
    p.run()
    p.result({ [RXM]: 84, [from]: 185 })
    expect(p.entries(), 'precondition').toHaveLength(2)
    p.choose('b', to)
    p.listing(to, error)
    expect(p.keyOfView('b'), 'precondition').toBe(to)
    expect(p.entries()).toEqual(['rxm 42 · 84 instructions'])
  })
})
